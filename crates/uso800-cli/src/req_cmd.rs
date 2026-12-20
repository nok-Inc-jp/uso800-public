//! `uso800 req check <X.requirements.md> [<X.uso>] [--json] [--plain]`（要件と仕様の突き合わせ）
//!
//! 読み取りと突き合わせは `uso800_core::requirements`（MCP の `req_check`・hook と同じもの）。SAT は使わない。

use std::process::ExitCode;

use serde::Serialize;
use uso800_core::requirements::{
    ReqIssue, ReqReport, Requirement, SpecIndex, check_requirements, sibling_spec_path,
};
use uso800_core::source_file::{SourceReadError, read_source_file};
use uso800_syntax::{DiagnosticJson, Severity};

use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str = "使い方: uso800 req check <X.requirements.md> [<X.uso>] [--json] [--plain]";

/// 要件の対応にエラーがあるときの終了コード。
const EXIT_REQ_ERROR: u8 = 1;

/// ファイルから読んだ結果（CLI と hook が使う）。
pub(crate) struct FilesOutcome {
    pub report: ReqReport,
    /// 仕様の診断（構文・型の誤りと警告）。
    pub diagnostics: Vec<DiagnosticJson>,
    /// 仕様にエラーがあったか（このとき `report` は表の形だけの点検）。
    pub spec_error: bool,
}

/// 要件ファイルのテキストと、仕様のテキスト（あれば）から突き合わせる。
pub(crate) fn check_texts(req_text: &str, spec: Option<(&str, &str)>) -> FilesOutcome {
    let Some((name, text)) = spec else {
        return FilesOutcome {
            report: check_requirements(req_text, None),
            diagnostics: Vec::new(),
            spec_error: false,
        };
    };
    let loaded = uso800_core::typeck::load(name, text);
    let mut parsed = loaded.parsed;
    parsed.diagnostics = loaded.diagnostics;
    let diagnostics = parsed.diagnostics_json();
    if parsed.has_errors() {
        return FilesOutcome {
            report: check_requirements(req_text, None),
            diagnostics,
            spec_error: true,
        };
    }
    let ix = SpecIndex::from_parsed(&parsed);
    FilesOutcome {
        report: check_requirements(req_text, Some(&ix)),
        diagnostics,
        spec_error: false,
    }
}

/// 読めない要件ファイル（E1001）。
fn unreadable(path: &str, e: &SourceReadError) -> ReqReport {
    let (ja, en) = match e {
        SourceReadError::TooLarge => (
            format!("{path} が大きすぎます"),
            format!("{path} is too large"),
        ),
        SourceReadError::Io(e) => (
            format!("要件ファイル {path} を読めません: {e}"),
            format!("cannot read requirements file {path}: {e}"),
        ),
    };
    ReqReport {
        requirements: Vec::new(),
        issues: vec![ReqIssue {
            code: "E1001".to_string(),
            severity: "error".to_string(),
            id: None,
            line: 1,
            message: ja,
            message_en: en,
        }],
    }
}

#[derive(Serialize)]
struct Output<'a> {
    schema_version: &'static str,
    ok: bool,
    requirements: &'a [Requirement],
    issues: &'a [ReqIssue],
    diagnostics: &'a [DiagnosticJson],
}

