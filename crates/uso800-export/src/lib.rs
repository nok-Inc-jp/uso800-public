//! uso800 の仕様（`Model`）から、実装の検証に使うコードを書き出す（Round 29。docs/spec/impl-design.md の 3.1・3.2・3.4）。
//!
//! - `export_kani`: 抽象の状態の型・各 `action` のガード（`guard_X`）と 1 回の遷移（`step_X`）・invariant・Kani のハーネス（Rust）
//! - `export_ts`: 同じ中身の TypeScript（実行できる仕様）と、過去の演算子の監視器、ログの検査、fast-check の雛形
//!
//! 対象の断片は `examples/order.uso` と同じ種類（`enum`・根の sig・`one`/`lone`/`some`/`set` のフィールド・引数つきの `action`・
//! `invariant`・`init`、`all`・`some`・`no`・`in`・`=`・`!=`・`+`・`-`・`&`・`.`・`'`・`and`/`or`/`not`/`implies`・`if`）。
//! 推移閉包・濃度・整数・文字列・列・未来の演算子などは、書き出せない形の診断（E11xx）を出す。
//! 意味は docs/manual/03-language.md の 3.10.1（フレーム）と、`crates/uso800-core/src/model.rs` の `ActionDef` と同じ。
#![forbid(unsafe_code)]

mod expr;
mod layout;
mod lower;
mod prepare;
mod rust;
mod ts;

use sha2::{Digest, Sha256};
use uso800_core::model::{Model, ScopeSpec};
use uso800_syntax::{Diagnostic, Span};

pub use rust::RustOptions;

/// 診断コード（書き出し。帯 `E11xx`）。
pub mod codes {
    /// 書き出せない宣言・式（推移閉包・整数・`var sig`・継承など）。
    pub const UNSUPPORTED: &str = "E1101";
    /// 宇宙の原子が多すぎる（Rust は 64、TypeScript は 30 まで）。`--scope` で数を減らす。
    pub const TOO_BIG: &str = "E1102";
    /// 警告: その `invariant`・`assert` は書き出さなかった（1 状態の式でない・未来の演算子・書き出せない形）。
    pub const SKIPPED: &str = "E1103";
}

pub struct Options {
    /// 数を決めるスコープ（`for N`・`N Sig`）。
    pub scope: ScopeSpec,
    /// 結果のコメントに書く、スコープの説明（`3 Order, 2 Item`）。空なら自動で作る。
    pub scope_note: Option<String>,
}

pub struct Export {
    pub text: String,
    pub warnings: Vec<Diagnostic>,
    /// 書き出した `action` の名前。
    pub actions: Vec<String>,
}

/// 生成物の先頭に書くメタ情報。
pub struct Header {
    pub command: String,
    pub source: String,
    pub sha: String,
    pub scope_text: String,
}

fn header(
    command: &str,
    source_name: &str,
    source: &str,
    p: &prepare::Prepared,
    o: &Options,
) -> Header {
    let sha: String = Sha256::digest(source.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let scope_text = o.scope_note.clone().unwrap_or_else(|| {
        let parts: Vec<String> = p
            .lay
            .atoms
            .iter()
            .map(|a| {
                if a.is_enum() {
                    format!("{} {} 値", a.name, a.count)
                } else {
                    format!("{} {} 個", a.name, a.count)
                }
            })
            .collect();
        parts.join("・")
    });
    let scope_text = format!("{scope_text}（有界。原子の数はちょうどこの数）");
    Header {
        command: command.to_string(),
        source: source_name.to_string(),
        sha,
        scope_text,
    }
}

/// Kani のハーネスつきの Rust を書き出す。
pub fn export_kani(
    model: &Model,
    source_name: &str,
    source: &str,
    opts: &Options,
    rust: &RustOptions,
) -> Result<Export, Vec<Diagnostic>> {
    let p = prepare::prepare(model, &opts.scope, layout::MAX_ATOMS_RUST, "Rust", false)?;
    let h = header(
        &format!("uso800 export kani {source_name}"),
        source_name,
        source,
        &p,
        opts,
    );
    let text = rust::emit(model, &p, &h, rust);
    Ok(Export {
        text,
        warnings: p.warnings.clone(),
        actions: p.actions.iter().map(|a| a.name.clone()).collect(),
    })
}

pub struct TsExport {
    pub model: Export,
    /// fast-check の雛形（`pbt_import` を渡したときだけ）。
    pub pbt: Option<String>,
}

/// TypeScript の実行できる仕様を書き出す。`pbt_import` を渡すと、fast-check の仕様ベースのテストの雛形も作る
/// （実行できる仕様を読み込む道。例 `./order.model.ts`）。
pub fn export_ts(
    model: &Model,
    source_name: &str,
    source: &str,
    opts: &Options,
    pbt_import: Option<&str>,
) -> Result<TsExport, Vec<Diagnostic>> {
    let p = prepare::prepare(model, &opts.scope, layout::MAX_ATOMS_TS, "TypeScript", true)?;
    let h = header(
        &format!("uso800 export ts {source_name}"),
        source_name,
        source,
        &p,
        opts,
    );
    let text = ts::emit(model, &p, &h);
    let pbt = pbt_import.map(|imp| ts::emit_pbt(&p, &h, imp));
    Ok(TsExport {
        model: Export {
            text,
            warnings: p.warnings.clone(),
            actions: p.actions.iter().map(|a| a.name.clone()).collect(),
        },
        pbt,
    })
}

/// 診断を 1 つ作る（CLI が使う）。
pub fn usage_error(msg: &str) -> Diagnostic {
    Diagnostic::error(
        codes::UNSUPPORTED,
        Span::default(),
        msg.to_string(),
        msg.to_string(),
    )
}
