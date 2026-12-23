//! `minimize`・`maximize` の構文・型検査・診断（E0365〜E0368）と、`inst`・未定義の目的・時間切れの組み合わせ。
//! 総当たりとの突き合わせは `tests/minimize.rs`。

use uso800_core::model::{Model, ObjectiveKind};
use uso800_core::result::{ResultJson, SourceInfo, Timing, build_result};
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn codes(src: &str) -> Vec<String> {
    typeck::load("t.uso", src)
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect()
}

fn model(src: &str) -> Model {
    let l = typeck::load("t.uso", src);
    assert!(!l.has_errors(), "{:?}\n{src}", l.diagnostics);
    l.model.unwrap()
}

fn result(src: &str, i: usize) -> ResultJson {
    let m = model(src);
    let p = prepare_command(&m, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    build_result(
        &p,
        &o,
        &SourceInfo {
            file: "t.uso",
            text: src,
        },
        "batsat",
        Timing::default(),
    )
}

#[test]
fn parses_the_forms() {
    let m = model(
        "sig A { f: set A }
         pred P { some A }
         run P for 3 minimize atoms
         run P for 3 but 2 A minimize #A, maximize #f
         run P minimize A, f
         run { some A } for exactly 2 A, 5 steps maximize #A
         check { no A } minimize atoms",
    );
    let items = |i: usize| -> Vec<(bool, String)> {
        m.commands[i]
            .objective
            .as_ref()
            .unwrap()
            .items
            .iter()
            .map(|x| (x.maximize, x.text.clone()))
            .collect()
    };
    assert_eq!(items(0), vec![(false, "atoms".to_string())]);
    assert_eq!(
        items(1),
        vec![(false, "#A".to_string()), (true, "#f".to_string())]
    );
    assert_eq!(
        items(2),
        vec![(false, "A".to_string()), (false, "f".to_string())]
    );
    assert_eq!(items(3), vec![(true, "#A".to_string())]);
    assert_eq!(items(4), vec![(false, "atoms".to_string())]);
    assert!(matches!(
        m.commands[0].objective.as_ref().unwrap().items[0].kind,
        ObjectiveKind::Atoms
    ));
    // `minimize` は予約語にしない（sig の名前・スコープの対象としても読める）
    let m = model(
        "sig minimize {}\nsig maximize {}\nrun { some minimize } for 3 minimize\nrun { } for 3 minimize, 2 maximize",
    );
    assert!(m.commands.iter().all(|c| c.objective.is_none()));
    // `inst` の宣言の頭を、目的の式として読まない
    let m = model(
        "sig A {}\nrun { some A } for 3 minimize #A\ninst S { A = `a }\nrun { some A } for inst S maximize #A",
    );
    assert!(m.commands[0].objective.is_some() && m.commands[1].objective.is_some());
    assert_eq!(m.insts.len(), 1);
}

#[test]
fn rejects_commands_that_cannot_be_minimized_e0365() {
    let base = "sig A {}\nvar sig V {}\naction a { V' = V }\nassert P { always (#V < 3) }\n";
    for tail in [
        "check deadlock for 3 minimize atoms",
        "check inductive P for 3 minimize atoms",
        "check P for 3 but unbounded steps minimize atoms",
    ] {
        let cs = codes(&format!("{base}{tail}"));
        assert!(cs.contains(&"E0365".to_string()), "{tail}: {cs:?}");
    }
    // 普通の check・run は通る
    assert!(!codes(&format!("{base}check P for 3 minimize atoms")).contains(&"E0365".to_string()));
}

#[test]
fn rejects_bad_objectives_e0366_e0367() {
    let cs = codes("sig A {}\nrun { } for 3 minimize some A");
    assert!(cs.contains(&"E0366".to_string()), "{cs:?}");
    let cs = codes("sig A {}\nrun { } for 3 minimize A = A");
    assert!(cs.contains(&"E0366".to_string()), "{cs:?}");
    let cs = codes("sig A { var v: set A }\nrun { } for 3 minimize #A.v'");
    assert!(cs.contains(&"E0367".to_string()), "{cs:?}");
    let cs = codes("sig A { var v: set A }\nrun { } for 3 minimize sum a: A | #(always a.v)");
    assert!(
        cs.iter()
            .any(|c| c == "E0366" || c == "E0367" || c == "E0301"),
        "{cs:?}"
    );
    // 知らない名前は、ふつうの診断（E0303）
    let cs = codes("sig A {}\nrun { } for 3 minimize #Zzz");
    assert!(cs.contains(&"E0303".to_string()), "{cs:?}");
}

#[test]
fn objective_is_the_stated_value_in_json() {
    let src = "sig Item {}
sig Order { items: set Item }
pred Busy { some o: Order | #o.items >= 2 }
run Busy for 4 minimize atoms
check { all o: Order | #o.items < 2 } for 4 minimize #Order";
    let r = serde_json::to_value(result(src, 0)).unwrap();
    assert_eq!(r["status"], "sat");
    let m = &r["minimized"];
    assert_eq!(m["value"], serde_json::json!([3]));
    assert_eq!(m["proven"], true);
    assert_eq!(m["within"], "bounds");
    assert_eq!(m["objective"][0]["goal"], "minimize");
    assert_eq!(m["objective"][0]["term"], "atoms");
    assert!(m["iterations"].as_u64().unwrap() >= 2);
    assert!(m["message"].as_str().unwrap().contains("スコープ"));
    assert!(
        m["message_en"]
            .as_str()
            .unwrap()
            .contains("within the bounds")
    );
    let r = serde_json::to_value(result(src, 1)).unwrap();
    assert_eq!(r["status"], "violation");
    assert_eq!(r["minimized"]["value"], serde_json::json!([1]));
    // 目的のないコマンドには `minimized` が付かない
    let r = serde_json::to_value(result("sig A {}\nrun { some A } for 3", 0)).unwrap();
    assert!(r.get("minimized").is_none());
    // 解がないときは、最小化しない（`minimized` は付かない）
    let r = serde_json::to_value(result(
        "sig A {}\nrun { some A and no A } for 3 minimize atoms",
        0,
    ))
    .unwrap();
    assert_eq!(r["status"], "unsat");
    assert!(r.get("minimized").is_none());
}

#[test]
fn undefined_objective_is_reported_e0368() {
    // 2 bits（-2〜1）では、`plus[#A, 3]` は A がいくつでも桁あふれ（未定義）。最小化せず、最初の解を返す
    let src = "sig A {}\nrun { some A } for 1 A, 2 bits minimize plus[#A, 3]";
    let r = serde_json::to_value(result(src, 0)).unwrap();
    assert_eq!(r["status"], "sat", "{r}");
    assert_eq!(r["minimized"]["proven"], false);
    assert_eq!(r["minimized"]["value"], serde_json::json!([]));
    let ds: Vec<&str> = r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert!(ds.contains(&"E0368"), "{ds:?}");
}

#[test]
fn inst_bounds_are_respected() {
    let base = "sig Item {}
sig Order { items: set Item }
inst Small { Order = `o1 + `o2\n Item ni `i1 }
pred Busy { some o: Order | some o.items }\n";
    // 下界: Order は ちょうど 2、Item は少なくとも 1 → 原子は 3 つが最小
    let r = serde_json::to_value(result(
        &format!("{base}run Busy for 4 but inst Small minimize atoms"),
        0,
    ))
    .unwrap();
    assert_eq!(r["minimized"]["value"], serde_json::json!([3]), "{r}");
    assert_eq!(r["minimized"]["proven"], true);
    // inst なしなら、Order 1 つと Item 1 つで 2
    let r =
        serde_json::to_value(result(&format!("{base}run Busy for 4 minimize atoms"), 0)).unwrap();
    assert_eq!(r["minimized"]["value"], serde_json::json!([2]));
    // 上界・ちょうど: `maximize #Order` は inst の 2 を超えない
    let r = serde_json::to_value(result(
        &format!("{base}run Busy for 4 but inst Small maximize #Order"),
        0,
    ))
    .unwrap();
    assert_eq!(r["minimized"]["value"], serde_json::json!([2]));
    assert_eq!(r["bounds"]["inst"]["name"], "Small");
    // 解の中の inst の名前の原子が、最小の解にもある
    let atoms = r["result"]["instance"]["atoms"].as_array().unwrap();
    assert!(atoms.iter().any(|a| a["inst_name"] == "o1"), "{atoms:?}");
}

#[test]
fn certify_is_refused_by_the_library() {
    let m = model("sig A {}\nrun { some A } for 3 minimize atoms");
    let mut p = prepare_command(&m, 0).unwrap();
    p.set_certify(true);
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    assert!(
        matches!(o.kind, OutcomeKind::Unsupported(_)),
        "{:?}",
        o.kind
    );
}
