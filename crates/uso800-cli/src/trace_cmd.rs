//! `uso800 trace <file.uso> <log.json> [--json] [--plain] [--max-events N] [--max-search N] [--max-assignments N] [--next M] [--timeout SEC]`（トレースの検査）
//!
//! 実装が出したログ（トレース）が、仕様で許される動きかを調べる。ログの形・意味・限界は
//! `docs/spec/conformance.md`。結果 JSON（`uso800_core::conformance::TraceCheckJson`）が正本で、
//! テキスト表示もここから作る。
//!
//! 終了コード: `0` = ずれなし、`1` = ずれあり、`2` = 仕様かログの誤り・未対応、`3` = 上限（`resource_limit`・`timeout`）、
//! `64` = 使い方の誤り、`70` = 内部エラー。
//!
//! `--max-assignments N`（Round 117）: 1 つの遷移で試す引数の組の数の上限（既定 1048576 = 2^20。範囲は 1〜4294967295）。超えると総当たりの前に
//! status `resource_limit`（診断 `E0903`・終了コード 3）。ログの `actions` に引数を全部書いた遷移は 1 組だけなので、上限に関わらない。
//!
//! `--next M`（Round 25）: 部分ログ（`null`・`unobserved`）の埋め方を最大 M 個まで列挙する（`docs/spec/conformance.md` 8.9）。
//! `--timeout SEC`（Round 25）: SAT（未知を含むログ）に時間の上限をつける。上限に達して決着がつかないと status `timeout`（診断 `E0902`・終了コード 3）。

use std::process::ExitCode;

use uso800_core::concurrent::{MergeJson, MergeOptions};
use uso800_core::conformance::{
    CandidateJson, ConformStatus, DivergenceJson, TraceCheckJson, check_log_text_merge,
};
use uso800_core::partial::FilledJson;
use uso800_core::result::SourceInfo;
use uso800_core::typeck;
use uso800_syntax::{Diagnostic, LineIndex, Severity};

use crate::face;
use crate::parse_cmd::{print_json, render_text};
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

/// 内部エラー（sysexits の EX_SOFTWARE）。
const EXIT_INTERNAL: u8 = 70;
/// 上限（未知を含むログが大きすぎる・ソルバーが結論を出せない・時間の上限）。`testgen` と同じ。
const EXIT_LIMIT: u8 = 3;
/// `--next M` の M の上限（埋め方ごとにログ全体を結果に入れるので、大きくしすぎない）。
const MAX_NEXT: usize = 100;

/// `--max-assignments N` の N の最大（2^32 - 1）。
const MAX_ASSIGNMENTS_LIMIT: usize = u32::MAX as usize;

const USAGE: &str = "使い方: uso800 trace <file.uso> <log.json> [--json] [--plain] [--max-events N] [--max-search N] [--max-assignments N] [--next M] [--timeout SEC]\n        uso800 trace <file.uso> --itf <trace.itf.json> [--map map.json] [--json] [--plain]";

