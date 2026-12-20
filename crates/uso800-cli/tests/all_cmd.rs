//! `uso800 check|run --all`（イシュー #23）の結合テスト。

use std::process::{Command, Output};

use serde_json::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) -> (Output, String) {
    let out = bin().args(args).output().unwrap();
    let s = String::from_utf8(out.stdout.clone()).unwrap();
    (out, s)
}

/// 実行時間などの毎回変わる値を落とす。MCP だけが足す欄も落とす。
fn normalize(v: &mut Value) {
    if let Some(o) = v.as_object_mut() {
        for k in ["result_id", "truncated", "omitted"] {
            o.remove(k);
        }
        if let Some(s) = o.get_mut("stats").and_then(Value::as_object_mut) {
            s.remove("solve_ms");
            s.remove("translate_ms");
        }
    }
}

fn all_json(file: &str, sub: &str) -> (Option<i32>, Value) {
    let (out, s) = run(&[sub, file, "--all", "--json"]);
    (out.status.code(), serde_json::from_str(&s).unwrap())
}

#[test]
fn all_collects_check_and_run_in_one_json() {
    let f = fixture("all_trivial.uso");
    for sub in ["check", "run"] {
        let (code, v) = all_json(&f, sub);
        assert_eq!(code, Some(0));
        let kinds: Vec<&str> = v["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["command"]["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["check", "run"], "{sub}");
        assert_eq!(v["summary"]["commands"], 2);
        assert_eq!(v["summary"]["check"]["ok"], 1);
        assert_eq!(v["summary"]["run"]["sat"], 1);
    }
}

#[test]
fn all_results_equal_single_cmd_runs() {
    let f = fixture("all_mixed.uso");
    let (_, v) = all_json(&f, "check");
    let results = v["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    for (i, r) in results.iter().enumerate() {
        let (_, s) = run(&["check", &f, "--cmd", &i.to_string(), "--json"]);
        let mut single: Value = serde_json::from_str(&s).unwrap();
        let mut r = r.clone();
        normalize(&mut single);
        normalize(&mut r);
        assert_eq!(single, r, "command {i}");
    }
}

#[test]
fn all_summary_and_exit_code_for_mixed_file() {
    let f = fixture("all_mixed.uso");
    let (code, v) = all_json(&f, "run");
    // 反例のある check と unsat の run があるので 1（単独の check・run と同じ規則）
    assert_eq!(code, Some(1));
    let s = &v["summary"];
    assert_eq!(s["commands"], 4);
    assert_eq!(s["check"]["total"], 2);
    assert_eq!(s["check"]["ok"], 1);
    assert_eq!(s["check"]["violation"], 1);
    assert_eq!(s["run"]["total"], 2);
    assert_eq!(s["run"]["sat"], 1);
    assert_eq!(s["run"]["unsat"], 1);
    assert_eq!(s["unsupported"], 0);
    assert_eq!(s["limit"], 0);
    let statuses: Vec<&str> = v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["ok", "violation", "sat", "unsat"]);
}

#[test]
fn all_exit_code_only_unsat_run() {
    let f = fixture("all_unsat_run.uso");
    let (code, v) = all_json(&f, "check");
    assert_eq!(code, Some(1));
    assert_eq!(v["summary"]["run"]["unsat"], 1);
    assert_eq!(v["summary"]["check"]["violation"], 0);
}

#[test]
fn all_text_has_summary_line() {
    let f = fixture("all_mixed.uso");
    let (out, s) = run(&["check", &f, "--all", "--plain"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(s.contains("# check Trivial"), "{s}");
    assert!(s.contains("# run"), "{s}");
    assert!(
        s.contains(
            "集計: コマンド 4 個（check 2: 反例なし 1・反例あり 1・デッドロック 0 / run 2: sat 1・unsat 1）"
        ),
        "{s}"
    );
}

#[test]
fn all_with_no_commands_is_empty_and_ok() {
    let f = fixture("all_no_commands.uso");
    let (code, v) = all_json(&f, "check");
    assert_eq!(code, Some(0));
    assert_eq!(v["results"].as_array().unwrap().len(), 0);
    assert_eq!(v["summary"]["commands"], 0);
}

#[test]
fn all_usage_errors() {
    let f = fixture("all_mixed.uso");
    for extra in [
        vec!["--cmd", "0"],
        vec!["--next", "2"],
        vec!["--fork", "0"],
        vec!["--new", "init"],
    ] {
        let mut args = vec!["check", f.as_str(), "--all"];
        args.extend(extra.iter());
        let (out, _) = run(&args);
        assert_eq!(out.status.code(), Some(64), "{extra:?}");
    }
    let (out, _) = run(&["test", &f, "--all"]);
    assert_eq!(out.status.code(), Some(64));
}

#[cfg(feature = "mcp")]
#[test]
fn all_results_equal_mcp_check_results() {
    use uso800_mcp::engine::{CheckArgs, Engine};
    for name in ["all_mixed.uso", "all_trivial.uso"] {
        let f = fixture(name);
        let (_, v) = all_json(&f, "check");
        let mcp = Engine::new().check(&CheckArgs {
            path: Some(f.clone()),
            ..Default::default()
        });
        let mcp = serde_json::to_value(&mcp).unwrap();
        let cli = v["results"].as_array().unwrap();
        let mcp = mcp["results"].as_array().unwrap();
        assert_eq!(cli.len(), mcp.len(), "{name}");
        for (i, (c, m)) in cli.iter().zip(mcp).enumerate() {
            let (mut c, mut m) = (c.clone(), m.clone());
            normalize(&mut c);
            normalize(&mut m);
            assert_eq!(c, m, "{name} command {i}");
        }
    }
}
