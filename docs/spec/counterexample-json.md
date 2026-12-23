# uso800 結果 JSON 草案（Round 4）

状態: 草案。[決定] は決めたこと、[案] はこの草案での提案です。

2026-11-30 に、実装（`crates/uso800-core/src/result.rs` など）と、実際の `--json` の出力に合わせて全体を読み直した。例の JSON は、実際に動かした出力から取っている（`…` は省略）。仕様書の対応する章は [docs/manual/05-results.md](../manual/05-results.md)。

- [決定] 反例 JSON を**正本**にし、CLI の表示・DOT・ブラウザの図・MCP の応答は、すべてこの JSON から作る
- [決定] JSON と MCP は常に真面目な文言にする（遊び心は CLI の表示だけ）
- [案] すべての応答に `schema_version` を入れる。最初は `"0.1"`

## 1. 全体の形

```json
{
  "schema_version": "0.1",
  "tool": { "name": "uso800", "version": "0.1.1", "solver": "batsat" },
  "source": { "file": "examples/order.uso", "sha256": "…" },
  "command": { "index": 1, "kind": "check", "name": "EveryOrderShips" },
  "status": "violation",
  "bounds": {
    "scopes": { "Status": 4, "Item": 1, "Order": 2 },
    "exact":  ["Status"],
    "steps": 6,
    "bits": 4,
    "complete": false
  },
  "diagnostics": [],
  "result": { "…": "status ごとの中身（2章）" },
  "stats": {
    "vars": 141, "clauses": 724,
    "translate_ms": 0, "solve_ms": 1,
    "symmetry_breaking": true
  }
}
```

- 最上位のキーは、この順に並ぶ: `schema_version`・`tool`・`source`・`command`・`status`・`solution`・`bounds`・`diagnostics`・`result`・`stats`・`certificate`・`explore`・`minimized`。`solution`（`--next`。5 章）・`certificate`（`--certify`。6 章）・`explore`（`--fork`・`--new`。11 章）・`minimized`（`minimize`・`maximize`。14 章）は、付かないときはキーごと省く。`result` は、中身がないとき `null`（`null` のキーは省かない）
- `command.index` は、`check` と `run` を通した 0 からの番号（`--cmd` に渡せる番号と同じ。上の例の `1` は、`order.uso` の 2 つ目の `check`）。`kind` は `check`・`run`・`test`・`example`。`test expect` のテストと `example` は `index` が `null`。`name` は、`check 名前` ならその名前、`check deadlock` なら `"deadlock"`、名前のない `run` や `check` のブロックは `null`。`check inductive 名前` も `kind` は `check`（2.5）
- `source.file` は、コマンドに渡したパスそのまま。`sha256` は、ソースの文字列の SHA-256
- `tool.solver` は、使ったソルバー（`batsat` か `cadical`。`--solver`）。`tool.version` は uso800 のバージョン
- `--json` の出力の形（1 つの結果か、配列か）は 1.1

### status の一覧

| status | 意味 | result の中身 |
|---|---|---|
| `ok` | `check` で、範囲内に反例がなかった | `core`（SAT ソルバーが unsat core を出せるときだけ。`check deadlock` の `ok` では付かず、`result` は `null`）。無界の検査・`check inductive` の `ok` は 7 章・2.5 |
| `violation` | `check` で反例が見つかった | `instance` または `trace`、`violation` |
| `sat` | `run` で例が見つかった | `instance` または `trace` |
| `unsat` | `run` で、範囲内に例がなかった | `core` |
| `deadlock` | `check deadlock` で行き詰まる状態が見つかった | `trace` |
| `syntax_error` / `type_error` | **実装は返さない**（名前だけ持つ）。仕様の誤りは、`status` のない `{ ok: false, diagnostics }` で返る（1.1）。MCP のスキーマには、この 2 つも列挙してある | なし |
| `timeout` / `resource_limit` | 時間・規模の上限。`resource_limit` は、原子の数などが大きすぎる、または無界の検査が `--max-k` まで決着しない（E0901。7 章。後者の `result` は `unbounded` だけ）。`timeout` は、`--timeout`（MCP は `timeout_seconds`）で SAT の時間の上限をつけて、その秒数に達したとき（E0902。[決定]・Round 24）。`bounds` は「ここまで調べようとしていた範囲」で、決着はついていない（反例が見つかったとも、ないと確かめられたとも言えない）。上限をつけないときは、ソルバーが決着をつけられなかった場合だけ同じ `status`（E0902、文言は「ソルバーが決着をつけられませんでした」）。この E0902 は `severity` が `error`（`--next`・`minimize` の途中で止まったときの警告の E0902 とは別） | なし |
| `unsupported` | まだ対応していない機能を使っている（`diagnostics` に E0390。たとえば `unbounded steps` が使えない形の表明、強い公平性の対象が多すぎる仕様。整数・文字列・時相は対応済み） | なし（`null`） |
| `internal_error` | uso800 自身の誤り（解の自己検査に失敗したなど。E0900） | なし（`null`） |

- [決定] `bounds.complete` は有界検査では常に `false`。`ok` でも「この範囲では」という意味だと読めるようにする
- [案] Round 6 の実装での扱い:
  - `bounds.scopes` は、最上位 sig の大きさ（宣言順。enum・`one sig` も含む）のあとに、スコープを明示した部分 sig を並べる。enum は値の数、`one sig` は 1 で、どちらも `exact` に入る（`exactly` を付けた sig・`=` で決めた sig も）。`steps` は時相のない検査では `null`、書いたときは書いた数のまま（`for 2 Order, 6 steps` なら 6）。`bits` は書かれていなければ 4
  - `result` は、`ok`・`unsat` では `core` を持つオブジェクト（5 章。`core` を出せないときは `null`）。`unsupported`・`timeout`・`resource_limit`（無界の検査以外）・`internal_error` では `null`
  - 関係の値は、1項なら atom の id の配列、2項以上ならタプルの配列
  - `violation.span` は表明の本体の位置。`witness` は、表明の外側の `all` を偽にする最初の値の組。`run` の `skolems` は、外側の `some` を真にする最初の値の組
  - atom の `id` は、その原子がいちばん深く属する sig の名前＋番号（`extends` の子の原子は子の名前。`Staff$0`）。`label` は sig 名の大文字だけをつないだもの＋番号（`Order$0` → `O0`、`OrderItem$0` → `OI0`。大文字がなければ先頭 1 文字を大文字にしたもの）。同じ解で略称がぶつかる sig（`Staff`・`Student` の `S`）は、sig 名全体＋番号（`Staff0`・`Student0`）。enum の値は値の名前。`one sig`（`var` でない）の原子は sig の名前（`one sig Admin` → `Admin`。Round 21・イシュー #24）
  - `skolems[].from` は、`assert 名前`（`check` の表明）・`check`（名前のないブロック）・`run`（名前のない `run`）・`run 名前`・`test 名前`・`example 名前`
  - `violation` は `check` の反例（`violation`）にだけ付く。`run` の例（`sat`）・`deadlock` には付かない
  - `atoms[].in`（Round 16）: その原子が入っている部分集合 sig（`sig B in A` の `B`）の名前の配列。時間で変わらない sig だけで、入っていなければキーごと省く。`atoms[].enum` は、enum の値の原子にだけ `true` で付く
  - SAT の解は、出す前に評価器で検算する（構造の制約・不変条件・目標が成り立つか）。合わなければ `internal_error`
- [案] Round 7 の実装での扱い:
  - 時相の結果の `trace` には、草案のほかに `loop_action`（最後の状態からループ先へ戻る遷移の action）と `skolems` を持つ。関係には `owner` と `arity` も付ける
  - `var` の sig の所属は、状態ごとに sig の名前の1項の関係として出す。`static.atoms` には、どこかの状態にある原子をすべて載せる
  - `check deadlock` の結果（`deadlock`）の `trace` は `loop_to: null`（有限の道。`loop_action` のキーは付かない）
  - `trace.static.relations` は `var` でないフィールド、`states[0].relations` は `var` のフィールドと `var sig` の全体。`var sig` の関係は `{ "name": "Active", "owner": "Active", "arity": 1, "tuples": [["Cust$0"]] }`（`owner` も sig 自身）
  - `trace.skolems` は、空のときキーごと省く（`instance.skolems` は、空でも `[]` で付く）。`loop_action` は、最後の状態から `loop_to` へ戻る遷移の操作で、`stutter` ならそう書く
  - 整数の原子の id は `Int$-3`、ラベルは `-3`。atoms には、フィールドや値に出てくる整数の原子だけを載せる
  - 型検査の警告（E0410 など）は、各結果の `diagnostics` の先頭に入れる。整数を使う結果には警告 E0330（ビット幅と範囲）
