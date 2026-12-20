use std::collections::BTreeSet;

use uso800_core::circuit::{Circuit, Gate, InputId};
use uso800_core::cnf::CnfEncoder;
use uso800_core::matrix::BoolMatrix;
use uso800_core::sat::{BatSatBackend, SatBackend, SatResult};

type Rel = BTreeSet<Vec<usize>>;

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

// ---------------------------------------------------------------- 参照実装

fn all_tuples(n: usize, arity: usize) -> Vec<Vec<usize>> {
    let mut out = vec![vec![]];
    for _ in 0..arity {
        let mut next = Vec::new();
        for t in &out {
            for a in 0..n {
                let mut u = t.clone();
                u.push(a);
                next.push(u);
            }
        }
        out = next;
    }
    out
}

fn r_join(a: &Rel, b: &Rel) -> Rel {
    let mut out = Rel::new();
    for x in a {
        for y in b {
            if x.last() == y.first() {
                let mut t = x[..x.len() - 1].to_vec();
                t.extend_from_slice(&y[1..]);
                out.insert(t);
            }
        }
    }
    out
}

fn r_product(a: &Rel, b: &Rel) -> Rel {
    let mut out = Rel::new();
    for x in a {
        for y in b {
            let mut t = x.clone();
            t.extend_from_slice(y);
            out.insert(t);
        }
    }
    out
}

fn r_transpose(a: &Rel) -> Rel {
    a.iter().map(|t| vec![t[1], t[0]]).collect()
}

fn r_closure(a: &Rel) -> Rel {
    let mut cur = a.clone();
    loop {
        let step: Rel = cur.union(&r_join(&cur, a)).cloned().collect();
        if step == cur {
            return cur;
        }
        cur = step;
    }
}

fn r_iden(n: usize) -> Rel {
    (0..n).map(|i| vec![i, i]).collect()
}

fn r_override(r: &Rel, s: &Rel) -> Rel {
    let dom: BTreeSet<usize> = s.iter().map(|t| t[0]).collect();
    let mut out = s.clone();
    out.extend(r.iter().filter(|t| !dom.contains(&t[0])).cloned());
    out
}

fn r_dom(set: &Rel, r: &Rel) -> Rel {
    r.iter()
        .filter(|t| set.contains(&vec![t[0]]))
        .cloned()
        .collect()
}

fn r_ran(r: &Rel, set: &Rel) -> Rel {
    r.iter()
        .filter(|t| set.contains(&vec![*t.last().unwrap()]))
        .cloned()
        .collect()
}

fn random_rel(rng: &mut Rng, n: usize, arity: usize) -> Rel {
    let density = 1 + rng.below(4); // 1/4 .. 4/4 に近い
    all_tuples(n, arity)
        .into_iter()
        .filter(|_| rng.below(5) < density)
        .collect()
}

fn const_matrix(n: usize, arity: usize, r: &Rel) -> BoolMatrix {
    let tuples: Vec<Vec<usize>> = r.iter().cloned().collect();
    BoolMatrix::constant(n, arity, &tuples)
}

/// 定数だけの行列は、全セルが TRUE ゲートに畳み込まれているはず。
fn to_rel(m: &BoolMatrix) -> Rel {
    m.iter()
        .map(|(t, g)| {
            assert_eq!(g, Gate::TRUE, "定数入力なのに TRUE でないセルがある");
            t
        })
        .collect()
}

// ---------------------------------------------------------------- (a) 定数の差分テスト

#[test]
fn constructors() {
    let u = BoolMatrix::univ(3);
    assert_eq!((u.n(), u.arity(), u.len()), (3, 1, 3));
    let i = BoolMatrix::iden(3);
    assert_eq!(to_rel(&i), r_iden(3));
    let mut m = BoolMatrix::empty(3, 2);
    assert!(m.is_empty());
    assert_eq!(m.get(&[1, 2]), Gate::FALSE);
    m.set(&[1, 2], Gate::TRUE);
    assert_eq!(m.get(&[1, 2]), Gate::TRUE);
    m.set(&[1, 2], Gate::FALSE);
    assert!(m.is_empty(), "FALSE のセルは持たない");
    let f = BoolMatrix::from_tuples(2, 1, &[vec![0], vec![1]], Gate::FALSE);
    assert!(f.is_empty());
}

