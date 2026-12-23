//! Round 48（ある事例・ある事例の検査で 2 回続けて出た不足の修正）の回帰テスト。
//! B32: `eval` が集合を 200 組で打ち切るのに、CLI に上限を変えるオプションがなく、打ち切ったことも目立たなかった。
//! B33: 整数の幅と関係の上限（E0901）の案内が食い違い、E0360 の「幅を上げてください」に従うと E0901 になった。
//! B34: 整数を量化する検査が遅かった（量化した変数が束縛する定数どうしの計算を、回路で作っていた）。答えは変わらない。

use std::process::Command;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r48-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

const BIG_SET: &str = "sig A {}\nrun Big { } for exactly 250 A\n";

// ---- B32: eval --max-tuples ----

#[test]
fn eval_truncates_at_200_and_says_how_to_raise() {
    let f = tmp("big.uso", BIG_SET);
    let (code, s) = run(&["eval", &f, "--expr", "A", "--plain"]);
    assert_eq!(code, 0, "{s}");
    assert!(s.contains("あと 50 個"), "省いた数が出る: {s}");
    assert!(s.contains("--max-tuples 250"), "上げ方を案内する: {s}");
    assert!(s.contains("250 組"), "全部の数が出る: {s}");
}

#[test]
fn eval_max_tuples_raises_the_limit() {
    let f = tmp("big2.uso", BIG_SET);
    let (code, s) = run(&["eval", &f, "--expr", "A", "--max-tuples", "250", "--plain"]);
    assert_eq!(code, 0, "{s}");
    assert!(!s.contains("あと"), "省かない: {s}");
    assert!(!s.contains("--max-tuples"), "案内も出ない: {s}");
    let (_, s2) = run(&["eval", &f, "--expr", "A", "--max-tuples=3", "--plain"]);
    assert!(
        s2.contains("あと 247 個"),
        "小さくもできる（--名前=値）: {s2}"
    );
}

