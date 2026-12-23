//! 探索の操作（Round 19。Alloy 6・Electrum の「次の解」の 4 つの変え方）。
//!
//! 前の解（アンカー `A`）から、どこを変えた解を探すかを選ぶ。
//!
//! | 操作 | 同じにするところ | 変えるところ |
//! |---|---|---|
//! | `fork K` | 状態 0〜K（K を含む）の全関係 | 状態 K より先（と戻り先）。解全体が `A` と違う |
//! | `new init` | 構造（`var` でない sig・フィールド） | 初期状態（状態 0 の `var` の関係） |
//! | `new config` | （なし） | 構造（`var` でない sig・フィールド） |
//! | `new trace` | 構造と初期状態（= `fork 0`） | 経路（状態 1 以降・戻り先） |
//!
//! 長さ（状態の数）はアンカーと同じ。時相でない仕様の `new config` は、`--next` と同じ意味（`A` と違う解）。
//!
//! # 作り方
//!
//! アンカーと同じ長さで翻訳し直した CNF に、
//! 1. 「同じにする」セルの単位節（アンカーの値に固定）
//! 2. 「前に返した解（と `A`）と違う」節（`--next` と同じ形。違いを見るセルは操作ごとに違う）
//!
//! を足して、解が尽きるまで繰り返す。違いを見るセルは、`fork`・`new trace` は全セル + 戻り先、
//! `new init` は状態 0 の `var` のセル、`new config` は構造のセルなので、`new init` は初期状態、
//! `new config` は構造が、返すたびに必ず別のものになる。
//!
//! # 対称性の除去との兼ね合い
//!
//! 除去（lex-leader）は、モデルの `option symmetry` のとおりに効かせる（切らない）。アンカーも同じ制約を
//! 満たす解なので、同じにするセルを固定しても除去の述語と矛盾しない。述語のうち、入れ替えが固定したセルの値を
//! 変えるものは、アンカー（と同じ値のセル）が満たしているので、同じ値を持つ別の解も満たす。残る述語は、
//! 固定したセルを動かさない入れ替え（固定部分の自己同型）だけで、これは同型な解のうち 1 つに絞るだけ。
//! したがって、除去が有効なときの結果は「固定部分の自己同型を除いた、条件を満たす解」を尽くす
//! （述語は隣り合う互換・先頭 20 セルだけなので、完全な同型の除去ではない。重なりが残ることはあるが、漏れはない）。

use super::*;

/// 探索の操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExploreOp {
    /// 状態 `K` までは同じで、その先が違う（時相の仕様だけ）。
    Fork(usize),
    /// 構造は同じで、初期状態が違う（時相の仕様だけ）。
    NewInit,
    /// 構造が違う。
    NewConfig,
    /// 構造も初期状態も同じで、経路が違う（時相の仕様だけ。`Fork(0)` と同じ条件）。
    NewTrace,
}

impl ExploreOp {
    /// 表示・JSON 用の名前（`fork`・`new_init`・`new_config`・`new_trace`）。
    pub fn name(self) -> &'static str {
        match self {
            ExploreOp::Fork(_) => "fork",
            ExploreOp::NewInit => "new_init",
            ExploreOp::NewConfig => "new_config",
            ExploreOp::NewTrace => "new_trace",
        }
    }
}

/// 探索の操作を断る理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExploreError {
    /// 診断コード（`E0010`〜）。
    pub code: &'static str,
    pub ja: String,
    pub en: String,
    /// MCP の `explore` から呼ばれたときの文言（CLI のオプション名の代わりに、MCP の引数の名前で言う）。
    pub ja_mcp: String,
    pub en_mcp: String,
}

/// 探索の診断コード。
pub mod codes {
    /// 時相でない仕様で、fork・new init・new trace は意味がない。
    pub const NOT_TEMPORAL: &str = "E0010";
    /// fork の K が、アンカーの状態の範囲外。
    pub const BAD_FORK: &str = "E0011";
    /// このコマンドは探索の操作に対応していない（`check deadlock`・`check inductive`・`unbounded steps`・`example`・`test`）。
    pub const UNSUPPORTED_COMMAND: &str = "E0012";
    /// アンカーにする解がない（番号が大きすぎる、反例・例がない）。
    pub const NO_ANCHOR: &str = "E0013";
}

fn err(code: &'static str, ja: impl Into<String>, en: impl Into<String>) -> ExploreError {
    let (ja, en) = (ja.into(), en.into());
    ExploreError {
        code,
        ja_mcp: ja.clone(),
        en_mcp: en.clone(),
        ja,
        en,
    }
}

/// アンカーの各状態（時相でなければ 1 つ）。
fn states_of(s: &Solved) -> Vec<&Instance> {
    match &s.trace {
        Some(t) => t.states.iter().collect(),
        None => vec![&s.instance],
    }
}

fn same_cells(model: &Model, a: &Instance, b: &Instance, var: bool) -> bool {
    model
        .sigs
        .iter()
        .enumerate()
        .filter(|(_, s)| s.is_var == var)
        .all(|(i, _)| a.sig_members[i] == b.sig_members[i])
        && model
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.is_var == var)
            .all(|(i, _)| a.fields[i] == b.fields[i])
}

