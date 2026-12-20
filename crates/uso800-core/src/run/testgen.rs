//! 実装のテストケースの生成（Round 12 の I1: `uso800 testgen`）。
//!
//! 仕様から、実装を試すケースを、トレースの検査（`conformance`）が読むログと**同じ形**で出す。
//! 実装が再生して自分のログを `uso800 trace` に渡せば、往復で確かめられる。
//!
//! - **状態遷移の仕様**（`action` がある）
//!   - accept: 仕様で到達できるトレース（`init` から action を重ねたもの）。`--next` と同じ「いまと違う解だけを許す節」で、
//!     本質的に違う（対称性を除いた）ものを `count` 個まで。長さは `steps`（状態の数）。action だけの道（stuttering なし）
//!   - reject（step）: accept のトレースの状態で、ガードが偽になる action と引数の組。「実装はこの操作を拒まなければならない」
//! - **構造だけの仕様**（`action` がない）
//!   - accept: 構造の制約と `invariant` をすべて満たすインスタンス（`run` と同じ探索）
//!   - reject: `invariant` を 1 つだけ破り、ほかはすべて満たすインスタンス（`invariant` ごとに 1 つ）。
//!     破れない（ほかの制約から導かれる）ものは飛ばして、理由を書く
//!
//! 出したケースは、出す前に自分で確かめる（accept はログとして読み直して `conforms`、reject は期待どおりのずれ）。
//! 食い違えば内部エラー（翻訳器か変換の不整合）。
//!
//! 有界: スコープ（sig ごとの原子の数）・長さ・個数の範囲での話。結果に `bounds` と、打ち切ったか・尽きたかを必ず出す。

use serde::Serialize;
use serde_json::{Map, Value};
use uso800_sat::{Lit, SatBackend, SatResult};
use uso800_syntax::diag::SpanJson;
use uso800_syntax::{Diagnostic, DiagnosticJson, LineIndex, Span};

use super::*;
use crate::conformance::{
    ActionRec, Namer, OrderedValue, action_value, check_resolved, fact_label, log_object, resolve,
};
use crate::result::{CommandJson, OrderedMap, SCHEMA_VERSION, SourceInfo, SourceJson};

/// 生成の指定。
#[derive(Clone, Debug)]
pub struct GenOptions {
    /// accept のケース（トレース・インスタンス）の数の上限。
    pub count: usize,
    /// トレースの長さ（状態の数）。
    pub steps: usize,
    /// 最上位の sig ごとの原子の数の上限（`for N`）。
    pub scope: usize,
    /// 整数のビット幅（書かなければ既定）。
    pub bits: Option<i64>,
    /// action ごとの reject（step）の数の上限。
    pub rejects_per_action: usize,
    /// `--cover`: accept のトレースがどれも必ず含む操作の名前（Round 31。状態遷移の仕様だけ）。
    pub cover: Vec<String>,
    /// `--single-term`: reject は「ガードの項のうちちょうど 1 つだけが偽」のものだけを出す（Round 33）。
    pub single_term: bool,
    /// ケースの形を、`run --json` の `result.trace` と同じトレースにする（`--format trace`。Round 33）。
    pub trace_form: bool,
}

impl Default for GenOptions {
    fn default() -> GenOptions {
        GenOptions {
            count: 3,
            steps: 4,
            scope: 2,
            bits: None,
            rejects_per_action: 2,
            cover: Vec::new(),
            single_term: false,
            trace_form: false,
        }
    }
}

/// 操作の名前を、操作の番号にする（`--cover`・`--weight` の名前。重複は 1 つにする）。
/// 誤りは、日本語の説明（あるのは次のとおり、の一覧つき）。
pub fn resolve_actions(model: &Model, names: &[String]) -> Result<Vec<usize>, String> {
    let mut out: Vec<usize> = Vec::new();
    for n in names {
        match model.actions.iter().position(|a| &a.name == n) {
            Some(i) => {
                if !out.contains(&i) {
                    out.push(i);
                }
            }
            None => {
                let have: Vec<&str> = model.actions.iter().map(|a| a.name.as_str()).collect();
                return Err(if have.is_empty() {
                    format!("操作「{n}」はありません（この仕様には action がありません）")
                } else {
                    format!("操作「{n}」はありません。あるのは: {}", have.join("、"))
                });
            }
        }
    }
    Ok(out)
}

/// 操作ごとの網羅の表の 1 行（ケースの中の出現の数。Round 31）。
#[derive(Clone, Debug, Serialize)]
pub struct ActionCoverJson {
    pub name: String,
    /// 出したすべてのケースで、この操作を実行した延べ回数。
    pub occurrences: usize,
    /// この操作を 1 回でも含むケースの数。
    pub cases: usize,
    /// `--cover` で指定した操作か。
    pub required: bool,
}

/// 操作ごとの網羅の表（accept のトレースだけを数える。Round 31）。
#[derive(Clone, Debug, Serialize)]
pub struct CoverageJson {
    /// 数えたケース（accept のトレース）の数。
    pub cases: usize,
    pub actions: Vec<ActionCoverJson>,
    /// `--cover` で指定した操作の名前。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cover: Vec<String>,
    /// 指定したのに、どれかのケースに出なかった操作（あれば警告 `E0381`）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unmet: Vec<String>,
    /// accept のトレースの操作の列が、何通りあるか（Round 33。2 本以上のときだけ）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distinct_sequences: Option<usize>,
    /// 2 本の組すべてについて、操作の列の違う位置の数の最小（0 は同じ列）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_distance: Option<usize>,
    /// 2 本の組すべての、違う位置の数の平均（小数 2 桁）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mean_distance: Option<f64>,
}

/// accept のトレースの操作の列の違い: （列が何通りか, 組ごとの違う位置の数の最小, 平均）。2 本未満は `None`。
pub fn sequence_diversity(recs: &[Vec<ActionRec>]) -> Option<(usize, usize, f64)> {
    if recs.len() < 2 {
        return None;
    }
    let seqs: Vec<Vec<usize>> = recs
        .iter()
        .map(|rs| rs.iter().map(|r| r.action).collect())
        .collect();
    let distinct = seqs.iter().collect::<HashSet<_>>().len();
    let (mut min, mut sum, mut n) = (usize::MAX, 0usize, 0usize);
    for i in 0..seqs.len() {
        for j in i + 1..seqs.len() {
            let d = seqs[i].iter().zip(&seqs[j]).filter(|(a, b)| a != b).count()
                + seqs[i].len().abs_diff(seqs[j].len());
            min = min.min(d);
            sum += d;
            n += 1;
        }
    }
    let mean = (sum as f64 / n as f64 * 100.0).round() / 100.0;
    Some((distinct, min, mean))
}

/// accept のトレースの操作の記録から、網羅の表を作る。
pub fn coverage_of(model: &Model, recs: &[Vec<ActionRec>], cover: &[usize]) -> CoverageJson {
    let actions: Vec<ActionCoverJson> = model
        .actions
        .iter()
        .enumerate()
        .map(|(ai, a)| ActionCoverJson {
            name: a.name.clone(),
            occurrences: recs.iter().flatten().filter(|r| r.action == ai).count(),
            cases: recs
                .iter()
                .filter(|rs| rs.iter().any(|r| r.action == ai))
                .count(),
            required: cover.contains(&ai),
        })
        .collect();
    let unmet = cover
        .iter()
        .filter(|&&ai| recs.is_empty() || recs.iter().any(|rs| !rs.iter().any(|r| r.action == ai)))
        .map(|&ai| model.actions[ai].name.clone())
        .collect();
    let div = sequence_diversity(recs);
    CoverageJson {
        distinct_sequences: div.map(|d| d.0),
        min_distance: div.map(|d| d.1),
        mean_distance: div.map(|d| d.2),
        cases: recs.len(),
        actions,
        cover: cover
            .iter()
            .map(|&ai| model.actions[ai].name.clone())
            .collect(),
        unmet,
    }
}

