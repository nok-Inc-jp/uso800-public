//! MCP サーバーの結合テスト。サーバーを同じプロセスで動かし（`tokio::io::duplex`）、
//! 生の JSON-RPC（1 行 1 メッセージ）で `initialize` → `tools/list` → 各ツールを呼ぶ。

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};

struct Client {
    w: WriteHalf<DuplexStream>,
    r: BufReader<ReadHalf<DuplexStream>>,
    next: u64,
    init: Value,
}

impl Client {
    async fn start() -> Client {
        let (c, s) = tokio::io::duplex(1 << 22);
        let (sr, sw) = tokio::io::split(s);
        tokio::spawn(uso800_mcp::serve_io(sr, sw));
        let (cr, cw) = tokio::io::split(c);
        let mut cl = Client {
            w: cw,
            r: BufReader::new(cr),
            next: 1,
            init: Value::Null,
        };
        cl.init = cl
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "uso800-test", "version": "0.0.0" }
                }),
            )
            .await;
        cl.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await;
        cl
    }

    async fn send(&mut self, v: &Value) {
        let mut line = serde_json::to_string(v).unwrap();
        line.push('\n');
        self.w.write_all(line.as_bytes()).await.unwrap();
        self.w.flush().await.unwrap();
    }

    /// リクエストを送り、同じ id の応答の `result` を返す（エラー応答なら `error` を返す）。
    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .await;
        loop {
            let mut line = String::new();
            let n = tokio::time::timeout(
                std::time::Duration::from_secs(120),
                self.r.read_line(&mut line),
            )
            .await
            .expect("応答の待ち時間を超えました")
            .unwrap();
            assert!(n > 0, "サーバーが閉じました");
            let v: Value = serde_json::from_str(line.trim()).unwrap();
            if v.get("id") == Some(&json!(id)) {
                return v.get("result").or(v.get("error")).cloned().unwrap();
            }
        }
    }

    /// ツールを呼んで、`tools/call` の結果（`structuredContent` を含む）を返す。
    async fn call(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({ "name": name, "arguments": args }))
            .await
    }

    /// ツールを呼び、`isError` でないこと・`structuredContent` と同じ JSON がテキストにもあることを確かめて、
    /// `structuredContent` を返す。
    async fn tool(&mut self, name: &str, args: Value) -> Value {
        let r = self.call(name, args).await;
        assert_ne!(r["isError"], json!(true), "{name}: {r}");
        let sc = r["structuredContent"].clone();
        assert!(sc.is_object(), "{name}: structuredContent がない: {r}");
        let text = r["content"][0]["text"].as_str().expect("text content");
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed, sc, "{name}: テキストと structuredContent が違う");
        sc
    }
}

