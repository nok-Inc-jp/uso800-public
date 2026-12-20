//! Round 17: 列（`seq`）と部分集合の sig（`sig B in A`）を、`trace`・`testgen`・部分ログで使う。
//!
//! - 列のフィールド: ログのタプルは（持ち主, 添字, 要素）。短い形 `[持ち主, [要素, …]]` も書ける
//! - 列の引数（`action load[q, s: seq Item]`）: ログの `args` は要素の並び
//! - 部分集合の sig: 親の和に入らない原子、部分集合の外の引数は、構造・引数の違反として見つかる
//! - 正しいログは通る、間違えたログは見つかる、部分ログ（`null`・`unobserved`）で列・部分集合のフィールドが埋まる
//! - `testgen` の往復: accept は `trace` で `conforms`、reject（step）を再生すると `diverges`

use serde_json::{Value, json};
use uso800_core::conformance::check_log;
use uso800_core::model::Model;
use uso800_core::result::SourceInfo;
use uso800_core::run::testgen::{GenOptions, generate_json, replay_reject_step};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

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

fn queue() -> Model {
    load("queue.uso", QUEUE)
}

fn docs() -> Model {
    load("docs.uso", DOCS)
}

fn codes(r: &Value) -> Vec<String> {
    r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect()
}

/// 部分ログで埋めた結果: `conforms`・SAT で埋めた・補ったログ全体が評価器だけで `conforms`。
fn assert_completes(m: &Model, spec: &str, r: &Value) -> Value {
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["tool"]["solver"], "batsat", "{r:#}");
    let full = r["result"]["partial"]["completion"]["log"].clone();
    assert!(full.is_object(), "{r:#}");
    let again = check(m, spec, &full);
    assert_eq!(again["status"], "conforms", "{again:#}\n{full:#}");
    assert_eq!(again["tool"]["solver"], "none");
    full
}

// ---- 1. 列のフィールド ----

fn queue_log() -> Value {
    json!({
        "sigs": { "Queue": ["q"], "Item": ["a", "b"] },
        "states": [
            { "items": [] },
            { "items": [["q", 0, "a"]] },
            { "items": [["q", 0, "a"], ["q", 1, "b"]] },
            { "items": [["q", 0, "b"]] }
        ],
        "actions": [
            { "name": "push", "args": { "q": "q", "e": "a" } },
            { "name": "push", "args": { "e": "b" } },
            { "name": "pop" }
        ]
    })
}

#[test]
fn seq_field_log_conforms_and_the_short_form_is_the_same() {
    let m = queue();
    let r = check(&m, QUEUE, &queue_log());
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["tool"]["solver"], "none");
    assert_eq!(r["result"]["checked"]["transitions"], 3);
    // 短い形 [持ち主, [要素, ...]]
    let short = json!({
        "sigs": { "Queue": ["q"], "Item": ["a", "b"] },
        "states": [
            { "items": [] },
            { "items": [["q", ["a"]]] },
            { "items": [["q", ["a", "b"]]] },
            { "items": [["q", ["b"]]] }
        ],
        "actions": queue_log()["actions"].clone()
    });
    let r2 = check(&m, QUEUE, &short);
    assert_eq!(r2["status"], "conforms", "{r2:#}");
    // 空の列は、行がないのと同じ
    let mut empty = short.clone();
    empty["states"][0] = json!({ "items": [["q", []]] });
    assert_eq!(check(&m, QUEUE, &empty)["status"], "conforms");
}

#[test]
fn seq_field_log_with_a_gap_is_found() {
    let m = queue();
    let mut log = queue_log();
    // 添字 0 がないまま 1 だけがある（列ではない）
    log["states"][1] = json!({ "items": [["q", 1, "a"]] });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    // 状態 1 の構造（seq の制約）で見つかる
    assert!(
        r["result"]["divergence"]["state"] == 1
            || r["result"]["divergence"]["transition"]["from"] == 0,
        "{r:#}"
    );
}