/// 生成の失敗。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenError {
    Unsupported(Vec<Reason>),
    Resource(String),
    Internal(String),
    /// `--timeout`（Round 25）の時間の上限に達して、決着がつかなかった。
    Timeout(String),
}

/// 時間の上限に達したときの文面（日本語・英語）。
fn timeout_pair() -> (String, String) {
    crate::partial::timeout_message()
}

/// 数え上げの結果。
struct Enumerated {
    sols: Vec<Vec<Instance>>,
    /// これで尽きたか。
    exhausted: bool,
    /// 時間の上限で止まったか（`exhausted` は `false`）。
    timed_out: bool,
}

/// 飛ばしたもの（reject を作れなかった invariant など）。
#[derive(Clone, Debug, Serialize)]
pub struct SkippedJson {
    pub what: String,
    pub reason: String,
    pub reason_en: String,
}

/// どこまで調べたか。
#[derive(Clone, Debug, Serialize)]
pub struct GenBoundsJson {
    pub scopes: OrderedMap<usize>,
    pub exact: Vec<String>,
    /// 頼んだトレースの長さ（状態の数。構造だけの仕様は `null`）。
    pub steps: Option<i64>,
    /// 実際に出したトレースの長さ（頼んだ長さのトレースがなければ、短い長さに落とす）。
    pub steps_used: Option<i64>,
    pub bits: i64,
    /// 頼んだ accept の数。
    pub count: usize,
    /// accept がこれで尽きたか（本質的に違うものがもうない）。`false` は「個数の上限で止めた」か「決着がつかなかった」。
    pub exhausted: bool,
    /// 時間の上限（`--timeout`）で、数え上げが途中で止まったか（`true` のときだけ付く。Round 25）。
    /// `exhausted` が `false` でも、尽きたとは限らない。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
    /// 有界検査は常に `false`。
    pub complete: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct GenSummary {
    /// `state_machine`（action のある仕様）か `structure`。
    pub mode: &'static str,
    pub accept: usize,
    pub reject: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct TestgenJson {
    pub schema_version: &'static str,
    pub tool: crate::result::ToolJson,
    pub source: SourceJson,
    pub command: CommandJson,
    /// `ok`（ケースを出した）・`unsat`（範囲内に accept のケースがない = 仕様が矛盾している）・
    /// `unsupported`・`resource_limit`・`internal_error`。
    pub status: &'static str,
    pub bounds: GenBoundsJson,
    pub diagnostics: Vec<DiagnosticJson>,
    pub summary: Option<GenSummary>,
    pub cases: Vec<OrderedValue>,
    pub skipped: Vec<SkippedJson>,
    /// 操作ごとの出現の数（網羅の表。状態遷移の仕様だけ。Round 31）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<CoverageJson>,
    /// reject の網羅（ガードの項ごと。状態遷移の仕様で `--rejects` が 1 以上のとき。Round 33）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reject_coverage: Option<RejectCoverageJson>,
}

/// 生成したケース（出力と同じ JSON のオブジェクト）。
struct Generated {
    cases: Vec<Value>,
    skipped: Vec<SkippedJson>,
    mode: &'static str,
    accept: usize,
    reject: usize,
    steps_used: Option<usize>,
    exhausted: bool,
    timed_out: bool,
    coverage: Option<CoverageJson>,
    reject_coverage: Option<RejectCoverageJson>,
}

fn bounds_json(
    bounds: &Bounds,
    opts: &GenOptions,
    steps: Option<usize>,
    used: Option<usize>,
    exhausted: bool,
    timed_out: bool,
) -> GenBoundsJson {
    GenBoundsJson {
        scopes: OrderedMap(
            bounds
                .shown
                .iter()
                .map(|s| (s.name.clone(), s.count))
                .collect(),
        ),
        exact: bounds
            .shown
            .iter()
            .filter(|s| s.exact)
            .map(|s| s.name.clone())
            .collect(),
        steps: steps.map(|s| s as i64),
        steps_used: used.map(|s| s as i64),
        bits: bounds.bits as i64,
        count: opts.count,
        exhausted,
        timed_out,
        complete: false,
    }
}

/// 状態遷移の仕様のケース（`trace`・`step`）を、`run --json` の `result.trace` と同じ形のトレースを持つケースに直す
/// （Round 33。`uso800 testgen --format trace`・`simulate --cases-format trace`）。
///
/// 返すケースは、`id`・`kind`・`expect`・`reason`・`reason_en` などのメタ情報と、`trace`（`run --json` の `result.trace`）。
/// reject（`step`）は、拒むべき操作の手前までのトレースと、`attempt`（`{ name, args }`。引数の原子の id はトレースのもの）。
/// ログの形（`sigs`・`static`・`states`・`actions`）のキーは持たない。
pub fn cases_to_trace_form(model: &Model, cases: &[Value]) -> Result<Vec<Value>, String> {
    if model.actions.is_empty() {
        return Err(
            "トレースの形で出せるのは、action のある仕様（状態遷移）のケースだけです".into(),
        );
    }
    let p = prepare(model, &GenOptions::default()).map_err(|e| match e {
        GenError::Unsupported(rs) => rs
            .iter()
            .map(|r| r.ja.clone())
            .collect::<Vec<_>>()
            .join(" / "),
        GenError::Resource(s) | GenError::Internal(s) | GenError::Timeout(s) => s,
    })?;
    let mut out = Vec::with_capacity(cases.len());
    for c in cases {
        let id = c["id"].as_str().unwrap_or("?").to_string();
        let r = resolve(model, c).map_err(|es| {
            format!(
                "ケース {id} を読めません: {}",
                es.iter()
                    .map(|e| format!("{} {}", e.path, e.ja))
                    .collect::<Vec<_>>()
                    .join(" / ")
            )
        })?;
        let n = r.states.len();
        let mut trace = Trace {
            states: r.states.clone(),
            loop_to: 0,
            deadlock: true,
            inductive: None,
            steps: Vec::new(),
        };
        let mut steps = Vec::with_capacity(n.saturating_sub(1));
        for t in 0..n.saturating_sub(1) {
            let given = if r.actions_given {
                r.actions.get(t).and_then(Option::as_ref)
            } else {
                None
            };
            let step = match given {
                Some(a) => match a.index {
                    Some(ai) => Step::Action {
                        action: ai,
                        args: a.args.clone(),
                    },
                    None => Step::Stutter,
                },
                None => {
                    let mut ev = Evaluator::for_trace(model, &trace);
                    ev.explain_step(t)
                        .map_err(|e| format!("ケース {id}: {e:?}"))?
                }
            };
            steps.push(step);
        }
        trace.steps = steps;
        let attempt_step = r.attempt.as_ref().and_then(|a| {
            a.index.map(|ai| Step::Action {
                action: ai,
                args: a.args.clone(),
            })
        });
        let (tj, att) = crate::result::case_trace_json(&p, &trace, attempt_step.as_ref());
        let mut m = Map::new();
        if let Some(o) = c.as_object() {
            for (k, v) in o {
                if !["sigs", "static", "states", "actions", "attempt", "bits"].contains(&k.as_str())
                {
                    m.insert(k.clone(), v.clone());
                }
            }
        }
        m.insert(
            "trace".into(),
            serde_json::to_value(&tj).map_err(|e| e.to_string())?,
        );
        if let Some(a) = att {
            m.insert(
                "attempt".into(),
                serde_json::to_value(&a).map_err(|e| e.to_string())?,
            );
        }
        out.push(Value::Object(m));
    }
    Ok(out)
}

/// テストケースを生成する。`src` は結果の `source` と、ガードの式の文字列に使う。
pub fn generate_json<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    opts: &GenOptions,
) -> TestgenJson {
    let index = LineIndex::new(src.text);
    let diagnostics: Vec<DiagnosticJson> = warnings
        .iter()
        .map(|d| d.to_json(&index, src.file))
        .collect();
    let state_machine = !model.actions.is_empty();
    let steps = state_machine.then_some(opts.steps);
    let head = |status: &'static str, bounds: GenBoundsJson, diagnostics: Vec<DiagnosticJson>| {
        TestgenJson {
            schema_version: SCHEMA_VERSION,
            tool: crate::result::ToolJson {
                name: "uso800",
                version: env!("CARGO_PKG_VERSION"),
                solver: B::default().name().to_string(),
            },
            source: SourceJson {
                file: src.file.to_string(),
                sha256: crate::result::sha256_hex(src.text),
            },
            command: CommandJson {
                index: None,
                kind: "testgen",
                name: None,
            },
            status,
            bounds,
            diagnostics,
            summary: None,
            cases: Vec::new(),
            skipped: Vec::new(),
            coverage: None,
            reject_coverage: None,
        }
    };
    let cover = match resolve_actions(model, &opts.cover) {
        Ok(c) => c,
        Err(msg) => {
            let mut diags = diagnostics;
            diags.push(plain_diag(
                src,
                uso800_syntax::codes::COVER_UNKNOWN,
                format!("--cover: {msg}"),
                format!("--cover: {msg}"),
            ));
            return head("unsupported", bounds_json_empty(opts, steps), diags);
        }
    };
    if !cover.is_empty() && !state_machine {
        let mut diags = diagnostics;
        diags.push(plain_diag(
            src,
            uso800_syntax::codes::COVER_UNKNOWN,
            "--cover は action のある仕様（状態遷移）だけに使えます".to_string(),
            "--cover needs a spec with actions (a state machine)".to_string(),
        ));
        return head("unsupported", bounds_json_empty(opts, steps), diags);
    }
    let prepared = match prepare(model, opts) {
        Ok(p) => p,
        Err(e) => {
            let empty = GenBoundsJson {
                scopes: OrderedMap(Vec::new()),
                exact: Vec::new(),
                steps: steps.map(|s| s as i64),
                steps_used: None,
                bits: opts.bits.unwrap_or(crate::bounds::DEFAULT_BITS as i64),
                count: opts.count,
                exhausted: false,
                timed_out: false,
                complete: false,
            };
            let mut diags = diagnostics;
            let (status, ja, en, code) = match e {
                GenError::Unsupported(rs) => (
                    "unsupported",
                    rs.iter()
                        .map(|r| r.ja.clone())
                        .collect::<Vec<_>>()
                        .join(" / "),
                    rs.iter()
                        .map(|r| r.en.clone())
                        .collect::<Vec<_>>()
                        .join(" / "),
                    "E0390",
                ),
                GenError::Resource(s) => ("resource_limit", s.clone(), s, "E0901"),
                GenError::Internal(s) => ("internal_error", s.clone(), s, "E0900"),
                GenError::Timeout(s) => ("timeout", s, timeout_pair().1, "E0902"),
            };
            diags.push(plain_diag(src, code, ja, en));
            return head(status, empty, diags);
        }
    };
    let bounds = prepared.bounds().cloned();
    let Some(bounds) = bounds else {
        let empty = bounds_json_empty(opts, steps);
        let mut diags = diagnostics;
        diags.push(plain_diag(
            src,
            "E0901",
            "スコープを決められません".to_string(),
            "cannot resolve the scope".to_string(),
        ));
        return head("resource_limit", empty, diags);
    };
    match gen_cases::<B>(model, src, &index, &prepared, &bounds, opts, &cover) {
        Ok(g) => {
            let mut j = head(
                if g.accept == 0 { "unsat" } else { "ok" },
                bounds_json(&bounds, opts, steps, g.steps_used, g.exhausted, g.timed_out),
                diagnostics,
            );
            if g.timed_out {
                j.diagnostics.push(crate::result::timeout_warning(src.file));
            }
            if let Some(c) = &g.coverage
                && !c.unmet.is_empty()
            {
                let (ja, en) = (
                    format!(
                        "--cover で指定した操作（{}）を含むトレースを、このスコープ・長さ（steps = {}）で作れませんでした。steps を増やしてください",
                        c.unmet.join("、"),
                        opts.steps
                    ),
                    format!(
                        "no trace containing the --cover action(s) ({}) was found within this scope and length (steps = {}); increase --steps",
                        c.unmet.join(", "),
                        opts.steps
                    ),
                );
                let mut d = plain_diag(src, uso800_syntax::codes::COVER_UNMET, ja, en);
                d.severity = uso800_syntax::Severity::Warning;
                j.diagnostics.push(d);
            }
            j.coverage = g.coverage;
            j.reject_coverage = g.reject_coverage;
            j.summary = Some(GenSummary {
                mode: g.mode,
                accept: g.accept,
                reject: g.reject,
                skipped: g.skipped.len(),
            });
            j.cases = g.cases.into_iter().map(OrderedValue).collect();
            if opts.trace_form {
                let plain: Vec<Value> = j.cases.iter().map(|c| c.0.clone()).collect();
                match cases_to_trace_form(model, &plain) {
                    Ok(v) => j.cases = v.into_iter().map(OrderedValue).collect(),
                    Err(msg) => {
                        j.status = if model.actions.is_empty() {
                            "unsupported"
                        } else {
                            "internal_error"
                        };
                        j.diagnostics
                            .push(plain_diag(src, "E0900", msg.clone(), msg));
                    }
                }
            }
            j.skipped = g.skipped;
            j
        }
        Err(e) => {
            let mut diags = diagnostics;
            let (status, msg, code) = match e {
                GenError::Unsupported(rs) => (
                    "unsupported",
                    rs.iter()
                        .map(|r| r.ja.clone())
                        .collect::<Vec<_>>()
                        .join(" / "),
                    "E0390",
                ),
                GenError::Resource(s) => ("resource_limit", s, "E0901"),
                GenError::Internal(s) => ("internal_error", s, "E0900"),
                GenError::Timeout(s) => ("timeout", s, "E0902"),
            };
            let en = if code == "E0902" {
                timeout_pair().1
            } else {
                msg.clone()
            };
            diags.push(plain_diag(src, code, msg, en));
            head(
                status,
                bounds_json(&bounds, opts, steps, None, false, false),
                diags,
            )
        }
    }
}

