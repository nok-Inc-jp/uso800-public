//! `uso800 test <spec> --against <reference>`（Round 26）の CLI: 終了コード・JSON・テキスト（遊び心と `--plain`）・
//! 変異（`--mutants`・`--seed`）・使い方の誤り・時間の上限。比べる本体のテストは core の `tests/against.rs`。

use std::process::Command;

use serde_json::Value;

fn fixture(name: &str) -> String {
    format!(
        "{}/../uso800-core/tests/against/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn json(args: &[&str]) -> (i32, Value) {
    let (c, o, e) = run(args);
    (
        c,
        serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o} {e}")),
    )
}

const REF: &str = "static/reference.uso";

#[test]
fn identical_specs_exit_zero_and_say_so() {
    let (spec, reference) = (fixture("static/identical.uso"), fixture(REF));
    let (c, o, _) = run(&["test", &spec, "--against", &reference]);
    assert_eq!(c, 0, "{o}");
    assert!(o.contains("全部一致しました（8 件）"), "{o}");
    assert!(o.contains("一致  ownerAlwaysReads"), "{o}");
    let (c, o, _) = run(&["test", &spec, "--against", &reference, "--plain"]);
    assert_eq!(c, 0, "{o}");
    assert!(
        o.contains("summary: 8 agree, 0 disagree, 0 inconclusive, 0 unresolved"),
        "{o}"
    );
    assert!(o.contains("AGREE  ownerAlwaysReads"), "{o}");
}

#[test]
fn disagreement_exits_one_with_witness_in_text_and_json() {
    let (spec, reference) = (fixture("static/weaker.uso"), fixture(REF));
    let (c, o, _) = run(&["test", &spec, "--against", &reference]);
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("食い違い  ownerAlwaysReads"), "{o}");
    assert!(
        o.contains("仕様は参照が許さないインスタンスを許しています"),
        "{o}"
    );
    assert!(o.contains("証拠（仕様の側で見つかったインスタンス"), "{o}");
    assert!(o.contains("owns"), "{o}");
    let (c, o, _) = run(&["test", &spec, "--against", &reference, "--plain"]);
    assert_eq!(c, 1);
    assert!(o.contains("DISAGREE  ownerAlwaysReads"), "{o}");
    assert!(o.contains("witness (spec side)"), "{o}");

    let (c, v) = json(&["test", &spec, "--against", &reference, "--json"]);
    assert_eq!(c, 1);
    assert_eq!(v["status"], "ok");
    assert_eq!(v["summary"]["disagree"], 3);
    let t = v["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "ownerAlwaysReads")
        .unwrap();
    assert_eq!(t["verdict"], "disagree");
    assert_eq!(t["witness"]["side"], "spec");
    // 反例・例は、参照の側にあれば参照の側から出る
    let (spec, reference) = (fixture("static/stronger.uso"), fixture(REF));
    let (_, v) = json(&["test", &spec, "--against", &reference, "--json"]);
    let t = v["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "someoneReadsNothing")
        .unwrap();
    assert_eq!(t["witness"]["side"], "reference");
}

#[test]
fn temporal_witness_is_printed_as_a_trace() {
    let (spec, reference) = (
        fixture("temporal/no_remove.uso"),
        fixture("temporal/reference.uso"),
    );
    let (c, o, _) = run(&["test", &spec, "--against", &reference, "--plain"]);
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("DISAGREE  canEmptyAgain"), "{o}");
    assert!(o.contains("state 0"), "{o}");
    assert!(o.contains("witness (reference side)"), "{o}");
}

