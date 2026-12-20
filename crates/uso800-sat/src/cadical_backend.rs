//! CaDiCaL（C++。`cadical-sys` 経由）によるバックエンド。feature `cadical`。
//!
//! 通常の求解（`CadicalBackend`）に加えて、LRAT の証明を出す求解 [`lrat_solve`] を持つ。
//! 証明書の用途では、assumption を単位節にした新しい CNF を新しいソルバーに読ませて 1 回だけ解く。

use std::path::Path;

use cadical_sys::{CaDiCal, Status};

use crate::{Capabilities, Lit, SatBackend, SatResult};

/// CaDiCaL を包んだ `SatBackend` 実装。
pub struct CadicalBackend {
    solver: CaDiCal,
    num_vars: usize,
    num_clauses: usize,
    last: Option<SatResult>,
    /// 直前が `Sat` のときのモデル（`model[v-1]`）。`value` が `&self` なので溜めておく。
    model: Vec<bool>,
    /// 直前が `Unsat` のときの core（渡した仮定のうち矛盾に関わったもの）。
    core: Vec<Lit>,
    /// 終了判定を差し込んだままか（上限が外れたときに外すため）。
    terminator_installed: bool,
}

/// 時間の上限（期限）を見て、求解を止める。
struct DeadlineTerminator(crate::Stopper);

// `cadical-sys` の Terminator は 'static を要求するだけ（スレッド間で送らない）。

impl cadical_sys::Terminator for DeadlineTerminator {
    fn terminated(&mut self) -> bool {
        self.0.should_stop()
    }
}

impl CadicalBackend {
    pub fn new() -> Self {
        let mut solver = CaDiCal::new();
        solver.set("quiet", 1);
        CadicalBackend {
            solver,
            num_vars: 0,
            num_clauses: 0,
            last: None,
            model: Vec::new(),
            core: Vec::new(),
            terminator_installed: false,
        }
    }

    /// このスレッドに時間の上限があるときだけ終了判定を差し込む（なければ、なにもしない）。
    fn sync_deadline(&mut self) {
        match crate::active_deadline() {
            Some(deadline) => {
                self.solver
                    .connect_terminator(DeadlineTerminator(crate::Stopper::new(deadline)));
                self.terminator_installed = true;
            }
            None if self.terminator_installed => {
                self.solver.disconnect_terminator();
                self.terminator_installed = false;
            }
            None => {}
        }
    }

    /// CaDiCaL のバージョン文字列（証明書の `solver` 用）。
    pub fn version() -> String {
        CaDiCal::version()
    }
}

impl Default for CadicalBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl SatBackend for CadicalBackend {
    fn name(&self) -> &'static str {
        "cadical"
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
        self.num_vars += 1;
        Lit::pos(self.num_vars as u32)
    }

    fn add_clause(&mut self, clause: &[Lit]) {
        assert!(
            clause.iter().all(|l| l.var() as usize <= self.num_vars),
            "未作成の変数を含む節"
        );
        for l in clause {
            self.solver.add(l.to_dimacs());
        }
        self.solver.add(0);
        self.num_clauses += 1;
        self.last = None;
    }

    fn solve(&mut self, assumptions: &[Lit]) -> SatResult {
        // 節に現れない変数も値を聞けるように、先に変数の範囲を確保する
        self.solver.resize(self.num_vars as i32);
        self.sync_deadline();
        // 衝突の数の上限（決定的な上限。この求解 1 回だけに効く）
        if let Some(n) = crate::active_conflict_limit() {
            self.solver
                .limit("conflicts", n.min(i32::MAX as u64) as i32);
        }
        for a in assumptions {
            self.solver.assume(a.to_dimacs());
        }
        let res = match self.solver.solve() {
            Status::SATISFIABLE => SatResult::Sat,
            Status::UNSATISFIABLE => SatResult::Unsat,
            Status::UNKNOWN => SatResult::Unknown,
        };
        self.model.clear();
        self.core.clear();
        match res {
            SatResult::Sat => {
                for v in 1..=self.num_vars {
                    self.model.push(self.solver.val(v as i32) > 0);
                }
            }
            SatResult::Unsat => {
                for &a in assumptions {
                    if self.solver.failed(a.to_dimacs()) {
                        self.core.push(a);
                    }
                }
            }
            SatResult::Unknown => {}
        }
        self.last = Some(res);
        res
    }

    fn value(&self, lit: Lit) -> Option<bool> {
        if self.last != Some(SatResult::Sat) || lit.var() as usize > self.num_vars {
            return None;
        }
        let v = self.model[lit.var() as usize - 1];
        Some(v != lit.is_negated())
    }

    fn unsat_core(&self) -> Option<Vec<Lit>> {
        (self.last == Some(SatResult::Unsat)).then(|| self.core.clone())
    }

    fn num_vars(&self) -> usize {
        self.num_vars
    }

    fn num_clauses(&self) -> usize {
        self.num_clauses
    }
}

/// DIMACS ファイル `cnf_path` を assumption なしで新しい CaDiCaL に読ませて解き、
/// LRAT（テキスト形式）の証明を `lrat_path` に書く。
///
/// - 節の番号を CNF の節の順（1 始まり）にそろえるため、節は API で足さず、DIMACS の読み込みで入れる
///   （CaDiCaL は `p cnf V C` を見て、元の節に 1〜C の番号を取っておく。API の `add` だと、
///   求解の途中で作った節と番号が混ざる）。Lean の検査器に渡すのも、同じファイル。
/// - `factor`（bounded variable addition）は LRAT に書けないので切る。
/// - 戻り値が `Unsat` のときだけ、証明が最後の空節まで書かれている。
pub fn lrat_solve(cnf_path: &Path, lrat_path: &Path) -> Result<SatResult, String> {
    let mut s = CaDiCal::new();
    s.set("quiet", 1);
    for (name, val) in [("lrat", 1), ("binary", 0), ("factor", 0)] {
        if !s.set(name, val) {
            return Err(format!("CaDiCaL のオプション {name} を設定できません"));
        }
    }
    let proof = lrat_path
        .to_str()
        .ok_or_else(|| "証明の出力先が UTF-8 ではありません".to_string())?;
    let cnf = cnf_path
        .to_str()
        .ok_or_else(|| "DIMACS のパスが UTF-8 ではありません".to_string())?;
    if !s.trace_proof2(proof) {
        return Err(format!("証明のファイル {proof} を開けません"));
    }
    let mut vars = 0;
    s.read_dimacs2(cnf, &mut vars, 1)
        .map_err(|e| format!("CaDiCaL が DIMACS を読めません: {e}"))?;
    let res = match s.solve() {
        Status::SATISFIABLE => SatResult::Sat,
        Status::UNSATISFIABLE => SatResult::Unsat,
        Status::UNKNOWN => SatResult::Unknown,
    };
    s.close_proof_trace(false);
    Ok(res)
}
