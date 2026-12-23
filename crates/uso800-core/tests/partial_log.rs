//! 部分ログ（一部の値だけを記録したログ。`null`・`unobserved`）の検査（Round 13）。
//!
//! 1. 未知がないログは、これまでと同じ（評価器だけ。ソルバーは使わない）
//! 2. 「ずれなし」のログの値を `null`・`unobserved` にしても `conforms`。埋めた値を書き込んだログ全体を評価器にかけても `conforms`
//!    （SAT の答えを評価器で検算する）。`testgen` の accept のケース（`order.uso`・`perm.uso`・時相の題材）で全部の値を 1 つずつ
//! 3. 「ずれあり」のログ: ずれに関わらない値を未知にしても `diverges`（場所も同じ）。ずれに関わる値を未知にすると `conforms`
//! 4. 埋め方が 1 通りに決まる例・決まらない例（`completion.unique`）
//! 5. `unobserved` と `null` の両方、`var sig` の所属が未知の例、ログの誤り、上限

use serde_json::{Value, json};
use uso800_core::conformance::{check_log, check_log_with};
use uso800_core::model::Model;
use uso800_core::result::SourceInfo;
use uso800_core::run::testgen::{GenOptions, generate_json};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn example_text(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../../examples/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn classic(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/alloy_classics/{name}.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn temporal(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/temporal_specs/{name}.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn check(model: &Model, spec: &str, log: &Value) -> Value {
    let src = SourceInfo {
        file: "spec.uso",
        text: spec,
    };
    serde_json::to_value(check_log(model, &src, &[], "log.json", log)).unwrap()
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
    (load("order.uso", &s), s)
}

fn codes(r: &Value) -> Vec<String> {
    r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect()
}

/// 埋めた結果が、元の値を変えず、未知を埋め、全体を評価器にかけても `conforms` になることを確かめる。
/// 返すのは `result.partial.completion`。
fn assert_completes(m: &Model, spec: &str, original: &Value, r: &Value) -> Value {
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["tool"]["solver"], "batsat", "{r:#}");
    assert!(r["result"]["divergence"].is_null(), "{r:#}");
    let comp = r["result"]["partial"]["completion"].clone();
    assert!(comp.is_object(), "{r:#}");
    let full = &comp["log"];
    // 未知のキーは取り除かれ、`unobserved` はない
    assert!(full.get("unobserved").is_none());
    // 元の分かっている値は、そのまま
    if let Some(states) = original["states"].as_array() {
        for (i, st) in states.iter().enumerate() {
            for (k, v) in st.as_object().unwrap() {
                if !v.is_null() {
                    assert_eq!(&full["states"][i][k], v, "states[{i}].{k}");
                }
            }
        }
    }
    // 補ったログは未知を含まず、評価器だけで `conforms`
    let again = check(m, spec, full);
    assert_eq!(again["status"], "conforms", "{again:#}\n{full:#}");
    assert_eq!(again["tool"]["solver"], "none");
    assert!(again["result"]["partial"].is_null());
    assert!(comp["message"].as_str().unwrap().contains("埋める"));
    comp
}

/// ログの未知にできる場所（状態のキー・static のキー）。
fn nullable(log: &Value) -> Vec<(Option<usize>, String)> {
    let mut out = Vec::new();
    if let Some(m) = log["static"].as_object() {
        for k in m.keys() {
            out.push((None, k.clone()));
        }
    }
    if let Some(states) = log["states"].as_array() {
        for (i, s) in states.iter().enumerate() {
            for k in s.as_object().unwrap().keys() {
                out.push((Some(i), k.clone()));
            }
        }
    }
    out
}

fn null_at(log: &Value, at: &(Option<usize>, String)) -> Value {
    let mut v = log.clone();
    match at.0 {
        None => v["static"][&at.1] = Value::Null,
        Some(i) => v["states"][i][&at.1] = Value::Null,
    }
    v
}

fn generate(name: &str, spec: &str, opts: &GenOptions) -> Vec<Value> {
    let m = load(name, spec);
    let src = SourceInfo {
        file: name,
        text: spec,
    };
    let g = serde_json::to_value(generate_json::<BatSatBackend>(&m, &src, &[], opts)).unwrap();
    g["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["expect"] == "accept")
        .cloned()
        .collect()
}

// ---- 1. 未知がないログは、これまでどおり ----

#[test]
fn logs_without_unknowns_do_not_use_the_solver() {
    let (m, s) = order();
    let r = check(&m, &s, &log_file("order-ok.json"));
    assert_eq!(r["status"], "conforms");
    assert_eq!(r["tool"]["solver"], "none");
    assert!(r["result"].get("partial").is_none(), "{r:#}");
    let r = check(&m, &s, &log_file("order-bad.json"));
    assert_eq!(r["status"], "diverges");
    assert_eq!(r["tool"]["solver"], "none");
    // 省略は今までどおり「空」: refunded を書かない状態は、refunded が空
    let mut log = log_file("order-ok.json");
    log["states"][4].as_object_mut().unwrap().remove("refunded");
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["tool"]["solver"], "none");
    // 空配列と同じ（遷移 3→4 の refund[o2] の更新が合わない）
    assert_eq!(r["result"]["divergence"]["transition"]["from"], 3);
}

// ---- 2. 「ずれなし」のログの値を未知にする ----

#[test]
fn order_ok_log_with_every_single_null_still_conforms() {
    let (m, s) = order();
    let ok = log_file("order-ok.json");
    for at in nullable(&ok) {
        let log = null_at(&ok, &at);
        let r = check(&m, &s, &log);
        assert_completes(&m, &s, &log, &r);
        assert_eq!(
            r["result"]["partial"]["unknown"]["count"], 1,
            "{at:?}: {r:#}"
        );
    }
    // action の指定を外しても
    let mut free = ok.clone();
    free.as_object_mut().unwrap().remove("actions");
    for at in nullable(&free) {
        let log = null_at(&free, &at);
        let r = check(&m, &s, &log);
        assert_completes(&m, &s, &log, &r);
    }
}

#[test]
fn unobserved_marks_a_field_in_every_state() {
    let (m, s) = order();
    let ok = log_file("order-ok.json");
    for names in [
        json!(["refunded"]),
        json!(["status"]),
        json!(["status", "refunded"]),
    ] {
        let mut log = ok.clone();
        log["unobserved"] = names.clone();
        // 値を取り除く（省略 = 空 とは別に、unobserved が未知にする）
        for st in log["states"].as_array_mut().unwrap() {
            for n in names.as_array().unwrap() {
                st.as_object_mut().unwrap().remove(n.as_str().unwrap());
            }
        }
        let r = check(&m, &s, &log);
        let comp = assert_completes(&m, &s, &log, &r);
        let k = 5 * names.as_array().unwrap().len();
        assert_eq!(r["result"]["partial"]["unknown"]["count"], k, "{r:#}");
        assert_eq!(comp["filled"].as_array().unwrap().len(), k);
        assert_eq!(r["result"]["partial"]["unknown"]["unobserved"], names);
        // action が全部指定されているので、すべての値は 1 通りに決まる
        assert_eq!(comp["unique"], true, "{r:#}");
    }
}

#[test]
fn null_and_unobserved_can_be_mixed() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log["unobserved"] = json!(["refunded"]);
    log["states"][2]["status"] = Value::Null;
    log["states"][3]["status"] = Value::Null;
    for st in log["states"].as_array_mut().unwrap() {
        st.as_object_mut().unwrap().remove("refunded");
    }
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    assert_eq!(r["result"]["partial"]["unknown"]["count"], 7);
    assert_eq!(comp["unique"], true);
}

fn sweep(name: &str, spec: &str, opts: &GenOptions, min_cases: usize) -> usize {
    let m = load(name, spec);
    let cases = generate(name, spec, opts);
    assert!(cases.len() >= min_cases, "{name}: accept が少なすぎます");
    let mut checked = 0;
    for c in &cases {
        // ケースそのものは conforms
        assert_eq!(check(&m, spec, c)["status"], "conforms", "{name}");
        for at in nullable(c) {
            let log = null_at(c, &at);
            let r = check(&m, spec, &log);
            // var sig の所属を未知にして、atom の宣言が消えるときは、ログの誤り（E0703）
            if r["status"] == "invalid_log" && codes(&r).iter().all(|c| c == "E0703") {
                continue;
            }
            assert_completes(&m, spec, &log, &r);
            checked += 1;
        }
        // 状態のキーをすべて unobserved にする（action の指定があれば、それで決まる）
        if let Some(states) = c["states"].as_array() {
            let mut keys: Vec<String> = Vec::new();
            for st in states {
                for k in st.as_object().unwrap().keys() {
                    if !keys.contains(k) {
                        keys.push(k.clone());
                    }
                }
            }
            if !keys.is_empty() {
                let mut log = c.clone();
                for st in log["states"].as_array_mut().unwrap() {
                    for k in &keys {
                        st.as_object_mut().unwrap().remove(k);
                    }
                }
                log["unobserved"] = json!(keys);
                let r = check(&m, spec, &log);
                if r["status"] == "invalid_log" && codes(&r).iter().all(|c| c == "E0703") {
                    continue;
                }
                assert_completes(&m, spec, &log, &r);
                checked += 1;
            }
        }
    }
    checked
}

#[test]
fn testgen_accept_cases_of_order_survive_nulling() {
    let s = example_text("order.uso");
    let n = sweep("order.uso", &s, &GenOptions::default(), 3);
    assert!(n >= 30, "{n}");
}

#[test]
fn testgen_accept_cases_of_perm_survive_nulling() {
    // 構造だけの仕様: static のフィールドの値を未知にする
    let s = example_text("perm.uso");
    let opts = GenOptions {
        count: 8,
        scope: 2,
        ..GenOptions::default()
    };
    let n = sweep("perm.uso", &s, &opts, 1);
    assert!(n >= 3, "{n}");
}

#[test]
fn testgen_accept_cases_of_temporal_classics_survive_nulling() {
    let opts = GenOptions {
        count: 2,
        steps: 4,
        scope: 2,
        ..GenOptions::default()
    };
    let hotel = classic("hotel_fixed");
    assert!(sweep("hotel_fixed", &hotel, &opts, 1) >= 4);
    let var_sigs = temporal("var_sigs");
    assert!(sweep("var_sigs.uso", &var_sigs, &opts, 1) >= 4);
    let ring = classic("leader_ring");
    assert!(sweep("leader_ring", &ring, &opts, 1) >= 2);
}

// ---- 3. 「ずれあり」のログ ----

#[test]
fn nulls_unrelated_to_the_divergence_keep_the_place() {
    let (m, s) = order();
    let bad = log_file("order-bad.json");
    // 遷移 2→3 のずれ（出荷した o1 がキャンセルされる）。そこには関わらない値を未知にする
    let unrelated: Vec<Value> = {
        let mut v = Vec::new();
        for (i, key) in [
            (0, "refunded"),
            (1, "refunded"),
            (5, "refunded"),
            (4, "refunded"),
        ] {
            let mut log = bad.clone();
            log["states"][i][key] = Value::Null;
            v.push(log);
        }
        // 全状態の refunded を unobserved に
        let mut log = bad.clone();
        log["unobserved"] = json!(["refunded"]);
        for st in log["states"].as_array_mut().unwrap() {
            st.as_object_mut().unwrap().remove("refunded");
        }
        v.push(log);
        // o1 が Shipped より後の状態（5）の status
        let mut log = bad.clone();
        log["states"][5]["status"] = Value::Null;
        v.push(log);
        v
    };
    for log in unrelated {
        let r = check(&m, &s, &log);
        assert_eq!(r["status"], "diverges", "{r:#}");
        assert_eq!(r["tool"]["solver"], "batsat");
        let d = &r["result"]["divergence"];
        assert_eq!(d["kind"], "transition", "{r:#}");
        assert_eq!(d["transition"]["from"], 2, "{r:#}");
        assert_eq!(d["transition"]["to"], 3);
        // 手前（状態 0〜2・遷移 0→1・1→2）は埋められる
        let f = &r["result"]["partial"]["fillable"];
        assert_eq!(f["states"], 3, "{r:#}");
        assert_eq!(f["transitions"], 2);
        // 矛盾に関わる制約に、その遷移が入る
        let core = r["result"]["partial"]["core"].as_array().unwrap();
        assert!(
            core.iter()
                .any(|c| c["kind"] == "transition" && c["transition"]["from"] == 2),
            "{r:#}"
        );
        assert_eq!(r["result"]["later_count"], 0);
        let nc: Vec<&str> = r["result"]["not_checked"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["code"].as_str().unwrap())
            .collect();
        assert!(nc.contains(&"later_divergences"), "{nc:?}");
    }
}

#[test]
fn divergence_with_known_ends_keeps_the_candidates() {
    let (m, s) = order();
    let mut bad = log_file("order-bad.json");
    // 遷移 2→3 の両側（状態 2・3）に未知がなければ、これまでと同じ候補ごとの説明が付く
    bad["states"][5]["refunded"] = Value::Null;
    let r = check(&m, &s, &bad);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["transition"]["from"], 2);
    assert_eq!(d["candidates"][0]["action"], "cancel");
    assert_eq!(d["candidates"][0]["verdict"], "guard_failed");
    assert_eq!(d["changes"][0]["added"], json!([["o1", "Cancelled"]]));
}

