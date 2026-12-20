//! 型検査。AST（`uso800_syntax::ast`）から、名前を解決し型を付けた `Model` を作る。
//!
//! 流れ（宣言ごとに段階を分けるので、宣言の順序によらず前方参照できる）:
//!
//! 1. sig・enum を登録し、継承を解決する
//! 2. 述語・関数・マクロ・表明の名前を登録する
//! 3. フィールドの型を検査する
//! 4. 述語・関数の引数と戻り値の型を決める
//! 5. 述語・関数・マクロの再帰を調べる（E0308）
//! 6. 本体（述語・関数・`init`・`invariant`・`action`・表明・コマンド・テスト・例・オプション）を検査する
//!
//! 診断コードは `uso800_syntax::codes` にまとめてある。警告（E0309、E0410 など）は `model` を妨げない。

mod expr;
mod frame;
mod graph;
mod inst;
mod objective;
mod seq;
pub(crate) use seq::is_seq_op_with_arity as seq_op_with_arity;

use std::collections::{HashMap, HashSet};

use uso800_syntax::ast::{
    self, DeclKind, File, Ident, MacroDecl, ParentKind, ScopeTarget, VarDecl,
};
use uso800_syntax::{Diagnostic, Parsed, Span, codes};

use crate::model::*;

/// 型検査の結果つきで読み込んだもの。
pub struct Loaded {
    pub parsed: Parsed,
    /// エラーがないときだけ `Some`（警告だけなら `Some`）。
    pub model: Option<Model>,
    /// 構文の診断と型の診断を、位置の順に並べたもの。
    pub diagnostics: Vec<Diagnostic>,
}

impl Loaded {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }
}

/// 構文解析のあと、構文エラーがなければ型検査もする。
/// 構文エラーがあるときは、壊れた AST で連鎖的な型エラーを出さないよう型検査をしない。
///
/// `open` したモジュールは、標準ライブラリと、仕様のファイルからの相対パスのファイルから読む（`modules::FsSource`）。
pub fn load(file_name: &str, source: &str) -> Loaded {
    load_with(file_name, source, &crate::modules::FsSource)
}

/// `load` のうち、ユーザーのモジュールの読み方（`src`）を選べるもの（ブラウザは `modules::NoFiles`）。
pub fn load_with(file_name: &str, source: &str, src: &dyn crate::modules::ModuleSource) -> Loaded {
    load_hooked(file_name, source, src, |_| {})
}

/// 外のデータ（JSON）の部分インスタンスを、仕様に足して読む（`--inst-from`。Round 31）。
///
/// `inst_json::inst_text` が JSON から作った `inst` の宣言を、仕様の文の最後に足してから読み、`inst` を書いていない
/// `run`・`check`（`check inductive`・`unbounded steps` を除く）に、その `inst` を付ける（`but inst` を自分で
/// 書いたコマンドはそのまま）。戻り値の文字列は、宣言を足したあとのソース（診断の位置は、この文字列の中）。
pub fn load_with_inst_json(
    file_name: &str,
    source: &str,
    json: &str,
) -> Result<(String, Loaded), String> {
    let decl = crate::inst_json::inst_text(json)?;
    let mut text = String::with_capacity(source.len() + decl.len() + 2);
    text.push_str(source);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&decl);
    let name = crate::inst_json::INST_FROM_NAME;
    let mut loaded = load_hooked(file_name, &text, &crate::modules::FsSource, |file| {
        crate::inst_json::attach_inst(file, name, &[]);
    });
    // 部分インスタンスとスコープが合わない（E0361）コマンドのうち、`--inst-from` が自動で付けたものは、付けずに読み直す
    // （ファイル全体を失敗にしない。注意 E0377 を出す。Round 33）
    let mut skip: Vec<usize> = Vec::new();
    let mut notes: Vec<Diagnostic> = Vec::new();
    // 自動で付けたコマンドの数と、整数の幅に入らない（E0360 がコマンドの位置に出た）コマンド。
    // どのコマンドにも幅が入らないなら、これまでどおり E0360 で失敗にする（Round 37）。入るコマンドが
    // 1 つでもあれば、入らないコマンドにだけ付けない（Round 60。B44）
    let auto_cmds: Vec<Span> = loaded
        .parsed
        .file
        .decls
        .iter()
        .filter(|decl| {
            match &decl.kind {
                ast::DeclKind::Check(c) => c.scope.as_ref(),
                ast::DeclKind::Run(r) => r.scope.as_ref(),
                _ => None,
            }
            .and_then(|s| s.inst.as_ref())
            .is_some_and(|i| i.text == name && i.span == decl.span)
        })
        .map(|decl| decl.span)
        .collect();
    let width_bad: Vec<Span> = auto_cmds
        .iter()
        .copied()
        .filter(|c| {
            loaded.diagnostics.iter().any(|d| {
                d.code == codes::INST_DECL && c.start <= d.span.start && d.span.end <= c.end
            })
        })
        .collect();
    let skip_width = width_bad.len() < auto_cmds.len();
    for d in loaded.diagnostics.iter().filter(|d| {
        d.code == codes::INST_SCOPE
            || (skip_width
                && d.code == codes::INST_DECL
                && width_bad
                    .iter()
                    .any(|c| c.start <= d.span.start && d.span.end <= c.end))
    }) {
        for decl in &loaded.parsed.file.decls {
            let auto = match &decl.kind {
                ast::DeclKind::Check(c) => c.scope.as_ref(),
                ast::DeclKind::Run(r) => r.scope.as_ref(),
                _ => None,
            }
            .and_then(|s| s.inst.as_ref())
            .is_some_and(|i| i.text == name && i.span == decl.span);
            if auto
                && decl.span.start <= d.span.start
                && d.span.end <= decl.span.end
                && !skip.contains(&decl.span.start)
            {
                skip.push(decl.span.start);
                notes.push(Diagnostic::warning(
                    codes::INST_FROM_SKIPPED,
                    decl.span,
                    format!(
                        "このコマンドには、`--inst-from` の部分インスタンスを付けませんでした（スコープが合いません）。{}",
                        d.message
                    ),
                    format!(
                        "the `--inst-from` partial instance was not attached to this command (its scope does not match). {}",
                        d.message_en
                    ),
                ));
            }
        }
    }
    if !skip.is_empty() {
        loaded = load_hooked(file_name, &text, &crate::modules::FsSource, |file| {
            crate::inst_json::attach_inst(file, name, &skip);
        });
        loaded.diagnostics.extend(notes);
        loaded.diagnostics.sort_by_key(|d| d.span.start);
    }
    Ok((text, loaded))
}

fn load_hooked(
    file_name: &str,
    source: &str,
    src: &dyn crate::modules::ModuleSource,
    hook: impl FnOnce(&mut File),
) -> Loaded {
    let mut parsed = uso800_syntax::parse(file_name, source);
    hook(&mut parsed.file);
    let mut diagnostics = parsed.diagnostics.clone();
    let mut resolve_failed = false;
    if !parsed.has_errors() && crate::modules::needs_resolution(&parsed.file) {
        let r = crate::modules::resolve(&parsed.file, file_name, src);
        resolve_failed = r.diagnostics.iter().any(Diagnostic::is_error);
        diagnostics.extend(r.diagnostics);
        parsed.file = r.file;
    }
    if !parsed.has_errors() && !resolve_failed && crate::refine::has_refines(&parsed.file) {
        let r = crate::refine::expand(&parsed.file, file_name, src);
        resolve_failed = r.diagnostics.iter().any(Diagnostic::is_error);
        diagnostics.extend(r.diagnostics);
        if !resolve_failed {
            parsed.file = r.file;
        }
    }
    let model = if parsed.has_errors() || resolve_failed {
        None
    } else {
        let (m, d) = check(&parsed.file, source);
        diagnostics.extend(d);
        Some(m)
    };
    diagnostics.sort_by_key(|d| d.span.start);
    let has_errors = diagnostics.iter().any(Diagnostic::is_error);
    Loaded {
        parsed,
        model: if has_errors { None } else { model },
        diagnostics,
    }
}

/// 型検査。`source` は修正案の置き換え文字列を作るのに使う。どんな AST でもパニックしない。
/// エラーがあっても `Model` は返す（エラーのある式は `Sort::Error`）が、使ってはいけない。
pub fn check(file: &File, source: &str) -> (Model, Vec<Diagnostic>) {
    let mut c = Checker::new(file, source);
    c.run();
    c.finish()
}

/// 式 1 つの型検査の結果（`check_query`）。
pub struct CheckedQuery {
    /// 仕様の `Model` に、式のための変数を足したもの（仕様の部分の番号は元の `Model` と同じ）。
    pub model: Model,
    /// 型検査を通った式（エラーがあれば `None`）。
    pub expr: Option<TExpr>,
    /// 名前をつけた局所変数（`locals` と `atoms` のうち実際に使えたもの）。
    pub bound: Vec<(String, VarId)>,
    /// 式の診断（位置は `query_src` の中）。
    pub diagnostics: Vec<Diagnostic>,
}

/// 仕様 `file` の名前を使って、式 `query` を型検査する。
///
/// `locals` の名前（反例の証拠・引数）は、仕様の名前より優先して使える。`atoms` の名前（原子の表示名）は、
/// 仕様の名前（sig・enum の値・述語・関数・フィールドなど）や `locals` とぶつかるものは使わない。
/// `query_src` は `query` の元の文字列（修正案の置き換えに使う）。
pub fn check_query(
    file: &File,
    file_src: &str,
    query: &ast::Expr,
    query_src: &str,
    locals: &[(String, Sort)],
    atoms: &[(String, Sort)],
) -> CheckedQuery {
    let mut c = Checker::new(file, file_src);
    c.run();
    // 仕様そのものの診断は、ここでは要らない
    c.diags.clear();
    c.src = query_src;
    c.push_scope();
    let mut bound: Vec<(String, VarId)> = Vec::new();
    for (name, sort) in locals {
        let id = Ident {
            text: name.clone(),
            span: Span::default(),
        };
        let v = c.new_var(&id, sort.clone(), DeclMult::One);
        c.bind(name, Bind::Var(v));
        bound.push((name.clone(), v));
    }
    for (name, sort) in atoms {
        let taken = c.global_kinds.contains_key(name)
            || c.field_names.contains_key(name)
            || c.in_top_scope(name)
            || name == "Int"
            || name == "String";
        if taken {
            continue;
        }
        let id = Ident {
            text: name.clone(),
            span: Span::default(),
        };
        let v = c.new_var(&id, sort.clone(), DeclMult::One);
        c.bind(name, Bind::Var(v));
        bound.push((name.clone(), v));
    }
    let t = c.expr(query);
    c.pop_scope();
    let ok = !matches!(t.sort, Sort::Error) && !c.diags.iter().any(Diagnostic::is_error);
    let (model, diagnostics) = c.finish();
    CheckedQuery {
        model,
        expr: ok.then_some(t),
        bound,
        diagnostics,
    }
}

