# 4. 検査の意味

各コマンドが「何を、どこまで」調べるのかを説明する章です。スコープの決まり方、「反例なし」が言っていること、時間のある仕様のトレース、公平性、帰納性、無界の検査、最小の反例を扱います。入門（[2 章](02-tutorial.md)）を読み終えて、結果をどこまで信じてよいかを知りたい人に向けています。

どの項目にも、「保証すること」と「保証しないこと」を書きます。結果を読むときの、つまずきやすい所です。例の出力は、どれも実際に動かしたものです。

[仕様書の目次へ戻る](README.md)

## 4.1 コマンドが調べるもの

uso800 の検査は、いつも「ある決まった大きさ（[スコープ](glossary/02-language.md#scope)）の中で、条件を満たす[インスタンス](glossary/01-basics.md#instance)を探す」ことです。コマンドによって、探す条件が違います。

| コマンド | 探すもの | 見つかったとき | 見つからないとき |
|---|---|---|---|
| `check 表明` | 前提を守り、表明を破るインスタンス（時間のある仕様ではトレース） | 反例（`violation`） | 反例なし（`ok`） |
| `run` | 前提を守り、書いた条件も満たすインスタンス | 例（`sat`） | 例なし（`unsat`） |
| `check deadlock` | どの操作も起こせない状態に着くトレース | 行き止まり（`deadlock`） | 行き止まりなし（`ok`） |
| `check inductive 表明` | 表明を守る状態から 1 回の遷移で破れる、状態の組 | CTI（帰納的でない。4.11） | 帰納的（`ok`） |
| `check 表明 … unbounded steps` | 長さに上限のないトレースの反例 | 反例 | 成り立つ（`holds`）か、決着せず |

ここでいう**前提**は、仕様に書いた「いつも守られている」ことの全部です。

- 構造の制約: sig の継承、フィールドの型と多重度、`enum`、`one sig`
- `invariant`: すべての状態で成り立つルール
- 時間のある仕様では、`init`（状態 0 だけ）と、遷移（どれかの `action`、または何も変えない遷移）

`assert` は前提に入りません。`check` は、前提を守ったうえで表明の否定を満たすインスタンスを探します。

```mermaid
flowchart LR
  P["前提<br/>構造・invariant・init・遷移"] --> S["スコープの中の<br/>すべてのインスタンス"]
  S --> Q{"表明を破る<br/>インスタンスがあるか"}
  Q -- "ある" --> V["反例<br/>（評価器で検算してから出す）"]
  Q -- "ない" --> N["このスコープでは反例なし<br/>（スコープの外は分からない）"]
```

見つかった反例と例は、結果を出す前に、SAT ソルバーとは別の評価器で検算します。合わなければ、`internal_error` として止めます。だから、**見つかった反例・例は本物**です。反例なしや例なしは、翻訳と SAT ソルバーが正しいという前提の上の結論です。この前提を証明書で確かめる方法は、[8 章](08-lean-certificate.md)に書きます。

詳しくは、[文法の草案 3.7](../spec/grammar.md#37-表明とコマンド)と[結果 JSON の草案](../spec/counterexample-json.md)を見てください。

## 4.2 スコープの決まり方

スコープは、「sig ごとに原子を何個まで使うか」「トレースの状態を何個まで使うか」「整数を何ビットで表すか」の 3 つです。`for` のあとに書きます。書かなかった所には既定値が入ります。

### 4.2.1 既定値と書き方

| 項目 | 書き方 | 書かなかったとき |
|---|---|---|
| 原子の数 | `for 5`（全部の根の sig に 5 個まで）、`5 Node`（Node だけ） | `for` もなければ 3 |
| ちょうどの数 | `exactly 5 Node` | 数は「高々」 |
| トレースの状態の数 | `10 steps` | 10（上限は 256） |
| 整数のビット幅 | `3 bits` | 4（表せる数は -8〜7） |

`for 3 but 2 Tag` と `for 3, 2 Tag` は同じ意味です。`but` は、全体の数を決めたあとに、個別の数を書くときに使います。

数は**上限**です。`for 5` は「5 個以下」で、1 個や 0 個のインスタンスも調べます。ちょうどの数にしたいときだけ、`exactly` を付けます。

次の仕様で、スコープの書き方を試します。

```uso
sig Node { next: lone Node }
sig Leaf extends Node {}
one sig Root extends Node {}
enum Color { Red, Green, Blue }
sig Tag { color: one Color }

assert Small { #Node <= 3 }

check Small
check Small for 5
check Small for 5 Node, 2 Tag
check Small for exactly 5 Node, 2 Tag
check Small for 5 Node, 2 Leaf
check Small for 3 but 2 bits
```

6 つの `check` が調べたスコープを、結果 JSON の `bounds` で比べます。

```sh
for c in 0 1 2 3 4 5; do
  uso800 check scope.uso --cmd $c --json | jq -c '[.status, .bounds.scopes, .bounds.exact]'
done
```

```text
["ok",{"Node":3,"Color":3,"Tag":3},["Color"]]
["violation",{"Node":5,"Color":3,"Tag":5},["Color"]]
["violation",{"Node":5,"Color":3,"Tag":2},["Color"]]
["violation",{"Node":5,"Color":3,"Tag":2},["Node","Color"]]
["violation",{"Node":5,"Color":3,"Tag":3,"Leaf":2},["Color"]]
["ok",{"Node":3,"Color":3,"Tag":3},["Color"]]
```

読み方です。

- 1 つめ: 何も書かないので、`Node`・`Tag` は 3 個までです。`Color` は `enum` なので、値の数の 3 個ちょうど（`exact` に入ります）です。この大きさでは `#Node <= 3` がいつも成り立つので、反例はありません
- 2 つめ: `for 5` で `Node` と `Tag` が 5 個までです。`Node` が 4 個のインスタンスが見つかり、反例になります
- 3 つめ: `Tag` だけ 2 個に絞っても、`Node` は 5 個まで調べます
- 4 つめ: `exactly 5 Node` は `exact` に `Node` を足します。これは「5 個ちょうど」の意味です
- 5 つめ: 子の sig（`Leaf`）にも数を付けられます。結果の `scopes` に `Leaf` が足されます
- 6 つめ: `2 bits` だけを変えても、原子の数のスコープは 1 つめと同じです

結果の `bounds.complete` は、有界の検査ではいつも `false` です。「全部を調べたわけではない」という印です。

### 4.2.2 親子の sig

`extends` の木では、根の sig だけが原子の置き場（プール）を持ちます。子の sig は、親の置き場の原子の一部を使います。

- 根の sig の数は、書いていなければ `for` の数（なければ 3）です。子の sig は、書いていなければ数の制限なしで、親の置き場いっぱいまで使えます
- 兄弟の sig は、原子を共有しません。`abstract` な親は、子の和とちょうど同じ原子を持ちます
- 子の sig に数を付けると、子の原子はその数まで（`exactly` ならちょうど）になります
- `sig B in A`（部分集合の sig）には数を付けられません。付けると `E0310` です。親に数を付けてください

上の `scope.uso` では、`Leaf` と `Root` も `Node` の置き場の原子です。`Node 5` は「`Node` と、その子の `Leaf`・`Root` を合わせて 5 個まで」という意味です。

### 4.2.3 `one sig`・`lone sig`・`enum`

次の sig は、数が決まっています。数を書くとエラーや食い違いになります。

| 宣言 | 原子の数 | 数を書いたとき |
|---|---|---|
| `one sig Root` | ちょうど 1 | 2 以上は `E0310` |
| `lone sig` | 高々 1 | 上限としてそのまま書ける |
| `some sig` | 1 以上 | 0 は `E0310` |
| `enum Color { … }` | 値の数ちょうど | 値の数と違えば `E0310` |

`one sig` と `enum` の値は、置き場の中に専用の原子を持ちます。たとえば `Node` の置き場には、`Root` の専用の原子が入っています。

置き場の大きさは、書いた数と、置き場に入る専用の原子の数（`one sig` と `enum` の値の数）を比べて、大きいほうです。書いた数が小さいときは、黙って広げます。

```uso
sig Node { next: lone Node }
sig Leaf extends Node {}
one sig Root extends Node {}

run Zero { some Leaf } for 0 Node
```

`Node` に 0 個と書いても、`Root` の専用の原子があるので、置き場は 1 個になります。

```sh
uso800 run pool.uso --json | jq -c '.status, .bounds.scopes'
```

```text
"unsat"
{"Node":1}
```

`Root` で置き場がいっぱいなので、`Leaf` のある例は作れません（`unsat`）。数を少なく書いたことは、エラーになりません。結果の `bounds` を見て、実際の数を確かめてください。

詳しくは、[文法の草案 3.1 と 9 章](../spec/grammar.md#9-型検査での細かい扱いround-6-の実装)を見てください。

### 4.2.4 `inst` との関係

[`inst`](glossary/02-language.md#inst) は、sig やフィールドの一部の値を先に決めて探す機能です。決めた原子は、スコープの数より優先されます。食い違いは、黙って直さずに `E0361` で止めます。

| 場合 | 扱い |
|---|---|
| 根の sig に `=`（ちょうど）・`in`（上界）がある | 置き場は、書いた原子の数。数を書いていなければ `inst` が勝つ |
| 上のとき、数を書いていて合わない | `E0361` |
| 上界がなく、原子を名指しだけする | `max(スコープの数, one sig の数 + 名指しした数)` に広げる |
| 数を書いていない根の sig | 既定（`for N`、なければ 3）に従う |

結果の `bounds.scopes` と `bounds.exact` は、`inst` で書き換えたあとの大きさです。`bounds.inst` に、`inst` の名前と、名前を付けた原子が付きます。

```uso
sig Node { next: lone Node }
sig Leaf extends Node {}
one sig Root extends Node {}

inst Two { Node = `n1 + `n2 + Root }

run Named { some Leaf } for 3 but inst Two
```

```sh
uso800 run inst.uso --json | jq -c '[.status, .bounds.scopes, .bounds.exact, .bounds.inst]'
```

```text
["sat",{"Node":3},["Node"],{"name":"Two","atoms":["n1","n2"],"sigs":["Node"],"fields":[]}]
```

`Node` は `` `n1 ``・`` `n2 ``・`Root` の 3 個ちょうどで、`exact` に入ります。

`for exactly 4 Node, inst Two` のように食い違う数を書くと、`E0361` で止まります。

メッセージは「inst は Node を 3 個の原子に決めていますが、スコープは exactly 4 です。数を 3 にしてください」です。`check inductive` と `unbounded steps` には、`inst` を付けられません（`E0364`）。詳しくは、[文法の草案 20 章](../spec/grammar.md#20-部分インスタンスinstround-26)を見てください。

### 4.2.5 整数のビット幅と桁あふれ

整数は、`N bits` で決めたビット幅で表せる数だけを使います。4 bits なら -8〜7 です。整数を使う結果には、必ず注意の行が付きます。

ビット幅で表せる数を超える計算は、**桁あふれ**です。既定では、桁あふれしたインスタンスは「満たさない」扱いで、探す対象から外れます。

```uso
assert Grows { all n: Int | plus[n, 1] > n }
check Grows for 3 bits
```

（`ovf.uso`）

```text
# check Grows
-u0 嘘は見つかりませんでした（3 bits のスコープで）
  矛盾の原因: assert Grows（ovf.uso:1）
  （整数の注意）整数は 3 bits（-4〜3）で調べています。桁あふれするインスタンスは数えていません（桁あふれした式は、真でも偽でもない扱いです）。0 での除算・剰余も同じ扱いです。巻き戻したいときは `option overflow = wrap`
```

`n = 3` のとき `plus[3, 1]` は 4 で、3 bits では表せません。そのインスタンスは数えないので、反例なしです。ファイルの先頭に `option overflow = wrap` を書くと、桁あふれを巻き戻します（3 の次は -4）。`plus[3, 1]` が -4 になるので、`n = 3` が `Grows` の反例として見つかります。

`#X`（要素の数）も整数です。**スコープの上限の数が幅の最大値を超える**と、`#X` を使う式が桁あふれします。たとえば既定の 4 bits（最大 7）で `for 8 Case` と書くと、`#Case` は最大 8 になりえて、`#Case >= 3` のような式は、`Case` が 8 個のインスタンスでは真でも偽でもない扱いになります。結果は変わりません（意味は上のとおりです）が、性質が黙って成り立たなくなるので、uso800 は警告 `E0332` を出します。メッセージには、直し方（`for 8 Case, 5 bits`）が付きます。

```text
  警告 [E0332] スコープの上限だと `#Case` は最大 8 個になりえますが、整数は 4 bits で 7 までしか表せません。…幅を上げてください（`for … , 5 bits`）
```

警告が出るのは、`#` の中身が sig・`+`・`&`・`-` だけの式で、その上限の数が幅の最大値を超えるときです（`inst`・`--inst-from` の原子の数で置き場が広がるときも同じ）。それ以外の式（`#(x.f)` など）は調べません。

`plus`・`minus`・`mul`・`sum` が桁あふれするインスタンスや、幅に入らない整数のリテラル（9 bits で `c.n >= 300` と書くなど）を含む式を数えないせいで、「反例なし」が反例を見落とすこともあります（リテラルは Round 78 の B61 で、警告の対象に足した）。たとえば `--inst-from` で渡した日数の差（`minus[a.n, b.n]`）が 7 bits の最大値 63 を超える反例は、数えないので見えません。これも意味は変えませんが、uso800 は警告 `E0333` を出します。整数の演算を使う `check` が「反例なし」のときだけ、幅を 1 つずつ上げて（`bits` の 2 つ先まで、どれも桁あふれは数えないまま）解き直し、反例が出る最小の幅を、メッセージに書きます。確認に使う時間は、もとの検査と同じだけです（最低 0.5 秒で、もとの検査が 1 秒を超えたときは確認しません）。衝突の数の上限や時間で決着しなければ、何も付きません。

```text
  警告 [E0333] 整数は 4 bits で調べていて、整数の演算（`plus`・`minus`・`mul`・`sum`）や、幅に入らない整数のリテラルが桁あふれするインスタンスは数えていません。この「反例なし」は、桁あふれのせいで反例を見落としているかもしれません（`5 bits` に上げると、反例が出ます）。幅を上げてください（`for … , 5 bits`）
```

幅を上げて変わるのは、桁あふれだけではありません（`all i: Int | …` の `Int` も広がります）。そのため、文面は「かもしれません」にしてあります。確認の求解を足すので、`--no-overflow-check`（MCP は `no_overflow_check: true`）で止められます（`--no-vacuity` では止まりません）。確認の上限は時間でなく、衝突の数ともとの検査の大きさなので、機械の速さで警告が出たり出なかったりすることはありません（同じ入力なら、どの機械でも同じです）。利用者の `--timeout` は、その外側の上限として効きます。`option overflow = wrap` のときや、`plus`・`minus`・`mul`・`sum` を使わないときは、確認しません。見つからなければ、何も付きません。

幅を上げた回路が大きすぎて（原子の数の上限 E0901）、確認そのものが動かないときも、警告 `E0333` を出します（Round 62）。確認できなかったので、反例が隠れているかどうかは分かりません。それでも黙ると、利用者は「反例なし」を信じてしまいます。そこで、確かめようとした幅と、そのとき整数が占める原子の数を書き、「隠しているかもしれません」と知らせます。`mul` の積が幅に入らないインスタンスは、全部が数えられず、結論が一度も評価されません（このときの「反例なし」はとくに危ういです）。

```text
  警告 [E0333] 整数は 9 bits で調べていて、…。桁あふれで反例を見落としていないかを、幅を `10 bits` に上げて解き直して確かめようとしましたが、整数が原子を 1024 個占めて回路の大きさの上限（E0901）を超え、確かめられませんでした。この「反例なし」は、桁あふれのせいで反例を隠しているかもしれません。確かめるには、スコープを小さくするか、整数の演算の式（`mul` など）を、積が 9 bits に入るように直してください
```

`Int` は、どの式でも幅の全部の整数の集合です。`run {}` のように整数を使わないコマンドのインスタンスの上で、`uso800 eval` や MCP の `eval` に `Int` を使う式を書いても、`check` と同じ答えになります（`#Int`・`all x: Int | …`・`some x: Int | …`）。以前は空の集合として評価していました（docs/bugs.md の B25）。

**保証すること**: 結果の `bounds` に、実際に調べたスコープが出ます。書き忘れた所が既定値で補われても、`bounds` を見れば分かります。`inst` との食い違いは、黙って直さずエラーにします。

**保証しないこと**: スコープの外は何も言えません。たとえば `#Node <= 3` は、`Node` を 3 個までに絞ったスコープでは反例が出ません。`for 5` にして初めて反例が出ます。整数は、既定では桁あふれするインスタンスを見ません。桁あふれが問題になる仕様では、`option overflow = wrap` でも調べてください。

## 4.3 有界の検査と反例なしの意味

`check` の「反例なし」は、「スコープの中のすべてのインスタンスで、表明が成り立つ」という意味です。これを[有界の検査](glossary/03-checking.md#bounded)といいます。

言えることと言えないことを、はっきり分けます。

| 結果 | 言えること | 言えないこと |
|---|---|---|
| 反例あり | その表明は、この仕様では成り立たない | 見つかった反例が、いちばん小さいとは限らない（4.13） |
| 反例なし | このスコープの中では、表明は成り立つ | スコープを広げても成り立つか。仕様が正しいか |
| 例あり | 前提と条件を同時に満たすインスタンスがある | その例が、書き手の意図に合っているか |
| 例なし | このスコープの中には、そのような例がない | 仕様が矛盾しているか。スコープを広げれば例が出るか |

数が「上限」なので、スコープを大きくすると、小さいスコープで調べたインスタンスも含まれます。`exactly` を付けた sig は別で、その数にぴったり固定されます。

反例なしを読むときは、[小さなスコープの仮説](glossary/03-checking.md#small-scope)が支えになります。仕様の誤りの多くは、小さなインスタンスで見つかるという経験則です。ただし、これは経験則であって、保証ではありません。4.2.1 の `Small` の例のように、スコープの端で初めて破れる表明もあります。

`run` の例なしは、「その条件を満たすインスタンスがない」だけです。前提が矛盾しているのか、条件が厳しすぎるのか、スコープが小さすぎるのかは、これだけでは分かりません。矛盾の原因（4.5）と空振りの警告（4.6）が手がかりになります。

**保証すること**: 反例・例は本物です（評価器で検算します）。反例なしと例なしは、書いたスコープの中の結論です。

**保証しないこと**: スコープの外のことは言えません。仕様が書き手の意図に合っているかも、保証しません。

## 4.4 対称性の除去

[対称性の除去](glossary/03-checking.md#symmetry)は、「原子の名前を入れ替えただけのインスタンス」を 1 つにまとめる工夫です。名前を入れ替えても、仕様の式は何も変わらないので、同じ形のインスタンスを何度も調べる必要はありません。

次の仕様の例を数えます。

```uso
sig Person { friend: lone Person }
run { all p: Person | some p.friend } for exactly 2 Person
```

`--next 100` で、見つかる例を全部出します。

```sh
uso800 run sym.uso --next 100 --plain | grep -E 'friend|全|別の'
```

```text
    friend  P0 -> P1, P1 -> P0
別の例（2/100）
    friend  P0 -> P1, P1 -> P1
別の例（3/100）
    friend  P0 -> P0, P1 -> P1
全 3 件（これ以上ありません）
```

ファイルの先頭に `option symmetry = off` を書くと、対称性の除去を止められます。

```text
    friend  P0 -> P0, P1 -> P1
別の例（2/100）
    friend  P0 -> P1, P1 -> P1
別の例（3/100）
    friend  P0 -> P1, P1 -> P0
別の例（4/100）
    friend  P0 -> P0, P1 -> P0
全 4 件（これ以上ありません）
```

違いは 1 件です。`P0 -> P1, P1 -> P1` と `P0 -> P0, P1 -> P0` は、`P0` と `P1` の名前を入れ替えると同じ形です。どちらも、一方の人だけが自分を友だちにしています。除去が有効なら、このうち辞書順で最小の 1 つだけが残ります。

uso800 の除去は、隣り合う原子の入れ替えを調べ、先頭の 20 セル（関係の 1 つ 1 つの真偽の欄）までしか比べない方式です。そのため、完全ではありません。同じ形のインスタンスが重なって残る場合はありますが、**漏れる**ことはありません。

**保証すること**: 除去の有無で、「反例あり・なし」「例あり・なし」の答えは変わりません。名前を入れ替えて移りあうインスタンスのうち、少なくとも 1 つは必ず残ります。

**保証しないこと**: `--next` で数えた件数は、除去ありのほうが少なくなります。「条件を満たすインスタンスの総数」ではありません。同じ形のインスタンスが全部まとめられる、ということも保証しません。

詳しくは、[文法の草案 3.8 のオプション](../spec/grammar.md#38-テストforge-から)と、決定事項の Round 8 を見てください。

## 4.5 矛盾の原因

「反例なし」や「例なし」のとき、uso800 は矛盾の原因（unsat core）を出します。どの宣言が「反例なし」に効いたかを、名前と位置で示すものです（[矛盾の原因](glossary/03-checking.md#core)）。

```uso
sig User { boss: lone User }

invariant NoSelfBoss    { no u: User | u.boss = u }
invariant NoSelfBossToo { all u: User | u.boss != u }
invariant AtMostOneBoss { all u: User | lone u.boss }   // 関係ない

assert NobodyIsOwnBoss { no u: User | u.boss = u }
check NobodyIsOwnBoss for 3
```

```text
# check NobodyIsOwnBoss
-u0 嘘は見つかりませんでした（User 3 のスコープで）
  矛盾の原因: assert NobodyIsOwnBoss（core.uso:7）
  ほかに関わりうるもの: invariant NoSelfBoss（core.uso:3）
```

JSON では、`result.core` に `must`・`may`・`minimal` が入ります。

```sh
uso800 check core.uso --json | jq -c '.result.core | {must: [.must[].decl], may: [.may[].decl], minimal}'
```

```text
{"must":["assert NobodyIsOwnBoss"],"may":["invariant NoSelfBoss"],"minimal":true}
```

3 つの言葉の意味です。

矛盾の組み立ては、複数ありえます。たとえば、同じことを言う宣言が 2 つあれば、どちらでも矛盾を作れます。

- `must`: 矛盾のどの組み立てにも必ず入る宣言です。外すと、反例が出ます
- `may`: 見つけた 1 つの最小の矛盾には入っているが、必ずは入らない宣言です。ほかの宣言が代わりになれます
- `minimal`: 1 つずつ外して確かめる最小化をしたかどうかです。原因が 64 個を超えると、最小化を省いて `false` になります

この例では、`NoSelfBoss` と `NoSelfBossToo` は同じことを言っています。どちらか 1 つがあれば、反例なしに十分です。それで `NoSelfBoss` は `may` に出て、`NoSelfBossToo` は出てきません。`AtMostOneBoss` は関係がないので、出ません。

矛盾の原因は、次の単位でまとめて示します。

| `kind` | 単位 |
|---|---|
| `invariant` | `invariant` 1 つ |
| `init` | `init` |
| `transition` | 遷移（`action` と stuttering で 1 つ） |
| `sig`・`field` | sig・フィールドの宣言（多重度・継承） |
| `fairness` | 公平性の仮定（4.9） |
| `goal` | `assert` や `run` の条件 |

原因が出るのは、有界の `check` が `ok`、`run` が `unsat` のときです。`check deadlock`、無界の検査（4.12）には、原因は出ません。長さを 1 つずつ増やして解く問題の寄せ集めで、1 つの原因にならないからです。

**保証すること**: `must` の宣言を外すと、必ず反例が出ます。原因に出ていない宣言を全部外しても、反例なしは変わりません。

**保証しないこと**: `may` に出なかった宣言も、不要とは言えません。代わりになる宣言が別にあるだけです。原因は、見つけた 1 つの最小の矛盾です。可能な原因の一覧ではありません。

## 4.6 空振り

前提だけで矛盾していると、どんな表明も「反例なし」になります。これが**空振り**です（[空振り](glossary/03-checking.md#vacuous)）。uso800 は、前提だけで矛盾していることに気づくと、警告 `E0331` を出します。

```uso
sig User { boss: lone User }

invariant HasUsers { some User }
invariant NoBoss { no u: User | some u.boss }
invariant EveryoneHasBoss { all u: User | some u.boss }

assert NobodyIsOwnBoss { no u: User | u.boss = u }
check NobodyIsOwnBoss for 3
```

```text
# check NobodyIsOwnBoss
-u0 嘘は見つかりませんでした（User 3 のスコープで）
  -_- 空振り注意！ 前提（invariant など）だけで矛盾しています。この check は空振りです（どんな表明も通ってしまいます）。
  矛盾の原因: invariant HasUsers（vac.uso:3）、invariant NoBoss（vac.uso:4）、invariant EveryoneHasBoss（vac.uso:5）
```

終了コードは `0` のままです。警告であって、エラーではありません。矛盾の原因は、前提の中の、矛盾にかかわった `invariant` を示します。ここでは「ユーザーがいる」「誰にも上司がいない」「全員に上司がいる」の 3 つが同時には成り立ちません。

時間のある仕様では、公平性の仮定と `N steps` が、トレースを 1 つも作れなくする場合も、空振りです。

```text
# check Done
-u0 嘘は見つかりませんでした（Pos 2・Flag 2・Gate 1・4 steps のスコープで）
  公平性を仮定しています（公平なトレースだけを調べました）: openDoor（弱い・引数の組ごと）、closeDoor（弱い・引数の組ごと）、go（強い・引数の組ごと）
  -_- 空振り注意！ 前提（invariant など）だけで矛盾しています。この check は空振りです（どんな表明も通ってしまいます）。
  矛盾の原因: init（gate.uso:6）、遷移（action と stuttering）（gate.uso:8）、公平性の仮定（fair action）（gate.uso:8）
```

これは 4.9 の `gate.uso` です。`4 steps` では、公平な操作の組み合わせが輪を作るには状態が足りません。`5 steps` にすると、警告が消えます。

無界の検査でも、前提だけで矛盾していると `result.unbounded.vacuous: true` と `E0331` が付きます。

**保証すること**: `E0331` が出たら、その `check` は何も確かめていません。前提を見直してください。

**保証しないこと**: `E0331` が出ないことは、`check` が意味のあることを確かめた、という保証ではありません。`all x: A | …` の `A` が空のときのように、表明のほうが自明に真になる場合は、`E0331` では検出しません。`run { some A }` のように、例が作れることを別に確かめてください。

表明が `P implies Q` の形のときだけは、「反例なし」のあとで、前提 `P` が同じスコープで成り立つかを確かめます。`always (P implies Q)` や `all x: A | P implies Q` も同じです。

一度も成り立たなければ、`implies` は常に真で、`check` は何も調べていません。警告 `E0353` と、結果の `vacuity` が付きます（[5.2.9](05-results.md)）。

前提が成り立つインスタンスがあっても、**前提に出てくる sig が空のインスタンスでしか成り立たない**ことがあります。全称の量化子は、対象が空なら真だからです。その sig に原子が 1 つでもあると前提は偽になり、`check` は、原子のある実行を何も調べていません。この場合は、別の警告 `E0354` と、`vacuity` の `only_when_empty`（空のときだけ成り立つ sig の名前）が付きます。

典型は、`all disj a: A, b: A | …` のように `disj` を宣言の途中に書く書き間違いです。`a = b` の組が残って、前提がいつも偽になります。`disj` が 1 つの変数だけの宣言に付くと、警告 `E0319` も出ます。止めたいときは `--no-vacuity` です。

## 4.7 時間のある仕様のトレース

`var` と `action` のある仕様では、検査の対象がインスタンスからトレースに変わります。トレースは、状態を順に並べたものです（[トレース](glossary/04-temporal.md#trace)）。

### 4.7.1 状態と遷移

状態は、`var` のフィールドと `var sig` の値の組です。`var` のないフィールドと sig は、トレース全体で同じ値です（構造）。

トレースの条件は、次の 3 つです。

- 状態 0 で `init` が成り立つ
- すべての状態で、構造の制約と `invariant` が成り立つ
- となり合う状態の間の遷移は、「どれかの `action` を、どれかの引数で起こす」か、「何も変えない」のどちらか

`action` の本体で触れなかった `var` は、変わりません。引数の `x` に `x.f'` と書いたときは、`f` の `x` から始まる組だけが自由になります。ほかの組は変わりません（[フレーム条件](glossary/04-temporal.md#frame)）。それ以外の形で `f'` に触れると、「残りの部分が決まっていないかもしれません」という警告 `E0410` が出ます（`all s: T | s.f' = e` と `all m: T - n | m.f' = m.f` の 2 つの形は、全部が決まると分かるので出ません。3.10.1 節）。

何も変えない遷移（[stuttering](glossary/04-temporal.md#stutter)）は、既定で許されます。「しばらく誰も何もしない」を表すためです。許さないと、行き止まりの状態から先の無限のトレースが作れなくなり、`eventually` の検査が空振りで通ってしまいます。`option stutter = off` で禁止できます。

### 4.7.2 N steps とラッソ

`N steps` は、トレースの状態の数の上限です。遷移の数ではありません。`5 steps` なら、状態 0〜4 の 5 個までです。

トレースは無限に続く振る舞いを表したいので、最後の状態の次は、どこかの状態へ戻ります。この形を[ラッソ](glossary/04-temporal.md#lasso)といいます。

```mermaid
flowchart LR
  s0["state 0"] --> s1["state 1"] --> s2["state 2"] --> s3["state 3"]
  s3 -->|"戻り先（loop_to = 2）"| s2
```

state 0 から state 1 までは一度しか通りません。state 2 と state 3 は、永遠に繰り返す**輪**です。戻り先が `loop_to` で、最後の状態から戻るときの遷移は `loop_action` に入ります。

`N steps` で調べるのは、N 個以下の状態で表せるラッソすべてです。stuttering を許していれば、短いトレースの最後で何もせずに止まり続けることで、N 個より短いトレースも表せます。

反例と例が見つかったときは、短い長さから探し直して、いちばん短いトレースを出します。`bounds.steps` は、**調べようとした N** のままです。トレースの状態の数は、それより短いことがあります。

```uso
enum Status { Unpaid, Paid, Shipped }
sig Order { var status: one Status }

init { all o: Order | o.status = Unpaid }

action pay[o: Order]  { o.status = Unpaid  o.status' = Paid }
action ship[o: Order] { o.status = Paid    o.status' = Shipped }

run Shipped2  { some o: Order | eventually o.status = Shipped } for exactly 1 Order, 2 steps
run Shipped3  { some o: Order | eventually o.status = Shipped } for exactly 1 Order, 3 steps
run Shipped10 { some o: Order | eventually o.status = Shipped } for exactly 1 Order, 10 steps
```

```sh
uso800 run steps.uso --cmd 0 --plain
uso800 run steps.uso --cmd 1 --plain
uso800 run steps.uso --cmd 2 --json | jq -c '.bounds.steps, (.result.trace.states | length), .result.trace.loop_to, .result.trace.loop_action'
```

```text
# run Shipped2
例なし（スコープ: Status 3, Order 1, 2 steps）
  矛盾の原因(must): init（steps.uso:4）、遷移（action と stuttering）（steps.uso:6）、run Shipped2（steps.uso:9）
# run Shipped3
例あり
  スコープ: Status 3, Order 1, 3 steps（有界の検査）

  state 0  status: O0=Unpaid
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
  state 2  ship[o=O0]  [state 2 に戻り続ける]
           status: O0 Paid → Shipped

  例の値: o = O0
10
3
2
{"name":"stutter"}
```

注文が出荷されるまでに、`pay`、`ship` の 2 回の遷移が要るので、状態は 3 個です。2 steps では例が作れません。10 steps と書いても、出てくるトレースは 3 個の状態で、最後の状態（state 2）が自分に戻ります（`loop_action` は stuttering）。

invariant は、すべての状態で成り立ちます。量化子の定義域（`all o: Order` の `Order`）は、その状態で決まります。`init` が課されるのは、状態 0 だけです。

**保証すること**: 見つかった反例・例は、評価器が検算した本物のトレースです。最短のものを出します。反例なしは、N 個以下の状態で表せる、すべてのラッソに反例がない、という意味です。

**保証しないこと**: N より長い状態が要る反例は、見つけません。「`N steps` で反例なし」は、「どんなに長くても成り立つ」とは違います。それを調べるのが 4.12 の無界の検査です。

詳しくは、[文法の草案 3.6 と 10 章](../spec/grammar.md#10-時相の扱いround-7-の実装)を見てください。

## 4.8 安全性と活性

時間のある表明は、2 種類に分かれます（[安全性と活性](glossary/04-temporal.md#safety-liveness)）。

| 種類 | 言っていること | 例 | 反例の形 |
|---|---|---|---|
| 安全性 | 悪いことは起きない（`always P`） | 出荷されることはない | 有限の道。悪いことが起きた状態まで |
| 活性 | 良いことはいつか起きる（`eventually P`） | いつか支払われる | 輪。輪の中では、良いことが永遠に起きない |

2 つの表明で、違いを見ます。

```uso
assert NeverShipped   { always all o: Order | o.status != Shipped }
assert EventuallyPaid { all o: Order | eventually o.status = Paid }

check NeverShipped   for 1 Order, 10 steps
check NeverShipped   for 1 Order, 2 steps
check EventuallyPaid for 1 Order, 10 steps
```

```text
# check NeverShipped
0o0 嘘はっけん！ NeverShipped は守られていません
  スコープ: Status 3・Order 1・10 steps（有界の検査です）

  state 0  status: O0=Unpaid
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
  state 2  ship[o=O0]  ← ここから state 2 に戻り続けます
           status: O0 Paid → Shipped

  state 2 で「all o: Order | o.status != Shipped」が破れます
  （safe.uso:9  assert NeverShipped   { always all o: Order | o.status != Shipped }）
# check NeverShipped
-u0 嘘は見つかりませんでした（Status 3・Order 1・2 steps のスコープで）
  矛盾の原因: init（safe.uso:4）、遷移（action と stuttering）（safe.uso:6）、assert NeverShipped（safe.uso:9）
# check EventuallyPaid
0o0 嘘はっけん！ EventuallyPaid は守られていません
  スコープ: Status 3・Order 1・10 steps（有界の検査です）

  state 0  status: O0=Unpaid  ← ここから state 0 に戻り続けます

  O0 は Paid にならないまま、state 0 以降を繰り返します
  （safe.uso:10  assert EventuallyPaid { all o: Order | eventually o.status = Paid }）
```

安全性の反例は、悪いことが起きる状態までの有限の道です。最後の状態の「戻り先」は、形をそろえるための stuttering で、反例の本質ではありません。

活性の反例は、輪が本体です。state 0 で「何もしない」を永遠に繰り返すと、`Paid` にならないままです。2 つめの `check` は、2 steps では `NeverShipped` が破れる状態（出荷済み）まで届かないので、反例なしになります。N が小さいと、安全性の反例も見逃します。

活性は、輪の長さにも左右されます。リポジトリの `crates/uso800-core/tests/liveness/counter_stop.uso` は、4 ビットのカウンタが 12 で止まる仕様です。この仕様の 4 つの `check` から、`Return`（「いつか 0 に戻る」）の 3 つの結果を抜き出します。

```sh
uso800 check counter_stop.uso --all --plain
```

```text
# check Return
違反: Return
  スコープ: S 1, unbounded steps（原子は有界、トレースの長さは無制限。recurrence-diameter、反例は状態 13 個）
  公平性を仮定: inc（弱い・引数の組ごと）
  …
# check Return
反例なし（スコープ: S 1, 12 steps）
  公平性を仮定: inc（弱い・引数の組ごと）
  警告 [E0331] 前提（invariant など）だけで矛盾しています。この check は空振りです（どんな表明も通ってしまいます）。
  …
# check Return
違反: Return
  スコープ: S 1, 13 steps（有界の検査）
  公平性を仮定: inc（弱い・引数の組ごと）
  …
```

「0 に戻ってくる」という活性は、13 状態の輪でしか破れません。`12 steps` では、公平なトレースが 1 つも作れません。空振り（`E0331`、4.6 を見てください）の「反例なし」になります。`13 steps` と無界の検査（4.12）では見つかります。

**保証すること**: 反例は、安全性でも活性でも本物のトレースです。

**保証しないこと**: 有界の検査の「反例なし」は、活性ではとくに弱い結論です。反例の輪が N 個の状態に収まらなければ、見逃します。

## 4.9 公平性

「実行できる操作は、いつか実行される」という仮定を、**公平性**といいます（[公平性](glossary/04-temporal.md#fairness)）。何も起きない stuttering のトレースを、反例から外すために使います。

### 4.9.1 書き方と種類

`action` の前に付けます。

```uso
fair action pay[o: Order] { … }               // 弱い公平性（引数の組ごと）
strong fair action ship[o: Order] { … }       // 強い公平性（引数の組ごと）
fair any action serve[p: Proc] { … }          // 弱い公平性（操作全体）
strong fair any action serve[p: Proc] { … }   // 強い公平性（操作全体）
option fairness = off                          // 公平性をすべて外す
```

| 種類 | 輪の上での条件 |
|---|---|
| 弱い | 輪の上に、実行できない状態か、実行した状態が 1 つはある |
| 強い | 輪の上に実行できる状態があるなら、実行した状態も 1 つはある |

弱い公平性は、「ずっと実行できるのに、一度も実行されない」を禁じます。強い公平性は、「実行できる状態が繰り返し現れるのに、一度も実行されない」を禁じます。

「実行できる」は、`action` の**ガード**（本体のうち、`'` も時相の演算子も含まない条件）で決めます。ガードが成り立っても、本体が矛盾して実行できない `action` を公平にすると、公平なトレースが 1 つもなくなります。そのときは空振りの警告（4.6）が出ます。

### 4.9.2 弱いと強いの違い

次の仕様で、扉が開閉を繰り返し、扉が開いているときだけ `go` が起こせます。

```uso
enum Pos { Open, Closed }
enum Flag { No, Yes }

one sig Gate { var door: one Pos, var done: one Flag }

init { Gate.door = Closed and Gate.done = No }

fair action openDoor[g: Gate]  { g.door = Closed  g.door' = Open }
fair action closeDoor[g: Gate] { g.door = Open    g.door' = Closed }
fair action go[g: Gate]        { g.door = Open    g.done' = Yes }

assert Done { eventually Gate.done = Yes }

check Done for 5 steps
```

`go` を弱い公平性（`fair`）にすると、反例が出ます。

```text
# check Done
0o0 嘘はっけん！ Done は守られていません
  スコープ: Pos 2・Flag 2・Gate 1・5 steps（有界の検査です）
  公平性を仮定しています（公平なトレースだけを調べました）: openDoor（弱い・引数の組ごと）、closeDoor（弱い・引数の組ごと）、go（弱い・引数の組ごと）

  state 0  door: Gate=Closed
           done: Gate=No
  state 1  openDoor[g=Gate]  ← このあと state 0 に戻って繰り返します
           door: Gate Closed → Open

  Done が成り立たないトレースが見つかりました（2 状態、state 0 から繰り返し）
  （gate.uso:12  assert Done { eventually Gate.done = Yes }）
```

扉は開いたり閉じたりします。`go` を起こせるのは、扉が開いた一瞬だけです。「ずっと実行できる」わけではないので、弱い公平性は `go` を一度も起こさないことを許します。

`go` を `strong fair`（強い公平性）にすると、反例が消えます。

```text
# check Done
-u0 嘘は見つかりませんでした（Pos 2・Flag 2・Gate 1・5 steps のスコープで）
  公平性を仮定しています（公平なトレースだけを調べました）: openDoor（弱い・引数の組ごと）、closeDoor（弱い・引数の組ごと）、go（強い・引数の組ごと）
  矛盾の原因: 公平性の仮定（fair action）（gate.uso:8）、assert Done（gate.uso:12）
  ほかに関わりうるもの: init（gate.uso:6）、遷移（action と stuttering）（gate.uso:8）
```

扉が何度も開く以上、強い公平性は `go` がいつか起きることを求めます。なお、`4 steps` では、同じ仕様が空振りになります（4.6）。`option fairness = off` を足すと、公平性は無視されます。仕様を書き換えずに、その実行だけ外したいときは、`--no-fairness`（`check`・`run` が対象で、MCP の `check` は `no_fairness: true`）を付けます。`option fairness = off` と同じ効き目で、結果の公平性の一覧（`bounds.fairness`）は出ません。「何もしない」トレース（state 0 に戻り続ける 1 状態の輪）が、反例に戻ります。

### 4.9.3 引数の組ごとと `any`

`fair action turnOn[l: Lamp]` は、ランプごとに公平です。どのランプにも、いつか順番が回ります。`fair any action` は、操作全体で 1 つの公平性です。どれか 1 つのランプに順番が回ればよく、片方のランプだけが動き続けてもかまいません。

```uso
enum Mode { Off, On }
sig Lamp { var mode: one Mode }

init { all l: Lamp | l.mode = Off }

fair action turnOn[l: Lamp]  { l.mode = Off  l.mode' = On }
fair action turnOff[l: Lamp] { l.mode = On   l.mode' = Off }

assert EveryLampBlinks { all l: Lamp | always eventually l.mode = On }
check EveryLampBlinks for exactly 2 Lamp, 6 steps
```

引数の組ごとのときは、反例なしです。

```text
# check EveryLampBlinks
-u0 嘘は見つかりませんでした（Mode 2・Lamp 2・6 steps のスコープで）
  公平性を仮定しています（公平なトレースだけを調べました）: turnOn（弱い・引数の組ごと）、turnOff（弱い・引数の組ごと）
  矛盾の原因: 公平性の仮定（fair action）（lamp.uso:6）、assert EveryLampBlinks（lamp.uso:9）
  ほかに関わりうるもの: init（lamp.uso:4）、遷移（action と stuttering）（lamp.uso:6）
```

2 つの `fair action` を `fair any action` に変えると、片方のランプしか点かない反例が出ます。

```text
# check EveryLampBlinks
0o0 嘘はっけん！ EveryLampBlinks は守られていません
  スコープ: Mode 2・Lamp 2・6 steps（有界の検査です）
  公平性を仮定しています（公平なトレースだけを調べました）: turnOn（弱い・操作全体）、turnOff（弱い・操作全体）

  state 0  mode: L0=Off  L1=Off
  state 1  turnOn[l=L0]  ← このあと state 0 に戻って繰り返します
           mode: L0 Off → On

  l = L1 のとき state 0 で「eventually l.mode = On」が破れます
  （lamp.uso:9  assert EveryLampBlinks { all l: Lamp | always eventually l.mode = On }）
```

引数の組ごとにできるのは、引数がすべて `one`（既定）のときです。`set`・`lone`・`some` の引数がある `action` は、`fair any` だけ使えます。本体に時相の演算子がある `action` は、公平にできません（`E0422`）。

**重さ（Round 64）**: 引数の組ごとの公平性は、組の数だけ公平性の条件を課します。`v: Int` のような整数の引数は組が 2^bits 個あるので、その分だけ求解が重くなります。ある事例の例では、`fair any action` の約 5 倍の時間がかかりました。回路と CNF の大きさはほぼ同じで、増えるのは求解の時間です。意味が違うので（組ごとは「どの値にも順番が回る」、`fair any` は「どれかの値に回ればよい」）、uso800 は縮めません。操作全体で公平ならよいときは `fair any action` にしてください。組が 8 個以上の整数の引数には、警告 `E0424` が付きます。

### 4.9.4 どのコマンドに効くか

| コマンド | 公平性 |
|---|---|
| 時相の `check`・`run`（`N steps`） | 効く。公平なトレースだけを調べる |
| 活性の無界の検査 | 効く |
| 安全性の無界の検査 | 使わない（警告 `E0423`）。安全性は到達できる状態だけを調べるため |
| `check deadlock`・`check inductive`・静的なコマンド | 効かない |

公平性を仮定したコマンドの結果には、`bounds.fairness` が付きます。CLI にも「公平性を仮定しています」と必ず出ます。

**保証すること**: 公平性を仮定した結果は、公平なトレースだけを調べています。出てきた反例は、評価器が公平性まで検算しています。

**保証しないこと**: 実装が本当にその公平性を満たすかどうかは、仕様の外の話です。公平性は、仕様を書く人の仮定です。`E0331` が出たら、公平性が強すぎてトレースが 1 つもなくなっている可能性があります。

詳しくは、[文法の草案 18 章](../spec/grammar.md#18-公平性round-17)を見てください。

## 4.10 デッドロック

`check deadlock` は、「どの操作も起こせない状態」に着くトレースを探します（[デッドロック](glossary/03-checking.md#deadlock)）。

```uso
check deadlock for 1 Gate, 6 steps
```

```text
# check deadlock
-u0 行き止まりは見つかりませんでした（Pos 2・Flag 2・Gate 1・6 steps のスコープで）
```

2 章の `order.uso` では、注文を支払って出荷すると、行き止まりになります。

```text
# check deadlock
0o0 行き止まりはっけん！ 何もできない状態があります
  スコープ: Status 4・Item 1・Order 2・8 steps（有界の検査です）

  static   items: O0=I0
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
  state 2  ship[o=O0]  ← ここで行き止まり（どの操作も実行できません）
           status: O0 Paid → Shipped

  state 2 では、どの操作も実行できません
```

調べ方は、次のとおりです。

- 道は、`action` だけで進む有限の道です。stuttering は、道を作るためには使いません
- 「操作を起こせる」は、ガード（本体のうち、`'` と時相の演算子を含まない条件）が成り立つことです。ガードが成り立っても、本体が矛盾する `action` は「起こせる」と見なします
- 判定がずれる向きは 1 つだけです。本当は行き止まりなのに、「起こせる」と判定します。逆（行き止まりでないのに行き止まりと判定すること）はありません
- まず、操作の引数に使う原子（たとえば注文）が 1 個以上ある道を探します。見つからなければ、原子が 0 個の道も探します。「注文が 0 個」という自明な行き止まりを、先に出さないためです
- `action` が 1 つもない仕様では、state 0 を行き止まりとして出します
- 引数のない操作（`action a { some Dev }`）では、この「原子が 1 個以上」の探し方が効きません。行き止まりが、sig が空（原子が 0 個で、スコープは 1 以上）のインスタンスだったときは、警告 `E0355` が付き、`invariant { some Dev }` を足すと原子のある行き止まりだけを探せます
- 公平性は関係しません。`check deadlock` は有限の道だけを見るからです

行き止まりは、バグとは限りません。「注文が完了した」という正常な終わりも、行き止まりとして出ます。それが困るかどうかは、仕様を書く人が決めます。

**保証すること**: 見つかった行き止まりは、`action` だけで着く状態で、ガードを満たす操作が 1 つもない状態です。

**保証しないこと**: 「行き止まりなし」は、`N steps` までの道だけの結論です。ガードだけで「起こせる」と見なすので、本体が矛盾していて実際には起こせない状態を、行き止まりとして出しません。

## 4.11 帰納性

`check inductive` は、「表明が帰納的か」を調べます（[帰納性](glossary/03-checking.md#inductive)）。表明は `always P` の形で、`P` は今の状態だけを見る式でなければなりません（`'` も時相の演算子も使えません）。

2 つの問題を、`base`、`step` の順に解きます。

| 段階 | 調べること | 見つかったら |
|---|---|---|
| `base` | `init` を満たす状態で、`P` が破れる | 帰納的でない。初期状態で `P` が破れる |
| `step` | `P` を満たす（到達できるとは限らない）状態から、1 回の遷移で `P` が破れる | 帰納的でない。CTI（counterexample to induction） |

どちらも見つからなければ、「このスコープで帰納的」です。

```uso
enum PState { Idle, Wait, Crit }

sig Proc { var st: one PState }
one sig Lock { var holder: lone Proc }

init {
  all p: Proc | p.st = Idle
  no Lock.holder
}

action request[p: Proc] {
  p.st = Idle
  p.st' = Wait
}

action acquire[p: Proc, l: Lock] {
  p.st = Wait
  no l.holder
  p.st' = Crit
  l.holder' = p
}

action release[p: Proc, l: Lock] {
  p.st = Crit
  l.holder = p
  p.st' = Idle
  no l.holder'
}

// 同時に Crit にいるのは 1 つの Proc だけ
assert Mutex {
  always (all p, q: Proc | (p.st = Crit and q.st = Crit) implies p = q)
}

// 強めた性質: Crit にいる Proc は、必ずロックを持っている
assert MutexStrong {
  always (
    (all p, q: Proc | (p.st = Crit and q.st = Crit) implies p = q)
    and (all p: Proc | p.st = Crit implies Lock.holder = p)
  )
}

check Mutex for 3 Proc, 8 steps
check inductive Mutex for 3 Proc
check inductive MutexStrong for 3 Proc
```

最初の `check` は、8 steps までの反例なしです。

```text
# check Mutex
-u0 嘘は見つかりませんでした（PState 3・Proc 3・Lock 1・8 steps のスコープで）
  矛盾の原因: init（mutex.uso:6）、遷移（action と stuttering）（mutex.uso:11）、assert Mutex（mutex.uso:32）
```

ところが、`check inductive Mutex` は CTI を見つけます。

```text
# check inductive Mutex
帰納的ではありません（CTI はっけん）: Mutex（step）
  スコープ: PState 3・Proc 3・Lock 1（有界の検査です）

  state 0  st: P0=Crit  P1=Wait
           holder: （空）
  state 1  acquire[p=P1, l=Lock]  ← ここで性質が破れます
           st: P1 Wait → Crit
           holder: Lock （なし） → P1

  p = P0、q = P1 のとき state 0 は「(p.st = Crit and q.st = Crit) implies p = q」を満たしますが、操作 acquire の 1 回の遷移で state 1 で破れます。state 0 は到達できない状態かもしれません。Mutex が帰納的でないことは嘘（反例）とは限らず、P を強めると帰納的になることがあります
  （mutex.uso:32  always (all p, q: Proc | (p.st = Crit and q.st = Crit) implies p = q)）
```

state 0 では、P0 が `Crit` にいるのに、ロックの持ち主がいません。`init` から作ってこの状態に着くことは、ありません。それでも `Mutex` だけでは、この状態を排除できないので、帰納的ではありません。

```mermaid
flowchart LR
  R["到達できる状態"] --> B["到達できない状態<br/>（CTI の state 0）<br/>P は成り立つ"]
  B -->|"1 回の遷移"| X["P が破れる状態"]
```

**CTI は、反例とは限りません**。`P` が到達できる状態ではいつも成り立っていても、到達できない状態から `P` が破れる場合もあります。そのときは、`P` に条件を足して強めます。`MutexStrong` は、「Crit にいる Proc はロックを持つ」を足したものです。

```text
# check inductive MutexStrong
帰納的です！（PState 3・Proc 3・Lock 1 のスコープで）
  base（init なら P）と step（P を満たす状態から 1 回遷移しても P）の両方で、CTI は見つかりませんでした
  このスコープのうえでの結果です。Lean で無界に証明する前の見込みとして使ってください
  矛盾の原因: init（mutex.uso:6）、assert MutexStrong（mutex.uso:37）、assert MutexStrong の仮定（状態 0 で P が成り立つ）（mutex.uso:37）、遷移（action と stuttering）（mutex.uso:11）
```

`base` で CTI が見つかったときは、`init` が `P` を満たしていないので、嘘の可能性が高いです。たとえば `init` で全員を `Crit` にすると、「帰納的ではありません（CTI はっけん）: Mutex（base）」と出て、state 0 の時点で破れます。結果には「init が P を満たさないので、P は本当に成り立たないのかもしれません」という注意が付きます。

`check inductive` では、`steps` を使いません（書いても無視します）。`inst` も付けられません（`E0364`）。`step` は任意の状態から始まるためです。

**保証すること**: 「帰納的」は、このスコープの中で `base` と `step` の両方の CTI がない、という意味です。Lean で無界に証明する見込みが立ちます。見つかった CTI は、評価器が検算した本物です。

**保証しないこと**: 帰納的であることは、スコープの外の証明ではありません。帰納的でなくても、嘘（反例）だと決まったわけではありません。到達できる状態では、いつも成り立っている場合があるからです。

詳しくは、[文法の草案 12 章](../spec/grammar.md#12-帰納性の検査round-12-の実装)を見てください。

## 4.12 k-帰納法と無界の検査

`N steps` で調べるのは、N 個以下の状態のトレースだけです。トレースの長さに上限を置かずに安全性を調べるのが、**無界の検査**です。スコープに `unbounded steps` を書くか、CLI で `--unbounded` を付けます。

`mutex.uso` の最後に、次の 2 行を足します。

```uso
check Mutex for 3 Proc, unbounded steps
check MutexStrong for 3 Proc, unbounded steps
```

無界なのは、**トレースの長さだけ**です。原子のスコープ（`3 Proc`）は、有限のままです。「Proc が何個でも」ではありません。結果の `bounds.complete` も `false` です。

### 4.12.1 k-帰納法

安全性（`always P`）は、k-帰納法で調べます（[k-帰納法](glossary/03-checking.md#k-induction)）。`k = 1, 2, …` の順に、2 つの問題を解きます。

| 段階 | 道 | 見つかったら |
|---|---|---|
| `base_k` | `init` から始まる、長さ `k` のトレース | `P` が破れる反例。k を小さい順に試すので、最短 |
| `step_k` | `init` を課さない、長さ `k + 1` の「どの状態も違う道」。最初の `k` 状態で `P`、最後で `¬P` | 決着せず。`k + 1` へ |

```mermaid
flowchart LR
  subgraph base["base_k"]
    direction LR
    i["init"] --> b1["P"] --> b2["P"] --> bk["……（長さ k まで）"]
  end
  subgraph step["step_k"]
    direction LR
    t1["P"] --> t2["P"] --> tk["P"] --> tn["P が破れる"]
  end
```

`base_k` が反例を見つければ、そこで終わりです。`step_k` が充足不能（そのような道がない）なら、「どの長さでも成り立つ」と決着します。

この論法が正しい理由は、次のとおりです。`P` が破れる状態に着けるとして、`init` から破れるまでの最短の道を考えます。

1. 最後の状態以外では、`P` が成り立ちます。もっと手前で破れるなら、そちらが最短だからです
2. 同じ状態を 2 度通りません。通れば近道があります
3. したがって、最後の `k + 1` 個の状態は、`step_k` の条件を満たす道になります

`step_k` が充足不能なら、そのような最短の道は `k` 個の状態より短く、`base_k` までがすでに調べています。

状態の数は有限なので、「どの状態も違う道」は状態の数より長くなれません。`k` が十分大きければ、必ず決着します。実際には、`k` の上限（既定 64）で止めます。

### 4.12.2 結果の 3 通り

| `verdict` | `status` | 意味 |
|---|---|---|
| `holds` | `ok` | スコープの中で、どんな長さのトレースでも成り立つ |
| `violated` | `violation` | 反例。いちばん短いもの |
| `undecided` | `resource_limit`（`E0901`） | `k` の上限まで決着せず |

先の `Mutex` と `MutexStrong` を、無界で調べます。

```text
# check Mutex
-u- どんなに長いトレースでも、嘘は見つかりません！（k = 4 で決着。PState 3・Proc 3・Lock 1・unbounded steps のスコープで）
  base: 長さ 4 までのトレースに反例なし。step: 長さ 5 の「どの状態も違う道」で、前の 4 状態が成り立つのに最後で破れることはない
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません

# check MutexStrong
-u- どんなに長いトレースでも、嘘は見つかりません！（k = 1 で決着。PState 3・Proc 3・Lock 1・unbounded steps のスコープで）
  base: 長さ 1 までのトレースに反例なし。step: 長さ 2 の「どの状態も違う道」で、前の 1 状態が成り立つのに最後で破れることはない
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません
```

`Mutex` は `k = 4` まで要りました。帰納的でない性質を、道の長さで補っているからです。帰納的な `MutexStrong` は、`k = 1` で決着します。性質を強めると、小さい k で決着します。

`acquire` の `no l.holder`（空いているときだけ取れる）を消した仕様では、反例が出ます。

```text
# check Mutex
0o0 嘘はっけん！ Mutex は守られていません
  スコープ: PState 3・Proc 3・Lock 1・unbounded steps（原子の数は有界、トレースの長さは無制限の検査です。最短の反例は状態 5 個）

  state 0  st: P0=Idle  P1=Idle
           holder: （空）
  state 1  request[p=P0]
           st: P0 Idle → Wait
  state 2  request[p=P1]
           st: P1 Idle → Wait
  state 3  acquire[p=P1, l=Lock]
           st: P1 Wait → Crit
           holder: Lock （なし） → P1
  state 4  acquire[p=P0, l=Lock]  ← ここから state 4 に戻り続けます
           st: P0 Wait → Crit
           holder: Lock P1 → P0

  state 4 で「(all p, q: Proc | (p.st = Crit and q.st = Crit) implies p = q)」が破れます
```

### 4.12.3 決着しないとき

`k` の上限を小さくすると、決着しません。

```sh
uso800 check mutex.uso --cmd 3 --max-k 2
echo "exit=$?"
```

```text
# check Mutex
決着がつきませんでした（k = 2 まで試しました）
  長さ 2 までのトレースには、嘘は見つかっていません。もっと長いトレースのことは、まだ分かりません
  スコープ: PState 3・Proc 3・Lock 1・unbounded steps
  --max-k で k の上限を増やすか、不変条件（invariant）を強めてください。`check inductive` の CTI が手がかりになります
exit=3
```

「決着がつきませんでした」は、「成り立つ」とも「破れる」とも言っていません。分かっているのは、長さ 2 までのトレースに反例がないことだけです。対処は次のとおりです。

- `--max-k N` で上限を増やす（1〜512）
- `invariant` を足して、性質を強めます。`check inductive` の CTI が、何を足すかの手がかりになります
- スコープ（原子の数）を小さくする

### 4.12.4 活性の無界の検査

次の 4 つの形の活性も、無界で調べられます。`always eventually P`、`eventually P`、`eventually always P`、`always (P implies eventually Q)` です。`P`・`Q` は、今の状態だけを見る式です。公平性は、仮定として使います（4.9）。

この節では、方式を**再帰の直径**（recurrence diameter）に選んで（`--liveness recurrence-diameter`）説明します（[再帰の直径](glossary/04-temporal.md#recurrence-diameter)）。既定は `auto`（4.12.6）で、答えと反例は同じですが、成り立つ活性は k-liveness で先に示すことがあり、そのときは出力の説明の行（`base:`・`道:`）が k-liveness のものに変わります。`k = 1, 2, …` の順に、次の 2 つを調べます。

- 状態 `k` 個の輪つきのトレース（ラッソ）の反例があるか
- `init` から始まる、どの状態も違う、`k + 1` 個の状態の道があるか

4.12.1 と同じ考え方で、同じ状態を 2 度通る輪は縮められます。そのため、後者の道がなくなれば、これより長い反例はなく、決着します。

2 章の `order.uso` の `pay` と `ship` に `fair` を付けます。末尾には、次の 2 つの表明と `check` を足します。


```uso
assert AllEnd     { eventually (all o: Order | o.status in Shipped + Cancelled) }
assert AllShipped { eventually (all o: Order | o.status = Shipped) }

check AllEnd     for 2 Order, 1 Item, unbounded steps
check AllShipped for 2 Order, 1 Item, unbounded steps
```

```text
# check AllEnd
-u- どんなに長いトレースでも、嘘は見つかりません！（k = 17 で決着。Status 4・Item 1・Order 2・unbounded steps のスコープで）
  base: 状態 17 個までの輪つきのトレース（公平なものだけ）に反例なし。道: 初期状態から始まる「どの状態も違う道」は、18 状態では作れないので、これより長い反例は縮められる
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません

# check AllShipped
0o0 嘘はっけん！ AllShipped は守られていません
  スコープ: Status 4・Item 1・Order 2・unbounded steps（原子の数は有界、トレースの長さは無制限の検査です。最短の反例は状態 2 個）
  公平性を仮定しています（公平なトレースだけを調べました）: pay（弱い・引数の組ごと）、ship（弱い・引数の組ごと）

  static   items: O0=I0
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  cancel[o=O0]  ← ここから state 1 に戻り続けます
           status: O0 Unpaid → Cancelled

  AllShipped が成り立たないトレースが見つかりました（2 状態、state 1 から繰り返し）
```

`AllEnd` は、`k = 17` まで要りました。反例と無関係な状態が多いと、道の最大の長さまで調べないと決着しないからです。`--liveness recurrence-diameter --max-k 8` にすると、決着しません。既定の `auto` なら、k-liveness が先に示します（4.12.6）。

```text
# check AllEnd
決着がつきませんでした（k = 8 まで試しました）
  長さ 8 までのトレースには、嘘は見つかっていません。もっと長いトレースのことは、まだ分かりません
  スコープ: Status 4・Item 1・Order 2・unbounded steps
  活性の無界の検査は、初期状態から始まる「どの状態も違う道」の最大の長さまで調べると決着します。--max-k で上限を増やすか、スコープ（原子の数）を小さくしてください
```

### 4.12.5 k-liveness

決着を速くする方式が、k-liveness です（[k-liveness](glossary/04-temporal.md#k-liveness)）。既定の `auto`（4.12.6）が先に試すので、ふつうは何も付けなくても使われます。k-liveness だけで調べたいときは、`--liveness k-liveness` を付けます。反例の輪の上で、公平な操作が何回までしか実行できないかに上限をつけ、「輪が作れない」という安全性の問題として調べる方式です。

```sh
uso800 check order.uso --cmd AllEnd --max-k 8 --liveness k-liveness
```

```text
# check AllEnd
-u- どんなに長いトレースでも、嘘は見つかりません！（k = 8 で決着。Status 4・Item 1・Order 2・unbounded steps のスコープで）
  k-liveness: 反例の条件（公平なまま、監視がずっと真）が続く間に、公平性の証拠が 1 周する回数は 7 回を超えない（深さ 8 の k-帰納法）。回数に上限があるので、輪は作れず、反例はない
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません
```

出力の「監視」は、反例の条件（たとえば `eventually P` の破れなら「`P` がずっと偽」）が続いているかを追う補助の印です。

同じ `--max-k 8` で、再帰の直径だけでは決着しなかった `AllEnd` が、k-liveness では決着しました。反例は、いつも輪つきの探索から出るので、形も長さも同じです。強い公平性の対象が 4 個を超える仕様には使えません（`E0390`）。

### 4.12.6 自動の方式（`--liveness auto`）

再帰の直径は、状態が多いと 1 回の求解が極端に重くなります。たとえば、独立に動く旗が 5 つ（状態が 32 通り）の仕様では、k が 40 を超えたあたりから急に遅くなり、既定の `--max-k`（64）に届く前に止まって見えます。k-liveness なら k = 1 で示せる仕様です。どちらの方式が効くかを先に知るのは難しいので、既定の `--liveness auto` は次の順で試します。まず k-liveness を k = 8 まで試し、決着しなければ再帰の直径に進みます（Round 45 で、既定を再帰の直径から `auto` に変えました）。

```sh
uso800 check flags.uso --unbounded
```

答え（成り立つか、反例があるか、いちばん短い反例の長さ）は、どの方式でも同じです。結果 JSON の `unbounded.method` には、決着をつけた方式が出ます。上限は時間ではなく k なので、同じ入力には同じ結果になります。再帰の直径だけを選んで（`--liveness recurrence-diameter`）`--max-k` まで決着しなかったときは、出力に `--liveness auto` を勧める一文が付きます。止まって見えるときは `--timeout SEC` で止められます。

### 4.12.6 使えない形

無界の検査を使えるのは、次のときだけです。使えないときは、`unsupported`（`E0390`）で、理由を並べて断ります。

- 表明が、上の安全性か活性の形で、`P`・`Q` に `'`・時相の演算子・過去の演算子・操作の発生を含まない
- `invariant` と `init` が、今の状態だけを見る
- `action` の本体が、1 回の遷移の関係（時相の演算子を含まない）
- `option stutter = off` でない（`action` があるとき）

CLI の `--unbounded` は、使える `check` だけを無界にします。使えないものは、書いたとおりの有界の検査のままです。そのときは、結果に `注意: --unbounded を頼まれましたが、…有界で調べました` の行が付きます（[5.2.9](05-results.md)）。

**保証すること**: `holds` は、原子のスコープの中で、どんな長さのトレースでも成り立つ、という意味です。`violated` の反例は、いちばん短いものです。

**保証しないこと**: 原子の数が増えたときのことは、何も言いません。`undecided` は、成り立つとも破れるとも言いません。証明書を付けても、「どの状態も違う道」の論法が正しいことは、検査器の外の前提です（[8 章](08-lean-certificate.md)）。

詳しくは、[文法の草案 17 章](../spec/grammar.md#17-無界の検査round-17)を見てください。

## 4.13 最小の反例

反例や例は、小さいほど読みやすくなります。コマンドの最後に `minimize` を書くと、いちばん小さいインスタンスを探します。CLI では `--minimize` と `--maximize` が使えます。

```sh
uso800 check perm.uso --cmd StaffCannotReadSecret --minimize atoms
```

```text
# check StaffCannotReadSecret
0o0 嘘はっけん！ StaffCannotReadSecret は守られていません
  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4（有界の検査です）
  最適化: 最小 atoms = 4（このスコープの中で最適と確かめました。ソルバー 5 回）

  原子:
    Perm   P0
    Role   R0
    Staff  S0
    Admin  Admin
    Level  Public Internal Secret
    Doc    D0
  関係:
    grants    R0 -> P0
    parent    （空）
    roles     Admin -> R0, S0 -> R0
    level     D0 -> Secret
    readable  D0 -> P0

  s = S0、d = D0 のとき StaffCannotReadSecret が成り立ちません
  どの項がうそ？
    真  d.level = Secret
    偽 <-  not canRead[s, d]
    真  canRead[s, d]
  （perm.uso:45  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]）
```

2 章の反例は、数える原子が 13 個でした。最小化すると、4 個です。

何を測るかは、次のどれかです。

| 項目 | 値 |
|---|---|
| `atoms` | 存在する原子の数。`one sig` と `enum` の値の専用の原子は数えない。時相の仕様では、どれかの状態に存在する原子 |
| `#Order`、`Order` | 集合の大きさ。状態 0 で測る |
| `sum o: Order \| o.size` など | 整数の式の値。状態 0 で測る |

目的は、`minimize #Order, maximize #Item` のように並べられます。先に書いた項目が優先です（辞書式）。

探し方は、「いまの値より真に良いインスタンスがあるか」を SAT ソルバーに繰り返し聞き、なくなるまで続けます。時相の仕様は、先に最短のトレースの長さを決め、その長さの中で最小化します。

結果の `minimized.proven` が `true` なら、「より良いインスタンスはない」を、すべての項目で SAT ソルバーが確かめています。時間の上限（4.15）で止まると、そこまでの最良のインスタンスを返し、`proven: false`・`timed_out: true`・警告 `E0902` が付きます。

```sh
uso800 check perm.uso --cmd StaffCannotReadSecret --minimize atoms --json | jq -c '.minimized'
```

```text
{"objective":[{"goal":"minimize","term":"atoms"}],"value":[4],"proven":true,"iterations":5,"within":"bounds","message":"調べたスコープ（bounds）の中で最適です（スコープの外にはもっと良いインスタンスがあるかもしれません）","message_en":"optimal within the bounds searched (a better solution may exist outside the bounds)"}
```

`within` が常に `"bounds"` なのは、**最小はスコープの中だけの話**だからです。スコープを広げれば、もっと小さいインスタンスが見つかることがあります。

目的に関する診断は、次の 3 つです。

- `E0365`: `check deadlock`・`check inductive`・無界の検査には、目的を付けられません
- `E0369`: `--certify` と組み合わせられません。「これより小さいものはない」の証明書は、未対応だからです
- `E0367`: 整数の式には、時相の演算子・`'`・操作の発生を書けません

**保証すること**: `proven: true` なら、指定したスコープの中で、辞書式の意味で最適です。

**保証しないこと**: スコープの外の最小は言えません。時間切れのとき（`proven: false`）の最適も、保証しません。整数の式は状態 0 の値で測るので、「トレースのどこかで最大」のような目的は書けません。

詳しくは、[文法の草案 22 章](../spec/grammar.md#22-最小の反例最小の例minimizemaximizeround-26)を見てください。

## 4.14 `--next` と探索

### 4.14.1 `--next`

`--next N` は、最初のインスタンスを含めて、互いに違うインスタンスを N 個まで出します。見つかった数が N に届かないときは、「全 3 件（これ以上ありません）」のように、尽きたことを知らせます。4.4 の例が、その出力です。

数えるのは、対称性の除去（4.4）をしたあとのインスタンスです。時間のある仕様では、最短の長さのトレースを探すので、同じ振る舞いの別のラッソ（戻り先だけが違う表現）は出ません。

### 4.14.2 fork と new

反例や例を見つけたあとで、「ここだけ変えた別のインスタンス」を探す機能があります。元にするインスタンスを**アンカー**といいます。

| 操作 | 同じにするところ | 変えるところ |
|---|---|---|
| `--fork K` | 状態 0〜K の全部（構造も含む） | 状態 K より先と戻り先 |
| `--new init` | 構造 | 初期状態（状態 0 の `var`） |
| `--new config` | なし | 構造（`var` でない sig・フィールド） |
| `--new trace` | 構造と初期状態（`--fork 0` と同じ） | 経路（状態 1 以降と戻り先） |

次の仕様で試します。`init` を書いていないので、初期状態は自由です。

```uso
enum Mode { Off, On }
sig Lamp { var mode: one Mode }

action turnOn[l: Lamp]  { l.mode = Off  l.mode' = On }
action turnOff[l: Lamp] { l.mode = On   l.mode' = Off }

run Blink { some l: Lamp | eventually l.mode = On and eventually l.mode = Off } for exactly 1 Lamp, 3 steps
```

```sh
uso800 run lamp.uso
uso800 run lamp.uso --new init
uso800 run lamp.uso --fork 1 --next 3
```

```text
# run Blink
ほんとの例も見つけました
  スコープ: Mode 2・Lamp 1・3 steps（有界の検査です）

  state 0  mode: L0=Off
  state 1  turnOn[l=L0]  ← このあと state 0 に戻って繰り返します
           mode: L0 Off → On

  例の値: l = L0
# run Blink
インスタンス #1 から new init で見つけたインスタンス（1/1）
ほんとの例も見つけました
  スコープ: Mode 2・Lamp 1・3 steps（有界の検査です）

  state 0  mode: L0=On
  state 1  turnOff[l=L0]  ← このあと state 0 に戻って繰り返します
           mode: L0 On → Off

  例の値: l = L0
# run Blink
インスタンス #1 から fork 1 で見つけたインスタンス（1/3）
ほんとの例も見つけました
  スコープ: Mode 2・Lamp 1・3 steps（有界の検査です）

  state 0  mode: L0=Off
  state 1  turnOn[l=L0]  ← ここから state 1 に戻り続けます
           mode: L0 Off → On

  例の値: l = L0
```

`--new init` は、初期状態が `On` の別の例です。`--fork 1` は、状態 0〜1 を固定して、戻り先だけを変えた例です（state 1 に戻り続ける）。

決まりごとです。

- 長さ（状態の数）は、アンカーと同じです。`fork` の K は、0 以上、状態の数より小さい整数です
- `fork` は構造も固定します。`for 3 Lamp` でも、アンカーの `Lamp` が 1 個なら、返る例の `Lamp` も 1 個です。構造の違う例は `--new config` で探します
- `new init` と `new config` は、返すたびに、違いを見る部分（初期状態・構造）が、それまでのどれとも違います。同じ初期状態で経路だけが違う例は、1 つしか返りません
- 時相でない仕様では、`--new config` だけが使えます（`--next` と同じ意味です）。ほかは `E0010` です
- `check deadlock`・`check inductive`・無界の検査には使えません（`E0012`）。`--certify` とも組み合わせられません
- `--anchor N` は、元にする例を指定します（既定 1）。元になる例がないときは `E0013`、`fork` の K が、状態の数に合わないときは `E0011` です

探索で返した例も、評価器で検算します。MCP では `explore` ツールが同じことをします。

**保証すること**: 返したインスタンスは、元のコマンドの条件を満たす本物で、指定した部分がアンカーと違います。

**保証しないこと**: 「別のインスタンスはありません」は、そのスコープの、その固定のしかたの中での話です。`--new init` と `--new config` の件数は、条件を満たすインスタンスの総数ではなく、違いを見る部分の値の種類の数までです。

詳しくは、[探索の草案](../spec/explore.md)を見てください。

## 4.15 時間の上限と大きさの上限

どんなに大きな仕様も調べきれるわけではありません。uso800 には、2 種類の上限があります。

### 4.15.1 時間の上限（`--timeout`）

SAT ソルバーの時間に上限をつけるのが、`--timeout SEC` です。小数も使えます。MCP では `timeout_seconds` です。付けなければ、上限はありません。

次の仕様は、17 個の点の 2 色の塗り分けで、同じ色の 4 点のかたまりがないものを探します。大きすぎて、0.2 秒では決着しません。

```uso
sig N {}
one sig Edges { red: N -> N }
pred sym { Edges.red = ~(Edges.red) and no (Edges.red & iden) }
pred noRed { no disj a, b, c, d: N | (a -> b) + (a -> c) + (a -> d) + (b -> c) + (b -> d) + (c -> d) in Edges.red }
pred noBlue {
  no disj a, b, c, d: N | no (((a -> b) + (a -> c) + (a -> d) + (b -> c) + (b -> d) + (c -> d)) & Edges.red)
}
run { sym and noRed and noBlue } for exactly 17 N
```

```sh
uso800 run ramsey.uso --timeout 0.2
echo "exit $?"
```

```text
# run
時間切れです
  スコープ: N 17・Edges 1（決着はついていません）
  [E0902] 時間の上限（0.2 秒）に達したため、決着がつきませんでした（反例が見つかったとも、見つからないと確かめられたとも言えません。調べたスコープは結果の bounds のとおりです）
exit 3
```

上限は、コマンドごとに数え始めます。`--next` や探索では、1 コマンドの探索全体で 1 つの期限です。時間切れの status は `timeout` で、終了コードは `3` です。

反例・例を見つけたあとの後処理（自己検査・証人・部分式の値の評価）も、同じ期限で止まります。`check` が反例を見つけたあと、評価が期限に達したときは、判定（`violation`）は変えず、反例のインスタンスを返します。そのとき、省いた部分（証人・`subterms` など）は結果に出ず、警告 `E0902`（「後処理を途中で止めました」）が付きます。自己検査は省くだけで、SAT ソルバーの答えは回路の根で確かめ済みです。

**時間切れは、反例なしではありません**。「見つからなかった」のではなく、「決着がつかなかった」のです。結果の `bounds` は、調べようとしていたスコープで、調べ終えたスコープではありません。

途中で止まったときの扱いです。

- `--next` の途中: そこまで見つけたインスタンスを出し、最後のインスタンスに `timed_out: true` と警告 `E0902` を付けます。「これ以上ない」とは言いません
- `minimize` の途中: 最初のインスタンスが見つかったあとなら、最良のものを `proven: false` で返します（4.13）
- 探索（fork・new）の途中: `explore.exhausted` は `false` のまま、`explore.timed_out` が `true` になります

### 4.15.2 大きさの上限（`E0901`）

スコープが大きすぎると、翻訳する前に断ります。status は `resource_limit`、診断は `E0901`、終了コードは `3` です。

```uso
sig N { link: N -> N }
assert Trivial { all n: N | n in n }
check Trivial for 200
```

```text
# check Trivial
大きすぎて調べきれません:
  [E0901] 関係の大きさ（原子 200 個の 3 項）が上限 1048576 セルを超えます（200^3 = 8000000 > 2^20。項数が最大の関係: `link`）。原子の数を減らすか（インスタンスを分けて評価・検査する）、項数の大きい関係を減らしてください
```

主な上限は、次のとおりです。

| 上限 | 値 | 診断 |
|---|---|---|
| 関係 1 つのセル数（原子の数の、関係の項の数乗。3 項なら 3 乗） | 1048576（2 の 20 乗） | `E0901` |
| 原子の総数（整数・文字列の原子を含む） | 4096 | `E0901` |
| `N steps` の N | 256 | `E0901` |
| `N bits` の N | 1〜32 | `E0901` |
| 無界の検査の `--max-k` | 512 | 使い方の誤り |

**整数の幅と関係のセル数**: 整数を使うと、幅 `N bits` の整数が原子を 2^N 個占めます（10 bits で 1024 個）。関係のセル数の上限は、整数の原子もほかの原子も数えた全部の原子の数で決まるので、整数以外の原子が 1 つでもあると、2 項の関係（`sig Q { a: one Int }` の `a` など）は 10 bits で 2^20 セルを超えます。収まる整数の幅は、2 項の関係なら 9 bits（約 ±255 で、ほかの原子が 512 個以下のとき）、3 項の関係なら 6 bits ほどです。この上限に当たると、`E0901` のメッセージが、原子の数と項数・その積と 2^20・項数が最大の関係の名前を出します（Round 57）。整数の幅が原因のときは、さらにそのこと・整数が占める原子の数・収まる最大の幅を出します（Round 48）。大きな整数が要るときは、値を粗い単位（％・日・キロ円など）に縮めて書きます。

`steps` の上限を超えると、こうなります。たとえば、次の仕様です。

```uso
enum Status { Unpaid, Paid }
sig Order { var status: one Status }
init { all o: Order | o.status = Unpaid }
action pay[o: Order] { o.status = Unpaid  o.status' = Paid }
run { some Order } for 1 Order, 300 steps
```

```text
# run
大きすぎて調べきれません:
  [E0901] steps が上限（256）を超えます。小さくしてください
```

無界の検査で、`k` の上限まで決着しなかったときも、`E0901` です（4.12.3）。原因が「時間」か「大きさ」かで、診断のコードが分かれます。`E0902` は時間、`E0901` は大きさや回数です。

**保証すること**: 上限に当たったときは、必ず `timeout` か `resource_limit` で知らせます。黙って「反例なし」にはしません。終了コードは `3` で、`--all` では、いちばん大きい値になります。

**保証しないこと**: 上限に当たった結果は、反例の有無について何も言いません。

## 4.16 まとめ: どこまで言えるか

| 結果 | 言えること | 言えないこと |
|---|---|---|
| 反例・例・CTI・行き止まり（見つかった） | 本物。評価器が検算済み | いちばん小さい・短いとは限らない（トレースの長さは最短を出すが、`minimize` した値が最小かどうかは `proven` で別に確かめる） |
| 有界の反例なし | スコープと `N steps` の中では成り立つ | スコープ・長さの外 |
| 帰納的 | スコープの中で `base` と `step` が成り立つ | スコープの外。到達できない状態の話は含まない |
| 無界の `holds` | スコープの原子の数のまま、どんな長さでも成り立つ | 原子の数を増やしたとき |
| 無界の `undecided` | 長さ `k` までは反例なし | 成り立つか破れるか |
| `timeout`・`resource_limit` | 何も言えない | 反例の有無 |
| 空振り（`E0331`） | 何も確かめていない | |

どの結果にも、スコープが付きます。結果を人に伝えるときは、「反例なし」だけでなく、スコープも一緒に伝えてください。

## 4.17 次に読むもの

- 結果の JSON と、CLI の表示の読み方: [5 章](05-results.md)
- コマンドと MCP の使い方（`--timeout`・`--next`・`--unbounded` など）: [6 章](06-commands.md)
- 「反例なし」を証明書で確かめる: [8 章](08-lean-certificate.md)
- 用語集: [「検査」](glossary/03-checking.md)、[「時間と振る舞い」](glossary/04-temporal.md)
- 草案: [grammar.md](../spec/grammar.md)、[explore.md](../spec/explore.md)、[counterexample-json.md](../spec/counterexample-json.md)

[仕様書の目次へ戻る](README.md)
