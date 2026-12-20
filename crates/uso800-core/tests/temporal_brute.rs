//! 時相の差分テスト: 翻訳器（ラッソの回路）と、トレースの上の評価器（素直な意味）を、
//! 自由な入力（var の関係・戻り先の選択）のすべての割り当てで突き合わせる。
//!
//! 各割り当てについて、回路の根のゲートの値と、評価器による判定（構造・不変条件・init・遷移・目標）が
//! 一致すること、そして SAT ソルバーの結果が「根が真になる割り当てがあるか」と一致することを確かめる。

use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

const MAX_INPUTS: usize = 16;

fn brute(name: &str, src: &str) {
    brute_with(name, src, false);
}

/// `aux` のときは、操作の `set` 引数が自由な補助入力を持つので、割り当てごとの一致ではなく
/// 「回路が真 ならば 評価器も真」と「全体として存在するか」の一致を確かめる。
fn brute_with(name: &str, src: &str, aux: bool) {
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
        assert!(
            p.steps().is_some(),
            "{name}#{i}: 時相のコマンドではありません"
        );
        let n = p.num_inputs();
        assert!(n <= MAX_INPUTS, "{name}#{i}: 入力が {n} 個で多すぎます");
        let mut any = false;
        let mut any_eval = false;
        let mut assign = vec![false; n];
        for mask in 0u64..(1u64 << n) {
            for (b, a) in assign.iter_mut().enumerate() {
                *a = (mask >> b) & 1 == 1;
            }
            let (root, trace, sk) = p.eval_under_trace(&assign).unwrap();
            let verdict = p.verify_trace(trace.as_ref(), &sk).unwrap();
            if aux {
                assert!(
                    !root || verdict.ok,
                    "{name}#{i}: 割り当て {mask:#b} で回路は真だが評価器は偽（{}）",
                    verdict.reason
                );
                any_eval |= verdict.ok;
            } else {
                assert_eq!(
                    root, verdict.ok,
                    "{name}#{i}: 割り当て {mask:#b} で食い違い（回路 {root}、評価器 {}: {}）",
                    verdict.ok, verdict.reason
                );
            }
            any |= root;
        }
        if aux {
            assert_eq!(
                any, any_eval,
                "{name}#{i}: 回路と評価器で、成り立つ割り当てがあるかが違う"
            );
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
fn free_transitions_temporal_operators() {
    // 操作のない系: 遷移に制約がなく、var の関係の値が状態ごとに自由
    brute(
        "free",
        "one sig F {}
         sig A { var up: set F }
         run { eventually always some up } for exactly 2 A, 3 steps
         check { (always eventually some up) implies (eventually always some up) } for exactly 2 A, 3 steps
         check { (eventually always some up) implies (always eventually some up) } for exactly 2 A, 3 steps
         run { (no up) until (some up) } for exactly 2 A, 3 steps
         run { some up and (some up until no up) and after after some up } for exactly 2 A, 3 steps
         check { always (some up implies after some up) } for exactly 2 A, 3 steps
         run { all a: A | a.up = F and after (all a: A | no a.up) and after after (some a: A | some a.up) }
             for exactly 2 A, 3 steps
         run { some a: A | always (some a.up implies after no a.up) and eventually some a.up }
             for exactly 2 A, 3 steps
         check { always (all a: A | some a.up implies eventually no a.up) } for exactly 2 A, 2 steps
         run { after after after some up and no up } for exactly 2 A, 3 steps",
    );
}

#[test]
fn actions_with_rows_frame() {
    brute(
        "rows",
        "one sig F {}
         sig A { var up: set F }
         init { no up }
         action on[a: A] { no a.up  a.up' = F }
         action off[a: A] { some a.up  no a.up' }
         run { eventually some up } for exactly 2 A, 3 steps
         check { always (some up implies eventually some up) } for exactly 2 A, 3 steps
         run { eventually (all a: A | some a.up) } for exactly 2 A, 3 steps
         run { some a, b: A | a != b and after (some a.up and some b.up) } for exactly 2 A, 3 steps
         check { always eventually no up } for exactly 2 A, 3 steps
         run { eventually always some up } for exactly 2 A, 3 steps
         run { some up until no up } for exactly 2 A, 3 steps",
    );
}

#[test]
fn actions_without_stutter_and_full_frame() {
    brute(
        "nostutter",
        "option stutter = off
         one sig F {}
         sig A { var up: set F }
         init { no up }
         action on[a: A] { no a.up  a.up' = F }
         action off[a: A] { some a.up  no a.up' }
         run { eventually some up } for exactly 2 A, 3 steps
         check { always (no up implies after some up) } for exactly 2 A, 3 steps
         check { always eventually some up } for exactly 2 A, 3 steps",
    );
    brute(
        "full",
        "one sig F {}
         sig A { var up: set F }
         init { no up }
         action poke[a: A] { (a.up)' = F }
         run { eventually some up } for exactly 2 A, 3 steps
         check { always (some up implies after some up) } for exactly 2 A, 3 steps
         run { some a: A | after no a.up and some a.up } for exactly 2 A, 3 steps",
    );
}

#[test]
fn var_sigs_appear_and_disappear() {
    brute(
        "varsig",
        "sig E {}
         var sig V {}
         run { eventually some V and after no V } for exactly 1 E, 2 V, 3 steps
         check { always (some V implies eventually no V) } for exactly 1 E, 2 V, 3 steps
         run { no V and after some V and after after no V } for exactly 1 E, 2 V, 3 steps
         run { some v: V | after not (v in V) } for exactly 1 E, 2 V, 3 steps
         check { (always some V) implies (always eventually some V) } for exactly 1 E, 2 V, 3 steps",
    );
    // var sig と、その上の var フィールド・操作（原子が現れる・消える）
    brute(
        "varsig_actions",
        "one sig F {}
         var sig V { var on: set F }
         init { no V }
         action add { some v: V' - V | v.on' = F and V' = V + v }
         action drop[v: V] { V' = V - v }
         run { eventually some on } for 2 V, 3 steps
         run { eventually (some V and after no V) } for 2 V, 3 steps
         check { always (some V implies some on) } for 2 V, 3 steps
         check { always no V } for 2 V, 3 steps",
    );
}

#[test]
fn set_valued_action_parameters() {
    brute_with(
        "setparam",
        "one sig F {}
         sig A { var up: set F }
         init { no up }
         action on_all[s: some A] { all a: s | no a.up  (all a: s | a.up' = F) }
         action off[a: A] { some a.up  no a.up' }
         run { eventually (all a: A | some a.up) } for exactly 2 A, 3 steps
         check { always (some up implies eventually some up) } for exactly 2 A, 3 steps
         run { some a: A | after some a.up and after after no a.up } for exactly 2 A, 3 steps",
        true,
    );
}
