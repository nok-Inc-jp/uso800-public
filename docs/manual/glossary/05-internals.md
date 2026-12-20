# 用語集 5: しくみ（内部）の用語

uso800 が、書いた仕様を「SAT ソルバーに渡せる形」へ変えていく途中の言葉です。使うだけなら知らなくても困りませんが、結果の読み方や、「どこまで信じてよいか」を考えるときに役に立ちます。

[用語集の目次へ戻る](README.md)

---

<a id="pipeline"></a>

## 変換の流れ（pipeline）

> **一言で**: 仕様のテキストを、何段かの形に順に作り替えて、SAT ソルバーに渡すまでの道すじです。

**たとえ**: 工場のラインです。材料（`.uso` のテキスト）を流すと、段ごとに形が変わります。最後の検査機（SAT ソルバー）が「合格」か「不合格」を返すと、その結果を逆向きに読み戻して、人が読める反例にします。

```mermaid
flowchart LR
  src[".uso のテキスト"] --> parse["構文解析<br/>AST（木）"]
  parse --> tc["型検査<br/>型つき IR（Model）"]
  tc --> sc["スコープ確定<br/>原子の置き場"]
  sc --> rel["Rel-IR<br/>境界つきの関係の式"]
  rel --> circ["Circuit-IR<br/>AND と否定の回路"]
  circ --> cnf["CNF<br/>節の集まり"]
  cnf --> sat["SatBackend<br/>SAT ソルバー"]
  sat -- "解あり" --> back["解を読み戻す<br/>評価器で検算<br/>反例 JSON"]
  sat -- "解なし" --> none["反例なし<br/>（矛盾の原因）"]
```

**uso800 では**: 段ごとに、受け持つコードが決まっています。

