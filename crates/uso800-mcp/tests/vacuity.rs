//! MCP の `check` の前提の空振りの確認（`vacuity`・E0353。`no_vacuity`。Round 31）。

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

const SPEC: &str = "\
sig W { id: one Int }
pred Unique { some W and all disj a: W, b: W | a.id != b.id }
assert Vac { Unique implies all w: W | w.id = w.id }
check Vac for 3 W
";

#[tokio::test]
async fn check_reports_vacuous_antecedent_and_no_vacuity_turns_it_off() {
    let mut cl = Client::start().await;
    let r = cl.tool("check", json!({ "source": SPEC })).await;
    let x = &r["results"][0];
    assert_eq!(x["status"], "ok", "{x}");
    assert_eq!(x["vacuity"]["vacuous"], true, "{x}");
    assert_eq!(x["vacuity"]["antecedent"], "Unique", "{x}");
    assert_eq!(x["diagnostics"][0]["code"], "E0353", "{x}");
    let r = cl
        .tool("check", json!({ "source": SPEC, "no_vacuity": true }))
        .await;
    let x = &r["results"][0];
    assert_eq!(x["status"], "ok", "{x}");
    assert!(x.get("vacuity").is_none(), "{x}");
}

// ---- Round 45: no_overflow_check・no_fairness ----

const OVERFLOW: &str = "\
some sig D { n: one Int }
assert Small { all a, b: D | a.n >= 0 and b.n >= 0 implies plus[a.n, b.n] <= 7 }
check Small for 3 D, 4 bits
";

fn codes(x: &Value) -> Vec<String> {
    x["diagnostics"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| d["code"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn no_overflow_check_turns_off_e0333_and_no_vacuity_does_not() {
    let mut cl = Client::start().await;
    let r = cl.tool("check", json!({ "source": OVERFLOW })).await;
    let x = &r["results"][0];
    assert_eq!(x["status"], "ok", "{x}");
    assert!(codes(x).contains(&"E0333".to_string()), "{x}");
    // no_vacuity は、桁あふれの確認を止めない
    let r = cl
        .tool("check", json!({ "source": OVERFLOW, "no_vacuity": true }))
        .await;
    assert!(
        codes(&r["results"][0]).contains(&"E0333".to_string()),
        "{r}"
    );
    // no_overflow_check で止まる
    let r = cl
        .tool(
            "check",
            json!({ "source": OVERFLOW, "no_overflow_check": true }),
        )
        .await;
    let x = &r["results"][0];
    assert_eq!(x["status"], "ok", "{x}");
    assert!(!codes(x).contains(&"E0333".to_string()), "{x}");
}

const FAIR: &str = "\
enum Phase { Idle, Done }
one sig J { var ph: one Phase }
init { J.ph = Idle }
fair action finish[j: J] { j.ph = Idle  j.ph' = Done }
assert Terminates { eventually J.ph = Done }
check Terminates for 2, 6 steps
";

#[tokio::test]
async fn no_fairness_drops_the_fairness_assumption_for_that_call_only() {
    let mut cl = Client::start().await;
    let r = cl.tool("check", json!({ "source": FAIR })).await;
    let x = &r["results"][0];
    assert_eq!(x["status"], "ok", "{x}");
    assert_eq!(x["bounds"]["fairness"][0]["action"], "finish", "{x}");
    let r = cl
        .tool("check", json!({ "source": FAIR, "no_fairness": true }))
        .await;
    let x = &r["results"][0];
    assert_eq!(x["status"], "violation", "{x}");
    assert!(x["bounds"].get("fairness").is_none(), "{x}");
    // 次の呼び出しには残らない
    let r = cl.tool("check", json!({ "source": FAIR })).await;
    assert_eq!(r["results"][0]["status"], "ok", "{r}");
}
