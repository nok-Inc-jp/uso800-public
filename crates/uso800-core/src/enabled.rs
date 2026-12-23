//! いま有効な操作の一覧（Round 19。Electrum の「いま実行できる操作」に当たる）。
//!
//! 具体的な状態 1 つ（反例・例の状態、実装のログの途中の状態）を受け取り、`action` ごとに「ガードを満たす引数の組」を
//! すべて数え上げる。`check deadlock` の「実行できる」と同じ定義（Round 7・17）で、評価器だけで求める（SAT は使わない）。
//!
//! **ガードは過大近似**: ガード（本体の最上位の連言のうち `'`・時相演算子を含まないもの）を満たしても、
//! 本体の更新（`'` を含む連言）・フレーム・構造の制約を満たす次の状態があるとは限らない（本体が矛盾する action も「有効」と出る）。
//! `body` を頼むと、ガードを満たす引数の組ごとに、本体・フレームを満たす次の状態があるかを SAT で調べて分けて返す
//! （次の状態は、渡した範囲の原子の中で探す。有界の話）。
//!
//! `uso800 trace` は、遷移がずれたとき、その状態で仕様が許す操作をこの部品で添える（`result.allowed`）。
//! ランダムなシミュレーション（[`crate::run::simulate`]）も、毎ステップこの部品で候補を数え上げる。

use serde::Serialize;
use serde_json::{Map, Value};
use uso800_sat::SatBackend;

use crate::bounds::Bounds;
use crate::conformance::{ActionRec, Namer, action_value};
use crate::eval::{EvalError, Evaluator, RelVal};
use crate::instance::Instance;
use crate::model::*;
use crate::run::stepper::{StepError, Stepper};

/// 数え上げの指定。
#[derive(Clone, Debug)]
pub struct EnabledOptions {
    /// 操作ごとに、引数の組を数え上げる上限（超えたら打ち切って `count_exact: false`）。
    pub count_limit: usize,
    /// 操作ごとに、結果に列挙する引数の組の上限（残りは `omitted`）。
    pub list_limit: usize,
    /// 本体まで満たす次の状態があるかを SAT で調べる組の、全体での上限。超えた組は `next_state_exists: null`。
    pub body_limit: usize,
}

impl Default for EnabledOptions {
    fn default() -> EnabledOptions {
        EnabledOptions {
            count_limit: 100_000,
            list_limit: 50,
            body_limit: 200,
        }
    }
}

/// 数え上げの失敗。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnabledError {
    Unsupported(String),
    Resource(String),
    Internal(String),
    /// `--timeout`（Round 25）の時間の上限に達して、決着がつかなかった。
    Timeout(String),
}

