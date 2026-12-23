//! 計装: 操作のたびに、実装の状態を uso800 のログ（`docs/spec/conformance.md` の 1 章）に写して残す。
//!
//! 実装のコード（`shop.rs`）には手を入れず、`Shop` を包んだ [`TracedShop`] 経由で操作を呼ぶ。
//! 実装の状態を仕様の `var` のフィールド（`status`・`refunded`）の値に写す [`abstract_state`] が「抽象化関数」。

use serde_json::{Value, json};

use crate::shop::{Bug, Op, OpError, Shop, Status};

/// どこまでログに書くか。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Observe {
    /// 仕様の `var` のフィールドをすべて書く
    All,
    /// `refunded` を記録しない実装（ログに出していない）。`unobserved` で「未知」と書く（部分ログ）
    WithoutRefunded,
}

/// 抽象化した状態: 仕様の `var` のフィールド `status`・`refunded` の値（注文の番号順）。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Snapshot {
    pub status: Vec<Status>,
    pub refunded: Vec<bool>,
}

/// **抽象化関数**: 実装の状態（`Shop`）を、仕様の状態に写す。
pub fn abstract_state(shop: &Shop) -> Snapshot {
    Snapshot {
        status: shop.orders().iter().map(|o| o.status).collect(),
        refunded: shop.orders().iter().map(|o| o.refunded).collect(),
    }
}

/// 注文 `i` の atom の名前。名前は実装が自由に付けてよい（仕様の `sig Order` の atom になる）。
pub fn order_atom(i: usize) -> String {
    format!("o{i}")
}

/// 品物 `k` の atom の名前。
pub fn item_atom(k: usize) -> String {
    format!("i{k}")
}

fn state_json(s: &Snapshot, observe: Observe) -> Value {
    let status: Vec<Value> = s
        .status
        .iter()
        .enumerate()
        .map(|(i, st)| json!([order_atom(i), st.name()]))
        .collect();
    let mut m = serde_json::Map::new();
    m.insert("status".into(), Value::Array(status));
    if observe == Observe::All {
        // 仕様の `refunded: lone Order` は、返金済みなら自分自身を指す
        let refunded: Vec<Value> = s
            .refunded
            .iter()
            .enumerate()
            .filter(|(_, r)| **r)
            .map(|(i, _)| json!([order_atom(i), order_atom(i)]))
            .collect();
        m.insert("refunded".into(), Value::Array(refunded));
    }
    Value::Object(m)
}

fn action_json(op: Op, order: usize) -> Value {
    json!({ "name": op.name(), "args": { "o": order_atom(order) } })
}

/// 実装が拒んだ操作の記録。
#[derive(Clone, Debug)]
pub struct Rejected {
    /// 拒んだときの状態の番号（ログの `states` の添字）
    pub at_state: usize,
    pub op: Op,
    pub order: usize,
    pub error: OpError,
    /// 間違いの分かれ道を通って拒んだか（`StrictCancel`）
    pub deviated: bool,
}

/// 実装が間違いの分かれ道を最初に通った場所。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Deviation {
    /// 操作の前の状態の番号。受け入れた操作なら、ずれるのは遷移 `state → state + 1`
    pub state: usize,
    /// 受け入れた操作でずれたか（`false` は、仕様が許す操作を拒んだ）
    pub accepted: bool,
}

/// 操作を実装に渡し、成功した操作と、その後の状態を記録する。
pub struct TracedShop {
    shop: Shop,
    items: Vec<Vec<usize>>,
    n_items: usize,
    states: Vec<Snapshot>,
    actions: Vec<(Op, usize)>,
    rejected: Vec<Rejected>,
    first_deviation: Option<Deviation>,
}

impl TracedShop {
    /// `items[i]` は注文 `i` の品物の番号。`n_items` は品物の数。`bug` は間違い（`None` なら正しい実装）。
    pub fn new(items: Vec<Vec<usize>>, n_items: usize, bug: Option<Bug>) -> TracedShop {
        let shop = Shop::new(items.clone()).with_bug(bug);
        let states = vec![abstract_state(&shop)];
        TracedShop {
            shop,
            items,
            n_items,
            states,
            actions: Vec::new(),
            rejected: Vec::new(),
            first_deviation: None,
        }
    }

