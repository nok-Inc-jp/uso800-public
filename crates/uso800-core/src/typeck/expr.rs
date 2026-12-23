//! 式の型検査。

use uso800_syntax::ast::{self, BinOp, Block, DeclMult, Expr, ExprKind, Ident, UnOp, VarDecl};
use uso800_syntax::{Diagnostic, Span, codes};

use super::{Bind, Checker, INT_OPS};
use crate::model::*;

fn sort_ja(s: &Sort) -> String {
    match s {
        Sort::Bool => "真偽値".into(),
        Sort::Int => "整数".into(),
        Sort::Rel(r) => format!("{} 項の関係（集合）", r.arity),
        Sort::Error => "?".into(),
    }
}

fn sort_en(s: &Sort) -> String {
    match s {
        Sort::Bool => "a boolean".into(),
        Sort::Int => "an integer".into(),
        Sort::Rel(r) => format!("a relation of arity {}", r.arity),
        Sort::Error => "?".into(),
    }
}

/// 式として使える形に直した 1 項の関係型（整数なら `Int` の列）。
fn int_like(s: &Sort) -> bool {
    match s {
        Sort::Int => true,
        Sort::Rel(r) => r.is_int_set(),
        _ => false,
    }
}

impl<'a> Checker<'a> {
    fn bad_bool(&self, span: Span) -> TExpr {
        TExpr::new(TExprKind::Error, Sort::Bool, span)
    }

    pub fn node(&self, kind: TExprKind, sort: Sort, span: Span) -> TExpr {
        TExpr::new(kind, sort, span)
    }

    fn b(e: TExpr) -> Box<TExpr> {
        Box::new(e)
    }

    /// 真偽値が必要な場所。違えば E0301。診断済み（`Error`）なら黙って `false`。
    pub fn want_bool(&mut self, t: &TExpr) -> bool {
        match &t.sort {
            Sort::Bool => true,
            Sort::Error => false,
            s => {
                let s = s.clone();
                self.error(
                    codes::SORT_MISMATCH,
                    t.span,
                    format!("真偽値が必要な場所に{}があります", sort_ja(&s)),
                    format!("expected a boolean, found {}", sort_en(&s)),
                );
                false
            }
        }
    }

    /// 関係が必要な場所。
    pub fn want_rel(&mut self, t: &TExpr) -> Option<RelType> {
        match &t.sort {
            Sort::Rel(r) => Some(r.clone()),
            Sort::Error => None,
            s => {
                let s = s.clone();
                let hint = if s == Sort::Bool {
                    "（`some` などの多重度で真偽値にできますが、逆はできません）"
                } else {
                    "（整数は `Int` の集合として使えます。整数 1 つを集合の要素として足すときは `{ x: Int | x = その値 }` と書きます）"
                };
                self.error(
                    codes::SORT_MISMATCH,
                    t.span,
                    format!("集合（関係）が必要な場所に{}があります{hint}", sort_ja(&s)),
                    format!("expected a set/relation, found {}", sort_en(&s)),
                );
                None
            }
        }
    }

    /// 整数が必要な場所（`Int` だけの 1 項の関係も可）。
    fn want_int(&mut self, t: &TExpr) -> bool {
        match &t.sort {
            s if int_like(s) => true,
            Sort::Error => false,
            s => {
                let s = s.clone();
                self.error(
                    codes::SORT_MISMATCH,
                    t.span,
                    format!("整数が必要な場所に{}があります", sort_ja(&s)),
                    format!("expected an integer, found {}", sort_en(&s)),
                );
                false
            }
        }
    }

    /// 関数の本体などを、宣言した関係型と突き合わせる。
    pub fn check_against(&mut self, t: &TExpr, ret: &RelType, ja: &str, en: &str) {
        match &t.sort {
            Sort::Error => {}
            Sort::Rel(r) => {
                if r.arity != ret.arity {
                    self.error(
                        codes::ARITY_MISMATCH,
                        t.span,
                        format!("{ja}は {} 項ですが、宣言は {} 項です", r.arity, ret.arity),
                        format!(
                            "{en} has arity {}, declared arity is {}",
                            r.arity, ret.arity
                        ),
                    );
                }
            }
            Sort::Int if ret.is_int_set() => {}
            s => {
                let s = s.clone();
                self.error(
                    codes::SORT_MISMATCH,
                    t.span,
                    format!(
                        "{ja}が{}になっていますが、{} 項の関係が必要です",
                        sort_ja(&s),
                        ret.arity
                    ),
                    format!(
                        "{en} is {}, but a relation of arity {} is expected",
                        sort_en(&s),
                        ret.arity
                    ),
                );
            }
        }
    }

    pub fn block_expr(&mut self, b: &Block) -> TExpr {
        self.block_list(&b.exprs, b.span)
    }

    fn block_list(&mut self, es: &[Expr], span: Span) -> TExpr {
        if es.len() == 1 {
            return self.expr(&es[0]);
        }
        let mut v = Vec::new();
        let mut ok = true;
        for e in es {
            let t = self.expr(e);
            ok &= self.want_bool(&t);
            v.push(t);
        }
        let kind = if ok {
            TExprKind::And(v)
        } else {
            TExprKind::Error
        };
        self.node(kind, Sort::Bool, span)
    }