#[test]
fn iter_decodes_tuples_in_order() {
    let m = BoolMatrix::constant(3, 3, &[vec![2, 1, 0], vec![0, 0, 1], vec![1, 2, 2]]);
    let ts: Vec<Vec<usize>> = m.iter().map(|(t, _)| t).collect();
    assert_eq!(ts, vec![vec![0, 0, 1], vec![1, 2, 2], vec![2, 1, 0]]);
}

#[test]
#[should_panic(expected = "u64")]
fn overflow_is_rejected() {
    let _ = BoolMatrix::empty(1000, 7);
}

#[test]
#[should_panic(expected = "arity")]
fn arity_mismatch_union_panics() {
    let mut c = Circuit::new();
    let a = BoolMatrix::univ(2);
    let b = BoolMatrix::iden(2);
    let _ = a.union(&mut c, &b);
}

#[test]
#[should_panic(expected = "join")]
fn join_of_two_sets_panics() {
    let mut c = Circuit::new();
    let a = BoolMatrix::univ(2);
    let _ = a.join(&mut c, &a);
}

#[test]
fn constant_differential() {
    let mut rng = Rng::new(7);
    for _ in 0..400 {
        let n = 1 + rng.below(4);
        let mut c = Circuit::new();
        let ka = 1 + rng.below(3);
        let a = random_rel(&mut rng, n, ka);
        let b = random_rel(&mut rng, n, ka);
        let (ma, mb) = (const_matrix(n, ka, &a), const_matrix(n, ka, &b));

        let u: Rel = a.union(&b).cloned().collect();
        assert_eq!(to_rel(&ma.union(&mut c, &mb)), u);
        let i: Rel = a.intersection(&b).cloned().collect();
        assert_eq!(to_rel(&ma.inter(&mut c, &mb)), i);
        let d: Rel = a.difference(&b).cloned().collect();
        assert_eq!(to_rel(&ma.diff(&mut c, &mb)), d);
        assert_eq!(to_rel(&ma.override_(&mut c, &mb)), r_override(&a, &b));
        assert_eq!(ma.subset(&mut c, &mb) == Gate::TRUE, a.is_subset(&b));
        assert_eq!(ma.equal(&mut c, &mb) == Gate::TRUE, a == b);
        assert_eq!(ma.some(&mut c) == Gate::TRUE, !a.is_empty());
        assert_eq!(ma.no(&mut c) == Gate::TRUE, a.is_empty());
        assert_eq!(ma.lone(&mut c) == Gate::TRUE, a.len() <= 1);
        assert_eq!(ma.one(&mut c) == Gate::TRUE, a.len() == 1);
        // 定数式は必ず定数ゲートに畳み込まれる。
        for g in [
            ma.subset(&mut c, &mb),
            ma.equal(&mut c, &mb),
            ma.some(&mut c),
            ma.lone(&mut c),
            ma.one(&mut c),
        ] {
            assert!(c.const_value(g).is_some());
        }

        // join / product（別の arity と）
        let kb = 1 + rng.below(3);
        let b2 = random_rel(&mut rng, n, kb);
        let mb2 = const_matrix(n, kb, &b2);
        if ka + kb >= 3 {
            assert_eq!(to_rel(&ma.join(&mut c, &mb2)), r_join(&a, &b2));
        }
        if ka + kb <= 4 {
            assert_eq!(to_rel(&ma.product(&mut c, &mb2)), r_product(&a, &b2));
        }
        if ka == 1 {
            assert_eq!(
                to_rel(&BoolMatrix::dom_restrict(&ma, &mut c, &mb2)),
                r_dom(&a, &b2)
            );
        }
        if kb == 1 {
            assert_eq!(
                to_rel(&BoolMatrix::ran_restrict(&ma, &mut c, &mb2)),
                r_ran(&a, &b2)
            );
        }

        // ite（条件が定数）
        let t = BoolMatrix::ite(Gate::TRUE, &mut c, &ma, &mb);
        assert_eq!(to_rel(&t), a);
        let f = BoolMatrix::ite(Gate::FALSE, &mut c, &ma, &mb);
        assert_eq!(to_rel(&f), b);
    }
}

