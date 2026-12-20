//! ログ・部分ログ・並行のログ・ITF・写像ファイルのファジング（`uso800 trace` の入口）。
//!
//! 回し方: `USO800_FUZZ_ITERS=20000 USO800_FUZZ_SEED=3 cargo test -p uso800-fuzz --release --test fuzz_log -- --nocapture`。

use uso800_fuzz::corpus::{json_seeds, regressions, uso_seeds, workspace_root};
use uso800_fuzz::jsonmut::make_json;
use uso800_fuzz::oracle::{check_log, save_finding};
use uso800_fuzz::rng::Rng;
use uso800_fuzz::{iters, seed};

fn order_spec() -> String {
    std::fs::read_to_string(workspace_root().join("examples/order.uso")).expect("order.uso")
}

/// 種の JSON そのものは、問題なく通る。
#[test]
fn json_seeds_pass_the_oracle() {
    let spec = order_spec();
    let seeds = json_seeds();
    assert!(seeds.len() >= 8, "JSON の種が少ない: {}", seeds.len());
    let mut bad = Vec::new();
    for (name, text) in &seeds {
        if name.ends_with(".map.json") {
            continue;
        }
        let itf = name.contains(".itf.");
        let map = if name == "order-quint.itf.json" {
            Some("order-quint.map.json")
        } else if name.starts_with("order-quint-run") {
            Some("order-quint-run.map.json")
        } else {
            None
        };
        let map_text = map.and_then(|m| seeds.iter().find(|(n, _)| n == m).map(|(_, t)| t.clone()));
        let p = check_log(&spec, text, map_text.as_deref(), itf);
        if !p.is_empty() {
            bad.push(format!("{name}: {p:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 過去に見つかった入力（`tests/fuzz_regressions/*.log.json`。仕様は `order.uso`）。
#[test]
fn log_regressions_stay_fixed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz_regressions");
    let spec = order_spec();
    let mut bad = Vec::new();
    for (name, bytes) in regressions(&dir, "json") {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let itf = name.contains(".itf.");
        let p = check_log(&spec, &text, None, itf);
        if !p.is_empty() {
            bad.push(format!("{name}: {p:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 深い鎖のある仕様にログを当てても、判定役がテストのスレッド（2 MiB）であふれない（B54。Round 70）。
/// 本物の `uso800 trace` は大きなスタックで動くので落ちない。判定役も同じにそろえる（F11 の `check_spec` と同じ直し）。
#[test]
fn deep_chain_spec_does_not_overflow_the_log_oracle() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz_regressions");
    let spec =
        std::fs::read_to_string(dir.join("chain_join_500_in_test_thread.uso")).expect("鎖の仕様");
    let log = r#"{"steps":[]}"#;
    let itf = r##"{"#meta":{},"vars":[],"states":[]}"##;
    let mut bad = check_log(&spec, log, None, false);
    bad.extend(check_log(&spec, itf, None, true));
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn mutated_logs_do_not_break_uso800() {
    let spec = order_spec();
    let other_specs = uso_seeds();
    let seeds = json_seeds();
    let logs: Vec<&(String, String)> = seeds
        .iter()
        .filter(|(n, _)| !n.ends_with(".map.json"))
        .collect();
    let maps: Vec<&(String, String)> = seeds
        .iter()
        .filter(|(n, _)| n.ends_with(".map.json"))
        .collect();
    let n = iters(300);
    let mut rng = Rng::new(seed(2));
    let mut found = Vec::new();
    let t0 = std::time::Instant::now();
    for i in 0..n {
        let (name, text) = *rng.pick(&logs);
        let log = if rng.one_in(10) {
            text.clone()
        } else {
            make_json(&mut rng, text)
        };
        let itf = name.contains(".itf.");
        let map_text = if itf {
            let (_, m) = *rng.pick(&maps);
            Some(if rng.one_in(2) {
                make_json(&mut rng, m)
            } else {
                m.clone()
            })
        } else {
            None
        };
        // ときどき別の仕様に対して（名前の食い違い・型の食い違い）
        let sp = if rng.one_in(6) {
            rng.pick(&other_specs).1.clone()
        } else {
            spec.clone()
        };
        let p = check_log(&sp, &log, map_text.as_deref(), itf);
        if !p.is_empty() {
            let ext = if itf { "itf.json" } else { "json" };
            let path = save_finding("log", ext, &log);
            let spec_path = save_finding("log-spec", "uso", &sp);
            eprintln!("見つけた [{i}] {p:?}");
            found.push(format!(
                "[{i}] 種 {name}: {p:?}\n  ログ: {path}\n  仕様: {spec_path}\n  写像: {}",
                map_text
                    .unwrap_or_default()
                    .chars()
                    .take(200)
                    .collect::<String>()
            ));
        }
    }
    eprintln!("fuzz_log: {n} 個を {:?} で", t0.elapsed());
    assert!(found.is_empty(), "{}", found.join("\n"));
}
