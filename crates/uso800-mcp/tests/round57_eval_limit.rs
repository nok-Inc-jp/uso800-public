//! Round 57（U1）: 上限超過（E0901）で解がない結果の `eval` が、理由を言う。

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

// Round 57（U1）: 上限超過（E0901）で解がない結果の `eval` が、理由を言う。
#[tokio::test]
async fn eval_on_resource_limit_result_says_why() {
    let mut cl = Client::start().await;
    let src = "sig A { r: A -> A }\nrun Big { } for 200 A\n";
    let r = cl.tool("check", json!({ "source": src })).await;
    let x = &r["results"][0];
    assert_eq!(x["status"], "resource_limit", "{x}");
    let id = x["result_id"].as_str().expect("result_id");
    let e = cl
        .tool("eval", json!({ "result_id": id, "expr": "A" }))
        .await;
    assert_eq!(e["ok"], false, "{e}");
    assert_eq!(e["errors"][0]["kind"], "no_solution");
    let m = e["errors"][0]["message"].as_str().unwrap();
    assert!(
        m.contains("[E0901]") && m.contains("200^3") && m.contains("`r`"),
        "{m}"
    );
    let en = e["errors"][0]["message_en"].as_str().unwrap();
    assert!(en.contains("Reason: [E0901]"), "{en}");
}
