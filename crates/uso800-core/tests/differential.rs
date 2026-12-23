//! 差分テスト: 翻訳器（回路）と評価器（具体的な解の上の素直な意味）を、
//! 自由な入力のすべての割り当てで突き合わせる。
//!
//! 各割り当てについて、回路の根のゲートの値と、評価器による判定（構造の制約・不変条件・目標）
//! が一致すること、そして SAT ソルバーの結果が「根が真になる割り当てがあるか」と一致することを確かめる。

use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

const MAX_INPUTS: usize = 17;

fn brute(name: &str, src: &str) {
    let loaded = typeck::load(name, src);
    assert!(!loaded.has_errors(), "{name}: {:?}", loaded.diagnostics);
    let model = loaded.model.unwrap();
    assert!(!model.commands.is_empty(), "{name}: コマンドがありません");
    // 回路と評価器の比較は、対称性の除去なしで行う（述語は評価器が知らない制約）。
    // ソルバーの結果との比較は、対称性の除去を有効にしたものでも行う（SAT / UNSAT が変わらないこと）
    let mut plain = model.clone();
    plain.options.symmetry = false;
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
                "{name}#{i}: 割り当て {mask:#b} で食い違い（回路 {root}、評価器 {}: {}）",
                verdict.ok, verdict.reason
            );
            any |= root;
        }
        let with_sym = prepare_command(&model, i).unwrap();
        assert_eq!(with_sym.num_inputs(), n, "{name}#{i}: 入力の数が変わった");
        for (label, q) in [("除去なし", &p), ("除去あり", &with_sym)] {
            let mut backend = BatSatBackend::new();
            let o = q.solve(&mut backend);
            match o.kind {
                OutcomeKind::Sat(_) => {
                    assert!(any, "{name}#{i}（{label}）: ソルバーは SAT、全探索は UNSAT")
                }
                OutcomeKind::Unsat => {
                    assert!(
                        !any,
                        "{name}#{i}（{label}）: ソルバーは UNSAT、全探索は SAT"
                    )
                }
                other => panic!("{name}#{i}（{label}）: 予期しない結果 {other:?}"),
            }
        }
    }
}

#[test]
fn closure_and_reach() {
    brute(
        "closure",
        "sig N { e: set N }
         check { all n: N | n in n >> ^e implies some n.e } for exactly 3 N
         run { some a, b: N | a != b and b in a >> *e and not (a in b >> ^e) } for exactly 3 N
         run { some n: N | n in n >> ^e and no n >> e >> e } for exactly 3 N
         check { ^e = e + (e >> e) + (e >> e >> e) } for exactly 3 N",
    );
}

#[test]
fn hierarchy_and_one_sig() {
    brute(
        "hier",
        "abstract sig A {}
         sig B extends A {}
         sig C extends A {}
         one sig D extends A {}
         sig R { f: lone A }
         check { all r: R | r.f in B + D implies no r.f & C } for 2
         run { some r: R | r.f in C and some B } for 2
         run { A = B + C + D and some C } for 2
         check { A = B + C + D } for 2",
    );
}

#[test]
fn arrow_multiplicities() {
    brute(
        "arrow",
        "sig A {}
         sig B {}
         sig R { f: A one -> lone B }
         check { all r: R, a: A | lone a >> r.f } for 2
         run { some r: R | some a: A | no a >> r.f } for 2
         run { some r: R | some b: B | no r.f >> b } for 2",
    );
    brute(
        "arrow2",
        "sig A {}
         sig B {}
         sig R { f: A lone -> some B }
         run { some r: R | some A } for 2
         check { all r: R, b: B | lone r.f >> b } for 2",
    );
}

#[test]
fn nested_arrow_multiplicities() {
    // 3 項・入れ子の矢印の多重度。回路と評価器（素直な数え上げ）が、すべての割り当てで一致する
    brute(
        "nested_lhs",
        "sig A {}
         sig B {}
         sig C {}
         sig R { f: A one -> B lone -> C }
         run { some R } for exactly 1 R, exactly 2 A, exactly 2 B, exactly 2 C
         run { some R } for exactly 1 R, exactly 1 A, exactly 2 B, exactly 1 C",
    );
    brute(
        "nested_rhs",
        "sig A {}
         sig B {}
         sig C {}
         sig R { f: A -> (B some -> lone C) }
         run { some R } for exactly 1 R, exactly 2 A, exactly 2 B, exactly 1 C
         check { all r: R | lone r.f } for exactly 1 R, exactly 1 A, exactly 2 B, exactly 2 C",
    );
    brute(
        "nested_both",
        "sig A {}
         sig B {}
         sig C {}
         sig R { f: (A lone -> some B) lone -> one C }
         run { some R } for exactly 1 R, exactly 2 A, exactly 1 B, exactly 2 C",
    );
}

#[test]
fn relational_operators() {
    brute(
        "ops",
        "sig P { f: set P }
         check { all a, b: P | a >> (f ++ (a -> b)) = b } for exactly 3 P
         run { some a: P | (a <: f) != f and (f :> a) = ~(a <: ~f) } for exactly 3 P
         run { { x, y: P | y in x.f and x in y.f } != iden & (P -> P) } for exactly 3 P
         check { all q: P | (let s = q.f | (some s implies s in P else no s)) } for exactly 3 P
         run { some a, b: P | (a -> b) in f and (f - (a -> b)) = f } for exactly 3 P
         run { some a: P | (f ++ (a -> a)) = f and a in a.f } for exactly 3 P
         run { ~f = f and some f and f != iden } for exactly 3 P
         run { (some f implies f in univ -> univ else none = none) and some a: P | a in a >> (f & (P -> P)) }
             for exactly 3 P",
    );
}

#[test]
fn quantifiers() {
    brute(
        "quant",
        "sig D { r: lone D }
         run { one x: D | no x.r } for exactly 3 D
         run { lone x: D | some x.r and (all disj y, z: D | y.r != z.r or no y.r) } for exactly 3 D
         check { no x: D | x.r = x implies not (one y: D | y in x) } for exactly 3 D
         run { some disj a, b, c: D | a.r = b and b.r = c } for exactly 3 D
         run { all x: D | no y: D | y in x.r and y = x } for exactly 3 D
         run { no x, y: D | x.r = y and y.r = x and x != y } for exactly 3 D",
    );
}

#[test]
fn preds_funs_and_run_params() {
    brute(
        "preds",
        "sig U { f: set U }
         pred linked[a: U, b: U] { b in a.f }
         pred symmetric[disj a, b: U] { linked[a, b] implies linked[b, a] }
         fun image[s: set U]: set U { s >> f }
         run linked for exactly 2 U
         run symmetric for exactly 2 U
         check { all s: U, t: U | image[s + t] = image[s] + image[t] } for exactly 2 U
         run { some a: U | linked[a, a] and image[a] = a } for exactly 2 U",
    );
}

#[test]
fn field_multiplicities() {
    brute(
        "mults",
        "sig T {}
         sig S { l: lone T, m: some T, o: one T }
         run { some S } for 2
         check { all x: S | lone x.l and some x.m and one x.o } for 2
         run { some x: S | x.l != x.m } for 2",
    );
}

#[test]
fn sig_multiplicities_and_scopes() {
    brute(
        "sigs",
        "one sig O {}
         lone sig L {}
         some sig M {}
         sig N {}
         sig Big extends N {}
         run { some Big and some N - Big } for 2 but 1 Big
         check { one O and lone L and some M } for 2
         run { some L and no Big } for 2 but exactly 2 N
         run { Big = N } for 2 but 1 Big",
    );
}
