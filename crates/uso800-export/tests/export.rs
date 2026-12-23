//! 書き出しの基本: 範囲内の仕様は書き出せて、範囲外は E11xx の診断で断る。

use uso800_core::model::{Model, ScopeSpec};
use uso800_core::typeck;
use uso800_export::{Options, RustOptions, export_kani, export_ts};

fn load(src: &str) -> Model {
    let l = typeck::load("t.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    l.model.expect("model")
}

fn opts(n: i64) -> Options {
    Options {
        scope: ScopeSpec {
            default: Some(n),
            ..ScopeSpec::default()
        },
        scope_note: None,
    }
}

fn rust_opts() -> RustOptions {
    RustOptions {
        impl_path: "crate::imp::Impl".into(),
        unwind: None,
    }
}

const ORDER: &str = include_str!("../../../examples/order.uso");
const LIBRARY: &str = include_str!("../../../examples/export/library.uso");

#[test]
fn order_exports_to_both_languages() {
    let m = load(ORDER);
    let k = export_kani(&m, "order.uso", ORDER, &opts(2), &rust_opts()).unwrap();
    for name in [
        "guard_pay",
        "step_pay",
        "guard_refund",
        "check_cancel",
        "proof_ship",
        "pub trait Concrete",
    ] {
        assert!(k.text.contains(name), "{name} がありません");
    }
    assert!(k.text.contains("type Impl = crate::imp::Impl;"));
    assert_eq!(k.actions, ["pay", "ship", "cancel", "refund"]);
    let t = export_ts(&m, "order.uso", ORDER, &opts(2), Some("./order.model.ts")).unwrap();
    for name in [
        "export function guard_pay",
        "export function step_refund",
        "export class Monitor",
        "export function check_log",
    ] {
        assert!(t.model.text.contains(name), "{name} がありません");
    }
    assert!(t.pbt.unwrap().contains("fc.constantFrom(...M.allOps())"));
}

#[test]
fn output_is_deterministic() {
    let m = load(ORDER);
    let a = export_kani(&m, "order.uso", ORDER, &opts(3), &rust_opts()).unwrap();
    let b = export_kani(&m, "order.uso", ORDER, &opts(3), &rust_opts()).unwrap();
    assert_eq!(a.text, b.text);
}

#[test]
fn past_asserts_become_monitor_items_and_future_ones_warn() {
    let m = load(ORDER);
    let t = export_ts(&m, "order.uso", ORDER, &opts(2), None).unwrap();
    // order.uso の assert は未来の演算子（always の入れ子・eventually）を使うので、監視器には入らず E1103 の警告
    assert_eq!(
        t.model
            .warnings
            .iter()
            .filter(|d| d.code == "E1103")
            .count(),
        2
    );
    let m = load(LIBRARY);
    let t = export_ts(&m, "library.uso", LIBRARY, &opts(2), None).unwrap();
    assert!(t.model.warnings.is_empty(), "{:?}", t.model.warnings);
    assert!(t.model.text.contains("\"assert LostWasOnLoan\""));
    assert!(t.model.text.contains("// 節 0: once"));
}

fn code_of(r: Result<uso800_export::Export, Vec<uso800_syntax::Diagnostic>>) -> Vec<&'static str> {
    r.err()
        .expect("断られるはず")
        .iter()
        .map(|d| d.code)
        .collect()
}

#[test]
fn out_of_fragment_specs_are_refused_with_e1101() {
    let closure = "sig N { var next: lone N }\naction step[n: N] { n.next' = n.next }\ncheck deadlock for 2\n";
    let m = load(&format!(
        "{}\n",
        closure.replace(
            "n.next' = n.next",
            "all x: N | x in n >> ^next implies x.next' = x.next"
        )
    ));
    assert_eq!(
        code_of(export_kani(&m, "t.uso", "", &opts(2), &rust_opts())),
        ["E1101"]
    );
    // 整数
    let m = load("sig A { var n: one Int }\naction inc[a: A] { a.n' = plus[a.n, 1] }\n");
    let codes = code_of(export_kani(&m, "t.uso", "", &opts(2), &rust_opts()));
    assert!(codes.iter().all(|c| *c == "E1101"), "{codes:?}");
    // 継承
    let m = load("sig A {}\nsig B extends A {}\n");
    let codes = code_of(export_kani(&m, "t.uso", "", &opts(2), &rust_opts()));
    assert!(
        !codes.is_empty() && codes.iter().all(|c| *c == "E1101"),
        "{codes:?}"
    );
}

#[test]
fn too_big_universe_is_e1102() {
    let m = load("sig A { var x: lone A }\naction go[a: A] { a.x' = a }\n");
    assert!(export_kani(&m, "t.uso", "", &opts(40), &rust_opts()).is_ok());
    assert_eq!(
        code_of(export_kani(&m, "t.uso", "", &opts(70), &rust_opts())),
        ["E1102"]
    );
    // TypeScript は 30 個まで
    assert!(export_ts(&m, "t.uso", "", &opts(30), None).is_ok());
    assert!(export_ts(&m, "t.uso", "", &opts(31), None).is_err());
}

#[test]
fn frame_rows_are_exported() {
    let m = load(LIBRARY);
    let k = export_kani(&m, "library.uso", LIBRARY, &opts(2), &rust_opts()).unwrap();
    // lend は b の行だけ自由（state・holder・waiting）。lend の引数 m は行の持ち主ではない
    assert!(k.text.contains("pub fn step_lend"));
    assert!(k.text.contains("bit(OFF_BOOK + i) != 0 ||"));
}

#[test]
fn quantifiers_let_preds_and_funs_are_exported() {
    let src = r#"
sig P { var friend: set P, var boss: lone P }
init { no P.friend }
pred popular[p: P] { some p.friend }
fun friends[p: P]: set P { p.friend }
invariant Distinct { all disj a, b, c: P | a != b }
invariant Misc {
  all p: P | let f = friends[p] | (f in P and one q: P | q in f) implies lone p.boss
  some p: P | no p.boss or (all q: P | q in P implies q = q)
  all p: P | popular[p] implies some friends[p]
}
action befriend[a: P, b: P] { b not in a.friend  a.friend' = a.friend + b }
"#;
    let m = load(src);
    let k = export_kani(&m, "t.uso", src, &opts(3), &rust_opts()).unwrap();
    assert!(k.text.contains("pub fn fun_friends"));
    assert!(k.text.contains("atoms("));
    let t = export_ts(&m, "t.uso", src, &opts(3), None).unwrap();
    assert!(t.model.text.contains("export function invariant_1"));
}
