//! 部分ログの検査（Round 13）。ログの一部の値だけを記録した（残りは `null`・`unobserved` で「未知」）とき、
//! 未知の値をうまく埋めると、仕様のすべての検査が通るかを SAT で調べる。
//!
//! 意味（[案]。`docs/spec/conformance.md` の 8 章）:
//!
//! - 未知がないログは、これまでどおり評価器だけで調べる（このモジュールは使わない）
//! - 未知があるときは、ログと同じ長さの状態のラッソ（最後の状態が自分に戻る。評価器の「最後の状態が繰り返される」と同じ）
//!   を翻訳し、**分かっている値（sig の所属・フィールドのタプル）を固定**、未知のセルは型の範囲で自由にする。
//!   原子はログの原子に固定する（未知の値の範囲は、ログに書かれた原子と整数・文字列）
//! - 課す制約は評価器の検査と同じ: 各状態の構造の制約・`invariant`・状態 0 の `init`・各遷移（`actions` の指定つき）。
//!   活性は調べない。最後の状態から先の遷移も調べない
//! - 埋め方があれば `conforms`（埋め方の 1 つと、1 通りに決まるかを出す）。なければ `diverges`。
//!   「最初に埋められなくなる場所」は、制約を評価器の報告と同じ順序（状態 `t` の構造 → `init`・`invariant` → 遷移 `t→t+1` → 状態 `t+1` …）
//!   に並べた**手前まで足したとき**に矛盾する最初の場所。矛盾に関わる制約は unsat core で出す
//! - 埋めた結果は、全体を評価器にかけて検算する（食い違えば内部エラー）

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Map, Value};
use uso800_sat::{Lit, SatBackend, SatResult};
use uso800_syntax::LineIndex;
use uso800_syntax::diag::SpanJson;

use crate::circuit::Gate;
use crate::cnf::CnfEncoder;
use crate::conformance::{
    CheckedJson, DivergenceJson, Resolved, TransitionJson, check_resolved, check_transition,
    checked_of, fact_label, field_key, field_varying, sig_key,
};
use crate::enabled::{EnabledCall, call_args};
use crate::eval::{EvalError, Evaluator};
use crate::instance::Instance;
use crate::model::*;
use crate::result::SourceInfo;
use crate::trace::Trace;
use crate::translate::{Group, LoopMode, StepSpec, TransError, Translator};

/// 未知を含むログの状態の上限（SAT で調べるので、評価器だけのとき（5000）より小さい）。
pub const MAX_PARTIAL_STATES: usize = 200;

/// 矛盾の原因（unsat core）を 1 つずつ外して最小にするときの、要素数の上限。
const MINIMIZE_LIMIT: usize = 48;

/// 部分ログの検査が最後までいかなかった理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartialFailure {
    /// 評価器・翻訳器が扱えない式がある。
    Unsupported(String),
    /// 大きすぎる（状態・回路）か、ソルバーが結論を出せなかった。
    Resource(String),
    /// uso800 自身の誤り（検算の食い違いなど）。
    Internal(String),
    /// `--timeout`（Round 24・25）の時間の上限に達して、決着がつかなかった（まだ 1 つも埋め方が見つかっていない）。
    Timeout(String),
    /// 1 つの遷移で試す引数の組の数が上限を超える（E0903。Round 117）。日本語・英語の文。
    Assignments(String, String),
}

/// ソルバーが `Unknown` を返したときの失敗。時間の上限に達していれば `Timeout`、そうでなければ `Resource`。
pub(crate) fn unknown_failure() -> PartialFailure {
    if uso800_sat::time_limit_hit() {
        PartialFailure::Timeout(timeout_message().0)
    } else {
        PartialFailure::Resource("ソルバーが結論を出せませんでした".to_string())
    }
}

/// 時間の上限に達したときの文面（日本語・英語。`E0902`）。
pub fn timeout_message() -> (String, String) {
    match uso800_sat::time_limit_secs() {
        Some(s) => (
            format!("時間の上限（{s} 秒）に達したため、決着がつきませんでした"),
            format!("the time limit ({s} s) was reached and nothing was decided"),
        ),
        None => (
            "時間の上限に達したため、決着がつきませんでした".to_string(),
            "the time limit was reached and nothing was decided".to_string(),
        ),
    }
}

fn tr_err(e: TransError) -> PartialFailure {
    match e {
        TransError::Unsupported(s) => PartialFailure::Unsupported(s),
        TransError::Resource(s) => PartialFailure::Resource(s),
        TransError::Internal(s) => PartialFailure::Internal(format!("翻訳: {s}")),
    }
}

fn eval_err(e: EvalError) -> PartialFailure {
    match e {
        EvalError::Unsupported(s) => PartialFailure::Unsupported(s),
        EvalError::Internal(s) => PartialFailure::Internal(s),
        EvalError::Limit { ja, en } => PartialFailure::Assignments(ja, en),
    }
}

// ---- 結果 JSON ----

