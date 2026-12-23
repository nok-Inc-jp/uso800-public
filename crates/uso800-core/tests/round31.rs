//! Round 31: 静的な check の反例の証人（witness）、表明の前提の空振り（E0353）、`disj` の警告（E0319）。

mod common;

use common::{json_of, result_of};
use uso800_core::result::{SourceInfo, Status, diagnose_check_vacuity};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(src: &str) -> uso800_core::model::Model {
    let l = typeck::load("t.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    l.model.unwrap()
}

// ---- witness ----

const WIT: &str = "sig Mod { dep: set Mod }
pred pyMay[a: Mod, b: Mod] { b in a.dep }
pred allOk[a: Mod] { all b: Mod | pyMay[a, b] }
pred nested { all a: Mod | allOk[a] }
assert ViaPred { nested }
assert Imp { some Mod implies (all a: Mod | all b: Mod | a != b implies pyMay[a, b]) }
assert Neg { not (some a: Mod | no a.dep) }
assert NoQ { no a: Mod | no a.dep }
assert OrForm { (some Mod and all a: Mod | some a.dep) or (all b: Mod | some b.dep) }
assert LetForm { let k = Mod | all a: k | some a.dep }
inst G {
  Mod = `m1 + `m2 + `m3
  dep = `m1 -> `m2
}
check ViaPred for 3 Mod
check Imp for 3 Mod
check Neg for 3 Mod
check NoQ for 3 Mod
check OrForm for 3 Mod
check LetForm for 3 Mod
check ViaPred for inst G
";

#[test]
fn witness_in_pred_calls_nested_quantifiers_and_inst() {
    let model = load(WIT);
    let want: &[(usize, &[&str])] = &[
        (0, &["a", "b"]),
        (1, &["a", "b"]),
        (2, &["a"]),
        (3, &["a"]),
        (4, &["a"]),
        (5, &["a"]),
        (6, &["a", "b"]),
    ];
    for (i, names) in want {
        let v = json_of(&model, "t.uso", WIT, *i);
        assert_eq!(v["status"], "violation", "command {i}");
        let w = v["result"]["violation"]["witness"].as_object().unwrap();
        let got: Vec<&str> = w.keys().map(String::as_str).collect();
        assert_eq!(&got, names, "command {i}: {w:?}");
    }
}

#[test]
fn witness_actually_falsifies_the_assertion() {
    // `Direct` 形の反例では、witness の組が本当に偽にする
    let src = "sig Mod { dep: set Mod }
assert A { all a, b: Mod | a != b implies b in a.dep }
check A for 3 Mod
";
    let model = load(src);
    let v = json_of(&model, "t.uso", src, 0);
    let w = &v["result"]["violation"]["witness"];
    assert_eq!(w.as_object().unwrap().len(), 2);
    assert_ne!(w["a"], w["b"]);
}

// ---- vacuity ----

fn vacuity_of(src: &str, i: usize) -> uso800_core::result::ResultJson {
    let model = load(src);
    let mut r = result_of(&model, "t.uso", src, i);
    diagnose_check_vacuity::<BatSatBackend>(
        &model,
        i,
        &mut r,
        &SourceInfo {
            file: "t.uso",
            text: src,
        },
    );
    r
}

const VAC: &str = "sig Wait { wid: one Int }
enum Pos { A, B }
one sig Run { var pos: one Pos }
init { Run.pos = A }
action go { Run.pos' = B }
pred IdsUnique { some Wait and all disj a: Wait, b: Wait | a.wid != b.wid }
pred Fixed { all disj a, b: Wait | a.wid != b.wid }
assert Vac1 { IdsUnique implies always (Run.pos = A) }
assert Vac2 { always (IdsUnique implies Run.pos = A) }
assert Vac3 { all w: Wait | IdsUnique implies w.wid = 1 }
assert Fine { always (Run.pos = B implies Run.pos != A) }
assert Plain { Run.pos = A }
assert Ok2 { some Wait implies always (Run.pos = A or Run.pos = B) }
check Vac1 for 3 steps, 3 Wait
check Vac2 for 3 steps, 3 Wait
check Vac3 for 3 steps, 3 Wait
check Fine for 3 steps, 3 Wait
check Plain for 3 steps, 3 Wait
check Ok2 for 3 steps, 3 Wait
";

#[test]
fn vacuous_antecedent_is_reported() {
    for i in 0..3 {
        let r = vacuity_of(VAC, i);
        assert_eq!(r.status, Status::Ok, "command {i}");
        let v = r.vacuity.as_ref().unwrap_or_else(|| panic!("command {i}"));
        assert!(v.checked && v.vacuous, "command {i}");
        assert_eq!(v.antecedent, "IdsUnique", "command {i}");
        let d = &r.diagnostics[0];
        assert_eq!(d.code, "E0353", "command {i}");
    }
}

#[test]
fn satisfiable_antecedent_and_other_forms_are_silent() {
    for i in 3..6 {
        let r = vacuity_of(VAC, i);
        assert_eq!(r.status, Status::Ok, "command {i}");
        assert!(r.vacuity.is_none(), "command {i}: {:?}", r.vacuity);
        assert!(r.diagnostics.iter().all(|d| d.code != "E0353"));
    }
}

#[test]
fn violations_are_not_probed() {
    let src = "enum Pos { A, B }
one sig Run { var pos: one Pos }
init { Run.pos = A }
action go { Run.pos' = B }
assert P { Run.pos = A implies always Run.pos = A }
check P for 3 steps
";
    let r = vacuity_of(src, 0);
    assert_eq!(r.status, Status::Violation);
    assert!(r.vacuity.is_none());
}

#[test]
fn unbounded_check_is_skipped_with_a_reason() {
    let src = "enum Pos { A, B }
sig W {}
one sig Run { var pos: one Pos }
init { Run.pos = A }
action go { Run.pos' = B }
assert P { always (some W and no W implies Run.pos = A) }
check P for 3 W, unbounded steps
";
    let r = vacuity_of(src, 0);
    assert_eq!(r.status, Status::Ok);
    let v = r.vacuity.as_ref().expect("飛ばした理由が付く");
    assert!(!v.checked && !v.vacuous);
    assert!(!v.reason.is_empty());
}

// ---- disj ----

#[test]
fn disj_on_a_single_variable_warns() {
    let l = typeck::load(
        "t.uso",
        "sig A { x: one Int }\npred p { all disj a: A, b: A | a.x != b.x }\n",
    );
    let codes: Vec<&str> = l.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["E0319"], "{:?}", l.diagnostics);
    assert!(l.model.is_some());
    // 正しい書き方・単独の `all` には出ない
    for ok in [
        "sig A { x: one Int }\npred p { all disj a, b: A | a.x != b.x }\n",
        "sig A { x: one Int }\npred p { all a: A, b: A | a.x = a.x }\n",
    ] {
        let l = typeck::load("t.uso", ok);
        assert!(l.diagnostics.is_empty(), "{ok}: {:?}", l.diagnostics);
    }
    // 引数・内包の `disj` も同じ
    let l = typeck::load("t.uso", "sig A {}\npred p[disj a: A, b: A] { a = b }\n");
    assert_eq!(
        l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec!["E0319"]
    );
}
