//! BatSat（純 Rust の MiniSat 系ソルバー）によるバックエンド。WASM でも使う。

use std::sync::atomic::{AtomicU64, Ordering};

use batsat::{Callbacks, ClauseKind, Solver, SolverInterface, Var, lbool};

use crate::{Capabilities, Lit, SatBackend, SatResult};

/// BatSat のコールバック。外から渡す停止の判定（時間の上限）に加えて、学習した節の数（= 衝突の数）を数え、
/// 衝突の数の上限（[`crate::set_conflict_limit`]）に達したら止める。
#[derive(Default)]
struct Budgeted {
    stop: Option<Box<dyn Fn() -> bool>>,
    /// この求解で学習した節の数。
    learnt: u64,
    /// 衝突の数の上限（`None` なら上限なし）。
    limit: Option<u64>,
}

impl Callbacks for Budgeted {
    fn stop(&self) -> bool {
        self.limit.is_some_and(|l| self.learnt >= l) || self.stop.as_ref().is_some_and(|f| f())
    }

    fn on_new_clause(&mut self, _: &[batsat::Lit], k: ClauseKind) {
        if k == ClauseKind::Learnt {
            self.learnt += 1;
        }
    }
}

/// BatSat を包んだ `SatBackend` 実装。
pub struct BatSatBackend {
    solver: Solver<Budgeted>,
    num_vars: usize,
    num_clauses: usize,
    /// 直前の solve の結果（value / unsat_core の有効性判定用）。
    last: Option<SatResult>,
    /// 直前の solve に渡した仮定（unsat_core の極性を揃えるため）。
    last_assumptions: Vec<Lit>,
    /// `add_clause` の作業用の置き場（節ごとに確保しない）。
    buf: Vec<batsat::Lit>,
    /// 停止フックを差し込んだままか（上限が外れたときに戻すため）。
    stop_installed: bool,
}

impl BatSatBackend {
    pub fn new() -> Self {
        BatSatBackend {
            solver: Solver::default(),
            num_vars: 0,
            num_clauses: 0,
            last: None,
            last_assumptions: Vec::new(),
            buf: Vec::new(),
            stop_installed: false,
        }
    }

    /// このスレッドに時間の上限があるときだけ停止フックを差し込む（なければ、なにもしない）。
    fn sync_deadline(&mut self) {
        match crate::active_deadline() {
            Some(deadline) => {
                let stopper = crate::Stopper::new(deadline);
                self.solver.cb_mut().stop = Some(Box::new(move || stopper.should_stop()));
                self.stop_installed = true;
            }
            None if self.stop_installed => {
                self.solver.cb_mut().stop = None;
                self.stop_installed = false;
            }
            None => {}
        }
        // 衝突の数の上限は、求解 1 回ごとに数え直す
        let cb = self.solver.cb_mut();
        cb.learnt = 0;
        cb.limit = crate::active_conflict_limit();
    }

    /// 自前のリテラルを BatSat のリテラルへ。変数は 1 始まり → idx は 0 始まり。
    fn to_bat(lit: Lit) -> batsat::Lit {
        batsat::Lit::new(Var::unsafe_from_idx(lit.var() - 1), !lit.is_negated())
    }
}

impl Default for BatSatBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl SatBackend for BatSatBackend {
    fn name(&self) -> &'static str {
        "batsat"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            incremental: true,
            assumptions: true,
            unsat_core: true,
            interrupt: false,
        }
    }

    fn new_var(&mut self) -> Lit {
        let v = self.solver.new_var_default();
        self.num_vars += 1;
        // BatSat は変数を連番で払い出す（解放済み変数は使わない前提）。
        debug_assert_eq!(v.idx() as usize + 1, self.num_vars);
        Lit::pos(self.num_vars as u32)
    }

    fn add_clause(&mut self, clause: &[Lit]) {
        assert!(
            clause.iter().all(|l| l.var() as usize <= self.num_vars),
            "未作成の変数を含む節"
        );
        self.buf.clear();
        self.buf.extend(clause.iter().map(|&l| Self::to_bat(l)));
        self.num_clauses += 1;
        // 戻り値 false は「すでに充足不能」。以後の solve が Unsat を返すので無視してよい。
        self.solver.add_clause_reuse(&mut self.buf);
        self.last = None;
    }

    fn solve(&mut self, assumptions: &[Lit]) -> SatResult {
        let a: Vec<batsat::Lit> = assumptions.iter().map(|&l| Self::to_bat(l)).collect();
        self.sync_deadline();
        let (p0, c0) = (self.solver.num_propagations(), self.solver.num_conflicts());
        let r = self.solver.solve_limited(&a);
        PROPS.fetch_add(self.solver.num_propagations() - p0, Ordering::Relaxed);
        CONFL.fetch_add(self.solver.num_conflicts() - c0, Ordering::Relaxed);
        let res = if r == lbool::TRUE {
            SatResult::Sat
        } else if r == lbool::FALSE {
            SatResult::Unsat
        } else {
            SatResult::Unknown
        };
        self.last = Some(res);
        self.last_assumptions = assumptions.to_vec();
        res
    }

    fn value(&self, lit: Lit) -> Option<bool> {
        if self.last != Some(SatResult::Sat) || lit.var() as usize > self.num_vars {
            return None;
        }
        let v = self.solver.value_lit(Self::to_bat(lit));
        if v == lbool::TRUE {
            Some(true)
        } else if v == lbool::FALSE {
            Some(false)
        } else {
            None
        }
    }

    fn unsat_core(&self) -> Option<Vec<Lit>> {
        if self.last != Some(SatResult::Unsat) {
            return None;
        }
        // MiniSat 系の conflict には「仮定の否定」が入っている。
        // 渡された仮定のうち、その否定が conflict に含まれるものを元の極性で返す。
        let core = self
            .last_assumptions
            .iter()
            .copied()
            .filter(|&a| self.solver.unsat_core_contains_lit(!Self::to_bat(a)))
            .collect();
        Some(core)
    }

    fn num_vars(&self) -> usize {
        self.num_vars
    }

    fn num_clauses(&self) -> usize {
        self.num_clauses
    }
}

static PROPS: AtomicU64 = AtomicU64::new(0);
static CONFL: AtomicU64 = AtomicU64::new(0);

/// このプロセスで BatSat が数えた（伝播の数, 衝突の数）の合計。計測用（`bench_translate`）で、
/// 時間と違って他の負荷で揺れないので、探索の量を比べるのに使う。
pub fn solver_stats() -> (u64, u64) {
    (PROPS.load(Ordering::Relaxed), CONFL.load(Ordering::Relaxed))
}
