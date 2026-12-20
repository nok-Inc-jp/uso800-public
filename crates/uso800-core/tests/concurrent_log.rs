//! 並行・分散の実装のログ（`nodes`。Round 14、docs/spec/conformance.md 9 章）のテスト。
//!
//! 1. 往復: testgen の accept のトレースを、action の引数（どの注文か）でノードに分け、ノードをまたぐ順序を捨てる → `conforms`。
//!    見つけた並べ方がノードの順序と前後関係を守る
//! 2. ずれ: どう並べても合わない、前後関係を足すと合わなくなる（外すと合う）
//! 3. 総当たりとの突き合わせ: 小さいログ（出来事が数個）で、すべての並べ方を総当たりで作って今の `trace`（`check_log`）にかけた結果と、
//!    新しい探索の答えが一致する（種を固定した乱数で多数。観測がすべて揃うもの・一部が未知のもの・時相の invariant の仕様）
//! 4. 1 ノードだけのログは、ふつうの `trace` と同じ答え
//! 5. 上限・ログの誤り

use std::collections::BTreeMap;

use serde_json::{Value, json};
use uso800_core::concurrent::{MergeOptions, is_concurrent};
use uso800_core::conformance::{check_log, check_log_opts};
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

struct Spec {
    model: Model,
    text: String,
}

impl Spec {
    fn new(name: &str, text: String) -> Spec {
        Spec {
            model: load(name, &text),
            text,
        }
    }
    fn order() -> Spec {
        Spec::new("order.uso", example_text("order.uso"))
    }
    /// 時相の invariant（`eventually`）を持つ仕様。前半の判定が単調でないので、枝刈りをしない。
    fn lamp() -> Spec {
        Spec::new(
            "lamp.uso",
            "enum Mode { Off, On }\n\
             sig Lamp { var mode: one Mode }\n\
             init { all l: Lamp | l.mode = Off }\n\
             action on[l: Lamp] { l.mode = Off\n l.mode' = On }\n\
             action off[l: Lamp] { l.mode = On\n l.mode' = Off }\n\
             invariant EveryOnEndsOff { all l: Lamp | l.mode = On implies eventually l.mode = Off }\n"
                .to_string(),
        )
    }
    fn src(&self) -> SourceInfo<'_> {
        SourceInfo {
            file: "spec.uso",
            text: &self.text,
        }
    }
    /// ふつうのログ（`states`）の検査。
    fn trace(&self, log: &Value) -> Value {
        serde_json::to_value(check_log(&self.model, &self.src(), &[], "log.json", log)).unwrap()
    }
    fn merge(&self, log: &Value) -> Value {
        self.merge_with(log, &MergeOptions::default())
    }
    fn merge_with(&self, log: &Value, opts: &MergeOptions) -> Value {
        serde_json::to_value(check_log_opts::<BatSatBackend>(
            &self.model,
            &self.src(),
            &[],
            "log.json",
            log,
            opts,
        ))
        .unwrap()
    }
}

fn status(r: &Value) -> &str {
    r["status"].as_str().unwrap()
}

fn merge_of(r: &Value) -> &Value {
    &r["result"]["merge"]
}

