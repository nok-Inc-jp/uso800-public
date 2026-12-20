//! `uso800 testgen <file.uso> [--count N] [--steps K] [--scope N] [--bits N] [--rejects M] [--json] [--out FILE] [--plain]`
//!
//! 仕様から、実装のテストケース（accept = 受け入れるべき、reject = 拒むべき）を、`uso800 trace` が読む
//! ログと同じ形で出す。ケースの形・意味・限界は `docs/spec/conformance.md`。
//!
//! 終了コード: `0` = ケースを出した、`1` = スコープの中に accept のケースがない（仕様が矛盾している）、
//! `2` = 仕様の誤り・未対応、`3` = 上限・`--timeout`（ケースを 1 つも出せなかった。status `timeout`・診断 `E0902`。Round 25）、
//! `64` = 使い方の誤り、`70` = 内部エラー。accept の数え上げの途中で時間切れのときは、出せた分を出して `0`
//! （`bounds.timed_out: true`・`bounds.exhausted: false`・警告 `E0902`）。

use std::process::ExitCode;

use serde_json::Value;
use uso800_core::result::SourceInfo;
use uso800_core::run::testgen::{GenOptions, TestgenJson, generate_json};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;
use uso800_syntax::{Diagnostic, Severity};

use crate::parse_cmd::{print_json, render_text};
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const EXIT_LIMIT: u8 = 3;
const EXIT_INTERNAL: u8 = 70;

const USAGE: &str = "使い方: uso800 testgen <file.uso> [--count N] [--steps K] [--scope N] [--bits N] [--rejects M] [--cover ACTION[,ACTION…]] [--single-term] [--json] [--out FILE] [--plain] [--format json|itf|trace] [--timeout SEC]";

struct Args {
    file: String,
    opts: GenOptions,
    json: bool,
    plain: bool,
    out: Option<String>,
    itf: bool,
    trace: bool,
    timeout: Option<f64>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        file: String::new(),
        opts: GenOptions::default(),
        json: false,
        plain: false,
        out: None,
        itf: false,
        trace: false,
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
            "--single-term" => a.opts.single_term = true,
            "--timeout" => a.timeout = Some(crate::solve_cmd::timeout_arg(inline, args, &mut i)?),
            "--count" | "--steps" | "--scope" | "--bits" | "--rejects" | "--out" | "--format"
            | "--cover" => {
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
                    "--count" => a.opts.count = num(1)?,
                    "--steps" => a.opts.steps = num(1)?,
                    "--scope" => a.opts.scope = num(1)?,
                    "--rejects" => a.opts.rejects_per_action = num(0)?,
                    "--cover" => a.opts.cover.extend(
                        v.split(',')
                            .map(str::trim)
                            .filter(|x| !x.is_empty())
                            .map(str::to_string),
                    ),
                    "--bits" => a.opts.bits = Some(num(1)? as i64),
                    "--format" => {
                        (a.itf, a.trace) = match v.as_str() {
                            "json" => (false, false),
                            "itf" => (true, false),
                            "trace" => (false, true),
                            _ => {
                                return Err(format!(
                                    "--format は json・itf・trace のどれかです（{v}）"
                                ));
                            }
                        }
                    }
                    _ => a.out = Some(v),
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
    let mut a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("uso800 testgen: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let source = match crate::read_spec("testgen", &a.file) {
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
    let src = SourceInfo {
        file: &a.file,
        text: &source,
    };
    if let Err(e) = uso800_core::run::testgen::resolve_actions(&model, &a.opts.cover) {
        eprintln!(
            "uso800 testgen: [{}] --cover: {e}",
            uso800_syntax::codes::COVER_UNKNOWN
        );
        return ExitCode::from(EXIT_USAGE);
    }
    if a.trace && model.actions.is_empty() {
        eprintln!(
            "uso800 testgen: --format trace は、action のある仕様（状態遷移）だけに使えます\n{USAGE}"
        );
        return ExitCode::from(EXIT_USAGE);
    }
    a.opts.trace_form = a.trace;
    // 生成全体で 1 つの期限
    let limit = uso800_core::sat::set_time_limit(a.timeout);
    let r = generate_json::<BatSatBackend>(&model, &src, &warnings, &a.opts);
    drop(limit);
    if a.itf {
        return write_itf(&model, &r, &a);
    }
    let pretty = match serde_json::to_string_pretty(&r) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("uso800 testgen: JSON にできません: {e}");
            return ExitCode::from(EXIT_INTERNAL);
        }
    };
    if let Some(path) = &a.out
        && let Err(e) = std::fs::write(path, format!("{pretty}\n"))
    {
        eprintln!("uso800 testgen: {path} に書けません: {e}");
        return ExitCode::from(EXIT_USAGE);
    }
    if a.json || a.trace {
        if a.out.is_none() {
            println!("{pretty}");
        }
    } else {
        print!("{}", render(&r, a.plain, a.out.as_deref()));
    }
    ExitCode::from(match r.status {
        "ok" => 0,
        "unsat" => 1,
        "unsupported" => EXIT_SPEC_ERROR,
        "resource_limit" | "timeout" => EXIT_LIMIT,
        _ => EXIT_INTERNAL,
    })
}

