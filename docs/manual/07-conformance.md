# 7. 実装との突き合わせ

仕様（`.uso`）と、Rust や TypeScript などで書いた実装のずれを探す仕組みのリファレンスです。`check` が仕様の「嘘」を探すのに対して、ここで扱うコマンドは実装の「嘘」を探します。入門（[2 章](02-tutorial.md)）を読み終えて、自分の実装を仕様に照らしたい開発者が対象です。

手順を順番にたどりたいときは、[実装のずれを探す手引き](../guide/implementation-testing.md)を読んでください。この章は「何が入力で、何が出力で、何を調べて何を調べないか」をまとめた、リファレンス（調べ物の本）です。例の出力は、どれも `examples/order.uso` と `examples/conformance/` のファイルで動かしたものです。

[仕様書の目次へ戻る](README.md)

## 7.1 全体の流れ

実装との突き合わせは、仕様から作ったケースを実装に流し、実装が出したログを仕様に照らす往復でできています。ログとケースは、同じ形の JSON で話します。

```mermaid
flowchart LR
  spec["仕様<br/>order.uso"]
  cases["テストケース<br/>accept と reject"]
  impl["実装<br/>Rust・TypeScript など"]
  log["実装のログ<br/>トレースを書いた JSON"]
  verdict["判定<br/>conforms / diverges"]
  spec -- "uso800 testgen" --> cases
  spec -- "uso800 simulate" --> cases
  cases -- "実装で再生" --> impl
  impl -- "操作のたびに記録" --> log
  log -- "uso800 trace" --> verdict
  spec -- "判定の基準" --> verdict
```

`testgen` と `simulate` が仕様から実装へ向かう道具で、`trace` が実装から仕様へ向かう道具です。`enabled` は、ある状態で起こせる操作を数えます。`itf` は、ログを別のツールの形式に変えます。

