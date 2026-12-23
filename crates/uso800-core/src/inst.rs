//! 部分インスタンス（`inst`。Round 26。docs/spec/grammar.md の 20 章）。
//!
//! `inst Small { Order = `o1 + `o2  items in `o1 -> `i1 }` は、sig・フィールドの値の下界（必ず入る）と
//! 上界（これより多くは入らない）を決める。`run P for 3 but inst Small` のように、コマンドのスコープに付ける。
//!
//! # 3 つの段
//!
//! 1. [`analyze`]（型検査も使う）: `inst` だけを見て、sig・フィールドごとの下界・上界の原子の集合を求め、
//!    それだけで分かる矛盾（兄弟の sig に同じ原子、下界が上界の外、`one sig` の原子が上界にない、など）を返す
//! 2. [`adjust_scope`]（型検査と `bounds::resolve_with` が使う）: スコープの数と食い違わないかを確かめ、
//!    inst が決める根の sig の置き場の大きさにスコープを書き換える（上界が `X` なら `X` の原子の数ちょうど）
//! 3. [`plan`]（宇宙ができたあと）: 名前をつけた原子を置き場の原子の番号に結びつける。翻訳（`translate.rs`）は
//!    これを境界（Kodkod の下界・上界）として使い、固定された所属・タプルには SAT の変数を使わない
//!
//! # 範囲
//!
//! - 固定できるのは、`var` でない sig（`extends` の木。`one sig`・enum は宣言で決まっているので不可）と、
//!   持ち主・型が `var` でない sig だけのフィールド（全状態で同じ）、および `var` なフィールド（**状態 0 だけ**を決める）
//! - 部分集合 sig（`sig B in A`）・`var` な sig・列（`seq`）のフィールドは固定できない（E0363・E0390）

use std::collections::{BTreeMap, BTreeSet, HashMap};

use uso800_syntax::Span;

use crate::bounds::{DEFAULT_SCOPE, Universe};
use crate::model::*;

/// 原子（名前をつけた原子か、`one sig`・enum の値の原子）。`one sig` は祖先の `one sig` に正規化してある。
pub type Atom = ExampleAtom;

/// `inst` だけから分かる矛盾（診断の材料）。
#[derive(Clone, Debug)]
pub struct Conflict {
    pub span: Span,
    pub ja: String,
    pub en: String,
}

/// sig・フィールドごとの下界・上界の原子の集合。
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    /// `SigId` の添字ごと。下界（必ず入る原子。子の下界・`one sig` の原子を含む）。
    pub sig_lo: Vec<BTreeSet<Atom>>,
    /// 上界（`None` は書かれていない）。
    pub sig_hi: Vec<Option<BTreeSet<Atom>>>,
    /// `FieldId` の添字ごと。
    pub field_lo: Vec<BTreeSet<Vec<Atom>>>,
    pub field_hi: Vec<Option<BTreeSet<Vec<Atom>>>>,
    /// 名前をつけた原子 → 根の sig。
    pub roots: HashMap<String, SigId>,
}

/// `one sig` で、祖先にも `one sig` があれば、その一番上（その原子そのもの）。
fn canon_one(model: &Model, s: SigId) -> SigId {
    let mut best = s;
    let mut cur = model.sig(s).parent;
    for _ in 0..=model.sigs.len() {
        match cur {
            Some(p) => {
                if model.sig(p).mult == Some(SigMult::One) {
                    best = p;
                }
                cur = model.sig(p).parent;
            }
            None => break,
        }
    }
    best
}

fn canon(model: &Model, a: &Atom) -> Atom {
    match a {
        Atom::Sig(s) => Atom::Sig(canon_one(model, *s)),
        n => n.clone(),
    }
}

fn atom_text(model: &Model, a: &Atom) -> String {
    match a {
        Atom::Named(n) => format!("`{n}"),
        Atom::Sig(s) => model.sig(*s).name.clone(),
        Atom::Int(n) => n.to_string(),
    }
}

