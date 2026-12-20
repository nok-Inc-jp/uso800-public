//! `uso800 enabled <file.uso> (--cmd NAME|INDEX [--state N] | --log LOG.json [--step K]) [--body] [--json] [--plain]`
//!
//! 状態 1 つ（反例・例の状態、実装のログの途中の状態）で、どの操作がどの引数で起こせるか（ガードを満たす組）を数える。
//! `--body` を付けると、本体まで満たす次の状態があるかも SAT で調べる。仕様は `docs/spec/conformance.md` の 11 章。
//! `--timeout SEC` で SAT に時間の上限をつける（Round 25。上限に達すると、診断 `E0902`・終了コード `3`）。
//!
//! 終了コード: `0` = 数えた、`1` = 状態を取れない（反例・例がない）、`2` = 仕様の誤り・未対応、`3` = 上限、`64` = 使い方の誤り、`70` = 内部エラー。

use std::process::ExitCode;

use serde_json::{Value, json};
use uso800_core::bounds::Bounds;
use uso800_core::conformance::{Namer, resolve};
use uso800_core::enabled::{AllowedJson, EnabledError, EnabledOptions, enabled_report};
use uso800_core::instance::Instance;
use uso800_core::model::{CheckTarget, CommandKind, Model};
use uso800_core::partial::{PartialEnabledJson, PartialFailure, enabled_partial};
use uso800_core::result::SCHEMA_VERSION;
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

use crate::parse_cmd::{print_json, render_text};

fn print_value<T: serde::Serialize>(v: &T) {
    match serde_json::to_string_pretty(v) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("uso800: JSON にできません: {e}"),
    }
}
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const EXIT_LIMIT: u8 = 3;
const EXIT_INTERNAL: u8 = 70;
const USAGE: &str = "使い方: uso800 enabled <file.uso> (--cmd NAME|INDEX [--state N] | --log LOG.json [--step K]) [--body] [--timeout SEC] [--json] [--plain]";

#[derive(Default)]
struct Args {
    file: String,
    cmd: Option<String>,
    state: Option<usize>,
    log: Option<String>,
    step: Option<usize>,
    body: bool,
    json: bool,
    plain: bool,
    timeout: Option<f64>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let s = args[i].as_str();
        let (key, inline) = match s.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (s, None),
        };
        match key {
            "--json" => a.json = true,
            "--plain" => a.plain = true,
            "--body" => a.body = true,
            "--timeout" => a.timeout = Some(crate::solve_cmd::timeout_arg(inline, args, &mut i)?),
            "--cmd" | "--state" | "--log" | "--step" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                let num = || -> Result<usize, String> {
                    v.parse::<usize>()
                        .map_err(|_| format!("{key} には 0 以上の整数が必要です（{v}）"))
                };
                match key {
                    "--cmd" => a.cmd = Some(v.clone()),
                    "--log" => a.log = Some(v.clone()),
                    "--state" => a.state = Some(num()?),
                    _ => a.step = Some(num()?),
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
    a.file = file.ok_or_else(|| "ファイルを指定してください".to_string())?;
    if a.cmd.is_some() == a.log.is_some() {
        return Err("--cmd か --log のどちらか 1 つを指定してください".into());
    }
    Ok(a)
}

fn command_name(model: &Model, i: usize) -> Option<String> {
    match &model.commands[i].kind {
        CommandKind::Check(CheckTarget::Assert(a) | CheckTarget::Inductive(a)) => {
            Some(model.assert(*a).name.clone())
        }
        CommandKind::Check(CheckTarget::Deadlock) => Some("deadlock".to_string()),
        CommandKind::Check(CheckTarget::Block(_)) => None,
        CommandKind::Run { name, pred, .. } => name
            .clone()
            .or_else(|| pred.map(|p| model.pred(p).name.clone())),
    }
}

fn select(model: &Model, cmd: &str) -> Result<usize, String> {
    if let Ok(i) = cmd.parse::<usize>() {
        return if i < model.commands.len() {
            Ok(i)
        } else {
            Err(format!("コマンド番号 {i} はありません"))
        };
    }
    let hits: Vec<usize> = (0..model.commands.len())
        .filter(|&i| command_name(model, i).as_deref() == Some(cmd))
        .collect();
    match hits.len() {
        1 => Ok(hits[0]),
        0 => Err(format!("コマンド「{cmd}」はありません")),
        _ => Err(format!(
            "「{cmd}」という名前のコマンドが複数あります。番号で指定してください"
        )),
    }
}

type Source = (Instance, Namer, Option<Bounds>, usize, Value);

fn from_log(model: &Model, a: &Args, path: &str) -> Result<Source, ExitCode> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        eprintln!("uso800 enabled: {path} を読めません: {e}");
        ExitCode::from(EXIT_USAGE)
    })?;
    let Ok(log) = serde_json::from_str::<Value>(&text) else {
        eprintln!("uso800 enabled: {path} は JSON ではありません");
        return Err(ExitCode::from(EXIT_USAGE));
    };
    let r = resolve(model, &log).map_err(|es| {
        for e in es {
            eprintln!("uso800 enabled: ログの誤り {} {}", e.path, e.ja);
        }
        ExitCode::from(EXIT_SPEC_ERROR)
    })?;
    let k = a.step.unwrap_or(0);
    if k >= r.states.len() {
        eprintln!(
            "uso800 enabled: --step {k} はありません（状態は 0 から {} まで）",
            r.states.len() - 1
        );
        return Err(ExitCode::from(EXIT_USAGE));
    }
    Ok((
        r.states[k].clone(),
        r.namer.clone(),
        Some(r.bounds.clone()),
        k,
        json!({ "log": path, "step": k }),
    ))
}

