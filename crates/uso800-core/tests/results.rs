//! perm.uso の結果、結果 JSON の形、atom の id・ラベル、未対応・上限の扱い。

use serde_json::{Value, json};
use uso800_core::eval::Evaluator;
use uso800_core::model::{FactKind, Model};
use uso800_core::result::{ResultJson, SourceInfo, Status, Timing, build_result, test_passes};
use uso800_core::run::{OutcomeKind, prepare_command, prepare_test};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn example(name: &str) -> (String, String) {
    let path = format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
    (name.to_string(), std::fs::read_to_string(path).unwrap())
}

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn result_of(model: &Model, name: &str, src: &str, i: usize) -> ResultJson {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    build_result(
        &p,
        &o,
        &SourceInfo {
            file: name,
            text: src,
        },
        "batsat",
        Timing::default(),
    )
}

fn json_of(model: &Model, name: &str, src: &str, i: usize) -> Value {
    serde_json::to_value(result_of(model, name, src, i)).unwrap()
}

#[test]
fn perm_check_finds_violation_and_evaluator_confirms() {
    let (name, src) = example("perm.uso");
    let model = load(&name, &src);
    let p = prepare_command(&model, 0).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let OutcomeKind::Sat(solved) = &o.kind else {
        panic!("反例が見つかるはず: {:?}", o.kind);
    };
    // 評価器で、不変条件がすべて成り立ち、表明が破れていることを確かめる
    let mut ev = Evaluator::new(&model, &solved.instance);
    for f in &model.facts {
        assert!(matches!(f.kind, FactKind::Invariant(_)));
        assert!(ev.eval_bool(&f.body).unwrap(), "不変条件が破れている");
    }
    let assert_body = &model.asserts[0].body;
    assert!(!ev.eval_bool(assert_body).unwrap(), "表明が成り立っている");
    // 構造の制約も
    assert_eq!(ev.check_structure(p.bounds().unwrap()).unwrap(), None);
    // 証拠は s と d
    let names: Vec<&str> = solved.witness.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["s", "d"]);
    assert!(o.vars > 0 && o.clauses > 0);
}

#[test]
fn perm_run_and_tests() {
    let (name, src) = example("perm.uso");
    let model = load(&name, &src);
    let r = result_of(&model, &name, &src, 1);
    assert_eq!(r.status, Status::Sat);
    for i in 0..model.tests.len() {
        let p = prepare_test(&model, i).unwrap();
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        assert_eq!(
            test_passes(model.tests[i].expect, &o.kind),
            Some(true),
            "{}",
            model.tests[i].name
        );
    }
    assert_eq!(model.tests.len(), 2);
}

#[test]
fn self_check_catches_a_broken_instance() {
    let (name, src) = example("perm.uso");
    let model = load(&name, &src);
    let p = prepare_command(&model, 1).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    let OutcomeKind::Sat(solved) = o.kind else {
        panic!("sat のはず")
    };
    assert!(p.verify(&solved.instance, &solved.params).unwrap().ok);
    // roles を空にすると AdminHasAll が破れる
    let mut broken = solved.instance.clone();
    let roles = model.find_fields("roles")[0];
    broken.fields[roles.index()].clear();
    let v = p.verify(&broken, &solved.params).unwrap();
    assert!(!v.ok, "壊した解が通ってしまった");
    // sig を勝手に増やすと数の制約が破れる
    let mut broken = solved.instance.clone();
    let admin = model.find_sig("Admin").unwrap();
    for a in 0..broken.n {
        broken.sig_members[admin.index()][a] = true;
    }
    assert!(!p.verify(&broken, &solved.params).unwrap().ok);
}

#[test]
fn order_uso_runs_end_to_end() {
    let (name, src) = example("order.uso");
    let model = load(&name, &src);
    assert_eq!(model.commands.len(), 4);
    let want = [Status::Ok, Status::Violation, Status::Deadlock, Status::Sat];
    for (i, w) in want.iter().enumerate() {
        let r = result_of(&model, &name, &src, i);
        assert_eq!(r.status, *w, "コマンド {i}: {:?}", r.diagnostics);
    }
}

#[test]
fn strings_are_supported() {
    // 文字列は E0390（未対応）にならない。詳しい確認は `tests/string_specs.rs`
    for (spec, want) in [
        ("sig A {} run { some String } for 3", Status::Unsat),
        ("sig A {} run { some \"x\" } for 3", Status::Sat),
        (
            "sig A { var f: set A } check { always no String } for 3",
            Status::Ok,
        ),
    ] {
        let model = load("t.uso", spec);
        let r = result_of(&model, "t.uso", spec, 0);
        assert_eq!(r.status, want, "{spec}: {:?}", r.diagnostics);
    }
}

#[test]
fn resource_limits_are_reported() {
    // 4 項のフィールドで 40^4 セル
    let spec = "sig N { e: N -> N -> N } run { some N } for 40";
    let model = load("t.uso", spec);
    let r = result_of(&model, "t.uso", spec, 0);
    assert_eq!(r.status, Status::ResourceLimit);
    assert_eq!(r.diagnostics[0].code, "E0901");
    // 宇宙が大きすぎる
    let spec = "sig N {} run { some N } for 100000";
    let model = load("t.uso", spec);
    let r = result_of(&model, "t.uso", spec, 0);
    assert_eq!(r.status, Status::ResourceLimit);
}

