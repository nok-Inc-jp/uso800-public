//! 要件の表から、仕様の下書き（宣言の骨組み）を作る（`uso800 formalize draft`）。
//!
//! 要件の表（`X.requirements.md`）の「仕様」と「例」の列に書いた名前から、宣言の骨組みを作る。
//! 本体は人（か Claude）が書く。宣言の種類は、要件の種類から決める（docs/spec/formalize.md の 3 章）。
//!
//! | 種類 | 「仕様」の名前から作る宣言 |
//! |---|---|
//! | 構造・仮定 | `invariant 名前`（`init` は `init`。sig の名前かもしれないので、書き換え方をコメントで添える） |
//! | 操作 | `action 名前` |
//! | 安全性・活性 | `assert 名前` と `check 名前` |
//! | 仮定の `fair 名前` | `fair action 名前` |
//!
//! 「例」の `run 名前` は `run 名前 { }`、`test 名前` は `test expect` の項目になる。`example 名前` は作らない（注意）。
//!
//! 下書きの本体は、書き忘れが目立つように作る:
//! assert は `some none`（必ず偽。書くまで反例が出る）、test は `{ } is unsat`（書くまで不合格）。
//! invariant・init・action の空の本体は「何も制約しない」なので、反例が増える向きにだけ働く。
//!
//! 仕様（`X.uso`）を渡すと、仕様にもうある名前は作らない（足りない分だけ。仕様の後ろに足す前提）。

use std::collections::BTreeSet;

use serde::Serialize;

use super::FormalizeIssue;
use crate::requirements::{
    ReqIssue, SpecIndex, check_requirements, parse_example, parse_spec_entry, reading_words,
};

/// 作った宣言 1 つ。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DraftItem {
    /// 要件の ID。
    pub id: String,
    /// `sig`・`invariant`・`init`・`action`・`fair_action`・`assert`・`check`・`run`・`test`。
    pub decl: String,
    pub name: String,
}

/// 下書きの結果。
#[derive(Clone, Debug, Serialize)]
pub struct DraftReport {
    pub ok: bool,
    /// 下書きの `.uso` のテキスト（仕様を渡したときは、後ろに足す分）。
    pub text: String,
    pub items: Vec<DraftItem>,
    /// 仕様にもうあるので作らなかった名前。
    pub existing: Vec<String>,
    pub issues: Vec<FormalizeIssue>,
    /// 要件の表の読み取りの問題（E1001〜E1003 の誤りがあれば `ok` は偽）。
    pub requirement_issues: Vec<ReqIssue>,
}

fn is_ident(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && uso800_syntax::token::Kw::from_word(s).is_none()
}