#[test]
fn seq_field_log_with_two_elements_at_one_index_is_found() {
    let m = queue();
    let mut log = queue_log();
    log["states"][1] = json!({ "items": [["q", 0, "a"], ["q", 0, "b"]] });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
}

#[test]
fn seq_field_log_with_a_wrong_transition_is_found() {
    let m = queue();
    let mut log = queue_log();
    // push a のはずが、b が入っている
    log["states"][1] = json!({ "items": [["q", 0, "b"]] });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "transition", "{r:#}");
    assert_eq!(r["result"]["divergence"]["transition"]["from"], 0);
    // pop の結果が違う（先頭を落とさず、末尾を落とした）
    let mut log = queue_log();
    log["states"][3] = json!({ "items": [["q", 0, "a"]] });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["transition"]["from"], 2);
}

#[test]
fn seq_field_log_breaking_an_invariant_is_found() {
    let m = queue();
    let mut log = queue_log();
    // 長さ 3（invariant は 2 まで）
    log["states"][3] = json!({ "items": [["q", ["a", "b", "a"]]] });
    log["actions"][2] = json!({ "name": "push", "args": { "e": "a" } });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    // 添字が整数の範囲外
    let mut log = queue_log();
    log["states"][1] = json!({ "items": [["q", 99, "a"]] });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "invalid_log", "{r:#}");
    assert!(codes(&r).contains(&"E0704".to_string()), "{r:#}");
    // 元の atom が宣言されていない
    let mut log = queue_log();
    log["states"][1] = json!({ "items": [["q", ["zzz"]]] });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "invalid_log", "{r:#}");
    assert!(codes(&r).contains(&"E0703".to_string()), "{r:#}");
}

// ---- 2. 列の引数 ----

fn load_log(args: Value, after: Value) -> Value {
    json!({
        "sigs": { "Queue": ["q"], "Item": ["a", "b"] },
        "states": [ { "items": [] }, { "items": after } ],
        "actions": [ { "name": "load", "args": args } ]
    })
}

#[test]
fn seq_argument_is_read_as_a_list_of_elements() {
    let m = queue();
    let ok = load_log(
        json!({ "q": "q", "s": ["b", "a"] }),
        json!([["q", 0, "b"], ["q", 1, "a"]]),
    );
    let r = check(&m, QUEUE, &ok);
    assert_eq!(r["status"], "conforms", "{r:#}");
    // 引数の順序が状態と食い違う
    let bad = load_log(
        json!({ "q": "q", "s": ["a", "b"] }),
        json!([["q", 0, "b"], ["q", 1, "a"]]),
    );
    let r = check(&m, QUEUE, &bad);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "transition");
    // 空の列
    let empty = load_log(json!({ "s": [] }), json!([]));
    assert_eq!(check(&m, QUEUE, &empty)["status"], "conforms");
    // ガード（#s <= 2）に反する長さ 3 の列の引数は拒まれる
    let long = load_log(
        json!({ "q": "q", "s": ["a", "b", "a"] }),
        json!([["q", 0, "a"], ["q", 1, "b"], ["q", 2, "a"]]),
    );
    let r = check(&m, QUEUE, &long);
    assert_eq!(r["status"], "diverges", "{r:#}");
    // 引数に知らない atom
    let unk = load_log(json!({ "s": ["zzz"] }), json!([]));
    let r = check(&m, QUEUE, &unk);
    assert_eq!(r["status"], "invalid_log", "{r:#}");
    assert!(codes(&r).contains(&"E0703".to_string()), "{r:#}");
    // 引数を書かなければ、範囲の全部の列から探す（push で作れる列も load で作れる）
    let free = load_log(json!({}), json!([["q", 0, "a"], ["q", 1, "b"]]));
    assert_eq!(check(&m, QUEUE, &free)["status"], "conforms");
}

// ---- 3. 部分ログ（列） ----

