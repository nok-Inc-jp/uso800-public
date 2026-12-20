//! `uso800 diff` のメタモルフィックテスト（docs/spec/requirements.md の 3 章・8.4）。
//!
//! 答えがわかっている書き換えを仕様に施し、`diff_texts`（CLI の `uso800 diff`・MCP の `diff_spec`・hook と同じ本体）の答えが
//! その関係を守るかを見る。見る関係:
//! 1. `diff(A, A)` は変更なし、承認なし
//! 2. 空白・コメント・並べ替え・括弧・何もしない追加では、承認が要る変更が出ない（`same_in_scope` か変更なし）
//! 3. 表明 `P` を `P and false`・`P and Q` にすると `stronger` か `same_in_scope`、`P or true`・`P or Q` にすると
//!    `weaker` か `same_in_scope`（`weaker` なら要承認 `assertion_weakened`）
//! 4. 対称性: `diff(A, B)` が `stronger` なら `diff(B, A)` は `weaker`（`same_in_scope`・`incomparable` は両向きで同じ）
//! 5. 表明を消すと `assertion_removed`、足すと承認なし。`invariant`・`init` を足すと `assumption_added`
//! 6. `fair` を足すと `assumption_added`、外すと承認なし。`strong fair` にすると `assumption_strengthened`
//! 7. 決定性: 同じ入力は同じ JSON
//!
//! 題材は同梱の仕様すべて（`tests/` 以下・`examples/`・`selfcheck/`）。debug ビルドでは間引く
//! （全部は `cargo test --release -p uso800-core --test diff_metamorphic`。`USO800_DIFF_FULL=1` でも全部）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use uso800_core::diff::{DiffReport, diff_texts, load_side};
use uso800_syntax::ast::{CheckTarget, DeclKind};

#[path = "metamorphic/rewrite.rs"]
#[allow(dead_code)]
mod rewrite;

// ---- 題材 ----

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut es: Vec<_> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    es.sort();
    for p in es {
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|e| e == "uso") {
            out.push(p);
        }
    }
}

fn corpus() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for d in ["crates/uso800-core/tests", "examples", "selfcheck"] {
        walk(&root.join(d), &mut files);
    }
    // 重い題材（`-slow.uso`・`hard_*`・`crates/uso800-fuzz/slow-seeds.txt`）は外す。間引きの位置が
    // 題材の追加でずれると、重い題材が選ばれて止まらなくなる（Round 88 の関門で当たった）
    let slow: Vec<String> = std::fs::read_to_string(root.join("crates/uso800-fuzz/slow-seeds.txt"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    files.retain(|p| {
        let base = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let rel = p
            .canonicalize()
            .ok()
            .and_then(|c| {
                root.canonicalize()
                    .ok()
                    .and_then(|r| c.strip_prefix(&r).ok().map(|x| x.display().to_string()))
            })
            .unwrap_or_default();
        !(base.starts_with("hard_") || base.ends_with("-slow.uso") || slow.contains(&rel))
    });
    let stride = if cfg!(debug_assertions) && std::env::var("USO800_DIFF_FULL").is_err() {
        10
    } else {
        1
    };
    files
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i % stride == 0)
        .filter_map(|(_, p)| {
            let name = p.strip_prefix(&root).unwrap_or(&p).display().to_string();
            let text = std::fs::read_to_string(&p).ok()?;
            // 読めない題材（わざと誤りを入れたもの）は使わない
            load_side(&name, &text).ok()?;
            Some((name, text))
        })
        .collect()
}

// ---- 書き換えの部品 ----

struct Asserts {
    /// 単一の式の表明: (名前, 本体のうち `{` `}` の間の範囲, 本体の文字列)
    single: Vec<(String, usize, usize, String)>,
}

