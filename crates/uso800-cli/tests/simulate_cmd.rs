//! `uso800 simulate`（ランダムなシミュレーション）と `uso800 enabled`（いま有効な操作の一覧）の結合テスト。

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
    let dir = std::env::temp_dir().join(format!("uso800-sim-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_string_lossy().into_owned()
}

fn counter() -> String {
    root("crates/uso800-core/tests/unbounded/counter.uso")
}

#[test]
fn simulate_finds_the_counter_overflow_and_the_log_goes_through_trace() {
    let out_log = tmp("counter.log.json");
    let (o, s) = run(&[
        "simulate",
        &counter(),
        "--runs",
        "5",
        "--steps",
        "40",
        "--scope",
        "1",
        "--out",
        &out_log,
        "--plain",
    ]);
    assert_eq!(o.status.code(), Some(1), "{s}");
    assert!(s.starts_with("反例: トレース 0（種 1）の状態 15"), "{s}");
    assert!(s.contains("再現: uso800 simulate"), "{s}");
    assert!(s.contains("乱択"), "見つからないことと限界を書く: {s}");
    // 書き出したトレースは trace に渡せる
    let (o, s) = run(&["trace", &counter(), &out_log, "--plain"]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    // 遊び心あり
    let (_, s) = run(&[
        "simulate",
        &counter(),
        "--runs",
        "5",
        "--steps",
        "40",
        "--scope",
        "1",
    ]);
    assert!(s.starts_with("0o0 嘘はっけん！"), "{s}");
}

#[test]
fn simulate_json_has_bounds_and_stats() {
    let (o, s) = run(&[
        "simulate",
        &root("examples/order.uso"),
        "--runs",
        "7",
        "--steps",
        "10",
        "--seed",
        "3",
        "--json",
    ]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["command"]["kind"], "simulate");
    assert_eq!(v["status"], "no_violation_found");
    assert_eq!(v["bounds"]["complete"], false);
    assert_eq!(v["bounds"]["seed"], 3);
    assert_eq!(v["bounds"]["generator"], "splitmix64");
    assert_eq!(v["result"]["stats"]["runs_done"], 7);
    // 同じ指定は同じ結果
    let (_, s2) = run(&[
        "simulate",
        &root("examples/order.uso"),
        "--runs",
        "7",
        "--steps",
        "10",
        "--seed",
        "3",
        "--json",
    ]);
    assert_eq!(s, s2);
}

#[test]
fn simulate_observe_and_usage_errors() {
    let (o, s) = run(&[
        "simulate",
        &root("examples/order.uso"),
        "--runs",
        "20",
        "--steps",
        "15",
        "--observe",
        "some o: Order | o.status = Shipped",
        "--plain",
    ]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    assert!(
        s.contains("観測 `some o: Order | o.status = Shipped`:"),
        "{s}"
    );
    let (o, _) = run(&["simulate", &root("examples/order.uso"), "--runs", "0"]);
    assert_eq!(o.status.code(), Some(64));
    let (o, _) = run(&[
        "simulate",
        &root("examples/order.uso"),
        "--observe",
        "#Order",
    ]);
    assert_eq!(o.status.code(), Some(2));
    // action のない仕様は未対応
    let (o, _) = run(&["simulate", &root("examples/perm.uso")]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn simulate_cases_replay_through_trace() {
    let cases = tmp("cases.json");
    let (o, s) = run(&[
        "simulate",
        &root("examples/order.uso"),
        "--runs",
        "5",
        "--steps",
        "12",
        "--rejects",
        "2",
        "--cases",
        &cases,
        "--plain",
    ]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&cases).unwrap()).unwrap();
    let list = v["cases"].as_array().unwrap();
    assert!(list.iter().filter(|c| c["expect"] == "accept").count() == 5);
    for (i, c) in list.iter().enumerate() {
        let p = tmp(&format!("case{i}.json"));
        std::fs::write(&p, serde_json::to_string(c).unwrap()).unwrap();
        let (o, s) = run(&["trace", &root("examples/order.uso"), &p, "--plain"]);
        assert_eq!(o.status.code(), Some(0), "{s}");
    }
}

#[test]
fn enabled_from_a_log_step() {
    let (o, s) = run(&[
        "enabled",
        &root("examples/order.uso"),
        "--log",
        &root("examples/conformance/order-ok.json"),
        "--step",
        "0",
        "--plain",
    ]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    assert!(s.contains("pay"), "{s}");
    assert!(s.contains("ガード"), "近似であることを書く: {s}");
    let (o, s) = run(&[
        "enabled",
        &root("examples/order.uso"),
        "--log",
        &root("examples/conformance/order-ok.json"),
        "--step",
        "1",
        "--body",
        "--json",
    ]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["command"]["kind"], "enabled");
    assert!(
        v["result"]["next_state_total"].is_number() || v["result"]["next_state_total"].is_null()
    );
    let (o, _) = run(&["enabled", &root("examples/order.uso")]);
    assert_eq!(o.status.code(), Some(64));
}

#[test]
fn trace_divergence_text_lists_allowed_actions() {
    let (o, s) = run(&[
        "trace",
        &root("examples/order.uso"),
        &root("examples/conformance/order-bad.json"),
    ]);
    assert_eq!(o.status.code(), Some(1), "{s}");
    assert!(s.contains("仕様がこの状態で許す操作"), "{s}");
}

/// 部分ログ（status が状態 1 だけ未知）の状態 1 で有効な操作を、未知の埋め方すべてについて調べる。
#[test]
fn enabled_from_a_partial_log() {
    let (o, s) = run(&[
        "enabled",
        &root("examples/order.uso"),
        "--log",
        &root("examples/conformance/order-partial-ok.json"),
        "--step",
        "1",
        "--json",
    ]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["partial"], true, "{s}");
    assert_eq!(v["result"]["consistent"], true, "{s}");
    assert_eq!(v["result"]["state_has_unknown"], true, "{s}");
    let n: usize = ["enabled", "maybe", "disabled"]
        .iter()
        .map(|k| v["result"][k].as_array().unwrap().len())
        .sum();
    assert_eq!(n, 4, "{s}");
    let (o, s) = run(&[
        "enabled",
        &root("examples/order.uso"),
        "--log",
        &root("examples/conformance/order-partial-ok.json"),
        "--step",
        "1",
        "--plain",
    ]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    assert!(s.contains("未知"), "{s}");
}

/// `always P` の P が未来の演算子を含むときは、偽の反例を出さず、理由つきで飛ばす。
#[test]
fn simulate_skips_assert_with_future_operator_inside_always() {
    let src = std::fs::read_to_string(root("examples/order.uso")).unwrap();
    let src = format!(
        "{src}\nassert PaidShips {{ always all o: Order | o.status = Paid implies eventually o.status = Shipped }}\n"
    );
    let file = tmp("order-paid-ships.uso");
    std::fs::write(&file, src).unwrap();
    let (o, s) = run(&[
        "simulate",
        &file,
        "--assert",
        "PaidShips",
        "--runs",
        "5",
        "--json",
    ]);
    assert_eq!(o.status.code(), Some(0), "{s}");
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "no_violation_found", "{s}");
    assert!(v["result"]["violation"].is_null(), "{s}");
    let skipped = &v["result"]["checked"]["skipped"][0];
    assert_eq!(skipped["what"], "assert PaidShips", "{s}");
    assert!(skipped["reason"].as_str().unwrap().contains("未来"), "{s}");
}

/// `enabled --cmd` は SAT でインスタンスを探すので、`tool.solver` は使ったソルバー。
#[test]
fn enabled_cmd_reports_the_solver() {
    let (o, s) = run(&[
        "enabled",
        &root("examples/order.uso"),
        "--cmd",
        "3",
        "--json",
    ]);
    let v: Value = serde_json::from_str(&s).unwrap_or_else(|e| panic!("{e}: {s}"));
    assert_eq!(o.status.code(), Some(0), "{s}");
    assert_eq!(v["tool"]["solver"], "batsat", "{s}");
    let (_, s) = run(&[
        "enabled",
        &root("examples/order.uso"),
        "--log",
        &root("examples/conformance/order-ok.json"),
        "--step",
        "0",
        "--json",
    ]);
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["tool"]["solver"], "none", "{s}");
}
