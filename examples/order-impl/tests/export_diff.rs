//! `uso800 export kani` が作った述語（`spec_order.rs`）と、uso800 本体（`trace`）の判定が一致するかの差分テスト（Round 29）。
//!
//! 仕様の意味を、評価器とは別に Rust の述語としても持つので（意味の二重化）、ずれたら見つけられるようにする。
//!
//! - ランダムな操作の列（正しい実装と、間違えた 7 版）のログで、「述語が許す」⇔「`trace` が `conforms`」、
//!   ずれるなら同じ遷移でずれる。拒んだ操作も、`trace` の判定と「ガードが偽」が一致する
//! - Kani のハーネスが調べる `check_*`（成功 ⇔ ガード・成功なら 1 歩・失敗なら状態は変わらない）を、
//!   小さな状態の全部（Kani と同じ範囲の部分集合）で普通に回し、正しい実装は通り、間違えた 7 版はどれも見つかる

mod common;

use common::{Spec, diverging_transition, spec, status};
use order_impl::random::random_run;
use order_impl::shop::{Bug, Op, Status};
use order_impl::spec_impl::{BUG_OVERRIDE, Impl};
use order_impl::spec_order as sp;
use order_impl::trace::{Observe, TracedShop};
use serde_json::Value;

fn to_spec(s: Status) -> sp::Status {
    match s {
        Status::Unpaid => sp::Status::Unpaid,
        Status::Paid => sp::Status::Paid,
        Status::Shipped => sp::Status::Shipped,
        Status::Cancelled => sp::Status::Cancelled,
    }
}

/// 実行の状態 `k` を、生成した型の抽象の状態にする（注文・品物の数が、生成した範囲に合うときだけ）。
fn abs(t: &TracedShop, k: usize) -> sp::State {
    let snap = &t.states()[k];
    let orders = t.shop().orders();
    sp::State {
        items: std::array::from_fn(|i| std::array::from_fn(|j| orders[i].items.contains(&j))),
        status: std::array::from_fn(|i| to_spec(snap.status[i])),
        refunded: std::array::from_fn(|i| if snap.refunded[i] { Some(i) } else { None }),
    }
}

fn guard(op: Op, s: &sp::State, o: usize) -> bool {
    match op {
        Op::Pay => sp::guard_pay(s, o),
        Op::Ship => sp::guard_ship(s, o),
        Op::Cancel => sp::guard_cancel(s, o),
        Op::Refund => sp::guard_refund(s, o),
    }
}

fn step(op: Op, a: &sp::State, b: &sp::State, o: usize) -> bool {
    match op {
        Op::Pay => sp::step_pay(a, b, o),
        Op::Ship => sp::step_ship(a, b, o),
        Op::Cancel => sp::step_cancel(a, b, o),
        Op::Refund => sp::step_refund(a, b, o),
    }
}

/// 述語から見たずれ: 最初の状態が `init` を満たさない、または、遷移が操作の 1 歩でない（始まりの状態の番号）。
fn model_diverges(t: &TracedShop) -> Option<usize> {
    if !sp::init(&abs(t, 0)) {
        return Some(0);
    }
    for (k, (op, o)) in t.actions().iter().enumerate() {
        let (a, b) = (abs(t, k), abs(t, k + 1));
        if !(guard(*op, &a, *o) && step(*op, &a, &b, *o)) {
            return Some(k);
        }
    }
    None
}

