//! 鳩ノ巣原理 PHP(n+1, n) を解く時間を計る（ネイティブ）。
//! 実行: `cargo run --release -p uso800-sat --example php`

use std::time::Instant;
use uso800_sat::{BatSatBackend, Lit, SatBackend, SatResult};

#[allow(clippy::needless_range_loop)] // 添字が穴・鳩の番号そのものなので添字ループの方が読みやすい
fn main() {
    println!(
        "{:>2} {:>6} {:>8} {:>7} {:>10}",
        "n", "vars", "clauses", "result", "ms"
    );
    for n in 3..=8usize {
        let mut b = BatSatBackend::new();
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
        let t = Instant::now();
        let r = b.solve(&[]);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let r = match r {
            SatResult::Sat => "SAT",
            SatResult::Unsat => "UNSAT",
            SatResult::Unknown => "UNKNOWN",
        };
        println!(
            "{n:>2} {:>6} {:>8} {r:>7} {ms:>10.3}",
            b.num_vars(),
            b.num_clauses()
        );
    }
}
