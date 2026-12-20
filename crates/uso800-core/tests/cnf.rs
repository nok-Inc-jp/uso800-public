const N: usize = 100_000;
use uso800_core::circuit::{Circuit, Gate, InputId};
use uso800_core::cnf::CnfEncoder;
use uso800_core::sat::{BatSatBackend, SatBackend, SatResult};

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// ランダムな回路を作り、(回路, 入力数, 全ゲートのプール) を返す。
fn random_circuit(rng: &mut Rng) -> (Circuit, usize, Vec<Gate>) {
    let mut c = Circuit::new();
    let n_in = 1 + rng.below(10);
    let mut pool: Vec<Gate> = (0..n_in).map(|_| c.input()).collect();
    for _ in 0..(3 + rng.below(40)) {
        let mut pick = |pool: &Vec<Gate>| {
            let g = pool[rng.below(pool.len())];
            if rng.below(2) == 0 { g } else { !g }
        };
        let (a, b, d) = (pick(&pool), pick(&pool), pick(&pool));
        let g = match rng.below(7) {
            0 => c.and2(a, b),
            1 => c.or2(a, b),
            2 => c.xor(a, b),
            3 => c.ite(a, b, d),
            4 => c.and(&[a, b, d]),
            5 => c.or(&[a, b, d]),
            _ => c.implies(a, b),
        };
        pool.push(g);
    }
    (c, n_in, pool)
}

fn exists_assignment(c: &Circuit, n_in: usize, g: Gate, want: bool) -> bool {
    (0..(1u32 << n_in)).any(|bits| c.eval(g, &|id: InputId| bits >> id.index() & 1 == 1) == want)
}

/// SAT モデルを `input_lit` 経由で読み戻す（未変換の入力は何でもよいので false）。
fn model_of(c: &Circuit, enc: &CnfEncoder, b: &BatSatBackend, inputs: &[Gate]) -> Vec<bool> {
    inputs
        .iter()
        .map(|&g| {
            let id = c.input_id(g).unwrap();
            enc.input_lit(id).and_then(|l| b.value(l)).unwrap_or(false)
        })
        .collect()
}

#[test]
fn random_circuits_agree_with_brute_force() {
    let mut rng = Rng::new(42);
    for case in 0..300 {
        let (c, n_in, pool) = random_circuit(&mut rng);
        let inputs: Vec<Gate> = pool[..n_in].to_vec();
        let root = *pool.last().unwrap();

        // assert_true
        let mut b = BatSatBackend::new();
        let mut enc = CnfEncoder::new();
        enc.assert_true(&c, &mut b, root);
        let res = b.solve(&[]);
        let expect = exists_assignment(&c, n_in, root, true);
        assert_eq!(res == SatResult::Sat, expect, "case {case}: assert_true");
        if res == SatResult::Sat {
            let m = model_of(&c, &enc, &b, &inputs);
            assert!(
                c.eval(root, &|id| m[id.index()]),
                "case {case}: モデルが root を満たさない"
            );
        }

        // lit() を仮定として使う（正・負）。
        let mut b = BatSatBackend::new();
        let mut enc = CnfEncoder::new();
        let l = enc.lit(&c, &mut b, root);
        for want in [true, false] {
            let a = if want { l } else { !l };
            let res = b.solve(&[a]);
            let expect = exists_assignment(&c, n_in, root, want);
            assert_eq!(
                res == SatResult::Sat,
                expect,
                "case {case}: assumption want={want}"
            );
            if res == SatResult::Sat {
                let m = model_of(&c, &enc, &b, &inputs);
                assert_eq!(c.eval(root, &|id| m[id.index()]), want);
                // 完全 Tseitin: lit の値は eval と一致する。
                assert_eq!(b.value(l), Some(want));
            }
        }

        // 同じエンコーダで別のゲートも（共有・再利用）。
        for &g in pool.iter().rev().take(4) {
            let lg = enc.lit(&c, &mut b, g);
            for want in [true, false] {
                let a = if want { lg } else { !lg };
                let res = b.solve(&[a]);
                assert_eq!(
                    res == SatResult::Sat,
                    exists_assignment(&c, n_in, g, want),
                    "case {case}: 再利用 want={want}"
                );
            }
        }
    }
}

#[test]
fn lit_is_cached() {
    let mut c = Circuit::new();
    let a = c.input();
    let b2 = c.input();
    let g = c.and2(a, b2);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    let l1 = enc.lit(&c, &mut b, g);
    let (v, cl) = (b.num_vars(), b.num_clauses());
    let l2 = enc.lit(&c, &mut b, g);
    assert_eq!(l1, l2);
    assert_eq!(enc.lit(&c, &mut b, !g), !l1);
    assert_eq!((b.num_vars(), b.num_clauses()), (v, cl));
    assert!(enc.input_lit(c.input_id(a).unwrap()).is_some());
}

