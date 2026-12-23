//! 参照の仕様に対するテスト（Round 26。`uso800_core::against`。grammar.md の 23 章）。
//!
//! - 手で決めた答えの対（`tests/against/*`）: 同じ・弱い・強い・比べられない・時相・`inst`
//! - 食い違いの証拠（反例・例）は、その側の仕様の解として、別の道（`example` に直して解く）で検算する
//! - 名前の解決（E0370・E0371・E0372・E0373）
//! - 変異（種で決まる・型検査を通る・弱いテストが見逃す・強いテストが殺す）

use std::collections::BTreeMap;

use uso800_core::against::{AgainstReport, MAX_MUTANTS, Options, SourceText, mutants, run_against};
use uso800_core::result::{InstanceJson, SourceInfo, TestOutcome, run_all_tests};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn path(rel: &str) -> String {
    format!("{}/tests/against/{rel}", env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn run_texts(
    spec: (&str, &str),
    reference: (&str, &str),
    mutants: usize,
    seed: u64,
) -> AgainstReport {
    run_against::<BatSatBackend>(
        SourceText {
            name: spec.0,
            text: spec.1,
        },
        SourceText {
            name: reference.0,
            text: reference.1,
        },
        &Options { mutants, seed },
    )
}

fn run(spec: &str, reference: &str, mutants: usize, seed: u64) -> AgainstReport {
    let (s, r) = (read(spec), read(reference));
    run_texts((spec, &s), (reference, &r), mutants, seed)
}

/// 名前 → (判定, 向き, 証拠の側)。
type Row = (
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
);

fn rows(r: &AgainstReport) -> BTreeMap<String, (String, Option<String>, Option<String>)> {
    r.tests
        .iter()
        .map(|t| {
            (
                t.name.clone(),
                (
                    t.verdict.to_string(),
                    t.direction.map(str::to_string),
                    t.witness.as_ref().map(|w| w.side.to_string()),
                ),
            )
        })
        .collect()
}

fn assert_rows(r: &AgainstReport, expected: &[Row]) {
    let got = rows(r);
    assert_eq!(got.len(), expected.len(), "{got:#?}");
    for (name, verdict, dir, side) in expected {
        let g = got.get(*name).unwrap_or_else(|| panic!("{name}: {got:#?}"));
        assert_eq!(
            g,
            &(
                verdict.to_string(),
                dir.map(str::to_string),
                side.map(str::to_string)
            ),
            "{name}"
        );
    }
}

const STATIC_REF: &str = "static/reference.uso";

// ---- 手で決めた答えの対 ----

#[test]
fn identical_specs_all_agree() {
    let r = run("static/identical.uso", STATIC_REF, 0, 0);
    assert_eq!(r.status, "ok");
    assert_eq!(r.exit_code(), 0);
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    assert_eq!(r.summary.total, 8);
    assert_eq!(r.summary.agree, 8);
    // 仕様そのものの結果（ownsWithoutReading は不変条件に反するので、仕様でも参照でも不合格で、一致する）
    assert_eq!((r.summary.spec_pass, r.summary.spec_fail), (7, 1));
    for t in &r.tests {
        assert_eq!(
            t.spec.outcome,
            t.reference.as_ref().unwrap().outcome,
            "{}",
            t.name
        );
        assert!(t.witness.is_none() && t.direction.is_none(), "{}", t.name);
    }
    assert!(r.mutation.is_none());
}

#[test]
fn weaker_spec_disagrees_with_witnesses_from_the_spec() {
    let r = run("static/weaker.uso", STATIC_REF, 0, 0);
    assert_eq!(r.exit_code(), 1);
    assert_eq!((r.summary.agree, r.summary.disagree), (5, 3));
    assert_rows(
        &r,
        &[
            (
                "ownerAlwaysReads",
                "disagree",
                Some("spec_allows_more"),
                Some("spec"),
            ),
            ("readWithoutOwning", "agree", None, None),
            ("someoneReadsNothing", "agree", None, None),
            ("manyOwned", "agree", None, None),
            (
                "SomeOwn is sufficient for SomeRead",
                "disagree",
                Some("spec_allows_more"),
                Some("spec"),
            ),
            ("ownerNeedsDoc", "agree", None, None),
            (
                "ownsWithoutReading",
                "disagree",
                Some("spec_allows_more"),
                Some("spec"),
            ),
            ("ownerReads", "agree", None, None),
        ],
    );
}

#[test]
fn stronger_spec_disagrees_with_witnesses_from_the_reference() {
    let r = run("static/stronger.uso", STATIC_REF, 0, 0);
    assert_eq!(r.exit_code(), 1);
    assert_eq!((r.summary.agree, r.summary.disagree), (7, 2));
    assert_rows(
        &r,
        &[
            ("ownerAlwaysReads", "agree", None, None),
            ("readWithoutOwning", "agree", None, None),
            (
                "someoneReadsNothing",
                "disagree",
                Some("spec_allows_less"),
                Some("reference"),
            ),
            ("manyOwned", "agree", None, None),
            (
                "everyoneReadsSomething",
                "disagree",
                Some("spec_allows_less"),
                Some("reference"),
            ),
            ("SomeOwn is sufficient for SomeRead", "agree", None, None),
            ("ownerNeedsDoc", "agree", None, None),
            ("ownsWithoutReading", "agree", None, None),
            ("ownerReads", "agree", None, None),
        ],
    );
}

#[test]
fn incomparable_spec_disagrees_in_both_directions() {
    let r = run("static/incomparable.uso", STATIC_REF, 0, 0);
    assert_eq!(r.exit_code(), 1);
    assert_eq!((r.summary.agree, r.summary.disagree), (4, 4));
    assert_rows(
        &r,
        &[
            (
                "ownerAlwaysReads",
                "disagree",
                Some("spec_allows_more"),
                Some("spec"),
            ),
            ("readWithoutOwning", "agree", None, None),
            ("someoneReadsNothing", "agree", None, None),
            (
                "manyOwned",
                "disagree",
                Some("spec_allows_less"),
                Some("reference"),
            ),
            (
                "SomeOwn is sufficient for SomeRead",
                "disagree",
                Some("spec_allows_more"),
                Some("spec"),
            ),
            ("ownerNeedsDoc", "agree", None, None),
            (
                "ownsWithoutReading",
                "disagree",
                Some("spec_allows_more"),
                Some("spec"),
            ),
            ("ownerReads", "agree", None, None),
        ],
    );
}

#[test]
fn temporal_specs() {
    let same = run("temporal/same.uso", "temporal/reference.uso", 0, 0);
    assert_eq!(
        (same.summary.total, same.summary.agree),
        (6, 6),
        "{:?}",
        same.diagnostics
    );
    assert_eq!(same.exit_code(), 0);

    // remove がない仕様: 「いったん入れて空に戻る」実行を許さない。証拠は参照のトレース
    let r = run("temporal/no_remove.uso", "temporal/reference.uso", 0, 0);
    assert_eq!((r.summary.agree, r.summary.disagree), (5, 1));
    let t = r.tests.iter().find(|t| t.verdict == "disagree").unwrap();
    assert_eq!(t.name, "canEmptyAgain");
    assert_eq!(t.direction, Some("spec_allows_less"));
    let w = t.witness.as_ref().unwrap();
    assert_eq!(w.side, "reference");
    let trace = w.result.trace.as_ref().expect("トレースの証拠");
    assert!(trace.states.len() >= 2);
    // 別の道: 参照にこのテストを足して普通に実行すると、同じく通る（仕様では通らない）
    let reference = read("temporal/reference.uso");
    let probe = format!(
        "{reference}\ntest expect {{ canEmptyAgain: {{ eventually (some Box.items and after no Box.items) }} for 2 but 4 steps is sat }}\n"
    );
    assert!(single_outcome(&probe, "canEmptyAgain"));
    let spec_text = read("temporal/no_remove.uso");
    assert!(!single_outcome(&spec_text, "canEmptyAgain"));

    // init がない仕様: 空で始まらない実行を許す。証拠は仕様のトレース
    let r = run("temporal/no_init.uso", "temporal/reference.uso", 0, 0);
    assert_eq!((r.summary.agree, r.summary.disagree), (5, 1));
    let t = r.tests.iter().find(|t| t.verdict == "disagree").unwrap();
    assert_eq!(t.name, "startsEmpty");
    assert_eq!(t.direction, Some("spec_allows_more"));
    let w = t.witness.as_ref().unwrap();
    assert_eq!(w.side, "spec");
    let first = &w.result.trace.as_ref().unwrap().states[0];
    assert!(
        first
            .relations
            .as_ref()
            .is_some_and(|rs| rs.iter().any(|x| !x.tuples.is_empty())),
        "状態 0 で Box が何か持っている証拠のはず"
    );
}

/// ソースの中の名前 `name` のテストが通るか。
fn single_outcome(src: &str, name: &str) -> bool {
    let l = typeck::load("probe.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    let m = l.model.unwrap();
    let es = run_all_tests::<BatSatBackend>(
        &m,
        &SourceInfo {
            file: "probe.uso",
            text: src,
        },
    );
    es.iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name}"))
        .outcome
        == TestOutcome::Pass
}

#[test]
fn inst_scopes_on_tests() {
    // 仕様にだけある inst Full は持ち込む。参照にもある inst Two は、参照の定義を使う
    let r = run("inst/spec.uso", "inst/reference.uso", 0, 0);
    assert_eq!(r.status, "ok", "{:?}", r.diagnostics);
    assert_rows(
        &r,
        &[
            (
                "threeReads",
                "disagree",
                Some("spec_allows_more"),
                Some("spec"),
            ),
            ("twoReads", "agree", None, None),
            ("noMoreThanThree", "agree", None, None),
        ],
    );
    let t = &r.tests[0];
    let bounds = t.spec.bounds.as_ref().unwrap();
    assert_eq!(bounds.inst.as_ref().map(|i| i.name.as_str()), Some("Full"));
    // 参照では、inst Full の境界が不変条件に反するので、通らない（UNSAT）
    assert_eq!(t.reference.as_ref().unwrap().outcome, TestOutcome::Fail);
}

// ---- 証拠を別の道で検算する ----

/// 解（`instance`）を `example` に直して、`side` の仕様の上で `body` を満たすかを解く。
/// 仕様を見つけた解き方とは別の道（代入で境界をすべて決めて解く）。
fn holds_on(side: &str, sigs: &[&str], inst: &InstanceJson, body: &str) -> bool {
    let id_label: BTreeMap<&str, &str> = inst
        .atoms
        .iter()
        .map(|a| (a.id.as_str(), a.label.as_str()))
        .collect();
    let mut assigns = Vec::new();
    for s in sigs {
        let atoms: Vec<String> = inst
            .atoms
            .iter()
            .filter(|a| a.sig == *s)
            .map(|a| format!("`{}", a.label))
            .collect();
        assigns.push(format!(
            "  {s} = {}",
            if atoms.is_empty() {
                "none".to_string()
            } else {
                atoms.join(" + ")
            }
        ));
    }
    for r in &inst.relations {
        let rows: Vec<String> = r
            .tuples
            .iter()
            .map(|t| {
                t.iter()
                    .map(|id| format!("`{}", id_label[id.as_str()]))
                    .collect::<Vec<_>>()
                    .join(" -> ")
            })
            .collect();
        let none = vec!["none"; r.arity].join(" -> ");
        assigns.push(format!(
            "  {} = {}",
            r.name,
            if rows.is_empty() {
                none
            } else {
                rows.join(" + ")
            }
        ));
    }
    let src = format!(
        "{side}\nexample witness_check is {{ {body} }} for {{\n{}\n}}\n",
        assigns.join("\n")
    );
    single_outcome(&src, "witness_check")
}

#[test]
fn witnesses_are_instances_of_the_side_that_claims_them() {
    let reference = read(STATIC_REF);
    let sigs = ["Doc", "User"];
    // (仕様のファイル, テスト名, 証拠が満たす式, 証拠を持つ側)
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "static/weaker.uso",
            "ownerAlwaysReads",
            "some u: User, d: Doc | isOwner[u, d] and not canRead[u, d]",
            "spec",
        ),
        (
            "static/weaker.uso",
            "SomeOwn is sufficient for SomeRead",
            "SomeOwn and not SomeRead",
            "spec",
        ),
        (
            "static/weaker.uso",
            "ownsWithoutReading",
            "some u: User | not (u.owns in u.reads)",
            "spec",
        ),
        (
            "static/stronger.uso",
            "someoneReadsNothing",
            "some u: User | no u.reads",
            "reference",
        ),
        (
            "static/stronger.uso",
            "everyoneReadsSomething",
            "some u: User | no u.reads",
            "reference",
        ),
        (
            "static/incomparable.uso",
            "manyOwned",
            "some u: User | #u.owns > 1",
            "reference",
        ),
        (
            "static/incomparable.uso",
            "ownerAlwaysReads",
            "some u: User, d: Doc | isOwner[u, d] and not canRead[u, d]",
            "spec",
        ),
    ];
    let mut checked = 0;
    for (spec_file, name, body, side) in cases {
        let spec_text = read(spec_file);
        let r = run_texts((spec_file, &spec_text), (STATIC_REF, &reference), 0, 0);
        let t = r.tests.iter().find(|t| t.name == *name).unwrap();
        assert_eq!(t.verdict, "disagree", "{spec_file} {name}");
        let w = t
            .witness
            .as_ref()
            .unwrap_or_else(|| panic!("{name}: 証拠がない"));
        assert_eq!(w.side, *side, "{name}");
        let inst = w.result.instance.as_ref().expect("インスタンス");
        let (mine, other) = if *side == "spec" {
            (&spec_text, &reference)
        } else {
            (&reference, &spec_text)
        };
        assert!(
            holds_on(mine, &sigs, inst, body),
            "{spec_file} {name}: 証拠が{side}の解でない"
        );
        // 食い違いなので、もう一方の仕様では、同じ解が不変条件・式のどちらかで通らない
        assert!(
            !holds_on(other, &sigs, inst, body),
            "{spec_file} {name}: 証拠がもう一方の仕様でも通ってしまう"
        );
        checked += 1;
    }
    assert_eq!(checked, cases.len());
}

