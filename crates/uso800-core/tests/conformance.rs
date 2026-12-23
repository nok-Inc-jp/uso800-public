//! トレースの検査（`uso800 trace`）とテスト生成（`uso800 testgen`）の結合テスト。
//!
//! 1. ログの検査: ずれなし、init 違反、invariant 違反、構造の違反、どの action にも当たらない、フレーム違反、
//!    `actions` の指定と食い違う、stuttering、ログの誤り（invalid_log）
//! 2. 往復: testgen の accept のケースはすべて `trace` で `conforms`、reject（step）を再生したログは `diverges`、
//!    reject（instance）は名指しした invariant だけを破る

use serde_json::{Value, json};
use uso800_core::conformance::{check_log, check_log_text};
use uso800_core::model::Model;
use uso800_core::result::SourceInfo;
use uso800_core::run::testgen::{GenOptions, generate_json, replay_reject_step};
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

// ---- 1. ログの検査 ----

#[test]
fn order_ok_log_conforms() {
    let (m, s) = order();
    let r = check(&m, &s, &log_file("order-ok.json"));
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["command"]["kind"], "trace");
    assert_eq!(r["bounds"]["steps"], 5);
    assert_eq!(r["bounds"]["complete"], false);
    assert_eq!(r["result"]["checked"]["states"], 5);
    assert_eq!(r["result"]["checked"]["transitions"], 4);
    assert_eq!(r["result"]["checked"]["actions_given"], true);
    assert!(r["result"]["divergence"].is_null());
    let nc: Vec<&str> = r["result"]["not_checked"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["code"].as_str().unwrap())
        .collect();
    assert!(nc.contains(&"liveness"), "{nc:?}");
}

#[test]
fn order_ok_log_conforms_without_actions() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log.as_object_mut().unwrap().remove("actions");
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["result"]["checked"]["actions_given"], false);
}

#[test]
fn order_bad_log_diverges_where_shipped_orders_are_cancelled() {
    let (m, s) = order();
    let r = check(&m, &s, &log_file("order-bad.json"));
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["kind"], "transition");
    assert_eq!(d["transition"]["from"], 2);
    assert_eq!(d["transition"]["to"], 3);
    // いちばん近い候補は cancel[o1]（ガード `o.status in Unpaid + Paid` が偽）
    let c0 = &d["candidates"][0];
    assert_eq!(c0["action"], "cancel");
    assert_eq!(c0["args"]["o"], json!(["o1"]));
    assert_eq!(c0["verdict"], "guard_failed");
    assert_eq!(c0["failed_guards"][0]["expr"], "o.status in Unpaid + Paid");
    // 状態の変化も出る（ログの名前で）
    assert_eq!(d["changes"][0]["removed"], json!([["o1", "Shipped"]]));
    assert_eq!(d["changes"][0]["added"], json!([["o1", "Cancelled"]]));
    // 2 つ目のずれ: 4→5 は ship[o2] だが、触れていない o1 の status まで変わった（フレーム違反）
    assert_eq!(r["result"]["later_count"], 1);
    let l = &r["result"]["later"][0];
    assert_eq!(l["transition"]["from"], 4);
    let c = &l["candidates"][0];
    assert_eq!(c["action"], "ship");
    assert_eq!(c["args"]["o"], json!(["o2"]));
    assert_eq!(c["verdict"], "frame_violated");
    assert_eq!(c["frame"][0]["relation"], "status");
    assert_eq!(c["frame"][0]["removed"], json!([["o1", "Cancelled"]]));
    assert_eq!(c["frame"][0]["added"], json!([["o1", "Shipped"]]));
}

#[test]
fn init_violation_is_reported_at_state_zero() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log["states"][0]["status"] = json!([["o1", "Paid"], ["o2", "Unpaid"]]);
    log.as_object_mut().unwrap().remove("actions");
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["kind"], "init");
    assert_eq!(d["state"], 0);
    assert_eq!(d["name"], "init");
    assert!(d["span"]["line"].as_u64().unwrap() > 1);
}

