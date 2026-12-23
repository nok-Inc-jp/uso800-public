//! 再帰下降 + 優先順位上昇法の構文解析（docs/spec/grammar.md の 4.5 と 5 章）。

use crate::ast::*;
use crate::diag::{Diagnostic, codes};
use crate::lexer::lex;
use crate::span::{LineIndex, Span};
use crate::token::{Kw, Tok, Token};

/// 診断の上限。
pub const MAX_DIAGNOSTICS: usize = 100;

/// 構文解析の結果。
#[derive(Debug)]
pub struct Parsed {
    pub file_name: String,
    pub file: File,
    pub diagnostics: Vec<Diagnostic>,
    pub line_index: LineIndex,
}

impl Parsed {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }

    pub fn diagnostics_json(&self) -> Vec<crate::diag::DiagnosticJson> {
        self.diagnostics
            .iter()
            .map(|d| d.to_json(&self.line_index, &self.file_name))
            .collect()
    }
}

/// 式 1 つだけを読んだ結果（`uso800 eval` と MCP の `eval` が使う）。
#[derive(Debug)]
pub struct ParsedExpr {
    /// 構文エラーがあれば `None`。
    pub expr: Option<Expr>,
    pub diagnostics: Vec<Diagnostic>,
}

/// 目的だけを読んだ結果（`--minimize`・MCP の `minimize` が使う。Round 26）。
#[derive(Debug)]
pub struct ParsedObjective {
    /// 構文エラーがあれば `None`。
    pub items: Option<Vec<ObjectiveItem>>,
    pub diagnostics: Vec<Diagnostic>,
}

/// 目的（`atoms`・`Order, Item`・`#Order, maximize sum …`）を読む。`maximize` を渡すと、向きを書かない項目は最大化。
/// 先頭に `minimize`・`maximize` を書いてもよい。どんな入力でも panic しない。
pub fn parse_objective_text(source: &str, maximize: bool) -> ParsedObjective {
    let lexed = lex(source);
    let mut p = Parser {
        toks: lexed.tokens,
        pos: 0,
        diags: lexed.diagnostics,
        allow_arrow_mult: false,
        decl_error: false,
        reported_reserved: Vec::new(),
        depth: 0,
    };
    let mut items = p.parse_objective_items(maximize).ok();
    if items.is_some() && !p.at_eof() {
        let _: R<()> = p.unexpected("目的の終わり");
        items = None;
    }
    let mut diagnostics = p.diags;
    if items.is_none() && !diagnostics.iter().any(Diagnostic::is_error) {
        diagnostics.push(Diagnostic::error(
            codes::UNEXPECTED_TOKEN,
            Span::new(0, source.len()),
            "目的が読めません",
            "cannot read the objective",
        ));
    }
    if diagnostics.iter().any(Diagnostic::is_error) {
        items = None;
    }
    diagnostics.sort_by_key(|d| d.span.start);
    diagnostics.truncate(MAX_DIAGNOSTICS);
    ParsedObjective { items, diagnostics }
}

/// 式 1 つだけを読む（宣言は読まない）。式のあとに余りがあればエラー。どんな入力でも panic しない。
pub fn parse_expression(source: &str) -> ParsedExpr {
    let lexed = lex(source);
    let mut p = Parser {
        toks: lexed.tokens,
        pos: 0,
        diags: lexed.diagnostics,
        allow_arrow_mult: false,
        decl_error: false,
        reported_reserved: Vec::new(),
        depth: 0,
    };
    let mut expr = p.parse_expr().ok();
    if expr.is_some() && !p.at_eof() {
        let _: R<()> = p.unexpected("式の終わり");
        expr = None;
    }
    let mut diagnostics = p.diags;
    if expr.is_none() && !diagnostics.iter().any(Diagnostic::is_error) {
        diagnostics.push(Diagnostic::error(
            codes::UNEXPECTED_TOKEN,
            Span::new(0, source.len()),
            "式が読めません",
            "cannot read the expression",
        ));
    }
    if diagnostics.iter().any(Diagnostic::is_error) {
        expr = None;
    }
    diagnostics.sort_by_key(|d| d.span.start);
    diagnostics.truncate(MAX_DIAGNOSTICS);
    ParsedExpr { expr, diagnostics }
}

/// ソースを読む。どんな入力でも panic しない。
pub fn parse(file_name: &str, source: &str) -> Parsed {
    let lexed = lex(source);
    let mut p = Parser {
        toks: lexed.tokens,
        pos: 0,
        diags: lexed.diagnostics,
        allow_arrow_mult: false,
        decl_error: false,
        reported_reserved: Vec::new(),
        depth: 0,
    };
    let comment_start = p
        .diags
        .iter()
        .find(|d| d.code == codes::UNTERMINATED_COMMENT)
        .map(|d| d.span.start);
    let file = p.parse_file();
    let mut diagnostics = p.diags;
    // 閉じていないコメントの後ろは読めていないので、そこで起きた構文エラーは連鎖として捨てる。
    if let Some(cs) = comment_start {
        diagnostics.retain(|d| {
            !(d.code.starts_with("E02") || d.code.starts_with("E05")) || d.span.start < cs
        });
    }
    diagnostics.sort_by_key(|d| d.span.start);
    diagnostics.truncate(MAX_DIAGNOSTICS);
    Parsed {
        file_name: file_name.to_string(),
        file,
        diagnostics,
        line_index: LineIndex::new(source),
    }
}

/// エラーは `diags` に記録済み。ここでは「この宣言を諦める」ことだけを表す。
struct Abort;
type R<T> = Result<T, Abort>;

struct Parser {
    toks: Vec<Token>,
    pos: usize,
    diags: Vec<Diagnostic>,
    /// 矢印の多重度（`A one -> lone B`）を許すか。フィールドの型の中だけ true。
    allow_arrow_mult: bool,
    /// いまの宣言でエラーを記録済みか（連鎖するエラーを抑える）。
    decl_error: bool,
    /// 名前として使われて E0205 を記録した予約語（Round 111。r92-001。`.` の右側に同じ語が来ても連鎖の E0201 を出さない）。
    reported_reserved: Vec<String>,
    /// 再帰の深さ（スタックあふれを防ぐ）。
    depth: usize,
}

/// 再帰の深さの上限。括弧の入れ子は 1 段で `PAREN_COST` ぶん使う。
const MAX_DEPTH: usize = 900;
/// 左結合の鎖（`a + b + …`）の長さの上限（現在の入れ子の深さとの合計）。
const MAX_CHAIN: usize = 1000;
const PAREN_COST: usize = 15;

fn expr(kind: ExprKind, span: Span) -> Expr {
    Expr {
        kind,
        span,
        paren: false,
    }
}

fn is_hard_sync(t: &Tok) -> bool {
    matches!(
        t,
        Tok::Kw(
            Kw::Sig
                | Kw::Abstract
                | Kw::Enum
                | Kw::Init
                | Kw::Invariant
                | Kw::Pred
                | Kw::Fun
                | Kw::Action
                | Kw::Assert
                | Kw::Check
                | Kw::Run
                | Kw::Test
                | Kw::Example
                | Kw::Option
                | Kw::Fact
        )
    )
}

impl Parser {
    // ---- トークン操作 ----

    fn peek(&self) -> &Tok {
        &self.toks[self.pos.min(self.toks.len() - 1)].kind
    }