/// 未知のセル 1 つ（状態 × フィールド（か `var sig`））。
#[derive(Clone, Debug, Serialize)]
pub struct SlotJson {
    /// 状態の番号。`var` でないフィールド（全状態で同じ）は `null`。
    pub state: Option<usize>,
    /// フィールド・`var sig` のキー（ログに書く名前）。
    pub relation: String,
    /// `field` か `sig`。
    pub kind: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct UnknownJson {
    /// 未知のセルの数（`slots` の長さ）。
    pub count: usize,
    pub slots: Vec<SlotJson>,
    /// `unobserved` に書かれたキー。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unobserved: Vec<String>,
}

/// 埋めた値 1 つ。
#[derive(Clone, Debug, Serialize)]
pub struct FilledJson {
    pub state: Option<usize>,
    pub relation: String,
    pub kind: &'static str,
    /// フィールドの値（持ち主を先頭にしたタプル。ログの名前で）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tuples: Option<Vec<Vec<String>>>,
    /// `var sig` の所属（ログの名前で）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atoms: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CompletionJson {
    pub filled: Vec<FilledJson>,
    /// 埋めた値を書き込んだログ全体（そのまま `trace` に渡すと `conforms`）。
    pub log: Value,
    /// 埋め方が 1 通りに決まるか（`false` は他にも埋め方があること。調べられなければ `null`）。
    pub unique: Option<bool>,
    pub message: String,
    pub message_en: String,
}

/// 埋め方の列挙（`--next M`・`next`。Round 25。`docs/spec/conformance.md` 8.9）の中の 1 つ。
#[derive(Clone, Debug, Serialize)]
pub struct CompletionItemJson {
    /// 1 から数えた番号。
    pub index: usize,
    pub filled: Vec<FilledJson>,
    /// 埋めた値を書き込んだログ全体（そのまま `trace` に渡すと `conforms`）。
    pub log: Value,
}

/// 埋め方の列挙の結果。`--next M` のときだけ付く。
#[derive(Clone, Debug, Serialize)]
pub struct CompletionsJson {
    /// 求めた個数の上限（M）。
    pub requested: usize,
    /// 見つけた個数（どれも評価器で検算済み）。
    pub found: usize,
    /// これ以上の埋め方がないと確かめられたか（`found` が `requested` に届いても、もう 1 回解いて確かめる）。
    /// 時間の上限で止まったときは `false`。
    pub exhausted: bool,
    /// 時間の上限（`--timeout`）で探索が途中で止まったか（`true` のときだけ付く）。`exhausted` が `false` でも、尽きたとは限らない。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
    pub message: String,
    pub message_en: String,
    pub list: Vec<CompletionItemJson>,
}

/// 手前まで埋められた範囲（`diverges` のとき）。
#[derive(Clone, Copy, Debug, Serialize)]
pub struct FillableJson {
    /// 最初に埋められなくなる場所より前で、すべての検査（構造・`init`・`invariant`）が済んだ状態の数。
    pub states: usize,
    /// 同じく、説明のついた遷移の数。
    pub transitions: usize,
}

/// 矛盾に関わる制約 1 つ。
#[derive(Clone, Debug, Serialize)]
pub struct CoreItemJson {
    /// `structure`・`init`・`invariant`・`transition`。
    pub kind: &'static str,
    pub state: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<TransitionJson>,
    /// `init`・`invariant NAME`・`sig NAME`・`field Owner.name`・`transition`。
    pub name: String,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct StatsJson {
    pub vars: usize,
    pub clauses: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartialJson {
    pub unknown: UnknownJson,
    /// 埋め方を探したソルバー。
    pub solver: String,
    pub stats: StatsJson,
    /// 埋め方（`conforms`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion: Option<CompletionJson>,
    /// 埋め方の列挙（`--next M` のときだけ。`completion` は、そのうちの 1 つ目）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completions: Option<CompletionsJson>,
    /// 手前まで埋められた範囲（`diverges`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fillable: Option<FillableJson>,
    /// 矛盾に関わる制約（`diverges`。時間の順）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub core: Vec<CoreItemJson>,
    /// `core` が最小か（要素が多いと外して調べるのを省く）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub core_minimal: Option<bool>,
}

/// 検査の中身。
pub struct PartialFindings {
    pub checked: CheckedJson,
    pub divergence: Option<DivergenceJson>,
    pub partial: PartialJson,
    pub solver: String,
}

// ---- 制約の組み立て ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaceKind {
    Structure,
    Facts,
    Transition,
}

/// 制約を課す場所（評価器の報告の順に並べる）。
struct Place {
    kind: PlaceKind,
    state: usize,
    items: BTreeMap<Group, Vec<Gate>>,
}

/// 場所 × まとまりごとの選択変数。
struct Sel {
    place: usize,
    group: Group,
    lit: Lit,
}

/// 兄弟・子孫を含む sig の家族（自分と、すべての子孫）。
fn family(model: &Model, s: SigId) -> Vec<SigId> {
    let mut out = vec![s];
    let mut i = 0;
    while i < out.len() {
        let c = model.sig(out[i]).children.clone();
        out.extend(c);
        i += 1;
    }
    out
}

/// ゲート `g` がログの値 `want` と同じになる制約を足す。定数で食い違えば `soft` に FALSE を足す（そのまとまりの矛盾）。
fn fix(
    g: Gate,
    want: bool,
    t: usize,
    grp: Group,
    hard: &mut Vec<Gate>,
    soft: &mut Vec<(usize, Group, Gate)>,
) {
    if g == Gate::TRUE || g == Gate::FALSE {
        if (g == Gate::TRUE) != want {
            soft.push((t, grp, Gate::FALSE));
        }
    } else {
        hard.push(if want { g } else { !g });
    }
}

/// 分かっている値を固定する制約。（常に課すもの, 定数で食い違うもの（状態・まとまり））
fn known_constraints(
    tr: &Translator<'_>,
    model: &Model,
    r: &Resolved,
) -> (Vec<Gate>, Vec<(usize, Group, Gate)>) {
    let n = r.states.len();
    let n_sig_atoms = r.bounds.universe.root_of.len();
    let mut hard: Vec<Gate> = Vec::new();
    let mut soft: Vec<(usize, Group, Gate)> = Vec::new();
    for t in 0..n {
        for si in 0..model.sigs.len() {
            let s = SigId(si as u32);
            let fam = family(model, s);
            let mat = &tr.sig_mats[t][si];
            for a in 0..n_sig_atoms {
                let known = if r.states[t].sig_members[si][a] {
                    Some(true)
                } else if fam.iter().any(|d| r.unknown.sig(t, *d)) {
                    None
                } else {
                    Some(false)
                };
                if let Some(want) = known {
                    fix(mat.get(&[a]), want, t, Group::Sig(s), &mut hard, &mut soft);
                }
            }
        }
        for (fi, fd) in model.fields.iter().enumerate() {
            let f = FieldId(fi as u32);
            if !field_varying(model, fd) && t > 0 {
                continue;
            }
            if r.unknown.field(t, f) {
                continue;
            }
            let mat = &tr.field_mats[t][fi];
            let set = &r.states[t].fields[fi];
            for (tp, g) in mat.iter() {
                fix(
                    g,
                    set.contains(&tp),
                    t,
                    Group::Field(f),
                    &mut hard,
                    &mut soft,
                );
            }
            for tp in set {
                if mat.get(tp) == Gate::FALSE {
                    soft.push((t, Group::Field(f), Gate::FALSE));
                }
            }
        }
    }
    (hard, soft)
}

fn step_spec(r: &Resolved, t: usize) -> StepSpec {
    match r.actions.get(t).and_then(|x| x.as_ref()) {
        None => StepSpec::Any,
        Some(ga) => match ga.index {
            None => StepSpec::Stutter,
            Some(ai) => StepSpec::Action {
                action: ai,
                args: ga
                    .args
                    .iter()
                    .map(|(v, rv)| (*v, rv.tuples.iter().cloned().collect()))
                    .collect(),
            },
        },
    }
}

/// 場所の列を作る（構造 → `init`・`invariant` → 遷移を、状態の順に）。
fn build_places(
    tr: &mut Translator<'_>,
    model: &Model,
    r: &Resolved,
    structure: Vec<(usize, Group, Gate)>,
) -> Result<Vec<Place>, TransError> {
    let n = r.states.len();
    let mut per_struct: Vec<BTreeMap<Group, Vec<Gate>>> = vec![BTreeMap::new(); n];
    for (t, grp, g) in structure {
        per_struct[t.min(n - 1)].entry(grp).or_default().push(g);
    }
    let mut places: Vec<Place> = Vec::new();
    for (t, structure_items) in per_struct.into_iter().enumerate() {
        places.push(Place {
            kind: PlaceKind::Structure,
            state: t,
            items: structure_items,
        });
        let mut facts: BTreeMap<Group, Vec<Gate>> = BTreeMap::new();
        for (i, f) in model.facts.iter().enumerate() {
            match f.kind {
                FactKind::Invariant(_) => {
                    tr.set_time(t);
                    let g = tr.invariant_gate(&f.body, t)?;
                    facts.entry(Group::Invariant(i)).or_default().push(g);
                }
                FactKind::Init if t == 0 => {
                    tr.set_time(0);
                    let g = tr.boolean(&f.body)?;
                    facts.entry(Group::Init(i)).or_default().push(g);
                }
                FactKind::Init => {}
            }
        }
        places.push(Place {
            kind: PlaceKind::Facts,
            state: t,
            items: facts,
        });
        if t + 1 < n && !model.actions.is_empty() {
            let spec = step_spec(r, t);
            let g = tr.step_gate(t, &spec, model.options.stutter)?;
            let mut items = BTreeMap::new();
            items.insert(Group::Transition, vec![g]);
            places.push(Place {
                kind: PlaceKind::Transition,
                state: t,
                items,
            });
        }
        tr.set_time(0);
    }
    Ok(places)
}

fn group_name(model: &Model, g: Group) -> String {
    match g {
        Group::Sig(s) => format!("sig {}", model.sig(s).name),
        Group::Field(f) => {
            let fd = model.field(f);
            format!("field {}.{}", model.sig(fd.owner).name, fd.name)
        }
        Group::Invariant(i) | Group::Init(i) => fact_label(model, i),
        Group::Transition => "transition".to_string(),
        Group::Fairness => "公平性の仮定".to_string(),
        Group::Hard | Group::Assumed | Group::Goal => "（常に課す制約）".to_string(),
    }
}

fn core_item(model: &Model, place: &Place, grp: Group) -> CoreItemJson {
    let t = place.state;
    match place.kind {
        PlaceKind::Structure => CoreItemJson {
            kind: "structure",
            state: t,
            transition: None,
            name: group_name(model, grp),
        },
        PlaceKind::Facts => CoreItemJson {
            kind: if matches!(grp, Group::Init(_)) {
                "init"
            } else {
                "invariant"
            },
            state: t,
            transition: None,
            name: group_name(model, grp),
        },
        PlaceKind::Transition => CoreItemJson {
            kind: "transition",
            state: t,
            transition: Some(TransitionJson { from: t, to: t + 1 }),
            name: group_name(model, grp),
        },
    }
}

fn core_text(items: &[CoreItemJson]) -> (String, String) {
    let ja: Vec<String> = items
        .iter()
        .map(|c| match (c.kind, &c.transition) {
            ("structure", _) => format!("状態 {} の構造（{}）", c.state, c.name),
            ("transition", Some(t)) => format!("遷移 {}→{}", t.from, t.to),
            ("init", _) => format!("状態 0 の {}", c.name),
            _ => format!("状態 {} の {}", c.state, c.name),
        })
        .collect();
    let en: Vec<String> = items
        .iter()
        .map(|c| match (c.kind, &c.transition) {
            ("structure", _) => format!("structure of state {} ({})", c.state, c.name),
            ("transition", Some(t)) => format!("transition {}→{}", t.from, t.to),
            ("init", _) => format!("{} in state 0", c.name),
            _ => format!("{} in state {}", c.name, c.state),
        })
        .collect();
    (ja.join("、"), en.join(", "))
}

// ---- 求解 ----

fn gate_val(vals: &[bool], g: Gate) -> bool {
    vals[g.index()] ^ g.is_negated()
}

/// 仮定 `idx`（`sels` の添字）で解く。
fn solve_with<B: SatBackend>(
    backend: &mut B,
    sels: &[Sel],
    idx: &[usize],
) -> Result<SatResult, PartialFailure> {
    let lits: Vec<Lit> = idx.iter().map(|&i| sels[i].lit).collect();
    Ok(backend.solve(&lits))
}

/// 直前の `Unsat` の core を `idx` の部分集合で返す（取れなければ `idx` 全体）。
fn last_core<B: SatBackend>(backend: &B, sels: &[Sel], idx: &[usize]) -> Vec<usize> {
    let Some(core) = backend.unsat_core() else {
        return idx.to_vec();
    };
    let set: BTreeSet<Lit> = core.into_iter().collect();
    idx.iter()
        .copied()
        .filter(|&i| set.contains(&sels[i].lit))
        .collect()
}

/// 矛盾の原因を、1 つずつ外して小さくする（要素が多いときは省く）。返すのは（原因, 最小か）。
fn minimize<B: SatBackend>(
    backend: &mut B,
    sels: &[Sel],
    mut core: Vec<usize>,
) -> (Vec<usize>, bool) {
    if core.len() > MINIMIZE_LIMIT {
        return (core, false);
    }
    let mut i = 0;
    while i < core.len() {
        let rest: Vec<usize> = core
            .iter()
            .enumerate()
            .filter(|&(k, _)| k != i)
            .map(|(_, &x)| x)
            .collect();
        match solve_with(backend, sels, &rest) {
            Ok(SatResult::Unsat) => {
                let c = last_core(backend, sels, &rest);
                core = rest.into_iter().filter(|x| c.contains(x)).collect();
            }
            _ => i += 1,
        }
    }
    (core, true)
}

/// 未知のセル（のゲート）。埋め方が 1 通りかを調べる（ほかの埋め方を許す節を足して、まだ解けるか）。
fn unknown_gates(tr: &Translator<'_>, model: &Model, r: &Resolved) -> Vec<Gate> {
    let mut out: Vec<Gate> = Vec::new();
    let mut seen: BTreeSet<Gate> = BTreeSet::new();
    for &(t, fi) in &r.unknown.fields {
        let fd = &model.fields[fi];
        if !field_varying(model, fd) && t > 0 {
            continue;
        }
        for (_, g) in tr.field_mats[t][fi].iter() {
            if g != Gate::TRUE && g != Gate::FALSE && seen.insert(g.positive()) {
                out.push(g.positive());
            }
        }
    }
    for &(t, si) in &r.unknown.sigs {
        for (_, g) in tr.sig_mats[t][si].iter() {
            if g != Gate::TRUE && g != Gate::FALSE && seen.insert(g.positive()) {
                out.push(g.positive());
            }
        }
    }
    out
}

/// SAT のモデルから、未知のセルを埋めた状態の列を作る。
fn fill_states(tr: &Translator<'_>, model: &Model, r: &Resolved, vals: &[bool]) -> Vec<Instance> {
    let mut states = r.states.clone();
    let n_sig_atoms = r.bounds.universe.root_of.len();
    for (t, inst) in states.iter_mut().enumerate() {
        if (0..model.sigs.len()).any(|si| r.unknown.sigs.contains(&(t, si))) {
            for si in 0..model.sigs.len() {
                for m in inst.sig_members[si].iter_mut().take(n_sig_atoms) {
                    *m = false;
                }
                for (tp, g) in tr.sig_mats[t][si].iter() {
                    if gate_val(vals, g) {
                        inst.sig_members[si][tp[0]] = true;
                    }
                }
            }
        }
        for (fi, fd) in model.fields.iter().enumerate() {
            if !r.unknown.fields.contains(&(t, fi)) {
                continue;
            }
            let tt = if field_varying(model, fd) { t } else { 0 };
            let mut set = BTreeSet::new();
            for (tp, g) in tr.field_mats[tt][fi].iter() {
                if gate_val(vals, g) {
                    set.insert(tp);
                }
            }
            inst.fields[fi] = set;
        }
    }
    states
}

// ---- 結果の組み立て ----

fn slots_of(model: &Model, r: &Resolved) -> Vec<SlotJson> {
    let mut out = Vec::new();
    for &(t, fi) in &r.unknown.fields {
        let fd = &model.fields[fi];
        let varying = field_varying(model, fd);
        if !varying && t > 0 {
            continue;
        }
        out.push(SlotJson {
            state: varying.then_some(t),
            relation: field_key(model, FieldId(fi as u32)),
            kind: "field",
        });
    }
    for &(t, si) in &r.unknown.sigs {
        out.push(SlotJson {
            state: Some(t),
            relation: sig_key(model, SigId(si as u32)),
            kind: "sig",
        });
    }
    out
}

fn filled_of(model: &Model, r: &Resolved, states: &[Instance]) -> Vec<FilledJson> {
    let mut out = Vec::new();
    for &(t, fi) in &r.unknown.fields {
        let fd = &model.fields[fi];
        let varying = field_varying(model, fd);
        if !varying && t > 0 {
            continue;
        }
        let inst = &states[t];
        let tuples: Vec<Vec<String>> = inst.fields[fi]
            .iter()
            .map(|tp| tp.iter().map(|&a| r.namer.text(inst, a)).collect())
            .collect();
        out.push(FilledJson {
            state: varying.then_some(t),
            relation: field_key(model, FieldId(fi as u32)),
            kind: "field",
            tuples: Some(tuples),
            atoms: None,
        });
    }
    for &(t, si) in &r.unknown.sigs {
        let inst = &states[t];
        let atoms: Vec<String> = inst
            .members(SigId(si as u32))
            .into_iter()
            .map(|a| r.namer.text(inst, a))
            .collect();
        out.push(FilledJson {
            state: Some(t),
            relation: sig_key(model, SigId(si as u32)),
            kind: "sig",
            tuples: None,
            atoms: Some(atoms),
        });
    }
    out
}

/// 埋めた値を書き込んだログ全体。`null` のキーと `unobserved` を取り除き、補った値を書く。
fn completed_log(model: &Model, r: &Resolved, log: &Value, states: &[Instance]) -> Value {
    let mut top: Map<String, Value> = log.as_object().cloned().unwrap_or_default();
    top.remove("unobserved");
    let n = states.len();
    let mut state_objs: Vec<Map<String, Value>> = match top.get("states") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|s| s.as_object().cloned().unwrap_or_default())
            .collect(),
        _ => vec![Map::new(); n],
    };
    let mut static_obj: Map<String, Value> = top
        .get("static")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (t, k) in &r.unknown.null_keys {
        match t {
            None => {
                static_obj.remove(k);
            }
            Some(t) => {
                if let Some(o) = state_objs.get_mut(*t) {
                    o.remove(k);
                }
            }
        }
    }
    let tuples_json = |inst: &Instance, fi: usize| -> Value {
        Value::Array(
            inst.fields[fi]
                .iter()
                .map(|tp| Value::Array(tp.iter().map(|&a| r.namer.json(inst, a)).collect()))
                .collect(),
        )
    };
    for &(t, fi) in &r.unknown.fields {
        let fd = &model.fields[fi];
        let key = field_key(model, FieldId(fi as u32));
        if field_varying(model, fd) {
            state_objs[t].insert(key, tuples_json(&states[t], fi));
        } else if t == 0 {
            static_obj.insert(key, tuples_json(&states[0], fi));
        }
    }
    for &(t, si) in &r.unknown.sigs {
        let inst = &states[t];
        let names: Vec<Value> = inst
            .members(SigId(si as u32))
            .into_iter()
            .map(|a| r.namer.json(inst, a))
            .collect();
        state_objs[t].insert(sig_key(model, SigId(si as u32)), Value::Array(names));
    }
    top.insert(
        "states".to_string(),
        Value::Array(state_objs.into_iter().map(Value::Object).collect()),
    );
    if static_obj.is_empty() {
        top.remove("static");
    } else {
        top.insert("static".to_string(), Value::Object(static_obj));
    }
    Value::Object(top)
}

