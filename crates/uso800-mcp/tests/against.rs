//! MCP の `test` ツールの `against`・`against_path`・`mutants`・`seed`（Round 26）と、`diff_spec` との突き合わせ。
//!
//! 突き合わせ: 参照の仕様の `invariant`・`init` を種で決まる変異で変えた仕様と、参照の仕様の対（静的・時相）について、
//! `diff_spec` が「項目がすべて `same_in_scope`」と言ったなら、仕様のテストはすべて参照と一致していなければならない
//! （テストのスコープは `diff_spec` の既定の範囲の中）。

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};
use uso800_core::against::mutants;
use uso800_core::typeck;
use uso800_mcp::engine::{DiffArgs, Engine, TestArgs};

fn path(rel: &str) -> String {
    format!(
        "{}/../uso800-core/tests/against/{rel}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(path(rel)).unwrap()
}

fn against(spec: &str, reference: &str) -> Value {
    let out = Engine::new().test(&TestArgs {
        source: Some(spec.to_string()),
        against: Some(reference.to_string()),
        ..Default::default()
    });
    serde_json::to_value(&out).unwrap()
}

// ---- 出力 ----

#[test]
fn against_text_and_path_give_the_same_report() {
    let (spec, reference) = (read("static/weaker.uso"), read("static/reference.uso"));
    let by_text = against(&spec, &reference);
    assert_eq!(by_text["ok"], true, "{by_text}");
    assert_eq!(
        by_text["summary"],
        json!({ "pass": 6, "fail": 2, "skipped": 0 })
    );
    assert_eq!(by_text["tests"], json!([]));
    let a = &by_text["against"];
    assert_eq!(a["status"], "ok");
    assert_eq!(a["summary"]["disagree"], 3);
    let t = a["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "ownerAlwaysReads")
        .unwrap();
    assert_eq!(t["verdict"], "disagree");
    assert_eq!(t["direction"], "spec_allows_more");
    assert_eq!(t["witness"]["side"], "spec");
    // パスで渡しても、ファイル名以外は同じ
    let by_path = serde_json::to_value(Engine::new().test(&TestArgs {
        path: Some(path("static/weaker.uso")),
        against_path: Some(path("static/reference.uso")),
        ..Default::default()
    }))
    .unwrap();
    assert_eq!(by_path["against"]["summary"], a["summary"]);
    assert_eq!(by_path["against"]["spec"], path("static/weaker.uso"));
    assert_eq!(
        by_path["against"]["reference"],
        path("static/reference.uso")
    );
}

#[test]
fn mutants_and_seed_through_the_tool() {
    let (spec, reference) = (read("mut/strong.uso"), read("mut/reference.uso"));
    let run = |seed: Option<u64>| {
        serde_json::to_value(Engine::new().test(&TestArgs {
            source: Some(spec.clone()),
            against: Some(reference.clone()),
            mutants: Some(8),
            seed,
            ..Default::default()
        }))
        .unwrap()
    };
    let a = run(Some(3));
    let m = &a["against"]["mutation"];
    assert_eq!(m["tested"], 8, "{a}");
    assert_eq!(m["seed"], 3);
    assert_eq!(m["baseline_tests"], 15);
    assert_eq!(run(Some(3)), a, "同じ種なら同じ");
    assert_ne!(run(Some(4))["against"]["mutation"]["mutants"], m["mutants"]);
}

#[test]
fn usage_errors_are_diagnostics() {
    let (spec, reference) = (read("static/identical.uso"), read("static/reference.uso"));
    let first_code = |a: TestArgs| -> (bool, String) {
        let v = serde_json::to_value(Engine::new().test(&a)).unwrap();
        (
            v["ok"].as_bool().unwrap(),
            v["diagnostics"][0]["code"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        )
    };
    let base = TestArgs {
        source: Some(spec.clone()),
        against: Some(reference.clone()),
        ..Default::default()
    };
    // against と against_path の両方
    assert_eq!(
        first_code(TestArgs {
            against_path: Some(path("static/reference.uso")),
            ..base.clone()
        }),
        (false, "E0002".to_string())
    );
    // mutants・seed だけ
    for (m, s) in [(Some(3), None), (None, Some(1))] {
        assert_eq!(
            first_code(TestArgs {
                source: Some(spec.clone()),
                mutants: m,
                seed: s,
                ..Default::default()
            }),
            (false, "E0002".to_string())
        );
    }
    // mutants の範囲（E0376）
    for n in [0, 201] {
        assert_eq!(
            first_code(TestArgs {
                mutants: Some(n),
                ..base.clone()
            }),
            (false, "E0376".to_string()),
            "{n}"
        );
    }
    // 参照のファイルがない（E0001）
    assert_eq!(
        first_code(TestArgs {
            source: Some(spec.clone()),
            against_path: Some("/nonexistent/ref.uso".into()),
            ..Default::default()
        }),
        (false, "E0001".to_string())
    );
    // 時間の上限が正でない
    assert_eq!(
        first_code(TestArgs {
            timeout_seconds: Some(0.0),
            ..base.clone()
        }),
        (false, "E0002".to_string())
    );
    // 仕様・参照が読めない: ok = false で、against に理由
    let v = against("sig A {\n", &reference);
    assert_eq!(v["ok"], false);
    assert_eq!(v["against"]["status"], "spec_error");
    let v = against(&spec, "sig A { f: Missing }\n");
    assert_eq!(v["ok"], false);
    assert_eq!(v["against"]["status"], "reference_error");
    assert_eq!(v["diagnostics"][0]["code"], "E0372");
}

#[test]
fn test_without_against_is_unchanged() {
    let v = serde_json::to_value(Engine::new().test(&TestArgs {
        source: Some(read("static/identical.uso")),
        ..Default::default()
    }))
    .unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["tests"].as_array().unwrap().len(), 8);
    assert!(v.get("against").is_none());
}

// ---- プロトコル越し ----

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
}

#[tokio::test]
async fn test_tool_over_the_protocol() {
    let mut cl = Client::start().await;
    let r = cl
        .request(
            "tools/call",
            json!({ "name": "test", "arguments": {
                "source": read("static/stronger.uso"),
                "against": read("static/reference.uso"),
                "mutants": 3,
            } }),
        )
        .await;
    assert_ne!(r["isError"], json!(true), "{r}");
    let v = &r["structuredContent"];
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["against"]["summary"]["disagree"], 2);
    assert_eq!(v["against"]["mutation"]["requested"], 3);
    // outputSchema に against がある
    let tools = cl.request("tools/list", json!({})).await;
    let t = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "test")
        .unwrap();
    assert!(
        t["outputSchema"]["properties"]["against"].is_object(),
        "{t}"
    );
    assert!(t["inputSchema"]["properties"]["against"].is_object());
    assert!(t["inputSchema"]["properties"]["against_path"].is_object());
    assert!(t["inputSchema"]["properties"]["mutants"].is_object());
}

