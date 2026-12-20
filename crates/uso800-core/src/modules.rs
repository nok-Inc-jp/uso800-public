//! モジュール（`module`・`open`・`private`）と標準ライブラリ（Round 16。docs/spec/grammar.md 15 章）。
//!
//! 作り方: 仕様のファイルを構文解析したあと、型検査の前に、`open` したモジュールの宣言を 1 つの
//! `File`（平らな AST）に展開する。型検査・翻訳・Lean と Alloy への書き出しは、展開した結果だけを読む。
//!
//! - モジュールの宣言の名前には `別名/` を前につける（`open util/ordering[A]` なら `ordering/first`）。
//!   仕様の側からは、`first`（修飾なし）と `ordering/first`（別名つき）のどちらでも参照できる
//! - モジュールの引数（`module m[S]` の `S`）は、`open m[A]` の `A` に置き換える（名前の置き換え）
//! - `private` の宣言は、そのモジュールの中だけで見える
//! - 同じファイルを同じ引数で何度開いても、宣言は 1 つだけ（別名は共有する）
//! - モジュールの中の `check`・`run`・`test`・`example`・`option` は使わない（根の仕様のものだけが効く）
//! - 展開した宣言の位置（`span`）は、すべて `open` の位置に寄せる（モジュールの中の誤りは `open` の行に出る）

use std::collections::{HashMap, HashSet};

use uso800_syntax::ast::*;
use uso800_syntax::{Diagnostic, Span, codes};

/// 標準ライブラリ（バイナリに埋め込む）。パスは `open` に書くもの。
pub const STDLIB: &[(&str, &str)] = &[
    ("util/ordering", include_str!("stdlib/ordering.uso")),
    ("util/boolean", include_str!("stdlib/boolean.uso")),
    ("util/integer", include_str!("stdlib/integer.uso")),
    ("util/relation", include_str!("stdlib/relation.uso")),
    ("util/graph", include_str!("stdlib/graph.uso")),
];

/// 標準ライブラリのモジュールの本文。
pub fn stdlib_text(path: &str) -> Option<&'static str> {
    STDLIB.iter().find(|(p, _)| *p == path).map(|&(_, t)| t)
}

/// 読み込んだモジュールのファイル。
pub struct ModFile {
    /// 同じファイルかどうか（循環と二重の読み込みの判定）に使う識別子。
    pub id: String,
    /// 診断に出す名前。
    pub name: String,
    pub text: String,
}

pub enum ModError {
    /// ファイルがない（探した場所を持つ）。
    NotFound(String),
    /// この環境ではユーザーのファイルを開けない（理由を持つ）。
    Unavailable(String),
    /// 読めなかった。
    Io(String),
}

/// ユーザーのモジュール（標準ライブラリ以外）を読むもの。
pub trait ModuleSource {
    /// `importer` は `open` を書いたファイルの名前。`path` は `open` のパス（`sub/mod`）。
    fn load(&self, importer: &str, path: &str) -> Result<ModFile, ModError>;
}

/// ファイルシステムから読む（`open sub/mod` は、`open` を書いたファイルのあるフォルダの `sub/mod.uso`）。
pub struct FsSource;

impl ModuleSource for FsSource {
    fn load(&self, importer: &str, path: &str) -> Result<ModFile, ModError> {
        let base = std::path::Path::new(importer)
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let full = base.join(format!("{path}.uso"));
        let shown = full.to_string_lossy().into_owned();
        let read = std::fs::File::open(&full).and_then(|f| {
            crate::source_file::read_bounded(f, crate::source_file::MAX_SOURCE_BYTES).map_err(|e| {
                match e {
                    crate::source_file::SourceReadError::Io(e) => e,
                    crate::source_file::SourceReadError::TooLarge => {
                        std::io::Error::other(format!(
                            "大きすぎます（ソースの上限は {}）",
                            crate::source_file::MAX_SOURCE_LABEL
                        ))
                    }
                }
            })
        });
        match read {
            Ok(bytes) => {
                let id = std::fs::canonicalize(&full)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| shown.clone());
                Ok(ModFile {
                    id,
                    name: shown,
                    text: String::from_utf8_lossy(&bytes).into_owned(),
                })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(ModError::NotFound(shown)),
            Err(e) => Err(ModError::Io(format!("{shown}: {e}"))),
        }
    }
}

/// ユーザーのファイルを開けない環境（ブラウザ）。標準ライブラリだけが使える。
pub struct NoFiles;

impl ModuleSource for NoFiles {
    fn load(&self, _importer: &str, path: &str) -> Result<ModFile, ModError> {
        Err(ModError::Unavailable(path.to_string()))
    }
}

/// 展開した結果。
pub struct Resolved {
    pub file: File,
    pub diagnostics: Vec<Diagnostic>,
}

/// 展開が要るか（`open` か `module` がある）。
pub fn needs_resolution(file: &File) -> bool {
    file.decls
        .iter()
        .any(|d| matches!(d.kind, DeclKind::Open(_) | DeclKind::Module(_)))
}