    pub fn expr(&mut self, e: &Expr) -> TExpr {
        let span = e.span;
        match &e.kind {
            ExprKind::Name(n) => self.name_expr(n, span),
            ExprKind::Int(i) => self.node(TExprKind::Int(*i), Sort::Int, span),
            ExprKind::Str(s) => self.node(
                TExprKind::Str(s.clone()),
                Sort::Rel(RelType::unary(ColType::of(Base::Str))),
                span,
            ),
            ExprKind::Atom(a) => self.node(
                TExprKind::Atom(a.clone()),
                Sort::Rel(RelType::unary(ColType::Univ)),
                span,
            ),
            ExprKind::Univ => self.node(
                TExprKind::Univ,
                Sort::Rel(RelType::unary(ColType::Univ)),
                span,
            ),
            ExprKind::None => self.node(
                TExprKind::None,
                Sort::Rel(RelType::unary(ColType::Univ)),
                span,
            ),
            ExprKind::Iden => self.node(
                TExprKind::Iden,
                Sort::Rel(RelType::new(vec![ColType::Univ, ColType::Univ])),
                span,
            ),
            ExprKind::Field {
                base,
                field,
                primed,
            } => self.field_expr(e, base, field, *primed),
            ExprKind::Prime(inner) => self.prime(inner, span),
            ExprKind::Call { name, args } => self.call(name, args, span),
            ExprKind::Unary { op, expr } => self.unary(*op, expr, span),
            ExprKind::Mult { mult, expr } => {
                let t = self.expr(expr);
                let ok = self.want_rel(&t).is_some();
                if ok {
                    self.node(
                        TExprKind::Mult {
                            mult: *mult,
                            e: Self::b(t),
                        },
                        Sort::Bool,
                        span,
                    )
                } else {
                    self.bad_bool(span)
                }
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, span),
            ExprKind::Arrow {
                lhs,
                lhs_mult,
                rhs_mult,
                rhs,
            } => {
                let (l, r) = (self.expr(lhs), self.expr(rhs));
                let (lt, rt) = (self.want_rel(&l), self.want_rel(&r));
                let (Some(lt), Some(rt)) = (lt, rt) else {
                    return TExpr::error(span);
                };
                let cols = [lt.columns, rt.columns].concat();
                self.node(
                    TExprKind::Product {
                        lhs: Self::b(l),
                        lhs_mult: *lhs_mult,
                        rhs_mult: *rhs_mult,
                        rhs: Self::b(r),
                    },
                    Sort::Rel(RelType::new(cols)),
                    span,
                )
            }
            ExprKind::IfElse { cond, then, else_ } => self.if_else(cond, then, else_, span),
            ExprKind::Quant { quant, decls, body } => {
                self.push_scope();
                let qd = self.quant_decls(decls);
                let b = self.expr(body);
                self.pop_scope();
                let (ok, sort) = if *quant == ast::Quant::Sum {
                    (self.want_int(&b), Sort::Int)
                } else {
                    (self.want_bool(&b), Sort::Bool)
                };
                let kind = if ok {
                    TExprKind::Quant {
                        quant: *quant,
                        decls: qd,
                        body: Self::b(b),
                    }
                } else {
                    TExprKind::Error
                };
                self.node(kind, sort, span)
            }
            ExprKind::Let { bindings, body } => {
                self.push_scope();
                let mut bs = Vec::new();
                for lb in bindings {
                    let v = self.expr(&lb.value);
                    let id = self.new_var(&lb.name, v.sort.clone(), DeclMult::One);
                    self.bind(&lb.name.text, Bind::Var(id));
                    bs.push((id, v));
                }
                let b = self.expr(body);
                self.pop_scope();
                let sort = b.sort.clone();
                self.node(
                    TExprKind::Let {
                        bindings: bs,
                        body: Self::b(b),
                    },
                    sort,
                    span,
                )
            }
            ExprKind::Comprehension { decls, body } => {
                self.push_scope();
                let qd = self.quant_decls(decls);
                let b = self.expr(body);
                self.pop_scope();
                let ok = self.want_bool(&b);
                let mut cols = Vec::new();
                for d in &qd {
                    let c = match &d.domain.sort {
                        Sort::Rel(r) => r.columns[0].clone(),
                        _ => ColType::Univ,
                    };
                    cols.extend(std::iter::repeat_n(c, d.vars.len()));
                }
                if cols.is_empty() || !ok {
                    return TExpr::error(span);
                }
                self.node(
                    TExprKind::Comprehension {
                        decls: qd,
                        body: Self::b(b),
                    },
                    Sort::Rel(RelType::new(cols)),
                    span,
                )
            }
            ExprKind::Block(es) => self.block_list(es, span),
        }
    }

    /// `disj` が変数 1 つだけの宣言に付いている（`all disj a: A, b: A | …` の `a` だけ）。`disj` は宣言の中の変数どうしにだけ
    /// 効くので、何も効かない。`a = b` の組が残る（Alloy も同じ。Round 31）。
    pub(crate) fn warn_disj_single(&mut self, vd: &VarDecl) {
        if vd.disj && vd.names.len() == 1 {
            let n = &vd.names[0].text;
            self.diags.push(Diagnostic::warning(
                codes::DISJ_SINGLE,
                vd.span,
                format!(
                    "`disj` が変数「{n}」1 つだけの宣言に付いているので、何も効きません（`disj` は同じ宣言の中の変数どうしにだけ効きます）。`all disj {n}, y: T | …` のように、1 つの宣言にまとめてください"
                ),
                format!(
                    "`disj` is applied to a declaration with the single variable `{n}`, so it has no effect (`disj` only relates variables of the same declaration); write `all disj {n}, y: T | …`"
                ),
            ));
        }
    }

