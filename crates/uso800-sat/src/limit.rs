//! 求解の時間の上限（任意。既定は上限なし。Round 24）。
//!
//! 上限は **スレッドごと**（thread-local）に持つ。プロセス全体の値にすると、テストの並列実行や、
//! MCP サーバーが別のスレッドで同時に動かす複数のリクエストの上限が、互いに混ざるため。
//! MCP は `spawn_blocking` のスレッドで解くので、その中（解く処理の直前）で [`set_time_limit`] を呼ぶ。
//!
//! 上限がないとき、バックエンドはなにも仕掛けない（`Instant::now()` も呼ばない。WASM では `now()` が panic する）。
//! 上限があるときだけ、バックエンドの `solve` が停止の判定を差し込む。

use std::cell::Cell;
use std::time::{Duration, Instant};

thread_local! {
    static LIMIT: Cell<Option<(Instant, f64)>> = const { Cell::new(None) };
    /// 期限が切れて、求解が中断された（`solve` が `Unknown` を返した）ことがあるか（Round 25）。
    /// `set_time_limit`・`restart_time_limit` で下ろす。探索（`--next`・explore・enumeration）が
    /// 「尽きた」のか「時間切れで止まった」のかを区別するために使う。
    static HIT: Cell<bool> = const { Cell::new(false) };
    /// 反例・例を見つけたあとの後処理（自己検査・証人・部分式の値）が、期限に達して省かれたか（Round 44。O3）。
    static POST_HIT: Cell<bool> = const { Cell::new(false) };
    /// 1 回の求解（`solve`）で許す衝突の数の上限（Round 45。決定的な上限。時間と違い、機械の速さで結果が変わらない）。
    static CONFLICT_LIMIT: Cell<Option<u64>> = const { Cell::new(None) };
}

/// `set_conflict_limit` が返す番兵。落とすと、前の上限（なければ上限なし）に戻る。
pub struct ConflictLimitGuard {
    prev: Option<u64>,
}

impl Drop for ConflictLimitGuard {
    fn drop(&mut self) {
        CONFLICT_LIMIT.with(|l| l.set(self.prev));
    }
}

/// このスレッドの SAT の求解 1 回ごとに、衝突の数の上限をつける（`None` なら上限なし）。
/// 上限に達すると `solve` は `Unknown` を返す。時間の上限と違って、同じ入力なら必ず同じところで止まる
/// （警告 E0333 の確認の求解のように、結果が機械の速さで変わってはいけないところに使う）。
#[must_use = "番兵を落とすと上限が元に戻る"]
pub fn set_conflict_limit(max_conflicts: Option<u64>) -> ConflictLimitGuard {
    let prev = CONFLICT_LIMIT.with(|l| l.replace(max_conflicts));
    ConflictLimitGuard { prev }
}

/// このスレッドの、いまの衝突の数の上限（なければ `None`）。
pub fn active_conflict_limit() -> Option<u64> {
    CONFLICT_LIMIT.with(|l| l.get())
}

/// `set_time_limit` が返す番兵。落とすと、前の上限（なければ上限なし）に戻る。
pub struct TimeLimitGuard {
    prev: Option<(Instant, f64)>,
}

impl Drop for TimeLimitGuard {
    fn drop(&mut self) {
        LIMIT.with(|l| l.set(self.prev));
    }
}

/// このスレッドの SAT の求解に、いまから `secs` 秒の上限をつける。`None` なら上限なし
/// （外側の上限があっても外す。このとき `Instant::now()` は呼ばない）。
/// 返した番兵を落とすと元に戻る。
#[must_use = "番兵を落とすと上限が元に戻る"]
pub fn set_time_limit(secs: Option<f64>) -> TimeLimitGuard {
    let new = secs.map(|s| {
        let d = Duration::try_from_secs_f64(s).unwrap_or(Duration::from_secs(u32::MAX as u64));
        let now = Instant::now();
        (now.checked_add(d).unwrap_or(now), s)
    });
    let prev = LIMIT.with(|l| l.replace(new));
    HIT.with(|h| h.set(false));
    POST_HIT.with(|h| h.set(false));
    TimeLimitGuard { prev }
}

/// 上限があるとき、期限を「いまから同じ秒数」に数え直す（コマンドごと・テストごとに新しい期限にするため）。
/// 上限がなければなにもしない（`Instant::now()` も呼ばない）。
pub fn restart_time_limit() {
    HIT.with(|h| h.set(false));
    POST_HIT.with(|h| h.set(false));
    LIMIT.with(|l| {
        if let Some((_, s)) = l.get() {
            let d = Duration::try_from_secs_f64(s).unwrap_or(Duration::from_secs(u32::MAX as u64));
            let now = Instant::now();
            l.set(Some((now.checked_add(d).unwrap_or(now), s)));
        }
    });
}

/// このスレッドの、いまの期限（なければ `None`）。
pub fn active_deadline() -> Option<Instant> {
    LIMIT.with(|l| l.get()).map(|(d, _)| d)
}

/// このスレッドで設定されている上限の秒数（診断の文面用。なければ `None`）。
pub fn time_limit_secs() -> Option<f64> {
    LIMIT.with(|l| l.get()).map(|(_, s)| s)
}

/// このスレッドで、いまの上限の期限が切れて求解が中断されたか（`set_time_limit`・`restart_time_limit` からの間）。
/// 上限がなければ常に `false`。
pub fn time_limit_hit() -> bool {
    HIT.with(|h| h.get())
}

/// 後処理が期限に達して、省かれた部分があることを覚える（Round 44）。
pub fn note_post_timeout() {
    POST_HIT.with(|h| h.set(true));
}

/// このスレッドで、後処理が期限に達して省かれた部分があるか（`set_time_limit`・`restart_time_limit` からの間）。
pub fn post_timeout_hit() -> bool {
    POST_HIT.with(|h| h.get())
}

/// 期限の判定。ソルバーの停止フックから呼ぶ。`Instant::now()` は一定回数に 1 回だけ。
/// BatSat の停止フックが `Fn` なので、内部の状態は `Cell` で持つ。
pub struct Stopper {
    deadline: Instant,
    calls: Cell<u32>,
    expired: Cell<bool>,
}

impl Stopper {
    pub fn new(deadline: Instant) -> Stopper {
        Stopper {
            deadline,
            calls: Cell::new(0),
            expired: Cell::new(false),
        }
    }

    pub fn should_stop(&self) -> bool {
        if self.expired.get() {
            return true;
        }
        let n = self.calls.get().wrapping_add(1);
        self.calls.set(n);
        if n % 64 == 1 && Instant::now() >= self.deadline {
            self.expired.set(true);
            HIT.with(|h| h.set(true));
        }
        self.expired.get()
    }
}
