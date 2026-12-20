//! uso800 のブラウザ向けビルド（`wasm32-unknown-unknown`）。
//!
//! wasm-bindgen は使わず、素の C ABI 関数と線形メモリだけで文字列を受け渡す
//! （インポートは空。JS のグルーなしで `WebAssembly.instantiate(buf, {})` で動く）。
//!
//! 使い方（JS 側は `web/uso800.mjs`）:
//!
//! 1. `uso800_alloc(len)` で領域を取り、UTF-8 の仕様を書き込む
//! 2. `uso800_parse` / `uso800_check` / `uso800_commands` を呼ぶと、結果の「ハンドル」が返る
//! 3. `uso800_result_ptr` / `uso800_result_len` で結果 JSON（UTF-8）を読む
//! 4. `uso800_result_free(handle)`、`uso800_free(ptr, len)` で解放する
//!
//! 返す JSON は CLI の `--json` と同じ形（時間は測らないので `translate_ms` などは 0）。
//!
//! `#![forbid(unsafe_code)]` を付けないのは、`#[unsafe(no_mangle)]`
//! （エクスポート名を固定する属性）が unsafe 属性として扱われ、forbid と衝突するため。
//! この crate に unsafe ブロックは書かない。そのため `uso800_alloc` の領域は、
//! 生ポインタから `Box` を作り直す代わりに、表（アドレス → `Vec<u8>`）で持つ。

use std::cell::RefCell;
use std::collections::HashMap;

use uso800_core::model::{CheckTarget, CommandKind, Model};
use uso800_core::result::{
    ExploreJson, ResultJson, SCHEMA_VERSION, SourceInfo, Timing, build_result_nth,
    build_result_with,
};
use uso800_core::run::explore::{ExploreOp, codes as explore_codes};
use uso800_core::run::{Outcome, OutcomeKind, Solved, prepare_command};
use uso800_core::typeck;
use uso800_sat::{BatSatBackend, Lit, SatBackend, SatResult};
use uso800_syntax::{Diagnostic, DiagnosticJson};

thread_local! {
    /// `uso800_alloc` で渡した領域（キーは線形メモリ上のアドレス）。
    static BUFFERS: RefCell<HashMap<u32, Vec<u8>>> = RefCell::new(HashMap::new());
    /// 結果 JSON（キーはハンドル）。
    static RESULTS: RefCell<HashMap<u32, Vec<u8>>> = RefCell::new(HashMap::new());
    static NEXT_HANDLE: RefCell<u32> = const { RefCell::new(1) };
}

/// 仕様のファイル名として結果に入れる名前（ブラウザには実ファイルがない）。
const FILE_NAME: &str = "input.uso";

/// `len` バイトの領域を取り、その先頭のアドレスを返す。JS が書き込む。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_alloc(len: u32) -> u32 {
    let mut v = vec![0u8; (len as usize).max(1)];
    let ptr = v.as_mut_ptr() as usize as u32;
    BUFFERS.with(|b| b.borrow_mut().insert(ptr, v));
    ptr
}

/// `uso800_alloc` の領域を解放する（`len` は使わない。JS 側の対称性のために受け取る）。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_free(ptr: u32, _len: u32) {
    BUFFERS.with(|b| b.borrow_mut().remove(&ptr));
}

/// `uso800_alloc` の領域から `len` バイトを UTF-8 の文字列として読む。
fn read_source(ptr: u32, len: u32) -> String {
    BUFFERS.with(|b| {
        let b = b.borrow();
        match b.get(&ptr) {
            Some(v) => String::from_utf8_lossy(&v[..(len as usize).min(v.len())]).into_owned(),
            None => String::new(),
        }
    })
}

fn store(json: String) -> u32 {
    let h = NEXT_HANDLE.with(|n| {
        let mut n = n.borrow_mut();
        let h = *n;
        *n = n.wrapping_add(1).max(1);
        h
    });
    RESULTS.with(|r| r.borrow_mut().insert(h, json.into_bytes()));
    h
}

/// 結果 JSON の先頭アドレス（ハンドルが無効なら 0）。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_result_ptr(handle: u32) -> u32 {
    RESULTS.with(|r| {
        r.borrow()
            .get(&handle)
            .map_or(0, |v| v.as_ptr() as usize as u32)
    })
}

