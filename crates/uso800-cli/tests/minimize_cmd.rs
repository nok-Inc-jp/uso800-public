//! `minimize`・`maximize`（最小の反例・例。Round 26）の CLI: 結果 JSON・テキスト・`--minimize`・`--maximize`・
//! 診断・`--next`・`--timeout`・`inst` との組み合わせ。

use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use serde_json::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn run(args: &[&str]) -> (Output, String, String) {
    let out = bin().args(args).output().unwrap();
    let o = String::from_utf8_lossy(&out.stdout).into_owned();
    let e = String::from_utf8_lossy(&out.stderr).into_owned();
    (out, o, e)
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn tmp(name: &str, text: &str) -> String {
    let d: PathBuf = std::env::temp_dir().join(format!("uso800-minimize-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_str().unwrap().to_string()
}

const SHOP: &str = "sig Item {}
sig Order { items: set Item }
pred Busy { some o: Order | #o.items >= 2 }
run Busy for 4 minimize atoms
run Busy for 4 minimize #Item, #Order
run Busy for 4 maximize #Order
check { all o: Order | #o.items < 2 } for 3 minimize atoms
run Busy for 4
";

fn json(args: &[&str]) -> Value {
    let (out, o, e) = run(args);
    assert!(out.status.code().is_some(), "{e}");
    let v: Value = serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}\n{o}\n{e}"));
    // 結果が複数のとき（`--next`・探索）は配列。`results` の形にそろえる
    match v {
        Value::Array(rs) => serde_json::json!({ "results": rs }),
        v => v,
    }
}

#[test]
fn json_has_minimized_with_value_and_proof() {
    let f = tmp("shop.uso", SHOP);
    let v = json(&["run", &f, "--cmd", "0", "--json"]);
    assert_eq!(v["status"], "sat");
    let m = &v["minimized"];
    assert_eq!(m["value"], serde_json::json!([3]));
    assert_eq!(m["proven"], true);
    assert_eq!(m["within"], "bounds");
    assert_eq!(
        m["objective"],
        serde_json::json!([{"goal": "minimize", "term": "atoms"}])
    );
    assert!(m["iterations"].as_u64().unwrap() >= 2);
    // 原子は 3 つ（Item 2・Order 1）
    let atoms = v["result"]["instance"]["atoms"].as_array().unwrap();
    assert_eq!(atoms.len(), 3, "{atoms:?}");
    // 辞書式（#Item、#Order）
    let v = json(&["run", &f, "--cmd", "1", "--json"]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([2, 1]));
    // 最大化
    let v = json(&["run", &f, "--cmd", "2", "--json"]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([4]));
    assert_eq!(v["minimized"]["objective"][0]["goal"], "maximize");
    // check の反例
    let v = json(&["check", &f, "--cmd", "3", "--json"]);
    assert_eq!(v["status"], "violation");
    assert_eq!(v["minimized"]["value"], serde_json::json!([3]));
    // 目的のないコマンドには付かない
    let v = json(&["run", &f, "--cmd", "4", "--json"]);
    assert!(v.get("minimized").is_none(), "{v}");
}

#[test]
fn text_output_says_the_range() {
    let f = tmp("shop_text.uso", SHOP);
    let (_, o, _) = run(&["run", &f, "--cmd", "0"]);
    assert!(o.contains("最適化: 最小 atoms = 3"), "{o}");
    assert!(o.contains("このスコープの中で最適と確かめました"), "{o}");
    let (_, o, _) = run(&["run", &f, "--cmd", "1", "--plain"]);
    assert!(o.contains("最小 #Item = 2, 最小 #Order = 1"), "{o}");
    let (_, o, _) = run(&["run", &f, "--cmd", "2"]);
    assert!(o.contains("最大 #Order = 4"), "{o}");
}

#[test]
fn flags_set_or_replace_the_objective() {
    let f = tmp("shop_flag.uso", SHOP);
    // 目的のないコマンドに付ける
    let v = json(&["run", &f, "--cmd", "4", "--minimize", "atoms", "--json"]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([3]));
    // sig の名前（その大きさ）の並び
    let v = json(&[
        "run",
        &f,
        "--cmd",
        "4",
        "--minimize",
        "Item, Order",
        "--json",
    ]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([2, 1]));
    assert_eq!(v["minimized"]["objective"][0]["term"], "Item");
    // 最大化
    let v = json(&["run", &f, "--cmd", "4", "--maximize", "#Item", "--json"]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([4]));
    // 向きの語を混ぜる
    let v = json(&[
        "run",
        &f,
        "--cmd",
        "4",
        "--minimize",
        "#Order, maximize #Item",
        "--json",
    ]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([1, 4]));
    // ソースの目的を置き換える
    let v = json(&["run", &f, "--cmd", "0", "--maximize", "#Order", "--json"]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([4]));
    // `=` の形
    let v = json(&["run", &f, "--cmd", "4", "--minimize=atoms", "--json"]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([3]));
}

#[test]
fn flag_errors_are_diagnosed() {
    let f = tmp("shop_err.uso", SHOP);
    // 真偽値の式
    let (out, _, e) = run(&["run", &f, "--cmd", "4", "--minimize", "some Order"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
    assert!(e.contains("E0366"), "{e}");
    // 知らない名前
    let (out, _, e) = run(&["run", &f, "--cmd", "4", "--minimize", "Zzz"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
    assert!(e.contains("E0303"), "{e}");
    // 読めない
    let (out, _, e) = run(&["run", &f, "--cmd", "4", "--minimize", "#"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
    // 両方
    let (out, _, e) = run(&["run", &f, "--minimize", "atoms", "--maximize", "atoms"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
    // test では使えない
    let (out, _, e) = run(&["test", &f, "--minimize", "atoms"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
}

#[test]
fn deadlock_and_inductive_refuse_e0365() {
    let src = "var sig V {}
action grow { some v: V' - V | V' = V + v }
assert P { always (#V < 3) }
check deadlock for 3, 3 steps
check inductive P for 3
check P for 3 V, 4 steps
";
    let f = tmp("dead.uso", src);
    let (out, _, e) = run(&["check", &f, "--cmd", "0", "--minimize", "atoms"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
    assert!(e.contains("E0365"), "{e}");
    // --all: 付けられないコマンドはそのまま実行し、付けられるものには付く
    let (_, o, e) = run(&["check", &f, "--all", "--minimize", "atoms", "--json"]);
    assert!(e.contains("E0365"), "{e}");
    let v: Value = serde_json::from_str(&o).unwrap();
    let rs = v["results"].as_array().unwrap();
    assert!(rs[0].get("minimized").is_none());
    assert!(
        rs[2]["minimized"]["proven"].as_bool().is_some(),
        "{}",
        rs[2]
    );
    // ソースに書いても、型検査が断る（E0365）
    let f = tmp(
        "dead2.uso",
        "var sig V {}\ncheck deadlock for 3, 3 steps minimize atoms\n",
    );
    let (out, o, _) = run(&["check", &f, "--json"]);
    assert_eq!(out.status.code(), Some(2), "{o}");
    assert!(o.contains("E0365"), "{o}");
}

#[test]
fn source_diagnostics_e0366_e0367() {
    let f = tmp("bad1.uso", "sig A {}\nrun { } for 3 minimize some A\n");
    let (out, o, _) = run(&["run", &f, "--json"]);
    assert_eq!(out.status.code(), Some(2), "{o}");
    assert!(o.contains("E0366"), "{o}");
    let f = tmp(
        "bad2.uso",
        "sig A { var v: set A }\nrun { } for 3 minimize #A.v'\n",
    );
    let (out, o, _) = run(&["run", &f, "--json"]);
    assert_eq!(out.status.code(), Some(2), "{o}");
    assert!(o.contains("E0367"), "{o}");
}

#[cfg(feature = "cadical")]
#[test]
fn certify_is_refused_e0369() {
    let f = tmp("cert.uso", SHOP);
    let (out, _, e) = run(&["check", &f, "--cmd", "3", "--certify"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
    assert!(e.contains("E0369"), "{e}");
    let (out, _, e) = run(&["run", &f, "--cmd", "4", "--certify", "--minimize", "atoms"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
    assert!(e.contains("E0369"), "{e}");
    // 目的のないコマンドの証明書は、これまでどおり
    let (out, _, e) = run(&[
        "check",
        &f,
        "--cmd",
        "3",
        "--certify",
        "--maximize",
        "atoms",
    ]);
    assert_eq!(out.status.code(), Some(64), "{e}");
}

#[cfg(feature = "cadical")]
#[test]
fn cadical_gives_the_same_optimum() {
    let f = tmp("cadical.uso", SHOP);
    for cmd in ["0", "1", "2"] {
        let a = json(&["run", &f, "--cmd", cmd, "--json"]);
        let b = json(&["run", &f, "--cmd", cmd, "--solver", "cadical", "--json"]);
        assert_eq!(a["minimized"]["value"], b["minimized"]["value"], "{cmd}");
        assert_eq!(b["minimized"]["proven"], true);
    }
}

#[test]
fn next_returns_only_optimal_solutions() {
    // 最小の解（原子 3 つ）を `--next` で数える。どれも最適で、数は最小化なしでの「原子 3 つの解」の数と同じ
    let src = "sig Item {}
sig Order { items: set Item }
option symmetry = off
pred Busy { some o: Order | #o.items >= 2 }
run Busy for 3 minimize atoms
run { #Order = 1 and #Item = 2 and some o: Order | #o.items = 2 } for 3
";
    let f = tmp("next.uso", src);
    let v = json(&["run", &f, "--cmd", "0", "--next", "50", "--json"]);
    let rs = v["results"].as_array().unwrap();
    let sat: Vec<&Value> = rs.iter().filter(|r| r["status"] == "sat").collect();
    assert!(!sat.is_empty());
    for r in &sat {
        assert_eq!(r["minimized"]["value"], serde_json::json!([3]), "{r}");
        assert_eq!(r["minimized"]["proven"], true);
    }
    let w = json(&["run", &f, "--cmd", "1", "--next", "50", "--json"]);
    let ws: Vec<Value> = match w.get("results") {
        Some(r) => r.as_array().unwrap().clone(),
        None => vec![w.clone()],
    };
    let n = ws.iter().filter(|r| r["status"] == "sat").count();
    assert_eq!(sat.len(), n, "最適な解の数が、同じ形を直接数えた数と違う");
    assert_eq!(rs.last().unwrap()["solution"]["exhausted"], true);
}

#[test]
fn explore_starts_from_the_minimal_solution() {
    let f = tmp("explore.uso", SHOP);
    let v = json(&[
        "run", &f, "--cmd", "0", "--new", "config", "--next", "2", "--json",
    ]);
    let rs = v["results"].as_array().unwrap();
    assert!(!rs.is_empty(), "{v}");
    // 探索で出す別の解は、目的を課さない（`minimized` は付かない）
    for r in rs {
        assert!(r.get("minimized").is_none(), "{r}");
    }
}

#[test]
fn unbounded_flag_leaves_minimized_commands_bounded() {
    let src = "var sig V {}
action grow { some v: V' - V | V' = V + v }
assert P { always (#V < 3) }
check P for 3 V, 4 steps minimize atoms
check P for 3 V, 4 steps
";
    let f = tmp("unb.uso", src);
    let v = json(&["check", &f, "--all", "--unbounded", "--json"]);
    let rs = v["results"].as_array().unwrap();
    assert!(rs[0]["bounds"]["steps_unbounded"].is_null(), "{}", rs[0]);
    assert_eq!(rs[0]["status"], "violation");
    assert!(rs[0]["minimized"]["proven"].as_bool().is_some());
}

#[test]
fn timeout_during_minimization_keeps_the_solution_unproven() {
    let t = Instant::now();
    let (out, o, e) = run(&[
        "run",
        &fixture("hard_minimize.uso"),
        "--timeout",
        "3",
        "--json",
    ]);
    assert!(t.elapsed() < Duration::from_secs(120), "{:?}", t.elapsed());
    let v: Value = serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}\n{o}\n{e}"));
    // 解は本物なので、状態は sat のまま
    assert_eq!(v["status"], "sat", "{o}");
    assert_eq!(out.status.code(), Some(0), "{e}");
    let m = &v["minimized"];
    assert_eq!(m["proven"], false);
    assert_eq!(m["timed_out"], true);
    // 見つけた最良の値（11）は、本当の最大
    assert_eq!(m["value"], serde_json::json!([11]));
    assert!(
        m["message_en"]
            .as_str()
            .unwrap()
            .contains("not established")
    );
    let codes: Vec<&str> = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"E0902"), "{codes:?}");
    // テキストでも、最適とは確かめていないと言う
    let (_, o, _) = run(&["run", &fixture("hard_minimize.uso"), "--timeout", "3"]);
    assert!(o.contains("最適とは確かめられていません"), "{o}");
}

#[test]
fn first_solve_timeout_is_still_timeout() {
    // 最初の解が見つからないうちに時間切れなら、これまでどおり status は timeout
    let (out, o, _) = run(&[
        "run",
        &fixture("hard_ramsey.uso"),
        "--timeout",
        "0.5",
        "--minimize",
        "atoms",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}");
    let v: Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["status"], "timeout");
    assert!(v.get("minimized").is_none());
}

#[test]
fn inst_lower_bounds_force_atoms() {
    let src = "sig Item {}
sig Order { items: set Item }
inst Small { Order = `o1 + `o2
 Item ni `i1 }
pred Busy { some o: Order | some o.items }
run Busy for 4 but inst Small minimize atoms
run Busy for 4 minimize atoms
";
    let f = tmp("inst.uso", src);
    let v = json(&["run", &f, "--cmd", "0", "--json"]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([3]));
    assert_eq!(v["bounds"]["inst"]["name"], "Small");
    let v = json(&["run", &f, "--cmd", "1", "--json"]);
    assert_eq!(v["minimized"]["value"], serde_json::json!([2]));
}

#[test]
fn all_runs_every_command_with_its_objective() {
    let f = tmp("shop_all.uso", SHOP);
    let v = json(&["run", &f, "--all", "--json"]);
    let rs = v["results"].as_array().unwrap();
    assert_eq!(rs.len(), 4 + 1);
    let with: usize = rs.iter().filter(|r| r.get("minimized").is_some()).count();
    assert_eq!(with, 4);
}
