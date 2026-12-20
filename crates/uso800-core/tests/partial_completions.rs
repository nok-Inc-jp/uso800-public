//! 部分ログの埋め方の列挙（`MergeOptions::completions`・`uso800 trace --next M`。Round 25。`docs/spec/conformance.md` 8.9）。
//!
//! 1. 小さい仕様（`order.uso`）で、埋め方の数を総当たり（未知のセルの候補をすべて試して評価器にかける）で数え、
//!    列挙の `found`・`exhausted` と一致すること
//! 2. 見つけた埋め方は互いに違い（未知のセルが 1 つは違う）、どれも評価器で `conforms`
//! 3. `M` が埋め方の数より小さい・ちょうど・大きいときの `found`・`exhausted`・`unique`
//! 4. ずれるログ（埋め方がない）・未知のないログ・`--next` なしは、これまでと同じ
//! 5. 時間の上限（`timed_out`）は CLI のテスト（`crates/uso800-cli/tests/conformance_cmd.rs`）で確かめる

use std::collections::BTreeSet;

use serde_json::{Value, json};
use uso800_core::concurrent::MergeOptions;
use uso800_core::conformance::{check_log, check_log_opts};
use uso800_core::model::Model;
use uso800_core::result::SourceInfo;
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn example_text(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../../examples/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn log_file(name: &str) -> Value {
    let p = format!(
        "{}/../../examples/conformance/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn order() -> (Model, String) {
    let s = example_text("order.uso");
    let l = typeck::load("order.uso", &s);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    (l.model.unwrap(), s)
}

fn check(m: &Model, spec: &str, log: &Value) -> Value {
    let src = SourceInfo {
        file: "spec.uso",
        text: spec,
    };
    serde_json::to_value(check_log(m, &src, &[], "log.json", log)).unwrap()
}

fn enumerate(m: &Model, spec: &str, log: &Value, next: usize) -> Value {
    let src = SourceInfo {
        file: "spec.uso",
        text: spec,
    };
    let opts = MergeOptions {
        completions: next,
        ..MergeOptions::default()
    };
    serde_json::to_value(check_log_opts::<BatSatBackend>(
        m,
        &src,
        &[],
        "log.json",
        log,
        &opts,
    ))
    .unwrap()
}

/// `status` の候補（2 つの注文それぞれ 4 通り = 16 通り）。
fn status_options() -> Vec<Value> {
    let st = ["Unpaid", "Paid", "Shipped", "Cancelled"];
    let mut out = Vec::new();
    for a in st {
        for b in st {
            out.push(json!([["o1", a], ["o2", b]]));
        }
    }
    out
}

/// `refunded`（`lone Order`: 注文ごとに「なし」か o1 か o2 = 9 通り）の候補。
fn refunded_options() -> Vec<Value> {
    let mut out = Vec::new();
    for a in [None, Some("o1"), Some("o2")] {
        for b in [None, Some("o1"), Some("o2")] {
            let mut v = Vec::new();
            if let Some(x) = a {
                v.push(json!(["o1", x]));
            }
            if let Some(x) = b {
                v.push(json!(["o2", x]));
            }
            out.push(Value::Array(v));
        }
    }
    out
}

fn options_of(key: &str) -> Vec<Value> {
    if key == "status" {
        status_options()
    } else {
        refunded_options()
    }
}

/// 未知にした場所の値を、候補の組み合わせすべてで埋めて、評価器で `conforms` になるものの数（総当たり）。
fn brute_force_count(m: &Model, s: &str, log: &Value, places: &[(usize, &str)]) -> usize {
    let opts: Vec<Vec<Value>> = places.iter().map(|(_, k)| options_of(k)).collect();
    let total: usize = opts.iter().map(Vec::len).product();
    let mut n = 0;
    for mut code in 0..total {
        let mut l = log.clone();
        for (i, (t, k)) in places.iter().enumerate() {
            let o = &opts[i];
            l["states"][*t][*k] = o[code % o.len()].clone();
            code /= o.len();
        }
        if check(m, s, &l)["status"] == "conforms" {
            n += 1;
        }
    }
    n
}

fn null_at(log: &Value, places: &[(usize, &str)]) -> Value {
    let mut l = log.clone();
    for (t, k) in places {
        l["states"][*t][*k] = Value::Null;
    }
    l
}

fn completions(r: &Value) -> &Value {
    &r["result"]["partial"]["completions"]
}

/// 列挙の結果を確かめる: どの埋め方も評価器で `conforms`・互いに違う・分かっている値は変わらない。
fn assert_valid_list(m: &Model, s: &str, original: &Value, r: &Value) {
    let list = completions(r)["list"].as_array().unwrap();
    assert_eq!(completions(r)["found"], list.len(), "{r:#}");
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (i, c) in list.iter().enumerate() {
        assert_eq!(c["index"], i + 1);
        let full = &c["log"];
        assert!(full.get("unobserved").is_none());
        let again = check(m, s, full);
        assert_eq!(again["status"], "conforms", "{again:#}\n{full:#}");
        assert_eq!(again["tool"]["solver"], "none");
        for (t, st) in original["states"].as_array().unwrap().iter().enumerate() {
            for (k, v) in st.as_object().unwrap() {
                if !v.is_null() {
                    assert_eq!(&full["states"][t][k], v, "states[{t}].{k}");
                }
            }
        }
        // 互いに違う（埋めたログ全体が違う）
        assert!(seen.insert(full.to_string()), "同じ埋め方が 2 回: {full}");
    }
}

/// 総当たりの数と、列挙（M を数に対して小さい・ちょうど・大きいにして）が合うこと。
fn assert_matches_brute_force(m: &Model, s: &str, log: &Value, places: &[(usize, &str)]) -> usize {
    let want = brute_force_count(m, s, log, places);
    assert!(want >= 1, "埋め方がない例には使えない");
    // 大きい M: 全部見つかり、尽きたと確かめられる
    let big = enumerate(m, s, log, want + 7);
    assert_eq!(big["status"], "conforms", "{big:#}");
    let c = completions(&big);
    assert_eq!(c["found"], want, "{big:#}");
    assert_eq!(c["exhausted"], true, "{big:#}");
    assert!(c.get("timed_out").is_none(), "{big:#}");
    assert_valid_list(m, s, log, &big);
    // `unique` は 1 通りのときだけ true
    assert_eq!(
        big["result"]["partial"]["completion"]["unique"],
        want == 1,
        "{big:#}"
    );
    // ちょうど M = 数: もう 1 回解いて尽きたと確かめる
    let exact = enumerate(m, s, log, want);
    assert_eq!(completions(&exact)["found"], want);
    assert_eq!(completions(&exact)["exhausted"], true, "{exact:#}");
    // M が小さい: 見つけた数は M で、尽きていない
    if want >= 2 {
        let small = enumerate(m, s, log, want - 1);
        assert_eq!(completions(&small)["found"], want - 1, "{small:#}");
        assert_eq!(completions(&small)["exhausted"], false, "{small:#}");
        assert_eq!(completions(&small)["requested"], want - 1);
        assert_valid_list(m, s, log, &small);
        assert_eq!(
            small["result"]["partial"]["completion"]["unique"], false,
            "{small:#}"
        );
    }
    want
}

#[test]
fn counts_match_brute_force_for_one_unknown() {
    let (m, s) = order();
    let mut base = log_file("order-ok.json");
    base.as_object_mut().unwrap().remove("actions");
    let mut total = 0;
    let mut multi = 0;
    // 1 か所だけ未知（どの状態の status・refunded でも）
    for t in 0..5 {
        for key in ["status", "refunded"] {
            let l = null_at(&base, &[(t, key)]);
            let n = brute_force_count(&m, &s, &l, &[(t, key)]);
            if n == 0 {
                continue; // 埋め方がない（ずれる）例は別のテスト
            }
            let got = assert_matches_brute_force(&m, &s, &l, &[(t, key)]);
            assert_eq!(got, n);
            total += 1;
            if n >= 2 {
                multi += 1;
            }
        }
    }
    assert!(total >= 5, "{total}");
    assert!(multi >= 1, "埋め方が複数ある例が 1 つはあるはず");
}

#[test]
fn counts_match_brute_force_for_two_and_three_unknowns() {
    let (m, s) = order();
    let mut base = log_file("order-ok.json");
    base.as_object_mut().unwrap().remove("actions");
    let mut checked = 0;
    let mut most = 0;
    let cases: Vec<Vec<(usize, &str)>> = vec![
        vec![(1, "status"), (4, "refunded")],
        vec![(1, "status"), (3, "refunded")],
        vec![(2, "status"), (4, "status")],
        vec![(3, "refunded"), (4, "refunded")],
        vec![(1, "status"), (3, "refunded"), (4, "refunded")],
        vec![(1, "status"), (2, "status")],
        vec![(2, "status"), (3, "status")],
    ];
    for places in &cases {
        let places = &places[..];
        let l = null_at(&base, places);
        if brute_force_count(&m, &s, &l, places) == 0 {
            continue;
        }
        let n = assert_matches_brute_force(&m, &s, &l, places);
        most = most.max(n);
        checked += 1;
    }
    assert!(checked >= 3, "{checked}");
    assert!(most >= 3, "埋め方が 3 つ以上の例があるはず: {most}");
}

#[test]
fn a_uniquely_determined_log_has_one_completion_and_is_exhausted() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    // 前後の状態と action から、状態 1 の status が 1 通りに決まる
    log["states"][1]["status"] = Value::Null;
    let r = enumerate(&m, &s, &log, 5);
    let c = completions(&r);
    assert_eq!(c["found"], 1, "{r:#}");
    assert_eq!(c["exhausted"], true, "{r:#}");
    assert_eq!(r["result"]["partial"]["completion"]["unique"], true);
    // M = 1 でも、もう 1 回解いて「これで全部」と確かめる
    let r1 = enumerate(&m, &s, &log, 1);
    assert_eq!(completions(&r1)["found"], 1);
    assert_eq!(completions(&r1)["exhausted"], true, "{r1:#}");
}

#[test]
fn unobserved_fields_are_enumerated_too() {
    let (m, s) = order();
    // order-partial-ok: status は状態 1 が未知、refunded は全状態で未知（unobserved）。埋め方は 2 通り（examples のコメントどおり）
    let log = log_file("order-partial-ok.json");
    let r = enumerate(&m, &s, &log, 10);
    let c = completions(&r);
    assert_eq!(c["found"], 2, "{r:#}");
    assert_eq!(c["exhausted"], true);
    assert_valid_list(&m, &s, &log, &r);
    // 1 つ目は `completion` と同じ
    assert_eq!(
        c["list"][0]["log"],
        r["result"]["partial"]["completion"]["log"]
    );
    // M = 1: 見つけたのは 1 つ。ほかにもあるので尽きていない
    let r1 = enumerate(&m, &s, &log, 1);
    assert_eq!(completions(&r1)["found"], 1);
    assert_eq!(completions(&r1)["exhausted"], false);
}

#[test]
fn without_next_the_output_has_no_completions_key() {
    let (m, s) = order();
    let log = log_file("order-partial-ok.json");
    let plain = check(&m, &s, &log);
    assert!(
        plain["result"]["partial"].get("completions").is_none(),
        "{plain:#}"
    );
    // MergeOptions の既定（completions = 0）と同じ
    let r0 = enumerate(&m, &s, &log, 0);
    assert_eq!(plain, r0);
    // 列挙したときの `completion`（1 つ目）・`status`・`bounds` は、列挙なしと同じ
    let r = enumerate(&m, &s, &log, 4);
    assert_eq!(r["status"], plain["status"]);
    assert_eq!(r["bounds"], plain["bounds"]);
    assert_eq!(
        r["result"]["partial"]["completion"]["filled"],
        plain["result"]["partial"]["completion"]["filled"]
    );
}

#[test]
fn diverging_and_known_logs_are_unchanged() {
    let (m, s) = order();
    // どう埋めても合わない
    let bad = log_file("order-partial-bad.json");
    let plain = check(&m, &s, &bad);
    assert_eq!(plain["status"], "diverges");
    let r = enumerate(&m, &s, &bad, 5);
    assert_eq!(r, plain, "ずれるログは --next でも同じ");
    assert!(completions(&r).is_null());
    // 未知のないログ
    let ok = log_file("order-ok.json");
    let plain = check(&m, &s, &ok);
    let r = enumerate(&m, &s, &ok, 5);
    assert_eq!(r, plain);
}