#[test]
fn nulling_the_values_involved_in_the_divergence_makes_it_conform() {
    let (m, s) = order();
    let bad = log_file("order-bad.json");
    // 状態 3・4 の status を未知にすると、o2 を pay → stutter → ship と埋めて説明できる
    let mut log = bad.clone();
    log["states"][3]["status"] = Value::Null;
    log["states"][4]["status"] = Value::Null;
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    // 埋め方は 1 通りとは限らない
    assert_eq!(comp["unique"], false, "{r:#}");
    assert!(
        comp["message"]
            .as_str()
            .unwrap()
            .contains("1 通りとは限りません")
    );
    // 状態 3（o1 の Cancelled を含む）は、埋めた値でも評価器にかけて conforms になっている（assert_completes）
    let filled = comp["filled"].as_array().unwrap();
    assert_eq!(filled.len(), 2);
    assert_eq!(filled[0]["relation"], "status");
    assert_eq!(filled[0]["state"], 3);
    // 状態 3 の status は、o1 が Shipped のまま
    let s3: Vec<Vec<String>> = serde_json::from_value(filled[0]["tuples"].clone()).unwrap();
    assert!(
        s3.contains(&vec!["o1".to_string(), "Shipped".to_string()]),
        "{s3:?}"
    );
}

#[test]
fn init_violation_with_unknowns_is_reported_at_state_zero() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log.as_object_mut().unwrap().remove("actions");
    // 状態 0 の status が init に反する。refunded は未知にしても同じ
    log["states"][0]["status"] = json!([["o1", "Paid"], ["o2", "Unpaid"]]);
    log["states"][3]["refunded"] = Value::Null;
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["kind"], "init");
    assert_eq!(d["state"], 0);
    assert_eq!(d["name"], "init");
    assert!(d["span"]["line"].as_u64().unwrap() > 1);
    let core = r["result"]["partial"]["core"].as_array().unwrap();
    assert_eq!(core.len(), 1, "{r:#}");
    assert_eq!(core[0]["kind"], "init");
    assert_eq!(r["result"]["partial"]["fillable"]["states"], 0);
}