fn bounds_json_empty(opts: &GenOptions, steps: Option<usize>) -> GenBoundsJson {
    GenBoundsJson {
        scopes: OrderedMap(Vec::new()),
        exact: Vec::new(),
        steps: steps.map(|s| s as i64),
        steps_used: None,
        bits: opts.bits.unwrap_or(crate::bounds::DEFAULT_BITS as i64),
        count: opts.count,
        exhausted: false,
        timed_out: false,
        complete: false,
    }
}

fn plain_diag(src: &SourceInfo<'_>, code: &str, ja: String, en: String) -> DiagnosticJson {
    DiagnosticJson {
        code: code.to_string(),
        severity: uso800_syntax::Severity::Error,
        message: ja,
        message_en: en,
        span: SpanJson {
            file: src.file.to_string(),
            line: 1,
            col: 1,
            end_line: 1,
            end_col: 1,
        },
        expected: None,
        found: None,
        fix: None,
    }
}

/// 範囲の確定と、未対応の検出（`run` と同じ走査）。
fn prepare<'m>(model: &'m Model, opts: &GenOptions) -> Result<Prepared<'m>, GenError> {
    if opts.count == 0 || opts.steps == 0 || opts.scope == 0 {
        return Err(GenError::Internal(
            "count・steps・scope は 1 以上でなければなりません".into(),
        ));
    }
    if opts.steps > MAX_STEPS {
        return Err(GenError::Resource(format!(
            "steps が上限（{MAX_STEPS}）を超えます。小さくしてください"
        )));
    }
    let meta = Meta {
        kind: TaskKind::Run,
        index: None,
        name: None,
        scope: ScopeSpec {
            default: Some(opts.scope as i64),
            per_sig: Vec::new(),
            steps: Some(1),
            bits: opts.bits,
            seq: None,
            unbounded_steps: false,
            inst: None,
            inst_widen: false,
            widened: Vec::new(),
        },
        span: Span::new(0, 0),
        property_span: None,
        deadlock: false,
        inductive: false,
        suite: None,
        relation: None,
    };
    let goal = Goal {
        body: GoalBody::Nothing,
        negate: false,
    };
    let p = prepare_goal(model, meta, Some(goal), false, None);
    match &p.state {
        State::Unsupported(r) => Err(GenError::Unsupported(r.clone())),
        State::Resource(s) => Err(GenError::Resource(s.clone())),
        _ => Ok(p),
    }
}

