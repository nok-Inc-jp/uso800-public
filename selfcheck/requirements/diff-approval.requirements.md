# uso800 diff の承認の判定の要件

`diff-approval.uso` の要件です。出どころは `docs/spec/requirements.md` の 3 章と 8.4 節、実装は `crates/uso800-core/src/diff.rs` の `risk_of`・`diff_fair` です。本物の `uso800 diff` との突き合わせは `scripts/selfcheck-req-test.mjs` が行います（`docs/spec/selfcheck.md` の 4.7）。仕様の例（項目の種類・変更・分類・`risk`・`needs_approval`・終了コード）を、実際の before・after の仕様に書き出して `diff --json` を回し、項目ごとの `change`・`classification`・`risk`・`needs_approval`・終了コードが一致するかを見ます。

この版は、プラグインのスキル `uso800-requirements` が作った版を、人が直したものです（`structChanged` と `init` の個数と `risk` の個数の規則を足し、点検役の指摘で `StructureRule` の向きと `emptyReport` を直した）。

```sh
uso800 req check diff-approval.requirements.md
uso800 check diff-approval.uso --all
uso800 test diff-approval.uso
```

## 範囲

- 宣言の種類は `assert`・`invariant`・`init` の 3 つに、操作の公平性 `fair` を足した 4 つ。公平性は 8.4 節に書かれているので入れた（別の人が足している最中のため、8.4 節が変わったらここも直す）
- 変更は `added`・`removed`・`changed` の 3 つ。`changed` のときの分類は `stronger`・`weaker`・`incomparable`・`unclassified`・`same_in_scope` の 5 つ
- 項目が `unchanged`（本文が同じ）なら、そもそも項目にならない。終了コード 2（仕様の誤り）と 64（使い方の誤り）は、この仕様の外

## 実装に合わせて決めたこと

- `fair` の `changed` は、実装では `same_in_scope` にならない（同じ意味なら `unchanged`）。`unclassified` にもならない。仕様では、この 2 つを `fair` の `changed` に出ないものとして置いた
- `incomparable` の表明に付く名前は紛らわしいが `assertion_weakened`（実装の名前）。
- `incomparable` の表明は、`assertion_weakened` が付く。`assertion_unclassified` との使い分けは、実装（`risk_of`）に合わせた

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-DAP-01 | 比べる項目の宣言の種類は、`assert`・`invariant`・`init`・`fair` の 4 つ。変更は追加・削除・変更の 3 つ。変更のときの分類は、強くなった・弱くなった・比べられない・分類できない・同じ意味の 5 つ | 構造 | Item, Kind, Change, Class | test kindAssert, test kindInvariant, test kindInit, test kindFair | 項目の種類、変更、分類 |
| REQ-DAP-02 | 分類は、変更（`changed`）のときだけ付く。`fair` の変更は、強い・弱い・比べられないのどれかで、分類できないや同じ意味にはならない | 構造 | classOnlyWhenChanged | test classOnAdded, test noClassChanged, test fairUnclassified, test sameFair | 項目の分類 |
| REQ-DAP-03 | 表明（`assert`）を削除すると、必ず `assertion_removed` が付く。承認が要り、終了コードは 1 になる | 安全性 | AssertRemovedFlagged | test removeAssert, test removeAssertZero | 項目の `risk`、`needs_approval`、終了コード |
| REQ-DAP-04 | 表明は、追加しても、強くなっても、同じ意味に変わっても、`risk` は付かない。そうした変更だけなら、終了コードは 0 | 安全性 | AssertSafeChanges | test addAssertOnly, test addAssertOne | 項目の `risk`、終了コード |
| REQ-DAP-05 | 表明が弱くなったときと比べられないときは `assertion_weakened`、分類できないときは `assertion_unclassified` が付き、承認が要る | 安全性 | AssertWeakFlagged | test weakAssert, test incomparableAssert, test unclassAssert | 項目の `risk` |
| REQ-DAP-06 | 仮定（`invariant`・`init`・`fair`）を追加すると `assumption_added` が付く。強くなったとき・比べられないとき・分類できないときは `assumption_strengthened` が付く。どちらも承認が要る | 安全性 | AssumptionFlagged | test addInit, test addInvariantZero, test addFairZero | 項目の `risk` |
| REQ-DAP-07 | 仮定は、削除しても、弱くなっても、同じ意味に変わっても、`risk` は付かない。そうした変更だけなら、終了コードは 0 | 安全性 | AssumptionSafeChanges | test removeInvariant, test removeInvariantOne | 項目の `risk`、終了コード |
| REQ-DAP-08 | 項目の変更に `risk` が付く条件は REQ-DAP-03〜07 のとおり。`needs_approval` は、どれかの項目に `risk` が付くときだけ真になり、付くなら必ず真になる。項目がなければ偽 | 安全性 | risky, summaryRule, ApprovalOnlyIfRisky, RiskyNeedsApproval | run ApprovalNeeded, run NoApproval, test emptyReport | `needs_approval`、項目の `risk` |
| REQ-DAP-09 | 終了コードは 0 か 1（仕様の誤りの 2 と使い方の誤りの 64 は除く）。1 になるのは承認が要るとき（`needs_approval` が真）だけで、承認が要らなければ 0 | 安全性 | ExitFollowsApproval | test exitOneNoRisk | 終了コード |
| REQ-DAP-10 | `risk` は 1 項目に高々 1 つ。表明には `assertion_*`、仮定には `assumption_*` だけが付き、`risk` が付くのは `risky` の項目だけ | 安全性 | RiskNamesMatchKind | test assertWithAssumptionRisk, test assumptionWithAssertionRisk, test weakenedHasRisk, test riskRemoved, test riskAdded, test riskStrengthened, test fiveRisksTogether | 項目の `risk` |
| REQ-DAP-11 | 宣言（sig・フィールド・述語・操作）も変わっているときは、変わった項目（`fair` を除く）の強さを比べられず、分類は `unclassified` になる（宣言が変わっていなくても、検査が最後までできないときは `unclassified` になりうる） | 構造 | StructureRule | test unclassifiedRisk, test unclassifiedOtherCause, test fiveRisksTogether | 項目の分類 |
| REQ-DAP-12 | `init` は仕様に高々 1 つで、比較の項目としても高々 1 つ | 構造 | InitOnce | test initTwice | 項目の種類 |

## 点検役の指摘への対応

- `needs_approval` と終了コードの assert が定義の言い直しになる指摘: `risk` の欄（`riskFromTable`）と、`risky` の別の書き方でつないだ。ただし `needs_approval = 項目の risk の有無` という規則そのものは、仕様書（3 章）の定義なので不変条件に置いており、assert はこの規則の言い直しの部分が残る。実装との突き合わせ（本物の `uso800 diff`）が本体
- 表の言い直しになる assert（REQ-DAP-03〜07）も同じ。実装の `risk_of` との総当たりは、突き合わせの段で行う
