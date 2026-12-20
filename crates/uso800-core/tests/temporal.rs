//! 時相の検査。`tests/temporal_specs/*.uso` の小さな仕様（先頭の `// expect:` がコマンドごとのステータス）と、
//! `examples/order.uso`、結果 JSON の形、トレースの検算。

mod common;

use common::{expectations, json_of, result_of};
use uso800_core::eval::Evaluator;
use uso800_core::model::Model;
use uso800_core::result::{SourceInfo, Status, Timing, build_result_with};
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> (Model, Vec<uso800_syntax::Diagnostic>) {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    (l.model.unwrap(), l.diagnostics)
}

fn example(name: &str) -> (String, String) {
    let path = format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
    (name.to_string(), std::fs::read_to_string(path).unwrap())
}

#[test]
fn temporal_specs_match_their_expectations() {
    let dir = format!("{}/tests/temporal_specs", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    assert!(files.len() >= 10, "仕様が少なすぎます: {}", files.len());
    let mut failures = Vec::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let (model, _) = load(&name, &src);
        let want = expectations(&src);
        if want.len() != model.commands.len() {
            failures.push(format!(
                "{name}: 期待 {} 個、コマンド {} 個",
                want.len(),
                model.commands.len()
            ));
            continue;
        }
        for (i, w) in want.iter().enumerate() {
            let r = result_of(&model, &name, &src, i);
            let got = r.status.as_str();
            if got != w {
                failures.push(format!(
                    "{name} コマンド {i}: 期待 {w}、結果 {got} {:?}",
                    r.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()
                ));
            }
            if r.bounds.steps.is_none() {
                failures.push(format!("{name} コマンド {i}: bounds.steps がありません"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn order_uso_commands() {
    let (name, src) = example("order.uso");
    let (model, _) = load(&name, &src);
    let want = [Status::Ok, Status::Violation, Status::Deadlock, Status::Sat];
    for (i, w) in want.iter().enumerate() {
        let r = result_of(&model, &name, &src, i);
        assert_eq!(r.status, *w, "コマンド {i}: {:?}", r.diagnostics);
    }
}

#[test]
fn order_violation_trace_is_confirmed_by_the_evaluator() {
    let (name, src) = example("order.uso");
    let (model, _) = load(&name, &src);
    let p = prepare_command(&model, 1).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let OutcomeKind::Sat(solved) = &o.kind else {
        panic!("反例が見つかるはず: {:?}", o.kind);
    };
    let trace = solved.trace.as_ref().expect("トレースがあるはず");
    let mut ev = Evaluator::for_trace(&model, trace);
    assert_eq!(
        ev.check_trace(p.bounds().unwrap(), false).unwrap(),
        None,
        "構造・不変条件・init・遷移が成り立つ"
    );
    // 性質（assert の本体）は状態 0 で破れている
    ev.set_time(0);
    assert!(!ev.eval_bool(&model.asserts[1].body).unwrap());
    // どの注文も Shipped にならない
    let shipped = model.find_sig("Shipped").unwrap();
    let status = model.find_fields("status")[0];
    for st in &trace.states {
        let atoms = st.members(shipped);
        assert!(
            st.fields[status.index()]
                .iter()
                .all(|t| !atoms.contains(&t[1]))
        );
    }
    // 反例は最短（状態 1 つ: 何も起きずに繰り返す）
    assert_eq!(trace.states.len(), 1);
    assert_eq!(trace.loop_to, 0);
}

#[test]
fn order_deadlock_trace_is_confirmed_by_the_evaluator() {
    let (name, src) = example("order.uso");
    let (model, _) = load(&name, &src);
    let p = prepare_command(&model, 2).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let OutcomeKind::Sat(solved) = &o.kind else {
        panic!("行き止まりが見つかるはず: {:?}", o.kind);
    };
    let trace = solved.trace.as_ref().unwrap();
    assert!(trace.deadlock);
    let mut ev = Evaluator::for_trace(&model, trace);
    assert_eq!(ev.check_trace(p.bounds().unwrap(), true).unwrap(), None);
    // 最後の状態ではどの操作も実行できない（ガードの近似で）
    let last = trace.states.len() - 1;
    for ai in 0..model.actions.len() {
        assert!(!ev.action_enabled(ai, last).unwrap());
    }
    // 空っぽの世界ではない最短の道: pay → ship
    assert_eq!(trace.states.len(), 3);
}

#[test]
fn trace_json_shape() {
    let (name, src) = example("order.uso");
    let (model, _) = load(&name, &src);
    // run: pay → ship のトレース
    let v = json_of(&model, &name, &src, 3);
    assert_eq!(v["status"], "sat");
    assert_eq!(v["bounds"]["steps"], 5);
    assert!(v["result"]["instance"].is_null());
    let t = &v["result"]["trace"];
    assert!(t["static"]["atoms"].is_array());
    assert!(t["static"]["relations"].is_array());
    assert!(t["loop_to"].is_u64());
    let states = t["states"].as_array().unwrap();
    assert!(states.len() >= 3);
    // 状態 0: relations があり changes はない。action は null
    assert!(states[0]["relations"].is_array());
    assert!(states[0].get("changes").is_none());
    assert!(states[0]["action"].is_null());
    // 状態 1 以降: changes があり relations はない
    for st in &states[1..] {
        assert!(st["changes"].is_array());
        assert!(st.get("relations").is_none());
    }
    let a1 = &states[1]["action"];
    assert_eq!(a1["name"], "pay");
    assert!(a1["args"]["o"].is_array());
    let c = &states[1]["changes"][0];
    assert_eq!(c["relation"], "status");
    assert_eq!(c["removed"].as_array().unwrap().len(), 1);
    assert_eq!(c["added"].as_array().unwrap().len(), 1);
    assert_eq!(states[2]["action"]["name"], "ship");
    // 反例: violation の details
    let v = json_of(&model, &name, &src, 1);
    assert_eq!(v["status"], "violation");
    let viol = &v["result"]["violation"];
    assert_eq!(viol["property"], "EveryOrderShips");
    assert_eq!(viol["witness"]["o"].as_array().unwrap().len(), 1);
    let sub = viol["subterms"].as_array().unwrap();
    assert!(!sub.is_empty());
    assert_eq!(sub[0]["expr"], "o.status = Shipped");
    let vals = sub[0]["values_by_state"].as_array().unwrap();
    assert_eq!(
        vals.len(),
        v["result"]["trace"]["states"].as_array().unwrap().len()
    );
    assert!(vals.iter().all(|b| b == false));
    assert!(
        viol["hint"]
            .as_str()
            .unwrap()
            .contains("Shipped にならない")
    );
    // stutter は args なし
    assert_eq!(v["result"]["trace"]["loop_action"]["name"], "stutter");
    // deadlock: loop_to は null
    let v = json_of(&model, &name, &src, 2);
    assert_eq!(v["status"], "deadlock");
    assert!(v["result"]["trace"]["loop_to"].is_null());
    assert!(v["result"].get("violation").is_none());
}

#[test]
fn warnings_are_included_in_diagnostics() {
    let name = "frame_full.uso";
    let path = format!("{}/tests/temporal_specs/{name}", env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(path).unwrap();
    let loaded = typeck::load(name, &src);
    let model = loaded.model.as_ref().unwrap();
    let p = prepare_command(model, 0).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let r = build_result_with(
        &p,
        &o,
        &SourceInfo {
            file: name,
            text: &src,
        },
        "batsat",
        Timing::default(),
        &loaded.diagnostics,
    );
    assert!(
        r.diagnostics.iter().any(|d| d.code == "E0410"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn shortest_trace_is_reported() {
    // 3 状態必要（R → G → B）。steps を 8 にしても、最短の 3 状態で返る
    let spec = "enum Color { R, G, B }
one sig L { var c: one Color }
run { L.c = R and after L.c = G and after after L.c = B } for 8 steps";
    let (model, _) = load("t.uso", spec);
    let v = json_of(&model, "t.uso", spec, 0);
    assert_eq!(v["status"], "sat");
    assert_eq!(v["bounds"]["steps"], 8);
    assert_eq!(v["result"]["trace"]["states"].as_array().unwrap().len(), 3);
}

#[test]
fn default_steps_is_ten() {
    let spec = "enum Color { R, G }
one sig L { var c: one Color }
check { always L.c = R }";
    let (model, _) = load("t.uso", spec);
    let v = json_of(&model, "t.uso", spec, 0);
    assert_eq!(v["bounds"]["steps"], 10);
}

#[test]
fn static_specs_have_no_steps() {
    let (name, src) = example("perm.uso");
    let (model, _) = load(&name, &src);
    let v = json_of(&model, &name, &src, 0);
    assert!(v["bounds"]["steps"].is_null());
    assert!(v["result"]["trace"].is_null());
}

#[test]
fn var_sig_membership_is_in_the_trace() {
    let name = "var_sigs.uso";
    let src = std::fs::read_to_string(format!(
        "{}/tests/temporal_specs/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let (model, _) = load(name, &src);
    let v = json_of(&model, name, &src, 0);
    assert_eq!(v["status"], "sat");
    let states = v["result"]["trace"]["states"].as_array().unwrap();
    let rels = states[0]["relations"].as_array().unwrap();
    let sess = rels.iter().find(|r| r["name"] == "Session").unwrap();
    assert_eq!(sess["arity"], 1);
    assert!(sess["tuples"].as_array().unwrap().is_empty());
    // 状態 1 以降のどこかで Session が増える
    let appears = states[1..].iter().any(|st| {
        st["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["relation"] == "Session" && !c["added"].as_array().unwrap().is_empty())
    });
    assert!(appears, "{states:?}");
    // 原子は static.atoms に全部ある
    let atoms = v["result"]["trace"]["static"]["atoms"].as_array().unwrap();
    assert!(atoms.iter().any(|a| a["sig"] == "Session"));
}

#[test]
fn hint_names_the_action_before_the_dead_end() {
    // キャンセルされた注文は、あとから出荷されない
    let spec = "enum S { Unpaid, Paid, Shipped, Cancelled }
sig Order { var status: one S }
init { all o: Order | o.status = Unpaid }
action pay[o: Order] { o.status = Unpaid  o.status' = Paid }
action ship[o: Order] { o.status = Paid  o.status' = Shipped }
action cancel[o: Order] { o.status in Unpaid + Paid  o.status' = Cancelled }
check { all o: Order | (eventually o.status = Cancelled) implies eventually o.status = Shipped }
  for 1 Order, 5 steps";
    let (model, _) = load("t.uso", spec);
    let v = json_of(&model, "t.uso", spec, 0);
    assert_eq!(v["status"], "violation");
    assert_eq!(
        v["result"]["violation"]["hint"],
        "Order$0 は state 1 で cancel されたあと、Shipped になりません"
    );
    let states = v["result"]["trace"]["states"].as_array().unwrap();
    assert_eq!(states.len(), 2);
    assert_eq!(states[1]["action"]["name"], "cancel");
    assert_eq!(states[1]["action"]["args"]["o"][0], "Order$0");
    // 部分式: 前提と結論の、状態ごとの値
    let sub = v["result"]["violation"]["subterms"].as_array().unwrap();
    assert_eq!(sub.len(), 2);
    assert_eq!(sub[0]["values_by_state"], serde_json::json!([true, true]));
    assert_eq!(sub[1]["values_by_state"], serde_json::json!([false, false]));
}
