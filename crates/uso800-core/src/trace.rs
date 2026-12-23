//! 状態遷移の解（トレース）。状態ごとの `Instance` の列と、ラッソの戻り先、各ステップの説明。
//!
//! 無限の振る舞いは **ラッソ**（輪のついた列）で表す。最後の状態 `N-1` の次の状態は `loop_to`。
//! `check deadlock` の解は「有限の道」だが、行き止まりの状態は何も起こせないので、
//! 内部では最後の状態が自分自身に戻る（`loop_to = N-1`）ラッソとして扱い、`deadlock` を立てる。

use crate::eval::RelVal;
use crate::instance::Instance;
use crate::model::VarId;

/// 1 ステップ（状態 `t` → 次の状態）が何で起きたか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// `actions[action]` を引数 `args` で実行した。
    Action {
        action: usize,
        args: Vec<(VarId, RelVal)>,
    },
    /// 何も起きない（すべての `var` の値が変わらない）。
    Stutter,
    /// どの操作でも説明できず、値も変わっている（検算で弾く）。
    Unexplained,
}

/// `check inductive` の反例（CTI）の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InductivePhase {
    /// 状態 1 つ: `init` と不変条件を満たすのに `P` が破れている。
    Base,
    /// 状態 2 つ: `P` を満たす任意の状態から、1 歩で `P` が破れる。
    Step,
}

impl InductivePhase {
    pub fn as_str(self) -> &'static str {
        match self {
            InductivePhase::Base => "base",
            InductivePhase::Step => "step",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Trace {
    /// 状態ごとの解。`states[t]` の `var` でないものは全状態で同じ。
    pub states: Vec<Instance>,
    /// 最後の状態の次の状態。
    pub loop_to: usize,
    /// `check deadlock` の解か（JSON の `loop_to` は `null` になる）。
    pub deadlock: bool,
    /// `check inductive` の CTI か（有限の道。JSON の `loop_to` は `null` になる）。
    pub inductive: Option<InductivePhase>,
    /// `steps[t]` は状態 `t` から次の状態へのステップ。`deadlock` のときは最後の状態からのステップはない。
    pub steps: Vec<Step>,
}

impl Trace {
    /// 有限の道（ラッソではない）か。`check deadlock` の行き止まりと、`check inductive` の CTI。
    pub fn finite(&self) -> bool {
        self.deadlock || self.inductive.is_some()
    }

    /// 状態 `t` の次の状態。
    pub fn succ(&self, t: usize) -> usize {
        if t + 1 < self.states.len() {
            t + 1
        } else {
            self.loop_to
        }
    }
}
