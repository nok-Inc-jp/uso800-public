//! 仕様の文字列を、意味を変えずに書き換える道具（メタモルフィックテスト用）。
//!
//! 構文木（`uso800_syntax::ast`）の位置（`span`）を使い、元の文字列の一部だけを差し替える。
//! 整形器は使わないので、コメントや空白は（差し替えない所では）そのまま残る。
//!
//! 段階は独立していて、`Rewriter` の各メソッドは「文字列 → 文字列」。書き換えた結果が構文解析できないとき
//! （`None`）は、書き換えが成り立たなかったものとして数える。

use std::collections::{BTreeMap, BTreeSet};
use uso800_syntax::ast::*;
use uso800_syntax::lexer::lex;
use uso800_syntax::span::Span;
use uso800_syntax::token::Tok;

/// 小さな乱数（xorshift64*）。種で決まる。
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x1234_5678_9ABC_DEF1 | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 11) % n.max(1) as u64) as usize
    }
    /// `pct`% の確率で真。
    pub fn chance(&mut self, pct: usize) -> bool {
        self.below(100) < pct
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

/// 差し替えの一覧を、重ならない順に適用する。
fn apply(src: &str, mut edits: Vec<(Span, String)>) -> String {
    edits.sort_by_key(|(s, _)| (s.start, s.end));
    let mut out = String::new();
    let mut pos = 0;
    for (s, t) in edits {
        assert!(s.start >= pos, "差し替えが重なっている: {s:?} < {pos}");
        out.push_str(&src[pos..s.start]);
        out.push_str(&t);
        pos = s.end;
    }
    out.push_str(&src[pos..]);
    out
}

/// `span` の範囲を切り出し、中の差し替えを適用する。
fn splice(src: &str, span: Span, edits: &[(Span, String)]) -> String {
    let mut out = String::new();
    let mut pos = span.start;
    let mut es: Vec<&(Span, String)> = edits.iter().collect();
    es.sort_by_key(|(s, _)| (s.start, s.end));
    for (s, t) in es {
        out.push_str(&src[pos..s.start]);
        out.push_str(t);
        pos = s.end;
    }
    out.push_str(&src[pos..span.end]);
    out
}

/// 式の文字列が、名前として `Int`・`univ`・`iden` を含むか（`#` による言い換えを避けるため）。
fn mentions_universe(text: &str) -> bool {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|w| matches!(w, "Int" | "univ" | "iden"))
}

fn parsed(src: &str) -> Option<uso800_syntax::Parsed> {
    let p = uso800_syntax::parse("m.uso", src);
    if p.has_errors() { None } else { Some(p) }
}

/// 式の直下の部分式（構文木の出てくる順）。
pub fn children(e: &Expr) -> Vec<&Expr> {
    match &e.kind {
        ExprKind::Name(_)
        | ExprKind::Int(_)
        | ExprKind::Str(_)
        | ExprKind::Atom(_)
        | ExprKind::Univ
        | ExprKind::None
        | ExprKind::Iden => vec![],
        ExprKind::Field { base, .. } => vec![base],
        ExprKind::Prime(x) => vec![x],
        ExprKind::Call { args, .. } => args.iter().collect(),
        ExprKind::Unary { expr, .. } | ExprKind::Mult { expr, .. } => vec![expr],
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Arrow { lhs, rhs, .. } => vec![lhs, rhs],
        ExprKind::IfElse { cond, then, else_ } => vec![cond, then, else_],
        ExprKind::Quant { decls, body, .. } | ExprKind::Comprehension { decls, body } => {
            let mut v: Vec<&Expr> = decls.iter().map(|d| &d.ty).collect();
            v.push(body);
            v
        }
        ExprKind::Let { bindings, body } => {
            let mut v: Vec<&Expr> = bindings.iter().map(|b| &b.value).collect();
            v.push(body);
            v
        }
        ExprKind::Block(es) => es.iter().collect(),
    }
}

/// 式を書く場所（ブロックの式など）。
fn roots_of_block(b: &Block) -> Vec<&Expr> {
    b.exprs.iter().collect()
}

