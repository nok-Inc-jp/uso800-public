//! Round 100: ある事例の検査（（非公開の事例））で、「管理している名前の集合に、計算した整数 1 つを足す」を
//! `S.tracked + plus[#S.tracked, 1]` と書いたとき、E0301 が「整数は `Int` の集合として使えます」とだけ言った（そう書いたのに通らない）。
//! 言いたかったのは、整数 1 つを集合にするには `{ x: Int | x = その値 }` と書くことだった。診断の文だけを直した（判定は変えない）。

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
    let dir = std::env::temp_dir().join(format!("uso800-r100-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn adding_one_int_to_a_set_says_how_to_make_it_a_set() {
    let f = tmp(
        "add.uso",
        "one sig S { var names: set Int }\ninit { no S.names }\naction add { S.names' = S.names + plus[#S.names, 1] }\nassert A { always (#S.names < 4) }\ncheck A for 3 steps, 4 bits\n",
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0301"), "{all}");
    assert!(all.contains("{ x: Int | x = その値 }"), "{all}");
}

#[test]
fn the_comprehension_form_is_accepted() {
    let f = tmp(
        "ok.uso",
        "one sig S { var names: set Int }\ninit { no S.names }\naction add { S.names' = S.names + { x: Int | x = plus[#S.names, 1] } }\nassert A { always (#S.names < 4) }\ncheck A for 3 steps, 4 bits\n",
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(!all.contains("E0301"), "{all}");
}
