# 設計を調べる手引き（導出型の詳細化と、層・依存の規則）

要件（仕様）と実装の間には、「設計」の段があります。設計の誤りは、実装を書く前に見つけるほど安く直せます。この手引きは、**いまの uso800 の文法のまま**（新しい構文なしで）設計を調べる 2 つの書き方を、動く見本で説明します。

| 章 | 調べること | 見本 |
|---|---|---|
| 1 章 | 設計（具象）が、仕様（抽象）の許す動きしかしないか（**詳細化**） | `examples/design/derived-refinement.uso` |
| 2 章 | 層・依存・機密の流れの規則が、互いに矛盾せず、言えるはずのことを言えているか | `examples/design/layers.uso` |
| 5 章 | 1 つの決まりの 2 通りの読み方（文書の意図と、実装に近い読み方）の関係（同値・強い・弱い・比べられない）と、違いの例 | `examples/design/two-readings.uso` |

見本の `.uso` は、正しい版が「反例なし」になります。わざと壊した版では反例が出ます。この 2 つは `node scripts/examples-design-ui-test.mjs target/debug/uso800` で確かめています（4 章）。5 章の見本は `uso800 test` で確かめています。

この手引きの根拠は、[設計の草案（impl-design.md）の 2 章](../spec/impl-design.md)と[調査 18](../research/18-design-verification.md)にあります。草案の [案] はまだ決まっていないことです。この手引きに書いたのは、いまの文法で動くことだけです。

## 1. 導出型の詳細化

### 1.1 何を調べるのか

仕様（抽象）は「注文は、支払い → 出荷、またはキャンセル」と言います。設計（具象）は、支払いを「承認 → 確定」の 2 段に分けたとします。設計が細かくなっても、**仕様が禁じる動きをしていない**ことを確かめたくなります。この問いを**詳細化**（refinement）と呼びます。

```mermaid
flowchart LR
  subgraph 具象["具象（設計）: cs の値を持つ"]
    CU["CUnpaid"] -- auth --> CA["CAuthorized"] -- capture --> CC["CCaptured"] -- ship --> CS["CShipped"]
    CA -- void --> CV["CVoided"]
    CU -- cancel --> CX["CCancelled"]
  end
  subgraph 抽象["抽象（仕様）: abs[cs] で導く"]
    AU["AUnpaid"] --> AP["APaid"] --> AS["AShipped"]
    AU --> AC["ACancelled"]
    AP --> AC
  end
  CU -. abs .-> AU
  CA -. abs .-> AP
  CC -. abs .-> AP
  CS -. abs .-> AS
  CV -. abs .-> AC
  CX -. abs .-> AC
```

具象の 1 回の遷移は、抽象から見ると次のどちらかになっていなければなりません。

- **抽象の 1 回の遷移**（`auth` は抽象の `pay`、`ship` は抽象の `ship`）
- **何も起きない**（これを**スタッター**と呼びます。`capture` は、抽象ではずっと Paid のままです）

### 1.2 書き方: 具象だけを `var` に持つ

いまの文法で書くコツは、**状態を持つのは具象だけ**にして、抽象の状態は**写像の関数**で導くことです。

```uso
enum AStatus { AUnpaid, APaid, AShipped, ACancelled }
enum CStatus { CUnpaid, CAuthorized, CCaptured, CShipped, CCancelled, CVoided }

sig Order { var cs: one CStatus }          // var は具象だけ

// 抽象化関数 α: 具象の状態 → 抽象の状態
fun abs[s: CStatus]: AStatus {
  (s = CUnpaid => AUnpaid else
   s in CAuthorized + CCaptured => APaid else
   s = CShipped => AShipped else ACancelled)
}

// 抽象の遷移関係（order.uso の pay・ship・cancel と同じ内容）
pred aStep[x: AStatus, y: AStatus] {
  (x = AUnpaid and y = APaid) or (x = APaid and y = AShipped) or
  (x in AUnpaid + APaid and y = ACancelled)
}
pred aSim[x: AStatus, y: AStatus] { x = y or aStep[x, y] }   // スタッターを許す
```