#[test]
fn unknown_values_cannot_repair_init() {
    // init を直すには状態 0 の status を埋めればよい。未知にすると conforms
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log["states"][0]["status"] = Value::Null;
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    assert_eq!(comp["unique"], true);
    let t: Vec<Vec<String>> = serde_json::from_value(comp["filled"][0]["tuples"].clone()).unwrap();
    assert_eq!(
        t,
        vec![
            vec!["o1".to_string(), "Unpaid".to_string()],
            vec!["o2".to_string(), "Unpaid".to_string()]
        ]
    );
}

#[test]
fn structure_violation_with_unknowns_is_reported() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log.as_object_mut().unwrap().remove("actions");
    // 状態 0 で o1 に status が 2 つある（one の多重度違反。init より先に構造が破れる）。別の状態の refunded は未知
    log["states"][0]["status"] = json!([["o1", "Paid"], ["o1", "Unpaid"], ["o2", "Unpaid"]]);
    log["states"][3]["refunded"] = Value::Null;
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["kind"], "structure", "{r:#}");
    assert_eq!(d["state"], 0);
    let core = r["result"]["partial"]["core"].as_array().unwrap();
    assert!(
        core.iter()
            .any(|c| c["kind"] == "structure" && c["name"] == "field Order.status"),
        "{r:#}"
    );
}