/// 下界が伝わる親（`extends` の親。部分集合 sig は、親が 1 つのときその親）。
fn lower_parent(model: &Model, s: SigId) -> Option<SigId> {
    let sg = model.sig(s);
    match (sg.parent, sg.subset_of.as_slice()) {
        (Some(p), _) => Some(p),
        (None, [p]) => Some(*p),
        _ => None,
    }
}

fn ancestors_or_self(model: &Model, s: SigId) -> Vec<SigId> {
    let mut v = vec![s];
    let mut cur = lower_parent(model, s);
    while let Some(p) = cur {
        if v.len() > model.sigs.len() {
            break;
        }
        v.push(p);
        cur = lower_parent(model, p);
    }
    v
}

/// 根の sig `r` の木にある、専用の原子（`one sig`・enum の値。祖先に `one sig` があるものは数えない）の数。
pub fn count_dedicated(model: &Model, r: SigId) -> usize {
    let mut n = 0;
    let mut stack = vec![r];
    let mut guard = 0;
    while let Some(s) = stack.pop() {
        guard += 1;
        if guard > 4 * model.sigs.len() + 8 {
            break;
        }
        if model.sig(s).mult == Some(SigMult::One) && canon_one(model, s) == s {
            n += 1;
        }
        stack.extend(model.sig(s).children.iter().copied());
    }
    n
}

/// 持ち主・型が時間で変わらない（`var` が出てこない）フィールドか。
pub fn field_is_static(model: &Model, f: FieldId) -> bool {
    use crate::translate::sig_is_varying;
    let fd = model.field(f);
    if fd.is_var || sig_is_varying(model, fd.owner) {
        return false;
    }
    let mut v = false;
    fd.ty.walk(&mut |n| {
        if let TExprKind::Sig(s) = &n.kind
            && sig_is_varying(model, *s)
        {
            v = true;
        }
    });
    !v
}