    /// 量化子・内包の変数の宣言（スコープは呼び出し側が積む）。
    fn quant_decls(&mut self, decls: &[VarDecl]) -> Vec<QuantDecl> {
        let mut out = Vec::new();
        for vd in decls {
            self.warn_disj_single(vd);
            let dom = self.expr(&vd.ty);
            if vd.seq {
                self.error(
                    codes::SEQ_USE,
                    vd.span,
                    "量化子の変数に `seq` は付けられません（列そのものを量化する高階の量化はまだ使えません）。列を持つフィールドの量化は `all o: Owner | ... o.f ...` と書いてください".into(),
                    "`seq` cannot be used in a quantifier declaration (higher-order quantification is not supported)".into(),
                );
            }
            if let Some(m) = vd.mult
                && m != DeclMult::One
            {
                self.error(
                    codes::NOT_SUPPORTED_YET,
                    vd.span,
                    format!(
                        "`{}` を付けた量化（高階の量化）はまだ使えません。定義域は 1 項の集合で、変数は 1 つの原子です",
                        m.as_str()
                    ),
                    format!("higher-order quantification (`{}`) is not supported yet", m.as_str()),
                );
            }
            let col = match self.want_rel(&dom) {
                Some(r) if r.arity == 1 => r.columns[0].clone(),
                Some(r) => {
                    self.error(
                        codes::ARITY_MISMATCH,
                        dom.span,
                        format!("量化子の定義域は 1 項の集合ですが、{} 項です", r.arity),
                        format!("a quantifier domain must be unary, found arity {}", r.arity),
                    );
                    ColType::Univ
                }
                None => ColType::Univ,
            };
            let rt = RelType::unary(col);
            let dom = if dom.is_error() {
                TExpr::new(TExprKind::Error, Sort::Rel(rt.clone()), dom.span)
            } else {
                dom
            };
            let mut vars = Vec::new();
            for n in &vd.names {
                if self.in_top_scope(&n.text) {
                    self.error(
                        codes::DUPLICATE_NAME,
                        n.span,
                        format!("変数「{}」が重複しています", n.text),
                        format!("duplicate variable `{}`", n.text),
                    );
                }
                let v = self.new_var(n, Sort::Rel(rt.clone()), DeclMult::One);
                self.bind(&n.text, Bind::Var(v));
                vars.push(v);
            }
            out.push(QuantDecl {
                vars,
                disj: vd.disj,
                domain: dom,
            });
        }
        out
    }

    // ---- 名前 ----

    fn name_expr(&mut self, name: &str, span: Span) -> TExpr {
        if let Some(b) = self.lookup_local(name) {
            return match b {
                Bind::Var(v) => {
                    let sort = self.m.var(v).sort.clone();
                    self.node(TExprKind::Var(v), sort, span)
                }
                Bind::Subst(t) => *t,
            };
        }
        match name {
            "Int" => {
                return self.node(
                    TExprKind::IntSet,
                    Sort::Rel(RelType::unary(ColType::of(Base::Int))),
                    span,
                );
            }
            // 列の添字の集合 `0 .. N-1`（組み込みの演算の定義の中でだけ使う名前）
            "__seq_Int" => {
                return self.node(
                    TExprKind::SeqInts,
                    Sort::Rel(RelType::unary(ColType::of(Base::Int))),
                    span,
                );
            }
            "String" => {
                return self.node(
                    TExprKind::StringSet,
                    Sort::Rel(RelType::unary(ColType::of(Base::Str))),
                    span,
                );
            }
            _ => {}
        }
        if let Some(&s) = self.sig_names.get(name) {
            let ty = self.m.sig_type(s);
            return self.node(TExprKind::Sig(s), Sort::Rel(ty), span);
        }
        if let Some(fs) = self.field_names.get(name).cloned() {
            if fs.len() == 1 {
                let ty = self.m.field_type(fs[0]);
                return self.node(TExprKind::Field(fs[0]), Sort::Rel(ty), span);
            }
            let owners: Vec<String> = fs
                .iter()
                .map(|f| self.m.sig(self.m.field(*f).owner).name.clone())
                .collect();
            self.error(
                codes::AMBIGUOUS_FIELD,
                span,
                format!(
                    "フィールド「{name}」は {} にあり、どれか決められません。`x.{name}` の形で書いてください",
                    owners.join("、")
                ),
                format!("field `{name}` exists in several signatures; write `x.{name}` to choose"),
            );
            return TExpr::error(span);
        }
        if self.pred_names.contains_key(name)
            || self.fun_names.contains_key(name)
            || self.macro_names.contains_key(name)
            || self.action_names.contains_key(name)
        {
            let id = Ident {
                text: name.to_string(),
                span,
            };
            return self.call(&id, &[], span);
        }
        let cands = self.all_value_names();
        self.unknown_name(name, span, "名前", cands);
        TExpr::error(span)
    }

    fn prime(&mut self, inner: &Expr, span: Span) -> TExpr {
        let t = self.expr(inner);
        match &t.kind {
            TExprKind::Field(f) if !self.m.field(*f).is_var => {
                self.non_var_prime(&self.m.field(*f).name.clone(), span)
            }
            TExprKind::Sig(s) if !self.m.sig(*s).is_var => {
                self.non_var_prime(&self.m.sig(*s).name.clone(), span)
            }
            _ => {}
        }
        match t.sort.clone() {
            Sort::Error => TExpr::error(span),
            Sort::Bool => {
                // 述語の呼び出しや比べる式（真偽値）に `'` は付けられない。次の状態で成り立つことは `after P`（Round 66）
                self.error(
                    codes::SORT_MISMATCH,
                    t.span,
                    "`'`（次の状態）は `var` のフィールド・sig につく印で、述語や条件（真偽値）には付けられません。次の状態で成り立つことは `after P` と書きます（操作の本体では、条件の中の `var` のフィールドに `f'` を付けます）".to_string(),
                    "`'` marks the next state of a `var` field or sig; it cannot be put on a predicate or condition (a boolean). Write `after P` for \"holds in the next state\"".to_string(),
                );
                TExpr::error(span)
            }
            s => self.node(TExprKind::Prime(Self::b(t)), s, span),
        }
    }

    fn non_var_prime(&mut self, name: &str, span: Span) {
        self.error(
            codes::PRIME_NON_VAR,
            span,
            format!("「{name}」は `var` ではないので `'` は付けられません（値が変わらないため）"),
            format!("`{name}` is not `var`, so `'` cannot be applied"),
        );
    }

    // ---- x.f ----

