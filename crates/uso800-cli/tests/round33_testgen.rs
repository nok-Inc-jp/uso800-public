//! Round 33 の `testgen`: accept の操作の列の違い・reject のガードの項ごとの網羅・`--format trace`・`simulate --cases-format trace`。

use std::process::Command;

use serde_json::Value;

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

fn json_of(args: &[&str]) -> Value {
    let (_, o, e) = run(args);
    serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o} {e}"))
}

fn example(rel: &str) -> String {
    format!("{}/../../examples/{rel}", env!("CARGO_MANIFEST_DIR"))
}

fn seq(c: &Value) -> Vec<String> {
    c["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn accept_cases_differ_in_their_action_sequences() {
    let order = example("order.uso");
    let v = json_of(&[
        "testgen",
        &order,
        "--count",
        "6",
        "--steps",
        "4",
        "--rejects",
        "0",
        "--json",
    ]);
    let seqs: Vec<Vec<String>> = v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["expect"] == "accept")
        .map(seq)
        .collect();
    assert_eq!(seqs.len(), 6);
    let distinct: std::collections::HashSet<_> = seqs.iter().collect();
    assert_eq!(distinct.len(), 6, "操作の列がどれも違う: {seqs:?}");
    let cov = &v["coverage"];
    assert_eq!(cov["distinct_sequences"], 6);
    assert!(cov["min_distance"].as_u64().unwrap() >= 1);
}

#[test]
fn reject_covers_each_guard_term_once() {
    let order = example("order.uso");
    let v = json_of(&[
        "testgen",
        &order,
        "--count",
        "5",
        "--steps",
        "4",
        "--rejects",
        "6",
        "--single-term",
        "--json",
    ]);
    let rc = &v["reject_coverage"];
    assert_eq!(rc["multi"], 0);
    assert!(rc["single"].as_u64().unwrap() > 0);
    for c in v["cases"].as_array().unwrap() {
        if c["expect"] == "reject" {
            assert_eq!(c["single_term"], true, "{c}");
            assert_eq!(c["failed_guards"].as_array().unwrap().len(), 1);
        }
    }
    for t in rc["terms"].as_array().unwrap() {
        let st = t["status"].as_str().unwrap();
        assert!(
            ["covered", "not_selected", "unfalsifiable", "unconfirmed"].contains(&st),
            "{t}"
        );
        if st == "covered" {
            assert!(t["rejects"].as_u64().unwrap() >= 1);
        }
    }
}

#[test]
fn unfalsifiable_guard_term_is_reported() {
    // 項 `x = A` の否定は、invariant（x は A）と矛盾するので、この項だけが偽になる状態はない
    let spec = "enum V { A, B }\none sig S { var x: one V }\ninit { S.x = A }\ninvariant XIsA { S.x = A }\naction stay[s: S] { s.x = A  s.x' = A }\n";
    let dir = std::env::temp_dir().join(format!("uso800-r33-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("u.uso");
    std::fs::write(&p, spec).unwrap();
    let v = json_of(&[
        "testgen",
        p.to_str().unwrap(),
        "--steps",
        "3",
        "--rejects",
        "2",
        "--json",
    ]);
    let terms = v["reject_coverage"]["terms"].as_array().unwrap();
    assert!(terms.iter().any(|t| t["status"] == "unfalsifiable"), "{v}");
    assert!(!v["skipped"].as_array().unwrap().is_empty());
}

#[test]
fn format_trace_matches_the_run_trace_shape() {
    let order = example("order.uso");
    let v = json_of(&[
        "testgen",
        &order,
        "--count",
        "1",
        "--steps",
        "3",
        "--rejects",
        "1",
        "--format",
        "trace",
    ]);
    for c in v["cases"].as_array().unwrap() {
        let t = &c["trace"];
        assert!(t["static"]["atoms"].is_array(), "{c}");
        assert!(t["states"][0]["relations"].is_array());
        assert!(t["loop_to"].is_null());
        assert!(c.get("states").is_none() && c.get("sigs").is_none());
        if c["expect"] == "reject" {
            assert!(c["attempt"]["args"].is_object());
        }
    }
    // 構造だけの仕様では使えない
    let perm = example("perm.uso");
    let (code, _, _) = run(&["testgen", &perm, "--format", "trace"]);
    assert_eq!(code, 64);
}

#[test]
fn simulate_cases_can_be_written_in_trace_form() {
    let order = example("order.uso");
    let dir = std::env::temp_dir().join(format!("uso800-r33s-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("sim.json");
    let (code, _, e) = run(&[
        "simulate",
        &order,
        "--runs",
        "2",
        "--steps",
        "4",
        "--rejects",
        "1",
        "--cases",
        out.to_str().unwrap(),
        "--cases-format",
        "trace",
        "--json",
    ]);
    assert!(code == 0 || code == 1, "{e}");
    let d: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let cases = d["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    assert!(cases.iter().all(|c| c["trace"]["states"].is_array()));
}
