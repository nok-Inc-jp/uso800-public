//! CNF そのもの（節の列）と、節を溜めるだけの `SatBackend`（`ClauseRecorder`）。
//!
//! 「反例なし」の証明書（LRAT）は、ソルバーに渡した CNF とぴったり同じ式に対して出す必要がある。
//! `ClauseRecorder` は求解をせず、節を足された順に記録するだけのバックエンドで、
//! 変換器（`CnfEncoder`）に同じ回路をもう一度流し込んで、ソルバーが見たのと同じ CNF を得るのに使う。

use std::fmt::Write as _;

use crate::{Capabilities, Lit, SatBackend, SatResult};

/// 節の列としての CNF。変数は 1 〜 `num_vars`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cnf {
    pub num_vars: usize,
    pub clauses: Vec<Vec<Lit>>,
}

impl Cnf {
    /// 仮定のリテラルを単位節として足した新しい CNF。
    /// assumption つきの UNSAT は空節で終わらないので、証明書を出す実行はこの形にして
    /// assumption なしで解く（`docs/research/10-certified-results.md` §2.3）。
    pub fn with_units(&self, assumptions: &[Lit]) -> Cnf {
        let mut c = self.clone();
        for &a in assumptions {
            c.num_vars = c.num_vars.max(a.var() as usize);
            c.clauses.push(vec![a]);
        }
        c
    }

    /// DIMACS（`p cnf V C` と、節ごとに 1 行）。節の順が LRAT の節番号（1 始まり）になる。
    pub fn to_dimacs(&self) -> String {
        let mut s = String::with_capacity(self.clauses.len() * 16 + 32);
        let _ = writeln!(s, "p cnf {} {}", self.num_vars, self.clauses.len());
        for c in &self.clauses {
            for l in c {
                let _ = write!(s, "{} ", l.to_dimacs());
            }
            s.push_str("0\n");
        }
        s
    }

    /// 単位伝播だけで矛盾する CNF の、LRAT の空節の追加のヒント（節の番号は 1 始まり）。
    /// 単位になった節を伝播の順に並べ、最後に矛盾した節を置く。単位伝播で矛盾しなければ `None`。
    ///
    /// CaDiCaL は、読み込みの時点で矛盾が分かる CNF（空節・逆向きの単位節など）には証明を書かない。
    /// そのときの `<新しい番号> 0 <ヒント> 0` の 1 行を、uso800 が補う（検査は Lean の検査器がするので、
    /// ここが間違っていても「通らない」だけで、通ってしまうことはない）。
    pub fn bcp_refutation(&self) -> Option<Vec<usize>> {
        let idx = |l: Lit| 2 * (l.var() as usize - 1) + usize::from(l.is_negated());
        let n = self.num_vars.max(
            self.clauses
                .iter()
                .flatten()
                .map(|l| l.var() as usize)
                .max()
                .unwrap_or(0),
        );
        // 重複したリテラルは 1 つにして数える
        let clauses: Vec<Vec<Lit>> = self
            .clauses
            .iter()
            .map(|c| {
                let mut c = c.clone();
                c.sort_unstable();
                c.dedup();
                c
            })
            .collect();
        let mut occ: Vec<Vec<usize>> = vec![Vec::new(); 2 * n];
        for (i, c) in clauses.iter().enumerate() {
            for &l in c {
                occ[idx(l)].push(i);
            }
        }
        let mut remaining: Vec<usize> = clauses.iter().map(Vec::len).collect();
        let mut sat = vec![false; clauses.len()];
        let mut value: Vec<Option<bool>> = vec![None; n + 1];
        let mut hints: Vec<usize> = Vec::new();
        // 単位節・空節から始める
        let mut queue: Vec<usize> = (0..clauses.len()).filter(|&i| remaining[i] <= 1).collect();
        let mut head = 0;
        while head < queue.len() {
            let ci = queue[head];
            head += 1;
            if sat[ci] {
                continue;
            }
            if remaining[ci] == 0 {
                hints.push(ci + 1);
                return Some(hints);
            }
            let Some(&unit) = clauses[ci]
                .iter()
                .find(|l| value[l.var() as usize].is_none())
            else {
                continue;
            };
            if remaining[ci] != 1 {
                continue;
            }
            hints.push(ci + 1);
            value[unit.var() as usize] = Some(!unit.is_negated());
            for &c in &occ[idx(unit)] {
                sat[c] = true;
            }
            for &c in &occ[idx(!unit)] {
                remaining[c] -= 1;
                if !sat[c] && remaining[c] <= 1 {
                    queue.push(c);
                }
            }
        }
        None
    }

    /// 全節を満たす割り当て（`model[v-1]` が変数 `v` の値）か。
    pub fn satisfied_by(&self, model: &[bool]) -> bool {
        self.clauses.iter().all(|c| {
            c.iter().any(|l| {
                let v = model.get(l.var() as usize - 1).copied().unwrap_or(false);
                v != l.is_negated()
            })
        })
    }
}

/// 節を溜めるだけのバックエンド。`solve` は常に `Unknown`。
#[derive(Clone, Debug, Default)]
pub struct ClauseRecorder {
    cnf: Cnf,
}

impl ClauseRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// 記録した CNF を取り出す。
    pub fn into_cnf(self) -> Cnf {
        self.cnf
    }

    pub fn cnf(&self) -> &Cnf {
        &self.cnf
    }
}

