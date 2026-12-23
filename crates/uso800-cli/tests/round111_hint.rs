//! Round 111: Alloy の癖の診断の文（r89-001・r92-001）と、`--inst-from` の複数回指定（r109-003）。
//! - B66: `add[a, b]`（Alloy の整数の足し算）が列の関数 `add` に解決されて E0340 になるとき、`plus[a, b]` を案内する。
//! - B67: 予約語を名前に使うと、E0205 のあと、その名前を使った式ごとに E0201 が連鎖していた。E0205 だけにする。
//! - `--inst-from` を複数回指定すると、JSON を 1 つにまとめる。同じ sig・同じフィールドが 2 つ以上のファイルにあれば E0360。

use std::process::Command;

fn run(args: &[&str]) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
        out.status.code().unwrap_or(-1),
    )
}

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r111-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

// ---- B66: add[a, b]

const ADD_INT: &str =
    "sig A { n: Int }\ninvariant F { all a: A | add[a.n, 1] > 0 }\nrun X { some A } for 3\n";

#[test]
fn integer_add_points_to_plus() {
    let f = tmp("addint.uso", ADD_INT);
    let (o, e, _) = run(&["run", &f, "--plain"]);
    let all = format!("{o}{e}");
    assert!(all.contains("E0340"), "{all}");
    assert!(all.contains("整数の足し算は `plus[a, b]`"), "{all}");
}

#[test]
fn integer_add_points_to_plus_in_english() {
    let f = tmp("addint_en.uso", ADD_INT);
    let (o, e, _) = run(&["run", &f, "--json"]);
    let all = format!("{o}{e}");
    assert!(
        all.contains("integer addition is written `plus[a, b]`"),
        "{all}"
    );
}

#[test]
fn literal_integer_add_points_to_plus() {
    let f = tmp(
        "addlit.uso",
        "sig A { n: Int }\ninvariant F { all a: A | a.n = add[1, 2] }\nrun X { some A } for 3\n",
    );
    let (o, e, _) = run(&["run", &f, "--plain"]);
    let all = format!("{o}{e}");
    assert!(all.contains("E0340"), "{all}");
    assert!(all.contains("`plus[a, b]`"), "{all}");
}

#[test]
fn sequence_add_misuse_has_no_plus_hint() {
    // 列の `add` で、1 番目の引数が整数でない集合のときは、案内を足さない
    let f = tmp(
        "addseq.uso",
        "sig B {}\nsig A { s: set B }\ninvariant F { all a: A | some add[a.s, a.s] }\nrun X { some A } for 3\n",
    );
    let (o, e, _) = run(&["run", &f, "--plain"]);
    let all = format!("{o}{e}");
    assert!(all.contains("E0340"), "{all}");
    assert!(!all.contains("plus[a, b]"), "{all}");
}

#[test]
fn plus_works() {
    let f = tmp(
        "plusok.uso",
        "sig A { n: Int }\ninvariant F { all a: A | plus[a.n, 1] > 0 }\nrun X { some A } for 3\n",
    );
    let (o, e, _) = run(&["run", &f, "--plain"]);
    assert!(!format!("{o}{e}").contains("E0340"));
}

// ---- B67: 予約語の名前の連鎖

#[test]
fn reserved_field_name_reports_only_e0205() {
    let f = tmp(
        "reserved.uso",
        "sig A { var seq: set A }\ninit { no A.seq }\ninvariant F { all a: A | no a.seq }\nrun X { some A } for 3\n",
    );
    let (o, e, _) = run(&["run", &f, "--plain"]);
    let all = format!("{o}{e}");
    assert!(all.contains("E0205"), "{all}");
    assert!(!all.contains("E0201"), "{all}");
    assert_eq!(all.matches("error[").count(), 1, "{all}");
}

#[test]
fn reserved_word_after_dot_without_a_declaration_is_still_e0201() {
    // 宣言で E0205 になっていない予約語は、これまでどおり E0201（ほかの診断は変えない）
    let f = tmp(
        "dotkw.uso",
        "sig A { f: set A }\ninvariant F { all a: A | no a.seq }\nrun X { some A } for 3\n",
    );
    let (o, e, _) = run(&["run", &f, "--plain"]);
    let all = format!("{o}{e}");
    assert!(all.contains("E0201"), "{all}");
    assert!(!all.contains("E0205"), "{all}");
}

// ---- r109-003: --inst-from の複数回指定

const SPEC: &str = "run X { some Order } for 3\nsig Order { status: one Status, owner: one User }\nsig User {}\nabstract sig Status {}\none sig Paid, Unpaid extends Status {}\ncheck A for 3\nassert A { all o: Order | o.owner in User }\n";

fn spec(tag: &str) -> String {
    tmp(&format!("multi_{tag}.uso"), SPEC)
}

const J_ORDERS: &str = r#"{"sigs":{"Order":["o1","o2"]}}"#;
const J_USERS: &str = r#"{"sigs":{"User":["u1"]}}"#;
const J_FIELDS: &str =
    r#"{"fields":{"owner":[["o1","u1"],["o2","u1"]],"status":[["o1","@Paid"],["o2","@Unpaid"]]}}"#;

fn eval_table(args: &[&str]) -> (String, String, i32) {
    run(args)
}

#[test]
fn two_files_merge() {
    let s = spec("two_files_merge");
    let a = tmp("m_orders.json", J_ORDERS);
    let b = tmp("m_users.json", J_USERS);
    let c = tmp("m_fields.json", J_FIELDS);
    let (o, e, code) = eval_table(&[
        "eval",
        &s,
        "--inst-from",
        &a,
        "--inst-from",
        &b,
        "--inst-from",
        &c,
        "--expr",
        "Order.owner",
        "--plain",
    ]);
    let all = format!("{o}{e}");
    assert_eq!(code, 0, "{all}");
    assert!(all.contains("u1"), "{all}");
    assert!(!all.contains("E0360"), "{all}");
}