// ---- 名前の解決 ----

#[test]
fn name_resolution_errors_and_codes() {
    let r = run("names.uso", "names_reference.uso", 0, 0);
    assert_eq!(r.status, "ok", "{:?}", r.diagnostics);
    assert_eq!(r.exit_code(), 2, "参照で実行できないテストがある");
    let codes = |name: &str| -> Vec<String> {
        r.tests
            .iter()
            .find(|t| t.name == name)
            .unwrap()
            .diagnostics
            .iter()
            .map(|d| d.code.clone())
            .collect()
    };
    let verdict = |name: &str| r.tests.iter().find(|t| t.name == name).unwrap().verdict;
    // 参照にある名前だけ・仕様にだけある補助（持ち込める）
    assert_eq!(verdict("fine"), "agree");
    assert_eq!(verdict("usesHelper"), "agree");
    // 参照にないフィールド・参照にないフィールドを使う補助・参照にない sig（スコープ）→ E0370
    for n in ["usesMissingField", "usesMissingHelper", "missingScopeSig"] {
        assert_eq!(verdict(n), "unresolved", "{n}");
        assert_eq!(codes(n), vec!["E0370"], "{n}");
        assert!(
            r.tests
                .iter()
                .find(|t| t.name == n)
                .unwrap()
                .reference
                .is_none()
        );
    }
    // 引数の数が違う → E0371（error。そのテストだけ実行できない）
    assert_eq!(verdict("wrongArity"), "unresolved");
    assert_eq!(codes("wrongArity"), vec!["E0371"]);
    assert_eq!(verdict("assert_2"), "unresolved");
    assert_eq!(codes("assert_2"), vec!["E0371"]);
    // 引数の型の書き方が違う（数は同じ）→ E0371 の警告。参照の宣言で解く（ここでは結果が食い違う）
    let t = r.tests.iter().find(|t| t.name == "wrongTypes").unwrap();
    assert_eq!(codes("wrongTypes"), vec!["E0371"]);
    assert_eq!(t.diagnostics[0].severity, uso800_syntax::Severity::Warning);
    assert!(t.diagnostics[0].message.contains("about"));
    assert_eq!(t.verdict, "disagree");
    // 診断の位置は仕様のファイルの行・桁（テストの行）
    let d = &r
        .tests
        .iter()
        .find(|t| t.name == "usesMissingField")
        .unwrap()
        .diagnostics[0];
    assert_eq!(d.span.file, "names.uso");
    assert_eq!(d.span.line, 21);
    // 同じテストブロックの、通るものは巻き込まれない
    assert_eq!(r.summary.unresolved, 5);
    assert_eq!(r.summary.agree, 3);
    assert_eq!(r.summary.disagree, 1);
}

