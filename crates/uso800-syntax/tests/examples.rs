//! examples/*.uso が警告なしで読めること、形の抜き取り検査。

use uso800_syntax::ast::*;
use uso800_syntax::parse;

fn load(name: &str) -> String {
    let path = format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("例のファイルが読めない")
}

fn first_expr(src: &str) -> String {
    let p = parse("t.uso", &format!("pred P {{ {src} }}"));
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    match &p.file.decls[0].kind {
        DeclKind::Pred(pd) => pd.body.exprs[0].to_sexp(),
        _ => unreachable!(),
    }
}

#[test]
fn perm_parses_cleanly() {
    let p = parse("perm.uso", &load("perm.uso"));
    assert!(p.diagnostics.is_empty(), "{:#?}", p.diagnostics);
    let d = &p.file.decls;
    assert_eq!(d.len(), 17);
    assert_eq!(d.iter().filter(|x| x.is_command()).count(), 2);
    // fun effective の本体
    let DeclKind::Fun(f) = &d[8].kind else {
        panic!("fun のはず: {:?}", d[8].kind)
    };
    assert_eq!(f.name.text, "effective");
    assert_eq!(f.body.exprs[0].to_sexp(), "(>> (>> r (* parent)) grants)");
    // check ... for 4, 3 bits
    let DeclKind::Check(c) = &d[14].kind else {
        panic!("check のはず")
    };
    let sc = c.scope.as_ref().unwrap();
    assert_eq!(sc.default.map(|x| x.0), Some(4));
    assert_eq!(sc.items.len(), 1);
    assert_eq!(sc.items[0].count, 3);
    assert_eq!(sc.items[0].target, ScopeTarget::Bits);
    // test expect
    let DeclKind::TestExpect(t) = &d[16].kind else {
        panic!("test expect のはず")
    };
    assert_eq!(t.cases.len(), 2);
    assert_eq!(t.cases[0].expect, Expectation::Theorem);
    assert_eq!(t.cases[1].expect, Expectation::Unsat);
}

#[test]
fn order_parses_cleanly() {
    let p = parse("order.uso", &load("order.uso"));
    assert!(p.diagnostics.is_empty(), "{:#?}", p.diagnostics);
    let d = &p.file.decls;
    assert_eq!(d.len(), 14);
    assert_eq!(d.iter().filter(|x| x.is_command()).count(), 4);
    let DeclKind::Action(a) = &d[4].kind else {
        panic!("action のはず")
    };
    assert_eq!(a.name.text, "pay");
    assert_eq!(a.body.exprs[1].to_sexp(), "(= (. o status') Paid)");
    let DeclKind::Check(c) = &d[10].kind else {
        panic!("check のはず")
    };
    let sc = c.scope.as_ref().unwrap();
    assert!(sc.default.is_none());
    let items: Vec<_> = sc
        .items
        .iter()
        .map(|t| match &t.target {
            ScopeTarget::Sig(i) => format!("{} {}", t.count, i.text),
            ScopeTarget::Steps => format!("{} steps", t.count),
            ScopeTarget::Bits => format!("{} bits", t.count),
            ScopeTarget::Seq => format!("{} seq", t.count),
            ScopeTarget::UnboundedSteps => "unbounded steps".to_string(),
        })
        .collect();
    assert_eq!(items, ["3 Order", "2 Item", "10 steps"]);
    let DeclKind::Check(c) = &d[12].kind else {
        panic!("check deadlock のはず")
    };
    assert!(matches!(c.target, CheckTarget::Deadlock(_)));
    let DeclKind::Run(r) = &d[13].kind else {
        panic!("run のはず")
    };
    assert_eq!(r.scope.as_ref().unwrap().default.map(|x| x.0), Some(2));
}

#[test]
fn span_of_assert_body_matches_spec_example() {
    // spec: order.uso の 46 行目、`all o: Order | eventually o.status = Shipped` は 3〜46 桁。
    let src = load("order.uso");
    let p = parse("order.uso", &src);
    let DeclKind::Assert { name, body } = &p.file.decls[9].kind else {
        panic!("assert のはず")
    };
    assert_eq!(name.text, "EveryOrderShips");
    let r = p.line_index.resolve(body.exprs[0].span);
    assert_eq!((r.line, r.col, r.end_line, r.end_col), (46, 3, 46, 46));
}

#[test]
fn inline_run_with_but_exactly() {
    let p = parse(
        "t.uso",
        "run { some a: Admin | a = a } for 3 but exactly 1 Admin\nrun named for 2 Order",
    );
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let DeclKind::Run(r) = &p.file.decls[0].kind else {
        panic!()
    };
    let sc = r.scope.as_ref().unwrap();
    assert_eq!(sc.default.map(|x| x.0), Some(3));
    assert!(sc.items[0].exactly);
    assert_eq!(sc.items[0].count, 1);
    let DeclKind::Run(r2) = &p.file.decls[1].kind else {
        panic!()
    };
    assert_eq!(r2.name.as_ref().unwrap().text, "named");
    assert!(r2.body.is_none());
}

#[test]
fn example_decl() {
    let src = "example simpleShop is { some Order } for {\n  Order = `O0 + `O1\n  Item  = `I0\n  items = `O0 -> `I0 + `O1 -> `I0\n}\noption stutter = off\noption width = 4";
    let p = parse("t.uso", src);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let DeclKind::Example(e) = &p.file.decls[0].kind else {
        panic!()
    };
    assert_eq!(e.assignments.len(), 3);
    assert_eq!(e.assignments[0].value.to_sexp(), "(+ `O0 `O1)");
    assert_eq!(
        e.assignments[2].value.to_sexp(),
        "(+ (-> `O0 `I0) (-> `O1 `I0))"
    );
    assert_eq!(p.file.decls.len(), 3);
}

#[test]
fn field_arrow_multiplicity() {
    let p = parse("t.uso", "sig A { f: A one -> lone B, g: set A -> B, }");
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let DeclKind::Sig(s) = &p.file.decls[0].kind else {
        panic!()
    };
    assert_eq!(s.fields[0].ty.to_sexp(), "(-> one A lone B)");
    assert_eq!(s.fields[1].mult, Some(DeclMult::Set));
}

#[test]
fn macro_and_fun() {
    let p = parse(
        "t.uso",
        "let owned[o] = o.items\nlet two = a + b\nfun f[a: A, disj b, c: set B]: one A { a }",
    );
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let DeclKind::Macro(m) = &p.file.decls[0].kind else {
        panic!()
    };
    assert_eq!(m.params.len(), 1);
    assert_eq!(m.body.to_sexp(), "(. o items)");
    let DeclKind::Fun(f) = &p.file.decls[2].kind else {
        panic!()
    };
    assert_eq!(f.params.len(), 2);
    assert!(f.params[1].disj);
    assert_eq!(f.ret_mult, Some(DeclMult::One));
}

#[test]
fn spot_checks_via_helper() {
    assert_eq!(first_expr("o.status' = Paid"), "(= (. o status') Paid)");
}
