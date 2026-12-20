//! uso800 の字句・構文解析、AST、診断（diagnostics）。
//!
//! 入出力（ファイルなど）には触れない純粋なライブラリ。WASM にもそのまま載せる。
#![forbid(unsafe_code)]

pub mod ast;
pub mod diag;
pub mod lexer;
pub mod parser;
mod sexp;
pub mod span;
pub mod token;

pub use diag::{Diagnostic, DiagnosticJson, Fix, Severity, codes};
pub use parser::{
    Parsed, ParsedExpr, ParsedObjective, parse, parse_expression, parse_objective_text,
};
pub use span::{LineIndex, Span};
