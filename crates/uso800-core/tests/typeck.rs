//! 型検査のテスト: 例ファイル、モデルの抜き取り検査、式の表、診断の中身。

use uso800_core::model::*;
use uso800_core::typeck::{Loaded, load};

fn example(name: &str) -> String {
    let p = format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(p).expect("例が読めない")
}

fn codes(l: &Loaded) -> Vec<&'static str> {
    l.diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn perm_has_no_diagnostics_and_model_shape() {
    let l = load("perm.uso", &example("perm.uso"));
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    let m = l.model.expect("model");
    let user = m.find_sig("User").unwrap();
    assert!(m.sig(user).is_abstract);
    let staff = m.find_sig("Staff").unwrap();
    let admin = m.find_sig("Admin").unwrap();
    assert_eq!(m.sig(staff).parent, Some(user));
    assert_eq!(m.sig(admin).parent, Some(user));
    assert_eq!(m.sig(admin).mult, Some(SigMult::One));
    assert_eq!(m.sig(user).children, vec![staff, admin]);
    let level = m.find_sig("Level").unwrap();
    assert_eq!(m.sig(level).enum_kind, Some(EnumKind::Enum));
    assert!(m.sig(level).is_abstract);
    assert_eq!(m.sig(level).children.len(), 3);
    for c in &m.sig(level).children {
        assert_eq!(m.sig(*c).enum_kind, Some(EnumKind::EnumValue));
        assert_eq!(m.sig(*c).mult, Some(SigMult::One));
    }
    let grants = m.find_fields("grants")[0];
    assert_eq!(m.field(grants).arity, 2);
    let lv = m.find_fields("level")[0];
    assert_eq!(m.field(lv).mult, DeclMult::One);
    assert_eq!(m.field(lv).owner, m.find_sig("Doc").unwrap());
    let eff = m.fun(m.find_fun("effective").unwrap());
    assert_eq!(eff.ret.arity, 1);
    assert!(matches!(eff.body.sort, Sort::Rel(ref r) if r.arity == 1));
    assert_eq!(m.facts.len(), 3);
    assert_eq!(m.commands.len(), 2);
    assert_eq!(m.commands[0].scope.default, Some(4));
    assert_eq!(m.commands[0].scope.bits, Some(3));
    assert_eq!(m.tests.len(), 2);
    assert_eq!(m.tests[1].expect, Expectation::Unsat);
    let f = m.features();
    assert!(!f.temporal);
}

#[test]
fn order_has_no_diagnostics_and_frames() {
    let l = load("order.uso", &example("order.uso"));
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    let m = l.model.expect("model");
    let status = m.find_fields("status")[0];
    let refunded = m.find_fields("refunded")[0];
    let act = |n: &str| m.actions.iter().find(|a| a.name == n).unwrap();
    let pay = act("pay");
    let o = pay.params[0];
    assert_eq!(pay.frame.field(status), Some(&FrameKind::Rows(vec![o])));
    assert_eq!(pay.frame.field(refunded), Some(&FrameKind::Untouched));
    let refund = act("refund");
    assert_eq!(
        refund.frame.field(refunded),
        Some(&FrameKind::Rows(vec![refund.params[0]]))
    );
    assert_eq!(refund.frame.field(status), Some(&FrameKind::Untouched));
    assert_eq!(
        act("cancel").frame.field(status),
        Some(&FrameKind::Rows(vec![act("cancel").params[0]]))
    );
    assert!(matches!(
        m.commands[2].kind,
        CommandKind::Check(CheckTarget::Deadlock)
    ));
    let sc = &m.commands[0].scope;
    assert_eq!(sc.steps, Some(10));
    assert_eq!(sc.per_sig.len(), 2);
    assert_eq!(sc.per_sig[0].sig, m.find_sig("Order").unwrap());
    assert_eq!(sc.per_sig[0].count, 3);
    assert_eq!(m.commands.len(), 4);
    assert_eq!(m.commands[3].scope.default, Some(2));
    assert!(m.features().temporal);
    assert!(m.options.stutter);
}