// ---- 4. 埋め方が決まる・決まらない ----

#[test]
fn status_is_determined_by_neighbours() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    // 前後の状態と action から、状態 1 の status が 1 通りに決まる（o1 が Paid）
    log["states"][1]["status"] = Value::Null;
    for with_actions in [true, false] {
        let mut l = log.clone();
        if !with_actions {
            l.as_object_mut().unwrap().remove("actions");
        }
        let r = check(&m, &s, &l);
        let comp = assert_completes(&m, &s, &l, &r);
        assert_eq!(comp["unique"], true, "{r:#}");
        let t: Vec<Vec<String>> =
            serde_json::from_value(comp["filled"][0]["tuples"].clone()).unwrap();
        assert!(
            t.contains(&vec!["o1".to_string(), "Paid".to_string()]),
            "{t:?}"
        );
        assert!(
            t.contains(&vec!["o2".to_string(), "Unpaid".to_string()]),
            "{t:?}"
        );
        assert!(
            comp["message"]
                .as_str()
                .unwrap()
                .contains("1 通りに決まります")
        );
    }
}

#[test]
fn several_fillings_are_reported_as_not_unique() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log.as_object_mut().unwrap().remove("actions");
    // 最後の状態の refunded: 遷移 3→4 は refund[o2]（refunded = o2 -> o2）でも stutter（空のまま）でもよい
    log["states"][4]["refunded"] = Value::Null;
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    assert_eq!(comp["unique"], false, "{r:#}");
}