#[test]
fn unresolved_tests_exit_two_with_codes() {
    let (spec, reference) = (fixture("names.uso"), fixture("names_reference.uso"));
    let (c, o, _) = run(&["test", &spec, "--against", &reference, "--plain"]);
    assert_eq!(c, 2, "{o}");
    assert!(o.contains("UNRESOLVED  usesMissingField"), "{o}");
    assert!(o.contains("E0370"), "{o}");
    assert!(o.contains("E0371"), "{o}");
    let (c, v) = json(&["test", &spec, "--against", &reference, "--json"]);
    assert_eq!(c, 2);
    assert_eq!(v["summary"]["unresolved"], 5);
    let bad = v["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "usesMissingField")
        .unwrap();
    assert_eq!(bad["diagnostics"][0]["code"], "E0370");
    assert!(bad.get("reference").is_none());
}

#[test]
fn broken_files_exit_two_without_panicking() {
    let dir = std::env::temp_dir().join(format!("uso800-against-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.uso");
    std::fs::write(&bad, "sig A {\n").unwrap();
    let bad = bad.to_string_lossy().into_owned();
    let good = fixture(REF);
    // 仕様が読めない
    let (c, o, _) = run(&["test", &bad, "--against", &good, "--plain"]);
    assert_eq!(c, 2, "{o}");
    assert!(o.contains("cannot read"), "{o}");
    // 参照が読めない
    let spec = fixture("static/identical.uso");
    let (c, o, _) = run(&["test", &spec, "--against", &bad, "--plain"]);
    assert_eq!(c, 2, "{o}");
    assert!(o.contains("E0372"), "{o}");
    let (c, v) = json(&["test", &spec, "--against", &bad, "--json"]);
    assert_eq!(c, 2);
    assert_eq!(v["status"], "reference_error");
    assert_eq!(v["diagnostics"][0]["code"], "E0372");
    // 参照のファイルがない
    let (c, _, e) = run(&["test", &spec, "--against", "/nonexistent/x.uso"]);
    assert_eq!(c, 64, "{e}");
}

#[test]
fn usage_errors_are_64() {
    let spec = fixture("static/identical.uso");
    let reference = fixture(REF);
    for args in [
        vec!["test", &spec, "--mutants", "3"],
        vec!["test", &spec, "--seed", "3"],
        vec!["test", &spec, "--against", &reference, "--seed", "3"],
        vec!["test", &spec, "--against", &reference, "--mutants", "0"],
        vec!["test", &spec, "--against", &reference, "--mutants", "201"],
        vec!["test", &spec, "--against", &reference, "--mutants", "x"],
        vec!["test", &spec, "--against"],
        vec!["check", &spec, "--against", &reference],
        vec!["run", &spec, "--mutants", "2"],
    ] {
        let (c, _, e) = run(&args);
        assert_eq!(c, 64, "{args:?}: {e}");
    }
    let (_, _, e) = run(&["test", &spec, "--against", &reference, "--mutants", "201"]);
    assert!(e.contains("E0376"), "{e}");
}

#[test]
fn mutants_report_killed_and_survivors() {
    let reference = fixture("mut/reference.uso");
    let weak = fixture("mut/weak.uso");
    let (c, o, _) = run(&[
        "test",
        &weak,
        "--against",
        &reference,
        "--mutants",
        "50",
        "--plain",
    ]);
    // 食い違いはない。生き残る変異があっても終了コードは 0
    assert_eq!(c, 0, "{o}");
    assert!(
        o.contains("mutation: seed 0, 15 candidates, tried 15, killed 0, survived 15"),
        "{o}"
    );
    assert!(
        o.contains("survived mutants (not killed; may be equivalent):"),
        "{o}"
    );
    assert!(o.contains("mut/reference.uso:6:24"), "{o}");

    let strong = fixture("mut/strong.uso");
    let (c, o, _) = run(&["test", &strong, "--against", &reference, "--mutants", "50"]);
    assert_eq!(c, 0, "{o}");
    assert!(
        o.contains(
            "変異テスト（種 0）: 候補 15 個から 15 個を試して、14 個を殺しました（スコア 93%）"
        ),
        "{o}"
    );
    assert!(
        o.contains("殺せなかった変異（意味が変わらない変異かもしれません）"),
        "{o}"
    );

    let (c, v) = json(&[
        "test",
        &strong,
        "--against",
        &reference,
        "--mutants",
        "50",
        "--seed",
        "5",
        "--json",
    ]);
    assert_eq!(c, 0);
    let m = &v["mutation"];
    assert_eq!(m["seed"], 5);
    assert_eq!(m["killed"], 14);
    assert_eq!(m["survived"], 1);
    let ms = m["mutants"].as_array().unwrap();
    assert_eq!(ms.len(), 15);
    let s = ms.iter().find(|x| x["status"] == "survived").unwrap();
    assert_eq!(s["note"], "not_killed_may_be_equivalent");
    assert_eq!(s["decl_name"], "NoSelfBoss");
    let k = ms.iter().find(|x| x["status"] == "killed").unwrap();
    assert!(k["killed_by"].is_string());
    // 同じ種なら同じ JSON
    let (_, v2) = json(&[
        "test",
        &strong,
        "--against",
        &reference,
        "--mutants",
        "50",
        "--seed",
        "5",
        "--json",
    ]);
    assert_eq!(v, v2);
}

#[test]
fn timeout_makes_inconclusive_and_exit_three() {
    let f = fixture("timeout.uso");
    let (c, v) = json(&["test", &f, "--against", &f, "--timeout", "0.2", "--json"]);
    assert_eq!(c, 3, "{v}");
    assert_eq!(v["tests"][0]["verdict"], "inconclusive");
    assert_eq!(v["summary"]["inconclusive"], 1);
    let (c, o, _) = run(&["test", &f, "--against", &f, "--timeout", "0.2", "--plain"]);
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("INCONCLUSIVE"), "{o}");
}

#[test]
fn plain_test_without_against_is_unchanged() {
    let spec = fixture("static/identical.uso");
    let (c, o, _) = run(&["test", &spec, "--plain"]);
    assert!(c == 0 || c == 1, "{o}");
    assert!(o.contains("テスト: 8 件中"), "{o}");
    assert!(!o.contains("AGREE"));
}

#[test]
fn inst_scopes_work_through_the_cli() {
    let (spec, reference) = (fixture("inst/spec.uso"), fixture("inst/reference.uso"));
    let (c, v) = json(&["test", &spec, "--against", &reference, "--json"]);
    assert_eq!(c, 1);
    assert_eq!(v["summary"]["disagree"], 1);
    assert_eq!(v["tests"][0]["spec"]["bounds"]["inst"]["name"], "Full");
}