    fn field_expr(&mut self, whole: &Expr, base: &Expr, field: &Ident, primed: bool) -> TExpr {
        let span = whole.span;
        let b = self.expr(base);
        let Some(bt) = self.want_rel(&b) else {
            return TExpr::error(span);
        };
        let cands = self
            .field_names
            .get(&field.text)
            .cloned()
            .unwrap_or_default();
        if cands.is_empty() {
            self.not_a_field(whole, base, field);
            return TExpr::error(span);
        }
        let unary = bt.arity == 1;
        let pick: Option<FieldId> = if unary {
            let ok: Vec<FieldId> = cands
                .iter()
                .copied()
                .filter(|f| {
                    self.m
                        .roots_of(self.m.field(*f).owner)
                        .into_iter()
                        .any(|root| bt.columns[0].may_contain(Base::Sig(root)))
                })
                .collect();
            match ok.len() {
                1 => Some(ok[0]),
                0 => {
                    let owners: Vec<String> = cands
                        .iter()
                        .map(|f| self.m.sig(self.m.field(*f).owner).name.clone())
                        .collect();
                    self.error(
                        codes::NOT_A_FIELD,
                        field.span,
                        format!(
                            "「{}」の型には {} というフィールドがありません（{} にあります）",
                            self.text(base.span),
                            field.text,
                            owners.join("、")
                        ),
                        format!(
                            "the type of `{}` has no field `{}`",
                            self.text(base.span),
                            field.text
                        ),
                    );
                    return TExpr::error(span);
                }
                _ => {
                    self.error(
                        codes::AMBIGUOUS_FIELD,
                        field.span,
                        format!(
                            "フィールド「{}」は複数のsigにあり、型から決められません",
                            field.text
                        ),
                        format!("field `{}` is ambiguous for this type", field.text),
                    );
                    return TExpr::error(span);
                }
            }
        } else if cands.len() == 1 {
            Some(cands[0])
        } else {
            None
        };
        if !unary {
            self.dot_not_unary(whole, base, field, primed, bt.arity);
        }
        let Some(fid) = pick else {
            return TExpr::error(span);
        };
        let fd = self.m.field(fid);
        if primed && !fd.is_var {
            let n = fd.name.clone();
            self.non_var_prime(&n, span);
        }
        let ft = self.m.field_type(fid);
        if !unary {
            // E0302 は報告済み。連鎖するエラーを出さないよう、式全体を診断済みにする
            return TExpr::error(span);
        }
        let res = RelType::new(ft.columns[1..].to_vec());
        self.node(
            TExprKind::FieldRef {
                base: Self::b(b),
                field: fid,
                primed,
            },
            Sort::Rel(res),
            span,
        )
    }

    fn not_a_field(&mut self, whole: &Expr, base: &Expr, field: &Ident) {
        let name = &field.text;
        // 引数なしの `fun` を `x.f` で引こうとした。結合は `x >> f`（Round 31）
        if let Some(fid) = self.fun_names.get(name).copied()
            && self.m.fun(fid).params.is_empty()
        {
            let span = whole.span;
            let btxt = self.text(base.span);
            let mut rep = format!("{btxt} >> {name}");
            if whole.paren || self.needs_parens(span) {
                rep = format!("({rep})");
            }
            let d = Diagnostic::error(
                codes::NOT_A_FIELD,
                span,
                format!(
                    "「{name}」はフィールドではなく、引数のない関数です。`x.f` はフィールドだけに使えます。関係の結合は `{btxt} >> {name}` と書きます"
                ),
                format!(
                    "`{name}` is a function without parameters, not a field; use `{btxt} >> {name}` for a relational join"
                ),
            )
            .with_fix(span, &rep, &format!("`{btxt} >> {name}` と書く"));
            self.diags.push(d);
            return;
        }
        if self.pred_names.contains_key(name)
            || self.fun_names.contains_key(name)
            || self.macro_names.contains_key(name)
        {
            self.error(
                codes::NOT_A_FIELD,
                field.span,
                format!(
                    "「{name}」はフィールドではありません。呼び出しは `{name}[x, ...]` と書きます"
                ),
                format!("`{name}` is not a field; call it as `{name}[x, ...]`"),
            );
            return;
        }
        let cands: Vec<String> = self.field_names.keys().cloned().collect();
        let sug = Self::suggest(name, cands.iter().map(String::as_str));
        let mut d = Diagnostic::error(
            codes::NOT_A_FIELD,
            field.span,
            format!("「{name}」というフィールドはありません"),
            format!("no field named `{name}`"),
        );
        if let Some(s) = sug {
            d.message = format!("「{name}」というフィールドはありません。もしかして `{s}`？");
            d.message_en = format!("no field named `{name}`. did you mean `{s}`?");
            d = d.with_fix(field.span, &s, &format!("`{s}` に直す"));
        }
        self.diags.push(d);
    }

    /// `x.f` の左辺が 1 項でない。`x >> f` に直す修正案を付ける。
    fn dot_not_unary(
        &mut self,
        whole: &Expr,
        base: &Expr,
        field: &Ident,
        primed: bool,
        arity: usize,
    ) {
        let span = whole.span;
        let btxt = self.text(base.span);
        let mut rep = format!("{btxt} >> {}{}", field.text, if primed { "'" } else { "" });
        if whole.paren || self.needs_parens(span) {
            rep = format!("({rep})");
        }
        let d = Diagnostic::error(
            codes::DOT_LHS_NOT_UNARY,
            span,
            format!(
                "`.` の左辺は 1 項の集合に限ります（{} 項です）。関係の結合は `{btxt} >> {}` と書きます",
                arity, field.text
            ),
            format!(
                "the left side of `.` must be unary (found arity {arity}); use `{btxt} >> {}` for a relational join",
                field.text
            ),
        )
        .with_fix(span, &rep, &format!("`{btxt} >> {}` と書く", field.text));
        self.diags.push(d);
    }

    /// 修正の置き換えに括弧が要るか（前が前置演算子 `~ ^ *`、後ろが `.` のとき）。
    fn needs_parens(&self, span: Span) -> bool {
        let before = self.src.get(..span.start).unwrap_or("");
        let prev = before.trim_end_matches([' ', '\t']).chars().next_back();
        let after = self.src.get(span.end..).unwrap_or("");
        let next = after.trim_start_matches([' ', '\t']).chars().next();
        matches!(prev, Some('~' | '^' | '*')) || next == Some('.')
    }