#[test]
fn merge_is_the_same_in_any_order() {
    let s = spec("merge_is_the_same_in_any_order");
    let a = tmp("o_orders.json", J_ORDERS);
    let b = tmp("o_users.json", J_USERS);
    let c = tmp("o_fields.json", J_FIELDS);
    let x = run(&[
        "eval",
        &s,
        "--inst-from",
        &a,
        "--inst-from",
        &b,
        "--inst-from",
        &c,
        "--expr",
        "owner",
        "--json",
    ]);
    let y = run(&[
        "eval",
        &s,
        "--inst-from",
        &c,
        "--inst-from",
        &a,
        "--inst-from",
        &b,
        "--expr",
        "owner",
        "--json",
    ]);
    assert_eq!(x.2, 0, "{}{}", x.0, x.1);
    assert!(x.0.contains("u1") && x.0.contains("o2"), "{}", x.0);
    assert_eq!(x, y);
}

#[test]
fn multi_files_match_one_file_with_everything() {
    let s = spec("multi_files_match_one_file_with_everything");
    let a = tmp("s_orders.json", J_ORDERS);
    let b = tmp("s_users.json", J_USERS);
    let c = tmp("s_fields.json", J_FIELDS);
    let all_in_one = tmp(
        "s_all.json",
        r#"{"sigs":{"Order":["o1","o2"],"User":["u1"]},"fields":{"owner":[["o1","u1"],["o2","u1"]],"status":[["o1","@Paid"],["o2","@Unpaid"]]}}"#,
    );
    let x = run(&[
        "eval",
        &s,
        "--inst-from",
        &a,
        "--inst-from",
        &b,
        "--inst-from",
        &c,
        "--expr",
        "status",
        "--json",
    ]);
    let y = run(&[
        "eval",
        &s,
        "--inst-from",
        &all_in_one,
        "--expr",
        "status",
        "--json",
    ]);
    assert_eq!(x, y);
}

#[test]
fn same_sig_in_two_files_is_e0360_naming_both_files() {
    let s = spec("same_sig_in_two_files_is_e0360_naming_both_files");
    let a = tmp("d_a.json", r#"{"sigs":{"Order":["o1"]}}"#);
    let b = tmp("d_b.json", r#"{"sigs":{"Order":["o2"]}}"#);
    let (o, e, code) = run(&["check", &s, "--inst-from", &a, "--inst-from", &b, "--plain"]);
    let all = format!("{o}{e}");
    assert_eq!(code, 64, "{all}");
    assert!(all.contains("E0360"), "{all}");
    assert!(all.contains("sig「Order」"), "{all}");
    assert!(
        all.contains("d_a.json") && all.contains("d_b.json"),
        "{all}"
    );
}

#[test]
fn same_field_in_two_files_is_e0360() {
    let s = spec("same_field_in_two_files_is_e0360");
    let a = tmp("f_a.json", r#"{"fields":{"owner":[["o1","u1"]]}}"#);
    let b = tmp("f_b.json", r#"{"fields":{"owner":[["o2","u1"]]}}"#);
    let (o, e, code) = run(&["check", &s, "--inst-from", &a, "--inst-from", &b, "--plain"]);
    let all = format!("{o}{e}");
    assert_eq!(code, 64, "{all}");
    assert!(all.contains("E0360"), "{all}");
    assert!(all.contains("フィールド「owner」"), "{all}");
    assert!(
        all.contains("f_a.json") && all.contains("f_b.json"),
        "{all}"
    );
}

#[test]
fn identical_overlap_is_still_an_error() {
    let s = spec("identical_overlap_is_still_an_error");
    let a = tmp("i_a.json", J_ORDERS);
    let b = tmp("i_b.json", J_ORDERS);
    let (o, e, code) = run(&["check", &s, "--inst-from", &a, "--inst-from", &b, "--plain"]);
    assert_eq!(code, 64, "{o}{e}");
    assert!(format!("{o}{e}").contains("E0360"));
}

#[test]
fn unknown_key_in_one_of_several_files_names_that_file() {
    let s = spec("unknown_key_in_one_of_several_files_names_that_file");
    let a = tmp("k_a.json", J_ORDERS);
    let b = tmp("k_b.json", r#"{"sig":{"User":["u1"]}}"#);
    let (o, e, code) = run(&["check", &s, "--inst-from", &a, "--inst-from", &b, "--plain"]);
    let all = format!("{o}{e}");
    assert_eq!(code, 64, "{all}");
    assert!(all.contains("E0360") && all.contains("k_b.json"), "{all}");
}

#[test]
fn single_file_behaviour_is_unchanged() {
    let s = spec("single_file_behaviour_is_unchanged");
    let a = tmp("one.json", r#"{"sigs":{"Order":["o1"],"User":["u1"]}}"#);
    let (o, e, code) = run(&["eval", &s, "--inst-from", &a, "--expr", "Order", "--plain"]);
    assert_eq!(code, 0, "{o}{e}");
}

#[test]
fn inline_equals_form_can_repeat() {
    let s = spec("inline_equals_form_can_repeat");
    let a = tmp("e_a.json", J_ORDERS);
    let b = tmp("e_b.json", J_USERS);
    let (o, e, code) = run(&[
        "eval",
        &s,
        &format!("--inst-from={a}"),
        &format!("--inst-from={b}"),
        "--expr",
        "Order + User",
        "--plain",
    ]);
    assert_eq!(code, 0, "{o}{e}");
}
