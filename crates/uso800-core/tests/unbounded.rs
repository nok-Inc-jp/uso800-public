//! 無界の検査（`unbounded steps`、k-帰納法。Round 17）。
//!
//! 1. `tests/unbounded/*.uso` の先頭の `// expect: a, b, c` は、コマンドを並べた順の結果。
//!    - `holds:K` … どの長さのトレースでも成り立つ（k = K で決着）
//!    - `violated:K` … 反例（状態 K 個のいちばん短いトレース。評価器で検算する）
//!    - `undecided` … k の上限まで決着せず（`// max-k: 3=5` はコマンド 3 番の上限を 5 にする）
//!    - `unsupported` … 断られる
//!    - そのほか（`ok` `violation` など）は、有界のコマンドのステータス
//!      どのコマンドも、対称性の除去が有効でも無効でも同じ答え（k も同じ）になる。
//! 2. 突き合わせ: 種を固定した乱数の小さな仕様で、無界の検査の答えが、状態の数を超える長さの有界の検査（ラッソ）と
//!    一致する（成り立つ/破れる、破れるなら最短の反例の長さも）。

mod common;

use uso800_core::model::Model;
use uso800_core::result::{Status, build_result, status_of_meta};
use uso800_core::run::{Outcome, OutcomeKind, UnboundedVerdict, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn directive<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("// {key}:");
    src.lines()
        .take_while(|l| l.starts_with("//"))
        .find_map(|l| l.strip_prefix(prefix.as_str()))
        .map(str::trim)
}

fn with_symmetry(model: &Model, on: bool) -> Model {
    let mut m = model.clone();
    m.options.symmetry = on;
    m
}

/// コマンドを解いた結果を、`expect` の書き方の文字列にする。
fn describe(model: &Model, i: usize, max_k: Option<usize>) -> (String, Outcome) {
    let mut p = prepare_command(model, i).unwrap();
    if let Some(k) = max_k {
        p.set_unbounded_max_k(k);
    }
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let text = match (&o.unbounded, &o.kind) {
        (Some(u), OutcomeKind::Unsat) => match u.verdict {
            UnboundedVerdict::Holds { k } => format!("holds:{k}"),
            v => panic!("Unsat なのに {v:?}"),
        },
        (Some(u), OutcomeKind::Sat(s)) => {
            let t = s.trace.as_deref().expect("反例はトレース");
            let UnboundedVerdict::Violated { k } = u.verdict else {
                panic!("Sat なのに {:?}", u.verdict)
            };
            assert_eq!(t.states.len(), k, "反例の長さが k と違う");
            assert_eq!(t.loop_to, k - 1, "最後の状態が自分に戻るはず");
            // 評価器だけで検算（構造・不変条件・init・遷移・性質の否定）
            let v = p.verify_trace(Some(t), &[]).unwrap();
            assert!(v.ok, "反例が検算に通りません: {}", v.reason);
            format!("violated:{k}")
        }
        (Some(u), OutcomeKind::ResourceLimit(_)) => {
            assert_eq!(u.verdict, UnboundedVerdict::Undecided);
            "undecided".to_string()
        }
        (None, OutcomeKind::Unsupported(_)) => "unsupported".to_string(),
        (None, _) => status_of_meta(&p.meta, &o.kind).as_str().to_string(),
        (Some(_), k) => panic!("想定外の結果 {k:?}"),
    };
    (text, o)
}

