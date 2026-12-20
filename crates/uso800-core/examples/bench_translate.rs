//! 開発用の道具: 仕様ごと・コマンドごとに、翻訳の時間・求解の時間・変数と節の数を測る。
//!
//! `scripts/bench-translate.mjs` が使う（配布物には入らない。cargo の example）。必ず `--release` で回す。
//!
//! ```sh
//! cargo run -q --release -p uso800-core --example bench_translate -- [--reps N] [--translate-only] spec.uso ...
//! ```
//!
//! 標準出力に 1 コマンド 1 行の JSON を出す。時間はマイクロ秒で、`reps` 回測った中央値。
//! 翻訳（`translate_us`）は `prepare_command`（型付きモデル → 回路）、求解（`solve_us`）は
//! CNF への変換・SAT・解の復元・自己検査まで。`nodes` は回路のノード数、`inputs` は入力（基本変数）の数。
//! 同じ仕様の前後の比較のため、答え（`status`）も出す。`--translate-only` は翻訳だけ測る（求解を省く。大きなスコープ用）。

use std::time::Instant;

use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn median(v: &mut [u128]) -> u128 {
    v.sort_unstable();
    v[v.len() / 2]
}

fn main() {
    let mut reps = 3usize;
    let mut translate_only = false;
    let mut files = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if a == "--reps" {
            reps = it.next().and_then(|s| s.parse().ok()).unwrap_or(3);
        } else if a == "--translate-only" {
            translate_only = true;
        } else {
            files.push(a);
        }
    }
    for f in files {
        let src = std::fs::read_to_string(&f).expect("読めません");
        let loaded = typeck::load(&f, &src);
        if loaded.has_errors() {
            eprintln!("{f}: 型検査のエラー");
            continue;
        }
        let Some(model) = loaded.model else {
            continue;
        };
        for i in 0..model.commands.len() {
            let mut tr = Vec::new();
            let mut so = Vec::new();
            let (mut vars, mut clauses, mut nodes, mut inputs) = (0, 0, 0, 0);
            let mut status = String::new();
            let p_before = uso800_core::sat::solver_stats().0;
            let mut p_one = 0;
            for _ in 0..reps {
                let t0 = Instant::now();
                let Some(p) = prepare_command(&model, i) else {
                    break;
                };
                tr.push(t0.elapsed().as_micros());
                if let Some(c) = p.circuit() {
                    nodes = c.num_nodes();
                    inputs = c.num_inputs();
                }
                if translate_only {
                    status = "-".to_string();
                    continue;
                }
                let t1 = Instant::now();
                let mut b = BatSatBackend::new();
                let o = p.solve(&mut b);
                so.push(t1.elapsed().as_micros());
                if p_one == 0 {
                    p_one = uso800_core::sat::solver_stats().0 - p_before;
                }
                vars = o.vars;
                clauses = o.clauses;
                status = match o.kind {
                    OutcomeKind::Sat(_) => "sat",
                    OutcomeKind::Unsat => "unsat",
                    OutcomeKind::Unknown => "unknown",
                    OutcomeKind::Unsupported(_) => "unsupported",
                    OutcomeKind::ResourceLimit(_) => "limit",
                    _ => "other",
                }
                .to_string();
            }
            if tr.is_empty() {
                continue;
            }
            if so.is_empty() {
                so.push(0);
            }
            println!(
                "{}",
                serde_json::json!({
                    "file": f, "cmd": i, "status": status,
                    "translate_us": median(&mut tr), "solve_us": median(&mut so),
                    "props": p_one, "vars": vars, "clauses": clauses, "nodes": nodes, "inputs": inputs,
                })
            );
        }
    }
    let (p, c) = uso800_core::sat::solver_stats();
    eprintln!("PROPS {p} CONFL {c}");
}
