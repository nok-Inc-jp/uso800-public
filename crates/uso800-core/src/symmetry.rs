//! 対称性の除去（lex-leader。docs/research/02-sat-encoding.md の 4 章）。
//!
//! 同じ置き場の原子のうち、入れ替えても境界（上界・下界）が変わらないものは「対称」。
//! 対称な原子を入れ替えた解は、元の解と同じ仕様の解になる（仕様の式は個々の原子を名指しできない。
//! 名指せるのは専用の原子・整数・文字列の原子だけで、これらは対称の仲間に入れない）。
//! そこで、同型な解のうち 1 つだけを残すための制約を足す。
//!
//! # 作り方
//!
//! 1. **クラス**: 原子ごとに「どの sig に（すべての状態で）入りうるか」の型（常に偽・常に真・自由）を求め、
//!    同じ置き場で型が同じ原子を 1 つのクラスにする。専用の原子（`one sig`・enum の値）、
//!    整数・文字列の原子は含めない。
//! 2. **述語**: クラスの中で隣り合う原子 `(a, b)` ごとに、「`a` と `b` を入れ替えた解より、元の解の
//!    ビット列が辞書順で大きくない」という制約 `V ≤lex σ(V)` を足す（偽 < 真。辞書順で最小の解を残すので、
//!    原子の少ない（真のビットが後ろに寄った）解が残りやすく、反例が小さくなる）。クラスの隣り合う互換は
//!    クラスの対称群を生成するので、どの解にも、すべての述語を同時に満たす同型な解（辞書順で最小のもの）がある。
//!    だから **SAT / UNSAT は変わらない**。
//! 3. **ビット列 `V`**: 関係の行列のセル（回路のゲート）を、次の順に並べたもの。
//!    静的な関係（sig の所属 → フィールド）を先に、そのあと時相の関係を状態 0, 1, … の順に（各状態の中は
//!    sig → フィールド。時相のときは全状態に同じ置換を当てる）。セルは添字（タプルの辞書順）の順。
//! 4. **長さの上限**: 述語が大きくなりすぎないよう、1 つの述語が比べる位置は、入れ替えると値が変わりうる
//!    位置（ゲートが違うセル）の先頭から [`MAX_COMPARE`] 個まで。先頭の部分だけの比較でも、辞書順で最小の
//!    解は満たすので、健全さは変わらない（弱くなるだけ）。
//!
//! 時相のラッソの戻り先の入力は置換で動かない（原子に依存しない）ので、`V` には入れない。
//! `run pred` の引数のような補助の入力も `V` に入れない（辞書順で最小の解は、補助の入力を
//! 好きに選べるので、これも健全）。

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::model::TExprKind;

use crate::circuit::Gate;
use crate::matrix::BoolMatrix;
use crate::translate::Translator;

/// 1 つの述語が比べるビットの数の上限（[案]。Kodkod の既定と同じ 20）。
pub const MAX_COMPARE: usize = 20;

/// 対称な原子のクラス（大きさ 2 以上のものだけ。原子の番号の昇順）。
/// 順序を固定した原子の集合（`fix_orders`）は、すでに入れ替えの余地がないので含めない。
pub fn classes(tr: &Translator<'_>) -> Vec<Vec<usize>> {
    let mut v = all_classes(tr);
    v.retain(|c| !tr.fixed_classes.contains(c));
    v
}

