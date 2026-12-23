//! 参照の仕様の変異（Examplar の chaff の考え方。Round 26）。
//!
//! 参照の仕様の本体（`init`・`invariant`・`pred`・`fun`・`action`・`let`・sig のフィールドの多重度）を、
//! 構文木に沿って小さく変える。変異は「ソースの範囲を別の文字列に置き換える」形で、同じソースからは
//! いつも同じ順序で同じ変異が出る（文書の順）。型検査を通るかの確認と、種による選び方は呼び出し側（`against`）。
//!
//! 変異の種類（`operator` の名前）:
//!
//! | operator | 内容 |
//! |---|---|
//! | `drop_conjunct` | 並べた式（ブロック）の 1 つを `(univ = univ)`（常に真）に置き換える |
//! | `drop_and_lhs` / `drop_and_rhs` | `a and b` の片方を落とす |
//! | `swap_connective` | `and`↔`or`・`implies`↔`iff` |
//! | `swap_comparison` | `=`↔`!=`・`<`・`<=`・`>`・`>=` の入れ替え・`in`↔`=` |
//! | `swap_setop` | `+`・`&`・`-`・`++` の入れ替え |
//! | `drop_negation` | `not` を外す |
//! | `swap_quantifier` | `all`・`some`・`no`・`lone`・`one` の入れ替え |
//! | `swap_multiplicity` | 式の多重度（`some e` など）の入れ替え |
//! | `swap_temporal` | `always`↔`eventually`・`after` を外す |
//! | `drop_closure` | `^`・`~` を外す・`*`→`^` |
//! | `int_off_by_one` | 整数リテラルを ±1 |
//! | `field_multiplicity` | フィールドの多重度（`one`・`lone`・`some`・`set`）の入れ替え・追加 |
//! | `sig_multiplicity` | `one sig`・`lone sig`・`some sig` の入れ替え |

use uso800_syntax::Span;
use uso800_syntax::ast::*;
use uso800_syntax::lexer::lex;
use uso800_syntax::token::{Kw, Tok, Token};

/// 変異 1 つ。`start..end` のバイト範囲を `replacement` に置き換える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
    pub operator: &'static str,
    /// 変異した宣言の種類（`init`・`invariant`・`pred`・`fun`・`action`・`let`・`sig`）。
    pub decl_kind: &'static str,
    pub decl_name: String,
    /// もとの文字列（空白をまとめ、長ければ省く）。
    pub original: String,
    pub description: String,
    pub description_en: String,
}

/// 常に真の式（ブロックの 1 つを落とすときの置き換え先）。
const TRUE_EXPR: &str = "(univ = univ)";

struct Cx<'a> {
    text: &'a str,
    toks: Vec<Token>,
    out: Vec<Site>,
    decl_kind: &'static str,
    decl_name: String,
}

fn squash(s: &str) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 48 {
        let cut: String = one.chars().take(45).collect();
        format!("{cut}...")
    } else {
        one
    }
}