- [案] Round 16 の実装での扱い（列 `seq`。[grammar.md の 16 章](grammar.md)）:
  - 列のフィールド（`f: seq T`）の関係には `"seq": true` が付く（ほかの関係には付けない）。`arity` は 3、タプルは（持ち主, 添字, 要素）。添字は整数の原子（`Int$0`・`Int$1` …）。CLI・`uso800 dot`・ブラウザは、これを持ち主ごとの `[a, b, c]` に並べ替えて見せる
  - 列を使う仕様の結果の `bounds` には、列の長さの上限 `seq`（`N seq`。書かなければ `for N` の N を、整数の添字で表せる数 `2^(bits-1)` で頭打ちにしたもの）が付く。列を使わない仕様には付けない
  - 列を使う結果にも整数の警告 E0330 が付く（添字が整数のため）

### 1.1 `--json` の出力の形

- コマンドが 1 つ（`--cmd`、またはファイルにそのコマンドが 1 つしかない）: 結果の JSON 1 つ
- `check`・`run` で `--cmd` を省いて、同じ種類のコマンドが 2 つ以上ある: 結果の配列（`check` は `check` だけ、`run` は `run` だけを、書いた順に実行する）
- `--all`: `{ "schema_version", "summary", "results": [ … ] }`。`summary` は種類と状態ごとの数（`commands`・`check`・`run`・`unsupported`・`limit`・`error`）。`results` の 1 件は、上の結果の JSON と同じ形。キーは辞書順に並ぶ
- `--next N`: 見つけた解ごとに 1 つの結果で、`solution`（5 章）が付く。2 つ以上あるときは配列、1 つだけのときは結果の JSON 1 つ（`--next 1` や、解が 1 つしかなく尽きたときも）。解が 1 つもなければ、`solution` のない結果 1 つ
- 仕様に構文・型の誤りがあるとき: 結果の JSON ではなく `{ "schema_version": "0.1", "ok": false, "diagnostics": [ … ] }`（終了コード 2。`uso800 parse --json` は、誤りがなければ `ok: true`）。`status` も `result` も付かない
- 使い方の誤り（存在しないコマンド番号・探索の指定の誤りなど。11 章の `E0010`〜`E0013` を含む）は、JSON を出さず、標準エラーに文字で出して終了コード 64

## 2. result の中身

### 2.1 instance（構造だけの解）

```json
"instance": {
  "atoms": [
    { "id": "Order$0", "sig": "Order", "label": "O0" },
    { "id": "Status$Paid", "sig": "Status", "label": "Paid", "enum": true }
  ],
  "relations": [
    { "name": "items", "owner": "Order", "arity": 2,
      "tuples": [["Order$0", "Item$0"]] }
  ],
  "skolems": [
    { "name": "o", "from": "assert OrdersHaveItems", "value": ["Order$0"] }
  ]
}
```

- `relations[]` は、フィールドごとに 1 つ（`name`・`owner`（持ち主の sig）・`arity`・`tuples`。`tuples` は原子の `id` の組の配列）。列のフィールドには `"seq": true` も付く（Round 16）
- `skolems[]`: `name`・`from`（どの性質のものか）・`value`（1 項なら原子の `id` の配列、2 項以上なら組の配列）。`check` の反例では `violation.witness` と同じ値。`run` の例では、外側の `some` で選ばれた値と、引数つきの述語の引数

- [案] atom の `id` は「シグネチャ名$番号」で、同じ解の中では安定させる。enum は「シグネチャ名$値の名前」
- [案] `label` は表示用。CLI と図はこちらを使う
- **名前の付いた原子が欲しいとき**（イシュー #24）: 原子の `id` と `label` は uso800 が付けるので、仕様の外で作った要素（実装の画面の要素など）に名前を付けたいときは、名前を sig か enum として書く。
  - `abstract sig Elem {}` と `one sig Apple, Banana extends Elem {}` → 原子の `label` は `Apple`・`Banana`（`id` は `Apple$0`・`Banana$0`）
  - `enum Elem { Apple, Banana }` → `id` は `Elem$Apple`、`label` は `Apple`
  - 数が多いときは、仕様を生成する側でこの宣言を書き出す。`abstract sig` の原子は子の `one sig` のものだけなので、原子の数は名前の数になる（スコープの表示 `Elem 3` は上限のまま）
  - 名前を付ける別の手段（`option label` や事実の注釈など）は、まだない（[案]。必要になったら確認する）
  - 実装のログ（`uso800 trace`）では、原子の名前を実装が自由に付けられる（[conformance.md の 1 章](conformance.md)）

### 2.2 trace（状態遷移の解）

```json
"trace": {
  "static": { "atoms": [ "…" ], "relations": [ "…" ] },
  "loop_to": 2,
  "states": [
    { "i": 0, "action": null,
      "relations": [ { "name": "status", "owner": "Order", "arity": 2,
                       "tuples": [["Order$0", "Status$Unpaid"]] } ] },
    { "i": 1, "action": { "name": "cancel", "args": { "o": ["Order$0"] } },
      "changes": [
        { "relation": "status", "owner": "Order",
          "removed": [["Order$0", "Status$Unpaid"]],
          "added":   [["Order$0", "Status$Cancelled"]] }
      ] },
    { "i": 2, "action": { "name": "stutter" }, "changes": [] }
  ],
  "loop_action": { "name": "stutter" }
}
```

- [案] 最初の状態だけ `relations` に全体を持ち、2つ目からは `changes`（差分）だけにする。トークンを節約でき、変化も読みやすい
- [案] `loop_to` は、最後の状態の次にどの状態へ戻るか（ラッソの輪の入口）
- [案] 何も起きないステップは `action.name = "stutter"`（`args` は付かない）
- `changes[]`（状態 1 以降）の 1 件は、変わった関係 1 つ分で、`relation`・`owner`・`removed`・`added` を持つ。変化がなければ `[]`。`states[0]` は `relations`（`changes` は付かない）、1 以降は `changes`（`relations` は付かない）
- `loop_action`: 最後の状態から `loop_to` へ戻る遷移の操作（`stutter` のこともある）。`loop_to` が `null` のトレース（`check deadlock`・`check inductive` の道）には付かない。`skolems` は、あるときだけ（`run` の例・`check` の反例の量化子の値）
- `action.args` は、引数の名前から値（原子の `id` の配列）への対応。「何も起きないステップ」の `stutter` には付かない

### 2.3 violation（なぜ反例なのか）

```json
"violation": {
  "property": "EveryOrderShips",
  "span": { "file": "examples/order.uso", "line": 46, "col": 3, "end_line": 46, "end_col": 46 },
  "witness": { "o": ["Order$0"] },
  "subterms": [
    { "expr": "o.status = Shipped", "span": { "…": "…" },
      "values_by_state": [false] }
  ],
  "hint": "Order$0 は Shipped にならないまま、state 0 以降を繰り返します"
}
```

- [案] `witness` は「すべての〜」が破れたときの具体的な値（外側に `all` がなければ `{}`）。述語の呼び出しの中・入れ子の `all` なども入る（17 章。Round 31）
- `span` は、破れた性質（表明の本体）の、仕様の中の位置。`hint` は、静的な反例では「`r = Role$1` のとき Bad が成り立ちません」（`witness` の値と性質の名前。値は原子の `id`）の形。時相の反例では「…は Shipped にならないまま、state 0 以降を繰り返します」「state 1 で「…」が破れます」のように、状態の番号を入れる
- [案] `subterms` は、違反した式の部分式ごとの値。状態遷移なら状態ごとの値を持つ
- [案] 静的な反例（時相のない `check`・`assert`・関係のテストの反例）の `subterms`（イシュー #22）。`values_by_state` は 1 要素（`[false]`）で、同じ反例の上で `uso800 eval` が返す値と一致する
  - 対象: 否定された性質の本体から、`witness` で束縛した外側の `all` を外したあとの論理式。連言・`or`・含意・`iff` は直接の項（含意は前件と後件）、`not` は中の式を出す。出した項が偽で、それ自身が連言・`or`・含意・`iff`・`not` なら、さらに中を出す（深さ 3 まで）。`some x | …`・比較・`pred` の呼び出しなど、これ以上分けない式は 1 項として出す。値が真偽でない部分式（集合・整数）は出さない
  - 上限: 30 件（先に見つけた順。親、その子の順）。分けられない性質は、性質そのものを 1 項として出す
  - 真の項も出る（連言の項のうち、偽でないものも `true` で並ぶ。偽の項だけがさらに分けられる）
  - CLI は、項が 2 つ以上のときだけ表示する。ふだんの表示は見出しが「どの項がうそ？」で、偽の項に `<-` の印。`--plain` は見出しが「部分式の値:」で、`<-` は付けず、項ごとに「真」「偽」を書く。ブラウザは「部分式の値」の表に出す