const PRELUDE: &str = "sig A { f: set B, g: B -> C, p: one A, n: one Int }\n\
sig B { h: set C }\nsig C {}\nvar sig V {}\nlet twice[x] = x + x\n";
const PARAMS: &str = "a: A, b: B, c: C, s: set A, r: A -> B, i: Int";

/// (式, 期待)。期待: "bool" "int" "rel1" "rel2" "rel3" またはエラーコード（述語の中に書く）。
const TABLE: &[(&str, &str)] = &[
    ("some a", "bool"),
    ("no s", "bool"),
    ("a in s", "bool"),
    ("s + a", "rel1"),
    ("s & a", "rel1"),
    ("s - a", "rel1"),
    ("r ++ (a -> b)", "rel2"),
    ("a.f", "rel1"),
    ("a.p.f", "rel1"),
    ("a.g", "rel2"),
    ("s >> r", "rel1"),
    ("r >> h", "rel2"),
    ("a -> b -> c", "rel3"),
    ("~r", "rel2"),
    ("^p", "rel2"),
    ("*p", "rel2"),
    ("s <: p", "rel2"),
    ("p :> s", "rel2"),
    ("#s", "int"),
    ("plus[i, 1]", "int"),
    ("#s = 3", "bool"),
    ("plus[#s, 1] > i", "bool"),
    ("all x: A | x.p = x", "bool"),
    ("{x: A, y: B | y in x.f}", "rel2"),
    ("let t = a.f | some t", "bool"),
    ("always (some a)", "bool"),
    ("a.f in a.f => b else c", "rel1"),
    ("twice[a]", "rel1"),
    ("a.n", "rel1"),
    ("sum x: A | #x", "int"),
    ("some (some a and some b)", "E0301"),
    ("a in (some a implies some b)", "E0301"),
    ("not a", "E0301"),
    ("a and some b", "E0301"),
    ("a + b > 0", "E0301"),
    ("s + r = s", "E0304"),
    ("s in r", "E0304"),
    ("~s = s", "E0304"),
    ("some (s >> s)", "E0304"),
    ("some (r <: s)", "E0304"),
    ("a.zzz = a", "E0307"),
    ("b.p = a", "E0307"),
    ("r.f = a", "E0302"),
    ("some qq", "E0303"),
    ("plus[i] = i", "E0305"),
    ("all x: set A | some x", "E0390"),
    ("some mystery[a]", "E0303"),
    ("some A[a]", "E0315"),
    ("1 + 2 = 3", "E0301"),
];

#[test]
fn expression_table() {
    for (e, want) in TABLE {
        let decl = match *want {
            "bool" => format!("pred t[{PARAMS}] {{ {e} }}"),
            "int" => format!("fun t[{PARAMS}]: Int {{ {e} }}"),
            "rel1" => format!("fun t[{PARAMS}]: univ {{ {e} }}"),
            "rel2" => format!("fun t[{PARAMS}]: univ -> univ {{ {e} }}"),
            "rel3" => format!("fun t[{PARAMS}]: univ -> univ -> univ {{ {e} }}"),
            _ => format!("pred t[{PARAMS}] {{ {e} }}"),
        };
        let l = load("t.uso", &format!("{PRELUDE}{decl}\n"));
        let got = codes(&l);
        if want.starts_with('E') {
            assert_eq!(got, vec![*want], "式 `{e}`: {:#?}", l.diagnostics);
        } else {
            assert!(got.is_empty(), "式 `{e}`: {:#?}", l.diagnostics);
        }
    }
}

