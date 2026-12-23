//! uso800 の MCP サーバー（rmcp、stdio）。
//!
//! ツールは `list_commands`・`parse`・`check`・`explain`・`eval`・`test`・`diff_spec`（docs/spec/mcp-cli.md の 2 章）と、
//! 実装とのずれを探す `trace_check`・`testgen`（docs/spec/conformance.md）、Lean 4 への書き出し `lean_export`（docs/spec/lean4.md。Round 15）。
//! サーバーの中で LLM は呼ばない。文言は常に真面目（遊び心は CLI だけ）。
//!
//! - `engine` … ツールの中身（rmcp に依存しない同期の関数。テストしやすい）
//! - `server` … rmcp への接続（ツールの名前・説明・スキーマ）
//! - `spec`・`limits`・`store`・`diff`・`schema`・`cheatsheet` … 部品
#![forbid(unsafe_code)]

pub mod cheatsheet;
pub mod diff;
pub mod engine;
pub mod formalize;
pub mod limits;
pub mod schema;
pub mod server;
pub mod spec;
pub mod store;

use rmcp::ServiceExt;

/// ツールの中身は uso800-core のものを使う。
pub use uso800_core as core;

pub use engine::Engine;
pub use server::UsoServer;

/// サーバーを動かせなかったときのエラー。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServeError(pub String);

impl std::fmt::Display for ServeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MCP サーバーを動かせません: {}", self.0)
    }
}

impl std::error::Error for ServeError {}

/// 任意の入出力（テストでは `tokio::io::duplex`）の上でサーバーを動かし、相手が閉じるまで待つ。
pub async fn serve_io<R, W>(reader: R, writer: W) -> Result<(), ServeError>
where
    R: tokio::io::AsyncRead + Send + Unpin + 'static,
    W: tokio::io::AsyncWrite + Send + Unpin + 'static,
{
    let running = UsoServer::new()
        .serve((reader, writer))
        .await
        .map_err(|e| ServeError(e.to_string()))?;
    running
        .waiting()
        .await
        .map(|_| ())
        .map_err(|e| ServeError(e.to_string()))
}

/// 標準入出力（stdio）で MCP サーバーを起動し、クライアントが閉じるまで待つ。
/// 標準出力は MCP のメッセージ専用（ログなどは標準エラーへ）。
pub fn serve_stdio() -> Result<(), ServeError> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| ServeError(e.to_string()))?;
    rt.block_on(async {
        let running = UsoServer::new()
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| ServeError(e.to_string()))?;
        running
            .waiting()
            .await
            .map(|_| ())
            .map_err(|e| ServeError(e.to_string()))
    })
}
