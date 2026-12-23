//! 参照の仕様に対するテスト（Forge の wheat・Examplar の chaff の考え方。Round 26。grammar.md の 23 章）。
//!
//! `uso800 test spec.uso --against reference.uso`: `spec.uso` に書いたテスト（`example`・`test expect`・
//! `assert P is … Q`・`test suite for P { … }`）を、仕様自身と、人が承認した参照の仕様の両方で実行して、
//! テストごとに結果が一致するかを報告する。食い違ったら、解（反例・例）を持つ側の証拠をつける。
//!
//! # 名前の解決（すべて [案]）
//!
//! テストは仕様のソースのまま、参照のソースに**移植**して解く。参照のソースは、自分のテスト・example を空白にして、
//! 後ろに仕様のテスト 1 つ（`test suite` なら全体）を足し、型検査を通す。
//!
//! - テストが使う述語・関数・sig・フィールドなどの名前は、**参照の宣言**に解決される（仕様の同名の宣言は使わない）。
//! - 仕様にだけある補助の述語・関数・`let`・`inst`（テストから、それらが呼ぶものまで、名前でたどれるもの）は、
//!   参照に同じ名前の宣言がなければ、そのまま持ち込む。
//! - 参照にない名前（E0303）は `E0370`、名前はあるが型・引数の数・スコープなどが合わない（それ以外の型の誤り）は `E0371`。
//!   どちらもそのテストだけが `unresolved` になり、ほかのテストは続ける。
//!
//! # 変異（chaff）
//!
//! `mutants` を指定すると、参照の仕様を小さく変えた変異を作り、参照で合格するテストのどれかが変異で不合格に
//! なれば「殺した」とする。殺せなかった変異は、意味が変わらない変異（等価）かもしれない（安く見分ける方法はない）。
//! 変異は `mutants` モジュール。種と文書の順で決まる（同じ入力・同じ種なら同じ変異）。

pub mod mutants;

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::Serialize;
use uso800_sat::SatBackend;
use uso800_syntax::ast::{Decl, DeclKind};
use uso800_syntax::diag::SpanJson;
use uso800_syntax::lexer::lex;
use uso800_syntax::token::{Tok, Token};
use uso800_syntax::{DiagnosticJson, LineIndex, Severity, Span, codes};

use crate::result::{
    BoundsJson, CoreJson, ResultBody, SCHEMA_VERSION, SourceInfo, Status, TestEntryJson,
    TestOutcome, visit_tests,
};
use crate::typeck;

/// 変異の個数の上限（`mutants` に指定できる最大。CLI・MCP とも）。
pub const MAX_MUTANTS: usize = 200;

/// 仕様 1 つ分のソース。`name` は結果に出すファイル名（`open` の相対パスの基準にもなる）。
#[derive(Clone, Copy, Debug)]
pub struct SourceText<'a> {
    pub name: &'a str,
    pub text: &'a str,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// 作る変異の個数（0 なら変異しない）。
    pub mutants: usize,
    /// 変異を選ぶ種（同じ種なら同じ変異）。
    pub seed: u64,
}

/// 片側（仕様か参照）での 1 件の結果。
#[derive(Clone, Debug, Serialize)]
pub struct SideJson {
    pub outcome: TestOutcome,
    pub status: Status,
    /// どこまで調べたか（結果 JSON の `bounds`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<BoundsJson>,
    /// `assert P is … Q` の判定（`holds`・`counterexample`・`consistent`・`vacuous`・`inconsistent`・`unknown`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation_verdict: Option<&'static str>,
    /// 矛盾の原因（`unsat`・`theorem` が通ったとき、`example` が通らないとき）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub core: Option<CoreJson>,
}

impl SideJson {
    fn of(e: &TestEntryJson) -> SideJson {
        SideJson {
            outcome: e.outcome,
            status: e.status,
            bounds: e.bounds.clone(),
            relation_verdict: e.relation.as_ref().map(|r| r.verdict),
            core: e.core.clone(),
        }
    }
}

/// 食い違いの証拠（解を持つ側のインスタンスかトレース）。
#[derive(Clone, Debug, Serialize)]
pub struct WitnessJson {
    /// `spec` か `reference`（その側の仕様で、解として検算済み）。
    pub side: &'static str,
    pub result: ResultBody,
}

