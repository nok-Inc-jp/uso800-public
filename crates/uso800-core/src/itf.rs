//! ITF（Informal Trace Format。Apalache の ADR-015 が定める、Quint・Apalache 系のトレースの JSON）との相互変換
//! （Round 19。`docs/spec/conformance.md` 12 章）。
//!
//! - [`itf_to_log`]: ITF のトレースを、uso800 のログの JSON（conformance.md 1 章の形）に写す。`trace` の検査にそのままかけられる。
//!   ITF の状態 `i` はログの状態 `i` になる（番号が揃う）。どの変数が仕様のどのフィールドかは、写像ファイル（[`MapFile`] の JSON）で
//!   決める（名前が同じなら既定で決まる）。写せない値は E0720〜E0726 の診断で、ITF の位置つきで知らせる。
//! - [`log_to_itf`]: ログを ITF に書く。書いた ITF を [`itf_to_log`] で読み戻すと、ログに戻る（往復）。
//! - [`check_itf_text`]: 読んで、`trace` の検査にかける。
//!
//! ITF の仕様は https://apalache-mc.org/docs/adr/015adr-trace.html の文書から自分で実装した（外部のコードは使っていない）。

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use uso800_sat::SatBackend;
use uso800_syntax::{Diagnostic, DiagnosticJson, Severity};

use crate::bounds::DEFAULT_BITS;
use crate::concurrent::MergeOptions;
use crate::conformance::{
    LogError, META_KEYS, StateKey, TraceCheckJson, check_log_opts, check_log_text_opts, err,
    expand_seq_rows, field_key, field_varying, invalid_log_result, is_dedicated, lookup_key,
    resolve, sig_key, sig_varying,
};
use crate::model::*;
use crate::result::SourceInfo;

/// ITF の形の誤り（JSON の型・キー・`vars` と状態の食い違い）。
pub const E_ITF_SYNTAX: &str = "E0720";
/// 写像ファイルの誤り、または ITF の変数に対応する仕様のフィールドがない。
pub const E_ITF_MAP: &str = "E0721";
/// 写せない値の形（集合の集合・payload のある和型・真偽値・項数が合わない値など）。
pub const E_ITF_VALUE: &str = "E0722";
/// 整数がビット幅の範囲に入らない（`bits` を広げる）。
pub const E_ITF_INT: &str = "E0723";
/// 原子の名前を決められない（enum の値でない、どの sig の原子か決まらない）。
pub const E_ITF_ATOM: &str = "E0724";
/// 状態によって変わらないはずのフィールドが、状態ごとに違う。
pub const E_ITF_STATIC: &str = "E0725";
/// 警告: 無視したこと（`loop`・仕様にない action の名前）。
pub const W_ITF_NOTE: &str = "E0726";

/// 状態の action の名前を入れる変数（Quint の `--mbt`）。
pub const MBT_ACTION: &str = "mbt::actionTaken";
/// 状態の `nondet` の選択値を入れる変数（Quint の `--mbt`）。
pub const MBT_PICKS: &str = "mbt::nondetPicks";

/// 誤りを集める上限（同じ誤りが状態ごとに並ぶのを防ぐ）。
const MAX_ERRORS: usize = 30;

/// 読み込みの結果: ログと、警告。
#[derive(Clone, Debug)]
pub struct ItfImport {
    pub log: Value,
    pub warnings: Vec<LogError>,
}

fn warning_diag(e: &LogError, file: &str) -> DiagnosticJson {
    let mut d = e.to_diag(file);
    d.severity = Severity::Warning;
    d
}

// ---- 写像ファイル ----

#[derive(Clone, Debug)]
enum Target {
    Ignore,
    Key(String, Option<String>),
}

/// 写像ファイル（JSON）を読んだもの。キーは `vars`・`ignore`・`ignore_unmapped`・`atoms`・`sigs`・`bits`・`actions`・`args`・`missing`。
#[derive(Clone, Debug, Default)]
struct MapFile {
    vars: BTreeMap<String, Target>,
    ignore: BTreeSet<String>,
    ignore_unmapped: bool,
    atoms: BTreeMap<String, String>,
    sigs: BTreeMap<String, Vec<String>>,
    bits: Option<i64>,
    actions: BTreeMap<String, String>,
    args: BTreeMap<String, BTreeMap<String, String>>,
    missing_empty: bool,
}

fn map_err(path: &str, ja: impl Into<String>, en: impl Into<String>) -> LogError {
    err(E_ITF_MAP, &format!("map.{path}"), ja, en)
}

fn parse_map(v: &Value, errs: &mut Vec<LogError>) -> MapFile {
    let mut m = MapFile::default();
    let Some(o) = v.as_object() else {
        errs.push(map_err(
            "$",
            "写像ファイルは JSON のオブジェクトでなければなりません",
            "the map file must be a JSON object",
        ));
        return m;
    };
    let str_map = |key: &str, x: &Value, errs: &mut Vec<LogError>| -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        match x.as_object() {
            Some(mm) => {
                for (k, v) in mm {
                    match v.as_str() {
                        Some(s) => {
                            out.insert(k.clone(), s.to_string());
                        }
                        None => errs.push(map_err(
                            &format!("{key}.{k}"),
                            "値は文字列でなければなりません",
                            "the value must be a string",
                        )),
                    }
                }
            }
            None => errs.push(map_err(
                key,
                "{名前: 名前} のオブジェクトでなければなりません",
                "expected an object {name: name}",
            )),
        }
        out
    };
    for (k, x) in o {
        match k.as_str() {
            "vars" => match x.as_object() {
                Some(mm) => {
                    for (name, t) in mm {
                        let p = format!("vars.{name}");
                        match t {
                            Value::Null => {
                                m.vars.insert(name.clone(), Target::Ignore);
                            }
                            Value::String(s) => {
                                m.vars.insert(name.clone(), Target::Key(s.clone(), None));
                            }
                            Value::Object(to) => {
                                let key = to.get("to").and_then(Value::as_str);
                                let owner = to.get("owner").and_then(Value::as_str);
                                for kk in to.keys() {
                                    if kk != "to" && kk != "owner" {
                                        errs.push(map_err(
                                            &format!("{p}.{kk}"),
                                            format!("知らないキー「{kk}」です（to・owner）"),
                                            format!("unknown key `{kk}` (to, owner)"),
                                        ));
                                    }
                                }
                                match key {
                                    Some(key) => {
                                        m.vars.insert(
                                            name.clone(),
                                            Target::Key(key.to_string(), owner.map(str::to_string)),
                                        );
                                    }
                                    None => errs.push(map_err(
                                        &p,
                                        "`to`（仕様のフィールド・sig の名前）が必要です",
                                        "`to` (the spec's field or sig key) is required",
                                    )),
                                }
                            }
                            _ => errs.push(map_err(
                                &p,
                                "仕様のフィールド・sig の名前（文字列）、`null`（無視）、{\"to\": .., \"owner\": ..} のどれかです",
                                "expected a key string, null (ignore) or {\"to\": .., \"owner\": ..}",
                            )),
                        }
                    }
                }
                None => errs.push(map_err(
                    "vars",
                    "{ITF の変数: 仕様の名前} のオブジェクトでなければなりません",
                    "expected an object {itf var: spec key}",
                )),
            },
            "ignore" => match x.as_array() {
                Some(xs) => {
                    for e in xs {
                        match e.as_str() {
                            Some(s) => {
                                m.ignore.insert(s.to_string());
                            }
                            None => errs.push(map_err(
                                "ignore",
                                "文字列の配列でなければなりません",
                                "expected an array of strings",
                            )),
                        }
                    }
                }
                None => errs.push(map_err(
                    "ignore",
                    "文字列の配列でなければなりません",
                    "expected an array of strings",
                )),
            },
            "ignore_unmapped" => match x.as_bool() {
                Some(b) => m.ignore_unmapped = b,
                None => errs.push(map_err(
                    "ignore_unmapped",
                    "true か false です",
                    "expected a boolean",
                )),
            },
            "atoms" => m.atoms = str_map("atoms", x, errs),
            "actions" => m.actions = str_map("actions", x, errs),
            "sigs" => match x.as_object() {
                Some(mm) => {
                    for (s, names) in mm {
                        match names.as_array().and_then(|a| {
                            a.iter()
                                .map(|n| n.as_str().map(str::to_string))
                                .collect::<Option<Vec<_>>>()
                        }) {
                            Some(ns) => {
                                m.sigs.insert(s.clone(), ns);
                            }
                            None => errs.push(map_err(
                                &format!("sigs.{s}"),
                                "atom の名前（文字列）の配列でなければなりません",
                                "expected an array of atom names",
                            )),
                        }
                    }
                }
                None => errs.push(map_err(
                    "sigs",
                    "{sig の名前: [atom, …]} のオブジェクトでなければなりません",
                    "expected an object {sig: [atoms]}",
                )),
            },
            "bits" => match x.as_i64().filter(|b| (1..=16).contains(b)) {
                Some(b) => m.bits = Some(b),
                None => errs.push(map_err(
                    "bits",
                    "1〜16 の整数です",
                    "expected an integer in 1..=16",
                )),
            },
            "args" => match x.as_object() {
                Some(mm) => {
                    for (act, ps) in mm {
                        m.args
                            .insert(act.clone(), str_map(&format!("args.{act}"), ps, errs));
                    }
                }
                None => errs.push(map_err(
                    "args",
                    "{action: {引数: 選択値の名前}} のオブジェクトでなければなりません",
                    "expected an object {action: {param: pick}}",
                )),
            },
            "missing" => match x.as_str() {
                Some("unknown") => m.missing_empty = false,
                Some("empty") => m.missing_empty = true,
                _ => errs.push(map_err(
                    "missing",
                    "\"unknown\"（既定）か \"empty\" です",
                    "expected \"unknown\" (default) or \"empty\"",
                )),
            },
            "comment" | "description" | "$schema" => {}
            other => errs.push(map_err(
                other,
                format!(
                    "知らないキー「{other}」です（vars・ignore・ignore_unmapped・atoms・sigs・bits・actions・args・missing）"
                ),
                format!(
                    "unknown key `{other}` (vars, ignore, ignore_unmapped, atoms, sigs, bits, actions, args, missing)"
                ),
            )),
        }
    }
    m
}

