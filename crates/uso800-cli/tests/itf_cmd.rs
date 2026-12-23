//! `uso800 trace --itf`・`uso800 itf export|import`・`uso800 testgen --format itf` の結合テスト（Round 19）。

use std::process::{Command, Output};

use serde_json::Value;

fn root(rel: &str) -> String {
    format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) -> (Output, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout.clone()).unwrap();
    (out, s)
}

fn tmp(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-itf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_string_lossy().into_owned()
}

#[test]
fn trace_itf_with_map_conforms() {
    let (out, s) = run(&[
        "trace",
        &root("examples/order.uso"),
        "--itf",
        &root("examples/conformance/order-quint.itf.json"),
        "--map",
        &root("examples/conformance/order-quint.map.json"),
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(
        s.starts_with("適合: ログは仕様で許されます（状態 4 個・遷移 3 個"),
        "{s}"
    );
}

#[test]
fn trace_itf_diverges_with_exit_one_and_json() {
    // Shipped の注文を cancel したことにする
    let mut itf: Value = serde_json::from_str(
        &std::fs::read_to_string(root("examples/conformance/order-quint.itf.json")).unwrap(),
    )
    .unwrap();
    itf["states"][3]["status"] =
        serde_json::json!({ "#map": [["o1", "CANCELLED"], ["o2", "UNPAID"]] });
    itf["states"][3]["mbt::nondetPicks"] = serde_json::json!({ "order": "o1" });
    let p = tmp("bad.itf.json");
    std::fs::write(&p, itf.to_string()).unwrap();
    let args = |extra: &'static str| {
        vec![
            "trace".to_string(),
            root("examples/order.uso"),
            "--itf".to_string(),
            p.clone(),
            "--map".to_string(),
            root("examples/conformance/order-quint.map.json"),
            extra.to_string(),
        ]
    };
    let a = args("--json");
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let (out, s) = run(&a);
    assert_eq!(out.status.code(), Some(1), "{s}");
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "diverges");
    assert_eq!(v["result"]["divergence"]["transition"]["from"], 2);
}

#[test]
fn trace_itf_errors_have_locations_and_exit_two() {
    let p = tmp("unmapped.itf.json");
    std::fs::write(
        &p,
        r##"{"vars":["zzz"],"states":[{"zzz":{"#bigint":"1"}}]}"##,
    )
    .unwrap();
    let (out, s) = run(&["trace", &root("examples/order.uso"), "--itf", &p, "--plain"]);
    assert_eq!(out.status.code(), Some(2), "{s}");
    assert!(s.contains("E0721") && s.contains("zzz"), "{s}");
    // 使い方の誤り
    let (out, _) = run(&["trace", &root("examples/order.uso"), "--map", &p]);
    assert_eq!(out.status.code(), Some(64));
    let (out, _) = run(&["trace", &root("examples/order.uso"), "--itf"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn itf_export_import_roundtrip_files() {
    let order = root("examples/order.uso");
    for f in ["order-ok.json", "order-bad.json", "order-partial-ok.json"] {
        let log = root(&format!("examples/conformance/{f}"));
        let itf = tmp(&format!("{f}.itf.json"));
        let (out, _) = run(&["itf", "export", &order, &log, "--out", &itf]);
        assert_eq!(out.status.code(), Some(0), "{f}");
        // ITF から読んだログも、元のログと同じ判定
        let (a, _) = run(&["trace", &order, &log, "--plain"]);
        let (b, s) = run(&["trace", &order, "--itf", &itf, "--plain"]);
        assert_eq!(a.status.code(), b.status.code(), "{f}: {s}");
        let back = tmp(&format!("{f}.back.json"));
        let (out, _) = run(&["itf", "import", &order, &itf, "--out", &back]);
        assert_eq!(out.status.code(), Some(0), "{f}");
        let (c, s) = run(&["trace", &order, &back, "--plain"]);
        assert_eq!(a.status.code(), c.status.code(), "{f}: {s}");
    }
    // 並行のログは ITF にできない（終了コード 2）
    let (out, _) = run(&[
        "itf",
        "export",
        &order,
        &root("examples/conformance/order-nodes-ok.json"),
    ]);
    assert_eq!(out.status.code(), Some(2));
    // 使い方
    let (out, _) = run(&["itf", "bogus", &order, &order]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn testgen_format_itf_writes_files_that_trace_reads_back() {
    let order = root("examples/order.uso");
    let dir = tmp("cases");
    let (out, s) = run(&[
        "testgen",
        &order,
        "--count",
        "4",
        "--steps",
        "5",
        "--rejects",
        "3",
        "--format",
        "itf",
        "--out",
        &dir,
    ]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    let mut n = (0, 0);
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.ends_with(".itf.json"), "{name}");
        let itf: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let expect = itf["#meta"]["uso800"]["log_meta"]["expect"]
            .as_str()
            .unwrap()
            .to_string();
        let (out, s) = run(&["trace", &order, "--itf", p.to_str().unwrap(), "--plain"]);
        if expect == "accept" {
            // 部分ログなしの accept はすべて通る
            assert_eq!(out.status.code(), Some(0), "{name}: {s}");
            n.0 += 1;
        } else {
            // reject（step）は拒むべき操作を足していない前置きなので、前置きのトレースは通る
            assert!(
                matches!(out.status.code(), Some(0) | Some(1)),
                "{name}: {s}"
            );
            n.1 += 1;
        }
    }
    assert!(n.0 >= 1 && n.1 >= 1, "{n:?}");
    // 標準出力（--out なし）は ITF の配列
    let (out, s) = run(&["testgen", &order, "--count", "1", "--format", "itf"]);
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_str(&s).unwrap();
    assert!(v.as_array().is_some_and(|a| !a.is_empty()));
    let (out, _) = run(&["testgen", &order, "--format", "xml"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn itf_accepts_plain_and_changes_nothing() {
    // `--plain` は受け付けて何もしない（ほかのコマンドと同じ形で呼べる。2026-12-01）
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-ok.json");
    let (a, sa) = run(&["itf", "export", &order, &log]);
    let (b, sb) = run(&["itf", "export", &order, &log, "--plain"]);
    assert_eq!(a.status.code(), Some(0));
    assert_eq!(b.status.code(), Some(0));
    assert_eq!(sa, sb);
    let itf = tmp("plain.itf.json");
    std::fs::write(&itf, &sa).unwrap();
    let (c, sc) = run(&["itf", "import", &order, &itf]);
    let (d, sd) = run(&["itf", "import", "--plain", &order, &itf]);
    assert_eq!(c.status.code(), Some(0));
    assert_eq!(d.status.code(), Some(0));
    assert_eq!(sc, sd);
}
