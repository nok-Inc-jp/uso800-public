//! 実装のログ（状態の列）と仕様のずれを見つける（Round 12 の I2: トレースの検査）。
//!
//! 実装が出したログ（JSON）が、仕様で許される動きかを調べる。ログの値はすべて与えられているので、
//! SAT は使わず、評価器（`eval`）で直接調べる。調べること（[案]。`docs/spec/conformance.md`）:
//!
//! 1. 各状態で、構造の制約（sig の階層・多重度・フィールドの型と多重度）と `invariant`
//! 2. 状態 0 で `init`
//! 3. 各遷移（状態 `t` → `t+1`）が、仕様のどれかの action（引数・フレーム込み）か stuttering（`option stutter` が
//!    許すとき）で説明できること。ログに `actions` があれば、`t` 番目の遷移はその action に限って調べる
//!
//! ログは有限なので、最後の状態から先の遷移と、活性（`eventually` など）は調べない。
//! 時相演算子を含む `invariant` と `init` は、最後の状態が無限に繰り返される（stuttering で延ばした）ものとして評価する。
//!
//! ログの形（`sigs`・`static`・`states`・`actions`）は [`resolve`] が読む。生成するテスト（`testgen`）も同じ形で出すので、
//! 実装が再生したログをそのまま `uso800 trace` に渡して往復で確かめられる。

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;
use serde_json::{Map, Value, json};
use uso800_syntax::diag::SpanJson;
use uso800_syntax::{Diagnostic, DiagnosticJson, LineIndex, Severity, Span};

use crate::bitvec::MAX_WIDTH;
use crate::bounds::{
    Bounds, DEFAULT_BITS, IntAtoms, MAX_ATOMS, ShownScope, SigBound, StrAtoms, Universe,
};
use crate::eval::{
    ActionFailure, EvalError, Evaluator, ForallWitness, FrameDiff, FrameTarget, RelVal, Tuple,
};
use crate::instance::{Instance, string_label};
use crate::model::*;
use crate::partial::{PartialFailure, PartialJson, check_partial};
use crate::result::{
    ActionJson, BoundsJson, ChangeJson, CommandJson, OrderedMap, SCHEMA_VERSION, SourceInfo,
    SourceJson, ToolJson, ValueJson, sha256_hex,
};
use crate::trace::Trace;
use uso800_sat::SatBackend;

/// ログの JSON の形が違う（オブジェクトでない、キーが足りない・知らない、値の型が違う）。
pub const E_LOG_SYNTAX: &str = "E0701";
/// 仕様にない名前（sig・フィールド・action・引数）、または書き場所が違う。
pub const E_LOG_NAME: &str = "E0702";
/// atom の宣言の矛盾（別の階層の sig に入っている、宣言されていない、名前がぶつかる）。
pub const E_LOG_ATOM: &str = "E0703";
/// タプルの長さ・値の種類（整数・文字列）が合わない。
pub const E_LOG_TUPLE: &str = "E0704";
/// `actions` の長さ・形が合わない。
pub const E_LOG_ACTIONS: &str = "E0705";
/// ログが大きすぎる。
pub const E_LOG_LIMIT: &str = "E0706";

/// ログの上限（状態の数）。
pub const MAX_LOG_STATES: usize = 5000;

/// ログに書いてよいメタ情報のキー（テスト生成の出力と同じ形を受け取れるように、読み飛ばす）。
pub(crate) const META_KEYS: &[&str] = &[
    "schema_version",
    "id",
    "kind",
    "expect",
    "reason",
    "reason_en",
    "description",
    "name",
    "attempt",
    "violates",
    "failed_guards",
    "single_term",
    "guard_kind",
    "comment",
];

// ---- ログの誤り ----

/// ログが読めない理由 1 件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogError {
    pub code: &'static str,
    /// JSON の位置（`states[2].status[0]` など）。
    pub path: String,
    pub ja: String,
    pub en: String,
}

pub(crate) fn err(
    code: &'static str,
    path: &str,
    ja: impl Into<String>,
    en: impl Into<String>,
) -> LogError {
    LogError {
        code,
        path: path.to_string(),
        ja: ja.into(),
        en: en.into(),
    }
}

impl LogError {
    /// 診断 JSON にする（位置はログの JSON の位置を文言に入れる。`file` はログのファイル名）。
    pub fn to_diag(&self, file: &str) -> DiagnosticJson {
        let at = if self.path.is_empty() || self.path == "$" {
            String::new()
        } else {
            format!("（{}）", self.path)
        };
        let at_en = if self.path.is_empty() || self.path == "$" {
            String::new()
        } else {
            format!(" ({})", self.path)
        };
        DiagnosticJson {
            code: self.code.to_string(),
            severity: Severity::Error,
            message: format!("{}{at}", self.ja),
            message_en: format!("{}{at_en}", self.en),
            span: SpanJson {
                file: file.to_string(),
                line: 1,
                col: 1,
                end_line: 1,
                end_col: 1,
            },
            expected: None,
            found: None,
            fix: None,
        }
    }
}

// ---- sig・フィールドが時間で変わるか（翻訳器と同じ規則） ----

/// sig か、その祖先が `var` か。
pub fn sig_varying(model: &Model, s: SigId) -> bool {
    crate::translate::sig_is_varying(model, s)
}

/// フィールドが状態ごとに変わりうるか（`var`、持ち主が変わる sig、型が変わる sig を含む）。
pub fn field_varying(model: &Model, fd: &FieldDef) -> bool {
    if fd.is_var || sig_varying(model, fd.owner) {
        return true;
    }
    let mut v = false;
    fd.ty.walk(&mut |n| {
        if let TExprKind::Sig(s) = &n.kind
            && sig_varying(model, *s)
        {
            v = true;
        }
    });
    v
}

/// sig の原子が自動で決まるもの（`one sig`・enum の値）か。
pub(crate) fn is_dedicated(model: &Model, s: SigId) -> bool {
    let sg = model.sig(s);
    sg.mult == Some(SigMult::One) || sg.enum_kind == Some(EnumKind::EnumValue)
}

fn ancestors(model: &Model, s: SigId) -> Vec<SigId> {
    let mut out = vec![s];
    let mut cur = s;
    for _ in 0..=model.sigs.len() {
        match model.sig(cur).parent {
            Some(p) => {
                out.push(p);
                cur = p;
            }
            None => break,
        }
    }
    out
}

/// ログのフィールドのキー（`name`、同名のフィールドや sig があるときは `Owner.name`）。
pub fn field_key(model: &Model, f: FieldId) -> String {
    let fd = model.field(f);
    let dup = model.find_fields(&fd.name).len() > 1 || model.find_sig(&fd.name).is_some();
    if dup {
        format!("{}.{}", model.sig(fd.owner).name, fd.name)
    } else {
        fd.name.clone()
    }
}

/// ログの `var sig` のキー（同名のフィールドがあるときは `sig:Name`）。
pub fn sig_key(model: &Model, s: SigId) -> String {
    let n = &model.sig(s).name;
    if model.find_fields(n).is_empty() {
        n.clone()
    } else {
        format!("sig:{n}")
    }
}

// ---- 原子の名前 ----

/// 原子の名前（ログに書く名前）。整数・文字列の原子は値そのもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Namer {
    /// sig の原子の番号 → 名前。
    names: Vec<Option<String>>,
}

impl Namer {
    pub fn from_names(names: Vec<Option<String>>) -> Namer {
        Namer { names }
    }

    /// 生成したトレース用の名前: `one sig`・enum の値は sig の名前、ほかは `Sig$k`（どこかの状態にある原子だけ）。
    pub fn for_states(model: &Model, states: &[Instance]) -> Namer {
        let n_sig = states.first().map_or(0, |s| s.root_of.len());
        let mut names: Vec<Option<String>> = vec![None; n_sig];
        let mut counter: BTreeMap<usize, usize> = BTreeMap::new();
        for (a, slot) in names.iter_mut().enumerate() {
            let Some(inst) = states.iter().find(|s| s.is_present(a)) else {
                continue;
            };
            let Some(sig) = inst.most_specific(model, a) else {
                continue;
            };
            let sg = model.sig(sig);
            *slot = Some(if is_dedicated(model, sig) {
                sg.name.clone()
            } else {
                let k = counter.entry(sig.index()).or_insert(0);
                let name = format!("{}${}", sg.name, k);
                *k += 1;
                name
            });
        }
        Namer { names }
    }

    /// 原子 `a` の名前（整数は `3`、文字列は `"text"`）。`inst` は整数・文字列の値を引くのに使う。
    pub fn text(&self, inst: &Instance, a: usize) -> String {
        if let Some(Some(n)) = self.names.get(a) {
            return n.clone();
        }
        if let Some(v) = inst.int_value(a) {
            return v.to_string();
        }
        if let Some(s) = inst.str_value(a) {
            return string_label(s);
        }
        format!("#{a}")
    }

    /// 原子 `a` を JSON の値にする（名前は文字列、整数は数、文字列は `{"str": ".."}`）。
    pub fn json(&self, inst: &Instance, a: usize) -> Value {
        if let Some(Some(n)) = self.names.get(a) {
            return Value::String(n.clone());
        }
        if let Some(v) = inst.int_value(a) {
            return json!(v);
        }
        if let Some(s) = inst.str_value(a) {
            return json!({ "str": s });
        }
        Value::String(format!("#{a}"))
    }
}

// ---- ログを読む ----

/// ログの `actions`（または `attempt`）の 1 件。
#[derive(Clone, Debug)]
pub struct ResolvedAction {
    /// action の名前（`stutter` もある）。
    pub name: String,
    /// `model.actions` の番号。`stutter` は `None`。
    pub index: Option<usize>,
    /// ログに書かれた引数（書かれなかった引数は範囲から数え上げる）。
    pub args: Vec<(VarId, RelVal)>,
}

/// ログで「未知」（`null`、または `unobserved`）と書かれたもの（Round 13 の部分ログ）。
///
/// 未知のセルは、`states[t].field = null`（`var` のフィールド・`var sig` の所属）、`static.field = null`、
/// 最上位の `"unobserved": [...]` で決まる。`var` でないフィールドは全状態で同じなので、全状態に入れる。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unknowns {
    /// 未知のフィールド（状態の番号, `FieldId` の添字）。
    pub fields: BTreeSet<(usize, usize)>,
    /// 未知の `var sig` の所属（状態の番号, `SigId` の添字）。
    pub sigs: BTreeSet<(usize, usize)>,
    /// `unobserved` に書かれたキー（書かれたまま）。
    pub unobserved: Vec<String>,
    /// `null` と書かれたキー（`None` は `static`、`Some(t)` は状態 `t`。書かれたまま）。補ったログを作るのに使う。
    pub null_keys: Vec<(Option<usize>, String)>,
}

impl Unknowns {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.sigs.is_empty()
    }

    pub fn field(&self, t: usize, f: FieldId) -> bool {
        self.fields.contains(&(t, f.index()))
    }

    pub fn sig(&self, t: usize, s: SigId) -> bool {
        self.sigs.contains(&(t, s.index()))
    }
}

/// 仕様に結びつけたログ。
#[derive(Clone, Debug)]
pub struct Resolved {
    pub states: Vec<Instance>,
    pub bounds: Bounds,
    pub namer: Namer,
    /// 遷移ごとの action。ログに `actions` があるときは `states.len() - 1` 個（`null` は `None`）、なければ空。
    pub actions: Vec<Option<ResolvedAction>>,
    pub actions_given: bool,
    /// `attempt`（テスト生成の `step` のケース。トレースの検査では使わない）。
    pub attempt: Option<ResolvedAction>,
    /// 未知のセル（`null`・`unobserved`）。ないときは空（評価器だけで調べる）。
    pub unknown: Unknowns,
    /// 1 つの遷移で試す引数の組の数の上限（既定 [`DEFAULT_MAX_ASSIGNMENTS`]。`--max-assignments`。Round 117）。
    pub max_assignments: usize,
}

/// 1 つの遷移で試す引数の組の数の既定の上限（2^20。Round 117。`docs/research/22-speed-measurements.md`）。
pub const DEFAULT_MAX_ASSIGNMENTS: usize = 1 << 20;

struct Listing {
    sig: SigId,
    names: Vec<String>,
}

pub(crate) enum StateKey {
    Sig(SigId),
    Field(FieldId),
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "真偽値",
        Value::Number(_) => "数",
        Value::String(_) => "文字列",
        Value::Array(_) => "配列",
        Value::Object(_) => "オブジェクト",
    }
}

