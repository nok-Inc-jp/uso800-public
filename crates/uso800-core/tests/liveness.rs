//! 無界の検査の活性（`unbounded steps` の `always eventually P`・`eventually P`・`eventually always P`・
//! `always (P implies eventually Q)`。Round 20、grammar 17.6）。
//!
//! 1. `tests/liveness/*.uso` の先頭の `// expect: a, b, c` は、コマンドを並べた順の結果。
//!    - `holds:K` … どの長さのトレースでも成り立つ（k = K で決着）
//!    - `violated:K` … 反例（状態 K 個のいちばん短い輪つきのトレース。評価器で検算する。公平性があれば公平なことも）
//!    - `undecided` … k の上限まで決着せず（`// max-k: 3=5` はコマンド 3 番の上限を 5 にする）
//!    - `unsupported` … 断られる
//!    - そのほか（`ok` `violation` など）は、有界のコマンドのステータス
//!      どのコマンドも、対称性の除去が有効でも無効でも同じ答え（k も同じ）になる。
//! 2. 突き合わせ: 種を固定した乱数の小さな仕様（公平性あり・なし）で、無界の検査の答えが、十分長い有界の検査（ラッソ）と
//!    一致する。十分長いとは、拡張した状態（旗の値・監視のビット）の数の（公平性の証拠の数 + 2）倍。
//! 3. 結果 JSON（`method`・`k`）、公平性の警告（E0423 は安全性だけ）、k の上限。

mod common;

use uso800_core::model::Model;
use uso800_core::result::status_of_meta;
use uso800_core::run::{
    Outcome, OutcomeKind, UnboundedLiveness, UnboundedMethod, UnboundedVerdict, prepare_command,
};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}\n{src}", l.diagnostics);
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
    describe_with(model, i, max_k, UnboundedLiveness::RecurrenceDiameter)
}