#[test]
fn broken_spec_or_reference_is_reported_not_panicked() {
    let good = read(STATIC_REF);
    // 仕様が読めない
    let r = run_texts(("bad.uso", "sig A {\n"), ("ref.uso", &good), 0, 0);
    assert_eq!(r.status, "spec_error");
    assert_eq!(r.exit_code(), 2);
    assert!(!r.diagnostics.is_empty());
    assert!(r.diagnostics.iter().all(|d| d.span.file == "bad.uso"));
    // 参照が読めない: E0372 のあとに、参照の診断
    let r = run_texts(
        (
            "spec.uso",
            "sig A {}\ntest expect { t: { some A } for 2 is sat }\n",
        ),
        ("ref.uso", "sig A { f: Missing }\n"),
        0,
        0,
    );
    assert_eq!(r.status, "reference_error");
    assert_eq!(r.exit_code(), 2);
    assert_eq!(r.diagnostics[0].code, "E0372");
    assert!(r.diagnostics.len() >= 2);
    assert!(r.diagnostics[1..].iter().all(|d| d.span.file == "ref.uso"));
}

#[test]
fn spec_without_tests_warns_e0373() {
    let good = read(STATIC_REF);
    let r = run_texts(("spec.uso", &good), ("ref.uso", &good), 0, 0);
    assert_eq!(r.status, "ok");
    assert_eq!(r.summary.total, 0);
    assert_eq!(r.diagnostics.len(), 1);
    assert_eq!(r.diagnostics[0].code, "E0373");
    assert_eq!(r.exit_code(), 0);
}

