//! 関係を疎なブール行列として表す（Kodkod 型の境界つき行列翻訳の土台）。
//!
//! 宇宙は原子 `0..n`。arity `k` の関係は `n^k` 個のセルを持ち、各セルは回路のゲート。
//! 平坦化した添字は `Σ t_i · n^(k-1-i)`。FALSE のセルは持たない（無いセル = FALSE）。
//! 演算は非 FALSE セルだけをなめる。

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::circuit::{Circuit, Gate};

/// 疎なブール行列（= 関係）。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BoolMatrix {
    n: usize,
    arity: usize,
    /// セル（キー順）。`Arc` で共有する: sig・フィールド・束縛した変数の行列は式の中で何度も複製されるので、
    /// 複製は参照の数を増やすだけにし、書き換えるとき（`set`）にだけ実際にコピーする。
    cells: Arc<BTreeMap<u64, Gate>>,
}

/// `n^k`。u64 に収まらなければ panic（呼び出し側がスコープで制限する）。
fn pow(n: usize, k: usize) -> u64 {
    let k32 = u32::try_from(k).expect("arity が大きすぎる");
    (n as u64).checked_pow(k32).unwrap_or_else(|| {
        panic!("行列の大きさ n^arity が u64 を超えた（n = {n}, arity = {k}）。スコープを小さくしてください")
    })
}

impl BoolMatrix {
    /// 空の（全セル FALSE の）行列。
    pub fn empty(n: usize, arity: usize) -> BoolMatrix {
        assert!(arity >= 1, "arity は 1 以上");
        pow(n, arity); // オーバーフロー検査
        BoolMatrix {
            n,
            arity,
            cells: Arc::new(BTreeMap::new()),
        }
    }

    /// 定数の関係（列挙したタプルが TRUE）。
    pub fn constant(n: usize, arity: usize, tuples: &[Vec<usize>]) -> BoolMatrix {
        BoolMatrix::from_tuples(n, arity, tuples, Gate::TRUE)
    }

    /// 列挙したタプルのセルを全部 `gate` にする。
    pub fn from_tuples(n: usize, arity: usize, tuples: &[Vec<usize>], gate: Gate) -> BoolMatrix {
        let mut m = BoolMatrix::empty(n, arity);
        for t in tuples {
            m.set(t, gate);
        }
        m
    }

    /// 全原子の集合（arity 1、全部 TRUE）。
    pub fn univ(n: usize) -> BoolMatrix {
        let mut m = BoolMatrix::empty(n, 1);
        for i in 0..n {
            Arc::make_mut(&mut m.cells).insert(i as u64, Gate::TRUE);
        }
        m
    }

    /// 恒等関係（arity 2 の対角）。
    pub fn iden(n: usize) -> BoolMatrix {
        let mut m = BoolMatrix::empty(n, 2);
        for i in 0..n {
            Arc::make_mut(&mut m.cells).insert((i * n + i) as u64, Gate::TRUE);
        }
        m
    }

    pub fn n(&self) -> usize {
        self.n
    }

    pub fn arity(&self) -> usize {
        self.arity
    }

    /// 内容を表す数の列（形・セルの添字とゲート）を `out` に足す。同じ内容なら同じ列になる。
    /// 式の翻訳の使い回し（`Translator` の memo）の鍵に使う。
    pub(crate) fn signature(&self, out: &mut Vec<u64>) {
        out.push(self.n as u64);
        out.push(self.arity as u64);
        out.push(self.cells.len() as u64);
        for (&k, &g) in self.cells.iter() {
            out.push(k);
            out.push(u64::from(g.raw()));
        }
    }

    /// 非 FALSE セルの数。
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    fn encode(&self, tuple: &[usize]) -> u64 {
        assert_eq!(tuple.len(), self.arity, "組の長さが arity と違う");
        let mut k = 0u64;
        for &a in tuple {
            assert!(a < self.n, "原子 {a} が宇宙 0..{} の外", self.n);
            k = k * self.n as u64 + a as u64;
        }
        k
    }

