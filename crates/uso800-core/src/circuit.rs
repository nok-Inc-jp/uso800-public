//! ハッシュコンシングされたブール回路（AIG 風の DAG）。
//!
//! - ゲートへの参照 [`Gate`] は「ノード番号 << 1 | 否定ビット」。否定は無料（ビット反転）。
//! - ノード 0 は定数 FALSE。`TRUE = !FALSE`。
//! - ノードの種類は定数・入力・n 項 AND の 3 つだけ。OR はド・モルガンで作る。
//! - 子のノード番号は必ず親より小さい。だから index 順に 1 回なめれば評価できる。
//!
//! AND の正規化（共有が効く理由）: TRUE を捨てる / FALSE があれば FALSE /
//! 否定なしの AND 子を平坦化 / 重複除去 / `x` と `!x` が両方あれば FALSE /
//! ソート / 0 個なら TRUE・1 個ならその子 / 表引きで構造的に等しい AND を 1 ノードに。
//!
//! 注意: 平坦化は子が 64 個以下の AND だけ。それより大きい AND は入れ子のまま参照する
//! （`g = or(g, x)` を何万回も繰り返す鎖が二乗に膨らむのを防ぐため）。
//! 正規形が「完全に」一意なのは 64 個以下の範囲。大きい入れ子の共有・補元検出は取りこぼすことがあるが、
//! 健全性（意味は変わらない）には影響しない。まとまった個数は n 項 `and`/`or` で一度に作ること。

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Not;

/// 整数のキー（ゲート・ポインタ）向けの軽いハッシュ（FxHash 相当）。既定の SipHash は DoS 耐性のためで、
/// 翻訳の内部表（キーは自分で作ったゲート番号）には要らず、遅い。結果の順序には使わない（走査しない表だけ）。
#[derive(Default, Clone, Copy)]
pub(crate) struct FastHasher(u64);

