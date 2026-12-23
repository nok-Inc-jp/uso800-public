//! ランダムな操作の列による差分テスト（Cedar の DRT と同じ考え方）。uso800 を判定役にする。
//!
//! 実装にランダムな操作（種を固定）を投げ、実装が残したログを `trace` にかける。
//!
//! - 正しい実装: ログは全部 `conforms`。実装が拒んだ操作も、仕様が拒むべきもの（`trace` のずれが `guard_failed`）
//! - 間違えた版: どれも少ない回数で見つかり、ずれの場所が間違いの場所（実装が間違いの分かれ道を通った操作）と合う。
//!   さらに「見つかる ⇔ 間違いの分かれ道を通った」（見逃しも誤報もない）
//! - `refunded` を記録しない部分ログでも、同じ（状態を書き換える間違いは見つかる）

mod common;

use common::{Spec, diverging_transition, spec, status};
use order_impl::random::random_run;
use order_impl::shop::Bug;
use order_impl::trace::{Observe, TracedShop, order_atom};
use serde_json::Value;

/// 1 回の実行あたりの操作の試行回数。
const ATTEMPTS: usize = 60;
/// 全部記録したログで試す種の数（`0..SEEDS`）。
const SEEDS: u64 = 200;
/// 部分ログ（SAT を使うので少なめ）で試す種の数。
const PARTIAL_SEEDS: u64 = 40;
/// 間違いが見つかるまでの実行回数の上限（種を固定しているので、毎回同じ数になる）。
const MAX_RUNS_TO_FIND: u64 = 20;

#[derive(Debug, PartialEq, Eq)]
enum Found {
    /// 実装が受け入れた操作の列が、仕様で許されない。ずれた遷移の始まりの状態
    Diverged(usize),
    /// 実装が拒んだ操作を、仕様は許す（厳しすぎる）。拒んだ状態
    TooStrict(usize),
}