fn asserts(src: &str) -> Option<Asserts> {
    let s = load_side("x", src).ok()?;
    let mut single = Vec::new();
    for d in s.parsed.file.decls.iter().filter(|d| !d.imported) {
        if let DeclKind::Assert { name, body } = &d.kind
            && body.exprs.len() == 1
            && body.span.end > body.span.start + 1
        {
            let (a, b) = (body.span.start + 1, body.span.end - 1);
            single.push((name.text.clone(), a, b, src.get(a..b)?.to_string()));
        }
    }
    Some(Asserts { single })
}

/// 本体 `[a, b)` を `new_inner` に差し替える。
fn replace_inner(src: &str, a: usize, b: usize, new_inner: &str) -> String {
    format!("{} {new_inner} {}", &src[..a], &src[b..])
}

/// 行末にコメントを足し、空行・字下げを増やす（意味は変えない）。
fn noisy(src: &str) -> String {
    let mut out = String::from("// diff_metamorphic: 先頭のコメント\n\n");
    for line in src.lines() {
        out.push_str("  ");
        out.push_str(line);
        out.push_str("  // 行末のコメント\n\n");
    }
    out
}

// ---- 結果の見方 ----

fn diff(a: &str, b: &str) -> DiffReport {
    diff_texts("a", a, "b", b)
}

fn json(r: &DiffReport) -> String {
    serde_json::to_string(r).unwrap()
}

fn needs_approval(r: &DiffReport) -> bool {
    r.summary.as_ref().is_some_and(|s| s.needs_approval)
}

fn is_unclassified_limit(r: &DiffReport) -> bool {
    r.items
        .iter()
        .any(|i| i.classification.as_deref() == Some("unclassified"))
}

#[derive(Default)]
struct Tally {
    checks: BTreeMap<&'static str, usize>,
    skipped: BTreeMap<&'static str, usize>,
    /// `unclassified`（SAT で分類できなかった）で比べなかったもの
    limited: BTreeMap<&'static str, usize>,
    /// 関係ごとの分類の内訳（`and-false=stronger` など。空振りでないことの確認用）
    classes: BTreeMap<String, usize>,
    failures: Vec<String>,
}

impl Tally {
    fn ok(&mut self, rel: &'static str) {
        *self.checks.entry(rel).or_default() += 1;
    }
    fn skip(&mut self, rel: &'static str) {
        *self.skipped.entry(rel).or_default() += 1;
    }
    fn limited(&mut self, rel: &'static str) {
        *self.limited.entry(rel).or_default() += 1;
    }
    fn fail(&mut self, name: &str, rel: &str, msg: String) {
        self.failures.push(format!("[{rel}] {name}: {msg}"));
    }
}

/// 強さの分類 (before → after) を取り出す。1 項目だけが変わった前提。
fn class_of<'a>(r: &'a DiffReport, kind: &str, name: &str) -> Option<&'a str> {
    r.items
        .iter()
        .find(|i| i.kind == kind && i.name == name && i.change == "changed")
        .and_then(|i| i.classification.as_deref())
}

fn flip(c: &str) -> &str {
    match c {
        "stronger" => "weaker",
        "weaker" => "stronger",
        o => o,
    }
}

// ---- 1 つの仕様に対する関係 ----

