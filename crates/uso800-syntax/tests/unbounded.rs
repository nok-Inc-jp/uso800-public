//! Round 17: 無界の検査の構文（スコープの `unbounded steps`）。

use uso800_syntax::ast::*;
use uso800_syntax::parse;

fn scope_of(src: &str) -> Scope {
    let p = parse("t.uso", src);
    assert!(p.diagnostics.is_empty(), "{src}: {:?}", p.diagnostics);
    match &p.file.decls[0].kind {
        DeclKind::Check(c) => c.scope.clone().unwrap(),
        DeclKind::Run(r) => r.scope.clone().unwrap(),
        _ => panic!("check か run のはず"),
    }
}

#[test]
fn unbounded_steps_after_but_or_comma_or_type_scope() {
    // `for 3 but unbounded steps` / `for 3, unbounded steps` / `for 2 A, unbounded steps`
    let sc = scope_of("check { } for 3 but unbounded steps");
    assert_eq!(sc.default.map(|x| x.0), Some(3));
    assert_eq!(sc.items.len(), 1);
    assert_eq!(sc.items[0].target, ScopeTarget::UnboundedSteps);
    let sc = scope_of("check { } for 3, unbounded steps");
    assert_eq!(sc.items[0].target, ScopeTarget::UnboundedSteps);
    let sc = scope_of("check { } for 2 A, unbounded steps, 4 bits");
    assert!(matches!(sc.items[0].target, ScopeTarget::Sig(_)));
    assert_eq!(sc.items[1].target, ScopeTarget::UnboundedSteps);
    assert_eq!(sc.items[2].target, ScopeTarget::Bits);
}

#[test]
fn unbounded_steps_without_a_leading_number() {
    let sc = scope_of("check { } for unbounded steps");
    assert_eq!(sc.default, None);
    assert_eq!(sc.items[0].target, ScopeTarget::UnboundedSteps);
    let sc = scope_of("check { } for unbounded steps, 3 A");
    assert_eq!(sc.items[0].target, ScopeTarget::UnboundedSteps);
    assert!(matches!(sc.items[1].target, ScopeTarget::Sig(_)));
}

#[test]
fn unbounded_is_not_a_reserved_word() {
    // `unbounded` は `steps` が続くときだけ特別。sig の名前に使える
    let p = parse(
        "t.uso",
        "sig unbounded {}\ncheck { } for 3 unbounded\nrun { } for 2 unbounded, 4 steps",
    );
    // 小文字の sig 名への警告（E0204）だけ
    assert!(!p.has_errors(), "{:?}", p.diagnostics);
    // 数のない `unbounded` だけ（`steps` が続かない）は読めない
    let p = parse("t.uso", "check { } for 3 but unbounded");
    assert!(p.has_errors());
    let p = parse("t.uso", "check { } for unbounded");
    assert!(p.has_errors());
}

#[test]
fn alloy_range_steps_is_still_a_syntax_error() {
    // Alloy の `for 1.. steps` は、uso800 では `unbounded steps` と書く
    let p = parse("t.uso", "check { } for 3, 1.. steps");
    assert!(p.has_errors());
}
