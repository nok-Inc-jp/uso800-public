//! 並行・分散の実装のログ（ノードごとに出て、全体の順序が分からない。docs/spec/conformance.md 9 章）。
//!
//! 実装のランダムな実行（1 つの全順序）を、注文ごとに別のノードに分け、ノードをまたぐ順序を捨てる。
//!
//! - 正しい実装: 必ず `conforms`。見つけた並べ方は、ノードの順序を守り、並べ直したふつうのログも `conforms`
//! - 間違えた版: ふつうに並べると `diverges` になる実行でも、ノードに分けたログで `conforms` になることはありうる
//!   （並べ替えで辻褄が合う）。そのときも、見つけた並べ方は本当に `trace` で合う

mod common;

use common::{spec, status};
use order_impl::random::random_run;
use order_impl::shop::Bug;
use order_impl::trace::Observe;
use serde_json::{Value, json};
use uso800_core::concurrent::MergeOptions;

const ATTEMPTS: usize = 30;
const SEEDS: u64 = 60;
const N_NODES: usize = 3;

/// ふつうのログ → ノードごとのログ（注文 `o` の出来事は、ノード `o % N_NODES`）。出来事の id は `ノード名#番号`。
/// 返す 2 つめは、ふつうのログでの出来事の並び（id）。
fn split(plain: &Value, orders: &[usize]) -> (Value, Vec<String>) {
    let mut top = plain.as_object().unwrap().clone();
    let states = top.remove("states").unwrap();
    let actions = top.remove("actions").unwrap();
    top.insert("init".into(), states[0].clone());
    let mut nodes: std::collections::BTreeMap<String, Vec<Value>> = Default::default();
    let mut seq = Vec::new();
    for (i, a) in actions.as_array().unwrap().iter().enumerate() {
        let name = format!("n{}", orders[i] % N_NODES);
        let list = nodes.entry(name.clone()).or_default();
        let mut ev = a.clone();
        ev["state"] = states[i + 1].clone();
        list.push(ev);
        seq.push(format!("{name}#{}", list.len()));
    }
    top.insert(
        "nodes".into(),
        Value::Object(nodes.into_iter().map(|(k, v)| (k, json!(v))).collect()),
    );
    (Value::Object(top), seq)
}

/// 見つけた並べ方は、各ノードの順序を守る。
fn respects_node_order(order: &[String]) -> bool {
    let mut next: std::collections::HashMap<&str, usize> = Default::default();
    order.iter().all(|id| {
        let (n, k) = id.split_once('#').unwrap();
        let k: usize = k.parse().unwrap();
        let e = next.entry(n).or_insert(1);
        let ok = *e == k;
        *e += 1;
        ok
    })
}

fn orders_of(t: &order_impl::trace::TracedShop) -> Vec<usize> {
    t.actions().iter().map(|(_, o)| *o).collect()
}

#[test]
fn correct_impl_split_into_nodes_always_conforms() {
    let spec = spec();
    let (mut events, mut multi) = (0, 0);
    for seed in 0..SEEDS {
        let t = random_run(seed, None, ATTEMPTS);
        for observe in [Observe::All, Observe::WithoutRefunded] {
            let (log, _) = split(&t.to_log(observe), &orders_of(&t));
            let r = spec.merge(&log, &MergeOptions::default());
            assert_eq!(status(&r), "conforms", "種 {seed}: {r:#}");
            let m = &r["result"]["merge"];
            let order: Vec<String> = m["order"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect();
            assert_eq!(order.len(), t.actions().len());
            assert!(respects_node_order(&order), "{order:?}");
            // 並べ直したふつうのログも、今の trace で conforms
            let again = spec.trace(&m["merged_log"]);
            assert_eq!(status(&again), "conforms", "種 {seed}: {again:#}");
            events += order.len();
            if log["nodes"].as_object().unwrap().len() > 1 {
                multi += 1;
            }
        }
    }
    println!("正しい実装: {SEEDS} 回 x 2 通りの観測、出来事 {events} 個（複数ノード {multi} 回）");
    assert!(multi > SEEDS as usize / 2);
}

#[test]
fn buggy_impl_split_into_nodes_is_judged_consistently() {
    let spec = spec();
    let (mut diverged, mut reordered) = (0, 0);
    for bug in Bug::ALL {
        for seed in 0..SEEDS {
            let t = random_run(seed, Some(bug), ATTEMPTS);
            let plain = spec.trace(&t.to_log(Observe::All));
            let (log, seq) = split(&t.to_log(Observe::All), &orders_of(&t));
            let r = spec.merge(&log, &MergeOptions::default());
            if status(&plain) == "conforms" {
                // ふつうに並べて合うなら、並べ方は見つかる
                assert_eq!(status(&r), "conforms", "{bug:?} 種 {seed}: {r:#}");
                continue;
            }
            match status(&r) {
                "diverges" => diverged += 1,
                "conforms" => {
                    // 並べ替えで辻褄が合った。その並べ方は本当に合う
                    reordered += 1;
                    let order: Vec<String> = r["result"]["merge"]["order"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_str().unwrap().to_string())
                        .collect();
                    assert!(respects_node_order(&order));
                    assert_ne!(order, seq);
                    let again = spec.trace(&r["result"]["merge"]["merged_log"]);
                    assert_eq!(status(&again), "conforms");
                }
                s => panic!("{bug:?} 種 {seed}: {s}\n{r:#}"),
            }
        }
    }
    println!(
        "間違えた版: ノードに分けても見つかった {diverged} 回、並べ替えで合った {reordered} 回"
    );
    assert!(diverged > 20, "{diverged}");
}