// ---- diff_spec との突き合わせ ----

struct Rng(u64);

impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

/// 意味を変えない書き換え（もとの書き方 → 同じ意味の別の書き方）。`diff_spec` が同じ範囲で同じと言うはずのもの。
const REWRITES: &[(&str, &[&str])] = &[
    (
        "all u: User | u.owns in u.reads",
        &[
            "all u: User | all d: u.owns | d in u.reads",
            "all u: User | no (u.owns - u.reads)",
            "all u: User | not (some d: u.owns | not (d in u.reads))",
        ],
    ),
    (
        "no u: User | u = u.boss",
        &[
            "all u: User | u != u.boss",
            "all u: User | not (u in u.boss)",
            "no u: User | u in u.boss",
        ],
    ),
    (
        "init { no Box.items }",
        &[
            "init { all i: Item | not (i in Box.items) }",
            "init { Box.items = none }",
            "init { #Box.items = 0 }",
        ],
    ),
];

/// 書き換えを種で選んで当てる（選ばなければ元のまま）。
fn rewrite(spec: &str, rng: &mut Rng) -> String {
    let mut out = spec.to_string();
    for (orig, alts) in REWRITES {
        if !out.contains(orig) {
            continue;
        }
        assert_eq!(out.matches(orig).count(), 1, "{orig}");
        let k = rng.next(alts.len() + 1);
        if k < alts.len() {
            out = out.replace(orig, alts[k]);
        }
    }
    out
}

