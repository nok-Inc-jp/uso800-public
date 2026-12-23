# 実装のずれを探す手引き（`.uso` の仕様と Rust・TypeScript）

uso800 の目的の 1 つは、Rust・TypeScript など**他の言語で書いた実装の矛盾**を、`.uso` の仕様に照らして洗い出すことです。
仕様（`.uso`）を正しい基準とし、実装を仕様に合わせて調べます。仕様の書き方は[用語集の `.uso`](../manual/glossary/01-basics.md#uso)にあります。
この手引きは、動く例を使って、手順を順番に説明します。例は `examples/order-impl/`（Rust）と `examples/order-impl-ts/`（TypeScript）です。
コマンドとログの形の仕様は [docs/spec/conformance.md](../spec/conformance.md) にあります。
設計の根拠は [docs/research/09-spec-impl-conformance.md](../research/09-spec-impl-conformance.md) の 3 章です。

## 0. 全体の流れ

```text
   仕様 order.uso ──testgen──▶ ケース（accept / reject）──▶ 実装で再生 ──▶ 実装のログ
        ▲                                                                    │
        ├───────────────────────────── trace ◀───────────────────────────────┤
        │                                                                    │
        └──────────── trace ◀──── ランダムな操作を投げた実装のログ（差分テスト）┘
```

用語を先に決めておきます。accept は「仕様が許す操作の並び」、reject は「仕様が拒むべき操作」です。
どちらも [`testgen`](../manual/glossary/07-conformance.md#testgen) が作ります。
フレーム違反は、操作が触れてはいけない所まで状態を変えてしまうことです（[用語集](../manual/glossary/04-temporal.md#frame)）。
差分テストは、実装にランダムな操作を投げ、そのログを仕様で判定するテストです（5 章）。

| 部品 | 向き | 見つかるもの |
|---|---|---|
| `uso800 testgen` の accept のケースを実装で再生する | 仕様 → 実装 | 仕様が許す動きを、実装が**できない**、または違う状態になる（フレーム違反など） |
| `testgen` の reject のケースを実装に試す | 仕様 → 実装 | 仕様が**拒むべき**操作を、実装が受け入れてしまう |
| 実装のログを `uso800 trace` にかける | 実装 → 仕様 | 実装がしたことが、仕様で許されない |
| ランダムな操作を投げて `trace` にかける（差分テスト） | 実装 → 仕様 | 上と同じ。作ったケースより先まで、種を変えて何度でも |

これは、Cedar（AWS の認可言語）の開発方法（verification-guided development）と同じ形です。形式的な仕様を書き、性質を示し、実装は差分ランダムテストで仕様と突き合わせます。
違いは、判定役の仕様が `.uso`（関係の制約と action）で、実装と同じ言語で書き直さなくてよいことです。

## 1. 題材

`examples/order.uso` は注文の状態遷移です（`pay`・`ship`・`cancel`・`refund`）。

```
action ship[o: Order] {
  o.status = Paid
  o.status' = Shipped
}
action refund[o: Order] {
  o.status = Cancelled
  no o.refunded
  o.refunded' = o              // status は触れていないので変わらない
}
```

`examples/order-impl/` は、これをふつうの Rust として実装した小さな crate です。`cargo test --workspace` で回り、`publish = false` です。

| ファイル | 役割 |
|---|---|
| `src/shop.rs` | 実装本体（`Shop`）。`pay` / `ship` / `cancel` / `refund`。**わざと間違えた版**（`Bug`）に切り替えられる |
| `src/trace.rs` | 計装。抽象化関数（`abstract_state`）と、操作を呼ぶたびにログを残す `TracedShop` |
| `src/replay.rs` | `testgen` のケースを実装で再生する |
| `src/random.rs` | 種を固定したランダムな操作（依存なしの乱数） |
| `src/bin/order-impl.rs` | 上を CLI から呼ぶ道具（`random`・`replay`） |
| `tests/` | uso800（`uso800-core` の API）を判定役にした結合テスト |
| `ci.sh` | uso800 の CLI で一通り調べる流れ（CI に入れる形） |

実装（`shop.rs`）は uso800 に依存しません。ログを JSON にする `trace.rs` だけが `serde_json` を使います。

わざと入れた間違い（`Bug`）は 7 つです。

| 名前 | 間違い | 破る仕様 |
|---|---|---|
| `ship-unpaid` | 未払いの注文を出荷できる | `ship` のガード `o.status = Paid` |
| `pay-cancelled` | キャンセル済みの注文を支払える | `pay` のガード `o.status = Unpaid` |
| `cancel-shipped` | 出荷済みの注文をキャンセルできる | `cancel` のガード（`ShippedIsFinal`） |
| `double-refund` | 返金を何度でもできる | `refund` のガード `no o.refunded` |
| `strict-cancel` | 支払い済みの注文のキャンセルを拒む（**厳しすぎる**） | 仕様が許す操作 |
| `refund-rewrites-status` | 返金で status を書き換える | `refund` は status に触れない（フレーム条件） |
| `cancel-touches-next` | キャンセルで次の注文も変えてしまう | 別の注文は変わらない（フレーム条件） |

## 2. 手順 1: 実装に計装する（抽象化関数とログ）

計装は、実装を動かしながらログを取る仕掛けを入れることです。
抽象化関数は、実装の状態を仕様の値に写す関数です。この 2 つを作ります。

ログは JSON のオブジェクト 1 つです（形の全体は conformance.md の 1 章）。原子（atom）の名前は実装が自由に付けます（この例は `o0`・`o1`、品物は `i0`）。

```json
{
  "sigs":   { "Order": ["o0", "o1"], "Item": ["i0"] },
  "static": { "items": [["o0", "i0"], ["o1", "i0"]] },
  "states": [
    { "status": [["o0", "Unpaid"], ["o1", "Unpaid"]], "refunded": [] },
    { "status": [["o0", "Paid"],   ["o1", "Unpaid"]], "refunded": [] }
  ],
  "actions": [ { "name": "pay", "args": { "o": "o0" } } ]
}
```

やることは 2 つです。

**(a) 抽象化関数**: 実装の状態を、仕様の `var` のフィールドの値に写す関数です。`order.uso` では `status` と `refunded` です（`src/trace.rs`）。

```rust
pub fn abstract_state(shop: &Shop) -> Snapshot {
    Snapshot {
        status: shop.orders().iter().map(|o| o.status).collect(),
        refunded: shop.orders().iter().map(|o| o.refunded).collect(),
    }
}
// 仕様の `refunded: lone Order` は、返金済みなら自分自身を指す
// → refunded = [["o1", "o1"]]
```

書き方の指針:

- 仕様の `var` のフィールドごとに、実装のどこを読めばその値になるかを決めます。実装の内部の都合（キャッシュ・ID の採番など）は写しません
- `var` でないフィールド（`items`）は `static`、`var` でない sig の所属は `sigs` に、**最初に 1 回だけ**書きます
- 省略した `var` のフィールドは「空」と読まれます。「未知」とは読まれません
- 書き忘れて黙って通ることがないように、記録できないフィールドは 6 章の `unobserved` を使います
- 仕様の関係は、実装の配列・マップを**持ち主から始まる組の集合**にすれば書けます。`one`・`lone` のフィールドは 0 個か 1 個の組です

**(b) 計装**: 操作のたびに、操作と、その**後**の状態を残します。実装本体には手を入れず、包む型にします。

```rust
pub fn call(&mut self, op: Op, order: usize) -> Result<(), OpError> {
    let r = self.shop.apply(op, order);
    if r.is_ok() {
        self.actions.push((op, order));              // どの action を、どの引数で
        self.states.push(abstract_state(&self.shop)); // その後の状態
    }
    r   // 拒んだ操作は、状態が変わらないのでログには足さない
}
```

- `actions[i]` は状態 `i` → `i+1` の action です。**書いておくと**、ずれの説明が「この action では説明できない」と具体的になります
- 書かなければ「どれかの action か [stuttering](../manual/glossary/04-temporal.md#stutter)（何も変えない遷移）」で調べます
- 拒んだ操作をログに足さないのは、仕様の action は「起きたこと」だからです。拒んだことの正しさは、4 章の方法で別に確かめます
- 本番のログ（イベントの列）を使うなら、イベントを読んで同じ形に変える変換を書けばよいです

## 3. 手順 2: `testgen` のケースを実装で再生する

```sh
uso800 testgen examples/order.uso --count 10 --steps 5 --rejects 30 --json --out cases.json
```

このとき、ケースは accept が 10 件・reject が 118 件できます（終了コードは 0 です）。

- `accept`（`kind: "trace"`）: 仕様で到達できる動きです
  - 実装は、`actions` どおりに動かし、**全部受け入れなければなりません**
  - 確かめ方は、実装が残したログを `trace` に渡すことです。`conforms` になるはずです
- `reject`（`kind: "step"`）: ガードが偽になる操作（`attempt`）です。`states` の最後の状態まで実装を進めてから `attempt` を呼びます。**実装は拒まなければなりません**

Rust での再生は `src/replay.rs` です。原子の名前（`Order$0`）を実装の注文の番号に読み替えて、実装を動かします。

```rust
// accept: 全部受け入れる。ログを残して trace に渡す
let t = replay_accept(case, None)?;            // 実装が拒んだら Err(ReplayError::Rejected { step, .. })
let result = spec.trace(&t.to_log(Observe::All));
assert_eq!(status(&result), "conforms");

// reject: 手前まで進めて attempt を呼ぶ
match replay_reject(case, None)? {
    RejectOutcome::Rejected => {}                   // 正しい
    RejectOutcome::Accepted => panic!("拒むべき操作を受け入れた"),
    RejectOutcome::PrefixDiverged(why) => panic!("{why}"), // 手前の操作ですでにずれた
}
```

コマンドラインなら、同じ処理を `order-impl replay` が行います。

```sh
cargo run -q -p order-impl -- replay cases.json --out-dir logs   # accept のログを logs/ に書き、reject の結果を表示
```

reject を実装が受け入れるのは「ゆるすぎる」間違い、accept を実装が受け入れられない、または状態が違うのは「厳しすぎる」「余計に書き換える」間違いです。

## 4. 手順 3: `trace` で判定する（CI に入れる）

```sh
uso800 trace examples/order.uso impl-log.json           # 遊び心あり
uso800 trace examples/order.uso impl-log.json --plain   # 真面目
uso800 trace examples/order.uso impl-log.json --json    # 結果 JSON（正本）
```

実装がずれると、どの遷移で、なぜ許されないかが出ます。`cancel-shipped` の間違いは、出荷済みの注文をキャンセルしてしまうものです。次のような、短いログで確かめられます（`impl-log.json`）。

```json
{
  "sigs":   { "Order": ["o0"], "Item": ["i0"] },
  "static": { "items": [["o0", "i0"]] },
  "states": [
    { "status": [["o0", "Unpaid"]],    "refunded": [] },
    { "status": [["o0", "Paid"]],      "refunded": [] },
    { "status": [["o0", "Shipped"]],   "refunded": [] },
    { "status": [["o0", "Cancelled"]], "refunded": [] }
  ],
  "actions": [
    { "name": "pay",    "args": { "o": "o0" } },
    { "name": "ship",   "args": { "o": "o0" } },
    { "name": "cancel", "args": { "o": "o0" } }
  ]
}
```

`order.uso` を同じフォルダに置いて、`uso800 trace order.uso impl-log.json --plain` を回します。最初の 2 行は次のとおりで、終了コードは 1 です。

```text
不一致: 遷移 2→3
  遷移 2→3: ログが示す action cancel[o = o0] では説明できません。ガードが偽です: `o.status in Unpaid + Paid`
```

終了コードは、0 = 適合、1 = ずれあり、2 = 仕様かログの誤り、3 = 上限（探索の上限・時間切れ）、64 = 使い方の誤り、70 = 内部エラーです。CI では 0 以外を失敗にします。
`examples/order-impl/ci.sh` が、testgen → 再生 → trace の流れを 1 本にしたものです。

```sh
cargo build -p uso800-cli
USO800=target/debug/uso800 examples/order-impl/ci.sh                       # 正しい実装: 0
USO800=target/debug/uso800 BUG=cancel-shipped examples/order-impl/ci.sh   # ずれが見つかる: 1
```

GitHub Actions に入れるなら、実装のテストが `trace` を呼ぶ形か、次のような段にします。

```yaml
- run: cargo build --release -p uso800-cli
- run: USO800=target/release/uso800 examples/order-impl/ci.sh
```

**拒んだ操作が正しいかの調べ方**: `trace` は、実装がしたことしか調べません。
だから、実装が**拒んだ**操作が正しい拒否かは、そのままでは分かりません。
たとえば `strict-cancel` は、仕様が許す操作を拒みます。
状態を変えずにその操作をしたログ（`TracedShop::to_log_with_attempt`）を `trace` にかけると、必ず `diverges` になります。そのとき `result.divergence.candidates` の、同じ action・同じ引数の候補の `verdict` を読みます。

| `verdict` | 意味 |
|---|---|
| `guard_failed` | ガードが偽。仕様もその操作を拒む。**拒否は正しい** |
| `update_failed`（など） | ガードは真。仕様は許す。実装が**厳しすぎる** |

`tests/random_diff.rs` の `spec_forbids` がこれです。

**「起きたこと」についての性質をログに課す**（Round 26）: `invariant` に操作の発生（`ship[o]`）を書くと、ログの遷移の並びについての性質を、仕様の中で言えます。たとえば「出荷は支払いのあとだけ」です（[grammar.md の 21 章](../spec/grammar.md)）。

```uso
invariant ShipAfterPay { all o: Order | ship[o] implies once pay[o] }
```

発生（[用語集](../manual/glossary/04-temporal.md#occurrence)）について、次のことが言えます。

- 発生は「遷移が操作の本体とフレームを満たすか」で決まります。ログに `actions` を書いても省いても結果は同じです（書いた遷移は、その操作の発生になります）
- 支払いなしに出荷したログは、`invariant ShipAfterPay` のずれとして出ます。ただし、`order.uso` の `init` は状態 0 を `Unpaid` に決めるので、次の例のように `init` のない仕様で、状態 0 が `Paid` のログを渡します
- ログの最後の状態には、次の状態がありません。そこで、最後の状態は「自分に戻る」遷移を持つものとして読みます

`order.uso` から `init` と `assert`・`check`・`run` を除き、末尾に上の `invariant` を足した仕様を `order-occ.uso` とします。この仕様に、状態 0 が `Paid` で、次の状態が `Shipped` のログを渡すと、次のようになります。

```text
$ uso800 trace order-occ.uso nopay.json --plain
不一致: 状態 0（invariant ShipAfterPay）
  状態 0 で invariant ShipAfterPay が成り立っていません
調べたもの: 状態 2 個・遷移 1 個・init 0 個・invariant 1 個
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

## 5. 手順 4: ランダムな操作の差分テスト（uso800 を判定役にする）

`src/random.rs` は、種から、注文 1〜3 件・品物 1〜2 個の実装を作り、60 回、ランダムな操作（`pay`・`ship`・`cancel`・`refund` と注文）を投げます。実装が受け入れたものがログに残ります。

```sh
cargo run -q -p order-impl -- random --seed 7 > log.json        # 実装のログ
cargo run -q -p order-impl -- random --seed 7 --bug cancel-shipped > bad.json
uso800 trace examples/order.uso log.json --plain   # 適合
uso800 trace examples/order.uso bad.json --plain   # ずれあり（種によっては、実装が間違いの分岐を通らず、適合する）
```

テスト（`tests/random_diff.rs`）は、種を 0〜199 で固定し、次を確かめます。

- 正しい実装は、全部 `conforms` です。実装が拒んだ操作（延べ 11,117 個）も、すべて仕様が拒むもの（`guard_failed`）です
- 間違えた版は、どれも最初の 20 回の実行のうちに見つかります
- ずれが見つかるのは、実装が間違いの分岐（わざと入れた間違いの処理）を通ったときだけです。通ったのに見逃すことも、通らないのにずれと誤って報告することもありません
- 実装は、分岐を通ったかを `Shop::take_deviated` で報告します。これはテストが答えを知るための仕掛けで、本物の実装には要りません
- ずれた遷移の場所が、間違いの分岐を通った操作と**一致します**

Cedar の DRT は libFuzzer で入力を作りますが、同じ形です。入力の作り方を変えたいときは、`random_run` を差し替えます（cargo-fuzz・proptest の生成器でもよい）。判定は `trace` のままです。

## 6. 手順 5: 一部の値しか記録できない実装（部分ログ）

実装が `refunded` を記録しない（ログに出していない）としても、`unobserved` で「未知」と書けば調べられます。

```json
{
  "sigs": { "Order": ["o0"], "Item": ["i0"] },
  "static": { "items": [["o0", "i0"]] },
  "unobserved": ["refunded"],
  "states": [ { "status": [["o0", "Unpaid"]] }, { "status": [["o0", "Cancelled"]] } ]
}
```

- 状態の一部だけが分からないなら `"status": null`（その状態だけ未知）と書きます。全状態で記録しないなら `unobserved` を使います
- uso800 が、未知の値を仕様どおりにうまく埋められるかを SAT で調べます。埋められれば `conforms`（`result.partial.completion` に埋めた値）、どう埋めても合わなければ `diverges` です
- この例では `--partial`（Rust は `Observe::WithoutRefunded`）で、同じ実装を調べられます

返金を 2 回してしまう `double-refund` の間違いを、部分ログで見つける例です。実装の例では `PARTIAL=1 BUG=double-refund examples/order-impl/ci.sh` で回せます。

ここでは、同じ形のログを手で書きます。ファイル名は `partial-bad.json` です。`refunded` は `unobserved` にして、`actions` は `cancel`・`refund`・`refund` の順に書きます。

```text
$ uso800 trace order.uso partial-bad.json --plain
不一致: 遷移 2→3
  遷移 2→3: 記録されていない値をどう埋めても、ログが示す action refund では説明できません。矛盾に関わる制約: 遷移 1→2、遷移 2→3
  記録されていない値（4 個）をどう埋めても、ここは仕様で許されません
  ここまでは埋められます: 状態 3 個・遷移 2 個
```

結果（`tests/replay_cases.rs`・`tests/random_diff.rs`）は次のとおりです。

- 正しい実装は、部分ログでも全部 `conforms` です
- 受け入れた操作で仕様を破る間違い（`strict-cancel` 以外の 6 つ）は、部分ログでも、全部記録したときと**同じ遷移で**見つかります
- 見つからないのは `strict-cancel` だけです。拒んだ操作は、どのログにも残らないためです。部分ログの限界ではなく、ログの性質です

未知を含むログは SAT で調べるので、状態は 200 個までです。

## 7. 結果: 間違いごとに、どれが見つけたか

`cargo test -p order-impl -- --nocapture` で表が出ます（`testgen --count 10 --steps 5 --rejects 30`）。

| 間違い | accept 再生（実装が拒否した数 / ログがずれた数） | reject（受け入れた数） | ランダム差分（200 回中、見つかった数） |
|---|---|---|---|
| `ship-unpaid` | 0 / 0 | **10**（`ship`。状態は Unpaid） | 103 |
| `pay-cancelled` | 0 / 0 | **24**（`pay`。Cancelled） | 184 |
| `cancel-shipped` | 0 / 0 | **2**（`cancel`。Shipped） | 78 |
| `double-refund` | 0 / 0 | **13**（`refund`。`no o.refunded` が偽） | 183 |
| `strict-cancel` | **6** / 0（`cancel` を拒む） | 0 | 87（拒否が誤り） |
| `refund-rewrites-status` | 0 / **10**（`refund` の遷移） | 0 | 184 |
| `cancel-touches-next` | **10** / 0（あとの操作を拒む） | 0 | 71 |

読み方:

- **ゆるすぎる版**（上 4 つで、拒むべき操作を受け入れる間違いです）は、accept のケースでは見つかりません。仕様が許す動きだけを再生するためです
- ゆるすぎる版を見つけるのは reject のケースで、受け入れた操作は間違いの action と一致します
- **厳しすぎる版**は、reject では見つかりません（拒むのは正しいので）。accept の再生で、実装が許される操作を拒みます
- **状態を余計に書き換える版**は、accept の再生のログが `trace` でずれます（フレーム違反）。ずれた遷移は、間違いの action（`refund`）の遷移です
- **ランダム差分**は、どの間違いも見つけます。種を固定した最初の 20 回の実行のうちに見つかります

## 8. TypeScript 版と、他の言語

`examples/order-impl-ts/` に、同じ実装の TypeScript 版があります（依存はなく、Node 22.18 以降は `.ts` をそのまま実行できます）。

```sh
node examples/order-impl-ts/check.ts --runs 20 --uso800 target/debug/uso800                        # 正しい実装: 0
node examples/order-impl-ts/check.ts --runs 20 --bug cancel-shipped --uso800 target/debug/uso800   # ずれあり: 1
node examples/order-impl-ts/check.ts --runs 20 --bug double-refund --partial --uso800 target/debug/uso800
```

`order.ts` の `abstractState`・`TracedShop.toLog` が、2 章と同じ抽象化関数と計装です。
`check.ts` は、ランダムな操作を投げて `uso800 trace --json` を呼びます。
**他の言語でも、同じ形のログを出せばよいです**（JSON のオブジェクト 1 つで、`sigs`・`static`・`states`・`actions` を持ちます）。uso800 側は言語を見ません。
本番のイベントログを使うなら、イベント列から状態列を組み立てる変換を書きます。

## 9. Lean で仕様の性質を示すこととのつなぎ方

Cedar は、(1) Lean で書いた仕様で性質を証明し、(2) Rust の実装をその仕様と差分テストで突き合わせました。証明は仕様についてで、Rust との一致はテストで確かめるだけです。同じ分担になります。

| 段 | 道具 | 何が分かるか |
|---|---|---|
| 仕様の嘘を探す | `uso800 check order.uso` | 仕様の性質（`ShippedIsFinal` など）の反例。仕様自体の矛盾 |
| 仕様の性質を証明する | `uso800 lean order.uso` で書き出して Lean で証明します（[lean4.md](../spec/lean4.md)）。先に[帰納的](../manual/glossary/03-checking.md#inductive)かを `check inductive` で調べます | 仕様が性質を**スコープによらず**満たす |
| 実装を仕様に合わせる | この手引き（`testgen`・`trace`） | 実装の動きが仕様で許される（調べたケースとログについてだけ） |

つまり、「仕様が性質を満たす」ことは Lean（または `check` の有界の検査）、「実装が仕様に従う」ことはこの手引きのテストで確かめます。2 つをつなぐのは仕様（`.uso`）そのものです。
たとえば `ShippedIsFinal` を仕様で示し、`cancel-shipped` を実装の差分テストが見つける、という分担です。実装が仕様に従うことの**証明**は含みません（次章）。

## 10. 限界

- **有界・有限**: `testgen` は指定したスコープ・長さ・個数の中だけ、`trace` は渡したログについてだけです。実装全体の正しさの証明ではありません。見つからないことは、間違いがないことを意味しません
- **ケースの選び方で見つかり方が変わる**: 既定（`--count 3 --rejects 2`）では `cancel-shipped` を reject のケースが見つけません。出荷済みの状態からの `cancel` を選ばないためです。`--count 10 --rejects 30` で見つかります。取りこぼしが心配なら、ランダムな差分テストも組み合わせます
- **reject はガードが偽の操作だけ**: 引数が定義域の外、ガードは真だが更新が矛盾する操作、`invariant` を壊す操作は作りません（conformance.md の 6 章）
- **拒否の確かめは別の手順**: ログには受け入れた操作しか残らないので、実装が拒んだ操作の正しさは、4 章の方法（`verdict`）か reject のケースで確かめます
- **整数の引数を `args` に書かないログは、組の数に上限があります**: `actions` に引数を書かない遷移では、`trace` が引数の定義域の組を総当たりで試します（整数なら `2^bits` 個ずつ）。1 つの遷移で試す組の数が 1048576（2^20）を超えると、調べる前に `resource_limit`（`E0903`・終了コード 3）で断ります。ログの `args` に全部の引数を書けば 1 組だけを調べるので、上限に関わりません（実装のログは、引数を知っているので、書いてください）。書けないときは、ログの `bits` を下げるか、`--max-assignments N` で上限を上げます
- **活性は調べません**（`eventually` など）。有限のログでは確かめられないためです
- **並行・分散の実装**: ノードごとのログ（`nodes`）は、順序を探して調べられます（11 章）。ただし出来事は 1 つの瞬間とみなします。操作の時間の区間の重なりを考える線形化可能性（並行な操作が、ある 1 列の順に起きたように見えること）は扱いません
- **抽象化関数は実装側の仕事**: 写し方が間違っていれば、見つかるのは「写し方のずれ」です。複雑な実装では、写し方の正しさ自体を疑ってください
- **部分ログ**: 状態は 200 個まで、ずれは最初の 1 か所だけです。未知のフィールドの値が、仕様のうえで何通りにも決められるときは、`conforms` でも「埋め方は 1 通りに決まらない」と出ます
- **例の `deviated` の仕掛け**: テストが「見逃しも誤報もない」ことを確かめるために、わざと入れた間違いの分岐を実装が報告します。本物の実装では、見つかったずれを手で調べます

## 11. 並行・分散の実装のログ（ノードごと）

ノードやプロセスごとにログが出て、全体の順序が分からない実装でも、ログをノードごとに書けば調べられます（Round 14、仕様は conformance.md の 9 章）。
`states`・`actions` の代わりに、`nodes`（ノードごとの出来事の配列で、出来事の `state` は部分でかまいません）と、最初の状態 `init` を書きます。ノードをまたぐ前後関係が分かるなら `after`（`"ノード#番号"` の配列）で足します。

```text
$ uso800 trace examples/order.uso examples/conformance/order-nodes-ok.json
ノードをまたぐ順序を、こう並べれば辻褄が合います:
    payments#1 → warehouse#1 → payments#2 → payments#3
$ uso800 trace examples/order.uso examples/conformance/order-nodes-bad.json   # after を逆向きにした
0o0 実装の嘘はっけん！ 状態 0 → 1 は仕様で許されません
  遷移 0→1: ログが示す action ship[o = o1] では説明できません。ガードが偽です: `o.status = Paid`
  ……
  いちばん長く並べられた前半: 0 個
    - payments#1 は、先に warehouse#1 を置く必要があります
  ……
```

- `conforms` なら、仕様で許される並べ方（と、並べたふつうのログ）が分かります。`diverges` なら、どう並べても合わない（最長の前半と、そこから先で置けない理由が出ます）
- 前後関係（`after`）を足すほど探索は速く、そして厳しくなります。足した `after` が間違っていると、本当は正しい実装が `diverges` になります
- 動く例: `examples/order-impl/tests/concurrent_nodes.rs`
  - ランダムな実行を、注文ごとにノードへ分けます
  - ノードをまたぐ順序を捨てても、正しい実装は必ず `conforms` です
- 出来事の数と探索の上限は `--max-events`（既定 100）・`--max-search`（既定 20000）で決めます。`--max-search` の上限に当たると `resource_limit`（`E0901`・終了コード 3）になります。`--max-events` を超える出来事のログは、ログの誤り（`E0706`・終了コード 2）です

## 12. Quint・Apalache の ITF とつなぐ

Quint（や Apalache）を使うチームの資産とは、トレースの JSON 形式 **ITF** でつなげます（Round 19、仕様は conformance.md の 12 章）。

```sh
# Quint が出した ITF（`quint run --out-itf`・`--mbt`）を、uso800 の仕様に照らす
uso800 trace examples/order.uso --itf examples/conformance/order-quint.itf.json \
    --map examples/conformance/order-quint.map.json --plain
# 実装のログを ITF にする（Quint のビューア・itf を読む道具に渡す）／ITF をログとして見る
uso800 itf export examples/order.uso log.json --out log.itf.json
uso800 itf import examples/order.uso quint.itf.json --map map.json
# 仕様から作ったテストケースを ITF で出す（`<id>.itf.json`）
uso800 testgen examples/order.uso --format itf --out target/cases-itf
```

- 写像ファイルは、ITF の変数・値を仕様に対応させます。名前が同じなら省けます。
  - `status` が `"UNPAID"` なら `"atoms": {"UNPAID": "Unpaid"}` と書きます
  - Quint だけの変数は `"ignore": [...]` に入れます
  - action の名前は `"actions"`、引数は `"args"` に書きます
- `mbt::actionTaken`・`mbt::nondetPicks` があれば、`trace` の action の指定になります。なければ「どの action でもよい」と読みます
- ITF に出てこない仕様の `var` は「記録されていない値」として SAT で埋めます（6 章と同じです。`"missing": "empty"` で空にもできます）
- 写せない値（集合の集合・大きすぎる整数・enum にない文字列など）は、ITF の場所つきの診断（E0720〜E0726）になります
- 実装の例で確かめる: `USO800=target/debug/uso800 sh scripts/itf-order-impl-test.sh`
  - ログを ITF にして `trace --itf` に通します
  - `BUG=cancel-shipped` なら、ずれが見つかります

## 13. ランダムなシミュレーションで長いトレースを作る（Round 19）

`testgen` の既定（`--count 3 --rejects 2`）は、短い accept のトレースの状態でしか reject を作りません。
そのため、**深い状態で初めて間違える**実装を取りこぼします（10 章）。
深い状態とは、何回も操作した後でしか着かない状態です。たとえば `cancel-shipped`（出荷済みの注文をキャンセルできてしまう）は、出荷済みの状態に着いて初めて間違えます。
`uso800 simulate` は、仕様の遷移をランダムに選んで長いトレースを作り、その途中の状態で「拒むべき操作」を作れます。

```sh
uso800 simulate examples/order.uso --runs 20 --steps 20 --rejects 3 --seed 1 --cases cases.json
cargo run -q -p order-impl -- replay cases.json --out-dir logs --bug cancel-shipped   # reject を実装が受け入れたら NG
```

`--cases` のケースは `testgen` と同じ形なので、`replay` にそのまま渡せます（accept の再生ログは `uso800 trace` に渡せる）。
accept のトレースだけでは、ゆるすぎる実装（3 章の終わりを参照）は見つかりません（仕様が許す動きしか再生しないため）。**reject（`--rejects K`）が見つけます**。

試した結果です。`order.uso` から `--runs 20 --steps 20 --rejects 3` でケースを作りました。
それを `order-impl replay --bug cancel-shipped` にかけています。
「受け入れてしまいました」と出た数を数えています。

| ケースの作り方 | 見つけた reject の数 |
|---|---|
| `testgen`（既定） | 0 |
| `simulate` の accept だけ（`--rejects 0`） | 0（ゆるすぎる実装は、accept では見つからない） |
| `simulate --rejects 3`、種 1・2・3・4・5 | 3・1・2・2・0（5 回中 4 回で見つかる。種 5 は、出荷済みの注文に `cancel` を選ばなかった） |

正しい実装は、どの種でも全部通ります。取りこぼしが心配なら `--rejects` と `--runs` を増やします（見つからないことは、間違いがないことではありません）。
実行の途中の状態を使うので、**深い状態に着く長さ**（`--steps`）が要ります（`order.uso` で出荷済みになるには、`pay`・`ship` の 2 回以上）。
例の `order-impl` の `replay` は、注文が 1 つもない実行（`--scope` が許す空の構造）を `BadCase` として扱えません。
NG と出ますが、実装の誤りではありません。実装側の再生で、注文のない実行は飛ばしてください。

仕様側の使い道（実装を流さない）もあります。
`uso800 simulate spec.uso --steps 200` は、長いトレースでしか破れない `assert`・`invariant` を見つけます。
SAT が重い大きなスコープの前に使います。
時間は実行の本数と遷移の数に比例し、`--bits` が 1 つ上がると 3〜4 倍になります。release ビルドで回してください（research/22）。
ただし**乱択なので、見つからなくても成り立つとは言えません**（`bounds.complete` は常に `false`）。詳しくは [conformance.md](../spec/conformance.md) の 11 章を読んでください。

## 14. 参照の仕様に対してテストを流す（Round 26）

AI が仕様を書き直したとき、人が承認した仕様（参照）からずれていないかを、テストで確かめます。仕様のファイルに書いた `test expect`・`example`・`assert P is … Q` を、仕様と参照の両方で実行して、結果を比べます。

```sh
uso800 test spec.uso --against reference.uso            # テストごとに一致・食い違い（証拠つき）
uso800 test spec.uso --against reference.uso --mutants 30 --seed 1   # 参照の変異をテストが見つけるか
```

- 終了コードは、0 = 全部一致、1 = 食い違いあり、2 = 仕様・参照の誤りか参照で実行できないテストあり、3 = 決着しないテストあり（時間の上限など）、64 = 使い方の誤りです。生き残った変異は終了コードに影響しません
- 食い違いは、インスタンスが見つかった側のインスタンス（トレース）つきで出ます。「仕様では通るが参照では通らない」は、仕様が緩すぎるか、テストが意図を外しています。「参照では通るが仕様では通らない」は、仕様が厳しすぎます
- 変異で殺せなかったものは、テストが足りない所の手がかりです（意味が変わらない変異のこともあります）。実装のテスト（`testgen`・`trace`）の質を測る目安にもなります
- 実装の側のテストは、この節の前の流れ（`testgen`・`trace`）です。これは仕様の側のテストです
- 詳しくは `docs/spec/grammar.md` の 23 章・`docs/spec/mcp-cli.md` の 18 章を読んでください

ここまでで、仕様を基準に、実装のずれを 3 つの向きから探せます。仕様から作ったケースを実装で再生すること、実装のログを `trace` で判定すること、ランダムな操作で判定を繰り返すことです。
どれも調べたスコープとログのことしか言えません（10 章）。取りこぼしが心配なら、組み合わせて使ってください。

## 15. 仕様から Kani のハーネスと TypeScript の実行できる仕様を作って調べる（Round 29）

ここまでの手順は、実装が動いた記録（ログ）を仕様に照らしました。見つかるのは、ログに出てきたずれだけです。`uso800 export` は、仕様の `action` のガード・効果・フレームを**実行できる述語**にして書き出します。述語があれば、実装を、有界の全部の入力（Kani）や、拒むべき操作を含む任意の操作の列（fast-check）で調べられます。

```sh
uso800 export kani examples/order.uso --scope "2 Order, 1 Item" --unwind 4 --out examples/order-impl/src/spec_order.rs
uso800 export ts   examples/order.uso --out examples/order-impl-ts/order.model.ts --pbt examples/order-impl-ts/order.pbt.ts
```

どちらも、人が書くのは次の 3 つだけです（`examples/order-impl/src/spec_impl.rs`・`examples/order-impl-ts/sut.ts` が例です）。

1. **抽象化関数 `alpha`**: 実装の状態を、仕様の状態（生成した `State`）に写します。2 章の `abstract_state` と同じ立場です
2. **`apply`**: 実装の操作を呼んで、受け入れたら `true`、拒んだら `false` を返す
3. （Rust だけ）**`from_abstract`**（仕様の状態を表す実装の状態を作る）と **`representable`**（仕様は許すが実装の型に入らない状態を外す）

### Rust: Kani で、有界の全部の入力を調べる

Kani は、AWS が標準ライブラリの検証にも使っている Rust のモデル検査器です。<!-- 表記: 例外 -->`cargo install --locked kani-verifier && cargo kani setup` で入ります（動作確認は 0.68.0）。生成した `spec_order.rs` には、操作ごとの `proof_X` があります。

```sh
sh scripts/kani-order-impl.sh                       # 正しい実装と、間違えた 7 版（手で回す。check-all には入れていません）
ORDER_BUG=cancel-shipped cargo kani -p order-impl   # 間違いを 1 つだけ
```

各 `proof_X` は、任意の状態と引数で、次の 3 つを調べます。

- 実装が受け入れる ⇔ 仕様のガード（`guard_X`）が真
- 受け入れたなら、結果の状態が仕様の 1 回の遷移（`step_X`: 効果とフレーム）に合い、`invariant` も保たれる
- 拒んだなら、状態は変わらない

「任意の状態」には、仕様の `invariant` と `representable` を前提（`kani::assume`）に入れます。到達できない状態からの偽の反例を避けるためです。実装が `invariant` を保つことは、受け入れたあとで `assert` します。

間違いは、見つかり方が `trace` と違います。`trace` は、ログに出てきたずれを見つけます。Kani は、決めたスコープの**全部の状態**で調べるので、ログに出てこなかったずれも見つけます。7 つの間違いの結果は、次のとおりです。

| 間違い（`shop::Bug`） | 破れたハーネス | 破れた検査 |
|---|---|---|
| `ship-unpaid`（未払いの注文を出荷できる） | `proof_ship` | 成功 ⇔ ガード |
| `pay-cancelled`（キャンセル済みの注文を支払える） | `proof_pay` | 成功 ⇔ ガード |
| `cancel-shipped`（出荷済みの注文をキャンセルできる） | `proof_cancel` | 成功 ⇔ ガード |
| `strict-cancel`（支払い済みの注文のキャンセルを拒む） | `proof_cancel` | 成功 ⇔ ガード（厳しすぎる） |
| `refund-rewrites-status`（返金で status を書き換える） | `proof_refund` | 成功したのに 1 回の遷移と違う（フレーム） |
| `cancel-touches-next`（次の注文もキャンセルする） | `proof_cancel` | 成功したのに 1 回の遷移と違う（フレーム） |
| `double-refund`（返金を何度でもできる） | `proof_refund` | 成功 ⇔ ガード |

正しい実装は、4 つのハーネスがすべて通ります。手元の環境（4 コア・16 GB）では、ハーネス 1 つが約 1〜2 分、全部で正しい実装が約 3.5 分、間違い 1 つが約 2〜4 分でした。`trace`・`testgen` が見つける 7 つと同じ間違いを、見つけたログに頼らず、スコープの全部の状態で見つけています。

結果は、「注文 2 件・品物 1 個・unwind 4 まで」というスコープつきです。注文を 3 件にすると、CBMC がメモリを使い切りました（手元の 16 GB の環境）。このスコープの外で破れる間違いは、見つけません。スコープは、生成したファイルの先頭に書いてあります。

つまずきやすい所です。

- 生成したファイルの `#[cfg(kani)]` が、「未知の cfg」と警告されます。Cargo.toml に `[lints.rust] unexpected_cfgs = { level = "warn", check-cfg = ['cfg(kani)'] }` を足します
- 検証が遅いときは、記号的な値を減らします。例では、品物（`items`）の組み合わせまで任意にすると、可変長の `Vec` が記号的になって遅くなったので、`representable` で「全部の品物を持つ注文」だけにしました。操作が品物に触れないので、調べたいこと（ガード・効果・フレーム）には効きません
- 仕様が許す状態が、実装の型で表せないとき（例: 仕様の `refunded` は自分以外の注文も指せるが、実装は `bool`）は、`representable` で外します。外した状態は調べません。仕様に `invariant` で「自分自身だけを指す」と書くほうが、仕様として正確です

生成した述語は、Kani なしの普通の Rust としても動きます。`cargo test -p order-impl --test export_diff` は、同じ `check_X` を小さな状態の全部で回します。正しい実装が通ることと、間違いが 7 つとも見つかることを調べます。述語の判定が `trace` の判定と一致することも、ランダムな実行（正しい実装と間違えた 7 版）で調べます。

### TypeScript: 実行できる仕様と、仕様ベースのテスト

生成した `order.model.ts` は、依存のない TypeScript です（Node の型の剥がしでそのまま動きます）。

```sh
cd examples/order-impl-ts
node model-check.ts                     # 依存なし: 正しい実装は通り、間違えた 5 版はどれも見つかる
npm install && node mbt.ts --bug cancel-shipped   # fast-check（縮小つき）
```

操作は、`allOps()` の全部から選びます。**ガードが偽の操作（拒むべき操作）も選びます**。拒むべき操作を生成しないテストは、「拒むべき操作を受け入れてしまう」間違い（`ship-unpaid` など）を見つけにくいからです。最小の反例は、`cancel-shipped` なら `pay → ship → cancel` の 3 操作になります。

書き出した TypeScript は、実行時の監視にも使えます。過去の演算子（`before`・`once`・`historically`・`since`・`triggered`）だけの `assert` は、`Monitor` に入ります。状態を 1 つずつ渡して（`step`）、破れた性質の名前を返します。未来の演算子（`eventually` など）の `assert` は、監視できないので書き出されません（警告 E1103）。

```ts
import { Monitor } from "./library.model.ts";
const mon = new Monitor();
for (const state of states) {
  const violated = mon.step(state);      // 例: ["assert LostWasOnLoan"]
  if (violated.length > 0) console.error(violated);
}
```

`check_log(log)` は、`uso800 trace` のログを書き出したコードで調べます。判定は `trace` と同じで、差分テスト `scripts/export-ts-test.mjs` がそれを確かめています。

### 限界

- Kani は、決めたスコープ（原子の数と unwind）の中だけです。TypeScript はテストで、証明ではありません
- 書き出したコードは、仕様の意味を、評価器とは別にもう 1 つ持ちます（意味の二重化）。ずれは、差分テスト（`scripts/export-ts-test.mjs`・`examples/order-impl/tests/export_diff.rs`）で防ぎます。どちらも `sh scripts/check-all.sh` に入っています
- 書き出せる仕様は `order.uso` と同じ種類です（`enum`・根の sig・sig か enum を指すフィールド・引数が 1 つの原子の `action`）。推移閉包・整数・継承などは E1101 で断ります
- 活性（`eventually`）は、Kani でも監視器でも調べません

つまり、Kani は決めたスコープの全部の入力を、TypeScript は拒むべき操作を含む任意の操作の列を調べます。どちらも、ログに出てこなかったずれを見つけるための道具です。見つからなかったときの意味は、上のスコープの限りでの保証です。

## 16. 実物の事実を `--inst-from` で渡すときの、つまずきやすい所（Round 109）

実物のソフトウェアの設定・規則・依存を事実にして調べるときの、つまずきやすい所と型は、[実物のソフトウェアを検査する手引き](real-software-howto.md)にまとめました（4 章がつまずきやすい所、3 章が整数の換算）。