const INV_SPEC: &str = "
enum Status { Unpaid, Paid }
sig Order { var status: one Status, var note: lone Order }
invariant NoSelfNote { all o: Order | o.note != o }
init { all o: Order | o.status = Unpaid and no o.note }
action pay[o: Order] {
  o.status = Unpaid
  o.status' = Paid
}
action annotate[o: Order, p: Order] {
  o != p
  o.note' = p
}
";

fn inv_log(states: Value, actions: Option<Value>) -> Value {
    let mut v = json!({ "sigs": { "Order": ["a", "b"] }, "states": states });
    if let Some(a) = actions {
        v["actions"] = a;
    }
    v
}

#[test]
fn invariant_violation_is_named() {
    let m = load("inv.uso", INV_SPEC);
    let log = inv_log(
        json!([
            { "status": [["a", "Unpaid"], ["b", "Unpaid"]], "note": [] },
            { "status": [["a", "Unpaid"], ["b", "Unpaid"]], "note": [["a", "a"]] }
        ]),
        None,
    );
    let r = check(&m, INV_SPEC, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    // 遷移 0→1 は annotate[a, a] にも見えるが o != p が偽。状態 1 では invariant も破れている
    let all = [
        r["result"]["divergence"].clone(),
        r["result"]["later"][0].clone(),
    ];
    let inv = all.iter().find(|d| d["kind"] == "invariant").unwrap();
    assert_eq!(inv["state"], 1);
    assert_eq!(inv["name"], "invariant NoSelfNote");
    assert!(all.iter().any(|d| d["kind"] == "transition"));
    // 先に起きる遷移のずれが最初に出る
    assert_eq!(r["result"]["divergence"]["kind"], "transition");
}

#[test]
fn invariant_only_violation_with_valid_transition() {
    // 遷移は仕様どおりで、invariant だけが破れる: stutter でない action を使うため invariant を満たさない init から始める
    let spec = "
sig N { var v: one N }
invariant Distinct { all n: N | n.v != n }
init { all n: N | n.v = n }
";
    let m = load("inv2.uso", spec);
    let log = json!({
        "sigs": { "N": ["x"] },
        "states": [ { "v": [["x", "x"]] }, { "v": [["x", "x"]] } ]
    });
    let r = check(&m, spec, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["kind"], "invariant");
    assert_eq!(d["state"], 0);
    // 2 つ目の状態でも同じ invariant が破れる（action のない仕様なので遷移は自由）
    assert_eq!(r["result"]["later_count"], 1);
    assert_eq!(r["result"]["later"][0]["state"], 1);
}

#[test]
fn structure_violation_is_reported() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log.as_object_mut().unwrap().remove("actions");
    // o1 に status が 2 つある（one の多重度違反）
    log["states"][1]["status"] = json!([["o1", "Paid"], ["o1", "Unpaid"], ["o2", "Unpaid"]]);
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let all: Vec<Value> = std::iter::once(r["result"]["divergence"].clone())
        .chain(r["result"]["later"].as_array().unwrap().iter().cloned())
        .collect();
    let st = all.iter().find(|d| d["kind"] == "structure").unwrap();
    assert_eq!(st["state"], 1);
    // 構造のメッセージの原子は、ログの名前で書かれる（`#3` のような番号は出ない）
    let msg = st["message"].as_str().unwrap();
    assert!(msg.contains("o1"), "{msg}");
    assert!(!msg.contains('#'), "{msg}");
}

#[test]
fn logged_action_that_disagrees_is_reported() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    // 遷移 0→1 は pay[o1] だが、ログは ship[o1] と言っている
    log["actions"][0] = json!({ "name": "ship", "args": { "o": "o1" } });
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["transition"]["from"], 0);
    assert_eq!(d["given_action"]["name"], "ship");
    assert_eq!(d["candidates"].as_array().unwrap().len(), 1);
    let c = &d["candidates"][0];
    assert_eq!(c["action"], "ship");
    assert_eq!(c["verdict"], "guard_failed");
    assert_eq!(c["failed_guards"][0]["expr"], "o.status = Paid");
    assert_eq!(c["failed_updates"][0]["expr"], "o.status' = Shipped");
}

