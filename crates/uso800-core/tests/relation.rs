//! 性質の関係（`assert P is sufficient for Q` など）・`test suite`・`checked`（Round 19）。
//!
//! - 題材（`tests/relation/*.uso`）の判定が、手で決めた答えと合う
//! - 突き合わせ: `sufficient` は `check { P implies Q }`、`necessary` は `check { Q implies P }`、
//!   `consistent`・`inconsistent` は `run { P and Q }` の答えと一致する（乱数で作った多数の小さな仕様。静的・時相）
//! - 反例・例は評価器で検算する

use uso800_core::eval::Evaluator;
use uso800_core::model::Model;
use uso800_core::result::{SourceInfo, Status, TestEntryJson, TestOutcome, run_all_tests};
use uso800_core::run::{OutcomeKind, prepare_command, prepare_test};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> (Model, Vec<uso800_syntax::Diagnostic>) {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    (l.model.unwrap(), l.diagnostics)
}

fn fixture(name: &str) -> (String, String) {
    let path = format!("{}/tests/relation/{name}", env!("CARGO_MANIFEST_DIR"));
    (name.to_string(), std::fs::read_to_string(path).unwrap())
}

fn entries(model: &Model, name: &str, src: &str) -> Vec<TestEntryJson> {
    run_all_tests::<BatSatBackend>(
        model,
        &SourceInfo {
            file: name,
            text: src,
        },
    )
}

fn verdicts(es: &[TestEntryJson]) -> Vec<&'static str> {
    es.iter()
        .filter_map(|e| e.relation.as_ref().map(|r| r.verdict))
        .collect()
}

fn expected(src: &str) -> Vec<String> {
    let line = src
        .lines()
        .find_map(|l| l.strip_prefix("// expect:"))
        .unwrap();
    line.split(',').map(|s| s.trim().to_string()).collect()
}

#[test]
fn fixtures_match_hand_written_answers() {
    for f in ["basic.uso", "temporal.uso"] {
        let (name, src) = fixture(f);
        let (model, _) = load(&name, &src);
        let es = entries(&model, &name, &src);
        assert_eq!(verdicts(&es), expected(&src), "{f}");
    }
}

#[test]
fn counterexamples_and_examples_are_verified_by_evaluator() {
    let (name, src) = fixture("basic.uso");
    let (model, _) = load(&name, &src);
    let mut checked = 0;
    for (i, t) in model.tests.iter().enumerate() {
        let p = prepare_test(&model, i).unwrap();
        let o = p.solve(&mut BatSatBackend::new());
        let OutcomeKind::Sat(solved) = &o.kind else {
            continue;
        };
        let mut ev = Evaluator::new(&model, &solved.instance);
        for f in &model.facts {
            assert!(ev.eval_bool(&f.body).unwrap());
        }
        assert_eq!(ev.check_structure(p.bounds().unwrap()).unwrap(), None);
        let truth = ev.eval_bool(&t.body).unwrap();
        // theorem 系（sufficient・necessary）の Sat は本体が偽の反例、sat 系（consistent）の Sat は本体が真の例
        let negated = matches!(t.expect, uso800_core::model::Expectation::Theorem);
        assert_eq!(truth, !negated, "{}", t.name);
        checked += 1;
    }
    assert!(checked >= 4, "{checked}");
}

#[test]
fn vacuity_is_diagnosed() {
    let (name, src) = fixture("basic.uso");
    let (model, _) = load(&name, &src);
    let es = entries(&model, &name, &src);
    let v = es
        .iter()
        .find(|e| e.relation.as_ref().is_some_and(|r| r.verdict == "vacuous"))
        .unwrap();
    let r = v.relation.as_ref().unwrap();
    assert_eq!(r.p_satisfiable, Some(false));
    assert_eq!(r.q_satisfiable, Some(true));
    assert!(v.diagnostics.iter().any(|d| d.code == "E0352"));
    assert_eq!(v.outcome, TestOutcome::Fail);
    // 空振りでない十分条件には警告がない
    let ok = es
        .iter()
        .find(|e| e.name.contains("HasEdge is sufficient"))
        .unwrap();
    assert!(ok.diagnostics.iter().all(|d| d.code != "E0352"));
}

