//! `--solver` と `--certify` のオプションの扱い（feature の有無で変わる）。

use std::process::{Command, Output};

fn run(args: &[&str]) -> (Output, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    let o = String::from_utf8(out.stdout.clone()).unwrap();
    let e = String::from_utf8(out.stderr.clone()).unwrap();
    (out, o, e)
}

fn perm() -> String {
    format!("{}/../../examples/perm.uso", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn unknown_solver_is_a_usage_error() {
    let (out, _, e) = run(&["check", &perm(), "--solver", "z3"]);
    assert_eq!(out.status.code(), Some(64));
    assert!(e.contains("ソルバー「z3」はまだ使えません"), "{e}");
    assert!(e.contains("batsat と cadical"), "{e}");
}

#[test]
fn batsat_is_always_available() {
    let (out, o, _) = run(&["check", &perm(), "--solver", "batsat", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(o.contains("\"solver\": \"batsat\""), "{o}");
    // test も --solver を受ける
    let (out, _, _) = run(&["test", &perm(), "--solver", "batsat"]);
    assert!(out.status.code().is_some_and(|c| c < 2));
}

#[test]
fn certify_options_are_checked() {
    // --certify-dir は --certify と一緒に使う
    let (out, _, e) = run(&["check", &perm(), "--certify-dir", "x"]);
    assert_eq!(out.status.code(), Some(64));
    // test には --certify がない
    let (out, _, e2) = run(&["test", &perm(), "--certify"]);
    assert_eq!(out.status.code(), Some(64));
    assert!(
        e.contains("--certify") && e2.contains("--certify"),
        "{e} / {e2}"
    );
    let (out, _, e) = run(&["check", &perm(), "--certify=yes"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
}

#[cfg(not(feature = "cadical"))]
#[test]
fn cadical_needs_the_feature() {
    let (out, _, e) = run(&["check", &perm(), "--solver", "cadical"]);
    assert_eq!(out.status.code(), Some(64));
    assert!(e.contains("このビルドに入っていません"), "{e}");
    assert!(e.contains("--features cadical"), "{e}");
    assert!(e.contains("batsat を使えます"), "{e}");
    let (out, _, e) = run(&["check", &perm(), "--certify"]);
    assert_eq!(out.status.code(), Some(64));
    assert!(e.contains("--features cadical"), "{e}");
}

#[cfg(feature = "cadical")]
#[test]
fn cadical_solves_and_reports_its_name() {
    let (out, o, _) = run(&["check", &perm(), "--solver", "cadical", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(o.contains("\"solver\": \"cadical\""), "{o}");
    // run・test でも使える
    let (out, o, _) = run(&["run", &perm(), "--solver=cadical", "--json"]);
    assert!(out.status.code().is_some_and(|c| c <= 1), "{o}");
    let (out, _, _) = run(&["test", &perm(), "--solver", "cadical"]);
    assert!(out.status.code().is_some_and(|c| c < 2));
    // --next（互いに異なる解）も動く
    let (out, o, _) = run(&[
        "run",
        &perm(),
        "--solver",
        "cadical",
        "--next",
        "3",
        "--json",
    ]);
    assert!(out.status.code().is_some_and(|c| c <= 1), "{o}");
    assert!(o.contains("\"of_requested\": 3"), "{o}");
}
