//! 生成: uso800 export kani examples/order.uso（編集しない。仕様を変えたら作り直す）
//!
//! 仕様: examples/order.uso（sha256 33107b20d74f1314ee59fc421cad396d2326b4dd0827a9e0d2bc3a7aa0589d12）
//! スコープ: Status 4 値・Item 1 個・Order 2 個（有界。原子の数はちょうどこの数）
//!
//! 人が書くのは、`Concrete` の実装（抽象化関数 `alpha` と、実装の操作を呼ぶ `apply_*`）だけです。
//! Kani の実行（`cargo kani`）は利用者がします。結果は「この数の原子・この unwind まで、全部の入力で」成り立つことを言います。
//! `cfg(kani)` を使うので、使う crate の Cargo.toml に `[lints.rust] unexpected_cfgs = { level = "warn", check-cfg = ['cfg(kani)'] }` を足してください。
#![allow(dead_code, unused_variables, unused_parens, unused_mut, non_snake_case, clippy::all)]

/// 集合: 宇宙の原子のビット列。
pub type Set = u64;
/// enum `Status` の原子の数と、宇宙での最初の番号。
pub const N_STATUS: usize = 4;
pub const OFF_STATUS: usize = 0;
/// sig `Item` の原子の数と、宇宙での最初の番号。
pub const N_ITEM: usize = 1;
pub const OFF_ITEM: usize = 4;
/// sig `Order` の原子の数と、宇宙での最初の番号。
pub const N_ORDER: usize = 2;
pub const OFF_ORDER: usize = 5;
/// 宇宙の原子の数。
pub const UNIV_SIZE: usize = 7;
pub const UNIV: Set = 0x7f;
pub const ALL_STATUS: Set = 0xf;
pub const ALL_ITEM: Set = 0x10;
pub const ALL_ORDER: Set = 0x60;

pub const fn bit(i: usize) -> Set {
    1u64 << i
}

/// 集合の原子を 1 つずつ（1 つの原子の集合として）取り出す。
pub fn atoms(m: Set) -> impl Iterator<Item = Set> {
    (0..UNIV_SIZE).filter(move |i| (m >> i) & 1 == 1).map(|i| 1u64 << i)
}

pub fn is_lone(a: Set) -> bool {
    a & a.wrapping_sub(1) == 0
}

pub fn is_one(a: Set) -> bool {
    a != 0 && is_lone(a)
}

/// `enum Status`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Status {
    Unpaid,
    Paid,
    Shipped,
    Cancelled,
}

impl Status {
    pub const ALL: [Status; 4] = [Status::Unpaid, Status::Paid, Status::Shipped, Status::Cancelled];
    /// 仕様での値の名前（ログに書く名前）。
    pub fn name(self) -> &'static str {
        match self {
            Status::Unpaid => "Unpaid",
            Status::Paid => "Paid",
            Status::Shipped => "Shipped",
            Status::Cancelled => "Cancelled",
        }
    }
}

/// 抽象の状態: 仕様のフィールドの値（持ち主の原子の番号順）。
/// `var` でないフィールドも持つ（どの操作でも変わらない）。
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct State {
    /// `Order.items`: some Item
    pub items: [[bool; N_ITEM]; N_ORDER],
    /// `Order.status`: var one Status
    pub status: [Status; N_ORDER],
    /// `Order.refunded`: var lone Order
    pub refunded: [Option<usize>; N_ORDER],
}

impl State {
    pub fn row_items(&self, i: usize) -> Set {
        let mut r = 0; for k in 0..N_ITEM { if self.items[i][k] { r |= bit(OFF_ITEM + k); } } r
    }

    pub fn row_status(&self, i: usize) -> Set {
        bit(OFF_STATUS + self.status[i] as usize)
    }

    pub fn row_refunded(&self, i: usize) -> Set {
        match self.refunded[i] { Some(v) => bit(OFF_ORDER + v), None => 0 }
    }

    /// 状態として成り立つか（原子の番号が上限未満・`some` フィールドが空でない）。
    pub fn well_formed(&self) -> bool {
        self.items.iter().all(|r| r.iter().any(|&b| b))
            && self.refunded.iter().all(|v| v.is_none_or(|x| x < N_ORDER))
    }
}