fn roots_of_decl<'a>(d: &'a Decl, out: &mut Vec<&'a Expr>) {
    match &d.kind {
        DeclKind::Init(b) => out.extend(roots_of_block(b)),
        DeclKind::Invariant { body, .. } | DeclKind::Assert { body, .. } => {
            out.extend(roots_of_block(body))
        }
        DeclKind::Pred(p) => out.extend(roots_of_block(&p.body)),
        DeclKind::Fun(f) => out.extend(roots_of_block(&f.body)),
        DeclKind::Action(a) => out.extend(roots_of_block(&a.body)),
        DeclKind::Macro(m) => out.push(&m.body),
        DeclKind::Check(c) => {
            if let CheckTarget::Block(b) = &c.target {
                out.extend(roots_of_block(b));
            }
        }
        DeclKind::Run(r) => {
            if let Some(b) = &r.body {
                out.extend(roots_of_block(b));
            }
        }
        DeclKind::TestExpect(t) => {
            for c in &t.cases {
                out.extend(roots_of_block(&c.body));
            }
        }
        DeclKind::RelAssert(r) => {
            out.push(&r.p);
            out.push(&r.q);
        }
        DeclKind::TestSuite(s) => {
            for d in &s.items {
                roots_of_decl(d, out);
            }
        }
        _ => {}
    }
}

/// 書き換えの段階をまとめた道具。
pub struct Rewriter {
    pub rng: Rng,
    /// 式の言い換えを各部分式に適用する確率（%）。
    pub equiv_pct: usize,
}

struct EquivCtx<'a> {
    src: &'a str,
    rng: &'a mut Rng,
    pct: usize,
}