#[test]
fn reference_tests_are_not_run_and_do_not_disturb() {
    // 参照が自分のテストを持っていても、仕様のテストだけを比べる（参照の `example` や `test suite` は空白にして外す）
    let spec = read("static/identical.uso");
    let reference = read("static/identical.uso");
    let r = run_texts(("spec.uso", &spec), ("ref.uso", &reference), 0, 0);
    assert_eq!(r.summary.total, 8);
    assert_eq!(r.summary.agree, 8);
}

#[test]
fn suite_membership_and_relation_names_are_kept() {
    let spec = "\
sig A { x: set A }
pred Some { some A }
pred Has { some x }
test suite for Some {
  assert Has is sufficient for Some for 3
  test expect { t1: { some A } for 3 is sat }
}
";
    let reference = "sig A { x: set A }\npred Some { some A }\npred Has { some x }\n";
    let r = run_texts(("s.uso", spec), ("r.uso", reference), 0, 0);
    assert_eq!(r.summary.agree, 2, "{:?}", r.tests);
    assert!(r.tests.iter().all(|t| t.suite.as_deref() == Some("Some")));
    assert_eq!(
        r.tests
            .iter()
            .find(|t| t.relation.is_some())
            .unwrap()
            .relation,
        Some("sufficient")
    );
}

