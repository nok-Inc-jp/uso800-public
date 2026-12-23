//! スコープの確定と、宇宙（原子の置き場）の割り当て。
//!
//! Kodkod 型の境界（docs/research/02-sat-encoding.md §1〜§2）の考え方:
//!
//! - 最上位の sig（継承の根）ごとに、原子の**置き場（pool）**を持つ。置き場の原子は宇宙の連番の一部
//! - 根の sig への所属は、置き場の原子ごとの自由な入力（`exact` のときは常に真）
//! - 部分 sig（`extends`）は親の部分集合。兄弟どうしは重ならない。`abstract` な親は子の和に等しい
//! - `one sig`（と enum の値）は置き場の中に**専用の原子**を持つ（下限 = 上限 = 1 の原子）
//!
//! 数の決め方（[案] 暫定。docs には Round 6 で記録する）:
//!
//! - 最上位の sig で書かれていないものは `for N` の N、`for` がなければ [`DEFAULT_SCOPE`]（3）
//! - `exactly N X` は ちょうど N、`N X` は 高々 N。部分 sig で書かれていなければ数の制限なし（親の置き場まで）
//! - `lone sig` は高々 1、`some sig` は 1 以上、`one sig` と enum の値は 1、enum は値の数ちょうど
//! - 置き場の大きさは、max(書かれた数, 下限の合計)。足りない分は黙って広げる

use crate::model::*;

/// 書かれていない最上位 sig の既定の数（Alloy の慣習）。
pub const DEFAULT_SCOPE: usize = 3;
/// `N bits` が書かれていないときの整数のビット幅（結果 JSON の `bounds.bits` と同じ）。
pub const DEFAULT_BITS: usize = 4;
/// 関係 1 つあたりのセル数の上限（これを超えたら `resource_limit`）。
pub const MAX_CELLS: u64 = 1 << 20;
/// 宇宙の原子数の上限。
pub const MAX_ATOMS: usize = 4096;

/// sig 1 つの数の制約。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SigBound {
    /// 原子の数の下限。
    pub min: usize,
    /// 原子の数の上限。`None` は親の置き場まで。
    pub max: Option<usize>,
}

/// 結果に載せる「どこまで調べたか」の 1 項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownScope {
    pub sig: SigId,
    pub name: String,
    pub count: usize,
    pub exact: bool,
}

/// 整数の原子（`-2^(bits-1)` 〜 `2^(bits-1)-1` を、小さい順に連続で並べたもの）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntAtoms {
    /// 最初の整数の原子の番号（sig の原子の次）。
    pub start: usize,
    pub bits: usize,
}

impl IntAtoms {
    pub fn count(&self) -> usize {
        1usize << self.bits
    }

    /// 最小の整数の値。
    pub fn min(&self) -> i64 {
        -(1i64 << (self.bits - 1))
    }

    /// 値 `v` の原子の番号。範囲外なら `None`。
    pub fn atom_of(&self, v: i64) -> Option<usize> {
        let k = v.checked_sub(self.min())?;
        (0..self.count() as i64)
            .contains(&k)
            .then(|| self.start + k as usize)
    }

    /// 原子 `a` が整数の原子なら、その値。
    pub fn value_of(&self, a: usize) -> Option<i64> {
        (a >= self.start && a < self.start + self.count())
            .then(|| self.min() + (a - self.start) as i64)
    }
}

/// 文字列の原子（仕様に出てくる文字列リテラルごとに 1 つ。整数の原子のあとに連続して並べる）。
///
/// 同じ文字列は同じ原子。`String` はこれらの原子の集合（Alloy と同じく、仕様に出てくる文字列だけ）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StrAtoms {
    /// 最初の文字列の原子の番号（整数の原子の次）。
    pub start: usize,
    /// 原子 `start + k` の文字列。
    pub values: Vec<String>,
}