pub fn run(args: &[String]) -> ExitCode {
    let mut files: Vec<&str> = Vec::new();
    let (mut json, mut plain) = (false, false);
    let mut opts = MergeOptions::default();
    let (mut itf_path, mut map_path): (Option<&str>, Option<&str>) = (None, None);
    let mut timeout: Option<f64> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        // `--timeout=SEC`・`--next=M` の形も受ける
        let (key, inline) = match a.split_once('=') {
            Some((k @ ("--timeout" | "--next" | "--max-assignments"), v)) => {
                (k, Some(v.to_string()))
            }
            _ => (a.as_str(), None),
        };
        match key {
            "--timeout" => {
                let v = match inline.or_else(|| it.next().cloned()) {
                    Some(v) => v,
                    None => {
                        eprintln!("uso800 trace: --timeout には値が必要です\n{USAGE}");
                        return ExitCode::from(EXIT_USAGE);
                    }
                };
                match crate::solve_cmd::parse_timeout(&v) {
                    Ok(s) => timeout = Some(s),
                    Err(e) => {
                        eprintln!("uso800 trace: {e}\n{USAGE}");
                        return ExitCode::from(EXIT_USAGE);
                    }
                }
                continue;
            }
            "--max-assignments" => {
                let v = inline.or_else(|| it.next().cloned()).unwrap_or_default();
                match v.parse::<usize>() {
                    Ok(n) if (1..=MAX_ASSIGNMENTS_LIMIT).contains(&n) => opts.max_assignments = n,
                    _ => {
                        eprintln!(
                            "uso800 trace: --max-assignments には 1〜{MAX_ASSIGNMENTS_LIMIT} の整数が必要です（{v}）\n{USAGE}"
                        );
                        return ExitCode::from(EXIT_USAGE);
                    }
                }
                continue;
            }
            "--next" => {
                let v = inline.or_else(|| it.next().cloned()).unwrap_or_default();
                match v.parse::<usize>() {
                    Ok(n) if (1..=MAX_NEXT).contains(&n) => opts.completions = n,
                    _ => {
                        eprintln!(
                            "uso800 trace: --next には 1〜{MAX_NEXT} の整数が必要です（{v}）\n{USAGE}"
                        );
                        return ExitCode::from(EXIT_USAGE);
                    }
                }
                continue;
            }
            _ => {}
        }
        match a.as_str() {
            o @ ("--itf" | "--map") => {
                let Some(v) = it.next() else {
                    eprintln!("uso800 trace: {o} にはファイルを渡してください\n{USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                };
                if o == "--itf" {
                    itf_path = Some(v);
                } else {
                    map_path = Some(v);
                }
            }
            "--json" => json = true,
            "--plain" => plain = true,
            o @ ("--max-events" | "--max-search") => {
                let Some(n) = it.next().and_then(|v| v.parse::<usize>().ok()) else {
                    eprintln!("uso800 trace: {o} には数を渡してください\n{USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                };
                if o == "--max-events" {
                    opts.max_events = n;
                } else {
                    opts.max_search = n;
                }
            }
            s if s.starts_with("--") && s.len() > 2 => {
                eprintln!("uso800 trace: 知らないオプション {s}\n{USAGE}");
                return ExitCode::from(EXIT_USAGE);
            }
            s => files.push(s),
        }
    }
    if map_path.is_some() && itf_path.is_none() {
        eprintln!("uso800 trace: --map は --itf と一緒に使います\n{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    }
    let (spec_path, log_path) = match (itf_path, &files[..]) {
        (Some(itf), [spec]) => (*spec, itf),
        (None, [spec, log]) => (*spec, *log),
        _ => {
            eprintln!(
                "uso800 trace: 仕様（.uso）とログ（.json）を 1 つずつ指定してください（ITF なら仕様と --itf）\n{USAGE}"
            );
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let source = match crate::read_spec("trace", spec_path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let log_text = if log_path == "-" {
        let mut s = String::new();
        if let Err(e) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut s) {
            eprintln!("uso800 trace: 標準入力を読めません: {e}");
            return ExitCode::from(EXIT_USAGE);
        }
        s
    } else {
        match std::fs::read(log_path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                eprintln!("uso800 trace: {log_path} を読めません: {e}");
                return ExitCode::from(EXIT_USAGE);
            }
        }
    };
    let loaded = typeck::load(spec_path, &source);
    if loaded.has_errors() || loaded.model.is_none() {
        let mut parsed = loaded.parsed;
        parsed.diagnostics = loaded.diagnostics;
        if json {
            print_json(&parsed);
        } else {
            print!("{}", render_text(&parsed, plain));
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
        file: spec_path,
        text: &source,
    };
    // 解く直前に決める（この関数の終わりまで有効。未知のないログは SAT を使わないので、何も起きない）
    let _limit = uso800_core::sat::set_time_limit(timeout);
    // JSON として読めないログも、同じ形の結果（invalid_log）で返す
    let r = if itf_path.is_some() {
        let map_text = match map_path.map(|p| std::fs::read_to_string(p).map(|t| (p, t))) {
            None => None,
            Some(Ok(x)) => Some(x),
            Some(Err(e)) => {
                eprintln!("uso800 trace: 写像ファイルを読めません: {e}");
                return ExitCode::from(EXIT_USAGE);
            }
        };
        uso800_core::itf::check_itf_text::<uso800_core::sat::BatSatBackend>(
            &model,
            &src,
            &warnings,
            log_path,
            &log_text,
            map_text.as_ref().map(|(p, t)| (*p, t.as_str())),
            &opts,
        )
    } else {
        check_log_text_merge(&model, &src, &warnings, log_path, &log_text, &opts)
    };
    finish(&r, json, plain, &source)
}

fn finish(r: &TraceCheckJson, json: bool, plain: bool, source: &str) -> ExitCode {
    if json {
        match serde_json::to_string_pretty(r) {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("uso800 trace: JSON にできません: {e}"),
        }
    } else {
        let text = render(r, plain, source);
        if plain {
            print!("{text}");
        } else {
            face::print(&text);
        }
    }
    ExitCode::from(match r.status {
        ConformStatus::Conforms => 0,
        ConformStatus::Diverges => 1,
        ConformStatus::InvalidLog | ConformStatus::Unsupported => EXIT_SPEC_ERROR,
        ConformStatus::ResourceLimit | ConformStatus::Timeout => EXIT_LIMIT,
        ConformStatus::InternalError => EXIT_INTERNAL,
    })
}

fn candidate_line(c: &CandidateJson) -> String {
    let args = match &c.args {
        Some(m) if !m.0.is_empty() => {
            let parts: Vec<String> =
                m.0.iter()
                    .map(|(k, v)| match v {
                        uso800_core::result::ValueJson::Atoms(xs) => {
                            if xs.len() == 1 {
                                format!("{k} = {}", xs[0])
                            } else {
                                format!("{k} = {{{}}}", xs.join(", "))
                            }
                        }
                        uso800_core::result::ValueJson::Tuples(_) => k.clone(),
                    })
                    .collect();
            format!("[{}]", parts.join(", "))
        }
        _ => String::new(),
    };
    format!("{}{}  {}", c.action, args, c.message)
}

/// 埋めた値の短い一覧（多いときは先頭だけ）。
fn filled_lines(filled: &[FilledJson]) -> String {
    const MAX: usize = 8;
    let mut out = String::new();
    for f in filled.iter().take(MAX) {
        let at = match f.state {
            Some(t) => format!("状態 {t}"),
            None => "全状態".to_string(),
        };
        let body = match (&f.tuples, &f.atoms) {
            (Some(ts), _) if ts.is_empty() => "（空）".to_string(),
            (Some(ts), _) => ts
                .iter()
                .map(|t| t.join(" -> "))
                .collect::<Vec<_>>()
                .join(", "),
            (_, Some(a)) if a.is_empty() => "（空）".to_string(),
            (_, Some(a)) => a.join(", "),
            _ => String::new(),
        };
        out.push_str(&format!("    {at}: {} = {body}\n", f.relation));
    }
    if filled.len() > MAX {
        out.push_str(&format!(
            "    …ほか {} 個（--json で全部）\n",
            filled.len() - MAX
        ));
    }
    out
}

/// 埋め方の列挙（`--next M`）の表示。埋め方ごとに、埋めた値の短い一覧（先頭の 8 個。全部は `--json`）。
fn completions_lines(cs: &uso800_core::partial::CompletionsJson) -> String {
    const MAX_SHOWN: usize = 10;
    let mut out = format!("  {}\n", cs.message);
    for c in cs.list.iter().take(MAX_SHOWN) {
        out.push_str(&format!("  埋め方 {}/{}:\n", c.index, cs.found));
        out.push_str(&filled_lines(&c.filled));
    }
    if cs.list.len() > MAX_SHOWN {
        out.push_str(&format!(
            "  …ほか {} 通り（--json で全部）\n",
            cs.list.len() - MAX_SHOWN
        ));
    }
    if cs.timed_out {
        out.push_str(
            "  時間の上限（--timeout）で止まりました。これ以上ないとは確かめられていません（E0902）\n",
        );
    }
    out
}

fn headline(d: &DivergenceJson, plain: bool) -> String {
    match (&d.transition, plain) {
        (Some(t), false) => format!(
            "{} 実装の嘘はっけん！ 状態 {} → {} は仕様で許されません",
            face::FOUND,
            t.from,
            t.to
        ),
        (Some(t), true) => format!("不一致: 遷移 {}→{}", t.from, t.to),
        (None, false) => format!(
            "{} 実装の嘘はっけん！ 状態 {} は仕様で許されません（{}）",
            face::FOUND,
            d.state,
            match d.kind {
                "init" => "init".to_string(),
                "invariant" => d.name.clone().unwrap_or_default(),
                _ => "構造の制約".to_string(),
            }
        ),
        (None, true) => format!(
            "不一致: 状態 {}（{}）",
            d.state,
            match d.kind {
                "init" => "init".to_string(),
                "invariant" => d.name.clone().unwrap_or_default(),
                _ => "構造の制約".to_string(),
            }
        ),
    }
}

/// 並行・分散のログ（`nodes`）の探索の表示（並べ方・探索のスコープ・置けない理由）。
fn merge_lines(m: &MergeJson, conforms: bool, plain: bool) -> String {
    let mut out = String::new();
    let nodes: Vec<String> = m.nodes.0.iter().map(|(k, n)| format!("{k}: {n}")).collect();
    if conforms {
        out.push_str(&if plain {
            "並べ方が見つかりました（仕様で許される全順序）:\n".to_string()
        } else {
            "ノードをまたぐ順序を、こう並べれば辻褄が合います:\n".to_string()
        });
        if let Some(o) = &m.order {
            out.push_str(&format!("    {}\n", o.join(" → ")));
        }
    } else if let Some(p) = &m.best_prefix {
        out.push_str(&format!(
            "  いちばん長く並べられた前半: {} 個{}\n",
            p.length,
            if p.order.is_empty() {
                String::new()
            } else {
                format!("（{}）", p.order.join(" → "))
            }
        ));
        for b in &m.blocked {
            out.push_str(&format!("    - {}\n", b.message));
        }
    } else if let Some(o) = &m.example_order {
        out.push_str(&format!("  例として調べた並べ方: {}\n", o.join(" → ")));
    }
    out.push_str(&format!(
        "並べ方の探索: ノード {{{}}}・出来事 {} 個・前後関係 {} 個（ノードの順序 {}・after {}）・前半の検査 {} 回{}{}\n",
        nodes.join(", "),
        m.events,
        m.node_order_edges + m.after_edges,
        m.node_order_edges,
        m.after_edges,
        m.searched,
        if m.pruning { "・前半ごとに枝刈り" } else { "・枝刈りなし（時相）" },
        if m.memo {
            format!("・同じ状況を覚えて {} 回省略", m.memo_hits)
        } else {
            String::new()
        }
    ));
    out
}

/// テキスト表示。
pub fn render(r: &TraceCheckJson, plain: bool, source: &str) -> String {
    let mut out = String::new();
    let index = LineIndex::new(source);
    for d in r
        .diagnostics
        .iter()
        .filter(|d| d.severity != Severity::Error)
    {
        out.push_str(&format!(
            "警告 [{}] {}:{}  {}\n",
            d.code, d.span.line, d.span.col, d.message
        ));
    }
    let _ = index;
    match r.status {
        ConformStatus::InvalidLog => {
            out.push_str(if plain {
                "エラー: ログを読めません\n"
            } else {
                "ログが読めませんでした…（仕様との突き合わせ以前の問題です）\n"
            });
            for d in r
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
            {
                out.push_str(&format!("  [{}] {}\n", d.code, d.message));
            }
        }
        ConformStatus::Unsupported
        | ConformStatus::InternalError
        | ConformStatus::ResourceLimit
        | ConformStatus::Timeout => {
            out.push_str(match (r.status, plain) {
                (ConformStatus::Timeout, true) => {
                    "タイムアウト: 決着がつきませんでした（ずれなしとも、ずれありとも言えません）\n"
                }
                (ConformStatus::Timeout, false) => {
                    "時間切れです…（ログが仕様どおりかどうか、まだ決着がついていません）\n"
                }
                (_, true) => "エラー: 検査できません\n",
                (_, false) => "うまく調べられませんでした…\n",
            });
            for d in r
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
            {
                out.push_str(&format!("  [{}] {}\n", d.code, d.message));
            }
            if let Some(m) = r.result.as_ref().and_then(|x| x.merge.as_ref()) {
                out.push_str(&format!("  {}\n", m.message));
                out.push_str(&merge_lines(m, false, plain));
            }
        }
        ConformStatus::Conforms | ConformStatus::Diverges => {
            let Some(res) = &r.result else {
                return out;
            };
            let c = &res.checked;
            if let Some(m) = &res.merge
                && res.divergence.is_none()
            {
                out.push_str(&merge_lines(m, true, plain));
            }
            match &res.divergence {
                None => {
                    out.push_str(&if plain {
                        format!(
                            "適合: ログは仕様で許されます（状態 {} 個・遷移 {} 個を調べました）\n",
                            c.states, c.transitions
                        )
                    } else {
                        format!(
                            "実装は仕様どおりに動いています（状態 {} 個・遷移 {} 個を調べました）\n",
                            c.states, c.transitions
                        )
                    });
                    if let Some(comp) = res.partial.as_ref().and_then(|p| p.completion.as_ref()) {
                        out.push_str(&format!("  {}\n", comp.message));
                        match res.partial.as_ref().and_then(|p| p.completions.as_ref()) {
                            Some(cs) => out.push_str(&completions_lines(cs)),
                            None => out.push_str(&filled_lines(&comp.filled)),
                        }
                    }
                }
                Some(d) => {
                    out.push_str(&headline(d, plain));
                    out.push('\n');
                    out.push_str(&format!("  {}\n", d.message));
                    if let Some(p) = &res.partial {
                        out.push_str(&format!(
                            "  記録されていない値（{} 個）をどう埋めても、ここは仕様で許されません\n",
                            p.unknown.count
                        ));
                        if let Some(f) = &p.fillable {
                            out.push_str(&format!(
                                "  ここまでは埋められます: 状態 {} 個・遷移 {} 個\n",
                                f.states, f.transitions
                            ));
                        }
                    }
                    if !d.changes.is_empty() {
                        out.push_str("  このとき変わった値:\n");
                        for ch in &d.changes {
                            for tp in &ch.removed {
                                out.push_str(&format!(
                                    "    - {}: {}\n",
                                    ch.relation,
                                    tp.join(" -> ")
                                ));
                            }
                            for tp in &ch.added {
                                out.push_str(&format!(
                                    "    + {}: {}\n",
                                    ch.relation,
                                    tp.join(" -> ")
                                ));
                            }
                        }
                    }
                    if !d.candidates.is_empty() {
                        out.push_str("  action ごとに、合わない理由:\n");
                        for cand in &d.candidates {
                            out.push_str(&format!("    {}\n", candidate_line(cand)));
                        }
                    }
                    if let Some(a) = &res.allowed {
                        out.push_str(&allowed_lines(a));
                    }
                    if res.later_count > 0 {
                        out.push_str(&format!(
                            "  このあとにも {} 件のずれがあります:\n",
                            res.later_count
                        ));
                        for l in &res.later {
                            out.push_str(&format!("    - {}\n", l.message));
                        }
                        if res.later_count > res.later.len() {
                            out.push_str(&format!(
                                "    …ほか {} 件\n",
                                res.later_count - res.later.len()
                            ));
                        }
                    }
                }
            }
            if let Some(m) = &res.merge
                && res.divergence.is_some()
            {
                out.push_str(&merge_lines(m, false, plain));
            }
            if let Some(p) = &res.partial {
                out.push_str(&format!(
                    "未知の値 {} 個は、SAT（{}）で埋めて調べました\n",
                    p.unknown.count, p.solver
                ));
            }
            out.push_str(&format!(
                "調べたもの: 状態 {} 個・遷移 {} 個・init {} 個・invariant {} 個{}\n",
                c.states,
                c.transitions,
                c.init,
                c.invariants.len(),
                if c.actions_given {
                    "（ログの action 指定つき）"
                } else {
                    ""
                }
            ));
            if let Some(n) = res.not_checked.first() {
                out.push_str(&format!("調べていないこと: {}\n", n.message));
            }
        }
    }
    out
}

/// 仕様がその状態で許す操作（ガードを満たすもの）の表示。
fn allowed_lines(a: &uso800_core::enabled::AllowedJson) -> String {
    let mut out = String::from("  仕様がこの状態で許す操作（ガードを満たすもの）:\n");
    for act in a.actions.iter().filter(|x| x.count > 0) {
        let calls: Vec<String> = act
            .calls
            .iter()
            .map(|c| match c.args.as_object() {
                Some(m) if !m.is_empty() => {
                    let p: Vec<String> = m
                        .iter()
                        .map(|(k, v)| match v.as_str() {
                            Some(s) => format!("{k} = {s}"),
                            None => format!("{k} = {v}"),
                        })
                        .collect();
                    format!("{}[{}]", act.name, p.join(", "))
                }
                _ => act.name.clone(),
            })
            .collect();
        let more = if act.omitted > 0 {
            format!(" …ほか {} 個", act.omitted)
        } else {
            String::new()
        };
        out.push_str(&format!("    {}{more}\n", calls.join(", ")));
    }
    if a.enabled.is_empty() {
        out.push_str("    （なし。どの action も実行できません）\n");
    }
    if !a.disabled.is_empty() {
        out.push_str(&format!(
            "    実行できない action: {}\n",
            a.disabled.join(", ")
        ));
    }
    out
}
