//! 列（`seq`。Round 16）の細かい性質: 名前の優先、スコープの既定、結果 JSON、表示用の並べ替え。

mod common;

use common::json_of;
use uso800_core::result::seq_rows;
use uso800_core::run::prepare_command;
use uso800_core::typeck;

fn load(src: &str) -> uso800_core::model::Model {
    let l = typeck::load("t.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    l.model.unwrap()
}

#[test]
fn user_definitions_win_over_builtin_operations() {
    // 利用者が `first` を述語で、`rest` を関数で定義したら、そちらを使う（組み込みの列の演算は使われない）
    let m = load(
        "sig Item {}\n\
         sig Box { items: seq Item }\n\
         pred first[x: Item] { some x }\n\
         fun rest[x: Item]: set Item { x }\n\
         check { all x: Item | first[x] iff some x } for 2\n\
         check { all x: Item | rest[x] = x and all b: Box | some b.items implies some last[b.items] } for 2 but 2 seq\n",
    );
    assert!(
        m.funs
            .iter()
            .all(|f| f.seq_op.is_none() || f.name != "rest")
    );
    assert!(
        m.find_pred("first")
            .is_some_and(|p| m.pred(p).seq_op.is_none())
    );
}

#[test]
fn seq_scope_defaults_to_the_overall_scope_clamped_by_bits() {
    let seq_of = |src: &str| {
        let m = load(src);
        let p = prepare_command(&m, 0).unwrap();
        p.bounds().unwrap().seq
    };
    let body = "sig Item {}\nsig Box { items: seq Item }\n";
    // 書かなければ `for N` の N（`for` もなければ 3）
    assert_eq!(seq_of(&format!("{body}run {{ }}")), 3);
    assert_eq!(seq_of(&format!("{body}run {{ }} for 5")), 5);
    assert_eq!(seq_of(&format!("{body}run {{ }} for 5 but 2 seq")), 2);
    assert_eq!(seq_of(&format!("{body}run {{ }} for 5 seq")), 5);
    // 整数のビット幅で表せる添字の数（4 bits なら 8 個）を超えるときは、既定の分だけ黙って頭打ち
    assert_eq!(seq_of(&format!("{body}run {{ }} for 12")), 8);
    assert_eq!(seq_of(&format!("{body}run {{ }} for 12 but 3 bits")), 4);
    assert_eq!(seq_of(&format!("{body}run {{ }} for 3 but 0 seq")), 0);
}

#[test]
fn json_marks_sequence_relations_and_bounds() {
    let src = "sig Item {}\nsig Box { items: seq Item, tags: set Item }\n\
               run { some b: Box | #b.items = 2 } for 2 Item, 2 Box, 3 seq\n";
    let m = load(src);
    let v = json_of(&m, "t.uso", src, 0);
    assert_eq!(v["bounds"]["seq"], 3);
    let rels = v["result"]["instance"]["relations"].as_array().unwrap();
    let items = rels.iter().find(|r| r["name"] == "items").unwrap();
    assert_eq!(items["seq"], true);
    assert_eq!(items["arity"], 3);
    // seq でない関係には印がない
    let tags = rels.iter().find(|r| r["name"] == "tags").unwrap();
    assert!(tags.get("seq").is_none(), "{tags}");
    // 列を使わない仕様は、bounds にも seq を出さない
    let src2 = "sig A { f: set A }\nrun { some f } for 2\n";
    let v = json_of(&load(src2), "t.uso", src2, 0);
    assert!(v["bounds"].get("seq").is_none(), "{}", v["bounds"]);
}

#[test]
fn seq_rows_sorts_by_index() {
    let t = |o: &str, i: i64, e: &str| vec![o.to_string(), format!("Int${i}"), e.to_string()];
    let rows = seq_rows(&[
        t("B$1", 1, "I$0"),
        t("B$0", 2, "I$2"),
        t("B$0", 0, "I$1"),
        t("B$1", 0, "I$2"),
        t("B$0", 1, "I$0"),
    ]);
    assert_eq!(
        rows,
        vec![
            (
                "B$1".to_string(),
                vec!["I$2".to_string(), "I$0".to_string()]
            ),
            (
                "B$0".to_string(),
                vec!["I$1".to_string(), "I$0".to_string(), "I$2".to_string()]
            ),
        ]
    );
}
