//! `uso800 simulate <file.uso> [--runs N] [--steps M] [--seed S] [--scope N] [--bits N] [--invariants claim|assume]
//!  [--assert NAME]... [--observe EXPR]... [--out FILE] [--cases FILE] [--cases-format log|trace] [--rejects K] [--json] [--plain]`
//!
//! ランダムなシミュレーション。初期状態を SAT で選び、有効な操作を乱択して進め、毎ステップ `invariant` と
//! `assert always P` を評価器で見る。仕様は `docs/spec/conformance.md` の 11 章。
//!
//! 乱択なので、見つからなくても「成り立つ」とは言えない（結果の `bounds.complete` は常に `false`）。
//!
//! 終了コード: `0` = 反例なし（調べたスコープで）、`1` = 反例あり（またはスコープの中に初期状態がない）、`2` = 仕様の誤り・未対応、
//! `3` = 上限・`--timeout`（status `timeout`・診断 `E0902`。Round 25）、`64` = 使い方の誤り、`70` = 内部エラー。

use std::process::ExitCode;

use uso800_core::result::SourceInfo;
use uso800_core::run::simulate::{
    SimInvariants, SimOptions, SimulateJson, compile_observation, simulate_json,
};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;
use uso800_syntax::{Diagnostic, Severity};

use crate::face;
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

const USAGE: &str = "使い方: uso800 simulate <file.uso> [--runs N] [--steps M] [--seed S] [--scope N] [--bits N] [--invariants claim|assume] [--assert NAME] [--observe EXPR] [--out FILE] [--cases FILE] [--rejects K] [--cover ACTION[,ACTION…]] [--weight ACTION=N] [--timeout SEC] [--json] [--plain]";

