//! 部分ログ（`null`・`unobserved`）の状態からの「いま有効な操作」（Round 20。`conformance.md` 11.1）。
//!
//! - 未知の値の埋め方を総当たりし（ログ全体が仕様に合うものだけ）、操作ごとに「どの埋め方でも有効 / 埋め方による / どれでも無効」を
//!   評価器で求めて、`enabled_partial`（SAT）の答えと一致する
//! - ログに合う埋め方がなければ `consistent: false`
//! - 状態に未知がなければ、`maybe` は出ず、ふつうの数え上げと同じ

use serde_json::{Value, json};
use uso800_core::conformance::{check_log, resolve};
use uso800_core::enabled::enabled_calls;
use uso800_core::model::Model;
use uso800_core::partial::{PartialEnabledJson, enabled_partial};
use uso800_core::result::SourceInfo;
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn order_text() -> String {
    std::fs::read_to_string(format!(
        "{}/../../examples/order.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn order() -> (Model, String) {
    let s = order_text();
    let l = typeck::load("order.uso", &s);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    (l.model.unwrap(), s)
}

const STATUSES: [&str; 4] = ["Unpaid", "Paid", "Shipped", "Cancelled"];

/// 注文 2 つ。o2 は最後までずっと Unpaid。o1 は状態 0 が Unpaid、状態 1 が未知、状態 2 が `last`。
fn log(first: &str, mid: Value, last: &str) -> Value {
    let st = |s: &str| json!([["o1", s], ["o2", "Unpaid"]]);
    json!({
        "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
        "states": [
            { "status": st(first), "refunded": [] },
            { "status": mid, "refunded": [] },
            { "status": st(last), "refunded": [] }
        ]
    })
}

fn status_rows(s: &str) -> Value {
    json!([["o1", s], ["o2", "Unpaid"]])
}

fn partial(model: &Model, log: &Value, step: usize) -> PartialEnabledJson {
    let r = resolve(model, log).expect("resolve");
    enabled_partial::<BatSatBackend>(model, &r, step, 5).expect("enabled_partial")
}

/// 総当たり: 状態 1 の `status` を 4 通りに埋め、ログ全体が `conforms` になるものだけで、操作ごとの有効を評価器で数える。
/// 返すのは（埋め方の数, 操作ごとの「有効だった埋め方の数」）。
fn brute(model: &Model, spec: &str, first: &str, last: &str) -> (usize, Vec<usize>) {
    let mut ok = 0;
    let mut en = vec![0usize; model.actions.len()];
    for s in STATUSES {
        let full = log(first, status_rows(s), last);
        let src = SourceInfo {
            file: "spec.uso",
            text: spec,
        };
        let r = serde_json::to_value(check_log(model, &src, &[], "log.json", &full)).unwrap();
        if r["status"] != "conforms" {
            continue;
        }
        ok += 1;
        let rs = resolve(model, &full).unwrap();
        let acts = enabled_calls(model, &rs.states[1], 1000).unwrap();
        for a in acts {
            if !a.calls.is_empty() {
                en[a.action] += 1;
            }
        }
    }
    (ok, en)
}

fn names(model: &Model, p: &PartialEnabledJson) -> (Vec<String>, Vec<String>, Vec<String>) {
    let _ = model;
    (p.enabled.clone(), p.maybe.clone(), p.disabled.clone())
}

#[test]
fn partial_enabled_matches_brute_force() {
    let (m, spec) = order();
    // (状態 0 の o1, 状態 2 の o1)
    let cases = [
        ("Unpaid", "Cancelled"),
        ("Unpaid", "Shipped"),
        ("Unpaid", "Paid"),
        ("Paid", "Shipped"),
        ("Cancelled", "Cancelled"),
        ("Unpaid", "Unpaid"),
    ];
    for (first, last) in cases {
        let l = log(first, Value::Null, last);
        let p = partial(&m, &l, 1);
        let (n_ok, en) = brute(&m, &spec, first, last);
        // 埋め方がなければ（init に反する・遷移で結べない）、`consistent: false`
        assert_eq!(p.consistent, n_ok > 0, "{first}->{last}");
        if n_ok == 0 {
            continue;
        }
        assert!(p.state_has_unknown);
        let (enabled, maybe, disabled) = names(&m, &p);
        for (ai, a) in m.actions.iter().enumerate() {
            let want = if en[ai] == n_ok {
                "enabled"
            } else if en[ai] == 0 {
                "disabled"
            } else {
                "maybe"
            };
            let got = if enabled.contains(&a.name) {
                "enabled"
            } else if maybe.contains(&a.name) {
                "maybe"
            } else {
                assert!(disabled.contains(&a.name));
                "disabled"
            };
            assert_eq!(got, want, "{first}->{last}: {} ({en:?} / {n_ok})", a.name);
        }
        // 有効・未知によっては有効の操作には、例の引数がつく（無効には付かない）
        for av in &p.actions {
            assert_eq!(
                av.example_calls.is_empty(),
                av.verdict == "disabled",
                "{av:?}"
            );
        }
    }
}

#[test]
fn unknown_value_makes_some_actions_maybe() {
    let (m, _) = order();
    // o1: Unpaid -> ? -> Cancelled（? は Unpaid・Paid・Cancelled のどれか）。o2 はずっと Unpaid
    let p = partial(&m, &log("Unpaid", Value::Null, "Cancelled"), 1);
    assert!(p.consistent);
    // o2 が Unpaid なので、pay・cancel はどの埋め方でも有効。ship は o1 が Paid のときだけ、refund は o1 が Cancelled のときだけ
    assert!(p.enabled.contains(&"pay".to_string()), "{p:?}");
    assert!(p.enabled.contains(&"cancel".to_string()), "{p:?}");
    assert!(p.maybe.contains(&"ship".to_string()), "{p:?}");
    assert!(p.maybe.contains(&"refund".to_string()), "{p:?}");
    assert!(p.disabled.is_empty(), "{p:?}");
}

#[test]
fn log_that_cannot_conform_is_reported() {
    let (m, _) = order();
    // Cancelled の次に Shipped にはなれない（どう埋めても合わない）
    let p = partial(&m, &log("Cancelled", Value::Null, "Shipped"), 1);
    assert!(!p.consistent);
    assert!(p.actions.is_empty());
}

#[test]
fn known_state_with_unknown_elsewhere_has_no_maybe() {
    let (m, _) = order();
    // 状態 1 は分かっている（Paid）。未知は refunded（状態 0）だけ
    let mut l = log("Unpaid", status_rows("Paid"), "Shipped");
    l["states"][0]["refunded"] = Value::Null;
    let p = partial(&m, &l, 1);
    assert!(p.consistent);
    assert!(!p.state_has_unknown);
    assert!(p.maybe.is_empty(), "{p:?}");
    let rs = resolve(&m, &log("Unpaid", status_rows("Paid"), "Shipped")).unwrap();
    let plain = enabled_calls(&m, &rs.states[1], 1000).unwrap();
    for a in plain {
        let name = &m.actions[a.action].name;
        assert_eq!(p.enabled.contains(name), !a.calls.is_empty(), "{name}");
    }
}
