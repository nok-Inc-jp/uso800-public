# 用語集 7: 実装との突き合わせの用語

仕様（`.uso`）と、Rust や TypeScript などで書いた**実装**が食い違っていないかを調べるときの言葉です。仕様の「嘘」を探す `check` に対して、ここでは**実装の「嘘」**を探します。

[用語集の目次へ戻る](README.md)

---

<a id="conformance"></a>

## 実装とのずれ（conformance）

> **一言で**: 仕様が「こう動く」と言っているのに、実装が違う動きをしていること。または、その食い違いを探す調べ方のことです。

**たとえ**: 設計図（仕様）と、実際に建った家（実装）の見比べです。図面には「2 階へ上がる階段は 1 本」と書いてあるのに、家には 2 本あります。図面が正しいかどうかとは別に、**家が図面どおりか**を確かめます。

```mermaid
flowchart LR
  spec["仕様<br/>order.uso"]
  impl["実装<br/>Rust・TypeScript など"]
  cases["テストケース<br/>受け入れるべき・拒むべき"]
  log["実装のログ<br/>トレース"]
  verdict["ずれなし／ずれあり"]
  spec -- "uso800 testgen" --> cases
  cases -- "実装で再生" --> impl
  impl -- "操作のたびに記録" --> log
  log -- "uso800 trace" --> verdict
  spec -- "判定の基準" --> verdict
```

仕様から作ったケースを実装に流し（`testgen`）、実装が出したログを仕様に照らします（`trace`）。この往復で、ずれを探します。ランダムな操作を実装に投げて、そのログを `trace` にかける「差分テスト」もできます。

**uso800 では**: 使うのは次の道具です。どれも、ログと同じ形の JSON で話します。

