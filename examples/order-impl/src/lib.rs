//! `examples/order.uso`（注文の状態遷移）を、ふつうの Rust のコードとして実装した例。
//!
//! uso800 でこの実装のずれを探す手順は `docs/guide/implementation-testing.md`。
//!
//! - `shop`: 実装本体（`Shop`）。**わざと間違えた版**（`shop::Bug`）に切り替えられる
//! - `trace`: 計装。操作のたびに、実装の状態を uso800 のログ（抽象化関数）に写して残す（`TracedShop`）
//! - `replay`: `uso800 testgen` のケースを実装で再生する
//! - `random`: 種を固定した、ランダムな操作の列（差分テスト用）
//! - `spec_order`: `uso800 export kani examples/order.uso` が作った、仕様の述語と Kani のハーネス（生成。編集しない）
//! - `spec_impl`: 人が書く部分。抽象化関数と、実装の操作を呼ぶ `apply`（`spec_order::Concrete` の実装）。手引きは docs/guide/implementation-testing.md
//!
//! 実装（`shop`）は uso800 に依存しない。依存するのは「ログを JSON で書く」`trace` だけ。

pub mod random;
pub mod replay;
pub mod shop;
#[rustfmt::skip]
pub mod spec_order;
pub mod spec_impl;
pub mod trace;
