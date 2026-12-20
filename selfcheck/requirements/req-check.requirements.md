# uso800 req check の判定の要件

`req-check.uso` は、`uso800 req check` の判定（`docs/spec/requirements.md` の 1・2 章と 8.1〜8.3 節）を、状態遷移ではなく規則として書いたものです。
要件の表の 1 行を `Req`、仕様の宣言を `Decl`（種類 `DKind`）で表し、「この行にこの診断が出る」を pred で定義しています。
本物の `uso800 req check` との突き合わせは `scripts/selfcheck-req-test.mjs` が行います（`docs/spec/selfcheck.md` の 4.7）。仕様の `Result`（pred で決まった診断・終了コード・ok）が、入力の例を実際のファイルに書き出して回した `req check --json` と一致するかを見ます。

この版は、プラグインのスキル `uso800-requirements` が作った版を、`Result`（突き合わせの対象）と入力の制約（`InputShape`）を足して、人が直したものです。

```sh
uso800 req check selfcheck/requirements/req-check.requirements.md
uso800 check selfcheck/requirements/req-check.uso --all
uso800 test selfcheck/requirements/req-check.uso
```

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-RC-01 | 要件の表の 1 行は、種類を 1 つ持ち、仕様の項目・例の項目・観測・案かどうかで診断が決まる。仕様の宣言は種類で表す | 構造 | Req, Decl, Env | test rowShape, test kindless, test noRowsTable | 要件の表の 1 行 |
| REQ-RC-02 | 種類と仕様の宣言の合い方は 1 章の表のとおり。仕様の項目のどれか 1 つが合えばよい | 構造 | fits | test anyOneMatches, test opNeedsAction, test funOnlyNoMatch, test assumptionByFair | 種類と宣言の種類 |
| REQ-RC-03 | 仕様か例の名前が仕様にない行、または fair の名前が操作でない行には、E1004（エラー）が出る | 構造 | hasE1004 | test unknownNameE1004, test fairNotAction, test cleanRowNoE1004, test exampleBadKeepsE1005 | 診断の番号と行 |
| REQ-RC-04 | 種類と宣言が合わない行には E1005（エラー）が出る。仕様が空の行は、[案] でないときだけ。公平性のない操作は fair に合わない | 構造 | hasE1005 | test mismatchE1005, test emptyE1005, test draftEmptyNoE1005, test plainFairNoMatch | 診断の番号と行 |
| REQ-RC-05 | 活性の行は、仕様に公平性を付けた操作が 1 つもなければ E1006（注意）が出る | 構造 | hasE1006 | test livenessNoFair, test livenessWithFair | 診断の番号と行 |
| REQ-RC-06 | どの要件の行（数えている行）からも指されていない assert には、E1007（注意）が出る | 構造 | hasE1007 | test unreferencedAssert, test referencedAssert | 診断の番号と、メッセージの中の assert の名前 |
| REQ-RC-07 | 例が空の行（仮定を除く）には、E1008（注意）が出る | 構造 | hasE1008 | test noExampleE1008, test assumptionNoExample, test invalidKeepsE1008 | 診断の番号と行 |
| REQ-RC-08 | 要件の文にあいまいな語がある行には、E1009（注意）が出る | 構造 | hasE1009 | test vagueE1009, test notVague | 診断の番号と行 |
| REQ-RC-09 | 操作の行で観測が空なら、E1010（注意）が出る | 構造 | hasE1010 | test opNoObserve, test safetyNoObserve | 診断の番号と行 |
| REQ-RC-10 | [案] の行で仕様が空なら、E1011（注意）が出る | 構造 | hasE1011 | test draftEmptyE1011, test nonDraftE1011 | 診断の番号と行 |
| REQ-RC-11 | 終了コードは、表が読めない・仕様に構文・型の誤りがあるとき 2（仕様が見つからない・読めないのは使い方の誤りで 64。この仕様の範囲外）、対応にエラーがあるとき 1、それ以外は 0。ok は、表が読めて、仕様が読めて、対応にエラー（E1002〜E1005）がないときだけ真 | 構造 | exit0, exit1, exit2, okFlag | test exit0Sat, test exit1Sat, test exit2Sat, test invalidNotOk | 終了コードと ok |
| REQ-RC-12 | 表が読めない（行が 1 つもない表を含む）なら E1001（終了コード 2）、行の形が違えば E1002（エラー）、ID が重なれば E1003（エラー）が出る。E1002 の行は要件として数えない。E1002 の行だけの表は E1001 にならない | 構造 | hasE1001, hasE1002, hasE1003 | test noRowsE1001, test tableMissingNoRows, test badShapeE1002, test dupIdE1003, test dupOnBadShape | 診断の番号と行 |
| REQ-RC-13 | 「仕様」の列に、名前が仕様にない項目（または、操作でない名前の `fair` の項目）がある行には、E1005 を重ねて出さない（「例」の名前の誤りの E1004 とは重なる） | 安全性 | NoDoubleReport | test doubleReportBad | 診断の番号と行 |
| REQ-RC-14 | [案] で仕様が空の行は、E1011（注意）が出て、E1005（エラー）は出ない | 安全性 | DraftEmptyOnlyE1011 | test draftEmptyNoE1005 | 診断の番号と行 |
| REQ-RC-15 | 注意だけで、エラーがなければ、終了コードは 0 で ok は真 | 安全性 | WarningsKeepExit0 | test warningStillExit0 | 終了コードと ok |
| REQ-RC-16 | 終了コードは、0・1・2 のちょうど 1 つ | 安全性 | ExitExclusive | test twoExits | 終了コード |
| REQ-RC-17 | ok が真になるのは、終了コードが 0 のときだけ | 安全性 | OkIffExit0 | test invalidNotOk | 終了コードと ok |
| REQ-RC-18 | 仕様が読めないときは、突き合わせの診断（E1004〜E1007）を出さず、終了コードは 2 で ok は偽 | 安全性 | InvalidSpecSkipsMatching | test exit2Sat, test invalidNotOk, test invalidNoE1004 | 診断の番号と終了コード |
| REQ-RC-19 | 仮定の行には、E1008 を出さない | 安全性 | AssumptionNeverE1008 | test assumptionNoExample | 診断の番号と行 |
| REQ-RC-20 | E1006 が出るのは、活性の行で、公平性を付けた操作がないときだけ（あるときは出ない） | 安全性 | LivenessNeedsFair, E1006OnlyLiveness | test livenessWithFair, test e1006OnPlainSafety | 診断の番号と行 |
| REQ-RC-21 | 数えている行から指された assert には、E1007 を出さない | 安全性 | AssertCoveredNoE1007 | test referencedAssert | 診断の番号と、メッセージの中の assert の名前 |
| REQ-RC-22 | 判定の結果（診断が出る行・assert・終了コード・ok）は、上の規則で一意に決まる。本物の `req check` の結果と突き合わせる対象 | 構造 | Result, ResultDefinition | run ResultSample | 診断の（番号, ID）、終了コード、ok |
| REQ-RC-23 | 入力は、「例」の名前が誤りなら例は空でない・`init` は仕様に高々 1 つ・ID が重なる行には重なる相手の（形の誤りでない）行がある・重なる行は形の誤りでない | 仮定 | InputShape | | |