- [案] `hint` は定型文の短い説明だけ。自然な文章の要約は Claude 側で作る（MCP サーバーの中で LLM は呼ばない）

### 2.4 core（矛盾の原因）

```json
"core": {
  "must": [ { "decl": "invariant NoCycle", "kind": "invariant", "span": { "…": "…" } },
            { "decl": "assert NoSelf", "kind": "goal", "span": { "…": "…" } } ],
  "may":  [],
  "minimal": true
}
```

- `must` は、どの最小の矛盾にも必ず入る制約（それだけを外すと解ける）。`may` は、見つけた 1 つの最小の矛盾に入っているが、`must` ではない制約
- 要素は `decl`（名前）・`kind`・`span`。`kind` は `sig`・`field`・`invariant`・`init`・`transition`・`fairness`・`assumed`・`goal`（5・8・2.5 章で加わったものを含む）
- `minimal`: 制約を 1 つずつ外して確かめ、余分なものを除いたか。原因の制約が 64 個以下なら `true`（ほとんどの結果）、それより多いときは除かずに `false`（余分な制約を含みうる）。（2026-11-30: 実装に合わせて直した。以前は「最初の版は assumption を使った簡易 core なので `minimal: false` にする」）
- `core` は、`ok`・`unsat`（`check inductive` の `ok` を含む）に付く。SAT ソルバーが unsat core を出せないとき（`result` が `null`）と、`check deadlock` の `ok` では付かない

### 2.5 inductive（`check inductive` の結果）

[案]（Round 12。`grammar.md` の 12 章）。`check inductive 名前` の結果の `result` に付く。

```json
"result": {
  "inductive": { "phase": "step", "checked": ["base", "step"] },
  "trace": {
    "static": { "atoms": [ "…" ], "relations": [] },
    "loop_to": null,
    "states": [
      { "i": 0, "action": null, "relations": [ "…" ] },
      { "i": 1, "action": { "name": "enter", "args": { "p": ["Proc$1"] } }, "changes": [ "…" ] }
    ]
  },
  "violation": { "property": "Mutex", "span": { "…": "…" }, "witness": {}, "subterms": [], "hint": "…" }
}
```

- `status`: CTI があれば `violation`、範囲内で帰納的なら `ok`。`command.kind` は `check`（`inductive` かどうかは `result.inductive` の有無で分かる）
- `inductive.phase`: CTI が見つかった段階。`"base"`（init を満たす状態で `P` が破れる。状態 1 つ）、`"step"`（`P` を満たす任意の状態から 1 歩で `P` が破れる。状態 2 つ）。範囲内で帰納的なら `null`
- `inductive.checked`: 調べた段階。`base` で CTI が見つかったときは `["base"]`（`step` は調べていない）
- CTI の `trace` は `check deadlock` と同じ有限の道（ラッソではない）。`loop_to` は `null`、`loop_action` はない。状態 `1`（`step` のとき）の `action` は、`s0 → s1` で実行した操作
- `violation.subterms[].values_by_state` は、`P`（`always` の中の式）の状態ごとの値。`step` なら `[true, false]`、`base` なら `[false]`。`witness` と `subterms` は、`P` が破れる最後の状態で決める。`hint` に「帰納的でないことは嘘（反例）とは限らない」ことを書く
- `step` の `s0` は到達可能とは限らない。到達可能かどうかは確かめていない
- `ok`（範囲内で帰納的）では `result.core` も付く（2.4）。要素の `kind` に `assumed`（`step` の `s0` で `P` が成り立つという仮定）が加わる。前提だけで矛盾していれば警告 `E0331`
- `bounds.steps` は `null`（`check inductive` は `steps` を使わない）。`bounds.complete` は `false`

## 3. diagnostics（エラーと警告）

```json
{
  "code": "E0302",
  "severity": "error",
  "message": "`.` の左辺は 1 項の集合に限ります（2 項です）。関係の結合は `p.perm >> parent` と書きます",
  "message_en": "the left side of `.` must be unary (found arity 2); use `p.perm >> parent` for a relational join",
  "span": { "file": "e302.uso", "line": 3, "col": 31, "end_line": 3, "end_col": 43 },
  "fix": { "span": { "file": "e302.uso", "line": 3, "col": 31, "end_line": 3, "end_col": 43 },
           "replacement": "p.perm >> parent", "title": "`p.perm >> parent` と書く" }
}
```

- `severity` は `error` / `warning` / `info`（小文字）。警告だけなら検査は進む
- `message` は日本語、`message_en` は英語（どちらも常に付く）
- `span` の `line`・`col`・`end_line`・`end_col` は 1 始まり
- `expected`・`found`: 構文の誤り（E0201 など）で「何が必要で、何があったか」を持つとき（たとえば `{ "expected": "`,` か `}`", "found": "end of file" }`）だけ付く。ないときはキーごと省く
- `fix` は機械的に当てられる修正だけに付ける。AI はこれをそのまま適用できる。`span`（置き換える場所）・`replacement`・`title` を持つ
- 診断の番号と文言の一覧は、仕様書の 5.6（[05-results.md](../manual/05-results.md)）
- 警告は、各結果の `diagnostics` の先頭に入る（5 章の `E0330` など）。時間切れ（E0902）と内部エラー（E0900）・上限超過（E0901）は `severity` が `error`

## 4. 上限と切り詰め

（2026-11-30: 実装に合わせて直した。以前は「atom の数、タプルの数、状態の数に上限を持たせ、超えたら `"truncated": true` と省いた数を入れる」「MCP では既定で小さめの上限」という [案] だけだった）

- 切り詰めるのは **MCP だけ**（`uso800-mcp` の `limits.rs`）。CLI の `--json` と、結果 JSON の正本（`explain` で取れる切り詰める前の結果）は、切り詰めない
- MCP の `check` の結果（コマンド 1 つ分）には、結果 JSON の最上位に次の 3 つが付く:
  - `result_id`: `explain`・`eval`・`explore` で結果を指す id
  - `truncated`: 大きいので一部を省いたか（`true`・`false`）
  - `omitted`: 省いた数 `{ "atoms": …, "tuples": …, "states": … }`（省かなければすべて 0）
- 上限（`limits` で変えられる。`max_atoms`・`max_tuples`・`max_states`。指定の最大は 100000）:

  | | `atoms` | 1 つの関係・値の `tuples` | `states` |
  |---|---|---|---|
  | `check` の既定 | 40 | 40 | 12 |
  | `explain`・`eval` の既定 | 400 | 400 | 200 |

- 省く所: `instance.atoms`・`trace.static.atoms`（原子の数）、関係・`skolems[].value`・`witness`・`action.args`・`changes` の `removed`/`added` の組（組の数）、`trace.states`（状態の数）。先頭から残して、超えた分を落とす。`explain` で続きを取れる（`mcp-cli.md`）

## 5. Round 8 で足したもの（[案]）