    /// 過去の演算子の入れ子が深すぎれば E0421（呼んだ述語の中は数えない。翻訳のときに改めて調べる）。
    fn check_past_depth(&mut self, n: &TExpr) {
        fn depth(e: &TExpr) -> usize {
            let d = e.children().into_iter().map(depth).max().unwrap_or(0);
            match e.kind {
                TExprKind::Before(_)
                | TExprKind::Once(_)
                | TExprKind::Historically(_)
                | TExprKind::Since(..)
                | TExprKind::Triggered(..) => d + 1,
                _ => d,
            }
        }
        let is_past = matches!(
            n.kind,
            TExprKind::Before(_)
                | TExprKind::Once(_)
                | TExprKind::Historically(_)
                | TExprKind::Since(..)
                | TExprKind::Triggered(..)
        );
        if is_past && depth(n) == MAX_PAST_DEPTH + 1 {
            self.error(
                codes::PAST_TOO_DEEP,
                n.span,
                format!(
                    "過去の演算子の入れ子が深すぎます（{MAX_PAST_DEPTH} 段まで）。ラッソを（深さ + 1）倍に展開して調べるためです"
                ),
                format!(
                    "past operators are nested too deeply (at most {MAX_PAST_DEPTH}); the lasso is unrolled (depth + 1) times"
                ),
            );
        }
    }

    // ---- 単項・二項 ----

    fn unary(&mut self, op: UnOp, inner: &Expr, span: Span) -> TExpr {
        let t = self.expr(inner);
        match op {
            UnOp::Not => {
                if self.want_bool(&t) {
                    self.node(TExprKind::Not(Self::b(t)), Sort::Bool, span)
                } else {
                    self.bad_bool(span)
                }
            }
            UnOp::Always
            | UnOp::Eventually
            | UnOp::After
            | UnOp::Before
            | UnOp::Once
            | UnOp::Historically => {
                if self.want_bool(&t) {
                    let k = match op {
                        UnOp::Always => TExprKind::Always(Self::b(t)),
                        UnOp::Eventually => TExprKind::Eventually(Self::b(t)),
                        UnOp::Before => TExprKind::Before(Self::b(t)),
                        UnOp::Once => TExprKind::Once(Self::b(t)),
                        UnOp::Historically => TExprKind::Historically(Self::b(t)),
                        _ => TExprKind::After(Self::b(t)),
                    };
                    let n = self.node(k, Sort::Bool, span);
                    self.check_past_depth(&n);
                    n
                } else {
                    self.bad_bool(span)
                }
            }
            UnOp::Card => {
                if self.want_rel(&t).is_some() {
                    self.node(TExprKind::Card(Self::b(t)), Sort::Int, span)
                } else {
                    self.node(TExprKind::Error, Sort::Int, span)
                }
            }
            UnOp::Transpose | UnOp::Closure | UnOp::ReflClosure => {
                let Some(r) = self.want_rel(&t) else {
                    return TExpr::error(span);
                };
                if r.arity != 2 {
                    self.error(
                        codes::ARITY_MISMATCH,
                        span,
                        format!(
                            "`{}` は 2 項の関係に使います（{} 項です）",
                            op.as_str(),
                            r.arity
                        ),
                        format!(
                            "`{}` needs a binary relation (found arity {})",
                            op.as_str(),
                            r.arity
                        ),
                    );
                    return TExpr::error(span);
                }
                let (c0, c1) = (r.columns[0].clone(), r.columns[1].clone());
                match op {
                    UnOp::Transpose => self.node(
                        TExprKind::Transpose(Self::b(t)),
                        Sort::Rel(RelType::new(vec![c1, c0])),
                        span,
                    ),
                    UnOp::Closure => self.node(TExprKind::Closure(Self::b(t)), Sort::Rel(r), span),
                    _ => {
                        let u = c0.union(&c1);
                        self.node(
                            TExprKind::ReflClosure(Self::b(t)),
                            Sort::Rel(RelType::new(vec![u.clone(), u])),
                            span,
                        )
                    }
                }
            }
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, span: Span) -> TExpr {
        let (l, r) = (self.expr(lhs), self.expr(rhs));
        match op {
            BinOp::And
            | BinOp::Or
            | BinOp::Implies
            | BinOp::Iff
            | BinOp::Until
            | BinOp::Releases
            | BinOp::Since
            | BinOp::Triggered
            | BinOp::Seq => {
                let ok = self.want_bool(&l) & self.want_bool(&r);
                if !ok {
                    return self.bad_bool(span);
                }
                let kind = match op {
                    BinOp::And => TExprKind::And(flatten(l, true, r)),
                    BinOp::Or => TExprKind::Or(flatten(l, false, r)),
                    BinOp::Implies => TExprKind::Implies(Self::b(l), Self::b(r)),
                    BinOp::Iff => TExprKind::Iff(Self::b(l), Self::b(r)),
                    BinOp::Releases => TExprKind::Releases(Self::b(l), Self::b(r)),
                    BinOp::Since => TExprKind::Since(Self::b(l), Self::b(r)),
                    BinOp::Triggered => TExprKind::Triggered(Self::b(l), Self::b(r)),
                    // `a ; b` は `a and after b`
                    BinOp::Seq => {
                        let after = self.node(TExprKind::After(Self::b(r)), Sort::Bool, span);
                        TExprKind::And(flatten(l, true, after))
                    }
                    _ => TExprKind::Until(Self::b(l), Self::b(r)),
                };
                let n = self.node(kind, Sort::Bool, span);
                self.check_past_depth(&n);
                n
            }
            BinOp::In | BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                self.compare(op, l, r, span)
            }
            // 否定の比較は、比較の否定にする（`a !in b` は `not (a in b)`）
            BinOp::NotIn | BinOp::NotLt | BinOp::NotGt | BinOp::NotLe | BinOp::NotGe => {
                let base = match op {
                    BinOp::NotIn => BinOp::In,
                    BinOp::NotLt => BinOp::Lt,
                    BinOp::NotGt => BinOp::Gt,
                    BinOp::NotLe => BinOp::Le,
                    _ => BinOp::Ge,
                };
                let t = self.compare(base, l, r, span);
                if t.is_error() {
                    t
                } else {
                    self.node(TExprKind::Not(Self::b(t)), Sort::Bool, span)
                }
            }
            BinOp::Union | BinOp::Inter | BinOp::Diff | BinOp::Override => {
                if l.sort == Sort::Int && r.sort == Sort::Int {
                    let (name, f) = match op {
                        BinOp::Union => ("+", "plus"),
                        BinOp::Diff => ("-", "minus"),
                        _ => (op.as_str(), "plus"),
                    };
                    // `x in 1 + 2`（「1 か 2」）の書き方を取り違えた人が多い（Round 99）。和の足し算の案内に、「どれかの値」の書き方も添える
                    let (either_ja, either_en) = if matches!(op, BinOp::Union) {
                        (
                            "。「1 か 2」を言いたいときは `x = 1 or x = 2`（`x in 1 + 2` とは書けません）",
                            "; to say \"1 or 2\", write `x = 1 or x = 2` (`x in 1 + 2` is not allowed)",
                        )
                    } else {
                        ("", "")
                    };
                    self.error(
                        codes::SORT_MISMATCH,
                        span,
                        format!("整数に `{name}` は使えません（集合の演算です）。整数の計算は `{f}[a, b]` と書きます{either_ja}"),
                        format!("`{name}` is a set operation; use `{f}[a, b]` for integers{either_en}"),
                    );
                    return TExpr::error(span);
                }
                let (lt, rt) = (self.want_rel(&l), self.want_rel(&r));
                let (Some(lt), Some(rt)) = (lt, rt) else {
                    return TExpr::error(span);
                };
                if lt.arity != rt.arity {
                    self.arity_pair(op.as_str(), span, lt.arity, rt.arity);
                    return TExpr::error(span);
                }
                if op == BinOp::Inter && Self::types_disjoint(&lt, &rt) {
                    self.warn_disjoint(op, span, "いつも空");
                }
                let cols: Vec<ColType> = lt
                    .columns
                    .iter()
                    .zip(&rt.columns)
                    .map(|(a, b)| match op {
                        BinOp::Inter => a.intersect_or_self(b),
                        BinOp::Diff => a.clone(),
                        _ => a.union(b),
                    })
                    .collect();
                let (a, b) = (Self::b(l), Self::b(r));
                let kind = match op {
                    BinOp::Union => TExprKind::Union(a, b),
                    BinOp::Inter => TExprKind::Inter(a, b),
                    BinOp::Diff => TExprKind::Diff(a, b),
                    _ => TExprKind::Override(a, b),
                };
                self.node(kind, Sort::Rel(RelType::new(cols)), span)
            }
            BinOp::Join => {
                let (lt, rt) = (self.want_rel(&l), self.want_rel(&r));
                let (Some(lt), Some(rt)) = (lt, rt) else {
                    return TExpr::error(span);
                };
                if lt.arity + rt.arity < 3 {
                    self.error(
                        codes::ARITY_MISMATCH,
                        span,
                        "`>>` の結果が 0 項になります（両辺とも 1 項）".into(),
                        "the result of `>>` would have arity 0 (both sides are unary)".into(),
                    );
                    return TExpr::error(span);
                }
                let cols = [
                    lt.columns[..lt.arity - 1].to_vec(),
                    rt.columns[1..].to_vec(),
                ]
                .concat();
                self.node(
                    TExprKind::Join(Self::b(l), Self::b(r)),
                    Sort::Rel(RelType::new(cols)),
                    span,
                )
            }
            BinOp::DomRestr | BinOp::RanRestr => {
                let (lt, rt) = (self.want_rel(&l), self.want_rel(&r));
                let (Some(lt), Some(rt)) = (lt, rt) else {
                    return TExpr::error(span);
                };
                let (set, other) = if op == BinOp::DomRestr {
                    (&lt, &rt)
                } else {
                    (&rt, &lt)
                };
                if set.arity != 1 {
                    self.error(
                        codes::ARITY_MISMATCH,
                        span,
                        format!(
                            "`{}` の集合の側は 1 項です（{} 項です）",
                            op.as_str(),
                            set.arity
                        ),
                        format!(
                            "the set side of `{}` must be unary (found arity {})",
                            op.as_str(),
                            set.arity
                        ),
                    );
                    return TExpr::error(span);
                }
                let res = other.clone();
                let (a, b) = (Self::b(l), Self::b(r));
                let kind = if op == BinOp::DomRestr {
                    TExprKind::DomRestr(a, b)
                } else {
                    TExprKind::RanRestr(a, b)
                };
                self.node(kind, Sort::Rel(res), span)
            }
        }
    }