// ---- 翻訳 ----

/// 長さ `n` の道（action だけを `n - 1` 回。stuttering は数えない）。最後の状態は自分に戻る。
///
/// 返すのは、道と、「状態 `t` → `t + 1` の遷移が操作 `ai` を満たすか」のゲート（`t` の昇順、`ai` の昇順の平らな列。
/// 操作の列の違うものを求めるのに使う。Round 33）。`reach` が `Some((ai, k))` なら、どこかの状態で操作 `ai` の
/// ガードの項 `k` だけが偽になる引数がある、という制約も足す（reject の網羅用。ゲートの列は空）。
fn translate_path<'m>(
    model: &'m Model,
    bounds: &Bounds,
    n: usize,
    cover: &[usize],
    reach: Option<(usize, usize)>,
) -> Result<(Ready<'m>, Vec<Gate>), TransError> {
    let mut tr = Translator::lasso(model, bounds.clone(), n, LoopMode::Fixed(n - 1));
    let mut cons = tr.build_structure()?;
    add_facts(&mut tr, &mut cons)?;
    cons.set(Group::Transition);
    for t in 0..n - 1 {
        let g = tr.action_step_gate(t)?;
        cons.push(g);
    }
    // `--cover`: 指定した操作を、どれも 1 回は含む
    for &ai in cover {
        let mut occ = Vec::with_capacity(n - 1);
        for t in 0..n - 1 {
            occ.push(tr.action_fires_gate(t, ai)?);
        }
        let g = tr.c.or(&occ);
        cons.push(g);
    }
    if let Some((ai, k)) = reach {
        let mut any = Vec::with_capacity(n);
        for t in 0..n {
            any.push(tr.guard_term_only_false_gate(t, ai, k)?);
        }
        let g = tr.c.or(&any);
        cons.push(g);
    }
    let mut fires = Vec::new();
    if reach.is_none() {
        for t in 0..n - 1 {
            for ai in 0..model.actions.len() {
                fires.push(tr.action_fires_gate(t, ai)?);
            }
        }
    }
    let symmetry_preds = add_symmetry(&mut tr, &mut cons);
    let (groups, hard, root) = group_up(&mut tr, cons);
    Ok((
        ready_of(tr, root, groups, hard, Some(n), symmetry_preds),
        fires,
    ))
}

/// 1 つの状態（構造だけの仕様は静的な解）。`violate` が `Some(i)` なら、`facts[i]`（invariant）だけを偽にする。
fn translate_single<'m>(
    model: &'m Model,
    bounds: &Bounds,
    violate: Option<usize>,
) -> Result<Ready<'m>, TransError> {
    let temporal = model.features().temporal;
    let mut tr = if temporal {
        Translator::lasso(model, bounds.clone(), 1, LoopMode::Fixed(0))
    } else {
        Translator::new(model, bounds.clone())
    };
    let mut cons = tr.build_structure()?;
    for (i, f) in model.facts.iter().enumerate() {
        tr.set_time(0);
        match f.kind {
            FactKind::Invariant(_) => {
                cons.set(Group::Invariant(i));
                let g = if violate == Some(i) {
                    pick(&mut tr, &f.body, true)?
                } else {
                    tr.boolean(&f.body)?
                };
                cons.push(g);
            }
            FactKind::Init => {
                cons.set(Group::Init(i));
                let g = tr.boolean(&f.body)?;
                cons.push(g);
            }
        }
    }
    tr.set_time(0);
    let symmetry_preds = add_symmetry(&mut tr, &mut cons);
    let (groups, hard, root) = group_up(&mut tr, cons);
    Ok(ready_of(
        tr,
        root,
        groups,
        hard,
        temporal.then_some(1),
        symmetry_preds,
    ))
}

fn ready_of<'m>(
    tr: Translator<'m>,
    root: Gate,
    groups: Vec<(Group, Gate)>,
    hard: Gate,
    steps: Option<usize>,
    symmetry_preds: usize,
) -> Ready<'m> {
    Ready {
        tr,
        root,
        groups,
        hard,
        params: Vec::new(),
        param_mats: Vec::new(),
        goal: Goal {
            body: GoalBody::Nothing,
            negate: false,
        },
        steps,
        deadlock: false,
        inductive: None,
        prop: None,
        goal_time: 0,
        symmetry_preds,
        example: None,
        step_only: false,
        order_fixed: false,
    }
}

// ---- 求解（いまと違う解を順に） ----

/// 解 `states` と違う解だけを許す節（解を決めているゲートのどれかが、いまと違う値になる）。
fn block_states<B: SatBackend>(
    r: &Ready<'_>,
    enc: &mut CnfEncoder,
    backend: &mut B,
    states: &[Instance],
) -> Vec<Lit> {
    let mut seen: HashSet<Gate> = HashSet::new();
    let mut clause: Vec<Lit> = Vec::new();
    let mut add = |g: Gate, val: bool, enc: &mut CnfEncoder, backend: &mut B| {
        let pos = g.positive();
        if pos == Gate::TRUE.positive() || !seen.insert(pos) {
            return;
        }
        let val = val ^ g.is_negated();
        let l = enc.lit(&r.tr.c, backend, pos);
        clause.push(if val { !l } else { l });
    };
    for (t, inst) in states.iter().enumerate().take(r.tr.states()) {
        for (si, mat) in r.tr.sig_mats[t].iter().enumerate() {
            for (tp, g) in mat.iter() {
                add(g, inst.sig_members[si][tp[0]], enc, backend);
            }
        }
        for (fi, mat) in r.tr.field_mats[t].iter().enumerate() {
            for (tp, g) in mat.iter() {
                add(g, inst.fields[fi].contains(&tp), enc, backend);
            }
        }
    }
    clause
}

fn done(sols: Vec<Vec<Instance>>, exhausted: bool, timed_out: bool) -> Enumerated {
    Enumerated {
        sols,
        exhausted,
        timed_out,
    }
}