    fn decode(&self, mut key: u64) -> Vec<usize> {
        let mut t = vec![0usize; self.arity];
        for slot in t.iter_mut().rev() {
            *slot = (key % self.n as u64) as usize;
            key /= self.n as u64;
        }
        t
    }

    /// セルを設定する。FALSE なら消す。
    pub fn set(&mut self, tuple: &[usize], gate: Gate) {
        let k = self.encode(tuple);
        self.set_key(k, gate);
    }

    fn set_key(&mut self, key: u64, gate: Gate) {
        if gate == Gate::FALSE {
            if self.cells.contains_key(&key) {
                Arc::make_mut(&mut self.cells).remove(&key);
            }
        } else {
            Arc::make_mut(&mut self.cells).insert(key, gate);
        }
    }

    /// セルを読む（無ければ FALSE）。
    pub fn get(&self, tuple: &[usize]) -> Gate {
        let k = self.encode(tuple);
        self.cells.get(&k).copied().unwrap_or(Gate::FALSE)
    }

    /// 非 FALSE セルを添字順に `(タプル, ゲート)` で返す。
    pub fn iter(&self) -> impl Iterator<Item = (Vec<usize>, Gate)> + '_ {
        self.cells.iter().map(|(&k, &g)| (self.decode(k), g))
    }

    fn same_shape(&self, other: &BoolMatrix, what: &str) {
        assert_eq!(self.n, other.n, "{what}: 宇宙の大きさが違う");
        assert_eq!(
            self.arity, other.arity,
            "{what}: arity が違う（{} と {}）",
            self.arity, other.arity
        );
    }

    fn with_cells(&self, arity: usize, cells: BTreeMap<u64, Gate>) -> BoolMatrix {
        BoolMatrix {
            n: self.n,
            arity,
            cells: Arc::new(cells),
        }
    }

    /// `a + b`。
    pub fn union(&self, c: &mut Circuit, other: &BoolMatrix) -> BoolMatrix {
        self.same_shape(other, "union");
        if other.cells.is_empty() {
            return self.clone();
        }
        if self.cells.is_empty() {
            return other.clone();
        }
        let mut cells = (*self.cells).clone();
        for (&k, &g) in other.cells.iter() {
            let merged = match cells.get(&k) {
                Some(&mine) => c.or2(mine, g),
                None => g,
            };
            cells.insert(k, merged);
        }
        self.with_cells(self.arity, cells)
    }

    /// `a & b`。
    pub fn inter(&self, c: &mut Circuit, other: &BoolMatrix) -> BoolMatrix {
        self.same_shape(other, "inter");
        let mut cells = BTreeMap::new();
        for (&k, &g) in self.cells.iter() {
            if let Some(&h) = other.cells.get(&k) {
                let x = c.and2(g, h);
                if x != Gate::FALSE {
                    cells.insert(k, x);
                }
            }
        }
        self.with_cells(self.arity, cells)
    }

    /// `a - b`。
    pub fn diff(&self, c: &mut Circuit, other: &BoolMatrix) -> BoolMatrix {
        self.same_shape(other, "diff");
        let mut cells = BTreeMap::new();
        for (&k, &g) in self.cells.iter() {
            let x = match other.cells.get(&k) {
                Some(&h) => c.and2(g, !h),
                None => g,
            };
            if x != Gate::FALSE {
                cells.insert(k, x);
            }
        }
        self.with_cells(self.arity, cells)
    }

    /// `a . b`（a の最後の列と b の最初の列で結合。結果の arity は a + b - 2）。
    /// セル = 中間原子についての OR(AND)。b を最初の原子で引けるよう索引化してから回す。
    pub fn join(&self, c: &mut Circuit, other: &BoolMatrix) -> BoolMatrix {
        assert_eq!(self.n, other.n, "join: 宇宙の大きさが違う");
        assert!(
            self.arity + other.arity >= 3,
            "join: 結果の arity が 0 になる（{} と {}）",
            self.arity,
            other.arity
        );
        let n = self.n as u64;
        let rest_size = pow(self.n, other.arity - 1);
        // 右の行列はキー順（先頭原子ごとに連続）に並んでいるので、先頭原子 `mid` の行は範囲で引ける
        // （右の全セルを走査して表を作り直さない。左が小さいとき、右が大きくても安い）
        // 結果のセルごとの項（キー, ゲート）。最後にキーで並べて（同じキーの中の順は保つ）まとめて OR を取る
        let mut terms: Vec<(u64, Gate)> = Vec::new();
        for (&k, &g) in self.cells.iter() {
            let (prefix, mid) = (k / n, k % n);
            for (&k2, &h) in other.cells.range(mid * rest_size..(mid + 1) * rest_size) {
                let x = c.and2(g, h);
                if x != Gate::FALSE {
                    terms.push((prefix * rest_size + (k2 - mid * rest_size), x));
                }
            }
        }
        terms.sort_by_key(|t| t.0);
        let mut cells: Vec<(u64, Gate)> = Vec::new();
        let mut group: Vec<Gate> = Vec::new();
        let mut i = 0;
        while i < terms.len() {
            let key = terms[i].0;
            group.clear();
            while i < terms.len() && terms[i].0 == key {
                group.push(terms[i].1);
                i += 1;
            }
            let x = if group.len() == 1 {
                group[0]
            } else {
                c.or(&group)
            };
            if x != Gate::FALSE {
                cells.push((key, x));
            }
        }
        let cells: BTreeMap<u64, Gate> = cells.into_iter().collect();
        self.with_cells(self.arity + other.arity - 2, cells)
    }

    /// `join` が作るゲートの数の見積もり（`and2` を呼ぶ回数）。作る前に大きさを確かめるのに使う。
    pub fn join_cost(&self, other: &BoolMatrix) -> u64 {
        let n = self.n as u64;
        let rest_size = pow(self.n, other.arity - 1);
        // 右の行（先頭原子ごと）のセルの数を 1 回の走査で数える（行ごとに範囲を数え直すと n^3 になる）
        let mut rows: BTreeMap<u64, u64> = BTreeMap::new();
        for &k in other.cells.keys() {
            *rows.entry(k / rest_size).or_default() += 1;
        }
        self.cells.keys().fold(0u64, |t, &k| {
            t.saturating_add(rows.get(&(k % n)).copied().unwrap_or(0))
        })
    }

    /// `product` が作るゲートの数の見積もり。
    pub fn product_cost(&self, other: &BoolMatrix) -> u64 {
        (self.cells.len() as u64).saturating_mul(other.cells.len() as u64)
    }

    /// `a -> b`（arity a + b）。
    pub fn product(&self, c: &mut Circuit, other: &BoolMatrix) -> BoolMatrix {
        assert_eq!(self.n, other.n, "product: 宇宙の大きさが違う");
        let arity = self.arity + other.arity;
        pow(self.n, arity); // オーバーフロー検査
        let rest_size = pow(self.n, other.arity);
        let mut cells = BTreeMap::new();
        for (&k, &g) in self.cells.iter() {
            for (&k2, &h) in other.cells.iter() {
                let x = c.and2(g, h);
                if x != Gate::FALSE {
                    cells.insert(k * rest_size + k2, x);
                }
            }
        }
        self.with_cells(arity, cells)
    }

    /// `~a`（arity 2 のみ）。
    pub fn transpose(&self) -> BoolMatrix {
        assert_eq!(self.arity, 2, "transpose: arity 2 の関係だけ");
        let n = self.n as u64;
        let cells = self
            .cells
            .iter()
            .map(|(&k, &g)| ((k % n) * n + k / n, g))
            .collect();
        self.with_cells(2, cells)
    }

    /// `^a`（推移閉包、arity 2 のみ）。
    ///
    /// 反復二乗: `M := M ∪ M·M` を、パス長の上限 `2^m ≥ n` になるまで（最低 1 回）。
    /// 長さ n 以下の道ですべての到達（循環を含む）が尽くされるので正確。
    /// 途中で不動点に達したら（全セルが同じゲート）早めに止める。
    pub fn closure(&self, c: &mut Circuit) -> BoolMatrix {
        self.closure_within(c, usize::MAX)
            .expect("上限なしなので必ず作れる")
    }

    /// [`closure`](Self::closure) の、回路のノード数が `max_nodes` を超えそうなら（二乗を作る前に見積もって）`None` を返す版。
    /// 二乗 1 回は密な行列で `n^3` 個のゲートを作るので、作り終わってから上限を確かめたのでは遅すぎる。
    pub fn closure_within(&self, c: &mut Circuit, max_nodes: usize) -> Option<BoolMatrix> {
        assert_eq!(self.arity, 2, "closure: arity 2 の関係だけ");
        let mut m = self.clone();
        let mut reach = 1usize;
        let bound = self.walk_bound();
        loop {
            if (c.num_nodes() as u64).saturating_add(m.join_cost(&m)) > max_nodes as u64 {
                return None;
            }
            let sq = m.join(c, &m);
            let next = m.union(c, &sq);
            let done = next == m;
            m = next;
            reach = reach.saturating_mul(2);
            if done || reach >= bound {
                return Some(m);
            }
        }
    }

    /// 閉包で調べるパス長の上限。タプルに現れる原子（行か列にある）の数 `|V|` と、
    /// 途中の原子になれるもの（行にも列にもある）の数 `|I|` に `1` を足した数の小さいほう。
    /// 最短の道は途中の原子を繰り返さないので、長さはこの上限を超えない（正確。宇宙の大きさ `n` より小さいことが多い。
    /// 例: 宇宙が 23 原子でも、関係が `Url -> Url` だけなら `Url` の数）。
    fn walk_bound(&self) -> usize {
        let n = self.n as u64;
        let (mut rows, mut cols) = (
            std::collections::BTreeSet::new(),
            std::collections::BTreeSet::new(),
        );
        for &k in self.cells.keys() {
            rows.insert(k / n);
            cols.insert(k % n);
        }
        let v = rows.union(&cols).count();
        let i = rows.intersection(&cols).count();
        v.min(i + 1).min(self.n)
    }

    /// `*a`（反射推移閉包）。
    pub fn refl_closure(&self, c: &mut Circuit) -> BoolMatrix {
        let cl = self.closure(c);
        cl.union(c, &BoolMatrix::iden(self.n))
    }

    /// `r ++ s`: `s` と、`r` のうち先頭原子が `s` の定義域に無いタプル。
    pub fn override_(&self, c: &mut Circuit, s: &BoolMatrix) -> BoolMatrix {
        self.same_shape(s, "override");
        let rest_size = pow(self.n, self.arity - 1);
        let mut dom: BTreeMap<u64, Vec<Gate>> = BTreeMap::new();
        for (&k, &g) in s.cells.iter() {
            dom.entry(k / rest_size).or_default().push(g);
        }
        let dom: BTreeMap<u64, Gate> = dom.into_iter().map(|(a, gs)| (a, c.or(&gs))).collect();
        let mut kept = BTreeMap::new();
        for (&k, &g) in self.cells.iter() {
            let x = match dom.get(&(k / rest_size)) {
                Some(&d) => c.and2(g, !d),
                None => g,
            };
            if x != Gate::FALSE {
                kept.insert(k, x);
            }
        }
        let kept = self.with_cells(self.arity, kept);
        s.union(c, &kept)
    }

    /// `set <: r`（`set` は arity 1）。先頭原子が `set` に入るタプルを残す。
    pub fn dom_restrict(set: &BoolMatrix, c: &mut Circuit, r: &BoolMatrix) -> BoolMatrix {
        assert_eq!(set.arity, 1, "dom_restrict: 左は arity 1 の集合");
        assert_eq!(set.n, r.n, "dom_restrict: 宇宙の大きさが違う");
        let rest_size = pow(r.n, r.arity - 1);
        let mut cells = BTreeMap::new();
        for (&k, &g) in r.cells.iter() {
            if let Some(&s) = set.cells.get(&(k / rest_size)) {
                let x = c.and2(g, s);
                if x != Gate::FALSE {
                    cells.insert(k, x);
                }
            }
        }
        r.with_cells(r.arity, cells)
    }

    /// `r :> set`（`set` は arity 1）。末尾原子が `set` に入るタプルを残す。
    pub fn ran_restrict(r: &BoolMatrix, c: &mut Circuit, set: &BoolMatrix) -> BoolMatrix {
        assert_eq!(set.arity, 1, "ran_restrict: 右は arity 1 の集合");
        assert_eq!(set.n, r.n, "ran_restrict: 宇宙の大きさが違う");
        let n = r.n as u64;
        let mut cells = BTreeMap::new();
        for (&k, &g) in r.cells.iter() {
            if let Some(&s) = set.cells.get(&(k % n)) {
                let x = c.and2(g, s);
                if x != Gate::FALSE {
                    cells.insert(k, x);
                }
            }
        }
        r.with_cells(r.arity, cells)
    }

    /// セルごとの `cond ? a : b`。
    pub fn ite(cond: Gate, c: &mut Circuit, a: &BoolMatrix, b: &BoolMatrix) -> BoolMatrix {
        a.same_shape(b, "ite");
        let mut cells = BTreeMap::new();
        let keys: std::collections::BTreeSet<u64> =
            a.cells.keys().chain(b.cells.keys()).copied().collect();
        for k in keys {
            let ga = a.cells.get(&k).copied().unwrap_or(Gate::FALSE);
            let gb = b.cells.get(&k).copied().unwrap_or(Gate::FALSE);
            let x = c.ite(cond, ga, gb);
            if x != Gate::FALSE {
                cells.insert(k, x);
            }
        }
        a.with_cells(a.arity, cells)
    }

    /// `a in b`。
    pub fn subset(&self, c: &mut Circuit, other: &BoolMatrix) -> Gate {
        self.same_shape(other, "subset");
        let parts: Vec<Gate> = self
            .cells
            .iter()
            .map(|(k, &g)| {
                let h = other.cells.get(k).copied().unwrap_or(Gate::FALSE);
                c.implies(g, h)
            })
            .collect();
        c.and(&parts)
    }

    /// `a = b`。
    pub fn equal(&self, c: &mut Circuit, other: &BoolMatrix) -> Gate {
        self.same_shape(other, "equal");
        let keys: std::collections::BTreeSet<u64> = self
            .cells
            .keys()
            .chain(other.cells.keys())
            .copied()
            .collect();
        let parts: Vec<Gate> = keys
            .into_iter()
            .map(|k| {
                let g = self.cells.get(&k).copied().unwrap_or(Gate::FALSE);
                let h = other.cells.get(&k).copied().unwrap_or(Gate::FALSE);
                c.iff(g, h)
            })
            .collect();
        c.and(&parts)
    }

    fn cell_gates(&self) -> Vec<Gate> {
        self.cells.values().copied().collect()
    }

    /// `some a`。
    pub fn some(&self, c: &mut Circuit) -> Gate {
        c.or(&self.cell_gates())
    }

    /// `no a`。
    pub fn no(&self, c: &mut Circuit) -> Gate {
        !self.some(c)
    }

    /// `lone a`（高々 1 タプル）。
    pub fn lone(&self, c: &mut Circuit) -> Gate {
        c.at_most(&self.cell_gates(), 1)
    }

    /// `one a`（ちょうど 1 タプル）。
    pub fn one(&self, c: &mut Circuit) -> Gate {
        c.exactly(&self.cell_gates(), 1)
    }
}