// ---- 時間の上限 ----

#[test]
fn timeout_makes_tests_inconclusive_on_both_sides() {
    let t = read("timeout.uso");
    let _g = uso800_core::sat::set_time_limit(Some(0.2));
    let r = run_texts(("timeout.uso", &t), ("timeout.uso", &t), 0, 0);
    drop(_g);
    assert_eq!(r.summary.total, 1);
    assert_eq!(r.summary.inconclusive, 1, "{:?}", r.tests[0]);
    assert_eq!(r.tests[0].verdict, "inconclusive");
    assert!(r.tests[0].witness.is_none());
    assert_eq!(r.exit_code(), 3);
}

// ---- 変異 ----

fn blank_reference() -> (String, uso800_syntax::ast::File, uso800_syntax::LineIndex) {
    let text = read("mut/reference.uso");
    let l = typeck::load("mut/reference.uso", &text);
    assert!(!l.has_errors());
    (text, l.parsed.file.clone(), l.parsed.line_index.clone())
}

#[test]
fn mutants_are_deterministic_for_the_same_seed() {
    let a = run("mut/strong.uso", "mut/reference.uso", 6, 7);
    let b = run("mut/strong.uso", "mut/reference.uso", 6, 7);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
    let m = a.mutation.as_ref().unwrap();
    assert_eq!(m.tested, 6);
    assert_eq!(m.seed, 7);
    // 並びは文書の順（id は 1 から、位置は増える）
    let positions: Vec<(usize, usize)> = m.mutants.iter().map(|x| (x.line, x.col)).collect();
    let mut sorted = positions.clone();
    sorted.sort();
    assert_eq!(positions, sorted);
    assert_eq!(
        m.mutants.iter().map(|x| x.id).collect::<Vec<_>>(),
        (1..=6).collect::<Vec<_>>()
    );
    // 種が違えば、選ばれる変異も違う（15 個の候補から 6 個）
    let mut distinct = std::collections::BTreeSet::new();
    for seed in 0..8 {
        let r = run("mut/strong.uso", "mut/reference.uso", 6, seed);
        let key: Vec<String> = r
            .mutation
            .unwrap()
            .mutants
            .iter()
            .map(|x| x.description.clone())
            .collect();
        distinct.insert(key);
    }
    assert!(distinct.len() >= 3, "種で選び方が変わらない: {distinct:?}");
}

