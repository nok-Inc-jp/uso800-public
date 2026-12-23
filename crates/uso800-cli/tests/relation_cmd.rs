//! `uso800 test` の性質の関係（`assert P is … Q`）と `test suite` の出力（Round 19）。

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap()
}

fn fixture(name: &str) -> String {
    format!(
        "{}/../uso800-core/tests/relation/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn json_has_relation_suite_and_result() {
    let out = run(&["test", &fixture("basic.uso"), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let tests = v["tests"].as_array().unwrap();
    let cex = tests
        .iter()
        .find(|t| t["relation"]["verdict"] == "counterexample")
        .unwrap();
    assert_eq!(cex["outcome"], "fail");
    assert_eq!(cex["relation"]["failed"], "q");
    assert!(cex["result"]["instance"]["atoms"].is_array());
    let vac = tests
        .iter()
        .find(|t| t["relation"]["verdict"] == "vacuous")
        .unwrap();
    assert_eq!(vac["relation"]["p_satisfiable"], false);
    assert_eq!(vac["diagnostics"][0]["code"], "E0352");

    let out = run(&["test", &fixture("suite.uso"), "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["suites"][0]["pred"], "Used");
    assert_eq!(v["suites"][0]["pass"], 7);
}

#[test]
fn text_output_is_readable_in_both_modes() {
    let out = run(&["test", &fixture("basic.uso")]);
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("空振り"), "{s}");
    assert!(s.contains("十分条件がスコープの中で成り立ちました"), "{s}");
    let out = run(&["test", &fixture("suite.uso"), "--plain"]);
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("suite for Used: 7 件中 7 件合格"), "{s}");
}
