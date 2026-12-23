//! メタモルフィックテスト（Round 22）。
//!
//! 答えが変わらないはずの書き換え（名前の付け替え・宣言や制約の並べ替え・制約の分け方・同値な言い換え・何もしない追加）を
//! 仕様に施し、書き換えの前後で答えが同じかを見る。翻訳と評価器は構文解析・型検査・モジュールの展開を共有しているので、
//! そこで仕様を読み違えると両方が同じように間違えて、検算では見つからない。このテストはそれを見つけるためのもの。
//!
//! 見る関係（詳しくは `docs/spec/selfcheck.md` の 1 章）:
//! - 書き換えの前後で、コマンドごとの結果（反例のある・なし、例のある・なし）と、テストの合否が同じ
//! - 対称性の除去を切って数えた解の数が、解を変えない書き換えで同じ
//! - 名前の付け替えだけなら、unsat core も同じ
//! - スコープを 1 つ増やしても、反例・例は残る（単調性）
//! - 対称性の除去・`util/ordering` の順序の固定を切っても、答えが同じ
//!
//! 題材: `tests/` と `examples/` の仕様、`scripts/alloy-gen.mjs`（`node` があるとき）が作る仕様。
//! 件数は環境変数 `USO800_META_COUNT`（生成器 1 種類あたりの仕様の数。既定 25）で変えられる。

#[path = "metamorphic/rewrite.rs"]
mod rewrite;

use std::collections::BTreeMap;
use std::sync::Mutex;

use rewrite::Rewriter;
use uso800_core::model::Model;
use uso800_core::result::{status_of_meta, test_passes};
use uso800_core::run::{CoreInfo, OutcomeKind, TaskKind, prepare_command, prepare_test};
use uso800_core::sat::BatSatBackend;
use uso800_core::translate::set_order_fixing;
use uso800_core::typeck;

static SHAPE_LIMITED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `set_order_fixing` はプロセス全体に効くので、テストは 1 つずつ動かす。
static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn load(name: &str, src: &str) -> Option<Model> {
    let l = typeck::load(name, src);
    if l.has_errors() { None } else { l.model }
}

/// 型検査まで通るか（診断のうちエラーを文字にして返す）。
fn load_err(name: &str, src: &str) -> Result<Model, String> {
    let l = typeck::load(name, src);
    if l.has_errors() {
        Err(l
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| format!("{} {}", d.code, d.message_en))
            .collect::<Vec<_>>()
            .join("; "))
    } else {
        l.model.ok_or_else(|| "model なし".to_string())
    }
}

// ---- 答え ----

#[derive(Clone, Debug, PartialEq, Eq)]
struct Answer {
    /// コマンドごとの結果（`status_of_meta`）。
    status: Vec<String>,
    /// コマンドごとに、解（反例・例）が見つかったか。
    found: Vec<bool>,
    /// 単調性の対象になる普通の `check` / `run` か。
    plain: Vec<bool>,
    /// テストの合否。
    tests: Vec<Option<bool>>,
    /// コマンドごとの unsat core。
    cores: Vec<Option<CoreKey>>,
}

type CoreKey = (Vec<String>, Vec<String>, bool);

fn core_key(c: &CoreInfo) -> CoreKey {
    (
        c.must.iter().map(|g| format!("{g:?}")).collect(),
        c.may.iter().map(|g| format!("{g:?}")).collect(),
        c.minimal,
    )
}

