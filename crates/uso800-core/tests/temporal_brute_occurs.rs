//! 操作の発生 `a[args]` の総当たりテスト（Round 26。grammar 21 章）。
//!
//! 小さな仕様のすべてのトレース（長さ N の状態の列 × 戻り先 N 通り）について、
//!
//! - テストの中の**独立した意味**（ラッソを十分長く展開した有限の列の上の素直な評価。発生は「位置 `i` の状態と次の位置の状態の
//!   組が、操作の本体とフレームを満たすか」を Rust で直接書いたもの）の答え
//! - 回路（翻訳器）が割り当てごとに出す答え
//! - 評価器（`Evaluator`）の答え
//! - SAT ソルバーの結果（成り立つトレースがあるか）
//!
//! が一致することを確かめる（`temporal_brute_past.rs` と同じ手順）。2 つの仕様で調べる。
//!
//! 1. `one sig S { var p: lone S, var q: lone S }`: 引数のない操作 3 つと、本体に過去の演算子がある操作 1 つ。状態は
//!    （P = `some p`、Q = `some q`）の 4 通り。stuttering の遷移が「発生」にどう数えられるか、輪の戻り辺、過去の演算子の
//!    入れ子の深さ（本体の過去の演算子も数える）を確かめる
//! 2. `one sig W { var on: set T }`（`T` は 3 つの原子）: 引数のある操作 4 つ（`one`・`disj`・`some` の引数）。引数の式が
//!    原子・集合・次の状態の値（`W.on'`）・空集合・範囲外のとき。状態は `on` の 8 通り

use std::collections::BTreeSet;
use std::rc::Rc;

use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

type Letter = u8;
type Rel = Rc<dyn Fn(Letter, Letter) -> bool>;

#[derive(Clone)]
enum F {
    /// 状態の性質（uso800 の式の文字列と、文字から真偽を出す関数）。
    Atom(String, Rc<dyn Fn(Letter) -> bool>),
    /// 操作の発生。`rel(今の文字, 次の文字)` が「遷移が操作の本体とフレームを満たす」。`body` は本体の中の過去の演算子を含む式
    /// （あれば位置ごとの値と連言をとる）。
    Occ {
        uso: String,
        body: Option<Box<F>>,
        rel: Rel,
    },
    Not(Box<F>),
    And(Box<F>, Box<F>),
    Or(Box<F>, Box<F>),
    Implies(Box<F>, Box<F>),
    Always(Box<F>),
    Eventually(Box<F>),
    After(Box<F>),
    Before(Box<F>),
    Once(Box<F>),
    Hist(Box<F>),
    Until(Box<F>, Box<F>),
    Since(Box<F>, Box<F>),
}

use F::*;

fn b(f: F) -> Box<F> {
    Box::new(f)
}

impl F {
    fn uso(&self) -> String {
        match self {
            Atom(s, _) => s.clone(),
            Occ { uso, .. } => uso.clone(),
            Not(a) => format!("(not {})", a.uso()),
            And(a, c) => format!("({} and {})", a.uso(), c.uso()),
            Or(a, c) => format!("({} or {})", a.uso(), c.uso()),
            Implies(a, c) => format!("({} implies {})", a.uso(), c.uso()),
            Always(a) => format!("(always {})", a.uso()),
            Eventually(a) => format!("(eventually {})", a.uso()),
            After(a) => format!("(after {})", a.uso()),
            Before(a) => format!("(before {})", a.uso()),
            Once(a) => format!("(once {})", a.uso()),
            Hist(a) => format!("(historically {})", a.uso()),
            Until(a, c) => format!("({} until {})", a.uso(), c.uso()),
            Since(a, c) => format!("({} since {})", a.uso(), c.uso()),
        }
    }