/// 結果 JSON のバイト数（ハンドルが無効なら 0）。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_result_len(handle: u32) -> u32 {
    RESULTS.with(|r| r.borrow().get(&handle).map_or(0, |v| v.len() as u32))
}

/// 結果 JSON を解放する。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_result_free(handle: u32) {
    RESULTS.with(|r| r.borrow_mut().remove(&handle));
}

/// `uso800 parse --json` と同じ形。
#[derive(serde::Serialize)]
struct ParseOutput {
    schema_version: &'static str,
    ok: bool,
    diagnostics: Vec<DiagnosticJson>,
}

fn to_json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|e| {
        format!(
            "{{\"schema_version\":\"{SCHEMA_VERSION}\",\"ok\":false,\"internal_error\":\"{e}\"}}"
        )
    })
}

fn parse_output(parsed: &mut uso800_syntax::Parsed, diagnostics: Vec<Diagnostic>) -> String {
    parsed.diagnostics = diagnostics;
    to_json(&ParseOutput {
        schema_version: SCHEMA_VERSION,
        ok: !parsed.has_errors(),
        diagnostics: parsed.diagnostics_json(),
    })
}

/// 構文と型のチェック。結果は `{schema_version, ok, diagnostics}`。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_parse(src_ptr: u32, src_len: u32) -> u32 {
    let source = read_source(src_ptr, src_len);
    let loaded = typeck::load_with(FILE_NAME, &source, &uso800_core::modules::NoFiles);
    let mut parsed = loaded.parsed;
    store(parse_output(&mut parsed, loaded.diagnostics))
}

/// コマンドの表示名（CLI の `select` と同じ決め方）。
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

#[derive(serde::Serialize)]
struct CommandItem {
    index: usize,
    kind: &'static str,
    name: Option<String>,
}

#[derive(serde::Serialize)]
struct CommandsOutput {
    schema_version: &'static str,
    ok: bool,
    diagnostics: Vec<DiagnosticJson>,
    commands: Vec<CommandItem>,
}

/// コマンドの一覧。結果は `{schema_version, ok, diagnostics, commands: [{index, kind, name}]}`。
/// 仕様にエラーがあれば `commands` は空。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_commands(src_ptr: u32, src_len: u32) -> u32 {
    let source = read_source(src_ptr, src_len);
    let loaded = typeck::load_with(FILE_NAME, &source, &uso800_core::modules::NoFiles);
    let ok = !loaded.has_errors() && loaded.model.is_some();
    let commands = match loaded.model.as_ref().filter(|_| ok) {
        Some(m) => (0..m.commands.len())
            .map(|i| CommandItem {
                index: i,
                kind: match m.commands[i].kind {
                    CommandKind::Check(_) => "check",
                    CommandKind::Run { .. } => "run",
                },
                name: command_name(m, i),
            })
            .collect(),
        None => Vec::new(),
    };
    let mut parsed = loaded.parsed;
    parsed.diagnostics = loaded.diagnostics;
    store(to_json(&CommandsOutput {
        schema_version: SCHEMA_VERSION,
        ok,
        diagnostics: parsed.diagnostics_json(),
        commands,
    }))
}