/// 互いに違う解を `max` 個まで求める。時間の上限で止まったときは `timed_out`（`exhausted` は `false`）。
fn enumerate<B: SatBackend + Default>(
    p: &Prepared<'_>,
    r: &Ready<'_>,
    max: usize,
) -> Result<Enumerated, GenError> {
    enumerate_ex::<B>(p, r, max, &[], &[])
}

/// `enumerate` の、次の 2 つを足した版（Round 33）。
/// `profile` が空でなければ、解を 1 つ見つけるたびに、**どの遷移でどの操作を満たすか**（`profile` のゲートの値の組）が
/// 同じ解を禁じる（状態の違いではなく、操作の列の違うものを求める）。空なら、状態が同じ解を禁じる（これまでどおり）。
/// `prior` の解は、はじめから禁じる。
fn enumerate_ex<B: SatBackend + Default>(
    p: &Prepared<'_>,
    r: &Ready<'_>,
    max: usize,
    profile: &[Gate],
    prior: &[Vec<Instance>],
) -> Result<Enumerated, GenError> {
    let mut backend = B::default();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&r.tr.c, &mut backend, r.root);
    for states in prior {
        let clause = block_states(r, &mut enc, &mut backend, states);
        if !clause.is_empty() {
            backend.add_clause(&clause);
        }
    }
    let mut out: Vec<Vec<Instance>> = Vec::new();
    loop {
        match backend.solve(&[]) {
            SatResult::Unsat => return Ok(done(out, true, false)),
            SatResult::Unknown => {
                return Ok(done(out, false, uso800_sat::time_limit_hit()));
            }
            SatResult::Sat => {}
        }
        let vals = r.tr.c.eval_all(&|id| {
            enc.input_lit(id)
                .and_then(|l| backend.value(l))
                .unwrap_or(false)
        });
        if !Prepared::gate_val(&vals, r.root) {
            return Err(GenError::Internal(
                "SAT ソルバーの答えが回路の根を満たしていません（CNF 変換の不整合）".into(),
            ));
        }
        let states: Vec<Instance> = (0..r.tr.states())
            .map(|t| p.decode_instance(r, &vals, t))
            .collect();
        out.push(states.clone());
        if out.len() >= max {
            return Ok(done(out, false, false));
        }
        let clause = if profile.is_empty() {
            block_states(r, &mut enc, &mut backend, &states)
        } else {
            let mut clause = Vec::new();
            for &g in profile {
                let pos = g.positive();
                if pos == Gate::TRUE.positive() {
                    continue;
                }
                let val = Prepared::gate_val(&vals, g) ^ g.is_negated();
                let l = enc.lit(&r.tr.c, &mut backend, pos);
                clause.push(if val { !l } else { l });
            }
            clause
        };
        if clause.is_empty() {
            return Ok(done(out, true, false));
        }
        backend.add_clause(&clause);
    }
}

fn trans_to_gen(e: TransError) -> GenError {
    match trans_error(e) {
        OutcomeKind::Unsupported(r) => GenError::Unsupported(r),
        OutcomeKind::ResourceLimit(s) => GenError::Resource(s),
        _ => GenError::Internal("翻訳に失敗しました".into()),
    }
}

// ---- ケースの組み立て ----

fn case_head(id: &str, kind: &str, expect: &str, ja: &str, en: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("id".into(), id.into());
    m.insert("kind".into(), kind.into());
    m.insert("expect".into(), expect.into());
    m.insert("reason".into(), ja.into());
    m.insert("reason_en".into(), en.into());
    m
}

/// reject（step）のケースを再生するログ: 最後の状態を 1 つ足し、`attempt` を最後の遷移の action にする。
/// 実装が拒まなければならない操作を、仕様が許さないことの確認（`uso800 trace` が `diverges`）に使う。
pub fn replay_reject_step(case: &Value) -> Option<Value> {
    let mut obj = case.as_object()?.clone();
    let attempt = obj.get("attempt")?.clone();
    let states = obj.get("states")?.as_array()?.clone();
    let last = states.last()?.clone();
    let mut states = states;
    states.push(last);
    let n = states.len();
    let mut actions: Vec<Value> = match obj.get("actions") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    while actions.len() + 2 < n {
        actions.push(Value::Null);
    }
    actions.push(attempt);
    obj.insert("states".into(), Value::Array(states));
    obj.insert("actions".into(), Value::Array(actions));
    obj.remove("attempt");
    Some(Value::Object(obj))
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn args_text(model: &Model, namer: &Namer, inst: &Instance, args: &[(VarId, RelVal)]) -> String {
    if args.is_empty() {
        return String::new();
    }
    let items: Vec<String> = args
        .iter()
        .map(|(v, val)| {
            let lv = model.var(*v);
            let vs = crate::conformance::arg_cells(namer, inst, lv, val);
            let vs = if lv.seq {
                format!("[{}]", vs.join(", "))
            } else if vs.len() == 1 {
                vs[0].clone()
            } else {
                format!("{{{}}}", vs.join(", "))
            };
            format!("{} = {}", model.var(*v).name, vs)
        })
        .collect();
    format!("[{}]", items.join(", "))
}

/// 生成するケースの本体。
fn gen_cases<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    _index: &LineIndex,
    p: &Prepared<'_>,
    bounds: &Bounds,
    opts: &GenOptions,
    cover: &[usize],
) -> Result<Generated, GenError> {
    if model.actions.is_empty() {
        gen_structure::<B>(model, src, p, bounds, opts)
    } else {
        gen_machine::<B>(model, src, p, bounds, opts, cover)
    }
}

/// 出す前の確かめ: ログとして読み直し、`want` の数のずれ（accept は 0）になるか。
/// 評価器の失敗を、生成の失敗にする。評価器が扱えない式（範囲が大きすぎる `seq`・set の引数を持つ操作など）は
/// 内部エラーではなく「未対応」で返す（内部エラーは、評価器が型検査を通った式に矛盾したときだけ）。
fn eval_gen(e: crate::eval::EvalError, what: &str) -> GenError {
    match e {
        crate::eval::EvalError::Unsupported(s) => GenError::Unsupported(vec![Reason {
            ja: format!("{what} を検算できません: {s}"),
            en: format!("cannot verify {what}: the evaluator does not support it ({s})"),
        }]),
        crate::eval::EvalError::Internal(s) => {
            GenError::Internal(format!("{what} を確かめられません: {s}"))
        }
        crate::eval::EvalError::Limit { ja, .. } => GenError::Resource(ja),
    }
}

fn verify_case(
    model: &Model,
    src: &SourceInfo<'_>,
    log: &Value,
    id: &str,
    expect_divergence: Option<(&str, Option<&str>)>,
) -> Result<(), GenError> {
    let r = resolve(model, log).map_err(|es| {
        GenError::Internal(format!(
            "生成したケース {id} を読み直せません: {}",
            es.iter()
                .map(|e| format!("{} {}", e.path, e.ja))
                .collect::<Vec<_>>()
                .join(" / ")
        ))
    })?;
    let f = check_resolved(model, src, &r).map_err(|e| eval_gen(e, &format!("ケース {id}")))?;
    match expect_divergence {
        None => {
            if let Some(d) = f.divergences.first() {
                return Err(GenError::Internal(format!(
                    "accept のケース {id} が仕様と食い違います（翻訳器か変換の不整合）: {}",
                    d.message
                )));
            }
        }
        Some((kind, name)) => {
            let ok = f.divergences.len() == 1
                && f.divergences[0].kind == kind
                && name.is_none_or(|n| f.divergences[0].name.as_deref() == Some(n));
            if !ok {
                return Err(GenError::Internal(format!(
                    "reject のケース {id} のずれが期待と違います（期待: {kind} {}。実際: {}）",
                    name.unwrap_or(""),
                    f.divergences
                        .iter()
                        .map(|d| d.message.clone())
                        .collect::<Vec<_>>()
                        .join(" / ")
                )));
            }
        }
    }
    Ok(())
}