fn example(name: &str) -> String {
    let path = format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

fn example_path(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

#[tokio::test]
async fn initialize_and_list_tools() {
    let cl = Client::start().await;
    assert_eq!(cl.init["serverInfo"]["name"], "uso800");
    assert!(cl.init["capabilities"]["tools"].is_object());
    let mut cl = cl;
    let r = cl.request("tools/list", json!({})).await;
    let tools = r["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for want in [
        "list_commands",
        "parse",
        "check",
        "explain",
        "eval",
        "explore",
        "test",
        "diff_spec",
        "req_check",
        "trace_check",
        "testgen",
        "simulate",
        "enabled_actions",
        "lean_export",
        "formalize_compare",
        "formalize_draft",
        "formalize_import",
    ] {
        assert!(names.contains(&want), "{want} がない: {names:?}");
    }
    assert_eq!(names.len(), 17);
    for t in tools {
        let n = t["name"].as_str().unwrap();
        assert_eq!(t["inputSchema"]["type"], "object", "{n}");
        assert_eq!(
            t["outputSchema"]["type"], "object",
            "{n}: outputSchema がない"
        );
        assert!(t["description"].as_str().unwrap().len() > 10, "{n}");
    }
    // check の入力に bounds と limits がある
    let check = tools.iter().find(|t| t["name"] == "check").unwrap();
    let props = &check["inputSchema"]["properties"];
    for k in ["source", "path", "command", "bounds", "limits"] {
        assert!(props.get(k).is_some(), "check の入力に {k} がない");
    }
}

#[tokio::test]
async fn list_commands_and_parse() {
    let mut cl = Client::start().await;
    let r = cl.tool("list_commands", json!({})).await;
    assert!(r["cheatsheet"].as_str().unwrap().contains("check"));
    assert!(r["file"].is_null());
    let r = cl
        .tool(
            "list_commands",
            json!({ "path": example_path("order.uso") }),
        )
        .await;
    assert_eq!(r["file"]["ok"], true);
    let cmds = r["file"]["commands"].as_array().unwrap();
    assert_eq!(cmds.len(), 4);
    assert_eq!(cmds[1]["name"], "EveryOrderShips");
    assert_eq!(cmds[1]["kind"], "check");
    assert_eq!(cmds[1]["scope"]["steps"], 6);
    assert_eq!(cmds[3]["kind"], "run");
    let r = cl
        .tool("list_commands", json!({ "source": example("perm.uso") }))
        .await;
    assert_eq!(r["file"]["tests"].as_array().unwrap().len(), 2);

    // parse: OK
    let r = cl
        .tool("parse", json!({ "source": example("perm.uso") }))
        .await;
    assert_eq!(r["ok"], true);
    assert_eq!(r["schema_version"], "0.1");
}

#[tokio::test]
async fn spec_errors_are_normal_responses_not_is_error() {
    let mut cl = Client::start().await;
    // 構文エラー
    let raw = cl.call("parse", json!({ "source": "sig A {" })).await;
    assert_eq!(raw["isError"], json!(false), "{raw}");
    let r = &raw["structuredContent"];
    assert_eq!(r["ok"], false);
    let d = &r["diagnostics"][0];
    assert_eq!(d["severity"], "error");
    assert!(d["code"].as_str().unwrap().starts_with("E02"));
    assert!(d["message"].as_str().unwrap().len() > 3);
    assert!(d["message_en"].as_str().unwrap().len() > 3);
    // 型エラー（もしかして + fix）
    let r = cl
        .tool(
            "parse",
            json!({ "source": "sig A { f: set A }\npred p[x: A] { some x.g }" }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "E0307");
    // ファイルを読めない: 仕様のエラーと同じ形
    let raw = cl
        .call("parse", json!({ "path": "/nonexistent/dir/x.uso" }))
        .await;
    assert_eq!(raw["isError"], json!(false), "{raw}");
    let r = &raw["structuredContent"];
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "E0001");
    assert_eq!(r["diagnostics"][0]["severity"], "error");
    assert_eq!(
        r["diagnostics"][0]["span"]["file"],
        "/nonexistent/dir/x.uso"
    );
    // check も同じ形
    let raw = cl
        .call("check", json!({ "path": "/nonexistent/dir/x.uso" }))
        .await;
    assert_eq!(raw["isError"], json!(false), "{raw}");
    let r = &raw["structuredContent"];
    assert_eq!(r["ok"], false);
    assert_eq!(r["results"], json!([]));
    assert_eq!(r["diagnostics"][0]["code"], "E0001");
    // source も path もない
    let raw = cl.call("check", json!({})).await;
    assert_eq!(raw["isError"], json!(false));
    assert_eq!(raw["structuredContent"]["diagnostics"][0]["code"], "E0002");
    // 知らないコマンド
    let r = cl
        .tool(
            "check",
            json!({ "source": example("perm.uso"), "command": "Nope" }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["errors"][0]["kind"], "usage");
}

#[tokio::test]
async fn check_explain_eval_roundtrip_on_perm() {
    let mut cl = Client::start().await;
    let r = cl
        .tool(
            "check",
            json!({ "path": example_path("perm.uso"), "command": "StaffCannotReadSecret" }),
        )
        .await;
    assert_eq!(r["ok"], true);
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    let res = &results[0];
    assert_eq!(res["status"], "violation");
    assert_eq!(res["bounds"]["complete"], false);
    assert_eq!(res["command"]["name"], "StaffCannotReadSecret");
    let id = res["result_id"].as_str().unwrap().to_string();
    assert!(res["result"]["violation"]["witness"]["s"].is_array());

    // eval: 証拠の名前・関数・整数・集合
    let e = cl
        .tool("eval", json!({ "result_id": id, "expr": "canRead[s, d]" }))
        .await;
    assert_eq!(e["ok"], true);
    assert_eq!(e["type"], "bool");
    assert_eq!(e["value"], json!({ "kind": "bool", "value": true }));
    let e = cl
        .tool("eval", json!({ "result_id": id, "expr": "#Role" }))
        .await;
    assert_eq!(e["type"], "int");
    // perm.uso の check は 3 bits（-4〜3）。ロールが 4 つの解では桁あふれして未定義（value: null）
    assert!(
        e["value"]["value"]
            .as_i64()
            .is_some_and(|v| (0..=3).contains(&v))
            || e["value"]["undefined"] == json!(true),
        "{e}"
    );
    let e = cl
        .tool("eval", json!({ "result_id": id, "expr": "perms[s]" }))
        .await;
    assert_eq!(e["type"], "set");
    assert_eq!(e["value"]["kind"], "set");
    assert!(
        e["value"]["tuples"][0][0]["id"]
            .as_str()
            .unwrap()
            .contains('$')
    );
    assert!(e["value"]["tuples"][0][0]["label"].is_string());
    let e = cl
        .tool("eval", json!({ "result_id": id, "expr": "s" }))
        .await;
    // s がどの Staff の原子かは、見つかった反例しだい（対称性の除去でも変わる）
    let s_label = e["value"]["tuples"][0][0]["label"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(s_label.starts_with('S'), "{e}");
    // eval: 構文・型の誤りは診断（isError ではない）
    let raw = cl
        .call("eval", json!({ "result_id": id, "expr": "s.rolez" }))
        .await;
    assert_eq!(raw["isError"], json!(false), "{raw}");
    assert_eq!(raw["structuredContent"]["ok"], false);
    assert_eq!(raw["structuredContent"]["diagnostics"][0]["code"], "E0307");
    let raw = cl
        .call("eval", json!({ "result_id": id, "expr": "s +" }))
        .await;
    assert_eq!(raw["isError"], json!(false));
    assert_eq!(
        raw["structuredContent"]["diagnostics"][0]["span"]["file"],
        "<expr>"
    );
    // eval: 知らない result_id
    let raw = cl
        .call("eval", json!({ "result_id": "res_9999", "expr": "s" }))
        .await;
    assert_eq!(raw["isError"], json!(false));
    assert_eq!(raw["structuredContent"]["errors"][0]["kind"], "not_found");

    // explain: focus なし → 結果の中身
    let x = cl.tool("explain", json!({ "result_id": id })).await;
    assert_eq!(x["ok"], true);
    assert_eq!(x["status"], "violation");
    assert!(x["detail"]["result"]["instance"]["atoms"].is_array());
    // explain: focus.atom
    let x = cl
        .tool(
            "explain",
            json!({ "result_id": id, "focus": { "atom": s_label } }),
        )
        .await;
    assert_eq!(x["ok"], true, "{x}");
    assert_eq!(x["atom"]["atom"]["label"], json!(s_label));
    let rels = x["atom"]["states"][0]["relations"].as_array().unwrap();
    assert!(rels.iter().any(|r| r["name"] == "roles"), "{rels:?}");
    assert!(rels.iter().any(|r| r["name"] == "Staff"));
    // explain: focus.property（反例の部分式の値）
    let x = cl
        .tool(
            "explain",
            json!({ "result_id": id, "focus": { "property": "StaffCannotReadSecret" } }),
        )
        .await;
    assert_eq!(x["ok"], true, "{x}");
    assert_eq!(x["property"]["kind"], "command");
    assert_eq!(x["property"]["focus"]["values_by_state"], json!([false]));
    // explain: 不変条件の値は反例の上で真
    let x = cl
        .tool(
            "explain",
            json!({ "result_id": id, "focus": { "property": "NoRoleCycle" } }),
        )
        .await;
    assert_eq!(x["property"]["focus"]["values_by_state"], json!([true]));
    // explain: 知らない atom・性質
    let x = cl
        .tool(
            "explain",
            json!({ "result_id": id, "focus": { "atom": "Zzz9" } }),
        )
        .await;
    assert_eq!(x["ok"], false);
    assert_eq!(x["errors"][0]["kind"], "not_found");
    let x = cl
        .tool(
            "explain",
            json!({ "result_id": id, "focus": { "property": "NoSuch" } }),
        )
        .await;
    assert_eq!(x["errors"][0]["kind"], "not_found");
}

#[tokio::test]
async fn check_all_commands_trace_and_state_queries() {
    let mut cl = Client::start().await;
    let r = cl
        .tool("check", json!({ "path": example_path("order.uso") }))
        .await;
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    let ids: Vec<&str> = results
        .iter()
        .map(|x| x["result_id"].as_str().unwrap())
        .collect();
    let unique: std::collections::BTreeSet<&&str> = ids.iter().collect();
    assert_eq!(unique.len(), 4);
    // 3 番目の run は例あり（トレース）
    let run = &results[3];
    assert_eq!(run["status"], "sat");
    let id = run["result_id"].as_str().unwrap();
    let n = run["result"]["trace"]["states"].as_array().unwrap().len();
    assert!(n >= 2);
    // eval: 状態によって値が変わる
    let first = cl
        .tool(
            "eval",
            json!({ "result_id": id, "expr": "o.status", "state": 0 }),
        )
        .await;
    let last = cl
        .tool(
            "eval",
            json!({ "result_id": id, "expr": "o.status", "state": n - 1 }),
        )
        .await;
    assert_eq!(first["state"], 0);
    assert_eq!(first["display"], "{Unpaid}");
    assert_eq!(last["display"], "{Shipped}");
    assert_ne!(first["value"], last["value"]);
    // 範囲外の state は使い方の誤り
    let bad = cl
        .tool(
            "eval",
            json!({ "result_id": id, "expr": "o.status", "state": 99 }),
        )
        .await;
    assert_eq!(bad["ok"], false);
    assert_eq!(bad["errors"][0]["kind"], "usage");
    // explain: focus.state で全関係
    let x = cl
        .tool(
            "explain",
            json!({ "result_id": id, "focus": { "state": n - 1 } }),
        )
        .await;
    assert_eq!(x["state"]["i"], n - 1);
    let rels = x["state"]["relations"].as_array().unwrap();
    assert!(rels.iter().any(|r| r["name"] == "status"), "{rels:?}");
    // 反例なし（ShippedIsFinal は範囲内で成り立つ）の結果の eval は解がないと返る
    let ok = &results[0];
    assert_eq!(ok["status"], "ok");
    assert_eq!(ok["bounds"]["complete"], false);
    let e = cl
        .tool(
            "eval",
            json!({ "result_id": ok["result_id"], "expr": "Order" }),
        )
        .await;
    assert_eq!(e["ok"], false);
    assert_eq!(e["errors"][0]["kind"], "no_solution");
}

#[tokio::test]
async fn check_bounds_override_and_truncation() {
    let mut cl = Client::start().await;
    // スコープの上書き（steps と Order の数）が結果の bounds に出る
    let r = cl
        .tool(
            "check",
            json!({
                "path": example_path("order.uso"),
                "command": "EveryOrderShips",
                "bounds": { "steps": 4, "scopes": { "Order": 3 } }
            }),
        )
        .await;
    let b = &r["results"][0]["bounds"];
    assert_eq!(b["steps"], 4);
    assert_eq!(b["scopes"]["Order"], 3);
    // 知らない sig
    let r = cl
        .tool(
            "check",
            json!({
                "path": example_path("order.uso"),
                "command": 1,
                "bounds": { "scopes": { "Nope": 3 } }
            }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["errors"][0]["kind"], "usage");
    // 候補は sig と enum の型の名前だけ（enum の値 Open・Paid は並べない）
    let msg = r["errors"][0]["message"].as_str().unwrap();
    assert!(msg.contains("Status") && msg.contains("Order"), "{msg}");
    let cands = msg.split("あるのは:").nth(1).unwrap();
    assert!(!cands.contains("Open") && !cands.contains("Paid"), "{msg}");

    // 切り詰め: atom を 2 つまでにすると truncated になり、explain で続きが取れる
    let r = cl
        .tool(
            "check",
            json!({
                "path": example_path("perm.uso"),
                "command": "StaffCannotReadSecret",
                "limits": { "max_atoms": 2, "max_tuples": 1 }
            }),
        )
        .await;
    let res = &r["results"][0];
    assert_eq!(res["truncated"], true);
    assert_eq!(
        res["result"]["instance"]["atoms"].as_array().unwrap().len(),
        2
    );
    assert!(res["omitted"]["atoms"].as_u64().unwrap() > 0);
    let id = res["result_id"].as_str().unwrap();
    let x = cl.tool("explain", json!({ "result_id": id })).await;
    let all = x["detail"]["result"]["instance"]["atoms"]
        .as_array()
        .unwrap();
    assert!(all.len() > 2);
    assert_eq!(x["truncated"], false);
    // 既定の上限でも、大きな結果は truncated と省いた数を持つ（トレースの状態）
    let r = cl
        .tool(
            "check",
            json!({
                "path": example_path("order.uso"),
                "command": 3,
                "limits": { "max_states": 1 }
            }),
        )
        .await;
    let res = &r["results"][0];
    assert_eq!(res["truncated"], true);
    assert_eq!(
        res["result"]["trace"]["states"].as_array().unwrap().len(),
        1
    );
    assert!(res["omitted"]["states"].as_u64().unwrap() >= 1);
}

#[tokio::test]
async fn test_tool_runs_test_expect() {
    let mut cl = Client::start().await;
    let r = cl
        .tool("test", json!({ "path": example_path("perm.uso") }))
        .await;
    assert_eq!(r["ok"], true);
    let tests = r["tests"].as_array().unwrap();
    assert_eq!(tests.len(), 2);
    assert!(tests.iter().all(|t| t["outcome"] == "pass"), "{tests:?}");
    assert_eq!(r["summary"]["pass"], 2);
    assert_eq!(r["summary"]["fail"], 0);
    // 仕様のエラー
    let raw = cl.call("test", json!({ "source": "sig A {" })).await;
    assert_eq!(raw["isError"], json!(false));
    assert_eq!(raw["structuredContent"]["ok"], false);
}

#[tokio::test]
async fn test_tool_runs_examples() {
    let mut cl = Client::start().await;
    let src = "sig A {}\n\
        invariant AtMostOne { lone A }\n\
        example fits is { some A } for { A = `A0 }\n\
        example body is { no A } for { A = `A0 }\n\
        example breaks is { some A } for { A = `A0 + `A1 }\n";
    let r = cl.tool("test", json!({ "source": src })).await;
    assert_eq!(r["ok"], true, "{r}");
    let t = r["tests"].as_array().unwrap();
    assert_eq!(t.len(), 3);
    assert!(t.iter().all(|e| e["expect"] == "example"), "{t:?}");
    assert_eq!(t[0]["outcome"], "pass");
    assert_eq!(t[1]["outcome"], "fail");
    assert_eq!(t[2]["outcome"], "fail");
    // 反した制約が core に出る
    let decls = |e: &Value| {
        ["must", "may"]
            .iter()
            .flat_map(|k| e["core"][k].as_array().cloned().unwrap_or_default())
            .filter_map(|x| x["decl"].as_str().map(str::to_string))
            .collect::<Vec<_>>()
    };
    assert_eq!(decls(&t[1]), ["example body"]);
    assert_eq!(decls(&t[2]), ["invariant AtMostOne"]);
    assert_eq!(r["summary"]["pass"], 1);
    assert_eq!(r["summary"]["fail"], 2);
    assert_eq!(r["summary"]["skipped"], 0);
}

const BASE: &str = "\
sig Item {}
sig Order { items: set Item, var status: one Status }
enum Status { Open, Paid }
init { all o: Order | o.status = Open }
action pay[o: Order] { o.status = Open  o.status' = Paid }
assert Closed { always all o: Order | o.status = Paid implies always o.status = Paid }
assert Items { all o: Order | some o.items }
invariant Small { all o: Order | lone o.items }
";

#[tokio::test]
async fn diff_spec_classifies_weakened_assert() {
    let mut cl = Client::start().await;
    // Items を弱める: 「すべての注文に items がある」→「注文があれば、どれかに items がある」
    let weakened = BASE.replace(
        "assert Items { all o: Order | some o.items }",
        "assert Items { some Order implies some o: Order | some o.items }",
    );
    let r = cl
        .tool("diff_spec", json!({ "before": BASE, "after": weakened }))
        .await;
    assert_eq!(r["ok"], true, "{r}");
    let items = r["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{items:?}");
    let it = &items[0];
    assert_eq!(it["kind"], "assert");
    assert_eq!(it["name"], "Items");
    assert_eq!(it["change"], "changed");
    assert_eq!(it["classification"], "weaker", "{it}");
    assert_eq!(it["risk"], "assertion_weakened");
    assert_eq!(it["evidence"]["before_implies_after"], "holds_in_scope");
    assert_eq!(it["evidence"]["after_implies_before"], "counterexample");
    assert_eq!(r["summary"]["needs_approval"], true);
    assert_eq!(r["summary"]["unchanged"], 3);

    // 強くする
    let r = cl
        .tool("diff_spec", json!({ "before": weakened, "after": BASE }))
        .await;
    let it = &r["items"][0];
    assert_eq!(it["classification"], "stronger", "{it}");
    assert!(it["risk"].is_null());
    assert_eq!(r["summary"]["needs_approval"], false);

    // 書き方だけ変えた（コメント・空白・同じ意味の別の形）→ 同じ
    let same = BASE.replace(
        "assert Items { all o: Order | some o.items }",
        "assert Items { all o: Order | not no o.items }  // 言い換え",
    );
    let r = cl
        .tool("diff_spec", json!({ "before": BASE, "after": same }))
        .await;
    assert_eq!(r["items"][0]["classification"], "same_in_scope", "{r}");

    // コメントと空白だけの違いは、変更として数えない
    let spaced = BASE.replace("assert Items {", "assert   Items {  /* 空白 */");
    let r = cl
        .tool("diff_spec", json!({ "before": BASE, "after": spaced }))
        .await;
    assert_eq!(r["items"], json!([]));
    assert_eq!(r["summary"]["unchanged"], 4);

    // assert の削除、invariant の追加
    let removed = BASE.replace("assert Items { all o: Order | some o.items }\n", "");
    let added = format!("{removed}invariant Extra {{ no Item }}\n");
    let r = cl
        .tool("diff_spec", json!({ "before": BASE, "after": added }))
        .await;
    let items = r["items"].as_array().unwrap();
    let rm = items.iter().find(|i| i["name"] == "Items").unwrap();
    assert_eq!(rm["change"], "removed");
    assert_eq!(rm["risk"], "assertion_removed");
    let ad = items.iter().find(|i| i["name"] == "Extra").unwrap();
    assert_eq!(ad["change"], "added");
    assert_eq!(ad["risk"], "assumption_added");

    // invariant の変更（強くなる）
    let strong = BASE.replace("lone o.items", "no o.items");
    let r = cl
        .tool("diff_spec", json!({ "before": BASE, "after": strong }))
        .await;
    let it = &r["items"][0];
    assert_eq!(it["kind"], "invariant");
    assert_eq!(it["classification"], "stronger", "{it}");
    assert_eq!(it["risk"], "assumption_strengthened");

    // 宣言（sig）も変わったときは、分類できない理由を書く
    let structural = BASE
        .replace("sig Item {}", "sig Item { tag: lone Item }")
        .replace("some o.items }", "some o.items and some Item }");
    let r = cl
        .tool("diff_spec", json!({ "before": BASE, "after": structural }))
        .await;
    let it = r["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "Items")
        .unwrap();
    assert_eq!(it["classification"], "unclassified");
    assert!(it["reason"].as_str().unwrap().contains("宣言"));
}

#[tokio::test]
async fn diff_spec_reports_spec_errors_for_each_side() {
    let mut cl = Client::start().await;
    let raw = cl
        .call("diff_spec", json!({ "before": BASE, "after": "sig A {" }))
        .await;
    assert_eq!(raw["isError"], json!(false));
    let r = &raw["structuredContent"];
    assert_eq!(r["ok"], false);
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("after")
    );
}

#[tokio::test]
async fn check_inductive_returns_cti_and_supports_eval() {
    let path = format!(
        "{}/../uso800-core/tests/inductive/mutex.uso",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut cl = Client::start().await;
    let r = cl.tool("check", json!({ "path": path })).await;
    assert_eq!(r["ok"], true);
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    let statuses: Vec<&str> = results
        .iter()
        .map(|x| x["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["ok", "violation", "ok", "violation"]);
    // step の CTI: 2 状態の有限の道（loop_to は null）
    let cti = &results[1];
    assert_eq!(cti["result"]["inductive"]["phase"], "step");
    assert!(cti["result"]["trace"]["loop_to"].is_null());
    let id = cti["result_id"].as_str().unwrap();
    let e = cl
        .tool(
            "eval",
            json!({ "result_id": id, "expr": "Lock.holder", "state": 1 }),
        )
        .await;
    assert_eq!(e["ok"], true, "{e}");
    // 範囲内で帰納的な結果は、CTI がない
    assert_eq!(results[2]["result"]["inductive"]["phase"], Value::Null);
    // コマンド一覧にも出る
    let l = cl.tool("list_commands", json!({ "path": path })).await;
    let cmds = l["file"]["commands"].as_array().unwrap();
    assert_eq!(cmds[0]["target"], "assert");
    assert_eq!(cmds[1]["target"], "inductive");
}

// ---- trace_check・testgen（実装とのずれを探す） ----

fn conformance_log(name: &str) -> String {
    format!(
        "{}/../../examples/conformance/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[tokio::test]
async fn trace_check_reports_conformance_and_divergence() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    let ok: Value =
        serde_json::from_str(&std::fs::read_to_string(conformance_log("order-ok.json")).unwrap())
            .unwrap();
    // ログそのものを渡す
    let r = cl
        .tool("trace_check", json!({ "source": order, "log": ok }))
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["status"], "conforms");
    assert_eq!(r["result"]["status"], "conforms");
    assert_eq!(r["result"]["bounds"]["complete"], false);
    assert_eq!(r["result"]["result"]["checked"]["states"], 5);
    // ログのファイルを渡す。ずれあり
    let r = cl
        .tool(
            "trace_check",
            json!({
                "path": format!("{}/../../examples/order.uso", env!("CARGO_MANIFEST_DIR")),
                "log_path": conformance_log("order-bad.json")
            }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["status"], "diverges");
    let d = &r["result"]["result"]["divergence"];
    assert_eq!(d["kind"], "transition");
    assert_eq!(d["transition"]["from"], 2);
    assert_eq!(d["candidates"][0]["action"], "cancel");
}

#[tokio::test]
async fn trace_check_orders_node_logs() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    let ok: Value = serde_json::from_str(
        &std::fs::read_to_string(conformance_log("order-nodes-ok.json")).unwrap(),
    )
    .unwrap();
    let r = cl
        .tool("trace_check", json!({ "source": order, "log": ok }))
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["status"], "conforms");
    let m = &r["result"]["result"]["merge"];
    assert_eq!(m["events"], 4);
    assert_eq!(m["order"][0], "payments#1");
    // 前後関係を逆向きにしたログは、どう並べても合わない
    let r = cl
        .tool(
            "trace_check",
            json!({
                "source": example("order.uso"),
                "log_path": conformance_log("order-nodes-bad.json")
            }),
        )
        .await;
    assert_eq!(r["status"], "diverges", "{r}");
    assert_eq!(r["result"]["result"]["merge"]["best_prefix"]["length"], 0);
    // 探索の上限
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order, "log": ok, "max_search": 1 }),
        )
        .await;
    assert_eq!(r["status"], "resource_limit", "{r}");
    assert_eq!(r["ok"], false);
}

#[tokio::test]
async fn trace_check_accepts_partial_logs() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    // null と unobserved で一部の値だけを記録したログ。埋め方（completion）が返る
    let ok: Value = serde_json::from_str(
        &std::fs::read_to_string(conformance_log("order-partial-ok.json")).unwrap(),
    )
    .unwrap();
    let r = cl
        .tool("trace_check", json!({ "source": order, "log": ok }))
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["status"], "conforms");
    let p = &r["result"]["result"]["partial"];
    assert_eq!(p["unknown"]["count"], 6);
    assert!(p["completion"]["log"]["states"].is_array());
    assert_eq!(p["completion"]["unique"], false);
    // どう埋めても合わないログは、最初の場所と矛盾に関わる制約
    let r = cl
        .tool(
            "trace_check",
            json!({
                "path": format!("{}/../../examples/order.uso", env!("CARGO_MANIFEST_DIR")),
                "log_path": conformance_log("order-partial-bad.json")
            }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["status"], "diverges");
    let d = &r["result"]["result"]["divergence"];
    assert_eq!(d["kind"], "transition");
    assert_eq!(d["transition"]["from"], 2);
    assert!(r["result"]["result"]["partial"]["core"].is_array());
    // 説明文に null と unobserved がある
    let listed = cl.request("tools/list", json!({})).await;
    let t = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "trace_check")
        .unwrap();
    let d = t["description"].as_str().unwrap();
    assert!(d.contains("null") && d.contains("unobserved"), "{d}");
}

#[tokio::test]
async fn trace_check_invalid_inputs_are_ordinary_output() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    // 読めないログ
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order, "log": { "states": [ { "statu": [] } ] } }),
        )
        .await;
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["status"], "invalid_log");
    assert_eq!(r["result"]["diagnostics"][0]["code"], "E0702");
    // 仕様のエラー
    let r = cl
        .tool("trace_check", json!({ "source": "sig A {", "log": {} }))
        .await;
    assert_eq!(r["ok"], false);
    assert!(r["status"].is_null());
    assert!(!r["diagnostics"].as_array().unwrap().is_empty());
    // log も log_path もない
    let r = cl.tool("trace_check", json!({ "source": order })).await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["errors"][0]["kind"], "usage");
    // ログのファイルがない
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order, "log_path": "/no/such/log.json" }),
        )
        .await;
    assert_eq!(r["errors"][0]["kind"], "not_found");
}

