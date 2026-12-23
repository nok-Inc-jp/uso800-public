//! Alloy の有名な題材で、uso800 が「数学で決まる答え」「よく知られた答え」と同じ答えを出すかを確かめる。
//!
//! `tests/alloy_classics/*.uso` は題材ごとの仕様（問題の内容から自分で書いたもの。Alloy や本のモデルの写しではない）。
//! 先頭のコメントで読み方を決める。
//!
//! - `// expect: a, b, c` コマンドを並べた順のステータス（`ok` `violation` `sat` `unsat` `deadlock`）
//! - `// known: ...` その答えが Alloy でも同じになる根拠（数学の事実・よく知られた結果）。必須
//! - `// count: 0=16, 2=24` コマンド番号 = 解の数。対称性の除去を切って `solve_many` で数え、ちょうどその数で尽きること
//!   （有効にしたときは 1 個以上、無効のとき以下で尽きること）
//! - `// states: 1=8` コマンド番号 = 最初に出る解（例・反例）のトレースの状態の数（最短であること）
//!
//! どのコマンドも、対称性の除去が有効でも無効でも `expect` と同じステータスになること（SAT/UNSAT を変えない）。
//! 検査時間の表は `cargo test --release -p uso800-core --test alloy_classics timing_table -- --ignored --nocapture`。

mod common;

use common::expectations;
use std::time::Instant;
use uso800_core::model::Model;
use uso800_core::result::status_of_meta;
use uso800_core::run::{Outcome, OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn dir() -> String {
    format!("{}/tests/alloy_classics", env!("CARGO_MANIFEST_DIR"))
}

fn source(name: &str) -> String {
    std::fs::read_to_string(format!("{}/{name}.uso", dir())).unwrap()
}

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn with_symmetry(model: &Model, on: bool) -> Model {
    let mut m = model.clone();
    m.options.symmetry = on;
    m
}

/// `// key: 0=16, 2=24` を（番号、値）の並びにする。なければ空。
fn pairs(src: &str, key: &str) -> Vec<(usize, usize)> {
    let prefix = format!("// {key}:");
    let Some(line) = src.lines().find_map(|l| l.strip_prefix(prefix.as_str())) else {
        return Vec::new();
    };
    line.split(',')
        .map(|p| {
            let (i, n) = p.trim().split_once('=').expect("`番号=値` の形");
            (i.trim().parse().unwrap(), n.trim().parse().unwrap())
        })
        .collect()
}

fn solve(model: &Model, i: usize) -> (&'static str, Outcome) {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    (status_of_meta(&p.meta, &o.kind).as_str(), o)
}

/// 互いに異なる解を、見つからなくなるまで数える（`max` まで）。返すのは（数、尽きたか）。
fn count(model: &Model, i: usize, max: usize) -> (usize, bool) {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let mut n = 0;
    let exhausted = p.solve_many(&mut b, max, |o| {
        if matches!(o.kind, OutcomeKind::Sat(_)) {
            n += 1;
        }
    });
    (n, exhausted)
}

fn states_of(o: &Outcome) -> Option<usize> {
    match &o.kind {
        OutcomeKind::Sat(s) => s.trace.as_ref().map(|t| t.states.len()),
        _ => None,
    }
}

fn classic(name: &str) {
    let src = source(name);
    assert!(
        src.lines().any(|l| l.starts_with("// known:")),
        "{name}: `// known:` がありません"
    );
    let model = load(name, &src);
    let want = expectations(&src);
    assert_eq!(
        want.len(),
        model.commands.len(),
        "{name}: expect の数とコマンドの数が違います"
    );
    let (on, off) = (with_symmetry(&model, true), with_symmetry(&model, false));
    for (i, w) in want.iter().enumerate() {
        let (s_on, o_on) = solve(&on, i);
        let (s_off, o_off) = solve(&off, i);
        assert_eq!(s_on, w, "{name} コマンド {i}: 対称性の除去が有効のとき");
        assert_eq!(s_off, w, "{name} コマンド {i}: 対称性の除去が無効のとき");
        for (o, tag) in [(&o_on, "有効"), (&o_off, "無効")] {
            assert!(
                !matches!(o.kind, OutcomeKind::Internal(_)),
                "{name} コマンド {i}: {tag}のとき自己検査に失敗"
            );
        }
        // 最短のトレース
        if let Some(&(_, n)) = pairs(&src, "states").iter().find(|(j, _)| *j == i) {
            assert_eq!(
                states_of(&o_on),
                Some(n),
                "{name} コマンド {i}: 状態の数（有効）"
            );
            assert_eq!(
                states_of(&o_off),
                Some(n),
                "{name} コマンド {i}: 状態の数（無効）"
            );
        }
    }
    for (i, n) in pairs(&src, "count") {
        let (got, exhausted) = count(&off, i, n + 10);
        assert_eq!(got, n, "{name} コマンド {i}: 解の数（対称性の除去なし）");
        assert!(exhausted, "{name} コマンド {i}: 解が尽きていません");
        // 有効にしたときは、同型な解がまとまって減るだけ（0 にはならない）
        let (got_on, exhausted_on) = count(&on, i, n + 10);
        assert!(
            (1..=n).contains(&got_on) && exhausted_on,
            "{name} コマンド {i}: 有効のときの解の数 {got_on} は 1〜{n} のはず"
        );
    }
}

macro_rules! classics {
    ($($name:ident),* $(,)?) => {
        const NAMES: &[&str] = &[$(stringify!($name)),*];
        $(
            #[test]
            fn $name() {
                classic(stringify!($name));
            }
        )*
    };
}

classics!(
    queens3,
    queens4,
    queens5,
    queens6,
    counts_relations,
    counts_functions,
    counts_orders,
    pigeonhole,
    coloring_k4,
    ramsey33,
    acyclic_total,
    address_book,
    family,
    filesystem,
    closure_chain,
    river_crossing,
    philosophers_naive,
    philosophers_waiter,
    mutex_naive,
    mutex_peterson,
    mutex_peterson_wrong,
    hotel_naive,
    hotel_fixed,
    leader_ring,
    leader_ring_buggy,
    int_wrap,
    int_reject,
);

/// 置いたファイルはすべてテストに載っている（載せ忘れを防ぐ）
#[test]
fn every_file_is_listed() {
    let mut files: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().to_string())
        .collect();
    files.sort();
    let mut listed: Vec<String> = NAMES.iter().map(|s| s.to_string()).collect();
    listed.sort();
    assert_eq!(files, listed);
    assert!(files.len() >= 12);
}

/// 検査時間の表（release で実行する）。`|題材|コマンド|ステータス|有効 ms|無効 ms|`
#[test]
#[ignore]
fn timing_table() {
    println!("| 題材 | # | ステータス | 対称性除去 有効 (ms) | 無効 (ms) |");
    println!("|---|---|---|---|---|");
    // 環境変数 CLASSICS に名前の一部を渡すと、その題材だけを測る
    let only = std::env::var("CLASSICS").unwrap_or_default();
    for name in NAMES.iter().filter(|n| n.contains(only.as_str())) {
        let src = source(name);
        let model = load(name, &src);
        let (on, off) = (with_symmetry(&model, true), with_symmetry(&model, false));
        for i in 0..model.commands.len() {
            let t = Instant::now();
            let (s, _) = solve(&on, i);
            let t_on = t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            let _ = solve(&off, i);
            let t_off = t.elapsed().as_secs_f64() * 1000.0;
            println!("| {name} | {i} | {s} | {t_on:.1} | {t_off:.1} |");
        }
    }
}
