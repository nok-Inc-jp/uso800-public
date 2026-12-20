//! `uso800 lean`: 仕様と反例を Lean 4 のコードに書き出す（L1・L2）。

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use uso800_core::typeck;
use uso800_lean::{Options, default_module_of, export};
use uso800_syntax::{Diagnostic, LineIndex};

use crate::parse_cmd::render_text;
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str =
    "使い方: uso800 lean <file.uso> [--out DIR] [--module NAME] [--no-results] [--plain]";

struct Args {
    file: String,
    out: Option<String>,
    module: Option<String>,
    no_results: bool,
    plain: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut file: Option<String> = None;
    let mut out: Option<String> = None;
    let mut module: Option<String> = None;
    let (mut no_results, mut plain) = (false, false);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let (key, inline) = match a.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (a, None),
        };
        match key {
            "--no-results" => no_results = true,
            "--plain" => plain = true,
            "--out" | "--module" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                if key == "--out" {
                    out = Some(v);
                } else {
                    module = Some(v);
                }
            }
            s if s.starts_with("--") => return Err(format!("知らないオプション {s}")),
            s => {
                if file.replace(s.to_string()).is_some() {
                    return Err("ファイルは 1 つだけ指定してください".into());
                }
            }
        }
        i += 1;
    }
    let file = file.ok_or_else(|| "ファイルを指定してください".to_string())?;
    Ok(Args {
        file,
        out,
        module,
        no_results,
        plain,
    })
}

/// Lean のモジュール名として使える形か（`Examples.Perm`）。
fn valid_module(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|p| {
            !p.is_empty()
                && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !p.chars().next().is_some_and(|c| c.is_ascii_digit())
        })
}

fn print_warnings(warnings: &[Diagnostic], source: &str) {
    let index = LineIndex::new(source);
    for d in warnings {
        let lc = index.resolve(d.span);
        eprintln!("警告 [{}] {}:{}  {}", d.code, lc.line, lc.col, d.message);
    }
}

pub fn run(args: &[String]) -> ExitCode {
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("uso800 lean: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let module = a
        .module
        .clone()
        .unwrap_or_else(|| default_module_of(&a.file));
    if !valid_module(&module) {
        eprintln!(
            "uso800 lean: モジュール名「{module}」は Lean の名前として使えません（例: Examples.Perm）"
        );
        return ExitCode::from(EXIT_USAGE);
    }
    let source = match crate::read_spec("lean", &a.file) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let loaded = typeck::load(&a.file, &source);
    if loaded.has_errors() || loaded.model.is_none() {
        let mut parsed = loaded.parsed;
        parsed.diagnostics = loaded.diagnostics;
        print!("{}", render_text(&parsed, a.plain));
        return ExitCode::from(EXIT_SPEC_ERROR);
    }
    let Some(model) = loaded.model else {
        return ExitCode::from(EXIT_SPEC_ERROR);
    };
    let opts = Options {
        module: module.clone(),
        include_results: !a.no_results,
    };
    // `inst` つきのコマンド・テストは書き出さない（E0614）
    let (model, inst_warnings) = uso800_core::inst::strip_for_export(&model);
    print_warnings(&inst_warnings, &source);
    let exp = match export(&model, &a.file, &source, &opts) {
        Ok(e) => e,
        Err(diags) => {
            let n = diags.len();
            let mut parsed = loaded.parsed;
            parsed.diagnostics = diags;
            // 先頭の 1 行（「仕様が読めません」）は構文・型のエラー用なので、Lean の書き出し用の見出しに替える
            let text = render_text(&parsed, a.plain);
            let body = text.split_once('\n').map_or("", |(_, rest)| rest);
            if a.plain {
                print!("エラー: Lean に書き出せない箇所 {n} 件\n{body}");
            } else {
                print!(
                    "この仕様は、まだ Lean に書き出せません（{n} か所。嘘八百の Lean 版は修行中です）\n{body}"
                );
            }
            return ExitCode::from(EXIT_SPEC_ERROR);
        }
    };
    print_warnings(&exp.warnings, &source);
    let Some(dir) = &a.out else {
        print!("{}", exp.text);
        return ExitCode::SUCCESS;
    };
    let mut path: PathBuf = Path::new(dir).to_path_buf();
    for part in module.split('.') {
        path.push(part);
    }
    path.set_extension("lean");
    if let Some(parent) = path.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        eprintln!("uso800 lean: {} を作れません: {e}", parent.display());
        return ExitCode::from(EXIT_USAGE);
    }
    if let Err(e) = std::fs::write(&path, &exp.text) {
        eprintln!("uso800 lean: {} に書けません: {e}", path.display());
        return ExitCode::from(EXIT_USAGE);
    }
    let st = &exp.stats;
    if a.plain {
        println!(
            "wrote {} (theorems: {}, examples: {}, refuted: {})",
            path.display(),
            st.theorems,
            st.examples,
            st.refuted
        );
    } else {
        println!("嘘八百を Lean に書き出しました: {}", path.display());
        println!(
            "  定理 {} 個（sorry つき）・反例と例 {} 個（decide で検算）・反例ありで定理にしなかったもの {} 個",
            st.theorems, st.examples, st.refuted
        );
    }
    ExitCode::SUCCESS
}
