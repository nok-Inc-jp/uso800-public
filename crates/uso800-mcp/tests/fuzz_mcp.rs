//! MCP ツールの入力（JSON の引数）のファジング。`Engine` のツールを、壊した引数で呼んで、
//! panic・`internal_error`・止まらないこと・同じ入力に同じ出力かを確かめる。
//!
//! 回し方: `USO800_FUZZ_ITERS=5000 USO800_FUZZ_SEED=5 cargo test -p uso800-mcp --release --test fuzz_mcp -- --nocapture`。

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use uso800_fuzz::corpus::{json_seeds, uso_seeds, workspace_root};
use uso800_fuzz::jsonmut::{mutate_value, weird_value};
use uso800_fuzz::mutate::make_spec;
use uso800_fuzz::oracle::{guard, save_finding};
use uso800_fuzz::rng::Rng;
use uso800_fuzz::{iters, seed};
use uso800_mcp::Engine;
use uso800_mcp::engine::*;

fn de<T: DeserializeOwned>(v: &Value) -> Option<T> {
    serde_json::from_value(v.clone()).ok()
}

fn out_problems(tool: &str, out: &impl serde::Serialize, problems: &mut Vec<String>) {
    let Ok(s) = serde_json::to_string(out) else {
        problems.push(format!("{tool}: 出力を JSON にできない"));
        return;
    };
    if s.contains("\"internal_error\"") || s.contains("\"E0900\"") {
        problems.push(format!(
            "{tool}: 出力に内部エラー: {}",
            &s[..s.len().min(300)]
        ));
    }
}

fn command_arg(rng: &mut Rng) -> Value {
    match rng.below(8) {
        0 => json!(0),
        1 => json!(1),
        2 => json!(99999),
        3 => json!("deadlock"),
        4 => json!(""),
        5 => json!("名前"),
        6 => json!(-1),
        _ => Value::Null,
    }
}

fn expr_arg(rng: &mut Rng) -> String {
    let exprs = [
        "univ",
        "none",
        "iden",
        "#univ",
        "some univ",
        "((((",
        "",
        "all x: univ | x = x",
        "always some univ",
        "univ.univ",
        "^iden",
        "1 + 1",
        "plus[1, 1]",
        "\"s\"",
        "x'",
        "a.b.c.d.e.f",
        "{ x: univ | some x }",
        "sum x: univ | 1",
        "\u{0}",
        "日本語",
    ];
    rng.pick(&exprs).to_string()
}

fn bounds_arg(rng: &mut Rng) -> Value {
    let n = |rng: &mut Rng| match rng.below(7) {
        0 => json!(0),
        1 => json!(1),
        2 => json!(2),
        3 => json!(-1),
        4 => json!(100000),
        5 => json!(i64::MAX),
        _ => json!(3),
    };
    let mut m = Map::new();
    if rng.one_in(2) {
        m.insert("default".into(), n(rng));
    }
    if rng.one_in(2) {
        m.insert("steps".into(), n(rng));
    }
    if rng.one_in(3) {
        m.insert("bits".into(), n(rng));
    }
    if rng.one_in(3) {
        let mut sc = Map::new();
        sc.insert(
            rng.pick(&["A", "Order", "Item", "x", ""]).to_string(),
            n(rng),
        );
        m.insert("scopes".into(), Value::Object(sc));
    }
    Value::Object(m)
}

