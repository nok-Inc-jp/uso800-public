//! Round 66: deb の検査（（非公開の事例））で、状態機械の性質を書くとき、次の 2 つで手が止まった。診断の文だけを直した（判定は変えない）。
//!  - `p'`（述語に `'`）が、E0301「集合が必要な場所に真偽値があります」とだけ言い、`after p` と書くことが分からなかった
//!  - 引数のある操作を引数なしで書く（`quarantine implies …`）と、E0305「引数は 1 個ですが 0 個」とだけ言い、
//!    操作の発生が `quarantine[i]` で、どの引数でもよいときは `some i: Item | quarantine[i]` と包むことが分からなかった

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
    let dir = std::env::temp_dir().join(format!("uso800-r66-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const HEAD: &str = "enum Item { A, B }\none sig S { var x: lone Item }\npred p { some S.x }\naction put[i: Item] { S.x' = i }\n";

#[test]
fn prime_on_a_predicate_points_to_after() {
    let f = tmp(
        "prime_pred.uso",
        &format!("{HEAD}assert L {{ always (p implies p') }}\ncheck L for 3 steps\n"),
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0301"), "{all}");
    assert!(all.contains("`after P`"), "{all}");
    // 古い、取り違えやすい文は出さない
    assert!(!all.contains("集合（関係）が必要な場所に真偽値"), "{all}");
}

#[test]
fn action_without_arguments_points_to_the_occurrence_form() {
    let f = tmp(
        "occ_noarg.uso",
        &format!("{HEAD}assert L {{ always (put implies p) }}\ncheck L for 3 steps\n"),
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0305"), "{all}");
    assert!(all.contains("`put[引数]`"), "{all}");
    assert!(all.contains("some x: 型 | put[x]"), "{all}");
}

#[test]
fn the_suggested_forms_work() {
    // 案内どおりに書けば、型検査を通って検査できる
    let f = tmp(
        "hints_ok.uso",
        &format!(
            "{HEAD}assert L {{ always ((some i: Item | put[i]) implies after p) }}\ncheck L for 3 steps\n"
        ),
    );
    let all = run(&["check", &f, "--plain", "--no-vacuity", "--brief"]);
    assert!(!all.contains("E0301") && !all.contains("E0305"), "{all}");
    assert!(all.contains("check L:"), "{all}");
}

#[test]
fn a_predicate_with_wrong_argument_count_has_no_action_hint() {
    // 操作でない（述語）の E0305 には、操作の案内を付けない
    let f = tmp(
        "pred_args.uso",
        "enum Item { A, B }\npred q[i: Item] { some i }\nassert L { always q }\ncheck L for 2 steps\n",
    );
    let all = run(&["check", &f, "--plain"]);
    assert!(all.contains("E0305"), "{all}");
    assert!(!all.contains("操作の発生は"), "{all}");
}
