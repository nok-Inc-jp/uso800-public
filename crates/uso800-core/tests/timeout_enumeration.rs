//! Round 25: 解の数え上げ（`solve_many`・`explore`）と部分ログの埋め方の列挙が、時間の上限で止まったとき、
//! 「尽きた」ではなく「時間切れ」と区別できること（`uso800_sat::time_limit_hit`）。
//!
//! 時間に頼らず決定的にするため、最初の解を受け取るコールバックの中で上限の時刻を過ぎるまで眠る。
//! 次の `solve` は、最初の停止判定（最初の呼び出し）で期限切れと分かり、`Unknown` で戻る。

use std::time::Duration;

use serde_json::json;
use uso800_core::concurrent::MergeOptions;
use uso800_core::conformance::check_log_opts;
use uso800_core::result::SourceInfo;
use uso800_core::run::explore::ExploreOp;
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::{BatSatBackend, set_time_limit, time_limit_hit};
use uso800_core::typeck;

const SPEC: &str = "sig A { f: set A }\nrun { some A } for exactly 3 A\n";

fn load(src: &str) -> uso800_core::model::Model {
    let l = typeck::load("t.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    l.model.unwrap()
}

#[test]
fn the_flag_is_down_without_a_limit_and_after_an_exhausted_search() {
    let m = load(SPEC);
    let p = prepare_command(&m, 0).unwrap();
    // 上限なし: 全部の解を数え上げて尽きる。時間切れの印はない
    let _g = set_time_limit(None);
    let mut n = 0;
    let exhausted = p.solve_many(&mut BatSatBackend::new(), 1000, |_| n += 1);
    assert!(exhausted, "{n}");
    assert!(!time_limit_hit());
    // 長い上限: 同じ
    let _g = set_time_limit(Some(600.0));
    let exhausted = p.solve_many(&mut BatSatBackend::new(), 1000, |_| ());
    assert!(exhausted);
    assert!(!time_limit_hit());
}

#[test]
fn solve_many_stopped_by_the_limit_is_not_exhausted_and_sets_the_flag() {
    let m = load(SPEC);
    let p = prepare_command(&m, 0).unwrap();
    let _g = set_time_limit(Some(0.05));
    assert!(!time_limit_hit());
    let mut sats = 0;
    let exhausted = p.solve_many(&mut BatSatBackend::new(), 1000, |o| {
        if matches!(o.kind, OutcomeKind::Sat(_)) {
            sats += 1;
            // 期限を過ぎるまで眠る
            std::thread::sleep(Duration::from_millis(120));
        }
    });
    assert_eq!(sats, 1, "最初の解のあと、時間切れで止まる");
    assert!(!exhausted, "時間切れを「尽きた」と言ってはいけない");
    assert!(time_limit_hit());
    // 上限を付け直すと、印は下りる
    let _g2 = set_time_limit(Some(600.0));
    assert!(!time_limit_hit());
}

#[test]
fn explore_stopped_by_the_limit_is_not_exhausted_and_sets_the_flag() {
    let m = load(SPEC);
    let p = prepare_command(&m, 0).unwrap();
    let mut b = BatSatBackend::new();
    let anchor = match p.solve(&mut b).kind {
        OutcomeKind::Sat(s) => *s,
        k => panic!("{k:?}"),
    };
    // 上限なし: 別の config は何個もあり、M = 3 で止まる（尽きていない・時間切れでもない）
    let _g = set_time_limit(None);
    let mut n = 0;
    let ex = p
        .explore::<BatSatBackend>(&anchor, ExploreOp::NewConfig, 3, |_| n += 1)
        .unwrap();
    assert_eq!(n, 3);
    assert!(!ex);
    assert!(!time_limit_hit());
    // 上限あり: 最初の解のあとで時間切れ
    let _g = set_time_limit(Some(0.05));
    let mut n = 0;
    let ex = p
        .explore::<BatSatBackend>(&anchor, ExploreOp::NewConfig, 50, |o| {
            if matches!(o.kind, OutcomeKind::Sat(_)) {
                n += 1;
                std::thread::sleep(Duration::from_millis(120));
            }
        })
        .unwrap();
    assert_eq!(n, 1);
    assert!(!ex, "時間切れを「尽きた」と言ってはいけない");
    assert!(time_limit_hit());
}

#[test]
fn partial_completions_stopped_by_the_limit_are_marked_timed_out() {
    // 上限が最初から切れているときは、埋め方が 1 つも見つからず、status が timeout になる
    let s = std::fs::read_to_string(format!(
        "{}/../../examples/order.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let m = load(&s);
    let src = SourceInfo {
        file: "order.uso",
        text: &s,
    };
    let log = json!({
        "sigs": { "Order": ["o1"], "Item": ["i1"] },
        "static": { "items": [["o1", "i1"]] },
        "states": [ { "status": [["o1", "Unpaid"]] }, { "status": null } ]
    });
    let opts = MergeOptions {
        completions: 5,
        ..MergeOptions::default()
    };
    let _g = set_time_limit(Some(1e-9));
    let r = check_log_opts::<BatSatBackend>(&m, &src, &[], "log.json", &log, &opts);
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["status"], "timeout", "{v:#}");
    assert!(v["result"].is_null());
    assert_eq!(
        v["diagnostics"].as_array().unwrap().last().unwrap()["code"],
        "E0902"
    );
    // 上限なしなら、同じログは埋まる
    let _g2 = set_time_limit(None);
    let r = check_log_opts::<BatSatBackend>(&m, &src, &[], "log.json", &log, &opts);
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["status"], "conforms", "{v:#}");
    assert!(
        v["result"]["partial"]["completions"]["found"]
            .as_u64()
            .unwrap()
            >= 1
    );
}