- `result.core`（2.4）を実装した。要素は `{ decl, kind, span }`。`kind` は `invariant` / `init` / `transition` / `sig` / `field` / `goal`（あとから `fairness`（8 章）・`assumed`（2.5）が加わった）。`decl` は `invariant NoRoleCycle`、`2番目の invariant`、`field Order.items`、`assert X` のような名前。`ok`・`unsat` の結果では `result` が `{ core }` になる（Round 6 では `null` だった。`core` を出せないときは `null`）
- 前提だけで矛盾しているとき（空振り）は、警告 `E0331` を `diagnostics` に入れる。このときの `must`・`may` は前提だけで判定する
- `--next` で解を出すときは、解ごとの結果の最上位に `solution: { index, of_requested, exhausted }`（`index` は 1 始まり、`exhausted` はこれ以上ないと確かめた最後の解だけ `true`）。出力は、解が 2 つ以上なら結果の配列、1 つだけなら結果 1 つ（1.1）。`--timeout` で次の解を探す途中に止まったときだけ、最後の解に `timed_out: true`（`exhausted` は `false`。キーはそのときだけ付く。Round 25。警告 E0902 も付く）
- 文字列の原子は id が `String$k`、ラベルが `"text"`（`"` と `\`、改行・タブはエスケープ）
- `stats.symmetry_breaking` は、`option symmetry` が有効で、翻訳・求解したコマンドで `true`
- `check inductive`（Round 12 の [案]）は、新しい status を足さず `violation` / `ok` を使い、`result.inductive` に段階を載せる（2.5）

## 6. Round 14 で足したもの（[案]）

- 最上位に `certificate`（`--certify` のときの「反例なし」「例なし」だけ）。`status`（`checked` / `failed` / `skipped`）、`reason`、`format`（`lrat`）、`mode`（`native`＝Lean の検査器をネイティブに動かす / `kernel`＝Lean のカーネルだけで確かめる。`--certify=kernel`）、`solver`（証明を出したソルバー）、`checker`、`checks[]`（CNF ごとの `status`・`cnf_sha256`・`variables`・`clauses`・`lrat_steps`・`lrat_bytes`・`prove_ms`・`check_ms`、`--certify-dir` のときは `cnf_file`・`lrat_file`。さらに `translation`＝変換の検算 {`status`・`reason`・`expected_clauses`・`check_ms`、`--certify-dir` のときは `circuit_file`}、`mode` が `kernel` のときは `kernel` {`axioms`・`check_ms`、`--certify-dir` のときは `lean_file`}）、`trust`（`verified` と `assumed`）。確かめたのは「この CNF が充足不能」と「この CNF が、回路（Circuit-IR）の書き出しから別の実装で作り直した Tseitin 変換と一致する」まで（仕様から回路への翻訳は含まない）。`checks[].status` は、LRAT の確認と変換の検算の**両方**が通ったときだけ `checked`（検算できなかったら `skipped`、どちらかが拒否したら `failed`）。詳しくは [certificate.md](certificate.md)
- `tool.solver` は `batsat` か `cadical`（`--solver`）。`certificate.solver` は証明を出したソルバーで、違ってよい

## 7. Round 17 で足したもの（[案]）

無界の検査（`for 3 but unbounded steps`・`--unbounded`。`grammar.md` の 17 章）。新しい `status` は足さない。

```json
"bounds": { "scopes": { "Proc": 3 }, "exact": [], "steps": null, "steps_unbounded": true, "bits": 4, "complete": false },
"result": { "unbounded": { "method": "k-induction", "verdict": "holds", "k": 6, "max_k": 64 } }
```

- `bounds.steps_unbounded`: 無界の検査なら `true`（そうでなければ省く）。このとき `bounds.steps` は `null`。`bounds.complete` は `false` のまま（原子のスコープは有限）
- `result.unbounded.method`: 安全性（`always P`）は `"k-induction"`。活性（Round 20。`grammar.md` の 17.6）は `"recurrence-diameter"`（輪つきの base と、`init` から始まる拡張した状態の単純な道の長さによる打ち切り）か `"k-liveness"`（k-liveness で「成り立つ」を示したとき。既定の方式が `auto` になった Round 45 から、こちらも普通に出る。12 章）。**決着をつけた方式**の名前で、判定は方式で変わらない
- `result.unbounded.verdict`: `"holds"`（どの長さのトレースでも成り立つ。`status: ok`）、`"violated"`（反例。`status: violation`。`result.trace` は最短のトレースで、`loop_to` は最後の状態の添字）、`"undecided"`（k の上限まで決着せず。`status: resource_limit`、診断 `E0901`）
- `result.unbounded.k`: `holds` は決着した k（k-induction: base が長さ k まで、step が長さ k + 1 の単純な道。recurrence-diameter: base が状態 k 個まで、状態 k + 1 個の単純な道がない）、`violated` は反例のトレースの状態の数、`undecided` は `null`
- `result.unbounded.max_k`: k を増やした上限（既定 64、`--max-k`）
- `result.unbounded.vacuous`: 前提だけで矛盾していて `holds` が空振りのときだけ `true`（警告 `E0331` も付く）
- `holds` では `result.core` を出さない（k ごとの問題の寄せ集めなので）。`--certify` の `certificate.checks[]` は、base と step の CNF ごとに 1 つ

## 8. Round 17 で足したもの（その 2。公平性。[案]）

公平性（`fair action`。`grammar.md` の 18 章）。新しい `status` は足さない。

```json
"bounds": { "scopes": { "Proc": 2 }, "exact": [], "steps": 5, "bits": 4, "complete": false,
            "fairness": [ { "action": "step", "kind": "weak", "per": "argument" } ] }
```

- `bounds.fairness`: このコマンドが公平なトレースだけを調べたときの、仮定した公平性の一覧（操作の宣言順）。公平性を仮定していないコマンド（`fair action` がない、`option fairness = off`、`--no-fairness`（MCP は `no_fairness: true`。その実行だけ外す。Round 45）、安全性の `unbounded steps`・`check deadlock`・`check inductive`・静的なコマンド）では省く。活性の `unbounded steps`（Round 20）は公平性を仮定するので出す。`action` は操作の名前、`kind` は `weak`（`fair`）か `strong`（`strong fair`）、`per` は `argument`（引数の組ごと）か `action`（操作全体。`fair any`・引数のない操作）
- `status: violation` のときの `result.trace` は公平なトレース（評価器が公平性の条件も確かめている）。`sat`（`run`）の例も同じ
- `result.core`（2.4）の `kind` に `fairness`（公平性の仮定）が加わる。公平性の仮定だけで矛盾していれば、空振りの警告 `E0331` の原因に出る
- 警告 `E0423`: 安全性（`always P`）の `unbounded steps` のコマンドで、公平な操作があるのに公平性を使わなかった（安全性だけを調べるため）。活性の `unbounded steps` では公平性を使うので付かない
- 警告 `E0424`（Round 64）: 引数の組ごとの `fair action` に整数の引数があり、組が 8 個以上ある。操作ごとに 1 件（メッセージに組の数）。意味も答えも変えない。重いときは `fair any action`（操作全体）にする
- 診断 `E0422`（エラー）: `fair action` にできない操作（本体に時相・過去の演算子がある、引数の組ごとなのに `one` でない引数がある）

## 9. Round 19 で足したもの（性質の関係・test suite。[案]）

`uso800 test --json`（MCP の `test` ツール）の `tests[]` の 1 件に、次が付くことがある（なければ省く）。

```json
{ "name": "P is sufficient for Q", "expect": "theorem", "outcome": "fail", "status": "violation",
  "suite": "canRead",
  "relation": { "kind": "sufficient", "p": "P", "q": "Q", "verdict": "counterexample", "failed": "q" },
  "result": { "instance": { … } }, "bounds": { … } }
