//! MCP の `check` と、設計の詳細化（`refines`・`check refinement`。Round 29）。
//! CLI（`crates/uso800-cli/tests/refines_cmd.rs`）と同じ責務ごとの結果が、`path` でも返る。

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};

struct Client {
    w: WriteHalf<DuplexStream>,
    r: BufReader<ReadHalf<DuplexStream>>,
    next: u64,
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
        };
        cl.request(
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

    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .await;
        loop {
            let mut line = String::new();
            let n = tokio::time::timeout(
                std::time::Duration::from_secs(300),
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

    async fn tool(&mut self, name: &str, args: Value) -> Value {
        let r = self
            .request("tools/call", json!({ "name": name, "arguments": args }))
            .await;
        assert_ne!(r["isError"], json!(true), "{name}: {r}");
        r["structuredContent"].clone()
    }
}

fn example() -> String {
    format!(
        "{}/../../examples/design/order-2phase.uso",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[tokio::test]
async fn check_refinement_by_path_returns_one_result_per_obligation() {
    let mut cl = Client::start().await;
    let r = cl.tool("check", json!({ "path": example() })).await;
    assert_eq!(r["ok"], true, "{r}");
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 15, "{r}");
    assert!(results.iter().all(|x| x["status"] == "ok"), "{r}");
    let kinds: std::collections::BTreeSet<&str> = results
        .iter()
        .map(|x| x["refinement"]["obligation"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        ["EN", "GRD", "INIT", "INV", "SIM"]
    );
}

#[tokio::test]
async fn a_broken_design_returns_the_obligation_and_the_action_pair() {
    // 抽象の仕様（order.uso）と並べた一時フォルダに、出荷のガードをゆるめた設計を置く
    let dir = std::env::temp_dir().join(format!("uso800-mcp-refines-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let abs = std::fs::read_to_string(format!(
        "{}/../../examples/design/order.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    std::fs::write(dir.join("order.uso"), abs).unwrap();
    let src = std::fs::read_to_string(example()).unwrap();
    let bad = src.replace(
        "action ship[o: Order]    { o.cs = CCaptured ",
        "action ship[o: Order]    { o.cs in CUnpaid + CCaptured ",
    );
    assert_ne!(src, bad);
    let f = dir.join("bad.uso");
    std::fs::write(&f, bad).unwrap();
    let mut cl = Client::start().await;
    let r = cl
        .tool(
            "check",
            json!({ "path": f.to_string_lossy(), "command": "refine/GRD/ship@A.ship" }),
        )
        .await;
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 1, "{r}");
    assert_eq!(results[0]["status"], "violation", "{r}");
    let rf = &results[0]["refinement"];
    assert_eq!(rf["obligation"], "GRD");
    assert_eq!(rf["concrete_action"], "ship");
    assert_eq!(rf["abstract_action"], "A/ship");
    assert!(rf["abstract_before"].is_array());
}