    /// 過去の演算子の入れ子の深さ（発生は、本体の過去の演算子の深さも数える）。
    fn past_depth(&self) -> usize {
        match self {
            Atom(..) => 0,
            Occ { body, .. } => body.as_ref().map_or(0, |g| g.past_depth()),
            Not(a) | Always(a) | Eventually(a) | After(a) => a.past_depth(),
            Before(a) | Once(a) | Hist(a) => 1 + a.past_depth(),
            Since(a, c) => 1 + a.past_depth().max(c.past_depth()),
            And(a, c) | Or(a, c) | Implies(a, c) | Until(a, c) => {
                a.past_depth().max(c.past_depth())
            }
        }
    }
}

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

/// ラッソ（`word` は N 個の文字、戻り先 `l`）を `k` 個の位置に展開した有限の列の上で、式の真理値表を作る。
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
    let zip = |a: &F, c: &F, op: &dyn Fn(bool, bool) -> bool| -> Vec<bool> {
        let (x, y) = (table(a, word, l, k), table(c, word, l, k));
        x.iter().zip(&y).map(|(&p, &q)| op(p, q)).collect()
    };
    match f {
        Atom(_, g) => (0..k).map(|i| g(letter(i))).collect(),
        Occ { body, rel, .. } => {
            let g = body.as_ref().map(|g| table(g, word, l, k));
            (0..k)
                .map(|i| rel(letter(i), letter(next(i))) && g.as_ref().is_none_or(|g| g[i]))
                .collect()
        }
        Not(a) => table(a, word, l, k).iter().map(|x| !x).collect(),
        And(a, c) => zip(a, c, &|x, y| x && y),
        Or(a, c) => zip(a, c, &|x, y| x || y),
        Implies(a, c) => zip(a, c, &|x, y| !x || y),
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
        Since(a, c) => {
            let (x, y) = (table(a, word, l, k), table(c, word, l, k));
            (0..k)
                .map(|i| (0..=i).any(|j| y[j] && (j + 1..=i).all(|m| x[m])))
                .collect()
        }
    }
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

fn all_words(n: usize, letters: u8) -> Vec<Vec<Letter>> {
    let mut out = vec![vec![]];
    for _ in 0..n {
        let mut next = vec![];
        for w in &out {
            for code in 0..letters {
                let mut w2 = w.clone();
                w2.push(code);
                next.push(w2);
            }
        }
        out = next;
    }
    out
}

/// 総当たりの対象の仕様。
struct Spec {
    /// 仕様の宣言（`run` を除く）。
    prelude: String,
    /// 仕様の中のスコープ（`for ...` の `...` の `N steps` を除く部分）。
    scope: &'static str,
    /// 文字の種類の数。
    letters: u8,
    /// トレースの状態から文字を読む。
    read: fn(&uso800_core::model::Model, &uso800_core::trace::Trace) -> Vec<Letter>,
    /// 仕様が課す遷移の制約（どの位置でも成り立つ。操作か stuttering で説明できること）。
    cons: F,
}

