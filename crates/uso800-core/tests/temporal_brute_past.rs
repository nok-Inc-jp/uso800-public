//! 過去の演算子・`releases`・連接 `;` の総当たりテスト（Round 16）。
//!
//! 小さな仕様（`one sig S { var p: lone S, var q: lone S }`。状態は命題 P = `some p`、Q = `some q` の 4 通り）の
//! すべてのトレース（長さ N の状態の列 × 戻り先 N 通り）について、
//!
//! - テストの中の**独立した意味**（ラッソを十分長く展開した有限の列の上の素直な評価）の答え
//! - 回路（翻訳器）が割り当てごとに出す答え
//! - 評価器（`Evaluator`）の答え
//! - SAT ソルバーの結果（成り立つトレースがあるか）
//!
//! が一致することを確かめる。式は種を固定した乱数で多数作る。展開の長さは 2 通りで求めて互いに一致することも見る
//! （過去の演算子の値が、輪を何周か回ると安定する、という前提の裏づけ）。

use std::collections::BTreeSet;

use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

#[derive(Clone, Debug)]
enum F {
    P,
    Q,
    Not(Box<F>),
    And(Box<F>, Box<F>),
    Or(Box<F>, Box<F>),
    Implies(Box<F>, Box<F>),
    Iff(Box<F>, Box<F>),
    Always(Box<F>),
    Eventually(Box<F>),
    After(Box<F>),
    Before(Box<F>),
    Once(Box<F>),
    Hist(Box<F>),
    Until(Box<F>, Box<F>),
    Releases(Box<F>, Box<F>),
    Since(Box<F>, Box<F>),
    Triggered(Box<F>, Box<F>),
    Seq(Box<F>, Box<F>),
}

use F::*;

fn b(f: F) -> Box<F> {
    Box::new(f)
}

impl F {
    fn uso(&self) -> String {
        match self {
            P => "some p".into(),
            Q => "some q".into(),
            Not(a) => format!("(not {})", a.uso()),
            And(a, c) => format!("({} and {})", a.uso(), c.uso()),
            Or(a, c) => format!("({} or {})", a.uso(), c.uso()),
            Implies(a, c) => format!("({} implies {})", a.uso(), c.uso()),
            Iff(a, c) => format!("({} iff {})", a.uso(), c.uso()),
            Always(a) => format!("(always {})", a.uso()),
            Eventually(a) => format!("(eventually {})", a.uso()),
            After(a) => format!("(after {})", a.uso()),
            Before(a) => format!("(before {})", a.uso()),
            Once(a) => format!("(once {})", a.uso()),
            Hist(a) => format!("(historically {})", a.uso()),
            Until(a, c) => format!("({} until {})", a.uso(), c.uso()),
            Releases(a, c) => format!("({} releases {})", a.uso(), c.uso()),
            Since(a, c) => format!("({} since {})", a.uso(), c.uso()),
            Triggered(a, c) => format!("({} triggered {})", a.uso(), c.uso()),
            Seq(a, c) => format!("({} ; {})", a.uso(), c.uso()),
        }
    }

    /// 過去の演算子の入れ子の深さ。
    fn past_depth(&self) -> usize {
        match self {
            P | Q => 0,
            Not(a) | Always(a) | Eventually(a) | After(a) => a.past_depth(),
            Before(a) | Once(a) | Hist(a) => 1 + a.past_depth(),
            Since(a, c) | Triggered(a, c) => 1 + a.past_depth().max(c.past_depth()),
            And(a, c)
            | Or(a, c)
            | Implies(a, c)
            | Iff(a, c)
            | Until(a, c)
            | Releases(a, c)
            | Seq(a, c) => a.past_depth().max(c.past_depth()),
        }
    }
}

/// 種を固定した乱数（xorshift64*）。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn generate(rng: &mut Rng, depth: usize) -> F {
    if depth == 0 || rng.below(7) == 0 {
        return if rng.below(2) == 0 { P } else { Q };
    }
    let d = depth - 1;
    match rng.below(17) {
        0 => Not(b(generate(rng, d))),
        1 => And(b(generate(rng, d)), b(generate(rng, d))),
        2 => Or(b(generate(rng, d)), b(generate(rng, d))),
        3 => Implies(b(generate(rng, d)), b(generate(rng, d))),
        4 => Iff(b(generate(rng, d)), b(generate(rng, d))),
        5 => Always(b(generate(rng, d))),
        6 => Eventually(b(generate(rng, d))),
        7 => After(b(generate(rng, d))),
        8 => Before(b(generate(rng, d))),
        9 => Once(b(generate(rng, d))),
        10 => Hist(b(generate(rng, d))),
        11 => Until(b(generate(rng, d)), b(generate(rng, d))),
        12 => Releases(b(generate(rng, d)), b(generate(rng, d))),
        13 => Since(b(generate(rng, d)), b(generate(rng, d))),
        14 => Triggered(b(generate(rng, d)), b(generate(rng, d))),
        15 => Seq(b(generate(rng, d)), b(generate(rng, d))),
        _ => Always(b(generate(rng, d))),
    }
}