具象の操作は、ふつうの `action` です（見本の全文は `examples/design/derived-refinement.uso`）。

```uso
fair action auth[o: Order]    { o.cs = CUnpaid     o.cs' = CAuthorized }
fair action capture[o: Order] { o.cs = CAuthorized o.cs' = CCaptured }
fair action ship[o: Order]    { o.cs = CCaptured   o.cs' = CShipped }
action void[o: Order]         { o.cs = CAuthorized o.cs' = CVoided }
action cancel[o: Order]       { o.cs = CUnpaid     o.cs' = CCancelled }
```

抽象の遷移関係を `pred` に書き直しているのは、`action` の本体から別の `action` の発生を呼べない（E0430）ためです。仕様（`order.uso`）を変えたときは、`aStep` も一緒に直してください。

### 1.3 何を調べるか（4 種類の性質）

詳細化の検査は、4 種類の性質に分けて書きます。見本には、どれも `assert` と `check` で入っています。

| 性質 | 問い | 見本の `assert` |
|---|---|---|
| 1 回の遷移の対応 | 具象のどの遷移も、抽象の 0 回か 1 回の遷移に写るか | `Simulation` |
| 操作ごとの対応 | 具象の操作が、意図した抽象の動きに写るか | `AuthIsAPay`・`CaptureStutters`・`ShipIsAShip`・`VoidIsACancel`・`CancelIsACancel` |
| 抽象の安全性 | 抽象で成り立つはずの性質が、具象でも成り立つか | `ShippedFinal` |
| 活性 | 抽象の「いつか」が、具象でも成り立つか（公平性つき） | `NoInfiniteStutter` |

**1 回の遷移の対応**は、状態の対の性質です。具象の次の状態の値は `o.cs'` と書けます。

```uso
assert Simulation {
  always all o: Order | aSim[abs[o.cs], abs[o.cs']]
}
```

