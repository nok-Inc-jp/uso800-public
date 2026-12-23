//! uso800 のファザー。外部のツールなしで、種を固定して回す（docs/spec/selfcheck.md の 2 章）。
//!
//! - [`rng`] … 決定的な乱数
//! - [`budget`] … 探索の量に上限のある SAT バックエンド（止まることの確認用）
//! - [`corpus`] … 種（`examples/`・`crates/*/tests` の `.uso` と、ログの JSON）
//! - [`mutate`] … `.uso` のテキストの変異（文法を知った変異とバイト列の変異）
//! - [`jsonmut`] … JSON の入力（ログ・ITF・写像・テーマ・MCP の引数）の変異
//! - [`targets`] … `cargo-fuzz`（`fuzz/`）の標的の本体
//! - [`oracle`] … 神託（panic・`internal_error`・診断の範囲・決定性・止まること）
//! - [`reqfuzz`] … 要件ファイル（`X.requirements.md`）の生成器と神託（`req check` の読み取り）
#![forbid(unsafe_code)]

pub mod budget;
pub mod corpus;
pub mod jsonmut;
pub mod mutate;
pub mod oracle;
pub mod reqfuzz;
pub mod rng;
pub mod targets;

/// 無界の検査（`unbounded steps`）の k の上限を、ファザーの側で絞る値（Round 35）。製品の既定（64）は変えない。
/// 活性の無界の検査は、k が状態の数に近づくと 1 回の求解が極端に重くなる（再帰の直径。docs/bugs.md）。
/// 時間でなく k で絞るので、同じ入力に同じ結果になる。`init` が `uso800_core::run::set_default_unbounded_max_k` で入れる（別プロセスの CLI は `--max-k` で絞る）。
pub const FUZZ_UNBOUNDED_MAX_K: usize = 16;

/// 環境変数 `USO800_FUZZ_ITERS`（入力の数）。なければ `default`。
pub fn iters(default: usize) -> usize {
    std::env::var("USO800_FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// 環境変数 `USO800_FUZZ_SAT_BUDGET`（1 回の求解で許す探索の量）を反映する。
pub fn init() {
    // 無界の検査の k の上限（`USO800_FUZZ_MAX_K`。なければ `FUZZ_UNBOUNDED_MAX_K`）。wasm・MCP・oracle の入口に効く
    uso800_core::run::set_default_unbounded_max_k(
        std::env::var("USO800_FUZZ_MAX_K")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(FUZZ_UNBOUNDED_MAX_K),
    );
    if let Some(n) = std::env::var("USO800_FUZZ_SAT_BUDGET")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        budget::set_budget(n);
    }
}

/// 環境変数 `USO800_FUZZ_SEED`（種）。なければ `default`。
pub fn seed(default: u64) -> u64 {
    std::env::var("USO800_FUZZ_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
