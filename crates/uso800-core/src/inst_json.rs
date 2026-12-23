//! 外のデータ（JSON）から部分インスタンス（`inst`）を読む（`--inst-from`。Round 31。docs/spec/grammar.md の 20.7）。
//!
//! 依存グラフ・設定・ファイルの一覧のような「仕様の外にある事実」を、`inst` の文字を自分で組み立てずに渡すための入口。
//! JSON を `inst` の宣言の文字に直して仕様に足し（[`inst_text`]）、`inst` を書いていないコマンドに付ける
//! （[`attach_inst`]）。意味は `inst` そのもの（下界・上界の境界）で、型検査・境界・翻訳は `inst` と同じ道を通る。
//!
//! # JSON の形
//!
//! ```json
//! { "sigs":   { "Order": ["o1", "o2"], "Item": { "in": ["i1", "i2"], "ni": ["i1"] } },
//!   "fields": { "items": [["o1", "i1"]], "status": { "ni": [["o1", "@Unpaid"]] } } }
//! ```
//!
//! - `sigs`: sig の名前 → 原子の名前の並び。`fields`: フィールドの名前 → 組（持ち主を先頭にした原子の名前の並び）の並び
//! - 値が配列なら `=`（ちょうどこれ）。`{ "in": […], "ni": […] }` なら上界（`in`）と下界（`ni`）。空の配列は `none`
//! - 整数のフィールドの値は JSON の整数（`"size": [["o1", 3]]`）。`inst` の整数の値になる（幅の範囲の外は E0360）
//! - 原子の名前は `inst` の `` `名前 `` になる（英数字と `_`。数字で始めない）。`"@Paid"` のように `@` を付けると、
//!   `one sig`・enum の値の名前（`Paid`）を指す
//! - `sigs`・`fields` のどちらも省いてよい。ほかのキーは E0360 にする（綴りの誤りを黙って捨てない）
//!
//! # 結果 JSON の形（Round 50）
//!
//! `uso800 check|run --json` の結果（反例・例）そのもの、またはその `result`・`result.instance`・`result.trace`
//! （`--next` の配列は、1 つ取り出して渡す）も渡せる（[`from_result`]）。原子は `inst_name`（なければ `label`）で名前をつける。
//! 静的なインスタンスは全体を、`trace` は `static`（`var` でない sig・フィールドと、どこかの状態にある原子）だけを写す
//! （`inst` は 1 つの状態ではなく静的な部分インスタンスなので、状態ごとに変わる値は写さない）。

use serde_json::Value;
use uso800_syntax::ast::{self, CheckTarget, DeclKind, Ident, Scope, ScopeTarget};

/// 足す `inst` の名前。
pub const INST_FROM_NAME: &str = "inst_from_json";