/// コメントに入れる要件の文（改行を空白に）。
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 要件の表から下書きを作る。`spec` は読めた仕様の索引（あれば、その名前は作らない）。
pub fn draft(req_text: &str, spec: Option<&SpecIndex>) -> DraftReport {
    let report = check_requirements(req_text, None);
    // 表の形の誤り（E1001〜E1003）だけを引き継ぐ。注意（E1008 など）は req check の仕事
    let requirement_issues: Vec<ReqIssue> = report
        .issues
        .iter()
        .filter(|i| matches!(i.code.as_str(), "E1001" | "E1002" | "E1003"))
        .cloned()
        .collect();
    if requirement_issues.iter().any(ReqIssue::is_error) {
        return DraftReport {
            ok: false,
            text: String::new(),
            items: Vec::new(),
            existing: Vec::new(),
            issues: Vec::new(),
            requirement_issues,
        };
    }
    let mut out = String::new();
    out.push_str("// ---- uso800 formalize draft が要件の表から作った下書き ----\n");
    out.push_str(
        "// 本体は空か、わざと偽にしてあります（assert は some none、test は is unsat）。\n",
    );
    out.push_str("// 要件の文を読んで本体を書いてください。解釈が分かれたら uso800 formalize compare で比べます。\n");
    let mut items: Vec<DraftItem> = Vec::new();
    let mut existing: Vec<String> = Vec::new();
    let mut issues: Vec<FormalizeIssue> = Vec::new();
    let mut made: BTreeSet<String> = BTreeSet::new();
    let mut tests: Vec<(String, String)> = Vec::new(); // (名前, 要件の行)
    let has = |name: &str| spec.is_some_and(|ix| ix.has_name(name));
    // `fair 名前` の操作（ほかの要件で `操作` として出てきても、fair action にする）
    let fair_names: BTreeSet<String> = report
        .requirements
        .iter()
        .flat_map(|r| r.spec.iter())
        .filter_map(|e| match parse_spec_entry(e) {
            (true, n) => Some(n.to_string()),
            _ => None,
        })
        .collect();
    for r in &report.requirements {
        let mut header = format!(
            "\n// {} {}{}\n",
            r.id,
            one_line(&r.text),
            if r.draft {
                "（まだ決まっていない要件）"
            } else {
                ""
            }
        );
        // 読み方が分かれる語（E1012）は、本体を書く人が見る所に読み方を添える
        for (w, readings) in reading_words(&r.text) {
            let opts: Vec<&str> = readings.iter().map(|x| x.0).collect();
            header.push_str(&format!("// 「{w}」の読み方: {}\n", opts.join(" / ")));
        }
        let mut block = String::new();
        let todo = format!("  // [案] {}: 本体を書く\n", r.id);
        if r.spec.is_empty() {
            issues.push(FormalizeIssue::new(
                "E1208",
                Some(&r.id),
                r.line,
                format!("{} の「仕様」の列が空なので、宣言の下書きを作れません（名前を決めて書いてください）", r.id),
                format!("{}: the spec column is empty, so no declaration can be drafted", r.id),
            ));
        }
        for e in &r.spec {
            let (fair, name) = parse_spec_entry(e);
            let key = if fair {
                format!("fair {name}")
            } else {
                name.to_string()
            };
            if name == "init" && !fair {
                if spec.is_some_and(SpecIndex::has_init) {
                    existing.push("init".into());
                    continue;
                }
                if made.insert("init".into()) {
                    block.push_str(&format!("init {{\n{todo}}}\n"));
                    items.push(DraftItem {
                        id: r.id.clone(),
                        decl: "init".into(),
                        name: "init".into(),
                    });
                }
                continue;
            }
            if !is_ident(name) {
                issues.push(FormalizeIssue::new(
                    "E1209",
                    Some(&r.id),
                    r.line,
                    format!("{} の「仕様」の「{e}」は、仕様の名前にできません（英字で始まる英数字と _ にしてください）", r.id),
                    format!("{}: `{e}` in the spec column cannot be a declaration name (use ASCII letters, digits and _)", r.id),
                ));
                continue;
            }
            if has(name) {
                existing.push(key);
                continue;
            }
            if !made.insert(name.to_string()) {
                continue;
            }
            let fair = fair || (r.kind == "操作" && fair_names.contains(name));
            let (decl, text) = match (r.kind.as_str(), fair) {
                (_, true) => ("fair_action", format!("fair action {name} {{\n{todo}}}\n")),
                ("操作", _) => ("action", format!("action {name} {{\n{todo}}}\n")),
                ("安全性" | "活性", _) => (
                    "assert",
                    format!(
                        "assert {name} {{\n{todo}  some none  // 下書き: 本体を書くまで、わざと反例が出ます\n}}\ncheck {name}\n"
                    ),
                ),
                // 構造・仮定の名前は、sig か invariant か名前だけでは決められない。invariant にして、書き換え方を添える
                _ => (
                    "invariant",
                    format!(
                        "// 「{name}」が sig（データの種類）なら、この invariant を消して sig {name} {{ … }} を書く\ninvariant {name} {{\n{todo}}}\n"
                    ),
                ),
            };
            block.push_str(&text);
            items.push(DraftItem {
                id: r.id.clone(),
                decl: decl.into(),
                name: name.to_string(),
            });
        }
        for e in &r.examples {
            let Some((kind, name)) = parse_example(e) else {
                continue;
            };
            if !is_ident(name) {
                issues.push(FormalizeIssue::new(
                    "E1209",
                    Some(&r.id),
                    r.line,
                    format!("{} の「例」の「{e}」は、仕様の名前にできません", r.id),
                    format!("{}: `{e}` in the example column cannot be a name", r.id),
                ));
                continue;
            }
            if spec.is_some_and(|ix| ix.has_example(kind, name)) {
                existing.push(format!("{kind} {name}"));
                continue;
            }
            if !made.insert(format!("{kind} {name}")) {
                continue;
            }
            match kind {
                "run" => {
                    block.push_str(&format!(
                        "run {name} {{\n  // [案] {}: この要件を満たす例の条件を書く\n}}\n",
                        r.id
                    ));
                    items.push(DraftItem { id: r.id.clone(), decl: "run".into(), name: name.into() });
                }
                "test" => {
                    tests.push((name.to_string(), r.id.clone()));
                    items.push(DraftItem { id: r.id.clone(), decl: "test".into(), name: name.into() });
                }
                _ => issues.push(FormalizeIssue::new(
                    "E1208",
                    Some(&r.id),
                    r.line,
                    format!("{} の「例」の `example {name}` は、値を具体的に書く必要があるので下書きを作りません", r.id),
                    format!("{}: `example {name}` needs concrete values, so it is not drafted", r.id),
                )),
            }
        }
        if !block.is_empty() {
            out.push_str(&header);
            out.push_str(&block);
        }
    }
    if !tests.is_empty() {
        out.push_str(
            "\n// 「例」の test（式と期待を書くまで、わざと不合格になります）\ntest expect {\n",
        );
        for (name, id) in &tests {
            out.push_str(&format!(
                "  {name}: {{ }} is unsat  // [案] {id}: 式と sat・unsat を書く\n"
            ));
        }
        out.push_str("}\n");
    }
    if items.is_empty() {
        out = String::new();
    }
    // 同じ名前を複数の要件が指すことがある
    let mut seen = BTreeSet::new();
    existing.retain(|n| seen.insert(n.clone()));
    DraftReport {
        ok: true,
        text: out,
        items,
        existing,
        issues,
        requirement_issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQ: &str = "## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-1 | 注文は、未払いで始まる | 構造 | init | run SomeOrder | 状態 |
| REQ-2 | 支払いは、未払いの注文にだけできる | 操作 | pay | test payOnlyUnpaid | 状態 |
| REQ-3 | 出荷した注文は取り消せない | 安全性 | ShippedIsFinal | test cancelShipped, example ex1 | 状態 |
| REQ-4 | 出荷はいつか起こる | 仮定 | fair ship | | |
| REQ-5 | [案] 返金 | 操作 | | | |
| REQ-6 | 名前が日本語 | 構造 | 注文 | | |
";

    #[test]
    fn drafts_skeleton_that_parses() {
        let r = draft(REQ, None);
        assert!(r.ok, "{:?}", r.requirement_issues);
        let decls: Vec<&str> = r.items.iter().map(|i| i.decl.as_str()).collect();
        assert_eq!(
            decls,
            [
                "init",
                "run",
                "action",
                "test",
                "assert",
                "test",
                "fair_action"
            ],
            "{:?}",
            r.items
        );
        let codes: Vec<&str> = r.issues.iter().map(|i| i.code.as_str()).collect();
        assert_eq!(codes, ["E1208", "E1208", "E1209"], "{:?}", r.issues);
        // 読み方が分かれる語（E1012）は、その要件のコメントに読み方を添える
        assert!(
            r.text
                .contains("// 「だけ」の読み方: その条件のときにしか起こせない")
                && r.text.contains("// 「いつか」の読み方: "),
            "{}",
            r.text
        );
        // 下書きは、そのまま構文・型の検査を通る（sig を足せば）
        let spec = format!("sig Order {{}}\n{}", r.text);
        let loaded = crate::typeck::load("d.uso", &spec);
        assert!(!loaded.has_errors(), "{}\n{:?}", spec, loaded.diagnostics);
    }

    #[test]
    fn skips_existing_names() {
        let spec = "sig Order {}\ninit { }\naction pay { }\nassert ShippedIsFinal { some Order }\nrun SomeOrder { }\n";
        let loaded = crate::typeck::load("s.uso", spec);
        let ix = SpecIndex::from_parsed(&loaded.parsed);
        let r = draft(REQ, Some(&ix));
        let names: Vec<&str> = r.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            ["payOnlyUnpaid", "cancelShipped", "ship"],
            "{:?}",
            r.items
        );
        assert!(r.existing.contains(&"init".to_string()));
        assert!(r.existing.contains(&"run SomeOrder".to_string()));
        // 足したあとの仕様も読める
        let all = format!("{spec}{}", r.text);
        assert!(!crate::typeck::load("s.uso", &all).has_errors(), "{all}");
    }

    #[test]
    fn unreadable_table() {
        let r = draft("# no table\n", None);
        assert!(!r.ok);
        assert_eq!(r.requirement_issues[0].code, "E1001");
    }
}