// ---- 構造だけの仕様 ----

fn gen_structure<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    p: &Prepared<'_>,
    bounds: &Bounds,
    opts: &GenOptions,
) -> Result<Generated, GenError> {
    let r = translate_single(model, bounds, None).map_err(trans_to_gen)?;
    let acc = enumerate::<B>(p, &r, opts.count)?;
    if acc.timed_out && acc.sols.is_empty() {
        return Err(GenError::Timeout(timeout_pair().0));
    }
    let (sols, exhausted) = (acc.sols, acc.exhausted);
    let mut timed_out = acc.timed_out;
    let mut cases = Vec::new();
    for (k, states) in sols.iter().enumerate() {
        let namer = Namer::for_states(model, states);
        let id = format!("accept-{}", k + 1);
        let mut m = case_head(
            &id,
            "instance",
            "accept",
            "構造の制約とすべての invariant（init があれば init も）を満たすインスタンス。実装はこれを受け入れなければなりません",
            "an instance that satisfies all structural constraints and invariants; the implementation must accept it",
        );
        m.extend(log_object(model, states, &namer, &[]));
        let v = Value::Object(m);
        verify_case(model, src, &v, &id, None)?;
        cases.push(v);
    }
    let accept = cases.len();
    // reject: invariant ごとに、それだけを破るインスタンス
    let mut skipped = Vec::new();
    let mut reject = 0;
    for (i, f) in model.facts.iter().enumerate() {
        if !matches!(f.kind, FactKind::Invariant(_)) {
            continue;
        }
        let label = fact_label(model, i);
        let r = translate_single(model, bounds, Some(i)).map_err(trans_to_gen)?;
        let rej = enumerate::<B>(p, &r, 1)?;
        if rej.timed_out && rej.sols.is_empty() {
            // 「ない」とは言えない: 時間切れで調べきれなかったと書いて飛ばす
            timed_out = true;
            skipped.push(SkippedJson {
                what: label.clone(),
                reason: format!("{label} だけを破るインスタンスを探している途中で、時間の上限に達しました（ないとは確かめられていません）"),
                reason_en: format!(
                    "the time limit was reached while looking for an instance that violates only {label} (its absence is not established)"
                ),
            });
            continue;
        }
        match rej.sols.into_iter().next() {
            Some(states) => {
                reject += 1;
                let namer = Namer::for_states(model, &states);
                let id = format!("reject-{reject}");
                let mut m = case_head(
                    &id,
                    "instance",
                    "reject",
                    &format!("{label} だけを破り、ほかの制約はすべて満たすインスタンス。実装の検証はこれを拒まなければなりません"),
                    &format!("an instance that violates only {label} and satisfies everything else; the implementation's validation must reject it"),
                );
                m.insert("violates".into(), label.clone().into());
                m.extend(log_object(model, &states, &namer, &[]));
                let v = Value::Object(m);
                verify_case(model, src, &v, &id, Some(("invariant", Some(&label))))?;
                cases.push(v);
            }
            None => skipped.push(SkippedJson {
                what: label.clone(),
                reason: format!(
                    "{label} を破りつつほかの制約を満たすインスタンスが、このスコープ（{}）にありません。ほかの制約から導かれる（冗長な）か、スコープが小さすぎます",
                    opts.scope
                ),
                reason_en: format!(
                    "no instance within the scope ({}) violates only {label}; it is implied by the others, or the scope is too small",
                    opts.scope
                ),
            }),
        }
    }
    Ok(Generated {
        cases,
        skipped,
        mode: "structure",
        accept,
        reject,
        steps_used: None,
        exhausted,
        timed_out,
        coverage: None,
        reject_coverage: None,
    })
}

// ---- 状態遷移の仕様 ----

/// reject の候補（トレースのある状態で、ガードが偽になる action と引数）。
struct RejectCand {
    trace: usize,
    t: usize,
    action: usize,
    args: Vec<(VarId, RelVal)>,
    /// 偽になったガードの項の番号（`a.guard(model)` の添字。昇順）。
    failed: Vec<usize>,
}

/// ガードの項 1 つ。
struct TermInfo {
    /// ソースの式（1 行にしたもの）。
    text: String,
    /// 状態（`var`）を読む項か。そうでなければ、引数と静的な値だけを見る項。
    reads_state: bool,
}

/// 式が `var` のフィールド・`var sig` を読むか（呼ばれる述語・関数の中も調べる）。
fn reads_state(model: &Model, e: &TExpr) -> bool {
    let mut seen_pred: BTreeSet<usize> = BTreeSet::new();
    let mut seen_fun: BTreeSet<usize> = BTreeSet::new();
    let mut stack: Vec<&TExpr> = vec![e];
    while let Some(x) = stack.pop() {
        let mut found = false;
        x.walk(&mut |n| match &n.kind {
            TExprKind::FieldRef { field, .. } if model.field(*field).is_var => found = true,
            TExprKind::Field(id) if model.field(*id).is_var => found = true,
            TExprKind::Sig(id) if model.sig(*id).is_var => found = true,
            TExprKind::CallPred { pred, .. } if seen_pred.insert(pred.index()) => {
                stack.push(&model.pred(*pred).body);
            }
            TExprKind::CallFun { fun, .. } if seen_fun.insert(fun.index()) => {
                stack.push(&model.fun(*fun).body);
            }
            _ => {}
        });
        if found {
            return true;
        }
    }
    false
}

/// ガードの項 1 つの reject の網羅（Round 33）。
#[derive(Clone, Debug, Serialize)]
pub struct GuardTermJson {
    pub action: String,
    /// ガードの項（ソースの式）。
    pub term: String,
    /// `state`（状態を読む項）か `arg`（引数と静的な値だけを見る項）。
    pub kind: &'static str,
    /// この項だけが偽の reject を、何件出したか。
    pub rejects: usize,
    /// `covered`（出した）・`not_selected`（作れるが、`--rejects` の上限で出さなかった）・
    /// `unfalsifiable`（この範囲では、ほかの項が真のまま、この項だけが偽になる状態がない）・
    /// `unconfirmed`（時間の上限などで確かめきれなかった）。
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_en: Option<String>,
}

/// reject の網羅（ガードの項ごと。Round 33）。
#[derive(Clone, Debug, Serialize)]
pub struct RejectCoverageJson {
    /// ガードの項のうち、ちょうど 1 つだけが偽の reject の数。
    pub single: usize,
    /// 2 つ以上の項が偽の reject の数。
    pub multi: usize,
    /// 状態を読む項の数（`kind: "state"`）。
    pub state_terms: usize,
    /// そのうち、1 項だけ偽の reject を出せた項の数。
    pub state_terms_covered: usize,
    pub terms: Vec<GuardTermJson>,
}

/// 生成したトレースの各ステップを、操作に結びつける（accept でも、reject の前置きでも使う）。
fn explain_trace(
    model: &Model,
    states: Vec<Instance>,
    len: usize,
    prefer: &[usize],
) -> Result<(Trace, Vec<ActionRec>), GenError> {
    let trace = Trace {
        states,
        loop_to: len - 1,
        deadlock: false,
        inductive: None,
        steps: Vec::new(),
    };
    let mut rs = Vec::new();
    {
        let mut ev = Evaluator::for_trace(model, &trace);
        for t in 0..len - 1 {
            match ev
                .explain_step_prefer(t, prefer)
                .map_err(|e| eval_gen(e, "生成したトレース"))?
            {
                Step::Action { action, args } => rs.push(ActionRec { action, args }),
                _ => {
                    return Err(GenError::Internal(format!(
                        "生成したトレースの遷移 {t}→{} が action で説明できません",
                        t + 1
                    )));
                }
            }
        }
    }
    Ok((trace, rs))
}

