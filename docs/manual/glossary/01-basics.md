# 用語集 1: 基本の考え方

uso800 を使うときに、いちばん最初に出てくる言葉です。上から順に読むと、話がつながるように並べています。

[用語集の目次へ戻る](README.md)

---

<a id="formal-spec"></a>

## 形式仕様（formal specification）

> **一言で**: 機械が読んで調べられるように、決まった文法で書いた仕様です。

**たとえ**: ふつうの仕様書は、人が読むための「作文」です。形式仕様は、電卓に打ち込む「式」のようなものです。式なら、電卓が計算して正しいかどうかを確かめてくれます。

```mermaid
flowchart LR
  idea["頭の中の考え<br/>（こう動くはず）"]
  prose["ふつうの仕様書<br/>（日本語の作文）"]
  formal["形式仕様<br/>（.uso ファイル）"]
  people["人が読んで<br/>レビューする"]
  tool["uso800 が<br/>機械的に調べる"]
  idea --> prose --> people
  idea --> formal --> tool
  people -. "読み違い・見落としが<br/>残りやすい" .-> miss["あいまいさ"]
  tool -- "矛盾があれば<br/>具体例を見せる" --> cex["反例"]
```

**uso800 では**: `.uso` という拡張子のファイルに書きます。たとえば `examples/perm.uso` は、「ユーザー・ロール・権限・文書」の関係を形式仕様にしたものです。

```uso
sig Role {
  grants: set Perm,      // ロールは権限をいくつか与える
  parent: lone Role,     // 親のロールは高々 1 つ
}
```

**気をつけること**: 形式仕様は「正しいプログラム」ではありません。「こうなっているはず」という**考え**を書いたものです。考えそのものが間違っていれば、uso800 がそれを見つけます。

**詳しくは**: [文法の草案](../../spec/grammar.md)

---

<a id="uso"></a>

## 仕様の「嘘」（uso800 の名前の由来）

> **一言で**: 仕様に書いた主張のうち、実は成り立たないものです。uso800 は、これを見つける道具です。

**たとえ**: 「この家のドアは、どれも鍵がないと開かない」と言ったのに、勝手口だけは鍵なしで開きます。これが仕様の「嘘」です。勝手口という**具体例**を1つ見せれば、嘘だと分かります。

```mermaid
flowchart LR
  claim["主張<br/>Staff は Secret の<br/>文書を読めない"]
  search["uso800 が<br/>スコープの中のインスタンスを<br/>しらみつぶしに探す"]
  found["嘘はっけん！<br/>読めてしまうインスタンスが<br/>1 つ見つかった"]
  none["スコープの中では<br/>嘘は見つからない"]
  claim --> search
  search -- "見つかった" --> found
  search -- "見つからない" --> none
```

**uso800 では**: 名前の「嘘八百（うそはっぴゃく）」は、「たくさんの嘘」という意味の日本語です。`uso800 check` を遊び心ありの表示で動かすと、嘘を見つけたときに次のように出ます。

```text
$ uso800 check examples/perm.uso
# check StaffCannotReadSecret
0o0 嘘はっけん！ StaffCannotReadSecret は守られていません
  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4（有界の検査です）
```

`--plain` を付けると、まじめな表示（`違反: StaffCannotReadSecret`）になります。