/// テスト 1 件の比較。
#[derive(Clone, Debug, Serialize)]
pub struct AgainstTestJson {
    pub name: String,
    /// `sat` / `unsat` / `theorem` / `example`。
    pub expect: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suite: Option<String>,
    /// `assert P is … Q` のテストなら、関係（`sufficient`・`necessary`・`consistent`・`inconsistent`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation: Option<&'static str>,
    /// 仕様のファイルでの位置（1 始まり）。
    pub line: usize,
    pub col: usize,
    pub spec: SideJson,
    /// 参照での結果。参照で実行できなかったとき（`unresolved`）は省く。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<SideJson>,
    /// `agree`（同じ結果）・`disagree`（食い違い）・`inconclusive`（どちらかが決着しなかった）・`unresolved`（参照で実行できない）。
    pub verdict: &'static str,
    /// `disagree` のとき、このテストの式についての向き。`spec_allows_more`（参照が許さない解を仕様は許す）・
    /// `spec_allows_less`（参照が許す解を仕様は許さない）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub witness: Option<WitnessJson>,
    /// `unresolved` の理由（E0370・E0371）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<DiagnosticJson>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct AgainstSummary {
    pub total: usize,
    pub agree: usize,
    pub disagree: usize,
    pub inconclusive: usize,
    pub unresolved: usize,
    /// 仕様で合格・不合格・決着しなかった件数（参照とは関係なく、テストそのものの結果）。
    pub spec_pass: usize,
    pub spec_fail: usize,
    pub spec_skipped: usize,
}

/// 変異 1 つの結果。
#[derive(Clone, Debug, Serialize)]
pub struct MutantJson {
    /// 1 から数える（文書の順）。
    pub id: usize,
    pub operator: &'static str,
    /// 変異した宣言の種類・名前。
    pub decl_kind: &'static str,
    pub decl_name: String,
    /// 変異の説明（1 行）。
    pub description: String,
    pub description_en: String,
    /// 参照のファイルでの位置。
    pub line: usize,
    pub col: usize,
    pub original: String,
    pub replacement: String,
    /// `killed`（参照で合格するテストが変異で不合格になった）か `survived`。
    pub status: &'static str,
    /// 殺したテスト（最初の 1 つ。仕様のファイルでの名前）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub killed_by: Option<String>,
    /// 変異のもとで決着しなかったテストの数（0 でないとき、生き残りは決めきれていない）。
    #[serde(skip_serializing_if = "is_zero")]
    pub inconclusive_tests: usize,
    /// 生き残りの注意（意味が変わらない変異かもしれない）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Serialize)]
pub struct MutationJson {
    pub seed: u64,
    /// 指定された個数。
    pub requested: usize,
    /// 変異の候補の数（型検査を通るか確かめる前）。
    pub candidates: usize,
    /// 型検査を通らず捨てた候補の数（候補を選ぶ順に確かめたぶんだけ）。
    pub invalid: usize,
    /// 実際に試した変異の数。
    pub tested: usize,
    pub killed: usize,
    pub survived: usize,
    /// `killed / tested`（試した変異がなければ省く）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    /// 変異を殺せる、参照で合格したテストの数。
    pub baseline_tests: usize,
    pub mutants: Vec<MutantJson>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgainstReport {
    pub schema_version: &'static str,
    /// `ok`（比べられた）・`spec_error`（仕様を読めない）・`reference_error`（参照を読めない）。
    pub status: &'static str,
    pub spec: String,
    pub reference: String,
    pub tests: Vec<AgainstTestJson>,
    pub summary: AgainstSummary,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<DiagnosticJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mutation: Option<MutationJson>,
}

impl AgainstReport {
    fn failed(
        status: &'static str,
        spec: &str,
        reference: &str,
        diagnostics: Vec<DiagnosticJson>,
    ) -> AgainstReport {
        AgainstReport {
            schema_version: SCHEMA_VERSION,
            status,
            spec: spec.to_string(),
            reference: reference.to_string(),
            tests: Vec::new(),
            summary: AgainstSummary::default(),
            diagnostics,
            mutation: None,
        }
    }

