//! `uso800 lean` の結合テスト（Lean は動かさない。Lean での検査は uso800-lean の差分テスト）。

use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn prints_lean_to_stdout() {
    let out = bin()
        .args(["lean", &example("perm.uso"), "--module", "Examples.Perm"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("import Uso800.Rel\n"));
    assert!(text.contains("structure PermInst (α : Type) where"));
    assert!(text.contains("example : cex_StaffCannotReadSecret.facts"));
}

#[test]
fn writes_module_file_under_out_dir() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-cmd-out");
    let _ = std::fs::remove_dir_all(&dir);
    let out = bin()
        .args([
            "lean",
            &example("perm.uso"),
            "--module",
            "A.B.Perm",
            "--out",
            dir.to_str().unwrap(),
            "--plain",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.starts_with("wrote "), "{said}");
    assert!(said.contains("theorems: 2"), "{said}");
    let file = dir.join("A/B/Perm.lean");
    assert!(file.exists());
    assert!(
        std::fs::read_to_string(file)
            .unwrap()
            .contains("structure PermInst")
    );
}

#[test]
fn no_results_skips_counterexamples() {
    let out = bin()
        .args(["lean", &example("perm.uso"), "--no-results"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("theorem StaffCannotReadSecret"));
    assert!(!text.contains("def cex_"));
}

#[test]
fn integer_specs_are_exported_with_bitvec() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-cmd-int");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("int.uso");
    std::fs::write(&f, "sig A {}\ncheck { #A <= 3 } for 3 but 3 bits\n").unwrap();
    let out = bin()
        .args(["lean", f.to_str().unwrap(), "--plain"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("structure IntInst (α : Type) (N : Nat) where"));
    assert!(text.contains("(N : Nat) (hN : 1 ≤ N)"));
}

#[test]
fn string_specs_are_exported_with_literal_atoms() {
    // Round 14: 文字列は書き出せる（リテラルごとの原子 `lit_k` と `String` の集合 `strs`）
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-cmd-str");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("str.uso");
    std::fs::write(
        &f,
        "sig A { s: one String }\nrun { some a: A | a.s = \"x\" } for 3\n",
    )
    .unwrap();
    let out = bin()
        .args(["lean", f.to_str().unwrap(), "--plain"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("strs : α → Bool"), "{text}");
    assert!(text.contains("lit_0 : α"), "{text}");
    assert!(!text.contains("E0602"));
}

#[test]
fn usage_errors() {
    let out = bin().args(["lean"]).output().unwrap();
    assert_eq!(out.status.code(), Some(64));
    let out = bin()
        .args(["lean", &example("perm.uso"), "--module", "9x"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(64));
    let out = bin()
        .args(["lean", &example("perm.uso"), "--bogus"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(64));
}