fn from_cmd(model: &Model, a: &Args, cmd: &str) -> Result<Source, ExitCode> {
    let sel = select(model, cmd).map_err(|e| {
        eprintln!("uso800 enabled: {e}");
        ExitCode::from(EXIT_USAGE)
    })?;
    let Some(prepared) = prepare_command(model, sel) else {
        eprintln!("uso800 enabled: コマンドを準備できません");
        return Err(ExitCode::from(EXIT_USAGE));
    };
    let mut backend = BatSatBackend::new();
    let outcome = prepared.solve(&mut backend);
    let bounds = prepared.bounds().cloned();
    if matches!(outcome.kind, OutcomeKind::Unknown) {
        return Err(crate::solve_cmd::report_timeout("enabled", &a.file, a.json));
    }
    let OutcomeKind::Sat(solved) = outcome.kind else {
        eprintln!("uso800 enabled: そのコマンドには反例・例がありません（状態を取れません）");
        return Err(ExitCode::from(1));
    };
    let states: Vec<Instance> = match &solved.trace {
        Some(t) => t.states.clone(),
        None => vec![solved.instance.clone()],
    };
    let k = a.state.unwrap_or(0);
    if k >= states.len() {
        eprintln!(
            "uso800 enabled: --state {k} はありません（状態は 0 から {} まで）",
            states.len() - 1
        );
        return Err(ExitCode::from(EXIT_USAGE));
    }
    let namer = Namer::for_states(model, &states);
    Ok((
        states[k].clone(),
        namer,
        bounds,
        k,
        json!({ "command": sel, "state": k }),
    ))
}

