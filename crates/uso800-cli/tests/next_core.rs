//! `--next N`、unsat core の表示、空振りの警告 E0331。

use std::process::{Command, Output};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn root(rel: &str) -> String {
    format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"))
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) -> (Output, String) {
    let out = bin().args(args).output().unwrap();
    let s = String::from_utf8(out.stdout.clone()).unwrap();
    (out, s)
}

#[test]
fn next_prints_following_examples() {
    let f = fixture("subsets.uso");
    let (out, s) = run(&["run", &f, "--next", "3"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("ほんとの例も見つけました"), "{s}");
    assert!(s.contains("別の例（2/3）"), "{s}");
    assert!(s.contains("別の例（3/3）"), "{s}");
    assert!(!s.contains("別の例（4/3）"), "{s}");
    assert!(
        !s.contains("これで全部です"),
        "3 個で止めたので打ち止めではない: {s}"
    );
    // 全部出し切る
    let (_, s) = run(&["run", &f, "--next", "10", "--plain"]);
    assert!(s.contains("別の例（4/10）"), "{s}");
    assert!(!s.contains("別の例（5/10）"), "{s}");
    assert!(s.contains("全 4 件（これ以上ありません）"), "{s}");
    let (_, s) = run(&["run", &f, "--next", "10"]);
    assert!(s.contains("これで全部です（全 4 個）"), "{s}");
}

#[test]
fn next_json_has_one_result_per_solution() {
    let f = fixture("subsets.uso");
    let (out, s) = run(&["run", &f, "--next", "10", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    let arr = v.as_array().expect("複数の解は配列");
    assert_eq!(arr.len(), 4);
    let mut seen = std::collections::BTreeSet::new();
    for (i, r) in arr.iter().enumerate() {
        assert_eq!(r["status"], "sat");
        assert_eq!(r["solution"]["index"], i + 1);
        assert_eq!(r["solution"]["of_requested"], 10);
        assert_eq!(r["solution"]["exhausted"], i == 3);
        assert!(seen.insert(r["result"]["instance"]["relations"].to_string()));
    }
    // --next なしなら solution の欄はない
    let (_, s) = run(&["run", &f, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert!(v.get("solution").is_none());
    // 1 つだけなら配列にならない
    let (_, s) = run(&["run", &f, "--next", "1", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert!(v.is_object());
    assert_eq!(v["solution"]["index"], 1);
}

#[test]
fn next_works_for_check_counterexamples_and_temporal_specs() {
    let order = root("examples/order.uso");
    let (out, s) = run(&["check", &order, "--cmd", "EveryOrderShips", "--next", "2"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("0o0 嘘はっけん！ EveryOrderShips"), "{s}");
    assert!(s.contains("別の反例（2/2）"), "{s}");
    let (_, s) = run(&["run", &order, "--next", "2", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert!(v.as_array().is_some_and(|a| a.len() == 2), "{s}");
    assert_ne!(v[0]["result"]["trace"], v[1]["result"]["trace"]);
}

#[test]
fn next_only_reports_a_non_solution_once() {
    // 例が見つからない run では solution の欄を付けず、core を出す
    let (out, s) = run(&["run", &fixture("vacuous.uso"), "--next", "3", "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(!s.contains("別の例"), "{s}");
}

#[test]
fn next_needs_a_positive_integer() {
    let f = fixture("subsets.uso");
    for bad in ["0", "-1", "x"] {
        let (out, _) = run(&["run", &f, "--next", bad]);
        assert_eq!(out.status.code(), Some(64), "{bad}");
    }
    // test には --next はない
    let (out, _) = run(&["test", &root("examples/perm.uso"), "--next", "2"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn test_prints_the_cause_of_a_passing_unsat() {
    let perm = root("examples/perm.uso");
    let (out, s) = run(&["test", &perm]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("矛盾の原因: invariant NoRoleCycle（"), "{s}");
    assert!(s.contains("perm.uso:24）"), "{s}");
    let (_, s) = run(&["test", &perm, "--plain"]);
    assert!(
        s.contains("矛盾の原因(must): invariant NoRoleCycle（"),
        "{s}"
    );
    let (_, s) = run(&["test", &perm, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    let t = &v["tests"][1];
    assert_eq!(t["name"], "cycleImpossible");
    assert_eq!(t["core"]["must"][0]["decl"], "invariant NoRoleCycle");
    assert_eq!(t["core"]["minimal"], true);
}

#[test]
fn check_ok_shows_the_core_and_the_bounds() {
    let spec = root("crates/uso800-core/tests/specs/field_one.uso");
    let (out, s) = run(&["check", &spec, "--cmd", "0"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("-u0 嘘は見つかりませんでした（"), "{s}");
    assert!(s.contains("矛盾の原因:"), "{s}");
    let (_, s) = run(&["check", &spec, "--cmd", "0", "--plain"]);
    assert!(s.contains("反例なし（スコープ:"), "{s}");
    assert!(s.contains("矛盾の原因(must):"), "{s}");
}

#[test]
fn vacuous_check_warns_in_text_and_json() {
    let f = fixture("vacuous.uso");
    let (out, s) = run(&["check", &f]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "警告は終了コードに影響しない: {s}"
    );
    assert!(s.contains("-_- 空振り注意！"), "{s}");
    assert!(
        s.contains("前提（invariant など）だけで矛盾しています。この check は空振りです"),
        "{s}"
    );
    // 前提だけの矛盾なので、2つの invariant はどちらも欠かせない（must）
    assert!(s.contains("矛盾の原因: invariant Some1（"), "{s}");
    assert!(s.contains("invariant None1（"), "{s}");
    let (_, s) = run(&["check", &f, "--plain"]);
    assert!(s.contains("警告 [E0331]"), "{s}");
    assert!(
        s.contains("矛盾の原因(must): invariant Some1") && s.contains("invariant None1"),
        "{s}"
    );
    let (_, s) = run(&["check", &f, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "ok");
    let d = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "E0331")
        .expect("E0331");
    assert_eq!(d["severity"], "warning");
    assert!(d["message_en"].as_str().unwrap().contains("vacuous"));
    assert_eq!(v["result"]["core"]["must"][0]["kind"], "invariant");
}

#[test]
fn temporal_and_int_specs_show_a_core() {
    let order = root("examples/order.uso");
    let (out, s) = run(&["check", &order, "--cmd", "ShippedIsFinal"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("矛盾の原因:"), "{s}");
    assert!(s.contains("ShippedIsFinal"), "{s}");
    assert!(!s.contains("空振り"), "{s}");
}

#[test]
fn symmetry_breaking_shrinks_next_enumeration() {
    // 対称性の除去が有効（既定）だと、Item を入れ替えた同型な解は出ない（subsets.uso は切ってあるので 4 つ）
    let f = fixture("subsets_sym.uso");
    let (out, s) = run(&["run", &f, "--next", "10", "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("別の例（3/10）"), "{s}");
    assert!(!s.contains("別の例（4/10）"), "{s}");
    assert!(s.contains("全 3 件（これ以上ありません）"), "{s}");
    let (_, s) = run(&["run", &f, "--next", "10", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 3);
    assert!(
        v.as_array()
            .unwrap()
            .iter()
            .all(|r| r["stats"]["symmetry_breaking"] == true)
    );
    let (_, s) = run(&["run", &fixture("subsets.uso"), "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["stats"]["symmetry_breaking"], false);
}