/// `util/ordering` の順序を、原子の番号の順に固定してよいものを選ぶ（Round 20）。
///
/// 返すのは、順序のフィールド（`Ord.Lt`）の番号 → （原子の番号 → 順位）。選んだ原子の集合は
/// `tr.fixed_classes` に入れる。`build_sigs` のあと、`build_fields` の中で呼ぶ。
///
/// # 条件と健全さ
///
/// 順序の sig `E`（`Ord.Lt: E -> E`）の原子の集合 `S`（どの状態でも `E` に入ると決まっている原子）が、
/// ちょうど 1 つの対称クラスになっているときだけ固定する。クラスの原子は、入れ替えても境界が変わらず、
/// 仕様の式は個々の原子を名指しできないので、クラスの原子を入れ替えた解も解になる。
/// `Ord.Lt` は全順序（`invariant` が課す）なので、どの解も `S` の原子を入れ替えて、`Ord.Lt` を
/// 「番号の小さいほうが先」にした解に移せる。だから `Ord.Lt` をその定数にしても、解があるかどうかは変わらない。
/// `S` の原子は対称性の除去（lex-leader）の対象から外す（固定と二重に絞ると、解を落とすため）。
///
/// 固定した `Ord.Lt` は全順序なので、`Ord` の `invariant` は常に真になる。そのため、
/// unsat core の「`invariant` が必要か」の判定は固定した翻訳ではできない。UNSAT のときの core は、
/// 固定なしの翻訳で求め直す（`run.rs`）。
pub fn fix_orders(tr: &mut Translator<'_>) -> HashMap<usize, HashMap<usize, usize>> {
    let mut out = HashMap::new();
    let m = tr.model;
    let ords: Vec<usize> = (0..m.fields.len())
        .filter(|&fi| {
            let fd = &m.fields[fi];
            m.sig(fd.owner).order_ord && fd.name == "Lt" && !fd.is_var && fd.arity == 3
        })
        .collect();
    if ords.is_empty() {
        return out;
    }
    let classes = all_classes(tr);
    for fi in ords {
        let fd = &m.fields[fi];
        // 型 `E -> E`
        let TExprKind::Product { lhs, rhs, .. } = &fd.ty.kind else {
            continue;
        };
        let (TExprKind::Sig(e1), TExprKind::Sig(e2)) = (&lhs.kind, &rhs.kind) else {
            continue;
        };
        if e1 != e2 || m.sig(*e1).is_var || m.sig(*e1).is_subset() {
            continue;
        }
        let n = tr.bounds.universe.root_of.len();
        let set: Vec<usize> = (0..n)
            .filter(|&a| {
                tr.sig_mats
                    .iter()
                    .all(|mats| mats[e1.index()].get(&[a]) == Gate::TRUE)
            })
            .collect();
        if set.len() < 2 || !classes.contains(&set) || tr.fixed_classes.contains(&set) {
            continue;
        }
        out.insert(fi, set.iter().enumerate().map(|(k, &a)| (a, k)).collect());
        tr.fixed_classes.push(set);
    }
    out
}

fn all_classes(tr: &Translator<'_>) -> Vec<Vec<usize>> {
    let uni = &tr.bounds.universe;
    let mut by_type: BTreeMap<(usize, Vec<u8>), Vec<usize>> = BTreeMap::new();
    for (a, root) in uni.root_of.iter().enumerate() {
        if uni.dedicated_to[a].is_some() {
            continue;
        }
        // 部分インスタンス（`inst`）の境界に出てくる原子は、ほかの原子と扱いが違う（入れ替えると境界が変わる）ので、
        // 対称の仲間に入れない。出てこない原子は、どの境界でも「それ以外」として同じ扱いなので、入れ替えてよい
        if tr
            .bounds
            .inst
            .as_ref()
            .is_some_and(|p| p.named.contains(&a))
        {
            continue;
        }
        let mut ty = Vec::new();
        for mats in &tr.sig_mats {
            for mat in mats {
                ty.push(match mat.get(&[a]) {
                    Gate::FALSE => 0,
                    Gate::TRUE => 1,
                    _ => 2,
                });
            }
        }
        by_type.entry((root.index(), ty)).or_default().push(a);
    }
    by_type.into_values().filter(|v| v.len() >= 2).collect()
}

/// 入れ替えの対象のセルだけを引けるようにした行列。
struct Indexed<'a> {
    mat: &'a BoolMatrix,
    cells: Vec<Vec<usize>>,
    /// 原子 → それを含むセルの `cells` の添字。
    by_atom: BTreeMap<usize, Vec<usize>>,
}

impl<'a> Indexed<'a> {
    fn new(mat: &'a BoolMatrix) -> Indexed<'a> {
        let mut cells = Vec::with_capacity(mat.len());
        let mut by_atom: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, (tp, _)) in mat.iter().enumerate() {
            for &a in &tp {
                let v = by_atom.entry(a).or_default();
                if v.last() != Some(&k) {
                    v.push(k);
                }
            }
            cells.push(tp);
        }
        Indexed {
            mat,
            cells,
            by_atom,
        }
    }

