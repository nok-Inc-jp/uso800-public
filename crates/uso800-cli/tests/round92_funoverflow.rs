//! Round 92（ある事例の検査）で見つけた uso800 の誤りの回帰テスト。
//! B62: 整数の式（`plus[r.p, 1]` など）を本体にした `fun` の呼び出しが桁あふれするとき、`r.q = f[r]` のような比較が偽になり、
//!      「反例あり」になった。同じ式を関数にせず直接書くと「桁あふれした式は真でも偽でもない（その解は数えない）」で「反例なし」になる（grammar.md 4 章）。
//!      関数の呼び出しの型は宣言の型（`one Int` の集合）なので、比較の翻訳が「整数の比較」の道を選ばず、呼び出しが空の集合になっていた。

use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r92-{}", std::process::id()));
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

/// 原子 a（p = 3・q = 3）だけの事実で、3 bits（-4〜3）の `plus[3, 1]` は桁あふれする。
fn check(spec_tail: &str, p: i32, q: i32) -> String {
    let n = N.fetch_add(1, Ordering::SeqCst);
    let f = tmp(
        &format!("t{n}.uso"),
        &format!("sig R {{ p: one Int, q: one Int }}\n{spec_tail}\ncheck A for 1 R, 3 bits\n"),
    );
    let j = tmp(
        &format!("t{n}.json"),
        &format!(r#"{{"sigs":{{"R":["a"]}},"fields":{{"p":[["a",{p}]],"q":[["a",{q}]]}}}}"#),
    );
    let (_c, s) = run(&["check", &f, "--plain", "--no-vacuity", "--inst-from", &j]);
    s
}

#[test]
fn an_overflowing_fun_call_is_not_a_counterexample() {
    // 直接書いた場合（もともと「反例なし」）
    let s = check("assert A { all r: R | r.q = plus[r.p, 1] }", 3, 3);
    assert!(s.contains("反例なし"), "{s}");
    // 関数にした場合も同じ
    let s = check(
        "fun e[r: R]: one Int { plus[r.p, 1] }\nassert A { all r: R | r.q = e[r] }",
        3,
        3,
    );
    assert!(s.contains("反例なし"), "{s}");
    // 左右を入れ替えても・否定しても・関数を重ねても同じ
    let s = check(
        "fun e[r: R]: one Int { plus[r.p, 1] }\nassert A { all r: R | e[r] = r.q }",
        3,
        3,
    );
    assert!(s.contains("反例なし"), "{s}");
    let s = check(
        "fun e[r: R]: one Int { plus[r.p, 1] }\nassert A { all r: R | not (r.q != e[r]) }",
        3,
        3,
    );
    assert!(s.contains("反例なし"), "{s}");
    let s = check(
        "fun e[r: R]: one Int { plus[r.p, 1] }\nfun g[r: R]: one Int { e[r] }\nassert A { all r: R | g[r] = r.q }",
        3,
        3,
    );
    assert!(s.contains("反例なし"), "{s}");
}

#[test]
fn a_real_violation_through_a_fun_is_still_found() {
    // 桁あふれしない（p = 1 なら plus = 2）。q = 3 は本当の違反
    let s = check(
        "fun e[r: R]: one Int { plus[r.p, 1] }\nassert A { all r: R | r.q = e[r] }",
        1,
        3,
    );
    assert!(s.contains("違反"), "{s}");
    // 一致していれば、通る
    let s = check(
        "fun e[r: R]: one Int { plus[r.p, 1] }\nassert A { all r: R | r.q = e[r] }",
        1,
        2,
    );
    assert!(s.contains("反例なし"), "{s}");
}

#[test]
fn a_fun_returning_a_set_of_ints_is_unchanged() {
    // 本体が整数の式でない関数（整数の集合を返す）は、これまでどおり集合として比べる
    let s = check(
        "fun s[r: R]: set Int { r.p + r.q }\nassert A { all r: R | r.p in s[r] }",
        3,
        3,
    );
    assert!(s.contains("反例なし"), "{s}");
}