fn is_ident(s: &str) -> bool {
    let mut cs = s.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn atom(v: &Value, at: &str) -> Result<String, String> {
    // 整数のフィールドの値（`"f": [["a1", 3]]`。幅の範囲は、コマンドのスコープに付けたあとで型検査が見る）
    if let Value::Number(n) = v {
        return match n.as_i64() {
            Some(i) => Ok(i.to_string()),
            None => Err(format!(
                "[E0360] {at}: 整数は i64 に収まる整数で書いてください（{n} は書けません）"
            )),
        };
    }
    let Some(s) = v.as_str() else {
        return Err(format!(
            "[E0360] {at}: 原子は文字列（整数のフィールドの値は整数）で書いてください（{v} は書けません）"
        ));
    };
    if let Some(name) = s.strip_prefix('@') {
        if is_ident(name) {
            return Ok(name.to_string());
        }
    } else if is_ident(s) {
        return Ok(format!("`{s}"));
    }
    // 整数を引用符で囲んだ（`"3"`）ときは、整数の書き方を案内する（Round 74）
    let int_hint = if s.parse::<i64>().is_ok() {
        format!("。整数のフィールドの値なら、引用符なしの整数（`{s}`）で書いてください")
    } else {
        String::new()
    };
    Err(format!(
        "[E0360] {at}: 原子の名前「{s}」は使えません（英数字と `_` だけ。数字で始めない。`one sig`・enum の値は `@名前`{int_hint}）"
    ))
}

fn tuple(v: &Value, at: &str, is_sig: bool) -> Result<String, String> {
    match v {
        Value::Array(xs) if !xs.is_empty() => Ok(xs
            .iter()
            .map(|x| atom(x, at))
            .collect::<Result<Vec<_>, _>>()?
            .join(" -> ")),
        // sig の原子は 1 つの文字列でよい
        Value::String(_) if is_sig => atom(v, at),
        Value::Number(_) if is_sig => Err(format!(
            "[E0360] {at}: sig の原子に整数は書けません（整数は整数のフィールドの値だけ）"
        )),
        _ => Err(format!(
            "[E0360] {at}: {}",
            if is_sig {
                "原子の名前（文字列）で書いてください"
            } else {
                "組は原子の名前の並び（空でない配列）で書いてください"
            }
        )),
    }
}

fn set(v: &Value, at: &str, is_sig: bool) -> Result<String, String> {
    let Value::Array(xs) = v else {
        return Err(format!("[E0360] {at}: 配列で書いてください"));
    };
    if xs.is_empty() {
        return Ok("none".to_string());
    }
    let terms = xs
        .iter()
        .map(|x| tuple(x, at, is_sig))
        .collect::<Result<Vec<_>, _>>()?;
    // 構文解析器は、1 つの `+` の鎖を 1000 項までしか受けない（`MAX_CHAIN`。E0201「式の鎖が長すぎます」）。
    // 原子・組が 1000 を超える JSON（ファイルの一覧・URL の一覧など）でも読めるよう、200 項ずつ括弧に包んで足す
    // （利用者は、この文字を自分で直せない。Round 43）
    if terms.len() <= CHUNK {
        return Ok(terms.join(" + "));
    }
    Ok(terms
        .chunks(CHUNK)
        .map(|c| format!("({})", c.join(" + ")))
        .collect::<Vec<_>>()
        .join(" + "))
}

/// `set` が 1 つの鎖にまとめる項の数の上限（構文解析器の `MAX_CHAIN` = 1000 より十分小さく）。
const CHUNK: usize = 200;

fn lines(section: &Value, what: &str, is_sig: bool, out: &mut Vec<String>) -> Result<(), String> {
    let Value::Object(m) = section else {
        return Err(format!(
            "[E0360] \"{what}\" はオブジェクト（名前 → 値）で書いてください"
        ));
    };
    for (name, v) in m {
        let at = format!("{what}.{name}");
        if !is_ident(name) {
            // trace のログの `Owner.name`（07 章）を、`fields` に書いたとき: 持ち主なしの名前で書く（Round 68）
            if let (false, Some((owner, field))) = (is_sig, name.split_once('.'))
                && is_ident(owner)
                && is_ident(field)
            {
                return Err(format!(
                    "[E0360] {at}: 名前「{name}」は使えません。`--inst-from` の JSON の fields には、持ち主なしの名前（`{field}`）で書きます（`Owner.name` の形は trace のログだけです）。同じ名前のフィールドが複数の sig にあるときは、仕様の側でフィールドの名前を分けてください"
                ));
            }
            return Err(format!("[E0360] {at}: 名前「{name}」は使えません"));
        }
        match v {
            Value::Array(_) => out.push(format!("  {name} = {}", set(v, &at, is_sig)?)),
            Value::Object(o) => {
                if o.is_empty() {
                    return Err(format!("[E0360] {at}: \"in\" か \"ni\" が要ります"));
                }
                // 下界を先に書く（読みやすさだけの決まり）
                for key in ["ni", "in"] {
                    if let Some(x) = o.get(key) {
                        out.push(format!("  {name} {key} {}", set(x, &at, is_sig)?));
                    }
                }
                if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "in" | "ni")) {
                    return Err(format!(
                        "[E0360] {at}: 知らないキー「{k}」です（\"in\" と \"ni\" だけ）"
                    ));
                }
            }
            _ => {
                return Err(format!(
                    "[E0360] {at}: 配列（ちょうどこれ）か、{{\"in\": …, \"ni\": …}} で書いてください"
                ));
            }
        }
    }
    Ok(())
}

