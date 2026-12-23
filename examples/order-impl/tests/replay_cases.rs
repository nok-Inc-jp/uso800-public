//! `uso800 testgen` のケースを実装で再生する（仕様 → 実装の向き）。
//!
//! - accept: 正しい実装は全部受け入れ、残したログは `trace` で `conforms`（全部記録した版も、`refunded` を記録しない部分ログ版も）
//! - reject: 正しい実装は全部拒む
//! - 間違えた版: どのケースが見つけたかを、間違いごとに確かめる（表を `--nocapture` で表示する）

mod common;

use common::{Spec, diverging_transition, gen_opts, spec, status};
use order_impl::replay::{RejectOutcome, ReplayError, replay_accept, replay_reject};
use order_impl::shop::Bug;
use order_impl::trace::Observe;
use serde_json::Value;

fn id(c: &Value) -> String {
    c["id"].as_str().unwrap().to_string()
}

fn accepts(cases: &[Value]) -> Vec<&Value> {
    cases.iter().filter(|c| c["expect"] == "accept").collect()
}

fn rejects(cases: &[Value]) -> Vec<&Value> {
    cases.iter().filter(|c| c["expect"] == "reject").collect()
}

/// 1 つの間違いについて、ケースごとの結果をまとめたもの。
#[derive(Default, Debug)]
struct Found {
    /// accept: 実装が仕様の許す操作を拒んだ（厳しすぎる）。ケースの id と何番目の操作か
    accept_refused: Vec<(String, usize)>,
    /// accept: 実装のログが `trace` で `diverges`。ケースの id と、ずれた遷移の始まりの状態
    accept_diverged: Vec<(String, usize)>,
    /// reject: 実装が拒むべき操作を受け入れた（ゆるすぎる）。ケースの id
    reject_accepted: Vec<String>,
    /// reject: 手前の操作ですでに仕様どおりに動かなかった。ケースの id
    reject_prefix: Vec<String>,
}

fn run_all(spec: &Spec, cases: &[Value], bug: Option<Bug>) -> Found {
    let mut f = Found::default();
    for c in accepts(cases) {
        match replay_accept(c, bug) {
            Ok(t) => {
                let r = spec.trace(&t.to_log(Observe::All));
                if status(&r) == "diverges" {
                    f.accept_diverged
                        .push((id(c), diverging_transition(&r).expect("遷移のずれ")));
                } else {
                    assert_eq!(status(&r), "conforms", "{r:#}");
                }
            }
            Err(ReplayError::Rejected { step, .. }) => f.accept_refused.push((id(c), step)),
            Err(e) => panic!("{}: {e:?}", id(c)),
        }
    }
    for c in rejects(cases) {
        match replay_reject(c, bug).unwrap() {
            RejectOutcome::Rejected => {}
            RejectOutcome::Accepted => f.reject_accepted.push(id(c)),
            RejectOutcome::PrefixDiverged(_) => f.reject_prefix.push(id(c)),
        }
    }
    f
}

fn case_by_id<'a>(cases: &'a [Value], id: &str) -> &'a Value {
    cases.iter().find(|c| c["id"] == id).unwrap()
}

fn attempt_name(c: &Value) -> &str {
    c["attempt"]["name"].as_str().unwrap()
}

