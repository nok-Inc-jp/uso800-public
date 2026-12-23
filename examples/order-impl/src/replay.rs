//! `uso800 testgen` のケース（`docs/spec/conformance.md` の 4 章）を、実装で再生する。
//!
//! - accept（`kind: "trace"`）: `actions` どおりに実装を動かす。全部受け入れられなければならない。残したログを `trace` に渡す
//! - reject（`kind: "step"`）: `states` の最後の状態まで（`actions` で）実装を進め、`attempt` を呼ぶ。拒まれなければならない
//!
//! ケースの atom の名前（`Order$0` など）は、実装の注文の番号（`sigs.Order` の並び順）に読み替える。

use serde_json::Value;

use crate::shop::{Bug, Op, OpError, Status};
use crate::trace::{Snapshot, TracedShop};

#[derive(Debug)]
pub enum ReplayError {
    /// ケースの形が想定と違う（`testgen` のケースではない、初期状態が全部 Unpaid でない、など）
    BadCase(String),
    /// 実装が、仕様が許す操作を拒んだ（`step` は何番目の操作か）
    Rejected { step: usize, error: OpError },
}

/// 拒むべき操作を、実装がどう扱ったか。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RejectOutcome {
    /// 拒んだ（正しい）
    Rejected,
    /// 受け入れてしまった（実装の間違い）
    Accepted,
    /// そこへ至る手前の操作で、すでに仕様どおりに動かなかった（拒んだ・状態が違う）
    PrefixDiverged(String),
}

fn bad(s: impl Into<String>) -> ReplayError {
    ReplayError::BadCase(s.into())
}

/// ケースの atom の名前 → 実装の番号。
struct Atoms {
    orders: Vec<String>,
}

impl Atoms {
    fn order(&self, name: &str) -> Result<usize, ReplayError> {
        self.orders
            .iter()
            .position(|o| o == name)
            .ok_or_else(|| bad(format!("知らない注文 {name}")))
    }
}

fn names(v: &Value, key: &str) -> Result<Vec<String>, ReplayError> {
    v.get("sigs")
        .and_then(|s| s.get(key))
        .and_then(Value::as_array)
        .ok_or_else(|| bad(format!("sigs.{key} がありません")))?
        .iter()
        .map(|x| {
            x.as_str()
                .map(String::from)
                .ok_or_else(|| bad("atom は文字列"))
        })
        .collect()
}

fn pair(t: &Value) -> Result<(&str, &str), ReplayError> {
    match t.as_array().map(Vec::as_slice) {
        Some([Value::String(a), Value::String(b)]) => Ok((a, b)),
        _ => Err(bad("タプルは 2 つの文字列")),
    }
}

fn tuples<'a>(state: &'a Value, key: &str) -> Result<&'a [Value], ReplayError> {
    match state.get(key) {
        None => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => Err(bad(format!("{key} は配列"))),
    }
}

/// ケースの状態を、実装の抽象化した状態（`Snapshot`）に読み替える。
fn case_snapshot(state: &Value, atoms: &Atoms) -> Result<Snapshot, ReplayError> {
    let n = atoms.orders.len();
    let mut status = vec![None; n];
    for t in tuples(state, "status")? {
        let (o, s) = pair(t)?;
        status[atoms.order(o)?] = Some(Status::parse(s).ok_or_else(|| bad(format!("status {s}")))?);
    }
    let mut refunded = vec![false; n];
    for t in tuples(state, "refunded")? {
        let (o, _) = pair(t)?;
        refunded[atoms.order(o)?] = true;
    }
    let status = status
        .into_iter()
        .map(|s| s.ok_or_else(|| bad("status が全注文にない")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Snapshot { status, refunded })
}

/// ケースから、初期状態の実装を作る（`sigs`・`static` の `items`）。`init`（全部 Unpaid・返金なし）も確かめる。
fn setup(case: &Value, bug: Option<Bug>) -> Result<(TracedShop, Atoms), ReplayError> {
    let orders = names(case, "Order")?;
    let items = names(case, "Item")?;
    let atoms = Atoms { orders };
    let mut per_order = vec![Vec::new(); atoms.orders.len()];
    let static_items = case
        .get("static")
        .and_then(|s| s.get("items"))
        .and_then(Value::as_array)
        .ok_or_else(|| bad("static.items がありません"))?;
    for t in static_items {
        let (o, i) = pair(t)?;
        let k = items
            .iter()
            .position(|x| x == i)
            .ok_or_else(|| bad(format!("知らない品物 {i}")))?;
        per_order[atoms.order(o)?].push(k);
    }
    let states = case
        .get("states")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("states がありません"))?;
    let first = case_snapshot(states.first().ok_or_else(|| bad("states が空"))?, &atoms)?;
    if first.status.iter().any(|s| *s != Status::Unpaid) || first.refunded.iter().any(|r| *r) {
        return Err(bad(
            "初期状態が init（全部 Unpaid・返金なし）ではありません",
        ));
    }
    Ok((TracedShop::new(per_order, items.len(), bug), atoms))
}

fn parse_action(a: &Value, atoms: &Atoms) -> Result<(Op, usize), ReplayError> {
    let name = a
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("action に name がありません"))?;
    let op = Op::parse(name).ok_or_else(|| bad(format!("知らない action {name}")))?;
    let o = a
        .get("args")
        .and_then(|x| x.get("o"))
        .and_then(Value::as_str)
        .ok_or_else(|| bad("args.o がありません"))?;
    Ok((op, atoms.order(o)?))
}

fn case_actions(case: &Value) -> &[Value] {
    case.get("actions")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// accept のケースを実装で再生する。成功すれば、実装が残したログの元（`TracedShop`）を返す。
pub fn replay_accept(case: &Value, bug: Option<Bug>) -> Result<TracedShop, ReplayError> {
    let (mut t, atoms) = setup(case, bug)?;
    for (step, a) in case_actions(case).iter().enumerate() {
        let (op, order) = parse_action(a, &atoms)?;
        t.call(op, order)
            .map_err(|error| ReplayError::Rejected { step, error })?;
    }
    Ok(t)
}

/// reject（`step`）のケースを実装で再生する。
pub fn replay_reject(case: &Value, bug: Option<Bug>) -> Result<RejectOutcome, ReplayError> {
    let (mut t, atoms) = setup(case, bug)?;
    for (step, a) in case_actions(case).iter().enumerate() {
        let (op, order) = parse_action(a, &atoms)?;
        if let Err(e) = t.call(op, order) {
            return Ok(RejectOutcome::PrefixDiverged(format!(
                "手前の操作 {step} を拒んだ: {e:?}"
            )));
        }
    }
    let states = case
        .get("states")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("states がありません"))?;
    let want = case_snapshot(states.last().ok_or_else(|| bad("states が空"))?, &atoms)?;
    if t.states().last() != Some(&want) {
        return Ok(RejectOutcome::PrefixDiverged(
            "手前までの状態がケースと違う".into(),
        ));
    }
    let attempt = case
        .get("attempt")
        .ok_or_else(|| bad("attempt がありません（reject の step ではない）"))?;
    let (op, order) = parse_action(attempt, &atoms)?;
    Ok(match t.call(op, order) {
        Ok(()) => RejectOutcome::Accepted,
        Err(_) => RejectOutcome::Rejected,
    })
}