#[test]
fn partial_log_fills_a_seq_field() {
    let m = queue();
    let mut log = queue_log();
    log["states"][1] = json!({ "items": null });
    log["states"][2] = json!({ "items": null });
    let r = check(&m, QUEUE, &log);
    let full = assert_completes(&m, QUEUE, &r);
    // 補った値は、仕様で決まる 1 通り
    let rows = |t: usize| {
        let mut v = full["states"][t]["items"].as_array().unwrap().clone();
        v.sort_by_key(|x| x.to_string());
        Value::Array(v)
    };
    assert_eq!(rows(1), json!([["q", 0, "a"]]));
    assert_eq!(rows(2), json!([["q", 0, "a"], ["q", 1, "b"]]));
    // unobserved（全状態で記録しない）でも、actions があれば 1 通りに決まる
    let mut log = queue_log();
    for t in 0..4 {
        log["states"][t] = json!({});
    }
    log["unobserved"] = json!(["items"]);
    let r = check(&m, QUEUE, &log);
    let full = assert_completes(&m, QUEUE, &r);
    assert_eq!(
        full["states"][3]["items"],
        json!([["q", 0, "b"]]),
        "{full:#}"
    );
    // 列の引数をログに書いた部分ログ: 未知の状態は、引数で 1 通りに決まる
    let load = load_log(json!({ "q": "q", "s": ["b", "a"] }), json!(null));
    let r = check(&m, QUEUE, &load);
    let full = assert_completes(&m, QUEUE, &r);
    let mut rows = full["states"][1]["items"].as_array().unwrap().clone();
    rows.sort_by_key(|x| x.to_string());
    assert_eq!(
        rows,
        vec![json!(["q", 0, "b"]), json!(["q", 1, "a"])],
        "{full:#}"
    );
    // 引数を書いて、状態が食い違う: 残した行が引数と合わない（総当たりでも埋められない）
    let mut bad = load_log(json!({ "q": "q", "s": ["b"] }), json!(null));
    bad["states"][1] = json!({ "items": [["q", 0, "a"]] });
    assert_eq!(check(&m, QUEUE, &bad)["status"], "diverges");
    // ガード（#s <= 2）に反する引数は、未知の状態があっても見つかる
    let long = load_log(json!({ "q": "q", "s": ["a", "b", "a"] }), json!(null));
    assert_eq!(check(&m, QUEUE, &long)["status"], "diverges");
    // 空の列の引数
    let empty = load_log(json!({ "q": "q", "s": [] }), json!(null));
    let r = check(&m, QUEUE, &empty);
    let full = assert_completes(&m, QUEUE, &r);
    assert_eq!(full["states"][1]["items"], json!([]), "{full:#}");
    // unobserved（全状態で記録しない）でも同じ
    let mut unobs = load_log(json!({ "q": "q", "s": ["a"] }), json!(null));
    unobs["states"] = json!([{}, {}]);
    unobs["unobserved"] = json!(["items"]);
    let r = check(&m, QUEUE, &unobs);
    assert_eq!(r["status"], "conforms", "{r:#}");
    // 引数を書かなければ、列の引数は SAT が決める
    let load = load_log(json!({ "q": "q" }), json!(null));
    let r = check(&m, QUEUE, &load);
    let full = assert_completes(&m, QUEUE, &r);
    assert!(full["states"][1]["items"].is_array(), "{full:#}");
}

#[test]
fn partial_log_contradicting_a_seq_state_diverges() {
    let m = queue();
    let mut log = queue_log();
    // 状態 1 を未知にしても、状態 2 の [a, b] は push b の結果なので、状態 1 は [a] で、push a の結果と合う。
    // 状態 3 を [a] に変える（pop の結果は [b]）と、どう埋めても合わない
    log["states"][1] = json!({ "items": null });
    log["states"][3] = json!({ "items": [["q", 0, "a"]] });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
}