fn order_ids(r: &Value) -> Vec<String> {
    merge_of(r)["order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

// ---- ふつうのログ → ノードごとのログ ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Observe {
    /// 状態を全部書く。
    Full,
    /// `refunded` を記録しない（`unobserved`）。
    HideRefunded,
    /// 出来事ごとに、`status` を書くか null（未知）にするかを乱数で決める。
    Sparse(u64),
}

/// 小さい乱数（xorshift。種を固定する）。
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// ふつうのログ（`states`・`actions`）を、ノードごとのログにする。`node_of` は action（`{name, args}`）からノード名を決める。
/// ノードをまたぐ順序は捨てる。
fn split_log(seq: &Value, node_of: &dyn Fn(usize, &Value) -> String, obs: Observe) -> Value {
    let mut top = serde_json::Map::new();
    for k in ["sigs", "static", "bits"] {
        if let Some(v) = seq.get(k) {
            top.insert(k.to_string(), v.clone());
        }
    }
    let states = seq["states"].as_array().unwrap();
    let actions = seq["actions"].as_array().unwrap();
    let mut rng = match obs {
        Observe::Sparse(s) => Rng::new(s),
        _ => Rng::new(1),
    };
    let restrict = |st: &Value, rng: &mut Rng| -> Value {
        let mut m = st.as_object().unwrap().clone();
        match obs {
            Observe::Full => {}
            Observe::HideRefunded => {
                m.remove("refunded");
            }
            Observe::Sparse(_) => {
                if rng.below(2) == 0 {
                    m.insert("status".into(), Value::Null);
                }
                if rng.below(2) == 0 {
                    m.insert("refunded".into(), Value::Null);
                }
            }
        }
        Value::Object(m)
    };
    if obs == Observe::HideRefunded {
        top.insert("unobserved".into(), json!(["refunded"]));
    }
    let mut init = restrict(&states[0], &mut rng);
    if matches!(obs, Observe::Sparse(_)) {
        // 最初の状態は全部書く（init の値は分かっているものとする）
        init = states[0].clone();
    }
    top.insert("init".into(), init);
    let mut nodes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (i, a) in actions.iter().enumerate() {
        let n = node_of(i, a);
        let mut ev = a.as_object().unwrap().clone();
        ev.insert("state".into(), restrict(&states[i + 1], &mut rng));
        nodes.entry(n).or_default().push(Value::Object(ev));
    }
    top.insert(
        "nodes".into(),
        Value::Object(nodes.into_iter().map(|(k, v)| (k, json!(v))).collect()),
    );
    Value::Object(top)
}

/// 注文（`o` の引数）ごとのノード。
fn by_order(_: usize, a: &Value) -> String {
    format!("node-{}", a["args"]["o"].as_str().unwrap())
}

// ---- 並べ方の総当たり ----

/// ノードごとのログの出来事（`ノード#番号`）の一覧。
fn event_ids(log: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for (n, evs) in log["nodes"].as_object().unwrap() {
        for k in 0..evs.as_array().unwrap().len() {
            out.push(format!("{n}#{}", k + 1));
        }
    }
    out
}

fn event_of<'a>(log: &'a Value, id: &str) -> &'a Value {
    let (n, k) = id.rsplit_once('#').unwrap();
    &log["nodes"][n][k.parse::<usize>().unwrap() - 1]
}

/// 並べ方（出来事の id の列）がノードの順序と前後関係を守るか。
fn respects(log: &Value, order: &[String]) -> bool {
    let pos: BTreeMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(i, s)| (s.as_str(), i))
        .collect();
    for (n, evs) in log["nodes"].as_object().unwrap() {
        for k in 0..evs.as_array().unwrap().len() {
            let id = format!("{n}#{}", k + 1);
            let Some(&p) = pos.get(id.as_str()) else {
                return false;
            };
            if k > 0 && pos[format!("{n}#{k}").as_str()] >= p {
                return false;
            }
            for a in evs[k]["after"].as_array().into_iter().flatten() {
                if pos[a.as_str().unwrap()] >= p {
                    return false;
                }
            }
        }
    }
    order.len() == pos.len()
}

/// 並べ方から、ふつうのログを作る（総当たり用。探索の実装とは別に、ここで書く）。
fn sequential(log: &Value, order: &[String]) -> Value {
    let mut m = serde_json::Map::new();
    for k in ["sigs", "static", "bits", "unobserved"] {
        if let Some(v) = log.get(k) {
            m.insert(k.to_string(), v.clone());
        }
    }
    // 観測なしの状態は、`unobserved` 以外の var を全部 null にする必要があるが、このテストの出来事は必ず state を持つ
    let mut states = vec![log["init"].clone()];
    let mut actions = Vec::new();
    for id in order {
        let ev = event_of(log, id);
        states.push(ev["state"].clone());
        let mut a = serde_json::Map::new();
        if let Some(n) = ev.get("name") {
            a.insert("name".into(), n.clone());
            if let Some(args) = ev.get("args") {
                a.insert("args".into(), args.clone());
            }
            actions.push(Value::Object(a));
        } else {
            actions.push(Value::Null);
        }
    }
    m.insert("states".into(), Value::Array(states));
    m.insert("actions".into(), Value::Array(actions));
    Value::Object(m)
}

/// すべての並べ方（線形化）を作る。
fn all_orders(log: &Value) -> Vec<Vec<String>> {
    let ids = event_ids(log);
    let mut out = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut used = vec![false; ids.len()];
    fn rec(
        log: &Value,
        ids: &[String],
        used: &mut Vec<bool>,
        cur: &mut Vec<String>,
        out: &mut Vec<Vec<String>>,
    ) {
        if cur.len() == ids.len() {
            if respects(log, cur) {
                out.push(cur.clone());
            }
            return;
        }
        for i in 0..ids.len() {
            if !used[i] {
                used[i] = true;
                cur.push(ids[i].clone());
                rec(log, ids, used, cur, out);
                cur.pop();
                used[i] = false;
            }
        }
    }
    rec(log, &ids, &mut used, &mut cur, &mut out);
    out
}

/// 総当たり: 合う並べ方が 1 つでもあるか（今の `trace` の意味で）。
fn brute_force(spec: &Spec, log: &Value) -> bool {
    all_orders(log)
        .iter()
        .any(|o| status(&spec.trace(&sequential(log, o))) == "conforms")
}

// ---- 1. 往復 ----

