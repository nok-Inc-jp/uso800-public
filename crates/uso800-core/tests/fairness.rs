//! 公平性（`fair action`・`strong fair action`・`fair any action`。Round 17、grammar 18 章）。
//!
//! 1. `tests/fairness/*.uso` の先頭の `// expect: a, b, c` は、公平性を仮定したときのコマンドごとの結果
//!    （`ok` `violation` `sat` `unsat` `deadlock`）、`// expect-off:` は `option fairness = off` のときの結果。
//!    公平性なしなら反例が出て、ありなら消える（または、片方の公平性でだけ消える）題材。
//!    反例・例は評価器で検算され（評価器は公平性の条件も直接確かめる）、公平でないトレースは評価器に断られる。
//! 2. 総当たりとの突き合わせ: 自由な入力（var の関係・戻り先）のすべての割り当てについて、回路の根の値と、評価器による
//!    判定（公平性を含む）が一致し、SAT の答えが「真になる割り当てがあるか」と一致する。弱い・強い・引数の組ごと・
//!    操作全体・引数なし、`var sig` の引数を含む。種を固定した乱数の小さな仕様で多数。
//! 3. 結果 JSON（`bounds.fairness`）、`unbounded steps` では公平性を使わない警告（E0423）、使えない形（E0422）。

mod common;

use uso800_core::model::Model;
use uso800_core::result::status_of_meta;
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn directive<'a>(src: &'a str, key: &str) -> Option<Vec<&'a str>> {
    let prefix = format!("// {key}:");
    src.lines()
        .take_while(|l| l.starts_with("//"))
        .find_map(|l| l.strip_prefix(prefix.as_str()))
        .map(|s| s.split(',').map(str::trim).collect())
}