/// セレクタつきの要求: `sel` を仮定したときだけ課される（unsat core の単位）。
#[test]
fn assert_guarded_imposes_the_formula_only_when_the_selector_holds() {
    let mut c = Circuit::new();
    let a = c.input();
    let b2 = c.input();
    let both = c.and2(a, b2);
    let either = c.or2(a, b2); // 否定つきの AND
    for (g, name) in [
        (a, "入力"),
        (both, "AND"),
        (either, "OR"),
        (Gate::FALSE, "FALSE"),
    ] {
        let mut b = BatSatBackend::new();
        let mut enc = CnfEncoder::new();
        let la = enc.lit(&c, &mut b, a);
        let lb = enc.lit(&c, &mut b, b2);
        let sel = b.new_var();
        enc.assert_guarded(&c, &mut b, g, Some(sel));
        // 要求を打ち消す割り当て（a も b も偽）。セレクタがなければ可能、あれば不可能（FALSE は常に不可能）
        let deny = [!la, !lb];
        let with_sel = [&[sel][..], &deny[..]].concat();
        let without_sel = [&[!sel][..], &deny[..]].concat();
        assert_eq!(b.solve(&with_sel), SatResult::Unsat, "{name}: sel あり");
        assert_eq!(b.solve(&without_sel), SatResult::Sat, "{name}: sel なし");
        // 要求を満たす割り当てはセレクタありでも可能（FALSE を除く）
        if g != Gate::FALSE {
            let ok = [sel, la, lb];
            assert_eq!(b.solve(&ok), SatResult::Sat, "{name}: 満たす割り当て");
        }
    }
    // TRUE は何も足さない
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    let sel = b.new_var();
    enc.assert_guarded(&Circuit::new(), &mut b, Gate::TRUE, Some(sel));
    assert_eq!(b.num_clauses(), 0);
    // `None` は assert_true と同じ
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_guarded(&c, &mut b, both, None);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    let l = enc.lit(&c, &mut b, a);
    assert_eq!(b.solve(&[!l]), SatResult::Unsat);
}

#[test]
fn node_lit_reports_only_converted_nodes() {
    let mut c = Circuit::new();
    let a = c.input();
    let b2 = c.input();
    let g = c.and2(a, b2);
    let h = c.or2(a, b2);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    assert_eq!(enc.node_lit(g.positive()), None);
    let l = enc.lit(&c, &mut b, g);
    // 否定なしのノードのリテラル（`g` は否定なしなので、返したリテラルと同じ）
    assert_eq!(enc.node_lit(g.positive()), Some(l));
    // 変換していないノードは `None`（表の外も）
    assert_eq!(enc.node_lit(h.positive()), None);
}

#[test]
fn input_lit_none_when_not_encoded() {
    let mut c = Circuit::new();
    let a = c.input();
    let unused = c.input();
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, a);
    assert!(enc.input_lit(c.input_id(a).unwrap()).is_some());
    assert!(enc.input_lit(c.input_id(unused).unwrap()).is_none());
}

#[test]
fn constants() {
    let c = Circuit::new();
    // TRUE を要求しても何も足さない。
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, Gate::TRUE);
    assert_eq!(b.num_clauses(), 0);
    assert_eq!(b.solve(&[]), SatResult::Sat);

    // FALSE を要求すると UNSAT。
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, Gate::FALSE);
    assert_eq!(b.solve(&[]), SatResult::Unsat);

    // 定数の lit() は仮定として使える。
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    let t = enc.lit(&c, &mut b, Gate::TRUE);
    let f = enc.lit(&c, &mut b, Gate::FALSE);
    assert_eq!(f, !t);
    assert_eq!(b.solve(&[t]), SatResult::Sat);
    assert_eq!(b.solve(&[f]), SatResult::Unsat);
    assert_eq!(b.solve(&[]), SatResult::Sat);
}

#[test]
fn assert_true_splits_and_and_or() {
    let mut c = Circuit::new();
    let xs: Vec<Gate> = (0..4).map(|_| c.input()).collect();
    // 否定なし AND は補助変数なしで子ごとの単位節。
    let conj = c.and(&xs);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, conj);
    assert_eq!(b.num_vars(), 4);
    assert_eq!(b.num_clauses(), 4);
    // OR は 1 本の節（補助変数なし）。
    let disj = c.or(&xs);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, disj);
    assert_eq!(b.num_vars(), 4);
    assert_eq!(b.num_clauses(), 1);
}

#[test]
fn deep_circuit_does_not_overflow_stack() {
    let mut c = Circuit::new();
    let mut g = c.input();
    for i in 0..N {
        let x = c.input();
        g = if i % 2 == 0 {
            c.or2(g, x)
        } else {
            c.and2(g, x)
        };
    }
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    let l = enc.lit(&c, &mut b, g);
    assert_eq!(b.solve(&[l]), SatResult::Sat);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, g);
    assert_eq!(b.solve(&[]), SatResult::Sat);
}

#[test]
fn deep_negated_chain_assert_true() {
    // !(…) の入れ子（OR の鎖）を assert_true しても溢れない。
    let mut c = Circuit::new();
    let mut g = c.input();
    for _ in 0..N {
        let x = c.input();
        let y = c.input();
        let t = c.and2(x, y);
        g = c.or2(g, t);
    }
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, g);
    assert_eq!(b.solve(&[]), SatResult::Sat);
}