#[test]
fn eval_json_reports_truncation() {
    let f = tmp("big3.uso", BIG_SET);
    let (_, s) = run(&["eval", &f, "--expr", "A", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["max_tuples"], 200);
    assert_eq!(v["value"]["truncated"], true);
    assert_eq!(v["value"]["count"], 250);
    assert_eq!(v["value"]["omitted"], 50);
    assert!(v["hint"].as_str().unwrap().contains("--max-tuples"), "{s}");
    let (_, s) = run(&["eval", &f, "--expr", "A", "--max-tuples", "1000", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["max_tuples"], 1000);
    assert_eq!(v["value"]["truncated"], false);
    assert!(v["hint"].is_null(), "省かなければ案内はない: {s}");
}

#[test]
fn eval_max_tuples_rejects_bad_values() {
    let f = tmp("big4.uso", BIG_SET);
    for bad in ["0", "-1", "abc", "100001"] {
        let (code, _) = run(&["eval", &f, "--expr", "A", "--max-tuples", bad, "--plain"]);
        assert_eq!(code, 64, "--max-tuples {bad} は使い方の誤り");
    }
    let (code, _) = run(&["eval", &f, "--expr", "A", "--max-tuples"]);
    assert_eq!(code, 64, "値がない");
}

#[test]
fn eval_table_says_when_a_function_value_was_cut() {
    let f = tmp(
        "tbl.uso",
        "sig A {}\nenum K { K1, K2 }\nfun all_a[k: K]: set A { A }\nrun Big { } for exactly 250 A\n",
    );
    let (code, s) = run(&["eval", &f, "--cmd", "Big", "--table", "all_a", "--plain"]);
    assert_eq!(code, 0, "{s}");
    assert!(s.contains("省いた行が 2 行"), "表でも黙って切らない: {s}");
    let (_, s) = run(&[
        "eval",
        &f,
        "--cmd",
        "Big",
        "--table",
        "all_a",
        "--max-tuples",
        "250",
        "--plain",
    ]);
    assert!(!s.contains("省いた行"), "{s}");
    let (_, s) = run(&["eval", &f, "--cmd", "Big", "--table", "all_a", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["table"]["truncated_rows"], 2);
    assert_eq!(v["table"]["max_tuples"], 200);
}

// ---- B33: 整数の幅と E0901 ----

#[test]
fn e0901_names_the_integer_width_and_a_width_that_fits() {
    // 整数 10 bits は原子を 1024 個占め、ほかの原子が 1 つでもあると 2 項の関係が 2^20 セルを超える
    let f = tmp(
        "w10.uso",
        "sig Q { a: one Int }\nrun { some q: Q | q.a > 3 } for 2 Q, 10 bits\n",
    );
    let (code, s) = run(&["run", &f, "--plain"]);
    assert_eq!(code, 3, "{s}");
    assert!(s.contains("E0901"), "{s}");
    assert!(
        s.contains("整数の幅（10 bits）"),
        "原因の整数の幅を名指しする: {s}"
    );
    assert!(s.contains("9 bits 以下"), "収まる幅を案内する: {s}");
    // 案内どおりの幅では解ける
    let g = tmp(
        "w9.uso",
        "sig Q { a: one Int }\nrun { some q: Q | q.a > 3 } for 2 Q, 9 bits\n",
    );
    let (code, s) = run(&["run", &g, "--plain"]);
    assert_eq!(code, 0, "{s}");
}

#[test]
fn e0901_without_integers_keeps_the_plain_message() {
    let f = tmp(
        "noint.uso",
        "sig A { r: A -> A -> A }\nrun { } for exactly 200 A\n",
    );
    let (code, s) = run(&["run", &f, "--plain"]);
    assert_eq!(code, 3, "{s}");
    assert!(s.contains("E0901"), "{s}");
    assert!(
        !s.contains("整数の幅"),
        "整数がなければ整数の幅には触れない: {s}"
    );
}

#[test]
fn e0360_hint_does_not_push_a_width_that_hits_e0901() {
    let f = tmp(
        "e0360.uso",
        "sig Task { size: one Int }\nassert Small { all t: Task | t.size < 20 }\ncheck Small for 3, 4 bits\n",
    );
    let j = tmp(
        "e0360.json",
        r#"{"sigs":{"Task":["t1"]},"fields":{"size":[["t1",9]]}}"#,
    );
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["check", &f, "--cmd", "0", "--inst-from", &j, "--plain"])
        .output()
        .unwrap();
    let s = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(s.contains("E0360"), "{s}");
    assert!(
        s.contains("E0901"),
        "幅の案内が関係の上限 E0901 に触れる: {s}"
    );
    assert!(s.contains("9 bits"), "収まる幅の目安がある: {s}");
}

// ---- B34: 整数の量化（答えを変えない） ----

#[test]
fn integer_quantification_answers_are_unchanged() {
    // 成り立つもの（交換則・結合則・定数の計算）
    let ok = tmp(
        "q_ok.uso",
        "sig Q { a: one Int }\nassert A { all x, y: Int | plus[x, y] = plus[y, x] }\ncheck A for 2 Q, 5 bits\n",
    );
    let (code, s) = run(&["check", &ok, "--plain", "--no-vacuity"]);
    assert_eq!(code, 0, "{s}");
    assert!(s.contains("反例なし"), "{s}");
    // 成り立たないもの（引き算は交換できない）
    let bad = tmp(
        "q_bad.uso",
        "sig Q { a: one Int }\nassert A { all x, y: Int | minus[x, y] = minus[y, x] }\ncheck A for 1 Q, 5 bits\n",
    );
    let (code, s) = run(&["check", &bad, "--plain", "--no-vacuity"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains("違反"), "{s}");
    // 定数どうしの計算の端（桁あふれ・0 での除算・剰余・MIN / -1）。4 bits は -8〜7
    let edge = tmp(
        "q_edge.uso",
        "sig Q { a: one Int }\n\
         assert Arith { all x: Int | (x = 3) implies (plus[x, 4] = 7 and minus[x, 5] = minus[0, 2] and mul[x, 2] = 6 and div[x, 2] = 1 and rem[x, 2] = 1) }\n\
         assert Neg { all x: Int | (x = minus[0, 7]) implies (div[x, 2] = minus[0, 3] and rem[x, 2] = minus[0, 1]) }\n\
         assert Cmp { all x, y: Int | (x < y) iff (y > x) }\n\
         assert Eq { all x: Int | some y: Int | x = y and y = plus[x, 0] }\n\
         assert Set { all x: Int | (x = Q.a) implies (Q.a = x) }\n\
         check Arith for 1 Q, 4 bits\ncheck Neg for 1 Q, 4 bits\ncheck Cmp for 1 Q, 4 bits\ncheck Eq for 1 Q, 4 bits\ncheck Set for 1 Q, 4 bits\n",
    );
    let (code, s) = run(&["check", &edge, "--plain", "--all", "--no-vacuity"]);
    assert_eq!(code, 0, "{s}");
    assert_eq!(s.matches("反例なし（スコープ").count(), 5, "{s}");
}

#[test]
fn integer_quantification_overflow_modes_are_unchanged() {
    // 4 bits（-8〜7）。x = 7 のとき plus[x, 1] は桁あふれする。既定（reject）では、桁あふれしたインスタンスは数えない
    let f = tmp(
        "q_ov.uso",
        "assert A { all x: Int | plus[x, 1] > x }\ncheck A for 4 bits\n",
    );
    let (code, s) = run(&[
        "check",
        &f,
        "--plain",
        "--no-vacuity",
        "--no-overflow-check",
    ]);
    assert_eq!(code, 0, "{s}");
    // 巻き戻す（wrap）と、x = 7 で plus[7, 1] = -8 になり、反例になる
    let g = tmp(
        "q_wrap.uso",
        "option overflow = wrap\nassert A { all x: Int | plus[x, 1] > x }\ncheck A for 4 bits\n",
    );
    let (code, s) = run(&["check", &g, "--plain", "--no-vacuity"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains("違反"), "{s}");
}