#[test]
fn e0302_fix_text() {
    let src = "sig Perm {}\nsig Role { grants: set Perm, parent: lone Role }\n\
fun f[r: Role]: set Perm { parent.grants }\n";
    let l = load("t.uso", src);
    assert_eq!(codes(&l), vec!["E0302"]);
    let fix = l.diagnostics[0].fix.as_ref().unwrap();
    assert_eq!(fix.replacement, "parent >> grants");
    assert_eq!(&src[fix.span.start..fix.span.end], "parent.grants");
    // 前置演算子の直後では括弧で包む
    let src2 = "sig Role { parent: lone Role, g: set Role }\npred p[r: Role] { some ~parent.g }\n";
    let l = load("t.uso", src2);
    let fix = l
        .diagnostics
        .iter()
        .find(|d| d.code == "E0302")
        .unwrap()
        .fix
        .clone()
        .unwrap();
    assert_eq!(fix.replacement, "(parent >> g)");
}

#[test]
fn e0303_suggestion() {
    let src = "sig Staff {}\npred p { some Staf }\n";
    let l = load("t.uso", src);
    assert_eq!(codes(&l), vec!["E0303"]);
    let d = &l.diagnostics[0];
    assert!(d.message.contains("もしかして `Staff`？"), "{}", d.message);
    assert_eq!(d.fix.as_ref().unwrap().replacement, "Staff");
    // 遠い名前には出さない
    let l = load("t.uso", "sig Staff {}\npred p { some Zzzzzz }\n");
    assert!(l.diagnostics[0].fix.is_none());
}

#[test]
fn e0410_rules() {
    let head = "sig Status {}\none sig Paid extends Status {}\none sig Cancelled extends Status {}\n\
sig Order { var status: one Status, var note: set Status }\n";
    let full = format!(
        "{head}action a[x: Order] {{ all o: Order | o.status != Paid implies o.status' = Paid }}\n"
    );
    let l = load("t.uso", &full);
    assert_eq!(codes(&l), vec!["E0410"]);
    assert!(l.model.is_some(), "警告だけなら model は Some");
    let m = l.model.unwrap();
    let st = m.find_fields("status")[0];
    assert_eq!(m.actions[0].frame.field(st), Some(&FrameKind::Full));
    // Round 113（r109-005）: 型そのものを全部決める形（形 1）は、警告しないが、フレームは課さない（Full）
    let l = load(
        "t.uso",
        &format!("{head}action a {{ all o: Order | o.status' = Paid }}\n"),
    );
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    let m = l.model.unwrap();
    let st = m.find_fields("status")[0];
    assert_eq!(m.actions[0].frame.field(st), Some(&FrameKind::Full));
    for body in [
        "o.status' in Paid + Cancelled",
        "no o.note'",
        "o.status' = Paid  o.note' = o.note",
    ] {
        let l = load("t.uso", &format!("{head}action a[o: Order] {{ {body} }}\n"));
        assert!(l.diagnostics.is_empty(), "{body}: {:#?}", l.diagnostics);
    }
    let l = load(
        "t.uso",
        &format!("{head}action a[o: Order] {{ status' = status }}\n"),
    );
    assert_eq!(codes(&l), vec!["E0410"]);
}

#[test]
fn e0307_zero_arg_fun_suggests_join() {
    let src = "sig A { next: set A }\nfun all2: A -> A { A -> A }\npred p[a: A] { some a.all2 }\n";
    let l = load("t.uso", src);
    assert_eq!(codes(&l), vec!["E0307"]);
    let d = &l.diagnostics[0];
    assert!(d.message.contains("a >> all2"), "{}", d.message);
    let fix = d.fix.as_ref().expect("修正案");
    assert_eq!(fix.replacement, "a >> all2");
    // 引数つきの fun は、これまでどおり呼び出しの案内
    let src = "sig A {}\nfun f[x: A]: set A { x }\npred p[a: A] { some a.f }\n";
    let l = load("t.uso", src);
    assert_eq!(codes(&l), vec!["E0307"]);
    assert!(l.diagnostics[0].message.contains("f[x, ...]"));
}