const FX_SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl FastHasher {
    #[inline]
    fn add(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(FX_SEED);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.add(u64::from(*b));
        }
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(u64::from(i));
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

/// 軽いハッシュを使う `HashMap`（走査順に意味を持たせない表だけに使う）。
pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// これより子の多い AND は平坦化しない（`or(or(or(…)))` の鎖が二乗に膨らむのを防ぐ）。
const FLATTEN_LIMIT: usize = 64;

/// 回路の入力の番号。作った順に 0 から。
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct InputId(u32);

impl InputId {
    /// 0 始まりの番号。
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// ゲートへの参照（ノード番号 << 1 | 否定ビット）。
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Gate(u32);

impl Gate {
    /// 定数 FALSE。
    pub const FALSE: Gate = Gate(0);
    /// 定数 TRUE。
    pub const TRUE: Gate = Gate(1);

    /// 内部の表現（ノード番号 << 1 | 否定ビット）。式の翻訳の使い回しの鍵を作るのに使う。
    pub(crate) fn raw(self) -> u32 {
        self.0
    }

    /// ノード番号 `i` の、否定なしの参照（回路の書き出しが節点を順に辿るのに使う）。
    pub(crate) fn from_index(i: usize) -> Gate {
        Gate((i as u32) << 1)
    }

    /// 参照先のノード番号。
    pub fn index(self) -> usize {
        (self.0 >> 1) as usize
    }

    /// 否定ビットが立っているか。
    pub fn is_negated(self) -> bool {
        self.0 & 1 == 1
    }

    /// 否定ビットを落とした参照（ノードそのもの）。
    pub fn positive(self) -> Gate {
        Gate(self.0 & !1)
    }
}

impl Not for Gate {
    type Output = Gate;
    fn not(self) -> Gate {
        Gate(self.0 ^ 1)
    }
}

/// ノードの種類。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Node {
    /// 定数 FALSE（ノード 0 だけ）。
    Const,
    Input(InputId),
    /// n 項 AND。子はソート済みで重複なし、`x` と `!x` は同居しない。
    And(Box<[Gate]>),
}

/// ブール回路。
#[derive(Debug)]
pub struct Circuit {
    nodes: Vec<Node>,
    table: FastMap<Box<[Gate]>, u32>,
    num_inputs: u32,
    /// `and` の作業用の置き場（呼ぶたびに確保しない）。
    scratch: Vec<Gate>,
}

impl Default for Circuit {
    fn default() -> Self {
        Self::new()
    }
}

impl Circuit {
    pub fn new() -> Circuit {
        Circuit {
            nodes: vec![Node::Const],
            table: FastMap::default(),
            num_inputs: 0,
            scratch: Vec::new(),
        }
    }

    pub fn ff(&self) -> Gate {
        Gate::FALSE
    }

    pub fn tt(&self) -> Gate {
        Gate::TRUE
    }

    /// 新しい入力を作る。
    pub fn input(&mut self) -> Gate {
        let id = InputId(self.num_inputs);
        self.num_inputs += 1;
        let idx = self.next_index();
        self.nodes.push(Node::Input(id));
        Gate(idx << 1)
    }

    fn next_index(&self) -> u32 {
        let idx = u32::try_from(self.nodes.len()).expect("ノード数が u32 を超えた");
        assert!(idx < (1 << 31), "ノード数が多すぎる");
        idx
    }

    pub fn not(&self, g: Gate) -> Gate {
        !g
    }

    /// n 項 AND（正規化つき）。
    pub fn and(&mut self, gs: &[Gate]) -> Gate {
        self.and_iter(gs.iter().copied(), false)
    }

    /// n 項 OR（`!and(!a, !b, …)`）。
    pub fn or(&mut self, gs: &[Gate]) -> Gate {
        !self.and_iter(gs.iter().copied(), true)
    }

    /// `and` の本体。`negate` なら各入力を否定してから AND する（OR のためのもの。一時の `Vec` を作らない）。
    fn and_iter(&mut self, gs: impl Iterator<Item = Gate>, negate: bool) -> Gate {
        let mut flat = std::mem::take(&mut self.scratch);
        flat.clear();
        let r = self.and_flat(gs, negate, &mut flat);
        self.scratch = flat;
        r
    }

    fn and_flat(
        &mut self,
        gs: impl Iterator<Item = Gate>,
        negate: bool,
        flat: &mut Vec<Gate>,
    ) -> Gate {
        for g in gs {
            let g = if negate { !g } else { g };
            if g == Gate::TRUE {
                continue;
            }
            if g == Gate::FALSE {
                return Gate::FALSE;
            }
            if !g.is_negated()
                && let Node::And(ch) = &self.nodes[g.index()]
                && ch.len() <= FLATTEN_LIMIT
            {
                flat.extend_from_slice(ch);
                continue;
            }
            flat.push(g);
        }
        flat.sort_unstable();
        flat.dedup();
        // ソート後、同じノードの正負は隣り合う。
        if flat.windows(2).any(|w| w[0].index() == w[1].index()) {
            return Gate::FALSE;
        }
        match flat.len() {
            0 => Gate::TRUE,
            1 => flat[0],
            _ => {
                if let Some(&idx) = self.table.get(&flat[..]) {
                    return Gate(idx << 1);
                }
                let key: Box<[Gate]> = flat.as_slice().into();
                let idx = self.next_index();
                self.nodes.push(Node::And(key.clone()));
                self.table.insert(key, idx);
                Gate(idx << 1)
            }
        }
    }

    pub fn and2(&mut self, a: Gate, b: Gate) -> Gate {
        self.and_iter([a, b].into_iter(), false)
    }

    pub fn or2(&mut self, a: Gate, b: Gate) -> Gate {
        !self.and_iter([a, b].into_iter(), true)
    }

    /// `a => b`。
    pub fn implies(&mut self, a: Gate, b: Gate) -> Gate {
        self.or2(!a, b)
    }

    pub fn xor(&mut self, a: Gate, b: Gate) -> Gate {
        let l = self.and2(a, !b);
        let r = self.and2(!a, b);
        self.or2(l, r)
    }

    pub fn iff(&mut self, a: Gate, b: Gate) -> Gate {
        !self.xor(a, b)
    }

    /// `c ? t : e`。
    pub fn ite(&mut self, c: Gate, t: Gate, e: Gate) -> Gate {
        if t == e {
            return t;
        }
        let l = self.and2(c, t);
        let r = self.and2(!c, e);
        self.or2(l, r)
    }

    /// 定数ならその値。
    pub fn const_value(&self, g: Gate) -> Option<bool> {
        (g.index() == 0).then(|| g.is_negated())
    }

    /// 回路全体の指紋（ノードの並びと子のゲートから作る 64 ビットの値）。同じ順に同じゲートを作った回路は同じ値になる。
    /// 翻訳の最適化の前後で回路が変わらないことを確かめるテストが使う。
    pub fn fingerprint(&self) -> u64 {
        let mut h = FastHasher::default();
        for n in &self.nodes {
            match n {
                Node::Const => h.write_u32(0),
                Node::Input(id) => {
                    h.write_u32(1);
                    h.write_u32(id.0);
                }
                Node::And(ch) => {
                    h.write_u32(2);
                    h.write_usize(ch.len());
                    for g in ch.iter() {
                        h.write_u32(g.0);
                    }
                }
            }
        }
        h.finish()
    }

    /// ノード数（定数ノードを含む）。
    pub fn num_nodes(&self) -> usize {
        self.nodes.len()
    }

    pub fn num_inputs(&self) -> usize {
        self.num_inputs as usize
    }

    /// `g` が（否定なしの）入力ゲートなら、その入力番号。否定つきなら `None`。
    pub fn input_id(&self, g: Gate) -> Option<InputId> {
        if g.is_negated() {
            return None;
        }
        match self.nodes[g.index()] {
            Node::Input(id) => Some(id),
            _ => None,
        }
    }

    /// `g` が指すノード（否定ビットは無視）。CNF 変換などが子をたどるのに使う。
    pub fn node(&self, g: Gate) -> &Node {
        &self.nodes[g.index()]
    }

    /// `g` を評価する。index 順に 1 回なめるのでスタックは使わない。
    pub fn eval(&self, g: Gate, inputs: &dyn Fn(InputId) -> bool) -> bool {
        let upto = g.index();
        let mut v = vec![false; upto + 1];
        for i in 0..=upto {
            v[i] = match &self.nodes[i] {
                Node::Const => false,
                Node::Input(id) => inputs(*id),
                Node::And(ch) => ch.iter().all(|c| v[c.index()] ^ c.is_negated()),
            };
        }
        v[upto] ^ g.is_negated()
    }

    /// すべてのノードの値を 1 回の走査で求める（添字はノード番号）。ゲート `g` の値は
    /// `vals[g.index()] ^ g.is_negated()`。大量のゲートをまとめて読みたいとき（解の復元）に使う。
    pub fn eval_all(&self, inputs: &dyn Fn(InputId) -> bool) -> Vec<bool> {
        let mut v = vec![false; self.nodes.len()];
        for i in 0..self.nodes.len() {
            v[i] = match &self.nodes[i] {
                Node::Const => false,
                Node::Input(id) => inputs(*id),
                Node::And(ch) => ch.iter().all(|c| v[c.index()] ^ c.is_negated()),
            };
        }
        v
    }

    /// 逐次カウンタ（sequential counter）。
    /// 返す `row[j]`（`j = 0..=k`）は「`gs` のうち少なくとも `j+1` 個が真」。
    /// ゲート数は O(len · k)。
    fn counter(&mut self, gs: &[Gate], k: usize) -> Vec<Gate> {
        let mut row = vec![Gate::FALSE; k + 1];
        for &x in gs {
            // 大きい j から更新して、まだ古い row[j-1] を使う。
            for j in (0..=k).rev() {
                let prev = if j == 0 { Gate::TRUE } else { row[j - 1] };
                let take = self.and2(prev, x);
                row[j] = self.or2(row[j], take);
            }
        }
        row
    }

    /// 真のものが高々 `k` 個。
    pub fn at_most(&mut self, gs: &[Gate], k: usize) -> Gate {
        if k >= gs.len() {
            return Gate::TRUE;
        }
        let row = self.counter(gs, k);
        !row[k]
    }

    /// 真のものが少なくとも `k` 個。
    pub fn at_least(&mut self, gs: &[Gate], k: usize) -> Gate {
        if k == 0 {
            return Gate::TRUE;
        }
        if k > gs.len() {
            return Gate::FALSE;
        }
        let row = self.counter(gs, k - 1);
        row[k - 1]
    }

    /// 真のものがちょうど `k` 個。
    pub fn exactly(&mut self, gs: &[Gate], k: usize) -> Gate {
        if k > gs.len() {
            return Gate::FALSE;
        }
        let row = self.counter(gs, k);
        let ge_k = if k == 0 { Gate::TRUE } else { row[k - 1] };
        self.and2(ge_k, !row[k])
    }
}
