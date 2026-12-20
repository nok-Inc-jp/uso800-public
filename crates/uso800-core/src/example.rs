//! `example` の実行の下ごしらえ。
//!
//! `example name is { 本体 } for { Sig = atoms ... field = tuples ... }` は、代入で与えた具体的な解が、
//! 仕様の制約（構造の制約・`invariant`・`init`）と本体を満たすかを確かめるテスト。
//! 実装は、代入を境界（下界 = 上界）として与えて求解する。
//!
//! 意味（Forge の `example` にならう。決めたことは `docs/decisions.md` に書く）:
//!
//! - 代入に出てくる sig（`Sig = ...`）は、その atom だけからなる（ちょうどその集合）。部分 sig・親 sig の
//!   所属も同じ規則で決まる。代入しなかった sig・フィールドは自由（ソルバーが決める）
//! - フィールドへの代入（`field = ...`）は、そのフィールドの組がちょうどそれ（持ち主を先頭にした組）
//! - atom の名前（`` `O0 ``）は、宇宙の原子 1 つに割り当てる。`one sig`・enum の値に代入した atom は、
//!   その sig 専用の原子になる。`one sig`・enum の値の名前（`Paid` など）は、その原子を指す
//! - 代入しなかった sig の数は既定（3）。名前をつけた atom が置き場に収まらないぶんだけ広げる
//! - 時相の仕様でも、調べるのは状態 0 だけ（構造・`invariant`・`init`・本体を 1 状態の世界で課し、遷移は課さない）
//! - 対称性の除去はしない（atom を原子に固定するため）

use std::collections::{BTreeSet, HashMap};

use crate::bounds::{Bounds, DEFAULT_SCOPE};
use crate::model::*;

/// 代入を宇宙の原子の番号に直したもの。
#[derive(Clone, Debug)]
pub struct ExamplePlan {
    /// atom の名前 → 宇宙の原子の番号。
    pub atoms: HashMap<String, usize>,
    /// 代入した sig と、その原子の集合（ちょうどこれ）。
    pub sigs: Vec<(SigId, BTreeSet<usize>)>,
    /// 代入したフィールドと、その組の集合（ちょうどこれ）。
    pub fields: Vec<(FieldId, BTreeSet<Vec<usize>>)>,
}

/// `one sig`（enum の値を含む）への代入に出る atom → その sig（出てきた順）。
fn dedicated_atoms(model: &Model, ex: &ExampleDef) -> HashMap<String, Vec<SigId>> {
    let mut out: HashMap<String, Vec<SigId>> = HashMap::new();
    for a in &ex.assignments {
        let ExampleTarget::Sig(s) = a.target else {
            continue;
        };
        if model.sig(s).mult != Some(SigMult::One) {
            continue;
        }
        for t in &a.tuples {
            if let ExampleAtom::Named(n) = &t[0] {
                let v = out.entry(n.clone()).or_default();
                if !v.contains(&s) {
                    v.push(s);
                }
            }
        }
    }
    out
}

/// 名前をつけた atom が置き場に収まるように決めたスコープ（代入しない sig は既定の数）。
/// 根の sig の置き場には、専用の原子（`one sig`・enum の値）と、名前をつけた専用でない atom のぶんが要る。
pub fn scope_for(model: &Model, ex: &ExampleDef) -> ScopeSpec {
    let dedicated = dedicated_atoms(model, ex);
    let mut scope = ScopeSpec::default();
    for (i, s) in model.sigs.iter().enumerate() {
        if s.parent.is_some() || s.enum_kind == Some(EnumKind::Enum) {
            continue;
        }
        let root = SigId(i as u32);
        let free = ex
            .atoms
            .iter()
            .filter(|(n, r)| *r == root && !dedicated.contains_key(n))
            .count();
        let ones = model
            .sigs
            .iter()
            .enumerate()
            .filter(|(j, t)| {
                t.mult == Some(SigMult::One) && model.root_of(SigId(*j as u32)) == root
            })
            .count();
        let need = ones + free;
        if need > DEFAULT_SCOPE {
            scope.per_sig.push(SigScope {
                sig: root,
                count: need as i64,
                exactly: false,
            });
        }
    }
    scope
}

/// 代入を原子の番号に直す。置き場に収まらない・1 つの専用の原子に別々の名前がある、など、
/// 構造の制約とそもそも両立しないときは、その原因の sig を `Err` で返す（結果は「満たさない」になる）。
pub fn plan(model: &Model, ex: &ExampleDef, bounds: &Bounds) -> Result<ExamplePlan, SigId> {
    let uni = &bounds.universe;
    let dedicated = dedicated_atoms(model, ex);
    // sig ごとの専用の原子
    let slot_of_one = |v: SigId| -> Result<usize, SigId> {
        let root = model.root_of(v);
        let (start, size) = uni.pool[root.index()];
        // 祖先に `one sig` がある `one sig` は、その祖先の専用の原子を使う
        let mut cur = Some(v);
        while let Some(c) = cur {
            if let Some(a) = (start..start + size).find(|&a| uni.dedicated_to[a] == Some(c)) {
                return Ok(a);
            }
            cur = model.sig(c).parent;
        }
        Err(v)
    };
    let mut atoms: HashMap<String, usize> = HashMap::new();
    let mut taken: BTreeSet<usize> = BTreeSet::new();
    for (n, root) in &ex.atoms {
        if let Some(ones) = dedicated.get(n) {
            // 専用の原子の名前は、その sig の専用の原子。別々の one sig に入る名前は成り立たない
            let a = slot_of_one(ones[0])?;
            if ones.len() > 1 {
                return Err(ones[1]);
            }
            if !taken.insert(a) {
                return Err(ones[0]);
            }
            atoms.insert(n.clone(), a);
        } else {
            let (start, size) = uni.pool[root.index()];
            let slot = (start..start + size)
                .find(|&a| uni.dedicated_to[a].is_none() && !taken.contains(&a))
                .ok_or(*root)?;
            taken.insert(slot);
            atoms.insert(n.clone(), slot);
        }
    }
    let resolve = |x: &ExampleAtom| -> Result<usize, SigId> {
        match x {
            ExampleAtom::Named(n) => atoms.get(n).copied().ok_or(SigId(0)),
            ExampleAtom::Sig(v) => slot_of_one(*v),
            // 整数は `inst` だけに書ける（`example` では型検査が断る）
            ExampleAtom::Int(_) => Err(SigId(0)),
        }
    };
    let mut sigs = Vec::new();
    let mut fields = Vec::new();
    for a in &ex.assignments {
        match a.target {
            ExampleTarget::Sig(s) => {
                let mut set = BTreeSet::new();
                for t in &a.tuples {
                    set.insert(resolve(&t[0])?);
                }
                sigs.push((s, set));
            }
            ExampleTarget::Field(f) => {
                let mut set = BTreeSet::new();
                for t in &a.tuples {
                    let tp = t.iter().map(&resolve).collect::<Result<Vec<_>, _>>()?;
                    set.insert(tp);
                }
                fields.push((f, set));
            }
        }
    }
    Ok(ExamplePlan {
        atoms,
        sigs,
        fields,
    })
}
