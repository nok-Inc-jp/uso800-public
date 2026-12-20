//! MCP と部分インスタンス（`inst`。Round 26）: `check` の結果の `bounds.inst`、`explore`、`lean_export`（E0614）、
//! スコープの上書き（`bounds`）との食い違い。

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

    async fn call_raw(&mut self, name: &str, args: Value) -> Value {
        let r = self
            .request("tools/call", json!({ "name": name, "arguments": args }))
            .await;
        r["structuredContent"].clone()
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
enum St { Idle, Busy, Done }
sig Job { var st: one St }
init { all j: Job | j.st = Idle }
action start[j: Job] { j.st = Idle  j.st' = Busy }
action finish[j: Job] { j.st = Busy  j.st' = Done }
inst Pair { Job = `j1 + `j2\n st ni `j1 -> Idle }
run { eventually all j: Job | j.st = Done } for 3, 8 steps, inst Pair
check { always all j: Job | j.st != Done } for 3, 8 steps, inst Pair
";

#[tokio::test]
async fn check_explore_and_lean_with_inst() {
    let mut cl = Client::start().await;
    let r = cl.tool("check", json!({ "source": SPEC })).await;
    assert_eq!(r["ok"], true, "{r}");
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["status"], "sat");
    assert_eq!(results[1]["status"], "violation");
    for x in results {
        assert_eq!(x["bounds"]["inst"]["name"], "Pair", "{x}");
        assert_eq!(x["bounds"]["inst"]["atoms"], json!(["j1", "j2"]));
    }
    // 探索（同じ境界のうえで探す）
    let id = results[0]["result_id"].as_str().expect("result_id");
    let e = cl
        .tool(
            "explore",
            json!({ "result_id": id, "op": "fork", "k": 1, "count": 2 }),
        )
        .await;
    assert_eq!(e["ok"], true, "{e}");
    assert!(e["found"].as_u64().unwrap() >= 1, "{e}");
    // Lean には書き出さない（E0614）
    let l = cl.tool("lean_export", json!({ "source": SPEC })).await;
    assert_eq!(l["ok"], true, "{l}");
    let warns = l["warnings"].to_string();
    assert!(warns.contains("E0614"), "{warns}");
    // スコープの上書きが inst と食い違えば、理由つきで止まる（resource_limit ではなく、診断）
    let r = cl
        .tool(
            "check",
            json!({ "source": SPEC, "command": 0, "bounds": { "scopes": { "Job": 1 } } }),
        )
        .await;
    let x = &r["results"][0];
    assert_eq!(x["status"], "resource_limit", "{x}");
    assert_eq!(x["diagnostics"][0]["code"], "E0901", "{x}");
    assert!(
        x["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Job")
    );
}

#[tokio::test]
async fn unknown_inst_is_a_diagnostic() {
    let mut cl = Client::start().await;
    let r = cl
        .tool(
            "parse",
            json!({ "source": "sig A {}\ninst Small { A ni `a }\nrun {} for inst Smal\n" }),
        )
        .await;
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["diagnostics"][0]["code"], "E0303");
}

// ---- inst_from（外の JSON の部分インスタンス。Round 31）・cover・weight・loop_state ----

const GRAPH: &str = "\
sig Mod { imports: set Mod }
assert NoSelf { no m: Mod | m in m.imports }
check NoSelf for 4
";

