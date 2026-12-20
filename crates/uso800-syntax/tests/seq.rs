//! Round 16: 列（`seq`）の構文。フィールド・引数・戻り値の `seq T` と、スコープの `N seq`。

use uso800_syntax::ast::*;
use uso800_syntax::{codes, parse};

fn decls(src: &str) -> Vec<Decl> {
    let p = parse("t.uso", src);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    p.file.decls
}

#[test]
fn seq_field_type() {
    let d = decls("sig Box { items: seq Item, tags: set Tag, var log: seq Item }");
    let DeclKind::Sig(s) = &d[0].kind else {
        panic!("sig のはず")
    };
    assert_eq!(s.fields.len(), 3);
    assert!(s.fields[0].seq && s.fields[0].mult.is_none());
    assert!(!s.fields[1].seq && s.fields[1].mult == Some(DeclMult::Set));
    assert!(s.fields[2].seq && s.fields[2].is_var);
    // 型は `seq` を除いた要素の型
    assert_eq!(s.fields[0].ty.to_sexp(), "Item");
}

#[test]
fn seq_in_params_and_return_type() {
    let d =
        decls("pred p[s: seq Item, t: set Item] { some s }\nfun f[]: seq Item { none -> none }");
    let DeclKind::Pred(p) = &d[0].kind else {
        panic!("pred のはず")
    };
    assert!(p.params[0].seq && !p.params[1].seq);
    let DeclKind::Fun(f) = &d[1].kind else {
        panic!("fun のはず")
    };
    assert!(f.ret_seq && f.ret_mult.is_none());
}

#[test]
fn seq_scope() {
    let d = decls(
        "check { } for 4 but 3 seq\nrun { } for 5 seq, 3 Item\nrun { } for 3 but exactly 2 seq",
    );
    let scope = |i: usize| match &d[i].kind {
        DeclKind::Check(c) => c.scope.clone().unwrap(),
        DeclKind::Run(r) => r.scope.clone().unwrap(),
        _ => panic!(),
    };
    let sc = scope(0);
    assert_eq!(sc.default.map(|x| x.0), Some(4));
    assert_eq!(sc.items[0].target, ScopeTarget::Seq);
    assert_eq!(sc.items[0].count, 3);
    // `for N seq`（全体の数を書かない）
    let sc = scope(1);
    assert_eq!(sc.default, None);
    assert_eq!(sc.items[0].target, ScopeTarget::Seq);
    assert_eq!(sc.items[0].count, 5);
    assert!(matches!(sc.items[1].target, ScopeTarget::Sig(_)));
    // `exactly` は構文としては読める（型検査が断る）
    assert!(scope(2).items[0].exactly);
}

#[test]
fn seq_cannot_follow_a_multiplicity_and_is_reserved() {
    // `set seq A` は書けない（`seq` が多重度の役目をする）
    let p = parse("t.uso", "sig A { f: set seq B }");
    assert!(p.has_errors(), "{:?}", p.diagnostics);
    // 予約語は名前に使えない
    let p = parse("t.uso", "sig seq {}");
    assert!(
        p.diagnostics
            .iter()
            .any(|d| d.code == codes::RESERVED_WORD_AS_NAME || d.code == codes::UNEXPECTED_TOKEN),
        "{:?}",
        p.diagnostics
    );
}
