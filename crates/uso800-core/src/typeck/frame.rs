//! 操作（action）のフレーム解析（grammar 3.6 の規則）。

use std::collections::{HashMap, HashSet};

use uso800_syntax::Span;

use crate::model::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Target {
    Field(FieldId),
    Sig(SigId),
}

#[derive(Default)]
struct Acc {
    rows: Vec<VarId>,
    full: Option<Span>,
    /// `one sig` を直接書いた `Run.f'`。原子が 1 つなので、その行の更新はフィールド全体の更新と同じ
    /// （残りの行が無いので警告は出さない）。
    one_sig: bool,
    /// Round 113（r109-005）。構文だけで「`f'` の全部が決まる」と分かる 2 つの形（`all s: T | s.f' = e`、
    /// `all m: T - X | m.f' = m.f` と X の各原子の `x.f' = …`）。警告は出さず、自動のフレームも課さない。
    covered: bool,
}

struct Scan<'m> {
    m: &'m Model,
    params: &'m [VarId],
    acc: HashMap<Target, Acc>,
    visited: HashSet<(bool, u32)>,
    /// 警告を出さない形の量化子（本体の連言の 1 つ）→ `(f, 形 1 か)`。
    covered: HashMap<*const TExpr, (FieldId, bool)>,
}

impl Scan<'_> {
    fn full(&mut self, t: Target, span: Span) {
        let a = self.acc.entry(t).or_default();
        a.full.get_or_insert(span);
    }

    fn scan(&mut self, e: &TExpr, in_prime: bool, in_call: bool) {
        if let Some(&(f, rhs)) = self.covered.get(&(e as *const TExpr)) {
            self.acc.entry(Target::Field(f)).or_default().covered = true;
            if rhs {
                // 形 1 は、右辺 `e` だけを普通に調べる（左辺 `s.f'` は上で扱い済み）
                if let TExprKind::Quant { body, .. } = &e.kind
                    && let TExprKind::Compare { rhs, .. } = &body.kind
                {
                    self.scan(rhs, in_prime, in_call);
                }
            }
            return;
        }
        match &e.kind {
            TExprKind::FieldRef {
                base,
                field,
                primed,
            } => {
                if *primed {
                    match &base.kind {
                        TExprKind::Var(v) if !in_call && self.params.contains(v) => {
                            let a = self.acc.entry(Target::Field(*field)).or_default();
                            if !a.rows.contains(v) {
                                a.rows.push(*v);
                            }
                        }
                        TExprKind::Sig(s)
                            if self.m.sig(*s).mult == Some(uso800_syntax::ast::SigMult::One)
                                && self.m.field(*field).owner == *s =>
                        {
                            self.acc.entry(Target::Field(*field)).or_default().one_sig = true;
                        }
                        _ => self.full(Target::Field(*field), e.span),
                    }
                } else if in_prime {
                    self.full(Target::Field(*field), e.span);
                }
                self.scan(base, in_prime, in_call);
            }
            TExprKind::Prime(inner) => self.scan(inner, true, in_call),
            TExprKind::Field(f) => {
                if in_prime {
                    self.full(Target::Field(*f), e.span);
                }
            }
            TExprKind::Sig(s) => {
                if in_prime && self.m.sig(*s).is_var {
                    self.full(Target::Sig(*s), e.span);
                }
            }
            TExprKind::CallPred { pred, args } => {
                for a in args {
                    self.scan(a, in_prime, in_call);
                }
                if self.visited.insert((true, pred.0)) {
                    let body = &self.m.pred(*pred).body;
                    self.scan(body, in_prime, true);
                }
            }
            TExprKind::CallFun { fun, args } => {
                for a in args {
                    self.scan(a, in_prime, in_call);
                }
                if self.visited.insert((false, fun.0)) {
                    let body = &self.m.fun(*fun).body;
                    self.scan(body, in_prime, true);
                }
            }
            _ => {
                for c in e.children() {
                    self.scan(c, in_prime, in_call);
                }
            }
        }
    }
}

// ---- 警告を出さない 2 つの形（Round 113。r109-005。grammar 3.6 の規則 2 の補足） ----

