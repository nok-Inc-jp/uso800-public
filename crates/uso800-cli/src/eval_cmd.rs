//! `uso800 eval <file.uso> [--cmd NAME|INDEX] [--state N] [--expr EXPR] [--json] [--plain]`
//!
//! コマンドを解き、見つかった反例（`check`）か例（`run`）の上で式を評価する。
//! `--expr` があれば 1 回だけ評価して終わる。なければ標準入力から 1 行ずつ式を読む REPL
//! （`:state N` で状態を切り替え、`:help`、`:quit`）。
//!
//! 終了コード: `0` = 評価できた、`1` = 評価するインスタンスがない（反例なし・例なし など）、
//! `2` = 仕様または式の誤り（REPL では、誤りの式が 1 つでもあれば）、`64` = 使い方の誤り。

use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;

use serde_json::{Value, json};
use uso800_core::model::{CheckTarget, CommandKind, Model};
use uso800_core::query::{QueryEnv, QueryError, QueryOutput, Solution, evaluate};
use uso800_core::result::{BoundsJson, SourceInfo, Status, Timing, build_result_with};
use uso800_core::run::{OutcomeKind, Skolem, Solved, prepare_command};
use uso800_core::sat::{BatSatBackend, SatBackend};
use uso800_syntax::{DiagnosticJson, LineIndex, Parsed};

use crate::parse_cmd::{display_width, render_text};
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str = "使い方: uso800 eval <file.uso> [--cmd NAME|INDEX] [--state N] [--expr EXPR | --table NAME] [--inst-from FILE.json]... [--max-tuples N] [--json] [--plain]";

/// `--table` が、インスタンスを探すコマンドを自分で足すときの、スコープの上限（1 から順に試す）。
const SYNTH_MAX_SCOPE: usize = 4;

/// 式の値に出す組の数の既定の上限（超えたら省く。`--max-tuples N` で変える）。
const MAX_TUPLES: usize = 200;

/// `--max-tuples` の最大（MCP の `limits.max_tuples` の最大と同じ）。
const MAX_TUPLES_LIMIT: usize = 100_000;

