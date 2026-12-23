//! 整数の書き出し（Round 13。docs/spec/lean4.md 11 章）。
//!
//! 意味は uso800 の評価器（`uso800-core/src/eval.rs`）と同じ。
//!
//! - 整数の式は Lean の項（型 `IV N = Option (BitVec N)`。`none` は未定義）に訳す。演算は `lean/Uso800/Int.lean`
//! - 論理式は、桁あふれ・0 での除算がありうる（`poison`）とき、「定義されていて真」と「定義されていて偽」の
//!   2 つの `Prop` の組に訳す（`tr.rs` の `pn`）。比較はここ（`compare_pn`）
//! - 整数の集合 ↔ 整数の変換は評価器の `int_of_rel`（要素の値の和）・`cast_int`（その値の原子 1 つ）と同じ

use uso800_core::model::*;
use uso800_syntax::Span;

use crate::rel::*;
use crate::tr::*;

impl Gen<'_> {
    /// 式が「未定義になりうる原子を含むか」。評価器の `poison` と同じ規則。
    pub(crate) fn poison(&mut self, e: &TExpr) -> bool {
        let key = e as *const TExpr as usize;
        if let Some(&b) = self.poison_memo.get(&key) {
            return b;
        }
        let mut r = match &e.kind {
            TExprKind::Compare { op, lhs, rhs } => {
                self.rej
                    && (matches!(op, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge)
                        || lhs.sort == Sort::Int
                        || rhs.sort == Sort::Int)
            }
            TExprKind::IntOp {
                op: IntOpKind::Div | IntOpKind::Rem,
                ..
            } => true,
            _ => false,
        };
        if !r {
            r = e.children().into_iter().any(|c| self.poison(c));
        }
        if !r {
            let model = self.model;
            r = match &e.kind {
                TExprKind::CallPred { pred, .. } => self.poison(&model.pred(*pred).body),
                TExprKind::CallFun { fun, .. } => self.poison(&model.fun(*fun).body),
                _ => false,
            };
        }
        self.poison_memo.insert(key, r);
        r
    }

    /// 整数を集合にする（その値の原子 1 つ。未定義なら空）。整数の原子がなければ空。
    pub(crate) fn cast_int(&self, t: &str) -> Rel {
        if !self.int_atoms {
            return Rel::Empty(1);
        }
        let t = t.to_string();
        Rel::make(vec![K::I], move |x| format!("decide ({t} = some {})", x[0]))
    }

    /// 関数の呼び出しの項（括弧なし）。
    pub(crate) fn call_fun_text(&mut self, fun: FunId, args: &[TExpr], span: Span) -> Res<String> {
        let f = self.model.fun(fun);
        let mut s = format!("m.{}", self.nm.funs[fun.index()]);
        if self.temporal_fun[fun.index()] {
            s = format!(
                "{}.{}",
                self.now(span)?.model_expr(),
                self.nm.funs[fun.index()]
            );
        }
        for (p, a) in f.params.iter().zip(args) {
            s = format!("{s} {}", self.arg_term(*p, a)?);
        }
        Ok(s)
    }

    /// 整数の集合を整数にする（評価器の `int_of_rel`: 要素の値の和。空なら 0）。
    fn int_of_rel_term(&mut self, r: &Rel, span: Span) -> Res<String> {
        let rej = self.rej;
        let zero = format!("(IV.lit N {rej} 0)");
        match r {
            Rel::Empty(_) => Ok(zero),
            _ => match r.kinds()[..] {
                // 整数でない原子は値を持たないので、和は 0
                [K::A] => Ok(zero),
                [K::I] => Ok(format!("(IV.ofSet N {rej} {})", r.as_fn(&self.fr))),
                _ => {
                    Err(self.int_unsupported(span, "整数の列が 2 つ以上ある関係を整数として使う式"))
                }
            },
        }
    }

    /// 集合の要素の個数（`Nat` の項）。
    fn count_term(&mut self, r: &Rel) -> String {
        if r.is_empty_lit() {
            return "0".to_string();
        }
        let ks = r.kinds();
        let vs = self.fr.many(ks.len());
        let mut s = format!("(bif {} then 1 else 0)", r.apply(&vs));
        for (v, k) in vs.iter().zip(&ks).rev() {
            s = format!("(cnt {} fun {v} => {s})", k.dom_p());
        }
        s
    }

    fn has_time_quant(e: &TExpr) -> bool {
        let mut found = false;
        e.walk(&mut |n| {
            if matches!(
                n.kind,
                TExprKind::Always(_)
                    | TExprKind::Eventually(_)
                    | TExprKind::Until(..)
                    | TExprKind::Releases(..)
                    | TExprKind::Before(_)
                    | TExprKind::Once(_)
                    | TExprKind::Historically(_)
                    | TExprKind::Since(..)
                    | TExprKind::Triggered(..)
            ) {
                found = true;
            }
        });
        found
    }

    /// 整数の式を Lean の項（`IV N`）にする。
    pub fn int_term(&mut self, e: &TExpr) -> Res<String> {
        use TExprKind::*;
        let rej = self.rej;
        if e.sort == Sort::Int {
            return Ok(match &e.kind {
                Int(c) => {
                    let c = if *c < 0 {
                        format!("({c})")
                    } else {
                        c.to_string()
                    };
                    format!("(IV.lit N {rej} {c})")
                }
                Card(a) => {
                    let r = self.rel(a)?;
                    let n = self.count_term(&r);
                    format!("(IV.ofNat N {rej} {n})")
                }
                IntOp { op, args } => {
                    let a = self.int_term(&args[0])?;
                    let b = self.int_term(&args[1])?;
                    match op {
                        IntOpKind::Plus => format!("(IV.plus {rej} {a} {b})"),
                        IntOpKind::Minus => format!("(IV.minus {rej} {a} {b})"),
                        IntOpKind::Mul => format!("(IV.mul {rej} {a} {b})"),
                        IntOpKind::Div => format!("(IV.div {rej} {a} {b})"),
                        IntOpKind::Rem => format!("(IV.rem {a} {b})"),
                    }
                }
                Quant {
                    quant: uso800_core::model::Quant::Sum,
                    decls,
                    body,
                } => self.sum_term(decls, body)?,
                IfElse { cond, then, else_ } => {
                    if Self::has_time_quant(cond) {
                        return Err(self.int_unsupported(
                            e.span,
                            "時相演算子（`always` など）を条件にした整数の条件式",
                        ));
                    }
                    let (cp, cn) = self.pn(cond)?;
                    let (a, b) = (self.int_term(then)?, self.int_term(else_)?);
                    format!("(IV.ite ({cp}) ({cn}) {a} {b})")
                }
                Let { bindings, body } => {
                    self.bind_lets(bindings)?;
                    self.int_term(body)?
                }
                Var(v) => match self.env.get(v) {
                    Some(Bind::Int(t)) => t.clone(),
                    Some(Bind::Atom(x, K::I)) => format!("(some {x})"),
                    _ => return Err(self.int_unsupported(e.span, "束縛されていない整数の変数")),
                },
                CallFun { fun, args } => {
                    let s = self.call_fun_text(*fun, args, e.span)?;
                    if self.model.fun(*fun).body.sort == Sort::Int {
                        format!("({s})")
                    } else {
                        let k = self.kinds_of_rt(&self.model.fun(*fun).ret, e.span)?;
                        self.int_of_rel_term(&Rel::Named(s, k), e.span)?
                    }
                }
                _ => return Err(self.int_unsupported(e.span, "この形の整数の式")),
            });
        }
        // 整数でない種類の式（整数の集合・整数を持つ引数）を整数として使う
        match &e.kind {
            Var(v) => match self.env.get(v) {
                Some(Bind::Int(t)) => return Ok(t.clone()),
                Some(Bind::Atom(x, K::I)) => return Ok(format!("(some {x})")),
                _ => {}
            },
            CallFun { fun, args } if self.model.fun(*fun).body.sort == Sort::Int => {
                let s = self.call_fun_text(*fun, args, e.span)?;
                return Ok(format!("({s})"));
            }
            _ => {}
        }
        let r = self.rel(e)?;
        self.int_of_rel_term(&r, e.span)
    }

    /// `sum x: A | e`。評価器と同じく、定義域に入る組ごとの本体の値を並べ、`IV.sum` で足す。
    fn sum_term(&mut self, decls: &[QuantDecl], body: &TExpr) -> Res<String> {
        let rej = self.rej;
        let mark = self.locals.mark();
        let r = (|| {
            let (names, kinds, guards) = self.bind_decls(decls)?;
            let b = self.int_term(body)?;
            let mut inner = format!("[{b}]");
            for ((n, k), g) in names.iter().zip(&kinds).zip(&guards).rev() {
                inner = if g.is_empty() {
                    format!("({}.flatMap fun {n} => {inner})", k.dom_p())
                } else {
                    format!(
                        "({}.flatMap fun {n} => if {} then {inner} else [])",
                        k.dom_p(),
                        and_all(g)
                    )
                };
            }
            Ok(format!("(IV.sum N {rej} {inner})"))
        })();
        self.locals.release(mark);
        r
    }

    /// 比較の（真の側, 偽の側）。`poisoned` のときは、整数の未定義を含めて訳す（評価器の `eval_cmp`）。
    pub(crate) fn compare_pn(
        &mut self,
        op: CmpOp,
        lhs: &TExpr,
        rhs: &TExpr,
        poisoned: bool,
        span: Span,
    ) -> Res<(String, String)> {
        let ordering = matches!(op, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge);
        if ordering || (lhs.sort == Sort::Int && rhs.sort == Sort::Int) {
            let a = self.int_term(lhs)?;
            let b = self.int_term(rhs)?;
            let f = match op {
                CmpOp::Lt => "lt",
                CmpOp::Gt => "gt",
                CmpOp::Le => "le",
                CmpOp::Ge => "ge",
                CmpOp::Neq => "ne",
                CmpOp::Eq | CmpOp::In => "eq",
            };
            let c = format!("IV.{f} {a} {b}");
            return Ok((format!("{c} = some true"), format!("{c} = some false")));
        }
        // 集合どうしの比較（整数は、その値の原子 1 つの集合にして比べる）
        let mut defined: Vec<String> = Vec::new();
        let mut sides: Vec<Rel> = Vec::new();
        for side in [lhs, rhs] {
            if side.sort == Sort::Int {
                let t = self.int_term(side)?;
                defined.push(format!("{t}.isSome = true"));
                sides.push(self.cast_int(&t));
            } else {
                sides.push(self.rel(side)?);
            }
        }
        let g = self.set_compare(op, &sides[0], &sides[1], span)?;
        if poisoned && !defined.is_empty() {
            let neg = format!("¬ {}", wrap(&g));
            let mut pos = defined.clone();
            pos.push(g);
            let mut ng = defined;
            ng.push(neg);
            Ok((and_all(&pos), and_all(&ng)))
        } else {
            let n = format!("¬ {}", wrap(&g));
            Ok((g, n))
        }
    }

    /// 集合どうしの `in`・`=`・`!=`（Prop）。
    pub(crate) fn set_compare(&mut self, op: CmpOp, l: &Rel, r: &Rel, span: Span) -> Res<String> {
        // 列の種類が違うときは、混ざる列（`K::M`）に合わせる（`in` は左辺の種類に右辺を合わせられるなら合わせる）
        let ks = if l.is_empty_lit() {
            r.kinds()
        } else if r.is_empty_lit()
            || l.kinds() == r.kinds()
            || (op == CmpOp::In && r.coerce_to(&l.kinds(), &self.fr).is_some())
        {
            l.kinds()
        } else {
            Rel::join_kinds(&l.kinds(), &r.kinds())
        };
        let coerced = (l.coerce_to(&ks, &self.fr), r.coerce_to(&ks, &self.fr));
        let (Some(l), Some(r)) = coerced else {
            return Err(self.int_unsupported(span, "整数と sig の原子の集合どうしの比較"));
        };
        let eq = |fr: &Fresh| -> String {
            match (&l, &r) {
                (Rel::Atom(a, _), Rel::Atom(b, _)) => format!("{a} = {b}"),
                _ => {
                    let vs = fr.many(l.arity());
                    format!(
                        "{}{} = {}",
                        forall_prefix(&vs, &ks),
                        l.apply(&vs),
                        r.apply(&vs)
                    )
                }
            }
        };
        Ok(match op {
            CmpOp::In => match &l {
                Rel::Atom(a, _) => is_true(&r.apply(std::slice::from_ref(a))),
                _ => {
                    let vs = self.fr.many(l.arity());
                    format!(
                        "{}{} → {}",
                        forall_prefix(&vs, &ks),
                        is_true(&l.apply(&vs)),
                        is_true(&r.apply(&vs))
                    )
                }
            },
            CmpOp::Eq => eq(&self.fr),
            CmpOp::Neq => match (&l, &r) {
                (Rel::Atom(a, _), Rel::Atom(b, _)) => format!("{a} ≠ {b}"),
                _ => format!("¬ ({})", eq(&self.fr)),
            },
            _ => return Err(self.int_unsupported(span, "この比較")),
        })
    }
}
