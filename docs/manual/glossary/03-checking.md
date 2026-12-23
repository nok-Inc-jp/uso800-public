# 用語集 3: 検査の用語

`uso800 check` や `uso800 run` の結果を読むときに出てくる言葉です。「どこまで調べたのか」「なぜ反例がないのか」「反例をどう扱うのか」を説明します。

[用語集の目次へ戻る](README.md)

---

<a id="bounded"></a>

## 有界の検査（bounded checking）

> **一言で**: 「この大きさまで」とスコープを決めて、そのスコープの中のインスタンスを全部調べる検査です。スコープの外は調べません。

**たとえ**: 宝探しで「この部屋の中は、隅から隅まで探した」と言うのに似ています。宝がなければ「この部屋にはない」とは言えます。でも、隣の部屋のことは何も言えません。

```mermaid
flowchart LR
  scope["スコープを決める<br/>Order 3・Item 2・10 steps"]
  all["スコープの中のインスタンスを<br/>全部調べる"]
  found["反例あり<br/>（嘘の証拠が出る）"]
  none["反例なし<br/>（このスコープでは）"]
  out["スコープの外<br/>調べていない"]
  scope --> all
  all -- "見つかった" --> found
  all -- "見つからない" --> none
  none -. "ここから先は<br/>分からない" .-> out
```

**uso800 では**: コマンドの `for` のあとにスコープを書きます。`examples/order.uso` には、次の行があります。

```uso
check ShippedIsFinal for 3 Order, 2 Item, 10 steps
```

