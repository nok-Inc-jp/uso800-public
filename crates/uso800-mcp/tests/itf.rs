//! MCP の `trace_check`・`testgen` の ITF の入出力（Round 19。docs/spec/conformance.md 12 章）。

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

    async fn tool(&mut self, name: &str, args: Value) -> Value {
        let r = self
            .request("tools/call", json!({ "name": name, "arguments": args }))
            .await;
        assert_ne!(r["isError"], json!(true), "{name}: {r}");
        r["structuredContent"].clone()
    }
}

fn order() -> String {
    std::fs::read_to_string(format!(
        "{}/../../examples/order.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[tokio::test]
async fn testgen_itf_cases_go_back_through_trace_check() {
    let mut cl = Client::start().await;
    let g = cl
        .tool(
            "testgen",
            json!({ "source": order(), "format": "itf", "count": 3, "steps": 4 }),
        )
        .await;
    assert_eq!(g["ok"], true, "{g}");
    let cases = g["result"]["cases"].as_array().unwrap();
    let itfs = g["itf"].as_array().unwrap();
    assert_eq!(cases.len(), itfs.len());
    assert!(!itfs.is_empty());
    let mut n_accept = 0;
    for (c, t) in cases.iter().zip(itfs) {
        assert_eq!(t["id"], c["id"]);
        assert!(t["itf"]["vars"].is_array() && t["itf"]["states"].is_array());
        if c["expect"] == "accept" {
            n_accept += 1;
            let r = cl
                .tool("trace_check", json!({ "source": order(), "itf": t["itf"] }))
                .await;
            assert_eq!(r["status"], "conforms", "{r}");
            assert_eq!(r["result"]["bounds"]["complete"], false);
        }
    }
    assert!(n_accept >= 1);
    // format を付けなければ itf は出ない
    let g = cl.tool("testgen", json!({ "source": order() })).await;
    assert!(g.get("itf").is_none() || g["itf"].is_null());
}

#[tokio::test]
async fn trace_check_itf_with_map_and_errors() {
    let mut cl = Client::start().await;
    let st = |s: &str, act: &str| {
        json!({
            "status": { "#map": [["o1", s]] },
            "mbt::actionTaken": act,
            "mbt::nondetPicks": { "o": "o1" }
        })
    };
    let itf = json!({
        "vars": ["status", "mbt::actionTaken", "mbt::nondetPicks"],
        "states": [ st("Unpaid", "init"), st("Paid", "pay"), st("Shipped", "ship") ]
    });
    let map = json!({ "sigs": { "Order": ["o1"], "Item": ["i1"] } });
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order(), "itf": itf, "itf_map": map }),
        )
        .await;
    assert_eq!(r["status"], "conforms", "{r}");
    assert_eq!(r["result"]["result"]["checked"]["actions_given"], true);
    // 間違い: Unpaid から ship
    let bad = json!({
        "vars": ["status", "mbt::actionTaken", "mbt::nondetPicks"],
        "states": [ st("Unpaid", "init"), st("Shipped", "ship") ]
    });
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order(), "itf": bad, "itf_map": map }),
        )
        .await;
    assert_eq!(r["status"], "diverges", "{r}");
    assert_eq!(r["result"]["result"]["divergence"]["kind"], "transition");
    // 対応のない変数は invalid_log（E0721）
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order(), "itf": { "vars": ["zzz"], "states": [{ "zzz": 1 }] } }),
        )
        .await;
    assert_eq!(r["status"], "invalid_log", "{r}");
    assert_eq!(r["result"]["diagnostics"][0]["code"], "E0721");
    // 入力は 1 つだけ
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order(), "itf": itf, "log": {} }),
        )
        .await;
    assert_eq!(r["ok"], false);
    let r = cl
        .tool(
            "trace_check",
            json!({ "source": order(), "itf_map": map, "log": {} }),
        )
        .await;
    assert_eq!(r["ok"], false);
}