#[test]
fn partial_log_without_actions_fills_a_seq_field_from_neighbours() {
    // actions を書かない部分ログ: 状態 1 の列は、前後の状態から（どの action でも）決まる範囲で埋まる
    let m = queue();
    let log = json!({
        "sigs": { "Queue": ["q"], "Item": ["a", "b"] },
        "states": [
            { "items": [] },
            { "items": null },
            { "items": [["q", ["a", "b"]]] }
        ]
    });
    let r = check(&m, QUEUE, &log);
    let full = assert_completes(&m, QUEUE, &r);
    let n = full["states"][1]["items"].as_array().unwrap().len();
    // [] → x → [a, b] を 1 歩ずつで結ぶ x は、[]（stutter のあと load）・[a]（push 2 回）・[a, b]（load のあと stutter）のどれか
    assert!(n <= 2, "{full:#}");
}

// ---- 4. testgen の往復（列） ----

/// testgen の出力を JSON の文字列にして読み戻し、すべてのケースを `trace` に通す。返すのは（accept の数, reject の数）。
fn roundtrip(name: &str, spec: &str, opts: &GenOptions) -> (usize, usize, Value) {
    let m = load(name, spec);
    let src = SourceInfo {
        file: name,
        text: spec,
    };
    let g = generate_json::<BatSatBackend>(&m, &src, &[], opts);
    let v: Value = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert!(
        v["status"] == "ok" || v["status"] == "unsat",
        "{name}: {}",
        v["diagnostics"]
    );
    let (mut accept, mut reject) = (0, 0);
    for c in v["cases"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        match (c["expect"].as_str().unwrap(), c["kind"].as_str().unwrap()) {
            ("accept", _) => {
                accept += 1;
                let r = check(&m, spec, c);
                assert_eq!(r["status"], "conforms", "{name} {id}: {r:#}");
            }
            ("reject", "step") => {
                reject += 1;
                let prefix = check(&m, spec, c);
                assert_eq!(prefix["status"], "conforms", "{name} {id}: {prefix:#}");
                let replay = replay_reject_step(c).unwrap();
                let r = check(&m, spec, &replay);
                assert_eq!(r["status"], "diverges", "{name} {id}: {r:#}");
                assert_eq!(
                    r["result"]["divergence"]["candidates"][0]["verdict"], "guard_failed",
                    "{name} {id}"
                );
            }
            ("reject", "instance") => {
                reject += 1;
                let r = check(&m, spec, c);
                assert_eq!(r["status"], "diverges", "{name} {id}: {r:#}");
                assert_eq!(
                    r["result"]["divergence"]["name"], c["violates"],
                    "{name} {id}"
                );
            }
            other => panic!("{name} {id}: {other:?}"),
        }
    }
    (accept, reject, v)
}

#[test]
fn testgen_seq_roundtrip() {
    let opts = GenOptions {
        count: 6,
        steps: 3,
        scope: 2,
        ..GenOptions::default()
    };
    let (a, r, v) = roundtrip("queue.uso", QUEUE, &opts);
    assert!(a >= 3, "accept が少なすぎます: {a}");
    assert!(r >= 1, "reject が少なすぎます: {r}");
    // 列のフィールドは（持ち主, 添字, 要素）の行で、添字は JSON の整数
    let mut saw_row = false;
    for c in v["cases"].as_array().unwrap() {
        for st in c["states"].as_array().unwrap() {
            for row in st["items"].as_array().unwrap() {
                let row = row.as_array().unwrap();
                assert_eq!(row.len(), 3);
                assert!(row[1].is_i64(), "{row:?}");
                saw_row = true;
            }
        }
        // 列の引数は要素の配列
        for act in c["actions"].as_array().into_iter().flatten() {
            if act["name"] == "load" {
                assert!(act["args"]["s"].is_array(), "{act}");
            }
        }
    }
    assert!(saw_row);
}

