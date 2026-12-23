//! 次の解（`solve_many`、`--next`）と unsat core（`Outcome::core`、結果 JSON の `result.core`、警告 E0331）。

use serde_json::Value;
use uso800_core::model::Model;
use uso800_core::result::{
    SolutionJson, SourceInfo, Status, Timing, build_result, build_result_nth, test_passes,
};
use uso800_core::run::{
    CoreInfo, MINIMIZE_LIMIT, Outcome, OutcomeKind, Solved, prepare_command, prepare_test,
};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

/// 対称性の除去を切ったモデル（同型な解も数えるテスト用）。
fn plain(model: &Model) -> Model {
    let mut m = model.clone();
    m.options.symmetry = false;
    m
}

fn example(name: &str) -> (String, String) {
    let path = format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
    (name.to_string(), std::fs::read_to_string(path).unwrap())
}

/// コマンド `i` で、互いに異なる解を最大 `max` 個探す。返すのは（結果、これ以上ないと確かめられたか）。
fn many(model: &Model, i: usize, max: usize) -> (Vec<Outcome>, bool) {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let mut out = Vec::new();
    let exhausted = p.solve_many(&mut b, max, |o| out.push(o));
    (out, exhausted)
}

fn solved(o: &Outcome) -> &Solved {
    match &o.kind {
        OutcomeKind::Sat(s) => s,
        k => panic!("解のはず: {k:?}"),
    }
}

/// 解の「形」（sig の所属・フィールドの値・時相ならループ先）。違う解は違う形になる。
fn shape(s: &Solved) -> String {
    match &s.trace {
        Some(t) => format!(
            "{:?}|{}",
            t.states
                .iter()
                .map(|x| (&x.sig_members, &x.fields))
                .collect::<Vec<_>>(),
            t.loop_to
        ),
        None => format!("{:?}", (&s.instance.sig_members, &s.instance.fields)),
    }
}

fn assert_all_distinct(outs: &[Outcome]) {
    let shapes: Vec<String> = outs.iter().map(|o| shape(solved(o))).collect();
    let set: std::collections::BTreeSet<&String> = shapes.iter().collect();
    assert_eq!(set.len(), shapes.len(), "同じ解が重複しています");
}

fn core_of(model: &Model, name: &str, src: &str, i: usize) -> Value {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let r = build_result(
        &p,
        &o,
        &SourceInfo {
            file: name,
            text: src,
        },
        "batsat",
        Timing::default(),
    );
    serde_json::to_value(r).unwrap()
}

fn decls(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x["decl"].as_str().unwrap().to_string())
        .collect()
}

fn has_code(v: &Value, code: &str) -> bool {
    v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == code)
}

// ---- 次の解 ----

#[test]
fn one_sig_only_has_a_single_solution() {
    let src = "one sig A {}\nrun {} for 3\n";
    let m = load("one.uso", src);
    let (outs, exhausted) = many(&m, 0, 5);
    assert_eq!(outs.len(), 1);
    assert!(exhausted);
}

#[test]
fn subsets_of_two_atoms_give_four_distinct_solutions() {
    // 同型な解も数えるので、対称性の除去は切る（有効なときの数は次のテスト）
    let src = "sig Item {}\none sig S { items: set Item }\nrun {} for exactly 2 Item\n";
    let m = plain(&load("subsets.uso", src));
    let (outs, exhausted) = many(&m, 0, 10);
    assert_eq!(outs.len(), 4, "2 atom の部分集合は 4 つ");
    assert!(exhausted);
    assert_all_distinct(&outs);
    // 求めた数で止まる
    let (outs, exhausted) = many(&m, 0, 3);
    assert_eq!(outs.len(), 3);
    assert!(!exhausted);
    assert_all_distinct(&outs);
    // max = 1 は最初の解だけ（solve と同じ）
    let (outs, exhausted) = many(&m, 0, 1);
    assert_eq!(outs.len(), 1);
    assert!(!exhausted);
}