/// 位置 `pos` の文字（P, Q）。
type Letter = (bool, bool);

/// ラッソ（`word` は N 個の文字、戻り先 `l`）を `k` 個の位置に展開した有限の列の上で、式の真理値表を作る。
/// 位置 `k - 1` の次は、輪の長さ `L = N - l` だけ戻った位置 `k - L`。
fn table(f: &F, word: &[Letter], l: usize, k: usize) -> Vec<bool> {
    let n = word.len();
    let len = n - l;
    let letter = |pos: usize| -> Letter {
        if pos < n {
            word[pos]
        } else {
            word[l + (pos - l) % len]
        }
    };
    let next = |pos: usize| if pos + 1 < k { pos + 1 } else { k - len };
    // 位置 pos から未来へたどる位置（繰り返しなし、たどる順）
    let reach = |pos: usize| -> Vec<usize> {
        let mut seen = vec![false; k];
        let mut out = vec![];
        let mut j = pos;
        while !seen[j] {
            seen[j] = true;
            out.push(j);
            j = next(j);
        }
        out
    };
    match f {
        P => (0..k).map(|i| letter(i).0).collect(),
        Q => (0..k).map(|i| letter(i).1).collect(),
        Not(a) => table(a, word, l, k).iter().map(|x| !x).collect(),
        And(a, c) => zip(a, c, word, l, k, |x, y| x && y),
        Or(a, c) => zip(a, c, word, l, k, |x, y| x || y),
        Implies(a, c) => zip(a, c, word, l, k, |x, y| !x || y),
        Iff(a, c) => zip(a, c, word, l, k, |x, y| x == y),
        After(a) => {
            let t = table(a, word, l, k);
            (0..k).map(|i| t[next(i)]).collect()
        }
        Always(a) => {
            let t = table(a, word, l, k);
            (0..k).map(|i| reach(i).iter().all(|&j| t[j])).collect()
        }
        Eventually(a) => {
            let t = table(a, word, l, k);
            (0..k).map(|i| reach(i).iter().any(|&j| t[j])).collect()
        }
        Until(a, c) => {
            let (x, y) = (table(a, word, l, k), table(c, word, l, k));
            (0..k)
                .map(|i| {
                    for j in reach(i) {
                        if y[j] {
                            return true;
                        }
                        if !x[j] {
                            return false;
                        }
                    }
                    false
                })
                .collect()
        }
        // a releases b = not (not a until not b)
        Releases(a, c) => {
            let (x, y) = (table(a, word, l, k), table(c, word, l, k));
            (0..k)
                .map(|i| {
                    for j in reach(i) {
                        if !y[j] {
                            return false;
                        }
                        if x[j] {
                            return true;
                        }
                    }
                    true
                })
                .collect()
        }
        Before(a) => {
            let t = table(a, word, l, k);
            (0..k).map(|i| i > 0 && t[i - 1]).collect()
        }
        Once(a) => {
            let t = table(a, word, l, k);
            (0..k).map(|i| t[..=i].iter().any(|&x| x)).collect()
        }
        Hist(a) => {
            let t = table(a, word, l, k);
            (0..k).map(|i| t[..=i].iter().all(|&x| x)).collect()
        }
        // a since b: ある j <= i で b(j)、かつ (j, i] で a
        Since(a, c) => {
            let (x, y) = (table(a, word, l, k), table(c, word, l, k));
            (0..k)
                .map(|i| (0..=i).any(|j| y[j] && (j + 1..=i).all(|m| x[m])))
                .collect()
        }
        // a triggered b: すべての j <= i で b(j) または (j, i] のどこかで a
        Triggered(a, c) => {
            let (x, y) = (table(a, word, l, k), table(c, word, l, k));
            (0..k)
                .map(|i| (0..=i).all(|j| y[j] || (j + 1..=i).any(|m| x[m])))
                .collect()
        }
        // a ; b = a and after b
        Seq(a, c) => {
            let (x, y) = (table(a, word, l, k), table(c, word, l, k));
            (0..k).map(|i| x[i] && y[next(i)]).collect()
        }
    }
}

fn zip(
    a: &F,
    c: &F,
    word: &[Letter],
    l: usize,
    k: usize,
    op: impl Fn(bool, bool) -> bool,
) -> Vec<bool> {
    let (x, y) = (table(a, word, l, k), table(c, word, l, k));
    x.iter().zip(&y).map(|(&p, &q)| op(p, q)).collect()
}

