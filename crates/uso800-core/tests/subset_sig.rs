//! Round 16: 部分集合 sig（S04）・`disj` のフィールド（S08）・`+` の中の矢印の多重度（S07）のテスト。
//!
//! - 回路と評価器の差分（自由な入力のすべての割り当てで一致）
//! - 解の数: 数学で決まる小さな題材で、対称性の除去を切った解の数が合う（総当たりの数え上げとも突き合わせる）
//! - 対称性の除去の有効・無効で SAT / UNSAT が変わらない
//! - 反例は評価器で検算される（結果の自己検査。`internal_error` にならない）

use std::collections::BTreeSet;

use uso800_core::model::Model;
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

const MAX_INPUTS: usize = 17;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn with_symmetry(model: &Model, on: bool) -> Model {
    let mut m = model.clone();
    m.options.symmetry = on;
    m
}

/// 回路と評価器の比較（`tests/differential.rs` の `brute` と同じ）。
fn brute(name: &str, src: &str) {
    let model = load(name, src);
    assert!(!model.commands.is_empty(), "{name}: コマンドがありません");
    let plain = with_symmetry(&model, false);
    for i in 0..model.commands.len() {
        let p = prepare_command(&plain, i).unwrap();
        assert!(p.unsupported().is_none(), "{name}#{i}: 未対応");
        let n = p.num_inputs();
        assert!(n <= MAX_INPUTS, "{name}#{i}: 入力が {n} 個で多すぎます");
        let mut any = false;
        let mut assign = vec![false; n];
        for mask in 0u64..(1u64 << n) {
            for (b, a) in assign.iter_mut().enumerate() {
                *a = (mask >> b) & 1 == 1;
            }
            let (root, inst, sk) = p.eval_under(&assign).unwrap();
            let verdict = p.verify(&inst, &sk).unwrap();
            assert_eq!(
                root, verdict.ok,
                "{name}#{i}: 割り当て {mask:#b} で食い違い（回路 {root}、評価器 {}: {})",
                verdict.ok, verdict.reason
            );
            any |= root;
        }
        let with_sym = prepare_command(&model, i).unwrap();
        for (label, q) in [("除去なし", &p), ("除去あり", &with_sym)] {
            let mut backend = BatSatBackend::new();
            let o = q.solve(&mut backend);
            match o.kind {
                OutcomeKind::Sat(_) => {
                    assert!(any, "{name}#{i}（{label}）: SAT なのに全探索は UNSAT")
                }
                OutcomeKind::Unsat => {
                    assert!(!any, "{name}#{i}（{label}）: UNSAT なのに全探索は SAT")
                }
                other => panic!("{name}#{i}（{label}）: 予期しない結果 {other:?}"),
            }
        }
    }
}

#[test]
fn subset_sigs_circuit_matches_evaluator() {
    brute(
        "subset_union",
        "sig A {}
         sig C {}
         sig B in A + C {}
         run { some B and some A - B } for 2
         check { B in A + C } for 2
         check { B in A } for 2",
    );
    brute(
        "subset_overlap",
        "sig A {}
         sig D in A {}
         sig E in A {}
         run { some D & E } for 3
         check { no (D & E) } for 2
         run { some D - E and some E - D } for 3",
    );
    brute(
        "subset_mult",
        "sig A {}
         one sig O in A {}
         lone sig L in A {}
         some sig S in A {}
         run { some L and no (O & S) } for 2
         check { O + L + S in A } for 2
         check { one O and some S } for 3",
    );
    brute(
        "subset_nested",
        "sig A {}
         sig B in A {}
         sig C in B {}
         run { some C and some A - B } for 3
         check { C in A } for 3",
    );
    brute(
        "subset_hier",
        "abstract sig R {}
         sig S extends R {}
         sig T extends R {}
         sig H in R { f: set R }
         run { some H.f and some H & S and some R - H } for 2
         check { all r: R - H | no r.f } for 2
         check { H.f in R } for 2",
    );
}

