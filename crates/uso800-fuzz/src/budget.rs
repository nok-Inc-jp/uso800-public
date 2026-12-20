//! 探索の量に上限のある SAT バックエンド（ファザー専用）。
//!
//! uso800 の本体の上限は、指定したときだけ効く時間の上限（`--timeout`。Round 24）で、既定は上限なし。
//! 時間では同じ入力に同じ結果にならないので、ファザーは時間ではなく呼び出しの回数で区切る。
//! ファザーは「どんな入力でも止まる」ことを確かめたいので、BatSat の `stop` の呼び出しを数えて、
//! 上限に達したら `Unknown`（決着がつかない）を返すバックエンドで包む。数えるだけなので、同じ入力に同じ結果。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use batsat::{BasicSolver, SolverInterface, Var, lbool};
use uso800_core::sat::{Capabilities, Lit, SatBackend, SatResult};

/// 1 回の `solve` で `stop` を呼んでよい回数（環境変数 `USO800_FUZZ_SAT_BUDGET`）。
static BUDGET: AtomicU64 = AtomicU64::new(5_000);

pub fn set_budget(n: u64) {
    BUDGET.store(n, Ordering::Relaxed);
}

pub struct BudgetSat {
    solver: BasicSolver,
    calls: Rc<Cell<u64>>,
    num_vars: usize,
    num_clauses: usize,
    last: Option<SatResult>,
    last_assumptions: Vec<Lit>,
    buf: Vec<batsat::Lit>,
}

impl BudgetSat {
    pub fn new() -> Self {
        let mut solver = BasicSolver::default();
        let calls = Rc::new(Cell::new(0u64));
        let c = Rc::clone(&calls);
        solver.cb_mut().set_stop(move || {
            let n = c.get() + 1;
            c.set(n);
            n > BUDGET.load(Ordering::Relaxed)
        });
        BudgetSat {
            solver,
            calls,
            num_vars: 0,
            num_clauses: 0,
            last: None,
            last_assumptions: Vec::new(),
            buf: Vec::new(),
        }
    }

    fn to_bat(lit: Lit) -> batsat::Lit {
        batsat::Lit::new(Var::unsafe_from_idx(lit.var() - 1), !lit.is_negated())
    }
}

impl Default for BudgetSat {
    fn default() -> Self {
        Self::new()
    }
}

impl SatBackend for BudgetSat {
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
        self.solver.new_var_default();
        self.num_vars += 1;
        Lit::pos(self.num_vars as u32)
    }

    fn add_clause(&mut self, clause: &[Lit]) {
        self.buf.clear();
        self.buf.extend(clause.iter().map(|&l| Self::to_bat(l)));
        self.num_clauses += 1;
        self.solver.add_clause_reuse(&mut self.buf);
        self.last = None;
    }

    fn solve(&mut self, assumptions: &[Lit]) -> SatResult {
        self.calls.set(0);
        let a: Vec<batsat::Lit> = assumptions.iter().map(|&l| Self::to_bat(l)).collect();
        let r = self.solver.solve_limited(&a);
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
        Some(
            self.last_assumptions
                .iter()
                .copied()
                .filter(|&a| self.solver.unsat_core_contains_lit(!Self::to_bat(a)))
                .collect(),
        )
    }

    fn num_vars(&self) -> usize {
        self.num_vars
    }

    fn num_clauses(&self) -> usize {
        self.num_clauses
    }
}
