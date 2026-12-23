//! Round 72: ある事例の検査（（非公開の事例））で、`--inst-from` の実測が `invariant` と食い違い、
//! どの `check` も「前提だけで矛盾（E0331。空振り）」になった。`--brief` の 1 行は、その警告を出さず、
//! 「check X: 反例なし」だけが並んだ（本物の「反例なし」と見分けがつかない。B56）。
//! 1 行の表示にも、E0331 を出す（E0333 と同じ。判定は変えない）。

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
    let dir = std::env::temp_dir().join(format!("uso800-r72-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

// 前提（invariant）だけで矛盾している仕様
const VACUOUS: &str = "some sig D { n: one Int }\ninvariant Bad { all d: D | d.n > 0 and d.n < 0 }\nassert P { all d: D | d.n = 5 }\ncheck P for 2 D, 4 bits\n";
const HEALTHY: &str = "some sig D { n: one Int }\ninvariant Ok { all d: D | d.n > 0 }\nassert P { all d: D | d.n > 0 }\ncheck P for 2 D, 4 bits\n";

#[test]
fn brief_line_shows_the_vacuity_warning_plain() {
    let f = tmp("vac.uso", VACUOUS);
    let o = run(&["check", &f, "--brief", "--plain"]);
    assert!(o.contains("check P: 反例なし"), "{o}");
    assert!(o.contains("E0331"), "{o}");
    assert!(o.contains("空振り"), "{o}");
}

#[test]
fn brief_line_shows_the_vacuity_warning_fun() {
    let f = tmp("vac2.uso", VACUOUS);
    let o = run(&["check", &f, "--brief"]);
    assert!(o.contains("E0331"), "{o}");
}

#[test]
fn brief_line_of_a_healthy_check_has_no_warning() {
    let f = tmp("healthy.uso", HEALTHY);
    let o = run(&["check", &f, "--brief", "--plain"]);
    assert!(o.contains("check P: 反例なし"), "{o}");
    assert!(!o.contains("E0331") && !o.contains("空振り"), "{o}");
}

#[test]
fn no_vacuity_does_not_turn_off_the_premise_warning() {
    // `--no-vacuity` は、表明の前提の確認（E0353）を止めるだけ。前提だけの矛盾（E0331）は、止まらない。1 行の表示でも同じ
    let f = tmp("vac3.uso", VACUOUS);
    let o = run(&["check", &f, "--brief", "--plain", "--no-vacuity"]);
    assert!(o.contains("E0331"), "{o}");
    let full = run(&["check", &f, "--plain", "--no-vacuity"]);
    assert!(full.contains("E0331"), "{full}");
}