fn max_ks(src: &str) -> Vec<(usize, usize)> {
    directive(src, "max-k")
        .map(|l| {
            l.split(',')
                .map(|p| {
                    let (i, k) = p.trim().split_once('=').unwrap();
                    (i.trim().parse().unwrap(), k.trim().parse().unwrap())
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn unbounded_specs_match_their_expectations() {
    let dir = format!("{}/tests/unbounded", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    assert!(files.len() >= 8, "仕様が少なすぎます");
    let mut failures = Vec::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let model = load(&name, &src);
        let want: Vec<String> = directive(&src, "expect")
            .unwrap_or_else(|| panic!("{name}: expect がありません"))
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        assert_eq!(want.len(), model.commands.len(), "{name}: コマンドの数");
        let mks = max_ks(&src);
        for (i, w) in want.iter().enumerate() {
            let mk = mks.iter().find(|(c, _)| *c == i).map(|(_, k)| *k);
            for sym in [true, false] {
                let m = with_symmetry(&model, sym);
                let (got, o) = describe(&m, i, mk);
                if &got != w {
                    failures.push(format!(
                        "{name} コマンド {i}（対称性の除去 {sym}）: 期待 {w}、結果 {got}"
                    ));
                }
                // 自己検査の失敗（内部エラー）は決して起きない
                assert!(!matches!(o.kind, OutcomeKind::Internal(_)), "{name}#{i}");
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// 結果 JSON: 無界の検査は、有界の結果と区別できる形で書く。
#[test]
fn json_distinguishes_unbounded_from_bounded() {
    let dir = format!("{}/tests/unbounded", env!("CARGO_MANIFEST_DIR"));
    let name = "cycle8.uso";
    let src = std::fs::read_to_string(format!("{dir}/{name}")).unwrap();
    let model = load(name, &src);
    let json = |i: usize, max_k: Option<usize>| {
        let mut p = prepare_command(&model, i).unwrap();
        if let Some(k) = max_k {
            p.set_unbounded_max_k(k);
        }
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        let r = build_result(
            &p,
            &o,
            &uso800_core::result::SourceInfo {
                file: name,
                text: &src,
            },
            "batsat",
            uso800_core::result::Timing::default(),
        );
        serde_json::to_value(r).unwrap()
    };
    // 成り立つ
    let v = json(0, None);
    assert_eq!(v["status"], "ok");
    assert_eq!(v["bounds"]["steps"], serde_json::Value::Null);
    assert_eq!(v["bounds"]["steps_unbounded"], true);
    assert_eq!(v["bounds"]["complete"], false, "原子のスコープは有限のまま");
    assert_eq!(v["result"]["unbounded"]["verdict"], "holds");
    assert_eq!(v["result"]["unbounded"]["k"], 6);
    assert_eq!(v["result"]["unbounded"]["method"], "k-induction");
    assert_eq!(v["result"]["unbounded"]["max_k"], 64);
    // 反例
    let v = json(1, None);
    assert_eq!(v["status"], "violation");
    assert_eq!(v["result"]["unbounded"]["verdict"], "violated");
    assert_eq!(v["result"]["unbounded"]["k"], 4);
    assert_eq!(v["result"]["trace"]["states"].as_array().unwrap().len(), 4);
    assert_eq!(v["result"]["trace"]["loop_to"], 3);
    // k の上限に届かない（max_k = 3 では k = 6 に届かない）
    let v = json(0, Some(3));
    assert_eq!(v["status"], "resource_limit");
    assert_eq!(v["result"]["unbounded"]["verdict"], "undecided");
    assert_eq!(v["result"]["unbounded"]["k"], serde_json::Value::Null);
    assert_eq!(v["result"]["unbounded"]["max_k"], 3);
    assert_eq!(v["diagnostics"][0]["code"], "E0901");
    // 有界の検査（普通の check）には steps_unbounded も unbounded もない
    let src2 = std::fs::read_to_string(format!("{dir}/mutex.uso")).unwrap();
    let model2 = load("mutex.uso", &src2);
    let r = common::json_of(&model2, "mutex.uso", &src2, 1);
    assert_eq!(r["bounds"]["steps"], 12);
    assert!(r["bounds"].get("steps_unbounded").is_none());
    assert!(r["result"].is_null() || r["result"].get("unbounded").is_none());
    assert_eq!(r["status"], Status::Ok.as_str());
}

/// 前提だけで矛盾している仕様の `holds` は、空振りだと分かるように警告（E0331）と `vacuous` の印を付ける。
#[test]
fn vacuous_holds_is_flagged() {
    let dir = format!("{}/tests/unbounded", env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(format!("{dir}/vacuous.uso")).unwrap();
    let model = load("vacuous.uso", &src);
    let v = common::json_of(&model, "vacuous.uso", &src, 0);
    assert_eq!(v["status"], "ok");
    assert_eq!(v["result"]["unbounded"]["verdict"], "holds");
    assert_eq!(v["result"]["unbounded"]["vacuous"], true);
    assert_eq!(v["diagnostics"][0]["code"], "E0331");
    // 普通の仕様には印も警告もない
    let src = std::fs::read_to_string(format!("{dir}/cycle8.uso")).unwrap();
    let model = load("cycle8.uso", &src);
    let v = common::json_of(&model, "cycle8.uso", &src, 0);
    assert!(v["result"]["unbounded"].get("vacuous").is_none());
    assert!(v["diagnostics"].as_array().unwrap().is_empty());
}

/// 長いトレースでしか破れない性質: 有界の検査は steps の短さで見逃し、無界の検査は見つける。
#[test]
fn unbounded_finds_what_short_steps_miss() {
    let dir = format!("{}/tests/unbounded", env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(format!("{dir}/counter.uso")).unwrap();
    let model = load("counter.uso", &src);
    let (bounded, _) = describe(&model, 0, None);
    let (unbounded, _) = describe(&model, 1, None);
    let (exact, _) = describe(&model, 2, None);
    assert_eq!(bounded, "ok", "10 steps では見逃す");
    assert_eq!(unbounded, "violated:16");
    assert_eq!(exact, "violation", "16 steps なら有界でも見つかる");
}

// ---- 突き合わせ（乱数の小さな仕様） ----

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.below(den) < num
    }
}

/// 状態の式（旗 `a`〜 の有無を `some S.x` で見る）。
fn gen_formula(rng: &mut Rng, flags: &[&str], depth: usize) -> String {
    if depth == 0 || rng.chance(1, 4) {
        let f = flags[rng.below(flags.len())];
        return if rng.chance(1, 2) {
            format!("some S.{f}")
        } else {
            format!("no S.{f}")
        };
    }
    let a = gen_formula(rng, flags, depth - 1);
    let b = gen_formula(rng, flags, depth - 1);
    match rng.below(5) {
        0 => format!("({a} and {b})"),
        1 => format!("({a} or {b})"),
        2 => format!("({a} implies {b})"),
        3 => format!("({a} iff {b})"),
        _ => format!("not ({a})"),
    }
}

/// 旗の仕様: `n` 個の旗（`lone S` のフィールド）、ランダムな init・action・不変条件・性質。
fn gen_flag_spec(rng: &mut Rng, n: usize) -> String {
    let flags: Vec<&str> = ["a", "b", "c", "d"][..n].to_vec();
    let mut src = String::new();
    src.push_str("one sig S { ");
    src.push_str(
        &flags
            .iter()
            .map(|f| format!("var {f}: lone S"))
            .collect::<Vec<_>>()
            .join(", "),
    );
    src.push_str(" }\n");
    // init: すべての旗が決まった値（ときどき自由）
    let mut init = Vec::new();
    for f in &flags {
        match rng.below(3) {
            0 => init.push(format!("no S.{f}")),
            1 => init.push(format!("some S.{f}")),
            _ => {}
        }
    }
    if init.is_empty() {
        init.push("no S.a".to_string());
    }
    src.push_str(&format!("init {{ {} }}\n", init.join("  ")));
    if rng.chance(1, 3) {
        src.push_str(&format!(
            "invariant {{ {} }}\n",
            gen_formula(rng, &flags, 2)
        ));
    }
    // action: ガードと、いくつかの旗の次の値（式の値か、決まった値）
    let actions = 1 + rng.below(3);
    for i in 0..actions {
        let guard = gen_formula(rng, &flags, 2);
        let mut body = vec![guard];
        let touched = 1 + rng.below(n);
        let mut idx: Vec<usize> = (0..n).collect();
        for _ in 0..touched {
            let j = idx.remove(rng.below(idx.len()));
            let f = flags[j];
            let upd = match rng.below(3) {
                0 => format!("some s.{f}'"),
                1 => format!("no s.{f}'"),
                _ => format!("(some s.{f}') iff ({})", gen_formula(rng, &flags, 1)),
            };
            body.push(upd);
        }
        src.push_str(&format!("action act{i}[s: S] {{ {} }}\n", body.join("  ")));
    }
    src.push_str(&format!(
        "assert P {{ always ({}) }}\n",
        gen_formula(rng, &flags, 3)
    ));
    src.push_str("check P for 1 S, unbounded steps\n");
    // 状態の数は 2^n。ラッソは、状態の数 + 1 個の状態があれば、どの到達可能な状態も含められる
    src.push_str(&format!("check P for 1 S, {} steps\n", (1usize << n) + 1));
    src
}

/// 値 `v` を 2 進数にした旗の並び（`b0` が最下位）と一致する、という式。
fn counter_is(n: usize, v: usize) -> String {
    (0..n)
        .map(|i| {
            if (v >> i) & 1 == 1 {
                format!("some S.b{i}")
            } else {
                format!("no S.b{i}")
            }
        })
        .collect::<Vec<_>>()
        .join(" and ")
}

/// カウンタの仕様: `n` ビットの 2 進カウンタが 0 から 1 ずつ増え、値 `limit` で止まる（ガード）。
/// 性質は「値 `target` にならない」。`target > limit` なら成り立つ（長い道がないと破れない・
/// 帰納法の深さが `target - limit` ほど要る）、`target <= limit` なら `target` 回目の操作で破れる。
fn gen_counter_spec(rng: &mut Rng, n: usize) -> String {
    let max = 1usize << n;
    let limit = rng.below(max);
    let target = rng.below(max);
    let mut src = String::from("one sig S { ");
    src.push_str(
        &(0..n)
            .map(|i| format!("var b{i}: lone S"))
            .collect::<Vec<_>>()
            .join(", "),
    );
    src.push_str(" }\n");
    src.push_str(&format!("init {{ {} }}\n", counter_is(n, 0)));
    let mut body = vec![format!("not ({})", counter_is(n, limit))];
    for i in 0..n {
        let carry = if i == 0 {
            "(some S.b0 or no S.b0)".to_string()
        } else {
            (0..i)
                .map(|j| format!("some S.b{j}"))
                .collect::<Vec<_>>()
                .join(" and ")
        };
        body.push(format!(
            "(some s.b{i}') iff (not ((some S.b{i}) iff ({carry})))"
        ));
    }
    src.push_str(&format!("action inc[s: S] {{ {} }}\n", body.join("  ")));
    src.push_str(&format!(
        "assert P {{ always not ({}) }}\n",
        counter_is(n, target)
    ));
    src.push_str("check P for 1 S, unbounded steps\n");
    src.push_str(&format!("check P for 1 S, {} steps\n", max + 1));
    src
}

/// process の仕様: `p` 個の process が、3 つの状態の間を動く。対称性の除去が効く。
fn gen_proc_spec(rng: &mut Rng, p: usize) -> String {
    let st = ["X", "Y", "Z"];
    let mut src = String::from("enum St { X, Y, Z }\nsig P { var st: one St }\n");
    src.push_str(&format!(
        "init {{ all p: P | p.st = {} }}\n",
        st[rng.below(2)]
    ));
    let globals = [
        "no q: P | q.st = Z",
        "some q: P | q.st = X",
        "lone q: P | q.st = Y",
        "all q: P | q.st != Y",
    ];
    for i in 0..(1 + rng.below(4)) {
        let from = st[rng.below(3)];
        let to = st[rng.below(3)];
        let mut body = format!("p.st = {from}  p.st' = {to}");
        if rng.chance(2, 3) {
            body.push_str(&format!("  {}", globals[rng.below(globals.len())]));
        }
        src.push_str(&format!("action mv{i}[p: P] {{ {body} }}\n"));
    }
    let props = [
        "lone p: P | p.st = Z",
        "all p: P | p.st != Z",
        "lone p: P | p.st = Y",
        "(some p: P | p.st = Y) implies (no q: P | q.st = Z)",
        "all p, q: P | (p.st = Z and q.st = Z) implies p = q",
        "some p: P | p.st = X",
        "(some p: P | p.st = Z) implies (some q: P | q.st = X)",
    ];
    src.push_str(&format!(
        "assert P {{ always ({}) }}\n",
        props[rng.below(props.len())]
    ));
    src.push_str(&format!("check P for {p} P, unbounded steps\n"));
    // 状態の数は 3^p。ラッソは、状態の数 + 1 個の状態があれば、どの到達可能な状態も含められる
    src.push_str(&format!(
        "check P for {p} P, {} steps\n",
        3usize.pow(p as u32) + 1
    ));
    src
}

/// 無界の検査と、十分長い有界の検査の答えが一致する。
fn cross_check(name: &str, src: &str, stats: &mut (usize, usize, usize, Vec<usize>)) {
    let loaded = typeck::load(name, src);
    assert!(
        !loaded.has_errors(),
        "{name}: {:?}\n{src}",
        loaded.diagnostics
    );
    let model = loaded.model.unwrap();
    for sym in [true, false] {
        let m = with_symmetry(&model, sym);
        let (u, uo) = describe(&m, 0, Some(200));
        let (b, bo) = describe(&m, 1, None);
        match (u.as_str(), b.as_str()) {
            (s, "ok") if s.starts_with("holds:") => {
                stats.0 += 1;
                if sym {
                    stats.3.push(s["holds:".len()..].parse().unwrap());
                }
            }
            (s, "violation") if s.starts_with("violated:") => {
                // 最短の反例の長さも一致する（有界の検査も、短い長さから探し直して最短を出す）
                let OutcomeKind::Sat(bs) = &bo.kind else {
                    panic!("{name}")
                };
                let blen = bs.trace.as_ref().unwrap().states.len();
                assert_eq!(
                    s,
                    format!("violated:{blen}"),
                    "{name}（対称性の除去 {sym}）: 反例の長さが違う\n{src}"
                );
                stats.1 += 1;
                if sym {
                    stats.3.push(blen);
                }
            }
            _ => panic!("{name}（対称性の除去 {sym}）: 無界 {u}、有界 {b}\n{src}"),
        }
        let _ = uo;
    }
    stats.2 += 1;
}

#[test]
fn unbounded_agrees_with_long_bounded_checks_on_random_flag_specs() {
    let mut rng = Rng(0x00C0_FFEE_1234_5678);
    let mut stats = (0, 0, 0, Vec::new());
    for i in 0..160 {
        let n = 2 + rng.below(3); // 2〜4 個の旗
        let src = gen_flag_spec(&mut rng, n);
        cross_check(&format!("flags{i}"), &src, &mut stats);
    }
    // 成り立つ・破れるの両方が十分に現れる
    assert!(stats.0 >= 20, "成り立つ仕様が少なすぎる: {stats:?}");
    assert!(stats.1 >= 20, "破れる仕様が少なすぎる: {stats:?}");
    eprintln!(
        "旗の仕様: 成り立つ {} 、破れる {} 、合計 {}（比べた k の最大 {:?}）",
        stats.0,
        stats.1,
        stats.2,
        stats.3.iter().max()
    );
}

#[test]
fn unbounded_agrees_with_long_bounded_checks_on_random_counter_specs() {
    let mut rng = Rng(0x1357_9BDF_2468_ACE0);
    let mut stats = (0, 0, 0, Vec::new());
    for i in 0..60 {
        let n = 2 + rng.below(3); // 2〜4 ビット
        let src = gen_counter_spec(&mut rng, n);
        cross_check(&format!("counter{i}"), &src, &mut stats);
    }
    assert!(stats.0 >= 20, "成り立つ仕様が少なすぎる: {stats:?}");
    assert!(stats.1 >= 20, "破れる仕様が少なすぎる: {stats:?}");
    // 長いトレースが要る仕様（反例の長さ・決着した k が 6 を超える）が含まれる
    assert!(
        stats.3.iter().any(|&k| k >= 8),
        "k がどれも小さすぎる: {:?}",
        stats.3
    );
    eprintln!(
        "カウンタの仕様: 成り立つ {} 、破れる {} 、合計 {}（比べた k の最大 {:?}）",
        stats.0,
        stats.1,
        stats.2,
        stats.3.iter().max()
    );
}

#[test]
fn unbounded_agrees_with_long_bounded_checks_on_random_process_specs() {
    let mut rng = Rng(0x0BAD_5EED_CAFE_F00D);
    let mut stats = (0, 0, 0, Vec::new());
    for i in 0..120 {
        let p = 1 + rng.below(3); // 1〜3 個の process
        let src = gen_proc_spec(&mut rng, p);
        cross_check(&format!("procs{i}"), &src, &mut stats);
    }
    assert!(stats.0 >= 10, "成り立つ仕様が少なすぎる: {stats:?}");
    assert!(stats.1 >= 10, "破れる仕様が少なすぎる: {stats:?}");
    eprintln!(
        "process の仕様: 成り立つ {} 、破れる {} 、合計 {}（比べた k の最大 {:?}）",
        stats.0,
        stats.1,
        stats.2,
        stats.3.iter().max()
    );
}