fn answer(model: &Model) -> Result<Answer, String> {
    let mut a = Answer {
        status: vec![],
        found: vec![],
        plain: vec![],
        tests: vec![],
        cores: vec![],
    };
    for i in 0..model.commands.len() {
        let p = prepare_command(model, i).ok_or("prepare_command")?;
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        if let OutcomeKind::Internal(m) = &o.kind {
            return Err(format!("コマンド {i}: internal_error: {m}"));
        }
        a.status
            .push(status_of_meta(&p.meta, &o.kind).as_str().to_string());
        a.found.push(matches!(o.kind, OutcomeKind::Sat(_)));
        a.plain.push(
            matches!(p.meta.kind, TaskKind::Check | TaskKind::Run)
                && !p.meta.deadlock
                && !p.meta.inductive,
        );
        a.cores.push(o.core.as_ref().map(core_key));
    }
    for i in 0..model.tests.len() {
        let p = prepare_test(model, i).ok_or("prepare_test")?;
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        if let OutcomeKind::Internal(m) = &o.kind {
            return Err(format!("テスト {i}: internal_error: {m}"));
        }
        a.tests.push(test_passes(model.tests[i].expect, &o.kind));
    }
    Ok(a)
}

/// 解の数（対称性の除去を切る。`cap` に達したら `None`）。コマンドごと。
fn counts(model: &Model, cap: usize) -> Result<Vec<Option<usize>>, String> {
    let mut m = model.clone();
    m.options.symmetry = false;
    let mut out = Vec::new();
    for i in 0..m.commands.len() {
        let p = prepare_command(&m, i).ok_or("prepare_command")?;
        if p.meta.deadlock || p.meta.inductive {
            out.push(None);
            continue;
        }
        let mut b = BatSatBackend::new();
        let mut n = 0usize;
        let done = p.solve_many(&mut b, cap, |o| {
            if let OutcomeKind::Sat(_) = o.kind {
                n += 1;
            }
        });
        out.push(if done { Some(n) } else { None });
    }
    Ok(out)
}

// ---- 題材 ----

fn tests_dir() -> String {
    env!("CARGO_MANIFEST_DIR").to_string() + "/tests"
}

fn read_dir_specs(dir: &str, prefix: &str, out: &mut Vec<(String, String)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    for p in files {
        let name = format!("{prefix}/{}", p.file_name().unwrap().to_string_lossy());
        if name.ends_with("_diag.uso") {
            continue;
        }
        out.push((name, std::fs::read_to_string(&p).unwrap()));
    }
}

/// 同梱の仕様。
fn corpus_files() -> Vec<(String, String)> {
    let t = tests_dir();
    let mut v = Vec::new();
    for d in [
        "specs",
        "temporal_specs",
        "int_specs",
        "alloy_trace",
        "alloy_classics",
        "seq_specs",
        "string_specs",
        "liveness",
        "fairness",
        "inductive",
        "unbounded",
    ] {
        read_dir_specs(&format!("{t}/{d}"), d, &mut v);
    }
    read_dir_specs(
        &format!("{}/../../examples", env!("CARGO_MANIFEST_DIR")),
        "examples",
        &mut v,
    );
    v
}

/// debug ビルドでは遅すぎるので、題材を間引く（同梱の仕様は `STRIDE` 件に 1 件、生成する仕様は少なめ）。
/// 全部を回すのは `cargo test --release -p uso800-core --test metamorphic`（CI の `check` ジョブ）。`USO800_META_FULL=1` でも全部。
fn stride() -> usize {
    if cfg!(debug_assertions) && std::env::var("USO800_META_FULL").is_err() {
        8
    } else {
        1
    }
}

