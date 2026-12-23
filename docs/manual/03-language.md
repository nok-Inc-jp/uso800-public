# 3. 言語リファレンス

uso800 の言語を、引ける形でまとめます。字句から、宣言・式・整数・文字列・列・時相・モジュール・部分インスタンス・コマンド・テストまで、書き方と意味を 1 項目ずつ説明します。入門（[2 章](02-tutorial.md)）を読み終えて、自分で仕様を書き始めた人が、「この書き方でよいか」を確かめる場所として使ってください。

例の仕様と出力は、実際に `uso800` で動かして確かめたものです。検査の意味（スコープ・ラッソ・無界の検査など）は [4 章](04-semantics.md)、結果の読み方は [5 章](05-results.md)、コマンドの引数は [6 章](06-commands.md)で説明します。

[仕様書の目次へ戻る](README.md)

## 3.1 仕様ファイルの形

仕様は、拡張子 `.uso` のテキストファイルです。中身は**宣言**の並びで、宣言の順番は自由です。`check` を、それが調べる `assert` より前に書いても動きます。

宣言は、5 つの仲間に分けて考えると見通しがよくなります。

```mermaid
flowchart TB
  F["仕様ファイル（.uso）"]
  F --> S["構造<br/>sig・enum・フィールド・invariant"]
  F --> B["振る舞い<br/>var・init・action"]
  F --> Q["問い<br/>assert・check・run"]
  F --> T["テスト<br/>test expect・example"]
  F --> M["道具立て<br/>module・open・inst・option"]
```

| 宣言 | 何を決めるか | 節 |
|---|---|---|
| `sig`・`enum` | どんな「もの」（原子）があるか | 3.3 |
| `invariant`・`init` | いつも成り立つこと・最初に成り立つこと | 3.4 |
| `pred`・`fun`・`let` | 名前を付けた条件・式 | 3.4 |
| `assert` | 確かめたいこと | 3.4 |
| `action` | 状態の変え方 | 3.10 |
| `check`・`run` | 検査の依頼 | 3.14 |
| `test expect`・`example`・`assert P is … Q` | テスト | 3.15 |
| `module`・`open` | ファイルの分け方 | 3.12 |
| `inst` | 一部だけ決めたインスタンス | 3.13 |
| `option` | 検査の細かい設定 | 3.14 |

波括弧 `{ }` の中には、式を区切り記号なしで並べます。並べた式は、すべて成り立つ（`and`）という意味です。

```uso
invariant Sample {
  some Role          // 1 つめの式
  no Role & Perm     // 2 つめの式。1 つめと and になる
}
```

1 つ気をつけることがあります。行の先頭が `-`・`+`・`&` のような二項演算子の記号だと、前の行の続きとして読まれます。たとえば、次の 2 行は 2 つの式ではなく、`p[1] - 1 = 1` という 1 つの式です。

```uso
sig A {}
pred p[n: Int] { n = 1 }
run { p[1]
  -1 = 1 }
```

```text
仕様が読めません（2 か所）
cont.uso:3:7: error[E0301]: 集合（関係）が必要な場所に真偽値があります（`some` などの多重度で真偽値にできますが、逆はできません）
3 | run { p[1]
  |       ^^^^

cont.uso:4:4: error[E0301]: 集合（関係）が必要な場所に整数があります（整数は `Int` の集合として使えます。整数 1 つを集合の要素として足すときは `{ x: Int | x = その値 }` と書きます）
4 |   -1 = 1 }
  |    ^
```

行頭に記号が来そうなときは、式を括弧で包んでください。

検査の前に、`uso800 parse` で構文解析と型検査だけをかけられます。3.3.2 の仕様（`sigs.uso`）で試すと、次のように出ます。

```sh
uso800 parse sigs.uso
```

```text
読めました！ 宣言 8 個・コマンド 1 個
```