/// 部分ログを検査する。`log` は補ったログを作るための元のログ。
///
/// `completions` が 0 でなければ、埋め方を最大その個数まで列挙する（`PartialJson::completions`。Round 25）。
/// 0 のときは、1 つの埋め方と `unique` だけ（これまでと同じ出力）。
pub fn check_partial<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    r: &Resolved,
    log: &Value,
    completions: usize,
) -> Result<PartialFindings, PartialFailure> {
    let n = r.states.len();
    if n > MAX_PARTIAL_STATES {
        return Err(PartialFailure::Resource(format!(
            "未知（null・unobserved）を含むログは、状態 {MAX_PARTIAL_STATES} 個までです（{n} 個）。ログを短くするか、未知をなくしてください"
        )));
    }
    let mut tr = Translator::lasso(model, r.bounds.clone(), n, LoopMode::Fixed(n - 1));
    // 食い違いの場所を探すとき、構造の制約は 1 つずつ足される。多重度を前提にした整数の形は使わない（B41）
    tr.allow_exclusive = false;
    let cons = tr.build_structure().map_err(tr_err)?;
    let mut hard: Vec<Gate> = Vec::new();
    let mut structure: Vec<(usize, Group, Gate)> = Vec::new();
    for (i, &(grp, g)) in cons.items.iter().enumerate() {
        if grp == Group::Hard {
            hard.push(g);
        } else {
            structure.push((cons.times.get(i).copied().unwrap_or(0), grp, g));
        }
    }
    let (known_hard, known_soft) = known_constraints(&tr, model, r);
    hard.extend(known_hard);
    structure.extend(known_soft);
    let places = build_places(&mut tr, model, r, structure).map_err(tr_err)?;

    let mut backend = B::default();
    let solver = backend.name().to_string();
    let mut enc = CnfEncoder::new();
    for &g in &hard {
        enc.assert_true(&tr.c, &mut backend, g);
    }
    let mut sels: Vec<Sel> = Vec::new();
    for (pi, place) in places.iter().enumerate() {
        for (&grp, gates) in &place.items {
            let gate = tr.c.and(gates);
            if gate == Gate::TRUE {
                continue;
            }
            let sel = backend.new_var();
            enc.assert_guarded(&tr.c, &mut backend, gate, Some(sel));
            sels.push(Sel {
                place: pi,
                group: grp,
                lit: sel,
            });
        }
    }
    let unknown_json = UnknownJson {
        count: 0,
        slots: slots_of(model, r),
        unobserved: r.unknown.unobserved.clone(),
    };
    let unknown_json = UnknownJson {
        count: unknown_json.slots.len(),
        ..unknown_json
    };
    let all: Vec<usize> = (0..sels.len()).collect();
    match solve_with(&mut backend, &sels, &all)? {
        SatResult::Unknown => return Err(unknown_failure()),
        SatResult::Sat => {
            let vals = tr.c.eval_all(&|id| {
                enc.input_lit(id)
                    .and_then(|l| backend.value(l))
                    .unwrap_or(false)
            });
            let mut states = fill_states(&tr, model, r, &vals);
            let mut vals = vals;
            // 検算: 埋めた値で全体を評価器にかける
            let verify = |states: &[Instance]| -> Result<CheckedJson, PartialFailure> {
                let mut r2 = r.clone();
                r2.states = states.to_vec();
                let f = check_resolved(model, src, &r2).map_err(eval_err)?;
                if let Some(d) = f.divergences.first() {
                    return Err(PartialFailure::Internal(format!(
                        "SAT の埋め方を評価器で検算できませんでした（{}）。翻訳器と評価器の不整合です",
                        d.message
                    )));
                }
                Ok(f.checked)
            };
            let checked = verify(&states)?;
            // 未知のセルについてだけ「いまと違う」節を足して、別の埋め方を探す（埋め方が違う = 未知のセルが 1 つは違う）
            let cell_lits: Vec<(Gate, Lit)> = unknown_gates(&tr, model, r)
                .into_iter()
                .map(|g| (g, enc.lit(&tr.c, &mut backend, g)))
                .collect();
            let want = completions.max(1);
            let mut sols: Vec<Vec<Instance>> = vec![states.clone()];
            // 見つけた埋め方のほかに、まだ埋め方があるか（`Some(true)`）、ないか（`Some(false)`）、分からないか（`None`）
            let mut more: Option<bool> = None;
            let mut timed_out = false;
            loop {
                let clause: Vec<Lit> = cell_lits
                    .iter()
                    .map(|&(g, l)| if gate_val(&vals, g) { !l } else { l })
                    .collect();
                backend.add_clause(&clause);
                match backend.solve(&all.iter().map(|&i| sels[i].lit).collect::<Vec<_>>()) {
                    SatResult::Unsat => {
                        more = Some(false);
                        break;
                    }
                    SatResult::Unknown => {
                        timed_out = uso800_sat::time_limit_hit();
                        break;
                    }
                    SatResult::Sat if sols.len() >= want => {
                        more = Some(true);
                        break;
                    }
                    SatResult::Sat => {
                        vals = tr.c.eval_all(&|id| {
                            enc.input_lit(id)
                                .and_then(|l| backend.value(l))
                                .unwrap_or(false)
                        });
                        states = fill_states(&tr, model, r, &vals);
                        verify(&states)?;
                        sols.push(states.clone());
                    }
                }
            }
            let unique = if sols.len() >= 2 || more == Some(true) {
                Some(false)
            } else {
                more.map(|_| true)
            };
            let first = &sols[0];
            let k = unknown_json.count;
            let (ja_u, en_u) = match unique {
                Some(true) => (
                    "（埋め方はこの 1 通りに決まります）",
                    " (this is the only way to fill them)",
                ),
                Some(false) => (
                    "（埋め方は 1 通りとは限りません。ほかの埋め方もあります）",
                    " (the filling is not unique: other fillings exist)",
                ),
                None => ("", ""),
            };
            let completion = CompletionJson {
                filled: filled_of(model, r, first),
                log: completed_log(model, r, log, first),
                unique,
                message: format!("記録されていない値を {k} 個埋めると仕様どおりになります{ja_u}"),
                message_en: format!(
                    "filling in {k} unrecorded value(s) makes the log conform to the spec{en_u}"
                ),
            };
            let completions_json = (completions > 0).then(|| {
                let found = sols.len();
                let exhausted = more == Some(false);
                let (ja_t, en_t) = if exhausted {
                    ("これで全部です", "these are all of them")
                } else if timed_out {
                    (
                        "時間の上限で途中までです。これ以上ないとは確かめられていません",
                        "stopped at the time limit; it is not established that there are no more",
                    )
                } else if more == Some(true) {
                    (
                        "ほかにも埋め方があります",
                        "other fillings exist beyond these",
                    )
                } else {
                    ("", "")
                };
                CompletionsJson {
                    requested: completions,
                    found,
                    exhausted,
                    timed_out,
                    message: format!(
                        "記録されていない値の埋め方を {found} 通り見つけました（{ja_t}）"
                    ),
                    message_en: format!(
                        "found {found} way(s) to fill the unrecorded values ({en_t})"
                    ),
                    list: sols
                        .iter()
                        .enumerate()
                        .map(|(i, st)| CompletionItemJson {
                            index: i + 1,
                            filled: filled_of(model, r, st),
                            log: completed_log(model, r, log, st),
                        })
                        .collect(),
                }
            });
            return Ok(PartialFindings {
                checked,
                divergence: None,
                partial: PartialJson {
                    unknown: unknown_json,
                    solver: solver.clone(),
                    stats: StatsJson {
                        vars: backend.num_vars(),
                        clauses: backend.num_clauses(),
                    },
                    completion: Some(completion),
                    completions: completions_json,
                    fillable: None,
                    core: Vec::new(),
                    core_minimal: None,
                },
                solver,
            });
        }
        SatResult::Unsat => {}
    }

    // 埋められない: 手前まで足したときに矛盾する最初の場所を、二分探索で探す
    let prefix =
        |m: usize| -> Vec<usize> { (0..sels.len()).filter(|&i| sels[i].place < m).collect() };
    let (mut lo, mut hi) = (1usize, places.len());
    if solve_with(&mut backend, &sels, &[])? == SatResult::Unsat {
        return Err(PartialFailure::Internal(
            "制約を課す前から充足不能です（ログの値どうしの矛盾）".to_string(),
        ));
    }
    while lo < hi {
        let mid = (lo + hi) / 2;
        match solve_with(&mut backend, &sels, &prefix(mid))? {
            SatResult::Unsat => hi = mid,
            SatResult::Sat => lo = mid + 1,
            SatResult::Unknown => return Err(unknown_failure()),
        }
    }
    let failing = lo - 1;
    let idx = prefix(lo);
    if solve_with(&mut backend, &sels, &idx)? != SatResult::Unsat {
        return Err(PartialFailure::Internal(
            "二分探索の結果が食い違いました".to_string(),
        ));
    }
    let first_core = last_core(&backend, &sels, &idx);
    let (mut core, minimal) = minimize(&mut backend, &sels, first_core);
    if !core.iter().any(|&i| sels[i].place == failing) {
        core.extend(idx.iter().copied().filter(|&i| sels[i].place == failing));
    }
    core.sort_by_key(|&i| (sels[i].place, sels[i].group));
    let items: Vec<CoreItemJson> = core
        .iter()
        .map(|&i| core_item(model, &places[sels[i].place], sels[i].group))
        .collect();

    let fp = &places[failing];
    let t = fp.state;
    let index = LineIndex::new(src.text);
    let span_of = |sp| SpanJson::new(&index, src.file, sp);
    let (text_ja, text_en) = core_text(&items);
    let ctx_ja = format!("矛盾に関わる制約: {text_ja}");
    let ctx_en = format!("constraints involved: {text_en}");
    let in_failing: Vec<Group> = core
        .iter()
        .filter(|&&i| sels[i].place == failing)
        .map(|&i| sels[i].group)
        .collect();
    let divergence = match fp.kind {
        PlaceKind::Facts => {
            // init を先に、次に invariant を番号順に
            let g = in_failing
                .iter()
                .copied()
                .min_by_key(|g| match g {
                    Group::Init(i) => (0, *i),
                    Group::Invariant(i) => (1, *i),
                    _ => (2, 0),
                })
                .unwrap_or(Group::Transition);
            let (kind, i) = match g {
                Group::Init(i) => ("init", i),
                Group::Invariant(i) => ("invariant", i),
                _ => ("invariant", 0),
            };
            let label = fact_label(model, i);
            DivergenceJson {
                kind,
                state: t,
                transition: None,
                name: Some(label.clone()),
                span: model.facts.get(i).map(|f| span_of(f.span)),
                message: format!(
                    "状態 {t}: 記録されていない値をどう埋めても、{label} が成り立ちません。{ctx_ja}"
                ),
                message_en: format!(
                    "state {t}: no filling of the unrecorded values makes {label} hold. {ctx_en}"
                ),
                given_action: None,
                candidates: Vec::new(),
                changes: Vec::new(),
            }
        }
        PlaceKind::Structure => DivergenceJson {
            kind: "structure",
            state: t,
            transition: None,
            name: None,
            span: None,
            message: format!(
                "状態 {t}: 記録されていない値をどう埋めても、構造の制約が破れます。{ctx_ja}"
            ),
            message_en: format!(
                "state {t}: no filling of the unrecorded values satisfies the structural constraints. {ctx_en}"
            ),
            given_action: None,
            candidates: Vec::new(),
            changes: Vec::new(),
        },
        PlaceKind::Transition => {
            let given = r.actions.get(t).and_then(|x| x.as_ref());
            let (ga_ja, ga_en) = match given {
                Some(ga) => (
                    format!("ログが示す action {} では", ga.name),
                    format!("the logged action {} ", ga.name),
                ),
                None => (
                    "仕様のどの action（stuttering を含む）でも".to_string(),
                    "any action (or stutter) of the spec ".to_string(),
                ),
            };
            let mut d = DivergenceJson {
                kind: "transition",
                state: t,
                transition: Some(TransitionJson { from: t, to: t + 1 }),
                name: given.map(|ga| ga.name.clone()),
                span: None,
                message: format!(
                    "遷移 {t}→{}: 記録されていない値をどう埋めても、{ga_ja}説明できません。{ctx_ja}",
                    t + 1
                ),
                message_en: format!(
                    "transition {t}→{}: no filling of the unrecorded values lets {ga_en}explain it. {ctx_en}",
                    t + 1
                ),
                given_action: None,
                candidates: Vec::new(),
                changes: Vec::new(),
            };
            // 遷移の両側に未知がなければ、これまでと同じ詳しい説明（候補の action ごとの理由）を付ける
            let both_known = !(0..model.fields.len()).any(|fi| {
                r.unknown.fields.contains(&(t, fi)) || r.unknown.fields.contains(&(t + 1, fi))
            }) && !(0..model.sigs.len()).any(|si| {
                r.unknown.sigs.contains(&(t, si)) || r.unknown.sigs.contains(&(t + 1, si))
            });
            if both_known {
                let trace = Trace {
                    states: r.states.clone(),
                    loop_to: n - 1,
                    deadlock: false,
                    inductive: None,
                    steps: Vec::new(),
                };
                let mut ev = Evaluator::for_trace(model, &trace);
                ev.set_time(t);
                if let Ok(Some(detail)) = check_transition(model, src, &index, r, &mut ev, t) {
                    d = detail;
                }
            }
            d
        }
    };
    let (states_ok, transitions_ok) = match fp.kind {
        PlaceKind::Transition => (t + 1, t),
        _ => (t, t),
    };
    Ok(PartialFindings {
        checked: checked_of(model, r),
        divergence: Some(divergence),
        partial: PartialJson {
            unknown: unknown_json,
            solver: solver.clone(),
            stats: StatsJson {
                vars: backend.num_vars(),
                clauses: backend.num_clauses(),
            },
            completion: None,
            completions: None,
            fillable: Some(FillableJson {
                states: states_ok,
                transitions: transitions_ok,
            }),
            core: items,
            core_minimal: Some(minimal),
        },
        solver,
    })
}