fn accept_traces(spec: &Spec, count: usize, steps: usize, scope: usize) -> Vec<Value> {
    let opts = GenOptions {
        count,
        steps,
        scope,
        ..GenOptions::default()
    };
    let g = generate_json::<BatSatBackend>(&spec.model, &spec.src(), &[], &opts);
    let v = serde_json::to_value(&g).unwrap();
    v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["expect"] == "accept")
        .cloned()
        .collect()
}

#[test]
fn testgen_accept_traces_split_by_order_conform() {
    let spec = Spec::order();
    let mut n = 0;
    for (count, steps, scope) in [(10, 5, 2), (6, 6, 3), (4, 4, 4)] {
        for case in accept_traces(&spec, count, steps, scope) {
            for obs in [Observe::Full, Observe::HideRefunded] {
                let log = split_log(&case, &by_order, obs);
                assert!(is_concurrent(&log));
                let r = spec.merge(&log);
                assert_eq!(status(&r), "conforms", "{obs:?} {case}\n{r:#}");
                let order = order_ids(&r);
                assert!(respects(&log, &order), "{order:?}");
                assert_eq!(order.len(), event_ids(&log).len());
                // 並べたログは、ふつうの trace でも conforms（埋めた値の 1 つつき）
                let merged = merge_of(&r)["merged_log"].clone();
                assert_eq!(status(&spec.trace(&merged)), "conforms", "{merged}");
                assert_eq!(r["bounds"]["complete"], false);
                assert_eq!(merge_of(&r)["limit_hit"], false);
                if obs == Observe::HideRefunded {
                    // 未知があるので SAT で調べ、埋めた値が付く
                    assert_eq!(r["tool"]["solver"], "batsat");
                    assert!(r["result"]["partial"]["completion"]["log"].is_object());
                } else {
                    assert_eq!(r["tool"]["solver"], "none");
                }
                n += 1;
            }
        }
    }
    assert!(n >= 20, "{n}");
}

#[test]
fn sparse_observation_still_conforms() {
    let spec = Spec::order();
    let mut n = 0;
    for case in accept_traces(&spec, 4, 5, 2) {
        for seed in 0..3 {
            let log = split_log(&case, &by_order, Observe::Sparse(seed));
            let r = spec.merge(&log);
            assert_eq!(status(&r), "conforms", "{seed} {case}\n{r:#}");
            assert!(respects(&log, &order_ids(&r)));
            n += 1;
        }
    }
    assert!(n >= 6);
}

// ---- 2. ずれ ----

/// o1: pay → ship（2 ノードに分けず、別々のノード）。観測は状態全体（o1 だけの 1 注文）。
fn single_order_log(after: Option<&str>, swap_states: bool) -> Value {
    let unpaid = json!({ "status": [["o1", "Unpaid"]], "refunded": [] });
    let paid = json!({ "status": [["o1", "Paid"]], "refunded": [] });
    let shipped = json!({ "status": [["o1", "Shipped"]], "refunded": [] });
    let (pay_state, ship_state) = if swap_states {
        (shipped.clone(), paid.clone())
    } else {
        (paid.clone(), shipped.clone())
    };
    let mut pay = json!({ "name": "pay", "args": { "o": "o1" }, "state": pay_state });
    if let Some(a) = after {
        pay["after"] = json!([a]);
    }
    json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "init": unpaid,
        "nodes": {
            "payer": [pay],
            "shipper": [{ "name": "ship", "args": { "o": "o1" }, "state": ship_state }]
        }
    })
}