/// トレース `traces[ti]` の各状態で、ガードが偽になる（action, 引数）を候補に足す。同じ（action, 状態, 引数, 偽の項）は 1 つにまとめる。
fn collect_cands(
    model: &Model,
    traces: &[Trace],
    ti: usize,
    only: Option<usize>,
    cands: &mut Vec<RejectCand>,
    seen: &mut HashSet<String>,
) -> Result<(), GenError> {
    let trace = &traces[ti];
    let mut ev = Evaluator::for_trace(model, trace);
    for (t, inst) in trace.states.iter().enumerate() {
        for ai in 0..model.actions.len() {
            if only.is_some_and(|o| o != ai) {
                continue;
            }
            let (hits, _truncated) = ev
                .guard_failures(ai, t, 3, 2, 5000)
                .map_err(|e| eval_gen(e, "生成したトレース"))?;
            for (args, failed) in hits {
                let key = format!(
                    "{}|{:?}|{:?}|{:?}|{:?}",
                    ai,
                    inst.sig_members,
                    inst.fields,
                    args.iter()
                        .map(|(v, r)| (v.0, r.tuples.clone()))
                        .collect::<Vec<_>>(),
                    failed
                );
                if seen.insert(key) {
                    cands.push(RejectCand {
                        trace: ti,
                        t,
                        action: ai,
                        args,
                        failed,
                    });
                }
            }
        }
    }
    Ok(())
}