```

- `tests[]` の基本のキーは `name`・`expect`・`outcome`（`pass`・`fail`・`skipped`）・`status`（そのテストの実際の結果の `status`）・`bounds`。あるときだけ付くのが `diagnostics`・`core`（`unsat`・`theorem` が通ったときの矛盾の原因。`example` が不合格のときは、反した制約）・`suite`・`relation`・`result`。名前を付けない `assert P is … Q` の `name` は `assert_` に番号を付けたもの（`assert_8` など）
- `suite`: `test suite for 述語` の中のテスト・`example` の述語の名前
- `relation`（`assert P is … Q` のテストだけ）: `kind`（`sufficient` `necessary` `consistent` `inconsistent`）、`p`・`q`（ソースの書き方）、`verdict`
  - `holds`（`sufficient`・`necessary` が有界の範囲で成り立つ）、`counterexample`（反例あり。`failed` は破れた側の `"p"`・`"q"`）、
    `consistent`（P と Q が同時に成り立つ例あり。`inconsistent` が破れたときも）、`vacuous`（`consistent` が通らない。空振り）、`inconsistent`（同時に成り立つ例がない）、`unknown`
  - `unknown`: テストが決着しなかった（`outcome` が `skipped`）
  - `p_satisfiable`・`q_satisfiable`: P だけ・Q だけで成り立つ解があるか。`consistent` が通らなかったとき（`vacuous`）は両方、`sufficient` が `holds` のときは `p_satisfiable`、`necessary` が `holds` のときは `q_satisfiable` を調べて付ける（調べないときは省く）。調べた側が `false`（成り立つ解がない）のときだけ、空振りの警告 `E0352` が `diagnostics` に付く（P・Q がそれぞれ成り立っても同時には成り立たないときは付かない）
- `result`（関係のテストだけ）: 反例・例の `instance`（時相なら `trace`）。形は `check`・`run` の結果と同じ
- `expect` は展開したものの `sat` / `unsat` / `theorem` / `example`。`is checked` は `theorem` と出る
- トップレベルに `suites`（`test suite` があるときだけ）: `[{ "pred", "pass", "fail", "skipped", "tests": [名前…] }]`
- MCP の `list_tests`（`describe_spec` の `tests`）の 1 件には `relation`・`suite` が付く

## 10. Round 19 で足したもの（その 2。シミュレーション・いま有効な操作。[案]）

- `uso800 trace` の `result.allowed`（遷移のずれのときだけ）: ずれた遷移の手前の状態で、仕様が許す操作。`enabled`・`disabled`（action の名前）・`total`・`stutter_allowed`・`actions[]`（`name`・`params`・`count`・`count_exact`・`calls[]`・`listed`・`omitted`）・`note`。ガードだけを見た近似。詳しくは [conformance.md](conformance.md) の 11 章
- `uso800 enabled --json`: `schema_version`・`tool`（`solver` は `--body` のときだけ `batsat`、そうでなければ `none`）・`command`（`index: null`・`kind: "enabled"`・`name: null`）・`status`（`ok`。未知を含むログで、ログが仕様からずれているときは `log_diverges`。そのとき `partial: true` も付く）・`from`（`{command, state}` か `{log, step}`）・`state`・`result`（上の `allowed` と同じ形。`calls[].args` は、引数の名前から原子の `id`（文字列）への対応。`calls[].next_state_exists` は、`--body` を付けなかったときは `null`、付けたときは本体まで満たす次の状態があるか。`--body` のときは `next_state_total` と、ガードだけの操作を並べる `guard_only`（あるときだけ）も付く）
- `uso800 simulate --json`: `command.kind: "simulate"`、`status`（`violation`・`no_violation_found`・`unsat`・`unsupported`・`resource_limit`・`timeout`（`--timeout`。E0902。Round 25）・`internal_error`）、`bounds`（`scopes`・`exact`・`bits`・`runs`・`steps`・`seed`・`generator`・`invariants`・`complete`。`complete` は常に `false`）、`tool`・`source`・`schema_version` は結果 JSON と同じ。`command` は `index: null`・`kind: "simulate"`・`name: null`。`result`（`stats`・`checked`・`violation`・`observations`・`note`・`note_en`。`violation` は、見つけなければ `null`）。`violation.log` は `uso800 trace` に渡せるログ。`--cases` を付けたときだけ最上位に `cases`（`testgen` と同じ形）

## 11. Round 19 で足したもの（その 3。探索の操作。[案]）

探索の操作（`--fork`・`--new`、MCP の `explore`。[explore.md](explore.md)）で出した結果にだけ、トップレベルの `explore` を足す。新しい `status` は足さない（見つけた解は、元のコマンドと同じ `violation`・`sat`）。

```json
"explore": { "op": "fork", "k": 1, "anchor": 1, "found": 2, "of_requested": 5, "exhausted": false }
```

- `op`: `fork`・`new_init`・`new_config`・`new_trace`。`k`: `fork` のときだけ
- `anchor`: 何番目の解から探したか（`--next` の並びの番号。CLI は `--anchor N`、既定は 1。MCP は 1 固定で、元の結果は `anchor_result_id`）
- `found`: この探索で見つけた解の数（この結果を含む）。0 なら「別の解はなかった」結果（`result` は `null`。`check` なら `status: ok`、`run` なら `unsat`）
- `of_requested`: 上限（`--next M`、MCP の `count`）。`exhausted`: これ以上ないと確かめられた（最後の解、または `found: 0`）にだけ `true`。`timed_out`: `--timeout` で探索が途中で止まったときだけ `true`（`exhausted` は `false`。解が 1 つも出る前なら、`status` が `timeout`。Round 25）
- 診断（CLI は JSON を出さず、標準エラーに `uso800 check: [E0011] fork の K は 0 以上 1 以下です…` の形で出して終了コード 64。MCP は `errors[].message` の先頭の `[E0010]` など）: `E0010` 時相でない仕様の fork・new init・new trace、`E0011` fork の K が範囲外、`E0012` 対応しないコマンド（`check deadlock`・`check inductive`・`unbounded steps`・`example`）、`E0013` 元にする解がない

## 12. Round 25 で足したもの（k-liveness。[案]）

`--liveness k-liveness`（`grammar.md` の 17.6.5）。新しい `status` は足さない。Round 45 から、既定の方式 `auto`（17.6.6）の 1 段目が k-liveness なので、`--liveness` を付けなくても、活性の `unbounded` の結果に `method: "k-liveness"`・`requested_k_liveness: true` が出ることがある。

```json
"result": { "unbounded": { "method": "k-liveness", "verdict": "holds", "k": 1, "max_k": 8,
                           "k_liveness": { "rounds": 0, "depth": 1, "guesses": 1 },
                           "requested_k_liveness": true } }
```

- `result.unbounded.method` に `"k-liveness"` が加わる。これは**決着をつけた方式**: k-liveness で「成り立つ」を示したときだけ。反例（輪つきの base）・再帰の直径で決着した `holds` は `"recurrence-diameter"` のまま。どちらも決着しなかった（`undecided`）ときは `"k-liveness"`
- `result.unbounded.requested_k_liveness`: `--liveness k-liveness`・`--liveness auto`（Round 35。grammar.md の 17.6.6）で頼んだ検査なら `true`（頼まなければ省く）
- `result.unbounded.k_liveness`（`method` が `"k-liveness"` で `holds` のときだけ）: `rounds`（輪の回数の上限 `K`。反例の条件が続く間に、公平性の証拠が 1 周する回数が `K + 1` に届かない）・`depth`（帰納法の深さ。`step` は状態 `depth + 1` 個の単純な道）・`guesses`（強い公平性の推測の組み合わせの数。強い公平性がなければ 1）
- `result.unbounded.k` は、`holds` は決着した `k`（`K = k - 1`、`depth = k`）。そのほかは 7 章と同じ
- 強い公平性の対象が 4 個を超える仕様は `unsupported`（`E0390`）。既定の方式の結果は、何も変わらない

## 13. Round 26 で足したもの（部分インスタンス。[案]）

部分インスタンス（`inst`。`grammar.md` の 20 章）。新しい `status` は足さない。

```json
"bounds": { "scopes": { "Item": 2, "Order": 2 }, "exact": ["Order"], "steps": null, "bits": 4, "complete": false,
            "inst": { "name": "Two", "atoms": ["o1", "o2", "i1", "i2"], "sigs": ["Order", "Item"], "fields": ["items", "next"] } },