/// `inst` を解析する。
pub fn analyze(model: &Model, inst: &InstDef) -> (Analysis, Vec<Conflict>) {
    let nsig = model.sigs.len();
    let nfield = model.fields.len();
    let mut an = Analysis {
        sig_lo: vec![BTreeSet::new(); nsig],
        sig_hi: vec![None; nsig],
        field_lo: vec![BTreeSet::new(); nfield],
        field_hi: vec![None; nfield],
        roots: inst.atoms.iter().cloned().collect(),
    };
    let mut conflicts = Vec::new();
    // 各ターゲットの最初の行の位置（矛盾の報告用）
    let mut sig_span: BTreeMap<SigId, Span> = BTreeMap::new();
    let mut field_span: BTreeMap<FieldId, Span> = BTreeMap::new();
    for a in &inst.assignments {
        match a.target {
            ExampleTarget::Sig(s) => {
                sig_span.entry(s).or_insert(a.span);
                let set: BTreeSet<Atom> = a.tuples.iter().map(|t| canon(model, &t[0])).collect();
                let i = s.index();
                if a.op != InstOp::Upper {
                    an.sig_lo[i].extend(set.iter().cloned());
                }
                if a.op != InstOp::Lower {
                    an.sig_hi[i] = Some(match an.sig_hi[i].take() {
                        Some(old) => old.intersection(&set).cloned().collect(),
                        None => set,
                    });
                }
            }
            ExampleTarget::Field(f) => {
                field_span.entry(f).or_insert(a.span);
                let set: BTreeSet<Vec<Atom>> = a
                    .tuples
                    .iter()
                    .map(|t| t.iter().map(|x| canon(model, x)).collect())
                    .collect();
                let i = f.index();
                if a.op != InstOp::Upper {
                    an.field_lo[i].extend(set.iter().cloned());
                }
                if a.op != InstOp::Lower {
                    an.field_hi[i] = Some(match an.field_hi[i].take() {
                        Some(old) => old.intersection(&set).cloned().collect(),
                        None => set,
                    });
                }
            }
        }
    }
    // `one sig`・enum の値の原子は、その sig と祖先に必ず入る
    for (i, s) in model.sigs.iter().enumerate() {
        // 部分集合 sig の `one sig O in A` は、専用の原子を持たない（`A` の原子のうち 1 つ）ので数えない
        if s.mult == Some(SigMult::One) && !s.is_subset() {
            let id = SigId(i as u32);
            let atom = Atom::Sig(canon_one(model, id));
            for anc in ancestors_or_self(model, id) {
                an.sig_lo[anc.index()].insert(atom.clone());
            }
        }
    }
    // 子の下界は親（祖先）の下界
    for i in 0..nsig {
        let lo: Vec<Atom> = an.sig_lo[i].iter().cloned().collect();
        for anc in ancestors_or_self(model, SigId(i as u32))
            .into_iter()
            .skip(1)
        {
            an.sig_lo[anc.index()].extend(lo.iter().cloned());
        }
    }
    // 下界が上界の外
    for (i, hi) in an.sig_hi.iter().enumerate() {
        let s = SigId(i as u32);
        if let Some(h) = hi {
            for a in an.sig_lo[i].difference(h) {
                let name = &model.sig(s).name;
                let what = atom_text(model, a);
                let sp = sig_span.get(&s).copied().unwrap_or(inst.span);
                conflicts.push(Conflict {
                    span: sp,
                    ja: format!(
                        "{what} は「{name}」に必ず入りますが、「{name}」の上界（`=`・`in` で書いた原子）にありません"
                    ),
                    en: format!(
                        "{what} must be in `{name}` (lower bound, a sub-sig or a `one sig`), but it is not in the upper bound of `{name}`"
                    ),
                });
            }
        }
    }
    // 兄弟の sig（`extends` の子どうしは重ならない）に同じ原子
    for (i, s) in model.sigs.iter().enumerate() {
        for (x, &c1) in s.children.iter().enumerate() {
            for &c2 in &s.children[x + 1..] {
                for a in an.sig_lo[c1.index()].intersection(&an.sig_lo[c2.index()]) {
                    let (n1, n2) = (&model.sig(c1).name, &model.sig(c2).name);
                    let pn = &model.sig(SigId(i as u32)).name;
                    let what = atom_text(model, a);
                    let sp = sig_span
                        .get(&c1)
                        .or_else(|| sig_span.get(&c2))
                        .copied()
                        .unwrap_or(inst.span);
                    conflicts.push(Conflict {
                        span: sp,
                        ja: format!(
                            "{what} は「{n1}」にも「{n2}」にも入りますが、この 2 つは同じ親（「{pn}」）の子で、重なりません"
                        ),
                        en: format!(
                            "{what} would be in both `{n1}` and `{n2}`, which are disjoint (children of `{pn}`)"
                        ),
                    });
                }
            }
        }
    }
    // `lone sig` に 2 つ以上
    for (i, s) in model.sigs.iter().enumerate() {
        let named_here = if s.is_root() {
            inst.atoms
                .iter()
                .filter(|(_, r)| *r == SigId(i as u32))
                .count()
        } else {
            0
        };
        if s.mult == Some(SigMult::Lone) && (an.sig_lo[i].len() > 1 || named_here > 1) {
            let sp = sig_span.get(&SigId(i as u32)).copied().unwrap_or(inst.span);
            conflicts.push(Conflict {
                span: sp,
                ja: format!("`lone sig {}` に 2 つ以上の原子は入りません", s.name),
                en: format!("`lone sig {}` cannot have two or more atoms", s.name),
            });
        }
    }
    // フィールド: 下界が上界の外・下界のタプルの原子が、その根の上界の外
    for i in 0..nfield {
        let f = FieldId(i as u32);
        let fname = &model.field(f).name;
        let sp = field_span.get(&f).copied().unwrap_or(inst.span);
        if let Some(h) = &an.field_hi[i] {
            for t in an.field_lo[i].difference(h) {
                let txt = t
                    .iter()
                    .map(|a| atom_text(model, a))
                    .collect::<Vec<_>>()
                    .join(" -> ");
                conflicts.push(Conflict {
                    span: sp,
                    ja: format!(
                        "フィールド「{fname}」の下界の組 {txt} が、上界（`=`・`in` で書いた組）にありません"
                    ),
                    en: format!(
                        "the tuple {txt} is in the lower bound of field `{fname}` but not in its upper bound"
                    ),
                });
            }
        }
        for t in &an.field_lo[i] {
            for a in t {
                if let Atom::Named(n) = a
                    && let Some(&r) = an.roots.get(n)
                    && let Some(h) = &an.sig_hi[r.index()]
                    && !h.contains(a)
                {
                    conflicts.push(Conflict {
                        span: sp,
                        ja: format!(
                            "フィールド「{fname}」の下界に出てくる `{n} は、「{}」の上界にありません（存在しない原子です）",
                            model.sig(r).name
                        ),
                        en: format!(
                            "`{n} in the lower bound of field `{fname}` is not in the upper bound of `{}` (it cannot exist)",
                            model.sig(r).name
                        ),
                    });
                }
            }
        }
    }
    (an, conflicts)
}

