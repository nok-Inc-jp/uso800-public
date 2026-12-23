//! MCP の `check` の `minimize`・`maximize`（最小の反例・例。Round 26）。

use serde_json::{Value, json};
use uso800_mcp::Engine;
use uso800_mcp::engine::CheckArgs;
use uso800_mcp::spec::{BoundsArg, CommandRef};

const SHOP: &str = "sig Item {}
sig Order { items: set Item }
pred Busy { some o: Order | #o.items >= 2 }
run Busy for 4
check { all o: Order | #o.items < 2 } for 3
run Busy for 4 minimize #Order
";

fn check(a: CheckArgs) -> Value {
    serde_json::to_value(Engine::new().check(&a)).unwrap()
}

fn args(src: &str) -> CheckArgs {
    CheckArgs {
        source: Some(src.to_string()),
        ..Default::default()
    }
}

#[test]
fn minimize_argument_sets_the_objective() {
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(0)),
        minimize: Some("atoms".into()),
        ..args(SHOP)
    });
    assert_eq!(v["ok"], true, "{v}");
    let r = &v["results"][0];
    assert_eq!(r["status"], "sat");
    assert_eq!(r["minimized"]["value"], json!([3]));
    assert_eq!(r["minimized"]["proven"], true);
    assert_eq!(r["minimized"]["within"], "bounds");
    // 反例も最小になる
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(1)),
        minimize: Some("Order, Item".into()),
        ..args(SHOP)
    });
    let r = &v["results"][0];
    assert_eq!(r["status"], "violation");
    assert_eq!(r["minimized"]["value"], json!([1, 2]));
    // 最大化と、向きの語
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(0)),
        maximize: Some("#Order".into()),
        ..args(SHOP)
    });
    assert_eq!(v["results"][0]["minimized"]["value"], json!([4]));
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(0)),
        minimize: Some("#Order, maximize #Item".into()),
        ..args(SHOP)
    });
    assert_eq!(v["results"][0]["minimized"]["value"], json!([1, 4]));
}

#[test]
fn source_objective_and_replacement() {
    // ソースに書いた目的
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(2)),
        ..args(SHOP)
    });
    assert_eq!(v["results"][0]["minimized"]["value"], json!([1]));
    // 引数が置き換える
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(2)),
        maximize: Some("#Order".into()),
        ..args(SHOP)
    });
    assert_eq!(v["results"][0]["minimized"]["value"], json!([4]));
    // `bounds` の上書きと一緒に使える（Order を 2 つまで）
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(2)),
        maximize: Some("#Order".into()),
        bounds: Some(BoundsArg {
            scopes: Some([("Order".to_string(), 2)].into_iter().collect()),
            ..Default::default()
        }),
        ..args(SHOP)
    });
    assert_eq!(v["results"][0]["minimized"]["value"], json!([2]), "{v}");
    // 指定しなかったコマンドには付かない
    let v = check(args(SHOP));
    let rs = v["results"].as_array().unwrap();
    assert_eq!(rs.len(), 3);
    assert!(rs[0].get("minimized").is_none());
    assert!(rs[2].get("minimized").is_some());
    // `result_id` で `explain` できる（保存した結果のモデルが目的つき）
    assert!(rs[2]["result_id"].as_str().is_some());
}

#[test]
fn diagnostics_and_refusals() {
    // 真偽値の式
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(0)),
        minimize: Some("some Order".into()),
        ..args(SHOP)
    });
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"][0]["code"], "E0366", "{v}");
    // 両方
    let v = check(CheckArgs {
        minimize: Some("atoms".into()),
        maximize: Some("atoms".into()),
        ..args(SHOP)
    });
    assert_eq!(v["ok"], false);
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("E0369"),
        "{v}"
    );
    // deadlock: 指定すると E0365、省くとそのまま実行
    let dead = "var sig V {}\naction grow { some v: V' - V | V' = V + v }\ncheck deadlock for 3, 3 steps\nrun { some V } for 3, 3 steps\n";
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(0)),
        minimize: Some("atoms".into()),
        ..args(dead)
    });
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"][0]["code"], "E0365", "{v}");
    let v = check(CheckArgs {
        minimize: Some("atoms".into()),
        ..args(dead)
    });
    assert_eq!(v["ok"], true, "{v}");
    let rs = v["results"].as_array().unwrap();
    assert!(rs[0].get("minimized").is_none());
    assert_eq!(rs[1]["minimized"]["proven"], true, "{}", rs[1]);
    // 構文エラー
    let v = check(CheckArgs {
        command: Some(CommandRef::Index(0)),
        minimize: Some("#".into()),
        ..args(SHOP)
    });
    assert_eq!(v["ok"], false);
}

#[test]
fn timeout_returns_the_best_so_far_unproven() {
    let path = format!(
        "{}/../uso800-cli/tests/fixtures/hard_minimize.uso",
        env!("CARGO_MANIFEST_DIR")
    );
    let v = check(CheckArgs {
        path: Some(path),
        timeout_seconds: Some(3.0),
        ..Default::default()
    });
    let r = &v["results"][0];
    assert_eq!(r["status"], "sat", "{r}");
    assert_eq!(r["minimized"]["proven"], false);
    assert_eq!(r["minimized"]["value"], json!([11]));
    assert_eq!(r["minimized"]["timed_out"], true);
}