/// 結果 JSON の形（`instance`・`trace`、またはそれを含む結果）なら、`{ "sigs", "fields" }` の形に直す。
/// 結果 JSON の形でなければ `None`（そのまま `sigs`・`fields` の形として読む）。
pub fn from_result(v: &Value) -> Result<Option<Value>, String> {
    if let Value::Array(_) = v {
        return Err("[E0360] --inst-from の JSON が配列です。`--next` などの結果の配列は、使う 1 つを取り出して渡してください（{\"sigs\": …, \"fields\": …} の形か、1 つの結果・`result.instance`・`result.trace`）".into());
    }
    let Value::Object(top) = v else {
        return Ok(None);
    };
    // 結果 → result → instance / trace、と掘る
    let mut cur = top;
    if let Some(Value::Object(r)) = cur.get("result") {
        cur = r;
    } else if cur.get("result").is_some_and(Value::is_null)
        && (cur.contains_key("status") || cur.contains_key("command"))
    {
        return Err(
            "[E0360] --inst-from: この結果は `result` が null です（反例・例がありません）".into(),
        );
    }
    if let Some(Value::Object(i)) = cur.get("instance") {
        return instance_to_inst(i).map(Some);
    }
    if let Some(Value::Object(t)) = cur.get("trace") {
        return trace_to_inst(t).map(Some);
    }
    if cur.contains_key("atoms") && cur.contains_key("relations") {
        return instance_to_inst(cur).map(Some);
    }
    if cur.contains_key("static") && cur.contains_key("states") {
        return trace_to_inst(cur).map(Some);
    }
    if cur.contains_key("sigs") || cur.contains_key("fields") {
        return Ok(None);
    }
    if top.contains_key("status") || top.contains_key("result") || top.contains_key("command") {
        return Err(
            "[E0360] --inst-from: この結果には、写せる `instance`・`trace` がありません".into(),
        );
    }
    Ok(None)
}

fn trace_to_inst(t: &serde_json::Map<String, Value>) -> Result<Value, String> {
    match t.get("static") {
        Some(Value::Object(st)) => instance_to_inst(st),
        _ => Err("[E0360] --inst-from: trace に `static` がありません".into()),
    }
}

fn sanitize(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        format!("a{s}")
    } else {
        s
    }
}

