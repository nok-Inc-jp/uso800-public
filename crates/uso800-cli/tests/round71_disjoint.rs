//! Round 71: ある事例の検査（（非公開の事例））で、仕様の中に `c & (Formula + ArrayFormula)`
//! （`c` は Cell、右は enum の値）と書いた。型が交わらないので、式は**いつも空**だったが、診断は何も出ず、
//! 「反例なし」が空振りの安心になった（Alloy は同じ式を「無関係」と注意する）。
//! `&`・`in`・`not in`・`=`・`!=` の両辺の型が（どれかの列で）交わらないとき、警告 E0320 を出す（判定は変えない）。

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
    let dir = std::env::temp_dir().join(format!("uso800-r71-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn spec(body: &str) -> String {
    format!(
        "enum Kind {{ A, B }}\nsig Cell {{ kind: one Kind }}\nsig Other {{}}\nsig Sub extends Cell {{}}\n\
         pred p[c: Cell, o: Other, s: Sub] {{ {body} }}\nrun p for 2\n"
    )
}

#[test]
fn intersection_of_disjoint_types_warns() {
    let f = tmp("inter.uso", &spec("some (c & (A + B))"));
    let all = run(&["check", &f, "--all", "--plain"]);
    assert!(all.contains("E0320"), "{all}");
}

#[test]
fn comparison_of_disjoint_types_warns() {
    for (n, body) in [
        ("in", "c in Kind"),
        ("notin", "c not in o"),
        ("eq", "c = A"),
        ("neq", "c != o"),
    ] {
        let f = tmp(&format!("cmp_{n}.uso"), &spec(body));
        let all = run(&["check", &f, "--all", "--plain"]);
        assert!(all.contains("E0320"), "{n}: {all}");
    }
}

#[test]
fn overlapping_types_do_not_warn() {
    // 部分 sig は根と同じ型の仲間。`+` の結果との `&`・`in` も、型は交わる
    for (n, body) in [
        ("sub", "s in c"),
        ("sub2", "some (c & s)"),
        ("union", "some ((c + o) & c)"),
        ("field", "c.kind in Kind"),
        ("self", "c = c"),
    ] {
        let f = tmp(&format!("ok_{n}.uso"), &spec(body));
        let all = run(&["check", &f, "--all", "--plain"]);
        assert!(!all.contains("E0320"), "{n}: {all}");
    }
}

#[test]
fn warning_does_not_change_the_result() {
    let f = tmp("same.uso", &spec("c in Kind"));
    let j = run(&["run", &f, "--all", "--json"]);
    // 警告は出るが、run の判定（解なし）は変わらない
    assert!(j.contains("E0320"), "{j}");
}