/// 拒むべき操作を受け入れたケースの、操作の名前（重複なし）。
fn accepted_attempts(cases: &[Value], f: &Found) -> Vec<String> {
    let mut v: Vec<String> = f
        .reject_accepted
        .iter()
        .map(|i| attempt_name(case_by_id(cases, i)).to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// accept を 10 個、長さ 5、reject を action ごとに 30 個まで。
fn cases(spec: &Spec) -> Vec<Value> {
    spec.cases(&gen_opts(10, 5, 30))
}

#[test]
fn correct_impl_accepts_every_accept_case_and_its_log_conforms() {
    let spec = spec();
    for (count, steps) in [(10, 5), (6, 3), (4, 7)] {
        let all = spec.cases(&gen_opts(count, steps, 2));
        let acc = accepts(&all);
        assert!(!acc.is_empty());
        for c in acc {
            let t = replay_accept(c, None).unwrap_or_else(|e| panic!("{}: {e:?}", id(c)));
            // 実装の操作の列は、ケースの `actions` と同じ長さ
            assert_eq!(t.actions().len(), c["actions"].as_array().unwrap().len());
            // 全部記録したログ
            let r = spec.trace(&t.to_log(Observe::All));
            assert_eq!(status(&r), "conforms", "{} {r:#}", id(c));
            assert_eq!(
                r["tool"]["solver"], "none",
                "未知がなければ評価器だけで調べる"
            );
            // refunded を記録しない実装のログ（部分ログ）。埋め方があるので conforms（SAT で調べる）
            let r = spec.trace(&t.to_log(Observe::WithoutRefunded));
            assert_eq!(status(&r), "conforms", "{} {r:#}", id(c));
            assert_eq!(r["tool"]["solver"], "batsat");
        }
    }
}

#[test]
fn correct_impl_rejects_every_reject_case() {
    let spec = spec();
    let all = cases(&spec);
    let rej = rejects(&all);
    assert!(
        rej.len() >= 50,
        "reject のケースが少なすぎます: {}",
        rej.len()
    );
    for c in rej {
        assert_eq!(
            replay_reject(c, None).unwrap(),
            RejectOutcome::Rejected,
            "{} {}",
            id(c),
            c["reason"]
        );
    }
    // 正しい実装には、何も見つからない
    let f = run_all(&spec, &all, None);
    assert!(f.accept_refused.is_empty() && f.accept_diverged.is_empty());
    assert!(f.reject_accepted.is_empty() && f.reject_prefix.is_empty());
}

/// 間違いごとに、どのケースが見つけたか。表は `cargo test -p order-impl -- --nocapture` で見える。
#[test]
fn each_bug_is_found_by_the_expected_cases() {
    let spec = spec();
    let all = cases(&spec);
    println!(
        "\n間違い                  | accept 拒否 | accept ずれ | reject 受入 | reject 手前でずれ"
    );
    let mut table = Vec::new();
    for bug in Bug::ALL {
        let f = run_all(&spec, &all, Some(bug));
        println!(
            "{:<23} | {:>11} | {:>11} | {:>11} | {:>17}",
            bug.name(),
            f.accept_refused.len(),
            f.accept_diverged.len(),
            f.reject_accepted.len(),
            f.reject_prefix.len()
        );
        table.push((bug, f));
    }
    for (bug, f) in &table {
        match bug {
            // ゆるすぎる版: accept のケース（仕様が許す動き）では見つからない。reject のケースが、
            // 拒むべき操作を受け入れてしまうのを見つける。受け入れた操作は、間違いの action と一致する
            Bug::ShipUnpaid | Bug::PayCancelled | Bug::CancelShipped | Bug::DoubleRefund => {
                assert!(
                    f.accept_refused.is_empty() && f.accept_diverged.is_empty(),
                    "{bug:?}: accept では見つからないはず"
                );
                assert!(
                    !f.reject_accepted.is_empty(),
                    "{bug:?}: reject が見つけるはず"
                );
                let want = match bug {
                    Bug::ShipUnpaid => "ship",
                    Bug::PayCancelled => "pay",
                    Bug::CancelShipped => "cancel",
                    _ => "refund",
                };
                assert_eq!(accepted_attempts(&all, f), [want], "{bug:?}");
                for i in &f.reject_accepted {
                    let c = case_by_id(&all, i);
                    let last = c["states"].as_array().unwrap().last().unwrap().clone();
                    let o = c["attempt"]["args"]["o"].as_str().unwrap();
                    let st = last["status"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|t| t[0] == o)
                        .unwrap()[1]
                        .as_str()
                        .unwrap()
                        .to_string();
                    // 受け入れてしまった理由は、間違いの分かれ道どおり
                    match bug {
                        Bug::ShipUnpaid => assert_eq!(st, "Unpaid", "{i}"),
                        Bug::PayCancelled => assert_eq!(st, "Cancelled", "{i}"),
                        Bug::CancelShipped => assert_eq!(st, "Shipped", "{i}"),
                        _ => assert_eq!(
                            c["failed_guards"],
                            serde_json::json!(["no o.refunded"]),
                            "{i}"
                        ),
                    }
                }
            }
            // 厳しすぎる版: reject では見つからない（拒むのは正しい）。accept のケースを実装が受け入れられない
            Bug::StrictCancel => {
                assert!(f.reject_accepted.is_empty());
                assert!(!f.accept_refused.is_empty(), "accept が見つけるはず");
                for (i, step) in &f.accept_refused {
                    let c = case_by_id(&all, i);
                    // 拒まれたのは `cancel`（支払い済みの注文）
                    assert_eq!(c["actions"][*step]["name"], "cancel", "{i}");
                }
            }
            // 状態を余計に書き換える版: accept のケースの実装のログが、その遷移でずれる
            Bug::RefundRewritesStatus | Bug::CancelTouchesNext => {
                // ずれたログで見つかる。余計に書き換えた状態のせいで、あとの操作を実装が拒む形でも見つかる
                assert!(
                    !f.accept_diverged.is_empty() || !f.accept_refused.is_empty(),
                    "{bug:?}: accept が見つけるはず"
                );
                assert!(f.reject_accepted.is_empty());
                let want = if *bug == Bug::RefundRewritesStatus {
                    "refund"
                } else {
                    "cancel"
                };
                for (i, from) in &f.accept_diverged {
                    let c = case_by_id(&all, i);
                    // ずれた遷移は、間違いの action の遷移
                    assert_eq!(c["actions"][*from]["name"], want, "{bug:?} {i}");
                }
            }
        }
    }
}

/// `refunded` を記録しない（部分ログ）実装でも、返金で status を書き換える間違いは見つかる。
#[test]
fn partial_logs_still_find_the_state_rewriting_bug() {
    let spec = spec();
    let all = cases(&spec);
    // （CancelTouchesNext は、accept のケースでは実装があとの操作を拒むので、ログまで行かない。ランダムな差分テストが見る）
    for bug in [Bug::RefundRewritesStatus] {
        let mut diverged = 0;
        for c in accepts(&all) {
            let Ok(t) = replay_accept(c, Some(bug)) else {
                continue; // 実装が操作を拒んだ（ログ以前に見つかる）
            };
            let r = spec.trace(&t.to_log(Observe::WithoutRefunded));
            if status(&r) == "diverges" {
                diverged += 1;
                assert_eq!(r["tool"]["solver"], "batsat");
                // 見つかる場所は、全部記録したログと同じ
                let full = spec.trace(&t.to_log(Observe::All));
                assert_eq!(
                    diverging_transition(&r),
                    diverging_transition(&full),
                    "{bug:?}"
                );
            } else {
                // 見つからないのは、間違いの分かれ道を通らなかったケースだけ
                let full = spec.trace(&t.to_log(Observe::All));
                assert_eq!(status(&full), "conforms", "{bug:?} {}", id(c));
            }
        }
        assert!(diverged > 0, "{bug:?}");
    }
}
