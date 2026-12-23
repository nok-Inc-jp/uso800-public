//! 時相の演算子を含む関係の式を、「Prop の関数」として組み立てる（Round 26。docs/spec/lean4.md 20 章）。
//!
//! 過去の演算子を使う仕様の反例・例は、式の周期性（`Uso800.PerM`）を式の構造から型クラスで組む（17 章）。
//! `PerM` は `Prop` の式の補題なので、関係の値（`Bool` の関数。`rel.rs` の `Rel`）の中に時相の演算子があると組めない。
//! そこで、時相の演算子を含む関係の式（本体に時相の演算子がある関数の呼び出し・内包表記・条件式・それらの集合演算）は、
//! 引数の組を渡すと「その組が含まれる」という `Prop` の項を返すクロージャ（`RelP`）に訳す。含まれるかどうかを
//! `Bool` にする（`decide`）ことはしないので、`Decidable` も、新しい補題も要らない。`Prop` の中身は、論理演算・
//! 量化子（`∀ t ∈ m.univ`・`∃ t ∈ m.univ`）・`Uso800.AtNow`・時相の演算子だけで、`PerM` のインスタンスが今までどおり組める。
//!
//! 時相の演算子を含まない部分（葉）は、`Rel` で今までどおり訳して、`Uso800.AtNow m_1 (fun w => 葉 = true)` に包む。
//! 値は引数の組の `Bool` の項（`Rel` の `apply`）なので、`PerM.atNow` の `φ` には、量化子の変数だけが入る。

use std::rc::Rc;

use uso800_core::model::*;
use uso800_syntax::Span;

use crate::rel::*;
use crate::tr::{Bind, Gen, Res, Time};

type PGen = Rc<dyn Fn(&[String]) -> String>;

/// 関係の式の「組が含まれる」という `Prop`。`kinds` は列の種類。
#[derive(Clone)]
pub struct RelP {
    pub kinds: Vec<K>,
    f: PGen,
}

impl RelP {
    pub fn make(kinds: Vec<K>, f: impl Fn(&[String]) -> String + 'static) -> RelP {
        RelP {
            kinds,
            f: Rc::new(f),
        }
    }

    pub fn arity(&self) -> usize {
        self.kinds.len()
    }

    /// 引数の組（変数名）を渡した `Prop` の項（式の位置に置ける形に括弧で包む）。
    pub fn apply(&self, xs: &[String]) -> String {
        wrap(&(self.f)(xs))
    }
}

fn same_kinds(span_what: &str, a: &[K], b: &[K], g: &Gen<'_>, span: Span) -> Res<()> {
    if a == b {
        Ok(())
    } else {
        Err(g.unsupported(span, span_what))
    }
}

impl<'m> Gen<'m> {
    /// 式の列の種類（関係の式。整数の式は `[K::I]`）。
    pub(crate) fn sort_kinds(&self, e: &TExpr) -> Res<Vec<K>> {
        match &e.sort {
            Sort::Rel(rt) => self.kinds_of_rt(rt, e.span),
            Sort::Int => Ok(vec![K::I]),
            _ => Err(self.unsupported(e.span, "関係でない式")),
        }
    }

    /// 時相の演算子を含まない関係の式（葉）。`var` を読むなら `AtNow` に包む。
    fn relp_leaf(&mut self, e: &TExpr, kinds: Vec<K>) -> Res<RelP> {
        let reads = self.expr_temporal(e);
        self.relp_from(reads, e.span, kinds, |s| s.rel(e))
    }