#[test]
fn constant_binary_relations() {
    let mut rng = Rng::new(11);
    for _ in 0..300 {
        let n = 1 + rng.below(6);
        let mut c = Circuit::new();
        let r = random_rel(&mut rng, n, 2);
        let m = const_matrix(n, 2, &r);
        assert_eq!(to_rel(&m.transpose()), r_transpose(&r));
        let cl = r_closure(&r);
        assert_eq!(to_rel(&m.closure(&mut c)), cl);
        let rc: Rel = cl.union(&r_iden(n)).cloned().collect();
        assert_eq!(to_rel(&m.refl_closure(&mut c)), rc);
    }
}

#[test]
fn closure_of_long_chain_is_exact() {
    // 0 -> 1 -> … -> n-1 -> 0（長さ n の閉路）。n ごとに反復回数の境界を踏む。
    for n in 1..=17usize {
        let mut c = Circuit::new();
        let edges: Vec<Vec<usize>> = (0..n).map(|i| vec![i, (i + 1) % n]).collect();
        let m = BoolMatrix::constant(n, 2, &edges);
        let cl = m.closure(&mut c);
        assert_eq!(cl.len(), n * n, "n={n}: 閉路の閉包は全組");
        // 開いた鎖: 端から端まで届く（最長の道 n-1）。
        let chain: Vec<Vec<usize>> = (0..n.saturating_sub(1)).map(|i| vec![i, i + 1]).collect();
        let m = BoolMatrix::constant(n, 2, &chain);
        let cl = m.closure(&mut c);
        assert_eq!(cl.len(), n * (n - 1) / 2, "n={n}: 鎖の閉包");
        if n >= 2 {
            assert_eq!(cl.get(&[0, n - 1]), Gate::TRUE);
        }
    }
}

// ---------------------------------------------------------------- (b) 記号的テスト

enum SymOut {
    Rel(BoolMatrix),
    F(Gate),
}
enum RefOut {
    Rel(Rel),
    B(bool),
}

/// オペランドのセルごとに入力を持たせた行列を作り、与えた代入ごとに結果を参照実装と比べる。
fn check(
    n: usize,
    arities: &[usize],
    assignments: &mut dyn Iterator<Item = u64>,
    sym: &dyn Fn(&mut Circuit, &[BoolMatrix]) -> SymOut,
    reference: &dyn Fn(&[Rel]) -> RefOut,
) {
    let mut c = Circuit::new();
    let mut ms = Vec::new();
    for &k in arities {
        let mut m = BoolMatrix::empty(n, k);
        for t in all_tuples(n, k) {
            let g = c.input();
            m.set(&t, g);
        }
        ms.push(m);
    }
    let total: usize = arities.iter().map(|&k| n.pow(k as u32)).sum();
    assert!(total <= 64);
    let out = sym(&mut c, &ms);
    for bits in assignments {
        let f = |id: InputId| bits >> id.index() & 1 == 1;
        let mut off = 0;
        let mut rels = Vec::new();
        for &k in arities {
            let ts = all_tuples(n, k);
            let r: Rel = ts
                .iter()
                .enumerate()
                .filter(|(i, _)| bits >> (off + i) & 1 == 1)
                .map(|(_, t)| t.clone())
                .collect();
            off += ts.len();
            rels.push(r);
        }
        match (&out, reference(&rels)) {
            (SymOut::Rel(m), RefOut::Rel(want)) => {
                let arity = want.iter().next().map(|t| t.len());
                if let Some(a) = arity {
                    assert_eq!(m.arity(), a);
                }
                for t in all_tuples(n, m.arity()) {
                    assert_eq!(
                        c.eval(m.get(&t), &f),
                        want.contains(&t),
                        "n={n} arities={arities:?} bits={bits:b} tuple={t:?}"
                    );
                }
            }
            (SymOut::F(g), RefOut::B(want)) => {
                assert_eq!(
                    c.eval(*g, &f),
                    want,
                    "n={n} arities={arities:?} bits={bits:b}"
                );
            }
            _ => panic!("結果の種類が合わない"),
        }
    }
}

