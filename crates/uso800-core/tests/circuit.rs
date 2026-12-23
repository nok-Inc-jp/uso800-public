use uso800_core::circuit::{Circuit, Gate, InputId, Node};

/// 小さな xorshift 乱数。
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

#[test]
fn constants() {
    let c = Circuit::new();
    assert_eq!(!Gate::FALSE, Gate::TRUE);
    assert_eq!(c.const_value(Gate::FALSE), Some(false));
    assert_eq!(c.const_value(Gate::TRUE), Some(true));
    assert_eq!(c.ff(), Gate::FALSE);
    assert_eq!(c.tt(), Gate::TRUE);
    assert_eq!(c.num_nodes(), 1);
}

#[test]
fn inputs_are_numbered_in_order() {
    let mut c = Circuit::new();
    let a = c.input();
    let b = c.input();
    assert_eq!(c.num_inputs(), 2);
    assert_eq!(c.input_id(a).unwrap().index(), 0);
    assert_eq!(c.input_id(b).unwrap().index(), 1);
    assert_eq!(c.input_id(!a), None);
    assert_eq!(c.const_value(a), None);
    assert!(matches!(c.node(a), Node::Input(_)));
}

#[test]
fn and_normalisation_rules() {
    let mut c = Circuit::new();
    let a = c.input();
    let b = c.input();
    let d = c.input();
    // 空 → TRUE、1 個 → その子
    assert_eq!(c.and(&[]), Gate::TRUE);
    assert_eq!(c.or(&[]), Gate::FALSE);
    assert_eq!(c.and(&[a]), a);
    // TRUE を捨てる
    assert_eq!(c.and(&[a, Gate::TRUE]), a);
    assert_eq!(c.and(&[Gate::TRUE, Gate::TRUE]), Gate::TRUE);
    // FALSE があれば FALSE
    assert_eq!(c.and(&[a, b, Gate::FALSE]), Gate::FALSE);
    // 重複除去
    assert_eq!(c.and(&[a, a]), a);
    let ab = c.and2(a, b);
    assert_eq!(c.and(&[a, b, a, b]), ab);
    // x と !x
    assert_eq!(c.and(&[a, !a]), Gate::FALSE);
    assert_eq!(c.and(&[a, b, d, !b]), Gate::FALSE);
    assert_eq!(c.or(&[a, !a]), Gate::TRUE);
    // 平坦化: and(and(a,b), d) == and(a,b,d)
    let abd = c.and(&[a, b, d]);
    assert_eq!(c.and2(ab, d), abd);
    if let Node::And(ch) = c.node(abd) {
        assert_eq!(ch.len(), 3);
        assert!(ch.windows(2).all(|w| w[0] < w[1]), "ソート済み・重複なし");
    } else {
        panic!("AND ノードのはず");
    }
    // 平坦化された先で補元が見つかる
    assert_eq!(c.and2(ab, !a), Gate::FALSE);
    // 否定つき AND は平坦化されない
    let nab = !ab;
    let x = c.and2(nab, d);
    match c.node(x) {
        Node::And(ch) => assert_eq!(ch.len(), 2),
        _ => panic!(),
    }
}

#[test]
fn sharing() {
    let mut c = Circuit::new();
    let a = c.input();
    let b = c.input();
    let x = c.and2(a, b);
    let n = c.num_nodes();
    assert_eq!(c.and2(a, b), x);
    assert_eq!(c.and2(b, a), x);
    assert_eq!(c.and(&[b, a, b]), x);
    assert_eq!(c.num_nodes(), n);
    // OR も共有される
    let o = c.or2(a, b);
    let n = c.num_nodes();
    assert_eq!(c.or2(b, a), o);
    assert_eq!(c.num_nodes(), n);
}

#[test]
fn de_morgan_or() {
    let mut c = Circuit::new();
    let a = c.input();
    let b = c.input();
    let o = c.or2(a, b);
    let n = c.and2(!a, !b);
    assert_eq!(o, !n);
    assert!(o.is_negated());
    assert_eq!(c.not(o), n);
    for bits in 0..4u32 {
        let f = |id: InputId| bits >> id.index() & 1 == 1;
        let (va, vb) = (f(c.input_id(a).unwrap()), f(c.input_id(b).unwrap()));
        assert_eq!(c.eval(o, &f), va || vb);
    }
}

