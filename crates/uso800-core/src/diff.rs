//! 2 つの仕様の assert・invariant・init（名前ごと）の差と、強さの変化の分類。
//!
//! 変わった項目は、1 項目ずつ「before の仕様（その項目だけ外したもの）」で、
//! `before ⇒ after` と `after ⇒ before` を `check`（既定のスコープ）して分類する。
//!
//! - 両方成り立つ … `same_in_scope`（スコープの中では同じ）
//! - `before ⇒ after` だけ … `weaker`（弱くなった）
//! - `after ⇒ before` だけ … `stronger`（強くなった）
//! - どちらも反例あり … `incomparable`（どちらでもない）
//! - 分類できない（宣言も変わっている、after の名前が before にない、未対応・上限など）… `unclassified`（理由つき）
//!
//! invariant は「すべての状態で成り立つ」なので、時相の仕様では `always` を付けて比べる。
//! assert の弱まりは検証の穴になるので、`risk` を付けて人の承認が要るものを示す。

//!
//! 操作の公平性（`fair action`・`strong fair action`・`fair any action`）も、操作の名前ごとに比べる
//! （`kind` は `fair`）。公平性は検証の仮定なので、足す・強めるは `assumption_added`・`assumption_strengthened`
//! （人の承認が要る）、外す・弱めるは検証が強くなるだけなので承認は要らない。`classification` は invariant と同じく
//! 「許される実行の集合」の向き（強めた = `stronger`、弱めた = `weaker`、強くも弱くもない = `incomparable`）。
//!
//! MCP の `diff_spec` と CLI の `uso800 diff`・`uso800 hook` が、ここの同じ関数を呼ぶ。

use serde::Serialize;
use uso800_syntax::ast::{Block, DeclKind};
use uso800_syntax::lexer::lex;
use uso800_syntax::{DiagnosticJson, Parsed, Span};

use crate::model::Model;
use crate::result::{SourceInfo, Status, Timing, build_result_with};
use crate::run::prepare_command;
use crate::sat::{BatSatBackend, SatBackend};
use crate::typeck;

/// 比べる仕様 1 つ（読み込み済み）。
pub struct Spec {
    pub source: String,
    pub parsed: Parsed,
    pub model: Model,
}

/// 仕様のテキストを読む（構文・型）。誤りがあれば診断（`file_name` つき）を返す。警告だけなら `Spec`。
pub fn load_side(file_name: &str, text: &str) -> Result<Spec, Vec<DiagnosticJson>> {
    let loaded = typeck::load(file_name, text);
    let index = &loaded.parsed.line_index;
    let all: Vec<DiagnosticJson> = loaded
        .diagnostics
        .iter()
        .map(|d| d.to_json(index, file_name))
        .collect();
    if loaded.has_errors() {
        return Err(all);
    }
    let Some(model) = loaded.model else {
        return Err(all);
    };
    Ok(Spec {
        source: text.to_string(),
        parsed: loaded.parsed,
        model,
    })
}

/// 比べる仕様の参照（読み込み済みの `Spec` から作る）。
#[derive(Clone, Copy)]
pub struct SpecRef<'a> {
    pub source: &'a str,
    pub parsed: &'a Parsed,
    pub model: &'a Model,
}

impl Spec {
    pub fn as_ref(&self) -> SpecRef<'_> {
        SpecRef {
            source: &self.source,
            parsed: &self.parsed,
            model: &self.model,
        }
    }
}

/// コマンド 1 つを解いて結果 JSON を作る。番号が範囲外なら `None`。
fn solve_command(spec: &Spec, idx: usize) -> Option<crate::result::ResultJson> {
    let t0 = std::time::Instant::now();
    let prepared = prepare_command(&spec.model, idx)?;
    let translate_ms = t0.elapsed().as_millis() as u64;
    let mut backend = BatSatBackend::new();
    let t1 = std::time::Instant::now();
    let outcome = prepared.solve(&mut backend);
    let solve_ms = t1.elapsed().as_millis() as u64;
    Some(build_result_with(
        &prepared,
        &outcome,
        &SourceInfo {
            file: "<source>",
            text: &spec.source,
        },
        backend.name(),
        Timing {
            translate_ms,
            solve_ms,
        },
        &[],
    ))
}

