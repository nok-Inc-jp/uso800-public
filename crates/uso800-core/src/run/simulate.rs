//! ランダムなシミュレーション（Round 19。Quint の `quint run` に当たる。`uso800 simulate`）。
//!
//! 流れ（実行 1 本）:
//!
//! 1. 初期状態を SAT で 1 つ選ぶ（構造の制約・`init`・`invariant` を満たす。好みの乱数で、種に応じてばらける）
//! 2. 状態 `s` で、ガードを満たす `action` と引数を数え上げ（[`crate::enabled`]）、操作を一様に選ぶ
//!    （まず、候補のある action を一様に、次にその引数を一様に）
//! 3. その操作の本体・フレームを満たす次の状態を SAT で選ぶ（[`Stepper`]。選べない操作は候補から外して選び直す）
//! 4. 新しい状態で `invariant` と `assert always P` の `P` を評価器で見る。破れたらそこまでのトレースを反例として返す
//! 5. 候補がなくなる（デッドロック）か、長さの上限で、実行を終える。stuttering は選ばない（状態が増えないため）
//!
//! `invariant` の扱い（`SimInvariants`）: `Claim`（既定）は、次の状態を選ぶときに `invariant` を課さず、新しい状態で見る
//! （action が `invariant` を保っていない仕様の嘘を見つける）。`Assume` は、次の状態にも課す（`invariant` を満たさない操作は進めない。
//! 仕様の意味どおりの実行だけを辿る）。
//!
//! 乱択・有界: 見つからなくても、成り立つとは言えない（結果は `complete: false`）。乱数は自前の SplitMix64。
//! 出す前に、作ったトレースをすべてログとして読み直し、評価器で仕様に照らして確かめる（`trace` と同じ検査）。

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value};
use uso800_sat::SatBackend;
use uso800_syntax::ast::File;
use uso800_syntax::{Diagnostic, DiagnosticJson, LineIndex, Span, parse_expression};

use super::stepper::{InitGen, Rng, StepError, Stepper, resolve_bounds, run_seed};
use super::testgen::replay_reject_step;
use super::*;
use crate::conformance::{
    ActionRec, Namer, OrderedValue, check_resolved, fact_label, log_object, resolve,
};
use crate::enabled::{EnabledCall, enabled_calls};
use crate::eval::EvalError;
use crate::result::{CommandJson, OrderedMap, SCHEMA_VERSION, SourceInfo, SourceJson};
use crate::typeck::check_query;

/// 乱数の生成器の名前（版をまたいで同じ列を出す）。
pub const GENERATOR: &str = "splitmix64";

/// `invariant` の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimInvariants {
    /// 次の状態を選ぶときは課さず、新しい状態で見る（破れたら反例）。
    Claim,
    /// 次の状態にも課す（破る操作は進めない）。
    Assume,
}

/// 観測（Quint の `observation` に当たる）: 状態の式。
pub struct Observation {
    pub text: String,
    model: Model,
    expr: TExpr,
}

/// 観測の式を、仕様の名前で型検査する（真偽値の式でなければ診断を返す）。
pub fn compile_observation(
    file: &File,
    source: &str,
    text: &str,
) -> Result<Observation, Vec<DiagnosticJson>> {
    let parsed = parse_expression(text);
    let index = LineIndex::new(text);
    let to_json = |ds: &[Diagnostic]| -> Vec<DiagnosticJson> {
        ds.iter().map(|d| d.to_json(&index, "<expr>")).collect()
    };
    let Some(ast) = parsed.expr else {
        return Err(to_json(&parsed.diagnostics));
    };
    let checked = check_query(file, source, &ast, text, &[], &[]);
    let Some(expr) = checked.expr else {
        return Err(to_json(&checked.diagnostics));
    };
    if !matches!(expr.sort, Sort::Bool) {
        let d = Diagnostic::error(
            "E0301",
            Span::new(0, text.len()),
            "観測の式は真偽値の式でなければなりません",
            "an observation must be a boolean expression",
        );
        return Err(to_json(&[d]));
    }
    Ok(Observation {
        text: text.trim().to_string(),
        model: checked.model,
        expr,
    })
}