#[test]
fn derived_connectives_truth_tables() {
    let mut c = Circuit::new();
    let a = c.input();
    let b = c.input();
    let s = c.input();
    let imp = c.implies(a, b);
    let x = c.xor(a, b);
    let e = c.iff(a, b);
    let i = c.ite(s, a, b);
    for bits in 0..8u32 {
        let f = |id: InputId| bits >> id.index() & 1 == 1;
        let (va, vb, vs) = (bits & 1 == 1, bits >> 1 & 1 == 1, bits >> 2 & 1 == 1);
        assert_eq!(c.eval(imp, &f), !va || vb);
        assert_eq!(c.eval(x, &f), va ^ vb);
        assert_eq!(c.eval(e, &f), va == vb);
        assert_eq!(c.eval(i, &f), if vs { va } else { vb });
    }
    assert_eq!(c.ite(s, a, a), a);
}

/// 素朴な再帰評価（小さい回路用）。
fn naive(c: &Circuit, g: Gate, f: &dyn Fn(InputId) -> bool) -> bool {
    let v = match c.node(g) {
        Node::Const => false,
        Node::Input(id) => f(*id),
        Node::And(ch) => ch.iter().all(|&x| naive(c, x, f)),
    };
    v ^ g.is_negated()
}

#[test]
fn eval_matches_naive_on_random_circuits() {
    let mut rng = Rng::new(1);
    for _ in 0..200 {
        let mut c = Circuit::new();
        let n_in = 1 + rng.below(6);
        let mut pool: Vec<Gate> = (0..n_in).map(|_| c.input()).collect();
        pool.push(Gate::TRUE);
        for _ in 0..(5 + rng.below(30)) {
            let pick = |rng: &mut Rng, pool: &Vec<Gate>| {
                let g = pool[rng.below(pool.len())];
                if rng.below(2) == 0 { g } else { !g }
            };
            let a = pick(&mut rng, &pool);
            let b = pick(&mut rng, &pool);
            let d = pick(&mut rng, &pool);
            let g = match rng.below(6) {
                0 => c.and2(a, b),
                1 => c.or2(a, b),
                2 => c.xor(a, b),
                3 => c.ite(a, b, d),
                4 => c.and(&[a, b, d]),
                _ => c.implies(a, b),
            };
            pool.push(g);
        }
        let root = *pool.last().unwrap();
        for bits in 0..(1u32 << n_in) {
            let f = |id: InputId| bits >> id.index() & 1 == 1;
            for &g in pool.iter().rev().take(5) {
                assert_eq!(c.eval(g, &f), naive(&c, g, &f));
            }
            assert_eq!(c.eval(root, &f), naive(&c, root, &f));
        }
    }
}

#[test]
fn deep_chain_does_not_overflow_stack() {
    let mut c = Circuit::new();
    let mut g = c.input();
    // or と and を交互に重ねる（否定つき参照は平坦化されないので幅は 2〜3 のまま）。
    for i in 0..100_000 {
        let x = c.input();
        g = if i % 2 == 0 {
            c.or2(g, x)
        } else {
            c.and2(g, x)
        };
    }
    assert!(c.num_nodes() >= 100_000);
    // 全入力 true なら全体が true、全入力 false なら最初の and で false。
    assert!(c.eval(g, &|_| true));
    assert!(!c.eval(g, &|_| false));
}

#[test]
fn cardinality_helpers_exhaustive() {
    for n in 0..=6usize {
        let mut c = Circuit::new();
        let xs: Vec<Gate> = (0..n).map(|_| c.input()).collect();
        for k in 0..=(n + 2) {
            let am = c.at_most(&xs, k);
            let al = c.at_least(&xs, k);
            let ex = c.exactly(&xs, k);
            for bits in 0..(1u32 << n) {
                let cnt = bits.count_ones() as usize;
                let f = |id: InputId| bits >> id.index() & 1 == 1;
                assert_eq!(
                    c.eval(am, &f),
                    cnt <= k,
                    "at_most n={n} k={k} bits={bits:b}"
                );
                assert_eq!(
                    c.eval(al, &f),
                    cnt >= k,
                    "at_least n={n} k={k} bits={bits:b}"
                );
                assert_eq!(
                    c.eval(ex, &f),
                    cnt == k,
                    "exactly n={n} k={k} bits={bits:b}"
                );
            }
        }
    }
}

#[test]
fn cardinality_on_non_input_gates() {
    // 入力そのものでなく、否定や複合ゲートに対しても動く。
    let mut c = Circuit::new();
    let a = c.input();
    let b = c.input();
    let d = c.input();
    let ab = c.and2(a, b);
    let gs = [ab, !d, a, Gate::TRUE];
    let ex = c.exactly(&gs, 2);
    for bits in 0..8u32 {
        let f = |id: InputId| bits >> id.index() & 1 == 1;
        let cnt = gs.iter().filter(|&&g| c.eval(g, &f)).count();
        assert_eq!(c.eval(ex, &f), cnt == 2);
    }
}