/// 型検査が決めた atom の所属（`InstDef::atoms`）から、根の sig `r` にある、名前をつけた原子の数。
fn fresh_count(inst: &InstDef, r: SigId) -> usize {
    inst.atoms.iter().filter(|(_, x)| *x == r).count()
}

/// スコープを、inst の境界に合わせて書き換える。数の食い違いは `Err`（日本語, 英語）の一覧。
///
/// - 根の sig の上界（`R = X`・`R in X`）があれば、置き場の大きさは `X` の原子の数（`=` なら ちょうど）。
///   スコープで数を書いていて食い違うとき（`exactly` が合わない、`X` より小さい）は `Err`。
///   `for N` の N だけ（その sig の数を書いていない）なら、inst が勝つ
/// - 上界がなければ、置き場は「専用の原子の数 + 名前をつけた原子の数」以上。
///   数を書いていて足りなければ `Err`、書いていなければ広げる
pub fn adjust_scope(
    model: &Model,
    scope: &ScopeSpec,
    idx: usize,
) -> Result<ScopeSpec, Vec<(String, String)>> {
    let inst = &model.insts[idx];
    let (an, _) = analyze(model, inst);
    let mut out = scope.clone();
    let mut errs: Vec<(String, String)> = Vec::new();
    let set = |out: &mut ScopeSpec, sig: SigId, count: i64, exactly: bool| match out
        .per_sig
        .iter_mut()
        .find(|e| e.sig == sig)
    {
        Some(e) => {
            e.count = count;
            e.exactly = exactly;
        }
        None => out.per_sig.push(SigScope {
            sig,
            count,
            exactly,
        }),
    };
    for (i, s) in model.sigs.iter().enumerate() {
        let id = SigId(i as u32);
        if s.mult == Some(SigMult::One) || s.enum_kind.is_some() || s.is_subset() {
            continue;
        }
        let explicit = scope.per_sig.iter().find(|e| e.sig == id).copied();
        let name = &s.name;
        if !s.is_root() {
            // 根でない sig: 数が書かれていれば、inst の下界・上界と食い違わないか
            let lo = an.sig_lo[i].len() as i64;
            if scope.inst_widen && explicit.is_none_or(|e| !e.exactly) {
                // `--inst-from` の inst: 数が下界の原子の数に満たなければ広げる（`exactly` は広げない）
                let have =
                    explicit.map_or(scope.default.unwrap_or(DEFAULT_SCOPE as i64), |e| e.count);
                if have < lo {
                    set(&mut out, id, lo, false);
                    out.widened.push((id, have, lo));
                }
            }
            if let Some(e) = explicit {
                if e.count < lo && !(scope.inst_widen && !e.exactly) {
                    errs.push((
                        format!(
                            "inst は「{name}」に {lo} 個の原子を必ず入れますが、スコープは {} です",
                            e.count
                        ),
                        format!(
                            "the inst puts {lo} atoms in `{name}`, but the scope says {}",
                            e.count
                        ),
                    ));
                }
                if let Some(h) = &an.sig_hi[i]
                    && e.exactly
                    && (h.len() as i64) < e.count
                {
                    errs.push((
                        format!(
                            "「{name}」は `exactly {}` ですが、inst の上界は {} 個の原子だけです",
                            e.count,
                            h.len()
                        ),
                        format!(
                            "`{name}` is `exactly {}`, but the inst's upper bound has only {} atoms",
                            e.count,
                            h.len()
                        ),
                    ));
                }
            }
            continue;
        }
        let need = (count_dedicated(model, id) + fresh_count(inst, id)) as i64;
        match &an.sig_hi[i] {
            Some(h) => {
                let k = h.len() as i64;
                let exact_set = an.sig_lo[i].len() == h.len();
                if let Some(e) = explicit
                    && (if e.exactly { e.count != k } else { e.count < k })
                {
                    if scope.inst_widen && !e.exactly {
                        out.widened.push((id, e.count, k));
                        set(&mut out, id, k, exact_set);
                        continue;
                    }
                    let (ex, more_ja, more_en) = if e.exactly {
                        ("exactly ", " ", "")
                    } else {
                        ("", " 以上", " or more")
                    };
                    errs.push((
                        format!(
                            "inst は「{name}」を {k} 個の原子に決めていますが、スコープは {ex}{} です。数を {k}{more_ja}にしてください",
                            e.count
                        ),
                        format!(
                            "the inst fixes `{name}` to {k} atoms, but the scope says {ex}{}; use {k}{more_en}",
                            e.count
                        ),
                    ));
                    continue;
                }
                set(&mut out, id, k, exact_set);
            }
            None => {
                let have = match explicit {
                    Some(e) => e.count,
                    None => scope.default.unwrap_or(DEFAULT_SCOPE as i64),
                };
                if need > have {
                    if let Some(e) = explicit
                        && scope.inst_widen
                        && !e.exactly
                    {
                        out.widened.push((id, have, need));
                        set(&mut out, id, need, false);
                    } else if explicit.is_some() {
                        errs.push((
                            format!(
                                "inst は「{name}」の原子を {need} 個（`one sig` と名前をつけた原子）使いますが、スコープは {have} です。数を {need} 以上にしてください"
                            ),
                            format!(
                                "the inst uses {need} atoms of `{name}` (`one` sigs and named atoms), but the scope says {have}; use {need} or more"
                            ),
                        ));
                    } else {
                        set(&mut out, id, need, false);
                    }
                }
            }
        }
    }
    if errs.is_empty() { Ok(out) } else { Err(errs) }
}