/// シミュレーションの指定。
pub struct SimOptions {
    /// 実行の数。
    pub runs: usize,
    /// 実行 1 本の操作の回数の上限（状態は最大 `steps + 1` 個）。
    pub steps: usize,
    pub seed: u64,
    /// 最上位の sig ごとの原子の数の上限。
    pub scope: usize,
    pub bits: Option<i64>,
    pub invariants: SimInvariants,
    /// 調べる `assert` の名前。`None` は、`always P` の形のものすべて。
    pub asserts: Option<Vec<String>>,
    pub observations: Vec<Observation>,
    /// ケース（accept のトレースと、拒むべき操作）を結果に入れるか。
    pub collect_cases: bool,
    /// 実行ごとに作る reject（拒むべき操作）のケースの数（`collect_cases` のとき）。
    pub rejects_per_run: usize,
    /// `--cover`: トレースがどれも含みたい操作の名前（Round 31）。起こせるときは、まだ含んでいない指定の操作を先に選ぶ。
    /// ケースには、指定の操作をすべて含むトレースだけを入れる。
    pub cover: Vec<String>,
    /// `--weight ACTION=N`: 操作を選ぶ重み（既定は 1。0 はその操作を選ばない。Round 31）。
    pub weights: Vec<(String, usize)>,
}

impl Default for SimOptions {
    fn default() -> SimOptions {
        SimOptions {
            runs: 20,
            steps: 30,
            seed: 1,
            scope: 3,
            bits: None,
            invariants: SimInvariants::Claim,
            asserts: None,
            observations: Vec::new(),
            collect_cases: false,
            rejects_per_run: 0,
            cover: Vec::new(),
            weights: Vec::new(),
        }
    }
}

/// 上限。
pub const MAX_RUNS: usize = 100_000;
pub const MAX_SIM_STEPS: usize = 100_000;
/// 操作ごとに数え上げる引数の組の上限（超えたら、数え上げた分から選ぶ）。
const ENUM_LIMIT: usize = 5000;

// ---- JSON ----