/// 比べる項目 1 つ。
struct Item {
    kind: &'static str,
    name: String,
    /// 宣言全体（名前を含む）のトークン列。変わったかの判定に使う（空白・コメントに左右されない）。
    tokens: String,
    /// 本体（`{` `}` の中）のトークン列。表示用。
    body_display: String,
    decl_span: Span,
    /// `{` から `}` まで。
    block_span: Span,
}

fn tokens_in(toks: &[uso800_syntax::token::Token], span: Span) -> String {
    toks.iter()
        .filter(|t| t.span.start >= span.start && t.span.end <= span.end)
        .filter(|t| !matches!(t.kind, uso800_syntax::token::Tok::Eof))
        .map(|t| t.kind.text())
        .collect::<Vec<_>>()
        .join(" ")
}

fn block_inner(toks: &[uso800_syntax::token::Token], b: &Block) -> String {
    tokens_in(
        toks,
        Span::new(
            b.span.start + 1,
            b.span.end.saturating_sub(1).max(b.span.start + 1),
        ),
    )
}

/// 操作の公平性の指定 1 つ（操作の名前ごと）。
struct FairItem {
    strong: bool,
    /// 引数の組ごとの公平性か（`fair any` でなく、引数がある操作）。引数のない操作では `any` の有無に意味がないので偽にそろえる。
    per_tuple: bool,
    /// 表示用（`fair`・`strong fair`・`fair any`・`strong fair any`。引数のない操作では `fair`・`strong fair`）。
    text: String,
    /// 行の位置に使う範囲（指定があればその範囲、なければ操作の宣言全体）。
    span: Span,
}

/// 操作ごとの（名前・公平性の指定・宣言の範囲）。
type ActionFair = (String, Option<FairItem>, Span);

impl FairItem {
    fn text_of(strong: bool, per_tuple: bool, has_params: bool) -> String {
        let mut t = String::new();
        if strong {
            t.push_str("strong ");
        }
        t.push_str("fair");
        if has_params && !per_tuple {
            t.push_str(" any");
        }
        t
    }
}

/// 項目と、それ以外の宣言（構造）のトークン列と、操作ごとの公平性を集める。
fn collect(spec: SpecRef<'_>) -> (Vec<Item>, String, Vec<ActionFair>) {
    let toks = lex(spec.source).tokens;
    let mut items: Vec<Item> = Vec::new();
    let mut structure: Vec<String> = Vec::new();
    let mut actions: Vec<ActionFair> = Vec::new();
    let (mut n_inv, mut n_init) = (0usize, 0usize);
    for d in spec.parsed.file.decls.iter().filter(|d| !d.imported) {
        let mut push = |kind, name: String, body: &Block| {
            items.push(Item {
                kind,
                name,
                tokens: tokens_in(&toks, d.span),
                body_display: block_inner(&toks, body),
                decl_span: d.span,
                block_span: body.span,
            });
        };
        match &d.kind {
            DeclKind::Assert { name, body } => push("assert", name.text.clone(), body),
            DeclKind::Invariant { name, body } => {
                n_inv += 1;
                let key = name
                    .as_ref()
                    .map_or_else(|| format!("invariant#{n_inv}"), |n| n.text.clone());
                push("invariant", key, body);
            }
            DeclKind::Init(body) => {
                n_init += 1;
                let key = if n_init == 1 {
                    "init".to_string()
                } else {
                    format!("init#{n_init}")
                };
                push("init", key, body);
            }
            DeclKind::Check(_)
            | DeclKind::Run(_)
            | DeclKind::TestExpect(_)
            | DeclKind::Example(_)
            | DeclKind::RelAssert(_)
            | DeclKind::TestSuite(_) => {}
            DeclKind::Action(ad) => {
                // 公平性の指定の語は構造に入れない（公平性は別に比べる）
                let text = match &ad.fair {
                    Some(f) => tokens_in(&toks, Span::new(f.span.end.min(d.span.end), d.span.end)),
                    None => tokens_in(&toks, d.span),
                };
                structure.push(text);
                let has_params = ad.params.iter().map(|p| p.names.len()).sum::<usize>() > 0;
                let fair = ad.fair.as_ref().map(|f| {
                    let per_tuple = has_params && !f.any;
                    FairItem {
                        strong: f.strong,
                        per_tuple,
                        text: FairItem::text_of(f.strong, per_tuple, has_params),
                        span: f.span,
                    }
                });
                actions.push((ad.name.text.clone(), fair, d.span));
            }
            _ => structure.push(tokens_in(&toks, d.span)),
        }
    }
    // 宣言の並べ替えでは構造は変わらない
    structure.sort();
    (items, structure.join(" ; "), actions)
}