fn specs() -> Vec<(String, String)> {
    let dir = format!("{}/tests/fairness", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            (
                p.file_name().unwrap().to_string_lossy().to_string(),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect()
}

/// コマンドを解いた結果のステータス。反例・例のトレースは評価器で検算する。
fn run_one(model: &Model, i: usize) -> (String, Option<uso800_core::trace::Trace>) {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let mut trace = None;
    if let OutcomeKind::Sat(s) = &o.kind
        && !p.meta.deadlock
        && let Some(t) = s.trace.as_deref()
    {
        let v = p.verify_trace(Some(t), &s.witness).unwrap();
        assert!(v.ok, "トレースが検算に通りません: {}", v.reason);
        trace = Some(t.clone());
    }
    (status_of_meta(&p.meta, &o.kind).as_str().to_string(), trace)
}

#[test]
fn fairness_specs_match_their_expectations() {
    let all = specs();
    assert!(all.len() >= 6, "仕様が少なすぎます");
    let mut failures = Vec::new();
    for (name, src) in &all {
        let model = load(name, src);
        let want =
            directive(src, "expect").unwrap_or_else(|| panic!("{name}: expect がありません"));
        let want_off = directive(src, "expect-off")
            .unwrap_or_else(|| panic!("{name}: expect-off がありません"));
        assert_eq!(want.len(), model.commands.len(), "{name}: コマンドの数");
        assert_eq!(
            want_off.len(),
            model.commands.len(),
            "{name}: expect-off の数"
        );
        let mut off = model.clone();
        off.options.fairness = false;
        for i in 0..model.commands.len() {
            let (got, trace_on) = run_one(&model, i);
            if got != want[i] {
                failures.push(format!("{name}#{i}: 公平性あり {got}（期待 {}）", want[i]));
            }
            let (got_off, trace_off) = run_one(&off, i);
            if got_off != want_off[i] {
                failures.push(format!(
                    "{name}#{i}: 公平性なし {got_off}（期待 {}）",
                    want_off[i]
                ));
            }
            // 「反例なし」が空振りでない（公平なトレースが 1 つはある）こと。`stuck.uso` は空振りを見せる題材
            if want[i] == "ok" && name != "stuck.uso" {
                let v = common::json_of(&model, name, src, i);
                let vacuous = v["diagnostics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|d| d["code"] == "E0331");
                if vacuous {
                    failures.push(format!(
                        "{name}#{i}: 公平なトレースがなく、空振りです（E0331）"
                    ));
                }
            }
            // 公平性なしの反例（公平でないトレース）は、公平性ありのコマンドの評価器には断られる
            // （反例が公平性なしで見つかり、公平性ありでは消える場合）
            if want[i] == "ok" && want_off[i] == "violation" {
                let t = trace_off.expect("公平性なしの反例はトレース");
                let p = prepare_command(&model, i).unwrap();
                let v = p.verify_trace(Some(&t), &[]).unwrap();
                if v.ok {
                    // 公平性の仮定が評価器でも効いているなら、この反例は断られるはず
                    // （空振りの仕様 `stuck` も含め、公平でない反例は必ず公平性の条件で落ちる）
                    failures.push(format!("{name}#{i}: 公平でない反例を評価器が通した"));
                } else if !v.reason.contains("公平性") {
                    failures.push(format!(
                        "{name}#{i}: 公平でない反例が公平性以外の理由で落ちた: {}",
                        v.reason
                    ));
                }
            }
            if let Some(t) = trace_on {
                // 公平性ありで出たトレースは、公平性の条件を評価器が確かめたうえで通っている（run_one の検算）
                assert!(!t.states.is_empty());
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ---- 結果 JSON・警告・診断 ----

#[test]
fn result_json_says_which_fairness_was_assumed() {
    let (name, src) = specs()
        .into_iter()
        .find(|(n, _)| n == "door_strong.uso")
        .unwrap();
    let model = load(&name, &src);
    let v = common::json_of(&model, &name, &src, 0);
    assert_eq!(v["status"], "ok");
    let f = v["bounds"]["fairness"].as_array().expect("fairness の一覧");
    assert_eq!(f.len(), 2);
    assert_eq!(f[0]["action"], "toggle");
    assert_eq!(f[0]["kind"], "weak");
    assert_eq!(f[0]["per"], "argument");
    assert_eq!(f[1]["action"], "pass");
    assert_eq!(f[1]["kind"], "strong");
    // 公平性を切ると、JSON にも出ない
    let mut off = model.clone();
    off.options.fairness = false;
    let v = common::json_of(&off, &name, &src, 0);
    assert!(v["bounds"].get("fairness").is_none());
    assert_eq!(v["status"], "violation");
    // `fair any` は per = action
    let (name, src) = specs()
        .into_iter()
        .find(|(n, _)| n == "serve_any.uso")
        .unwrap();
    let model = load(&name, &src);
    let v = common::json_of(&model, &name, &src, 0);
    assert_eq!(v["bounds"]["fairness"][0]["per"], "action");
    assert_eq!(v["status"], "violation");
}

#[test]
fn vacuous_fairness_is_flagged() {
    let (name, src) = specs().into_iter().find(|(n, _)| n == "stuck.uso").unwrap();
    let model = load(&name, &src);
    let v = common::json_of(&model, &name, &src, 0);
    assert_eq!(v["status"], "ok");
    let codes: Vec<&str> = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"E0331"), "空振りの警告: {codes:?}");
    let kinds: Vec<&str> = v["result"]["core"]["must"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(v["result"]["core"]["may"].as_array().into_iter().flatten())
        .map(|c| c["kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"fairness"), "core に公平性: {kinds:?}");
}

#[test]
fn unbounded_steps_ignore_fairness_with_a_warning() {
    let src = "one sig Flag {}
        sig P { var ran: set Flag }
        init { no ran }
        fair action step[p: P] { no p.ran  p.ran' = Flag }
        assert Safe { always (all p: P | some p.ran implies some Flag) }
        check Safe for exactly 2 P, unbounded steps
        check Safe for exactly 2 P, 4 steps";
    let model = load("ub.uso", src);
    let v = common::json_of(&model, "ub.uso", src, 0);
    assert_eq!(v["status"], "ok");
    assert_eq!(v["result"]["unbounded"]["verdict"], "holds");
    assert!(
        v["bounds"].get("fairness").is_none(),
        "無界では公平性を使わない"
    );
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0423"),
        "警告 E0423: {}",
        v["diagnostics"]
    );
    // 有界の検査には公平性が付き、警告はない
    let v = common::json_of(&model, "ub.uso", src, 1);
    assert_eq!(v["bounds"]["fairness"][0]["action"], "step");
    assert!(
        !v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0423")
    );
}

#[test]
fn fair_action_must_be_a_one_step_relation_with_one_params() {
    let bad = |src: &str| -> Vec<String> {
        let l = typeck::load("bad.uso", src);
        l.diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.code.to_string())
            .collect()
    };
    // 本体に時相演算子
    let codes = bad("one sig F {} sig P { var up: set F }
        fair action a[p: P] { eventually some p.up  p.up' = F }");
    assert_eq!(codes, vec!["E0422"]);
    // 引数が `one` でない
    let codes = bad("one sig F {} sig P { var up: set F }
        fair action a[s: set P] { all p: s | p.up' = F }");
    assert_eq!(codes, vec!["E0422"]);
    // `fair any` なら set の引数も使える
    let codes = bad("one sig F {} sig P { var up: set F }
        fair any action a[s: set P] { all p: s | p.up' = F }");
    assert!(codes.is_empty(), "{codes:?}");
    // `fair` `strong` `any` は予約語ではない
    let codes = bad("sig fair { var strong: set fair }
        action any[x: fair] { x.strong' = x }");
    assert!(codes.is_empty(), "{codes:?}");
}

// ---- 総当たりとの突き合わせ ----

const MAX_INPUTS: usize = 16;

/// すべての割り当てで、回路の根と評価器（公平性を含む）が一致し、SAT の答えがそれと一致する。
/// `aux`: 操作の `set` 引数が自由な補助入力を持つとき（`temporal_brute.rs` と同じ扱い）。
fn brute(name: &str, src: &str, aux: bool) -> usize {
    let model = load(name, src);
    assert!(!model.commands.is_empty(), "{name}: コマンドがありません");
    let mut plain = model.clone();
    plain.options.symmetry = false;
    let mut checked = 0;
    for i in 0..model.commands.len() {
        let p = prepare_command(&plain, i).unwrap();
        assert!(p.unsupported().is_none(), "{name}#{i}: 未対応");
        if p.steps().is_none() || p.meta.deadlock {
            continue;
        }
        let n = p.num_inputs();
        assert!(n <= MAX_INPUTS, "{name}#{i}: 入力が {n} 個で多すぎます");
        let (mut any, mut any_eval) = (false, false);
        let mut assign = vec![false; n];
        for mask in 0u64..(1u64 << n) {
            for (b, a) in assign.iter_mut().enumerate() {
                *a = (mask >> b) & 1 == 1;
            }
            let (root, trace, sk) = p.eval_under_trace(&assign).unwrap();
            let verdict = p.verify_trace(trace.as_ref(), &sk).unwrap();
            if aux {
                assert!(
                    !root || verdict.ok,
                    "{name}#{i}: 割り当て {mask:#b} で回路は真だが評価器は偽（{}）",
                    verdict.reason
                );
                any_eval |= verdict.ok;
            } else {
                assert_eq!(
                    root, verdict.ok,
                    "{name}#{i}: 割り当て {mask:#b} で食い違い（回路 {root}、評価器 {}: {}）",
                    verdict.ok, verdict.reason
                );
            }
            any |= root;
            checked += 1;
        }
        if aux {
            assert_eq!(any, any_eval, "{name}#{i}: 成り立つ割り当てがあるかが違う");
        }
        let with_sym = prepare_command(&model, i).unwrap();
        for (label, q) in [("除去なし", &p), ("除去あり", &with_sym)] {
            let mut backend = BatSatBackend::new();
            let o = q.solve(&mut backend);
            match o.kind {
                OutcomeKind::Sat(_) => {
                    assert!(any, "{name}#{i}（{label}）: SAT だが全探索は UNSAT")
                }
                OutcomeKind::Unsat => {
                    assert!(!any, "{name}#{i}（{label}）: UNSAT だが全探索は SAT")
                }
                other => panic!("{name}#{i}（{label}）: 予期しない結果 {other:?}"),
            }
        }
    }
    checked
}

#[test]
fn spec_files_agree_with_brute_force() {
    let mut total = 0;
    for (name, src) in specs() {
        total += brute(&name, &src, false);
    }
    assert!(total > 10_000, "割り当ての数 {total}");
}

#[test]
fn handwritten_brute_force_cases() {
    // 弱い・強い・引数なし・var sig の引数（範囲が状態ごとに変わる）
    let cases = [
        (
            "weak_noargs",
            "one sig F {}
             sig A { var up: set F }
             init { no up }
             fair action on { some a: A | no a.up  all a: A | a.up' = F }
             fair action off { some up  all a: A | no a.up' }
             check { always eventually some up } for exactly 2 A, 3 steps
             run { eventually no up and eventually some up } for exactly 2 A, 3 steps
             check { eventually always no up } for exactly 2 A, 3 steps",
        ),
        (
            "strong_each",
            "one sig F {}
             sig A { var up: set F }
             init { no up }
             action on[a: A] { no a.up  a.up' = F }
             strong fair action off[a: A] { some a.up  no a.up' }
             check { always (some up implies eventually no up) } for exactly 2 A, 4 steps
             run { always eventually some up } for exactly 2 A, 3 steps
             check { (always eventually some up) implies (always eventually no up) } for exactly 2 A, 3 steps",
        ),
        (
            "any_two",
            "one sig F {}
             sig A { var up: set F }
             init { no up }
             fair any action on[a: A] { no a.up  a.up' = F }
             strong fair any action off[a: A] { some a.up  no a.up' }
             run { eventually (all a: A | some a.up) } for exactly 2 A, 4 steps
             check { eventually some up } for exactly 2 A, 4 steps
             run { always no up } for exactly 2 A, 3 steps",
        ),
        (
            "varsig_param",
            "one sig F {}
             var sig V { var on: set F }
             init { no V }
             action add { some v: V' - V | v.on' = F and V' = V + v }
             fair action drop[v: V] { V' = V - v }
             run { eventually (some V and after no V) } for 2 V, 3 steps
             check { always (some V implies eventually no V) } for 2 V, 3 steps
             run { always some V } for 2 V, 3 steps",
        ),
        (
            "two_fair_two_args",
            "one sig F {}
             sig A { var up: set F }
             sig B { var hi: set F }
             init { no up  no hi }
             fair action u[a: A, b: B] { no a.up  a.up' = F }
             strong fair action h[b: B] { no b.hi  b.hi' = F }
             run { eventually (some up and some hi) } for exactly 1 A, exactly 2 B, 3 steps
             check { eventually some hi } for exactly 1 A, exactly 2 B, 3 steps",
        ),
    ];
    let mut total = 0;
    for (name, src) in cases {
        total += brute(name, src, false);
    }
    assert!(total > 10_000, "{total}");
    // `set` の引数（`fair any`）は補助入力を持つので、`aux` で突き合わせる
    brute(
        "setparam_any",
        "one sig F {}
         sig A { var up: set F }
         init { no up }
         fair any action on_all[s: some A] { all a: s | no a.up  (all a: s | a.up' = F) }
         strong fair any action off[a: A] { some a.up  no a.up' }
         run { eventually (all a: A | some a.up) } for exactly 1 A, 3 steps
         check { always (some up implies eventually no up) } for exactly 1 A, 3 steps",
        true,
    );
}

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
}

fn gen_formula(rng: &mut Rng, depth: usize) -> String {
    if depth == 0 {
        return match rng.below(6) {
            0 => "some up".into(),
            1 => "no up".into(),
            2 => "(all a: A | some a.up)".into(),
            3 => "(some a: A | no a.up)".into(),
            4 => "(some a: A | some a.up)".into(),
            _ => "(all a: A | no a.up)".into(),
        };
    }
    let x = gen_formula(rng, depth - 1);
    match rng.below(8) {
        0 => format!("eventually {x}"),
        1 => format!("always {x}"),
        2 => format!("always eventually {x}"),
        3 => format!("eventually always {x}"),
        4 => format!("after {x}"),
        5 => format!("({x} implies {})", gen_formula(rng, depth - 1)),
        6 => format!("({x} until {})", gen_formula(rng, depth - 1)),
        _ => format!("({x} and {})", gen_formula(rng, depth - 1)),
    }
}

/// 操作の候補（旗 `up` を立てる・倒す・反転する）。公平性の指定は乱数で決める。
fn gen_spec(rng: &mut Rng) -> String {
    let mut out = String::from("one sig F {}\nsig A { var up: set F }\ninit { no up }\n");
    let kinds = ["set", "clr", "flip", "reset", "noop"];
    let n_actions = 1 + rng.below(2);
    for i in 0..n_actions {
        let k = kinds[rng.below(kinds.len())];
        let fair = match rng.below(5) {
            0 | 1 => "",
            2 => "fair ",
            3 => "strong fair ",
            _ => "fair any ",
        };
        let fair = if k == "reset" && fair.contains("any") {
            "fair "
        } else {
            fair
        };
        let body = match k {
            "set" => format!("action a{i}[a: A] {{ no a.up  a.up' = F }}"),
            "clr" => format!("action a{i}[a: A] {{ some a.up  no a.up' }}"),
            "flip" => format!("action a{i}[a: A] {{ a.up' = F - a.up }}"),
            "reset" => format!("action a{i} {{ some up  all a: A | no a.up' }}"),
            _ => format!("action a{i}[a: A] {{ some a.up  a.up' = a.up }}"),
        };
        out.push_str(&body.replacen("action", &format!("{fair}action"), 1));
        out.push('\n');
    }
    let steps = 3 + rng.below(2);
    for _ in 0..2 {
        let depth = 1 + rng.below(2);
        let f = gen_formula(rng, depth);
        let cmd = if rng.below(2) == 0 { "check" } else { "run" };
        out.push_str(&format!("{cmd} {{ {f} }} for exactly 2 A, {steps} steps\n"));
    }
    out
}

#[test]
fn random_specs_agree_with_brute_force() {
    let mut rng = Rng(0x00FA_1257_1234_5678);
    let (mut specs, mut commands, mut assignments, mut differ, mut fair_cmds) = (0, 0, 0, 0, 0);
    for round in 0..200 {
        let src = gen_spec(&mut rng);
        let name = format!("rand{round}");
        let l = typeck::load(&name, &src);
        assert!(!l.has_errors(), "{name}: {:?}\n{src}", l.diagnostics);
        assignments += brute(&name, &src, false);
        specs += 1;
        commands += 2;
        // 公平性が答えを変える（公平性なしとありで、SAT / UNSAT が違う）コマンドの数を数える
        let model = load(&name, &src);
        let mut off = model.clone();
        off.options.fairness = false;
        for i in 0..model.commands.len() {
            let p = prepare_command(&model, i).unwrap();
            if p.fairness_assumed() {
                fair_cmds += 1;
            }
            let solve = |m: &Model| {
                let q = prepare_command(m, i).unwrap();
                let mut b = BatSatBackend::new();
                matches!(q.solve(&mut b).kind, OutcomeKind::Sat(_))
            };
            if solve(&model) != solve(&off) {
                differ += 1;
            }
        }
    }
    assert!(
        fair_cmds > 60,
        "公平性つきのコマンドが少なすぎる: {fair_cmds}"
    );
    assert!(
        differ > 15,
        "公平性が答えを変えるコマンドが少なすぎる: {differ}"
    );
    assert!(assignments > 100_000, "{assignments}");
    eprintln!(
        "公平性の突き合わせ: 仕様 {specs} 個、コマンド {commands} 個（公平性つき {fair_cmds}、答えが変わる {differ}）、割り当て {assignments} 個"
    );
}