fn exhaustive(total: usize) -> impl Iterator<Item = u64> {
    0..(1u64 << total)
}

fn total_bits(n: usize, arities: &[usize]) -> usize {
    arities.iter().map(|&k| n.pow(k as u32)).sum()
}

#[test]
fn symbolic_binary_ops() {
    let configs = [
        (2, 1, 1),
        (2, 1, 2),
        (2, 2, 1),
        (2, 2, 2),
        (2, 1, 3),
        (2, 3, 1),
        (2, 2, 3),
        (3, 1, 1),
        (3, 1, 2),
        (3, 2, 1),
    ];
    for (n, ka, kb) in configs {
        let ar = [ka, kb];
        let tb = total_bits(n, &ar);
        if ka == kb {
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(m[0].union(c, &m[1])),
                &|r| RefOut::Rel(r[0].union(&r[1]).cloned().collect()),
            );
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(m[0].inter(c, &m[1])),
                &|r| RefOut::Rel(r[0].intersection(&r[1]).cloned().collect()),
            );
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(m[0].diff(c, &m[1])),
                &|r| RefOut::Rel(r[0].difference(&r[1]).cloned().collect()),
            );
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(m[0].override_(c, &m[1])),
                &|r| RefOut::Rel(r_override(&r[0], &r[1])),
            );
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::F(m[0].subset(c, &m[1])),
                &|r| RefOut::B(r[0].is_subset(&r[1])),
            );
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::F(m[0].equal(c, &m[1])),
                &|r| RefOut::B(r[0] == r[1]),
            );
        }
        if ka + kb >= 3 && ka + kb <= 5 {
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(m[0].join(c, &m[1])),
                &|r| RefOut::Rel(r_join(&r[0], &r[1])),
            );
        }
        if ka + kb <= 4 {
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(m[0].product(c, &m[1])),
                &|r| RefOut::Rel(r_product(&r[0], &r[1])),
            );
        }
        if ka == 1 {
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(BoolMatrix::dom_restrict(&m[0], c, &m[1])),
                &|r| RefOut::Rel(r_dom(&r[0], &r[1])),
            );
        }
        if kb == 1 {
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(BoolMatrix::ran_restrict(&m[0], c, &m[1])),
                &|r| RefOut::Rel(r_ran(&r[0], &r[1])),
            );
        }
    }
}

#[test]
fn symbolic_unary_ops() {
    for (n, k) in [(2, 1), (3, 1), (2, 2), (3, 2), (2, 3), (4, 1)] {
        let ar = [k];
        let tb = total_bits(n, &ar);
        check(
            n,
            &ar,
            &mut exhaustive(tb),
            &|c, m| SymOut::F(m[0].some(c)),
            &|r| RefOut::B(!r[0].is_empty()),
        );
        check(
            n,
            &ar,
            &mut exhaustive(tb),
            &|c, m| SymOut::F(m[0].no(c)),
            &|r| RefOut::B(r[0].is_empty()),
        );
        check(
            n,
            &ar,
            &mut exhaustive(tb),
            &|c, m| SymOut::F(m[0].lone(c)),
            &|r| RefOut::B(r[0].len() <= 1),
        );
        check(
            n,
            &ar,
            &mut exhaustive(tb),
            &|c, m| SymOut::F(m[0].one(c)),
            &|r| RefOut::B(r[0].len() == 1),
        );
        if k == 2 {
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|_, m| SymOut::Rel(m[0].transpose()),
                &|r| RefOut::Rel(r_transpose(&r[0])),
            );
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(m[0].closure(c)),
                &|r| RefOut::Rel(r_closure(&r[0])),
            );
            check(
                n,
                &ar,
                &mut exhaustive(tb),
                &|c, m| SymOut::Rel(m[0].refl_closure(c)),
                &|r| RefOut::Rel(r_closure(&r[0]).union(&r_iden(n)).cloned().collect()),
            );
        }
    }
}