"result": { "instance": { "atoms": [ { "id": "Item$0", "sig": "Item", "label": "I0", "inst_name": "i1" }, { "id": "Order$0", "sig": "Order", "label": "O0", "inst_name": "o1" }, … ], … } }
```

- `bounds.inst`（そのコマンドが `inst` つきのときだけ。なければ省く）: `name`（inst の名前）、`atoms`（名前をつけた原子。`inst` に出てきた順。解の原子がどれにあたるかは `atoms[].inst_name` で分かる）、`sigs`・`fields`（境界を書いた sig・フィールドの名前）、`ghosts`（存在しえない原子。上界を書いた sig の外にあって、フィールドの上界にしか出ない原子。あるときだけ）
- `bounds.scopes`・`bounds.exact` は、inst で書き換えたあとの置き場の大きさ（上界のある sig はその原子の数。`=` なら `exact` に入る）
- `result.instance.atoms[].inst_name`・`result.trace.static.atoms[].inst_name`: その原子が `inst` で名前をつけた原子なら、その名前（`o1` など。バッククォートなし）。**原子の `id`・`label` は、これまでどおり付ける**（`inst` の名前で付け替えない。`eval`・`dot`・Lean など、`id` を鍵にする道具を変えないため）。CLI の文字の表示だけは、`inst_name` があればそれで出す（Round 33。ほかの原子の表示名とぶつかるときは `label`）
- `var` のフィールドの境界は状態 0 だけ（`grammar.md` の 20.4）。`result.trace.states[0]` が境界を満たす
- 診断: `E0360`〜`E0364`（`grammar.md` の 20.5）。`E0614`（警告）は Lean の書き出し（`uso800 lean`・MCP の `lean_export`）だけ
- 文字の表示（CLI）: 範囲の行に `inst Two` が入り、`inst Two: i1=I0, o1=O0, o2=O1` の行が付く（`--plain`。ふだんの表示は `inst「Two」の原子: i1=I0・o1=O0・o2=O1`。原子は解に出てくる順で、`inst` に書いた順とは限らない）

## 14. Round 26 で足したもの（最小の反例・例。[案]）

`minimize`・`maximize`（`grammar.md` の 22 章）。新しい `status` は足さない（解は本物なので、`violation`・`sat` のまま）。

```json
"status": "violation",
"minimized": {
  "objective": [ { "goal": "minimize", "term": "atoms" }, { "goal": "maximize", "term": "#Item" } ],
  "value": [3, 2],
  "proven": true,
  "iterations": 3,
  "within": "bounds",
  "message": "調べたスコープ（bounds）の中で最適です（スコープの外にはもっと良いインスタンスがあるかもしれません）",
  "message_en": "optimal within the bounds searched (a better solution may exist outside the bounds)"
}
```

- `minimized`（目的つきのコマンドで、解（反例・例）が見つかったときだけ。目的がない・解がない・最初の解を見つける前に時間切れ、なら省く）
- `objective`: 目的（書いた順。先の項目ほど優先。辞書式）。`goal` は `minimize` か `maximize`、`term` は元の書き方（`atoms`・`#Order`・`sum o: Order | o.size`。ソースの文字列）
- `value`: **この解の**目的の値（`objective` と同じ順）。解から評価器で数え直した値で、回路の値と食い違えば `internal_error`。目的がどの解でも未定義なら空（警告 `E0368`）
- `proven`: **最適と確かめたか**。「いまの値より真に良い解はない」を、すべての項目で SAT ソルバーの充足不能として得たときだけ `true`。`false` は、時間切れ（`timed_out`）か、目的が未定義（`value` が空）。**`proven: true` でも、最適はいつも `bounds` の範囲の中だけの話**（`within: "bounds"`。スコープを広げれば、もっと良い解が見つかることがある）
- `iterations`: ソルバーを呼んだ回数（最初の解を探す 1 回、改善のたび、最後の充足不能の確認を含む）。最適の確認までの手間の目安
- `timed_out`（`true` のときだけ付く）: 時間の上限（`--timeout`）で最適の確認が途中で止まった。このとき `proven` は `false`、結果の `diagnostics` に警告 `E0902`。解は有効（そこまでの最良の解）
- `within`: 常に `"bounds"`。`message`・`message_en`: 上の意味の説明。3 通りの文がある: `proven` が真（上の例）、目的が未定義（`value` が空。「目的の値が定まらないため、最小化していません（調べたスコープの中の、最初に見つけたインスタンスです）」）、それ以外（「最適とは確かめられていません（これまでに見つけた最良のインスタンスです。スコープの中にも、もっと良いインスタンスがあるかもしれません）」）
- `--next` の解は、どれも同じ `minimized`（`value` は、その解から数え直した値。最適が確かめられていれば、どれも同じ値）。`--fork`・`--new` で出す別の解には付かない
- 時相の仕様の `value` は、最短のトレースの長さの中での値（`atoms` はどれかの状態に存在する原子の数、整数の式は状態 0 の値）
- `bounds` は、ふだんのまま（目的は `bounds` に入れない）
- 診断: `E0365`〜`E0367`（型検査。`grammar.md` の 22.5）、`E0368`（警告）、`E0369`（CLI・MCP の指定の断り）
- 文字の表示（CLI）: 範囲の行のあとに `最適化: 最小 atoms = 3, 最大 #Item = 2（このスコープの中で最適と確かめました。ソルバー 3 回）` の行が付く（目的ごとに「最小」「最大」と値を `, `（ふだんの表示は `・`）でつなぐ。時間切れは「時間の上限で、最適とは確かめられていません（ここまでで最良のインスタンスです）」、目的が未定義は「目的が定まらないので、最小化していません」）

## 15. Round 26 で足したもの（参照の仕様に対するテスト。[案]）

`uso800 test spec.uso --against reference.uso --json` と、MCP の `test`（`against`・`against_path`）の出力 `against`（`grammar.md` の 23 章）。

```json
{
  "schema_version": "0.1",
  "status": "ok",
  "spec": "spec.uso", "reference": "reference.uso",
  "tests": [
    { "name": "ownerAlwaysReads", "expect": "unsat", "line": 11, "col": 3,
      "spec":      { "outcome": "fail", "status": "sat", "bounds": { … } },
      "reference": { "outcome": "pass", "status": "unsat", "bounds": { … }, "core": { … } },
      "verdict": "disagree", "direction": "spec_allows_more",
      "witness": { "side": "spec", "result": { "instance": { … } } } }
  ],
  "summary": { "total": 8, "agree": 5, "disagree": 3, "inconclusive": 0, "unresolved": 0,
               "spec_pass": 6, "spec_fail": 2, "spec_skipped": 0 },
  "diagnostics": [ … ],   // 空のときは省く
  "mutation": { "seed": 0, "requested": 20, "candidates": 15, "invalid": 0, "tested": 15, "killed": 14, "survived": 1,
                "score": 0.93, "baseline_tests": 15,
                "mutants": [ { "id": 13, "operator": "swap_comparison", "decl_kind": "invariant", "decl_name": "NoSelfBoss",
                               "description": "比較: `=` を `in` に変える", "description_en": "comparison: change `=` to `in`",
                               "line": 6, "col": 39, "original": "=", "replacement": "in",
                               "status": "survived", "note": "not_killed_may_be_equivalent" } ] }
}
```

- `status`: `ok`（比べられた）・`spec_error`（仕様を読めない。`diagnostics` は仕様の診断）・`reference_error`（参照を読めない。先頭に `E0372`、続けて参照の診断）。`ok` 以外のとき `tests` は空
- `tests[]`: 仕様のテスト 1 件。`name`・`expect`（`sat`・`unsat`・`theorem`・`example`）・`suite`（`test suite for P` の中なら P）・`relation`（`assert P is … Q` なら、関係の種類を表す**文字列**: `sufficient`・`necessary`・`consistent`・`inconsistent`。9 章の `relation` のようなオブジェクトではない）・`line`・`col`（仕様のファイル）。`spec`・`reference` は片側の結果（`outcome`・`status`・`bounds`・`relation_verdict`・`core`）。参照で実行できないとき（`unresolved`）は `reference` を省き、そのテストの `diagnostics`（`tests[]` の中。最上位の `diagnostics` ではない）に `E0370`・`E0371`。`spec`・`reference` の `relation_verdict` は 9 章の `verdict` と同じ値。`core` は、その側の `core`（9 章）
- `verdict`: `agree`・`disagree`・`inconclusive`・`unresolved`。`direction`（`disagree` のときだけ）: `spec_allows_more`・`spec_allows_less`。`witness`（`disagree` で解がある側のあるときだけ）: `side`（`spec`・`reference`）と `result`（`instance` か `trace`。通常の結果の `result` と同じ形で、その側の仕様の解として自己検査済み）
- `mutation`（`--mutants`・`mutants` のときだけ）: `candidates`（変異の候補の数）・`invalid`（型検査を通らず捨てた数）・`tested`・`killed`・`survived`・`score`（`killed / tested`。試した変異がなければ省く）・`baseline_tests`（参照で合格するテストの数）。`mutants[]` は文書の順（`id` は 1 から）。`status` は `killed`（`killed_by` は殺した最初のテスト）か `survived`（`note` が `not_killed_may_be_equivalent`）。`inconclusive_tests`（決着しなかったテストの数。0 なら省く）。位置（`line`・`col`）は参照のファイル
- 診断: `E0370`〜`E0376`（`grammar.md` の 23.5）
- MCP: `against` は、MCP の `test` の出力の任意のフィールド（`outputSchema` は自由なオブジェクト）。`ok`・`summary`・`diagnostics` はこれまでどおり（`summary` は仕様のテストそのものの数）