/// 宇宙の原子の番号に直した境界。
#[derive(Clone, Debug)]
pub struct InstPlan {
    pub name: String,
    /// 名前をつけた原子 → 置き場の原子の番号（`InstDef::atoms` の順。存在しえない原子は入れない）。
    pub atoms: Vec<(String, usize)>,
    /// 存在しえない原子の名前（上界を書いた sig の外にある、フィールドの上界にだけ出る原子）。
    pub ghosts: Vec<String>,
    /// `--inst-from` の inst のために広げたスコープ（sig の名前・もとの数・広げた数。Round 35）。
    pub widened: Vec<(String, i64, i64)>,
    /// `SigId` の添字ごとの下界・上界（原子の番号）。
    pub sig_lo: Vec<BTreeSet<usize>>,
    pub sig_hi: Vec<Option<BTreeSet<usize>>>,
    /// `FieldId` の添字ごとの下界・上界（持ち主を先頭にした組）。
    pub field_lo: Vec<BTreeSet<Vec<usize>>>,
    pub field_hi: Vec<Option<BTreeSet<Vec<usize>>>>,
    /// 境界のどこかに出てくる原子（対称性の除去から外す）。
    pub named: BTreeSet<usize>,
    /// 境界を書いた sig・フィールド（結果に出す名前）。
    pub sigs_bounded: Vec<SigId>,
    pub fields_bounded: Vec<FieldId>,
}