/// 反例（`check`）・例（`run`）を探す。`cmd_index` が負なら、すべてのコマンド（check と run）。
/// 結果は CLI の `--json` と同じ形（結果が 1 つなら 1 つのオブジェクト、複数なら配列）。
/// 仕様にエラーがあるときは `uso800_parse` と同じ形。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_check(src_ptr: u32, src_len: u32, cmd_index: i32) -> u32 {
    let source = read_source(src_ptr, src_len);
    let loaded = typeck::load_with(FILE_NAME, &source, &uso800_core::modules::NoFiles);
    let Some(model) = loaded.model.as_ref().filter(|_| !loaded.has_errors()) else {
        let mut parsed = loaded.parsed;
        return store(parse_output(&mut parsed, loaded.diagnostics));
    };
    let picked: Vec<usize> = if cmd_index < 0 {
        (0..model.commands.len()).collect()
    } else if (cmd_index as usize) < model.commands.len() {
        vec![cmd_index as usize]
    } else {
        return store(to_json(&serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "ok": false,
            "error": format!("コマンド番号 {cmd_index} はありません"),
        })));
    };
    let warnings: Vec<Diagnostic> = loaded
        .diagnostics
        .iter()
        .filter(|d| !d.is_error())
        .cloned()
        .collect();
    let src = SourceInfo {
        file: FILE_NAME,
        text: &source,
    };
    let results: Vec<ResultJson> = picked
        .iter()
        .filter_map(|&i| {
            let prepared = prepare_command(model, i)?;
            let mut backend = BatSatBackend::new();
            let outcome = prepared.solve(&mut backend);
            Some(build_result_with(
                &prepared,
                &outcome,
                &src,
                backend.name(),
                Timing::default(),
                &warnings,
            ))
        })
        .collect();
    store(if results.len() == 1 {
        to_json(&results[0])
    } else {
        to_json(&results)
    })
}

// ---- 探索の操作（Round 20。fork・new init・new config・new trace） ----

/// 探索の要求の 1 段（`via` の要素）。`pick` 番目のインスタンスを、次の元にする。
#[derive(serde::Deserialize)]
struct ExploreStep {
    op: String,
    k: Option<usize>,
    pick: Option<usize>,
}

/// 探索の要求（`uso800_explore` の 2 つ目の引数の JSON）。CLI の `--cmd`・`--fork`/`--new`・`--anchor`・`--next` と同じ意味。
#[derive(serde::Deserialize)]
struct ExploreReq {
    /// コマンドの番号。
    cmd: usize,
    /// `fork`・`new_init`・`new_config`・`new_trace`。
    op: String,
    /// `fork` の K。
    k: Option<usize>,
    /// 元にするインスタンス（`--next` と同じ並びの N 番目。既定 1）。
    anchor: Option<usize>,
    /// 見つけるインスタンスの数の上限（`--next M` の M。既定 1）。
    count: Option<usize>,
    /// 元のインスタンスから先に、探索を連ねる（ブラウザで、探索で見つけたインスタンスからさらに探すため）。
    /// 各段は「いまのインスタンスから `op` で探した `pick` 番目のインスタンス」を次の元にする。
    #[serde(default)]
    via: Vec<ExploreStep>,
}

/// 探索の最大個数（ブラウザで 1 回に頼める上限）。
const EXPLORE_MAX_COUNT: usize = 200;

fn explore_op(op: &str, k: Option<usize>) -> Result<ExploreOp, (String, String)> {
    let usage = |m: String| ("usage".to_string(), m);
    match op {
        "fork" => k
            .map(ExploreOp::Fork)
            .ok_or_else(|| usage("fork には k（状態の番号）が必要です".to_string())),
        "new_init" => Ok(ExploreOp::NewInit),
        "new_config" => Ok(ExploreOp::NewConfig),
        "new_trace" => Ok(ExploreOp::NewTrace),
        _ => Err(usage(format!(
            "op は fork・new_init・new_config・new_trace のどれかです（{op}）"
        ))),
    }
}

/// 失敗の JSON（`code` は `E0010`〜`E0013` か `usage`）。
fn explore_failure(code: &str, message: &str) -> String {
    to_json(&serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "ok": false,
        "code": code,
        "error": format!("[{code}] {message}"),
    }))
}

