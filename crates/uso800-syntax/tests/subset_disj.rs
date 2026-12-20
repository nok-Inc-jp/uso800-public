//! Round 16: `sig B in A + C`、フィールドの `disj`、`+` の中の矢印の多重度の構文。

use uso800_syntax::ast::*;
use uso800_syntax::{codes, parse};

fn sig_of(src: &str) -> SigDecl {
    let p = parse("t.uso", src);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    match &p.file.decls[0].kind {
        DeclKind::Sig(s) => s.clone(),
        k => panic!("sig のはず: {k:?}"),
    }
}

#[test]
fn subset_sig_with_several_parents() {
    let s = sig_of("sig B in A + C + D {}");
    let p = s.parent.unwrap();
    assert_eq!(p.kind, ParentKind::In);
    assert_eq!(p.name.text, "A");
    let more: Vec<&str> = p.more.iter().map(|x| x.text.as_str()).collect();
    assert_eq!(more, ["C", "D"]);
    // 1 つの親・multiplicity・フィールド
    let s = sig_of("one sig O in A { f: set A }");
    assert_eq!(s.mult, Some(SigMult::One));
    assert!(s.parent.unwrap().more.is_empty());
    assert_eq!(s.fields.len(), 1);
}

#[test]
fn extends_with_plus_is_an_error_with_a_fix() {
    let src = "sig C extends A + B {}";
    let p = parse("t.uso", src);
    assert_eq!(p.diagnostics.len(), 1, "{:?}", p.diagnostics);
    let d = &p.diagnostics[0];
    assert_eq!(d.code, codes::UNEXPECTED_TOKEN);
    let fix = d.fix.as_ref().expect("修正案がある");
    assert_eq!(&src[fix.span.start..fix.span.end], "+ B");
    assert_eq!(fix.replacement, "");
    // 読み続けて、親は 1 つだけ
    let DeclKind::Sig(s) = &p.file.decls[0].kind else {
        panic!()
    };
    assert!(s.parent.as_ref().unwrap().more.is_empty());
}

#[test]
fn disj_before_names_and_after_the_colon() {
    let s = sig_of("sig A { disj f, g: set B, h: disj one B, k: set B }");
    assert_eq!(s.fields.len(), 3);
    let f = &s.fields[0];
    assert!(f.disj && !f.ty_disj);
    assert_eq!(f.names.len(), 2);
    assert_eq!(f.mult, Some(DeclMult::Set));
    let h = &s.fields[1];
    assert!(!h.disj && h.ty_disj);
    assert_eq!(h.mult, Some(DeclMult::One));
    let k = &s.fields[2];
    assert!(!k.disj && !k.ty_disj);
    // var と組み合わせる
    let s = sig_of("sig A { var disj f, g: B }");
    assert!(s.fields[0].is_var && s.fields[0].disj);
}

#[test]
fn arrow_multiplicities_inside_plus_parse() {
    // `->` は `+` より強く結ぶので、`(A -> one B) + (C lone -> D)`
    let s = sig_of("sig S { f: set A -> one B + C lone -> D }");
    let t = &s.fields[0].ty;
    let ExprKind::Binary { op, lhs, rhs } = &t.kind else {
        panic!("+ のはず: {:?}", t.kind)
    };
    assert_eq!(*op, BinOp::Union);
    let ExprKind::Arrow {
        lhs_mult, rhs_mult, ..
    } = &lhs.kind
    else {
        panic!()
    };
    assert_eq!((*lhs_mult, *rhs_mult), (None, Some(ArrowMult::One)));
    let ExprKind::Arrow {
        lhs_mult, rhs_mult, ..
    } = &rhs.kind
    else {
        panic!()
    };
    assert_eq!((*lhs_mult, *rhs_mult), (Some(ArrowMult::Lone), None));
}