#[test]
fn static_field_unknown_is_filled_from_invariants() {
    let s = example_text("perm.uso");
    let m = load("perm.uso", &s);
    let good = json!({
        "sigs": { "Perm": ["p1"], "Role": ["r1"], "Doc": ["d1"] },
        "static": {
            "grants": [["r1", "p1"]],
            "roles": [["Admin", "r1"]],
            "level": [["d1", "Public"]],
            "readable": [["d1", "p1"]]
        }
    });
    // grants を未知にすると、AdminHasAll から (r1, p1) に決まる
    let mut log = good.clone();
    log["static"]["grants"] = Value::Null;
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    assert_eq!(comp["unique"], true, "{r:#}");
    assert_eq!(comp["filled"][0]["state"], Value::Null);
    assert_eq!(comp["filled"][0]["relation"], "grants");
    assert_eq!(comp["filled"][0]["tuples"], json!([["r1", "p1"]]));
    // parent を未知にすると、NoRoleCycle から「親なし」に決まる
    let mut log = good.clone();
    log["static"]["parent"] = Value::Null;
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    assert_eq!(comp["unique"], true);
    assert_eq!(comp["filled"][0]["tuples"], json!([]));
    // readable を未知にすると、いくつか埋め方がある
    let mut log = good.clone();
    log["static"]["readable"] = Value::Null;
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    assert_eq!(comp["unique"], false);
    // unobserved でも同じ（static のフィールド）
    let mut log = good.clone();
    log["static"].as_object_mut().unwrap().remove("grants");
    log["unobserved"] = json!(["grants"]);
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    assert_eq!(comp["filled"][0]["tuples"], json!([["r1", "p1"]]));
    assert!(comp["log"]["static"]["grants"].is_array());
}

