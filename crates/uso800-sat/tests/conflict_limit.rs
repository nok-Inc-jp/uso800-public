//! 衝突の数の上限（Round 45）。時間と違って決定的: 同じ問題は、機械の速さや時間の上限にかかわらず、
//! 同じ上限で同じ結果（`Unknown` か決着）になる。

use uso800_sat::{
    Lit, SatBackend, SatResult, active_conflict_limit, set_conflict_limit, set_time_limit,
};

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

fn hard_stops_and_small_answers<B: SatBackend + Default>() {
    // 難しい問題は、上限で `Unknown`（何回やっても同じ）
    for _ in 0..3 {
        let mut b = B::default();
        php(&mut b, 11);
        let _g = set_conflict_limit(Some(300));
        assert_eq!(b.solve(&[]), SatResult::Unknown);
    }
    // 時間の上限が付いていても（遅い機械・速い機械を真似る）、衝突の上限での結果は変わらない
    for secs in [0.001, 3600.0] {
        let mut b = B::default();
        php(&mut b, 11);
        let _t = set_time_limit(Some(secs));
        let _g = set_conflict_limit(Some(300));
        let r = b.solve(&[]);
        if secs > 1.0 {
            assert_eq!(r, SatResult::Unknown);
        } else {
            // どちらで止まっても、決着はしない
            assert_ne!(r, SatResult::Sat);
        }
    }
    // 小さい問題は、上限があっても決着する
    let mut b = B::default();
    php(&mut b, 4);
    let _g = set_conflict_limit(Some(10_000));
    assert_eq!(b.solve(&[]), SatResult::Unsat);
}

#[test]
fn batsat_conflict_limit() {
    hard_stops_and_small_answers::<uso800_sat::BatSatBackend>();
}

#[cfg(feature = "cadical")]
#[test]
fn cadical_conflict_limit() {
    hard_stops_and_small_answers::<uso800_sat::CadicalBackend>();
}

#[test]
fn guard_restores_the_previous_limit() {
    assert_eq!(active_conflict_limit(), None);
    {
        let _a = set_conflict_limit(Some(5));
        assert_eq!(active_conflict_limit(), Some(5));
        {
            let _b = set_conflict_limit(Some(7));
            assert_eq!(active_conflict_limit(), Some(7));
        }
        assert_eq!(active_conflict_limit(), Some(5));
    }
    assert_eq!(active_conflict_limit(), None);
}

#[test]
fn limit_is_counted_per_solve() {
    // 上限は求解 1 回ごとに数え直す（前の求解の衝突を持ち越さない）
    let mut b = uso800_sat::BatSatBackend::new();
    php(&mut b, 5);
    let _g = set_conflict_limit(Some(1_000_000));
    for _ in 0..3 {
        assert_eq!(b.solve(&[]), SatResult::Unsat);
    }
}