#[test]
fn e0410_one_sig_is_a_single_row() {
    // one sig のフィールドを引数なしで直接更新しても、警告を出さない（行が 1 つしかないため。Round 31）
    let src = "enum Pos { A, B }\none sig Run { var pos: one Pos, var n: one Pos }\n\
action go { Run.pos' = B }\n";
    let l = load("t.uso", src);
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    let m = l.model.unwrap();
    let pos = m.find_fields("pos")[0];
    let n = m.find_fields("n")[0];
    assert_eq!(m.actions[0].frame.field(pos), Some(&FrameKind::Full));
    assert_eq!(m.actions[0].frame.field(n), Some(&FrameKind::Untouched));
    // 持ち主が one sig でないフィールドは、これまでどおり警告
    let l = load(
        "t.uso",
        "sig O { var s: one O }\none sig R extends O {}\naction a { R.s' = R }\n",
    );
    assert_eq!(codes(&l), vec!["E0410"]);
}

#[test]
fn model_is_none_on_errors_and_never_panics() {
    let l = load("t.uso", "pred p { some Nope }");
    assert!(l.model.is_none());
    // 構文エラーのときは型検査をしない
    let l = load("t.uso", "sig {");
    assert!(l.model.is_none());
    assert!(
        l.diagnostics
            .iter()
            .all(|d| d.code.starts_with("E02") || d.code.starts_with("E01"))
    );
}

#[test]
fn macros_expand_and_recursion_is_rejected() {
    let l = load(
        "t.uso",
        "sig A {}\nlet both[x, y] = x + y\npred p[a: A] { some both[a, A] }\n",
    );
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    let m = l.model.unwrap();
    assert!(!matches!(m.preds[0].body.kind, TExprKind::Error));
    let l = load("t.uso", "pred p { q }\npred q { p }\n");
    assert_eq!(codes(&l), vec!["E0308", "E0308"]);
    let l = load("t.uso", "let m[x] = m[x]\npred p { some m[none] }\n");
    assert_eq!(codes(&l), vec!["E0308"]);
}

#[test]
fn e0411_branch_frame() {
    let head = "enum Pos { A, B, C }\nsig Run { var pos: one Pos, var asked: one Pos }\n";
    let warns = |body: &str| {
        let l = load(
            "t.uso",
            &format!("{head}action a[r: Run, s: Pos] {{ {body} }}\n"),
        );
        codes(&l)
    };
    // 一部の枝にしか asked' がない（フレームは効かず、ほかの枝で asked が自由に変わる）
    assert_eq!(
        warns("r.pos' = B  s = A implies r.asked' = A  s = B implies r.pos' = C"),
        vec!["E0411"]
    );
    assert_eq!(
        warns("r.pos' = B  s = A implies r.asked' = A"),
        vec!["E0411"]
    );
    // 覆いきれていない（C が抜けている）
    assert_eq!(
        warns("s in A + B + C  s = A implies r.asked' = A  s = B implies r.asked' = B  r.pos' = C"),
        vec!["E0411"]
    );
    assert_eq!(warns("r.pos' = B  (s = A or r.asked' = B)"), vec!["E0411"]);
    // 直し方: ほかの枝にも書く（反対の条件の implies・else・or の全部の枝・無条件）
    for body in [
        "r.pos' = B  s = A implies r.asked' = A  s != A implies r.asked' = r.asked",
        "r.pos' = B  (s = A implies r.asked' = A else r.asked' = r.asked)",
        "r.pos' = B  (r.asked' = A or r.asked' = B)",
        "r.pos' = B  r.asked' = r.asked  s = A implies r.asked' = A",
        "r.pos' = B  r.asked' = r.asked",
        // 前提の取りうる値を、条件がすべて覆っている
        "s in A + B  s = A implies r.asked' = A  s = B implies r.asked' = B  r.pos' = C",
    ] {
        assert!(warns(body).is_empty(), "{body}");
    }
}