**詳しくは**: [反例](#counterexample)、[表明](02-language.md#assert)、[スコープ](02-language.md#scope)

---

<a id="instance"></a>

## インスタンス（instance）・例

> **一言で**: 仕様のルールをすべて守っている、具体的な状況の 1 つです。「どの原子があって、どの原子とどの原子がつながっているか」を、全部決めたものです。

**たとえ**: すごろくの盤面です。仕様は「ゲームのルール」（コマは 1 マスに 1 つだけ、など）で、インスタンスは「ルールを守った盤面の 1 つ」（コマ A は 3 マス目、コマ B は 7 マス目）です。ルールは 1 つでも、ルールを守る盤面はたくさんあります。ルールを破る盤面は、インスタンスになりません。

```mermaid
flowchart TB
  rule["仕様のルール<br/>（sig・フィールド・invariant）"]
  rule --> i1["インスタンス 1 ✅"]
  rule --> i2["インスタンス 2 ✅"]
  rule --> in["……"]
  rule -. "ルールを破るので<br/>インスタンスにならない" .-> ng["ロールの継承が<br/>循環している状況 ❌"]
```

`examples/perm.uso` で見てみます。次の 2 つは、どちらもルールを守った、別々のインスタンスです。

| | インスタンス 1 | インスタンス 2 |
|---|---|---|
| 原子 | `S0`（Staff）・`Admin`・`R0`・`P0`・`D0` | `Admin`・`R0`・`R1`・`P0`・`P1`（Staff と文書はなし） |
| `roles` | `S0 -> R0`、`Admin -> R0` | `Admin -> R0` |
| `grants` | `R0 -> P0` | `R0 -> P0`、`R1 -> P1` |
| `parent` | （空） | `R0 -> R1` |
| `level`・`readable` | `D0 -> Secret`、`D0 -> P0` | （空） |

一方、「`R0` の親が `R1`、`R1` の親が `R0`」のように継承が循環する状況は、`invariant NoRoleCycle` を破ります。uso800 は、これをインスタンスとして扱いません。

この状況を[部分インスタンス](02-language.md#inst)で固定して `run` すると、`例なし` になります。[矛盾の原因](03-checking.md#core)には `invariant NoRoleCycle` が出ます。

**uso800 では**: `uso800 run` が、条件を満たすインスタンスを 1 つ探して見せます。これを「例」と呼びます。`uso800 check` が見つける、表明を破るインスタンスは「[反例](#counterexample)」です。

```text
$ uso800 run examples/perm.uso --plain
# run
例あり
  スコープ: Perm 3, Role 3, User 3, Level 3, Doc 3（有界の検査）

  原子:
    Perm   P0 P1 P2
    Role   R0 R1
    Staff  S0
    Admin  Admin
    Level  Public Internal Secret
    Doc    D0
  関係:
    grants    R1 -> P0, R1 -> P1, R1 -> P2
    parent    R1 -> R0
    roles     Admin -> R0, Admin -> R1, S0 -> R1
    level     D0 -> Secret
    readable  D0 -> P2

  例の値: s = S0、d = D0
```

`--next N` を付けると、別のインスタンスを N 個まで続けて見られます。

**気をつけること**: この仕様書では、具体的な状況を必ず「インスタンス」と呼びます（コマンドの結果としては「例」「反例」）。ほかの呼び方はしません（[表記の決まり](../terms.md)）。
- [Alloy](08-tools.md#alloy)（先行する仕様検証ツール）の文書では、インスタンスを「モデル」と呼ぶことがあります。 <!-- 表記: 例外 -->
- SAT ソルバーの答え（「解」）は、インスタンスを作る材料です。「解」という言葉は、[しくみ](05-internals.md)と[証明](06-proof.md)の話でだけ使います。 <!-- 表記: 例外 -->

**詳しくは**: [反例 JSON](../../spec/counterexample-json.md)、[原子](#atom)、[関係](#relation)

---

<a id="counterexample"></a>

## 反例（counterexample）

> **一言で**: 表明（「いつでもこうなっているはず」という主張）を破るインスタンスです。嘘の証拠です。

**たとえ**: 「白鳥はみんな白い」という主張に対して、黒い白鳥を1羽見せることです。1つでも見せれば、主張が間違っていると分かります。

下の図は、`examples/perm.uso` で実際に見つかった反例の要点です。Staff の `S0` が、Secret の文書 `D0` を読めてしまいます。

```mermaid
flowchart LR
  S0(["S0<br/>（Staff）"]) -- roles --> R1(["R1<br/>（Role）"])
  R1 -- grants --> P0(["P0<br/>（Perm）"])
  D0(["D0<br/>（Doc）"]) -- readable --> P0
  D0 -- level --> Secret(["Secret"])
```

`S0` が持つ権限 `P0` で、文書 `D0` を読めます。`D0` は Secret なので、「Staff は Secret の文書を読めない」は嘘でした。

**uso800 では**: `uso800 check` が反例を探します。見つかると、原子・関係と、どこで破れたかを見せます。

```text
$ uso800 check examples/perm.uso --plain
# check StaffCannotReadSecret
違反: StaffCannotReadSecret
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（有界の検査）
  ……
  s = S0、d = D0 のとき StaffCannotReadSecret が成り立ちません
  部分式の値:
    真  d.level = Secret
    偽  not canRead[s, d]
    真  canRead[s, d]
```

**気をつけること**: 反例が**見つからない**ことは、「正しい」とは限りません。調べたのは、決めた[スコープ](02-language.md#scope)の中だけです。だから uso800 は、結果に必ず「どこまで調べたか」を出します。

**詳しくは**: [有界の検査](03-checking.md#bounded)、[スコープ](02-language.md#scope)、[部分式の値](03-checking.md#subterms)

---

<a id="relational-logic"></a>

## 関係論理（relational logic）

> **一言で**: 「もの」と、ものどうしの「つながり（関係）」だけで物事を表し、その上で真か偽かを決める論理です。

**たとえ**: 表計算のシートで考えると分かりやすいです。どのデータも「行の集まり」です。生徒の一覧は 1 列の表、「誰がどの部活に入っているか」は 2 列の表です。関係論理では、集合もフィールドも、全部この「表」として同じように扱います。

```mermaid
flowchart LR
  subgraph one["1 列の表 = 集合"]
    direction TB
    t1["Staff<br/>─────<br/>S0<br/>S1"]
  end
  subgraph two["2 列の表 = フィールド"]
    direction TB
    t2["roles<br/>─────────<br/>S0 │ R1<br/>S1 │ R0<br/>Admin │ R0"]
  end
  one -- "どちらも<br/>関係" --- two
```

**uso800 では**: uso800 の式は、どれも関係の値になります。`Staff` は 1 列の関係、`roles` は 2 列の関係、`S0.roles` は 1 列の関係（`{R1}`）です。

**気をつけること**: 1つの原子だけの値（`S0`）も、「1行だけの 1 列の表」として扱います。原子と、原子1つの集合を区別しません。

**詳しくは**: [文法 4.1 関係の式](../../spec/grammar.md#41-関係の式)、[Round 2 の調査（SAT への変換）](../../research/02-sat-encoding.md)

---

<a id="atom"></a>

## 原子（atom）

> **一言で**: インスタンスの中の、それ以上分けられない「もの」1つです。名前以外の中身を持ちません。

**たとえ**: 名札だけを付けたおはじきです。おはじきどうしを糸でつなぐと関係になります。おはじき自体には、色も大きさもありません。

```mermaid
flowchart LR
  subgraph Perm
    P0((P0))
    P1((P1))
    P2((P2))
  end
  subgraph Role
    R0((R0))
    R1((R1))
  end
  subgraph User
    S0((S0))
    Admin((Admin))
  end
```

**uso800 では**: 原子の名前は、次の決まりで付きます。

- ふつうは、sig の名前の頭文字と番号です（`P0`・`R1`・`S0`）。
- 頭文字が同じ sig がほかにあると、sig の名前そのものに番号を付けます（`Perm` と `Person` があれば `Perm0`・`Person0`）。
- `one sig Admin` のように 1 つしかないものと、`enum` の値（`Public`・`Secret`）は、その名前がそのまま原子の名前になります。

```text
  原子:
    Perm   P0 P1 P2 P3
    Role   R0 R1 R2 R3
    Staff  S0 S1
    Admin  Admin
    Level  Public Internal Secret
```

**気をつけること**: 原子の番号に意味はありません。`P0` と `P1` を入れ替えても、同じインスタンスとみなせます（[対称性の除去](03-checking.md#symmetry)はこの性質を使います）。

**詳しくは**: [sig](02-language.md#sig)、[インスタンス](#instance)

---

<a id="tuple"></a>

## 組（tuple）と項数（arity）

> **一言で**: 組は、原子をいくつか順に並べたもの（表の 1 行）です。項数は、その並びの長さ（表の列の数）です。

**たとえ**: 名簿の 1 行です。「S0・R1」なら 2 つ並んだ組で、項数は 2 です。

```mermaid
flowchart LR
  subgraph a1["項数 1"]
    x1((S0))
  end
  subgraph a2["項数 2"]
    y1((S0)) --> y2((R1))
  end
  subgraph a3["項数 3"]
    z1((O0)) --> z2((I0)) --> z3((Paid))
  end
```

**uso800 では**: `S0 -> R1` のように `->` でつないで書きます。フィールド `roles: set Role` は、持ち主の `User` を先頭にした項数 2 の関係です。`sig A { f: B -> C }` のように矢印を重ねると、項数 3 の関係になります。

**気をつけること**: 項数の違う関係どうしは、`+`（和）や `=`（等しい）で比べられません。型検査のエラーになります。

**詳しくは**: [関係](#relation)、[文法 4.1](../../spec/grammar.md#41-関係の式)

---

<a id="relation"></a>

## 関係（relation）

> **一言で**: 同じ項数の組の集まりです。uso800 の値は、すべて関係です。

**たとえ**: 「誰が誰をフォローしているか」の一覧です。矢印をたくさん描いた図にすると分かりやすいです。

```mermaid
flowchart LR
  subgraph User
    Admin((Admin))
    S0((S0))
    S1((S1))
  end
  subgraph Role
    R0((R0))
    R1((R1))
  end
  Admin -- roles --> R0
  Admin -- roles --> R1
  S0 -- roles --> R1
  S1 -- roles --> R0
```

**uso800 では**: 反例の「関係:」の欄に、各フィールドの組が並びます。

```text
  関係:
    roles     Admin -> R0, Admin -> R1, S0 -> R1, S1 -> R0
```

集合の演算は関係にもそのまま使えます。`a + b`（和）、`a & b`（積・共通部分）、`a - b`（差）です。

**詳しくは**: [結合](#join)、[推移閉包](#closure)、[文法 4.1](../../spec/grammar.md#41-関係の式)

---

<a id="join"></a>

## 結合（join）: `>>` と `.`

> **一言で**: 矢印をつないで、その先へたどることです。

**たとえ**: 「私の上司の上司」を調べるとき、上司の表を 2 回たどります。「ユーザー → ロール」と「ロール → 権限」をつなげば、「ユーザー → 権限」が分かります。

```mermaid
flowchart LR
  S0((S0)) -- roles --> R1((R1)) -- grants --> P0((P0))
  S0 -. "roles >> grants" .-> P0
```

**uso800 では**: 書き方が 2 つあります。

| 書き方 | 意味 | 例と値（`examples/perm.uso` の反例の上で） |
|---|---|---|
| `x.f` | 原子・集合 `x` から、フィールド `f` をたどる | `S0.roles` は `{R1}` |
| `r >> s` | 関係 `r` の矢印の先に、関係 `s` の矢印をつなぐ | `S0.roles >> grants` は `{P0}` |

`uso800 eval` で確かめられます。

```text
$ uso800 eval examples/perm.uso --cmd 0 --expr 'S0.roles >> grants' --plain
{P0}
```

**気をつけること**: [Alloy](08-tools.md#alloy) では結合も `.` で書きます（`r.s`）。uso800 では、`.` は「フィールドを読む」ときだけに使い、関係どうしの結合は `>>` と書きます。`.` の左に 2 列以上の関係を書くと、型検査のエラー E0302 になり、`>>` を使う修正案が出ます。読み違いを減らすための決まりです。

**詳しくは**: [文法 1 章（方針）](../../spec/grammar.md#1-方針)、[文法 4.1](../../spec/grammar.md#41-関係の式)

---

<a id="closure"></a>

## 推移閉包（transitive closure）: `^` と `*`

> **一言で**: 矢印を 1 回以上（`^`）、または 0 回以上（`*`）たどって行ける所を、全部まとめた関係です。

**たとえ**: 家系図で「先祖」を求めることです。親、親の親、親の親の親……と、行けるところまでたどります。

```mermaid
flowchart LR
  a((R0)) -- parent --> b((R1)) -- parent --> c((R2))
  a -. "^parent<br/>（2 回たどる）" .-> c
```

小さな例で値を見ます。`R0 → R1 → R2` と親がつながっているとき:

| 式 | 値 | 意味 |
|---|---|---|
| `parent` | `{R0 -> R1, R1 -> R2}` | 1 回たどる |
| `parent >> parent` | `{R0 -> R2}` | ちょうど 2 回たどる |
| `^parent` | `{R0 -> R1, R0 -> R2, R1 -> R2}` | 1 回以上たどる |
| `*parent` | `^parent` に、すべての原子の「自分 → 自分」を足したもの | 0 回以上たどる |
| `~parent` | `{R1 -> R0, R2 -> R1}` | 矢印の向きを逆にする（転置） |

**uso800 では**: `examples/perm.uso` は、閉包で「ロールの継承は循環しない」を書いています。

```uso
invariant NoRoleCycle {
  no r: Role | r in r >> ^parent  // 自分の先祖に自分がいない
}
```

**気をつけること**: uso800 は推移閉包を**近似しません**。スコープで決まる原子の数に合わせて、2 乗を繰り返して正確に作ります（[反復二乗](05-internals.md#squaring)）。`*r` の「自分 → 自分」は、[宇宙](#univ)のすべての原子に付きます。`Role` の原子だけではありません。

**詳しくは**: [文法 4.1](../../spec/grammar.md#41-関係の式)

---

<a id="univ"></a>

## 宇宙（`univ`）・空（`none`）・恒等（`iden`）

> **一言で**: `univ` はすべての原子の集合、`none` は空の集合、`iden` は「すべての原子が自分を指す」関係です。

**たとえ**: `univ` は「教室にいる全員」、`none` は「誰もいない」、`iden` は「全員が自分自身を指さしている」状態です。

```mermaid
flowchart LR
  subgraph univ["univ（すべての原子）"]
    a((R0))
    b((S0))
    c((P0))
  end
  a -- iden --> a
  b -- iden --> b
  c -- iden --> c
```

**uso800 では**: `some parent & iden` は「自分自身を親にしているロールがある」、`no parent & iden` は「自分が自分の親にはならない」と読めます。

**詳しくは**: [文法 4.1](../../spec/grammar.md#41-関係の式)

---

[用語集の目次へ戻る](README.md) ・ [次: 言語の用語 →](02-language.md)