#[test]
fn frame_violation_names_the_row_that_changed() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    // pay[o1] の結果に加えて、触れていない o2 の status まで変わった
    log["states"][1]["status"] = json!([["o1", "Paid"], ["o2", "Cancelled"]]);
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["transition"]["from"], 0);
    assert_eq!(d["given_action"]["name"], "pay");
    let c = &d["candidates"][0];
    assert_eq!(c["verdict"], "frame_violated");
    assert_eq!(c["failed_guards"], json!([]));
    assert_eq!(c["failed_updates"], json!([]));
    assert_eq!(c["frame"][0]["relation"], "status");
    assert_eq!(c["frame"][0]["owner"], "Order");
    assert_eq!(c["frame"][0]["removed"], json!([["o2", "Unpaid"]]));
    assert_eq!(c["frame"][0]["added"], json!([["o2", "Cancelled"]]));
    // 次の遷移（1→2）は、状態が変わったあとの話なので、そこでもずれる
    assert!(r["result"]["later_count"].as_u64().unwrap() >= 1);
}

#[test]
fn logged_action_with_wrong_args_is_reported() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    // 状態は pay[o1] の結果だが、ログは o2 に対する pay と言っている（o2 の status は変わっていない）
    log["actions"][0] = json!({ "name": "pay", "args": { "o": "o2" } });
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let c = &r["result"]["divergence"]["candidates"][0];
    assert_eq!(c["verdict"], "update_failed");
    assert_eq!(c["args"]["o"], json!(["o2"]));
}

#[test]
fn unspecified_args_are_searched() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    log["actions"][0] = json!({ "name": "pay" });
    log["actions"][1] = Value::Null;
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "conforms", "{r:#}");
}

#[test]
fn stutter_is_allowed_by_default_and_forbidden_with_option() {
    let (m, s) = order();
    let mut log = log_file("order-ok.json");
    // 同じ状態を繰り返す（stuttering）
    let st = log["states"][1].clone();
    log["states"].as_array_mut().unwrap().insert(2, st);
    log["actions"] = Value::Null;
    log.as_object_mut().unwrap().remove("actions");
    let r = check(&m, &s, &log);
    assert_eq!(r["status"], "conforms", "{r:#}");
    // stutter を名指しもできる
    let mut named = log.clone();
    named["actions"] = json!([
        { "name": "pay", "args": { "o": "o1" } },
        { "name": "stutter" },
        { "name": "ship", "args": { "o": "o1" } },
        { "name": "cancel", "args": { "o": "o2" } },
        { "name": "refund", "args": { "o": "o2" } }
    ]);
    assert_eq!(check(&m, &s, &named)["status"], "conforms");
    // option stutter = off
    let off = format!("{s}\noption stutter = off\n");
    let m2 = load("order-off.uso", &off);
    let r = check(&m2, &off, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    assert_eq!(d["transition"]["from"], 1);
    let v: Vec<&str> = d["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["verdict"].as_str().unwrap())
        .collect();
    assert!(v.contains(&"stutter_forbidden"), "{v:?}");
    assert_eq!(r["result"]["checked"]["stutter_allowed"], false);
}

#[test]
fn static_instance_is_checked_against_invariants() {
    let s = example_text("perm.uso");
    let m = load("perm.uso", &s);
    // Admin は one sig なので名前で書ける。p1 を持つロール r1 を Admin に与える
    let good = json!({
        "sigs": { "Perm": ["p1"], "Role": ["r1"], "Doc": ["d1"] },
        "static": {
            "grants": [["r1", "p1"]],
            "roles": [["Admin", "r1"]],
            "level": [["d1", "Public"]],
            "readable": [["d1", "p1"]]
        }
    });
    let r = check(&m, &s, &good);
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["bounds"]["scopes"]["Perm"], 1);
    // ロールが自分自身を親にする（NoRoleCycle 違反）
    let mut cyc = good.clone();
    cyc["static"]["parent"] = json!([["r1", "r1"]]);
    let r = check(&m, &s, &cyc);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "invariant");
    assert_eq!(r["result"]["divergence"]["name"], "invariant NoRoleCycle");
    // Admin が権限を持たない（AdminHasAll 違反）
    let mut none = good.clone();
    none["static"]["roles"] = json!([]);
    let r = check(&m, &s, &none);
    assert_eq!(r["status"], "diverges");
    assert_eq!(r["result"]["divergence"]["name"], "invariant AdminHasAll");
}

