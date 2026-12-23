//! Round 19: ITF（Quint・Apalache 系のトレース形式）との相互変換。
//!
//! - 往復: ログ → ITF → ログ が元に戻る（`testgen` のケース・`examples/conformance/` のログ・列・部分集合・整数・部分ログ）
//! - 手で書いた ITF（Quint の出力をまねた小さなもの。値の種類ごと）が期待どおりのログになり、`trace` が判定できる
//! - 写せない値・写像の誤りの診断（E0720〜E0725）と警告（E0726）

use serde_json::{Value, json};
use uso800_core::conformance::check_log;
use uso800_core::itf::{check_itf_text, itf_to_log, log_to_itf};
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

fn check_itf(model: &Model, spec: &str, itf: &Value, map: Option<&Value>) -> Value {
    let src = SourceInfo {
        file: "spec.uso",
        text: spec,
    };
    let mt = map.map(|m| m.to_string());
    let r = check_itf_text::<BatSatBackend>(
        model,
        &src,
        &[],
        "trace.itf.json",
        &itf.to_string(),
        mt.as_deref().map(|t| ("map.json", t)),
        &Default::default(),
    );
    serde_json::to_value(r).unwrap()
}

fn codes(r: &Value) -> Vec<String> {
    r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect()
}

fn err_codes(model: &Model, itf: &Value, map: Option<&Value>) -> Vec<String> {
    match itf_to_log(model, itf, map) {
        Ok(x) => panic!("読めてしまった: {:#}", x.log),
        Err(es) => es.iter().map(|e| e.code.to_string()).collect(),
    }
}

/// 比べるための正規形: 行・atom の並びを揃え、空の配列を落とす（省略は「空」と同じ）。
fn norm(v: &Value) -> Value {
    fn rows(a: &[Value]) -> Value {
        // 列の短い形 [持ち主, [要素, …]] は長い形に展開して比べる
        let mut xs: Vec<Value> = Vec::new();
        for r in a {
            match r.as_array().map(Vec::as_slice) {
                Some([o, Value::Array(es)]) => {
                    for (i, e) in es.iter().enumerate() {
                        xs.push(json!([o, i, e]));
                    }
                }
                _ => xs.push(r.clone()),
            }
        }
        xs.sort_by_key(|x| x.to_string());
        Value::Array(xs)
    }
    fn rel_map(m: &serde_json::Map<String, Value>) -> Value {
        let mut out = serde_json::Map::new();
        for (k, v) in m {
            match v {
                Value::Array(a) if a.is_empty() => {}
                Value::Array(a) => {
                    out.insert(k.clone(), rows(a));
                }
                other => {
                    out.insert(k.clone(), other.clone());
                }
            }
        }
        Value::Object(out)
    }
    let mut o = v.as_object().unwrap().clone();
    for k in ["sigs", "static"] {
        if let Some(Value::Object(m)) = o.get(k) {
            let n = rel_map(m);
            if n.as_object().unwrap().is_empty() {
                o.remove(k);
            } else {
                o.insert(k.into(), n);
            }
        }
    }
    let states: Vec<Value> = o
        .get("states")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|s| rel_map(s.as_object().unwrap())).collect())
        .unwrap_or_else(|| vec![json!({})]);
    o.insert("states".into(), Value::Array(states));
    if let Some(Value::Array(u)) = o.get("unobserved") {
        o.insert("unobserved".into(), rows(u));
    }
    Value::Object(o)
}

fn assert_roundtrip(m: &Model, log: &Value, what: &str) {
    let itf = log_to_itf(m, log).unwrap_or_else(|e| panic!("{what}: {e:?}"));
    // 文字列にして読み戻す（書いた ITF そのものを読む）
    let itf: Value = serde_json::from_str(&itf.to_string()).unwrap();
    assert!(itf["vars"].is_array() && itf["states"].is_array(), "{what}");
    let back = itf_to_log(m, &itf, None).unwrap_or_else(|e| panic!("{what}: {e:?}\n{itf:#}"));
    assert!(back.warnings.is_empty(), "{what}: {:?}", back.warnings);
    assert_eq!(norm(&back.log), norm(log), "{what}\nITF: {itf:#}");
}