詳しくは、草案の [grammar.md の 5 章](../spec/grammar.md#5-ebnf抜粋)にあります。

## 3.2 字句

### 3.2.1 コメントと空白

コメントは 2 通りです。空白・改行は、トークンの区切り以外には意味がありません。

```uso
// 行末までがコメント
/* 複数行の
   コメント */
```

`/*` を閉じ忘れると、`E0103`（ブロックコメントが閉じていません）になります。

### 3.2.2 名前

名前は、英字か `_` で始まり、英数字と `_` が続く文字列です（`[A-Za-z_][A-Za-z0-9_]*`）。大文字と小文字は区別します。日本語の名前は使えません。

sig と enum の名前は、大文字で始めることを勧めます。小文字で始めると、警告 `E0204` が出ます（エラーではありません）。

```text
e3.uso:1:5: warning[E0204]: sigの名前 `user` は大文字で始めるのがおすすめです
1 | sig user {}
  |     ^^^^

読めました！ 宣言 1 個・コマンド 0 個
```

フィールド・述語・変数の名前は、小文字でも大文字でもかまいません。

モジュールの名前だけは、`/` でつないだ形（`util/ordering`・`o/first`）を、1 つの名前として読みます。`/` の両側は名前で、空白は入れません。

### 3.2.3 予約語

次の語は、名前に使えません。使うと `E0205`（予約語なので名前に使えません）になります。

```text
sig abstract extends in one lone some set no all disj var enum
pred fun let action init invariant assert check run test expect example
always eventually after until releases before once historically since triggered
steps for but exactly bits seq
and or not implies iff else
univ none iden Int String sum
deadlock option fact
```

Alloy から来た人は、予約語の多さに気をつけてください。`steps`・`bits`・`seq` も予約語なので、フィールド名に使えません。`before`・`after`・`once` などの時相の語も同じです。

```text
仕様が読めません（1 か所）
w2.uso:1:9: error[E0205]: `steps` は予約語なので名前に使えません
1 | sig S { steps: lone S }
  |         ^^^^^
```

予約語を名前に使ったときは `E0205` だけが出ます。同じ予約語を `.` の右（`a.seq`）に書いても、`E0201` は続けて出ません（宣言で `E0205` になっていない予約語を `.` の右に書くと、これまでどおり `E0201` です）。

`fact` も予約語ですが、使うと専用のエラー `E0501` になります。`init` か `invariant` を使います（3.4.1）。

次の語は**予約語ではありません**。決まった場所に書いたときだけ、特別な意味になります。ほかの場所では、ふつうの名前として使えます。

| 語 | 特別な意味になる場所 |
|---|---|
| `module`・`open`・`private`・`as` | 宣言の先頭・`open` の末尾 |
| `refines`・`map`・`simulates`・`stutters` | `refines "…" as A { … }` の宣言と、その中（3.12.4） |
| `inst`・`ni` | `inst` の宣言・コマンドのスコープ |
| `fair`・`strong`・`any` | `action` の前 |
| `unbounded` | `steps` の前 |
| `inductive` | `check` の次の名前の前 |
| `minimize`・`maximize`・`atoms` | コマンドの末尾の目的 |
| `is`・`sat`・`unsat`・`theorem`・`checked` | `test expect` の末尾 |
| `sufficient`・`necessary`・`consistent`・`inconsistent`・`with` | `assert P is … Q` |
| `suite` | `test suite for` |

### 3.2.4 リテラル

整数は、10 進数の `0`・`42`・`-3` です。負の数は、式の先頭に来て、`-` の直後に数字が続くときだけ、1 つの数として読みます。`a - 3` と `a -3` は、どちらも引き算です。

文字列は、二重引用符で囲みます（`"alice"`）。1 行に収めます。中の `\"`・`\\`・`\n`・`\t` が使えます。

原子のリテラルは、バッククォートの後ろに名前を付けた形です（`` `o1 ``）。`inst` と `example` で使います（3.13・3.15）。

### 3.2.5 記号

記号は ASCII だけです。`∈`・`→` のような記号を書くと、`E0101` になります。置き換えの修正案が付きます。

```text
仕様が読めません（1 か所）
e1.uso:2:20: error[E0101]: `∈` は使えません（記号は ASCII だけです）
2 | run { all a: A | a ∈ A }
  |                    ^
  = 修正案: `∈` を `in` に置き換える
```

論理の記号には、語と記号の 2 通りの書き方があります。意味は同じです。

| 語 | 記号 |
|---|---|
| `not` | `!` |
| `and` | `&&` |
| `or` | `\|\|` |
| `implies` | `=>` |
| `iff` | `<=>` |

## 3.3 sig とフィールド

### 3.3.1 sig

[sig](glossary/02-language.md#sig)は、原子の種類の宣言です。波括弧の中には、フィールドを書きます（なければ `{}`）。

```uso
sig Role {}
sig Perm {}
```

名前をカンマでつなぐと、同じ形の sig を 1 度に宣言できます（`sig A, B {}`）。

sig の前に、次の修飾を付けられます。

| 書き方 | 意味 |
|---|---|
| `abstract sig A {}` | `A` の原子は、必ずどれかの子の原子です。`A` 専用の原子はありません |
| `one sig A {}` | 原子がちょうど 1 つ |
| `lone sig A {}` | 原子が 0 個か 1 つ |
| `some sig A {}` | 原子が 1 つ以上 |
| `var sig A {}` | 原子がいるかどうかが、状態ごとに変わる（3.3.5） |

`one sig` の数は 1 に決まっているので、スコープ（3.14.2）に `for 5 A` と書くと、`E0310`（`one sig A` の数は 1 に決まっています）になります。

### 3.3.2 継承 `extends` と部分集合 `in`

`extends` で、sig の親子を作ります。同じ親の子どうしは、互いに重なりません。

`in` で、部分集合の sig を作ります。[部分集合の sig](glossary/02-language.md#subset-sig)は、自分の原子を持たず、親の原子のうちの一部です。ほかの sig と重なってかまいません。

```uso
abstract sig Animal {}
sig Dog extends Animal {}
sig Cat extends Animal {}
sig Stray in Animal {}        // Dog にも Cat にも重なれる
```

```mermaid
flowchart TB
  Animal["abstract sig Animal"]
  Dog["sig Dog"]
  Cat["sig Cat"]
  Stray["sig Stray in Animal"]
  Dog -->|"extends"| Animal
  Cat -->|"extends"| Animal
  Stray -.->|"in"| Animal
```

親には、`+` でつないだ和も書けます（`sig B in A + C {}`）。

部分集合の sig に `one`・`lone`・`some` を付けると、その sig の原子の数の制約になります。`one sig O in A {}` は、「`A` の原子のうち、ちょうど 1 つが `O`」という意味です。

実際に動かすと、`Stray` が `Cat` の原子と重なる例が出ます。

```uso
abstract sig Animal {}
sig Dog extends Animal {}
sig Cat extends Animal {}
one sig Owner {
  pets: set Animal,
  best: lone Animal,
}
lone sig Vet {}
some sig Shelter {}
sig Stray in Animal {}
enum Color { Red, Green, Blue }

run { some Stray } for 3
```

```text
# run
ほんとの例も見つけました
  スコープ: Animal 3・Owner 1・Vet 1・Shelter 3・Color 3（有界の検査です）

  原子:
    Cat      C0 C1
    Owner    Owner
    Shelter  S0
    Color    Red Green Blue
  部分集合（in）:
    Stray  C1
  関係:
    pets  （空）
    best  Owner -> C0
```

次のものは、エラーです。

- 継承の循環・自分自身の継承・`abstract` な部分集合 sig・部分集合 sig の `extends` は、`E0311` です
- `extends` に `+` で複数の親を書くと、`E0201` です。`in A + B` と書きます
- 部分集合 sig にスコープの数を付けると、`E0310` です。親に付けます

詳しくは、草案の [13 章](../spec/grammar.md#13-部分集合の-sigdisj-の中の矢印round-16)にあります。

### 3.3.3 enum

[enum](glossary/02-language.md#enum)は、値が決まった種類です。値の最後のカンマは、あってもなくてもかまいません。

```uso
enum Level { Public, Internal, Secret }
```

`enum` は、`abstract sig Level {}` と、値ごとの `one sig Public extends Level {}` を省略して書ける形です。値の名前（`Public`）は、そのまま式に書けます。値の数はスコープで変えられません。`for 5 Level` は `E0310` です。

enum を `extends` で継承することはできません。

### 3.3.4 フィールド

フィールドは、sig の波括弧の中に、`名前: 型` の形で書きます。カンマで区切り、最後のカンマは省けます。

```uso
sig Role {}
sig Perm {}
sig Doc {}
sig User {
  roles: set Role,           // 0 個以上
  boss: lone User,           // 0 個か 1 個
  home: one Doc,             // ちょうど 1 個（多重度を書かないときの既定）
  tags: some Perm,           // 1 個以上
}
```

型の前に、[多重度](glossary/02-language.md#multiplicity)を書きます。

| 多重度 | 意味 |
|---|---|
| `one` | ちょうど 1 つ（`A` のような 1 項の型で、書かなければこれ） |
| `lone` | 0 個か 1 つ |
| `some` | 1 つ以上 |
| `set` | 0 個以上（制約なし） |

型が `A -> B` のような矢印の形のときは、書かなければ `set` です。

**矢印の多重度**は、矢印の左右に `one`・`lone`・`some` を書きます。フィールドの型の宣言の中だけで書けます。式の中に書くと `E0202` です。

```uso
sig K {}
sig V {}
sig S {
  m: K -> one V,         // 各 K に、V がちょうど 1 つ（関数）
  n: K lone -> V,        // 各 V に、K が高々 1 つ
}
```

`A set -> B` のように `set` を矢印のそばに書くと、`E0201` です（書かないのと同じ意味なので、消します）。

フィールドは、ほかにも次の修飾を持てます。

```uso
sig A {
  disj f, g: set B,      // 同じ持ち主 a の中で、a.f と a.g は重ならない
  k: disj set B,         // 持ち主が違えば、k の値は重ならない
  var status: one Mode,  // 状態ごとに値が変わる（3.3.5）
  log: seq Item,         // 列（3.9）
}
```

フィールドの名前は、sig ごとに別の空間です。同じ名前のフィールドが複数の sig にあるときは、`x.f` の形なら `x` の型で決まります。裸の名前 `f` は `E0312`（どれか決められません）です。`inst`・`--inst-from` の JSON には、持ち主の sig で区別して書く形がないので、同じ名前のフィールドは渡せません。文が、どの sig にあるかと、仕様の側で名前を分けること（`a_x`・`c_x` など）を案内します（Round 67）。

### 3.3.5 状態を持つフィールドと sig（var）

`var` を付けたフィールドは、トレースの状態ごとに値が変わります。付けないフィールドは、全状態で同じ値です。

```uso
enum Mode { Off, On }
sig Lamp {
  var mode: one Mode,        // 状態ごとに変わる
  id: one Int,               // ずっと同じ
}
var sig Session {}           // いる・いないが、状態ごとに変わる
```

`var` は、[状態](glossary/04-temporal.md#state)を持つ仕様（`init`・`action` を書く仕様）で使います。`var` が 1 つもない仕様は、状態が 1 つだけの、構造の仕様です。

## 3.4 制約と名前付きの式

### 3.4.1 invariant と init

`invariant` は、すべての状態で成り立つルールです。`init` は、最初の状態だけで成り立つルールです。どちらも、波括弧の中に式を並べます。`invariant` には名前を付けられます。名前は、矛盾の原因（unsat core）の表示に使われます。

```uso
init {
  all o: Order | o.status = Unpaid        // 最初の状態でだけ
}
invariant NoSelfManager {                 // すべての状態で
  all u: User | u.manager != u
}
```

Alloy の `fact` に当たるのは `invariant` です。`fact` と書くと、`E0501` になります。

```text
仕様が読めません（1 か所）
fact.uso:2:1: error[E0501]: `fact` は使えません。最初の状態だけなら `init`、すべての状態なら `invariant` を使ってください
2 | fact NoSelf { all a: A | a.next != a }
  | ^^^^
  = 修正案: `fact` を `invariant` に置き換える
```

状態を持たない仕様では、`invariant` が、いつも成り立つルールそのものです。[init と invariant](glossary/02-language.md#fact)の用語集も見てください。

### 3.4.2 pred

`pred` は、名前を付けた条件です。引数は `[ ]` の中に、`名前: 型` で書きます。同じ型なら、`a, b: A` とまとめられます。引数がなければ、`[ ]` を省けます。

```uso
pred hasPerm[u: User, p: Perm] { p in u.roles >> grants }
pred anyone { some User }
```

呼び出しは `hasPerm[u, p]` です。引数のない述語は、名前だけで呼べます（`anyone`）。

`[ ]` を取るのは、述語と関数の呼び出しだけです。関係（フィールド）に値を当てて引く `r[k]` の形（Alloy の箱の結合）は書けないので、`k >> r`（または `k.f`）と書きます。3 項のフィールド `v: Gene -> one Int` の `k` の値は、`k >> g.v` です。書いてしまうと、構文の誤り `E0201` が、この書き方を案内します。

引数の型には、`set`・`lone`・`some` も書けます。`all disj` のように、引数に `disj` も付けられます。

**再帰は使えません**。述語・関数・マクロが自分自身を（間接的にも）呼ぶと、`E0308` です。

`run` に述語の名前を渡すと、その述語を満たす引数を探します（3.14.1）。

### 3.4.3 fun

`fun` は、名前を付けた式です。戻り値の型を、引数の後ろの `:` で書きます。

```uso
fun perms[u: User]: set Perm { u.roles >> grants }
fun total[s: set Item]: Int { sum i: s | i.price }
fun pair[x: A]: A -> A { x -> x.f }
```

戻り値の型には、`one`・`lone`・`some`・`set`・`seq` が付けられます。整数を返すときは `Int` です。

### 3.4.4 let（マクロ）

トップレベルの `let` は、名前を付けた式のひな形です。引数に型を書きません。使った場所で、引数に入った式の型が決まります。

```uso
let owned[x] = x.roles
let both = Perm & Perm
```

式の中の `let` は、別のものです（3.6.3）。

### 3.4.5 assert

`assert` は、確かめたいことに名前を付けます。波括弧の中に、式を並べます。`check 名前` が、この表明を破るインスタンス（反例）を探します。

```uso
assert PermsAreSubset { all u: User | perms[u] in Perm }
check PermsAreSubset for 3
```

名前の空間は、全体で 2 つです。sig・enum の値・述語・関数・マクロ・操作が 1 つの空間で、表明がもう 1 つです。述語と表明は同じ名前でもかまいません。同じ空間に同じ名前を 2 回宣言すると、`E0306` です。

```text
仕様が読めません（1 か所）
dup.uso:2:5: error[E0306]: 「A」は既にsigとして宣言されています
2 | sig A {}
  |     ^
```

`assert P is sufficient for Q` のような、性質の関係の書き方もあります（3.15.3）。

## 3.5 関係の式

uso800 の式は、すべて[関係](glossary/01-basics.md#relation)です。1 つの原子は「1 項で 1 組だけの関係」、フィールドは「持ち主を先頭にした 2 項以上の関係」です。この節の例は、次の仕様の上で評価した値です。

```uso
abstract sig Node { next: set Node, tag: lone Tag }
one sig N0, N1, N2 extends Node {}
sig Tag {}
invariant Chain { next = N0 -> N1 + N1 -> N2 }
run Show { no Tag } for 3
```

`run Show` の例は、`next` が `N0 -> N1` と `N1 -> N2` の 2 組だけになります。この例の上で `uso800 eval rel.uso --expr "式"` を打つと、式の値が分かります。

```mermaid
flowchart LR
  N0["N0"] -->|"next"| N1["N1"] -->|"next"| N2["N2"]
```

### 3.5.1 基本の式

| 書き方 | 意味 | 例 | 値 |
|---|---|---|---|
| 名前 | sig・フィールド・変数・述語など | `Node` | `{N0, N1, N2}` |
| `univ` | すべての原子の集合 | `univ` | `{N0, N1, N2}` |
| `none` | 空の集合 | `none` | `{}` |
| `iden` | 恒等関係（自分自身との組） | `iden` | `{N0 -> N0, N1 -> N1, N2 -> N2}` |
| `#e` | 要素（組）の数。整数 | `#Node` | `3` |
| `p[x, y]` | 述語・関数・マクロの呼び出し | `perms[u]` | |

### 3.5.2 集合の演算

| 書き方 | 意味 | 例 | 値 |
|---|---|---|---|
| `a + b` | 和 | `N0 + N1 - N1` | `{N0}` |
| `a & b` | 共通部分 | `Node & (N1 + N2)` | `{N1, N2}` |
| `a - b` | 差 | `Node - N0` | `{N1, N2}` |
| `a -> b` | 直積（組を連結） | `N0 -> N1` | `{N0 -> N1}` |

`->` は、右結合です（`N0 -> N1 -> N2` は 3 項の関係）。

### 3.5.3 結合：`.` と `>>`

関係の[結合](glossary/01-basics.md#join)には、2 つの書き方があります。どちらも、左の関係の最後の列と、右の関係の最初の列を突き合わせて、その列を落とします。

| 書き方 | 使える形 | 例 | 値 |
|---|---|---|---|
| `x.f` | 左は 1 項の集合、右は**フィールド名** | `N0.next` | `{N1}` |
| `x.f.g` | 続けて書ける | `N0.next.next` | `{N2}` |
| `r >> s` | 左右とも、どんな関係でもよい | `next >> next` | `{N0 -> N2}` |
| `x >> f` | `x.f` と同じ | `N0 >> next` | `{N1}` |

`.` は、フィールドを引くための書き方に絞ってあります。右に書けるのはフィールド名だけで、左は 1 項の集合に限ります。左が 2 項以上の関係だと、`E0302` で、`>>` を使う修正案が出ます。

```text
その式は読めません（1 か所）
  [E0302] 1:1  `.` の左辺は 1 項の集合に限ります（2 項です）。関係の結合は `next >> next` と書きます
    next.next
    ^^^^^^^^^
    修正案: `next >> next` と書く（next >> next）
```

`--plain` を付けると、先頭の行は「エラー: 式に 1 件」になります。

右にフィールド名以外を書いたときは、`E0201` です（`N2 in N0.^next` は `N0 >> ^next` と書きます）。`q.^next`・`q.*f`・`q.~f` のように `^`・`*`・`~` が続くときは、診断の修正案に `.^` を ` >> ^` に直す書き方（`q >> ^next`）が付きます。Alloy では `.` が結合のすべてを受け持ちますが、uso800 は、この 2 つに分けて、書き間違いを早く見つけられるようにしています。

`.` は、`'`（3.10）と並んで、すべての演算子より強く結びます。`~next.next` は `~(next.next)` と読まれ、`.` の左が 2 項の `next` になるので、`E0302` です。

### 3.5.4 閉包と転置

| 書き方 | 意味 |
|---|---|
| `~r` | 転置（各組の向きを逆に） |
| `^r` | 1 回以上たどる（[推移閉包](glossary/01-basics.md#closure)） |
| `*r` | 0 回以上たどる（反射推移閉包） |

`next` の上で評価すると、次の値になります。

```text
~next = {N1 -> N0, N2 -> N1}
^next = {N0 -> N1, N0 -> N2, N1 -> N2}
*next = {N0 -> N0, N0 -> N1, N0 -> N2, N1 -> N1, N1 -> N2, N2 -> N2}
```

閉包は、近似しません。スコープの中のすべての道を、正確にたどります。よく使う形は、「`x` から `r` で行き着く先」の `x >> ^r` と、「循環がない」の `no x: A | x in x >> ^r` です。

```text
N0 >> ^next = {N1, N2}
```

### 3.5.5 制限・上書き

| 書き方 | 意味 | 例 | 値 |
|---|---|---|---|
| `s <: r` | 定義域の制限（最初の列が `s` の組だけ） | `N0 <: next` | `{N0 -> N1}` |
| `r :> s` | 値域の制限（最後の列が `s` の組だけ） | `next :> N2` | `{N1 -> N2}` |
| `r ++ s` | 上書き（`s` に最初の列がある組は、`r` から外す） | `next ++ (N0 -> N2)` | `{N0 -> N2, N1 -> N2}` |

### 3.5.6 内包

`{x: A | F}` は、条件 `F` を満たす `x` の集合です。変数が複数なら、組の集合になります。

```text
{n: Node | some n.next} = {N0, N1}
{a, b: Node | a.next = b} = {N0 -> N1, N1 -> N2}
```

### 3.5.7 条件式

`F implies a else b` は、`F` が成り立てば `a`、そうでなければ `b` の値を持つ式です（`=>` と `else` でも書けます）。`else` は、いちばん近い `implies` に付きます。

```text
N0.next = N1 implies N1 else N2 = {N1}
```

`else` のない `F implies G` は、論理式です（3.6）。

## 3.6 論理式と量化子

### 3.6.1 比較と多重度

| 書き方 | 意味 |
|---|---|
| `a in b` | `a` は `b` の部分集合 |
| `a = b`・`a != b` | 等しい・等しくない |
| `a < b`・`a > b`・`a <= b`・`a >= b` | 整数の大小 |
| `no e`・`some e`・`lone e`・`one e` | `e` の要素が 0 個・1 個以上・高々 1 個・ちょうど 1 個 |

比較は、続けて書けません（`a = b = c` は `E0201`）。括弧で区切ります。

比較の前に `not`・`!` を付けると、その比較の否定になります（Alloy と同じ）。`a !in b`・`a not in b` は `not (a in b)` と、`a not = b` は `a != b` と同じ意味です。`<`・`>`・`<=`・`>=` にも付けられます（`#a !< 2`）。`!=` の前には付けられません。

### 3.6.2 論理結合子

`not`・`and`・`or`・`implies`・`iff` を使います（3.2.5 の記号でも書けます）。

`and` と `or` を括弧なしで混ぜると、警告 `E0203` が出ます。優先順位を覚えていても、読む人が迷うからです。

```text
e4.uso:2:31: warning[E0203]: `and` と `or` を括弧なしで混ぜています。意図どおりか括弧で確かめてください
```

### 3.6.3 量化子と let

[量化子](glossary/02-language.md#quantifier)は、`種類 変数: 定義域 | 本体` の形です。

```uso
all u: User | some u.roles                  // すべての u について
some u: User | no u.roles                   // ある u について
no u: User | u in u.boss                    // そういう u はない
lone u: User | u.boss = u                   // 高々 1 つ
one u: User | no u.boss                     // ちょうど 1 つ
all a, b: User | a.boss = b.boss            // 組 (a, b) すべてについて
all disj a, b: User | a != b                // 互いに異なる 2 つについて
sum i: Item | i.price                       // 整数の総和（量化子の一種）
```

変数は、カンマで区切って複数書けます。`no x, y: A | F` は、「`F` を満たす組 `(x, y)` が 1 つもない」という意味です。`lone`・`one` も、組で数えます。

`disj` を付けると、変数の原子が互いに異なるものだけを調べます。

本体は、右に続く式を最後まで含みます。`|` の後ろを括弧で包む必要はありません。

定義域には、`set`・`lone`・`some` を付けられません。`all s: set Item | …` は `E0390` です（集合の集合を動く量化は使えません）。

`let` は、式の中で名前を束ねます。

```text
let a = N0, b = N1 | a.next = b = true
```

束縛は前から順に効きます。後ろの束縛は、前の名前を使えます。

状態を持つ仕様では、量化子の定義域は、その時点の状態で決まります。`let` の値は、束縛した時点で固定されます。

## 3.7 整数

整数は、関係と分けた別の型です。ビット幅は、コマンドの `N bits` で決めます。既定は 4 ビットで、表せる数は -8〜7 です。

整数の原子が `univ` や `iden` に入るのは、仕様のどこかに `Int` と書いたときだけです。

```uso
sig Item { price: one Int }
```

### 3.7.1 演算

| 書き方 | 意味 |
|---|---|
| `plus[a, b]`・`minus[a, b]`・`mul[a, b]` | 足す・引く・掛ける |
| `div[a, b]`・`rem[a, b]` | 商・余り（0 に向かって丸める。`div[-7, 2]` は `-3`） |
| `a < b`・`a > b`・`a <= b`・`a >= b` | 大小の比較 |
| `a = b`・`a != b` | 等しい・等しくない |
| `#e` | 要素の数 |
| `sum x: A \| e` | `e` の合計 |

`+` と `-` は、集合の演算です。整数に使うと、`E0301` になります。`x in 1 + 2`（「1 か 2」）の意味で書いたときも同じで、文が `x = 1 or x = 2` の書き方を添えます（Round 99）。整数 1 つを集合に足したい（`S.names + plus[n, 1]`）ときは、集合が必要な場所に整数がある E0301 になり、文が `{ x: Int | x = その値 }` の書き方を添えます（Round 100）。

```text
その式は読めません（1 か所）
  [E0301] 1:1  整数に `+` は使えません（集合の演算です）。整数の計算は `plus[a, b]` と書きます。「1 か 2」を言いたいときは `x = 1 or x = 2`（`x in 1 + 2` とは書けません）
    7 + 1
    ^^^^^
```

`util/integer` を開くと、`add`・`sub`・`negate`・`inc`・`dec`・`signum`・`max[es]`・`min[es]` などの名前が足されます（3.12.3）。

整数と、整数だけの 1 項の関係は、比較・演算・引数で、互いに使えます。`i.price` のように、フィールドの値を整数として比べられます。

`#` は `+`・`-` より弱く結ぶので、`#N0.next + 1` は `#(N0.next + 1)` になります。足し算は `plus[#N0.next, 1]` と書きます（3.16）。

### 3.7.2 桁あふれ

[桁あふれ](glossary/03-checking.md#bits)は、計算の結果が、ビット幅で表せる数を超えることです。既定では、桁あふれした式を含むインスタンスは、**そもそも調べる対象から外します**。0 での除算・剰余も同じです。

次の表明は、`price` が 7 のとき、`plus[7, 1]` が 4 ビットに収まらないので、反例になれません。

```uso
sig Item { price: one Int }
assert NextIsLarger { all i: Item | plus[i.price, 1] > i.price }
check NextIsLarger for 2 Item, 4 bits
```

```text
# check NextIsLarger
-u0 嘘は見つかりませんでした（Item 2・4 bits のスコープで）
  矛盾の原因: assert NextIsLarger（ovf.uso:2）
  （整数の注意）整数は 4 bits（-8〜7）で調べています。桁あふれするインスタンスは数えていません（桁あふれした式は、真でも偽でもない扱いです）。0 での除算・剰余も同じ扱いです。巻き戻したいときは `option overflow = wrap`
```

「反例なし」が、桁あふれで消えた反例を含んでいるかもしれない、と気づかせるための注意です。巻き戻す設定にすると、`plus[7, 1]` が `-8` になり、反例が出ます。

```uso
option overflow = wrap
```

```text
# check NextIsLarger
0o0 嘘はっけん！ NextIsLarger は守られていません
  スコープ: Item 2・4 bits（有界の検査です）

  原子:
    Item  I0
    Int   7
  関係:
    price  I0 -> 7

  i = I0 のとき NextIsLarger が成り立ちません
  （ovf2.uso:3  assert NextIsLarger { all i: Item | plus[i.price, 1] > i.price }）
  （整数の注意）整数は 4 bits（-8〜7）で調べています。桁あふれは巻き戻します（`option overflow = wrap`）。0 での除算・剰余は未定義として、桁あふれと同じく数えません
```

リテラルも、ビット幅で表せる数に収まる必要があります。4 ビットで `10` と書くと、既定では、その式が真でも偽でもない扱いになります。

## 3.8 文字列

文字列リテラル（`"alice"`）は、原子を 1 つ作ります。同じ文字列は、同じ原子です。`String` は、そのコマンドの仕様から届くリテラルの原子すべての集合です。リテラルが 1 つもなければ、`String` は空です。

```uso
sig User { name: one String }
invariant { all u: User | u.name = "alice" or u.name = "bob" }
run Two { some disj a, b: User | a.name = "alice" and b.name = "bob" } for 3 User
```

```text
# run Two
ほんとの例も見つけました
  スコープ: User 3（有界の検査です）

  原子:
    User    U0 U1
    String  "alice" "bob"
  関係:
    name  U0 -> "bob", U1 -> "alice"

  例の値: a = U1、b = U0
```

文字列にできることは、等しいかどうか（`=`・`!=`・`in`）を調べることだけです。連結・長さ・部分文字列は、ありません。文字列は、「名前の違い」を表すための原子と考えてください。

## 3.9 列（seq）

`seq T` は、添字が 0 から連続して並んだ、`T` の列です。フィールドの型・`fun` の戻り値・述語や操作の引数に書けます。量化子の定義域には書けません（`E0340`）。

Alloy の整数の足し算 `add[a, b]` は、uso800 では列の関数 `add[s, e]`（列の末尾に要素を足す）に解決されるので、整数を渡すと `E0340` になります。メッセージが「整数の足し算は `plus[a, b]` と書きます」と案内します。

```uso
sig Item {}
sig Box { items: seq Item }
```

列の長さの上限は `N seq` で決めます。書かなければ `for N` の N で、`for` もなければ 3 です。添字は整数の原子なので、列を使う仕様では、整数の注意（3.7.2）も出ます。

列の演算は、名前を呼ぶだけで使えます（`open` は要りません）。主なものを挙げます。

| 書き方 | 意味 |
|---|---|
| `first[s]`・`last[s]` | 最初・最後の要素（空なら空） |
| `rest[s]`・`butlast[s]` | 最初・最後を除いた列 |
| `at[s, i]` | 添字 `i` の要素 |
| `elems[s]`・`inds[s]` | 要素の集合・使われている添字の集合 |
| `add[s, e]` | 末尾に足す |
| `append[s, t]` | `s` のあとに `t` をつなぐ |
| `setAt[s, i, e]`・`insert[s, i, e]`・`delete[s, i]` | 置き換え・挿入・削除 |
| `subseq[s, from, to]` | 部分列 |
| `isEmpty[s]`・`hasDups[s]` | 空か・同じ要素が 2 回以上あるか |
| `idxOf[s, e]`・`lastIdxOf[s, e]`・`indsOf[s, e]` | 要素の添字 |
| `lastIdx[s]`・`afterLastIdx[s]` | 最後の添字・次に使える添字 |

自分で同じ名前の述語・関数・フィールドを定義すると、そちらが優先されます。

```uso
sig Item {}
sig Box { items: seq Item }
assert FirstIsNotLast {
  all b: Box | some b.items implies first[b.items] != last[b.items]
}
check FirstIsNotLast for 3 Box, 3 Item, 3 seq, 4 bits
```

```text
# check FirstIsNotLast
0o0 嘘はっけん！ FirstIsNotLast は守られていません
  スコープ: Item 3・Box 3・3 seq・4 bits（有界の検査です）

  原子:
    Item  I0 I1
    Box   B0
    Int   0
  関係:
    items  B0: [I1]

  b = B0 のとき FirstIsNotLast が成り立ちません
  どの項がうそ？
    真  some b.items
    偽 <-  first[b.items] != last[b.items]
  （seq.uso:4  all b: Box | some b.items implies first[b.items] != last[b.items]）
  （整数の注意）整数は 4 bits（-8〜7）で調べています。桁あふれするインスタンスは数えていません（桁あふれした式は、真でも偽でもない扱いです）。0 での除算・剰余も同じ扱いです。巻き戻したいときは `option overflow = wrap`
```

要素が 1 つの列は、最初と最後が同じです。`B0: [I1]` の表示は、持ち主 `B0` の列が `I1` 1 つだけ、という意味です。

詳しくは、草案の [16 章](../spec/grammar.md#16-列seqround-16)にあります。用語集は[列](glossary/02-language.md#seq)です。

## 3.10 操作（action）

[操作](glossary/04-temporal.md#action)は、状態から次の状態への、1 回の変わり方です。`var` を持つ仕様で、トレースの遷移を作る部品になります。

```uso
enum Mode { Off, On }

sig Person {}
sig Lamp {
  var mode: one Mode,
  var user: lone Person,         // 最後に点けた人
}

init { all l: Lamp | l.mode = Off and no l.user }

action turnOn[l: Lamp, p: Person] {
  l.mode = Off                   // ガード（今の状態の条件）
  l.mode' = On                   // 次の状態
  l.user' = p
}

action turnOff[l: Lamp] {
  l.mode = On
  l.mode' = Off                  // user には触れない。自動で変わらない
}
```

```mermaid
flowchart LR
  Off["mode = Off"] -->|"turnOn[l, p]<br/>user' = p"| On["mode = On"]
  On -->|"turnOff[l]<br/>user は変わらない"| Off
```

引数の書き方は、述語と同じです。本体には、式を並べます。次の 2 種類の式が、混ざって書かれます。

- **ガード**: 今の状態だけを見る条件で、`'` を含みません。操作が実行できる条件です
- **次の状態の式**: `x.f'` のように、`'`（プライム）を付けて、次の状態の値を書く式です

`'` は、`var` を付けたフィールド・sig の名前にだけ付けられます。`var` でないものに付けると、`E0313` です。`x.f'` は `x` を今の状態で、`f` を次の状態で読みます。式全体を次の状態で読むときは、`(e)'` と括弧で包みます。

```text
仕様が読めません（1 か所）
e313.uso:2:18: error[E0313]: 「f」は `var` ではないので `'` は付けられません（値が変わらないため）
2 | run { all a: A | a.f' = a.f }
  |                  ^^^^
```

### 3.10.1 フレームの規則

操作の本体で触れなかった `var` の値は、自動で変わりません。これを[フレーム](glossary/04-temporal.md#frame)の規則と呼びます。規則は、行単位です。関係の行とは、先頭の原子が `x` である組のことです（`o.status` なら、`o` を持ち主とする 1 組）。

1. 操作の引数 `x` について、本体に `x.f'` が出てくれば、式の形（`=`・`in`・`no` など）によらず、`f` のうち **`x` の行だけ**が自由になります。ほかの行は変わりません
2. `one sig` の名前を直接書いた `Run.f'`（`f` が `Run` 自身のフィールドのとき）は、引数がなくても警告になりません。`one sig` の原子は 1 つなので、`Run` の行がフィールドの全部です。残りの行がなく、`Run.f'` を 1 度でも書けば `f` は本体の式だけで決まります（`Run.g` など、触れなかったフィールドは変わりません）
3. それ以外の形で `f'` に触れたら（量化子の変数を左辺にした `all o: Order | o.status = Unpaid implies o.status' = Paid` など）、自動の「変わらない」は効きません。代わりに警告 `E0410` が出ます。ただし、次の 2 つの形だけは、`f'` の全部が本体の式で決まると構文だけで分かるので、警告は出ません（意味は同じです）
   - 形 1: `all s: T | s.f' = e`。本体が `s.f' = e` の 1 本だけで、`T` が `f` を宣言した sig そのものです（部分集合 sig・`var sig`・親や子の sig では警告のままです）
   - 形 2: `all m: T - X | m.f' = m.f`（`all m: T | m != x implies m.f' = m.f` の書き方は対象外で、警告のままです。`T - x` の形に書き換えてください）。`X` は 1 つの原子の引数の和（`n + k`）で、`X` のどの引数 `x` にも、同じ本体の連言に `x.f' = …` があります。`x.f'` を書き忘れた引数があれば、警告のままです
4. 本体に `f'` が 1 度も出てこなければ、`f' = f` です

規則 1 は、**枝ごとには効きません**。`x.f'` が `implies`・`=> else`・`or` の一部の枝にしか書かれていなくても、`x` の `f` の行は、本体のどの枝でも自由です。ほかの枝では、`f` が勝手に変わります。この形には、警告 `E0411` が出ます（意味は変わりません）。

```uso
action revise[r: Run, s: Pos] {
  s = RedReview  implies (r.pos' = Red and r.asked' = Fresh)   // asked' は、この枝の中だけ
  s != RedReview implies r.pos' = Req
}
```

`E0411` は、`r.asked'` が一部の枝にしかないことを知らせます。直し方は、ほかの枝にも `r.asked' = r.asked` と書くことです。次の形は警告しません。

- どの枝を通っても書いてある形（`or` の全部の枝、`… implies … else …` の両方の枝、連言の 1 つ）
- 反対の条件の `implies` が 2 つあり、どちらにも書いてある形（`s = A implies …` と `s != A implies …`）
- 前提に `s in A + B + C` があり、`s = A`・`s = B`・`s = C` の `implies` がそろっている形

条件が反対かどうかは、書き方（`g` と `not g`、`a = b` と `a != b`）で見ています。それ以外の形で全部の場合を覆っていても、`E0411` が出ることがあります。そのときは、ほかの枝にも `x.f' = x.f` と書いてください。

`x.f' = e` は、規則 1 の特別な場合で、`f' = f ++ (x -> e)` と同じです（一点の更新）。`o.status' in Paid + Cancelled` のような、どちらになってもよい更新も書けます。

規則 1 が、ほかの注文を守ることは、表明で確かめられます。

```uso
enum Status { Unpaid, Paid }
sig Order { var status: one Status }
init { all o: Order | o.status = Unpaid }
action pay[o: Order] { o.status = Unpaid  o.status' = Paid }

// pay[o] の遷移では、o 以外の注文は変わらない
assert OthersStay {
  always all o, p: Order | (pay[o] and p != o) implies p.status' = p.status
}
check OthersStay for 3 Order, 5 steps
```

```text
# check OthersStay
-u0 嘘は見つかりませんでした（Status 2・Order 3・5 steps のスコープで）
  矛盾の原因: assert OthersStay（frame.uso:8）
```

規則 2 の警告は、上の仕様に次の操作を足すと出ます（`uso800 parse frame2.uso` の出力です）。

```uso
action payAll { all o: Order | o.status = Unpaid implies o.status' = Paid }
```

```text
frame2.uso:5:58: warning[E0410]: 操作「payAll」: フィールド「status」の残りの部分が決まっていないかもしれません（`status'` が「引数.status'」の形でないため、自動で「変わらない」にならない）
5 | action payAll { all o: Order | o.status = Unpaid implies o.status' = Paid }
  |                                                          ^^^^^^^^^

読めました！ 宣言 5 個・コマンド 0 個
```

引数のない操作が、`one sig` のフィールド（`Lock.holder'` のような式）に触れるときも、同じ警告が出ます。操作の引数を通した形でないからです。関係の行が 1 つしかないので、ふつうは結果に影響しません。警告を消したいときは、引数を通して書きます。

### 3.10.2 遷移の作られ方

トレースの 1 回の遷移は、次のどれかです。

- 宣言したどれか 1 つの `action` を、どれかの引数で実行する
- 何も変えない遷移（stuttering）

[stuttering](glossary/04-temporal.md#stutter)は、既定で許されます。無限に続くトレースを作るために必要だからです。禁じたいときは、`option stutter = off` と書きます。

```uso
option stutter = off
```

`action` が 1 つもない仕様では、遷移に制約はありません（`option stutter = off` でも同じです）。

状態を持つ仕様の検査は、`N steps` で、トレースの状態の数の上限を決めます（3.14.2）。トレースは、最後の状態から、どこかの状態に戻って、無限に続きます。この形を[ラッソ](glossary/04-temporal.md#lasso)と呼びます。

### 3.10.3 公平性

[公平性](glossary/04-temporal.md#fairness)は、「実行できる操作は、いつか実行される」という仮定です。`action` の前に付けます。

| 書き方 | 意味 |
|---|---|
| `fair action pay[o: Order] { … }` | 弱い公平性。引数の組ごと（どの注文にも、いつか順番が回る） |
| `strong fair action ship[o: Order] { … }` | 強い公平性。引数の組ごと |
| `fair any action serve[p: Proc] { … }` | 弱い公平性。操作全体（誰かに順番が回ればよい） |
| `strong fair any action serve[p: Proc] { … }` | 強い公平性。操作全体 |
| `option fairness = off` | 公平性の仮定をすべて外す（既定は `on`） |

弱い公平性は「ずっと実行できる操作は、いつか実行される」、強い公平性は「何度も実行できる操作は、いつか実行される」です。

`fair`・`strong`・`any` は予約語ではありません。`fair action` などの形のときだけ、特別に読まれます。

公平性を付けた仕様では、時相の `check` と `run` が、公平なトレースだけを調べます。3.10 の仕様で、「どのランプもいつか点く」という表明を調べます。

```uso
assert EventuallyOn { all l: Lamp | eventually l.mode = On }
check EventuallyOn for 1 Lamp, exactly 1 Person, 4 steps
```

公平性がないと、ずっと点けないトレースが反例になります。

```text
# check EventuallyOn
0o0 嘘はっけん！ EventuallyOn は守られていません
  スコープ: Mode 2・Person 1・Lamp 1・4 steps（有界の検査です）

  state 0  mode: L0=Off  ← ここから state 0 に戻り続けます
           user: （空）

  L0 は On にならないまま、state 0 以降を繰り返します
  （lamp.uso:22  assert EventuallyOn { all l: Lamp | eventually l.mode = On }）
```

`turnOn` に `fair` を付けると、点けない反例が消えます。

```uso
fair action turnOn[l: Lamp, p: Person] { … }
```

```text
# check EventuallyOn
-u0 嘘は見つかりませんでした（Mode 2・Person 1・Lamp 1・4 steps のスコープで）
  公平性を仮定しています（公平なトレースだけを調べました）: turnOn（弱い・引数の組ごと）
  矛盾の原因: 公平性の仮定（fair action）（lamp_fair.uso:11）、assert EventuallyOn（lamp_fair.uso:22）
  ほかに関わりうるもの: init（lamp_fair.uso:9）、遷移（action と stuttering）（lamp_fair.uso:11）
```

`exactly 1 Person` と書いたのは、`Person` が 0 個のインスタンスでは `turnOn` が実行できず、公平性が点灯を求めないからです。

公平性を付けられない操作があります。本体に時相の演算子がある操作は `E0422` です。引数の組ごとの公平性は、すべての引数が `one` のときだけ使えます（`set` の引数があれば `fair any action` だけ）。

```text
仕様が読めません（1 か所）
fa3.uso:2:1: error[E0422]: 操作「a」を公平にできません: 本体に時相演算子・過去の演算子があります（公平性は 1 回の遷移の関係にだけ付けられます）
2 | fair action a[p: A] { eventually no p.x }
  | ^^^^
```

詳しくは、草案の [18 章](../spec/grammar.md#18-公平性round-17)にあります。

## 3.11 時相の演算子

時相の演算子は、トレースの状態の並びについての式を作ります。式は、トレースの位置 0（最初の状態）から読まれます。`invariant` は、本体を `always` で包んだものと同じ意味です。

### 3.11.1 未来の演算子

| 書き方 | 位置 `i` で真になる条件 |
|---|---|
| `always F` | `i` 以降のすべての状態で `F` |
| `eventually F` | `i` 以降のどこかの状態で `F` |
| `after F` | 次の状態で `F` |
| `F until G` | どこかで `G` が成り立ち、それまでずっと `F`（`G` は必ず起きる） |
| `F releases G` | `G` はずっと成り立つ。ただし、`F` が成り立った状態で終わってもよい（その状態でも `G` は成り立つ）。`F` が一度も起きなければ、`G` がずっと成り立つ |
| `F ; G` | `F and after G`（連接） |

`until` は、`G` が必ず起きる強い版です。`G` が起きないトレースは、`F until G` の反例になります。

```uso
assert OffUntilOn { all l: Lamp | l.mode = Off until l.mode = On }
check OffUntilOn for 1 Lamp, exactly 1 Person, 4 steps
```

3.10 の `Lamp` の仕様の上で調べると、ずっと消えたままのトレースが、この表明の反例になります。

```text
# check OffUntilOn
0o0 嘘はっけん！ OffUntilOn は守られていません
  スコープ: Mode 2・Person 1・Lamp 1・4 steps（有界の検査です）

  state 0  mode: L0=Off  ← ここから state 0 に戻り続けます
           user: （空）

  l = L0 のとき OffUntilOn が成り立たないトレースが見つかりました（1 状態、state 0 から繰り返し）
  （lamp2.uso:25  assert OffUntilOn { all l: Lamp | l.mode = Off until l.mode = On }）
```

`F ; G` は、「いま `F`、次の状態で `G`」を縮めて書く記法です。`F` が `and` でつないだ式なら、括弧を外して読みます（`(x and y) ; z` は `x and y and after z`）。

### 3.11.2 過去の演算子

[過去の演算子](glossary/04-temporal.md#past)は、これまでの状態を見ます。位置 0 より前は見ません。

| 書き方 | 位置 `i` で真になる条件 |
|---|---|
| `before F` | 位置 `i - 1` で `F`（**最初の状態では偽**） |
| `once F` | `i` を含む、これまでのどこかで `F` |
| `historically F` | `i` を含む、これまでずっと `F` |
| `F since G` | どこかで `G` が成り立ち、そのあとから今までずっと `F` |
| `F triggered G` | `not ((not F) since (not G))` |

`once`・`historically` は、いまの状態も含みます。厳密に前の状態だけを見たいときは、`before once F` と書きます。

過去の演算子の入れ子は、3 段までです。4 段以上は `E0421` になります。

### 3.11.3 操作の発生

[操作の発生](glossary/04-temporal.md#occurrence)は、「どの操作が起きたか」を式に書く書き方です。操作の名前に `[引数]` を付けて、論理式の位置に書きます。`ship[o]` は、「引数 `o` で操作 `ship` を実行した遷移」で、位置 `i` から次の位置への遷移を読みます。

```uso
enum Status { Unpaid, Paid, Shipped, Cancelled }
sig Order { var status: one Status }
init { all o: Order | o.status = Unpaid }
action pay[o: Order]    { o.status = Unpaid  o.status' = Paid }
action ship[o: Order]   { o.status = Paid    o.status' = Shipped }
action cancel[o: Order] { o.status in Unpaid + Paid  o.status' = Cancelled }

assert PaidFirst   { always (all o: Order | ship[o] implies once pay[o]) }
assert ShipLater   { always (all o: Order | pay[o] implies after ship[o]) }
check PaidFirst for 2 Order, 6 steps
check ShipLater for 2 Order, 6 steps
```

「出荷（`ship`）は、支払い（`pay`）のあとだけ」は成り立ちます。「支払った次の遷移で、必ず出荷される」は成り立ちません。何も起きない遷移が、間に入れるからです。

```text
# check ShipLater
0o0 嘘はっけん！ ShipLater は守られていません
  スコープ: Status 4・Order 2・6 steps（有界の検査です）

  state 0  status: O0=Unpaid
  state 1  pay[o=O0]  ← ここから state 1 に戻り続けます
           status: O0 Unpaid → Paid

  state 0 で「(all o: Order | pay[o] implies after ship[o])」が破れます
  （occ.uso:9  assert ShipLater   { always (all o: Order | pay[o] implies after ship[o]) }）
```

操作の発生の約束は、次のとおりです。

- 操作の名前は、述語・関数・sig と同じ名前の空間にあります。同じ名前を 2 回宣言すると `E0306` です
- 引数のない操作は、`go` と `go[]` のどちらでも書けます。引数には式を書けます（`ship[o]`・`add[W.on']`）
- 発生は、「遷移が、その操作の本体とフレームを満たす」ことです
- 遷移がどの操作を選んだかは、決めません。同じ遷移が、2 つ以上の操作の発生になることもあります
- stuttering も、本体を満たす操作があれば、その操作の発生です
- `once pay[o]` は、いまの遷移の `pay[o]` も含みます。厳密に前なら `before once pay[o]` と書きます
- 引数が定義域の外にあれば、発生は偽です（エラーではありません）
- 引数のある操作を、引数なしで書くと `E0305` です。文が、`pay[引数]` と書くことと、どの引数でもよいときは `some o: Order | pay[o]` と包むことを案内します（Round 66）

**操作の本体の中には書けません**。書くと `E0430` です。

```text
occ_err.uso:4:25: error[E0430]: 操作の発生 `pay[...]` は、操作の本体（呼んだ述語・関数の中を含む）には書けません。発生は遷移を読む式なので、`invariant`・`init`・表明・述語の中で使います
4 | action both[o: Order] { pay[o] }
  |                         ^^^^^^
```

書ける場所は、`assert`・`check`・`run` の式、`invariant`・`init`・述語・関数・`test expect`・性質の関係です。`check inductive` と `unbounded steps` では使えません。Lean への書き出しも、まだ対応していません。詳しくは、草案の [21 章](../spec/grammar.md#21-操作の発生round-26)にあります。

### 3.11.4 時相の式を書く場所

時相の演算子は、`assert`・`check { … }`・`run { … }`・`test expect`・述語・関数・`invariant`・`init` に書けます。`invariant` は、全状態で効きます。

操作の本体は、1 回の遷移を `'` で書く場所です。公平性を付ける操作には、時相の演算子も過去の演算子も書けません（`E0422`）。`check inductive` の `P` には、`'`・時相の演算子・過去の演算子・操作の発生は書けません（`E0420`）。`unbounded steps` の表明の `P`・`Q` に書くと、`E0390`（使えない形）で断られます。

`'` は、`var` のフィールド・sig につく印です。述語や条件（真偽値）には付けられず、`p'` と書くと `E0301` です。文が、次の状態で成り立つことは `after p` と書くことを案内します（Round 66）。

述語・関数に引数を渡すと、引数の値は呼んだ時点のものに決まります。本体の中の `always` や `after` の中でも、その値のままです。

## 3.12 モジュール

### 3.12.1 module と open

`module` は、そのファイルがモジュールであることを宣言します。ファイルの先頭に 1 つだけ書き、省くこともできます。`open` は、別のモジュールの宣言を取り込みます。

```uso
module lib/shapes

sig Corner {}
sig Shape { corners: set Corner }
pred isolated[s: Shape] { no s.corners }
private pred hidden[s: Shape] { some s.corners }
```

`lib/shapes` は、`open` を書いたファイルと同じフォルダの `lib/shapes.uso` です。

```uso
open lib/shapes
open util/ordering[Step] as o
sig Step {}

run { some s: Shape | isolated[s] } for 2
run { some s: Step | s = o/first } for exactly 3 Step
assert Reach { all s: Step | s = o/first or some o/prevs[s] }
check Reach for exactly 3 Step
```

```text
# run
ほんとの例も見つけました
  スコープ: shapes/Corner 2・shapes/Shape 2・o/Ord 1・Step 2（有界の検査です）

  原子:
    shapes/Shape  shapes/Shape0
    o/Ord         o/Ord
    Step          Step0 Step1
  関係:
    corners  （空）
    Lt       o/Ord -> Step0 -> Step1

  例の値: s = shapes/Shape0
```

書き方は次のとおりです。

- `module 名前[exactly S, T]`: 引数は sig の名前です。`exactly` を付けた引数に渡した sig は、スコープがちょうどの数になります
- `open パス[引数, …] [as 別名]`: パスは `/` でつないだ名前です
- 標準ライブラリ（3.12.3）以外は、**`open` を書いたファイルのあるフォルダからの相対**で、`パス.uso` を探します
- パスに、`..`・先頭の `/`・`./`・`\`・拡張子 `.uso` は書けません（`E0810`）
- `private`: `sig`・`enum`・`pred`・`fun`・`let`・`assert`・`open` の前に付けます。モジュールの外から使うと、`E0805` です

```text
仕様が読めません（1 か所）
bad.uso:2:23: error[E0805]: 「shapes/hidden」は `private` なので、モジュールの外からは使えません
2 | run { some s: Shape | hidden[s] } for 3
  |                       ^^^^^^
```

### 3.12.2 名前の見え方

- モジュールの宣言の名前には、`別名/` が前に付きます（`o/first`・`shapes/Shape`）。別名がなければ、パスの最後の部分です。結果の表示にも、この名前で出ます
- 参照は、修飾なし（`first`）でも、`別名/名前` でも書けます。自分の宣言は、開いたモジュールの同じ名前より優先します。2 つ以上のモジュールに同じ名前があるときは、`E0809` です
- フィールドの名前には接頭辞が付きません（`x.f` の `f` は、`x` の型で決まります）
- 同じモジュールを、同じ引数で何度開いても、宣言は 1 つだけです。引数が違えば別のものです
- モジュールの中の `check`・`run`・`test expect`・`example`・`option` は捨てられます。`init`・`invariant`・`action` は、そのまま仕様に加わります

### 3.12.3 標準ライブラリ

| パス | 中身 |
|---|---|
| `util/ordering[T]` | `T` の全順序。`first`・`last`・`next`・`prev`・`prevs[e]`・`nexts[e]`・`lt`・`gt`・`lte`・`gte`・`max`・`min`。次の要素は `x >> next` |
| `util/boolean` | `Bool`・`True`・`False`・`isTrue`・`Not`・`And`・`Or` など |
| `util/integer` | `add`・`sub`・`negate`・`inc`・`dec`・`signum`・`eq`・`lt`・`max[es]`・`min[es]`（整数の集合の最大・最小。空なら空）など。`plus`・`minus`・`mul`・`div`・`rem` は組み込み |
| `util/graph[node]` | 辺の関係の性質。`acyclic`・`dag`・`tree`・`forest`・`ring`・`rootedAt` など |
| `util/relation` | 関係の性質。`functional`・`injective`・`reflexive`・`transitive`・`equivalence`・`partialOrder` など |

`util/ordering[T]` を開くと、`T` のスコープは、ちょうどの数になります。標準ライブラリは、uso800 の書き方で書き直した別物です（Alloy のファイルは持ち込んでいません）。

詳しくは、草案の [15 章](../spec/grammar.md#15-モジュールと標準ライブラリround-16)にあります。用語集は[モジュール](glossary/02-language.md#module)です。

### 3.12.4 refines（設計の詳細化）

`refines` は、この仕様が別の仕様の許す動きしかしないことを調べるための宣言です。この仕様が設計（具象）、別の仕様が抽象です。抽象の仕様は、別の遷移系として読まれます。`open` と違って、抽象の `action`・`init`・`invariant` は、この仕様の系には加わりません。

```uso
refines "order.uso" as A {
  map Order.status[o]   = absStatus[o.cs]
  action auth[o]    simulates A.pay[o]
  action capture[o] stutters
  action ship[o]    simulates A.ship[o]
}

fun absStatus[s: CStatus]: A/Status { … }
check refinement for 2 Order, 8 steps
```

- `refines "パス" as 別名 { … }`: 抽象の仕様のファイルを、`open` と同じ規則（`open` を書いたファイルのあるフォルダからの相対）で探します。1 つのファイルに 1 つだけ書けます
- `map シグ.フィールド[x] = 式`: 抽象の `var` フィールドを、この仕様の式で決めます。`x` は持ち主の原子で、省くと名前は `this` です。抽象の `var` フィールドのすべてに `map` が要ります
- `action 操作[引数] simulates 別名.抽象の操作[式…]`: この仕様の操作が、抽象のどの操作に当たるかです。`stutters` は、抽象にとっては何も起きないことです。この仕様のすべての操作に、どちらかが要ります
- 抽象の sig のうち、この仕様に同じ名前の sig があるものは、同じ原子の集まりとして重なります。ほかの抽象の名前（enum・値・述語・関数）は、`別名/名前`（`A/Paid`）で呼びます
- `check refinement for スコープ`: 責務ごとの `check` になります

調べるのは、5 つの責務です。結果は責務ごとに出て、`refinement` の欄に、責務の名前と、操作の対が入ります。

| 責務 | 調べること |
|---|---|
| `INIT` | 具象の初期状態を写した抽象の状態が、抽象の `init` を満たす |
| `GRD` | 具象の操作が起きた遷移で、写した前の状態で、抽象の操作のガードが成り立つ |
| `SIM` | その遷移を写すと、抽象の操作の本体とフレームが成り立つ（`stutters` の操作では、写した状態が変わらない） |
| `INV` | 写した状態が、抽象の `invariant` を満たす。`map` の値が、フィールドの型と多重度を守る |
| `EN` | 抽象のどれかの操作が起こせる状態では、具象もどれかの操作を起こせる |

`check refinement` は、有界の検査だけです。`unbounded steps` や `check inductive` は `E0443` で断ります。Lean に書き出せない仕様（`E0603`）になります。詳しくは、草案の [24 章](../spec/grammar.md#24-設計の詳細化refinescheck-refinementround-29)と、手引きの [refines で書く設計の詳細化](../guide/refines-howto.md)にあります。用語集は[詳細化](glossary/02-language.md#refinement)です。

## 3.13 部分インスタンス（inst）

`inst` は、インスタンスの一部をあらかじめ決めておく宣言です。コマンドの末尾に `inst 名前` を付けると、決めた部分を固定して探します。決めた部分は固定されるので、探す手間が減ります。

```uso
sig Item {}
sig Order {
  items: set Item,
  next: lone Order,
}

inst Small {
  Order = `o1 + `o2
  Item in `i1 + `i2
  Item ni `i1
  items = `o1 -> `i1
  next in `o1 -> `o2 + `o2 -> `o1
}

run Linked { some o: Order | some o.next } for 3 but inst Small
assert NoCycle { no o: Order | o in o >> ^next }
check NoCycle for inst Small
```

```mermaid
flowchart LR
  L["下界（ni）<br/>必ず入る原子"] -->|"の部分"| X["インスタンスの中身"] -->|"の部分"| U["上界（in）<br/>入りうる原子"]
```

1 行は、「sig かフィールドの名前、演算子、値」です。

| 演算子 | 意味 |
|---|---|
| `S = X` | `S` の原子は、ちょうど `X`（下界も上界も `X`） |
| `S in X` | `S` は `X` の部分集合（上界） |
| `S ni X` | `X` は `S` の部分集合（下界。必ず入る） |

フィールドの値は、持ち主を先頭にした組の集合です（`` `o1 -> `i1 ``）。同じ対象には、`=` を 1 行だけか、`in` と `ni` を 1 行ずつ書けます（`E0360`）。書かなかった sig・フィールドは自由です。

```text
# run Linked
ほんとの例も見つけました
  スコープ: Item 2・Order 2・inst Small（有界の検査です）
  inst「Small」の原子: i1=I0・o1=O0・o2=O1

  原子:
    Item   I0
    Order  O0 O1
  関係:
    items  O0 -> I0
    next   O1 -> O0

  例の値: o = O1
```

```text
# check NoCycle
0o0 嘘はっけん！ NoCycle は守られていません
  スコープ: Item 2・Order 2・inst Small（有界の検査です）
  inst「Small」の原子: i1=I0・o1=O0・o2=O1

  原子:
    Item   I0
    Order  O0 O1
  関係:
    items  O0 -> I0
    next   O0 -> O1, O1 -> O0

  NoCycle が成り立たないインスタンスです
  （inst2.uso:16  assert NoCycle { no o: Order | o in o >> ^next }）
```

守ることは、次のとおりです。

- 原子は、バッククォートつき（`` `o1 ``）で書きます。その `inst` の中だけで通じる名前で、sig・フィールドの名前とは別です。`one sig`・enum の値は、名前のままで原子を指せます
- コマンドには、`inst` を 1 つだけ付けられます（`for inst S`・`for 3 but inst S`・`for 3 Order, inst S`）
- `inst` は予約語ではありません。宣言の先頭で、次が名前と `{` のときだけ特別に読まれます
- 構造の制約（`invariant`・多重度・継承）は、境界の上でそのまま効きます。食い違うと、そのコマンドは「反例なし」・「例なし」になります
- `var` のフィールドは、**状態 0 の値だけ**を決めます
- 次のものは固定できません（`E0363`）
  - `var sig` そのもの
  - 持ち主の sig か値の型が `var sig` のフィールド
  - 列のフィールド
- 部分集合 sig（`sig B in A`）は、根が 1 つなら固定できます（`B = `a1`・`B ni `a1`）。親が複数の根にまたがる（`sig M in A + D`）ものに境界を書くと、`E0390` です
- `check inductive` と `unbounded steps` には付けられません（`E0364`）

スコープの数との食い違いは、黙って直さずに `E0361` で止めます。数を書かなければ、`inst` の原子の数が勝ちます。

詳しくは、草案の [20 章](../spec/grammar.md#20-部分インスタンスinstround-26)にあります。用語集は[部分インスタンス](glossary/02-language.md#inst)です。

### 3.13.1 外のデータから読む（`--inst-from`）

依存グラフや設定のような、仕様の外にある事実は、`inst` の文字を自分で組み立てなくても、JSON のファイルで渡せます。`check`・`run`・`eval` の `--inst-from FILE.json` です（[6.3](06-commands.md#63-check-と-run)）。

```json
{
  "sigs":   { "Module": ["page", "usecase", "model"] },
  "fields": { "layer":   [["page", "@Ui"], ["usecase", "@App"], ["model", "@Domain"]],
              "imports": [["page", "usecase"], ["usecase", "model"]] }
}
```

- `sigs` は sig の名前から原子の名前の並びへ、`fields` はフィールドの名前から組（持ち主を先頭にした原子の名前の並び）の並びへの対応です
- 値が配列なら `=`（ちょうどこれ）です。`{ "ni": […], "in": […] }` なら下界と上界です。空の配列は `none` です
- 原子の名前は英数字と `_` です。`"@Ui"` のように `@` を付けると、`one sig`・enum の値の名前（`Ui`）を指します `one sig` の名前を `@` なしで書くと、E0360 の文が `@` を案内します。
- 整数のフィールド（`size: one Int`）の値は、JSON の整数で書きます（`"size": [["t1", 3], ["t2", -2]]`）。そのコマンドの整数の幅（`N bits`、既定は 4 bits で -8〜7）の外の数は `E0360` です（幅を上げます）。ただし `--inst-from` が自動で付けるときは、幅を付ける先のコマンドごとに調べます。幅に入るコマンドが 1 つでもあれば、入らないコマンドにだけ付けずに、警告 `E0377` を出します。どのコマンドにも入らないときは `E0360` です（Round 60）。sig の原子や、整数でない列に整数は書けません
- 付くのは、`inst` を書いていない `run` と `check` です。`but inst X` を自分で書いたコマンドは、そのままです。`check inductive` と `unbounded steps` には付きません。足される `inst` の名前は `inst_from_json` です
- enum の値を `@` なしで書くと、ただの原子の名前に読まれて `E0316` になります。その文が `"@Call"` のように `@` を付けて書くことを案内します。
- `sigs`・`fields` のキーを仕様と違う綴りで書くと、`E0303`（知らない名前）になります。位置は足した宣言を指すので、その文が「`--inst-from` の JSON に書いた名前であること」と、仕様の sig・フィールドの名前の一覧（20 件まで）を案内します。
- 形の誤りは `E0360` です。`fields` の名前に trace のログの書き方 `Owner.name` を書いたときも `E0360` で、文が「持ち主なしの名前で書くこと」を案内します（Round 68）
- 整数のフィールドの値を引用符で囲むと、整数ではなく原子の名前に読まれます。`"3"` は `E0360`、`"x"` は `E0317` になり、どちらも文が「引用符なしの整数（`3`）で書くこと」を案内します（Round 74）
- 同じ名前のフィールドが複数の sig にあると、`fields` の名前だけでは決められず `E0312` です。`fields` の名前に持ち主を付ける書き方はありません。仕様の側でフィールドの名前を分けてください（文が案内します。Round 67）
- `check`・`run` の結果 JSON（`--json` の出力）も、そのまま渡せます。結果の全体・`result`・`result.instance`・`result.trace` のどれでもかまいません（`--next` の結果の配列は、使う 1 つを取り出します）。原子の名前は、結果の `inst_name`、なければ `label`（`O0` など）です。静的なインスタンスは全体を、`trace` は `static`（`var` でない sig・フィールドと、どこかの状態にある原子）だけを写します（`inst` は静的な部分インスタンスなので、状態ごとに変わる値は写しません）。同じ名前のフィールドが複数の sig にあると、`inst` では書き分けられないので `E0360` です
- スコープの数が JSON の原子の数に満たないコマンド（`for 2 A` に原子が 3 つ、`but 1 B` に `B` の下界が 2 つ、など）は、その sig のスコープを**原子の数まで広げて**調べます。広げた sig は、結果 JSON の `bounds.inst.widened`（`sig`・`from`・`to`）に出ます。数を書かない根の sig（`for 2` だけ）は、もともと `inst` の数に合わせるので、広げたことにはしません。`exactly` を書いた sig は広げません（次の項目）
- `for exactly 3 A` のように、`exactly` が部分インスタンスの数と合わないスコープのコマンドには、`--inst-from` の `inst` を**付けません**。ファイル全体を失敗にはせず、そのコマンドに警告 `E0377` を出して、`inst` なしで調べます。`but inst X` を自分で書いたコマンドが合わないときは、これまでどおり `E0361` です
- 反例や例の表示（原子の一覧・関係・証人）には、JSON で渡した原子の名前がそのまま出ます。結果 JSON の `label`（`A0` など）は変わらず、`atoms[].inst_name` に名前が入ります
- `uso800 eval` の式の中では、この名前を `a1` か `` `a1 `` と書けます（仕様の sig・フィールドの名前とぶつかるときは、後ろの形を使います）。原子の表示名（`` `A0 ``）も同じように書けます（[6.10](06-commands.md#610-eval)）

- `--inst-from` は**複数回書けます**（`--inst-from a.json --inst-from b.json`。`check`・`run`・`eval`）。JSON は 1 つにまとめられます（`sigs` の名前と `fields` の名前を集めます）。**同じ sig の名前、または同じフィールドの名前が 2 つ以上のファイルにあると `E0360`** です（中身が同じでも、後勝ちにもなりません）。メッセージに 2 つのファイルの名前と重なった名前が出ます。1 つのファイルに書き直します。ファイルを並べる順は、結果に影響しません。1 つしか渡さないときの動きは変わりません。MCP の `inst_from`・`inst_from_path` は 1 つのままです（複数のファイルはまとめて 1 つの JSON にして渡します）

見本は `examples/design/deps.uso` と `deps-good.json`・`deps-bad.json` です。手引きは[設計を調べる手引き](../guide/design-verification.md)の 2.6 にあります。詳しくは、草案の [20.10](../spec/grammar.md#2010-外のデータから読む--inst-fromround-31)です。

## 3.14 コマンド

[コマンド](glossary/02-language.md#command)は、検査の依頼です。`check` は「表明を破るインスタンス（反例）」を、`run` は「条件を満たすインスタンス（例）」を探します。

### 3.14.1 check と run の形

| 書き方 | 意味 |
|---|---|
| `check 名前` | 名前の `assert` を破る反例を探す |
| `check { 式 }` | その場で書いた式を破る反例を探す |
| `run 名前` | 名前の述語を満たす例を探す。引数は、満たすものを探す |
| `run { 式 }` | その場で書いた式を満たす例を探す |
| `run 名前 { 式 }` | 式を満たす例を探す。名前は表示のためのラベル |
| `check deadlock` | どの操作も実行できない状態を探す（3.14.4） |
| `check inductive 名前` | 表明の性質が、帰納的かを調べる（3.14.5） |

どのコマンドにも、後ろにスコープ（3.14.2）と目的（3.14.7）を付けられます。`check 名前 { … }` のように、名前と式を同時に書く形は、`check` にはありません。

```uso
sig Role {}
sig Doc { readers: set Role }
one sig Admin { role: one Role }
assert AdminCanRead { all d: Doc | Admin.role in d.readers }
pred hasReader { some d: Doc | some d.readers }

check AdminCanRead for 3
run hasReader for 3
run Named { some d: Doc | no d.readers } for 2
check { all d: Doc | some d.readers } for 2
```

コマンドには、書いた順に、`check` と `run` を通して 0 から番号が付きます。名前（`check` なら表明の名前、`run` ならラベル）か番号を、CLI の `--cmd` で選べます（[6 章](06-commands.md)）。

### 3.14.2 スコープ

[スコープ](glossary/02-language.md#scope)は、どこまで調べるかを決めます。`for` のあとに書きます。

```uso
check AdminCanRead                       // for を省くと、すべての sig が 3 まで
check AdminCanRead for 3                 // すべての sig を 3 まで
check AdminCanRead for 4 but 2 Role      // 基本は 4、Role だけ 2
check AdminCanRead for 4 Doc, 2 Role     // sig ごとに決める
check AdminCanRead for 3 but exactly 2 Doc
check AdminCanRead for exactly 2 Doc, 3 Role
run hasReader for 3, 5 bits
```

| 書き方 | 意味 |
|---|---|
| `for N` | すべての sig を、原子 N 個まで（既定は 3） |
| `for N but M X` | 基本は N。`X` だけ M |
| `for M X, K Y` | sig ごとに決める。書かなかった sig は 3 |
| `exactly M X` | `X` をちょうど M 個にする |
| `N steps` | トレースの状態の数の上限（既定は 10。上限は 256。`0 steps` は 1 と同じ） |
| `N bits` | 整数のビット幅（既定は 4。1〜32） |
| `N seq` | 列の長さの上限 |
| `unbounded steps` | トレースの長さに上限を置かない（3.14.6） |
| `inst 名前` | 部分インスタンスを使う（3.13） |

- `for 3 but 8 steps` と `for 3, 8 steps` は同じ意味です。`but` の代わりに `,` でもつなげます
- 原子の数は「まで」（上限）です。ちょうどにしたいときは `exactly` を付けます。付けなければ、ソルバーが、少ない原子のインスタンスを選んでもかまいません
- `one sig`・enum の数は、決まっています（enum は値の数）。合わない数を書くと `E0310` です
- `some sig` に `0` を付けても、`E0310` です（1 個以上が要るためです）
- `lone sig` に数を付けても、エラーにはなりません。高々 1 個のままです
- 部分集合 sig に数は付けられません（親に付けます）
- 同じ sig・`steps`・`bits` を 2 回書くと `E0310` です。知らない sig は `E0303` です。Alloy の `for 4 Int` は書けません（`4 bits` と書きます）
- `steps` が 256 を超えたり、ビット幅が 1〜32 の外（`0 bits`・`40 bits` など）だったりすると、`E0901`（上限超過・終了コード 3）です

`exactly` の効き目は、原子の一覧に出ます。

```text
# run
ほんとの例も見つけました
  スコープ: Role 3（有界の検査です）

  原子:
    Role  R0 R1 R2
  関係:
    （なし）
```

これは `run { } for exactly 3 Role` の結果です。`exactly` がない `run { } for 3 Role` は、原子が 0 個の例を返します。

どの検査でも、結果には、どこまで調べたかが必ず出ます（有界の検査）。「反例なし」は、「そのスコープの中で見つからなかった」という意味で、「正しい」ではありません（[4 章](04-semantics.md)）。

### 3.14.3 option

`option` は、検査の細かい設定です。ファイルのどこに書いても、全体に効きます。

| 書き方 | 意味 |
|---|---|
| `option stutter = on / off` | 何も変えない遷移を許す（既定）・許さない |
| `option fairness = on / off` | `fair action` の仮定を使う（既定）・使わない |
| `option overflow = reject / wrap` | 桁あふれしたインスタンスを数えない（既定）・巻き戻す |
| `option symmetry = on / off` | 対称性の除去を使う（既定）・使わない |

知らないオプションや、正しくない値は、警告 `E0309` で無視されます。

```text
o1.uso:2:8: warning[E0309]: 知らないオプション「foo」です。無視します
2 | option foo = on
  |        ^^^

読めました！ 宣言 2 個・コマンド 0 個
```

[`symmetry`](glossary/03-checking.md#symmetry) は、同じ形のインスタンスを数えるかを決めます。`off` にすると、`--next`（次のインスタンスを探すもの、6 章）が、原子の入れ替えだけが違うインスタンスも別々に数えます。答え（見つかる・見つからない）は変わりません。

### 3.14.4 check deadlock

`check deadlock` は、どの操作も実行できない状態（[行き止まり](glossary/03-checking.md#deadlock)）に着くトレースを探します。操作が「実行できる」とは、ガード（本体のうち `'` と時相の演算子を含まない部分）が成り立つことです。

```uso
enum Mode { Off, On }
sig Lamp { var mode: one Mode }
init { all l: Lamp | l.mode = Off }
action turnOn[l: Lamp] { l.mode = Off  l.mode' = On }
check deadlock for 2 Lamp, 5 steps
```

```text
# check deadlock
0o0 行き止まりはっけん！ 何もできない状態があります
  スコープ: Mode 2・Lamp 2・5 steps（有界の検査です）

  state 0  mode: L0=Off
  state 1  turnOn[l=L0]  ← ここで行き止まり（どの操作も実行できません）
           mode: L0 Off → On

  state 1 では、どの操作も実行できません
```

`action` が 1 つもない仕様では、最初の状態が行き止まりです。

### 3.14.5 check inductive

`check inductive 名前` は、表明が、[帰納的な不変条件](glossary/03-checking.md#inductive)かを調べます。表明の本体は `always P` の形で、`P` には `'`・時相の演算子・操作の発生を含められません（`E0420`）。`steps` は使いません。

相互排除の仕様（`mutex.uso`）で調べます。

```uso
enum Phase { Idle, Waiting, Critical }

sig Proc { var phase: one Phase }

init { all p: Proc | p.phase = Idle }

action want[p: Proc] { p.phase = Idle  p.phase' = Waiting }
action enter[p: Proc] {
  p.phase = Waiting
  no q: Proc | q.phase = Critical     // 誰も臨界区間にいないときだけ入れる
  p.phase' = Critical
}
action leave[p: Proc] { p.phase = Critical  p.phase' = Idle }

assert Mutex {
  always (all p, q: Proc | (p.phase = Critical and q.phase = Critical) implies p = q)
}

check inductive Mutex for 3 Proc
```

```text
# check inductive Mutex
帰納的です！（Phase 3・Proc 3 のスコープで）
  base（init なら P）と step（P を満たす状態から 1 回遷移しても P）の両方で、CTI は見つかりませんでした
  このスコープのうえでの結果です。Lean で無界に証明する前の見込みとして使ってください
  矛盾の原因: init（mutex.uso:5）、assert Mutex（mutex.uso:16）、assert Mutex の仮定（状態 0 で P が成り立つ）（mutex.uso:16）、遷移（action と stuttering）（mutex.uso:7）
```

`inductive` は予約語ではありません。次が名前のときだけ、帰納性の検査として読まれます。帰納的でないことは、反例とは限りません（到達できない状態から壊れる例が見つかることがあるからです）。詳しくは[帰納的な不変条件と CTI](glossary/03-checking.md#inductive)と、草案の [12 章](../spec/grammar.md#12-帰納性の検査round-12-の実装)を見てください。

### 3.14.6 unbounded steps

スコープに `unbounded steps` を書くと、トレースの長さに上限を置かずに、安全性（`always P` と `P implies always Q`）や、[活性](glossary/04-temporal.md#safety-liveness)の形の表明を調べます（[k-帰納法](glossary/03-checking.md#k-induction)）。

3.14.5 の相互排除の仕様（`mutex.uso`）を、無界に調べます。

```uso
check Mutex for 3 Proc, unbounded steps
```

```text
# check Mutex
-u- どんなに長いトレースでも、嘘は見つかりません！（k = 1 で決着。Phase 3・Proc 3・unbounded steps のスコープで）
  base: 長さ 1 までのトレースに反例なし。step: 長さ 2 の「どの状態も違う道」で、前の 1 状態が成り立つのに最後で破れることはない
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません
```

`for 3 but unbounded steps` や `for unbounded steps` と書いても同じです。無界なのはトレースの長さだけで、原子の数は有限のままです。

使える性質には条件があります。`P` と `init`・`invariant` が現在の状態だけを見ること、操作の本体が 1 回の遷移の関係であること、`option stutter = off` でないことなどです。使えないときは、`status: unsupported`（`E0390`）で、理由を全部並べます。

`unbounded` は予約語ではありません。`steps` が続くときだけ、特別に読まれます。

### 3.14.7 minimize と maximize

コマンドの末尾に目的を書くと、目的の値が最小（最大）の反例・例を探します。

```uso
sig Role {}
sig Doc { readers: set Role }
assert EveryDocHasReader { all d: Doc | some d.readers }
check EveryDocHasReader for 4 minimize atoms
run { some d: Doc | #d.readers = 2 } for 4 minimize atoms
```

```text
# check EveryDocHasReader
0o0 嘘はっけん！ EveryDocHasReader は守られていません
  スコープ: Role 4・Doc 4（有界の検査です）
  最適化: 最小 atoms = 1（このスコープの中で最適と確かめました。ソルバー 4 回）

  原子:
    Doc  D0
  関係:
    readers  （空）

  d = D0 のとき EveryDocHasReader が成り立ちません
  （obj.uso:3  assert EveryDocHasReader { all d: Doc | some d.readers }）
```

| 書き方 | 意味 |
|---|---|
| `minimize atoms` | 原子の総数を最小にする |
| `minimize #Order, #Item` | まず Order の数を、同じなら Item の数を最小にする（辞書式） |
| `minimize #Order, maximize #Item` | 項目ごとに向きを変える |
| `maximize sum d: Doc \| #d.readers` | 整数の式を最大にする |
| `minimize Order, Item` | 集合の式は、その大きさ（`#Order, #Item` と同じ） |

`minimize`・`maximize`・`atoms` は予約語ではありません。「最小」は、いつも調べたスコープの中での最小です。整数の式は、状態 0 の値で測ります。`check deadlock`・`check inductive`・`unbounded steps` には付けられません（`E0365`）。詳しくは、草案の [22 章](../spec/grammar.md#22-最小の反例最小の例minimizemaximizeround-26)にあります。

## 3.15 テスト

テストは、仕様が思ったとおりに動くことを、コマンドとは別に確かめます。`uso800 test` で実行します。

### 3.15.1 test expect

`test expect { … }` は、式が「あるインスタンスで成り立つか」を確かめます。1 件は `名前: { 式 } [スコープ] is 判定` です。

| 判定 | 意味 |
|---|---|
| `is sat` | 式を満たすインスタンスが、スコープの中にある |
| `is unsat` | 式を満たすインスタンスが、スコープの中にない |
| `is theorem` | 式の否定を満たすインスタンスが、スコープの中にない（式は、いつも成り立つ） |
| `is checked` | `is theorem` の別名（有界の検査であることを名前で伝える） |

この節の例は、1 つのファイル（`tests.uso`）に書き並べたものです。まず、土台の仕様と、`test expect` です。

```uso
sig Perm {}
sig Role { grants: set Perm }
sig User { roles: set Role }

pred canDo[u: User, p: Perm] { p in u.roles >> grants }
pred somebodyCanDo { some u: User, p: Perm | canDo[u, p] }
pred somebodyHasRole { some u: User | some u.roles }

test expect {
  canSomething:  { somebodyCanDo } for 3 is sat
  noRoleNoPerm:  { all u: User, p: Perm | no u.roles implies not canDo[u, p] } for 3 is theorem
  noPermForAll:  { all u: User, p: Perm | canDo[u, p] } for 3 is unsat
}
```

3 つめは、わざと間違えた期待です。`all u: User | …` は、`User` が 0 個のインスタンスでも成り立つので、`unsat` になりません。`uso800 test tests.uso` の出力の、最初の 4 行です。

```text
合格  canSomething  is sat  スコープ: Perm 3・Role 3・User 3
合格  noRoleNoPerm  is theorem  スコープ: Perm 3・Role 3・User 3
      矛盾の原因: test noRoleNoPerm（tests.uso:11）
不合格  noPermForAll  is unsat（unsat・結果は sat）  スコープ: Perm 3・Role 3・User 3
```

### 3.15.2 example

`example` は、人が手で書いたインスタンスが、仕様を満たすかを調べます。バッククォートつきの原子で、sig とフィールドの中身を書きます。

```uso
example oneUser is { some User } for {
  User   = `U0
  Role   = `R0
  Perm   = `P0
  roles  = `U0 -> `R0
  grants = `R0 -> `P0
}
```

- `Sig = 原子` に出る sig は、その原子だけからなります。`field = 組` は、そのフィールドの組がちょうどそれです
- 書かなかった sig・フィールドは自由です
- 満たせば合格です。満たせなければ不合格で、反した制約が、矛盾の原因として示されます
- 状態を持つ仕様では、状態 0 だけを調べます

### 3.15.3 性質の関係

`assert P is … Q` は、2 つの性質 `P`・`Q` の関係を調べます。`P`・`Q` は、論理式なら何でもかまいません（述語の名前・`{ … }`・時相の式）。引数つきの述語は、`{ some u: User, p: Perm | canDo[u, p] }` のように量化して書きます。

| 書き方 | 調べること | 通る条件 |
|---|---|---|
| `P is sufficient for Q` | `P` ならば `Q` | スコープの中に、`P` を満たし `Q` を満たさないインスタンスがない |
| `P is necessary for Q` | `Q` ならば `P` | スコープの中に、`Q` を満たし `P` を満たさないインスタンスがない |
| `P is consistent with Q` | 同時に成り立つ | `P` と `Q` を満たすインスタンスがある |
| `P is inconsistent with Q` | 同時には成り立たない | `P` と `Q` を満たすインスタンスがない |

3.15.1 の述語（`somebodyCanDo`・`somebodyHasRole`）を使います。

```uso
assert somebodyCanDo is sufficient for somebodyHasRole
assert somebodyHasRole is necessary for somebodyCanDo
assert somebodyHasRole is consistent with somebodyCanDo
assert nobody: { no User } is inconsistent with somebodyHasRole for 3
```

ラベル（`nobody:`）は省けます。スコープは、`check`・`run` と同じ書き方で、末尾に付けます。通らないときは、反例か、空振りの警告 `E0352` が付きます。

```text
合格  somebodyCanDo is sufficient for somebodyHasRole  【holds】十分条件がスコープの中で成り立ちました（`somebodyCanDo` ならば `somebodyHasRole`）  スコープ: Perm 3・Role 3・User 3
      矛盾の原因: test somebodyCanDo is sufficient for somebodyHasRole（tests.uso:23）
```

### 3.15.4 test suite

`test suite for 述語 { … }` は、1 つの述語のテストをまとめます。中には、`example`・`assert P is … Q`・`test expect` だけを置けます。述語がテストの本体に出てこないと、警告 `E0350` が出ます。

`test suite` は、`tests.uso` の最後に書きます。

```uso
test suite for canDo {
  assert { some u: User, p: Perm | canDo[u, p] } is sufficient for somebodyHasRole
  example granted is { canDo[`U0, `P0] } for {
    User   = `U0
    Role   = `R0
    Perm   = `P0
    roles  = `U0 -> `R0
    grants = `R0 -> `P0
  }
}
```

どこからも使われていない述語には、警告 `E0351` が出ます。用語集は[テスト](glossary/02-language.md#test)です。詳しくは、草案の [19 章](../spec/grammar.md#19-性質の関係とテストのまとめround-19)にあります。

参照の仕様に対して、テストを流す機能（`uso800 test --against`）もあります。使い方は[6 章](06-commands.md)で説明します。

## 3.16 演算子の優先順位

強い順に並べます。同じ段の演算子は、特に断りがなければ左結合です。

| 段 | 演算子 | 結合 |
|---|---|---|
| 1 | `'`（後置）、`.`（フィールド参照）、`p[…]`（呼び出し） | 左 |
| 2 | `~`・`^`・`*`（前置） | 右 |
| 3 | `>>` | 左 |
| 4 | `<:`・`:>` | 左 |
| 5 | `->` | 右 |
| 6 | `&` | 左 |
| 7 | `++` | 左 |
| 8 | `+`・`-` | 左 |
| 9 | `#`（前置） | 右 |
| 10 | `no`・`some`・`lone`・`one`（前置）、`in`・`=`・`!=`・`<`・`>`・`<=`・`>=`（前に `not`・`!` を付けた否定の比較も） | 比較は連ねられない |
| 11 | `not`・`!`・`always`・`eventually`・`after`・`before`・`once`・`historically`（前置） | 右 |
| 12 | `until`・`releases`・`since`・`triggered` | 右 |
| 13 | `;` | 右 |
| 14 | `and`・`&&` | 左 |
| 15 | `implies`・`=>`（`else` 付きも） | 右 |
| 16 | `iff`・`<=>` | 左 |
| 17 | `or`・`\|\|` | 左 |
| 18 | `let`・量化子（本体は右端まで） | |

読み方の例を挙げます。

- `#a + b` は `#(a + b)` です。`#` が `+` より弱いので、足し算の結果の数を数えます
- `not a = b` は `not (a = b)` です。比較は `not` より強く結びます
- `always a until b` は `(always a) until b` です。前置の時相の演算子が `until` より強いからです
- `a implies b implies c` は `a implies (b implies c)` です
- `a and b or c` は `(a and b) or c` ですが、警告 `E0203` が出ます。括弧を付けてください
- `some a & b` は `some (a & b)` です。`&` は多重度の演算子より強く結びます
- `A implies B else C` の `else` は、いちばん近い `implies` に付きます
- `~next.next` は `~(next.next)` です。`.` が前置の `~` より強いからです

優先順位は、迷ったら括弧で包んでください。括弧は、いつでも構文解析を助けます。

## 3.17 つまずきやすい診断

診断の番号は、エラーも警告も `E` で始まります。全部の一覧は、[5 章](05-results.md)にあります。書き始めたばかりのときに、よく出会うものを挙げます。

| コード | 種類 | 意味と直し方 |
|---|---|---|
| `E0101` | エラー | ASCII 以外の記号。修正案どおりに置き換える |
| `E0201` | エラー | 構文の誤り。`=` を連ねた・`.` の右が名前でない・`A set -> B` など |
| `E0202` | エラー | 矢印の多重度を、フィールドの型の外に書いた |
| `E0203` | 警告 | `and` と `or` を括弧なしで混ぜた |
| `E0205` | エラー | 予約語を名前に使った |
| `E0301` | エラー | 真偽値・整数・関係の取り違え。整数の足し算は `plus[a, b]` |
| `E0302` | エラー | `x.f` の左辺が 1 項でない。`x >> f` と書く |
| `E0303` | エラー | 名前が見つからない。近い名前があれば「もしかして」が付く |
| `E0305` | エラー | 引数の数が合わない |
| `E0306` | エラー | 名前の重複（sig・述語・操作・enum の値） |
| `E0307` | エラー | その型に、そのフィールドがない |
| `E0308` | エラー | 再帰 |
| `E0318` | 警告 | 述語・関数の名前が、フィールドの名前と同じ |
| `E0319` | 警告 | `disj` が変数 1 つだけの宣言に付いていて、何も効かない |
| `E0320` | 警告 | `&`・`in`・`=` などの両辺の型が交わらず、式がいつも空・いつも偽（真）になる |
| `E0310` | エラー | スコープの誤り（`one sig` や enum の数・同じ sig を 2 回） |
| `E0313` | エラー | `var` でないものに `'` を付けた |
| `E0331` | 警告 | 前提だけで矛盾していて、検査が空振り |
| `E0332` | 警告 | スコープの上限だと `#X` が整数の幅を超えうる（`#X >= 3` などが黙って成り立たなくなる）。`N bits` で幅を上げる |
| `E0333` | 警告 | 「反例なし」の `check` が、整数の演算（`plus`・`minus`・`mul`・`sum`）や、幅に入らない整数のリテラルの桁あふれを数えないせいで、反例を見落としているかもしれない（`N bits` に上げると反例が出る） |
| `E0353` | 警告 | 表明の前提 `P implies Q` の `P` が一度も成り立たず、検査が空振り |
| `E0354` | 警告 | 表明の前提 `P` が、前提に出てくる sig が空のときだけ成り立つ（原子があると偽） |
| `E0355` | 警告 | `check deadlock` の行き止まりが、sig が空のインスタンスだった（`invariant { some X }` で原子のある行き止まりだけを探す） |
| `E0377` | 警告 | `--inst-from` の部分インスタンスとスコープが合わないコマンドには、`inst` を付けなかった |
| `E0410` | 警告 | 操作の中で `f'` が一部しか決まっていない |
| `E0411` | 警告 | 操作の中で `x.f'` が条件の枝の一部にしか書かれていない（ほかの枝では `f` が自由に変わる） |
| `E0430` | エラー | 操作の本体の中に、操作の発生を書いた |
| `E0501` | エラー | `fact` は使えない。`init` か `invariant` |

## 3.18 Alloy を知っている人へ

uso800 は、Alloy の考え方（関係論理と、スコープを決めた探索）を受け継いでいます。書き方は、読みやすさのために、いくつか変えてあります。

| Alloy | uso800 |
|---|---|
| `fact { … }` | `invariant { … }`（全状態）・`init { … }`（最初の状態）。`fact` は `E0501` |
| `a.b`（結合のすべて） | `a >> b`。`.` は `x.f`（左は 1 項、右はフィールド名）だけ |
| `x.next`（順序の次） | `x >> next`（`util/ordering` を開いたときは `x >> o/next`） |
| `for 4 Int` | `for 4 bits` |
| `a !in b`・`a not in b` | `not (a in b)` |
| 整数の `1 + 2`（集合の和になり、静かに誤る） | `plus[1, 2]`。整数に `+` を使うと `E0301` |
| 再帰する述語・関数を書ける | 使えない（`E0308`） |
| `for 1.. steps` | `unbounded steps` |
| `open` のパスの起点 | `open` を書いたファイルのあるフォルダ |
| `+` の中の矢印の多重度は構文の誤り | 各項に効かせる |

時相の演算子（`always`・`eventually`・`after`・`until`・`releases` と過去の演算子）、`var`、`'` は、Alloy 6 とほぼ同じ意味です。違いは、述語に `var` を引数として渡したときの読み方など、ごく一部です。草案の [10 章](../spec/grammar.md#10-時相の扱いround-7-の実装)に書いてあります。

uso800 が追加した機能は、`init`・`action`・フレームの規則・公平性・操作の発生・`inst`・テストの書き方です。

## 3.19 文法の要約

実装（`crates/uso800-syntax`）に合わせた、EBNF 風の要約です。`{ x }` は 0 回以上の繰り返し、`[ x ]` は省略可能、`( a | b )` はどちらか、`"…"` は記号・語そのもの、`(* … *)` は注釈です。式の部分は、3.16 の優先順位に従います。

```ebnf
file        = { decl } ;
decl        = [ "private" ]
              ( sigDecl | enumDecl | predDecl | funDecl | macroDecl | assertDecl )
            | initDecl | invDecl | actionDecl | command | testBlock | testSuite
            | exampleDecl | optionDecl | moduleDecl | openDecl | instDecl | refinesDecl ;

moduleDecl  = "module" path [ "[" [ "exactly" ] name { "," [ "exactly" ] name } "]" ] ;
openDecl    = [ "private" ] "open" path [ "[" name { "," name } "]" ] [ "as" name ] ;
path        = name { "/" name } ;      (* 字句の段階で 1 つの名前にまとめる *)
refinesDecl = "refines" string "as" name "{" { mapItem | actionMap } "}" ;
mapItem     = "map" name "." name [ "[" name "]" ] "=" expr ;
actionMap   = "action" name [ "[" [ names ] "]" ]
              ( "stutters" | "simulates" name "." name [ "[" [ expr { "," expr } ] "]" ] ) ;

sigDecl     = [ "var" ] [ "abstract" ] [ mult ] "sig" names
              [ "extends" name | "in" name { "+" name } ]
              "{" [ field { "," field } [ "," ] ] "}" ;
field       = [ "var" ] [ "disj" ] names ":" [ "disj" ] [ mult | "set" | "seq" ] declExpr ;
declExpr    = expr [ mult ] "->" [ mult ] declExpr | expr ;   (* 矢印の多重度は宣言でだけ *)
enumDecl    = "enum" name "{" [ names [ "," ] ] "}" ;

initDecl    = "init" block ;
invDecl     = "invariant" [ name ] block ;
predDecl    = "pred" name [ params ] block ;
funDecl     = "fun" name [ params ] ":" [ mult | "set" | "seq" ] expr block ;
macroDecl   = "let" name [ "[" names "]" ] "=" expr ;
assertDecl  = "assert" name block
            | "assert" [ name ":" ] expr "is" ( "sufficient" "for" | "necessary" "for"
                                              | "consistent" "with" | "inconsistent" "with" )
              expr [ scope ] ;
actionDecl  = [ [ "strong" ] "fair" [ "any" ] ] "action" name [ params ] block ;
params      = "[" [ param { "," param } ] "]" ;
param       = [ "disj" ] names ":" [ mult | "set" | "seq" ] expr ;

command     = ( "check" ( name | "deadlock" | "inductive" name | block )
              | "run" [ name ] [ block ] )
              [ scope ] [ objective ] ;
scope       = "for" ( count [ ( "but" | "," ) item { "," item } ]
                    | item { "," item } ) ;
item        = [ "exactly" ] count ( name | "steps" | "bits" | "seq" )
            | "unbounded" "steps" | "inst" name ;
objective   = ( "minimize" | "maximize" ) oitem { "," [ "minimize" | "maximize" ] oitem } ;
oitem       = "atoms" | expr ;

testBlock   = "test" "expect" "{" { name ":" block [ scope ]
                                    "is" ( "sat" | "unsat" | "theorem" | "checked" ) } "}" ;
testSuite   = "test" "suite" "for" name "{" { exampleDecl | assertDecl | testBlock } "}" ;
exampleDecl = "example" name "is" block "for" "{" { name "=" atomExpr } "}" ;
instDecl    = "inst" name "{" { name ( "=" | "in" | "ni" ) atomExpr } "}" ;
optionDecl  = "option" name [ "=" ( name | number ) ] ;

block       = "{" { expr } "}" ;       (* 並べた式は and *)
mult        = "one" | "lone" | "some" ;
names       = name { "," name } ;
atomExpr    = 原子（`` `o1 ``）・one sig と enum の値・none を、"+" と "->" でつないだ式 ;
count       = number ;

expr        = quant | let | binary ;   (* 前置・二項の演算子は 3.16 の表。段の順に結ぶ *)
quant       = ( "all" | "some" | "no" | "lone" | "one" | "sum" )
              qdecl { "," qdecl } "|" expr ;   (* some など: 直後が disj か「名前 :」のときだけ量化子 *)
qdecl       = [ "disj" ] names ":" [ mult | "set" | "seq" ] expr ;
let         = "let" name "=" expr { "," name "=" expr } "|" expr ;
primary     = name | name "[" [ expr { "," expr } ] "]" | number | string | atom
            | "univ" | "none" | "iden" | "Int" | "String"
            | "(" expr ")"
            | "{" qdecl { "," qdecl } "|" expr "}"   (* 内包 *)
            | "{" { expr } "}" ;                     (* ブロック *)
postfix     = primary { "'" | "." name [ "'" ] } ;
```

## 3.20 次に読むもの

- 反例の読み方と JSON は、[5 章（結果の読み方）](05-results.md)
- スコープ・ラッソ・帰納性・無界の検査・公平性・最小の反例の意味は、[4 章（検査の意味）](04-semantics.md)
- `uso800 check`・`run`・`test`・`eval` の引数は、[6 章（コマンドと MCP）](06-commands.md)
- 実装のログを仕様と突き合わせるのは、[7 章](07-conformance.md)
- 言葉が分からなくなったら、[用語集](glossary/README.md)
- 草案の元の文章（設計の記録）は、[docs/spec/grammar.md](../spec/grammar.md)

[仕様書の目次へ戻る](README.md)