// ---- フィールドの結合 `x.f`（x は原子の集合）----

pub fn join_items(s: &State, x: Set) -> Set {
    let mut r = 0;
    for i in 0..N_ORDER {
        if (x >> (OFF_ORDER + i)) & 1 == 1 {
            r |= s.row_items(i);
        }
    }
    r
}

pub fn join_status(s: &State, x: Set) -> Set {
    let mut r = 0;
    for i in 0..N_ORDER {
        if (x >> (OFF_ORDER + i)) & 1 == 1 {
            r |= s.row_status(i);
        }
    }
    r
}

pub fn join_refunded(s: &State, x: Set) -> Set {
    let mut r = 0;
    for i in 0..N_ORDER {
        if (x >> (OFF_ORDER + i)) & 1 == 1 {
            r |= s.row_refunded(i);
        }
    }
    r
}

// ---- init・invariant（1 つの状態の式）----

/// 仕様の `init`。
pub fn init(c: &State) -> bool {
    let n = c;
    atoms(ALL_ORDER).all(|o_4| ((join_status(c, o_4) == bit(OFF_STATUS + Status::Unpaid as usize)) && (join_refunded(c, o_4) == 0)))
}

/// 仕様のすべての `invariant`。
pub fn invariants(c: &State) -> bool {
    true
}

// ---- action: ガードと 1 回の遷移（効果 + フレーム）----

/// `action pay` のガード（実行できる条件）。
pub fn guard_pay(c: &State, o: usize) -> bool {
    let n = c;
    let o_0 = bit(OFF_ORDER + o);
    (join_status(c, o_0) == bit(OFF_STATUS + Status::Unpaid as usize))
}

/// `action pay` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。
pub fn step_pay(c: &State, n: &State, o: usize) -> bool {
    let o_0 = bit(OFF_ORDER + o);
    ((join_status(c, o_0) == bit(OFF_STATUS + Status::Unpaid as usize)) && (join_status(n, o_0) == bit(OFF_STATUS + Status::Paid as usize)))
        && (0..N_ORDER).all(|i| (o_0) & bit(OFF_ORDER + i) != 0 || c.row_status(i) == n.row_status(i))
        && (0..N_ORDER).all(|i| c.row_refunded(i) == n.row_refunded(i))
        && (0..N_ORDER).all(|i| c.row_items(i) == n.row_items(i))
}

/// `action ship` のガード（実行できる条件）。
pub fn guard_ship(c: &State, o: usize) -> bool {
    let n = c;
    let o_1 = bit(OFF_ORDER + o);
    (join_status(c, o_1) == bit(OFF_STATUS + Status::Paid as usize))
}

/// `action ship` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。
pub fn step_ship(c: &State, n: &State, o: usize) -> bool {
    let o_1 = bit(OFF_ORDER + o);
    ((join_status(c, o_1) == bit(OFF_STATUS + Status::Paid as usize)) && (join_status(n, o_1) == bit(OFF_STATUS + Status::Shipped as usize)))
        && (0..N_ORDER).all(|i| (o_1) & bit(OFF_ORDER + i) != 0 || c.row_status(i) == n.row_status(i))
        && (0..N_ORDER).all(|i| c.row_refunded(i) == n.row_refunded(i))
        && (0..N_ORDER).all(|i| c.row_items(i) == n.row_items(i))
}

/// `action cancel` のガード（実行できる条件）。
pub fn guard_cancel(c: &State, o: usize) -> bool {
    let n = c;
    let o_2 = bit(OFF_ORDER + o);
    ((join_status(c, o_2) & !(bit(OFF_STATUS + Status::Unpaid as usize) | bit(OFF_STATUS + Status::Paid as usize))) == 0)
}