pub fn run(args: &[String]) -> ExitCode {
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("uso800 enabled: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let source = match crate::read_spec("enabled", &a.file) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let loaded = typeck::load(&a.file, &source);
    if loaded.has_errors() || loaded.model.is_none() {
        let mut parsed = loaded.parsed;
        parsed.diagnostics = loaded.diagnostics;
        if a.json {
            print_json(&parsed);
        } else {
            print!("{}", render_text(&parsed, a.plain));
        }
        return ExitCode::from(EXIT_SPEC_ERROR);
    }
    let Some(model) = loaded.model else {
        return ExitCode::from(EXIT_SPEC_ERROR);
    };
    if model.actions.is_empty() {
        eprintln!("uso800 enabled: この仕様には action がありません");
        return ExitCode::from(EXIT_SPEC_ERROR);
    }
    // SAT を使う部分（`--body`・コマンドの解・未知を含むログ）に、この上限がかかる
    let _limit = uso800_core::sat::set_time_limit(a.timeout);
    if let Some(p) = &a.log
        && let Some(code) = run_partial(&model, &a, p)
    {
        return code;
    }
    let got = match (&a.log, &a.cmd) {
        (Some(p), _) => from_log(&model, &a, p),
        (_, Some(c)) => from_cmd(&model, &a, c),
        _ => return ExitCode::from(EXIT_USAGE),
    };
    let (inst, namer, bounds, state_no, from) = match got {
        Ok(x) => x,
        Err(code) => return code,
    };
    let body = if a.body { bounds.as_ref() } else { None };
    let rep: Result<AllowedJson, EnabledError> = enabled_report::<BatSatBackend>(
        &model,
        &inst,
        &namer,
        body.map(|b| (b, true)),
        &EnabledOptions::default(),
    );
    match rep {
        Ok(r) => {
            if a.json {
                print_value(&json!({
                    "schema_version": SCHEMA_VERSION,
                    "tool": { "name": "uso800", "version": env!("CARGO_PKG_VERSION"), "solver": if a.body || a.cmd.is_some() { "batsat" } else { "none" } },
                    "command": { "index": null, "kind": "enabled", "name": null },
                    "status": "ok",
                    "from": from,
                    "state": state_no,
                    "result": r,
                }));
            } else {
                print!("{}", render(&r, state_no, a.plain));
            }
            ExitCode::SUCCESS
        }
        Err(EnabledError::Timeout(_)) => {
            crate::solve_cmd::report_timeout("enabled", &a.file, a.json)
        }
        Err(e) => {
            eprintln!("uso800 enabled: {e}");
            ExitCode::from(match e {
                EnabledError::Unsupported(_) => EXIT_SPEC_ERROR,
                EnabledError::Resource(_) => EXIT_LIMIT,
                EnabledError::Timeout(_) => EXIT_LIMIT,
                EnabledError::Internal(_) => EXIT_INTERNAL,
            })
        }
    }
}

/// 未知（`null`・`unobserved`）を含むログなら、未知の埋め方すべてについて調べて出す。未知がなければ `None`（ふつうの数え上げへ）。
fn run_partial(model: &Model, a: &Args, path: &str) -> Option<ExitCode> {
    let text = std::fs::read_to_string(path).ok()?;
    let log = serde_json::from_str::<Value>(&text).ok()?;
    let r = resolve(model, &log).ok()?;
    if r.unknown.is_empty() {
        return None;
    }
    let k = a.step.unwrap_or(0);
    if k >= r.states.len() {
        eprintln!(
            "uso800 enabled: --step {k} はありません（状態は 0 から {} まで）",
            r.states.len() - 1
        );
        return Some(ExitCode::from(EXIT_USAGE));
    }
    if a.body {
        eprintln!("uso800 enabled: 未知を含むログでは --body は使えません（無視します）");
    }
    let res = enabled_partial::<BatSatBackend>(model, &r, k, 5);
    Some(match res {
        Ok(p) => {
            if a.json {
                print_value(&json!({
                    "schema_version": SCHEMA_VERSION,
                    "tool": { "name": "uso800", "version": env!("CARGO_PKG_VERSION"), "solver": "batsat" },
                    "command": { "index": null, "kind": "enabled", "name": null },
                    "status": if p.consistent { "ok" } else { "log_diverges" },
                    "partial": true,
                    "from": { "log": path, "step": k },
                    "state": k,
                    "result": p,
                }));
            } else {
                print!("{}", render_partial(&p, k, a.plain));
            }
            if p.consistent {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(PartialFailure::Timeout(_)) => {
            return Some(crate::solve_cmd::report_timeout("enabled", &a.file, a.json));
        }
        Err(e) => {
            let (msg, code) = match e {
                PartialFailure::Timeout(m) => (m, EXIT_LIMIT),
                PartialFailure::Unsupported(m) => (m, EXIT_SPEC_ERROR),
                PartialFailure::Resource(m) => (m, EXIT_LIMIT),
                PartialFailure::Assignments(m, _) => (m, EXIT_LIMIT),
                PartialFailure::Internal(m) => (m, EXIT_INTERNAL),
            };
            eprintln!("uso800 enabled: {msg}");
            ExitCode::from(code)
        }
    })
}

fn render_partial(p: &PartialEnabledJson, state: usize, plain: bool) -> String {
    let mut out = String::new();
    if !p.consistent {
        out.push_str(&format!("{}\n", p.note));
        return out;
    }
    out.push_str(&if plain {
        format!("状態 {state} で有効な操作（未知を含むログ。未知の埋め方すべてを調べた）\n")
    } else {
        format!("状態 {state} で起こせる操作を、未知の値の埋め方すべてについて調べました\n")
    });
    for act in &p.actions {
        let (mark, label) = match act.verdict {
            "enabled" => ("o", "有効"),
            "maybe" => ("?", "未知によっては有効"),
            _ => ("x", "無効"),
        };
        out.push_str(&format!("  {mark} {}: {label}\n", act.name));
        for c in &act.example_calls {
            let args = match c.as_object() {
                Some(m) if !m.is_empty() => m
                    .iter()
                    .map(|(k, v)| match v.as_str() {
                        Some(s) => format!("{k} = {s}"),
                        None => format!("{k} = {v}"),
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => String::new(),
            };
            out.push_str(&format!("      例: {}[{args}]\n", act.name));
        }
    }
    out.push_str(&format!("  {}\n", p.note));
    out
}

fn render(r: &AllowedJson, state: usize, plain: bool) -> String {
    let mut out = String::new();
    out.push_str(&if plain {
        format!("状態 {state} で有効な操作: {} 件（引数の組）\n", r.total)
    } else {
        format!("状態 {state} で起こせる操作は {} 通りです\n", r.total)
    });
    for act in &r.actions {
        let mark = if act.count == 0 { "x" } else { "o" };
        out.push_str(&format!(
            "  {mark} {}: {} 通り{}\n",
            act.name,
            act.count,
            if act.count_exact { "" } else { "以上" }
        ));
        for c in &act.calls {
            let args = match c.args.as_object() {
                Some(m) if !m.is_empty() => m
                    .iter()
                    .map(|(k, v)| match v.as_str() {
                        Some(s) => format!("{k} = {s}"),
                        None => format!("{k} = {v}"),
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => String::new(),
            };
            let nx = match c.next_state_exists {
                Some(false) => "  （ガードは真だが、本体を満たす次の状態がない）",
                _ => "",
            };
            out.push_str(&format!("      {}[{args}]{nx}\n", act.name));
        }
        if act.omitted > 0 {
            out.push_str(&format!("      …ほか {} 通り\n", act.omitted));
        }
    }
    if !r.guard_only.is_empty() {
        out.push_str(&format!(
            "  ガードは真なのに実行できない action（本体が矛盾している疑い）: {}\n",
            r.guard_only.join(", ")
        ));
    }
    out.push_str(&format!("  {}\n", r.note));
    out
}