#[test]
fn every_reported_mutant_type_checks() {
    let (text, file, index) = blank_reference();
    let sites = mutants::candidates(&text, &file);
    assert!(sites.len() >= 15, "{}", sites.len());
    let r = run("mut/weak.uso", "mut/reference.uso", MAX_MUTANTS, 3);
    let m = r.mutation.unwrap();
    assert_eq!(m.candidates, sites.len());
    assert!(m.tested + m.invalid <= sites.len());
    assert!(m.tested >= 10);
    for x in &m.mutants {
        let site = sites
            .iter()
            .find(|s| {
                index.position(s.start) == (x.line, x.col)
                    && s.replacement == x.replacement
                    && s.operator == x.operator
            })
            .unwrap_or_else(|| panic!("候補にない変異 {x:?}"));
        let mutated = mutants::apply(&text, site);
        let l = typeck::load("m.uso", &mutated);
        assert!(!l.has_errors(), "{}: {:?}", x.description, l.diagnostics);
        assert_ne!(mutated, text);
    }
    // 候補は、文書の順で、重複がない
    let mut keys: Vec<_> = sites
        .iter()
        .map(|s| (s.start, s.end, s.replacement.clone()))
        .collect();
    let n = keys.len();
    keys.dedup();
    assert_eq!(keys.len(), n);
}

