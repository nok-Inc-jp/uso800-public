//! `uso800 diff` の結合テスト（docs/spec/requirements.md の 3 章）。

use std::path::PathBuf;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-diff-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const BASE: &str = "\
sig A { x: set A }
assert NoSelf { all a: A | no (a & a.x) }
check NoSelf for 3
";

/// before と after を書いて `uso800 diff`（追加の引数つき）を動かす。
fn run(name: &str, before: &str, after: &str, extra: &[&str]) -> (i32, String) {
    let d = tmp(name);
    std::fs::write(d.join("before.uso"), before).unwrap();
    std::fs::write(d.join("after.uso"), after).unwrap();
    let out = bin()
        .current_dir(&d)
        .args(["diff", "before.uso", "after.uso"])
        .args(extra)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

#[test]
fn same_spec_exits_zero() {
    let (code, out) = run("same", BASE, BASE, &["--json"]);
    assert_eq!(code, 0, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["summary"]["needs_approval"], false);
    assert_eq!(v["summary"]["unchanged"], 1);
    assert_eq!(v["items"].as_array().unwrap().len(), 0);
}

#[test]
fn removed_or_weakened_assert_needs_approval() {
    let removed = BASE.replace(
        "assert NoSelf { all a: A | no (a & a.x) }\ncheck NoSelf for 3\n",
        "",
    );
    let (code, out) = run("removed", BASE, &removed, &["--json"]);
    assert_eq!(code, 1, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["summary"]["needs_approval"], true);
    assert_eq!(v["items"][0]["risk"], "assertion_removed");

    let weak = BASE.replace("no (a & a.x)", "some a.x or no a.x");
    let (code, out) = run("weak", BASE, &weak, &["--json"]);
    assert_eq!(code, 1, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["items"][0]["classification"], "weaker");
    assert_eq!(v["items"][0]["risk"], "assertion_weakened");
}

#[test]
fn stronger_assert_exits_zero() {
    let weak = BASE.replace("no (a & a.x)", "some a.x or no a.x");
    let (code, out) = run("strong", &weak, BASE, &["--json"]);
    assert_eq!(code, 0, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["items"][0]["classification"], "stronger");
}

#[test]
fn spec_error_exits_two() {
    let (code, out) = run("err", BASE, "sig A { x: B }\n", &["--json"]);
    assert_eq!(code, 2, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], false);
    assert!(
        v["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("（after）")
    );
    let (code, out) = run("err2", BASE, "sig A { x: B }\n", &["--plain"]);
    assert_eq!(code, 2);
    assert!(out.contains("エラー: 仕様が読めない"), "{out}");
}

#[test]
fn text_voices_and_usage() {
    let removed = BASE.replace(
        "assert NoSelf { all a: A | no (a & a.x) }\ncheck NoSelf for 3\n",
        "",
    );
    let (code, out) = run("t1", BASE, &removed, &["--plain"]);
    assert_eq!(code, 1);
    assert!(out.contains("要承認:"), "{out}");
    assert!(out.contains("removed assert NoSelf"), "{out}");
    let (_, out) = run("t2", BASE, BASE, &[]);
    assert!(out.contains("承認が要る変更はありません"), "{out}");
    for args in [
        vec!["diff"],
        vec!["diff", "a.uso"],
        vec!["diff", "a.uso", "b.uso"],
        vec!["diff", "a.uso", "b.uso", "--nope"],
        vec!["diff", "a.uso", "b.uso", "c.uso"],
    ] {
        let out = bin().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
    }
}

#[test]
fn matches_the_mcp_comparison() {
    // MCP の diff_spec と同じ分類になる（同じ core の比較を使っている）
    let weak = BASE.replace("no (a & a.x)", "some a.x or no a.x");
    let (_, out) = run("mcp", BASE, &weak, &["--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let item = &v["items"][0];
    assert_eq!(item["kind"], "assert");
    assert_eq!(item["name"], "NoSelf");
    assert_eq!(item["change"], "changed");
    assert_eq!(item["evidence"]["before_implies_after"], "holds_in_scope");
    assert_eq!(item["evidence"]["after_implies_before"], "counterexample");
}

// ---- 公平性（kind: fair） ----

const FAIR_BASE: &str = "\
sig S {}
var sig Q in S {}
action put[s: S] { not (s in Q)  Q' = Q + s }
action noop { Q' = Q }
";

/// `put`・`noop` の公平性の書き方を差し込んだ仕様。
fn fair_spec(put: &str, noop: &str) -> String {
    FAIR_BASE
        .replace("action put", &format!("{put}action put"))
        .replace("action noop", &format!("{noop}action noop"))
}

fn fair_items(before: &str, after: &str, name: &str) -> (i32, serde_json::Value) {
    let (code, out) = run(name, before, after, &["--json"]);
    (code, serde_json::from_str(&out).unwrap())
}

#[test]
fn fair_added_needs_approval_and_removed_does_not() {
    let weak = fair_spec("", "");
    let fair = fair_spec("fair ", "");
    let (code, v) = fair_items(&weak, &fair, "fair-add");
    assert_eq!(code, 1, "{v}");
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{v}");
    assert_eq!(items[0]["kind"], "fair");
    assert_eq!(items[0]["name"], "put");
    assert_eq!(items[0]["change"], "added");
    assert_eq!(items[0]["risk"], "assumption_added");
    assert_eq!(items[0]["after"], "fair");
    assert_eq!(v["summary"]["added"], 1);
    assert_eq!(v["summary"]["needs_approval"], true);
    // 外す: 検証が強くなるだけなので承認は要らない
    let (code, v) = fair_items(&fair, &weak, "fair-rm");
    assert_eq!(code, 0, "{v}");
    let it = &v["items"][0];
    assert_eq!(
        (it["kind"].as_str(), it["change"].as_str()),
        (Some("fair"), Some("removed"))
    );
    assert!(it["risk"].is_null());
    assert_eq!(it["before"], "fair");
    assert_eq!(v["summary"]["removed"], 1);
    assert_eq!(v["summary"]["needs_approval"], false);
}

#[test]
fn fair_weak_to_strong_and_back() {
    let weak = fair_spec("fair ", "");
    let strong = fair_spec("strong fair ", "");
    let (code, v) = fair_items(&weak, &strong, "fair-up");
    assert_eq!(code, 1, "{v}");
    let it = &v["items"][0];
    assert_eq!(it["kind"], "fair");
    assert_eq!(it["change"], "changed");
    assert_eq!(it["classification"], "stronger");
    assert_eq!(it["risk"], "assumption_strengthened");
    assert_eq!(it["before"], "fair");
    assert_eq!(it["after"], "strong fair");
    assert_eq!(
        v["items"].as_array().unwrap().len(),
        1,
        "公平性だけの変更では、ほかの項目は出ない"
    );
    let (code, v) = fair_items(&strong, &weak, "fair-down");
    assert_eq!(code, 0, "{v}");
    let it = &v["items"][0];
    assert_eq!(it["classification"], "weaker");
    assert!(it["risk"].is_null());
    assert_eq!(v["summary"]["needs_approval"], false);
}

#[test]
fn fair_any_vs_per_tuple() {
    // 引数の組ごと（既定）は `fair any` より強い仮定
    let any = fair_spec("fair any ", "");
    let each = fair_spec("fair ", "");
    let (code, v) = fair_items(&any, &each, "fair-any-up");
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["items"][0]["classification"], "stronger");
    assert_eq!(v["items"][0]["before"], "fair any");
    let (code, v) = fair_items(&each, &any, "fair-any-down");
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["items"][0]["classification"], "weaker");
    // 強い `any` と弱い組ごとは、どちらでもない（承認が要る）
    let (code, v) = fair_items(&fair_spec("strong fair any ", ""), &each, "fair-inc");
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["items"][0]["classification"], "incomparable");
    assert_eq!(v["items"][0]["risk"], "assumption_strengthened");
    // 引数のない操作では `any` の有無に意味がないので、変更なし
    let (code, v) = fair_items(
        &fair_spec("", "fair "),
        &fair_spec("", "fair any "),
        "fair-noarg",
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["items"].as_array().unwrap().len(), 0, "{v}");
}

#[test]
fn fair_with_the_action_added_or_removed() {
    // 操作ごと消える（公平だった）: 外れた扱い、承認は要らない
    let both = fair_spec("fair ", "fair ");
    let only_put =
        "sig S {}\nvar sig Q in S {}\nfair action put[s: S] { not (s in Q)  Q' = Q + s }\n";
    let (code, v) = fair_items(&both, only_put, "fair-gone");
    assert_eq!(code, 0, "{v}");
    let it = &v["items"][0];
    assert_eq!(
        (
            it["kind"].as_str(),
            it["name"].as_str(),
            it["change"].as_str()
        ),
        (Some("fair"), Some("noop"), Some("removed"))
    );
    // 新しい操作が最初から fair: 足された扱い、承認が要る
    let (code, v) = fair_items(only_put, &both, "fair-new");
    assert_eq!(code, 1, "{v}");
    let it = &v["items"][0];
    assert_eq!(
        (
            it["name"].as_str(),
            it["change"].as_str(),
            it["risk"].as_str()
        ),
        (Some("noop"), Some("added"), Some("assumption_added"))
    );
    // 公平でない新しい操作は何も出ない（操作の本体は構造の変更）
    let (_, v) = fair_items(only_put, &fair_spec("fair ", ""), "fair-new-plain");
    assert_eq!(v["items"].as_array().unwrap().len(), 0, "{v}");
}

#[test]
fn fair_change_does_not_make_assertions_unclassified() {
    // 公平性だけを変えても、表明は「宣言が変わった」扱いにならない
    let with = |fair: &str, rhs: &str| {
        format!(
            "{}assert A1 {{ always ({rhs}) }}\ncheck A1\n",
            fair_spec(fair, "")
        )
    };
    let (_, v) = fair_items(
        &with("", "Q in S"),
        &with("fair ", "Q in S + Q"),
        "fair-mixed",
    );
    let items = v["items"].as_array().unwrap();
    let a1 = items.iter().find(|i| i["kind"] == "assert").unwrap();
    assert_eq!(a1["classification"], "same_in_scope", "{v}");
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "fair" && i["risk"] == "assumption_added")
    );
}

#[test]
fn fair_text_output() {
    let (code, out) = run(
        "fair-text",
        &fair_spec("", ""),
        &fair_spec("fair ", ""),
        &["--plain"],
    );
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("added fair put (要承認: assumption_added)"),
        "{out}"
    );
    assert!(out.contains("要承認:"), "{out}");
}