fn same_all(model: &Model, a: &Instance, b: &Instance) -> bool {
    same_cells(model, a, b, false) && same_cells(model, a, b, true)
}

/// 解 `s` が、アンカー `a` に対して操作 `op` の条件を満たすか（CNF とは独立の、解どうしの比較）。
/// 前に返した解どうしの違い（重なりがないこと）はここでは見ない。
pub fn condition_holds(model: &Model, a: &Solved, s: &Solved, op: ExploreOp) -> bool {
    let (sa, ss) = (states_of(a), states_of(s));
    if sa.len() != ss.len() {
        return false;
    }
    let differs_all = || {
        sa.iter().zip(&ss).any(|(x, y)| !same_all(model, x, y))
            || a.trace.as_ref().map(|t| t.loop_to) != s.trace.as_ref().map(|t| t.loop_to)
    };
    match op {
        ExploreOp::Fork(k) => {
            k < sa.len()
                && sa[..=k]
                    .iter()
                    .zip(&ss[..=k])
                    .all(|(x, y)| same_all(model, x, y))
                && differs_all()
        }
        ExploreOp::NewTrace => condition_holds(model, a, s, ExploreOp::Fork(0)),
        ExploreOp::NewInit => {
            same_cells(model, sa[0], ss[0], false) && !same_cells(model, sa[0], ss[0], true)
        }
        ExploreOp::NewConfig => !same_cells(model, sa[0], ss[0], false),
    }
}