#[test]
fn ordering_found_without_after_and_diverges_with_wrong_after() {
    let spec = Spec::order();
    // 前後関係なし: shipper の ship は payer の pay のあとでなければ置けないので、並べ方は 1 つ
    let r = spec.merge(&single_order_log(None, false));
    assert_eq!(status(&r), "conforms", "{r:#}");
    assert_eq!(order_ids(&r), ["payer#1", "shipper#1"]);
    assert_eq!(merge_of(&r)["pruning"], true);
    assert_eq!(merge_of(&r)["events"], 2);
    // 正しい前後関係（ship は pay のあと）を足しても合う
    let ok = single_order_log(None, false);
    let mut ok = ok;
    ok["nodes"]["shipper"][0]["after"] = json!(["payer#1"]);
    assert_eq!(status(&spec.merge(&ok)), "conforms");
    // 間違った前後関係（pay が ship のあと）を足すと、どう並べても合わない
    let bad = single_order_log(Some("shipper#1"), false);
    let r = spec.merge(&bad);
    assert_eq!(status(&r), "diverges", "{r:#}");
    let m = merge_of(&r);
    assert_eq!(m["after_edges"], 1);
    // ship は Unpaid からは置けない（pay が ship のあとと言われているので、どちらも置けない）
    assert_eq!(m["best_prefix"]["length"], 0);
    let blocked = m["blocked"].as_array().unwrap();
    assert_eq!(blocked.len(), 2);
    let ship = blocked.iter().find(|b| b["event"] == "shipper#1").unwrap();
    assert_eq!(ship["status"], "cannot_place");
    let pay = blocked.iter().find(|b| b["event"] == "payer#1").unwrap();
    assert_eq!(pay["status"], "waiting");
    assert_eq!(pay["waiting_for"], json!(["shipper#1"]));
    assert_eq!(r["result"]["divergence"]["kind"], "transition");
    assert!(
        !r["result"]["divergence"]["candidates"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // 前後関係を外すと合う（並べ方が見つかる）
    let mut free = bad.clone();
    free["nodes"]["payer"][0]
        .as_object_mut()
        .unwrap()
        .remove("after");
    assert_eq!(status(&spec.merge(&free)), "conforms");
}

#[test]
fn no_ordering_matches_when_observations_cannot_chain() {
    let spec = Spec::order();
    // pay の観測が Shipped、ship の観測が Paid: どちらを先にしても状態がつながらない
    let r = spec.merge(&single_order_log(None, true));
    assert_eq!(status(&r), "diverges", "{r:#}");
    let m = merge_of(&r);
    assert_eq!(m["best_prefix"]["length"], 0);
    assert_eq!(m["blocked"].as_array().unwrap().len(), 2);
    assert!(m["order"].is_null());
    assert_eq!(m["limit_hit"], false);
    // 理由には、置けない出来事ごとのずれ（action ごとの候補）がある
    for b in m["blocked"].as_array().unwrap() {
        assert_eq!(b["status"], "cannot_place");
        assert_eq!(b["divergence"]["kind"], "transition");
    }
}

#[test]
fn waiting_events_are_listed_with_what_they_wait_for() {
    let spec = Spec::order();
    // payer の 2 つ目の出来事は、1 つ目が置けないので「待ち」になる
    let mut log = single_order_log(None, true);
    log["nodes"]["payer"] = json!([
        log["nodes"]["payer"][0].clone(),
        { "name": "cancel", "args": { "o": "o1" },
          "state": { "status": [["o1", "Cancelled"]], "refunded": [] } }
    ]);
    let r = spec.merge(&log);
    assert_eq!(status(&r), "diverges", "{r:#}");
    let blocked = merge_of(&r)["blocked"].as_array().unwrap();
    let waiting: Vec<&Value> = blocked
        .iter()
        .filter(|b| b["status"] == "waiting")
        .collect();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0]["event"], "payer#2");
    assert_eq!(waiting[0]["waiting_for"], json!(["payer#1"]));
}

#[test]
fn bug_log_split_by_order_diverges() {
    let spec = Spec::order();
    // o1: pay, ship, cancel（出荷した注文がキャンセルされる = 実装の間違い）、o2: pay
    let s = |o: &str, st: &str| json!([[o, st]]);
    let _ = s;
    let seq = json!({
        "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
        "states": [
            { "status": [["o1","Unpaid"],["o2","Unpaid"]], "refunded": [] },
            { "status": [["o1","Paid"],["o2","Unpaid"]], "refunded": [] },
            { "status": [["o1","Shipped"],["o2","Unpaid"]], "refunded": [] },
            { "status": [["o1","Shipped"],["o2","Paid"]], "refunded": [] },
            { "status": [["o1","Cancelled"],["o2","Paid"]], "refunded": [] }
        ],
        "actions": [
            { "name": "pay", "args": { "o": "o1" } },
            { "name": "ship", "args": { "o": "o1" } },
            { "name": "pay", "args": { "o": "o2" } },
            { "name": "cancel", "args": { "o": "o1" } }
        ]
    });
    assert_eq!(status(&spec.trace(&seq)), "diverges");
    for obs in [Observe::Full, Observe::HideRefunded] {
        let log = split_log(&seq, &by_order, obs);
        let r = spec.merge(&log);
        assert_eq!(status(&r), "diverges", "{obs:?}\n{r:#}");
        // 出荷までは並べられるが、cancel[o1] はどこにも置けない
        let m = merge_of(&r);
        assert_eq!(m["best_prefix"]["length"], 3, "{m:#}");
        let b: Vec<&str> = m["blocked"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["event"].as_str().unwrap())
            .collect();
        assert_eq!(b, ["node-o1#3"]);
    }
    // 正しい版（cancel を外す）は conforms
    let mut ok = seq.clone();
    ok["states"].as_array_mut().unwrap().pop();
    ok["actions"].as_array_mut().unwrap().pop();
    let r = spec.merge(&split_log(&ok, &by_order, Observe::Full));
    assert_eq!(status(&r), "conforms", "{r:#}");
}

// ---- 3. 総当たりとの突き合わせ ----