    fn arity_pair(&mut self, op: &str, span: Span, a: usize, b: usize) {
        self.error(
            codes::ARITY_MISMATCH,
            span,
            format!("`{op}` の両辺の項数が違います（{a} 項と {b} 項）"),
            format!("the two sides of `{op}` have different arities ({a} and {b})"),
        );
    }

    /// 両辺の型が、どれかの列で交わらないか（どちらの列も具体的な原子の型で、共通がない）。`none` のような空の型は数えない。
    fn types_disjoint(a: &RelType, b: &RelType) -> bool {
        a.columns.iter().zip(&b.columns).any(|(x, y)| match (x, y) {
            (ColType::Atoms(p), ColType::Atoms(q)) => {
                !p.is_empty() && !q.is_empty() && p.is_disjoint(q)
            }
            _ => false,
        })
    }

    /// 型が交わらない `&`・`in`・`=` などの警告（E0320）。
    fn warn_disjoint(&mut self, op: BinOp, span: Span, what_ja: &str) {
        let o = op.as_str();
        let what_en = if what_ja == "いつも空" {
            "always empty"
        } else if what_ja.contains("真") {
            "always true (unless both sides are empty)"
        } else {
            "always false (unless the left side is empty)"
        };
        self.diags.push(Diagnostic::warning(
            codes::DISJOINT_TYPES,
            span,
            format!("`{o}` の両辺の型が交わらないので、この式は{what_ja}です。型の違うものを混ぜていませんか（enum の値・別の sig など）"),
            format!("the operand types of `{o}` do not overlap, so this expression is {what_en}; are different kinds of things mixed (enum values, other sigs)?"),
        ));
    }