#[test]
fn static_unknowns_that_cannot_be_filled_diverge() {
    let s = example_text("perm.uso");
    let m = load("perm.uso", &s);
    // grants は空と分かっている。roles が未知でも、Admin はどの権限も持てない（AdminHasAll に反する）
    let log = json!({
        "sigs": { "Perm": ["p1"], "Role": ["r1"] },
        "static": { "grants": [], "roles": null }
    });
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["kind"], "invariant");
    assert_eq!(d["name"], "invariant AdminHasAll");
    assert_eq!(d["state"], 0);
    let core = r["result"]["partial"]["core"].as_array().unwrap();
    assert_eq!(core.len(), 1, "{r:#}");
    assert_eq!(core[0]["name"], "invariant AdminHasAll");
    // 親が自分自身（循環）と分かっていれば、ほかが未知でも NoRoleCycle に反する
    let log = json!({
        "sigs": { "Perm": ["p1"], "Role": ["r1"] },
        "static": { "parent": [["r1", "r1"]], "grants": null, "roles": null }
    });
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["name"], "invariant NoRoleCycle");
    let names: Vec<&str> = r["result"]["partial"]["core"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"invariant NoRoleCycle"), "{names:?}");
}

// ---- 5. var sig・ログの誤り・上限 ----

#[test]
fn var_sig_membership_can_be_unknown() {
    let s = temporal("var_sigs");
    let m = load("var_sigs.uso", &s);
    // 状態 1 の Session と who を記録していない。atom s1 は状態 2 に出てくる
    let log = json!({
        "sigs": { "User": ["u1"] },
        "states": [
            { "Session": [], "who": [] },
            { "Session": null, "who": null },
            { "Session": ["s1"], "who": [["s1", "u1"]] },
            { "Session": [], "who": [] }
        ]
    });
    let r = check(&m, &s, &log);
    let comp = assert_completes(&m, &s, &log, &r);
    assert_eq!(r["result"]["partial"]["unknown"]["count"], 2);
    let kinds: Vec<&str> = comp["filled"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["kind"].as_str().unwrap())
        .collect();
    assert!(
        kinds.contains(&"sig") && kinds.contains(&"field"),
        "{kinds:?}"
    );
    // login は 1 歩で Session を増やすので、状態 1 は「空のまま（stutter）」か「s1 がいる」の 2 通り
    assert_eq!(comp["unique"], false, "{r:#}");
    // unobserved で var sig を指す（状態 0 と最後だけが分かっている）
    let log2 = json!({
        "sigs": { "User": ["u1"] },
        "unobserved": ["Session", "who"],
        "states": [ {}, {}, {}, {} ],
        "actions": [
            { "name": "login", "args": { "u": "u1" } },
            { "name": "stutter" },
            { "name": "logout" }
        ]
    });
    // atom s1 は書けないので、このログは宣言なしの Session を使えず、login できない
    let r2 = check(&m, &s, &log2);
    assert_eq!(r2["status"], "diverges", "{r2:#}");
    assert_eq!(r2["result"]["divergence"]["kind"], "transition");
    assert_eq!(r2["result"]["divergence"]["transition"]["from"], 0);
}

#[test]
fn var_sig_unknown_with_a_missing_login_diverges() {
    let s = temporal("var_sigs");
    let m = load("var_sigs.uso", &s);
    // s1 が記録されていない状態 1 に存在し、状態 2 で消えている。logout の指定と合わない（Session が増えている）
    let log = json!({
        "sigs": { "User": ["u1"] },
        "states": [
            { "Session": ["s1"], "who": [["s1", "u1"]] },
            { "Session": null, "who": null },
            { "Session": ["s1"], "who": [["s1", "u1"]] }
        ],
        "actions": [ { "name": "logout", "args": { "s": "s1" } }, null ]
    });
    // 状態 0 は init（no Session）に反する
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "init");
}