#[derive(Clone, Debug, Serialize)]
pub struct SimBoundsJson {
    pub scopes: OrderedMap<usize>,
    pub exact: Vec<String>,
    pub bits: i64,
    /// 頼んだ実行の数。
    pub runs: usize,
    /// 頼んだ操作の回数の上限（実行 1 本あたり）。
    pub steps: usize,
    pub seed: u64,
    pub generator: &'static str,
    /// `claim` か `assume`。
    pub invariants: &'static str,
    /// 乱択なので常に `false`。
    pub complete: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ViolationJson {
    /// `invariant` か `assert`。
    pub kind: &'static str,
    pub name: String,
    /// 何番目の実行か（0 始まり）。
    pub run: usize,
    /// この実行の種。`--seed この値 --runs 1` で、この実行だけを再現できる。
    pub run_seed: u64,
    /// 破れた状態の番号（トレースの最後）。
    pub state: usize,
    pub message: String,
    pub message_en: String,
    /// 操作の列（`uso800 trace` と同じ形のログの `actions`）。
    pub actions: Vec<Value>,
    /// 反例のトレース。そのまま `uso800 trace` に渡せるログ（`invariant` の違反は、最後の状態の `invariant` だけがずれとして出る）。
    pub log: OrderedValue,
}

#[derive(Clone, Debug, Serialize)]
pub struct ObservationJson {
    pub expr: String,
    /// 式が成り立つ状態に着いた実行の数。
    pub runs_reached: usize,
    /// 式が成り立った状態の延べ数（重複を除かない）。
    pub states_reached: usize,
    /// 最初に成り立った状態の番号の最小（着かなければ `null`）。
    pub first_state: Option<usize>,
    /// 1 本の実行でも着かなかった。仕様が空かもしれない、または範囲・長さが足りない。
    pub never: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ActionCountJson {
    pub name: String,
    /// 実行した回数。
    pub taken: usize,
    /// この操作を 1 回でも含むトレースの数（網羅の表。Round 31）。
    pub runs: usize,
    /// 選ぶ重み（`--weight`。指定がなければ 1）。
    pub weight: usize,
    /// `--cover` で指定した操作か。
    pub required: bool,
}

/// `--cover` の結果（Round 31）。
#[derive(Clone, Debug, Serialize)]
pub struct SimCoverJson {
    /// 指定した操作の名前。
    pub cover: Vec<String>,
    /// 指定の操作をすべて含んだトレースの数。
    pub runs_covering: usize,
    /// ケースに入れたのは、このトレースだけ（`--cases` のとき）。1 本もなければ警告 `E0381`。
    pub unmet: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkippedPropJson {
    pub what: String,
    pub reason: String,
    pub reason_en: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckedPropsJson {
    pub invariants: Vec<String>,
    pub asserts: Vec<String>,
    pub skipped: Vec<SkippedPropJson>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SimStatsJson {
    /// 作った実行の数（反例で止まったら、そこまで）。
    pub runs_done: usize,
    /// 実行した操作の延べ回数。
    pub steps_total: usize,
    pub steps_min: usize,
    pub steps_max: usize,
    /// 見た状態の延べ数（初期状態を含む）。
    pub states_total: usize,
    /// 重複を除いた状態の数（原子の名前の付け替えは同じとは見ない）。
    pub distinct_states: usize,
    /// 実行の終わり方ごとの数（`max_steps`・`deadlock`・`violation`）。
    pub ended: OrderedMap<usize>,
    pub actions: Vec<ActionCountJson>,
    /// 選んだ操作が、次の状態を作れず（本体が矛盾、`Assume` なら `invariant` を破る）、選び直した回数。
    pub blocked: usize,
    /// 候補の数え上げを打ち切った回数。
    pub enumeration_truncated: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct SimResultJson {
    pub stats: SimStatsJson,
    pub checked: CheckedPropsJson,
    pub violation: Option<ViolationJson>,
    pub observations: Vec<ObservationJson>,
    /// `--cover` を指定したときだけ。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<SimCoverJson>,
    /// 乱択の限界の注意（常に出す）。
    pub note: String,
    pub note_en: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SimulateJson {
    pub schema_version: &'static str,
    pub tool: crate::result::ToolJson,
    pub source: SourceJson,
    pub command: CommandJson,
    /// `violation`・`no_violation_found`・`unsat`（範囲内に初期状態がない）・`unsupported`・`resource_limit`・`timeout`（時間の上限。Round 25）・`internal_error`。
    pub status: &'static str,
    pub bounds: SimBoundsJson,
    pub diagnostics: Vec<DiagnosticJson>,
    pub result: Option<SimResultJson>,
    /// `collect_cases` のときだけ。`testgen` のケースと同じ形（accept のトレースと reject の操作）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<OrderedValue>,
}

// ---- 性質の検査 ----

struct Prop<'m> {
    kind: &'static str,
    name: String,
    index: usize,
    body: &'m TExpr,
    /// `always P` の `P`（`assert` の中身。`invariant` はそのまま）か、状態 0 だけで見るか。
    initial_only: bool,
    state_only: bool,
}

fn collect_props<'m>(
    model: &'m Model,
    opts: &SimOptions,
) -> Result<(Vec<Prop<'m>>, Vec<SkippedPropJson>), Vec<String>> {
    let mut props = Vec::new();
    let mut skipped = Vec::new();
    for (i, f) in model.facts.iter().enumerate() {
        if matches!(f.kind, FactKind::Invariant(_)) {
            props.push(Prop {
                kind: "invariant",
                name: fact_label(model, i),
                index: i,
                body: &f.body,
                initial_only: false,
                state_only: model.is_current_state_only(&f.body),
            });
        }
    }
    let mut unknown: Vec<String> = Vec::new();
    if let Some(names) = &opts.asserts {
        for n in names {
            if !model.asserts.iter().any(|a| &a.name == n) {
                unknown.push(n.clone());
            }
        }
        if !unknown.is_empty() {
            return Err(unknown);
        }
    }
    for (i, a) in model.asserts.iter().enumerate() {
        if let Some(names) = &opts.asserts
            && !names.contains(&a.name)
        {
            continue;
        }
        match &a.body.kind {
            TExprKind::Always(inner) if model.looks_into_future(inner) => skipped.push(SkippedPropJson {
                what: format!("assert {}", a.name),
                reason: "`always P` の P が未来の演算子（`always`・`eventually`・`after`・`until`・`releases`・`'`・操作の発生）を含むので、ランダムなシミュレーションでは調べません（途中までのトレースでは P の値が決まらないため。活性など）".into(),
                reason_en: "the P of `always P` uses a future operator (`always`, `eventually`, `after`, `until`, `releases`, `'`, action occurrence); random simulation cannot decide P on a finite prefix (e.g. liveness)".into(),
            }),
            TExprKind::Always(inner) => {
                let so = model.is_current_state_only(inner);
                props.push(Prop {
                    kind: "assert",
                    name: a.name.clone(),
                    index: i,
                    body: inner,
                    initial_only: false,
                    state_only: so,
                });
            }
            _ if model.is_current_state_only(&a.body) => props.push(Prop {
                kind: "assert",
                name: a.name.clone(),
                index: i,
                body: &a.body,
                initial_only: true,
                state_only: true,
            }),
            _ => skipped.push(SkippedPropJson {
                what: format!("assert {}", a.name),
                reason: "`always P`（P は時相を含まない式）の形ではないので、ランダムなシミュレーションでは調べません（活性など）".into(),
                reason_en: "not of the form `always P` with a non-temporal P; random simulation cannot check it (e.g. liveness)".into(),
            }),
        }
    }
    Ok((props, skipped))
}

/// 状態 `t`（`states[t]`）で、性質のどれかが破れていれば、その性質。
fn first_violation<'p, 'm>(
    model: &Model,
    props: &'p [Prop<'m>],
    states: &[Instance],
    t: usize,
) -> Result<Option<&'p Prop<'m>>, EvalError> {
    for p in props {
        if p.initial_only && t > 0 {
            continue;
        }
        let ok = if p.state_only {
            Evaluator::new(model, &states[t]).eval_bool(p.body)?
        } else {
            let trace = Trace {
                states: states[..=t].to_vec(),
                loop_to: t,
                deadlock: false,
                inductive: None,
                steps: Vec::new(),
            };
            Evaluator::for_trace(model, &trace).eval_bool_at(p.body, t)?
        };
        if !ok {
            return Ok(Some(p));
        }
    }
    Ok(None)
}

fn state_key(inst: &Instance) -> Vec<u8> {
    let mut k: Vec<u8> = Vec::new();
    for row in &inst.sig_members {
        for &b in row {
            k.push(u8::from(b));
        }
        k.push(2);
    }
    for f in &inst.fields {
        for tp in f {
            for &a in tp {
                k.extend((a as u32).to_le_bytes());
            }
            k.push(3);
        }
        k.push(4);
    }
    k
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

enum Fail {
    Unsupported(String),
    Resource(String),
    Internal(String),
    Timeout(String),
}

fn step_fail(e: StepError) -> Fail {
    match e {
        StepError::Unsupported(rs) => Fail::Unsupported(
            rs.iter()
                .map(|r| r.ja.clone())
                .collect::<Vec<_>>()
                .join(" / "),
        ),
        StepError::Resource(s) => Fail::Resource(s),
        StepError::Timeout(s) => Fail::Timeout(s),
        StepError::Internal(s) => Fail::Internal(s),
    }
}

fn eval_fail(e: EvalError) -> Fail {
    match e {
        EvalError::Unsupported(s) => Fail::Unsupported(s),
        EvalError::Internal(s) => Fail::Internal(s),
        EvalError::Limit { ja, .. } => Fail::Resource(ja),
    }
}

struct Run {
    states: Vec<Instance>,
    recs: Vec<ActionRec>,
}

// ---- 本体 ----

/// シミュレーションを実行して、結果 JSON を作る。
pub fn simulate_json<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    opts: &SimOptions,
) -> SimulateJson {
    let index = LineIndex::new(src.text);
    let diagnostics: Vec<DiagnosticJson> = warnings
        .iter()
        .map(|d| d.to_json(&index, src.file))
        .collect();
    let mut bounds_json = SimBoundsJson {
        scopes: OrderedMap(Vec::new()),
        exact: Vec::new(),
        bits: opts.bits.unwrap_or(crate::bounds::DEFAULT_BITS as i64),
        runs: opts.runs,
        steps: opts.steps,
        seed: opts.seed,
        generator: GENERATOR,
        invariants: match opts.invariants {
            SimInvariants::Claim => "claim",
            SimInvariants::Assume => "assume",
        },
        complete: false,
    };
    let make = |status: &'static str,
                bounds: SimBoundsJson,
                diagnostics: Vec<DiagnosticJson>,
                result: Option<SimResultJson>,
                cases: Vec<OrderedValue>| SimulateJson {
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
            kind: "simulate",
            name: None,
        },
        status,
        bounds,
        diagnostics,
        result,
        cases,
    };
    let fail_diag = |code: &str, msg: String| -> DiagnosticJson {
        DiagnosticJson {
            code: code.to_string(),
            severity: uso800_syntax::Severity::Error,
            message_en: if code == "E0902" {
                crate::partial::timeout_message().1
            } else {
                msg.clone()
            },
            message: msg,
            span: uso800_syntax::diag::SpanJson {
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
    };
    let bounds = match resolve_bounds(model, opts.scope, opts.bits) {
        Ok(b) => b,
        Err(e) => {
            let (status, code, msg) = match e {
                StepError::Unsupported(rs) => (
                    "unsupported",
                    "E0390",
                    rs.iter()
                        .map(|r| r.ja.clone())
                        .collect::<Vec<_>>()
                        .join(" / "),
                ),
                StepError::Resource(s) => ("resource_limit", "E0901", s),
                StepError::Timeout(s) => ("timeout", "E0902", s),
                StepError::Internal(s) => ("internal_error", "E0900", s),
            };
            let mut d = diagnostics;
            d.push(fail_diag(code, msg));
            return make(status, bounds_json, d, None, Vec::new());
        }
    };
    bounds_json.scopes = OrderedMap(
        bounds
            .shown
            .iter()
            .map(|s| (s.name.clone(), s.count))
            .collect(),
    );
    bounds_json.exact = bounds
        .shown
        .iter()
        .filter(|s| s.exact)
        .map(|s| s.name.clone())
        .collect();
    bounds_json.bits = bounds.bits as i64;
    match run_all::<B>(model, src, &bounds, opts) {
        Ok((result, cases)) => {
            let status = if result.violation.is_some() {
                "violation"
            } else if result.stats.runs_done == 0 {
                "unsat"
            } else {
                "no_violation_found"
            };
            let mut diagnostics = diagnostics;
            if let Some(c) = &result.coverage
                && c.unmet
            {
                let (ja, en) = (
                    format!(
                        "--cover で指定した操作（{}）をすべて含むトレースが 1 本もありませんでした。steps か runs を増やしてください",
                        c.cover.join("、")
                    ),
                    format!(
                        "no run contained all the --cover actions ({}); increase --steps or --runs",
                        c.cover.join(", ")
                    ),
                );
                let mut d = fail_diag(uso800_syntax::codes::COVER_UNMET, ja);
                d.message_en = en;
                d.severity = uso800_syntax::Severity::Warning;
                diagnostics.push(d);
            }
            make(status, bounds_json, diagnostics, Some(result), cases)
        }
        Err(f) => {
            let (status, code, msg) = match f {
                Fail::Unsupported(s) => ("unsupported", "E0390", s),
                Fail::Resource(s) => ("resource_limit", "E0901", s),
                Fail::Timeout(s) => ("timeout", "E0902", s),
                Fail::Internal(s) => ("internal_error", "E0900", s),
            };
            let mut d = diagnostics;
            d.push(fail_diag(code, msg));
            make(status, bounds_json, d, None, Vec::new())
        }
    }
}

/// 次の操作を選ぶ。候補のある操作（`weights` が 0 のものを除く）から、まだ含んでいない指定の操作（`want`）があればそれらから、
/// 重み（`weights`。`None` は一様）に比例して 1 つ選び、その引数を一様に選ぶ。`want` も `weights` もなければ、これまでと同じ乱数の使い方。
fn pick_call(
    per_action: &mut [Vec<EnabledCall>],
    rng: &mut Rng,
    weights: Option<&[usize]>,
    want: &[usize],
) -> Option<EnabledCall> {
    let mut live: Vec<usize> = (0..per_action.len())
        .filter(|&i| !per_action[i].is_empty())
        .collect();
    if let Some(w) = weights {
        live.retain(|&i| w[i] > 0);
    }
    if live.is_empty() {
        return None;
    }
    let steer: Vec<usize> = live.iter().copied().filter(|i| want.contains(i)).collect();
    let pool = if steer.is_empty() { &live } else { &steer };
    let a = match weights {
        None => pool[rng.below(pool.len())],
        Some(w) => {
            let total: usize = pool.iter().map(|&i| w[i]).sum();
            let mut r = rng.below(total);
            let mut pick = pool[pool.len() - 1];
            for &i in pool {
                if r < w[i] {
                    pick = i;
                    break;
                }
                r -= w[i];
            }
            pick
        }
    };
    let k = rng.below(per_action[a].len());
    Some(per_action[a].swap_remove(k))
}

#[allow(clippy::too_many_lines)]
fn run_all<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    bounds: &Bounds,
    opts: &SimOptions,
) -> Result<(SimResultJson, Vec<OrderedValue>), Fail> {
    if model.actions.is_empty() {
        return Err(Fail::Unsupported(
            "action のない仕様はシミュレーションできません（`run` か `testgen` を使ってください）"
                .into(),
        ));
    }
    if opts.runs == 0 || opts.steps == 0 || opts.scope == 0 {
        // 使う側の指定の誤り（内部エラーではない）
        return Err(Fail::Unsupported(
            "runs・steps・scope は 1 以上でなければなりません".into(),
        ));
    }
    if opts.runs > MAX_RUNS || opts.steps > MAX_SIM_STEPS {
        return Err(Fail::Resource(format!(
            "runs は {MAX_RUNS}、steps は {MAX_SIM_STEPS} までです"
        )));
    }
    let (props, skipped) = collect_props(model, opts)
        .map_err(|u| Fail::Unsupported(format!("知らない assert: {}", u.join(", "))))?;
    let assume = opts.invariants == SimInvariants::Assume;
    if assume
        && model.facts.iter().any(|f| {
            matches!(f.kind, FactKind::Invariant(_)) && !model.is_current_state_only(&f.body)
        })
    {
        return Err(Fail::Unsupported(
            "`--invariants assume` は、時相の演算子を含む invariant があるときは使えません（claim にしてください）".into(),
        ));
    }
    let cover = super::testgen::resolve_actions(model, &opts.cover)
        .map_err(|e| Fail::Unsupported(format!("--cover: {e}")))?;
    let weights: Option<Vec<usize>> = if opts.weights.is_empty() {
        None
    } else {
        let mut w = vec![1usize; model.actions.len()];
        for (n, x) in &opts.weights {
            let i = super::testgen::resolve_actions(model, std::slice::from_ref(n))
                .map_err(|e| Fail::Unsupported(format!("--weight: {e}")))?[0];
            w[i] = *x;
        }
        Some(w)
    };
    let mut init = InitGen::<B>::new(model, bounds).map_err(step_fail)?;
    let mut stepper = Stepper::<B>::new(model, bounds, assume).map_err(step_fail)?;

    let mut distinct: HashSet<Vec<u8>> = HashSet::new();
    let mut states_total = 0usize;
    let mut steps_total = 0usize;
    let (mut steps_min, mut steps_max) = (usize::MAX, 0usize);
    let (mut ended_max, mut ended_dead, mut ended_viol) = (0usize, 0usize, 0usize);
    let mut taken = vec![0usize; model.actions.len()];
    let mut runs_with = vec![0usize; model.actions.len()];
    let mut runs_covering = 0usize;
    let mut blocked = 0usize;
    let mut enum_trunc = 0usize;
    let mut obs: Vec<(usize, usize, Option<usize>)> = vec![(0, 0, None); opts.observations.len()];
    let mut violation: Option<ViolationJson> = None;
    let mut cases: Vec<OrderedValue> = Vec::new();
    let mut runs_done = 0usize;
    let mut reject_no = 0usize;

    for k in 0..opts.runs {
        let rs = run_seed(opts.seed, k);
        let mut rng = Rng::new(rs);
        let Some(first) = init.pick(&mut rng).map_err(step_fail)? else {
            if k == 0 {
                break;
            }
            return Err(Fail::Internal("初期状態が選べなくなりました".into()));
        };
        let mut run = Run {
            states: vec![first],
            recs: Vec::new(),
        };
        let mut reached = vec![false; opts.observations.len()];
        let mut viol: Option<&Prop<'_>> = None;
        let mut end = "max_steps";
        let mut t = 0usize;
        let mut seen_here = vec![false; model.actions.len()];
        loop {
            // 新しい状態の記録と検査
            let st = &run.states[t];
            states_total += 1;
            distinct.insert(state_key(st));
            for (oi, o) in opts.observations.iter().enumerate() {
                let hit = Evaluator::new(&o.model, st)
                    .eval_bool(&o.expr)
                    .map_err(eval_fail)?;
                if hit {
                    obs[oi].1 += 1;
                    obs[oi].2 = Some(obs[oi].2.map_or(t, |x| x.min(t)));
                    if !reached[oi] {
                        reached[oi] = true;
                        obs[oi].0 += 1;
                    }
                }
            }
            if let Some(p) = first_violation(model, &props, &run.states, t).map_err(eval_fail)? {
                viol = Some(p);
                end = "violation";
                break;
            }
            if t >= opts.steps {
                break;
            }
            // 次の操作
            let acts = enabled_calls(model, st, ENUM_LIMIT).map_err(|e| match e {
                crate::enabled::EnabledError::Unsupported(s) => Fail::Unsupported(s),
                crate::enabled::EnabledError::Resource(s) => Fail::Resource(s),
                crate::enabled::EnabledError::Timeout(s) => Fail::Timeout(s),
                crate::enabled::EnabledError::Internal(s) => Fail::Internal(s),
            })?;
            if acts.iter().any(|a| a.truncated) {
                enum_trunc += 1;
            }
            let mut per: Vec<Vec<EnabledCall>> = acts.into_iter().map(|a| a.calls).collect();
            let mut next: Option<(EnabledCall, Instance)> = None;
            let want: Vec<usize> = cover.iter().copied().filter(|&ai| !seen_here[ai]).collect();
            while let Some(call) = pick_call(&mut per, &mut rng, weights.as_deref(), &want) {
                match stepper
                    .step(&run.states[t], call.action, &call.args, &mut rng)
                    .map_err(step_fail)?
                {
                    Some(n) => {
                        next = Some((call, n));
                        break;
                    }
                    None => blocked += 1,
                }
            }
            let Some((call, n)) = next else {
                end = "deadlock";
                break;
            };
            taken[call.action] += 1;
            seen_here[call.action] = true;
            run.recs.push(ActionRec {
                action: call.action,
                args: call.args,
            });
            run.states.push(n);
            t += 1;
        }
        runs_done += 1;
        for (ai, &h) in seen_here.iter().enumerate() {
            if h {
                runs_with[ai] += 1;
            }
        }
        let covers_all = cover.iter().all(|&ai| seen_here[ai]);
        if covers_all && viol.is_none() {
            runs_covering += 1;
        }
        let len = run.recs.len();
        steps_total += len;
        steps_min = steps_min.min(len);
        steps_max = steps_max.max(len);
        match end {
            "violation" => ended_viol += 1,
            "deadlock" => ended_dead += 1,
            _ => ended_max += 1,
        }
        // 出す前の自己検査: ログとして読み直し、評価器で仕様に照らす
        let namer = Namer::for_states(model, &run.states);
        let log = Value::Object(log_object(model, &run.states, &namer, &run.recs));
        let r = resolve(model, &log).map_err(|es| {
            Fail::Internal(format!(
                "作ったトレースを読み直せません: {}",
                es.iter()
                    .map(|e| format!("{} {}", e.path, e.ja))
                    .collect::<Vec<_>>()
                    .join(" / ")
            ))
        })?;
        let f = check_resolved(model, src, &r).map_err(eval_fail)?;
        let expect_inv = viol.filter(|p| p.kind == "invariant");
        let ok = match expect_inv {
            None => f.divergences.is_empty(),
            Some(p) => {
                f.divergences.len() == 1
                    && f.divergences[0].kind == "invariant"
                    && f.divergences[0].state == t
                    && f.divergences[0].name.as_deref() == Some(p.name.as_str())
            }
        };
        if !ok {
            return Err(Fail::Internal(format!(
                "トレース {k} のトレースが仕様と食い違います（翻訳器・評価器の不整合）: {}",
                f.divergences
                    .first()
                    .map_or(String::new(), |d| d.message.clone())
            )));
        }
        if opts.collect_cases {
            let id = format!("accept-{}", k + 1);
            let mut m = Map::new();
            m.insert("id".into(), id.into());
            m.insert("kind".into(), "trace".into());
            m.insert("expect".into(), "accept".into());
            m.insert(
                "reason".into(),
                format!(
                    "ランダムなシミュレーション（seed {rs}）で作ったトレース（action を {len} 回）。実装はこの操作の列を受け入れなければなりません"
                )
                .into(),
            );
            m.insert(
                "reason_en".into(),
                format!("a trace made by random simulation (seed {rs}, {len} actions); the implementation must accept this sequence").into(),
            );
            if let Value::Object(lo) = &log {
                m.extend(lo.clone());
            }
            if viol.is_none() && covers_all {
                cases.push(OrderedValue(Value::Object(m)));
            }
            if viol.is_none() && covers_all {
                gen_rejects(
                    model,
                    src,
                    &run,
                    opts.rejects_per_run,
                    &mut rng,
                    &mut reject_no,
                    &mut cases,
                )?;
            }
        }
        if let Some(p) = viol {
            let actions: Vec<Value> = run
                .recs
                .iter()
                .enumerate()
                .map(|(i, a)| crate::conformance::action_value(model, &namer, &run.states[i], a))
                .collect();
            let (ja, en) = if p.kind == "invariant" {
                (
                    format!(
                        "トレース {k}（種 {rs}）の状態 {t} で {} が成り立ちません。直前の状態では成り立っていたので、最後の操作が壊しました",
                        p.name
                    ),
                    format!(
                        "in run {k} (seed {rs}) {} does not hold in state {t}; it held before, so the last action broke it",
                        p.name
                    ),
                )
            } else {
                (
                    format!(
                        "トレース {k}（種 {rs}）の状態 {t} で、表明 {} の `always` の中身が偽になりました",
                        p.name
                    ),
                    format!(
                        "in run {k} (seed {rs}) the body of `always` in assert {} is false in state {t}",
                        p.name
                    ),
                )
            };
            let _ = p.index;
            violation = Some(ViolationJson {
                kind: p.kind,
                name: p.name.clone(),
                run: k,
                run_seed: rs,
                state: t,
                message: ja,
                message_en: en,
                actions,
                log: OrderedValue(log),
            });
            break;
        }
    }
    let stats = SimStatsJson {
        runs_done,
        steps_total,
        steps_min: if steps_min == usize::MAX {
            0
        } else {
            steps_min
        },
        steps_max,
        states_total,
        distinct_states: distinct.len(),
        ended: OrderedMap(vec![
            ("max_steps".to_string(), ended_max),
            ("deadlock".to_string(), ended_dead),
            ("violation".to_string(), ended_viol),
        ]),
        actions: model
            .actions
            .iter()
            .zip(&taken)
            .enumerate()
            .map(|(ai, (a, &n))| ActionCountJson {
                name: a.name.clone(),
                taken: n,
                runs: runs_with[ai],
                weight: weights.as_ref().map_or(1, |w| w[ai]),
                required: cover.contains(&ai),
            })
            .collect(),
        blocked,
        enumeration_truncated: enum_trunc,
    };
    let result = SimResultJson {
        stats,
        checked: CheckedPropsJson {
            invariants: props
                .iter()
                .filter(|p| p.kind == "invariant")
                .map(|p| p.name.clone())
                .collect(),
            asserts: props
                .iter()
                .filter(|p| p.kind == "assert")
                .map(|p| p.name.clone())
                .collect(),
            skipped,
        },
        violation,
        coverage: (!cover.is_empty()).then(|| SimCoverJson {
            cover: cover
                .iter()
                .map(|&ai| model.actions[ai].name.clone())
                .collect(),
            runs_covering,
            unmet: runs_covering == 0,
        }),
        observations: opts
            .observations
            .iter()
            .zip(&obs)
            .map(|(o, &(runs, states, first))| ObservationJson {
                expr: o.text.clone(),
                runs_reached: runs,
                states_reached: states,
                first_state: first,
                never: runs == 0,
            })
            .collect(),
        note: "乱択の結果です。反例が見つからなくても、性質が成り立つとは言えません（調べたのは、ここに書いたトレースの本数・長さ・スコープだけです）".into(),
        note_en: "This is a random sample. Finding no violation does not mean the property holds; only the runs, lengths and scope reported here were explored".into(),
    };
    Ok((result, cases))
}

/// 実行の途中の状態で、ガードが偽になる操作（実装が拒むべき操作）のケースを作る。
fn gen_rejects(
    model: &Model,
    src: &SourceInfo<'_>,
    run: &Run,
    want: usize,
    rng: &mut Rng,
    no: &mut usize,
    cases: &mut Vec<OrderedValue>,
) -> Result<(), Fail> {
    for _ in 0..want {
        let t = rng.below(run.states.len());
        let st = &run.states[t];
        let mut ev = Evaluator::new(model, st);
        let mut cands = Vec::new();
        for ai in 0..model.actions.len() {
            for (args, failed) in ev.failing_guards(ai, 0, 8).map_err(eval_fail)? {
                cands.push((ai, args, failed));
            }
        }
        if cands.is_empty() {
            continue;
        }
        let (ai, args, failed) = cands.swap_remove(rng.below(cands.len()));
        let prefix: Vec<Instance> = run.states[..=t].to_vec();
        let namer = Namer::for_states(model, &prefix);
        let rec = ActionRec { action: ai, args };
        let guards: Vec<String> = failed
            .iter()
            .map(|g| one_line(src.text.get(g.span.start..g.span.end).unwrap_or("")))
            .collect();
        *no += 1;
        let id = format!("reject-{no}");
        let name = &model.actions[ai].name;
        let mut m = Map::new();
        m.insert("id".into(), id.clone().into());
        m.insert("kind".into(), "step".into());
        m.insert("expect".into(), "reject".into());
        m.insert(
            "reason".into(),
            format!("状態 {t} で action {name} を実行しようとしても、ガードが偽です。実装はこの操作を拒まなければなりません").into(),
        );
        m.insert(
            "reason_en".into(),
            format!("in state {t}, action {name} must be refused: its guard is false").into(),
        );
        m.extend(log_object(model, &prefix, &namer, &run.recs[..t]));
        m.insert(
            "attempt".into(),
            crate::conformance::action_value(model, &namer, st, &rec),
        );
        m.insert(
            "failed_guards".into(),
            Value::Array(guards.into_iter().map(Value::String).collect()),
        );
        let v = Value::Object(m);
        let replay = replay_reject_step(&v)
            .ok_or_else(|| Fail::Internal(format!("{id} を再生できません")))?;
        let r =
            resolve(model, &replay).map_err(|es| Fail::Internal(format!("{id}: {}", es[0].ja)))?;
        let f = check_resolved(model, src, &r).map_err(eval_fail)?;
        let ok = f.divergences.len() == 1
            && f.divergences[0].kind == "transition"
            && f.divergences[0].state == t;
        if !ok {
            return Err(Fail::Internal(format!(
                "reject のケース {id} が、期待どおり遷移 {t}→{} でだけずれません",
                t + 1
            )));
        }
        cases.push(OrderedValue(v));
    }
    Ok(())
}