## 16. Round 29 で足したもの（設計の詳細化。[案]）

設計の詳細化（`refines`・`check refinement`。`grammar.md` の 24 章）。新しい `status` は足さない。責務（`INIT`・`GRD`・`SIM`・`INV`・`EN`）ごとに、ふつうの `check` の結果が 1 つずつ出る。`command.name` は責務の表明の名前（`refine/GRD/ship@A.ship` など）。

```json
"command": { "index": 7, "kind": "check", "name": "refine/GRD/ship@A.ship" },
"status": "violation",
"bounds": { "scopes": { "Order": 2, "Item": 2, "CStatus": 6, "A/Status": 4 }, "steps": 8, … },
"refinement": {
  "obligation": "GRD",
  "concrete_action": "ship",
  "abstract_action": "A/ship",
  "at_state": 0,
  "args": { "o": ["Order$0"] },
  "abstract_before": [ { "name": "status", "owner": "Order", "arity": 2, "tuples": [["Order$0", "A/Status$A/Unpaid"]] },
                       { "name": "refunded", "owner": "Order", "arity": 2, "tuples": [] } ],
  "abstract_after":  [ { "name": "status", "owner": "Order", "arity": 2, "tuples": [["Order$0", "A/Status$A/Shipped"]] }, … ]
}
```

- `refinement`（責務の表明の結果のときだけ。なければ省く）: `obligation`（`INIT`・`GRD`・`SIM`・`INV`・`EN`）。`GRD`・`SIM` は `concrete_action`（具象の操作）と、`abstract_action`（対応する抽象の操作。別名つきの `A/ship`。`stutters` のときは省き、代わりに `stutter: true`）。`INV` は `abstract_invariant`（不変条件の名前・`#番号`・写像の値の型と多重度を表す `Order.status`）
- 反例のとき（`status: violation`）だけ: `at_state`（責務が破れた状態。`GRD`・`SIM` は、その状態から次の状態への 1 歩）、`args`（その 1 歩が操作 `concrete_action` なら、引数の値。`result.trace.steps` と同じ形の値）、`abstract_before`（`at_state` の具象の状態を `map` で写した抽象の `var` フィールド。`RelationJson`（`name`・`owner`・`arity`・`tuples`）の配列。原子の id は `result.trace.static.atoms` の `id`）、`abstract_after`（`GRD`・`SIM` だけ。次の状態を写したもの）
- `result.violation.hint`: 責務の言葉で書いた説明（責務の名前・操作の対・写した抽象の状態。人間向けの文）。`violation.property` は表明の名前
- 抽象の enum・sig の名前は `別名/名前`（`A/Status`）。具象の `bounds.scopes` に出る
- 診断: `E0440`〜`E0445`（`grammar.md` の 24.6）。Lean への書き出しは `E0603`
- 文字の表示（CLI）: 見出しが `# check refinement GRD ship → A/ship`、反例の見出しが `0o0 嘘はっけん！ 詳細化の責務 GRD ship → A/ship は守られていません`（`--plain` は `違反: 詳細化の責務 …`）

## 17. Round 31 で足したもの（証人の広がり・前提の空振り・`--unbounded` の見出し。[案]）

- **`violation.witness` の広がり**（静的な `check` の反例）: 表明の外側の `all` に加えて、次の形でも、偽にした束縛を `witness` に入れる。変数の名前から値への対応で、同じ名前なら後ろのものが勝つ。
  - 述語の呼び出し（`nested`・`allOk[a]`）の本体の `all`（入れ子の呼び出しも）。引数を束縛してから中を見る
  - `P implies Q` の `Q` の中の `all`（`P` が真で `Q` が偽のとき）。`or` の項の中（最初に量化子を持つ項）、`let` の本体
  - `not (some x | P)`（`P` が真になる `x`）、`no x | P`（`P` を満たす `x`）
  - 述語の呼び出しは、`check`（`Falsify`）の反例だけ。`run` の `skolems` は、これまでどおり外側の `some` だけ
  - 評価の途中で失敗しても、そこまでに見つけた束縛は返す。`inst` の大きなインスタンスでも同じ
  - まだ出せない形: 時相の演算子の中（`always (… all x …)`）の量化子、`iff`・条件式の中、`one`・`lone` の量化子。これらは `witness` が `{}` になることがある
- **`vacuity`**（結果 JSON の最上位。「反例なし」の `check` で、表明が `P implies Q`（`always`・外側の `all` を挟んでもよい。`always (P implies Q)`・`all x: A | P implies Q` も）の形のときだけ。Round 31）:

```json
"vacuity": { "checked": true, "vacuous": true, "antecedent": "IdsUnique",
             "reason": "前提「IdsUnique」が成り立つインスタンスが、…", "reason_en": "…" }
```

  - 同じスコープで `P` が成り立つインスタンスがあるかを、別に解いて調べる。外側の `all x` は `some x`、`always` の中は `eventually` にして調べる（「どこかの状態で、どれかの値で成り立つ」）。成り立つなら、`vacuity` は付かない（`diagnostics` も増えない）
  - `vacuous: true` のときは、警告 `E0353` を `diagnostics` の先頭に入れる。`antecedent` は前提のソースの文字列
  - （Round 33）`P` が成り立つときも、`P` に出てくる sig（呼んだ述語・関数の中も含む。`one sig`・enum を除く。6 個まで）を 1 つずつ「空でない」（`some S`）に限って解き直す。成り立たなくなる sig があれば、`vacuity` は `checked: true`・`vacuous: false`・`only_when_empty: ["Wait", …]`（sig の名前）になり、警告 `E0354` を `diagnostics` の先頭に入れる。`only_when_empty` は、あるときだけ出す。追加の求解の費用は、ある事例の仕様で測って誤差（1 つの仕様で 12%）だったので、既定で行い、`--no-vacuity`・`no_vacuity` で止める
  - 調べられなかった（飛ばした）ときは `checked: false`・`vacuous: false` で、`reason` に理由（無界の検査（`unbounded steps`）、時間の上限など）
  - `status` が `ok` のときだけ。反例・未対応・時間切れ・`E0331`（前提だけで矛盾）のときは調べない。`check deadlock`・`check inductive`・`run`・`test` も対象外
  - 既定で調べる。CLI は `--no-vacuity`、MCP の `check` は `no_vacuity: true` で止める。`--next`・`--fork`・`--new` のときは調べない
- **`unbounded_fallback`**（結果 JSON の最上位。`--unbounded` を頼んだのに、そのコマンドには無界の検査が使えず、有界で調べたときだけ。Round 31）: `{ "requested": true, "reasons": [日本語の理由…], "reasons_en": [英語の理由…] }`。理由は無界の検査が断る理由と同じ（`always P` の形でない・操作の発生を含むなど）。CLI は見出しの下に `注意: --unbounded を頼まれましたが、…有界で調べました` の行を出す。`unbounded steps` とソースに書いたコマンドが使えないときは、これまでどおり `unsupported`
- **CLI のトレースの `static` の行**（Round 31）: `trace.static.relations`（`var` でないフィールド）のうち空でないものを、`state 0` の前に `  static   mode: Run=Fast` の形で出す（1 つの関係が 8 組を超えるときは先頭 8 組と `…（全 N 組）`）。JSON は変わらない

## 18. Round 31 で足したもの（外のデータ・網羅・ラッソの最後の遷移・述語の表。[案]）