#[tokio::test]
async fn check_with_inst_from_inline_and_path() {
    let mut cl = Client::start().await;
    let g = json!({
        "sigs": { "Mod": ["a", "b"] },
        "fields": { "imports": [["a", "b"]] }
    });
    let r = cl
        .tool("check", json!({ "source": GRAPH, "inst_from": g }))
        .await;
    assert_eq!(r["ok"], true, "{r}");
    let x = &r["results"][0];
    assert_eq!(x["status"], "ok", "{x}");
    assert_eq!(x["bounds"]["inst"]["name"], "inst_from_json");
    // 自分への import を足した JSON は反例になる
    let bad = json!({ "sigs": { "Mod": ["a"] }, "fields": { "imports": [["a", "a"]] } });
    let r = cl
        .tool("check", json!({ "source": GRAPH, "inst_from": bad }))
        .await;
    assert_eq!(r["results"][0]["status"], "violation", "{r}");
    // ファイルから
    let dir = std::env::temp_dir().join(format!("uso800-mcp-inst-from-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("g.json");
    std::fs::write(&p, bad.to_string()).unwrap();
    let r = cl
        .tool(
            "check",
            json!({ "source": GRAPH, "inst_from_path": p.to_string_lossy() }),
        )
        .await;
    assert_eq!(r["results"][0]["status"], "violation", "{r}");
    // 両方は使えない・形の誤りは E0360
    let r = cl
        .tool(
            "check",
            json!({ "source": GRAPH, "inst_from": bad, "inst_from_path": p.to_string_lossy() }),
        )
        .await;
    assert_eq!(r["ok"], false, "{r}");
    let r = cl
        .tool(
            "check",
            json!({ "source": GRAPH, "inst_from": { "sigs": { "Mod": ["a-b"] } } }),
        )
        .await;
    assert_eq!(r["ok"], false, "{r}");
    assert!(r.to_string().contains("E0360"), "{r}");
}

const JOBS: &str = "\
enum St { Idle, Busy, Done }
sig Job { var st: one St }
init { all j: Job | j.st = Idle }
action start[j: Job] { j.st = Idle  j.st' = Busy }
action finish[j: Job] { j.st = Busy  j.st' = Done }
action reset[j: Job] { j.st = Done  j.st' = Idle }
run { eventually some j: Job | j.st = Done } for 1, 6 steps
";

#[tokio::test]
async fn loop_state_cover_and_weight_tools() {
    let mut cl = Client::start().await;
    let r = cl
        .tool("check", json!({ "source": JOBS, "loop_state": true }))
        .await;
    let t = &r["results"][0]["result"]["trace"];
    assert_eq!(
        t["loop_state"]["i"],
        t["states"].as_array().unwrap().len(),
        "{t}"
    );
    let r = cl.tool("check", json!({ "source": JOBS })).await;
    assert!(
        r["results"][0]["result"]["trace"]
            .get("loop_state")
            .is_none()
    );
    // testgen の cover
    let g = cl
        .tool(
            "testgen",
            json!({ "source": JOBS, "count": 1, "steps": 5, "cover": ["reset"] }),
        )
        .await;
    assert_eq!(g["ok"], true, "{g}");
    let cov = &g["result"]["coverage"];
    assert_eq!(cov["cover"], json!(["reset"]), "{g}");
    assert!(cov["unmet"].is_null(), "{cov}");
    // simulate の cover・weight
    let s = cl
        .tool(
            "simulate",
            json!({ "source": JOBS, "runs": 10, "steps": 8, "cover": ["reset"], "weight": { "start": 3 } }),
        )
        .await;
    assert_eq!(s["ok"], true, "{s}");
    assert_eq!(
        s["result"]["result"]["coverage"]["cover"],
        json!(["reset"]),
        "{s}"
    );
    let start = s["result"]["result"]["stats"]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "start")
        .unwrap()
        .clone();
    assert_eq!(start["weight"], 3);
}

/// Round 42: MCP の `check` の `permute_labels`、`eval` の値の `inst_name`。
#[tokio::test]
async fn permute_labels_and_eval_inst_name() {
    let mut cl = Client::start().await;
    let r = cl
        .tool(
            "check",
            json!({ "source": SPEC, "command": 0, "permute_labels": 5 }),
        )
        .await;
    let perms = r["results"][0]["label_permutations"].as_array().unwrap();
    assert_eq!(perms.len(), 1, "{r}"); // 原子 2 つの並べ替えは入れ替えの 1 通りだけ
    // 付けなければ出ない
    let r0 = cl
        .tool("check", json!({ "source": SPEC, "command": 0 }))
        .await;
    assert!(r0["results"][0].get("label_permutations").is_none());
    // 範囲の外は使い方の誤り
    let r = cl
        .call_raw(
            "check",
            json!({ "source": SPEC, "command": 0, "permute_labels": 0 }),
        )
        .await;
    assert!(r.to_string().contains("permute_labels"), "{r}");
    // eval の値の原子に inst_name
    let id = r0["results"][0]["result_id"].as_str().unwrap();
    let e = cl
        .tool("eval", json!({ "result_id": id, "expr": "Job" }))
        .await;
    assert_eq!(e["ok"], true, "{e}");
    let v = e["value"].to_string();
    assert!(v.contains("\"inst_name\":\"j1\""), "{v}");
    assert!(v.contains("\"inst_name\":\"j2\""), "{v}");
}