#[test]
fn weak_suite_leaves_mutants_alive_and_strong_suite_kills_them() {
    let weak = run("mut/weak.uso", "mut/reference.uso", MAX_MUTANTS, 0);
    let wm = weak.mutation.unwrap();
    assert_eq!(wm.baseline_tests, 1);
    assert_eq!(wm.killed, 0, "弱いテストは何も殺さないはず");
    assert_eq!(wm.survived, wm.tested);
    let alive = |m: &uso800_core::against::MutationJson, kind: &str, name: &str, op: &str| {
        m.mutants
            .iter()
            .find(|x| x.decl_kind == kind && x.decl_name == name && x.operator == op)
            .unwrap_or_else(|| panic!("{kind} {name} {op}"))
            .clone()
    };
    // 不変条件を丸ごと落とす変異は、弱いテストでは見逃される
    for name in ["OwnersCanRead", "NoSelfBoss"] {
        let x = alive(&wm, "invariant", name, "drop_conjunct");
        assert_eq!(x.status, "survived");
        assert_eq!(x.note, Some("not_killed_may_be_equivalent"));
    }

    let strong = run("mut/strong.uso", "mut/reference.uso", MAX_MUTANTS, 0);
    let sm = strong.mutation.unwrap();
    assert_eq!(sm.tested, wm.tested);
    assert_eq!(sm.baseline_tests, 15);
    for name in ["OwnersCanRead", "NoSelfBoss"] {
        let x = alive(&sm, "invariant", name, "drop_conjunct");
        assert_eq!(x.status, "killed", "{name}");
        assert!(x.killed_by.is_some());
    }
    // 生き残るのは、意味が変わらない変異だけ: `boss` は `lone` なので `u = u.boss` と `u in u.boss` は同じ
    let survivors: Vec<_> = sm
        .mutants
        .iter()
        .filter(|x| x.status == "survived")
        .collect();
    assert_eq!(survivors.len(), 1, "{survivors:#?}");
    assert_eq!(survivors[0].decl_name, "NoSelfBoss");
    assert_eq!(survivors[0].operator, "swap_comparison");
    assert_eq!(survivors[0].replacement, "in");
    assert_eq!(sm.killed, sm.tested - 1);
    assert!((sm.score.unwrap() - (sm.killed as f64 / sm.tested as f64)).abs() < 1e-9);
}

#[test]
fn mutants_requested_fewer_than_candidates_are_capped() {
    let r = run("mut/strong.uso", "mut/reference.uso", 4, 1);
    let m = r.mutation.unwrap();
    assert_eq!((m.requested, m.tested), (4, 4));
    assert!(m.candidates > 4);
}

#[test]
fn mutation_needs_a_passing_baseline_and_a_mutable_reference() {
    // 参照で合格するテストがない → E0374（変異は試さない）
    let spec = "sig A {}\ninvariant I { some A }\ntest expect { t: { no A } for 2 is sat }\n";
    let r = run_texts(("s.uso", spec), ("r.uso", spec), 5, 0);
    let m = r.mutation.unwrap();
    assert_eq!(m.tested, 0);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "E0374"),
        "{:?}",
        r.diagnostics
    );
    // 変異できる所がない参照 → E0375
    let spec = "sig A {}\ntest expect { t: { no A } for 2 is sat }\n";
    let r = run_texts(("s.uso", spec), ("r.uso", "sig A {}\n"), 5, 0);
    let m = r.mutation.unwrap();
    assert_eq!((m.candidates, m.tested), (0, 0));
    assert!(
        r.diagnostics.iter().any(|d| d.code == "E0375"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn json_shape_is_stable() {
    let r = run("static/weaker.uso", STATIC_REF, 0, 0);
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["status"], "ok");
    assert_eq!(v["schema_version"], "0.1");
    assert_eq!(v["summary"]["disagree"], 3);
    let t = v["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "ownerAlwaysReads")
        .unwrap();
    assert_eq!(t["verdict"], "disagree");
    assert_eq!(t["direction"], "spec_allows_more");
    assert_eq!(t["spec"]["outcome"], "fail");
    assert_eq!(t["reference"]["outcome"], "pass");
    assert_eq!(t["witness"]["side"], "spec");
    assert!(t["witness"]["result"]["instance"]["atoms"].is_array());
    assert!(t["spec"]["bounds"]["scopes"].is_object());
    // 一致したテストに証拠・向きはない
    let ok = v["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "manyOwned")
        .unwrap();
    assert!(ok.get("witness").is_none() && ok.get("direction").is_none());
}