/// `file`（ファイル名 `file_name`）の `open` を展開した 1 つの `File` を作る。
pub fn resolve(file: &File, file_name: &str, src: &dyn ModuleSource) -> Resolved {
    let mut r = Resolver {
        src,
        instances: Vec::new(),
        by_key: HashMap::new(),
        used_prefixes: HashSet::new(),
        all_sigs: HashSet::new(),
        force_exact: HashSet::new(),
        children: HashMap::new(),
        enums: HashSet::new(),
        stack: vec![(root_id(file_name), file_name.to_string())],
        diags: Vec::new(),
    };
    // ルートの `module` に引数があれば、そのままは解けない
    if let Some(Decl {
        kind: DeclKind::Module(m),
        span,
        ..
    }) = file.decls.first()
        && !m.params.is_empty()
    {
        r.err(
            codes::MODULE_MISPLACED,
            *span,
            format!(
                "引数つきのモジュール（`module {}[...]`）はそのままでは解けません。別のファイルから `open` してください",
                m.name.text
            ),
            format!(
                "a parameterized module (`module {}[...]`) cannot be solved by itself; `open` it from another file",
                m.name.text
            ),
        );
    }
    let root = r.process(file_name, file, HashMap::new(), "", None);
    let mut decls: Vec<Decl> = Vec::new();
    for inst in std::mem::take(&mut r.instances) {
        decls.extend(inst.decls);
    }
    decls.extend(root.decls);
    for d in &mut decls {
        if let DeclKind::Sig(sd) = &mut d.kind
            && sd.names.iter().any(|n| r.force_exact.contains(&n.text))
        {
            sd.force_exact = true;
        }
    }
    let mut diags = r.diags;
    diags.sort_by_key(|d| (d.span.start, d.code));
    diags.dedup_by(|a, b| a.code == b.code && a.span == b.span && a.message == b.message);
    Resolved {
        file: File { decls },
        diagnostics: diags,
    }
}

fn root_id(file_name: &str) -> String {
    std::fs::canonicalize(file_name)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| file_name.to_string())
}

// ---- 解決の本体 ----

struct Instance {
    prefix: String,
    decls: Vec<Decl>,
    /// 外から見える名前（修飾なしの名前 → 展開後の名前）。フィールド名は自分自身に対応する（下の注）。
    values: HashMap<String, String>,
    /// 外から見えるフィールド名。
    ///
    /// フィールド名には接頭辞をつけない。型検査が、持ち主の sig で同じ名前のフィールドを見分けるため
    /// （`b.content` は `b` の型で決まる）。`別名/f` は検査のうえ `f` にする。
    fields: HashSet<String>,
    /// `private` の名前（参照されたときの診断に使う）。
    private: HashSet<String>,
}

/// 1 つのファイルの中の名前の表。
#[derive(Default)]
struct Names {
    params: HashMap<String, String>,
    own_values: HashMap<String, String>,
    /// 別名 → `instances` の添字。
    aliases: HashMap<String, usize>,
    imports: HashMap<String, Vec<String>>,
    /// 開いたモジュールの `private` の名前 → 別名。
    private_imported: HashMap<String, String>,
}

struct Resolver<'a> {
    src: &'a dyn ModuleSource,
    instances: Vec<Instance>,
    by_key: HashMap<(String, Vec<String>), usize>,
    used_prefixes: HashSet<String>,
    /// 宣言された sig・enum の（展開後の）名前。
    all_sigs: HashSet<String>,
    force_exact: HashSet<String>,
    /// sig の `extends` の子（宣言の順。`bool` は `one sig`・enum の値か）。enum と `one sig` の順序に使う。
    children: HashMap<String, Vec<(String, bool)>>,
    /// enum の名前（展開後）。
    enums: HashSet<String>,
    /// 開いている最中のファイル（識別子, 表示名）。循環の判定。
    stack: Vec<(String, String)>,
    diags: Vec<Diagnostic>,
}

struct Processed {
    decls: Vec<Decl>,
    values: HashMap<String, String>,
    fields: HashSet<String>,
    private: HashSet<String>,
}

/// 展開後の名前 `expanded` の述語・関数・マクロの引数の数（見つからなければ `None`）。
fn decl_arity(inst: &[Instance], expanded: &str) -> Option<usize> {
    inst.iter()
        .flat_map(|i| i.decls.iter())
        .find_map(|d| match &d.kind {
            DeclKind::Pred(p) if p.name.text == expanded => {
                Some(p.params.iter().map(|v| v.names.len()).sum())
            }
            DeclKind::Fun(f) if f.name.text == expanded => {
                Some(f.params.iter().map(|v| v.names.len()).sum())
            }
            DeclKind::Macro(m) if m.name.text == expanded => Some(m.params.len()),
            _ => None,
        })
}