#[test]
fn integers_in_logs_are_numbers() {
    let spec = "
sig Acct { var bal: one Int }
init { all a: Acct | a.bal = 0 }
action deposit[a: Acct] {
  a.bal' = plus[a.bal, 1]
}
";
    let m = load("int.uso", spec);
    let ok = json!({
        "sigs": { "Acct": ["x"] },
        "bits": 4,
        "states": [ { "bal": [["x", 0]] }, { "bal": [["x", 1]] }, { "bal": [["x", 2]] } ]
    });
    assert_eq!(check(&m, spec, &ok)["status"], "conforms");
    let bad = json!({
        "sigs": { "Acct": ["x"] },
        "states": [ { "bal": [["x", 0]] }, { "bal": [["x", 2]] } ]
    });
    let r = check(&m, spec, &bad);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(
        r["result"]["divergence"]["candidates"][0]["action"],
        "deposit"
    );
    // 範囲外の整数は invalid_log
    let big = json!({ "sigs": { "Acct": ["x"] }, "states": [ { "bal": [["x", 99]] } ] });
    let r = check(&m, spec, &big);
    assert_eq!(r["status"], "invalid_log", "{r:#}");
    assert_eq!(r["diagnostics"][0]["code"], "E0704");
}

// ---- ログの誤り ----

fn invalid(model: &Model, spec: &str, log: Value) -> Value {
    let r = check(model, spec, &log);
    assert_eq!(r["status"], "invalid_log", "{r:#}");
    assert!(r["result"].is_null());
    r
}

fn codes(r: &Value) -> Vec<String> {
    r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn invalid_logs_are_reported_with_codes() {
    let (m, s) = order();
    let base = log_file("order-ok.json");
    // オブジェクトでない
    let r = invalid(&m, &s, json!([1, 2]));
    assert_eq!(codes(&r), ["E0701"]);
    // 知らないキー（states の打ち間違い）
    let mut v = base.clone();
    v["state"] = v["states"].clone();
    let r = invalid(&m, &s, v);
    assert!(codes(&r).contains(&"E0701".to_string()), "{r:#}");
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("state"),
        "{r:#}"
    );
    // 仕様にない sig
    let mut v = base.clone();
    v["sigs"]["Ordr"] = json!(["o9"]);
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0702"]);
    // 仕様にないフィールド
    let mut v = base.clone();
    v["states"][0]["statu"] = json!([]);
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0702"]);
    // 宣言されていない atom
    let mut v = base.clone();
    v["states"][1]["status"] = json!([["o1", "Paid"], ["zz", "Unpaid"]]);
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0703"]);
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("zz")
    );
    // タプルの長さ（status は [持ち主, 値] の 2 個）
    let mut v = base.clone();
    v["states"][1]["status"] = json!([["o1"]]);
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0704"]);
    // var のフィールドを static に書く
    let mut v = base.clone();
    v["static"]["status"] = json!([]);
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0702"]);
    // static に sig を書く（黙って無視せず E0702）
    for key in ["sig:Order", "Order"] {
        let mut v = base.clone();
        v["static"][key] = json!(["o1"]);
        let r = invalid(&m, &s, v);
        assert_eq!(codes(&r), ["E0702"], "{key}");
    }
    // 別の階層の sig に同じ atom
    let mut v = base.clone();
    v["sigs"]["Item"] = json!(["o1"]);
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0703"]);
    // actions の長さが遷移の数と違う
    let mut v = base.clone();
    v["actions"].as_array_mut().unwrap().pop();
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0705"]);
    // 仕様にない action・引数
    let mut v = base.clone();
    v["actions"][0] = json!({ "name": "payy", "args": { "o": "o1" } });
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0702"]);
    let mut v = base.clone();
    v["actions"][0] = json!({ "name": "pay", "args": { "x": "o1" } });
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0702"]);
    // enum の値は sigs に書けない
    let mut v = base.clone();
    v["sigs"]["Status"] = json!(["Paid"]);
    let r = invalid(&m, &s, v);
    assert_eq!(codes(&r), ["E0702"]);
    // 診断にはログのファイル名が入る
    assert_eq!(r["diagnostics"][0]["span"]["file"], "log.json");
}