fn names_of(model: &Model) -> String {
    model
        .sigs
        .iter()
        .map(|s| s.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// 同じ名前のフィールドを持つ sig の `Owner.name` の形の一覧（曖昧な名前の診断の候補）。
fn field_candidates(model: &Model, name: &str) -> Vec<String> {
    model
        .find_fields(name)
        .into_iter()
        .map(|f| format!("{}.{name}", model.sig(model.field(f).owner).name))
        .collect()
}

/// 状態のキーを sig かフィールドに解く。
pub(crate) fn lookup_key(
    model: &Model,
    key: &str,
    path: &str,
    in_state: bool,
) -> Result<StateKey, LogError> {
    if let Some(n) = key.strip_prefix("sig:") {
        return model.find_sig(n).map(StateKey::Sig).ok_or_else(|| {
            err(
                E_LOG_NAME,
                path,
                format!(
                    "sig「{n}」は仕様にありません（あるのは: {}）",
                    names_of(model)
                ),
                format!("no sig `{n}` in the spec"),
            )
        });
    }
    if let Some((owner, name)) = key.split_once('.') {
        let hit = model
            .find_fields(name)
            .into_iter()
            .find(|f| model.sig(model.field(*f).owner).name == owner);
        return hit.map(StateKey::Field).ok_or_else(|| {
            let cands = field_candidates(model, name);
            let (ja_hint, en_hint) = if cands.is_empty() {
                (String::new(), String::new())
            } else {
                (
                    format!(
                        "（「{name}」というフィールドは {} にあります）",
                        cands.join("・")
                    ),
                    format!(" (fields named `{name}`: {})", cands.join(", ")),
                )
            };
            err(
                E_LOG_NAME,
                path,
                format!("フィールド「{key}」は仕様にありません{ja_hint}"),
                format!("no field `{key}` in the spec{en_hint}"),
            )
        });
    }
    let sig = model.find_sig(key);
    let fields = model.find_fields(key);
    match (sig, fields.len()) {
        (Some(_), n) if n > 0 && in_state => Err(err(
            E_LOG_NAME,
            path,
            format!(
                "「{key}」は sig とフィールドの両方の名前です。sig は `sig:{key}`、フィールドは `Owner.{key}` と書いてください"
            ),
            format!("`{key}` is both a sig and a field; write `sig:{key}` or `Owner.{key}`"),
        )),
        (Some(s), _) if in_state => Ok(StateKey::Sig(s)),
        (_, 1) => Ok(StateKey::Field(fields[0])),
        (_, 0) => Err(err(
            E_LOG_NAME,
            path,
            format!(
                "「{key}」は仕様のフィールド{}の名前ではありません",
                if in_state { "・var sig" } else { "" }
            ),
            format!("`{key}` is not a field of the spec"),
        )),
        _ => {
            let cands = field_candidates(model, key);
            Err(err(
                E_LOG_NAME,
                path,
                format!(
                    "フィールド「{key}」は複数の sig にあります。`Owner.{key}` の形で書いてください（書ける形: {}）",
                    cands
                        .iter()
                        .map(|c| format!("`{c}`"))
                        .collect::<Vec<_>>()
                        .join("・")
                ),
                format!(
                    "field `{key}` is ambiguous; write `Owner.{key}` (candidates: {})",
                    cands
                        .iter()
                        .map(|c| format!("`{c}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ))
        }
    }
}

/// 状態の数・原子の宇宙を決める作業用の入れ物。
struct Atoms {
    names: Vec<String>,
    roots: Vec<SigId>,
    index: HashMap<String, usize>,
    sig_of: HashMap<String, SigId>,
}

/// 原子を宣言する（同じ名前は同じ原子。別の階層の sig に入っていれば誤り）。
fn declare(model: &Model, atoms: &mut Atoms, name: &str, sig: SigId, errs: &mut Vec<LogError>) {
    let root = model.root_of(sig);
    if let Some(prev) = atoms.sig_of.get(name) {
        if model.root_of(*prev) != root {
            errs.push(err(
                E_LOG_ATOM,
                "sigs",
                format!(
                    "atom「{name}」が別の階層の sig（{} と {}）に入っています",
                    model.sig(*prev).name,
                    model.sig(sig).name
                ),
                format!("atom `{name}` is in sigs of different hierarchies"),
            ));
        }
        return;
    }
    atoms.sig_of.insert(name.to_string(), sig);
    atoms.index.insert(name.to_string(), atoms.names.len());
    atoms.names.push(name.to_string());
    atoms.roots.push(root);
}

/// ログを仕様に結びつける。誤りがあれば（見つかったものすべて）`Err`。
pub fn resolve(model: &Model, log: &Value) -> Result<Resolved, Vec<LogError>> {
    let mut errs: Vec<LogError> = Vec::new();
    let Some(top) = log.as_object() else {
        return Err(vec![err(
            E_LOG_SYNTAX,
            "$",
            format!(
                "ログは JSON のオブジェクトでなければなりません（{}です）",
                type_name(log)
            ),
            "the log must be a JSON object",
        )]);
    };
    for k in top.keys() {
        if !["sigs", "static", "states", "actions", "bits", "unobserved"].contains(&k.as_str())
            && !META_KEYS.contains(&k.as_str())
        {
            errs.push(err(
                E_LOG_SYNTAX,
                k,
                format!(
                    "知らないキー「{k}」です（sigs・static・states・actions・bits・unobserved）"
                ),
                format!("unknown key `{k}` (sigs, static, states, actions, bits, unobserved)"),
            ));
        }
    }
    let feat = model.features();
    // ビット幅
    let mut bits = DEFAULT_BITS;
    if let Some(b) = top.get("bits") {
        match b.as_u64() {
            Some(x) if (1..=MAX_WIDTH as u64).contains(&x) => bits = x as usize,
            _ => errs.push(err(
                E_LOG_SYNTAX,
                "bits",
                format!("bits は 1〜{MAX_WIDTH} の整数でなければなりません"),
                format!("`bits` must be an integer in 1..={MAX_WIDTH}"),
            )),
        }
    }

    // 状態
    let states_v: Vec<Value> = match top.get("states") {
        None => vec![Value::Object(Map::new())],
        Some(Value::Array(a)) if !a.is_empty() => a.clone(),
        Some(_) => {
            errs.push(err(
                E_LOG_SYNTAX,
                "states",
                "states は 1 つ以上の状態（オブジェクト）の配列でなければなりません",
                "`states` must be a non-empty array of state objects",
            ));
            vec![Value::Object(Map::new())]
        }
    };
    let n = states_v.len();
    if n > MAX_LOG_STATES {
        errs.push(err(
            E_LOG_LIMIT,
            "states",
            format!("状態が多すぎます（{n} 個。上限 {MAX_LOG_STATES}）"),
            format!("too many states ({n}; limit {MAX_LOG_STATES})"),
        ));
        return Err(errs);
    }

    // sig の所属（トップレベルは全状態、states は状態ごと）
    let mut static_listings: Vec<Listing> = Vec::new();
    let mut state_listings: Vec<Vec<Listing>> = (0..n).map(|_| Vec::new()).collect();
    // フィールドの値（まだ原子に解いていない）
    let mut static_fields: Vec<(FieldId, &Value, String)> = Vec::new();
    // 未知（null）と書かれたもの: 静的なフィールド、状態ごとのフィールド・var sig
    let mut static_null: Vec<(FieldId, String)> = Vec::new();
    let mut state_null_fields: Vec<(usize, FieldId, String)> = Vec::new();
    let mut state_null_sigs: Vec<(usize, SigId, String)> = Vec::new();
    let mut state_fields: Vec<Vec<(FieldId, &Value, String)>> =
        (0..n).map(|_| Vec::new()).collect();

    let sig_names = |v: &Value, path: &str, errs: &mut Vec<LogError>| -> Vec<String> {
        let Some(a) = v.as_array() else {
            errs.push(err(
                E_LOG_SYNTAX,
                path,
                format!(
                    "atom の名前の配列でなければなりません（{}です）",
                    type_name(v)
                ),
                "expected an array of atom names",
            ));
            return Vec::new();
        };
        a.iter()
            .enumerate()
            .filter_map(|(i, x)| match x.as_str() {
                Some(s) => Some(s.to_string()),
                None => {
                    errs.push(err(
                        E_LOG_SYNTAX,
                        &format!("{path}[{i}]"),
                        "atom の名前は文字列でなければなりません",
                        "atom names must be strings",
                    ));
                    None
                }
            })
            .collect()
    };

    match top.get("sigs") {
        None => {}
        Some(Value::Object(m)) => {
            for (k, v) in m {
                let path = format!("sigs.{k}");
                match model.find_sig(k) {
                    None => errs.push(err(
                        E_LOG_NAME,
                        &path,
                        format!(
                            "sig「{k}」は仕様にありません（あるのは: {}）",
                            names_of(model)
                        ),
                        format!("no sig `{k}` in the spec"),
                    )),
                    Some(_) if v.is_null() => errs.push(err(
                        E_LOG_SYNTAX,
                        &path,
                        format!(
                            "sigs に null は書けません。var sig の所属を記録していないときは、各状態に null を書くか、最上位の \"unobserved\": [\"{k}\"] に書いてください"
                        ),
                        format!("`null` is not allowed in `sigs`; write it in a state, or list `{k}` in `unobserved`"),
                    )),
                    Some(s) => {
                        let sg = model.sig(s);
                        if sg.enum_kind.is_some() {
                            errs.push(err(
                                E_LOG_NAME,
                                &path,
                                format!(
                                    "enum「{k}」の値は仕様で決まっているので、sigs には書けません"
                                ),
                                format!("values of enum `{k}` are fixed by the spec"),
                            ));
                        } else {
                            let names = sig_names(v, &path, &mut errs);
                            static_listings.push(Listing { sig: s, names });
                        }
                    }
                }
            }
        }
        Some(v) => errs.push(err(
            E_LOG_SYNTAX,
            "sigs",
            format!(
                "sigs はオブジェクトでなければなりません（{}です）",
                type_name(v)
            ),
            "`sigs` must be an object",
        )),
    }
    match top.get("static") {
        None => {}
        Some(Value::Object(m)) => {
            for (k, v) in m {
                let path = format!("static.{k}");
                match lookup_key(model, k, &path, false) {
                    Ok(StateKey::Field(f)) => {
                        if model.field(f).is_var {
                            errs.push(err(
                                E_LOG_NAME,
                                &path,
                                format!("フィールド「{k}」は var なので、static ではなく各状態に書いてください"),
                                format!("field `{k}` is `var`; write it in each state"),
                            ));
                        } else if v.is_null() {
                            static_null.push((f, k.clone()));
                        } else {
                            static_fields.push((f, v, path));
                        }
                    }
                    Ok(StateKey::Sig(_)) => errs.push(err(
                        E_LOG_NAME,
                        &path,
                        format!("「{k}」は sig です。static に書けるのは var でないフィールドだけです（var sig は各状態に書いてください）"),
                        format!("`{k}` is a sig; `static` takes only non-`var` fields (write a `var sig` in each state)"),
                    )),
                    Err(e) => errs.push(e),
                }
            }
        }
        Some(v) => errs.push(err(
            E_LOG_SYNTAX,
            "static",
            format!(
                "static はオブジェクトでなければなりません（{}です）",
                type_name(v)
            ),
            "`static` must be an object",
        )),
    }
    for (i, sv) in states_v.iter().enumerate() {
        let Some(m) = sv.as_object() else {
            errs.push(err(
                E_LOG_SYNTAX,
                &format!("states[{i}]"),
                format!(
                    "状態はオブジェクトでなければなりません（{}です）",
                    type_name(sv)
                ),
                "a state must be an object",
            ));
            continue;
        };
        for (k, v) in m {
            let path = format!("states[{i}].{k}");
            match lookup_key(model, k, &path, true) {
                Ok(StateKey::Sig(s)) => {
                    if sig_varying(model, s) {
                        if v.is_null() {
                            state_null_sigs.push((i, s, k.clone()));
                        } else {
                            let names = sig_names(v, &path, &mut errs);
                            state_listings[i].push(Listing { sig: s, names });
                        }
                    } else {
                        errs.push(err(
                            E_LOG_NAME,
                            &path,
                            format!("sig「{}」は var ではないので、各状態ではなくトップレベルの sigs に書いてください", model.sig(s).name),
                            format!("sig `{}` is not `var`; write it in top-level `sigs`", model.sig(s).name),
                        ));
                    }
                }
                Ok(StateKey::Field(f)) => {
                    if field_varying(model, model.field(f)) {
                        if v.is_null() {
                            state_null_fields.push((i, f, k.clone()));
                        } else {
                            state_fields[i].push((f, v, path));
                        }
                    } else {
                        errs.push(err(
                            E_LOG_NAME,
                            &path,
                            format!("フィールド「{k}」は状態によって変わらないので、各状態ではなく static に書いてください"),
                            format!("field `{k}` does not vary; write it in `static`"),
                        ));
                    }
                }
                Err(e) => errs.push(e),
            }
        }
    }

    // 未知のセル（null・unobserved）
    let mut unknown = Unknowns::default();
    for (i, f, k) in &state_null_fields {
        unknown.fields.insert((*i, f.index()));
        unknown.null_keys.push((Some(*i), k.clone()));
    }
    for (i, s, k) in &state_null_sigs {
        unknown.sigs.insert((*i, s.index()));
        unknown.null_keys.push((Some(*i), k.clone()));
    }
    for (f, k) in &static_null {
        for t in 0..n {
            unknown.fields.insert((t, f.index()));
        }
        unknown.null_keys.push((None, k.clone()));
    }
    match top.get("unobserved") {
        None => {}
        Some(Value::Array(xs)) => {
            for (i, x) in xs.iter().enumerate() {
                let path = format!("unobserved[{i}]");
                let Some(k) = x.as_str() else {
                    errs.push(err(
                        E_LOG_SYNTAX,
                        &path,
                        "unobserved の要素は、フィールドか var sig の名前（文字列）でなければなりません",
                        "`unobserved` items must be names of fields or `var` sigs",
                    ));
                    continue;
                };
                match lookup_key(model, k, &path, true) {
                    Ok(StateKey::Field(f)) => {
                        for t in 0..n {
                            unknown.fields.insert((t, f.index()));
                        }
                        unknown.unobserved.push(k.to_string());
                    }
                    Ok(StateKey::Sig(s)) => {
                        if sig_varying(model, s) {
                            for t in 0..n {
                                unknown.sigs.insert((t, s.index()));
                            }
                            unknown.unobserved.push(k.to_string());
                        } else {
                            errs.push(err(
                                E_LOG_NAME,
                                &path,
                                format!("sig「{k}」は var ではないので、unobserved には書けません（所属は最上位の sigs に書いてください）"),
                                format!("sig `{k}` is not `var`; it cannot be listed in `unobserved`"),
                            ));
                        }
                    }
                    Err(e) => errs.push(e),
                }
            }
        }
        Some(v) => errs.push(err(
            E_LOG_SYNTAX,
            "unobserved",
            format!(
                "unobserved は名前の配列でなければなりません（{}です）",
                type_name(v)
            ),
            "`unobserved` must be an array of names",
        )),
    }
    // 未知と書いたものに、値も書いてある（食い違い）
    let conflict = |what: &str, path: &str, errs: &mut Vec<LogError>| {
        errs.push(err(
            E_LOG_NAME,
            path,
            format!("{what}は未知（null か unobserved）と書かれているのに、値も書かれています。どちらかにしてください"),
            "marked unknown (null or `unobserved`) but a value is also given",
        ));
    };
    for (f, _, path) in &static_fields {
        if (0..n).any(|t| unknown.field(t, *f)) {
            conflict(
                &format!("フィールド {} ", field_key(model, *f)),
                path,
                &mut errs,
            );
        }
    }
    for (t, fs) in state_fields.iter().enumerate() {
        for (f, _, path) in fs {
            if unknown.field(t, *f) {
                conflict(
                    &format!("フィールド {} ", field_key(model, *f)),
                    path,
                    &mut errs,
                );
            }
        }
    }
    for l in &static_listings {
        if (0..n).any(|t| unknown.sig(t, l.sig)) {
            conflict(
                &format!("sig {} ", model.sig(l.sig).name),
                &format!("sigs.{}", model.sig(l.sig).name),
                &mut errs,
            );
        }
    }
    for (t, ls) in state_listings.iter().enumerate() {
        for l in ls {
            if unknown.sig(t, l.sig) {
                conflict(
                    &format!("sig {} ", model.sig(l.sig).name),
                    &format!("states[{t}].{}", sig_key(model, l.sig)),
                    &mut errs,
                );
            }
        }
    }

    // 原子を宣言する（sig ごとの階層の根が決まる）
    let mut atoms = Atoms {
        names: Vec::new(),
        roots: Vec::new(),
        index: HashMap::new(),
        sig_of: HashMap::new(),
    };
    for l in static_listings
        .iter()
        .chain(state_listings.iter().flatten())
    {
        for nm in &l.names {
            declare(model, &mut atoms, nm, l.sig, &mut errs);
        }
    }
    // `one sig`・enum の値: 書かれていなければ sig の名前の原子を自動で作る
    let mut listed_sigs: BTreeSet<usize> = BTreeSet::new();
    for l in static_listings
        .iter()
        .chain(state_listings.iter().flatten())
    {
        listed_sigs.insert(l.sig.index());
    }
    let mut auto: Vec<SigId> = Vec::new();
    for i in 0..model.sigs.len() {
        let s = SigId(i as u32);
        if is_dedicated(model, s) && !listed_sigs.contains(&i) {
            let name = &model.sig(s).name;
            // 同じ名前の atom が同じ階層の sig（親など）に書かれていれば、それが `one sig` の原子
            if let Some(prev) = atoms.sig_of.get(name)
                && model.root_of(*prev) != model.root_of(s)
            {
                errs.push(err(
                    E_LOG_ATOM,
                    "sigs",
                    format!(
                        "atom「{name}」は `one sig {name}` の名前と同じです。別の名前にしてください"
                    ),
                    format!("atom `{name}` clashes with `one sig {name}`; rename it"),
                ));
                continue;
            }
            declare(model, &mut atoms, name, s, &mut errs);
            auto.push(s);
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    // 宇宙: 根の sig ごとに、置き場を連続させる
    let nsig = model.sigs.len();
    let mut order: Vec<usize> = Vec::new();
    let mut pool = vec![(0usize, 0usize); nsig];
    #[allow(clippy::needless_range_loop)]
    for i in 0..nsig {
        let id = SigId(i as u32);
        if model.sig(id).parent.is_some() {
            continue;
        }
        let start = order.len();
        order.extend((0..atoms.names.len()).filter(|&a| atoms.roots[a] == id));
        pool[i] = (start, order.len() - start);
    }
    let n_sig = order.len();
    let mut new_of_old = vec![0usize; atoms.names.len()];
    for (new, &old) in order.iter().enumerate() {
        new_of_old[old] = new;
    }
    let mut root_of: Vec<SigId> = Vec::with_capacity(n_sig);
    let mut name_of: Vec<Option<String>> = Vec::with_capacity(n_sig);
    for &old in &order {
        root_of.push(atoms.roots[old]);
        name_of.push(Some(atoms.names[old].clone()));
    }
    let index: HashMap<String, usize> = atoms
        .names
        .iter()
        .enumerate()
        .map(|(old, nm)| (nm.clone(), new_of_old[old]))
        .collect();
    let mut dedicated_to: Vec<Option<SigId>> = vec![None; n_sig];
    // `one sig` のあだ名（sig の名前 → 原子）
    let mut alias: HashMap<String, usize> = HashMap::new();
    for s in &auto {
        let a = index[&model.sig(*s).name];
        dedicated_to[a] = Some(*s);
        alias.insert(model.sig(*s).name.clone(), a);
    }
    for l in static_listings
        .iter()
        .chain(state_listings.iter().flatten())
    {
        if is_dedicated(model, l.sig) && l.names.len() == 1 {
            alias.insert(model.sig(l.sig).name.clone(), index[&l.names[0]]);
            dedicated_to[index[&l.names[0]]] = Some(l.sig);
        }
    }
    // 整数・文字列の原子
    let ints = feat.integer.then_some(IntAtoms { start: n_sig, bits });
    let n_int = n_sig + ints.map_or(0, |i| i.count());
    let strs = StrAtoms {
        start: n_int,
        values: if feat.string {
            model.string_literals()
        } else {
            Vec::new()
        },
    };
    let n_all = n_int + strs.count();
    if n_all > MAX_ATOMS {
        return Err(vec![err(
            E_LOG_LIMIT,
            "$",
            format!(
                "原子が多すぎます（整数・文字列を含めて {n_all} 個。上限 {MAX_ATOMS}）。bits を小さくするか、原子を減らしてください"
            ),
            format!("too many atoms ({n_all}; limit {MAX_ATOMS}); lower `bits` or use fewer atoms"),
        )]);
    }

    // 原子の名前を番号にする
    let resolve_atom = |v: &Value, path: &str| -> Result<usize, LogError> {
        match v {
            Value::String(s) => index
                .get(s)
                .or_else(|| alias.get(s))
                .copied()
                .ok_or_else(|| {
                    err(
                        E_LOG_ATOM,
                        path,
                        format!(
                            "atom「{s}」は sigs（や各状態の var sig）に書かれていません{}{}",
                            if unknown.sigs.is_empty() {
                                ""
                            } else {
                                "（var sig の所属が未知のときは、その atom を別の状態の所属か sigs にも書いてください）"
                            },
                            // `--inst-from` の JSON は `@名前` と書くが、ログは `@` なし（Round 70。ある事例の検査で書き間違えた）
                            match s.strip_prefix('@') {
                                Some(bare) if index.contains_key(bare) || alias.contains_key(bare) => format!(
                                    "（`one sig`・`enum` の値は、ログでは `@` を付けずに「{bare}」と書きます。`@` は `--inst-from` の JSON の書き方です）"
                                ),
                                _ => String::new(),
                            }
                        ),
                        format!("atom `{s}` is not declared in `sigs`"),
                    )
                }),
            Value::Number(x) => {
                let Some(ia) = ints else {
                    return Err(err(
                        E_LOG_TUPLE,
                        path,
                        "この仕様は整数を使わないので、数は書けません",
                        "this spec does not use integers",
                    ));
                };
                x.as_i64()
                    .and_then(|i| ia.atom_of(i))
                    .ok_or_else(|| {
                        err(
                            E_LOG_TUPLE,
                            path,
                            format!(
                                "整数 {x} は {} bits で表せる数（{}〜{}）に入りません。ログの bits を広げてください",
                                ia.bits,
                                ia.min(),
                                ia.min().abs() - 1
                            ),
                            format!("integer {x} is outside the {}-bit range", ia.bits),
                        )
                    })
            }
            Value::Object(m) if m.len() == 1 && m.contains_key("str") => {
                let s = m["str"].as_str().unwrap_or_default();
                strs.atom_of(s).ok_or_else(|| {
                    err(
                        E_LOG_TUPLE,
                        path,
                        format!("文字列 \"{s}\" は仕様に出てこないので使えません（仕様の文字列リテラルだけが原子になります）"),
                        format!("string \"{s}\" does not occur in the spec"),
                    )
                })
            }
            Value::Null => Err(err(
                E_LOG_SYNTAX,
                path,
                "組の中の atom に null は書けません。記録していないときは、フィールドの値全体に null を書いてください",
                "`null` is not allowed inside a tuple; write `null` for the whole value of the field",
            )),
            other => Err(err(
                E_LOG_SYNTAX,
                path,
                format!(
                    "atom は名前（文字列）・整数・{{\"str\": ..}} のどれかです（{}です）",
                    type_name(other)
                ),
                "an atom is a name, an integer or {\"str\": ..}",
            )),
        }
    };

    // 状態ごとの解
    let mut states: Vec<Instance> = Vec::with_capacity(n);
    for t in 0..n {
        let mut inst = Instance::empty_with_ints(model, root_of.clone(), ints, bits)
            .with_strings(strs.clone());
        // 所属（子の原子は祖先にも入る）
        let mut put = |sig: SigId, a: usize| {
            for g in ancestors(model, sig) {
                inst.sig_members[g.index()][a] = true;
            }
        };
        for l in &static_listings {
            for nm in &l.names {
                put(l.sig, index[nm]);
            }
        }
        for l in &state_listings[t] {
            for nm in &l.names {
                put(l.sig, index[nm]);
            }
        }
        for s in &auto {
            put(*s, index[&model.sig(*s).name]);
        }
        // フィールド
        for (f, v, path) in static_fields.iter().chain(state_fields[t].iter()) {
            let fd = model.field(*f);
            let Some(tuples) = v.as_array() else {
                if t == 0 || !static_fields.iter().any(|x| x.2 == *path) {
                    errs.push(err(
                        E_LOG_SYNTAX,
                        path,
                        format!("組の配列でなければなりません（{}です）", type_name(v)),
                        "expected an array of tuples",
                    ));
                }
                continue;
            };
            // 列のフィールドは、`[持ち主, [要素, …]]` の短い形でも書ける（`[持ち主, 添字, 要素]` に展開する）
            let expanded: Vec<Value> = if fd.seq {
                expand_seq_rows(tuples)
            } else {
                tuples.clone()
            };
            for (j, tv) in expanded.iter().enumerate() {
                let tp = format!("{path}[{j}]");
                let Some(items) = tv.as_array() else {
                    if t == 0 || !static_fields.iter().any(|x| x.2 == *path) {
                        errs.push(err(
                            E_LOG_SYNTAX,
                            &tp,
                            format!("組は配列でなければなりません（{}です）。フィールド {}.{} は {} 項なので [持ち主, …] の形です", type_name(tv), model.sig(fd.owner).name, fd.name, fd.arity),
                            "a tuple must be an array",
                        ));
                    }
                    continue;
                };
                if items.len() != fd.arity {
                    if t == 0 || !static_fields.iter().any(|x| x.2 == *path) {
                        errs.push(err(
                            E_LOG_TUPLE,
                            &tp,
                            format!(
                                "フィールド {}.{} の組は {} 個の atom（持ち主から）でなければなりません（{} 個です）",
                                model.sig(fd.owner).name,
                                fd.name,
                                fd.arity,
                                items.len()
                            ),
                            format!("tuples of {}.{} need {} atoms", model.sig(fd.owner).name, fd.name, fd.arity),
                        ));
                    }
                    continue;
                }
                let mut row: Vec<usize> = Vec::with_capacity(items.len());
                let mut ok = true;
                for (k, item) in items.iter().enumerate() {
                    match resolve_atom(item, &format!("{tp}[{k}]")) {
                        Ok(a) => row.push(a),
                        Err(e) => {
                            if t == 0 || !static_fields.iter().any(|x| x.2 == *path) {
                                errs.push(e);
                            }
                            ok = false;
                        }
                    }
                }
                if ok {
                    inst.fields[f.index()].insert(row);
                }
            }
        }
        states.push(inst);
    }

    // actions・attempt
    let parse_action = |v: &Value,
                        path: &str,
                        errs: &mut Vec<LogError>|
     -> Option<ResolvedAction> {
        let Some(m) = v.as_object() else {
            errs.push(err(
                E_LOG_ACTIONS,
                path,
                format!("action は {{\"name\": .., \"args\": ..}} の形のオブジェクト（か null）でなければなりません（{}です）", type_name(v)),
                "an action must be an object {\"name\": .., \"args\": ..} or null",
            ));
            return None;
        };
        for k in m.keys() {
            if k != "name" && k != "args" {
                errs.push(err(
                    E_LOG_ACTIONS,
                    &format!("{path}.{k}"),
                    format!("知らないキー「{k}」です（name・args）"),
                    format!("unknown key `{k}` (name, args)"),
                ));
            }
        }
        let Some(name) = m.get("name").and_then(Value::as_str) else {
            errs.push(err(
                E_LOG_ACTIONS,
                path,
                "action には name（文字列）が必要です",
                "an action needs a string `name`",
            ));
            return None;
        };
        if name == "stutter" {
            if m.contains_key("args") {
                errs.push(err(
                    E_LOG_ACTIONS,
                    path,
                    "stutter に引数は書けません",
                    "`stutter` takes no arguments",
                ));
            }
            return Some(ResolvedAction {
                name: name.to_string(),
                index: None,
                args: Vec::new(),
            });
        }
        let Some(ai) = model.actions.iter().position(|a| a.name == name) else {
            let list = model
                .actions
                .iter()
                .map(|a| a.name.as_str())
                .chain(["stutter"])
                .collect::<Vec<_>>()
                .join(", ");
            errs.push(err(
                E_LOG_NAME,
                &format!("{path}.name"),
                format!("action「{name}」は仕様にありません（あるのは: {list}）"),
                format!("no action `{name}` in the spec"),
            ));
            return None;
        };
        let a = &model.actions[ai];
        let mut args: Vec<(VarId, RelVal)> = Vec::new();
        match m.get("args") {
            None | Some(Value::Null) => {}
            Some(Value::Object(am)) => {
                for (pn, pv) in am {
                    let p = format!("{path}.args.{pn}");
                    let Some(&var) = a.params.iter().find(|v| model.var(**v).name == *pn) else {
                        let ps = a
                            .params
                            .iter()
                            .map(|v| model.var(*v).name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        errs.push(err(
                            E_LOG_NAME,
                            &p,
                            format!("action {name} に引数「{pn}」はありません（あるのは: {ps}）"),
                            format!("action `{name}` has no parameter `{pn}`"),
                        ));
                        continue;
                    };
                    let lv = model.var(var);
                    let arity = match &lv.sort {
                        Sort::Rel(r) => r.arity,
                        _ => 1,
                    };
                    let items: Vec<&Value> = match pv {
                        Value::Array(xs) => xs.iter().collect(),
                        x => vec![x],
                    };
                    let mut tuples: Vec<Tuple> = Vec::new();
                    for (k, it) in items.iter().enumerate() {
                        let ip = if pv.is_array() {
                            format!("{p}[{k}]")
                        } else {
                            p.clone()
                        };
                        if lv.seq {
                            // 列の引数は要素の並び（添字は 0 から）
                            match (
                                resolve_atom(&Value::from(k as i64), &ip),
                                resolve_atom(it, &ip),
                            ) {
                                (Ok(i), Ok(x)) => tuples.push(vec![i, x]),
                                (Err(e), _) | (_, Err(e)) => errs.push(e),
                            }
                        } else if arity > 1 {
                            // 2 項以上の引数はタプルの配列
                            let Some(row) = it.as_array().filter(|r| r.len() == arity) else {
                                errs.push(err(
                                    E_LOG_ACTIONS,
                                    &ip,
                                    format!("引数「{pn}」は {arity} 項なので、{arity} 個の atom の組（配列）を並べてください"),
                                    format!("parameter `{pn}` has arity {arity}; give tuples of {arity} atoms"),
                                ));
                                continue;
                            };
                            let mut tp: Tuple = Vec::with_capacity(arity);
                            for (c, x) in row.iter().enumerate() {
                                match resolve_atom(x, &format!("{ip}[{c}]")) {
                                    Ok(a) => tp.push(a),
                                    Err(e) => errs.push(e),
                                }
                            }
                            if tp.len() == arity {
                                tuples.push(tp);
                            }
                        } else {
                            match resolve_atom(it, &ip) {
                                Ok(x) => tuples.push(vec![x]),
                                Err(e) => errs.push(e),
                            }
                        }
                    }
                    args.push((var, RelVal::from_tuples(arity, tuples)));
                }
            }
            Some(other) => errs.push(err(
                E_LOG_ACTIONS,
                &format!("{path}.args"),
                format!(
                    "args は {{引数名: atom}} のオブジェクトでなければなりません（{}です）",
                    type_name(other)
                ),
                "`args` must be an object {param: atom}",
            )),
        }
        Some(ResolvedAction {
            name: name.to_string(),
            index: Some(ai),
            args,
        })
    };
    let mut actions: Vec<Option<ResolvedAction>> = Vec::new();
    let mut actions_given = false;
    match top.get("actions") {
        None => {}
        Some(Value::Array(xs)) => {
            actions_given = true;
            if xs.len() != n - 1 {
                errs.push(err(
                    E_LOG_ACTIONS,
                    "actions",
                    format!(
                        "actions は遷移の数（状態の数 {n} - 1 = {}）と同じ長さでなければなりません（{} 個です）。i 番目は状態 i → i+1 の action です",
                        n - 1,
                        xs.len()
                    ),
                    format!("`actions` must have {} entries (one per transition); it has {}", n - 1, xs.len()),
                ));
            } else {
                for (i, x) in xs.iter().enumerate() {
                    if x.is_null() {
                        actions.push(None);
                    } else {
                        actions.push(parse_action(x, &format!("actions[{i}]"), &mut errs));
                    }
                }
            }
        }
        Some(v) => errs.push(err(
            E_LOG_SYNTAX,
            "actions",
            format!("actions は配列でなければなりません（{}です）", type_name(v)),
            "`actions` must be an array",
        )),
    }
    let attempt = match top.get("attempt") {
        None | Some(Value::Null) => None,
        Some(v) => parse_action(v, "attempt", &mut errs),
    };
    if !errs.is_empty() {
        return Err(errs);
    }

    // 境界（構造の検査に使う。数の範囲は sig の多重度だけで決まる）
    let sigs: Vec<SigBound> = model
        .sigs
        .iter()
        .map(|s| {
            let (mut min, mut max) = (0usize, None);
            if s.enum_kind == Some(EnumKind::Enum) {
                min = s.children.len();
                max = Some(min);
            } else if s.mult == Some(SigMult::One) {
                min = 1;
                max = Some(1);
            } else {
                match s.mult {
                    Some(SigMult::Lone) => max = Some(1),
                    Some(SigMult::Some) => min = 1,
                    _ => {}
                }
            }
            SigBound { min, max }
        })
        .collect();
    let shown: Vec<ShownScope> = (0..nsig)
        .filter(|&i| model.sigs[i].parent.is_none())
        .map(|i| {
            let id = SigId(i as u32);
            ShownScope {
                sig: id,
                name: model.sigs[i].name.clone(),
                count: states
                    .iter()
                    .map(|s| s.members(id).len())
                    .max()
                    .unwrap_or(0),
                exact: false,
            }
        })
        .collect();
    Ok(Resolved {
        bounds: Bounds {
            universe: Universe {
                n: n_all,
                ints,
                strs,
                root_of,
                dedicated_to,
                pool,
            },
            bits,
            seq: crate::bounds::max_seq_for_bits(bits),
            sigs,
            shown,
            inst: None,
        },
        states,
        namer: Namer::from_names(name_of),
        actions,
        actions_given,
        attempt,
        unknown,
        max_assignments: DEFAULT_MAX_ASSIGNMENTS,
    })
}

// ---- 検査の結果（JSON） ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConformStatus {
    /// ずれなし。
    Conforms,
    /// ずれあり。
    Diverges,
    /// ログが読めない・仕様の名前と合わない。
    InvalidLog,
    /// 評価器が扱えない式がある。
    Unsupported,
    /// 大きすぎる（未知を含むログの状態の数・回路の大きさ）か、ソルバーが結論を出せなかった。
    ResourceLimit,
    /// `--timeout`（Round 25）の時間の上限に達して、決着がつかなかった（ずれなしとも、ずれありとも言えない）。
    Timeout,
    InternalError,
}

impl ConformStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ConformStatus::Conforms => "conforms",
            ConformStatus::Diverges => "diverges",
            ConformStatus::InvalidLog => "invalid_log",
            ConformStatus::Unsupported => "unsupported",
            ConformStatus::ResourceLimit => "resource_limit",
            ConformStatus::Timeout => "timeout",
            ConformStatus::InternalError => "internal_error",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ExprJson {
    /// ソースの式（1 行にした）。
    pub expr: String,
    pub span: SpanJson,
    /// 偽になった全称の量化（`all x: S | body`）で、`body` が偽になる原子（Round 62。`failed_guards` だけ。`all` でないときは出ない）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub false_for: Option<FalseForJson>,
}

/// 偽になった `all x: S | body` で、`body` が偽になる変数の割り当て（多くても 5 件）。
#[derive(Clone, Debug, Serialize)]
pub struct FalseForJson {
    /// 量化子の変数（宣言の順）。
    pub vars: Vec<String>,
    /// 割り当ての一覧。1 件は `vars` と同じ順の原子の名前。
    pub atoms: Vec<Vec<String>>,
    /// 5 件で打ち切って、まだほかにもあるか。
    pub more: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct CandidateJson {
    /// action の名前（`stutter` もある）。
    pub action: String,
    /// もっとも近い引数の割り当て。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<OrderedMap<ValueJson>>,
    /// `guard_failed`・`update_failed`・`frame_violated`・`args_invalid`・`no_arguments`・
    /// `stutter_changed`（stutter だが状態が変わっている）・`stutter_forbidden`（`option stutter = off`）。
    pub verdict: &'static str,
    pub message: String,
    pub message_en: String,
    /// 偽になったガード。
    pub failed_guards: Vec<ExprJson>,
    /// 偽になった更新（`'` を含む連言）。
    pub failed_updates: Vec<ExprJson>,
    /// `failed_updates` のうち、整数の演算がログの `bits` の幅からあふれて、式の値が決まらなかったもの（Round 77。B60。なければ出ない）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub overflowed_updates: Vec<ExprJson>,
    /// フレームで、勝手に変わった行。
    pub frame: Vec<ChangeJson>,
    /// 宣言の範囲の外にある引数の名前。
    pub bad_args: Vec<String>,
    /// 調べた引数の割り当ての数。
    pub assignments_tried: usize,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct TransitionJson {
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct DivergenceJson {
    /// `init`・`invariant`・`structure`・`transition`。
    pub kind: &'static str,
    /// 状態の番号（遷移は遷移元）。
    pub state: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<TransitionJson>,
    /// `init`・`invariant NAME`・`番目の invariant`・action の名前など。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanJson>,
    pub message: String,
    pub message_en: String,
    /// ログが `actions` で指定した action（遷移のとき）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given_action: Option<ActionJson>,
    /// 遷移のとき、候補の action ごとの「なぜ合わないか」（近い順）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<CandidateJson>,
    /// 遷移のとき、状態の変わった箇所。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ChangeJson>,
}

#[derive(Clone, Debug, Serialize)]
pub struct NotCheckedJson {
    pub code: &'static str,
    pub message: String,
    pub message_en: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckedJson {
    pub states: usize,
    /// action で説明を試みた遷移の数（action のない仕様では 0）。
    pub transitions: usize,
    /// 調べた `init` の数。
    pub init: usize,
    /// 調べた `invariant`。
    pub invariants: Vec<String>,
    /// ログが `actions` で action を指定していたか。
    pub actions_given: bool,
    /// stuttering を許したか。
    pub stutter_allowed: bool,
    pub structure: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TraceResultJson {
    pub checked: CheckedJson,
    pub not_checked: Vec<NotCheckedJson>,
    /// 最初のずれ（`conforms` では `null`）。
    pub divergence: Option<DivergenceJson>,
    /// 2 つ目以降のずれ（最大 5 件。メッセージだけ）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub later: Vec<DivergenceJson>,
    /// 2 つ目以降のずれの総数。
    pub later_count: usize,
    /// 部分ログ（未知の値を含むログ）の検査の中身（埋め方・矛盾に関わる制約）。未知がなければ出さない。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partial: Option<PartialJson>,
    /// 並行・分散のログ（`nodes`）を 1 列に並べて調べた結果（並べ方・探索の範囲・置けない理由）。ふつうのログでは出さない。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<crate::concurrent::MergeJson>,
    /// 遷移がずれたとき、ずれた遷移の手前の状態で、仕様が許す操作（ガードを満たす action と引数。Round 19）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<crate::enabled::AllowedJson>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TraceCheckJson {
    pub schema_version: &'static str,
    pub tool: ToolJson,
    pub source: SourceJson,
    pub command: CommandJson,
    pub status: ConformStatus,
    /// どこまで調べたか（`scopes` はログに出てくる原子の数、`steps` は状態の数）。
    pub bounds: BoundsJson,
    pub diagnostics: Vec<DiagnosticJson>,
    pub result: Option<TraceResultJson>,
}

pub(crate) fn tool_json() -> ToolJson {
    tool_with("none")
}

/// 使ったソルバーの名前つき（未知を含むログは SAT を使う）。
pub(crate) fn tool_with(solver: &str) -> ToolJson {
    ToolJson {
        name: "uso800",
        version: env!("CARGO_PKG_VERSION"),
        solver: solver.to_string(),
    }
}

pub(crate) fn plain_diag(src: &SourceInfo<'_>, code: &str, message: String) -> DiagnosticJson {
    DiagnosticJson {
        code: code.to_string(),
        severity: Severity::Error,
        message: message.clone(),
        message_en: message,
        span: SpanJson {
            file: src.file.to_string(),
            line: 1,
            col: 1,
            end_line: 1,
            end_col: 1,
        },
        expected: None,
        found: None,
        fix: None,
    }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn expr_json(src: &SourceInfo<'_>, index: &LineIndex, e: &TExpr) -> ExprJson {
    ExprJson {
        expr: one_line(src.text.get(e.span.start..e.span.end).unwrap_or("")),
        span: SpanJson::new(index, src.file, e.span),
        false_for: None,
    }
}

/// `#12` のような原子の番号を、ログの名前に置き換える（評価器のメッセージ用）。
fn rename_atoms(msg: &str, r: &Resolved) -> String {
    let chars: Vec<char> = msg.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '#' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let num: String = chars[i + 1..j].iter().collect();
            if let Ok(a) = num.parse::<usize>() {
                out.push_str(&r.namer.text(&r.states[0], a));
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `facts` の `i` 番目の名前（`invariant NAME`・`2番目の invariant`・`init`）。
pub fn fact_label(model: &Model, i: usize) -> String {
    let init = matches!(model.facts[i].kind, FactKind::Init);
    let nth = model.facts[..=i]
        .iter()
        .filter(|f| matches!(f.kind, FactKind::Init) == init)
        .count();
    let total = model
        .facts
        .iter()
        .filter(|f| matches!(f.kind, FactKind::Init) == init)
        .count();
    match &model.facts[i].kind {
        FactKind::Invariant(Some(n)) => format!("invariant {n}"),
        FactKind::Invariant(None) => format!("{nth}番目の invariant"),
        FactKind::Init if total > 1 => format!("{nth}番目の init"),
        FactKind::Init => "init".to_string(),
    }
}

fn args_json(
    model: &Model,
    r: &Resolved,
    t: usize,
    args: &[(VarId, RelVal)],
) -> OrderedMap<ValueJson> {
    let inst = &r.states[t.min(r.states.len() - 1)];
    OrderedMap(
        args.iter()
            .map(|(v, val)| {
                (
                    model.var(*v).name.clone(),
                    ValueJson::Atoms(arg_cells(&r.namer, inst, model.var(*v), val)),
                )
            })
            .collect(),
    )
}

/// 引数の値の各要素の並び。列の引数は添字の順の要素、2 項以上の引数はタプル 1 つにつき 1 つ（`a -> b`）。
pub(crate) fn arg_cells(
    namer: &Namer,
    inst: &Instance,
    lv: &LocalVar,
    val: &RelVal,
) -> Vec<String> {
    if lv.seq {
        let mut rows: Vec<(i64, usize)> = val
            .tuples
            .iter()
            .map(|tp| (inst.int_value(tp[0]).unwrap_or(i64::MAX), tp[1]))
            .collect();
        rows.sort();
        return rows.into_iter().map(|(_, a)| namer.text(inst, a)).collect();
    }
    val.tuples
        .iter()
        .map(|tp| {
            tp.iter()
                .map(|&a| namer.text(inst, a))
                .collect::<Vec<_>>()
                .join(" -> ")
        })
        .collect()
}

/// `arg_cells` の JSON 版（ログに書く形。列は要素の並び、2 項以上はタプルの配列）。
fn arg_json(namer: &Namer, inst: &Instance, lv: &LocalVar, val: &RelVal) -> Value {
    let one = |a: usize| namer.json(inst, a);
    if lv.seq {
        let mut rows: Vec<(i64, usize)> = val
            .tuples
            .iter()
            .map(|tp| (inst.int_value(tp[0]).unwrap_or(i64::MAX), tp[1]))
            .collect();
        rows.sort();
        return Value::Array(rows.into_iter().map(|(_, a)| one(a)).collect());
    }
    let arity = val.arity;
    if arity > 1 {
        return Value::Array(
            val.tuples
                .iter()
                .map(|tp| Value::Array(tp.iter().map(|&a| one(a)).collect()))
                .collect(),
        );
    }
    let items: Vec<Value> = val.tuples.iter().map(|tp| one(tp[0])).collect();
    if lv.decl_mult == DeclMult::One && items.len() == 1 {
        items.into_iter().next().unwrap_or(Value::Null)
    } else {
        Value::Array(items)
    }
}

fn args_text(model: &Model, r: &Resolved, t: usize, args: &[(VarId, RelVal)]) -> String {
    if args.is_empty() {
        return String::new();
    }
    let inst = &r.states[t.min(r.states.len() - 1)];
    let items: Vec<String> = args
        .iter()
        .map(|(v, val)| {
            let lv = model.var(*v);
            let vs = arg_cells(&r.namer, inst, lv, val);
            let vs = if lv.seq {
                format!("[{}]", vs.join(", "))
            } else if vs.len() == 1 {
                vs[0].clone()
            } else {
                format!("{{{}}}", vs.join(", "))
            };
            format!("{} = {}", model.var(*v).name, vs)
        })
        .collect();
    format!("[{}]", items.join(", "))
}

fn change_json(
    model: &Model,
    r: &Resolved,
    t: usize,
    target: FrameTarget,
    removed: &[Tuple],
    added: &[Tuple],
) -> ChangeJson {
    let inst = &r.states[t.min(r.states.len() - 1)];
    let names = |xs: &[Tuple]| -> Vec<Vec<String>> {
        xs.iter()
            .map(|tp| tp.iter().map(|&a| r.namer.text(inst, a)).collect())
            .collect()
    };
    let (relation, owner) = match target {
        FrameTarget::Field(f) => {
            let fd = model.field(f);
            (fd.name.clone(), model.sig(fd.owner).name.clone())
        }
        FrameTarget::Sig(s) => (model.sig(s).name.clone(), model.sig(s).name.clone()),
    };
    ChangeJson {
        relation,
        owner,
        removed: names(removed),
        added: names(added),
    }
}

/// 状態 `t` → `t+1` で変わった `var` の値。
fn transition_changes(model: &Model, r: &Resolved, t: usize) -> Vec<ChangeJson> {
    let (a, b) = (&r.states[t], &r.states[t + 1]);
    let mut out = Vec::new();
    for (i, fd) in model.fields.iter().enumerate() {
        if !field_varying(model, fd) {
            continue;
        }
        let removed: Vec<Tuple> = a.fields[i].difference(&b.fields[i]).cloned().collect();
        let added: Vec<Tuple> = b.fields[i].difference(&a.fields[i]).cloned().collect();
        if !removed.is_empty() || !added.is_empty() {
            // 消えた組は前の状態の、増えた組は次の状態の名前で（原子の名前は状態によらない）
            out.push(change_json(
                model,
                r,
                t,
                FrameTarget::Field(FieldId(i as u32)),
                &removed,
                &added,
            ));
        }
    }
    for (i, sg) in model.sigs.iter().enumerate() {
        let _ = sg;
        if !sig_varying(model, SigId(i as u32)) {
            continue;
        }
        let atoms = |x: &Vec<bool>, y: &Vec<bool>| -> Vec<Tuple> {
            (0..x.len())
                .filter(|&k| x[k] && !y[k])
                .map(|k| vec![k])
                .collect()
        };
        let removed = atoms(&a.sig_members[i], &b.sig_members[i]);
        let added = atoms(&b.sig_members[i], &a.sig_members[i]);
        if !removed.is_empty() || !added.is_empty() {
            out.push(change_json(
                model,
                r,
                t,
                FrameTarget::Sig(SigId(i as u32)),
                &removed,
                &added,
            ));
        }
    }
    out
}

fn tuple_text(tp: &[String]) -> String {
    tp.join(" -> ")
}

fn changes_text(cs: &[ChangeJson]) -> String {
    let mut parts = Vec::new();
    for c in cs {
        for tp in &c.removed {
            parts.push(format!("{} から ({}) が消えた", c.relation, tuple_text(tp)));
        }
        for tp in &c.added {
            parts.push(format!("{} に ({}) が増えた", c.relation, tuple_text(tp)));
        }
    }
    parts.join("、")
}

fn changes_text_en(cs: &[ChangeJson]) -> String {
    let mut parts = Vec::new();
    for c in cs {
        for tp in &c.removed {
            parts.push(format!("({}) left {}", tuple_text(tp), c.relation));
        }
        for tp in &c.added {
            parts.push(format!("({}) entered {}", tuple_text(tp), c.relation));
        }
    }
    parts.join(", ")
}

/// 偽になった全称の量化の、偽にする原子の説明（`（偽になる s: S2）`。なければ空）。
fn false_for_text(e: &ExprJson, en: bool) -> String {
    let Some(w) = &e.false_for else {
        return String::new();
    };
    let rows: Vec<String> = w
        .atoms
        .iter()
        .map(|row| {
            if w.vars.len() == 1 {
                row[0].clone()
            } else {
                w.vars
                    .iter()
                    .zip(row)
                    .map(|(v, a)| format!("{v} = {a}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        })
        .collect();
    let names = if w.vars.len() == 1 {
        format!("{}: ", w.vars[0])
    } else {
        String::new()
    };
    let rows = if w.vars.len() == 1 {
        rows.join(", ")
    } else {
        rows.iter()
            .map(|r| format!("({r})"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match (en, w.more) {
        (false, false) => format!("（偽になる {names}{rows}）"),
        (false, true) => format!("（偽になる {names}{rows}、ほかにもあります）"),
        (true, false) => format!(" (false for {names}{rows})"),
        (true, true) => format!(" (false for {names}{rows}, and more)"),
    }
}

#[allow(clippy::too_many_arguments)]
fn candidate_from_failure(
    model: &Model,
    src: &SourceInfo<'_>,
    index: &LineIndex,
    r: &Resolved,
    t: usize,
    action: &str,
    assignments: usize,
    f: &ActionFailure<'_>,
    witnesses: &[Option<ForallWitness>],
) -> CandidateJson {
    let ex =
        |xs: &[&TExpr]| -> Vec<ExprJson> { xs.iter().map(|e| expr_json(src, index, e)).collect() };
    let mut failed_guards = ex(&f.failed_guards);
    let inst = &r.states[t.min(r.states.len() - 1)];
    for (g, w) in failed_guards.iter_mut().zip(witnesses) {
        if let Some(w) = w {
            g.false_for = Some(FalseForJson {
                vars: w.vars.iter().map(|v| model.var(*v).name.clone()).collect(),
                atoms: w
                    .rows
                    .iter()
                    .map(|row| row.iter().map(|&a| r.namer.text(inst, a)).collect())
                    .collect(),
                more: w.more,
            });
        }
    }
    let failed_updates = ex(&f.failed_updates);
    let overflowed_updates = ex(&f.overflowed_updates);
    let frame: Vec<ChangeJson> = f
        .frame
        .iter()
        .map(|d: &FrameDiff| change_json(model, r, t, d.target, &d.removed, &d.added))
        .collect();
    let bad_args: Vec<String> = f
        .bad_domain
        .iter()
        .map(|v| model.var(*v).name.clone())
        .collect();
    let quote = |xs: &[ExprJson]| {
        xs.iter()
            .map(|e| format!("`{}`{}", e.expr, false_for_text(e, false)))
            .collect::<Vec<_>>()
            .join("、")
    };
    let quote_en = |xs: &[ExprJson]| {
        xs.iter()
            .map(|e| format!("`{}`{}", e.expr, false_for_text(e, true)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (verdict, ja, en) = if !bad_args.is_empty() {
        (
            "args_invalid",
            format!("引数 {} の値が宣言の定義域の外です", bad_args.join("・")),
            format!(
                "argument(s) {} are outside their declared domain",
                bad_args.join(", ")
            ),
        )
    } else if !failed_guards.is_empty() {
        (
            "guard_failed",
            format!("ガードが偽です: {}", quote(&failed_guards)),
            format!("guard is false: {}", quote_en(&failed_guards)),
        )
    } else if !failed_updates.is_empty() {
        (
            "update_failed",
            format!("次の状態が更新の式と合いません: {}", quote(&failed_updates)),
            format!(
                "the next state does not satisfy: {}",
                quote(&failed_updates)
            ),
        )
    } else {
        (
            "frame_violated",
            format!(
                "触れていないはずの値が変わっています（フレーム違反）: {}。自由に変えたい `var` は、操作の中で `x' in T` のように触れれば、枠から外れます",
                changes_text(&frame)
            ),
            format!(
                "values that the action must not touch changed (frame violation): {}. A `var` that may change freely leaves the frame once the action mentions it, e.g. `x' in T`",
                changes_text_en(&frame)
            ),
        )
    };
    // ガードが偽でないのに更新・フレームも破れているときは、あわせて書く
    let mut ja = ja;
    let mut en = en;
    if verdict == "guard_failed" || verdict == "args_invalid" {
        if !failed_updates.is_empty() {
            ja.push_str(&format!("。更新も合いません: {}", quote(&failed_updates)));
            en.push_str(&format!(
                "; the update also fails: {}",
                quote(&failed_updates)
            ));
        }
    } else if verdict == "update_failed" && !frame.is_empty() {
        ja.push_str(&format!(
            "。フレームも破れています: {}",
            changes_text(&frame)
        ));
        en.push_str(&format!(
            "; the frame is also violated: {}",
            changes_text_en(&frame)
        ));
    }
    // 桁あふれで値が決まらない更新があれば、そう書く（値が違うだけではない。幅を上げるか、途中の積が収まる形に直す）
    if !overflowed_updates.is_empty() {
        let bits = inst.bits;
        ja.push_str(&format!(
            "。整数の演算が {bits} bits（-{}〜{}）で桁あふれして、式の値が決まりません（偽ではなく「決まらない」。ログの値が合わないのではありません）: {}。ログの bits を上げるか、途中の値（積など）が収まるように式を直してください",
            1u64 << (bits - 1),
            (1u64 << (bits - 1)) - 1,
            quote(&overflowed_updates)
        ));
        en.push_str(&format!(
            "; integer arithmetic overflows {bits} bits, so the expression has no value (undefined, not false): {}. Raise `bits` in the log, or rewrite the expression so intermediate values fit",
            quote(&overflowed_updates)
        ));
    }
    CandidateJson {
        action: action.to_string(),
        args: Some(args_json(model, r, t, &f.args)),
        verdict,
        message: ja,
        message_en: en,
        failed_guards,
        failed_updates,
        overflowed_updates,
        frame,
        bad_args,
        assignments_tried: assignments,
    }
}

/// 検査の中身（最初のずれと、見つけたずれの一覧）。
pub struct Findings {
    pub divergences: Vec<DivergenceJson>,
    pub checked: CheckedJson,
}

/// 結びつけたログを検査する。評価器が扱えない式があれば `Err`。
pub fn check_resolved(
    model: &Model,
    src: &SourceInfo<'_>,
    r: &Resolved,
) -> Result<Findings, EvalError> {
    let n = r.states.len();
    let trace = Trace {
        states: r.states.clone(),
        loop_to: n - 1,
        deadlock: false,
        inductive: None,
        steps: Vec::new(),
    };
    let mut ev = Evaluator::for_trace(model, &trace);
    let index = LineIndex::new(src.text);
    let span_of = |sp: Span| SpanJson::new(&index, src.file, sp);
    let mut divs: Vec<DivergenceJson> = Vec::new();
    let has_actions = !model.actions.is_empty();
    for t in 0..n {
        ev.set_time(t);
        let mut broken = false;
        if let Some(why) = ev.check_structure(&r.bounds)? {
            let why = rename_atoms(&why, r);
            divs.push(DivergenceJson {
                kind: "structure",
                state: t,
                transition: None,
                name: None,
                span: None,
                message: format!("状態 {t}: 構造の制約が破れています: {why}"),
                message_en: format!("state {t}: a structural constraint is violated: {why}"),
                given_action: None,
                candidates: Vec::new(),
                changes: Vec::new(),
            });
            broken = true;
        }
        if !broken {
            for (i, f) in model.facts.iter().enumerate() {
                let (kind, active) = match f.kind {
                    FactKind::Init => ("init", t == 0),
                    FactKind::Invariant(_) => ("invariant", true),
                };
                if active && !ev.eval_bool_at(&f.body, t)? {
                    let label = fact_label(model, i);
                    let (ja, en) = if kind == "init" {
                        (
                            format!("状態 0 で {label} が成り立っていません"),
                            format!("{label} does not hold in state 0"),
                        )
                    } else {
                        (
                            format!("状態 {t} で {label} が成り立っていません"),
                            format!("{label} does not hold in state {t}"),
                        )
                    };
                    divs.push(DivergenceJson {
                        kind,
                        state: t,
                        transition: None,
                        name: Some(label),
                        span: Some(span_of(f.span)),
                        message: ja,
                        message_en: en,
                        given_action: None,
                        candidates: Vec::new(),
                        changes: Vec::new(),
                    });
                }
            }
        }
        if t + 1 < n
            && has_actions
            && let Some(d) = check_transition(model, src, &index, r, &mut ev, t)?
        {
            divs.push(d);
        }
    }
    Ok(Findings {
        divergences: divs,
        checked: checked_of(model, r),
    })
}

/// 調べたこと（状態・遷移・`init`・`invariant` の数など）。
pub(crate) fn checked_of(model: &Model, r: &Resolved) -> CheckedJson {
    let n = r.states.len();
    let has_actions = !model.actions.is_empty();
    CheckedJson {
        states: n,
        transitions: if has_actions { n - 1 } else { 0 },
        init: model
            .facts
            .iter()
            .filter(|f| matches!(f.kind, FactKind::Init))
            .count(),
        invariants: model
            .facts
            .iter()
            .enumerate()
            .filter(|(_, f)| matches!(f.kind, FactKind::Invariant(_)))
            .map(|(i, _)| fact_label(model, i))
            .collect(),
        actions_given: r.actions_given,
        stutter_allowed: model.options.stutter,
        structure: true,
    }
}

/// 遷移 `t → t+1` で試す引数の組の数（試す action ごとの、固定されていない引数の定義域の積の合計）が、
/// 上限（`r.max_assignments`）を超えるなら `EvalError::Limit`（Round 117。E0903）。
/// `given` は、ログの `actions` の `t` 番目（`stutter` は試す action がない。`actions` がなければ `None`）。
fn check_assignment_limit(
    model: &Model,
    r: &Resolved,
    ev: &mut Evaluator<'_>,
    t: usize,
    given: Option<&ResolvedAction>,
) -> Result<(), EvalError> {
    let limit = r.max_assignments as u128;
    let cands: Vec<(usize, &[(VarId, RelVal)])> = match given {
        Some(ga) => match ga.index {
            Some(ai) => vec![(ai, &ga.args[..])],
            None => Vec::new(),
        },
        None => (0..model.actions.len()).map(|ai| (ai, &[][..])).collect(),
    };
    let mut total: u128 = 0;
    let mut exact = true;
    let mut parts: Vec<(&str, u128)> = Vec::new();
    for (ai, args) in cands {
        let c = ev.count_assignments(ai, t, args, limit.saturating_add(1))?;
        total = total.saturating_add(c.n);
        exact &= c.exact;
        parts.push((model.actions[ai].name.as_str(), c.n));
    }
    if total <= limit {
        return Ok(());
    }
    let shown = r.max_assignments;
    parts.retain(|(_, n)| *n > 1);
    parts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let list = |ja: bool| -> String {
        let mut xs: Vec<String> = parts
            .iter()
            .take(5)
            .map(|(name, n)| {
                if ja {
                    format!("{name} {n} 組")
                } else {
                    format!("{name}: {n}")
                }
            })
            .collect();
        if parts.len() > 5 {
            xs.push("…".to_string());
        }
        xs.join(if ja { "、" } else { ", " })
    };
    let (count_ja, count_en) = if exact {
        (format!("{total} 組"), format!("{total} tuples"))
    } else {
        (
            format!("{shown} 組より多く"),
            format!("more than {shown} tuples"),
        )
    };
    let ja = format!(
        "遷移 {t}→{}: 試す引数の組が {count_ja}あり、上限 {shown} 組を超えるので、調べるのをやめました（{}）。\
         ログの `actions` に引数を書く（`args` に全部の引数を書けば、その 1 組だけを調べます）、ログの `bits` を下げる、\
         または `--max-assignments N` で上限を上げてください",
        t + 1,
        list(true)
    );
    let en = format!(
        "transition {t}→{}: there are {count_en} of arguments to try, over the limit of {shown}, so the check was not run ({}). \
         Write the arguments in the log (`actions` with every argument in `args` checks only that one tuple), lower `bits` in the log, \
         or raise the limit with `--max-assignments N`",
        t + 1,
        list(false)
    );
    Err(EvalError::Limit { ja, en })
}

/// 遷移 `t → t+1` を調べる。説明できれば `None`。
pub(crate) fn check_transition(
    model: &Model,
    src: &SourceInfo<'_>,
    index: &LineIndex,
    r: &Resolved,
    ev: &mut Evaluator<'_>,
    t: usize,
) -> Result<Option<DivergenceJson>, EvalError> {
    let given = r.actions.get(t).and_then(|x| x.as_ref());
    // 試す引数の組が多すぎるなら、総当たりの前に断る（Round 117。E0903）
    check_assignment_limit(model, r, ev, t, given)?;
    let unchanged = ev.vars_unchanged(t);
    let mut cands: Vec<((usize, usize, usize), CandidateJson)> = Vec::new();
    let mut explained = false;
    let stutter_cand = |unchanged: bool| -> CandidateJson {
        let (verdict, ja, en) = if !unchanged {
            (
                "stutter_changed",
                "stuttering（何も変わらない）ではありません。状態が変わっています".to_string(),
                "not a stutter: the state changed".to_string(),
            )
        } else {
            (
                "stutter_forbidden",
                "何も変わらない遷移ですが、option stutter = off なので許されません".to_string(),
                "nothing changed, but stuttering is disabled by `option stutter = off`".to_string(),
            )
        };
        CandidateJson {
            action: "stutter".to_string(),
            args: None,
            verdict,
            message: ja,
            message_en: en,
            failed_guards: Vec::new(),
            failed_updates: Vec::new(),
            overflowed_updates: Vec::new(),
            frame: Vec::new(),
            bad_args: Vec::new(),
            assignments_tried: 0,
        }
    };
    let analyze = |ev: &mut Evaluator<'_>,
                   ai: usize,
                   given_args: &[(VarId, RelVal)],
                   cands: &mut Vec<((usize, usize, usize), CandidateJson)>|
     -> Result<bool, EvalError> {
        let an = ev.analyze_action(ai, t, given_args)?;
        if an.matched.is_some() {
            return Ok(true);
        }
        let name = &model.actions[ai].name;
        match &an.best {
            Some(f) => {
                let witnesses: Vec<Option<ForallWitness>> = f
                    .failed_guards
                    .iter()
                    .map(|g| ev.forall_witness(t, &f.args, g))
                    .collect();
                cands.push((
                    f.score(),
                    candidate_from_failure(
                        model,
                        src,
                        index,
                        r,
                        t,
                        name,
                        an.assignments,
                        f,
                        &witnesses,
                    ),
                ));
            }
            None => cands.push((
                (usize::MAX, 0, 0),
                CandidateJson {
                    action: name.clone(),
                    args: None,
                    verdict: "no_arguments",
                    message: "引数の定義域が空なので、実行できる引数がありません".to_string(),
                    message_en: "no argument values exist in the declared domains".to_string(),
                    failed_guards: Vec::new(),
                    failed_updates: Vec::new(),
                    overflowed_updates: Vec::new(),
                    frame: Vec::new(),
                    bad_args: Vec::new(),
                    assignments_tried: 0,
                },
            )),
        }
        Ok(false)
    };
    match given {
        Some(ga) => match ga.index {
            Some(ai) => explained = analyze(ev, ai, &ga.args, &mut cands)?,
            None => {
                if unchanged && model.options.stutter {
                    explained = true;
                } else {
                    cands.push(((0, 0, 0), stutter_cand(unchanged)));
                }
            }
        },
        None => {
            for ai in 0..model.actions.len() {
                if analyze(ev, ai, &[], &mut cands)? {
                    explained = true;
                    break;
                }
            }
            if !explained {
                if unchanged && model.options.stutter {
                    explained = true;
                } else {
                    cands.push(((usize::MAX, usize::MAX, 0), stutter_cand(unchanged)));
                }
            }
        }
    }
    if explained {
        return Ok(None);
    }
    cands.sort_by_key(|(s, _)| *s);
    let cands: Vec<CandidateJson> = cands.into_iter().map(|(_, c)| c).collect();
    let changes = transition_changes(model, r, t);
    let given_action = given.map(|ga| ActionJson {
        name: ga.name.clone(),
        args: ga.index.is_some().then(|| args_json(model, r, t, &ga.args)),
    });
    let first = &cands[0];
    let detail = |c: &CandidateJson| -> String {
        let a = match &c.args {
            Some(m) if !m.0.is_empty() => {
                let parts: Vec<String> =
                    m.0.iter()
                        .map(|(k, v)| match v {
                            ValueJson::Atoms(xs) => format!("{k} = {}", xs.join(", ")),
                            ValueJson::Tuples(_) => k.clone(),
                        })
                        .collect();
                format!("[{}]", parts.join(", "))
            }
            _ => String::new(),
        };
        format!("{}{a}", c.action)
    };
    let (ja, en) = match given {
        Some(ga) => (
            format!(
                "遷移 {t}→{}: ログが示す action {}{} では説明できません。{}",
                t + 1,
                ga.name,
                args_text(model, r, t, &ga.args),
                first.message
            ),
            format!(
                "transition {t}→{}: the logged action {} does not explain it. {}",
                t + 1,
                ga.name,
                first.message_en
            ),
        ),
        None => (
            format!(
                "遷移 {t}→{}: 仕様のどの action（stuttering を含む）でも説明できません。もっとも近い {}: {}",
                t + 1,
                detail(first),
                first.message
            ),
            format!(
                "transition {t}→{}: no action (nor stutter) of the spec explains it. Closest: {}: {}",
                t + 1,
                detail(first),
                first.message_en
            ),
        ),
    };
    Ok(Some(DivergenceJson {
        kind: "transition",
        state: t,
        transition: Some(TransitionJson { from: t, to: t + 1 }),
        name: Some(detail(first)),
        span: None,
        message: ja,
        message_en: en,
        given_action,
        candidates: cands,
        changes,
    }))
}

fn not_checked() -> Vec<NotCheckedJson> {
    vec![
        NotCheckedJson {
            code: "liveness",
            message: "活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません".to_string(),
            message_en: "liveness (`eventually`, `until`) is not checked: the log is finite".to_string(),
        },
        NotCheckedJson {
            code: "after_last_state",
            message: "最後の状態から先の遷移は調べません".to_string(),
            message_en: "transitions after the last logged state are not checked".to_string(),
        },
    ]
}

fn scopes_of(r: &Resolved) -> (OrderedMap<usize>, Vec<String>) {
    (
        OrderedMap(
            r.bounds
                .shown
                .iter()
                .map(|s| (s.name.clone(), s.count))
                .collect(),
        ),
        Vec::new(),
    )
}

pub(crate) fn warnings_json(src: &SourceInfo<'_>, warnings: &[Diagnostic]) -> Vec<DiagnosticJson> {
    let index = LineIndex::new(src.text);
    warnings
        .iter()
        .map(|d| d.to_json(&index, src.file))
        .collect()
}

/// ログが読めなかった（`invalid_log`）結果を、診断から作る（ITF の読み込みの失敗に使う。`docs/spec/conformance.md` 12 章）。
pub fn invalid_log_result(
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    extra: Vec<DiagnosticJson>,
) -> TraceCheckJson {
    let mut diagnostics = warnings_json(src, warnings);
    diagnostics.extend(extra);
    TraceCheckJson {
        schema_version: SCHEMA_VERSION,
        tool: tool_json(),
        source: SourceJson {
            file: src.file.to_string(),
            sha256: sha256_hex(src.text),
        },
        command: CommandJson {
            index: None,
            kind: "trace",
            name: None,
        },
        status: ConformStatus::InvalidLog,
        bounds: BoundsJson {
            scopes: OrderedMap(Vec::new()),
            exact: Vec::new(),
            steps: None,
            bits: DEFAULT_BITS as i64,
            seq: None,
            complete: false,
            steps_unbounded: false,
            fairness: Vec::new(),
            inst: None,
        },
        diagnostics,
        result: None,
    }
}

/// ログのテキストを読んで検査する。JSON として読めないときは `invalid_log`（E0701。位置は JSON の行・桁）。
pub fn check_log_text(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    text: &str,
) -> TraceCheckJson {
    check_log_text_with::<uso800_sat::BatSatBackend>(model, src, warnings, log_file, text)
}

/// [`check_log_text`] の、未知を含むログ（部分ログ）を解くソルバーを選べる版。
pub fn check_log_text_with<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    text: &str,
) -> TraceCheckJson {
    check_log_text_opts::<B>(
        model,
        src,
        warnings,
        log_file,
        text,
        &crate::concurrent::MergeOptions::default(),
    )
}

/// [`check_log_text_with`] の、並行・分散のログ（`nodes`。`docs/spec/conformance.md` 9 章）の探索の上限を選べる版。
pub fn check_log_text_opts<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    text: &str,
    opts: &crate::concurrent::MergeOptions,
) -> TraceCheckJson {
    match serde_json::from_str::<Value>(text) {
        Ok(v) => check_log_opts::<B>(model, src, warnings, log_file, &v, opts),
        Err(e) => {
            let mut diagnostics = warnings_json(src, warnings);
            diagnostics.push(DiagnosticJson {
                code: E_LOG_SYNTAX.to_string(),
                severity: Severity::Error,
                message: format!(
                    "ログが JSON として読めません（{} 行 {} 桁）: {e}",
                    e.line(),
                    e.column()
                ),
                message_en: format!(
                    "the log is not valid JSON (line {}, column {}): {e}",
                    e.line(),
                    e.column()
                ),
                span: SpanJson {
                    file: log_file.to_string(),
                    line: e.line().max(1),
                    col: e.column().max(1),
                    end_line: e.line().max(1),
                    end_col: e.column().max(1),
                },
                expected: None,
                found: None,
                fix: None,
            });
            TraceCheckJson {
                schema_version: SCHEMA_VERSION,
                tool: tool_json(),
                source: SourceJson {
                    file: src.file.to_string(),
                    sha256: sha256_hex(src.text),
                },
                command: CommandJson {
                    index: None,
                    kind: "trace",
                    name: None,
                },
                status: ConformStatus::InvalidLog,
                bounds: BoundsJson {
                    scopes: OrderedMap(Vec::new()),
                    exact: Vec::new(),
                    steps: None,
                    bits: DEFAULT_BITS as i64,
                    seq: None,
                    complete: false,
                    steps_unbounded: false,
                    fairness: Vec::new(),
                    inst: None,
                },
                diagnostics,
                result: None,
            }
        }
    }
}

/// [`check_log_text`] の、並行・分散のログ（`nodes`）の探索の上限を選べる版（BatSat）。
pub fn check_log_text_merge(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    text: &str,
    opts: &crate::concurrent::MergeOptions,
) -> TraceCheckJson {
    check_log_text_opts::<uso800_sat::BatSatBackend>(model, src, warnings, log_file, text, opts)
}

/// [`check_log`] の、並行・分散のログ（`nodes`）の探索の上限を選べる版（BatSat）。
pub fn check_log_merge(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    log: &Value,
    opts: &crate::concurrent::MergeOptions,
) -> TraceCheckJson {
    check_log_opts::<uso800_sat::BatSatBackend>(model, src, warnings, log_file, log, opts)
}

/// ログ（JSON の値）を仕様に照らして検査し、結果 JSON にする。`log_file` はログのファイル名（診断に入れる）。
pub fn check_log(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    log: &Value,
) -> TraceCheckJson {
    check_log_with::<uso800_sat::BatSatBackend>(model, src, warnings, log_file, log)
}

/// [`check_log`] の、未知を含むログ（部分ログ。`null`・`unobserved`）を解くソルバーを選べる版。
/// 未知がなければ、これまでどおり評価器だけで調べる（ソルバーは使わない）。
pub fn check_log_with<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    log: &Value,
) -> TraceCheckJson {
    check_log_opts::<B>(
        model,
        src,
        warnings,
        log_file,
        log,
        &crate::concurrent::MergeOptions::default(),
    )
}

/// [`check_log_with`] の、並行・分散のログ（`nodes`）の探索の上限を選べる版。
/// ログに `nodes` があれば、ノードごとの出来事を 1 列に並べて調べる（`concurrent`）。
pub fn check_log_opts<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    log: &Value,
    opts: &crate::concurrent::MergeOptions,
) -> TraceCheckJson {
    let mut diagnostics = warnings_json(src, warnings);
    let base = |status: ConformStatus,
                solver: &str,
                bounds: BoundsJson,
                diagnostics: Vec<DiagnosticJson>,
                result: Option<TraceResultJson>| TraceCheckJson {
        schema_version: SCHEMA_VERSION,
        tool: tool_with(solver),
        source: SourceJson {
            file: src.file.to_string(),
            sha256: sha256_hex(src.text),
        },
        command: CommandJson {
            index: None,
            kind: "trace",
            name: None,
        },
        status,
        bounds,
        diagnostics,
        result,
    };
    let empty_bounds = |steps: Option<i64>| BoundsJson {
        scopes: OrderedMap(Vec::new()),
        exact: Vec::new(),
        steps,
        bits: DEFAULT_BITS as i64,
        seq: None,
        complete: false,
        steps_unbounded: false,
        fairness: Vec::new(),
        inst: None,
    };
    if crate::concurrent::is_concurrent(log) {
        return crate::concurrent::check_concurrent_with::<B>(
            model, src, warnings, log_file, log, opts,
        );
    }
    let resolved = match resolve(model, log) {
        Ok(mut r) => {
            r.max_assignments = opts.max_assignments;
            r
        }
        Err(es) => {
            diagnostics.extend(es.iter().map(|e| e.to_diag(log_file)));
            return base(
                ConformStatus::InvalidLog,
                "none",
                empty_bounds(None),
                diagnostics,
                None,
            );
        }
    };
    let (scopes, exact) = scopes_of(&resolved);
    let bounds = BoundsJson {
        scopes,
        exact,
        steps: Some(resolved.states.len() as i64),
        bits: resolved.bounds.bits as i64,
        seq: None,
        complete: false,
        steps_unbounded: false,
        fairness: Vec::new(),
        inst: None,
    };
    if !resolved.unknown.is_empty() {
        return match check_partial::<B>(model, src, &resolved, log, opts.completions) {
            Ok(pf) => {
                // 埋め方の列挙が時間の上限で途中で止まったことは、診断（警告 E0902）でも知らせる
                if pf.partial.completions.as_ref().is_some_and(|c| c.timed_out) {
                    diagnostics.push(crate::result::timeout_warning(src.file));
                }
                let status = if pf.divergence.is_none() {
                    ConformStatus::Conforms
                } else {
                    ConformStatus::Diverges
                };
                let mut nc = not_checked();
                nc.push(NotCheckedJson {
                    code: "later_divergences",
                    message: "未知を含むログでは、ずれは最初の 1 か所だけを探します（2 か所目以降は調べません）".to_string(),
                    message_en: "for logs with unknown values only the first divergence is searched for".to_string(),
                });
                base(
                    status,
                    &pf.solver,
                    bounds,
                    diagnostics,
                    Some(TraceResultJson {
                        checked: pf.checked,
                        not_checked: nc,
                        divergence: pf.divergence,
                        later: Vec::new(),
                        later_count: 0,
                        partial: Some(pf.partial),
                        merge: None,
                        allowed: None,
                    }),
                )
            }
            Err(ref e) => {
                let (status, code, msg) = match e.clone() {
                    PartialFailure::Unsupported(m) => (
                        ConformStatus::Unsupported,
                        "E0390",
                        format!("未対応の式があります: {m}"),
                    ),
                    PartialFailure::Resource(m) => (ConformStatus::ResourceLimit, "E0901", m),
                    PartialFailure::Internal(m) => (ConformStatus::InternalError, "E0900", m),
                    PartialFailure::Timeout(m) => (ConformStatus::Timeout, "E0902", m),
                    PartialFailure::Assignments(ja, _) => {
                        (ConformStatus::ResourceLimit, "E0903", ja)
                    }
                };
                let mut d = plain_diag(src, code, msg);
                if status == ConformStatus::Timeout {
                    d.message_en = crate::partial::timeout_message().1;
                }
                if let PartialFailure::Assignments(_, en) = e {
                    d.message_en = en.clone();
                }
                diagnostics.push(d);
                base(status, "none", bounds, diagnostics, None)
            }
        };
    }
    match check_resolved(model, src, &resolved) {
        Ok(f) => {
            let mut divs = f.divergences;
            let status = if divs.is_empty() {
                ConformStatus::Conforms
            } else {
                ConformStatus::Diverges
            };
            let first = (!divs.is_empty()).then(|| divs.remove(0));
            let later_count = divs.len();
            divs.truncate(5);
            let allowed = first
                .as_ref()
                .filter(|d| d.kind == "transition")
                .and_then(|d| {
                    crate::enabled::enabled_report::<crate::sat::BatSatBackend>(
                        model,
                        &resolved.states[d.state],
                        &resolved.namer,
                        None,
                        &crate::enabled::EnabledOptions {
                            count_limit: 2000,
                            list_limit: 20,
                            body_limit: 0,
                        },
                    )
                    .ok()
                });
            base(
                status,
                "none",
                bounds,
                diagnostics,
                Some(TraceResultJson {
                    checked: f.checked,
                    not_checked: not_checked(),
                    divergence: first,
                    later: divs,
                    later_count,
                    partial: None,
                    merge: None,
                    allowed,
                }),
            )
        }
        Err(e) => {
            let (status, code) = match &e {
                EvalError::Unsupported(_) => (ConformStatus::Unsupported, "E0390"),
                EvalError::Internal(_) => (ConformStatus::InternalError, "E0900"),
                EvalError::Limit { .. } => (ConformStatus::ResourceLimit, "E0903"),
            };
            let mut d = plain_diag(src, code, e.to_string());
            if let EvalError::Limit { en, .. } = &e {
                d.message_en = en.clone();
            }
            diagnostics.push(d);
            base(status, "none", bounds, diagnostics, None)
        }
    }
}

// ---- ログを書く（テスト生成） ----

/// ログに書く action 1 件（生成用）。
#[derive(Clone, Debug)]
pub struct ActionRec {
    pub action: usize,
    pub args: Vec<(VarId, RelVal)>,
}

/// 列のフィールドの短い形 `[持ち主, [要素, …]]` を、`[持ち主, 添字, 要素]` の行に展開する。
/// ほかの形の行（3 個の atom など）はそのまま通す。
pub(crate) fn expand_seq_rows(rows: &[Value]) -> Vec<Value> {
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        match r.as_array().map(Vec::as_slice) {
            Some([owner, Value::Array(elems)]) => {
                for (i, e) in elems.iter().enumerate() {
                    out.push(Value::Array(vec![
                        owner.clone(),
                        Value::from(i as i64),
                        e.clone(),
                    ]));
                }
            }
            _ => out.push(r.clone()),
        }
    }
    out
}

/// 状態の列を、ログの JSON のオブジェクト（`sigs`・`static`・`states`・`actions`）にする。
/// `actions` は遷移ごと（`states.len() - 1` 個）。空なら書かない。
pub fn log_object(
    model: &Model,
    states: &[Instance],
    namer: &Namer,
    actions: &[ActionRec],
) -> Map<String, Value> {
    let first = &states[0];
    let name = |a: usize| namer.json(first, a);
    let mut out = Map::new();
    // 変わらない sig（`one sig`・enum は自動なので書かない）
    let mut sigs = Map::new();
    for (i, sg) in model.sigs.iter().enumerate() {
        let id = SigId(i as u32);
        if sig_varying(model, id) || is_dedicated(model, id) || sg.enum_kind.is_some() {
            continue;
        }
        // `one sig`・enum の値の原子は自動で決まるので書かない
        let ms: Vec<usize> = first
            .members(id)
            .into_iter()
            .filter(|&a| {
                first
                    .most_specific(model, a)
                    .is_none_or(|g| !is_dedicated(model, g))
            })
            .collect();
        if !ms.is_empty() {
            sigs.insert(
                sg.name.clone(),
                Value::Array(ms.into_iter().map(name).collect()),
            );
        }
    }
    if !sigs.is_empty() {
        out.insert("sigs".into(), Value::Object(sigs));
    }
    let tuples_json = |inst: &Instance, fi: usize| -> Value {
        Value::Array(
            inst.fields[fi]
                .iter()
                .map(|tp| Value::Array(tp.iter().map(|&a| namer.json(inst, a)).collect()))
                .collect(),
        )
    };
    let mut statics = Map::new();
    for (i, fd) in model.fields.iter().enumerate() {
        if !field_varying(model, fd) && !first.fields[i].is_empty() {
            statics.insert(field_key(model, FieldId(i as u32)), tuples_json(first, i));
        }
    }
    if !statics.is_empty() {
        out.insert("static".into(), Value::Object(statics));
    }
    // 整数のビット幅。既定（4）と違うときだけ書く（書かないと、読む側は既定の幅で調べ、
    // `--bits` で作ったケース・違反のログが「仕様と食い違う」に見える。bugs.md の B9）
    if first.bits != DEFAULT_BITS {
        out.insert("bits".into(), Value::from(first.bits as u64));
    }
    let mut st: Vec<Value> = Vec::new();
    for inst in states {
        let mut m = Map::new();
        for (i, sg) in model.sigs.iter().enumerate() {
            let id = SigId(i as u32);
            if sig_varying(model, id) && !is_dedicated(model, id) && sg.enum_kind.is_none() {
                m.insert(
                    sig_key(model, id),
                    Value::Array(
                        inst.members(id)
                            .into_iter()
                            .filter(|&a| {
                                inst.most_specific(model, a)
                                    .is_none_or(|g| !is_dedicated(model, g))
                            })
                            .map(|a| namer.json(inst, a))
                            .collect(),
                    ),
                );
            }
        }
        for (i, fd) in model.fields.iter().enumerate() {
            if field_varying(model, fd) {
                m.insert(field_key(model, FieldId(i as u32)), tuples_json(inst, i));
            }
        }
        st.push(Value::Object(m));
    }
    out.insert("states".into(), Value::Array(st));
    if !actions.is_empty() {
        out.insert(
            "actions".into(),
            Value::Array(
                actions
                    .iter()
                    .enumerate()
                    .map(|(t, a)| action_value(model, namer, &states[t], a))
                    .collect(),
            ),
        );
    }
    out
}

/// action 1 件の JSON（`{"name": "pay", "args": {"o": "o1"}}`）。
pub fn action_value(model: &Model, namer: &Namer, inst: &Instance, a: &ActionRec) -> Value {
    let act = &model.actions[a.action];
    let mut args = Map::new();
    for (v, val) in &a.args {
        let lv = model.var(*v);
        args.insert(lv.name.clone(), arg_json(namer, inst, lv, val));
    }
    let mut m = Map::new();
    m.insert("name".into(), Value::String(act.name.clone()));
    if !args.is_empty() {
        m.insert("args".into(), Value::Object(args));
    }
    Value::Object(m)
}

// ---- 読みやすい順のキーで JSON を出す ----

/// 出力のキーの並べ方（先にあるものを前に。ほかは辞書順）。ログ・ケースを人が読みやすい順にするため。
const KEY_ORDER: &[&str] = &[
    "id",
    "kind",
    "expect",
    "reason",
    "reason_en",
    "violates",
    "description",
    "name",
    "args",
    "bits",
    "sigs",
    "static",
    "states",
    "actions",
    "attempt",
    "failed_guards",
    "single_term",
    "guard_kind",
];

/// `serde_json::Value` を、[`KEY_ORDER`] の順にキーを並べて出すための包み。
#[derive(Clone, Debug, PartialEq)]
pub struct OrderedValue(pub Value);

fn rank(k: &str) -> usize {
    KEY_ORDER
        .iter()
        .position(|x| *x == k)
        .unwrap_or(KEY_ORDER.len())
}

impl Serialize for OrderedValue {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{SerializeMap, SerializeSeq};
        match &self.0 {
            Value::Object(m) => {
                let mut keys: Vec<&String> = m.keys().collect();
                keys.sort_by(|a, b| (rank(a), a).cmp(&(rank(b), b)));
                let mut out = s.serialize_map(Some(keys.len()))?;
                for k in keys {
                    out.serialize_entry(k, &OrderedValue(m[k].clone()))?;
                }
                out.end()
            }
            Value::Array(xs) => {
                let mut out = s.serialize_seq(Some(xs.len()))?;
                for x in xs {
                    out.serialize_element(&OrderedValue(x.clone()))?;
                }
                out.end()
            }
            other => other.serialize(s),
        }
    }
}

/// 結果の外側だけを作る（診断・結果の本体は呼び出し側が決める）。`concurrent` が使う。
pub(crate) fn outer_result(
    src: &SourceInfo<'_>,
    solver: &str,
    status: ConformStatus,
    bounds: BoundsJson,
    diagnostics: Vec<DiagnosticJson>,
    result: Option<TraceResultJson>,
) -> TraceCheckJson {
    TraceCheckJson {
        schema_version: SCHEMA_VERSION,
        tool: tool_with(solver),
        source: SourceJson {
            file: src.file.to_string(),
            sha256: sha256_hex(src.text),
        },
        command: CommandJson {
            index: None,
            kind: "trace",
            name: None,
        },
        status,
        bounds,
        diagnostics,
        result,
    }
}
