//! Round 74: ある事例の検査（（非公開の事例））で、`--inst-from` の JSON の整数のフィールドに文字列（`"3"`・`"x"`）を書いたとき、
//! E0317 が「atom `x がどの sig に入るか決められません。sig への代入（`A = `x`）で書いてください」とだけ言った。
//! JSON には `inst` の代入を書く場所がなく、書いたのは「整数の欄に文字列」だった。診断の文だけを直した（判定は変えない）。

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
    let dir = std::env::temp_dir().join(format!("uso800-r74-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SPEC: &str = "sig Report { n: one Int }\nassert A { all r: Report | r.n >= 0 }\ncheck A for 3 Report, 4 bits\n";

#[test]
fn quoted_number_in_an_int_field_says_to_drop_the_quotes() {
    let f = tmp("spec_q.uso", SPEC);
    let j = tmp(
        "quoted.json",
        r#"{"sigs":{"Report":["p1"]},"fields":{"n":[["p1","3"]]}}"#,
    );
    let all = run(&["check", &f, "--inst-from", &j, "--plain"]);
    assert!(all.contains("E0360"), "{all}");
    assert!(all.contains("引用符なしの整数（`3`）"), "{all}");
    // 数でない名前の E0360 には、整数の案内を足さない
    let j2 = tmp(
        "badname.json",
        r#"{"sigs":{"Report":["p1"]},"fields":{"n":[["p1","a-b"]]}}"#,
    );
    let all2 = run(&["check", &f, "--inst-from", &j2, "--plain"]);
    assert!(all2.contains("E0360"), "{all2}");
    assert!(!all2.contains("引用符なしの整数"), "{all2}");
}

#[test]
fn string_in_an_int_field_of_inst_from_says_to_write_a_number() {
    let f = tmp("spec.uso", SPEC);
    let j = tmp(
        "str.json",
        r#"{"sigs":{"Report":["p1"]},"fields":{"n":[["p1","x"]]}}"#,
    );
    let all = run(&["check", &f, "--inst-from", &j, "--plain"]);
    assert!(all.contains("E0317"), "{all}");
    // どう書くか（整数は引用符なしの数）と、文字列は原子の名前に読まれること
    assert!(all.contains("`--inst-from` の JSON"), "{all}");
    assert!(all.contains("引用符なしの整数"), "{all}");
    assert!(all.contains("原子の名前"), "{all}");
}

#[test]
fn a_plain_number_works() {
    let f = tmp("spec_ok.uso", SPEC);
    let j = tmp(
        "num.json",
        r#"{"sigs":{"Report":["p1"]},"fields":{"n":[["p1",3]]}}"#,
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
    assert!(all.contains("反例なし"), "{all}");
}