/// 結果 JSON のインスタンス（`atoms`・`relations`）を、`{ "sigs", "fields" }` の形にする。
fn instance_to_inst(i: &serde_json::Map<String, Value>) -> Result<Value, String> {
    use serde_json::{Map, json};
    use std::collections::{BTreeMap, BTreeSet};
    let bad =
        |m: &str| format!("[E0360] --inst-from: 結果 JSON のインスタンスの形が違います（{m}）");
    let atoms = i
        .get("atoms")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("atoms がありません"))?;
    // id → (inst に書く原子。整数なら数)
    struct A {
        sig: String,
        name: String,
        special: bool,
        ins: Vec<String>,
    }
    let mut table: BTreeMap<String, A> = BTreeMap::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    for a in atoms {
        let id = a
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("atoms[].id"))?;
        let sig = a
            .get("sig")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("atoms[].sig"))?;
        let label = a.get("label").and_then(Value::as_str).unwrap_or(id);
        let enum_atom = a.get("enum").and_then(Value::as_bool).unwrap_or(false);
        // one sig の原子（label が sig の名前）は、名前（`@Admin`）で指す
        let special = enum_atom || label == sig;
        let preferred = a.get("inst_name").and_then(Value::as_str).unwrap_or(label);
        let name = if special {
            label.to_string()
        } else if is_ident(preferred) && !used.contains(preferred) {
            preferred.to_string()
        } else {
            sanitize(id)
        };
        if !special {
            used.insert(name.clone());
        }
        let ins = a
            .get("in")
            .and_then(Value::as_array)
            .map(|v| {
                v.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        table.insert(
            id.to_string(),
            A {
                sig: sig.to_string(),
                name,
                special,
                ins,
            },
        );
    }
    let mut sigs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, a) in &table {
        if a.special || id.starts_with("Int$") || a.sig == "Int" {
            continue;
        }
        sigs.entry(a.sig.clone()).or_default().push(a.name.clone());
        for p in &a.ins {
            sigs.entry(p.clone()).or_default().push(a.name.clone());
        }
    }
    let rels = i
        .get("relations")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("relations がありません"))?;
    let mut fields: Map<String, Value> = Map::new();
    let mut owners: BTreeMap<String, String> = BTreeMap::new();
    for r in rels {
        let name = r
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("relations[].name"))?;
        let owner = r.get("owner").and_then(Value::as_str).unwrap_or("");
        // `var sig` の所属の関係（name == owner）は、sig の側で写した
        if name == owner {
            continue;
        }
        if let Some(prev) = owners.get(name) {
            return Err(format!(
                "[E0360] --inst-from: フィールド名「{name}」が複数の sig にあります（{prev}.{name}・{owner}.{name}）。`inst` には書けないので、`{{\"fields\": …}}` の形でも渡せません。仕様の側でフィールド名を分けてください"
            ));
        }
        owners.insert(name.to_string(), owner.to_string());
        let tuples = r
            .get("tuples")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("relations[].tuples"))?;
        let mut out = Vec::new();
        for t in tuples {
            let t = t.as_array().ok_or_else(|| bad("tuples の組"))?;
            let mut row = Vec::new();
            for x in t {
                let id = x
                    .as_str()
                    .ok_or_else(|| bad("tuples の原子は id の文字列"))?;
                if let Some(n) = id.strip_prefix("Int$") {
                    let n: i64 = n.parse().map_err(|_| bad("整数の原子の id"))?;
                    row.push(json!(n));
                } else if let Some(a) = table.get(id) {
                    row.push(Value::String(if a.special {
                        format!("@{}", a.name)
                    } else {
                        a.name.clone()
                    }));
                } else {
                    return Err(format!(
                        "[E0360] --inst-from: フィールド「{name}」の組に、atoms にない原子「{id}」があります（文字列の原子は写せません）"
                    ));
                }
            }
            out.push(Value::Array(row));
        }
        fields.insert(name.to_string(), Value::Array(out));
    }
    let sigs: Map<String, Value> = sigs
        .into_iter()
        .map(|(k, v)| (k, Value::Array(v.into_iter().map(Value::String).collect())))
        .collect();
    Ok(json!({ "sigs": sigs, "fields": fields }))
}

/// JSON（`{ "sigs", "fields" }` の形か、結果 JSON）を、`sigs`・`fields` だけのオブジェクトに直す。
/// 知らないキーは E0360（綴りの誤りを黙って捨てない）。
pub fn normalize(json: &str) -> Result<serde_json::Map<String, Value>, String> {
    let v: Value = serde_json::from_str(json)
        .map_err(|e| format!("[E0360] --inst-from の JSON を読めません: {e}"))?;
    let v = from_result(&v)?.unwrap_or(v);
    let Value::Object(top) = v else {
        return Err(
            "[E0360] --inst-from の JSON は {\"sigs\": …, \"fields\": …} の形にしてください".into(),
        );
    };
    if let Some(k) = top
        .keys()
        .find(|k| !matches!(k.as_str(), "sigs" | "fields"))
    {
        return Err(format!(
            "[E0360] --inst-from の JSON: 知らないキー「{k}」です（\"sigs\" と \"fields\" だけ）"
        ));
    }
    Ok(top)
}

