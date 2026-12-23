//! 具体的な解（インスタンス）と、原子の名前（id・ラベル）の付け方。
//!
//! 解はソルバーのモデルを復元したもの。評価器（`eval`）はこの上で式を評価する。

use std::collections::{BTreeMap, BTreeSet};

use crate::bounds::{IntAtoms, StrAtoms};
use crate::model::*;

/// 解。原子は宇宙の連番 `0..n`（`Universe` と同じ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    pub n: usize,
    /// 原子 → 入りうる根の sig（sig の原子だけ。整数の原子は `root_of.len()` 以降）。
    pub root_of: Vec<SigId>,
    /// 整数の原子（整数を使わないときは `None`）。
    pub ints: Option<IntAtoms>,
    /// 文字列の原子（使わないときは空）。整数の原子のあとに並ぶ。
    pub strs: StrAtoms,
    /// 整数のビット幅（整数の演算をするとき）。
    pub bits: usize,
    /// 列（`seq`）の長さの上限。`SeqInts` は整数 `0 .. seq-1`（Round 16）。
    pub seq: usize,
    /// `[sig][atom]`: その sig に属するか。
    pub sig_members: Vec<Vec<bool>>,
    /// `[field]`: フィールドのタプル（先頭は持ち主の原子）。
    pub fields: Vec<BTreeSet<Vec<usize>>>,
}

impl Instance {
    /// 何も入っていない解。
    pub fn empty(model: &Model, root_of: Vec<SigId>) -> Instance {
        Instance::empty_with_ints(model, root_of, None, 4)
    }

    /// 整数の原子つき（`ints`）で、何も入っていない解。
    pub fn empty_with_ints(
        model: &Model,
        root_of: Vec<SigId>,
        ints: Option<IntAtoms>,
        bits: usize,
    ) -> Instance {
        let n = root_of.len() + ints.map_or(0, |i| i.count());
        Instance {
            n,
            root_of,
            ints,
            strs: StrAtoms::default(),
            bits,
            seq: crate::bounds::max_seq_for_bits(bits),
            sig_members: vec![vec![false; n]; model.sigs.len()],
            fields: vec![BTreeSet::new(); model.fields.len()],
        }
    }

    /// 列の長さの上限を決める。
    pub fn with_seq(mut self, seq: usize) -> Instance {
        self.seq = seq;
        self
    }

    /// 文字列の原子つき（`strs`）にする。`n` を文字列の原子の分だけ広げる（`strs.start` は整数の原子の次）。
    pub fn with_strings(mut self, strs: StrAtoms) -> Instance {
        let n = strs.start + strs.count();
        if n > self.n {
            self.n = n;
            for row in &mut self.sig_members {
                row.resize(n, false);
            }
        }
        self.strs = strs;
        self
    }

    /// 原子 `a` が、どれかの sig に属して存在しているか。
    pub fn is_present(&self, a: usize) -> bool {
        match self.root_of.get(a) {
            Some(r) => self.sig_members[r.index()][a],
            // 整数の原子は、使うときはいつでもある
            None => a < self.n,
        }
    }

    /// 原子 `a` が文字列の原子なら、その文字列。
    pub fn str_value(&self, a: usize) -> Option<&str> {
        self.strs.value_of(a)
    }

    /// 評価器が使う整数の原子。`ints` があればそれ。なければ、解の原子の外（`n` 以降）に、幅 `bits` の
    /// 整数の原子が全部あるものとする（B25。`Int` は、解に整数の原子がなくても幅の全部の整数）。
    pub fn eval_ints(&self) -> IntAtoms {
        self.ints.unwrap_or(IntAtoms {
            start: self.n,
            bits: self.bits,
        })
    }

    /// 原子 `a` が整数の原子なら、その値。
    pub fn int_value(&self, a: usize) -> Option<i64> {
        self.ints.and_then(|i| i.value_of(a))
    }

    pub fn present_atoms(&self) -> Vec<usize> {
        (0..self.n).filter(|&a| self.is_present(a)).collect()
    }

    pub fn members(&self, s: SigId) -> Vec<usize> {
        (0..self.n)
            .filter(|&a| self.sig_members[s.index()][a])
            .collect()
    }

    /// 原子 `a` が属する、いちばん深い sig。
    pub fn most_specific(&self, model: &Model, a: usize) -> Option<SigId> {
        let mut best: Option<(usize, SigId)> = None;
        for (i, row) in self.sig_members.iter().enumerate() {
            if !row[a] {
                continue;
            }
            let id = SigId(i as u32);
            // 部分集合 sig は、原子の名前を決める「いちばん深い sig」には数えない（原子は `extends` の木の sig の原子）
            if model.sig(id).is_subset() {
                continue;
            }
            let mut depth = 0usize;
            let mut cur = id;
            while let Some(p) = model.sig(cur).parent {
                depth += 1;
                cur = p;
                if depth > model.sigs.len() {
                    break;
                }
            }
            if best.is_none_or(|(d, _)| depth > d) {
                best = Some((depth, id));
            }
        }
        best.map(|(_, s)| s)
    }
}

