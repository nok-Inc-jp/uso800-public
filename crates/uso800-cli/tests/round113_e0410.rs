//! Round 113（r109-005）: 警告 E0410 を出さない最小の形 2 つと、本物の抜けは警告し続けることの回帰テスト。
//! 形 1: `all s: T | s.f' = e`（T は `f` を宣言した sig そのもの）。
//! 形 2: `all m: T - X | m.f' = m.f`（X は操作の引数の和で、X の各原子に `x.f' = …` が本体の連言にある）。
//! `all m: T | m != x implies m.f' = m.f` は対象外（r113-001。警告のまま）。意味（判定）は変えない。

use std::process::Command;

const HEAD: &str = "enum St { A, B }\n\
sig T { var f: one St, var g: one St, nxt: set T }\n\
sig U in T {}\n\
sig C extends T {}\n\
sig W { var h: one St }\n\
var sig V extends W {}\n\
sig P { var pf: one St }\n\
sig Q extends P {}\n";

/// `parse` の標準エラーに E0410 が何件出るか（と全文）。
fn e0410(name: &str, actions: &str) -> (usize, String) {
    let dir = std::env::temp_dir().join(format!("uso800_r113_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.uso"));
    std::fs::write(&path, format!("{HEAD}{actions}\n")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["parse", path.to_str().unwrap(), "--plain"])
        .output()
        .unwrap();
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!all.contains("error["), "{name}: {all}");
    (all.matches("warning[E0410]").count(), all)
}

fn warns(name: &str, actions: &str, field: &str) {
    let (n, all) = e0410(name, actions);
    assert!(n >= 1, "{name}: 警告が出るはず\n{all}");
    assert!(
        all.contains(&format!("「{field}」の残りの部分")),
        "{name}: 「{field}」の警告のはず\n{all}"
    );
}

fn quiet(name: &str, actions: &str) {
    let (n, all) = e0410(name, actions);
    assert_eq!(n, 0, "{name}: 警告は出ないはず\n{all}");
}

// ---- 本物の抜けは警告し続ける（現状を固定） ----

#[test]
fn still_warns_domain_is_subset_sig() {
    warns("w1", "action a { all s: U | s.f' = B }", "f");
}

#[test]
fn still_warns_domain_is_var_sig() {
    warns("w2", "action a { all s: V | s.h' = B }", "h");
}

#[test]
fn still_warns_diff_without_row_written() {
    warns("w3", "action a[x: T] { all m: T - x | m.f' = m.f }", "f");
}

#[test]
fn still_warns_two_conjuncts_in_body() {
    warns("w4", "action a { all s: T | s.f' = B and s.g' = s.g }", "f");
}

#[test]
fn still_warns_body_is_implies() {
    warns(
        "w5",
        "action a[n: T] { all s: T | s != n implies s.f' = B }",
        "f",
    );
}

#[test]
fn still_warns_domain_is_child_sig() {
    warns("w6", "action a { all s: C | s.f' = B }", "f");
}

#[test]
fn still_warns_x_is_not_an_atom_name() {
    warns(
        "w7",
        "action a[n: T] { n.f' = B and all m: T - n.nxt | m.f' = m.f }",
        "f",
    );
}

#[test]
fn still_warns_frame_on_other_field() {
    warns(
        "w8",
        "action a[n: T] { n.g' = B and all m: T - n | m.g' = m.f }",
        "g",
    );
}

#[test]
fn still_warns_frame_rhs_is_other_field() {
    warns(
        "w9",
        "action a[n: T] { n.f' = B and all m: T - n | m.f' = m.g }",
        "f",
    );
}

#[test]
fn still_warns_field_owned_by_parent_sig() {
    warns("w10", "action a { all s: Q | s.pf' = B }", "pf");
}

#[test]
fn still_warns_some_quantifier() {
    warns("w11", "action a { some s: T | s.f' = B }", "f");
}

#[test]
fn still_warns_quantifier_not_top_level() {
    warns(
        "w12",
        "action a[n: T] { n.g = A implies (all s: T | s.f' = B) }",
        "f",
    );
}

#[test]
fn still_warns_disj_two_vars() {
    warns("w13", "action a { all disj s, t: T | s.f' = B }", "f");
}

#[test]
fn still_warns_row_written_only_in_a_branch() {
    warns(
        "w14",
        "action a[n: T] { (n.g = A implies n.f' = B) and all m: T - n | m.f' = m.f }",
        "f",
    );
}