/// 目的（`--minimize` などで外から渡す `minimize`・`maximize` の項目）の型検査の結果（`check_objective`。Round 26）。
pub struct CheckedObjective {
    /// 仕様の `Model` に、目的の式の変数を足したもの（仕様の部分の番号は元の `Model` と同じ）。
    pub model: Model,
    /// 型検査を通った目的（エラーがあれば `None`）。
    pub objective: Option<Objective>,
    /// 目的の診断（位置は `spec_src` の中）。
    pub diagnostics: Vec<Diagnostic>,
}

/// 仕様 `file` の名前を使って、目的の項目 `items`（`spec_src` を読んだもの）を型検査する。
pub fn check_objective(
    file: &File,
    file_src: &str,
    items: &[ast::ObjectiveItem],
    spec_src: &str,
) -> CheckedObjective {
    let mut c = Checker::new(file, file_src);
    c.run();
    // 仕様そのものの診断は、ここでは要らない
    c.diags.clear();
    c.src = spec_src;
    let checked = c.objective_items(items);
    let ok = !c.diags.iter().any(Diagnostic::is_error) && checked.len() == items.len();
    let (model, diagnostics) = c.finish();
    CheckedObjective {
        model,
        objective: ok.then_some(Objective { items: checked }),
        diagnostics,
    }
}

#[derive(Clone)]
pub(crate) enum Bind {
    Var(VarId),
    /// マクロの引数（型検査済みの式を、使う場所に代入する）。
    Subst(Box<TExpr>),
}

pub(crate) const INT_OPS: [(&str, IntOpKind); 5] = [
    ("plus", IntOpKind::Plus),
    ("minus", IntOpKind::Minus),
    ("mul", IntOpKind::Mul),
    ("div", IntOpKind::Div),
    ("rem", IntOpKind::Rem),
];