impl SatBackend for ClauseRecorder {
    fn name(&self) -> &'static str {
        "recorder"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            incremental: false,
            assumptions: false,
            unsat_core: false,
            interrupt: false,
        }
    }

    fn new_var(&mut self) -> Lit {
        self.cnf.num_vars += 1;
        Lit::pos(self.cnf.num_vars as u32)
    }

    fn add_clause(&mut self, clause: &[Lit]) {
        assert!(
            clause.iter().all(|l| l.var() as usize <= self.cnf.num_vars),
            "未作成の変数を含む節"
        );
        self.cnf.clauses.push(clause.to_vec());
    }

    fn solve(&mut self, _assumptions: &[Lit]) -> SatResult {
        SatResult::Unknown
    }

    fn value(&self, _lit: Lit) -> Option<bool> {
        None
    }

    fn unsat_core(&self) -> Option<Vec<Lit>> {
        None
    }

    fn num_vars(&self) -> usize {
        self.cnf.num_vars
    }

    fn num_clauses(&self) -> usize {
        self.cnf.clauses.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cnf(clauses: &[&[i32]]) -> Cnf {
        let clauses: Vec<Vec<Lit>> = clauses
            .iter()
            .map(|c| c.iter().map(|&n| Lit::from_dimacs(n).unwrap()).collect())
            .collect();
        let num_vars = clauses.iter().flatten().map(|l| l.var()).max().unwrap_or(0) as usize;
        Cnf { num_vars, clauses }
    }

    #[test]
    fn bcp_finds_trivial_refutations() {
        assert_eq!(cnf(&[&[]]).bcp_refutation(), Some(vec![1]));
        assert_eq!(cnf(&[&[1], &[-1]]).bcp_refutation(), Some(vec![1, 2]));
        // 伝播の連鎖: 1、1→2、2→3、¬3
        assert_eq!(
            cnf(&[&[1], &[-1, 2], &[-2, 3], &[-3]]).bcp_refutation(),
            Some(vec![1, 4, 2, 3]) // 単位節を先に伝播し、最後の 3 番が矛盾
        );
        // 重複リテラル
        assert_eq!(
            cnf(&[&[1, 1], &[-1, 2, 2], &[-2]]).bcp_refutation(),
            Some(vec![1, 3, 2])
        );
    }

    #[test]
    fn bcp_gives_up_when_propagation_is_not_enough() {
        // 充足可能
        assert_eq!(cnf(&[&[1, 2], &[-1]]).bcp_refutation(), None);
        // 充足不能だが、単位伝播だけでは矛盾しない（2 変数の全パターン）
        let all = cnf(&[&[1, 2], &[1, -2], &[-1, 2], &[-1, -2]]);
        assert_eq!(all.bcp_refutation(), None);
        // 空の CNF
        assert_eq!(cnf(&[]).bcp_refutation(), None);
    }

    #[test]
    fn with_units_appends_assumptions_and_grows_the_variable_count() {
        let c = cnf(&[&[1, 2]]);
        let u = c.with_units(&[Lit::from_dimacs(-1).unwrap(), Lit::from_dimacs(5).unwrap()]);
        assert_eq!(u.num_vars, 5);
        assert_eq!(u.clauses.len(), 3);
        assert_eq!(u.clauses[1], vec![Lit::from_dimacs(-1).unwrap()]);
        assert_eq!(u.clauses[2], vec![Lit::from_dimacs(5).unwrap()]);
        // 元は変わらない。仮定がなければ同じ
        assert_eq!(c.clauses.len(), 1);
        assert_eq!(c.with_units(&[]).clauses, c.clauses);
        // 単位節にすると、assumption なしで矛盾が分かる
        let both = cnf(&[&[1]]).with_units(&[Lit::from_dimacs(-1).unwrap()]);
        assert_eq!(both.bcp_refutation(), Some(vec![1, 2]));
    }

    #[test]
    fn clause_recorder_records_and_never_solves() {
        let mut r = ClauseRecorder::new();
        assert_eq!(r.name(), "recorder");
        let caps = r.capabilities();
        assert!(!caps.incremental && !caps.assumptions && !caps.unsat_core && !caps.interrupt);
        let a = r.new_var();
        let b = r.new_var();
        assert_eq!((a.var(), b.var()), (1, 2));
        r.add_clause(&[a, !b]);
        r.add_clause(&[b]);
        assert_eq!((r.num_vars(), r.num_clauses()), (2, 2));
        assert_eq!(r.solve(&[]), SatResult::Unknown);
        assert_eq!(r.value(a), None);
        assert_eq!(r.unsat_core(), None);
        assert_eq!(r.cnf().clauses.len(), 2);
        let cnf = r.into_cnf();
        assert_eq!(cnf.to_dimacs(), "p cnf 2 2\n1 -2 0\n2 0\n");
    }

    #[test]
    #[should_panic(expected = "未作成の変数")]
    fn clause_recorder_rejects_unknown_variables() {
        let mut r = ClauseRecorder::new();
        r.add_clause(&[Lit::from_dimacs(1).unwrap()]);
    }

    #[test]
    fn dimacs_shape() {
        let c = cnf(&[&[1, -2], &[2]]);
        assert_eq!(c.to_dimacs(), "p cnf 2 2\n1 -2 0\n2 0\n");
        assert!(c.satisfied_by(&[true, true]));
        assert!(!c.satisfied_by(&[false, true]));
    }
}
