//! 操作の発生 `a[args]`（Round 26。grammar 21 章）を使う仕様は、Lean に書き出さずに E0615 で断る
//! （意味のずれた書き出しを黙って出さない）。発生を使わない仕様は今までどおり書き出せる。

use uso800_core::typeck;
use uso800_lean::{Options, export};

fn lean(src: &str) -> Result<uso800_lean::Export, Vec<uso800_syntax::Diagnostic>> {
    let l = typeck::load("t.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    export(
        &l.model.unwrap(),
        "t.uso",
        src,
        &Options {
            module: "T".to_string(),
            include_results: false,
        },
    )
}

const BASE: &str = "\
enum Status { Unpaid, Paid, Shipped }
sig Order { var status: one Status }
init { all o: Order | o.status = Unpaid }
action pay[o: Order] { o.status = Unpaid  o.status' = Paid }
action ship[o: Order] { o.status = Paid  o.status' = Shipped }
";

#[test]
fn a_spec_with_an_occurrence_is_refused_with_e0614() {
    let src = format!(
        "{BASE}assert PaidFirst {{ always (all o: Order | ship[o] implies once pay[o]) }}\ncheck PaidFirst for 2 Order, 4 steps\n"
    );
    let Err(ds) = lean(&src) else {
        panic!("発生を使う仕様が書き出された");
    };
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].code, "E0615");
    assert!(ds[0].is_error());
    assert!(ds[0].message.contains("ship"), "{}", ds[0].message);
    // 発生が述語・invariant の中にあるときも同じ
    let src = format!("{BASE}invariant I {{ all o: Order | ship[o] implies o.status = Paid }}\n");
    assert!(lean(&src).is_err());
    let src = format!("{BASE}pred shipped[o: Order] {{ ship[o] }}\n");
    assert!(lean(&src).is_err());
}

#[test]
fn a_spec_without_occurrences_is_still_exported() {
    let src = format!(
        "{BASE}assert A {{ always (all o: Order | o.status = Shipped implies once (o.status = Paid)) }}\ncheck A for 2 Order, 4 steps\n"
    );
    assert!(lean(&src).is_ok());
}