/// order.uso の状態機械の小さい模型（テスト用）。ランダムな実行を作り、一部を壊す。
fn random_concurrent(seed: u64, n_orders: usize, n_events: usize, obs: Observe) -> Value {
    let mut rng = Rng::new(seed);
    let names: Vec<String> = (1..=n_orders).map(|i| format!("o{i}")).collect();
    // 0 Unpaid 1 Paid 2 Shipped 3 Cancelled
    let mut st = vec![0usize; n_orders];
    let mut refunded = vec![false; n_orders];
    let label = |s: usize| ["Unpaid", "Paid", "Shipped", "Cancelled"][s];
    let snapshot = |st: &[usize], rf: &[bool]| {
        json!({
            "status": names.iter().enumerate().map(|(i, n)| json!([n, label(st[i])])).collect::<Vec<_>>(),
            "refunded": names.iter().enumerate().filter(|(i, _)| rf[*i]).map(|(_, n)| json!([n, n])).collect::<Vec<_>>(),
        })
    };
    let init = snapshot(&st, &refunded);
    let mut events: Vec<(String, usize, Value)> = Vec::new(); // (action, order, state)
    for _ in 0..n_events {
        // 可能な操作を集める
        let mut ops = Vec::new();
        for o in 0..n_orders {
            if st[o] == 0 {
                ops.push(("pay", o));
            }
            if st[o] == 1 {
                ops.push(("ship", o));
            }
            if st[o] <= 1 {
                ops.push(("cancel", o));
            }
            if st[o] == 3 && !refunded[o] {
                ops.push(("refund", o));
            }
        }
        if ops.is_empty() {
            break;
        }
        let (a, o) = ops[rng.below(ops.len())];
        match a {
            "pay" => st[o] = 1,
            "ship" => st[o] = 2,
            "cancel" => st[o] = 3,
            _ => refunded[o] = true,
        }
        events.push((a.to_string(), o, snapshot(&st, &refunded)));
    }
    // 壊す: 観測を入れ替える・action の名前を変える・何もしない
    match rng.below(4) {
        0 if events.len() >= 2 => {
            let (i, j) = (rng.below(events.len()), rng.below(events.len()));
            let tmp = events[i].2.clone();
            events[i].2 = events[j].2.clone();
            events[j].2 = tmp;
        }
        1 if !events.is_empty() => {
            let i = rng.below(events.len());
            let acts = ["pay", "ship", "cancel", "refund"];
            events[i].0 = acts[rng.below(4)].to_string();
        }
        _ => {}
    }
    // ノードに振る: 注文ごと、または乱数
    let n_nodes = 1 + rng.below(3);
    let by_random = rng.below(2) == 0;
    let mut nodes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut ids: Vec<(String, usize)> = Vec::new(); // 出来事 i の (ノード, 番号)
    for (i, (a, o, state)) in events.iter().enumerate() {
        let node = if by_random {
            format!("n{}", rng.below(n_nodes))
        } else {
            format!("n{}", o % n_nodes)
        };
        let mut state = state.clone();
        match obs {
            Observe::Full => {}
            Observe::HideRefunded => {
                state.as_object_mut().unwrap().remove("refunded");
            }
            Observe::Sparse(_) => {
                if rng.below(3) == 0 {
                    state["status"] = Value::Null;
                }
                if rng.below(3) == 0 {
                    state["refunded"] = Value::Null;
                }
            }
        }
        let list = nodes.entry(node.clone()).or_default();
        let mut ev = json!({ "name": a, "args": { "o": names[*o] }, "state": state });
        // 前後関係: 先に生成された別ノードの出来事への after（循環しない）
        if i > 0 && rng.below(4) == 0 {
            let (pn, pk) = ids[rng.below(i)].clone();
            if pn != node {
                ev["after"] = json!([format!("{pn}#{pk}")]);
            }
        }
        list.push(ev);
        ids.push((node, list.len()));
    }
    let mut top = json!({
        "sigs": { "Order": names, "Item": ["i1"] },
        "static": { "items": names.iter().map(|n| json!([n, "i1"])).collect::<Vec<_>>() },
        "init": init,
        "nodes": Value::Object(nodes.into_iter().map(|(k, v)| (k, json!(v))).collect()),
    });
    if obs == Observe::HideRefunded {
        top["init"].as_object_mut().unwrap().remove("refunded");
        top["unobserved"] = json!(["refunded"]);
    }
    top
}