/// `--inst-from` を複数回指定したときの、JSON のまとめ（Round 111。r109-003）。
///
/// `parts` は（ファイル名, `normalize` した JSON）の並び。`sigs` の名前・`fields` の名前を、ファイルごとに集めて 1 つにする。
/// **同じ sig の名前・同じフィールドの名前が 2 つ以上のファイルにあったら E0360**（中身が同じでも、後勝ちにもしない）。
/// 2 つのファイルの名前を書いたメッセージを返す。ファイルを渡す順は、結果に影響しない（キーは名前の順に並べる）。
pub fn merge(parts: Vec<(String, serde_json::Map<String, Value>)>) -> Result<String, String> {
    use std::collections::BTreeMap;
    let mut merged: BTreeMap<&str, BTreeMap<String, Value>> = BTreeMap::new();
    let mut owner: BTreeMap<(&str, String), String> = BTreeMap::new();
    for (path, top) in parts {
        for (section, what) in [("sigs", "sig"), ("fields", "フィールド")] {
            let Some(v) = top.get(section) else { continue };
            let Value::Object(m) = v else {
                return Err(format!(
                    "[E0360] {path}: \"{section}\" はオブジェクト（名前 → 値）で書いてください"
                ));
            };
            for (name, val) in m {
                if let Some(first) = owner.get(&(section, name.clone())) {
                    return Err(format!(
                        "[E0360] --inst-from が重なっています: {what}「{name}」が {first} と {path} の両方にあります。複数のファイルで同じ sig・同じフィールドは書けません（1 つのファイルにまとめてください）"
                    ));
                }
                owner.insert((section, name.clone()), path.clone());
                merged
                    .entry(section)
                    .or_default()
                    .insert(name.clone(), val.clone());
            }
        }
    }
    let mut out = serde_json::Map::new();
    for (section, m) in merged {
        out.insert(section.to_string(), Value::Object(m.into_iter().collect()));
    }
    Ok(Value::Object(out).to_string())
}

/// JSON から、`inst inst_from_json { … }` の宣言の文字を作る。
///
/// 1 つの原子・組を 1 つの `+` の項にするので、行は長くなりうるが、仕様の文字としてそのまま読める
/// （診断の位置はこの文字の中を指す）。誤りは `[E0360] 場所: 理由` の 1 行。
pub fn inst_text(json: &str) -> Result<String, String> {
    let top = normalize(json)?;
    let mut body = Vec::new();
    if let Some(s) = top.get("sigs") {
        lines(s, "sigs", true, &mut body)?;
    }
    if let Some(f) = top.get("fields") {
        lines(f, "fields", false, &mut body)?;
    }
    Ok(format!(
        "inst {INST_FROM_NAME} {{\n{}\n}}\n",
        body.join("\n")
    ))
}

