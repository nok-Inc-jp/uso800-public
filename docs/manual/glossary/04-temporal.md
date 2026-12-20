# 用語集 4: 時間と振る舞いの用語

時間とともに変わるもの（注文の状態・ロック・セッションなど）を調べるときに出てくる言葉です。「状態」「操作」「トレース」から始めて、「いつか必ず起こる」を調べるための言葉（ラッソ・公平性）へ進みます。

例の多くは `examples/order.uso`（注文の状態遷移）を使います。

[用語集の目次へ戻る](README.md)

---

<a id="state"></a>

## 状態（state）と `var`

> **一言で**: 状態は、ある瞬間の値（どの原子があり、各関係にどの組が入っているか）の「スナップショット」です。時間で変わる値には、`var` を付けて書きます。

**たとえ**: 将棋の盤面です。1手指すたびに盤面（状態）が変わりますが、駒の種類や盤の大きさは変わりません。変わるもの（駒の位置）と、変わらないもの（ルール）を分けて考えます。

```mermaid
flowchart LR
  subgraph fixed["変わらないもの（var なし）"]
    items["items<br/>注文に入っている商品"]
  end
  subgraph s0["状態 0"]
    a0["status: O0 = Unpaid"]
  end
  subgraph s1["状態 1"]
    a1["status: O0 = Paid"]
  end
  a0 -- "次の状態" --> a1
  fixed -.- s0
  fixed -.- s1
```

**uso800 では**: フィールドの前に `var` を付けると、その値は状態ごとに変わります。付けないフィールドは、どの状態でも同じです。

```uso
enum Status { Unpaid, Paid, Shipped, Cancelled }
sig Item {}

sig Order {
  items: some Item,            // var がないので、ずっと同じ
  var status: one Status,      // 状態ごとに変わる
}

var sig Session {}             // 「あるかないか」そのものが変わる sig
```

- `var` が付いたフィールドは、状態ごとに別の値を持てます。
- `var sig` は、原子そのものが現れたり消えたりします。
- `o.status'`（`'` は「ダッシュ」と読みます）は、**次の状態**での `o.status` の値です。`'` を付けないと今の状態の値です。
- `init { … }` で書いた条件は、最初の状態（state 0）にだけ効きます。

反例や例の中では、状態ごとに `var` の値が並びます。

```text
$ uso800 run examples/order.uso --plain
……
  static   items: O0=I0  O0=I1
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
```

`var sig` では、原子が出てきたことが `+` で示されます（`Session` に `S0` が現れた例で、フレームの規則の警告 E0410 も出ますが省きました）。

```uso
var sig Session {}
init { no Session }
action open[] { no Session  some Session' }
action close[] { some Session  no Session' }
run { eventually some Session } for 2, 3 steps
```

```text
$ uso800 run session.uso --plain
……
  state 0  Session: （空）
  state 1  open[]  [このあと state 0 に戻る]
           Session: +S0
```

**気をつけること**: `var` を付けていないフィールドは、状態が進んでも**変わりません**。「あとで書き換えたい」値には `var` を付けるのを忘れないでください。`all`・`some` が数え上げる原子の集合（`var sig` なら、その状態にいる原子だけ）も、状態ごとに変わります。