#[test]
fn vacuous_sufficient_is_warned() {
    let src = "sig A {}\nassert { some A and no A } is sufficient for { some A } for 2\n";
    let (model, _) = load("v.uso", src);
    let es = entries(&model, "v.uso", src);
    let r = es[0].relation.as_ref().unwrap();
    assert_eq!(r.verdict, "holds");
    assert_eq!(r.p_satisfiable, Some(false));
    assert!(es[0].diagnostics.iter().any(|d| d.code == "E0352"));
}

#[test]
fn suite_checked_and_warnings() {
    let (name, src) = fixture("suite.uso");
    let (model, diags) = load(&name, &src);
    let es = entries(&model, &name, &src);
    assert!(es.iter().all(|e| e.outcome == TestOutcome::Pass));
    assert!(es.iter().all(|e| e.suite.as_deref() == Some("Used")));
    let suites = uso800_core::result::summarize_suites(&es);
    assert_eq!(suites.len(), 1);
    assert_eq!(
        (suites[0].pass, suites[0].fail, suites[0].tests.len()),
        (7, 0, 7)
    );
    // t2 は `is checked`（theorem の別名）
    let t2 = es.iter().find(|e| e.name == "t2").unwrap();
    assert_eq!(t2.expect, "theorem");
    // 述語 Used が出てこない example e2 と t3 に E0350、使われていない述語 Unused に E0351
    let names: Vec<String> = diags
        .iter()
        .filter(|d| d.code == "E0350")
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().any(|m| m.contains("e2")));
    assert!(names.iter().any(|m| m.contains("t3")));
    let unused: Vec<_> = diags.iter().filter(|d| d.code == "E0351").collect();
    assert_eq!(unused.len(), 1);
    assert!(unused[0].message.contains("Unused"));
}

#[test]
fn errors_are_reported() {
    // 未知の述語・型が合わない
    let l = typeck::load("e.uso", "sig A {}\ntest suite for Nope { }\n");
    assert!(l.diagnostics.iter().any(|d| d.code == "E0303"));
    let l = typeck::load("e.uso", "sig A {}\nassert #A is sufficient for some A\n");
    assert!(l.has_errors());
    // 構文: 関係の語が違う・for/with が足りない
    for bad in [
        "sig A {}\nassert some A is helpful for some A\n",
        "sig A {}\nassert some A is sufficient some A\n",
        "sig A {}\nassert some A is consistent for some A\n",
        "sig A {}\ntest suite for X { assert Foo { some A } }\n",
    ] {
        let l = typeck::load("e.uso", bad);
        assert!(l.has_errors(), "{bad}");
    }
}

// ---- 乱数での突き合わせ ----

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a>(&mut self, v: &'a [&'a str]) -> &'a str {
        v[(self.next() % v.len() as u64) as usize]
    }
}

fn formula(r: &mut Rng, atoms: &[&str], depth: usize) -> String {
    if depth == 0 || r.next().is_multiple_of(3) {
        return format!("({})", r.pick(atoms));
    }
    let a = formula(r, atoms, depth - 1);
    match r.next() % 4 {
        0 => format!("(not {a})"),
        1 => format!("({a} and {})", formula(r, atoms, depth - 1)),
        2 => format!("({a} or {})", formula(r, atoms, depth - 1)),
        _ => format!("({a} implies {})", formula(r, atoms, depth - 1)),
    }
}

