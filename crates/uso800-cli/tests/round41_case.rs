//! Round 41（ある事例の検査）で見つけた uso800 の小さな誤りの回帰テスト。
//! K1: Alloy の癖で `for 3 Int` と書いたとき、E0303 が見当違いの「もしかして」を勧めていた（`On` など）。
//! K2: `testgen` の reject の説明（--plain）が、整数の原子を `?` で出していた（`n={S→?}`）。

use std::process::Command;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r41-{}", std::process::id()));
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

#[test]
fn int_scope_error_teaches_bits_and_does_not_guess() {
    // `On` という名前が近くにあっても、勧めない
    let f = tmp(
        "int_scope.uso",
        "enum Mode { On, Off }\nsig A {}\nrun {} for 3 A, 3 Int\n",
    );
    let (code, s) = run(&["parse", &f, "--plain"]);
    assert_ne!(code, 0, "{s}");
    assert!(s.contains("E0303"), "{s}");
    assert!(s.contains("3 bits"), "{s}");
    assert!(!s.contains("もしかして"), "{s}");
}

#[test]
fn testgen_reject_lines_show_integer_atoms() {
    let f = tmp(
        "ctr.uso",
        "one sig S { var n: one Int }\ninit { S.n = 0 }\naction inc { S.n < 3  S.n' = plus[S.n, 1] }\naction big { S.n = 1  S.n' = 3 }\nassert Never { always S.n < 5 }\ncheck Never for 3 steps\n",
    );
    let (code, s) = run(&["testgen", &f, "--plain", "--count", "2", "--steps", "3"]);
    assert_eq!(code, 0, "{s}");
    let rejects: Vec<&str> = s.lines().filter(|l| l.contains("reject-")).collect();
    assert!(!rejects.is_empty(), "{s}");
    for l in &rejects {
        assert!(!l.contains("→?"), "整数が ? になっている: {l}");
        assert!(l.contains("n={S→"), "{l}");
    }
    assert!(
        rejects.iter().any(|l| l.contains("n={S→0}")),
        "初期状態の n=0 が出る: {s}"
    );
}
