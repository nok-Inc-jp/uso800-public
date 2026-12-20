//! 「未対応」の理由の出し方（Round 22）。ユーザーが書きうる式のうち、実行できないものは、黙らず理由つきで未対応になること。

use uso800_core::run::prepare_command;
use uso800_core::typeck;

/// 最初のコマンドの未対応の理由（日本語）を返す。対応していれば `None`。
fn reasons(src: &str) -> Option<Vec<String>> {
    let l = typeck::load("t.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    let m = l.model.unwrap();
    let p = prepare_command(&m, 0).unwrap();
    p.unsupported()
        .map(|rs| rs.iter().map(|r| r.ja.clone()).collect())
}

#[test]
fn atom_literals_outside_example_are_unsupported() {
    let r = reasons("sig A {}\nrun { some `A0 } for 2").expect("未対応のはず");
    assert!(r.iter().any(|s| s.contains("example")), "{r:?}");
}

#[test]
fn arrow_multiplicity_inside_operators_is_unsupported() {
    let r =
        reasons("sig A {}\nsig B {}\nsig C { f: (A one -> B) & (A -> B) }\nrun { some C } for 2")
            .expect("未対応のはず");
    assert!(r.iter().any(|s| s.contains("矢印の多重度")), "{r:?}");
}

#[test]
fn check_inductive_requires_always_p() {
    // 型検査（E0420）が先に弾く。実行器の同じ検査は、その背後の保険
    let src = "sig C { var n: one Int }\ninit { all c: C | c.n = 0 }\n\
               action inc[c: C] { c.n' = plus[c.n, 1] }\n\
               assert NotAlways { some c: C | c.n = 0 }\n\
               check inductive NotAlways for 1 C, 3 bits\n";
    let l = typeck::load("t.uso", src);
    assert!(
        l.diagnostics.iter().any(|d| d.code == "E0420"),
        "{:?}",
        l.diagnostics
    );
}

#[test]
fn supported_commands_have_no_reasons() {
    assert!(reasons("sig A {}\nrun { some A } for 2").is_none());
}
