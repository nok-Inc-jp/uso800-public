//! 操作の発生 `a[args]`（Round 26。grammar 21 章）。
//!
//! 1. `tests/occurrence/*.uso` の先頭の `// expect: a, b, c` は、コマンドごとの結果（`ok` `violation` `sat` `unsat`）。
//!    `// expect-off:` があれば、`option fairness = off` のときの結果。反例・例のトレースは評価器で検算する
//! 2. 型検査: 使える場所・使えない場所（操作の本体は E0430）、引数の数・項数、名前の重複
//! 3. 手で展開した「本体とフレーム」の式との同値（`check` で両方向。展開を 1 つ壊すと破れる）
//! 4. 公平性・無界の検査・`check inductive`・`check deadlock`・ログ（`uso800 trace`）との組み合わせ
//!
//! 総当たりとの突き合わせは `temporal_brute_occurs.rs`。

mod common;

use serde_json::json;
use uso800_core::conformance::check_log;
use uso800_core::model::Model;
use uso800_core::result::{SourceInfo, status_of_meta};
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

/// エラーの診断のコード（警告は除く）。
fn codes(src: &str) -> Vec<String> {
    typeck::load("t.uso", src)
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.code.to_string())
        .collect()
}

fn directive<'a>(src: &'a str, key: &str) -> Option<Vec<&'a str>> {
    let prefix = format!("// {key}:");
    src.lines()
        .take_while(|l| l.starts_with("//"))
        .find_map(|l| l.strip_prefix(prefix.as_str()))
        .map(|s| s.split(',').map(str::trim).collect())
}