fn gen_machine<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    p: &Prepared<'_>,
    bounds: &Bounds,
    opts: &GenOptions,
    cover: &[usize],
) -> Result<Generated, GenError> {
    // 頼んだ長さで道があるか。なければ短い長さに落とす
    let mut found: Option<(usize, Vec<Vec<Instance>>, bool, bool)> = None;
    for len in (1..=opts.steps).rev() {
        let (r, fires) = translate_path(model, bounds, len, cover, None).map_err(trans_to_gen)?;
        // まず、操作の列が互いに違うものを求める（Round 33）。足りなければ、状態が違うものを足す
        let e = enumerate_ex::<B>(p, &r, opts.count, &fires, &[])?;
        if e.timed_out && e.sols.is_empty() {
            // この長さに道があるか決着がつかなかった。短い長さに落とさず、決着がつかなかったと言う
            return Err(GenError::Timeout(timeout_pair().0));
        }
        if e.sols.is_empty() {
            continue;
        }
        let mut sols = e.sols;
        let mut exhausted = false;
        let mut timed_out = e.timed_out;
        if sols.len() < opts.count && !e.timed_out {
            let more = enumerate_ex::<B>(p, &r, opts.count - sols.len(), &[], &sols)?;
            sols.extend(more.sols);
            exhausted = more.exhausted;
            timed_out = more.timed_out;
        }
        found = Some((len, sols, exhausted, timed_out));
        break;
    }
    let Some((len, sols, exhausted, timed_out)) = found else {
        return Ok(Generated {
            cases: Vec::new(),
            skipped: Vec::new(),
            mode: "state_machine",
            accept: 0,
            reject: 0,
            steps_used: None,
            exhausted: true,
            timed_out: false,
            coverage: Some(coverage_of(model, &[], cover)),
            reject_coverage: None,
        });
    };
    // 各ステップを action に結びつける
    let mut traces: Vec<Trace> = Vec::new();
    let mut recs: Vec<Vec<ActionRec>> = Vec::new();
    for states in sols {
        let (trace, rs) = explain_trace(model, states, len, cover)?;
        recs.push(rs);
        traces.push(trace);
    }
    let n_accept = traces.len();
    let mut cases: Vec<Value> = Vec::new();
    for (k, (trace, rs)) in traces.iter().zip(&recs).enumerate() {
        let namer = Namer::for_states(model, &trace.states);
        let id = format!("accept-{}", k + 1);
        let ja = format!(
            "仕様で到達できるトレース（init から action を {} 回）。実装はこの操作の列を受け入れなければなりません",
            len - 1
        );
        let en = format!(
            "a trace the spec can reach ({} actions from init); the implementation must accept this sequence",
            len - 1
        );
        let mut m = case_head(&id, "trace", "accept", &ja, &en);
        m.extend(log_object(model, &trace.states, &namer, rs));
        let v = Value::Object(m);
        verify_case(model, src, &v, &id, None)?;
        cases.push(v);
    }
    let accept = cases.len();
    let coverage = Some(coverage_of(model, &recs[..n_accept], cover));
    if opts.rejects_per_action == 0 {
        return Ok(Generated {
            cases,
            skipped: Vec::new(),
            mode: "state_machine",
            accept,
            reject: 0,
            steps_used: Some(len),
            exhausted,
            timed_out,
            coverage,
            reject_coverage: None,
        });
    }
    // reject: ガードの項ごとに、その項だけが偽になる（ほかの項は真の）操作と引数（Round 33）
    let terms: Vec<Vec<TermInfo>> = model
        .actions
        .iter()
        .map(|a| {
            a.guard(model)
                .into_iter()
                .map(|g| TermInfo {
                    text: one_line(src.text.get(g.span.start..g.span.end).unwrap_or("")),
                    reads_state: reads_state(model, g),
                })
                .collect()
        })
        .collect();
    let mut cands: Vec<RejectCand> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for ti in 0..n_accept {
        collect_cands(model, &traces, ti, None, &mut cands, &mut seen)?;
    }
    // accept のトレースに、1 項だけ偽の候補がなかった項は、SAT でそういう状態に着くトレースを探す
    let mut skipped: Vec<SkippedJson> = Vec::new();
    let mut unconfirmed: HashSet<(usize, usize)> = HashSet::new();
    let mut unfalsifiable: HashSet<(usize, usize)> = HashSet::new();
    #[allow(clippy::needless_range_loop)]
    for ai in 0..model.actions.len() {
        for k in 0..terms[ai].len() {
            if cands.iter().any(|c| c.action == ai && c.failed == [k]) {
                continue;
            }
            if uso800_sat::time_limit_hit() {
                unconfirmed.insert((ai, k));
                continue;
            }
            let (r, _) =
                translate_path(model, bounds, len, &[], Some((ai, k))).map_err(trans_to_gen)?;
            let e = enumerate::<B>(p, &r, 1)?;
            match e.sols.into_iter().next() {
                Some(states) => {
                    let (trace, rs) = explain_trace(model, states, len, &[])?;
                    let ti = traces.len();
                    traces.push(trace);
                    recs.push(rs);
                    collect_cands(model, &traces, ti, Some(ai), &mut cands, &mut seen)?;
                    if !cands.iter().any(|c| c.action == ai && c.failed == [k]) {
                        // SAT の引数は、評価器が数え上げる引数（`seq` は列として正しいものだけ、など）より広いことがある。
                        // 評価器で再現できないものは、出さずに「確かめきれず」とする
                        unconfirmed.insert((ai, k));
                    }
                }
                None if e.timed_out => {
                    unconfirmed.insert((ai, k));
                }
                None => {
                    unfalsifiable.insert((ai, k));
                }
            }
        }
    }
    // action ごとに、上限まで選ぶ: 項ごとに 1 つずつ順に（状態を読む項を先に）、足りれば 2 周目…。そのあとで 2 項以上が偽のもの
    let mut chosen: Vec<usize> = Vec::new();
    #[allow(clippy::needless_range_loop)]
    for ai in 0..model.actions.len() {
        let mut order: Vec<usize> = (0..terms[ai].len()).collect();
        order.sort_by_key(|&k| !terms[ai][k].reads_state);
        let groups: Vec<Vec<usize>> = order
            .iter()
            .map(|&k| {
                let mut g: Vec<usize> = (0..cands.len())
                    .filter(|&i| cands[i].action == ai && cands[i].failed == [k])
                    .collect();
                g.sort_by_key(|&i| (cands[i].t, cands[i].trace));
                g
            })
            .collect();
        let mut picked: Vec<usize> = Vec::new();
        let mut round = 0;
        loop {
            let before = picked.len();
            for g in &groups {
                if picked.len() < opts.rejects_per_action
                    && let Some(&i) = g.get(round)
                {
                    picked.push(i);
                }
            }
            if picked.len() == before || picked.len() >= opts.rejects_per_action {
                break;
            }
            round += 1;
        }
        if !opts.single_term {
            let mut multi: Vec<usize> = (0..cands.len())
                .filter(|&i| cands[i].action == ai && cands[i].failed.len() >= 2)
                .collect();
            multi.sort_by_key(|&i| (cands[i].t, cands[i].trace));
            // 偽になった項の組が違うものを先に
            let mut sigs: HashSet<Vec<usize>> = HashSet::new();
            let mut rest: Vec<usize> = Vec::new();
            for i in multi {
                if picked.len() >= opts.rejects_per_action {
                    break;
                }
                if sigs.insert(cands[i].failed.clone()) {
                    picked.push(i);
                } else {
                    rest.push(i);
                }
            }
            for i in rest {
                if picked.len() >= opts.rejects_per_action {
                    break;
                }
                picked.push(i);
            }
        }
        chosen.extend(picked);
    }
    let mut reject = 0;
    let (mut n_single, mut n_multi) = (0usize, 0usize);
    let mut term_rejects: HashMap<(usize, usize), usize> = HashMap::new();
    for ci in chosen {
        let c = &cands[ci];
        let trace = &traces[c.trace];
        let prefix: Vec<Instance> = trace.states[..=c.t].to_vec();
        let namer = Namer::for_states(model, &prefix);
        let at = &trace.states[c.t];
        let rec = ActionRec {
            action: c.action,
            args: c.args.clone(),
        };
        let name = &model.actions[c.action].name;
        let args = args_text(model, &namer, at, &c.args);
        let guards: Vec<String> = c
            .failed
            .iter()
            .map(|&k| terms[c.action][k].text.clone())
            .collect();
        let quoted = guards
            .iter()
            .map(|g| format!("`{g}`"))
            .collect::<Vec<_>>()
            .join("、");
        let single = c.failed.len() == 1;
        let guard_kind = if single {
            n_single += 1;
            *term_rejects.entry((c.action, c.failed[0])).or_default() += 1;
            if terms[c.action][c.failed[0]].reads_state {
                "state"
            } else {
                "arg"
            }
        } else {
            n_multi += 1;
            "multi"
        };
        reject += 1;
        let id = format!("reject-{reject}");
        let ja = format!(
            "状態 {} で action {name}{args} を実行しようとしても、ガード {quoted} が偽です。実装はこの操作を拒まなければなりません",
            c.t
        );
        let en = format!(
            "in state {}, action {name}{args} must be refused: its guard is false ({})",
            c.t,
            guards.join(", ")
        );
        let mut m = case_head(&id, "step", "reject", &ja, &en);
        m.extend(log_object(model, &prefix, &namer, &recs[c.trace][..c.t]));
        m.insert("attempt".into(), action_value(model, &namer, at, &rec));
        m.insert(
            "failed_guards".into(),
            Value::Array(guards.into_iter().map(Value::String).collect()),
        );
        m.insert("single_term".into(), Value::Bool(single));
        m.insert("guard_kind".into(), guard_kind.into());
        let v = Value::Object(m);
        // 確かめ: 前置きのログは読めて適合し、`attempt` を足した再生はその遷移でずれる
        let replay = replay_reject_step(&v)
            .ok_or_else(|| GenError::Internal(format!("{id} を再生できません")))?;
        let r = resolve(model, &replay)
            .map_err(|es| GenError::Internal(format!("{id}: {}", es[0].ja)))?;
        let f = check_resolved(model, src, &r).map_err(|e| eval_gen(e, &id))?;
        let ok = f.divergences.len() == 1
            && f.divergences[0].kind == "transition"
            && f.divergences[0].state == c.t;
        if !ok {
            return Err(GenError::Internal(format!(
                "reject のケース {id} が、期待どおり遷移 {}→{} でだけずれません",
                c.t,
                c.t + 1
            )));
        }
        cases.push(v);
    }
    // 項ごとの網羅の表
    let mut term_rows: Vec<GuardTermJson> = Vec::new();
    let (mut state_terms, mut state_terms_covered) = (0, 0);
    for (ai, ts) in terms.iter().enumerate() {
        let aname = &model.actions[ai].name;
        for (k, t) in ts.iter().enumerate() {
            let rejects = term_rejects.get(&(ai, k)).copied().unwrap_or(0);
            let (status, reason, reason_en) = if rejects > 0 {
                ("covered", None, None)
            } else if unfalsifiable.contains(&(ai, k)) {
                let ja = format!(
                    "このスコープ（{}）・長さ（steps = {len}）では、ほかの項が真のまま、この項だけが偽になる状態がありません。ほかの項や invariant から、この項が必ず成り立つ（冗長な）か、スコープが小さすぎます",
                    opts.scope
                );
                let en = format!(
                    "within the scope ({}) and length (steps = {len}) there is no state where only this term is false while the other terms hold; it is implied by the others or the invariants, or the bounds are too small",
                    opts.scope
                );
                skipped.push(SkippedJson {
                    what: format!("action {aname} のガード `{}`", t.text),
                    reason: ja.clone(),
                    reason_en: en.clone(),
                });
                ("unfalsifiable", Some(ja), Some(en))
            } else if unconfirmed.contains(&(ai, k)) {
                (
                    "unconfirmed",
                    Some("時間の上限に達して、この項だけが偽になる状態があるかを確かめきれませんでした".to_string()),
                    Some("the time limit was reached before it could be decided whether a state exists where only this term is false".to_string()),
                )
            } else if cands.iter().any(|c| c.action == ai && c.failed == [k]) {
                (
                    "not_selected",
                    Some("作れますが、--rejects の上限（action ごと）で出しませんでした".to_string()),
                    Some("such a case exists, but it was left out by the --rejects limit (per action)".to_string()),
                )
            } else {
                ("unconfirmed", None, None)
            };
            if t.reads_state {
                state_terms += 1;
                if rejects > 0 {
                    state_terms_covered += 1;
                }
            }
            term_rows.push(GuardTermJson {
                action: aname.clone(),
                term: t.text.clone(),
                kind: if t.reads_state { "state" } else { "arg" },
                rejects,
                status,
                reason,
                reason_en,
            });
        }
    }
    Ok(Generated {
        cases,
        skipped,
        mode: "state_machine",
        accept,
        reject,
        steps_used: Some(len),
        exhausted,
        timed_out,
        coverage,
        reject_coverage: Some(RejectCoverageJson {
            single: n_single,
            multi: n_multi,
            state_terms,
            state_terms_covered,
            terms: term_rows,
        }),
    })
}