#[test]
fn log_that_is_not_json_is_invalid_log() {
    let (m, s) = order();
    let src = SourceInfo {
        file: "order.uso",
        text: &s,
    };
    let r =
        serde_json::to_value(check_log_text(&m, &src, &[], "log.json", "{ \"states\": [")).unwrap();
    assert_eq!(r["status"], "invalid_log");
    assert_eq!(r["diagnostics"][0]["code"], "E0701");
    assert_eq!(r["diagnostics"][0]["span"]["file"], "log.json");
    let ok = std::fs::read_to_string(format!(
        "{}/../../examples/conformance/order-ok.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let r = serde_json::to_value(check_log_text(&m, &src, &[], "log.json", &ok)).unwrap();
    assert_eq!(r["status"], "conforms");
}

// ---- 2. 往復（testgen → trace） ----

/// testgen の出力を JSON の文字列にして読み戻し、すべてのケースを `trace` に通す。
/// 返すのは（accept の数, reject の数）。
fn roundtrip(name: &str, spec: &str, opts: &GenOptions) -> (usize, usize) {
    let m = load(name, spec);
    let src = SourceInfo {
        file: name,
        text: spec,
    };
    let g = generate_json::<BatSatBackend>(&m, &src, &[], opts);
    let text = serde_json::to_string(&g).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(
        v["status"] == "ok" || v["status"] == "unsat",
        "{name}: {}",
        v["diagnostics"]
    );
    assert_eq!(v["bounds"]["complete"], false);
    assert!(v["bounds"]["count"].as_u64().unwrap() >= 1);
    let (mut accept, mut reject) = (0, 0);
    let mut seen = std::collections::BTreeSet::new();
    for c in v["cases"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        assert!(!c["reason"].as_str().unwrap().is_empty(), "{name} {id}");
        match (c["expect"].as_str().unwrap(), c["kind"].as_str().unwrap()) {
            ("accept", kind) => {
                accept += 1;
                assert!(kind == "trace" || kind == "instance");
                // accept のケースは、互いに違う（本質的に違うものだけを出す）
                let mut key = c.clone();
                for k in ["id", "reason", "reason_en"] {
                    key.as_object_mut().unwrap().remove(k);
                }
                assert!(seen.insert(key.to_string()), "{name} {id} が重複しています");
                let r = check(&m, spec, c);
                assert_eq!(r["status"], "conforms", "{name} {id}: {r:#}");
                assert!(r["result"]["divergence"].is_null());
                if kind == "trace" {
                    let n = c["states"].as_array().unwrap().len();
                    assert_eq!(c["actions"].as_array().unwrap().len(), n - 1);
                    assert_eq!(r["result"]["checked"]["transitions"], n - 1);
                }
            }
            ("reject", "step") => {
                reject += 1;
                // 前置きのログは適合し、拒むべき操作を足した再生はその遷移でずれる
                let prefix = check(&m, spec, c);
                assert_eq!(prefix["status"], "conforms", "{name} {id}: {prefix:#}");
                let replay = replay_reject_step(c).unwrap();
                let r = check(&m, spec, &replay);
                assert_eq!(r["status"], "diverges", "{name} {id}: {r:#}");
                let d = &r["result"]["divergence"];
                let last = replay["states"].as_array().unwrap().len() - 2;
                assert_eq!(d["kind"], "transition", "{name} {id}");
                assert_eq!(d["transition"]["from"], last, "{name} {id}");
                assert_eq!(d["given_action"]["name"], c["attempt"]["name"]);
                assert_eq!(d["candidates"][0]["verdict"], "guard_failed", "{name} {id}");
                assert_eq!(r["result"]["later_count"], 0);
                assert!(!c["failed_guards"].as_array().unwrap().is_empty());
            }
            ("reject", "instance") => {
                reject += 1;
                let r = check(&m, spec, c);
                assert_eq!(r["status"], "diverges", "{name} {id}: {r:#}");
                let d = &r["result"]["divergence"];
                assert_eq!(d["kind"], "invariant", "{name} {id}");
                // 名指しした invariant だけを破る
                assert_eq!(d["name"], c["violates"], "{name} {id}");
                assert_eq!(r["result"]["later_count"], 0, "{name} {id}: {r:#}");
            }
            other => panic!("{name} {id}: 知らないケース {other:?}"),
        }
    }
    assert_eq!(v["summary"]["accept"], accept);
    assert_eq!(v["summary"]["reject"], reject);
    (accept, reject)
}

#[test]
fn testgen_order_roundtrip() {
    let s = example_text("order.uso");
    let (a, r) = roundtrip("order.uso", &s, &GenOptions::default());
    assert_eq!(a, 3);
    assert!(r >= 4, "reject が少なすぎます: {r}");
}

#[test]
fn testgen_order_reject_covers_every_action() {
    let s = example_text("order.uso");
    let m = load("order.uso", &s);
    let src = SourceInfo {
        file: "order.uso",
        text: &s,
    };
    let g = generate_json::<BatSatBackend>(&m, &src, &[], &GenOptions::default());
    let v = serde_json::to_value(&g).unwrap();
    let mut names: Vec<String> = v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["kind"] == "step")
        .map(|c| c["attempt"]["name"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(names, ["cancel", "pay", "refund", "ship"]);
    // 「どこまで調べたか」が出る
    assert_eq!(v["bounds"]["steps"], 4);
    assert_eq!(v["bounds"]["steps_used"], 4);
    assert_eq!(v["bounds"]["scopes"]["Order"], 2);
    assert_eq!(v["bounds"]["exhausted"], false);
    assert_eq!(v["summary"]["mode"], "state_machine");
}

#[test]
fn testgen_count_and_steps_are_respected() {
    let s = example_text("order.uso");
    let m = load("order.uso", &s);
    let src = SourceInfo {
        file: "order.uso",
        text: &s,
    };
    let opts = GenOptions {
        count: 5,
        steps: 3,
        scope: 1,
        ..GenOptions::default()
    };
    let g = serde_json::to_value(generate_json::<BatSatBackend>(&m, &src, &[], &opts)).unwrap();
    let accepts: Vec<&Value> = g["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["expect"] == "accept")
        .collect();
    assert!(!accepts.is_empty() && accepts.len() <= 5);
    for c in &accepts {
        assert_eq!(c["states"].as_array().unwrap().len(), 3);
    }
    // 注文 1 つ・3 状態の道は、有限個（本質的に違うものが尽きる）
    assert_eq!(g["bounds"]["exhausted"], accepts.len() < 5);
}

#[test]
fn testgen_structure_perm_roundtrip() {
    let s = example_text("perm.uso");
    let (a, r) = roundtrip("perm.uso", &s, &GenOptions::default());
    assert_eq!(a, 3);
    // invariant は 3 つ（NoRoleCycle・AdminHasAll・SecretNeedsPerm）。どれも 1 つだけ破れる
    assert_eq!(r, 3);
}

#[test]
fn testgen_structure_reject_names_the_invariant() {
    let s = example_text("perm.uso");
    let m = load("perm.uso", &s);
    let src = SourceInfo {
        file: "perm.uso",
        text: &s,
    };
    let g = serde_json::to_value(generate_json::<BatSatBackend>(
        &m,
        &src,
        &[],
        &GenOptions::default(),
    ))
    .unwrap();
    let mut names: Vec<String> = g["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["expect"] == "reject")
        .map(|c| c["violates"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "invariant AdminHasAll",
            "invariant NoRoleCycle",
            "invariant SecretNeedsPerm"
        ]
    );
    assert_eq!(g["summary"]["mode"], "structure");
    assert!(g["bounds"]["steps"].is_null());
}

#[test]
fn testgen_redundant_invariant_is_skipped_with_a_reason() {
    // B は常に成り立つ（A に関係なく導かれる）ので、B だけを破るインスタンスは作れない
    let spec = "
sig N { next: lone N }
invariant A { all n: N | n.next != n }
invariant B { all n: N | n.next != n or some n.next }
";
    let m = load("red.uso", spec);
    let src = SourceInfo {
        file: "red.uso",
        text: spec,
    };
    let g = serde_json::to_value(generate_json::<BatSatBackend>(
        &m,
        &src,
        &[],
        &GenOptions::default(),
    ))
    .unwrap();
    assert_eq!(g["status"], "ok", "{g:#}");
    let sk = g["skipped"].as_array().unwrap();
    assert_eq!(sk.len(), 1, "{g:#}");
    assert_eq!(sk[0]["what"], "invariant B");
    assert!(sk[0]["reason"].as_str().unwrap().contains("導かれる"));
    let rej: Vec<&Value> = g["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["expect"] == "reject")
        .collect();
    assert_eq!(rej.len(), 1);
    assert_eq!(rej[0]["violates"], "invariant A");
}

#[test]
fn testgen_contradictory_spec_is_unsat() {
    let spec = "sig N {}\ninvariant Some1 { some N }\ninvariant None1 { no N }\n";
    let m = load("contra.uso", spec);
    let src = SourceInfo {
        file: "contra.uso",
        text: spec,
    };
    let g = serde_json::to_value(generate_json::<BatSatBackend>(
        &m,
        &src,
        &[],
        &GenOptions::default(),
    ))
    .unwrap();
    assert_eq!(g["status"], "unsat", "{g:#}");
    assert_eq!(g["summary"]["accept"], 0);
}

#[test]
fn testgen_classic_temporal_specs_roundtrip() {
    let opts = GenOptions {
        count: 2,
        steps: 4,
        scope: 2,
        ..GenOptions::default()
    };
    for name in [
        "mutex_peterson",
        "river_crossing",
        "philosophers_waiter",
        "mutex_naive",
    ] {
        let s = classic(name);
        let (a, r) = roundtrip(name, &s, &opts);
        assert!(a >= 1, "{name}: accept がありません");
        assert!(r >= 1, "{name}: reject がありません");
    }
    // 3 ノードのリング（スコープを 3 に）
    let s = classic("leader_ring");
    let opts3 = GenOptions {
        scope: 3,
        ..opts.clone()
    };
    let (a, _) = roundtrip("leader_ring", &s, &opts3);
    assert!(a >= 1);
}

#[test]
fn testgen_classic_structure_specs_roundtrip() {
    let opts = GenOptions {
        count: 2,
        scope: 4,
        ..GenOptions::default()
    };
    for name in ["queens4", "family", "filesystem", "address_book"] {
        let s = classic(name);
        let (a, _) = roundtrip(name, &s, &opts);
        assert!(a >= 1, "{name}");
    }
}

#[test]
fn testgen_hotel_with_var_sigs_roundtrip() {
    let s = classic("hotel_fixed");
    let opts = GenOptions {
        count: 2,
        steps: 4,
        scope: 2,
        ..GenOptions::default()
    };
    let (a, r) = roundtrip("hotel_fixed", &s, &opts);
    assert!(a >= 1 && r >= 1);
}

#[test]
fn testgen_var_sig_specs_roundtrip() {
    // var sig（存在する原子が増減する）: 所属は各状態に、sig の名前のキーで書かれる
    let s = std::fs::read_to_string(format!(
        "{}/tests/temporal_specs/var_sigs.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let opts = GenOptions {
        count: 3,
        steps: 4,
        scope: 2,
        ..GenOptions::default()
    };
    let (a, _) = roundtrip("var_sigs.uso", &s, &opts);
    assert_eq!(a, 3);
    let m = load("var_sigs.uso", &s);
    let src = SourceInfo {
        file: "var_sigs.uso",
        text: &s,
    };
    let g = serde_json::to_value(generate_json::<BatSatBackend>(&m, &src, &[], &opts)).unwrap();
    let c = &g["cases"][0];
    assert!(c["states"][0]["Session"].as_array().unwrap().is_empty());
    assert!(!c["states"][1]["Session"].as_array().unwrap().is_empty());
    // 手で書いたログ: 存在しない Session を logout すると、仕様のずれ
    let log = json!({
        "sigs": { "User": ["u1"] },
        "states": [
            { "Session": [], "who": [] },
            { "Session": ["s1"], "who": [["s1", "u1"]] },
            { "Session": [], "who": [] }
        ],
        "actions": [ { "name": "login", "args": { "u": "u1" } }, { "name": "logout", "args": { "s": "s1" } } ]
    });
    assert_eq!(check(&m, &s, &log)["status"], "conforms");
    let mut bad = log.clone();
    bad["states"][2] = json!({ "Session": ["s1"], "who": [] });
    let r = check(&m, &s, &bad);
    assert_eq!(r["status"], "diverges", "{r:#}");
}

// B9（Round 25）: 既定と違う整数の幅（`--bits`）で作ったケースのログに `bits` を書く。
// 書かないと、読み直す側は既定の幅（4）で調べ、`#N < 17`（17 は 4 bits に収まらない）の accept が
// 「仕様と食い違う」（E0900）になっていた
#[test]
fn testgen_cases_carry_a_non_default_bit_width() {
    let instance = "sig N {}\ninvariant Small { #N < 17 }\n";
    let machine = "one sig C { var n: one Int }\ninit { C.n = 0 }\naction inc { C.n < 20 and C.n' = plus[C.n, 1] }\ninvariant Low { C.n < 20 }\n";
    for (name, spec) in [
        ("bits_instance.uso", instance),
        ("bits_machine.uso", machine),
    ] {
        let opts = GenOptions {
            scope: 3,
            steps: 4,
            bits: Some(6),
            ..GenOptions::default()
        };
        let (accept, _) = roundtrip(name, spec, &opts);
        assert!(accept >= 1, "{name}");
        let m = load(name, spec);
        let src = SourceInfo {
            file: name,
            text: spec,
        };
        let v = serde_json::to_value(generate_json::<BatSatBackend>(&m, &src, &[], &opts)).unwrap();
        for c in v["cases"].as_array().unwrap() {
            assert_eq!(c["bits"], 6, "{name}: {c}");
        }
    }
    // 既定の幅なら書かない（今までの出力と同じ）
    let spec = "sig N {}\ninvariant Small { #N < 5 }\n";
    let m = load("bits_default.uso", spec);
    let src = SourceInfo {
        file: "bits_default.uso",
        text: spec,
    };
    let v = serde_json::to_value(generate_json::<BatSatBackend>(
        &m,
        &src,
        &[],
        &GenOptions {
            scope: 3,
            ..GenOptions::default()
        },
    ))
    .unwrap();
    for c in v["cases"].as_array().unwrap() {
        assert!(c.get("bits").is_none(), "{c}");
    }
}