// ---- ITF の値の形 ----

enum Lit {
    /// 文字列（和型の unit のタグ・真偽値の `true`/`false` も、ここに入れる）。
    Str(String),
    /// 整数（10 進の文字列）。
    Int(String),
}

fn is_unit(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Object(m) => {
            m.is_empty() || (m.len() == 1 && m.get("#tup").is_some_and(|t| t == &json!([])))
        }
        _ => false,
    }
}

fn as_lit(v: &Value) -> Option<Lit> {
    match v {
        Value::String(s) => Some(Lit::Str(s.clone())),
        Value::Bool(b) => Some(Lit::Str(b.to_string())),
        Value::Number(n) if n.is_i64() || n.is_u64() => Some(Lit::Int(n.to_string())),
        Value::Object(m) if m.len() == 1 && m.get("#bigint").is_some_and(Value::is_string) => {
            m["#bigint"].as_str().map(|s| Lit::Int(s.to_string()))
        }
        Value::Object(m) if m.len() == 2 && m.contains_key("tag") && m.contains_key("value") => {
            match (m["tag"].as_str(), is_unit(&m["value"])) {
                (Some(t), true) => Some(Lit::Str(t.to_string())),
                _ => None,
            }
        }
        _ => None,
    }
}

enum Shape<'a> {
    Lit,
    Set(&'a Vec<Value>),
    List(&'a Vec<Value>),
    Tup(&'a Vec<Value>),
    Map(Vec<(&'a Value, &'a Value)>),
    Record(&'a Map<String, Value>),
    Unserializable,
    Bad(String, String),
}

fn shape(v: &Value) -> Shape<'_> {
    if let Some(l) = as_lit(v) {
        let _ = l;
        return Shape::Lit;
    }
    match v {
        Value::Array(a) => Shape::List(a),
        Value::Object(m) => {
            if m.len() == 1 {
                if let Some(Value::Array(a)) = m.get("#set") {
                    return Shape::Set(a);
                }
                if let Some(Value::Array(a)) = m.get("#tup") {
                    return Shape::Tup(a);
                }
                if let Some(Value::Array(a)) = m.get("#map") {
                    let mut pairs = Vec::new();
                    for e in a {
                        match e.as_array().map(Vec::as_slice) {
                            Some([k, v]) => pairs.push((k, v)),
                            _ => {
                                return Shape::Bad(
                                    "`#map` の要素は [キー, 値] の組でなければなりません".into(),
                                    "`#map` entries must be [key, value] pairs".into(),
                                );
                            }
                        }
                    }
                    return Shape::Map(pairs);
                }
                if m.contains_key("#unserializable") {
                    return Shape::Unserializable;
                }
            }
            if m.contains_key("tag") && m.contains_key("value") && m.len() == 2 {
                return Shape::Bad(
                    "payload のある和型（`{\"tag\": .., \"value\": ..}` の value が unit でないもの）は写せません".into(),
                    "variants with a payload cannot be mapped".into(),
                );
            }
            if let Some(k) = m.keys().find(|k| k.starts_with('#')) {
                return Shape::Bad(
                    format!("知らない `{k}` の値です（ITF の値の形ではありません）"),
                    format!("unknown `{k}` value (not an ITF value form)"),
                );
            }
            Shape::Record(m)
        }
        Value::Null => Shape::Bad(
            "null は ITF の値にありません".into(),
            "`null` is not an ITF value".into(),
        ),
        _ => Shape::Bad(
            "写せない値です".into(),
            "this value cannot be mapped".into(),
        ),
    }
}

// ---- 読む ----

fn col_flags(col: &ColType) -> (Vec<SigId>, bool, bool, bool) {
    match col {
        ColType::Univ => (Vec::new(), true, true, true),
        ColType::Atoms(s) => {
            let sigs: Vec<SigId> = s
                .iter()
                .filter_map(|b| match b {
                    Base::Sig(x) => Some(*x),
                    _ => None,
                })
                .collect();
            (sigs, s.contains(&Base::Int), s.contains(&Base::Str), false)
        }
    }
}

fn cols_of_sort(s: &Sort) -> Vec<ColType> {
    match s {
        Sort::Rel(r) => r.columns.clone(),
        Sort::Int => vec![ColType::of(Base::Int)],
        _ => vec![ColType::Univ],
    }
}

/// フィールドの全部の列（持ち主から）。
fn field_cols(model: &Model, f: FieldId) -> Vec<ColType> {
    let fd = model.field(f);
    let mut cols = vec![ColType::Atoms(
        model
            .roots_of(fd.owner)
            .into_iter()
            .map(Base::Sig)
            .collect(),
    )];
    cols.extend(cols_of_sort(&fd.ty.sort));
    while cols.len() < fd.arity {
        cols.push(ColType::Univ);
    }
    cols.truncate(fd.arity);
    cols
}

enum VarTarget {
    Field(FieldId, Option<String>),
    Sig(SigId),
}

struct Imp<'a> {
    model: &'a Model,
    map: MapFile,
    errs: Vec<LogError>,
    warns: Vec<LogError>,
    /// `one sig`・enum の値の原子の名前（そのまま使える）。
    dedicated: BTreeSet<String>,
    /// 写像・メタ・`var sig` の所属で宣言された原子の名前。
    declared: BTreeSet<String>,
    /// ITF の値から自動で宣言した原子（sig の名前 → 原子）。
    auto: BTreeMap<String, BTreeSet<String>>,
    bits: i64,
}

impl<'a> Imp<'a> {
    fn bad(&mut self, code: &'static str, path: &str, ja: String, en: String) {
        if self.errs.len() < MAX_ERRORS {
            self.errs.push(err(code, path, ja, en));
        }
    }

    fn rename(&self, s: &str) -> String {
        self.map
            .atoms
            .get(s)
            .cloned()
            .unwrap_or_else(|| s.to_string())
    }

    fn sig_atom(&mut self, name: String, roots: &[SigId], path: &str) -> Option<Value> {
        if self.dedicated.contains(&name)
            || self.declared.contains(&name)
            || self.auto.values().any(|s| s.contains(&name))
        {
            return Some(Value::String(name));
        }
        let plain: Vec<SigId> = roots
            .iter()
            .copied()
            .filter(|r| {
                let sg = self.model.sig(*r);
                !sg.is_abstract
                    && sg.enum_kind.is_none()
                    && !is_dedicated(self.model, *r)
                    && !sig_varying(self.model, *r)
            })
            .collect();
        if plain.len() == 1 {
            self.auto
                .entry(self.model.sig(plain[0]).name.clone())
                .or_default()
                .insert(name.clone());
            return Some(Value::String(name));
        }
        // 決められない: 理由を添える
        let enum_root = roots
            .iter()
            .copied()
            .find(|r| self.model.sig(*r).enum_kind == Some(EnumKind::Enum));
        let (ja, en) = if let Some(r) = enum_root {
            let vals: Vec<String> = self
                .model
                .sig(r)
                .children
                .iter()
                .map(|c| self.model.sig(*c).name.clone())
                .collect();
            (
                format!(
                    "「{name}」は enum {} の値ではありません（値は: {}）。値の名前が違うときは、写像ファイルの `atoms` に {{\"{name}\": \"{}\"}} のように書いてください",
                    self.model.sig(r).name,
                    vals.join(", "),
                    vals.first().cloned().unwrap_or_default()
                ),
                format!(
                    "`{name}` is not a value of enum {} (values: {}); map it with `atoms` in the map file",
                    self.model.sig(r).name,
                    vals.join(", ")
                ),
            )
        } else if roots.iter().any(|r| sig_varying(self.model, *r)) {
            (
                format!(
                    "atom「{name}」は var sig の所属として宣言されていません。その sig の所属を表す ITF の変数を、写像ファイルの `vars` に書いてください"
                ),
                format!(
                    "atom `{name}` is not declared as a member of the var sig; map the ITF variable holding its membership"
                ),
            )
        } else {
            (
                format!(
                    "atom「{name}」がどの sig の atom か決められません（abstract な sig・`one sig` など）。写像ファイルの `sigs` に {{\"Sig\": [\"{name}\"]}} と書いてください"
                ),
                format!(
                    "cannot tell which sig the atom `{name}` belongs to; declare it with `sigs` in the map file"
                ),
            )
        };
        self.bad(E_ITF_ATOM, path, ja, en);
        None
    }

    fn int_value(&mut self, digits: &str, path: &str) -> Option<Value> {
        let Ok(n) = digits.parse::<i64>() else {
            self.bad(
                E_ITF_INT,
                path,
                format!("整数 {digits} は大きすぎて写せません（uso800 の整数は有界のビット幅です）"),
                format!("integer {digits} is too large to map (uso800 integers have a bounded bit width)"),
            );
            return None;
        };
        let max = (1i64 << (self.bits - 1)) - 1;
        let min = -(1i64 << (self.bits - 1));
        if n < min || n > max {
            let mut need = self.bits;
            while need < 62 && (n < -(1i64 << (need - 1)) || n > (1i64 << (need - 1)) - 1) {
                need += 1;
            }
            self.bad(
                E_ITF_INT,
                path,
                format!(
                    "整数 {n} は {} bits で表せる数（{min}〜{max}）に入りません。写像ファイルの `bits` を {need} 以上にしてください（原子の数は 2 のビット幅乗に増えます）",
                    self.bits
                ),
                format!(
                    "integer {n} is outside the {}-bit range ({min}..{max}); set `bits` to at least {need} in the map file",
                    self.bits
                ),
            );
            return None;
        }
        Some(Value::from(n))
    }

    /// 原子 1 つ（名前・整数・文字列）を、ログの形にする。
    fn atom(&mut self, v: &Value, col: &ColType, path: &str) -> Option<Value> {
        let Some(lit) = as_lit(v) else {
            let (ja, en) = match shape(v) {
                Shape::Bad(ja, en) => (ja, en),
                Shape::Set(_) | Shape::List(_) => (
                    "ここに集合・列があります（集合の集合などは写せません。列の項数と、フィールドの型を確かめてください）".to_string(),
                    "a set/list appears where an atom is expected (sets of sets cannot be mapped)".to_string(),
                ),
                _ => (
                    "原子（文字列・整数・unit の和型）ではない値です".to_string(),
                    "not an atom (string, integer or unit variant)".to_string(),
                ),
            };
            self.bad(E_ITF_VALUE, path, ja, en);
            return None;
        };
        let (roots, allow_int, allow_str, univ) = col_flags(col);
        match lit {
            Lit::Int(d) => {
                if !allow_int {
                    self.bad(
                        E_ITF_VALUE,
                        path,
                        format!("整数 {d} は、この列（整数でない型）には置けません"),
                        format!("integer {d} does not fit this column (not an integer type)"),
                    );
                    return None;
                }
                self.int_value(&d, path)
            }
            Lit::Str(s) => {
                if !roots.is_empty() || univ {
                    let name = self.rename(&s);
                    if univ && roots.is_empty() {
                        if self.dedicated.contains(&name) || self.declared.contains(&name) {
                            return Some(Value::String(name));
                        }
                        self.bad(
                            E_ITF_ATOM,
                            path,
                            format!("atom「{name}」の sig が決められません。写像ファイルの `sigs` に書いてください"),
                            format!("cannot tell the sig of atom `{name}`; declare it with `sigs`"),
                        );
                        return None;
                    }
                    self.sig_atom(name, &roots, path)
                } else if allow_str {
                    Some(json!({ "str": s }))
                } else {
                    self.bad(
                        E_ITF_VALUE,
                        path,
                        format!("文字列 \"{s}\" は、この列（整数の型）には置けません"),
                        format!("string \"{s}\" does not fit this (integer) column"),
                    );
                    None
                }
            }
        }
    }

    /// 値を、列 `cols` の行（タプルの配列）にする。
    fn rows(&mut self, v: &Value, cols: &[ColType], seq: bool, path: &str) -> Vec<Vec<Value>> {
        let one = |me: &mut Self, v: &Value, p: &str| -> Vec<Vec<Value>> {
            if cols.len() != 1 {
                me.bad(
                    E_ITF_VALUE,
                    p,
                    format!(
                        "{} 個の atom の組が要るところに、atom 1 つの値があります",
                        cols.len()
                    ),
                    format!(
                        "a single atom where a tuple of {} atoms is expected",
                        cols.len()
                    ),
                );
                return Vec::new();
            }
            me.atom(v, &cols[0], p)
                .map(|a| vec![vec![a]])
                .unwrap_or_default()
        };
        match shape(v) {
            Shape::Lit => one(self, v, path),
            Shape::Bad(ja, en) => {
                self.bad(E_ITF_VALUE, path, ja, en);
                Vec::new()
            }
            Shape::Unserializable => {
                self.bad(
                    E_ITF_VALUE,
                    path,
                    "`#unserializable` は、変数の値全体にだけ書けます（入れ子の中は写せません）"
                        .into(),
                    "`#unserializable` can only be the whole value of a variable".into(),
                );
                Vec::new()
            }
            Shape::List(items) if seq && cols.len() == 2 => {
                let mut out = Vec::new();
                for (i, it) in items.iter().enumerate() {
                    let p = format!("{path}[{i}]");
                    if let (Some(idx), Some(a)) = (
                        self.int_value(&i.to_string(), &p),
                        self.atom(it, &cols[1], &p),
                    ) {
                        out.push(vec![idx, a]);
                    }
                }
                out
            }
            Shape::Set(items) | Shape::List(items) => {
                let mut out = Vec::new();
                for (i, it) in items.iter().enumerate() {
                    let p = format!("{path}[{i}]");
                    match shape(it) {
                        Shape::Set(_) | Shape::List(_) => self.bad(
                            E_ITF_VALUE,
                            &p,
                            "集合・列の要素が集合・列です（集合の集合は写せません）".into(),
                            "a set/list element is itself a set/list (sets of sets cannot be mapped)".into(),
                        ),
                        Shape::Map(_) | Shape::Record(_) => self.bad(
                            E_ITF_VALUE,
                            &p,
                            "集合・列の要素がマップ・レコードです（写せません）".into(),
                            "a set/list element is a map/record (cannot be mapped)".into(),
                        ),
                        _ => out.extend(self.rows(it, cols, false, &p)),
                    }
                }
                out
            }
            Shape::Tup(items) => {
                if items.len() != cols.len() {
                    self.bad(
                        E_ITF_VALUE,
                        path,
                        format!(
                            "組は {} 項ですが、この型は {} 項です",
                            items.len(),
                            cols.len()
                        ),
                        format!(
                            "tuple has {} elements but the type has {}",
                            items.len(),
                            cols.len()
                        ),
                    );
                    return Vec::new();
                }
                let mut row = Vec::new();
                for (i, it) in items.iter().enumerate() {
                    match self.atom(it, &cols[i], &format!("{path}.#tup[{i}]")) {
                        Some(a) => row.push(a),
                        None => return Vec::new(),
                    }
                }
                vec![row]
            }
            Shape::Map(pairs) => {
                let mut out = Vec::new();
                for (i, (k, val)) in pairs.iter().enumerate() {
                    let p = format!("{path}.#map[{i}]");
                    if cols.len() == 1 {
                        // 集合を `Set -> Bool` のマップで書いたもの: 値が true のキーだけを含む
                        match val {
                            Value::Bool(true) => {
                                if let Some(a) = self.atom(k, &cols[0], &p) {
                                    out.push(vec![a]);
                                }
                            }
                            Value::Bool(false) => {}
                            _ => self.bad(
                                E_ITF_VALUE,
                                &p,
                                "1 つの atom の値が要るところに、マップがあります（値が真偽値のマップだけ、集合として読めます）".into(),
                                "a map where a single atom is expected (only boolean-valued maps read as sets)".into(),
                            ),
                        }
                    } else {
                        let key = self.atom(k, &cols[0], &format!("{p}.key"));
                        let tails = self.rows(val, &cols[1..], false, &format!("{p}.value"));
                        if let Some(key) = key {
                            for t in tails {
                                let mut row = vec![key.clone()];
                                row.extend(t);
                                out.push(row);
                            }
                        }
                    }
                }
                out
            }
            Shape::Record(m) => {
                let pairs: Vec<(Value, &Value)> = m
                    .iter()
                    .map(|(k, v)| (Value::String(k.clone()), v))
                    .collect();
                let mut out = Vec::new();
                for (k, val) in pairs {
                    let p = format!("{path}.{}", k.as_str().unwrap_or_default());
                    if cols.len() == 1 {
                        match val {
                            Value::Bool(true) => {
                                if let Some(a) = self.atom(&k, &cols[0], &p) {
                                    out.push(vec![a]);
                                }
                            }
                            Value::Bool(false) => {}
                            _ => self.bad(
                                E_ITF_VALUE,
                                &p,
                                "1 つの atom の値が要るところに、レコードがあります".into(),
                                "a record where a single atom is expected".into(),
                            ),
                        }
                    } else {
                        let key = self.atom(&k, &cols[0], &p);
                        let tails = self.rows(val, &cols[1..], false, &p);
                        if let Some(key) = key {
                            for t in tails {
                                let mut row = vec![key.clone()];
                                row.extend(t);
                                out.push(row);
                            }
                        }
                    }
                }
                out
            }
        }
    }

    /// フィールドの 1 状態の値（行の配列）。`None` は未知（`#unserializable`）。
    fn field_value(
        &mut self,
        f: FieldId,
        owner: &Option<String>,
        v: &Value,
        path: &str,
    ) -> Option<Vec<Vec<Value>>> {
        if matches!(shape(v), Shape::Unserializable) {
            return None;
        }
        let model = self.model;
        let fd = model.field(f);
        let cols = field_cols(model, f);
        let tail = &cols[1..];
        let mut out: Vec<Vec<Value>> = Vec::new();
        let by_owner =
            |me: &mut Self, ok: Value, val: &Value, p: &str, out: &mut Vec<Vec<Value>>| {
                for t in me.rows(val, tail, fd.seq, p) {
                    let mut row = vec![ok.clone()];
                    row.extend(t);
                    out.push(row);
                }
            };
        match shape(v) {
            Shape::Map(pairs) => {
                for (i, (k, val)) in pairs.iter().enumerate() {
                    let p = format!("{path}.#map[{i}]");
                    if let Some(ok) = self.atom(k, &cols[0], &format!("{p}.key")) {
                        by_owner(self, ok, val, &format!("{p}.value"), &mut out);
                    }
                }
            }
            Shape::Record(m) => {
                for (k, val) in m {
                    let p = format!("{path}.{k}");
                    if let Some(ok) = self.atom(&Value::String(k.clone()), &cols[0], &p) {
                        by_owner(self, ok, val, &p, &mut out);
                    }
                }
            }
            Shape::Set(_) | Shape::List(_) | Shape::Tup(_) => {
                out = self.rows(v, &cols, false, path);
            }
            Shape::Lit => {
                // 持ち主が 1 つだけ（`one sig`）のフィールドの値そのもの
                let owner_name = match owner {
                    Some(o) => Some(o.clone()),
                    None if fd_owner_is_one(model, fd.owner) => {
                        Some(model.sig(fd.owner).name.clone())
                    }
                    None => None,
                };
                match owner_name {
                    Some(o) => {
                        let ok = Value::String(self.rename(&o));
                        by_owner(self, ok, v, path, &mut out);
                    }
                    None => self.bad(
                        E_ITF_VALUE,
                        path,
                        format!(
                            "フィールド {}.{} の値が 1 つの atom です。持ち主が決まりません（`one sig` の持ち主だけ省けます）。ITF の値をマップ（持ち主 → 値）にするか、写像ファイルの `vars` に {{\"to\": .., \"owner\": \"atom\"}} と書いてください",
                            model.sig(fd.owner).name,
                            fd.name
                        ),
                        format!("the value of {}.{} is a single atom; the owner is unknown (give a map owner -> value or set `owner` in the map file)", model.sig(fd.owner).name, fd.name),
                    ),
                }
            }
            Shape::Bad(ja, en) => self.bad(E_ITF_VALUE, path, ja, en),
            Shape::Unserializable => {}
        }
        Some(sorted_rows(out))
    }

    /// `var sig` の所属（atom の名前の配列）。`None` は未知。
    fn sig_value(&mut self, s: SigId, v: &Value, path: &str) -> Option<Vec<String>> {
        if matches!(shape(v), Shape::Unserializable) {
            return None;
        }
        let col = ColType::of(Base::Sig(self.model.root_of(s)));
        let mut names: BTreeSet<String> = BTreeSet::new();
        let one = [col];
        // 所属の宣言: 名前をそのまま使い、sig の判定は後の行の側で行う
        let items: Vec<Value> = match shape(v) {
            Shape::Set(a) | Shape::List(a) => a.clone(),
            Shape::Map(pairs) => pairs
                .iter()
                .filter(|(_, b)| **b == Value::Bool(true))
                .map(|(k, _)| (*k).clone())
                .collect(),
            Shape::Record(m) => m
                .iter()
                .filter(|(_, b)| **b == Value::Bool(true))
                .map(|(k, _)| Value::String(k.clone()))
                .collect(),
            Shape::Lit => vec![v.clone()],
            Shape::Bad(ja, en) => {
                self.bad(E_ITF_VALUE, path, ja, en);
                Vec::new()
            }
            _ => {
                self.bad(
                    E_ITF_VALUE,
                    path,
                    format!(
                        "sig {} の所属は、atom の集合で書いてください",
                        self.model.sig(s).name
                    ),
                    "membership of a sig must be a set of atoms".into(),
                );
                Vec::new()
            }
        };
        for (i, it) in items.iter().enumerate() {
            match as_lit(it) {
                Some(Lit::Str(n)) => {
                    names.insert(self.rename(&n));
                }
                _ => {
                    let _ = &one;
                    self.bad(
                        E_ITF_VALUE,
                        &format!("{path}[{i}]"),
                        "sig の所属の要素は atom の名前（文字列）でなければなりません".into(),
                        "members of a sig must be atom names".into(),
                    );
                }
            }
        }
        Some(names.into_iter().collect())
    }
}

fn fd_owner_is_one(model: &Model, s: SigId) -> bool {
    model.sig(s).mult == Some(SigMult::One) && model.sig(s).enum_kind.is_none()
}

fn sorted_rows(mut rows: Vec<Vec<Value>>) -> Vec<Vec<Value>> {
    rows.sort_by_key(|r| Value::Array(r.clone()).to_string());
    rows.dedup();
    rows
}

fn rows_json(rows: &[Vec<Value>]) -> Value {
    Value::Array(rows.iter().map(|r| Value::Array(r.clone())).collect())
}

fn syntax(path: &str, ja: impl Into<String>, en: impl Into<String>) -> LogError {
    err(E_ITF_SYNTAX, path, ja, en)
}

/// ITF のトレースを、uso800 のログに写す。`map` は写像ファイルの JSON（なければ、名前が同じものを自動で対応させる）。
///
/// 誤りがあれば（見つかったもの）すべて `Err`。`warnings` は、無視したこと（`loop`・仕様にない action の名前）。
pub fn itf_to_log(
    model: &Model,
    itf: &Value,
    map: Option<&Value>,
) -> Result<ItfImport, Vec<LogError>> {
    let mut errs: Vec<LogError> = Vec::new();
    let mapf = match map {
        Some(m) => parse_map(m, &mut errs),
        None => MapFile::default(),
    };
    let Some(top) = itf.as_object() else {
        errs.push(syntax(
            "$",
            "ITF のトレースは JSON のオブジェクトでなければなりません",
            "an ITF trace must be a JSON object",
        ));
        return Err(errs);
    };
    for k in top.keys() {
        if !["#meta", "params", "vars", "states", "loop"].contains(&k.as_str()) {
            errs.push(syntax(
                k,
                format!("知らないキー「{k}」です（#meta・params・vars・states・loop）"),
                format!("unknown key `{k}` (#meta, params, vars, states, loop)"),
            ));
        }
    }
    let str_list = |key: &str, errs: &mut Vec<LogError>| -> Vec<String> {
        match top.get(key) {
            None => Vec::new(),
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|x| match x.as_str() {
                    Some(s) => Some(s.to_string()),
                    None => {
                        errs.push(syntax(
                            key,
                            format!("`{key}` は文字列の配列でなければなりません"),
                            format!("`{key}` must be an array of strings"),
                        ));
                        None
                    }
                })
                .collect(),
            Some(_) => {
                errs.push(syntax(
                    key,
                    format!("`{key}` は文字列の配列でなければなりません"),
                    format!("`{key}` must be an array of strings"),
                ));
                Vec::new()
            }
        }
    };
    let mut vars = str_list("vars", &mut errs);
    if !top.contains_key("vars") {
        errs.push(syntax(
            "vars",
            "`vars`（変数の名前の配列）がありません",
            "`vars` (an array of variable names) is missing",
        ));
    }
    for p in str_list("params", &mut errs) {
        if !vars.contains(&p) {
            vars.push(p);
        }
    }
    let states: Vec<&Value> = match top.get("states") {
        Some(Value::Array(a)) => a.iter().collect(),
        _ => {
            errs.push(syntax(
                "states",
                "`states`（状態の配列）がありません",
                "`states` (an array of states) is missing",
            ));
            Vec::new()
        }
    };
    if top.contains_key("states") && states.is_empty() && errs.is_empty() {
        errs.push(syntax(
            "states",
            "状態が 1 つもありません",
            "there are no states",
        ));
    }
    for (i, st) in states.iter().enumerate() {
        match st.as_object() {
            None => errs.push(syntax(
                &format!("states[{i}]"),
                "状態は JSON のオブジェクトでなければなりません",
                "a state must be a JSON object",
            )),
            Some(o) => {
                for v in &vars {
                    if !o.contains_key(v) && v != MBT_ACTION && v != MBT_PICKS {
                        errs.push(syntax(
                            &format!("states[{i}]"),
                            format!("変数「{v}」の値がありません（`vars` に書いた変数は、すべての状態に必要です）"),
                            format!("variable `{v}` has no value (every state must define all `vars`)"),
                        ));
                        break;
                    }
                }
            }
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    let n = states.len();

    // メタ（uso800 が書いた ITF にある、往復のための情報）
    let meta = top
        .get("#meta")
        .and_then(|m| m.get("uso800"))
        .and_then(Value::as_object);
    let mut meta_sigs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut meta_bits: Option<i64> = None;
    let mut log_meta: Map<String, Value> = Map::new();
    if let Some(mt) = meta {
        if let Some(ss) = mt.get("sigs").and_then(Value::as_object) {
            for (k, v) in ss {
                if let Some(a) = v.as_array() {
                    meta_sigs.insert(
                        k.clone(),
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect(),
                    );
                }
            }
        }
        meta_bits = mt.get("bits").and_then(Value::as_i64);
        if let Some(lm) = mt.get("log_meta").and_then(Value::as_object) {
            for (k, v) in lm {
                if META_KEYS.contains(&k.as_str()) {
                    log_meta.insert(k.clone(), v.clone());
                }
            }
        }
    }
    let bits = mapf.bits.or(meta_bits);
    let mut imp = Imp {
        model,
        map: mapf,
        errs: Vec::new(),
        warns: Vec::new(),
        dedicated: model
            .sigs
            .iter()
            .enumerate()
            .filter(|(i, _)| is_dedicated(model, SigId(*i as u32)))
            .map(|(_, s)| s.name.clone())
            .collect(),
        declared: BTreeSet::new(),
        auto: BTreeMap::new(),
        bits: bits.unwrap_or(DEFAULT_BITS as i64),
    };
    imp.errs.extend(errs);
    // 宣言された sig の atom（写像 > メタ）
    let mut sigs_decl: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (s, names) in meta_sigs.iter().chain(imp.map.sigs.clone().iter()) {
        if model.find_sig(s).is_none() {
            imp.errs.push(map_err(
                &format!("sigs.{s}"),
                format!("sig「{s}」は仕様にありません"),
                format!("no sig `{s}` in the spec"),
            ));
            continue;
        }
        for nm in names {
            imp.declared.insert(nm.clone());
            sigs_decl.entry(s.clone()).or_default().insert(nm.clone());
        }
    }

    // 変数 → 仕様
    let mut targets: Vec<(String, VarTarget)> = Vec::new();
    let mut covered_fields: BTreeSet<usize> = BTreeSet::new();
    let mut covered_sigs: BTreeSet<usize> = BTreeSet::new();
    for v in &vars {
        if v == MBT_ACTION || v == MBT_PICKS {
            continue;
        }
        if imp.map.ignore.contains(v) {
            continue;
        }
        let (key, owner) = match imp.map.vars.get(v).cloned() {
            Some(Target::Ignore) => continue,
            Some(Target::Key(k, o)) => (k, o),
            None => (v.clone(), None),
        };
        let explicit = imp.map.vars.contains_key(v);
        match lookup_key(model, &key, &format!("vars[{v}]"), true) {
            Ok(StateKey::Field(f)) => {
                covered_fields.insert(f.index());
                targets.push((v.clone(), VarTarget::Field(f, owner)));
            }
            Ok(StateKey::Sig(s)) => {
                covered_sigs.insert(s.index());
                targets.push((v.clone(), VarTarget::Sig(s)));
            }
            Err(e) => {
                if !explicit && imp.map.ignore_unmapped {
                    continue;
                }
                let mut e = e;
                e.code = E_ITF_MAP;
                if explicit {
                    e.path = format!("map.vars.{v}");
                } else {
                    e.ja = format!(
                        "ITF の変数「{v}」に対応する仕様のフィールド・var sig がありません。写像ファイルの `vars` に {{\"{v}\": \"フィールド名\"}} と書くか、無視するなら `ignore` に書いてください（{}）",
                        e.ja
                    );
                    e.en = format!(
                        "ITF variable `{v}` has no matching field or var sig in the spec; map it in `vars` or list it in `ignore` ({})",
                        e.en
                    );
                    e.path = format!("vars[{v}]");
                }
                imp.errs.push(e);
            }
        }
    }

    // loop
    let mut warns: Vec<LogError> = Vec::new();
    if let Some(l) = top.get("loop") {
        let li = match l {
            Value::Number(x) => x.as_i64(),
            Value::Object(m) => m
                .get("#bigint")
                .and_then(Value::as_str)
                .and_then(|s| s.parse().ok()),
            _ => None,
        };
        match li {
            Some(i) if i >= 0 && (i as usize) < n => {
                if i as usize != n - 1 {
                    warns.push(err(
                        W_ITF_NOTE,
                        "loop",
                        format!("`loop` = {i}（状態 {i} から最後の状態へ戻る輪）は、有限のログとして扱います（輪は調べません。最後の状態が無限に続くものとして読みます）"),
                        format!("`loop` = {i} is treated as a finite log (the lasso is not checked; the last state is read as repeating forever)"),
                    ));
                }
            }
            _ => imp.errs.push(syntax(
                "loop",
                format!("`loop` は 0 以上 {} 未満の整数でなければなりません", n),
                format!("`loop` must be an integer in 0..{n}"),
            )),
        }
    }

    // var sig の所属を先に読む（atom の宣言になる）
    let mut sig_members: BTreeMap<(usize, usize), Option<Vec<String>>> = BTreeMap::new();
    for (name, t) in &targets {
        if let VarTarget::Sig(s) = t {
            for (i, st) in states.iter().enumerate() {
                let p = format!("states[{i}].{name}");
                let m = imp.sig_value(*s, &st[name], &p);
                if let Some(ns) = &m {
                    for x in ns {
                        imp.declared.insert(x.clone());
                    }
                }
                sig_members.insert((s.index(), i), m);
            }
        }
    }

    // フィールドの値
    let mut field_rows: BTreeMap<(usize, usize), Option<Vec<Vec<Value>>>> = BTreeMap::new();
    for (name, t) in &targets {
        if let VarTarget::Field(f, owner) = t {
            let varying = field_varying(model, model.field(*f));
            let upto = if varying { n } else { n.min(1) };
            for (i, st) in states.iter().enumerate().take(upto) {
                let p = format!("states[{i}].{name}");
                let r = imp.field_value(*f, owner, &st[name], &p);
                field_rows.insert((f.index(), i), r);
            }
            if !varying {
                // 変わらないフィールドは、状態 0 の値を使い、ほかの状態が同じかを確かめる
                let first = field_rows.get(&(f.index(), 0)).cloned().flatten();
                for (i, st) in states.iter().enumerate().skip(1) {
                    if st[name] != states[0][name] {
                        let p = format!("states[{i}].{name}");
                        let r = imp.field_value(*f, owner, &st[name], &p);
                        if let (Some(a), Some(b)) = (&first, &r)
                            && a != b
                        {
                            let fd = model.field(*f);
                            imp.bad(
                                E_ITF_STATIC,
                                &p,
                                format!(
                                    "フィールド {}.{} は `var` でないので状態によって変わらないはずですが、状態 0 と値が違います（仕様の側を `var` にするか、実装のログを確かめてください）",
                                    model.sig(fd.owner).name, fd.name
                                ),
                                format!("field {}.{} is not `var` so it must not change, but state {i} differs from state 0", model.sig(fd.owner).name, fd.name),
                            );
                        }
                    }
                }
            }
        }
    }

    // action
    let mut actions: Vec<Value> = Vec::new();
    let mut any_action = false;
    for (i, st) in states.iter().enumerate().skip(1) {
        let name_v = st.get(MBT_ACTION);
        let name = match name_v {
            None => None,
            Some(Value::String(s)) if s.is_empty() => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(other) => match as_lit(other) {
                Some(Lit::Str(s)) => Some(s),
                _ => {
                    warns.push(err(
                        W_ITF_NOTE,
                        &format!("states[{i}].{MBT_ACTION}"),
                        "action の名前が文字列ではないので、指定なしとして扱います",
                        "the action name is not a string; treated as unspecified",
                    ));
                    None
                }
            },
        };
        let Some(raw) = name else {
            actions.push(Value::Null);
            continue;
        };
        let nm = imp
            .map
            .actions
            .get(&raw)
            .cloned()
            .unwrap_or_else(|| raw.clone());
        let known = nm == "stutter" || model.actions.iter().any(|a| a.name == nm);
        if !known {
            warns.push(err(
                W_ITF_NOTE,
                &format!("states[{i}].{MBT_ACTION}"),
                format!("action「{raw}」は仕様にありません。指定なし（どの action でもよい）として扱います（名前が違うなら、写像ファイルの `actions` に {{\"{raw}\": \"仕様の名前\"}} と書いてください）"),
                format!("action `{raw}` is not in the spec; treated as unspecified (use `actions` in the map file to rename it)"),
            ));
            actions.push(Value::Null);
            continue;
        }
        any_action = true;
        let mut o = Map::new();
        o.insert("name".into(), Value::String(nm.clone()));
        if let Some(ai) = model.actions.iter().position(|a| a.name == nm)
            && let Some(picks) = st.get(MBT_PICKS)
        {
            let args = imp.picks(ai, picks, &format!("states[{i}].{MBT_PICKS}"));
            if !args.is_empty() {
                o.insert("args".into(), Value::Object(args));
            }
        }
        actions.push(Value::Object(o));
    }

    if !imp.errs.is_empty() {
        return Err(imp.errs);
    }

    // ログを組み立てる
    let mut log = Map::new();
    for (k, v) in &log_meta {
        log.insert(k.clone(), v.clone());
    }
    // sigs
    let mut sigs: BTreeMap<String, BTreeSet<String>> = sigs_decl;
    for (s, names) in &imp.auto {
        sigs.entry(s.clone())
            .or_default()
            .extend(names.iter().cloned());
    }
    for (name, t) in &targets {
        let _ = name;
        if let VarTarget::Sig(s) = t
            && !sig_varying(model, *s)
        {
            let e = sigs.entry(model.sig(*s).name.clone()).or_default();
            for i in 0..n {
                if let Some(Some(ns)) = sig_members.get(&(s.index(), i)) {
                    e.extend(ns.iter().cloned());
                }
            }
        }
    }
    if !sigs.is_empty() {
        let mut m = Map::new();
        for (s, names) in sigs {
            m.insert(
                s,
                Value::Array(names.into_iter().map(Value::String).collect()),
            );
        }
        log.insert("sigs".into(), Value::Object(m));
    }
    // static・states・unobserved
    let mut statics = Map::new();
    let mut st_objs: Vec<Map<String, Value>> = (0..n).map(|_| Map::new()).collect();
    let mut unobserved: BTreeSet<String> = BTreeSet::new();
    for (i, fd) in model.fields.iter().enumerate() {
        let f = FieldId(i as u32);
        let key = field_key(model, f);
        let varying = field_varying(model, fd);
        if !covered_fields.contains(&i) {
            if !imp.map.missing_empty {
                unobserved.insert(key);
            }
            continue;
        }
        if varying {
            for (t, st) in st_objs.iter_mut().enumerate() {
                let v = match field_rows.get(&(i, t)).cloned().flatten() {
                    Some(r) => rows_json(&r),
                    None => Value::Null,
                };
                st.insert(key.clone(), v);
            }
        } else {
            let v = match field_rows.get(&(i, 0)).cloned().flatten() {
                Some(r) => rows_json(&r),
                None => Value::Null,
            };
            statics.insert(key, v);
        }
    }
    for (i, sg) in model.sigs.iter().enumerate() {
        let s = SigId(i as u32);
        if !sig_varying(model, s) || is_dedicated(model, s) || sg.enum_kind.is_some() {
            continue;
        }
        let key = sig_key(model, s);
        if !covered_sigs.contains(&i) {
            if !imp.map.missing_empty {
                unobserved.insert(key);
            }
            continue;
        }
        for (t, st) in st_objs.iter_mut().enumerate() {
            let v = match sig_members.get(&(i, t)).cloned().flatten() {
                Some(ns) => Value::Array(ns.into_iter().map(Value::String).collect()),
                None => Value::Null,
            };
            st.insert(key.clone(), v);
        }
    }
    if !statics.is_empty() {
        log.insert("static".into(), Value::Object(statics));
    }
    log.insert(
        "states".into(),
        Value::Array(st_objs.into_iter().map(Value::Object).collect()),
    );
    if any_action {
        log.insert("actions".into(), Value::Array(actions));
    }
    if let Some(b) = bits {
        log.insert("bits".into(), Value::from(b));
    }
    if !unobserved.is_empty() {
        log.insert(
            "unobserved".into(),
            Value::Array(unobserved.into_iter().map(Value::String).collect()),
        );
    }
    warns.extend(imp.warns);
    Ok(ItfImport {
        log: Value::Object(log),
        warnings: warns,
    })
}

impl Imp<'_> {
    /// `mbt::nondetPicks` の選択値を、action の引数にする。
    fn picks(&mut self, ai: usize, picks: &Value, path: &str) -> Map<String, Value> {
        let model = self.model;
        let act = &model.actions[ai];
        let mut out = Map::new();
        let rec = match shape(picks) {
            Shape::Record(m) => m,
            _ => {
                self.warns.push(err(
                    W_ITF_NOTE,
                    path,
                    "nondetPicks がレコードではないので、引数は指定なしにします",
                    "nondetPicks is not a record; arguments are left unspecified",
                ));
                return out;
            }
        };
        for p in &act.params {
            let lv = model.var(*p);
            let pick = self
                .map
                .args
                .get(&act.name)
                .and_then(|m| m.get(&lv.name))
                .cloned()
                .unwrap_or_else(|| lv.name.clone());
            let Some(raw) = rec.get(&pick) else { continue };
            // 値が `Option`（`Some`・`None` の和型）なら開く
            let val: &Value = match raw {
                Value::Object(m)
                    if m.len() == 2 && m.get("tag").and_then(Value::as_str) == Some("None") =>
                {
                    continue;
                }
                Value::Object(m)
                    if m.len() == 2
                        && m.get("tag").and_then(Value::as_str) == Some("Some")
                        && m.contains_key("value") =>
                {
                    &m["value"]
                }
                other => other,
            };
            let cols = cols_of_sort(&lv.sort);
            let pp = format!("{path}.{pick}");
            let arg = if lv.seq {
                let r = self.rows(val, &cols, true, &pp);
                // 列の引数は要素の並び
                let mut rs = r;
                rs.sort_by_key(|row| row[0].as_i64().unwrap_or(0));
                Some(Value::Array(
                    rs.into_iter().map(|mut row| row.remove(1)).collect(),
                ))
            } else if cols.len() > 1 {
                Some(rows_json(&self.rows(val, &cols, false, &pp)))
            } else if matches!(shape(val), Shape::Set(_) | Shape::List(_) | Shape::Map(_)) {
                let r = self.rows(val, &cols, false, &pp);
                Some(Value::Array(
                    r.into_iter().map(|mut row| row.remove(0)).collect(),
                ))
            } else {
                self.atom(val, &cols[0], &pp)
            };
            if let Some(a) = arg {
                out.insert(lv.name.clone(), a);
            }
        }
        out
    }
}

// ---- 書く ----

fn itf_atom(a: &Value) -> Value {
    match a {
        Value::Number(n) => json!({ "#bigint": n.to_string() }),
        Value::Object(m) if m.len() == 1 && m.contains_key("str") => m["str"].clone(),
        other => other.clone(),
    }
}

fn itf_set(items: Vec<Value>) -> Value {
    json!({ "#set": items })
}

fn itf_map(pairs: Vec<(Value, Value)>) -> Value {
    json!({ "#map": pairs.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>() })
}

fn field_to_itf(model: &Model, f: FieldId, rows: &[Value]) -> Value {
    let fd = model.field(f);
    let rows: Vec<Vec<Value>> = if fd.seq {
        expand_seq_rows(rows)
    } else {
        rows.to_vec()
    }
    .iter()
    .filter_map(|r| r.as_array().cloned())
    .collect();
    // 持ち主ごと（出てきた順）
    let mut owners: Vec<Value> = Vec::new();
    let mut groups: Vec<Vec<Vec<Value>>> = Vec::new();
    for r in rows {
        if r.is_empty() {
            continue;
        }
        let pos = owners.iter().position(|o| *o == r[0]).unwrap_or_else(|| {
            owners.push(r[0].clone());
            groups.push(Vec::new());
            owners.len() - 1
        });
        groups[pos].push(r[1..].to_vec());
    }
    let single = fd.arity == 2 && matches!(fd.mult, DeclMult::One | DeclMult::Lone) && !fd.seq;
    let mut pairs = Vec::new();
    for (o, g) in owners.iter().zip(groups) {
        let v = if fd.seq {
            let mut idx: Vec<(i64, Value)> = Vec::new();
            let mut ok = true;
            for t in &g {
                match (t.first().and_then(Value::as_i64), t.get(1)) {
                    (Some(i), Some(x)) if t.len() == 2 => idx.push((i, x.clone())),
                    _ => ok = false,
                }
            }
            idx.sort_by_key(|(i, _)| *i);
            if ok && idx.iter().enumerate().all(|(k, (i, _))| *i == k as i64) {
                Value::Array(idx.into_iter().map(|(_, x)| itf_atom(&x)).collect())
            } else {
                itf_set(
                    g.iter()
                        .map(|t| json!({ "#tup": t.iter().map(itf_atom).collect::<Vec<_>>() }))
                        .collect(),
                )
            }
        } else if single && g.len() == 1 {
            itf_atom(&g[0][0])
        } else if fd.arity == 2 {
            itf_set(g.iter().map(|t| itf_atom(&t[0])).collect())
        } else {
            itf_set(
                g.iter()
                    .map(|t| json!({ "#tup": t.iter().map(itf_atom).collect::<Vec<_>>() }))
                    .collect(),
            )
        };
        pairs.push((itf_atom(o), v));
    }
    itf_map(pairs)
}

fn arg_to_itf(lv: &LocalVar, v: &Value) -> Value {
    match v {
        Value::Array(xs) if lv.seq => Value::Array(xs.iter().map(itf_atom).collect()),
        Value::Array(xs) => itf_set(
            xs.iter()
                .map(|x| match x {
                    Value::Array(t) => {
                        json!({ "#tup": t.iter().map(itf_atom).collect::<Vec<_>>() })
                    }
                    a => itf_atom(a),
                })
                .collect(),
        ),
        a => itf_atom(a),
    }
}

/// ログを ITF にする。ログは先に仕様に結びつけて確かめる（誤りがあれば `Err`）。並行のログ（`nodes`）は書けない。
pub fn log_to_itf(model: &Model, log: &Value) -> Result<Value, Vec<LogError>> {
    if crate::concurrent::is_concurrent(log) {
        return Err(vec![err(
            E_ITF_SYNTAX,
            "nodes",
            "並行・分散のログ（`nodes`）は ITF にできません（ITF は 1 本のトレースで、ノードをまたぐ順序を持たないため）。`uso800 trace` で並べた `merge.merged_log` を渡してください",
            "concurrent logs (`nodes`) cannot be written as ITF; pass `merge.merged_log` from `uso800 trace`",
        )]);
    }
    resolve(model, log)?;
    let obj = log.as_object().cloned().unwrap_or_default();
    let n = obj
        .get("states")
        .and_then(Value::as_array)
        .map_or(1, Vec::len);
    // 書かれたキーを仕様のフィールド・sig に結びつける
    let mut static_vals: BTreeMap<usize, Value> = BTreeMap::new();
    if let Some(Value::Object(m)) = obj.get("static") {
        for (k, v) in m {
            if let Ok(StateKey::Field(f)) = lookup_key(model, k, "static", false) {
                static_vals.insert(f.index(), v.clone());
            }
        }
    }
    let mut state_vals: Vec<(BTreeMap<usize, Value>, BTreeMap<usize, Value>)> = Vec::new();
    for t in 0..n {
        let mut fs = BTreeMap::new();
        let mut ss = BTreeMap::new();
        if let Some(Value::Object(m)) = obj
            .get("states")
            .and_then(Value::as_array)
            .and_then(|a| a.get(t))
        {
            for (k, v) in m {
                match lookup_key(model, k, "states", true) {
                    Ok(StateKey::Field(f)) => {
                        fs.insert(f.index(), v.clone());
                    }
                    Ok(StateKey::Sig(s)) => {
                        ss.insert(s.index(), v.clone());
                    }
                    Err(_) => {}
                }
            }
        }
        state_vals.push((fs, ss));
    }
    let mut unobs_fields: BTreeSet<usize> = BTreeSet::new();
    let mut unobs_sigs: BTreeSet<usize> = BTreeSet::new();
    if let Some(Value::Array(u)) = obj.get("unobserved") {
        for k in u.iter().filter_map(Value::as_str) {
            match lookup_key(model, k, "unobserved", true) {
                Ok(StateKey::Field(f)) => {
                    unobs_fields.insert(f.index());
                }
                Ok(StateKey::Sig(s)) => {
                    unobs_sigs.insert(s.index());
                }
                Err(_) => {}
            }
        }
    }
    let unserializable = json!({ "#unserializable": "unknown" });
    let mut vars: Vec<String> = Vec::new();
    let mut states: Vec<Map<String, Value>> = (0..n).map(|_| Map::new()).collect();
    for (i, sg) in model.sigs.iter().enumerate() {
        let s = SigId(i as u32);
        if !sig_varying(model, s)
            || is_dedicated(model, s)
            || sg.enum_kind.is_some()
            || unobs_sigs.contains(&i)
        {
            continue;
        }
        let key = sig_key(model, s);
        vars.push(key.clone());
        for (t, st) in states.iter_mut().enumerate() {
            let v = match state_vals[t].1.get(&i) {
                Some(Value::Null) => unserializable.clone(),
                Some(Value::Array(a)) => itf_set(a.iter().map(itf_atom).collect()),
                _ => itf_set(Vec::new()),
            };
            st.insert(key.clone(), v);
        }
    }
    for (i, fd) in model.fields.iter().enumerate() {
        if unobs_fields.contains(&i) {
            continue;
        }
        let f = FieldId(i as u32);
        let key = field_key(model, f);
        vars.push(key.clone());
        let varying = field_varying(model, fd);
        for (t, st) in states.iter_mut().enumerate() {
            let raw = if varying {
                state_vals[t].0.get(&i)
            } else {
                static_vals.get(&i)
            };
            let v = match raw {
                Some(Value::Null) => unserializable.clone(),
                Some(Value::Array(a)) => field_to_itf(model, f, a),
                _ => itf_map(Vec::new()),
            };
            st.insert(key.clone(), v);
        }
    }
    // action
    if let Some(Value::Array(acts)) = obj.get("actions") {
        vars.push(MBT_ACTION.into());
        vars.push(MBT_PICKS.into());
        for (t, st) in states.iter_mut().enumerate() {
            let a = if t == 0 { None } else { acts.get(t - 1) };
            match a {
                Some(Value::Object(m)) => {
                    let name = m.get("name").and_then(Value::as_str).unwrap_or("");
                    st.insert(MBT_ACTION.into(), Value::String(name.to_string()));
                    let mut picks = Map::new();
                    if let (Some(Value::Object(args)), Some(ai)) = (
                        m.get("args"),
                        model.actions.iter().position(|x| x.name == name),
                    ) {
                        for (pn, pv) in args {
                            if let Some(p) = model.actions[ai]
                                .params
                                .iter()
                                .find(|p| model.var(**p).name == *pn)
                            {
                                picks.insert(pn.clone(), arg_to_itf(model.var(*p), pv));
                            }
                        }
                    }
                    st.insert(MBT_PICKS.into(), Value::Object(picks));
                }
                _ => {
                    st.insert(
                        MBT_ACTION.into(),
                        Value::String(if t == 0 { "init".into() } else { String::new() }),
                    );
                    st.insert(MBT_PICKS.into(), Value::Object(Map::new()));
                }
            }
        }
    }
    // メタ
    let mut u = Map::new();
    if let Some(s) = obj.get("sigs") {
        u.insert("sigs".into(), s.clone());
    }
    if let Some(b) = obj.get("bits") {
        u.insert("bits".into(), b.clone());
    }
    let mut lm = Map::new();
    for k in META_KEYS {
        if let Some(v) = obj.get(*k) {
            lm.insert((*k).to_string(), v.clone());
        }
    }
    if !lm.is_empty() {
        u.insert("log_meta".into(), Value::Object(lm));
    }
    let mut meta = Map::new();
    meta.insert("format".into(), json!("ITF"));
    meta.insert(
        "source".into(),
        json!(format!("uso800 {}", env!("CARGO_PKG_VERSION"))),
    );
    meta.insert("uso800".into(), Value::Object(u));
    Ok(json!({
        "#meta": Value::Object(meta),
        "vars": vars,
        "states": states.into_iter().map(Value::Object).collect::<Vec<_>>(),
    }))
}

// ---- 検査 ----

/// ITF のテキストを読んで、`trace` と同じ検査にかける。`map_text` は写像ファイルのテキスト（なければ自動の対応）。
///
/// 読み込みに失敗したら `invalid_log`（E0720〜E0725。位置は ITF の JSON の位置）。警告（`loop` など）は結果の `diagnostics` に足す。
/// 検査の状態の番号は ITF の状態の番号と同じ。
pub fn check_itf_text<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    itf_file: &str,
    itf_text: &str,
    map_text: Option<(&str, &str)>,
    opts: &MergeOptions,
) -> TraceCheckJson {
    let itf: Value = match serde_json::from_str(itf_text) {
        Ok(v) => v,
        Err(_) => {
            // JSON として読めない: ログの読み込みと同じ誤り（E0701。行・桁つき）
            return check_log_text_opts::<B>(model, src, warnings, itf_file, itf_text, opts);
        }
    };
    let map: Option<Value> = match map_text {
        None => None,
        Some((file, t)) => match serde_json::from_str(t) {
            Ok(v) => Some(v),
            Err(e) => {
                let le = err(
                    E_ITF_MAP,
                    "$",
                    format!(
                        "写像ファイル {file} が JSON として読めません（{} 行 {} 桁）: {e}",
                        e.line(),
                        e.column()
                    ),
                    format!(
                        "the map file {file} is not valid JSON (line {}, column {}): {e}",
                        e.line(),
                        e.column()
                    ),
                );
                return invalid_log_result(src, warnings, vec![le.to_diag(file)]);
            }
        },
    };
    match itf_to_log(model, &itf, map.as_ref()) {
        Err(es) => invalid_log_result(
            src,
            warnings,
            es.iter().map(|e| e.to_diag(itf_file)).collect(),
        ),
        Ok(imp) => {
            let mut r = check_log_opts::<B>(model, src, warnings, itf_file, &imp.log, opts);
            let mut extra: Vec<DiagnosticJson> = imp
                .warnings
                .iter()
                .map(|w| warning_diag(w, itf_file))
                .collect();
            extra.append(&mut r.diagnostics);
            r.diagnostics = extra;
            r
        }
    }
}
