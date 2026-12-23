//! `uso800 export kani|ts`: 仕様から、Kani のハーネス（Rust）と実行できる仕様（TypeScript）を書き出す（Round 29）。

use std::process::ExitCode;

use uso800_core::model::{Model, ScopeSpec, SigScope};
use uso800_core::typeck;
use uso800_export::{Options, RustOptions, export_kani, export_ts};
use uso800_syntax::{Diagnostic, LineIndex};

use crate::parse_cmd::render_text;
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str = "使い方: uso800 export kani <file.uso> [--out FILE] [--scope SPEC | --cmd NAME|INDEX] [--impl PATH] [--unwind N] [--plain]\n        uso800 export ts   <file.uso> [--out FILE] [--pbt FILE] [--scope SPEC | --cmd NAME|INDEX] [--plain]";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Kani,
    Ts,
}

struct Args {
    target: Target,
    file: String,
    out: Option<String>,
    pbt: Option<String>,
    scope: Option<String>,
    cmd: Option<String>,
    impl_path: String,
    unwind: Option<usize>,
    plain: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut it = args.iter();
    let target = match it.next().map(String::as_str) {
        Some("kani") => Target::Kani,
        Some("ts") => Target::Ts,
        Some(other) => {
            return Err(format!(
                "知らない書き出し先「{other}」です（kani か ts を指定してください）"
            ));
        }
        None => return Err("書き出し先（kani か ts）を指定してください".into()),
    };
    let mut a = Args {
        target,
        file: String::new(),
        out: None,
        pbt: None,
        scope: None,
        cmd: None,
        impl_path: "crate::spec_impl::Impl".into(),
        unwind: None,
        plain: false,
    };
    let rest: Vec<&String> = it.collect();
    let mut i = 0;
    let mut file: Option<String> = None;
    while i < rest.len() {
        let s = rest[i].as_str();
        let (key, inline) = match s.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (s, None),
        };
        match key {
            "--plain" => a.plain = true,
            "--out" | "--pbt" | "--scope" | "--cmd" | "--impl" | "--unwind" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        rest.get(i)
                            .map(|x| (*x).clone())
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                match key {
                    "--out" => a.out = Some(v),
                    "--pbt" => {
                        if target != Target::Ts {
                            return Err("--pbt は export ts だけで使えます".into());
                        }
                        a.pbt = Some(v);
                    }
                    "--scope" => a.scope = Some(v),
                    "--cmd" => a.cmd = Some(v),
                    "--impl" => {
                        if target != Target::Kani {
                            return Err("--impl は export kani だけで使えます".into());
                        }
                        a.impl_path = v;
                    }
                    _ => {
                        if target != Target::Kani {
                            return Err("--unwind は export kani だけで使えます".into());
                        }
                        a.unwind = Some(
                            v.parse()
                                .map_err(|_| format!("--unwind は整数で指定してください: {v}"))?,
                        );
                    }
                }
            }
            k if k.starts_with("--") => return Err(format!("知らないオプション {k}")),
            k => {
                if file.replace(k.to_string()).is_some() {
                    return Err("ファイルは 1 つだけ指定してください".into());
                }
            }
        }
        i += 1;
    }
    if a.scope.is_some() && a.cmd.is_some() {
        return Err("--scope と --cmd は同時に指定できません".into());
    }
    a.file = file.ok_or_else(|| "ファイルを指定してください".to_string())?;
    Ok(a)
}

/// `--scope` の文字列（`3`・`3 Order, 2 Item`・`Order=3,Item=2`）を読む。
fn parse_scope(model: &Model, text: &str) -> Result<ScopeSpec, String> {
    let mut sc = ScopeSpec::default();
    for part in text.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Ok(n) = part.parse::<i64>() {
            sc.default = Some(n);
            continue;
        }
        let (n, name) = if let Some((name, n)) = part.split_once('=') {
            (n.trim(), name.trim())
        } else if let Some((n, name)) = part.split_once(char::is_whitespace) {
            (n.trim(), name.trim())
        } else {
            return Err(format!(
                "スコープ「{part}」が読めません（例: 3 Order, 2 Item）"
            ));
        };
        let n: i64 = n
            .parse()
            .map_err(|_| format!("スコープ「{part}」の数が読めません"))?;
        let sig = model
            .find_sig(name)
            .ok_or_else(|| format!("スコープに出てくる sig「{name}」が仕様にありません"))?;
        sc.per_sig.push(SigScope {
            sig,
            count: n,
            exactly: false,
        });
    }
    Ok(sc)
}

