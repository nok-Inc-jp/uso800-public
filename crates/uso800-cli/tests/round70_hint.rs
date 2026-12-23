//! Round 70: ある事例の検査（（非公開の事例））で、`uso800 trace` のログに `one sig` の名前を `@` つきで書いた
//! （`--inst-from` の JSON の癖）とき、E0703 が「sigs に書かれていません」とだけ言った。足りないのは `@` を外すことだった。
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
    let dir = std::env::temp_dir().join(format!("uso800-r70-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SPEC: &str = "sig Date {}\none sig NoDate extends Date {}\nsig Row { var d: lone Date }\ninvariant Ok { all r: Row | r.d != none }\n";

#[test]
fn at_prefixed_one_sig_in_a_log_says_to_drop_the_at() {
    let f = tmp("spec.uso", SPEC);
    let j = tmp(
        "at.json",
        r#"{"sigs":{"Row":["r1"]},"states":[{"d":[["r1","@NoDate"]]}]}"#,
    );
    let all = run(&["trace", &f, &j, "--plain"]);
    assert!(all.contains("E0703"), "{all}");
    assert!(all.contains("`@` を付けずに「NoDate」と書きます"), "{all}");
}

#[test]
fn bare_one_sig_name_works_in_a_log() {
    let f = tmp("spec_ok.uso", SPEC);
    let j = tmp(
        "bare.json",
        r#"{"sigs":{"Row":["r1"]},"states":[{"d":[["r1","NoDate"]]}]}"#,
    );
    let all = run(&["trace", &f, &j, "--plain"]);
    assert!(!all.contains("E0703"), "{all}");
}

#[test]
fn unknown_at_name_gets_no_hint() {
    let f = tmp("spec_unknown.uso", SPEC);
    let j = tmp(
        "unknown.json",
        r#"{"sigs":{"Row":["r1"]},"states":[{"d":[["r1","@Nothing"]]}]}"#,
    );
    let all = run(&["trace", &f, &j, "--plain"]);
    assert!(all.contains("E0703"), "{all}");
    assert!(!all.contains("付けずに"), "{all}");
}
