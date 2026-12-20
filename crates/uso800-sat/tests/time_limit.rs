//! 時間の上限（Round 24）。上限なしでは結果が変わらず、上限ありでは難しい問題が `Unknown` で戻る。

use std::time::{Duration, Instant};
use uso800_sat::{Lit, SatBackend, SatResult, set_time_limit, time_limit_secs};

/// 鳩ノ巣原理 PHP(n+1, n)（充足不能で、n が大きいと難しい）。
#[allow(clippy::needless_range_loop)]
fn php<B: SatBackend>(b: &mut B, n: usize) {
    let x: Vec<Vec<Lit>> = (0..=n)
        .map(|_| (0..n).map(|_| b.new_var()).collect())
        .collect();
    for p in &x {
        b.add_clause(p);
    }
    for h in 0..n {
        for p in 0..=n {
            for q in p + 1..=n {
                b.add_clause(&[!x[p][h], !x[q][h]]);
            }
        }
    }
}

fn hard_returns_unknown<B: SatBackend>(mut b: B) {
    php(&mut b, 12);
    let _g = set_time_limit(Some(0.2));
    let t = Instant::now();
    let r = b.solve(&[]);
    assert_eq!(r, SatResult::Unknown);
    assert!(
        t.elapsed() < Duration::from_secs(10),
        "上限から大きく遅れた: {:?}",
        t.elapsed()
    );
}

fn small_unaffected<B: SatBackend>(mut b: B) {
    php(&mut b, 4);
    // 上限なし
    assert_eq!(b.solve(&[]), SatResult::Unsat);
    // 十分に長い上限があっても同じ答え
    let _g = set_time_limit(Some(60.0));
    assert_eq!(b.solve(&[]), SatResult::Unsat);
    assert_eq!(time_limit_secs(), Some(60.0));
}

#[test]
fn batsat_hard_times_out() {
    hard_returns_unknown(uso800_sat::BatSatBackend::new());
}

#[test]
fn batsat_small_still_answers() {
    small_unaffected(uso800_sat::BatSatBackend::new());
}

#[test]
fn batsat_limit_can_be_removed_again() {
    let mut b = uso800_sat::BatSatBackend::new();
    let x = b.new_var();
    b.add_clause(&[x]);
    {
        let _g = set_time_limit(Some(60.0));
        assert_eq!(b.solve(&[]), SatResult::Sat);
    }
    assert_eq!(time_limit_secs(), None);
    assert_eq!(b.solve(&[]), SatResult::Sat);
}

#[test]
fn guard_restores_previous_limit() {
    assert_eq!(time_limit_secs(), None);
    let g1 = set_time_limit(Some(5.0));
    {
        let _g2 = set_time_limit(None);
        assert_eq!(time_limit_secs(), None);
    }
    assert_eq!(time_limit_secs(), Some(5.0));
    drop(g1);
    assert_eq!(time_limit_secs(), None);
}

#[cfg(feature = "cadical")]
#[test]
fn cadical_hard_times_out() {
    hard_returns_unknown(uso800_sat::CadicalBackend::new());
}

#[cfg(feature = "cadical")]
#[test]
fn cadical_small_still_answers() {
    small_unaffected(uso800_sat::CadicalBackend::new());
}