    fn compare(&mut self, op: BinOp, l: TExpr, r: TExpr, span: Span) -> TExpr {
        let cop = match op {
            BinOp::In => CmpOp::In,
            BinOp::Eq => CmpOp::Eq,
            BinOp::Neq => CmpOp::Neq,
            BinOp::Lt => CmpOp::Lt,
            BinOp::Gt => CmpOp::Gt,
            BinOp::Le => CmpOp::Le,
            _ => CmpOp::Ge,
        };
        if l.is_error() || r.is_error() {
            return self.bad_bool(span);
        }
        let ordering = matches!(cop, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge);
        let ok = if ordering {
            self.want_int(&l) & self.want_int(&r)
        } else {
            match (&l.sort, &r.sort) {
                (Sort::Bool, _) | (_, Sort::Bool) => {
                    let (b, other) = if l.sort == Sort::Bool {
                        (&l, &r)
                    } else {
                        (&r, &l)
                    };
                    let _ = other;
                    self.error(
                        codes::SORT_MISMATCH,
                        b.span,
                        format!("`{}` の両辺は集合か整数です（真偽値があります）。真偽値どうしは `iff` で比べます", op.as_str()),
                        format!("operands of `{}` must be sets or integers, found a boolean (use `iff`)", op.as_str()),
                    );
                    false
                }
                (a, b) if int_like(a) && int_like(b) => true,
                (Sort::Int, Sort::Rel(_)) | (Sort::Rel(_), Sort::Int) => {
                    self.error(
                        codes::SORT_MISMATCH,
                        span,
                        "整数と（整数でない）集合は比べられません".into(),
                        "cannot compare an integer with a non-integer set".into(),
                    );
                    false
                }
                (Sort::Rel(a), Sort::Rel(b)) => {
                    if a.arity != b.arity {
                        self.arity_pair(op.as_str(), span, a.arity, b.arity);
                        false
                    } else {
                        if Self::types_disjoint(a, b) {
                            let what = match cop {
                                CmpOp::Neq => "（どちらも空でなければ）いつも真",
                                _ => "（左が空でなければ）いつも偽",
                            };
                            self.warn_disjoint(op, span, what);
                        }
                        true
                    }
                }
                _ => false,
            }
        };
        if !ok {
            return self.bad_bool(span);
        }
        self.node(
            TExprKind::Compare {
                op: cop,
                lhs: Self::b(l),
                rhs: Self::b(r),
            },
            Sort::Bool,
            span,
        )
    }

    fn if_else(&mut self, c: &Expr, t: &Expr, e: &Expr, span: Span) -> TExpr {
        let (c, t, e) = (self.expr(c), self.expr(t), self.expr(e));
        let cond_ok = self.want_bool(&c);
        let sort = match (&t.sort, &e.sort) {
            (Sort::Error, _) | (_, Sort::Error) => None,
            (Sort::Bool, Sort::Bool) => Some(Sort::Bool),
            (a, b) if int_like(a) && int_like(b) && (*a == Sort::Int || *b == Sort::Int) => {
                Some(Sort::Int)
            }
            (Sort::Rel(a), Sort::Rel(b)) => {
                if a.arity != b.arity {
                    self.arity_pair("else", span, a.arity, b.arity);
                    None
                } else {
                    let cols = a
                        .columns
                        .iter()
                        .zip(&b.columns)
                        .map(|(x, y)| x.union(y))
                        .collect();
                    Some(Sort::Rel(RelType::new(cols)))
                }
            }
            (a, b) => {
                let (a, b) = (a.clone(), b.clone());
                self.error(
                    codes::SORT_MISMATCH,
                    span,
                    format!(
                        "条件式の then 側は{}、else 側は{}で、種類が違います",
                        sort_ja(&a),
                        sort_ja(&b)
                    ),
                    format!(
                        "branches of the conditional differ in kind ({} vs {})",
                        sort_en(&a),
                        sort_en(&b)
                    ),
                );
                None
            }
        };
        match sort {
            Some(s) if cond_ok => self.node(
                TExprKind::IfElse {
                    cond: Self::b(c),
                    then: Self::b(t),
                    else_: Self::b(e),
                },
                s,
                span,
            ),
            Some(s) => TExpr::new(TExprKind::Error, s, span),
            None => TExpr::error(span),
        }
    }

    // ---- 呼び出し ----

