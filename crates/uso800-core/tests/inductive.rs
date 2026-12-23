//! `check inductive`（帰納性の検査、Round 12 の実装 [案]）。
//!
//! `tests/inductive/*.uso` の先頭の `// expect: a, b` は、コマンドを並べた順のステータス。
//! `// phase: 1=step, 3=base` は、`violation` のコマンド番号 = CTI が見つかる段階。
//! どのコマンドも、対称性の除去が有効でも無効でも同じ答えになること、CTI は評価器で検算できることを確かめる。

mod common;

use common::{expectations, json_of};
use uso800_core::model::Model;
use uso800_core::result::status_of_meta;
use uso800_core::run::{Outcome, OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::trace::InductivePhase;
use uso800_core::typeck;

fn source(name: &str) -> String {
    let path = format!("{}/tests/inductive/{name}.uso", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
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

fn phases(src: &str) -> Vec<(usize, String)> {
    let Some(line) = src.lines().find_map(|l| l.strip_prefix("// phase:")) else {
        return Vec::new();
    };
    line.split(',')
        .map(|p| {
            let (i, n) = p.trim().split_once('=').unwrap();
            (i.trim().parse().unwrap(), n.trim().to_string())
        })
        .collect()
}

fn solve(model: &Model, i: usize) -> (&'static str, Outcome) {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    (status_of_meta(&p.meta, &o.kind).as_str(), o)
}

/// CTI のトレースを取り出し、評価器だけで検算する（`p.verify_trace`）。段階を返す。
fn cti_phase(model: &Model, i: usize, o: &Outcome) -> InductivePhase {
    let OutcomeKind::Sat(s) = &o.kind else {
        panic!("CTI があるはず: {:?}", o.kind);
    };
    let t = s.trace.as_deref().expect("CTI はトレース");
    let phase = t.inductive.expect("inductive の印がある");
    assert!(t.finite());
    assert!(!t.deadlock);
    assert_eq!(
        t.states.len(),
        match phase {
            InductivePhase::Base => 1,
            InductivePhase::Step => 2,
        }
    );
    let p = prepare_command(model, i).unwrap();
    let v = p.verify_trace(Some(t), &s.params).unwrap();
    assert!(v.ok, "評価器の検算に失敗: {}", v.reason);
    // ステップは操作で説明されている（stutter・不明ではない）
    if phase == InductivePhase::Step {
        assert!(matches!(
            t.steps[0],
            uso800_core::trace::Step::Action { .. }
        ));
    }
    phase
}

fn run_file(name: &str) {
    let src = source(name);
    assert!(
        src.lines().any(|l| l.starts_with("// known:")),
        "{name}: `// known:` がありません"
    );
    let model = load(name, &src);
    let want = expectations(&src);
    assert_eq!(want.len(), model.commands.len(), "{name}: expect の数");
    let phases = phases(&src);
    let (on, off) = (with_symmetry(&model, true), with_symmetry(&model, false));
    for (i, w) in want.iter().enumerate() {
        for (m, tag) in [(&on, "有効"), (&off, "無効")] {
            let (st, o) = solve(m, i);
            assert_eq!(st, w, "{name} コマンド {i}: 対称性の除去が{tag}のとき");
            assert!(
                !matches!(o.kind, OutcomeKind::Internal(_)),
                "{name} コマンド {i}: 自己検査に失敗 {:?}",
                o.kind
            );
            if st == "violation" {
                let want_phase = phases
                    .iter()
                    .find(|(j, _)| *j == i)
                    .unwrap_or_else(|| panic!("{name} コマンド {i}: phase がありません"))
                    .1
                    .clone();
                // `check Foo`（帰納性ではない）の violation は対象外。inductive のものだけ
                let p = prepare_command(m, i).unwrap();
                if p.meta.inductive {
                    assert_eq!(
                        cti_phase(m, i, &o).as_str(),
                        want_phase,
                        "{name} コマンド {i}: 段階（対称性の除去が{tag}）"
                    );
                }
            }
        }
    }
}

#[test]
fn order_refund_needs_strengthening() {
    run_file("order_refund");
}

#[test]
fn evaluator_rejects_a_tampered_cti() {
    let src = source("mutex");
    let model = load("mutex", &src);
    let (_, o) = solve(&model, 1);
    let OutcomeKind::Sat(s) = &o.kind else {
        panic!("CTI があるはず");
    };
    let t = s.trace.as_deref().unwrap();
    let p = prepare_command(&model, 1).unwrap();
    // 状態を入れ替える（遷移も「P が破れる」も合わなくなる）
    let mut swapped = t.clone();
    swapped.states.reverse();
    assert!(!p.verify_trace(Some(&swapped), &s.params).unwrap().ok);
    // 段階の印を外す（通常の check の検算になり、不成立）
    let mut base = t.clone();
    base.states.truncate(1);
    base.inductive = Some(InductivePhase::Step);
    assert!(!p.verify_trace(Some(&base), &s.params).unwrap().ok);
}

#[test]
fn mutex_inductive_strengthened_and_base() {
    run_file("mutex");
}

#[test]
fn invariant_is_assumed_in_both_states() {
    run_file("mutex_inv");
}

#[test]
fn vacuous_inductive_is_ok_with_warning() {
    run_file("vacuous");
    let src = source("vacuous");
    let model = load("vacuous", &src);
    let j = json_of(&model, "vacuous.uso", &src, 0);
    assert_eq!(j["status"], "ok");
    let codes: Vec<&str> = j["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"E0331"), "{codes:?}");
}

#[test]
fn json_shape_of_cti_and_of_inductive() {
    let src = source("mutex");
    let model = load("mutex", &src);
    // step の CTI
    let j = json_of(&model, "mutex.uso", &src, 1);
    assert_eq!(j["status"], "violation");
    assert_eq!(j["command"]["kind"], "check");
    assert_eq!(j["command"]["name"], "Mutex");
    assert_eq!(j["result"]["inductive"]["phase"], "step");
    assert_eq!(
        j["result"]["inductive"]["checked"],
        serde_json::json!(["base", "step"])
    );
    let t = &j["result"]["trace"];
    assert!(t["loop_to"].is_null());
    assert!(t.get("loop_action").is_none());
    assert_eq!(t["states"].as_array().unwrap().len(), 2);
    assert_eq!(t["states"][1]["action"]["name"], "enter");
    assert!(
        j["result"]["violation"]["hint"]
            .as_str()
            .unwrap()
            .contains("帰納的")
    );
    assert!(j["bounds"]["steps"].is_null());
    // base の CTI は状態 1 つで、step は調べていない
    let j = json_of(&model, "mutex.uso", &src, 3);
    assert_eq!(j["result"]["inductive"]["phase"], "base");
    assert_eq!(
        j["result"]["inductive"]["checked"],
        serde_json::json!(["base"])
    );
    assert_eq!(j["result"]["trace"]["states"].as_array().unwrap().len(), 1);
    // 範囲内で帰納的
    let j = json_of(&model, "mutex.uso", &src, 2);
    assert_eq!(j["status"], "ok");
    assert!(j["result"]["inductive"]["phase"].is_null());
    assert_eq!(
        j["result"]["inductive"]["checked"],
        serde_json::json!(["base", "step"])
    );
    assert!(j["result"]["core"].is_object());
    // 帰納的でない `check`（通常の check）には inductive がない
    let j = json_of(&model, "mutex.uso", &src, 0);
    assert!(j["result"].get("inductive").is_none() || j["result"]["inductive"].is_null());
}

#[test]
fn check_before_assert_is_fine_and_name_clash_is_allowed() {
    // `check inductive` を表明より前に書いても、`inductive` という名前の表明も使える
    let src = "sig A { var f: lone A }\n\
               check inductive inductive for 2\n\
               check inductive for 2\n\
               assert inductive { always (all a: A | lone a.f) }\n";
    let model = load("t", src);
    assert_eq!(model.commands.len(), 2);
    let (s0, _) = solve(&model, 0);
    let (s1, _) = solve(&model, 1);
    assert_eq!(s0, "ok");
    assert_eq!(s1, "ok");
}