impl InstPlan {
    /// 原子 `a` の名前（名前をつけた原子だけ）。
    pub fn name_of(&self, a: usize) -> Option<&str> {
        self.atoms
            .iter()
            .find(|(_, s)| *s == a)
            .map(|(n, _)| n.as_str())
    }
}

/// 名前をつけた原子を置き場の原子に結びつけ、境界を原子の番号に直す。
pub fn plan(model: &Model, idx: usize, uni: &Universe) -> Result<InstPlan, String> {
    let inst = &model.insts[idx];
    let (an, conflicts) = analyze(model, inst);
    if let Some(c) = conflicts.first() {
        return Err(c.ja.clone());
    }
    // 専用の原子の置き場の番号
    let slot_of_one = |v: SigId| -> Result<usize, String> {
        let root = model.root_of(v);
        let (start, size) = uni.pool[root.index()];
        let mut cur = Some(v);
        while let Some(c) = cur {
            if let Some(a) = (start..start + size).find(|&a| uni.dedicated_to[a] == Some(c)) {
                return Ok(a);
            }
            cur = model.sig(c).parent;
        }
        Err(format!(
            "`one sig {}` の原子が見つかりません",
            model.sig(v).name
        ))
    };
    let mut atoms: Vec<(String, usize)> = Vec::new();
    let mut ghosts: Vec<String> = Vec::new();
    let mut taken: BTreeSet<usize> = BTreeSet::new();
    for (n, root) in &inst.atoms {
        let me = Atom::Named(n.clone());
        if let Some(h) = &an.sig_hi[root.index()]
            && !h.contains(&me)
        {
            ghosts.push(n.clone());
            continue;
        }
        let (start, size) = uni.pool[root.index()];
        let slot = (start..start + size)
            .find(|&a| uni.dedicated_to[a].is_none() && !taken.contains(&a))
            .ok_or_else(|| {
                format!(
                    "「{}」の置き場に、名前をつけた原子 `{n} の場所がありません。スコープの数を増やしてください",
                    model.sig(*root).name
                )
            })?;
        taken.insert(slot);
        atoms.push((n.clone(), slot));
    }
    let resolve = |a: &Atom| -> Result<Option<usize>, String> {
        match a {
            Atom::Named(n) => Ok(atoms.iter().find(|(m, _)| m == n).map(|(_, s)| *s)),
            Atom::Sig(v) => slot_of_one(*v).map(Some),
            Atom::Int(n) => match uni.ints.and_then(|i| i.atom_of(*n)) {
                Some(x) => Ok(Some(x)),
                None => Err(format!(
                    "整数 {n} は、このスコープの整数の幅に入りません。`N bits` で幅を上げてください"
                )),
            },
        }
    };
    let set1 = |set: &BTreeSet<Atom>| -> Result<BTreeSet<usize>, String> {
        let mut out = BTreeSet::new();
        for a in set {
            if let Some(x) = resolve(a)? {
                out.insert(x);
            }
        }
        Ok(out)
    };
    let setn = |set: &BTreeSet<Vec<Atom>>| -> Result<BTreeSet<Vec<usize>>, String> {
        let mut out = BTreeSet::new();
        'tuples: for t in set {
            let mut tp = Vec::with_capacity(t.len());
            for a in t {
                match resolve(a)? {
                    Some(x) => tp.push(x),
                    None => continue 'tuples,
                }
            }
            out.insert(tp);
        }
        Ok(out)
    };
    let mut named: BTreeSet<usize> = BTreeSet::new();
    let mut sig_lo = Vec::new();
    let mut sig_hi = Vec::new();
    for i in 0..model.sigs.len() {
        let lo = set1(&an.sig_lo[i])?;
        let hi = match &an.sig_hi[i] {
            Some(h) => Some(set1(h)?),
            None => None,
        };
        named.extend(lo.iter().copied());
        if let Some(h) = &hi {
            named.extend(h.iter().copied());
        }
        sig_lo.push(lo);
        sig_hi.push(hi);
    }
    let mut field_lo = Vec::new();
    let mut field_hi = Vec::new();
    for i in 0..model.fields.len() {
        let lo = setn(&an.field_lo[i])?;
        let hi = match &an.field_hi[i] {
            Some(h) => Some(setn(h)?),
            None => None,
        };
        // 整数の原子は、対称性の除去の対象ではない（`named` に入れない）
        let is_int = |a: &usize| uni.ints.is_some_and(|i| i.value_of(*a).is_some());
        for t in &lo {
            named.extend(t.iter().copied().filter(|a| !is_int(a)));
        }
        if let Some(h) = &hi {
            for t in h {
                named.extend(t.iter().copied().filter(|a| !is_int(a)));
            }
        }
        field_lo.push(lo);
        field_hi.push(hi);
    }
    named.extend(atoms.iter().map(|(_, s)| *s));
    let mut sigs_bounded = Vec::new();
    let mut fields_bounded = Vec::new();
    for a in &inst.assignments {
        match a.target {
            ExampleTarget::Sig(s) if !sigs_bounded.contains(&s) => sigs_bounded.push(s),
            ExampleTarget::Field(f) if !fields_bounded.contains(&f) => fields_bounded.push(f),
            _ => {}
        }
    }
    Ok(InstPlan {
        name: inst.name.clone(),
        atoms,
        ghosts,
        widened: Vec::new(),
        sig_lo,
        sig_hi,
        field_lo,
        field_hi,
        named,
        sigs_bounded,
        fields_bounded,
    })
}