#[test]
fn symmetry_removes_isomorphic_solutions_from_the_enumeration() {
    // Item を入れ替えた解は同型。2 atom の部分集合 4 つのうち、{a0} と {a1} は同型なので 3 つになる
    let src = "sig Item {}\none sig S { items: set Item }\nrun {} for exactly 2 Item\n";
    let m = load("subsets.uso", src);
    let (outs, exhausted) = many(&m, 0, 10);
    assert_eq!(
        outs.len(),
        3,
        "{{}}・{{1 つ}}・{{2 つ}} の 3 つ（同型な解は除かれる）"
    );
    assert!(exhausted);
    assert_all_distinct(&outs);
    // 切れば 4 つ
    assert_eq!(many(&plain(&m), 0, 10).0.len(), 4);
}

#[test]
fn sig_membership_counts_as_a_difference() {
    // sig の所属だけが違う解（フィールドなし）: 部分集合 4 つ（対称性の除去を切った数）
    let src = "sig A {}\nrun {} for exactly 0 A\nrun {} for 2 A\n";
    let m = plain(&load("members.uso", src));
    assert_eq!(many(&m, 0, 5).0.len(), 1);
    let (outs, exhausted) = many(&m, 1, 10);
    assert_eq!(outs.len(), 4);
    assert!(exhausted);
    assert_all_distinct(&outs);
}

#[test]
fn check_counterexamples_are_enumerated_too() {
    // 反例は 2 つ以上ある（A が 2 つのとき、どちらの atom が反例でもよい）
    let src =
        "sig A { r: lone A }\nassert Total { all a: A | some a.r }\ncheck Total for exactly 2 A\n";
    let m = load("cex.uso", src);
    let (outs, _) = many(&m, 0, 6);
    assert!(outs.len() >= 2, "{}", outs.len());
    assert_all_distinct(&outs);
    for o in &outs {
        assert!(matches!(o.kind, OutcomeKind::Sat(_)));
    }
}

#[test]
fn temporal_run_enumerates_with_shortest_length() {
    // 最短（1 状態）に縮めた長さで、v の値が違う 2 つの解
    let src = "enum C { A, B }\none sig S { var v: one C }\nrun {} for 3 steps\n";
    let m = load("t.uso", src);
    let (outs, exhausted) = many(&m, 0, 5);
    assert_eq!(outs.len(), 2, "1 状態のラッソは v = A と v = B の 2 つ");
    assert!(exhausted);
    assert_all_distinct(&outs);
    for o in &outs {
        let t = solved(o).trace.as_ref().unwrap();
        assert_eq!(t.states.len(), 1, "同じ長さ（最短）で探す");
    }
}

#[test]
fn temporal_run_with_a_unique_trace_has_one_solution() {
    let src = "enum C { A, B }\none sig S { var v: one C }\ninit { S.v = A }\n\
               action to_b { S.v = A\n S.v' = B }\nrun { eventually S.v = B } for 3 steps\n";
    let m = load("t1.uso", src);
    let (outs, exhausted) = many(&m, 0, 5);
    assert_eq!(outs.len(), 1);
    assert!(exhausted);
}

#[test]
fn every_solution_is_self_checked() {
    // solve_many は自己検査（評価器での検算）をすべての解に行う。失敗すれば Internal になる
    let src = "sig A { r: set A }\nrun { some r } for 2\n";
    let m = load("s.uso", src);
    let (outs, _) = many(&m, 0, 50);
    assert!(outs.len() > 3);
    for o in &outs {
        assert!(matches!(o.kind, OutcomeKind::Sat(_)), "{:?}", o.kind);
        let p = prepare_command(&m, 0).unwrap();
        let s = solved(o);
        assert!(p.verify(&s.instance, &s.params).unwrap().ok);
    }
    assert_all_distinct(&outs);
}

#[test]
fn unsat_first_result_stops_at_once() {
    let src = "sig A {}\nrun { some A and no A } for 2\n";
    let m = load("u.uso", src);
    let (outs, exhausted) = many(&m, 0, 5);
    assert_eq!(outs.len(), 1);
    assert!(matches!(outs[0].kind, OutcomeKind::Unsat));
    assert!(!exhausted);
}

