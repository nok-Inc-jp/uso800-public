//! 種を固定した、ランダムな操作の列。依存を増やさないよう、自前の小さな乱数（splitmix64）を使う。
//!
//! 差分テスト（Cedar の DRT と同じ考え方）の入力: 実装にランダムな操作を投げ、実装が受け入れた操作の列と状態を
//! ログに残して、uso800（`uso800 trace`）に「仕様で許される動きか」を判定させる。

use crate::shop::{Bug, Op};
use crate::trace::TracedShop;

/// splitmix64。同じ種なら同じ列（環境によらない）。
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `0..n` の一様な値（`n >= 1`）。
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

/// 種から決まるランダムな 1 回の実行。注文は 1〜3 件、品物は 1〜2 個（注文ごとに 1 個以上）。
/// `attempts` 回、ランダムな操作（`pay`・`ship`・`cancel`・`refund` と注文）を実装に投げる。
/// 実装が受け入れた操作だけがログに残り、拒まれた操作は `rejected()` に残る。
pub fn random_run(seed: u64, bug: Option<Bug>, attempts: usize) -> TracedShop {
    let mut rng = Rng::new(seed);
    let n_orders = 1 + rng.below(3);
    let n_items = 1 + rng.below(2);
    let items: Vec<Vec<usize>> = (0..n_orders)
        .map(|_| {
            let mask = 1 + rng.below((1 << n_items) - 1);
            (0..n_items).filter(|k| mask >> k & 1 == 1).collect()
        })
        .collect();
    let mut t = TracedShop::new(items, n_items, bug);
    for _ in 0..attempts {
        let op = Op::ALL[rng.below(Op::ALL.len())];
        let order = rng.below(n_orders);
        let _ = t.call(op, order);
    }
    t
}