**操作ごとの対応**は、**操作の発生**で書きます。たとえば `auth[o]` です（[用語集](../manual/glossary/04-temporal.md#操作の発生ship-を式に書く)・[grammar 21 章](../spec/grammar.md)）。発生は有界の `check` の表明に書けるので、ゴースト変数（検査のためだけの `var`）は要りません。

```uso
assert ShipIsAShip { always all o: Order | ship[o] implies (abs[o.cs] = APaid and abs[o.cs'] = AShipped) }
```

操作ごとの対応は、**`Simulation` だけでは見つからない写像のずれ**を見つけます。

たとえば写像を「`CCaptured` は `AShipped` に写す」と間違えたとします。このとき `Simulation` は通ります。`capture` が抽象の `ship` に見えて、`ship` がスタッターに見えるだけで、抽象の遷移関係には合うためです。しかし、「`capture` はスタッター」「`ship` は抽象の `ship`」という設計の意図は破れます。見本のテストはこの壊した版も確かめています。

**EN**（抽象で起こせる動きを、具象も起こせる）に近いものは、`run` で書きます。見本の最後の `run` は、注文が最後まで進める例を探します。「例なし」になれば、具象が厳しすぎて、抽象の動きを実現できていません。

```uso
run { some o: Order | eventually abs[o.cs] = AShipped } for 1 Order, 6 steps
```

### 1.4 結果の読み方

正しい版は、`check` がすべて「反例なし」になります。

```text
# check ShipIsAShip
反例なし（スコープ: AStatus 4, CStatus 6, Order 2, 8 steps）
  公平性を仮定: auth（弱い・引数の組ごと）、capture（弱い・引数の組ごと）、ship（弱い・引数の組ごと）
```

「反例なし」は、**2 個の注文・8 回の遷移まで**に反例がないという意味です。これは有界の検査です（1.6 節）。

設計に誤りを混ぜると、反例が出ます。たとえば `ship` のガードを `o.cs in CCaptured + CUnpaid` にゆるめた設計では、`Simulation` が次の反例を返します。

```text
# check Simulation
違反: Simulation
  スコープ: AStatus 4, CStatus 6, Order 2, 8 steps（有界の検査）
  公平性を仮定: auth（弱い・引数の組ごと）、capture（弱い・引数の組ごと）、ship（弱い・引数の組ごと）

  state 0  cs: O0=CUnpaid
  state 1  ship[o=O0]  [state 1 に戻り続ける]
           cs: O0 CUnpaid → CShipped

  state 0 で「all o: Order | aSim[abs[o.cs], abs[o.cs']]」が破れます
```

読み方は次のとおりです。具象の `ship[o=O0]` が `CUnpaid → CShipped` と動きました。写すと抽象では `AUnpaid → AShipped` で、`aStep` にありません。つまり**設計が、支払い前の出荷という、仕様が禁じる動きを許しています**。直すのは設計のほうです（ガードを `CCaptured` に戻す）。

### 1.5 スタッターと公平性

抽象にとってスタッターの操作（`capture`）があると、**進みは具象の公平性に頼ります**。

公平性がないと、`CAuthorized` のまま何も起きない輪が許されます。すると、抽象の「支払い済みは、いつか出荷かキャンセルになる」（`NoInfiniteStutter`）が破れます。見本は `auth`・`capture`・`ship` に `fair` を付けて、これを成り立たせています。`capture` の `fair` を外すと、こうなります。

```text
# check NoInfiniteStutter
違反: NoInfiniteStutter
  スコープ: AStatus 4, CStatus 6, Order 1, 8 steps（有界の検査）
  公平性を仮定: auth（弱い・引数の組ごと）、ship（弱い・引数の組ごと）

  state 0  cs: O0=CUnpaid
  state 1  auth[o=O0]  [state 1 に戻り続ける]
           cs: O0 CUnpaid → CAuthorized

  o = O0 のとき state 1 で「(abs[o.cs] = APaid implies eventually abs[o.cs] != APaid)」が破れます
```

`fair` は「ずっと起こせる操作は、いつか起きる」という**仮定**です（[公平性](../manual/glossary/04-temporal.md#公平性fairness)）。仮定を置いたことは、結果に「公平性を仮定: …」と出ます。実際のシステムで、この仮定が成り立つ（スケジューラが `capture` を放置しない）ことを、設計の側で保証してください。

### 1.6 有界でしか調べられないこと

- **有界の検査**です。`2 Order, 8 steps` の外に反例があっても、見つかりません。スコープを広げて確かめてください
- 1 回の遷移の対応は `'`（次の状態）を含むので、`unbounded steps` では調べられません（E0390）。`check inductive` も、現在の状態だけの式しか受け付けません（E0420）。操作の発生も、無界の検査には書けません（E0390）。無界にしたい性質は、`'` も発生も含まない形（状態の不変条件）に書き直します
- **抽象化関数が正しいこと**は、機械では確かめられません。見つかるのは、写し方と設計のずれだけです。1.3 の「操作ごとの対応」で、設計の意図を表明にしておくと、写像の書き間違いも見つかりやすくなります
- 抽象の遷移関係（`aStep`）は、抽象の仕様と**手で同期**します。`order.uso` が変わったら直してください

### 1.7 `refines` で書く

抽象の仕様を別のファイルのまま取り込み、責務の名前つきの反例を受け取る書き方（`refines`）は、別の手引きにあります。→ [docs/guide/refines-howto.md](refines-howto.md)

この章の書き方（導出型）は、`refines` が入る前でも、後でも使えます。`refines` が使えない所（関係の写像、無界の検査の前）では、こちらで調べます。

## 2. 層と依存の規則

### 2.1 何を調べるのか

「UI の層は、ドメインの層を呼べるが、逆はだめ」「循環した依存はだめ」「機密を持つ部品に、外へ公開する部品から届いてはいけない」のような**設計の規則**は、関係と推移閉包で短く書けます。uso800 で調べるのは次の 2 つです。

1. **規則どうしが矛盾せず、空でもないか**を調べます（規則そのものの嘘）。`run` で例を出して確かめます
2. **規則から言えるはずのことが、本当に言えているか**を調べます。`check` で反例を探します

実際のコードの依存グラフを規則に照合する用途には、ArchUnit などの専用の道具のほうが向いています。uso800 の強みは、**規則を書いた設計の段階で、規則の矛盾・抜けを見つける**ことです。

### 2.2 書き方

見本（`examples/design/layers.uso`）の主な部分です。

```uso
enum Layer { Ui, App, Domain, Infra }

sig Data {}
sig Secret extends Data {}             // 機密のデータ

abstract sig Module {
  layer: one Layer,
  calls: set Module,                   // この部品が呼ぶ部品（依存）
  stores: set Data,                    // この部品が持つデータ
}
sig Gateway extends Module {}          // 外に公開する部品
sig Service extends Module {}

pred mayCall[from: Layer, to: Layer] {   // 上の層だけが下の層を呼べる
  from = to or from = Ui or (from = App and to in Domain + Infra) or (from = Domain and to = Infra)
}

invariant NoUpwardCall { all m: Module, n: m.calls | mayCall[m.layer, n.layer] }   // 層の違反の禁止
invariant Acyclic      { no m: Module | m in m >> ^calls }                        // 循環依存の禁止
invariant NoLeak       { no (Gateway >> *calls).stores & Secret }                  // 機密の流れ
```

- 推移閉包は `m >> ^calls`（1 回以上たどる）と `m >> *calls`（0 回以上たどる）と書きます（`m.^calls` とは書けません）
- 規則は `invariant` に置きます（Alloy の `fact` は使えません。E0501）

### 2.3 規則から言えるはずのことを調べる

規則を書いたら、「この規則なら、次のことが言えるはずだ」という表明を `check` します。

```uso
assert NoCrossLayerCycle              { no m: Module | some n: m >> ^calls | n.layer != m.layer and m in n >> ^calls }
assert GatewayCannotCallSecretHolder  { all g: Gateway, m: g.calls | no m.stores & Secret }
assert InfraCallsInfraOnly            { all m: Module | m.layer = Infra implies m.calls.layer in Infra }
```

正しい版は、どれも「反例なし」です。規則を 1 つ外すと、その規則に頼っていた表明に反例が出ます。たとえば機密の流れの規則（`NoLeak`）を外すと、公開する部品が、機密を持つ部品を呼べてしまいます。

```text
# check GatewayCannotCallSecretHolder
違反: GatewayCannotCallSecretHolder
  スコープ: Layer 4, Data 5, Module 5（有界の検査）

  原子:
    Layer    Ui App Domain Infra
    Data     D0
    Secret   S0 S1 S2
    Gateway  G0 G1
  関係:
    layer   G0 -> Domain, G1 -> Domain
    calls   G1 -> G0
    stores  G0 -> D0, G0 -> S2

  g = G1、m = G0 のとき GatewayCannotCallSecretHolder が成り立ちません
```

読み方は、「`G1` が `G0` を呼び、`G0` は機密 `S2` を持つ。この設計の規則では、これを止められない」です。規則に穴があったので、規則を直す（または、この表明が要らないと判断する）段階です。

同じように、層の規則（`NoUpwardCall`）を外すと `InfraCallsInfraOnly` に反例が出ます。`NoCrossLayerCycle` は `NoUpwardCall` と `Acyclic` のどちらからも言えるので、片方を外しても破れません。これも、規則どうしの重なりが分かる情報です。

### 2.4 規則が空でないこと・矛盾しないこと

規則が強すぎて、実際には何も許さない設計になっていないかを、`run` で確かめます。

```uso
// 4 つの層をまたぐ依存の鎖と、機密を持つ部品がある例
run Deep {
  some disj a, b, c, d: Module |
    a.layer = Ui and b.layer = App and c.layer = Domain and d.layer = Infra and
    b in a.calls and c in b.calls and d in c.calls and
    some d.stores & Secret
} for 5
```

```text
# run Deep
例あり
  スコープ: Layer 4, Data 5, Module 5（有界の検査）
  …
  例の値: a = Service4、b = Service3、c = Service2、d = Service1
```

「例なし」になる `run` は、規則どうしが矛盾している、または意図した使い方を許していない印です。逆に、**「例なし」が正しい `run`** も書けます。見本の `GatewayReachesSecret`（公開する部品から機密に届く例）は、`NoLeak` があるので「例なし」になります。`NoLeak` を外すと「例あり」に変わります。

### 2.5 限界

- 有界の検査です。部品の数（スコープ）の外の反例は、見つかりません
- 実際のコードの依存グラフは、JSON で渡せます（2.6）。仕様を書き換えずに、規則と事実を別のファイルに置けます
- 規則そのものが要件を言い表しているかは、機械では確かめられません

### 2.6 実際の依存グラフを JSON で渡す（`--inst-from`）

規則（`.uso`）と事実（実際の import の一覧）は、別のファイルに置けます。事実は、抽出するスクリプトが JSON に書き出します。`inst` の文字を組み立てたり、`.uso` に連結したりする必要はありません。

```json
{
  "sigs":   { "Module": ["page", "usecase", "model", "store"] },
  "fields": {
    "layer":   [["page", "@Ui"], ["usecase", "@App"], ["model", "@Domain"], ["store", "@Infra"]],
    "imports": [["page", "usecase"], ["usecase", "model"], ["model", "store"], ["store", "usecase"]]
  }
}
```

規則は、見本（`examples/design/deps.uso`）に書いてあります。層の規則（`LayerRule`）と循環のなさ（`Acyclic`）です。上の JSON は、`store`（Infra）が `usecase`（App）を import して、循環ができている版です。

```text
$ uso800 check examples/design/deps.uso --inst-from examples/design/deps-bad.json --plain
# check LayerRule
違反: LayerRule
  スコープ: Layer 4, Module 4, inst inst_from_json（有界の検査）
  inst inst_from_json: page=M0, usecase=M1, model=M2, store=M3
……
  m = M3、n = M1 のとき LayerRule が成り立ちません
……
```

正しい版（`deps-good.json`）では、どちらも「反例なし」です。JSON の名前（`page` など）は、結果の `inst inst_from_json:` の行で、原子（`M0` など）と対応します。

- `"@Ui"` のように `@` を付けると、`enum` の値や `one sig` の名前（`Ui`）を指します。付けない名前は、その JSON の中だけで通じる原子の名前です（英数字と `_`）
- 値が配列なら「ちょうどこれ」です。上界・下界だけを決めるときは `{ "ni": […], "in": […] }` と書きます
- `inst` を自分で書いたコマンドには付きません。付くのは、`inst` のない `check`・`run` です
- 規則の述語（ここでは `mayImport`）は、定義域のすべての組で正しいかを見られます。`uso800 eval examples/design/deps.uso --table mayImport` で表にします

形は [3.13.1](../manual/03-language.md#3131-外のデータから読む--inst-from) と、草案の [20.10](../spec/grammar.md#2010-外のデータから読む--inst-fromround-31) にあります。

## 3. 要件との組み合わせ

設計の規則も、要件ファイル（`X.requirements.md`）の表の `REQ-ID` から、検査の名前（`assert`・`run`）にたどれるようにします。そうすると、変更のときに追えます（[要件から始める使い方](requirements-howto.md)）。設計の列を足す機能は、まだありません（[案 r28-008]）。

## 4. 見本の確かめ方

見本は、正しい版と壊した版のどちらも自動で確かめています。

```sh
node scripts/examples-design-ui-test.mjs target/debug/uso800
```

壊した版は、見本の文字列を置き換えて作っています（ゆるいガード・公平性の欠け・意図とずれた写像・規則の削除）。見本を変えたら、このスクリプトも回してください。`sh scripts/check-all.sh` に入っています。

UI の画面遷移を調べる手引きは、[UI を調べる手引き](ui-verification.md)にあります。

## 5. 1 つの決まりの 2 通りの読み方を比べる

決まりの文は、読み方が分かれることがあります。たとえば「出荷された注文には、品物がある」は、出荷済み（`Shipped`）だけを見る読み方と、支払い済み（`Paid`）以降も見る読み方があります。実際のソフトウェアを調べた事例（社内のプラグインの一覧 の kanna）では、決まりごとに「文書の意図」（`QA04Doc`）と「実装に近い読み方」（`QA04`）の 2 つの述語を持ち、**2 つの関係**と**違いの例**を調べました。これは新しい構文なしで、性質の関係のテスト（[grammar 19 章](../spec/grammar.md)）で書けます。見本は `examples/design/two-readings.uso` です。

```uso
pred Doc  { all o: Order | o.status = Shipped implies some o.items }
pred Impl { all o: Order | o.status in Paid + Shipped implies some o.items }

assert ImplIsStrongerOrEqual: Impl is sufficient for Doc for 3   // Impl ならば Doc
test expect {
  docDoesNotImplyImpl: { Doc and not Impl } for 3 is sat          // Doc だけが成り立つ例（違いの例）
  implDoesImplyDoc:    { Impl and not Doc } for 3 is unsat        // Impl だけが成り立つ例はない
}
```

2 つの向き（`P` ならば `Q`、`Q` ならば `P`）を調べると、関係が決まります。分け方は、`diff_spec` の分類の言葉（`same_in_scope`・`stronger`・`weaker`・`incomparable`）と同じです。

| `P` ならば `Q` | `Q` ならば `P` | `P` と `Q` の関係 | 違いの例 |
|---|---|---|---|
| 成り立つ | 成り立つ | 同じ（スコープの中で。`same_in_scope`） | なし |
| 成り立つ | 反例あり | `P` が強い（`stronger`） | 反例は `Q` だけが成り立つ例 |
| 反例あり | 成り立つ | `P` が弱い（`weaker`） | 反例は `P` だけが成り立つ例 |
| 反例あり | 反例あり | 比べられない（`incomparable`） | 2 つの反例が、それぞれの向きの違いの例 |

向きごとの書き方は 2 通りあります。

- **関係のテスト**（`assert P is sufficient for Q`）: 成り立たなければ、`test` の結果が反例（`P` を満たすのに `Q` を満たさないインスタンス）を返します。上の見本で向きを逆にすると（`assert DocIsStrongerOrEqual: Doc is sufficient for Impl for 3`）、次のように `Paid` で品物のない注文が出ます。これが、違いの例です
- **`test expect`**（`{ P and not Q } … is sat`）: 「違いの例がある」「ない」を、決まった答えとして固定します。あとで述語を変えて関係が変わったとき（たとえば `Impl` を弱めて `Doc` と比べられなくなったとき）に、テストが落ちて気づけます

```text
FAIL  DocIsStrongerOrEqual: Doc is sufficient for Impl  [counterexample] 反例: `Doc` を満たすのに `Impl` を満たさないインスタンスがあります（十分条件ではありません）
        関係:
          status  O0 -> Paid
          items   （空）
```

注意は 2 つです。

- 述語に引数があるときは、`all o: Order | Doc[o]` のように量化して書きます（19.1）
- 「同じ」「強い」は**スコープの中での**結果です。`for 3` の外に違いの例があっても見つかりません。数を増やして確かめてください。違いの例が見つかったときは、そのスコープより小さいスコープでも反例になります