impl EquivCtx<'_> {
    fn p(x: &str) -> String {
        format!("({x})")
    }

    fn render(&mut self, e: &Expr) -> String {
        let chs = children(e);
        let texts: Vec<String> = chs.iter().map(|c| self.render(c)).collect();
        let edits: Vec<(Span, String)> = chs
            .iter()
            .map(|c| c.span)
            .zip(texts.iter().cloned())
            .collect();
        let base = splice(self.src, e.span, &edits);
        if self.rng.chance(self.pct)
            && let Some(t) = self.transform(e, &texts, &edits, &base)
        {
            return t;
        }
        base
    }

    /// 量化子の言い換え。`kw` に置く語、`wrap_not` なら本体を `not (…)` にする。
    fn quant_text(
        &mut self,
        e: &Expr,
        kw: &str,
        wrap_not: bool,
        edits: &[(Span, String)],
    ) -> Option<String> {
        let ExprKind::Quant { quant, body, decls } = &e.kind else {
            return None;
        };
        let skip = self.src[e.span.start..]
            .chars()
            .take_while(|c| matches!(c, '(' | ' ' | '\t' | '\n'))
            .map(char::len_utf8)
            .sum::<usize>();
        let kw_start = e.span.start + skip;
        let old = quant.as_str();
        if !self.src[kw_start..].starts_with(old) {
            return None;
        }
        let mut es: Vec<(Span, String)> = edits
            .iter()
            .filter(|(s, _)| *s != body.span)
            .cloned()
            .collect();
        es.push((Span::new(kw_start, kw_start + old.len()), kw.to_string()));
        let body_text = edits
            .iter()
            .find(|(s, _)| *s == body.span)
            .map(|(_, t)| t.clone())?;
        let last_decl_end = decls.last()?.span.end;
        let sep = &self.src[last_decl_end..body.span.start];
        let bar = if sep.contains('|') { "" } else { "| " };
        let b = if wrap_not {
            format!("not ({body_text})")
        } else {
            body_text
        };
        es.push((body.span, format!("{bar}{b}")));
        Some(splice(self.src, e.span, &es))
    }

    fn transform(
        &mut self,
        e: &Expr,
        ch: &[String],
        edits: &[(Span, String)],
        base: &str,
    ) -> Option<String> {
        let p = Self::p;
        let n = |this: &mut Self, k: usize| this.rng.below(k);
        let r = match &e.kind {
            ExprKind::Binary { op, .. } => {
                let (a, b) = (p(&ch[0]), p(&ch[1]));
                match op {
                    BinOp::And => match n(self, 4) {
                        0 => format!("{b} and {a}"),
                        1 => format!("not (not {a} or not {b})"),
                        2 => format!("not ({a} implies not {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Or => match n(self, 4) {
                        0 => format!("{b} or {a}"),
                        1 => format!("not (not {a} and not {b})"),
                        2 => format!("not {a} implies {b}"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Implies => match n(self, 4) {
                        0 => format!("not {a} or {b}"),
                        1 => format!("not ({a} and not {b})"),
                        2 => format!("not {b} implies not {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Iff => match n(self, 3) {
                        0 => format!("({a} implies {b}) and ({b} implies {a})"),
                        1 => format!("{b} iff {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Eq => match n(self, 3) {
                        0 => format!("{b} = {a}"),
                        1 => format!("not ({a} != {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Neq => match n(self, 3) {
                        0 => format!("not ({a} = {b})"),
                        1 => format!("{b} != {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::In => match n(self, 3) {
                        0 => format!("no ({a} - {b})"),
                        1 => format!("not some ({a} - {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Lt => match n(self, 3) {
                        0 => format!("{b} > {a}"),
                        1 => format!("not ({a} >= {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Gt => match n(self, 3) {
                        0 => format!("{b} < {a}"),
                        1 => format!("not ({a} <= {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Le => match n(self, 3) {
                        0 => format!("{b} >= {a}"),
                        1 => format!("not ({a} > {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Ge => match n(self, 3) {
                        0 => format!("{b} <= {a}"),
                        1 => format!("not ({a} < {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Union | BinOp::Inter => {
                        let o = op.as_str();
                        format!("{b} {o} {a}")
                    }
                    BinOp::Until => match n(self, 3) {
                        0 => format!("{b} or ({a} and after {})", p(base)),
                        1 => format!("not (not {a} releases not {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Releases => match n(self, 2) {
                        0 => format!("not (not {a} until not {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Since => match n(self, 2) {
                        0 => format!("not (not {a} triggered not {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    BinOp::Triggered => match n(self, 2) {
                        0 => format!("not (not {a} since not {b})"),
                        _ => format!("not not {}", p(base)),
                    },
                    _ => return None,
                }
            }
            ExprKind::Unary { op, expr } => {
                let a = p(&ch[0]);
                match op {
                    UnOp::Always => match n(self, 3) {
                        0 => format!("not eventually not {a}"),
                        1 => format!("always always {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    UnOp::Eventually => match n(self, 3) {
                        0 => format!("not always not {a}"),
                        1 => format!("eventually eventually {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    UnOp::After => match n(self, 2) {
                        0 => format!("not after not {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    UnOp::Once => match n(self, 2) {
                        0 => format!("not historically not {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    UnOp::Historically => match n(self, 2) {
                        0 => format!("not once not {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    UnOp::Before => format!("not not {}", p(base)),
                    UnOp::Transpose => format!("~(~(~{a}))"),
                    UnOp::Not => {
                        // 内側の形を見て、否定を押し込む。内側は新しく描き直す
                        let inner = expr;
                        match &inner.kind {
                            ExprKind::Unary {
                                op: UnOp::Not,
                                expr: x,
                            } => self.render(x),
                            ExprKind::Unary {
                                op: UnOp::Always,
                                expr: x,
                            } => {
                                format!("eventually not {}", p(&self.render(x)))
                            }
                            ExprKind::Unary {
                                op: UnOp::Eventually,
                                expr: x,
                            } => {
                                format!("always not {}", p(&self.render(x)))
                            }
                            ExprKind::Unary {
                                op: UnOp::Once,
                                expr: x,
                            } => {
                                format!("historically not {}", p(&self.render(x)))
                            }
                            ExprKind::Unary {
                                op: UnOp::Historically,
                                expr: x,
                            } => {
                                format!("once not {}", p(&self.render(x)))
                            }
                            ExprKind::Mult {
                                mult: Mult::Some,
                                expr: x,
                            } => {
                                format!("no {}", p(&self.render(x)))
                            }
                            ExprKind::Mult {
                                mult: Mult::No,
                                expr: x,
                            } => {
                                format!("some {}", p(&self.render(x)))
                            }
                            ExprKind::Binary {
                                op: BinOp::And,
                                lhs,
                                rhs,
                            } => {
                                let (x, y) = (self.render(lhs), self.render(rhs));
                                format!("not {} or not {}", p(&x), p(&y))
                            }
                            ExprKind::Binary {
                                op: BinOp::Or,
                                lhs,
                                rhs,
                            } => {
                                let (x, y) = (self.render(lhs), self.render(rhs));
                                format!("not {} and not {}", p(&x), p(&y))
                            }
                            ExprKind::Binary {
                                op: BinOp::Implies,
                                lhs,
                                rhs,
                            } => {
                                let (x, y) = (self.render(lhs), self.render(rhs));
                                format!("{} and not {}", p(&x), p(&y))
                            }
                            ExprKind::Binary {
                                op: BinOp::Eq,
                                lhs,
                                rhs,
                            } => {
                                let (x, y) = (self.render(lhs), self.render(rhs));
                                format!("{} != {}", p(&x), p(&y))
                            }
                            ExprKind::Binary {
                                op: BinOp::Neq,
                                lhs,
                                rhs,
                            } => {
                                let (x, y) = (self.render(lhs), self.render(rhs));
                                format!("{} = {}", p(&x), p(&y))
                            }
                            ExprKind::Binary {
                                op: BinOp::In,
                                lhs,
                                rhs,
                            } => {
                                let (x, y) = (self.render(lhs), self.render(rhs));
                                format!("some ({} - {})", p(&x), p(&y))
                            }
                            _ => return None,
                        }
                    }
                    _ => return None,
                }
            }
            ExprKind::Mult { mult, expr: _ } => {
                let a = p(&ch[0]);
                // `#X` は整数の範囲を超えると桁あふれ（既定は拒否で偽）になるので、大きさが整数の原子の数以上に
                // なりうる `Int`・`univ`・`iden` を含む式は、`#` による言い換え（0 番）をしない（1.6 の限界。Round 22）
                let k = n(self, 3);
                let k = if k == 0 && mentions_universe(&ch[0]) {
                    2
                } else {
                    k
                };
                match mult {
                    Mult::Some => match k {
                        0 => format!("#{a} > 0"),
                        1 => format!("not no {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    Mult::No => match k {
                        0 => format!("#{a} = 0"),
                        1 => format!("not some {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    Mult::Lone => match k {
                        0 => format!("#{a} <= 1"),
                        1 => format!("no {a} or one {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                    Mult::One => match k {
                        0 => format!("#{a} = 1"),
                        1 => format!("some {a} and lone {a}"),
                        _ => format!("not not {}", p(base)),
                    },
                }
            }
            ExprKind::Quant { quant, decls, .. } => match quant {
                Quant::All => match n(self, 4) {
                    0 => self.quant_text(e, "no", true, edits)?,
                    1 if decls.len() == 1
                        && decls[0].names.len() >= 2
                        && !decls[0].disj
                        && decls[0].mult.is_none()
                        && !decls[0].seq =>
                    {
                        self.nest(e, edits, "all")?
                    }
                    2 => format!("not {}", p(&self.quant_text(e, "some", true, edits)?)),
                    _ => format!("not not {}", p(base)),
                },
                Quant::Some => match n(self, 4) {
                    0 => format!("not {}", p(&self.quant_text(e, "all", true, edits)?)),
                    1 if decls.len() == 1
                        && decls[0].names.len() >= 2
                        && !decls[0].disj
                        && decls[0].mult.is_none()
                        && !decls[0].seq =>
                    {
                        self.nest(e, edits, "some")?
                    }
                    2 => format!("not {}", p(&self.quant_text(e, "no", false, edits)?)),
                    _ => format!("not not {}", p(base)),
                },
                Quant::No => match n(self, 3) {
                    0 => self.quant_text(e, "all", true, edits)?,
                    1 => format!("not {}", p(&self.quant_text(e, "some", false, edits)?)),
                    _ => format!("not not {}", p(base)),
                },
                _ => return None,
            },
            ExprKind::Block(es) if es.len() >= 2 => {
                let parts: Vec<String> = ch.iter().map(|c| p(c)).collect();
                return Some(format!("{{ {} }}", parts.join(" and ")));
            }
            _ => return None,
        };
        Some(p(&r))
    }

    /// `all a, b: T | P` を `all a: T | all b: T | P` に分ける。
    fn nest(&mut self, e: &Expr, edits: &[(Span, String)], kw: &str) -> Option<String> {
        let ExprKind::Quant { decls, body, .. } = &e.kind else {
            return None;
        };
        let d = &decls[0];
        let ty = edits.iter().find(|(s, _)| *s == d.ty.span)?.1.clone();
        let body_text = edits.iter().find(|(s, _)| *s == body.span)?.1.clone();
        let mut s = String::new();
        for (i, name) in d.names.iter().enumerate() {
            s.push_str(&format!("{kw} {}: {ty} | ", name.text));
            if i + 1 == d.names.len() {
                s.push_str(&format!("({body_text})"));
            }
        }
        Some(s)
    }
}

impl Rewriter {
    pub fn new(seed: u64) -> Rewriter {
        Rewriter {
            rng: Rng::new(seed),
            equiv_pct: 35,
        }
    }

    /// 同値な言い換え（二重否定・ド・モルガン・量化子の双対・`implies` の展開・`#X > 0` と `some X` など）。
    pub fn equiv(&mut self, src: &str) -> Option<String> {
        let p = parsed(src)?;
        let mut roots = Vec::new();
        for d in &p.file.decls {
            roots_of_decl(d, &mut roots);
        }
        let mut cx = EquivCtx {
            src,
            rng: &mut self.rng,
            pct: self.equiv_pct,
        };
        let edits: Vec<(Span, String)> = roots.iter().map(|r| (r.span, cx.render(r))).collect();
        Some(apply(src, edits))
    }

    /// 宣言の並べ替え（`module`・`open`・`option`・コマンド・テストは動かさない）、sig の中のフィールドの並べ替え、
    /// ブロックの中の式の並べ替え。
    pub fn reorder(
        &mut self,
        src: &str,
        decls: bool,
        fields: bool,
        blocks: bool,
    ) -> Option<String> {
        let p = parsed(src)?;
        let mut edits: Vec<(Span, String)> = Vec::new();
        let movable = |d: &Decl| {
            matches!(
                d.kind,
                DeclKind::Sig(_)
                    | DeclKind::Enum(_)
                    | DeclKind::Init(_)
                    | DeclKind::Invariant { .. }
                    | DeclKind::Pred(_)
                    | DeclKind::Fun(_)
                    | DeclKind::Macro(_)
                    | DeclKind::Action(_)
                    | DeclKind::Assert { .. }
            )
        };
        if decls {
            let slots: Vec<&Decl> = p.file.decls.iter().filter(|d| movable(d)).collect();
            let mut texts: Vec<String> = slots
                .iter()
                .map(|d| src[d.span.start..d.span.end].to_string())
                .collect();
            self.rng.shuffle(&mut texts);
            for (d, t) in slots.iter().zip(texts) {
                edits.push((d.span, t));
            }
        }
        if fields {
            for d in &p.file.decls {
                if decls && movable(d) {
                    // 宣言ごと差し替えるので、中は触らない（重なるため）
                    continue;
                }
                if let DeclKind::Sig(s) = &d.kind {
                    permute_spans(
                        src,
                        s.fields.iter().map(|f| f.span).collect(),
                        &mut self.rng,
                        &mut edits,
                    );
                }
            }
        }
        if blocks {
            let mut bs: Vec<&Block> = Vec::new();
            for d in &p.file.decls {
                if decls && movable(d) {
                    continue;
                }
                collect_blocks(d, &mut bs);
            }
            for b in bs {
                permute_spans(
                    src,
                    b.exprs.iter().map(|e| e.span).collect(),
                    &mut self.rng,
                    &mut edits,
                );
            }
        }
        // 宣言ごと並べ替えるときは、フィールド・ブロックの並べ替えは別の段階で（重なるのを避ける）
        Some(apply(src, edits))
    }

    /// 制約の分け方の変更。`{ A B }` ↔ `{ (A) and (B) }`、`invariant { A B }` → `invariant { A } invariant { B }`、
    /// 文の `A and B` を 2 つの文にする。
    pub fn regroup(&mut self, src: &str) -> Option<String> {
        let p = parsed(src)?;
        let mut edits: Vec<(Span, String)> = Vec::new();
        for d in &p.file.decls {
            match &d.kind {
                DeclKind::Invariant { name: None, body } | DeclKind::Init(body)
                    if body.exprs.len() >= 2 && self.rng.chance(70) =>
                {
                    let kw = if matches!(d.kind, DeclKind::Init(_)) {
                        "init"
                    } else {
                        "invariant"
                    };
                    let parts: Vec<String> = body
                        .exprs
                        .iter()
                        .map(|e| format!("{kw} {{ {} }}", &src[e.span.start..e.span.end]))
                        .collect();
                    edits.push((d.span, parts.join("\n")));
                }
                DeclKind::Invariant { name: None, body } | DeclKind::Init(body)
                    if body.exprs.len() == 1 && self.rng.chance(70) =>
                {
                    // 単独の `A and B` を 2 つの文にしてから分ける
                    let e = &body.exprs[0];
                    if let ExprKind::Binary {
                        op: BinOp::And,
                        lhs,
                        rhs,
                    } = &e.kind
                    {
                        let kw = if matches!(d.kind, DeclKind::Init(_)) {
                            "init"
                        } else {
                            "invariant"
                        };
                        edits.push((
                            d.span,
                            format!(
                                "{kw} {{ {} }}\n{kw} {{ {} }}",
                                &src[lhs.span.start..lhs.span.end],
                                &src[rhs.span.start..rhs.span.end]
                            ),
                        ));
                    }
                }
                _ => {
                    let mut bs: Vec<&Block> = Vec::new();
                    collect_blocks(d, &mut bs);
                    for b in bs {
                        self.regroup_block(src, b, &mut edits);
                    }
                }
            }
        }
        Some(apply(src, edits))
    }

    fn regroup_block(&mut self, src: &str, b: &Block, edits: &mut Vec<(Span, String)>) {
        if b.exprs.len() >= 2 && self.rng.chance(40) {
            // 全部をつなげて 1 つの式にする
            let parts: Vec<String> = b
                .exprs
                .iter()
                .map(|e| format!("({})", &src[e.span.start..e.span.end]))
                .collect();
            let first = b.exprs.first().unwrap().span;
            let last = b.exprs.last().unwrap().span;
            edits.push((first.to(last), parts.join(" and ")));
        } else if b.exprs.len() == 1
            && let ExprKind::Binary {
                op: BinOp::And,
                lhs,
                rhs,
            } = &b.exprs[0].kind
            && !b.exprs[0].paren
            && self.rng.chance(60)
        {
            edits.push((
                b.exprs[0].span,
                format!(
                    "{}\n{}",
                    &src[lhs.span.start..lhs.span.end],
                    &src[rhs.span.start..rhs.span.end]
                ),
            ));
        }
    }

    /// `enum E { A, B }` を `abstract sig E {}` と `one sig A extends E {}` … に書き直す。
    pub fn enums_to_sigs(&mut self, src: &str) -> Option<String> {
        let p = parsed(src)?;
        let mut edits = Vec::new();
        for d in &p.file.decls {
            if let DeclKind::Enum(e) = &d.kind {
                let mut t = format!("abstract sig {} {{}}", e.name.text);
                for v in &e.variants {
                    t.push_str(&format!(
                        "\none sig {} extends {} {{}}",
                        v.text, e.name.text
                    ));
                }
                edits.push((d.span, t));
            }
        }
        Some(apply(src, edits))
    }

    /// 述語の呼び出し `p[a, b]` を、本体の写し（引数は `let` で束ねる）に置き換える。
    /// 引数の個数が合うものだけ。本体の中の引数名は、衝突しない新しい名前に付け替える。
    pub fn inline_preds(&mut self, src: &str) -> Option<String> {
        let p = parsed(src)?;
        let lexed = lex(src);
        let mut preds: BTreeMap<String, &PredDecl> = BTreeMap::new();
        for d in &p.file.decls {
            if let DeclKind::Pred(pd) = &d.kind
                && !pd.params.is_empty()
                && pd
                    .params
                    .iter()
                    .all(|v| !v.disj && !v.seq && v.names.len() == 1 || !v.disj && !v.seq)
            {
                preds.insert(pd.name.text.clone(), pd);
            }
        }
        let mut roots = Vec::new();
        for d in &p.file.decls {
            // 述語の本体の中の呼び出しは触らない（入れ子の差し替えを避ける）
            if !matches!(d.kind, DeclKind::Pred(_)) {
                roots_of_decl(d, &mut roots);
            }
        }
        let mut edits: Vec<(Span, String)> = Vec::new();
        let mut counter = 0usize;
        fn walk<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
            out.push(e);
            for c in children(e) {
                walk(c, out);
            }
        }
        let mut calls: Vec<&Expr> = Vec::new();
        for r in roots {
            walk(r, &mut calls);
        }
        let mut done: Vec<Span> = Vec::new();
        for e in calls {
            let ExprKind::Call { name, args } = &e.kind else {
                continue;
            };
            let Some(pd) = preds.get(&name.text) else {
                continue;
            };
            let names: Vec<&Ident> = pd.params.iter().flat_map(|v| v.names.iter()).collect();
            if names.len() != args.len() || !self.rng.chance(60) {
                continue;
            }
            // 外側の差し替えと重ならないものだけ
            if done
                .iter()
                .any(|s| s.start <= e.span.start && e.span.end <= s.end)
            {
                continue;
            }
            // 引数の中に呼び出しがあると差し替えが重なるので、そういう呼び出しは除く
            let mut inner = Vec::new();
            for a in args {
                walk(a, &mut inner);
            }
            if inner
                .iter()
                .any(|x| matches!(x.kind, ExprKind::Call { .. }))
            {
                continue;
            }
            counter += 1;
            let fresh: BTreeMap<&str, String> = names
                .iter()
                .enumerate()
                .map(|(i, n)| (n.text.as_str(), format!("zzArg{counter}x{i}")))
                .collect();
            // 本体の写し（引数名を付け替える。`x.f` の `f` は触らない）
            let bs = pd.body.span;
            let mut body_edits = Vec::new();
            let toks: Vec<&uso800_syntax::token::Token> = lexed
                .tokens
                .iter()
                .filter(|t| t.span.start >= bs.start && t.span.end <= bs.end)
                .collect();
            for (i, t) in toks.iter().enumerate() {
                if let Tok::Ident(s) = &t.kind
                    && let Some(n) = fresh.get(s.as_str())
                    && !(i > 0 && matches!(toks[i - 1].kind, Tok::Dot))
                {
                    body_edits.push((t.span, n.clone()));
                }
            }
            let body = splice(src, bs, &body_edits);
            let binds: Vec<String> = names
                .iter()
                .zip(args)
                .map(|(n, a)| {
                    format!(
                        "{} = ({})",
                        fresh[n.text.as_str()],
                        &src[a.span.start..a.span.end]
                    )
                })
                .collect();
            edits.push((e.span, format!("(let {} | {})", binds.join(", "), body)));
            done.push(e.span);
        }
        Some(apply(src, edits))
    }

    /// 何もしない追加。使われない述語・関数・表明・`invariant { no none }`。`unused_sig` なら使われない sig も足す。
    pub fn noop(&mut self, src: &str, unused_sig: bool) -> Option<String> {
        let p = parsed(src)?;
        // 先頭の module・open・option の後ろ（最初の移動できる宣言の前）に足す
        let at = p
            .file
            .decls
            .iter()
            .find(|d| {
                !matches!(
                    d.kind,
                    DeclKind::Module(_) | DeclKind::Open(_) | DeclKind::Option(_)
                )
            })
            .map(|d| d.span.start)
            .unwrap_or(src.len());
        let mut extra = String::new();
        extra.push_str("pred zzNoop0[] { some univ or no univ }\n");
        extra.push_str("assert ZzNoop1 { no none }\n");
        extra.push_str("invariant { no none }\n");
        if unused_sig {
            extra.push_str("sig ZzNoop2 {}\n");
        }
        let mut out = String::new();
        out.push_str(&src[..at]);
        out.push_str(&extra);
        out.push_str(&src[at..]);
        Some(out)
    }

    /// 名前の付け替え（sig・フィールド・述語・関数・操作・表明・enum とその値・量化子の変数など、仕様の中で宣言した名前）。
    pub fn rename(&mut self, src: &str) -> Option<(String, BTreeMap<String, String>)> {
        let p = parsed(src)?;
        let mut names: BTreeSet<String> = BTreeSet::new();
        for d in &p.file.decls {
            declared_names(d, &mut names);
        }
        // 名前に使えない・変えてはいけないもの
        for bad in ["Int", "univ", "none", "iden", "steps", "bits", "seq"] {
            names.remove(bad);
        }
        let aliases: BTreeSet<String> = p
            .file
            .decls
            .iter()
            .filter_map(|d| match &d.kind {
                DeclKind::Open(o) => o.alias.as_ref().map(|a| a.text.clone()),
                _ => None,
            })
            .collect();
        let mut map = BTreeMap::new();
        let mut order: Vec<String> = names
            .into_iter()
            .filter(|n| !n.contains('/') && !aliases.contains(n))
            .collect();
        self.rng.shuffle(&mut order);
        for (i, n) in order.iter().enumerate() {
            let upper = n.chars().next().is_some_and(|c| c.is_uppercase());
            let new = format!(
                "{}{}x{}",
                if upper { "Q" } else { "q" },
                i,
                self.rng.below(100)
            );
            map.insert(n.clone(), new);
        }
        let lexed = lex(src);
        let mut edits = Vec::new();
        for t in &lexed.tokens {
            if let Tok::Ident(s) = &t.kind
                && let Some(new) = map.get(s)
            {
                edits.push((t.span, new.clone()));
            }
        }
        Some((apply(src, edits), map))
    }

    /// 単調性のために、スコープの数を 1 つ増やす（`exactly` と `bits` は動かさない）。`steps` も増やす。
    pub fn widen_scopes(&mut self, src: &str, steps: bool, sigs: bool) -> Option<String> {
        let p = parsed(src)?;
        let lexed = lex(src);
        let mut edits = Vec::new();
        for d in &p.file.decls {
            let scope = match &d.kind {
                DeclKind::Check(c) => c.scope.as_ref(),
                DeclKind::Run(r) => r.scope.as_ref(),
                _ => None,
            };
            let Some(sc) = scope else { continue };
            if sigs && let Some((n, sp)) = sc.default {
                edits.push((sp, (n + 1).to_string()));
            }
            for it in &sc.items {
                let bump = match &it.target {
                    ScopeTarget::Sig(_) | ScopeTarget::Seq => sigs && !it.exactly,
                    ScopeTarget::Steps => steps,
                    _ => false,
                };
                if !bump {
                    continue;
                }
                // 項の中の最初の整数のトークンを探す
                let tok = lexed.tokens.iter().find(|t| {
                    t.span.start >= it.span.start
                        && t.span.end <= it.span.end
                        && matches!(t.kind, Tok::Int(_))
                })?;
                edits.push((tok.span, (it.count + 1).to_string()));
            }
        }
        Some(apply(src, edits))
    }
}

fn collect_blocks<'a>(d: &'a Decl, out: &mut Vec<&'a Block>) {
    match &d.kind {
        DeclKind::Init(b) => out.push(b),
        DeclKind::Invariant { body, .. } | DeclKind::Assert { body, .. } => out.push(body),
        DeclKind::Pred(p) => out.push(&p.body),
        DeclKind::Fun(f) => out.push(&f.body),
        DeclKind::Action(a) => out.push(&a.body),
        DeclKind::Check(c) => {
            if let CheckTarget::Block(b) = &c.target {
                out.push(b);
            }
        }
        DeclKind::Run(r) => {
            if let Some(b) = &r.body {
                out.push(b);
            }
        }
        DeclKind::TestExpect(t) => {
            for c in &t.cases {
                out.push(&c.body);
            }
        }
        _ => {}
    }
}

/// 同じ種類の複数の範囲の中身を入れ替える。
fn permute_spans(src: &str, spans: Vec<Span>, rng: &mut Rng, edits: &mut Vec<(Span, String)>) {
    if spans.len() < 2 {
        return;
    }
    let mut texts: Vec<String> = spans
        .iter()
        .map(|s| src[s.start..s.end].to_string())
        .collect();
    rng.shuffle(&mut texts);
    for (s, t) in spans.into_iter().zip(texts) {
        edits.push((s, t));
    }
}

fn expr_binders(e: &Expr, out: &mut BTreeSet<String>) {
    match &e.kind {
        ExprKind::Quant { decls, .. } | ExprKind::Comprehension { decls, .. } => {
            for d in decls {
                for n in &d.names {
                    out.insert(n.text.clone());
                }
            }
        }
        ExprKind::Let { bindings, .. } => {
            for b in bindings {
                out.insert(b.name.text.clone());
            }
        }
        _ => {}
    }
    for c in children(e) {
        expr_binders(c, out);
    }
}

fn declared_names(d: &Decl, out: &mut BTreeSet<String>) {
    let mut roots = Vec::new();
    roots_of_decl(d, &mut roots);
    for r in roots {
        expr_binders(r, out);
    }
    let params = |ps: &[VarDecl], out: &mut BTreeSet<String>| {
        for v in ps {
            for n in &v.names {
                out.insert(n.text.clone());
            }
            expr_binders(&v.ty, out);
        }
    };
    match &d.kind {
        DeclKind::Sig(s) => {
            for n in &s.names {
                out.insert(n.text.clone());
            }
            for f in &s.fields {
                for n in &f.names {
                    out.insert(n.text.clone());
                }
            }
        }
        DeclKind::Enum(e) => {
            out.insert(e.name.text.clone());
            for v in &e.variants {
                out.insert(v.text.clone());
            }
        }
        DeclKind::Invariant { name: Some(n), .. } => {
            out.insert(n.text.clone());
        }
        DeclKind::Pred(p) => {
            out.insert(p.name.text.clone());
            params(&p.params, out);
        }
        DeclKind::Fun(f) => {
            out.insert(f.name.text.clone());
            params(&f.params, out);
        }
        DeclKind::Macro(m) => {
            out.insert(m.name.text.clone());
            for p in &m.params {
                out.insert(p.text.clone());
            }
        }
        DeclKind::Action(a) => {
            out.insert(a.name.text.clone());
            params(&a.params, out);
        }
        DeclKind::Assert { name, .. } => {
            out.insert(name.text.clone());
        }
        DeclKind::TestSuite(s) => {
            for d in &s.items {
                declared_names(d, out);
            }
        }
        _ => {}
    }
}
