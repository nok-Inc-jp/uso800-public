//! `uso800 itf export <file.uso> <log.json> [--out FILE]` / `uso800 itf import <file.uso> <trace.itf.json> [--map FILE] [--out FILE]`
//!
//! ログ（`docs/spec/conformance.md` 1 章）と ITF（Quint・Apalache のトレース形式）の相互変換。
//! `trace --itf` が内部でやる変換（import）の結果を、ファイルとして見られる。変換の表は conformance.md 12 章。
//!
//! `--plain` は受け付けて何もしない（出力は JSON だけ。2026-12-01）
//!
//! 終了コード: `0` = 変換した、`2` = 仕様かログ・ITF・写像の誤り、`64` = 使い方の誤り。

use std::process::ExitCode;

use serde_json::Value;
use uso800_core::conformance::LogError;
use uso800_core::itf::{itf_to_log, log_to_itf};
use uso800_core::typeck;

use crate::parse_cmd::render_text;
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str = "使い方: uso800 itf export <file.uso> <log.json> [--out FILE] [--plain]\n        uso800 itf import <file.uso> <trace.itf.json> [--map map.json] [--out FILE] [--plain]";

fn read(path: &str) -> Result<String, String> {
    if path == "-" {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)
            .map_err(|e| format!("標準入力を読めません: {e}"))?;
        return Ok(s);
    }
    std::fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .map_err(|e| format!("{path} を読めません: {e}"))
}

fn show(errs: &[LogError], file: &str) {
    for e in errs {
        let d = e.to_diag(file);
        eprintln!("エラー [{}] {}", d.code, d.message);
    }
}

pub fn run(args: &[String]) -> ExitCode {
    let mut pos: Vec<&str> = Vec::new();
    let (mut out, mut map): (Option<&str>, Option<&str>) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            o @ ("--out" | "--map") => {
                let Some(v) = it.next() else {
                    eprintln!("uso800 itf: {o} には値が必要です\n{USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                };
                if o == "--out" {
                    out = Some(v);
                } else {
                    map = Some(v);
                }
            }
            // 出力は JSON だけなので、ほかのコマンドと同じ形で呼べるように受け付けて何もしない
            "--plain" => {}
            s if s.starts_with("--") && s.len() > 2 => {
                eprintln!("uso800 itf: 知らないオプション {s}\n{USAGE}");
                return ExitCode::from(EXIT_USAGE);
            }
            s => pos.push(s),
        }
    }
    let [sub, spec_path, input] = pos[..] else {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    };
    if sub != "export" && sub != "import" {
        eprintln!("uso800 itf: サブコマンドは export か import です\n{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    }
    if map.is_some() && sub == "export" {
        eprintln!("uso800 itf: --map は import だけで使います\n{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    }
    let source = if spec_path == "-" {
        match read(spec_path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("uso800 itf: {e}");
                return ExitCode::from(EXIT_USAGE);
            }
        }
    } else {
        match crate::read_spec("itf", spec_path) {
            Ok(s) => s,
            Err(code) => return code,
        }
    };
    let loaded = typeck::load(spec_path, &source);
    if loaded.has_errors() || loaded.model.is_none() {
        let mut parsed = loaded.parsed;
        parsed.diagnostics = loaded.diagnostics;
        print!("{}", render_text(&parsed, true));
        return ExitCode::from(EXIT_SPEC_ERROR);
    }
    let Some(model) = loaded.model else {
        return ExitCode::from(EXIT_SPEC_ERROR);
    };
    let parse = |path: &str| -> Result<Value, String> {
        let t = read(path)?;
        serde_json::from_str(&t).map_err(|e| {
            format!(
                "{path} が JSON として読めません（{} 行 {} 桁）: {e}",
                e.line(),
                e.column()
            )
        })
    };
    let input_v = match parse(input) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("uso800 itf: {e}");
            return ExitCode::from(EXIT_SPEC_ERROR);
        }
    };
    let result = if sub == "export" {
        match log_to_itf(&model, &input_v) {
            Ok(v) => v,
            Err(es) => {
                show(&es, input);
                return ExitCode::from(EXIT_SPEC_ERROR);
            }
        }
    } else {
        let map_v = match map.map(parse) {
            None => None,
            Some(Ok(v)) => Some(v),
            Some(Err(e)) => {
                eprintln!("uso800 itf: {e}");
                return ExitCode::from(EXIT_SPEC_ERROR);
            }
        };
        match itf_to_log(&model, &input_v, map_v.as_ref()) {
            Ok(r) => {
                for w in &r.warnings {
                    let d = w.to_diag(input);
                    eprintln!("警告 [{}] {}", d.code, d.message);
                }
                r.log
            }
            Err(es) => {
                show(&es, input);
                return ExitCode::from(EXIT_SPEC_ERROR);
            }
        }
    };
    let text = match serde_json::to_string_pretty(&result) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("uso800 itf: JSON にできません: {e}");
            return ExitCode::from(70);
        }
    };
    match out {
        Some(p) => {
            if let Err(e) = std::fs::write(p, format!("{text}\n")) {
                eprintln!("uso800 itf: {p} に書けません: {e}");
                return ExitCode::from(EXIT_USAGE);
            }
        }
        None => println!("{text}"),
    }
    ExitCode::SUCCESS
}