// ---- 部分ログからの「いま有効な操作」（Round 20） ----

/// 部分ログの状態 `step` での、操作 1 つの判定。
#[derive(Clone, Debug, Serialize)]
pub struct ActionVerdictJson {
    pub name: String,
    pub params: Vec<String>,
    /// `enabled`（未知をどう埋めても、ガードを満たす引数がある）・
    /// `maybe`（未知の埋め方によって、有効なことも無効なこともある）・
    /// `disabled`（どう埋めても、ガードを満たす引数がない）。
    pub verdict: &'static str,
    /// 有効になる埋め方での、ガードを満たす引数の組の例（5 組まで。`disabled` は空）。
    pub example_calls: Vec<Value>,
}

/// 部分ログからの「いま有効な操作」の結果。
#[derive(Clone, Debug, Serialize)]
pub struct PartialEnabledJson {
    /// ログに合う埋め方があるか（なければ、判定はない。`uso800 trace` でずれを調べる）。
    pub consistent: bool,
    /// 状態 `step` の値に未知があるか（なければ、判定は評価器だけの数え上げと同じ。`maybe` は出ない）。
    pub state_has_unknown: bool,
    /// どう埋めても有効な action の名前。
    pub enabled: Vec<String>,
    /// 未知の埋め方によって、有効かどうかが変わる action の名前（未知によっては有効）。
    pub maybe: Vec<String>,
    /// どう埋めても有効でない action の名前。
    pub disabled: Vec<String>,
    pub stutter_allowed: bool,
    pub actions: Vec<ActionVerdictJson>,
    pub unknown: UnknownJson,
    pub note: String,
    pub note_en: String,
}