    fn peek_at(&self, n: usize) -> &Tok {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)].kind
    }

    fn span(&self) -> Span {
        self.toks[self.pos.min(self.toks.len() - 1)].span
    }

    fn prev_end(&self) -> usize {
        if self.pos == 0 {
            0
        } else {
            self.toks[(self.pos - 1).min(self.toks.len() - 1)].span.end
        }
    }

    fn at_eof(&self) -> bool {
        matches!(self.peek(), Tok::Eof)
    }

    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos.min(self.toks.len() - 1)].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn at(&self, t: &Tok) -> bool {
        self.peek() == t
    }

    fn at_kw(&self, k: Kw) -> bool {
        matches!(self.peek(), Tok::Kw(x) if *x == k)
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.at(t) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_kw(&mut self, k: Kw) -> bool {
        if self.at_kw(k) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn at_ident_text(&self, text: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == text)
    }

    // ---- 診断 ----

    fn push(&mut self, d: Diagnostic) {
        if d.is_error() {
            self.decl_error = true;
        }
        if self.diags.len() < MAX_DIAGNOSTICS {
            self.diags.push(d);
        }
    }

    /// 宣言を諦めるエラー。同じ宣言で記録済みなら出さない（連鎖を避ける）。
    fn fail<T>(&mut self, d: Diagnostic) -> R<T> {
        if !self.decl_error {
            self.push(d);
        }
        Err(Abort)
    }

    fn found_text(&self) -> (String, String) {
        let t = self.peek();
        match t {
            Tok::Eof => ("ファイルの終わり".into(), "end of file".into()),
            _ => {
                let s = format!("`{}`", t.text());
                (s.clone(), s)
            }
        }
    }

    /// 「`expected` が必要です」の E0201。
    fn unexpected<T>(&mut self, expected: &str) -> R<T> {
        let (found_ja, found_en) = self.found_text();
        let d = Diagnostic::error(
            codes::UNEXPECTED_TOKEN,
            self.span(),
            format!("{expected}が必要ですが、{found_ja}がありました"),
            format!("expected {expected}, found {found_en}"),
        )
        .with_expected(expected)
        .with_found(found_en);
        self.fail(d)
    }

    fn expect(&mut self, t: &Tok, what: &str) -> R<Span> {
        if self.at(t) {
            Ok(self.bump().span)
        } else {
            self.unexpected(what)
        }
    }

    fn expect_kw(&mut self, k: Kw) -> R<Span> {
        if self.at_kw(k) {
            Ok(self.bump().span)
        } else {
            self.unexpected(&format!("`{}`", k.as_str()))
        }
    }

    /// 文脈で決まる名前（`is` `sat` など）を読む。
    fn expect_word(&mut self, word: &str) -> R<Span> {
        if self.at_ident_text(word) {
            Ok(self.bump().span)
        } else {
            self.unexpected(&format!("`{word}`"))
        }
    }

    /// 名前の参照（`/` でつないだ修飾名・パスでもよい）を読む。宣言する名前は `expect_name`。
    fn expect_ref(&mut self, what: &str) -> R<Ident> {
        match self.peek().clone() {
            Tok::Ident(text) => {
                let span = self.bump().span;
                Ok(Ident { text, span })
            }
            _ => self.expect_name(what),
        }
    }

    /// 名前を読む。予約語なら E0205 を記録して名前として読み進める。
    fn expect_name(&mut self, what: &str) -> R<Ident> {
        match self.peek().clone() {
            Tok::Ident(text) => {
                let span = self.bump().span;
                if text.contains('/') {
                    let d = Diagnostic::error(
                        codes::UNEXPECTED_TOKEN,
                        span,
                        format!("宣言する名前に `/` は使えません（`{text}`）。`/` は別名つきの参照（`o/first`）とモジュールのパスだけに使います"),
                        format!("a declared name cannot contain `/` (`{text}`); `/` is only for qualified references (`o/first`) and module paths"),
                    )
                    .with_expected(what)
                    .with_found(format!("`{text}`"));
                    self.push(d);
                }
                Ok(Ident { text, span })
            }
            Tok::Kw(k) => {
                let span = self.bump().span;
                let d = Diagnostic::error(
                    codes::RESERVED_WORD_AS_NAME,
                    span,
                    format!("`{}` は予約語なので名前に使えません", k.as_str()),
                    format!(
                        "`{}` is a reserved word and cannot be used as a name",
                        k.as_str()
                    ),
                )
                .with_expected(what)
                .with_found(format!("`{}`", k.as_str()));
                self.push(d);
                if !self.reported_reserved.iter().any(|w| w == k.as_str()) {
                    self.reported_reserved.push(k.as_str().to_string());
                }
                Ok(Ident {
                    text: k.as_str().to_string(),
                    span,
                })
            }
            _ => self.unexpected(what),
        }
    }

    fn name_list(&mut self, what: &str) -> R<Vec<Ident>> {
        let mut v = vec![self.expect_name(what)?];
        while self.eat(&Tok::Comma) {
            v.push(self.expect_name(what)?);
        }
        Ok(v)
    }

    fn warn_capitalized(&mut self, id: &Ident, what: &str) {
        if !id.text.starts_with(|c: char| c.is_ascii_uppercase()) {
            let d = Diagnostic::warning(
                codes::NAME_NOT_CAPITALIZED,
                id.span,
                format!(
                    "{what}の名前 `{}` は大文字で始めるのがおすすめです",
                    id.text
                ),
                format!(
                    "{what} name `{}` should start with an uppercase letter",
                    id.text
                ),
            );
            self.push(d);
        }
    }

    // ---- ファイル全体と復帰 ----

    fn parse_file(&mut self) -> File {
        let mut decls = Vec::new();
        while !self.at_eof() && self.diags.len() < MAX_DIAGNOSTICS {
            let start = self.pos;
            self.decl_error = false;
            self.allow_arrow_mult = false;
            match self.parse_decl() {
                Ok(d) => decls.push(d),
                Err(Abort) => self.recover(start),
            }
            if self.pos == start {
                self.bump();
            }
        }
        File { decls }
    }

    fn soft_sync(&self, at: usize) -> bool {
        let mut i = at;
        let t = |i: usize| &self.toks[i.min(self.toks.len() - 1)].kind;
        match t(i) {
            Tok::Kw(Kw::Let) => true,
            Tok::Kw(Kw::Var | Kw::One | Kw::Lone | Kw::Some) => {
                while matches!(
                    t(i),
                    Tok::Kw(Kw::Var | Kw::Abstract | Kw::One | Kw::Lone | Kw::Some)
                ) {
                    i += 1;
                }
                matches!(t(i), Tok::Kw(Kw::Sig))
            }
            _ => false,
        }
    }

    /// 次の宣言の先頭まで読み飛ばす（波括弧の入れ子を見る）。
    fn recover(&mut self, start: usize) {
        let mut depth: i32 = 0;
        for t in &self.toks[start..self.pos.min(self.toks.len())] {
            match t.kind {
                Tok::LBrace => depth += 1,
                Tok::RBrace => depth -= 1,
                _ => {}
            }
        }
        depth = depth.max(0);
        if self.pos == start && !self.at_eof() {
            self.bump();
        }
        loop {
            let t = self.peek();
            if matches!(t, Tok::Eof) {
                break;
            }
            if self.pos > start && (is_hard_sync(t) || (depth <= 0 && self.soft_sync(self.pos))) {
                break;
            }
            match t {
                Tok::LBrace => depth += 1,
                Tok::RBrace => depth -= 1,
                _ => {}
            }
            self.pos += 1;
        }
    }

    // ---- 宣言 ----

    /// `private` を修飾子として読む（次が `private` の付けられる宣言のときだけ。予約語にはしない）。
    fn eat_private(&mut self) -> bool {
        if !self.at_ident_text("private") {
            return false;
        }
        let ok = matches!(
            self.peek_at(1),
            Tok::Kw(
                Kw::Var
                    | Kw::Abstract
                    | Kw::One
                    | Kw::Lone
                    | Kw::Some
                    | Kw::Sig
                    | Kw::Enum
                    | Kw::Pred
                    | Kw::Fun
                    | Kw::Let
                    | Kw::Assert
            )
        ) || matches!(self.peek_at(1), Tok::Ident(w) if w == "open");
        if ok {
            self.bump();
        }
        ok
    }

    /// `module 名前[exactly 引数, ...]`
    fn parse_module(&mut self) -> R<DeclKind> {
        self.bump();
        let name = self.expect_ref("モジュールの名前")?;
        let mut params = Vec::new();
        if self.eat(&Tok::LBracket) {
            loop {
                let exactly = self.eat_kw(Kw::Exactly);
                let name = self.expect_name("モジュールの引数の名前")?;
                params.push(ModuleParam { exactly, name });
                if !self.eat(&Tok::Comma) {
                    break;
                }
            }
            self.expect(&Tok::RBracket, "`,` か `]`")?;
        }
        Ok(DeclKind::Module(ModuleDecl { name, params }))
    }

    /// `open パス[引数, ...] [as 別名]`
    fn parse_open(&mut self) -> R<DeclKind> {
        self.bump();
        let path = self.expect_ref("モジュールのパス（例: util/ordering）")?;
        let mut args = Vec::new();
        if self.eat(&Tok::LBracket) {
            loop {
                args.push(self.expect_ref("モジュールの引数（sig の名前）")?);
                if !self.eat(&Tok::Comma) {
                    break;
                }
            }
            self.expect(&Tok::RBracket, "`,` か `]`")?;
        }
        let alias = if self.at_ident_text("as") {
            self.bump();
            Some(self.expect_name("別名")?)
        } else {
            None
        };
        Ok(DeclKind::Open(OpenDecl { path, args, alias }))
    }

    /// `refines "抽象.uso" as A { map … action … }`（`refines` から始まる。Round 29）。
    fn parse_refines(&mut self) -> R<DeclKind> {
        self.bump();
        let Tok::Str(path) = self.peek().clone() else {
            return self.unexpected("抽象の仕様のパス（文字列）");
        };
        let path_span = self.bump().span;
        self.expect_word("as")?;
        let alias = self.expect_name("別名")?;
        self.expect(&Tok::LBrace, "`{`")?;
        let mut items = Vec::new();
        loop {
            if self.at(&Tok::RBrace) {
                break;
            }
            if self.at_eof() || (is_hard_sync(self.peek()) && !self.at_kw(Kw::Action)) {
                return self.unexpected("`}`");
            }
            let start = self.span().start;
            if self.at_ident_text("map") {
                self.bump();
                let sig = self.expect_ref("抽象の sig の名前")?;
                self.expect(&Tok::Dot, "`.`")?;
                let field = self.expect_ref("抽象のフィールドの名前")?;
                let binder = if self.eat(&Tok::LBracket) {
                    let b = self.expect_name("持ち主の名前")?;
                    self.expect(&Tok::RBracket, "`]`")?;
                    Some(b)
                } else {
                    None
                };
                self.expect(&Tok::Eq, "`=`")?;
                let value = self.parse_expr()?;
                items.push(RefineItem::Map(RefineMap {
                    sig,
                    field,
                    binder,
                    value,
                    span: Span::new(start, self.prev_end()),
                }));
            } else if self.at_kw(Kw::Action) {
                self.bump();
                let name = self.expect_ref("具象の操作の名前")?;
                let mut params = Vec::new();
                if self.eat(&Tok::LBracket) {
                    if !self.at(&Tok::RBracket) {
                        params = self.name_list("引数の名前")?;
                    }
                    self.expect(&Tok::RBracket, "`]`")?;
                }
                let kind = if self.at_ident_text("stutters") {
                    self.bump();
                    RefineActionKind::Stutters
                } else if self.at_ident_text("simulates") {
                    self.bump();
                    let first = self.expect_ref("抽象の別名")?;
                    let (alias, action) = if let Some((a, n)) = first.text.rsplit_once('/') {
                        (
                            Ident {
                                text: a.to_string(),
                                span: first.span,
                            },
                            Ident {
                                text: n.to_string(),
                                span: first.span,
                            },
                        )
                    } else {
                        self.expect(&Tok::Dot, "`.`（`別名.操作` の形）")?;
                        let action = self.expect_ref("抽象の操作の名前")?;
                        (first, action)
                    };
                    let mut args = Vec::new();
                    if self.eat(&Tok::LBracket) {
                        if !self.at(&Tok::RBracket) {
                            loop {
                                args.push(self.parse_expr()?);
                                if !self.eat(&Tok::Comma) {
                                    break;
                                }
                            }
                        }
                        self.expect(&Tok::RBracket, "`,` か `]`")?;
                    }
                    RefineActionKind::Simulates {
                        alias,
                        action,
                        args,
                    }
                } else {
                    return self.unexpected("`simulates` か `stutters`");
                };
                items.push(RefineItem::Action(RefineAction {
                    name,
                    params,
                    kind,
                    span: Span::new(start, self.prev_end()),
                }));
            } else {
                return self.unexpected("`map` か `action`");
            }
        }
        self.expect(&Tok::RBrace, "`}`")?;
        Ok(DeclKind::Refines(RefinesDecl {
            path,
            path_span,
            alias,
            items,
        }))
    }

    /// `action 名前[引数] { 本体 }`（`action` から始まる）。
    fn parse_action(&mut self, fair: Option<FairSpec>) -> R<DeclKind> {
        self.bump();
        let name = self.expect_name("操作の名前")?;
        let params = self.parse_opt_params()?;
        let body = self.parse_block()?;
        Ok(DeclKind::Action(ActionDecl {
            name,
            params,
            body,
            fair,
        }))
    }

    fn parse_decl(&mut self) -> R<Decl> {
        let start = self.span().start;
        let private = self.eat_private();
        let kind = match self.peek().clone() {
            Tok::Ident(w)
                if w == "module" && matches!(self.peek_at(1), Tok::Ident(_) | Tok::Kw(_)) =>
            {
                self.parse_module()?
            }
            Tok::Ident(w)
                if w == "open" && matches!(self.peek_at(1), Tok::Ident(_) | Tok::Kw(_)) =>
            {
                self.parse_open()?
            }
            // `refines` は予約語にしない（次が文字列のときだけ詳細化。Round 29）
            Tok::Ident(w) if w == "refines" && matches!(self.peek_at(1), Tok::Str(_)) => {
                self.parse_refines()?
            }
            // `inst` は予約語にしない（次が名前で、その次が `{` のときだけ部分インスタンス。Round 26）
            Tok::Ident(w)
                if w == "inst"
                    && matches!(self.peek_at(1), Tok::Ident(_))
                    && matches!(self.peek_at(2), Tok::LBrace) =>
            {
                self.bump();
                DeclKind::Inst(self.parse_inst()?)
            }
            Tok::Kw(Kw::Var | Kw::Abstract | Kw::One | Kw::Lone | Kw::Some | Kw::Sig) => {
                DeclKind::Sig(self.parse_sig()?)
            }
            Tok::Kw(Kw::Enum) => DeclKind::Enum(self.parse_enum()?),
            Tok::Kw(Kw::Init) => {
                self.bump();
                DeclKind::Init(self.parse_block()?)
            }
            Tok::Kw(Kw::Invariant) => {
                self.bump();
                self.parse_invariant_rest()?
            }
            Tok::Kw(Kw::Fact) => {
                let span = self.bump().span;
                let d = Diagnostic::error(
                    codes::FACT_NOT_ALLOWED,
                    span,
                    "`fact` は使えません。最初の状態だけなら `init`、すべての状態なら `invariant` を使ってください",
                    "`fact` is not allowed; use `init` (initial state only) or `invariant` (all states)",
                )
                .with_expected("`init` or `invariant`")
                .with_found("`fact`")
                .with_fix(span, "invariant", "`fact` を `invariant` に置き換える");
                self.push(d);
                self.parse_invariant_rest()?
            }
            Tok::Kw(Kw::Pred) => {
                self.bump();
                let name = self.expect_name("述語の名前")?;
                let params = self.parse_opt_params()?;
                let body = self.parse_block()?;
                DeclKind::Pred(PredDecl { name, params, body })
            }
            Tok::Kw(Kw::Fun) => {
                self.bump();
                let name = self.expect_name("関数の名前")?;
                let params = self.parse_opt_params()?;
                self.expect(&Tok::Colon, "`:`（戻り値の型）")?;
                let ret_mult = self.parse_decl_mult();
                let ret_seq = ret_mult.is_none() && self.eat_kw(Kw::Seq);
                let ret = self.parse_l9()?;
                let body = self.parse_block()?;
                DeclKind::Fun(FunDecl {
                    name,
                    params,
                    ret_mult,
                    ret_seq,
                    ret,
                    body,
                })
            }
            Tok::Kw(Kw::Let) => {
                self.bump();
                let name = self.expect_name("マクロの名前")?;
                let mut params = Vec::new();
                if self.eat(&Tok::LBracket) {
                    if !self.at(&Tok::RBracket) {
                        params = self.name_list("引数の名前")?;
                    }
                    self.expect(&Tok::RBracket, "`]`")?;
                }
                self.expect(&Tok::Eq, "`=`")?;
                let body = self.parse_expr()?;
                DeclKind::Macro(MacroDecl { name, params, body })
            }
            Tok::Kw(Kw::Action) => self.parse_action(None)?,
            // 公平な操作: `fair action`・`fair any action`・`strong fair action`・`strong fair any action`。
            // `fair` `strong` `any` は予約語にしない（続きが合うときだけ特別）
            Tok::Ident(w)
                if (w == "fair" && matches!(self.peek_at(1), Tok::Kw(Kw::Action)))
                    || (w == "fair"
                        && matches!(self.peek_at(1), Tok::Ident(a) if a == "any")
                        && matches!(self.peek_at(2), Tok::Kw(Kw::Action)))
                    || (w == "strong"
                        && matches!(self.peek_at(1), Tok::Ident(f) if f == "fair")) =>
            {
                let start = self.span();
                let strong = self.at_ident_text("strong");
                if strong {
                    self.bump();
                }
                self.expect_word("fair")?;
                let any = self.at_ident_text("any");
                if any {
                    self.bump();
                }
                let span = Span::new(start.start, self.prev_end());
                if !self.at_kw(Kw::Action) {
                    return self.unexpected("`action`");
                }
                self.parse_action(Some(FairSpec { strong, any, span }))?
            }
            Tok::Kw(Kw::Assert) => {
                self.bump();
                // 旧形は `assert 名前 { … }`。名前の次が `{` でなければ、性質の関係（Round 19）
                let old =
                    matches!(self.peek(), Tok::Ident(_)) && matches!(self.peek_at(1), Tok::LBrace);
                if old {
                    let name = self.expect_name("表明の名前")?;
                    let body = self.parse_block()?;
                    DeclKind::Assert { name, body }
                } else {
                    DeclKind::RelAssert(self.parse_rel_assert()?)
                }
            }
            Tok::Kw(Kw::Check) => {
                self.bump();
                let target = match self.peek().clone() {
                    // `inductive` は予約語にしない（`inductive` という名前の表明を壊さない）。
                    // 次が名前のときだけ、帰納性の検査として読む
                    Tok::Ident(text)
                        if text == "inductive" && matches!(self.peek_at(1), Tok::Ident(_)) =>
                    {
                        self.bump();
                        let Tok::Ident(text) = self.peek().clone() else {
                            return self.unexpected("表明の名前");
                        };
                        let span = self.bump().span;
                        CheckTarget::Inductive(Ident { text, span })
                    }
                    Tok::Ident(text) => {
                        let span = self.bump().span;
                        CheckTarget::Name(Ident { text, span })
                    }
                    Tok::Kw(Kw::Deadlock) => CheckTarget::Deadlock(self.bump().span),
                    Tok::LBrace => CheckTarget::Block(self.parse_block()?),
                    _ => return self.unexpected("表明の名前・`deadlock`・`{`"),
                };
                let scope = self.parse_opt_scope()?;
                let objective = self.parse_opt_objective()?;
                DeclKind::Check(CheckDecl {
                    target,
                    scope,
                    objective,
                })
            }
            Tok::Kw(Kw::Run) => {
                self.bump();
                let name = match self.peek().clone() {
                    Tok::Ident(text) => {
                        let span = self.bump().span;
                        Some(Ident { text, span })
                    }
                    _ => None,
                };
                let body = if self.at(&Tok::LBrace) {
                    Some(self.parse_block()?)
                } else {
                    None
                };
                let scope = self.parse_opt_scope()?;
                let objective = self.parse_opt_objective()?;
                DeclKind::Run(RunDecl {
                    name,
                    body,
                    scope,
                    objective,
                })
            }
            Tok::Kw(Kw::Test) => {
                self.bump();
                if self.at_ident_text("suite") {
                    DeclKind::TestSuite(self.parse_test_suite()?)
                } else {
                    DeclKind::TestExpect(self.parse_test_expect()?)
                }
            }
            Tok::Kw(Kw::Example) => {
                self.bump();
                DeclKind::Example(self.parse_example()?)
            }
            Tok::Kw(Kw::Option) => {
                self.bump();
                let name = self.expect_name("オプションの名前")?;
                let value = if self.eat(&Tok::Eq) {
                    match self.peek().clone() {
                        Tok::Ident(text) => {
                            let span = self.bump().span;
                            Some(OptionValue::Name(Ident { text, span }))
                        }
                        Tok::Int(n) => {
                            let span = self.bump().span;
                            Some(OptionValue::Int(n, span))
                        }
                        _ => return self.unexpected("名前か整数"),
                    }
                } else {
                    None
                };
                DeclKind::Option(OptionDecl { name, value })
            }
            _ => {
                // `check 名前 { … }`・`run 名前 { … }` と書いたとき（コマンドは名前のあとで終わり、`{` が宣言の頭に来る）
                let after_command_name = matches!(self.peek(), Tok::LBrace)
                    && self.pos >= 2
                    && matches!(self.toks[self.pos - 1].kind, Tok::Ident(_))
                    && matches!(self.toks[self.pos - 2].kind, Tok::Kw(Kw::Check | Kw::Run));
                if after_command_name {
                    let d = Diagnostic::error(
                        codes::UNEXPECTED_TOKEN,
                        self.span(),
                        "`check`・`run` に渡せるのは、名前か `{ 式 }` のどちらか 1 つだけです（`check 名前 { … }` とは書けません）".to_string(),
                        "`check`/`run` takes either a name or `{ expr }`, not both".to_string(),
                    )
                    .with_expected("宣言")
                    .with_found("{".to_string());
                    return self.fail(d);
                }
                return self.unexpected(
                    "宣言（`sig` `enum` `init` `invariant` `pred` `fun` `let` `action` `assert` `check` `run` `test` `example` `option` `inst` `module` `open`）",
                );
            }
        };
        let end = self.prev_end();
        Ok(Decl {
            kind,
            span: Span::new(start, end),
            private,
            imported: false,
        })
    }

    fn parse_invariant_rest(&mut self) -> R<DeclKind> {
        let name = match self.peek().clone() {
            Tok::Ident(text) => {
                let span = self.bump().span;
                Some(Ident { text, span })
            }
            _ => None,
        };
        let body = self.parse_block()?;
        Ok(DeclKind::Invariant { name, body })
    }

    fn parse_sig(&mut self) -> R<SigDecl> {
        let is_var = self.eat_kw(Kw::Var);
        let is_abstract = self.eat_kw(Kw::Abstract);
        let mult = match self.peek() {
            Tok::Kw(Kw::One) => Some(SigMult::One),
            Tok::Kw(Kw::Lone) => Some(SigMult::Lone),
            Tok::Kw(Kw::Some) => Some(SigMult::Some),
            _ => None,
        };
        if mult.is_some() {
            self.bump();
        }
        self.expect_kw(Kw::Sig)?;
        let names = self.name_list("sigの名前")?;
        for n in &names {
            self.warn_capitalized(n, "sig");
        }
        let parent = if self.at_kw(Kw::Extends) || self.at_kw(Kw::In) {
            let kind = if self.at_kw(Kw::Extends) {
                ParentKind::Extends
            } else {
                ParentKind::In
            };
            self.bump();
            let name = self.expect_ref("親 sigの名前")?;
            let mut more = Vec::new();
            while self.at(&Tok::Plus) {
                let plus = self.bump().span;
                let n = self.expect_ref("親 sigの名前")?;
                if kind == ParentKind::Extends {
                    let d = Diagnostic::error(
                        codes::UNEXPECTED_TOKEN,
                        plus,
                        "`extends` に書ける親は 1 つだけです。複数の親の和の部分集合にするには `in A + B` と書いてください",
                        "`extends` takes exactly one parent; use `in A + B` for a subset of a union",
                    )
                    .with_fix(plus.to(n.span), "", "`+ …` を消す");
                    self.push(d);
                } else {
                    more.push(n);
                }
            }
            Some(SigParent { kind, name, more })
        } else {
            None
        };
        self.expect(&Tok::LBrace, "`{`")?;
        let mut fields = Vec::new();
        loop {
            if self.at(&Tok::RBrace) {
                break;
            }
            let fstart = self.span().start;
            let is_var = self.eat_kw(Kw::Var);
            let disj = self.eat_kw(Kw::Disj);
            let names = self.name_list("フィールド名")?;
            self.expect(&Tok::Colon, "`:`")?;
            let ty_disj = self.eat_kw(Kw::Disj);
            let mult = self.parse_decl_mult();
            let seq = mult.is_none() && self.eat_kw(Kw::Seq);
            let saved = std::mem::replace(&mut self.allow_arrow_mult, true);
            let ty = self.parse_l9();
            self.allow_arrow_mult = saved;
            let ty = ty?;
            fields.push(Field {
                is_var,
                disj,
                names,
                ty_disj,
                mult,
                seq,
                ty,
                span: Span::new(fstart, self.prev_end()),
            });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RBrace, "`,` か `}`")?;
        Ok(SigDecl {
            is_var,
            is_abstract,
            mult,
            names,
            parent,
            fields,
            force_exact: false,
            order_ord: false,
        })
    }

    fn parse_enum(&mut self) -> R<EnumDecl> {
        self.bump();
        let name = self.expect_name("enum の名前")?;
        self.warn_capitalized(&name, "enum");
        self.expect(&Tok::LBrace, "`{`")?;
        let mut variants = Vec::new();
        loop {
            if self.at(&Tok::RBrace) {
                break;
            }
            variants.push(self.expect_name("値の名前")?);
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RBrace, "`,` か `}`")?;
        Ok(EnumDecl { name, variants })
    }

    fn parse_opt_params(&mut self) -> R<Vec<VarDecl>> {
        let mut params = Vec::new();
        if self.eat(&Tok::LBracket) {
            if !self.at(&Tok::RBracket) {
                params = self.parse_var_decls()?;
            }
            self.expect(&Tok::RBracket, "`]`")?;
        }
        Ok(params)
    }

    fn parse_decl_mult(&mut self) -> Option<DeclMult> {
        let m = match self.peek() {
            Tok::Kw(Kw::One) => DeclMult::One,
            Tok::Kw(Kw::Lone) => DeclMult::Lone,
            Tok::Kw(Kw::Some) => DeclMult::Some,
            Tok::Kw(Kw::Set) => DeclMult::Set,
            _ => return None,
        };
        self.bump();
        Some(m)
    }

    /// `[disj] a, b: [mult] expr {, ...}`
    fn parse_var_decls(&mut self) -> R<Vec<VarDecl>> {
        let mut v = Vec::new();
        loop {
            let start = self.span().start;
            let disj = self.eat_kw(Kw::Disj);
            let names = self.name_list("変数名")?;
            self.expect(&Tok::Colon, "`:`")?;
            let mult = self.parse_decl_mult();
            let seq = mult.is_none() && self.eat_kw(Kw::Seq);
            let saved = std::mem::replace(&mut self.allow_arrow_mult, false);
            let ty = self.parse_l9();
            self.allow_arrow_mult = saved;
            let ty = ty?;
            v.push(VarDecl {
                disj,
                names,
                mult,
                seq,
                ty,
                span: Span::new(start, self.prev_end()),
            });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        Ok(v)
    }

    fn parse_block(&mut self) -> R<Block> {
        let open = self.expect(&Tok::LBrace, "`{`")?;
        let exprs = self.parse_formulas()?;
        let close = self.expect(&Tok::RBrace, "`}`")?;
        Ok(Block {
            exprs,
            span: open.to(close),
        })
    }

    /// `}` の手前まで、並べた式を読む。
    fn parse_formulas(&mut self) -> R<Vec<Expr>> {
        let mut v = Vec::new();
        loop {
            if self.at(&Tok::RBrace) {
                break;
            }
            if self.at_eof() || is_hard_sync(self.peek()) {
                return self.unexpected("`}`");
            }
            v.push(self.parse_expr()?);
        }
        Ok(v)
    }

    fn parse_opt_scope(&mut self) -> R<Option<Scope>> {
        if !self.at_kw(Kw::For) {
            return Ok(None);
        }
        let start = self.bump().span;
        let mut default = None;
        let mut items = Vec::new();
        let mut inst: Option<Ident> = None;
        // `for unbounded steps`・`for inst 名前`（数なし）
        if self.at_unbounded_steps() || self.at_inst_clause() {
            self.parse_scope_item(&mut items, &mut inst)?;
            while self.eat(&Tok::Comma) || self.eat_kw(Kw::But) {
                self.parse_scope_item(&mut items, &mut inst)?;
            }
            return Ok(Some(Scope {
                default,
                items,
                inst,
                span: start.to(Span::new(self.prev_end(), self.prev_end())),
            }));
        }
        let exactly = self.eat_kw(Kw::Exactly);
        let (count, count_span) = match self.peek() {
            Tok::Int(n) => {
                let n = *n;
                (n, self.bump().span)
            }
            _ => return self.unexpected("整数"),
        };
        if self.at_type_scope_target() {
            items.push(self.finish_type_scope(exactly, count, count_span)?);
            while self.eat(&Tok::Comma) {
                self.parse_scope_item(&mut items, &mut inst)?;
            }
        } else if exactly {
            return self.unexpected("sig名・`steps`・`bits`・`seq`");
        } else {
            default = Some((count, count_span));
            if self.eat_kw(Kw::But) || self.eat(&Tok::Comma) {
                self.parse_scope_item(&mut items, &mut inst)?;
                while self.eat(&Tok::Comma) {
                    self.parse_scope_item(&mut items, &mut inst)?;
                }
            }
        }
        Ok(Some(Scope {
            default,
            items,
            inst,
            span: start.to(Span::new(self.prev_end(), self.prev_end())),
        }))
    }

    /// 目的の先頭か（`minimize`・`maximize` のあとに、目的の式の始まりが続く。Round 26）。
    /// `minimize`・`maximize` は予約語にしないので、sig の名前（`for 3 minimize`）と区別する。
    fn at_objective_start(&self) -> bool {
        if !matches!(self.peek(), Tok::Ident(w) if w == "minimize" || w == "maximize") {
            return false;
        }
        match self.peek_at(1) {
            // 次の宣言（`inst 名前 { … }`）の頭は、目的の式ではない
            Tok::Ident(w) if w == "inst" => {
                !(matches!(self.peek_at(2), Tok::Ident(_))
                    && matches!(self.peek_at(3), Tok::LBrace))
            }
            Tok::Ident(_) | Tok::Int(_) | Tok::Hash | Tok::LParen | Tok::Minus => true,
            Tok::Kw(k) => matches!(
                k,
                Kw::Sum
                    | Kw::Int
                    | Kw::String
                    | Kw::Univ
                    | Kw::None
                    | Kw::Iden
                    | Kw::Some
                    | Kw::No
                    | Kw::All
                    | Kw::Not
                    | Kw::Always
                    | Kw::Eventually
                    | Kw::After
                    | Kw::Before
                    | Kw::Once
                    | Kw::Historically
            ),
            _ => false,
        }
    }

    /// コマンドの末尾の `minimize 目的, …`・`maximize 目的, …`（Round 26）。
    fn parse_opt_objective(&mut self) -> R<Option<Objective>> {
        if !self.at_objective_start() {
            return Ok(None);
        }
        let start = self.span();
        let items = self.parse_objective_items(false)?;
        let end = items.last().map_or(start, |i| i.span);
        Ok(Some(Objective {
            items,
            span: start.to(end),
        }))
    }

    /// 目的の項目の並び（`,` 区切り）。先頭の `minimize`・`maximize` は、`default_max` を決める。
    /// 項目の前に `minimize`・`maximize` を書くと、そこから向きが変わる。
    fn parse_objective_items(&mut self, mut maximize: bool) -> R<Vec<ObjectiveItem>> {
        let mut items = Vec::new();
        loop {
            // 向きの語（あとに式が続くときだけ。`minimize` という名前の式はそのまま）
            while matches!(self.peek(), Tok::Ident(w) if w == "minimize" || w == "maximize")
                && !matches!(
                    self.peek_at(1),
                    Tok::Comma | Tok::Eof | Tok::Dot | Tok::LBracket | Tok::Eq | Tok::Plus
                )
            {
                maximize = self.at_ident_text("maximize");
                self.bump();
            }
            let expr = self.parse_expr()?;
            let span = expr.span;
            items.push(ObjectiveItem {
                maximize,
                expr,
                span,
            });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        Ok(items)
    }

    /// `inst 名前`（スコープの中の部分インスタンスの指定。`inst` は予約語にしないので、次が名前のときだけ。Round 26）。
    fn at_inst_clause(&self) -> bool {
        self.at_ident_text("inst") && matches!(self.peek_at(1), Tok::Ident(_))
    }

    /// スコープの 1 項目（`3 Order`・`5 steps`・`inst 名前`）。`inst` は 1 つだけ。
    fn parse_scope_item(&mut self, items: &mut Vec<TypeScope>, inst: &mut Option<Ident>) -> R<()> {
        if self.at_inst_clause() {
            let kw = self.bump().span;
            let name = self.expect_name("inst の名前")?;
            if inst.is_some() {
                let d = Diagnostic::error(
                    codes::UNEXPECTED_TOKEN,
                    kw.to(name.span),
                    "`inst` はスコープに 1 つだけ書けます",
                    "only one `inst` can be given in a scope",
                );
                self.push(d);
            } else {
                *inst = Some(name);
            }
            return Ok(());
        }
        items.push(self.parse_type_scope()?);
        Ok(())
    }

    /// 数のあとに型（名前・steps・bits）が続くか。`for 3 is sat` の `is` は型ではない。
    fn at_type_scope_target(&self) -> bool {
        match self.peek() {
            Tok::Kw(Kw::Steps | Kw::Bits | Kw::Seq | Kw::Int) => true,
            Tok::Ident(s) => {
                // 次の宣言（`inst 名前 { … }`。Round 26）の頭は、sig 名として読まない
                let next_inst_decl = s == "inst"
                    && matches!(self.peek_at(1), Tok::Ident(_))
                    && matches!(self.peek_at(2), Tok::LBrace);
                !next_inst_decl
                    && !self.at_objective_start()
                    && !(s == "is"
                        && matches!(self.peek_at(1), Tok::Ident(w) if matches!(w.as_str(), "sat" | "unsat" | "theorem" | "checked")))
            }
            _ => false,
        }
    }

    /// `unbounded steps`（`unbounded` は予約語にしない。`steps` が続くときだけ読む）。
    fn at_unbounded_steps(&self) -> bool {
        matches!(self.peek(), Tok::Ident(w) if w == "unbounded")
            && matches!(self.peek_at(1), Tok::Kw(Kw::Steps))
    }

    fn parse_unbounded_steps(&mut self) -> TypeScope {
        let first = self.bump().span;
        self.bump();
        TypeScope {
            exactly: false,
            count: 0,
            target: ScopeTarget::UnboundedSteps,
            span: first.to(Span::new(self.prev_end(), self.prev_end())),
        }
    }

    fn parse_type_scope(&mut self) -> R<TypeScope> {
        if self.at_unbounded_steps() {
            return Ok(self.parse_unbounded_steps());
        }
        let exactly = self.eat_kw(Kw::Exactly);
        let (count, span) = match self.peek() {
            Tok::Int(n) => {
                let n = *n;
                (n, self.bump().span)
            }
            _ => return self.unexpected("整数"),
        };
        if !self.at_type_scope_target() {
            return self.unexpected("sig名・`steps`・`bits`・`seq`");
        }
        self.finish_type_scope(exactly, count, span)
    }

    fn finish_type_scope(&mut self, exactly: bool, count: i64, count_span: Span) -> R<TypeScope> {
        let target = match self.peek().clone() {
            Tok::Kw(Kw::Steps) => {
                self.bump();
                ScopeTarget::Steps
            }
            Tok::Kw(Kw::Bits) => {
                self.bump();
                ScopeTarget::Bits
            }
            Tok::Kw(Kw::Seq) => {
                self.bump();
                ScopeTarget::Seq
            }
            Tok::Kw(Kw::Int) => {
                let span = self.bump().span;
                ScopeTarget::Sig(Ident {
                    text: "Int".into(),
                    span,
                })
            }
            Tok::Ident(text) => {
                let span = self.bump().span;
                ScopeTarget::Sig(Ident { text, span })
            }
            _ => return self.unexpected("sig名・`steps`・`bits`・`seq`"),
        };
        Ok(TypeScope {
            exactly,
            count,
            target,
            span: count_span.to(Span::new(self.prev_end(), self.prev_end())),
        })
    }

    fn parse_test_expect(&mut self) -> R<TestExpectDecl> {
        self.expect_kw(Kw::Expect)?;
        self.expect(&Tok::LBrace, "`{`")?;
        let mut cases = Vec::new();
        loop {
            if self.at(&Tok::RBrace) {
                break;
            }
            if self.at_eof() || is_hard_sync(self.peek()) {
                return self.unexpected("`}`");
            }
            let start = self.span().start;
            let name = self.expect_name("テストの名前")?;
            self.expect(&Tok::Colon, "`:`")?;
            let body = self.parse_block()?;
            let scope = self.parse_opt_scope()?;
            self.expect_word("is")?;
            let expect = match self.peek() {
                Tok::Ident(w) if w == "sat" => Expectation::Sat,
                Tok::Ident(w) if w == "unsat" => Expectation::Unsat,
                // `checked` は `theorem` の別名（Round 19。有界の検査であることを名前で伝える）
                Tok::Ident(w) if w == "theorem" || w == "checked" => Expectation::Theorem,
                _ => return self.unexpected("`sat` `unsat` `theorem` `checked` のどれか"),
            };
            self.bump();
            cases.push(TestCase {
                name,
                body,
                scope,
                expect,
                span: Span::new(start, self.prev_end()),
            });
        }
        self.expect(&Tok::RBrace, "`}`")?;
        Ok(TestExpectDecl { cases })
    }

    /// `[ラベル:] P is sufficient for Q [for スコープ]`（`assert` の次から。Round 19）。
    fn parse_rel_assert(&mut self) -> R<RelAssertDecl> {
        let label = if matches!(self.peek(), Tok::Ident(_)) && matches!(self.peek_at(1), Tok::Colon)
        {
            let l = self.expect_name("表明の名前")?;
            self.bump();
            Some(l)
        } else {
            None
        };
        let p = self.parse_expr()?;
        self.expect_word("is")?;
        let relation = match self.peek() {
            Tok::Ident(w) if w == "sufficient" => Relation::Sufficient,
            Tok::Ident(w) if w == "necessary" => Relation::Necessary,
            Tok::Ident(w) if w == "consistent" => Relation::Consistent,
            Tok::Ident(w) if w == "inconsistent" => Relation::Inconsistent,
            _ => {
                return self.unexpected(
                    "`sufficient for` `necessary for` `consistent with` `inconsistent with` のどれか",
                );
            }
        };
        self.bump();
        if matches!(relation, Relation::Sufficient | Relation::Necessary) {
            self.expect_kw(Kw::For)?;
        } else {
            self.expect_word("with")?;
        }
        let q = self.parse_expr()?;
        let scope = self.parse_opt_scope()?;
        Ok(RelAssertDecl {
            label,
            p,
            relation,
            q,
            scope,
        })
    }

    /// `suite for 述語 { … }`（`test` の次から。Round 19）。
    fn parse_test_suite(&mut self) -> R<TestSuiteDecl> {
        self.expect_word("suite")?;
        self.expect_kw(Kw::For)?;
        let pred = self.expect_ref("述語の名前")?;
        self.expect(&Tok::LBrace, "`{`")?;
        let mut items = Vec::new();
        loop {
            if self.at(&Tok::RBrace) {
                break;
            }
            if !matches!(self.peek(), Tok::Kw(Kw::Example | Kw::Assert | Kw::Test)) {
                return self.unexpected("`example`・`assert`・`test expect`・`}`");
            }
            let d = self.parse_decl()?;
            if matches!(d.kind, DeclKind::Assert { .. } | DeclKind::TestSuite(_)) {
                // 旧形の `assert 名前 { … }` と入れ子の suite は置けない
                let d2 = Diagnostic::error(
                    codes::UNEXPECTED_TOKEN,
                    d.span,
                    "`test suite` の中に置けるのは `example`・`assert P is … Q`・`test expect` です",
                    "only `example`, `assert P is … Q` and `test expect` can appear in a `test suite`",
                );
                self.push(d2);
                continue;
            }
            items.push(d);
        }
        self.expect(&Tok::RBrace, "`}`")?;
        Ok(TestSuiteDecl { pred, items })
    }

    /// `名前 { 行... }`（`inst` の次から。Round 26）。
    fn parse_inst(&mut self) -> R<InstDecl> {
        let name = self.expect_name("inst の名前")?;
        self.expect(&Tok::LBrace, "`{`")?;
        let mut items = Vec::new();
        loop {
            if self.at(&Tok::RBrace) {
                break;
            }
            if self.at_eof() || is_hard_sync(self.peek()) {
                return self.unexpected("`}`");
            }
            let start = self.span().start;
            let n = self.expect_name("sig かフィールドの名前")?;
            let op = match self.peek() {
                Tok::Eq => InstOp::Exact,
                Tok::Kw(Kw::In) => InstOp::Upper,
                Tok::Ident(w) if w == "ni" => InstOp::Lower,
                _ => return self.unexpected("`=` `in` `ni` のどれか"),
            };
            self.bump();
            let value = self.parse_l9()?;
            items.push(InstItem {
                name: n,
                op,
                value,
                span: Span::new(start, self.prev_end()),
            });
        }
        self.expect(&Tok::RBrace, "`}`")?;
        Ok(InstDecl { name, items })
    }

    fn parse_example(&mut self) -> R<ExampleDecl> {
        let name = self.expect_name("example の名前")?;
        self.expect_word("is")?;
        let body = self.parse_block()?;
        self.expect_kw(Kw::For)?;
        self.expect(&Tok::LBrace, "`{`")?;
        let mut assignments = Vec::new();
        loop {
            if self.at(&Tok::RBrace) {
                break;
            }
            if self.at_eof() || is_hard_sync(self.peek()) {
                return self.unexpected("`}`");
            }
            let start = self.span().start;
            let name = self.expect_name("sig かフィールドの名前")?;
            self.expect(&Tok::Eq, "`=`")?;
            let value = self.parse_l9()?;
            assignments.push(Assignment {
                name,
                value,
                span: Span::new(start, self.prev_end()),
            });
        }
        self.expect(&Tok::RBrace, "`}`")?;
        Ok(ExampleDecl {
            name,
            body,
            assignments,
        })
    }

    // ---- 式（論理式の側、優先順位 18〜12） ----

    /// 再帰の深さを数えて `f` を呼ぶ。深すぎたら E0201。
    fn nested<T>(&mut self, cost: usize, f: fn(&mut Parser) -> R<T>) -> R<T> {
        if self.depth + cost > MAX_DEPTH {
            let d = Diagnostic::error(
                codes::UNEXPECTED_TOKEN,
                self.span(),
                "式の入れ子が深すぎます",
                "expression is nested too deeply",
            );
            return self.fail(d);
        }
        self.depth += cost;
        let r = f(self);
        self.depth -= cost;
        r
    }

    fn parse_expr(&mut self) -> R<Expr> {
        self.nested(PAREN_COST, Parser::parse_or)
    }

    /// 左結合の鎖（`a + b + c`・`a.b.c`・`a and b and c`）の長さを数える。鎖は繰り返しで読むので再帰の深さには
    /// 数えられないが、左に深い AST になり、あとの段（型検査・翻訳・書き出し）が再帰で読むため、
    /// 入れ子と同じ上限（`MAX_CHAIN` と現在の深さの合計）を課す。
    fn chain_step(&mut self, n: &mut usize) -> R<()> {
        *n += 1;
        if self.depth + *n > MAX_CHAIN {
            let d = Diagnostic::error(
                codes::UNEXPECTED_TOKEN,
                self.span(),
                "式の鎖が長すぎます（演算子をつなげすぎです。括弧で分けるか、述語に分けてください）",
                "expression chain is too long (split it with parentheses or into predicates)",
            );
            return self.fail(d);
        }
        Ok(())
    }

    fn bin(&self, op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
        let span = lhs.span.to(rhs.span);
        expr(
            ExprKind::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            },
            span,
        )
    }

    fn at_or(&self) -> bool {
        matches!(self.peek(), Tok::Kw(Kw::Or) | Tok::OrOr)
    }
    fn at_and(&self) -> bool {
        matches!(self.peek(), Tok::Kw(Kw::And) | Tok::AndAnd)
    }
    fn at_implies(&self) -> bool {
        matches!(self.peek(), Tok::Kw(Kw::Implies) | Tok::FatArrow)
    }
    fn at_iff(&self) -> bool {
        matches!(self.peek(), Tok::Kw(Kw::Iff) | Tok::IffArrow)
    }

    fn parse_or(&mut self) -> R<Expr> {
        let mut lhs = self.parse_iff()?;
        let mut chain = 0;
        while self.at_or() {
            self.chain_step(&mut chain)?;
            self.bump();
            let rhs = self.parse_iff()?;
            let bare_and =
                |e: &Expr| !e.paren && matches!(e.kind, ExprKind::Binary { op: BinOp::And, .. });
            let mixed = bare_and(&lhs) || bare_and(&rhs);
            lhs = self.bin(BinOp::Or, lhs, rhs);
            if mixed {
                let d = Diagnostic::warning(
                    codes::MIXED_AND_OR,
                    lhs.span,
                    "`and` と `or` を括弧なしで混ぜています。意図どおりか括弧で確かめてください",
                    "`and` and `or` are mixed without parentheses; add parentheses to make the grouping explicit",
                );
                self.push(d);
            }
        }
        Ok(lhs)
    }

    fn parse_iff(&mut self) -> R<Expr> {
        let mut lhs = self.parse_implies()?;
        let mut chain = 0;
        while self.at_iff() {
            self.chain_step(&mut chain)?;
            self.bump();
            let rhs = self.parse_implies()?;
            lhs = self.bin(BinOp::Iff, lhs, rhs);
        }
        Ok(lhs)
    }

    fn parse_implies(&mut self) -> R<Expr> {
        self.nested(1, Parser::parse_implies_inner)
    }

    fn parse_implies_inner(&mut self) -> R<Expr> {
        let lhs = self.parse_and()?;
        if !self.at_implies() {
            return Ok(lhs);
        }
        self.bump();
        let rhs = self.parse_implies()?;
        if self.eat_kw(Kw::Else) {
            let els = self.parse_implies()?;
            let span = lhs.span.to(els.span);
            Ok(expr(
                ExprKind::IfElse {
                    cond: Box::new(lhs),
                    then: Box::new(rhs),
                    else_: Box::new(els),
                },
                span,
            ))
        } else {
            Ok(self.bin(BinOp::Implies, lhs, rhs))
        }
    }

    fn parse_and(&mut self) -> R<Expr> {
        let mut lhs = self.parse_seq()?;
        let mut chain = 0;
        while self.at_and() {
            self.chain_step(&mut chain)?;
            self.bump();
            let rhs = self.parse_seq()?;
            lhs = self.bin(BinOp::And, lhs, rhs);
        }
        Ok(lhs)
    }

    /// 連接 `a ; b`（右結合。`until` などより弱く、`and` より強い）。鎖は繰り返しで読む（深い再帰にしない）。
    fn parse_seq(&mut self) -> R<Expr> {
        let mut parts = vec![self.parse_until()?];
        let mut chain = 0;
        while matches!(self.peek(), Tok::Semi) {
            self.chain_step(&mut chain)?;
            self.bump();
            parts.push(self.parse_until()?);
        }
        let mut acc = parts.pop().expect("1 つはある");
        while let Some(lhs) = parts.pop() {
            acc = self.bin(BinOp::Seq, lhs, acc);
        }
        Ok(acc)
    }

    fn parse_until(&mut self) -> R<Expr> {
        self.nested(1, Parser::parse_until_inner)
    }

    fn parse_until_inner(&mut self) -> R<Expr> {
        let lhs = self.parse_l12()?;
        let op = match self.peek() {
            Tok::Kw(Kw::Until) => BinOp::Until,
            Tok::Kw(Kw::Releases) => BinOp::Releases,
            Tok::Kw(Kw::Since) => BinOp::Since,
            Tok::Kw(Kw::Triggered) => BinOp::Triggered,
            _ => return Ok(lhs),
        };
        self.bump();
        let rhs = self.parse_until()?;
        Ok(self.bin(op, lhs, rhs))
    }

    fn parse_l12(&mut self) -> R<Expr> {
        self.nested(1, Parser::parse_l12_inner)
    }

    fn parse_l12_inner(&mut self) -> R<Expr> {
        let op = match self.peek() {
            Tok::Bang | Tok::Kw(Kw::Not) => UnOp::Not,
            Tok::Kw(Kw::Always) => UnOp::Always,
            Tok::Kw(Kw::Eventually) => UnOp::Eventually,
            Tok::Kw(Kw::After) => UnOp::After,
            Tok::Kw(Kw::Before) => UnOp::Before,
            Tok::Kw(Kw::Once) => UnOp::Once,
            Tok::Kw(Kw::Historically) => UnOp::Historically,
            _ => return self.parse_l11(),
        };
        let start = self.bump().span;
        let operand = self.parse_l12()?;
        let span = start.to(operand.span);
        Ok(expr(
            ExprKind::Unary {
                op,
                expr: Box::new(operand),
            },
            span,
        ))
    }

    // ---- 式（11〜3） ----

    fn parse_l11(&mut self) -> R<Expr> {
        let mult = match self.peek() {
            Tok::Kw(Kw::No) => Some(Mult::No),
            Tok::Kw(Kw::Some) => Some(Mult::Some),
            Tok::Kw(Kw::Lone) => Some(Mult::Lone),
            Tok::Kw(Kw::One) => Some(Mult::One),
            _ => None,
        };
        if let Some(mult) = mult
            && self.quant_kind().is_none()
        {
            let start = self.bump().span;
            let operand = self.parse_l10()?;
            let span = start.to(operand.span);
            return Ok(expr(
                ExprKind::Mult {
                    mult,
                    expr: Box::new(operand),
                },
                span,
            ));
        }
        let lhs = self.parse_l10()?;
        // Alloy の否定の比較: `x !in y`・`x not in y`・`x not = y`・`x !< y` など（`not (x in y)` と同じ意味。
        // 木は専用の演算子 `NotIn` など。`not =` は `!=`）。
        // `!` か `not` のすぐ後ろに比較演算子（`!=` を除く）があるときだけ読む。木を `not (x in y)` にしないのは、
        // 中の比較の範囲が `!` をまたぎ、範囲で書き換える道具（変異・メタモルフィックテスト）が `!` を落とすため
        let negated = self.negated_cmp_here();
        if negated {
            self.bump();
        }
        let Some(op) = self.cmp_op() else {
            return Ok(lhs);
        };
        self.bump();
        let op = if negated {
            match op {
                BinOp::In => BinOp::NotIn,
                BinOp::Eq => BinOp::Neq,
                BinOp::Lt => BinOp::NotLt,
                BinOp::Gt => BinOp::NotGt,
                BinOp::Le => BinOp::NotLe,
                _ => BinOp::NotGe,
            }
        } else {
            op
        };
        let rhs = self.parse_l10()?;
        let e = self.bin(op, lhs, rhs);
        if self.cmp_op().is_some() || self.negated_cmp_here() {
            let (found_ja, found_en) = self.found_text();
            let d = Diagnostic::error(
                codes::UNEXPECTED_TOKEN,
                self.span(),
                format!("比較演算子は続けて書けません（{found_ja}）。括弧で区切ってください"),
                format!("comparison operators cannot be chained ({found_en}); add parentheses"),
            )
            .with_expected("括弧で区切った式")
            .with_found(found_en);
            return self.fail(d);
        }
        Ok(e)
    }

    fn cmp_op(&self) -> Option<BinOp> {
        Self::cmp_op_of(self.peek())
    }

    /// `!` か `not` の次が、否定できる比較演算子（`in`・`=`・`<`・`>`・`<=`・`>=`）か。
    fn negated_cmp_here(&self) -> bool {
        matches!(self.peek(), Tok::Bang | Tok::Kw(Kw::Not))
            && matches!(Self::cmp_op_of(self.peek_at(1)), Some(op) if op != BinOp::Neq)
    }

    fn cmp_op_of(t: &Tok) -> Option<BinOp> {
        Some(match t {
            Tok::Kw(Kw::In) => BinOp::In,
            Tok::Eq => BinOp::Eq,
            Tok::Neq => BinOp::Neq,
            Tok::Lt => BinOp::Lt,
            Tok::Gt => BinOp::Gt,
            Tok::Le => BinOp::Le,
            Tok::Ge => BinOp::Ge,
            _ => return None,
        })
    }

    fn parse_l10(&mut self) -> R<Expr> {
        self.nested(1, Parser::parse_l10_inner)
    }

    fn parse_l10_inner(&mut self) -> R<Expr> {
        if self.at(&Tok::Hash) {
            let start = self.bump().span;
            let operand = self.parse_l10()?;
            let span = start.to(operand.span);
            return Ok(expr(
                ExprKind::Unary {
                    op: UnOp::Card,
                    expr: Box::new(operand),
                },
                span,
            ));
        }
        self.parse_l9()
    }

    /// 左結合の二項演算 1 段。
    fn left_assoc(
        &mut self,
        next: fn(&mut Parser) -> R<Expr>,
        op_of: fn(&Tok) -> Option<BinOp>,
    ) -> R<Expr> {
        let mut lhs = next(self)?;
        let mut chain = 0;
        while let Some(op) = op_of(self.peek()) {
            self.chain_step(&mut chain)?;
            self.bump();
            let rhs = next(self)?;
            lhs = self.bin(op, lhs, rhs);
        }
        Ok(lhs)
    }

    fn parse_l9(&mut self) -> R<Expr> {
        self.left_assoc(Parser::parse_l8, |t| match t {
            Tok::Plus => Some(BinOp::Union),
            Tok::Minus => Some(BinOp::Diff),
            _ => None,
        })
    }

    fn parse_l8(&mut self) -> R<Expr> {
        self.left_assoc(Parser::parse_l7, |t| match t {
            Tok::PlusPlus => Some(BinOp::Override),
            _ => None,
        })
    }

    fn parse_l7(&mut self) -> R<Expr> {
        self.left_assoc(Parser::parse_l6, |t| match t {
            Tok::Amp => Some(BinOp::Inter),
            _ => None,
        })
    }

    fn arrow_mult_here(&self) -> Option<ArrowMult> {
        match self.peek() {
            Tok::Kw(Kw::One) => Some(ArrowMult::One),
            Tok::Kw(Kw::Lone) => Some(ArrowMult::Lone),
            Tok::Kw(Kw::Some) => Some(ArrowMult::Some),
            _ => None,
        }
    }

    /// 矢印のそばの `set`（`A set -> B`、`A -> set B`）。矢印の多重度は one・lone・some
    /// だけなので E0201 にし、`set` を消す修正案を付けて読み飛ばす。
    fn skip_set_arrow_mult(&mut self, before_arrow: bool) {
        if !matches!(self.peek(), Tok::Kw(Kw::Set))
            || (before_arrow && !matches!(self.peek_at(1), Tok::Arrow))
        {
            return;
        }
        let span = self.span();
        let d = Diagnostic::error(
            codes::UNEXPECTED_TOKEN,
            span,
            "矢印の多重度は `one`・`lone`・`some` だけです。`set` は書かないのと同じ意味なので消してください",
            "arrow multiplicity must be `one`, `lone` or `some`; `set` means no constraint, so omit it",
        )
        .with_fix(span, "", "`set` を消す");
        self.push(d);
        self.bump();
    }

    /// 式の中の矢印多重度（E0202）。記録して読み進める。
    fn arrow_mult_outside_decl(&mut self, m: ArrowMult) {
        let span = self.span();
        let d = Diagnostic::error(
            codes::ARROW_MULT_OUTSIDE_DECL,
            span,
            format!(
                "矢印の多重度 `{}` は、フィールドの型の宣言の中でだけ書けます",
                m.as_str()
            ),
            format!(
                "arrow multiplicity `{}` is only allowed in field type declarations",
                m.as_str()
            ),
        );
        self.push(d);
    }

    /// `->`（右結合、優先順位 6）。
    fn parse_l6(&mut self) -> R<Expr> {
        self.nested(1, Parser::parse_l6_inner)
    }

    fn parse_l6_inner(&mut self) -> R<Expr> {
        let lhs = self.parse_l5()?;
        self.skip_set_arrow_mult(true);
        let mut lhs_mult = None;
        if let Some(m) = self.arrow_mult_here()
            && matches!(self.peek_at(1), Tok::Arrow)
        {
            if !self.allow_arrow_mult {
                self.arrow_mult_outside_decl(m);
            }
            self.bump();
            lhs_mult = Some(m);
        }
        if !self.at(&Tok::Arrow) {
            return Ok(lhs);
        }
        self.bump();
        self.skip_set_arrow_mult(false);
        let mut rhs_mult = None;
        if let Some(m) = self.arrow_mult_here() {
            if !self.allow_arrow_mult {
                self.arrow_mult_outside_decl(m);
            }
            self.bump();
            rhs_mult = Some(m);
        }
        let rhs = self.parse_l6()?;
        let span = lhs.span.to(rhs.span);
        Ok(expr(
            ExprKind::Arrow {
                lhs: Box::new(lhs),
                lhs_mult,
                rhs_mult,
                rhs: Box::new(rhs),
            },
            span,
        ))
    }

    fn parse_l5(&mut self) -> R<Expr> {
        self.left_assoc(Parser::parse_l4, |t| match t {
            Tok::DomRestr => Some(BinOp::DomRestr),
            Tok::RanRestr => Some(BinOp::RanRestr),
            _ => None,
        })
    }

    fn parse_l4(&mut self) -> R<Expr> {
        self.left_assoc(Parser::parse_l3, |t| match t {
            Tok::Join => Some(BinOp::Join),
            _ => None,
        })
    }

    fn parse_l3(&mut self) -> R<Expr> {
        self.nested(1, Parser::parse_l3_inner)
    }

    fn parse_l3_inner(&mut self) -> R<Expr> {
        let op = match self.peek() {
            Tok::Tilde => UnOp::Transpose,
            Tok::Caret => UnOp::Closure,
            Tok::Star => UnOp::ReflClosure,
            _ => return self.parse_postfix(),
        };
        let start = self.bump().span;
        let operand = self.parse_l3()?;
        let span = start.to(operand.span);
        Ok(expr(
            ExprKind::Unary {
                op,
                expr: Box::new(operand),
            },
            span,
        ))
    }

    /// `'`（1）と `.`（2）。
    fn parse_postfix(&mut self) -> R<Expr> {
        let mut e = self.parse_primary()?;
        let mut chain = 0;
        loop {
            if matches!(self.peek(), Tok::Prime | Tok::Dot) {
                self.chain_step(&mut chain)?;
            }
            match self.peek() {
                Tok::Prime => {
                    let p = self.bump().span;
                    let span = e.span.to(p);
                    e = expr(ExprKind::Prime(Box::new(e)), span);
                }
                Tok::Dot => {
                    let dot = self.bump().span;
                    // 名前として E0205 を記録済みの予約語は、`.` の右側でもフィールド名として読む（連鎖の E0201 を出さない）
                    let peeked = match self.peek().clone() {
                        Tok::Kw(k) if self.reported_reserved.iter().any(|w| w == k.as_str()) => {
                            Tok::Ident(k.as_str().to_string())
                        }
                        t => t,
                    };
                    match peeked {
                        Tok::Ident(text) => {
                            let fspan = self.bump().span;
                            let primed = self.at(&Tok::Prime);
                            let end = if primed { self.bump().span } else { fspan };
                            let span = e.span.to(end);
                            e = expr(
                                ExprKind::Field {
                                    base: Box::new(e),
                                    field: Ident { text, span: fspan },
                                    primed,
                                },
                                span,
                            );
                        }
                        _ => {
                            let (found_ja, found_en) = self.found_text();
                            // `q.^succ`・`q.*f`・`q.~f` は、`q >> ^succ` の形を提案する（Round 37）
                            let op = match self.peek() {
                                Tok::Caret | Tok::Star | Tok::Tilde => {
                                    Some((self.span(), self.peek().text()))
                                }
                                _ => None,
                            };
                            // `d.(expr)` は `d >> (expr)` と書く（Round 45。r42-001）
                            let paren = self.at(&Tok::LParen);
                            let mut d = Diagnostic::error(
                                codes::UNEXPECTED_TOKEN,
                                self.span(),
                                format!(
                                    "`.` の右側にはフィールド名しか書けません（{found_ja}がありました）。関係の結合は `>>` です{}",
                                    if op.is_some() {
                                        "。`q.^f` のように閉包・転置をつけるときは `q >> ^f` と書きます"
                                    } else if paren {
                                        "。`d.(expr)` は `d >> (expr)` と書きます"
                                    } else {
                                        ""
                                    }
                                ),
                                format!(
                                    "the right side of `.` must be a field name (found {found_en}); use `>>` for relational join{}",
                                    if op.is_some() {
                                        " (write `q >> ^f` rather than `q.^f` to apply a closure or transpose)"
                                    } else if paren {
                                        " (write `d >> (expr)` rather than `d.(expr)`)"
                                    } else {
                                        ""
                                    }
                                ),
                            )
                            .with_expected("フィールド名")
                            .with_found(found_en);
                            if let Some((opspan, optext)) = op {
                                d = d.with_fix(
                                    dot.to(opspan),
                                    &format!(" >> {optext}"),
                                    &format!("`.{optext}` を ` >> {optext}` に直す"),
                                );
                            } else if paren {
                                d = d.with_fix(dot, " >> ", "`.(` を ` >> (` に直す");
                            }
                            return self.fail(d);
                        }
                    }
                }
                Tok::LBracket => {
                    let d = Diagnostic::error(
                        codes::UNEXPECTED_TOKEN,
                        self.span(),
                        "呼び出せるのは述語・関数の名前だけです（`name[args]` の形）。関係（フィールド）に値を当てて引くときは `k >> r`（`k` は左の集合、`r` は関係。`k.f` も同じ）と書きます。`r[k]` の形は使えません",
                        "only a predicate or function name can be called (`name[args]`); to look up a relation (field), write `k >> r` (or `k.f`), not `r[k]`",
                    )
                    .with_expected("述語・関数の名前")
                    .with_found("`[`");
                    return self.fail(d);
                }
                _ => break,
            }
        }
        Ok(e)
    }

    /// 量化子として読めるなら、その種類（`some` などは `disj` か `名前 :` が続くとき）。
    fn quant_kind(&self) -> Option<Quant> {
        let q = match self.peek() {
            Tok::Kw(Kw::All) => return Some(Quant::All),
            Tok::Kw(Kw::Some) => Quant::Some,
            Tok::Kw(Kw::No) => Quant::No,
            Tok::Kw(Kw::Lone) => Quant::Lone,
            Tok::Kw(Kw::One) => Quant::One,
            Tok::Kw(Kw::Sum) => Quant::Sum,
            _ => return None,
        };
        self.looks_like_decl(1).then_some(q)
    }

    /// `pos + at` から `[disj] 名前 {, 名前} :` が続くか。
    fn looks_like_decl(&self, at: usize) -> bool {
        if matches!(self.peek_at(at), Tok::Kw(Kw::Disj)) {
            return true;
        }
        let mut i = at;
        loop {
            if !matches!(self.peek_at(i), Tok::Ident(_)) {
                return false;
            }
            i += 1;
            match self.peek_at(i) {
                Tok::Comma => i += 1,
                Tok::Colon => return true,
                _ => return false,
            }
        }
    }

    fn parse_primary(&mut self) -> R<Expr> {
        let tok = self.peek().clone();
        let span = self.span();
        match tok {
            Tok::Ident(text) => {
                self.bump();
                if self.at(&Tok::LBracket) {
                    self.bump();
                    let mut args = Vec::new();
                    if !self.at(&Tok::RBracket) {
                        loop {
                            args.push(self.parse_expr()?);
                            if !self.eat(&Tok::Comma) {
                                break;
                            }
                        }
                    }
                    let close = self.expect(&Tok::RBracket, "`,` か `]`")?;
                    Ok(expr(
                        ExprKind::Call {
                            name: Ident { text, span },
                            args,
                        },
                        span.to(close),
                    ))
                } else {
                    Ok(expr(ExprKind::Name(text), span))
                }
            }
            Tok::Kw(k @ (Kw::Int | Kw::String)) => {
                self.bump();
                Ok(expr(ExprKind::Name(k.as_str().to_string()), span))
            }
            Tok::Int(n) => {
                self.bump();
                Ok(expr(ExprKind::Int(n), span))
            }
            Tok::Str(s) => {
                self.bump();
                Ok(expr(ExprKind::Str(s), span))
            }
            Tok::Atom(s) => {
                self.bump();
                Ok(expr(ExprKind::Atom(s), span))
            }
            Tok::Kw(Kw::Univ) => {
                self.bump();
                Ok(expr(ExprKind::Univ, span))
            }
            Tok::Kw(Kw::None) => {
                self.bump();
                Ok(expr(ExprKind::None, span))
            }
            Tok::Kw(Kw::Iden) => {
                self.bump();
                Ok(expr(ExprKind::Iden, span))
            }
            Tok::LParen => {
                self.bump();
                let mut e = self.parse_expr()?;
                let close = self.expect(&Tok::RParen, "`)`")?;
                e.paren = true;
                e.span = span.to(close);
                Ok(e)
            }
            Tok::LBrace => self.parse_brace_expr(),
            Tok::Minus => {
                if let Tok::Int(n) = self.peek_at(1).clone()
                    && self.toks[(self.pos + 1).min(self.toks.len() - 1)]
                        .span
                        .start
                        == span.end
                {
                    self.bump();
                    let isp = self.bump().span;
                    return Ok(expr(ExprKind::Int(-n), span.to(isp)));
                }
                self.unexpected("式")
            }
            Tok::Kw(Kw::Let) => self.parse_let(),
            Tok::Kw(Kw::All | Kw::Some | Kw::No | Kw::Lone | Kw::One | Kw::Sum) => {
                match self.quant_kind() {
                    Some(q) => self.parse_quant(q),
                    None => self.unexpected("式"),
                }
            }
            _ => self.unexpected("式"),
        }
    }

    fn parse_quant(&mut self, quant: Quant) -> R<Expr> {
        let start = self.bump().span;
        let decls = self.parse_var_decls()?;
        self.expect(&Tok::Bar, "`|`")?;
        let body = self.parse_expr()?;
        let span = start.to(body.span);
        Ok(expr(
            ExprKind::Quant {
                quant,
                decls,
                body: Box::new(body),
            },
            span,
        ))
    }

    fn parse_let(&mut self) -> R<Expr> {
        let start = self.bump().span;
        let mut bindings = Vec::new();
        loop {
            let name = self.expect_name("束縛する名前")?;
            self.expect(&Tok::Eq, "`=`")?;
            let value = self.parse_expr()?;
            bindings.push(LetBinding { name, value });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::Bar, "`|`")?;
        let body = self.parse_expr()?;
        let span = start.to(body.span);
        Ok(expr(
            ExprKind::Let {
                bindings,
                body: Box::new(body),
            },
            span,
        ))
    }

    /// 式の位置の `{`: 内包 `{x: A | F}` か、式を並べたブロック。
    fn parse_brace_expr(&mut self) -> R<Expr> {
        let open = self.bump().span;
        if self.looks_like_decl(0) {
            let decls = self.parse_var_decls()?;
            self.expect(&Tok::Bar, "`|`")?;
            let body = self.parse_expr()?;
            let close = self.expect(&Tok::RBrace, "`}`")?;
            return Ok(expr(
                ExprKind::Comprehension {
                    decls,
                    body: Box::new(body),
                },
                open.to(close),
            ));
        }
        let exprs = self.parse_formulas()?;
        let close = self.expect(&Tok::RBrace, "`}`")?;
        Ok(expr(ExprKind::Block(exprs), open.to(close)))
    }
}