/// `action cancel` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。
pub fn step_cancel(c: &State, n: &State, o: usize) -> bool {
    let o_2 = bit(OFF_ORDER + o);
    (((join_status(c, o_2) & !(bit(OFF_STATUS + Status::Unpaid as usize) | bit(OFF_STATUS + Status::Paid as usize))) == 0) && (join_status(n, o_2) == bit(OFF_STATUS + Status::Cancelled as usize)))
        && (0..N_ORDER).all(|i| (o_2) & bit(OFF_ORDER + i) != 0 || c.row_status(i) == n.row_status(i))
        && (0..N_ORDER).all(|i| c.row_refunded(i) == n.row_refunded(i))
        && (0..N_ORDER).all(|i| c.row_items(i) == n.row_items(i))
}

/// `action refund` のガード（実行できる条件）。
pub fn guard_refund(c: &State, o: usize) -> bool {
    let n = c;
    let o_3 = bit(OFF_ORDER + o);
    (join_status(c, o_3) == bit(OFF_STATUS + Status::Cancelled as usize))
        && (join_refunded(c, o_3) == 0)
}

/// `action refund` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。
pub fn step_refund(c: &State, n: &State, o: usize) -> bool {
    let o_3 = bit(OFF_ORDER + o);
    ((join_status(c, o_3) == bit(OFF_STATUS + Status::Cancelled as usize)) && (join_refunded(c, o_3) == 0) && (join_refunded(n, o_3) == o_3))
        && (0..N_ORDER).all(|i| c.row_status(i) == n.row_status(i))
        && (0..N_ORDER).all(|i| (o_3) & bit(OFF_ORDER + i) != 0 || c.row_refunded(i) == n.row_refunded(i))
        && (0..N_ORDER).all(|i| c.row_items(i) == n.row_items(i))
}

// ---- 実装との突き合わせ ----

/// 人が書く部分: 実装の状態と、抽象化関数・操作。
pub trait Concrete: Sized {
    /// 抽象の状態を表す実装の状態を作る（`alpha` の逆向き。`alpha(from_abstract(s)) == s` になること）。
    fn from_abstract(s: &State) -> Self;
    /// **抽象化関数**: 実装の状態を、仕様の状態に写す。
    fn alpha(&self) -> State;
    /// 実装の型が表せる抽象の状態か（既定はすべて）。仕様は許すが実装の型には入らない状態（`lone` を `bool` で持つ、など）を外す。
    /// Kani の前提（`kani::assume`）に入る。
    fn representable(s: &State) -> bool {
        true
    }
    /// 操作 `pay`。受け入れたら `true`、拒んだら `false`（拒んだとき実装の状態は変わらないこと）。
    fn apply_pay(&mut self, o: usize) -> bool;
    /// 操作 `ship`。受け入れたら `true`、拒んだら `false`（拒んだとき実装の状態は変わらないこと）。
    fn apply_ship(&mut self, o: usize) -> bool;
    /// 操作 `cancel`。受け入れたら `true`、拒んだら `false`（拒んだとき実装の状態は変わらないこと）。
    fn apply_cancel(&mut self, o: usize) -> bool;
    /// 操作 `refund`。受け入れたら `true`、拒んだら `false`（拒んだとき実装の状態は変わらないこと）。
    fn apply_refund(&mut self, o: usize) -> bool;
}

/// 操作 `pay` の検査: 任意の状態 `s`・引数で、成功 ⇔ ガード、成功なら `step_pay`、失敗なら状態は変わらない。
pub fn check_pay<C: Concrete>(s: &State, o: usize) {
    let mut c = C::from_abstract(s);
    assert!(c.alpha() == *s, "抽象化関数: alpha(from_abstract(s)) が s と違う");
    let ok = c.apply_pay(o);
    let post = c.alpha();
    assert!(ok == guard_pay(s, o), "成功 ⇔ ガード が破れた");
    if ok {
        assert!(step_pay(s, &post, o), "成功したのに、仕様の 1 回の遷移（効果とフレーム）と違う");
    } else {
        assert!(post == *s, "拒んだのに、状態が変わった");
    }
}