fn check_spec(name: &str, src: &str, t: &mut Tally) {
    // 1. diff(A, A)
    let r = diff(src, src);
    if !r.ok || !r.items.is_empty() || needs_approval(&r) {
        t.fail(name, "same", json(&r));
        return;
    }
    t.ok("same");

    // 7. 決定性（変更なしの比較）
    if json(&r) != json(&diff(src, src)) {
        t.fail(name, "determinism", "同じ入力で JSON が違う".into());
    }

    // 2. 空白・コメント
    let noisy_src = noisy(src);
    let r = diff(src, &noisy_src);
    if !r.ok || !r.items.is_empty() || needs_approval(&r) {
        t.fail(name, "noise", json(&r));
    } else {
        t.ok("noise");
    }

    // 2. 宣言の並べ替え（構造を変えない並べ替えだけ。表明などの項目は変更なしか同じ意味でなければならない）
    let mut rw = rewrite::Rewriter::new(0xd1ff);
    if let Some(re) = rw.reorder(src, true, true, true) {
        let r = diff(src, &re);
        if !r.ok {
            t.skip("reorder");
        } else if r.items.iter().any(|i| i.risk.is_some()) || needs_approval(&r) {
            t.fail(name, "reorder", format!("承認が要ると言った: {}", json(&r)));
        } else {
            t.ok("reorder");
        }
    } else {
        t.skip("reorder");
    }

    // 何もしない追加（先頭に pred・表明・invariant を足す）: 足した表明は承認なし、invariant は assumption_added だけ
    if let Some(re) = rw.noop(src, false) {
        let r = diff(src, &re);
        if !r.ok {
            t.skip("noop");
        } else {
            let risky: Vec<_> = r
                .items
                .iter()
                .filter(|i| i.risk.is_some())
                .map(|i| (i.kind.as_str(), i.name.as_str(), i.change.as_str()))
                .collect();
            let ok = risky
                .iter()
                .all(|(k, _, c)| *k == "invariant" && *c == "added")
                && risky.len() == 1;
            let only_added = r.items.iter().all(|i| i.change == "added");
            if !ok || !only_added {
                t.fail(name, "noop", format!("足しただけなのに: {}", json(&r)));
            } else {
                t.ok("noop");
            }
        }
    }

    let Some(a) = asserts(src) else {
        return;
    };

    // 2. 表明の本体に括弧を足す（同じ意味）
    if let Some((n, s, e, p)) = a.single.first() {
        let wrapped = replace_inner(src, *s, *e, &format!("(\n{p}\n)"));
        let r = diff(src, &wrapped);
        if !r.ok {
            // `check inductive` など、表明の形を決めているコマンドがあると、書き換えは使えない
            t.skip("paren");
        } else if r.items.is_empty() {
            t.ok("paren");
        } else if is_unclassified_limit(&r) {
            t.limited("paren");
        } else if class_of(&r, "assert", n) == Some("same_in_scope")
            && r.items.len() == 1
            && !needs_approval(&r)
        {
            t.ok("paren");
        } else {
            t.fail(name, "paren", json(&r));
        }
    }

    // 3・4. 表明を強める・弱める
    if let Some((n, s, e, p)) = a.single.first() {
        let other = a.single.get(1).map(|x| x.3.clone());
        let mut variants: Vec<(&'static str, String, bool)> = vec![
            ("and-false", format!("(\n{p}\n) and (some none)"), true),
            ("or-true", format!("(\n{p}\n) or (no none)"), false),
        ];
        if let Some(q) = &other {
            variants.push(("and-other", format!("(\n{p}\n) and (\n{q}\n)"), true));
            variants.push(("or-other", format!("(\n{p}\n) or (\n{q}\n)"), false));
        }
        for (rel, inner, stronger) in variants {
            let after = replace_inner(src, *s, *e, &inner);
            let fwd = diff(src, &after);
            if !fwd.ok {
                t.skip(rel);
                continue;
            }
            if is_unclassified_limit(&fwd) {
                t.limited(rel);
                continue;
            }
            let Some(c) = class_of(&fwd, "assert", n) else {
                t.fail(name, rel, format!("変更が出ない: {}", json(&fwd)));
                continue;
            };
            let (good, expect) = if stronger {
                (
                    matches!(c, "stronger" | "same_in_scope"),
                    "stronger か same_in_scope",
                )
            } else {
                (
                    matches!(c, "weaker" | "same_in_scope"),
                    "weaker か same_in_scope",
                )
            };
            if !good {
                t.fail(name, rel, format!("{c}（{expect} のはず）: {}", json(&fwd)));
                continue;
            }
            // weaker なら要承認、それ以外は承認なし
            let want_approval = c == "weaker";
            if needs_approval(&fwd) != want_approval {
                t.fail(
                    name,
                    rel,
                    format!("要承認の判定が分類 {c} と合わない: {}", json(&fwd)),
                );
                continue;
            }
            t.ok(rel);
            *t.classes.entry(format!("{rel}={c}")).or_default() += 1;
            // 4. 逆向き
            let bwd = diff(&after, src);
            if is_unclassified_limit(&bwd) {
                t.limited("symmetry");
                continue;
            }
            match class_of(&bwd, "assert", n) {
                Some(cb) if cb == flip(c) => t.ok("symmetry"),
                other => t.fail(
                    name,
                    "symmetry",
                    format!(
                        "{rel}: 順向き {c}・逆向き {other:?}\n{}\n{}",
                        json(&fwd),
                        json(&bwd)
                    ),
                ),
            }
            // 7. 決定性（分類つき）
            if rel == "and-false" && json(&fwd) != json(&diff(src, &after)) {
                t.fail(name, "determinism", "分類つきの JSON が違う".into());
            }
        }
    }

    // 5. 表明を消す・足す
    if let Some((n, _, _, _)) = a.single.first()
        && let Some(removed) = remove_assert(src, n)
    {
        let r = diff(src, &removed);
        if r.ok {
            let it = r.items.iter().find(|i| i.kind == "assert" && i.name == *n);
            let good = it.is_some_and(|i| {
                i.change == "removed" && i.risk.as_deref() == Some("assertion_removed")
            }) && needs_approval(&r)
                && r.items.len() == 1;
            if good {
                t.ok("assert-removed");
            } else {
                t.fail(name, "assert-removed", json(&r));
            }
            let r = diff(&removed, src);
            let it = r.items.iter().find(|i| i.kind == "assert" && i.name == *n);
            let good = it.is_some_and(|i| i.change == "added" && i.risk.is_none())
                && !needs_approval(&r)
                && r.items.len() == 1;
            if good {
                t.ok("assert-added");
            } else {
                t.fail(name, "assert-added", json(&r));
            }
        } else {
            t.skip("assert-removed");
        }
    }
}

