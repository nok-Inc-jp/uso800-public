//! テストの共通部品: uso800（判定役）を `uso800-core` の API で直接呼ぶ。
//!
//! CLI（`uso800 trace`・`uso800 testgen`）と同じ関数を呼んでいるので、結果は同じ。CLI の使い方は
//! `docs/guide/implementation-testing.md`。

#![allow(dead_code)] // テストファイルごとに使う部品が違う

use serde_json::Value;
use uso800_core::concurrent::MergeOptions;
use uso800_core::conformance::{check_log, check_log_merge};
use uso800_core::model::Model;
use uso800_core::result::SourceInfo;
use uso800_core::run::testgen::{GenOptions, generate_json};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

/// `examples/order.uso` を読み込んだ仕様。
pub struct Spec {
    pub model: Model,
    pub text: String,
}

pub fn spec() -> Spec {
    let path = format!("{}/../order.uso", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("examples/order.uso を読めません");
    let loaded = typeck::load("order.uso", &text);
    assert!(!loaded.has_errors(), "{:?}", loaded.diagnostics);
    Spec {
        model: loaded.model.expect("仕様の型検査に失敗"),
        text,
    }
}

impl Spec {
    /// ログを仕様に照らす（`uso800 trace` と同じ）。結果 JSON を返す。
    /// 未知（`unobserved`・`null`）を含むログは SAT で調べる（BatSat）。
    pub fn trace(&self, log: &Value) -> Value {
        let src = SourceInfo {
            file: "order.uso",
            text: &self.text,
        };
        let r = check_log(&self.model, &src, &[], "impl-log.json", log);
        serde_json::to_value(r).expect("結果を JSON にできません")
    }

    /// 並行・分散のログ（`nodes`）を 1 列に並べて調べる（`uso800 trace` と同じ）。
    pub fn merge(&self, log: &Value, opts: &MergeOptions) -> Value {
        let src = SourceInfo {
            file: "order.uso",
            text: &self.text,
        };
        let r = check_log_merge(&self.model, &src, &[], "impl-log.json", log, opts);
        serde_json::to_value(r).expect("結果を JSON にできません")
    }

    /// テストケースを作る（`uso800 testgen` と同じ）。`cases` の配列を返す。
    pub fn cases(&self, opts: &GenOptions) -> Vec<Value> {
        let src = SourceInfo {
            file: "order.uso",
            text: &self.text,
        };
        let g = generate_json::<BatSatBackend>(&self.model, &src, &[], opts);
        let v = serde_json::to_value(g).expect("結果を JSON にできません");
        assert_eq!(v["status"], "ok", "{}", v["diagnostics"]);
        v["cases"].as_array().expect("cases").clone()
    }
}

pub fn status(r: &Value) -> &str {
    r["status"].as_str().expect("status")
}

/// `diverges` のときの、ずれた遷移の始まりの状態の番号。
pub fn diverging_transition(r: &Value) -> Option<usize> {
    let d = &r["result"]["divergence"];
    if d.is_null() {
        return None;
    }
    assert_eq!(d["kind"], "transition", "{d:#}");
    d["transition"]["from"].as_u64().map(|n| n as usize)
}

pub fn gen_opts(count: usize, steps: usize, rejects: usize) -> GenOptions {
    GenOptions {
        count,
        steps,
        rejects_per_action: rejects,
        ..GenOptions::default()
    }
}