/// 操作 `ship` の検査: 任意の状態 `s`・引数で、成功 ⇔ ガード、成功なら `step_ship`、失敗なら状態は変わらない。
pub fn check_ship<C: Concrete>(s: &State, o: usize) {
    let mut c = C::from_abstract(s);
    assert!(c.alpha() == *s, "抽象化関数: alpha(from_abstract(s)) が s と違う");
    let ok = c.apply_ship(o);
    let post = c.alpha();
    assert!(ok == guard_ship(s, o), "成功 ⇔ ガード が破れた");
    if ok {
        assert!(step_ship(s, &post, o), "成功したのに、仕様の 1 回の遷移（効果とフレーム）と違う");
    } else {
        assert!(post == *s, "拒んだのに、状態が変わった");
    }
}

/// 操作 `cancel` の検査: 任意の状態 `s`・引数で、成功 ⇔ ガード、成功なら `step_cancel`、失敗なら状態は変わらない。
pub fn check_cancel<C: Concrete>(s: &State, o: usize) {
    let mut c = C::from_abstract(s);
    assert!(c.alpha() == *s, "抽象化関数: alpha(from_abstract(s)) が s と違う");
    let ok = c.apply_cancel(o);
    let post = c.alpha();
    assert!(ok == guard_cancel(s, o), "成功 ⇔ ガード が破れた");
    if ok {
        assert!(step_cancel(s, &post, o), "成功したのに、仕様の 1 回の遷移（効果とフレーム）と違う");
    } else {
        assert!(post == *s, "拒んだのに、状態が変わった");
    }
}

/// 操作 `refund` の検査: 任意の状態 `s`・引数で、成功 ⇔ ガード、成功なら `step_refund`、失敗なら状態は変わらない。
pub fn check_refund<C: Concrete>(s: &State, o: usize) {
    let mut c = C::from_abstract(s);
    assert!(c.alpha() == *s, "抽象化関数: alpha(from_abstract(s)) が s と違う");
    let ok = c.apply_refund(o);
    let post = c.alpha();
    assert!(ok == guard_refund(s, o), "成功 ⇔ ガード が破れた");
    if ok {
        assert!(step_refund(s, &post, o), "成功したのに、仕様の 1 回の遷移（効果とフレーム）と違う");
    } else {
        assert!(post == *s, "拒んだのに、状態が変わった");
    }
}

// ---- Kani のハーネス（`cargo kani`）----
//
// 検査するスコープ: Status 4 値・Item 1 個・Order 2 個（有界。原子の数はちょうどこの数）。unwind 4。
// 状態は任意（`State` の全部）。ただし `well_formed` と仕様の `invariant` を満たすものだけ（`kani::assume`）。
// このスコープの外（もっと多い原子・長い列）で破れる間違いは見つけません。
#[cfg(kani)]
mod proofs {
    use super::*;
    type Impl = crate::spec_impl::Impl;

    /// 操作 `pay`。
    #[kani::proof]
    #[kani::unwind(4)]
    fn proof_pay() {
        let s: State = kani::any();
        kani::assume(s.well_formed());
        kani::assume(Impl::representable(&s));
        let o: usize = kani::any();
        kani::assume(o < N_ORDER);
        check_pay::<Impl>(&s, o);
    }

    /// 操作 `ship`。
    #[kani::proof]
    #[kani::unwind(4)]
    fn proof_ship() {
        let s: State = kani::any();
        kani::assume(s.well_formed());
        kani::assume(Impl::representable(&s));
        let o: usize = kani::any();
        kani::assume(o < N_ORDER);
        check_ship::<Impl>(&s, o);
    }

    /// 操作 `cancel`。
    #[kani::proof]
    #[kani::unwind(4)]
    fn proof_cancel() {
        let s: State = kani::any();
        kani::assume(s.well_formed());
        kani::assume(Impl::representable(&s));
        let o: usize = kani::any();
        kani::assume(o < N_ORDER);
        check_cancel::<Impl>(&s, o);
    }

    /// 操作 `refund`。
    #[kani::proof]
    #[kani::unwind(4)]
    fn proof_refund() {
        let s: State = kani::any();
        kani::assume(s.well_formed());
        kani::assume(Impl::representable(&s));
        let o: usize = kani::any();
        kani::assume(o < N_ORDER);
        check_refund::<Impl>(&s, o);
    }

}