fn env_count() -> usize {
    let d = if stride() > 1 { 6 } else { 25 };
    std::env::var("USO800_META_COUNT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(d)
}

/// `scripts/alloy-gen.mjs` で作った仕様。`node` がなければ空（`USO800_META_REQUIRE_NODE` があれば失敗）。
fn generated(kind: &str, seeds: impl Iterator<Item = u64>) -> Vec<(String, String)> {
    let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    let mut out = Vec::new();
    for seed in seeds {
        let r = std::process::Command::new("node")
            .args(["scripts/alloy-gen.mjs", kind, &seed.to_string()])
            .current_dir(&root)
            .output();
        match r {
            Ok(o) if o.status.success() => {
                out.push((
                    format!("gen/{kind}_{seed}"),
                    String::from_utf8(o.stdout).unwrap(),
                ));
            }
            _ => {
                assert!(
                    std::env::var("USO800_META_REQUIRE_NODE").is_err(),
                    "node で alloy-gen.mjs を動かせません"
                );
                eprintln!("node がないので、生成した仕様は使いません");
                return out;
            }
        }
    }
    out
}

fn all_specs() -> Vec<(String, String)> {
    let n = env_count() as u64;
    let mut v = corpus_files();
    v.extend(generated("struct", 70_000..70_000 + n));
    v.extend(generated("temporal", 71_000..71_000 + n));
    let k = stride();
    v.into_iter()
        .enumerate()
        .filter(|(i, _)| i % k == 0)
        .map(|(_, x)| x)
        .collect()
}

// ---- 書き換えの一覧 ----

type Rw = fn(&mut Rewriter, &str) -> Option<String>;
type Named = Vec<(&'static str, Rw)>;

fn rewrites() -> Named {
    vec![
        ("rename", |r, s| r.rename(s).map(|x| x.0)),
        ("reorder-fields-blocks", |r, s| {
            r.reorder(s, false, true, true)
        }),
        ("reorder-decls", |r, s| r.reorder(s, true, false, false)),
        ("regroup", |r, s| r.regroup(s)),
        ("equiv", |r, s| r.equiv(s)),
        ("noop", |r, s| r.noop(s, false)),
        ("enum-to-sigs", |r, s| r.enums_to_sigs(s)),
        ("inline-preds", |r, s| r.inline_preds(s)),
        ("all", |r, s| {
            let s = r.equiv(s)?;
            let s = r.regroup(&s)?;
            let s = r.reorder(&s, false, true, true)?;
            let s = r.reorder(&s, true, false, false)?;
            let s = r.rename(&s)?.0;
            r.noop(&s, false)
        }),
    ]
}

#[derive(Default)]
struct Tally {
    specs: usize,
    commands: usize,
    applied: BTreeMap<&'static str, usize>,
    invalid: BTreeMap<&'static str, usize>,
    unchanged: BTreeMap<&'static str, usize>,
    invalid_samples: Vec<String>,
    failures: Vec<String>,
}

/// 書き換えで形が変わると、無界の検査（`always P` など決まった形だけ対応）が `unsupported` になることがある。
/// それは対応する形の制限で、答えの食い違いではないので、その分は比べない。
fn compare(a: &Answer, b: &Answer, with_core: bool) -> Option<String> {
    let (a, mut b) = (a.clone(), b.clone());
    for i in 0..a.status.len() {
        if b.status[i] == "unsupported" && a.status[i] != "unsupported" {
            SHAPE_LIMITED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            b.status[i] = a.status[i].clone();
        }
    }
    let (a, b) = (&a, &b);
    if a.status != b.status {
        return Some(format!("結果が違う {:?} → {:?}", a.status, b.status));
    }
    if a.tests != b.tests {
        return Some(format!("テストの合否が違う {:?} → {:?}", a.tests, b.tests));
    }
    if with_core && a.cores != b.cores {
        return Some(format!("unsat core が違う {:?} → {:?}", a.cores, b.cores));
    }
    None
}

#[test]
fn rewrites_preserve_answers() {
    let _g = lock();
    let mut t = Tally::default();
    for (name, src) in all_specs() {
        let Some(model) = load(&name, &src) else {
            continue;
        };
        let t0 = std::time::Instant::now();
        let Ok(base) = answer(&model) else { continue };
        if std::env::var("USO800_META_TRACE").is_ok() {
            eprintln!("base {name} {:?}", t0.elapsed());
        }
        t.specs += 1;
        t.commands += base.status.len();
        for (k, (rname, rw)) in rewrites().into_iter().enumerate() {
            for rep in 0..2u64 {
                let seed = (t.specs as u64) * 131 + k as u64 * 7 + rep;
                let mut r = Rewriter::new(seed);
                let Some(new) = rw(&mut r, &src) else {
                    *t.invalid.entry(rname).or_default() += 1;
                    continue;
                };
                if new == src {
                    *t.unchanged.entry(rname).or_default() += 1;
                    continue;
                }
                let m2 = match load_err(&name, &new) {
                    Ok(m) => m,
                    Err(e) => {
                        *t.invalid.entry(rname).or_default() += 1;
                        if t.invalid_samples.len() < 40 {
                            t.invalid_samples
                                .push(format!("[{rname}] {name} seed={seed}: {e}"));
                        }
                        continue;
                    }
                };
                *t.applied.entry(rname).or_default() += 1;
                if m2.commands.len() != model.commands.len() || m2.tests.len() != model.tests.len()
                {
                    t.failures.push(format!(
                        "[{rname}] {name} seed={seed}: コマンド・テストの数が変わった"
                    ));
                    continue;
                }
                match answer(&m2) {
                    Err(e) => t.failures.push(format!(
                        "[{rname}] {name} seed={seed}: {e}\n--- 書き換え後 ---\n{new}"
                    )),
                    Ok(a2) => {
                        if let Some(d) = compare(&base, &a2, rname == "rename") {
                            t.failures.push(format!(
                                "[{rname}] {name} seed={seed}: {d}\n--- 書き換え後 ---\n{new}"
                            ));
                        }
                    }
                }
            }
        }
    }
    eprintln!(
        "仕様 {} 件・コマンド {} 個\n適用 {:?}\n成り立たず {:?}\n変わらず {:?}",
        t.specs, t.commands, t.applied, t.invalid, t.unchanged
    );
    eprintln!(
        "形の制限で unsupported になったコマンド {}",
        SHAPE_LIMITED.load(std::sync::atomic::Ordering::Relaxed)
    );
    for s in &t.invalid_samples {
        eprintln!("成り立たなかった例: {s}");
    }
    assert!(t.specs >= 100 / stride(), "仕様が少なすぎます: {}", t.specs);
    for (n, _) in rewrites() {
        assert!(
            t.applied.get(n).copied().unwrap_or(0)
                >= if stride() > 1 {
                    if n == "inline-preds" { 0 } else { 3 }
                } else if n == "inline-preds" {
                    10
                } else {
                    50
                },
            "{n} の適用が少なすぎます: {:?}",
            t.applied
        );
    }
    assert!(t.failures.is_empty(), "\n{}", t.failures.join("\n\n"));
}

#[test]
fn solution_counts_preserved() {
    let _g = lock();
    let n = env_count() as u64;
    let mut specs = generated("count", 72_000..72_000 + 2 * n);
    // 小さな構造の既存の仕様も（数が多すぎるものは数えない）
    let t = tests_dir();
    for d in ["specs", "alloy_classics"] {
        read_dir_specs(&format!("{t}/{d}"), d, &mut specs);
    }
    let k = stride();
    let specs: Vec<_> = specs
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i % k == 0)
        .map(|(_, x)| x)
        .collect();
    let mut compared = 0usize;
    let mut failures = Vec::new();
    let mut invalid = 0usize;
    for (name, src) in specs {
        let Some(model) = load(&name, &src) else {
            continue;
        };
        let Ok(base) = counts(&model, 300) else {
            continue;
        };
        if base.iter().all(Option::is_none) {
            continue;
        }
        for (k, (rname, rw)) in rewrites().into_iter().enumerate() {
            let seed = 900 + k as u64;
            let mut r = Rewriter::new(seed);
            let Some(new) = rw(&mut r, &src) else {
                invalid += 1;
                continue;
            };
            let Some(m2) = load(&name, &new) else {
                invalid += 1;
                continue;
            };
            let Ok(c2) = counts(&m2, 300) else { continue };
            compared += 1;
            if base != c2 {
                failures.push(format!("[{rname}] {name} seed={seed}: 解の数が違う {base:?} → {c2:?}\n--- 書き換え後 ---\n{new}"));
            }
        }
    }
    eprintln!("解の数を比べた回数 {compared}（成り立たず {invalid}）");
    assert!(
        compared >= 100 / stride(),
        "比べた回数が少なすぎます: {compared}"
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn widening_scopes_keeps_counterexamples() {
    let _g = lock();
    let mut checked = 0usize;
    let mut failures = Vec::new();
    for (name, src) in all_specs() {
        let Some(model) = load(&name, &src) else {
            continue;
        };
        // モジュールの `exactly` の引数はスコープを増やすと意味が変わるので、`open` のある仕様は除く
        if src.lines().any(|l| l.trim_start().starts_with("open ")) {
            continue;
        }
        let Ok(base) = answer(&model) else { continue };
        for (what, steps, sigs) in [("scope", false, true), ("steps", true, false)] {
            let mut r = Rewriter::new(5);
            let Some(new) = r.widen_scopes(&src, steps, sigs) else {
                continue;
            };
            if new == src {
                continue;
            }
            let Some(m2) = load(&name, &new) else {
                continue;
            };
            if m2.commands.len() != model.commands.len() {
                continue;
            }
            let Ok(a2) = answer(&m2) else {
                failures.push(format!("{name} [{what}]: 解けない"));
                continue;
            };
            for i in 0..base.found.len() {
                if base.found[i] && base.plain[i] {
                    checked += 1;
                    if !a2.found[i] {
                        failures.push(format!(
                            "{name} [{what}] コマンド {i}: {} だったのに、増やすと {} になった\n--- 増やした後 ---\n{new}",
                            base.status[i], a2.status[i]
                        ));
                    }
                }
            }
        }
    }
    eprintln!("単調性を確かめたコマンド {checked} 個");
    assert!(
        checked >= 50 / stride(),
        "確かめたコマンドが少なすぎます: {checked}"
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn engine_switches_keep_answers() {
    let _g = lock();
    let mut failures = Vec::new();
    let mut n = 0usize;
    for (name, src) in all_specs() {
        let Some(model) = load(&name, &src) else {
            continue;
        };
        let Ok(base) = answer(&model) else { continue };
        let mut nosym = model.clone();
        nosym.options.symmetry = false;
        match answer(&nosym) {
            Ok(a) => {
                n += 1;
                if a.status != base.status || a.tests != base.tests {
                    failures.push(format!(
                        "{name}: 対称性の除去の切り替えで答えが違う {:?} → {:?}",
                        base.status, a.status
                    ));
                }
            }
            Err(e) => failures.push(format!("{name}: 対称性の除去を切ると {e}")),
        }
        if src.contains("util/ordering") {
            set_order_fixing(false);
            let r = answer(&model);
            set_order_fixing(true);
            match r {
                Ok(a) => {
                    if a.status != base.status || a.tests != base.tests || a.cores != base.cores {
                        failures.push(format!(
                            "{name}: 順序の固定の切り替えで答えが違う {:?} → {:?}",
                            base.status, a.status
                        ));
                    }
                }
                Err(e) => failures.push(format!("{name}: 順序の固定を切ると {e}")),
            }
        }
    }
    set_order_fixing(true);
    eprintln!("エンジンの切り替えを確かめた仕様 {n} 件");
    assert!(n >= 100 / stride());
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// 道具の感度の確認: 意味を変える書き換え（`all` を `some` に）は、ちゃんと食い違いとして見つかる。
#[test]
fn harness_detects_meaning_changes() {
    let _g = lock();
    let src = "sig A {}\ncheck { all a: A | some a } for 2\nrun { some a: A | some a } for 2\n";
    let bad = src.replace("all a", "some a");
    let (m1, m2) = (load("a", src).unwrap(), load("b", &bad).unwrap());
    let (a1, a2) = (answer(&m1).unwrap(), answer(&m2).unwrap());
    assert!(compare(&a1, &a2, false).is_some(), "{a1:?} {a2:?}");
    // 正しい言い換えでは食い違わない
    let good = src.replace("all a: A | some a", "no a: A | not (some a)");
    let a3 = answer(&load("c", &good).unwrap()).unwrap();
    assert!(compare(&a1, &a3, true).is_none());
}