/// 名前のない項目（`invariant#n`・`init`・`init#n`）か。位置で名前を付けている。
fn is_positional(it: &Item) -> bool {
    it.kind == "init" || (it.kind == "invariant" && it.name.starts_with("invariant#"))
}

/// before の項目それぞれに対応する after の項目の番号を決める。
///
/// 名前のある項目は（種類, 名前）で対応づける。名前のない invariant・init は、まず宣言が同じもの同士を対応づけ
/// （並べ替えや、途中への追加で番号がずれても、同じ項目と見る）、残りを出てくる順に対応づける。
fn pair_items(b_items: &[Item], a_items: &[Item]) -> Vec<Option<usize>> {
    let mut used = vec![false; a_items.len()];
    let mut out: Vec<Option<usize>> = vec![None; b_items.len()];
    for (i, b) in b_items
        .iter()
        .enumerate()
        .filter(|(_, b)| !is_positional(b))
    {
        if let Some(j) = a_items
            .iter()
            .position(|x| x.kind == b.kind && x.name == b.name)
        {
            used[j] = true;
            out[i] = Some(j);
        }
    }
    // 宣言が同じもの
    for (i, b) in b_items.iter().enumerate().filter(|(_, b)| is_positional(b)) {
        if let Some(j) = (0..a_items.len()).find(|&j| {
            !used[j]
                && is_positional(&a_items[j])
                && a_items[j].kind == b.kind
                && a_items[j].tokens == b.tokens
        }) {
            used[j] = true;
            out[i] = Some(j);
        }
    }
    // 残りは出てくる順
    for (i, b) in b_items.iter().enumerate() {
        if !is_positional(b) || out[i].is_some() {
            continue;
        }
        if let Some(j) = (0..a_items.len())
            .find(|&j| !used[j] && is_positional(&a_items[j]) && a_items[j].kind == b.kind)
        {
            used[j] = true;
            out[i] = Some(j);
        }
    }
    out
}