#[test]
fn symbolic_closure_n4_exhaustive() {
    // n = 4: 16 セル、65536 通りすべて。ちょうど 2 回の二乗で長さ 4 に届く境界。
    let ar = [2];
    check(
        4,
        &ar,
        &mut exhaustive(16),
        &|c, m| SymOut::Rel(m[0].closure(c)),
        &|r| RefOut::Rel(r_closure(&r[0])),
    );
}

#[test]
fn symbolic_closure_random_larger_n() {
    // n = 5, 6, 7: 反復回数が 2 の冪でない境界。疎な乱数割り当てで BFS と比較。
    let mut rng = Rng::new(99);
    for n in [5usize, 6, 7] {
        let ar = [2];
        let mask_bits = n * n;
        let samples: Vec<u64> = (0..1500)
            .map(|_| {
                // 疎め（各セル約 1/8〜1/4）にして長い道ができやすくする。
                let mut v = 0u64;
                for i in 0..mask_bits {
                    if rng.below(8) < 2 {
                        v |= 1 << i;
                    }
                }
                v
            })
            .collect();
        check(
            n,
            &ar,
            &mut samples.into_iter(),
            &|c, m| SymOut::Rel(m[0].closure(c)),
            &|r| RefOut::Rel(r_closure(&r[0])),
        );
    }
}

#[test]
fn symbolic_ite() {
    // オペランド: a, b（arity k）と条件用の arity 1 の集合（セル 0 を条件に使う）。
    for (n, k) in [(2, 1), (2, 2), (3, 1)] {
        let ar = [k, k, 1];
        let tb = total_bits(n, &ar);
        check(
            n,
            &ar,
            &mut exhaustive(tb),
            &|c, m| {
                let cond = m[2].get(&[0]);
                SymOut::Rel(BoolMatrix::ite(cond, c, &m[0], &m[1]))
            },
            &|r| {
                if r[2].contains(&vec![0]) {
                    RefOut::Rel(r[0].clone())
                } else {
                    RefOut::Rel(r[1].clone())
                }
            },
        );
    }
}

#[test]
fn mixed_constant_and_symbolic() {
    // 下界（定数 TRUE）と可変セルが混在しても正しい: iden ++ r、`one` の定数併用。
    let ar = [2];
    check(
        3,
        &ar,
        &mut exhaustive(9),
        &|c, m| SymOut::Rel(BoolMatrix::iden(3).override_(c, &m[0])),
        &|r| RefOut::Rel(r_override(&r_iden(3), &r[0])),
    );
    check(
        3,
        &ar,
        &mut exhaustive(9),
        &|c, m| {
            let j = BoolMatrix::univ(3).join(c, &m[0]);
            SymOut::F(j.one(c))
        },
        &|r| {
            let u: Rel = (0..3).map(|i| vec![i]).collect();
            RefOut::B(r_join(&u, &r[0]).len() == 1)
        },
    );
}

// ---------------------------------------------------------------- (c) SAT との結合

fn symbolic_relation(c: &mut Circuit, n: usize) -> (BoolMatrix, Vec<Gate>) {
    let mut m = BoolMatrix::empty(n, 2);
    let mut ins = Vec::new();
    for t in all_tuples(n, 2) {
        let g = c.input();
        ins.push(g);
        m.set(&t, g);
    }
    (m, ins)
}

fn decode(c: &Circuit, enc: &CnfEncoder, b: &BatSatBackend, n: usize, ins: &[Gate]) -> Rel {
    all_tuples(n, 2)
        .into_iter()
        .zip(ins)
        .filter(|&(_, &g)| {
            enc.input_lit(c.input_id(g).unwrap())
                .and_then(|l| b.value(l))
                .unwrap_or(false)
        })
        .map(|(t, _)| t)
        .collect()
}