#[test]
fn invalid_partial_logs_are_reported_with_codes() {
    let (m, s) = order();
    let base = log_file("order-ok.json");
    let invalid = |log: Value| -> Value {
        let r = check(&m, &s, &log);
        assert_eq!(r["status"], "invalid_log", "{r:#}");
        assert!(r["result"].is_null());
        r
    };
    // unobserved に仕様にない名前
    let mut v = base.clone();
    v["unobserved"] = json!(["refundd"]);
    assert_eq!(codes(&invalid(v)), ["E0702"]);
    // unobserved が配列でない・要素が文字列でない
    let mut v = base.clone();
    v["unobserved"] = json!("refunded");
    assert_eq!(codes(&invalid(v)), ["E0701"]);
    let mut v = base.clone();
    v["unobserved"] = json!([1]);
    assert_eq!(codes(&invalid(v)), ["E0701"]);
    // var でない sig は unobserved に書けない
    let mut v = base.clone();
    v["unobserved"] = json!(["Order"]);
    assert_eq!(codes(&invalid(v)), ["E0702"]);
    // 未知と書いたのに値もある
    for name in ["refunded", "status"] {
        let mut v = base.clone();
        v["unobserved"] = json!([name]);
        let r = invalid(v);
        assert!(codes(&r).iter().all(|c| c == "E0702"), "{r:#}");
    }
    // static の値と状態の null が両方ある（varying だが var でないフィールドは、ここでは扱わない）
    // sigs に null は書けない
    let mut v = base.clone();
    v["sigs"]["Item"] = Value::Null;
    assert_eq!(codes(&invalid(v)), ["E0701"]);
    // タプルの中の null
    let mut v = base.clone();
    v["states"][1]["status"] = json!([["o1", null]]);
    let r = invalid(v);
    assert_eq!(codes(&r), ["E0701"]);
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("null")
    );
    // var でないフィールドを状態に書く（null でも）
    let mut v = base.clone();
    v["states"][1]["items"] = Value::Null;
    assert_eq!(codes(&invalid(v)), ["E0702"]);
    // var のフィールドを static に書く（null でも）
    let mut v = base.clone();
    v["static"]["status"] = Value::Null;
    assert_eq!(codes(&invalid(v)), ["E0702"]);
    // 仕様にないキーを null にする
    let mut v = base.clone();
    v["states"][1]["statu"] = Value::Null;
    assert_eq!(codes(&invalid(v)), ["E0702"]);
    // 診断にはログのファイル名が入る
    let mut v = base.clone();
    v["unobserved"] = json!(["nothing"]);
    assert_eq!(invalid(v)["diagnostics"][0]["span"]["file"], "log.json");
}

#[test]
fn partial_logs_over_the_state_limit_are_resource_limit() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log.as_object_mut().unwrap().remove("actions");
    let st = log["states"][1].clone();
    let states = log["states"].as_array_mut().unwrap();
    while states.len() < 250 {
        states.insert(2, st.clone());
    }
    log["states"][1]["refunded"] = Value::Null;
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "resource_limit", "{r:#}");
    assert_eq!(codes(&r), ["E0901"]);
    assert!(r["result"].is_null());
    // 未知がなければ、同じ長さでも評価器だけで調べられる
    log["states"][1]["refunded"] = json!([]);
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "conforms", "{r:#}");
}

#[test]
fn the_solver_can_be_chosen() {
    // `check_log_with` で、未知を埋めるソルバーを選べる（未知がなければ使わない）
    let (m, s) = order();
    let src = SourceInfo {
        file: "spec.uso",
        text: &s,
    };
    let mut log = log_file("order-ok.json");
    log["states"][1]["status"] = Value::Null;
    let r = serde_json::to_value(check_log_with::<BatSatBackend>(
        &m,
        &src,
        &[],
        "log.json",
        &log,
    ))
    .unwrap();
    assert_eq!(r["status"], "conforms");
    assert!(r["result"]["partial"]["stats"]["vars"].as_u64().unwrap() > 0);
    assert_eq!(r["result"]["partial"]["solver"], "batsat");
}

// ---- SAT の答えを、総当たりで評価器にかけた結果と突き合わせる ----

/// `status`（2 つの注文それぞれ 4 通り = 16 通り）の値の候補。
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

/// `refunded`（`lone Order`: 注文ごとに「なし」か o1 か o2 = 9 通り）の値の候補。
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