「Order は 3 個まで、Item は 2 個まで、[トレース](04-temporal.md#trace)の長さは `10 steps` まで」という意味です。結果には、調べたスコープが必ず出ます。

```text
$ uso800 check examples/order.uso --all --plain
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
  矛盾の原因(must): 遷移（action と stuttering）（examples/order.uso:17）、assert ShippedIsFinal（examples/order.uso:40）
……
```

遊び心ありの表示では、`-u0 嘘は見つかりませんでした（… のスコープで）`と出ます。結果 JSON の `bounds.complete` は、有界の検査ではいつも `false` です。`false` は「スコープの外までは調べていない」という意味で、「反例なし」が「このスコープでは」だと分かるようにしています。

**気をつけること**: 「反例なし」は「正しい」ではありません。スコープを広げたら反例が見つかることもあります。原子の数のスコープはそのままで、トレースの長さだけ上限をなくす検査もあります（[k-帰納法と無界の検査](#k-induction)）。

**詳しくは**: [文法 3.7 表明とコマンド](../../spec/grammar.md#37-表明とコマンド)、[スコープ](02-language.md#scope)、[ステップ数](04-temporal.md#steps)、[反例](01-basics.md#counterexample)、[小スコープ仮説](#small-scope)

---

<a id="small-scope"></a>

## 小スコープ仮説（small scope hypothesis）

> **一言で**: 「仕様の間違いは、たいてい小さなインスタンスでも起きる」という経験則です。だから、小さなスコープを全部調べれば、多くの嘘が見つかります。

**たとえ**: 玄関の鍵をかけ忘れる間違いは、家が 1 軒でも 1000 軒でも起きます。確かめるなら、1 軒で十分です。

```mermaid
flowchart TB
  big["大きなインスタンスで起きる嘘<br/>（ユーザー 1000 人・文書 1 万件）"]
  small["同じ原因を持つ小さなインスタンス<br/>（ユーザー 1 人・文書 1 件）"]
  tool["uso800 は小さなインスタンスを<br/>全部しらみつぶしに調べる"]
  hit["嘘はっけん"]
  big -- "たいてい、縮めても<br/>同じ嘘が残る" --> small
  small --> tool --> hit
```

**uso800 では**: Alloy から受け継いだ考え方です。スコープを小さく決めるので、検査が速く終わります。`examples/perm.uso` の反例を、`--minimize atoms`（[最小の反例](#minimize)）で小さくします。すると、Perm・Role・Staff・Doc が 1 つずつ（合わせて 4 つの原子）で足りることが分かります。

```text
$ uso800 check examples/perm.uso --minimize atoms --plain
# check StaffCannotReadSecret
違反: StaffCannotReadSecret
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（有界の検査）
  最適化: 最小 atoms = 4（このスコープの中で最適と確かめました。ソルバー 5 回）

  原子:
    Perm   P0
    Role   R0
    Staff  S0
    Admin  Admin
    Level  Public Internal Secret
    Doc    D0
……
```

**気をつけること**: 仮説は**保証ではありません**。たとえば、1 ずつ増えるカウンターに「7 にならない」と主張したとします。7 になるには 7 回の操作が要ります。

```uso
sig Counter { var n: one Int }
init { all c: Counter | c.n = 0 }
action inc[c: Counter] { c.n' = plus[c.n, 1] }
assert NeverSeven { always all c: Counter | c.n != 7 }
check NeverSeven for 1 Counter, 5 steps
check NeverSeven for 1 Counter, 9 steps
```

`5 steps` では反例が見つからず（`反例なし`）、`9 steps` では見つかります。原子の数は小さくても、時間の長さが足りないと嘘を見逃します。

**詳しくは**: [有界の検査](#bounded)、[調査メモ（小スコープ仮説への依存）](../../research/09-spec-impl-conformance.md)

---

<a id="sat"></a>

## 充足可能・充足不能（sat・unsat・is theorem）

> **一言で**: 条件を全部満たすインスタンスが「ある」ことを充足可能（sat）、「ない」ことを充足不能（unsat）と言います。

**たとえ**: 時間割のパズルです。全員の希望を満たす時間割が作れれば sat、どうやっても作れなければ unsat です。

```mermaid
flowchart LR
  cond["条件のかたまり<br/>（sig・invariant・<br/>調べたいこと）"]
  solver["SAT ソルバー<br/>が探す"]
  sat["sat<br/>条件を満たすインスタンスが 1 つ見つかる"]
  unsat["unsat<br/>スコープの中には 1 つもない"]
  cond --> solver
  solver -- "ある" --> sat
  solver -- "ない" --> unsat
```

uso800 のコマンドは、どれも「あるインスタンスを探す」問題に直してから解きます。何を探すかで、sat と unsat の意味が変わります。

| 書き方 | 探すインスタンス | sat のとき | unsat のとき |
|---|---|---|---|
| `run` | 条件を満たすインスタンス | 例あり | 例なし（条件が厳しすぎるかもしれません） |
| `check` | 表明を**破る**インスタンス（表明の否定を満たすインスタンス） | 反例あり（嘘） | 反例なし（このスコープでは） |
| `test expect` の `is sat` | 式を満たすインスタンス | 合格 | 不合格 |
| `is unsat` | 式を満たすインスタンス | 不合格 | 合格 |
| `is theorem` | 式の**否定**を満たすインスタンス | 不合格 | 合格 |

**uso800 では**: `check` は unsat が良い知らせ、`run` は sat が良い知らせです。逆向きなので、読み違えないようにしてください。`run` が unsat になった例を見ます。「ロールの継承は循環しない」という前提のもとで、「循環するロールがある」例を探すので、見つからず、`例なし`（unsat）になります。

```uso
sig Role { parent: lone Role }
invariant NoRoleCycle { no r: Role | r in r >> ^parent }
run Cycle { some r: Role | r in r >> ^parent } for 4
```

```text
$ uso800 run roles.uso --plain
# run Cycle
例なし（スコープ: Role 4）
  矛盾の原因(must): invariant NoRoleCycle（roles.uso:2）、run Cycle（roles.uso:3）
```

`uso800 test` の合格と不合格は、上の表のとおりです。

```text
$ uso800 test examples/perm.uso --plain
PASS  adminReadsEverything  is theorem  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4
……
PASS  cycleImpossible  is unsat  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4
……
テスト: 2 件中 2 件合格, 0 件不合格, 0 件スキップ
```

結果 JSON の `status` には、`ok`（`check` で unsat）、`violation`（`check` で sat）、`sat`・`unsat`（`run`）が入ります。

**気をつけること**: `run` が unsat のとき、CLI の終了コードは 1 です（`check` で反例が見つかったときと同じ）。条件が厳しすぎて例がない状態を、失敗として知らせるためです。

**詳しくは**: [文法 3.8 テスト](../../spec/grammar.md#38-テストforge-から)、[結果 JSON の status の一覧](../../spec/counterexample-json.md#status-の一覧)、[SAT ソルバー](05-internals.md#sat-solver)、[コマンド](02-language.md#command)、[テスト](02-language.md#test)

---

<a id="bits"></a>

## ビット幅と桁あふれ（`N bits`）

> **一言で**: 整数は、決まったビット幅（桁数）で表せる数に収まるものだけを扱います。表せる数からはみ出すことが「桁あふれ」です。

**たとえ**: 3 桁しか表示できない電卓です。999 に 1 を足すと、1000 は表示できません。表示できない結果を「答えなし」にするか、000 に戻すかを決めておく必要があります。

```mermaid
flowchart LR
  count["#Perm は 4"]
  range["3 bits で表せる整数<br/>-4 から 3 まで"]
  reject["既定（reject）<br/>未定義<br/>その式は真でも偽でもない"]
  wrap["option overflow = wrap<br/>巻き戻して -4"]
  count --> range
  range -- "4 は入らない" --> reject
  range -- "4 は入らない" --> wrap
```

**uso800 では**: スコープに `N bits` と書きます。書かなければ 4 bits です。N bits で表せる整数は、-2^(N-1) から 2^(N-1)-1 までです（3 bits なら -4〜3、4 bits なら -8〜7）。

既定では、桁あふれした式は「真でも偽でもない」扱いで、そのインスタンスは数えません。`examples/perm.uso` のコマンドは `3 bits` なので、反例の上で個数を測ると未定義になります。Perm が 4 個あって、4 は 3 bits に入らないからです。

```text
$ uso800 eval examples/perm.uso --cmd 0 --expr '#Perm' --plain
（未定義）
```

仕様の先頭に `option overflow = wrap` を足すと、巻き戻します（4 は -4 になります）。

```text
$ uso800 eval perm-wrap.uso --cmd 0 --expr '#Perm' --plain
-4
```

（`perm-wrap.uso` は、`examples/perm.uso` の先頭に `option overflow = wrap` を 1 行足して、手元で作ったものです。リポジトリにはありません。）

整数を使うコマンドの結果には、いつも注意の一行（警告 E0330）が付きます。

```text
  注意: 整数は 3 bits（-4〜3）で調べています。桁あふれするインスタンスは数えていません（桁あふれした式は、真でも偽でもない扱いです）。0 での除算・剰余も同じ扱いです。巻き戻したいときは `option overflow = wrap`
```

**気をつけること**: 桁あふれで、反例を見逃すことがあります。次の仕様は、3 bits だと「反例なし」、4 bits だと反例が見つかります。3 bits には、定数の `4` も、5 個という数も入らないからです。

```uso
sig Item {}
assert FewItems { #Item < 4 }
check FewItems for 5 Item, 3 bits    // 反例なし（見逃し）
check FewItems for 5 Item, 4 bits    // 反例あり（Item が 4 個）
```

3 bits の結果の「矛盾の原因」が `assert FewItems` だけなのも、手がかりです。3 bits では `4` が表せず、表明の式が未定義になります。そのため、表明そのものが、どんなインスタンスでも破れません（[矛盾の原因](#core)）。整数を使うときは、扱う数が収まるビット幅を選んでください。

**詳しくは**: [文法 4.3 整数](../../spec/grammar.md#43-整数)、[スコープ](02-language.md#scope)、[BitVec（Lean での整数）](06-proof.md#bitvec)

---

<a id="symmetry"></a>

## 対称性の除去（symmetry breaking）

> **一言で**: 原子の名札を付け替えただけの「同じ形のインスタンス」を 1 つにまとめて、調べる量を減らす工夫です。

**たとえ**: 赤と青の積み木を 2 つ並べるとき、「赤・青」と「青・赤」は、色の名前を入れ替えただけです。形は同じなので、片方だけ調べれば十分です。

```mermaid
flowchart LR
  a["インスタンス A<br/>N0 -> N1"]
  b["インスタンス B<br/>N1 -> N0<br/>（名札を入れ替えただけ）"]
  keep["残すのは 1 つ<br/>辞書順で最小のもの"]
  a --> keep
  b -. "同じ形なので<br/>捨てる" .-> keep
```

**uso800 では**: 既定で有効です。同じ形のインスタンスのうち、辞書順で最小のものだけを残します。答えの「ある・ない」は変わらず、調べる量だけが減ります。

測定の例です。9 羽の鳩を 8 つの穴に 1 羽ずつ入れる問題は、入れられないので充足不能（unsat）です。鳩どうし・穴どうしを入れ替えても同じ形になる組み合わせが多く、除去がよく効く問題です。解く時間は、対称性の除去を切ったときが 9.5 秒、既定（有効）では 0.006 秒でした。

効果は、インスタンスの数にも出ます。次の仕様で、Node が 3 個までのすべての例を数えます。

```uso
sig Node {}
run Some { some Node } for 3 Node
```

```text
$ uso800 run nodes.uso --next 100 --plain
……
全 3 件（これ以上ありません）
```

名札を入れ替えただけの例をまとめるので、Node が 1 個・2 個・3 個の 3 件だけです。`option symmetry = off` を仕様の先頭に足すと、どの原子が存在するかまで区別するので 7 件になります。

```text
$ uso800 run nodes-off.uso --next 100 --plain
……
全 7 件（これ以上ありません）
```

**気をつけること**:

- 原子の番号（`N0`・`N1`）には意味がありません。入れ替えても同じインスタンスです（[原子](01-basics.md#atom)）
- 辞書順で最小のインスタンスが残るので、原子の少ない（小さい）反例が出やすくなります
- `--next` で数えるインスタンスの数は、同じ形のインスタンスの分だけ減ります
- 反例の周りの探索（[インスタンスの列挙と探索](#next)）は、除去を切りません
- 名前をつけた原子（[部分インスタンス](02-language.md#inst)の `` `o1 ``）と、`example` の原子は、入れ替えの対象にしません

**詳しくは**: [文法 20.6 対称性の除去](../../spec/grammar.md#206-対称性の除去)、[Round 2 の調査（SAT への変換）](../../research/02-sat-encoding.md)、[インスタンスの列挙と探索](#next)

---

<a id="core"></a>

## 矛盾の原因（unsat core）

> **一言で**: 「反例がない」「例がない」と分かったとき、その理由になった制約を、名前と場所つきで示したものです。

**たとえ**: 時間割が作れないとき、「A さんは月曜だけ、B さんは月曜は休み、2 人は同じ時間に必要」というように、**矛盾している組み合わせだけ**を取り出して見せるようなものです。関係のない希望は外します。

```mermaid
flowchart TB
  all["すべての制約<br/>sig・フィールド・invariant・<br/>init・遷移・目標"]
  unsat["解けない（unsat）"]
  core["矛盾の原因<br/>矛盾に関わる制約だけ"]
  must["must<br/>これを外すと解ける<br/>（欠かせない原因）"]
  may["may<br/>ほかにも原因はあるが<br/>これも矛盾に入っている"]
  all --> unsat --> core
  core --> must
  core --> may
```

**uso800 では**: `check` で反例がないとき、`run` で例がないときに、「矛盾の原因」が出ます。

```uso
sig Item {}
invariant Few { lone Item }
assert AtMostTwo { #Item < 3 }
check AtMostTwo for 5 Item
```

```text
$ uso800 check core.uso --plain
# check AtMostTwo
反例なし（スコープ: Item 5, 4 bits）
  矛盾の原因(must): invariant Few（core.uso:2）、assert AtMostTwo（core.uso:3）
```

読み方は、「`invariant Few` があるから、`AtMostTwo` が破れない」です。`invariant Few` を消すと、Item が 3 個以上の反例が出ます。

- `must`: これを 1 つだけ外すとインスタンスが見つかる制約です。欠かせない原因です
- `may`: 見つけた矛盾には入っているけれど、`must` ではない制約です。ほかの制約でも同じ矛盾が起きます

`must` と `may` の例です。`core-may.uso` は、次の仕様です。

```uso
sig Item {}
invariant Needs { some Item }
invariant NoItemA { no Item }
invariant NoItemB { no Item }
assert Anything { 1 = 2 }
check Anything for 3 Item
```

```text
$ uso800 check core-may.uso --plain
# check Anything
反例なし（スコープ: Item 3, 4 bits）
  ……
  矛盾の原因(must): invariant Needs（core-may.uso:2）
  矛盾の原因(may): invariant NoItemA（core-may.uso:3）
```

- `Needs` は `must` です。`Needs` を外すと、反例が見つかります（Item が 0 個のインスタンスです）。
- `NoItemA` は `may` です。外しても、`NoItemB` が同じ矛盾を起こすからです。
- `NoItemB` も同じ理由で矛盾しますが、見つけた矛盾には入っていません。

まとまりの単位は、invariant ごと・init・遷移（action と stuttering で 1 つ）・sig ごと・フィールドごと・目標です。結果 JSON の `result.core` には、`must`・`may` と、削って最小にしたかを示す `minimal` が入ります。まとまりが 64 を超えると、最小にする処理を省きます。

**気をつけること**:

- 無界の検査（[k-帰納法](#k-induction)）と `check deadlock` は、矛盾の原因を出しません。k ごとなどの別々の問題を解くので、1 つの原因に絞れないからです
- 重い「反例なし」では、時間の多くがこの分析にかかることがあります。既定では出さず `--core` のときだけ求める案は、まだ決まっていません（[案]）
- 矛盾の原因に目標（`check` の表明）が入っていないなら、前提だけで矛盾しています（[空振り](#vacuous)）

**詳しくは**: [結果 JSON の core](../../spec/counterexample-json.md#24-core矛盾の原因)、[Round 2 の調査（コアの取り出し方）](../../research/02-sat-encoding.md)

---

<a id="vacuous"></a>

## 空振り（vacuous。警告 E0331）

> **一言で**: 前提（invariant など）だけで矛盾していて、どんな表明を書いても「反例なし」になってしまう状態です。

**たとえ**: 「入場できるのは 20 歳以上、かつ 20 歳未満」というルールがある遊園地です。誰も入れないので、「入場者は全員 100 歳以下」という主張も、必ず「守られている」ことになります。意味のない合格です。

```mermaid
flowchart TB
  inv["invariant Some: Item が 1 つ以上ある"]
  inv2["invariant None: Item が 1 つもない"]
  conflict["両方を満たすインスタンスがない"]
  any["どんな表明でも<br/>破るインスタンスがない<br/>= 反例なし"]
  warn["警告 E0331<br/>空振りです"]
  inv --> conflict
  inv2 --> conflict
  conflict --> any --> warn
```

**uso800 では**: 前提だけで矛盾している `check` に、警告 E0331 を付けます。

```uso
sig Item {}
invariant Some { some Item }
invariant None { no Item }
assert Anything { 1 = 2 }
check Anything for 3 Item
```

```text
$ uso800 check vacuous.uso --plain
# check Anything
反例なし（スコープ: Item 3, 4 bits）
  警告 [E0331] 前提（invariant など）だけで矛盾しています。この check は空振りです（どんな表明も通ってしまいます）。
  矛盾の原因(must): invariant Some（vacuous.uso:2）、invariant None（vacuous.uso:3）
……
```

「1 = 2」という明らかに嘘の表明なのに、反例なしになっています。矛盾の原因を見ると、`Some` と `None` が衝突していることが分かります。原因の欄に表明（`assert`）が入っていないのも、前提だけで矛盾している印です。

[時相](04-temporal.md#ltl)の仕様や無界の検査でも同じです。初期状態が 1 つもないときは、`result.unbounded.vacuous: true` と警告 E0331 が付きます。[公平性](04-temporal.md#fairness)の仮定だけで矛盾しているときも、E0331 が出ます。

**気をつけること**: 「反例なし」を見たら、警告が付いていないかも見てください。「例あり」を確かめる `run` を 1 つ書いておくと、仕様が空振りしていないか確かめられます（`uso800 check --all` は `check` と `run` をまとめて回します）。

**詳しくは**: [診断コードの一覧](../../spec/grammar.md#6-エラーメッセージの方針)、[矛盾の原因](#core)、[sat と unsat](#sat)

---

<a id="subterms"></a>

## 部分式の値（subterms）

> **一言で**: 破れた性質を小さな部分に分けて、それぞれが真か偽かを見せたものです。「どの項がうそ？」の手がかりになります。

**たとえ**: 試験の合計点が足りなかったとき、科目ごとの点数を見るようなものです。どの科目が足を引っ張ったかが分かります。

`examples/perm.uso` の性質は「Secret の文書なら、Staff は読めない」です。

```mermaid
flowchart TB
  root["d.level = Secret implies not canRead[s, d]<br/>全体は偽（これが破れた）"]
  a["前件: d.level = Secret<br/>真"]
  b["後件: not canRead[s, d]<br/>偽 ← ここがうそ"]
  c["canRead[s, d]<br/>真"]
  root --> a
  root --> b
  b --> c
```

前件（「ならば」の左側）は真（Secret の文書）です。後件（右側）は偽（読めてしまう）です。そのため、「ならば」の全体が偽になります。

**uso800 では**: 反例の最後に、項ごとの値が出ます。

```text
$ uso800 check examples/perm.uso --plain
……
  s = S0、d = D0 のとき StaffCannotReadSecret が成り立ちません
  部分式の値:
    真  d.level = Secret
    偽  not canRead[s, d]
    真  canRead[s, d]
  （examples/perm.uso:45  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]）
```

`--plain` なしでは、偽の項に `<-` の印が付き、「どの項がうそ？」と出ます。

選び方の決まりは次のとおりです。

- 外側の `all` を `s = S0、d = D0` のように具体的な値に当てはめたあとの式を分けます
- `and`・`or`・`implies`・`iff`・`not` の直下の項を出します。偽の項がこれらの形なら、さらに中を出します（深さ 3 まで）
- `some x | …`・比較・述語の呼び出しは、これ以上分けません
- 値が真偽でない部分式（集合・整数）は出しません。数は 30 件までです
- 項が 2 つ以上のときだけ、CLI は一覧を出します

時相の仕様では、状態ごとの値を `values_by_state` に並べます（結果 JSON の `violation.subterms`）。

```json
"subterms": [
  {
    "expr": "o.status = Shipped",
    "span": { "file": "examples/order.uso", "line": 46, "col": 29, "end_line": 46, "end_col": 46 },
    "values_by_state": [ false ]
  }
]
```

値は、同じ反例の上で `uso800 eval` が返す値と一致します。自分で確かめるには、次のようにします。

```text
$ uso800 eval examples/perm.uso --cmd 0 --expr 'canRead[S0, D0]' --plain
true
```

**詳しくは**: [結果 JSON の violation](../../spec/counterexample-json.md#23-violationなぜ反例なのか)、[評価器と検算](05-internals.md#evaluator)、[反例](01-basics.md#counterexample)

---

<a id="next"></a>

## インスタンスの列挙と探索（`--next`・fork・new）

> **一言で**: 最初のインスタンスのほかに、別のインスタンスを順に見る機能です。「どこを変えるか」を選んで、反例の周りを探すこともできます。

**たとえ**: 迷路の道順を教えてもらったあと、「別の道は？」と聞くのが `--next` です。「ここまでは同じ道で、そこから先を変えて」と頼むのが fork です。

```mermaid
flowchart TB
  anchor["元にするインスタンス（アンカー）<br/>state 0 → 1 → 2 → 3"]
  nx["--next N<br/>とにかく別のインスタンスを<br/>N 個まで"]
  fk["--fork K<br/>state 0〜K は同じ<br/>先が違う"]
  ni["--new init<br/>構造は同じ<br/>初期状態が違う"]
  nc["--new config<br/>構造（sig・フィールド）が違う"]
  nt["--new trace<br/>構造と初期状態は同じ<br/>経路が違う"]
  anchor --> nx
  anchor --> fk
  anchor --> ni
  anchor --> nc
  anchor --> nt
```

**uso800 では**: `--next N` は、最初のインスタンスを含めて N 個までの別のインスタンスを出します（前に出したインスタンスとは必ず違います）。尽きたときは、「これで全部」と知らせます。

```text
$ uso800 run nodes.uso --next 100 --plain
# run Some
例あり
……
# run Some
別の例（3/100）
……
全 3 件（これ以上ありません）
```

結果 JSON の `solution` に `index`・`of_requested`・`exhausted`（これで全部か）が入ります。

反例の周りを探す操作は 4 つあります（`check` と `run` のふつうのコマンドだけが対象で、`--anchor N` で元にするインスタンスを選べます）。

| 操作 | 同じにするところ | 変えるところ |
|---|---|---|
| `--fork K` | 状態 0〜K の全部（構造も含む） | 状態 K より先 |
| `--new init` | 構造 | 初期状態 |
| `--new config` | なし | 構造 |
| `--new trace` | 構造と初期状態 | 経路 |

`--new config` を `examples/perm.uso` に使うと、ロールの親子の関係が変わった別の反例が出ます。元は `parent R2 -> R0` で、探索の結果は `parent R2 -> R3` です。

```text
$ uso800 check examples/perm.uso --new config --plain
# check StaffCannotReadSecret
探索 [new config] インスタンス #1 から: 1/1
違反: StaffCannotReadSecret
……
    parent    R2 -> R3
……
```

- `--fork`・`--new init`・`--new trace` は、時間で変わる仕様（[時相](04-temporal.md#ltl)）だけに使えます。静的な仕様に使うと、診断 E0010 で断ります。
- `--fork K` の K は 0 以上で、状態の数より小さい値です。
- 探索の `--next M` は「新しいインスタンスを M 個」と数えます。ふつうの `--next N`（最初のインスタンスを含む）とは数え方が違います。

MCP の `explore` ツールと、ブラウザの反例のカードのボタン（fork・初期状態・構造・経路）でも、同じことができます。

**気をつけること**: 探索は、[対称性の除去](#symmetry)を切りません。名札を入れ替えただけのインスタンスは返しません。そのため、「別のインスタンスはありません」と出ても、名札を入れ替えただけのインスタンスを数えていないだけのことがあります。

例です。`examples/order.uso` の `check` と `run` を除いて、次の `run` を足します。

```uso
run BothPaid { some Order and (all o: Order | eventually o.status = Paid) } for exactly 2 Order, 1 Item, 6 steps
```

`--fork 0` で調べると、「別のインスタンスはありません」と出ます。仕様の先頭に `option symmetry = off` を足すと、O1 を先に払うインスタンスが見つかります。

**詳しくは**: [探索の操作](../../spec/explore.md#1-4-つの操作)、[結果 JSON の探索](../../spec/counterexample-json.md)、[トレース](04-temporal.md#trace)、[ラッソ](04-temporal.md#lasso)

---

<a id="minimize"></a>

## 最小の反例（`minimize`・`maximize`）

> **一言で**: 見つけた反例（や例）のうち、いちばん小さいものを探す機能です。小さいほど、人にも AI にも読みやすくなります。

**たとえ**: 荷造りで、「入れるものを減らして、もっと小さい箱に入らないか」と何度も試すのに似ています。入らなくなったら、いまの箱が最小です。

```mermaid
flowchart LR
  first["最初のインスタンスを見つける"]
  better["いまのインスタンスより<br/>真に小さいものはある？"]
  update["そのインスタンスに更新する"]
  best["なければ最適<br/>（スコープの中で）"]
  first --> better
  better -- "ある（sat）" --> update --> better
  better -- "ない（unsat）" --> best
```

**uso800 では**: コマンドの末尾に書くか、コマンドラインで指定します。

```uso
check StaffCannotReadSecret for 4, 3 bits minimize atoms
```

```text
$ uso800 check examples/perm.uso --minimize atoms --plain
# check StaffCannotReadSecret
違反: StaffCannotReadSecret
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（有界の検査）
  最適化: 最小 atoms = 4（このスコープの中で最適と確かめました。ソルバー 5 回）
……
```

目的に書けるものは次のとおりです。

- `atoms`: 存在する原子の数です（`one sig` と enum の値の専用の原子は数えません）
- 整数の式（`#Order`・`sum o: Order | o.size` など）と、集合の式（その大きさ）
- 複数の目的は、先に書いたものが優先です（`minimize #Order, #Item`）。`minimize #Order, maximize #Item` のように、向きも項目ごとに変えられます

`--maximize` は最大化です。`atoms` と整数の式のほかに、集合の式も書けます。

**気をつけること**:

- 「最小」は、いつも**調べたスコープの中**での最小です。スコープを広げれば、もっと小さい反例が見つかるかもしれません
- 時相の仕様では、先に「最短の長さ」を決めて、その長さの中で最小にします
- 「これより小さいインスタンスはない」を確かめられたときだけ、結果 JSON の `minimized.proven` が `true` になります。時間の上限（`--timeout`）で止まったときは、そこまでの最良のインスタンスを `proven: false` で返します（警告 E0902）
- `--certify`（[証明書](06-proof.md#certificate)）とは組み合わせられません（E0369）。`check deadlock`・`check inductive`・無界の検査にも付けられません（E0365）
- `--next` と組み合わせると、最適なインスタンスだけを全部数えます

**詳しくは**: [文法 22 章](../../spec/grammar.md#22-最小の反例最小の例minimizemaximizeround-26)、[結果 JSON の minimized](../../spec/counterexample-json.md#14-round-26-で足したもの最小の反例例案)、[小スコープ仮説](#small-scope)

---

<a id="deadlock"></a>

## デッドロック（`check deadlock`）

> **一言で**: 「どの操作も実行できなくなって、動きが止まってしまう状態」があるかを調べる検査です。

**たとえ**: 電車の運行で、全部の電車が信号待ちで止まったまま、誰も動けなくなる状態です。

```mermaid
flowchart LR
  s0(("state 0<br/>n = 0")) -- "inc<br/>（n が 2 未満なので<br/>実行できる）" --> s1(("state 1<br/>n = 1"))
  s1 -- "inc" --> s2(("state 2<br/>n = 2"))
  s2 -. "inc は n が 2 未満の<br/>ときだけ<br/>どの操作も実行できない" .-> stuck["行き止まり"]
```

**uso800 では**: `check deadlock for ...` と書きます。仕様の `action` が実行できる条件（**ガード**）を見て、「どの操作のガードも成り立たない状態」に、操作だけで進めるかを探します。ガードは、操作の本体のうち、`'`（次の状態）を含まない条件のことです。

```uso
sig Counter { var n: one Int }
init { all c: Counter | c.n = 0 }
action inc[c: Counter] {
  c.n < 2                          // ガード（実行できる条件）
  c.n' = plus[c.n, 1]
}
check deadlock for 1 Counter, 4 bits, 6 steps
```

```text
$ uso800 check deadlock.uso --plain
# check deadlock
デッドロック: state 2 で行き止まり
  スコープ: Counter 1, 6 steps, 4 bits（有界の検査）

  state 0  n: C0=0
  state 1  inc[c=C0]
           n: C0 0 → 1
  state 2  inc[c=C0]  [行き止まり]
           n: C0 1 → 2

  state 2 では、どの操作も実行できません
……
```

見つからなければ`デッドロックなし（スコープ: …）`と出ます。`examples/order.uso` では、注文が Shipped になると何もできなくなるので、デッドロックが見つかります。

```text
$ uso800 check examples/order.uso --cmd deadlock --plain
# check deadlock
デッドロック: state 2 で行き止まり
……
  state 2  ship[o=O0]  [行き止まり]
           status: O0 Paid → Shipped

  state 2 では、どの操作も実行できません
```

**気をつけること**:

- ガードが成り立てば、本体が矛盾していても「実行できる」と見なします（本当は実行できないのに、動けると見なす方向のずれです）。そのため、デッドロックを見逃すことがあります
- 操作が 1 つもない仕様では、state 0 を行き止まりとして出します
- Counter が 1 つもない「空のインスタンス」も候補です。先に、原子のあるトレースを探し、なければ空のトレースを探します。ガードのない `action inc[c: Counter] { c.n' = plus[c.n, 1] }` があり、`init` に `some Counter` がないとします。このとき、次のように空のインスタンスが出ることがあります

```text
# check deadlock
デッドロック: state 0 で行き止まり
  スコープ: Counter 1, 5 steps, 4 bits（有界の検査）

  state 0  n: （空）  [行き止まり]
……
```

- 結果 JSON の `status` は `deadlock` です。矛盾の原因は出しません

**詳しくは**: [文法 10 章 時相の扱い](../../spec/grammar.md#10-時相の扱いround-7-の実装)、[操作（action）](04-temporal.md#action)、[stuttering](04-temporal.md#stutter)、[トレース](04-temporal.md#trace)

---

<a id="inductive"></a>

## 帰納的な不変条件と CTI（`check inductive`）

> **一言で**: 「いつも成り立つ」性質 P が、**1 遷移ごとに守られる**かを調べる検査です。守られないとき、P が成り立つ状態から 1 遷移して P が破れる状態の組が見えます。これが CTI（counterexample to induction。帰納性の反例）です。

**たとえ**: ドミノ倒しです。「最初の 1 枚が倒れる」と「どの 1 枚が倒れても、次の 1 枚も倒れる」の 2 つが言えれば、全部倒れると分かります。`check inductive` は、後者を調べます。倒れない所（次の 1 枚が倒れない状態）を見せるのが CTI です。

```mermaid
flowchart LR
  subgraph reach["到達できる状態"]
    i0["初期状態<br/>n = 0"] -- "inc" --> i2["n = 2"] -- "inc" --> i4["n = 4"]
  end
  subgraph unreach["到達できない状態"]
    c0["n = -1<br/>P は成り立つ"] -- "inc" --> c1["n = 1<br/>P が破れる<br/>（CTI）"]
  end
```

**uso800 では**: 次の仕様で、「n は 1 にならない」を `check inductive` で調べます（2 ずつ増えるカウンターです）。

```uso
sig Counter { var n: one Int }
init { all c: Counter | c.n = 0 }
action inc[c: Counter] { c.n' = plus[c.n, 2] }
assert NotOne { always all c: Counter | c.n != 1 }
check inductive NotOne for 1 Counter, 4 bits
```

```text
$ uso800 check counter.uso --plain
# check inductive NotOne
帰納的でない: step
  スコープ: Counter 1, 4 bits（有界の検査）

  state 0  n: C0=-1
  state 1  inc[c=C0]  [P が破れる]
           n: C0 -1 → 1

  c = C0 のとき state 0 は「c.n != 1」を満たしますが、操作 inc の 1 回の遷移で state 1 で破れます。state 0 は到達できない状態かもしれません。……
```

検査は 2 段階です。

| 段階 | 調べること | 見つかったとき |
|---|---|---|
| `base` | 初期状態で P が成り立つか | 帰納的でない（`base`）。P が初期状態で破れているので、嘘の可能性が高いです |
| `step` | P を満たす**どんな**状態からでも、1 遷移しても P か | 帰納的でない（`step`） |

`step` の最初の状態は、**到達できなくてもかまいません**。上の CTI は `n = -1` で、そもそも初期状態から行けない状態です。ですから、**CTI は嘘（反例）とは限りません**。この場合は、P を強めて（成り立つ条件を足して）もう一度調べます。「n は 0 以上の偶数」に強めると、帰納的になります。

```uso
assert EvenAndNotOne { always all c: Counter | c.n >= 0 and rem[c.n, 2] = 0 }
check inductive EvenAndNotOne for 1 Counter, 4 bits
```

```text
# check inductive EvenAndNotOne
帰納的（スコープ: Counter 1, 4 bits）
  base（init なら P）と step（P を満たす状態から 1 回遷移しても P）の両方で、CTI は見つかりませんでした
  このスコープのうえでの結果です。Lean で無界に証明する前の見込みとして使ってください
……
```

**気をつけること**:

- P は「いまの状態だけ」を見る式でなければなりません（`'` や時相の演算子は使えません）。使うと型検査のエラー E0420 です
- 「スコープの中で帰納的」も[有界の検査](#bounded)の結果です。スコープの外の帰納性の証明ではありません
- `steps` は使いません（書いても無視します）
- 帰納的な不変条件は、Lean で安全性を証明するときの出発点になります（[定理と証明](06-proof.md#theorem)）

**詳しくは**: [文法 12 章 帰納性の検査](../../spec/grammar.md#12-帰納性の検査round-12-の実装)、[結果 JSON の inductive](../../spec/counterexample-json.md#25-inductivecheck-inductive-の結果)、[k-帰納法と無界の検査](#k-induction)、[安全性と活性](04-temporal.md#safety-liveness)

---

<a id="k-induction"></a>

## k-帰納法と無界の検査（`unbounded steps`・`--unbounded`・`--max-k`）

> **一言で**: トレースの長さに上限を置かず、「どんなに長く動かしても P が破れない」ことを調べる検査です。方式は k-帰納法です。

**たとえ**: ドミノ倒しの確かめ方の応用です。「最初の k 枚を実際に倒して確かめる」ことと、「k 枚続けて倒れたら、次の 1 枚も倒れる」ことを組み合わせます。k を 1、2、3 と増やして、どこかで両方が言えれば、全部倒れると分かります。

```mermaid
flowchart TB
  base["base: 長さ k までのトレースを<br/>実際に調べる<br/>（反例があれば最短のもの）"]
  step["step: どの状態も違う<br/>k+1 個のトレースで<br/>前の k 個は P、最後で P が破れる？"]
  holds["step が充足不能<br/>= どの長さでも成り立つ"]
  more["step が充足可能<br/>= k を 1 増やして<br/>やり直す"]
  limit["max_k まで来た<br/>= 未決着"]
  base --> step
  step -- "ない" --> holds
  step -- "ある" --> more
  more --> base
  more -. "上限" .-> limit
```

**uso800 では**: スコープに `unbounded steps` と書きます。コマンドラインでは `--unbounded` を付けると、使える `check` だけを無界にします。`--max-k N` は k の上限です（1〜512、既定 64）。

`examples/order.uso` の `check` と `run` を除いて、次の表明と検査を足してみます（返金できるのはキャンセルした注文だけ、という主張です）。

```uso
assert RefundOnlyCancelled {
  always all o: Order | some o.refunded implies o.status = Cancelled
}
check RefundOnlyCancelled for 2 Order, 1 Item, unbounded steps
```

```text
$ uso800 check order-unbounded.uso --plain
# check RefundOnlyCancelled
反例なし: どの長さのトレースでも成り立つ（k = 1。スコープ: Status 4, Item 1, Order 2, unbounded steps）
  base: 長さ 1 までのトレースに反例なし。step: 長さ 2 の「どの状態も違う道」で、前の 1 状態が成り立つのに最後で破れることはない
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません
```

結果は 3 通りです。

| 結果 | 意味 |
|---|---|
| `holds`（反例なし。どの長さでも成り立つ） | 原子のスコープの中で、どんな長さのトレースでも P が成り立ちます。`k` は決着した k です |
| `violated`（反例あり） | いちばん短い反例を出します |
| `undecided`（未決着） | `max_k` まで試しても決着しませんでした。長さ `max_k` までに反例がないことだけが分かります。ステータスは `resource_limit`（E0901）、終了コードは 3 です |

未決着になる例です。上の `NotOne`（2 ずつ増えるカウンター）を、`check inductive` ではなく、ふつうの `check NotOne for 1 Counter, 4 bits` で調べます。そのとき `--unbounded --max-k 3` を付けています。

```text
$ uso800 check counter-ub.uso --unbounded --max-k 3 --plain
# check NotOne
未決着: k = 3 まで。長さ 3 までのトレースでは反例なし、それより長いものは未確認
  スコープ: Counter 1, unbounded steps
  --max-k で k の上限を増やすか、不変条件（invariant）を強めてください。`check inductive` の CTI が手がかりになります
```

未決着のときは、`--max-k` を増やすか、P を強めます。`check inductive` の CTI（[帰納的な不変条件](#inductive)）が手がかりになります。

「どの 2 つの状態も違うトレース」（単純なトレース）を使うのが、k-帰納法のしかけです。状態の数は有限なので、同じ状態を通らずに続けられるトレースの長さには限りがあります。`max_k` が状態の数以上なら、必ずどちらかに決着します。

**気をつけること**:

- 無界なのは**トレースの長さだけ**です。原子の数のスコープ（`3 Proc` など）は有限のままで、`bounds.complete` も `false` です
- 使える性質は、`always P`（P は「いまの状態だけ」を見る式）と、一部の活性（`always eventually P` など）です。使えない `check` は、`--unbounded` を付けても、書いたとおりの有界の検査のままです。直接 `unbounded steps` と書いて使えないときは、`unsupported`（E0390）で断ります
- 活性の無界の検査は、既定で `auto`（まず [k-liveness](04-temporal.md#k-liveness) を k = 8 まで、決着しなければ[再帰の直径](04-temporal.md#recurrence-diameter)）という方式を使います。`--liveness k-liveness`・`--liveness recurrence-diameter` で、片方だけも選べます。後者の細かい制限（強い公平性は 4 個までなど）は、まだ決まっていません（[案]）
- 前提だけで矛盾していると、`holds` は空振りです（[空振り](#vacuous)）。結果に `vacuous: true` と警告 E0331 が付きます
- 矛盾の原因は出しません。`--certify` では、`base_1 … base_k` と `step_k` の充足不能を証明書の対象にします（[証明書](06-proof.md#certificate)）

**詳しくは**: [文法 17 章 無界の検査](../../spec/grammar.md#17-無界の検査round-17)、[結果 JSON の unbounded](../../spec/counterexample-json.md#7-round-17-で足したもの案)、[帰納的な不変条件](#inductive)、[安全性と活性](04-temporal.md#safety-liveness)、[公平性](04-temporal.md#fairness)

---

<a id="against"></a>

## 参照の仕様に対するテスト（`test --against`・`--mutants`）

> **一言で**: 自分（や AI）が書いた仕様のテストを、人が承認した「参照の仕様」でも流して、結果が食い違うかを調べる機能です。

**たとえ**: 答案の採点です。生徒が自分で書いた小テストを、先生の答えでも試してみます。結果が食い違う問題があれば、生徒の理解が先生の意図からずれている印です。

```mermaid
flowchart LR
  tests["仕様に書いたテスト"]
  spec["仕様で解く"]
  ref["参照の仕様で解く<br/>（人が承認したもの）"]
  cmp{"結果は同じ？"}
  agree["一致（agree）"]
  dis["食い違い（disagree）<br/>証拠のインスタンスつき"]
  tests --> spec --> cmp
  tests --> ref --> cmp
  cmp -- "同じ" --> agree
  cmp -- "ちがう" --> dis
```

**uso800 では**: `uso800 test 仕様.uso --against 参照.uso` で流します。対象は、`example`・`test expect`・`assert P is … Q`・`test suite for P { … }` の中のテスト 1 件ごとです。判定は 4 つです。

| 判定 | 意味 | 終了コード |
|---|---|---|
| `agree`（一致） | 両側で同じ結果 | 0 |
| `disagree`（食い違い） | 片方は通り、片方は通らない | 1 |
| `inconclusive`（決着せず） | 時間の上限などで決まらない | 3 |
| `unresolved`（実行不可） | テストが使う名前（sig・フィールド・述語など）が参照になく、参照では実行できない | 2 |

例として、`examples/perm.uso` を参照にして、仕様のほうから `invariant NoRoleCycle`（ロールの継承は循環しない）を消してみます。

```text
$ uso800 test weak.uso --against perm.uso
weak.uso のテスト 2 件を、参照の仕様 perm.uso でも流してみました
一致  adminReadsEverything  is theorem  仕様: 合格 / 参照: 合格  (49:3)
食い違い  cycleImpossible  is unsat  仕様: 不合格 / 参照: 合格  (50:3)
      このテストの式について、仕様は参照が許さないインスタンスを許しています（仕様のほうが緩い）
      証拠（仕様の側で見つかったインスタンス。仕様の仕様で検算済み）:
          原子:
            Role   R0
……
          関係:
            grants    （空）
            parent    R0 -> R0
……
一致 1 件・食い違い 1 件・決着せず 0 件・実行不可 0 件（仕様のテストそのものは 1 件合格・1 件不合格・0 件おやすみ）
```

「循環するロールはない」というテストが、仕様では通りません（`R0` が自分自身を親にしている例が証拠です）。参照では通ります。仕様が参照より緩いことが、証拠つきで分かります。

`--mutants N`（1〜200）を付けると、参照を少しだけ書き換えた「変異」を N 個作ります。仕様のテストが、その書き換えに気づく（変異を殺す）かを測ります。

```text
$ uso800 test perm.uso --against perm.uso --mutants 8 --seed 1
……
変異テスト（種 1）: 候補 30 個から 8 個を試して、1 個を殺しました（スコア 12%）
殺せなかった変異（意味が変わらない変異かもしれません）:
  #1  perm.uso:20:10  sig Doc  フィールド `level` の多重度: `one` を `lone` に変える
……
  #6  perm.uso:33:33  pred canRead  連言 `some perms[u] & d.readable` を落とす（常に真にする）
……
```

殺せなかった変異が多いなら、テストが弱いということです。`perm.uso` のテストは 2 件だけなので、スコアが低く出ています。

**気をつけること**:

- 食い違いの向きは、**そのテストの式についてだけ**の話です。仕様全体が緩い・厳しいという判定ではありません（仕様の強さの変化は `diff_spec` が調べます）
- 両側で通らないテストは「一致」です。テストの誤りは `uso800 test` が教えます
- 殺せなかった変異は、意味が変わらない変異（等価な変異）かもしれません。uso800 は等価かどうかを判定しません
- 参照が正しいことは保証しません。参照は、人が承認したものと考えます
- 仕様にだけある補助の述語・関数は、テストから使われていて、参照に同じ名前の宣言がなければ、参照に持ち込んで使います。同じ名前が参照にもあれば、参照のものを使います
- テストが使う sig・フィールド・述語などの名前が参照になく、持ち込めないときは、そのテストは `unresolved`（E0370）です

**詳しくは**: [文法 23 章 参照の仕様に対するテスト](../../spec/grammar.md#23-参照の仕様に対するテスト--against変異round-26)、[結果 JSON の against](../../spec/counterexample-json.md#15-round-26-で足したもの参照の仕様に対するテスト案)、[CLI と MCP](../../spec/mcp-cli.md)、[テスト](02-language.md#test)、[変異テスト（uso800 自身の検査）](09-selfcheck.md#mutation)

---

[用語集の目次へ戻る](README.md) ・ [← 前: 言語の用語](02-language.md) ・ [次: 時間と振る舞いの用語 →](04-temporal.md)