/// 拒まれた操作を仕様も拒むか（`random_diff.rs` と同じ。`trace` の判定）。
fn trace_forbids(spec: &Spec, t: &TracedShop, at: usize, op: Op, order: usize) -> bool {
    let r = spec.trace(&t.to_log_with_attempt(Observe::All, at, op, order));
    assert_eq!(status(&r), "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    let atom = Value::from(vec![order_impl::trace::order_atom(order)]);
    let c = d["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["action"] == op.name() && c["args"]["o"] == atom)
        .unwrap_or_else(|| panic!("候補がありません: {d:#}"));
    c["verdict"] == "guard_failed"
}

#[test]
fn predicates_agree_with_trace_on_random_runs() {
    let spec = spec();
    let mut compared = 0;
    let mut diverged = 0;
    let mut refusals = 0;
    for bug in std::iter::once(None).chain(Bug::ALL.into_iter().map(Some)) {
        let mut cache = std::collections::HashMap::new();
        for seed in 0..400u64 {
            let t = random_run(seed, bug, 40);
            if t.shop().orders().len() != sp::N_ORDER
                || t.shop()
                    .orders()
                    .iter()
                    .flat_map(|o| &o.items)
                    .any(|&k| k >= sp::N_ITEM)
            {
                continue;
            }
            // 品物は 2 個までの実行だけ（Item の原子の数が、生成した型の範囲に合う）。品物が 1 個の実行は除く
            let r = spec.trace(&t.to_log(Observe::All));
            let trace_div = if status(&r) == "diverges" {
                Some(diverging_transition(&r).expect("遷移のずれ"))
            } else {
                assert_eq!(status(&r), "conforms", "{r:#}");
                None
            };
            if t.to_log(Observe::All)["sigs"]["Item"]
                .as_array()
                .unwrap()
                .len()
                != sp::N_ITEM
            {
                continue;
            }
            assert_eq!(
                model_diverges(&t),
                trace_div,
                "{bug:?} 種 {seed}: 述語と trace の判定が違う"
            );
            compared += 1;
            diverged += usize::from(trace_div.is_some());
            // 拒んだ操作の判定は、受け入れた操作の列が仕様どおりのときだけ（手前でずれていると、`trace` はそこでずれる）
            if trace_div.is_some() {
                continue;
            }
            for rej in t.rejected() {
                let key = format!(
                    "{:?} {} {}",
                    t.states()[rej.at_state],
                    rej.op.name(),
                    rej.order
                );
                let forbids = *cache
                    .entry(key)
                    .or_insert_with(|| trace_forbids(&spec, &t, rej.at_state, rej.op, rej.order));
                let s = abs(&t, rej.at_state);
                assert_eq!(
                    !guard(rej.op, &s, rej.order),
                    forbids,
                    "{bug:?} 種 {seed}: 拒んだ操作の判定（ガード）が trace と違う"
                );
                refusals += 1;
            }
        }
    }
    println!(
        "述語と trace を比べた実行: {compared} 回（ずれのある実行 {diverged}・拒んだ操作 {refusals}）"
    );
    assert!(compared > 100 && diverged > 20 && refusals > 100);
}

/// 表せる状態の全部（状態 4^N × 返金済み 2^N。品物は全部持つ注文）から、操作ごとの検査を回す。
/// 正しい実装は通る。間違いは、Kani のハーネスと同じ検査（`check_*`）で見つかる。
fn all_states() -> Vec<sp::State> {
    let mut out = Vec::new();
    for code in 0..(4usize.pow(sp::N_ORDER as u32) << sp::N_ORDER) {
        let (mut c, mut status) = (code, [sp::Status::Unpaid; sp::N_ORDER]);
        for s in &mut status {
            *s = sp::Status::ALL[c % 4];
            c /= 4;
        }
        let refunded = std::array::from_fn(|i| if (c >> i) & 1 == 1 { Some(i) } else { None });
        // 品物は全部持つ注文だけ（`spec_impl::representable`。`items` はどの操作でも変わらない）
        let items = [[true; sp::N_ITEM]; sp::N_ORDER];
        out.push(sp::State {
            items,
            status,
            refunded,
        });
    }
    out
}

fn run_checks(bug: Option<Bug>) -> Result<usize, String> {
    BUG_OVERRIDE.with(|c| c.set(Some(bug)));
    let mut n = 0;
    for s in all_states() {
        assert!(s.well_formed());
        for o in 0..sp::N_ORDER {
            for op in Op::ALL {
                let r = std::panic::catch_unwind(|| match op {
                    Op::Pay => sp::check_pay::<Impl>(&s, o),
                    Op::Ship => sp::check_ship::<Impl>(&s, o),
                    Op::Cancel => sp::check_cancel::<Impl>(&s, o),
                    Op::Refund => sp::check_refund::<Impl>(&s, o),
                });
                n += 1;
                if let Err(e) = r {
                    let msg = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    BUG_OVERRIDE.with(|c| c.set(None));
                    return Err(format!("{} {o}: {msg}", op.name()));
                }
            }
        }
    }
    BUG_OVERRIDE.with(|c| c.set(None));
    Ok(n)
}

#[test]
fn harness_checks_pass_for_correct_impl_and_find_every_bug() {
    // 検査の失敗（panic）は結果として受け取るので、メッセージは出さない
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let n = run_checks(None).expect("正しい実装が検査に通りません");
    println!("正しい実装: {n} 件の検査（状態 × 操作 × 注文）がすべて通りました");
    for bug in Bug::ALL {
        let r = run_checks(Some(bug));
        assert!(r.is_err(), "{}: 間違いが見つかりませんでした", bug.name());
        println!("{}: 見つかりました（{}）", bug.name(), r.unwrap_err());
    }
    std::panic::set_hook(prev);
}

#[test]
fn abstraction_roundtrips_on_representable_states() {
    use sp::Concrete;
    for s in all_states() {
        assert!(Impl::representable(&s));
        assert_eq!(Impl::from_abstract(&s).alpha(), s);
    }
    // 自分以外を指す返金は表せない
    let mut s = all_states()[0].clone();
    s.refunded[0] = Some(1);
    assert!(!Impl::representable(&s));
}