/// Lean に書き出すときのために、`inst` つきのコマンド・テストを外したモデルと、外したものの警告（E0614）を返す。
///
/// Lean への書き出しは、コマンドの結果（反例・「反例なし」の定理）を、スコープ全体の問題への主張として書く。
/// `inst` つきのコマンドの結果は、境界で絞った問題への主張なので、そのまま書くと食い違う（「反例なし」が
/// スコープ全体では偽になりうる）。そこで書き出さず、警告で知らせる。
pub fn strip_for_export(model: &Model) -> (Model, Vec<uso800_syntax::Diagnostic>) {
    use uso800_syntax::{Diagnostic, codes};
    let mut m = model.clone();
    let mut warns = Vec::new();
    for c in &model.commands {
        if let Some(i) = c.scope.inst {
            let name = &model.insts[i].name;
            warns.push(Diagnostic::warning(
                codes::INST_NOT_EXPORTED,
                c.span,
                format!(
                    "このコマンドは `inst {name}` つきなので、Lean には書き出しません（結果は境界で絞った問題への主張で、スコープ全体の定理とは食い違うため）"
                ),
                format!(
                    "this command uses `inst {name}`, so it is not exported to Lean (its result is about the bounded problem, not the whole scope)"
                ),
            ));
        }
    }
    for t in &model.tests {
        if let Some(i) = t.scope.inst {
            let name = &model.insts[i].name;
            warns.push(Diagnostic::warning(
                codes::INST_NOT_EXPORTED,
                t.span,
                format!("このテストは `inst {name}` つきなので、Lean には書き出しません"),
                format!("this test uses `inst {name}`, so it is not exported to Lean"),
            ));
        }
    }
    m.commands.retain(|c| c.scope.inst.is_none());
    for (k, c) in m.commands.iter_mut().enumerate() {
        c.index = k;
    }
    m.tests.retain(|t| t.scope.inst.is_none());
    (m, warns)
}