#[test]
fn testgen_rejects_a_seq_argument_that_is_too_long() {
    // load[s] のガード `#s <= 2` に反する長さ 3 の列を、reject として出せる（scope 3・3 seq）
    let m = queue();
    let src = SourceInfo {
        file: "queue.uso",
        text: QUEUE,
    };
    let opts = GenOptions {
        count: 2,
        steps: 2,
        scope: 3,
        rejects_per_action: 6,
        ..GenOptions::default()
    };
    let g = generate_json::<BatSatBackend>(&m, &src, &[], &opts);
    let v = serde_json::to_value(&g).unwrap();
    assert_eq!(v["status"], "ok", "{}", v["diagnostics"]);
    for c in v["cases"].as_array().unwrap() {
        if c["expect"] == "reject" && c["kind"] == "step" {
            let replay = replay_reject_step(c).unwrap();
            let r = check(&m, QUEUE, &replay);
            assert_eq!(r["status"], "diverges", "{r:#}");
        }
    }
}

// ---- 5. 部分集合の sig ----

fn docs_log() -> Value {
    json!({
        "sigs": { "User": ["u1", "u2"], "Admin": ["u2"], "Doc": ["d"] },
        "states": [
            {},
            { "owner": [["d", "u1"]] },
            { "owner": [["d", "u1"]], "editors": [["d", "u2"]] }
        ],
        "actions": [
            { "name": "assign", "args": { "d": "d", "u": "u1" } },
            { "name": "promote", "args": { "d": "d", "a": "u2" } }
        ]
    })
}

#[test]
fn subset_sig_log_conforms() {
    let m = docs();
    let r = check(&m, DOCS, &docs_log());
    assert_eq!(r["status"], "conforms", "{r:#}");
    assert_eq!(r["tool"]["solver"], "none");
    // 部分集合に何も入らなくてもよい（空）
    let mut log = docs_log();
    log["sigs"]["Admin"] = json!([]);
    log["states"][2] = json!({ "owner": [["d", "u1"]] });
    log["actions"][1] = json!({ "name": "stutter" });
    assert_eq!(check(&m, DOCS, &log)["status"], "conforms");
    // Admin を省けば空の部分集合
    let log = json!({ "sigs": { "User": ["u1"], "Doc": ["d"] } });
    assert_eq!(check(&m, DOCS, &log)["status"], "conforms");
}

#[test]
fn subset_sig_member_outside_the_parent_is_found() {
    let m = docs();
    // Admin の u2 が User に入っていない
    let log = json!({ "sigs": { "User": ["u1"], "Admin": ["u2"], "Doc": ["d"] } });
    let r = check(&m, DOCS, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "structure", "{r:#}");
    assert!(
        r["result"]["divergence"]["message"]
            .as_str()
            .unwrap()
            .contains("Admin"),
        "{r:#}"
    );
}

