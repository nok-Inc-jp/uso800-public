//! `uso800 parse` の結合テスト。

use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn error_file() -> String {
    format!(
        "{}/../uso800-syntax/tests/errors/two_errors.uso",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn parse_ok_exits_zero() {
    for f in ["order.uso", "perm.uso"] {
        let out = bin().args(["parse", &example(f)]).output().unwrap();
        assert_eq!(out.status.code(), Some(0));
        let s = String::from_utf8(out.stdout).unwrap();
        assert!(s.contains("読めました！"), "{s}");
    }
    let out = bin()
        .args(["parse", &example("order.uso"), "--plain"])
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    assert_eq!(s.trim(), "OK: 宣言 10, コマンド 4");
}

#[test]
fn parse_error_exits_two_with_carets() {
    let out = bin().args(["parse", &error_file()]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.starts_with("仕様が読めません（2 か所）"), "{s}");
    assert!(s.contains("error[E0201]"), "{s}");
    assert!(s.contains('^'), "{s}");
    let out = bin()
        .args(["parse", "--plain", &error_file()])
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.starts_with("エラー: 2 件"), "{s}");
}

#[test]
fn parse_json_shape() {
    let out = bin()
        .args(["parse", &error_file(), "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["schema_version"], "0.1");
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"].as_array().unwrap().len(), 2);
    assert_eq!(v["diagnostics"][0]["code"], "E0201");
    assert_eq!(v["diagnostics"][0]["span"]["line"], 2);

    let out = bin()
        .args(["parse", &example("perm.uso"), "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["diagnostics"], serde_json::json!([]));
}

#[test]
fn usage_errors_exit_64() {
    for args in [
        vec!["parse"],
        vec!["parse", "/nonexistent/file.uso"],
        vec!["parse", "a.uso", "b.uso"],
        vec!["parse", "--bogus", "x.uso"],
    ] {
        let out = bin().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
    }
}

#[test]
fn type_error_exits_two_with_code() {
    let f = format!(
        "{}/../uso800-core/tests/typeck_errors/e0303_unknown.uso",
        env!("CARGO_MANIFEST_DIR")
    );
    let out = bin().args(["parse", &f]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("error[E0303]"), "{s}");
    assert!(s.contains("もしかして `Staff`"), "{s}");
    assert!(s.contains("修正案"), "{s}");
    let out = bin().args(["parse", &f, "--json"]).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"][0]["code"], "E0303");
    assert_eq!(v["diagnostics"][0]["fix"]["replacement"], "Staff");
}

#[test]
fn type_warning_exits_zero() {
    let f = format!(
        "{}/../uso800-core/tests/typeck_errors/e0410_full.uso",
        env!("CARGO_MANIFEST_DIR")
    );
    let out = bin().args(["parse", &f]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("warning[E0410]"), "{s}");
}