/// 部分ログ `r` の状態 `step` で、操作ごとに「有効（ガードを満たす引数がある）」かを、未知の埋め方すべてについて調べる。
///
/// ログ全体（構造・`init`・`invariant`・説明のついた遷移）に合う埋め方のうち、`action` のガードが真になる埋め方があるか・偽になる埋め方があるか
/// を SAT で調べ、`enabled`（偽になる埋め方がない）・`maybe`（両方ある）・`disabled`（真になる埋め方がない）に分ける。
/// ログに合う埋め方がなければ `consistent: false`。
pub fn enabled_partial<B: SatBackend + Default>(
    model: &Model,
    r: &Resolved,
    step: usize,
    example_limit: usize,
) -> Result<PartialEnabledJson, PartialFailure> {
    let n = r.states.len();
    if n > MAX_PARTIAL_STATES {
        return Err(PartialFailure::Resource(format!(
            "未知（null・unobserved）を含むログは、状態 {MAX_PARTIAL_STATES} 個までです（{n} 個）"
        )));
    }
    let mut tr = Translator::lasso(model, r.bounds.clone(), n, LoopMode::Fixed(n - 1));
    // 食い違いの場所を探すとき、構造の制約は 1 つずつ足される。多重度を前提にした整数の形は使わない（B41）
    tr.allow_exclusive = false;
    let cons = tr.build_structure().map_err(tr_err)?;
    let mut hard: Vec<Gate> = Vec::new();
    let mut structure: Vec<(usize, Group, Gate)> = Vec::new();
    for (i, &(grp, g)) in cons.items.iter().enumerate() {
        if grp == Group::Hard {
            hard.push(g);
        } else {
            structure.push((cons.times.get(i).copied().unwrap_or(0), grp, g));
        }
    }
    let (known_hard, known_soft) = known_constraints(&tr, model, r);
    hard.extend(known_hard);
    structure.extend(known_soft);
    let places = build_places(&mut tr, model, r, structure).map_err(tr_err)?;
    // 状態 `step` で、操作ごとの「有効」のゲート
    let mut en_gates: Vec<Gate> = Vec::with_capacity(model.actions.len());
    for ai in 0..model.actions.len() {
        en_gates.push(tr.enabled_gate(step, ai).map_err(tr_err)?);
    }

    let mut backend = B::default();
    let mut enc = CnfEncoder::new();
    for &g in &hard {
        enc.assert_true(&tr.c, &mut backend, g);
    }
    let mut base: Vec<Lit> = Vec::new();
    for place in &places {
        for gates in place.items.values() {
            let gate = tr.c.and(gates);
            if gate == Gate::TRUE {
                continue;
            }
            let sel = backend.new_var();
            enc.assert_guarded(&tr.c, &mut backend, gate, Some(sel));
            base.push(sel);
        }
    }
    let en_lits: Vec<Lit> = en_gates
        .iter()
        .map(|&g| enc.lit(&tr.c, &mut backend, g))
        .collect();
    let slots = slots_of(model, r);
    let unknown = UnknownJson {
        count: slots.len(),
        slots,
        unobserved: r.unknown.unobserved.clone(),
    };
    let state_has_unknown = r
        .unknown
        .fields
        .iter()
        .any(|&(t, fi)| t == step || (!field_varying(model, &model.fields[fi]) && t == 0))
        || r.unknown.sigs.iter().any(|&(t, _)| t == step);
    let no_resource = unknown_failure;
    match backend.solve(&base) {
        SatResult::Unsat => {
            return Ok(PartialEnabledJson {
                consistent: false,
                state_has_unknown,
                enabled: Vec::new(),
                maybe: Vec::new(),
                disabled: Vec::new(),
                stutter_allowed: model.options.stutter,
                actions: Vec::new(),
                unknown,
                note: "ログに合う埋め方がありません（仕様どおりでないログです）。`uso800 trace` でずれを調べてください".to_string(),
                note_en: "no filling of the unknown values makes the log conform; run `uso800 trace` to see where it diverges".to_string(),
            });
        }
        SatResult::Unknown => return Err(no_resource()),
        SatResult::Sat => {}
    }
    let mut enabled = Vec::new();
    let mut maybe = Vec::new();
    let mut disabled = Vec::new();
    let mut actions = Vec::new();
    for (ai, act) in model.actions.iter().enumerate() {
        let l = en_lits[ai];
        let mut yes_vals: Option<Vec<bool>> = None;
        let can_yes = {
            let mut a = base.clone();
            a.push(l);
            match backend.solve(&a) {
                SatResult::Sat => {
                    yes_vals = Some(tr.c.eval_all(&|id| {
                        enc.input_lit(id)
                            .and_then(|x| backend.value(x))
                            .unwrap_or(false)
                    }));
                    true
                }
                SatResult::Unsat => false,
                SatResult::Unknown => return Err(no_resource()),
            }
        };
        let can_no = {
            let mut a = base.clone();
            a.push(!l);
            match backend.solve(&a) {
                SatResult::Sat => true,
                SatResult::Unsat => false,
                SatResult::Unknown => return Err(no_resource()),
            }
        };
        let (verdict, list): (&'static str, &mut Vec<String>) = match (can_yes, can_no) {
            (true, false) => ("enabled", &mut enabled),
            (true, true) => ("maybe", &mut maybe),
            _ => ("disabled", &mut disabled),
        };
        list.push(act.name.clone());
        let mut example_calls = Vec::new();
        if let Some(vals) = yes_vals {
            let states = fill_states(&tr, model, r, &vals);
            let inst = &states[step];
            let mut ev = Evaluator::new(model, inst);
            let (assigns, _) = ev
                .enabled_assignments(ai, 0, example_limit)
                .map_err(eval_err)?;
            for args in assigns {
                let call = EnabledCall {
                    action: ai,
                    args,
                    next_state_exists: None,
                };
                example_calls.push(call_args(model, &r.namer, inst, &call));
            }
        }
        actions.push(ActionVerdictJson {
            name: act.name.clone(),
            params: act
                .params
                .iter()
                .map(|v| model.var(*v).name.clone())
                .collect(),
            verdict,
            example_calls,
        });
    }
    Ok(PartialEnabledJson {
        consistent: true,
        state_has_unknown,
        enabled,
        maybe,
        disabled,
        stutter_allowed: model.options.stutter,
        actions,
        unknown,
        note: "未知の値を、ログ全体が仕様に合うようにすべての埋め方で動かして調べました。`maybe` は「未知によっては有効」です。ガードだけを見た数え上げです（本体を満たす次の状態があるかは見ません）".to_string(),
        note_en: "tried every filling of the unknown values that makes the whole log conform; `maybe` means enabled for some fillings only. Guard only (whether a next state satisfying the body exists is not checked)".to_string(),
    })
}
