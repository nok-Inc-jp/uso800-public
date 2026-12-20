# 用語集 2: 言語の用語

uso800 の仕様（`.uso` ファイル）を書くときに出てくる言葉です。書き方の順に並べています。

[用語集の目次へ戻る](README.md)

---

<a id="sig"></a>

## sig（シグネチャ）

> **一言で**: 同じ種類の[原子](01-basics.md#atom)（「もの」）の集まりに、名前を付ける宣言です。ほかの言語の「型」や「クラス」に近いものです。

**たとえ**: 学校の名簿の「生徒」「先生」というグループ分けです。生徒の一覧にも先生の一覧にも、まだ具体的な名前は入っていません。「こういう種類のものがある」と決めるだけです。

```mermaid
flowchart TB
  animal["abstract sig Animal<br/>（自分だけの原子は持たない）"]
  dog["sig Dog"]
  cat["sig Cat"]
  owner["one sig Owner<br/>（原子はちょうど 1 つ）"]
  dog -- "extends" --> animal
  cat -- "extends" --> animal
```

`Dog` と `Cat` は `Animal` の「子」です。`Owner` は親子の木に入らない、ひとりぼっちの sig です。

**uso800 では**: `sig 名前 { … }` と書きます。波括弧の中には[フィールド](#field)を書きます（なければ空の `{}`）。

| 書き方 | 意味 |
|---|---|
| `sig A {}` | 普通の sig |
| `sig B extends A {}` | `A` の子。`B` の原子は、`A` の原子の一部でもある |
| `abstract sig A {}` | 親専用。原子は、子のどれかに入っているものだけ |
| `one sig A {}` | 原子がちょうど 1 つ |
| `lone sig A {}` / `some sig A {}` | 原子が 0 か 1 つ / 1 つ以上 |
| `var sig A {}` | 原子が時間とともに出入りする（[状態と var](04-temporal.md#state)） |

```uso
abstract sig Animal {}
sig Dog extends Animal {}
sig Cat extends Animal {}
one sig Owner {}

run { some Dog and some Cat } for 2
```

```text
$ uso800 run sig.uso --plain
# run
例あり
  スコープ: Animal 2, Owner 1（有界の検査）

  原子:
    Dog    D0
    Cat    C0
    Owner  Owner
  関係:
    （なし）
```

`スコープ:` には、親子の木の根（ここでは `Animal`）ごとに数が出ます。`Dog` と `Cat` を合わせて、2 つまでという意味です。`one sig` の原子は、sig の名前がそのまま原子の名前になります。

**気をつけること**:

- 同じ親の子（`extends` の兄弟）は、**原子を共有しません**。`Student` と `Worker` が同じ親 `Person` の子なら、両方に入る原子はありません。両方に入れたいときは[部分集合の sig](#subset-sig)を使います。
- `abstract` な親は、子のどれかに入っている原子しか持ちません。`abstract sig Animal {}` と `sig Dog extends Animal {}` だけのとき、`some Animal and no Dog` は成り立ちません。
- `one sig` が子に 2 つあれば、親の数を `for 1` と書いても、親の数は自動で 2 まで広がります（`スコープ: C 2`）。
- sig の名前は大文字で始めるのがおすすめです。小文字だと警告（E0204）が出ます。
- `abstract sig A {}` の下に `lone sig B extends A {}` のような子を置いたときは、Alloy と扱いが違います。
  - Alloy は、親 `A` の原子のうち子 `B` のぶんを、`B` 専用に割り当てます。
  - uso800 は、`A` の数を「高々」の上限として扱い、`B` 専用には割り当てません。
  - この違いは、まだ決まっていない（[案]）項目です。

**詳しくは**: [文法 3.1](../../spec/grammar.md#31-シグネチャとフィールド)、[原子](01-basics.md#atom)、[スコープ](#scope)、[部分集合の sig](#subset-sig)

---

<a id="field"></a>

## フィールド（field）

> **一言で**: sig の中に書く、「その sig の原子から、ほかの原子への矢印」の宣言です。

**たとえ**: 名簿の「記入欄」です。生徒の表に「部活」という欄があれば、生徒 1 人ずつに、部活への矢印が引かれます。

```mermaid
flowchart LR
  subgraph Person
    p0((P0))
    p1((P1))
  end
  subgraph Dept
    d0((D0))
    d1((D1))
  end
  p0 -- "works" --> d0
  p1 -- "works" --> d1
  p1 -- "boss" --> p0
```

`works` と `boss` は、どちらも `Person` のフィールドです。矢印の先は、別の sig（`Dept`）でも、同じ sig（`Person`）でもかまいません。

**uso800 では**: sig の波括弧の中に、`名前: 型` の形で書きます。区切りはカンマで、最後のカンマは書いても書かなくてもかまいません。

```uso
sig Dept {}
sig Person {
  boss: lone Person,       // 上司は高々 1 人
  works: one Dept,         // 所属はちょうど 1 つ
  skills: some Dept,       // 得意な部署は 1 つ以上
  friends: set Person,     // 友だちは何人でも
}
run { some p: Person | some p.boss and some p.friends } for 3 but 2 Dept
```

```text
$ uso800 run field.uso --plain
# run
例あり
  スコープ: Dept 2, Person 3（有界の検査）

  原子:
    Dept    D0
    Person  P0
  関係:
    boss     P0 -> P0
    works    P0 -> D0
    skills   P0 -> D0
    friends  P0 -> P0

  例の値: p = P0
```

フィールドは、持ち主を先頭の列にした[関係](01-basics.md#relation)になります。`boss` は `Person -> Person` の 2 列の関係、`works` は `Person -> Dept` です。`p.boss` と書けば、`p` の上司を取り出せます（[結合](01-basics.md#join)）。

時間とともに変わるフィールドは、先頭に `var` を付けます（[状態と var](04-temporal.md#state)）。

**気をつけること**:

- 同じ名前のフィールドが複数の sig にあると、裸の名前（`boss` だけ）では決められずエラー（E0312）になります。`x.boss` なら、`x` の型で決まります。
- 同じ宣言のフィールド同士を「持ち主ごとに重ならない」と言いたいときは、`disj f, g: set B` と書けます（[文法 13.2](../../spec/grammar.md#132-disj-のフィールド)）。

**詳しくは**: [文法 3.1](../../spec/grammar.md#31-シグネチャとフィールド)、[多重度](#multiplicity)、[関係](01-basics.md#relation)

---

<a id="multiplicity"></a>

## 多重度（one・lone・some・set と矢印の多重度）

> **一言で**: 「矢印が何本出るか」を決める印です。`one`（ちょうど 1 本）・`lone`（0 本か 1 本）・`some`（1 本以上）・`set`（何本でも）の 4 つがあります。

**たとえ**: 席の予約です。`one` は「席がちょうど 1 つ」、`lone` は「席がなくてもよいが、あれば 1 つだけ」、`some` は「1 つ以上必須」、`set` は「いくつでも自由」です。

```mermaid
flowchart LR
  subgraph one["one: ちょうど 1 本"]
    a1((P0)) --> b1((D0))
  end
  subgraph lone["lone: 0 本か 1 本"]
    a2((P0)) --> b2((D0))
    a3((P1))
  end
  subgraph some["some: 1 本以上"]
    a4((P0)) --> b4((D0))
    a4 --> b5((D1))
  end
  subgraph set["set: 何本でも（0 本も可）"]
    a5((P0)) --> b6((D0))
    a5 --> b7((D1))
    a6((P1))
  end
```

**uso800 では**: フィールドの型の前に付けます。**何も付けなければ `one`** です。

| 書き方 | 意味 |
|---|---|
| `works: one Dept` または `works: Dept` | 持ち主 1 つにつき、ちょうど 1 つ |
| `boss: lone Person` | 0 か 1 つ |
| `skills: some Dept` | 1 つ以上 |
| `friends: set Person` | 0 以上 |

多重度は、フィールドの宣言以外でも**式**として使えます。`some e`・`no e`・`lone e`・`one e` は、`e` の要素の数について、真か偽かを返す式です。`examples/perm.uso` の反例（`S0` のロールは `R1` だけ）の上では、こうなります。

```text
$ uso800 eval examples/perm.uso --cmd 0 --expr 'some S0.roles' --plain
true
$ uso800 eval examples/perm.uso --cmd 0 --expr 'no S0.roles' --plain
false
```

**矢印の多重度**: フィールドの型を `A -> B` のように矢印でつなぐと、矢印の両側にも多重度を付けられます。`Key lone -> one Room` は、「鍵 1 つにつき、部屋はちょうど 1 つ。部屋 1 つにつき、鍵は高々 1 つ」という意味です。

```mermaid
flowchart LR
  k0((K0)) --> r0((R0))
  k1((K1)) --> r1((R1))
  k2((K2)) -. "NG: K2 が部屋を持たない<br/>（one に反する）" .-> none1[" "]
  k3((K3)) -. "NG: R0 に鍵が 2 つ<br/>（lone に反する）" .-> r0
```

```uso
sig Key {}
sig Room {}
sig Hotel { owner: Key lone -> one Room }
```

`owner` はホテルを先頭にした 3 列の関係です。上の `Hotel` では、どの鍵も部屋をちょうど 1 つ持ちます（`all h: Hotel, k: Key | one k >> h.owner` は反例なし）。どの部屋も、鍵は高々 1 つです。

**気をつけること**:

- 矢印の多重度に書けるのは `one`・`lone`・`some` だけです。`set` は「制約なし」で、書かないのと同じ意味なので、`A set -> B` と書くとエラーになり、`set` を消す修正案が出ます。
- 矢印の多重度は、フィールドの宣言の中にだけ書けます。式の中では書けません。
- 多重度を書かないときの既定は、型に矢印があるかどうかで決まります。

| 型の形 | 例 | 既定 |
|---|---|---|
| 矢印を含む（`+` でつないだものも含む） | `f: A -> B`、`f: A -> B + C -> D` | `set`（何本でも） |
| 矢印を含まない | `f: Dept`、`f: K + R` | `one`（ちょうど 1 つ） |


**詳しくは**: [文法 3.1](../../spec/grammar.md#31-シグネチャとフィールド)、[文法 13.3](../../spec/grammar.md#133--の中の矢印の多重度)、[組と項数](01-basics.md#tuple)

---

<a id="enum"></a>

## enum（列挙）

> **一言で**: 決まった名前の値を、全部並べて宣言したものです。「この 3 つのどれか」を表します。

**たとえ**: 信号の色です。赤・黄・青のどれかで、それ以外の色はありません。

```mermaid
flowchart TB
  light["enum Light"]
  red(("Red"))
  yellow(("Yellow"))
  green(("Green"))
  red -- "値" --> light
  yellow -- "値" --> light
  green -- "値" --> light
  sig["sig Signal<br/>color: one Light"] -- "color" --> light
```

**uso800 では**: `enum 名前 { 値, 値, … }` と書きます。値は、そのまま原子の名前になります。

```uso
enum Light { Red, Yellow, Green }
sig Signal { color: one Light }
run { some s: Signal | s.color = Yellow } for 2
```

```text
$ uso800 run enum.uso --plain
# run
例あり
  スコープ: Light 3, Signal 2（有界の検査）

  原子:
    Light   Red Yellow Green
    Signal  S0
  関係:
    color  S0 -> Yellow

  例の値: s = S0
```

内部では、`abstract sig Light {}` と、値ごとの `one sig Red extends Light {}` を書いたのと同じです。そのため、値の名前は式の中でそのまま原子として使えます（`s.color = Yellow`）。

**気をつけること**:

- 値の数は決まっているので、[スコープ](#scope)で数を変えられません。`for 2 Light` と書くと、エラー（E0310）になります。
- `util/ordering`（[モジュール](#module)）に enum を渡すと、順序は宣言した順になります（`first` は `Red`）。

**詳しくは**: [文法 3.2](../../spec/grammar.md#32-列挙)、[sig](#sig)

---

<a id="fact"></a>

## init と invariant（Alloy の fact）

> **一言で**: 仕様の「前提」を書く所です。`init` は最初の状態にだけ効き、`invariant` はすべての状態に効きます。

**たとえ**: ゲームのルールブックです。`init` は「最初の配置はこう」、`invariant` は「ゲームのどの場面でも、この反則はない」です。

```mermaid
flowchart LR
  s0["状態 0"] --> s1["状態 1"] --> s2["状態 2"] --> s3["……"]
  init(["init"]) -. "最初の状態だけ" .-> s0
  inv(["invariant"]) -. "すべての状態に" .-> s0
  inv -.-> s1
  inv -.-> s2
  inv -.-> s3
```

どちらも「仮定」です。uso800 は、この前提が成り立つインスタンスの中だけで、反例や例を探します。

**uso800 では**: `init { … }` と `invariant 名前 { … }` を使います。`invariant` の名前は省けます。

```uso
enum Light { Red, Green }
sig Signal { var c: one Light }
init { all s: Signal | s.c = Red }                          // 最初はみんな赤
invariant AtMostOneGreen { lone s: Signal | s.c = Green }   // 青は高々 1 つ
action go[s: Signal] { s.c = Red  s.c' = Green }
run { some s: Signal | eventually s.c = Green } for 2, 4 steps
```

```text
$ uso800 run fact2.uso --plain --cmd 0
# run
例あり
  スコープ: Light 2, Signal 2, 4 steps（有界の検査）

  state 0  c: S0=Red
  state 1  go[s=S0]  [state 1 に戻り続ける]
           c: S0 Red → Green

  例の値: s = S0
```

時間（`var`）のない仕様では、状態は 1 つだけです。そのとき `invariant` は「どのインスタンスも守るルール」そのものになります。`examples/perm.uso` の `NoRoleCycle`（ロールの継承は循環しない）がその例です。

**気をつけること**:

- Alloy の `fact` は、uso800 では使えません。`init` か `invariant` のどちらの意味かが紛らわしいためです。`fact` と書くと、次のようにエラー（E0501）と修正案が出ます。

```text
$ uso800 check fact.uso --plain
エラー: 1 件
fact.uso:2:1: error[E0501]: `fact` は使えません。最初の状態だけなら `init`、すべての状態なら `invariant` を使ってください
2 | fact { some A }
  | ^^^^
  = 修正案: `fact` を `invariant` に置き換える
```

- `invariant` は「前提」です。「成り立つかを調べたい主張」は、[表明（assert）](#assert)に書きます。

**詳しくは**: [文法 3.4](../../spec/grammar.md#34-制約-init-と-invariant)、[状態と var](04-temporal.md#state)、[操作（action）](04-temporal.md#action)

---

<a id="pred-fun"></a>

## 述語・関数・マクロ（pred・fun・let）

> **一言で**: 式に名前を付けて、何度も使えるようにする 3 つの方法です。述語は「真か偽」、関数は「値（関係）」、マクロは「式の置き換え」を返します。

**たとえ**: 料理のレシピです。述語は「この料理は辛い？」という質問、関数は「この料理の材料を出して」という依頼、マクロは「いつもの下ごしらえ」という略語です。

```mermaid
flowchart LR
  x(["入力<br/>o"])
  x --> p["pred isEmpty[o]"] --> pv["真 か 偽"]
  x --> f["fun twice[o]"] --> fv["原子の集合・関係"]
  x --> m["let owned[o]"] --> mv["式をその場に<br/>展開して使う"]
```

**uso800 では**: 次のように書き、呼び出すときは `名前[引数, …]` と角括弧を使います。引数のない述語・関数は、名前だけで呼べます。

```uso
sig Item {}
sig Order { items: set Item }

pred isEmpty[o: Order] { no o.items }          // 述語: 真か偽
fun  twice[o: Order]: set Item { o.items }     // 関数: 値を返す
let  owned[o] = o.items                        // マクロ: 式の置き換え

run { some o: Order | not isEmpty[o] and some twice[o] and some owned[o] } for 2
```

`uso800 eval` で、見つかった例の上の値を確かめられます（例の値は `o = O0` です）。

```text
$ uso800 eval pf.uso --cmd 0 --expr 'owned[O0]' --plain
{I0}
$ uso800 eval pf.uso --cmd 0 --expr 'isEmpty[O0]' --plain
false
```

| 種類 | 返すもの | 書き方の特徴 |
|---|---|---|
| `pred` | 真か偽 | 本体は式（ブロック） |
| `fun` | 値（原子の集合や関係） | `: set Item` のように、返す型と多重度を書く |
| `let` | 式そのもの | 型は書かない（使う場所で決まる） |

`examples/perm.uso` では、`fun perms[u: User]: set Perm` で「ユーザーが持つ権限」を名前にしています。`pred canRead[u: User, d: Doc]` では「読めるか」を名前にしています。

**気をつけること**:

- 再帰は使えません。自分自身を（直接でも間接でも）呼ぶと、エラー（E0308）です。
- どこからも使われていない述語には、警告（E0351）が出ます。
- マクロ（`let` の宣言）は、使った場所に式を入れてから型を調べます。式の中で `let x = e | F` と書く[量化子](#quantifier)の `let` とは、別のものです。

**詳しくは**: [文法 3.5](../../spec/grammar.md#35-述語関数マクロ)、[文法 9 章](../../spec/grammar.md#9-型検査での細かい扱いround-6-の実装)

---

<a id="quantifier"></a>

## 量化子（all・some・no・lone・one・disj・let）

> **一言で**: 「集合のどの要素についても」「少なくとも 1 つの要素について」のように、要素の数に注目して、真か偽を決める書き方です。

**たとえ**: クラスへの質問です。「全員が宿題を出した？」（`all`）、「1 人でも休んだ人はいる？」（`some`）、「遅刻した人はいない？」（`no`）、「ちょうど 1 人だけ優勝した？」（`one`）と聞くイメージです。

```mermaid
flowchart LR
  set["定義域 Person<br/>P0 P1 P2"] --> filter["条件 F を<br/>1 人ずつ確かめる"]
  filter --> count["F を満たした人数"]
  count --> allq["all: 全員"]
  count --> someq["some: 1 人以上"]
  count --> noq["no: 0 人"]
  count --> loneq["lone: 0 人か 1 人"]
  count --> oneq["one: ちょうど 1 人"]
```

**uso800 では**: `量化子 変数: 集合 | 式` の形で書きます。

`all x: A | F` の `A` を**定義域**と呼びます。変数 `x` は、定義域の原子を 1 つずつ動き、そのたびに `F` が成り立つかを確かめます。

| 書き方 | 意味 |
|---|---|
| `all x: A \| F` | `A` のどの要素 `x` も `F` を満たす |
| `some x: A \| F` | `F` を満たす `x` が 1 つ以上ある |
| `no x: A \| F` | `F` を満たす `x` がない |
| `lone x: A \| F` | `F` を満たす `x` が 0 個か 1 個 |
| `one x: A \| F` | `F` を満たす `x` がちょうど 1 個 |
| `some disj x, y: A \| F` | `x` と `y` が**別々の**要素になる組を考える |
| `let x = e \| F` | `F` の中で、`x` を `e` の別名にする |

```uso
sig Person { friend: lone Person }

run QAll  { all p: Person | some p.friend } for 3
run QDisj { some disj a, b: Person | a.friend = b } for 3
run QLet  { some p: Person | let f = p.friend | some f and f != p } for 3
```

```text
$ uso800 run q.uso --plain --cmd QDisj
# run QDisj
例あり
  スコープ: Person 3（有界の検査）

  原子:
    Person  P0 P1
  関係:
    friend  P1 -> P0

  例の値: a = P1、b = P0
```

**気をつけること**:

- **`all` は、集合が空だと必ず真になります。** 上の `QAll`（全員が友だちを持つ）を `run` すると、人が 1 人もいないインスタンスが答えになります。

```text
$ uso800 run q.uso --plain --cmd QAll
# run QAll
例あり
  スコープ: Person 3（有界の検査）

  原子:
    （なし）
  関係:
    friend  （空）
```

  「全員が友だちを持つ、しかも人がいる」と言いたいなら、`some Person` も書き足します。
- 変数を複数書く量化子（`no x, y: A | F`）は、Alloy と同じく、「`F` を満たす**組** `(x, y)` が 1 つもない」という意味です。入れ子（`no x: A | no y: A | F`）とは違います。
- 量化子の変数に `set`・`lone`・`some` は付けられません（`all s: set A | …` はエラー E0390 で、高階の量化は未対応です）。
- `some`・`no`・`lone`・`one` は、[多重度](#multiplicity)の式（`some e`）としても使います。直後が `disj` か `名前 :` のときだけ、量化子として読みます。

**詳しくは**: [文法 4.2](../../spec/grammar.md#42-論理式)、[文法 8 章](../../spec/grammar.md#8-パーサでの細かい扱いround-5-の実装)

---

<a id="assert"></a>

## 表明（assert）

> **一言で**: 「仕様が守っているはずの主張」に名前を付けたものです。`check` で調べると、嘘（[反例](01-basics.md#counterexample)）が見つかるかどうか分かります。

**たとえ**: 「このドアは鍵がないと開かない」という張り紙です。張り紙を書いただけでは何も起きません。誰かが実際にドアを引いてみる（`check`）と、嘘かどうかが分かります。

```mermaid
flowchart LR
  spec["仕様<br/>（sig・フィールド・invariant）"]
  claim["assert 名前 { 主張 }"]
  cmd["check 名前 for …"]
  spec --> cmd
  claim --> cmd
  cmd --> found["違反: 反例が見つかった"]
  cmd --> none["反例なし<br/>（スコープの中では）"]
```

**uso800 では**: `assert 名前 { 式 }` と書き、[コマンド](#command)の `check 名前` で調べます。

```uso
sig Node { next: lone Node }

assert AtMostOneNext { all n: Node | lone n.next }
assert NoSelfLoop    { no n: Node | n in n.next }

check AtMostOneNext for 4
check NoSelfLoop for 4
```

```text
$ uso800 check as.uso --plain
# check AtMostOneNext
反例なし（スコープ: Node 4）
  矛盾の原因(must): field Node.next（as.uso:1）、assert AtMostOneNext（as.uso:3）

# check NoSelfLoop
違反: NoSelfLoop
  スコープ: Node 4（有界の検査）

  原子:
    Node  N0 N1 N2 N3
  関係:
    next  N0 -> N0, N1 -> N1, N2 -> N2, N3 -> N3

  NoSelfLoop が成り立たないインスタンスです
  （as.uso:4  assert NoSelfLoop    { no n: Node | n in n.next }）
```

`AtMostOneNext` は `next` が `lone` なので、必ず成り立ちます。`NoSelfLoop` は、自分自身を指す `next` を許しているので、反例が見つかります。

**気をつけること**:

- `invariant` は「成り立つと**仮定**する前提」、`assert` は「成り立つか**調べたい**主張」です。反例を探すとき、`invariant` は守られたまま、`assert` だけが破られます。
- 「反例なし」は、決めたスコープ（[スコープ](#scope)）の中で見つからなかったという意味です。正しさの証明ではありません（[有界の検査](03-checking.md#bounded)）。
- 2 つの性質の関係（「P ならば Q」など）を調べる `assert P is sufficient for Q` という書き方もあります（[テスト](#test)）。

**詳しくは**: [文法 3.7](../../spec/grammar.md#37-表明とコマンド)、[反例](01-basics.md#counterexample)、[矛盾の原因](03-checking.md#core)

---

<a id="command"></a>

## コマンド（check・run）

> **一言で**: 「何を調べるか」と「どこまで調べるか」を書く 1 行です。`check` は嘘（反例）を探し、`run` は仕様を満たす例を探します。

**たとえ**: 探偵への依頼書です。`check` は「この主張を破る証拠を探して」、`run` は「こういう状況が実際に起こりうるか見せて」という依頼です。

```mermaid
flowchart TB
  cmd["コマンド"]
  cmd --> check["check<br/>反例を探す"]
  cmd --> run["run<br/>例を探す"]
  check --> c1["check 表明の名前"]
  check --> c2["check { 式 }"]
  check --> c3["check deadlock"]
  run --> r1["run { 式 }"]
  run --> r2["run 述語の名前"]
  run --> r3["run 名前 { 式 }"]
```

**uso800 では**: 末尾に、調べる広さ（[スコープ](#scope)）を `for …` で付けます。

```uso
sig Node { next: lone Node }
pred Chain { some n: Node | some n.next }

assert AtMostOne { all n: Node | lone n.next }

check AtMostOne for 3                          // 表明を調べる
check { all n: Node | no n.next } for 3        // その場で書いた式を調べる
run Chain for 3                                // 述語が成り立つ例を探す
run twoNodes { #Node = 2 } for 3               // 名前つきの run
```

`examples/order.uso` には、`check deadlock`（どの操作も実行できない行き止まりを探す）もあります。`uso800 check` は `check` を、`uso800 run` は `run` を実行します。`--all` で全部、`--cmd` で 1 つを選べます（名前か、0 から始まる番号）。

```text
$ uso800 check examples/order.uso --plain --all
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
  ……

# check EveryOrderShips
違反: EveryOrderShips
  スコープ: Status 4, Item 1, Order 2, 6 steps（有界の検査）
  ……

# check deadlock
デッドロック: state 2 で行き止まり
  ……
  state 2 では、どの操作も実行できません

# run
例あり
  スコープ: Status 4, Item 2, Order 2, 5 steps（有界の検査）
  ……

集計: コマンド 4 個（check 3: 反例なし 1・反例あり 1・デッドロック 1 / run 1: sat 1・unsat 0）
```

**気をつけること**:

- コマンドの番号は、`check` と `run` を通して、書いた順に 0 から数えます。`examples/order.uso` なら、`check deadlock` が 2 番、`run` が 3 番です。
- `run 名前 { … }` の `名前` は、ただのラベルです。`run 名前`（本体なし）の `名前` は、述語の名前として読まれます。
- `check` の結果の見出しは、表明の名前です。`check { … }` のように名前がないときは、`# check` と出ます。

**詳しくは**: [文法 3.7](../../spec/grammar.md#37-表明とコマンド)、[文法 9 章](../../spec/grammar.md#9-型検査での細かい扱いround-6-の実装)、[デッドロック](03-checking.md#deadlock)、[有界の検査](03-checking.md#bounded)

---

<a id="scope"></a>

## スコープ（for N・but・exactly・steps・bits）

> **一言で**: 「どこまで調べるか」の決まりです。sig ごとの原子の数、時間の長さ、整数の大きさを決めます。

**たとえ**: 虫めがねで調べる広さです。「教室の生徒は最大 3 人まで」と決めて、その中のすべての並べ方を調べます。スコープの外は見ません。

```mermaid
flowchart LR
  subgraph pool["Person 3: 原子の置き場が 3 つ"]
    s0(("P0"))
    s1(("P1"))
    s2(("P2"))
  end
  pool -- "ふつうの N" --> upto["使うのは 0 〜 3 個<br/>（高々 3 個）"]
  pool -- "exactly N" --> exact["使うのはちょうど 3 個"]
```

**uso800 では**: コマンドの末尾に `for` で書きます。

| 書き方 | 意味 |
|---|---|
| `for 3` | すべての sig を最大 3 個にする |
| `for 3 but 2 Dept` | 全体は 3 個、`Dept` だけ 2 個 |
| `for 3, 2 Dept`（`,` でも可） | 同上 |
| `for 3 but exactly 2 Person` | `Person` をちょうど 2 個にする（`for exactly 2 Person` とも書ける） |
| `for 2, 4 steps` | 時間の長さ（状態の数）を 4 にする |
| `for 3 but 5 bits` | 整数を 5 ビット（-16〜15）にする |
| `3 seq` | 列の長さの上限（[列](#seq)） |
| `inst 名前` | 部分インスタンス（[inst](#inst)） |

書かなかったときの既定は、原子の数が 3、時間の長さが 10 steps、整数が 4 bits（-8〜7）です。結果の `スコープ:` に、実際に使った数が必ず出ます。

```uso
sig Dept {}
sig Person { works: one Dept, age: one Int }

run A { some Person } for 3
run B { some Person } for 2 but 4 Dept
run C { no Person } for 2 but exactly 2 Person
run D { some p: Person | p.age > 6 } for 3 but 5 bits
run E { some p: Person | p.age > 6 } for 3
```

```text
# run B
例あり
  スコープ: Dept 4, Person 2, 4 bits（有界の検査）
  ……
# run C
例なし（スコープ: Dept 2, Person 2, 4 bits）
  ……
# run D
例あり
  スコープ: Dept 3, Person 3, 5 bits（有界の検査）
  ……
    Int     15
  ……
# run E
例あり
  スコープ: Dept 3, Person 3, 4 bits（有界の検査）
  ……
    Int     7
  ……
```

`run C` は、`Person` がちょうど 2 人いるのに「`Person` がいない」と言っているので、例がありません。`run D` と `run E` を比べると、整数のビット幅が大きいほど、大きな値の例が見つかります。

**気をつけること**:

- 子の sig にも数を付けられます（`for 3 but 1 Dog`）。ただし、子の原子は親の置き場から取るので、根の sig（`Animal`）の数が、子の合計の上限になります。
- `enum` と `one sig` の数は決まっていて、変えられません（変えようとするとエラー E0310）。
- [部分集合の sig](#subset-sig)にも、数は付けられません（E0310）。数は親の sig に付けます。
- `for 3` の数を超えるインスタンスは調べません。スコープの外に嘘があっても、見つかりません。
- つまり、`反例なし` は「スコープ N までは」という意味です（[有界の検査](03-checking.md#bounded)、[小スコープ仮説](03-checking.md#small-scope)）。
- ビット幅で表せる数を超える計算（桁あふれ）の扱いは[ビット幅と桁あふれ](03-checking.md#bits)を見てください。

**詳しくは**: [文法 3.7](../../spec/grammar.md#37-表明とコマンド)、[文法 9 章](../../spec/grammar.md#9-型検査での細かい扱いround-6-の実装)、[ステップ数](04-temporal.md#steps)、[ビット幅と桁あふれ](03-checking.md#bits)

---

<a id="subset-sig"></a>

## 部分集合の sig（sig B in A）

> **一言で**: 親の sig の原子の「一部」を指す sig です。`extends` と違い、**ほかの sig と重なれます**。

**たとえ**: 全校生徒のうち、「運動部の人」と「生徒会の人」というグループです。同じ人が、両方に入っていてもかまいません。

```mermaid
flowchart TB
  subgraph Person
    p0((P0))
    p1((P1))
  end
  student["sig Student in Person"]
  worker["sig Worker in Person"]
  p1 -- "∈" --> student
  p1 -- "∈" --> worker
```

`P1` は `Student` でも `Worker` でもあります。`P0` はどちらでもありません。

**uso800 では**: `sig 名前 in 親 { … }` と書きます。親は `+` で複数つなげます（`sig B in A + C {}`）。

```uso
sig Person {}
sig Student in Person {}
sig Worker in Person {}

run { some Student & Worker and some Person - Student - Worker } for 3
```

```text
$ uso800 run sub.uso --plain
# run
例あり
  スコープ: Person 3（有界の検査）

  原子:
    Person  P0 P1
  部分集合（in）:
    Student  P1
    Worker   P1
  関係:
    （なし）
```

比べます。`sig Student extends Person` と `sig Worker extends Person`（子）にした仕様では、`some Student & Worker` は成り立ちません。結果は `例なし` です。

**気をつけること**:

- 部分集合の sig は、**自分の原子を持ちません**。原子は、親の木にあるものです。
- 数は付けられません。`for 3 but 2 Student` は、次のエラーになります。

```text
error[E0310]: 部分集合 sig「Student」には数を指定できません（原子の数は親の数で決まります。親の数を指定してください）
  = 修正案: 親の「Person」に数を指定する
```

- `one sig O in A {}` は「`A` の原子のうち、ちょうど 1 つが `O`」という意味です。専用の原子は増えません。
- `abstract` にしたり、`extends` で継承したりすることはできません（E0311）。
- 部分集合の sig がある仕様の `example` は、まだ使えません（E0390）。

**詳しくは**: [文法 13.1](../../spec/grammar.md#131-部分集合の-sigsig-b-in-a)、[sig](#sig)、[スコープ](#scope)

---

<a id="inst"></a>

## 部分インスタンス（inst）

> **一言で**: 「この部分だけは、こう決めて探して」と、インスタンスの一部を先に固定しておく書き方です。

**たとえ**: 迷路の探索で、「ここのドアは必ず開いている」「ここの壁は必ずある」と、先に決めておくことです。決めた所は探さず、残りだけを調べます。

```mermaid
flowchart LR
  inst["inst Seed<br/>Order = o1 + o2<br/>Item = i1 + i2<br/>items ni o1 -> i1"]
  cmd["run … for inst Seed"]
  inst --> cmd
  cmd --> fixed["決めた部分<br/>（探さない）"]
  cmd --> free["残りの部分<br/>（ソルバーが探す）"]
  fixed --> result["例 または 例なし"]
  free --> result
```

**uso800 では**: `inst 名前 { … }` で境界を書き、コマンドの `for` に `inst 名前` を付けます。原子は、バッククォート付きの新しい名前（`` `o1 ``）で書きます。

| 書き方 | 意味 |
|---|---|
| `Order = `o1 + `o2` | `Order` の原子は、ちょうどこれ |
| `Item in `i1 + `i2` | `Item` は、これより多くは入らない（上界） |
| `items ni `o1 -> `i1` | `items` に、この組は必ず入る（下界） |

```uso
sig Item {}
sig Order { items: set Item }
pred busy[o: Order] { #o.items > 1 }

inst Seed {
  Order = `o1 + `o2
  Item  = `i1 + `i2
  items ni `o1 -> `i1       // o1 は少なくとも i1 を持つ
}

inst Fixed {
  Order = `o1 + `o2
  Item  = `i1 + `i2
  items = `o1 -> `i1        // items は、ちょうどこれだけ
}

run FromSeed  { some o: Order | busy[o] } for 3 but inst Seed
run FromFixed { some o: Order | busy[o] } for 3 but inst Fixed
```

```text
$ uso800 run inst.uso --plain --cmd FromSeed
# run FromSeed
例あり
  スコープ: Item 2, Order 2, inst Seed, 4 bits（有界の検査）
  inst Seed: i1=I0, i2=I1, o1=O0, o2=O1

  原子:
    Item   I0 I1
    Order  O0 O1
  関係:
    items  O0 -> I0, O1 -> I0, O1 -> I1

  例の値: o = O1
  ……
$ uso800 run inst.uso --plain --cmd FromFixed
# run FromFixed
例なし（スコープ: Item 2, Order 2, inst Fixed, 4 bits）
  ……
```

`Seed` は `items` の一部だけを決めたので、残りを探す余地があります。`Fixed` は `items` をちょうど 1 組に決めたので、`busy`（2 つ以上持つ）を満たす注文はありえず、「例なし」になります。

**気をつけること**:

- スコープの数と `inst` が食い違うときの扱いは、次の 2 つに分かれます。
  - sig の個数を書いて、その数が `inst` の原子の数と合わないときは、スコープを黙って変えず、エラー（E0361）で止まります。たとえば `inst` が 2 つの原子を決めているのに `for 1 Order` と書いたときです。
  - 全体の既定の数（`for 3`）だけを書いたときは、`inst` の原子の数が使われます（上の例で `スコープ: Order 2` になった理由です）。
- 時間で変わる（`var`）フィールドで決められるのは、**最初の状態だけ**です。`init` に書くのと同じ意味です。
- `check inductive` や `unbounded steps`（[k-帰納法と無界の検査](03-checking.md#k-induction)）とは組み合わせられません（E0364）。
- `uso800 lean` で Lean に書き出すときは、`inst` つきのコマンドは書き出しません（警告 E0614）。

**詳しくは**: [文法 20 章](../../spec/grammar.md#20-部分インスタンスinstround-26)、[スコープ](#scope)、[インスタンスの列挙と探索](03-checking.md#next)

---

<a id="seq"></a>

## 列（seq）

> **一言で**: 「順番のある並び」を表す型です。`seq Song` は、`Song` の原子を、0 番目・1 番目・……と並べたものです。

**たとえ**: プレイリストです。同じ曲が 2 回入っていてもよく、順番に意味があります。ふつうの集合は順番を持たないので、順番が大事なものには `seq` を使います。

```mermaid
flowchart LR
  p0((P0)) -- "0 番目" --> s2((S2))
  p0 -- "1 番目" --> s1((S1))
```

**uso800 では**: フィールドの型に `seq 型` と書きます。

```uso
sig Song {}
sig Playlist { songs: seq Song }

run Two { some p: Playlist | #p.songs = 2 and not hasDups[p.songs] } for 3 but 3 seq
```

```text
$ uso800 run seq.uso --plain
# run Two
例あり
  スコープ: Song 3, Playlist 3, 3 seq, 4 bits（有界の検査）

  原子:
    Song      S0 S1 S2
    Playlist  P0 P1
    Int       0 1 2
  関係:
    songs  P0: [S2, S1], P1: [S2, S1, S1]

  例の値: p = P0
  ……
```

列を扱う演算は、`open` なしでそのまま使えます。`P0.songs`（0 番目と 1 番目の曲）の上で評価した値です。

| 式 | 値 | 意味 |
|---|---|---|
| `P0.songs` | `{0 -> S2, 1 -> S1}` | 添字と要素の組 |
| `first[P0.songs]` | `{S2}` | 最初の要素 |
| `last[P0.songs]` | `{S1}` | 最後の要素 |
| `at[P0.songs, 1]` | `{S1}` | 添字 1 の要素 |
| `inds[P0.songs]` | `{0, 1}` | 使われている添字 |
| `rest[P0.songs]` | `{0 -> S1}` | 最初を除いた列 |
| `add[P0.songs, S0]` | `{0 -> S2, 1 -> S1, 2 -> S0}` | 末尾に足す |

**気をつけること**:

- 長さの上限は `N seq` で決めます。書かなければ、`for N` の `N`（`for` もなければ 3）です。
- 添字は整数なので、列を使うと整数の原子（`Int  0 1 2`）が[宇宙](01-basics.md#univ)に入ります（警告 E0330）。添字は 0 から連続し、負にはなりません。
- 量化子の変数に `seq` は書けません（E0340）。フィールド・`fun` の戻り値・述語や操作の引数には書けます。
- 列の長さを超える添字を指す `setAt` や `insert` などは、列をそのまま返します。この扱いは、Alloy 本体で確かめていません。

**詳しくは**: [文法 16 章](../../spec/grammar.md#16-列seqround-16)、[スコープ](#scope)

---

<a id="module"></a>

## モジュール（module・open・private）

> **一言で**: 仕様をいくつかのファイルに分けたり、標準の部品（ライブラリ）を借りたりする仕組みです。

**たとえ**: 料理本から、ほかの本の「基本のだし」のページを借りるようなものです。借りたページの名前には、本の名前を付けて呼びます。

```mermaid
flowchart LR
  main["仕様のファイル<br/>mod.uso"]
  std["標準ライブラリ<br/>util/ordering"]
  own["自分のファイル<br/>lib/shapes.uso"]
  main -- "open util/ordering[Day] as d" --> std
  main -- "open lib/shapes as s" --> own
  std -. "d/first・d/next" .-> main
  own -. "s/Shape・s/nonempty" .-> main
```

**uso800 では**: ファイルの先頭に `open` を書きます。

| 書き方 | 意味 |
|---|---|
| `open util/ordering[Day] as d` | 標準の「全順序」を `Day` に使い、`d` という別名で呼ぶ |
| `open lib/shapes as s` | このファイルと同じフォルダの `lib/shapes.uso` を借りる |
| `module lib/shapes` | 借りられる側のファイルの先頭に書く（省略できる） |
| `private pred secret { … }` | モジュールの外からは見えない |

```uso
open util/ordering[Day] as d

sig Day {}

run Mid { some x: Day | some x >> d/prev and some x >> d/next } for 3
```

```text
$ uso800 run mod.uso --plain
# run Mid
例あり
  スコープ: d/Ord 1, Day 3（有界の検査）

  原子:
    d/Ord  d/Ord
    Day    D0 D1 D2
  ……
$ uso800 eval mod.uso --cmd Mid --expr 'd/next' --plain
{D0 -> D1, D1 -> D2}
```

標準ライブラリには、順序の `util/ordering` と真偽値の `util/boolean` があります。整数の `util/integer`、グラフの `util/graph`、関係の性質の `util/relation` もあります。

**気をつけること**:

- 借りた名前は、`別名/名前`（`d/first`）でも、別名なしの `first` でも呼べます。ただし、`uso800 eval` の式では、`d/first` のように別名をつけて書きます。
- `private` なものを外から使うと、エラー（E0805）になります。

次の 2 つのファイルでは、`s.uso` の `private` な `secret` を `own.uso` から使っています。

```uso
// s.uso
sig Thing {}
private pred secret { some Thing }

// own.uso
open s

run { s/secret } for 2
```

```text
$ uso800 check own.uso --plain
エラー: 1 件
own.uso:3:7: error[E0805]: 「s/secret」は `private` なので、モジュールの外からは使えません
3 | run { s/secret } for 2
  |       ^^^^^^^^
```

- `open util/ordering[Day]` をすると、`Day` の数は「ちょうど」になります。
- 借りたファイルの中の `check`・`run`・`test`・`example` は捨てられます。効くのは、いちばん外の仕様のものだけです。
- `..` や絶対パスで、ほかの場所のファイルは開けません（E0810）。ブラウザ版では、自分のファイルの `open` は使えません（E0808）。標準ライブラリは使えます。

**詳しくは**: [文法 15 章](../../spec/grammar.md#15-モジュールと標準ライブラリround-16)、[Alloy・Forge・Electrum・Quint](08-tools.md#alloy)

---

<a id="refinement"></a>

## 詳細化（refines）

> **一言で**: 細かく書いた設計（具象）が、大まかに書いた仕様（抽象）の許す動きしかしないことを、確かめる仕組みです。

**たとえ**: 大まかな間取り図と、部屋ごとの使い方まで書き込んだ詳細図です。詳細図の中で人が動ける道すじを、間取り図に重ねたとき、間取り図が許す動きの中に収まっているかを確かめます。

```mermaid
flowchart LR
  A0["抽象の状態<br/>Unpaid"] -- "pay" --> A1["抽象の状態<br/>Paid"]
  C0["具象の状態<br/>CUnpaid"] -- "auth" --> C1["具象の状態<br/>CAuthorized"]
  C1 -- "capture" --> C2["具象の状態<br/>CCaptured"]
  C0 -. "map（写す）" .-> A0
  C1 -. "map" .-> A1
  C2 -. "map" .-> A1
```

具象の `capture` は、写すと抽象の状態が変わらないので、抽象にとっては stuttering（何も変えない遷移）です。

**uso800 では**: `refines "抽象.uso" as A { … }` で、抽象の仕様と、写し方（`map`）、操作の対応（`simulates`・`stutters`）を書きます。`check refinement for …` が、責務ごとの `check` になります。

| 責務 | 破れたときに分かること |
|---|---|
| `INIT` | 初期状態が、抽象の初期状態に写らない |
| `GRD` | 具象がゆるすぎる（抽象が許さない遷移を許している） |
| `SIM` | 効果の誤り、触れてはいけない値の変更 |
| `INV` | 抽象の不変条件を破る状態に入る、写した値が型や多重度に合わない |
| `EN` | 具象が厳しすぎる（抽象が進めるのに、具象は止まっている） |

```text
$ uso800 check order-2phase-bad.uso --cmd 'refine/GRD/ship@A.ship' --plain
# check refinement GRD ship → A/ship
違反: 詳細化の責務 GRD ship → A/ship
  スコープ: CStatus 6, Item 2, Order 2, A/Status 4, 8 steps（有界の検査）
  ……
  state 0 から次の状態への具象の ship[o=O0] は、写した抽象の状態（Order.status: O0=A/Unpaid、Order.refunded: （空））で、抽象の A/ship のガードが成り立ちません（GRD: 具象がゆるすぎる。遷移の結果は Order.status: O0=A/Shipped、Order.refunded: （空））
```

**気をつけること**:

- 有界の検査です。スコープ（原子の数と steps）の外の食い違いは、見つかりません
- 写し方（`map`）が誤っていれば、見つかるのは写し方のずれだけです。`map` が仕様の意図に合っているかは、人が確かめます
- `map` は関数（具象の状態から、抽象の状態が 1 通りに決まる）だけです

**詳しくは**: [文法 24 章](../../spec/grammar.md#24-設計の詳細化refinescheck-refinementround-29)、[3.12.4](../03-language.md#3124-refines設計の詳細化)、手引き[refines で書く設計の詳細化](../../guide/refines-howto.md)

---

<a id="test"></a>

## テスト（test expect・example・性質の関係）

> **一言で**: 仕様について、「こうなるはず」という予想を書いておき、`uso800 test` で、その予想が当たるかを確かめる仕組みです。

**たとえ**: 理科の実験の「予想」欄です。「この薬品を混ぜると青くなるはず」と先に書いておき、実際にやってみて、当たったか外れたかを記録します。

```mermaid
flowchart LR
  subgraph tests["書くテスト"]
    te["test expect<br/>is sat / unsat / theorem"]
    ex["example<br/>（この具体的なインスタンスは仕様を満たすはず）"]
    rel["assert P is … Q<br/>（性質どうしの関係）"]
    suite["test suite for 述語<br/>（述語ごとにまとめる）"]
  end
  tests --> run["uso800 test"]
  run --> pass["PASS: 予想どおり"]
  run --> fail["FAIL: 予想が外れた<br/>（反例・例を見せる）"]
```

**uso800 では**: 3 種類のテストを書けます。結果は `uso800 test` で見ます。

**1. `test expect`**: 式とスコープを書き、「成り立つインスタンスがある（`is sat`）」「ない（`is unsat`）」「どのインスタンスでも成り立つ（`is theorem`。`is checked` も同じ）」のどれかを予想します（[sat と unsat](03-checking.md#sat)）。

**2. `example`**: 具体的な原子と関係の値を書き、「このインスタンスは、仕様と式を満たす」と予想します。原子は、バッククォート付きの名前（`` `U0 ``）で書きます。

**3. 性質の関係**: 2 つの式 P と Q の関係を予想します。

| 書き方 | 予想すること |
|---|---|
| `assert P is sufficient for Q` | P ならば Q（P は Q の十分条件） |
| `assert P is necessary for Q` | Q ならば P（P は Q の必要条件） |
| `assert P is consistent with Q` | P と Q が同時に成り立つインスタンスがある |
| `assert P is inconsistent with Q` | P と Q が同時に成り立つインスタンスはない |

```uso
sig User { boss: lone User }

pred HasBoss     { some u: User | some u.boss }
pred HasTwo      { (some disj a, b: User | some a) and HasBoss }
pred NoBossAtAll { no boss }

test expect {
  bossesExist:  { HasBoss } for 3 is sat
  noneIsUnsat:  { some User and NoBossAtAll and HasBoss } for 3 is unsat
}

example twoUsers is { HasBoss } for {
  User = `U0 + `U1
  boss = `U0 -> `U1
}

assert HasTwo   is sufficient for HasBoss for 3
assert HasTwo   is necessary for HasBoss for 3
assert HasBoss  is consistent with HasTwo for 3
assert HasBoss  is inconsistent with NoBossAtAll for 3
```

```text
$ uso800 test t.uso --plain
PASS  bossesExist  is sat  スコープ: User 3
PASS  noneIsUnsat  is unsat  スコープ: User 3
      矛盾の原因(must): test noneIsUnsat（t.uso:9）
PASS  HasTwo is sufficient for HasBoss  [holds] 十分条件がスコープの中で成り立ちました（`HasTwo` ならば `HasBoss`）  スコープ: User 3
      ……
FAIL  HasTwo is necessary for HasBoss  [counterexample] 反例: `HasBoss` を満たすのに `HasTwo` を満たさないインスタンスがあります（必要条件ではありません）  スコープ: User 3
        原子:
          User  U0
        関係:
          boss  U0 -> U0
PASS  HasBoss is consistent with HasTwo  [consistent] `HasBoss` と `HasTwo` は同時に成り立ちます（例あり）  スコープ: User 3
      ……
PASS  HasBoss is inconsistent with NoBossAtAll  [inconsistent] `HasBoss` と `NoBossAtAll` は同時には成り立ちません（両立しません）  スコープ: User 3
      ……
PASS  twoUsers  is example  スコープ: User 3
テスト: 7 件中 6 件合格, 1 件不合格, 0 件スキップ
```

`HasTwo is necessary for HasBoss` が `FAIL` なのは、反例があるからです。`HasBoss` を満たすのに、`HasTwo`（人が 2 人以上）を満たさないインスタンスがあります。人が 1 人で、自分が自分の上司になっている場合です。

**テストスイート**: `test suite for 述語 { … }` で、1 つの述語についてのテストをまとめられます。中に置けるのは、`example`・`assert P is … Q`・`test expect` だけです。結果は述語ごとの合計も出ます。

```uso
test suite for HasBoss {
  test expect { t1: { HasBoss } for 3 is sat }
  test expect { t2: { some User } for 3 is sat }
}
```

```text
PASS  t1  is sat  スコープ: User 3
PASS  t2  is sat  スコープ: User 3
suite for HasBoss: 2 件中 2 件合格, 0 件不合格, 0 件スキップ
テスト: 2 件中 2 件合格, 0 件不合格, 0 件スキップ
```

**気をつけること**:

- `PASS` の `is theorem`・`holds` も、[有界の検査](03-checking.md#bounded)の結果です。スコープの中で反例が見つからなかっただけで、証明ではありません。
- `is consistent with` が通らないとき（両立しない）は「空振り」です。警告（E0352）が、2 つの場合を区別します。片方だけでも成り立たない場合と、同時にだけ成り立たない場合です（[空振り](03-checking.md#vacuous)）。
- `assert 名前 { … }`（`check` で使う[表明](#assert)）と、`assert P is … Q`（テスト）は、名前の次が `{` かどうかで見分けます。
- `test suite for P` の中のテストが `P` を使っていないと、警告（E0350）が出ます。
- 参照の仕様（人が承認したもの）と見比べるテストの方法は、[参照の仕様に対するテスト](03-checking.md#against)を見てください。

**詳しくは**: [文法 3.8](../../spec/grammar.md#38-テストforge-から)、[文法 19 章](../../spec/grammar.md#19-性質の関係とテストのまとめround-19)、[文法 11 章（example）](../../spec/grammar.md#11-example-と入れ子の矢印round-9-の実装)

---

[← 前: 基本の考え方](01-basics.md) ・ [用語集の目次へ戻る](README.md) ・ [次: 検査の用語 →](03-checking.md)
