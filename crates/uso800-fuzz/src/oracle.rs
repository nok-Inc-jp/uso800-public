//! 神託。panic しない・`internal_error` にならない・止まる・診断の範囲がソースの中・同じ入力に同じ出力。

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

use crate::budget::BudgetSat;
use serde_json::Value;
use uso800_core::concurrent::MergeOptions;
use uso800_core::conformance::{ConformStatus, TraceCheckJson, check_log_text_opts};
use uso800_core::modules::{ModError, ModFile, ModuleSource};
use uso800_core::result::{SourceInfo, Status, Timing, build_result, run_all_tests};
use uso800_core::run::prepare_command;
use uso800_core::typeck;
use uso800_syntax::Diagnostic;

// ---- panic の捕捉と、止まらない入力の検出（見張り） ----

/// 統計（入力のうち、型検査を通ったもの・求解まで進んだコマンドの数・結果の種類）。
pub static STAT_INPUTS: AtomicUsize = AtomicUsize::new(0);
pub static STAT_TYPED: AtomicUsize = AtomicUsize::new(0);
pub static STAT_SOLVED: AtomicUsize = AtomicUsize::new(0);
pub static STAT_UNKNOWN: AtomicUsize = AtomicUsize::new(0);
pub static STAT_LIMIT: AtomicUsize = AtomicUsize::new(0);

/// 統計の 1 行。
pub fn stats_line() -> String {
    format!(
        "入力 {}・型検査を通った {}・求解したコマンド {}（うち決着なし {}・resource_limit {}）",
        STAT_INPUTS.load(Ordering::Relaxed),
        STAT_TYPED.load(Ordering::Relaxed),
        STAT_SOLVED.load(Ordering::Relaxed),
        STAT_UNKNOWN.load(Ordering::Relaxed),
        STAT_LIMIT.load(Ordering::Relaxed),
    )
}

static HOOK: Once = Once::new();
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());
static WATCH: Mutex<Option<(Instant, String, String)>> = Mutex::new(None);
static WATCHDOG: Once = Once::new();

/// 見張りの制限時間（`USO800_FUZZ_TIMEOUT` 秒。既定 120）。
fn timeout() -> Duration {
    let s = std::env::var("USO800_FUZZ_TIMEOUT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(120u64);
    Duration::from_secs(s)
}

/// 見つかった入力を書き出す先（`USO800_FUZZ_OUT`。既定は `target/fuzz-findings`）。
pub fn out_dir() -> std::path::PathBuf {
    std::env::var("USO800_FUZZ_OUT").map_or_else(
        |_| crate::corpus::workspace_root().join("target/fuzz-findings"),
        std::path::PathBuf::from,
    )
}

pub fn save_finding(label: &str, ext: &str, input: &str) -> String {
    let dir = out_dir();
    let _ = std::fs::create_dir_all(&dir);
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    input.hash(&mut h);
    let p = dir.join(format!("{label}-{:016x}.{ext}", h.finish()));
    let _ = std::fs::write(&p, input);
    p.to_string_lossy().into_owned()
}

fn install() {
    crate::init();
    HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let loc = info
                .location()
                .map(|l| format!("{}:{}", l.file(), l.line()))
                .unwrap_or_default();
            let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                String::new()
            };
            let inside = WATCH.lock().map(|g| g.is_some()).unwrap_or(false);
            if inside {
                // 神託の中の panic は、捕まえて報告に入れる
                if let Ok(mut g) = LAST_PANIC.lock() {
                    *g = format!("{msg} @ {loc}");
                }
            } else {
                // テスト自身の assert の失敗などは、いつもどおり表示する
                eprintln!("panicked at {loc}:\n{msg}");
            }
        }));
    });
    WATCHDOG.call_once(|| {
        let limit = timeout();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let hung = {
                    let g = WATCH.lock().unwrap_or_else(|e| e.into_inner());
                    match &*g {
                        Some((t, label, input)) if t.elapsed() > limit => {
                            Some((label.clone(), input.clone()))
                        }
                        _ => None,
                    }
                };
                if let Some((label, input)) = hung {
                    let p = save_finding(&format!("hang-{label}"), "txt", &input);
                    eprintln!("見張り: {label} が {limit:?} 止まりません。入力を {p} に書きました");
                    std::process::abort();
                }
            }
        });
    });
}

/// `f` を、panic を捕まえ、止まらなければ見張りが落とす形で呼ぶ。panic したら `Err(メッセージ)`。
pub fn guard<T>(label: &str, input: &str, f: impl FnOnce() -> T) -> Result<T, String> {
    install();
    if let Ok(mut g) = WATCH.lock() {
        *g = Some((Instant::now(), label.to_string(), input.to_string()));
    }
    let r = catch_unwind(AssertUnwindSafe(f));
    if let Ok(mut g) = WATCH.lock() {
        *g = None;
    }
    r.map_err(|_| LAST_PANIC.lock().map(|g| g.clone()).unwrap_or_default())
}

