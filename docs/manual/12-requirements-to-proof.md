# 12. 要件から証明まで

この章は、要件の文から始めて、仕様・検査・証明・実装・変更の管理までを、1 本の道でたどります。要件の書き方、動く見本、段ごとに「証明できること・テストで確かめること・信じているもの」、そして実装まで証明するには何が足りないかが分かります。

uso800 で仕様を書く開発者と、仕様を作るまえの要件を整理する人に向けています。入門（[2 章](02-tutorial.md)）を読み終えていれば足ります。出力は、特に断りがなければ、`examples/requirements/` の見本で実際に動かしたものです。

[仕様書の目次へ戻る](README.md)

## 12.1 なぜ要件の段階から形式を意識するのか

仕様を、実装のあとや、要件の文書が固まったあとに起こすと、3 つのものが抜けます。要件と仕様の対応、満たす例と破る例、実装で観測する値です。

対応が抜けると、仕様の式がどの要件のためのものか分からなくなります。式を直したとき、どの要件を壊したのかも追えません。

例が抜けると、式が要件を言い表せているかを確かめる手がかりがありません。要件の文と式の意味のずれは、反例が出るまで見つかりません。

観測する値が抜けると、実装と突き合わせる段で困ります。仕様が、実装のログに出せない値で書かれていたと、そのとき気づくからです。

要件の段階から表の形で残せば、この 3 つは最初から表の列になります。要件 ID が、仕様・検査・証明・実装・変更の管理をつなぐ鍵になります。

```mermaid
flowchart LR
  req["要件<br/>X.requirements.md"]
  spec["仕様<br/>X.uso"]
  chk["性質の検査<br/>check・run・test<br/>check inductive・--unbounded"]
  prf["証明<br/>uso800 lean・sorry<br/>--certify"]
  impl["実装<br/>testgen・trace・simulate"]
  chg["変更の管理<br/>diff・hook"]
  req --> spec --> chk --> prf
  spec --> impl
  spec --> chg
  req -. "ID で全部の段をたどる" .-> chg
```

この章の 12.2 で要件の書き方を、12.3 で見本を、12.4 で道筋を段ごとに見ます。12.5 は信頼の根のまとめ、12.6 は実装まで証明する話、12.7 は Claude Code での回し方です。

詳しくは、[要件の段階の草案](../spec/requirements.md)にあります。

## 12.2 要件の書き方

### 12.2.1 要件ファイルの形

要件は、仕様 `X.uso` の隣の `X.requirements.md` に書きます（`order.uso` なら `order.requirements.md`）。Markdown の、見出し `## 要件` のすぐ下の表を読みます。ほかの部分は自由に書けます。

| 列 | 中身 |
|---|---|
| ID | `REQ-` で始まる名前（`REQ-ORD-01`）。ファイルの中で重ならない |
| 要件 | 日本語の文。1 行に 1 つ。まだ決まっていない要件は、先頭に `[案]` を付ける |
| 種類 | `構造`・`操作`・`安全性`・`活性`・`仮定` のどれか |
| 仕様 | この要件を書いた仕様の宣言の名前。`,` で複数書ける |
| 例 | 満たす例・破る例を確かめる `run 名前`・`test 名前`・`example 名前` |
| 観測 | 実装のログに出す値。自由な文 |

この表を、仕様と突き合わせて調べるのが `uso800 req check` です。SAT は使わず、名前と種類の対応だけを見ます。表明が成り立つかどうかは、`uso800 check` の仕事です。コマンドの詳細は [6 章の 6.17](06-commands.md) にあります。

### 12.2.2 種類ごとの書き場所

種類は、要件が何を言っているかで決めます。種類ごとに、仕様のどの宣言で書くかが決まっています。