/// `e` が、操作の引数で、1 つの原子（`one`）か。
fn is_one_param(m: &Model, params: &[VarId], e: &TExpr) -> Option<VarId> {
    match &e.kind {
        TExprKind::Var(v)
            if params.contains(v)
                && m.var(*v).decl_mult == uso800_syntax::ast::DeclMult::One
                && !m.var(*v).seq =>
        {
            Some(*v)
        }
        _ => None,
    }
}

/// `a + b + …` の各項が、1 つの原子の引数か。
fn param_union(m: &Model, params: &[VarId], e: &TExpr, out: &mut Vec<VarId>) -> bool {
    if let TExprKind::Union(a, b) = &e.kind {
        return param_union(m, params, a, out) && param_union(m, params, b, out);
    }
    match is_one_param(m, params, e) {
        Some(v) => {
            out.push(v);
            true
        }
        None => false,
    }
}

/// `q.f'`（`primed`）か `q.f` の `f`（`q` は量化子の変数）。
fn is_q_ref(e: &TExpr, q: VarId, primed: bool) -> Option<FieldId> {
    match &e.kind {
        TExprKind::FieldRef {
            base,
            field,
            primed: p,
        } if *p == primed && matches!(base.kind, TExprKind::Var(b) if b == q) => Some(*field),
        _ => None,
    }
}

/// `sig T`（`var` でも部分集合でもない）で、`var` のフィールド `f` を宣言した sig そのものか。
fn whole_owner(m: &Model, t: &TExpr, f: FieldId) -> bool {
    let TExprKind::Sig(s) = &t.kind else {
        return false;
    };
    let sg = m.sig(*s);
    !sg.is_subset() && !sg.is_var && m.field(f).owner == *s && m.field(f).is_var
}

/// 本体の連言のうち、`x.f' = …` が書いてあるか。
fn row_written(top: &[&TExpr], x: VarId, f: FieldId) -> bool {
    top.iter().any(
        |c| matches!(&c.kind, TExprKind::Compare { op: CmpOp::Eq, lhs, .. } if is_row(lhs, x, f)),
    )
}

/// 本体の連言の 1 つ `c` が、警告を出さない 2 つの形なら、`(f, 形 1 か)`。
fn covered_form(m: &Model, params: &[VarId], top: &[&TExpr], c: &TExpr) -> Option<(FieldId, bool)> {
    let TExprKind::Quant {
        quant: uso800_syntax::ast::Quant::All,
        decls,
        body,
    } = &c.kind
    else {
        return None;
    };
    let [d] = decls.as_slice() else {
        return None;
    };
    let [q] = d.vars.as_slice() else {
        return None;
    };
    if d.disj {
        return None;
    }
    let q = *q;
    match &body.kind {
        TExprKind::Compare {
            op: CmpOp::Eq,
            lhs,
            rhs,
        } => {
            let f = is_q_ref(lhs, q, true)?;
            // 形 1: `all s: T | s.f' = e`
            if whole_owner(m, &d.domain, f) {
                return Some((f, true));
            }
            // 形 2: `all m: T - X | m.f' = m.f`
            let TExprKind::Diff(t, x) = &d.domain.kind else {
                return None;
            };
            if is_q_ref(rhs, q, false) != Some(f) || !whole_owner(m, t, f) {
                return None;
            }
            let mut xs = Vec::new();
            (param_union(m, params, x, &mut xs) && xs.iter().all(|&v| row_written(top, v, f)))
                .then_some((f, false))
        }
        _ => None,
    }
}

fn covered_forms(
    m: &Model,
    params: &[VarId],
    body: &TExpr,
) -> HashMap<*const TExpr, (FieldId, bool)> {
    let mut top = Vec::new();
    conjuncts(body, &mut top);
    let mut out = HashMap::new();
    for c in &top {
        if let Some((f, rhs)) = covered_form(m, params, &top, c) {
            out.insert(*c as *const TExpr, (f, rhs));
        }
    }
    out
}

