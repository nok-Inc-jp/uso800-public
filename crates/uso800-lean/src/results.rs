//! 仕様のコマンド（`check`・`run`・`test expect`）を実行して、書き出しに反映する結果を集める。

use uso800_core::model::*;
use uso800_core::result::{SourceInfo, Status, Timing, build_result, test_passes};
use uso800_core::run::{Outcome, OutcomeKind, Solved, TaskKind, prepare_command, prepare_test};
use uso800_core::sat::BatSatBackend;

/// コマンド 1 つの結果。
pub struct CmdResult {
    pub index: usize,
    /// `check` の対象（`run` と `check inductive` は `None`）。
    pub assert: Option<AssertId>,
    /// `check inductive` の対象の表明。CTI は反例ではないので、`assert` とは分けて持つ。
    pub inductive_of: Option<AssertId>,
    pub is_check: bool,
    /// `check X` / `run Y` のような表示。
    pub label: String,
    /// 調べたスコープ（`Perm 4, Role 4, 3 bits`）。
    pub scope: String,
    pub status: Status,
    /// 前提だけで矛盾していて空振りになっているか（E0331）。
    pub vacuous: bool,
    /// SAT のときのインスタンス（`check` の反例・`run` の例）。
    pub solved: Option<Solved>,
    /// 無界の検査（`unbounded steps`）で「どの長さのトレースでも成り立つ」と決着した k（Round 17）。
    pub unbounded_holds: Option<usize>,
}

pub struct TestResult {
    pub index: usize,
    pub name: String,
    pub expect: Expectation,
    /// 合否（決められなければ `None`）。
    pub passed: Option<bool>,
    pub scope: String,
    pub vacuous: bool,
    /// 満たすインスタンス（`is theorem` が不合格のときの反例、`is sat` の例、`is unsat` が不合格のときのインスタンス）。
    pub solved: Option<Solved>,
}

#[derive(Default)]
pub struct Results {
    pub commands: Vec<CmdResult>,
    pub tests: Vec<TestResult>,
}

fn scope_text(b: &uso800_core::result::BoundsJson, with_bits: bool) -> String {
    let mut items: Vec<String> = b
        .scopes
        .0
        .iter()
        .map(|(k, v)| {
            if b.exact.contains(k) {
                format!("exactly {k} {v}")
            } else {
                format!("{k} {v}")
            }
        })
        .collect();
    if let Some(n) = b.steps {
        items.push(format!("{n} steps"));
    } else if b.steps_unbounded {
        items.push("unbounded steps".to_string());
    }
    // 整数の仕様は、調べたビット幅を書く（定理はすべての幅 N の主張で、uso800 が調べたのはこの幅だけ）
    if with_bits {
        items.push(format!("{} bits", b.bits));
    }
    items.join(", ")
}

fn solved_of(o: &Outcome) -> Option<Solved> {
    match &o.kind {
        OutcomeKind::Sat(s) => Some((**s).clone()),
        _ => None,
    }
}

/// すべてのコマンドとテストを実行する。
pub fn run_all(model: &Model, file: &str, source: &str) -> Results {
    let int_spec = crate::tr::model_uses_int(model);
    let src = SourceInfo { file, text: source };
    let mut out = Results::default();
    for (i, cmd) in model.commands.iter().enumerate() {
        let Some(p) = prepare_command(model, i) else {
            continue;
        };
        let mut backend = BatSatBackend::new();
        let o = p.solve(&mut backend);
        let r = build_result(&p, &o, &src, "batsat", Timing::default());
        let vacuous = r.diagnostics.iter().any(|d| d.code == "E0331");
        let inductive_of = match &cmd.kind {
            CommandKind::Check(CheckTarget::Inductive(a)) => Some(*a),
            _ => None,
        };
        let (assert, label) = match &cmd.kind {
            CommandKind::Check(CheckTarget::Assert(a)) => {
                (Some(*a), format!("check {}", model.assert(*a).name))
            }
            CommandKind::Check(CheckTarget::Inductive(a)) => {
                (None, format!("check inductive {}", model.assert(*a).name))
            }
            CommandKind::Check(CheckTarget::Block(_)) => (None, "check { … }".to_string()),
            CommandKind::Check(CheckTarget::Deadlock) => (None, "check deadlock".to_string()),
            CommandKind::Run { name, pred, .. } => {
                let n = name
                    .clone()
                    .or_else(|| pred.map(|p| model.pred(p).name.clone()));
                (
                    None,
                    match &n {
                        Some(n) => format!("run {n}"),
                        None => "run { … }".to_string(),
                    },
                )
            }
        };
        out.commands.push(CmdResult {
            index: i,
            assert,
            inductive_of,
            is_check: matches!(cmd.kind, CommandKind::Check(_)),
            label,
            scope: scope_text(&r.bounds, int_spec),
            status: r.status,
            vacuous,
            solved: solved_of(&o),
            unbounded_holds: r
                .result
                .as_ref()
                .and_then(|b| b.unbounded.as_ref())
                .filter(|u| u.verdict == "holds")
                .and_then(|u| u.k),
        });
    }
    for (i, t) in model.tests.iter().enumerate() {
        let Some(p) = prepare_test(model, i) else {
            continue;
        };
        debug_assert!(matches!(p.meta.kind, TaskKind::Test(_)));
        let mut backend = BatSatBackend::new();
        let o = p.solve(&mut backend);
        let r = build_result(&p, &o, &src, "batsat", Timing::default());
        out.tests.push(TestResult {
            index: i,
            name: t.name.clone(),
            expect: t.expect,
            passed: test_passes(t.expect, &o.kind),
            scope: scope_text(&r.bounds, int_spec),
            vacuous: r.diagnostics.iter().any(|d| d.code == "E0331"),
            solved: solved_of(&o),
        });
    }
    out
}
