//! 整数の差分テスト: 翻訳器（回路）と評価器（素直な意味）を、自由な入力のすべての割り当てで突き合わせる。
//!
//! ビット幅は 2（整数は -2〜1）。各割り当てについて、回路の根のゲートの値と、評価器による判定
//! （構造の制約・不変条件・目標。`check` は「定義されていて偽」、つまり桁あふれした式は肯定でも否定でも偽）が
//! 一致すること、そして SAT ソルバーの結果が「根が真になる割り当てがあるか」と一致することを確かめる。
//! オーバーフローの扱いが `reject` の仕様と `wrap` の仕様の両方で行う。

use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

const MAX_INPUTS: usize = 17;

/// 静的な仕様・時相の仕様のどちらでも使える。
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
        assert!(p.uses_int(), "{name}#{i}: 整数を使っていません");
        let n = p.num_inputs();
        assert!(n <= MAX_INPUTS, "{name}#{i}: 入力が {n} 個で多すぎます");
        let mut any = false;
        let mut assign = vec![false; n];
        for mask in 0u64..(1u64 << n) {
            for (b, a) in assign.iter_mut().enumerate() {
                *a = (mask >> b) & 1 == 1;
            }
            let (root, ok, why) = if p.steps().is_some() {
                let (root, trace, sk) = p.eval_under_trace(&assign).unwrap();
                let v = p.verify_trace(trace.as_ref(), &sk).unwrap();
                (root, v.ok, v.reason)
            } else {
                let (root, inst, sk) = p.eval_under(&assign).unwrap();
                let v = p.verify(&inst, &sk).unwrap();
                (root, v.ok, v.reason)
            };
            assert_eq!(
                root, ok,
                "{name}#{i}: 割り当て {mask:#b} で食い違い（回路 {root}、評価器 {ok}: {why}）"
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

/// 同じ本体を reject と wrap の両方で試す。
fn both_modes(name: &str, body: &str) {
    brute(&format!("{name}_reject"), body);
    brute(
        &format!("{name}_wrap"),
        &format!("option overflow = wrap\n{body}"),
    );
}

#[test]
fn arithmetic_and_comparisons() {
    both_modes(
        "arith",
        "sig Box { size: one Int }
         check { all b: Box | plus[b.size, 1] > b.size } for 2 Box, 2 bits
         run { some a, b: Box | plus[a.size, b.size] = 1 } for 2 Box, 2 bits
         check { all b: Box | not (b.size < 0 and mul[b.size, 2] >= 0) } for 2 Box, 2 bits
         check { all b: Box | minus[b.size, 1] < b.size or b.size = -2 } for 2 Box, 2 bits
         run { some b: Box | mul[b.size, b.size] < b.size } for 2 Box, 2 bits
         check { all a, b: Box | a.size = b.size implies not (a.size < b.size) } for 2 Box, 2 bits
         check { all a, b: Box | a.size <= b.size or a.size > b.size } for 2 Box, 2 bits
         run { some a, b: Box | a.size != b.size and not (plus[a.size, b.size] <= a.size) } for 2 Box, 2 bits",
    );
}

#[test]
fn division_and_remainder() {
    both_modes(
        "div",
        "sig Box { size: one Int }
         run { some b: Box | div[b.size, minus[b.size, b.size]] = 0 } for 2 Box, 2 bits
         check { all b: Box | b.size != 0 implies rem[b.size, b.size] = 0 } for 2 Box, 2 bits
         check { all a, b: Box | b.size != 0 implies plus[mul[div[a.size, b.size], b.size], rem[a.size, b.size]] = a.size }
             for 2 Box, 2 bits
         run { some b: Box | not (div[-2, b.size] > 0) and not (div[-2, b.size] <= 0) } for 2 Box, 2 bits
         check { all b: Box | div[b.size, -1] = minus[0, b.size] } for 2 Box, 2 bits
         check { all b: Box | not (rem[b.size, 0] = 0) } for 2 Box, 2 bits",
    );
}

#[test]
fn counting_sums_and_sets() {
    both_modes(
        "sum",
        "sig Box { size: one Int }
         run { (sum b: Box | b.size) = -1 and #Box = 2 } for 2 Box, 2 bits
         run { some b: Box | (b.size > 0 => plus[b.size, 1] else minus[b.size, 1]) = 0 } for 2 Box, 2 bits
         check { (sum b: Box | 1) = #Box } for 2 Box, 2 bits
         run { #Box >= 1 and (sum b: Box | mul[b.size, b.size]) > 2 } for 2 Box, 2 bits
         check { #Box <= 1 or (sum b: Box | 1) > 1 } for 2 Box, 2 bits",
    );
    both_modes(
        "intset",
        "sig Box { vals: set Int }
         check { all b: Box | #b.vals <= 1 } for 1 Box, 2 bits
         run { some b: Box | b.vals > 0 and #b.vals = 1 } for 1 Box, 2 bits
         check { all b: Box | (sum x: b.vals | x) = b.vals } for 1 Box, 2 bits
         run { some b: Box | b.vals = Int } for 1 Box, 2 bits
         run { some b: Box | #b.vals = 2 and b.vals < 0 } for 1 Box, 2 bits",
    );
}

#[test]
fn logical_connectives_over_integer_atoms() {
    both_modes(
        "logic",
        "sig Box { size: one Int }
         pred pos[x: Int] { x > 0 }
         fun twice[x: Int]: Int { plus[x, x] }
         check { all b: Box | pos[b.size] iff b.size > 0 } for 2 Box, 2 bits
         check { all b: Box | pos[twice[b.size]] implies pos[b.size] } for 2 Box, 2 bits
         run { some b: Box | not pos[twice[b.size]] and not (twice[b.size] <= 0) } for 2 Box, 2 bits
         check { all b: Box | (let t = plus[b.size, 1] | t > b.size or t <= b.size) } for 2 Box, 2 bits
         run { one b: Box | plus[b.size, 1] > 0 } for 2 Box, 2 bits
         run { lone b: Box | plus[b.size, 1] > 0 } for 2 Box, 2 bits
         run { no b: Box | plus[b.size, 1] > 0 and some Box } for 2 Box, 2 bits
         check { all b: Box | (b.size > 0 => plus[b.size, 1] > 0 else plus[b.size, 1] <= 1) } for 2 Box, 2 bits
         run { some b: Box | (plus[b.size, 1] > 0) iff (plus[b.size, 1] <= 0) } for 2 Box, 2 bits
         run { some b: Box | { x: Int | plus[x, b.size] > 0 } = Int } for 1 Box, 2 bits",
    );
}

#[test]
fn temporal_operators_with_integers() {
    both_modes(
        "temporal",
        "sig C { var n: one Int }
         init { all c: C | c.n = 0 }
         action inc[c: C] { c.n' = plus[c.n, 1] }
         check { always all c: C | c.n >= 0 } for 1 C, 3 steps, 2 bits
         run { not eventually (some c: C | c.n > 0) } for 1 C, 3 steps, 2 bits
         run { not ((all c: C | c.n < 1) until (some c: C | c.n = 1)) } for 1 C, 3 steps, 2 bits
         check { always (all c: C | after (c.n >= c.n)) } for 1 C, 3 steps, 2 bits
         check { (some c: C | c.n = 0) until (some c: C | c.n > 0) implies eventually (some c: C | c.n > 0) }
             for 1 C, 3 steps, 2 bits
         run { after after (all c: C | plus[c.n, 1] > c.n) } for 1 C, 3 steps, 2 bits",
    );
}

#[test]
fn temporal_free_transitions_with_integers() {
    both_modes(
        "free",
        "sig C { var n: one Int }
         check { always (all c: C | c.n < 1 implies after (c.n' != 5 or c.n >= 0)) } for 1 C, 2 steps, 2 bits
         run { always (all c: C | plus[c.n, c.n] != c.n) } for 1 C, 3 steps, 2 bits
         check { not (eventually always (all c: C | c.n > c.n)) } for 1 C, 3 steps, 2 bits
         run { eventually (all c: C | mul[c.n, c.n] < 0) and always some C } for 1 C, 3 steps, 2 bits",
    );
}

/// 整数と一緒に使う `disj` の引数（述語・動作）と、整数を返す関数。
#[test]
fn disj_params_and_int_funs_with_integers() {
    both_modes(
        "disj",
        "sig C { var n: one Int }
         init { all c: C | c.n = 0 }
         pred apart[disj a, b: C] { plus[a.n, b.n] > 0 }
         fun total[a, b: C]: Int { plus[a.n, b.n] }
         action step[disj a, b: C] { a.n' = plus[a.n, 1] and b.n' = b.n }
         run { some a, b: C | apart[a, b] } for 2 C, 1 steps, 2 bits
         check { all a, b: C | not apart[a, b] } for 2 C, 1 steps, 2 bits
         run { eventually (some a, b: C | total[a, b] > 1) } for 2 C, 1 steps, 2 bits
         run { eventually (some disj a, b: C | not (total[a, b] > 0)) } for 2 C, 1 steps, 2 bits",
    );
}

/// 過去の演算子・`releases`・`before` と整数（評価器の肯定・否定の経路。桁あふれは reject と wrap の両方）。
#[test]
fn past_operators_and_releases_with_integers() {
    both_modes(
        "past",
        "sig C { var n: one Int }
         init { all c: C | c.n = 0 }
         action inc[c: C] { c.n' = plus[c.n, 1] }
         run { eventually (all c: C | c.n = 1 and once (c.n = 0)) } for 1 C, 3 steps, 2 bits
         run { eventually (all c: C | plus[c.n, 1] > c.n and not historically (plus[c.n, 1] > c.n)) } for 1 C, 3 steps, 2 bits
         check { always (all c: C | historically (c.n >= 0 or plus[c.n, 1] > c.n)) } for 1 C, 3 steps, 2 bits
         run { eventually (all c: C | not ((plus[c.n, 1] > c.n) since (c.n = 0))) } for 1 C, 3 steps, 2 bits
         run { eventually (all c: C | not ((plus[c.n, 1] > c.n) triggered (c.n = 0))) } for 1 C, 3 steps, 2 bits
         run { eventually (all c: C | (plus[c.n, 1] > c.n) triggered (c.n >= 0)) } for 1 C, 3 steps, 2 bits
         run { eventually (all c: C | before (plus[c.n, 1] > c.n)) } for 1 C, 3 steps, 2 bits
         run { eventually (all c: C | not before (plus[c.n, 1] > c.n)) } for 1 C, 3 steps, 2 bits
         run { not ((all c: C | plus[c.n, 1] > c.n) releases (all c: C | c.n < 1)) } for 1 C, 3 steps, 2 bits
         check { (all c: C | plus[c.n, 1] > c.n) releases (all c: C | c.n >= 0) } for 1 C, 3 steps, 2 bits",
    );
}