## 決まっていないこと

- E1003 は「重なったうちの 2 つ目以降の行」に付くが、この仕様では「前の行と重なっている」を行の印（`dupId`）で表しただけで、ID の文字の比べ方までは書いていない
- `fun`・`let` の名前を引ける（E1004 にならない）が、どの種類にも数えない、という決まりは、`Decl` の種類 `KFun` として置いただけで、専用の要件にはしていない
- 要件の文のあいまいな語の判定（`等` が別の言葉の一部のときは数えない、など）は、`vague` の印で表している。文字列の判定は書いていない
- 仕様が読めないときの「仕様のセルが空」は、名前が引けた結果（`specs`・`fairs`・`badSpec`）から作っている。仕様が読めないとき本物は、セルが空かどうかだけで E1011 を決める。突き合わせでは、セルの中身を `specs`・`fairs`・`badSpec` から作っているので、両者は同じになる（`specValid = Off` の例も回している）
- E1004 は、本物は名前（項目）ごとに 1 件、仕様は行ごとに「ある」だけを言う。突き合わせでは E1004 を行ごとにまとめて比べる
- `fair 名前` の名前が操作でないとき、仕様書（`docs/spec/requirements.md` の 8.2）は E1004 だが、本物は E1005（既知のずれ。突き合わせの既定の入力からは外し、`--strict` で入れる。`docs/spec/selfcheck.md` の 4.7）
- E1009 は、同じ語は 1 つの要件につき 1 件で、語が違えば別の診断になる。`vague` は印 1 つなので、件数は表していない
- `操作` の行に `fair 名前` だけを書いたときは合わない（E1005）ものとしている（`uso800 req check` で確認済み）
- 例の名前の誤り（`badExample`）は E1004 を出すが、E1005 は抑えない（`uso800 req check` で確認済み）