| 道具 | 向き | 見つかるもの |
|---|---|---|
| [`trace`](#trace-check) | 実装 → 仕様 | 実装がしたことが、仕様で許されない |
| [`testgen`](#testgen) の accept のケース | 仕様 → 実装 | 仕様が許す動きを、実装ができない・違う状態になる |
| `testgen` の reject のケース | 仕様 → 実装 | 仕様が拒むべき操作を、実装が受け入れてしまう |
| [`simulate`](#simulate) | 仕様 → 実装 | 長いトレースでだけ起きるずれ（深い状態でだけ間違える実装） |

動く例が `examples/order-impl/` にあります。注文の状態遷移（`examples/order.uso`）を Rust で実装した小さな crate で、**わざと間違えた版**を 7 種類切り替えられます。正しい版と、`cancel-shipped`（出荷済みの注文をキャンセルできてしまう）を `examples/order-impl/ci.sh` で調べた出力は次のとおりです（途中は省きました）。

```text
$ sh examples/order-impl/ci.sh
実装は仕様どおりです（ケース・ランダム 20 回）

$ BUG=cancel-shipped sh examples/order-impl/ci.sh
reject-86: NG 実装は受け入れてしまいました（仕様は拒むべき操作）
reject-88: NG 実装は受け入れてしまいました（仕様は拒むべき操作）
ずれ: target/order-impl-ci/logs/random-1.log.json
不一致: 遷移 2→3
  遷移 2→3: ログが示す action cancel[o = o0] では説明できません。ガードが偽です: `o.status in Unpaid + Paid`
  ……
```

TypeScript 版は `examples/order-impl-ts/` にあります。

**気をつけること**: 調べるのは、**渡したログ（や作ったケース）について**だけです。「実装全体が正しい」という証明ではありません。結果の `bounds.complete` は常に `false` です。また、仕様の正しさとは別の話です。仕様そのものの嘘は `uso800 check` が探します。

**詳しくは**: [実装のずれを探す手引き](../../guide/implementation-testing.md)、[conformance.md](../../spec/conformance.md)、[ログ](#log)、[有界の検査](03-checking.md#bounded)

---

<a id="log"></a>

## 実装のログ（log）

> **一言で**: 実装が動いたときのトレースを、決まった形の JSON に書いたものです。`trace` の入力になります。

**たとえ**: 家計簿です。「月初の残高、買い物 A のあとの残高、買い物 B のあとの残高……」と、1 回の遷移ごとの状態を順に書き残します。仕様が「1 回の遷移でこう変わるはず」と言っている通りかを、あとから見比べられます。

```mermaid
flowchart LR
  s0["状態 0<br/>o1 = Unpaid<br/>o2 = Unpaid"]
  s1["状態 1<br/>o1 = Paid<br/>o2 = Unpaid"]
  s2["状態 2<br/>o1 = Shipped<br/>o2 = Unpaid"]
  s0 -- "pay[o = o1]" --> s1
  s1 -- "ship[o = o1]" --> s2
```

**uso800 では**: ログは JSON のオブジェクト 1 つです。原子の名前は、実装が自由に付けます（`o1`・`order-17` など）。`examples/conformance/order-ok.json` の最初の部分です。

```json
{
  "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
  "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
  "states": [
    { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]], "refunded": [] },
    { "status": [["o1", "Paid"], ["o2", "Unpaid"]], "refunded": [] }
  ],
  "actions": [ { "name": "pay", "args": { "o": "o1" } } ]
}
```

| キー | 意味 |
|---|---|
| `sigs` | 状態で変わらない sig の所属（どの名前の原子があるか） |
| `static` | 状態で変わらないフィールドの値 |
| `states` | トレース（状態を 1 つ以上）。`var` のフィールドの値を、状態ごとに書く。**省いた `var` のフィールドは「空」と読む** |
| `actions` | 省けます。あれば、各遷移がどの操作・引数かを書く（状態の数 − 1 個） |
| `bits` | 整数のビット幅（既定 4） |
| `unobserved` | 記録していないフィールドの名前（[部分ログ](#partial-log)） |

組は、1 つ目の要素に持ち主の原子を書きます。`status: one Status` の 1 行は `["o1", "Paid"]`（持ち主, 値）です。`enum` の値と `one sig` は名前で書けます（`"Paid"`）。

ログの誤りは、診断 **E0701〜E0707** で知らせます。表にないキーは、打ち間違いを見逃さないよう **E0701** になります（`id`・`description` などのメタ情報は読み飛ばします）。

`testgen` が出すケースは、そのままログとして `trace` に渡せます。実装のログを書く側は、実装の変数を仕様の `var` のフィールドに写す関数（抽象化関数）を書きます。`examples/order-impl/src/trace.rs` が例です。

**気をつけること**: 整数は JSON の数（`["x", 3]`）、`String` は `{"str": "text"}` で書きます。ログは 1 本のトレースなので、ノードごとに別々のログが出る実装は[並行のログ](#concurrent-log)で書きます。

**詳しくは**: [conformance.md の 1 章](../../spec/conformance.md#1-ログの形)、[状態と var](04-temporal.md#state)

---

<a id="trace-check"></a>

## トレースの検査（`uso800 trace`）

> **一言で**: 実装のログを、仕様の `init`・`invariant`・`action` に 1 つずつ照らして、最初にずれる所を見つけるコマンドです。

**たとえ**: 先生が答案を見るときの「検算」です。1 行ごとに「ここは前の行からこう計算できる」と確かめ、最初に計算が合わなくなった行に印を付けます。

```mermaid
flowchart TB
  start["ログを読む"]
  s0["状態 0: init を満たすか"]
  each["各状態: 構造の制約と<br/>invariant を満たすか"]
  tr["各遷移 t → t+1:<br/>どれかの action か<br/>stuttering で説明できるか"]
  ok["適合<br/>conforms"]
  ng["不一致<br/>diverges<br/>最初のずれと理由を出す"]
  start --> s0 --> each --> tr
  tr -- "全部通った" --> ok
  s0 -- "偽" --> ng
  each -- "偽" --> ng
  tr -- "説明できない" --> ng
```

**uso800 では**: `uso800 trace 仕様 ログ` と書きます。ずれがなければ、次のように出ます（`--plain` を付けないと「実装は仕様どおりに動いています」と出ます）。

```text
$ uso800 trace examples/order.uso examples/conformance/order-ok.json --plain
適合: ログは仕様で許されます（状態 5 個・遷移 4 個を調べました）
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

出荷したあとにキャンセルされた（遷移 2→3）ログ `order-bad.json` では、次のように出ます。終了コードは 1 です。

```text
$ uso800 trace examples/order.uso examples/conformance/order-bad.json --plain
不一致: 遷移 2→3
  遷移 2→3: 仕様のどの action（stuttering を含む）でも説明できません。もっとも近い cancel[o = o1]: ガードが偽です: `o.status in Unpaid + Paid`
  このとき変わった値:
    - status: o1 -> Shipped
    + status: o1 -> Cancelled
  action ごとに、合わない理由:
    cancel[o = o1]  ガードが偽です: `o.status in Unpaid + Paid`
    pay[o = o2]  次の状態が更新の式と合いません: `o.status' = Paid`。フレームも破れています: status から (o1 -> Shipped) が消えた、status に (o1 -> Cancelled) が増えた
    ship[o = o1]  ガードが偽です: `o.status = Paid`。更新も合いません: `o.status' = Shipped`
    refund[o = o1]  ガードが偽です: `o.status = Cancelled`。更新も合いません: `o.refunded' = o`
    stutter  stuttering（何も変わらない）ではありません。状態が変わっています
  仕様がこの状態で許す操作（ガードを満たすもの）:
    pay[o = o2]
    cancel[o = o2]
    実行できない action: ship, refund
  このあとにも 1 件のずれがあります:
    - 遷移 4→5: 仕様のどの action（stuttering を含む）でも説明できません。もっとも近い ship[o = o2]: 触れていないはずの値が変わっています（フレーム違反）: status から (o1 -> Cancelled) が消えた、status に (o1 -> Shipped) が増えた。自由に変えたい `var` は、操作の中で `x' in T` のように触れれば、枠から外れます
調べたもの: 状態 6 個・遷移 5 個・init 1 個・invariant 0 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

[`stuttering`](04-temporal.md#stutter)（何も変わらない遷移）は、仕様が許す限り「説明できる遷移」として数えます。ずれの種類は `init`・`invariant`・`structure`・`transition` の 4 つです。遷移のずれには「どの操作がなぜ合わないか」（`guard_failed`・`update_failed`・`frame_violated` など）が付きます。

結果 JSON の `status` は次のとおりです（`--json`）。

| `status` | 意味 | 終了コード |
|---|---|---|
| `conforms` | ずれなし | 0 |
| `diverges` | ずれあり | 1 |
| `invalid_log` | ログが読めない・仕様の名前と合わない | 2 |
| `timeout` / `resource_limit` | 時間・大きさの上限で決着しなかった | 3 |

`trace` は [SAT](03-checking.md#sat) を使いません（ログの値はすべて分かっているので、[評価器](05-internals.md#evaluator)で直接調べ、結果の `tool.solver` は `"none"` になります）。[部分ログ](#partial-log)のように未知があるときだけ SAT を使います。

**気をつけること**: [**活性**](04-temporal.md#safety-liveness)（`eventually` など「いつか起きる」）は調べません。ログは有限なので確かめられないためです。調べなかったことは、結果の `not_checked` と最後の「調べていないこと」の行に必ず出ます。`assert` も調べません（仕様自身の性質で、`check` の仕事です）。

**詳しくは**: [conformance.md の 2〜3 章](../../spec/conformance.md#2-トレースの検査i2)、[状態と var](04-temporal.md#state)、[操作（action）](04-temporal.md#action)、[stuttering](04-temporal.md#stutter)、[安全性と活性](04-temporal.md#safety-liveness)、[評価器](05-internals.md#evaluator)

---

<a id="partial-log"></a>

## 部分ログ（partial log）

> **一言で**: 一部の値だけを記録したログです。記録していない値を「未知」と書くと、uso800 が「うまく埋めれば仕様どおりになるか」を調べます。

**たとえ**: 穴あきの家計簿です。「月初 1 万円、買い物のあと ？円、月末 3 千円」と、真ん中が読めなくなっていても、買い物の金額が分かっていれば「？は 7 千円のはず」と埋められます。どう埋めても合わないなら、帳簿そのものがおかしいと言えます。

```mermaid
flowchart LR
  log["部分ログ<br/>status は状態 1 が null<br/>refunded は全状態で unobserved"]
  fill["未知の値を<br/>SAT で埋める"]
  yes["埋め方が見つかった<br/>適合<br/>埋めた値を見せる"]
  no["どう埋めても合わない<br/>不一致<br/>ここまでは埋められる"]
  log --> fill
  fill -- "ある" --> yes
  fill -- "ない" --> no
```

**uso800 では**: 未知は、値のところに `null` と書きます。全状態で記録しないフィールドは、`unobserved` に名前を並べます。`examples/conformance/order-partial-ok.json` では、`status` の状態 1 だけが `null` です。`refunded` は全状態で `unobserved` です。

```json
{
  "unobserved": ["refunded"],
  "states": [
    { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]] },
    { "status": null },
    { "status": [["o1", "Shipped"], ["o2", "Unpaid"]] },
    ……
  ]
}
```

```text
$ uso800 trace examples/order.uso examples/conformance/order-partial-ok.json --plain
適合: ログは仕様で許されます（状態 5 個・遷移 4 個を調べました）
  記録されていない値を 6 個埋めると仕様どおりになります（埋め方は 1 通りとは限りません。ほかの埋め方もあります）
    状態 0: refunded = （空）
    状態 1: status = o1 -> Paid, o2 -> Unpaid
    状態 1: refunded = （空）
    状態 2: refunded = （空）
    状態 3: refunded = （空）
    状態 4: refunded = o2 -> o2
未知の値 6 個は、SAT（batsat）で埋めて調べました
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

どう埋めても合わないログ（`order-partial-bad.json`）は、次のように出ます。終了コードは 1 です。

```text
$ uso800 trace examples/order.uso examples/conformance/order-partial-bad.json --plain
不一致: 遷移 2→3
  遷移 2→3: 記録されていない値をどう埋めても、仕様のどの action（stuttering を含む）でも説明できません。矛盾に関わる制約: 遷移 2→3
  記録されていない値（5 個）をどう埋めても、ここは仕様で許されません
  ここまでは埋められます: 状態 3 個・遷移 2 個
未知の値 5 個は、SAT（batsat）で埋めて調べました
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

`--next M` を付けると、埋め方を M 通りまで並べます。`order-partial-ok.json` に `--next 3` を付けると、「2 通り見つけました（これで全部です）」と出ます。

**気をつけること**: 何も書かなかった `var` のフィールドは「**空**」と読みます（「未知」ではありません）。書き忘れが黙って未知にならないようにするためです。未知を含むログは SAT で調べるので、**状態は 200 個まで**、ずれは**最初の 1 か所**だけです。埋めた値は「仕様に通る」だけで、**実装が本当にその値を持っていた証拠ではありません**。「どう埋めても合わない」ときだけ、ずれは確実です。

**詳しくは**: [conformance.md の 8 章](../../spec/conformance.md#8-部分ログround-13)、[SAT ソルバー](05-internals.md#sat-solver)、[ログ](#log)

---

<a id="concurrent-log"></a>

## 並行のログ（concurrent log）

> **一言で**: ノード（プロセスやサーバー）ごとにバラバラに出たログから、「全体を 1 列に並べるとしたら、仕様で許される並べ方があるか」を探す入力です。

**たとえ**: 会議の議事メモを、参加者ごとに別々の紙で受け取った場面です。各自の紙の中の順番は分かっていますが、全員の発言を通した順番は書かれていません。「Aさんの発言のあとに Bさんが返事をした」という分かっている前後関係だけを守って並べ、筋の通る並べ方が 1 つでもあれば「矛盾なし」とします。

```mermaid
flowchart LR
  subgraph payments["ノード payments"]
    p1["payments#1<br/>pay"] --> p2["payments#2<br/>cancel"] --> p3["payments#3<br/>refund"]
  end
  subgraph warehouse["ノード warehouse"]
    w1["warehouse#1<br/>ship"]
  end
  p1 -. "after" .-> w1
  all["全体の並べ方<br/>payments#1 → warehouse#1<br/>→ payments#2 → payments#3"]
  w1 --> all
```

**uso800 では**: `states` と `actions` の代わりに、最上位に `nodes` を書きます。出来事の id は `ノード名#番号` です。ほかのノードの出来事より**あとに起きたと分かっている**ものは、`after` に id を並べます（たとえばメッセージの受信は、対応する送信の id を `after` に書きます）。

```json
"nodes": {
  "payments":  [ { "name": "pay", "args": { "o": "o1" }, "state": { ……  } }, ……  ],
  "warehouse": [ { "name": "ship", "args": { "o": "o1" }, "state": { …… }, "after": ["payments#1"] } ]
}
```

`trace` に渡すと、ログに `nodes` があれば自動でこの検査になります（`examples/conformance/order-nodes-ok.json`）。

```text
$ uso800 trace examples/order.uso examples/conformance/order-nodes-ok.json --plain
並べ方が見つかりました（仕様で許される全順序）:
    payments#1 → warehouse#1 → payments#2 → payments#3
並べ方の探索: ノード {payments: 3, warehouse: 1}・出来事 4 個・前後関係 3 個（ノードの順序 2・after 1）・前半の検査 5 回・前半ごとに枝刈り・同じ状況を覚えて 0 回省略
適合: ログは仕様で許されます（状態 5 個・遷移 4 個を調べました）
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

`ship` が `pay` より前だと記録された `order-nodes-bad.json` では、どう並べても合いません。「いちばん長く並べられた前半: 0 個」と、置けない出来事ごとの理由（`payments#1` は先に `warehouse#1` を置く必要がある、など）が出て、終了コード 1 になります。

**気をつけること**: 次の 2 点があります。

- 各出来事は「**1 つの瞬間**」として扱います。出来事が始まって終わるまでの時間の重なり（呼び出しと応答の重なり）を見る「線形化可能性」の検査は、まだ扱っていません。
- 並べ方は最悪で指数的に増えるので、出来事の数（既定 100）と探索の回数（既定 20000）に上限があります。超えると `resource_limit` になります（`--max-events`・`--max-search` で変えられます）。なお、並べ方を探すときの 1 回ごとの検査にも、1 つの遷移で試す引数の組の上限（`--max-assignments`。既定 1048576）が掛かります。

**詳しくは**: [conformance.md の 9 章](../../spec/conformance.md#9-並行分散の実装のログround-14)、[実装のずれを探す手引きの 11 章](../../guide/implementation-testing.md#11-並行分散の実装のログノードごと)、[ログ](#log)

---

<a id="testgen"></a>

## テストの生成（`testgen`）

> **一言で**: 仕様から、実装を試すテストケースを自動で作るコマンドです。「受け入れるべき」ケース（accept）と「拒むべき」ケース（reject）を出します。

**たとえ**: 自動車学校の模擬試験の問題づくりです。「この順で操作すれば、正しく走れるはず」という問題（accept）と、「この状態でこのレバーを引いたら、車は動いてはいけない」という問題（reject）の両方を、教本（仕様）から作ります。

```mermaid
flowchart TB
  spec["仕様"]
  acc["accept<br/>init から action を重ねた<br/>到達できるトレース"]
  rej["reject<br/>その途中の状態で<br/>ガードが偽の操作"]
  impl["実装"]
  r1["実装は同じ動きをするはず<br/>→ ログを trace へ"]
  r2["実装は拒むはず<br/>→ 受け入れたら不合格"]
  spec --> acc --> impl --> r1
  spec --> rej --> impl --> r2
```

**uso800 では**: `uso800 testgen 仕様` と書きます。`examples/order.uso` では、accept が 3 件・reject が 8 件出ます。

```text
$ uso800 testgen examples/order.uso --plain
テストケース: accept 3 件・reject 8 件（状態遷移の仕様）
  accept-1     trace     状態 4 個: pay[o=Order$0] → cancel[o=Order$0] → refund[o=Order$0]
  accept-2     trace     状態 4 個: cancel[o=Order$0] → pay[o=Order$1] → ship[o=Order$1]
  accept-3     trace     状態 4 個: pay[o=Order$0] → pay[o=Order$1] → ship[o=Order$1]
  reject-1     step      accept-1 の状態 1（pay[o=Order$0] のあと）: status={Order$0→Paid} で pay[o=Order$0] は拒む [偽のガード: o.status = Unpaid]
  reject-2     step      accept-2 の状態 1（cancel[o=Order$0] のあと）: status={Order$0→Cancelled, Order$1→Unpaid} で pay[o=Order$0] は拒む [偽のガード: o.status = Unpaid]
  reject-3     step      状態 0（初期状態）: status={Order$0→Unpaid} で ship[o=Order$0] は拒む [偽のガード: o.status = Paid]
  reject-4     step      状態 0（初期状態）: status={Order$0→Unpaid, Order$1→Unpaid} で ship[o=Order$0] は拒む [偽のガード: o.status = Paid]
  reject-5     step      accept-2 の状態 1（cancel[o=Order$0] のあと）: status={Order$0→Cancelled, Order$1→Unpaid} で cancel[o=Order$0] は拒む [偽のガード: o.status in Unpaid + Paid]
  reject-6     step      accept-1 の状態 2（pay[o=Order$0] → cancel[o=Order$0] のあと）: status={Order$0→Cancelled} で cancel[o=Order$0] は拒む [偽のガード: o.status in Unpaid + Paid]
  reject-7     step      状態 0（初期状態）: status={Order$0→Unpaid} で refund[o=Order$0] は拒む [偽のガード: o.status = Cancelled]
  reject-8     step      accept-1 の状態 3（pay[o=Order$0] → cancel[o=Order$0] → refund[o=Order$0] のあと）: refunded={Order$0→Order$0} status={Order$0→Cancelled} で refund[o=Order$0] は拒む [偽のガード: no o.refunded]
スコープ: Status 4, Item 2, Order 2、長さ 4 状態、accept は最大 3 件（上限で止めたので、ほかにもあるかもしれません）
```

ケースは[ログ](#log)と同じ形の JSON で、`--json` や `--out FILE` で受け取れます。reject のケースには、拒むべき操作 `attempt` と、偽になったガード `failed_guards` が付きます。

```json
{
  "id": "reject-1",
  "kind": "step",
  "expect": "reject",
  "reason": "状態 1 で action pay[o = Order$0] を実行しようとしても、ガード `o.status = Unpaid` が偽です。実装はこの操作を拒まなければなりません",
  ……
  "states": [
    { "refunded": [], "status": [["Order$0", "Unpaid"]] },
    { "refunded": [], "status": [["Order$0", "Paid"]] }
  ],
  "actions": [ { "name": "pay", "args": { "o": "Order$0" } } ],
  "attempt": { "name": "pay", "args": { "o": "Order$0" } },
  "failed_guards": [ "o.status = Unpaid" ]
}
```

使い方は次のとおりです。

1. `uso800 testgen order.uso --out cases.json` でケースを作ります。
2. accept は、`actions` どおりに実装を動かして、状態を[ログ](#log)の形で書き出し、`uso800 trace` で `conforms` を確かめます。
3. reject は、ケースの最後の状態まで実装を進めてから `attempt` の操作を呼び、**拒否されること**を確かめます。

構造だけの仕様（`action` がない仕様）では、accept は「制約を満たすインスタンス」、reject は「`invariant` を 1 つだけ破るインスタンス」になります。

**気をつけること**: reject になるのは「ガードが偽の操作」と「`invariant` を 1 つだけ破るインスタンス」だけです。ガードを持たない操作には reject が出ません。

ケースの数や大きさは `--count`・`--steps`・`--scope` で決まり、既定は小さい値です（3 件・4 状態・原子 2 個）。そのため、深い状態で初めて間違える実装は、既定のケースでは見逃すことがあります。その場合は[`simulate`](#simulate)の長いトレースを使います。

**詳しくは**: [conformance.md の 4 章](../../spec/conformance.md#4-テストの生成i1)、[手引きの 3 章](../../guide/implementation-testing.md#3-手順-2-testgen-のケースを実装で再生する)、[有界の検査](03-checking.md#bounded)

---

<a id="simulate"></a>

## シミュレーション（`simulate`）

> **一言で**: 仕様をランダムにたどって、長いトレースを作るコマンドです。たどる途中で `invariant` や `assert` が破れたら、そこまでのトレースを反例として出します。

**たとえ**: 迷路で、地図を作るのではなく「適当に曲がりながらたどってみる」やり方です。`check` のしらみつぶしより軽く、とても長い道のりをたどれます。ただし運任せなので、壁にぶつからなかったからといって「どこにも壁がない」とは言えません。

```mermaid
flowchart LR
  init["初期状態を選ぶ<br/>SAT で 1 つ"]
  pick["いま起こせる操作から<br/>乱数で 1 つ選ぶ"]
  next["次の状態を選ぶ"]
  check["invariant と assert を<br/>毎遷移見る"]
  bad["破れた<br/>そこまでのトレースを反例に"]
  end_["上限のステップ数・<br/>行き止まりで終わる"]
  init --> pick --> next --> check
  check -- "破れた" --> bad
  check -- "まだ" --> pick
  pick -- "有効な操作がない" --> end_
```

**uso800 では**: `uso800 simulate 仕様` と書きます。乱数は自前の SplitMix64 で、`--seed` が同じなら出力も同じです。破れる性質（`NoCancel`）を足した注文の仕様 `order-sim.uso` で動かします。`examples/order.uso` の末尾に、次の表明を足したものです。

```uso
// 破れる性質: 「注文はキャンセルされない」
assert NoCancel {
  always all o: Order | o.status != Cancelled
}
```

```text
$ uso800 simulate order-sim.uso --runs 20 --steps 10 --seed 1 --plain
反例: トレース 1（種 5206558337466748783）の状態 1 で、表明 NoCancel の `always` の中身が偽になりました
  操作の列（1 回）: cancel[o=Order$1]
  再現: uso800 simulate order-sim.uso --seed 5206558337466748783 --runs 1 --steps 10 --scope 3
  トレースは --out FILE で書き出せます（uso800 trace に渡せるログの形）
調べたこと: トレース 2 本（頼んだのは 20）・操作 延べ 1 回（1 本あたり 0〜1、上限 10）・状態 延べ 3（重複を除くと 3）
  トレースの終わり方: deadlock 1・violation 1
  操作の回数: pay 0・ship 0・cancel 1・refund 0
  見た性質: invariant 0 個・assert 1 個（invariant は claim）
  飛ばした: assert ShippedIsFinal … `always P` の P が未来の演算子（`always`・`eventually`・`after`・`until`・`releases`・`'`・操作の発生）を含むので、ランダムなシミュレーションでは調べません（途中までのトレースでは P の値が決まらないため。活性など）
  飛ばした: assert EveryOrderShips … `always P`（P は時相を含まない式）の形ではないので、ランダムなシミュレーションでは調べません（活性など）
スコープ: Status 4, Item 3, Order 3、種 1（乱数 splitmix64）。乱択の結果です。反例が見つからなくても、性質が成り立つとは言えません（調べたのは、ここに書いたトレースの本数・長さ・スコープだけです）
```

反例が見つかったので、終了コードは 1 です。

反例が見つからないときも、「-u0 ランダムにたどりましたが、嘘は見つかりませんでした。ただし、見つからないことは『ない』ことではありません」と出ます。

- `--cases FILE`: 作ったトレースを、[`testgen`](#testgen)の accept のケースと同じ形で書きます。
- `--rejects K`: `--cases` と合わせて使います。トレースの途中の状態で「拒むべき操作」も書きます。これで、`cancel-shipped` のように**深い状態で初めて間違える**実装を見つけられます。
- `--observe EXPR`: 式が成り立つ状態に何本のトレースが着いたかを数えます。1 本も着かないなら、仕様が空か、スコープ・長さが足りないかもしれません。
- 見つけた反例の `violation.log` は、`uso800 trace` にそのまま渡せます。

例として、`examples/order-impl` で実験しました。`testgen` の既定では 0 件でしたが、`simulate --rejects 3` は 5 つの種のうち 4 つで `cancel-shipped` を見つけました。

**気をつけること**: 乱択なので、`bounds.complete` は**常に `false`** です。

調べるのは `always P`（`P` は時相を含まない式）の形の `assert` と `invariant` だけです。それ以外の `assert` は「飛ばした」と理由つきで出ます。活性の `assert`（`EveryOrderShips`）だけでなく、`P` に未来の演算子（`always`・`eventually`・`after`・`until`・`releases`・`'`・操作の発生）が入る `ShippedIsFinal` も飛ばします。途中までのトレースでは、`P` の値が決まらないためです。

`invariant` は、既定（`--invariants claim`）では、各状態で成り立つかではなく、各操作が `invariant` を壊さないかを調べます。

**詳しくは**: [conformance.md の 11.2](../../spec/conformance.md#112-ランダムなシミュレーションuso800-simulatesimulate)、[手引きの 13 章](../../guide/implementation-testing.md#13-ランダムなシミュレーションで長いトレースを作るround-19)、[状態と var](04-temporal.md#state)、[操作（action）](04-temporal.md#action)、[安全性と活性](04-temporal.md#safety-liveness)

---

<a id="enabled"></a>

## いま有効な操作（`enabled`）

> **一言で**: ある状態で、どの操作が、どの引数なら起こせるか（ガードを満たすか）を数え上げる機能です。

**たとえ**: 自動販売機の「押せるボタン」の明かりです。お金を入れた状態では、買えるボタンだけが光ります。どのボタンがなぜ光らないかを見れば、動きが仕様どおりかを確かめやすくなります。

```mermaid
flowchart TB
  st["ある状態<br/>o1 = Shipped<br/>o2 = Unpaid"]
  g["操作ごとに<br/>ガードを満たす引数を数える"]
  y1["pay: o2 の 1 通り<br/>有効"]
  y2["cancel: o2 の 1 通り<br/>有効"]
  n1["ship: 0 通り<br/>無効"]
  n2["refund: 0 通り<br/>無効"]
  st --> g
  g --> y1
  g --> y2
  g --> n1
  g --> n2
```

**uso800 では**: 状態は 2 通りで選びます。`uso800 enabled 仕様 --log ログ --step K` は実装のログの状態 K、`--cmd コマンド [--state N]` はコマンドの反例・例の状態 N です。例は `order-ok.json` の状態 2（`o1` が出荷済み）です。

```text
$ uso800 enabled examples/order.uso --log examples/conformance/order-ok.json --step 2 --plain
状態 2 で有効な操作: 2 件（引数の組）
  o pay: 1 通り
      pay[o = o2]
  x ship: 0 通り
  o cancel: 1 通り
      cancel[o = o2]
  x refund: 0 通り
  ガード（本体のうち `'`・時相を含まない連言）だけを見た数え上げです。ガードを満たしても、本体を満たす次の状態があるとは限りません
```

`--body` を付けると、ガードを満たす組ごとに「本体・フレーム・構造の制約を満たす次の状態があるか」を SAT で調べます。ガードは真なのに実行できない操作も出し、これを `guard_only` と呼びます（本体が矛盾している疑いがあります）。

`trace` で遷移のずれが見つかったときに出る「仕様がこの状態で許す操作」も、この機能です。ログに未知がある（[部分ログ](#partial-log)）ときは、合う埋め方のすべてを考えて、操作を 3 つに分けます。

| 判定 | 意味 |
|---|---|
| `enabled` | どの埋め方でも、ガードを満たす引数がある |
| `maybe`（未知によっては有効） | 有効になる埋め方も、ならない埋め方もある |
| `disabled` | どの埋め方でも、ガードを満たす引数がない |

**気をつけること**: 数えるのは**ガードだけ**です。ガードを満たしても、本体を満たす次の状態があるとは限りません（過大な見積もり）。結果には必ずこの注意が付きます。

**詳しくは**: [conformance.md の 11.1](../../spec/conformance.md#111-いま有効な操作の一覧uso800-enabledenabled_actions)、[操作（action）](04-temporal.md#action)、[フレームの規則](04-temporal.md#frame)、[デッドロック](03-checking.md#deadlock)

---

<a id="itf"></a>

## ITF（Informal Trace Format）

> **一言で**: Quint や Apalache という別の道具が使う、トレースの JSON 形式です。uso800 は、これを読んで `trace` にかけたり、ログを ITF にして書き出したりできます。

**たとえ**: 国際的な貨物のコンテナです。中身（トレース）は、道具ごとに違う箱に入れていましたが、ITF という共通の規格の箱に入れれば、別の道具に持ち込めます。

```mermaid
flowchart LR
  quint["Quint の仕様<br/>quint run --mbt"]
  itf["ITF<br/>.itf.json"]
  uso["uso800 trace"]
  verdict["仕様どおりか"]
  log["uso800 のログ"]
  quint --> itf
  itf -- "写像ファイル<br/>--map" --> uso --> verdict
  log -- "uso800 itf export" --> itf
  itf -- "uso800 itf import" --> log
```

**uso800 では**: 次の 4 つの入口があります。

| 向き | コマンド |
|---|---|
| ITF を読んで検査 | `uso800 trace 仕様 --itf trace.itf.json [--map map.json]` |
| ITF をログに変える | `uso800 itf import 仕様 trace.itf.json [--map map.json]` |
| ログを ITF に変える | `uso800 itf export 仕様 log.json` |
| テストケースを ITF で出す | `uso800 testgen 仕様 --format itf` |

名前が同じなら自動で対応します。違うところだけ、**写像ファイル**（`--map`）に書きます。`examples/conformance/order-quint-run.map.json` は、次の 3 つをしています。

- 名前の対応: Quint 側の `UNPAID` などを、仕様の enum の値に直します。
- 無視する変数: Quint だけの変数 `stepCount` を無視します。
- 埋めさせる値: ITF にない `items` を「記録されていない値」（[部分ログ](#partial-log)）として、SAT で埋めさせます。

Quint が出す `mbt::actionTaken`（どの操作か）と `mbt::nondetPicks`（引数）は、遷移の操作の指定として使います。

```text
$ uso800 trace examples/order.uso --itf examples/conformance/order-quint-run.itf.json \
    --map examples/conformance/order-quint-run.map.json --plain
適合: ログは仕様で許されます（状態 5 個・遷移 4 個を調べました）
  記録されていない値を 1 個埋めると仕様どおりになります（埋め方はこの 1 通りに決まります）
    全状態: items = o1 -> i1, o2 -> i1
未知の値 1 個は、SAT（batsat）で埋めて調べました
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

`order-quint-run-bad.itf.json`（出荷済みをキャンセルしたトレース）では、「不一致: 遷移 2→3」と出ます。書き出した ITF の中には、uso800 だけが読む情報（`sigs` など）が `#meta.uso800` に入ります。

**気をつけること**: ITF の整数は無限ですが、uso800 の整数は有界のビット幅です（入りきらないときは診断 **E0723**）。集合の集合・値つきのバリアント型（`Some(x)` のようなもの）・レコードの値など、**写せないものは黙って落とさず診断（E0720〜E0726）にします**。

この用語集の例は、Quint の出力の形をまねた**手書きの ITF** です。実物の Quint（版 0.31.0 に固定）が出すトレースでの確認は、専用の手順（`scripts/quint-itf-test.sh`）として用意してあります。ただし、ここでは動かしていません。

**詳しくは**: [conformance.md の 12 章](../../spec/conformance.md#12-itf-との相互変換round-19)、[手引きの 12 章](../../guide/implementation-testing.md#12-quintapalache-の-itf-とつなぐ)、[Quint の調査](../../research/14-quint.md)、[Alloy・Forge・Electrum・Quint](08-tools.md#alloy)

---

[← 前: 証明の用語](06-proof.md) ・ [用語集の目次へ戻る](README.md) ・ [次: 道具の用語 →](08-tools.md)
