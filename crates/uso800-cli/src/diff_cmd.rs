//! `uso800 diff <before.uso> <after.uso> [--json] [--plain]`（assert・invariant・init の差と、強さの変化）
//!
//! 比較の本体は `uso800_core::diff`（MCP の `diff_spec` と同じもの）。

use std::process::ExitCode;

use uso800_core::diff::{DiffReport, diff_texts};
use uso800_syntax::Severity;

use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str = "使い方: uso800 diff <before.uso> <after.uso> [--json] [--plain]";

/// 承認が要る変更があるときの終了コード。
const EXIT_NEEDS_APPROVAL: u8 = 1;

pub fn run(args: &[String]) -> ExitCode {
    let mut files: Vec<&str> = Vec::new();
    let (mut json, mut plain) = (false, false);
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            "--plain" => plain = true,
            s if s.starts_with("--") => {
                eprintln!("uso800 diff: 知らないオプション {s}\n{USAGE}");
                return ExitCode::from(EXIT_USAGE);
            }
            s => files.push(s),
        }
    }
    if files.len() != 2 {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    }
    let before = match crate::read_spec("diff", files[0]) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let after = match crate::read_spec("diff", files[1]) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let report = diff_texts(files[0], &before, files[1], &after);
    if json {
        match serde_json::to_string_pretty(&report) {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("uso800 diff: JSON にできません: {e}"),
        }
    } else {
        print!("{}", render_text(&report, plain));
    }
    if !report.ok {
        ExitCode::from(EXIT_SPEC_ERROR)
    } else if report.summary.as_ref().is_some_and(|s| s.needs_approval) {
        ExitCode::from(EXIT_NEEDS_APPROVAL)
    } else {
        ExitCode::SUCCESS
    }
}

fn render_text(r: &DiffReport, plain: bool) -> String {
    let mut s = String::new();
    if !r.ok {
        for d in &r.diagnostics {
            let sev = match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Info => "info",
            };
            s.push_str(&format!(
                "{}:{}:{}: {sev}[{}]: {}\n",
                d.span.file, d.span.line, d.span.col, d.code, d.message
            ));
        }
        s.push_str(if plain {
            "エラー: 仕様が読めないので、比べられません\n"
        } else {
            "仕様が読めないので、見比べられません\n"
        });
        return s;
    }
    let Some(sum) = &r.summary else {
        return s;
    };
    for i in &r.items {
        let class = i
            .classification
            .as_deref()
            .map_or(String::new(), |c| format!(" [{c}]"));
        let risk = i
            .risk
            .as_deref()
            .map_or(String::new(), |c| format!(" (要承認: {c})"));
        s.push_str(&format!(
            "{} {} {}{class}{risk}\n  {}\n",
            i.change, i.kind, i.name, i.note
        ));
    }
    let counts = format!(
        "追加 {}・削除 {}・変更 {}・変更なし {}",
        sum.added, sum.removed, sum.changed, sum.unchanged
    );
    s.push_str(&match (sum.needs_approval, plain) {
        (true, true) => format!("要承認: {counts}。検証を弱めるおそれがあります\n"),
        (true, false) => {
            format!("{counts}。検証が弱まっているかもしれません。人の目で確かめてください\n")
        }
        (false, true) => format!("OK: {counts}。承認が要る変更はありません\n"),
        (false, false) => format!("{counts}。承認が要る変更はありません\n"),
    });
    s
}