/// `spec` の `invariant`・`init` の変異（型検査を通るもの）を、重ならない範囲で 1〜2 個当てる。
fn mutate_facts(spec: &str, kinds: &[&str], rng: &mut Rng) -> Option<String> {
    let l = typeck::load("s.uso", spec);
    let sites: Vec<_> = mutants::candidates(spec, &l.parsed.file)
        .into_iter()
        .filter(|s| kinds.contains(&s.decl_kind))
        .filter(|s| {
            let m = mutants::apply(spec, s);
            let l = typeck::load("m.uso", &m);
            !l.has_errors() && l.model.is_some()
        })
        .collect();
    if sites.is_empty() {
        return None;
    }
    let first = sites[rng.next(sites.len())].clone();
    Some(mutants::apply(spec, &first))
}

#[test]
fn same_in_scope_by_diff_spec_means_every_test_agrees() {
    // (参照, 仕様の元（テストつき）, 変異する宣言の種類)
    let bases: Vec<(String, String, Vec<&str>)> = vec![
        (
            read("mut/reference.uso"),
            read("mut/strong.uso"),
            vec!["invariant"],
        ),
        (
            read("static/reference.uso"),
            read("static/identical.uso"),
            vec!["invariant"],
        ),
        (
            read("temporal/reference.uso"),
            read("temporal/same.uso"),
            vec!["init"],
        ),
    ];
    let engine = Engine::new();
    let (mut same, mut different, mut skipped) = (0, 0, 0);
    let mut rng = Rng(26);
    for round in 0..60 {
        let (reference, spec_base, kinds) = &bases[round % bases.len()];
        // 書き換えだけ（同じ意味のはず）か、書き換えたうえで変異を 1 つ当てる（食い違いうる）か
        let rewritten = rewrite(spec_base, &mut rng);
        let spec = if rng.next(2) == 0 {
            rewritten
        } else {
            let Some(m) = mutate_facts(&rewritten, kinds, &mut rng) else {
                skipped += 1;
                continue;
            };
            m
        };
        let d = engine.diff_spec(&DiffArgs {
            before: Some(reference.clone()),
            after: Some(spec.clone()),
            ..Default::default()
        });
        if !d.ok {
            skipped += 1;
            continue;
        }
        let all_same = !d.items.is_empty()
            && d.items.iter().all(|i| {
                i.change == "changed" && i.classification.as_deref() == Some("same_in_scope")
            });
        let report = serde_json::to_value(engine.test(&TestArgs {
            source: Some(spec.clone()),
            against: Some(reference.clone()),
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(report["ok"], true, "{report}\n{spec}");
        let a = &report["against"];
        let disagree = a["summary"]["disagree"].as_u64().unwrap();
        let inconclusive = a["summary"]["inconclusive"].as_u64().unwrap();
        assert_eq!(inconclusive, 0, "{a}");
        if all_same {
            same += 1;
            assert_eq!(
                disagree, 0,
                "diff_spec は same_in_scope なのに、テストが食い違う:\n{spec}\n{a}"
            );
            for t in a["tests"].as_array().unwrap() {
                assert_eq!(t["verdict"], "agree", "{t}\n{spec}");
            }
        } else if disagree > 0 {
            different += 1;
        }
    }
    eprintln!("対 60 組: same_in_scope {same}・食い違い {different}・読めず {skipped}");
    // 突き合わせが空でない（一致する対と、食い違う対の両方がある）
    assert!(
        same >= 3,
        "same_in_scope の対が少ない: {same} (skipped {skipped})"
    );
    assert!(
        different >= 3,
        "食い違う対が少ない: {different} (skipped {skipped})"
    );
}