// ---- モジュールの読み込み（ファイルを使わない） ----

/// `open lib/one` などを、メモリの中の小さなモジュールで返す。
pub struct MemSource;

impl ModuleSource for MemSource {
    fn load(&self, _importer: &str, path: &str) -> Result<ModFile, ModError> {
        let text = match path {
            "lib/one" => "sig One {}\n",
            "lib/box" => {
                "module box[T]\nsig Box { item: lone T }\npred full[b: Box] { some b.item }\n"
            }
            "lib/secret" => "private pred hidden { some univ }\npred shown { hidden }\n",
            "lib/self" => "open lib/self\nsig S {}\n",
            "lib/bad" => "sig {{{ \n",
            _ => return Err(ModError::NotFound(path.to_string())),
        };
        Ok(ModFile {
            id: path.to_string(),
            name: format!("{path}.uso"),
            text: text.to_string(),
        })
    }
}

// ---- 診断の検査 ----

fn check_diags(src: &str, diags: &[Diagnostic], out: &mut Vec<String>) {
    for d in diags {
        let (s, e) = (d.span.start, d.span.end);
        if s > e || e > src.len() {
            out.push(format!(
                "診断 {} の範囲 {s}..{e} がソース（{} バイト）の外",
                d.code,
                src.len()
            ));
        } else if !src.is_char_boundary(s) || !src.is_char_boundary(e) {
            out.push(format!(
                "診断 {} の範囲 {s}..{e} が文字の境界でない",
                d.code
            ));
        }
        if d.code == "E0900" {
            out.push(format!("診断 {} （内部エラー）: {}", d.code, d.message));
        }
        if d.message.is_empty() || d.message_en.is_empty() {
            out.push(format!("診断 {} のメッセージが空", d.code));
        }
    }
}