    /// `mk` が作る `Rel`（時相の演算子を含まない）を、`Prop` の関数にする。`reads` なら、いまの状態だけの式として
    /// `AtNow` に包む（`mk` は位置を取り直した窓 `w` の時刻で呼ぶ）。
    fn relp_from(
        &mut self,
        reads: bool,
        span: Span,
        kinds: Vec<K>,
        mk: impl FnOnce(&mut Self) -> Res<Rel>,
    ) -> Res<RelP> {
        let (r, wrap_at) = if reads {
            let t = self.now(span)?;
            let mark = self.locals.mark();
            let w = self.locals.alloc("w");
            let old = std::mem::replace(&mut self.in_atom, true);
            let r = self.with_time(
                Time {
                    model: w.clone(),
                    off: t.off,
                },
                mk,
            );
            self.in_atom = old;
            self.locals.release(mark);
            (r?, Some((t.model, w)))
        } else {
            (mk(self)?, None)
        };
        let r = if r.is_empty_lit() {
            r
        } else {
            r.coerce_to(&kinds, &self.fr).unwrap_or(r)
        };
        if !r.is_empty_lit() && r.kinds() != kinds {
            return Err(self.unsupported(span, "列の種類が合わない関係の式"));
        }
        Ok(RelP::make(kinds, move |xs| match &wrap_at {
            Some((m, w)) => format!("Uso800.AtNow {m} (fun {w} => {})", is_true(&r.apply(xs))),
            None => is_true(&r.apply(xs)),
        }))
    }

    /// 子の式を `Prop` の関数にして、列の種類が `kinds` であることを確かめる。
    fn relp_as(&mut self, e: &TExpr, kinds: &[K]) -> Res<RelP> {
        let r = self.relp(e)?;
        same_kinds("列の種類が合わない関係の式", &r.kinds, kinds, self, e.span)?;
        Ok(r)
    }

    /// 関係の式（時相の演算子を含んでもよい）を、`Prop` の関数に訳す。
    pub(crate) fn relp(&mut self, e: &TExpr) -> Res<RelP> {
        use TExprKind::*;
        let kinds = self.sort_kinds(e)?;
        if !self.has_temporal_op(e) {
            return self.relp_leaf(e, kinds);
        }
        match &e.kind {
            CallFun { fun, args } => self.inline_fun(*fun, args, e.span),
            Comprehension { decls, body } => {
                let mark = self.locals.mark();
                let r = (|| -> Res<_> {
                    let (names, ks, guards) = self.bind_decls(decls)?;
                    let b = self.prop(body)?;
                    Ok((names, ks, guards, b))
                })();
                self.locals.release(mark);
                let (names, ks, guards, b) = r?;
                same_kinds("列の種類が合わない内包表記", &ks, &kinds, self, e.span)?;
                let flat: Vec<String> = guards.into_iter().flatten().chain([b]).collect();
                let lam = format!("(fun {} => {})", names.join(" "), and_all(&flat));
                Ok(RelP::make(kinds, move |xs| {
                    format!("({lam} {})", xs.join(" "))
                }))
            }
            IfElse { cond, then, else_ } => {
                let c = wrap(&self.prop(cond)?);
                let a = self.relp_as(then, &kinds)?;
                let b = self.relp_as(else_, &kinds)?;
                Ok(RelP::make(kinds, move |xs| {
                    format!("({c} ∧ {}) ∨ (¬ {c} ∧ {})", a.apply(xs), b.apply(xs))
                }))
            }
            Union(a, b) | Inter(a, b) | Diff(a, b) => {
                let (x, y) = (self.relp_as(a, &kinds)?, self.relp_as(b, &kinds)?);
                let op = match &e.kind {
                    Union(..) => "∨",
                    Inter(..) => "∧",
                    _ => "∧ ¬",
                };
                Ok(RelP::make(kinds, move |xs| {
                    format!("{} {op} {}", x.apply(xs), y.apply(xs))
                }))
            }
            Join(a, b) => {
                let (x, y) = (self.relp(a)?, self.relp(b)?);
                self.relp_join(x, y, kinds, e.span)
            }
            FieldRef {
                base,
                field,
                primed,
            } => {
                let x = self.relp(base)?;
                let fk = self.field_kinds(*field)?;
                let fd = self.model.field(*field);
                let (fid, primed) = (*field, *primed);
                let y = self.relp_from(fd.is_var, e.span, fk, move |s| {
                    s.field_rel(fid, primed, e.span)
                })?;
                self.relp_join(x, y, kinds, e.span)
            }
            Product { lhs, rhs, .. } => {
                let (x, y) = (self.relp(lhs)?, self.relp(rhs)?);
                let ks: Vec<K> = x.kinds.iter().chain(&y.kinds).copied().collect();
                same_kinds("列の種類が合わない積", &ks, &kinds, self, e.span)?;
                let la = x.arity();
                Ok(RelP::make(kinds, move |xs| {
                    format!("{} ∧ {}", x.apply(&xs[..la]), y.apply(&xs[la..]))
                }))
            }
            DomRestr(s, r) => {
                let (x, y) = (self.relp(s)?, self.relp_as(r, &kinds)?);
                same_kinds(
                    "列の種類が合わない制限",
                    &x.kinds,
                    &kinds[..1],
                    self,
                    e.span,
                )?;
                Ok(RelP::make(kinds, move |xs| {
                    format!("{} ∧ {}", x.apply(&xs[..1]), y.apply(xs))
                }))
            }
            RanRestr(r, s) => {
                let (x, y) = (self.relp_as(r, &kinds)?, self.relp(s)?);
                let n = kinds.len();
                same_kinds(
                    "列の種類が合わない制限",
                    &y.kinds,
                    &kinds[n - 1..],
                    self,
                    e.span,
                )?;
                Ok(RelP::make(kinds, move |xs| {
                    format!("{} ∧ {}", x.apply(xs), y.apply(&xs[xs.len() - 1..]))
                }))
            }
            Transpose(a) => {
                let rev: Vec<K> = kinds.iter().rev().copied().collect();
                let x = self.relp_as(a, &rev)?;
                Ok(RelP::make(kinds, move |xs| {
                    let r: Vec<String> = xs.iter().rev().cloned().collect();
                    x.apply(&r)
                }))
            }
            Prime(a) => {
                let t = self.now(e.span)?.next();
                let x = self.with_time(t, |s| s.relp(a))?;
                same_kinds("列の種類が合わない式", &x.kinds, &kinds, self, e.span)?;
                Ok(x)
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.relp_as(body, &kinds)
            }
            _ => Err(self.unsupported(e.span, "時相の演算子を含む、この形の関係の式")),
        }
    }