impl std::fmt::Display for EnabledError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EnabledError::Unsupported(s)
            | EnabledError::Resource(s)
            | EnabledError::Timeout(s)
            | EnabledError::Internal(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for EnabledError {}

fn eval_err(e: EvalError) -> EnabledError {
    match e {
        EvalError::Unsupported(s) => EnabledError::Unsupported(s),
        EvalError::Internal(s) => EnabledError::Internal(s),
        EvalError::Limit { ja, .. } => EnabledError::Resource(ja),
    }
}

fn step_err(e: StepError) -> EnabledError {
    match e {
        StepError::Unsupported(rs) => EnabledError::Unsupported(
            rs.iter()
                .map(|r| r.ja.clone())
                .collect::<Vec<_>>()
                .join(" / "),
        ),
        StepError::Resource(s) => EnabledError::Resource(s),
        StepError::Timeout(s) => EnabledError::Timeout(s),
        StepError::Internal(s) => EnabledError::Internal(s),
    }
}

/// ガードを満たす引数の組 1 つ（内部の値。具体的な状態の原子の番号のまま）。
#[derive(Clone, Debug)]
pub struct EnabledCall {
    pub action: usize,
    pub args: Vec<(VarId, RelVal)>,
    /// 本体・フレームを満たす次の状態があるか（調べなければ `None`）。
    pub next_state_exists: Option<bool>,
}

/// 操作 1 つぶんの数え上げの結果（内部の値）。
#[derive(Clone, Debug)]
pub struct ActionEnabled {
    pub action: usize,
    /// 列挙した引数の組（`count_limit` まで）。
    pub calls: Vec<EnabledCall>,
    /// 数え上げを `count_limit` で打ち切ったか。
    pub truncated: bool,
}

/// 状態 `inst` で、すべての `action` のガードを満たす引数の組を数え上げる（評価器だけ）。
pub fn enabled_calls(
    model: &Model,
    inst: &Instance,
    count_limit: usize,
) -> Result<Vec<ActionEnabled>, EnabledError> {
    let mut ev = Evaluator::new(model, inst);
    let mut out = Vec::with_capacity(model.actions.len());
    for ai in 0..model.actions.len() {
        let (assigns, truncated) = ev
            .enabled_assignments(ai, 0, count_limit)
            .map_err(eval_err)?;
        out.push(ActionEnabled {
            action: ai,
            calls: assigns
                .into_iter()
                .map(|args| EnabledCall {
                    action: ai,
                    args,
                    next_state_exists: None,
                })
                .collect(),
            truncated,
        });
    }
    Ok(out)
}

// ---- JSON ----

/// 引数の組 1 つ。
#[derive(Clone, Debug, Serialize)]
pub struct CallJson {
    /// 引数（名前 → atom の名前。`set` は配列）。引数のない action は空。
    pub args: Value,
    /// 本体・フレームを満たす次の状態があるか。調べていなければ（`body` を頼まない、上限を超えた）`null`。
    pub next_state_exists: Option<bool>,
}

/// 操作 1 つぶん。
#[derive(Clone, Debug, Serialize)]
pub struct ActionEnabledJson {
    pub name: String,
    pub params: Vec<String>,
    /// ガードを満たす引数の組の数（`count_exact` が偽なら「少なくともこれだけ」）。
    pub count: usize,
    pub count_exact: bool,
    /// 結果に列挙した組の数（`count` より少なければ `omitted` が残り）。
    pub listed: usize,
    pub omitted: usize,
    pub calls: Vec<CallJson>,
    /// ガードを満たし、かつ本体まで満たす次の状態がある組の数（`body` を頼んだときだけ。全部調べたとき正確）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_state_count: Option<usize>,
}

/// 状態 1 つの結果。
#[derive(Clone, Debug, Serialize)]
pub struct AllowedJson {
    /// ガードを満たす組が 1 つ以上ある action の名前。
    pub enabled: Vec<String>,
    /// ガードを満たす組がない action の名前（どの引数でも実行できない）。
    pub disabled: Vec<String>,
    /// ガードは満たすが、本体・フレームを満たす次の状態がない action（`body` を頼んだときだけ。
    /// 「有効」と出るのに実行できない action = 本体が矛盾している疑い）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guard_only: Vec<String>,
    /// ガードを満たす引数の組の総数。
    pub total: usize,
    /// ガードを満たし、本体まで満たす次の状態がある組の総数（`body` を頼んだときだけ）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_state_total: Option<usize>,
    /// `stutter`（何も変わらない）は、`option stutter = off` でなければいつでも許される。
    pub stutter_allowed: bool,
    pub actions: Vec<ActionEnabledJson>,
    pub note: String,
    pub note_en: String,
}

const NOTE_GUARD: &str = "ガード（本体のうち `'`・時相を含まない連言）だけを見た数え上げです。ガードを満たしても、本体を満たす次の状態があるとは限りません";
const NOTE_GUARD_EN: &str = "enumerated by the guard only (the conjuncts of the body without `'` or temporal operators); a true guard does not guarantee a next state satisfying the body";
const NOTE_BODY: &str = "ガードを満たす組ごとに、本体・フレーム・構造の制約を満たす次の状態があるかも調べました（渡した原子の中で探す。有界）";
const NOTE_BODY_EN: &str = "for each guard-satisfying call, whether a next state satisfying the body, frame and structure exists was also checked (within the given atoms; bounded)";

/// 状態 `inst` で有効な操作の一覧を作る。`body` が `Some(bounds)` なら、本体まで満たす次の状態があるかも SAT で調べる
/// （`bounds` は `inst` の原子と同じ宇宙。`assume_invariants` が真なら、次の状態にも `invariant` を課す）。
pub fn enabled_report<B: SatBackend + Default>(
    model: &Model,
    inst: &Instance,
    namer: &Namer,
    body: Option<(&Bounds, bool)>,
    opts: &EnabledOptions,
) -> Result<AllowedJson, EnabledError> {
    let mut acts = enabled_calls(model, inst, opts.count_limit)?;
    let mut stepper = match body {
        Some((bounds, assume)) => Some(Stepper::<B>::new(model, bounds, assume).map_err(step_err)?),
        None => None,
    };
    let mut budget = opts.body_limit;
    let mut next_total = 0usize;
    let mut all_checked = true;
    if let Some(st) = stepper.as_mut() {
        for a in &mut acts {
            for c in &mut a.calls {
                if budget == 0 {
                    all_checked = false;
                    break;
                }
                budget -= 1;
                match st.can_step(inst, c.action, &c.args) {
                    Ok(b) => c.next_state_exists = Some(b),
                    // seq の引数など、SAT に渡せない組は「調べていない」
                    Err(StepError::Unsupported(_)) => all_checked = false,
                    Err(e) => return Err(step_err(e)),
                }
            }
            if a.truncated {
                all_checked = false;
            }
        }
    }
    let mut enabled = Vec::new();
    let mut disabled = Vec::new();
    let mut guard_only = Vec::new();
    let mut total = 0usize;
    let mut actions = Vec::new();
    for a in &acts {
        let act = &model.actions[a.action];
        if a.calls.is_empty() {
            disabled.push(act.name.clone());
        } else {
            enabled.push(act.name.clone());
        }
        total += a.calls.len();
        let checked: Vec<bool> = a.calls.iter().filter_map(|c| c.next_state_exists).collect();
        let next_count = checked.iter().filter(|&&b| b).count();
        next_total += next_count;
        if stepper.is_some()
            && !a.calls.is_empty()
            && checked.len() == a.calls.len()
            && next_count == 0
            && !a.truncated
        {
            guard_only.push(act.name.clone());
        }
        let listed: Vec<CallJson> = a
            .calls
            .iter()
            .take(opts.list_limit)
            .map(|c| CallJson {
                args: call_args(model, namer, inst, c),
                next_state_exists: c.next_state_exists,
            })
            .collect();
        actions.push(ActionEnabledJson {
            name: act.name.clone(),
            params: act
                .params
                .iter()
                .map(|v| model.var(*v).name.clone())
                .collect(),
            count: a.calls.len(),
            count_exact: !a.truncated,
            listed: listed.len(),
            omitted: a.calls.len().saturating_sub(listed.len()),
            calls: listed,
            next_state_count: stepper.is_some().then_some(next_count),
        });
    }
    let (note, note_en) = if stepper.is_some() {
        (
            format!("{NOTE_GUARD}。{NOTE_BODY}"),
            format!("{NOTE_GUARD_EN}. {NOTE_BODY_EN}"),
        )
    } else {
        (NOTE_GUARD.to_string(), NOTE_GUARD_EN.to_string())
    };
    Ok(AllowedJson {
        enabled,
        disabled,
        guard_only,
        total,
        next_state_total: (stepper.is_some() && all_checked).then_some(next_total),
        stutter_allowed: model.options.stutter,
        actions,
        note,
        note_en,
    })
}

/// 引数の組の JSON（`{"o": "o1"}`）。
pub fn call_args(model: &Model, namer: &Namer, inst: &Instance, c: &EnabledCall) -> Value {
    let rec = ActionRec {
        action: c.action,
        args: c.args.clone(),
    };
    match action_value(model, namer, inst, &rec) {
        Value::Object(mut m) => m
            .remove("args")
            .unwrap_or_else(|| Value::Object(Map::new())),
        _ => Value::Object(Map::new()),
    }
}

/// 引数の組の 1 行（`pay[o = o1]`）。
pub fn call_text(model: &Model, namer: &Namer, inst: &Instance, c: &EnabledCall) -> String {
    let name = &model.actions[c.action].name;
    if c.args.is_empty() {
        return name.clone();
    }
    let parts: Vec<String> = c
        .args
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
            format!("{} = {}", lv.name, vs)
        })
        .collect();
    format!("{name}[{}]", parts.join(", "))
}