/// 関係のテストと手で書いた `check`・`run` を同じ仕様に並べて、答えを比べる。
fn cross_check(header: &str, atoms: &[&str], scope: &str, seed: u64, n: usize) -> usize {
    let mut r = Rng(seed);
    let mut asserts = String::new();
    let mut manual = String::new();
    let mut kinds = Vec::new();
    for _ in 0..n {
        let p = formula(&mut r, atoms, 2);
        let q = formula(&mut r, atoms, 2);
        let (rel, cmd) = match r.next() % 4 {
            0 => ("sufficient for", format!("check {{ {p} implies {q} }}")),
            1 => ("necessary for", format!("check {{ {q} implies {p} }}")),
            2 => ("consistent with", format!("run {{ {p} and {q} }}")),
            _ => ("inconsistent with", format!("run {{ {p} and {q} }}")),
        };
        asserts.push_str(&format!("assert {p} is {rel} {q} {scope}\n"));
        manual.push_str(&format!("{cmd} {scope}\n"));
        kinds.push(rel);
    }
    let src = format!("{header}\n{asserts}{manual}");
    let (model, _) = load("gen.uso", &src);
    assert_eq!(model.tests.len(), n);
    assert_eq!(model.commands.len(), n);
    let es = entries(&model, "gen.uso", &src);
    for (i, rel) in kinds.iter().enumerate() {
        let p = prepare_command(&model, i).unwrap();
        let o = p.solve(&mut BatSatBackend::new());
        let found = matches!(o.kind, OutcomeKind::Sat(_));
        let e = &es[i];
        assert_ne!(e.outcome, TestOutcome::Skipped, "{src}");
        let r = e.relation.as_ref().unwrap();
        let expect_pass = match *rel {
            // check は反例なし（unsat）で通る
            "sufficient for" | "necessary for" => !found,
            "consistent with" => found,
            _ => !found,
        };
        assert_eq!(
            e.outcome == TestOutcome::Pass,
            expect_pass,
            "{rel} #{i}\n{src}"
        );
        // 判定の語も合う
        let verdict_ok = match (*rel, found) {
            ("sufficient for" | "necessary for", false) => r.verdict == "holds",
            ("sufficient for" | "necessary for", true) => r.verdict == "counterexample",
            ("consistent with", true) => r.verdict == "consistent",
            ("consistent with", false) => r.verdict == "vacuous",
            (_, false) => r.verdict == "inconsistent",
            (_, true) => r.verdict == "consistent",
        };
        assert!(verdict_ok, "{rel} #{i} {}\n{src}", r.verdict);
        if e.status == Status::Violation || e.status == Status::Sat {
            assert!(e.result.is_some(), "{rel} #{i}: 反例・例がない");
        }
    }
    n
}

#[test]
fn static_cross_check_with_check_and_run() {
    let header = "sig A { f: set A, g: set A }";
    let atoms = [
        "some A",
        "no f",
        "some g",
        "f in g",
        "g in f",
        "all a: A | some a.f",
        "some a: A | no a.g",
        "f = g",
        "no f & g",
        "one A",
        "lone g",
        "all a: A | a in a.f",
    ];
    let mut total = 0;
    for seed in 1..=4u64 {
        total += cross_check(header, &atoms, "for 3", 0x9E37_79B9_7F4A_7C15 ^ seed, 40);
    }
    assert_eq!(total, 160);
}

#[test]
fn temporal_cross_check_with_check_and_run() {
    let header = "sig S {}\none sig Box { var v: set S }\ninit { no Box.v }\naction add[s: S] {\n  not (s in Box.v)\n  Box.v' = Box.v + s\n}\n";
    let atoms = [
        "some Box.v",
        "no Box.v",
        "always no Box.v",
        "eventually some Box.v",
        "always (some Box.v implies after some Box.v)",
        "after some Box.v",
        "eventually always some Box.v",
        "always (one Box.v implies eventually some S)",
        "all s: S | eventually s in Box.v",
        "lone Box.v",
    ];
    let mut total = 0;
    for seed in 1..=3u64 {
        total += cross_check(
            header,
            &atoms,
            "for 2 but 4 steps",
            0xD1B5_4A32_D192_ED03 ^ seed,
            20,
        );
    }
    assert_eq!(total, 60);
}
