# 5. 結果の読み方

uso800 が返す結果の読み方をまとめた章です。結果 JSON のキー、CLI の表示、DOT（図）、終了コード、診断の番号を、引ける形で並べます。

JSON を読むプログラム（CI・エディタ・AI）を書く人と、CLI の出力の意味を確かめたい人が対象です。入門（[2 章](02-tutorial.md)）を読み終えていれば、読み始められます。この章の出力は、どれも実際に動かしたものです。

[仕様書の目次へ戻る](README.md)

## 5.1 結果は 1 つの JSON から作られる

uso800 の結果の正本は、[結果 JSON](glossary/08-tools.md#json) です。CLI の表示、DOT の図、ブラウザの図、MCP の応答は、すべてこの JSON から作ります。

```mermaid
flowchart LR
  S["仕様 (.uso)"] --> U["uso800 check / run / test"]
  U --> J["結果 JSON（正本）"]
  J --> C["CLI の表示"]
  J --> D["uso800 dot（DOT の図）"]
  J --> W["ブラウザの図"]
  J --> M["MCP の応答"]
```

CLI の表示は、遊び心ありと `--plain`（まじめな表示）の 2 通りです。JSON と MCP は、いつもまじめな文言で返します。

JSON は `--json` を付けると、標準出力に出ます。この章では、出力を `jq` で切り出して見せます。

```sh
uso800 check perm.uso --json | jq '{schema_version, tool, source, command, status}'
```

```json
{
  "schema_version": "0.1",
  "tool": {
    "name": "uso800",
    "version": "0.1.1",
    "solver": "batsat"
  },
  "source": {
    "file": "perm.uso",
    "sha256": "61bd42e66fe666c88cf268104e665c5561c9b8cbc40477a2981a57a0d29999b4"
  },
  "command": {
    "index": 0,
    "kind": "check",
    "name": "StaffCannotReadSecret"
  },
  "status": "violation"
}
```

この章の例は、2 章と同じ `perm.uso`（構造の仕様）と `order.uso`（状態が変わる仕様）を使います。

詳しくは [counterexample-json.md](../spec/counterexample-json.md) を見てください。

## 5.2 結果 JSON の形

### 5.2.1 最上位のキー

結果 JSON は、1 つのコマンドの結果を表すオブジェクトです。次のキーが、この順に並びます。

| キー | いつ付くか | 中身 |
|---|---|---|
| `schema_version` | 常に | 形のバージョン。いまは `"0.1"` |
| `tool` | 常に | `name`（`uso800`）、`version`、`solver`（`batsat` か `cadical`） |
| `source` | 常に | `file`（コマンドに渡したパス）、`sha256`（ソースの文字列の SHA-256） |
| `command` | 常に | `index`、`kind`、`name`（5.2.2） |
| `status` | 常に | 結果の種類（5.2.3） |
| `solution` | `--next` のとき | 何番目のインスタンスか（5.2.9） |
| `bounds` | 常に | どこまで調べたか（5.2.4） |
| `diagnostics` | 常に | 診断（警告・エラー）の配列。なければ `[]`（5.2.5） |
| `result` | 常に | 結果の中身。ないときは `null`（5.2.6） |
| `stats` | 常に | 変数の数・節の数・時間（5.2.7） |
| `certificate` | `--certify` のとき | 「反例なし」の証明書の結果（5.2.10） |
| `explore` | `--fork`・`--new` のとき | 探索の操作の情報（5.2.9） |
| `minimized` | `--minimize`・`--maximize` のとき | 最小・最大にした目的の値（5.2.9） |
| `refinement` | `check refinement` の責務のとき | 詳細化の責務と、破れた遷移（5.2.9） |
| `unbounded_fallback` | `--unbounded` を頼んだのに有界で調べたとき | 無界にできなかった理由（5.2.9） |
| `vacuity` | 「反例なし」の `check` の前提が一度も成り立たないとき（調べられなかったときも） | 前提の空振りの調べもの（5.2.9） |
| `violators` | `check --violators` で反例が出たとき | 表明を破る原子の件数と一覧（5.2.9） |
| `label_permutations` | `--permute-labels N` のとき | 見つけたインスタンスの原子の名前を、同じ sig の中で並べ替えた版（5.2.9） |

「いつ付くか」が「常に」でないキーは、付かないときはキーごと省かれます。`null` になるのではありません。

```mermaid
flowchart TD
  R["結果 JSON"] --> H["tool / source / command"]
  R --> ST["status"]
  R --> B["bounds（どこまで調べたか）"]
  R --> DG["diagnostics"]
  R --> RS["result"]
  R --> SS["stats"]
  RS --> I["instance"]
  RS --> T["trace"]
  RS --> V["violation"]
  RS --> CO["core"]
  RS --> X["inductive / unbounded"]
```

### 5.2.2 command

`command` は、どのコマンドの結果かを表します。

| キー | 中身 |
|---|---|
| `index` | `check` と `run` を通した、0 からの番号（`--cmd` に渡せる番号と同じ）。`trace` などのコマンドと、`test expect` のテストは `null` |
| `kind` | `check`・`run`・`test`・`example`。`uso800 trace` などは、そのコマンドの名前（7 章） |
| `name` | 名前。`check 表明の名前` ならその名前、`check deadlock` なら `deadlock`、名前のない `run` は `null` |

`check inductive 名前` の結果の `kind` は `check` のままです。帰納性の検査かどうかは、`result.inductive` の有無で分かります。

### 5.2.3 status の値

`status` は、結果の種類を表す文字列です。

| `status` | 出るコマンド | 意味 | `result` の中身 |
|---|---|---|---|
| `ok` | `check` | スコープの中に[反例](glossary/01-basics.md#counterexample)がなかった | `core`（付かないことがある） |
| `violation` | `check` | 反例が見つかった | `instance` か `trace`、`violation` |
| `sat` | `run` | 例が見つかった | `instance` か `trace` |
| `unsat` | `run` | スコープの中に例がなかった | `core` |
| `deadlock` | `check deadlock` | 行き止まりの状態が見つかった | `trace`（`loop_to` は `null`） |
| `unsupported` | どれでも | まだ対応していない機能を使っている（`E0390`） | `null` |
| `resource_limit` | どれでも | 大きすぎる、または `max_k`（5.2.6.6）で決着しない（`E0901`）。`trace` の 1 遷移で試す引数の組が多すぎる（`E0903`） | `null`（無界の検査は `unbounded`） |
| `timeout` | どれでも | `--timeout` の時間の上限に達した（`E0902`） | `null` |
| `internal_error` | どれでも | uso800 自身の誤り。自己検査に失敗した（`E0900`） | `null` |

`status` の名前には、`syntax_error` と `type_error` もあります。ただし、実装はこの 2 つを返しません。仕様の誤りは、5.2.5 の形で返ります。

`ok` と `unsat` は、「スコープの中では見つからなかった」という意味です。成り立つことの証明ではありません。結果の `bounds.complete` は、いつも `false` です。

[有界の検査](glossary/03-checking.md#bounded)の結果には、どこまで調べたかが必ず付きます。それが次の `bounds` です。

### 5.2.4 bounds

`bounds` は、[スコープ](glossary/02-language.md#scope)の記録です。結果の読み手は、まずここで「どこまで調べたか」を確かめます。

```sh
uso800 check perm.uso --json | jq -c '.bounds'
```

```json
{"scopes":{"Perm":4,"Role":4,"User":4,"Level":3,"Doc":4},"exact":["Level"],"steps":null,"bits":3,"complete":false}
```

| キー | いつ付くか | 中身 |
|---|---|---|
| `scopes` | 常に | sig の名前から原子の数の上限への対応。宣言の順に並ぶ。enum は値の数 |
| `exact` | 常に | 数がちょうどに決まっている sig の名前（enum、`exactly` を付けたもの） |
| `steps` | 常に | トレースの状態の数の上限。時相のない仕様では `null` |
| `bits` | 常に | 整数のビット幅。書かなければ 4 |
| `complete` | 常に | いつも `false`。有界の検査の結果だと、読み手に思い出させるための印 |
| `seq` | 列（`seq`）を使う仕様 | 列の長さの上限（`N seq`） |
| `steps_unbounded` | 無界の検査のとき | `true`。このとき `steps` は `null` |
| `fairness` | 公平性を仮定したとき | 仮定した公平性の一覧（`action`・`kind`・`per`） |
| `inst` | `inst` つきのコマンド | `name`・`atoms`・`sigs`・`fields`・`ghosts`・`widened` |

`fairness` の `kind` は `weak`（`fair`）か `strong`（`strong fair`）です。`per` は `argument`（引数の組ごと）か `action`（操作全体）です。[公平性](glossary/04-temporal.md#fairness)を仮定したコマンドだけに付きます。

`bounds.complete` が `false` なのは、無界の検査でも変わりません。トレースの長さに上限がなくても、原子の数のスコープは有限だからです。

### 5.2.5 diagnostics

`diagnostics` は、警告とエラーの配列です。1 件は次の形をしています。次の `typo.uso` は、フィールド名 `roles` を `rolse` と書き間違えた仕様です。

```uso
sig Role {}
sig User { roles: set Role }

invariant HasRole {
  all u: User | some u.rolse
}
```

```sh
uso800 parse typo.uso --json | jq '.diagnostics[0]'
```

```json
{
  "code": "E0307",
  "severity": "error",
  "message": "「rolse」というフィールドはありません。もしかして `roles`？",
  "message_en": "no field named `rolse`. did you mean `roles`?",
  "span": {
    "file": "typo.uso",
    "line": 5,
    "col": 24,
    "end_line": 5,
    "end_col": 28
  },
  "fix": {
    "span": {
      "file": "typo.uso",
      "line": 5,
      "col": 24,
      "end_line": 5,
      "end_col": 28
    },
    "replacement": "roles",
    "title": "`roles` に直す"
  }
}
```

| キー | 中身 |
|---|---|
| `code` | 診断の番号。5.6 に一覧があります |
| `severity` | `error`・`warning`・`info`。警告だけなら検査は進みます |
| `message`・`message_en` | 日本語と英語のメッセージ |
| `span` | 場所。`line`・`col`・`end_line`・`end_col` はどれも 1 始まりで、終わりの桁も含みます |
| `expected`・`found` | 構文の誤りで「何が必要で、何があったか」。ないときは省かれます |
| `fix` | 機械的に当てられる修正案（置き換える場所 `span`・`replacement`・`title`）。あるときだけ |

`fix` は、機械的に直せるものだけに付きます。AI やエディタは、`replacement` をそのまま当てられます。

警告（`E0330` や `E0331` など）は、各結果の `diagnostics` の先頭に入ります。結果そのものは、警告があっても変わりません。

仕様に構文・型の誤りがあるときは、結果 JSON ではなく、次の形が返ります。`check`・`run`・`test`・`parse` で同じです。

```sh
uso800 check typo.uso --json | jq -c '{schema_version, ok, n: (.diagnostics|length)}'
```

```json
{"schema_version":"0.1","ok":false,"n":1}
```

このとき終了コードは 2 です。`status` も `result` も付きません。

### 5.2.6 result

`result` は、結果の中身です。`status` ごとに、入っているキーが違います。

| キー | 付くとき | 中身 |
|---|---|---|
| `instance` | 時相のない `check`・`run` の反例・例 | 構造だけの[インスタンス](glossary/01-basics.md#instance)（5.2.6.1） |
| `trace` | 時相のある反例・例、`deadlock` | 状態の並び（5.2.6.2） |
| `violation` | `check` の反例 | なぜ反例なのか（5.2.6.3） |
| `core` | `ok`・`unsat` など | [矛盾の原因](glossary/03-checking.md#core)（5.2.6.4） |
| `inductive` | `check inductive` | 帰納性の検査の段階（5.2.6.5） |
| `unbounded` | 無界の検査 | 決着のつけ方（5.2.6.6） |

`instance` と `trace` は、どちらか一方だけが付きます。

#### 5.2.6.1 instance

`instance` は、時間の流れのないインスタンスです。`atoms`（原子）、`relations`（関係）、`skolems`（量化子の値）を持ちます。

```sh
uso800 check perm.uso --json | jq -c '.result.instance.atoms[] | select(.sig=="Doc" or .sig=="Level")'
```

```json
{"id":"Level$Public","sig":"Level","label":"Public","enum":true}
{"id":"Level$Internal","sig":"Level","label":"Internal","enum":true}
{"id":"Level$Secret","sig":"Level","label":"Secret","enum":true}
{"id":"Doc$0","sig":"Doc","label":"D0"}
{"id":"Doc$1","sig":"Doc","label":"D1"}
{"id":"Doc$2","sig":"Doc","label":"D2"}
```

| キー | 中身 |
|---|---|
| `atoms[].id` | 原子の識別子。`sig名$番号`、enum は `sig名$値の名前`。同じ結果の中で変わらない |
| `atoms[].sig` | 原子の sig の名前 |
| `atoms[].label` | 表示用の名前（`D0`・`Secret`）。CLI と図はこちらを使う |
| `atoms[].enum` | enum の値なら `true`（そうでなければ省かれる） |
| `atoms[].in` | `sig B in A` の `B` に入っている原子なら、その `B` の名前の配列 |
| `atoms[].inst_name` | `inst` で名前をつけた原子なら、その名前 |

整数の原子は、id が `Int$-3`、ラベルが `-3` です。文字列の原子は、id が `String$番号`、ラベルが `"text"` です。整数の原子は、フィールドや値に出てくるものだけが載ります。

関係は、フィールドごとに 1 つです。

```sh
uso800 check perm.uso --json | jq -c '.result.instance.relations[] | select(.name=="level" or .name=="readable")'
```

```json
{"name":"level","owner":"Doc","arity":2,"tuples":[["Doc$0","Level$Secret"],["Doc$1","Level$Public"],["Doc$2","Level$Public"]]}
{"name":"readable","owner":"Doc","arity":2,"tuples":[["Doc$0","Perm$0"]]}
```

`owner` はフィールドを持つ sig、`arity` は項数、`tuples` は[組](glossary/01-basics.md#tuple)の配列です。組は、原子の `id` を並べたものです。

列（`f: seq T`）のフィールドには、`"seq": true` が付きます。項数は 3 で、組は（持ち主、添字、要素）です。CLI・DOT・ブラウザは、これを持ち主ごとの `[a, b, c]` に並べ直して見せます。

`skolems` は、`all` や `some` が選んだ原子です。`check` の反例では `violation.witness` と同じ値が入ります。`run` の例では、`some` で選ばれた値と、引数つきの述語の引数が入ります。

```json
{"name":"s","from":"assert StaffCannotReadSecret","value":["Staff$0"]}
```

`value` は、1 項なら原子の `id` の配列、2 項以上なら組の配列です。

#### 5.2.6.2 trace

`trace` は、状態が変わっていくインスタンスです。最初の状態だけが全体を持ち、2 つ目からは前の状態との差分だけを持ちます。結果が短くなり、何が変わったかも読みやすくなります。

```sh
uso800 check order.uso --cmd deadlock --json | jq -c '.result.trace.states[]'
```

```json
{"i":0,"action":null,"relations":[{"name":"status","owner":"Order","arity":2,"tuples":[["Order$0","Status$Unpaid"]]},{"name":"refunded","owner":"Order","arity":2,"tuples":[]}]}
{"i":1,"action":{"name":"pay","args":{"o":["Order$0"]}},"changes":[{"relation":"status","owner":"Order","removed":[["Order$0","Status$Unpaid"]],"added":[["Order$0","Status$Paid"]]}]}
{"i":2,"action":{"name":"ship","args":{"o":["Order$0"]}},"changes":[{"relation":"status","owner":"Order","removed":[["Order$0","Status$Paid"]],"added":[["Order$0","Status$Shipped"]]}]}
```

| キー | 中身 |
|---|---|
| `static` | 時間で変わらない部分。`atoms`（トレースのどこかの状態に現れる原子すべて）と、`var` でないフィールドの `relations` |
| `states[].i` | 状態の番号（0 から） |
| `states[].action` | その状態に至った遷移の操作。状態 0 は `null`。`name` と、引数の `args`（引数の名前から値への対応） |
| `states[].relations` | 状態 0 だけ。`var` の関係の全体 |
| `states[].changes` | 状態 1 以降。変わった関係の差分。`relation`・`owner`・`removed`・`added` |
| `loop_to` | 最後の状態の次に戻る状態の番号。[ラッソ](glossary/04-temporal.md#lasso)の輪の入口 |
| `loop_action` | 最後の状態から `loop_to` に戻る遷移の操作 |
| `loop_state` | `--loop-state` を付けたときだけ。戻り先へ戻る最後の遷移のあとの状態。`i`（`states` の数）・`action`（`loop_action` と同じ）・`changes`（最後の状態からの差分。中身は `states[loop_to]` と同じ） |
| `skolems` | 量化子の値（`run` の例、`check` の反例） |

何も起きない遷移（stuttering）の `action` は、`{"name":"stutter"}` です。`args` はありません。

`loop_to` が `null` のトレースは、輪のない有限の道です。`check deadlock` の結果がそうです。このとき `loop_action` はありません。

```sh
uso800 check order.uso --cmd EveryOrderShips --json | jq -c '.result.trace | {loop_to, loop_action}'
```

```json
{"loop_to":0,"loop_action":{"name":"stutter"}}
```

この反例は、状態 0 だけのトレースです。最後の状態から、何も起きない遷移で状態 0 に戻り続けます。注文は、いつまでも出荷されません。

#### 5.2.6.3 violation

`violation` は、`check` の反例が「なぜ反例なのか」を表します。

```sh
uso800 check perm.uso --json | jq -c '.result.violation | {property, witness, hint}'
```

```json
{"property":"StaffCannotReadSecret","witness":{"s":["Staff$0"],"d":["Doc$0"]},"hint":"s = Staff$0、d = Doc$0 のとき StaffCannotReadSecret が成り立ちません"}
```

| キー | 中身 |
|---|---|
| `property` | 破れた表明・性質の名前 |
| `span` | その性質の、仕様の中の場所 |
| `witness` | 「すべての〜」が破れたときの、具体的な値（変数の名前から値への対応）。述語の呼び出しの中・入れ子の `all`・`P implies Q` の `Q` の中・`or`・`let`・`not (some …)`・`no …` の中の量化子も入る |
| `subterms` | 破れた式の部分式ごとの真偽（下の説明） |
| `hint` | 定型の短い説明。自然な文章の要約は、AI の側で作る |

`subterms` は、反例の上で各部分式がどんな値かを表します。1 件は `expr`（式の文字列）、`span`、`values_by_state`（状態ごとの真偽の配列）です。

```sh
uso800 check perm.uso --json | jq -c '.result.violation.subterms[] | {expr, values_by_state}'
```

```json
{"expr":"d.level = Secret","values_by_state":[true]}
{"expr":"not canRead[s, d]","values_by_state":[false]}
{"expr":"canRead[s, d]","values_by_state":[true]}
```

時相のない反例では、`values_by_state` の要素は 1 つです。同じ反例の上で `uso800 eval` が返す値と一致します。時相のある反例では、状態ごとの値が並びます。たとえば `[true, false]` は、状態 0 で真、状態 1 で偽という意味です。

`subterms` には、`and`・`or`・含意・`iff`・`not` で分けた項が出ます。そのうち、値が真偽のものだけです。多くても 30 件です。値が集合や整数の式は出ません。

詳しくは[部分式の値](glossary/03-checking.md#subterms)を見てください。

#### 5.2.6.4 core

`core` は、「反例なし」「例なし」の理由です。仕様の制約のうち、結論に関わったものを挙げます。

```sh
uso800 check order.uso --cmd ShippedIsFinal --json | jq -c '.result.core | {must: [.must[] | {decl, kind}], may, minimal}'
```

```json
{"must":[{"decl":"遷移（action と stuttering）","kind":"transition"},{"decl":"assert ShippedIsFinal","kind":"goal"}],"may":[],"minimal":true}
```

| キー | 中身 |
|---|---|
| `must` | どの最小の矛盾にも必ず入る制約 |
| `may` | 見つけた 1 つの最小の矛盾に入っているが、`must` ではない制約 |
| `minimal` | 制約を 1 つずつ外して確かめ、余分なものを除いたか。原因が多いときは `false` で、余分な制約を含みうる |

制約の 1 件は、`decl`（`invariant NoRoleCycle`、`field Role.parent` のような名前）、`kind`、`span` です。`kind` は次のどれかです。

| `kind` | 意味 |
|---|---|
| `sig`・`field` | sig・フィールドの宣言 |
| `invariant`・`init` | 仕様の事実 |
| `transition` | 遷移（`action` と stuttering） |
| `fairness` | 公平性の仮定（`fair action`） |
| `assumed` | `check inductive` で、状態 0 で P が成り立つという仮定 |
| `goal` | 調べている表明・`run`・テストそのもの |

前提だけで矛盾しているときは、[空振り](glossary/03-checking.md#vacuous)の警告 `E0331` が `diagnostics` に付きます。このときの `must` と `may` は、前提だけで決まります。

詳しくは[矛盾の原因](glossary/03-checking.md#core)を見てください。

#### 5.2.6.5 inductive

`check inductive 名前` の結果には、`result.inductive` が付きます。次の `ind.uso` は、ランプが最初は赤で、`flip` で緑になる仕様です。「いつも赤」は帰納的ではありません。

```uso
enum Light { Red, Green }
sig Lamp { var l: one Light }
init { all x: Lamp | x.l = Red }
action flip[x: Lamp] { x.l' = Green }
assert AllRed { always all x: Lamp | x.l = Red }
check inductive AllRed for 1 Lamp
```

```sh
uso800 check ind.uso --json | jq -c '.status, .result.inductive'
```

```json
"violation"
{"phase":"step","checked":["base","step"]}
```

| キー | 中身 |
|---|---|
| `phase` | [帰納性の反例（CTI）](glossary/03-checking.md#inductive)が見つかった段階。`"base"`（`init` を満たす状態で P が破れる）か `"step"`（P を満たす状態から 1 回の遷移で破れる）。帰納的なら `null` |
| `checked` | 調べた段階。`base` で見つかったときは `["base"]` だけ |

CTI の `trace` は、`loop_to` が `null` の有限の道です。`step` の状態 0 は、到達できるとは限りません。したがって、帰納的でないことは、嘘（反例）とは限りません。

#### 5.2.6.6 unbounded

無界の検査（`unbounded steps`、`--unbounded`）の結果には、`result.unbounded` が付きます。次の `ub.uso` は、ランプの状態がいつも 1 つだけだという表明を、無界に調べます。

```uso
enum St { On, Off }
sig P { var st: one St }
init { all p: P | p.st = On }
action off[p: P] { p.st' = Off }
assert OneState { always all p: P | one p.st }
check OneState for 2 P, unbounded steps
```

```sh
uso800 check ub.uso --cmd OneState --json | jq -c '.status, .bounds, .result'
```

```json
"ok"
{"scopes":{"St":2,"P":2},"exact":["St"],"steps":null,"bits":4,"complete":false,"steps_unbounded":true}
{"unbounded":{"method":"k-induction","verdict":"holds","k":1,"max_k":64}}
```

| キー | 中身 |
|---|---|
| `method` | `k-induction`（安全性）、`recurrence-diameter`・`k-liveness`（活性。決着をつけた方式。意味は 4 章） |
| `verdict` | `holds`（`status: ok`）、`violated`（`violation`）、`undecided`（`resource_limit`、`E0901`） |
| `k` | `holds` は決着した k。`violated` は反例のトレースの状態の数。`undecided` は `null` |
| `max_k` | k を増やした上限（既定 64、`--max-k`） |
| `vacuous` | 前提だけで矛盾していて空振りのときだけ `true`（`E0331` も付く） |
| `k_liveness` | `k-liveness` で `holds` のときだけ。`rounds`・`depth`・`guesses` |
| `requested_k_liveness` | `--liveness k-liveness` か `--liveness auto`（既定。活性の無界の検査）で k-liveness を試したときだけ `true` |

`holds` は、原子のスコープの中で、どんな長さのトレースでも成り立つという意味です。スコープを超えた原子の数のことは、何も言っていません。

[k-帰納法](glossary/03-checking.md#k-induction)の詳しい意味は、4 章を見てください。

### 5.2.7 stats

`stats` は、求解の規模と時間です。

```sh
uso800 check perm.uso --json | jq -c '.stats'
```

```json
{"vars":1309,"clauses":5780,"translate_ms":0,"solve_ms":2,"symmetry_breaking":true}
```

| キー | 中身 |
|---|---|
| `vars`・`clauses` | SAT ソルバーに渡した問題の、変数の数と節の数 |
| `translate_ms` | 仕様から CNF（SAT ソルバーに渡す論理式の形）への変換にかかった時間（ミリ秒） |
| `solve_ms` | ソルバーの時間（ミリ秒） |
| `symmetry_breaking` | 対称性の除去を使ったか |

時間は、実行のたびに変わります。結果を比べるときは、`stats` を除いてください。未対応・時間切れの結果では、`vars` や `clauses` が 0 になります。

### 5.2.8 結果が複数あるとき

`--json` の出力の形は、実行したコマンドの数で決まります。

| 実行したもの | 出力の形 |
|---|---|
| コマンド 1 つ（`--cmd`、または 1 つしかない） | 結果のオブジェクト |
| 同じ種類のコマンドが 2 つ以上 | 結果の配列 |
| `--all` | `{ schema_version, summary, results }` |
| `--next N` で、見つかったインスタンスが 2 つ以上 | 結果の配列（インスタンスの数だけ） |
| `--next N` で、見つかったインスタンスが 1 つだけ | 結果のオブジェクト（`--next 1` も同じ） |

`--cmd` がなければ、`check` はファイルの `check` コマンドを、`run` は `run` コマンドを、すべて実行します。`--cmd` で 1 つに絞れます。名前か番号で選びます。番号は `check` と `run` を通した番号です。そのため、`uso800 run order.uso --cmd 0` のように、番号なら `run` でも `check` を選べます。

見つかる数で形が変わるので、`--next` を使うプログラムは、配列とオブジェクトの両方を受けられるようにしてください。

`--all` は、`check` も `run` も、まとめて回します。`summary` には、種類と状態ごとの数が入ります。

```sh
uso800 check order.uso --all --json | jq -c '.summary'
```

```json
{"check":{"deadlock":1,"ok":1,"total":3,"violation":1},"commands":4,"error":0,"limit":0,"run":{"sat":1,"total":1,"unsat":0},"unsupported":0}
```

`summary` のキーの並びは、辞書順です。

### 5.2.9 --next・探索・最小化の付録

`--next N` で複数のインスタンスを求めると、各結果に `solution` が付きます。

```sh
uso800 run perm.uso --next 2 --json | jq -c '[.[] | .solution]'
```

```json
[{"index":1,"of_requested":2,"exhausted":false},{"index":2,"of_requested":2,"exhausted":false}]
```

| キー | 中身 |
|---|---|
| `index` | 1 から数えた番号 |
| `of_requested` | 求めた数（`--next` の N） |
| `exhausted` | これ以上ないと確かめた最後のインスタンスだけ `true` |
| `timed_out` | 時間の上限で次のインスタンスの探索が止まったときだけ `true`（`E0902`） |

`--fork K`・`--new init|config|trace` で別のインスタンスを探したときは、トップレベルに `explore` が付きます。

```sh
uso800 check order.uso --cmd 1 --next 2 --fork 0 --json | jq -c '.explore'
```

```json
{"op":"fork","k":0,"anchor":1,"found":0,"of_requested":2,"exhausted":true}
```

| キー | 中身 |
|---|---|
| `op` | `fork`・`new_init`・`new_config`・`new_trace` |
| `k` | `fork` のときだけ。状態の番号 |
| `anchor` | 何番目のインスタンスから探したか |
| `found` | この探索で見つけた数。0 なら「別のインスタンスはなかった」で、`result` は `null` |
| `of_requested`・`exhausted` | 上限と、これ以上ないと確かめたか |
| `timed_out` | 時間の上限で止まったときだけ `true` |

この例では、状態 0 から別のトレースを探しましたが、ありませんでした。`fork`・`new init`・`new trace` は、時相のある仕様だけで使えます。`E0010`〜`E0013` の診断が、使えない理由を返します。

`--minimize`・`--maximize` で最小・最大のインスタンスを探したときは、`minimized` が付きます。

```sh
uso800 check perm.uso --minimize atoms --json | jq -c '.minimized | {objective, value, proven, iterations, within}'
```

```json
{"objective":[{"goal":"minimize","term":"atoms"}],"value":[4],"proven":true,"iterations":5,"within":"bounds"}
```

| キー | 中身 |
|---|---|
| `objective` | 目的の一覧（書いた順。先の項目ほど優先）。`goal` と `term` |
| `value` | このインスタンスの目的の値。評価器で数え直した値 |
| `proven` | 最適と確かめたか。`true` でも、最適は `bounds` の中だけの話 |
| `iterations` | ソルバーを呼んだ回数 |
| `timed_out` | 時間の上限で確認が止まったときだけ `true`。`proven` は `false` |
| `within` | いつも `"bounds"` |
| `message`・`message_en` | 説明文。最適と確かめたとき、目的の値が定まらず最小化しなかったとき、確かめきれなかったときの 3 通り |

時間の上限で止まっても、見つけたインスタンスは有効です。ただし、最小とは確かめられていません。このときは警告 `E0902` が付きます。

設計の[詳細化](glossary/02-language.md#refinement)を調べる `check refinement` は、責務ごとに結果を 1 つ返します。`command.name` は、`refine/GRD/ship@A.ship` のような責務の名前です。どの結果にも `refinement` が付きます。

```sh
uso800 check examples/design/order-2phase.uso --cmd 'refine/EN' --json | jq -c '.refinement'
```

```json
{"obligation":"EN"}
```

| キー | 中身 |
|---|---|
| `obligation` | `INIT`・`GRD`・`SIM`・`INV`・`EN` |
| `concrete_action`・`abstract_action` | `GRD`・`SIM` の、具象の操作と、対応する抽象の操作（`A/ship`）。`stutters` の操作には `abstract_action` がなく、`stutter` が `true` |
| `abstract_invariant` | `INV` の、抽象の不変条件の呼び名 |
| `at_state` | 反例のときだけ。責務が破れた状態（`GRD`・`SIM` は、その状態からの遷移） |
| `args` | 反例のときだけ。その遷移の操作の引数 |
| `abstract_before`・`abstract_after` | 反例のときだけ。具象の状態を `map` で写した、抽象の `var` フィールド（`abstract_after` は `GRD`・`SIM` だけ） |

どこまで調べたか（スコープと `steps`）は、ふつうの `check` と同じく `bounds` に出ます。反例の `violation.hint` は、責務の言葉の説明になります。

#### 名前を並べ替えた版（`label_permutations`）

`--permute-labels N`（`check`・`run`）を付けると、見つけたインスタンスの原子の名前（`label`）を**同じ sig の中で入れ替えた版**を、トップレベルの `label_permutations` に最大 N 通り足します。元のインスタンスと並びは含みません。

```sh
uso800 run perm.uso --permute-labels 2 --json | jq -c '.label_permutations[] | [.index, .labels]'
```

| キー | 中身 |
|---|---|
| `index` | 1 から数えた番号 |
| `labels` | 原子の `id` から新しい `label` への対応。入れ替えた sig の原子だけ |
| `instance` | `label` を入れ替えたインスタンスそのもの（`id`・関係は元のまま）。静的な結果だけ。トレースの結果では省く（`labels` を `trace.static.atoms` に当てる） |

- 入れ替えるのは、`enum` の値と整数を除く原子です。原子が 1 つの sig は動きません
- 順は決まっています。1 通り目は sig ごとに並びを逆にしたもの、2 通り目からは通し番号を種にした擬似乱数です。同じ並びは重ねません。入れ替えが N 通りに足りないとき（原子が少ない）は、あるだけです
- 同じ制約を `--next` で列挙しても、対称性の除去のため、名前の違うだけの形は 1 つしか出ません。ファイルやフォルダの名前の順に頼る実装（並べ方に依る癖）を調べるときは、この版を実装に流します（事例: （非公開の事例））
- 付かないのは、結果がインスタンスもトレースも持たないとき（反例なし・例なし）です

#### 表明を破る原子の件数（`violators`）

`check --violators` を付けて反例が出たとき、トップレベルに `violators` が付きます（Round 112。付けなければ、これまでと同じ JSON です）。表明が外側 `all x: S | …` の形のとき、見つけた反例の上で、表明を破る原子（変数が複数なら組）を評価器で数えたものです。判定は変えません。

```json
{"available":true,"vars":["r"],"domain":"Rec","count":3,"total":5,"tuples":[[{"id":"Rec$1","label":"R1","inst_name":"r2"}],…],"truncated":false,"omitted":0}
```

| キー | 中身 |
|---|---|
| `available` | 数えられたか。外側が `all` でない表明などは `false`（`reason`・`reason_en` が理由。ほかのキーは出ない） |
| `vars` | 量化子の変数の名前（`all a, b: S` なら 2 つ） |
| `domain`・`total` | 変数が 1 つのときだけ。定義域 `S` のソースの文字列と、その原子の数 |
| `count` | 破る原子（組）の数 |
| `tuples` | 破る原子（組）。原子の番号の順。200 まで。原子は `id`・`label`・あれば `inst_name`（`eval` の値と同じ形） |
| `truncated`・`omitted` | 200 を超えて省いたか、省いた数 |

時相のインスタンスは状態 0 で数えます。CLI の表示は [6.3](06-commands.md#63-check-と-run) にあります。

#### 前提の空振り（`vacuity`）

「反例なし」の `check` で、表明が `P implies Q` の形のとき、uso800 は、同じスコープで前提 `P` が成り立つインスタンスがあるかを確かめます。もう 1 回 SAT ソルバーにかけます。`always (P implies Q)` や `all x: A | P implies Q` も同じです。

**一度も成り立たなければ、`implies` は常に真になり、`check` は何も調べていません。**これを[空振り](glossary/03-checking.md#vacuous)として、警告 `E0353` と `vacuity` を付けます。

```json
{"checked":true,"vacuous":true,"antecedent":"IdsUnique","reason":"前提「IdsUnique」が成り立つインスタンスが、同じスコープに 1 つもありません。…"}
```

| キー | 中身 |
|---|---|
| `checked` | 確かめられたか。`false` のときは、`reason` が飛ばした理由（無界の検査・時間の上限など） |
| `vacuous` | 前提が一度も成り立たないとき `true`。`checked` が `false` のときは `false` |
| `antecedent` | 前提 `P` のソースの文字列 |
| `reason`・`reason_en` | 日本語と英語の説明 |
| `only_when_empty` | 前提が成り立つのは、これらの sig が空のときだけ（`E0354`）。なければ出ません |

前提が成り立っても、前提に出てくる sig（`one sig`・enum を除き、6 個まで）を 1 つずつ「空でない」に限って解き直します。成り立たなくなる sig があれば、`vacuous` は `false` のまま、`only_when_empty` にその sig の名前を入れて、警告 `E0354` を付けます。`all disj a: Wait, b: Wait | …` のように、`Wait` に原子が 1 つでもあると偽になる前提が、この形です。

```json
{"checked":true,"vacuous":false,"antecedent":"IdsUnique","reason":"前提「IdsUnique」は、sig「Wait」が空のときだけ成り立ちます。…","only_when_empty":["Wait"]}
```

追加の求解は、前提に出てくる sig の数だけです（上の 6 個まで）。ある事例の 3 つの仕様（`check --all`）で測ると、増えた時間は、ほぼ誤差でした（1 つの仕様で 12%）。そのため、`E0353` と同じく既定で行い、`--no-vacuity` で止めます。

前提が成り立つときは、何も付きません。確認は既定で行います。CLI の `--no-vacuity`、MCP の `check` の `no_vacuity: true` で止められます。外側の `all x` は `some x`、`always` の中は `eventually` に直して調べるので、「どこかの状態で、どれかの値で前提が成り立つか」を見ています。`E0331`（前提だけで矛盾）が出ているときは、重ねて調べません。

#### `--unbounded` が効かなかったとき（`unbounded_fallback`）

`--unbounded` を頼んだ `check` が、無界の検査に使えない形のとき、書いたとおりの有界の検査で調べます。使えない形は、操作の発生を含むものや、`always P`・`P implies always Q`（P・Q は今の状態だけ）の形でないものなどです。含意の中に `always` があって使えないときは、理由の文に書き直し方（`always (P implies Q)`）が出ます。

`always (P implies after Q)` のように、`always` の中に `after`（次の状態）か `'` がある形は、1 つの状態ではなく「この状態と次の状態の組」についての性質（遷移の性質）です。無界の検査（k-帰納法）は 1 つの状態の性質 `always P` にしか使えないので、有界で調べます。理由の文の先頭に、遷移の性質だからと、書き直し方（1 つ前の状態の値を覚える `var` を足して `always P` の形にする）が出ます。答え（成り立つ・反例あり）は、有界の検査のものです。

そのことが分かるように、結果に `unbounded_fallback`（`requested: true`、`reasons`・`reasons_en`）が付きます。CLI には `注意: --unbounded を頼まれましたが、…有界で調べました` の行が出ます。


### 5.2.10 certificate

`--certify` を付けて「反例なし」「例なし」を調べると、`certificate` が付きます。[LRAT](glossary/06-proof.md#lrat) は、SAT ソルバーが「充足不能」（式を満たす割り当てがない）と答えた理由を、あとから検査できる形にしたものです。`certificate` は、その LRAT の証明書を Lean の検査器が確かめた結果です（8 章）。

| キー | 中身 |
|---|---|
| `status` | `checked`（すべての CNF の充足不能を確かめた）、`failed`（検査器が拒否した）、`skipped`（作らなかった。`reason` に理由） |
| `reason` | `failed`・`skipped` のときだけ。理由の文 |
| `format`・`mode` | `lrat`。`native`（既定）か `kernel`（`--certify=kernel`） |
| `solver`・`checker` | 証明を出したソルバーと、確かめた検査器 |
| `checks[]` | CNF ごとの結果。`cnf_sha256`・`variables`・`clauses`・`lrat_steps`・`prove_ms`・`check_ms`・`translation` など |
| `trust` | 確かめたこと（`verified`）と、信じているもの（`assumed`）。必ず付く |

`failed` の結果は、終了コード 70（内部エラー）になります。`skipped` のときは、結果の `status` のままです。

`--certify` を付けても、反例や例が見つかったときは、`certificate` は付きません。この節の形は、`--certify` つきのビルドを用意した環境の出力です。既定のビルドは CaDiCaL を含まないので、`--certify` を付けると使い方の誤り（64）になります。証明書の中身は[8 章](08-lean-certificate.md)で説明します。

### 5.2.11 テストの結果（test --json）

`uso800 test` の `--json` は、結果のオブジェクトの代わりに、テストの一覧を返します。

```sh
uso800 test perm.uso --json | jq -c '.tests[] | {name, expect, outcome, status}'
```

```json
{"name":"adminReadsEverything","expect":"theorem","outcome":"pass","status":"ok"}
{"name":"cycleImpossible","expect":"unsat","outcome":"pass","status":"unsat"}
```

最上位は `{ schema_version, tests, suites }` です。`suites` は、`test suite` があるときだけ付きます。

| `tests[]` のキー | 中身 |
|---|---|
| `name` | テストの名前 |
| `expect` | `sat`・`unsat`・`theorem`・`example`。仕様で `is checked` と書くテストは、`theorem` と出る |
| `outcome` | `pass`・`fail`・`skipped` |
| `status` | 実際の結果の `status`（`ok`・`sat`・`unsat` など） |
| `bounds` | どこまで調べたか（5.2.4 と同じ形） |
| `core` | `unsat`・`theorem` が通ったときの矛盾の原因。`example` が不合格のときは、反した制約 |
| `diagnostics` | そのテストの診断。あるときだけ |
| `suite` | `test suite for 述語` の中なら、その述語の名前 |
| `relation` | `assert P is … Q` のテストだけ。`kind`・`p`・`q`・`verdict`・`failed`・`p_satisfiable`・`q_satisfiable` |
| `result` | `assert P is … Q` の反例・例（`instance` か `trace`） |

`suites[]` の 1 件は、`pred`・`pass`・`fail`・`skipped`・`tests`（テストの名前の配列）です。

`relation.verdict` の値は、次の 6 つです。

| 値 | 意味 |
|---|---|
| `holds` | `sufficient`・`necessary` が通った（スコープの中で反例なし） |
| `counterexample` | `sufficient`・`necessary` が通らなかった（反例あり） |
| `consistent` | P と Q が同時に成り立つ例がある |
| `vacuous` | P と Q が同時には成り立たない（空振り） |
| `inconsistent` | `inconsistent with` が通った（同時に成り立つ例がない） |
| `unknown` | テストが決着しなかった（`outcome` は `skipped`） |

`failed` は、`counterexample` のときだけ付きます。破れた側の `"p"` か `"q"` です。`p_satisfiable`・`q_satisfiable` は、P だけ・Q だけで成り立つインスタンスがあるかを表します。次の場合に、調べて付けます。

- `vacuous` のとき: 両方
- `sufficient` が `holds` のとき: `p_satisfiable`
- `necessary` が `holds` のとき: `q_satisfiable`

調べないときは、キーごと省かれます。

`inconsistent with` が通らなかったときの `verdict` は `consistent` です。

P か Q のどちらかが単独で成り立たない（`p_satisfiable` か `q_satisfiable` が `false`）ときだけ、警告 `E0352` が付きます。どちらも単独で成り立つのに同時には成り立たない `vacuous` には、付きません。

`test --against REF.uso --json` は、さらに別の形を返します。最上位は `schema_version`・`status`・`spec`・`reference`・`summary`・`tests` です。`--mutants` のときだけ `mutation` が付きます。`status` は `ok`・`spec_error`・`reference_error` のどれかです。

`tests[]` の 1 件は、`name`・`expect`・`line`・`col`・`spec`・`reference`・`verdict` を持ちます。`verdict` は `agree`・`disagree`・`inconclusive`・`unresolved` のどれかです。

意味は[6 章](06-commands.md)と、用語集の[`against`](glossary/03-checking.md#against)を見てください。

### 5.2.12 そのほかのコマンドの結果

`req check --json` と `diff --json` は、結果 JSON（`status` や `result` を持つもの）ではなく、次の形です。MCP の `req_check`・`diff_spec` も同じ形を返します。`formalize --json` の形は [6.19](06-commands.md#619-formalize) にあります。

`req check --json`:

| キー | 中身 |
|---|---|
| `schema_version` | `"0.1"` |
| `ok` | 仕様が読めて、E1001〜E1005 が 1 つもないとき `true`（注意だけなら `true`） |
| `requirements[]` | 読み取った要件。`id`・`text`・`kind`（`構造`・`操作`・`安全性`・`活性`・`仮定`）・`spec[]`・`examples[]`・`observe`・`draft`（`[案]` で始まるか） |
| `issues[]` | 問題。`code`（E1001〜E1012）・`severity`（`error`・`warning`・`info`）・`id`（要件に結びつかない問題では省く）・`line`（要件ファイルの行。1 から）・`message`・`message_en` |
| `diagnostics[]` | 仕様の構文・型の診断（5.2.5 と同じ形） |

`diff --json` のキーは、次のとおりです。意味は [6 章](06-commands.md)の `diff_spec` にあります。

| キー | 中身 |
|---|---|
| `schema_version`・`ok` | 版と、2 つの仕様が読めて比べられたか |
| `diagnostics[]` | 読めなかった仕様の診断（文頭に `（before）` か `（after）` が付く） |
| `summary` | `added`・`removed`・`changed`・`unchanged` の数と、`needs_approval` |
| `items[]` | 項目ごとの差。`kind`（`assert`・`invariant`・`init`・`fair`）・`name`・`change`・`before`・`after`・`classification`・`evidence`・`reason`・`risk`・`note` |

`trace`・`testgen`・`simulate`・`enabled` の結果も、JSON です。`schema_version`・`tool`・`command`・`status`・`bounds`・`diagnostics` を持ちます。

`status` の値は、コマンドごとに違います。

| コマンド | `status` の値 |
|---|---|
| `trace` | `conforms`・`diverges`・`invalid_log` と、共通の 4 つ（下の注） |
| `testgen` | `ok`・`unsat` と、共通の 4 つ |
| `simulate` | `violation`・`no_violation_found`・`unsat` と、共通の 4 つ |
| `enabled`（ログから） | `ok`・`log_diverges` |

共通の 4 つは、`unsupported`・`resource_limit`・`timeout`・`internal_error` です。

`result` の中身は、[7 章](07-conformance.md)で説明します。

## 5.3 CLI の表示

CLI の表示は、結果 JSON から作られます。意味は同じで、読みやすさだけが違います。

### 5.3.1 遊び心ありと --plain

何も付けないと、遊び心のある表示です。`--plain` を付けると、まじめな表示になります。

```text
$ uso800 check perm.uso
# check StaffCannotReadSecret
0o0 嘘はっけん！ StaffCannotReadSecret は守られていません
  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4（有界の検査です）
```

```text
$ uso800 check perm.uso --plain
# check StaffCannotReadSecret
違反: StaffCannotReadSecret
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（有界の検査）
```

違いは、言い回しと区切りの記号です。遊び心ありは「・」、`--plain` は「, 」で区切ります。内容は変わりません。JSON と MCP は、いつも `--plain` と同じ、まじめな文言です。

遊び心ありでは、結果の行の先頭に顔が付きます。uso800 の `00` を目、`u` を舌に見立てたものです。

| 顔 | 意味 |
|---|---|
| `0u0` | 探しています |
| `0o0` | 嘘を見つけました |
| `-u0` | 嘘は見つかりませんでした。スコープの外は分からないので、片目は開けたままです |
| `-u-` | どんなに長いトレースでも、嘘は見つかりません |
| `-_-` | [空振り](glossary/03-checking.md#vacuous)です。何も確かめていません |

端末で動かすと、`0o0` の行の「はっけん！」までが赤くなります。色が要らないときは、環境変数 `NO_COLOR` に `1` を入れます。検査のあいだに出る `0u0 探しています…` は、終わると消えます。パイプやファイルに渡すと、色も「探しています」も付きません。

結果ごとの 1 行目を、並べて見ます。

| 結果 | 遊び心あり | `--plain` |
|---|---|---|
| 反例あり | `0o0 嘘はっけん！ P は守られていません` | `違反: P` |
| 反例なし | `-u0 嘘は見つかりませんでした（… のスコープで）` | `反例なし（スコープ: …）` |
| 例あり | `ほんとの例も見つけました` | `例あり` |
| 例なし | `その条件を満たす例は見つかりませんでした（… のスコープで）` | `例なし（スコープ: …）` |
| 行き止まりあり | `0o0 行き止まりはっけん！ 何もできない状態があります` | `デッドロック: state N で行き止まり` |
| 行き止まりなし | `-u0 行き止まりは見つかりませんでした（… のスコープで）` | `デッドロックなし（スコープ: …）` |
| 帰納的 | `帰納的です！（… のスコープで）` | `帰納的（スコープ: …）` |
| 帰納的でない | `帰納的ではありません（CTI はっけん）: P（段階）` | `帰納的でない: 段階` |
| 無界で成り立つ | `-u- どんなに長いトレースでも、嘘は見つかりません！（k = N で決着。…）` | `反例なし: どの長さのトレースでも成り立つ（k = N。…）` |
| 未対応 | `まだ対応していません:` | `未対応:` |
| 上限超過 | `大きすぎて調べきれません:` | `上限超過:` |
| 時間切れ | `時間切れです` | `タイムアウト` |
| 内部エラー | `内部エラーです（これは uso800 のバグです）:` | `内部エラー:` |

どの結果でも、先頭の行は `# check 名前` か `# run 名前` です。名前のないコマンドは `# run` だけになります。`check inductive` は `# check inductive 名前` です。

詳しくは [mcp-cli.md の 1.1 節](../spec/mcp-cli.md)を見てください。

### 5.3.2 インスタンスの表示

時相のない反例・例は、スコープの行、原子、関係、反例の説明の順に出ます。

```text
$ uso800 check perm.uso --plain
# check StaffCannotReadSecret
違反: StaffCannotReadSecret
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（有界の検査）

  原子:
    Perm   P0 P1 P2 P3
    Role   R0 R1 R2 R3
    Staff  S0 S1
    Admin  Admin
    Level  Public Internal Secret
    Doc    D0 D1 D2
  関係:
    grants    R0 -> P1, R0 -> P2, R0 -> P3, R1 -> P0, R2 -> P0, R2 -> P3, R3 -> P0, R3 -> P2
    parent    R2 -> R0
    roles     Admin -> R0, Admin -> R1, S0 -> R1, S1 -> R0
    level     D0 -> Secret, D1 -> Public, D2 -> Public
    readable  D0 -> P0

  s = S0、d = D0 のとき StaffCannotReadSecret が成り立ちません
  部分式の値:
    真  d.level = Secret
    偽  not canRead[s, d]
    真  canRead[s, d]
  （perm.uso:45  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]）
```

読み方を、上から順に示します。

- **見出し** `# check 名前`: 実行したコマンドです
- **スコープの行**: `bounds` の `scopes` と `steps`、`bits` を 1 行にしたものです。`unbounded steps`・`N seq`・`inst 名前` も、ここに並びます
- **（有界の検査）**: スコープの行の最後に付く印です。`complete: false` を表します
- **原子**: sig ごとに、原子のラベルを並べます。`Staff` と `Admin` のように、`abstract sig` の子は別の行です
- **関係**: フィールドごとに、組を `a -> b` の形で並べます。同じ名前のフィールドが複数の sig にあるときは、`Owner.name` と出ます。空なら `（空）` です
- **反例の説明**: `violation.witness` の値です。`s = S0、d = D0 のとき … が成り立ちません` と読みます
- **部分式の値**: 次の 5.3.3 を見てください
- **最後の括弧**: 破れた性質の、仕様の中の場所と、その行の中身です

`sig B in A` のある仕様では、`部分集合（in）:` の行が原子の下に付きます。列のフィールドは、`B0: [a, b, c]` の形で出ます。

### 5.3.3 部分式の値と、矛盾の原因の行

破れた性質が、連言・含意などの項に分けられるときは、「どの項がうそか」を表示します。遊び心ありでは、偽の項に `<-` の印が付きます。

```text
$ uso800 check perm.uso
...
  s = S0、d = D0 のとき StaffCannotReadSecret が成り立ちません
  どの項がうそ？
    真  d.level = Secret
    偽 <-  not canRead[s, d]
    真  canRead[s, d]
  （perm.uso:45  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]）
```

`--plain` では、見出しが「部分式の値:」になり、`<-` の印は付きません。項が 1 つしかないときは、性質そのものなので、この表示は出ません。

「反例なし」「例なし」のときは、結果の最後に、[矛盾の原因](glossary/03-checking.md#core)の行が付きます。

```text
$ uso800 check order.uso --cmd ShippedIsFinal --plain
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
  矛盾の原因(must): 遷移（action と stuttering）（order.uso:17）、assert ShippedIsFinal（order.uso:40）
```

`(must)` は、どの最小の矛盾にも入る制約です。ラベルは、次のとおりです。

| 制約 | 遊び心あり | `--plain` |
|---|---|---|
| `must` | `矛盾の原因` | `矛盾の原因(must)` |
| `may` | `ほかに関わりうるもの` | `矛盾の原因(may)` |

`core.minimal` が `false` のときは、「原因が多いので最小化していません」という注意の行が付きます。

[空振り](glossary/03-checking.md#vacuous)のときは、`警告 [E0331]`（遊び心ありは `-_- 空振り注意！`）の行が、原因の前に出ます。次の `vac.uso` は、`invariant` だけで矛盾している仕様です。

```uso
sig R {}
invariant Never { no R and some R }
assert Any { some R }
check Any for 3
```

```text
$ uso800 check vac.uso --plain
# check Any
反例なし（スコープ: R 3）
  警告 [E0331] 前提（invariant など）だけで矛盾しています。この check は空振りです（どんな表明も通ってしまいます）。
  矛盾の原因(must): invariant Never（vac.uso:2）
```

### 5.3.4 トレースの表示

トレースは、状態ごとに 1 ブロックで出ます。最初の状態は全体、次からは遷移の操作と差分です。

```text
$ uso800 check order.uso --cmd deadlock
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

| 表示 | 意味 |
|---|---|
| `state 0  status: O0=Unpaid` | 状態 0 の関係の値。2 項の関係は `a=b`、1 項は原子の並び |
| `static   items: O0=I0` | `var` でないフィールド（設定など）の値。どの状態でも同じなので、`state 0` の前に 1 度だけ出る。空のものは省き、8 組を超える関係は先頭だけに `…（全 N 組）` を付ける |
| `pay[o=O0]` | その状態に至った遷移の操作と、引数 |
| `status: O0 Unpaid → Paid` | 変わった関係。2 項は、先頭の原子ごとに「前 → 後」 |
| `-a->b +c->d` | 3 項以上の関係の差分。`-` が消えた組、`+` が増えた組 |
| `（何も起きない）` | stuttering の遷移 |
| `（値は変わりません）` | 操作はあったが、`var` の値が変わらなかった |

最後の状態には、印が付きます。遊び心ありは `←` の矢印、`--plain` は角括弧です。

| 場合 | 遊び心あり | `--plain` |
|---|---|---|
| 輪が最後の状態に戻る | `← ここから state N に戻り続けます` | `[state N に戻り続ける]` |
| 輪が途中の状態に戻る | `← このあと state N に戻って繰り返します` | `[このあと state N に戻る]` |
| 行き止まり（`loop_to` が `null`） | `← ここで行き止まり（どの操作も実行できません）` | `[行き止まり]` |
| 帰納性の CTI | `← ここで性質が破れます` | `[P が破れる]` |

`loop_to` と、この印が対応しています。次の反例では、状態 0 のあと、何も起きない遷移で状態 0 に戻り続けます。

```text
$ uso800 check order.uso --cmd EveryOrderShips
# check EveryOrderShips
0o0 嘘はっけん！ EveryOrderShips は守られていません
  スコープ: Status 4・Item 1・Order 2・6 steps（有界の検査です）

  static   items: O0=I0
  state 0  status: O0=Unpaid  ← ここから state 0 に戻り続けます
           refunded: （空）

  O0 は Shipped にならないまま、state 0 以降を繰り返します
  （order.uso:46  all o: Order | eventually o.status = Shipped）
```

`run` の例は、同じ形のトレースのあとに、`例の値: o = O0` の行が付きます。

### 5.3.5 そのほかの行

結果の表示には、次の行が付くことがあります。

| 行 | 出るとき |
|---|---|
| `（整数の注意）整数は 3 bits（-4〜3）で調べています。…` | 整数を使うコマンド（警告 `E0330`）。`--plain` は `注意: …` |
| `桁あふれ注意！ スコープの上限だと #Case は…`（`--plain` は `警告 [E0332] …`） | `#X` が整数の幅を超えうるコマンド（4.2.5）。直し方（`N bits`）が付く |
| `桁あふれ注意！ 整数は 4 bits で調べていて、…`（`--plain` は `警告 [E0333] …`。`--brief` の 1 行にも付く） | 「反例なし」が、整数の演算の桁あふれで反例を見落としているかもしれないコマンド（4.2.5）。反例が出る幅（`N bits`）が付く。幅を上げた確認が E0901 で動かせなかったときも、同じコードで「確かめられませんでした」と知らせる（Round 62） |
| `-_- 空振り注意！ [E0331] 前提（invariant など）だけで矛盾しています。…`（`--plain` は `警告 [E0331] …`。`--brief` の 1 行にも付く。Round 72） | 前提だけで矛盾していて、どんな表明も通る（空振り）。「反例なし」は、何も確かめていない（4.4）。原因（`must`）が付く |
| `警告 [E0204] 1:5  …` | 型検査の警告。標準エラーに、結果より先に出る（JSON では `diagnostics` の先頭） |
| `公平性を仮定しています（公平なトレースだけを調べました）: pay（弱い・引数の組ごと）` | `fair action` を仮定したコマンド。`--plain` は `公平性を仮定: …` |
| `inst「Two」の原子: o1=O0・o2=O1` | `inst` つきのコマンド（下の仕様）。`--plain` は `inst Two: o1=O0, o2=O1` |
| `注意: --unbounded を頼まれましたが、…有界で調べました。…` | `--unbounded` を頼んだのに、有界の検査になったコマンド（5.2.9） |
| `-_- 空振り注意！ 前提「…」が成り立つ…`（`--plain` は `警告 [E0353] …`） | 「反例なし」の `check` の前提が一度も成り立たない（5.2.9） |
| `最適化: 最小 atoms = 4（このスコープの中で最適と確かめました。ソルバー 5 回）` | `--minimize`・`--maximize` |
| `別の反例（2/3）`・`別の例（2/3）` | `--next` の 2 つ目以降 |
| `これで全部です（全 N 個）`（`--plain` は `全 N 件（これ以上ありません）`） | `--next` で、これ以上ないと確かめたとき |
| `証明書つき！ …`・`証明書: checked（…）` | `--certify`（5.2.10） |
| `集計: コマンド 4 個（check 3: …）` | `--all` の最後 |

`inst` の行は、次の `inst.uso` を `uso800 run inst.uso` で動かすと出ます。

```uso
sig Item {}
sig Order { items: set Item }
inst Two { Order = `o1 + `o2 }

run Named { some o: Order | some o.items } for 2 Item, inst Two
```

```text
$ uso800 run inst.uso
# run Named
ほんとの例も見つけました
  スコープ: Item 2・Order 2・inst Two（有界の検査です）
  inst「Two」の原子: o1=O0・o2=O1

  原子:
    Item   I0
    Order  O0 O1
  関係:
    items  O0 -> I0

  例の値: o = O0
```

整数を使う結果のスコープの行には、`3 bits` のようにビット幅も入ります。

次は、整数の反例の実際の出力です。仕様の `int.uso` は、口座の残高が負にならないという表明を、3 bits で調べます。

```uso
sig Acct { bal: Int }
assert Pos { all a: Acct | a.bal >= 0 }
check Pos for 2 Acct, 3 bits
```

```text
$ uso800 check int.uso
# check Pos
0o0 嘘はっけん！ Pos は守られていません
  スコープ: Acct 2・3 bits（有界の検査です）

  原子:
    Acct  A0
    Int   -1
  関係:
    bal  A0 -> -1

  a = A0 のとき Pos が成り立ちません
  （int.uso:2  assert Pos { all a: Acct | a.bal >= 0 }）
  （整数の注意）整数は 3 bits（-4〜3）で調べています。桁あふれするインスタンスは数えていません（桁あふれした式は、真でも偽でもない扱いです）。0 での除算・剰余も同じ扱いです。巻き戻したいときは `option overflow = wrap`
```

テストの表示は、1 件ごとに 1 行です。

```text
$ uso800 test perm.uso --plain
PASS  adminReadsEverything  is theorem  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4
      矛盾の原因(must): invariant AdminHasAll（perm.uso:35）、test adminReadsEverything（perm.uso:52）
PASS  cycleImpossible  is unsat  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4
      矛盾の原因(must): invariant NoRoleCycle（perm.uso:24）、test cycleImpossible（perm.uso:53）
テスト: 2 件中 2 件合格, 0 件不合格, 0 件スキップ
```

遊び心ありでは、`合格`・`不合格`・`おやすみ`（スキップ）と出ます。不合格のテストには、`（unsat・結果は sat）` のように、期待と実際が並びます。

### 5.3.6 仕様の誤りの表示

構文・型の誤りは、場所つきで出ます。該当の行の下に、`^` で位置が示されます。修正案があれば、`= 修正案:` の行が付きます。5.2.5 の `typo.uso` で見ます。

```text
$ uso800 check typo.uso
仕様が読めません（1 か所）
typo.uso:5:24: error[E0307]: 「rolse」というフィールドはありません。もしかして `roles`？
5 |   all u: User | some u.rolse
  |                        ^^^^^
  = 修正案: `roles` に直す

```

`--plain` では、1 行目が `エラー: 1 件` になります。`uso800 parse` が成功したときは、遊び心ありが `読めました！ 宣言 N 個・コマンド M 個`、`--plain` が `OK: 宣言 N, コマンド M` です。

未対応・上限超過・時間切れは、診断を `[番号] メッセージ` の形で並べます。次の `big.uso` は、原子の数の上限（4096）を超える仕様です。

```uso
sig N {}
check { some N } for 5000 N
```

```text
$ uso800 check big.uso --plain
# check
上限超過:
  [E0901] 原子の数が上限（4096）を超えます。スコープを小さくしてください
```

時間の上限に達したときは、どこまで調べようとしていたかも出ます。

```text
$ uso800 check order.uso --cmd 0 --timeout 0.00001 --plain
# check ShippedIsFinal
タイムアウト
  スコープ: Status 4, Item 2, Order 3, 10 steps（決着はついていません）
  [E0902] 時間の上限（0.00001 秒）に達したため、決着がつきませんでした（反例が見つかったとも、見つからないと確かめられたとも言えません。調べたスコープは結果の bounds のとおりです）
```

## 5.4 DOT（図）

`uso800 dot` は、結果 JSON から [DOT](glossary/08-tools.md#dot)（Graphviz の入力）を作ります。仕様や求解には触れません。JSON を読むだけです。

```sh
uso800 dot <result.json|-> [--index N] [--state N] [--theme FILE] [--project SIG[=ATOM]]... [--dark]
```

`-` を渡すと、標準入力から読みます。次のように、結果をつないで画像にできます。

```sh
uso800 check perm.uso --json | uso800 dot - | dot -Tsvg > perm.svg
```

| オプション | 意味 |
|---|---|
| `--index N` | 結果が配列、または `check --all --json` の `{ schema_version, summary, results }` のとき、何番目を図にするか（0 から。既定 0）。番号が結果の数の外なら、終了コード 2 |
| `--state N` | トレースの、どの状態を図にするか（0 から。既定 0） |
| `--theme FILE` | 図の見た目を決める JSON（5.4.2） |
| `--project SIG[=ATOM]` | ある sig の原子ごとに図を分ける射影（5.4.3）。複数指定できる |
| `--dark` | 暗い背景向けの色にする |

### 5.4.1 図の見方

時相のないインスタンスは、原子がノード、関係が矢印です。ノードのラベルは、原子のラベルと sig の名前です。enum の値は、楕円で名前だけを出します。

```sh
uso800 check perm.uso --json | uso800 dot - | head -12
```

```text
digraph uso800 {
  label="check StaffCannotReadSecret (violation)";
  labelloc=t;
  rankdir=LR;
  node [fontname="sans-serif", fontsize=12];
  edge [fontname="sans-serif", fontsize=10];
  "Perm$0" [label="P0\nPerm", shape=box, style="rounded,filled", fillcolor="#cfe2ff"];
  "Perm$1" [label="P1\nPerm", shape=box, style="rounded,filled", fillcolor="#cfe2ff"];
  "Perm$2" [label="P2\nPerm", shape=box, style="rounded,filled", fillcolor="#cfe2ff"];
  "Perm$3" [label="P3\nPerm", shape=box, style="rounded,filled", fillcolor="#cfe2ff"];
  "Role$0" [label="R0\nRole", shape=box, style="rounded,filled", fillcolor="#d1f0d6"];
  "Role$1" [label="R1\nRole", shape=box, style="rounded,filled", fillcolor="#d1f0d6"];
```

トレースは、`--state N` の状態の原子と関係を描きます。前の状態から変わった関係は、赤の太線になります。

```sh
uso800 check order.uso --cmd deadlock --json > dl.json
uso800 dot dl.json --state 2
```

```text
digraph uso800 {
  label="check deadlock (deadlock)  state 2/2  after ship";
  labelloc=t;
  rankdir=LR;
  node [fontname="sans-serif", fontsize=12];
  edge [fontname="sans-serif", fontsize=10];
  "Status$Unpaid" [label="Unpaid", shape=ellipse, style=filled, fillcolor="#cfe2ff", fontsize=10];
  "Status$Paid" [label="Paid", shape=ellipse, style=filled, fillcolor="#cfe2ff", fontsize=10];
  "Status$Shipped" [label="Shipped", shape=ellipse, style=filled, fillcolor="#cfe2ff", fontsize=10];
  "Status$Cancelled" [label="Cancelled", shape=ellipse, style=filled, fillcolor="#cfe2ff", fontsize=10];
  "Item$0" [label="I0\nItem", shape=box, style="rounded,filled", fillcolor="#d1f0d6"];
  "Order$0" [label="O0\nOrder", shape=box, style="rounded,filled", fillcolor="#ffe5b4"];
  "Order$0" -> "Item$0" [label="items"];
  "Order$0" -> "Status$Shipped" [label="status", color="#d62728", fontcolor="#d62728", penwidth=2.5];
}
```

見出しの `state 2/2  after ship` は、最後の状態で、`ship` の遷移のあとという意味です。`status` の矢印が赤いのは、この遷移で変わったからです。

3 項以上の関係は、ひし形のノードから各原子へ、位置の番号つきの矢印を引きます。列（`seq`）は、持ち主から要素への `items[0]` のような矢印です。

DOT を作れるのは、結果 JSON に `instance` か `trace` があるときだけです。ほかのときは、次のメッセージを出して終了コード 2 になります。

```text
uso800 dot: 図にできるインスタンスがありません（status: ok。反例・例が見つかった結果を指定してください）
```

### 5.4.2 --theme（図の見た目）

`--theme FILE` は、図の見た目だけを決める JSON を読みます。仕様にも結果 JSON にも書かない、別のファイルです。ブラウザの「図の設定」と、同じ JSON が使えます。

```json
{
  "version": 1,
  "sigs":   { "Order": { "color": "c2", "shape": "hexagon", "name": "注文" } },
  "fields": { "Order.status": { "as": "attr", "name": "状態" } }
}
```

sig の設定は、`sigs.<Sig>` に書きます。

| キー | 値 | 意味 |
|---|---|---|
| `sigs.<Sig>.color` | `c0`〜`c7`（パレット）か `#rrggbb` | 原子の塗りの色 |
| `sigs.<Sig>.shape` | `box`・`rect`・`ellipse`・`hexagon` | 原子の形 |
| `sigs.<Sig>.name` | 文字列 | 図に出す sig の名前（原子のラベルは変わらない） |
| `sigs.<Sig>.label` | `full`・`short` | 原子の文字を、ラベル + sig 名にするか、ラベルだけにするか |
| `sigs.<Sig>.hide` | 真偽 | その sig の原子と、つながる辺を図から外す |

フィールドの設定は、`fields.<name>` か `fields.<Owner.name>` に書きます。`Owner.name` の指定が、`name` だけの指定より優先されます。

| キー | 値 | 意味 |
|---|---|---|
| `fields.<name>.as` | `edge`・`attr` | 辺で見せるか、持ち主の原子の中の属性の行で見せるか |
| `fields.<name>.color` | 色 | 辺の色 |
| `fields.<name>.style` | `solid`・`dashed`・`dotted` | 線の種類 |
| `fields.<name>.name` | 文字列 | 辺や属性の名前 |
| `fields.<name>.hide` | 真偽 | 隠すか |

全体の既定値は、`defaults.label`（`sigs.<Sig>.label` と同じ値）と `defaults.field`（`fields.<name>` と同じキー）に書きます。

上のテーマを当てると、`Order` の原子は六角形の「注文」になり、`status` は原子の中の属性の行になります。`--dark` と一緒に使った実際の出力です。

`theme.json` は、上の JSON を保存したファイルです。

```sh
uso800 dot dl.json --state 2 --theme theme.json --dark | head -20
```

```text
digraph uso800 {
  label="check deadlock (deadlock)  state 2/2  after ship";
  labelloc=t;
  bgcolor="#14161a";
  fontcolor="#e6e7ea";
  rankdir=LR;
  node [fontname="sans-serif", fontsize=12, color="#a0a7b3", fontcolor="#e6e7ea"];
  edge [fontname="sans-serif", fontsize=10, color="#a0a7b3", fontcolor="#a0a7b3"];
  "Status$Unpaid" [label="Unpaid", shape=ellipse, style=filled, fillcolor="#2c4478", fontsize=10, fontcolor="#e6e7ea"];
  "Status$Paid" [label="Paid", shape=ellipse, style=filled, fillcolor="#2c4478", fontsize=10, fontcolor="#e6e7ea"];
  "Status$Shipped" [label="Shipped", shape=ellipse, style=filled, fillcolor="#2c4478", fontsize=10, fontcolor="#e6e7ea"];
  "Status$Cancelled" [label="Cancelled", shape=ellipse, style=filled, fillcolor="#2c4478", fontsize=10, fontcolor="#e6e7ea"];
  "Item$0" [label="I0\nItem", shape=box, style="rounded,filled", fillcolor="#28553a", fontcolor="#e6e7ea"];
  "Order$0" [label="O0\n注文\n状態: Shipped", shape=hexagon, style=filled, fillcolor="#6a4a1a", fontcolor="#e6e7ea"];
  "Order$0" -> "Item$0" [label="items"];
}
```

テーマの誤り（色の形・選べる値の外・型）は、エラーです。場所つきで出て、終了コードは 2 です。知らないキーは警告になり、綴り間違いに気づけます。警告でも、テーマは適用されます。次は、`sigs.Order.color` に `"red"` と書いた `bad.json` の例です。

```text
uso800 dot: テーマ bad.json に誤りがあります:
  sigs.Order.color: 色は "#rrggbb" か "c0"〜"c7" で書きます（"red"）
```

`--dark` は、暗い背景（`bgcolor`）、暗いパレット、明るい文字の色にします。`--theme`・`--project`・`--dark` を付けないときの出力は変わりません。

### 5.4.3 --project（射影）

`--project SIG` は、その sig の原子ごとに、図を 1 つずつ分けます。それぞれの図には、その原子を含む組だけを残し、組からその原子の位置を取り除いて描きます。たとえば `Doc` で射影すると、`D0` の図では、`level` の組 `D0 -> Secret` が `Secret` だけになって描かれます。Alloy にも同じ機能があります。

`--project SIG=ATOM` は、1 つの原子だけです。原子はラベルか `id` で指します。

```sh
uso800 check perm.uso --json > perm.json
uso800 dot perm.json --project Doc=D0 | head -4
```

```text
digraph uso800 {
  label="check StaffCannotReadSecret (violation)  [Doc = D0]";
  labelloc=t;
  rankdir=LR;
```

見出しに `[Doc = D0]` が付きます。射影した sig の原子は、図に出ません。`Doc` を含まない関係（`grants`・`parent`・`roles`）は、そのまま残ります。

`--project` を複数付けると、順に当てて、射影した sig の原子の組み合わせごとに図ができます。sig や原子がないときは、選べる名前を出して終了コード 2 です。

```text
uso800 dot: --project Role=R9: その原子がありません（Role の原子: R0, R1, R2, R3）
```

トレースでは、いまの状態の関係に射影を当てます。変化の強調も同じ射影をかけます。

詳しくは [web.md の 6〜7 章](../spec/web.md)を見てください。ブラウザの図は、[9 章](09-web.md)で説明します。

## 5.5 終了コード

`uso800` の終了コードは、結果の種類で決まります。スクリプトや CI は、この番号で分岐できます。

```mermaid
flowchart LR
  A["ok / sat / 一致"] --> C0["0"]
  B["violation / unsat / deadlock / ずれあり"] --> C1["1"]
  E["仕様のエラー / unsupported"] --> C2["2"]
  F["timeout / resource_limit"] --> C3["3"]
  G["使い方の誤り"] --> C64["64"]
  H["internal_error"] --> C70["70"]
```

### 5.5.1 check・run

`check` と `run` は、結果の `status` ごとに、次の終了コードを返します。

| 終了コード | `status` | 意味 |
|---|---|---|
| 0 | `ok`・`sat` | 反例がなかった。例があった |
| 1 | `violation`・`unsat`・`deadlock` | 反例があった。例がなかった。行き止まりがあった |
| 2 | `unsupported`、仕様の誤り | まだ対応していない機能を使っている。構文・型の誤り |
| 3 | `timeout`・`resource_limit` | 時間やメモリの上限 |
| 64 | （結果なし） | 使い方の誤り（知らないオプション、読めないファイル、コマンドの選び間違いなど） |
| 70 | `internal_error` | uso800 自身の誤り。`--certify` の `failed` もここ |

複数のコマンドを実行したときは、いちばん大きい値を返します。`check` を 1 つも持たないファイルでは、`check コマンドがありません` と出て、終了コード 0 です。

`run` は、例が見つかれば 0、見つからなければ 1 です。CI で「反例がないこと」を確かめるなら、`uso800 check` の終了コード 0 を使います。

### 5.5.2 test

`uso800 test` は、テストごとの結果の、最大の値を返します。

| 終了コード | 意味 |
|---|---|
| 0 | すべて合格（`skipped` のテストは、その `status` に対応する終了コードで数える） |
| 1 | 不合格のテストがある |
| 2 | 仕様の誤り。`skipped` で `unsupported` のテストがある |
| 3 | `skipped` で、時間・メモリの上限に達したテストがある |
| 64 | 使い方の誤り |

`uso800 test --against REF.uso` は、参照の仕様と比べた結果で決まります。

| 終了コード | 意味 |
|---|---|
| 0 | すべてのテストで、仕様と参照の結果が一致（`agree`） |
| 1 | 食い違い（`disagree`）がある |
| 2 | 仕様か参照の誤り。参照で実行できないテスト（`unresolved`）がある |
| 3 | 決着しなかったテスト（`inconclusive`）がある |
| 64 | 使い方の誤り（`--mutants` が 1〜200 の外など） |

### 5.5.3 そのほかのコマンド

ほかのコマンドも、同じ番号の考え方です。「見つかった」と「見つからなかった」が 0 と 1 のどちらになるかは、コマンドごとに違います。

| コマンド | 0 | 1 | 2 | 3 | 64 | 70 |
|---|---|---|---|---|---|---|
| `parse` | 誤りなし（警告だけでもよい） | なし | 構文・型の誤り | なし | 使い方の誤り | なし |
| `eval` | 評価できた | 評価するインスタンスがない | 仕様や式の誤り | なし | 使い方の誤り | なし |
| `dot` | 図ができた | なし | JSON が読めない・図にできない・テーマや射影の誤り | なし | 使い方の誤り、入力を読めない | なし |
| `trace` | `conforms` | `diverges` | `invalid_log`・`unsupported` | 上限 | 使い方 | 内部 |
| `testgen` | `ok` | `unsat` | `unsupported`・仕様の誤り | 上限 | 使い方 | 内部 |
| `simulate` | `no_violation_found` | `violation`・`unsat` | `unsupported` | 上限 | 使い方 | 内部 |
| `enabled` | 出せた | `log_diverges` | `unsupported`・仕様の誤り | 上限 | 使い方 | 内部 |
| `itf` | 変換できた | なし | ログ・ITF・写像ファイルの誤り | なし | 使い方の誤り | JSON にできなかった |
| `lean` | 書き出せた | なし | 書き出せない箇所がある、仕様の誤り | なし | 使い方の誤り | なし |
| `req check` | エラーなし（注意はあってよい） | 対応のエラー（E1002〜E1005） | 仕様の誤り、E1001 | なし | 使い方の誤り | なし |
| `diff` | 承認が要る変更なし | 承認が要る変更あり | どちらかの仕様の誤り | なし | 使い方の誤り | なし |
| `hook` | 常に（問題を見つけても、失敗しても） | なし | なし | なし | なし | なし |
| `mcp` | 正常に終了 | なし | なし | なし | 起動できない | なし |

表の「上限」は `timeout` と `resource_limit`、「使い方」は使い方の誤り、「内部」は `internal_error` です。引数なしの `uso800`、知らないコマンド名は、使い方を標準エラーに出して 64 です。`--help`・`-h`・`help`、`uso800 コマンド --help` は、使い方を標準出力に出して 0 です。`--version` も 0 です。

標準出力が先に閉じられたとき（`uso800 … | head` など）は、静かに終わって 141 を返します。シェルの SIGPIPE と同じ値です。

詳しくは [mcp-cli.md の 1 章](../spec/mcp-cli.md)を見てください。コマンドごとのオプションは[6 章](06-commands.md)にあります。

## 5.6 診断の番号の一覧

診断の番号は、`E` と 4 桁の数字です。警告にも `E` が付きます。エラーか警告かは、`severity` で分かれます。

百の位が、[診断の帯](glossary/05-internals.md#parse)です。帯は、どの段で見つかったかを表します。

| 帯 | 段 | 中身 |
|---|---|---|
| `E00xx` | 入力・引数 | MCP の入力の読み込み、探索の操作の断り |
| `E01xx` | 字句解析 | 文字・文字列・コメント・整数リテラル |
| `E02xx` | 構文解析 | 構文の誤りと、書き方の警告 |
| `E03xx` | 型検査と、結果の組み立て | 型・名前・スコープの誤り、`example`・`inst`・目的・参照のテスト、警告 |
| `E04xx` | フレーム・状態遷移・時相 | 操作の書き方、`check inductive`、過去の演算子、公平性、操作の発生、設計の詳細化 |
| `E05xx` | Alloy から来た人向け | Alloy の書き方の案内 |
| `E06xx` | Lean への書き出し | 書き出せない形、書き出さなかったことの警告 |
| `E07xx` | 実装のログ・ITF | `uso800 trace`・`itf` の入力の誤り |
| `E08xx` | モジュール | `open`・`module` の誤り |
| `E09xx` | uso800 自身の問題 | 内部の誤り、上限超え、時間切れ |
| `E10xx` | 要件の突き合わせ | `uso800 req check`・MCP の `req_check` が見つける、要件ファイルと仕様のずれ |
| `E11xx` | 実装の検証用コードの書き出し | `uso800 export kani`・`export ts` が書き出せない形、書き出さなかったことの警告 |
| `E12xx` | 形式化の手助け | `uso800 formalize`・MCP の `formalize_*` の、候補・下書き・資料の問題 |

帯の百の位は決まっています。帯の中の個々の番号は、あとから増えたり付け直されたりしました。たとえば、モジュールの診断は `E0601`〜`E0609` でしたが、Lean の帯とぶつかるので `E0801`〜`E0809` に付け直しました。番号を機械的に扱うときは、帯ではなく、一覧の番号そのものを使ってください。

以下の表で、「種別」の「エ」はエラー、「警」は警告、「ヒ」はヒント（`info`）です。「段」は、診断を出す場所です。

### 5.6.1 E00xx 入力・引数

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0001` | エ | `path` で渡したファイルを読めない | MCP の入力の読み込み |
| `E0002` | エ | `source` と `path` の指定が不正（両方ある、どちらもない） | MCP の入力の読み込み |
| `E0003` | エ | ソースが大きすぎる（16 MB を超える） | MCP の入力の読み込み |
| `E0010` | エ | 時相のない仕様に、`fork`・`new init`・`new trace` を指定した（`new config` は使える） | 探索の操作の引数 |
| `E0011` | エ | `fork` の K が、元のインスタンスの状態の番号の外 | 探索の操作の引数 |
| `E0012` | エ | 探索の操作に対応しないコマンド（`check deadlock`・`check inductive`・`unbounded steps`・`example`・`test`） | 探索の操作の引数 |
| `E0013` | エ | 探索の元にするインスタンス（`--anchor` の番号。既定は 1）がない。番号が大きすぎる、反例・例がない | 探索の操作の引数 |

CLI は、`E0003` に相当するソースの上限超えを、番号なしの「大きすぎます」というメッセージで出します。`E0010`〜`E0013` は、CLI では `uso800 check: [E0010] …` と出て、終了コード 64 です。MCP では、`errors[].message` の先頭に `[E0010]` が付き、メッセージは MCP の引数の名前（`op: "new_init"` など）で書かれます。

### 5.6.2 E01xx 字句解析

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0101` | エ | 使えない文字。`≠` など ASCII 以外の記号は、置き換える修正案つき。文字列の中の使えないエスケープも | 字句解析 |
| `E0102` | エ | 文字列が閉じていない | 字句解析 |
| `E0103` | エ | ブロックコメント `/*` が閉じていない | 字句解析 |
| `E0104` | エ | 整数リテラルが大きすぎる（i64 で表せる数を超える） | 字句解析 |
| `E0105` | エ | バッククォートの後ろに名前がない（`` `O0 `` の形が必要） | 字句解析 |

### 5.6.3 E02xx 構文解析

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0201` | エ | 予期しないトークン。`expected`（必要なもの）と `found`（あったもの）が付く | 構文解析 |
| `E0202` | エ | 矢印の多重度（`A one -> lone B`）を、フィールドの型の宣言の外で使った | 構文解析 |
| `E0203` | 警 | `and` と `or` を、括弧なしで混ぜている | 構文解析 |
| `E0204` | 警 | sig・enum の名前が、大文字で始まっていない | 構文解析 |
| `E0205` | エ | 予約語を名前に使った | 構文解析 |

### 5.6.4 E03xx 型検査・結果の組み立て

型・名前の誤り（`E0301`〜`E0317`）は、型検査で見つかります。`uso800 parse` も、構文解析のあとで型検査をします。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0301` | エ | 真偽値・整数・集合（関係）の取り違え（`some (a and b)`、`not A` など） | 型検査 |
| `E0302` | エ | `x.f` の左辺が 1 項の集合でない。`>>`（関係の結合）に直す修正案つき | 型検査 |
| `E0303` | エ | 知らない名前。近い名前があれば「もしかして」の修正案つき | 型検査 |
| `E0304` | エ | 項数が合わない（演算子の両辺、量化子の定義域が 1 項でない、`>>` の結果が 0 項など） | 型検査 |
| `E0305` | エ | 呼び出しの引数の数が合わない | 型検査 |
| `E0306` | エ | 名前の重複（sig・enum の値・述語・関数・操作・表明・フィールド・引数）。組み込みの整数演算の名前も使えない。重複で断った宣言を、再帰（E0308）として重ねては出さない | 型検査 |
| `E0307` | エ | `x.f` の `f` がフィールドでない、またはその型にそのフィールドがない（`f` が引数のない `fun` なら、`x >> f` の修正案がつく） | 型検査 |
| `E0308` | エ | 述語・関数・マクロの再帰（直接も間接も） | 型検査 |
| `E0309` | 警 | 知らない `option`（名前か値）。無視される | 型検査 |
| `E0310` | エ | スコープの指定が宣言と食い違う（enum の数、`one sig` に 2 以上、`seq` に `exactly` など） | 型検査 |
| `E0311` | エ | 継承の誤り（循環、enum を継承、自分自身を継承、部分集合 sig に `abstract`） | 型検査 |
| `E0312` | エ | 裸のフィールド名が複数の sig にあり、決められない（`x.f` の形なら型で決まる） | 型検査 |
| `E0313` | エ | `var` でないフィールドに `'` を付けた | 型検査 |
| `E0314` | エ | `example`・`inst` の値が、原子の式（`` `A0 ``・`+`・`->`・`one sig` の名前）でない | 型検査 |
| `E0315` | エ | 述語・関数・マクロでないものを `name[...]` と呼んだ | 型検査 |
| `E0316` | エ | `example` の代入どうしが矛盾している（別の階層の sig に入る、型に合わない、enum への代入、同じ名前に 2 回代入） | 型検査 |
| `E0317` | エ | `example` の原子がどの sig に入るか決められない、または本体の原子が代入にない | 型検査 |
| `E0318` | 警 | 述語・関数の名前が、どれかの sig のフィールドの名前と同じ（`.f` がどちらか読み違えやすい） | 型検査 |
| `E0319` | 警 | `disj` が変数 1 つだけの宣言に付いていて、何も効かない（`all disj a: A, b: A` の `a` だけ。`a = b` の組が残る。`all disj a, b: A` と書く） | 型検査 |
| `E0320` | 警 | `&`・`in`・`not in`・`=`・`!=` の両辺の型が、どれかの列で交わらず、式がいつも空・いつも偽（真）になる（`c & (A + B)` の `c` が Cell、`A`・`B` が別の enum の値のとき。判定は変えない。Round 71） | 型検査 |

結果の組み立てで出る警告（`E0330`・`E0331`・`E0332`・`E0333`・`E0353`）と、列・テストの診断が続きます。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0330` | 警 | 整数を使うコマンド。ビット幅と表せる数、[桁あふれ](glossary/03-checking.md#bits)したインスタンスは数えないことを知らせる | 結果の組み立て |
| `E0331` | 警 | 前提（`invariant` など）だけで矛盾していて、`check`・`run`・テストが[空振り](glossary/03-checking.md#vacuous)になっている | 結果の組み立て |
| `E0332` | 警 | スコープの上限の数だと、`#X`（`X` は sig・`+`・`&`・`-` だけの式）が整数の幅の最大値を超えて桁あふれしうる。`#X` を使う式が真でも偽でもなくなり、`#X >= 3` などが黙って成り立たなくなる。メッセージに `N bits` で幅を上げる直し方が付く（意味は変えない。4.2.5） | 結果の組み立て |
| `E0333` | 警 | 「反例なし」の `check` が、整数の演算（`plus`・`minus`・`mul`・`sum`）や、幅に入らない整数のリテラルの桁あふれを数えないせいで、反例を見落としているかもしれない（幅を 1 つずつ上げて解き直すと、`bits` の 2 つ先までに反例が出る）。メッセージに、反例が出る最小の幅（`N bits`）が付く。幅を上げた回路が E0901 で動かせないときは、確かめようとした幅と原子の数を書いて「確かめられませんでした」と知らせる（Round 62）（意味は変えない。4.2.5。`--no-overflow-check` で確認を止められる。`--no-vacuity` では止まらない） | 結果の組み立て |
| `E0353` | 警 | 「反例なし」の `check` の表明が `P implies Q` の形で、前提 `P` が同じスコープで一度も成り立たない（`implies` が常に真なので、何も調べていない。`--no-vacuity` で確認を止められる） | 結果の組み立て |
| `E0354` | 警 | 前提 `P` は成り立つが、前提に出てくる sig が空のときだけ（その sig に原子があると偽）。原子のある実行では、何も調べていない。`vacuity.only_when_empty` に sig の名前。`--no-vacuity` で止められる | 結果の組み立て |
| `E0355` | 警 | `check deadlock` の行き止まりが、sig が空（原子が 0 個。スコープは 1 以上）のインスタンスだった。sig は 0 個でもよいので、操作が原子を要る仕様では、空のインスタンスが行き止まりに見える。`invariant { some X }` を足すと、原子のある行き止まりだけを探す | 結果の組み立て |
| `E0340` | エ | 列（`seq`）の使い方の誤り（書けない場所、引数の形が合わない、高階の量化に `seq`） | 型検査 |
| `E0341` | エ | `N seq` の N が、整数のビット幅で表せる添字の数を超える | 型検査 |
| `E0350` | 警 | `test suite for P` の中のテストに、述語 P が出てこない | 型検査 |
| `E0351` | 警 | どの `run`・`check`・テスト・事実からも使われていない述語 | 型検査 |
| `E0352` | 警 | `assert P is … Q` で、P（か Q）だけでも成り立つインスタンスがなく、空振り | 結果の組み立て |

`inst`（部分インスタンス）と、最小の反例、参照の仕様に対するテストの診断です。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0360` | エ | `inst` の書き方の誤り（同じ対象への `=`・`in`・`ni` の重複、`one sig`・enum への境界）。`--inst-from` の JSON の形の誤りもこの番号 | 型検査・引数 |
| `E0361` | エ | `inst` が、コマンドのスコープの数と食い違う | 型検査 |
| `E0377` | 警 | `--inst-from` の部分インスタンスが、そのコマンドのスコープと合わないので、付けなかった | 型検査 |
| `E0362` | エ | `inst` の中の矛盾（重ならない sig に同じ原子、下界が上界の外など） | 型検査 |
| `E0363` | エ | `inst` で固定できない関係（`var` な sig、持ち主・型に `var` を含むフィールド、列のフィールド） | 型検査 |
| `E0364` | エ | `inst` と組み合わせられないコマンド（`check inductive`・`unbounded steps`） | 型検査 |
| `E0365` | エ | `minimize`・`maximize` を付けられないコマンド（`check deadlock` など） | 型検査・引数 |
| `E0366` | エ | 目的の式が、整数でも集合でも `atoms` でもない（真偽値など） | 型検査 |
| `E0367` | エ | 目的の式に、時相の演算子・`'`・操作の発生がある | 型検査 |
| `E0368` | 警 | 目的の値が、桁あふれ・0 での除算でどのインスタンスでも定まらず、最小化しなかった | 結果の組み立て |
| `E0369` | エ | 最小化と組み合わせられない指定（CLI の `--certify` と `--minimize`・`--maximize`、MCP の `minimize` と `maximize` の同時指定。CLI で `--minimize` と `--maximize` を両方書くと、番号なしの使い方の誤りで 64） | CLI・MCP の引数 |
| `E0370` | エ | テストが使う名前が、参照の仕様にない。そのテストは参照で実行できない | `--against` |
| `E0371` | エ・警 | 名前はあるが、参照の宣言と合わない使い方（エラー）。引数の型の書き方だけが違うときは警告 | `--against` |
| `E0372` | エ | 参照の仕様自身に、構文・型の誤りがある（参照の診断が続く） | `--against` |
| `E0373` | 警 | 仕様にテストが 1 つもない。参照と比べるものがない | `--against` |
| `E0374` | 警 | 参照の仕様で合格するテストがなく、変異を殺せない | `--against` |
| `E0375` | 警 | 参照の仕様から、型検査を通る変異を作れない | `--against` |
| `E0376` | エ | `--mutants` の個数が、1〜200 の外 | CLI・MCP の引数 |
| `E0380` | エ | `--cover`・`--weight` の操作の名前が仕様にない（操作のない仕様に付けたときも） | CLI・MCP の引数 |
| `E0381` | 警 | `--cover` で指定した操作を含むトレースを作れなかった | `testgen`・`simulate` |

`E0390` は、まだ対応していない機能です。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0390` | エ | まだ対応していない機能。高階の量化（`all x: set A`）、部分集合 sig のある仕様の `example`、`unbounded steps` を使えない形の性質、強い公平性の対象が 4 個を超える仕様など。`status` は `unsupported` | 型検査、求解の準備 |

### 5.6.5 E04xx フレーム・時相

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0410` | 警 | 操作の中で `f'` が一部しか決まっていない。`f` の自動のフレームが効かない | 型検査 |
| `E0411` | 警 | 操作の中で `x.f'` が条件の枝（`implies`・`else`・`or`）の一部にしか書かれていない。ほかの枝では `f` の `x` の行が自由に変わる。ほかの枝にも `x.f' = x.f` と書く | 型検査 |
| `E0420` | エ | `check inductive` の表明が、`always P` の形でない。P に `'`・時相の演算子・操作の発生が入っている | 型検査 |
| `E0421` | エ | 過去の演算子（`before` `once` `historically` `since` `triggered`）の入れ子が、3 段を超える | 型検査 |
| `E0422` | エ | `fair action` にできない操作（本体に時相・過去の演算子がある、引数が `one` でないのに引数の組ごと） | 型検査 |
| `E0423` | 警 | 公平な操作があるのに、`unbounded steps`（安全性）では公平性を使わない | 結果の組み立て |
| `E0424` | 警 | 引数の組ごとの `fair action` に整数の引数があり、組が 8 個以上ある（組ごとに公平性の条件が付き、検査が重くなる。`fair any action` なら 1 つ） | 結果の組み立て |
| `E0430` | エ | 操作の発生 `a[args]` を、操作の本体（呼んだ述語・関数の中も）に書いた | 型検査 |
| `E0440` | エ | 詳細化の宣言の誤り（`refines` が 2 つ、抽象の仕様に構文・型の誤り、別名がぶつかる、抽象が `refines` を持つ） | 詳細化の展開 |
| `E0441` | エ | `map` の誤り（抽象の `var` フィールドに `map` がない、重複、対象がない、具象に同じ名前の sig がない） | 詳細化の展開 |
| `E0442` | エ | 具象の操作の対応の誤り（`simulates`・`stutters` の抜け、抽象の操作がない、引数の数、別名の違い） | 詳細化の展開 |
| `E0443` | エ | `check refinement` に付けられない指定（`unbounded steps`・`minimize`・`maximize`・`check inductive`） | 詳細化の展開 |
| `E0444` | エ | 詳細化で、まだ扱えない形（抽象の `var sig`、矢印型・`seq` のフィールドの `map`、抽象の不変条件の操作の発生など） | 詳細化の展開 |
| `E0445` | 警 | どの具象の操作にも `simulates` されない抽象の操作がある | 詳細化の展開 |

[公平性](glossary/04-temporal.md#fairness)と[操作の発生](glossary/04-temporal.md#occurrence)の意味は、4 章にあります。

### 5.6.6 E05xx Alloy から来た人向け

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0501` | エ | `fact` は使えない。最初の状態だけなら `init`、すべての状態なら `invariant` に直す修正案つき | 構文解析 |

### 5.6.7 E06xx Lean への書き出し

`uso800 lean`（MCP の `lean_export`）が出す診断です。[書き出し](glossary/06-proof.md#export)の意味は、8 章にあります。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0601` | エ | 整数まわりで、まだ書き出せない形 | Lean の書き出し |
| `E0602` | なし | 欠番。文字列を使う仕様も、書き出せるようになった | なし |
| `E0603` | エ | そのほか、まだ書き出せない式・宣言（時刻のない場所で `var` を読んでいる、設計の詳細化 `refines` を使う仕様、など） | Lean の書き出し |
| `E0610` | 警 | 前提だけで矛盾していて、空振りの検査がある。定理の前提が矛盾しているかもしれない | Lean の書き出し |
| `E0611` | 警 | 時相の反例・例を書き出せない（有限の道、集合を引数に取る操作がある）。その表明は定理にしない | Lean の書き出し |
| `E0612` | 警 | 過去の演算子を使う仕様の時相の反例・例は、Lean で再検査しない。仕様と定理の文は書き出す | Lean の書き出し |
| `E0613` | エ | 引数の組ごとの公平性で、引数が原子でも整数でもない。`fair any` にすれば書き出せる | Lean の書き出し |
| `E0614` | 警 | `inst` つきのコマンド・テストは、Lean に書き出さなかった | 書き出しの前処理 |
| `E0615` | エ | 操作の発生 `a[args]` を使う仕様は、書き出せない | Lean の書き出し |

### 5.6.8 E07xx 実装のログ・ITF

`uso800 trace` が読む、実装のログの誤りです。意味は[7 章](07-conformance.md)にあります。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0701` | エ | ログの JSON の形が違う（オブジェクトでない、キーが足りない・知らない、値の型が違う） | ログの読み込み |
| `E0702` | エ | 仕様にない名前（sig・フィールド・操作・引数）、または書く場所が違う（`static` に `sig:名前` を書いた、など） | ログの読み込み |
| `E0703` | エ | 原子の宣言の矛盾（別の階層の sig に入っている、宣言されていない、名前がぶつかる） | ログの読み込み |
| `E0704` | エ | 組の長さや、値の種類（整数・文字列）が合わない。整数がビット幅の外 | ログの読み込み |
| `E0705` | エ | `actions` の長さや形が合わない | ログの読み込み |
| `E0706` | エ | ログが大きすぎる（状態が 5000 個、原子の数、出来事の数の上限） | ログの読み込み |
| `E0707` | エ | 並行のログで、出来事の前後関係が誤り（知らない出来事、自分自身、循環） | 並行のログの読み込み |

ITF（Quint・Apalache のトレース）を読む `uso800 trace --itf` と `uso800 itf` の診断です。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0720` | エ | ITF の形の誤り（JSON の型、キー、`vars` と状態の食い違い）。並行のログは ITF にできない | ITF の読み込み |
| `E0721` | エ | 写像ファイルの誤り、または ITF の変数に対応する仕様のフィールドがない | ITF の読み込み |
| `E0722` | エ | 写せない値の形（集合の集合、真偽値、項数が合わない値など） | ITF の読み込み |
| `E0723` | エ | 整数がビット幅で表せる数に入らない。写像ファイルの `bits` を増やす | ITF の読み込み |
| `E0724` | エ | 原子の sig を決められない。写像ファイルの `sigs` に書く | ITF の読み込み |
| `E0725` | エ | `var` でないフィールドの値が、状態によって違う | ITF の読み込み |
| `E0726` | 警 | 無視したことの知らせ（`loop`、仕様にない操作の名前） | ITF の読み込み |

### 5.6.9 E08xx モジュール

`open` と `module` の誤りです。モジュールの書き方は[3 章](03-language.md)にあります。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0801` | エ | モジュールのファイルが見つからない・読めない。標準ライブラリにない `util/…` も | モジュールの読み込み |
| `E0802` | エ | `open` が循環している（自分自身を開くのも） | モジュールの読み込み |
| `E0803` | エ | 別名がぶつかっている（同じ別名で別のモジュールを開いた） | モジュールの読み込み |
| `E0804` | エ | 別名の誤り（`x/f` の `x` という別名がない、モジュールに `f` がない） | モジュールの読み込み |
| `E0805` | エ | `private` の宣言を、モジュールの外から使った | モジュールの読み込み |
| `E0806` | エ | モジュールの引数の数・種類が合わない（引数は sig か enum の名前） | モジュールの読み込み |
| `E0807` | エ | `module` の置き方が不正（先頭の 1 つだけ。引数つきのモジュールはそのままでは解けない） | モジュールの読み込み |
| `E0808` | エ | この環境では開けない（ブラウザは 1 ファイルの仕様だけを扱う） | モジュールの読み込み |
| `E0809` | エ | 名前が複数の開いたモジュールにあり、決められない | モジュールの読み込み |
| `E0810` | エ | `open` のパスに、`..`・絶対パス・`\`・拡張子など書けない形がある | 字句解析 |

### 5.6.10 E09xx uso800 自身の問題

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E0900` | エ | 内部の誤り。反例・例の自己検査に失敗した。`status` は `internal_error` | 求解の自己検査 |
| `E0901` | エ | 上限を超えた。原子が 4096 個を超える、1 つの関係が 2^20 マスを超える、回路が大きすぎる、無界の検査で `max_k` まで決着しない。`status` は `resource_limit` | 変換・求解 |
| `E0902` | エ・警 | `--timeout` の時間の上限に達した。決着がつかなければエラー（`status` は `timeout`）。`--next`・探索・最小化で途中まで見つけていれば警告。反例・例を見つけたあとの後処理（自己検査・証人・部分式の値）が途中で止まったときも警告（判定は変わらず、省いた部分は結果にない。4.15.1） | 求解・結果の組み立て |
| `E0903` | エ | `trace` が 1 つの遷移で試す引数の組（固定されていない引数の定義域の積を、試す action について足した数）が上限（既定 1048576 = 2^20。`--max-assignments N` で変える）を超えた。総当たりの前に断る。ログの `actions` に引数を全部書く、ログの `bits` を下げる、上限を上げる、のどれかで直す。`status` は `resource_limit`（終了コード 3） | トレースの検査 |

`E0900` が出たら、uso800 のバグです。反例や例は出ません。仕様の入力と一緒に、バグとして報告してください。

`E0902` は、`--timeout` を付けたときだけ出ます。上限を付けなければ、出ません。

`E0903` は、`uso800 trace`（と MCP の `trace_check`）だけが出します。仕様の `action` に、定義域の大きい引数（整数を 2 つ以上、など）があり、ログの `actions` に引数を書かなかったときに起こります（[7 章](07-conformance.md)）。

### 5.6.11 E10xx 要件の突き合わせ

`uso800 req check` と MCP の `req_check` が出す、要件ファイル（`X.requirements.md`）と仕様のずれです。`severity` は、`error`・`warning`・`info` のどれかです。表では、`warning` を「注意」、`info` を「ヒント」と書きます。`info` は E1012 だけです。要件の表の書き方は [6 章](06-commands.md)の `req check` にあります。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E1001` | エ | 要件ファイルが読めない、または `## 要件` の下の表が見つからない（行が 1 つもない表も） | 要件ファイルの読み取り |
| `E1002` | エ | 表の行の形が違う（見出し・列の数・ID の形・知らない種類・`例` の項目の形） | 要件ファイルの読み取り |
| `E1003` | エ | ID が重なっている | 要件ファイルの読み取り |
| `E1004` | エ | `仕様`・`例` の列の名前が、仕様の中にない（`仕様` の列の `fair 名前` の名前が、操作でないときも） | 仕様との突き合わせ |
| `E1005` | エ | 種類と、仕様の宣言の種類が合わない（`安全性` なのに `assert` が 1 つもない、など。`仕様` が空の要件も） | 仕様との突き合わせ |
| `E1006` | 警 | `活性` の要件があるのに、仕様に公平性の仮定（`fair action`）が 1 つもない | 仕様との突き合わせ |
| `E1007` | 警 | 仕様の `assert` のうち、どの要件の `仕様` の列からも指されていないもの | 仕様との突き合わせ |
| `E1008` | 警 | `例` が空の要件（`仮定` は除く） | 要件の点検 |
| `E1009` | 警 | `要件` の文に、あいまいな語がある（`適切に`・`速やかに`・`なるべく`・`必要に応じて`・`など`・`等`） | 要件の点検 |
| `E1010` | 警 | `操作` の要件で、`観測` が空 | 要件の点検 |
| `E1011` | 警 | `[案]` の要件で、`仕様` が空（まだ仕様に書いていない） | 要件の点検 |
| `E1012` | ヒ | `要件` の文に、式にすると読み方が分かれる語がある（`または`・`まで`・`すぐ`・`必ず`・`同時に`・`複数`・`だけ`・`のみ`・`いつか`。読み方の候補つき） | 要件の点検 |

エラー（E1001〜E1005）は、`uso800 req check` の終了コードを 1 か 2 にします（E1001 だけ 2）。注意（E1006〜E1011）とヒント（E1012）だけなら、終了コードは 0 です。仕様に構文・型の誤りがあるときは、E1004〜E1007 は出しません。

### 5.6.12 E11xx 実装の検証用コードの書き出し

`uso800 export kani`・`uso800 export ts`（[7.12 節](07-conformance.md#712-仕様から実装の検証用コードを作るexport)）が出す診断です。MCP のツールはありません。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E1101` | エ | 書き出せない宣言・式（推移閉包・濃度・整数・文字列・継承・`var sig`・矢印の型・`set` の引数・未来の演算子など） | 書き出し |
| `E1102` | エ | 原子が多すぎる（Rust は 64 個、TypeScript は 30 個まで）。`--scope` で数を減らす | 書き出し |
| `E1103` | 警 | その `invariant`・`assert` は書き出さなかった（1 つの状態だけを見る式でない、未来の演算子を使う、書き出せない形） | 書き出し |

ヒント（E1012）は、言い換えなくてかまいません。どちらの読み方で書いたかを決めるためのものです。表示では「ヒント N 件」と、注意とは別に数えます。`uso800 hook` は、ヒントを `.uso800/issues.json` に残しません。読み方で迷ったら、読み方ごとに式の候補を書いて、`uso800 formalize compare` で比べます（[6.19](06-commands.md#619-formalize)）。

### 5.6.13 E12xx 形式化の手助け

`uso800 formalize` と MCP の `formalize_compare`・`formalize_draft`・`formalize_import` が出す問題です。結果の `issues[]` に、`code`・`severity`（`error`・`warning`）・`subject`（候補の名前・要件の ID・表の名前など、ないときは省く）・`line`（分からないときは 0）・`message`・`message_en` の形で入ります。決まりの全体は [`docs/spec/formalize.md`](../spec/formalize.md) にあります。

| 番号 | 種別 | 意味 | 段 |
|---|---|---|---|
| `E1201` | エ | 候補の名前が、仕様の中にない | 候補の比較（`compare`） |
| `E1202` | エ | 候補が、引数のない `pred` でも `assert` でもない（引数のある `pred`・関数・操作） | 候補の比較 |
| `E1203` | エ | 候補の数が 2 未満か、8 を超える（同じ名前は 1 つと数える） | 候補の比較 |
| `E1204` | エ | 候補の式（か `--for` のスコープ）を、仕様の上で読めない | 候補の比較 |
| `E1205` | 警 | 候補が、スコープのどの例でも真（仕様の事実だけで成り立つ） | 候補の比較 |
| `E1206` | 警 | 候補が、スコープのどの例でも偽（満たせる例がない） | 候補の比較 |
| `E1207` | 警 | 検査が最後までできなかった（時間の上限など。`relation`・`vacuity` が `unknown`） | 候補の比較 |
| `E1208` | 警 | 下書きを作れない要件（`仕様` の列が空・`例` の `example 名前`） | 下書き（`draft`） |
| `E1209` | 警 | `仕様`・`例` の列の名前が、識別子にできない | 下書き |
| `E1210` | エ | 資料が読めない（JSON でない・スキーマがない・`CREATE TABLE` がない） | 骨組み（`import`） |
| `E1211` | 警 | 資料のうち、写せなかったもの（参照先のない外部キー・合成の `allOf`・同じ名前の 2 回目の表・親にまとめたパーティションの子など） | 骨組み |
| `E1212` | エ | 候補の式の数が、表せる数（ビット幅で決まる）に入らない（入らない数を使う式は真でも偽でもなくなり、比べられない。要るビット幅をメッセージに書く） | 候補の比較 |

エラー（E1201〜E1204・E1210・E1212）があると、結果は出ません。`ok` は `false` で、CLI の終了コードは 1 です。注意だけなら、結果は出ます。

番号の数は、この一覧で 135 個です（欠番の `E0602` を除く）。

## 5.7 次に読むもの

- 結果に出る言葉の意味は、用語集の[反例 JSON](glossary/08-tools.md#json)・[矛盾の原因](glossary/03-checking.md#core)・[部分式の値](glossary/03-checking.md#subterms)・[ラッソ](glossary/04-temporal.md#lasso)にあります
- 各コマンドのオプションと、MCP のツールは、[6 章](06-commands.md)にあります
- `trace`・`testgen`・`simulate` の結果の形は、[7 章](07-conformance.md)です
- `certificate` の中身と、Lean への書き出しは、[8 章](08-lean-certificate.md)です
- ブラウザの図は、[9 章](09-web.md)です
- スコープと有界の検査の意味は、[4 章](04-semantics.md)です

[仕様書の目次へ戻る](README.md)