/// スコープの決め方: `--scope` > `--cmd` > 最初のコマンド > 既定（各 sig 3 個）。
fn choose_scope(model: &Model, a: &Args) -> Result<(ScopeSpec, String), String> {
    if let Some(t) = &a.scope {
        return Ok((parse_scope(model, t)?, format!("--scope {t}")));
    }
    let cmd = match &a.cmd {
        Some(c) => {
            let by_index = c.parse::<usize>().ok().and_then(|i| model.commands.get(i));
            by_index
                .or_else(|| {
                    model.commands.iter().find(|x| match &x.kind {
                        uso800_core::model::CommandKind::Check(
                            uso800_core::model::CheckTarget::Assert(id),
                        ) => model.assert(*id).name == *c,
                        uso800_core::model::CommandKind::Run { name: Some(n), .. } => n == c,
                        _ => false,
                    })
                })
                .ok_or_else(|| format!("コマンド「{c}」が仕様にありません"))?
        }
        None => match model.commands.first() {
            Some(c) => c,
            None => return Ok((ScopeSpec::default(), "既定のスコープ".into())),
        },
    };
    Ok((
        cmd.scope.clone(),
        format!("コマンド {} のスコープ", cmd.index),
    ))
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
            eprintln!("uso800 export: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let source = match crate::read_spec("export", &a.file) {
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
    let (model, inst_warnings) = uso800_core::inst::strip_for_export(&model);
    print_warnings(&inst_warnings, &source);
    let (scope, why) = match choose_scope(&model, &a) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("uso800 export: {e}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let opts = Options {
        scope,
        scope_note: None,
    };
    let _ = why;
    let (text, pbt, warnings, actions) = match a.target {
        Target::Kani => {
            let r = RustOptions {
                impl_path: a.impl_path.clone(),
                unwind: a.unwind,
            };
            match export_kani(&model, &a.file, &source, &opts, &r) {
                Ok(e) => (e.text, None, e.warnings, e.actions),
                Err(d) => return refused(loaded.parsed, d, &a),
            }
        }
        Target::Ts => {
            // fast-check の雛形が読み込む書き出し先の道: `--out` のファイル名（なければ order.model.ts のような名前）
            let model_file = a
                .out
                .as_deref()
                .and_then(|o| std::path::Path::new(o).file_name())
                .and_then(|n| n.to_str())
                .map_or_else(|| "./model.ts".to_string(), |n| format!("./{n}"));
            match export_ts(
                &model,
                &a.file,
                &source,
                &opts,
                a.pbt.as_ref().map(|_| model_file.as_str()),
            ) {
                Ok(e) => (e.model.text, e.pbt, e.model.warnings, e.model.actions),
                Err(d) => return refused(loaded.parsed, d, &a),
            }
        }
    };
    print_warnings(&warnings, &source);
    let kind = match a.target {
        Target::Kani => "Kani のハーネス（Rust）",
        Target::Ts => "実行できる仕様（TypeScript）",
    };
    let Some(path) = &a.out else {
        print!("{text}");
        return ExitCode::SUCCESS;
    };
    if let Err(e) = write_file(path, &text) {
        eprintln!("uso800 export: {path} に書けません: {e}");
        return ExitCode::from(EXIT_USAGE);
    }
    if let (Some(p), Some(t)) = (&a.pbt, &pbt)
        && let Err(e) = write_file(p, t)
    {
        eprintln!("uso800 export: {p} に書けません: {e}");
        return ExitCode::from(EXIT_USAGE);
    }
    if a.plain {
        println!("wrote {path} (actions: {})", actions.len());
        if let Some(p) = &a.pbt {
            println!("wrote {p} (fast-check template)");
        }
    } else {
        println!("嘘八百を{kind}に書き出しました: {path}");
        println!("  操作 {} 個（{}）", actions.len(), actions.join("・"));
        if let Some(p) = &a.pbt {
            println!("  fast-check の雛形: {p}");
        }
    }
    ExitCode::SUCCESS
}

fn write_file(path: &str, text: &str) -> std::io::Result<()> {
    if let Some(parent) = std::path::Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)
}

fn refused(mut parsed: uso800_syntax::Parsed, diags: Vec<Diagnostic>, a: &Args) -> ExitCode {
    let n = diags.len();
    parsed.diagnostics = diags;
    let text = render_text(&parsed, a.plain);
    let body = text.split_once('\n').map_or("", |(_, rest)| rest);
    if a.plain {
        print!("エラー: 書き出せない箇所 {n} 件\n{body}");
    } else {
        print!(
            "この仕様は、まだ書き出せません（{n} か所。書き出せるのは、enum・sig・var フィールド・操作と、集合の演算・量化子・論理演算だけです）\n{body}"
        );
    }
    ExitCode::from(EXIT_SPEC_ERROR)
}
