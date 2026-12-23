//! Round 29: 設計の詳細化の構文（`refines "…" as A { map … action … simulates/stutters }`）。

use uso800_syntax::ast::*;
use uso800_syntax::parse;

const SRC: &str = r#"
refines "order.uso" as A {
  map Order.status[o]   = absStatus[o.cs]
  map Order.refunded = this.cref
  action auth[o]    simulates A.pay[o]
  action capture[o] stutters
  action cancel[o, p] simulates A/cancel[o, p.owner]
  action idle        stutters
  action reset[]     stutters
}
check refinement for 2 Order, 8 steps
"#;

fn refines(src: &str) -> RefinesDecl {
    let p = parse("t.uso", src);
    assert!(p.diagnostics.is_empty(), "{src}: {:?}", p.diagnostics);
    match &p.file.decls[0].kind {
        DeclKind::Refines(r) => r.clone(),
        k => panic!("refines のはず: {k:?}"),
    }
}

#[test]
fn a_refines_block_parses_maps_and_action_pairs() {
    let r = refines(SRC);
    assert_eq!(r.path, "order.uso");
    assert_eq!(r.alias.text, "A");
    assert_eq!(r.items.len(), 7);
    let RefineItem::Map(m0) = &r.items[0] else {
        panic!()
    };
    assert_eq!(
        (m0.sig.text.as_str(), m0.field.text.as_str()),
        ("Order", "status")
    );
    assert_eq!(m0.binder.as_ref().map(|b| b.text.as_str()), Some("o"));
    let RefineItem::Map(m1) = &r.items[1] else {
        panic!()
    };
    assert!(m1.binder.is_none());
    let RefineItem::Action(a0) = &r.items[2] else {
        panic!()
    };
    assert_eq!(a0.name.text, "auth");
    let RefineActionKind::Simulates {
        alias,
        action,
        args,
    } = &a0.kind
    else {
        panic!()
    };
    assert_eq!((alias.text.as_str(), action.text.as_str()), ("A", "pay"));
    assert_eq!(args.len(), 1);
    let RefineItem::Action(a1) = &r.items[3] else {
        panic!()
    };
    assert_eq!(a1.kind, RefineActionKind::Stutters);
    // `A/cancel[...]` の書き方も、別名と操作に分けて読む。引数は 2 つ
    let RefineItem::Action(a2) = &r.items[4] else {
        panic!()
    };
    assert_eq!(a2.params.len(), 2);
    let RefineActionKind::Simulates {
        alias,
        action,
        args,
    } = &a2.kind
    else {
        panic!()
    };
    assert_eq!((alias.text.as_str(), action.text.as_str()), ("A", "cancel"));
    assert_eq!(args.len(), 2);
    // 引数なし（括弧なし・空の括弧）
    for i in [5, 6] {
        let RefineItem::Action(a) = &r.items[i] else {
            panic!()
        };
        assert!(a.params.is_empty());
    }
}

#[test]
fn refinement_is_an_ordinary_check_target_and_the_words_are_not_reserved() {
    let p = parse("t.uso", SRC);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let DeclKind::Check(c) = &p.file.decls[1].kind else {
        panic!()
    };
    assert!(matches!(&c.target, CheckTarget::Name(n) if n.text == "refinement"));
    // `refines`・`map`・`simulates`・`stutters` は、ふつうの名前にも使える
    let p = parse(
        "t.uso",
        "sig Map { refines: lone Map, simulates: set Map, stutters: lone Map }\n\
         pred refines[x: map] { some x.refines }\n",
    );
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
}

#[test]
fn syntax_errors_inside_a_refines_block_are_reported_without_panicking() {
    for bad in [
        "refines \"a.uso\" as A { map Order = 1 }",
        "refines \"a.uso\" as A { map Order.f[o] }",
        "refines \"a.uso\" as A { action a[o] }",
        "refines \"a.uso\" as A { action a[o] simulates pay[o] }",
        "refines \"a.uso\" as A { oops }",
        "refines \"a.uso\" as A {",
        "refines \"a.uso\" as { }",
        "refines \"a.uso\" A { }",
    ] {
        let p = parse("t.uso", bad);
        assert!(p.has_errors(), "{bad}");
        let _ = p.diagnostics_json();
    }
    // 文字列でなければ、ふつうの名前（`refines` という名前の述語を呼ぶなど）として読む
    let p = parse("t.uso", "pred refines { }\nrun refines\n");
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
}

#[test]
fn every_prefix_of_a_refines_block_parses_without_panic() {
    for (i, _) in SRC.char_indices().chain(std::iter::once((SRC.len(), ' '))) {
        let p = parse("t.uso", &SRC[..i]);
        let _ = p.diagnostics_json();
    }
}
