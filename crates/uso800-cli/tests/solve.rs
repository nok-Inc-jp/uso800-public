//! `uso800 check` / `run` / `test` の結合テスト。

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
fn check_perm_playful_and_plain() {
    let perm = root("examples/perm.uso");
    let (out, s) = run(&["check", &perm]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(
        s.contains("0o0 嘘はっけん！ StaffCannotReadSecret は守られていません"),
        "{s}"
    );
    assert!(s.contains("スコープ: Perm 4・Role 4・User 4"), "{s}");
    assert!(s.contains("S0"), "{s}");
    // 対称性の除去で、どの原子が反例になるかは変わりうる（S0 とは限らない）
    assert!(
        s.contains("s = S") && s.contains("、d = D") && s.contains("のとき"),
        "{s}"
    );
    assert!(s.contains("perm.uso:45"), "{s}");
    let (out, s) = run(&["check", &perm, "--plain"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(s.contains("違反: StaffCannotReadSecret"), "{s}");
    assert!(!s.contains("嘘はっけん"), "{s}");
}

#[test]
fn check_ok_prints_the_searched_bounds() {
    let spec = root("crates/uso800-core/tests/specs/field_one.uso");
    let (out, s) = run(&["check", &spec, "--cmd", "0"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("-u0 嘘は見つかりませんでした（"), "{s}");
    assert!(s.contains("のスコープで）"), "{s}");
    assert!(s.contains("B 3"), "{s}");
    let (_, s) = run(&["check", &spec, "--cmd", "0", "--plain"]);
    assert!(s.contains("反例なし（スコープ: B 3, A 3）"), "{s}");
}

#[test]
fn check_json_single_and_multiple() {
    let perm = root("examples/perm.uso");
    let (out, s) = run(&["check", &perm, "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert!(v.is_object());
    assert_eq!(v["status"], "violation");
    assert_eq!(v["command"]["kind"], "check");
    // 複数のコマンドは配列
    let spec = root("crates/uso800-core/tests/specs/field_one.uso");
    let (out, s) = run(&["check", &spec, "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0]["status"], "ok");
    assert_eq!(arr[1]["status"], "violation");
}

#[test]
fn run_perm() {
    let perm = root("examples/perm.uso");
    let (out, s) = run(&["run", &perm]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("ほんとの例も見つけました"), "{s}");
    let (_, s) = run(&["run", &perm, "--plain"]);
    assert!(s.contains("例あり"), "{s}");
    let (_, s) = run(&["run", &perm, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "sat");
    assert_eq!(v["command"]["kind"], "run");
    // run の「例なし」は終了コード 1
    let spec = root("crates/uso800-core/tests/specs/sig_mults.uso");
    let (out, s) = run(&["run", &spec, "--cmd", "7", "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("例なし（スコープ: "), "{s}");
}

#[test]
fn cmd_selects_one_command_of_either_kind() {
    let perm = root("examples/perm.uso");
    // check サブコマンドでも run のコマンドを番号で選べる
    let (out, s) = run(&["check", &perm, "--cmd", "1", "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("例あり"), "{s}");
    let (out, s) = run(&["run", &perm, "--cmd", "StaffCannotReadSecret", "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("違反:"), "{s}");
    let (out, _) = run(&["check", &perm, "--cmd", "99"]);
    assert_eq!(out.status.code(), Some(64));
    let (out, _) = run(&["check", &perm, "--cmd", "nosuch"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn test_subcommand() {
    let perm = root("examples/perm.uso");
    let (out, s) = run(&["test", &perm]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("合格  adminReadsEverything"), "{s}");
    assert!(s.contains("合格  cycleImpossible"), "{s}");
    let (_, s) = run(&["test", &perm, "--plain"]);
    assert!(s.contains("PASS  adminReadsEverything"), "{s}");
    let (_, s) = run(&["test", &perm, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["schema_version"], "0.1");
    let tests = v["tests"].as_array().unwrap();
    assert_eq!(tests.len(), 2);
    assert_eq!(tests[0]["name"], "adminReadsEverything");
    assert_eq!(tests[0]["expect"], "theorem");
    assert_eq!(tests[0]["outcome"], "pass");
    assert_eq!(tests[0]["status"], "ok");
    assert_eq!(tests[1]["status"], "unsat");
    assert_eq!(tests[0]["bounds"]["complete"], false);
}

#[test]
fn failing_test_exits_one_and_example_is_run() {
    let f = fixture("failing_tests.uso");
    let (out, s) = run(&["test", &f, "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("PASS  someA"), "{s}");
    assert!(s.contains("FAIL  wrong"), "{s}");
    assert!(s.contains("PASS  single"), "{s}");
    let (_, s) = run(&["test", &f, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    let t = v["tests"].as_array().unwrap();
    assert_eq!(t.len(), 3);
    assert_eq!(t[1]["outcome"], "fail");
    assert_eq!(t[2]["expect"], "example");
    assert_eq!(t[2]["outcome"], "pass");
    assert_eq!(t[2]["status"], "sat");
}

#[test]
fn examples_are_run_and_reported_with_their_core() {
    let f = fixture("example_tests.uso");
    let (out, s) = run(&["test", &f, "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("PASS  fits  is example"), "{s}");
    assert!(s.contains("FAIL  two  is example"), "{s}");
    assert!(s.contains("FAIL  body  is example"), "{s}");
    assert!(s.contains("invariant AtMostOne"), "{s}");
    assert!(!s.contains("SKIP"), "{s}");
    assert!(
        s.contains("3 件中 1 件合格, 2 件不合格, 0 件スキップ"),
        "{s}"
    );
    let (_, s) = run(&["test", &f, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    let t = v["tests"].as_array().unwrap();
    let outcomes: Vec<&str> = t.iter().map(|e| e["outcome"].as_str().unwrap()).collect();
    assert_eq!(outcomes, ["pass", "fail", "fail"]);
    assert!(t.iter().all(|e| e["expect"] == "example"));
    assert_eq!(t[0]["status"], "sat");
    assert_eq!(t[1]["status"], "unsat");
    let must = t[1]["core"]["must"].as_array().unwrap();
    assert_eq!(must[0]["decl"], "invariant AtMostOne");
    // どこまで調べたかが出る
    assert_eq!(t[0]["bounds"]["complete"], false);
    // 合格だけなら終了コード 0
    let ok = "sig A {}\nexample e is { some A } for { A = `A0 }\n";
    let path = std::env::temp_dir().join("uso800_example_ok.uso");
    std::fs::write(&path, ok).unwrap();
    let (out, s) = run(&["test", path.to_str().unwrap(), "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
}

#[test]
fn unsupported_exits_two() {
    let (out, s) = run(&["test", &fixture("unsupported_test.uso"), "--plain"]);
    assert_eq!(out.status.code(), Some(2), "{s}");
    assert!(s.contains("SKIP"), "{s}");
    let order = fixture("unsupported_check.uso");
    let (out, s) = run(&["check", &order]);
    assert_eq!(out.status.code(), Some(2), "{s}");
    assert!(s.contains("E0390"), "{s}");
    assert!(s.contains("まだ対応していません"), "{s}");
    let (_, s) = run(&["check", &order, "--plain"]);
    assert!(s.contains("未対応"), "{s}");
    let (out, s) = run(&["run", &order, "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "unsupported");
    // 先頭には lint の警告（E0320 など）が来ることがあるので、どこかに E0390 があればよい
    let has_e0390 = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "E0390" && d["severity"] == "error");
    assert!(has_e0390, "{s}");
    let (_, s) = run(&["check", &order, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 3);
}

#[test]
fn spec_errors_and_usage_errors() {
    let bad = format!(
        "{}/../uso800-syntax/tests/errors/two_errors.uso",
        env!("CARGO_MANIFEST_DIR")
    );
    for sub in ["check", "run", "test"] {
        let (out, s) = run(&[sub, &bad]);
        assert_eq!(out.status.code(), Some(2), "{sub}: {s}");
        assert!(s.contains("仕様が読めません"), "{s}");
    }
    for args in [
        vec!["check"],
        vec!["check", "/nonexistent.uso"],
        vec!["check", "a.uso", "b.uso"],
        vec!["check", "--bogus", "a.uso"],
        vec!["test", "--cmd", "0", "a.uso"],
        vec!["check", "a.uso", "--solver", "cadical"],
    ] {
        let out = bin().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
    }
}

// ---- 時相（examples/order.uso） ----

#[test]
fn check_order_exit_codes_and_texts() {
    let order = root("examples/order.uso");
    // 守られている性質
    let (out, s) = run(&["check", &order, "--cmd", "ShippedIsFinal"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("-u0 嘘は見つかりませんでした（"), "{s}");
    assert!(s.contains("10 steps"), "{s}");
    let (_, s) = run(&["check", &order, "--cmd", "ShippedIsFinal", "--plain"]);
    assert!(s.contains("反例なし（スコープ:"), "{s}");
    assert!(s.contains("Order 3"), "{s}");
    assert!(s.contains("10 steps"), "{s}");
    // 破れる性質
    let (out, s) = run(&["check", &order, "--cmd", "EveryOrderShips"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(
        s.contains("0o0 嘘はっけん！ EveryOrderShips は守られていません"),
        "{s}"
    );
    assert!(s.contains("6 steps"), "{s}");
    assert!(s.contains("state 0"), "{s}");
    assert!(s.contains("← ここから state"), "{s}");
    assert!(s.contains("order.uso:46"), "{s}");
    let (out, s) = run(&["check", &order, "--cmd", "EveryOrderShips", "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("違反: EveryOrderShips"), "{s}");
    assert!(!s.contains("嘘はっけん"), "{s}");
    assert!(!s.contains("←"), "{s}");
    // デッドロック
    let (out, s) = run(&["check", &order, "--cmd", "deadlock"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(
        s.contains("0o0 行き止まりはっけん！ 何もできない状態があります"),
        "{s}"
    );
    assert!(s.contains("8 steps"), "{s}");
    assert!(s.contains("pay[o="), "{s}");
    assert!(s.contains("ship[o="), "{s}");
    let (out, s) = run(&["check", &order, "--cmd", "deadlock", "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("デッドロック: state 2 で行き止まり"), "{s}");
    // ファイル全体: 最大の終了コード
    let (out, _) = run(&["check", &order]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn run_order_example() {
    let order = root("examples/order.uso");
    let (out, s) = run(&["run", &order]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("ほんとの例も見つけました"), "{s}");
    assert!(s.contains("5 steps"), "{s}");
    assert!(s.contains("pay[o="), "{s}");
    assert!(s.contains("Unpaid → Paid"), "{s}");
    let (_, s) = run(&["run", &order, "--plain"]);
    assert!(s.contains("例あり"), "{s}");
}

#[test]
fn order_trace_json() {
    let order = root("examples/order.uso");
    let (out, s) = run(&["check", &order, "--cmd", "EveryOrderShips", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "violation");
    assert_eq!(v["bounds"]["steps"], 6);
    assert_eq!(v["bounds"]["complete"], false);
    let t = &v["result"]["trace"];
    assert!(t["loop_to"].is_u64());
    assert!(t["states"][0]["relations"].is_array());
    assert!(t["states"][0]["action"].is_null());
    assert!(v["result"]["violation"]["subterms"].is_array());
    let (out, s) = run(&["check", &order, "--cmd", "deadlock", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "deadlock");
    assert!(v["result"]["trace"]["loop_to"].is_null());
}

#[test]
fn warnings_go_to_json_diagnostics() {
    let spec = format!(
        "{}/../uso800-core/tests/temporal_specs/frame_full.uso",
        env!("CARGO_MANIFEST_DIR")
    );
    let (out, s) = run(&["run", &spec, "--cmd", "0", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["diagnostics"][0]["code"], "E0410");
    assert_eq!(v["diagnostics"][0]["severity"], "warning");
}

#[test]
fn integers_run_with_bits_and_overflow_warning() {
    let f = fixture("int_check.uso");
    let (out, s) = run(&["check", &f, "--json"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    let v = v.as_array().unwrap();
    assert_eq!(v[0]["status"], "violation");
    assert_eq!(v[0]["bounds"]["bits"], 4);
    assert_eq!(v[0]["diagnostics"][0]["code"], "E0330");
    let atoms = v[0]["result"]["instance"]["atoms"].as_array().unwrap();
    let int = atoms
        .iter()
        .find(|a| a["sig"] == "Int")
        .expect("整数の原子");
    assert_eq!(
        int["id"].as_str().unwrap().strip_prefix("Int$").unwrap(),
        int["label"].as_str().unwrap()
    );
    assert_eq!(v[1]["status"], "ok");
    let (_, s) = run(&["check", &f, "--plain"]);
    assert!(s.contains("4 bits"), "{s}");
    assert!(
        s.contains("桁あふれするインスタンスは数えていません"),
        "{s}"
    );
}

#[test]
fn strings_run_and_show_quoted_labels() {
    let f = fixture("strings.uso");
    let (out, s) = run(&["run", &f]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("String"), "{s}");
    assert!(s.contains("U0 -> \"bob\""), "{s}");
    let (out, s) = run(&["run", &f, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "sat");
    let atoms = v["result"]["instance"]["atoms"].as_array().unwrap();
    let a = atoms
        .iter()
        .find(|a| a["sig"] == "String")
        .expect("文字列の原子");
    assert_eq!(a["id"], "String$0");
    assert_eq!(a["label"], "\"bob\"");
    assert_eq!(v["stats"]["symmetry_breaking"], true);
}

#[test]
fn check_inductive_playful_and_plain() {
    let f = root("crates/uso800-core/tests/inductive/mutex.uso");
    // step の CTI
    let (out, s) = run(&["check", &f, "--cmd", "1"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("# check inductive Mutex"), "{s}");
    assert!(s.contains("帰納的ではありません（CTI はっけん）"), "{s}");
    assert!(s.contains("嘘（反例）とは限らず"), "{s}");
    assert!(s.contains("スコープ: PState 2・Proc 3・Lock 1"), "{s}");
    assert!(!s.contains("行き止まり"), "{s}");
    let (_, s) = run(&["check", &f, "--cmd", "1", "--plain"]);
    assert!(s.contains("帰納的でない: step"), "{s}");
    assert!(!s.contains("CTI はっけん"), "{s}");
    // base の CTI
    let (_, s) = run(&["check", &f, "--cmd", "3", "--plain"]);
    assert!(s.contains("帰納的でない: base"), "{s}");
    // 範囲内で帰納的（範囲を必ず書く）
    let (out, s) = run(&["check", &f, "--cmd", "2"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(
        s.contains("帰納的です！（PState 2・Proc 3・Lock 1 のスコープで）"),
        "{s}"
    );
    let (_, s) = run(&["check", &f, "--cmd", "2", "--plain"]);
    assert!(
        s.contains("帰納的（スコープ: PState 2, Proc 3, Lock 1）"),
        "{s}"
    );
    // JSON
    let (_, s) = run(&["check", &f, "--cmd", "1", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "violation");
    assert_eq!(v["result"]["inductive"]["phase"], "step");
}

#[test]
fn help_prints_usage_to_stdout_and_exits_zero() {
    for flag in ["--help", "-h", "help"] {
        let out = bin().arg(flag).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{flag}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.starts_with("使い方:"), "{flag}: {stdout}");
        // check・run の主なオプションが載っている
        for opt in [
            "--fork",
            "--minimize",
            "--timeout",
            "--certify",
            "--unbounded",
        ] {
            assert!(stdout.contains(opt), "{flag}: {opt} がない");
        }
    }
    // サブコマンドの --help も同じ
    for sub in [
        "check", "lean", "trace", "testgen", "simulate", "eval", "dot",
    ] {
        let out = bin().args([sub, "--help"]).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{sub} --help");
        assert!(
            String::from_utf8(out.stdout)
                .unwrap()
                .starts_with("使い方:"),
            "{sub}"
        );
    }
    // 引数なしは、これまでどおり使い方の誤り（64）
    let out = bin().output().unwrap();
    assert_eq!(out.status.code(), Some(64));
}
