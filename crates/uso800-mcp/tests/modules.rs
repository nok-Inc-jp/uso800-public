//! MCP の `source`・`path` と、モジュール（`open`。Round 16）。CLI と同じ解決をすること
//! （CLI 側は `crates/uso800-cli/tests/modules.rs`）。
//!
//! - `path`: 仕様のファイルからの相対パスでほかのファイルを開く
//! - `source`: 標準ライブラリはそのまま使える。ほかのファイルは、サーバーを動かしているフォルダ（cwd）からの相対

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

fn case(rel: &str) -> String {
    format!(
        "{}/../uso800-core/tests/modules/{rel}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn statuses(r: &Value) -> Vec<String> {
    r["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["status"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn open_resolution_in_path_and_source() {
    let mut cl = Client::start().await;
    // path: 相対パスのファイル（lib/shapes・lib/deep/inner・lib/deep/sibling）を開く。CLI も同じ答えになる
    let r = cl
        .tool("check", json!({ "path": case("relative/main.uso") }))
        .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(statuses(&r), ["ok", "ok", "sat"], "{r}");
    // 引数つきのモジュール・別名・順序（別のフォルダ）
    let r = cl
        .tool("check", json!({ "path": case("param/main.uso") }))
        .await;
    assert_eq!(statuses(&r), ["ok", "ok", "ok", "sat"], "{r}");
    // path の誤りは、仕様のエラーと同じ形（診断）
    for (rel, code) in [
        ("missing/main.uso", "E0801"),
        ("cycle/main.uso", "E0802"),
        ("private_bad/main.uso", "E0805"),
    ] {
        let r = cl.tool("parse", json!({ "path": case(rel) })).await;
        assert_eq!(r["ok"], false, "{rel}: {r}");
        assert_eq!(r["diagnostics"][0]["code"], code, "{rel}: {r}");
        assert!(r["diagnostics"][0]["message_en"].as_str().unwrap().len() > 3);
    }
    // source: 標準ライブラリはそのまま使える（ファイルは要らない）
    let src = "open util/ordering[A]\nsig A {}\ncheck { all a: A | a != last implies lt[a, a >> next] } for 4\nrun { #A = 3 } for 3\n";
    let r = cl.tool("check", json!({ "source": src })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(statuses(&r), ["ok", "sat"], "{r}");
    let r = cl.tool("list_commands", json!({ "source": src })).await;
    assert_eq!(r["file"]["ok"], true, "{r}");
    assert_eq!(r["file"]["commands"].as_array().unwrap().len(), 2, "{r}");
    // source の相対パスは cwd から。cwd を（このテストの中だけで）モジュールのあるフォルダにする
    let dir = case("relative");
    let old = std::env::current_dir().unwrap();
    let src = "open lib/shapes\ncheck { all s: Shape | s.sides in Side }\n";
    let r = cl.tool("parse", json!({ "source": src })).await;
    assert_eq!(r["ok"], false, "cwd にファイルがないとき: {r}");
    assert_eq!(r["diagnostics"][0]["code"], "E0801");
    std::env::set_current_dir(&dir).unwrap();
    let r = cl.tool("check", json!({ "source": src })).await;
    std::env::set_current_dir(old).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(statuses(&r), ["ok"], "{r}");
}