/// 表明 `n` と、それを `check` するコマンドを消す。
fn remove_assert(src: &str, n: &str) -> Option<String> {
    let s = load_side("x", src).ok()?;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for d in s.parsed.file.decls.iter().filter(|d| !d.imported) {
        match &d.kind {
            DeclKind::Assert { name, .. } if name.text == n => {
                spans.push((d.span.start, d.span.end))
            }
            DeclKind::Check(c) => {
                if let CheckTarget::Name(id) = &c.target
                    && id.text == n
                {
                    spans.push((d.span.start, d.span.end));
                }
            }
            _ => {}
        }
    }
    if spans.is_empty() {
        return None;
    }
    spans.sort();
    let mut out = String::new();
    let mut at = 0;
    for (a, b) in spans {
        if a < at {
            return None;
        }
        out.push_str(&src[at..a]);
        out.push(' ');
        at = b;
    }
    out.push_str(&src[at..]);
    load_side("x", &out).ok()?;
    Some(out)
}

/// 仮定（invariant・init・fair）の追加・削除。時相の仕様だけ init・fair を試す。
fn check_assumptions(name: &str, src: &str, t: &mut Tally) {
    // invariant を末尾に足す
    let added = format!("{src}\ninvariant {{ no none }}\n");
    if load_side("x", &added).is_ok() {
        let r = diff(src, &added);
        let good = r.ok
            && r.items.len() == 1
            && r.items[0].kind == "invariant"
            && r.items[0].change == "added"
            && r.items[0].risk.as_deref() == Some("assumption_added")
            && needs_approval(&r);
        if good {
            t.ok("invariant-added");
        } else {
            t.fail(name, "invariant-added", json(&r));
        }
        // 逆向き（消す）は、承認が要らない
        let r = diff(&added, src);
        if r.ok
            && r.items.len() == 1
            && r.items[0].change == "removed"
            && r.items[0].risk.is_none()
            && !needs_approval(&r)
        {
            t.ok("invariant-removed");
        } else {
            t.fail(name, "invariant-removed", json(&r));
        }
    }
    // init を末尾に足す
    let added = format!("{src}\ninit {{ no none }}\n");
    if load_side("x", &added).is_ok() {
        let r = diff(src, &added);
        let good = r.ok
            && r.items.len() == 1
            && r.items[0].kind == "init"
            && r.items[0].change == "added"
            && r.items[0].risk.as_deref() == Some("assumption_added")
            && needs_approval(&r);
        if good {
            t.ok("init-added");
        } else {
            t.fail(name, "init-added", json(&r));
        }
    }

    // fair
    let Ok(s) = load_side("x", src) else {
        return;
    };
    let mut tried = 0;
    for d in s.parsed.file.decls.iter().filter(|d| !d.imported) {
        let DeclKind::Action(ad) = &d.kind else {
            continue;
        };
        if let Some(f) = &ad.fair {
            // 公平な操作: 外すと承認なし、強めると assumption_strengthened（弱い公平性のとき）
            let a = f.span;
            let without = format!("{}{}", &src[..a.start], &src[a.end..]);
            if load_side("x", &without).is_ok() {
                let r = diff(src, &without);
                let it = r.items.iter().find(|i| i.kind == "fair");
                if r.ok
                    && it.is_some_and(|i| {
                        i.name == ad.name.text && i.change == "removed" && i.risk.is_none()
                    })
                    && !needs_approval(&r)
                {
                    t.ok("fair-removed");
                } else {
                    t.fail(name, "fair-removed", json(&r));
                }
                let r = diff(&without, src);
                let it = r.items.iter().find(|i| i.kind == "fair");
                if r.ok
                    && it.is_some_and(|i| {
                        i.change == "added" && i.risk.as_deref() == Some("assumption_added")
                    })
                    && needs_approval(&r)
                {
                    t.ok("fair-added");
                } else {
                    t.fail(name, "fair-added", json(&r));
                }
            }
            if !f.strong {
                let strong = format!("{}strong {}", &src[..a.start], &src[a.start..]);
                if load_side("x", &strong).is_ok() {
                    let r = diff(src, &strong);
                    let it = r.items.iter().find(|i| i.kind == "fair");
                    if r.ok
                        && it.is_some_and(|i| {
                            i.change == "changed"
                                && i.classification.as_deref() == Some("stronger")
                                && i.risk.as_deref() == Some("assumption_strengthened")
                        })
                        && needs_approval(&r)
                    {
                        t.ok("fair-strengthened");
                    } else {
                        t.fail(name, "fair-strengthened", json(&r));
                    }
                    let r = diff(&strong, src);
                    let it = r.items.iter().find(|i| i.kind == "fair");
                    if r.ok
                        && it.is_some_and(|i| {
                            i.classification.as_deref() == Some("weaker") && i.risk.is_none()
                        })
                        && !needs_approval(&r)
                    {
                        t.ok("fair-weakened");
                    } else {
                        t.fail(name, "fair-weakened", json(&r));
                    }
                }
            }
            return;
        }
        // 公平でない操作に fair を付ける（型検査が断る操作は飛ばす）
        let fair = format!("{}fair {}", &src[..d.span.start], &src[d.span.start..]);
        tried += 1;
        if load_side("x", &fair).is_ok() {
            let r = diff(src, &fair);
            let it = r.items.iter().find(|i| i.kind == "fair");
            if r.ok
                && r.items.len() == 1
                && it.is_some_and(|i| {
                    i.name == ad.name.text
                        && i.change == "added"
                        && i.risk.as_deref() == Some("assumption_added")
                })
                && needs_approval(&r)
            {
                t.ok("fair-added");
            } else {
                t.fail(name, "fair-added", json(&r));
            }
            let r = diff(&fair, src);
            if r.ok && r.items.len() == 1 && r.items[0].risk.is_none() && !needs_approval(&r) {
                t.ok("fair-removed");
            } else {
                t.fail(name, "fair-removed", json(&r));
            }
            return;
        }
        if tried >= 3 {
            return;
        }
    }
}