#[test]
fn nonempty_acyclic_total_relation_is_unsat() {
    let n = 3;
    let mut c = Circuit::new();
    let (r, _) = symbolic_relation(&mut c, n);
    let some_r = r.some(&mut c);
    let cl = r.closure(&mut c);
    let loops = cl.inter(&mut c, &BoolMatrix::iden(n));
    let acyclic = loops.no(&mut c);
    // 全原子に後続がある: all a | some a.r
    let mut total = Vec::new();
    for a in 0..n {
        let single = BoolMatrix::constant(n, 1, &[vec![a]]);
        let succ = single.join(&mut c, &r);
        total.push(succ.some(&mut c));
    }
    let total = c.and(&total);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    for g in [some_r, acyclic, total] {
        enc.assert_true(&c, &mut b, g);
    }
    assert_eq!(b.solve(&[]), SatResult::Unsat);
}

#[test]
fn nonempty_acyclic_relation_is_sat_and_decodes() {
    for n in [3usize, 4, 5] {
        let mut c = Circuit::new();
        let (r, ins) = symbolic_relation(&mut c, n);
        let some_r = r.some(&mut c);
        let cl = r.closure(&mut c);
        let loops = cl.inter(&mut c, &BoolMatrix::iden(n));
        let acyclic = loops.no(&mut c);
        let mut b = BatSatBackend::new();
        let mut enc = CnfEncoder::new();
        enc.assert_true(&c, &mut b, some_r);
        enc.assert_true(&c, &mut b, acyclic);
        assert_eq!(b.solve(&[]), SatResult::Sat);
        let rel = decode(&c, &enc, &b, n, &ins);
        assert!(!rel.is_empty());
        let cl = r_closure(&rel);
        assert!(
            cl.iter().all(|t| t[0] != t[1]),
            "n={n}: 復元した関係に閉路がある: {rel:?}"
        );
    }
}

#[test]
fn total_relation_without_acyclicity_is_sat() {
    // 全域（各原子に後続）だけなら、恒等関係などが解になる。
    let n = 3;
    let mut c = Circuit::new();
    let (r, ins) = symbolic_relation(&mut c, n);
    let mut total = Vec::new();
    for a in 0..n {
        let single = BoolMatrix::constant(n, 1, &[vec![a]]);
        let succ = single.join(&mut c, &r);
        total.push(succ.some(&mut c));
    }
    let total = c.and(&total);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, total);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    let rel = decode(&c, &enc, &b, n, &ins);
    for a in 0..n {
        assert!(rel.iter().any(|t| t[0] == a), "原子 {a} に後続が無い");
    }
}

// ---------------------------------------------------------------- 翻訳の高速化の確かめ

#[test]
fn join_larger_universe_matches_reference() {
    // 右の行列を範囲で引く join（先頭原子ごとの連続した区間）。宇宙を大きくし、疎・密・左が 1 つだけの場合を総当たりと比べる。
    let mut rng = Rng::new(11);
    for _ in 0..60 {
        let n = 5 + rng.below(8);
        let (ka, kb) = [(1, 2), (2, 1), (2, 2), (1, 3), (3, 1), (2, 3), (3, 2)][rng.below(7)];
        let mut c = Circuit::new();
        let a = random_rel(&mut rng, n, ka);
        let b = random_rel(&mut rng, n, kb);
        let (ma, mb) = (const_matrix(n, ka, &a), const_matrix(n, kb, &b));
        assert_eq!(
            to_rel(&ma.join(&mut c, &mb)),
            r_join(&a, &b),
            "n={n} ka={ka} kb={kb}"
        );
        // 左が 1 つのタプルだけ（量化子の束縛のかたち）
        for x in a.iter().take(3) {
            let one: Rel = std::iter::once(x.clone()).collect();
            let m1 = const_matrix(n, ka, &one);
            assert_eq!(to_rel(&m1.join(&mut c, &mb)), r_join(&one, &b));
        }
        // 右の最後の原子・最初の原子（添字の境界）
        let edge: Rel = [vec![n - 1; kb], vec![0; kb]].into_iter().collect();
        let me = const_matrix(n, kb, &edge);
        assert_eq!(to_rel(&ma.join(&mut c, &me)), r_join(&a, &edge));
    }
}