/// 拒まれた操作を、仕様も拒むか: 状態を変えずにその操作をしたログを `trace` にかけ、
/// いちばん近い候補（同じ action・同じ引数）が「ガードが偽」ならば、拒むのは正しい。
fn spec_forbids(
    spec: &Spec,
    t: &TracedShop,
    observe: Observe,
    at: usize,
    op: &str,
    order: usize,
) -> bool {
    let rej = t
        .rejected()
        .iter()
        .find(|r| r.at_state == at && r.op.name() == op && r.order == order)
        .unwrap();
    let r = spec.trace(&t.to_log_with_attempt(observe, rej.at_state, rej.op, rej.order));
    // 仕様の操作はどれも状態を変えるので、「状態が変わらない」ログが conforms になることはない
    assert_eq!(status(&r), "diverges", "{r:#}");
    let d = &r["result"]["divergence"];
    let atom = Value::from(vec![order_atom(order)]);
    let c = d["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["action"] == op && c["args"]["o"] == atom)
        .unwrap_or_else(|| panic!("候補がありません: {d:#}"));
    c["verdict"] == "guard_failed"
}

/// 拒んだ操作の判定の覚え書き。仕様が拒むかは、そのときの状態・操作・注文だけで決まるので、同じものは 1 回だけ調べる。
type Cache = std::collections::HashMap<String, bool>;

/// 判定役: 受け入れた操作の列と、拒んだ操作を、仕様に照らす。
fn judge(
    spec: &Spec,
    t: &TracedShop,
    observe: Observe,
    cache: Option<&mut Cache>,
) -> Option<Found> {
    let r = spec.trace(&t.to_log(observe));
    if status(&r) == "diverges" {
        return Some(Found::Diverged(
            diverging_transition(&r).expect("遷移のずれ"),
        ));
    }
    assert_eq!(status(&r), "conforms", "{r:#}");
    if let Some(cache) = cache {
        for rej in t.rejected() {
            let key = format!(
                "{:?} {} {}",
                t.states()[rej.at_state],
                rej.op.name(),
                rej.order
            );
            let forbids = *cache.entry(key).or_insert_with(|| {
                spec_forbids(spec, t, observe, rej.at_state, rej.op.name(), rej.order)
            });
            if !forbids {
                return Some(Found::TooStrict(rej.at_state));
            }
        }
    }
    None
}

#[test]
fn correct_impl_always_conforms_and_its_refusals_are_right() {
    let spec = spec();
    let mut cache = Cache::new();
    let (mut transitions, mut refusals) = (0, 0);
    for seed in 0..SEEDS {
        let t = random_run(seed, None, ATTEMPTS);
        assert_eq!(t.first_deviation(), None);
        assert_eq!(
            judge(&spec, &t, Observe::All, Some(&mut cache)),
            None,
            "種 {seed}"
        );
        transitions += t.actions().len();
        refusals += t.rejected().len();
    }
    // 受け入れた操作も拒んだ操作も、十分な数を試している
    println!(
        "正しい実装: {SEEDS} 回、受け入れた遷移 {transitions} 個、拒んだ操作 {refusals} 個（すべて仕様どおり）"
    );
    assert!(
        transitions > 4 * SEEDS as usize,
        "遷移が少なすぎます: {transitions}"
    );
    assert!(refusals > 4 * SEEDS as usize);
}

#[test]
fn correct_impl_with_partial_logs_conforms() {
    let spec = spec();
    for seed in 0..PARTIAL_SEEDS {
        let t = random_run(seed, None, ATTEMPTS);
        let r = spec.trace(&t.to_log(Observe::WithoutRefunded));
        assert_eq!(status(&r), "conforms", "種 {seed}: {r:#}");
    }
}

/// 間違いごとに: 見つかるまでの回数、見つかる ⇔ 分かれ道を通った、場所が合う。
#[test]
fn every_bug_is_found_quickly_and_at_the_right_place() {
    let spec = spec();
    let mut cache = Cache::new();
    println!("\n間違い                  | 初めて見つかった種 | 見つかった実行数 / {SEEDS}");
    for bug in Bug::ALL {
        let (mut first, mut found_runs) = (None, 0);
        for seed in 0..SEEDS {
            let t = random_run(seed, Some(bug), ATTEMPTS);
            let found = judge(&spec, &t, Observe::All, Some(&mut cache));
            // 見逃しも誤報もない: 見つかる ⇔ 実装が間違いの分かれ道を通った
            assert_eq!(
                found.is_some(),
                t.first_deviation().is_some(),
                "{bug:?} 種 {seed}"
            );
            let Some(found) = found else { continue };
            // ずれの場所が、間違いの場所と合う
            let dev = t.first_deviation().unwrap();
            match found {
                Found::Diverged(from) => assert!(
                    dev.accepted && from == dev.state,
                    "{bug:?} 種 {seed}: {found:?} {dev:?}"
                ),
                Found::TooStrict(at) => assert!(
                    !dev.accepted && at == dev.state,
                    "{bug:?} 種 {seed}: {found:?} {dev:?}"
                ),
            }
            // 厳しすぎる版だけが TooStrict、ほかは Diverged
            assert_eq!(
                matches!(found, Found::TooStrict(_)),
                bug == Bug::StrictCancel,
                "{bug:?}"
            );
            found_runs += 1;
            first.get_or_insert(seed);
        }
        println!(
            "{:<23} | {:>18} | {found_runs}",
            bug.name(),
            first.map_or("なし".into(), |s| s.to_string())
        );
        let first = first.unwrap_or_else(|| panic!("{bug:?} が見つかりません"));
        assert!(
            first < MAX_RUNS_TO_FIND,
            "{bug:?}: 見つかるまでに {} 回かかった",
            first + 1
        );
    }
}

/// `refunded` を記録しない部分ログでも、受け入れた操作が仕様と合わない間違いは、同じ場所で見つかる
/// （拒んだ操作はログに残らないので、厳しすぎる版は見つからない。それは限界）。
#[test]
fn partial_logs_find_the_same_bugs_at_the_same_place() {
    let spec = spec();
    for bug in Bug::ALL {
        let mut found_runs = 0;
        for seed in 0..PARTIAL_SEEDS {
            let t = random_run(seed, Some(bug), ATTEMPTS);
            let found = judge(&spec, &t, Observe::WithoutRefunded, None);
            let accepted_dev = t.first_deviation().filter(|d| d.accepted);
            assert_eq!(found.is_some(), accepted_dev.is_some(), "{bug:?} 種 {seed}");
            if let (Some(Found::Diverged(from)), Some(dev)) = (&found, accepted_dev) {
                assert_eq!(*from, dev.state, "{bug:?} 種 {seed}");
                found_runs += 1;
            }
        }
        if bug == Bug::StrictCancel {
            assert_eq!(found_runs, 0);
        } else {
            assert!(found_runs > 0, "{bug:?} が部分ログで見つかりません");
        }
        println!(
            "部分ログ {:<23}: {found_runs} / {PARTIAL_SEEDS} で見つかった",
            bug.name()
        );
    }
}
