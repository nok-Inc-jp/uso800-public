//! `uso800 eval` の結合テスト（`--expr` と REPL、終了コード）と、`uso800 mcp` の起動。

use std::io::Write;
#[cfg(feature = "mcp")]
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let out = bin().args(args).output().unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn eval_expr_on_perm_counterexample() {
    let perm = example("perm.uso");
    // 遊び心あり
    let (code, out, _) = run(&["eval", &perm, "--expr", "canRead[s, d]"]);
    assert_eq!(code, Some(0), "{out}");
    assert_eq!(out.trim(), "canRead[s, d] = true");
    // --plain は値だけ
    let (code, out, _) = run(&[
        "eval",
        &perm,
        "--cmd",
        "StaffCannotReadSecret",
        "--expr",
        "s",
        "--plain",
    ]);
    assert_eq!(code, Some(0));
    // s は Staff の原子1つ（どの原子かは見つかった反例しだい）
    let s_label = out
        .trim()
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .unwrap_or_else(|| panic!("{out}"))
        .to_string();
    assert!(s_label.starts_with('S') && !s_label.contains(','), "{out}");
    // #Role は解によっては 3 bits（-4〜3）に収まらず「未定義」になる（桁あふれ）。
    // 対称性の除去などで見つかる解が変わっても通るように、どちらも受け入れる
    let (_, out, _) = run(&["eval", &perm, "--expr", "#Role", "--plain"]);
    let t = out.trim();
    assert!(t.parse::<i64>().is_ok() || t == "（未定義）", "{out}");
    let (_, out, _) = run(&["eval", &perm, "--expr", "plus[1, 2]", "--plain"]);
    assert_eq!(out.trim(), "3");
    let (_, out, _) = run(&["eval", &perm, "--expr", "perms[s]", "--plain"]);
    assert!(out.trim().starts_with('{'), "{out}");
    // 原子の表示名でも書ける
    let same = format!("{s_label} = s");
    let (_, out, _) = run(&["eval", &perm, "--expr", &same, "--plain"]);
    assert_eq!(out.trim(), "true");
}

#[test]
fn eval_json_shape() {
    let (code, out, _) = run(&["eval", &example("perm.uso"), "--expr", "s.roles", "--json"]);
    assert_eq!(code, Some(0));
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["type"], "set");
    assert_eq!(v["value"]["kind"], "set");
    assert_eq!(v["command"]["name"], "StaffCannotReadSecret");
    assert_eq!(v["schema_version"], "0.1");
    // 誤りの式は診断（終了コード 2）
    let (code, out, _) = run(&["eval", &example("perm.uso"), "--expr", "s.rolez", "--json"]);
    assert_eq!(code, Some(2));
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"][0]["code"], "E0307");
}

#[test]
fn eval_state_changes_value_on_trace() {
    let order = example("order.uso");
    let at = |t: &str| {
        let (code, out, _) = run(&[
            "eval", &order, "--cmd", "3", "--state", t, "--expr", "o.status", "--plain",
        ]);
        assert_eq!(code, Some(0), "{out}");
        out.trim().to_string()
    };
    assert_eq!(at("0"), "[state 0] {Unpaid}");
    assert_eq!(at("2"), "[state 2] {Shipped}");
    // 範囲外の state
    let (code, out, _) = run(&[
        "eval", &order, "--cmd", "3", "--state", "9", "--expr", "o.status",
    ]);
    assert_eq!(code, Some(2));
    assert!(out.contains("state 9"), "{out}");
}

#[test]
fn eval_exit_codes() {
    let perm = example("perm.uso");
    // 構文の誤り
    let (code, out, _) = run(&["eval", &perm, "--expr", "s +"]);
    assert_eq!(code, Some(2));
    assert!(out.contains("その式は読めません"), "{out}");
    let (code, out, _) = run(&["eval", &perm, "--expr", "s +", "--plain"]);
    assert_eq!(code, Some(2));
    assert!(out.starts_with("エラー: 式に 1 件"), "{out}");
    // 反例がない（ShippedIsFinal は範囲内で成り立つ）→ 1
    let (code, out, _) = run(&[
        "eval",
        &example("order.uso"),
        "--cmd",
        "0",
        "--expr",
        "Order",
    ]);
    assert_eq!(code, Some(1));
    assert!(out.contains("評価するインスタンスがありません"), "{out}");
    assert!(out.contains("Order 3"), "範囲を出す: {out}");
    let (code, out, _) = run(&[
        "eval",
        &example("order.uso"),
        "--cmd",
        "0",
        "--expr",
        "Order",
        "--plain",
    ]);
    assert_eq!(code, Some(1));
    assert!(out.starts_with("インスタンスなし"), "{out}");
    // 仕様のエラー → 2
    let bad = format!(
        "{}/../uso800-syntax/tests/errors/two_errors.uso",
        env!("CARGO_MANIFEST_DIR")
    );
    let (code, _, _) = run(&["eval", &bad, "--expr", "x"]);
    assert_eq!(code, Some(2));
    // 使い方の誤り → 64
    let (code, _, _) = run(&["eval"]);
    assert_eq!(code, Some(64));
    let (code, _, _) = run(&["eval", &perm, "--cmd", "99", "--expr", "s"]);
    assert_eq!(code, Some(64));
    let (code, _, _) = run(&["eval", &perm, "--state", "x"]);
    assert_eq!(code, Some(64));
    let (code, _, _) = run(&["eval", "/nonexistent/x.uso", "--expr", "s"]);
    assert_eq!(code, Some(64));
}

#[test]
fn eval_repl_reads_lines_and_switches_state() {
    let mut child = bin()
        .args(["eval", &example("order.uso"), "--cmd", "3", "--plain"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"o.status\n:state 2\no.status\n#Order\n:quit\nnot reached\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let s = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines[0], "[state 0] {Unpaid}", "{s}");
    assert_eq!(lines[2], "[state 2] {Shipped}", "{s}");
    // 注文の数は見つかった例しだい（対称性の除去で小さい例が残りやすい）。1 以上の整数ならよい
    let n: i64 = lines[3]
        .strip_prefix("[state 2] ")
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("{s}"));
    assert!(n >= 1, "{s}");
    assert!(!s.contains("not reached"));
}

#[test]
fn eval_repl_exit_code_two_when_an_expression_is_wrong() {
    let mut child = bin()
        .args(["eval", &example("perm.uso"), "--plain"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"s\nnope[\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[cfg(feature = "mcp")]
#[test]
fn mcp_subcommand_speaks_mcp_over_stdio() {
    let mut child = bin()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut send = |v: serde_json::Value| {
        let mut line = serde_json::to_string(&v).unwrap();
        line.push('\n');
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();
    };
    let mut recv = |id: u64| -> serde_json::Value {
        loop {
            let mut line = String::new();
            assert!(
                stdout.read_line(&mut line).unwrap() > 0,
                "サーバーが閉じました"
            );
            let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
            if v["id"] == serde_json::json!(id) {
                return v["result"].clone();
            }
        }
    };
    send(
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},
        "clientInfo":{"name":"t","version":"0"}}}),
    );
    let init = recv(1);
    assert_eq!(init["serverInfo"]["name"], "uso800");
    send(serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    send(serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}));
    let tools = recv(2);
    assert_eq!(tools["tools"].as_array().unwrap().len(), 17);
    send(
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
        "name":"parse","arguments":{"path": example("perm.uso")}}}),
    );
    let r = recv(3);
    assert_eq!(r["structuredContent"]["ok"], true);
    // stdin を閉じるとサーバーが終わる
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
}