**詳しくは**: [文法 3.3 可変な値](../../spec/grammar.md#33-可変な値時相)、[文法 10 章 時相の扱い](../../spec/grammar.md#10-時相の扱いround-7-の実装)、[init](02-language.md#fact)、[操作](#action)

---

<a id="action"></a>

## 操作（action）

> **一言で**: 「次の状態へ進める 1 回のできごと」を書いたものです。「前の状態の条件（ガード）」と「次の状態の姿」でできています。

**たとえ**: ゲームの「1手」です。「兵は前に 1 マス進める」というルールは、「いまそこに兵がいて、前が空いている（ガード）」ときだけ使え、使うと「兵が 1 マス前に出た盤面（次の状態）」になります。

```mermaid
flowchart LR
  before["今の状態<br/>status = Paid"]
  guard{"ガード<br/>o.status = Paid<br/>が成り立つ？"}
  after["次の状態<br/>status = Shipped"]
  no["この操作は<br/>いま使えない"]
  before --> guard
  guard -- "はい" --> after
  guard -- "いいえ" --> no
```

**uso800 では**: `action 名前[引数] { … }` と書きます。本体には、今の状態を見る条件（ガード）と、`'` を付けた次の状態の条件を並べます。

```uso
action pay[o: Order] {
  o.status = Unpaid          // ガード: 今の状態の条件
  o.status' = Paid           // 次の状態
}

action ship[o: Order] {
  o.status = Paid
  o.status' = Shipped
}
```

- 仕様の動きは、「宣言したどれか 1 つの操作を、どれかの引数で実行する」か、「何も起きない（[stuttering](#stutter)）」のどちらかです。
- 引数（上の `o`）は、「どの注文に対して」を表します。調べるときは、「どれかの引数で実行する」ものとして探します。
- 本体に `'` や時相の演算子を含まない条件が、**ガード**です。`check deadlock` や[公平性](#fairness)は、このガードで「実行できる」を決めます。

反例の中では、各状態に「どの操作が、どの引数で起きたか」が出ます。

```text
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
  state 2  ship[o=O0]
           status: O0 Paid → Shipped
```

**気をつけること**: 操作が 1 つもない仕様では、状態の変わり方は自由になります（どんな値にも変われます）。振る舞いを調べたいときは、操作を書いてください。

**詳しくは**: [文法 3.6 操作](../../spec/grammar.md#36-操作action)、[フレームの規則](#frame)、[デッドロック](03-checking.md#deadlock)

---

<a id="frame"></a>

## フレームの規則（触れなかった値は変わらない）

> **一言で**: 操作の本体で触れなかった `var` の値は、自動で「変わらない」ことにする決まりです。

**たとえ**: 部屋の模様替えで「ソファだけ動かす」と決めたら、本棚やテレビは**そのまま**です。動かさないものを 1 つずつ「そのまま」と書かなくてよいようにします。

```mermaid
flowchart LR
  subgraph b["今の状態"]
    b1["status<br/>O0 = Cancelled"]
    b2["refunded<br/>（空）"]
  end
  subgraph a["次の状態"]
    a1["status<br/>O0 = Cancelled"]
    a2["refunded<br/>O0 → O0"]
  end
  b1 -- "触れていない<br/>だから同じ" --> a1
  b2 -- "refund[O0] が<br/>書き換える" --> a2
```

**uso800 では**: 次のとおりです。

1. 操作の引数 `o` について、本体に `o.f'` が出てきたら、`f` のうち **`o` の行だけ**が変わってよく、ほかの行は変わりません。たとえば `o.status' = Paid` で変わるのは、注文 `o` の `status` だけです。ほかの注文の `status` は、そのままです。
2. 本体に `f'` が一度も出てこなければ、`f` はまるごと変わりません。

```uso
action refund[o: Order] {
  o.status = Cancelled
  no o.refunded
  o.refunded' = o              // status には触れていない → 変わらない
}
```

実際の例でも、`refund` の行には `refunded` の変化だけが出て、`status` は Cancelled のままです。

```text
  state 1  cancel[o=O0]
           status: O0 Unpaid → Cancelled
  state 2  refund[o=O0]  [state 2 に戻り続ける]
           refunded: O0 （なし） → O0
```

**気をつけること**: `o.f'` の形（引数 `.` フィールド `'`）でない書き方をすると、自動の「変わらない」が効きません。たとえば `Gate.door' = …` のように、引数でない名前から `'` を付けると、次の警告が出ます。

```text
警告 [E0410] ……  操作「flip」: フィールド「door」の残りの部分が決まっていないかもしれません（`door'` が「引数.door'」の形でないため、自動で「変わらない」にならない）
```

警告が出たら、引数を使う書き方（`action flip[g: Gate] { g.door' = … }`）に直します。

**詳しくは**: [文法 3.6 操作](../../spec/grammar.md#36-操作action)、[文法 4.5 の補足（フレームの解析）](../../spec/grammar.md#45-優先順位高い順)

---

<a id="trace"></a>

## トレース（trace）

> **一言で**: 状態が移り変わっていく、1 本の流れの記録です。「状態 0、操作、状態 1、操作、状態 2……」と並びます。

**たとえ**: 動画のコマ送りです。1 コマが 1 つの状態で、コマとコマの間で何が起きたか（どの操作か）が書いてあります。

```mermaid
flowchart LR
  s0["state 0<br/>O0 = Unpaid"]
  s1["state 1<br/>O0 = Paid"]
  s2["state 2<br/>O0 = Shipped"]
  s0 -- "pay[o=O0]" --> s1 -- "ship[o=O0]" --> s2
```

**uso800 では**: [時相](#ltl)の `check` で反例が見つかったり、`run` で例が見つかったりすると、結果にトレースが出ます。

```text
$ uso800 run examples/order.uso --plain
# run
例あり
  スコープ: Status 4, Item 2, Order 2, 5 steps（有界の検査）

  static   items: O0=I0  O0=I1
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
  state 2  ship[o=O0]  [state 2 に戻り続ける]
           status: O0 Paid → Shipped

  例の値: o = O0
```

結果 JSON では `result.trace` に入ります。`states`（状態の並び）・`loop_to`（どこへ戻るか、次の[ラッソ](#lasso)を参照）・`loop_action`（戻るときの遷移）などです。

**気をつけること**: トレースは、仕様から作った「想像上の動き」です。本物のプログラムのログ（実装のログ）を調べる `uso800 trace` コマンドとは別のものです（あちらは[トレースの検査](07-conformance.md#trace-check)）。

**詳しくは**: [文法 10 章](../../spec/grammar.md#10-時相の扱いround-7-の実装)、[反例 JSON](../../spec/counterexample-json.md)、[反例](01-basics.md#counterexample)

---

<a id="lasso"></a>

## ラッソ（lasso）

> **一言で**: 「有限のトレース」と「最後にどの状態へ戻るか」の組です。無限に続くトレースを、有限の長さで表すしくみです。

**たとえ**: 投げ縄（ラッソ）の形です。縄の先は輪になっています。最初は一直線に進み、あるところから輪をぐるぐる回り続けます。

```mermaid
flowchart LR
  s0["state 0"] --> s1["state 1"] --> s2["state 2"] --> s3["state 3"]
  s3 -- "戻る<br/>（ここから先は<br/>輪を回り続ける）" --> s1
```

**uso800 では**: 時相の検査（`always`・`eventually` など）では、「どこまでも続く実行」を調べます。でも、コンピューターは無限を並べられません。そこで、次のように決めています。

- トレースは、N 個の状態を並べたものです。
- 最後の状態の次は、**どれか 1 つの状態へ戻る**ものとします。
- 戻ったあとは、輪の中をずっと繰り返します。

こうすると、有限の列で、無限に続くトレースを表せます。反例が見つかると、戻り先が `[…]` で示されます。たとえば、注文の「いつか必ず出荷される」という嘘（`EveryOrderShips`）の反例です。

```text
$ uso800 check examples/order.uso --cmd EveryOrderShips --plain
# check EveryOrderShips
違反: EveryOrderShips
  スコープ: Status 4, Item 1, Order 2, 6 steps（有界の検査）

  static   items: O0=I0
  state 0  status: O0=Unpaid  [state 0 に戻り続ける]
           refunded: （空）

  O0 は Shipped にならないまま、state 0 以降を繰り返します
  （examples/order.uso:46  all o: Order | eventually o.status = Shipped）
```

「state 0 に戻り続ける」は、「state 0 のまま、ずっと続く」という意味です。注文が Unpaid のまま、永遠に出荷されないトレースが、嘘の証拠です。

戻り方の表示は、戻り先で 2 通りに分かれます（遊び心ありの表示では言い回しが少し違います）。

| 表示（`--plain`） | 戻り先 | 意味 |
|---|---|---|
| `[state k に戻り続ける]` | 最後の状態そのもの（k が最後の番号） | 最後の状態が、自分自身へ戻り続ける。最後の状態のまま止まって見えるトレースです。何も変えない遷移（[stuttering](#stutter) か、値を変えない操作）が続きます |
| `[このあと state k に戻る]` | 最後より前の state k | 最後の状態のあと、state k へ戻り、そこから最後の状態までを繰り返します |

前の状態へ戻る例は、[公平性](#fairness)の節の扉の仕様で見られます（`flip` で state 0 へ戻ります）。

**気をつけること**: ラッソは「N 個の状態」の長さで数えます。戻り先は N 個のどこでもよいので、長さ N 以下のあらゆるラッソを表せます。反例が見つかると、短い長さから探し直して、いちばん短いものを出します。

**詳しくは**: [文法 10 章](../../spec/grammar.md#10-時相の扱いround-7-の実装)、[結果 JSON の `loop_to`](../../spec/counterexample-json.md)、[ステップ数](#steps)

---

<a id="steps"></a>

## ステップ数（`N steps`）

> **一言で**: トレースの**状態の数**の上限です。`check … for 6 steps` なら、状態を最大 6 個までのトレースを調べます。

**たとえ**: 「何コマまでの動画を見るか」を決めることです。コマを増やすほど長い話を調べられますが、そのぶん時間がかかります。

```mermaid
flowchart LR
  subgraph three["3 steps"]
    direction LR
    a0["state 0"] --> a1["state 1"] --> a2["state 2"]
  end
  a2 -. "最後の次は<br/>どこかへ戻る" .-> a1
```

**uso800 では**: コマンドのスコープに `N steps` と書きます。

```uso
check EveryOrderShips for 2 Order, 1 Item, 6 steps
run ShipThree { some o: Order | eventually o.status = Shipped } for 2 Order, 1 Item, 3 steps
```

- 書かなければ **10** です。上限は **256** です。
- 数えるのは**状態**の数です。`3 steps` なら state 0・1・2 の 3 つです（操作は 2 回）。

「支払って、出荷する」には、状態が 3 つ要ります。2 steps だと足りません。

```text
$ uso800 run … --cmd ShipTwo --plain
# run ShipTwo
例なし（スコープ: Status 4, Item 1, Order 2, 2 steps）
……

$ uso800 run … --cmd ShipThree --plain
# run ShipThree
例あり
  スコープ: Status 4, Item 1, Order 2, 3 steps（有界の検査）
……
```

**気をつけること**: 「例なし」「反例なし」は、**その長さまで**で見つからなかったという意味です。もっと長いトレースの嘘は、見つけていないかもしれません。長さの制限なしに調べたいときは、[再帰の直径](#recurrence-diameter)や[k-帰納法](03-checking.md#k-induction)を使います。結果の `bounds.steps` に、調べた長さが出ます。

**詳しくは**: [文法 3.7 表明とコマンド](../../spec/grammar.md#37-表明とコマンド)、[有界の検査](03-checking.md#bounded)

---

<a id="stutter"></a>

## stuttering（何も起きない遷移）

> **一言で**: 状態が何も変わらずに、時間だけが 1 つ進む遷移です。uso800 では、既定で許します。

**たとえ**: 「何も起きなかった 1 日」です。時間は過ぎますが、昨日と同じ今日です。こういう日があってはじめて、「ずっと何も起きない」というトレースが考えられます。

```mermaid
flowchart LR
  p["Paid"] -- "ship[o]<br/>（操作）" --> s["Shipped"]
  p -- "何も起きない<br/>（stuttering）" --> p
```

**uso800 では**: 遷移は、「どれかの操作を実行する」か「何も起きない」のどちらかです。stuttering を許すので、「ずっと何も起きない」トレースも調べられます。さきほどの `EveryOrderShips` の反例（Unpaid のまま、ずっと何も起きない）は、これを使っています。

stuttering を禁止するときは、`option stutter = off` と書きます。

```uso
option stutter = off
```

`examples/order.uso` に付けて `EveryOrderShips` を調べると、次のようになります。

```text
# check EveryOrderShips
反例なし（スコープ: Status 4, Item 1, Order 2, 6 steps）
  警告 [E0331] 前提（invariant など）だけで矛盾しています。この check は空振りです（どんな表明も通ってしまいます）。
  ……
```

操作を実行できなくなった注文は、行き止まりです。stuttering がないと、行き止まりでは時間を進められず、無限のトレースが 1 本もなくなります。そのため「どんな表明も通る」空振りの結果になります。

**気をつけること**: `option stutter = off` は、行き止まりのある仕様では、時相の検査を空振りにしてしまいます。「`eventually` が破れない」ことの確認は、既定（許す）のまま行ってください。許さないと、行き止まりのせいで見つかるはずの嘘が隠れます。

**詳しくは**: [文法 3.6 操作](../../spec/grammar.md#36-操作action)、[空振り](03-checking.md#vacuous)

---

<a id="ltl"></a>

## 時相論理と未来の演算子（`always`・`eventually`・`after`・`until`・`releases`・`;`）

> **一言で**: 「いつでも」「いつか」「次に」のように、**時間をまたいだ条件**を書くための演算子です。

**たとえ**: 「宿題は、いつ見ても終わっている」（`always`）、「宿題は、いつかは終わる」（`eventually`）、「明日は晴れる」（`after`）のような、時間を含む文です。

```mermaid
flowchart LR
  s0["今"] --> s1["次"] --> s2["その次"] --> s3["……"]
  s0 -. "always F: ここから先の<br/>すべてで F" .-> s3
  s0 -. "eventually F: ここから先の<br/>どこかで F" .-> s2
  s0 -. "after F: 次で F" .-> s1
```

**uso800 では**: 次の演算子が使えます。`F`・`G` は、真か偽になる式です。

| 書き方 | 意味 |
|---|---|
| `always F` | 今からあとのすべての状態で `F` |
| `eventually F` | 今からあとのどこかの状態で `F` |
| `after F` | 次の状態で `F` |
| `F until G` | `G` になるまで、ずっと `F`（`G` はいつか必ず成り立つ） |
| `F releases G` | `G` は、`F` が成り立つ状態（その状態も含む）までずっと成り立つ。`F` が一度も成り立たなければ、`G` が最後までずっと成り立つ |
| `F ; G` | `F and after G`（今 `F`、次に `G`） |
| `x'` | 次の状態での値 |

例を 2 つ挙げます。

```uso
assert ShippedIsFinal {
  always all o: Order | o.status = Shipped implies always o.status = Shipped
}                                   // 出荷したら、ずっと出荷済み

assert EveryOrderShips {
  all o: Order | eventually o.status = Shipped
}                                   // どの注文も、いつか出荷される
```

`until` は「`G` になること」も要求します。たとえば「Unpaid の注文は、Paid になるまで Unpaid」（`o.status = Unpaid until o.status = Paid`）を調べます。すると、「ずっと Unpaid のまま」という反例が出ます。

```text
# check UntilPaid
違反: UntilPaid
  スコープ: Status 4, Item 1, Order 1, 5 steps（有界の検査）

  static   items: O0=I0
  state 0  status: O0=Unpaid  [state 0 に戻り続ける]
           refunded: （空）

  o = O0 のとき UntilPaid が成り立たないトレースが見つかりました（1 状態、state 0 から繰り返し）
  （……）
```

**気をつけること**:
- `;` は、`until` より弱く、`and` より強い優先順位です。迷ったら括弧を使ってください。
- 時相の演算子は、`not`・`always` などと同じ優先順位で、後ろの式にかかります。`always F and G` は `(always F) and G` と読みます。
- 位置 0 より前を見る「過去」の演算子は、[次の用語](#past)です。

**詳しくは**: [文法 4.4 時相](../../spec/grammar.md#44-時相)、[文法 4.5 優先順位](../../spec/grammar.md#45-優先順位高い順)、[研究メモ（時相）](../../research/03-temporal.md)

---

<a id="past"></a>

## 過去の演算子（`before`・`once`・`historically`・`since`・`triggered`）

> **一言で**: 「前は」「これまでに一度でも」「これまでずっと」のように、**過去**を振り返るための演算子です。

**たとえ**: 「この荷物は、出荷される前に、支払い済みだった？」と、帳簿をさかのぼって確かめることです。

```mermaid
flowchart LR
  s0["state 0"] --> s1["state 1"] --> s2["state 2<br/>（いま）"]
  s2 -. "before F: 1 つ前で F" .-> s1
  s2 -. "once F: これまでのどこかで F<br/>（いまを含む）" .-> s0
```

**uso800 では**: 位置は、最初の状態を 0 として数えます。0 より前は見ません。

| 書き方 | 意味 |
|---|---|
| `before F` | 1 つ前の状態で `F`（**最初の状態では偽**） |
| `once F` | これまでのどこかで `F`（いまを含む） |
| `historically F` | これまでずっと `F`（いまを含む） |
| `F since G` | `G` が成り立った状態があり、そのあとずっと `F` |
| `F triggered G` | `F since G` の裏返し（`F` と `G` を否定した形。`not ((not F) since (not G))`） |

「出荷された注文は、これまでに支払い済みだった」は `once` で書けて、反例がありません。

```uso
assert ShippedWasPaid {
  always all o: Order | o.status = Shipped implies once o.status = Paid
}
```

```text
# check ShippedWasPaid
反例なし（スコープ: Status 4, Item 1, Order 2, 6 steps）
  矛盾の原因(must): ……
```

「支払い済みの注文は、1 つ前の状態では必ず未払い」という嘘（`before`）には、反例が出ます。支払ったあと何も起きずに Paid が続くと、1 つ前も Paid だからです。

```text
# check PaidAfterUnpaid
違反: PaidAfterUnpaid
  スコープ: Status 4, Item 1, Order 2, 6 steps（有界の検査）

  static   items: O0=I0  O1=I0
  state 0  status: O0=Unpaid  O1=Unpaid
           refunded: （空）
  state 1  pay[o=O0]  [state 1 に戻り続ける]
           status: O0 Unpaid → Paid

  PaidAfterUnpaid が成り立たないトレースが見つかりました（2 状態、state 1 から繰り返し）
  （……）
```

「出荷された注文は、これまでずっと Paid だった」（`historically`）も嘘です。`historically` はいまの状態も含むので、出荷された状態そのもの（Shipped）が Paid ではないからです。

**気をつけること**:
- 輪の中の状態は何周も繰り返されるので、さかのぼる過去には輪の中の状態が何度も出てきます。uso800 は、これも**近似せずに**正確に調べます。
- 過去の演算子の入れ子は、3 段までです（超えると型検査のエラー E0421）。
- `check inductive` の式 P には、過去の演算子も含められません（E0420）。

**詳しくは**: [文法 14 章 過去の演算子・releases・連接](../../spec/grammar.md#14-過去の演算子releases連接round-16)、[帰納的な不変条件](03-checking.md#inductive)

---

<a id="safety-liveness"></a>

## 安全性と活性（safety・liveness）

> **一言で**: 安全性は「悪いことは**決して**起こらない」、活性は「良いことが**いつかは**起こる」です。

**たとえ**: 信号機で言えば、安全性は「東西と南北が同時に青にならない」、活性は「待っていれば、いつかは青になる」です。

```mermaid
flowchart TB
  subgraph safety["安全性: 悪いことが決して起こらない"]
    direction LR
    q1["always (悪くない)"]
    q2["反例 = 悪いことが起きる<br/>有限の道（途中まででよい）"]
    q1 --- q2
  end
  subgraph live["活性: 良いことがいつか起こる"]
    direction LR
    l1["eventually 良いこと"]
    l2["反例 = 良いことが起きないまま<br/>続く無限のトレース（ラッソ）"]
    l1 --- l2
  end
```

**uso800 では**: 注文の例です。

| 性質 | 種類 | 書き方 | 反例の形 |
|---|---|---|---|
| 出荷したら、ずっと出荷済み | 安全性 | `always (… implies always o.status = Shipped)` | 悪いことが起きる有限の道 |
| どの注文も、いつか出荷される | 活性 | `eventually o.status = Shipped` | 輪の中でずっと起きない[ラッソ](#lasso) |

安全性の反例は、「悪いことが起きた瞬間」で説明できます。たとえば、嘘の主張「出荷された注文は、これまでずっと Paid だった」を考えます。式は次のとおりです（`always (… o.status = Shipped implies historically o.status = Paid)`）。この反例は、こう出ます。

```text
  state 2  ship[o=O0]  [state 2 に戻り続ける]
           status: O0 Paid → Shipped

  state 2 で「all o: Order | o.status = Shipped implies historically o.status = Paid」が破れます
```

活性の反例は、「良いことが、輪の中で一度も起きない」で説明します。

```text
  O0 は Shipped にならないまま、state 0 以降を繰り返します
```

**気をつけること**:
- 活性は、有限のトレースを見るだけでは「破れた」と言えません。「まだ起きていないだけ」かもしれないからです。だから uso800 は、輪（無限の繰り返し）を作って示します。
- 無限のトレースがいつも「公平」とは限りません（次の[公平性](#fairness)）。
- 長さの制限なしに調べる方法は、安全性と活性で違います（安全性は [k-帰納法](03-checking.md#k-induction)、活性は[再帰の直径](#recurrence-diameter)と [k-liveness](#k-liveness)）。

**詳しくは**: [文法 17 章 無界の検査](../../spec/grammar.md#17-無界の検査round-17)、[研究メモ（時相）](../../research/03-temporal.md)

---

<a id="fairness"></a>

## 公平性（fairness）

> **一言で**: 「実行できるのに、いつまでも順番が回ってこない」という**意地悪なトレースを除く**ための仮定です。

**たとえ**: 先生が生徒を順番にあてる授業です。「ずっと手を挙げているのに、一度もあててもらえない生徒がいる」のは不公平です。公平性は、そんな状況を考えないことにする約束です。

```mermaid
flowchart TB
  subgraph unfair["公平でないトレース"]
    direction LR
    u0["state 0<br/>work が実行できる"] -- "何も起きない<br/>（ずっと）" --> u0
  end
  subgraph fair["公平なトレース"]
    direction LR
    f0["state 0<br/>work が実行できる"] -- "いつか<br/>work を実行" --> f1["state 1<br/>終わった"]
  end
```

**uso800 では**: 操作の前に `fair` を付けます。

```uso
fair action pay[o: Order] { … }              // 弱い公平性（引数の組ごと）
strong fair action ship[o: Order] { … }      // 強い公平性（引数の組ごと）
fair any action serve[p: Proc] { … }         // 弱い公平性（操作全体）
strong fair any action serve[p: Proc] { … }  // 強い公平性（操作全体）
option fairness = off                        // 公平性の仮定をすべて外す
```

| 種類 | 約束の中身 |
|---|---|
| 弱い（`fair`） | ずっと実行できる操作は、いつか実行される |
| 強い（`strong fair`） | 何度でも実行できるようになる操作は、いつか実行される |
| 引数の組ごと（既定） | 引数ごとに（注文ごとに）約束する |
| 操作全体（`any`） | 「どれかの引数で実行される」でよい |

**まず、弱い公平性の効き目**です。次の仕様は、「仕事をいつか終える」という主張が嘘になるトレース（何もしないまま続ける）があるので、公平性がないと反例が出ます。

```uso
enum Phase { Todo, Done }
sig Job { var phase: one Phase }
init { all j: Job | j.phase = Todo }

action work[j: Job] {          // fair action にすると、反例が消える
  j.phase = Todo
  j.phase' = Done
}
assert AllDone { all j: Job | eventually j.phase = Done }
check AllDone for 2 Job, 5 steps
```

```text
# check AllDone                       ← 公平性なし
違反: AllDone
  スコープ: Phase 2, Job 2, 5 steps（有界の検査）

  state 0  phase: J0=Todo  [state 0 に戻り続ける]

  J0 は Done にならないまま、state 0 以降を繰り返します
  （……）

# check AllDone                       ← fair action work
反例なし（スコープ: Phase 2, Job 2, 5 steps）
  公平性を仮定: work（弱い・引数の組ごと）
  矛盾の原因(must): ……
```

`option fairness = off` を付けると、`fair action` と書いてあっても公平性を使わず、また反例が出ます。

**次に、弱いと強いの違い**です。開いたり閉じたりする扉があって、「開いているときだけ通れる」とします。

```uso
enum Door { Open, Closed }
enum Flag { Yes, No }
one sig Gate { var door: one Door, var passed: one Flag }
init { Gate.door = Open and Gate.passed = No }

fair action flip[g: Gate] {          // 扉の開閉を繰り返す
  g.door = Open implies g.door' = Closed
  g.door = Closed implies g.door' = Open
}
fair action pass[g: Gate] {          // 開いているときだけ通れる
  g.door = Open
  g.passed' = Yes
}
assert Passes { eventually Gate.passed = Yes }
check Passes for 1 Gate, 4 steps
```

`pass` は、扉が開いている間だけ実行できます。「ずっと実行できる」わけではないので、弱い公平性では、通らずに開閉を繰り返すトレースを除けません。反例が出ます（`flip` で state 0 へ戻ります）。

```text
  公平性を仮定: flip（弱い・引数の組ごと）、pass（弱い・引数の組ごと）

  state 0  door: Gate=Open
           passed: Gate=No
  state 1  flip[g=Gate]  [このあと state 0 に戻る]
           door: Gate Open → Closed

  Passes が成り立たないトレースが見つかりました（2 状態、state 0 から繰り返し）
```

`pass` を `strong fair action` にすると、「何度でも実行できるなら、いつか実行される」ので、反例は消えます。

```text
反例なし（スコープ: Door 2, Flag 2, Gate 1, 4 steps）
  公平性を仮定: flip（弱い・引数の組ごと）、pass（強い・引数の組ごと）
```

**最後に、引数の組ごとと `any` の違い**です。何度でも実行できる `serve[p]` を、`fair any`（誰かが実行されればよい）にすると、`P1` だけが選ばれ続け、`P0` が置き去りになるトレースが残ります。引数の組ごとの `fair` なら、全員に順番が回るので、反例は消えます。

```uso
sig Proc { var served: set Proc }
init { no served }
fair any action serve[p: Proc] { p.served' = p }
assert Everyone { all p: Proc | eventually some p.served }
check Everyone for 2 Proc, 4 steps
```

```text
  公平性を仮定: serve（弱い・操作全体）

  state 0  served: （空）
  state 1  serve[p=P1]  [state 1 に戻り続ける]
           served: P1 （なし） → P1

  P0 は some p.served にならないまま、state 1 以降を繰り返します
```

**気をつけること**:
- 「実行できる」は、操作の**ガード**（`'` と時相を含まない条件）で決めます。ガードは成り立つのに本体が矛盾して実行できない操作を公平にすると、公平なトレースが 1 本もなくなり、結果が空振りになります（警告 E0331）。
- 本体に時相の演算子がある操作や、引数の組ごとなのに `one` でない引数がある操作は、公平にできません（E0422）。
- 時相の `check`・`run` はすべて、公平なトレースだけを調べます。`check deadlock` には関係ありません。
- 安全性の無界の検査（`always P`）は公平性を使わず、警告 E0423 が出ます。活性の無界の検査は、公平性を使います（[再帰の直径](#recurrence-diameter)）。
- 結果には、仮定した公平性が必ず出ます（`bounds.fairness`）。

**詳しくは**: [文法 18 章 公平性](../../spec/grammar.md#18-公平性round-17)、[研究メモ（時相）](../../research/03-temporal.md)、[空振り](03-checking.md#vacuous)

---

<a id="occurrence"></a>

## 操作の発生（`ship[o]` を式に書く）

> **一言で**: 「この操作が、この瞬間に起きた」という事実を、式の中に書けるようにしたものです。

**たとえ**: 「出荷の記録があるなら、その前に支払いの記録がある」のように、**帳簿の記録（できごと）**について確かめることです。状態の値ではなく、起きたことそのものを話題にします。

```mermaid
flowchart LR
  s0["state 0<br/>Unpaid"] -- "pay[O0]<br/>が起きた" --> s1["state 1<br/>Paid"] -- "ship[O0]<br/>が起きた" --> s2["state 2<br/>Shipped"]
  s2 -. "ship[O0] implies<br/>once pay[O0]" .-> s0
```

**uso800 では**: 操作の名前に `[引数]` を付けて、真偽値の式として書きます。`ship[o]` が真になるのは、いまの状態から次の状態への遷移が、操作 `ship` の本体を引数 `o` で満たし、触れていない値が変わらない（[フレーム](#frame)の規則）ときです。[公平性](#fairness)の節で言う「実行できる」と同じ意味です。

```uso
assert PaidFirst {
  always (all o: Order | ship[o] implies once pay[o])      // 出荷は、支払いのあとだけ
}
assert ShipRightAfterPay {
  always (all o: Order | pay[o] implies after ship[o])     // 支払いの次の遷移で、必ず出荷
}
```

1 つ目は成り立ち、2 つ目は嘘です。支払ったあとに何も起きなくてもよいからです。

```text
# check PaidFirst
反例なし（スコープ: Status 4, Item 1, Order 2, 6 steps）
  矛盾の原因(must): ……

# check ShipRightAfterPay
違反: ShipRightAfterPay
  スコープ: Status 4, Item 1, Order 2, 6 steps（有界の検査）

  static   items: O0=I0
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  pay[o=O0]  [state 1 に戻り続ける]
           status: O0 Unpaid → Paid

  state 0 で「(all o: Order | pay[o] implies after ship[o])」が破れます
```

上の 2 つ目の反例では、state 1 のあとに `ship[o]` の遷移が起きないので、`after ship[o]` が破れます。

**気をつけること**:
- `once pay[o]` は**いまの遷移も含みます**。「厳密に前の遷移」と言いたいときは、`before once pay[o]` と書きます。
- 書ける場所は、`assert`・`check`・`run`・`invariant`・`init`・述語などです。**操作の本体の中には書けません**（E0430）。
- 操作の名前は、述語・関数・sig などと同じ名前の置き場にあります。同じ名前をつけると、重複のエラー（E0306）です。
- 無界の検査（`unbounded steps`）と `check inductive` では、断られます（E0390・E0420）。Lean への書き出しも断られます（E0615）。
- 同じ遷移が、複数の操作の発生として数えられることがあります。何も変えない遷移（stuttering）も、本体とフレームを満たす操作の発生になりえます。
- 実装のログ（`uso800 trace`）を調べるときは、ログに書かれた操作の名前は使わず、遷移が本体とフレームを満たすかで決めます。

**詳しくは**: [文法 21 章 操作の発生](../../spec/grammar.md#21-操作の発生round-26)、[過去の演算子](#past)、[トレースの検査](07-conformance.md#trace-check)

---

<a id="recurrence-diameter"></a>

## 再帰の直径（recurrence diameter）

> **一言で**: 「活性」を、トレースの長さの制限なしに調べるときの方式です。「どの状態も違う道」が最大で何個まで作れるかで、調べる深さを打ち切ります。

**たとえ**: 迷路で「いつか出口に着く」を確かめるときの考え方です。同じ部屋を 2 回通ったら、そこは輪です。部屋の数は有限なので、同じ部屋を通らずにたどれる道の長さには限りがあります。そこまで調べれば、それより長くは調べなくてよいと言えます。

```mermaid
flowchart LR
  a["TT"] --> b["DT"] --> d["DD"]
  a --> c["TD"] --> d
  d -. "k = 4 で止まる<br/>5 状態の「どれも違う道」は<br/>作れない" .-> e["おしまい"]
```

**uso800 では**: 活性（`eventually`・`always eventually` など）に `--unbounded` を付けると、`k = 1, 2, …` の順に 2 つを調べます。

1. 状態 `k` 個の**輪つきのトレース**（ラッソ）に、反例があるかを調べます。あれば、いちばん短い反例を出します。
2. `init` から始まる、**どの状態も違う**状態 `k + 1` 個の道が作れるかを調べます。作れなければ、もう長い反例はないので、「成り立つ」と言えます。

仕事が 2 つなら、状態は 4 通り（どちらも Todo、片方だけ Done、もう片方だけ Done、どちらも Done）しかありません。そのため `k = 4` で決着します。

```uso
enum Phase { Todo, Done }
sig Job { var phase: one Phase }
init { all j: Job | j.phase = Todo }
fair action work[j: Job] { j.phase = Todo  j.phase' = Done }
assert AllDone { eventually (all j: Job | j.phase = Done) }
check AllDone for 2 Job, 5 steps
```

```text
$ uso800 check … --unbounded --plain
# check AllDone
反例なし: どの長さのトレースでも成り立つ（k = 4。スコープ: Phase 2, Job 2, unbounded steps）
  base: 状態 4 個までの輪つきのトレース（公平なものだけ）に反例なし。道: 初期状態から始まる「どの状態も違う道」は、5 状態では作れないので、これより長い反例は縮められる
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません
```

`fair` を外すと、「何も起きないまま」の反例が、状態 1 個のラッソで見つかります。

```text
違反: AllDone
  スコープ: Phase 2, Job 2, unbounded steps（原子は有界、トレースの長さは無制限。recurrence-diameter、反例は状態 1 個）

  state 0  phase: J0=Todo  [state 0 に戻り続ける]
```

**気をつけること**:
- 長さの制限はなくなりますが、**原子の数（スコープ）は有限のまま**です。「どんな大きさのインスタンスでも」ではありません。
- 状態の数が多い仕様（旗や process がたくさんある）では、「どの状態も違う道」の最大の長さが、状態の数の指数になります。`--max-k`（既定 64）までに決着しないと、**決着せず**（`resource_limit`・E0901）になります。
- 成り立たないときは、`max-k` が反例の長さ以上なら、反例の長さの `k` で必ず見つかります。

```text
未決着: k = 4 まで。長さ 4 までのトレースでは反例なし、それより長いものは未確認
```

決着しないときは、`--max-k` を増やすか、スコープを小さくするか、次の [k-liveness](#k-liveness) を試します。既定の `--liveness auto` は、再帰の直径に進む前に k-liveness を試しています。この出力は、`--liveness recurrence-diameter` を選んだときのものです。

**詳しくは**: [文法 17.6 活性](../../spec/grammar.md#176-活性round-20)、[k-帰納法と無界の検査](03-checking.md#k-induction)、[k-liveness](#k-liveness)

---

<a id="k-liveness"></a>

## k-liveness（`--liveness k-liveness`）

> **一言で**: 活性の無界の検査の、もう 1 つの方式です。反例の輪は、表明が満たされないまま、公平な操作を実行しながら無限に回ります。その周回の回数に上限があると示せれば、反例の輪は作れないので、**早く決着**することがあります。

**たとえ**: 観覧車が「1 周するたびにスタンプを 1 枚押す」決まりで動いているとします。「スタンプは `K` 枚を超えない」と示せれば、観覧車が永遠に回り続けることはないと分かります。

```mermaid
flowchart LR
  r0["輪が 0 回"] --> r1["輪が 1 回"] --> r2["……"] --> rk["輪が K + 1 回"]
  rk -. "ここに届かないと示せれば<br/>反例の輪は作れない" .-> done["成り立つ"]
```

**uso800 では**: 既定の `--liveness auto` が、k-liveness を先に試し（k = 8 まで）、決着しなければ[再帰の直径](#recurrence-diameter)に進みます。k-liveness だけで調べたいときは `--liveness k-liveness`、再帰の直径だけにしたいときは `--liveness recurrence-diameter` を付けます。

```text
$ uso800 check 仕様.uso --unbounded --liveness k-liveness
```

効くのは、「独立に動く旗が多くて、再帰の直径が大きすぎる」仕様です。たとえば、次のように、関係のない旗が 3 つあり、公平な `go` がいつか `done` を立てる仕様です（`done`・`a`・`b`・`c` の 4 つの旗で、16 通りの状態があります）。

```uso
one sig S { var done: lone S, var a: lone S, var b: lone S, var c: lone S }
init { no S.done  no S.a  no S.b  no S.c }

fair action go[s: S] { no s.done  s.done' = s }
action ta[s: S] { (some s.a) iff (no s.a') }      // a は勝手に立ったり倒れたりする
action tb[s: S] { (some s.b) iff (no s.b') }
action tc[s: S] { (some s.c) iff (no s.c') }

assert Done { eventually (some S.done) }
check Done for 1 S, unbounded steps
```

出力を読む前に、3 つの言葉を決めておきます。

- **監視**: 表明が破れている間、ずっと真になる条件です（この例では「`done` がまだ立っていない」）
- **反例の条件**: 公平性を守ったまま、監視が真であり続けることです。反例の輪は、この条件を満たしたまま回ります
- **公平性の証拠**: 輪の中で公平な操作（ここでは `go`）が実行された印です。公平なトレースでは、輪 1 周につき 1 回そろいます。だから、証拠がそろう回数は、輪を何周したかの数と同じです

そろう回数に上限があれば、輪は無限には回れません。だから反例は作れません。

再帰の直径では、`--max-k 4` までに決着しません。k-liveness なら `k = 1` で決着します。

```text
$ uso800 check … --max-k 4 --plain
未決着: k = 4 まで。長さ 4 までのトレースでは反例なし、それより長いものは未確認
  ……

$ uso800 check … --max-k 4 --liveness k-liveness --plain
# check Done
反例なし: どの長さのトレースでも成り立つ（k = 1。スコープ: S 1, unbounded steps）
  k-liveness: 反例の条件（公平なまま、監視がずっと真）が続く間に、公平性の証拠が 1 周する回数は 0 回を超えない（深さ 1 の k-帰納法）。回数に上限があるので、輪は作れず、反例はない
  ……
```

出力の「公平性の証拠が 1 周する回数」は、反例の条件を保ったまま、輪を何周できるかの数です。この例では、`go` を 1 回実行すると `done` が立ち、監視が偽になります。そのため周回の数は 0 回を超えず（たとえと図の `K` が 0）、反例の輪は 1 周もできません。「深さ 1 の k-帰納法」は、この上限を示すのに長さ 1 の k-帰納法で足りた、という意味です。出力の `k = 1` は、この深さです。

（`--max-k 40` に増やせば、既定の再帰の直径でも `k = 16` で決着します。）

**気をつけること**:
- 反例（破れる活性）は、いつも輪つきの探索から出ます。k-liveness は「成り立つ」を早く示すためだけに使うので、反例の形も長さも、既定と同じです。
- 安全性（`always P`）には何もしません（k-帰納法のままです）。
- 強い公平性の対象（`strong fair action` の引数の組ごと）が **4 個**を超える仕様は断られます（E0390）。次の 2 点は、まだ決まっていません（[案]）。
  - 上限の 4 個そのもの
  - MCP の `check` ツールからは方式を選べないこと
- 効くのは「公平な操作を実行すると、反例の条件（公平なまま、監視が真）が崩れる」形です。そうでない仕様では、再帰の直径のほうが先に決着することもあります（両方を同じ `k` で試すので、遅くなることはありません）。

**詳しくは**: [文法 17.6.5 k-liveness](../../spec/grammar.md#1765-k-livenessround-25opt-in追加の方式案)、[再帰の直径](#recurrence-diameter)、[公平性](#fairness)

---

[用語集の目次へ戻る](README.md) ・ [← 前: 検査の用語](03-checking.md) ・ [次: しくみ（内部）の用語 →](05-internals.md)