#[test]
fn disj_fields_circuit_matches_evaluator() {
    brute(
        "disj_within",
        "sig B {}
         sig A { disj f, g: set B }
         run { some A } for 2
         check { all a: A | no (a.f & a.g) } for 2
         run { some a: A | some a.f and some a.g } for 2",
    );
    brute(
        "disj_one",
        "sig B {}
         sig A { disj f, g: B }
         run { some A } for 2
         run { some A } for 3 but 1 B
         check { all a: A | a.f != a.g } for 2",
    );
    brute(
        "disj_across",
        "sig B {}
         sig A { f: disj set B }
         run { some disj a, b: A | some a.f and some b.f } for 2
         check { all disj a, b: A | no (a.f & b.f) } for 2
         run { some disj a, b: A | some (a.f & b.f) } for 2",
    );
    brute(
        "disj_across_one",
        "sig B {}
         sig A { f: disj one B }
         run { some disj a, b: A | some a } for 2
         run { some disj a, b: A | some a } for 3 but 1 B
         check { all disj a, b: A | a.f != b.f } for 2",
    );
    brute(
        "disj_subset_owner",
        "sig B {}
         sig A {}
         sig H in A { disj f, g: set B, k: disj set B }
         run { some H } for 2 but 1 B
         check { all h: H | no (h.f & h.g) } for 2 but 1 B
         check { all disj x, y: H | no (x.k & y.k) } for 2 but 1 B",
    );
}

#[test]
fn union_arrow_multiplicities_circuit_matches_evaluator() {
    brute(
        "union_arrow",
        "sig A {}
         sig B {}
         sig C {}
         sig D {}
         sig S { f: set A -> one B + C lone -> D }
         run { some S } for exactly 1 S, exactly 2 A, exactly 1 B, exactly 2 C, exactly 1 D
         check { all s: S | all a: A | one (a >> s.f) & B } for exactly 1 S, exactly 2 A, exactly 1 B, exactly 2 C, exactly 1 D
         check { all s: S | all d: D | lone (s.f >> d) & C } for exactly 1 S, exactly 2 A, exactly 1 B, exactly 2 C, exactly 1 D",
    );
    // 和の項が重なる（同じ A × B）ときは、両方の多重度が同じ組に課される
    brute(
        "union_arrow_overlap",
        "sig A {}
         sig B {}
         sig S { f: set A -> one B + A lone -> B }
         run { some S } for exactly 1 S, exactly 2 A, exactly 2 B
         check { all s: S | all a: A | one a >> s.f } for exactly 1 S, exactly 2 A, exactly 2 B
         check { all s: S | all b: B | lone s.f >> b } for exactly 1 S, exactly 2 A, exactly 2 B",
    );
    // 3 つの項（`+` の入れ子）
    brute(
        "union_arrow_three",
        "sig A {}
         sig B {}
         sig C {}
         sig D {}
         sig E {}
         sig F {}
         sig S { f: set A one -> B + C -> some D + E -> lone F }
         run { some S } for exactly 1 S, exactly 1 A, exactly 1 B, exactly 1 C, exactly 2 D, exactly 1 E, exactly 1 F",
    );
}

// ---- 解の数 ----

/// `run` コマンド 0 の解（互いに異なるもの）を全部数える（対称性の除去なし）。
fn count(src: &str) -> usize {
    let model = with_symmetry(&load("count.uso", src), false);
    let p = prepare_command(&model, 0).unwrap();
    let mut b = BatSatBackend::new();
    let mut n = 0usize;
    let exhausted = p.solve_many(&mut b, 100_000, |o| {
        assert!(matches!(o.kind, OutcomeKind::Sat(_)));
        n += 1;
    });
    assert!(exhausted, "{src}: 解が多すぎて出し切れません");
    n
}

#[test]
fn subset_sig_solution_counts_match_the_math() {
    // 親の原子がちょうど n 個あるとき、部分集合 sig の取り方は 2^n 通り
    assert_eq!(count("sig A {}\nsig B in A {}\nrun {} for exactly 3 A"), 8);
    // 部分集合どうしは独立（重なってよい）
    assert_eq!(
        count("sig A {}\nsig B in A {}\nsig D in A {}\nrun {} for exactly 3 A"),
        64
    );
    // `in A + C` は和の原子から選ぶ
    assert_eq!(
        count("sig A {}\nsig C {}\nsig B in A + C {}\nrun {} for exactly 2 A, exactly 2 C"),
        16
    );
    // 部分集合の部分集合: 各原子が B 外・B 内で C 外・B 内で C 内の 3 通り
    assert_eq!(
        count("sig A {}\nsig B in A {}\nsig C in B {}\nrun {} for exactly 3 A"),
        27
    );
    // one・lone・some
    assert_eq!(
        count("sig A {}\none sig O in A {}\nrun {} for exactly 3 A"),
        3
    );
    assert_eq!(
        count("sig A {}\nlone sig L in A {}\nrun {} for exactly 3 A"),
        4
    );
    assert_eq!(
        count("sig A {}\nsome sig S in A {}\nrun {} for exactly 3 A"),
        7
    );
    // `extends` の子の部分集合: 子の原子 2 つと兄弟の原子 1 つから選ぶ
    assert_eq!(
        count("sig A {}\nsig K extends A {}\nsig B in K {}\nrun {} for exactly 3 A, exactly 2 K"),
        // 子の K は A の 3 原子のうち 2 つ（3 通り）、B は K の 2 原子の部分集合（4 通り）
        3 * 4
    );
    // 部分集合 sig のフィールド: 持ち主の原子ごとに B の 2 要素の部分集合（4 通り）。持ち主は B に入った原子だけ
    assert_eq!(
        count("sig A {}\nsig B in A { f: set A }\nrun {} for exactly 2 A"),
        // B が空: 1、B が 1 原子: 2 通り × 4、B が 2 原子: 4 × 4
        1 + 2 * 4 + 16
    );
}