/// 1 件分の呼び出し。問題の一覧を返す。
fn one_call(
    rng: &mut Rng,
    specs: &[(String, String)],
    logs: &[(String, String)],
) -> (String, Vec<String>) {
    let (_, src) = make_spec(rng, specs);
    let mut args = Map::new();
    args.insert("source".into(), json!(src));
    if rng.one_in(10) {
        args.insert(
            "path".into(),
            json!(rng.pick(&["", "/nonexistent/x.uso", "日本語.uso", "a/../b.uso", "."])),
        );
    }
    let tool = *rng.pick(&[
        "check",
        "check",
        "check",
        "parse",
        "list_commands",
        "test",
        "trace_check",
        "testgen",
        "simulate",
        "enabled",
        "lean",
        "diff",
        "req",
        "check_explain",
    ]);
    match tool {
        "check" | "check_explain" => {
            if rng.one_in(2) {
                args.insert("command".into(), command_arg(rng));
            }
            if rng.one_in(2) {
                args.insert("bounds".into(), bounds_arg(rng));
            }
            if rng.one_in(4) {
                args.insert(
                    "limits".into(),
                    json!({"max_atoms": rng.below(5), "max_tuples": rng.below(5), "max_states": rng.below(5)}),
                );
            }
        }
        "trace_check" => {
            let (_, l) = rng.pick(logs);
            let mut v: Value = serde_json::from_str(l).unwrap_or(Value::Null);
            for _ in 0..rng.below(4) {
                mutate_value(rng, &mut v);
            }
            let key = if rng.one_in(3) { "itf" } else { "log" };
            args.insert(key.into(), v);
            if rng.one_in(3) {
                args.insert("max_events".into(), json!(rng.below(300)));
                args.insert("max_search".into(), json!(rng.below(300)));
            }
            if rng.one_in(4) {
                let (_, m) = rng.pick(logs);
                let mut mv: Value = serde_json::from_str(m).unwrap_or(Value::Null);
                mutate_value(rng, &mut mv);
                args.insert("itf_map".into(), mv);
            }
        }
        "testgen" => {
            for k in ["count", "steps", "scope", "rejects_per_action"] {
                if rng.one_in(2) {
                    args.insert(
                        k.into(),
                        json!(*rng.pick(&[0usize, 1, 2, 3, 6, 30, 100000])),
                    );
                }
            }
            if rng.one_in(3) {
                args.insert(
                    "bits".into(),
                    json!(*rng.pick(&[-1i64, 0, 1, 4, 32, 64, 1000])),
                );
            }
            if rng.one_in(3) {
                args.insert("format".into(), json!(*rng.pick(&["json", "itf", "x", ""])));
            }
        }
        "simulate" => {
            for k in ["runs", "steps", "scope"] {
                if rng.one_in(2) {
                    args.insert(
                        k.into(),
                        json!(*rng.pick(&[0usize, 1, 2, 5, 30, 1000, 100000])),
                    );
                }
            }
            if rng.one_in(2) {
                args.insert("seed".into(), json!(rng.next_u64()));
            }
            if rng.one_in(3) {
                args.insert("bits".into(), json!(*rng.pick(&[-1i64, 0, 4, 32, 64])));
            }
            if rng.one_in(3) {
                args.insert(
                    "invariants".into(),
                    json!(*rng.pick(&["claim", "assume", "x"])),
                );
            }
            if rng.one_in(3) {
                args.insert("observe".into(), json!([expr_arg(rng), expr_arg(rng)]));
            }
            if rng.one_in(3) {
                args.insert("asserts".into(), json!(["P", "", "Missing"]));
            }
        }
        "enabled" => {
            if rng.one_in(2) {
                let (_, l) = rng.pick(logs);
                let mut v: Value = serde_json::from_str(l).unwrap_or(Value::Null);
                for _ in 0..rng.below(3) {
                    mutate_value(rng, &mut v);
                }
                args.insert("log".into(), v);
                args.insert("step".into(), json!(*rng.pick(&[0usize, 1, 5, 99999])));
            } else {
                args.insert("command".into(), json!(rng.pick(&["0", "1", "P", "x", ""])));
                args.insert("state".into(), json!(*rng.pick(&[0usize, 1, 5, 99999])));
            }
            args.insert("body".into(), json!(rng.one_in(2)));
        }
        "lean" => {
            if rng.one_in(2) {
                args.insert(
                    "module".into(),
                    json!(*rng.pick(&[
                        "Spec",
                        "A.B",
                        "",
                        "..",
                        "a b",
                        "日本語",
                        "A.",
                        ".A",
                        "Lean"
                    ])),
                );
            }
            args.insert("no_results".into(), json!(rng.one_in(2)));
            if rng.one_in(3) {
                args.insert(
                    "max_chars".into(),
                    json!(*rng.pick(&[0usize, 1, 100, 99999999999])),
                );
            }
        }
        "diff" => {
            args.remove("source");
            args.insert("before".into(), json!(src));
            let (_, s2) = make_spec(rng, specs);
            args.insert("after".into(), json!(s2));
        }
        "req" => {
            args.insert(
                "requirements".into(),
                json!(*rng.pick(&[
                    "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n| REQ-1 | a | 構造 | init | run r | |\n",
                    "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n| REQ-1 | [案] 適切に | 安全性 | A, fair b | test t, x | |\n| REQ-1 | a | 謎 |\n",
                    "## 要件\n",
                    "|||\n\\|",
                    ""
                ])),
            );
        }
        _ => {}
    }
    // 引数の型を壊す
    if rng.one_in(5) {
        let mut v = Value::Object(args.clone());
        mutate_value(rng, &mut v);
        if let Value::Object(m) = v {
            args = m;
        }
    }
    if rng.one_in(30) {
        args.insert("source".into(), weird_value(rng, &[]));
    }
    let argv = Value::Object(args);
    let input = format!("{tool} {}", argv);
    let mut problems = Vec::new();
    let e = Engine::new();
    let r = guard(tool, &input, || {
        let mut probs = Vec::new();
        let mut outs = String::new();
        macro_rules! call {
            ($t:ty, $m:ident) => {
                if let Some(a) = de::<$t>(&argv) {
                    let o = e.$m(&a);
                    out_problems(tool, &o, &mut probs);
                    outs = serde_json::to_string(&o).unwrap_or_default();
                }
            };
        }
        match tool {
            "check" => call!(CheckArgs, check),
            "parse" => call!(SourceArgs, parse),
            "list_commands" => call!(SourceArgs, list_commands),
            "test" => call!(TestArgs, test),
            "trace_check" => call!(TraceCheckArgs, trace_check),
            "testgen" => call!(TestgenArgs, testgen),
            "simulate" => call!(SimulateArgs, simulate),
            "enabled" => call!(EnabledArgs, enabled_actions),
            "lean" => call!(LeanExportArgs, lean_export),
            "diff" => call!(DiffArgs, diff_spec),
            "req" => call!(ReqCheckArgs, req_check),
            "check_explain" => {
                if let Some(a) = de::<CheckArgs>(&argv) {
                    let o = e.check(&a);
                    out_problems(tool, &o, &mut probs);
                    for r in o.results.iter().take(2) {
                        let id = serde_json::to_value(r)
                            .ok()
                            .and_then(|v| v["result_id"].as_str().map(str::to_string))
                            .unwrap_or_default();
                        let focus =
                            json!({"state": rng_pick(&id, 5), "atom": "a", "property": "x"});
                        if let Some(ea) =
                            de::<ExplainArgs>(&json!({"result_id": id, "focus": focus}))
                        {
                            out_problems("explain", &e.explain(&ea), &mut probs);
                        }
                        let expr = ["univ", "some univ", "((", "#univ", "always some univ", "x'"]
                            [id.len() % 6];
                        if let Some(ea) = de::<EvalArgs>(
                            &json!({"result_id": id, "expr": expr, "state": rng_pick(&id, 7)}),
                        ) {
                            out_problems("eval", &e.eval(&ea), &mut probs);
                        }
                        for op in ["fork", "new_init", "new_config", "new_trace", "x"] {
                            if let Some(xa) = de::<ExploreArgs>(
                                &json!({"result_id": id, "op": op, "k": rng_pick(&id, 4), "count": 2}),
                            ) {
                                out_problems("explore", &e.explore(&xa), &mut probs);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        (probs, outs)
    });
    match r {
        Err(m) => problems.push(format!("panic: {m}")),
        Ok((p, _)) => problems.extend(p),
    }
    (input, problems)
}

fn rng_pick(id: &str, n: usize) -> usize {
    id.bytes().map(usize::from).sum::<usize>() % n
}

#[test]
fn mcp_tools_survive_broken_arguments() {
    // サーバーと同じく、大きなスタックで動かす（bugs.md の B22。鎖の長い式で 2 MiB があふれた）
    uso800_core::stack::with_big_stack(mcp_tools_survive_broken_arguments_body);
}

fn mcp_tools_survive_broken_arguments_body() {
    let specs = uso_seeds();
    let logs = json_seeds();
    // MCP が `path` で読むファイルの置き場所が要るものは使わない（ここは `source` だけ）
    let _ = workspace_root();
    let n = iters(150);
    let mut rng = Rng::new(seed(4));
    let mut found = Vec::new();
    let t0 = std::time::Instant::now();
    for i in 0..n {
        let (input, p) = one_call(&mut rng, &specs, &logs);
        if !p.is_empty() {
            let path = save_finding("mcp", "txt", &input);
            found.push(format!("[{i}] {p:?}\n  入力: {path}"));
        }
    }
    eprintln!("fuzz_mcp: {n} 個を {:?} で", t0.elapsed());
    assert!(found.is_empty(), "{}", found.join("\n"));
}
