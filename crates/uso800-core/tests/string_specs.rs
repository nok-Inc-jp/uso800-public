//! 文字列（S11）。`tests/string_specs/*.uso` の小さな仕様。各ファイルの先頭コメント
//! `// expect: ok, violation, sat, unsat` が、コマンドを並べた順の期待するステータス。
//! 自己検査（評価器による解の検査）が通ること、有効・無効の対称性の除去で同じ答えになることも確かめる。

mod common;

use common::{expectations, json_of, result_of};
use serde_json::Value;
use uso800_core::result::Status;
use uso800_core::typeck;

fn files() -> Vec<(String, String)> {
    let dir = format!("{}/tests/string_specs", env!("CARGO_MANIFEST_DIR"));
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

fn load(name: &str, src: &str) -> uso800_core::model::Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

#[test]
fn all_string_specs_match_their_expectations() {
    let all = files();
    assert!(all.len() >= 5);
    let mut failures = Vec::new();
    for (name, src) in &all {
        let model = load(name, src);
        let want = expectations(src);
        if want.len() != model.commands.len() {
            failures.push(format!(
                "{name}: 期待 {} 個、コマンド {} 個",
                want.len(),
                model.commands.len()
            ));
            continue;
        }
        let mut off = model.clone();
        off.options.symmetry = false;
        for (i, w) in want.iter().enumerate() {
            let r = result_of(&model, name, src, i);
            if r.status.as_str() != w {
                failures.push(format!(
                    "{name} コマンド {i}: 期待 {w}、結果 {} {:?}",
                    r.status.as_str(),
                    r.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()
                ));
            }
            // 対称性の除去を切っても同じ
            let r2 = result_of(&off, name, src, i);
            if r2.status != r.status {
                failures.push(format!("{name} コマンド {i}: 除去あり・なしで答えが違う"));
            }
            if r.status == Status::InternalError {
                failures.push(format!("{name} コマンド {i}: 自己検査に失敗"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn atoms_of(v: &Value) -> Vec<(String, String, String)> {
    v["result"]["instance"]["atoms"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["sig"] == "String")
        .map(|a| {
            (
                a["id"].as_str().unwrap().to_string(),
                a["sig"].as_str().unwrap().to_string(),
                a["label"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[test]
fn json_has_string_atoms_with_numbered_ids_and_quoted_labels() {
    // 番号は、リテラルがソースに出てきた順（同じ文字列は同じ原子）
    let src =
        "sig A { name: one String }\nrun { some a: A | a.name = \"b\" and \"a\" = \"a\" } for 2\n";
    let model = load("j.uso", src);
    let v = json_of(&model, "j.uso", src, 0);
    assert_eq!(v["status"], "sat");
    assert_eq!(
        atoms_of(&v),
        [("String$0".into(), "String".into(), "\"b\"".into())],
        "使われている原子だけを載せる（\"a\" は関係に出てこない）: {v}"
    );
    let rels = v["result"]["instance"]["relations"].as_array().unwrap();
    let name = rels.iter().find(|r| r["name"] == "name").unwrap();
    assert_eq!(name["arity"], 2);
    let tuples = name["tuples"].as_array().unwrap();
    assert!(!tuples.is_empty());
    assert!(tuples.iter().all(|t| t[1] == "String$0"), "{name}");
    // 2 つ使われる
    let src = "sig A { name: one String }\nrun { some disj a, b: A | a.name = \"p\" and b.name = \"q\" } for 2\n";
    let model = load("j2.uso", src);
    let v = json_of(&model, "j2.uso", src, 0);
    assert_eq!(
        atoms_of(&v)
            .into_iter()
            .map(|(i, _, l)| (i, l))
            .collect::<Vec<_>>(),
        [
            ("String$0".to_string(), "\"p\"".to_string()),
            ("String$1".to_string(), "\"q\"".to_string())
        ]
    );
}

#[test]
fn quotes_and_newlines_are_escaped_in_labels() {
    let (name, src) = files()
        .into_iter()
        .find(|(n, _)| n == "escapes.uso")
        .unwrap();
    let model = load(&name, &src);
    let v = json_of(&model, &name, &src, 0);
    let labels: Vec<String> = atoms_of(&v).into_iter().map(|a| a.2).collect();
    assert_eq!(labels, ["\"say \\\"hi\\\"\""], "{v}");
}

#[test]
fn string_atoms_come_after_int_atoms() {
    let (name, src) = files().into_iter().find(|(n, _)| n == "mixed.uso").unwrap();
    let model = load(&name, &src);
    let p = uso800_core::run::prepare_command(&model, 0).unwrap();
    let uni = &p.bounds().unwrap().universe;
    let ints = uni.ints.expect("整数の原子");
    assert_eq!(uni.strs.start, ints.start + ints.count());
    assert_eq!(uni.n, uni.strs.start + uni.strs.count());
    // 文字列の原子は、そのコマンドから届くリテラルだけ（別のコマンドにだけ出てくるものは入らない）
    assert_eq!(uni.strs.values, ["two"]);
    let p3 = uso800_core::run::prepare_command(&model, 3).unwrap();
    assert_eq!(p3.bounds().unwrap().universe.strs.values, ["x", "two"]);
    // 文字列を使わない仕様では原子を足さない
    let m2 = load("n.uso", "sig A {}\nrun {} for 2\n");
    let p = uso800_core::run::prepare_command(&m2, 0).unwrap();
    assert!(p.bounds().unwrap().universe.strs.is_empty());
}

#[test]
fn string_literals_are_collected_in_source_order() {
    // 宣言の種類に関わらず、ソースに出てきた順。同じ文字列は 1 つ
    let model = load(
        "l.uso",
        "pred p { \"z\" != \"y\" }\nsig A { f: set String }\ninvariant I { A.f in \"w\" + \"z\" }\nrun p for 2\n",
    );
    assert_eq!(model.string_literals(), ["z", "y", "w"]);
    assert!(
        load("m.uso", "sig A {}\nrun {} for 2\n")
            .string_literals()
            .is_empty()
    );
}

#[test]
fn string_atoms_are_only_the_literals_reachable_from_the_command() {
    // Alloy と同じ: 別のコマンドにだけ出てくるリテラルは、`String` に入らない。
    // （Alloy 6.2.0 との差分テストで見つかった食い違い。以前は仕様全体のリテラルが入っていた）
    let model = load(
        "reach.uso",
        concat!(
            "sig A { name: one String }\n",
            "pred p { some a: A | a.name = \"in_pred\" }\n",
            "run { some a: A | a.name = \"only_here\" } for 2\n", // 0
            "run { some a: A | some a.name } for 2\n",            // 1: リテラルなし → String は空
            "run { p } for 2\n",                                  // 2: 述語の中のリテラルは届く
            "run { #String = 1 and \"z\" = \"z\" } for 2\n",      // 3
        ),
    );
    let strs = |i: usize| {
        let p = uso800_core::run::prepare_command(&model, i).unwrap();
        p.bounds().unwrap().universe.strs.values.clone()
    };
    assert_eq!(strs(0), ["only_here"]);
    assert!(strs(1).is_empty());
    assert_eq!(strs(2), ["in_pred"]);
    assert_eq!(strs(3), ["z"]);
    // 結果も Alloy と同じ: リテラルが届かないコマンドでは、`name: one String` を持てる A がいない
    let status = |i: usize| {
        let p = uso800_core::run::prepare_command(&model, i).unwrap();
        let mut backend = uso800_core::sat::BatSatBackend::new();
        matches!(
            p.solve(&mut backend).kind,
            uso800_core::run::OutcomeKind::Sat(_)
        )
    };
    assert!(status(0));
    assert!(!status(1));
    assert!(status(2));
    assert!(status(3));
}
