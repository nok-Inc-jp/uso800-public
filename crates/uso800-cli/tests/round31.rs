//! Round 31 の CLI の結合テスト（one sig のフレーム・static の値の表示・`--unbounded` の見出し・前提の空振り）。

use std::process::{Command, Output};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) -> (Output, String, String) {
    let out = bin().args(args).output().unwrap();
    let s = String::from_utf8(out.stdout.clone()).unwrap();
    let e = String::from_utf8(out.stderr.clone()).unwrap();
    (out, s, e)
}

#[test]
fn one_sig_update_has_no_frame_warning() {
    let f = fixture("r31_one_sig_frame.uso");
    let (out, s, e) = run(&["check", &f, "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}{e}");
    assert!(!e.contains("E0410"), "{e}");
    // 触れなかった `n` は変わらない
    assert!(s.contains("反例なし"), "{s}");
}

#[test]
fn static_values_are_shown_in_the_trace() {
    let f = fixture("r31_static_values.uso");
    let (out, s, _) = run(&["check", &f]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("static   mode: Run=Fast"), "{s}");
    let (_, s, _) = run(&["check", &f, "--plain"]);
    assert!(s.contains("static   mode: Run=Fast"), "{s}");
    // state 0 より前に出る
    assert!(
        s.find("static").unwrap() < s.find("state 0").unwrap(),
        "{s}"
    );
}

#[test]
fn unbounded_fallback_is_visible() {
    let f = fixture("r31_unbounded.uso");
    let (_, s, _) = run(&["check", &f, "--all", "--unbounded"]);
    // 無界にできたものには注意が付かない
    let first = s.split("# check Next").next().unwrap();
    assert!(first.contains("無制限"), "{s}");
    assert!(!first.contains("--unbounded を頼まれ"), "{s}");
    // 有界になったものには、そのことと理由が付く
    let second = s.split("# check Next").nth(1).unwrap();
    assert!(second.contains("--unbounded を頼まれましたが"), "{s}");
    assert!(second.contains("有界で調べました"), "{s}");
    // JSON
    let (_, j, _) = run(&["check", &f, "--cmd", "Next", "--unbounded", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert_eq!(v["unbounded_fallback"]["requested"], true, "{j}");
    assert!(
        !v["unbounded_fallback"]["reasons"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // `--unbounded` なしでは付かない
    let (_, j, _) = run(&["check", &f, "--cmd", "Next", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert!(v.get("unbounded_fallback").is_none(), "{j}");
}

#[test]
fn vacuous_antecedent_is_reported_and_can_be_turned_off() {
    let f = fixture("r31_vacuity.uso");
    let (out, s, e) = run(&["check", &f, "--cmd", "Vac1", "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}{e}");
    assert!(s.contains("警告 [E0353]"), "{s}");
    assert!(s.contains("IdsUnique"), "{s}");
    let (_, s, _) = run(&["check", &f, "--cmd", "Vac1"]);
    assert!(s.contains("-_- 空振り注意！"), "{s}");
    // JSON
    let (_, j, _) = run(&["check", &f, "--cmd", "Vac2", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert_eq!(v["vacuity"]["vacuous"], true, "{j}");
    assert_eq!(v["vacuity"]["checked"], true);
    assert_eq!(v["vacuity"]["antecedent"], "IdsUnique");
    assert_eq!(v["diagnostics"][0]["code"], "E0353");
    // `--no-vacuity`
    let (_, s, _) = run(&["check", &f, "--cmd", "Vac1", "--no-vacuity", "--plain"]);
    assert!(!s.contains("E0353"), "{s}");
    let (_, j, _) = run(&["check", &f, "--cmd", "Vac1", "--no-vacuity", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert!(v.get("vacuity").is_none(), "{j}");
    // 前提が成り立つ表明には何も付かない
    let (_, s, _) = run(&["check", &f, "--cmd", "Fine", "--plain"]);
    assert!(!s.contains("E0353"), "{s}");
    // `run` には使えない
    let (out, _, e) = run(&["run", &f, "--no-vacuity"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
}

#[test]
fn disj_warning_is_printed() {
    let f = fixture("r31_vacuity.uso");
    let (_, _, e) = run(&["check", &f, "--cmd", "Fine", "--plain"]);
    assert!(e.contains("E0319"), "{e}");
}

/// 前提が「sig が空」のときだけ成り立つ（E0354。Round 33）。
#[test]
fn antecedent_true_only_when_a_sig_is_empty() {
    let f = fixture("r33_vacuity_empty.uso");
    let (_, s, _) = run(&["check", &f, "--cmd", "Vac", "--plain"]);
    assert!(s.contains("警告 [E0354]"), "{s}");
    assert!(s.contains("Wait"), "{s}");
    assert!(!s.contains("E0353"), "{s}");
    let (_, j, _) = run(&["check", &f, "--cmd", "Vac", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert_eq!(v["vacuity"]["checked"], true, "{j}");
    assert_eq!(v["vacuity"]["vacuous"], false, "{j}");
    assert_eq!(v["vacuity"]["only_when_empty"][0], "Wait", "{j}");
    assert_eq!(v["diagnostics"][0]["code"], "E0354", "{j}");
    // Wait が 1 つあれば成り立つ前提には付かない
    let (_, j, _) = run(&["check", &f, "--cmd", "Fine", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert!(v.get("vacuity").is_none(), "{j}");
    // `--no-vacuity` で止められる
    let (_, j, _) = run(&["check", &f, "--cmd", "Vac", "--no-vacuity", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert!(v.get("vacuity").is_none(), "{j}");
}