#[tokio::test]
async fn testgen_cases_round_trip_through_trace_check() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    let g = cl
        .tool(
            "testgen",
            json!({ "source": order, "count": 2, "steps": 3, "scope": 2 }),
        )
        .await;
    assert_eq!(g["ok"], true, "{g}");
    assert_eq!(g["status"], "ok");
    let res = &g["result"];
    assert_eq!(res["bounds"]["steps"], 3);
    assert_eq!(res["bounds"]["count"], 2);
    assert_eq!(res["bounds"]["complete"], false);
    let cases = res["cases"].as_array().unwrap();
    let accepts: Vec<&Value> = cases.iter().filter(|c| c["expect"] == "accept").collect();
    assert_eq!(accepts.len(), 2);
    assert!(cases.iter().any(|c| c["expect"] == "reject"));
    for c in accepts {
        let r = cl
            .tool("trace_check", json!({ "source": order, "log": c }))
            .await;
        assert_eq!(r["status"], "conforms", "{r}");
    }
    // 構造だけの仕様
    let g = cl
        .tool(
            "testgen",
            json!({ "path": format!("{}/../../examples/perm.uso", env!("CARGO_MANIFEST_DIR")) }),
        )
        .await;
    assert_eq!(g["result"]["summary"]["mode"], "structure");
    assert_eq!(g["result"]["summary"]["reject"], 3);
}

