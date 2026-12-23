//! Round 99: ある事例の検査（（非公開の事例））で、`S.mode in 1 + 2`（「1 か 2」）と書いたとき、
//! E0301 が「整数に `+` は使えません。`plus[a, b]` と書きます」とだけ言った。言いたかったのは足し算ではなく「どれかの値」だった。
//! 診断の文だけを直した（判定は変えない）。

use std::process::Command;

fn run(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap()
    )
}

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r99-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn int_union_in_a_membership_says_how_to_write_either() {
    let f = tmp(
        "either.uso",
        "one sig S { var mode: one Int }\ninit { S.mode = 0 }\nassert A { always (S.mode in 1 + 2 implies S.mode >= 1) }\ncheck A for 3 steps, 3 bits\n",
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0301"), "{all}");
    assert!(all.contains("plus[a, b]"), "{all}");
    assert!(all.contains("x = 1 or x = 2"), "{all}");
}

#[test]
fn int_difference_keeps_the_old_message_only() {
    let f = tmp(
        "minus.uso",
        "one sig S { var mode: one Int }\ninit { S.mode = 0 }\nassert A { always (S.mode = 3 - 1) }\ncheck A for 3 steps, 3 bits\n",
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0301"), "{all}");
    assert!(all.contains("minus[a, b]"), "{all}");
    assert!(!all.contains("x = 1 or x = 2"), "{all}");
}

#[test]
fn plus_and_membership_with_or_still_work() {
    let f = tmp(
        "ok.uso",
        "one sig S { var mode: one Int }\ninit { S.mode = 0 }\nassert A { always (S.mode = 1 or S.mode = 2 implies S.mode >= plus[0, 1]) }\ncheck A for 3 steps, 3 bits\n",
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(!all.contains("E0301"), "{all}");
}