#[test]
fn solution_field_is_in_the_json() {
    let src = "sig Item {}\none sig S { items: set Item }\nrun {} for exactly 2 Item\n";
    let m = load("j.uso", src);
    let p = prepare_command(&m, 0).unwrap();
    let mut b = BatSatBackend::new();
    let mut vs = Vec::new();
    let mut n = 0;
    p.solve_many(&mut b, 3, |o| {
        n += 1;
        let r = build_result_nth(
            &p,
            &o,
            &SourceInfo {
                file: "j.uso",
                text: src,
            },
            "batsat",
            Timing::default(),
            &[],
            Some(SolutionJson {
                index: n,
                of_requested: 3,
                exhausted: false,
                timed_out: false,
            }),
        );
        vs.push(serde_json::to_value(r).unwrap());
    });
    assert_eq!(vs.len(), 3);
    for (i, v) in vs.iter().enumerate() {
        assert_eq!(v["status"], "sat");
        assert_eq!(v["solution"]["index"], i + 1);
        assert_eq!(v["solution"]["of_requested"], 3);
    }
    // solution を渡さなければ欄ごと出ない
    let plain = core_of(&m, "j.uso", src, 0);
    assert!(plain.get("solution").is_none());
}

// ---- unsat core ----

#[test]
fn perm_cycle_impossible_has_no_role_cycle_in_must() {
    let (name, src) = example("perm.uso");
    let m = load(&name, &src);
    let p = prepare_test(&m, 1).unwrap();
    assert_eq!(p.meta.name.as_deref(), Some("cycleImpossible"));
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    assert_eq!(test_passes(m.tests[1].expect, &o.kind), Some(true));
    let core: &CoreInfo = o.core.as_ref().expect("unsat なので core がある");
    assert!(core.minimal);
    let r = uso800_core::result::build_test_entry(
        &p,
        &o,
        &SourceInfo {
            file: &name,
            text: &src,
        },
    );
    let c = serde_json::to_value(r.core.expect("test の結果にも core")).unwrap();
    let must = decls(&c["must"]);
    assert!(
        must.contains(&"invariant NoRoleCycle".to_string()),
        "{must:?}"
    );
    assert!(
        must.contains(&"test cycleImpossible".to_string()),
        "{must:?}"
    );
    // 位置は宣言の行
    let item = c["must"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["decl"] == "invariant NoRoleCycle")
        .unwrap();
    assert_eq!(item["kind"], "invariant");
    assert_eq!(item["span"]["line"], 24);
    // 前提だけでは矛盾していないので、警告はない
    assert!(r.diagnostics.iter().all(|d| d.code != "E0331"));
}

#[test]
fn perm_admin_theorem_core_names_the_needed_invariant() {
    let (name, src) = example("perm.uso");
    let m = load(&name, &src);
    let p = prepare_test(&m, 0).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let core = o.core.unwrap();
    assert!(core.minimal);
    assert_eq!(core.may.len(), 0);
    assert_eq!(core.must.len(), 2, "{core:?}");
}

#[test]
fn ordinary_check_has_the_goal_in_must() {
    let src = "sig A {}\ninvariant Unrelated { all a: A | a in a }\n\
               assert Taut { some A or no A }\ncheck Taut for 2\n";
    let m = load("ok.uso", src);
    let v = core_of(&m, "ok.uso", src, 0);
    assert_eq!(v["status"], "ok");
    let core = &v["result"]["core"];
    assert_eq!(core["minimal"], true);
    assert_eq!(decls(&core["must"]), vec!["assert Taut"]);
    assert_eq!(core["must"][0]["kind"], "goal");
    assert!(core["may"].as_array().unwrap().is_empty());
    assert!(!has_code(&v, "E0331"), "目標が入っているので空振りではない");
    assert!(v["result"].get("instance").is_none());
}

#[test]
fn contradictory_invariants_make_a_check_vacuous() {
    let src = "sig A { r: set A }\ninvariant Some1 { some A }\ninvariant None1 { no A }\n\
               assert Anything { all a: A | a in a.r }\ncheck Anything for 3\n";
    let m = load("vac.uso", src);
    let v = core_of(&m, "vac.uso", src, 0);
    assert_eq!(v["status"], "ok");
    assert!(has_code(&v, "E0331"), "{v}");
    let d = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "E0331")
        .unwrap();
    assert_eq!(d["severity"], "warning");
    assert!(
        d["message"]
            .as_str()
            .unwrap()
            .contains("前提（invariant など）だけで矛盾しています。この check は空振りです")
    );
    assert!(d["message"].as_str().unwrap().contains("invariant None1"));
    assert!(d["message_en"].as_str().unwrap().contains("vacuous"));
    let core = &v["result"]["core"];
    let all: Vec<String> = decls(&core["must"])
        .into_iter()
        .chain(decls(&core["may"]))
        .collect();
    assert!(all.contains(&"invariant Some1".to_string()), "{all:?}");
    assert!(all.contains(&"invariant None1".to_string()), "{all:?}");
    assert!(!all.iter().any(|d| d.starts_with("assert")), "{all:?}");
}