| 種類 | 言っていること | 仕様の書き場所 |
|---|---|---|
| 構造 | データの決まり | `invariant`・`init`・[sig](glossary/02-language.md#sig)・`pred` |
| 操作 | 状態を変える操作。起こせる条件・変わること・変わらないこと | [`action`](glossary/04-temporal.md#action) |
| 安全性 | 悪いことは起きない | [`assert`](glossary/02-language.md#assert) |
| 活性 | いつか良いことが起きる | `assert`。[公平性](glossary/04-temporal.md#fairness)の仮定が要る |
| 仮定 | 環境についての前提。要件ではない | `invariant`・`init`・`fair action` |

操作の要件は、1 行に 3 つのことを書きます。起こせる条件（ガード）と、変わること（効果）と、変わらないことです。変わらないことは、書き忘れやすい部分です。

uso800 は、操作の本体で触れなかった `var` の値を、自動で「変わらない」にします。この決まりを[フレーム](glossary/04-temporal.md#frame)の規則と呼びます（[3 章の 3.10.1](03-language.md)）。ただし、量化子の変数を左辺にした更新のように、規則が効かない書き方では、触れた部分の残りが自由に変わりえます（警告 `E0410`）。そこで、「ほかの注文は変わらない」「返金しても状態は変わらない」のような要件は、1 行にして、破る例で確かめます。

活性は、公平性なしには成り立ちません。何も起きないまま続くトレースが、いつも反例になるからです。この仮定は、種類 `仮定` の行にして、要件と分けて数えます。仮定は、人が承認するものです。仮定を足すほど、検証は甘くなります。

### 12.2.3 あいまいな語の言い換え

`req check` は、要件の文のあいまいな語を見つけて、注意（`E1009`）を出します。見つかる語は、`適切に`・`速やかに`・`なるべく`・`必要に応じて`・`など`・`等` です。機械が見つけない言い方（`大量`・`複数`）も、同じように言い換えます。

「同等」「等しい」のような別の言葉の一部の `等` は数えません。どの字の前後なら数えないかと、例文ごとの答えは、見本 `examples/requirements/ambiguous-words.json` にあります。ほかの道具でこの見分けを使うときは、この見本で同じ答えになるかを確かめます。

| あいまいな語 | 言い換え方 | 言い換えの例 |
|---|---|---|
| 適切に | 条件と結果を書く | 期限が切れた未払いの注文は、取り消し済みになる |
| 速やかに | 活性（いつか）か、順序にする | 支払い済みの注文は、いつか出荷されるか取り消される |
| なるべく | 優先順位と、できないときの動きを決める | 在庫があれば出荷し、なければ取り消す |
| 必要に応じて | 「必要」の条件を書く | 返金が残っているときだけ、返金できる |
| など・等 | 全部を挙げるか、「次のどれか」と閉じる | 状態は、未払い・支払い済み・出荷済み・取り消し済みのどれか |
| 複数・大量 | 下限と上限の数を決める | 品物は 1 つ以上 |

実時間の上限（24 時間以内など）は、そのままでは仕様に書けません。時計の役目をする整数を状態に持たせれば書けますが、仕様が大きくなります。まず「いつか」に直せないかを考えます。決まらないものは `[案]` を付けて残し、人に聞きます。

### 12.2.4 満たす例・破る例

要件ごとに、満たす例と破る例を、1 つずつ作ります。

満たす例は、要件を満たす状況が仕様の中にあることを示します。`run` か、`test expect` の `is sat` で書きます。破る例は、要件を破る状況が仕様では作れないことを示します。`test expect` の `is unsat` で書きます（[3 章の 3.15](03-language.md)）。

両方が要る理由は、[空振り](glossary/03-checking.md#vacuous)です。仕様が矛盾していると、どんな破る例も「作れない」になります。満たす例が通っていれば、仕様が空でないことが分かります。

破る例には、もう 1 つ働きがあります。仕様が弱くなったときに、落ちて知らせてくれます。見本の仕様で、`cancel` のガードに `Shipped` を足した版を試します。

```text
$ uso800 test buggy-full.uso --plain | grep -v '^PASS'
FAIL  shippedStays  is unsat（unsat・結果は sat）  スコープ: Status 4, Item 1, Order 2, 6 steps
FAIL  cancelShipped  is unsat（unsat・結果は sat）  スコープ: Status 4, Item 1, Order 2, 6 steps
テスト: 24 件中 22 件合格, 2 件不合格, 0 件スキップ
```

「出荷した注文が取り消される」という破る例が、作れてしまいました。要件 REQ-ORD-06 と REQ-ORD-08 を破るバグが、テストで見つかっています。

破る例は、`test expect` の式で、`eventually` と操作の発生（`pay[o]`）を使うと書きやすくなります。`test expect` は、トレースの先頭の状態から式を評価します。先頭は `init` の状態なので、途中の状態の話は `eventually` で包みます。

### 12.2.5 実装で観測する値

`観測` の列には、実装のログに出す値を書きます。操作の要件では、空だと注意（`E1010`）になります。

観測できる値で、要件を書いてください。内部の変数や、ログに出ない時刻に頼った要件は、実装との突き合わせ（7 章）で確かめられません。実装のログの形は、[7 章の 7.2](07-conformance.md) にあります。

一部の値しか記録できない実装でも、部分ログ（記録できない値を `unobserved` にする）で突き合わせられます。それでも、どの値を記録するかを要件の段階で決めておくと、あとで手戻りしません。

### 12.2.6 どこまで調べれば十分か

有界の検査は、スコープの中だけを調べます。要件ごとに、スコープの目安を持っておくと、「このスコープで足りるか」を判断しやすくなります。

| 決めるもの | 目安 |
|---|---|
| sig の原子の数 | 要件の例（満たす例・破る例）が、別々の原子をいくつ使うか。それに 1 を足して、余裕を見る |
| `N steps`（トレースの状態の数） | 要件が触れる操作の、最長の道の遷移の数に 1 を足す。そこに 2〜3 の余裕を足す |
| 整数のビット幅 | 要件に出る数が表せるビット幅（見本は整数を使わないので、使っていません） |

見本の例で、数えます。`payKeepsOthers`（支払いは、ほかの注文を変えない）は、別々の注文が 2 つ要るので、`2 Order` です。`refundCancelled` は、取り消してから返金するので、遷移が 2 回で、`3 steps` あれば作れます（実際に 3 steps で通りました）。見本では、余裕を足して 5 steps にしています。

小さいスコープから始めて、反例が出なければ、少しずつ大きくします。反例なしは、スコープの中の話にすぎません（[4 章の 4.3](04-semantics.md)）。

活性は、輪の長さにも左右されます。長さの上限が小さいと、反例の輪が収まらずに、見逃します（[4 章の 4.8](04-semantics.md)）。結果は、どのスコープで調べたかを添えて伝えてください。

### 12.2.7 決まっていない要件

聞き取れていないことや、決まっていない要件は、仕様に推測で書きません。要件の先頭に `[案]` を付けて、行として残します。

`[案]` の要件は、`仕様` の列が空でもかまいません（注意 `E1011` だけです）。決まったら、`[案]` を外して、仕様と例を足します。見本の `order.requirements.md` の末尾にも、「決まっていないこと」を書く節を置いています。

## 12.3 見本: 注文の要件

`examples/requirements/` に、完全な見本があります。`examples/order.uso` を元に、満たす例・破る例と、公平性を足したものです。

| ファイル | 中身 |
|---|---|
| [`order.uso`](../../examples/requirements/order.uso) | 仕様。各宣言の上のコメントに要件 ID を書いてある |
| [`order.requirements.md`](../../examples/requirements/order.requirements.md) | 要件の表（11 行） |

元の `examples/order.uso` には、「どの注文もいつか出荷される」という嘘の要件（`EveryOrderShips`）がありました。取り消せるので、これは成り立ちません。見本では、正しい活性の要件に直しました。

> 支払い済みの注文は、いつか出荷されるか、取り消される

これを成り立たせるために、倉庫が出荷できる注文を放っておかない、という仮定を置いています。仕様の `ship` を `fair action` にして、要件の表では種類 `仮定` の行にしました。

要件の表は、次のとおりです。

```markdown
| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-ORD-01 | 注文の状態は、未払い・支払い済み・出荷済み・取り消し済みのどれか 1 つ | 構造 | Status, Order | test oneStatus, test twoStatuses | 注文の状態 |
| REQ-ORD-02 | 注文は、品物を 1 つ以上持つ | 構造 | Order | test orderWithItem, test orderWithoutItem | 注文の品物の数 |
| REQ-ORD-03 | 注文は、未払いで始まり、返金されていない | 構造 | init | test startsUnpaid, test startsPaid | 注文の状態、返金済みか |
| REQ-ORD-04 | 支払いは、未払いの注文にだけできる。支払うと、その注文は支払い済みになり、ほかの注文は変わらない | 操作 | pay | test payUnpaid, test payNotUnpaid, test payMakesPaid, test payKeepsOthers | 注文の状態 |
| REQ-ORD-05 | 出荷は、支払い済みの注文にだけできる。出荷すると、その注文は出荷済みになる | 操作 | ship | run SomeOrderShipped, test shipPaid, test shipNotPaid, test shipMakesShipped | 注文の状態 |
| REQ-ORD-06 | 取り消しは、未払いか支払い済みの注文にだけできる。取り消すと、その注文は取り消し済みになる | 操作 | cancel | test cancelPaid, test cancelShipped, test cancelMakesCancelled | 注文の状態 |
| REQ-ORD-07 | 返金は、取り消し済みで、まだ返金していない注文に 1 回だけできる。返金しても、状態は変わらない | 操作 | refund | test refundCancelled, test refundTwice, test refundKeepsStatus | 注文の状態、返金済みか |
| REQ-ORD-08 | 出荷した注文は、あとから取り消せない（ずっと出荷済み） | 安全性 | ShippedIsFinal | test shippedStays, test cancelShipped | 注文の状態 |
| REQ-ORD-09 | 支払い済みの注文は、いつか出荷されるか、取り消される | 活性 | PaidSettles | test paidSettlesSat, test paidForever | 注文の状態 |
| REQ-ORD-10 | 倉庫は、出荷できる注文を、いつまでも放っておかない | 仮定 | fair ship | | |
| REQ-ORD-11 | 返金済みの注文は、取り消し済みである | 安全性 | RefundedIsCancelled | test refundedCancelled, test refundedNotCancelled | 注文の状態、返金済みか |
```

仕様のうち、要件の種類ごとの代表を抜き出します。

```uso
// REQ-ORD-05 出荷は、支払い済みの注文にだけできる。出荷すると、出荷済みになる
// REQ-ORD-10 倉庫は、出荷できる注文を放っておかない（弱い公平性）
fair action ship[o: Order] {
  o.status = Paid
  o.status' = Shipped
}

// REQ-ORD-09 支払い済みの注文は、いつか出荷されるか、取り消される
assert PaidSettles {
  always all o: Order | o.status = Paid implies eventually (o.status = Shipped or o.status = Cancelled)
}

test expect {
  // 満たす例（REQ-ORD-09）
  paidSettlesSat: { eventually some o: Order | o.status = Paid and after o.status = Shipped } for 2 Order, 1 Item, 4 steps is sat
  // 破る例: 支払い済みのまま、いつまでも放っておかれる流れは作れない
  paidForever:    { eventually some o: Order | o.status = Paid and always o.status = Paid } for 2 Order, 1 Item, 6 steps is unsat
}
```

ここから、道筋の最初の段です。要件の表が、仕様と対応しているかを、`req check` で調べます。

```text
$ uso800 req check examples/requirements/order.requirements.md
要件 11 件、仕様とぴったり対応しています！（注意 0 件）
$ uso800 req check examples/requirements/order.requirements.md --plain
OK: 要件 11 件、エラー 0 件、注意 0 件
```

エラーも注意も 0 件です。書きかけの要件を `req check` に通すと、見つかる問題がどう出るかも見ます。次の `draft.requirements.md` は、見本から行を抜き、わざと崩したものです。

```markdown
| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-ORD-04 | 支払いは、未払いの注文にだけできる | 操作 | pay | test payUnpaid | |
| REQ-ORD-05 | 出荷は、速やかに行う | 操作 | ship | | 注文の状態 |
| REQ-ORD-09 | 支払い済みの注文は、いつか出荷されるか、取り消される | 活性 | PaidSettles | test paidSettlesSat | 注文の状態 |
| REQ-ORD-12 | 支払いの期限が切れたら、適切に取り消す | 操作 | expire | | |
```

```text
$ uso800 req check draft.requirements.md nofair.uso --plain
draft.requirements.md:7: warning[E1010]: REQ-ORD-04: 操作の要件で、「観測」が空です。実装のログに出す値を書いてください
draft.requirements.md:8: warning[E1008]: REQ-ORD-05: 「例」が空です。この要件を満たす例・破る例を 1 つは書いてください
draft.requirements.md:8: warning[E1009]: REQ-ORD-05: 要件の文に、あいまいな語「速やかに」があります。数・条件・名前で言い換えてください
draft.requirements.md:9: warning[E1006]: REQ-ORD-09: 活性の要件ですが、仕様に公平性の仮定（`fair action`）が 1 つもありません。何も起きないまま続く実行があるので、「いつか起こる」は成り立たないかもしれません
draft.requirements.md:10: error[E1004]: REQ-ORD-12: 「仕様」の名前「expire」が、仕様の中にありません
……
エラー: 要件 4 件、エラー 1 件、注意 9 件
```

`nofair.uso` は、見本の仕様から `fair` を外したものです。`E1007`・`E1008`・`E1010` など、残りの注意は `……` で省きました。出力の読み方は、[5 章の 5.6.11](05-results.md#5611-e10xx-要件の突き合わせ) にあります。

## 12.4 一貫した検証の道筋

要件から実装までを、段に分けて見ます。どの段にも、証明できること、テストで確かめること、信じているものがあります。まず全体の表です。

| 段 | 道具 | 証明できること | テストで確かめること | 信じているもの |
|---|---|---|---|---|
| 1. 要件と仕様の対応 | `req check` | なし（形だけを見る） | 名前の実在・種類の合い方・あいまいな語・例の抜け | 要件の文と式の意味が合うこと（人と点検役が読む） |
| 2. 仕様の性質 | `check`・`run`・`test` | なし（`--certify` で反例なしの裏づけは付く） | スコープの中で、性質が成り立つこと。例が作れること。破る例が作れないこと | 翻訳・CNF への変換・SAT ソルバー（`--certify` で後ろ 2 つは確かめる） |
| 3. 無界の性質 | `check inductive`・`--unbounded` | なし。SAT で決着し、`--certify` で base と step の裏づけが付く | 原子の数を決めたまま、トレースの長さに上限がないこと | 上と同じ。原子の数が増えたときは何も言えない |
| 4. 仕様の証明 | `uso800 lean`・Lean | 仕様が性質を満たすこと。スコープによらない（`sorry` を埋めたとき） | 定理の文の事前検査（有界） | Lean のカーネルと、書き出しが仕様の意味を写していること |
| 5. 実装との突き合わせ | `testgen`・`trace`・`simulate` | なし | 調べたケースとログで、実装が仕様に従うこと | 状態をログに写す関数（抽象化関数）と計装 |
| 6. 変更の管理 | `diff`・hook | なし | 表明の強さの変化を、既定のスコープで分類する。公平性（`fair`）の追加・強化も承認を求める | 変更を承認する人 |

要件 ID で、各段をたどれます。REQ-ORD-08（出荷した注文は、あとから取り消せない）を例に、同じ要件がどの段でどう現れるかを並べます。

| 段 | 現れ方 |
|---|---|
| 1 | 表の行。`仕様` が `ShippedIsFinal`、`例` が `test shippedStays, test cancelShipped` |
| 2 | `check ShippedIsFinal`・テスト `shippedStays`・`cancelShipped` |
| 4 | Lean の定理 `ShippedIsFinal`・`shippedStays` |
| 5 | `testgen` の reject のケース（`cancel` のガードが偽の状況）。`trace` の不一致（`cancel` のガードが偽） |
| 6 | `diff` の `changed assert ShippedIsFinal [weaker]` |

つなぐ鍵は、要件 ID そのものではなく、`仕様` の列の宣言の名前です。出力に出るのは `ShippedIsFinal` や `cancel` で、`REQ-ORD-08` ではありません。要件 ID を出力に出す案は、12.6 に書きます。

### 12.4.1 段 2: 仕様の性質を調べる

要件の表がそろったら、仕様の性質を検査します。`test` で、満たす例と破る例をまとめて確かめます。

```text
$ uso800 test order.uso --plain | grep -v 矛盾
PASS  oneStatus  is sat  スコープ: Status 4, Item 1, Order 2, 3 steps
PASS  twoStatuses  is unsat  スコープ: Status 4, Item 1, Order 2, 3 steps
PASS  orderWithItem  is sat  スコープ: Status 4, Item 2, Order 2, 10 steps
PASS  orderWithoutItem  is unsat  スコープ: Status 4, Item 2, Order 2, 10 steps
……
PASS  refundedCancelled  is sat  スコープ: Status 4, Item 1, Order 2, 5 steps
PASS  refundedNotCancelled  is unsat  スコープ: Status 4, Item 1, Order 2, 7 steps
テスト: 24 件中 24 件合格, 0 件不合格, 0 件スキップ
```

`unsat` のテストには、矛盾の原因の行が付きます。紙面では、`grep -v 矛盾` で除きました。次に、`check` で表明を調べ、`run` で満たす例を見ます。

```text
$ uso800 check order.uso --all --plain
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
  公平性を仮定: ship（弱い・引数の組ごと）
  矛盾の原因(must): 遷移（action と stuttering）（order.uso:22）、assert ShippedIsFinal（order.uso:49）

# check PaidSettles
反例なし（スコープ: Status 4, Item 1, Order 2, 6 steps）
  公平性を仮定: ship（弱い・引数の組ごと）
  矛盾の原因(must): 遷移（action と stuttering）（order.uso:22）、公平性の仮定（fair action）（order.uso:29）、assert PaidSettles（order.uso:54）

# check RefundedIsCancelled
反例なし（スコープ: Status 4, Item 1, Order 2, 6 steps）
……
# run SomeOrderShipped
例あり
  スコープ: Status 4, Item 2, Order 2, 5 steps（有界の検査）
  公平性を仮定: ship（弱い・引数の組ごと）

  static   items: O0=I1
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
  state 2  ship[o=O0]  [state 2 に戻り続ける]
           status: O0 Paid → Shipped

  例の値: o = O0

集計: コマンド 4 個のうち ……
```

どの結果にも、スコープが付いています。「反例なし」は、このスコープの中で見つからなかった、という意味です。要件が正しいという意味ではありません。

活性の要件が、公平性の仮定の下でだけ成り立つことは、仮定を外すと分かります。`nofair.uso` は、`ship` から `fair` を外した版です。

```text
$ uso800 check nofair.uso --cmd PaidSettles --plain
# check PaidSettles
違反: PaidSettles
  スコープ: Status 4, Item 1, Order 2, 6 steps（有界の検査）

  static   items: O0=I0
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  pay[o=O0]  [state 1 に戻り続ける]
           status: O0 Unpaid → Paid

  state 1 で「all o: Order | o.status = Paid implies eventually (o.status = Shipped or o.status = Cancelled)」が破れます
  （nofair.uso:54  always all o: Order | o.status = Paid implies eventually (o.status = Shipped or o.status = Cancelled)）
```

支払ったあと、倉庫が何もしないトレースが、反例です。REQ-ORD-10（仮定）を置くと、この反例は消えます。破る例 `paidForever` も、公平性を外すと「作れてしまう」ので落ちます。つまり、REQ-ORD-09 の成立は、REQ-ORD-10 に頼っています。

### 12.4.2 段 3: 長さに上限を置かない

`always P` の形で、`P` が今の状態だけを見る表明は、無界の検査ができます。見本では、REQ-ORD-11 の `RefundedIsCancelled` がその形です。

```text
$ uso800 check order.uso --cmd 2 --unbounded --plain
# check RefundedIsCancelled
反例なし: どの長さのトレースでも成り立つ（k = 1。スコープ: Status 4, Item 1, Order 2, unbounded steps）
  base: 長さ 1 までのトレースに反例なし。step: 長さ 2 の「どの状態も違う道」で、前の 1 状態が成り立つのに最後で破れることはない
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません
```

見本の仕様の末尾には、`check inductive RefundedIsCancelled` もあります。帰納的かどうかを調べるコマンドです。

```text
$ uso800 check order.uso --cmd 3 --plain
# check inductive RefundedIsCancelled
帰納的（スコープ: Status 4, Item 1, Order 2）
  base（init なら P）と step（P を満たす状態から 1 回遷移しても P）の両方で、CTI は見つかりませんでした
  このスコープのうえでの結果です。Lean で無界に証明する前の見込みとして使ってください
  矛盾の原因(must): init（order.uso:17）、assert RefundedIsCancelled（order.uso:59）、assert RefundedIsCancelled の仮定（状態 0 で P が成り立つ）（order.uso:59）、遷移（action と stuttering）（order.uso:22）
```

`ShippedIsFinal` と `PaidSettles` は、`always` の下に `always` や `eventually` が入る形です。`--unbounded` を付けても、書いたとおりの有界の検査のまま動きます。結果には、その旨の `注意:` の行が付きます（[4 章の 4.12.6](04-semantics.md)）。無界の検査が使えない要件は、段 4 の Lean で証明します。

無界の検査が言えるのは、原子の数を決めたまま、トレースの長さに上限がないことです。原子の数が増えたときのことは、何も言いません。

### 12.4.3 段 4: Lean に書き出して証明する

スコープによらない主張にするには、Lean で証明します。`uso800 lean` は、仕様を Lean のコードに書き出し、表明を `sorry` つきの定理にします。

見本の `order.uso` は、末尾に操作の発生（`pay[o]` など）を使うテストを持ちます。この形は、Lean にまだ書き出せません（`E0615`）。見本では、そのテストを、ファイルの末尾の 1 つの `test expect` にまとめ、目印のコメントを付けてあります。書き出すときは、目印から下を除いたコピーを使います。

```text
$ sed '/^\/\/ ---- ここから/,$d' order.uso > leansrc/order.uso
$ cd leansrc && uso800 lean order.uso --out ../out --plain
wrote ../out/Order.lean (theorems: 9, examples: 6, refuted: 0)
```

定理 9 個は、要件の `仕様` の列の名前と、次のように対応します。

| 要件 | Lean の定理 |
|---|---|
| REQ-ORD-01 | `twoStatuses` |
| REQ-ORD-02 | `orderWithoutItem` |
| REQ-ORD-03 | `startsPaid` |
| REQ-ORD-08 | `ShippedIsFinal`・`shippedStays` |
| REQ-ORD-09 | `PaidSettles`・`paidForever` |
| REQ-ORD-11 | `RefundedIsCancelled`（帰納法の骨組みつき）・`refundedNotCancelled` |

`is unsat` の破る例は、`m.facts → ¬ 本体` の定理になります。`is sat` の満たす例は、見つかった例を `example` として残します（反例・例の `example` は `decide` で検算されます）。

書き出したファイルを Lean に通すと、`sorry` が残っている定理が一覧になります。

```text
$ lake env lean Order.lean
Order.lean:344:8: warning: declaration uses `sorry`
Order.lean:352:8: warning: declaration uses `sorry`
Order.lean:362:8: warning: declaration uses `sorry`
Order.lean:368:8: warning: declaration uses `sorry`
Order.lean:398:8: warning: declaration uses `sorry`
Order.lean:406:8: warning: declaration uses `sorry`
Order.lean:414:8: warning: declaration uses `sorry`
Order.lean:422:8: warning: declaration uses `sorry`
Order.lean:430:8: warning: declaration uses `sorry`
Order.lean:438:8: warning: declaration uses `sorry`
```

10 件は、定理 9 個のうち 8 個と、`RefundedIsCancelled` の帰納法の骨組みの 2 つの補題（`_init`・`_step`）です。`RefundedIsCancelled` の本体は、この 2 つの補題から閉じてあります。`sorry` が 0 件になって初めて、要件が無界に証明されたと言えます。

`sorry` のままの定理は、証明されていません。いまは、`sorry` の数を uso800 が数えて報告する機能はありません。`lake env lean` の警告と、`#print axioms` で、人が確かめます（[8 章の 8.4.4](08-lean-certificate.md)）。

書き出しの詳細と、証明の書き方の例は、[8 章](08-lean-certificate.md)にあります。

### 12.4.4 段 4 の補助: 反例なしの証明書

`--certify` は、「反例なし」の答えに、証明書を付けます。Lean の検査器が、ソルバーの答えと、CNF への変換を確かめます。CaDiCaL つきのビルドで使います。

```text
$ uso800 check order.uso --cmd ShippedIsFinal --certify --plain
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
  公平性を仮定: ship（弱い・引数の組ごと）
  矛盾の原因(must): 遷移（action と stuttering）（order.uso:22）、assert ShippedIsFinal（order.uso:49）
証明書: checked（native、CNF 1 件、1953 変数・13809 節。cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査。変換の検算: 回路から作り直した CNF との一致 1/1 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Status 4, Item 2, Order 3, 10 steps の有界の検査）
```

証明書は、有界の検査の答えを疑う道です。「無界に成り立つ」とは言いません。`check inductive` と `--unbounded` でも、「反例なし」の base と step の CNF に証明書が付きます。`--unbounded` の例を見ます。

```text
$ uso800 check order.uso --cmd 2 --unbounded --certify --plain
# check RefundedIsCancelled
反例なし: どの長さのトレースでも成り立つ（k = 1。スコープ: Status 4, Item 1, Order 2, unbounded steps）
……
証明書: checked（native、CNF 2 件、118 変数・519 節 / 185 変数・801 節。cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査。変換の検算: 回路から作り直した CNF との一致 2/2 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Status 4, Item 1, Order 2, unbounded steps の有界の検査）
```

探索（`--fork`・`--new`）や `--minimize` とは組み合わせられません。詳しくは [8 章の 8.12](08-lean-certificate.md) にあります。

### 12.4.5 段 5: 実装と突き合わせる

仕様が整ったら、実装を仕様に照らします。実装の状態をログに写す関数（抽象化関数）を書き、実装が操作のたびにログを残します。手順は、[実装のずれを探す手引き](../guide/implementation-testing.md)と、[7 章](07-conformance.md)にあります。

`testgen` は、仕様から、受け入れるべき動き（accept）と、拒むべき操作（reject）を作ります。reject の理由には、`action` の名前と、偽にしたガードが出ます。

```text
$ uso800 testgen order.uso --count 2 --steps 4 --rejects 2 --plain
テストケース: accept 2 件・reject 8 件（状態遷移の仕様）
  accept-1     trace     状態 4 個: pay[o=Order$0] → cancel[o=Order$0] → refund[o=Order$0]
  accept-2     trace     状態 4 個: cancel[o=Order$0] → cancel[o=Order$1] → refund[o=Order$1]
  reject-1     step      accept-1 の状態 1（pay[o=Order$0] のあと）: status={Order$0→Paid} で pay[o=Order$0] は拒む [偽のガード: o.status = Unpaid]
……
スコープ: Status 4, Item 2, Order 2、長さ 4 状態、accept は最大 2 件（上限で止めたので、ほかにもあるかもしれません）
```

`reject-1` は、REQ-ORD-04（支払いは、未払いの注文にだけできる）の破る例を、実装に試すケースです。`action` の名前 `pay` から、表の行をたどれます。

実装が、取り消しのガードを間違えていると、`trace` が見つけます。`examples/order-impl` の実装に、わざと間違えた版（`cancel-shipped`）があります。出荷済みの注文を取り消せてしまう版です。

```text
$ order-impl random --seed 1 --bug cancel-shipped > bad.log.json
$ uso800 trace order.uso bad.log.json --plain
不一致: 遷移 2→3
  遷移 2→3: ログが示す action cancel[o = o0] では説明できません。ガードが偽です: `o.status in Unpaid + Paid`
  このとき変わった値:
    - status: o0 -> Shipped
    + status: o0 -> Cancelled
  action ごとに、合わない理由:
    cancel[o = o0]  ガードが偽です: `o.status in Unpaid + Paid`
  仕様がこの状態で許す操作（ガードを満たすもの）:
    pay[o = o1], pay[o = o2]
    cancel[o = o1], cancel[o = o2]
    実行できない action: ship, refund
調べたもの: 状態 9 個・遷移 8 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

破っているのは、`cancel` のガード（REQ-ORD-06）で、その帰結が REQ-ORD-08 です。正しい実装のログは、同じ `trace` で「適合」になります。

`trace` が調べるのは、渡したログだけです。活性（REQ-ORD-09）は、有限のログでは確かめられません。`simulate` は、仕様を乱択でたどって長いトレースを作ります。`always P` の `P` が未来の演算子を含む表明（`ShippedIsFinal`・`PaidSettles`）は、ランダムなシミュレーションでは調べず、飛ばしたと報告します。

```text
$ uso800 simulate order.uso --runs 20 --steps 12 --seed 1 --plain
反例は見つかりませんでした（乱択なので、成り立つとは言えません）
調べたこと: トレース 20 本（頼んだのは 20）・操作 延べ 55 回（1 本あたり 0〜7、上限 12）・状態 延べ 75（重複を除くと 72）
……
  飛ばした: assert ShippedIsFinal … `always P` の P が未来の演算子（……）を含むので、ランダムなシミュレーションでは調べません（……）
……
```

実装を調べた結果は、調べたケースとログについてだけです。実装全体の正しさの証明ではありません（12.6）。

### 12.4.6 段 6: 変更を管理する

仕様は、検査の結果に合わせて直されます。ここで最も危ないのは、検査を通すために、表明を弱めてしまうことです。`uso800 diff` は、2 つの仕様の `assert`・`invariant`・`init`・`fair` を比べ、強くなったか弱くなったかを分類します。

弱める例を作ります。`buggy.uso` は、見本の仕様の `cancel` のガードに `Shipped` を足した版（バグ入り）です。`ShippedIsFinal` は、反例が出ます。

```text
$ uso800 check buggy.uso --cmd ShippedIsFinal --plain
# check ShippedIsFinal
違反: ShippedIsFinal
  スコープ: Status 4, Item 2, Order 3, 10 steps（有界の検査）
  公平性を仮定: ship（弱い・引数の組ごと）

  static   items: O0=I0
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
  state 2  ship[o=O0]
           status: O0 Paid → Shipped
  state 3  cancel[o=O0]  [state 3 に戻り続ける]
           status: O0 Shipped → Cancelled

  state 2 で「all o: Order | o.status = Shipped implies always o.status = Shipped」が破れます
  （buggy.uso:49  always all o: Order | o.status = Shipped implies always o.status = Shipped）
```

ここで、バグを直さずに、表明のほうを「ずっと出荷済みか、取り消し済み」に書き換えると、検査が通ります。これは、要件 REQ-ORD-08 を黙って変えています。

```text
$ uso800 check weak.uso --cmd ShippedIsFinal --plain | head -2
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
$ uso800 diff buggy.uso weak.uso --plain
changed assert ShippedIsFinal [weaker] (要承認: assertion_weakened)
  表明が弱くなりました。検査が通りやすくなっているので、変えてよいか人が確認してください
要承認: 追加 0・削除 0・変更 1・変更なし 3。検証を弱めるおそれがあります
$ echo $?
1
```

`diff` は、弱くなったと分類し、終了コード 1（承認が要る）で知らせます。

では、成り立っている表明を書き換えたときは、どうなるでしょうか。バグのない仕様で、同じように書き換えます。

```text
$ uso800 diff core.uso core-weak.uso --plain
changed assert ShippedIsFinal [same_in_scope]
  表明の書き方が変わりましたが、既定のスコープでは同じ意味です
OK: 追加 0・削除 0・変更 1・変更なし 3。承認が要る変更はありません
$ echo $?
0
```

仕様が正しければ、「ずっと出荷済み」も「ずっと出荷済みか取り消し済み」も、同じ意味になります。`diff` は、仕様の中で、表明がどこまで強いかを SAT で比べるからです。つまり `diff` が知らせるのは、「いまの仕様では、検査が通りやすくなった」変更です。見本のバグ入りの版は、まさにそれにあたります。

`diff` の分類は、既定のスコープの中の話です。スコープの外の違いは分かりません。分類の詳細は、[6 章の 6.18](06-commands.md) にあります。

## 12.5 信頼の根のまとめ

結果を信じることは、その下にある部品を信じることです。ここまでの段で、何を信じた結果になるかを、まとめます。8.13（[信頼の根](08-lean-certificate.md)）と同じ内容を、要件から実装までの流れに並べ直したものです。

| 信じているもの | どの段で効くか | 守り |
|---|---|---|
| 要件の文と、仕様の式の意味が合っていること | 1〜2 | 満たす例・破る例、人の読み、点検役のエージェント。機械では確かめきれない |
| 仕様から回路への翻訳 | 2〜4 | 反例・例の評価器による検算、Alloy との差分テスト。`--certify` でも確かめない |
| CNF への変換・SAT ソルバー | 2 | `--certify` で、LRAT の証明と変換の検算を確かめる |
| uso800 の評価器 | 反例・例が出る段 | 毎回検算している。書き出して `decide` すれば、Lean のカーネルも検算する |
| Lean のカーネル | 4 | 証明を検査する。`sorry` が残っていないかは、人が確かめる |
| 書き出しが、仕様の意味を Lean に写していること | 4 | 反例・例の `decide` と、Lean 側のテスト。証明はしていない |
| 有界であること（スコープ・`N steps`） | 2〜5 | 結果に必ずスコープを出す。無界の検査も、原子の数は有限のまま |
| 公平性などの仮定 | 2〜4 | 結果に「公平性を仮定」と出る。仮定は人が承認する |
| 実装の状態をログに写す関数と、計装 | 5 | 部分ログ・差分テスト。写し方が間違っていれば、見つかるのは写し方のずれ |
| 変更を承認する人 | 6 | `diff` と hook が、承認が要る変更を知らせる。承認するのは人 |

8.13 の表のとおり、結果の種類で信じるものは変わります。「反例なし（有界）」は、翻訳・変換・ソルバーを信じています。`--certify` が `checked` なら、残るのは翻訳です。Lean で証明した（無界の）主張は、Lean のカーネルを信じます。

見落としやすいのは、表の最初の行です。どの検査も、仕様が要件を言い表している、という前提の上に立っています。この前提は、機械では確かめきれません。例と、人の読みと、点検役の指摘で、少しずつ確かさを上げていきます。

## 12.6 実装まで証明するには

はっきり書きます。いまの uso800 では、**実装が仕様に従うことは証明できません**。段 5 は、調べたケースとログについて確かめるテストです。

理由は 3 つあります。

- uso800 は、実装の言語（Rust・TypeScript など）を見ません。見るのは、実装が出したログだけです
- `testgen`・`trace`・`simulate` が調べるのは、有限のケースとログです。ログに現れない動きは、何も分かりません
- 実装の状態をログに写す関数（抽象化関数）は、実装の側の仕事です。写し方が間違っていても、見つかるのは写し方のずれです

「仕様が性質を満たす」ことは、段 4 で、Lean で証明できます。「実装が仕様に従う」ことは、段 5 のテストまでです。2 つをつなぐのは、仕様（`.uso`）そのものです。

証明まで進む道筋は、一般論として 2 つ考えられます。どちらも、uso800 の外の作業です。

1 つめは、実装を Lean で書く（または、実装の振る舞いを Lean で写し取る）道です。書き出した仕様の遷移の関係に対して、実装の各操作が、抽象化関数を通して、仕様の対応する `action` の関係に含まれることを証明します。初期状態が `init` を満たすことも示します。

これが示せれば、実装のどのトレースも、仕様のトレースになります（詳細化の証明）。安全性は、一般にこの道で帰納法によって導けます。活性では、公平性の仮定が実装でも成り立つことを、別に示す必要があります。

2 つめは、Rust など実装の言語の検証の道具を使う道です。実装の関数に、仕様から起こした事前条件・事後条件（契約）を付けて、証明します。道具ごとに書ける性質や、扱える言語の種類は違います。ここでは、特定の道具の機能は断定しません。使う前に、その道具が何を示せるかを確かめてください。

どちらの道でも、仕様の側を整えておくことが、近道になります。要件 ID と、仕様の宣言の名前が、1 対 1 に近い形でそろっていれば、証明の対象を選びやすくなるからです。

uso800 に足すとよい機能は、次のとおりです。**いずれも [案] で、まだ決まっていません。**

- [案] 要件 ID を、Lean に書き出す定理の名前や注釈に入れます（[草案](../spec/requirements.md)の 7 章）。いまの定理の名前は、仕様の宣言の名前です
- [案] 実装のテストのケースに、要件 ID を付けます。`testgen` の `reason` などに出す案です（同じく 7 章）
- [案] 要件ファイルを、YAML や JSON でも書けるようにします（同じく 7 章）
- [案] 詳細化の証明の足場を出します。操作ごとの「ガードと効果」の補題の雛形を、書き出した Lean に足す案です。この章の著者の発案で、草案にはまだありません

[案] は、確認の上で決めます（付録の[まだ決まっていないこと](appendix-open-questions.md)も見てください）。

## 12.7 Claude Code で回す

ここまでの流れは、Claude Code のプラグインで、会話しながら回せます。プラグインの入れ方と、MCP のツールは、[9 章](09-web-plugin.md)にあります。要件の段階には、スキル・点検役・hook の 3 つがあります。

スキル `uso800-requirements` は、「要件を整理して」「要件定義を形式にしたい」のような頼みで始まります。要件を聞き取り、種類ごとに分け、あいまいな語を言い換えます。そして、`X.requirements.md` と `X.uso` を一緒に作ります。`req_check`・`check`・`run`・`test` で確かめ、満たす例と破る例を必ず作ります。守ることは、次のとおりです。

- 有界の結果を、「要件が正しい」と言い切りません。スコープを必ず添えます
- 性質を、人の承認なしに弱めません。変えるときは `diff_spec` で強さの変化を見せます
- 要件を勝手に決めません。決まらないことは `[案]` で残して、人に聞きます
- 仮定を置いたら、一覧にして報告します

点検役のエージェント `uso800-requirements-reviewer` は、読み取り専用です。機械の検査では見つからない問題を探します。たとえば、要件の文と式の意味のずれ、操作の「変わらないこと」や 0 件のときの抜け、仮定の置きすぎ、観測できない値です。指摘は、重さ（直さないと進めない・直したほうがよい・好みの問題）をつけて返します。

hook は、`.uso` と `.requirements.md` を編集した直後（PostToolUse）と、作業を終える前（Stop）に動きます。編集は止めません。見つけた問題は、プロジェクトの根の `.uso800/issues.json` に残ります。作業を終える前に、直していない誤りや、承認が要る変更が残っていれば、1 回だけ促します（[6 章の 6.20](06-commands.md#620-hook)）。

12.4.6 の弱めた仕様を、hook に通します。一時のフォルダで `git init` し、バグ入りの `order.uso` をコミットしてから、表明を書き換えました。`$D` は、その一時のフォルダです。次の出力は、`order.uso` を編集した直後に Claude Code が hook に渡す入力を、標準入力に渡して動かしたものです。

```text
$ printf '{"hook_event_name":"PostToolUse","cwd":"%s","tool_name":"Edit","tool_input":{"file_path":"%s/order.uso"}}' $D $D | uso800 hook post-tool-use
{"hookSpecificOutput":{"additionalContext":"uso800 の点検で、次の問題が見つかりました。\n- [要承認] order.uso:48 assertion_weakened: assert ShippedIsFinal: 表明が弱くなりました。検査が通りやすくなっているので、変えてよいか人が確認してください\nエラーは直してください。「要承認」は、検証を弱めるおそれのある変更なので、直すか、人に見せて承認を得てください。","hookEventName":"PostToolUse"},"systemMessage":"uso800: 検証を弱めるおそれのある変更が 1 件あります（表明の削除・弱化、仮定の追加・強化）。内容を確かめてください: order.uso:48 assert ShippedIsFinal: 表明が弱くなりました。検査が通りやすくなっているので、変えてよいか人が確認してください"}
```

`additionalContext` は Claude に、`systemMessage` はユーザーに伝わります。問題は、`.uso800/issues.json` にも残ります。

```json
{
  "schema_version": "0.1",
  "files": {
    "order.uso": [
      {
        "code": "assertion_weakened",
        "severity": "approval",
        "line": 48,
        "message": "assert ShippedIsFinal: 表明が弱くなりました。検査が通りやすくなっているので、変えてよいか人が確認してください"
      }
    ]
  }
}
```

このまま作業を終えようとすると、Stop の hook が 1 回だけ促します。

```text
$ printf '{"hook_event_name":"Stop","cwd":"%s","stop_hook_active":false}' $D | uso800 hook stop
{"decision":"block","reason":"uso800: まだ直していない問題があります。直すか、残す理由をユーザーに伝えてください。\n- [要承認] order.uso:48 assertion_weakened: assert ShippedIsFinal: 表明が弱くなりました。検査が通りやすくなっているので、変えてよいか人が確認してください"}
```

`stop_hook_active` が `true` なら、何も出しません。同じことで止め続けないためです。注意（`warning`）だけが残っているときも、止めません。

`.uso800/` は作業用の置き場です。`.gitignore` に入れておくことを勧めます。uso800 が PATH にないときは、hook は何もしません。

プラグインの動きを確かめる評価の組は、`plugin/evals/` に置き、手元で手で回します。CI には入れません。測るのは、スキルがいろいろな言い方で発火すること、要件ファイルが決まりどおりにできること、点検役がわざと入れた不備を見つけることです。詳しくは、[草案の 6 章](../spec/requirements.md)と [9 章](09-web-plugin.md)にあります。

## 12.8 形式化の手助け

要件の文を式にするところで、いちばん起きやすい失敗は「式は検査を通るのに、要件の意味とずれている」ことです。`check` は、書いた式が仕様で成り立つかは調べますが、その式が要件の意味かどうかは調べません。`uso800 formalize` の 3 つのサブコマンドと、`req check` のヒント（`E1012`）が、ここを手伝います。決まりの全体は [`docs/spec/formalize.md`](../spec/formalize.md) にあります。

| 道具 | すること | いつ使うか |
|---|---|---|
| `formalize import` | DB のスキーマ（SQL）・JSON Schema・OpenAPI から、sig とフィールドの骨組みを作る | 既存のシステムの仕様を書き始めるとき |
| `formalize draft` | 要件の表の名前から、仕様にまだない宣言の骨組みを作る | 要件の表を書いた・足したとき |
| `req check` の `E1012` | 式にすると読み方が分かれる語（`または`・`まで`・`すぐ`・`必ず`・`同時に`・`複数`・`だけ`・`のみ`・`いつか`。法令の書き方の `又は`・`若しくは`・`直ちに`・`遅滞なく`・`以内`・`いずれか` も）を、読み方の候補つきで知らせる | 要件の文を書いたとき |
| `formalize compare` | 要件 1 つを式にした候補どうしで、答えが分かれる例を探す | 読み方で迷ったとき |

### 12.8.1 読み方が分かれる語

あいまいな語（`E1009`）は、言い換えが要ります。読み方が分かれる語（`E1012`）は、言い換えなくてかまいません。どちらの読み方で書いたかを、決めればよい語です。`examples/requirements/order.requirements.md` では、ヒントが 6 件出ます。次の出力では、そのうち 1 件だけを残しました。

```text
$ uso800 req check examples/requirements/order.requirements.md --plain
……
examples/requirements/order.requirements.md:21: info[E1012]: REQ-ORD-07: 要件の文の「だけ」は、式にすると読み方が分かれます（その条件のときにしか起こせない（ガード。条件は必要条件）・その条件なら起こせる（条件は必要十分））。どちらで書いたかを決めてください。迷うなら uso800 formalize compare で候補を比べます
……
OK: 要件 11 件、エラー 0 件、注意 0 件、ヒント 6 件
```

ヒントは、エラーや注意の数に入りません。hook も、ヒントを `.uso800/issues.json` に残しません。

### 12.8.2 解釈の分かれ目

読み方で迷ったら、読み方ごとに式の候補を書きます。`examples/formalize/lend-readings.uso` は、「貸した本は、いつか返ってくる」を 3 通りに読んだ候補です。

| 候補 | 読み方 |
|---|---|
| `Eventually` | 貸した本は、それぞれ（有限の時間のうちに）いつか返ってくる |
| `NextStep` | 貸した本は、次の状態ですぐ返ってくる |
| `EventuallyAll` | いつか、すべての本が同時に返っている状態になる |

`formalize compare` は、候補の組ごとに「A なら B」を検査し、反例（A は満たし B は満たさない例）を集めます。例ごとに、すべての候補の真偽が付きます。

```text
$ uso800 formalize compare examples/formalize/lend-readings.uso Eventually NextStep EventuallyAll --for "2 but 5 steps" --plain
……
# 例 1（真: Eventually / 偽: NextStep・EventuallyAll）
    state 0  holder: （空）
    state 1  borrow[b=B1, m=M0]
             holder: B1 （なし） → M0
    state 2  borrow[b=B0, m=M0]
             holder: B0 （なし） → M0
    state 3  giveBack[b=B1]
             holder: B1 M0 → （なし）
    state 4  borrow[b=B1, m=M0]  [このあと state 1 に戻る]
             holder: B1 （なし） → M0
  → 例 1 は、要件を満たしていますか？（はい → Eventually が残る。いいえ → NextStep・EventuallyAll が残る）

候補の意味は 3 通りに分かれます。分かれ目の例 2 個
```

例 1 は、本が 1 冊ずつ順に返るのに、全部が同時に返っている瞬間はない流れです。この例を見せて「要件を満たしていますか」と聞きます。「はい」なら、`NextStep` と `EventuallyAll` を外します。答えは人が出します。道具も Claude も、勝手に選びません。

候補がどの例でも真（`E1205`）なら、その候補は仕様の事実だけで成り立っていて、要件を何も言っていないかもしれません。どの例でも偽（`E1206`）なら、満たせる例がありません。どちらも、式の書き間違いを疑います。

結果は有界です。スコープの中で同じ意味の候補（`same_in_scope`）でも、大きいスコープでは分かれることがあります。

### 12.8.3 骨組みを作る

`formalize draft` の下書きは、書き忘れが目立つ形です。`assert` の本体は `some none`（必ず偽）で、本体を書くまで `check` が反例を出します。`test` の項目は `{ } is unsat` で、式を書くまで不合格です。仕様にもうある名前は作らないので、要件の表を足したあとに何度でも使えます。

`formalize import` は、表を sig に、外部キーを `one`・`lone` のフィールドに、値の決まった列を enum にします。数・文字列・日時の列はコメントで残します。関係の検査に要る列だけを、人が選んで足します。

プラグインのスキル `uso800-formalize` が、この流れを Claude に教えます（[9 章](09-web-plugin.md)）。

## 12.9 次に読むもの

- 手を動かす順の使い方（1 から要件ファイルを作る・指摘の直し方・Claude Code での頼み方・困ったとき）: [要件から始める使い方](../guide/requirements-howto.md)
- 要件ファイルの細かい決まり（診断の番号・終了コード・hook の入出力）: [要件の段階の草案](../spec/requirements.md)
- `req check`・`diff`・`formalize`・`hook` のコマンドの詳細: [6 章](06-commands.md)
- 形式化の手助けの決まり（候補の比べ方・下書きの形・スキーマの読み方・診断 `E12xx`）: [形式化の手助けの草案](../spec/formalize.md)
- 診断 `E10xx`・`E12xx` の一覧: [5 章](05-results.md)
- 検査の意味（スコープ・安全性と活性・公平性・無界の検査）: [4 章](04-semantics.md)
- Lean への書き出しと証明書、信頼の根: [8 章](08-lean-certificate.md)
- 実装と突き合わせる手順: [7 章](07-conformance.md)と、[実装のずれを探す手引き](../guide/implementation-testing.md)
- プラグイン・スキル・評価の組: [9 章](09-web-plugin.md)
- まだ決まっていないこと: [付録](appendix-open-questions.md)

[仕様書の目次へ戻る](README.md)