/// 未知にした場所 `places`（（状態, キー））の値を、候補の組み合わせすべてで埋めて、評価器で `conforms` になるものがあるか。
fn brute_force_fillable(m: &Model, s: &str, log: &Value, places: &[(usize, &str)]) -> bool {
    let opts: Vec<Vec<Value>> = places.iter().map(|(_, k)| options_of(k)).collect();
    let total: usize = opts.iter().map(Vec::len).product();
    for mut code in 0..total {
        let mut l = log.clone();
        for (i, (t, k)) in places.iter().enumerate() {
            let o = &opts[i];
            l["states"][*t][*k] = o[code % o.len()].clone();
            code /= o.len();
        }
        if check(m, s, &l)["status"] == "conforms" {
            return true;
        }
    }
    false
}

#[test]
fn sat_answers_agree_with_brute_force_over_the_evaluator() {
    let (m, s) = order();
    let ok = log_file("order-ok.json");
    let bad = log_file("order-bad.json");
    let mut mutated = ok.clone();
    // 状態 3 で o1 が Cancelled に変わる（出荷後のキャンセル）
    mutated["states"][3]["status"] = json!([["o1", "Cancelled"], ["o2", "Cancelled"]]);
    let mut mutated2 = ok.clone();
    // 状態 2 で refunded に o1 -> o2（refund の更新と合わない）
    mutated2["states"][2]["refunded"] = json!([["o1", "o2"]]);
    let mut base_logs: Vec<Value> = vec![ok, bad, mutated, mutated2];
    let mut free: Vec<Value> = base_logs.clone();
    for l in &mut free {
        l.as_object_mut().unwrap().remove("actions");
    }
    base_logs.extend(free);
    let mut agree = 0;
    let (mut n_conf, mut n_div) = (0, 0);
    for log in &base_logs {
        let n = log["states"].as_array().unwrap().len();
        // 1 か所だけ未知
        for t in 0..n {
            for key in ["status", "refunded"] {
                let mut l = log.clone();
                l["states"][t][key] = Value::Null;
                let r = check(&m, &s, &l);
                let want = brute_force_fillable(&m, &s, &l, &[(t, key)]);
                let got = match r["status"].as_str().unwrap() {
                    "conforms" => true,
                    "diverges" => false,
                    other => panic!("{other}: {r:#}"),
                };
                assert_eq!(got, want, "t={t} key={key}\n{l:#}\n{r:#}");
                if got {
                    n_conf += 1;
                } else {
                    n_div += 1;
                }
                agree += 1;
            }
        }
        // 2 か所が未知（status を、近い 2 つの状態で。総当たりが重いので、最初の 2 つのログだけ）
        if !std::ptr::eq(log, &base_logs[0]) && !std::ptr::eq(log, &base_logs[1]) {
            continue;
        }
        for t1 in 0..n {
            for t2 in t1 + 1..(t1 + 3).min(n) {
                let mut l = log.clone();
                l["states"][t1]["status"] = Value::Null;
                l["states"][t2]["status"] = Value::Null;
                let r = check(&m, &s, &l);
                let want = brute_force_fillable(&m, &s, &l, &[(t1, "status"), (t2, "status")]);
                let got = r["status"] == "conforms";
                assert_eq!(got, want, "t1={t1} t2={t2}\n{l:#}\n{r:#}");
                if got {
                    n_conf += 1;
                } else {
                    n_div += 1;
                }
                agree += 1;
            }
        }
    }
    assert!(agree > 80, "{agree}");
    assert!(
        n_conf > 10 && n_div > 10,
        "conforms={n_conf} diverges={n_div}"
    );
}

// ---- examples/conformance/ の部分ログ ----

#[test]
fn partial_log_examples() {
    let (m, s) = order();
    let ok = log_file("order-partial-ok.json");
    let r = check(&m, &s, &ok);
    let comp = assert_completes(&m, &s, &ok, &r);
    assert_eq!(r["result"]["partial"]["unknown"]["count"], 6);
    assert_eq!(comp["unique"], false);
    let bad = log_file("order-partial-bad.json");
    let r = check(&m, &s, &bad);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["transition"]["from"], 2);
    // 状態 3・4 の status を未知にした版は、o2 の pay・stutter で埋められる
    let mut fixed = bad.clone();
    fixed["states"][3]["status"] = Value::Null;
    fixed["states"][4]["status"] = Value::Null;
    let r = check(&m, &s, &fixed);
    assert_completes(&m, &s, &fixed, &r);
}