fn shape(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), shape(v))).collect()),
        Value::Array(a) => match a.first() {
            Some(x) => json!([shape(x)]),
            None => json!([]),
        },
        Value::String(_) => json!("string"),
        Value::Number(_) => json!("number"),
        Value::Bool(_) => json!("bool"),
        Value::Null => json!("null"),
    }
}

#[test]
fn json_shape_matches_the_spec() {
    let (name, src) = example("perm.uso");
    let model = load(&name, &src);
    let v = json_of(&model, &name, &src, 0);
    assert_eq!(v["schema_version"], "0.1");
    assert_eq!(v["tool"]["name"], "uso800");
    assert_eq!(v["tool"]["solver"], "batsat");
    assert_eq!(v["source"]["file"], "perm.uso");
    assert_eq!(v["source"]["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(
        v["command"],
        json!({"index": 0, "kind": "check", "name": "StaffCannotReadSecret"})
    );
    assert_eq!(v["status"], "violation");
    assert_eq!(v["bounds"]["steps"], Value::Null);
    assert_eq!(v["bounds"]["bits"], 3);
    assert_eq!(v["bounds"]["complete"], false);
    assert_eq!(v["bounds"]["scopes"]["Doc"], 4);
    assert_eq!(v["bounds"]["scopes"]["Level"], 3);
    assert_eq!(v["bounds"]["exact"], json!(["Level"]));
    assert_eq!(v["diagnostics"], json!([]));
    assert_eq!(v["stats"]["symmetry_breaking"], true);

    // 最上位のキーと型
    let mut top = shape(&v);
    let inst = top["result"]["instance"].take();
    let viol = top["result"]["violation"].take();
    top["result"] = json!("replaced");
    assert_eq!(
        top,
        json!({
            "schema_version": "string",
            "tool": {"name": "string", "version": "string", "solver": "string"},
            "source": {"file": "string", "sha256": "string"},
            "command": {"index": "number", "kind": "string", "name": "string"},
            "status": "string",
            "bounds": {"scopes": shape(&v["bounds"]["scopes"]), "exact": ["string"], "steps": "null", "bits": "number", "complete": "bool"},
            "diagnostics": [],
            "result": "replaced",
            "stats": {"vars": "number", "clauses": "number", "translate_ms": "number", "solve_ms": "number", "symmetry_breaking": "bool"}
        })
    );
    // instance: atoms / relations / skolems
    assert_eq!(
        inst["atoms"][0],
        json!({"id": "string", "sig": "string", "label": "string"})
    );
    let rels = v["result"]["instance"]["relations"].as_array().unwrap();
    let with_tuples = rels
        .iter()
        .find(|r| !r["tuples"].as_array().unwrap().is_empty())
        .unwrap();
    assert_eq!(
        shape(with_tuples),
        json!({"name": "string", "owner": "string", "arity": "number", "tuples": [["string"]]})
    );
    assert_eq!(rels.len(), 5);
    assert_eq!(
        inst["skolems"][0],
        json!({"name": "string", "from": "string", "value": ["string"]})
    );
    // violation
    assert_eq!(
        viol,
        json!({
            "property": "string",
            "span": {"file": "string", "line": "number", "col": "number", "end_line": "number", "end_col": "number"},
            "witness": {"d": ["string"], "s": ["string"]},
            "subterms": [{"expr": "string", "span": {"file": "string", "line": "number", "col": "number", "end_line": "number", "end_col": "number"}, "values_by_state": ["bool"]}],
            "hint": "string"
        })
    );
    assert_eq!(
        v["result"]["violation"]["property"],
        "StaffCannotReadSecret"
    );
    assert_eq!(v["result"]["violation"]["span"]["line"], 45);
    // enum の atom だけ "enum": true
    let atoms = v["result"]["instance"]["atoms"].as_array().unwrap();
    for a in atoms {
        let is_enum = a["sig"] == "Level";
        assert_eq!(a.get("enum").is_some(), is_enum, "{a}");
        if is_enum {
            assert_eq!(a["enum"], true);
            assert_eq!(
                a["id"].as_str().unwrap(),
                format!("Level${}", a["label"].as_str().unwrap())
            );
        }
    }
    // ok / unsat / sat は result の中身が違う
    let spec = "sig A {} check { no A or some A } for 2 run { some A and no A } for 2";
    let m = load("t.uso", spec);
    let ok = json_of(&m, "t.uso", spec, 0);
    assert_eq!(ok["status"], "ok");
    // ok・unsat の result は null ではなく、矛盾の原因（core）を持つ
    assert_eq!(ok["result"]["core"]["must"][0]["kind"], "goal");
    assert!(ok["result"].get("instance").is_none());
    let un = json_of(&m, "t.uso", spec, 1);
    assert_eq!(un["status"], "unsat");
    assert_eq!(un["result"]["core"]["minimal"], true);
}

#[test]
fn atom_ids_and_labels() {
    let (name, src) = example("perm.uso");
    let model = load(&name, &src);
    let v = json_of(&model, &name, &src, 0);
    let atoms = v["result"]["instance"]["atoms"].as_array().unwrap();
    let find = |id: &str| {
        atoms
            .iter()
            .find(|a| a["id"] == id)
            .unwrap_or_else(|| panic!("{id} がない"))
    };
    assert_eq!(find("Staff$0")["label"], "S0");
    assert_eq!(find("Staff$0")["sig"], "Staff");
    // `one sig`（var でない）の原子は 1 つだけなので、ラベルは sig の名前（イシュー #24）
    assert_eq!(find("Admin$0")["label"], "Admin");
    assert_eq!(find("Perm$0")["label"], "P0");
    assert_eq!(find("Level$Secret")["label"], "Secret");
    // 番号は最も深い sig ごと（User$0 のような親の番号は出ない）
    assert!(atoms.iter().all(|a| a["sig"] != "User"));

    // 略称が衝突したら、sig の名前全体 + 番号
    let spec = "sig Staff {} sig Student {} sig OrderItem {}
                run { some Staff and some Student and some OrderItem } for 2";
    let m = load("t.uso", spec);
    let v = json_of(&m, "t.uso", spec, 0);
    let atoms = v["result"]["instance"]["atoms"].as_array().unwrap();
    let label = |id: &str| {
        atoms.iter().find(|a| a["id"] == id).unwrap()["label"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(label("Staff$0"), "Staff0");
    assert_eq!(label("Student$0"), "Student0");
    assert_eq!(label("OrderItem$0"), "OI0");
    // 同じ sig の 2 つ目は番号が増える
    let spec = "sig Item {} run { some disj a, b: Item | some a } for 2";
    let m = load("t.uso", spec);
    let v = json_of(&m, "t.uso", spec, 0);
    let ids: Vec<&str> = v["result"]["instance"]["atoms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["Item$0", "Item$1"]);
}

#[test]
fn run_pred_reports_params_as_skolems() {
    let spec = "sig U { f: set U } pred linked[a: U, b: U] { b in a.f } run linked for 3";
    let m = load("t.uso", spec);
    let v = json_of(&m, "t.uso", spec, 0);
    assert_eq!(v["status"], "sat");
    assert_eq!(v["command"]["name"], "linked");
    let sk = v["result"]["instance"]["skolems"].as_array().unwrap();
    let names: Vec<&str> = sk.iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(sk[0]["from"], "run linked");
}

#[test]
fn check_block_and_bare_run() {
    let spec = "sig A {} check { some A } for 2 run for 2";
    let m = load("t.uso", spec);
    let v = json_of(&m, "t.uso", spec, 0);
    assert_eq!(v["status"], "violation");
    assert_eq!(v["command"]["name"], Value::Null);
    let v = json_of(&m, "t.uso", spec, 1);
    assert_eq!(v["status"], "sat");
}

#[test]
fn zero_and_tiny_scopes_do_not_panic() {
    let spec = "sig A { f: set A } one sig O {}
                check { no A } for 0
                run { some A } for 0
                run { some O } for 0
                check { all a: A | a.f in A } for exactly 0 A
                run { some a: A | a in a.f } for 1";
    let m = load("t.uso", spec);
    let want = ["ok", "unsat", "sat", "ok", "sat"];
    for (i, w) in want.iter().enumerate() {
        let r = result_of(&m, "t.uso", spec, i);
        assert_eq!(r.status.as_str(), *w, "コマンド {i}");
    }
    // sig が 1 つもない仕様
    let spec = "check { no univ } for 3 run for 3";
    let m = load("t.uso", spec);
    assert_eq!(result_of(&m, "t.uso", spec, 0).status, Status::Ok);
    assert_eq!(result_of(&m, "t.uso", spec, 1).status, Status::Sat);
}

/// イシュー #22: 時相のない assert の反例で、`subterms` に連言の各項の真偽が出る。
#[test]
fn static_violation_has_subterms() {
    let src = "sig Node { next: lone Node }\nsig Root extends Node {}\n\
assert Chain { some Root and no Root.next and (all n: Node | lone n.next) and #Node > 2 }\n\
check Chain for 3\n\
assert Every { all n: Node | some n.next }\n\
check Every for 3\n";
    let model = load("c.uso", src);
    let v = json_of(&model, "c.uso", src, 0);
    let got: Vec<(String, bool)> = v["result"]["violation"]["subterms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["expr"].as_str().unwrap().to_string(),
                s["values_by_state"][0].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("some Root".to_string(), false),
            ("no Root.next".to_string(), true),
            ("(all n: Node | lone n.next)".to_string(), true),
            ("#Node > 2".to_string(), false),
        ]
    );
    // 全称の反例: `witness` の束縛のもとで本体が偽
    let v = json_of(&model, "c.uso", src, 1);
    let subs = v["result"]["violation"]["subterms"].as_array().unwrap();
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0]["expr"], "some n.next");
    assert_eq!(subs[0]["values_by_state"], json!([false]));
}