/// `uso800 check/run --cmd N --fork K | --new X [--anchor A] [--next M] --json` と同じ結果。
/// 見つけたインスタンスごとに 1 つの結果（なければ「別のインスタンスはなかった」結果が 1 つ）。1 つならオブジェクト、複数なら配列。
fn explore_json(model: &Model, source: &str, warnings: &[Diagnostic], req: &ExploreReq) -> String {
    let fail = |e: (String, String)| explore_failure(&e.0, &e.1);
    let op = match explore_op(&req.op, req.k) {
        Ok(op) => op,
        Err(e) => return fail(e),
    };
    let Some(prepared) = (req.cmd < model.commands.len())
        .then(|| prepare_command(model, req.cmd))
        .flatten()
    else {
        return fail((
            "usage".into(),
            format!("コマンド番号 {} はありません", req.cmd),
        ));
    };
    let anchor_no = req.anchor.unwrap_or(1).max(1);
    let want = req.count.unwrap_or(1).clamp(1, EXPLORE_MAX_COUNT);
    let no_anchor = |n: usize, have: usize| {
        (
            explore_codes::NO_ANCHOR.to_string(),
            format!(
                "探索の元にするインスタンス（{n} 番目）がありません（このコマンドのインスタンスは {have} 個）。反例・例のあるコマンドを選んでください"
            ),
        )
    };
    let mut backend = BatSatBackend::new();
    let solver = backend.name().to_string();
    let mut anchors: Vec<Solved> = Vec::new();
    prepared.solve_many(&mut backend, anchor_no, |o| {
        if let OutcomeKind::Sat(s) = o.kind {
            anchors.push(*s);
        }
    });
    let Some(mut cur) = anchors.get(anchor_no - 1).cloned() else {
        return fail(no_anchor(anchor_no, anchors.len()));
    };
    for step in &req.via {
        let sop = match explore_op(&step.op, step.k) {
            Ok(op) => op,
            Err(e) => return fail(e),
        };
        let pick = step.pick.unwrap_or(1).clamp(1, EXPLORE_MAX_COUNT);
        let mut found: Vec<Solved> = Vec::new();
        let r = prepared.explore::<BatSatBackend>(&cur, sop, pick, |o| {
            if let OutcomeKind::Sat(s) = o.kind {
                found.push(*s);
            }
        });
        if let Err(e) = r {
            return fail((e.code.to_string(), e.ja));
        }
        let Some(next) = found.get(pick - 1).cloned() else {
            return fail(no_anchor(pick, found.len()));
        };
        cur = next;
    }
    let mut outs: Vec<Outcome> = Vec::new();
    let exhausted = match prepared.explore::<BatSatBackend>(&cur, op, want, |o| outs.push(o)) {
        Ok(x) => x,
        Err(e) => return fail((e.code.to_string(), e.ja)),
    };
    let found = outs
        .iter()
        .filter(|o| matches!(o.kind, OutcomeKind::Sat(_)))
        .count();
    if outs.is_empty() {
        outs.push(Outcome::exhausted_unsat(0, 0));
    }
    let k = match op {
        ExploreOp::Fork(k) => Some(k),
        _ => None,
    };
    let src = SourceInfo {
        file: FILE_NAME,
        text: source,
    };
    let mut count = 0;
    let results: Vec<ResultJson> = outs
        .iter()
        .map(|o| {
            count += usize::from(matches!(o.kind, OutcomeKind::Sat(_)));
            let mut r = build_result_nth(
                &prepared,
                o,
                &src,
                &solver,
                Timing::default(),
                warnings,
                None,
            );
            r.explore = Some(ExploreJson {
                op: op.name(),
                k,
                anchor: anchor_no,
                found: count,
                of_requested: want,
                exhausted: exhausted && count == found,
                timed_out: false,
            });
            r
        })
        .collect();
    if results.len() == 1 {
        to_json(&results[0])
    } else {
        to_json(&results)
    }
}

/// 探索の操作。`req` は [`ExploreReq`] の JSON。結果は `uso800_check` と同じ形（`--json` と同じ）。
/// 仕様のエラーは `uso800_parse` と同じ形、探索を断るとき・元のインスタンスがないときは `{ok:false, code, error}`。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_explore(src_ptr: u32, src_len: u32, req_ptr: u32, req_len: u32) -> u32 {
    let source = read_source(src_ptr, src_len);
    let req_text = read_source(req_ptr, req_len);
    let loaded = typeck::load_with(FILE_NAME, &source, &uso800_core::modules::NoFiles);
    let Some(model) = loaded.model.as_ref().filter(|_| !loaded.has_errors()) else {
        let mut parsed = loaded.parsed;
        return store(parse_output(&mut parsed, loaded.diagnostics));
    };
    let req: ExploreReq = match serde_json::from_str(&req_text) {
        Ok(r) => r,
        Err(e) => {
            return store(explore_failure(
                "usage",
                &format!("探索の要求を読めません: {e}"),
            ));
        }
    };
    let warnings: Vec<Diagnostic> = loaded
        .diagnostics
        .iter()
        .filter(|d| !d.is_error())
        .cloned()
        .collect();
    store(explore_json(model, &source, &warnings, &req))
}