#[tokio::test]
async fn testgen_rejects_out_of_range_inputs() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    for args in [
        json!({ "source": order, "count": 0 }),
        json!({ "source": order, "steps": 1000 }),
        json!({ "source": order, "scope": 99 }),
    ] {
        let r = cl.tool("testgen", args).await;
        assert_eq!(r["ok"], false, "{r}");
        assert_eq!(r["errors"][0]["kind"], "usage");
    }
    let r = cl.tool("testgen", json!({ "source": "sig A {" })).await;
    assert_eq!(r["ok"], false);
    assert!(!r["diagnostics"].as_array().unwrap().is_empty());
}

/// `lean_export`: 正常（Lean のコードと統計）。
#[tokio::test]
async fn lean_export_returns_lean_code_and_stats() {
    let mut cl = Client::start().await;
    let r = cl
        .tool(
            "lean_export",
            json!({ "source": example("perm.uso"), "module": "Examples.Perm" }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["module"], "Examples.Perm");
    assert_eq!(r["truncated"], false);
    let lean = r["lean"].as_str().unwrap();
    assert!(lean.starts_with("import Uso800.Rel"), "{lean}");
    assert!(lean.contains("structure PermInst"));
    assert_eq!(
        r["total_chars"].as_u64().unwrap() as usize,
        lean.chars().count()
    );
    let st = &r["stats"];
    assert!(st["theorems"].as_u64().unwrap() >= 1, "{st}");
    assert!(st["examples"].as_u64().is_some());
    assert!(st["refuted"].as_u64().is_some());
    // path でも同じ形（モジュール名はファイル名から）
    let r2 = cl
        .tool("lean_export", json!({ "path": example_path("order.uso") }))
        .await;
    assert_eq!(r2["ok"], true, "{r2}");
    assert_eq!(r2["module"], "Order");
    // 反例のある時相の仕様: 反例は example（decide）に、反例のある表明は定理にならない
    assert!(r2["stats"]["examples"].as_u64().unwrap() >= 1, "{r2}");
    assert!(r2["stats"]["refuted"].as_u64().unwrap() >= 1, "{r2}");
    // no_results: コマンドを実行しないので example は出ない
    let r3 = cl
        .tool(
            "lean_export",
            json!({ "path": example_path("order.uso"), "no_results": true }),
        )
        .await;
    assert_eq!(r3["ok"], true, "{r3}");
    assert_eq!(r3["stats"]["examples"], 0);
    assert!(
        r3["lean"]
            .as_str()
            .unwrap()
            .contains("検査結果は含めていません")
    );
}

/// `lean_export`: 診断（構文・型のエラー、モジュール名の誤り、ファイルがない、Lean にまだ書き出せない形）は通常の出力。
#[tokio::test]
async fn lean_export_reports_diagnostics_as_ordinary_output() {
    let mut cl = Client::start().await;
    let raw = cl.call("lean_export", json!({ "source": "sig A {" })).await;
    assert_eq!(raw["isError"], json!(false), "{raw}");
    let r = &raw["structuredContent"];
    assert_eq!(r["ok"], false);
    assert!(r["lean"].is_null());
    assert!(
        r["diagnostics"][0]["code"]
            .as_str()
            .unwrap()
            .starts_with("E02")
    );
    // ファイルを読めない
    let r = cl
        .tool("lean_export", json!({ "path": "/nonexistent/dir/x.uso" }))
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "E0001");
    // source も path もない
    let r = cl.tool("lean_export", json!({})).await;
    assert_eq!(r["diagnostics"][0]["code"], "E0002");
    // モジュール名が Lean の名前として使えない
    let r = cl
        .tool(
            "lean_export",
            json!({ "source": "sig A {}", "module": "1bad name" }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["errors"][0]["kind"], "usage");
    // Lean にまだ書き出せない形（時相演算子を条件にした整数の条件式）: E0601。診断つきで ok が false（isError ではない）
    let src = "sig A { var n: one Int }\n\
               init { all a: A | a.n = 0 }\n\
               action inc[a: A] { a.n' = plus[a.n, 1] }\n\
               check { all a: A | (eventually a.n = 1 => 1 else 2) > 0 } for 1 A, 3 steps, 3 bits\n";
    let raw = cl
        .call("lean_export", json!({ "source": src, "no_results": true }))
        .await;
    assert_eq!(raw["isError"], json!(false), "{raw}");
    let r = &raw["structuredContent"];
    assert_eq!(r["ok"], false, "{r}");
    assert!(r["lean"].is_null());
    assert_eq!(r["diagnostics"][0]["code"], "E0601", "{r}");
    assert_eq!(r["diagnostics"][0]["severity"], "error");
    assert_eq!(r["diagnostics"][0]["span"]["line"], 4);
}

/// `lean_export`: 上限（`max_chars`）で切り詰めて、全体の文字数と `truncated` を返す。
#[tokio::test]
async fn lean_export_truncates_at_max_chars() {
    let mut cl = Client::start().await;
    let full = cl
        .tool(
            "lean_export",
            json!({ "source": example("perm.uso"), "no_results": true }),
        )
        .await;
    let total = full["total_chars"].as_u64().unwrap();
    assert!(total > 500);
    let r = cl
        .tool(
            "lean_export",
            json!({ "source": example("perm.uso"), "no_results": true, "max_chars": 300 }),
        )
        .await;
    assert_eq!(r["ok"], true);
    assert_eq!(r["truncated"], true);
    assert_eq!(r["lean"].as_str().unwrap().chars().count(), 300);
    assert_eq!(r["total_chars"].as_u64().unwrap(), total);
    // 最大を超える指定は丸める（切り詰めない）
    let r = cl
        .tool(
            "lean_export",
            json!({ "source": example("perm.uso"), "no_results": true, "max_chars": 999_999_999u64 }),
        )
        .await;
    assert_eq!(r["truncated"], false);
}

// ---- simulate・enabled_actions ----

#[tokio::test]
async fn simulate_finds_overflow_and_reports_what_was_explored() {
    let mut cl = Client::start().await;
    let counter = std::fs::read_to_string(format!(
        "{}/../uso800-core/tests/unbounded/counter.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let r = cl
        .tool(
            "simulate",
            json!({ "source": counter, "runs": 5, "steps": 40, "scope": 1 }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["status"], "violation");
    let res = &r["result"];
    assert_eq!(res["bounds"]["complete"], false);
    assert_eq!(res["bounds"]["seed"], 1);
    let v = &res["result"]["violation"];
    assert_eq!(v["name"], "Never15");
    assert_eq!(v["state"], 15);
    // 返ったログは trace_check に渡せる
    let t = cl
        .tool("trace_check", json!({ "source": counter, "log": v["log"] }))
        .await;
    assert_eq!(t["status"], "conforms", "{t}");
    // 成り立つ性質: 反例なし・調べた量が出る
    let order = example("order.uso");
    let r = cl
        .tool(
            "simulate",
            json!({ "source": order, "runs": 10, "steps": 10, "seed": 4,
                "observe": ["some o: Order | o.status = Shipped"] }),
        )
        .await;
    assert_eq!(r["status"], "no_violation_found", "{r}");
    assert_eq!(r["result"]["bounds"]["complete"], false);
    assert_eq!(r["result"]["result"]["stats"]["runs_done"], 10);
    assert_eq!(
        r["result"]["result"]["observations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn simulate_rejects_bad_inputs() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    for args in [
        json!({ "source": order, "runs": 0 }),
        json!({ "source": order, "steps": 100000 }),
        json!({ "source": order, "scope": 99 }),
        json!({ "source": order, "invariants": "maybe" }),
        json!({ "source": order, "observe": ["#Order"] }),
    ] {
        let r = cl.tool("simulate", args).await;
        assert_eq!(r["ok"], false, "{r}");
    }
    let r = cl.tool("simulate", json!({ "source": "sig A {" })).await;
    assert_eq!(r["ok"], false);
    assert!(!r["diagnostics"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn enabled_actions_from_a_log_and_a_command() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    let log: Value = serde_json::from_str(
        &std::fs::read_to_string(format!(
            "{}/../../examples/conformance/order-ok.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
    .unwrap();
    let r = cl
        .tool(
            "enabled_actions",
            json!({ "source": order, "log": log, "step": 0, "body": true }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["state"], 0);
    let res = &r["result"];
    assert!(res["enabled"].as_array().unwrap().contains(&json!("pay")));
    assert!(res["disabled"].as_array().unwrap().contains(&json!("ship")));
    assert!(res["note"].as_str().unwrap().contains("ガード"));
    let r = cl.tool("enabled_actions", json!({ "source": order })).await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["errors"][0]["kind"], "usage");
    let r = cl
        .tool(
            "enabled_actions",
            json!({ "source": order, "log": log, "step": 99 }),
        )
        .await;
    assert_eq!(r["ok"], false);
    let r = cl
        .tool(
            "enabled_actions",
            json!({ "source": order, "command": "EveryOrderShips", "state": 0 }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    // 未知（null・unobserved）を含むログ: 未知の埋め方すべてについて調べる
    let partial: Value = serde_json::from_str(
        &std::fs::read_to_string(format!(
            "{}/../../examples/conformance/order-partial-ok.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
    .unwrap();
    let r = cl
        .tool(
            "enabled_actions",
            json!({ "source": order, "log": partial, "step": 1 }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["state"], 1);
    assert_eq!(r["result"]["consistent"], true, "{r}");
    assert_eq!(r["result"]["state_has_unknown"], true, "{r}");
    assert_eq!(r["result"]["actions"].as_array().unwrap().len(), 4);
}

const EXPLORE_SPEC: &str = "one sig F {}
sig A { var up: set F, tag: set F }
run { eventually (some up) and (eventually no up) } for exactly 2 A, 3 steps
";

/// `explore`: 元の解（result_id）から別の解を探す。条件を結果 JSON で確かめ、結果の result_id を次の元にできる。
#[tokio::test]
async fn explore_derives_solutions_from_a_stored_result() {
    let mut cl = Client::start().await;
    let r = cl.tool("check", json!({ "source": EXPLORE_SPEC })).await;
    let anchor = &r["results"][0];
    let id = anchor["result_id"].as_str().unwrap().to_string();
    let rel = |x: &Value| x["result"]["trace"]["static"]["relations"].clone();
    // fork 1: 状態 0・1 が同じ
    let e = cl
        .tool(
            "explore",
            json!({ "result_id": id, "op": "fork", "k": 1, "count": 3 }),
        )
        .await;
    assert_eq!(e["ok"], true, "{e}");
    let rs = e["results"].as_array().unwrap();
    assert_eq!(e["found"], rs.len());
    assert!(!rs.is_empty());
    for x in rs {
        assert_eq!(x["explore"]["op"], "fork");
        assert_eq!(rel(x), rel(anchor));
        assert_eq!(
            x["result"]["trace"]["states"][1]["changes"],
            anchor["result"]["trace"]["states"][1]["changes"]
        );
        assert_eq!(x["anchor_result_id"], id);
    }
    // new_config: 構造が違う。得た result_id を次の元にできる
    let e = cl
        .tool(
            "explore",
            json!({ "result_id": id, "op": "new_config", "count": 1 }),
        )
        .await;
    let next = &e["results"][0];
    assert_ne!(rel(next), rel(anchor));
    let e2 = cl
        .tool(
            "explore",
            json!({ "result_id": next["result_id"], "op": "new_trace", "count": 2 }),
        )
        .await;
    assert_eq!(e2["ok"], true, "{e2}");
    for x in e2["results"].as_array().unwrap() {
        assert_eq!(rel(x), rel(next));
    }
    // 断る（診断は通常の出力）
    let bad = cl
        .tool("explore", json!({ "result_id": id, "op": "fork", "k": 9 }))
        .await;
    assert_eq!(bad["ok"], false);
    assert!(
        bad["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("E0011")
    );
    let bad = cl
        .tool("explore", json!({ "result_id": id, "op": "fork" }))
        .await;
    assert_eq!(bad["errors"][0]["kind"], "usage");
    let st = cl
        .tool(
            "check",
            json!({ "source": "sig N { e: set N }\nrun { some e } for 2 N" }),
        )
        .await;
    let sid = st["results"][0]["result_id"].clone();
    let bad = cl
        .tool("explore", json!({ "result_id": sid, "op": "new_init" }))
        .await;
    assert!(
        bad["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("E0010")
    );
    // MCP から呼んだときは、CLI のオプションでなく MCP の引数の名前で言う
    let msg = bad["errors"][0]["message"].as_str().unwrap();
    assert!(!msg.contains("--new") && !msg.contains("--next"), "{msg}");
    assert!(msg.contains("new_config") && msg.contains("count"), "{msg}");
    let ok = cl
        .tool("explore", json!({ "result_id": sid, "op": "new_config" }))
        .await;
    assert_eq!(ok["found"], 1);
}

// ---- Round 24: 時間の上限と、ソースの大きさの上限 ----

#[tokio::test]
async fn check_timeout_seconds_gives_status_timeout() {
    let mut cl = Client::start().await;
    let path = format!(
        "{}/../uso800-cli/tests/fixtures/hard_ramsey.uso",
        env!("CARGO_MANIFEST_DIR")
    );
    let r = cl
        .tool("check", json!({ "path": path, "timeout_seconds": 0.5 }))
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["results"][0]["status"], "timeout", "{r}");
    assert_eq!(r["results"][0]["bounds"]["scopes"]["N"], 17);
    assert_eq!(r["results"][0]["diagnostics"][0]["code"], "E0902");
    // 上限をつけない（既定）ときの小さい仕様は、これまでどおり
    let ok = cl
        .tool("check", json!({ "path": example_path("perm.uso") }))
        .await;
    assert!(
        ok["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["status"] != "timeout")
    );
    // 上限は呼び出しごと（前の呼び出しの上限が残らない）
    let again = cl
        .tool(
            "check",
            json!({ "path": example_path("perm.uso"), "timeout_seconds": 60 }),
        )
        .await;
    assert_eq!(again["ok"], true);
}

#[tokio::test]
async fn bad_timeout_seconds_is_a_usage_error() {
    let mut cl = Client::start().await;
    for bad in [json!(0), json!(-1.5)] {
        let r = cl
            .tool(
                "check",
                json!({ "source": "sig A {}\ncheck { some A } for 2 A", "timeout_seconds": bad }),
            )
            .await;
        assert_eq!(r["ok"], false, "{r}");
        assert_eq!(r["errors"][0]["kind"], "usage");
        let t = cl
            .tool(
                "test",
                json!({ "source": "sig A {}", "timeout_seconds": bad }),
            )
            .await;
        assert_eq!(t["ok"], false, "{t}");
        assert_eq!(t["diagnostics"][0]["code"], "E0002");
    }
}

// ---- Round 25: trace_check の next（埋め方の列挙）と、timeout_seconds を取る残りのツール ----

fn hard_fixture(name: &str) -> String {
    format!(
        "{}/../uso800-cli/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[tokio::test]
async fn trace_check_next_enumerates_completions() {
    let mut cl = Client::start().await;
    let order = example("order.uso");
    let ok: Value = serde_json::from_str(
        &std::fs::read_to_string(conformance_log("order-partial-ok.json")).unwrap(),
    )
    .unwrap();
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order, "log": ok, "next": 5 }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["status"], "conforms");
    let c = &r["result"]["result"]["partial"]["completions"];
    assert_eq!(c["requested"], 5);
    assert_eq!(c["found"], 2, "{c}");
    assert_eq!(c["exhausted"], true);
    assert!(c.get("timed_out").is_none());
    assert_eq!(c["list"].as_array().unwrap().len(), 2);
    // 埋めたログは、そのまま trace_check に渡すと評価器だけで conforms
    let again = cl
        .tool(
            "trace_check",
            json!({ "source": example("order.uso"), "log": c["list"][1]["log"] }),
        )
        .await;
    assert_eq!(again["status"], "conforms", "{again}");
    assert_eq!(again["result"]["tool"]["solver"], "none");
    // next なしは、これまでと同じ（completions がない）
    let plain = cl
        .tool(
            "trace_check",
            json!({ "source": example("order.uso"), "log": ok }),
        )
        .await;
    assert!(
        plain["result"]["result"]["partial"]
            .get("completions")
            .is_none()
    );
    // 範囲の外は使い方の誤り
    for bad in [json!(0), json!(101)] {
        let e = cl
            .tool(
                "trace_check",
                json!({ "source": example("order.uso"), "log": ok, "next": bad }),
            )
            .await;
        assert_eq!(e["ok"], false, "{e}");
        assert_eq!(e["errors"][0]["kind"], "usage");
    }
}

#[tokio::test]
async fn trace_check_timeout_is_not_decided_and_next_timeout_is_not_exhaustion() {
    let mut cl = Client::start().await;
    // 重い部分ログ: ずれなしとも、ずれありとも言わない
    let r = cl
        .tool(
            "trace_check",
            json!({
                "path": hard_fixture("hard_partial.uso"),
                "log_path": hard_fixture("hard_partial.json"),
                "timeout_seconds": 0.5
            }),
        )
        .await;
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["status"], "timeout", "{r}");
    assert_eq!(
        r["result"]["diagnostics"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["code"],
        "E0902"
    );
    // 最初の埋め方はすぐ見つかるが、「ほかにない」ことの証明が重い
    let r = cl
        .tool(
            "trace_check",
            json!({
                "path": hard_fixture("hard_next.uso"),
                "log_path": hard_fixture("hard_next.json"),
                "next": 5,
                "timeout_seconds": 5
            }),
        )
        .await;
    assert_eq!(r["status"], "conforms", "{r}");
    let c = &r["result"]["result"]["partial"]["completions"];
    assert_eq!(c["found"], 1, "{c}");
    assert_eq!(c["exhausted"], false);
    assert_eq!(c["timed_out"], true);
    assert!(
        r["result"]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0902")
    );
    // 上限は呼び出しごと: 続けて上限なしで呼んでも、時間切れにならない
    let ok = cl
        .tool(
            "trace_check",
            json!({
                "source": example("order.uso"),
                "log_path": conformance_log("order-partial-ok.json"),
                "next": 3
            }),
        )
        .await;
    assert_eq!(ok["status"], "conforms", "{ok}");
}

#[tokio::test]
async fn explore_timeout_is_not_exhaustion() {
    let mut cl = Client::start().await;
    let r = cl.tool("check", json!({ "source": EXPLORE_SPEC })).await;
    let id = r["results"][0]["result_id"].as_str().unwrap().to_string();
    // 期限が最初から切れている: 解は 1 つも見つからず、尽きたとも言わない
    let e = cl
        .tool(
            "explore",
            json!({ "result_id": id, "op": "new_config", "count": 3, "timeout_seconds": 1e-9 }),
        )
        .await;
    assert_eq!(e["ok"], true, "{e}");
    assert_eq!(e["found"], 0, "{e}");
    assert_eq!(e["exhausted"], false, "{e}");
    assert_eq!(e["timed_out"], true, "{e}");
    assert_eq!(e["diagnostics"][0]["code"], "E0902");
    // 上限なし: これまでと同じ（timed_out も diagnostics もない）
    let e = cl
        .tool(
            "explore",
            json!({ "result_id": id, "op": "new_config", "count": 3 }),
        )
        .await;
    assert_eq!(e["ok"], true);
    assert!(e["found"].as_u64().unwrap() >= 1);
    assert!(e.get("timed_out").is_none(), "{e}");
    assert!(e.get("diagnostics").is_none(), "{e}");
    // 長い上限でも同じ
    let e = cl
        .tool(
            "explore",
            json!({ "result_id": id, "op": "new_config", "count": 3, "timeout_seconds": 60 }),
        )
        .await;
    assert!(e["found"].as_u64().unwrap() >= 1);
    assert!(e.get("timed_out").is_none(), "{e}");
}

#[tokio::test]
async fn simulate_testgen_enabled_time_out() {
    let mut cl = Client::start().await;
    let spec = hard_fixture("hard_machine.uso");
    let s = cl
        .tool(
            "simulate",
            json!({ "path": spec, "scope": 6, "timeout_seconds": 1e-9 }),
        )
        .await;
    // scope は 6 までなので、期限が最初から切れている指定で確かめる
    assert_eq!(s["status"], "timeout", "{s}");
    assert_eq!(s["ok"], false);
    assert_eq!(
        s["result"]["diagnostics"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["code"],
        "E0902"
    );
    let g = cl
        .tool(
            "testgen",
            json!({ "path": spec, "scope": 6, "timeout_seconds": 1e-9 }),
        )
        .await;
    assert_eq!(g["status"], "timeout", "{g}");
    assert_eq!(g["ok"], false);
    assert_eq!(g["result"]["cases"].as_array().unwrap().len(), 0);
    let e = cl
        .tool(
            "enabled_actions",
            json!({
                "path": spec,
                "log_path": hard_fixture("hard_machine.json"),
                "timeout_seconds": 0.5
            }),
        )
        .await;
    assert_eq!(e["ok"], false, "{e}");
    assert_eq!(e["errors"][0]["kind"], "timeout", "{e}");
    assert!(
        e["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("E0902")
    );
    // 上限なしの小さい仕様は、これまでと同じ
    let ok = cl
        .tool("testgen", json!({ "path": example_path("order.uso") }))
        .await;
    assert_eq!(ok["status"], "ok", "{ok}");
    let ok = cl
        .tool(
            "simulate",
            json!({ "path": example_path("order.uso"), "timeout_seconds": 60 }),
        )
        .await;
    assert_ne!(ok["status"], "timeout", "{ok}");
}

#[tokio::test]
async fn bad_timeout_seconds_is_a_usage_error_for_the_other_tools() {
    let mut cl = Client::start().await;
    let order = example_path("order.uso");
    for bad in [json!(0), json!(-2)] {
        for (tool, args) in [
            (
                "trace_check",
                json!({ "path": order, "log_path": conformance_log("order-ok.json"), "timeout_seconds": bad }),
            ),
            ("simulate", json!({ "path": order, "timeout_seconds": bad })),
            ("testgen", json!({ "path": order, "timeout_seconds": bad })),
            (
                "enabled_actions",
                json!({ "path": order, "command": "0", "timeout_seconds": bad }),
            ),
        ] {
            let r = cl.tool(tool, args).await;
            assert_eq!(r["ok"], false, "{tool}: {r}");
            assert_eq!(r["errors"][0]["kind"], "usage", "{tool}: {r}");
        }
    }
    let r = cl.tool("check", json!({ "source": EXPLORE_SPEC })).await;
    let id = r["results"][0]["result_id"].as_str().unwrap().to_string();
    let e = cl
        .tool(
            "explore",
            json!({ "result_id": id, "op": "new_config", "timeout_seconds": 0 }),
        )
        .await;
    assert_eq!(e["ok"], false, "{e}");
    assert_eq!(e["errors"][0]["kind"], "usage");
}

#[tokio::test]
async fn list_commands_lists_examples_with_tests() {
    let mut cl = Client::start().await;
    let src = "sig A {}\n\
        test expect {\n  t1: { some A } for 2 is sat\n}\n\
        example fits is { some A } for { A = `A0 }\n";
    let r = cl.tool("list_commands", json!({ "source": src })).await;
    let t = r["file"]["tests"].as_array().unwrap();
    assert_eq!(t.len(), 2, "{r}");
    assert_eq!(t[0]["name"], "t1");
    assert_eq!(t[0]["expect"], "sat");
    assert_eq!(t[1]["name"], "fits");
    assert_eq!(t[1]["expect"], "example");
    // test ツールが実行する件数と一致する
    let r = cl.tool("test", json!({ "source": src })).await;
    assert_eq!(r["tests"].as_array().unwrap().len(), 2);
}

const REQ_SPEC: &str = "\
enum S { A, B }
sig O { var s: one S }
init { all o: O | o.s = A }
action go[o: O] { o.s = A  o.s' = B }
assert Fin { always all o: O | o.s = B implies always o.s = B }
run r1 { some O } for 2
";

fn req_table(rows: &[&str]) -> String {
    let mut s = String::from(
        "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n",
    );
    for r in rows {
        s.push_str(r);
        s.push('\n');
    }
    s
}

#[tokio::test]
async fn req_check_matches_requirements_to_the_spec() {
    let mut cl = Client::start().await;
    let ok = req_table(&[
        "| REQ-1 | 始まりは A | 構造 | init | run r1 | |",
        "| REQ-2 | B のまま | 安全性 | Fin | run r1 | |",
    ]);
    let r = cl
        .tool(
            "req_check",
            json!({ "requirements": ok, "source": REQ_SPEC }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["schema_version"], "0.1");
    assert_eq!(r["requirements"].as_array().unwrap().len(), 2);
    assert_eq!(r["requirements"][0]["kind"], "構造");
    assert_eq!(r["issues"], json!([]));
    assert_eq!(r["diagnostics"], json!([]));

    // 問題: 名前がない（E1004・エラー）、あいまいな語（E1009・注意）
    let bad = req_table(&[
        "| REQ-1 | 適切に動く | 安全性 | Nope | run r1 | |",
        "| REQ-2 | B のまま | 安全性 | Fin | run r1 | |",
    ]);
    let r = cl
        .tool(
            "req_check",
            json!({ "requirements": bad, "source": REQ_SPEC }),
        )
        .await;
    assert_eq!(r["ok"], false);
    let issues = r["issues"].as_array().unwrap();
    let e = issues.iter().find(|i| i["code"] == "E1004").unwrap();
    assert_eq!(e["severity"], "error");
    assert_eq!(e["id"], "REQ-1");
    assert!(e["line"].as_u64().unwrap() >= 5);
    let w = issues.iter().find(|i| i["code"] == "E1009").unwrap();
    assert_eq!(w["severity"], "warning");

    // 注意だけなら ok
    let notice = req_table(&["| REQ-1 | B のまま | 安全性 | Fin | | |"]);
    let r = cl
        .tool(
            "req_check",
            json!({ "requirements": notice, "source": REQ_SPEC }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["issues"][0]["code"], "E1008");

    // 要件の表がない（E1001）
    let r = cl
        .tool(
            "req_check",
            json!({ "requirements": "# 何もない", "source": REQ_SPEC }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["issues"][0]["code"], "E1001");

    // 仕様の誤りは diagnostics に
    let r = cl
        .tool(
            "req_check",
            json!({ "requirements": ok, "source": "sig A {" }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert!(!r["diagnostics"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn req_check_reads_files_and_derives_the_sibling_spec() {
    let dir = std::env::temp_dir().join(format!("uso800-mcp-req-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.uso"), REQ_SPEC).unwrap();
    let req = dir.join("t.requirements.md");
    std::fs::write(
        &req,
        req_table(&["| REQ-1 | B のまま | 安全性 | Fin | run r1 | |"]),
    )
    .unwrap();
    let mut cl = Client::start().await;
    let r = cl
        .tool(
            "req_check",
            json!({ "requirements_path": req.to_str().unwrap() }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    // 仕様を省いて、名前も X.requirements.md の形でないときは、入力の誤り
    let other = dir.join("notes.md");
    std::fs::write(
        &other,
        req_table(&["| REQ-1 | a | 安全性 | Fin | run r1 | |"]),
    )
    .unwrap();
    let r = cl
        .tool(
            "req_check",
            json!({ "requirements_path": other.to_str().unwrap() }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "E0002");
    // どちらも渡さない
    let r = cl.tool("req_check", json!({ "source": REQ_SPEC })).await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "E0002");
    // 要件ファイルが読めない
    let r = cl
        .tool(
            "req_check",
            json!({ "requirements_path": dir.join("none.requirements.md").to_str().unwrap() }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "E0001");
}

#[tokio::test]
async fn diff_spec_compares_fairness() {
    let mut cl = Client::start().await;
    let weak = "sig S {}\nvar sig Q in S {}\naction put[s: S] { not (s in Q)  Q' = Q + s }\n";
    let fair = weak.replace("action put", "fair action put");
    let strong = weak.replace("action put", "strong fair action put");
    let any = weak.replace("action put", "fair any action put");
    // 足す
    let r = cl
        .tool("diff_spec", json!({ "before": weak, "after": fair }))
        .await;
    let it = &r["items"][0];
    assert_eq!(
        (
            it["kind"].as_str(),
            it["name"].as_str(),
            it["change"].as_str()
        ),
        (Some("fair"), Some("put"), Some("added")),
        "{r}"
    );
    assert_eq!(it["risk"], "assumption_added");
    assert_eq!(r["summary"]["needs_approval"], true);
    // 外す
    let r = cl
        .tool("diff_spec", json!({ "before": fair, "after": weak }))
        .await;
    assert_eq!(r["items"][0]["change"], "removed");
    assert!(r["items"][0]["risk"].is_null());
    assert_eq!(r["summary"]["needs_approval"], false);
    // 弱い → 強い、強い → 弱い
    let r = cl
        .tool("diff_spec", json!({ "before": fair, "after": strong }))
        .await;
    assert_eq!(r["items"][0]["classification"], "stronger", "{r}");
    assert_eq!(r["items"][0]["risk"], "assumption_strengthened");
    let r = cl
        .tool("diff_spec", json!({ "before": strong, "after": fair }))
        .await;
    assert_eq!(r["items"][0]["classification"], "weaker", "{r}");
    assert!(r["items"][0]["risk"].is_null());
    // any → 組ごと
    let r = cl
        .tool("diff_spec", json!({ "before": any, "after": fair }))
        .await;
    assert_eq!(r["items"][0]["classification"], "stronger", "{r}");
    // 操作ごと消える
    let gone = "sig S {}\nvar sig Q in S {}\n";
    let r = cl
        .tool("diff_spec", json!({ "before": fair, "after": gone }))
        .await;
    assert_eq!(r["items"][0]["kind"], "fair", "{r}");
    assert_eq!(r["items"][0]["change"], "removed");
    assert_eq!(r["summary"]["needs_approval"], false);
    // 新しい fair の操作
    let r = cl
        .tool("diff_spec", json!({ "before": gone, "after": fair }))
        .await;
    assert_eq!(r["items"][0]["change"], "added", "{r}");
    assert_eq!(r["summary"]["needs_approval"], true);
}

// ---- formalize_*（Round F。docs/spec/formalize.md） ----

const FZ_SPEC: &str = "
sig Book { var holder: lone Member }
sig Member {}
init { no Book.holder }
action borrow[b: Book, m: Member] { no b.holder  b.holder' = m }
action giveBack[b: Book] { some b.holder  no b.holder' }
pred Eventually { always all b: Book | some b.holder implies eventually no b.holder }
pred Next { always all b: Book | some b.holder implies after no b.holder }
";

#[tokio::test]
async fn formalize_compare_returns_distinguishing_examples() {
    let mut cl = Client::start().await;
    let r = cl
        .tool(
            "formalize_compare",
            json!({ "source": FZ_SPEC, "candidates": ["Eventually", "Next"], "scope": "2 but 4 steps" }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["pairs"][0]["relation"], "b_stronger", "{r}");
    let w = &r["witnesses"][0];
    assert_eq!(w["accepted_by"], json!(["Eventually"]));
    assert_eq!(w["rejected_by"], json!(["Next"]));
    assert_eq!(w["result"]["status"], "violation");
    assert!(w["result"]["result"]["trace"].is_object(), "{w}");
    assert!(
        w["question"]
            .as_str()
            .unwrap()
            .contains("要件を満たしていますか")
    );
    // 式で渡す候補と、同じ意味のまとまり
    let r = cl
        .tool(
            "formalize_compare",
            json!({ "source": FZ_SPEC, "candidates": ["Next"],
                    "formulas": ["always all b: Book | some b.holder implies after no b.holder"],
                    "scope": "2 but 3 steps" }),
        )
        .await;
    assert_eq!(r["groups"], json!([["Next", "F1"]]), "{r}");
    assert_eq!(r["witnesses"], json!([]));
    // 候補の誤り
    let r = cl
        .tool(
            "formalize_compare",
            json!({ "source": FZ_SPEC, "candidates": ["Nope", "Next"] }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["issues"][0]["code"], "E1201");
    // 時間の上限: 打ち切った組は unknown（E1207）。正でない値は E0002
    let r = cl
        .tool(
            "formalize_compare",
            json!({ "source": FZ_SPEC, "candidates": ["Eventually", "Next"], "timeout_seconds": 0.000001 }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["timed_out"], true);
    assert_eq!(r["pairs"][0]["relation"], "unknown");
    let r = cl
        .tool(
            "formalize_compare",
            json!({ "source": FZ_SPEC, "candidates": ["Eventually", "Next"], "timeout_seconds": -1 }),
        )
        .await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "E0002", "{r}");
}

#[tokio::test]
async fn formalize_draft_and_import() {
    let mut cl = Client::start().await;
    let req = req_table(&[
        "| REQ-1 | 始まりは A | 構造 | init | run r1 | |",
        "| REQ-2 | B のまま | 安全性 | Fin, Stay | test stays | |",
    ]);
    let r = cl
        .tool(
            "formalize_draft",
            json!({ "requirements": req, "source": REQ_SPEC }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    let names: Vec<&str> = r["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Stay", "stays"], "{r}");
    assert!(r["existing"].as_array().unwrap().contains(&json!("init")));
    assert!(r["text"].as_str().unwrap().contains("assert Stay"));
    let r = cl
        .tool(
            "formalize_import",
            json!({ "input": "CREATE TABLE a (id INT PRIMARY KEY);\nCREATE TABLE b (id INT PRIMARY KEY, a_id INT NOT NULL REFERENCES a(id));", "format": "sql" }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["text"].as_str().unwrap().contains("a: one A"), "{r}");
    let r = cl.tool("formalize_import", json!({ "input": "{}" })).await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "E0002", "{r}");
}