/// 原子 1 つの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtomName {
    /// `Staff$0`、enum の値は `Level$Secret`。
    pub id: String,
    /// JSON の `sig`（いちばん深い sig。enum の値は enum の名前）。
    pub sig: String,
    /// 表示用（`S0`、enum の値は値の名前）。
    pub label: String,
    pub is_enum: bool,
    /// 並べる順（sig の番号, 番号）。
    pub order: (usize, usize),
    /// 整数の原子か（id は `Int$-3`、ラベルは `-3`）。
    pub is_int: bool,
    /// 文字列の原子か（id は `String$0`、ラベルは `"text"`）。
    pub is_str: bool,
}

impl AtomName {
    /// 整数・文字列の原子（関係や値に出てくるものだけを載せる原子）か。
    pub fn is_value(&self) -> bool {
        self.is_int || self.is_str
    }
}

/// 文字列の原子のラベル（引用符つき。`"` `\` と改行・タブは `\` で逃がす）。
pub fn string_label(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// sig の名前の略称（大文字だけを集める。なければ先頭の 1 文字を大文字にする）。
pub fn abbreviation(name: &str) -> String {
    let up: String = name.chars().filter(|c| c.is_uppercase()).collect();
    if !up.is_empty() {
        return up;
    }
    name.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

/// 解に出てくる原子すべての名前。キーは原子の番号。
pub fn name_atoms(model: &Model, inst: &Instance) -> BTreeMap<usize, AtomName> {
    // いちばん深い sig ごとに原子を集める
    let mut by_sig: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for a in 0..inst.n {
        if !inst.is_present(a) {
            continue;
        }
        if let Some(s) = inst.most_specific(model, a) {
            by_sig.entry(s.index()).or_default().push(a);
        }
    }
    // 略称の衝突（enum の値は略称を使わないので数えない）
    let mut abbr_owners: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for &si in by_sig.keys() {
        let s = &model.sigs[si];
        if s.enum_kind == Some(EnumKind::EnumValue) {
            continue;
        }
        abbr_owners
            .entry(abbreviation(&s.name))
            .or_default()
            .insert(si);
    }
    let mut out = BTreeMap::new();
    for (si, atoms) in &by_sig {
        let s = &model.sigs[*si];
        let is_enum_value = s.enum_kind == Some(EnumKind::EnumValue);
        let abbr = abbreviation(&s.name);
        let clash = abbr_owners.get(&abbr).is_some_and(|o| o.len() > 1);
        // `one sig`（`var` でない）の原子はちょうど 1 つなので、表示は sig の名前そのもの（イシュー #24。
        // 名前の付いた原子が欲しいときは `one sig Apple, Banana extends Elem` か `enum` を使う）
        let named_one = s.mult == Some(SigMult::One) && !s.is_var && atoms.len() == 1;
        for (k, &a) in atoms.iter().enumerate() {
            let name = if is_enum_value {
                let owner = s
                    .parent
                    .map_or_else(|| s.name.clone(), |p| model.sig(p).name.clone());
                AtomName {
                    id: format!("{owner}${}", s.name),
                    sig: owner,
                    label: s.name.clone(),
                    is_enum: true,
                    order: (*si, k),
                    is_int: false,
                    is_str: false,
                }
            } else {
                AtomName {
                    id: format!("{}${k}", s.name),
                    sig: s.name.clone(),
                    label: if named_one {
                        s.name.clone()
                    } else if clash {
                        format!("{}{k}", s.name)
                    } else {
                        format!("{abbr}{k}")
                    },
                    is_enum: false,
                    order: (*si, k),
                    is_int: false,
                    is_str: false,
                }
            };
            out.insert(a, name);
        }
    }
    if let Some(ia) = inst.ints {
        insert_int_names(model, ia, &mut out);
    }
    for (k, v) in inst.strs.values.iter().enumerate() {
        out.insert(
            inst.strs.start + k,
            AtomName {
                id: format!("String${k}"),
                sig: "String".to_string(),
                label: string_label(v),
                is_enum: false,
                order: (model.sigs.len() + 1, k),
                is_int: false,
                is_str: true,
            },
        );
    }
    out
}

/// 整数の原子の名前を足す。
pub fn insert_int_names(model: &Model, ia: IntAtoms, out: &mut BTreeMap<usize, AtomName>) {
    for a in ia.start..ia.start + ia.count() {
        let v = ia.min() + (a - ia.start) as i64;
        out.insert(
            a,
            AtomName {
                id: format!("Int${v}"),
                sig: "Int".to_string(),
                label: v.to_string(),
                is_enum: false,
                order: (model.sigs.len(), a - ia.start),
                is_int: true,
                is_str: false,
            },
        );
    }
}

/// 評価の結果に出てくる原子の名前。解が整数の原子を持たないときも、評価器が使う整数の原子（B25）に名前を付ける。
pub fn name_atoms_for_eval(model: &Model, inst: &Instance) -> BTreeMap<usize, AtomName> {
    let mut out = name_atoms(model, inst);
    if inst.ints.is_none() {
        insert_int_names(model, inst.eval_ints(), &mut out);
    }
    out
}