struct Args {
    file: String,
    runs: usize,
    steps: usize,
    seed: u64,
    scope: usize,
    bits: Option<i64>,
    assume: bool,
    asserts: Vec<String>,
    observe: Vec<String>,
    out: Option<String>,
    cases: Option<String>,
    cases_trace: bool,
    rejects: usize,
    cover: Vec<String>,
    weights: Vec<(String, usize)>,
    json: bool,
    plain: bool,
    timeout: Option<f64>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let d = SimOptions::default();
    let mut a = Args {
        file: String::new(),
        runs: d.runs,
        steps: d.steps,
        seed: d.seed,
        scope: d.scope,
        bits: None,
        assume: false,
        asserts: Vec::new(),
        observe: Vec::new(),
        out: None,
        cases: None,
        cases_trace: false,
        rejects: 0,
        cover: Vec::new(),
        weights: Vec::new(),
        json: false,
        plain: false,
        timeout: None,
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
            "--timeout" => a.timeout = Some(crate::solve_cmd::timeout_arg(inline, args, &mut i)?),
            "--runs" | "--steps" | "--seed" | "--scope" | "--bits" | "--invariants"
            | "--assert" | "--observe" | "--out" | "--cases" | "--cases-format" | "--rejects"
            | "--cover" | "--weight" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                let num = |min: usize| -> Result<usize, String> {
                    match v.parse::<usize>() {
                        Ok(n) if n >= min => Ok(n),
                        _ => Err(format!("{key} には {min} 以上の整数が必要です（{v}）")),
                    }
                };
                match key {
                    "--runs" => a.runs = num(1)?,
                    "--steps" => a.steps = num(1)?,
                    "--scope" => a.scope = num(1)?,
                    "--bits" => a.bits = Some(num(1)? as i64),
                    "--rejects" => a.rejects = num(0)?,
                    "--seed" => {
                        a.seed = v
                            .parse::<u64>()
                            .map_err(|_| format!("--seed には 0 以上の整数が必要です（{v}）"))?
                    }
                    "--invariants" => match v.as_str() {
                        "claim" => a.assume = false,
                        "assume" => a.assume = true,
                        _ => return Err(format!("--invariants は claim か assume です（{v}）")),
                    },
                    "--cover" => a.cover.extend(
                        v.split(',')
                            .map(str::trim)
                            .filter(|x| !x.is_empty())
                            .map(str::to_string),
                    ),
                    "--weight" => {
                        let bad = || {
                            format!(
                                "--weight には ACTION=N（N は 0 以上の整数）の形が必要です（{v}）"
                            )
                        };
                        let (n, w) = v.split_once('=').ok_or_else(bad)?;
                        let w = w.trim().parse::<usize>().map_err(|_| bad())?;
                        a.weights.push((n.trim().to_string(), w));
                    }
                    "--assert" => a.asserts.push(v),
                    "--observe" => a.observe.push(v),
                    "--out" => a.out = Some(v),
                    "--cases-format" => {
                        a.cases_trace = match v.as_str() {
                            "log" => false,
                            "trace" => true,
                            _ => {
                                return Err(format!("--cases-format は log か trace です（{v}）"));
                            }
                        }
                    }
                    _ => a.cases = Some(v),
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
    Ok(a)
}

pub fn run(args: &[String]) -> ExitCode {
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("uso800 simulate: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let source = match crate::read_spec("simulate", &a.file) {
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
    let warnings: Vec<Diagnostic> = loaded
        .diagnostics
        .iter()
        .filter(|d| !d.is_error())
        .cloned()
        .collect();
    let mut observations = Vec::new();
    for e in &a.observe {
        match compile_observation(&loaded.parsed.file, &source, e) {
            Ok(o) => observations.push(o),
            Err(ds) => {
                eprintln!("uso800 simulate: --observe の式 `{e}` が読めません:");
                for d in ds {
                    eprintln!("  [{}] {}", d.code, d.message);
                }
                return ExitCode::from(EXIT_SPEC_ERROR);
            }
        }
    }
    let opts = SimOptions {
        runs: a.runs,
        steps: a.steps,
        seed: a.seed,
        scope: a.scope,
        bits: a.bits,
        invariants: if a.assume {
            SimInvariants::Assume
        } else {
            SimInvariants::Claim
        },
        asserts: (!a.asserts.is_empty()).then(|| a.asserts.clone()),
        observations,
        collect_cases: a.cases.is_some(),
        rejects_per_run: a.rejects,
        cover: a.cover.clone(),
        weights: a.weights.clone(),
    };
    {
        use uso800_core::run::testgen::resolve_actions;
        let names: Vec<String> = a
            .cover
            .iter()
            .cloned()
            .chain(a.weights.iter().map(|(n, _)| n.clone()))
            .collect();
        if let Err(e) = resolve_actions(&model, &names) {
            eprintln!(
                "uso800 simulate: [{}] --cover・--weight: {e}",
                uso800_syntax::codes::COVER_UNKNOWN
            );
            return ExitCode::from(EXIT_USAGE);
        }
    }
    let src = SourceInfo {
        file: &a.file,
        text: &source,
    };
    // シミュレーション全体で 1 つの期限
    let limit = uso800_core::sat::set_time_limit(a.timeout);
    let looking = face::Looking::start(a.plain || a.json);
    let r = simulate_json::<BatSatBackend>(&model, &src, &warnings, &opts);
    drop(looking);
    drop(limit);
    if let Some(path) = &a.out {
        let log = r
            .result
            .as_ref()
            .and_then(|x| x.violation.as_ref())
            .map(|v| &v.log);
        match log {
            Some(l) => {
                if let Err(e) = write_json(path, l) {
                    eprintln!("uso800 simulate: {path} に書けません: {e}");
                    return ExitCode::from(EXIT_USAGE);
                }
            }
            None => eprintln!("uso800 simulate: 反例がないので --out には何も書きません"),
        }
    }
    if let Some(path) = &a.cases {
        let cases: Vec<serde_json::Value> = if a.cases_trace {
            let plain: Vec<serde_json::Value> = r.cases.iter().map(|c| c.0.clone()).collect();
            match uso800_core::run::testgen::cases_to_trace_form(&model, &plain) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("uso800 simulate: --cases-format trace: {e}");
                    return ExitCode::from(EXIT_INTERNAL);
                }
            }
        } else {
            r.cases.iter().map(|c| c.0.clone()).collect()
        };
        let doc = serde_json::json!({ "cases": cases });
        if let Err(e) = write_json(path, &doc) {
            eprintln!("uso800 simulate: {path} に書けません: {e}");
            return ExitCode::from(EXIT_USAGE);
        }
    }
    if a.json {
        print_value(&r);
    } else if a.plain {
        print!("{}", render(&r, &a));
    } else {
        face::print(&render(&r, &a));
    }
    ExitCode::from(match r.status {
        "no_violation_found" => 0,
        "violation" | "unsat" => 1,
        "unsupported" => EXIT_SPEC_ERROR,
        "resource_limit" | "timeout" => EXIT_LIMIT,
        _ => EXIT_INTERNAL,
    })
}

fn write_json<T: serde::Serialize>(path: &str, v: &T) -> Result<(), String> {
    let s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    std::fs::write(path, format!("{s}\n")).map_err(|e| e.to_string())
}

fn action_text(v: &serde_json::Value) -> String {
    let name = v["name"].as_str().unwrap_or("?");
    match v["args"].as_object() {
        Some(m) if !m.is_empty() => {
            let parts: Vec<String> = m
                .iter()
                .map(|(k, x)| match x.as_str() {
                    Some(s) => format!("{k}={s}"),
                    None => format!("{k}={x}"),
                })
                .collect();
            format!("{name}[{}]", parts.join(", "))
        }
        _ => name.to_string(),
    }
}

fn render(r: &SimulateJson, a: &Args) -> String {
    let plain = a.plain;
    let mut out = String::new();
    for d in &r.diagnostics {
        if d.severity == Severity::Error {
            out.push_str(&format!("エラー [{}] {}\n", d.code, d.message));
        } else {
            out.push_str(&format!(
                "警告 [{}] {}:{}  {}\n",
                d.code, d.span.line, d.span.col, d.message
            ));
        }
    }
    let Some(res) = &r.result else {
        return out;
    };
    let s = &res.stats;
    if r.status == "unsat" {
        out.push_str(if plain {
            "シミュレーションできません: このスコープには初期状態が 1 つもありません（仕様が矛盾している可能性があります）\n"
        } else {
            "初期状態が 1 つもありません！ 仕様がどこかで矛盾していませんか？\n"
        });
    }
    if let Some(v) = &res.violation {
        out.push_str(&if plain {
            format!("反例: {}\n", v.message)
        } else {
            format!("{} 嘘はっけん！ {}\n", face::FOUND, v.message)
        });
        let path: Vec<String> = v.actions.iter().map(action_text).collect();
        out.push_str(&format!(
            "  操作の列（{} 回）: {}\n",
            path.len(),
            if path.is_empty() {
                "（初期状態ですでに破れています）".to_string()
            } else {
                path.join(" → ")
            }
        ));
        out.push_str(&format!(
            "  再現: uso800 simulate {} --seed {} --runs 1 --steps {} --scope {}{}\n",
            a.file,
            v.run_seed,
            a.steps,
            a.scope,
            if a.assume { " --invariants assume" } else { "" }
        ));
        out.push_str("  トレースは --out FILE で書き出せます（uso800 trace に渡せるログの形）\n");
    } else if r.status == "no_violation_found" {
        out.push_str(&if plain {
            "反例は見つかりませんでした（乱択なので、成り立つとは言えません）\n".to_string()
        } else {
            format!("{} ランダムにたどりましたが、嘘は見つかりませんでした。ただし、見つからないことは「ない」ことではありません\n", face::NOT_FOUND)
        });
    }
    out.push_str(&format!(
        "調べたこと: トレース {} 本（頼んだのは {}）・操作 延べ {} 回（1 本あたり {}〜{}、上限 {}）・状態 延べ {}（重複を除くと {}）\n",
        s.runs_done, r.bounds.runs, s.steps_total, s.steps_min, s.steps_max, r.bounds.steps, s.states_total, s.distinct_states
    ));
    let ended: Vec<String> = s
        .ended
        .0
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(k, n)| format!("{k} {n}"))
        .collect();
    out.push_str(&format!("  トレースの終わり方: {}\n", ended.join("・")));
    out.push_str("  網羅の表（操作ごとの、延べ回数・出現したトレースの本数）:\n");
    let w = s
        .actions
        .iter()
        .map(|x| x.name.chars().count())
        .max()
        .unwrap_or(0);
    for x in &s.actions {
        out.push_str(&format!(
            "    {:<w$}  延べ {:>4} 回・{:>3} 本に出現{}{}\n",
            x.name,
            x.taken,
            x.runs,
            if x.weight != 1 {
                format!("（重み {}）", x.weight)
            } else {
                String::new()
            },
            if x.required { "（--cover）" } else { "" },
        ));
    }
    if let Some(c) = &res.coverage {
        out.push_str(&format!(
            "  --cover（{}）をすべて含んだトレース: {} 本\n",
            c.cover.join("、"),
            c.runs_covering
        ));
    }
    if s.blocked > 0 {
        out.push_str(&format!(
            "  選んだ操作が次の状態を作れず、選び直した回数: {}\n",
            s.blocked
        ));
    }
    out.push_str(&format!(
        "  見た性質: invariant {} 個・assert {} 個（invariant は {}）\n",
        res.checked.invariants.len(),
        res.checked.asserts.len(),
        r.bounds.invariants
    ));
    for k in &res.checked.skipped {
        out.push_str(&format!("  飛ばした: {} … {}\n", k.what, k.reason));
    }
    for o in &res.observations {
        out.push_str(&if o.never {
            format!(
                "  観測 `{}`: 1 本のトレースでも着きませんでした（仕様が空か、スコープ・長さが足りないかもしれません）\n",
                o.expr
            )
        } else {
            format!(
                "  観測 `{}`: {} 本のトレースで着きました（最初は状態 {}、延べ {} 状態）\n",
                o.expr,
                o.runs_reached,
                o.first_state.unwrap_or(0),
                o.states_reached
            )
        });
    }
    let sc: Vec<String> = r
        .bounds
        .scopes
        .0
        .iter()
        .map(|(k, v)| format!("{k} {v}"))
        .collect();
    out.push_str(&format!(
        "スコープ: {}、種 {}（乱数 {}）。{}\n",
        sc.join(if plain { ", " } else { "・" }),
        r.bounds.seed,
        r.bounds.generator,
        res.note
    ));
    if let Some(p) = &a.cases {
        out.push_str(&format!(
            "ケース（accept {} 件・reject {} 件）を {p} に書きました（`testgen` と同じ形）\n",
            r.cases.iter().filter(|c| c.0["expect"] == "accept").count(),
            r.cases.iter().filter(|c| c.0["expect"] == "reject").count()
        ));
    }
    out
}