fn last_segment(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

impl Names {
    fn names_hint(&self) -> String {
        let mut v: Vec<&str> = self.aliases.keys().map(String::as_str).collect();
        v.sort_unstable();
        v.join("、")
    }

    /// 値（sig・フィールド・述語・関数・マクロ・表明・enum の値）の名前を解決する。見つからなければ `None`。
    fn value(
        &self,
        inst: &[Instance],
        name: &str,
        sp: Span,
        diags: &mut Vec<Diagnostic>,
    ) -> Option<String> {
        self.lookup(inst, name, sp, diags, false)
    }

    fn field(
        &self,
        inst: &[Instance],
        name: &str,
        sp: Span,
        diags: &mut Vec<Diagnostic>,
    ) -> Option<String> {
        self.lookup(inst, name, sp, diags, true)
    }

    fn lookup(
        &self,
        inst: &[Instance],
        name: &str,
        sp: Span,
        diags: &mut Vec<Diagnostic>,
        field: bool,
    ) -> Option<String> {
        if let Some((alias, n)) = name.rsplit_once('/') {
            let Some(&i) = self.aliases.get(alias) else {
                diags.push(
                    Diagnostic::error(
                        codes::MODULE_BAD_NAME,
                        sp,
                        format!(
                            "別名「{alias}」のモジュールを開いていません（`{name}`）。開いているのは: {}",
                            if self.aliases.is_empty() {
                                "なし".to_string()
                            } else {
                                self.names_hint()
                            }
                        ),
                        format!("no opened module has the alias `{alias}` (in `{name}`)"),
                    )
                    .with_found(format!("`{name}`")),
                );
                return None;
            };
            let m = &inst[i];
            if field {
                if m.fields.contains(n) {
                    return Some(n.to_string());
                }
            } else if let Some(x) = m.values.get(n) {
                return Some(x.clone());
            }
            if m.private.contains(n) {
                diags.push(private_error(name, sp));
            } else {
                diags.push(
                    Diagnostic::error(
                        codes::MODULE_BAD_NAME,
                        sp,
                        format!("モジュール「{alias}」に「{n}」という名前はありません"),
                        format!("module `{alias}` has no declaration named `{n}`"),
                    )
                    .with_found(format!("`{name}`")),
                );
            }
            return None;
        }
        // `x.f` の `f`（修飾なし）は、型検査が持ち主の型で決める
        if field {
            return None;
        }
        if let Some(a) = self.params.get(name) {
            return Some(a.clone());
        }
        if let Some(i) = self.own_values.get(name) {
            return Some(i.clone());
        }
        match self.imports.get(name) {
            Some(v) if v.len() == 1 => return Some(v[0].clone()),
            Some(v) if v.len() > 1 => {
                diags.push(
                    Diagnostic::error(
                        codes::MODULE_AMBIGUOUS,
                        sp,
                        format!(
                            "名前「{name}」は複数のモジュールにあり、どれか決められません（{}）。`別名/{name}` と書いてください",
                            v.join("、")
                        ),
                        format!(
                            "`{name}` exists in several opened modules ({}); write `alias/{name}`",
                            v.join(", ")
                        ),
                    )
                    .with_found(format!("`{name}`")),
                );
                return None;
            }
            _ => {}
        }
        if let Some(alias) = self.private_imported.get(name) {
            diags.push(private_error(&format!("{alias}/{name}"), sp));
        }
        None
    }
}

fn private_error(name: &str, sp: Span) -> Diagnostic {
    Diagnostic::error(
        codes::MODULE_PRIVATE,
        sp,
        format!("「{name}」は `private` なので、モジュールの外からは使えません"),
        format!("`{name}` is `private` and cannot be used outside its module"),
    )
    .with_found(format!("`{name}`"))
}

impl Resolver<'_> {
    fn err(&mut self, code: &'static str, sp: Span, ja: String, en: String) {
        self.diags.push(Diagnostic::error(code, sp, ja, en));
    }

    /// 1 つのファイルを展開する。`prefix` が空ならルート。`collapse` は宣言の位置を寄せる先（`open` の位置）。
    fn process(
        &mut self,
        name: &str,
        ast: &File,
        params: HashMap<String, String>,
        prefix: &str,
        collapse: Option<Span>,
    ) -> Processed {
        let internal = |n: &str| -> String {
            if prefix.is_empty() {
                n.to_string()
            } else {
                format!("{prefix}/{n}")
            }
        };
        let mut sc = Names {
            params,
            ..Names::default()
        };
        let mut private: HashSet<String> = HashSet::new();
        let mut own_fields: HashSet<String> = HashSet::new();
        let mut children_found: Vec<(String, String, bool)> = Vec::new();
        // 1. このファイルの宣言の名前
        for (k, d) in ast.decls.iter().enumerate() {
            let mut own = |n: &str, field: bool, sc: &mut Names| {
                // フィールド名には接頭辞をつけない（`Instance::fields` の注）
                let shown = if field { n.to_string() } else { internal(n) };
                sc.own_values.insert(n.to_string(), shown);
                if field {
                    own_fields.insert(n.to_string());
                }
                if d.private {
                    private.insert(n.to_string());
                }
            };
            match &d.kind {
                DeclKind::Sig(sd) => {
                    for n in &sd.names {
                        own(&n.text, false, &mut sc);
                        self.all_sigs.insert(internal(&n.text));
                    }
                    if let Some(p) = &sd.parent
                        && p.kind == ParentKind::Extends
                    {
                        let parent = sc
                            .own_values
                            .get(&p.name.text)
                            .cloned()
                            .unwrap_or_else(|| p.name.text.clone());
                        for n in &sd.names {
                            children_found.push((
                                parent.clone(),
                                internal(&n.text),
                                sd.mult == Some(SigMult::One),
                            ));
                        }
                    }
                    for f in &sd.fields {
                        for n in &f.names {
                            own(&n.text, true, &mut sc);
                        }
                    }
                }
                DeclKind::Enum(ed) => {
                    own(&ed.name.text, false, &mut sc);
                    self.all_sigs.insert(internal(&ed.name.text));
                    self.enums.insert(internal(&ed.name.text));
                    for v in &ed.variants {
                        own(&v.text, false, &mut sc);
                        self.all_sigs.insert(internal(&v.text));
                        children_found.push((internal(&ed.name.text), internal(&v.text), true));
                    }
                }
                DeclKind::Pred(p) => own(&p.name.text, false, &mut sc),
                DeclKind::Fun(f) => own(&f.name.text, false, &mut sc),
                DeclKind::Macro(m) => own(&m.name.text, false, &mut sc),
                DeclKind::Assert { name, .. } => own(&name.text, false, &mut sc),
                DeclKind::Module(m) if k != 0 => {
                    let sp = collapse.unwrap_or(d.span);
                    self.err(
                        codes::MODULE_MISPLACED,
                        sp,
                        format!(
                            "`module {}` はファイルの先頭に 1 つだけ書けます",
                            m.name.text
                        ),
                        format!(
                            "`module {}` must be the first declaration (only one per file)",
                            m.name.text
                        ),
                    );
                }
                _ => {}
            }
        }
        // 親の名前は、`extends` の親が別のモジュールの sig のときも解決済みの名前にする
        for (parent, child, one) in children_found {
            let parent = sc.own_values.get(&parent).cloned().unwrap_or(parent);
            self.children.entry(parent).or_default().push((child, one));
        }
        // 2. `open`
        for d in &ast.decls {
            if let DeclKind::Open(od) = &d.kind {
                let sp = collapse.unwrap_or(d.span);
                self.open(&mut sc, name, od, sp);
            }
        }
        // 3. 宣言の書き換え
        let mut decls: Vec<Decl> = Vec::new();
        {
            let mut rn = Renamer {
                sc: &sc,
                inst: &self.instances,
                diags: &mut self.diags,
                prefix,
                collapse,
                locals: Vec::new(),
            };
            for d in &ast.decls {
                if let Some(nd) = rn.decl(d) {
                    decls.push(nd);
                }
            }
        }
        let mut values = HashMap::new();
        for (n, i) in &sc.own_values {
            if !private.contains(n) {
                values.insert(n.clone(), i.clone());
            }
        }
        let fields: HashSet<String> = own_fields
            .into_iter()
            .filter(|n| !private.contains(n))
            .collect();
        Processed {
            decls,
            values,
            fields,
            private,
        }
    }

    /// `util/ordering` の引数が enum（または `one sig` の子だけを持つ sig）のとき、順序を宣言の順に決める制約
    /// （Alloy と同じ。`Ord.Lt = ^(A->B + B->C) + (A+B+C)->(その sig のほかの原子)`）。
    fn declaration_order(&self, prefix: &str, arg: &str, sp: Span) -> Option<Decl> {
        let kids = self.children.get(arg)?;
        if kids.is_empty() || kids.iter().any(|(_, one)| !one) {
            return None;
        }
        let e = |kind: ExprKind| Expr {
            kind,
            span: sp,
            paren: false,
        };
        let name = |n: &str| e(ExprKind::Name(n.to_string()));
        let union = |mut xs: Vec<Expr>| -> Option<Expr> {
            let first = if xs.is_empty() {
                return None;
            } else {
                xs.remove(0)
            };
            Some(xs.into_iter().fold(first, |acc, x| {
                e(ExprKind::Binary {
                    op: BinOp::Union,
                    lhs: Box::new(acc),
                    rhs: Box::new(x),
                })
            }))
        };
        let chain: Vec<Expr> = kids
            .windows(2)
            .map(|w| {
                e(ExprKind::Arrow {
                    lhs: Box::new(name(&w[0].0)),
                    lhs_mult: None,
                    rhs_mult: None,
                    rhs: Box::new(name(&w[1].0)),
                })
            })
            .collect();
        let mut parts: Vec<Expr> = Vec::new();
        if let Some(c) = union(chain) {
            parts.push(e(ExprKind::Unary {
                op: UnOp::Closure,
                expr: Box::new(c),
            }));
        }
        if !self.enums.contains(arg) {
            let all = union(kids.iter().map(|(k, _)| name(k)).collect())?;
            let all2 = union(kids.iter().map(|(k, _)| name(k)).collect())?;
            parts.push(e(ExprKind::Arrow {
                lhs: Box::new(all),
                lhs_mult: None,
                rhs_mult: None,
                rhs: Box::new(e(ExprKind::Binary {
                    op: BinOp::Diff,
                    lhs: Box::new(name(arg)),
                    rhs: Box::new(all2),
                })),
            }));
        }
        let rhs = union(parts).unwrap_or_else(|| e(ExprKind::None));
        let lt = e(ExprKind::Field {
            base: Box::new(name(&format!("{prefix}/Ord"))),
            field: Ident {
                text: "Lt".to_string(),
                span: sp,
            },
            primed: false,
        });
        let eq = e(ExprKind::Binary {
            op: BinOp::Eq,
            lhs: Box::new(lt),
            rhs: Box::new(rhs),
        });
        Some(Decl {
            kind: DeclKind::Invariant {
                name: None,
                body: Block {
                    exprs: vec![eq],
                    span: sp,
                },
            },
            span: sp,
            private: false,
            imported: true,
        })
    }

    fn open(&mut self, sc: &mut Names, importer: &str, od: &OpenDecl, sp: Span) {
        let path = od.path.text.as_str();
        let file = match stdlib_text(path) {
            Some(t) => Ok(ModFile {
                id: format!("<stdlib>/{path}"),
                name: format!("<stdlib>/{path}"),
                text: t.to_string(),
            }),
            None => self.src.load(importer, path),
        };
        let file = match file {
            Ok(f) => f,
            Err(ModError::NotFound(at)) => {
                // 標準ライブラリの一覧は STDLIB から作る（手で書くと、足したときにずれる）
                let std_hint = if path.starts_with("util/") {
                    let names: Vec<&str> = STDLIB.iter().map(|(p, _)| *p).collect();
                    format!("（標準ライブラリは {} です）", names.join("・"))
                } else {
                    String::new()
                };
                self.err(
                    codes::MODULE_NOT_FOUND,
                    sp,
                    format!("モジュール `{path}` のファイル `{at}` が見つかりません{std_hint}"),
                    format!("module `{path}`: file `{at}` not found"),
                );
                return;
            }
            Err(ModError::Unavailable(p)) => {
                self.err(
                    codes::MODULE_UNAVAILABLE,
                    sp,
                    format!(
                        "この環境では、標準ライブラリ（util/ordering など）以外のモジュール `{p}` は開けません（ブラウザは 1 ファイルの仕様だけを扱います。仕様を 1 つのファイルにまとめてください）"
                    ),
                    format!(
                        "module `{p}` cannot be opened here: only the standard library (util/ordering, ...) is available (the browser handles a single file; put the spec in one file)"
                    ),
                );
                return;
            }
            Err(ModError::Io(msg)) => {
                self.err(
                    codes::MODULE_NOT_FOUND,
                    sp,
                    format!("モジュール `{path}` を読めません: {msg}"),
                    format!("cannot read module `{path}`: {msg}"),
                );
                return;
            }
        };
        if let Some(pos) = self.stack.iter().position(|(i, _)| *i == file.id) {
            let mut chain: Vec<String> = self.stack[pos..].iter().map(|(_, n)| n.clone()).collect();
            chain.push(file.name.clone());
            self.err(
                codes::MODULE_CYCLE,
                sp,
                format!("`open` が循環しています: {}", chain.join(" → ")),
                format!("circular `open`: {}", chain.join(" -> ")),
            );
            return;
        }
        let parsed = uso800_syntax::parse(&file.name, &file.text);
        if parsed.has_errors() {
            for d in parsed.diagnostics.iter().filter(|d| d.is_error()) {
                let (line, col) = parsed.line_index.position(d.span.start);
                let mut nd = Diagnostic::error(
                    d.code,
                    sp,
                    format!(
                        "モジュール `{path}`（{}）の {line}:{col}: {}",
                        file.name, d.message
                    ),
                    format!(
                        "module `{path}` ({}) at {line}:{col}: {}",
                        file.name, d.message_en
                    ),
                );
                nd.expected.clone_from(&d.expected);
                nd.found.clone_from(&d.found);
                self.diags.push(nd);
            }
            return;
        }
        let hdr: Option<&ModuleDecl> = match parsed.file.decls.first() {
            Some(Decl {
                kind: DeclKind::Module(m),
                ..
            }) => Some(m),
            _ => None,
        };
        let want = hdr.map_or(0, |m| m.params.len());
        if od.args.len() != want {
            self.err(
                codes::MODULE_ARGS,
                sp,
                format!(
                    "モジュール `{path}` の引数は {want} 個ですが、{} 個渡されています",
                    od.args.len()
                ),
                format!(
                    "module `{path}` takes {want} argument(s) but {} were given",
                    od.args.len()
                ),
            );
            return;
        }
        // 引数（sig の名前）を、この場所の名前で解決する
        let mut args: Vec<String> = Vec::new();
        for a in &od.args {
            let resolved = sc
                .value(&self.instances, &a.text, sp, &mut self.diags)
                .unwrap_or_else(|| a.text.clone());
            if !self.all_sigs.contains(&resolved) {
                self.err(
                    codes::MODULE_ARGS,
                    sp,
                    format!(
                        "モジュール `{path}` の引数「{}」は sig（または enum）の名前ではありません",
                        a.text
                    ),
                    format!(
                        "argument `{}` of module `{path}` is not a sig (or enum) name",
                        a.text
                    ),
                );
                return;
            }
            args.push(resolved);
        }
        if let Some(h) = hdr {
            for (p, a) in h.params.iter().zip(&args) {
                if p.exactly {
                    self.force_exact.insert(a.clone());
                }
            }
        }
        let key = (file.id.clone(), args.clone());
        let idx = if let Some(&i) = self.by_key.get(&key) {
            i
        } else {
            let want_prefix = od
                .alias
                .as_ref()
                .map_or_else(|| last_segment(path).to_string(), |a| a.text.clone());
            let mut prefix = want_prefix.clone();
            let mut n = 2;
            while !self.used_prefixes.insert(prefix.clone()) {
                prefix = format!("{want_prefix}_{n}");
                n += 1;
            }
            let params: HashMap<String, String> = hdr
                .map(|h| {
                    h.params
                        .iter()
                        .map(|p| p.name.text.clone())
                        .zip(args.iter().cloned())
                        .collect()
                })
                .unwrap_or_default();
            self.stack.push((file.id.clone(), file.name.clone()));
            let p = self.process(&file.name, &parsed.file, params, &prefix, Some(sp));
            self.stack.pop();
            let mut p = p;
            if file.id == "<stdlib>/util/ordering" {
                // 順序の sig（`Ord`）に印をつける（翻訳が、順序を番号の順に固定してよい sig を見分ける）
                let ord = format!("{prefix}/Ord");
                for d in &mut p.decls {
                    if let DeclKind::Sig(sd) = &mut d.kind
                        && sd.names.len() == 1
                        && sd.names[0].text == ord
                    {
                        sd.order_ord = true;
                    }
                }
                if let Some(d) = self.declaration_order(&prefix, &args[0], sp) {
                    p.decls.push(d);
                }
            }
            self.instances.push(Instance {
                prefix,
                decls: p.decls,
                values: p.values,
                fields: p.fields,
                private: p.private,
            });
            let i = self.instances.len() - 1;
            self.by_key.insert(key, i);
            i
        };
        // 別名
        let aliases: Vec<String> = match &od.alias {
            Some(a) => vec![a.text.clone()],
            None => vec![last_segment(path).to_string(), path.to_string()],
        };
        for (k, al) in aliases.iter().enumerate() {
            match sc.aliases.get(al) {
                Some(&j) if j != idx => {
                    // 既定の別名（パス全体）のぶつかりは、最後の部分のほうで報告する
                    if od.alias.is_some() || k == 0 {
                        self.err(
                            codes::MODULE_NAME_CLASH,
                            sp,
                            format!(
                                "別名「{al}」はすでに別のモジュール（{}）に使われています。`open {path}[...] as 別の名前` と書いてください",
                                self.instances[j].prefix
                            ),
                            format!(
                                "alias `{al}` is already used by another module ({}); write `open {path}[...] as other`",
                                self.instances[j].prefix
                            ),
                        );
                    }
                }
                Some(_) => {}
                None => {
                    sc.aliases.insert(al.clone(), idx);
                }
            }
        }
        // 修飾なしで見える名前
        let m = &self.instances[idx];
        let alias0 = aliases[0].clone();
        for (n, i) in &m.values {
            let v = sc.imports.entry(n.clone()).or_default();
            if !v.contains(i) {
                v.push(i.clone());
            }
        }
        for n in &m.private {
            sc.private_imported
                .entry(n.clone())
                .or_insert_with(|| alias0.clone());
        }
    }
}