fn describe_with(
    model: &Model,
    i: usize,
    max_k: Option<usize>,
    liveness: UnboundedLiveness,
) -> (String, Outcome) {
    let mut p = prepare_command(model, i).unwrap();
    if let Some(k) = max_k {
        p.set_unbounded_max_k(k);
    }
    p.set_unbounded_liveness(liveness);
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
            // 評価器だけで検算（構造・不変条件・init・遷移・性質の否定、公平性）
            let v = p.verify_trace(Some(t), &[]).unwrap();
            assert!(v.ok, "反例が検算に通りません: {}", v.reason);
            let fair = model.options.fairness && model.actions.iter().any(|a| a.fair.is_some());
            assert_eq!(p.fairness_assumed(), fair, "公平性を仮定したかどうか");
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

fn dir() -> String {
    format!("{}/tests/liveness", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn liveness_specs_match_their_expectations() {
    let mut files: Vec<_> = std::fs::read_dir(dir())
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
                assert!(!matches!(o.kind, OutcomeKind::Internal(_)), "{name}#{i}");
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// 結果 JSON: 活性の無界の検査は、方式（`recurrence-diameter`）と決着した k を書き、公平性の仮定も出す。
#[test]
fn json_names_the_method_and_the_fairness() {
    let name = "counter_stop.uso";
    let src = std::fs::read_to_string(format!("{}/{name}", dir())).unwrap();
    let model = load(name, &src);
    // 成り立つ（公平な inc の下で、いつか 12 になる）
    let v = common::json_of(&model, name, &src, 0);
    assert_eq!(v["status"], "ok");
    assert_eq!(v["bounds"]["steps"], serde_json::Value::Null);
    assert_eq!(v["bounds"]["steps_unbounded"], true);
    assert_eq!(v["bounds"]["complete"], false, "原子のスコープは有限のまま");
    assert_eq!(v["bounds"]["fairness"][0]["action"], "inc");
    assert_eq!(v["bounds"]["fairness"][0]["kind"], "weak");
    assert_eq!(v["result"]["unbounded"]["method"], "recurrence-diameter");
    assert_eq!(v["result"]["unbounded"]["verdict"], "holds");
    assert_eq!(v["result"]["unbounded"]["k"], 13);
    assert_eq!(v["result"]["unbounded"]["max_k"], 64);
    // 安全性ではないので、公平性を使わない警告（E0423）は付かない
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["code"] != "E0423"),
        "{v}"
    );
    // 反例（0 に戻らない: 輪つきのトレース）
    let v = common::json_of(&model, name, &src, 1);
    assert_eq!(v["status"], "violation");
    assert_eq!(v["result"]["unbounded"]["method"], "recurrence-diameter");
    assert_eq!(v["result"]["unbounded"]["verdict"], "violated");
    assert_eq!(v["result"]["unbounded"]["k"], 13);
    assert_eq!(v["result"]["trace"]["states"].as_array().unwrap().len(), 13);
    assert_eq!(v["result"]["trace"]["loop_to"], 12, "12 で止まり続ける");
    assert_eq!(v["bounds"]["fairness"][0]["action"], "inc");
    // 有界の検査は 12 steps では見逃し、13 steps で見つかる（長いトレースでしか破れない）
    assert_eq!(common::json_of(&model, name, &src, 2)["status"], "ok");
    assert_eq!(
        common::json_of(&model, name, &src, 3)["status"],
        "violation"
    );
    // k の上限に届かないと「決着せず」（反例がないことは、その長さまでしか言えない）
    let mut p = prepare_command(&model, 0).unwrap();
    p.set_unbounded_max_k(5);
    // 既定は auto（Round 45）。再帰の直径だけの結果を見る
    p.set_unbounded_liveness(UnboundedLiveness::RecurrenceDiameter);
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let r = uso800_core::result::build_result(
        &p,
        &o,
        &uso800_core::result::SourceInfo {
            file: name,
            text: &src,
        },
        "batsat",
        uso800_core::result::Timing::default(),
    );
    let v = serde_json::to_value(r).unwrap();
    assert_eq!(v["status"], "resource_limit");
    assert_eq!(v["result"]["unbounded"]["verdict"], "undecided");
    assert_eq!(v["result"]["unbounded"]["method"], "recurrence-diameter");
    assert_eq!(v["result"]["unbounded"]["max_k"], 5);
    assert_eq!(v["diagnostics"][0]["code"], "E0901");
}

/// 安全性の方式は k-帰納法のまま（`method` で区別でき、公平性を使わない警告も付く）。
#[test]
fn safety_keeps_k_induction() {
    let name = "safety_with_fair.uso";
    let src = std::fs::read_to_string(format!("{}/{name}", dir())).unwrap();
    let model = load(name, &src);
    let v = common::json_of(&model, name, &src, 0);
    assert_eq!(v["status"], "ok");
    assert_eq!(v["result"]["unbounded"]["method"], "k-induction");
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0423"),
        "{v}"
    );
    assert!(v["bounds"].get("fairness").is_none());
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
    if depth == 0 || rng.chance(1, 3) {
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

/// 公平性の付け方。`fair_p` は「公平にする」確率の分子（分母は 4）。
fn fair_prefix(rng: &mut Rng, fair_p: usize) -> (&'static str, usize) {
    if !rng.chance(fair_p, 4) {
        return ("", 0);
    }
    match rng.below(4) {
        0 => ("fair ", 1),
        1 => ("strong fair ", 1),
        2 => ("fair any ", 1),
        _ => ("strong fair any ", 1),
    }
}

/// 活性の性質。
fn gen_live_prop(rng: &mut Rng, flags: &[&str]) -> String {
    let f = |rng: &mut Rng| gen_formula(rng, flags, 2);
    match rng.below(5) {
        0 => format!("always eventually ({})", f(rng)),
        1 => format!("eventually ({})", f(rng)),
        2 => format!("eventually always ({})", f(rng)),
        _ => {
            let (p, q) = (f(rng), f(rng));
            format!("always (({p}) implies eventually ({q}))")
        }
    }
}

/// 旗の仕様: `n` 個の旗、ランダムな init・action（公平性つき）・不変条件・活性の性質。
/// 返すのは、仕様の文章と、有界の検査が十分長くなる steps（拡張した状態の数の（公平性の証拠の数 + 2）倍）。
fn gen_flag_spec(rng: &mut Rng, n: usize, fair_p: usize) -> (String, usize) {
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
    if rng.chance(1, 4) {
        src.push_str(&format!(
            "invariant {{ {} }}\n",
            gen_formula(rng, &flags, 2)
        ));
    }
    let actions = 1 + rng.below(3);
    let mut stages = 0;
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
        let (fair, st) = fair_prefix(rng, fair_p);
        stages += st;
        src.push_str(&format!(
            "{fair}action act{i}[s: S] {{ {} }}\n",
            body.join("  ")
        ));
    }
    src.push_str(&format!("assert P {{ {} }}\n", gen_live_prop(rng, &flags)));
    src.push_str("check P for 1 S, unbounded steps\n");
    // 監視のビット（1 つ）で状態の数は 2 倍。公平性の証拠（弱い・強い・`eventually always` の `not P`）の数 + 2 倍の長さ
    // があれば、公平な反例があるなら、そのうちの 1 つは収まる
    let steps = ((1usize << n) * 2 * (stages + 3)).min(250);
    src.push_str(&format!("check P for 1 S, {steps} steps\n"));
    (src, steps)
}

/// 突き合わせの統計: （成り立つ, 破れる, 合計, 反例の長さ・k の並び）
type Stats = (usize, usize, usize, Vec<usize>);

/// 無界の検査と、十分長い有界の検査の答えが一致する。
fn cross_check(name: &str, src: &str, stats: &mut Stats) {
    let model = load(name, src);
    for sym in [true, false] {
        let m = with_symmetry(&model, sym);
        let (u, _) = describe(&m, 0, Some(400));
        let (b, bo) = describe(&m, 1, None);
        match (u.as_str(), b.as_str()) {
            (s, "ok") if s.starts_with("holds:") => {
                stats.0 += 1;
                if sym {
                    stats.3.push(s["holds:".len()..].parse().unwrap());
                }
            }
            (s, "violation") if s.starts_with("violated:") => {
                // 最短の反例の長さも一致する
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
    }
    stats.2 += 1;
}

fn report(label: &str, stats: &Stats) {
    eprintln!(
        "{label}: 成り立つ {} 、破れる {} 、合計 {}（比べた k の最大 {:?}）",
        stats.0,
        stats.1,
        stats.2,
        stats.3.iter().max()
    );
}

#[test]
fn liveness_agrees_with_long_bounded_checks_on_random_flag_specs_with_fairness() {
    let mut rng = Rng(0x00C0_FFEE_1234_5678);
    let mut stats: Stats = (0, 0, 0, Vec::new());
    for i in 0..90 {
        let n = 2 + rng.below(2); // 2〜3 個の旗
        let (src, _) = gen_flag_spec(&mut rng, n, 3); // 公平性が多い（成り立つ仕様が増える）
        cross_check(&format!("fair{i}"), &src, &mut stats);
    }
    assert!(stats.0 >= 15, "成り立つ仕様が少なすぎる: {stats:?}");
    assert!(stats.1 >= 15, "破れる仕様が少なすぎる: {stats:?}");
    report("公平性あり・旗の仕様", &stats);
}

#[test]
fn liveness_agrees_with_long_bounded_checks_on_random_flag_specs_without_fairness() {
    let mut rng = Rng(0x1357_9BDF_2468_ACE0);
    let mut stats: Stats = (0, 0, 0, Vec::new());
    for i in 0..90 {
        let n = 2 + rng.below(3); // 2〜4 個の旗
        let (src, _) = gen_flag_spec(&mut rng, n, 0); // 公平性なし
        cross_check(&format!("plain{i}"), &src, &mut stats);
    }
    assert!(stats.0 >= 15, "成り立つ仕様が少なすぎる: {stats:?}");
    assert!(stats.1 >= 15, "破れる仕様が少なすぎる: {stats:?}");
    report("公平性なし・旗の仕様", &stats);
}

/// `option fairness = off` では、公平性の注釈があっても無視する（有界の検査と同じ）。
#[test]
fn liveness_ignores_fairness_when_it_is_off() {
    let mut rng = Rng(0x0BAD_5EED_CAFE_F00D);
    let mut stats: Stats = (0, 0, 0, Vec::new());
    for i in 0..40 {
        let n = 2 + rng.below(2);
        let (src, _) = gen_flag_spec(&mut rng, n, 3);
        let src = format!("option fairness = off\n{src}");
        cross_check(&format!("off{i}"), &src, &mut stats);
    }
    assert!(stats.1 >= 5, "破れる仕様が少なすぎる: {stats:?}");
    report("公平性 off", &stats);
}

/// process の仕様: `p` 個の process が 3 つの状態の間を動く。引数の組ごとの公平性（対称性の除去が効く）。
fn gen_proc_spec(rng: &mut Rng, p: usize) -> (String, usize) {
    let st = ["X", "Y", "Z"];
    let mut src = String::from("enum St { X, Y, Z }\nsig P { var st: one St }\n");
    src.push_str("init { all p: P | p.st = X }\n");
    let globals = [
        "no q: P | q.st = Z",
        "some q: P | q.st = X",
        "lone q: P | q.st = Y",
    ];
    let mut stages = 0;
    for i in 0..(1 + rng.below(3)) {
        let from = st[rng.below(3)];
        let to = st[rng.below(3)];
        let mut body = format!("p.st = {from}  p.st' = {to}");
        if rng.chance(1, 2) {
            body.push_str(&format!("  {}", globals[rng.below(globals.len())]));
        }
        let (fair, _) = fair_prefix(rng, 3);
        // 引数の組ごとの公平性は process の数だけ証拠が要る
        if !fair.is_empty() {
            stages += if fair.contains("any") { 1 } else { p };
        }
        src.push_str(&format!("{fair}action mv{i}[p: P] {{ {body} }}\n"));
    }
    let props = [
        "always eventually (some p: P | p.st = Y)",
        "eventually (all p: P | p.st = Z)",
        "eventually always (no p: P | p.st = Y)",
        "always ((some p: P | p.st = Y) implies eventually (no p: P | p.st = Y))",
        "always eventually (all p: P | p.st = X)",
        "eventually (some p: P | p.st = Y)",
    ];
    src.push_str(&format!(
        "assert P {{ {} }}\n",
        props[rng.below(props.len())]
    ));
    src.push_str(&format!("check P for exactly {p} P, unbounded steps\n"));
    let steps = (3usize.pow(p as u32) * 2 * (stages + 3)).min(250);
    src.push_str(&format!("check P for exactly {p} P, {steps} steps\n"));
    (src, steps)
}

#[test]
fn liveness_agrees_with_long_bounded_checks_on_random_process_specs() {
    let mut rng = Rng(0x5EED_0000_1111_2222);
    let mut stats: Stats = (0, 0, 0, Vec::new());
    for i in 0..40 {
        let p = 1 + rng.below(2); // 1〜2 個の process
        let (src, _) = gen_proc_spec(&mut rng, p);
        cross_check(&format!("procs{i}"), &src, &mut stats);
    }
    assert!(stats.0 >= 5, "成り立つ仕様が少なすぎる: {stats:?}");
    assert!(stats.1 >= 5, "破れる仕様が少なすぎる: {stats:?}");
    report("process の仕様", &stats);
}

// ---- k-liveness（Round 25。grammar 17.6.5） ----

fn kl_dir() -> String {
    format!("{}/tests/k_liveness", env!("CARGO_MANIFEST_DIR"))
}

/// 結果の種類（`holds:7` → `holds`）。
fn kind_of(text: &str) -> &str {
    text.split(':').next().unwrap()
}

/// 反例の長さ（`violated:7` → 7）。
fn len_of(text: &str) -> Option<usize> {
    text.strip_prefix("violated:").map(|n| n.parse().unwrap())
}

/// 2 つの方式の答えが矛盾しない: 片方が成り立つと言い、もう片方が反例を出すことはない。両方が決着したら同じ。
fn assert_consistent(name: &str, d: &str, k: &str, src: &str) {
    let (dk, kk) = (kind_of(d), kind_of(k));
    assert!(
        !(dk == "holds" && kk == "violated") && !(dk == "violated" && kk == "holds"),
        "{name}: 再帰の直径 {d}、k-liveness {k} が食い違う\n{src}"
    );
    if dk == "violated" && kk == "violated" {
        assert_eq!(len_of(d), len_of(k), "{name}: 反例の長さが違う\n{src}");
    }
}

/// `tests/k_liveness/*.uso`: 再帰の直径が決着しない（`max-k` が小さい）が、k-liveness が成り立つことを示す仕様と、
/// 反例のある仕様（どちらの方式でも同じ反例）。
#[test]
fn k_liveness_proves_what_the_diameter_cannot() {
    let mut files: Vec<_> = std::fs::read_dir(kl_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    assert!(files.len() >= 3);
    let mut proved = 0;
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let model = load(&name, &src);
        let max_k: usize = directive(&src, "max-k").unwrap().parse().unwrap();
        let list = |key: &str| -> Vec<String> {
            directive(&src, key)
                .unwrap_or_else(|| panic!("{name}: {key} がありません"))
                .split(',')
                .map(|s| s.trim().to_string())
                .collect()
        };
        let (wd, wk) = (list("expect-diameter"), list("expect-kl"));
        assert_eq!(wd.len(), model.commands.len(), "{name}");
        assert_eq!(wk.len(), model.commands.len(), "{name}");
        for i in 0..model.commands.len() {
            for sym in [true, false] {
                let m = with_symmetry(&model, sym);
                let (d, od) =
                    describe_with(&m, i, Some(max_k), UnboundedLiveness::RecurrenceDiameter);
                let (k, ok) = describe_with(&m, i, Some(max_k), UnboundedLiveness::KLiveness);
                assert_eq!(
                    kind_of(&d),
                    wd[i],
                    "{name}#{i} 再帰の直径（対称性 {sym}）: {d}"
                );
                assert_eq!(
                    kind_of(&k),
                    wk[i],
                    "{name}#{i} k-liveness（対称性 {sym}）: {k}"
                );
                assert_consistent(&name, &d, &k, &src);
                // 方式の名前: 成り立つ（k-liveness で示した）なら `k-liveness`、反例なら `recurrence-diameter`
                let u = ok.unbounded.expect("無界");
                assert!(u.requested_k_liveness);
                assert!(od.unbounded.is_some_and(|u| !u.requested_k_liveness));
                match u.verdict {
                    UnboundedVerdict::Holds { .. } => {
                        assert_eq!(u.method, UnboundedMethod::KLiveness, "{name}#{i}");
                        let p = u.k_liveness.expect("k-liveness の数字");
                        assert!(p.depth >= 1 && p.guesses >= 1);
                        if sym {
                            proved += 1;
                        }
                    }
                    UnboundedVerdict::Violated { .. } => {
                        assert_eq!(u.method, UnboundedMethod::RecurrenceDiameter);
                    }
                    UnboundedVerdict::Undecided => {
                        assert_eq!(u.method, UnboundedMethod::KLiveness);
                    }
                }
            }
        }
    }
    assert!(proved >= 6, "k-liveness が示した数が少なすぎる: {proved}");
}

/// 結果 JSON: 方式 `k-liveness`・数字・`requested_k_liveness`。反例は再帰の直径（輪つきの base）から。
#[test]
fn k_liveness_json_says_the_method() {
    let name = "procs_blocked.uso";
    let src = std::fs::read_to_string(format!("{}/{name}", kl_dir())).unwrap();
    let model = load(name, &src);
    let json = |i: usize, kl: bool, max_k: usize| {
        let mut p = prepare_command(&model, i).unwrap();
        p.set_unbounded_max_k(max_k);
        // 既定は auto（Round 45）。頼まないときは、再帰の直径だけにする
        p.set_unbounded_liveness(if kl {
            UnboundedLiveness::KLiveness
        } else {
            UnboundedLiveness::RecurrenceDiameter
        });
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        let r = uso800_core::result::build_result(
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
    let v = json(0, true, 8);
    assert_eq!(v["status"], "ok");
    let u = &v["result"]["unbounded"];
    assert_eq!(u["method"], "k-liveness");
    assert_eq!(u["verdict"], "holds");
    assert_eq!(u["k"], 1);
    assert_eq!(u["requested_k_liveness"], true);
    assert_eq!(u["k_liveness"]["rounds"], 0);
    assert_eq!(u["k_liveness"]["depth"], 1);
    assert_eq!(u["k_liveness"]["guesses"], 1);
    assert_eq!(v["bounds"]["steps_unbounded"], true);
    assert_eq!(v["bounds"]["fairness"][0]["action"], "go");
    // 反例: 輪つきの base（再帰の直径と同じ）。k-liveness を頼んだことは分かる
    let v = json(3, true, 8);
    assert_eq!(v["status"], "violation");
    let u = &v["result"]["unbounded"];
    assert_eq!(u["method"], "recurrence-diameter");
    assert_eq!(u["verdict"], "violated");
    assert_eq!(u["requested_k_liveness"], true);
    assert!(u.get("k_liveness").is_none());
    // 頼まなければ今までどおり（決着せず）で、新しい項目は出ない
    let v = json(0, false, 8);
    assert_eq!(v["status"], "resource_limit");
    let u = &v["result"]["unbounded"];
    assert_eq!(u["method"], "recurrence-diameter");
    assert_eq!(u["verdict"], "undecided");
    assert!(u.get("requested_k_liveness").is_none());
    // どちらも決着しないとき（k の上限 1 で、k-liveness も…は k = 1 で決着するので、上限を 1 にしても成り立つ）
    let v = json(0, true, 1);
    assert_eq!(v["result"]["unbounded"]["verdict"], "holds");
}

/// 安全性・すでに再帰の直径で決着する仕様では、k-liveness を頼んでも答えも方式も変わらない。
#[test]
fn k_liveness_keeps_the_default_answers_on_existing_fixtures() {
    let mut files: Vec<_> = std::fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    let (mut both, mut kl_only, mut total) = (0, 0, 0);
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let model = load(&name, &src);
        let mks = max_ks(&src);
        for i in 0..model.commands.len() {
            let mk = mks.iter().find(|(c, _)| *c == i).map(|(_, k)| *k);
            let (d, od) = describe_with(&model, i, mk, UnboundedLiveness::RecurrenceDiameter);
            let (k, ok) = describe_with(&model, i, mk, UnboundedLiveness::KLiveness);
            total += 1;
            assert_consistent(&name, &d, &k, &src);
            match (kind_of(&d), kind_of(&k)) {
                ("holds" | "violated", a) if a == kind_of(&d) => both += 1,
                ("undecided", "holds") => kl_only += 1,
                (a, b) => assert_eq!(a, b, "{name}#{i}: {d} / {k}"),
            }
            // 再帰の直径で決着するものは、k-liveness を頼んでも k も同じ（決着した k のうち、小さいほう）
            if let (Some(ud), Some(uk)) = (od.unbounded, ok.unbounded) {
                if let (UnboundedVerdict::Violated { k: a }, UnboundedVerdict::Violated { k: b }) =
                    (ud.verdict, uk.verdict)
                {
                    assert_eq!(a, b, "{name}#{i}");
                }
                if let (UnboundedVerdict::Holds { k: a }, UnboundedVerdict::Holds { k: b }) =
                    (ud.verdict, uk.verdict)
                {
                    assert!(
                        b <= a,
                        "{name}#{i}: k-liveness の k {b} が直径の k {a} より大きい"
                    );
                }
            }
        }
    }
    eprintln!("既存の活性の仕様 {total} 個: 同じ決着 {both}、k-liveness だけが決着 {kl_only}");
    assert!(total >= 20);
}

/// `--liveness auto`（Round 35）: 決着する答えは再帰の直径・k-liveness と同じ。再帰の直径が決着するものは k も同じで、
/// 決着しないものは k-liveness が決着するものだけが増える。方式の名前は、決着をつけた方式。
#[test]
fn auto_keeps_the_answers_of_both_methods() {
    type Item = (String, String, Vec<(usize, usize)>);
    let mut items: Vec<Item> = Vec::new();
    for d in [dir(), kl_dir()] {
        let mut files: Vec<_> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "uso"))
            .collect();
        files.sort();
        for path in files {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let src = std::fs::read_to_string(&path).unwrap();
            let plain = directive(&src, "max-k").is_some_and(|v| v.parse::<usize>().is_ok());
            let mks = if plain { Vec::new() } else { max_ks(&src) };
            items.push((name, src, mks));
        }
    }
    let (mut same, mut gained, mut total) = (0, 0, 0);
    for (name, src, mks) in items {
        let model = load(&name, &src);
        for i in 0..model.commands.len() {
            let mk = mks
                .iter()
                .find(|(c, _)| *c == i)
                .map(|(_, k)| *k)
                .or_else(|| directive(&src, "max-k").and_then(|v| v.parse().ok()));
            let (d, od) = describe_with(&model, i, mk, UnboundedLiveness::RecurrenceDiameter);
            let (a, oa) = describe_with(&model, i, mk, UnboundedLiveness::Auto);
            total += 1;
            let ua = oa.unbounded;
            match (kind_of(&d), kind_of(&a)) {
                ("holds" | "violated", x) if x == kind_of(&d) => same += 1,
                ("undecided", "holds") => {
                    gained += 1;
                    assert_eq!(
                        ua.map(|u| u.method),
                        Some(UnboundedMethod::KLiveness),
                        "{name}#{i}"
                    );
                }
                (x, y) => assert_eq!(x, y, "{name}#{i}: {d} / {a}"),
            }
            if let (Some(ud), Some(ua)) = (od.unbounded, ua) {
                if let (UnboundedVerdict::Violated { k: x }, UnboundedVerdict::Violated { k: y }) =
                    (ud.verdict, ua.verdict)
                {
                    assert_eq!(x, y, "{name}#{i}: 反例の長さ");
                    assert_eq!(ua.method, UnboundedMethod::RecurrenceDiameter);
                }
                if matches!(ua.verdict, UnboundedVerdict::Undecided) {
                    // 両方を試したが決着しなかった
                    assert!(ua.requested_k_liveness, "{name}#{i}");
                }
            }
        }
    }
    eprintln!("auto: {total} 個のうち、直径と同じ決着 {same}、k-liveness だけが決着 {gained}");
    assert!(same >= 10 && gained >= 6, "{same} {gained}");
}

/// 再帰の直径が極端に重くなる仕様（`flags_many.uso`）でも、`auto` は決定的な上限（k）の中で決着する。
#[test]
fn auto_decides_where_the_diameter_blows_up() {
    let name = "flags_many.uso";
    let src = std::fs::read_to_string(format!("{}/{name}", kl_dir())).unwrap();
    let model = load(name, &src);
    // 既定の上限（64）のままでも、1 段目（k-liveness。k = 1）で決着する
    let (h, o) = describe_with(&model, 0, None, UnboundedLiveness::Auto);
    assert_eq!(h, "holds:1");
    assert_eq!(o.unbounded.unwrap().method, UnboundedMethod::KLiveness);
    let (v, o) = describe_with(&model, 1, None, UnboundedLiveness::Auto);
    assert!(v.starts_with("violated:"), "{v}");
    assert_eq!(
        o.unbounded.unwrap().method,
        UnboundedMethod::RecurrenceDiameter
    );
}

/// 突き合わせ（乱数）: k-liveness を頼んだ無界の検査（`max_k` は小さめ）が、十分長い有界の検査と矛盾しない。
/// 成り立つと言ったら有界の検査も反例を見つけない。反例なら最短の長さまで同じ。決着しなければ、どちらとも言わない。
fn cross_check_kl(name: &str, src: &str, stats: &mut [usize; 5]) {
    let model = load(name, src);
    for sym in [true, false] {
        let m = with_symmetry(&model, sym);
        let (u, ou) = describe_with(&m, 0, Some(12), UnboundedLiveness::KLiveness);
        let (b, bo) = describe(&m, 1, None);
        stats[0] += 1;
        match kind_of(&u) {
            "holds" => {
                assert_eq!(
                    b, "ok",
                    "{name}（対称性 {sym}）: k-liveness は成り立つ、有界は {b}\n{src}"
                );
                if ou
                    .unbounded
                    .is_some_and(|x| x.method == UnboundedMethod::KLiveness)
                {
                    stats[1] += 1;
                } else {
                    stats[2] += 1;
                }
            }
            "violated" => {
                let OutcomeKind::Sat(bs) = &bo.kind else {
                    panic!("{name}: 有界が反例を出さない: {b}\n{src}")
                };
                let blen = bs.trace.as_ref().unwrap().states.len();
                assert_eq!(len_of(&u), Some(blen), "{name}（対称性 {sym}）\n{src}");
                stats[3] += 1;
            }
            "undecided" => stats[4] += 1,
            _ => panic!("{name}: {u}"),
        }
    }
}

fn report_kl(label: &str, stats: &[usize; 5]) {
    eprintln!(
        "{label}: 合計 {}（k-liveness が示した {}、直径で決着 {}、反例 {}、決着せず {}）",
        stats[0], stats[1], stats[2], stats[3], stats[4]
    );
}

#[test]
fn k_liveness_agrees_with_bounded_checks_on_random_flag_specs() {
    let mut rng = Rng(0x4B4C_1234_ABCD_0001);
    let mut stats = [0usize; 5];
    // 環境変数 USO800_KL_EXTRA で、追加の乱数の仕様の数を足せる（総点検用。種も USO800_KL_SEED で変えられる）
    let extra: usize = std::env::var("USO800_KL_EXTRA")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if let Some(seed) = std::env::var("USO800_KL_SEED")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        rng = Rng(seed | 1);
    }
    for i in 0..150 + extra {
        let n = 2 + rng.below(3);
        let (src, _) = gen_flag_spec(&mut rng, n, 3);
        cross_check_kl(&format!("klfair{i}"), &src, &mut stats);
    }
    for i in 0..60 + extra / 4 {
        let n = 2 + rng.below(3);
        let (src, _) = gen_flag_spec(&mut rng, n, 0);
        cross_check_kl(&format!("klplain{i}"), &src, &mut stats);
    }
    for i in 0..40 {
        let n = 2 + rng.below(2);
        let (src, _) = gen_flag_spec(&mut rng, n, 3);
        let src = format!("option fairness = off\n{src}");
        cross_check_kl(&format!("kloff{i}"), &src, &mut stats);
    }
    assert!(
        stats[1] >= 5,
        "k-liveness が示した仕様が少なすぎる: {stats:?}"
    );
    report_kl("k-liveness・旗の仕様", &stats);
}

#[test]
fn k_liveness_agrees_with_bounded_checks_on_random_process_specs() {
    let mut rng = Rng(0x4B4C_5EED_0000_2222);
    let mut stats = [0usize; 5];
    for i in 0..60 {
        let p = 1 + rng.below(2);
        let (src, _) = gen_proc_spec(&mut rng, p);
        cross_check_kl(&format!("klprocs{i}"), &src, &mut stats);
    }
    report_kl("k-liveness・process の仕様", &stats);
}

/// 強い公平性の対象が多い仕様は、k-liveness では断る（推測の組み合わせが増えるため）。再帰の直径なら今までどおり。
#[test]
fn k_liveness_rejects_many_strong_fairness_items() {
    let src = [
        "sig P { var done: lone P }",
        "init { no P.done }",
        "strong fair action go[p: P] { no p.done  p.done' = p }",
        "assert All { eventually (all p: P | some p.done) }",
        "check All for exactly 5 P, unbounded steps",
    ]
    .join("\n");
    let model = load("strong5.uso", &src);
    let (k, o) = describe_with(&model, 0, Some(4), UnboundedLiveness::KLiveness);
    assert_eq!(k, "unsupported", "{k}");
    assert!(matches!(o.kind, OutcomeKind::Unsupported(_)));
    let (d, _) = describe_with(&model, 0, Some(4), UnboundedLiveness::RecurrenceDiameter);
    assert_ne!(d, "unsupported");
}