fn specs() -> Vec<(String, String)> {
    let dir = format!("{}/tests/occurrence", env!("CARGO_MANIFEST_DIR"));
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

/// コマンドを解いた結果のステータス。反例・例のトレースは評価器で検算する。
fn status_of(model: &Model, i: usize) -> String {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    if let OutcomeKind::Sat(s) = &o.kind
        && !p.meta.deadlock
        && let Some(t) = s.trace.as_deref()
    {
        let v = p.verify_trace(Some(t), &s.witness).unwrap();
        assert!(v.ok, "トレースが検算に通りません: {}", v.reason);
    }
    status_of_meta(&p.meta, &o.kind).as_str().to_string()
}

#[test]
fn occurrence_specs_match_their_expectations() {
    let all = specs();
    assert!(all.len() >= 5, "仕様が少なすぎます");
    let mut failures = Vec::new();
    for (name, src) in &all {
        let model = load(name, src);
        let want =
            directive(src, "expect").unwrap_or_else(|| panic!("{name}: expect がありません"));
        assert_eq!(want.len(), model.commands.len(), "{name}: コマンドの数");
        for (i, w) in want.iter().enumerate() {
            let got = status_of(&model, i);
            if got != *w {
                failures.push(format!("{name}#{i}: {got}（期待 {w}）"));
            }
            // 「反例なし」が空振りでない
            if *w == "ok" {
                let v = common::json_of(&model, name, src, i);
                let vacuous = v["diagnostics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|d| d["code"] == "E0331");
                if vacuous {
                    failures.push(format!("{name}#{i}: 空振りです（E0331）"));
                }
            }
        }
        if let Some(off) = directive(src, "expect-off") {
            let mut m = model.clone();
            m.options.fairness = false;
            for (i, w) in off.iter().enumerate() {
                let got = status_of(&m, i);
                if got != *w {
                    failures.push(format!("{name}#{i}: 公平性なし {got}（期待 {w}）"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ---- 型検査 ----

const BASE: &str = "\
enum Status { Unpaid, Paid, Shipped }
sig Order { var status: one Status, var refunded: lone Order }
init { all o: Order | o.status = Unpaid }
action pay[o: Order] { o.status = Unpaid  o.status' = Paid }
action ship[o: Order] { o.status = Paid  o.status' = Shipped }
";

#[test]
fn occurrences_are_allowed_in_properties_invariants_init_and_predicates() {
    let src = format!(
        "{BASE}
pred shippedBeforePaid[o: Order] {{ ship[o] and not once pay[o] }}
invariant NoDoubleShip {{ all o: Order | ship[o] implies not before once ship[o] }}
assert A {{ always (all o: Order | not shippedBeforePaid[o]) }}
fun ships: set Order {{ {{ o: Order | ship[o] }} }}
check A for 2 Order, 4 steps
run {{ eventually some ships }} for 2 Order, 4 steps
"
    );
    assert!(codes(&src).is_empty(), "{:?}", codes(&src));
    // 引数のない操作は、名前だけでも書ける
    let src = "var sig S {}\naction go { some S' }\nassert A { always (go or not go) }\ncheck A for 2 S, 3 steps\n";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
}

#[test]
fn occurrence_in_an_action_body_is_e0430() {
    // 直接
    let src = format!("{BASE}action both[o: Order] {{ pay[o] }}\n");
    assert_eq!(codes(&src), vec!["E0430"], "{:?}", codes(&src));
    // 述語・関数の中（その述語を操作の本体が呼ぶ）
    let src = format!(
        "{BASE}pred p[o: Order] {{ ship[o] }}\naction wrap[o: Order] {{ p[o] and o.status' = o.status }}\n"
    );
    assert_eq!(codes(&src), vec!["E0430"], "{:?}", codes(&src));
    // 述語が操作の本体から呼ばれなければよい
    let src = format!(
        "{BASE}pred p[o: Order] {{ ship[o] }}\nassert A {{ always (all o: Order | p[o] implies once pay[o]) }}\n"
    );
    assert!(codes(&src).is_empty(), "{:?}", codes(&src));
    // 自分自身を呼ぶ形も同じ
    let src = format!("{BASE}action loopy[o: Order] {{ loopy[o] }}\n");
    assert_eq!(codes(&src), vec!["E0430"], "{:?}", codes(&src));
}

#[test]
fn occurrence_arguments_are_checked_like_a_predicate_call() {
    // 引数の数
    let src = format!("{BASE}assert A {{ always (all o: Order | ship[o, o]) }}\n");
    assert!(
        codes(&src).contains(&"E0305".to_string()),
        "{:?}",
        codes(&src)
    );
    // 項数（2 項の関係を 1 項の引数に）
    let src = format!("{BASE}assert A {{ always ship[refunded] }}\n");
    assert!(
        codes(&src).contains(&"E0304".to_string()),
        "{:?}",
        codes(&src)
    );
    // 真偽値は引数にならない
    let src = format!("{BASE}assert A {{ always ship[some Order] }}\n");
    assert!(
        codes(&src).contains(&"E0301".to_string()),
        "{:?}",
        codes(&src)
    );
    // 名前が見つからない（近い名前の操作を提案する）
    let l = typeck::load(
        "t.uso",
        &format!("{BASE}assert A {{ always (all o: Order | shipp[o]) }}\n"),
    );
    let d = l
        .diagnostics
        .iter()
        .find(|d| d.code == "E0303")
        .expect("E0303");
    assert!(d.message.contains("ship"), "{}", d.message);
}

#[test]
fn an_action_shares_its_namespace_with_predicates_and_sigs() {
    let src = format!("{BASE}pred pay[o: Order] {{ some o }}\n");
    assert!(
        codes(&src).contains(&"E0306".to_string()),
        "{:?}",
        codes(&src)
    );
    let src = format!("{BASE}action pay[o: Order] {{ o.status = Unpaid }}\n");
    assert!(
        codes(&src).contains(&"E0306".to_string()),
        "{:?}",
        codes(&src)
    );
    let src = "sig ship {}\nvar sig S {}\naction ship { some S' }\n";
    assert!(
        codes(src).contains(&"E0306".to_string()),
        "{:?}",
        codes(src)
    );
}

// ---- 手で展開した「本体とフレーム」との同値 ----

fn expanded(action: &str, o: &str, with_frame: bool) -> String {
    let fr = |f: &str| {
        if with_frame {
            format!(" and (all p: Order - {o} | p.{f}' = p.{f})")
        } else {
            String::new()
        }
    };
    match action {
        "pay" => format!(
            "({o} in Order and {o}.status = Unpaid and {o}.status' = Paid{} and refunded' = refunded)",
            fr("status")
        ),
        "ship" => format!(
            "({o} in Order and {o}.status = Paid and {o}.status' = Shipped{} and refunded' = refunded)",
            fr("status")
        ),
        "refund" => format!(
            "({o} in Order and {o}.status = Shipped and no {o}.refunded and {o}.refunded' = {o}{} and status' = status)",
            fr("refunded")
        ),
        _ => unreachable!(),
    }
}

const EQ_BASE: &str = "\
enum Status { Unpaid, Paid, Shipped }
sig Order { var status: one Status, var refunded: lone Order }
init { all o: Order | o.status = Unpaid and no o.refunded }
action pay[o: Order] { o.status = Unpaid  o.status' = Paid }
action ship[o: Order] { o.status = Paid  o.status' = Shipped }
action refund[o: Order] { o.status = Shipped and no o.refunded and o.refunded' = o }
";

fn solve_all(src: &str) -> Vec<String> {
    let model = load("eq.uso", src);
    (0..model.commands.len())
        .map(|i| status_of(&model, i))
        .collect()
}

#[test]
fn an_occurrence_equals_the_hand_expanded_body_and_frame() {
    let mut src = String::from(EQ_BASE);
    for a in ["pay", "ship", "refund"] {
        src.push_str(&format!(
            "assert Eq_{a} {{ always (all o: Order | {a}[o] iff {}) }}\ncheck Eq_{a} for 2 Order, 6 steps\n",
            expanded(a, "o", true)
        ));
    }
    // 性質ごと展開した式との同値（両方向。`iff` が成り立つ）
    src.push_str(&format!(
        "assert Prop {{ (always (all o: Order | ship[o] implies once pay[o])) iff (always (all o: Order | {} implies once {})) }}\ncheck Prop for 2 Order, 6 steps\n",
        expanded("ship", "o", true),
        expanded("pay", "o", true),
    ));
    src.push_str(&format!(
        "assert Prop2 {{ (always (all o: Order | refund[o] implies before once ship[o])) iff (always (all o: Order | {} implies before once {})) }}\ncheck Prop2 for 2 Order, 6 steps\n",
        expanded("refund", "o", true),
        expanded("ship", "o", true),
    ));
    assert_eq!(solve_all(&src), vec!["ok"; 5], "{src}");
    // 対照: 展開を 1 つ壊すと、同値でなくなる（上の `ok` が空振りでないことの確認）
    let mut src = String::from(EQ_BASE);
    src.push_str(&format!(
        "assert Eq_pay {{ always (all o: Order | pay[o] iff {}) }}\ncheck Eq_pay for 2 Order, 6 steps\n",
        expanded("pay", "o", true).replace("status' = Paid", "status' = Shipped")
    ));
    src.push_str(&format!(
        "assert Eq_ship {{ always (all o: Order | ship[o] iff {}) }}\ncheck Eq_ship for 2 Order, 6 steps\n",
        expanded("ship", "o", true).replace("status = Paid", "status = Unpaid")
    ));
    assert_eq!(solve_all(&src), vec!["violation"; 2], "{src}");
}

/// 操作の発生を使わず、述語に展開した式でも、検査の答えが同じ（反例のあるなしが一致）。
#[test]
fn false_properties_agree_with_their_expansion() {
    let mut src = String::from(EQ_BASE);
    src.push_str(&format!(
        "assert Lie {{ always (all o: Order | ship[o] implies once refund[o]) }}\ncheck Lie for 2 Order, 6 steps\n\
         assert LieExp {{ always (all o: Order | {} implies once {}) }}\ncheck LieExp for 2 Order, 6 steps\n",
        expanded("ship", "o", true),
        expanded("refund", "o", true),
    ));
    assert_eq!(solve_all(&src), vec!["violation", "violation"], "{src}");
}

// ---- 公平性・無界・inductive・deadlock ----

#[test]
fn fairness_is_unchanged_by_occurrences_in_other_places() {
    // 公平性の「実行」は発生と同じ意味: 公平な操作の発生は、公平なトレースの輪で何度も起きる
    let src = "\
sig Order { var paid: lone Order, var shipped: lone Order }
init { no Order.paid and no Order.shipped }
action pay[o: Order] { no o.paid and o.paid' = o }
fair action ship[o: Order] { some o.paid and no o.shipped and o.shipped' = o }
assert Done { (some o: Order | pay[o]) implies eventually (some o: Order | ship[o]) }
check Done for 1 Order, 4 steps
";
    // pay が起きれば ship は実行できる（弱い公平性）ので、いつか起きる
    assert_eq!(solve_all(src), vec!["ok"]);
}

#[test]
fn unbounded_steps_refuse_occurrences_with_a_reason() {
    let src = format!(
        "{BASE}assert A {{ always (all o: Order | ship[o] implies o.status = Paid) }}\ncheck A for 2 Order, unbounded steps\n"
    );
    let model = load("u.uso", &src);
    let blockers = uso800_core::run::unbounded_blockers(&model, 0);
    assert!(!blockers.is_empty());
    let p = prepare_command(&model, 0).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    assert!(
        matches!(o.kind, OutcomeKind::Unsupported(_)),
        "{:?}",
        o.kind
    );
    let v = common::json_of(&model, "u.uso", &src, 0);
    assert_eq!(v["status"], "unsupported", "{v:#}");
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0390"),
        "{v:#}"
    );
    // 発生を含む `invariant` があっても、安全性の無界の検査は断られる（時相の invariant と同じ）
    let src = format!(
        "{BASE}invariant I {{ all o: Order | ship[o] implies o.status = Paid }}\nassert A {{ always (all o: Order | o.status in Status) }}\ncheck A for 2 Order, unbounded steps\n"
    );
    let model = load("u2.uso", &src);
    assert!(!uso800_core::run::unbounded_blockers(&model, 0).is_empty());
}

#[test]
fn check_inductive_refuses_occurrences() {
    let src = format!(
        "{BASE}assert A {{ always (all o: Order | ship[o] implies o.status = Paid) }}\ncheck inductive A for 2 Order\n"
    );
    assert!(
        codes(&src).contains(&"E0420".to_string()),
        "{:?}",
        codes(&src)
    );
}

#[test]
fn check_deadlock_works_with_an_invariant_using_occurrences() {
    // 行き止まりの最後の状態の遷移は、自分に戻る（変わらない）ものとして読まれる
    let src = format!(
        "{BASE}invariant NoShipFromUnpaid {{ all o: Order | ship[o] implies o.status = Paid }}\ncheck deadlock for 1 Order, 6 steps\n"
    );
    let model = load("d.uso", &src);
    let s = status_of(&model, 0);
    assert!(s == "deadlock" || s == "ok", "{s}");
}

// ---- ログ（`uso800 trace`） ----

fn log_check(spec: &str, log: &serde_json::Value) -> serde_json::Value {
    let model = load("spec.uso", spec);
    let src = SourceInfo {
        file: "spec.uso",
        text: spec,
    };
    serde_json::to_value(check_log(&model, &src, &[], "log.json", log)).unwrap()
}

#[test]
fn invariants_with_occurrences_are_checked_on_logs_by_consistency() {
    // `init` は付けない（状態 0 を自由にして、`invariant` だけが破れる場面を作る）
    let spec = format!(
        "{}invariant ShipAfterPay {{ all o: Order | ship[o] implies once pay[o] }}\n",
        BASE.replace("init { all o: Order | o.status = Unpaid }\n", "")
    );
    let ok = json!({
        "sigs": { "Order": ["o1"] },
        "states": [
            { "status": [["o1", "Unpaid"]], "refunded": [] },
            { "status": [["o1", "Paid"]], "refunded": [] },
            { "status": [["o1", "Shipped"]], "refunded": [] }
        ],
        "actions": [ { "name": "pay", "args": { "o": "o1" } }, { "name": "ship", "args": { "o": "o1" } } ]
    });
    assert_eq!(log_check(&spec, &ok)["status"], "conforms");
    // `actions` を書かなくても同じ（発生は、遷移が本体とフレームを満たすかで決まる。ログの action 名には依らない）
    let mut no_actions = ok.clone();
    no_actions.as_object_mut().unwrap().remove("actions");
    assert_eq!(log_check(&spec, &no_actions)["status"], "conforms");
    // 支払いのない出荷（Paid で始まるログ）: 状態 0 の ship の発生は、once pay[o] が偽なので invariant が破れる
    let bad = json!({
        "sigs": { "Order": ["o1"] },
        "states": [
            { "status": [["o1", "Paid"]], "refunded": [] },
            { "status": [["o1", "Shipped"]], "refunded": [] }
        ]
    });
    let r = log_check(&spec, &bad);
    assert_eq!(r["status"], "diverges", "{r:#}");
    assert_eq!(r["result"]["divergence"]["kind"], "invariant", "{r:#}");
}

#[test]
fn partial_logs_agree_with_complete_logs_on_occurrences() {
    let spec = format!(
        "{}invariant ShipAfterPay {{ all o: Order | ship[o] implies once pay[o] }}\n",
        BASE.replace("init { all o: Order | o.status = Unpaid }\n", "")
    );
    // 状態 0 の status が未知（null）。Paid で始まるとき ship の発生で破れるので、Unpaid で埋める解が 1 つだけある
    let partial = json!({
        "sigs": { "Order": ["o1"] },
        "unobserved": ["refunded"],
        "states": [
            { "status": null },
            { "status": [["o1", "Paid"]] },
            { "status": [["o1", "Shipped"]] }
        ]
    });
    let r = log_check(&spec, &partial);
    assert_eq!(r["status"], "conforms", "{r:#}");
    // 未知の状態 0 が Paid でなければならないログ（Paid → Shipped の ship が、pay なしに起きる）は、埋め方がなくずれる
    let partial_bad = json!({
        "sigs": { "Order": ["o1"] },
        "unobserved": ["refunded"],
        "states": [
            { "status": [["o1", "Paid"]] },
            { "status": null },
            { "status": [["o1", "Shipped"]] }
        ]
    });
    let r = log_check(&spec, &partial_bad);
    assert_eq!(r["status"], "diverges", "{r:#}");
}
