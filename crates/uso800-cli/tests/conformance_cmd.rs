//! `uso800 trace`（トレースの検査）と `uso800 testgen`（テスト生成）の結合テスト。

use std::process::{Command, Output};

use serde_json::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn root(rel: &str) -> String {
    format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) -> (Output, String) {
    let out = bin().args(args).output().unwrap();
    let s = String::from_utf8(out.stdout.clone()).unwrap();
    (out, s)
}

fn tmp(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-conf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_string_lossy().into_owned()
}

#[test]
fn trace_ok_log_exits_zero() {
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-ok.json");
    let (out, s) = run(&["trace", &order, &log]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("実装は仕様どおりに動いています"), "{s}");
    assert!(s.contains("状態 5 個・遷移 4 個"), "{s}");
    assert!(s.contains("活性"), "調べていないことを書く: {s}");
    let (out, s) = run(&["trace", &order, &log, "--plain"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(s.starts_with("適合: ログは仕様で許されます"), "{s}");
}

#[test]
fn trace_bad_log_exits_one_with_first_divergence() {
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-bad.json");
    let (out, s) = run(&["trace", &order, &log]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(
        s.starts_with("0o0 実装の嘘はっけん！ 状態 2 → 3 は仕様で許されません"),
        "{s}"
    );
    assert!(s.contains("cancel[o = o1]"), "{s}");
    assert!(s.contains("o.status in Unpaid + Paid"), "{s}");
    assert!(s.contains("このあとにも 1 件のずれ"), "{s}");
    let (out, s) = run(&["trace", &order, &log, "--plain"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(s.starts_with("不一致: 遷移 2→3"), "{s}");
}

#[test]
fn trace_partial_log_that_can_be_completed_exits_zero() {
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-partial-ok.json");
    let (out, s) = run(&["trace", &order, &log]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("実装は仕様どおりに動いています"), "{s}");
    assert!(
        s.contains("記録されていない値を 6 個埋めると仕様どおりになります"),
        "{s}"
    );
    assert!(
        s.contains("状態 1: status = o1 -> Paid, o2 -> Unpaid"),
        "{s}"
    );
    assert!(s.contains("SAT"), "未知を埋めたことを書く: {s}");
    let (out, s) = run(&["trace", &order, &log, "--plain"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(s.starts_with("適合: ログは仕様で許されます"), "{s}");
    assert!(s.contains("6 個埋めると"), "{s}");
    // JSON: 埋めたログ全体が出る
    let (_, s) = run(&["trace", &order, &log, "--json"]);
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "conforms");
    assert_eq!(v["tool"]["solver"], "batsat");
    assert_eq!(v["result"]["partial"]["unknown"]["count"], 6);
    assert!(v["result"]["partial"]["completion"]["log"]["states"].is_array());
    assert!(v["result"]["partial"]["completion"]["log"]["unobserved"].is_null());
}

#[test]
fn trace_partial_log_that_cannot_be_completed_exits_one() {
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-partial-bad.json");
    let (out, s) = run(&["trace", &order, &log]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(
        s.starts_with("0o0 実装の嘘はっけん！ 状態 2 → 3 は仕様で許されません"),
        "{s}"
    );
    assert!(s.contains("どう埋めても"), "{s}");
    assert!(
        s.contains("ここまでは埋められます: 状態 3 個・遷移 2 個"),
        "{s}"
    );
    let (out, s) = run(&["trace", &order, &log, "--plain"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(s.starts_with("不一致: 遷移 2→3"), "{s}");
}

#[test]
fn trace_partial_log_over_the_limit_exits_three() {
    let order = root("examples/order.uso");
    let mut v: Value = serde_json::from_str(
        &std::fs::read_to_string(root("examples/conformance/order-partial-ok.json")).unwrap(),
    )
    .unwrap();
    let st = v["states"][2].clone();
    let states = v["states"].as_array_mut().unwrap();
    while states.len() < 300 {
        states.insert(3, st.clone());
    }
    let path = tmp("partial-long.json");
    std::fs::write(&path, v.to_string()).unwrap();
    let (out, s) = run(&["trace", &order, &path, "--plain"]);
    assert_eq!(out.status.code(), Some(3), "{s}");
    assert!(s.contains("E0901"), "{s}");
}

#[test]
fn trace_json_is_the_result_json() {
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-bad.json");
    let (out, s) = run(&["trace", &order, &log, "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["schema_version"], "0.1");
    assert_eq!(v["tool"]["name"], "uso800");
    assert_eq!(v["source"]["file"], order.as_str());
    assert_eq!(v["command"]["kind"], "trace");
    assert_eq!(v["status"], "diverges");
    assert_eq!(v["bounds"]["steps"], 6);
    assert_eq!(v["bounds"]["complete"], false);
    assert!(v["diagnostics"].as_array().unwrap().is_empty());
    assert_eq!(v["result"]["divergence"]["kind"], "transition");
}

#[test]
fn trace_invalid_log_exits_two() {
    let order = root("examples/order.uso");
    let bad = tmp("not-json.json");
    std::fs::write(&bad, "{ \"states\": [").unwrap();
    let (out, s) = run(&["trace", &order, &bad]);
    assert_eq!(out.status.code(), Some(2), "{s}");
    assert!(s.contains("ログが読めませんでした"), "{s}");
    assert!(s.contains("E0701"), "{s}");
    let (out, s) = run(&["trace", &order, &bad, "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "invalid_log");
    assert_eq!(v["diagnostics"][0]["span"]["file"], bad.as_str());
    // 仕様にない名前
    let wrong = tmp("wrong.json");
    std::fs::write(&wrong, r#"{ "sigs": { "Nope": ["x"] } }"#).unwrap();
    let (out, s) = run(&["trace", &order, &wrong, "--plain"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(s.contains("E0702"), "{s}");
}

#[test]
fn trace_usage_errors_exit_64() {
    let order = root("examples/order.uso");
    let (out, _) = run(&["trace", &order]);
    assert_eq!(out.status.code(), Some(64));
    let (out, _) = run(&["trace", &order, "/no/such.json"]);
    assert_eq!(out.status.code(), Some(64));
    let (out, _) = run(&["trace", &order, &order, "--nope"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn trace_spec_error_exits_two() {
    let bad = tmp("bad.uso");
    std::fs::write(&bad, "sig A {").unwrap();
    let log = root("examples/conformance/order-ok.json");
    let (out, s) = run(&["trace", &bad, &log, "--plain"]);
    assert_eq!(out.status.code(), Some(2), "{s}");
}

#[test]
fn testgen_prints_cases_and_bounds() {
    let order = root("examples/order.uso");
    let (out, s) = run(&["testgen", &order]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("受け入れるべき 3 件"), "{s}");
    assert!(s.contains("accept-1"), "{s}");
    assert!(s.contains("reject-1"), "{s}");
    assert!(s.contains("スコープ:"), "{s}");
    assert!(s.contains("長さ 4 状態"), "{s}");
    let (out, s) = run(&["testgen", &order, "--plain", "--count", "1", "--steps", "3"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(s.starts_with("テストケース: accept 1 件"), "{s}");
    assert!(s.contains("長さ 3 状態"), "{s}");
}

#[test]
fn testgen_reject_lines_say_which_trace_and_state() {
    let order = root("examples/order.uso");
    let (out, s) = run(&["testgen", &order, "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    // どの accept の何番目の状態か、そこへ至る操作、状態の中身、偽のガードが添えられる
    assert!(
        s.contains("accept-1 の状態 1（pay[o=Order$0] のあと）"),
        "{s}"
    );
    assert!(s.contains("偽のガード: o.status = Unpaid"), "{s}");
    // 状態の番号と操作が同じ reject が並んでも、行は互いに違う
    let rejects: Vec<&str> = s.lines().filter(|l| l.contains("reject-")).collect();
    assert!(rejects.len() >= 2, "{s}");
    let mut bodies: Vec<&str> = rejects
        .iter()
        .map(|l| {
            l.trim_start()
                .split_once(' ')
                .map_or("", |x| x.1.trim_start())
        })
        .collect();
    let n = bodies.len();
    bodies.sort_unstable();
    bodies.dedup();
    assert_eq!(bodies.len(), n, "同じに見える reject がある: {s}");
}

#[test]
fn testgen_cases_replay_through_trace() {
    let order = root("examples/order.uso");
    let out_path = tmp("cases.json");
    let (out, s) = run(&["testgen", &order, "--out", &out_path]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains(&out_path), "{s}");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(v["status"], "ok");
    let mut n = 0;
    for c in v["cases"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let f = tmp(&format!("{id}.json"));
        std::fs::write(&f, serde_json::to_string(c).unwrap()).unwrap();
        let (out, s) = run(&["trace", &order, &f, "--plain"]);
        // accept は全体が適合する。reject（step）は、拒むべき操作の前までのログなので、これも適合する
        // （操作を足した再生が diverges になることは、core のテストで確かめている）
        assert_eq!(out.status.code(), Some(0), "{id}: {s}");
        n += 1;
    }
    assert!(n >= 4);
}

#[test]
fn testgen_json_goes_to_stdout() {
    let perm = root("examples/perm.uso");
    let (out, s) = run(&["testgen", &perm, "--json", "--count", "2"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["command"]["kind"], "testgen");
    assert_eq!(v["summary"]["mode"], "structure");
    assert_eq!(v["summary"]["accept"], 2);
    assert_eq!(v["summary"]["reject"], 3);
    assert_eq!(v["bounds"]["complete"], false);
    // 読みやすい順にキーが並ぶ
    let first = s.find("\"id\"").unwrap();
    let sigs = s.find("\"sigs\"").unwrap();
    assert!(first < sigs);
}

#[test]
fn testgen_unsat_spec_exits_one() {
    let f = tmp("contra.uso");
    std::fs::write(
        &f,
        "sig N {}\ninvariant A { some N }\ninvariant B { no N }\n",
    )
    .unwrap();
    let (out, s) = run(&["testgen", &f, "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("ケースなし"), "{s}");
}

#[test]
fn testgen_usage_errors_exit_64() {
    let order = root("examples/order.uso");
    let (out, _) = run(&["testgen"]);
    assert_eq!(out.status.code(), Some(64));
    let (out, _) = run(&["testgen", &order, "--count", "0"]);
    assert_eq!(out.status.code(), Some(64));
    let (out, _) = run(&["testgen", &order, "--bogus"]);
    assert_eq!(out.status.code(), Some(64));
}

// ---- 並行・分散のログ（nodes。docs/spec/conformance.md 9 章） ----

#[test]
fn trace_nodes_log_finds_an_ordering() {
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-nodes-ok.json");
    let (out, s) = run(&["trace", &order, &log]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(
        s.contains("payments#1 → warehouse#1 → payments#2 → payments#3"),
        "{s}"
    );
    assert!(s.contains("実装は仕様どおりに動いています"), "{s}");
    let (out, s) = run(&["trace", &order, &log, "--plain", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    let v: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "conforms");
    let m = &v["result"]["merge"];
    assert_eq!(m["events"], 4);
    assert_eq!(m["after_edges"], 1);
    assert_eq!(m["order"][1], "warehouse#1");
    // 並べたログは、ふつうの trace にそのまま渡せる
    let merged = tmp("merged.json");
    std::fs::write(&merged, serde_json::to_string(&m["merged_log"]).unwrap()).unwrap();
    let (out, s) = run(&["trace", &order, &merged]);
    assert_eq!(out.status.code(), Some(0), "{s}");
}

#[test]
fn trace_nodes_log_that_cannot_be_ordered_exits_one() {
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-nodes-bad.json");
    let (out, s) = run(&["trace", &order, &log]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.starts_with("0o0 実装の嘘はっけん！"), "{s}");
    assert!(s.contains("いちばん長く並べられた前半: 0 個"), "{s}");
    assert!(s.contains("先に warehouse#1 を置く必要があります"), "{s}");
    let (out, s) = run(&["trace", &order, &log, "--plain"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(s.starts_with("不一致: 遷移 0→1"), "{s}");
}

#[test]
fn trace_nodes_log_limits_and_usage() {
    let order = root("examples/order.uso");
    let log = root("examples/conformance/order-nodes-ok.json");
    // 前半の検査の上限が小さいと resource_limit（終了コード 3）
    let (out, s) = run(&["trace", &order, &log, "--max-search", "1"]);
    assert_eq!(out.status.code(), Some(3), "{s}");
    assert!(s.contains("E0901"), "{s}");
    // 出来事の数の上限を超えると invalid_log（終了コード 2）
    let (out, s) = run(&["trace", &order, &log, "--max-events", "2"]);
    assert_eq!(out.status.code(), Some(2), "{s}");
    assert!(s.contains("E0706"), "{s}");
    let (out, _) = run(&["trace", &order, &log, "--max-search", "x"]);
    assert_eq!(out.status.code(), Some(64));
}