// ---- 名前の書き換え ----

struct Renamer<'s> {
    sc: &'s Names,
    inst: &'s [Instance],
    diags: &'s mut Vec<Diagnostic>,
    prefix: &'s str,
    collapse: Option<Span>,
    locals: Vec<Vec<String>>,
}

impl Renamer<'_> {
    fn sp(&self, s: &mut Span) {
        if let Some(c) = self.collapse {
            *s = c;
        }
    }

    fn is_local(&self, n: &str) -> bool {
        self.locals.iter().any(|f| f.iter().any(|x| x == n))
    }

    fn bind(&mut self, n: &str) {
        if let Some(f) = self.locals.last_mut() {
            f.push(n.to_string());
        }
    }

    /// 宣言する名前（このモジュールの接頭辞をつける）。
    fn def(&self, id: &mut Ident) {
        self.sp(&mut id.span);
        if !self.prefix.is_empty() {
            id.text = format!("{}/{}", self.prefix, id.text);
        }
    }

    fn plain(&self, id: &mut Ident) {
        self.sp(&mut id.span);
    }

    /// `name[args]`（引数 `n` 個）を列の演算として残すか（上の `Call` の注）。
    fn keeps_seq_op(&self, name: &Ident, n: usize) -> bool {
        if name.text.contains('/')
            || self.is_local(&name.text)
            || self.sc.own_values.contains_key(&name.text)
            || !crate::typeck::seq_op_with_arity(&name.text, n)
        {
            return false;
        }
        // 開いたモジュールの中で、修飾なしの名前が指す宣言の引数の数
        let Some(targets) = self.sc.imports.get(&name.text) else {
            return false;
        };
        !targets.iter().any(|t| decl_arity(self.inst, t) == Some(n))
    }

    fn value_ref(&mut self, id: &mut Ident) {
        let at = self.collapse.unwrap_or(id.span);
        self.sp(&mut id.span);
        if let Some(n) = self.sc.value(self.inst, &id.text, at, self.diags) {
            id.text = n;
        }
    }

    fn field_ref(&mut self, id: &mut Ident) {
        let at = self.collapse.unwrap_or(id.span);
        self.sp(&mut id.span);
        if let Some(n) = self.sc.field(self.inst, &id.text, at, self.diags) {
            id.text = n;
        }
    }

    fn block(&mut self, b: &mut Block) {
        self.sp(&mut b.span);
        for e in &mut b.exprs {
            self.expr(e);
        }
    }

    /// 引数・量化子・内包の変数の宣言（前の名前は、あとの宣言の型の中で使える）。
    fn vardecls(&mut self, ds: &mut [VarDecl]) {
        for vd in ds {
            self.sp(&mut vd.span);
            self.expr(&mut vd.ty);
            for n in &mut vd.names {
                self.sp(&mut n.span);
                let t = n.text.clone();
                self.bind(&t);
            }
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        self.sp(&mut e.span);
        let at = self.collapse.unwrap_or(e.span);
        match &mut e.kind {
            ExprKind::Name(n) => {
                if !self.is_local(n)
                    && let Some(x) = self.sc.value(self.inst, n, at, self.diags)
                {
                    *n = x;
                }
            }
            ExprKind::Int(_)
            | ExprKind::Str(_)
            | ExprKind::Atom(_)
            | ExprKind::Univ
            | ExprKind::None
            | ExprKind::Iden => {}
            ExprKind::Field { base, field, .. } => {
                self.expr(base);
                self.field_ref(field);
            }
            ExprKind::Prime(x) => self.expr(x),
            ExprKind::Call { name, args } => {
                // 開いたモジュールの名前（`util/ordering` の `first` など）と、引数の数が合う列の演算
                // （`first[s]`）が同じ名前で、モジュールの宣言とは引数の数が違うなら、書き換えずに
                // 型検査に任せる（列の演算になる）。Alloy が引数で見分けるのと同じ考え方
                if !self.keeps_seq_op(name, args.len()) {
                    self.value_ref(name);
                }
                for a in args {
                    self.expr(a);
                }
            }
            ExprKind::Unary { expr, .. } | ExprKind::Mult { expr, .. } => self.expr(expr),
            ExprKind::Binary { lhs, rhs, .. } | ExprKind::Arrow { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::IfElse { cond, then, else_ } => {
                self.expr(cond);
                self.expr(then);
                self.expr(else_);
            }
            ExprKind::Quant { decls, body, .. } | ExprKind::Comprehension { decls, body } => {
                self.locals.push(Vec::new());
                self.vardecls(decls);
                self.expr(body);
                self.locals.pop();
            }
            ExprKind::Let { bindings, body } => {
                self.locals.push(Vec::new());
                for b in bindings {
                    self.expr(&mut b.value);
                    self.sp(&mut b.name.span);
                    let t = b.name.text.clone();
                    self.bind(&t);
                }
                self.expr(body);
                self.locals.pop();
            }
            ExprKind::Block(es) => {
                for x in es {
                    self.expr(x);
                }
            }
        }
    }

    fn scope(&mut self, s: &mut Scope) {
        self.sp(&mut s.span);
        if let Some((_, sp)) = &mut s.default {
            self.sp(sp);
        }
        for it in &mut s.items {
            self.sp(&mut it.span);
            if let ScopeTarget::Sig(id) = &mut it.target {
                self.value_ref(id);
            }
        }
        if let Some(i) = &mut s.inst {
            self.plain(i);
        }
    }

    /// 宣言を書き換える。モジュールの中の `check` などは捨てる（`None`）。
    fn decl(&mut self, d: &Decl) -> Option<Decl> {
        let in_module = self.collapse.is_some();
        let mut d = d.clone();
        self.sp(&mut d.span);
        d.imported = in_module;
        match &mut d.kind {
            // 仕様のファイル自身の `module`・`open` は残す（型検査は読み飛ばす。diff_spec が構造の変化として見る）
            DeclKind::Module(_) | DeclKind::Open(_) => {
                if in_module {
                    return None;
                }
            }
            DeclKind::Check(_)
            | DeclKind::Run(_)
            | DeclKind::TestExpect(_)
            | DeclKind::Example(_)
            | DeclKind::Inst(_)
            | DeclKind::RelAssert(_)
            | DeclKind::TestSuite(_)
            | DeclKind::Refines(_)
            | DeclKind::Option(_)
                if in_module =>
            {
                return None;
            }
            DeclKind::Sig(sd) => {
                for n in &mut sd.names {
                    self.def(n);
                }
                if let Some(p) = &mut sd.parent {
                    self.value_ref(&mut p.name);
                    for m in &mut p.more {
                        self.value_ref(m);
                    }
                }
                for f in &mut sd.fields {
                    self.sp(&mut f.span);
                    for n in &mut f.names {
                        self.plain(n);
                    }
                    self.expr(&mut f.ty);
                }
            }
            DeclKind::Enum(ed) => {
                self.def(&mut ed.name);
                for v in &mut ed.variants {
                    self.def(v);
                }
            }
            DeclKind::Init(b) => self.block(b),
            DeclKind::Invariant { name, body } => {
                if let Some(n) = name {
                    self.def(n);
                }
                self.block(body);
            }
            DeclKind::Pred(p) => {
                self.def(&mut p.name);
                self.locals.push(Vec::new());
                self.vardecls(&mut p.params);
                self.block(&mut p.body);
                self.locals.pop();
            }
            DeclKind::Fun(f) => {
                self.def(&mut f.name);
                self.locals.push(Vec::new());
                self.vardecls(&mut f.params);
                self.expr(&mut f.ret);
                self.block(&mut f.body);
                self.locals.pop();
            }
            DeclKind::Macro(m) => {
                self.def(&mut m.name);
                self.locals.push(Vec::new());
                for p in &mut m.params {
                    self.sp(&mut p.span);
                    let t = p.text.clone();
                    self.bind(&t);
                }
                self.expr(&mut m.body);
                self.locals.pop();
            }
            DeclKind::Action(a) => {
                self.def(&mut a.name);
                self.locals.push(Vec::new());
                self.vardecls(&mut a.params);
                self.block(&mut a.body);
                self.locals.pop();
            }
            DeclKind::Assert { name, body } => {
                self.def(name);
                self.block(body);
            }
            DeclKind::Check(c) => {
                match &mut c.target {
                    CheckTarget::Name(i) | CheckTarget::Inductive(i) => self.value_ref(i),
                    CheckTarget::Deadlock(sp) => self.sp(sp),
                    CheckTarget::Block(b) => self.block(b),
                }
                if let Some(s) = &mut c.scope {
                    self.scope(s);
                }
            }
            DeclKind::Run(r) => {
                if let Some(n) = &mut r.name {
                    self.value_ref(n);
                }
                if let Some(b) = &mut r.body {
                    self.block(b);
                }
                if let Some(s) = &mut r.scope {
                    self.scope(s);
                }
            }
            DeclKind::TestExpect(t) => {
                for c in &mut t.cases {
                    self.sp(&mut c.span);
                    self.plain(&mut c.name);
                    self.block(&mut c.body);
                    if let Some(s) = &mut c.scope {
                        self.scope(s);
                    }
                }
            }
            DeclKind::Example(ex) => {
                self.plain(&mut ex.name);
                self.block(&mut ex.body);
                for a in &mut ex.assignments {
                    self.sp(&mut a.span);
                    self.value_ref(&mut a.name);
                    self.expr(&mut a.value);
                }
            }
            DeclKind::Inst(ix) => {
                self.plain(&mut ix.name);
                for it in &mut ix.items {
                    self.sp(&mut it.span);
                    self.value_ref(&mut it.name);
                    self.expr(&mut it.value);
                }
            }
            DeclKind::RelAssert(r) => {
                if let Some(l) = &mut r.label {
                    self.plain(l);
                }
                self.expr(&mut r.p);
                self.expr(&mut r.q);
                if let Some(s) = &mut r.scope {
                    self.scope(s);
                }
            }
            DeclKind::TestSuite(t) => {
                self.value_ref(&mut t.pred);
                let items = std::mem::take(&mut t.items);
                t.items = items.iter().filter_map(|x| self.decl(x)).collect();
            }
            DeclKind::Refines(r) => {
                // 詳細化の宣言は、具象の側の名前（`map` の式・引数の式）だけを書き換える
                self.sp(&mut r.path_span);
                for it in &mut r.items {
                    match it {
                        RefineItem::Map(m) => {
                            self.sp(&mut m.span);
                            self.locals.push(Vec::new());
                            let this = m
                                .binder
                                .as_ref()
                                .map_or_else(|| "this".to_string(), |b| b.text.clone());
                            self.bind(&this);
                            self.expr(&mut m.value);
                            self.locals.pop();
                        }
                        RefineItem::Action(a) => {
                            self.sp(&mut a.span);
                            self.value_ref(&mut a.name);
                            self.locals.push(Vec::new());
                            for p in &a.params {
                                let t = p.text.clone();
                                self.bind(&t);
                            }
                            if let RefineActionKind::Simulates { args, .. } = &mut a.kind {
                                for e in args {
                                    self.expr(e);
                                }
                            }
                            self.locals.pop();
                        }
                    }
                }
            }
            DeclKind::Option(o) => {
                self.plain(&mut o.name);
                match &mut o.value {
                    Some(OptionValue::Name(i)) => self.plain(i),
                    Some(OptionValue::Int(_, sp)) => self.sp(sp),
                    None => {}
                }
            }
        }
        Some(d)
    }
}