fn action_text(v: &Value) -> String {
    let name = v["name"].as_str().unwrap_or("?");
    match v["args"].as_object() {
        Some(m) if !m.is_empty() => {
            let parts: Vec<String> = m
                .iter()
                .map(|(k, x)| match x {
                    Value::String(s) => format!("{k}={s}"),
                    other => format!("{k}={other}"),
                })
                .collect();
            format!("{name}[{}]", parts.join(", "))
        }
        _ => name.to_string(),
    }
}

/// reject（`step`）のケースが、どの accept のトレースの何番目の状態から来たかを探す。
/// 手がかりは、拒むべき操作の前までの `actions`・`states` と、`sigs`・`static` が、accept の先頭と同じこと。
/// 同じ前置きを持つ accept が複数あれば、すべて挙げる。どれにも当たらなければ `None`
/// （出さなかった accept から来たもの。状態の中身を添えるので、それでも見分けられる）。
fn origin_ids(c: &Value, all: &[&Value]) -> Vec<String> {
    let (Some(acts), Some(states)) = (c["actions"].as_array(), c["states"].as_array()) else {
        return Vec::new();
    };
    all.iter()
        .filter(|a| a["kind"] == "trace")
        .filter(|a| {
            let (Some(aa), Some(ast)) = (a["actions"].as_array(), a["states"].as_array()) else {
                return false;
            };
            a["sigs"] == c["sigs"]
                && a["static"] == c["static"]
                && aa.len() >= acts.len()
                && ast.len() >= states.len()
                && aa[..acts.len()] == acts[..]
                && ast[..states.len()] == states[..]
        })
        .filter_map(|a| a["id"].as_str().map(str::to_string))
        .collect()
}

/// 組の 1 つの要素（原子）の表示。名前は文字列、整数は数、文字列の原子は `{"str": …}`（Round 41 で、整数と文字列が `?` になる誤りを直した）。
fn atom_text(x: &Value) -> String {
    match x {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Object(o) => o
            .get("str")
            .and_then(Value::as_str)
            .map_or_else(|| "?".to_string(), |s| format!("{s:?}")),
        _ => "?".to_string(),
    }
}

/// 状態（関係名 → 組の配列）を 1 行にする。空の関係は省く。
fn state_text(st: &Value) -> String {
    let Some(m) = st.as_object() else {
        return String::new();
    };
    let parts: Vec<String> = m
        .iter()
        .filter_map(|(k, v)| {
            let ts = v.as_array().filter(|a| !a.is_empty())?;
            let items: Vec<String> = ts
                .iter()
                .map(|t| match t.as_array() {
                    Some(xs) => xs.iter().map(atom_text).collect::<Vec<_>>().join("→"),
                    None => atom_text(t),
                })
                .collect();
            Some(format!("{k}={{{}}}", items.join(", ")))
        })
        .collect();
    if parts.is_empty() {
        "（関係はすべて空）".to_string()
    } else {
        parts.join(" ")
    }
}

