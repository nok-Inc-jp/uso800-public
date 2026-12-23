//! 回路から CNF への Tseitin 変換。任意の `SatBackend` に節を流し込む。
//!
//! - AND ノードごとに補助変数 `v` を作り、`v <-> AND(children)` を両方向の節で表す
//!   （`v -> c_i` と `(c_1 & … & c_n) -> v`）。両方向なので、返したリテラルは
//!   assumption にも使える。
//! - 必要な部分（`g` の cone）だけを遅延して変換する。同じノードは 1 回だけ。
//! - 再帰しない（明示スタック）。深い回路でもスタックは溢れない。
//!
//! 将来の最適化: Plaisted-Greenbaum（極性を見て片方向の節だけ出す）で
//! 節数を減らせる。ただし assumption に否定側を使う用途とぶつかるので、今は完全版。

use std::collections::HashSet;
use std::hash::BuildHasherDefault;

use uso800_sat::{Lit, SatBackend};

use crate::circuit::{Circuit, FastHasher, FastMap, Gate, InputId, Node};

/// Tseitin 変換の状態（回路ノード → リテラルの対応）。
#[derive(Debug, Default)]
pub struct CnfEncoder {
    /// 否定なしのゲート（ノード）→ そのリテラル。添字はノード番号（未変換は `None`）。
    node_lits: Vec<Option<Lit>>,
    inputs: FastMap<InputId, Lit>,
}

impl CnfEncoder {
    pub fn new() -> CnfEncoder {
        CnfEncoder::default()
    }

    /// 入力 `id` に割り当てたリテラル。一度も変換されていなければ `None`。
    pub fn input_lit(&self, id: InputId) -> Option<Lit> {
        self.inputs.get(&id).copied()
    }

    /// 否定なしのノード `n` に割り当てたリテラル（変換されていなければ `None`）。
    /// 定数ノードは「固定した 1 変数の否定」になる。証明書の変換の検算（`cert_export`）が読む。
    pub fn node_lit(&self, n: Gate) -> Option<Lit> {
        self.node_lits.get(n.index()).copied().flatten()
    }

    /// `g` と同値なリテラルを返す（必要なら cone を変換して節を足す）。
    pub fn lit<B: SatBackend>(&mut self, c: &Circuit, b: &mut B, g: Gate) -> Lit {
        // 変換済みなら（よくある）作業用のスタックを作らずに返す
        if self.is_done(g) {
            return self.resolved(g);
        }
        let root = g.positive();
        let mut stack = vec![root];
        while let Some(&n) = stack.last() {
            if self.is_done(n) {
                stack.pop();
                continue;
            }
            match c.node(n) {
                Node::Const => {
                    // ノード 0 は FALSE。固定した 1 変数の否定で表す。
                    let t = b.new_var();
                    b.add_clause(&[t]);
                    self.set(n, !t);
                    stack.pop();
                }
                Node::Input(id) => {
                    let v = b.new_var();
                    self.set(n, v);
                    self.inputs.insert(*id, v);
                    stack.pop();
                }
                Node::And(ch) => {
                    let before = stack.len();
                    for ch in ch.iter() {
                        let p = ch.positive();
                        if !self.is_done(p) {
                            stack.push(p);
                        }
                    }
                    if stack.len() > before {
                        continue;
                    }
                    let v = b.new_var();
                    let mut big = Vec::with_capacity(ch.len() + 1);
                    big.push(v);
                    for &x in ch.iter() {
                        let l = self.resolved(x);
                        b.add_clause(&[!v, l]);
                        big.push(!l);
                    }
                    b.add_clause(&big);
                    self.set(n, v);
                    stack.pop();
                }
            }
        }
        self.resolved(g)
    }

    fn is_done(&self, g: Gate) -> bool {
        self.node_lits.get(g.index()).is_some_and(Option::is_some)
    }

    fn set(&mut self, n: Gate, l: Lit) {
        let i = n.index();
        if i >= self.node_lits.len() {
            self.node_lits.resize(i + 1, None);
        }
        self.node_lits[i] = Some(l);
    }

    /// 変換済みのゲートのリテラル（否定ビットを反映）。
    fn resolved(&self, g: Gate) -> Lit {
        let l = self.node_lits[g.index()].expect("変換済みのゲート");
        if g.is_negated() { !l } else { l }
    }

    /// `g` が真であることを要求する。
    ///
    /// - TRUE は何も足さない。FALSE は空節を足す。
    /// - 否定なしの AND は子を個別に再帰的に要求する（補助変数なし）。
    /// - 否定つきの AND（= OR）は、子の否定の 1 本の節にする（そのノード自身の変数は作らない）。
    pub fn assert_true<B: SatBackend>(&mut self, c: &Circuit, b: &mut B, g: Gate) {
        self.assert_guarded(c, b, g, None);
    }

    /// セレクタ `sel` が真のときだけ `g` が真であることを要求する（すべての節に `!sel` を足す）。
    /// `sel` を assumption に入れれば `g` を課し、入れなければ `g` は課されない。unsat core の単位になる。
    /// `sel` が `None` なら [`assert_true`](Self::assert_true) と同じ。
    pub fn assert_guarded<B: SatBackend>(
        &mut self,
        c: &Circuit,
        b: &mut B,
        g: Gate,
        sel: Option<Lit>,
    ) {
        let guard = sel.map(|s| !s);
        let with_guard = |mut clause: Vec<Lit>| {
            clause.extend(guard);
            clause
        };
        let mut stack = vec![g];
        let mut seen: HashSet<Gate, BuildHasherDefault<FastHasher>> = HashSet::default();
        while let Some(g) = stack.pop() {
            if g == Gate::TRUE {
                continue;
            }
            if g == Gate::FALSE {
                b.add_clause(&with_guard(Vec::new()));
                continue;
            }
            if !seen.insert(g) {
                continue;
            }
            match c.node(g) {
                Node::And(ch) if !g.is_negated() => stack.extend(ch.iter().copied()),
                Node::And(ch) => {
                    // !(c1 & … & cn) = !c1 | … | !cn
                    let clause: Vec<Lit> = ch.iter().map(|&x| !self.lit(c, b, x)).collect();
                    b.add_clause(&with_guard(clause));
                }
                _ => {
                    let l = self.lit(c, b, g);
                    b.add_clause(&with_guard(vec![l]));
                }
            }
        }
    }
}