/// 無限の列の上の位置 0 での式の真理値（展開の長さを 2 通りにして、一致することも確かめる）。
fn oracle(f: &F, word: &[Letter], l: usize) -> bool {
    let n = word.len();
    let len = n - l;
    let d = f.past_depth();
    let k1 = n + (d + 2) * len;
    let k2 = n + (d + 4) * len;
    let (a, c) = (table(f, word, l, k1)[0], table(f, word, l, k2)[0]);
    assert_eq!(
        a,
        c,
        "展開の長さで答えが変わった: {} {word:?} loop {l}",
        f.uso()
    );
    a
}

fn all_words(n: usize) -> Vec<Vec<Letter>> {
    let mut out = vec![vec![]];
    for _ in 0..n {
        let mut next = vec![];
        for w in &out {
            for code in 0..4 {
                let mut w2 = w.clone();
                w2.push((code & 1 == 1, code & 2 == 2));
                next.push(w2);
            }
        }
        out = next;
    }
    out
}

fn letters_of(trace: &uso800_core::trace::Trace) -> Vec<Letter> {
    trace
        .states
        .iter()
        .map(|s| (!s.fields[0].is_empty(), !s.fields[1].is_empty()))
        .collect()
}

/// 式 `fs`（`run { f }` のコマンド）を、長さ `n` のすべてのトレースで総当たりする。
fn brute(n: usize, fs: &[F]) {
    brute_with(n, fs, "", None);
}

/// `prelude`（仕様の宣言）と、それが課す制約 `cons`（「どの位置でも成り立つ」: `always cons`）つきの総当たり。
/// 不変条件・操作の本体に過去の演算子があるとき、輪を回った位置でも成り立つ必要があることを確かめる。
fn brute_with(n: usize, fs: &[F], prelude: &str, cons: Option<&F>) {
    let mut src = String::from("one sig S { var p: lone S, var q: lone S }\n");
    src.push_str(prelude);
    let oracle = |f: &F, w: &[Letter], l: usize| -> bool {
        oracle(f, w, l) && cons.is_none_or(|c| oracle(&Always(b(c.clone())), w, l))
    };
    for f in fs {
        src.push_str(&format!("run {{ {} }} for 1 S, {n} steps\n", f.uso()));
    }
    let loaded = typeck::load("past", &src);
    assert!(!loaded.has_errors(), "{src}\n{:?}", loaded.diagnostics);
    let mut model = loaded.model.unwrap();
    model.options.symmetry = false;
    let words = all_words(n);
    for (i, f) in fs.iter().enumerate() {
        let p = prepare_command(&model, i).unwrap();
        assert!(p.unsupported().is_none(), "{}", f.uso());
        let ninp = p.num_inputs();
        assert!(ninp <= 14, "入力が多すぎます: {ninp}");
        // 正解: (語, 戻り先) の集合
        let mut expect: BTreeSet<(Vec<Letter>, usize)> = BTreeSet::new();
        for w in &words {
            for l in 0..n {
                if oracle(f, w, l) {
                    expect.insert((w.clone(), l));
                }
            }
        }
        // 回路
        let mut got: BTreeSet<(Vec<Letter>, usize)> = BTreeSet::new();
        let mut assign = vec![false; ninp];
        for mask in 0u64..(1u64 << ninp) {
            for (bit, a) in assign.iter_mut().enumerate() {
                *a = (mask >> bit) & 1 == 1;
            }
            let (root, trace, sk) = p.eval_under_trace(&assign).unwrap();
            let Some(trace) = trace else {
                assert!(!root, "{}: トレースがないのに根が真", f.uso());
                continue;
            };
            let word = letters_of(&trace);
            // 評価器は、どの割り当てでも正解と一致する
            let verdict = p.verify_trace(Some(&trace), &sk).unwrap();
            assert_eq!(
                verdict.ok,
                oracle(f, &word, trace.loop_to),
                "{}: 評価器が正解と違う（{word:?} loop {}）",
                f.uso(),
                trace.loop_to
            );
            if root {
                got.insert((word, trace.loop_to));
            }
        }
        assert_eq!(
            got,
            expect,
            "{}（steps {n}）: 回路が成り立つトレースの集合が正解と違う",
            f.uso()
        );
        // SAT ソルバー
        let mut backend = BatSatBackend::new();
        let o = p.solve(&mut backend);
        match o.kind {
            OutcomeKind::Sat(_) => assert!(!expect.is_empty(), "{}: SAT だが正解は空", f.uso()),
            OutcomeKind::Unsat => {
                assert!(expect.is_empty(), "{}: UNSAT だが正解は空でない", f.uso())
            }
            other => panic!("{}: 予期しない結果 {other:?}", f.uso()),
        }
    }
}