/// 範囲の文字を空白にする（改行は残す）。
fn blank(src: &str, span: Span) -> String {
    let mut out = String::with_capacity(src.len());
    for (i, c) in src.char_indices() {
        if i >= span.start && i < span.end && c != '\n' {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

fn is_temporal(spec: SpecRef<'_>) -> bool {
    let m = &spec.model;
    !m.actions.is_empty() || m.fields.iter().any(|f| f.is_var) || m.sigs.iter().any(|s| s.is_var)
}

/// 分類の結果。
struct Classified {
    classification: &'static str,
    evidence: Option<Evidence>,
    reason: Option<String>,
}

/// 分類の根拠。
#[derive(Clone, Debug, Serialize)]
pub struct Evidence {
    /// `before ⇒ after` の検査: `holds_in_scope`（反例なし）か `counterexample`。
    pub before_implies_after: String,
    /// `after ⇒ before` の検査。
    pub after_implies_before: String,
    /// 検査したスコープ（結果 JSON の `bounds`。before ⇒ after の検査のもの）。
    pub bounds: Option<serde_json::Value>,
}

fn classify(
    before: SpecRef<'_>,
    after: SpecRef<'_>,
    b: &Item,
    a: &Item,
    same_structure: bool,
) -> Classified {
    let unclassified = |reason: String| Classified {
        classification: "unclassified",
        evidence: None,
        reason: Some(reason),
    };
    if !same_structure {
        return unclassified(
            "sig・フィールド・述語・関数・操作などの宣言も変わっているため、強さを比べられません"
                .to_string(),
        );
    }
    let src = if b.kind == "assert" {
        before.source.to_string()
    } else {
        // 事実（invariant・init）は、比べる項目そのものを外した仕様の上で比べる
        blank(before.source, b.decl_span)
    };
    let inner = |s: SpecRef<'_>, it: &Item| -> String {
        s.source
            .get(it.block_span.start + 1..it.block_span.end.saturating_sub(1))
            .unwrap_or("")
            .to_string()
    };
    let wrap = |name: &str| -> String {
        if b.kind == "invariant" && is_temporal(before) {
            format!("(always {name})")
        } else {
            name.to_string()
        }
    };
    let combined = format!(
        "{src}\n\n// ---- diff_spec が足した検査 ----\n\
         pred uso_diff_before {{\n{}\n}}\n\
         pred uso_diff_after {{\n{}\n}}\n\
         assert uso_diff_fwd {{ {} implies {} }}\n\
         assert uso_diff_bwd {{ {} implies {} }}\n\
         check uso_diff_fwd\n\
         check uso_diff_bwd\n",
        inner(before, b),
        inner(after, a),
        wrap("uso_diff_before"),
        wrap("uso_diff_after"),
        wrap("uso_diff_after"),
        wrap("uso_diff_before"),
    );
    let spec = match load_side("<source>", &combined) {
        Ok(s) => s,
        Err(ds) => {
            let first = ds
                .iter()
                .find(|d| d.severity == uso800_syntax::Severity::Error);
            return unclassified(format!(
                "before の仕様の上で after の式を検査できません: {}",
                first.map_or("不明".to_string(), |d| format!(
                    "[{}] {}",
                    d.code, d.message
                ))
            ));
        }
    };
    let n = spec.model.commands.len();
    if n < 2 {
        return unclassified("検査コマンドを作れませんでした".to_string());
    }
    let (Some(fwd), Some(bwd)) = (solve_command(&spec, n - 2), solve_command(&spec, n - 1)) else {
        return unclassified("検査コマンドを作れませんでした".to_string());
    };
    let word = |s: Status| match s {
        Status::Ok => "holds_in_scope".to_string(),
        Status::Violation => "counterexample".to_string(),
        other => format!("unknown({})", other.as_str()),
    };
    let (fs, bs) = (fwd.status, bwd.status);
    let ev = Evidence {
        before_implies_after: word(fs),
        after_implies_before: word(bs),
        bounds: serde_json::to_value(&fwd.bounds).ok(),
    };
    let classification = match (fs, bs) {
        (Status::Ok, Status::Ok) => "same_in_scope",
        (Status::Ok, Status::Violation) => "weaker",
        (Status::Violation, Status::Ok) => "stronger",
        (Status::Violation, Status::Violation) => "incomparable",
        _ => {
            return Classified {
                classification: "unclassified",
                evidence: Some(ev),
                reason: Some(format!(
                    "検査が最後までできませんでした（before ⇒ after: {}、after ⇒ before: {}）",
                    fs.as_str(),
                    bs.as_str()
                )),
            };
        }
    };
    Classified {
        classification,
        evidence: Some(ev),
        reason: None,
    }
}

/// 項目 1 つの差。
#[derive(Clone, Debug, Serialize)]
pub struct DiffItem {
    /// `assert` / `invariant` / `init` / `fair`（操作の公平性。名前は操作の名前）。
    pub kind: String,
    /// 名前（名前のない invariant は `invariant#1`、init は `init`）。
    pub name: String,
    /// `added` / `removed` / `changed`。
    pub change: String,
    /// 変更前の本体（トークンを空白でつないだもの。コメントと空白の違いは見ない）。
    pub before: Option<String>,
    pub after: Option<String>,
    /// `changed` のときの強さの変化: `same_in_scope` / `stronger` / `weaker` / `incomparable` / `unclassified`。
    pub classification: Option<String>,
    pub evidence: Option<Evidence>,
    /// 分類できないときの理由。
    pub reason: Option<String>,
    /// 検証を弱めるおそれがあるときの種類（`assertion_removed`・`assertion_weakened`・`assertion_unclassified`・`assumption_added`・`assumption_strengthened`）。
    pub risk: Option<String>,
    /// 人が読む説明。
    pub note: String,
    /// 変更後の仕様での宣言の行（1 から。消えた項目は変更前の行。JSON には出さない。hook が使う）。
    #[serde(skip)]
    pub line: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct DiffSummary {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub unchanged: usize,
    /// 検証を弱めるおそれのある変更があるか（あれば人が承認してから使う）。
    pub needs_approval: bool,
}

#[derive(Debug)]
pub struct DiffResult {
    pub items: Vec<DiffItem>,
    pub summary: DiffSummary,
}

fn risk_of(kind: &str, change: &str, class: Option<&str>) -> Option<&'static str> {
    let is_assert = kind == "assert";
    match (change, class) {
        ("removed", _) if is_assert => Some("assertion_removed"),
        ("added", _) if !is_assert => Some("assumption_added"),
        ("changed", Some("weaker" | "incomparable")) if is_assert => Some("assertion_weakened"),
        ("changed", Some("unclassified")) if is_assert => Some("assertion_unclassified"),
        ("changed", Some("stronger" | "incomparable" | "unclassified")) if !is_assert => {
            Some("assumption_strengthened")
        }
        _ => None,
    }
}

fn note_of(kind: &str, change: &str, class: Option<&str>, reason: Option<&str>) -> String {
    let what = match kind {
        "assert" => "表明",
        "invariant" => "invariant",
        _ => "init",
    };
    match (change, class) {
        ("added", _) if kind == "assert" => format!("{what}が増えました"),
        ("added", _) => format!("{what}が増えました。仮定が増えると、反例が隠れることがあります"),
        ("removed", _) if kind == "assert" => {
            format!("{what}が消えました。検証する性質が減っています")
        }
        ("removed", _) => format!("{what}が消えました。許される状態が増えます"),
        (_, Some("same_in_scope")) => {
            format!("{what}の書き方が変わりましたが、既定のスコープでは同じ意味です")
        }
        (_, Some("stronger")) if kind == "assert" => {
            format!("{what}が強くなりました（より厳しい性質を検査します）")
        }
        (_, Some("stronger")) => format!("{what}が強くなりました（許される状態が減ります）"),
        (_, Some("weaker")) if kind == "assert" => {
            format!(
                "{what}が弱くなりました。検査が通りやすくなっているので、変えてよいか人が確認してください"
            )
        }
        (_, Some("weaker")) => format!("{what}が弱くなりました（許される状態が増えます）"),
        (_, Some("incomparable")) => {
            format!("{what}が、強くも弱くもない形に変わりました。人が確認してください")
        }
        _ => format!(
            "{what}が変わりました。強さを分類できません{}",
            reason.map_or(String::new(), |r| format!("（{r}）"))
        ),
    }
}

/// 2 つの仕様を比べる。
pub fn diff_specs(before: SpecRef<'_>, after: SpecRef<'_>) -> DiffResult {
    let (b_items, b_struct, b_actions) = collect(before);
    let (a_items, a_struct, a_actions) = collect(after);
    let same_structure = b_struct == a_struct;
    let mut items: Vec<DiffItem> = Vec::new();
    let mut summary = DiffSummary::default();
    let pairs = pair_items(&b_items, &a_items);
    for (bi, b) in b_items.iter().enumerate() {
        match pairs[bi].map(|j| &a_items[j]) {
            None => {
                summary.removed += 1;
                items.push(DiffItem {
                    kind: b.kind.to_string(),
                    name: b.name.clone(),
                    change: "removed".into(),
                    before: Some(b.body_display.clone()),
                    after: None,
                    classification: None,
                    evidence: None,
                    reason: None,
                    risk: risk_of(b.kind, "removed", None).map(String::from),
                    note: note_of(b.kind, "removed", None, None),
                    line: before.parsed.line_index.resolve(b.decl_span).line,
                });
            }
            Some(a) if a.tokens == b.tokens => summary.unchanged += 1,
            Some(a) => {
                summary.changed += 1;
                let c = classify(before, after, b, a, same_structure);
                let risk = risk_of(b.kind, "changed", Some(c.classification));
                items.push(DiffItem {
                    kind: b.kind.to_string(),
                    name: b.name.clone(),
                    change: "changed".into(),
                    before: Some(b.body_display.clone()),
                    after: Some(a.body_display.clone()),
                    classification: Some(c.classification.to_string()),
                    evidence: c.evidence,
                    note: note_of(
                        b.kind,
                        "changed",
                        Some(c.classification),
                        c.reason.as_deref(),
                    ),
                    reason: c.reason,
                    risk: risk.map(String::from),
                    line: after.parsed.line_index.resolve(a.decl_span).line,
                });
            }
        }
    }
    let paired: Vec<usize> = pairs.iter().flatten().copied().collect();
    for (ai, a) in a_items.iter().enumerate() {
        if !paired.contains(&ai) {
            summary.added += 1;
            items.push(DiffItem {
                kind: a.kind.to_string(),
                name: a.name.clone(),
                change: "added".into(),
                before: None,
                after: Some(a.body_display.clone()),
                classification: None,
                evidence: None,
                reason: None,
                risk: risk_of(a.kind, "added", None).map(String::from),
                note: note_of(a.kind, "added", None, None),
                line: after.parsed.line_index.resolve(a.decl_span).line,
            });
        }
    }
    diff_fair(
        before,
        after,
        &b_actions,
        &a_actions,
        &mut items,
        &mut summary,
    );
    summary.needs_approval = items.iter().any(|i| i.risk.is_some());
    DiffResult { items, summary }
}

/// 公平性の強さの比べ方（`(strong, per_tuple)` の順序。どちらも偽が弱い）。
fn fair_class(b: &FairItem, a: &FairItem) -> &'static str {
    let le = |x: &FairItem, y: &FairItem| (!x.strong || y.strong) && (!x.per_tuple || y.per_tuple);
    match (le(b, a), le(a, b)) {
        (true, true) => "same_in_scope",
        (true, false) => "stronger",
        (false, true) => "weaker",
        (false, false) => "incomparable",
    }
}

fn fair_note(change: &str, class: Option<&str>, b: Option<&str>, a: Option<&str>) -> String {
    match (change, class) {
        ("added", _) => format!(
            "公平性（{}）が付きました。仮定が増えると、反例（活性の違反）が隠れることがあります",
            a.unwrap_or("fair")
        ),
        ("removed", _) => format!(
            "公平性（{}）が外れました。仮定が減るので、検証は強くなります",
            b.unwrap_or("fair")
        ),
        (_, Some("stronger")) => format!(
            "公平性が強くなりました（{} → {}）。仮定が増えると、反例が隠れることがあります",
            b.unwrap_or(""),
            a.unwrap_or("")
        ),
        (_, Some("weaker")) => format!(
            "公平性が弱くなりました（{} → {}）。仮定が減るので、検証は強くなります",
            b.unwrap_or(""),
            a.unwrap_or("")
        ),
        _ => format!(
            "公平性が、強くも弱くもない形に変わりました（{} → {}）。人が確認してください",
            b.unwrap_or(""),
            a.unwrap_or("")
        ),
    }
}

/// 操作の公平性を、操作の名前ごとに比べて `items` に足す。
fn diff_fair(
    before: SpecRef<'_>,
    after: SpecRef<'_>,
    b_actions: &[ActionFair],
    a_actions: &[ActionFair],
    items: &mut Vec<DiffItem>,
    summary: &mut DiffSummary,
) {
    let line_b = |sp: Span| before.parsed.line_index.resolve(sp).line;
    let line_a = |sp: Span| after.parsed.line_index.resolve(sp).line;
    let find_a = |name: &str| a_actions.iter().find(|(n, _, _)| n == name);
    for (name, bf, _) in b_actions {
        let af = find_a(name).and_then(|(_, f, _)| f.as_ref());
        match (bf, af) {
            (None, None) => {}
            (Some(b), None) => {
                summary.removed += 1;
                items.push(DiffItem {
                    kind: "fair".into(),
                    name: name.clone(),
                    change: "removed".into(),
                    before: Some(b.text.clone()),
                    after: None,
                    classification: None,
                    evidence: None,
                    reason: None,
                    risk: None,
                    note: fair_note("removed", None, Some(&b.text), None),
                    line: line_b(b.span),
                });
            }
            (None, Some(a)) => {
                summary.added += 1;
                items.push(DiffItem {
                    kind: "fair".into(),
                    name: name.clone(),
                    change: "added".into(),
                    before: None,
                    after: Some(a.text.clone()),
                    classification: None,
                    evidence: None,
                    reason: None,
                    risk: Some("assumption_added".into()),
                    note: fair_note("added", None, None, Some(&a.text)),
                    line: line_a(a.span),
                });
            }
            (Some(b), Some(a)) => {
                if b.strong == a.strong && b.per_tuple == a.per_tuple {
                    summary.unchanged += 1;
                    continue;
                }
                summary.changed += 1;
                let class = fair_class(b, a);
                let risk = matches!(class, "stronger" | "incomparable")
                    .then(|| "assumption_strengthened".to_string());
                items.push(DiffItem {
                    kind: "fair".into(),
                    name: name.clone(),
                    change: "changed".into(),
                    before: Some(b.text.clone()),
                    after: Some(a.text.clone()),
                    classification: Some(class.to_string()),
                    evidence: None,
                    reason: None,
                    risk,
                    note: fair_note("changed", Some(class), Some(&b.text), Some(&a.text)),
                    line: line_a(a.span),
                });
            }
        }
    }
    // after にだけある公平な操作（操作ごと新しく足された）
    for (name, af, _) in a_actions {
        let Some(a) = af else { continue };
        if b_actions.iter().any(|(n, _, _)| n == name) {
            continue;
        }
        summary.added += 1;
        items.push(DiffItem {
            kind: "fair".into(),
            name: name.clone(),
            change: "added".into(),
            before: None,
            after: Some(a.text.clone()),
            classification: None,
            evidence: None,
            reason: None,
            risk: Some("assumption_added".into()),
            note: fair_note("added", None, None, Some(&a.text)),
            line: line_a(a.span),
        });
    }
}

/// 診断の一覧（`before` / `after` どちらの仕様のものか分かるようにする）。
pub fn tag_diagnostics(which: &str, ds: &[DiagnosticJson]) -> Vec<DiagnosticJson> {
    ds.iter()
        .map(|d| {
            let mut d = d.clone();
            d.message = format!("（{which}）{}", d.message);
            d.message_en = format!("({which}) {}", d.message_en);
            d
        })
        .collect()
}

/// 診断の一覧と比較の結果をまとめた、`uso800 diff --json`・MCP の `diff_spec` の出力。
#[derive(Debug, Serialize)]
pub struct DiffReport {
    pub schema_version: String,
    /// 2 つの仕様が読めて比べられたか。
    pub ok: bool,
    pub diagnostics: Vec<DiagnosticJson>,
    pub summary: Option<DiffSummary>,
    pub items: Vec<DiffItem>,
}

/// 2 つの仕様のテキストを読んで比べる。どちらかが読めなければ `ok: false`（診断に before・after のどちらかを付ける）。
pub fn diff_texts(before_name: &str, before: &str, after_name: &str, after: &str) -> DiffReport {
    let b = load_side(before_name, before);
    let a = load_side(after_name, after);
    match (b, a) {
        (Ok(b), Ok(a)) => {
            let r = diff_specs(b.as_ref(), a.as_ref());
            DiffReport {
                schema_version: crate::result::SCHEMA_VERSION.to_string(),
                ok: true,
                diagnostics: Vec::new(),
                summary: Some(r.summary),
                items: r.items,
            }
        }
        (b, a) => {
            let mut ds = Vec::new();
            if let Err(e) = b {
                ds.extend(tag_diagnostics("before", &e));
            }
            if let Err(e) = a {
                ds.extend(tag_diagnostics("after", &e));
            }
            DiffReport {
                schema_version: crate::result::SCHEMA_VERSION.to_string(),
                ok: false,
                diagnostics: ds,
                summary: None,
                items: Vec::new(),
            }
        }
    }
}