#[test]
fn long_or_chain_is_not_quadratic() {
    // g = or(g, x) を 10 万回。平坦化に上限が無いと二乗の時間・メモリになる。
    let mut c = Circuit::new();
    let mut g = c.input();
    for _ in 0..100_000 {
        let x = c.input();
        g = c.or2(g, x);
    }
    assert!(c.num_nodes() < 300_000);
    assert!(!c.eval(g, &|_| false));
    assert!(c.eval(g, &|id| id.index() == 77_777));
}

#[test]
fn flatten_limit_keeps_semantics() {
    // 子が 64 個を超える AND を含んでも意味は変わらない。
    let mut c = Circuit::new();
    let xs: Vec<Gate> = (0..100).map(|_| c.input()).collect();
    let big = c.and(&xs);
    let y = c.input();
    let g = c.and2(big, y);
    assert!(c.eval(g, &|_| true));
    assert!(!c.eval(g, &|id| id.index() != 99));
    // 平坦化されなくても意味は矛盾（常に偽）。
    let contra = c.and2(big, !xs[3]);
    assert!(!c.eval(contra, &|_| true));
    assert!(!c.eval(contra, &|_| false));
}

// ---------------------------------------------------------------- 翻訳の高速化の確かめ（作業用の置き場・軽いハッシュ）

#[test]
fn and_or_match_truth_tables_with_scratch_reuse() {
    // `and`/`or`/`and2`/`or2` は内部の作業用の置き場を使い回す。呼び出しを混ぜても、結果は真理値表どおりで、
    // 引数の並べ替え・重複・否定の取り合わせによらず同じゲートになること。
    let mut rng = Rng::new(5);
    let mut c = Circuit::new();
    let ins: Vec<Gate> = (0..5).map(|_| c.input()).collect();
    for _ in 0..500 {
        let len = rng.below(6);
        let gs: Vec<Gate> = (0..len)
            .map(|_| {
                let g = ins[rng.below(ins.len())];
                if rng.below(2) == 0 { g } else { !g }
            })
            .collect();
        let a = c.and(&gs);
        let o = c.or(&gs);
        // 入れ子の呼び出しの間に別の呼び出しを挟んでも同じ
        let mut rev = gs.clone();
        rev.reverse();
        let junk = c.and2(ins[0], !ins[1]);
        let _ = c.or2(junk, ins[2]);
        assert_eq!(c.and(&rev), a);
        assert_eq!(c.or(&rev), o);
        assert_eq!(c.and(&gs), a, "同じ呼び出しは同じゲート");
        let negs: Vec<Gate> = gs.iter().map(|&g| !g).collect();
        assert_eq!(o, !c.and(&negs));
        if gs.len() == 2 {
            assert_eq!(c.and2(gs[0], gs[1]), a);
            assert_eq!(c.or2(gs[0], gs[1]), o);
        }
        for bits in 0..32u32 {
            let inputs = |id: InputId| (bits >> id.index()) & 1 == 1;
            let vals: Vec<bool> = gs.iter().map(|&g| c.eval(g, &inputs)).collect();
            assert_eq!(c.eval(a, &inputs), vals.iter().all(|&v| v));
            assert_eq!(c.eval(o, &inputs), vals.iter().any(|&v| v));
        }
    }
}

#[test]
fn hash_consing_shares_nodes_across_many_gates() {
    // 軽いハッシュ表でも、同じ内容の AND は 1 つのノードにまとまる（多数のゲートを作っても衝突で別ノードにならない）。
    let mut c = Circuit::new();
    let ins: Vec<Gate> = (0..40).map(|_| c.input()).collect();
    let mut first = Vec::new();
    for i in 0..40 {
        for j in (i + 1)..40 {
            first.push(c.and2(ins[i], !ins[j]));
        }
    }
    let nodes = c.num_nodes();
    let mut k = 0;
    for i in 0..40 {
        for j in (i + 1)..40 {
            assert_eq!(c.and2(!ins[j], ins[i]), first[k]);
            k += 1;
        }
    }
    assert_eq!(c.num_nodes(), nodes, "同じゲートを作り直しても増えない");
    // 回路の指紋は、同じ順に同じゲートを作れば同じ
    let build = || {
        let mut c = Circuit::new();
        let ins: Vec<Gate> = (0..6).map(|_| c.input()).collect();
        let a = c.and(&[ins[0], !ins[1], ins[2]]);
        let _ = c.or2(a, ins[3]);
        c.fingerprint()
    };
    assert_eq!(build(), build());
}