fn random_batch(seed: u64, n: usize, count: usize, depth: usize) {
    let mut rng = Rng(seed);
    let mut fs = Vec::new();
    while fs.len() < count {
        let f = generate(&mut rng, depth);
        if f.past_depth() <= 3 {
            fs.push(f);
        }
    }
    for chunk in fs.chunks(10) {
        brute(n, chunk);
    }
}

#[test]
fn hand_written_operators() {
    // 意味の確認（手で書いた式）。過去の演算子 1 つずつと、`releases`・`;`
    let fs = vec![
        Before(b(P)),
        Once(b(P)),
        Hist(b(P)),
        Since(b(P), b(Q)),
        Triggered(b(P), b(Q)),
        Releases(b(P), b(Q)),
        Seq(b(P), b(Q)),
        Always(b(Implies(b(P), b(Once(b(Q)))))),
        Always(b(Implies(b(Q), b(Before(b(Not(b(Q)))))))),
        Eventually(b(And(b(P), b(Hist(b(Not(b(Q)))))))),
        Until(b(Once(b(P))), b(Hist(b(Q)))),
        // 過去の演算子の入れ子（輪を何周かしないと値が安定しない）
        Always(b(Once(b(Hist(b(P)))))),
        Eventually(b(Hist(b(Once(b(And(b(P), b(Not(b(Q)))))))))),
        Always(b(Since(b(Once(b(P))), b(Hist(b(Q)))))),
    ];
    for n in 1..=3 {
        brute(n, &fs);
    }
}

#[test]
fn random_formulas_steps_1_to_3() {
    random_batch(0x5eed_0016_0001, 1, 60, 4);
    random_batch(0x5eed_0016_0002, 2, 120, 4);
    random_batch(0x5eed_0016_0003, 3, 120, 4);
}

#[test]
fn random_formulas_steps_4() {
    random_batch(0x5eed_0016_0004, 4, 20, 3);
}

/// 不変条件に過去の演算子がある仕様（`invariant { I }` は `always I`）。輪を回った位置でも `I` が成り立つ必要がある。
#[test]
fn invariants_with_past_operators() {
    let mut rng = Rng(0x5eed_0016_0005);
    for n in 1..=3 {
        for _ in 0..(if n == 3 { 8 } else { 12 }) {
            let mut inv = generate(&mut rng, 3);
            while inv.past_depth() == 0 || inv.past_depth() > 2 {
                inv = generate(&mut rng, 3);
            }
            let fs: Vec<F> = (0..6)
                .map(|_| generate(&mut rng, 3))
                .filter(|f| f.past_depth() <= 3)
                .collect();
            brute_with(
                n,
                &fs,
                &format!("invariant {{ {} }}\n", inv.uso()),
                Some(&inv),
            );
        }
    }
    // 手書き: 「Q になったら、それより前に P があった」
    let inv = Implies(b(Q), b(Once(b(P))));
    let fs = vec![
        Eventually(b(Q)),
        P,
        Always(b(Not(b(P)))),
        Eventually(b(And(b(P), b(Q)))),
    ];
    for n in 1..=3 {
        brute_with(
            n,
            &fs,
            &format!("invariant {{ {} }}\n", inv.uso()),
            Some(&inv),
        );
    }
}

/// 操作の本体に過去の演算子がある仕様。`stutter` を禁じて、毎回の遷移が操作（P を反転し、Q を保つ）であること、
/// つまり `always (G and (after P iff not P) and (after Q iff Q))` を、輪を回った位置でも確かめる。
#[test]
fn actions_with_past_operators() {
    let mut rng = Rng(0x5eed_0016_0006);
    for n in 1..=3 {
        for _ in 0..(if n == 3 { 8 } else { 14 }) {
            let mut g = generate(&mut rng, 3);
            while g.past_depth() == 0 || g.past_depth() > 2 {
                g = generate(&mut rng, 3);
            }
            let cons = And(
                b(g.clone()),
                b(And(
                    b(Iff(b(After(b(P))), b(Not(b(P))))),
                    b(Iff(b(After(b(Q))), b(Q))),
                )),
            );
            let prelude = format!(
                "option stutter = off\naction go {{ {} and (some S.p' iff no S.p) and (some S.q' iff some S.q) }}\n",
                g.uso()
            );
            let fs: Vec<F> = (0..5)
                .map(|_| generate(&mut rng, 3))
                .filter(|f| f.past_depth() <= 3)
                .collect();
            brute_with(n, &fs, &prelude, Some(&cons));
        }
    }
}