/// 操作の表示名（`fork 2`・`new init`）。
pub fn op_label(op: ExploreOp) -> String {
    match op {
        ExploreOp::Fork(k) => format!("fork {k}"),
        ExploreOp::NewInit => "new init".into(),
        ExploreOp::NewConfig => "new config".into(),
        ExploreOp::NewTrace => "new trace".into(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Watch {
    All,
    Init,
    Config,
}

impl<'m> Prepared<'m> {
    /// アンカー `anchor` から操作 `op` で、条件を満たす解を最大 `max` 個探す。解が出るたびに `on_solution` を呼ぶ
    /// （アンカー自身は呼ばない）。戻り値は「これ以上ないと確かめられたか」。
    ///
    /// 返す解は、`op` が「違う」とみなす部分（`fork`・`new trace` は解全体、`new init` は初期状態、`new config` は構造）が、
    /// アンカーとも、それまでに返した解とも違う。
    /// `check`・`run`（`Ready`）だけに対応する。ほかは [`ExploreError`]（`E0012`）。
    pub fn explore<B: SatBackend + Default>(
        &self,
        anchor: &Solved,
        op: ExploreOp,
        max: usize,
        mut on_solution: impl FnMut(Outcome),
    ) -> Result<bool, ExploreError> {
        let State::Ready(r) = &self.state else {
            return Err(err(
                codes::UNSUPPORTED_COMMAND,
                "このコマンドは探索の操作（fork・new init・new config・new trace）に対応していません（通常の `check`・`run` だけです）",
                "this command does not support exploration (only plain `check` and `run`)",
            ));
        };
        if r.example.is_some() {
            return Err(err(
                codes::UNSUPPORTED_COMMAND,
                "`example` は探索の操作に対応していません",
                "`example` does not support exploration",
            ));
        }
        let temporal = anchor.trace.is_some();
        let n = anchor.trace.as_ref().map_or(1, |t| t.states.len());
        if !temporal
            && matches!(
                op,
                ExploreOp::Fork(_) | ExploreOp::NewInit | ExploreOp::NewTrace
            )
        {
            let label = op_label(op);
            let mut e = err(
                codes::NOT_TEMPORAL,
                format!(
                    "時相でない仕様（`var`・`action` がない）では {label} は意味がありません（状態が 1 つしかないため）。別のインスタンスは `--new config`（または `--next`）で探せます",
                ),
                format!(
                    "{label} is meaningless for a non-temporal spec (only one state); use `--new config` (or `--next`)",
                ),
            );
            let mcp_label = format!("`op: \"{}\"`", op.name());
            e.ja_mcp = format!(
                "時相でない仕様（`var`・`action` がない）では {mcp_label} は意味がありません（状態が 1 つしかないため）。別のインスタンスは `op: \"new_config\"`（`count` で個数）で探せます"
            );
            e.en_mcp = format!(
                "{mcp_label} is meaningless for a non-temporal spec (only one state); use `op: \"new_config\"` (with `count`)"
            );
            return Err(e);
        }
        if let ExploreOp::Fork(k) = op
            && k >= n
        {
            return Err(err(
                codes::BAD_FORK,
                format!(
                    "fork の K は 0 以上 {} 以下です（前のインスタンスの状態は {n} 個）: K = {k}",
                    n - 1
                ),
                format!(
                    "fork K must be between 0 and {} (the anchor has {n} states): K = {k}",
                    n - 1
                ),
            ));
        }
        // アンカーと同じ長さで翻訳し直す
        let owned;
        let r: &Ready<'m> = match (&anchor.trace, r.steps, self.bounds.as_ref()) {
            (Some(t), Some(len), Some(bounds)) if t.states.len() != len => {
                match translate(
                    self.model,
                    bounds,
                    r.goal,
                    Some(t.states.len()),
                    r.example.clone(),
                ) {
                    Ok(x) => {
                        owned = x;
                        &owned
                    }
                    Err(_) => return Ok(false),
                }
            }
            _ => r,
        };
        let model = self.model;
        let mut backend = B::default();
        let mut enc = CnfEncoder::new();
        enc.assert_true(&r.tr.c, &mut backend, r.root);

        // 同じにするセルと、違いを見るセル
        let (fix_static, fix_prefix, watch) = match op {
            ExploreOp::Fork(k) => (false, Some(k), Watch::All),
            ExploreOp::NewTrace => (false, Some(0), Watch::All),
            ExploreOp::NewInit => (true, None, Watch::Init),
            ExploreOp::NewConfig => (false, None, Watch::Config),
        };
        let astates = states_of(anchor);
        let cells = |t: usize, pred: &dyn Fn(bool) -> bool| -> Vec<(Gate, bool)> {
            let inst = astates[t];
            let mut v = Vec::new();
            for (si, mat) in r.tr.sig_mats[t].iter().enumerate() {
                if pred(model.sigs[si].is_var) {
                    for (tp, g) in mat.iter() {
                        v.push((g, inst.sig_members[si][tp[0]]));
                    }
                }
            }
            for (fi, mat) in r.tr.field_mats[t].iter().enumerate() {
                if pred(model.fields[fi].is_var) {
                    for (tp, g) in mat.iter() {
                        v.push((g, inst.fields[fi].contains(&tp)));
                    }
                }
            }
            v
        };
        let mut fixed: Vec<(Gate, bool)> = Vec::new();
        if fix_static {
            fixed.extend(cells(0, &|var| !var));
        }
        if let Some(k) = fix_prefix {
            for t in 0..=k.min(r.tr.states().saturating_sub(1)) {
                fixed.extend(cells(t, &|_| true));
            }
        }
        let mut seen: HashSet<Gate> = HashSet::new();
        for (g, val) in fixed {
            let pos = g.positive();
            if pos == Gate::TRUE.positive() || !seen.insert(pos) {
                continue;
            }
            let val = val ^ g.is_negated();
            let l = enc.lit(&r.tr.c, &mut backend, pos);
            backend.add_clause(&[if val { l } else { !l }]);
        }

        // 解の、違いを見るセルについての「いまと違う」節
        let watched = |solved: &Solved, enc: &mut CnfEncoder, backend: &mut B| -> Vec<Lit> {
            let states = states_of(solved);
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
            let want = |var: bool| match watch {
                Watch::All => true,
                Watch::Init => var,
                Watch::Config => !var,
            };
            let last = match watch {
                Watch::All => states.len().min(r.tr.states()),
                Watch::Init | Watch::Config => 1,
            };
            for (t, inst) in states.iter().enumerate().take(last) {
                for (si, mat) in r.tr.sig_mats[t].iter().enumerate() {
                    if want(model.sigs[si].is_var) {
                        for (tp, g) in mat.iter() {
                            add(g, inst.sig_members[si][tp[0]], enc, backend);
                        }
                    }
                }
                for (fi, mat) in r.tr.field_mats[t].iter().enumerate() {
                    if want(model.fields[fi].is_var) {
                        for (tp, g) in mat.iter() {
                            add(g, inst.fields[fi].contains(&tp), enc, backend);
                        }
                    }
                }
            }
            if watch == Watch::All
                && let Some(t) = &solved.trace
            {
                for (l, &g) in r.tr.loops.iter().enumerate() {
                    add(g, l == t.loop_to, enc, backend);
                }
            }
            clause
        };

        let first = watched(anchor, &mut enc, &mut backend);
        backend.add_clause(&first);
        for _ in 0..max {
            match backend.solve(&[]) {
                SatResult::Unsat => return Ok(true),
                SatResult::Unknown => return Ok(false),
                SatResult::Sat => {}
            }
            let vals = r.tr.c.eval_all(&|id| {
                enc.input_lit(id)
                    .and_then(|l| backend.value(l))
                    .unwrap_or(false)
            });
            let mut kind = self.finish_sat(r, &vals);
            let next = match &kind {
                OutcomeKind::Sat(s) => {
                    // CNF とは独立に、条件を満たすことを解どうしの比較で確かめる
                    if condition_holds(model, anchor, s, op) {
                        Some(s.clone())
                    } else {
                        kind = OutcomeKind::Internal(
                            "探索の操作の条件を満たしていないインスタンスが返りました（翻訳器か変換の不整合）"
                                .into(),
                        );
                        None
                    }
                }
                _ => None,
            };
            on_solution(Outcome::plain(
                kind,
                backend.num_vars(),
                backend.num_clauses(),
            ));
            let Some(s) = next else { return Ok(false) };
            let clause = watched(&s, &mut enc, &mut backend);
            backend.add_clause(&clause);
        }
        Ok(false)
    }
}
