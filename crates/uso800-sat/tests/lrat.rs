//! CaDiCaL の LRAT 出力のテスト（feature `cadical`）。
//! Lean の検査器に通すテストは uso800-cli の証明書テスト。ここでは証明の形だけを確かめる。
#![cfg(feature = "cadical")]

use std::path::PathBuf;

use uso800_sat::{ClauseRecorder, Cnf, Lit, SatBackend, SatResult, lrat_solve};

#[allow(clippy::needless_range_loop)] // 添字が穴・鳩の番号そのものなので添字ループの方が読みやすい
fn php(pigeons: usize, holes: usize) -> Cnf {
    let mut r = ClauseRecorder::new();
    let x: Vec<Vec<Lit>> = (0..pigeons)
        .map(|_| (0..holes).map(|_| r.new_var()).collect())
        .collect();
    for p in &x {
        r.add_clause(p);
    }
    for h in 0..holes {
        for p in 0..pigeons {
            for q in p + 1..pigeons {
                r.add_clause(&[!x[p][h], !x[q][h]]);
            }
        }
    }
    r.into_cnf()
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-sat-lrat-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

/// DIMACS を書いて、CaDiCaL に LRAT を出させる。返すのは（結果、LRAT のパス）。
fn prove(cnf: &Cnf, stem: &str) -> (Result<SatResult, String>, PathBuf) {
    let (c, l) = (tmp(&format!("{stem}.cnf")), tmp(&format!("{stem}.lrat")));
    std::fs::write(&c, cnf.to_dimacs()).unwrap();
    (lrat_solve(&c, &l), l)
}

#[test]
fn unsat_writes_an_lrat_proof_ending_in_the_empty_clause() {
    let cnf = php(5, 4);
    let (res, path) = prove(&cnf, "php54");
    assert_eq!(res, Ok(SatResult::Unsat));
    let text = std::fs::read_to_string(&path).unwrap();
    let last = text.lines().last().expect("証明が空");
    // 最後の行は空節の追加（`<id> 0 <ヒント> 0`）
    let toks: Vec<&str> = last.split_whitespace().collect();
    assert_eq!(toks[1], "0", "最後が空節ではない: {last}");
    assert_eq!(*toks.last().unwrap(), "0");
    // 新しい節の番号は、元の節の数（1〜C を元の節に取ってある）より大きい
    let id: usize = toks[0].parse().unwrap();
    assert!(id > cnf.clauses.len(), "{last}");
}

#[test]
fn sat_reports_sat() {
    let (res, _) = prove(&php(4, 4), "php44");
    assert_eq!(res, Ok(SatResult::Sat));
}

#[test]
fn units_make_unsat() {
    // (a | b) と、assumption ¬a, ¬b を単位節にした CNF
    let mut r = ClauseRecorder::new();
    let a = r.new_var();
    let b = r.new_var();
    r.add_clause(&[a, b]);
    let cnf = r.into_cnf().with_units(&[!a, !b]);
    assert_eq!(cnf.clauses.len(), 3);
    let dimacs = cnf.to_dimacs();
    assert!(dimacs.starts_with("p cnf 2 3\n"));
    assert!(dimacs.contains("-1 0\n"));
    let (res, _) = prove(&cnf, "units");
    assert_eq!(res, Ok(SatResult::Unsat));
}

#[test]
fn recorder_matches_a_real_solver_view() {
    let cnf = php(3, 3);
    assert_eq!(cnf.num_vars, 9);
    assert!(cnf.satisfied_by(&[true, false, false, false, true, false, false, false, true]));
    assert!(!cnf.satisfied_by(&[false; 9]));
}

#[test]
fn missing_files_are_errors_not_panics() {
    let r = lrat_solve(&tmp("nonexistent.cnf"), &tmp("x.lrat"));
    assert!(r.is_err(), "{r:?}");
}

#[test]
fn trivially_unsat_cnf_gets_no_proof_from_cadical() {
    // 空節を含む CNF。CaDiCaL は証明に何も書かない（uso800 側で単位伝播の反駁を補う）
    let mut r = ClauseRecorder::new();
    r.new_var();
    r.add_clause(&[]);
    let cnf = r.into_cnf();
    let (res, path) = prove(&cnf, "empty-clause");
    assert_eq!(res, Ok(SatResult::Unsat));
    assert_eq!(std::fs::read_to_string(path).unwrap().trim(), "");
}