/// 操作の本体を調べ、`FrameInfo` と「`Full`（E0410 を出す）の場所」を返す。
pub(crate) fn analyze(
    m: &Model,
    params: &[VarId],
    body: &TExpr,
) -> (FrameInfo, Vec<(Target, Span)>) {
    let mut s = Scan {
        m,
        params,
        acc: HashMap::new(),
        visited: HashSet::new(),
        covered: covered_forms(m, params, body),
    };
    s.scan(body, false, false);
    let mut info = FrameInfo::default();
    let mut fulls = Vec::new();
    let mut kind_of = |t: Target, acc: &HashMap<Target, Acc>| match acc.get(&t) {
        None => FrameKind::Untouched,
        Some(a) => {
            if let Some(sp) = a.full {
                fulls.push((t, sp));
                FrameKind::Full
            } else if a.one_sig || a.covered {
                FrameKind::Full
            } else if a.rows.is_empty() {
                FrameKind::Untouched
            } else {
                FrameKind::Rows(a.rows.clone())
            }
        }
    };
    for (i, f) in m.fields.iter().enumerate() {
        if f.is_var {
            let id = FieldId(i as u32);
            let k = kind_of(Target::Field(id), &s.acc);
            info.fields.push((id, k));
        }
    }
    for (i, sg) in m.sigs.iter().enumerate() {
        if sg.is_var {
            let id = SigId(i as u32);
            let k = kind_of(Target::Sig(id), &s.acc);
            info.sigs.push((id, k));
        }
    }
    (info, fulls)
}

// ---- 条件の枝の一部にしか `x.f'` がない場合の検出（警告 E0411。grammar 3.6 の規則 1 の補足） ----

/// `e` の中に、操作の引数 `v` の `f'`（`v.f'`）が出てくるか。
fn is_row(e: &TExpr, v: VarId, f: FieldId) -> bool {
    matches!(
        &e.kind,
        TExprKind::FieldRef { base, field, primed: true }
            if *field == f && matches!(base.kind, TExprKind::Var(b) if b == v)
    )
}

fn has_row(e: &TExpr, v: VarId, f: FieldId) -> bool {
    is_row(e, v, f) || e.children().into_iter().any(|c| has_row(c, v, f))
}

fn first_row(e: &TExpr, v: VarId, f: FieldId) -> Option<Span> {
    if is_row(e, v, f) {
        return Some(e.span);
    }
    e.children().into_iter().find_map(|c| first_row(c, v, f))
}

/// どの場合でも（どの枝を通っても）`v.f'` が出てくるか。
/// `implies`（`else` なし）は、前件が偽の場合に何も書かないので、`false` と見なす。
fn covers(e: &TExpr, v: VarId, f: FieldId) -> bool {
    if !has_row(e, v, f) {
        return false;
    }
    match &e.kind {
        TExprKind::And(cs) => cs.iter().any(|c| covers(c, v, f)),
        TExprKind::Or(cs) => cs.iter().all(|c| covers(c, v, f)),
        TExprKind::IfElse { then, else_, .. } => covers(then, v, f) && covers(else_, v, f),
        TExprKind::Implies(..) => false,
        TExprKind::Let { body, .. } => covers(body, v, f),
        _ => true,
    }
}

fn same(a: &TExpr, b: &TExpr) -> bool {
    use TExprKind::*;
    match (&a.kind, &b.kind) {
        (Var(x), Var(y)) => x == y,
        (Sig(x), Sig(y)) => x == y,
        (Field(x), Field(y)) => x == y,
        (Int(x), Int(y)) => x == y,
        (Atom(x), Atom(y)) => x == y,
        (
            FieldRef {
                base: b1,
                field: f1,
                primed: p1,
            },
            FieldRef {
                base: b2,
                field: f2,
                primed: p2,
            },
        ) => f1 == f2 && p1 == p2 && same(b1, b2),
        (Not(x), Not(y)) => same(x, y),
        (Join(a1, a2), Join(b1, b2)) => same(a1, b1) && same(a2, b2),
        (
            Compare {
                op: o1,
                lhs: l1,
                rhs: r1,
            },
            Compare {
                op: o2,
                lhs: l2,
                rhs: r2,
            },
        ) => o1 == o2 && same(l1, l2) && same(r1, r2),
        _ => false,
    }
}