fn case_line(c: &Value, all: &[&Value]) -> String {
    let id = c["id"].as_str().unwrap_or("?");
    let kind = c["kind"].as_str().unwrap_or("?");
    let detail = match kind {
        "trace" => {
            let acts: Vec<String> = c["actions"]
                .as_array()
                .map(|xs| xs.iter().map(action_text).collect())
                .unwrap_or_default();
            format!(
                "状態 {} 個: {}",
                c["states"].as_array().map_or(0, Vec::len),
                if acts.is_empty() {
                    "（action なし）".to_string()
                } else {
                    acts.join(" → ")
                }
            )
        }
        "step" => {
            let k = c["states"]
                .as_array()
                .map_or(0, |s| s.len().saturating_sub(1));
            let path: Vec<String> = c["actions"]
                .as_array()
                .map(|xs| xs.iter().map(action_text).collect())
                .unwrap_or_default();
            // どのトレースのどの状態か、そこへ至る操作、その状態の中身、偽になるガードを添える。
            // （状態の番号と操作が同じ reject が並んでも、別のトレースから来たものを見分けるため）
            let ids = origin_ids(c, all);
            let from = if ids.is_empty() {
                String::new()
            } else {
                format!("{} の", ids.join("・"))
            };
            let way = if path.is_empty() {
                "初期状態".to_string()
            } else {
                format!("{} のあと", path.join(" → "))
            };
            let st = c["states"]
                .as_array()
                .and_then(|s| s.last())
                .map(state_text)
                .unwrap_or_default();
            let guard = c["failed_guards"]
                .as_array()
                .map(|g| {
                    g.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .filter(|g| !g.is_empty())
                .map_or(String::new(), |g| format!(" [偽のガード: {g}]"));
            format!(
                "{from}状態 {k}（{way}）: {st} で {} は拒む{guard}",
                action_text(&c["attempt"])
            )
        }
        _ => match c["violates"].as_str() {
            Some(v) => format!("{v} だけを破る"),
            None => {
                let sigs: Vec<String> = c["sigs"]
                    .as_object()
                    .map(|m| {
                        m.iter()
                            .map(|(k, v)| format!("{k} {}", v.as_array().map_or(0, Vec::len)))
                            .collect()
                    })
                    .unwrap_or_default();
                if sigs.is_empty() {
                    "（空のインスタンス）".to_string()
                } else {
                    sigs.join("・")
                }
            }
        },
    };
    format!("  {id:<12} {kind:<9} {detail}")
}

/// テキスト表示。
pub fn render(r: &TestgenJson, plain: bool, out_path: Option<&str>) -> String {
    let mut out = String::new();
    for d in r.diagnostics.iter() {
        if d.severity == Severity::Error {
            out.push_str(&format!("エラー [{}] {}\n", d.code, d.message));
        } else {
            out.push_str(&format!(
                "警告 [{}] {}:{}  {}\n",
                d.code, d.span.line, d.span.col, d.message
            ));
        }
    }
    let Some(s) = &r.summary else {
        return out;
    };
    if r.status == "unsat" {
        out.push_str(if plain {
            "ケースなし: このスコープには、仕様を満たす例が 1 つもありません（仕様が矛盾している可能性があります）\n"
        } else {
            "仕様を満たす例が 1 つもありません！ 仕様がどこかで矛盾していませんか？\n"
        });
    } else {
        out.push_str(&if plain {
            format!(
                "テストケース: accept {} 件・reject {} 件（{}）\n",
                s.accept,
                s.reject,
                if s.mode == "structure" {
                    "構造の仕様"
                } else {
                    "状態遷移の仕様"
                }
            )
        } else {
            format!(
                "実装を試すケースを作りました！ 受け入れるべき {} 件・拒むべき {} 件\n",
                s.accept, s.reject
            )
        });
        let all: Vec<&Value> = r.cases.iter().map(|c| &c.0).collect();
        for c in &all {
            out.push_str(&case_line(c, &all));
            out.push('\n');
        }
    }
    for k in &r.skipped {
        out.push_str(&format!("  飛ばした: {} … {}\n", k.what, k.reason));
    }
    if let Some(c) = &r.coverage {
        out.push_str(&format!(
            "網羅の表（accept のトレース {} 本の中の、操作ごとの出現）:\n",
            c.cases
        ));
        let w = c
            .actions
            .iter()
            .map(|x| x.name.chars().count())
            .max()
            .unwrap_or(0);
        for x in &c.actions {
            out.push_str(&format!(
                "  {:<w$}  延べ {:>3} 回・{:>2} 本に出現{}\n",
                x.name,
                x.occurrences,
                x.cases,
                if x.required { "  （--cover）" } else { "" },
            ));
        }
        if let (Some(d), Some(min), Some(mean)) =
            (c.distinct_sequences, c.min_distance, c.mean_distance)
        {
            out.push_str(&format!(
                "  操作の列の違い: {} 本中 {d} 通り・2 本ずつの違う位置の数は最小 {min}・平均 {mean}\n",
                c.cases
            ));
        }
    }
    if let Some(rc) = &r.reject_coverage {
        out.push_str(&format!(
            "reject の網羅（ガードの項ごと）: 1 項だけ偽 {} 件・2 項以上偽 {} 件。状態を読む項 {} 個のうち {} 個を出せた\n",
            rc.single, rc.multi, rc.state_terms, rc.state_terms_covered
        ));
        let w = rc
            .terms
            .iter()
            .map(|x| x.action.chars().count())
            .max()
            .unwrap_or(0);
        for x in &rc.terms {
            let status = match x.status {
                "covered" => format!("{} 件", x.rejects),
                "not_selected" => "上限で出さず".to_string(),
                "unfalsifiable" => "このスコープでは偽にできない".to_string(),
                _ => "確かめきれず".to_string(),
            };
            out.push_str(&format!(
                "  {:<w$}  [{}] `{}` … {status}\n",
                x.action,
                if x.kind == "state" {
                    "状態"
                } else {
                    "引数"
                },
                x.term,
            ));
        }
    }
    let b = &r.bounds;
    let scopes: Vec<String> = b.scopes.0.iter().map(|(k, v)| format!("{k} {v}")).collect();
    let mut range = format!("スコープ: {}", scopes.join(if plain { ", " } else { "・" }));
    if let Some(n) = b.steps {
        range.push_str(&format!("、長さ {n} 状態"));
        if let Some(u) = b.steps_used
            && u != n
        {
            range.push_str(&format!("（その長さの道はなく、{u} 状態に落としました）"));
        }
    }
    range.push_str(&format!(
        "、accept は最大 {} 件{}",
        b.count,
        if b.exhausted {
            "（本質的に違うものは尽きました）"
        } else if b.timed_out {
            "（時間の上限で止まりました。ほかにもあるかもしれません）"
        } else {
            "（上限で止めたので、ほかにもあるかもしれません）"
        }
    ));
    out.push_str(&range);
    out.push('\n');
    if let Some(p) = out_path {
        out.push_str(&format!(
            "JSON を {p} に書きました（`uso800 trace` と同じ形のログ）\n"
        ));
    }
    out
}

/// `--format itf`: ケースごとに ITF を書く。`--out DIR` ならケースの id ごとに `DIR/<id>.itf.json`、なければ ITF の配列を標準出力へ。
/// reject などのメタ情報は ITF の `#meta.uso800.log_meta` に入る（`uso800 itf import` で戻せる）。
fn write_itf(model: &uso800_core::model::Model, r: &TestgenJson, a: &Args) -> ExitCode {
    if r.status != "ok" && r.status != "unsat" {
        for d in &r.diagnostics {
            eprintln!("エラー [{}] {}", d.code, d.message);
        }
        return ExitCode::from(match r.status {
            "unsupported" => EXIT_SPEC_ERROR,
            "resource_limit" | "timeout" => EXIT_LIMIT,
            _ => EXIT_INTERNAL,
        });
    }
    if r.bounds.timed_out {
        eprintln!(
            "警告: 時間の上限（--timeout）で数え上げを途中で止めました。ケースはこれで全部とは限りません（E0902）"
        );
    }
    let mut files: Vec<(String, Value)> = Vec::new();
    for c in &r.cases {
        let id = c.0["id"].as_str().unwrap_or("case").to_string();
        match uso800_core::itf::log_to_itf(model, &c.0) {
            Ok(v) => files.push((id, v)),
            Err(es) => {
                for e in es {
                    eprintln!("uso800 testgen: {id} を ITF にできません: {}", e.ja);
                }
                return ExitCode::from(EXIT_SPEC_ERROR);
            }
        }
    }
    match &a.out {
        Some(dir) => {
            if let Err(e) = std::fs::create_dir_all(dir) {
                eprintln!("uso800 testgen: {dir} を作れません: {e}");
                return ExitCode::from(EXIT_USAGE);
            }
            for (id, v) in &files {
                let path = std::path::Path::new(dir).join(format!("{id}.itf.json"));
                let text = serde_json::to_string_pretty(v).unwrap_or_default();
                if let Err(e) = std::fs::write(&path, format!("{text}\n")) {
                    eprintln!("uso800 testgen: {} に書けません: {e}", path.display());
                    return ExitCode::from(EXIT_USAGE);
                }
            }
            println!(
                "ITF を {} 件、{dir} に書きました（<id>.itf.json。`uso800 trace --itf` で読めます）",
                files.len()
            );
        }
        None => {
            let all: Vec<&Value> = files.iter().map(|(_, v)| v).collect();
            println!("{}", serde_json::to_string_pretty(&all).unwrap_or_default());
        }
    }
    ExitCode::from(if r.status == "ok" { 0 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn state_text_shows_integers_and_strings() {
        // 整数の原子（JSON の数）と文字列の原子（{"str": …}）が `?` にならない
        let st = json!({"n": [["S", 3]], "m": [["S", -2]], "t": [["S", {"str": "ab"}]], "e": []});
        let s = state_text(&st);
        assert!(s.contains("n={S→3}"), "{s}");
        assert!(s.contains("m={S→-2}"), "{s}");
        assert!(s.contains("t={S→\"ab\"}"), "{s}");
        assert!(!s.contains('?'), "{s}");
    }
}