#[test]
fn unnamed_invariants_are_numbered() {
    let src = "sig A {}\ninvariant { some A }\ninvariant { no A }\nrun {} for 2\n";
    let m = load("num.uso", src);
    let v = core_of(&m, "num.uso", src, 0);
    assert_eq!(v["status"], "unsat");
    assert!(has_code(&v, "E0331"));
    let c = &v["result"]["core"];
    let all: Vec<String> = decls(&c["must"])
        .into_iter()
        .chain(decls(&c["may"]))
        .collect();
    assert!(all.contains(&"1番目の invariant".to_string()), "{all:?}");
    assert!(all.contains(&"2番目の invariant".to_string()), "{all:?}");
}

#[test]
fn run_unsat_with_the_body_in_core_is_not_vacuous() {
    let src = "sig A {}\ninvariant One1 { lone A }\nrun { #A > 1 } for 3\n";
    let m = load("run.uso", src);
    let v = core_of(&m, "run.uso", src, 0);
    assert_eq!(v["status"], "unsat");
    assert!(!has_code(&v, "E0331"), "{v}");
    let must = decls(&v["result"]["core"]["must"]);
    assert!(must.contains(&"run".to_string()), "{must:?}");
    assert!(must.contains(&"invariant One1".to_string()), "{must:?}");
}

#[test]
fn two_independent_contradictions_leave_must_empty() {
    let src = "sig A {}\nsig B {}\n\
               invariant P1 { some A }\ninvariant P2 { no A }\n\
               invariant Q1 { some B }\ninvariant Q2 { no B }\n\
               run {} for 3\n";
    let m = load("two.uso", src);
    let v = core_of(&m, "two.uso", src, 0);
    let c = &v["result"]["core"];
    assert_eq!(c["minimal"], true);
    assert!(c["must"].as_array().unwrap().is_empty(), "{c}");
    // 1 つの最小の矛盾（2 つの invariant）
    let may = decls(&c["may"]);
    assert_eq!(may.len(), 2, "{may:?}");
    assert!(
        (may.contains(&"invariant P1".to_string()) && may.contains(&"invariant P2".to_string()))
            || (may.contains(&"invariant Q1".to_string())
                && may.contains(&"invariant Q2".to_string())),
        "{may:?}"
    );
    assert!(has_code(&v, "E0331"));
}

#[test]
fn one_sig_conflict_is_vacuous_with_only_the_invariant() {
    // `one sig A` は原子を固定して存在させる（回路の定数）ので、`no A` はそれだけで矛盾する
    let src = "one sig A {}\ninvariant NoA { no A }\nrun {} for 2\n";
    let m = load("st.uso", src);
    let v = core_of(&m, "st.uso", src, 0);
    assert_eq!(v["status"], "unsat");
    assert!(has_code(&v, "E0331"), "{v}");
    let c = &v["result"]["core"];
    let all: Vec<String> = decls(&c["must"])
        .into_iter()
        .chain(decls(&c["may"]))
        .collect();
    assert!(all.contains(&"invariant NoA".to_string()), "{all:?}");
}

#[test]
fn abstract_sig_appears_in_core() {
    let src = "abstract sig P {}\nsig C extends P {}\nsig D extends P {}\n\
               run { some P and no C and no D } for 3\n\
               run { some c: C | some d: D | c = d } for 3\n";
    let m = load("abs.uso", src);
    for i in 0..2 {
        let v = core_of(&m, "abs.uso", src, i);
        assert_eq!(v["status"], "unsat");
        let must = decls(&v["result"]["core"]["must"]);
        // abstract（兄弟どうしが重ならない制約も親の sig に付く）と、本体
        assert!(must.contains(&"sig P".to_string()), "{must:?}");
        assert!(must.contains(&"run".to_string()), "{must:?}");
        let sig = v["result"]["core"]["must"][0].clone();
        assert_eq!(sig["kind"], "sig");
        assert_eq!(sig["span"]["line"], 1);
        assert!(!has_code(&v, "E0331"));
    }
}

