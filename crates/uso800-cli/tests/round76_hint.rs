//! Round 76: ある事例の検査（（非公開の事例））で、`--inst-from` の JSON の `fields` に、仕様にないフィールドの名前
//! （仕様は `classes`、JSON は `classCount`）を書いたとき、E0303 が「名前「classCount」が見つかりません」とだけ言い、
//! しかも `inst_from_json` から作った文を、仕様のファイルの行として（行番号つきで）出した。どの JSON のどの名前かが分からなかった。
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
    let dir = std::env::temp_dir().join(format!("uso800-r76-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SPEC: &str = "sig Proj { classes: one Int, packages: one Int }\nassert T { all p: Proj | p.classes = p.packages }\ncheck T for 2 Proj, 4 bits\n";

#[test]
fn unknown_field_name_in_inst_from_says_which_json_and_lists_the_spec_names() {
    let f = tmp("spec.uso", SPEC);
    let j = tmp(
        "wrong_field.json",
        r#"{"sigs":{"Proj":["p1"]},"fields":{"classCount":[["p1",1]],"packages":[["p1",1]]}}"#,
    );
    let all = run(&["check", &f, "--inst-from", &j, "--plain"]);
    assert!(all.contains("E0303"), "{all}");
    assert!(all.contains("classCount"), "{all}");
    // どの入力の名前か
    assert!(all.contains("`--inst-from` の JSON"), "{all}");
    // 仕様のフィールドの名前の一覧（綴りを合わせる手がかり）
    assert!(all.contains("classes"), "{all}");
    assert!(all.contains("packages"), "{all}");
}

#[test]
fn unknown_sig_name_in_inst_from_gets_the_same_hint() {
    let f = tmp("spec_sig.uso", SPEC);
    let j = tmp(
        "wrong_sig.json",
        r#"{"sigs":{"Project":["p1"]},"fields":{"classes":[["p1",1]],"packages":[["p1",1]]}}"#,
    );
    let all = run(&["check", &f, "--inst-from", &j, "--plain"]);
    assert!(all.contains("E0303"), "{all}");
    assert!(all.contains("`--inst-from` の JSON"), "{all}");
    assert!(all.contains("Proj"), "{all}");
}

#[test]
fn correct_names_still_work() {
    let f = tmp("spec_ok.uso", SPEC);
    let j = tmp(
        "ok.json",
        r#"{"sigs":{"Proj":["p1"]},"fields":{"classes":[["p1",1]],"packages":[["p1",1]]}}"#,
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
        "{}inst bad {{\n  Proj = `p1\n  classCount = `p1 -> 1\n}}\ncheck T for 2 Proj, 4 bits, inst bad\n",
        SPEC.replace("check T for 2 Proj, 4 bits\n", "")
    );
    let f = tmp("hand.uso", &src);
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0303"), "{all}");
    assert!(!all.contains("`--inst-from` の JSON"), "{all}");
}