    /// `a >> b`: つなぐ列を `∃ z ∈ 定義域, a(…, z) ∧ b(z, …)` で書く。
    fn relp_join(&mut self, x: RelP, y: RelP, kinds: Vec<K>, span: Span) -> Res<RelP> {
        let (la, lb) = (x.arity(), y.arity());
        if la == 0 || lb == 0 || x.kinds[la - 1] != y.kinds[0] {
            return Err(self.unsupported(span, "つなぐ列の種類が違う関係の結合"));
        }
        let ks: Vec<K> = x.kinds[..la - 1]
            .iter()
            .chain(&y.kinds[1..])
            .copied()
            .collect();
        same_kinds("列の種類が合わない結合", &ks, &kinds, self, span)?;
        let mid = x.kinds[la - 1];
        let fr = self.fr.clone();
        Ok(RelP::make(kinds, move |xs| {
            let z = fr.next();
            let mut xa = xs[..la - 1].to_vec();
            xa.push(z.clone());
            let mut xb = vec![z.clone()];
            xb.extend(xs[la - 1..].iter().cloned());
            format!(
                "{}{} ∧ {}",
                exists_prefix(std::slice::from_ref(&z), &[mid]),
                x.apply(&xa),
                y.apply(&xb)
            )
        }))
    }