pub fn run(args: &[String]) -> ExitCode {
    let mut files: Vec<&str> = Vec::new();
    let (mut json, mut plain) = (false, false);
    let mut it = args.iter();
    if it.next().map(String::as_str) != Some("check") {
        eprintln!("uso800 req: サブコマンドは check だけです\n{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    }
    for a in it {
        match a.as_str() {
            "--json" => json = true,
            "--plain" => plain = true,
            s if s.starts_with("--") => {
                eprintln!("uso800 req check: 知らないオプション {s}\n{USAGE}");
                return ExitCode::from(EXIT_USAGE);
            }
            s => files.push(s),
        }
    }
    if files.is_empty() || files.len() > 2 {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    }
    let req_path = files[0];
    let spec_path = match files.get(1) {
        Some(p) => (*p).to_string(),
        None => match sibling_spec_path(req_path) {
            Some(p) => p,
            None => {
                eprintln!(
                    "uso800 req check: 仕様のファイルを決められません（要件ファイルの名前が X.requirements.md の形なら、同じフォルダの X.uso を使います。そうでなければ仕様を指定してください）\n{USAGE}"
                );
                return ExitCode::from(EXIT_USAGE);
            }
        },
    };
    let spec_text = match crate::read_spec("req check", &spec_path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let out = match read_source_file(req_path) {
        Ok(text) => check_texts(&text, Some((&spec_path, &spec_text))),
        Err(e) => {
            let loaded = uso800_core::typeck::load(&spec_path, &spec_text);
            let mut parsed = loaded.parsed;
            parsed.diagnostics = loaded.diagnostics;
            FilesOutcome {
                report: unreadable(req_path, &e),
                diagnostics: parsed.diagnostics_json(),
                spec_error: parsed.has_errors(),
            }
        }
    };
    let code = if out.spec_error || out.report.unreadable() {
        EXIT_SPEC_ERROR
    } else if out.report.has_errors() {
        EXIT_REQ_ERROR
    } else {
        0
    };
    if json {
        let v = Output {
            schema_version: uso800_core::result::SCHEMA_VERSION,
            ok: code == 0,
            requirements: &out.report.requirements,
            issues: &out.report.issues,
            diagnostics: &out.diagnostics,
        };
        match serde_json::to_string_pretty(&v) {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("uso800 req check: JSON にできません: {e}"),
        }
    } else {
        print!("{}", render_text(req_path, &spec_path, &out, plain));
    }
    ExitCode::from(code)
}

fn render_text(req_path: &str, spec_path: &str, out: &FilesOutcome, plain: bool) -> String {
    let mut s = String::new();
    let spec_errors: Vec<&DiagnosticJson> = out
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    for d in &out.diagnostics {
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
    for i in &out.report.issues {
        let sev = if i.is_error() {
            "error"
        } else if i.is_info() {
            "info"
        } else {
            "warning"
        };
        let id = i.id.as_deref().map_or(String::new(), |x| format!("{x}: "));
        s.push_str(&format!(
            "{req_path}:{}: {sev}[{}]: {id}{}\n",
            i.line, i.code, i.message
        ));
    }
    let errors = out.report.issues.iter().filter(|i| i.is_error()).count();
    let hints = out.report.issues.iter().filter(|i| i.is_info()).count();
    let notes = out.report.issues.len() - errors - hints;
    let hint_text = if hints > 0 {
        format!("、ヒント {hints} 件")
    } else {
        String::new()
    };
    let n = out.report.requirements.len();
    let head = if !spec_errors.is_empty() {
        if plain {
            format!(
                "エラー: 仕様 {spec_path} が読めません（{} 件）。要件との突き合わせは、仕様が読めてからです\n",
                spec_errors.len()
            )
        } else {
            format!(
                "仕様 {spec_path} が読めません（{} か所）。突き合わせは、直してからにしましょう\n",
                spec_errors.len()
            )
        }
    } else if errors > 0 {
        if plain {
            format!("エラー: 要件 {n} 件、エラー {errors} 件、注意 {notes} 件{hint_text}\n")
        } else {
            format!(
                "要件 {n} 件と仕様のあいだに、食い違いが {errors} か所あります（注意 {notes} 件{hint_text}）\n"
            )
        }
    } else if plain {
        format!("OK: 要件 {n} 件、エラー 0 件、注意 {notes} 件{hint_text}\n")
    } else {
        format!("要件 {n} 件、仕様とぴったり対応しています！（注意 {notes} 件{hint_text}）\n")
    };
    s.push_str(&head);
    s
}