// ---- BatSat の自己検査（wasm 上で動くかの確認） ----

/// 鳩ノ巣原理 PHP(pigeons, holes) を組み立て、変数数と節数も返す。
#[allow(clippy::needless_range_loop)] // 添字が穴・鳩の番号そのものなので添字ループの方が読みやすい
fn solve_php(pigeons: u32, holes: u32) -> (SatResult, usize, usize) {
    let (p, h) = (pigeons as usize, holes as usize);
    let mut b = BatSatBackend::new();
    let x: Vec<Vec<Lit>> = (0..p)
        .map(|_| (0..h).map(|_| b.new_var()).collect())
        .collect();
    for row in &x {
        b.add_clause(row);
    }
    for j in 0..h {
        for i in 0..p {
            for k in i + 1..p {
                b.add_clause(&[!x[i][j], !x[k][j]]);
            }
        }
    }
    let r = b.solve(&[]);
    (r, b.num_vars(), b.num_clauses())
}

fn encode(r: SatResult) -> i32 {
    match r {
        SatResult::Sat => 1,
        SatResult::Unsat => 0,
        SatResult::Unknown => -1,
    }
}

/// PHP(pigeons, holes) を解く。1 = SAT、0 = UNSAT、-1 = 不明。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_selftest_php(pigeons: u32, holes: u32) -> i32 {
    encode(solve_php(pigeons, holes).0)
}

/// PHP(pigeons, holes) の CNF の変数数。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_selftest_php_vars(pigeons: u32, holes: u32) -> u32 {
    solve_php(pigeons, holes).1 as u32
}