#[test]
fn still_warns_set_parameter() {
    warns(
        "w15",
        "action a[n: set T] { n.f' = B and all m: T - n | m.f' = m.f }",
        "f",
    );
}

#[test]
fn still_warns_implies_form_without_row_written() {
    warns(
        "w16",
        "action a[n: T] { all m: T | m != n implies m.f' = m.f }",
        "f",
    );
}

#[test]
fn still_warns_row_written_for_other_field() {
    warns(
        "w17",
        "action a[n: T] { n.g' = B and all m: T - n | m.f' = m.f }",
        "f",
    );
}

#[test]
fn still_warns_row_written_with_non_eq() {
    warns(
        "w18",
        "action a[n: T] { n.f' in St and all m: T - n | m.f' = m.f }",
        "f",
    );
}

#[test]
fn still_warns_row_of_other_parameter() {
    warns(
        "w19",
        "action a[n: T, k: T] { n.f' = B and all m: T - (n + k) | m.f' = m.f }",
        "f",
    );
}

// ---- 警告しない 2 つの形（Round 113 で足す） ----

#[test]
fn form1_whole_type_update_is_quiet() {
    quiet("n1", "action a { all s: T | s.f' = B }");
}

#[test]
fn form1_with_guard_and_other_field_row_is_quiet() {
    quiet(
        "n2",
        "action a[n: T] { n.g = A and (all s: T | s.f' = B) and n.g' = n.g }",
    );
}

#[test]
fn form2_diff_one_atom_is_quiet() {
    quiet(
        "n3",
        "action a[n: T] { n.f' = B and all m: T - n | m.f' = m.f }",
    );
}

#[test]
fn form2_diff_two_atoms_is_quiet() {
    quiet(
        "n4",
        "action a[n: T, k: T] { n.f' = B and k.f' = k.f and all m: T - (n + k) | m.f' = m.f }",
    );
}

#[test]
fn still_warns_implies_neq_form() {
    warns(
        "n5",
        "action a[n: T] { n.f' = B and all m: T | m != n implies m.f' = m.f }",
        "f",
    );
}

#[test]
fn still_warns_implies_two_neq_form() {
    warns(
        "n6",
        "action a[n: T, k: T] { n.f' = B and k.f' = A and all m: T | (m != n and m != k) implies m.f' = m.f }",
        "f",
    );
}

// ---- 意味は変わらない ----

fn check_exit(name: &str, src: &str) -> i32 {
    let dir = std::env::temp_dir().join(format!("uso800_r113_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.uso"));
    std::fs::write(&path, src).unwrap();
    Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["check", path.to_str().unwrap(), "--plain"])
        .output()
        .unwrap()
        .status
        .code()
        .unwrap()
}

#[test]
fn verdicts_are_unchanged_for_form1() {
    let base = "enum St { A, B }\nsig T { var f: one St, var g: one St }\n\
init { all s: T | s.f = A and s.g = A }\n\
action go { all s: T | s.f' = B }\n";
    // 全部が B になりうるので、「ずっと A」は破れる
    let bad = format!(
        "{base}assert Stay {{ always (all s: T | s.f = A) }}\ncheck Stay for 2 but 3 steps\n"
    );
    assert_eq!(check_exit("v1", &bad), 1);
    // g は触れていないので変わらない
    let ok = format!(
        "{base}assert Keep {{ always (all s: T | s.g = A) }}\ncheck Keep for 2 but 3 steps\n"
    );
    assert_eq!(check_exit("v2", &ok), 0);
}

#[test]
fn verdicts_are_unchanged_for_form2() {
    let base = "enum St { A, B }\nsig T { var f: one St }\n\
init { all s: T | s.f = A }\n\
action go[n: T] { n.f' = B and all m: T - n | m.f' = m.f }\n";
    let bad = format!(
        "{base}assert Stay {{ always (all s: T | s.f = A) }}\ncheck Stay for 2 but 3 steps\n"
    );
    assert_eq!(check_exit("v3", &bad), 1);
    // 1 回の遷移で変わるのは n だけ
    let ok = format!(
        "{base}assert One {{ always (all s: T | s.f = A implies (after (all t: T | t.f = B)) implies s = s) }}\ncheck One for 2 but 3 steps\n"
    );
    let code = check_exit("v4", &ok);
    assert_eq!(code, 0);
}