    /// 本体に時相の演算子がある関数の呼び出しを、呼び出しの場所で展開する（Round 26）。述語の展開（`inline_pred`）と同じ。
    /// 引数は呼び出しの時刻の値で渡し、`var` を読む引数は `hoist_arg` で値に束縛する。
    pub(crate) fn inline_fun(&mut self, fun: FunId, args: &[TExpr], span: Span) -> Res<RelP> {
        let f = self.model.fun(fun);
        let kinds = self.kinds_of_rt(&f.ret, span)?;
        let mark = self.locals.mark();
        let r = self.bind_call_args(&f.params, args);
        let (binds, hoisted) = match r {
            Ok(x) => x,
            Err(e) => {
                self.locals.release(mark);
                return Err(e);
            }
        };
        let mut saved: Vec<(VarId, Option<Bind>)> = Vec::new();
        for (pv, b) in binds {
            saved.push((pv, self.env.get(&pv).cloned()));
            self.env.insert(pv, b);
        }
        let body = self.relp_as(&f.body, &kinds);
        for (pv, old) in saved.into_iter().rev() {
            match old {
                Some(b) => self.env.insert(pv, b),
                None => self.env.remove(&pv),
            };
        }
        self.locals.release(mark);
        let body = body?;
        if hoisted.is_empty() {
            return Ok(body);
        }
        // 束縛した値は引数の値で一意に決まる
        Ok(RelP::make(kinds, move |xs| {
            format!("{hoisted}{}", body.apply(xs))
        }))
    }

    /// 時相の演算子を含む関係の式の `some`・`no`・`lone`・`one`（Prop。真の側）。
    pub(crate) fn relp_mult(&mut self, m: Mult, r: &RelP) -> String {
        let k = r.arity();
        let kinds = r.kinds.clone();
        let some = |fr: &Fresh| {
            let vs = fr.many(k);
            format!("{}{}", exists_prefix(&vs, &kinds), r.apply(&vs))
        };
        let lone = |fr: &Fresh| {
            let xs = fr.many(k);
            let ys = fr.many(k);
            let vs: Vec<String> = xs.iter().chain(&ys).cloned().collect();
            let ks: Vec<K> = kinds.iter().chain(&kinds).copied().collect();
            format!(
                "{}{} → {} → {}",
                forall_prefix(&vs, &ks),
                r.apply(&xs),
                r.apply(&ys),
                tuple_eq(&xs, &ys)
            )
        };
        match m {
            Mult::Some => some(&self.fr),
            Mult::No => format!("¬ ({})", some(&self.fr)),
            Mult::Lone => lone(&self.fr),
            Mult::One => format!("({}) ∧ ({})", some(&self.fr), lone(&self.fr)),
        }
    }

    /// 時相の演算子を含む関係の式どうしの `in`・`=`・`!=`（Prop）。
    pub(crate) fn relp_compare(
        &mut self,
        op: CmpOp,
        l: &RelP,
        r: &RelP,
        span: Span,
    ) -> Res<String> {
        same_kinds("列の種類が合わない比較", &l.kinds, &r.kinds, self, span)?;
        let vs = self.fr.many(l.arity());
        let all = forall_prefix(&vs, &l.kinds);
        let (a, b) = (l.apply(&vs), r.apply(&vs));
        Ok(match op {
            CmpOp::In => format!("{all}{a} → {b}"),
            CmpOp::Eq => format!("{all}{a} ↔ {b}"),
            CmpOp::Neq => format!("¬ ({all}{a} ↔ {b})"),
            _ => return Err(self.unsupported(span, "この比較")),
        })
    }

    /// 時相の演算子を含む `some r`・`a in r` などの論理式（真の側, 偽の側）。
    pub(crate) fn rel_prop_pn(&mut self, e: &TExpr) -> Res<(String, String)> {
        let p = match &e.kind {
            TExprKind::Mult { mult, e: x } => {
                let r = self.relp(x)?;
                self.relp_mult(*mult, &r)
            }
            TExprKind::Compare { op, lhs, rhs } => {
                let l = self.relp(lhs)?;
                let r = self.relp(rhs)?;
                self.relp_compare(*op, &l, &r, e.span)?
            }
            _ => return Err(self.unsupported(e.span, "この形の論理式")),
        };
        let n = format!("¬ {}", wrap(&p));
        Ok((p, n))
    }
}