fn compare(spec: &Spec, log: &Value) -> bool {
    let want = brute_force(spec, log);
    let r = spec.merge(log);
    let got = status(&r);
    assert!(
        got == "conforms" || got == "diverges",
        "予期しない status {got}\n{log}\n{r:#}"
    );
    assert_eq!(
        got == "conforms",
        want,
        "総当たりと食い違い（総当たり: {want}）\n{log}\n{r:#}"
    );
    if want {
        let order = order_ids(&r);
        assert!(respects(log, &order), "{order:?}\n{log}");
        // 見つけた並べ方は、総当たりの側でも合う
        assert_eq!(
            status(&spec.trace(&sequential(log, &order))),
            "conforms",
            "{order:?}\n{log}"
        );
    } else {
        assert!(
            merge_of(&r)["best_prefix"].is_object() || merge_of(&r)["example_order"].is_array()
        );
    }
    want
}

#[test]
fn brute_force_agrees_full_observation() {
    let spec = Spec::order();
    let (mut yes, mut no) = (0, 0);
    for seed in 0..300u64 {
        let n_orders = 1 + (seed % 3) as usize;
        let n_events = 2 + (seed % 5) as usize; // 2..=6
        let log = random_concurrent(seed, n_orders, n_events, Observe::Full);
        if compare(&spec, &log) {
            yes += 1;
        } else {
            no += 1;
        }
    }
    eprintln!("full: conforms {yes}, diverges {no}");
    assert!(yes >= 30 && no >= 30, "{yes} {no}");
}

#[test]
fn brute_force_agrees_partial_observation() {
    let spec = Spec::order();
    let (mut yes, mut no) = (0, 0);
    for seed in 0..120u64 {
        let n_orders = 1 + (seed % 2) as usize;
        let n_events = 2 + (seed % 4) as usize; // 2..=5
        let obs = if seed % 2 == 0 {
            Observe::HideRefunded
        } else {
            Observe::Sparse(seed)
        };
        let log = random_concurrent(1000 + seed, n_orders, n_events, obs);
        // 総当たり用の並べたログは null をそのまま持つ（出来事は必ず state を持つ）
        if compare(&spec, &log) {
            yes += 1;
        } else {
            no += 1;
        }
    }
    eprintln!("partial: conforms {yes}, diverges {no}");
    assert!(yes >= 15 && no >= 10, "{yes} {no}");
}

/// 時相の invariant（`eventually`）の仕様: 前半の判定が単調でないので枝刈りしない。並べ終えたものだけを調べる。
fn random_lamp(seed: u64) -> Value {
    let mut rng = Rng::new(seed);
    let n_lamps = 1 + rng.below(2);
    let names: Vec<String> = (1..=n_lamps).map(|i| format!("l{i}")).collect();
    let mut mode = vec![false; n_lamps];
    let snap = |m: &[bool]| {
        json!({ "mode": names.iter().enumerate()
            .map(|(i, n)| json!([n, if m[i] { "On" } else { "Off" }])).collect::<Vec<_>>() })
    };
    let init = snap(&mode);
    let mut nodes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for _ in 0..(2 + rng.below(4)) {
        let l = rng.below(n_lamps);
        let a = if mode[l] { "off" } else { "on" };
        // たまに間違った action 名にする
        let name = if rng.below(6) == 0 {
            if a == "on" { "off" } else { "on" }
        } else {
            a
        };
        mode[l] = !mode[l];
        nodes
            .entry(format!("n{}", rng.below(2)))
            .or_default()
            .push(json!({ "name": name, "args": { "l": names[l] }, "state": snap(&mode) }));
    }
    json!({
        "sigs": { "Lamp": names },
        "init": init,
        "nodes": Value::Object(nodes.into_iter().map(|(k, v)| (k, json!(v))).collect()),
    })
}

#[test]
fn brute_force_agrees_temporal_invariant_without_pruning() {
    let spec = Spec::lamp();
    let (mut yes, mut no) = (0, 0);
    for seed in 0..120u64 {
        let log = random_lamp(seed);
        let r = spec.merge(&log);
        assert_eq!(merge_of(&r)["pruning"], false);
        if compare(&spec, &log) {
            yes += 1;
        } else {
            no += 1;
            assert!(merge_of(&r)["example_order"].is_array());
        }
    }
    eprintln!("lamp: conforms {yes}, diverges {no}");
    assert!(yes >= 10 && no >= 10, "{yes} {no}");
}

// ---- 4. 1 ノードだけのログは、ふつうの trace と同じ ----