/// 式 `fs`（`run { f }` のコマンド）を、長さ `n` のすべてのトレースで総当たりする。
fn brute(spec: &Spec, n: usize, fs: &[F]) {
    let mut src = spec.prelude.clone();
    for f in fs {
        src.push_str(&format!(
            "run {{ {} }} for {}, {n} steps\n",
            f.uso(),
            spec.scope
        ));
    }
    let loaded = typeck::load("occurs", &src);
    assert!(!loaded.has_errors(), "{src}\n{:?}", loaded.diagnostics);
    let mut model = loaded.model.unwrap();
    model.options.symmetry = false;
    let words = all_words(n, spec.letters);
    let cons = Always(b(spec.cons.clone()));
    for (i, f) in fs.iter().enumerate() {
        let p = prepare_command(&model, i).unwrap();
        assert!(p.unsupported().is_none(), "{}", f.uso());
        let ninp = p.num_inputs();
        assert!(ninp <= 15, "入力が多すぎます: {ninp}");
        let full = |w: &[Letter], l: usize| oracle(f, w, l) && oracle(&cons, w, l);
        let mut expect: BTreeSet<(Vec<Letter>, usize)> = BTreeSet::new();
        for w in &words {
            for l in 0..n {
                if full(w, l) {
                    expect.insert((w.clone(), l));
                }
            }
        }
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
            let word = (spec.read)(&model, &trace);
            let verdict = p.verify_trace(Some(&trace), &sk).unwrap();
            assert_eq!(
                verdict.ok,
                full(&word, trace.loop_to),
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

fn gen_formula(rng: &mut Rng, depth: usize, leaves: &[F]) -> F {
    if depth == 0 || rng.below(6) == 0 {
        return leaves[rng.below(leaves.len())].clone();
    }
    let d = depth - 1;
    let sub = |rng: &mut Rng| b(gen_formula(rng, d, leaves));
    match rng.below(14) {
        0 => Not(sub(rng)),
        1 => And(sub(rng), sub(rng)),
        2 => Or(sub(rng), sub(rng)),
        3 => Implies(sub(rng), sub(rng)),
        4 => Always(sub(rng)),
        5 => Eventually(sub(rng)),
        6 => After(sub(rng)),
        7 => Before(sub(rng)),
        8 => Once(sub(rng)),
        9 => Hist(sub(rng)),
        10 => Until(sub(rng), sub(rng)),
        11 => Since(sub(rng), sub(rng)),
        12 => Implies(sub(rng), b(Once(sub(rng)))),
        _ => Always(b(Implies(sub(rng), b(Once(sub(rng)))))),
    }
}

fn batch(spec: &Spec, leaves: &[F], seed: u64, n: usize, count: usize, depth: usize) {
    let mut rng = Rng(seed);
    let mut fs = Vec::new();
    while fs.len() < count {
        let f = gen_formula(&mut rng, depth, leaves);
        if f.past_depth() <= 3 {
            fs.push(f);
        }
    }
    for chunk in fs.chunks(8) {
        brute(spec, n, chunk);
    }
}

// ---- 仕様 1: P・Q ----

const P: Letter = 1;
const Q: Letter = 2;

fn pq_read(_m: &uso800_core::model::Model, t: &uso800_core::trace::Trace) -> Vec<Letter> {
    t.states
        .iter()
        .map(|s| u8::from(!s.fields[0].is_empty()) | (u8::from(!s.fields[1].is_empty()) << 1))
        .collect()
}

fn pq_atom(name: &str, bit: Letter) -> F {
    Atom(name.into(), Rc::new(move |c| c & bit != 0))
}

fn flip_p(body: Option<F>) -> F {
    Occ {
        uso: "flipP[]".into(),
        body: body.map(b),
        rel: Rc::new(|c, n| (c & P != 0) != (n & P != 0) && (c & Q) == (n & Q)),
    }
}

fn set_q() -> F {
    Occ {
        uso: "setQ[]".into(),
        body: None,
        rel: Rc::new(|c, n| c & Q == 0 && n & Q != 0 && (c & P) == (n & P)),
    }
}

/// 何も変えない遷移（stuttering を含む）で成り立つ操作。
fn keep() -> F {
    Occ {
        uso: "keep[]".into(),
        body: None,
        rel: Rc::new(|c, n| c == n),
    }
}

fn pq_prelude(past_body: Option<&F>) -> String {
    let mut s = String::from(
        "one sig S { var p: lone S, var q: lone S }\n\
         action flipP { __G__ (some S.p' iff no S.p) and (some S.q' iff some S.q) }\n\
         action setQ { no S.q and some S.q' and (some S.p' iff some S.p) }\n\
         action keep { (some S.p' iff some S.p) and (some S.q' iff some S.q) }\n",
    );
    s = s.replace(
        "__G__",
        &past_body.map_or(String::new(), |g| format!("{} and", g.uso())),
    );
    s
}

fn pq_spec(past_body: Option<F>) -> Spec {
    // 遷移は、どれかの操作か stuttering（何も変わらない）で説明できる
    let cons = Or(b(Or(b(flip_p(past_body.clone())), b(set_q()))), b(keep()));
    Spec {
        prelude: pq_prelude(past_body.as_ref()),
        scope: "1 S",
        letters: 4,
        read: pq_read,
        cons,
    }
}

fn pq_leaves(past_body: Option<F>) -> Vec<F> {
    vec![
        pq_atom("some S.p", P),
        pq_atom("some S.q", Q),
        flip_p(past_body),
        set_q(),
        keep(),
    ]
}

#[test]
fn pq_hand_written() {
    let spec = pq_spec(None);
    let l = pq_leaves(None);
    let (pp, qq) = (l[0].clone(), l[1].clone());
    let fs = vec![
        flip_p(None),
        set_q(),
        keep(),
        // 位置 i の発生は、遷移 i → i+1 を読む
        And(b(flip_p(None)), b(After(b(set_q())))),
        // 最後の位置の発生は、輪の戻り辺を読む
        Eventually(b(And(b(set_q()), b(Not(b(After(b(qq.clone())))))))),
        Always(b(Implies(b(flip_p(None)), b(Once(b(set_q())))))),
        // 厳密に前の位置（before once）
        Always(b(Implies(b(flip_p(None)), b(Before(b(Once(b(set_q())))))))),
        Always(b(Not(b(keep())))),
        Eventually(b(keep())),
        Always(b(Implies(
            b(keep()),
            b(Not(b(Or(b(flip_p(None)), b(set_q()))))),
        ))),
        Until(b(Not(b(flip_p(None)))), b(And(b(set_q()), b(pp.clone())))),
        Since(b(Not(b(set_q()))), b(flip_p(None))),
        Hist(b(Implies(b(set_q()), b(qq)))),
    ];
    for n in 1..=3 {
        brute(&spec, n, &fs);
    }
}

#[test]
fn pq_random_formulas() {
    let spec = pq_spec(None);
    let leaves = pq_leaves(None);
    batch(&spec, &leaves, 0x5eed_0026_0001, 1, 30, 4);
    batch(&spec, &leaves, 0x5eed_0026_0002, 2, 40, 3);
    batch(&spec, &leaves, 0x5eed_0026_0003, 3, 30, 3);
}

#[test]
fn pq_random_formulas_steps_4() {
    let spec = pq_spec(None);
    let leaves = pq_leaves(None);
    batch(&spec, &leaves, 0x5eed_0026_0004, 4, 8, 3);
}

/// 操作の本体に過去の演算子がある（発生の式が、本体の過去の演算子の深さも数える）。
#[test]
fn pq_action_body_with_past() {
    let bodies = [
        Once(b(pq_atom("some S.q", Q))),
        Implies(
            b(pq_atom("some S.p", P)),
            b(Before(b(pq_atom("some S.q", Q)))),
        ),
        Hist(b(Not(b(pq_atom("some S.p", P))))),
        Once(b(Hist(b(pq_atom("some S.p", P))))),
    ];
    for (i, g) in bodies.iter().enumerate() {
        let spec = pq_spec(Some(g.clone()));
        let leaves = pq_leaves(Some(g.clone()));
        for n in 1..=3 {
            batch(
                &spec,
                &leaves,
                0x5eed_0026_0010 + i as u64 * 8 + n as u64,
                n,
                8,
                3,
            );
        }
    }
}

// ---- 仕様 2: 集合の状態と引数 ----

fn on_read(m: &uso800_core::model::Model, t: &uso800_core::trace::Trace) -> Vec<Letter> {
    // フィールド `on` のタプル（持ち主 W, 要素）。要素が A・B・C のどれかを、`sig_members` から読む
    let sigs: Vec<_> = ["A", "B", "C"]
        .iter()
        .map(|n| m.find_sig(n).expect("sig"))
        .collect();
    t.states
        .iter()
        .map(|s| {
            let mut mask = 0u8;
            for tp in &s.fields[0] {
                let atom = *tp.last().unwrap();
                for (i, sg) in sigs.iter().enumerate() {
                    if s.sig_members[sg.index()][atom] {
                        mask |= 1 << i;
                    }
                }
            }
            mask
        })
        .collect()
}

/// 引数の式。呼んだ位置の今の値 `c` と、次の位置の値 `n` から値（原子の集合）を出す。
#[derive(Clone, Copy, Debug)]
enum Arg {
    Atom(u8),
    On,
    OnNext,
    Empty,
    All,
    NotOn,
}

impl Arg {
    fn uso(self) -> String {
        match self {
            Arg::Atom(i) => ["A", "B", "C"][i as usize].into(),
            Arg::On => "W.on".into(),
            Arg::OnNext => "W.on'".into(),
            Arg::Empty => "none".into(),
            Arg::All => "T".into(),
            Arg::NotOn => "(T - W.on)".into(),
        }
    }
    fn val(self, c: Letter, n: Letter) -> u8 {
        match self {
            Arg::Atom(i) => 1 << i,
            Arg::On => c,
            Arg::OnNext => n,
            Arg::Empty => 0,
            Arg::All => 7,
            Arg::NotOn => 7 & !c,
        }
    }
}

fn pc(x: u8) -> u32 {
    x.count_ones()
}

fn occ_add(a: Arg) -> F {
    Occ {
        uso: format!("add[{}]", a.uso()),
        body: None,
        // t: T（one）。`t not in W.on`、`W.on' = W.on + t`
        rel: Rc::new(move |c, n| {
            let v = a.val(c, n);
            pc(v) == 1 && v & c == 0 && n == c | v
        }),
    }
}

fn occ_drop(a: Arg) -> F {
    Occ {
        uso: format!("drop[{}]", a.uso()),
        body: None,
        rel: Rc::new(move |c, n| {
            let v = a.val(c, n);
            pc(v) == 1 && v & c == v && n == c & !v
        }),
    }
}

fn occ_swap(a: Arg, d: Arg) -> F {
    Occ {
        uso: format!("swap[{}, {}]", a.uso(), d.uso()),
        body: None,
        // disj a, b: T。`a in W.on`、`b not in W.on`、`W.on' = W.on - a + b`
        rel: Rc::new(move |c, n| {
            let (x, y) = (a.val(c, n), d.val(c, n));
            pc(x) == 1 && pc(y) == 1 && x & y == 0 && x & c == x && y & c == 0 && n == (c & !x) | y
        }),
    }
}

fn occ_clear(a: Arg) -> F {
    Occ {
        uso: format!("clear[{}]", a.uso()),
        body: None,
        // s: some T。`s in W.on`、`W.on' = W.on - s`
        rel: Rc::new(move |c, n| {
            let s = a.val(c, n);
            pc(s) >= 1 && s & c == s && n == c & !s
        }),
    }
}

fn on_has(i: u8) -> F {
    Atom(
        format!("({} in W.on)", ["A", "B", "C"][i as usize]),
        Rc::new(move |c| c & (1 << i) != 0),
    )
}

fn on_spec(with_clear: bool) -> Spec {
    // 遷移は、どれかの操作（引数はどれでもよい）か stuttering で説明できる
    let rel: Rel = Rc::new(move |c, n| {
        let any = |f: &dyn Fn(u8) -> bool| (0..8u8).any(f);
        c == n
            || (0..3).any(|i| {
                let v = 1u8 << i;
                (v & c == 0 && n == c | v) || (v & c == v && n == c & !v)
            })
            || (0..3).any(|i| {
                (0..3).any(|j| {
                    let (x, y) = (1u8 << i, 1u8 << j);
                    i != j && x & c == x && y & c == 0 && n == (c & !x) | y
                })
            })
            || (with_clear && any(&|s| s != 0 && s & c == s && n == c & !s))
    });
    Spec {
        prelude: format!(
            "abstract sig T {{}}\n\
             one sig A, B, C extends T {{}}\n\
             one sig W {{ var on: set T }}\n\
             action add[t: T] {{ not (t in W.on) and W.on' = W.on + t }}\n\
             action drop[t: T] {{ t in W.on and W.on' = W.on - t }}\n\
             action swap[disj a, b: T] {{ a in W.on and not (b in W.on) and W.on' = W.on - a + b }}\n{}",
            // `set`・`some` の引数は、遷移の中では自由な入力になる（総当たりの入力が増えるので、長さ 3 では外す）
            if with_clear {
                "action clear[s: some T] { s in W.on and W.on' = W.on - s }\n"
            } else {
                ""
            }
        ),
        scope: "3 T, 1 W",
        letters: 8,
        read: on_read,
        cons: Occ {
            uso: String::new(),
            body: None,
            rel,
        },
    }
}

fn on_leaves(with_clear: bool) -> Vec<F> {
    let args = [
        Arg::Atom(0),
        Arg::Atom(1),
        Arg::Atom(2),
        Arg::On,
        Arg::OnNext,
        Arg::Empty,
        Arg::All,
        Arg::NotOn,
    ];
    let mut v = vec![on_has(0), on_has(1), on_has(2)];
    for &a in &args {
        v.push(occ_add(a));
        v.push(occ_drop(a));
        if with_clear {
            v.push(occ_clear(a));
        }
    }
    for &a in &args[..5] {
        for &d in &args[..5] {
            v.push(occ_swap(a, d));
        }
    }
    v
}

#[test]
fn on_hand_written() {
    let spec = on_spec(true);
    let fs = vec![
        occ_add(Arg::Atom(0)),
        occ_drop(Arg::On),
        occ_drop(Arg::OnNext),
        occ_add(Arg::All),
        occ_add(Arg::Empty),
        occ_clear(Arg::Empty),
        occ_clear(Arg::On),
        occ_clear(Arg::All),
        occ_swap(Arg::Atom(0), Arg::Atom(1)),
        occ_swap(Arg::Atom(0), Arg::Atom(0)),
        occ_swap(Arg::On, Arg::NotOn),
        Always(b(Implies(
            b(occ_drop(Arg::Atom(0))),
            b(Once(b(occ_add(Arg::Atom(0))))),
        ))),
        Always(b(Implies(
            b(occ_drop(Arg::Atom(1))),
            b(Before(b(Once(b(occ_add(Arg::Atom(1))))))),
        ))),
        Eventually(b(And(
            b(occ_add(Arg::Atom(2))),
            b(After(b(occ_drop(Arg::Atom(2))))),
        ))),
        Always(b(Not(b(occ_swap(Arg::Atom(0), Arg::Atom(2)))))),
    ];
    for n in 1..=2 {
        brute(&spec, n, &fs);
    }
    // 長さ 3 は、`clear`（`some` の引数）のない仕様で
    let spec3 = on_spec(false);
    let fs3: Vec<F> = fs
        .iter()
        .filter(|f| !f.uso().contains("clear"))
        .cloned()
        .collect();
    brute(&spec3, 3, &fs3);
}

#[test]
fn on_random_formulas() {
    let spec = on_spec(true);
    let leaves = on_leaves(true);
    batch(&spec, &leaves, 0x5eed_0026_0021, 1, 30, 4);
    batch(&spec, &leaves, 0x5eed_0026_0022, 2, 10, 3);
    let spec3 = on_spec(false);
    let leaves3 = on_leaves(false);
    batch(&spec3, &leaves3, 0x5eed_0026_0023, 3, 12, 3);
}
