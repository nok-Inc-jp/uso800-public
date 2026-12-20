//! 時相の有名な同値（Round 16）が、形の違ういくつかの仕様で成り立つこと。
//!
//! `p`・`q` はその仕様の「状態の式」（`var` を読む式）。法則は `check` にして、すべて反例なし（`ok`）になるはず。
//! 成り立たない法則（`violation` になるはず）も混ぜて、検査が空振りしていないことを確かめる。

mod common;

use common::{json_of, result_of};
use uso800_core::typeck;

/// 成り立つ法則。`P`・`Q` が状態の式。
const LAWS: &[&str] = &[
    // 双対
    "(historically P) iff (not once not P)",
    "(once P) iff (not historically not P)",
    "(P since Q) iff (not ((not P) triggered (not Q)))",
    "(P triggered Q) iff (not ((not P) since (not Q)))",
    "(P releases Q) iff (not ((not P) until (not Q)))",
    "(P until Q) iff (not ((not P) releases (not Q)))",
    "(always P) iff (not eventually not P)",
    // 連接と after
    "(P ; Q) iff (P and after Q)",
    "(P ; Q ; P) iff (P and after (Q and after P))",
    "always ((after (P ; Q)) iff ((after P) and after after Q))",
    // before と after は打ち消しあう（最初の状態の前はない）
    "always (after before P iff P)",
    "always (before after P implies P)",
    "always (before after P iff (P and before (P or not P)))",
    "not before (P or not P)",
    // 再帰的な特徴づけ
    "always (once P iff (P or before once P))",
    "always (historically P iff (P and (not before (P or not P) or before historically P)))",
    "always ((P since Q) iff (Q or (P and before (P since Q))))",
    "always ((P triggered Q) iff (Q and (P or not before (P or not P) or before (P triggered Q))))",
    "always ((P until Q) iff (Q or (P and after (P until Q))))",
    "always ((P releases Q) iff (Q and (P or after (P releases Q))))",
    // once・historically と未来の演算子
    "(always P) iff (always historically P)",
    "(eventually P) iff (eventually once P)",
    "always (P implies once P)",
    "always (historically P implies P)",
    "always (after once P iff (after P or once P))",
    // 輪を回っても過去は戻らない（輪の中の位置では、1 周目と 2 周目以降で once の値が違いうる）
    "(eventually P) implies (eventually always once P)",
    "(eventually always once P) implies (eventually P)",
    "(always eventually P) implies (always eventually (once P and P))",
    // 入れ子
    "always (once historically P implies once P)",
    "always ((once P and once Q) implies (once (P and once Q) or once (Q and once P)))",
];

/// 成り立たない法則（反例が見つかるはず）。
const FALSE_LAWS: &[&str] = &[
    "always (once P implies historically P)",
    "(P releases Q) iff (P until Q)",
    "(P since Q) iff (Q since P)",
    "always (P implies before P)",
    "(P ; Q) iff (Q ; P)",
];

/// （名前, 仕様の前置き, `P`, `Q`, スコープと steps）
type SpecCase = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

const SPECS: &[SpecCase] = &[
    // var sig だけ。遷移は自由
    (
        "var_sigs",
        "var sig A {}\nvar sig B {}\n",
        "(some A)",
        "(some B)",
        "for 2 but 4 steps",
    ),
    // var のフィールド（操作なし。遷移は自由）。量化子の中で使う
    (
        "free_field",
        "sig N { var mark: lone N }\n",
        "(some n: N | some n.mark)",
        "(all n: N | no n.mark)",
        "for 2 but 4 steps",
    ),
    // 操作と init がある仕様
    (
        "order_like",
        "enum St { New, Paid, Shipped }\n\
         sig O { var st: one St }\n\
         init { all o: O | o.st = New }\n\
         action pay[o: O] { o.st = New  o.st' = Paid }\n\
         action ship[o: O] { o.st = Paid  o.st' = Shipped }\n",
        "(some o: O | o.st = Paid)",
        "(all o: O | o.st = Shipped)",
        "for 2 O, 3 St, 5 steps",
    ),
    // 静的な構造と var の混ざる仕様（`var` でない関係を読む式）
    (
        "static_and_var",
        "sig N { next: lone N, var on: lone N }\n",
        "(some n: N | some n.on)",
        "(some n: N | some n.next and no n.on)",
        "for 3 but 4 steps",
    ),
];

fn spec_src(pre: &str, p: &str, q: &str, scope: &str, laws: &[&str]) -> String {
    let mut src = String::from(pre);
    for l in laws {
        let body = l.replace('P', p).replace('Q', q);
        src.push_str(&format!("check {{ {body} }} {scope}\n"));
    }
    src
}

fn statuses(name: &str, src: &str) -> Vec<String> {
    let loaded = typeck::load(name, src);
    assert!(
        !loaded.has_errors(),
        "{name}: {:?}\n{src}",
        loaded.diagnostics
    );
    let model = loaded.model.unwrap();
    (0..model.commands.len())
        .map(|i| result_of(&model, name, src, i).status.as_str().to_string())
        .collect()
}

#[test]
fn famous_equivalences_hold_in_every_spec() {
    for (name, pre, p, q, scope) in SPECS {
        let src = spec_src(pre, p, q, scope, LAWS);
        let got = statuses(name, &src);
        for (law, st) in LAWS.iter().zip(&got) {
            assert_eq!(st, "ok", "{name}: 成り立つはずの法則に反例が出た: {law}");
        }
    }
}

#[test]
fn false_laws_have_counterexamples() {
    for (name, pre, p, q, scope) in SPECS {
        // 操作と init が状態を縛る仕様では、偶然に成り立つ法則がある（init で P が偽、など）
        if *name == "order_like" {
            continue;
        }
        let src = spec_src(pre, p, q, scope, FALSE_LAWS);
        let got = statuses(name, &src);
        for (law, st) in FALSE_LAWS.iter().zip(&got) {
            assert_eq!(
                st, "violation",
                "{name}: 成り立たない法則に反例が出ない（検査が空振り？）: {law}"
            );
        }
    }
}

#[test]
fn violation_hints_explain_the_past() {
    let src = "var sig P {}\nvar sig Q {}\n\
               check { always (some P implies before some Q) } for 3, 4 steps\n\
               check { always (some P implies once some Q) } for 3, 4 steps\n\
               check { always (some P implies historically no Q) } for 3, 4 steps\n";
    let loaded = typeck::load("hint", src);
    assert!(!loaded.has_errors(), "{:?}", loaded.diagnostics);
    let model = loaded.model.unwrap();
    let hint = |i: usize| {
        let v = json_of(&model, "hint", src, i);
        assert_eq!(v["status"], "violation", "{v}");
        v["result"]["violation"]["hint"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(hint(0).contains("before"), "{}", hint(0));
    assert!(hint(1).contains("成り立ちません"), "{}", hint(1));
    // `historically` は、破れている状態を示す
    assert!(hint(2).contains("で「"), "{}", hint(2));
    assert!(hint(2).contains("破れ"), "{}", hint(2));
}