/// 列の演算の 1 つの具体化（（演算の名前, 引数の型）, （番号, 述語か））。
pub(crate) type SeqInstance = ((&'static str, Vec<RelType>), (u32, bool));

pub(crate) struct Checker<'a> {
    pub src: &'a str,
    pub file: &'a File,
    pub m: Model,
    pub diags: Vec<Diagnostic>,
    pub scopes: Vec<Vec<(String, Bind)>>,
    pub sig_names: HashMap<String, SigId>,
    pub field_names: HashMap<String, Vec<FieldId>>,
    pub pred_names: HashMap<String, PredId>,
    pub fun_names: HashMap<String, FunId>,
    pub macro_names: HashMap<String, &'a MacroDecl>,
    pub assert_names: HashMap<String, AssertId>,
    /// sig・enum の値・述語・関数・マクロが同じ名前空間を使う。
    pub global_kinds: HashMap<String, &'static str>,
    /// 宣言が名前の重複（E0306）で断られた名前。再帰の検査（E0308）で、同じ名前の別の宣言を
    /// 自分への呼び出しと読み違えて、エラーを重ねないために使う。
    pub rejected_globals: HashSet<String>,
    pub macro_stack: Vec<String>,
    /// 列の演算（Round 16）の、引数の型ごとに作った関数・述語（（演算の名前, 引数の型）→（番号, 述語か））。
    pub seq_instances: Vec<SeqInstance>,
    /// `seq T` と書いた述語・操作・関数の引数（Round 17）。
    pub seq_params: std::collections::HashSet<VarId>,
    /// `inst` の名前 → `Model::insts` の添字（Round 26）。
    pub inst_names: HashMap<String, usize>,
    /// `inst` の中の原子の式を調べているか（`example` と同じ道具を使うので、メッセージの言い方を変える）。
    pub inst_ctx: bool,
    /// `--inst-from` の JSON から作った `inst`（`inst_from_json`）を読んでいる間だけ true（診断に `@` の案内を足す。Round 69）
    pub inst_json_ctx: bool,
    /// 操作の名前 → `Model::actions` の添字（操作の発生 `a[args]` の解決。Round 26）。同じ名前空間を使う。
    pub action_names: HashMap<String, ActionId>,
    /// 宣言の順に、操作の引数（`register_callables` が宣言の数だけ空を積み、`build_signatures` が埋める）。
    pub action_sigs: Vec<(Vec<VarId>, Vec<Vec<VarId>>)>,
}

impl<'a> Checker<'a> {
    fn new(file: &'a File, src: &'a str) -> Checker<'a> {
        Checker {
            src,
            file,
            m: Model::default(),
            diags: Vec::new(),
            scopes: Vec::new(),
            sig_names: HashMap::new(),
            field_names: HashMap::new(),
            pred_names: HashMap::new(),
            fun_names: HashMap::new(),
            macro_names: seq::builtin_macros(),
            assert_names: HashMap::new(),
            global_kinds: HashMap::new(),
            rejected_globals: HashSet::new(),
            macro_stack: Vec::new(),
            seq_instances: Vec::new(),
            seq_params: std::collections::HashSet::new(),
            inst_names: HashMap::new(),
            inst_ctx: false,
            inst_json_ctx: false,
            action_names: HashMap::new(),
            action_sigs: Vec::new(),
        }
    }

    fn finish(mut self) -> (Model, Vec<Diagnostic>) {
        // 同じ診断（マクロの展開や複数名の sig で重なる）は 1 つにする
        let mut seen = HashSet::new();
        self.diags
            .retain(|d| seen.insert((d.code, d.span, d.message.clone())));
        (self.m, self.diags)
    }

    // ---- 共通の道具 ----

    pub fn text(&self, span: Span) -> &'a str {
        self.src.get(span.start..span.end).unwrap_or("")
    }

    pub fn error(&mut self, code: &'static str, span: Span, ja: String, en: String) {
        self.diags.push(Diagnostic::error(code, span, ja, en));
    }

    /// 機械的に当てられる修正案（`fix_span` を `replacement` に置き換える）つきのエラー。
    #[allow(clippy::too_many_arguments)]
    pub fn error_fix(
        &mut self,
        code: &'static str,
        span: Span,
        ja: String,
        en: String,
        fix_span: Span,
        replacement: &str,
        title: &str,
    ) {
        self.diags
            .push(Diagnostic::error(code, span, ja, en).with_fix(fix_span, replacement, title));
    }

    pub fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    pub fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub fn bind(&mut self, name: &str, b: Bind) {
        if self.scopes.is_empty() {
            self.scopes.push(Vec::new());
        }
        if let Some(top) = self.scopes.last_mut() {
            top.push((name.to_string(), b));
        }
    }

    pub fn lookup_local(&self, name: &str) -> Option<Bind> {
        for sc in self.scopes.iter().rev() {
            for (n, b) in sc.iter().rev() {
                if n == name {
                    return Some(b.clone());
                }
            }
        }
        None
    }

    pub fn in_top_scope(&self, name: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|sc| sc.iter().any(|(n, _)| n == name))
    }

    pub fn new_var(&mut self, name: &Ident, sort: Sort, decl_mult: DeclMult) -> VarId {
        let id = VarId(self.m.vars.len() as u32);
        self.m.vars.push(LocalVar {
            name: name.text.clone(),
            span: name.span,
            sort,
            decl_mult,
            domain: None,
            seq: false,
        });
        id
    }

    /// 近い名前（編集距離 2 以下で、名前の長さより小さい）。
    pub fn suggest<'s>(name: &str, cands: impl Iterator<Item = &'s str>) -> Option<String> {
        let len = name.chars().count();
        let mut best: Option<(usize, &str)> = None;
        for c in cands {
            if c == name {
                continue;
            }
            let d = edit_distance(name, c);
            if d <= 2 && d < len && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, c));
            }
        }
        best.map(|(_, c)| c.to_string())
    }

    /// 知らない名前の E0303（近い名前があれば修正案つき）。
    pub fn unknown_name(&mut self, name: &str, span: Span, what: &str, cands: Vec<String>) {
        let sug = Self::suggest(name, cands.iter().map(String::as_str));
        let mut d = Diagnostic::error(
            codes::UNKNOWN_NAME,
            span,
            format!("{what}「{name}」が見つかりません"),
            format!("unknown name `{name}`"),
        )
        .with_found(name);
        if let Some(s) = sug {
            d.message = format!("{what}「{name}」が見つかりません。もしかして `{s}`？");
            d.message_en = format!("unknown name `{name}`. did you mean `{s}`?");
            d = d.with_fix(span, &s, &format!("`{s}` に直す"));
        }
        // `--inst-from` の JSON から作った `inst` の中では、位置は足した宣言（仕様のファイルの行ではない）を指す。
        // どの入力の名前か・仕様にある名前は何か、を足す（Round 76）
        if self.inst_json_ctx {
            let list = |mut v: Vec<String>| -> String {
                v.sort();
                v.dedup();
                let more = v.len() > 20;
                v.truncate(20);
                format!("{}{}", v.join("、"), if more { " ほか" } else { "" })
            };
            let sigs = list(self.sig_names.keys().cloned().collect());
            let fields = list(self.field_names.keys().cloned().collect());
            d.message.push_str(&format!(
                "（`--inst-from` の JSON に書いた名前です。`sigs` と `fields` のキーは、仕様の sig とフィールドの名前と同じ綴りで書きます。仕様の sig: {sigs}。仕様のフィールド: {fields}）"
            ));
            d.message_en.push_str(&format!(
                " (this name comes from the `--inst-from` JSON: the keys of `sigs` and `fields` must be spelled exactly as in the spec. sigs in the spec: {sigs}; fields in the spec: {fields})"
            ));
        }
        self.diags.push(d);
    }

    /// すべての名前（「もしかして」の候補）。
    pub fn all_value_names(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for sc in &self.scopes {
            v.extend(sc.iter().map(|(n, _)| n.clone()));
        }
        v.extend(self.sig_names.keys().cloned());
        v.extend(self.field_names.keys().cloned());
        v.extend(self.callable_names());
        v.push("Int".into());
        v.push("String".into());
        v
    }

    pub fn callable_names(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        v.extend(self.pred_names.keys().cloned());
        v.extend(self.fun_names.keys().cloned());
        v.extend(
            self.macro_names
                .keys()
                .filter(|n| !n.starts_with("__seq_"))
                .cloned(),
        );
        v.extend(self.action_names.keys().cloned());
        v.extend(INT_OPS.iter().map(|(n, _)| n.to_string()));
        v.extend(seq::op_names().map(str::to_string));
        v
    }

    /// 名前空間への登録。重複なら E0306 を出して `false`。
    fn declare_global(&mut self, name: &Ident, kind: &'static str) -> bool {
        let builtin = matches!(kind, "述語" | "関数" | "マクロ")
            && INT_OPS.iter().any(|(n, _)| *n == name.text);
        if builtin {
            self.error(
                codes::DUPLICATE_NAME,
                name.span,
                format!(
                    "「{}」は組み込みの整数演算の名前なので使えません",
                    name.text
                ),
                format!("`{}` is a built-in integer operation", name.text),
            );
            self.rejected_globals.insert(name.text.clone());
            return false;
        }
        if let Some(prev) = self.global_kinds.get(&name.text) {
            let prev = *prev;
            self.error(
                codes::DUPLICATE_NAME,
                name.span,
                format!("「{}」は既に{prev}として宣言されています", name.text),
                format!("`{}` is already declared", name.text),
            );
            self.rejected_globals.insert(name.text.clone());
            return false;
        }
        self.global_kinds.insert(name.text.clone(), kind);
        true
    }

    // ---- 全体の流れ ----

    fn run(&mut self) {
        let file = self.file;
        let sig_ids = self.register_sigs(file);
        self.register_callables(file);
        self.build_fields(file, &sig_ids);
        self.warn_callable_field_clash(file);
        self.build_signatures(file);
        self.build_insts(file);
        self.check_recursion(file);
        self.check_bodies(file);
        self.check_inductive_targets();
        self.check_occurs_placement();
        self.warn_unused_preds();
    }

    /// 述語・関数の名前が、どれかの sig のフィールドの名前と同じなら警告する（E0318）。
    /// `x.f` が述語の呼び出しかフィールドの参照かを読み違えやすいため（Forge も警告する）。開いたモジュールの宣言は対象外。
    fn warn_callable_field_clash(&mut self, file: &'a File) {
        let mut warns = Vec::new();
        for d in &file.decls {
            let (name, kind_ja, kind_en) = match &d.kind {
                DeclKind::Pred(pd) => (&pd.name, "述語", "predicate"),
                DeclKind::Fun(fd) => (&fd.name, "関数", "function"),
                _ => continue,
            };
            if d.imported {
                continue;
            }
            if let Some(f) = self.m.fields.iter().find(|f| f.name == name.text) {
                let owner = self.m.sigs[f.owner.index()].name.clone();
                warns.push((name.span, name.text.clone(), owner, kind_ja, kind_en));
            }
        }
        for (span, name, owner, kind_ja, kind_en) in warns {
            self.diags.push(Diagnostic::warning(
                codes::CALLABLE_FIELD_CLASH,
                span,
                format!("{kind_ja}「{name}」は、sig「{owner}」のフィールドと同じ名前です。`.{name}` がフィールドの参照か{kind_ja}の呼び出しか読み違えやすいので、名前を変えることをお勧めします"),
                format!("{kind_en} `{name}` has the same name as a field of sig `{owner}`; `.{name}` is easy to misread as the other, consider renaming"),
            ));
        }
    }

    /// どの `run`・`check`・テスト・事実・操作・ほかの述語・関数からも使われていない述語を警告する（E0351）。
    /// 名前が `_` で始まるもの、開いたモジュールの述語は対象外。
    fn warn_unused_preds(&mut self) {
        // エラーがあるときは出さない（エラーのせいで使われていないように見えることがある）
        if self.diags.iter().any(Diagnostic::is_error) {
            return;
        }
        // `run`・`check`・テストが 1 つもない仕様は、述語を並べただけのもの（部品）として扱う
        if self.m.commands.is_empty() && self.m.tests.is_empty() && self.m.examples.is_empty() {
            return;
        }
        let mut used: HashSet<PredId> = HashSet::new();
        let mut direct: Vec<PredId> = Vec::new();
        let mut visit = |e: &TExpr, owner: Option<PredId>| {
            e.walk(&mut |x| {
                if let TExprKind::CallPred { pred, .. } = &x.kind
                    && Some(*pred) != owner
                {
                    used.insert(*pred);
                }
            });
        };
        for (i, p) in self.m.preds.iter().enumerate() {
            visit(&p.body, Some(PredId(i as u32)));
        }
        for f in &self.m.funs {
            visit(&f.body, None);
        }
        for a in &self.m.asserts {
            visit(&a.body, None);
        }
        for f in &self.m.facts {
            visit(&f.body, None);
        }
        for a in &self.m.actions {
            visit(&a.body, None);
        }
        for t in &self.m.tests {
            visit(&t.body, None);
        }
        for x in &self.m.examples {
            visit(&x.body, None);
        }
        for c in &self.m.commands {
            match &c.kind {
                CommandKind::Check(CheckTarget::Block(b)) => visit(b, None),
                CommandKind::Run { pred, body, .. } => {
                    if let Some(p) = pred {
                        direct.push(*p);
                    }
                    if let Some(b) = body {
                        visit(b, None);
                    }
                }
                _ => {}
            }
        }
        used.extend(direct);
        let mut warns = Vec::new();
        for d in &self.file.decls {
            let DeclKind::Pred(pd) = &d.kind else {
                continue;
            };
            if d.imported || pd.name.text.starts_with('_') {
                continue;
            }
            let Some(&id) = self.pred_names.get(&pd.name.text) else {
                continue;
            };
            if !used.contains(&id) {
                warns.push((pd.name.span, pd.name.text.clone()));
            }
        }
        for (span, name) in warns {
            self.diags.push(Diagnostic::warning(
                codes::PRED_UNUSED,
                span,
                format!("述語「{name}」は、どの `run`・`check`・テスト・事実からも使われていません。テストし忘れかもしれません"),
                format!("predicate `{name}` is not used by any `run`, `check`, test or fact; it may be untested"),
            ));
        }
    }

    /// 操作の発生 `a[args]`（遷移を読む式）が、操作の本体（呼んだ述語・関数の中も）にあれば E0430。
    /// 操作の本体は 1 歩の遷移の関係で、発生は別の操作の本体を（あるいは自分自身を）展開することになるため。
    fn check_occurs_placement(&mut self) {
        let mut bad: Vec<(Span, String)> = Vec::new();
        let mut seen_pred: HashSet<usize> = HashSet::new();
        let mut seen_fun: HashSet<usize> = HashSet::new();
        for a in &self.m.actions {
            let mut stack: Vec<&TExpr> = vec![&a.body];
            while let Some(x) = stack.pop() {
                x.walk(&mut |n| match &n.kind {
                    TExprKind::Occurs { action, .. } => {
                        bad.push((n.span, self.m.actions[action.index()].name.clone()));
                    }
                    TExprKind::CallPred { pred, .. } if seen_pred.insert(pred.index()) => {
                        stack.push(&self.m.pred(*pred).body);
                    }
                    TExprKind::CallFun { fun, .. } if seen_fun.insert(fun.index()) => {
                        stack.push(&self.m.fun(*fun).body);
                    }
                    _ => {}
                });
            }
        }
        for (span, name) in bad {
            self.error(
                codes::OCCURS_IN_ACTION,
                span,
                format!(
                    "操作の発生 `{name}[...]` は、操作の本体（呼んだ述語・関数の中を含む）には書けません。発生は遷移を読む式なので、`invariant`・`init`・表明・述語の中で使います"
                ),
                format!(
                    "an action occurrence `{name}[...]` cannot appear in an action body (including predicates and functions it calls); use it in invariants, `init`, assertions and predicates"
                ),
            );
        }
    }

    /// `check inductive A` の表明 `A` は `always P`（P は `'` も時相演算子も含まない）でなければならない。
    /// 表明の本体は、`check` が表明より前に書かれていることがあるので、全体を見終わってから調べる。
    fn check_inductive_targets(&mut self) {
        let mut errs: Vec<(Span, String)> = Vec::new();
        for c in &self.m.commands {
            let CommandKind::Check(CheckTarget::Inductive(a)) = &c.kind else {
                continue;
            };
            let body = &self.m.assert(*a).body;
            let ok = matches!(&body.kind, TExprKind::Always(p) if self.m.is_current_state_only(p));
            if !ok {
                errs.push((c.span, self.m.assert(*a).name.clone()));
            }
        }
        for (span, name) in errs {
            self.error(
                codes::NOT_INDUCTIVE_FORM,
                span,
                format!(
                    "`check inductive {name}` は、表明が `always P` の形で、P に `'` も時相演算子（`always` `eventually` `after` `until`）も操作の発生（`a[args]`）も含まないときだけ使えます"
                ),
                format!(
                    "`check inductive {name}` needs the assertion to have the form `always P`, where P contains no `'`, no temporal operator (`always`, `eventually`, `after`, `until`) and no action occurrence (`a[args]`)"
                ),
            );
        }
    }

    fn add_sig(
        &mut self,
        name: &Ident,
        is_abstract: bool,
        mult: Option<SigMult>,
        is_var: bool,
        enum_kind: Option<EnumKind>,
    ) -> SigId {
        let id = SigId(self.m.sigs.len() as u32);
        self.m.sigs.push(Sig {
            name: name.text.clone(),
            span: name.span,
            parent: None,
            children: Vec::new(),
            subset_of: Vec::new(),
            is_abstract,
            mult,
            is_var,
            enum_kind,
            fields: Vec::new(),
            force_exact: false,
            order_ord: false,
        });
        if self.declare_global(name, "sig") {
            self.sig_names.insert(name.text.clone(), id);
        }
        id
    }

    /// sig / enum を登録して継承を解決する。sig 宣言ごとの `SigId` の組を（宣言順に）返す。
    fn register_sigs(&mut self, file: &'a File) -> Vec<Vec<SigId>> {
        let mut per_decl = Vec::new();
        let mut enum_values: Vec<(SigId, SigId)> = Vec::new();
        for d in &file.decls {
            match &d.kind {
                DeclKind::Sig(sd) => {
                    let ids: Vec<SigId> = sd
                        .names
                        .iter()
                        .map(|n| self.add_sig(n, sd.is_abstract, sd.mult, sd.is_var, None))
                        .collect();
                    if sd.force_exact {
                        for id in &ids {
                            self.m.sigs[id.index()].force_exact = true;
                        }
                    }
                    if sd.order_ord {
                        for id in &ids {
                            self.m.sigs[id.index()].order_ord = true;
                        }
                    }
                    per_decl.push(ids);
                }
                DeclKind::Enum(ed) => {
                    let e = self.add_sig(&ed.name, true, None, false, Some(EnumKind::Enum));
                    for v in &ed.variants {
                        let id = self.add_sig(
                            v,
                            false,
                            Some(SigMult::One),
                            false,
                            Some(EnumKind::EnumValue),
                        );
                        enum_values.push((id, e));
                    }
                }
                _ => {}
            }
        }
        for (v, e) in enum_values {
            self.m.sigs[v.index()].parent = Some(e);
        }
        // 部分集合 sig（`in`）の宣言か（`extends` の親にはできない）
        let mut subset_decl: HashSet<SigId> = HashSet::new();
        {
            let mut k = 0;
            for d in &file.decls {
                let DeclKind::Sig(sd) = &d.kind else { continue };
                if sd.parent.as_ref().is_some_and(|p| p.kind == ParentKind::In) {
                    subset_decl.extend(per_decl[k].iter().copied());
                }
                k += 1;
            }
        }
        // 継承の解決
        let mut k = 0;
        for d in &file.decls {
            let DeclKind::Sig(sd) = &d.kind else { continue };
            let ids = per_decl[k].clone();
            k += 1;
            let Some(p) = &sd.parent else { continue };
            match p.kind {
                ParentKind::In => {
                    let mut parents: Vec<SigId> = Vec::new();
                    for n in std::iter::once(&p.name).chain(p.more.iter()) {
                        let Some(&pid) = self.sig_names.get(&n.text) else {
                            let cands = self.sig_names.keys().cloned().collect();
                            self.unknown_name(&n.text, n.span, "sig", cands);
                            continue;
                        };
                        if ids.contains(&pid) {
                            self.error(
                                codes::BAD_HIERARCHY,
                                n.span,
                                format!("「{}」が自分自身の部分集合になっています", n.text),
                                format!("`{}` is declared as a subset of itself", n.text),
                            );
                        } else if !parents.contains(&pid) {
                            parents.push(pid);
                        }
                    }
                    if sd.is_abstract {
                        self.error(
                            codes::BAD_HIERARCHY,
                            p.name.span,
                            "部分集合 sig（`sig B in A`）に `abstract` は付けられません。部分集合の原子は親の原子で、子に分けて持つものではないためです".into(),
                            "a subset sig (`sig B in A`) cannot be `abstract`".into(),
                        );
                    }
                    for id in ids {
                        self.m.sigs[id.index()].subset_of = parents.clone();
                    }
                }
                ParentKind::Extends => {
                    let Some(&pid) = self.sig_names.get(&p.name.text) else {
                        let cands = self.sig_names.keys().cloned().collect();
                        self.unknown_name(&p.name.text, p.name.span, "sig", cands);
                        continue;
                    };
                    if self.m.sigs[pid.index()].enum_kind == Some(EnumKind::Enum) {
                        self.error(
                            codes::BAD_HIERARCHY,
                            p.name.span,
                            format!("enum「{}」は継承できません", p.name.text),
                            format!("enum `{}` cannot be extended", p.name.text),
                        );
                        continue;
                    }
                    if subset_decl.contains(&pid) {
                        self.error(
                            codes::BAD_HIERARCHY,
                            p.name.span,
                            format!(
                                "「{}」は部分集合 sig（`in`）なので、`extends` では継承できません。`sig X in {}` と書いてください",
                                p.name.text, p.name.text
                            ),
                            format!(
                                "`{}` is a subset sig (`in`) and cannot be extended; write `sig X in {}`",
                                p.name.text, p.name.text
                            ),
                        );
                        continue;
                    }
                    for id in ids {
                        if id == pid {
                            self.error(
                                codes::BAD_HIERARCHY,
                                p.name.span,
                                format!("「{}」が自分自身を継承しています", p.name.text),
                                format!("`{}` extends itself", p.name.text),
                            );
                        } else {
                            self.m.sigs[id.index()].parent = Some(pid);
                        }
                    }
                }
            }
        }
        // 循環を切る
        let n = self.m.sigs.len();
        for i in 0..n {
            let mut cur = SigId(i as u32);
            let mut cyc = false;
            for _ in 0..=n {
                match self.m.sigs[cur.index()].parent {
                    Some(p) => {
                        cur = p;
                        if cur.index() == i {
                            cyc = true;
                            break;
                        }
                    }
                    None => break,
                }
            }
            if cyc {
                let (name, span) = (self.m.sigs[i].name.clone(), self.m.sigs[i].span);
                self.error(
                    codes::BAD_HIERARCHY,
                    span,
                    format!("「{name}」の継承が循環しています"),
                    format!("inheritance cycle through `{name}`"),
                );
                self.m.sigs[i].parent = None;
            }
        }
        // 部分集合の循環（`B in C`・`C in B`）を切る
        for i in 0..n {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut stack: Vec<usize> =
                self.m.sigs[i].subset_of.iter().map(|x| x.index()).collect();
            let mut cyc = false;
            while let Some(c) = stack.pop() {
                if c == i {
                    cyc = true;
                    break;
                }
                if seen.insert(c) {
                    stack.extend(self.m.sigs[c].subset_of.iter().map(|x| x.index()));
                }
            }
            if cyc {
                let (name, span) = (self.m.sigs[i].name.clone(), self.m.sigs[i].span);
                self.error(
                    codes::BAD_HIERARCHY,
                    span,
                    format!("「{name}」の部分集合の関係が循環しています"),
                    format!("subset cycle through `{name}`"),
                );
                self.m.sigs[i].subset_of.clear();
            }
        }
        for i in 0..n {
            if let Some(p) = self.m.sigs[i].parent {
                self.m.sigs[p.index()].children.push(SigId(i as u32));
            }
        }
        per_decl
    }

    fn register_callables(&mut self, file: &'a File) {
        for d in &file.decls {
            match &d.kind {
                DeclKind::Macro(md) => {
                    if self.declare_global(&md.name, "マクロ") {
                        self.macro_names.insert(md.name.text.clone(), md);
                    }
                }
                DeclKind::Pred(pd) => {
                    let id = PredId(self.m.preds.len() as u32);
                    self.m.preds.push(PredDef {
                        name: pd.name.text.clone(),
                        span: pd.name.span,
                        params: Vec::new(),
                        disj_groups: Vec::new(),
                        body: TExpr::error(pd.name.span),
                        seq_op: None,
                    });
                    if self.declare_global(&pd.name, "述語") {
                        self.pred_names.insert(pd.name.text.clone(), id);
                    }
                }
                DeclKind::Fun(fd) => {
                    let id = FunId(self.m.funs.len() as u32);
                    self.m.funs.push(FunDef {
                        name: fd.name.text.clone(),
                        span: fd.name.span,
                        params: Vec::new(),
                        disj_groups: Vec::new(),
                        ret: RelType::unary(ColType::Univ),
                        ret_mult: DeclMult::One,
                        body: TExpr::error(fd.name.span),
                        seq_op: None,
                    });
                    if self.declare_global(&fd.name, "関数") {
                        self.fun_names.insert(fd.name.text.clone(), id);
                    }
                }
                DeclKind::Action(ad) => {
                    // 操作の名前は、述語・関数・マクロ・sig と同じ名前空間（`a[args]` が操作の発生か述語の呼び出しかを
                    // 名前だけで決めるため。Round 26）
                    let id = ActionId(self.action_sigs.len() as u32);
                    self.action_sigs.push((Vec::new(), Vec::new()));
                    if self.declare_global(&ad.name, "操作") {
                        self.action_names.insert(ad.name.text.clone(), id);
                    }
                }
                DeclKind::Assert { name, .. } => {
                    let id = AssertId(self.m.asserts.len() as u32);
                    self.m.asserts.push(AssertDef {
                        name: name.text.clone(),
                        span: name.span,
                        body: TExpr::error(name.span),
                    });
                    if self.assert_names.contains_key(&name.text) {
                        self.error(
                            codes::DUPLICATE_NAME,
                            name.span,
                            format!("表明「{}」が重複しています", name.text),
                            format!("duplicate assert `{}`", name.text),
                        );
                    } else {
                        self.assert_names.insert(name.text.clone(), id);
                    }
                }
                _ => {}
            }
        }
    }

    fn build_fields(&mut self, file: &'a File, sig_ids: &[Vec<SigId>]) {
        let mut k = 0;
        for d in &file.decls {
            let DeclKind::Sig(sd) = &d.kind else { continue };
            let ids = &sig_ids[k];
            k += 1;
            for &sid in ids {
                for f in &sd.fields {
                    let mut ty = self.expr(&f.ty);
                    if f.seq {
                        ty = self.seq_field_type(ty, f.ty.span);
                    }
                    match &ty.sort {
                        Sort::Rel(_) => {}
                        Sort::Error => {
                            ty = TExpr::new(
                                TExprKind::Error,
                                Sort::Rel(RelType::unary(ColType::Univ)),
                                f.ty.span,
                            )
                        }
                        _ => {
                            self.want_rel(&ty);
                            ty = TExpr::new(
                                TExprKind::Error,
                                Sort::Rel(RelType::unary(ColType::Univ)),
                                f.ty.span,
                            )
                        }
                    }
                    let arity = 1 + ty.sort.arity().unwrap_or(1);
                    let mut group: Vec<FieldId> = Vec::new();
                    for n in &f.names {
                        let fid = FieldId(self.m.fields.len() as u32);
                        group.push(fid);
                        self.m.fields.push(FieldDef {
                            name: n.text.clone(),
                            span: n.span,
                            owner: sid,
                            disj_across: f.ty_disj,
                            is_var: f.is_var,
                            mult: f.mult.unwrap_or(DeclMult::One),
                            mult_written: f.mult.is_some(),
                            ty: ty.clone(),
                            arity,
                            seq: f.seq,
                        });
                        self.m.sigs[sid.index()].fields.push(fid);
                        let dup = self.field_names.get(&n.text).is_some_and(|v| {
                            v.iter().any(|x| self.m.fields[x.index()].owner == sid)
                        });
                        if dup {
                            self.error(
                                codes::DUPLICATE_NAME,
                                n.span,
                                format!("フィールド「{}」が同じsigで重複しています", n.text),
                                format!("duplicate field `{}` in the same signature", n.text),
                            );
                        } else {
                            self.field_names
                                .entry(n.text.clone())
                                .or_default()
                                .push(fid);
                        }
                    }
                    if f.disj && group.len() >= 2 {
                        self.m.field_disj.push(group);
                    }
                }
            }
        }
    }

    /// 引数の宣言。呼び出し側がスコープを積んでおく（あとの引数の型は前の引数を使える）。
    pub fn declare_params(&mut self, decls: &[VarDecl]) -> (Vec<VarId>, Vec<Vec<VarId>>) {
        let mut params = Vec::new();
        let mut groups = Vec::new();
        for vd in decls {
            self.warn_disj_single(vd);
            let mut t = self.expr(&vd.ty);
            if vd.seq {
                t = self.seq_field_type(t, vd.ty.span);
            }
            let rt = match &t.sort {
                Sort::Rel(r) => r.clone(),
                Sort::Error => RelType::unary(ColType::Univ),
                _ => {
                    self.want_rel(&t);
                    RelType::unary(ColType::Univ)
                }
            };
            let mut group = Vec::new();
            for n in &vd.names {
                if self.in_top_scope(&n.text) {
                    self.error(
                        codes::DUPLICATE_NAME,
                        n.span,
                        format!("引数「{}」が重複しています", n.text),
                        format!("duplicate parameter `{}`", n.text),
                    );
                }
                let default_mult = if vd.seq { DeclMult::Set } else { DeclMult::One };
                let v = self.new_var(n, Sort::Rel(rt.clone()), vd.mult.unwrap_or(default_mult));
                self.m.vars[v.index()].domain = Some(Box::new(t.clone()));
                if vd.seq && !matches!(t.kind, TExprKind::Error) {
                    self.seq_params.insert(v);
                    self.m.vars[v.index()].seq = true;
                }
                self.bind(&n.text, Bind::Var(v));
                params.push(v);
                group.push(v);
            }
            if vd.disj && group.len() > 1 {
                groups.push(group);
            }
        }
        (params, groups)
    }

    /// `seq` を付けた引数が列である制約を、本体の先頭に足す（本体が `And` なら 1 つにまとめる）。
    fn with_seq_facts(&mut self, params: &[VarId], body: TExpr) -> TExpr {
        let span = body.span;
        let mut facts = self.seq_param_facts(params, span);
        if facts.is_empty() || body.is_error() {
            return body;
        }
        match body.kind {
            TExprKind::And(xs) => facts.extend(xs),
            _ => facts.push(body),
        }
        TExpr::new(TExprKind::And(facts), Sort::Bool, span)
    }

    /// すでに作った引数をスコープに戻す（本体の検査用）。
    fn bind_params(&mut self, params: &[VarId]) {
        for &v in params {
            let name = self.m.vars[v.index()].name.clone();
            self.bind(&name, Bind::Var(v));
        }
    }

    fn build_signatures(&mut self, file: &'a File) {
        let (mut pi, mut fi, mut ai) = (0, 0, 0);
        for d in &file.decls {
            match &d.kind {
                DeclKind::Action(ad) => {
                    self.push_scope();
                    self.action_sigs[ai] = self.declare_params(&ad.params);
                    self.pop_scope();
                    ai += 1;
                }
                DeclKind::Pred(pd) => {
                    self.push_scope();
                    let (p, g) = self.declare_params(&pd.params);
                    self.pop_scope();
                    self.m.preds[pi].params = p;
                    self.m.preds[pi].disj_groups = g;
                    pi += 1;
                }
                DeclKind::Fun(fd) => {
                    self.push_scope();
                    let (p, g) = self.declare_params(&fd.params);
                    let mut t = self.expr(&fd.ret);
                    if fd.ret_seq {
                        t = self.seq_field_type(t, fd.ret.span);
                    }
                    let ret = match &t.sort {
                        Sort::Rel(r) => r.clone(),
                        Sort::Error => RelType::unary(ColType::Univ),
                        _ => {
                            self.want_rel(&t);
                            RelType::unary(ColType::Univ)
                        }
                    };
                    self.pop_scope();
                    let f = &mut self.m.funs[fi];
                    f.params = p;
                    f.disj_groups = g;
                    f.ret = ret;
                    f.ret_mult = if fd.ret_seq {
                        DeclMult::Set
                    } else {
                        fd.ret_mult.unwrap_or(DeclMult::One)
                    };
                    fi += 1;
                }
                _ => {}
            }
        }
    }

    fn check_recursion(&mut self, file: &'a File) {
        for (name, span) in graph::recursive_decls(file) {
            // 名前の重複（E0306）で断った宣言は、本体の同じ名前が別の宣言（sig など）を指していて、
            // 再帰に見えるだけのことがある。エラーは E0306 の 1 つにする
            if self.rejected_globals.contains(&name) {
                continue;
            }
            self.error(
                codes::RECURSION,
                span,
                format!("「{name}」が自分自身を（直接または間接に）呼んでいます。再帰は使えません"),
                format!("`{name}` is recursive (directly or indirectly); recursion is not allowed"),
            );
        }
    }

    fn check_bodies(&mut self, file: &'a File) {
        self.seq_field_facts();
        let (mut pi, mut fi, mut ai, mut cmd, mut act) = (0usize, 0usize, 0usize, 0usize, 0usize);
        for d in &file.decls {
            match &d.kind {
                DeclKind::Pred(pd) => {
                    let params = self.m.preds[pi].params.clone();
                    self.push_scope();
                    self.bind_params(&params);
                    let body = self.block_expr(&pd.body);
                    self.pop_scope();
                    self.want_bool(&body);
                    let body = self.with_seq_facts(&params, body);
                    self.m.preds[pi].body = body;
                    pi += 1;
                }
                DeclKind::Fun(fd) => {
                    let params = self.m.funs[fi].params.clone();
                    self.push_scope();
                    self.bind_params(&params);
                    let body = self.block_expr(&fd.body);
                    self.pop_scope();
                    let ret = self.m.funs[fi].ret.clone();
                    self.check_against(&body, &ret, "関数の本体", "function body");
                    self.m.funs[fi].body = body;
                    fi += 1;
                }
                DeclKind::Init(b) => {
                    let body = self.block_expr(b);
                    self.want_bool(&body);
                    self.m.facts.push(Fact {
                        kind: FactKind::Init,
                        span: d.span,
                        body,
                    });
                }
                DeclKind::Invariant { name, body } => {
                    let body = self.block_expr(body);
                    self.want_bool(&body);
                    self.m.facts.push(Fact {
                        kind: FactKind::Invariant(name.as_ref().map(|n| n.text.clone())),
                        span: d.span,
                        body,
                    });
                }
                DeclKind::Action(ad) => {
                    self.check_action(ad, d.span, act);
                    act += 1;
                }
                DeclKind::Assert { body, .. } => {
                    let b = self.block_expr(body);
                    self.want_bool(&b);
                    // 重複した表明も 1 つずつ `asserts` に入っている
                    if let Some(a) = self.m.asserts.get_mut(ai) {
                        a.body = b;
                    }
                    ai += 1;
                }
                DeclKind::Check(c) => {
                    let kind = match &c.target {
                        ast::CheckTarget::Name(n) => match self.assert_names.get(&n.text) {
                            Some(&id) => CommandKind::Check(CheckTarget::Assert(id)),
                            None => {
                                let cands = self.assert_names.keys().cloned().collect();
                                self.unknown_name(&n.text, n.span, "表明", cands);
                                CommandKind::Check(CheckTarget::Deadlock)
                            }
                        },
                        ast::CheckTarget::Inductive(n) => match self.assert_names.get(&n.text) {
                            Some(&id) => CommandKind::Check(CheckTarget::Inductive(id)),
                            None => {
                                let cands = self.assert_names.keys().cloned().collect();
                                self.unknown_name(&n.text, n.span, "表明", cands);
                                CommandKind::Check(CheckTarget::Deadlock)
                            }
                        },
                        ast::CheckTarget::Deadlock(_) => CommandKind::Check(CheckTarget::Deadlock),
                        ast::CheckTarget::Block(b) => {
                            let e = self.block_expr(b);
                            self.want_bool(&e);
                            CommandKind::Check(CheckTarget::Block(e))
                        }
                    };
                    let scope = self.scope_spec(c.scope.as_ref());
                    let inductive = matches!(kind, CommandKind::Check(CheckTarget::Inductive(_)));
                    self.inst_command_check(&scope, inductive, c.scope.as_ref().map(|x| x.span));
                    let deadlock = matches!(kind, CommandKind::Check(CheckTarget::Deadlock));
                    let objective =
                        self.command_objective(c.objective.as_ref(), &scope, inductive || deadlock);
                    self.m.commands.push(Command {
                        index: cmd,
                        kind,
                        scope,
                        span: d.span,
                        objective,
                    });
                    cmd += 1;
                }
                DeclKind::Run(r) => {
                    let body = r.body.as_ref().map(|b| {
                        let e = self.block_expr(b);
                        self.want_bool(&e);
                        e
                    });
                    let mut pred = None;
                    if body.is_none()
                        && let Some(n) = &r.name
                    {
                        match self.pred_names.get(&n.text) {
                            Some(&p) => pred = Some(p),
                            None => {
                                let cands = self.pred_names.keys().cloned().collect();
                                self.unknown_name(&n.text, n.span, "述語", cands);
                            }
                        }
                    }
                    let scope = self.scope_spec(r.scope.as_ref());
                    self.inst_command_check(&scope, false, r.scope.as_ref().map(|x| x.span));
                    let objective = self.command_objective(r.objective.as_ref(), &scope, false);
                    self.m.commands.push(Command {
                        index: cmd,
                        kind: CommandKind::Run {
                            name: r.name.as_ref().map(|n| n.text.clone()),
                            pred,
                            body,
                        },
                        scope,
                        span: d.span,
                        objective,
                    });
                    cmd += 1;
                }
                DeclKind::TestExpect(_)
                | DeclKind::Example(_)
                | DeclKind::RelAssert(_)
                | DeclKind::TestSuite(_) => self.test_decl(d, None),
                DeclKind::Option(o) => self.check_option(o),
                DeclKind::Inst(_)
                | DeclKind::Sig(_)
                | DeclKind::Enum(_)
                | DeclKind::Macro(_)
                | DeclKind::Module(_)
                | DeclKind::Refines(_)
                | DeclKind::Open(_) => {}
            }
        }
    }

    /// `test expect`・`example`・`assert P is … Q`・`test suite` を型検査して、`model.tests` と `model.examples` に足す。
    /// `suite` は、`test suite for 述語` の中のときの述語の名前。
    fn test_decl(&mut self, d: &ast::Decl, suite: Option<&str>) {
        match &d.kind {
            DeclKind::TestExpect(t) => {
                for c in &t.cases {
                    let body = self.block_expr(&c.body);
                    self.want_bool(&body);
                    let scope = self.scope_spec(c.scope.as_ref());
                    self.m.tests.push(TestCase {
                        name: c.name.text.clone(),
                        span: c.span,
                        body,
                        scope,
                        expect: c.expect,
                        relation: None,
                        suite: suite.map(str::to_string),
                    });
                }
            }
            DeclKind::Example(ex) => {
                let body = self.block_expr(&ex.body);
                self.want_bool(&body);
                let assignments: Vec<ExampleAssign> = ex
                    .assignments
                    .iter()
                    .filter_map(|a| self.example_assign(a))
                    .collect();
                let atoms = self.example_atoms(&assignments, Some(&body), ex.name.span);
                self.m.examples.push(ExampleDef {
                    name: ex.name.text.clone(),
                    span: d.span,
                    body,
                    assignments,
                    suite: suite.map(str::to_string),
                    atoms,
                });
            }
            DeclKind::RelAssert(r) => self.rel_assert(r, d.span, suite),
            DeclKind::TestSuite(t) => {
                let pred = match self.pred_names.get(&t.pred.text) {
                    Some(&p) => Some(p),
                    None => {
                        let cands = self.pred_names.keys().cloned().collect();
                        self.unknown_name(&t.pred.text, t.pred.span, "述語", cands);
                        None
                    }
                };
                let (t0, e0) = (self.m.tests.len(), self.m.examples.len());
                for item in &t.items {
                    self.test_decl(item, Some(&t.pred.text));
                }
                if let Some(pred) = pred {
                    self.warn_suite_unused(&t.pred.text, pred, t0, e0);
                }
            }
            _ => {}
        }
    }

    /// `assert [ラベル:] P is sufficient for Q` を、`model.tests` の 1 件に展開する（Round 19）。
    fn rel_assert(&mut self, r: &ast::RelAssertDecl, span: Span, suite: Option<&str>) {
        let p = self.expr(&r.p);
        self.want_bool(&p);
        let q = self.expr(&r.q);
        self.want_bool(&q);
        let scope = self.scope_spec(r.scope.as_ref());
        let (p_span, q_span) = (r.p.span, r.q.span);
        let (pc, qc) = (Box::new(p.clone()), Box::new(q.clone()));
        let (body, expect) = match r.relation {
            Relation::Sufficient => (
                self.node(
                    TExprKind::Implies(Box::new(p), Box::new(q)),
                    Sort::Bool,
                    span,
                ),
                Expectation::Theorem,
            ),
            Relation::Necessary => (
                self.node(
                    TExprKind::Implies(Box::new(q), Box::new(p)),
                    Sort::Bool,
                    span,
                ),
                Expectation::Theorem,
            ),
            Relation::Consistent | Relation::Inconsistent => (
                self.node(TExprKind::And(vec![p, q]), Sort::Bool, span),
                if r.relation == Relation::Consistent {
                    Expectation::Sat
                } else {
                    Expectation::Unsat
                },
            ),
        };
        let slug = |e: &ast::Expr| match &e.kind {
            ast::ExprKind::Name(n) => Some(n.clone()),
            _ => None,
        };
        let name = match (&r.label, slug(&r.p), slug(&r.q)) {
            (Some(l), _, _) => l.text.clone(),
            (None, Some(a), Some(b)) => {
                format!("{a} is {} {b}", r.relation.phrase())
            }
            _ => {
                let n = self.m.tests.iter().filter(|t| t.relation.is_some()).count() + 1;
                format!("assert_{n}")
            }
        };
        self.m.tests.push(TestCase {
            name,
            span,
            body,
            scope,
            expect,
            relation: Some(RelationInfo {
                kind: r.relation,
                p_span,
                q_span,
                p: pc,
                q: qc,
            }),
            suite: suite.map(str::to_string),
        });
    }

    /// `test suite for P` の中のテストで、本体に述語 P が出てこないものを警告する（E0350）。
    fn warn_suite_unused(&mut self, name: &str, pred: PredId, t0: usize, e0: usize) {
        let mentions = |e: &TExpr| {
            let mut found = false;
            e.walk(&mut |x| {
                if matches!(&x.kind, TExprKind::CallPred { pred: p, .. } if *p == pred) {
                    found = true;
                }
            });
            found
        };
        let mut warns: Vec<(Span, &'static str, String)> = Vec::new();
        for t in &self.m.tests[t0..] {
            if !mentions(&t.body) {
                warns.push((t.span, "テスト", t.name.clone()));
            }
        }
        for x in &self.m.examples[e0..] {
            if !mentions(&x.body) {
                warns.push((x.span, "example", x.name.clone()));
            }
        }
        for (span, what, n) in warns {
            self.diags.push(Diagnostic::warning(
                codes::SUITE_PRED_UNUSED,
                span,
                format!("{what}「{n}」の本体に、`test suite for {name}` の述語「{name}」が出てきません。別の述語のテストかもしれません"),
                format!("the body of `{n}` never mentions `{name}`, the predicate of this `test suite for {name}`; it may test something else"),
            ));
        }
    }

    fn check_action(&mut self, ad: &ast::ActionDecl, span: Span, index: usize) {
        self.push_scope();
        let (params, disj_groups) = self.action_sigs[index].clone();
        self.bind_params(&params);
        let body = self.block_expr(&ad.body);
        self.pop_scope();
        self.want_bool(&body);
        let body = self.with_seq_facts(&params, body);
        let (frame, fulls) = frame::analyze(&self.m, &params, &body);
        for (target, at) in fulls {
            let (what, name) = match target {
                frame::Target::Field(f) => ("フィールド", self.m.field(f).name.clone()),
                frame::Target::Sig(s) => ("sig", self.m.sig(s).name.clone()),
            };
            self.diags.push(Diagnostic::warning(
                codes::PARTIAL_FRAME,
                at,
                format!(
                    "操作「{}」: {what}「{name}」の残りの部分が決まっていないかもしれません（`{name}'` が「引数.{name}'」の形でないため、自動で「変わらない」にならない）",
                    ad.name.text
                ),
                format!(
                    "action `{}`: the rest of `{name}` may be left unconstrained (`{name}'` is not used as `param.{name}'`, so the automatic frame does not apply)",
                    ad.name.text
                ),
            ));
        }
        for (f, v, at) in frame::partial_branches(&params, &body, &frame) {
            let fname = self.m.field(f).name.clone();
            let pname = self.m.var(v).name.clone();
            self.diags.push(Diagnostic::warning(
                codes::BRANCH_FRAME,
                at,
                format!(
                    "操作「{a}」: `{pname}.{fname}'` が条件の枝の一部にしか書かれていません。ほかの枝では `{fname}` の `{pname}` の行が自由に変わります（フレームは枝ごとには効かない）。ほかの枝にも `{pname}.{fname}' = {pname}.{fname}` と書いてください",
                    a = ad.name.text
                ),
                format!(
                    "action `{a}`: `{pname}.{fname}'` is written in only some branches of a condition; in the other branches the `{pname}` row of `{fname}` may change freely (the frame does not apply per branch). Write `{pname}.{fname}' = {pname}.{fname}` in the other branches too",
                    a = ad.name.text
                ),
            ));
        }
        let fair = self.check_fair(ad, &params, &body);
        self.m.actions.push(ActionDef {
            name: ad.name.text.clone(),
            span,
            params,
            disj_groups,
            body,
            frame,
            fair,
        });
    }

    /// `fair action` の指定を調べる（grammar 18.2）。使えない形のときは E0422 を出して公平性を付けない。
    fn check_fair(&mut self, ad: &ast::ActionDecl, params: &[VarId], body: &TExpr) -> Option<Fair> {
        let spec = ad.fair.as_ref()?;
        let mut why: Option<(String, String)> = None;
        if !self.m.is_one_step_formula(body) {
            why = Some((
                "本体に時相演算子・過去の演算子があります（公平性は 1 回の遷移の関係にだけ付けられます）".into(),
                "its body uses a temporal or past operator (fairness needs a one-step transition relation)".into(),
            ));
        } else if !spec.any
            && let Some(&bad) = params.iter().find(|&&v| {
                let lv = self.m.var(v);
                lv.decl_mult != DeclMult::One
            })
        {
            let n = self.m.var(bad).name.clone();
            why = Some((
                format!(
                    "引数「{n}」が `one` でないので、引数の組ごとの公平性にできません（`fair any action` なら使えます）"
                ),
                format!(
                    "parameter `{n}` is not `one`, so per-argument fairness is not possible (use `fair any action`)"
                ),
            ));
        }
        if let Some((ja, en)) = why {
            self.diags.push(Diagnostic::error(
                codes::FAIR_ACTION,
                spec.span,
                format!("操作「{}」を公平にできません: {ja}", ad.name.text),
                format!("action `{}` cannot be fair: {en}", ad.name.text),
            ));
            return None;
        }
        Some(Fair {
            strong: spec.strong,
            any: spec.any,
        })
    }

    fn scope_spec(&mut self, sc: Option<&ast::Scope>) -> ScopeSpec {
        let mut out = ScopeSpec::default();
        let Some(sc) = sc else { return out };
        out.default = sc.default.map(|(n, _)| n);
        for it in &sc.items {
            match &it.target {
                ScopeTarget::Steps => {
                    if out.steps.replace(it.count).is_some() {
                        self.dup_scope(it.span, "steps");
                    }
                }
                ScopeTarget::UnboundedSteps => {
                    if std::mem::replace(&mut out.unbounded_steps, true) {
                        self.dup_scope(it.span, "unbounded steps");
                    }
                }
                ScopeTarget::Bits => {
                    if out.bits.replace(it.count).is_some() {
                        self.dup_scope(it.span, "bits");
                    }
                }
                ScopeTarget::Seq => {
                    if it.exactly {
                        self.error(
                            codes::BAD_SCOPE,
                            it.span,
                            "`seq` の長さには `exactly` を付けられません（上限だけを決めます）"
                                .into(),
                            "`exactly` cannot be used with `seq` (it only sets an upper bound)"
                                .into(),
                        );
                    }
                    if out.seq.replace(it.count).is_some() {
                        self.dup_scope(it.span, "seq");
                    }
                }
                ScopeTarget::Sig(n) => {
                    let Some(&id) = self.sig_names.get(&n.text) else {
                        if n.text == "Int" {
                            // Alloy の `3 Int`。近い名前（`On` など）を勧めず、書き方を教える（Round 41）
                            self.error(
                                codes::UNKNOWN_NAME,
                                n.span,
                                "sig「Int」が見つかりません。整数の幅は `3 bits` と書きます（Alloy の `3 Int` に当たります）".into(),
                                "unknown sig `Int`. write the integer width as `3 bits` (Alloy's `3 Int`)".into(),
                            );
                            continue;
                        }
                        let cands = self.sig_names.keys().cloned().collect();
                        self.unknown_name(&n.text, n.span, "sig", cands);
                        continue;
                    };
                    if out.per_sig.iter().any(|s| s.sig == id) {
                        self.dup_scope(it.span, &n.text);
                    }
                    let s = self.m.sig(id).clone();
                    if s.is_subset() {
                        let (ja, en) = (
                            format!(
                                "部分集合 sig「{}」には数を指定できません（原子の数は親の数で決まります。親の数を指定してください）",
                                s.name
                            ),
                            format!(
                                "a scope cannot be given to the subset sig `{}`; its atoms are bounded by its parents' scopes",
                                s.name
                            ),
                        );
                        if let [p] = s.subset_of[..] {
                            let pn = self.m.sig(p).name.clone();
                            let ex = if it.exactly { "exactly " } else { "" };
                            self.error_fix(
                                codes::BAD_SCOPE,
                                it.span,
                                ja,
                                en,
                                it.span,
                                &format!("{ex}{} {pn}", it.count),
                                &format!("親の「{pn}」に数を指定する"),
                            );
                        } else {
                            self.error(codes::BAD_SCOPE, it.span, ja, en);
                        }
                        continue;
                    }
                    if s.enum_kind == Some(EnumKind::Enum) {
                        let k = s.children.len() as i64;
                        if it.count != k {
                            self.error(
                                codes::BAD_SCOPE,
                                it.span,
                                format!("enum「{}」は値が {k} 個で、数は固定です（{} は指定できません）", s.name, it.count),
                                format!("enum `{}` has exactly {k} values; scope {} is invalid", s.name, it.count),
                            );
                        }
                    } else if s.mult == Some(SigMult::One) && it.count != 1 {
                        self.error(
                            codes::BAD_SCOPE,
                            it.span,
                            format!(
                                "`one sig {}` の数は 1 に決まっています（{} は指定できません）",
                                s.name, it.count
                            ),
                            format!(
                                "`one sig {}` always has exactly 1 atom; scope {} is invalid",
                                s.name, it.count
                            ),
                        );
                    } else if s.mult == Some(SigMult::Some) && it.count < 1 {
                        self.error(
                            codes::BAD_SCOPE,
                            it.span,
                            format!("`some sig {}` は 1 個以上必要です", s.name),
                            format!("`some sig {}` needs at least 1 atom", s.name),
                        );
                    }
                    out.per_sig.push(SigScope {
                        sig: id,
                        count: it.count,
                        exactly: it.exactly,
                    });
                }
            }
        }
        if let Some(i) = &sc.inst {
            self.scope_inst(&mut out, i, sc.span);
        }
        // 列の長さの上限は、整数の添字（0 以上）で表せる数まで
        if let Some(n) = out.seq {
            let bits = out
                .bits
                .filter(|b| (1..=crate::bitvec::MAX_WIDTH as i64).contains(b))
                .map_or(crate::bounds::DEFAULT_BITS, |b| b as usize);
            let max = crate::bounds::max_seq_for_bits(bits);
            if n > max as i64 {
                let at = sc
                    .items
                    .iter()
                    .find(|i| i.target == ScopeTarget::Seq)
                    .map_or(sc.span, |i| i.span);
                self.error(
                    codes::SEQ_SCOPE,
                    at,
                    format!(
                        "`{n} seq` は、整数 {bits} bits の添字（0〜{}）で表せる長さ（{max} まで）を超えています。`bits` を増やすか、`seq` を小さくしてください",
                        max - 1
                    ),
                    format!(
                        "`{n} seq` exceeds the number of non-negative {bits}-bit integers ({max}); increase `bits` or decrease `seq`"
                    ),
                );
            }
        }
        out
    }

    fn dup_scope(&mut self, span: Span, what: &str) {
        self.error(
            codes::BAD_SCOPE,
            span,
            format!("スコープで「{what}」を 2 回指定しています"),
            format!("`{what}` is given twice in the scope"),
        );
    }

    fn check_option(&mut self, o: &ast::OptionDecl) {
        let val = match &o.value {
            Some(ast::OptionValue::Name(n)) => Some(n.text.as_str()),
            _ => None,
        };
        match (o.name.text.as_str(), val) {
            ("stutter", Some("on")) => self.m.options.stutter = true,
            ("stutter", Some("off")) => self.m.options.stutter = false,
            ("fairness", Some("on")) => self.m.options.fairness = true,
            ("fairness", Some("off")) => self.m.options.fairness = false,
            ("symmetry", Some("on")) => self.m.options.symmetry = true,
            ("symmetry", Some("off")) => self.m.options.symmetry = false,
            ("overflow", Some("wrap")) => self.m.options.overflow = OverflowMode::Wrap,
            ("overflow", Some("reject")) => self.m.options.overflow = OverflowMode::Reject,
            (name @ ("stutter" | "overflow" | "symmetry" | "fairness"), _) => {
                let hint = if name == "overflow" {
                    "wrap / reject"
                } else {
                    "on / off"
                };
                self.diags.push(Diagnostic::warning(
                    codes::UNKNOWN_OPTION,
                    o.name.span,
                    format!("オプション「{name}」の値が正しくありません（{hint}）。無視します"),
                    format!("invalid value for option `{name}` (expected {hint}); ignored"),
                ));
            }
            (name, _) => {
                self.diags.push(Diagnostic::warning(
                    codes::UNKNOWN_OPTION,
                    o.name.span,
                    format!("知らないオプション「{name}」です。無視します"),
                    format!("unknown option `{name}`; ignored"),
                ));
            }
        }
    }

    fn example_assign(&mut self, a: &ast::Assignment) -> Option<ExampleAssign> {
        let noun = if self.inst_ctx { "inst" } else { "example" };
        // `inst` は、根が 1 つの部分集合 sig なら使える（2026-12-02。Round 31）。`example` はまだ
        if !self.inst_ctx && self.m.sigs.iter().any(|s| s.is_subset()) {
            self.error(
                codes::NOT_SUPPORTED_YET,
                a.name.span,
                format!("部分集合 sig（`sig B in A`）のある仕様の `{noun}` はまだ使えません"),
                format!("`{noun}` is not supported yet for specs with subset sigs (`sig B in A`)"),
            );
            return None;
        }
        let (target, arity) = if let Some(&s) = self.sig_names.get(&a.name.text) {
            if self.inst_ctx && self.m.roots_of(s).len() > 1 {
                let sn = self.m.sig(s).name.clone();
                self.error(
                    codes::NOT_SUPPORTED_YET,
                    a.name.span,
                    format!(
                        "「{sn}」は複数の根にまたがる部分集合 sig（`sig {sn} in A + B`）なので、`inst` では固定できません。原子がどの根に入るか決まらないためです。根が 1 つの sig（`in A`）に分けるか、フィールドの `inst` だけにしてください"
                    ),
                    format!(
                        "`{sn}` is a subset sig spanning several roots (`sig {sn} in A + B`), so an `inst` cannot bound it: the root of its atoms is ambiguous. Split it into one-root subset sigs (`in A`) or bound fields only"
                    ),
                );
                return None;
            }
            (ExampleTarget::Sig(s), 1)
        } else if let Some(fs) = self.field_names.get(&a.name.text).cloned() {
            if fs.len() > 1 {
                // `inst`（`--inst-from` の JSON から作る `inst` も）には、持ち主の sig で区別して書く形がない（Round 67）
                let owners: Vec<String> = fs
                    .iter()
                    .map(|f| self.m.sig(self.m.field(*f).owner).name.clone())
                    .collect();
                self.error(
                    codes::AMBIGUOUS_FIELD,
                    a.name.span,
                    format!(
                        "フィールド「{}」は複数のsig（{}）にあり、決められません。`inst`（`--inst-from` の JSON も）には持ち主の sig で区別して書く形がないので、仕様の側でフィールドの名前を分けてください（例: `{}_{}`）",
                        a.name.text,
                        owners.join("、"),
                        owners[0].to_lowercase(),
                        a.name.text
                    ),
                    format!(
                        "field `{}` exists in several signatures ({}); an `inst` (including one built from `--inst-from`) cannot tell them apart, so give the fields distinct names in the spec (e.g. `{}_{}`)",
                        a.name.text,
                        owners.join(", "),
                        owners[0].to_lowercase(),
                        a.name.text
                    ),
                );
                return None;
            }
            (ExampleTarget::Field(fs[0]), self.m.field(fs[0]).arity)
        } else {
            let mut cands: Vec<String> = self.sig_names.keys().cloned().collect();
            cands.extend(self.field_names.keys().cloned());
            self.unknown_name(&a.name.text, a.name.span, "名前", cands);
            return None;
        };
        let tuples = self.atom_tuples(&a.value)?;
        if let Some(t) = tuples.iter().find(|t| t.len() != arity) {
            self.error(
                codes::ARITY_MISMATCH,
                a.value.span,
                format!(
                    "「{}」は {arity} 項ですが、{} 項の組があります",
                    a.name.text,
                    t.len()
                ),
                format!(
                    "`{}` has arity {arity}, but a tuple of arity {} is given",
                    a.name.text,
                    t.len()
                ),
            );
            return None;
        }
        Some(ExampleAssign {
            target,
            tuples,
            span: a.span,
        })
    }

    /// `example` の代入を見て、名前をつけた原子の所属する階層（根の sig）を決める。
    ///
    /// - sig への代入に出る atom は、その sig の根に入る。別の根に入ろうとしたら E0316
    /// - sig に代入されない atom は、出てくるフィールドの列の型（根が 1 つに決まるとき）から決める
    /// - フィールドの列の型に合わない atom は E0316。決められない atom と、代入にない本体の atom は E0317
    /// - enum への代入、同じ名前への 2 回の代入、enum の階層に入る atom は E0316
    fn example_atoms(
        &mut self,
        assigns: &[ExampleAssign],
        body: Option<&TExpr>,
        decl_span: Span,
    ) -> Vec<(String, SigId)> {
        let mut order: Vec<String> = Vec::new();
        let mut root: HashMap<String, SigId> = HashMap::new();
        let mut targets: Vec<ExampleTarget> = Vec::new();
        let mut reported: HashSet<String> = HashSet::new();
        for a in assigns {
            if targets.contains(&a.target) {
                let name = match a.target {
                    ExampleTarget::Sig(s) => self.m.sig(s).name.clone(),
                    ExampleTarget::Field(f) => self.m.field(f).name.clone(),
                };
                self.error(
                    codes::EXAMPLE_MISMATCH,
                    a.span,
                    format!("「{name}」への代入が 2 回あります"),
                    format!("`{name}` is assigned twice"),
                );
            }
            targets.push(a.target);
            for t in &a.tuples {
                for x in t {
                    if let ExampleAtom::Named(n) = x
                        && !order.contains(n)
                    {
                        order.push(n.clone());
                    }
                }
            }
        }
        // sig への代入
        for a in assigns {
            let ExampleTarget::Sig(s) = a.target else {
                continue;
            };
            if self.m.sig(s).enum_kind == Some(EnumKind::Enum) {
                let name = self.m.sig(s).name.clone();
                self.error(
                    codes::EXAMPLE_MISMATCH,
                    a.span,
                    format!(
                        "enum「{name}」には代入できません（値は宣言で決まっています。値の名前を使ってください）"
                    ),
                    format!("enum `{name}` cannot be assigned; refer to its values by name"),
                );
                // 連鎖したエラーを出さないよう、atom は enum の階層に入れて報告済みにする
                for t in &a.tuples {
                    if let ExampleAtom::Named(n) = &t[0] {
                        root.entry(n.clone()).or_insert(s);
                        reported.insert(n.clone());
                    }
                }
                continue;
            }
            let r = self.m.root_of(s);
            for t in &a.tuples {
                match &t[0] {
                    ExampleAtom::Named(n) => self.place_atom(&mut root, n, r, a.span),
                    ExampleAtom::Sig(v) => {
                        if self.m.root_of(*v) != r {
                            let (vn, sn) =
                                (self.m.sig(*v).name.clone(), self.m.sig(s).name.clone());
                            self.error(
                                codes::EXAMPLE_MISMATCH,
                                a.span,
                                format!("「{vn}」は「{sn}」の階層の原子ではありません"),
                                format!("`{vn}` is not in the hierarchy of `{sn}`"),
                            );
                        }
                    }
                    ExampleAtom::Int(n) => {
                        let sn = self.m.sig(s).name.clone();
                        self.error(
                            codes::EXAMPLE_MISMATCH,
                            a.span,
                            format!("整数 {n} は sig「{sn}」の原子にはなりません（整数は整数のフィールドの値にだけ書けます）"),
                            format!("the integer {n} cannot be an atom of sig `{sn}` (integers can only be values of integer fields)"),
                        );
                    }
                }
            }
        }
        // フィールドへの代入: 列の型から、まだ決まっていない atom の根を決める。
        // 1 回で決まらないものは決まったものを使って繰り返さず、列の型が 1 つの根に決まるものだけを使う。
        for a in assigns {
            let ExampleTarget::Field(f) = a.target else {
                continue;
            };
            let cols = self.field_cols(f);
            for t in &a.tuples {
                for (j, x) in t.iter().enumerate() {
                    let ExampleAtom::Named(n) = x else {
                        continue;
                    };
                    if root.contains_key(n) {
                        continue;
                    }
                    if let Allowed::Roots(rs) = &cols[j]
                        && rs.len() == 1
                    {
                        root.insert(n.clone(), rs[0]);
                    }
                }
            }
        }
        // フィールドの列の型との照合
        for a in assigns {
            let ExampleTarget::Field(f) = a.target else {
                continue;
            };
            let cols = self.field_cols(f);
            let fname = self.m.field(f).name.clone();
            for t in &a.tuples {
                for (j, x) in t.iter().enumerate() {
                    let r = match x {
                        ExampleAtom::Named(n) => match root.get(n) {
                            Some(&r) => r,
                            None => continue,
                        },
                        ExampleAtom::Sig(v) => self.m.root_of(*v),
                        ExampleAtom::Int(n) => {
                            if j == 0 || !self.col_allows_int(f, j) {
                                self.error(
                                    codes::EXAMPLE_MISMATCH,
                                    a.span,
                                    format!(
                                        "フィールド「{fname}」の {} 列目の型に、整数 {n} は合いません",
                                        j + 1
                                    ),
                                    format!("the integer {n} does not fit column {} of field `{fname}`", j + 1),
                                );
                            }
                            continue;
                        }
                    };
                    let ok = match &cols[j] {
                        Allowed::Any => true,
                        Allowed::Roots(rs) => rs.contains(&r),
                        Allowed::NotSig => false,
                    };
                    if !ok {
                        let what = match x {
                            ExampleAtom::Named(n) => format!("`{n}"),
                            ExampleAtom::Sig(v) => self.m.sig(*v).name.clone(),
                            ExampleAtom::Int(n) => n.to_string(),
                        };
                        self.error(
                            codes::EXAMPLE_MISMATCH,
                            a.span,
                            format!(
                                "フィールド「{fname}」の {} 列目の型に、{what} は合いません",
                                j + 1
                            ),
                            format!("{what} does not fit column {} of field `{fname}`", j + 1),
                        );
                    }
                }
            }
        }
        // 決まらなかった atom
        for n in &order {
            if !root.contains_key(n) {
                // `--inst-from` の JSON には代入を書く場所がない。値の文字列は原子の名前に読まれる（整数の欄の `"3"` は整数でなく名前。Round 74）
                let (hint_ja, hint_en) = if self.inst_json_ctx {
                    (
                        "（`--inst-from` の JSON の文字列の値は、原子の名前に読まれます。整数のフィールドの値は、引用符なしの整数（`3`）で書きます。sig の原子は、`sigs` に書いた名前を使います）",
                        " (in the `--inst-from` JSON, a string value is read as an atom name: write the value of an integer field as a bare integer (`3`, not `\"3\"`), and use only the names listed in `sigs` for atoms)",
                    )
                } else {
                    ("", "")
                };
                self.error(
                    codes::EXAMPLE_ATOM_UNDECIDED,
                    decl_span,
                    format!(
                        "atom `{n} がどの sig に入るか決められません。sig への代入（`A = `{n}`）で書いてください{hint_ja}"
                    ),
                    format!("cannot tell which sig the atom `{n} belongs to; assign it to a sig (`A = `{n}`){hint_en}"),
                );
            }
        }
        // 本体の atom は代入に出てくるものだけ
        let mut missing: Vec<(String, Span)> = Vec::new();
        if let Some(body) = body {
            body.walk(&mut |e| {
                if let TExprKind::Atom(n) = &e.kind
                    && !order.contains(n)
                    && !missing.iter().any(|(m, _)| m == n)
                {
                    missing.push((n.clone(), e.span));
                }
            });
        }
        for (n, sp) in missing {
            self.error(
                codes::EXAMPLE_ATOM_UNDECIDED,
                sp,
                format!("atom `{n} は example の代入に出てきません"),
                format!("the atom `{n} does not appear in the assignments of the example"),
            );
        }
        // enum の階層には、名前をつけた atom を足せない
        for n in &order {
            if let Some(&r) = root.get(n)
                && self.m.sig(r).enum_kind == Some(EnumKind::Enum)
                && !reported.contains(n)
            {
                let sn = self.m.sig(r).name.clone();
                // `--inst-from` の JSON では、enum の値の名前にも `@` を付ける（grammar.md 20.10）。付けないと、ただの原子の名前に読まれる
                let (hint_ja, hint_en) = if self.inst_json_ctx {
                    (
                        format!(
                            "（`--inst-from` の JSON では、enum の値は `\"@{n}\"` のように `@` を付けて書きます）"
                        ),
                        format!(
                            " (in the `--inst-from` JSON, write the enum value as `\"@{n}\"`, with the `@`)"
                        ),
                    )
                } else {
                    (String::new(), String::new())
                };
                self.error(
                    codes::EXAMPLE_MISMATCH,
                    decl_span,
                    format!(
                        "atom `{n} は enum「{sn}」の階層に入りますが、enum の値は宣言で決まっています。値の名前を使ってください{hint_ja}"
                    ),
                    format!("the atom `{n} would be in enum `{sn}`, whose values are fixed; use a value name{hint_en}"),
                );
            }
        }
        order
            .into_iter()
            .filter_map(|n| root.get(&n).map(|&r| (n, r)))
            .collect()
    }

    fn place_atom(&mut self, root: &mut HashMap<String, SigId>, n: &str, r: SigId, span: Span) {
        match root.get(n) {
            Some(&old) if old != r => {
                let (a, b) = (self.m.sig(old).name.clone(), self.m.sig(r).name.clone());
                self.error(
                    codes::EXAMPLE_MISMATCH,
                    span,
                    format!("atom `{n} は別の階層の sig（{a} と {b}）に入っています"),
                    format!("the atom `{n} is in sigs of different hierarchies ({a} and {b})"),
                );
            }
            Some(_) => {}
            None => {
                root.insert(n.to_string(), r);
            }
        }
    }

    /// フィールド `f` の `j` 列目（持ち主を 0 列目とする）に整数を入れてよいか（Round 37）。
    fn col_allows_int(&self, f: FieldId, j: usize) -> bool {
        let fd = self.m.field(f);
        if j == 0 {
            return false;
        }
        match fd.ty.sort.rel() {
            Some(rt) => match rt.columns.get(j - 1) {
                Some(ColType::Univ) => true,
                Some(ColType::Atoms(set)) => set.contains(&Base::Int),
                None => false,
            },
            None => true,
        }
    }

    /// フィールド `f` の各列（持ち主を 0 列目とする）に入れてよい原子の種類。
    fn field_cols(&self, f: FieldId) -> Vec<Allowed> {
        let fd = self.m.field(f);
        let mut out = vec![Allowed::Roots(self.m.roots_of(fd.owner))];
        match fd.ty.sort.rel() {
            Some(rt) => {
                for c in &rt.columns {
                    out.push(match c {
                        ColType::Univ => Allowed::Any,
                        ColType::Atoms(set) => {
                            let mut rs: Vec<SigId> = Vec::new();
                            for b in set {
                                if let Base::Sig(s) = b
                                    && !rs.contains(s)
                                {
                                    rs.push(*s);
                                }
                            }
                            if rs.is_empty() {
                                Allowed::NotSig
                            } else {
                                Allowed::Roots(rs)
                            }
                        }
                    });
                }
            }
            None => out.resize(fd.arity, Allowed::Any),
        }
        out.resize(fd.arity, Allowed::Any);
        out
    }

    /// `` `A + `B -> `C `` のような atom の式を、組の集合に解く。
    /// `one sig`・enum の値の名前（`Paid` など）も、その原子を指すものとして書ける。
    fn atom_tuples(&mut self, e: &ast::Expr) -> Option<Vec<Vec<ExampleAtom>>> {
        let noun = if self.inst_ctx { "inst" } else { "example" };
        match &e.kind {
            ast::ExprKind::Atom(a) => Some(vec![vec![ExampleAtom::Named(a.clone())]]),
            // 整数は `inst` の整数のフィールドの値だけ（`example` では書けない。Round 37）
            ast::ExprKind::Int(n) if self.inst_ctx => Some(vec![vec![ExampleAtom::Int(*n)]]),
            ast::ExprKind::None => Some(Vec::new()),
            ast::ExprKind::Name(n)
                if self.sig_names.get(n).is_some_and(|&s| {
                    self.m.sig(s).mult == Some(SigMult::One) && !self.m.sig(s).is_subset()
                }) =>
            {
                Some(vec![vec![ExampleAtom::Sig(self.sig_names[n])]])
            }
            ast::ExprKind::Binary {
                op: ast::BinOp::Union,
                lhs,
                rhs,
            } => {
                let (a, b) = (self.atom_tuples(lhs), self.atom_tuples(rhs));
                let (mut a, b) = (a?, b?);
                a.extend(b);
                Some(a)
            }
            ast::ExprKind::Arrow { lhs, rhs, .. } => {
                let (a, b) = (self.atom_tuples(lhs), self.atom_tuples(rhs));
                let (a, b) = (a?, b?);
                let mut out = Vec::new();
                for x in &a {
                    for y in &b {
                        out.push([x.as_slice(), y.as_slice()].concat());
                    }
                }
                Some(out)
            }
            _ => {
                self.error(
                    codes::BAD_EXAMPLE_VALUE,
                    e.span,
                    format!("{noun} の値は atom（`` `A0 ``）と `one sig`・enum の値の名前{}を `+` と `->` でつないだ式で書いてください", if self.inst_ctx { "、整数" } else { "" }),
                    format!("an {noun} value must be built from atoms (`` `A0 ``) and names of `one` sigs or enum values{} with `+` and `->`", if self.inst_ctx { ", and integers" } else { "" }),
                );
                None
            }
        }
    }
}

/// `example` のフィールドの列に入れてよい原子の種類。
#[derive(Clone, Debug)]
enum Allowed {
    /// なんでもよい（`univ`）。
    Any,
    /// この根のどれか。
    Roots(Vec<SigId>),
    /// sig の原子ではない（整数・文字列だけの列）。
    NotSig,
}

/// 編集距離（Levenshtein）。
pub(crate) fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}