#[test]
fn single_node_log_agrees_with_plain_trace() {
    let spec = Spec::order();
    let mut checked = 0;
    let mut seqs: Vec<Value> = accept_traces(&spec, 6, 5, 2);
    seqs.push(serde_json::from_str(&example_text("conformance/order-ok.json")).unwrap());
    seqs.push(serde_json::from_str(&example_text("conformance/order-bad.json")).unwrap());
    // 壊したログ: 観測を入れ替える
    for case in accept_traces(&spec, 6, 5, 2) {
        let mut c = case.clone();
        let st = c["states"].as_array_mut().unwrap();
        if st.len() >= 3 {
            st.swap(1, 2);
            seqs.push(c);
        }
    }
    let (mut ok, mut ng) = (0, 0);
    for seq in seqs {
        // actions のないログは対象外（order-bad など）
        if seq.get("actions").is_none() {
            continue;
        }
        let plain = spec.trace(&seq);
        let log = split_log(&seq, &|_, _| "only".to_string(), Observe::Full);
        let r = spec.merge(&log);
        assert_eq!(status(&r), status(&plain), "{seq}\n{r:#}\n{plain:#}");
        if status(&plain) == "conforms" {
            // 並べ方は元の順序そのもの
            let want: Vec<String> = (1..=seq["actions"].as_array().unwrap().len())
                .map(|k| format!("only#{k}"))
                .collect();
            assert_eq!(order_ids(&r), want);
            ok += 1;
        } else {
            // ずれた遷移 t→t+1 の手前（t 個）までは並べられる
            let d = &plain["result"]["divergence"];
            if d["kind"] == "transition" {
                let t = d["transition"]["from"].as_u64().unwrap();
                assert_eq!(merge_of(&r)["best_prefix"]["length"], t, "{seq}\n{r:#}");
            }
            ng += 1;
        }
        checked += 1;
    }
    assert!(checked >= 8 && ok >= 4 && ng >= 2, "{checked} {ok} {ng}");
}

// ---- 5. 上限・ログの誤り ----

/// 注文が `n` 個。各ノードは `pay o_i`（観測なし）の 1 つだけ。さらに、どの注文も出荷されていないのに ship する
/// ノードを 1 つ足す（どう並べても合わない）。観測がないので覚えられず、並べ方を片っ端から調べる。
fn limit_log(n: usize) -> Value {
    let names: Vec<String> = (1..=n + 1).map(|i| format!("o{i}")).collect();
    let mut nodes = serde_json::Map::new();
    for name in &names[..n] {
        nodes.insert(
            format!("p-{name}"),
            json!([{ "name": "pay", "args": { "o": name } }]),
        );
    }
    // 最後の注文は一度も pay されないのに ship される
    nodes.insert(
        "z".into(),
        json!([{ "name": "ship", "args": { "o": names[n] },
                 "after": names[..n].iter().map(|x| format!("p-{x}#1")).collect::<Vec<_>>() }]),
    );
    json!({
        "sigs": { "Order": names, "Item": ["i1"] },
        "static": { "items": names.iter().map(|x| json!([x, "i1"])).collect::<Vec<_>>() },
        "init": { "status": names.iter().map(|x| json!([x, "Unpaid"])).collect::<Vec<_>>(),
                  "refunded": [] },
        "nodes": nodes,
    })
}

#[test]
fn search_limit_gives_resource_limit() {
    let spec = Spec::order();
    let log = limit_log(5);
    // 十分な上限なら、すべての並べ方を調べて diverges（5! = 120 通りの並べ方）
    let r = spec.merge(&log);
    assert_eq!(status(&r), "diverges", "{r:#}");
    let full = merge_of(&r)["searched"].as_u64().unwrap();
    assert!(full > 120, "{full}");
    assert_eq!(merge_of(&r)["limit_hit"], false);
    assert_eq!(merge_of(&r)["memo"], false);
    // 上限を小さくすると、決着がつかない（resource_limit）
    let r = spec.merge_with(
        &log,
        &MergeOptions {
            max_events: 100,
            max_search: 40,
            ..MergeOptions::default()
        },
    );
    assert_eq!(status(&r), "resource_limit", "{r:#}");
    let m = merge_of(&r);
    assert_eq!(m["limit_hit"], true);
    assert_eq!(m["searched"], 40);
    assert_eq!(m["limits"]["max_search"], 40);
    assert!(m["best_prefix"]["length"].as_u64().unwrap() >= 1);
    assert_eq!(r["diagnostics"][0]["code"], "E0901");
    assert_eq!(r["bounds"]["complete"], false);
}