    /// 原子 `x` と `y` を入れ替えたとき、値が変わりうるセル（辞書順）の（元のゲート, 入れ替えたあとのゲート）。
    fn swapped_pairs(&self, x: usize, y: usize, out: &mut Vec<(Gate, Gate)>, limit: usize) {
        let mut tuples: BTreeSet<Vec<usize>> = BTreeSet::new();
        for a in [x, y] {
            for &k in self.by_atom.get(&a).into_iter().flatten() {
                let tp = &self.cells[k];
                tuples.insert(swap(tp, x, y));
                tuples.insert(tp.clone());
            }
        }
        for tp in tuples {
            if out.len() >= limit {
                return;
            }
            let (g, h) = (self.mat.get(&tp), self.mat.get(&swap(&tp, x, y)));
            if g != h {
                out.push((g, h));
            }
        }
    }
}

fn swap(tp: &[usize], x: usize, y: usize) -> Vec<usize> {
    tp.iter()
        .map(|&a| {
            if a == x {
                y
            } else if a == y {
                x
            } else {
                a
            }
        })
        .collect()
}

/// 対称性の除去の制約をまとめた 1 つのゲートと、述語の数（互換の数のうち、比べる位置があったもの）。
///
/// どの `Translator` も、構造（`build_structure`）を作ったあとに呼ぶこと。
pub fn break_symmetry(tr: &mut Translator<'_>) -> (Gate, usize) {
    let classes = classes(tr);
    if classes.is_empty() {
        return (Gate::TRUE, 0);
    }
    // ビット列の並び（静的な関係 → 時相の関係）。時間で変わらない関係は状態 0 のものだけを使う
    let states = tr.states();
    let nsig = tr.sig_mats[0].len();
    let nfield = tr.field_mats[0].len();
    let sig_static: Vec<bool> = (0..nsig)
        .map(|i| (1..states).all(|t| tr.sig_mats[t][i] == tr.sig_mats[0][i]))
        .collect();
    let field_static: Vec<bool> = (0..nfield)
        .map(|i| (1..states).all(|t| tr.field_mats[t][i] == tr.field_mats[0][i]))
        .collect();
    let mut order: Vec<&BoolMatrix> = Vec::new();
    for i in (0..nsig).filter(|&i| sig_static[i]) {
        order.push(&tr.sig_mats[0][i]);
    }
    for i in (0..nfield).filter(|&i| field_static[i]) {
        order.push(&tr.field_mats[0][i]);
    }
    for t in 0..states {
        for i in (0..nsig).filter(|&i| !sig_static[i]) {
            order.push(&tr.sig_mats[t][i]);
        }
        for i in (0..nfield).filter(|&i| !field_static[i]) {
            order.push(&tr.field_mats[t][i]);
        }
    }
    let indexed: Vec<Indexed<'_>> = order
        .into_iter()
        .filter(|m| !m.is_empty())
        .map(Indexed::new)
        .collect();
    let mut preds: Vec<Vec<(Gate, Gate)>> = Vec::new();
    for class in &classes {
        for w in class.windows(2) {
            let mut entries: Vec<(Gate, Gate)> = Vec::new();
            for m in &indexed {
                m.swapped_pairs(w[0], w[1], &mut entries, MAX_COMPARE);
                if entries.len() >= MAX_COMPARE {
                    break;
                }
            }
            if !entries.is_empty() {
                preds.push(entries);
            }
        }
    }
    let count = preds.len();
    let mut all = Vec::with_capacity(count);
    for entries in preds {
        all.push(lex_le(tr, &entries));
    }
    (tr.c.and(&all), count)
}

/// 並び `(a_k)` が並び `(b_k)` 以下（辞書順。偽 < 真）。各項は（`a_k`, `b_k`）。
fn lex_le(tr: &mut Translator<'_>, entries: &[(Gate, Gate)]) -> Gate {
    let mut le = Gate::TRUE;
    for &(a, b) in entries.iter().rev() {
        let not_greater = tr.c.implies(a, b);
        let same = tr.c.iff(a, b);
        let rest = tr.c.implies(same, le);
        le = tr.c.and2(not_greater, rest);
    }
    le
}