| コマンド | 向き | することと、見つかるもの |
|---|---|---|
| [`trace`](glossary/07-conformance.md#trace-check) | 実装 → 仕様 | 実装のログを仕様に照らす。実装がしたことが、仕様で許されない |
| [`testgen`](glossary/07-conformance.md#testgen) | 仕様 → 実装 | 受け入れるべき動き（accept）と拒むべき操作（reject）を作る |
| [`simulate`](glossary/07-conformance.md#simulate) | 仕様 → 実装 | 仕様を乱択でたどり、長いトレースと、深い状態での reject を作る |
| [`enabled`](glossary/07-conformance.md#enabled) | 仕様 | ある状態で、起こせる操作と引数を数える |
| `itf` | 変換 | ログと ITF（Quint・Apalache のトレースの形式）を相互に変える |
| `export` | 仕様 → 実装 | 仕様のガード・効果・フレームを、Rust（Kani のハーネス）と TypeScript（実行できる仕様・監視器）に書き出す（[7.12](#712-仕様から実装の検証用コードを作るexport)） |

判定は、評価器で直接決められる部分が大半です。評価器は、仕様の式の値を、ログの値で直接計算する部分です。ログの値がすべて与えられているので、速く、理由も説明しやすいからです。SAT は、式を真偽の変数に直して解く道具です（[しくみ](glossary/05-internals.md#sat-solver)）。SAT を使うのは、`testgen` と `simulate` がケースを見つけるときと、ログに未知の値があるときだけです。

実装の側で書くものは、実装の状態をログの形に写す関数（抽象化関数）だけです。この関数の書き方と、7 つのわざと間違えた版を使った実験は、[手引き](../guide/implementation-testing.md)にあります。

詳しくは [conformance.md の冒頭](../spec/conformance.md)を見てください。用語集の [実装とのずれ](glossary/07-conformance.md#conformance)も参照してください。

## 7.2 ログの形

ログは、JSON のオブジェクト 1 つです。原子の名前は、実装が自由に付けます（`o1`・`order-17` など）。仕様の原子は、ログに書いた名前で呼ばれます。

次は `examples/conformance/order-ok.json` の、メタ情報を除いた全体です。

```json
{
  "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
  "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
  "states": [
    { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]], "refunded": [] },
    { "status": [["o1", "Paid"],   ["o2", "Unpaid"]], "refunded": [] },
    { "status": [["o1", "Shipped"], ["o2", "Unpaid"]], "refunded": [] },
    { "status": [["o1", "Shipped"], ["o2", "Cancelled"]], "refunded": [] },
    { "status": [["o1", "Shipped"], ["o2", "Cancelled"]], "refunded": [["o2", "o2"]] }
  ],
  "actions": [
    { "name": "pay",    "args": { "o": "o1" } },
    { "name": "ship",   "args": { "o": "o1" } },
    { "name": "cancel", "args": { "o": "o2" } },
    { "name": "refund", "args": { "o": "o2" } }
  ]
}
```

`states` が[トレース](glossary/04-temporal.md#trace)です。状態 `i` から `i+1` への[遷移](glossary/04-temporal.md#action)が、`actions[i]` の操作です。

### キーの一覧

使えるキーは次のとおりです。

| キー | 意味 |
|---|---|
| `sigs` | `var` でない sig の所属。`{ sig の名前: [原子の名前, …] }`。全状態に効く。子の sig の原子は、親にも入る |
| `static` | 状態によって変わらないフィールド。`{ フィールド名: [組, …] }` |
| `states` | トレース（状態を 1 つ以上）。各状態は `var` のフィールドと `var sig` の所属を書く。**省いた `var` のフィールドは「空」と読む**。全体を省くと、空の状態が 1 つになる |
| `actions` | 省けます。あれば遷移の数（状態の数から 1 を引いた数）と同じ長さ。`null` は「指定なし」 |
| `bits` | 整数のビット幅。既定は 4。整数を使う仕様だけが使う |
| `unobserved` | 全状態で記録しないフィールド・`var sig` の名前の配列（[7.4 節](#74-部分ログ)） |
| `nodes`・`init` | ノードごとのログ（[7.5 節](#75-並行分散の実装のログ)）。`states`・`actions` とは同時に書けない |
| `id`・`kind`・`expect`・`reason`・`reason_en`・`description`・`name`・`attempt`・`violates`・`failed_guards`・`single_term`・`guard_kind`・`comment`・`schema_version` | メタ情報。`testgen` のケースをそのまま渡せるように、読み飛ばす |

これ以外のキーは、打ち間違いを見逃さないために診断 **E0701** になります。

```text
ログが読めませんでした…（仕様との突き合わせ以前の問題です）
  [E0701] 知らないキー「state」です（sigs・static・states・actions・bits・unobserved）（state）
```

省いた `var` のフィールドを「空」と読むのは、書き忘れが黙って「未知」にならないようにするためです。記録できない値は、`null` か `unobserved` で明示します。

### 名前の付け方

ログの書き方には、決まりがいくつかあります。

組は**持ち主から**書きます。フィールド `status: one Status` の 1 行は `["o1", "Paid"]`（持ち主, 値）です。矢印の型のフィールドも、持ち主を先頭にして全部の列を書きます。`Net.inflight: Node -> Node` なら、`[net, 受け手, 送り手]` です。組の長さが合わないと **E0704** です。

```text
ログが読めませんでした…（仕様との突き合わせ以前の問題です）
  [E0704] フィールド Order.status の組は 2 個の atom（持ち主から）でなければなりません（1 個です）（states[0].status[0]）
```

[enum](glossary/02-language.md#enum) の値と `one sig` は、名前で書けます（`"Paid"`・`"Admin"`）。`sigs` に書く必要はありません。`one sig` の原子に別の名前を付けたいときは、`sigs` に 1 つだけ書きます。`enum` の値を `sigs` に書くと **E0702** です。

それ以外の原子は、`sigs`（か各状態の `var sig`）に書きます。組に出てくる原子が宣言されていないと **E0703** です。1 つの原子を、別の階層の sig（`Order` と `Item` など）に入れても **E0703** です。

`one sig` と `enum` の値は、ログでは `@` なしの名前（`NoDate`）で書きます。`@NoDate` と書くと **E0703** になり、メッセージが「`@` を付けずに書きます」と案内します。`@` は `--inst-from` の JSON だけの書き方です（書き方は [6 章](06-commands.md) の `--inst-from` を見てください）。

```text
ログが読めませんでした…（仕様との突き合わせ以前の問題です）
  [E0703] atom「i1」は sigs（や各状態の var sig）に書かれていません（static.items[0][1]）
```

フィールドと sig が同じ名前のときは、キーを区別します。フィールドは `Owner.name`、`var sig` は `sig:Name` と書きます。複数の sig に同じ名前のフィールドがあるときも、`Owner.name` と書きます。裸の名前で書くと **E0702** で、書ける形（`Art.month`・`Key.month`）を候補に出します。

書き場所にも決まりがあります。

- `var` のフィールドは、`states` に書きます。`static` に書くと **E0702** です（`static` に `sig:Name` のような sig を書くのも **E0702** です）
- `var` でないフィールドは、`static` に書きます
- 持ち主が `var sig` のフィールドのように、状態によって変わりうるものは `states` に書きます
- `var` でない sig を `states` に書くと **E0702** です
- `var sig` は、各状態に `"Session": ["s1"]` の形で所属を書きます。最上位の `sigs` に書くと、全状態に足されます

整数は JSON の数（`["x", 3]`）で書きます。`bits` で表せる数の外にあると **E0704** です。`String` は `{"str": "text"}` で書きます。仕様に出てくる文字列リテラルだけが原子になり、それ以外は **E0704** です。

`actions` の要素は `{ "name": "pay", "args": { "o": "o1" } }` の形です。`name` は仕様の action の名前か `"stutter"` です。`args` は引数名から原子への対応で、`set` の引数は原子の配列です。書かなかった引数は、定義域のすべてを試します。仕様にない名前や引数は **E0702**、長さの不一致は **E0705** です。

状態が 5000 を超える、または原子が 4096 を超える（整数・文字列の原子も数える）と **E0706** です。

### ログの診断コード

ログが読めないときの診断は、次の帯にまとまっています。

| コード | 意味 |
|---|---|
| `E0701` | ログの JSON の形が違う（JSON として読めない・オブジェクトでない・知らないキー・値の型が違う） |
| `E0702` | 仕様にない名前（sig・フィールド・action・引数）。書き場所が違う |
| `E0703` | 原子の宣言の矛盾（宣言されていない・別の階層の sig に入っている・`one sig` の名前とぶつかる） |
| `E0704` | 組の長さ、整数・文字列の値が合わない |
| `E0705` | `actions` の長さや形が合わない |
| `E0706` | ログが大きすぎる |
| `E0707` | ノードごとのログの前後関係の誤り（[7.5 節](#75-並行分散の実装のログ)） |

詳しくは [conformance.md の 1 章](../spec/conformance.md#1-ログの形)を見てください。用語集の [実装のログ](glossary/07-conformance.md#log)も参照してください。

## 7.3 トレースの検査（`trace`）

`uso800 trace` は、ログを仕様の `init`・`invariant`・`action` に 1 つずつ照らして、最初にずれる所を見つけます。

```text
uso800 trace <file.uso> <log.json|-> [--json] [--plain] [--max-events N] [--max-search N]
                                      [--max-assignments N] [--next M] [--timeout SEC]
uso800 trace <file.uso> --itf <trace.itf.json> [--map map.json] [--json] [--plain]
```

ログのファイル名に `-` を渡すと、標準入力から読みます。`--json` は結果 JSON を、`--plain` は遊び心のない表示を出します。

### 何を調べるか

状態 `0..n-1` と、遷移 `t → t+1`（`t < n-1`）を、時間の順に調べます。

```mermaid
flowchart TD
  A["ログを読む<br/>E0701 から E0706"] --> B["各状態の構造の制約<br/>sig の数・継承・多重度・フィールドの型"]
  B --> C["各状態の invariant"]
  C --> D["状態 0 の init"]
  D --> E["各遷移<br/>どれかの action か stuttering で説明できるか"]
  E --> F["判定<br/>conforms または diverges"]
```

調べる内容は 4 種類です。

1. **各状態**: 構造の制約（sig の数・継承・`abstract`・`one`/`lone`/`some`・フィールドの型と多重度）と、すべての `invariant`
2. **状態 0**: `init`
3. **各遷移**: 仕様のどれかの action か、[stuttering](glossary/04-temporal.md#stutter) で説明できるかを調べます。action は、引数・本体の更新・[フレーム](glossary/04-temporal.md#frame)まで含めて照らします。`option stutter = off` なら stuttering は許されません。本体のうち `'` も時相演算子も含まない `and` の部分を、**ガード**（action を起こせる条件）と呼びます
4. **操作の発生**: `invariant`・`init` に `ship[o]` のように書いた発生の式は、遷移が操作の本体とフレームを満たすかで決まります

ログに `actions[t]` があれば、その action（と書かれた引数）に限って調べます。なければ、全 action と、引数のすべての組を試します。仕様に action が 1 つもなければ、遷移は自由で、何も調べません。

意味は `check` と同じ評価器で決まります。フレームは行単位で、触れていない `var` の値は変わりません。構造に違反した状態では、意味のない二次的な違反を出さないように、`init` と `invariant` は調べません。

操作の発生の式を使うときは、ログの `actions` を無視します。`actions` を書いても省いても、発生の式の値は同じです。`actions` は、遷移の説明を探す候補を絞るだけです。1 つの遷移が複数の操作の発生になりうる点は、`check` と同じです。

### 有限のログの扱い

ログは有限なので、無限のトレースを前提にする検査はできません。次の扱いになります。

- **活性は調べません**。`eventually`・`until` を含む assert のような「いつか起きる」は、有限のログでは確かめられないからです。結果の `not_checked` に書かれます
- **最後の状態から先の遷移は調べません**
- 時相演算子を含む `invariant` と `init` は、**最後の状態が無限に繰り返される**（stuttering で延ばす）ものとして評価します
- 最後の状態の操作の発生は、最後の状態が自分に戻る遷移として読みます。何も変えない遷移を満たす操作だけが真です
- `assert` は調べません。assert は仕様自身の性質なので、`check` の仕事です

用語集の[ラッソ](glossary/04-temporal.md#lasso)と[安全性と活性](glossary/04-temporal.md#safety-liveness)も参照してください。

### ずれなしの出力

`order-ok.json` は、仕様どおりに動いた実装のログです。

```text
$ uso800 trace order.uso order-ok.json
実装は仕様どおりに動いています（状態 5 個・遷移 4 個を調べました）
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

「調べたもの」と「調べていないこと」の行は、いつも付きます。終了コードは 0 です。

### ずれありの出力

`order-bad.json` は、出荷したあとにキャンセルされ（遷移 2→3）、別の注文を出荷したときに触れていない注文の status まで変わったログです。

```text
$ uso800 trace order.uso order-bad.json
0o0 実装の嘘はっけん！ 状態 2 → 3 は仕様で許されません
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

読み方の順番は次のとおりです。

1. 1 行目で、最初のずれの場所を見ます。ここは状態 2 から 3 への遷移です
2. 「もっとも近い」候補で、実装がやろうとしたことに近い action を知ります。ここは `cancel[o = o1]` で、ガードが偽でした。出荷済みの注文はキャンセルできないはずです
3. 「このとき変わった値」で、状態の差を見ます
4. 「action ごとに、合わない理由」で、ほかの action ではなぜ説明できないかを見ます
5. 「仕様がこの状態で許す操作」で、仕様なら何ができたかを見ます

`--plain` を付けると、1 行目だけが `不一致: 遷移 2→3` に変わります。それ以外の内容は同じです。成功の 1 行目は `適合: ログは仕様で許されます（状態 5 個・遷移 4 個を調べました）` になります。

ずれが複数あるとき、**最初のずれ**を `result.divergence` に、2 つ目以降を `result.later`（最大 5 件）と `later_count` に出します。最初のずれは時間の順で決まります。遷移 `t → t+1` は、状態 `t+1` より先に調べます。

### ずれの種類

ずれの `kind` は 4 種類です。

| `kind` | 場所 | 理由 |
|---|---|---|
| `init` | 状態 0 | `init` が偽 |
| `invariant` | 状態 `t` | `invariant NAME` が偽。名前がなければ「2番目の invariant」のように数える |
| `structure` | 状態 `t` | 構造の制約の違反。メッセージに、ログの名前で書かれた理由が付く |
| `transition` | 遷移 `t → t+1` | どの action でも、許された stuttering でも説明できない |

`init` と `structure` の出力は、次のようになります。状態 0 の `status` が `Paid` の注文は、`init` を破ります。

```text
$ uso800 trace order.uso initbad.json
0o0 実装の嘘はっけん！ 状態 0 は仕様で許されません（init）
  状態 0 で init が成り立っていません
調べたもの: 状態 1 個・遷移 0 個・init 1 個・invariant 0 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

`items: some Item` の注文が品物を持たないログは、構造のずれになります。

```text
$ uso800 trace order.uso struct.json
0o0 実装の嘘はっけん！ 状態 0 は仕様で許されません（構造の制約）
  状態 0: 構造の制約が破れています: フィールド Order.items の多重度（some）が原子 o1 で破れています
調べたもの: 状態 1 個・遷移 0 個・init 1 個・invariant 0 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

`invariant` のずれは、構造だけの仕様でよく見ます。`examples/perm.uso` の `testgen` が作った、`NoRoleCycle` だけを破るインスタンスを `trace` に渡すと、次のようになります（作り方は 7.7 節）。

```text
$ uso800 trace perm.uso p-reject-1.json
0o0 実装の嘘はっけん！ 状態 0 は仕様で許されません（invariant NoRoleCycle）
  状態 0 で invariant NoRoleCycle が成り立っていません
調べたもの: 状態 1 個・遷移 0 個・init 0 個・invariant 3 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

### 遷移のずれの候補

遷移のずれには、`candidates`（候補の action ごとに「なぜ合わないか」を近い順に並べたもの）と `changes`（状態の変わった値）が付きます。候補は、その action を実行する**もっとも近い引数の割り当て**（偽の数が最小）で、`verdict` は次のどれかです。

| `verdict` | 意味 |
|---|---|
| `guard_failed` | [ガード](#何を調べるか)（`'` を含まない `and` の部分）が偽。`failed_guards` に式と位置が付く。偽の部分が `all s: Seat \| …` のような全称の量化のときは、本体が偽になる席の名前が `false_for` に付き、メッセージにも `（偽になる s: S2）` と出る（多くても 5 件。まだあれば「ほかにもあります」） |
| `update_failed` | ガードは真だが、次の状態が更新（`'` を含む連言）と合わない。`failed_updates` に式と位置。更新の整数の演算がログの `bits` の幅から桁あふれして、式の値が決まらない（偽ではなく「決まらない」）ときは、その式を `overflowed_updates` にも入れ、`message` に桁あふれのことと直し方（`bits` を上げる・途中の積が収まる形に直す）を足す（Round 77。B60。なければ `overflowed_updates` は出ない） |
| `frame_violated` | 本体は満たすが、触れていないはずの行が変わった。`frame` に、勝手に消えた・増えた組。メッセージの終わりに、自由に変えたい `var` は操作の中で `x' in T` のように触れれば枠から外れる、と添える |
| `args_invalid` | ログの引数が宣言の定義域の外（`bad_args`） |
| `no_arguments` | 引数の定義域が空で、実行できる引数がない |
| `stutter_changed` | stuttering ではない（状態が変わっている） |
| `stutter_forbidden` | 何も変わっていないが、`option stutter = off` |

ガードが偽で、更新やフレームも合わないときは、メッセージにまとめて書かれます。上の例の `ship[o = o1]` がそうです。ログが `actions` で action を指定していたときは、`given_action` に入り、`candidates` はその action だけになります。

ログが指定した action を説明できないときの出力は、次のようになります。`pay` した状態に `ship` と書いたログです。

```text
$ uso800 trace order.uso given.json
0o0 実装の嘘はっけん！ 状態 0 → 1 は仕様で許されません
  遷移 0→1: ログが示す action ship[o = o1] では説明できません。ガードが偽です: `o.status = Paid`。更新も合いません: `o.status' = Shipped`
  このとき変わった値:
    - status: o1 -> Unpaid
    + status: o1 -> Paid
  action ごとに、合わない理由:
    ship[o = o1]  ガードが偽です: `o.status = Paid`。更新も合いません: `o.status' = Shipped`
  仕様がこの状態で許す操作（ガードを満たすもの）:
    pay[o = o1], pay[o = o2]
    cancel[o = o1], cancel[o = o2]
    実行できない action: ship, refund
調べたもの: 状態 2 個・遷移 1 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

「仕様がこの状態で許す操作」は、遷移のずれのときだけ付きます（`result.allowed`）。ずれた遷移の手前の状態で、ガードを満たす操作です。ノードごとのログでも、遷移のずれなら付きます（7.5 節の例）。ずれがないとき、`invariant` や構造のずれのとき、未知を含む部分ログでは出ません。

### 引数の組の上限（`--max-assignments`）

ログの `actions` に引数を書かなかった（または一部だけ書いた）遷移では、`trace` は、書かれていない引数の定義域のすべての組を 1 組ずつ試します（整数なら `2^bits` 個。引数が 2 つなら、その 2 乗）。組の数は、整数の引数が増えるほど、また `bits` を上げるほど、急に増えます。

1 つの遷移で試す組の数を、総当たりの前に数えます。**試す action ごとに、固定されていない引数の定義域の大きさの積を求めて、足した数**です。`actions` に action を書いたときは、その action だけです。引数を全部書いたときは、1 組です。この数が上限（既定 **1048576** = 2^20）を超えたら、調べずに断ります。

```text
$ uso800 trace spec.uso log.json --plain
エラー: 検査できません
  [E0903] 遷移 0→1: 試す引数の組が 4194304 組あり、上限 1048576 組を超えるので、調べるのをやめました（act 4194304 組）。ログの `actions` に引数を書く（`args` に全部の引数を書けば、その 1 組だけを調べます）、ログの `bits` を下げる、または `--max-assignments N` で上限を上げてください
```

status は `resource_limit`（診断 **E0903**・終了コード 3）です。`diverges` とも `conforms` とも言えません。直し方は 3 つあります。

- **ログの `actions` に引数を書く**（いちばん確実）。`{ "name": "act", "args": { "a1": 3, "a2": -2 } }` のように全部の引数を書くと、その 1 組だけを調べます。時間は引数の数にも `bits` にも関わりません。一部の引数だけ書くと、書かなかった引数の分だけ数えます
- **ログの `bits` を下げる**。整数の定義域は `2^bits` 個です。実装が使う値が小さければ、`bits` を下げます
- **`--max-assignments N` で上限を上げる**。指定できる値は 1 から 4294967295 です。MCP は `max_assignments` です。時間は組の数にほぼ比例して延びるので、上げるときは待てる時間と相談してください

数えるのは、引数の定義域（前の引数に依る定義域は、実際に数え上げた数）だけで、ガードや更新は見ません。上限の下にある遷移は、これまでと同じ結果です。`--max-assignments` は、並行・分散のログ（`nodes`）が並べ方を探すときの検査にも掛かります。

### 結果 JSON

`--json` の結果は、[5 章](05-results.md)の結果 JSON と同じ外側を持ちます。キーは `schema_version`・`tool`・`source`・`command`・`status`・`bounds`・`diagnostics`・`result` です。`trace` は SAT を使わないので `stats` を持たず、`tool.solver` は `"none"` です。

```json
{
  "schema_version": "0.1",
  "tool": { "name": "uso800", "version": "0.1.1", "solver": "none" },
  "source": { "file": "order.uso", "sha256": "…" },
  "command": { "index": null, "kind": "trace", "name": null },
  "status": "diverges",
  "bounds": { "scopes": { "Status": 4, "Item": 1, "Order": 2 }, "exact": [], "steps": 6, "bits": 4, "complete": false },
  "diagnostics": [],
  "result": {
    "checked": { "states": 6, "transitions": 5, "init": 1, "invariants": [], "actions_given": false,
                 "stutter_allowed": true, "structure": true },
    "not_checked": [ { "code": "liveness", "message": "…", "message_en": "…" },
                     { "code": "after_last_state", "message": "…", "message_en": "…" } ],
    "divergence": {
      "kind": "transition", "state": 2, "transition": { "from": 2, "to": 3 },
      "name": "cancel[o = o1]",
      "message": "遷移 2→3: …", "message_en": "…",
      "candidates": [
        { "action": "cancel", "args": { "o": ["o1"] }, "verdict": "guard_failed",
          "message": "…", "message_en": "…",
          "failed_guards": [ { "expr": "o.status in Unpaid + Paid",
                               "span": { "file": "order.uso", "line": 28, "col": 3, "end_line": 28, "end_col": 27 } } ],
          // 全称の量化のガード（`all s: Seat | …`）が偽なら、failed_guards の要素に
          //   "false_for": { "vars": ["s"], "atoms": [["S2"]], "more": false }  が付く
          "failed_updates": [], "frame": [], "bad_args": [], "assignments_tried": 2 }
      ],
      "changes": [ { "relation": "status", "owner": "Order", "removed": [["o1", "Shipped"]], "added": [["o1", "Cancelled"]] } ]
    },
    "later": [ { "kind": "transition", "state": 4, "…": "…" } ],
    "later_count": 1,
    "allowed": { "enabled": ["pay", "cancel"], "disabled": ["ship", "refund"], "total": 2, "…": "…" }
  }
}
```

（`message` や `candidates` の一部を `…` で省いています。`allowed` の中身は、7.9 節の `enabled` の `result` と同じです。）

`bounds` は、ログの大きさを表します。`scopes` はログに出てくる最上位 sig の原子の数、`steps` は状態の数です。`complete` は**常に `false`** です。「このログについて、この種類の検査について」の結果であり、実装全体の正しさの証明ではないからです。

`status` は次の 6 種類です。

| `status` | 意味 | 終了コード |
|---|---|---|
| `conforms` | ずれなし。調べた内容では、ログは仕様で許される | 0 |
| `diverges` | ずれあり | 1 |
| `invalid_log` | ログが読めない、または仕様の名前と合わない。`diagnostics` に **E0701〜E0707** | 2 |
| `unsupported` | 評価器が扱えない式がある（**E0390**） | 2 |
| `resource_limit` | 未知を含むログが大きすぎる、またはソルバーが結論を出せない（**E0901**）。1 つの遷移で試す引数の組が `--max-assignments` を超える（**E0903**） | 3 |
| `timeout` | `--timeout` の時間の上限に達して、決着がつかなかった（**E0902**） | 3 |
| `internal_error` | uso800 自身の誤り（**E0900**） | 70 |

使い方の誤りは 64 です。`timeout` は「ずれなし」とも「ずれあり」とも言えない、未判定の結果です。

## 7.4 部分ログ

実装は、仕様の `var` のフィールドや `var sig` のすべてを記録できるとは限りません。**記録していない値を「未知」と書く**と、未知の値をうまく埋めれば仕様どおりになるかを調べます。TLA+ のトレース検証と同じ考え方です。

### 未知の書き方

未知は `null` と `unobserved` の 2 つで書きます。

| 書き方 | 意味 |
|---|---|
| `"states[t].フィールド": null` | 状態 `t` の、その `var` のフィールドの値は未知 |
| `"states[t].VarSig": null` | 状態 `t` の、その `var sig` の所属は未知 |
| `"static": { "フィールド": null }` | `static` のフィールド（全状態で同じ）の値は未知 |
| `"unobserved": ["refunded", "Session"]` | そのフィールド・`var sig` は、**全状態で**未知 |
| 何も書かない | 今までどおり「空」。未知ではない |

`examples/conformance/order-partial-ok.json` は、部分ログの例です。`status` は状態 1 だけ記録せず（`null`）、`refunded` は全状態で記録していません（`unobserved`）。

```json
{
  "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
  "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
  "unobserved": ["refunded"],
  "states": [
    { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]] },
    { "status": null },
    { "status": [["o1", "Shipped"], ["o2", "Unpaid"]] },
    { "status": [["o1", "Shipped"], ["o2", "Cancelled"]] },
    { "status": [["o1", "Shipped"], ["o2", "Cancelled"]] }
  ]
}
```

`null` を書けるのは、上の表の場所だけです。`sigs`・組の中の原子・`actions` の引数には書けません（**E0701**）。`actions` の要素の `null` は、今までどおり「指定なし」です。未知と書いたフィールドに値も書いてあると、**E0702** です。

未知の値の候補は、**ログに書かれた原子**（`sigs`・各状態の `var sig`）と、整数・文字列の原子だけです。原子は固定で、新しい原子を足して埋めることはしません。

### 調べ方

未知がないログは、今までどおり評価器だけで調べます。結果も速さも変わりません。未知があるログは、SAT で調べます。ログと同じ長さの[ラッソ](glossary/04-temporal.md#lasso)（最後の状態が自分に戻る）について、仕様を SAT の式に直します。ログで分かっている値は固定し、未知の値の 1 つ 1 つ（以下「セル」）は自由にします。

```mermaid
flowchart TD
  A["ログを読む"] --> B{"未知はあるか"}
  B -- "ない" --> C["評価器で調べる<br/>solver は none"]
  B -- "ある" --> D["分かっている値を固定し<br/>未知のセルを自由にして SAT"]
  D --> E{"制約をすべて満たす<br/>埋め方があるか"}
  E -- "ある" --> F["conforms<br/>埋め方を評価器で検算"]
  E -- "ない" --> G["diverges<br/>どう埋めても合わない最初の場所を探す"]
```

課す制約は、評価器の検査と同じです。各状態の構造の制約、`invariant`、状態 0 の `init`、各遷移（`actions` の指定つきで、なければ、どれかの action か stuttering）です。活性と、最後の状態から先の遷移は調べません。

埋め方があれば `conforms` です。このとき、**埋めた値を評価器にかけて検算**します。食い違えば `internal_error` です。検算を通った値なので、未知のない完全なログになります。そのため、結果の `completion.log` を `trace` に渡すと、評価器だけで `conforms` になります。

### ずれなしの出力

```text
$ uso800 trace order.uso order-partial-ok.json
実装は仕様どおりに動いています（状態 5 個・遷移 4 個を調べました）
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

状態 1 の `status` は、前後の状態から 1 通りに決まります。`refunded` は、最後の遷移が `refund` か stuttering かで 2 通りあります。このため「埋め方は 1 通りとは限りません」と出ます。

埋めた値は、仕様の検査に通るだけです。**実装が実際にその値を持っていた証拠ではありません**。「どう埋めても合わない」ときだけ、ずれは確実です。

### ずれありの出力

`order-partial-bad.json` は、どう埋めても遷移 2→3 が合わないログです。

```text
$ uso800 trace order.uso order-partial-bad.json
0o0 実装の嘘はっけん！ 状態 2 → 3 は仕様で許されません
  遷移 2→3: 記録されていない値をどう埋めても、仕様のどの action（stuttering を含む）でも説明できません。矛盾に関わる制約: 遷移 2→3
  記録されていない値（5 個）をどう埋めても、ここは仕様で許されません
  ここまでは埋められます: 状態 3 個・遷移 2 個
未知の値 5 個は、SAT（batsat）で埋めて調べました
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

ずれの場所は、制約を評価器の報告と同じ順（状態 0 の構造、`init`・`invariant`、遷移 0→1、状態 1 の構造、…）に足して探します。手前まで足すと矛盾しない、最初の場所です。矛盾に関わる制約は、1 つずつ外して小さくした矛盾の原因（unsat core）として `partial.core` に出ます。

ずれは**最初の 1 か所だけ**を探します。`later` は出ず（`later_count` は 0）、`not_checked` に `later_divergences` が入ります。遷移のずれで、その両側の状態に未知がなければ、ふつうの `candidates` と `changes` が付きます。

### 結果 JSON（`result.partial`）

未知があるときだけ、`result.partial` が付きます。`tool.solver` は使ったソルバー（`batsat`）です。

```json
"partial": {
  "unknown": { "count": 6,
               "slots": [ { "state": 1, "relation": "status", "kind": "field" }, … ],
               "unobserved": ["refunded"] },
  "solver": "batsat",
  "stats": { "vars": 347, "clauses": 1942 },
  "completion": {
    "filled": [ { "state": 1, "relation": "status", "kind": "field", "tuples": [["o1", "Paid"], ["o2", "Unpaid"]] } ],
    "log": { … 埋めた値を書き込んだログ全体 … },
    "unique": false,
    "message": "…", "message_en": "…"
  }
}
```

`diverges` のときは、`completion` の代わりに次が付きます。

```json
"partial": {
  "unknown": { … }, "solver": "batsat", "stats": { … },
  "fillable": { "states": 3, "transitions": 2 },
  "core": [ { "kind": "transition", "state": 2, "transition": { "from": 2, "to": 3 }, "name": "transition" } ],
  "core_minimal": true
}
```

| キー | 意味 |
|---|---|
| `unknown.count`・`slots` | 未知のセルの数と一覧。`state` が `null` なのは、`var` でないフィールド（全状態で同じ） |
| `completion.filled` | 埋めた値。状態ごと・フィールドごとに、持ち主から始まる組（`var sig` は原子の一覧）を、ログの名前で書く |
| `completion.log` | 埋めた値を書き込んだログ全体。`trace` にそのまま渡せる |
| `completion.unique` | 埋め方が 1 通りに決まるか。`false` は他にも埋め方がある。`null` は調べられなかった |
| `fillable` | ずれの場所より前で、すべての検査が済んだ状態の数と、説明のついた遷移の数 |
| `core` | 矛盾に関わる制約を時間の順に並べたもの。`kind` は `structure`・`init`・`invariant`・`transition` |

### 埋め方の列挙（`--next`）

`completion` は、埋め方の 1 つだけです。`--next M` を付けると、埋め方を**最大 M 個まで**列挙します。M は 1 から 100 です。MCP の `trace_check` には、同じ意味の `next` があります。

```text
$ uso800 trace order.uso order-partial-ok.json --next 5
実装は仕様どおりに動いています（状態 5 個・遷移 4 個を調べました）
  記録されていない値を 6 個埋めると仕様どおりになります（埋め方は 1 通りとは限りません。ほかの埋め方もあります）
  記録されていない値の埋め方を 2 通り見つけました（これで全部です）
  埋め方 1/2:
    状態 0: refunded = （空）
    状態 1: status = o1 -> Paid, o2 -> Unpaid
    状態 1: refunded = （空）
    状態 2: refunded = （空）
    状態 3: refunded = （空）
    状態 4: refunded = o2 -> o2
  埋め方 2/2:
    状態 0: refunded = （空）
    状態 1: status = o1 -> Paid, o2 -> Unpaid
    状態 1: refunded = （空）
    状態 2: refunded = （空）
    状態 3: refunded = （空）
    状態 4: refunded = （空）
未知の値 6 個は、SAT（batsat）で埋めて調べました
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

「違う埋め方」とは、未知のセルのどれか 1 つでも値が違うことです。見つけた埋め方ごとに、「未知のセルのどれかがいまと違う」という節を足して解き直すので、同じ埋め方が 2 回出ることはありません。どの埋め方も、評価器で検算します。どれが先に出るかは決まっていません。

結果 JSON では、`result.partial.completions` に次の形で入ります。

```json
"completions": {
  "requested": 5, "found": 2, "exhausted": true,
  "message": "記録されていない値の埋め方を 2 通り見つけました（これで全部です）",
  "list": [ { "index": 1, "filled": [ … ], "log": { … } },
            { "index": 2, "filled": [ … ], "log": { … } } ]
}
```

| キー | 意味 |
|---|---|
| `requested`・`found` | 求めた上限 M と、見つけた個数 |
| `exhausted` | これ以上の埋め方がないと確かめられたか。`found` が M に届いたときも、もう 1 回探して確かめる |
| `timed_out` | 時間の上限で、次の埋め方を探している途中に止まったときだけ `true` で現れる。このとき `exhausted` は `false` |
| `list` | 埋め方の一覧。`list[0]` は `completion` と同じ内容 |

`--next` を付けなければ、出力は今までとバイト単位で同じです。ずれるログ、未知のないログ、ノードごとのログでは、`--next` を付けても出力は変わりません。ITF（7.10 節）は、未知の値を含むときだけ `--next` が効きます。

遊び心のある表示は、埋め方を 10 通りまで書き、残りは「ほか N 通り」と省きます。全部は `--json` で見られます。

### 時間の上限（`--timeout`）

`--timeout SEC` は、未知を含むログの SAT に時間の上限を付けます。正の数（秒）でなければ、終了コード 64 です。未知のないログは評価器だけで調べるので、`--timeout` は効きません。

最初の埋め方が見つからないうちに上限に達すると、status は `timeout`（**E0902**・終了コード 3）です。`result` は `null` になります。「ずれなし」とも「ずれあり」とも言わず、「ログが仕様どおりか未判定」の意味です。ずれを探す側の途中で時間切れになったときも、同じです。

`--next` で 2 個目以降を探している途中に上限に達したときは、見つけた分を返します。status は `conforms`（終了コード 0）のままです。`completions.timed_out: true`・`completions.exhausted: false` と、警告 **E0902** が付きます。**時間切れを「これで全部」と書くことはありません**。

`--next` の途中で時間切れになったときの終了コードを 0 にするか 3 にするかは、まだ決めていません。CI で「全部の埋め方を確かめた」ことを頼りにするなら、3 のほうが見落としにくい、という意見があります。

### 部分ログの限界

- 未知を含むログは、状態が **200 個**までです。超えると `resource_limit`（**E0901**）です。回路が大きすぎるときも同じです
- ずれは、最初の 1 か所だけです
- 原子は固定です。`var sig` の所属を全状態で未知にすると、その原子を書く場所がありません
- 評価器の読み方と SAT の翻訳の読み方は揃えてありますが、`diverges` の側は、評価器で検算できません。総当たりとの突き合わせテストで確かめています
- 親が `var` でない sig、子が `var sig` の仕様で、状態ごとに親の所属が違うログは、未知を含むとき矛盾として扱うことがあります（まれ）

詳しくは [conformance.md の 8 章](../spec/conformance.md#8-部分ログround-13)を見てください。用語集の [部分ログ](glossary/07-conformance.md#partial-log)も参照してください。

## 7.5 並行・分散の実装のログ

並行・分散の実装では、ノード（プロセスやサーバー）ごとにログが出ます。**ノードをまたぐ全体の順序は分かりません**。そこで、各ノードの順序と、分かっている前後関係を守って全体を 1 列に並べ、仕様で許される並べ方があるかを調べます。TLA+ のトレース検証や、線形化可能性の検査と同じ考え方です。

### 書き方

`states` と `actions` の代わりに、最上位に `nodes` を書きます。`sigs`・`static`・`bits`・`unobserved`・メタ情報は、今までどおりです。最初の状態は `init` に書きます。`init` を省くと、最初の状態はすべて未知です。

```json
{
  "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
  "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
  "init": { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]], "refunded": [] },
  "nodes": {
    "payments": [
      { "name": "pay",    "args": { "o": "o1" }, "state": { "status": [["o1", "Paid"], ["o2", "Unpaid"]], "refunded": [] } },
      { "name": "cancel", "args": { "o": "o2" }, "state": { … } },
      { "name": "refund", "args": { "o": "o2" }, "state": { … } }
    ],
    "warehouse": [
      { "name": "ship", "args": { "o": "o1" }, "state": { … }, "after": ["payments#1"] }
    ]
  }
}
```

`nodes` は `{ ノード名: [出来事, …] }` です。配列の順が、そのノードの中の順序で、必ず守られます。出来事の id は **`ノード名#番号`**（番号は 1 から始まり、例は `payments#1`）です。

出来事のキーは次のとおりです。

| キー | 意味 |
|---|---|
| `name`・`args` | `actions` の 1 要素と同じ。省くと「指定なし」 |
| `state` | その出来事のあとに観測した値。**部分でよい**。`null`・`unobserved` は 7.4 節と同じ意味。省くと、そのあとの値はすべて未知 |
| `after` | 他のノードの出来事の id の配列。「その出来事より後に起きた」と分かっているもの。メッセージの受信は、送信の `after` に書く |
| `comment`・`description` | 読み飛ばす |

`states`・`actions` を `nodes` と一緒に書くと **E0701** です。`after` が知らない出来事、自分自身、前後関係の循環は **E0707** です。出来事が多すぎる（既定 100 個）と **E0706** です。1 ノードだけのログは、`states` と `actions` のふつうのログと同じ答えになります。

### 意味

並べ方（全順序）を 1 つ決めると、出来事を順に並べたふつうのログになります。状態 0 は `init`、状態 `i` は `i` 番目の出来事の `state`、`actions[i-1]` はその出来事の action です。そのログが `trace`（部分ログなら 7.4 節の SAT）で `conforms` になる並べ方が 1 つでもあれば、全体が `conforms` です。

```mermaid
flowchart LR
  subgraph payments
    p1["payments#1<br/>pay o1"] --> p2["payments#2<br/>cancel o2"] --> p3["payments#3<br/>refund o2"]
  end
  subgraph warehouse
    w1["warehouse#1<br/>ship o1"]
  end
  p1 -. "after" .-> w1
```

実線が各ノードの順序、点線が `after` です。この 2 種類を守る並べ方は何通りもあります。

`order-nodes-ok.json` の出力は次のとおりです。

```text
$ uso800 trace order.uso order-nodes-ok.json
ノードをまたぐ順序を、こう並べれば辻褄が合います:
    payments#1 → warehouse#1 → payments#2 → payments#3
並べ方の探索: ノード {payments: 3, warehouse: 1}・出来事 4 個・前後関係 3 個（ノードの順序 2・after 1）・前半の検査 5 回・前半ごとに枝刈り・同じ状況を覚えて 0 回省略
実装は仕様どおりに動いています（状態 5 個・遷移 4 個を調べました）
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

見つけた並べ方（`merge.order`）と、並べ直したログ（`merge.merged_log`、そのまま `trace` に渡せます）が、結果 JSON に入ります。埋めた値は `result.partial.completion` です。

`order-nodes-bad.json` は、`after` を逆向きにしたログです。`warehouse#1` の出荷が、先に起きたことになってしまいます。

```text
$ uso800 trace order.uso order-nodes-bad.json
0o0 実装の嘘はっけん！ 状態 0 → 1 は仕様で許されません
  遷移 0→1: ログが示す action ship[o = o1] では説明できません。ガードが偽です: `o.status = Paid`
  このとき変わった値:
    - status: o1 -> Unpaid
    + status: o1 -> Shipped
  action ごとに、合わない理由:
    ship[o = o1]  ガードが偽です: `o.status = Paid`
  仕様がこの状態で許す操作（ガードを満たすもの）:
    pay[o = o1], pay[o = o2]
    cancel[o = o1], cancel[o = o2]
    実行できない action: ship, refund
  いちばん長く並べられた前半: 0 個
    - payments#1 は、先に warehouse#1 を置く必要があります
    - payments#2 は、先に payments#1 を置く必要があります
    - payments#3 は、先に payments#1・payments#2 を置く必要があります
    - warehouse#1 を 1 個目の出来事として置くと仕様に合いません: 遷移 0→1: ログが示す action ship[o = o1] では説明できません。ガードが偽です: `o.status = Paid`
並べ方の探索: ノード {payments: 3, warehouse: 1}・出来事 4 個・前後関係 3 個（ノードの順序 2・after 1）・前半の検査 1 回・前半ごとに枝刈り・同じ状況を覚えて 0 回省略
調べたもの: 状態 2 個・遷移 1 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

ずれがあるとき、結果は「いちばん長く並べられた前半」（`merge.best_prefix`）と、置けない出来事ごとの理由（`merge.blocked`）を出します。理由は 2 種類です。

- `cannot_place`: 先行がすべて置かれていて置けるのに、前半のすぐあとに置くと仕様に合わず、そのときのずれが `divergence` に入ります
- `waiting`: 前後関係の上で、先に置くべき出来事（`waiting_for`）がまだ置かれていない

### 探し方と上限

探索では、いままでに並べた出来事の列を「前半」と呼びます。前半に出来事を 1 つずつ足して、並べ終えるまで深く進みます（深さ優先）。足せる出来事は、各ノードの次の出来事で、`after` がすべて置かれたものです。

前半ごとに、今までの仕組みで調べます。未知がなければ評価器、あれば SAT です。通らなければ、その並べ方の続きは探しません。

- **枝刈り**（途中でずれた並べ方の続きを、探すのをやめること）は、`init` と `invariant` が「いまの状態だけ」を見るときだけ行います。つまり、`'`・`always`・`eventually` などを含まないときです。時相を含む仕様では枝刈りをせず、並べ終えたものだけを調べます（`merge.pruning` が `false`）
- **重複の除去**は、観測がすべて揃っている（未知がない）ときだけ行います。各ノードでどこまで消化したかと、最後の出来事が同じ前半を、2 回目から飛ばします（`merge.memo`・`memo_hits`）
- **上限**は 2 つです。出来事の数 `--max-events N`（既定 100）と、前半の検査の回数 `--max-search N`（既定 20000）です。MCP の入力は `max_events`・`max_search` です

検査の回数の上限に当たると、`resource_limit`（**E0901**・終了コード 3）です。`diverges` とも `conforms` とも言えません。そこまでで最長の前半は出ます。`order-nodes-ok.json` に `--max-search 2` を付けた出力です。

```text
$ uso800 trace order.uso order-nodes-ok.json --max-search 2
うまく調べられませんでした…
  [E0901] 並べ方の探索が上限（前半の検査 2 回）に達しました。--max-search を増やすか、ログを短くしてください
  探索の上限（前半の検査 2 回）に達しました。仕様で許される並べ方があるか、ないかは、決着がついていません（いちばん長く並べられたのは 1 個）
  いちばん長く並べられた前半: 1 個（payments#1）
並べ方の探索: ノード {payments: 3, warehouse: 1}・出来事 4 個・前後関係 3 個（ノードの順序 2・after 1）・前半の検査 2 回・前半ごとに枝刈り・同じ状況を覚えて 0 回省略
```

`--max-events 3` を付けると、出来事が 4 個あるログは読む段階で **E0706** になります。

```text
ログが読めませんでした…（仕様との突き合わせ以前の問題です）
  [E0706] 出来事が多すぎます（4 個。上限 3）（nodes）
```

`diverges` は、上限の中で並べ方をすべて調べ尽くしたときだけ言えます。探索の広さは、結果の `merge` の中の `searched`・`limits`・`pruning`・`memo` で分かります。

### 並行のログの限界

- 出来事は 1 つの瞬間として扱います。出来事の区間（invoke と response）の重なりによる線形化可能性は、扱いません。区間の終わりを `after` で結べば近似できますが、この版では扱いません
- ノードごとの時計や、時刻のずれの扱いは、`after` を書く側の仕事です
- 最悪の場合、並べ方の数は指数的です。観測がすべて揃っていれば、前半の検査の回数は、出来事の数のほぼ数倍で済みます。目安は、出来事 60 個で約 0.2 秒です
- 一部が未知で、ずれのあるログは、前半の検査ごとに SAT を解くので重くなります。目安は、3 ノード・出来事 9 個で約 2 秒、13 個で既定の上限に当たります
- 時相の `init`・`invariant` は枝刈りしないので、出来事が多いと探索が重くなります
- `diverges` の置けない理由は、最長の前半 1 つについてだけです

詳しくは [conformance.md の 9 章](../spec/conformance.md#9-並行分散の実装のログround-14)を見てください。用語集の [並行・分散のログ](glossary/07-conformance.md#concurrent-log)も参照してください。

## 7.6 列と部分集合の sig のログ

[列](glossary/02-language.md#seq)（`seq`）と、[部分集合の sig](glossary/02-language.md#subset-sig)（`sig B in A`）は、`trace`・`testgen`・部分ログ・ノードごとのログのすべてで使えます。

ログの形は 7.2 節のままで、次の約束が加わります。

### 列

列のフィールド（`items: seq Item`）の 1 行は、ほかの矢印の型と同じく、持ち主を先頭にした全部の列で、**（持ち主, 添字, 要素）**です。添字は JSON の整数です（`["q", 0, "a"]`）。要素のない持ち主の行はありません。空の列は、行がないことです。

読む側は、短い形 `["q", ["a", "b"]]`（持ち主, 要素の並び）も受け付けます。`["q", 0, "a"], ["q", 1, "b"]` に展開されます。`testgen` が出すのは長い形だけです。

次の `queue.uso` の例で見ます。

```uso
sig Item {}
sig Queue { var items: seq Item }
init { all q: Queue | isEmpty[q.items] }
action push[q: Queue, e: Item] { q.items' = add[q.items, e] }
action pop[q: Queue] { some q.items and q.items' = rest[q.items] }
invariant { all q: Queue | #q.items <= 2 }
```

長い形と短い形を混ぜて書いた正しいログは、`conforms` になります。

```json
{ "sigs": { "Queue": ["q"], "Item": ["a", "b"] },
  "states": [ { "items": [] },
              { "items": [["q", 0, "a"]] },
              { "items": [["q", ["a", "b"]]] },
              { "items": [["q", ["b"]]] } ] }
```

```text
$ uso800 trace queue.uso queue-ok.json
実装は仕様どおりに動いています（状態 4 個・遷移 3 個を調べました）
調べたもの: 状態 4 個・遷移 3 個・init 1 個・invariant 2 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

`invariant` が 2 個と数えられるのは、列の構造の制約も `invariant` として調べるからです。制約は、添字が 0 から連続し、同じ添字に 2 つの要素がないことです。

添字が飛んだログは、遷移のずれと、列の構造のずれの両方が出ます。

```text
$ uso800 trace queue.uso queue-bad.json
0o0 実装の嘘はっけん！ 状態 1 → 2 は仕様で許されません
  遷移 1→2: 仕様のどの action（stuttering を含む）でも説明できません。もっとも近い push[q = q, e = a]: 次の状態が更新の式と合いません: `q.items' = add[q.items, e]`
  このとき変わった値:
    + items: q -> 2 -> b
  action ごとに、合わない理由:
    push[q = q, e = a]  次の状態が更新の式と合いません: `q.items' = add[q.items, e]`
    pop[q = q]  次の状態が更新の式と合いません: `q.items' = rest[q.items]`
    stutter  stuttering（何も変わらない）ではありません。状態が変わっています
  仕様がこの状態で許す操作（ガードを満たすもの）:
    push[e = a, q = q], push[e = b, q = q]
    pop[q = q]
  このあとにも 1 件のずれがあります:
    - 状態 2 で invariant seq_Queue_items が成り立っていません
調べたもの: 状態 3 個・遷移 2 個・init 1 個・invariant 2 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

添字が `bits` で表せる数の外にあると **E0704**、宣言していない原子は **E0703** です。

列の**引数**（`action load[q: Queue, s: seq Item]`）は、`args` に**要素の並び**で書きます（`"s": ["b", "a"]`、空なら `[]`）。書かなければ、評価器が定義域のすべての列から探します。長さは 0 から添字の数までで、上限は 20000 です。

2 項以上の `Int -> T` の引数は、組の配列（`[[0, "a"], [1, "b"]]`）です。`testgen` が出す `args` と、ずれの報告の `args` も、要素の並びです。

部分ログでは、列のフィールドの値を `null` にすると、前後の状態と action から SAT が埋めます（補ったログは長い形）。列の引数を `args` に書いた部分ログも解けます。指定した引数は、定義域に入っていて、宣言の多重度を満たすときだけ成り立ちます。ガード `#s <= 2` に反する長さの列は、未知があっても `diverges` です。

### 部分集合の sig

部分集合の原子は、親の sig と部分集合の sig の**両方**に書きます。`testgen` の出力も同じです。部分集合に何も入らなければ、書かなくてかまいません。

次の `subset.uso` で見ます。

```uso
sig User {}
sig Admin in User {}
sig Doc { var owner: lone User, var editors: set Admin }
init { no Doc.owner and no Doc.editors }
action assign[d: Doc, u: User] { no d.owner and d.owner' = u }
action promote[d: Doc, a: Admin] { d.editors' = d.editors + a }
```

```json
{ "sigs": { "User": ["u1", "u2"], "Admin": ["u2"], "Doc": ["d"] },
  "states": [ { "owner": [], "editors": [] }, { "owner": [], "editors": [["d", "u2"]] } ],
  "actions": [ { "name": "promote", "args": { "d": "d", "a": "u2" } } ] }
```

このログは `conforms` です。`Admin` でない `u1` に `promote` したログ（`promote[a = u1]`）は、引数が定義域の外としてずれになります。

```text
$ uso800 trace subset.uso subset-bad.json
0o0 実装の嘘はっけん！ 状態 0 → 1 は仕様で許されません
  遷移 0→1: ログが示す action promote[a = u1, d = d] では説明できません。引数 a の値が宣言の定義域の外です
  このとき変わった値:
    + editors: d -> u1
  action ごとに、合わない理由:
    promote[d = d, a = u1]  引数 a の値が宣言の定義域の外です
  仕様がこの状態で許す操作（ガードを満たすもの）:
    assign[d = d, u = u2], assign[d = d, u = u1]
    promote[a = u2, d = d]
  このあとにも 1 件のずれがあります:
    - 状態 1: 構造の制約が破れています: フィールド Doc.editors の組が宣言の型の外です
調べたもの: 状態 2 個・遷移 1 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

部分集合 sig の原子が、親の sig の和に入っていなければ、状態 0 の構造の違反になります。部分集合 sig を型にするフィールドの `null` は、SAT が部分集合の中に収まる値で埋めます。

詳しくは [conformance.md の 10 章](../spec/conformance.md#10-列seqと部分集合の-siground-17)を見てください。

## 7.7 テストの生成（`testgen`）

`uso800 testgen` は、仕様から**実装のテストケース**を作ります。ケースは、ログと同じ形の JSON です。

```text
uso800 testgen <file.uso> [--count N] [--steps K] [--scope N] [--bits N] [--rejects M]
                          [--cover 操作[,操作…]] [--single-term] [--json] [--out FILE] [--plain] [--format json|itf|trace] [--timeout SEC]
```

| オプション | 意味 | 既定 |
|---|---|---|
| `--count N` | accept の最大の数 | 3 |
| `--steps K` | accept のトレースの長さ（状態の数） | 4 |
| `--scope N` | 最上位 sig ごとの原子の数の上限 | 2 |
| `--bits N` | 整数のビット幅 | 仕様の既定 |
| `--rejects M` | action ごとの reject の最大の数（ガードの項ごとに 1 つずつ選ぶ） | 2 |
| `--single-term` | reject を、ガードの項のうちちょうど 1 つだけが偽のものだけにする | |
| `--format trace` | ケースを `run --json` の `trace` と同じ形で出す（状態遷移の仕様だけ） | `json` |
| `--cover 操作,…` | accept のトレースが必ず含む操作（状態遷移の仕様だけ） | なし |
| `--json` | 全体を標準出力に JSON で出す | |
| `--out FILE` | JSON をファイルに書く（`--json` なしなら表示も出る。`--json` と一緒なら標準出力には何も出ない）。`--format itf` では出力先のフォルダ | |

ケースは 2 種類です。`accept` は、実装が受け入れなければならないものです。`reject` は、実装が拒まなければならないものです。仕様に `action` があるかで、作るものが分かれます。

### 状態遷移の仕様

`order.uso` のように action がある仕様では、次のケースを作ります。

```text
$ uso800 testgen order.uso --count 2 --steps 4 --rejects 1
実装を試すケースを作りました！ 受け入れるべき 2 件・拒むべき 4 件
  accept-1     trace     状態 4 個: pay[o=Order$0] → cancel[o=Order$0] → refund[o=Order$0]
  accept-2     trace     状態 4 個: cancel[o=Order$0] → cancel[o=Order$1] → refund[o=Order$1]
  reject-1     step      accept-1 の状態 1（pay[o=Order$0] のあと）: status={Order$0→Paid} で pay[o=Order$0] は拒む [偽のガード: o.status = Unpaid]
  reject-2     step      状態 0（初期状態）: status={Order$0→Unpaid} で ship[o=Order$0] は拒む [偽のガード: o.status = Paid]
  reject-3     step      accept-2 の状態 1（cancel[o=Order$0] のあと）: status={Order$0→Cancelled, Order$1→Unpaid} で cancel[o=Order$0] は拒む [偽のガード: o.status in Unpaid + Paid]
  reject-4     step      状態 0（初期状態）: status={Order$0→Unpaid} で refund[o=Order$0] は拒む [偽のガード: o.status = Cancelled]
網羅の表（accept のトレース 2 本の中の、操作ごとの出現）:
  pay     延べ   1 回・ 1 本に出現
  ship    延べ   0 回・ 0 本に出現
  cancel  延べ   3 回・ 2 本に出現
  refund  延べ   2 回・ 2 本に出現
  操作の列の違い: 2 本中 2 通り・2 本ずつの違う位置の数は最小 1・平均 1
reject の網羅（ガードの項ごと）: 1 項だけ偽 4 件・2 項以上偽 0 件。状態を読む項 5 個のうち 4 個を出せた
  pay     [状態] `o.status = Unpaid` … 1 件
  ship    [状態] `o.status = Paid` … 1 件
  cancel  [状態] `o.status in Unpaid + Paid` … 1 件
  refund  [状態] `o.status = Cancelled` … 1 件
  refund  [状態] `no o.refunded` … 上限で出さず
スコープ: Status 4・Item 2・Order 2、長さ 4 状態、accept は最大 2 件（上限で止めたので、ほかにもあるかもしれません）
```

**accept（`kind: "trace"`）**は、仕様で到達できるトレースです。

`init` から action を重ねたもので、stuttering は数えません。長さは `--steps K` です。

`run --next` と同じ「いまと違うインスタンスだけを許す条件」を使い、**本質的に違うもの**を `--count N` 個まで作ります。原子の名前を付け替えただけのものは、同じと見ます。各ケースに、どの action・引数かを表す `actions` が付きます。頼んだ長さの道がなければ、短い長さに落とします（`bounds.steps_used`）。

**reject（`kind: "step"`）**は、accept のトレースの状態で、**ガードが偽になる action と引数の組**です。「実装は、この状態でこの操作を拒まなければならない」という意味です。action ごとに `--rejects M` 個まで作ります。偽になるガードの組が違うものを先に選び、状態の短いものを優先します。

ケース 1 つの形は次のとおりです（`reject-1`）。

```json
{
  "id": "reject-1", "kind": "step", "expect": "reject",
  "reason": "状態 1 で action pay[o = Order$0] を実行しようとしても、ガード `o.status = Unpaid` が偽です。実装はこの操作を拒まなければなりません",
  "reason_en": "…",
  "sigs": { "Item": ["Item$0"], "Order": ["Order$0"] },
  "static": { "items": [["Order$0", "Item$0"]] },
  "states": [ { "refunded": [], "status": [["Order$0", "Unpaid"]] },
              { "refunded": [], "status": [["Order$0", "Paid"]] } ],
  "actions": [ { "name": "pay", "args": { "o": "Order$0" } } ],
  "attempt": { "name": "pay", "args": { "o": "Order$0" } },
  "failed_guards": [ "o.status = Unpaid" ]
}
```

reject のケースは、拒むべき操作の**前**までのログ（`states`・`actions`）と、拒むべき操作 `attempt`、偽になったガードの式 `failed_guards` です。原子の名前は `Sig$k` です（`one sig` と enum の値は sig の名前）。

reject は、「ガード（`'` を含まない連言）が偽」の操作だけを選びます。ガードが偽なら本体も必ず偽なので、実装が許してよい理由がないからです。引数が定義域の外（存在しない原子を渡す）のケースは作りません。

### 構造だけの仕様

action がない仕様では、構造のインスタンスを作ります。

- **accept（`kind: "instance"`）**: 構造の制約と `invariant`（`init` があれば `init`）をすべて満たすインスタンスです。`run` と同じ探索で、本質的に違うものを `--count N` 個まで作ります
- **reject（`kind: "instance"`）**: **`invariant` を 1 つだけ破り、ほかの制約はすべて満たす**インスタンスです。`invariant` ごとに 1 つ作ります。`violates` に、名指しした invariant が入ります。破れないもの（ほかの制約から導かれる、またはスコープが小さすぎる）は、`skipped` に理由を書いて飛ばします

`examples/perm.uso` の出力は次のとおりです。

```text
$ uso800 testgen perm.uso --count 1
実装を試すケースを作りました！ 受け入れるべき 1 件・拒むべき 3 件
  accept-1     instance  Role 1
  reject-1     instance  invariant NoRoleCycle だけを破る
  reject-2     instance  invariant AdminHasAll だけを破る
  reject-3     instance  invariant SecretNeedsPerm だけを破る
スコープ: Perm 2・Role 2・User 2・Level 3・Doc 2、accept は最大 1 件（上限で止めたので、ほかにもあるかもしれません）
```

### ケースを `trace` に渡す

ケース全体が、そのままログとして `trace` に渡せます（メタ情報のキーは読み飛ばされます）。往復の約束は次のとおりです。

| ケース | `trace` に渡すと | 実装が正しく動いたとき |
|---|---|---|
| accept（`trace`・`instance`） | `conforms` | 実装のログも `conforms` |
| reject（`step`） | `conforms`（拒むべき操作の手前まで） | 実装が操作を拒む |
| reject（`step`）を、実装が**受け入れた**ログ | `diverges`（その遷移で `guard_failed`） | |
| reject（`instance`） | `diverges`（名指しした `invariant` だけ） | 実装の検証が拒む |

`reject-1` を実装が受け入れてしまったときのログは、状態を 1 つ足し、`actions` の最後に `attempt` を足したものです。`pay` した注文に、もう一度 `pay` を受け入れた実装を再現します。

```text
$ uso800 trace order.uso reject-1.json
実装は仕様どおりに動いています（状態 2 個・遷移 1 個を調べました）
…

$ uso800 trace order.uso reject-1-accepted.json
0o0 実装の嘘はっけん！ 状態 1 → 2 は仕様で許されません
  遷移 1→2: ログが示す action pay[o = Order$0] では説明できません。ガードが偽です: `o.status = Unpaid`
  action ごとに、合わない理由:
    pay[o = Order$0]  ガードが偽です: `o.status = Unpaid`
  仕様がこの状態で許す操作（ガードを満たすもの）:
    ship[o = Order$0]
    cancel[o = Order$0]
    実行できない action: pay, refund
```

（`…` と、「調べたもの」の行は省きました。）

実装の側の使い方は 5 つの手順です。

1. `uso800 testgen order.uso --out cases.json` でケースを作る
2. 実装のテストが `cases[]` を読み、accept の `trace` は `actions` どおりに実装を動かして、実装の状態をログの形で書き出す
3. `uso800 trace order.uso impl-log.json` で `conforms` を確かめる
4. reject の `step` は、`states` の最後の状態まで実装を進めてから `attempt` の操作を呼び、**拒否されること**を確かめる
5. reject の `instance` は、実装の検証にかけて、**拒否されること**を確かめる

実際のコードと CI の流れは、[手引きの 3〜4 章](../guide/implementation-testing.md)にあります。

### 出力の外側と、調べた量

`--json` の出力は、次の形です。

```json
{
  "schema_version": "0.1", "tool": { …, "solver": "batsat" }, "source": { … },
  "command": { "index": null, "kind": "testgen", "name": null },
  "status": "ok",
  "bounds": { "scopes": { "Status": 4, "Item": 2, "Order": 2 }, "exact": ["Status"],
              "steps": 4, "steps_used": 4, "bits": 4, "count": 2, "exhausted": false, "complete": false },
  "diagnostics": [],
  "summary": { "mode": "state_machine", "accept": 2, "reject": 4, "skipped": 0 },
  "cases": [ … ],
  "skipped": [ { "what": "invariant B", "reason": "…", "reason_en": "…" } ]
}
```

状態遷移の仕様の結果には、操作ごとの出現の数を表す `coverage` も付きます。中身は `cases` と、`actions[]` の `name`・`occurrences`・`cases`・`required` です。`--cover` を付けたときは、`cover` と、含められなかった `unmet` も入ります。指定した操作を含むトレースが作れないと、警告 `E0381` で、`status` は `unsat` です。

`bounds.exhausted` は、**accept がこれで尽きたか**を表します。`false` は、個数の上限で止めたことで、ほかにもあるかもしれません。`complete` は常に `false` です。

`status` は 6 種類です。

| `status` | 意味 | 終了コード |
|---|---|---|
| `ok` | ケースを出した | 0 |
| `unsat` | スコープの中に accept が 1 つもない。仕様が矛盾している可能性（`check` の `unsat` と同じ読み方） | 1 |
| `unsupported` | 評価器が扱えない式など | 2 |
| `resource_limit`・`timeout` | 上限（`--timeout` を含む） | 3 |
| `internal_error` | uso800 自身の誤り | 70 |

`--timeout SEC` を付けると、accept を 1 つも出せずに上限に達したとき、status は `timeout`（**E0902**）です。accept の数え上げの途中で上限に達したときは、出せた分を出し、`bounds.timed_out: true` と警告 E0902 を付けます（終了コードは 0）。reject を探す途中の時間切れは、「ない」と言わず、その reject を `skipped` に入れます。

出す前の**自己検査**があります。accept は、出力と同じ JSON にして読み直し、`conforms` になることを確かめます。reject は、期待どおりのずれになることを確かめます（`step` は再生した遷移でだけずれる、`instance` は名指しした invariant だけが破れる）。食い違えば `internal_error` で、翻訳器か変換の不整合を示します。

詳しくは [conformance.md の 4 章](../spec/conformance.md#4-テストの生成i1)を見てください。用語集の [`testgen`](glossary/07-conformance.md#testgen)も参照してください。

## 7.8 ランダムなシミュレーション（`simulate`）

`uso800 simulate` は、仕様の遷移を乱数で選んで、長いトレースを作ります。長いトレースでだけ破れる性質を探すことと、実装に流す長いトレースを作ることが、2 つの目的です。

```text
uso800 simulate <file.uso> [--runs N] [--steps M] [--seed S] [--scope N] [--bits N] [--invariants claim|assume]
                           [--assert NAME]... [--observe EXPR]... [--out FILE] [--cases FILE] [--rejects K]
                           [--timeout SEC] [--json] [--plain]
```

既定は `--runs 20 --steps 30 --seed 1 --scope 3 --invariants claim` です。`--steps` は、トレース 1 本の**操作の回数**の上限です（状態は最大で `steps + 1` 個）。

### トレース 1 本の作り方

1. **初期状態**: 構造の制約・`init`・`invariant` を満たす状態を、SAT で 1 つ選びます。毎回違う初期状態にするため、セルごとに乱数で「真になってほしい」という弱い希望（確率 1/3）を出します。希望を全部かなえると矛盾したら、矛盾の原因になった希望を乱択で 1 つずつ外して解き直します
2. **操作の選び方**: 状態で、ガードを満たす操作と引数を数え上げます（7.9 節の `enabled` と同じ）。**まず候補のある action を一様に、次にその引数の組を一様に**選びます。引数の多い action に偏らず、`refund` のような稀な action も選ばれます
3. **次の状態**: 選んだ操作の次の状態を、次の順で決めます。
   - 本体・フレームを満たす次の状態を、SAT で探します
   - 見つからない操作は、候補から外して選び直します（`blocked` に数えます）
   - 候補がなくなれば、そのトレースは `deadlock`（有効な操作がない）で終わります
4. **stuttering は選びません**。状態が増えず、乱択の回数を無駄にするからです
5. **毎回の検査**: 新しい状態で、`invariant` のすべてと、`assert` のうち `always P` の `P` を評価器で見ます。`--assert NAME` で対象を絞れます
   - 飛ばすのは次の 2 種類の `assert` です。理由つきで `checked.skipped` に出します
   - 1 つは `always P` でない `assert`、もう 1 つは `always P` の P が未来の演算子を含む `assert` です（どちらも活性など）
   - 未来の演算子は、`always`・`eventually`・`after`・`until`・`releases`・`'`・操作の発生です。P が過去の演算子だけなら調べます
6. **反例**: 破れたら、そこまでのトレース（`violation.log`）を返して止まります

トレースの終わり方は、`max_steps`（上限）・`deadlock`（有効な操作がない）・`violation` の 3 つです。

### `invariant` の扱い（`--invariants`）

uso800 の `invariant` は、「すべての状態で成り立つ前提」です。`check` は、`invariant` を破る遷移を黙って除きます。`simulate` は、これを選べます。

- `claim`（既定）: 次の状態を選ぶときに `invariant` を**課しません**。新しい状態で破れたら、**action が `invariant` を保っていない**という仕様の嘘として返します（`violation.kind: "invariant"`）。その `log` を `trace` に渡すと、遷移はすべて説明でき、**最後の状態の `invariant` だけ**がずれとして出ます
- `assume`: 次の状態にも `invariant` を課します。`invariant` を破る操作は選べません（`blocked`）。仕様の意味どおりのトレースだけをたどります。時相を含む `invariant` があると使えません（**E0390**）

### 乱数と再現

乱数は、自前の **SplitMix64** です。状態は 64 ビット 1 つで、出力の列は定義だけで決まります。外部の crate・CPU・Rust の版に依りません。トレース `k` の種は、`k = 0` なら `seed` そのもの、ほかは `seed` と `k` から混ぜた値です。同じ入力と同じ `uso800` のビルドなら、出力は一字一句同じです。

乱数の列（操作の選び方）は版をまたいでも同じです。しかし、SAT が選ぶ次の状態の細部は、翻訳器やソルバー（BatSat）の版が変わると変わりえます。版をまたぐ再現は、操作の選び方までです。

### 出力の例

仕様の嘘が見つからなかった場合は、調べた量が出ます。

```text
$ uso800 simulate order.uso --runs 5 --steps 10 --seed 1 --observe 'some o: Order | o.status = Shipped'
-u0 ランダムにたどりましたが、嘘は見つかりませんでした。ただし、見つからないことは「ない」ことではありません
調べたこと: トレース 5 本（頼んだのは 5）・操作 延べ 12 回（1 本あたり 0〜5、上限 10）・状態 延べ 17（重複を除くと 17）
  トレースの終わり方: deadlock 5
  操作の回数: pay 3・ship 1・cancel 4・refund 4
  見た性質: invariant 0 個・assert 0 個（invariant は claim）
  飛ばした: assert ShippedIsFinal … `always P` の P が未来の演算子（`always`・`eventually`・`after`・`until`・`releases`・`'`・操作の発生）を含むので、ランダムなシミュレーションでは調べません（途中までのトレースでは P の値が決まらないため。活性など）
  飛ばした: assert EveryOrderShips … `always P`（P は時相を含まない式）の形ではないので、ランダムなシミュレーションでは調べません（活性など）
  観測 `some o: Order | o.status = Shipped`: 1 本のトレースで着きました（最初は状態 3、延べ 2 状態）
スコープ: Status 4・Item 3・Order 3、種 1（乱数 splitmix64）。乱択の結果です。反例が見つからなくても、性質が成り立つとは言えません（調べたのは、ここに書いたトレースの本数・長さ・スコープだけです）
```

`--observe EXPR` は、真偽値の式を観測します。成り立つ状態に着いた**トレースの数**と、延べ状態数、最初の状態の番号を数えます。1 本も着かなければ `never: true` で、仕様が空か、スコープや長さが足りないのかもしれません。数字は「このシミュレーションの中で」の意味しか持ちません。

`order.uso` に、わざと偽の assert を足した `order-lie.uso` で、反例を探します。

```uso
// 嘘: キャンセルされた注文は存在しない
assert NeverCancelled {
  always all o: Order | o.status != Cancelled
}
```

```text
$ uso800 simulate order-lie.uso --runs 20 --steps 10 --seed 1 --assert NeverCancelled
0o0 嘘はっけん！ トレース 1（種 5206558337466748783）の状態 1 で、表明 NeverCancelled の `always` の中身が偽になりました
  操作の列（1 回）: cancel[o=Order$1]
  再現: uso800 simulate order-lie.uso --seed 5206558337466748783 --runs 1 --steps 10 --scope 3
  トレースは --out FILE で書き出せます（uso800 trace に渡せるログの形）
調べたこと: トレース 2 本（頼んだのは 20）・操作 延べ 1 回（1 本あたり 0〜1、上限 10）・状態 延べ 3（重複を除くと 3）
  トレースの終わり方: deadlock 1・violation 1
  操作の回数: pay 0・ship 0・cancel 1・refund 0
  見た性質: invariant 0 個・assert 1 個（invariant は claim）
スコープ: Status 4・Item 3・Order 3、種 1（乱数 splitmix64）。乱択の結果です。反例が見つからなくても、性質が成り立つとは言えません（調べたのは、ここに書いたトレースの本数・長さ・スコープだけです）
```

出力にある「再現」のコマンドを使うと、その 1 本だけを再現できます。実際に動かすと、トレース番号は 0 になり、同じ反例が出ます。

`--out FILE` には、反例のトレースのログだけを書きます（`states`・`actions` など）。反例がないときは何も書かず、標準エラーに知らせます。このログは、`trace` で調べられます。

反例のログの最後の状態は、仕様の遷移としては正しいので、`trace` の結果は `conforms` です。破れたのは `assert` で、`assert` は `trace` が調べないからです。

`invariant` を破った反例のログは、`trace` で最後の状態の `invariant` のずれとして出ます。

### 結果 JSON

次のコマンドを、既定の 20 本・30 遷移・種 1 で回すと、結果は次の形になります。一部を `…` で略しています。

`uso800 simulate order.uso --json --observe 'some o: Order | o.status = Shipped'`

```json
{
  "status": "no_violation_found",
  "bounds": { "scopes": { "Status": 4, "Item": 3, "Order": 3 }, "exact": ["Status"], "bits": 4,
              "runs": 20, "steps": 30, "seed": 1, "generator": "splitmix64", "invariants": "claim", "complete": false },
  "result": {
    "stats": { "runs_done": 20, "steps_total": 55, "steps_min": 0, "steps_max": 7,
               "states_total": 75, "distinct_states": 72,
               "ended": { "max_steps": 0, "deadlock": 20, "violation": 0 },
               "actions": [ { "name": "pay", "taken": 16, "runs": 12, "weight": 1, "required": false }, … ],
               "blocked": 0, "enumeration_truncated": 0 },
    "checked": { "invariants": [], "asserts": [], "skipped": [ { "what": "assert ShippedIsFinal", "reason": "…" }, { "what": "assert EveryOrderShips", "reason": "…" } ] },
    "violation": null,
    "observations": [ { "expr": "some o: Order | o.status = Shipped", "runs_reached": 9, "states_reached": 23, "first_state": 2, "never": false } ],
    "note": "乱択の結果です。反例が見つからなくても、性質が成り立つとは言えません（…）"
  }
}
```

外側の `schema_version`・`tool`・`source`・`command`・`diagnostics` は省きました。

`actions[]` の `runs` は、その操作を含むトレースの数です。`weight` は `--weight` の重み（既定 1）、`required` は `--cover` の操作かどうかを表します。`--cover` を付けたときだけ、`result` に `coverage`（`cover`・`runs_covering`・`unmet`）が付きます。

`bounds.complete` は**常に `false`** で、`note` にも書かれます。`status` は次のとおりです。

| `status` | 意味 | 終了コード |
|---|---|---|
| `violation` | 反例あり。`violation` に `kind`（`invariant`・`assert`）・`name`・`run`・`run_seed`・`state`・`actions`・`log` | 1 |
| `no_violation_found` | 反例が見つからなかった | 0 |
| `unsat` | スコープの中に初期状態がない。仕様が矛盾している可能性 | 1 |
| `unsupported` | action がない、`seq` の引数を持つ操作がある、など | 2 |
| `resource_limit`・`timeout` | 上限（`--timeout` を含む）。`timeout` のとき `result` は `null` で、それまでにたどったトレースは出さない | 3 |
| `internal_error` | uso800 自身の誤り | 70 |

上限は、`--runs` が 100000、`--steps` が 100000 までです。MCP は `runs` が 200、`steps` が 1000、`scope` が 6 までです。

`distinct_states` は、原子の名前の付け替えを同じとは見ません。トレースごとに別の初期構造から始めるので、`states_total` に近くなります。

出す前の自己検査があります。作ったトレースを**すべて**ログとして読み直し、評価器で仕様に照らします。正常なトレースは `conforms`、`invariant` 違反のトレースは、最後の状態の `invariant` だけがずれです。食い違えば `internal_error` です。

### 実装に流す長いトレース（`--cases`・`--rejects`）

`--cases FILE` は、トレースごとに accept のケース（`kind: "trace"`）を、`testgen` と同じ形の `{ "cases": [...] }` に書きます。ケースがなくても、空の `cases` を書きます。反例が出たときなどです。

`--cases-format trace` を付けると、ケースを `run --json` の `trace` と同じ形で書きます（既定は `log`）。

`--rejects K` を付けると、トレースごとに K 個、**トレースの途中の状態でガードが偽になる操作**（`kind: "step"`）も書きます。反例のあったトレースは書きません。

```text
$ uso800 simulate order.uso --runs 5 --steps 10 --seed 1 --cases sim-cases.json --rejects 2
…
ケース（accept 5 件・reject 6 件）を sim-cases.json に書きました（`testgen` と同じ形）
```

accept のトレースだけでは、ゆるすぎる実装は見つかりません。accept は、仕様が許す動きしか再生しないからです。たとえば、出荷済みの注文をキャンセルできてしまう実装（`cancel-shipped`）は、出荷済みの状態で reject を試して初めて見つかります。長いトレースが、その深い状態まで連れて行きます。実験の結果は、[手引きの 13 章](../guide/implementation-testing.md)にあります。

詳しくは [conformance.md の 11.2 節](../spec/conformance.md#112-ランダムなシミュレーションuso800-simulatesimulate)を見てください。用語集の [`simulate`](glossary/07-conformance.md#simulate)も参照してください。

## 7.9 いま有効な操作の一覧（`enabled`）

`uso800 enabled` は、状態を 1 つ受け取り、`action` ごとに、**ガードを満たす引数の組**をすべて数え上げます。評価器だけで調べるので、SAT は使いません（`--body`、例や反例を探す `--cmd`、未知を含むログを除く）。SAT を使ったときは、結果 JSON の `tool.solver` が `batsat` になります（使わないときは `none`）。

```text
uso800 enabled <file.uso> (--cmd NAME|INDEX [--state N] | --log LOG.json [--step K]) [--body] [--timeout SEC] [--json] [--plain]
```

状態の取り方は 2 つです。

- `--cmd NAME|INDEX [--state N]`: コマンドが見つけた反例や例の、状態 N（`uso800 eval` と同じ選び方）
- `--log LOG.json [--step K]`: 実装のログの状態 K

```text
$ uso800 enabled order.uso --log order-ok.json --step 1
状態 1 で起こせる操作は 4 通りです
  o pay: 1 通り
      pay[o = o2]
  o ship: 1 通り
      ship[o = o1]
  o cancel: 2 通り
      cancel[o = o1]
      cancel[o = o2]
  x refund: 0 通り
  ガード（本体のうち `'`・時相を含まない連言）だけを見た数え上げです。ガードを満たしても、本体を満たす次の状態があるとは限りません
```

ここでの[ガード](#何を調べるか)は、`check deadlock` の「実行できる」と同じ定義です。

ガードの数え上げは、実際に起こせる操作より多めに出ることがあります（過大近似）。ガードを満たしても、本体の更新（`'` を含む連言）・フレーム・構造の制約を満たす次の状態があるとは限りません。本体が矛盾する action も「有効」と出ます。結果の `note` に、必ずこのことが書かれます。

### 本体まで調べる（`--body`）

`--body` を付けると、ガードを満たす組ごとに、「本体・フレーム・構造の制約（と `invariant`）を満たす次の状態があるか」を、SAT で調べます。次の状態は、渡した状態の原子の中で探します（有界で、ログなら、ログに出てくる原子だけです）。

結果には、次の 3 つが付きます。

- `actions[].calls[].next_state_exists`: その組に、次の状態があるかです
- `actions[].next_state_count`: action ごとに、次の状態がある組の数です
- `result.next_state_total`: 全体で、次の状態がある組の数です。全部の組を調べたときだけ出ます（出ないときは、キーごとありません）

**ガードは真なのに実行できない action** は `guard_only` に出ます（本体が矛盾している疑い）。1 回に調べる組は 200 までで、超えた組は `null` です。`seq` の引数を持つ組は調べられません（`null`）。

### 結果 JSON

`--json` の外側は、`schema_version`・`tool`・`command`・`status`・`from`・`state`・`result` です。`command` の `kind` は `"enabled"` です。

`source` と `bounds` はありません。`from` は、状態の取り方によって、`{ "log": ファイル, "step": K }` か `{ "command": 番号, "state": N }` になります。

`result` の主なキーは次のとおりです。

| キー | 意味 |
|---|---|
| `enabled`・`disabled` | ガードを満たす組がある action・ない action の名前 |
| `guard_only` | （`--body` のとき）ガードは真だが次の状態がない action |
| `total` | ガードを満たす組の総数 |
| `next_state_total` | （`--body` で全部調べたときだけ）次の状態がある組の総数 |
| `stutter_allowed` | `option stutter = off` でなければ `true` |
| `actions[]` | `name`・`params`・`count`（引数の組の数）・`count_exact`（数え上げを 100000 で打ち切ったら `false`）・`calls[]`（`args` と `next_state_exists`。50 件まで）・`listed`・`omitted`。`--body` のときは `next_state_count` も付く |
| `note`・`note_en` | 近似であることの注意。常に出る |

`--timeout SEC` は、SAT を使う部分（`--cmd` でコマンドの例や反例を探すとき、`--body`、未知を含むログ）に、全体で 1 つの期限を付けます。上限に達すると終了コード 3 です。`--json` なら `{ status: "timeout", diagnostics: [E0902] }` を出します。「有効な操作がない」とは言いません。

### 部分ログの状態から

ログに未知があっても、`enabled` は答えます。状態 K の値は、未知かもしれません。そこで、[7.4 節](#74-部分ログ)と同じ「ログ全体が仕様に合う埋め方」を、すべて考えます。ログ全体とは、構造・`init`・`invariant`・説明のついた遷移です。操作ごとの判定は、次の 3 つです。

| 判定 | 意味 |
|---|---|
| `enabled`（有効） | どの埋め方でも、ガードを満たす引数がある |
| `maybe`（未知によっては有効） | 有効になる埋め方も、ならない埋め方もある |
| `disabled`（無効） | どの埋め方でも、ガードを満たす引数がない |

`order.uso` で、状態 2 の `status` を未知にした 3 状態のログ（`maybe.json`）の出力です。状態 0 は初期状態、状態 1 は `o1` を支払った状態です。

```json
{ "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
  "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
  "states": [ { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]], "refunded": [] },
              { "status": [["o1", "Paid"], ["o2", "Unpaid"]], "refunded": [] },
              { "status": null, "refunded": [] } ] }
```

```text
$ uso800 enabled order.uso --log maybe.json --step 2
状態 2 で起こせる操作を、未知の値の埋め方すべてについて調べました
  ? pay: 未知によっては有効
      例: pay[o = o2]
  ? ship: 未知によっては有効
      例: ship[o = o1]
  o cancel: 有効
      例: cancel[o = o2]
  ? refund: 未知によっては有効
      例: refund[o = o2]
  未知の値を、ログ全体が仕様に合うようにすべての埋め方で動かして調べました。`maybe` は「未知によっては有効」です。ガードだけを見た数え上げです（本体を満たす次の状態があるかは見ません）
```

調べ方は、SAT を 2 回使います。ログの制約に加えて、状態 K で操作のガードが真になる場合と、偽になる場合を、それぞれ調べます。有効になる埋め方の 1 つで、ガードを満たす引数の組の例を 5 組まで付けます（`example_calls`）。

ログに合う埋め方がなければ、`status` は `log_diverges`、`result.consistent` は `false` で、判定は出ません。終了コードは 1 です。ずれは `uso800 trace` で調べます。状態 K に未知がなければ `maybe` は出ず、ふつうの数え上げと同じです。`--body` は、未知を含むログでは無視されます。引数の組の総数は、埋め方で変わるので出しません。

### `trace` との組み合わせ

遷移のずれがあると、`trace` はずれた遷移の手前の状態で、仕様が許す操作を `result.allowed` に添えます（7.3 節の「仕様がこの状態で許す操作」）。中身は `enabled` と同じです。

詳しくは [conformance.md の 11.1 節](../spec/conformance.md#111-いま有効な操作の一覧uso800-enabledenabled_actions)を見てください。用語集の [`enabled`](glossary/07-conformance.md#enabled)も参照してください。

## 7.10 ITF との相互変換

**ITF（Informal Trace Format）**は、Quint と Apalache が使うトレースの JSON 形式です。`trace` の入力にでき、`testgen` の出力にできます。Quint や Apalache が出したトレースを、uso800 の仕様に照らすこともできます。

| 向き | コマンド |
|---|---|
| ITF を読んで検査 | `uso800 trace spec.uso --itf trace.itf.json [--map map.json]` |
| ITF をログに変える | `uso800 itf import spec.uso trace.itf.json [--map map.json] [--out FILE]` |
| ログを ITF に変える | `uso800 itf export spec.uso log.json [--out FILE]` |
| テストケースを ITF で出す | `uso800 testgen spec.uso --format itf [--out DIR]`（`DIR/<id>.itf.json`。`--out` なしは ITF の配列を標準出力へ） |

MCP では、`trace_check` の `itf`・`itf_path`・`itf_map`・`itf_map_path` が対応します。`testgen` の `format: "itf"` も使えます。

ログと ITF を行き来する変換は、仕様の `var` のフィールドごとに、ITF の変数を 1 つ対応させます。

### ログから ITF へ

`uso800 itf export` は、ログを ITF にします。`order-ok.json` を変換すると、状態 1 は次のようになります。

```json
{ "items": { "#map": [["o1", { "#set": ["i1"] }], ["o2", { "#set": ["i1"] }]] },
  "mbt::actionTaken": "pay",
  "mbt::nondetPicks": { "o": "o1" },
  "refunded": { "#map": [] },
  "status": { "#map": [["o1", "Paid"], ["o2", "Unpaid"]] } }
```

`vars` は `["items", "status", "refunded", "mbt::actionTaken", "mbt::nondetPicks"]` です。決まりは次のとおりです。

- 変数は、仕様のすべての `var` のフィールドと `var sig`、それに `var` でないフィールド（全状態に同じ値）です。`unobserved` に書いたものは変数にしません
- フィールドは、持ち主ごとの `#map`（持ち主 → 値）です。値は、フィールドの型で決まります
  - `one`・`lone` で 1 行だけなら原子、1 項の集合なら `#set`、列なら配列、2 項以上は `#set` の `#tup` です
  - 整数は `#bigint`、`String` は文字列、`var sig` は `#set` です
  - ITF からログへ戻すときの対応は、[値の写し方](#値の写し方)の表です
- 遷移の action があれば、`mbt::actionTaken`・`mbt::nondetPicks` を足します。状態 0 は `"init"`、指定なしは空の文字列です
- `sigs`・`bits`・`testgen` のメタ情報は、ITF の `#meta.uso800` に入れます。読む側がこれを使って元のログに戻します。**ほかのツールが書いた ITF には `#meta.uso800` がない**ので、原子の宣言は写像の `sigs` と値の中身から決めます
- 値が未知（`null`）の状態は `#unserializable` です
- ログ → ITF → ログの往復は、行や原子の並びと、省略した空の関係を除いて、元のログに戻ります

`testgen --format itf` で出したケースは、そのまま `trace --itf` で読めます。

```text
$ uso800 testgen order.uso --count 1 --steps 3 --rejects 1 --format itf --out itfout
ITF を 5 件、itfout に書きました（<id>.itf.json。`uso800 trace --itf` で読めます）

$ uso800 trace order.uso --itf itfout/accept-1.itf.json
実装は仕様どおりに動いています（状態 3 個・遷移 2 個を調べました）
調べたもの: 状態 3 個・遷移 2 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

reject のケースは、ITF にすると、前置きのトレースと `#meta.uso800.log_meta.attempt`（拒むべき操作）になります。ITF に「拒む」を表す標準の欄はないので、Quint Connect などで再生するときは、`attempt` を自分で読んでください。

ノードごとのログ（`nodes`）は ITF にできません。ITF は 1 本のトレースだからです。`trace` が並べた `merge.merged_log` を渡してください。

### ITF からログへ（写像ファイル）

ITF の変数名や値を、仕様のフィールド・原子に写すために、ITF の名前と仕様の名前の対応表を、写像ファイル（JSON）に書きます。渡すには `--map`（MCP は `itf_map`）を使います。名前が同じなら既定で対応するので、`{}` や省略でもかまいません。知らないキーは **E0721** です。

| キー | 意味 |
|---|---|
| `vars` | `{ "ITF の変数": "仕様のキー" \| null \| {"to": "仕様のキー", "owner": "原子"} }`。仕様のキーは、ログの `states` のキーと同じ。`null` は無視。`owner` は、値が原子 1 つのとき持ち主を決める |
| `ignore` | 無視する ITF の変数の配列（Quint だけが持つ内部の変数など） |
| `ignore_unmapped` | `true` なら、対応のない変数を誤り（E0721）にせず無視する |
| `atoms` | `{ "ITF の文字列": "uso800 の原子の名前" }`。enum の値・`one sig` の名前に合わせる（`"UNPAID": "Unpaid"`） |
| `sigs` | `{ "sig の名前": ["原子", …] }`。どの sig の原子かを宣言する |
| `bits` | 整数のビット幅（1〜16。既定 4） |
| `actions` | `{ "ITF の action の名前": "仕様の action の名前" }` |
| `args` | `{ "action": { "仕様の引数": "nondetPicks の名前" } }`。書かなければ引数と同じ名前 |
| `missing` | ITF にない仕様の `var` のフィールド・`var sig` の扱い。`"unknown"`（既定。部分ログの `unobserved` にして SAT で埋める）か `"empty"`（空とみなす） |

`examples/conformance/order-quint-run.map.json` が、注文の仕様と Quint の仕様（`order.qnt`）の写像です。

```json
{
  "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
  "ignore": ["stepCount"],
  "atoms": { "UNPAID": "Unpaid", "PAID": "Paid", "SHIPPED": "Shipped", "CANCELLED": "Cancelled" },
  "actions": { "payAction": "pay", "shipAction": "ship", "cancelAction": "cancel", "refundAction": "refund" },
  "args": { "pay": { "o": "order" }, "ship": { "o": "order" }, "cancel": { "o": "order" }, "refund": { "o": "order" } }
}
```

（`description` は省きました。）

ITF の状態 `i` は、ログの状態 `i` です。番号が揃うので、ずれの報告の場所が、そのまま ITF の場所になります。この写像で、手書きの ITF を `trace` に通した出力です。

```text
$ uso800 trace order.uso --itf order-quint-run.itf.json --map order-quint-run.map.json
実装は仕様どおりに動いています（状態 5 個・遷移 4 個を調べました）
  記録されていない値を 1 個埋めると仕様どおりになります（埋め方はこの 1 通りに決まります）
    全状態: items = o1 -> i1, o2 -> i1
未知の値 1 個は、SAT（batsat）で埋めて調べました
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

ITF に `items` がないので、仕様の `items` は「未知」として SAT が埋めました（`missing` の既定）。`order-quint-run-bad.itf.json` は、出荷済みの注文をキャンセルしたトレースで、`trace` はずれを報告して終了コード 1 を返します。

### 値の写し方

ITF の値を、置き場所の列の型に従って、行（組の配列）に写します。

| ITF の値 | 写し方 |
|---|---|
| 変数の外側が `#map`・レコード | 持ち主 → 値。キーが持ち主の原子で、値は残りの列に写す |
| 変数の外側が `#set`・配列・`#tup` | 持ち主から始まる行の集合 |
| 変数の値が原子 1 つ | 持ち主が `one sig` のフィールドだけ（`owner` で指定もできる） |
| 文字列 | 原子の名前（`atoms` で改名）。列が `String` 型なら `{"str": …}` |
| `#bigint`（素の整数も可） | 整数 |
| 真偽値 | 文字列 `"true"`・`"false"` の原子。`#map`（値が真偽値）のキーのうち `true` のものだけが入る集合の書き方は使える |
| 和型 `{"tag", "value"}`（value が unit） | タグ名の原子（enum の値）。和型はタグつきの値（Rust の enum に近い）、unit は中身のない値 |
| 配列（`seq` のフィールド） | 添字つきの行 `[持ち主, 0, 要素]`… |
| `#map`（入れ子。`A -> B` のフィールド） | キー → 値を、列を 1 つずつ進めて行にする |
| `#unserializable` | その状態のその変数は未知（`null`）。部分ログとして SAT で埋める |
| 変数がない（`vars` に載らない仕様の `var`） | `missing` に従う（既定は `unobserved`） |

### action の読み方

Quint の `--mbt` は、状態に `mbt::actionTaken` と `mbt::nondetPicks` を足します。状態 `i`（`i ≥ 1`）の `mbt::actionTaken` が、遷移 `i-1 → i` の action です。状態 0 の値（Quint は `"init"`）は読み飛ばします。

空の文字列やキーがない状態は「指定なし」で、どの action でもよいことになります。1 つも名前がなければ、ログに `actions` を付けません。

名前は写像の `actions` で仕様の名前に直せます。仕様にも `stutter` にもない名前は、警告（**E0726**）を出して指定なしにします。`mbt::nondetPicks` は、仕様の action の引数ごとに、同じ名前（か `args` で決めた名前）のフィールドを読みます。ほかのフィールドは無視します。

### 写せないものと診断

写せないものは、黙って落とさず診断にします。場所は `states[i].変数.#map[j].key` のような ITF の位置です。

| 診断 | 例 |
|---|---|
| **E0720** | ITF の形の誤り（オブジェクトでない・`vars`/`states` がない・知らない最上位のキー・`loop` が状態の数の外）。ノードごとのログは ITF にできない |
| **E0721** | 写像の誤り（知らないキー・値の型）。仕様にないフィールド・sig の名前。対応のない ITF の変数 |
| **E0722** | 集合の集合・集合の中のマップ・中身（payload）のある和型・入れ子の `#unserializable`・値の項数が型と合わない・整数を整数でない列に置く |
| **E0723** | 整数が `bits` で表せる数の外（必要な `bits` を案内する）・64 ビットを超える |
| **E0724** | 原子の名前を決められない（enum の値でない文字列。値の一覧と `atoms` の書き方を案内する）。abstract な sig・`var sig` の原子で sig が決まらない（`sigs` に書く） |
| **E0725** | `var` でないフィールドの値が、状態によって違う |
| **E0726**（警告） | 最後の状態以外に戻る `loop`（有限のログとして扱う）。仕様にない action の名前（指定なしにする） |

`loop` は、**有限のログとして扱います**。最後の状態へ戻る（`loop` が状態数から 1 を引いた数）なら、`trace` の「最後の状態が無限に繰り返される」と同じ読みなので、何も言いません。それ以外は警告 E0726 を出して、輪を調べません。輪を調べるラッソの検査は、この版にはありません。

### ITF の限界

- ITF の整数は無限、uso800 は有界の原子です。整数が `bits` に入らないときは、自動で広げずに **E0723** にして、必要な `bits` を案内します
- 集合の集合・payload のある和型・レコードの値（フィールドの束）は写せません
- 原子の名前は、ITF の文字列そのままです（Quint の型つきの名前 `c1_OF_PERSON` もそのまま）。名前の食い違いは `atoms` で直します
- Quint 自体の取り込み（`.qnt`）や、Apalache・Quint の実行は、uso800 はしません。ITF を介して結果だけ受けます
- ITF の仕様の文書で確かめた内容を実装しています。`mbt::nondetPicks` の `Option` の書き方は、文書にありません。そこで `{"tag":"Some","value":x}`・`{"tag":"None",…}`・素の値のどれも受けます
- 実物の Quint 0.31.0 が出した ITF でも、手元で確かめられます。`scripts/quint-itf-test.sh` に、Quint の出力のフォルダを `QUINT_GOOD_DIR`・`QUINT_BAD_DIR` で渡します。上の出力は、手書きの ITF で動かしたものです

詳しくは [conformance.md の 12 章](../spec/conformance.md#12-itf-との相互変換round-19)を見てください。用語集の [ITF](glossary/07-conformance.md#itf)も参照してください。

## 7.11 診断コードの一覧

実装との突き合わせで出る診断コードを、まとめておきます。

| コード | 出る場所 | 意味 |
|---|---|---|
| `E0380` | `testgen`・`simulate` | `--cover`・`--weight` の操作の名前が仕様にない（終了コード 64） |
| `E0381` | `testgen`・`simulate` | `--cover` で指定した操作を含むトレースを作れなかった（警告） |
| `E0390` | `trace`・`testgen`・`simulate` | 評価器や翻訳器が扱えない式。大きな `set` の引数（定義域が 16 を超える）も含む |
| `E0701`〜`E0706` | ログ | 7.2 節の表 |
| `E0707` | ノードごとのログ | 前後関係の誤り（知らない出来事・自分自身・循環） |
| `E0720`〜`E0726` | ITF | 7.10 節の表 |
| `E0900` | すべて | uso800 自身の誤り（`internal_error`） |
| `E0901` | 未知を含むログ・ノードごとのログ | 上限に達した（`resource_limit`）。状態が 200 個を超える、探索が `--max-search` に達した、など |
| `E0902` | `--timeout` | 時間の上限に達して、決着がつかなかった（`timeout`）。`--next` の途中は警告 |
| `E0903` | `trace` | 1 つの遷移で試す引数の組の数が `--max-assignments`（既定 1048576）を超えた（`resource_limit`）。7.3 節 |

診断の一覧は、[5 章](05-results.md)にもまとまっています。

## 7.12 仕様から実装の検証用コードを作る（`export`）

`trace` と `testgen` は、実装が動いた記録（ログ）を仕様に照らします。見つかるのは、ログに出てきたずれだけです。`uso800 export` は、仕様の `action` のガード・効果・フレームを、Rust と TypeScript で**実行できる述語**にして書き出します。述語があれば、実装を「全部の入力（有界）」またはテストで、仕様に照らせます。

```mermaid
flowchart LR
  spec["仕様<br/>order.uso"]
  spec -- "uso800 export kani" --> rs["spec_order.rs<br/>状態の型・guard_X・step_X<br/>Kani のハーネス"]
  spec -- "uso800 export ts" --> ts["order.model.ts<br/>型・guard_X・step_X<br/>監視器・check_log"]
  human["人が書く<br/>抽象化関数 alpha と apply"]
  rs --- human
  ts --- human
  rs -- "cargo kani" --> kani["有界の全入力で<br/>ガード・効果・フレーム"]
  ts -- "fast-check など" --> mbt["任意の操作の列<br/>拒むべき操作も含む"]
```

どちらも、実装の状態を仕様の状態に写す**抽象化関数** `alpha` と、実装の操作を呼ぶ `apply` は人が書きます。uso800 が出すのは、仕様の状態の型・述語・検査の雛形です。

### 書き出せる断片

`examples/order.uso` と同じ種類の仕様です。

- `enum`・根の sig（`extends` も `in` もないもの）・`one sig`
- sig か `enum` を指す 1 項のフィールド（多重度は `one`・`lone`・`some`・`set` のどれかです。`var` かどうかは問いません）
- 引数つきの `action`（引数は 1 つの原子を取るもの）・`invariant`・`init`
- 式は、次のものを書き出せます。量化子と多重度（`all`・`some`・`no`・`one`・`lone`）、比較（`in`・`=`・`!=`）、集合の演算（`+`・`-`・`&`・`.`）、`x.f'`、論理（`and`・`or`・`not`・`implies`・`iff`）、`if`・`let`、述語・関数の呼び出しです

推移閉包・濃度（`#`）・整数・文字列・列・継承・`var sig`・矢印の型・`set` の引数は、**E1101** で断ります。原子の数が多すぎる（Rust は 64 個、TypeScript は 30 個を超える）と **E1102** です。`--scope` で数を減らします。

フレームの意味は、3.10.1 節のとおりです。引数 `x` について `x.f'` が出てくれば、`f` のうち `x` の行だけが自由になり、ほかの行は変わりません。`f'` が出てこなければ、`f' = f` です。それ以外の形で `f'` に触れる操作（警告 E0410）は、フレームを課しません。

### Rust と Kani（`export kani`）

出力は 1 つの Rust のファイル（`spec_order.rs`）です。

| 出るもの | 中身 |
|---|---|
| `State` | 抽象の状態。フィールドごとに、持ち主の原子の番号順の配列（`one` は値、`lone` は `Option`、`some`・`set` は `bool` の配列） |
| `guard_X`・`step_X` | 操作 `X` のガードと、1 回の遷移（本体とフレーム）。普通の Rust の関数で、Kani なしでも動く |
| `init`・`invariants` | 仕様の `init` と、1 つの状態だけを見る `invariant` |
| `trait Concrete` | 人が書く部分: `from_abstract`・`alpha`（抽象化関数）・`representable`・`apply_X` |
| `check_X` | 任意の状態・引数で、「成功 ⇔ ガード」「成功なら `step_X`（と `invariant`）が成り立つ」「失敗なら状態は変わらない」を `assert` する |
| `proof_X` | Kani のハーネス（`#[cfg(kani)]`）。状態を任意にして、`well_formed`・`representable`・`invariant` を `kani::assume` してから `check_X` を呼ぶ |

仕様の `invariant` は、到達できない状態からの偽の反例を避けるために、前提（`kani::assume`）に入れます。実装が `invariant` を保つことは、`check_X` が成功のあとで `assert` します。

人が書く部分は、`examples/order-impl/src/spec_impl.rs` が例です。次の出力は、手元の 4 コア・16 GB の環境で、ハーネスを 2 つずつ並べて回したときの秒数です。

仕様は許すが実装の型に入らない状態は、`representable` で外します。たとえば実装の `refunded` は `bool` なので、仕様の `refunded` が自分以外を指す状態は表せません。外した状態は、Kani が調べません。

```text
$ JOBS=2 sh scripts/kani-order-impl.sh
Kani: 注文 2 件・品物 1 個・unwind 4 まで（全部の状態・引数で）
  correct: 全ハーネスが通りました (215 秒)
  ship-unpaid: 破れたハーネス: proof_ship  (238 秒)
  pay-cancelled: 破れたハーネス: proof_pay  (216 秒)
  cancel-shipped: 破れたハーネス: proof_cancel  (157 秒)
  strict-cancel: 破れたハーネス: proof_cancel  (137 秒)
  refund-rewrites-status: 破れたハーネス: proof_refund  (135 秒)
  cancel-touches-next: 破れたハーネス: proof_cancel  (143 秒)
  double-refund: 破れたハーネス: proof_refund  (126 秒)
すべて期待どおりです（正しい実装は通り、間違いはどれも見つかりました）
```

結果は、「注文 2 件・品物 1 個・unwind 4 まで」というスコープつきの主張です。このスコープの外（注文が 3 件以上など）で破れる間違いは、見つけません。スコープは、生成したファイルの先頭と `proof_X` の前のコメントに書いてあります。

`cargo kani` を回すのは利用者で、uso800 は Kani を同梱せず、呼びもしません。Kani の導入は `cargo install --locked kani-verifier && cargo kani setup` です（動作確認は 0.68.0）。

`guard_X` は、本体の最上位の連言のうち、今の状態だけを見る式です。「成功 ⇔ ガード」は、この定義での話です。ガードが真でも本体が矛盾して実行できない操作（効果どうしが食い違うなど）は、`check_X` が「成功なら `step_X`」で見つけます。

生成した述語を普通の Rust として回すテストは、`examples/order-impl/tests/export_diff.rs` です。調べることは 2 つです。1 つは、ランダムな実行（正しい実装と間違えた 7 版）で、述語の判定と `trace` の判定が一致することです。もう 1 つは、小さな状態の全部で `check_X` が正しい実装を通し、間違いを 7 つとも見つけることです。

### TypeScript（`export ts`）

出力は 1 つの TypeScript のファイル（`order.model.ts`）です。依存はありません。Node の型の剥がしで、そのまま動きます。Node 22.18 以降は既定で、それより前は `--experimental-strip-types` を付けます。

| 出るもの | 中身 |
|---|---|
| `State`・`row_f`・`well_formed` | 抽象の状態（enum は文字列、sig の原子は番号）。集合の値と構造の検査 |
| `guard_X`・`step_X`・`init`・`invariants` | Rust と同じ述語 |
| `ACTIONS`・`allOps`・`enabled` | 操作の表。`allOps` は引数の全部の組（ガードが偽のものも含む）。`enabled` は、今の状態でガードが真の操作 |
| `Monitor` | 実行時の監視器 |
| `decode_log`・`check_log` | `trace` のログを読み、各状態・最初の状態・各遷移を仕様に照らす（`trace` と同じ判定） |
| `Sut`・`run_ops` | 人が書く実装の包み（`create`・`alpha`・`apply`）と、操作の列を仕様に照らす関数 |

`--pbt FILE` を付けると、fast-check の仕様ベースのテスト（model-based testing）の雛形（`model_test`）も書きます。操作は `allOps()` の全部から選ぶので、**拒むべき操作も生成します**。ガードが偽の操作を生成しないテストは、「拒むべき操作を受け入れてしまう」間違いを見つけられません（調査 17 の実験）。

**実行時の監視器**は、過去の演算子（`before`・`once`・`historically`・`since`・`triggered`）だけの `assert` と `invariant` を、状態を 1 つずつ渡して調べます（`Monitor.step`）。過去の演算子ごとに 1 つ前の値だけを覚えます。

未来の演算子（`always` の入れ子・`eventually` など）を使う `assert` は監視できないので、書き出さず、警告 E1103 を出します。`assert` の先頭の `always P` は「すべての状態で P」、`always` のない `assert` は「最初の状態で」と読みます。

過去の演算子の中で、量化子の変数は読めます。変数の値の組ごとに覚えます。`let`・述語の引数の変数を読む形は書き出せません。

例は `examples/order-impl-ts/` です。`node model-check.ts`（依存なし）が、無作為な操作の列で、正しい実装を通し、間違えた 5 版をどれも見つけます。`npm install` のあと `node mbt.ts` を回すと、同じ検査を fast-check の縮小つきで回します。

### 意味の二重化を防ぐ差分テスト

書き出した述語は、uso800 の評価器とは別に、仕様の意味をもう 1 つ持ちます。ずれると、書き出したコードが間違った判定をします。そこで、差分テストを `sh scripts/check-all.sh` に入れています。

- `node scripts/export-ts-test.mjs`: `uso800 simulate` で作ったケース（accept と reject）と、そのログを 1 か所だけ変えた変異のログ（値・引数・操作の名前を変える）を、`trace` と書き出した `check_log` に渡します。判定が一致するかを調べます。過去の演算子の `assert` は、`invariant` に書き直した仕様で `trace` と、監視器の判定を比べます
- `cargo test -p order-impl --test export_diff`: Rust の述語を、同じ形で `trace` と比べる

### 限界

- 有界の全部の入力は Kani、テストは fast-check です。書き出したコードは、仕様が要件を言い表していることも、抽象化関数が正しいことも確かめません。抽象化関数が誤っていれば、見つかるのは写し方のずれだけです
- 原子の数は、書き出すときに決めた数ちょうどです。それより少ない状態（注文が 1 件だけなど）は、別のスコープで書き出して調べます
- 活性（`eventually` など）は、Kani でも監視器でも扱えません。仕様の段の検査（`check`・`--unbounded`）で調べます
- ガード `guard_X` は、本体の最上位の連言のうち今の状態だけを見る式です（`check deadlock` と同じ近似）

詳しくは、[impl-design.md の 3.1・3.2・3.4](../spec/impl-design.md) と、手引きの [Kani と TypeScript の実行できる仕様で調べる（15 章）](../guide/implementation-testing.md)を見てください。


## 7.13 限界

見つからないことは、間違いがないことではありません。この章のコマンドは、次の限界の中で動きます。

- **有界・有限**: `testgen` は、スコープ（`--scope`）・長さ（`--steps`）・個数（`--count`）の中で出します。`trace` は渡されたログについてだけの話です。`simulate` は乱択なので、見つからなくても成り立つとは言えません。どの結果の `bounds.complete` も、常に `false` です（`complete` は「スコープの中を調べ尽くしたか」を表す印で、この章のコマンドでは `true` になりません）
- **活性は調べません**。`eventually` など、無限のトレースを前提にする性質は、有限のログでは確かめられません。最後の状態から先も調べません
- **抽象化関数は実装側の仕事**です。状態を実装の変数に写す関数が間違っていれば、見つかるのは「写し方のずれ」です
- **部分ログ**は、状態が 200 個までで、ずれは最初の 1 か所だけです。埋めて通ることは、実装がその値を持っていた証拠ではありません
- **並行・分散の実装**は、出来事を 1 つの瞬間として扱います。区間の重なりによる線形化可能性は、扱いません
- **reject（`step`）はガードが偽の操作だけ**です。引数が定義域の外、ガードは真だが更新が矛盾する操作、`invariant` を壊す操作は作りません。ガードを持たない action（本体がすべて `'` を含む）には、reject が出ません
- **reject（`instance`）は `invariant` の違反だけ**です。構造の制約（多重度など）の違反と、`init` の違反のケースは作りません
- **ケースの選び方で見つかり方が変わります**。既定の `testgen` は、深い状態で初めて間違える実装を取りこぼします。`simulate --rejects` や、`--count`・`--rejects` を増やして補います
- ブラウザ版（`uso800-wasm`）には、これらのコマンドは入っていません

## 7.14 次に読むもの

- [実装のずれを探す手引き](../guide/implementation-testing.md): 動く例（`examples/order-impl/`）を使った手順の本です。計装・再生・CI・差分テスト・TypeScript 版・Lean とのつなぎ方
- [conformance.md](../spec/conformance.md): この章の根拠になった草案です。確かめたテストの一覧が詳しく書いてあります
- [6 章](06-commands.md): コマンドと MCP のツールの一覧です。`trace_check`・`testgen`・`simulate`・`enabled_actions` と、6.24 節の `export` を扱います
- [5 章](05-results.md): 結果 JSON と診断コードの一覧
- 用語集の [実装との突き合わせの用語](glossary/07-conformance.md)

[仕様書の目次へ戻る](README.md)
