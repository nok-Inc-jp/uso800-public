//! `uso800 parse <file.uso> [--json] [--plain]`（構文と型のチェック）

use std::process::ExitCode;

use uso800_syntax::{LineIndex, Parsed, Severity};

use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str = "使い方: uso800 parse <file.uso> [--json] [--plain]";

pub fn run(args: &[String]) -> ExitCode {
    let mut file: Option<&str> = None;
    let mut json = false;
    let mut plain = false;
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            "--plain" => plain = true,
            s if s.starts_with("--") => {
                eprintln!("uso800 parse: 知らないオプション {s}\n{USAGE}");
                return ExitCode::from(EXIT_USAGE);
            }
            s => {
                if file.replace(s).is_some() {
                    eprintln!("uso800 parse: ファイルは 1 つだけ指定してください\n{USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                }
            }
        }
    }
    let Some(path) = file else {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    };
    let source = match crate::read_spec("parse", path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    // 構文解析のあと、構文エラーがなければ型検査もする。診断は 1 つの一覧にまとめて同じ形で出す
    let loaded = uso800_core::typeck::load(path, &source);
    let mut parsed = loaded.parsed;
    parsed.diagnostics = loaded.diagnostics;
    if json {
        print_json(&parsed);
    } else {
        print!("{}", render_text(&parsed, plain));
    }
    if parsed.has_errors() {
        ExitCode::from(EXIT_SPEC_ERROR)
    } else {
        ExitCode::SUCCESS
    }
}

/// `--json` の出力。MCP の `parse` ツールの出力と同じ形。
/// `json!` の値（キーが辞書順に並ぶ）ではなく構造体にして、仕様の順にキーを並べる。
#[derive(serde::Serialize)]
struct ParseOutput {
    schema_version: &'static str,
    ok: bool,
    diagnostics: Vec<uso800_syntax::DiagnosticJson>,
}

pub fn print_json(parsed: &Parsed) {
    let v = ParseOutput {
        schema_version: "0.1",
        ok: !parsed.has_errors(),
        diagnostics: parsed.diagnostics_json(),
    };
    match serde_json::to_string_pretty(&v) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("uso800 parse: JSON にできません: {e}"),
    }
}

/// 表示上の幅（全角は 2）。キャレットの位置合わせに使う。
pub fn display_width(c: char) -> usize {
    let u = c as u32;
    let wide = matches!(u,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6);
    if wide { 2 } else { 1 }
}

/// 該当行の下に付ける `^^^`。範囲が複数行にまたがるときは最初の行の終わりまで。
fn caret_line(index: &LineIndex, span: uso800_syntax::Span) -> (usize, String, String) {
    let r = index.resolve(span);
    let text = index.line_text(r.line);
    let chars: Vec<char> = text.chars().collect();
    let first = r.col - 1;
    let last = if r.end_line == r.line {
        r.end_col - 1
    } else {
        chars.len().saturating_sub(1)
    };
    let pad: usize = chars.iter().take(first).map(|&c| display_width(c)).sum();
    let carets: usize = if first >= chars.len() {
        1
    } else {
        chars[first..=last.min(chars.len() - 1).max(first)]
            .iter()
            .map(|&c| display_width(c))
            .sum::<usize>()
            .max(1)
    };
    (
        r.line,
        text.to_string(),
        format!("{}{}", " ".repeat(pad), "^".repeat(carets)),
    )
}

pub fn render_text(parsed: &Parsed, plain: bool) -> String {
    let index = &parsed.line_index;
    let errors = parsed.diagnostics.iter().filter(|d| d.is_error()).count();
    let mut out = String::new();
    if errors > 0 {
        if plain {
            out.push_str(&format!("エラー: {errors} 件\n"));
        } else {
            out.push_str(&format!("仕様が読めません（{errors} か所）\n"));
        }
    }
    for d in &parsed.diagnostics {
        let r = index.resolve(d.span);
        out.push_str(&format!(
            "{}:{}:{}: {}[{}]: {}\n",
            parsed.file_name,
            r.line,
            r.col,
            match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Info => "info",
            },
            d.code,
            d.message
        ));
        let (line, text, carets) = caret_line(index, d.span);
        let gutter = line.to_string().len();
        out.push_str(&format!("{:>gutter$} | {text}\n", line));
        out.push_str(&format!("{:>gutter$} | {carets}\n", ""));
        if let Some(fix) = &d.fix {
            out.push_str(&format!("{:>gutter$} = 修正案: {}\n", "", fix.title));
        }
        out.push('\n');
    }
    if errors == 0 {
        // `open` したモジュールから来た宣言は数えない（仕様のファイルに書いたものだけ）
        let own: Vec<_> = parsed.file.decls.iter().filter(|d| !d.imported).collect();
        let commands = own.iter().filter(|d| d.is_command()).count();
        let decls = own.len() - commands;
        if plain {
            out.push_str(&format!("OK: 宣言 {decls}, コマンド {commands}\n"));
        } else {
            out.push_str(&format!(
                "読めました！ 宣言 {decls} 個・コマンド {commands} 個\n"
            ));
        }
    }
    out
}