    /// 終了コード（CLI と同じ。`0` 全部一致、`1` 食い違いあり、`2` 仕様・参照のエラーか参照で実行できないテストがある、
    /// `3` 決着しなかったテストがある）。いちばん大きい値。
    pub fn exit_code(&self) -> u8 {
        if self.status != "ok" {
            return 2;
        }
        let mut code = 0u8;
        for t in &self.tests {
            code = code.max(match t.verdict {
                "agree" => 0,
                "disagree" => 1,
                "unresolved" => 2,
                _ => 3,
            });
        }
        code
    }
}

fn diag(
    code: &str,
    severity: Severity,
    ja: String,
    en: String,
    file: &str,
    index: &LineIndex,
    span: Span,
) -> DiagnosticJson {
    let r = index.resolve(span);
    DiagnosticJson {
        code: code.to_string(),
        severity,
        message: ja,
        message_en: en,
        span: SpanJson {
            file: file.to_string(),
            line: r.line,
            col: r.col,
            end_line: r.end_line,
            end_col: r.end_col,
        },
        expected: None,
        found: None,
        fix: None,
    }
}

fn is_test_decl(d: &Decl) -> bool {
    matches!(
        d.kind,
        DeclKind::TestExpect(_)
            | DeclKind::Example(_)
            | DeclKind::RelAssert(_)
            | DeclKind::TestSuite(_)
    )
}

/// 範囲の文字を空白にする（改行は残す。位置が変わらない）。
fn blank(src: &str, spans: &[Span]) -> String {
    let mut bytes = src.as_bytes().to_vec();
    for sp in spans {
        let end = sp.end.min(bytes.len());
        for b in bytes.iter_mut().take(end).skip(sp.start.min(end)) {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    // 範囲は文字の境界から境界までなので、1 バイトずつ空白にしても UTF-8 のまま
    String::from_utf8(bytes).unwrap_or_else(|_| src.to_string())
}

/// 仕様の中で、名前で引ける「持ち込める補助」の宣言（述語・関数・`let`・`inst`）の名前。
fn helper_name(d: &Decl) -> Option<&str> {
    match &d.kind {
        DeclKind::Pred(p) => Some(&p.name.text),
        DeclKind::Fun(f) => Some(&f.name.text),
        DeclKind::Macro(m) => Some(&m.name.text),
        DeclKind::Inst(i) => Some(&i.name.text),
        _ => None,
    }
}

/// 参照が宣言している名前（これと同じ名前の補助は持ち込まない）。
fn defined_names(file: &uso800_syntax::ast::File) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for d in file.decls.iter().filter(|d| !d.imported) {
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
            DeclKind::Pred(p) => {
                out.insert(p.name.text.clone());
            }
            DeclKind::Fun(f) => {
                out.insert(f.name.text.clone());
            }
            DeclKind::Macro(m) => {
                out.insert(m.name.text.clone());
            }
            DeclKind::Action(a) => {
                out.insert(a.name.text.clone());
            }
            DeclKind::Inst(i) => {
                out.insert(i.name.text.clone());
            }
            DeclKind::Assert { name, .. } => {
                out.insert(name.text.clone());
            }
            _ => {}
        }
    }
    out
}

fn idents_in(toks: &[Token], span: Span) -> Vec<&str> {
    toks.iter()
        .filter(|t| t.span.start >= span.start && t.span.end <= span.end)
        .filter_map(|t| match &t.kind {
            Tok::Ident(s) => Some(s.as_str()),
            _ => None,
        })
        .collect()
}

/// 述語・関数の引数の型の書き方（名前ごと。`[u: User, d: Doc]` なら `["User", "Doc"]`）。戻り値の型も末尾に足す。
fn signature(d: &Decl, toks: &[Token]) -> Option<(String, Vec<String>)> {
    let text = |e: &uso800_syntax::ast::Expr| {
        toks.iter()
            .filter(|t| t.span.start >= e.span.start && t.span.end <= e.span.end)
            .map(|t| t.kind.text())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let params = |ps: &[uso800_syntax::ast::VarDecl]| {
        let mut v = Vec::new();
        for p in ps {
            let m = p.mult.map_or(String::new(), |m| format!("{} ", m.as_str()));
            for _ in &p.names {
                v.push(format!("{m}{}", text(&p.ty)));
            }
        }
        v
    };
    match &d.kind {
        DeclKind::Pred(p) => Some((p.name.text.clone(), params(&p.params))),
        DeclKind::Fun(f) => {
            let mut v = params(&f.params);
            v.push(format!("-> {}", text(&f.ret)));
            Some((f.name.text.clone(), v))
        }
        _ => None,
    }
}

/// 移植するソースの 1 かたまり（もとの仕様のどこから来たか）。
struct Chunk {
    /// 結合したソースの中の開始位置と長さ。
    at: usize,
    len: usize,
    /// 仕様のソースの中の開始位置。
    from: usize,
}

/// 参照のソース（テストを空白にしたもの）に、仕様の宣言を足したソース。
struct Merged {
    text: String,
    base_len: usize,
    chunks: Vec<Chunk>,
}

impl Merged {
    fn new(base: &str) -> Merged {
        Merged {
            text: base.to_string(),
            base_len: base.len(),
            chunks: Vec::new(),
        }
    }

    fn push(&mut self, spec_text: &str, span: Span) {
        self.push_wrapped("", spec_text, span, "");
    }

    /// `prefix` と `suffix` で挟んで足す（`test expect { … }` の中の 1 件だけを取り出すときなど）。
    fn push_wrapped(&mut self, prefix: &str, spec_text: &str, span: Span, suffix: &str) {
        self.text.push('\n');
        self.text.push_str(prefix);
        let at = self.text.len();
        self.text.push_str(&spec_text[span.start..span.end]);
        self.chunks.push(Chunk {
            at,
            len: span.end - span.start,
            from: span.start,
        });
        self.text.push_str(suffix);
    }

    /// 結合したソースの範囲を、仕様のソースの範囲に戻す。参照の部分なら `fallback`。
    fn to_spec(&self, s: Span, fallback: Span) -> Span {
        for c in &self.chunks {
            if s.start >= c.at && s.start < c.at + c.len {
                let off = s.start - c.at;
                let len = (s.end.saturating_sub(s.start)).min(c.len - off);
                return Span::new(c.from + off, c.from + off + len);
            }
        }
        fallback
    }
}

/// 参照に移植する単位: `example` 1 つ・`assert P is … Q` 1 つ・`test expect` の中の 1 件
/// （`test suite for P { … }` の中のものは、同じ `test suite` で包む）。
struct Unit {
    /// 仕様のソースの中の範囲。
    span: Span,
    prefix: String,
    suffix: String,
    /// 持ち込む補助の宣言（仕様の宣言の番号）。
    helpers: Vec<usize>,
}

/// 宣言を移植の単位に分ける。
fn split_units(d: &Decl, out: &mut Vec<(Span, String, String)>) {
    match &d.kind {
        DeclKind::TestExpect(t) => {
            for c in &t.cases {
                out.push((c.span, "test expect {\n".into(), "\n}".into()));
            }
        }
        DeclKind::Example(_) | DeclKind::RelAssert(_) => {
            out.push((d.span, String::new(), String::new()));
        }
        DeclKind::TestSuite(s) => {
            for item in &s.items {
                let mut inner = Vec::new();
                split_units(item, &mut inner);
                for (span, pre, suf) in inner {
                    out.push((
                        span,
                        format!("test suite for {} {{\n{pre}", s.pred.text),
                        format!("{suf}\n}}"),
                    ));
                }
            }
        }
        _ => {}
    }
}

/// 仕様の `test`・`example` のうち、参照で実行できるものを参照の仕様で解き、仕様の結果と比べる。
///
/// 時間の上限（`set_time_limit`）は呼び出し側が決める（テスト 1 件ごとに数え直す）。
pub fn run_against<B: SatBackend + Default>(
    spec: SourceText<'_>,
    reference: SourceText<'_>,
    opts: &Options,
) -> AgainstReport {
    // ---- 読み込み ----
    let sl = typeck::load(spec.name, spec.text);
    if sl.has_errors() || sl.model.is_none() {
        let ds = sl
            .diagnostics
            .iter()
            .map(|d| d.to_json(&sl.parsed.line_index, spec.name))
            .collect();
        return AgainstReport::failed("spec_error", spec.name, reference.name, ds);
    }
    let rl = typeck::load(reference.name, reference.text);
    if rl.has_errors() || rl.model.is_none() {
        let mut ds: Vec<DiagnosticJson> = Vec::new();
        let errors = rl.diagnostics.iter().filter(|d| d.is_error()).count();
        ds.push(diag(
            codes::AGAINST_REFERENCE_ERROR,
            Severity::Error,
            format!(
                "参照の仕様 {} を読めません（エラー {errors} 件）",
                reference.name
            ),
            format!(
                "cannot read the reference spec {} ({errors} error(s))",
                reference.name
            ),
            reference.name,
            &rl.parsed.line_index,
            Span::new(0, 0),
        ));
        ds.extend(
            rl.diagnostics
                .iter()
                .map(|d| d.to_json(&rl.parsed.line_index, reference.name)),
        );
        return AgainstReport::failed("reference_error", spec.name, reference.name, ds);
    }
    let (Some(spec_model), Some(_)) = (sl.model.as_ref(), rl.model.as_ref()) else {
        return AgainstReport::failed("spec_error", spec.name, reference.name, Vec::new());
    };
    let sidx = &sl.parsed.line_index;
    let mut diagnostics: Vec<DiagnosticJson> = Vec::new();

    // ---- 仕様の側のテスト ----
    let src_s = SourceInfo {
        file: spec.name,
        text: spec.text,
    };
    let mut spec_entries: Vec<(usize, TestEntryJson, Option<ResultBody>)> = Vec::new();
    visit_tests::<B>(spec_model, &src_s, true, &mut |i, e, w| {
        spec_entries.push((i, e, w));
        true
    });
    let n_tests = spec_model.tests.len();
    let entry_span = |i: usize| -> Span {
        if i < n_tests {
            spec_model.tests[i].span
        } else {
            spec_model.examples[i - n_tests].span
        }
    };
    if spec_entries.is_empty() {
        diagnostics.push(diag(
            codes::AGAINST_NO_TESTS,
            Severity::Warning,
            "仕様にテスト（test expect・example・assert P is … Q）が 1 つもありません。参照と比べるものがありません".into(),
            "the spec has no tests (test expect, example, assert P is … Q), so there is nothing to compare".into(),
            spec.name,
            sidx,
            Span::new(0, 0),
        ));
    }

    // ---- 参照に移植する宣言 ----
    let own: Vec<&Decl> = sl
        .parsed
        .file
        .decls
        .iter()
        .filter(|d| !d.imported)
        .collect();
    let toks: Vec<Token> = lex(spec.text)
        .tokens
        .into_iter()
        .filter(|t| t.kind != Tok::Eof)
        .collect();
    let ref_own: Vec<&Decl> = rl
        .parsed
        .file
        .decls
        .iter()
        .filter(|d| !d.imported)
        .collect();
    let ref_test_spans: Vec<Span> = ref_own
        .iter()
        .filter(|d| is_test_decl(d))
        .map(|d| d.span)
        .collect();
    let ref_blank = blank(reference.text, &ref_test_spans);
    let ref_names = defined_names(&rl.parsed.file);
    // 仕様の補助（名前 → 宣言の番号）。参照に同じ名前がなければ持ち込める
    let mut helper_by_name: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, d) in own.iter().enumerate() {
        if let Some(n) = helper_name(d)
            && !ref_names.contains(n)
        {
            helper_by_name.entry(n).or_insert(i);
        }
    }
    let mut raw: Vec<(Span, String, String)> = Vec::new();
    for d in own.iter().filter(|d| is_test_decl(d)) {
        split_units(d, &mut raw);
    }
    let mut units: Vec<Unit> = Vec::new();
    for (span, prefix, suffix) in raw {
        // テストから名前でたどれる補助（呼ばれるものを呼ぶものまで）
        let mut helpers: BTreeSet<usize> = BTreeSet::new();
        let mut queue: Vec<&str> = idents_in(&toks, span);
        while let Some(n) = queue.pop() {
            if let Some(&h) = helper_by_name.get(n)
                && helpers.insert(h)
            {
                queue.extend(idents_in(&toks, own[h].span));
            }
        }
        units.push(Unit {
            span,
            prefix,
            suffix,
            helpers: helpers.into_iter().collect(),
        });
    }

    // 述語・関数の引数の型の書き方が、仕様と参照で違うもの（引数の数の違いは型検査が E0305 にする）
    let ref_toks: Vec<Token> = lex(reference.text)
        .tokens
        .into_iter()
        .filter(|t| t.kind != Tok::Eof)
        .collect();
    let spec_sigs: BTreeMap<String, Vec<String>> =
        own.iter().filter_map(|d| signature(d, &toks)).collect();
    let ref_sigs: BTreeMap<String, Vec<String>> = ref_own
        .iter()
        .filter_map(|d| signature(d, &ref_toks))
        .collect();
    let mut sig_warnings: Vec<Vec<DiagnosticJson>> = Vec::new();
    for u in &units {
        let mut ws: Vec<DiagnosticJson> = Vec::new();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for n in idents_in(&toks, u.span) {
            let (Some(a), Some(b)) = (spec_sigs.get(n), ref_sigs.get(n)) else {
                continue;
            };
            if a.len() != b.len() || a == b || !seen.insert(n) {
                continue;
            }
            let (sa, sb) = (a.join(", "), b.join(", "));
            ws.push(diag(
                codes::AGAINST_TYPE_MISMATCH,
                Severity::Warning,
                format!(
                    "「{n}」の引数・戻り値の型の書き方が参照と違います（仕様: [{sa}]、参照: [{sb}]）。参照の宣言で解きます"
                ),
                format!(
                    "the types of `{n}` differ from the reference (spec: [{sa}], reference: [{sb}]); the reference's declaration is used"
                ),
                spec.name,
                sidx,
                u.span,
            ));
        }
        sig_warnings.push(ws);
    }

    // ---- 単位ごとに、参照で型検査を通るか確かめる ----
    let mut unresolved: BTreeMap<usize, Vec<DiagnosticJson>> = BTreeMap::new();
    for (k, u) in units.iter().enumerate() {
        let mut m = Merged::new(&ref_blank);
        for &h in &u.helpers {
            m.push(spec.text, own[h].span);
        }
        m.push_wrapped(&u.prefix, spec.text, u.span, &u.suffix);
        let l = typeck::load(reference.name, &m.text);
        if !(l.has_errors() || l.model.is_none()) {
            continue;
        }
        let mut ds = Vec::new();
        for d in l.diagnostics.iter().filter(|d| d.is_error()) {
            let at = m.to_spec(d.span, u.span);
            let missing = d.code == codes::UNKNOWN_NAME || d.code == codes::NOT_A_FIELD;
            let (code, ja_head, en_head) = if missing {
                (
                    codes::AGAINST_NAME_MISSING,
                    "参照の仕様にない名前を使っています",
                    "uses a name that the reference spec does not have",
                )
            } else {
                (
                    codes::AGAINST_TYPE_MISMATCH,
                    "参照の仕様の宣言と合わない使い方です",
                    "does not fit the declarations of the reference spec",
                )
            };
            ds.push(diag(
                code,
                Severity::Error,
                format!("{ja_head}（参照では [{}] {}）", d.code, d.message),
                format!(
                    "{en_head} (in the reference: [{}] {})",
                    d.code, d.message_en
                ),
                spec.name,
                sidx,
                at,
            ));
        }
        if ds.is_empty() {
            ds.push(diag(
                codes::AGAINST_TYPE_MISMATCH,
                Severity::Error,
                "参照の仕様で読めませんでした".into(),
                "could not be loaded against the reference spec".into(),
                spec.name,
                sidx,
                u.span,
            ));
        }
        unresolved.insert(k, ds);
    }

    // 仕様のテスト（番号）→ 移植の単位の番号
    let decl_of: Vec<Option<usize>> = spec_entries
        .iter()
        .map(|(i, _, _)| {
            let at = entry_span(*i).start;
            units
                .iter()
                .position(|u| at >= u.span.start && at < u.span.end)
        })
        .collect();

    // ---- 参照で解く（解決できた宣言をまとめて 1 回） ----
    let resolved: Vec<usize> = (0..units.len())
        .filter(|k| !unresolved.contains_key(k))
        .collect();
    let mut tail = Merged::new(&ref_blank);
    {
        let mut done: HashSet<usize> = HashSet::new();
        for &k in &resolved {
            for &h in &units[k].helpers {
                if done.insert(h) {
                    tail.push(spec.text, own[h].span);
                }
            }
        }
        for &k in &resolved {
            let u = &units[k];
            tail.push_wrapped(&u.prefix, spec.text, u.span, &u.suffix);
        }
    }
    let tail_text: String = tail.text[tail.base_len..].to_string();
    // 参照の側の件数が仕様の側（解決できた宣言のぶん）と同じ順に並ぶ
    let aligned: Vec<usize> = (0..spec_entries.len())
        .filter(|&p| decl_of[p].is_some_and(|k| !unresolved.contains_key(&k)))
        .collect();
    let mut ref_entries: Vec<(TestEntryJson, Option<ResultBody>)> = Vec::new();
    let mut merged_error: Option<Vec<DiagnosticJson>> = None;
    if !aligned.is_empty() {
        let l = typeck::load(reference.name, &tail.text);
        match (&l.model, l.has_errors()) {
            (Some(model), false) => {
                let src_r = SourceInfo {
                    file: reference.name,
                    text: &tail.text,
                };
                visit_tests::<B>(model, &src_r, true, &mut |_, e, w| {
                    ref_entries.push((e, w));
                    true
                });
                if ref_entries.len() != aligned.len() {
                    merged_error = Some(vec![diag(
                        codes::AGAINST_TYPE_MISMATCH,
                        Severity::Error,
                        format!(
                            "参照で実行したテストの数（{}）が仕様の側（{}）と合いません",
                            ref_entries.len(),
                            aligned.len()
                        ),
                        format!(
                            "the number of tests run on the reference ({}) differs from the spec side ({})",
                            ref_entries.len(),
                            aligned.len()
                        ),
                        spec.name,
                        sidx,
                        Span::new(0, 0),
                    )]);
                }
            }
            _ => {
                merged_error = Some(
                    l.diagnostics
                        .iter()
                        .filter(|d| d.is_error())
                        .map(|d| {
                            diag(
                                codes::AGAINST_TYPE_MISMATCH,
                                Severity::Error,
                                format!(
                                    "テストをまとめて参照に移植できません（[{}] {}）",
                                    d.code, d.message
                                ),
                                format!(
                                    "cannot merge the tests into the reference spec ([{}] {})",
                                    d.code, d.message_en
                                ),
                                spec.name,
                                sidx,
                                tail.to_spec(d.span, Span::new(0, 0)),
                            )
                        })
                        .collect(),
                );
            }
        }
    }
    if let Some(ds) = &merged_error {
        diagnostics.extend(ds.iter().cloned());
        ref_entries.clear();
    }

    // ---- 比べる ----
    let mut by_pos: BTreeMap<usize, usize> = BTreeMap::new();
    for (j, &p) in aligned.iter().enumerate() {
        if j < ref_entries.len() {
            by_pos.insert(p, j);
        }
    }
    let mut tests: Vec<AgainstTestJson> = Vec::new();
    let mut summary = AgainstSummary::default();
    for (p, (i, se, sw)) in spec_entries.iter().enumerate() {
        let (line, col) = sidx.position(entry_span(*i).start);
        let spec_side = SideJson::of(se);
        let (reference_side, verdict, direction, witness, ds) = match decl_of[p] {
            Some(k) if unresolved.contains_key(&k) => (
                None,
                "unresolved",
                None,
                None,
                unresolved.get(&k).cloned().unwrap_or_default(),
            ),
            _ => match by_pos.get(&p) {
                None => (
                    None,
                    "unresolved",
                    None,
                    None,
                    merged_error.clone().unwrap_or_default(),
                ),
                Some(&j) => {
                    let (re, rw) = (&ref_entries[j].0, &ref_entries[j].1);
                    let (verdict, direction) = compare(se, re);
                    let witness = if verdict == "disagree" {
                        pick_witness(se, sw, re, rw, direction)
                    } else {
                        None
                    };
                    let ws = decl_of[p]
                        .and_then(|k| sig_warnings.get(k).cloned())
                        .unwrap_or_default();
                    (Some(SideJson::of(re)), verdict, direction, witness, ws)
                }
            },
        };
        summary.total += 1;
        match verdict {
            "agree" => summary.agree += 1,
            "disagree" => summary.disagree += 1,
            "inconclusive" => summary.inconclusive += 1,
            _ => summary.unresolved += 1,
        }
        match se.outcome {
            TestOutcome::Pass => summary.spec_pass += 1,
            TestOutcome::Fail => summary.spec_fail += 1,
            TestOutcome::Skipped => summary.spec_skipped += 1,
        }
        tests.push(AgainstTestJson {
            name: se.name.clone(),
            expect: se.expect,
            suite: se.suite.clone(),
            relation: se.relation.as_ref().map(|r| r.kind),
            line,
            col,
            spec: spec_side,
            reference: reference_side,
            verdict,
            direction,
            witness,
            diagnostics: ds,
        });
    }

    // ---- 変異 ----
    let mutation = (opts.mutants > 0).then(|| {
        let base: Vec<TestOutcome> = ref_entries.iter().map(|(e, _)| e.outcome).collect();
        let names: Vec<String> = aligned
            .iter()
            .map(|&p| spec_entries[p].1.name.clone())
            .collect();
        mutate::<B>(
            reference,
            &rl.parsed.file,
            &rl.parsed.line_index,
            &ref_blank,
            &tail_text,
            &base,
            &names,
            opts,
            &mut diagnostics,
            spec.name,
        )
    });

    AgainstReport {
        schema_version: SCHEMA_VERSION,
        status: "ok",
        spec: spec.name.to_string(),
        reference: reference.name.to_string(),
        tests,
        summary,
        diagnostics,
        mutation,
    }
}

/// `sat` 系（通る = 解がある）のテストか。`unsat` 系（通る = 解がない）なら `false`。
fn sat_like(e: &TestEntryJson) -> bool {
    match &e.relation {
        Some(r) => r.kind == "consistent",
        None => matches!(e.expect, "sat" | "example"),
    }
}

/// 両側の結果を比べる。`(verdict, direction)`。
fn compare(s: &TestEntryJson, r: &TestEntryJson) -> (&'static str, Option<&'static str>) {
    match (s.outcome, r.outcome) {
        (TestOutcome::Skipped, _) | (_, TestOutcome::Skipped) => ("inconclusive", None),
        (a, b) if a == b => ("agree", None),
        (a, _) => {
            let spec_passes = a == TestOutcome::Pass;
            // sat 系で仕様だけが通る / unsat 系で参照だけが通る → 仕様のほうが解を多く許す
            let more = spec_passes == sat_like(s);
            (
                "disagree",
                Some(if more {
                    "spec_allows_more"
                } else {
                    "spec_allows_less"
                }),
            )
        }
    }
}

/// 食い違いの証拠にする側。解を持つ側（`sat` 系は通った側、`unsat` 系は通らなかった側）を先に見る。
fn pick_witness(
    s: &TestEntryJson,
    sw: &Option<ResultBody>,
    r: &TestEntryJson,
    rw: &Option<ResultBody>,
    _direction: Option<&'static str>,
) -> Option<WitnessJson> {
    let want_pass = sat_like(s);
    let spec_has = (s.outcome == TestOutcome::Pass) == want_pass;
    let first = if spec_has { "spec" } else { "reference" };
    let get = |side: &'static str| -> Option<WitnessJson> {
        let w = if side == "spec" { sw } else { rw };
        w.clone().map(|result| WitnessJson { side, result })
    };
    let _ = r;
    get(first).or_else(|| get(if spec_has { "reference" } else { "spec" }))
}

// ---- 変異 ----

/// 外から決まる小さな乱数（splitmix64。種が同じなら同じ並び）。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[allow(clippy::too_many_arguments)]
fn mutate<B: SatBackend + Default>(
    reference: SourceText<'_>,
    file: &uso800_syntax::ast::File,
    ref_index: &LineIndex,
    ref_blank: &str,
    tail: &str,
    base: &[TestOutcome],
    names: &[String],
    opts: &Options,
    diagnostics: &mut Vec<DiagnosticJson>,
    spec_name: &str,
) -> MutationJson {
    let sites = mutants::candidates(ref_blank, file);
    let candidates = sites.len();
    let baseline_tests = base.iter().filter(|o| **o == TestOutcome::Pass).count();
    let mut out = MutationJson {
        seed: opts.seed,
        requested: opts.mutants,
        candidates,
        invalid: 0,
        tested: 0,
        killed: 0,
        survived: 0,
        score: None,
        baseline_tests,
        mutants: Vec::new(),
    };
    if baseline_tests == 0 {
        diagnostics.push(diag(
            codes::AGAINST_NO_BASELINE,
            Severity::Warning,
            "参照の仕様で合格するテストが 1 つもありません。変異を殺せるテストがないので、変異は試しません".into(),
            "no test passes on the reference spec, so no mutant could be killed; mutants were not tried".into(),
            spec_name,
            &LineIndex::new(""),
            Span::new(0, 0),
        ));
        return out;
    }
    // 種で決まる順に、型検査を通る変異を opts.mutants 個まで選ぶ
    let mut order: Vec<usize> = (0..candidates).collect();
    let mut rng = Rng(opts.seed);
    for i in (1..order.len()).rev() {
        let j = (rng.next() % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    let mut done: Vec<(usize, MutantJson)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for &ix in &order {
        if done.len() >= opts.mutants {
            break;
        }
        let site = &sites[ix];
        let mutated = mutants::apply(ref_blank, site);
        if mutated == ref_blank || !seen.insert(mutated.clone()) {
            continue;
        }
        let full = format!("{mutated}{tail}");
        let l = typeck::load(reference.name, &full);
        let Some(model) = l.model.as_ref().filter(|_| !l.has_errors()) else {
            out.invalid += 1;
            continue;
        };
        let src = SourceInfo {
            file: reference.name,
            text: &full,
        };
        let mut killed_by: Option<String> = None;
        let mut inconclusive = 0usize;
        visit_tests::<B>(
            model,
            &src,
            false,
            &mut |i, e, _| match (base.get(i), e.outcome) {
                (Some(TestOutcome::Pass), TestOutcome::Fail) => {
                    killed_by = Some(names.get(i).cloned().unwrap_or_default());
                    false
                }
                (Some(TestOutcome::Pass), TestOutcome::Skipped) => {
                    inconclusive += 1;
                    true
                }
                _ => true,
            },
        );
        let (line, col) = ref_index.position(site.start);
        let killed = killed_by.is_some();
        done.push((
            ix,
            MutantJson {
                id: 0,
                operator: site.operator,
                decl_kind: site.decl_kind,
                decl_name: site.decl_name.clone(),
                description: site.description.clone(),
                description_en: site.description_en.clone(),
                line,
                col,
                original: site.original.clone(),
                replacement: site.replacement.clone(),
                status: if killed { "killed" } else { "survived" },
                killed_by,
                inconclusive_tests: inconclusive,
                note: (!killed).then_some("not_killed_may_be_equivalent"),
            },
        ));
    }
    if done.is_empty() {
        diagnostics.push(diag(
            codes::AGAINST_NO_MUTANTS,
            Severity::Warning,
            "参照の仕様から、型検査を通る変異を作れませんでした".into(),
            "no mutant of the reference spec passes the type check".into(),
            spec_name,
            &LineIndex::new(""),
            Span::new(0, 0),
        ));
        return out;
    }
    done.sort_by_key(|(ix, _)| *ix);
    for (n, (_, mut m)) in done.into_iter().enumerate() {
        m.id = n + 1;
        out.mutants.push(m);
    }
    out.tested = out.mutants.len();
    out.killed = out.mutants.iter().filter(|m| m.status == "killed").count();
    out.survived = out.tested - out.killed;
    out.score = (out.tested > 0).then(|| out.killed as f64 / out.tested as f64);
    out
}
