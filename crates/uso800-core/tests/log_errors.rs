//! ログ（`uso800 trace` の入力）の読み取りの誤りの診断（Round 22）。
//!
//! ユーザーが当たりうる誤り（形・名前・原子・タプル・上限）ごとに、`resolve` が期待するコードを返し、
//! 位置（`path`）が誤りの場所を指すこと、正しいログは通ることを確かめる。

use serde_json::{Value, json};
use uso800_core::conformance::resolve;
use uso800_core::model::Model;
use uso800_core::typeck;

fn order() -> Model {
    let s = std::fs::read_to_string(format!(
        "{}/../../examples/order.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let l = typeck::load("order.uso", &s);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    l.model.unwrap()
}

fn good() -> Value {
    json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "states": [
            { "status": [["o1", "Unpaid"]], "refunded": [] },
            { "status": [["o1", "Paid"]], "refunded": [] }
        ]
    })
}

/// `edit` で良いログを壊し、(コード, 位置) の一覧を返す。
fn errors(edit: impl FnOnce(&mut Value)) -> Vec<(String, String)> {
    let m = order();
    let mut log = good();
    edit(&mut log);
    match resolve(&m, &log) {
        Ok(_) => Vec::new(),
        Err(es) => es
            .into_iter()
            .map(|e| (e.code.to_string(), e.path))
            .collect(),
    }
}

fn expect(edit: impl FnOnce(&mut Value), code: &str, path: &str) {
    let got = errors(edit);
    assert!(
        got.iter().any(|(c, p)| c == code && p == path),
        "期待 ({code}, {path})、実際 {got:?}"
    );
}

#[test]
fn the_good_log_resolves() {
    assert!(errors(|_| {}).is_empty());
}

#[test]
fn top_level_shape_errors() {
    let m = order();
    for bad in [json!([]), json!("x"), json!(3), json!(null)] {
        let e = resolve(&m, &bad)
            .err()
            .unwrap_or_else(|| panic!("エラーのはず"));
        assert_eq!((e[0].code, e[0].path.as_str()), ("E0701", "$"));
    }
    expect(|l| l["nope"] = json!(1), "E0701", "nope");
    for b in [json!(0), json!("x"), json!(99), json!(-1), json!(2.5)] {
        expect(|l| l["bits"] = b, "E0701", "bits");
    }
    for s in [json!([]), json!("x"), json!({})] {
        expect(|l| l["states"] = s, "E0701", "states");
    }
    expect(|l| l["sigs"] = json!([]), "E0701", "sigs");
    expect(|l| l["static"] = json!([]), "E0701", "static");
    expect(|l| l["states"][1] = json!(5), "E0701", "states[1]");
}

#[test]
fn sig_listing_errors() {
    expect(|l| l["sigs"]["Nope"] = json!(["x"]), "E0702", "sigs.Nope");
    expect(|l| l["sigs"]["Order"] = json!(null), "E0701", "sigs.Order");
    expect(|l| l["sigs"]["Order"] = json!("o1"), "E0701", "sigs.Order");
    expect(
        |l| l["sigs"]["Order"] = json!([1]),
        "E0701",
        "sigs.Order[0]",
    );
    // enum の値は仕様で決まっている
    expect(
        |l| l["sigs"]["Status"] = json!(["Unpaid"]),
        "E0702",
        "sigs.Status",
    );
}

#[test]
fn static_and_state_key_errors() {
    // var のフィールドは static に書けない
    expect(
        |l| l["static"]["status"] = json!([["o1", "Paid"]]),
        "E0702",
        "static.status",
    );
    expect(|l| l["static"]["nope"] = json!([]), "E0702", "static.nope");
    expect(
        |l| l["static"]["Order.nope"] = json!([]),
        "E0702",
        "static.Order.nope",
    );
    expect(
        |l| l["static"]["Nope.items"] = json!([]),
        "E0702",
        "static.Nope.items",
    );
    // 状態のキー
    expect(
        |l| l["states"][0]["nope"] = json!([]),
        "E0702",
        "states[0].nope",
    );
    expect(
        |l| l["states"][0]["sig:Nope"] = json!([]),
        "E0702",
        "states[0].sig:Nope",
    );
    // var でない sig・変わらないフィールドは状態に書けない
    expect(
        |l| l["states"][0]["Order"] = json!(["o1"]),
        "E0702",
        "states[0].Order",
    );
    expect(
        |l| l["states"][0]["items"] = json!([["o1", "i1"]]),
        "E0702",
        "states[0].items",
    );
}

#[test]
fn atom_and_tuple_errors() {
    // 未宣言の原子・タプルの形
    let got = errors(|l| l["states"][0]["status"] = json!([["zzz", "Unpaid"]]));
    assert!(got.iter().any(|(c, _)| c == "E0703"), "{got:?}");
    let got = errors(|l| l["states"][0]["status"] = json!([["o1"]]));
    assert!(got.iter().any(|(c, _)| c == "E0704"), "{got:?}");
    let got = errors(|l| l["states"][0]["status"] = json!([["o1", "Unpaid", "x"]]));
    assert!(got.iter().any(|(c, _)| c == "E0704"), "{got:?}");
    let got = errors(|l| l["states"][0]["status"] = json!("x"));
    assert!(!got.is_empty(), "{got:?}");
    let got = errors(|l| l["states"][0]["status"] = json!([5]));
    assert!(!got.is_empty(), "{got:?}");
    // enum の値でないもの
    let got = errors(|l| l["states"][0]["status"] = json!([["o1", "Nowhere"]]));
    assert!(!got.is_empty(), "{got:?}");
}

#[test]
fn too_many_states_is_a_limit_error() {
    let m = order();
    let mut log = good();
    let one = log["states"][0].clone();
    log["states"] = Value::Array(vec![one; 10_000]);
    let e = resolve(&m, &log)
        .err()
        .unwrap_or_else(|| panic!("上限を超える"));
    assert!(e.iter().any(|x| x.code == "E0706"), "{e:?}");
}

#[test]
fn ambiguous_key_names_are_reported() {
    // sig と同名のフィールドがある仕様では、素の名前の曖昧さを案内する
    let src = "sig A { A: set A, var B: set A }\nsig C { B: set A }\n";
    let l = typeck::load("amb.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    let m = l.model.unwrap();
    // static の B は複数の sig にある
    let e = resolve(&m, &json!({ "static": { "B": [] } }))
        .err()
        .unwrap_or_else(|| panic!("曖昧"));
    assert!(e.iter().any(|x| x.code == "E0702"), "{e:?}");
    // A は sig でありフィールドでもある
    let e = resolve(&m, &json!({ "states": [{ "A": [] }] }))
        .err()
        .unwrap_or_else(|| panic!("曖昧"));
    assert!(e.iter().any(|x| x.code == "E0702"), "{e:?}");
}
