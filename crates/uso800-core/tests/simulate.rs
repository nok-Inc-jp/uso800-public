//! いま有効な操作の一覧（`enabled`）とランダムなシミュレーション（`run::simulate`）のテスト。
//!
//! 1. 一覧: 小さな仕様で、すべての引数の組を総当たり（次の状態の全部を作り、評価器で操作が説明できるかを見る）した結果と一致する。
//!    ガードは満たすが本体が矛盾する action は、`guard_only` に出る
//! 2. シミュレーション: 決定的（同じ種は同じ結果、違う種は違う実行）、長い実行でしか破れない表明・不変条件を見つける、
//!    成り立つ性質では反例を出さずに調べた量を出す、見つけた反例は `trace` と評価器で検算できる、
//!    作った実行のすべてのステップが仕様の遷移として正しい（`internal_error` にならない）

use std::collections::BTreeSet;

use serde_json::Value;
use uso800_core::conformance::{Namer, check_log, resolve};
use uso800_core::enabled::{EnabledOptions, enabled_calls, enabled_report};
use uso800_core::eval::Evaluator;
use uso800_core::instance::Instance;
use uso800_core::model::Model;
use uso800_core::result::SourceInfo;
use uso800_core::run::simulate::{SimInvariants, SimOptions, SimulateJson, simulate_json};
use uso800_core::run::stepper::{InitGen, Rng, Stepper, resolve_bounds, run_seed};
use uso800_core::sat::BatSatBackend;
use uso800_core::trace::Trace;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn example_text(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../../examples/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn counter_text() -> String {
    std::fs::read_to_string(format!(
        "{}/tests/unbounded/counter.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn sim(model: &Model, text: &str, opts: &SimOptions) -> SimulateJson {
    let src = SourceInfo {
        file: "spec.uso",
        text,
    };
    simulate_json::<BatSatBackend>(model, &src, &[], opts)
}

fn json_of(r: &SimulateJson) -> Value {
    serde_json::to_value(r).unwrap()
}

fn trace_status(model: &Model, text: &str, log: &Value) -> (String, Value) {
    let src = SourceInfo {
        file: "spec.uso",
        text,
    };
    let v = serde_json::to_value(check_log(model, &src, &[], "log.json", log)).unwrap();
    (v["status"].as_str().unwrap().to_string(), v)
}

// ---- 乱数 ----

#[test]
fn rng_is_splitmix64_and_stable() {
    // SplitMix64 の公開されている参照値（seed 0）。版をまたいで変わってはならない
    let mut r = Rng::new(0);
    assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
    assert_eq!(r.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    assert_eq!(r.next_u64(), 0x06C4_5D18_8009_454F);
    // 実行 0 の種は seed そのもの。ほかは互いに違う
    assert_eq!(run_seed(7, 0), 7);
    let seeds: BTreeSet<u64> = (0..50).map(|k| run_seed(7, k)).collect();
    assert_eq!(seeds.len(), 50);
    let mut r = Rng::new(1);
    for _ in 0..1000 {
        assert!(r.below(7) < 7);
    }
}

// ---- 1. いま有効な操作の一覧 ----

const BF: &str = "
sig A { var p: set A, var q: set A }
init { all a: A | no a.p and no a.q }
action add[a: A, b: A] { not (b in a.p)  a.p' = a.p + b }
action drop[a: A] { some a.p  no a.p' }
action bad[a: A] { some a.q  some a.q'  no a.q' }
";

fn field(model: &Model, name: &str) -> usize {
    model.fields.iter().position(|f| f.name == name).unwrap()
}

/// 次の状態の全部（`p`・`q` の部分集合の組）を作って、`(action, 引数)` を評価器で説明できるものがあるか。
fn brute_next_exists(
    model: &Model,
    cur: &Instance,
    atoms: &[usize],
    ai: usize,
    args: &[(uso800_core::model::VarId, uso800_core::eval::RelVal)],
) -> bool {
    let (fp, fq) = (field(model, "p"), field(model, "q"));
    let pairs: Vec<Vec<usize>> = atoms
        .iter()
        .flat_map(|&a| atoms.iter().map(move |&b| vec![a, b]))
        .collect();
    let n = pairs.len();
    for mp in 0u32..(1 << n) {
        for mq in 0u32..(1 << n) {
            let mut next = cur.clone();
            next.fields[fp] = (0..n)
                .filter(|i| mp >> i & 1 == 1)
                .map(|i| pairs[i].clone())
                .collect();
            next.fields[fq] = (0..n)
                .filter(|i| mq >> i & 1 == 1)
                .map(|i| pairs[i].clone())
                .collect();
            let tr = Trace {
                states: vec![cur.clone(), next],
                loop_to: 1,
                deadlock: false,
                inductive: None,
                steps: Vec::new(),
            };
            let mut ev = Evaluator::for_trace(model, &tr);
            if ev.analyze_action(ai, 0, args).unwrap().matched.is_some() {
                return true;
            }
        }
    }
    false
}

#[test]
fn enabled_matches_brute_force() {
    let model = load("bf.uso", BF);
    let bounds = resolve_bounds(&model, 2, None).unwrap();
    let mut init = InitGen::<BatSatBackend>::new(&model, &bounds).unwrap();
    let mut stepper = Stepper::<BatSatBackend>::new(&model, &bounds, false).unwrap();
    let (fp, fq) = (field(&model, "p"), field(&model, "q"));
    let sig_a = model.sigs.iter().position(|s| s.name == "A").unwrap();
    let mut rng = Rng::new(42);
    let (mut states_checked, mut guard_only_seen, mut calls_seen) = (0, 0, 0);
    for _ in 0..40 {
        let mut cur = init.pick(&mut rng).unwrap().expect("init");
        let atoms: Vec<usize> = (0..cur.n).filter(|&a| cur.sig_members[sig_a][a]).collect();
        if atoms.is_empty() {
            continue;
        }
        // p・q を乱数で埋める（どの部分集合も、この仕様の構造として正しい）
        for &a in &atoms {
            for &b in &atoms {
                if rng.chance(1, 2) {
                    cur.fields[fp].insert(vec![a, b]);
                }
                if rng.chance(1, 3) {
                    cur.fields[fq].insert(vec![a, b]);
                }
            }
        }
        let acts = enabled_calls(&model, &cur, 1000).unwrap();
        // 手で書いたガード
        let has = |f: usize, a: usize, b: usize| cur.fields[f].contains(&vec![a, b]);
        let some = |f: usize, a: usize| atoms.iter().any(|&b| has(f, a, b));
        let mut want: Vec<BTreeSet<Vec<usize>>> = vec![BTreeSet::new(); 3];
        for &a in &atoms {
            for &b in &atoms {
                if !has(fp, a, b) {
                    want[0].insert(vec![a, b]);
                }
            }
            if some(fp, a) {
                want[1].insert(vec![a]);
            }
            if some(fq, a) {
                want[2].insert(vec![a]);
            }
        }
        for (ai, act) in acts.iter().enumerate() {
            assert!(!act.truncated);
            let got: BTreeSet<Vec<usize>> = act
                .calls
                .iter()
                .map(|c| {
                    c.args
                        .iter()
                        .map(|(_, v)| v.tuples.iter().next().unwrap()[0])
                        .collect()
                })
                .collect();
            assert_eq!(got, want[ai], "action {}", model.actions[ai].name);
            assert_eq!(got.len(), act.calls.len(), "重複なし");
            // 本体まで満たす次の状態があるか: SAT と、次の状態の総当たりが一致する
            for c in &act.calls {
                calls_seen += 1;
                let sat = stepper.can_step(&cur, c.action, &c.args).unwrap();
                let brute = brute_next_exists(&model, &cur, &atoms, c.action, &c.args);
                assert_eq!(sat, brute, "{} {:?}", model.actions[ai].name, c.args);
                if sat {
                    // 選んだ次の状態は、その操作で説明できる
                    let next = stepper
                        .step(&cur, c.action, &c.args, &mut rng)
                        .unwrap()
                        .unwrap();
                    let tr = Trace {
                        states: vec![cur.clone(), next],
                        loop_to: 1,
                        deadlock: false,
                        inductive: None,
                        steps: Vec::new(),
                    };
                    let mut ev = Evaluator::for_trace(&model, &tr);
                    assert!(
                        ev.analyze_action(c.action, 0, &c.args)
                            .unwrap()
                            .matched
                            .is_some()
                    );
                } else {
                    assert!(
                        stepper
                            .step(&cur, c.action, &c.args, &mut rng)
                            .unwrap()
                            .is_none()
                    );
                    guard_only_seen += 1;
                }
            }
        }
        states_checked += 1;
    }
    assert!(states_checked >= 15, "{states_checked}");
    assert!(calls_seen > 30, "{calls_seen}");
    assert!(guard_only_seen > 0, "本体が矛盾する組が 1 つもなかった");
}

#[test]
fn contradictory_body_is_reported_as_guard_only() {
    let model = load("bf.uso", BF);
    let bounds = resolve_bounds(&model, 2, None).unwrap();
    let mut init = InitGen::<BatSatBackend>::new(&model, &bounds).unwrap();
    let mut rng = Rng::new(3);
    let sig_a = model.sigs.iter().position(|s| s.name == "A").unwrap();
    let fq = field(&model, "q");
    let mut done = false;
    for _ in 0..50 {
        let mut cur = init.pick(&mut rng).unwrap().unwrap();
        let atoms: Vec<usize> = (0..cur.n).filter(|&a| cur.sig_members[sig_a][a]).collect();
        let Some(&a) = atoms.first() else { continue };
        cur.fields[fq].insert(vec![a, a]);
        let namer = Namer::for_states(&model, std::slice::from_ref(&cur));
        let r = enabled_report::<BatSatBackend>(
            &model,
            &cur,
            &namer,
            Some((&bounds, true)),
            &EnabledOptions::default(),
        )
        .unwrap();
        assert!(r.enabled.contains(&"bad".to_string()));
        assert!(r.guard_only.contains(&"bad".to_string()), "{r:?}");
        assert!(!r.guard_only.contains(&"add".to_string()));
        assert!(r.note.contains("ガード"));
        // 本体を頼まないと、ガードだけ（guard_only も next_state_total もない）
        let r0 =
            enabled_report::<BatSatBackend>(&model, &cur, &namer, None, &EnabledOptions::default())
                .unwrap();
        assert!(r0.guard_only.is_empty() && r0.next_state_total.is_none());
        assert_eq!(r0.total, r.total);
        done = true;
        break;
    }
    assert!(done);
}

#[test]
fn trace_divergence_lists_allowed_actions() {
    let text = example_text("order.uso");
    let model = load("order.uso", &text);
    // 出荷済みの注文をキャンセルした実装のログ
    let log: Value = serde_json::json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "states": [
            { "status": [["o1", "Unpaid"]], "refunded": [] },
            { "status": [["o1", "Paid"]], "refunded": [] },
            { "status": [["o1", "Shipped"]], "refunded": [] },
            { "status": [["o1", "Cancelled"]], "refunded": [] }
        ],
        "actions": [
            { "name": "pay", "args": { "o": "o1" } },
            { "name": "ship", "args": { "o": "o1" } },
            { "name": "cancel", "args": { "o": "o1" } }
        ]
    });
    let (status, v) = trace_status(&model, &text, &log);
    assert_eq!(status, "diverges");
    let allowed = &v["result"]["allowed"];
    assert_eq!(
        allowed["enabled"],
        serde_json::json!([]),
        "出荷済みの注文には、何も許されない"
    );
    assert_eq!(allowed["disabled"].as_array().unwrap().len(), 4);
    // 先頭でずれたとき（Unpaid の状態で ship した）は、pay と cancel が許される
    let mut bad = log.clone();
    bad["states"][1] = serde_json::json!({ "status": [["o1", "Shipped"]], "refunded": [] });
    bad["actions"][0] = serde_json::json!({ "name": "ship", "args": { "o": "o1" } });
    let (status, v) = trace_status(&model, &text, &bad);
    assert_eq!(status, "diverges");
    let en: Vec<&str> = v["result"]["allowed"]["enabled"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(en, ["pay", "cancel"]);
    // ずれがなければ allowed は出さない
    let ok: Value = serde_json::json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "states": [ { "status": [["o1", "Unpaid"]], "refunded": [] } ]
    });
    let (status, v) = trace_status(&model, &text, &ok);
    assert_eq!(status, "conforms");
    assert!(v["result"].get("allowed").is_none());
}

// ---- 2. シミュレーション ----

#[test]
fn simulation_is_deterministic_and_seeds_differ() {
    let text = example_text("order.uso");
    let model = load("order.uso", &text);
    let opts = |seed| SimOptions {
        runs: 6,
        steps: 12,
        seed,
        collect_cases: true,
        rejects_per_run: 2,
        ..SimOptions::default()
    };
    let a = json_of(&sim(&model, &text, &opts(5)));
    let b = json_of(&sim(&model, &text, &opts(5)));
    assert_eq!(a, b, "同じ種は同じ結果");
    let c = json_of(&sim(&model, &text, &opts(6)));
    assert_ne!(a["cases"], c["cases"], "違う種は違う実行");
    assert_eq!(a["bounds"]["generator"], "splitmix64");
    assert_eq!(a["bounds"]["complete"], false);
}

#[test]
fn counter_overflow_is_found_only_by_a_long_run() {
    let text = counter_text();
    let model = load("counter.uso", &text);
    // 15 回の操作が要る: 14 回までなら見つからない
    let short = sim(
        &model,
        &text,
        &SimOptions {
            runs: 5,
            steps: 14,
            scope: 1,
            ..SimOptions::default()
        },
    );
    assert_eq!(short.status, "no_violation_found");
    assert!(short.result.as_ref().unwrap().violation.is_none());
    let long = sim(
        &model,
        &text,
        &SimOptions {
            runs: 5,
            steps: 40,
            scope: 1,
            ..SimOptions::default()
        },
    );
    assert_eq!(long.status, "violation");
    let v = long.result.as_ref().unwrap().violation.as_ref().unwrap();
    assert_eq!(
        (v.kind, v.name.as_str(), v.state),
        ("assert", "Never15", 15)
    );
    assert_eq!(v.actions.len(), 15);
    // 反例は trace に渡せて、仕様どおり（assert は trace の対象ではない）
    let (status, _) = trace_status(&model, &text, &v.log.0);
    assert_eq!(status, "conforms");
    // 最後の状態で、評価器でも P が偽
    let r = resolve(&model, &v.log.0).unwrap();
    let last = r.states.last().unwrap();
    let mut ev = Evaluator::new(&model, last);
    let body = match &model.asserts[0].body.kind {
        uso800_core::model::TExprKind::Always(inner) => inner,
        _ => panic!("always の形"),
    };
    assert!(!ev.eval_bool(body).unwrap());
    // 再現: run_seed で、その実行だけをもう一度
    let again = sim(
        &model,
        &text,
        &SimOptions {
            runs: 1,
            steps: 40,
            scope: 1,
            seed: v.run_seed,
            ..SimOptions::default()
        },
    );
    let v2 = again.result.as_ref().unwrap().violation.as_ref().unwrap();
    assert_eq!(v2.log, v.log);
}

const OVERFLOW_INV: &str = "
enum Bit { O, I }
one sig C { var b0: one Bit, var b1: one Bit }
init { C.b0 = O  C.b1 = O }
invariant NotFull { not (C.b0 = I and C.b1 = I) }
action inc0[c: C] { c.b0 = O  c.b0' = I }
action inc1[c: C] { c.b0 = I  c.b1 = O  c.b0' = O  c.b1' = I }
action inc2[c: C] { c.b0 = I  c.b1 = I  c.b0' = O  c.b1' = O }
";

#[test]
fn invariant_claim_vs_assume() {
    let model = load("inv.uso", OVERFLOW_INV);
    let mk = |inv| SimOptions {
        runs: 3,
        steps: 20,
        scope: 1,
        invariants: inv,
        ..SimOptions::default()
    };
    // claim: action が invariant を壊す。最後の状態の invariant だけがずれとして出る
    let r = sim(&model, OVERFLOW_INV, &mk(SimInvariants::Claim));
    assert_eq!(r.status, "violation", "{:?}", json_of(&r)["diagnostics"]);
    let v = r.result.as_ref().unwrap().violation.as_ref().unwrap();
    assert_eq!(
        (v.kind, v.name.as_str()),
        ("invariant", "invariant NotFull")
    );
    assert_eq!(v.state, 3);
    let (status, j) = trace_status(&model, OVERFLOW_INV, &v.log.0);
    assert_eq!(status, "diverges");
    let d = &j["result"]["divergence"];
    assert_eq!(
        (d["kind"].as_str(), d["state"].as_u64()),
        (Some("invariant"), Some(3))
    );
    assert_eq!(j["result"]["later_count"], 0);
    // assume: invariant を壊す操作は進めない。行き止まりで終わり、反例は出ない
    let r = sim(&model, OVERFLOW_INV, &mk(SimInvariants::Assume));
    assert_eq!(r.status, "no_violation_found");
    let st = &r.result.as_ref().unwrap().stats;
    assert!(st.blocked > 0, "壊す操作を選び直した");
    assert_eq!(
        st.ended.0.iter().find(|(k, _)| k == "deadlock").unwrap().1,
        3
    );
}

#[test]
fn holding_property_reports_what_was_explored() {
    let text = example_text("order.uso");
    let model = load("order.uso", &text);
    let r = sim(
        &model,
        &text,
        &SimOptions {
            runs: 30,
            steps: 25,
            seed: 11,
            observations: vec![],
            ..SimOptions::default()
        },
    );
    assert_eq!(r.status, "no_violation_found");
    let j = json_of(&r);
    assert_eq!(j["bounds"]["complete"], false);
    let res = &j["result"];
    assert!(res["violation"].is_null());
    assert_eq!(res["stats"]["runs_done"], 30);
    assert!(res["stats"]["steps_total"].as_u64().unwrap() > 0);
    assert!(res["stats"]["distinct_states"].as_u64().unwrap() > 1);
    assert!(res["stats"]["distinct_states"].as_u64() <= res["stats"]["states_total"].as_u64());
    // ShippedIsFinal は `always P` の P が未来の演算子（`always`）を含むので、活性の EveryOrderShips と同じく飛ばす
    assert_eq!(res["checked"]["asserts"], serde_json::json!([]));
    assert_eq!(
        res["checked"]["skipped"].as_array().unwrap().len(),
        2,
        "活性と、P が未来の演算子を含む assert は調べない"
    );
    assert!(
        res["note"]
            .as_str()
            .unwrap()
            .contains("成り立つとは言えません")
    );
}

#[test]
fn every_simulated_run_is_a_valid_trace() {
    // 作ったトレースを accept のケースとして出し、`trace` に渡すと、すべて conforms。
    // reject（step）のケースは、再生すると期待どおりずれる（`simulate_json` が自己検査する。ここでも読み直す）
    let text = example_text("order.uso");
    let model = load("order.uso", &text);
    let r = sim(
        &model,
        &text,
        &SimOptions {
            runs: 25,
            steps: 20,
            seed: 99,
            collect_cases: true,
            rejects_per_run: 3,
            ..SimOptions::default()
        },
    );
    assert_ne!(r.status, "internal_error");
    let mut accepts = 0;
    let mut rejects = 0;
    for c in &r.cases {
        if c.0["expect"] == "accept" {
            accepts += 1;
            assert_eq!(trace_status(&model, &text, &c.0).0, "conforms");
        } else {
            rejects += 1;
            let replay = uso800_core::run::testgen::replay_reject_step(&c.0).unwrap();
            assert_eq!(trace_status(&model, &text, &c.0).0, "conforms");
            assert_eq!(trace_status(&model, &text, &replay).0, "diverges");
        }
    }
    assert_eq!(accepts, 25);
    assert!(rejects > 10, "{rejects}");
}

#[test]
fn observations_count_reaching_runs() {
    let text = example_text("order.uso");
    let model = load("order.uso", &text);
    let l = typeck::load("order.uso", &text);
    let obs = |e: &str| {
        uso800_core::run::simulate::compile_observation(&l.parsed.file, &text, e)
            .unwrap_or_else(|d| panic!("{d:?}"))
    };
    let r = sim(
        &model,
        &text,
        &SimOptions {
            runs: 20,
            steps: 15,
            observations: vec![
                obs("some o: Order | o.status = Shipped"),
                obs("some o: Order | o.status = Shipped and o.status = Cancelled"),
            ],
            ..SimOptions::default()
        },
    );
    let o = &r.result.as_ref().unwrap().observations;
    assert!(o[0].runs_reached > 0 && !o[0].never, "{o:?}");
    assert!(o[0].first_state.unwrap() >= 2);
    assert!(o[1].never && o[1].runs_reached == 0 && o[1].first_state.is_none());
    assert!(
        uso800_core::run::simulate::compile_observation(&l.parsed.file, &text, "#Order").is_err()
    );
}

#[test]
fn unsupported_and_empty_cases() {
    // action のない仕様
    let t = "sig A { r: set A }";
    let m = load("s.uso", t);
    assert_eq!(sim(&m, t, &SimOptions::default()).status, "unsupported");
    // 初期状態がない仕様
    let t = "sig A { var x: one A }\ninit { some a: A | a.x != a and a.x = a }\naction t[a: A] { a.x' = a.x }";
    let m = load("e.uso", t);
    assert_eq!(sim(&m, t, &SimOptions::default()).status, "unsat");
}

/// ファジングで見つけたバグ: 知らない assert の名前や 0 の runs・steps・scope は、使う側の指定の誤りで、
/// `internal_error`（E0900。CLI の終了コード 70）ではなく `unsupported` で返す。
#[test]
fn bad_simulate_options_are_not_internal_errors() {
    let text = "enum C { A, B }\none sig S { var v: one C }\ninit { S.v = A }\naction to_b { S.v = A\n S.v' = B }\nassert Never { always S.v = A }\n";
    let model = load("spec.uso", text);
    for opts in [
        SimOptions {
            asserts: Some(vec!["Missing".into()]),
            ..SimOptions::default()
        },
        SimOptions {
            runs: 0,
            ..SimOptions::default()
        },
        SimOptions {
            steps: 0,
            ..SimOptions::default()
        },
        SimOptions {
            scope: 0,
            ..SimOptions::default()
        },
    ] {
        let r = json_of(&sim(&model, text, &opts));
        assert_eq!(r["status"], "unsupported", "{r}");
    }
    // 正しい名前なら調べられる
    let ok = SimOptions {
        asserts: Some(vec!["Never".into()]),
        ..SimOptions::default()
    };
    assert_eq!(json_of(&sim(&model, text, &ok))["status"], "violation");
}

// B9（Round 25）: `--bits` で回したシミュレーションの違反のログに `bits` が書かれ、trace に渡すと同じ幅で読む
// （書かないと、4 bits に収まらない 12 が E0704 になっていた）
#[test]
fn violation_log_keeps_a_non_default_bit_width() {
    let text = "one sig C { var n: one Int }\ninit { C.n = 0 }\naction inc { C.n' = plus[C.n, 1] }\nassert Never12 { always C.n != 12 }\n";
    let model = load("bits.uso", text);
    let r = sim(
        &model,
        text,
        &SimOptions {
            runs: 3,
            steps: 20,
            scope: 1,
            bits: Some(6),
            ..SimOptions::default()
        },
    );
    assert_eq!(r.status, "violation", "{:?}", json_of(&r)["diagnostics"]);
    let v = r.result.as_ref().unwrap().violation.as_ref().unwrap();
    assert_eq!(v.state, 12);
    assert_eq!(v.log.0["bits"], 6, "{}", v.log.0);
    let (status, j) = trace_status(&model, text, &v.log.0);
    assert_eq!(status, "conforms", "{j:#}");
}