/// testgen のケースをすべて往復させる。返すのは件数。
fn gen_roundtrip(name: &str, spec: &str, opts: &GenOptions) -> usize {
    let m = load(name, spec);
    let src = SourceInfo {
        file: name,
        text: spec,
    };
    let g = serde_json::to_value(generate_json::<BatSatBackend>(&m, &src, &[], opts)).unwrap();
    let mut n = 0;
    for c in g["cases"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        assert_roundtrip(&m, c, &format!("{name} {id}"));
        // 読み戻したログの判定が元と同じ
        let itf = log_to_itf(&m, c).unwrap();
        let back = itf_to_log(&m, &itf, None).unwrap();
        let a = check(&m, spec, c);
        let b = check(&m, spec, &back.log);
        assert_eq!(a["status"], b["status"], "{name} {id}");
        n += 1;
    }
    n
}

const QUEUE: &str = "
sig Item {}
sig Queue { var items: seq Item }
init { all q: Queue | isEmpty[q.items] }
action push[q: Queue, e: Item] { q.items' = add[q.items, e] }
action pop[q: Queue] { some q.items and q.items' = rest[q.items] }
action load[q: Queue, s: seq Item] { #s <= 2 and q.items' = s }
invariant { all q: Queue | #q.items <= 2 }
";

const DOCS: &str = "
sig User {}
sig Admin in User {}
sig Doc { var owner: lone User, var editors: set Admin }
init { no Doc.owner and no Doc.editors }
action assign[d: Doc, u: User] { no d.owner and d.owner' = u }
action promote[d: Doc, a: Admin] { d.editors' = d.editors + a }
invariant { all d: Doc | d.editors in User }
";

const COUNTER: &str = "
sig Counter { var n: one Int }
init { all c: Counter | c.n = 0 }
action inc[c: Counter] { c.n' = plus[c.n, 1] }
action reset[c: Counter] { c.n' = 0 }
";

const MSGS: &str = "
sig Node {}
sig Msg { var to: lone Node, var from: set Node }
one sig Cfg { var phase: one Node }
init { no Msg.to and no Msg.from }
";

// ---- 1. 往復 ----

#[test]
fn roundtrip_testgen_order_and_perm() {
    let order = example_text("order.uso");
    let opts = GenOptions {
        count: 6,
        steps: 5,
        rejects_per_action: 4,
        ..GenOptions::default()
    };
    let a = gen_roundtrip("order.uso", &order, &opts);
    assert!(a >= 10, "{a}");
    let perm = example_text("perm.uso");
    let b = gen_roundtrip("perm.uso", &perm, &GenOptions::default());
    assert!(b >= 3, "{b}");
    println!("往復: order {a} 件・perm {b} 件");
}

#[test]
fn roundtrip_testgen_seq_subset_int_and_dir_specs() {
    let mut total = 0;
    total += gen_roundtrip("queue.uso", QUEUE, &GenOptions::default());
    total += gen_roundtrip("docs.uso", DOCS, &GenOptions::default());
    total += gen_roundtrip("counter.uso", COUNTER, &GenOptions::default());
    // 構造だけの仕様（instance）のケース
    let dir = format!("{}/tests/specs", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "uso"))
        .collect();
    files.sort();
    let mut specs = 0;
    for p in files {
        let text = std::fs::read_to_string(&p).unwrap();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let l = typeck::load(&name, &text);
        if l.has_errors() || l.model.is_none() {
            continue;
        }
        let m = l.model.unwrap();
        let src = SourceInfo {
            file: &name,
            text: &text,
        };
        let g = serde_json::to_value(generate_json::<BatSatBackend>(
            &m,
            &src,
            &[],
            &GenOptions::default(),
        ))
        .unwrap();
        if g["status"] != "ok" {
            continue;
        }
        for c in g["cases"].as_array().unwrap() {
            assert_roundtrip(&m, c, &format!("{name} {}", c["id"]));
            total += 1;
        }
        specs += 1;
    }
    assert!(specs >= 5, "{specs}");
    println!("往復: 合計 {total} 件（構造の仕様 {specs} 個）");
    assert!(total >= 40, "{total}");
}

#[test]
fn roundtrip_example_logs_including_partial() {
    let order = example_text("order.uso");
    let m = load("order.uso", &order);
    let mut n = 0;
    for f in [
        "order-ok.json",
        "order-bad.json",
        "order-partial-ok.json",
        "order-partial-bad.json",
    ] {
        let log: Value = serde_json::from_str(&example_text(&format!("conformance/{f}"))).unwrap();
        assert_roundtrip(&m, &log, f);
        // 判定も同じ（ずれの場所・部分ログの埋まり方）
        let itf = log_to_itf(&m, &log).unwrap();
        let back = itf_to_log(&m, &itf, None).unwrap().log;
        let (a, b) = (check(&m, &order, &log), check(&m, &order, &back));
        assert_eq!(a["status"], b["status"], "{f}");
        assert_eq!(
            a["result"]["divergence"]["kind"], b["result"]["divergence"]["kind"],
            "{f}"
        );
        n += 1;
    }
    assert_eq!(n, 4);
}

#[test]
fn roundtrip_seq_gap_and_short_form_and_unobserved() {
    let m = load("queue.uso", QUEUE);
    // 短い形・添字が飛んだ列（構造のずれを見つけるためのログ）・空の列
    let log = json!({
        "sigs": { "Item": ["a", "b"], "Queue": ["q", "r"] },
        "states": [
            { "items": [["q", ["a", "b"]]] },
            { "items": [["q", 0, "a"], ["q", 2, "b"]] }
        ]
    });
    assert_roundtrip(&m, &log, "seq");
    let log = json!({
        "sigs": { "Item": ["a"], "Queue": ["q"] },
        "unobserved": ["items"],
        "states": [ {}, {} ]
    });
    assert_roundtrip(&m, &log, "unobserved");
    // 列の引数
    let log = json!({
        "sigs": { "Item": ["a", "b"], "Queue": ["q"] },
        "states": [ { "items": [] }, { "items": [["q", ["b", "a"]]] } ],
        "actions": [ { "name": "load", "args": { "q": "q", "s": ["b", "a"] } } ]
    });
    assert_roundtrip(&m, &log, "seq args");
    let itf = log_to_itf(&m, &log).unwrap();
    assert_eq!(itf["states"][1]["mbt::nondetPicks"]["s"], json!(["b", "a"]));
}

#[test]
fn roundtrip_ints_subset_null_and_one_sig_owner() {
    let m = load("counter.uso", COUNTER);
    let log = json!({
        "sigs": { "Counter": ["c1"] }, "bits": 6,
        "states": [ { "n": [["c1", 0]] }, { "n": [["c1", -3]] }, { "n": null } ],
        "actions": [ { "name": "inc", "args": { "c": "c1" } }, null ]
    });
    assert_roundtrip(&m, &log, "int");
    let itf = log_to_itf(&m, &log).unwrap();
    assert_eq!(
        itf["states"][1]["n"],
        json!({"#map": [["c1", {"#bigint": "-3"}]]})
    );
    assert_eq!(itf["states"][2]["n"], json!({"#unserializable": "unknown"}));
    let m = load("docs.uso", DOCS);
    let log = json!({
        "sigs": { "User": ["u1", "u2"], "Admin": ["u2"], "Doc": ["d"] },
        "states": [ {}, { "owner": [["d", "u1"]], "editors": [["d", "u2"]] } ],
        "actions": [ { "name": "assign", "args": { "d": "d", "u": "u1" } } ]
    });
    assert_roundtrip(&m, &log, "subset");
    let m = load("msgs.uso", MSGS);
    let log = json!({
        "sigs": { "Node": ["n1", "n2"], "Msg": ["m"] },
        "states": [ { "phase": [["Cfg", "n1"]] }, { "phase": [["Cfg", "n2"]], "from": [["m", "n1"], ["m", "n2"]] } ]
    });
    assert_roundtrip(&m, &log, "one sig");
}

#[test]
fn log_meta_survives_roundtrip() {
    let order = example_text("order.uso");
    let m = load("order.uso", &order);
    let log = json!({
        "id": "t1", "kind": "step", "expect": "reject", "reason": "理由",
        "attempt": { "name": "pay", "args": { "o": "o1" } }, "failed_guards": ["o.status = Unpaid"],
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "states": [ { "status": [["o1", "Paid"]], "refunded": [] } ]
    });
    assert_roundtrip(&m, &log, "meta");
    let back = itf_to_log(&m, &log_to_itf(&m, &log).unwrap(), None)
        .unwrap()
        .log;
    assert_eq!(back["attempt"], log["attempt"]);
    assert_eq!(back["id"], "t1");
}

#[test]
fn concurrent_log_cannot_be_written() {
    let order = example_text("order.uso");
    let m = load("order.uso", &order);
    let log: Value =
        serde_json::from_str(&example_text("conformance/order-nodes-ok.json")).unwrap();
    let e = log_to_itf(&m, &log).unwrap_err();
    assert_eq!(e[0].code, "E0720");
}

// ---- 2. 手で書いた ITF ----

fn bi(n: i64) -> Value {
    json!({ "#bigint": n.to_string() })
}

/// Quint の出力の形（`vars`・`states`・`#meta`・`mbt::`）をまねた、注文の ITF。
fn quint_like_order() -> Value {
    let st = |o1: &str, o2: &str, act: &str, picks: Value| {
        json!({
            "#meta": { "index": 0 },
            "status": { "#map": [["o1", o1], ["o2", o2]] },
            "refunded": { "#map": [] },
            "mbt::actionTaken": act,
            "mbt::nondetPicks": picks
        })
    };
    json!({
        "#meta": { "format": "ITF", "format-description": "https://apalache-mc.org/docs/adr/015adr-trace.html",
                   "source": "order.qnt", "varTypes": { "status": "str -> str" } },
        "vars": ["status", "refunded", "mbt::actionTaken", "mbt::nondetPicks"],
        "states": [
            st("Unpaid", "Unpaid", "init", json!({})),
            st("Paid", "Unpaid", "pay", json!({ "o": { "tag": "Some", "value": "o1" } })),
            st("Shipped", "Unpaid", "ship", json!({ "o": { "tag": "Some", "value": "o1" } })),
            st("Shipped", "Cancelled", "cancel", json!({ "o": { "tag": "Some", "value": "o2" } }))
        ]
    })
}

#[test]
fn quint_like_trace_conforms_and_diverges() {
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    // 写像: sigs で原子を宣言する。items（変数にない）は未知になる → 部分ログとして SAT で埋める
    let map = json!({ "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] } });
    let r = check_itf(&m, &spec, &quint_like_order(), Some(&map));
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["result"]["checked"]["transitions"], 3);
    assert_eq!(r["result"]["checked"]["actions_given"], true);
    // 間違い: shipped の注文をキャンセル
    let mut bad = quint_like_order();
    bad["states"][3]["status"] = json!({ "#map": [["o1", "Cancelled"], ["o2", "Unpaid"]] });
    bad["states"][3]["mbt::actionTaken"] = json!("cancel");
    bad["states"][3]["mbt::nondetPicks"] = json!({ "o": "o1" });
    let r = check_itf(&m, &spec, &bad, Some(&map));
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "transition");
    assert_eq!(r["result"]["divergence"]["transition"]["from"], 2);
    assert_eq!(r["result"]["divergence"]["transition"]["to"], 3);
    // action の名前がなければ（`mbt` なし）どの action でもよい: それでもずれる
    let mut anon = bad.clone();
    for s in anon["states"].as_array_mut().unwrap() {
        s.as_object_mut().unwrap().remove("mbt::actionTaken");
        s.as_object_mut().unwrap().remove("mbt::nondetPicks");
    }
    anon["vars"] = json!(["status", "refunded"]);
    let r = check_itf(&m, &spec, &anon, Some(&map));
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["checked"]["actions_given"], false);
}

#[test]
fn value_kinds_are_mapped() {
    // 整数 #bigint・文字列・集合 #set・マップ #map・レコード・タプル #tup・和型 tag・列（配列）
    let spec = "
sig Item {}
enum Color { Red, Green }
sig Box {
  var color: one Color,
  var tags: set Item,
  var link: Item -> Item,
  var count: one Int,
  var label: lone String,
  var items: seq Item
}
init { all b: Box | b.color = Red and no b.tags and no b.link and b.count = 0 and no b.label and no b.items }
";
    let m = load("box.uso", spec);
    let itf = json!({
        "vars": ["color", "tags", "link", "count", "label", "items"],
        "states": [
            { "color": { "#map": [["b1", { "tag": "Red", "value": { "#tup": [] } }]] },
              "tags": { "b1": { "#set": [] } },
              "link": { "#map": [] },
              "count": { "#map": [["b1", bi(0)]] },
              "label": { "#map": [] },
              "items": { "#map": [] } },
            { "color": { "#map": [["b1", "Green"]] },
              "tags": { "#map": [["b1", { "#set": ["x", "y"] }]] },
              "link": { "#set": [{ "#tup": ["b1", "x", "y"] }] },
              "count": { "#map": [["b1", bi(7)]] },
              "label": { "#map": [["b1", "hello"]] },
              "items": { "#map": [["b1", ["y", "x"]]] } }
        ]
    });
    let map = json!({ "sigs": { "Box": ["b1"] }, "bits": 5 });
    let log = itf_to_log(&m, &itf, Some(&map)).unwrap().log;
    assert_eq!(log["bits"], 5);
    let s1 = &log["states"][1];
    assert_eq!(s1["color"], json!([["b1", "Green"]]));
    assert_eq!(s1["tags"], json!([["b1", "x"], ["b1", "y"]]));
    assert_eq!(s1["link"], json!([["b1", "x", "y"]]));
    assert_eq!(s1["count"], json!([["b1", 7]]));
    assert_eq!(s1["label"], json!([["b1", { "str": "hello" }]]));
    assert_eq!(s1["items"], json!([["b1", 0, "y"], ["b1", 1, "x"]]));
    assert_eq!(log["states"][0]["color"], json!([["b1", "Red"]]));
    assert_eq!(log["sigs"]["Item"], json!(["x", "y"]));
    assert_eq!(log["states"][0]["tags"], json!([]));
}

#[test]
fn record_by_owner_and_bool_set_and_atom_rename() {
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    let itf = json!({
        "vars": ["status", "refunded", "items"],
        "states": [
            { "status": { "o1": "UNPAID" }, "refunded": {},
              "items": { "#map": [["o1", { "#map": [["i1", true], ["i2", false]] }]] } },
            { "status": { "o1": "PAID" }, "refunded": {},
              "items": { "#map": [["o1", { "#map": [["i1", true], ["i2", false]] }]] } }
        ]
    });
    let map = json!({
        "atoms": { "UNPAID": "Unpaid", "PAID": "Paid" },
        "sigs": { "Order": ["o1"] }
    });
    let log = itf_to_log(&m, &itf, Some(&map)).unwrap().log;
    assert_eq!(log["states"][1]["status"], json!([["o1", "Paid"]]));
    assert_eq!(log["static"]["items"], json!([["o1", "i1"]]));
    let r = check_itf(&m, &spec, &itf, Some(&map));
    assert_eq!(r["status"], "conforms", "{r:#}");
    // 遷移 Unpaid -> Paid は pay（引数の指定なし）で説明できる
    assert_eq!(r["result"]["checked"]["transitions"], 1);
}

#[test]
fn missing_vars_become_unobserved_or_empty() {
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    let itf = json!({
        "vars": ["status"],
        "states": [
            { "status": { "#map": [["o1", "Unpaid"]] } },
            { "status": { "#map": [["o1", "Paid"]] } }
        ]
    });
    let map = json!({ "sigs": { "Order": ["o1"], "Item": ["i1"] } });
    let log = itf_to_log(&m, &itf, Some(&map)).unwrap().log;
    assert_eq!(log["unobserved"], json!(["items", "refunded"]));
    let r = check_itf(&m, &spec, &itf, Some(&map));
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["tool"]["solver"], "batsat");
    assert!(r["result"]["partial"]["unknown"]["count"].as_u64().unwrap() >= 1);
    // missing = empty なら、空として評価器だけで調べる（items が空なので構造の違反: some Item）
    let mut map2 = map.clone();
    map2["missing"] = json!("empty");
    let log = itf_to_log(&m, &itf, Some(&map2)).unwrap().log;
    assert!(log.get("unobserved").is_none());
    let r = check_itf(&m, &spec, &itf, Some(&map2));
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "structure");
}

#[test]
fn unserializable_makes_state_unknown() {
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    let itf = json!({
        "vars": ["status", "refunded"],
        "states": [
            { "status": { "#map": [["o1", "Unpaid"]] }, "refunded": { "#map": [] } },
            { "status": { "#unserializable": "lost" }, "refunded": { "#map": [] } },
            { "status": { "#map": [["o1", "Shipped"]] }, "refunded": { "#map": [] } }
        ]
    });
    let map = json!({ "sigs": { "Order": ["o1"], "Item": ["i1"] } });
    let log = itf_to_log(&m, &itf, Some(&map)).unwrap().log;
    assert!(log["states"][1]["status"].is_null());
    let r = check_itf(&m, &spec, &itf, Some(&map));
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert!(r["result"]["partial"]["completion"].is_object());
}

#[test]
fn loop_is_noted_but_finite() {
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    let mut itf = quint_like_order();
    itf["loop"] = json!(1);
    let map = json!({ "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] } });
    let out = itf_to_log(&m, &itf, Some(&map)).unwrap();
    assert_eq!(out.warnings.len(), 1);
    assert_eq!(out.warnings[0].code, "E0726");
    let r = check_itf(&m, &spec, &itf, Some(&map));
    assert_eq!(r["status"], "conforms");
    let d = r["diagnostics"].as_array().unwrap();
    assert!(
        d.iter()
            .any(|x| x["code"] == "E0726" && x["severity"] == "warning"),
        "{d:?}"
    );
    // 最後の状態に戻る loop は、今の読み方（最後の状態が繰り返される）と同じなので警告しない
    itf["loop"] = bi(3);
    assert!(
        itf_to_log(&m, &itf, Some(&map))
            .unwrap()
            .warnings
            .is_empty()
    );
    itf["loop"] = json!(9);
    assert_eq!(err_codes(&m, &itf, Some(&map)), ["E0720"]);
}

#[test]
fn unknown_action_name_is_a_warning_and_renamable() {
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    let mut itf = quint_like_order();
    itf["states"][1]["mbt::actionTaken"] = json!("payAction");
    let map = json!({ "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] } });
    let out = itf_to_log(&m, &itf, Some(&map)).unwrap();
    assert_eq!(out.warnings[0].code, "E0726");
    assert!(out.log["actions"][0].is_null());
    let mut map2 = map.clone();
    map2["actions"] = json!({ "payAction": "pay" });
    let out = itf_to_log(&m, &itf, Some(&map2)).unwrap();
    assert!(out.warnings.is_empty());
    assert_eq!(out.log["actions"][0]["name"], "pay");
    assert_eq!(out.log["actions"][0]["args"]["o"], "o1");
    // 選択値の名前が違うとき
    itf["states"][1]["mbt::nondetPicks"] = json!({ "order": "o1" });
    let mut map3 = map2.clone();
    map3["args"] = json!({ "pay": { "o": "order" } });
    let out = itf_to_log(&m, &itf, Some(&map3)).unwrap();
    assert_eq!(out.log["actions"][0]["args"]["o"], "o1");
}

// ---- 3. 診断 ----

#[test]
fn diagnostics_for_unmappable_values_and_bad_maps() {
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    let map = json!({ "sigs": { "Order": ["o1"], "Item": ["i1"] } });
    let st = |status: Value| json!({ "vars": ["status"], "states": [{ "status": status }] });
    // 集合の集合
    let e = itf_to_log(
        &m,
        &st(json!({ "#map": [["o1", { "#set": [{ "#set": ["Paid"] }] }]] })),
        Some(&map),
    )
    .unwrap_err();
    assert_eq!(e[0].code, "E0722");
    assert!(e[0].path.starts_with("states[0].status"), "{}", e[0].path);
    assert!(e[0].ja.contains("集合"), "{}", e[0].ja);
    // payload のある和型
    let e = itf_to_log(
        &m,
        &st(json!({ "#map": [["o1", { "tag": "Paid", "value": bi(3) }]] })),
        Some(&map),
    )
    .unwrap_err();
    assert_eq!(e[0].code, "E0722");
    // enum の値でない文字列
    let e = itf_to_log(&m, &st(json!({ "#map": [["o1", "Refunded"]] })), Some(&map)).unwrap_err();
    assert_eq!(e[0].code, "E0724");
    assert!(
        e[0].en.contains("not a value of enum Status"),
        "{}",
        e[0].en
    );
    // 整数をフィールド（enum）に置く
    let e = itf_to_log(&m, &st(json!({ "#map": [["o1", bi(1)]] })), Some(&map)).unwrap_err();
    assert_eq!(e[0].code, "E0722");
    // 持ち主の atom が宣言されていない sig（Order は plain なので自動で宣言される: 通る）
    assert!(itf_to_log(&m, &st(json!({ "#map": [["zzz", "Paid"]] })), None).is_ok());
    // 値が 1 つの atom で持ち主が決まらない
    let e = itf_to_log(&m, &st(json!("Paid")), Some(&map)).unwrap_err();
    assert_eq!(e[0].code, "E0722");
    // ITF の形
    assert_eq!(err_codes(&m, &json!([]), None), ["E0720"]);
    assert_eq!(err_codes(&m, &json!({ "states": [] }), None), ["E0720"]);
    assert_eq!(
        err_codes(&m, &json!({ "vars": ["status"], "states": [{}] }), None),
        ["E0720"]
    );
    assert_eq!(
        err_codes(&m, &json!({ "vars": [], "states": [{}], "xx": 1 }), None),
        ["E0720"]
    );
    // 対応のない変数
    let itf = json!({ "vars": ["unknownVar"], "states": [{ "unknownVar": bi(1) }] });
    assert_eq!(err_codes(&m, &itf, None), ["E0721"]);
    // ignore・ignore_unmapped・vars: null で無視できる
    for map in [
        json!({ "ignore": ["unknownVar"] }),
        json!({ "ignore_unmapped": true }),
        json!({ "vars": { "unknownVar": null } }),
    ] {
        assert!(itf_to_log(&m, &itf, Some(&map)).is_ok(), "{map}");
    }
    // 写像の誤り
    for bad in [
        json!({ "vars": { "x": "nothing" } }),
        json!({ "typo": 1 }),
        json!({ "bits": 99 }),
        json!({ "sigs": { "Nope": ["a"] } }),
        json!([]),
    ] {
        let itf = json!({ "vars": ["x"], "states": [{ "x": bi(1) }] });
        assert_eq!(err_codes(&m, &itf, Some(&bad))[0], "E0721", "{bad}");
    }
}

#[test]
fn diagnostics_for_integers_and_static_fields() {
    let m = load("counter.uso", COUNTER);
    let itf = |n: Value| json!({ "vars": ["n"], "states": [{ "n": { "#map": [["c", n]] } }] });
    let map = json!({ "sigs": { "Counter": ["c"] } });
    // ビット幅（既定 4: -8..7）の外
    let e = itf_to_log(&m, &itf(bi(100)), Some(&map)).unwrap_err();
    assert_eq!(e[0].code, "E0723");
    assert!(e[0].ja.contains("`bits` を 8 以上"), "{}", e[0].ja);
    let mut map8 = map.clone();
    map8["bits"] = json!(8);
    assert!(itf_to_log(&m, &itf(bi(100)), Some(&map8)).is_ok());
    // 64 ビットを超える整数
    let e = itf_to_log(
        &m,
        &itf(bi(0)
            .as_object()
            .map(|_| json!({"#bigint": "123456789012345678901234567890"}))
            .unwrap()),
        Some(&map8),
    )
    .unwrap_err();
    assert_eq!(e[0].code, "E0723");
    // 文字列を整数の列に
    let e = itf_to_log(&m, &itf(json!("seven")), Some(&map)).unwrap_err();
    assert_eq!(e[0].code, "E0722");
    // 静的なフィールドが状態ごとに違う
    let spec = example_text("order.uso");
    let om = load("order.uso", &spec);
    let itf = json!({
        "vars": ["items"],
        "states": [
            { "items": { "#map": [["o1", { "#set": ["i1"] }]] } },
            { "items": { "#map": [["o1", { "#set": ["i2"] }]] } }
        ]
    });
    let e = itf_to_log(&om, &itf, Some(&json!({ "sigs": { "Order": ["o1"] } }))).unwrap_err();
    assert_eq!(e[0].code, "E0725");
    assert!(e[0].path.starts_with("states[1]"), "{}", e[0].path);
}

#[test]
fn invalid_itf_gives_invalid_log_result() {
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    let r = check_itf(
        &m,
        &spec,
        &json!({ "vars": ["nope"], "states": [{ "nope": 1 }] }),
        None,
    );
    assert_eq!(r["status"], "invalid_log", "{r:#}");
    assert_eq!(codes(&r), ["E0721"]);
    assert_eq!(r["diagnostics"][0]["span"]["file"], "trace.itf.json");
    // JSON として読めない
    let src = SourceInfo {
        file: "spec.uso",
        text: &spec,
    };
    let r = check_itf_text::<BatSatBackend>(
        &m,
        &src,
        &[],
        "t.itf.json",
        "{ not json",
        None,
        &Default::default(),
    );
    assert_eq!(
        serde_json::to_value(&r).unwrap()["diagnostics"][0]["code"],
        "E0701"
    );
    // 写像ファイルが JSON でない
    let r = check_itf_text::<BatSatBackend>(
        &m,
        &src,
        &[],
        "t.itf.json",
        "{\"vars\":[],\"states\":[{}]}",
        Some(("map.json", "{")),
        &Default::default(),
    );
    assert_eq!(
        serde_json::to_value(&r).unwrap()["diagnostics"][0]["code"],
        "E0721"
    );
}

#[test]
fn partial_itf_with_null_like_missing_matches_partial_log() {
    // 部分ログ（null・unobserved）を ITF にしても、`trace` の答えは同じ
    let spec = example_text("order.uso");
    let m = load("order.uso", &spec);
    let log: Value =
        serde_json::from_str(&example_text("conformance/order-partial-ok.json")).unwrap();
    let itf = log_to_itf(&m, &log).unwrap();
    assert!(
        !itf["vars"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "refunded")
    );
    let a = check(&m, &spec, &log);
    let b = check_itf(&m, &spec, &itf, None);
    assert_eq!(a["status"], "conforms");
    assert_eq!(b["status"], "conforms", "{b:#}");
    assert_eq!(
        a["result"]["partial"]["unknown"]["count"],
        b["result"]["partial"]["unknown"]["count"]
    );
}