#[test]
fn subset_sig_argument_outside_the_subset_is_found() {
    let m = docs();
    // promote の a は Admin（u2）でなければならないのに u1 を渡した
    let mut log = docs_log();
    log["actions"][1] = json!({ "name": "promote", "args": { "d": "d", "a": "u1" } });
    let r = check(&m, DOCS, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "transition");
    // フィールドの値が部分集合の外（editors に u1）
    let mut log = docs_log();
    log["states"][2] = json!({ "owner": [["d", "u1"]], "editors": [["d", "u1"]] });
    log["actions"].as_array_mut().unwrap().truncate(1);
    log["states"].as_array_mut().unwrap().truncate(2);
    log["states"][1] = json!({ "owner": [["d", "u1"]], "editors": [["d", "u1"]] });
    let r = check(&m, DOCS, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
}

#[test]
fn partial_log_fills_a_field_over_a_subset_sig() {
    let m = docs();
    let mut log = docs_log();
    log["states"][2] = json!({ "owner": [["d", "u1"]], "editors": null });
    let r = check(&m, DOCS, &log);
    let full = assert_completes(&m, DOCS, &r);
    assert_eq!(
        full["states"][2]["editors"],
        json!([["d", "u2"]]),
        "{full:#}"
    );
    // 埋めた値が部分集合の外にならない: 引数を書かなくても editors は Admin の中に収まる
    let mut log = docs_log();
    log["actions"][1] = json!({ "name": "promote", "args": { "d": "d" } });
    log["states"][2] = json!({ "owner": [["d", "u1"]], "editors": null });
    let r = check(&m, DOCS, &log);
    let full = assert_completes(&m, DOCS, &r);
    assert_eq!(
        full["states"][2]["editors"],
        json!([["d", "u2"]]),
        "{full:#}"
    );
    // 状態の値と食い違う部分ログ
    let mut log = docs_log();
    log["states"][1] = json!({ "owner": null });
    log["states"][2] = json!({ "owner": [["d", "u2"]], "editors": [["d", "u2"]] });
    let r = check(&m, DOCS, &log);
    assert_eq!(r["status"], "diverges", "{r:#}");
}

#[test]
fn testgen_subset_sig_roundtrip() {
    let opts = GenOptions {
        count: 4,
        steps: 3,
        scope: 2,
        ..GenOptions::default()
    };
    let (a, r, v) = roundtrip("docs.uso", DOCS, &opts);
    assert!(a >= 3 && r >= 1, "{a} {r}");
    // 部分集合の原子は、親の sig にも書かれる
    for c in v["cases"].as_array().unwrap() {
        let admin = c["sigs"]["Admin"].as_array().cloned().unwrap_or_default();
        let user = c["sigs"]["User"].as_array().cloned().unwrap_or_default();
        for x in &admin {
            assert!(user.contains(x), "{c}");
        }
    }
}

// ---- 6. 列の引数: 回路と評価器が、自由な入力のすべての割り当てで一致する ----

#[test]
fn seq_parameters_circuit_matches_evaluator() {
    use uso800_core::run::{OutcomeKind, prepare_command};
    let src = "sig Item {}
pred p[s: seq Item] { some s and #s <= 2 and first[s] = last[s] }
pred q[s: seq Item, t: seq Item] { s != t and #s = #t and some s }
run p for 2 Item, 2 seq
run q for 2 Item, 2 seq
check { all i: Item | i in Item } for 2 Item";
    let mut model = load("seqparams.uso", src);
    model.options.symmetry = false;
    for i in 0..model.commands.len() {
        let p = prepare_command(&model, i).unwrap();
        assert!(p.unsupported().is_none(), "#{i}: 未対応");
        let n = p.num_inputs();
        assert!(n <= 18, "#{i}: 入力が {n} 個");
        let mut any = false;
        let mut assign = vec![false; n];
        for mask in 0u64..(1u64 << n) {
            for (b, a) in assign.iter_mut().enumerate() {
                *a = (mask >> b) & 1 == 1;
            }
            let (root, inst, sk) = p.eval_under(&assign).unwrap();
            let verdict = p.verify(&inst, &sk).unwrap();
            assert_eq!(
                root, verdict.ok,
                "#{i} 割り当て {mask:#b}: {}",
                verdict.reason
            );
            any |= root;
        }
        let mut b = BatSatBackend::new();
        match p.solve(&mut b).kind {
            OutcomeKind::Sat(_) => assert!(any, "#{i}: SAT なのに全探索は UNSAT"),
            OutcomeKind::Unsat => assert!(!any, "#{i}: UNSAT なのに全探索は SAT"),
            other => panic!("#{i}: {other:?}"),
        }
    }
}

// ---- 7. 並行のログ（列・部分集合の sig） ----

#[test]
fn concurrent_log_with_seq_and_subset_sig() {
    // 列: 2 つのノードの push の並び方（push a、push b の順でだけ [a, b] になる）
    let m = queue();
    let log = json!({
        "sigs": { "Queue": ["q"], "Item": ["a", "b"] },
        "init": { "items": [] },
        "nodes": {
            "n1": [ { "name": "push", "args": { "e": "a" } } ],
            "n2": [ { "name": "push", "args": { "e": "b" }, "state": { "items": [["q", ["a", "b"]]] } } ]
        }
    });
    let r = check(&m, QUEUE, &log);
    assert_eq!(r["status"], "conforms", "{r:#}");
    // b を先に置くしかない前後関係（n1 の push a は n2 の push b より後）で、最後の列が [a, b] なのは合わない
    let log = json!({
        "sigs": { "Queue": ["q"], "Item": ["a", "b"] },
        "init": { "items": [] },
        "nodes": {
            "n1": [ { "name": "push", "args": { "e": "a" }, "after": ["n2#1"] } ],
            "n2": [ { "name": "push", "args": { "e": "b" } } ]
        }
    });
    let mut bad = log.clone();
    bad["nodes"]["n1"][0]["state"] = json!({ "items": [["q", ["a", "b"]]] });
    let r = check(&m, QUEUE, &bad);
    assert_eq!(r["status"], "diverges", "{r:#}");
    let mut good = log;
    good["nodes"]["n1"][0]["state"] = json!({ "items": [["q", ["b", "a"]]] });
    let r = check(&m, QUEUE, &good);
    assert_eq!(r["status"], "conforms", "{r:#}");
    // 部分集合の sig
    let m = docs();
    let log = json!({
        "sigs": { "User": ["u1", "u2"], "Admin": ["u2"], "Doc": ["d"] },
        "init": {},
        "nodes": {
            "n1": [ { "name": "assign", "args": { "d": "d", "u": "u1" } } ],
            "n2": [ { "name": "promote", "args": { "d": "d", "a": "u2" }, "state": { "owner": [["d", "u1"]], "editors": [["d", "u2"]] } } ]
        }
    });
    let r = check(&m, DOCS, &log);
    assert_eq!(r["status"], "conforms", "{r:#}");
}

#[test]
fn partial_log_with_a_seq_argument_matches_brute_force() {
    // 未知の状態 1 を、考えられるすべての列で埋めて 1 つずつ検査する。
    // 通るのは引数どおりの列だけで、部分ログの判定（conforms）と一致する
    let m = queue();
    let items = ["a", "b"];
    let mut seqs: Vec<Vec<&str>> = vec![vec![]];
    for l in 1..=2 {
        for k in 0..items.len().pow(l as u32) {
            let mut s = Vec::new();
            let mut x = k;
            for _ in 0..l {
                s.push(items[x % items.len()]);
                x /= items.len();
            }
            seqs.push(s);
        }
    }
    for arg in &seqs {
        let partial = load_log(json!({ "q": "q", "s": arg }), json!(null));
        let pr = check(&m, QUEUE, &partial);
        assert_eq!(pr["status"], "conforms", "{arg:?}: {pr:#}");
        let ok: Vec<&Vec<&str>> = seqs
            .iter()
            .filter(|fill| {
                let rows: Vec<Value> = fill
                    .iter()
                    .enumerate()
                    .map(|(i, e)| json!(["q", i, e]))
                    .collect();
                let full = load_log(json!({ "q": "q", "s": arg }), Value::Array(rows));
                check(&m, QUEUE, &full)["status"] == "conforms"
            })
            .collect();
        assert_eq!(ok, vec![arg], "{arg:?}");
    }
}

/// ファジングで見つけたバグ: 列の引数を持つ操作で scope が大きいと、評価器が検算できず（範囲が大きい `seq` の引数）、
/// `testgen` が `internal_error`（E0900。CLI の終了コード 70）を返した。内部エラーではなく `unsupported` にする。
#[test]
fn testgen_big_seq_scope_is_unsupported_not_internal() {
    let spec = "sig Item {}\nsig Buf { var data: seq Item }\ninit { all b: Buf | isEmpty[b.data] }\naction put[b: Buf, s: seq Item] { some s and #s <= 2 and b.data' = s }\n";
    let m = load("big.uso", spec);
    let src = SourceInfo {
        file: "big.uso",
        text: spec,
    };
    let opts = GenOptions {
        count: 3,
        steps: 4,
        scope: 6,
        ..GenOptions::default()
    };
    let g = generate_json::<BatSatBackend>(&m, &src, &[], &opts);
    let v: Value = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!(v["status"], "unsupported", "{v:#}");
}