struct Args {
    file: String,
    cmd: Option<String>,
    state: Option<usize>,
    expr: Option<String>,
    /// `--table NAME`: 述語・関数の、引数の組の全部とその値の表（Round 31）。
    table: Option<String>,
    /// `--inst-from FILE.json`（複数回書ける。Round 111）: 外の JSON の部分インスタンス（Round 31）。
    inst_from: Vec<String>,
    /// `--max-tuples N`: 式の値（集合）に出す組の数の上限（既定 200）。
    max_tuples: usize,
    json: bool,
    plain: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        file: String::new(),
        cmd: None,
        state: None,
        expr: None,
        table: None,
        inst_from: Vec::new(),
        max_tuples: MAX_TUPLES,
        json: false,
        plain: false,
    };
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
            "--cmd" | "--state" | "--expr" | "--table" | "--inst-from" | "--max-tuples" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                match key {
                    "--cmd" => a.cmd = Some(v),
                    "--expr" => a.expr = Some(v),
                    "--table" => a.table = Some(v),
                    "--inst-from" => a.inst_from.push(v),
                    "--max-tuples" => {
                        a.max_tuples = v
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (1..=MAX_TUPLES_LIMIT).contains(n))
                            .ok_or_else(|| {
                                format!(
                                    "--max-tuples には 1 から {MAX_TUPLES_LIMIT} までの整数が必要です: {v}"
                                )
                            })?;
                    }
                    _ => {
                        a.state =
                            Some(v.parse::<usize>().map_err(|_| {
                                format!("--state には 0 以上の整数が必要です: {v}")
                            })?);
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
    a.file = file.ok_or_else(|| "ファイルを指定してください".to_string())?;
    if a.table.is_some() && a.expr.is_some() {
        return Err("--table と --expr は一緒に使えません".into());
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

fn command_kind(model: &Model, i: usize) -> &'static str {
    match model.commands[i].kind {
        CommandKind::Check(_) => "check",
        CommandKind::Run { .. } => "run",
    }
}

/// コマンドの一覧（`  0: run Foo` の行）。
fn list_commands(model: &Model) -> String {
    (0..model.commands.len())
        .map(|i| {
            format!(
                "  {i}: {} {}",
                command_kind(model, i),
                command_name(model, i).unwrap_or_else(|| "（名前なし）".to_string())
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `--cmd` で選ばれたコマンドの番号。省くときは `None`（最初にインスタンスがあるコマンドを使う）。
fn select(model: &Model, cmd: &str) -> Result<usize, String> {
    let list = || list_commands(model);
    if let Ok(i) = cmd.parse::<usize>() {
        return if i < model.commands.len() {
            Ok(i)
        } else {
            Err(format!(
                "コマンド番号 {i} はありません。あるのは次のとおりです:\n{}",
                list()
            ))
        };
    }
    let hits: Vec<usize> = (0..model.commands.len())
        .filter(|&i| command_name(model, i).as_deref() == Some(cmd))
        .collect();
    match hits.len() {
        1 => Ok(hits[0]),
        0 => Err(format!(
            "コマンド「{cmd}」はありません。あるのは次のとおりです:\n{}",
            list()
        )),
        _ => Err(format!(
            "「{cmd}」という名前のコマンドが複数あります。番号で指定してください:\n{}",
            list()
        )),
    }
}

/// 解いた結果。
struct Found {
    index: usize,
    status: Status,
    bounds: BoundsJson,
    /// 結果の診断（上限超過の理由 `E0901` など）。解がないときの案内に出す。
    diagnostics: Vec<uso800_syntax::DiagnosticJson>,
    solved: Option<Solved>,
    /// `inst` で名前をつけた原子（名前 → 原子の番号）。
    inst_atoms: Vec<(String, usize)>,
}

fn solve_one(
    model: &Model,
    i: usize,
    src: &SourceInfo<'_>,
    warnings: &[uso800_syntax::Diagnostic],
) -> Option<Found> {
    let prepared = prepare_command(model, i)?;
    let mut backend = BatSatBackend::new();
    let outcome = prepared.solve(&mut backend);
    let r = build_result_with(
        &prepared,
        &outcome,
        src,
        backend.name(),
        Timing::default(),
        warnings,
    );
    let solved = match outcome.kind {
        OutcomeKind::Sat(s) => Some(*s),
        _ => None,
    };
    let inst_atoms = prepared
        .bounds()
        .and_then(|b| b.inst.as_ref())
        .map(|p| p.atoms.clone())
        .unwrap_or_default();
    Some(Found {
        index: i,
        status: r.status,
        bounds: r.bounds,
        diagnostics: r.diagnostics,
        solved,
        inst_atoms,
    })
}

fn bounds_text(b: &BoundsJson, plain: bool) -> String {
    let mut items: Vec<String> = b.scopes.0.iter().map(|(k, v)| format!("{k} {v}")).collect();
    if let Some(n) = b.steps {
        items.push(format!("{n} steps"));
    }
    if items.is_empty() {
        return "なし".to_string();
    }
    items.join(if plain { ", " } else { "・" })
}

fn print_json(v: &Value) {
    match serde_json::to_string_pretty(v) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("uso800 eval: JSON にできません: {e}"),
    }
}

/// 式の診断の表示（キャレットつき）。
fn render_expr_diagnostics(expr: &str, ds: &[DiagnosticJson], plain: bool) -> String {
    let index = LineIndex::new(expr);
    let mut out = String::new();
    let n = ds
        .iter()
        .filter(|d| d.severity == uso800_syntax::Severity::Error)
        .count();
    out.push_str(&if plain {
        format!("エラー: 式に {n} 件\n")
    } else {
        format!("その式は読めません（{n} か所）\n")
    });
    for d in ds {
        out.push_str(&format!(
            "  [{}] {}:{}  {}\n",
            d.code, d.span.line, d.span.col, d.message
        ));
        let text = index.line_text(d.span.line);
        let chars: Vec<char> = text.chars().collect();
        let first = d.span.col.saturating_sub(1);
        let last = if d.span.end_line == d.span.line {
            d.span.end_col.saturating_sub(1)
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
        out.push_str(&format!(
            "    {text}\n    {}{}\n",
            " ".repeat(pad),
            "^".repeat(carets)
        ));
        if let Some(f) = &d.fix {
            out.push_str(&format!("    修正案: {}（{}）\n", f.title, f.replacement));
        }
    }
    out
}

/// 集合の値を上限で省いたときの案内（省いていなければ `None`）。黙って切らないために、全部で何個か・上げ方を言う。
fn truncation_hint(v: &uso800_core::query::QueryValue, max_tuples: usize) -> Option<String> {
    match v {
        uso800_core::query::QueryValue::Set {
            truncated: true,
            count,
            omitted,
            ..
        } => Some(format!(
            "値は全部で {count} 組ありますが、{max_tuples} 組で省きました（あと {omitted} 組）。全部見るには --max-tuples {count} 以上を付けてください（最大 {MAX_TUPLES_LIMIT}）"
        )),
        _ => None,
    }
}

/// 評価の 1 回分。
struct Session<'a> {
    parsed: &'a Parsed,
    source: &'a str,
    model: &'a Model,
    solved: &'a Solved,
    named: Vec<Skolem>,
    json: bool,
    plain: bool,
    command: Value,
    inst_atoms: Vec<(String, usize)>,
    /// 式の値（集合）に出す組の数の上限（`--max-tuples`）。
    max_tuples: usize,
}

impl Session<'_> {
    fn solution(&self) -> Solution<'_> {
        match &self.solved.trace {
            Some(t) => Solution::Trace(t),
            None => Solution::Instance(&self.solved.instance),
        }
    }

    /// 式を評価して表示する。誤りがあれば `false`。
    fn run(&self, expr: &str, state: Option<usize>) -> bool {
        let env = QueryEnv {
            file: &self.parsed.file,
            source: self.source,
            model: self.model,
            solution: self.solution(),
            named: &self.named,
            inst_atoms: &self.inst_atoms,
        };
        match evaluate(&env, expr, state, self.max_tuples) {
            Ok(q) => {
                self.show(&q);
                true
            }
            Err(QueryError::Spec(ds)) => {
                if self.json {
                    print_json(&json!({
                        "schema_version": uso800_core::result::SCHEMA_VERSION,
                        "ok": false,
                        "command": self.command,
                        "expr": expr,
                        "diagnostics": ds,
                    }));
                } else {
                    print!("{}", render_expr_diagnostics(expr, &ds, self.plain));
                }
                false
            }
            Err(e @ (QueryError::Usage { .. } | QueryError::Eval(_))) => {
                if self.json {
                    let (kind, ja, en) = match &e {
                        QueryError::Usage { ja, en } => ("usage", ja.clone(), en.clone()),
                        other => ("eval", other.message(), other.message()),
                    };
                    print_json(&json!({
                        "schema_version": uso800_core::result::SCHEMA_VERSION,
                        "ok": false,
                        "command": self.command,
                        "expr": expr,
                        "errors": [{ "kind": kind, "message": ja, "message_en": en }],
                    }));
                } else if self.plain {
                    println!("エラー: {}", e.message());
                } else {
                    println!("評価できません: {}", e.message());
                }
                false
            }
        }
    }

    fn show(&self, q: &QueryOutput) {
        if self.json {
            print_json(&json!({
                "schema_version": uso800_core::result::SCHEMA_VERSION,
                "ok": true,
                "command": self.command,
                "expr": q.expr,
                "state": q.state,
                "type": q.type_name,
                "value": q.value,
                "display": q.display(),
                "max_tuples": self.max_tuples,
                "hint": truncation_hint(&q.value, self.max_tuples),
            }));
            return;
        }
        let at = q.state.map_or(String::new(), |t| format!("[state {t}] "));
        if self.plain {
            println!("{at}{}", q.display());
        } else {
            println!("{at}{} = {}", q.expr, q.display());
        }
        if let Some(h) = truncation_hint(&q.value, self.max_tuples) {
            println!("注意: {h}");
        }
    }
}

/// 反例・例の証拠の名前つきの値を 1 行にする（`s = S0、d = D0`）。
fn witness_line(sol: Solution<'_>, model: &Model, named: &[Skolem]) -> String {
    let names = sol.names(model);
    named
        .iter()
        .map(|s| {
            let vals: Vec<String> = s
                .value
                .tuples
                .iter()
                .map(|t| {
                    t.iter()
                        .map(|a| {
                            names
                                .get(a)
                                .map_or_else(|| format!("#{a}"), |n| n.label.clone())
                        })
                        .collect::<Vec<_>>()
                        .join("->")
                })
                .collect();
            format!("{} = {}", s.name, vals.join("+"))
        })
        .collect::<Vec<_>>()
        .join("、")
}

pub fn run(args: &[String]) -> ExitCode {
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("uso800 eval: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let mut a = a;
    let mut text = match crate::read_spec("eval", &a.file) {
        Ok(s) => s,
        Err(code) => return code,
    };
    // `--table` に `--cmd` がなければ、`run { } for K` を最後に足して、その解（K は 1 から。解けた最初のもの）を使う
    if a.table.is_some()
        && a.cmd.is_none()
        && let Ok((_, l0)) = crate::load_spec("eval", &a.file, text.clone(), &a.inst_from)
        && let Some(m0) = l0.model.as_ref()
    {
        let idx = m0.commands.len();
        let mut chosen = format!("{text}\n\nrun {{ }} for 1\n");
        for k in 1..=SYNTH_MAX_SCOPE {
            let t = format!("{text}\n\nrun {{ }} for {k}\n");
            let Ok((src2, l)) = crate::load_spec("eval", &a.file, t.clone(), &a.inst_from) else {
                break;
            };
            let Some(m) = &l.model else { break };
            chosen = t;
            let info = SourceInfo {
                file: &a.file,
                text: &src2,
            };
            if solve_one(m, idx, &info, &[]).is_some_and(|f| f.solved.is_some()) {
                break;
            }
        }
        text = chosen;
        a.cmd = Some(idx.to_string());
    }
    let (source, loaded) = match crate::load_spec("eval", &a.file, text, &a.inst_from) {
        Ok(x) => x,
        Err(code) => return code,
    };
    if loaded.has_errors() || loaded.model.is_none() {
        let mut parsed = loaded.parsed;
        parsed.diagnostics = loaded.diagnostics;
        if a.json {
            crate::parse_cmd::print_json(&parsed);
        } else {
            print!("{}", render_text(&parsed, a.plain));
        }
        return ExitCode::from(EXIT_SPEC_ERROR);
    }
    let Some(model) = loaded.model else {
        return ExitCode::from(EXIT_SPEC_ERROR);
    };
    let warnings: Vec<_> = loaded
        .diagnostics
        .iter()
        .filter(|d| !d.is_error())
        .cloned()
        .collect();
    let src = SourceInfo {
        file: &a.file,
        text: &source,
    };

    // インスタンスを探す: --cmd があればそれ、なければ最初にインスタンスのあるコマンド
    let found = if let Some(c) = &a.cmd {
        let i = match select(&model, c) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("uso800 eval: {e}");
                return ExitCode::from(EXIT_USAGE);
            }
        };
        solve_one(&model, i, &src, &warnings)
    } else {
        let mut last = None;
        let mut hit = None;
        for i in 0..model.commands.len() {
            if let Some(f) = solve_one(&model, i, &src, &warnings) {
                if f.solved.is_some() {
                    hit = Some(f);
                    break;
                }
                last = Some(f);
            }
        }
        hit.or(last)
    };
    let Some(found) = found else {
        let msg = "評価するインスタンスを探すコマンドがありません（check か run を書いてください）";
        if a.json {
            print_json(&json!({
                "schema_version": uso800_core::result::SCHEMA_VERSION,
                "ok": false,
                "errors": [{ "kind": "no_solution", "message": msg,
                             "message_en": "there is no check/run command to find a solution to evaluate on" }],
            }));
        } else {
            println!("{msg}");
        }
        return ExitCode::from(1);
    };
    // 選んだコマンドに `--inst-from` の部分インスタンスを付けられなかったら（E0377）、黙らずに言う。
    // 付かないまま解くので、値は JSON のインスタンスではなく、そのコマンドの任意の解のもの（Round 60）
    let cspan = model.commands[found.index].span;
    for w in warnings
        .iter()
        .filter(|w| w.code == "E0377" && cspan.start <= w.span.start && w.span.end <= cspan.end)
    {
        eprintln!(
            "警告 [{}] {}（値は `--inst-from` のインスタンスではなく、このコマンドで見つけたインスタンスのものです）",
            w.code, w.message
        );
    }
    let name = command_name(&model, found.index);
    let command = json!({
        "index": found.index,
        "kind": command_kind(&model, found.index),
        "name": name,
    });
    let Some(solved) = &found.solved else {
        let range = bounds_text(&found.bounds, a.plain);
        let cands: Vec<Value> = (0..model.commands.len())
            .map(|i| {
                json!({
                    "index": i,
                    "kind": command_kind(&model, i),
                    "name": command_name(&model, i),
                })
            })
            .collect();
        // 上限超過・時間切れの理由（E0901・E0902）。「なぜ解がないか」を黙らない（Round 57）
        let reason: Vec<&uso800_syntax::DiagnosticJson> = found
            .diagnostics
            .iter()
            .filter(|d| d.code == "E0901" || d.code == "E0902")
            .collect();
        let reason_ja = reason
            .iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join(" / ");
        let hint = format!(
            "{}。ほかのコマンドで評価するには --cmd に名前か番号を渡してください（今のコマンドは {} 番）。あるのは次のとおりです:\n{}\n評価のためだけに `run {{ some X }} for 3` のようなコマンドを足してもかまいません",
            if a.cmd.is_some() {
                "--cmd で選んだコマンドに、評価できるインスタンスがありません"
            } else {
                "どのコマンドにも、評価できるインスタンスがありませんでした（--cmd を省くと、最初にインスタンスが見つかったコマンドを使います）"
            },
            found.index,
            list_commands(&model)
        );
        if a.json {
            print_json(&json!({
                "schema_version": uso800_core::result::SCHEMA_VERSION,
                "ok": false,
                "command": command,
                "status": found.status.as_str(),
                "errors": [{
                    "kind": "no_solution",
                    "message": format!("評価できるインスタンス（反例・例）がありません（status: {}、スコープ: {range}）{}", found.status.as_str(), if reason_ja.is_empty() { String::new() } else { format!("。理由: {reason_ja}") }),
                    "message_en": format!("no solution (counterexample or example) to evaluate on (status: {}){}", found.status.as_str(),
                        if reason.is_empty() { String::new() } else { format!(". Reason: {}", reason.iter().map(|d| format!("[{}] {}", d.code, d.message_en)).collect::<Vec<_>>().join(" / ")) }),
                }],
                "diagnostics": reason,
                "bounds": found.bounds,
                "commands": cands,
                "hint": hint,
            }));
        } else if a.plain {
            println!(
                "インスタンスなし: 評価できる反例・例がありません（status: {}、スコープ: {range}）",
                found.status.as_str()
            );
            if !reason_ja.is_empty() {
                println!("理由: {reason_ja}");
            }
            println!("{hint}");
        } else {
            println!(
                "評価するインスタンスがありません。嘘も、ほんとの例も見つかりませんでした（{range} のスコープで。status: {}）",
                found.status.as_str()
            );
            if !reason_ja.is_empty() {
                println!("理由: {reason_ja}");
            }
            println!("{hint}");
        }
        return ExitCode::from(1);
    };
    let named: Vec<Skolem> = solved
        .params
        .iter()
        .chain(&solved.witness)
        .cloned()
        .collect();
    let session = Session {
        parsed: &loaded.parsed,
        source: &source,
        model: &model,
        solved,
        named,
        json: a.json,
        plain: a.plain,
        command,
        inst_atoms: found.inst_atoms.clone(),
        max_tuples: a.max_tuples,
    };

    if let Some(name) = &a.table {
        return table(&a, &session, name);
    }

    // 1 回だけ評価する
    if let Some(expr) = &a.expr {
        return if session.run(expr, a.state) {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(EXIT_SPEC_ERROR)
        };
    }

    // REPL
    repl(&a, &session, found.status)
}

fn repl(a: &Args, s: &Session<'_>, status: Status) -> ExitCode {
    let n_states = s.solution().num_states();
    let tty = std::io::stdin().is_terminal();
    let mut state: Option<usize> = a.state;
    if !a.json && !a.plain {
        let w = witness_line(s.solution(), s.model, &s.named);
        let what = match status {
            Status::Violation | Status::Deadlock => "反例",
            _ => "例",
        };
        println!(
            "{what}の上で式を評価します（{}{}）。:help でヘルプ、:quit で終わります",
            s.command["name"]
                .as_str()
                .or(s.command["kind"].as_str())
                .unwrap_or("check"),
            if w.is_empty() {
                String::new()
            } else {
                format!("：{w}")
            }
        );
    }
    let mut any_error = false;
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    loop {
        if tty {
            print!("uso800> ");
            let _ = std::io::stdout().flush();
        }
        let Some(Ok(line)) = lines.next() else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(cmd) = line.strip_prefix(':') {
            let mut it = cmd.split_whitespace();
            match it.next() {
                Some("quit" | "q" | "exit") => break,
                Some("help" | "h") => {
                    println!(
                        "式を 1 行ずつ入力します。\n  :state N  評価する状態を変える（時相のインスタンス。0 から {}）\n  :quit     終わる",
                        n_states - 1
                    );
                }
                Some("state") => match it.next().map(str::parse::<usize>) {
                    Some(Ok(t)) if t < n_states => {
                        state = Some(t);
                        if !a.json {
                            println!("state {t} で評価します");
                        }
                    }
                    Some(Ok(t)) => {
                        println!("state {t} はありません（0 から {} まで）", n_states - 1);
                        any_error = true;
                    }
                    _ => {
                        println!("使い方: :state N");
                        any_error = true;
                    }
                },
                other => {
                    println!(
                        "知らないコマンド :{}（:help を見てください）",
                        other.unwrap_or("")
                    );
                    any_error = true;
                }
            }
            continue;
        }
        if !s.run(line, state) {
            any_error = true;
        }
    }
    if any_error {
        ExitCode::from(EXIT_SPEC_ERROR)
    } else {
        ExitCode::SUCCESS
    }
}

/// 表の行の上限（引数の組の数）。
const MAX_TABLE_ROWS: usize = 10_000;

/// 表の 1 つの引数の範囲（宣言した範囲の式を評価した原子の表示名）。
struct TableParam {
    name: String,
    domain: String,
    atoms: Vec<String>,
}

/// `--table NAME`: 述語・関数の引数の組を全部並べて、値を表にする（Round 31）。
/// 引数の範囲は、宣言した範囲の式（`z: Flag` の `Flag`）を評価した原子。範囲が `one`（既定）の引数だけ扱える。
fn table(a: &Args, s: &Session<'_>, name: &str) -> ExitCode {
    let fail = |kind: &str, msg: String| -> ExitCode {
        if a.json {
            print_json(&json!({
                "schema_version": uso800_core::result::SCHEMA_VERSION,
                "ok": false,
                "command": s.command,
                "table": name,
                "errors": [{ "kind": kind, "message": msg, "message_en": msg }],
            }));
        } else {
            println!(
                "{}{msg}",
                if a.plain {
                    "エラー: "
                } else {
                    "表にできません: "
                }
            );
        }
        ExitCode::from(EXIT_SPEC_ERROR)
    };
    let m = s.model;
    let (kind, params): (&str, Vec<_>) = if let Some(p) = m.preds.iter().find(|p| p.name == name) {
        ("pred", p.params.clone())
    } else if let Some(f) = m.funs.iter().find(|f| f.name == name) {
        ("fun", f.params.clone())
    } else {
        let mut names: Vec<&str> = m
            .preds
            .iter()
            .map(|p| p.name.as_str())
            .chain(m.funs.iter().map(|f| f.name.as_str()))
            .collect();
        names.sort_unstable();
        return fail(
            "unknown_name",
            format!(
                "述語・関数「{name}」はありません。あるのは: {}",
                names.join("、")
            ),
        );
    };
    let env = QueryEnv {
        file: &s.parsed.file,
        source: s.source,
        model: m,
        solution: s.solution(),
        named: &s.named,
        inst_atoms: &s.inst_atoms,
    };
    let state = a.state;
    let mut tp: Vec<TableParam> = Vec::new();
    for &v in &params {
        let lv = m.var(v);
        if lv.decl_mult != uso800_syntax::ast::DeclMult::One || lv.seq {
            return fail(
                "unsupported_param",
                format!(
                    "引数「{}」は `one`（既定）ではないので、全部の組を並べられません（`set` などは部分集合の数が爆発します）。`one` の引数だけの述語・関数にしてください",
                    lv.name
                ),
            );
        }
        let text = lv
            .domain
            .as_ref()
            .and_then(|d| s.source.get(d.span.start..d.span.end))
            .map(str::to_string);
        let Some(text) = text else {
            return fail(
                "unsupported_param",
                format!("引数「{}」の定義域の式を読めません", lv.name),
            );
        };
        let q = match evaluate(&env, &text, state, MAX_TABLE_ROWS + 1) {
            Ok(q) => q,
            Err(e) => {
                return fail(
                    "domain",
                    format!(
                        "引数「{}」の定義域（{text}）を評価できません: {}",
                        lv.name,
                        e.message()
                    ),
                );
            }
        };
        let uso800_core::query::QueryValue::Set {
            arity: 1,
            tuples,
            truncated: false,
            ..
        } = q.value
        else {
            return fail(
                "domain",
                format!(
                    "引数「{}」の定義域（{text}）は、原子の集合（1 項。{MAX_TABLE_ROWS} 個まで）にしてください",
                    lv.name
                ),
            );
        };
        tp.push(TableParam {
            name: lv.name.clone(),
            domain: text,
            atoms: tuples.into_iter().map(|t| t[0].label.clone()).collect(),
        });
    }
    let total = tp
        .iter()
        .try_fold(1usize, |acc, p| acc.checked_mul(p.atoms.len()))
        .unwrap_or(usize::MAX);
    if total > MAX_TABLE_ROWS {
        return fail(
            "too_many_rows",
            format!(
                "引数の組が上限（{MAX_TABLE_ROWS} 行）を超えます（{}）",
                tp.iter()
                    .map(|p| format!("{} は {} 個", p.name, p.atoms.len()))
                    .collect::<Vec<_>>()
                    .join("、")
            ),
        );
    }
    // 行（引数の組）。最後の引数が速く変わる順
    let rows: Vec<Vec<String>> = (0..total)
        .map(|n| {
            let mut rest = n;
            let mut r = vec![String::new(); tp.len()];
            for (i, p) in tp.iter().enumerate().rev() {
                r[i] = p.atoms[rest % p.atoms.len()].clone();
                rest /= p.atoms.len();
            }
            r
        })
        .collect();
    // 値: 述語は 1 回の内包（真になる組の集合）で、関数は行ごとに評価する
    let mut values: Vec<(Value, String)> = Vec::with_capacity(rows.len());
    // 値（集合）を `--max-tuples` で省いた行の数
    let mut n_truncated = 0usize;
    if kind == "pred" {
        let truth: Option<std::collections::HashSet<Vec<String>>> = if tp.is_empty() {
            None
        } else {
            let decls = tp
                .iter()
                .enumerate()
                .map(|(i, p)| format!("_t{i}: ({})", p.domain))
                .collect::<Vec<_>>()
                .join(", ");
            let args = (0..tp.len())
                .map(|i| format!("_t{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let expr = format!("{{{decls} | {name}[{args}]}}");
            match evaluate(&env, &expr, state, MAX_TABLE_ROWS + 1) {
                Ok(q) => match q.value {
                    uso800_core::query::QueryValue::Set {
                        tuples,
                        truncated: false,
                        ..
                    } => Some(
                        tuples
                            .into_iter()
                            .map(|t| t.into_iter().map(|x| x.label).collect())
                            .collect(),
                    ),
                    _ => return fail("eval", format!("{expr} を評価できません")),
                },
                Err(e) => {
                    return fail("eval", format!("{expr} を評価できません: {}", e.message()));
                }
            }
        };
        for r in &rows {
            let v = match &truth {
                Some(t) => t.contains(r),
                None => match evaluate(&env, name, state, 1) {
                    Ok(q) => q.value.as_bool().unwrap_or(false),
                    Err(e) => {
                        return fail("eval", format!("{name} を評価できません: {}", e.message()));
                    }
                },
            };
            values.push((json!(v), v.to_string()));
        }
    } else {
        for r in &rows {
            let expr = if tp.is_empty() {
                name.to_string()
            } else {
                format!("{name}[{}]", r.join(", "))
            };
            match evaluate(&env, &expr, state, a.max_tuples) {
                Ok(q) => {
                    if truncation_hint(&q.value, a.max_tuples).is_some() {
                        n_truncated += 1;
                    }
                    values.push((json!(q.value), q.display()));
                }
                Err(e) => {
                    return fail("eval", format!("{expr} を評価できません: {}", e.message()));
                }
            }
        }
    }
    let n_true = values.iter().filter(|(v, _)| *v == json!(true)).count();
    if a.json {
        let rows_json: Vec<Value> = rows
            .iter()
            .zip(&values)
            .map(|(r, (v, _))| json!({ "args": r, "value": v }))
            .collect();
        print_json(&json!({
            "schema_version": uso800_core::result::SCHEMA_VERSION,
            "ok": true,
            "command": s.command,
            "state": state,
            "table": {
                "name": name,
                "kind": kind,
                "params": tp.iter().map(|p| json!({
                    "name": p.name, "domain": p.domain, "size": p.atoms.len(),
                })).collect::<Vec<_>>(),
                "count": rows.len(),
                "true_count": if kind == "pred" { json!(n_true) } else { Value::Null },
                "max_tuples": a.max_tuples,
                "truncated_rows": n_truncated,
                "rows": rows_json,
            },
        }));
        return ExitCode::SUCCESS;
    }
    // 文字の表（列をそろえる）
    let mut header: Vec<String> = tp.iter().map(|p| p.name.clone()).collect();
    header.push("値".to_string());
    let cells: Vec<Vec<String>> = rows
        .iter()
        .zip(&values)
        .map(|(r, (_, shown))| {
            let mut c = r.clone();
            c.push(shown.clone());
            c
        })
        .collect();
    let text_width = |t: &str| -> usize { t.chars().map(display_width).sum() };
    let widths: Vec<usize> = (0..header.len())
        .map(|col| {
            std::iter::once(&header[col])
                .chain(cells.iter().map(|c| &c[col]))
                .map(|t| text_width(t))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |c: &[String]| -> String {
        c.iter()
            .enumerate()
            .map(|(i, t)| format!("{t}{}", " ".repeat(widths[i].saturating_sub(text_width(t)))))
            .collect::<Vec<_>>()
            .join(" | ")
            .trim_end()
            .to_string()
    };
    let at = state.map_or(String::new(), |t| format!(" [state {t}]"));
    if kind == "pred" {
        println!("{kind} {name}: {} 行（真 {n_true}）{at}", rows.len());
    } else {
        println!("{kind} {name}: {} 行{at}", rows.len());
    }
    println!("{}", line(&header));
    for c in &cells {
        println!("{}", line(c));
    }
    if n_truncated > 0 {
        println!(
            "注意: 値を {} 組で省いた行が {n_truncated} 行あります。全部見るには --max-tuples を増やしてください（最大 {MAX_TUPLES_LIMIT}）",
            a.max_tuples
        );
    }
    ExitCode::SUCCESS
}
