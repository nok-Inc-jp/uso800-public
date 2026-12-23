//! Round 25: `trace --next M`（部分ログの埋め方の列挙）と、`trace`・`simulate`・`testgen`・`enabled` の `--timeout`。
//! 仕様は `docs/spec/conformance.md` 8.9 と `docs/spec/mcp-cli.md` 14 章。

use std::process::{Command, Output};
use std::time::{Duration, Instant};

use serde_json::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn run(args: &[&str]) -> (Output, String, String) {
    let out = bin().args(args).output().unwrap();
    let o = String::from_utf8_lossy(&out.stdout).into_owned();
    let e = String::from_utf8_lossy(&out.stderr).into_owned();
    (out, o, e)
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn json(o: &str) -> Value {
    serde_json::from_str(o).unwrap_or_else(|e| panic!("{e}: {o}"))
}

// ---- trace --next ----

#[test]
fn next_lists_every_completion_and_says_it_is_exhausted() {
    let (out, o, _) = run(&[
        "trace",
        &example("order.uso"),
        &example("conformance/order-partial-ok.json"),
        "--next",
        "5",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{o}");
    let v = json(&o);
    assert_eq!(v["status"], "conforms");
    let c = &v["result"]["partial"]["completions"];
    assert_eq!(c["requested"], 5);
    assert_eq!(c["found"], 2);
    assert_eq!(c["exhausted"], true);
    assert!(c.get("timed_out").is_none(), "{c}");
    assert_eq!(c["list"].as_array().unwrap().len(), 2);
    // 1 つ目は、これまでの `completion` と同じ
    assert_eq!(
        c["list"][0]["log"],
        v["result"]["partial"]["completion"]["log"]
    );
    // 埋め方のログは、そのまま trace に渡すと評価器だけで conforms
    let dir = std::env::temp_dir().join(format!("uso800-next-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, item) in c["list"].as_array().unwrap().iter().enumerate() {
        let p = dir.join(format!("c{i}.json"));
        std::fs::write(&p, item["log"].to_string()).unwrap();
        let (out, o2, _) = run(&[
            "trace",
            &example("order.uso"),
            p.to_str().unwrap(),
            "--json",
        ]);
        assert_eq!(out.status.code(), Some(0), "{o2}");
        let w = json(&o2);
        assert_eq!(w["status"], "conforms");
        assert_eq!(w["tool"]["solver"], "none");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn next_one_says_whether_more_exist() {
    let (out, o, _) = run(&[
        "trace",
        &example("order.uso"),
        &example("conformance/order-partial-ok.json"),
        "--next=1",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{o}");
    let c = &json(&o)["result"]["partial"]["completions"];
    assert_eq!(c["found"], 1);
    assert_eq!(c["exhausted"], false);
}

#[test]
fn next_text_output_shows_each_completion() {
    let (out, o, _) = run(&[
        "trace",
        &example("order.uso"),
        &example("conformance/order-partial-ok.json"),
        "--next",
        "5",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(0), "{o}");
    assert!(o.contains("2 通り見つけました（これで全部です）"), "{o}");
    assert!(o.contains("埋め方 1/2:"), "{o}");
    assert!(o.contains("埋め方 2/2:"), "{o}");
}

#[test]
fn without_next_the_output_is_unchanged() {
    let args = [
        "trace",
        &example("order.uso"),
        &example("conformance/order-partial-ok.json"),
    ];
    let (_, plain, _) = run(&[args[0], args[1], args[2], "--json"]);
    let v = json(&plain);
    assert!(v["result"]["partial"].get("completions").is_none(), "{v}");
    // 時間の上限を長くつけても、結果は同じ（実行時間の欄はない）
    let (_, limited, _) = run(&[args[0], args[1], args[2], "--json", "--timeout", "60"]);
    assert_eq!(v, json(&limited));
    // テキスト表示にも「埋め方 1/」は出ない
    let (_, text, _) = run(&[args[0], args[1], args[2], "--plain"]);
    assert!(!text.contains("埋め方 1/"), "{text}");
}

#[test]
fn next_on_diverging_and_known_logs_changes_nothing() {
    for log in [
        "conformance/order-partial-bad.json",
        "conformance/order-ok.json",
    ] {
        let (o1, a, _) = run(&["trace", &example("order.uso"), &example(log), "--json"]);
        let (o2, b, _) = run(&[
            "trace",
            &example("order.uso"),
            &example(log),
            "--json",
            "--next",
            "5",
        ]);
        assert_eq!(o1.status.code(), o2.status.code(), "{log}");
        assert_eq!(json(&a), json(&b), "{log}");
    }
}

#[test]
fn bad_next_values_are_usage_errors() {
    for bad in ["0", "-1", "abc", "101", ""] {
        let (out, _, e) = run(&[
            "trace",
            &example("order.uso"),
            &example("conformance/order-partial-ok.json"),
            "--next",
            bad,
        ]);
        assert_eq!(out.status.code(), Some(64), "{bad}: {e}");
        assert!(e.contains("--next"), "{bad}: {e}");
    }
}

// ---- --timeout ----

#[test]
fn trace_with_a_hard_partial_log_times_out_and_is_not_decided() {
    let t = Instant::now();
    let (out, o, _) = run(&[
        "trace",
        &fixture("hard_partial.uso"),
        &fixture("hard_partial.json"),
        "--timeout",
        "0.5",
        "--json",
    ]);
    assert!(t.elapsed() < Duration::from_secs(30), "{:?}", t.elapsed());
    assert_eq!(out.status.code(), Some(3), "{o}");
    let v = json(&o);
    // ずれなしとも、ずれありとも言わない
    assert_eq!(v["status"], "timeout");
    assert!(v["result"].is_null(), "{v}");
    let d = &v["diagnostics"][0];
    assert_eq!(d["code"], "E0902");
    assert_eq!(d["severity"], "error");
    assert!(d["message"].as_str().unwrap().contains("0.5 秒"), "{d}");
    assert!(d["message_en"].as_str().unwrap().contains("0.5 s"), "{d}");
    // どこまで調べようとしていたか
    assert_eq!(v["bounds"]["scopes"]["N"], 17);
    assert_eq!(v["bounds"]["steps"], 1);
    assert_eq!(v["bounds"]["complete"], false);
}

#[test]
fn trace_timeout_text_output() {
    let (out, o, _) = run(&[
        "trace",
        &fixture("hard_partial.uso"),
        &fixture("hard_partial.json"),
        "--timeout=0.5",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}");
    assert!(o.contains("タイムアウト"), "{o}");
    assert!(o.contains("E0902"), "{o}");
    assert!(!o.contains("適合"), "{o}");
}

#[test]
fn next_that_times_out_is_not_reported_as_exhausted() {
    // 最初の埋め方はすぐ見つかる（並列でテストを回しても間に合うよう、上限は長めの 5 秒）。「ほかにない」ことの証明が重い
    let t = Instant::now();
    let (out, o, _) = run(&[
        "trace",
        &fixture("hard_next.uso"),
        &fixture("hard_next.json"),
        "--next",
        "5",
        "--timeout",
        "5",
        "--json",
    ]);
    assert!(t.elapsed() < Duration::from_secs(30), "{:?}", t.elapsed());
    // 埋め方が 1 つは見つかっているので、判定は conforms（終了コード 0）。時間切れは別の印で知らせる
    assert_eq!(out.status.code(), Some(0), "{o}");
    let v = json(&o);
    assert_eq!(v["status"], "conforms", "{v}");
    let c = &v["result"]["partial"]["completions"];
    assert_eq!(c["found"], 1, "{c}");
    assert_eq!(c["exhausted"], false, "{c}");
    assert_eq!(c["timed_out"], true, "{c}");
    // 「1 通りに決まる」とも言わない（調べきれていない）
    assert!(
        v["result"]["partial"]["completion"]["unique"].is_null(),
        "{v}"
    );
    let d = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "E0902")
        .unwrap_or_else(|| panic!("E0902 がない: {v}"));
    assert_eq!(d["severity"], "warning");
    // 見つけた埋め方は有効（評価器だけで conforms）
    let dir = std::env::temp_dir().join(format!("uso800-next-to-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("c.json");
    std::fs::write(&p, c["list"][0]["log"].to_string()).unwrap();
    let (out, o2, _) = run(&[
        "trace",
        &fixture("hard_next.uso"),
        p.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{o2}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn next_timeout_text_says_it_stopped() {
    let (out, o, _) = run(&[
        "trace",
        &fixture("hard_next.uso"),
        &fixture("hard_next.json"),
        "--next",
        "5",
        "--timeout",
        "5",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(0), "{o}");
    assert!(o.contains("時間の上限"), "{o}");
    assert!(!o.contains("これで全部です"), "{o}");
}

#[test]
fn simulate_times_out() {
    let (out, o, _) = run(&[
        "simulate",
        &fixture("hard_machine.uso"),
        "--scope",
        "17",
        "--timeout",
        "0.5",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}");
    let v = json(&o);
    assert_eq!(v["status"], "timeout");
    assert_eq!(
        v["diagnostics"].as_array().unwrap().last().unwrap()["code"],
        "E0902"
    );
    assert_eq!(v["bounds"]["complete"], false);
}

#[test]
fn testgen_times_out_when_no_case_can_be_made() {
    let (out, o, _) = run(&[
        "testgen",
        &fixture("hard_machine.uso"),
        "--scope",
        "17",
        "--timeout",
        "0.5",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}");
    let v = json(&o);
    assert_eq!(v["status"], "timeout");
    assert_eq!(v["cases"].as_array().unwrap().len(), 0);
    assert_eq!(
        v["diagnostics"].as_array().unwrap().last().unwrap()["code"],
        "E0902"
    );
    assert_eq!(v["bounds"]["exhausted"], false);
}

#[test]
fn testgen_marks_a_partial_enumeration_as_timed_out() {
    // accept と `Inj` だけを破る reject はすぐ見つかるが、`Small` だけを破る reject は鳩の巣で解けない
    // （時間ではなく問題の難しさで、途中の時間切れを作る。`hard_reject.uso` の説明）。
    // `--bits 5` は、既定の幅では `#P` が収まらないため（bugs.md の B9 の回帰も兼ねる）
    let (out, o, _) = run(&[
        "testgen",
        &fixture("hard_reject.uso"),
        "--scope",
        "12",
        "--bits",
        "5",
        "--timeout",
        "5",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{o}");
    let v = json(&o);
    assert_eq!(v["status"], "ok");
    assert_eq!(v["bounds"]["timed_out"], true, "{v}");
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0902" && d["severity"] == "warning"),
        "{v}"
    );
    // 「ない」とは言わず、時間切れと書いて飛ばす
    let skipped = v["skipped"].as_array().unwrap();
    assert!(!skipped.is_empty(), "{v}");
    assert!(
        skipped[0]["reason"]
            .as_str()
            .unwrap()
            .contains("時間の上限")
    );
    // 見つけたケースのログには、既定と違う整数の幅が書いてある（読み直すと同じ幅で調べる）
    let cases = v["cases"].as_array().unwrap();
    assert!(cases.iter().any(|c| c["expect"] == "accept"), "{v}");
    assert!(cases.iter().all(|c| c["bits"] == 5), "{v}");
}

#[test]
fn enabled_times_out_for_both_sources_of_the_state() {
    for args in [
        vec![
            "enabled".to_string(),
            fixture("hard_machine.uso"),
            "--log".to_string(),
            fixture("hard_machine.json"),
            "--timeout".to_string(),
            "0.5".to_string(),
            "--json".to_string(),
        ],
        vec![
            "enabled".to_string(),
            fixture("hard_machine.uso"),
            "--cmd".to_string(),
            "0".to_string(),
            "--timeout=0.5".to_string(),
            "--json".to_string(),
        ],
    ] {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let (out, o, e) = run(&a);
        assert_eq!(out.status.code(), Some(3), "{o}{e}");
        let v = json(&o);
        assert_eq!(v["status"], "timeout", "{v}");
        assert_eq!(v["diagnostics"][0]["code"], "E0902");
    }
    // テキスト表示では標準エラーに出る
    let (out, _, e) = run(&[
        "enabled",
        &fixture("hard_machine.uso"),
        "--cmd",
        "0",
        "--timeout",
        "0.5",
    ]);
    assert_eq!(out.status.code(), Some(3));
    assert!(e.contains("E0902"), "{e}");
}

#[test]
fn bad_timeout_values_are_usage_errors_on_every_command() {
    let spec = example("order.uso");
    let log = example("conformance/order-ok.json");
    for bad in ["0", "-1", "abc", "inf", "nan"] {
        for cmd in [
            vec!["trace", &spec, &log],
            vec!["simulate", &spec],
            vec!["testgen", &spec],
            vec!["enabled", &spec, "--log", &log],
        ] {
            let mut args = cmd.clone();
            args.push("--timeout");
            args.push(bad);
            let (out, _, e) = run(&args);
            assert_eq!(out.status.code(), Some(64), "{cmd:?} {bad}: {e}");
            assert!(e.contains("--timeout"), "{cmd:?} {bad}: {e}");
        }
    }
    // 値がない
    for cmd in ["simulate", "testgen"] {
        let (out, _, e) = run(&[cmd, &spec, "--timeout"]);
        assert_eq!(out.status.code(), Some(64), "{cmd}: {e}");
    }
    let (out, _, e) = run(&["trace", &spec, &log, "--timeout"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
}

#[test]
fn a_long_timeout_changes_nothing_for_the_other_commands() {
    let spec = example("order.uso");
    let strip = |s: &str| {
        let mut v = json(s);
        fn drop_ms(v: &mut Value) {
            match v {
                Value::Object(m) => {
                    m.remove("translate_ms");
                    m.remove("solve_ms");
                    m.values_mut().for_each(drop_ms);
                }
                Value::Array(a) => a.iter_mut().for_each(drop_ms),
                _ => {}
            }
        }
        drop_ms(&mut v);
        v
    };
    for cmd in [
        vec!["testgen", &spec, "--json"],
        vec!["simulate", &spec, "--json"],
    ] {
        let (_, a, _) = run(&cmd);
        let mut c2 = cmd.clone();
        c2.extend(["--timeout", "60"]);
        let (_, b, _) = run(&c2);
        assert_eq!(strip(&a), strip(&b), "{cmd:?}");
    }
}

// ---- 探索（--new・--fork）と --next が、時間切れを「尽きた」と言わない ----

#[test]
fn explore_that_times_out_looking_for_the_anchor_is_not_exhaustion() {
    // 元にする解を探す途中で時間切れ。解がない（E0013）でも、別の解がない（exhausted）でもない
    let t = Instant::now();
    let (out, o, e) = run(&[
        "run",
        &fixture("hard_ramsey.uso"),
        "--new",
        "config",
        "--timeout",
        "0.5",
        "--json",
    ]);
    assert!(t.elapsed() < Duration::from_secs(30), "{:?}", t.elapsed());
    assert_eq!(out.status.code(), Some(3), "{o}{e}");
    let v = json(&o);
    assert_eq!(v["status"], "timeout", "{v}");
    assert_eq!(v["explore"]["found"], 0);
    assert_eq!(v["explore"]["exhausted"], false);
    assert_eq!(v["explore"]["timed_out"], true);
    assert_eq!(
        v["diagnostics"].as_array().unwrap().last().unwrap()["code"],
        "E0902"
    );
    // テキスト表示も「もう別のインスタンスはありませんでした」とは言わない
    let (out, o, _) = run(&[
        "run",
        &fixture("hard_ramsey.uso"),
        "--new",
        "config",
        "--timeout",
        "0.5",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}");
    assert!(o.contains("時間の上限"), "{o}");
    assert!(!o.contains("別のインスタンスはありません"), "{o}");
    assert!(!o.contains("ほかにありません"), "{o}");
}

#[test]
fn next_without_a_timeout_has_no_timed_out_key() {
    let (out, o, _) = run(&["check", &example("perm.uso"), "--next", "2", "--json"]);
    assert!(out.status.code().is_some_and(|c| c <= 1), "{o}");
    assert!(!o.contains("timed_out"), "{o}");
    let (_, o2, _) = run(&[
        "check",
        &example("perm.uso"),
        "--next",
        "2",
        "--timeout",
        "60",
        "--json",
    ]);
    assert!(!o2.contains("timed_out"), "{o2}");
}