    fn call(&mut self, name: &Ident, args: &[Expr], span: Span) -> TExpr {
        let targs: Vec<TExpr> = args.iter().map(|a| self.expr(a)).collect();
        if let Some((_, op)) = INT_OPS.iter().find(|(n, _)| *n == name.text) {
            if targs.len() != 2 {
                self.arg_count(&name.text, 2, targs.len(), span);
                return TExpr::new(TExprKind::Error, Sort::Int, span);
            }
            let mut ok = true;
            for a in &targs {
                ok &= self.want_int(a);
            }
            let kind = if ok {
                TExprKind::IntOp {
                    op: *op,
                    args: targs,
                }
            } else {
                TExprKind::Error
            };
            return self.node(kind, Sort::Int, span);
        }
        // 引数の数が合わない述語・関数・マクロと、引数の数が合う列の演算が同じ名前なら、列の演算を選ぶ
        // （`open util/ordering` の `first` と列の `first[s]` など）
        let seq_fallback = super::seq::is_seq_op_with_arity(&name.text, targs.len());
        if let Some(&p) = self.pred_names.get(&name.text) {
            let params = self.m.pred(p).params.clone();
            if params.len() != targs.len()
                && seq_fallback
                && let Some(t) = self.seq_call(name, &targs, span)
            {
                return t;
            }
            let ok = self.check_args(&name.text, &params, &targs, span);
            let kind = if ok {
                TExprKind::CallPred {
                    pred: p,
                    args: targs,
                }
            } else {
                TExprKind::Error
            };
            return self.node(kind, Sort::Bool, span);
        }
        if let Some(&f) = self.fun_names.get(&name.text) {
            let params = self.m.fun(f).params.clone();
            if params.len() != targs.len()
                && seq_fallback
                && let Some(t) = self.seq_call(name, &targs, span)
            {
                return t;
            }
            let ret = self.m.fun(f).ret.clone();
            let ok = self.check_args(&name.text, &params, &targs, span);
            if !ok {
                return self.node(TExprKind::Error, Sort::Rel(ret), span);
            }
            return self.node(
                TExprKind::CallFun {
                    fun: f,
                    args: targs,
                },
                Sort::Rel(ret),
                span,
            );
        }
        if let Some(&md) = self.macro_names.get(&name.text) {
            if md.params.len() != targs.len()
                && seq_fallback
                && let Some(t) = self.seq_call(name, &targs, span)
            {
                return t;
            }
            if md.params.len() != targs.len() {
                self.arg_count(&name.text, md.params.len(), targs.len(), span);
                return TExpr::error(span);
            }
            if self.macro_stack.contains(&name.text) {
                // 再帰は E0308 で報告済み
                return TExpr::error(span);
            }
            let frame: Vec<(String, Bind)> = md
                .params
                .iter()
                .zip(targs)
                .map(|(p, t)| (p.text.clone(), Bind::Subst(Box::new(t))))
                .collect();
            let saved = std::mem::take(&mut self.scopes);
            self.scopes.push(frame);
            self.macro_stack.push(name.text.clone());
            let r = self.expr(&md.body);
            self.macro_stack.pop();
            self.scopes = saved;
            return r;
        }
        if let Some(&a) = self.action_names.get(&name.text) {
            // 操作の発生（Round 26。grammar 21 章）: `ship[o]` は「いまの位置からの遷移が `ship` の本体とフレームを満たす」
            let params = self.action_sigs[a.index()].0.clone();
            let ok = self.check_args(&name.text, &params, &targs, span);
            let kind = if ok {
                TExprKind::Occurs {
                    action: a,
                    args: targs,
                }
            } else {
                TExprKind::Error
            };
            return self.node(kind, Sort::Bool, span);
        }
        if let Some(t) = self.seq_call(name, &targs, span) {
            return t;
        }
        if self.lookup_local(&name.text).is_some()
            || self.sig_names.contains_key(&name.text)
            || self.field_names.contains_key(&name.text)
        {
            self.error(
                codes::NOT_CALLABLE,
                name.span,
                format!(
                    "「{}」は述語・関数・マクロではないので、`{}[...]` とは呼べません",
                    name.text, name.text
                ),
                format!("`{}` is not a predicate, function or macro", name.text),
            );
            return TExpr::error(span);
        }
        let cands = self.callable_names();
        self.unknown_name(&name.text, name.span, "述語・関数・操作", cands);
        TExpr::error(span)
    }

    fn arg_count(&mut self, name: &str, want: usize, got: usize, span: Span) {
        // 引数のある操作を、引数なしで式の中に書いた（操作の発生。21 章）。引数を付けるか、存在量化で包む（Round 66）
        let (hint_ja, hint_en) = if got == 0 && want > 0 && self.action_names.contains_key(name) {
            (
                format!(
                    "（操作の発生は `{name}[引数]` と書きます。どの引数でもよいときは `some x: 型 | {name}[x]` と包みます。21 章）"
                ),
                format!(
                    " (an action occurrence takes its arguments: `{name}[arg]`; for any argument, wrap it: `some x: T | {name}[x]`)"
                ),
            )
        } else {
            (String::new(), String::new())
        };
        self.error(
            codes::ARG_COUNT,
            span,
            format!("「{name}」の引数は {want} 個ですが、{got} 個渡しています{hint_ja}"),
            format!("`{name}` takes {want} argument(s), but {got} given{hint_en}"),
        );
    }

    /// 引数の個数・種類・項数を宣言と突き合わせる。
    fn check_args(&mut self, name: &str, params: &[VarId], args: &[TExpr], span: Span) -> bool {
        if params.len() != args.len() {
            self.arg_count(name, params.len(), args.len(), span);
            return false;
        }
        let mut ok = true;
        for (i, (p, a)) in params.iter().zip(args).enumerate() {
            let psort = self.m.var(*p).sort.clone();
            let Sort::Rel(pt) = psort else { continue };
            match &a.sort {
                Sort::Error => ok = false,
                Sort::Rel(at) => {
                    if at.arity != pt.arity {
                        self.error(
                            codes::ARITY_MISMATCH,
                            a.span,
                            format!(
                                "「{name}」の {} 番目の引数は {} 項ですが、{} 項が渡されています",
                                i + 1,
                                pt.arity,
                                at.arity
                            ),
                            format!(
                                "argument {} of `{name}` has arity {}, but arity {} was given",
                                i + 1,
                                pt.arity,
                                at.arity
                            ),
                        );
                        ok = false;
                    }
                }
                Sort::Int if pt.is_int_set() => {}
                s => {
                    let s = s.clone();
                    self.error(
                        codes::SORT_MISMATCH,
                        a.span,
                        format!(
                            "「{name}」の {} 番目の引数に{}が渡されています（{} 項の関係が必要）",
                            i + 1,
                            sort_ja(&s),
                            pt.arity
                        ),
                        format!(
                            "argument {} of `{name}` is {}, expected a relation of arity {}",
                            i + 1,
                            sort_en(&s),
                            pt.arity
                        ),
                    );
                    ok = false;
                }
            }
        }
        ok
    }
}

/// `a and b` を平らにする（`And` の入れ子を 1 つにまとめる）。
/// 過去の演算子の入れ子の上限。
pub const MAX_PAST_DEPTH: usize = 3;

fn flatten(l: TExpr, and: bool, r: TExpr) -> Vec<TExpr> {
    let mut v = Vec::new();
    for t in [l, r] {
        match t.kind {
            TExprKind::And(xs) if and => v.extend(xs),
            TExprKind::Or(xs) if !and => v.extend(xs),
            k => v.push(TExpr { kind: k, ..t }),
        }
    }
    v
}