#[test]
fn disj_field_solution_counts_match_the_math() {
    // `disj f, g: one B`: f ≠ g。B が 3 つなら 3 × 2
    assert_eq!(
        count("sig B {}\nsig A { disj f, g: B }\nrun {} for exactly 1 A, exactly 3 B"),
        6
    );
    // `disj f, g: set B`: B の各要素は f・g・どちらでもない の 3 通り
    assert_eq!(
        count("sig B {}\nsig A { disj f, g: set B }\nrun {} for exactly 1 A, exactly 2 B"),
        9
    );
    // 3 つ: 各要素は f・g・h・どれでもない の 4 通り
    assert_eq!(
        count("sig B {}\nsig A { disj f, g, h: set B }\nrun {} for exactly 1 A, exactly 2 B"),
        16
    );
    // `f: disj set B`: B の各要素は、持ち主のどれか 1 つか、誰でもない（3 通り）
    assert_eq!(
        count("sig B {}\nsig A { f: disj set B }\nrun {} for exactly 2 A, exactly 2 B"),
        9
    );
    // `f: disj one B`: 単射。3 つの B から 2 つの A への単射は 3 × 2
    assert_eq!(
        count("sig B {}\nsig A { f: disj one B }\nrun {} for exactly 2 A, exactly 3 B"),
        6
    );
    // disj でなければ重なれる
    assert_eq!(
        count("sig B {}\nsig A { f, g: set B }\nrun {} for exactly 1 A, exactly 2 B"),
        16
    );
}

#[test]
fn union_arrow_solution_counts_match_the_math() {
    // A × B は各 a にちょうど 1 つの b（2 × 2 → 2^2）、C × D は各 d に高々 1 つの c（1 つの c なら各 d は入れるか入れないか 2^2）
    assert_eq!(
        count(
            "sig A {}\nsig B {}\nsig C {}\nsig D {}\nsig S { f: set A -> one B + C lone -> D }\nrun {} for exactly 1 S, exactly 2 A, exactly 2 B, exactly 1 C, exactly 2 D"
        ),
        4 * 4
    );
    // C が 2 つ、D が 1 つ: d に対する c は高々 1 つ（3 通り）。A × B は 1 × 1 で 1 通り
    assert_eq!(
        count(
            "sig A {}\nsig B {}\nsig C {}\nsig D {}\nsig S { f: set A -> one B + C lone -> D }\nrun {} for exactly 1 S, exactly 1 A, exactly 1 B, exactly 2 C, exactly 1 D"
        ),
        3
    );
    // 多重度のない和は、単なる型の和（A × B と C × D の部分集合を自由に選ぶ）
    assert_eq!(
        count(
            "sig A {}\nsig B {}\nsig C {}\nsig D {}\nsig S { f: set A -> B + C -> D }\nrun {} for exactly 1 S, exactly 1 A, exactly 1 B, exactly 1 C, exactly 2 D"
        ),
        8
    );
}

// ---- 総当たりとの突き合わせ ----