impl Cx<'_> {
    fn snippet(&self, span: Span) -> String {
        squash(&self.text[span.start.min(self.text.len())..span.end.min(self.text.len())])
    }

    /// `pos` より前で終わる、いちばん近いトークン。
    fn tok_before(&self, pos: usize) -> Option<&Token> {
        let i = self.toks.partition_point(|t| t.span.end <= pos);
        i.checked_sub(1).map(|i| &self.toks[i])
    }

    /// `a..b` の間にあるトークンが 1 つだけならそれ（二項演算子を見つけるのに使う）。
    fn single_between(&self, a: usize, b: usize) -> Option<&Token> {
        let mut it = self
            .toks
            .iter()
            .filter(|t| t.span.start >= a && t.span.end <= b);
        let first = it.next()?;
        if it.next().is_some() {
            return None;
        }
        Some(first)
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        span: Span,
        replacement: String,
        operator: &'static str,
        original_span: Span,
        ja: String,
        en: String,
    ) {
        let original = self.snippet(original_span);
        self.out.push(Site {
            start: span.start,
            end: span.end,
            replacement,
            operator,
            decl_kind: self.decl_kind,
            decl_name: self.decl_name.clone(),
            original,
            description: ja,
            description_en: en,
        });
    }

    /// `tok` の文字列を `to` に置き換える変異。
    fn replace_tok(&mut self, tok: Span, to: &str, operator: &'static str, what: (&str, &str)) {
        let from = squash(&self.text[tok.start..tok.end]);
        self.push(
            tok,
            to.to_string(),
            operator,
            tok,
            format!("{}: `{from}` を `{to}` に変える", what.0),
            format!("{}: change `{from}` to `{to}`", what.1),
        );
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Binary { op, lhs, rhs } => {
                self.binary(*op, lhs, rhs, e);
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Unary { op, expr } => {
                self.unary(*op, expr);
                self.expr(expr);
            }
            ExprKind::Mult { mult, expr } => {
                self.mult(*mult, expr);
                self.expr(expr);
            }
            ExprKind::Quant {
                quant, decls, body, ..
            } => {
                self.quant(*quant, decls);
                for d in decls {
                    self.expr(&d.ty);
                }
                self.expr(body);
            }
            ExprKind::Int(n) => {
                let lit = self.text[e.span.start..e.span.end].trim();
                if lit == n.to_string() {
                    for (m, word) in [(n + 1, "+1"), (n - 1, "-1")] {
                        if m < 0 {
                            continue;
                        }
                        self.push(
                            e.span,
                            m.to_string(),
                            "int_off_by_one",
                            e.span,
                            format!("整数 `{n}` を `{m}` に変える（{word}）"),
                            format!("change the integer `{n}` to `{m}` ({word})"),
                        );
                    }
                }
            }
            ExprKind::Block(es) => {
                self.drop_each(es);
                for x in es {
                    self.expr(x);
                }
            }
            ExprKind::Field { base, .. } => self.expr(base),
            ExprKind::Prime(x) => self.expr(x),
            ExprKind::Call { args, .. } => {
                for a in args {
                    self.expr(a);
                }
            }
            ExprKind::Arrow { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::IfElse { cond, then, else_ } => {
                self.expr(cond);
                self.expr(then);
                self.expr(else_);
            }
            ExprKind::Let { bindings, body } => {
                for b in bindings {
                    self.expr(&b.value);
                }
                self.expr(body);
            }
            ExprKind::Comprehension { decls, body } => {
                for d in decls {
                    self.expr(&d.ty);
                }
                self.expr(body);
            }
            ExprKind::Name(_)
            | ExprKind::Str(_)
            | ExprKind::Atom(_)
            | ExprKind::Univ
            | ExprKind::None
            | ExprKind::Iden => {}
        }
    }

    /// 並べた式の 1 つを常に真にする（連言の 1 つを落とす）。
    fn drop_each(&mut self, es: &[Expr]) {
        for x in es {
            let orig = self.snippet(x.span);
            self.push(
                x.span,
                TRUE_EXPR.to_string(),
                "drop_conjunct",
                x.span,
                format!("連言 `{orig}` を落とす（常に真にする）"),
                format!("drop the conjunct `{orig}` (replace it with true)"),
            );
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, whole: &Expr) {
        if op == BinOp::And {
            let (l, r) = (self.snippet(lhs.span), self.snippet(rhs.span));
            let (lt, rt) = (
                self.text[lhs.span.start..lhs.span.end].to_string(),
                self.text[rhs.span.start..rhs.span.end].to_string(),
            );
            self.push(
                whole.span,
                rt,
                "drop_and_lhs",
                whole.span,
                format!("`and` の左 `{l}` を落とす"),
                format!("drop the left operand `{l}` of `and`"),
            );
            self.push(
                whole.span,
                lt,
                "drop_and_rhs",
                whole.span,
                format!("`and` の右 `{r}` を落とす"),
                format!("drop the right operand `{r}` of `and`"),
            );
        }
        let (operator, what, to): (&'static str, (&str, &str), &[&str]) = match op {
            BinOp::And => ("swap_connective", ("論理演算子", "connective"), &["or"]),
            BinOp::Or => ("swap_connective", ("論理演算子", "connective"), &["and"]),
            BinOp::Implies => ("swap_connective", ("論理演算子", "connective"), &["iff"]),
            BinOp::Iff => (
                "swap_connective",
                ("論理演算子", "connective"),
                &["implies"],
            ),
            BinOp::Eq => ("swap_comparison", ("比較", "comparison"), &["!=", "in"]),
            BinOp::Neq => ("swap_comparison", ("比較", "comparison"), &["="]),
            BinOp::Lt => ("swap_comparison", ("比較", "comparison"), &["<=", ">"]),
            BinOp::Le => ("swap_comparison", ("比較", "comparison"), &["<"]),
            BinOp::Gt => ("swap_comparison", ("比較", "comparison"), &[">=", "<"]),
            BinOp::Ge => ("swap_comparison", ("比較", "comparison"), &[">"]),
            BinOp::In => ("swap_comparison", ("比較", "comparison"), &["="]),
            BinOp::Union => ("swap_setop", ("集合演算", "set operator"), &["&"]),
            BinOp::Inter => ("swap_setop", ("集合演算", "set operator"), &["+"]),
            BinOp::Diff => ("swap_setop", ("集合演算", "set operator"), &["+"]),
            BinOp::Override => ("swap_setop", ("集合演算", "set operator"), &["+"]),
            _ => return,
        };
        let Some(tok) = self.single_between(lhs.span.end, rhs.span.start) else {
            return;
        };
        let span = tok.span;
        for t in to {
            self.replace_tok(span, t, operator, what);
        }
    }

    fn unary(&mut self, op: UnOp, inner: &Expr) {
        let Some(tok) = self.tok_before(inner.span.start).cloned() else {
            return;
        };
        // 取り除く変異は、演算子から中の式の手前までを消す
        let strip = Span::new(tok.span.start, inner.span.start);
        match (op, &tok.kind) {
            (UnOp::Not, Tok::Kw(Kw::Not) | Tok::Bang) => {
                let s = self.snippet(inner.span);
                self.push(
                    strip,
                    String::new(),
                    "drop_negation",
                    Span::new(tok.span.start, inner.span.end),
                    format!("否定を外す（`not {s}` → `{s}`）"),
                    format!("remove the negation (`not {s}` -> `{s}`)"),
                );
            }
            (UnOp::Always, Tok::Kw(Kw::Always)) => {
                self.replace_tok(
                    tok.span,
                    "eventually",
                    "swap_temporal",
                    ("時相演算子", "temporal operator"),
                );
            }
            (UnOp::Eventually, Tok::Kw(Kw::Eventually)) => {
                self.replace_tok(
                    tok.span,
                    "always",
                    "swap_temporal",
                    ("時相演算子", "temporal operator"),
                );
            }
            (UnOp::After, Tok::Kw(Kw::After)) => {
                let s = self.snippet(inner.span);
                self.push(
                    strip,
                    String::new(),
                    "swap_temporal",
                    Span::new(tok.span.start, inner.span.end),
                    format!("`after` を外す（`after {s}` → `{s}`）"),
                    format!("remove `after` (`after {s}` -> `{s}`)"),
                );
            }
            (UnOp::Closure, Tok::Caret) | (UnOp::Transpose, Tok::Tilde) => {
                let sym = if op == UnOp::Closure { "^" } else { "~" };
                let s = self.snippet(inner.span);
                self.push(
                    strip,
                    String::new(),
                    "drop_closure",
                    Span::new(tok.span.start, inner.span.end),
                    format!("`{sym}` を外す（`{sym}{s}` → `{s}`）"),
                    format!("remove `{sym}` (`{sym}{s}` -> `{s}`)"),
                );
            }
            (UnOp::ReflClosure, Tok::Star) => {
                self.replace_tok(tok.span, "^", "drop_closure", ("閉包", "closure"));
            }
            _ => {}
        }
    }

    fn mult(&mut self, m: Mult, inner: &Expr) {
        let Some(tok) = self.tok_before(inner.span.start).cloned() else {
            return;
        };
        let expected = match m {
            Mult::Some => Kw::Some,
            Mult::No => Kw::No,
            Mult::Lone => Kw::Lone,
            Mult::One => Kw::One,
        };
        if tok.kind != Tok::Kw(expected) {
            return;
        }
        let to: &[&str] = match m {
            Mult::Some => &["no", "lone"],
            Mult::No => &["some"],
            Mult::Lone => &["one", "some"],
            Mult::One => &["lone", "some"],
        };
        for t in to {
            self.replace_tok(
                tok.span,
                t,
                "swap_multiplicity",
                ("式の多重度", "expression multiplicity"),
            );
        }
    }

    fn quant(&mut self, q: Quant, decls: &[VarDecl]) {
        let Some(first) = decls.first() else { return };
        // 量化子は、最初の宣言（`disj` があればその前）の手前にある
        let Some(mut tok) = self.tok_before(first.span.start).cloned() else {
            return;
        };
        if tok.kind == Tok::Kw(Kw::Disj)
            && let Some(t) = self.tok_before(tok.span.start).cloned()
        {
            tok = t;
        }
        let (expected, to): (Kw, &[&str]) = match q {
            Quant::All => (Kw::All, &["some"]),
            Quant::Some => (Kw::Some, &["all"]),
            Quant::No => (Kw::No, &["some"]),
            Quant::Lone => (Kw::Lone, &["one"]),
            Quant::One => (Kw::One, &["lone"]),
            Quant::Sum => return,
        };
        if tok.kind != Tok::Kw(expected) {
            return;
        }
        for t in to {
            self.replace_tok(tok.span, t, "swap_quantifier", ("量化子", "quantifier"));
        }
    }

    fn block(&mut self, b: &Block, drop: bool) {
        if drop {
            self.drop_each(&b.exprs);
        }
        for e in &b.exprs {
            self.expr(e);
        }
    }

    fn field(&mut self, f: &Field) {
        if f.seq {
            self.expr(&f.ty);
            return;
        }
        let from = f.names.last().map_or(f.span.start, |n| n.span.end);
        let found = self
            .toks
            .iter()
            .find(|t| {
                t.span.start >= from
                    && t.span.end <= f.ty.span.start
                    && matches!(t.kind, Tok::Kw(Kw::One | Kw::Lone | Kw::Some | Kw::Set))
            })
            .cloned();
        let names = f
            .names
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        match (f.mult, found) {
            (Some(m), Some(tok)) => {
                let to: &[&str] = match m {
                    DeclMult::One => &["lone", "set"],
                    DeclMult::Lone => &["one", "set"],
                    DeclMult::Some => &["set", "one"],
                    DeclMult::Set => &["lone", "some"],
                };
                let (ja, en) = (
                    format!("フィールド `{names}` の多重度"),
                    format!("multiplicity of field `{names}`"),
                );
                for t in to {
                    self.replace_tok(tok.span, t, "field_multiplicity", (&ja, &en));
                }
            }
            (None, _) if matches!(f.ty.kind, ExprKind::Name(_)) => {
                // 書いていない多重度は `one`
                for t in ["lone", "set"] {
                    self.push(
                        Span::new(f.ty.span.start, f.ty.span.start),
                        format!("{t} "),
                        "field_multiplicity",
                        f.span,
                        format!("フィールド `{names}` の多重度（省略 = one）を `{t}` にする"),
                        format!("make the multiplicity of field `{names}` (default one) `{t}`"),
                    );
                }
            }
            _ => {}
        }
        self.expr(&f.ty);
    }
}

/// 参照の仕様（のソースとその構文木）から、変異の候補を文書の順に並べる。
/// 開いたモジュールから来た宣言（`imported`）は変異しない。`blanked` は、変異しない宣言（テスト）を空白にしたソース。
pub fn candidates(blanked: &str, file: &File) -> Vec<Site> {
    let toks: Vec<Token> = lex(blanked)
        .tokens
        .into_iter()
        .filter(|t| t.kind != Tok::Eof)
        .collect();
    let mut cx = Cx {
        text: blanked,
        toks,
        out: Vec::new(),
        decl_kind: "",
        decl_name: String::new(),
    };
    for d in file.decls.iter().filter(|d| !d.imported) {
        match &d.kind {
            DeclKind::Init(b) => {
                cx.decl_kind = "init";
                cx.decl_name = "init".into();
                cx.block(b, true);
            }
            DeclKind::Invariant { name, body } => {
                cx.decl_kind = "invariant";
                cx.decl_name = name.as_ref().map_or_else(String::new, |n| n.text.clone());
                cx.block(body, true);
            }
            DeclKind::Pred(p) => {
                cx.decl_kind = "pred";
                cx.decl_name = p.name.text.clone();
                cx.block(&p.body, true);
            }
            DeclKind::Fun(f) => {
                cx.decl_kind = "fun";
                cx.decl_name = f.name.text.clone();
                // 本体は関係の式なので、連言を落とす変異はしない
                cx.block(&f.body, false);
            }
            DeclKind::Action(a) => {
                cx.decl_kind = "action";
                cx.decl_name = a.name.text.clone();
                cx.block(&a.body, true);
            }
            DeclKind::Macro(m) => {
                cx.decl_kind = "let";
                cx.decl_name = m.name.text.clone();
                cx.expr(&m.body);
            }
            DeclKind::Sig(s) => {
                cx.decl_kind = "sig";
                cx.decl_name = s
                    .names
                    .iter()
                    .map(|n| n.text.clone())
                    .collect::<Vec<_>>()
                    .join(", ");
                if let Some(m) = s.mult {
                    let tok = cx
                        .toks
                        .iter()
                        .find(|t| {
                            t.span.start >= d.span.start
                                && t.span.end <= d.span.end
                                && matches!(t.kind, Tok::Kw(Kw::One | Kw::Lone | Kw::Some))
                        })
                        .cloned();
                    if let Some(tok) = tok {
                        let to: &[&str] = match m {
                            SigMult::One => &["lone"],
                            SigMult::Lone => &["one"],
                            SigMult::Some => &["one"],
                        };
                        let name = cx.decl_name.clone();
                        for t in to {
                            cx.replace_tok(
                                tok.span,
                                t,
                                "sig_multiplicity",
                                (
                                    &format!("sig `{name}` の多重度"),
                                    &format!("multiplicity of sig `{name}`"),
                                ),
                            );
                        }
                    }
                }
                for f in &s.fields {
                    cx.field(f);
                }
            }
            _ => {}
        }
    }
    let mut out = cx.out;
    out.sort_by(|a, b| {
        (a.start, a.end, a.operator, &a.replacement).cmp(&(
            b.start,
            b.end,
            b.operator,
            &b.replacement,
        ))
    });
    out.dedup_by(|a, b| a.start == b.start && a.end == b.end && a.replacement == b.replacement);
    out
}

/// 変異を当てたソース。
pub fn apply(text: &str, site: &Site) -> String {
    let mut s = String::with_capacity(text.len() + site.replacement.len());
    s.push_str(&text[..site.start]);
    s.push_str(&site.replacement);
    s.push_str(&text[site.end..]);
    s
}