#[test]
fn memo_skips_equivalent_prefixes_when_fully_observed() {
    let spec = Spec::order();
    // 4 つのノードが、同じ観測の何もしない出来事を 1 つずつ。最後に、合わない出来事（ship）が 4 つすべての後にある
    let init = json!({ "status": [["o1", "Unpaid"]], "refunded": [] });
    let mut nodes = serde_json::Map::new();
    for i in 1..=4 {
        nodes.insert(
            format!("s{i}"),
            json!([{ "name": "stutter", "state": init.clone() }]),
        );
    }
    nodes.insert(
        "z".into(),
        json!([{ "name": "ship", "args": { "o": "o1" },
                 "state": { "status": [["o1", "Shipped"]], "refunded": [] },
                 "after": ["s1#1", "s2#1", "s3#1", "s4#1"] }]),
    );
    let log = json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "init": init,
        "nodes": nodes,
    });
    let r = spec.merge(&log);
    assert_eq!(status(&r), "diverges", "{r:#}");
    let m = merge_of(&r);
    assert_eq!(m["memo"], true);
    assert!(m["memo_hits"].as_u64().unwrap() > 0, "{m:#}");
    // 4! = 24 通りを全部調べると 64 回を超える。覚えていれば 2^4 通りの状況だけ
    assert!(m["searched"].as_u64().unwrap() < 40, "{m:#}");
    assert_eq!(m["best_prefix"]["length"], 4);
    // 仕様の action で説明できるように ship の前に pay を足すと、並べ方が見つかる
    let mut ok = log.clone();
    ok["nodes"]["z"][0]["state"] = json!({ "status": [["o1", "Unpaid"]], "refunded": [] });
    ok["nodes"]["z"][0]["name"] = json!("stutter");
    ok["nodes"]["z"][0].as_object_mut().unwrap().remove("args");
    assert_eq!(status(&spec.merge(&ok)), "conforms");
}

#[test]
fn log_errors_are_invalid_log() {
    let spec = Spec::order();
    let base = single_order_log(None, false);
    let code = |r: &Value| r["diagnostics"][0]["code"].as_str().unwrap().to_string();

    // 知らない出来事への after
    let mut l = base.clone();
    l["nodes"]["payer"][0]["after"] = json!(["nobody#1"]);
    let r = spec.merge(&l);
    assert_eq!(status(&r), "invalid_log");
    assert_eq!(code(&r), "E0707");
    // 自分自身
    let mut l = base.clone();
    l["nodes"]["payer"][0]["after"] = json!(["payer#1"]);
    assert_eq!(code(&spec.merge(&l)), "E0707");
    // 循環
    let mut l = base.clone();
    l["nodes"]["payer"][0]["after"] = json!(["shipper#1"]);
    l["nodes"]["shipper"][0]["after"] = json!(["payer#1"]);
    let r = spec.merge(&l);
    assert_eq!(status(&r), "invalid_log");
    assert_eq!(code(&r), "E0707");
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("循環")
    );
    // states と nodes は同時に書けない
    let mut l = base.clone();
    l["states"] = json!([{}]);
    assert_eq!(code(&spec.merge(&l)), "E0701");
    // 知らないキー・知らない出来事のキー
    let mut l = base.clone();
    l["bogus"] = json!(1);
    assert_eq!(code(&spec.merge(&l)), "E0701");
    let mut l = base.clone();
    l["nodes"]["payer"][0]["bogus"] = json!(1);
    assert_eq!(code(&spec.merge(&l)), "E0701");
    // 仕様にない action
    let mut l = base.clone();
    l["nodes"]["payer"][0]["name"] = json!("nope");
    let r = spec.merge(&l);
    assert_eq!(status(&r), "invalid_log");
    assert_eq!(code(&r), "E0702");
    // 出来事が多すぎる
    let r = spec.merge_with(
        &base,
        &MergeOptions {
            max_events: 1,
            max_search: 10,
            ..MergeOptions::default()
        },
    );
    assert_eq!(status(&r), "invalid_log");
    assert_eq!(code(&r), "E0706");
    // 最初の状態が仕様に合わない（init が偽）
    let mut l = base.clone();
    l["init"] = json!({ "status": [["o1", "Paid"]], "refunded": [] });
    let r = spec.merge(&l);
    assert_eq!(status(&r), "diverges");
    assert_eq!(r["result"]["divergence"]["kind"], "init");
}

#[test]
fn no_events_and_no_state_observations() {
    let spec = Spec::order();
    // 出来事なし: init だけを調べる
    let log = json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "init": { "status": [["o1", "Unpaid"]], "refunded": [] },
        "nodes": {}
    });
    let r = spec.merge(&log);
    assert_eq!(status(&r), "conforms", "{r:#}");
    assert_eq!(order_ids(&r), Vec::<String>::new());
    // 観測なし（state も init も書かない）の出来事でも、action が説明できればよい
    let log = json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "nodes": {
            "a": [{ "name": "pay", "args": { "o": "o1" } }],
            "b": [{ "name": "ship", "args": { "o": "o1" } }]
        }
    });
    let r = spec.merge(&log);
    assert_eq!(status(&r), "conforms", "{r:#}");
    assert_eq!(order_ids(&r), ["a#1", "b#1"]);
    assert!(r["result"]["partial"]["completion"].is_object());
    // ship だけ（pay なし）は、どう埋めても合わない
    let log = json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "nodes": { "b": [{ "name": "ship", "args": { "o": "o1" } },
                         { "name": "ship", "args": { "o": "o1" } }] }
    });
    assert_eq!(status(&spec.merge(&log)), "diverges");
}
