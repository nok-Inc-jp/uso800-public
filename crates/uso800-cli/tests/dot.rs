//! `uso800 dot` の結合テスト（perm の反例と order のトレースから DOT を作る）。

use std::io::Write;
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// `uso800 check|run <file> --cmd N --json` の標準出力。
fn result_json(sub: &str, file: &str, cmd: &str) -> String {
    let out = bin()
        .args([sub, &example(file), "--cmd", cmd, "--json"])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

fn dot_stdin(json: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let mut child = bin()
        .arg("dot")
        .arg("-")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(json.as_bytes()).ok(); // 使い方の誤りでは、入力を読まずに終わるので、書き込みの失敗は無視する
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn dot_of_perm_counterexample() {
    let json = result_json("check", "perm.uso", "0");
    let (code, out, err) = dot_stdin(&json, &[]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.starts_with("digraph uso800 {"), "{out}");
    assert!(out.trim_end().ends_with('}'));
    // 原子と辺
    assert!(out.contains("\"Role$0\" ["), "{out}");
    assert!(out.contains("\"Staff$0\" ["), "{out}");
    assert!(
        out.contains("-> \"") && out.contains("[label=\"roles\""),
        "{out}"
    );
    assert!(out.contains("check StaffCannotReadSecret (violation)"));
}

#[test]
fn dot_of_order_trace_by_state() {
    let json = result_json("run", "order.uso", "3");
    let (code, s0, err) = dot_stdin(&json, &["--state", "0"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(s0.starts_with("digraph"));
    assert!(
        s0.contains("\"Order$0\" -> \"Status$Unpaid\" [label=\"status\"]"),
        "{s0}"
    );
    assert!(!s0.contains("penwidth"), "状態 0 には変化の強調がない");
    let (code, s1, _) = dot_stdin(&json, &["--state=1"]);
    assert_eq!(code, Some(0));
    // pay のあとは Paid になり、その辺が強調される。Unpaid の辺は消える
    assert!(
        s1.contains("\"Order$0\" -> \"Status$Paid\" [label=\"status\", color="),
        "{s1}"
    );
    assert!(!s1.contains("-> \"Status$Unpaid\""), "{s1}");
    assert!(s1.contains("after pay"));
    let (code, _, err) = dot_stdin(&json, &["--state", "9"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("--state 9"), "{err}");
}

#[test]
fn dot_picks_from_array_by_index() {
    let out = bin()
        .args(["check", &example("order.uso"), "--json"])
        .output()
        .unwrap();
    let json = String::from_utf8(out.stdout).unwrap();
    assert!(json.trim_start().starts_with('['));
    // 0 番目は ok（反例なし）なので図にできない。1 番目は反例
    let (code, _, err) = dot_stdin(&json, &["--index", "0"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("図にできるインスタンスがありません"), "{err}");
    let (code, out, _) = dot_stdin(&json, &["--index", "1"]);
    assert_eq!(code, Some(0));
    assert!(out.starts_with("digraph"));
}

#[test]
fn dot_reads_a_file() {
    let json = result_json("check", "perm.uso", "0");
    let path = std::env::temp_dir().join(format!("uso800-dot-test-{}.json", std::process::id()));
    std::fs::write(&path, json).unwrap();
    let out = bin().arg("dot").arg(&path).output().unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(out.status.code(), Some(0));
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .starts_with("digraph")
    );
}

// ---------- Round 17: テーマと射影 ----------

use std::collections::BTreeSet;

fn tmp(name: &str, body: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("uso800-dot-{}-{name}", std::process::id()));
    std::fs::write(&p, body).unwrap();
    p
}

/// 3 項の関係（`status: Status -> Time`）を持つ仕様の例を解かせた結果 JSON。
fn timed_json() -> String {
    let spec = tmp(
        "timed.uso",
        "sig Time {}\nenum Status { Open, Paid }\nsig Order { status: set Status -> Time }\n\
         run { all o: Order | some o.status } for exactly 2 Order, exactly 2 Time\n",
    );
    let out = bin()
        .args(["run", spec.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    std::fs::remove_file(&spec).ok();
    String::from_utf8(out.stdout).unwrap()
}

/// DOT から `"a" -> "b" [label="L"...]` の (a, b) を集める。
fn edges(dot: &str, label: &str) -> BTreeSet<(String, String)> {
    let pat = format!("[label=\"{label}\"");
    dot.lines()
        .filter(|l| l.contains(&pat) && l.contains("->"))
        .map(|l| {
            let mut it = l.trim().split('"');
            it.next();
            let a = it.next().unwrap().to_string();
            it.next();
            let b = it.next().unwrap().to_string();
            (a, b)
        })
        .collect()
}

/// 結果 JSON の関係 `name` のタプル（原子の id の並び）。
fn tuples_of(json: &str, name: &str) -> Vec<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap();
    let rels = &v["result"]["instance"]["relations"];
    rels.as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .map(|r| {
            r["tuples"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| {
                    t.as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_str().unwrap().to_string())
                        .collect()
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn projection_matches_its_definition_on_a_real_result() {
    let json = timed_json();
    let status = tuples_of(&json, "status");
    assert!(!status.is_empty(), "{json}");
    let mut covered = BTreeSet::new();
    for (t, label) in [("Time$0", "T0"), ("Time$1", "T1")] {
        let (code, out, err) = dot_stdin(&json, &["--project", &format!("Time={t}")]);
        assert_eq!(code, Some(0), "{err}");
        // 定義どおり: その原子を含むタプルから、その列（3 列目）を除いたもの
        let want: BTreeSet<(String, String)> = status
            .iter()
            .filter(|x| x.iter().any(|a| a == t))
            .map(|x| (x[0].clone(), x[1].clone()))
            .collect();
        assert_eq!(edges(&out, "status"), want, "{t}\n{out}");
        assert!(
            !out.contains("\"Time$"),
            "射影した sig の原子は図に出ない: {out}"
        );
        assert!(out.contains(&format!("[Time = {label}]")), "{out}");
        covered.extend(want);
    }
    // 2 つの時刻の射影を合わせると、元のタプルの (持ち主, 値) をすべて覆う
    let all: BTreeSet<(String, String)> = status
        .iter()
        .map(|x| (x[0].clone(), x[1].clone()))
        .collect();
    assert_eq!(covered, all);
    // 原子を指定しなければ、原子ごとに 1 つずつ図が出る
    let (_, both, _) = dot_stdin(&json, &["--project", "Time"]);
    assert_eq!(both.matches("digraph uso800 {").count(), 2, "{both}");
}

#[test]
fn projection_on_a_trace_state() {
    // order.uso のトレース: var sig の Order の 1 つに射影すると、その注文のタプルだけが残る
    let json = result_json("run", "order.uso", "3");
    let (code, all, _) = dot_stdin(&json, &["--state", "1"]);
    assert_eq!(code, Some(0));
    let (code, out, err) = dot_stdin(&json, &["--state", "1", "--project", "Order=O0"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(
        !out.contains("\"Order$0\" ["),
        "射影した原子は図に出ない: {out}"
    );
    assert!(out.contains("[Order = O0]"), "{out}");
    // status（Order -> Status）は、O0 を含むタプルから Order の列を除いた 1 項 (Status) になり、ノードの印になる
    assert!(all.contains("penwidth=2.5"), "{all}");
    assert!(out.contains("Paid"), "{out}");
    assert!(!out.contains("\"Order$0\" -> "), "{out}");
}

#[test]
fn theme_file_changes_the_figure_and_bad_theme_is_rejected() {
    let json = result_json("check", "perm.uso", "0");
    let theme = tmp(
        "theme.json",
        r##"{"sigs":{"Perm":{"hide":true},"Role":{"color":"#0b3d91","shape":"ellipse","name":"ロール"}},
            "fields":{"roles":{"color":"c1","style":"dashed","name":"持つロール"}}}"##,
    );
    let (code, out, err) = dot_stdin(&json, &["--theme", theme.to_str().unwrap()]);
    std::fs::remove_file(&theme).ok();
    assert_eq!(code, Some(0), "{err}");
    assert!(!out.contains("\"Perm$"), "隠した sig の原子は出ない: {out}");
    assert!(
        !out.contains("[label=\"grants\""),
        "隠した原子への辺も出ない: {out}"
    );
    assert!(
        out.contains("fillcolor=\"#0b3d91\"") && out.contains("shape=ellipse"),
        "{out}"
    );
    assert!(out.contains("ロール"), "{out}");
    assert!(
        out.contains("label=\"持つロール\"") && out.contains("style=dashed"),
        "{out}"
    );
    // 暗い色の上は白い字
    assert!(out.contains("fontcolor=\"#ffffff\""), "{out}");

    let bad = tmp(
        "bad.json",
        r#"{"sigs":{"A":{"color":"red","shape":"star"}}}"#,
    );
    let (code, _, err) = dot_stdin(&json, &["--theme", bad.to_str().unwrap()]);
    std::fs::remove_file(&bad).ok();
    assert_eq!(code, Some(2), "{err}");
    assert!(
        err.contains("sigs.A.color") && err.contains("sigs.A.shape"),
        "{err}"
    );
    let (code, _, err) = dot_stdin(&json, &["--theme", "/nonexistent/theme.json"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("テーマ"), "{err}");
}

#[test]
fn dark_figure_uses_dark_background_and_palette() {
    let json = result_json("check", "perm.uso", "0");
    let (code, out, err) = dot_stdin(&json, &["--dark"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("bgcolor=\"#14161a\""), "{out}");
    assert!(!out.contains("#cfe2ff"), "明るいパレットは使わない: {out}");
    // 既定（明るい）の出力は、テーマも射影もなければ変わらない
    let (_, plain, _) = dot_stdin(&json, &[]);
    assert!(
        !plain.contains("bgcolor") && !plain.contains("fontcolor=\"#"),
        "{plain}"
    );
}

#[test]
fn project_option_errors() {
    let json = result_json("check", "perm.uso", "0");
    let (code, _, err) = dot_stdin(&json, &["--project", "Nope"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("Nope") && err.contains("Role"), "{err}");
    let (code, _, err) = dot_stdin(&json, &["--project", "Role=R99"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("R99"), "{err}");
    let (code, _, _) = dot_stdin(&json, &["--project"]);
    assert_ne!(code, Some(0));
    let (code, _, _) = dot_stdin(&json, &["--project", "Role", "--project", "Role"]);
    assert_ne!(code, Some(0));
}

#[test]
fn dot_reads_results_of_check_all_json() {
    let out = bin()
        .args(["check", &example("perm.uso"), "--all", "--json"])
        .output()
        .unwrap();
    let json = String::from_utf8(out.stdout).unwrap();
    assert!(json.contains("\"results\""), "{json}");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let n = v["results"].as_array().unwrap().len();
    let idx = v["results"]
        .as_array()
        .unwrap()
        .iter()
        .position(|r| r["result"]["instance"].is_object() || r["result"]["trace"].is_object())
        .expect("perm.uso に反例か例がある");
    let (code, dot, err) = dot_stdin(&json, &["--index", &idx.to_string()]);
    assert_eq!(code, Some(0), "{err}");
    assert!(dot.starts_with("digraph uso800 {"), "{dot}");
    // 範囲外の --index は結果の個数を言う
    let (code, _, err) = dot_stdin(&json, &["--index", &n.to_string()]);
    assert_ne!(code, Some(0));
    assert!(err.contains(&format!("結果は {n} 個")), "{err}");
}

#[test]
fn dot_accepts_plain_and_changes_nothing() {
    // `--plain` は受け付けて何もしない（出力は DOT だけ。2026-12-01）
    let json = result_json("check", "perm.uso", "0");
    let (c1, a, _) = dot_stdin(&json, &[]);
    let (c2, b, e) = dot_stdin(&json, &["--plain"]);
    assert_eq!(c1, Some(0));
    assert_eq!(c2, Some(0), "{e}");
    assert_eq!(a, b);
    // `--plain=x` は値を取らないので誤り
    let (c3, _, _) = dot_stdin(&json, &["--plain=x"]);
    assert_eq!(c3, Some(64));
}