| 段 | できるもの | コードの場所 |
|---|---|---|
| 構文解析 | AST（文法の木）と診断 | `crates/uso800-syntax` |
| 型検査 | 名前と型を解決した `Model` | `crates/uso800-core/src/typeck` ・ `model.rs` |
| スコープ確定 | どの sig に原子が何個あるか（原子の置き場） | `crates/uso800-core/src/bounds.rs` |
| Rel-IR | 境界つきの関係の式（[Rel-IR](#rel-ir)） | `translate.rs` ・ `matrix.rs` |
| Circuit-IR | AND と否定だけの回路（[回路](#circuit)） | `circuit.rs` |
| CNF | 節の集まり（[CNF](#cnf)） | `cnf.rs` |
| SatBackend | ソルバーの共通の窓口（[SAT ソルバー](#sat-solver)） | `crates/uso800-sat` |

対称性の除去の条件（同じ形の解を 1 つにまとめる条件で、[対称性の除去](03-checking.md#symmetry)を参照）も、回路の段で式に足されます。

実際に流した大きさは、結果 JSON の `stats` に出ます。`examples/perm.uso` の `check StaffCannotReadSecret` は次のとおりです（`translate_ms` と `solve_ms` は、動かすたびに変わります）。

```text
$ uso800 check examples/perm.uso --json
……
  "stats": {
    "vars": 1309,
    "clauses": 5780,
    "translate_ms": 0,
    "solve_ms": 1,
    "symmetry_breaking": true
  }
```

`vars` と `clauses` は、CNF の変数の数と節の数です。`translate_ms` が翻訳にかかった時間、`solve_ms` が SAT ソルバーの時間です（どちらもミリ秒）。

**気をつけること**: 変換のどこかが間違っていると、「反例なし」が間違いになりえます（反例のほうは[評価器と検算](#evaluator)をするので、偽物は出ません）。この「翻訳の正しさ」は、証明書でも確かめていません（[信頼の根](06-proof.md#trust-root)）。

**詳しくは**: [CLAUDE.md の設計の要点](../../../CLAUDE.md)、[Round 2 の調査（SAT への変換）](../../research/02-sat-encoding.md)

---

<a id="parse"></a>

## 構文解析・型検査・診断（parse・diagnostics）

> **一言で**: 書いた文字を文法の木にして（構文解析）、名前や型の食い違いを調べ（型検査）、問題があれば「番号・位置・直し方」つきの診断（エラーや警告）で知らせる段です。

**たとえ**: 作文の校正です。まず誤字（字句）、次に文の組み立て（構文）、最後に意味の辻褄（型）を、この順に赤ペンで直します。赤ペンには番号がついていて、「こう直してはどうですか」という案も添えてくれます。

```mermaid
flowchart LR
  src[".uso のテキスト"] --> lex["字句<br/>E01xx"]
  lex --> syn["構文<br/>E02xx"]
  syn --> ty["型・名前・スコープ<br/>E03xx と E04xx"]
  ty -- "エラーなし" --> model["型つき IR（Model）<br/>次の段へ進む"]
  lex -- "問題あり" --> diag["診断<br/>番号・位置・直し方"]
  syn -- "問題あり" --> diag
  ty -- "問題あり" --> diag
```

**uso800 では**: `uso800 parse` が、構文解析と型検査だけを行います。名前をうっかり打ち間違えると、近い名前を「もしかして」で提案します。

```uso
sig Perm {}
sig Role { grants: set Perm }
abstract sig User { roles: set Role }
assert EveryoneHasRole {
  all u: User | some u.rolse
}
check EveryoneHasRole for 3
```

```text
$ uso800 parse typo.uso --plain
エラー: 1 件
typo.uso:5:24: error[E0307]: 「rolse」というフィールドはありません。もしかして `roles`？
5 |   all u: User | some u.rolse
  |                        ^^^^^
  = 修正案: `roles` に直す
```

`--json` なら、同じ内容が機械の読める形で出ます（日本語の `message` と英語の `message_en`、位置 `span`、直し方 `fix` つきです）。

```json
{
  "code": "E0307",
  "severity": "error",
  "message": "「rolse」というフィールドはありません。もしかして `roles`？",
  "message_en": "no field named `rolse`. did you mean `roles`?",
  "span": { "file": "typo.uso", "line": 5, "col": 24, "end_line": 5, "end_col": 28 },
  "fix": { "span": { …… }, "replacement": "roles", "title": "`roles` に直す" }
}
```

番号（`E0307` など）の百の位が、段を表します。

| 帯 | 段 | 例 |
|---|---|---|
| `E01xx` | 字句 | `E0101` 使えない文字（`≠` は `!=` に直す案つき） |
| `E02xx` | 構文 | `E0201` 予期しないトークン、`E0204` sig の名前が小文字始まり（警告） |
| `E03xx` | 型 | `E0301` 真偽値・整数・関係の取り違え、`E0303` 名前が見つからない、`E0307` フィールドがない |
| `E04xx` | フレーム・状態遷移 | `E0410` 操作の中で `f'` が一部しか決まっていない（警告） |
| `E05xx` | Alloy から来た人向け | `E0501` `fact` は使えない（`invariant` を提案） |
| `E06xx` | Lean への書き出し | [Lean への書き出し](06-proof.md#export)で書き出せない形 |
| `E07xx` | 実装のログ | [トレースの検査](07-conformance.md#trace-check) |
| `E08xx` | モジュール | [モジュール](02-language.md#module) |
| `E09xx` | uso800 自身の問題 | `E0900` 内部の誤り、`E0901` 上限超え、`E0902` 時間切れ、`E0903` `trace` の引数の組が多すぎる |

警告も `E` で始まります。エラーか警告かは `severity` で分かれます。警告だけなら検査は進みます。たとえば前提だけで矛盾している仕様には、`E0331`（空振り）の警告が付きます。

```uso
sig R {}
invariant Some { some R }
invariant None { no R }
assert Any { some R }
check Any for 3
```

```text
$ uso800 check vac.uso --plain
# check Any
反例なし（スコープ: R 3）
  警告 [E0331] 前提（invariant など）だけで矛盾しています。この check は空振りです（どんな表明も通ってしまいます）。
  ……
```

**気をつけること**: 番号の「百の位」（帯）は決まっています。帯の中の個々の番号は、あとから増えたり付け直されたりすることがあります。`uso800 parse` は、構文解析だけでなく型検査もします（`check` のように反例を探すことはしません）。

**詳しくは**: [文法 6 章（エラーメッセージの方針）](../../spec/grammar.md#6-エラーメッセージの方針)、[反例 JSON](../../spec/counterexample-json.md)、[空振り](03-checking.md#vacuous)

---

<a id="rel-ir"></a>

## Rel-IR（関係の式の中間表現）

> **一言で**: スコープが決まったあとの「関係の式」です。各関係の各組が「必ず入る」「入るかもしれない」「入らない」のどれかを、あらかじめ決めてあります。

**たとえ**: 出席簿です。名前欄は印刷済みで、出席の欄は「○（必ず出席）」「空欄（来るかどうかはこれから決まる）」「欄そのものがない（絶対に来ない）」の 3 通りがあります。SAT ソルバーが決めるのは、空欄のぶんだけです。

```mermaid
flowchart TB
  rel["関係 grants: Role -> Perm<br/>スコープ: Role 2・Perm 2"]
  rel --> low["下限: 必ず入る組<br/>→ 定数 TRUE"]
  rel --> free["上限との差: 入るかも<br/>→ 新しい入力（SAT の変数）"]
  rel --> out["上限の外: 入れない組<br/>→ 定数 FALSE（セルを持たない）"]
  free --> cells["R0 -> P0 は x1<br/>R0 -> P1 は x2<br/>R1 -> P0 は x3<br/>R1 -> P1 は x4"]
```

**uso800 では**: 関係は、原子の数 n に対して「n × n の表（行列）」になります。表の各マスが、回路の部品（ゲート）です。関係の演算は、表の演算に直ります。

| 関係の式 | 表の演算 |
|---|---|
| `a + b`・`a & b`・`a - b` | マスごとの「または」「かつ」「かつ、でない」 |
| `r >> s`（結合） | 行列の積（`(r の行 i, 列 k) かつ (s の行 k, 列 j)` を、k について「または」でつなぐ） |
| `~r` | 転置（行と列を入れ替える） |
| `all x: D \| F` | 定義域 D の原子ごとに F を展開して、すべて「かつ」でつなぐ |
| `some x: D \| F` | 定義域 D の原子ごとに F を展開して、どれか「または」でつなぐ |

たとえば `Role` が 2 つのとき、`no r: Role | r in r >> ^parent`（ロールの継承は循環しない）を考えます。これは、`R0`・`R1` それぞれについて「自分から自分へ行ける」を調べた式を、「かつ」でつなぐことになります。量化子は、原子の数だけ展開されます。

```text
$ uso800 eval examples/perm.uso --cmd 0 --expr 'S0.roles >> grants' --plain
{P0}
```

これは、反例の上で `S0.roles >> grants` を計算した値です。SAT に渡す前の式は、同じ式を、定数と入力の表として持っています。

**気をつけること**:
- コードの中に、`Rel-IR` という名前の型や専用のモジュールがあるわけではありません。型検査で作る `Model`（`model.rs`）とスコープ（`bounds.rs`）を、`translate.rs` が直接「行列」に直します。ここでは、その段の中身を指す言葉として使っています。
- 大きすぎる仕様（1 つの関係が 2^20 マスを超える、原子が 4096 個を超えるなど）は、`resource_limit`（`E0901`）で断ります。

**詳しくは**: [関係](01-basics.md#relation)、[スコープ](02-language.md#scope)、[Round 2 の調査 8 章（中間表現）](../../research/02-sat-encoding.md#8-rust-実装向け中間表現-ir-案)

---

<a id="circuit"></a>

## 回路（Circuit-IR）

> **一言で**: 「かつ（AND）」と「否定」だけでできた、ブール式の配線図です。

**たとえ**: 電子回路の配線図です。部品は AND ゲートだけで、「否定」は配線の途中に付ける小さな丸（反転）で表します。入力がいくつかあって、出力（根）が 1 つ、という形です。

`(a and b) or c` は、ド・モルガンの法則を使って書き直せます。この法則は、`A または B` が `(A でない) かつ (B でない)` を否定したものと同じ、というものです。書き直すと、`not ( (not (a and b)) and (not c) )` になります。これを回路にすると、AND が 2 つです。

```mermaid
flowchart BT
  a(["入力 a"])
  b(["入力 b"])
  c(["入力 c"])
  g1["AND<br/>節点 4"]
  g2["AND<br/>節点 5"]
  root(["根"])
  a --> g1
  b --> g1
  g1 -- "否定" --> g2
  c -- "否定" --> g2
  g2 -- "否定" --> root
```

**uso800 では**: 回路は `crates/uso800-core/src/circuit.rs` にあります。決まりは次のとおりです。

- 節点（ノード）の種類は、定数・入力・n 個の入力を取る AND の 3 つだけです。「または」は、ド・モルガンの法則で AND と否定に直します
- 否定は節点ではなく、ゲートへの参照の 1 ビットです（ゲート = 節点番号 × 2 + 否定ビット）。だから、否定はタダです
- 子の節点の番号は、必ず親より小さくなります。番号の順に 1 回なめれば、全部の値が計算できます

`--certify-dir` を付けると、CNF を作る直前の回路が `.circuit` ファイルに書き出されます（[証明書](06-proof.md#certificate)の変換の検算に使います）。上の `(a and b) or c` を書き出すと、次のようになります（変換器が割り当てた変数を示す `v` の行は省きました）。

```text
uso800-circuit 1
root 11
n 1 i
n 2 i
n 3 i
n 4 a 2 4
n 5 a 7 9
```

この 5 節点の回路は、`v` の行を足して検査器 `uso800-cnf-check` に通し、あとの Tseitin 変換の CNF と節の集まりが一致することを確かめてあります。`n 1 i` は「節点 1 は入力」、`n 4 a 2 4` は「節点 4 は AND で、子はゲート 2（= 節点 1、否定なし）と 4（= 節点 2、否定なし）」です。`n 5 a 7 9` の 7 は「節点 3 の否定」、9 は「節点 4 の否定」、根の 11 は「節点 5 の否定」です。

**気をつけること**: 量化子の展開や行列の積で、回路は大きくなります。節点が 400 万個を超えそうなときは、`resource_limit`（`E0901`）で止めます。

**詳しくは**: [ハッシュコンシング](#hash-consing)、[CNF](#cnf)、[Round 2 の調査（回路と共有）](../../research/02-sat-encoding.md)

---

<a id="hash-consing"></a>

## ハッシュコンシング（hash-consing）

> **一言で**: 同じ形の部品を 1 つしか作らず、使い回す工夫です。

**たとえ**: 部品の注文です。「AND(a, b) という部品」を 2 か所で使うときに、2 個注文するのではなく、1 個だけ注文して配線を分けます。注文のたびに「同じものがもうあるか」を台帳で引きます。

```mermaid
flowchart BT
  a(["a"]) --> g["AND(a, b)<br/>1 つだけ作る"]
  b(["b"]) --> g
  g --> p1["式 1<br/>(a and b) or c"]
  g --> p2["式 2<br/>(a and b) implies d"]
```

**uso800 では**: 回路に部品を足すたびに、まず形を整えて（正規化して）から台帳を引きます。整えたあとが同じなら、同じ節点になります。

| 整え方 | 例 |
|---|---|
| 子の順番をそろえる | `and(a, b)` と `and(b, a)` は同じゲート |
| 重複を捨てる | `and(a, a)` は `a` |
| TRUE を捨てる | `and(TRUE, a)` は `a` |
| 矛盾を見つける | `and(a, ¬a)` は FALSE |
| 入れ子をほどく | `and(and(a, b), c)` は `and(a, b, c)` |
| 同じものは同じ節点 | もう一度 `and(a, b)` を作っても、節点は増えない |

回路を作るコードで確かめたところ、上の例はすべて同じゲートになりました（`crates/uso800-core/tests/circuit.rs` にもテストがあります）。

量化子を展開すると、同じ部分式がたくさん出てきます。共有しないと、回路が大きくなって、SAT ソルバーも遅くなります。Kodkod（Alloy の中の変換器）の論文には、ある問題の報告があります。共有なしにすると、変数が約 26 万、節が約 32 万増え、解く時間が約 36.7 倍になったそうです（`docs/research/02` の 2.4 節）。

**気をつけること**: 入れ子をほどくのは、子が 64 個以下の AND だけです。大きい AND の入れ子を毎回ほどくと、節点の数が子の数の 2 乗で増えるからです。大きいものは、同じ形でも別の節点になることがあります。ほどいてもほどかなくても、式の意味は変わりません。

**詳しくは**: [回路](#circuit)、[翻訳の速さの調査](../../research/11-translation-speed.md)

---

<a id="cnf"></a>

## CNF（連言標準形）

> **一言で**: 「いくつかのリテラル（変数かその否定）のどれかが真」という条件（節）を、全部「かつ」でつないだ形です。SAT ソルバーが読めるのは、この形だけです。

**たとえ**: チェックリストです。項目ごとに「AかBのどちらかは守る」と書いてあります。全部の項目を同時に満たす選び方を探します。

`(a ∨ ¬b) ∧ (b ∨ c) ∧ ¬c` なら、節が 3 つあります（`∨` は「または」、`∧` は「かつ」、`¬` は否定）。`c` は偽にするしかなく、すると `b` は真、すると `a` も真です。

```mermaid
flowchart LR
  subgraph cnf["CNF: 節を「かつ」でつなぐ"]
    c1["節 1<br/>a または ¬b"]
    c2["節 2<br/>b または c"]
    c3["節 3<br/>¬c"]
  end
  cnf --> sol["全部の節が真になる<br/>a b c の値を探す"]
  sol --> ans["a = 真・b = 真・c = 偽"]
```

**uso800 では**: CNF は、DIMACS という文字の形式でも書けます。変数に 1 から番号を付け、負の数が否定、`0` が節の終わりです。上の例はこうなります（a = 1、b = 2、c = 3）。

```text
p cnf 3 3
1 -2 0
2 3 0
-3 0
```

1 行目の `p cnf 3 3` は「変数 3 個・節 3 個」です。実際の仕様では、数が大きくなります。結果 JSON の `stats` が、その数です。`examples/perm.uso` の `check StaffCannotReadSecret` は、変数 1309 個・節 5780 個でした。

スコープを広げると、数は急に増えます。原子が 1 本の輪になる例（下の[反復二乗](#squaring)の例）で、原子を 3・5・8 個にしたときの CNF の大きさは次のとおりでした。

| 原子の数 | 変数 | 節 |
|---|---|---|
| 3 | 103 | 330 |
| 5 | 596 | 2151 |
| 8 | 2078 | 7813 |

`--certify-dir` を付けると、ソルバーに渡した CNF が `.cnf` のファイルとして残ります。

**気をつけること**: CNF の変数番号には、仕様の名前がありません。CNF を見ても、どの変数が「`S0` が `R1` を持つ」にあたるのかは分かりません。反例を人が読める形にするのは、解を読み戻す段（[変換の流れ](#pipeline)）の仕事です。

**詳しくは**: [Tseitin 変換](#tseitin)、[SAT ソルバー](#sat-solver)、[Round 2 の調査](../../research/02-sat-encoding.md)

---

<a id="tseitin"></a>

## Tseitin 変換

> **一言で**: 回路を、大きさを爆発させずに CNF に直す方法です。ゲートごとに新しい変数を 1 つ作り、「この変数は、この部品の値と同じ」という節を足します。

**たとえ**: 計算の途中経過に名札を付けることです。「(a かつ b) または c」を一気に書き直さず、「g という名札は a かつ b のこと」と先にメモしておき、あとは g を普通の変数として使います。

`(a and b) or c` が真であることを要求する例で、手で変換してみます。

1. 部品 `g = a かつ b` に、変数 `g` を作ります。「`g` と `a かつ b` が同じ」を節にします。
   - `g` が真なら `a` も真: `(¬g ∨ a)`
   - `g` が真なら `b` も真: `(¬g ∨ b)`
   - `a` と `b` が両方真なら `g` も真: `(g ∨ ¬a ∨ ¬b)`
2. 全体は「`g` または `c`」なので、節 `(g ∨ c)` を 1 つ足します。

```mermaid
flowchart LR
  gate["ゲート<br/>g = a かつ b"]
  gate --> k1["¬g または a"]
  gate --> k2["¬g または b"]
  gate --> k3["g または ¬a または ¬b"]
  root["根の要求<br/>g または c"] --> k4["g または c"]
  k1 --> cnf["CNF: 節 4 つ<br/>変数 4 つ（a b c g）"]
  k2 --> cnf
  k3 --> cnf
  k4 --> cnf
```

一気に展開した場合との差は、部品が増えると大きく開きます。たとえば `(a₁ ∧ b₁) ∨ (a₂ ∧ b₂) ∨ … ∨ (a₁₀ ∧ b₁₀)` を、分配して節にすると 2¹⁰ = 1024 個の節になります。名札を付ける方法なら、部品ごとに 3 つ + 根の 1 つで 31 個です。

**uso800 では**: `crates/uso800-core/src/cnf.rs` が、この変換をしています。上の例を実際の変換器に流すと、次の CNF になりました（変数は c = 1、b = 2、a = 3、g = 4 と付きました）。

```text
p cnf 4 4
-4 3 0
-4 2 0
4 -3 -2 0
1 4 0
```

手で作った 4 つの節と同じです。細かい決まりは次のとおりです。

- 新しい変数と節は、根から届く部分についてだけ作ります。同じ部品は 1 回だけ変換します
- 「g が真 ⟹ 子が全部真」と「子が全部真 ⟹ g が真」の両方向の節を作ります。「g が真 ⟹ 子が全部真」のような片方向の節だけにして節を減らす方法（極性つき CNF）は、採りませんでした。節が約 22% 減るものの、速くならなかったからです（`docs/decisions.md` の r15-001）
- 根が「否定なしの AND」なら、子を 1 つずつ個別に要求します（変数は作りません）。根が「否定つきの AND」（つまり「または」）なら、「子の否定のどれか」という 1 本の節にします
- 深い回路でも溢れないように、再帰ではなく自前のスタックで変換します

**詳しくは**: [CNF](#cnf)、[証明書（変換の検算）](06-proof.md#certificate)、[certificate.md の 10 章](../../spec/certificate.md)

---

<a id="sat-solver"></a>

## SAT ソルバー（BatSat・CaDiCaL）

> **一言で**: CNF を全部満たす「真偽の割り当て」を探すプログラムです。見つかれば SAT（充足可能）、見つからないと分かれば UNSAT（充足不能）と答えます。

**たとえ**: 巨大な迷路を、自動で解く機械です。出口（全部の節を満たす割り当て）があれば道順を、出口がないと分かれば「ない」と答えます。

```mermaid
flowchart LR
  cnf["CNF"] --> trait["SatBackend<br/>共通の窓口"]
  trait --> bat["BatSat<br/>純 Rust・標準"]
  trait --> cad["CaDiCaL<br/>C++・feature cadical"]
  bat --> res["SAT: 割り当て<br/>UNSAT: 解なし（と矛盾の原因）"]
  cad --> res
  cad -. "LRAT の証明" .-> cert["証明書<br/>--certify"]
```

**uso800 では**: `SatBackend` という共通の窓口（trait）があり、ソルバーはその裏で入れ替えられます（`crates/uso800-sat`）。窓口の仕事は、変数を作る・節を足す・仮定つきで解く・値を読む・矛盾に関わった仮定を返す、です。

| | BatSat | CaDiCaL |
|---|---|---|
| 実装 | 純 Rust | C++（`cadical-sys`） |
| 入り方 | 標準 | feature `cadical`（ビルドに C++ コンパイラが要る） |
| ブラウザ（WASM） | 使える | 使えない |
| 証明（LRAT） | 出せない | 出せる（`--certify` に必要） |

ソルバーは `--solver batsat|cadical` で選びます。CaDiCaL を入れていないビルドで選ぶと、分かりやすいエラーになります。

```text
$ uso800 check examples/perm.uso --solver cadical --plain
uso800 check: ソルバー「cadical」はこのビルドに入っていません（cargo build --features cadical でビルドしてください。いまは batsat を使えます）
```

CaDiCaL つきのビルドは `cargo build --features cadical` です。どちらのソルバーでも、CNF は同じです（`examples/perm.uso` の `check StaffCannotReadSecret` は、どちらも変数 1309 個・節 5780 個）。使ったソルバーは、結果 JSON の `tool.solver` に出ます。

**気をつけること**: 答え（反例がある・ない）は、どちらのソルバーでも同じになるように、差分テストで確かめています（題材のすべてのコマンドで、状態・最短の長さ・解の数が一致）。ただし、見つかる解そのものは同じとは限りません。`examples/perm.uso` の反例は、BatSat では原子が 17 個の例が、CaDiCaL では 8 個の小さい例が出ました。どちらも、評価器で検算して本物と確かめた反例です。

```text
$ uso800 check examples/perm.uso --solver cadical --plain
……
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
```

**詳しくは**: [ソルバーの調査](../../research/04-solvers.md)、[証明書](06-proof.md#certificate)、[矛盾の原因](03-checking.md#core)、[充足可能・充足不能](03-checking.md#sat)

---

<a id="squaring"></a>

## 反復二乗（推移閉包を近似せずに作る）

> **一言で**: 「行ける所」の表を、自分自身と掛け合わせて、1 回ごとに「たどれる長さ」を 2 倍にしていく計算です。少ない回数で、正確な推移閉包が作れます。

**たとえ**: 乗換案内です。1 回の乗換で行ける駅の表ができたら、その表どうしをつなぐと「2 回の乗換」まで分かります。それをまたつなぐと 4 回、8 回……と倍々に伸びます。1 回ずつ増やすより、ずっと早く全体が見えます。

原子が A〜E の 5 つで、`r` が A→B→C→D→E とつながっているとします。

```mermaid
flowchart LR
  A((A)) -- "r" --> B((B)) -- "r" --> C((C)) -- "r" --> D((D)) -- "r" --> E((E))
  A -. "1 回目" .-> C
  B -. "1 回目" .-> D
  C -. "1 回目" .-> E
  A -. "2 回目" .-> D
  B -. "2 回目" .-> E
  A -. "2 回目" .-> E
```

| 回 | 計算 | 長さいくつまでの道が入るか |
|---|---|---|
| はじめ | `M = r` | 1 |
| 1 回目 | `M = M ∪ (M >> M)` | 2 |
| 2 回目 | `M = M ∪ (M >> M)` | 4 |
| 3 回目 | `M = M ∪ (M >> M)` | 8 |

原子が n 個なら、`2^回数 ≥ n` になるまで続けます（⌈log₂ n⌉ 回）。長さ n までたどれば、輪になっている道（自分に戻る道）も含めて、すべての行き先が尽きるからです。

**uso800 では**: `^r` も `*r` も、この方法で正確に作ります（`crates/uso800-core/src/matrix.rs` の `closure`）。近似はしません。途中で表が変わらなくなれば、早めに止めます。

確かめるために、5 つの原子が 1 本の輪になる例を、`run` で探してみます。自分に戻るには、5 回たどる必要があります。2 回目までの近似だと、見逃します。

```uso
sig R { parent: lone R }

// 5 つの原子すべてが 1 本の輪になっている（どの原子からも、自分を含めすべてにたどり着く）
run { all a, b: R | b in a >> ^parent } for exactly 5 R
```

```text
$ uso800 run cyc.uso --plain
# run
例あり
  スコープ: R 5（有界の検査）

  原子:
    R  R0 R1 R2 R3 R4
  関係:
    parent  R0 -> R4, R1 -> R3, R2 -> R0, R3 -> R2, R4 -> R1
```

`R0 → R4 → R1 → R3 → R2 → R0` と、ちょうど 5 回の遷移で戻る輪が見つかりました。

**気をつけること**:
- 回路の増え方: 二乗する 1 回ごとに、n × n の表どうしの積を 1 つ作ります。だから回路は「n の 3 乗 × 二乗する回数」くらいに増えます。スコープを大きくすると、閉包を使う仕様は急に重くなります（回路が大きすぎれば `resource_limit`）。
- 近似を採らない理由: 二乗する回数を減らして近似すると、「ない道があるように見える」誤りが出ることが知られています。`docs/research/02` の 3.2 節に、公理で閉包を近似する方法で反例が間違いだった例の報告があります。uso800 はそれを避けて、正確なほうを選んでいます。

**詳しくは**: [推移閉包](01-basics.md#closure)、[Round 2 の調査 3 章（推移閉包）](../../research/02-sat-encoding.md#3-推移閉包-r-r)

---

<a id="skolem"></a>

## スコーレム化（例の値）

> **一言で**: 「ある x が存在して……」という主張の x に、具体的な名前（値）を付けることです。uso800 では、反例や例の「s = S0、d = D0」の部分です。

**たとえ**: 「この中に犯人がいる」という推理を、「犯人は田中さんだ」と名指しすることです。いるかいないかだけでなく、「誰か」まで分かるので、確かめやすくなります。

`check` では、表明 `all s: Staff, d: Doc | P` を破る反例を探します。破れるとは、「`P` が偽になる `s` と `d` がいる」ことです。その `s` と `d` が、例の値です。

```mermaid
flowchart LR
  claim["表明<br/>all s, d | P"] --> neg["否定すると<br/>some s, d | not P"]
  neg --> solved["SAT ソルバーが<br/>解を 1 つ見つける"]
  solved --> ev["評価器が、解の上で<br/>not P になる s, d を探す"]
  ev --> val["例の値<br/>s = S0、d = D0"]
```

**uso800 では**: 解が見つかったあと、評価器が、いちばん外側の量化子の変数（`check` なら `all`、`run` なら `some`）に当てはまる値を探します。見つけた値は、反例の表示に出ます。

```text
$ uso800 check examples/perm.uso --plain
……
  s = S0、d = D0 のとき StaffCannotReadSecret が成り立ちません
```

`run` なら、「例の値」として出ます。

```text
$ uso800 run examples/perm.uso --plain
……
  例の値: s = S0、d = D0
```

結果 JSON では、`check` の反例は `result.violation.witness`、`run` の例は `result.instance.skolems` に入ります。

```json
"witness": { "s": ["Staff$0"], "d": ["Doc$0"] }
```

```json
"skolems": [
  { "name": "s", "from": "run", "value": ["Staff$0"] },
  { "name": "d", "from": "run", "value": ["Doc$0"] }
]
```

この名前は、`uso800 eval` で式の中に書けます。

```text
$ uso800 eval examples/perm.uso --cmd 0 --expr 'canRead[s, d]' --plain
true
```

**気をつけること**: ここでの「スコーレム化」は、解が見つかったあとで、値に名前を付けて見せるしくみのことです。表明の外側に `all` も `some` もないときは、例の値は出ません。仕様の式の中の変数の名前と、例の値の名前（`s`・`d`）が同じになったときは、例の値の名前が優先されます。

**詳しくは**: [反例](01-basics.md#counterexample)、[部分式の値](03-checking.md#subterms)、[反例 JSON](../../spec/counterexample-json.md)

---

<a id="evaluator"></a>

## 評価器と検算（evaluator・internal_error）

> **一言で**: 具体的な解の上で、式を直接計算するプログラムです。SAT ソルバーが出した解が本物か、別の手で確かめるのに使います。

**たとえ**: 計算の検算です。電卓（SAT ソルバー）が出した答えを、そろばん（評価器）でもう一度計算して、同じになるか見ます。違っていたら、どちらかが間違っています。

```mermaid
flowchart LR
  sat["SAT ソルバーが<br/>解を返す"] --> decode["回路の値から<br/>インスタンスに読み戻す"]
  decode --> ev["評価器が別の手で<br/>構造・invariant・目標を確かめる"]
  ev -- "合う" --> show["反例・例として表示"]
  ev -- "合わない" --> ie["internal_error（E0900）<br/>uso800 自身の誤り"]
  ev --> sk["例の値も計算"]
```

**uso800 では**: 評価器（`crates/uso800-core/src/eval.rs`）は、翻訳器とは別に、意味を素直に（組の集合として）書いたものです。次の 3 つに使われます。

1. **自己検査**: SAT の解を出す前に、sig の数や継承・フィールドの型と多重度（構造）、invariant、目標（表明や `run` の本体）が、本当に成り立つかを確かめます
2. **例の値の計算**: 反例の証拠や `run` の値を求めます（[スコーレム化](#skolem)）
3. **差分テスト**: 翻訳器が作った回路と、評価器の値が食い違わないかを、テストで確かめます

自己検査に失敗すると、結果は `internal_error`（診断は `E0900`、終了コードは 70）になります。反例や例を出しません。

`uso800 eval` は、同じ評価器を、反例の上で手元から使うコマンドです。

```text
$ uso800 eval examples/perm.uso --cmd 0 --expr 'd.level' --plain
{Secret}
$ uso800 eval examples/perm.uso --cmd 0 --expr 'perms[s]' --plain
{P0}
```

**気をつけること**:
- 検算できるのは、見つかった反例や例が本物かどうかだけです。「反例なし」は、解がないことを言うので、評価器では確かめられません。それを確かめるのは、SAT ソルバーの証明と、[証明書](06-proof.md#certificate)の仕事です。
- 評価器と翻訳器は、同じ型検査の結果（`Model`）を使います。型検査やスコープ確定の誤りは、どちらにも同じように出るので、この検算では見つかりません。

**詳しくは**: [反例 JSON の 1 章](../../spec/counterexample-json.md)、[トレースの検査](07-conformance.md#trace-check)、[信頼の根](06-proof.md#trust-root)

---

[用語集の目次へ戻る](README.md) ・ [← 前: 時間と振る舞いの用語](04-temporal.md) ・ [次: 証明の用語 →](06-proof.md)