- **`trace.loop_state`**（`--loop-state`・MCP `check` の `loop_state: true` のときだけ。`loop_to` が `null` のトレースにはない）: 戻り先へ戻る最後の遷移のあとの状態。`states` の要素と同じ形で、`i` は `states` の数、`action` は `loop_action`、`changes` は最後の状態からの差分（中身は `states[loop_to]` と同じ）。`relations` は付かない。再生の道具が、最後の遷移を、状態 1 つ分の差分として扱える
- **`coverage`**（`testgen` の結果。状態遷移の仕様だけ）: `{ "cases": 2, "actions": [ { "name": "pay", "occurrences": 2, "cases": 2, "required": false }, … ], "cover": ["cancel"], "unmet": ["ship"] }`。`cover`・`unmet` は、空なら省く。`unmet` があれば、警告 `E0381` が `diagnostics` に付く
- **`result.stats.actions[]`**（`simulate`）に `runs`・`weight`・`required` を足した。`--cover` を付けたときだけ `result.coverage`（`{ "cover": ["refund"], "runs_covering": 9, "unmet": false }`）
- **`uso800 eval --table NAME --json`**: `{ "schema_version", "ok": true, "command", "state", "table": { "name", "kind": "pred"|"fun", "params": [{ "name", "domain", "size" }], "count", "true_count"（`pred` だけ。`fun` は `null`）, "rows": [{ "args": ["Ui", "App"], "value": true }] } }`。`args` は原子の表示名（`label`）、`value` は述語なら真偽値、関数なら `value`（`eval` の `value` と同じ `kind` つきの形）。`--cmd` を付けないときの `command` は、足した `run { } for K`（`index` は仕様のコマンドの数）。失敗は `{ "ok": false, "table", "errors": [{ "kind", "message", "message_en" }] }`。`kind` は `unknown_name`・`unsupported_param`・`domain`・`too_many_rows`・`eval`
- **`--inst-from`**: 結果の `bounds.inst.name` は `inst_from_json`、`atoms[].inst_name` は JSON の原子の名前。`source.sha256` は、`inst` の宣言を足したあとのソースのもの（`grammar.md` の 20.10）

## 19. Round 35 で足したもの（`--inst-from` のスコープ・名前の並べ替え。[案]）

- **`bounds.inst.widened`**（`--inst-from` が付けた `inst` のために、コマンドのスコープを広げたときだけ）: `[ { "sig": "A", "from": 2, "to": 3 } ]`。コマンドが `for 2 A` と書いていて、JSON の `A` が 3 つの原子のとき、`A` のスコープを 3 にして調べた。`bounds.scopes` は広げたあとの数。`exactly` を書いた sig と、`but inst X` を自分で書いたコマンドは広げない（`grammar.md` の 20.10）
- **`label_permutations`**（`--permute-labels N` のときだけ。静的なインスタンスか、トレースの `static` を持つ結果）: `[ { "index": 1, "labels": { "N$0": "N2", … }, "instance": { … } } ]`。`labels` は原子の `id` から新しい `label` への対応（同じ sig の中の入れ替え。`enum`・整数の原子は動かさない）。`instance` は、`label` だけを入れ替えたインスタンス（`id`・`relations` は元のまま。トレースの結果では省く）。最大 N 通り。順は決まっている（1 通り目は sig ごとに並びを逆にしたもの、あとは通し番号を種にした擬似乱数。重複・元の並びは含まない）

## 20. Round 37 で足したもの（桁あふれの警告・整数の `inst`・`eval` の `inst_name`。[案]）

- **警告 `E0332`**（`diagnostics`）: スコープの上限の数だと `#X`（`X` は sig・`+`・`&`・`-` だけの式）が整数の幅の最大値を超える（`for 8 Case` と 4 bits）。`#X` を使う式は桁あふれして真でも偽でもなくなる。意味は変えず、直し方（`N bits`）をメッセージに書く。`#` を使うコマンドのうち、上限が超えるものだけに付く（`E0330` のあと）
- **警告 `E0333`**（`diagnostics`。Round 44。bugs.md の O5）: 「反例なし」（`status` が `ok`）の `check` が、整数の演算（`plus`・`minus`・`mul`・`sum`）や、幅に入らない整数のリテラル（Round 78。B61）が桁あふれするインスタンスを数えない（`overflow = reject`）せいで、反例を見落としているかもしれない。幅を 1 つずつ上げて（`bits` の 2 つ先まで。桁あふれは数えないまま）解き直し、反例が出た最小の幅 `N bits` をメッセージに書く。意味は変えない（`status` は `ok` のまま）。`diagnostics` の先頭に付く。`--no-overflow-check`（MCP は `no_overflow_check: true`。Round 45。`--no-vacuity` では止まらない）で確認を止められる。`option overflow = wrap`・整数の演算なし・`--next` のときは確認しない。確認の上限は決定的（Round 45）: もとの検査の節の数が 40 万を超えたら確認しない。確認の求解 1 回は衝突 5000 回までで、決着しなければ何も言わない。ただし幅を上げた回路が上限（E0901）に当たって確認ができなかったときは、確かめようとした幅と整数が占める原子の数を書いた警告 `E0333`（「確かめられませんでした」。Round 62）を付ける（時間でなく数で打ち切るので、同じ入力なら機械の速さにかかわらず同じ警告になる。利用者の `--timeout` は外側の上限）
- **警告 `E0902`（後処理の途中停止。Round 44。bugs.md の O3）**: `--timeout`（MCP は `timeout_seconds`）の期限が、反例・例を見つけたあとの後処理（自己検査・`witness`・`subterms` の評価）の途中で来たら、判定（`status`）は変えずに、反例・例（`result`）と、警告 `E0902`（「後処理を途中で止めました」）を返す。省いた部分（`witness`・`subterms` など）は結果にない。評価器は、量化の変数を使わない式（内包表記・`sum`・量化など）の値を状態ごとに 1 回だけ求めて使い回す（結果は変わらない）
- **`uso800 eval --json`**（と `--expr`・`--table` の値）: 値の原子（`value.tuples[][]`）に `inst_name`（`inst` で名前をつけた原子の名前。なければ省く）を足した。`id`・`label` はこれまでどおり。MCP の `eval`（`explain` の式の評価）にも付く（Round 42。`check` の結果の `inst` の名前を引き継ぐ）
- **`--inst-from`**: `fields` の値に JSON の整数を書ける。`inst` の整数の値（`size = `t1 -> 3`）になり、結果の関係のタプルには整数の原子（`3`）が出る。コマンドの整数の幅の外は `E0360`（自動で付けるときは、幅に入るコマンドが 1 つでもあれば、入らないコマンドにだけ付けずに警告 `E0377`。Round 60）

## 21. Round 48 で足したもの（`eval` の打ち切りの表示。[案]）

- **`uso800 eval --expr … --json`**: トップレベルに `max_tuples`（この評価で使った組の数の上限。`--max-tuples N`。既定 200）と `hint`（集合の値を上限で省いたときだけ文字列。省いていなければ `null`）を足した。省いたかどうかは、これまでどおり `value.truncated`・`value.count`（全部の組の数）・`value.omitted`（省いた数）で分かる。`hint` は「全部で N 組あるが M 組で省いた。`--max-tuples N` 以上を付ける」の 1 文
- **`uso800 eval --table NAME --json`**: `table` に `max_tuples` と `truncated_rows`（関数の値を上限で省いた行の数。`pred` は常に 0）を足した。各行の `value`（関数）の `truncated`・`omitted` はこれまでどおり
- MCP の `eval` は、同じ上限を入力の `limits.max_tuples`（既定 400）で決める。出力の形は変えていない

## 22. Round 112 で足したもの（表明を破る原子の件数 `violators`。[決定]）

- **`violators`**（`ResultJson` のトップレベル。`uso800 check --violators` で反例が出た結果だけ。付けなければ、これまでの JSON と 1 バイトも変わらない）: 表明が外側 `all x: S | …`（`{ }` で 1 つだけ囲んでもよい。変数が複数・`disj` もよい）の形のとき、見つけた反例の上で `{ x: S | not (本体) }` を評価器で評価した値。時相のインスタンスは状態 0。
  - `available`（`bool`）: 数えられたか。`false` のとき `reason`（日本語）・`reason_en` だけが付き、ほかのキーは出ない（外側が `all` でない・量化子に多重度か `seq` がある・モジュールから来た表明・`check inductive` など・評価できなかったとき）
  - `vars`（`[string]`）: 量化子の変数の名前
  - `domain`（`string`）・`total`（`int`）: 変数が 1 つのときだけ。定義域 `S` のソースの文字列と、その原子の数
  - `count`（`int`）: 破る原子（変数が複数なら組）の数
  - `tuples`（`[[AtomRef]]`）: 破る原子（組）。原子の番号の順。上限 200。`AtomRef` は `eval` の値と同じ（`id`・`label`・あれば `inst_name`）
  - `truncated`（`bool`）・`omitted`（`int`）: 上限で省いたか、省いた数
- MCP は変えない（入力に `violators` は足さない。結果 JSON の形は同じなので、足すのは入力だけでよい。呼び手は `eval` で同じ式を評価できる）。
- `--brief` と `--inst-from` の「事実で束縛」の行は、表示だけの層で、JSON には足さない（数は `bounds.inst.sigs`・`bounds.inst.fields` の長さと、仕様の sig・欄の数）。