/// 仕様 1 本の全経路（構文・型・モジュール・`check`/`run`・`test`）の結果を、文字列にまとめて返す
/// （同じ入力に同じ結果かの比較に使う）。問題があれば `problems` に足す。
pub fn run_spec(src: &str, problems: &mut Vec<String>, solve: bool) -> String {
    let mut summary = String::new();
    STAT_INPUTS.fetch_add(1, Ordering::Relaxed);
    let loaded = typeck::load_with("fuzz.uso", src, &MemSource);
    check_diags(src, &loaded.diagnostics, problems);
    for d in &loaded.diagnostics {
        summary.push_str(&format!("{}:{}-{}\n", d.code, d.span.start, d.span.end));
    }
    let Some(model) = loaded.model.as_ref().filter(|_| !loaded.has_errors()) else {
        return summary;
    };
    STAT_TYPED.fetch_add(1, Ordering::Relaxed);
    if !solve {
        return summary;
    }
    let info = SourceInfo {
        file: "fuzz.uso",
        text: src,
    };
    for i in 0..model.commands.len() {
        let Some(p) = prepare_command(model, i) else {
            continue;
        };
        let mut b = BudgetSat::new();
        let o = p.solve(&mut b);
        let r = build_result(&p, &o, &info, "batsat", Timing::default());
        if r.status == Status::InternalError {
            problems.push(format!("コマンド {i}: internal_error"));
        }
        for d in &r.diagnostics {
            if d.code == "E0900" {
                problems.push(format!("コマンド {i}: E0900 {}", d.message));
            }
            check_json_span(src, d.span.line, d.span.end_line, problems);
        }
        STAT_SOLVED.fetch_add(1, Ordering::Relaxed);
        match r.status {
            Status::Timeout => {
                STAT_UNKNOWN.fetch_add(1, Ordering::Relaxed);
            }
            Status::ResourceLimit => {
                STAT_LIMIT.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
        summary.push_str(&format!("cmd {i}: {}\n", r.status.as_str()));
        if let Ok(j) = serde_json::to_string(&r) {
            summary.push_str(&strip_timing(&j));
            summary.push('\n');
        }
    }
    for e in run_all_tests::<BudgetSat>(model, &info) {
        if e.status == Status::InternalError {
            problems.push(format!("テスト {}: internal_error", e.name));
        }
        for d in &e.diagnostics {
            if d.code == "E0900" {
                problems.push(format!("テスト {}: E0900 {}", e.name, d.message));
            }
        }
        if let Ok(j) = serde_json::to_string(&e) {
            summary.push_str(&strip_timing(&j));
            summary.push('\n');
        }
    }
    summary
}

fn check_json_span(src: &str, line: usize, end_line: usize, out: &mut Vec<String>) {
    let lines = src.lines().count().max(1) + 1;
    if line > lines || end_line > lines + 1 {
        out.push(format!(
            "診断の行 {line}..{end_line} がソースの行数 {lines} の外"
        ));
    }
}

/// 時間（ミリ秒）は実行ごとに変わるので比べない。
fn strip_timing(j: &str) -> String {
    match serde_json::from_str::<Value>(j) {
        Ok(mut v) => {
            strip_value(&mut v);
            v.to_string()
        }
        Err(_) => j.to_string(),
    }
}

fn strip_value(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.retain(|k, _| !k.ends_with("_ms") && k != "time");
            for x in m.values_mut() {
                strip_value(x);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(strip_value),
        _ => {}
    }
}

/// 仕様 1 本を、panic・内部エラー・診断の範囲・決定性の神託にかける。問題の一覧を返す。
pub fn check_spec(src: &str, solve: bool, determinism: bool) -> Vec<String> {
    // 本物の CLI・MCP と同じく、大きなスタックのスレッドで動かす（B22 の直し。テストのスレッドは 2 MiB で、
    // 本体では落ちない深い鎖でも、判定役のほうが先にあふれていた。2026-12-03。main の取り込みで種が変わって当たった）
    uso800_core::stack::with_big_stack(|| check_spec_inner(src, solve, determinism))
}

fn check_spec_inner(src: &str, solve: bool, determinism: bool) -> Vec<String> {
    let mut problems = Vec::new();
    let first = guard("spec", src, || {
        let mut p = Vec::new();
        let s = run_spec(src, &mut p, solve);
        (s, p)
    });
    match first {
        Err(m) => problems.push(format!("panic: {m}")),
        Ok((s1, p)) => {
            problems.extend(p);
            if determinism {
                match guard("spec2", src, || {
                    let mut p = Vec::new();
                    (run_spec(src, &mut p, solve), p)
                }) {
                    Err(m) => problems.push(format!("2 回目で panic: {m}")),
                    Ok((s2, _)) if s1 != s2 => problems.push("同じ入力で出力が違う".to_string()),
                    Ok(_) => {}
                }
            }
        }
    }
    problems
}

// ---- ログ・ITF ----

/// ログ（または ITF）のテキストを `spec` に対して検査する。
pub fn check_log(spec: &str, log: &str, itf_map: Option<&str>, itf: bool) -> Vec<String> {
    // check_spec と同じく、大きなスタックのスレッドで動かす（B54。本物の `uso800 trace` と同じ。
    // テストのスレッドは 2 MiB で、深い鎖の仕様の型検査が判定役のほうで先にあふれていた。Round 70）
    uso800_core::stack::with_big_stack(|| check_log_inner(spec, log, itf_map, itf))
}

fn check_log_inner(spec: &str, log: &str, itf_map: Option<&str>, itf: bool) -> Vec<String> {
    let mut problems = Vec::new();
    let loaded = typeck::load_with("fuzz.uso", spec, &MemSource);
    let Some(model) = loaded.model.as_ref().filter(|_| !loaded.has_errors()) else {
        return problems;
    };
    let src = SourceInfo {
        file: "fuzz.uso",
        text: spec,
    };
    let opts = MergeOptions::default();
    let run = || -> TraceCheckJson {
        if itf {
            uso800_core::itf::check_itf_text::<BudgetSat>(
                model,
                &src,
                &[],
                "log.json",
                log,
                itf_map.map(|t| ("map.json", t)),
                &opts,
            )
        } else {
            check_log_text_opts::<BudgetSat>(model, &src, &[], "log.json", log, &opts)
        }
    };
    let input = format!("{spec}\n=====\n{log}");
    match guard("log", &input, || {
        let r = run();
        (r.status, serde_json::to_string(&r).unwrap_or_default(), r)
    }) {
        Err(m) => problems.push(format!("panic: {m}")),
        Ok((st, j, r)) => {
            if st == ConformStatus::InternalError {
                problems.push("internal_error".to_string());
            }
            for d in &r.diagnostics {
                if d.code == "E0900" {
                    problems.push(format!("E0900 {}", d.message));
                }
            }
            match guard("log2", &input, run) {
                Err(m) => problems.push(format!("2 回目で panic: {m}")),
                Ok(r2) => {
                    let j2 = serde_json::to_string(&r2).unwrap_or_default();
                    if strip_timing(&j) != strip_timing(&j2) {
                        problems.push("同じ入力で出力が違う".to_string());
                    }
                }
            }
        }
    }
    problems
}
