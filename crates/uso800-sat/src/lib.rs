//! uso800 の SAT ソルバー抽象（`SatBackend`）と、そのバックエンド。
//!
//! 設計は `docs/research/04-solvers.md` の §3 に従う最小版。
//! - リテラルは DIMACS 互換（1 始まりの変数番号、負は否定）
//! - 中断（interrupt）は持たない（`Capabilities::interrupt` は常に false）。時間の上限は任意で、スレッドごとに [`set_time_limit`] で決める
//!   （上限に達すると `solve` は `Unknown`。既定は上限なしで、挙動も結果も変わらない）
#![forbid(unsafe_code)]

use std::ops::Not;

#[cfg(feature = "batsat")]
mod batsat_backend;
#[cfg(feature = "batsat")]
pub use batsat_backend::{BatSatBackend, solver_stats};

#[cfg(feature = "cadical")]
mod cadical_backend;
#[cfg(feature = "cadical")]
pub use cadical_backend::{CadicalBackend, lrat_solve};

mod cnf;
pub use cnf::{ClauseRecorder, Cnf};

mod limit;
pub use limit::{
    ConflictLimitGuard, Stopper, TimeLimitGuard, active_conflict_limit, active_deadline,
    note_post_timeout, post_timeout_hit, restart_time_limit, set_conflict_limit, set_time_limit,
    time_limit_hit, time_limit_secs,
};

/// リテラル。内部は DIMACS 形式の 0 でない符号付き整数。
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Lit(i32);

impl Lit {
    /// 変数番号（1 始まり）から正リテラルを作る。
    ///
    /// # Panics
    /// `var` が 0 または `i32::MAX` を超えるとき。
    pub fn pos(var: u32) -> Lit {
        assert!(
            var >= 1 && var <= i32::MAX as u32,
            "変数番号は 1..=i32::MAX"
        );
        Lit(var as i32)
    }

    /// DIMACS の整数からリテラルを作る。0 は不可。
    pub fn from_dimacs(n: i32) -> Option<Lit> {
        (n != 0 && n != i32::MIN).then_some(Lit(n))
    }

    /// DIMACS の整数表現。
    pub fn to_dimacs(self) -> i32 {
        self.0
    }

    /// 変数番号（1 始まり）。
    pub fn var(self) -> u32 {
        self.0.unsigned_abs()
    }

    /// 否定リテラルなら true。
    pub fn is_negated(self) -> bool {
        self.0 < 0
    }
}

impl Not for Lit {
    type Output = Lit;
    fn not(self) -> Lit {
        Lit(-self.0)
    }
}

/// 求解の結果。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SatResult {
    Sat,
    Unsat,
    /// 中断・上限到達など、決着がつかなかった場合。
    Unknown,
}

/// バックエンドが対応している機能。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Capabilities {
    /// 解く → 節を足す → 再度解く、が可能か。
    pub incremental: bool,
    pub assumptions: bool,
    pub unsat_core: bool,
    /// タイムアウト・キャンセル用の中断に対応しているか。
    pub interrupt: bool,
}

/// SAT ソルバーの共通インターフェース。
pub trait SatBackend {
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> Capabilities;

    /// 新しい変数を作り、その正リテラルを返す。
    fn new_var(&mut self) -> Lit;

    /// 節（リテラルの選言）を追加する。空の節は常に充足不能。
    fn add_clause(&mut self, clause: &[Lit]);

    /// 仮定付きで求解する。`assumptions` が空なら通常の求解。
    fn solve(&mut self, assumptions: &[Lit]) -> SatResult;

    /// モデルでのリテラルの値。直前の `solve` が `Sat` のときだけ有効。
    fn value(&self, lit: Lit) -> Option<bool>;

    /// 直前の `solve` が `Unsat` のとき、矛盾に関わった仮定の部分集合を返す。
    /// 各リテラルは渡した仮定と同じ極性。最小性は保証しない。
    fn unsat_core(&self) -> Option<Vec<Lit>>;

    /// 作った変数の数（結果 JSON の `stats` 用）。
    fn num_vars(&self) -> usize;

    /// 追加した節の数（結果 JSON の `stats` 用。単位節や空節も数える）。
    fn num_clauses(&self) -> usize;
}
