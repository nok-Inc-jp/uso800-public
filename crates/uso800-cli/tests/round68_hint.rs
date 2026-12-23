//! Round 68: ある事例の検査（（非公開の事例））で、`--inst-from` の JSON のフィールドの名前に、trace のログの書き方 `Owner.name` を
//! 書いたとき、E0360 が「名前「Ref.classEdge」は使えません」とだけ言った。どう書けばよいかが分からなかった。
//! `--inst-from` の JSON の fields は持ち主なしの名前で書く（`Owner.name` は trace のログだけ）。診断の文だけを直した（判定は変えない）。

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
    let dir = std::env::temp_dir().join(format!("uso800-r68-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SPEC: &str = "sig B {}\nsig A { x: set B }\nassert T { A.x in B }\ncheck T for 3 A, 3 B\n";

#[test]
fn inst_from_owner_dot_name_says_to_drop_the_owner() {
    let f = tmp("spec.uso", SPEC);
    let j = tmp(
        "owner.json",
        r#"{"sigs":{"A":["a1"],"B":["b1"]},"fields":{"A.x":[["a1","b1"]]}}"#,
    );
    let all = run(&["check", &f, "--inst-from", &j, "--plain"]);
    assert!(all.contains("E0360"), "{all}");
    // どの名前か・どう書くか（持ち主なしの `x`）・`Owner.name` は trace のログだけ・同名なら仕様の側で分ける
    assert!(all.contains("A.x"), "{all}");
    assert!(all.contains("持ち主なしの名前"), "{all}");
    assert!(all.contains("trace のログ"), "{all}");
    assert!(all.contains("名前を分けて"), "{all}");
}

#[test]
fn the_bare_name_works() {
    // 案内どおり、持ち主なしの名前で書けば、同じ事実が渡せる
    let f = tmp("spec_ok.uso", SPEC);
    let j = tmp(
        "bare.json",
        r#"{"sigs":{"A":["a1"],"B":["b1"]},"fields":{"x":[["a1","b1"]]}}"#,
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
fn other_invalid_names_keep_the_old_sentence() {
    // `.` のない誤り（記号を含む名前）は、これまでの文のまま
    let f = tmp("spec_bad.uso", SPEC);
    let j = tmp(
        "bad.json",
        r#"{"sigs":{"A":["a1"],"B":["b1"]},"fields":{"x-y":[["a1","b1"]]}}"#,
    );
    let all = run(&["check", &f, "--inst-from", &j, "--plain"]);
    assert!(
        all.contains("E0360") && all.contains("名前「x-y」は使えません"),
        "{all}"
    );
    assert!(!all.contains("持ち主なしの名前"), "{all}");
}
