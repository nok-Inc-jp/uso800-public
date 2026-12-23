//! 人が書く部分: 実装（`Shop`）を、`uso800 export kani` が作った `spec_order::Concrete` につなぐ。
//!
//! 書くのは次の 3 つだけ（残りは `spec_order.rs` が作る）。
//!
//! - **抽象化関数** `alpha`: 実装の状態 → 仕様の状態（`trace::abstract_state` と同じ立場。こちらは仕様のフィールドの型のまま）
//! - 逆向きの `from_abstract`（仕様の状態を表す実装の状態を作る。`alpha(from_abstract(s)) == s`）と、表せない状態を外す `representable`
//! - `apply_*`: 実装の操作を呼んで、受け入れたか（`Ok`）を返す
//!
//! 使い方: `scripts/kani-order-impl.sh`（Kani）。間違い（`shop::Bug`）は、コンパイル時の環境変数 `ORDER_BUG`
//! （`ORDER_BUG=cancel-shipped cargo kani`）で入れる。ふつうの `cargo test` では、`with_bug` で切り替える（`tests/export_diff.rs`）。

use crate::shop::{Bug, Shop, Status};
use crate::spec_order as sp;

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// コンパイル時に環境変数 `ORDER_BUG` で選ぶ間違い（未設定なら正しい実装）。
pub const BUG: Option<Bug> = match option_env!("ORDER_BUG") {
    None => None,
    Some(s) if str_eq(s, "ship-unpaid") => Some(Bug::ShipUnpaid),
    Some(s) if str_eq(s, "pay-cancelled") => Some(Bug::PayCancelled),
    Some(s) if str_eq(s, "cancel-shipped") => Some(Bug::CancelShipped),
    Some(s) if str_eq(s, "strict-cancel") => Some(Bug::StrictCancel),
    Some(s) if str_eq(s, "refund-rewrites-status") => Some(Bug::RefundRewritesStatus),
    Some(s) if str_eq(s, "cancel-touches-next") => Some(Bug::CancelTouchesNext),
    Some(s) if str_eq(s, "double-refund") => Some(Bug::DoubleRefund),
    Some(_) => panic!("ORDER_BUG が知らない間違いです"),
};

#[cfg(not(kani))]
thread_local! {
    /// テストで間違いを切り替えるための上書き（Kani のときは使わない）。
    pub static BUG_OVERRIDE: std::cell::Cell<Option<Option<Bug>>> = const { std::cell::Cell::new(None) };
}

fn current_bug() -> Option<Bug> {
    #[cfg(not(kani))]
    if let Some(b) = BUG_OVERRIDE.with(|c| c.get()) {
        return b;
    }
    BUG
}

/// 仕様の状態を表す実装。
pub struct Impl {
    pub shop: Shop,
}

fn to_impl(s: sp::Status) -> Status {
    match s {
        sp::Status::Unpaid => Status::Unpaid,
        sp::Status::Paid => Status::Paid,
        sp::Status::Shipped => Status::Shipped,
        sp::Status::Cancelled => Status::Cancelled,
    }
}

fn to_spec(s: Status) -> sp::Status {
    match s {
        Status::Unpaid => sp::Status::Unpaid,
        Status::Paid => sp::Status::Paid,
        Status::Shipped => sp::Status::Shipped,
        Status::Cancelled => sp::Status::Cancelled,
    }
}

impl sp::Concrete for Impl {
    fn from_abstract(s: &sp::State) -> Impl {
        // 品物（`items`）はどの操作でも変わらず、操作の効きにも関わらないので、Kani では「全部の品物を持つ注文」だけを扱う
        // （`representable`）。品物の組み合わせまで任意にすると、可変長の `Vec` が記号的になり、検証がとても遅くなる。
        let items: Vec<Vec<usize>> = (0..sp::N_ORDER)
            .map(|_| (0..sp::N_ITEM).collect())
            .collect();
        let mut status = Vec::new();
        let mut refunded = Vec::new();
        for i in 0..sp::N_ORDER {
            status.push(to_impl(s.status[i]));
            // 仕様の `refunded: lone Order` は、返金済みなら自分自身を指す（実装は bool）
            refunded.push(s.refunded[i].is_some());
        }
        Impl {
            shop: Shop::from_parts(items, status, refunded).with_bug(current_bug()),
        }
    }

    fn alpha(&self) -> sp::State {
        let o = self.shop.orders();
        sp::State {
            items: std::array::from_fn(|i| std::array::from_fn(|k| o[i].items.contains(&k))),
            status: std::array::from_fn(|i| to_spec(o[i].status)),
            refunded: std::array::from_fn(|i| if o[i].refunded { Some(i) } else { None }),
        }
    }

    /// 実装が表せる状態: `refunded` は bool なので、自分以外を指す返金は表せない。品物は全部持つ注文だけ（上の注意）。
    fn representable(s: &sp::State) -> bool {
        s.refunded
            .iter()
            .enumerate()
            .all(|(i, r)| r.is_none_or(|v| v == i))
            && s.items.iter().all(|r| r.iter().all(|&b| b))
    }

    fn apply_pay(&mut self, o: usize) -> bool {
        self.shop.pay(o).is_ok()
    }

    fn apply_ship(&mut self, o: usize) -> bool {
        self.shop.ship(o).is_ok()
    }

    fn apply_cancel(&mut self, o: usize) -> bool {
        self.shop.cancel(o).is_ok()
    }

    fn apply_refund(&mut self, o: usize) -> bool {
        self.shop.refund(o).is_ok()
    }
}
