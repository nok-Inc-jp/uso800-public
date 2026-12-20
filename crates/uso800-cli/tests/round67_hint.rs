//! Round 67: ある事例の検査（（非公開の事例））で、`--inst-from` の JSON に渡す事実を作るとき、
//! 同じ名前のフィールドが 2 つの `one sig` にあると、E0312「複数のsigにあり、決められません」とだけ言われた。
//! `inst`（`--inst-from` の JSON から作る `inst` も）には、持ち主の sig で区別して書く形がないので、
//! 仕様の側でフィールドの名前を分けるしかない。診断の文だけを直した（判定は変えない）。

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
    let dir = std::env::temp_dir().join(format!("uso800-r67-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SAME_NAME: &str = "sig B {}\none sig A { x: set B }\none sig C { x: set B }\nassert T { A.x in B }\ncheck T for 3 B\n";
const JSON_SAME: &str = r#"{"sigs":{"B":["b1"]},"fields":{"x":[["@A","b1"]]}}"#;

#[test]
fn inst_from_with_an_overloaded_field_says_how_to_fix_it() {
    let f = tmp("dup.uso", SAME_NAME);
    let j = tmp("dup.json", JSON_SAME);
    let all = run(&["check", &f, "--inst-from", &j, "--plain"]);
    assert!(all.contains("E0312"), "{all}");
    // どの sig に同じ名前があるか・`inst` では区別できないこと・直し方（名前を分ける）
    assert!(all.contains("（A、C）"), "{all}");
    assert!(all.contains("区別して書く形がない"), "{all}");
    assert!(all.contains("フィールドの名前を分けて"), "{all}");
}

#[test]
fn renaming_the_fields_makes_the_same_facts_work() {
    // 案内どおりに名前を分ければ、同じ事実が渡せる
    let f = tmp(
        "dup_ok.uso",
        "sig B {}\none sig A { a_x: set B }\none sig C { c_x: set B }\nassert T { A.a_x in B }\ncheck T for 3 B\n",
    );
    let j = tmp(
        "dup_ok.json",
        r#"{"sigs":{"B":["b1"]},"fields":{"a_x":[["@A","b1"]]}}"#,
    );
    let all = run(&[
        "check",
        &f,
        "--inst-from",
        &j,
        "--plain",
        "--no-vacuity",
        "--brief",
    ]);
    assert!(!all.contains("E0312"), "{all}");
    assert!(all.contains("check T: 反例なし"), "{all}");
}

#[test]
fn overloaded_fields_are_still_fine_without_an_inst() {
    // 仕様の中で `x.f`・`A.x` と書く分には、同名のフィールドは従来どおり使える（`inst` の話だけ）
    let f = tmp("dup_plain.uso", SAME_NAME);
    let all = run(&["check", &f, "--plain", "--no-vacuity", "--brief"]);
    assert!(!all.contains("E0312"), "{all}");
    assert!(all.contains("check T: 反例なし"), "{all}");
}

#[test]
fn an_expression_level_e0312_keeps_its_own_hint() {
    // 式の中の裸の名前の E0312 は、`x.f` の案内のまま（`inst` の文は出さない）
    let f = tmp(
        "dup_bare.uso",
        "sig B {}\none sig A { x: set B }\none sig C { x: set B }\nassert T { some x }\ncheck T for 3 B\n",
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0312"), "{all}");
    assert!(all.contains("`x.x` の形で書いてください"), "{all}");
    assert!(!all.contains("区別して書く形がない"), "{all}");
}