/// 2 つの条件が、ちょうど反対（`g` と `not g`、`a = b` と `a != b`）か。
fn complementary(g1: &TExpr, g2: &TExpr) -> bool {
    use TExprKind::*;
    match (&g1.kind, &g2.kind) {
        (Not(a), _) if same(a, g2) => true,
        (_, Not(b)) if same(g1, b) => true,
        (
            Compare {
                op: o1,
                lhs: l1,
                rhs: r1,
            },
            Compare {
                op: o2,
                lhs: l2,
                rhs: r2,
            },
        ) => {
            matches!((o1, o2), (CmpOp::Eq, CmpOp::Neq) | (CmpOp::Neq, CmpOp::Eq))
                && same(l1, l2)
                && same(r1, r2)
        }
        _ => false,
    }
}

/// 和集合 `A + B + C` の `Sig` の並び（`Sig` 以外が混ざれば `None`）。
fn sig_union(e: &TExpr, out: &mut Vec<SigId>) -> bool {
    match &e.kind {
        TExprKind::Sig(s) => {
            out.push(*s);
            true
        }
        TExprKind::Union(a, b) => sig_union(a, out) && sig_union(b, out),
        _ => false,
    }
}

/// 前提の連言に `lhs in A + B + C` があり、`lhs = A`・`lhs = B`・`lhs = C` の条件がそろっているか
/// （条件が前提の取りうる値をすべて覆っている）。
fn exhaustive(top: &[&TExpr], guards: &[&TExpr]) -> bool {
    top.iter().any(|c| {
        let TExprKind::Compare {
            op: CmpOp::In,
            lhs,
            rhs,
        } = &c.kind
        else {
            return false;
        };
        let mut set = Vec::new();
        if !sig_union(rhs, &mut set) {
            return false;
        }
        set.iter().all(|x| {
            guards.iter().any(|g| {
                matches!(&g.kind, TExprKind::Compare { op: CmpOp::Eq, lhs: gl, rhs: gr }
                    if same(gl, lhs) && matches!(gr.kind, TExprKind::Sig(y) if y == *x))
            })
        })
    })
}

fn conjuncts<'a>(e: &'a TExpr, out: &mut Vec<&'a TExpr>) {
    if let TExprKind::And(cs) = &e.kind {
        for c in cs {
            conjuncts(c, out);
        }
    } else {
        out.push(e);
    }
}

/// `v.f'` が条件の枝の一部にしか書かれていない `(フィールド, 引数, 場所)` を返す。
/// 場所は、`v.f'` を書いた最初の枝。ほかの枝では `f` の `v` の行が自由に変わる（フレームは効かない）。
/// 規則どおりの意味は変えず、警告にだけ使う。次は警告しない。
/// - どの枝を通っても書いてある（`or` の全部の枝・`implies … else` の両方の枝・連言の 1 つ）
/// - 反対の条件の `implies` が 2 つあり、どちらにも書いてある（`g implies … f' …` と `not g implies … f' …`）
pub(crate) fn partial_branches(
    params: &[VarId],
    body: &TExpr,
    info: &FrameInfo,
) -> Vec<(FieldId, VarId, Span)> {
    let mut out = Vec::new();
    let mut top = Vec::new();
    conjuncts(body, &mut top);
    for (f, kind) in &info.fields {
        let FrameKind::Rows(rows) = kind else {
            continue;
        };
        for &v in rows {
            if !params.contains(&v) || !has_row(body, v, *f) {
                continue;
            }
            if top.iter().any(|c| covers(c, v, *f)) {
                continue;
            }
            let guarded: Vec<&TExpr> = top
                .iter()
                .filter_map(|c| match &c.kind {
                    TExprKind::Implies(g, b) if covers(b, v, *f) => Some(&**g),
                    _ => None,
                })
                .collect();
            let paired = guarded
                .iter()
                .enumerate()
                .any(|(i, g1)| guarded[i + 1..].iter().any(|g2| complementary(g1, g2)));
            if paired || exhaustive(&top, &guarded) {
                continue;
            }
            let at = first_row(body, v, *f).unwrap_or(body.span);
            out.push((*f, v, at));
        }
    }
    out
}
