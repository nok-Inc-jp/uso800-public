//! 深い式を扱う処理を、大きなスタックのスレッドで動かす（bugs.md の B22）。
//!
//! 構文解析は左結合の鎖（`a + b + …`）を `MAX_CHAIN`（1000）まで受け付けるので、そのあとの型検査・翻訳・評価の
//! 再帰も同じ深さになる。既定のスレッド（テストや tokio の `spawn_blocking` は 2 MiB）では、デバッグのビルドで
//! 230 段ほどの鎖でもスタックがあふれていた。スタックは使った分だけ確保されるので、大きく取っても普段は困らない。

/// 深い式の処理に使うスタックの大きさ（256 MiB）。
pub const BIG_STACK: usize = 256 * 1024 * 1024;

/// `f` を、[`BIG_STACK`] のスタックを持つスレッドで動かして、結果を返す。`f` の panic は呼び出し側にそのまま伝える。
pub fn with_big_stack<T, F>(f: F) -> T
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    std::thread::scope(|s| {
        let h = std::thread::Builder::new()
            .name("uso800-big-stack".into())
            .stack_size(BIG_STACK)
            .spawn_scoped(s, f)
            .expect("スレッドを作れませんでした");
        match h.join() {
            Ok(v) => v,
            Err(e) => std::panic::resume_unwind(e),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depth(n: u32) -> u32 {
        // 1 段ごとにスタックを 512 バイトほど使う再帰（black_box で最適化に消されないようにする）
        let pad = std::hint::black_box([n as u8; 512]);
        if n == 0 {
            0
        } else {
            depth(n - 1) + u32::from(pad[0] == 0 && n > 255)
        }
    }

    #[test]
    fn deep_recursion_runs_on_the_big_stack() {
        // 既定の 2 MiB では足りない深さ（512 バイト × 20000 段 ≒ 10 MiB）
        // [n as u8] が 0 になるのは n が 256 の倍数のとき（256 以上）。20000 までに 78 回
        assert_eq!(with_big_stack(|| depth(20_000)), 78);
    }

    #[test]
    fn panic_is_propagated() {
        let r = std::panic::catch_unwind(|| with_big_stack(|| panic!("boom")));
        assert!(r.is_err());
    }
}