// ---- 本体 ----

fn run_all(specs: Vec<(String, String)>) -> Tally {
    let next = AtomicUsize::new(0);
    let total = Mutex::new(Tally::default());
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    std::thread::scope(|sc| {
        for _ in 0..workers {
            sc.spawn(|| {
                // 大きな仕様の解析・翻訳で深くなるので、スタックを広げた別スレッドで回す
                let h = std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn_scoped(sc, || {
                        loop {
                            let i = next.fetch_add(1, Ordering::SeqCst);
                            let Some((name, src)) = specs.get(i) else {
                                break;
                            };
                            let mut t = Tally::default();
                            check_spec(name, src, &mut t);
                            check_assumptions(name, src, &mut t);
                            let mut g = total.lock().unwrap_or_else(|e| e.into_inner());
                            for (k, v) in t.checks {
                                *g.checks.entry(k).or_default() += v;
                            }
                            for (k, v) in t.skipped {
                                *g.skipped.entry(k).or_default() += v;
                            }
                            for (k, v) in t.limited {
                                *g.limited.entry(k).or_default() += v;
                            }
                            for (k, v) in t.classes {
                                *g.classes.entry(k).or_default() += v;
                            }
                            g.failures.extend(t.failures);
                        }
                    })
                    .unwrap();
                h.join().unwrap();
            });
        }
    });
    total.into_inner().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn diff_metamorphic() {
    let t0 = std::time::Instant::now();
    let specs = corpus();
    let n = specs.len();
    assert!(n >= 20, "題材が少なすぎる: {n}");
    let t = run_all(specs);
    eprintln!(
        "diff メタモルフィック: 仕様 {n} 件、{:.1} 秒\n  成り立った関係: {:?}\n  飛ばした: {:?}\n  分類できず比べなかった: {:?}\n  分類の内訳: {:?}",
        t0.elapsed().as_secs_f64(),
        t.checks,
        t.skipped,
        t.limited,
        t.classes
    );
    if !t.failures.is_empty() {
        let shown = t.failures.iter().take(12).cloned().collect::<Vec<_>>();
        panic!(
            "{} 件の食い違い（先頭 12 件）:\n{}",
            t.failures.len(),
            shown.join("\n")
        );
    }
    for rel in [
        "same",
        "noise",
        "and-false",
        "or-true",
        "assert-removed",
        "invariant-added",
    ] {
        assert!(
            t.checks.get(rel).copied().unwrap_or(0) >= 3,
            "関係 {rel} を確かめた件数が少なすぎる: {:?}",
            t.checks
        );
    }
}

/// 名前のない invariant は、宣言が同じもの同士を対応づける（並べ替え・途中への追加で番号がずれても、承認を求めない）。
#[test]
fn unnamed_invariants_pair_by_content() {
    let base = "sig A { x: set A }\ninvariant { some A }\ninvariant { no A.x }\n";
    let swapped = "sig A { x: set A }\ninvariant { no A.x }\ninvariant { some A }\n";
    let r = diff(base, swapped);
    assert!(
        r.ok && r.items.is_empty() && !needs_approval(&r),
        "{}",
        json(&r)
    );
    let front =
        "sig A { x: set A }\ninvariant { no none }\ninvariant { some A }\ninvariant { no A.x }\n";
    let r = diff(base, front);
    assert_eq!(r.items.len(), 1, "{}", json(&r));
    assert_eq!(r.items[0].change, "added");
    assert_eq!(r.items[0].risk.as_deref(), Some("assumption_added"));
    // 本当に変わったものは、これまでどおり見つかる
    let changed = "sig A { x: set A }\ninvariant { some A }\ninvariant { lone A.x }\n";
    let r = diff(base, changed);
    assert_eq!(r.items.len(), 1, "{}", json(&r));
    assert_eq!(r.items[0].name, "invariant#2");
    assert_eq!(r.items[0].change, "changed");
}
