//! `diff_spec`: 比較の本体は `uso800_core::diff`（CLI の `uso800 diff` と同じもの）。
//! ここには、出力の JSON Schema（`outputSchema`）のための型と、core の結果からの変換だけを置く。

use schemars::JsonSchema;
use serde::Serialize;
use uso800_core::diff as core_diff;

use crate::schema::FreeObj;
use crate::spec::Spec;

pub use core_diff::tag_diagnostics;

/// 分類の根拠。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct Evidence {
    /// `before ⇒ after` の検査: `holds_in_scope`（反例なし）か `counterexample`。
    pub before_implies_after: String,
    /// `after ⇒ before` の検査。
    pub after_implies_before: String,
    /// 検査したスコープ（結果 JSON の `bounds`。before ⇒ after の検査のもの）。
    pub bounds: Option<FreeObj>,
}

/// 項目 1 つの差。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct DiffItem {
    /// `assert` / `invariant` / `init` / `fair`（操作の公平性。名前は操作の名前）。
    pub kind: String,
    /// 名前（名前のない invariant は `invariant#1`、init は `init`）。
    pub name: String,
    /// `added` / `removed` / `changed`。
    pub change: String,
    /// 変更前の本体（トークンを空白でつないだもの。コメントと空白の違いは見ない）。
    pub before: Option<String>,
    pub after: Option<String>,
    /// `changed` のときの強さの変化: `same_in_scope` / `stronger` / `weaker` / `incomparable` / `unclassified`。
    pub classification: Option<String>,
    pub evidence: Option<Evidence>,
    /// 分類できないときの理由。
    pub reason: Option<String>,
    /// 検証を弱めるおそれがあるときの種類（`assertion_removed`・`assertion_weakened`・`assertion_unclassified`・`assumption_added`・`assumption_strengthened`）。
    pub risk: Option<String>,
    /// 人が読む説明。
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct DiffSummary {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub unchanged: usize,
    /// 検証を弱めるおそれのある変更があるか（あれば人が承認してから使う）。
    pub needs_approval: bool,
}

pub struct DiffResult {
    pub items: Vec<DiffItem>,
    pub summary: DiffSummary,
}

impl From<core_diff::DiffItem> for DiffItem {
    fn from(i: core_diff::DiffItem) -> DiffItem {
        DiffItem {
            kind: i.kind,
            name: i.name,
            change: i.change,
            before: i.before,
            after: i.after,
            classification: i.classification,
            evidence: i.evidence.map(|e| Evidence {
                before_implies_after: e.before_implies_after,
                after_implies_before: e.after_implies_before,
                bounds: e.bounds.map(FreeObj),
            }),
            reason: i.reason,
            risk: i.risk,
            note: i.note,
        }
    }
}

/// 2 つの仕様を比べる。
pub fn diff_specs(before: &Spec, after: &Spec) -> DiffResult {
    fn side(s: &Spec) -> core_diff::SpecRef<'_> {
        core_diff::SpecRef {
            source: &s.source,
            parsed: &s.parsed,
            model: &s.model,
        }
    }
    let r = core_diff::diff_specs(side(before), side(after));
    DiffResult {
        summary: DiffSummary {
            added: r.summary.added,
            removed: r.summary.removed,
            changed: r.summary.changed,
            unchanged: r.summary.unchanged,
            needs_approval: r.summary.needs_approval,
        },
        items: r.items.into_iter().map(DiffItem::from).collect(),
    }
}