/// 部分集合 sig の解を、素朴な列挙（親の原子の部分集合をすべて）で数えた数と、ソルバーが出した異なる解の数を比べる。
#[test]
fn subset_enumeration_matches_brute_force() {
    for (na, nc) in [(1usize, 1usize), (2, 1), (2, 2), (3, 2)] {
        let src = format!(
            "sig A {{}}\nsig C {{}}\nsig B in A + C {{}}\nsig D in A {{}}\nrun {{}} for exactly {na} A, exactly {nc} C"
        );
        // 素朴な列挙: B は A ∪ C の部分集合、D は A の部分集合
        let mut brute = 0usize;
        for b in 0u32..(1 << (na + nc)) {
            let _ = b;
            for d in 0u32..(1 << na) {
                let _ = d;
                brute += 1;
            }
        }
        assert_eq!(count(&src), brute, "A={na} C={nc}");
    }
}

/// 同型類（原子の名前を忘れた形）の数: 親の原子の入れ替えを同一視した異なる形の数は、
/// 対称性の除去の有効・無効で変わらない（SAT / UNSAT が同じ）。
#[test]
fn symmetry_breaking_keeps_the_answer_for_subset_and_disj() {
    let cases: &[(&str, &str)] = &[
        (
            "sig A {}\nsig B in A {}\nsig D in A {}\nrun { some B & D and some B - D and some D - B } for 3",
            "sat",
        ),
        (
            "sig A {}\nsig B in A {}\nrun { some disj x, y: A | x in B and not (y in B) } for 2",
            "sat",
        ),
        ("sig A {}\nsig B in A {}\nrun { #B > #A } for 3", "unsat"),
        (
            "sig B {}\nsig A { disj f, g: B }\nrun { some A } for 3 but 1 B",
            "unsat",
        ),
        (
            "sig B {}\nsig A { f: disj one B }\nrun { some disj a, b: A | a != b } for 3 but exactly 2 A, 1 B",
            "unsat",
        ),
        (
            "sig B {}\nsig A { f: disj one B }\nrun { some disj a, b: A | a != b } for 3 but exactly 2 A, 2 B",
            "sat",
        ),
    ];
    for (src, want) in cases {
        let model = load("sym.uso", src);
        for on in [false, true] {
            let m = with_symmetry(&model, on);
            let p = prepare_command(&m, 0).unwrap();
            let mut b = BatSatBackend::new();
            let o = p.solve(&mut b);
            let got = match o.kind {
                OutcomeKind::Sat(_) => "sat",
                OutcomeKind::Unsat => "unsat",
                other => panic!("{src}: {other:?}"),
            };
            assert_eq!(got, *want, "{src}（対称性の除去 {on}）");
        }
    }
}

/// 反例（`check` の違反）は評価器で検算されている。subset sig・disj を含む仕様でも `internal_error` にならない。
#[test]
fn counterexamples_are_rechecked_by_the_evaluator() {
    let src = "sig A {}
sig C {}
sig B in A + C { f: set A }
sig S { disj p, q: set A, r: disj set C }
check { no B } for 3
check { all b: B | no b.f } for 3
check { all s: S | no s.p } for 3
check { all disj s, t: S | no s.r } for 3
check { all s: S | no s.p & s.q } for 3";
    let model = load("cex.uso", src);
    let mut kinds = Vec::new();
    for i in 0..model.commands.len() {
        let p = prepare_command(&model, i).unwrap();
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        kinds.push(match &o.kind {
            OutcomeKind::Sat(_) => "violation",
            OutcomeKind::Unsat => "ok",
            other => panic!("コマンド {i}: {other:?}"),
        });
    }
    assert_eq!(
        kinds,
        ["violation", "violation", "violation", "violation", "ok"]
    );
}

#[test]
fn subset_sig_atoms_are_listed_in_the_json() {
    let src = "sig A {}\nsig B in A {}\nrun { some B and some A - B } for exactly 2 A";
    let model = load("json.uso", src);
    let p = prepare_command(&model, 0).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let r = uso800_core::result::build_result(
        &p,
        &o,
        &uso800_core::result::SourceInfo {
            file: "json.uso",
            text: src,
        },
        "batsat",
        uso800_core::result::Timing::default(),
    );
    let v = serde_json::to_value(r).unwrap();
    let atoms = v["result"]["instance"]["atoms"].as_array().unwrap();
    let ins: BTreeSet<usize> = atoms
        .iter()
        .enumerate()
        .filter(|(_, a)| a["in"] == serde_json::json!(["B"]))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(atoms.len(), 2, "{v}");
    assert_eq!(ins.len(), 1, "B に入る原子が 1 つだけ `in` に出る: {v}");
    assert!(atoms.iter().all(|a| a["sig"] == "A"), "{v}");
}
