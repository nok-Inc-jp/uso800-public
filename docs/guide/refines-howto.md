# refines で書く設計の詳細化

この手引きは、設計を `refines` で書いて、仕様に対して正しいかを調べる方法を、手を動かす順に説明します。題材は、注文の状態遷移です。できあがりは、設計の `examples/design/order-2phase.uso` と、仕様の `examples/design/order.uso` にあります。仕様は `examples/order.uso` と同じものです。

決まりの細かいところは、仕様書の [3.12.4](../manual/03-language.md#3124-refines設計の詳細化)と、[草案の 24 章](../spec/grammar.md#24-設計の詳細化refinescheck-refinementround-29)にあります。この手引きでは、使い方だけを扱います。

## 1. 何を確かめるのか

仕様（抽象）は、大まかに「何が起きてよいか」を書きます。設計（具象）は、それを細かく分けて書きます。確かめたいのは、**設計の動きが、仕様の許す動きに収まっているか**です。これを詳細化と呼びます。

題材の仕様 `order.uso` では、注文の状態は `Unpaid → Paid → Shipped` の順に進み、`Unpaid` か `Paid` なら `Cancelled` にできます。設計では、支払いを 2 段に分けます。

```mermaid
flowchart LR
  subgraph 抽象["仕様（order.uso）"]
    U["Unpaid"] -- pay --> P["Paid"]
    P -- ship --> S["Shipped"]
    U -- cancel --> C["Cancelled"]
    P -- cancel --> C
  end
  subgraph 具象["設計（order-2phase.uso）"]
    CU["CUnpaid"] -- "auth<br/>（承認）" --> CA["CAuthorized"]
    CA -- "capture<br/>（確定）" --> CC["CCaptured"]
    CC -- ship --> CS["CShipped"]
    CU -- cancel --> CX["CCancelled"]
    CA -- "void<br/>（承認の取り消し）" --> CV["CVoided"]
  end
```

承認（`auth`）で、仕様の「支払い済み」になります。確定（`capture`）は、仕様から見ると何も起きません。

## 2. 書き方

設計の `.uso` に、状態と操作を書きます。仕様の `var` フィールド（`Order.status`・`Order.refunded`）を持たず、設計だけの状態（`cs`・`cref`）を持ちます。

```uso
enum CStatus { CUnpaid, CAuthorized, CCaptured, CShipped, CCancelled, CVoided }

sig Item {}
sig Order {
  items: some Item,
  var cs: one CStatus,
  var cref: lone Order,
}
```

仕様と同じ名前の sig（`Order`・`Item`）は、仕様と設計で同じ原子の集まりとして重なります。`items` のように、設計にも同じ名前のフィールドがあれば、仕様のものとして使われます。

次に `refines` を書きます。

```uso
refines "order.uso" as A {
  map Order.status[o]   = absStatus[o.cs]
  map Order.refunded[o] = o.cref
  action auth[o]    simulates A.pay[o]
  action capture[o] stutters
  action ship[o]    simulates A.ship[o]
  action void[o]    simulates A.cancel[o]
  action cancel[o]  simulates A.cancel[o]
  action refund[o]  simulates A.refund[o]
}
```

- `refines "order.uso" as A`: 仕様のファイルと、別名 `A` です。仕様の名前のうち、設計にない `enum`・値・述語は、`A/Status`・`A/Paid` のように、別名を付けて呼びます
- `map Order.status[o] = …`: 仕様の `var` フィールドを、設計の式で決めます。**仕様の `var` フィールドのすべてに要ります**。`o` は持ち主の注文です
- `action … simulates A.pay[o]`: 設計の操作が、仕様のどの操作に当たるかです。引数は、設計の名前で書きます
- `action … stutters`: 仕様から見ると何も起きない操作です
- **設計のすべての操作に**、`simulates` か `stutters` が要ります。書き忘れると、`E0442` です

`map` で使う関数 `absStatus` は、設計の状態から、仕様の状態を決めます。

```uso
fun absStatus[s: CStatus]: A/Status {
  (s = CUnpaid => A/Unpaid else
   s in CAuthorized + CCaptured => A/Paid else
   s = CShipped => A/Shipped else A/Cancelled)
}
```

最後に、調べるスコープを書きます。

```uso
check refinement for 2 Order, 2 Item, 8 steps
```

## 3. 調べる

```sh
uso800 check examples/design/order-2phase.uso --plain
```

責務ごとに、結果が 1 つずつ出ます。見本は、どれも反例なしです。

```text
$ uso800 check examples/design/order-2phase.uso --plain
# check refinement INIT
反例なし（スコープ: CStatus 6, Item 2, Order 2, A/Status 4, 8 steps）
  矛盾の原因(must): init（examples/design/order-2phase.uso:35）、assert refine/INIT（examples/design/order-2phase.uso:17）

# check refinement INV Order.refunded
反例なし（スコープ: CStatus 6, Item 2, Order 2, A/Status 4, 8 steps）
  矛盾の原因(must): assert refine/INV/Order.refunded（examples/design/order-2phase.uso:17）
  矛盾の原因(may): field Order.cref（examples/design/order-2phase.uso:14）

# check refinement INV Order.status
反例なし（スコープ: CStatus 6, Item 2, Order 2, A/Status 4, 8 steps）
  矛盾の原因(must): assert refine/INV/Order.status（examples/design/order-2phase.uso:17）
……

# check refinement EN
反例なし（スコープ: CStatus 6, Item 2, Order 2, A/Status 4, 8 steps）
  矛盾の原因(must): assert refine/EN（examples/design/order-2phase.uso:17）
  矛盾の原因(may): init（examples/design/order-2phase.uso:35）、遷移（action と stuttering）（examples/design/order-2phase.uso:37）
```

責務は 5 つです。

| 責務 | 見つけるもの |
|---|---|
| `INIT` | 初期状態が、仕様の初期状態に写らない |
| `INV` | 仕様の不変条件を破る状態に入る。`map` の値が、フィールドの型と多重度（`one` など）に合わない |
| `GRD` | 設計がゆるすぎる。仕様では許されない場面で、設計が操作を起こせる |
| `SIM` | 設計の操作の結果が、仕様の操作の効果と合わない。仕様が触れない値を変えてしまう |
| `EN` | 設計が厳しすぎる。仕様では進める場面で、設計は何もできない |

`--cmd 'refine/GRD/ship@A.ship'` のように、責務の名前で 1 つだけ選べます。名前は、`--json` の `command.name` や、`uso800 check` の見出しに出ます。

## 4. わざと壊してみる

### 4.1 設計がゆるすぎる（GRD）

出荷の条件を、未払いでも出荷できるように変えます。

```uso
action ship[o: Order] { o.cs in CUnpaid + CCaptured   o.cs' = CShipped }
```

```text
$ uso800 check order-2phase-bad.uso --cmd 'refine/GRD/ship@A.ship' --plain
# check refinement GRD ship → A/ship
違反: 詳細化の責務 GRD ship → A/ship
  スコープ: CStatus 6, Item 2, Order 2, A/Status 4, 8 steps（有界の検査）

  state 0  cs: O0=CUnpaid
           cref: （空）
  state 1  ship[o=O0]  [state 1 に戻り続ける]
           cs: O0 CUnpaid → CShipped

  state 0 から次の状態への具象の ship[o=O0] は、写した抽象の状態（Order.status: O0=A/Unpaid、Order.refunded: （空））で、抽象の A/ship のガードが成り立ちません（GRD: 具象がゆるすぎる。遷移の結果は Order.status: O0=A/Shipped、Order.refunded: （空））
  （order-2phase-bad.uso:17  refines "order.uso" as A {）
```

「仕様の `ship` のガード（支払い済み）が成り立たない」と、設計の操作と仕様の操作の対、写した前後の仕様の状態が出ます。JSON では、`refinement` に次の 5 つが入ります。`obligation`・`concrete_action`・`abstract_action`・`abstract_before`・`abstract_after` です。

### 4.2 効果が違う（SIM）

承認の取り消し（`void`）が、何も変えないようにします。仕様の `cancel` は、状態を `Cancelled` にします。

```uso
action void[o: Order] { o.cs = CAuthorized   o.cs' = CAuthorized }
```

`SIM void → A/cancel` が破れます。仕様の操作が触れない値を変える間違い（たとえば、出荷が `cref` も書き換える）も、`SIM` が見つけます。仕様の操作が触れないフィールドは、変わらないものとして比べられるからです。

### 4.3 設計が厳しすぎる（EN）

出荷の操作を、設計から消します。仕様では、支払い済みなら出荷できるので、確定済みの注文で、設計は何もできなくなります。`EN` が、その状態を見つけます。仕様の `ship` がどの設計の操作にも対応していないことは、警告 `E0445` でも知らされます。

## 5. つまずいたとき

| 出たもの | 原因と直し方 |
|---|---|
| `E0441` | 仕様の `var` フィールドに `map` がありません。`map シグ.フィールド[x] = 式` を足します |
| `E0442` | 設計の操作に `simulates`・`stutters` がありません。仕様に操作の名前がない・引数の数が違うときも出ます |
| `E0443` | `unbounded steps`・`minimize`・`check inductive` は付けられません。詳細化は有界の検査だけです |
| `E0444` | まだ扱えない形です（仕様の `var sig`、矢印の型のフィールドへの `map` など）。メッセージに理由があります |
| `E0603`（`uso800 lean`） | `refines` を使う仕様は、Lean に書き出せません |
| `INV` が `map` の値で破れる | `map` の式が、全部の場合を書き尽くしていません。`absStatus` の `else` を確かめます |

- `map` が仕様の意図に合っているかは、機械には分かりません。見つかるのは、写し方のずれだけです。`map` と `simulates` の対応は、人が読んで確かめます
- スコープ（`2 Order`・`8 steps`）の外の食い違いは、見つかりません。スコープを増やすと、時間がかかります
- 仕様の `assert` は使いません。仕様の性質が設計でも成り立つかは、仕様の `invariant` として書いておけば、`INV` が調べます

## 6. 次に読むもの

- 結果の `refinement` の形は、[5.2.9](../manual/05-results.md#529---next探索最小化の付録)
- 診断の一覧は、[5.6.5](../manual/05-results.md#565-e04xx-フレーム時相)
- 用語集の[詳細化](../manual/glossary/02-language.md#refinement)

まず見本の `examples/design/order-2phase.uso` を `uso800 check` で回し、「反例なし」を確かめてください。次に見本の設計を 1 か所壊して、上の表のどの種類の反例が出るかを見ると、読み方が身につきます。