#[test]
fn field_multiplicity_appears_in_core() {
    let src = "sig A { r: one A }\nrun { some a: A | no a.r } for 2\n";
    let m = load("fm.uso", src);
    let v = core_of(&m, "fm.uso", src, 0);
    assert_eq!(v["status"], "unsat");
    let c = &v["result"]["core"];
    let must = decls(&c["must"]);
    assert!(must.contains(&"field A.r".to_string()), "{must:?}");
    let f = c["must"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["decl"] == "field A.r")
        .unwrap();
    assert_eq!(f["kind"], "field");
    assert_eq!(f["span"]["line"], 1);
    assert!(!has_code(&v, "E0331"));
}

#[test]
fn temporal_core_names_init_and_invariant() {
    let src = "one sig C { var n: one Int }\ninit { C.n = 0 }\ninvariant Pos { C.n > 0 }\n\
               assert X { always C.n = 0 }\ncheck X for 3 steps, 4 bits\n";
    let m = load("tc.uso", src);
    let v = core_of(&m, "tc.uso", src, 0);
    assert_eq!(v["status"], "ok");
    assert!(has_code(&v, "E0331"), "{v}");
    let c = &v["result"]["core"];
    let all: Vec<String> = decls(&c["must"])
        .into_iter()
        .chain(decls(&c["may"]))
        .collect();
    assert!(all.contains(&"init".to_string()), "{all:?}");
    assert!(all.contains(&"invariant Pos".to_string()), "{all:?}");
    // 整数の注意（E0330）と空振り（E0331）が両方出る
    assert!(has_code(&v, "E0330"));
}

#[test]
fn temporal_check_ok_has_the_goal_and_transitions() {
    let src = "enum C { A, B }\none sig S { var v: one C }\ninit { S.v = A }\n\
               action to_b { S.v = A\n S.v' = B }\n\
               assert Never { always S.v = A }\ncheck Never for 2 steps\n\
               assert Stays { always S.v = A }\ncheck Stays for 1 steps\n";
    let m = load("tt.uso", src);
    // 2 steps では B に進める（stutter もあるが、to_b で変わる）ので反例がある
    let v = core_of(&m, "tt.uso", src, 0);
    assert_eq!(v["status"], "violation");
    // 1 step では遷移がないので、反例がない。目標と init が原因
    let v = core_of(&m, "tt.uso", src, 1);
    assert_eq!(v["status"], "ok");
    let c = &v["result"]["core"];
    let must = decls(&c["must"]);
    assert!(must.contains(&"assert Stays".to_string()), "{must:?}");
    assert!(must.contains(&"init".to_string()), "{must:?}");
    assert!(!has_code(&v, "E0331"));
}

#[test]
fn large_cores_are_not_minimized() {
    let n = MINIMIZE_LIMIT + 6;
    let mut src = String::new();
    for k in 0..=n {
        src.push_str(&format!("sig S{k} {{}}\n"));
    }
    src.push_str("invariant I0 { some S0 }\n");
    for k in 1..=n {
        src.push_str(&format!(
            "invariant I{k} {{ some S{} implies some S{k} }}\n",
            k - 1
        ));
    }
    src.push_str(&format!("invariant Last {{ no S{n} }}\nrun {{}} for 1\n"));
    let m = load("big.uso", &src);
    let p = prepare_command(&m, 0).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let core = o.core.unwrap();
    assert!(!core.minimal);
    assert!(core.must.len() + core.may.len() > MINIMIZE_LIMIT);
    let v = core_of(&m, "big.uso", &src, 0);
    assert_eq!(v["result"]["core"]["minimal"], false);
    assert_eq!(v["status"], "unsat");
}

#[test]
fn sat_results_have_no_core_and_temporal_ok_has_one() {
    let src = "sig A {}\nrun { some A } for 2\n";
    let m = load("sat.uso", src);
    let v = core_of(&m, "sat.uso", src, 0);
    assert_eq!(v["status"], "sat");
    assert!(v["result"].get("core").is_none());
    let (name, osrc) = example("order.uso");
    let m = load(&name, &osrc);
    let p = prepare_command(&m, 0).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    assert!(matches!(o.kind, OutcomeKind::Unsat));
    assert!(o.core.is_some(), "時相の check ok にも core がある");
    let _ = Status::Ok;
}
