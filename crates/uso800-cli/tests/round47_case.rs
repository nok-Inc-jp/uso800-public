//! Round 47（ある事例の検査）で見つけた uso800 の誤りの回帰テスト。
//! B31: 整数の文脈の `c => a else b`（a・b が `Int` の集合。フィールドの値など）を比較に使うと、bits を 1 つ上げるごとに
//!      SAT が桁違いに遅くなった（`check` を 5 bits で回すと 1 分でも終わらない）。選んでから和をとっていたため。
//!      関数の本体が整数の集合のときも同じ（呼び出しの行列を作ってから和をとっていた）。和をとってから選ぶ。

use std::process::Command;
use std::time::Instant;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r47-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

const SIGS: &str = "sig Terms { payDay: one Int }\nsig Issue { len: one Int }\n";

#[test]
fn b31_ite_of_int_fields_in_comparison_is_fast() {
    // 5 bits。以前は 1 分たっても終わらなかった（3 bits は 0.04 秒、4 bits は 6 秒、5 bits は桁違い）
    let f = tmp(
        "ite_cmp.uso",
        &format!(
            "{SIGS}assert A {{ all t: Terms, x: Issue | (t.payDay = 0 => x.len else t.payDay) <= x.len or t.payDay > x.len }}\ncheck A for 1 Terms, 1 Issue, 5 bits\n"
        ),
    );
    let t = Instant::now();
    let (_c, s) = run(&["check", &f, "--plain", "--no-vacuity", "--timeout", "120"]);
    assert!(s.contains("反例なし"), "{s}");
    assert!(
        t.elapsed().as_secs() < 60,
        "5 bits の ite の比較が遅い: {:?}",
        t.elapsed()
    );
}

#[test]
fn b31_fun_returning_int_set_with_ite_is_fast_and_correct() {
    // 本体が整数の集合（`Int` のフィールドの ite）の関数。正しい主張は反例なし・偽の主張は反例あり
    let ok = tmp(
        "fun_ok.uso",
        &format!(
            "{SIGS}fun dd[t: Terms, x: Issue]: Int {{ t.payDay = 0 => x.len else (t.payDay > x.len => x.len else t.payDay) }}\n\
             assert Bounded {{ all t: Terms, x: Issue | (x.len >= 1 and x.len <= 20 and t.payDay >= 0) implies dd[t, x] <= x.len }}\n\
             check Bounded for 1 Terms, 1 Issue, 6 bits\n"
        ),
    );
    let t = Instant::now();
    let (_c, s) = run(&["check", &ok, "--plain", "--no-vacuity", "--timeout", "120"]);
    assert!(s.contains("反例なし"), "{s}");
    assert!(
        t.elapsed().as_secs() < 60,
        "6 bits の関数の ite が遅い: {:?}",
        t.elapsed()
    );
    // 偽の主張: 支払日が 0（月末）のとき、結果は len と同じなので「len より小さい」は偽
    let lie = tmp(
        "fun_lie.uso",
        &format!(
            "{SIGS}fun dd[t: Terms, x: Issue]: Int {{ t.payDay = 0 => x.len else t.payDay }}\n\
             assert Lie {{ all t: Terms, x: Issue | (x.len >= 1 and x.len <= 20) implies dd[t, x] < x.len }}\n\
             check Lie for 1 Terms, 1 Issue, 6 bits\n"
        ),
    );
    let (_c, s) = run(&["check", &lie, "--plain", "--no-vacuity", "--timeout", "120"]);
    assert!(s.contains("違反: Lie"), "{s}");
}

#[test]
fn b31_ite_value_is_the_chosen_branch() {
    // 値そのものを確かめる（eval）。payDay = 0 なら len、そうでなければ payDay
    let f = tmp(
        "ite_eval.uso",
        &format!(
            "{SIGS}fun pick[t: Terms, x: Issue]: Int {{ t.payDay = 0 => x.len else t.payDay }}\n\
             run R {{ some t: Terms, x: Issue | t.payDay = 0 and x.len = 7 }} for 1 Terms, 1 Issue, 6 bits\n"
        ),
    );
    let (_c, s) = run(&[
        "eval",
        &f,
        "--cmd",
        "R",
        "--expr",
        "plus[pick[Terms, Issue], 1]",
        "--plain",
    ]);
    assert!(s.contains('8'), "7 + 1 = 8: {s}");
}