#[test]
fn cloned_matrix_is_copy_on_write() {
    // セルは複製で共有する。複製のほうを書き換えても元は変わらない（逆も）。
    let mut c = Circuit::new();
    let x = c.input();
    let mut a = BoolMatrix::empty(3, 2);
    a.set(&[0, 1], x);
    a.set(&[2, 2], Gate::TRUE);
    let snapshot = a.iter().collect::<Vec<_>>();
    let mut b = a.clone();
    assert_eq!(a, b);
    b.set(&[1, 1], Gate::TRUE);
    b.set(&[0, 1], Gate::FALSE);
    assert_eq!(
        a.iter().collect::<Vec<_>>(),
        snapshot,
        "複製の書き換えが元に伝わった"
    );
    assert_ne!(a, b);
    assert_eq!(b.get(&[0, 1]), Gate::FALSE);
    assert_eq!(b.get(&[1, 1]), Gate::TRUE);
    assert_eq!(a.get(&[0, 1]), x);
    assert_eq!(a.get(&[1, 1]), Gate::FALSE);
    // 元のほうを書き換えても複製は変わらない
    let b_snapshot = b.iter().collect::<Vec<_>>();
    a.set(&[1, 0], Gate::TRUE);
    assert_eq!(b.iter().collect::<Vec<_>>(), b_snapshot);
    // 存在しないセルを FALSE にしても何も起きない
    let before = a.clone();
    a.set(&[2, 0], Gate::FALSE);
    assert_eq!(a, before);
}

#[test]
fn union_with_empty_keeps_content_and_symbolic_cells() {
    let mut c = Circuit::new();
    let (x, y) = (c.input(), c.input());
    let mut a = BoolMatrix::empty(2, 2);
    a.set(&[0, 0], x);
    a.set(&[1, 0], y);
    let e = BoolMatrix::empty(2, 2);
    assert_eq!(a.union(&mut c, &e), a);
    assert_eq!(e.union(&mut c, &a), a);
    assert_eq!(e.union(&mut c, &e), e);
}

#[test]
fn symbolic_join_matches_reference_on_random_assignments() {
    // 記号の関係どうしの join: ランダムな入力の割り当てで、各セルのゲートが関係の結合と一致する。
    let mut rng = Rng::new(23);
    for n in [3usize, 4, 6] {
        let mut c = Circuit::new();
        let (a, _) = symbolic_relation(&mut c, n);
        let (b, _) = symbolic_relation(&mut c, n);
        let j = a.join(&mut c, &b);
        for _ in 0..200 {
            let bits: Vec<bool> = (0..c.num_inputs()).map(|_| rng.below(3) == 0).collect();
            let vals = c.eval_all(&|id: InputId| bits[id.index()]);
            let rel_of = |m: &BoolMatrix| -> Rel {
                m.iter()
                    .filter(|(_, g)| vals[g.index()] ^ g.is_negated())
                    .map(|(t, _)| t)
                    .collect()
            };
            assert_eq!(rel_of(&j), r_join(&rel_of(&a), &rel_of(&b)), "n={n}");
        }
    }
}

#[test]
fn is_empty_and_len_follow_the_non_false_cells() {
    let e = BoolMatrix::empty(3, 2);
    assert!(e.is_empty());
    assert_eq!(e.len(), 0);
    let m = BoolMatrix::from_tuples(3, 2, &[vec![0, 1], vec![2, 2]], Gate::TRUE);
    assert!(!m.is_empty());
    assert_eq!(m.len(), 2);
    // FALSE のセルは数えない
    let f = BoolMatrix::from_tuples(3, 2, &[vec![0, 1]], Gate::FALSE);
    assert!(f.is_empty());
}