/// PHP(pigeons, holes) の CNF の節数。
#[unsafe(no_mangle)]
pub extern "C" fn uso800_selftest_php_clauses(pigeons: u32, holes: u32) -> u32 {
    solve_php(pigeons, holes).2 as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_selftest() {
        assert_eq!(uso800_selftest_php(4, 3), 0);
        assert_eq!(uso800_selftest_php(3, 3), 1);
        assert_eq!(uso800_selftest_php_vars(4, 3), 12);
        // 鳩ごとの節 4 + 穴ごとの対 3 * C(4,2)=18
        assert_eq!(uso800_selftest_php_clauses(4, 3), 22);
    }

    /// 文字列を渡して結果 JSON を読み戻す（JS ラッパーと同じ手順）。
    fn call(f: impl Fn(u32, u32) -> u32, src: &str) -> serde_json::Value {
        let ptr = uso800_alloc(src.len() as u32);
        BUFFERS.with(|b| {
            let mut b = b.borrow_mut();
            let v = b.get_mut(&ptr).unwrap();
            v[..src.len()].copy_from_slice(src.as_bytes());
        });
        let h = f(ptr, src.len() as u32);
        uso800_free(ptr, src.len() as u32);
        assert_ne!(uso800_result_len(h), 0);
        let s = RESULTS.with(|r| String::from_utf8(r.borrow()[&h].clone()).unwrap());
        uso800_result_free(h);
        assert_eq!(uso800_result_len(h), 0);
        serde_json::from_str(&s).unwrap()
    }

    #[test]
    fn parse_and_check_roundtrip() {
        let ok = call(|p, l| uso800_parse(p, l), "sig A {}");
        assert_eq!(ok["ok"], true);
        let bad = call(|p, l| uso800_parse(p, l), "sig {");
        assert_eq!(bad["ok"], false);
        assert!(!bad["diagnostics"].as_array().unwrap().is_empty());
        let cmds = call(|p, l| uso800_commands(p, l), "sig A {}\nrun {} for 2");
        assert_eq!(cmds["commands"][0]["kind"], "run");
        let r = call(|p, l| uso800_check(p, l, -1), "sig A {}\nrun {} for 2");
        assert_eq!(r["status"], "sat");
    }

    /// 探索の操作: 1 つのインスタンスから別のインスタンスを探せ、断るときは診断コードを返す。
    #[test]
    fn explore_roundtrip() {
        let src = "enum Color { Red, Green }\nsig L { var c: one Color }\ninit { all l: L | l.c = Red }\naction paint[l: L, k: Color] { l.c' = k }\nrun { some l: L | eventually l.c = Green } for 2 L, 3 steps\n";
        let req = |r: &str| {
            let (a, b) = (uso800_alloc(src.len() as u32), uso800_alloc(r.len() as u32));
            BUFFERS.with(|m| {
                let mut m = m.borrow_mut();
                m.get_mut(&a).unwrap()[..src.len()].copy_from_slice(src.as_bytes());
                m.get_mut(&b).unwrap()[..r.len()].copy_from_slice(r.as_bytes());
            });
            let h = uso800_explore(a, src.len() as u32, b, r.len() as u32);
            let s = RESULTS.with(|m| String::from_utf8(m.borrow()[&h].clone()).unwrap());
            uso800_result_free(h);
            serde_json::from_str::<serde_json::Value>(&s).unwrap()
        };
        let r = req(r#"{"cmd":0,"op":"new_trace"}"#);
        assert_eq!(r["status"], "sat", "{r}");
        assert_eq!(r["explore"]["op"], "new_trace");
        let e = req(r#"{"cmd":0,"op":"fork","k":9}"#);
        assert_eq!(e["code"], "E0011", "{e}");
    }

    /// 標準ライブラリの `open` はブラウザでも使える。ユーザーのファイルは E0808 で断る。
    #[test]
    fn stdlib_open_works_and_user_files_are_refused() {
        let src = "open util/ordering[A]\nsig A {}\ncheck { all a: A | lte[first, a] } for 3";
        let ok = call(|p, l| uso800_parse(p, l), src);
        assert_eq!(ok["ok"], true, "{ok}");
        let r = call(|p, l| uso800_check(p, l, -1), src);
        assert_eq!(r["status"], "ok", "{r}");
        let bad = call(|p, l| uso800_parse(p, l), "open lib/mine\nsig A {}");
        assert_eq!(bad["ok"], false);
        assert_eq!(bad["diagnostics"][0]["code"], "E0808");
        assert!(
            bad["diagnostics"][0]["message_en"]
                .as_str()
                .unwrap()
                .contains("browser")
        );
    }

    /// 回帰（Round 35）: 状態が 32 通りの活性の無界の検査（再帰の直径だけ）は、k が 40 を超えると 1 回の求解が極端に重く、
    /// 既定の上限（64）では 10 分を超えても終わらない。Round 45 で既定の方式が `auto` になり、k-liveness が k = 1 で示すので、
    /// この仕様はすぐ「成り立つ」で終わる（ファザーの絞り〔`uso800_fuzz::init`〕は、k-liveness で示せない仕様のために残す）。
    #[test]
    fn fuzz_cap_keeps_unbounded_liveness_short() {
        let src = include_str!("../../uso800-core/tests/k_liveness/flags_many.uso");
        uso800_core::run::set_default_unbounded_max_k(uso800_fuzz::FUZZ_UNBOUNDED_MAX_K);
        let t0 = std::time::Instant::now();
        let r = call(|p, l| uso800_check(p, l, 0), src);
        // 戻さない（並行して走るファザーのテストも同じ絞りを使うため。このテストバイナリに、既定の 64 を前提にしたものはない）
        assert_eq!(r["status"], "ok", "{r}");
        assert_eq!(r["result"]["unbounded"]["verdict"], "holds", "{r}");
        assert_eq!(r["result"]["unbounded"]["method"], "k-liveness", "{r}");
        assert!(t0.elapsed().as_secs() < 30, "{:?}", t0.elapsed());
    }

    /// ファジング（ブラウザの入口: 構文・コマンド一覧・検査・探索の操作）。panic・内部エラー・JSON にできないことを探す。
    /// 長く回すには `USO800_FUZZ_ITERS=3000 cargo test -p uso800-wasm --release fuzz -- --nocapture`。
    #[test]
    fn fuzz_browser_entry_points() {
        use uso800_fuzz::corpus::uso_seeds;
        use uso800_fuzz::mutate::make_spec;
        use uso800_fuzz::oracle::{guard, save_finding};
        use uso800_fuzz::rng::Rng;
        // 実際のソフトウェアの検査の仕様（（非公開の事例））は、実物の事実を `--inst-from` で渡して
        // 解く前提で、スコープが大きい（原子 240 個など）。この入口はブラウザと同じく時間の上限なしで
        // 全部のコマンドを解くので、その変異は debug で見張りの 120 秒を超える（Round 65 の ある事例・
        // Round 66 の ある事例）。例を足すたびに乱数の列がずれて当たり直すので、種から外す
        // （CLI・MCP のファザーの種には残す）
        let seeds: Vec<_> = uso_seeds()
            .into_iter()
            .filter(|(name, _)| !name.starts_with("examples/real/"))
            .collect();
        let n = uso800_fuzz::iters(60);
        let mut rng = Rng::new(uso800_fuzz::seed(12));
        let mut found = Vec::new();
        for i in 0..n {
            let (_, src) = make_spec(&mut rng, &seeds);
            let cmd = [-1i32, 0, 1, 99999, -2, i32::MIN, i32::MAX][rng.below(7)];
            let req = [
                r#"{"cmd":0,"op":"new_trace"}"#,
                r#"{"cmd":0,"op":"fork","k":1}"#,
                r#"{"cmd":1,"op":"new_init"}"#,
                r#"{"cmd":-1,"op":"new_config"}"#,
                r#"{"cmd":0,"op":"x"}"#,
                r#"{"cmd":"a"}"#,
                r#"[1,2"#,
                "",
                r#"{"cmd":0,"op":"fork","k":99999999999999999999}"#,
            ][rng.below(9)];
            let r = guard("wasm", &src, || {
                let mut outs = Vec::new();
                for which in 0..4 {
                    let ptr = uso800_alloc(src.len() as u32);
                    BUFFERS.with(|b| {
                        let mut b = b.borrow_mut();
                        let v = b.get_mut(&ptr).unwrap();
                        v[..src.len()].copy_from_slice(src.as_bytes());
                    });
                    let h = match which {
                        0 => uso800_parse(ptr, src.len() as u32),
                        1 => uso800_commands(ptr, src.len() as u32),
                        2 => uso800_check(ptr, src.len() as u32, cmd),
                        _ => {
                            let rp = uso800_alloc(req.len() as u32);
                            BUFFERS.with(|b| {
                                let mut b = b.borrow_mut();
                                let v = b.get_mut(&rp).unwrap();
                                v[..req.len()].copy_from_slice(req.as_bytes());
                            });
                            let h = uso800_explore(ptr, src.len() as u32, rp, req.len() as u32);
                            uso800_free(rp, req.len() as u32);
                            h
                        }
                    };
                    uso800_free(ptr, src.len() as u32);
                    let s = RESULTS.with(|r| r.borrow().get(&h).cloned().unwrap_or_default());
                    uso800_result_free(h);
                    outs.push(String::from_utf8(s).ok());
                }
                outs
            });
            match r {
                Err(m) => {
                    let p = save_finding("wasm", "uso", &src);
                    found.push(format!("[{i}] panic: {m}\n  入力: {p}"));
                }
                Ok(outs) => {
                    for (k, o) in outs.iter().enumerate() {
                        let bad = match o {
                            None => Some("UTF-8 でない出力".to_string()),
                            Some(s) if s.is_empty() => Some("出力が空".to_string()),
                            Some(s) if serde_json::from_str::<serde_json::Value>(s).is_err() => {
                                Some("JSON として読めない".to_string())
                            }
                            Some(s)
                                if s.contains("\"internal_error\"") || s.contains("\"E0900\"") =>
                            {
                                Some("内部エラー".to_string())
                            }
                            _ => None,
                        };
                        if let Some(why) = bad {
                            let p = save_finding("wasm", "uso", &src);
                            found.push(format!("[{i}] 入口 {k}: {why}\n  入力: {p}"));
                        }
                    }
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
