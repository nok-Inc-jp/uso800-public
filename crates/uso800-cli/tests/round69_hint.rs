//! Round 69: ある事例の検査（（非公開の事例））で、`--inst-from` の JSON に enum の値を `@` なしで書いたとき、
//! E0316 が「enum の値は宣言で決まっています。値の名前を使ってください」とだけ言った。書いたのは値の名前そのもので、足りないのは `@` だった。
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
    let dir = std::env::temp_dir().join(format!("uso800-r69-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SPEC: &str = "enum Kind { Call, Listen }\nsig M { kind: one Kind }\nassert T { all m: M | m.kind = Call }\ncheck T for 2 M\n";

#[test]
fn enum_value_without_at_in_inst_from_says_to_add_it() {
    let f = tmp("spec.uso", SPEC);
    let j = tmp(
        "bare.json",
        r#"{"sigs":{"M":["m1"]},"fields":{"kind":[["m1","Call"]]}}"#,
    );
    let all = run(&["check", &f, "--inst-from", &j, "--plain"]);
    assert!(all.contains("E0316"), "{all}");
    // どう書くか（`"@Call"`）
    assert!(all.contains("\"@Call\""), "{all}");
    assert!(all.contains("`--inst-from` の JSON"), "{all}");
}

#[test]
fn with_at_it_works() {
    let f = tmp("spec_ok.uso", SPEC);
    let j = tmp(
        "at.json",
        r#"{"sigs":{"M":["m1"]},"fields":{"kind":[["m1","@Call"]]}}"#,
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

#[test]
fn hand_written_inst_does_not_get_the_json_hint() {
    // `inst` を手で書いたときは、JSON の案内は出ない（元の文のまま）
    let src = format!(
        "{}inst bad {{\n  M = `m1\n  kind = `m1 -> `Call\n}}\ncheck T for 2 M, inst bad\n",
        SPEC.replace("check T for 2 M\n", "")
    );
    let f = tmp("hand.uso", &src);
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0316"), "{all}");
    assert!(all.contains("値の名前を使ってください"), "{all}");
    assert!(!all.contains("`--inst-from` の JSON"), "{all}");
}