    pub fn shop(&self) -> &Shop {
        &self.shop
    }

    pub fn states(&self) -> &[Snapshot] {
        &self.states
    }

    pub fn actions(&self) -> &[(Op, usize)] {
        &self.actions
    }

    pub fn rejected(&self) -> &[Rejected] {
        &self.rejected
    }

    pub fn first_deviation(&self) -> Option<Deviation> {
        self.first_deviation
    }

    /// 操作を呼ぶ。受け入れたら、操作と新しい状態をログに足す。拒んだら状態は変わらない（ログには足さない）。
    pub fn call(&mut self, op: Op, order: usize) -> Result<(), OpError> {
        let at_state = self.states.len() - 1;
        let r = self.shop.apply(op, order);
        let deviated = self.shop.take_deviated();
        match &r {
            Ok(()) => {
                self.actions.push((op, order));
                self.states.push(abstract_state(&self.shop));
                if deviated && self.first_deviation.is_none() {
                    self.first_deviation = Some(Deviation {
                        state: at_state,
                        accepted: true,
                    });
                }
            }
            Err(e) => {
                if deviated && self.first_deviation.is_none() {
                    self.first_deviation = Some(Deviation {
                        state: at_state,
                        accepted: false,
                    });
                }
                self.rejected.push(Rejected {
                    at_state,
                    op,
                    order,
                    error: e.clone(),
                    deviated,
                });
            }
        }
        r
    }

    fn header(&self, observe: Observe) -> serde_json::Map<String, Value> {
        let mut m = serde_json::Map::new();
        let orders: Vec<String> = (0..self.items.len()).map(order_atom).collect();
        let items: Vec<String> = (0..self.n_items).map(item_atom).collect();
        m.insert("sigs".into(), json!({ "Order": orders, "Item": items }));
        let pairs: Vec<Value> = self
            .items
            .iter()
            .enumerate()
            .flat_map(|(i, ks)| {
                ks.iter()
                    .map(move |k| json!([order_atom(i), item_atom(*k)]))
            })
            .collect();
        m.insert("static".into(), json!({ "items": pairs }));
        if observe == Observe::WithoutRefunded {
            m.insert("unobserved".into(), json!(["refunded"]));
        }
        m
    }

    /// これまでの動きを、uso800 のログ（JSON）にする。`uso800 trace` に渡せる。
    pub fn to_log(&self, observe: Observe) -> Value {
        let mut m = self.header(observe);
        let states: Vec<Value> = self.states.iter().map(|s| state_json(s, observe)).collect();
        let actions: Vec<Value> = self
            .actions
            .iter()
            .map(|(o, i)| action_json(*o, *i))
            .collect();
        m.insert("states".into(), Value::Array(states));
        m.insert("actions".into(), Value::Array(actions));
        Value::Object(m)
    }

    /// 状態 `at_state` までのログに「状態が変わらないまま `op[order]` を実行した」遷移を 1 つ足したもの。
    /// 実装が拒んだ操作（[`Rejected`]）が、本当に仕様でも許されないかを `uso800 trace` に確かめさせるのに使う
    /// （`trace` が `diverges` になれば、拒んだのは正しい）。
    pub fn to_log_with_attempt(
        &self,
        observe: Observe,
        at_state: usize,
        op: Op,
        order: usize,
    ) -> Value {
        let mut m = self.header(observe);
        let mut states: Vec<Value> = self.states[..=at_state]
            .iter()
            .map(|s| state_json(s, observe))
            .collect();
        states.push(state_json(&self.states[at_state], observe));
        let mut actions: Vec<Value> = self.actions[..at_state]
            .iter()
            .map(|(o, i)| action_json(*o, *i))
            .collect();
        actions.push(action_json(op, order));
        m.insert("states".into(), Value::Array(states));
        m.insert("actions".into(), Value::Array(actions));
        Value::Object(m)
    }
}