/// `inst` を書いていない `run`・`check` に、`inst name` を付ける。
/// `check inductive`・`unbounded steps` つきのコマンドは外す（`inst` と組み合わせられない。E0364）。
/// `skip` に宣言の始まりの位置があるコマンドには付けない（部分インスタンスとスコープが合わないコマンド。Round 33）。
pub fn attach_inst(file: &mut ast::File, name: &str, skip_decls: &[usize]) {
    for d in &mut file.decls {
        let at = d.span;
        if skip_decls.contains(&at.start) {
            continue;
        }
        let (scope, skip) = match &mut d.kind {
            DeclKind::Check(c) => (&mut c.scope, matches!(c.target, CheckTarget::Inductive(_))),
            DeclKind::Run(r) => (&mut r.scope, false),
            _ => continue,
        };
        if skip
            || scope.as_ref().is_some_and(|s| {
                s.inst.is_some()
                    || s.items
                        .iter()
                        .any(|t| matches!(t.target, ScopeTarget::UnboundedSteps))
            })
        {
            continue;
        }
        let ident = Ident {
            text: name.to_string(),
            span: at,
        };
        match scope {
            Some(s) => s.inst = Some(ident),
            None => {
                *scope = Some(Scope {
                    default: None,
                    items: Vec::new(),
                    inst: Some(ident),
                    span: at,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_text() {
        let t = inst_text(
            r#"{"sigs":{"Order":["o1","o2"],"Item":{"in":["i1","i2"],"ni":["i1"]}},
               "fields":{"items":[["o1","i1"]],"status":{"ni":[["o1","@Unpaid"]]},"e":[]}}"#,
        )
        .unwrap();
        assert!(t.contains("Order = `o1 + `o2"), "{t}");
        assert!(t.contains("Item ni `i1\n  Item in `i1 + `i2"), "{t}");
        assert!(t.contains("items = `o1 -> `i1"), "{t}");
        assert!(t.contains("status ni `o1 -> Unpaid"), "{t}");
        assert!(t.contains("e = none"), "{t}");
        let t = inst_text(r#"{"fields":{"size":[["o1",3],["o2",-2]]}}"#).unwrap();
        assert!(t.contains("size = `o1 -> 3 + `o2 -> -2"), "{t}");
    }

    #[test]
    fn long_lists_are_grouped_so_the_parser_chain_limit_is_not_hit() {
        // 1500 個の原子・500 個の組。1 つの `+` の鎖は 1000 項までしか読めない（E0201）ので、括弧で包んでつなぐ
        let atoms: Vec<String> = (0..1500).map(|i| format!("\"a{i}\"")).collect();
        let tuples: Vec<String> = (0..500)
            .map(|i| format!("[\"a{i}\",\"a{}\"]", i + 1))
            .collect();
        let json = format!(
            r#"{{"sigs":{{"A":[{}]}},"fields":{{"r":[{}],"s":[["a0","a1"]]}}}}"#,
            atoms.join(","),
            tuples.join(",")
        );
        let t = inst_text(&json).unwrap();
        assert!(t.contains("A = (`a0 + "), "{}", &t[..80]);
        assert!(t.contains(") + (`a200 + "), "{}", &t[..80]);
        // 小さい一覧は、これまでどおり括弧なしの 1 つの鎖
        assert!(t.contains("s = `a0 -> `a1\n"), "{}", &t[..80]);
        for line in t.lines() {
            // 括弧の中を 1 項に畳んだ、一番外側の鎖の長さ
            let outer = line.split('(').count() - 1;
            let flat: String = {
                let mut depth = 0;
                line.chars()
                    .filter(|&c| {
                        if c == '(' {
                            depth += 1;
                        }
                        let keep = depth == 0;
                        if c == ')' {
                            depth -= 1;
                        }
                        keep
                    })
                    .collect()
            };
            assert!(
                flat.matches(" + ").count() < 1000,
                "outer chain in {outer} groups"
            );
        }
    }

    #[test]
    fn rejects_bad_input() {
        for bad in [
            "[]",
            r#"{"sig":{}}"#,
            r#"{"sigs":{"A":["a-1"]}}"#,
            r#"{"sigs":{"A":[1]}}"#,
            r#"{"fields":{"f":[["a",1.5]]}}"#,
            r#"{"fields":{"f":[["a",99999999999999999999]]}}"#,
            r#"{"fields":{"f":["a"]}}"#,
            r#"{"fields":{"f":{"eq":[]}}}"#,
            "{",
        ] {
            let e = inst_text(bad).unwrap_err();
            assert!(e.starts_with("[E0360]"), "{bad}: {e}");
        }
    }
}