impl StrAtoms {
    pub fn count(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// 文字列 `s` の原子の番号。仕様に出てこない文字列なら `None`。
    pub fn atom_of(&self, s: &str) -> Option<usize> {
        self.values
            .iter()
            .position(|v| v == s)
            .map(|k| self.start + k)
    }

    /// 原子 `a` が文字列の原子なら、その文字列。
    pub fn value_of(&self, a: usize) -> Option<&str> {
        a.checked_sub(self.start)
            .and_then(|k| self.values.get(k))
            .map(String::as_str)
    }
}

/// 宇宙。原子は `0..n`。根の sig ごとに連続した置き場を持ち、そのあとに整数の原子（整数を使うときだけ）、
/// 文字列の原子（文字列を使うときだけ）が続く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Universe {
    /// 原子の総数（sig の原子 + 整数の原子 + 文字列の原子）。
    pub n: usize,
    /// 整数の原子。使わないときは `None`。
    pub ints: Option<IntAtoms>,
    /// 文字列の原子。使わないときは空。
    pub strs: StrAtoms,
    /// 原子 → それが入りうる根の sig（sig の原子だけ。長さは整数の原子を除いた数）。
    pub root_of: Vec<SigId>,
    /// 原子 → 専用の sig（`one sig`・enum の値）。専用でなければ `None`。
    pub dedicated_to: Vec<Option<SigId>>,
    /// 根の sig → 置き場の（開始位置, 大きさ）。根でない sig は `(0, 0)`。
    pub pool: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct Bounds {
    pub universe: Universe,
    /// 整数のビット幅（`N bits`。書かれていなければ [`DEFAULT_BITS`]）。
    pub bits: usize,
    /// 列（`seq`）の長さの上限（`N seq`。書かれていなければ `for N` の N。添字は `0 .. seq-1`。
    /// 負でない整数の数 `2^(bits-1)` を超えない。Round 16）。
    pub seq: usize,
    /// `SigId` の添字ごと。
    pub sigs: Vec<SigBound>,
    pub shown: Vec<ShownScope>,
    /// 部分インスタンス（`inst`）の境界。原子の番号に直したもの（Round 26）。
    pub inst: Option<std::sync::Arc<crate::inst::InstPlan>>,
}

/// 数の決定に失敗した（宇宙が大きすぎる）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundsError(pub String);

/// 型が矢印（`A -> B`）か、矢印を `+` でつないだもの（`A -> B + C -> D`）か。
pub fn is_arrow_type(e: &TExpr) -> bool {
    match &e.kind {
        TExprKind::Product { .. } => true,
        TExprKind::Union(a, b) => is_arrow_type(a) && is_arrow_type(b),
        _ => false,
    }
}

/// フィールドの実効の多重度。矢印の型（`A -> B`、`A -> B + C -> D`）で書かなければ `set` 扱い、それ以外は書かなければ `one`。
pub fn effective_field_mult(fd: &FieldDef) -> DeclMult {
    if !fd.mult_written && is_arrow_type(&fd.ty) {
        DeclMult::Set
    } else {
        fd.mult
    }
}

/// 整数以外の原子が `others` 個、いちばん大きい関係が `arity` 項のとき、関係のセル数の上限（[`MAX_CELLS`]）に収まる
/// 整数の最大のビット幅（1 以上）。1 bit でも収まらなければ `None`。
/// （整数の幅 `b` は原子を `2^b` 個占めるので、`(others + 2^b)^arity <= MAX_CELLS` となる最大の `b`。）
pub fn max_bits_for_cells(others: usize, arity: usize) -> Option<usize> {
    let fits = |b: usize| {
        let n = (others as u64).saturating_add(1u64 << b);
        u32::try_from(arity)
            .ok()
            .and_then(|k| n.checked_pow(k))
            .is_some_and(|c| c <= MAX_CELLS)
    };
    (1..=32usize).rev().find(|&b| fits(b))
}

/// 幅 `bits` の整数で添字にできる数（`0 ..= 2^(bits-1)-1`）。列の長さの上限の最大。
pub fn max_seq_for_bits(bits: usize) -> usize {
    1usize << (bits.max(1) - 1)
}

fn clamp_count(c: i64) -> usize {
    usize::try_from(c.max(0)).unwrap_or(usize::MAX)
}

/// `one sig` で、祖先にも `one sig` があるか（`one sig P {}` の下の `one sig C extends P {}`）。
/// そのときの `C` は専用の原子を持たず、祖先の専用の原子そのものになる（Alloy と同じ）。
pub fn has_one_ancestor(model: &Model, s: SigId) -> bool {
    let mut cur = model.sig(s).parent;
    for _ in 0..=model.sigs.len() {
        match cur {
            Some(p) => {
                if model.sig(p).mult == Some(SigMult::One) {
                    return true;
                }
                cur = model.sig(p).parent;
            }
            None => return false,
        }
    }
    false
}

/// sig `a` が `b` の祖先か同じものか（`Model::is_subsig` の逆向き）。
pub fn is_ancestor_or_self(model: &Model, a: SigId, b: SigId) -> bool {
    model.is_subsig(b, a)
}

/// `scope` から数を確定し、宇宙を作る（整数の原子なし）。
pub fn resolve(model: &Model, scope: &ScopeSpec) -> Result<Bounds, BoundsError> {
    resolve_with_ints(model, scope, false)
}

/// `scope` から数を確定し、宇宙を作る。`use_int_atoms` なら、宇宙の最後に幅 `bits` の整数の原子を足す。
pub fn resolve_with_ints(
    model: &Model,
    scope: &ScopeSpec,
    use_int_atoms: bool,
) -> Result<Bounds, BoundsError> {
    resolve_with(model, scope, use_int_atoms, &[])
}

/// `scope` から数を確定し、宇宙を作る。`use_int_atoms` なら幅 `bits` の整数の原子を、
/// `strings` が空でなければその文字列の原子（重複は 1 つにまとめる）を、sig の原子のあとに足す。
pub fn resolve_with(
    model: &Model,
    scope: &ScopeSpec,
    use_int_atoms: bool,
    strings: &[String],
) -> Result<Bounds, BoundsError> {
    // 部分インスタンスは、スコープの数を inst の境界に合わせてから宇宙を作り、宇宙ができたあとに原子の番号を結びつける
    let inst_idx = scope.inst.filter(|&i| i < model.insts.len());
    let adjusted;
    let scope = match inst_idx {
        Some(i) => {
            adjusted = crate::inst::adjust_scope(model, scope, i).map_err(|errs| {
                BoundsError(
                    errs.into_iter()
                        .map(|(ja, _)| ja)
                        .collect::<Vec<_>>()
                        .join(" / "),
                )
            })?;
            &adjusted
        }
        None => scope,
    };
    let bits = match scope.bits {
        None => DEFAULT_BITS,
        Some(b) if (1..=crate::bitvec::MAX_WIDTH as i64).contains(&b) => b as usize,
        Some(b) => {
            return Err(BoundsError(format!(
                "ビット幅 {b} は 1〜{} で指定してください",
                crate::bitvec::MAX_WIDTH
            )));
        }
    };
    let default = scope.default.map_or(DEFAULT_SCOPE, clamp_count);
    let seq = scope
        .seq
        .map_or(default, clamp_count)
        .min(max_seq_for_bits(bits));
    let mut sigs: Vec<SigBound> = Vec::with_capacity(model.sigs.len());
    let mut exact_flags: Vec<bool> = Vec::with_capacity(model.sigs.len());
    let mut scope_maxes: Vec<Option<usize>> = Vec::with_capacity(model.sigs.len());
    // `lone sig` なら 1（そうでなければ 0）
    let mut mult_maxes: Vec<usize> = Vec::with_capacity(model.sigs.len());
    for (i, s) in model.sigs.iter().enumerate() {
        let id = SigId(i as u32);
        let explicit = scope.per_sig.iter().find(|x| x.sig == id);
        let (mut min, mut max, mut exact) = (0usize, None::<usize>, false);
        // スコープ（`for N`・`N X`）だけが決める上限。`lone sig` の「高々 1」とは分けて持つ（広げるのはスコープの上限だけ）
        let mut scope_max: Option<usize> = None;
        if s.enum_kind == Some(EnumKind::Enum) {
            min = s.children.len();
            max = Some(min);
            exact = true;
        } else if s.mult == Some(SigMult::One) {
            min = 1;
            max = Some(1);
            exact = true;
        } else {
            match s.mult {
                Some(SigMult::Lone) => max = Some(1),
                Some(SigMult::Some) => min = 1,
                _ => {}
            }
            if let Some(e) = explicit {
                let c = clamp_count(e.count);
                if e.exactly || s.force_exact {
                    min = c;
                    max = Some(c);
                    exact = true;
                } else {
                    max = Some(max.map_or(c, |m| m.min(c)));
                }
                scope_max = Some(c);
            } else if s.is_root() {
                if s.force_exact {
                    min = default;
                    max = Some(default);
                    exact = true;
                } else {
                    max = Some(max.map_or(default, |m| m.min(default)));
                }
                scope_max = Some(default);
            }
        }
        sigs.push(SigBound { min, max });
        scope_maxes.push(scope_max);
        mult_maxes.push(usize::from(s.mult == Some(SigMult::Lone)));
        exact_flags.push(exact);
    }

    // 下限の合計（子の下限の和と自分の下限の大きいほう）
    fn lower(model: &Model, sigs: &[SigBound], s: SigId, depth: usize) -> usize {
        let own = sigs[s.index()].min;
        if depth > model.sigs.len() {
            return own;
        }
        let kids: usize = model
            .sig(s)
            .children
            .iter()
            .map(|&c| lower(model, sigs, c, depth + 1))
            .fold(0usize, |a, b| a.saturating_add(b));
        own.max(kids)
    }

    // 専用の原子の数（`one sig` の数）
    fn count_one(model: &Model, s: SigId, depth: usize) -> usize {
        if depth > model.sigs.len() {
            return 0;
        }
        let me =
            usize::from(model.sig(s).mult == Some(SigMult::One) && !has_one_ancestor(model, s));
        me + model
            .sig(s)
            .children
            .iter()
            .map(|&c| count_one(model, c, depth + 1))
            .sum::<usize>()
    }

    // 上限が、子の「ちょうど」の数の合計（`one sig`・enum の値・`exactly N`）より小さいときは、上限を広げる。
    // `abstract sig C {}` に `one sig` の子が 2 つあるのに `for 1` と書いても、C が矛盾しない
    // （Alloy も親のスコープを子の厳密な数まで広げる。`some sig` の下限や、`exactly` でない数は広げない。
    // Alloy 6.2.0 との差分テストで見つかった食い違いの修正）。親自身が `exactly` なら広げない。
    fn exact_lower(
        model: &Model,
        sigs: &[SigBound],
        exact: &[bool],
        s: SigId,
        depth: usize,
    ) -> usize {
        let own = if exact[s.index()] {
            sigs[s.index()].min
        } else {
            0
        };
        if depth > model.sigs.len() {
            return own;
        }
        let kids: usize = model
            .sig(s)
            .children
            .iter()
            .map(|&c| exact_lower(model, sigs, exact, c, depth + 1))
            .fold(0usize, |a, b| a.saturating_add(b));
        own.max(kids)
    }
    // 広げるのはスコープが決める上限だけ。`lone sig` の「高々 1」は広げない（`lone sig A` の下に `one sig` が 2 つあれば矛盾のまま）
    let widened: Vec<Option<usize>> = (0..model.sigs.len())
        .map(|i| {
            let need = exact_lower(model, &sigs, &exact_flags, SigId(i as u32), 0);
            match scope_maxes[i] {
                Some(m) if !exact_flags[i] && need > m => Some(if mult_maxes[i] == 1 {
                    need.min(1)
                } else {
                    need
                }),
                _ => None,
            }
        })
        .collect();
    for (i, w) in widened.into_iter().enumerate() {
        if let Some(w) = w {
            sigs[i].max = Some(w);
        }
    }

    let nsig = model.sigs.len();
    let mut pool = vec![(0usize, 0usize); nsig];
    let mut root_of: Vec<SigId> = Vec::new();
    let mut dedicated_to: Vec<Option<SigId>> = Vec::new();
    let mut shown: Vec<ShownScope> = Vec::new();

    // 根の置き場
    for i in 0..nsig {
        let id = SigId(i as u32);
        if !model.sig(id).is_root() {
            continue;
        }
        let size = sigs[i]
            .max
            .unwrap_or(0)
            .max(lower(model, &sigs, id, 0))
            .max(count_one(model, id, 0));
        let start = root_of.len();
        if start.saturating_add(size) > MAX_ATOMS {
            return Err(BoundsError(format!(
                "原子の数が上限（{MAX_ATOMS}）を超えます。スコープを小さくしてください"
            )));
        }
        pool[i] = (start, size);
        root_of.extend(std::iter::repeat_n(id, size));
        dedicated_to.extend(std::iter::repeat_n(None, size));
        // 専用の原子を前から順に割り当てる（行きがけ順）
        let mut next = start;
        let mut stack = vec![id];
        while let Some(s) = stack.pop() {
            if model.sig(s).mult == Some(SigMult::One)
                && !has_one_ancestor(model, s)
                && next < start + size
            {
                dedicated_to[next] = Some(s);
                next += 1;
            }
            for &c in model.sig(s).children.iter().rev() {
                stack.push(c);
            }
        }
        shown.push(ShownScope {
            sig: id,
            name: model.sig(id).name.clone(),
            count: size,
            exact: exact_flags[i] || sigs[i].min >= size,
        });
    }
    // 根でない sig のうち、数が書かれているもの（`one sig`・enum の値は除く）
    for e in &scope.per_sig {
        let s = model.sig(e.sig);
        if !s.is_root() && s.mult != Some(SigMult::One) && s.enum_kind.is_none() {
            shown.push(ShownScope {
                sig: e.sig,
                name: s.name.clone(),
                count: clamp_count(e.count),
                exact: e.exactly,
            });
        }
    }
    let n_sig = root_of.len();
    let ints = match use_int_atoms {
        true => {
            let ia = IntAtoms { start: n_sig, bits };
            if n_sig.saturating_add(ia.count()) > MAX_ATOMS {
                return Err(BoundsError(format!(
                    "整数の原子（{bits} bits で {} 個）を足すと、原子の数が上限（{MAX_ATOMS}）を超えます。ビット幅かスコープを小さくしてください",
                    ia.count()
                )));
            }
            Some(ia)
        }
        false => None,
    };
    let n_int = n_sig + ints.map_or(0, |i| i.count());
    let mut values: Vec<String> = Vec::new();
    for s in strings {
        if !values.contains(s) {
            values.push(s.clone());
        }
    }
    if n_int.saturating_add(values.len()) > MAX_ATOMS {
        return Err(BoundsError(format!(
            "文字列の原子（{} 個）を足すと、原子の数が上限（{MAX_ATOMS}）を超えます。スコープを小さくするか、文字列を減らしてください",
            values.len()
        )));
    }
    let n = n_int + values.len();
    let strs = StrAtoms {
        start: n_int,
        values,
    };
    let universe = Universe {
        n,
        ints,
        strs,
        root_of,
        dedicated_to,
        pool,
    };
    let inst = match inst_idx {
        Some(i) => {
            let mut plan = crate::inst::plan(model, i, &universe).map_err(BoundsError)?;
            plan.widened = scope
                .widened
                .iter()
                .map(|&(s, from, to)| (model.sig(s).name.clone(), from, to))
                .collect();
            Some(std::sync::Arc::new(plan))
        }
        None => None,
    };
    Ok(Bounds {
        bits,
        seq,
        universe,
        sigs,
        shown,
        inst,
    })
}
