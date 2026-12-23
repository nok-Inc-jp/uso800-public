# uso800 と実装のずれ: トレースの検査（I2）とテストの生成（I1） 草案（Round 12）

状態: 草案。この文書の項目は、書いた時点ではすべて [案] でした。Round 27 の棚卸し（docs/decisions.md の「Round 27」の表。r12・r13・r14・r17・r19・r20 の該当項目）で確定したものは [決定] と読みます。各章の「[案] と、確認したいこと」の節は経緯の記録です。実装と食い違っていた所は、2026-11-30 に実装に合わせて直しました。
Round 12 の「実装とつなぐ部品」（docs/spec/lean4.md の 3 章の I1・I2）の実装です。
Round 13 で、一部の値だけを記録したログ（**部分ログ**）を扱えるようになりました（8 章）。

ねらいは、Rust・TypeScript など**他の言語で書いた実装**と `.uso` の仕様のずれ（実装の矛盾）を見つけることです。
仕様の「嘘」（`uso800 check`）に対して、こちらは実装の「嘘」を探します。

| 部品 | コマンド | 向き |
|---|---|---|
| I2 トレースの検査 | `uso800 trace <file.uso> <log.json>` | 実装 → 仕様。実装の動きのログが、仕様で許されるかを調べる |
| I1 テストの生成 | `uso800 testgen <file.uso>` | 仕様 → 実装。仕様から、実装を試すケースを作る |

どちらも **SAT を使わずに調べられる部分は評価器で直接調べます**（ログの値はすべて与えられているので、速く、説明もしやすい）。
`testgen` だけが、ケースを見つけるのに SAT（`run --next` と同じ仕組み）を使います。
2 つは**同じログの形**で話すので、`testgen` のケースを実装で再生し、実装が出したログを `trace` に渡せば、往復で確かめられます。

```text
   仕様 order.uso ──testgen──▶ ケース（accept / reject）──▶ 実装で再生 ──▶ 実装のログ
        ▲                                                                       │
        └────────────────────────────── trace ◀─────────────────────────────────┘
```

## 1. ログの形

JSON のオブジェクト 1 つ。実装が書きやすいことを優先して、atom の名前は**実装が自由に付けます**（`o1`・`order-17` など）。

```json
{
  "sigs":   { "Order": ["o1", "o2"], "Item": ["i1"] },
  "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
  "states": [
    { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]], "refunded": [] },
    { "status": [["o1", "Paid"],   ["o2", "Unpaid"]], "refunded": [] }
  ],
  "actions": [ { "name": "pay", "args": { "o": "o1" } } ]
}
```

| キー | 意味 |
|---|---|
| `sigs` | `var` でない sig の所属: `{ sig の名前: [atom の名前, …] }`。全状態に効く。子の sig の atom は、親にも入る |
| `static` | 状態によって変わらないフィールド: `{ フィールド名: [タプル, …] }` |
| `states` | 状態の列（1 つ以上）。各状態は `var` のフィールドと `var sig` の所属を書く。**省略した `var` のフィールドは空**。全体を省くと、空の状態 1 つ（構造だけの仕様のインスタンスに使う） |
| `actions` | 省略できる。あれば遷移の数（状態の数 − 1）と同じ長さ。`i` 番目は状態 `i` → `i+1` の action。`null` は「指定なし」 |
| `bits` | 整数のビット幅（1〜32 の整数。既定 4。整数を使う仕様だけ。範囲の外・整数でない値は **E0701**） |
| `unobserved` | 全状態で記録しないフィールド・`var sig` の名前の配列（Round 13。**8 章**）。値に `null` を書くと、その場所だけ「未知」 |
| `id`・`kind`・`expect`・`reason`・`reason_en`・`description`・`name`・`attempt`・`violates`・`failed_guards`・`single_term`・`guard_kind`・`comment`・`schema_version` | メタ情報。`testgen` のケースがそのまま渡せるように、読み飛ばす |

これ以外のキーは **E0701**（打ち間違いを見逃さないため）。

### 名前の付け方

- **タプルは持ち主から**: フィールド `status: one Status` の 1 行は `["o1", "Paid"]`（持ち主, 値）。矢印の型のフィールドも、持ち主を先頭にした全部の列（`Net.inflight: Node -> Node` なら `[net, 受け手, 送り手]`）。タプルの長さが合わないと **E0704**
- **`enum` の値と `one sig` は名前で書ける**: `"Paid"`・`"Admin"`。`sigs` に書く必要はない（書かなければ、sig の名前の atom が自動で 1 つできる）。`one sig` の atom に別の名前を付けたいときは `sigs` に 1 つだけ書く（その名前と、sig の名前のどちらでも参照できる）。`enum` の値は `sigs` に書けない（**E0702**）
- **atom は `sigs`（か各状態の `var sig`）に書く**: タプルに出てくる atom が宣言されていないと **E0703**。1 つの atom を別の階層の sig（`Order` と `Item` など）に入れると **E0703**。`one sig`・`enum` の値を `--inst-from` の書き方（`@Name`）でログに書くと E0703 になり、メッセージが「ログでは `@` を付けずに書く」と案内する（Round 70。判定は変えない）
- **同じ名前のキー**: フィールドと sig が同じ名前なら、フィールドは `Owner.name`、`var sig` は `sig:Name` と書く。複数の sig に同じ名前のフィールドがあるときは `Owner.name`（裸の名前の E0702 は、書ける形を候補に並べる。Round 50）
- **書き場所**: `var` のフィールドは `states` に（`static` に書くと **E0702**）。`var` でないフィールドは `static` に。持ち主が `var sig` のフィールドのように、状態によって変わりうるフィールドは、`states` に書く（`static` に書くと全状態に効く）。`var` でない sig を `states` に書くのは **E0702**。`static` に sig（`sig:Name`）を書くのも **E0702**（黙って無視はしない）
- **`var sig`**: 各状態に `"Session": ["s1"]` の形で所属を書く。トップレベルの `sigs` に書くと全状態に足される
- **整数**: JSON の数（`["x", 3]`）。`bits` の範囲外は **E0704**。**文字列**（`String`）: `{"str": "text"}`。仕様に出てくる文字列リテラルだけが atom になる（**E0704**）
- **`actions` の要素**: `{ "name": "pay", "args": { "o": "o1" } }`。`name` は仕様の action の名前か `"stutter"`。`args` は引数名 → atom（`set` の引数は atom の配列）。書かなかった引数は、範囲から全部試す。仕様にない名前・引数は **E0702**、長さの不一致は **E0705**

状態が 5000 を超える、原子が 4096 を超える（整数・文字列の原子を含む）と **E0706**。

## 2. トレースの検査（I2）

### 調べること

状態 `0..n-1` と遷移 `t → t+1`（`t < n-1`）の順に調べる。

1. **各状態**: 構造の制約（sig の数・継承・`abstract`・`one`/`lone`/`some`、フィールドの型と多重度）、すべての `invariant`
2. **状態 0**: `init`
3. **各遷移**: 仕様のどれかの action（引数・本体の更新・フレーム込み）か stuttering で説明できること（`option stutter = off` なら stuttering は不可）
   - ログに `actions[t]` があれば、その action（と書かれた引数）に限って調べる。なければ、全 action と、引数の全部の組を試す
   - 仕様に action が 1 つもなければ、遷移は自由（何も調べない）

意味は `uso800 check` と同じ評価器で決まる（`docs/spec/grammar.md` の 3.6・10 章。フレームは行単位で、触れていない `var` の値は変わらない）。

### 有限のログの扱い

- **活性は調べない**（`eventually`・`until` を含む assert などの「いつか起きる」。ログは有限なので確かめられない）。結果の `not_checked` に書く
- 最後の状態から先の遷移も調べない
- 時相演算子を含む `invariant`・`init` は、**最後の状態が無限に繰り返される**（stuttering で延ばす）ものとして評価する
- `assert` は調べない（仕様自身の性質。`uso800 check` の仕事）
- **操作の発生**（`ship[o]`。Round 26。[grammar.md の 21 章](grammar.md)）を `invariant`・`init` に書ける。発生は「遷移が操作の本体とフレームを満たすか」で決まり、**ログの `actions`（操作の名前）は使わない**（`actions` を書いても省いても、発生の式の値は同じ。ログの `actions` は、遷移の説明を探す範囲を絞るだけ）。1 つの遷移が複数の操作の発生になりうるのは `check` と同じ。**最後の状態の遷移は、最後の状態が自分に戻る（stuttering で延ばす）ものとして読む**ので、最後の状態の発生は、何も変えない遷移を満たす操作（本体が何も変えなくてよいもの）だけが真。部分ログ（未知を含む）でも同じ意味（SAT の翻訳も同じ式）。`invariant PaidFirst { all o: Order | ship[o] implies once pay[o] }` のように書くと、ログが「支払いなしの出荷」を含むとき `invariant` のずれとして出る

### ずれの報告

`status` が `diverges` のとき、**最初のずれ**（時間の順。遷移 `t → t+1` は状態 `t+1` より先）を `result.divergence` に、
2 つ目以降を `result.later`（最大 5 件）と `later_count` に出す。`kind` は次のとおり。

| `kind` | 場所 | 理由 |
|---|---|---|
| `init` | 状態 0 | `init` が偽（`span` に `init` の位置） |
| `invariant` | 状態 `t` | `invariant NAME`（名前がなければ `1番目の invariant`・`2番目の invariant` のように、仕様に書いた `invariant` を 1 から数える）が偽。`name` は `invariant NAME`、`checked.invariants` にも同じ名前が並ぶ |
| `structure` | 状態 `t` | 構造の制約の違反（メッセージに、ログの名前で書かれた理由） |
| `transition` | 遷移 `t → t+1` | どの action でも（許された stuttering でも）説明できない |

構造に違反した状態では、`init`・`invariant` は調べない（意味のない二次的な違反を出さないため）。

**遷移のずれ**には、`candidates`（候補の action ごとに「なぜ合わないか」。近い順）と、`changes`（状態の変わった値）が付く。
候補は、その action を実行する**もっとも近い引数の割り当て**（偽の数が最小）で、次の `verdict` のどれか。

| `verdict` | 意味 |
|---|---|
| `guard_failed` | ガード（`'` を含まない連言）が偽。`failed_guards` に式と位置。偽の連言が全称の量化 `all x: S | body` のときは、`body` が偽になる原子を `false_for`（`vars`・`atoms`・`more`。多くても 5 件。Round 62）に付け、メッセージにも `（偽になる s: S2）` と書く |
| `update_failed` | ガードは真だが、次の状態が更新（`'` を含む連言）と合わない。`failed_updates` に式と位置。更新の整数の演算がログの `bits` の幅から桁あふれして、式の値が決まらない（偽ではなく「決まらない」）ときは、その式を `overflowed_updates` にも入れ、`message` に桁あふれのことと直し方（`bits` を上げる・途中の積が収まる形に直す）を足す（Round 77。B60。なければ `overflowed_updates` は出ない） |
| `frame_violated` | 本体は満たすが、触れていないはずの行が変わった。`frame` に、勝手に消えた・増えたタプル。メッセージの終わりに、自由に変えたい `var` は操作の中で `x' in T` のように触れれば枠から外れる、と添える（Round 116） |
| `args_invalid` | ログの引数が宣言の範囲の外（`bad_args`） |
| `no_arguments` | 引数の範囲が空で、実行できる引数がない |
| `stutter_changed` | stuttering ではない（状態が変わっている） |
| `stutter_forbidden` | 何も変わっていないが、`option stutter = off` |

ガードが偽でも更新・フレームも合わないときは、メッセージにあわせて書く。`name` は、いちばん近い候補（`cancel[o = o1]`）。
ログが `actions` で action を指定していたときは `given_action` に入り、`candidates` はその action だけになる。

### 引数の組の上限（Round 117。[決定] r114-001・r114-002）

ログに引数が書かれていない遷移では、評価器は、書かれていない引数の定義域の直積を総当たりで数え上げる（`assign_params_with`）。整数の定義域は `2^bits` 個なので、
引数 k 個なら `2^(bits×k)` 組になる（k=3・7 bits で約 200 万組、測定は `docs/research/22-speed-measurements.md`）。**遷移ごとに、総当たりの前に組の数を数え、上限を超えたら断る。**

- **数え方**: 試す action ごとに「固定されていない引数の定義域の大きさの積」を求めて足す。試す action は、ログの `actions` に action が書かれていればその 1 つ、`actions` がなければ仕様のすべての action（`stutter` は引数がない）。
  `args` に書かれた引数は固定（数に入れない。全部書けば 1 組）。`disj` は考えない（多めに数える）。定義域が前の引数に依る・`set`・`seq` の引数があるときは、数え上げを上限を超えたところで止めて数える（この場合は「上限より多い」と言う）
- **上限**: 既定 **1048576（2^20）**。`uso800 trace --max-assignments N`（1〜4294967295。MCP の `trace_check` は `max_assignments`）で変える。超える（`>`）ときだけ断る
- **断り方**: status **`resource_limit`**・診断 **E0903**（エラー）・終了コード 3（`E0901` と同じ）・`result` は `null`。メッセージ（日本語と英語）は、遷移の番号・組の数・上限・action ごとの内訳と、直し方（ログの `actions` に引数を全部書く、ログの `bits` を下げる、`--max-assignments N` で上限を上げる）。ログのどの遷移が最初に超えたかを言う
- **範囲**: `trace`（ITF を含む）、部分ログ（8 章。埋めたログの検算）、並行のログ（9 章。並べ方を探す前半の検査）は、同じ上限が掛かる。`testgen`・`simulate` は、自分が作ったログ（引数が全部書いてある）の検算なので掛からない
- **判定は変えない**: 上限の下の遷移は、これまでと同じ結果（評価器の最適化 [引数の定義域の評価を引数ごとに 1 回にして使い回す] も、結果 JSON・どの組が報告されるかを変えない）

## 3. 結果 JSON（`trace`）

`docs/spec/counterexample-json.md` の結果 JSON と同じ外側（`schema_version`・`tool`・`source`・`command`・`status`・`bounds`・`diagnostics`・`result`）。
`stats` は持たない（SAT を使わないため。`tool.solver` は `"none"`）。

```json
{
  "schema_version": "0.1",
  "tool": { "name": "uso800", "version": "0.1.1", "solver": "none" },
  "source": { "file": "examples/order.uso", "sha256": "…" },
  "command": { "index": null, "kind": "trace", "name": null },
  "status": "diverges",
  "bounds": { "scopes": { "Status": 4, "Item": 1, "Order": 2 }, "exact": [], "steps": 6, "bits": 4, "complete": false },
  "diagnostics": [],
  "result": {
    "checked": { "states": 6, "transitions": 5, "init": 1, "invariants": [], "actions_given": false,
                 "stutter_allowed": true, "structure": true },
    "not_checked": [ { "code": "liveness", "message": "…", "message_en": "…" },
                     { "code": "after_last_state", "message": "…", "message_en": "…" } ],
    "divergence": {
      "kind": "transition", "state": 2, "transition": { "from": 2, "to": 3 },
      "name": "cancel[o = o1]",
      "message": "遷移 2→3: 仕様のどの action（stuttering を含む）でも説明できません。もっとも近い cancel[o = o1]: ガードが偽です: `o.status in Unpaid + Paid`",
      "message_en": "…",
      "candidates": [
        { "action": "cancel", "args": { "o": ["o1"] }, "verdict": "guard_failed",
          "failed_guards": [ { "expr": "o.status in Unpaid + Paid", "span": { "file": "…", "line": 28, "col": 3, "end_line": 28, "end_col": 27 } } ],
          "failed_updates": [], "frame": [], "bad_args": [], "assignments_tried": 2, "message": "…", "message_en": "…" }
      ],
      "changes": [ { "relation": "status", "owner": "Order", "removed": [["o1", "Shipped"]], "added": [["o1", "Cancelled"]] } ]
    },
    "later": [ { "kind": "transition", "state": 4, "…": "…" } ],
    "later_count": 1
  }
}
```

- 遷移のずれ（`kind` が `transition`）のときは、`result.allowed`（ずれた遷移の手前の状態で仕様が許す操作。11.1 節）も付く。ずれが 1 つだけなら `later` のキーは出ない（`later_count` は 0）
- 原子の名前は、すべて**ログに書かれた名前**（実装が見て分かる名前）
- `bounds` はログの大きさ: `scopes` はログに出てくる最上位 sig の原子の数（状態の最大）、`steps` は状態の数。`complete` は常に `false`
  （「このログについて」「この種類の検査について」の結果で、実装全体の正しさの証明ではない）
- `status`:

| `status` | 意味 |
|---|---|
| `conforms` | ずれなし（調べた範囲で、ログは仕様で許される） |
| `diverges` | ずれあり |
| `invalid_log` | ログが読めない・仕様の名前と合わない（`diagnostics` に **E0701〜E0706**。ログの JSON の位置が文言に入る。`span.file` はログのファイル名） |
| `unsupported` | 評価器が扱えない式がある（**E0390**） |
| `resource_limit` | 未知を含むログ（8 章）が大きすぎる・ソルバーが結論を出せない（**E0901**）。1 つの遷移で試す引数の組が `--max-assignments`（既定 2^20）を超える（**E0903**。2 章） |
| `timeout` | `--timeout`（Round 25）の時間の上限に達して、**決着がつかなかった**（**E0902**）。ずれなしとも、ずれありとも言えない（「ログが仕様どおりか未判定」）。未知を含むログ（8 章）だけで起こる（未知のないログは SAT を使わないので、時間の上限は効かない）。詳しくは 8.9 |
| `internal_error` | uso800 自身の誤り（**E0900**） |

### 診断コード（ログの誤り）

| コード | 意味 |
|---|---|
| `E0701` | ログの JSON の形が違う（JSON として読めない、オブジェクトでない、知らないキー、値の型が違う） |
| `E0702` | 仕様にない名前（sig・フィールド・action・引数）、書き場所が違う（`var` のフィールドを `static` に、など） |
| `E0703` | atom の宣言の矛盾（宣言されていない、別の階層の sig に入っている、`one sig` の名前とぶつかる） |
| `E0704` | タプルの長さ、整数・文字列の値が合わない |
| `E0705` | `actions` の長さ・形が合わない |
| `E0706` | ログが大きすぎる |

## 4. テストの生成（I1）

`uso800 testgen` は、仕様から**実装のテストケース**を、上のログと同じ形で出す。ケースは `accept`（実装が受け入れなければならない）と
`reject`（実装が拒まなければならない）。仕様に `action` があるかで 2 つに分かれる。

### 状態遷移の仕様（`action` がある）

- **accept（`kind: "trace"`）**: 仕様で到達できるトレース（`init` から action を重ねたもの）。**action だけの道**（stuttering を数えない）で、
  長さは `--steps K`（状態の数。既定 4）。`--next` と同じ「いまと違う解だけを許す節」で、対称性を除いた**本質的に違うもの**を `--count N`（既定 3）個まで。
  各ケースに `actions`（各ステップがどの action・引数か）が付く。頼んだ長さの道がなければ、短い長さに落とす（`bounds.steps_used`）。
  **操作の列が互いに違うもの**を先に選ぶ（Round 33）: 見つけたトレースごとに「どの遷移でどの操作を満たすか」の組を禁じる節を足して解き直し、尽きたら（`--count` に足りなければ）状態が違うだけのものを足す。`--cover` で同じ操作を含むトレースが似通っていた問題（15 本で操作の列が 2 通りしかなかった）への対処。違いは網羅の表の `distinct_sequences`・`min_distance`・`mean_distance`（下）で数える
- **reject（`kind: "step"`）**: accept のトレースの状態で、**ガードが偽になる action と引数の組**。「実装は、この状態でこの操作を拒まなければならない」。
  ケースは、その状態までのログ（`states`・`actions`）と、拒むべき操作 `attempt`、偽になったガードの式 `failed_guards`。
  action ごとに `--rejects M` 個（既定 2）まで。**ガードの項ごとに選ぶ**（Round 33）: ガード（最上位の連言の、`'` を含まない項）のうち、**ちょうど 1 つの項だけが偽**（ほかの項は真）の操作と引数を、項ごとに 1 件ずつ順に（状態を読む項を先に、2 周目…）選び、上限が残れば 2 項以上が偽のものを足す。`--single-term` なら 1 項だけ偽のものだけを出す。accept のトレースの状態にそういう候補がない項は、「どこかの状態でその項だけが偽になる」トレースを SAT で探して前置きにする。見つからない（このスコープ・長さの範囲で、ほかの項や `invariant` から、その項が必ず成り立つ）項は `skipped` に理由を書き、`reject_coverage` で `unfalsifiable`（時間切れなら `unconfirmed`）にする。状態の短いものを優先する

reject は「ガード（`'` を含まない連言）が偽」の操作だけを選ぶので、そのガードが偽なら、本体は必ず偽（実装が許してよい理由がない）。
引数が範囲の外（存在しない atom を渡す）のケースは作らない。

### 構造だけの仕様（`action` がない）

- **accept（`kind: "instance"`）**: 構造の制約と `invariant`（`init` があれば `init`）をすべて満たすインスタンス（`run` と同じ探索）。本質的に違うものを `--count N` 個まで
- **reject（`kind: "instance"`）**: **`invariant` を 1 つだけ破り、ほかの制約はすべて満たす**インスタンス（`invariant` ごとに 1 つ。「実装の検証はこれを拒まなければならない」）。
  `violates` に名指しした invariant（`invariant NoRoleCycle`）。破れない（ほかの制約から導かれる、またはこの範囲が小さすぎる）ものは、
  `skipped` に理由を書いて飛ばす

### ケースの形

```json
{
  "id": "reject-1", "kind": "step", "expect": "reject",
  "reason": "状態 1 で action pay[o = Order$0] を実行しようとしても、ガード `o.status = Unpaid` が偽です。実装はこの操作を拒まなければなりません",
  "reason_en": "…",
  "sigs": { "Order": ["Order$0"], "Item": ["Item$0"] },
  "static": { "items": [["Order$0", "Item$0"]] },
  "states": [ { "status": [["Order$0", "Unpaid"]], "refunded": [] },
              { "status": [["Order$0", "Paid"]],   "refunded": [] } ],
  "actions": [ { "name": "pay", "args": { "o": "Order$0" } } ],
  "attempt": { "name": "pay", "args": { "o": "Order$0" } },
  "failed_guards": [ "o.status = Unpaid" ],
  "single_term": true, "guard_kind": "state"
}
```

atom の名前は `Sig$k`（`one sig` と enum の値は sig の名前）。ケース全体がそのままログとして `trace` に渡せる（メタ情報のキーは読み飛ばす）。

- accept のケースは、そのまま `trace` に渡すと `conforms`（実装が同じ動きをすれば、実装のログも `conforms`）
- reject（`step`）のケースは、拒むべき操作の**前**までのログ。そのまま `trace` に渡すと `conforms`。実装が操作を**受け入れて**しまったときのログ
  （状態を 1 つ足し、`actions` の最後に `attempt` を足したもの）は、`trace` で `diverges`（その遷移で `guard_failed`）になる
  （core の `replay_reject_step` がその再生用のログを作る。テストが使う）
- reject（`instance`）のケースは、そのまま `trace` に渡すと `diverges`（`invariant` で、名指しした 1 つだけ）

### 出力の外側と「どこまで調べたか」

```json
{
  "schema_version": "0.1", "tool": { … "solver": "batsat" }, "source": { … },
  "command": { "index": null, "kind": "testgen", "name": null },
  "status": "ok",
  "bounds": { "scopes": { "Status": 4, "Item": 2, "Order": 2 }, "exact": ["Status"],
              "steps": 4, "steps_used": 4, "bits": 4, "count": 3, "exhausted": false, "complete": false },
  "diagnostics": [],
  "summary": { "mode": "state_machine", "accept": 3, "reject": 8, "skipped": 0 },
  "cases": [ … ],
  "skipped": [ { "what": "invariant B", "reason": "…", "reason_en": "…" } ]
}
```

- `bounds`: スコープ（`--scope N`: 最上位 sig ごとの原子の数の上限。既定 2）、頼んだ長さ `steps` と実際の長さ `steps_used`、`count`（accept の上限）。
  `exhausted` は、**accept がこれで尽きたか**（本質的に違うものがもうない）。`false` は個数の上限で止めたことを表す。`complete` は常に `false`
- `status`: `ok` / `unsat`（この範囲に accept が 1 つもない = 仕様が矛盾している可能性。`uso800 check` の `unsat` と同じ読み方）/ `unsupported` / `resource_limit` / `timeout`（`--timeout`。Round 25。下の注）/ `internal_error`
- **`--timeout`（Round 25。[案]）**: 生成全体で 1 つの期限（翻訳の前から数える）。accept を 1 つも出せずに上限に達したら status `timeout`（E0902。終了コード 3。
  短い長さに落とすことも、`unsat` と言うこともしない）。accept を数え上げている途中で上限に達したら、出せた分を出し、`bounds.timed_out: true`・`bounds.exhausted: false`
  と警告 E0902 を付ける（終了コード 0。`--format itf` では標準エラーに警告）。reject（invariant を 1 つだけ破るインスタンス）を探す途中の時間切れは、「ない」と言わず、
  その reject を `skipped`（理由に「時間の上限」）に入れて `bounds.timed_out: true` にする。`--timeout` を付けなければ `timed_out` のキーは出ない
- **出す前の自己検査**: accept は、出力と同じ JSON にして読み直し、`conforms` になること。reject は、期待どおりのずれになること
  （`step` は再生した遷移でだけずれる、`instance` は名指しした invariant だけが破れる）。食い違えば `internal_error`（翻訳器か変換の不整合）

### 網羅の指定と表（`--cover`。Round 31。[案]）

`--count` で本質的に違うトレースを数え上げるだけでは、いつでも起こせる操作に偏り、出てこない操作がある（実際のソフトウェアの 100 件では、ある操作が 0 回だった）。そこで、**指定した操作を必ず含むトレース**だけを作れるようにした。

- `uso800 testgen FILE --cover ACTION[,ACTION…]`（`--cover` は何度でも書ける）: accept のトレースは、指定したどの操作も、1 回以上含む。ケースの `actions` は各ステップを最初に合う操作に説明するが、ステップが複数の操作の本体とフレームを満たす（同じ状態の移り変わり。たとえば `rep' = pub` と `pub' = rep` が `rep = pub` の状態でどちらも何も変えない）ときは、`--cover` で指定した操作に説明を寄せる（Round 43。以前は、指定した操作を含むトレースがあるのに先の操作に説明されて、E0381 になった）。各遷移を「操作 `a` の本体とフレームを満たす」ゲートにして、`or (遷移 t) a` を操作ごとの制約に足す。`--steps` が足りない（前置きの操作に必要な長さがない）と、トレースがなく、警告 `E0381`（status は `unsat`）。状態遷移の仕様だけ。操作の名前が仕様になければ使い方の誤り（`E0380`。終了コード 64）
- 同じ遷移が複数の操作の本体を満たすとき、ログの `actions` に書く操作は、評価器が説明した 1 つ。表は、ログに書いた操作を数える
- **網羅の表**（`--cover` の有無によらず、状態遷移の仕様の結果に付く）: `coverage { cases, actions: [{ name, occurrences, cases, required }], cover?, unmet? }`。`occurrences` は accept のトレース全部での延べ回数、`cases` はその操作を 1 回でも含むトレースの数、`required` は `--cover` の操作か。`unmet` は、指定したのにどれかのトレースにない操作（あれば `E0381`）。CLI の表示は「網羅の表（accept のトレース N 本の中の、操作ごとの出現）」
- reject（拒むべき操作）の網羅（ガードの項ごとの拒否）は、Round 33 で作った（次の節）

### reject の網羅・操作の列の違い・トレースの形（Round 33。[案]）

- **ガードの項ごとの reject**: 結果に `reject_coverage { single, multi, state_terms, state_terms_covered, terms[] }` が付く（状態遷移の仕様で `--rejects` が 1 以上のとき）。`single` は 1 項だけ偽の reject の数、`multi` は 2 項以上が偽の数。`terms[]` は操作ごと・ガードの項ごとの行で、`action`・`term`（ソースの式）・`kind`（`state` = 状態の `var` を読む項、`arg` = 引数と静的な値だけを見る項）・`rejects`（その項だけが偽の reject を出した数）・`status`・`reason`/`reason_en`。`status` は `covered`（出した）・`not_selected`（作れるが `--rejects` の上限で出さなかった）・`unfalsifiable`（この範囲では、ほかの項が真のまま、この項だけが偽になる状態がない。`skipped` にも入る）・`unconfirmed`（時間の上限などで確かめきれなかった）
- reject のケースに `single_term`（1 項だけ偽か）と `guard_kind`（`state`・`arg`・`multi`）が付く。`trace` は読み飛ばす。`kind: "arg"` は、引数が項の条件に合わないだけの拒否（実装が、そもそもその引数を受け取れない形のことが多い）、`state` は、状態が項の条件に合わない拒否
- **何が「意味のある」reject か**: 仕様の言葉だけでは決められない（`pos` のような状態の項が「出来事の形」を決める実装もある）。この区別は `kind`（`state`・`arg`）と `single_term` で絞れる範囲までで、実装ごとの判断は実装側の再生の道具が行う。実際のソフトウェア（ある事例の開発フロー）の再生では、`--rejects 100`（旧）は 1,414 件のうち 32 件が意味のある拒否（2.3%）、`--rejects 4 --single-term` は 56 件のうち 8 件（14%）だった
- **網羅の表の違いの数**: `coverage` に `distinct_sequences`（accept のトレースの操作の列が何通りか）・`min_distance`・`mean_distance`（2 本ずつの、操作が違う位置の数の最小・平均。長さが違えばその差も数える）を足した。accept が 2 本以上のときだけ
- **`--format trace`**（`testgen`。MCP の `format: "trace"`。action のある仕様だけ。構造だけの仕様は使い方の誤り。終了コード 64）: ケースを、`run --json` の `result.trace` と同じ形のトレースに直す。ケースは `id`・`kind`・`expect`・`reason`・`reason_en`・`failed_guards`・`single_term`・`guard_kind` と、`trace`（`static.atoms`・`static.relations`・`states[]`（状態 0 は `relations`、以降は `action`・`changes`）・`loop_to: null`）。reject は、拒むべき操作の手前までのトレースと、`attempt`（`{ name, args }`。引数の原子の id はそのトレースのもの）。ログの形（`sigs`・`static`・`states`・`actions`）のキーは持たないので、`uso800 trace` には渡せない（`trace` に渡すなら、ふつうの形で出す）。原子の id・表示名は `run` と同じ決まりで付ける（`Order$0`・`O0`。enum の値は `Status$Paid`）。`--json`・`--out FILE` はふつうの形と同じ。`simulate --cases FILE --cases-format log|trace`（既定 `log`）も同じ変換。後方互換: 付けなければ、これまでの形のまま

## 5. CLI・MCP

```text
uso800 trace   <file.uso> <log.json|-> [--json] [--plain] [--max-events N] [--max-search N]
                                       [--max-assignments N] [--next M] [--timeout SEC]
uso800 trace   <file.uso> --itf <trace.itf.json> [--map map.json] [--json] [--plain]   （12 章）
uso800 testgen <file.uso> [--count N] [--steps K] [--scope N] [--bits N] [--rejects M]
                          [--cover ACTION[,ACTION…]] [--single-term] [--format json|itf|trace] [--json] [--out FILE] [--plain] [--timeout SEC]
```

`<log.json>` に `-` を渡すと、標準入力から読む。`--max-events`・`--max-search` は並行のログ（9 章）、`--max-assignments` は 1 つの遷移で試す引数の組の上限（2 章の「引数の組の上限」）、`--next` は部分ログ（8.9）、`--itf`・`--map` は ITF（12 章）の入力。
`--timeout=SEC`・`--next=M` のように `=` でつなぐ書き方も受け付ける。仕様ファイルやログのファイルを読めないとき、知らないオプションを渡したときは、終了コード 64（仕様の中身の誤りの 2 とは別）。

`--next M`（部分ログの埋め方の列挙。8.9）と `--timeout SEC`（SAT の時間の上限。`docs/spec/mcp-cli.md` の 14 章。`trace`・`testgen`・`simulate`・`enabled` で使える。Round 25）は、
付けなければ挙動も出力も今までと同じ。

- **trace** の表示（遊び心あり）: ずれあり `0o0 実装の嘘はっけん！ 状態 3 → 4 は仕様で許されません`、ずれなし `実装は仕様どおりに動いています（状態 5 個・遷移 4 個を調べました）`。
  `--plain`: `不一致: 遷移 3→4`、`適合: ログは仕様で許されます（状態 5 個・遷移 4 個を調べました）`。どちらも「調べた範囲」と「調べていないこと」の行が付く。`--json` は結果 JSON
- **testgen** の表示: ケースの一覧（id・kind・内容）と、範囲の行。`--json` は全体を標準出力に、`--out FILE` は JSON をファイルに書く（`--json` なしなら表示も出る。`--json` と `--out` を両方付けると、ファイルに書くだけで標準出力には何も出さない）。`--rejects 0` で reject を出さない。`--format itf` は 12 章
- 終了コード: `trace` は 0 = ずれなし、1 = ずれあり、2 = 仕様かログの誤り・未対応（`invalid_log`）、3 = 上限（`resource_limit`・`timeout`）、64 = 使い方の誤り、70 = 内部エラー。
  `testgen` は 0 = ケースを出した、1 = accept が 1 つもない（`unsat`）、2 = 仕様の誤り・未対応、3 = 上限（`timeout` も）、64 = 使い方の誤り、70 = 内部エラー
- **MCP**: `trace_check`（`source`/`path` + `log`/`log_path`）と `testgen`（`source`/`path` + `count`・`steps`・`scope`・`bits`・`rejects_per_action`）。
  どちらも出力は `{ schema_version, ok, status, result, diagnostics, errors }`（`result` は上の結果 JSON）。仕様のエラー・ログのエラー・使い方の誤りは通常の出力。
  入力の上限（`count` ≤ 20、`steps` ≤ 30、`scope` ≤ 6）を決めてあり、**ケースはログとして読めなくなるので切り詰めない**。`trace_check` のログ（`log_path` で渡すファイル）は 8 MiB まで
- `uso800-wasm`（ブラウザ版）には入れていない

### 実装側の使い方（例）

1. `uso800 testgen order.uso --out cases.json` でケースを作る
2. 実装のテストが `cases[]` を読み、`accept` / `trace` は `actions` どおりに実装を動かして、実装の状態をログの形で書き出す
   （`states` は実装の状態を `var` のフィールドの値に写したもの）
3. `uso800 trace order.uso impl-log.json` で `conforms` を確かめる
4. `reject` / `step` は、`states` の最後の状態まで実装を進めてから `attempt` の操作を呼び、**拒否されること**を確かめる
5. `reject` / `instance` は、実装の検証（バリデーション）にかけて、**拒否されること**を確かめる

実装が本番のログ（イベントの列）を出せるなら、状態への写し方（抽象化関数）を書いて、本番のログをそのまま `trace` に渡せる。

## 6. 限界

- **有界・有限**: `testgen` は、スコープ（`--scope`）・長さ（`--steps`）・個数（`--count`）の範囲で出す。`trace` は渡されたログについてだけの話で、実装全体の正しさの証明ではない
- **活性は調べない**（`eventually` など）。最後の状態から先も調べない
- **部分的なログ**（一部の変数だけ）: **省いた `var` のフィールドは「空」と読む**（「未知」ではない。書き忘れが黙って未知にならないため）。
  記録していない値は、`null` か `unobserved` で「未知」と書く（Round 13。**8 章**）。未知を含むログは SAT で調べるので、状態は 200 個まで・
  ずれは最初の 1 か所だけ・atom はログに書いたものだけ（8.6 節）
- **並行・分散の実装**: `states` のログは 1 つの全順序（スナップショットの列）を前提にする。ノードごとのログ（`nodes`）は、各ノードの順序と分かっている前後関係を守る全順序のうち仕様で許されるものを探して調べる（Round 14。**9 章**）。ただし各出来事は 1 つの瞬間（原子的）として扱い、時刻の区間による線形化可能性（invoke / response の重なり）は扱わない
- **reject（`step`）はガードが偽のものだけ**: 引数の範囲の外、ガードは真だが更新が矛盾する（実行できない）操作、`invariant` を壊す操作は作らない。
  ガードを持たない action（本体がすべて `'` を含む）には reject が出ない
- **reject（`instance`）は `invariant` の違反だけ**: 構造の制約（多重度など）の違反のケースは作らない。`init` の違反も作らない
- 状態を実装の変数に写す（抽象化関数を書く）のは、実装側の仕事
- 評価器が扱えない式・大きな `set` の引数（範囲が 16 を超える）は `unsupported`

## 7. [案] と、確認したいこと

この草案で決めたことは、すべて [案] です（推奨の案で進めた）。

1. コマンド名 `trace`・`testgen`、MCP のツール名 `trace_check`・`testgen`
2. ログの形（`sigs`・`static`・`states`・`actions`、タプルは持ち主から、`one sig`・enum は名前、`var sig` は各状態に、整数は JSON の数、文字列は `{"str": …}`、メタ情報のキーは読み飛ばし）と、省略の意味（省いた `var` は空）
3. `status`（`conforms`・`diverges`・`invalid_log`）、診断コード **E0701〜E0706**、結果の `divergence`（`kind`・`candidates`・`verdict`）と、有限のログの意味（活性は調べない、最後の状態は繰り返す）
4. ケースの `kind`（`trace`・`step`・`instance`）、`expect`、reject の `attempt`・`failed_guards`・`violates`、accept は action だけの道、`--scope` の既定 2・`--steps` の既定 4・`--count` の既定 3・`--rejects` の既定 2
5. `testgen` の `status` に `unsat`（accept が 1 つもない）を足し、終了コード 1 にしたこと
6. 「ガードが偽の操作だけを reject にする」「invariant 違反だけを reject にする」範囲（6 章）。拡げるなら、別の reject（範囲外の引数・init・構造）を足す

## 8. 部分ログ（Round 13）

実装は、仕様の `var` のフィールドや `var sig` のすべてを記録できるとは限らない（ログに出しているのは一部の値だけ）。
そこで、**記録していない値を「未知」と書き**、未知の値をうまく埋めると仕様どおりになるかを調べる（TLA+ のトレース検証と同じ考え方）。
Round 13 の決定: 未知は `null`、全状態で記録しないものは `unobserved`、**省略は今までどおり「空」**（`docs/decisions.md`）。
以下の細部（結果の形・診断・上限・表示）は [案] です。

### 8.1 書き方

```json
{
  "sigs": { "Order": ["o1", "o2"], "Item": ["i1"] },
  "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
  "unobserved": ["refunded"],
  "states": [
    { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]] },
    { "status": null },
    { "status": [["o1", "Shipped"], ["o2", "Unpaid"]] }
  ]
}
```

| 書き方 | 意味 |
|---|---|
| `"states[t].フィールド": null` | 状態 `t` のその `var` のフィールドの値は未知 |
| `"states[t].VarSig": null` | 状態 `t` のその `var sig` の所属は未知（子の sig は別に書く。親は子の所属から決まる分だけ分かる） |
| `"static": { "フィールド": null }` | `static` のフィールド（全状態で同じ）の値は未知 |
| `"unobserved": ["refunded", "Session"]` | そのフィールド・`var sig` は、**全状態で**未知。キーの書き方は `states` と同じ（`sig:Name`・`Owner.name`） |
| 何も書かない | 今までどおり「空」（未知ではない） |

- `null` を書けるのは上の場所だけ。`sigs`（`var` でない sig の所属）、タプルの中の atom、`actions` の引数には書けない（`actions` の要素の `null` は、今までどおり「指定なし」）
- `var` でないフィールドは全状態で同じなので、`unobserved` に書いたときは 1 つの未知として数える
- 未知と書いたフィールド・sig に値も書いてあるとき（`unobserved` に書いたのに状態に値がある、など）は誤り（**E0702**）
- 未知の値の候補は、**ログに書かれた atom**（`sigs`・各状態の `var sig`）と、整数・文字列の atom だけ。atom は固定する（`example` の代入と同じ考え方）。
  `var sig` の所属を未知にすると、その atom の宣言がなくなることがある（タプルに出てくる atom は、別の状態の所属か `sigs` に書く。書かないと **E0703**）

### 8.2 意味と調べ方

- **未知がないログ**は、今までどおり評価器だけで調べる（結果も速さも変わらない。`tool.solver` は `"none"`）
- **未知があるログ**は SAT で調べる。ログと同じ長さの状態のラッソ（最後の状態が自分に戻る）を翻訳する。
  これは評価器の「最後の状態が繰り返される」と同じ読み方で、時相の演算子を含む `init`・`invariant` の意味も揃う
  - 分かっている値（sig の所属・フィールドのタプル）は固定、未知のセルは型の範囲（持ち主 × 宣言の型）で自由にする
  - 課す制約は評価器の検査と同じ: 各状態の構造の制約、`invariant`、状態 0 の `init`、各遷移（`actions` の指定つき。指定がなければ、どれかの action か stuttering）。
    活性は調べない。最後の状態から先の遷移も調べない
- 「未知の値を埋めると、これらがすべて通る」埋め方があれば `conforms`、なければ `diverges`
- `conforms` のとき、**埋めた値を評価器にかけて検算**する（食い違えば `internal_error`）。したがって `completion.log` を `trace` に渡すと、評価器だけで `conforms` になる
- `diverges` のとき、「どこまでなら埋められるか」を調べる。制約を**評価器の報告と同じ順序**に並べる
  （状態 0 の構造 → `init`・`invariant` → 遷移 0→1 → 状態 1 の構造 → …）。手前まで足すと矛盾する**最初の場所**が `divergence`
  （`kind` は `structure`・`init`・`invariant`・`transition`）。矛盾に関わる制約は unsat core（1 つずつ外して小さくする。要素が 48 を超えると省く）で `partial.core` に出す
  - 遷移のずれで、その両側の状態に未知がなければ、今までと同じ `candidates`・`changes` が付く（その遷移は埋め方に関わらないため）。未知があるときは付かない
  - 「手前まで足す」とは、その場所までの制約だけを課すこと。後ろの制約（たとえば遷移 `t→t+1` のずれを探すときの状態 `t+1` の構造）は課さない。
    後ろを課さなくても矛盾するので、その場所のずれは確実。最初の場所は、手前までの充足可能性が変わる点を 2 分探索で探す
  - ずれは**最初の 1 か所だけ**を探す（`later` のキーは出ず、`later_count` は 0。`not_checked` に `later_divergences`）

### 8.3 結果 JSON（`result.partial`）

`status`・`bounds`・`result.checked`・`result.not_checked`・`result.divergence` は 3 章と同じ。`tool.solver` は使ったソルバー（`batsat`）。
未知があるときだけ `result.partial` が付く。

```json
"partial": {
  "unknown": { "count": 6,
               "slots": [ { "state": 1, "relation": "status", "kind": "field" }, … ],
               "unobserved": ["refunded"] },
  "solver": "batsat",
  "stats": { "vars": 347, "clauses": 1942 },
  "completion": {
    "filled": [ { "state": 1, "relation": "status", "kind": "field", "tuples": [["o1", "Paid"], ["o2", "Unpaid"]] },
                { "state": 2, "relation": "Session", "kind": "sig", "atoms": ["s1"] } ],
    "log": { … 埋めた値を書き込んだログ全体（null と unobserved はない） … },
    "unique": false,
    "message": "記録されていない値を 6 個埋めると仕様どおりになります（埋め方は 1 通りとは限りません。ほかの埋め方もあります）",
    "message_en": "…"
  }
}
```

`diverges` のときは `completion` の代わりに次が付く。

```json
"partial": {
  "unknown": { … }, "solver": "batsat", "stats": { … },
  "fillable": { "states": 3, "transitions": 2 },
  "core": [ { "kind": "transition", "state": 2, "transition": { "from": 2, "to": 3 }, "name": "transition" } ],
  "core_minimal": true
}
```

| キー | 意味 |
|---|---|
| `unknown.count`・`slots` | 未知のセルの数と一覧。`state` が `null` なのは、`var` でないフィールド（全状態で同じ） |
| `completion.filled` | 埋めた値（状態ごと・フィールドごと。持ち主から始まるタプル、`var sig` は atom の一覧。ログの名前で） |
| `completion.log` | 埋めた値を書き込んだログ全体。`trace` にそのまま渡せる（評価器だけで `conforms`） |
| `completion.unique` | 埋め方が 1 通りに決まるか。`false` は他にも埋め方がある（`completion` はそのうちの 1 つ。選び方は決まっていない）。`null` は調べられなかった |
| `fillable` | 最初の場所より前で、すべての検査が済んだ状態の数・説明のついた遷移の数 |
| `core` | 矛盾に関わる制約（時間の順）。`kind` は `structure`（`name` は `sig X`・`field Owner.f`）・`init`・`invariant`・`transition` |

### 8.4 診断・上限

- 診断コードは 3 章の **E0701〜E0706** のまま（新しい番号は作らない。時間の上限 `--timeout` の **E0902** は 8.9）。`unobserved` が配列でない・要素が文字列でない、`sigs` やタプルの中の `null` は **E0701**。
  `unobserved` に仕様にない名前・`var` でない sig、`null` と値の食い違い、`var` でないフィールドを `states` に（`null` でも）書く、は **E0702**。atom の未宣言は **E0703**
- 未知を含むログは、状態が **200 個**を超えると `resource_limit`（**E0901**）。回路が大きすぎる（翻訳器のノード数・式の数の上限）ときも `resource_limit`。
  式が翻訳器で扱えなければ `unsupported`（**E0390**）。CLI の終了コードは、`resource_limit` が 3（`testgen` と同じ）
- 未知がないログの上限（状態 5000・原子 4096）は変えない

### 8.5 CLI・MCP

- `uso800 trace` は同じ入力を受ける（Round 25 で `--next M`・`--timeout SEC` を足した。8.9。付けなければ出力は同じ）。ずれなしの表示（遊び心ありと `--plain`）:
  `実装は仕様どおりに動いています（…）` / `適合: ログは仕様で許されます（…）` の下に
  `記録されていない値を 6 個埋めると仕様どおりになります（埋め方は 1 通りとは限りません。ほかの埋め方もあります）` と、埋めた値の短い一覧（先頭の 8 個。全部は `--json`）。
  ずれありは、いつもの見出しの下に `記録されていない値（5 個）をどう埋めても、ここは仕様で許されません`・`ここまでは埋められます: 状態 3 個・遷移 2 個`。
  どちらも `未知の値 N 個は、SAT（batsat）で埋めて調べました` の行と、「調べた範囲」「調べていないこと」の行が付く
- MCP の `trace_check` も同じ（`log`・`log_path`。Round 25 で `next`・`timeout_seconds` を足した。8.9）。ツールの説明と入力のスキーマに `null` と `unobserved` を足した。出力は `result.result.partial`
- 例: `examples/conformance/order-partial-ok.json`（埋めれば合う）、`order-partial-bad.json`（どう埋めても遷移 2→3 が合わない）

### 8.6 限界

- 未知を含むログは **200 状態まで**。ずれは**最初の 1 か所**。活性は調べない（今までどおり）
- **atom は固定**: 未知の値の候補はログに書かれた atom だけ（新しい atom を足して埋めることはしない）。`var sig` の所属を全状態で未知にすると、その atom を書く場所がない
- `completion` は埋め方の 1 つ。`unique` が `false` のとき、どの埋め方になるかは決まっていない（SAT のモデルのまま）。複数の埋め方は `--next M`（8.9）で列挙できる
- 埋めた値は、仕様の検査（構造・`init`・`invariant`・遷移）に通るだけで、**実装が実際にその値を持っていた証拠ではない**。「未知をどう埋めても合わない」ときだけ、ずれは確実
- 評価器の読み方と SAT の翻訳の読み方は揃えてあるが（`conforms` の埋め方は評価器で検算する）、`diverges` の側は検算できない（総当たりとの突き合わせテストで確かめている）
- `var` でない sig の所属が、状態ごとの子 `var sig` の所属から決まる（親が非 `var`・子が `var`）仕様では、状態ごとに親の所属が違うログは、未知を含むときは矛盾として扱うことがある（評価器だけのときとの食い違い。まれ）

### 8.7 [案] と、確認したいこと

Round 13 の決定（`null`・`unobserved`・省略は空）以外は、すべて推奨の案で進めた点です。

1. 結果の形: `result.partial`（`unknown`・`completion`・`fillable`・`core`）、`completion.log`（埋めたログ全体）と `unique`、`diverges` の `divergence` を今の形に揃えること
2. 「最初に埋められなくなる場所」の決め方: 評価器の報告と同じ順序で制約を足し、手前までは通るが次を足すと矛盾する場所（遷移のずれは、両側が既知なら `candidates` つき）。長さごとの切り詰めはしない
   （時相の `init`・`invariant` は後ろの状態にも依存するので、長さを短くしても意味が単調にならないため）
3. 診断は E0701〜E0706 の帯のまま（新しい番号なし）。上限は 200 状態（`resource_limit`・E0901）、`resource_limit` の終了コードは 3
4. 未知の値の候補を、ログの atom に固定したこと（新しい atom を足さない）。`var sig` を全状態で未知にした atom の宣言の手段は、まだない
5. `unique` を 1 回余分に解いて調べること（埋め方が多いときの代表の選び方は決めていない）
6. 未知を含むログの `solver` は `batsat` 固定（`trace` に `--solver` はまだない。core の `check_log_with` では選べる）

### 8.8 列の引数を書いた部分ログ（Round 20）

`args` に列の引数（`"s": ["b", "a"]`。10.1）を書き、かつ状態に未知（`null`・`unobserved`）があるログも、SAT で埋めて判定する（以前は **E0390**）。
翻訳の「ログの引数を指定する」部分（`Translator` の `given_tuples`）を、1 項の原子の並びからタプルの集合（列は（添字, 要素）の行）に広げた。
指定した引数は「範囲に入っていて、宣言の多重度を満たす」ときだけ成り立つ（ガード `#s <= 2` に反する長さの列は、未知があっても `diverges`）。2 項以上の `set` の引数にも同じ道が使える。
確かめたこと（`tests/seq_subset_trace.rs`）: 未知の状態が引数で 1 通りに決まる・引数と食い違う状態が見つかる・空の列・`unobserved`。
考えられる列（長さ 0〜2、2 要素）の**総当たり**と一致する（引数ごとに、未知の状態を全部の埋め方で試すと、通るのは引数どおりの列だけで、部分ログの判定と同じ）。

### 8.9 埋め方の列挙と、時間の上限（Round 25）

「部分ログからの探索」。8.3 の `completion` は埋め方の 1 つだけだった。埋め方を**最大 M 個まで列挙**し、さらに SAT に時間の上限をつけられるようにした。
実装は `crates/uso800-core/src/partial.rs`（`check_partial` の `completions`）。以下は [案]（確認してほしい点は最後）。

```text
uso800 trace <file.uso> <log.json> --next M [--timeout SEC] [--json] [--plain]     # M は 1〜100
```

MCP の `trace_check` は同じ意味の引数 `next`（1〜100）と `timeout_seconds`（正の数）を持つ。

#### 埋め方が違うとは

未知のセル（8.1 の `null`・`unobserved` で書いたもの。状態 × フィールド（か `var sig`）の、タプルごとの有無）の値が、**1 つでも違う**こと。
実装は、見つけた埋め方ごとに「未知のセルのどれかがいまと違う」節（blocking clause）を足して解き直す。節は未知のセルだけにかかる
（分かっている値は固定なので、節に入れない）。そのため、同じ埋め方が 2 回出ることも、ログの分かっている値だけが違う埋め方が出ることもない。
見つけた埋め方は、どれも評価器にかけて検算する（食い違えば `internal_error`。8.2 と同じ）。埋め方を探す順（どれが先に出るか）は決まっていない。

#### 結果 JSON（`result.partial.completions`）

`--next` を付けたとき、**`conforms` で未知があるとき**だけ、`result.partial` に `completions` が付く。

```json
"partial": {
  "unknown": { … }, "solver": "batsat", "stats": { … },
  "completion": { … 1 つ目。これまでと同じ形 … },
  "completions": {
    "requested": 5,
    "found": 2,
    "exhausted": true,
    "message": "記録されていない値の埋め方を 2 通り見つけました（これで全部です）",
    "message_en": "…",
    "list": [
      { "index": 1, "filled": [ … ], "log": { … 埋めたログ全体 … } },
      { "index": 2, "filled": [ … ], "log": { … } }
    ]
  }
}
```

| キー | 意味 |
|---|---|
| `requested` | 求めた個数の上限 M |
| `found` | 見つけた個数（1 以上。どれも評価器で検算済み） |
| `exhausted` | **これ以上の埋め方がないと確かめられたか**。`found` が M に届いたときも、もう 1 回解いて確かめる（なので M がちょうど埋め方の数でも `true` になる）。時間切れで止まったときは `false` |
| `timed_out` | 時間の上限（`--timeout`）で、次の埋め方を探している途中で止まったとき**だけ** `true`（キーが付く）。このとき `exhausted` は `false` で、「これ以上ない」とは確かめられていない |
| `list` | 埋め方の一覧。`index`（1 から）・`filled`・`log` は `completion` と同じ形。`list[0]` は `completion` と同じ内容 |

- `completion.unique` は、列挙から決まる（2 個以上見つかった、またはもう 1 つあると分かった → `false`。1 個だけで尽きた → `true`。時間切れで分からなければ `null`）。`--next` なしの `unique` の決め方（もう 1 回だけ解く）と同じ答えになる
- **`--next` を付けなければ、出力は今までとバイト単位で同じ**（`completions` のキーは出ない。`MergeOptions::completions` が 0）
- 次の場合は `--next` を付けても出力が変わらない: ずれるログ（`diverges`。埋め方がない）、未知のないログ（SAT を使わない）、並行のログ（`nodes`）。ITF（`--itf`）は、未知の値（写像で記録されていないとした値など）を含むときだけ `--next` が効く（2026-11-30: 実装に合わせて直した。以前は「ITF では変わらない」）
- 状態の上限（200 個。8.4）と、`resource_limit`・`unsupported` の扱いは、`--next` なしと同じ
- テキスト表示: `埋め方を 2 通り見つけました（これで全部です）` の下に、埋め方ごとに `埋め方 1/2:` と、埋めた値の短い一覧（先頭の 8 個）。先頭の 10 通りまで（残りは `--json`）。時間切れのときは「時間の上限で止まりました。これ以上ないとは確かめられていません（E0902）」を添える。`--plain` も同じ文言

#### 時間の上限（`--timeout SEC`）と `trace` の status `timeout`

`docs/spec/mcp-cli.md` の 14 章と同じ仕組み（スレッドごとの上限。`set_time_limit`。既定は上限なし。0・負・数でない値は終了コード 64）。`trace` では次のとおり。

- **未知を含むログだけ**に効く（未知のないログは評価器だけで調べるので、SAT も時計も使わない）。付けなければ今までと同じ
- **最初の埋め方が見つからないうちに上限に達したら、status `timeout`**（診断 **E0902**・終了コード 3）。**ずれなしとも、ずれありとも言わない**（「ログが仕様どおりか未判定」）。
  `result` は `null`。`bounds` は、調べようとしていた範囲（ログの原子の数・状態の数）。`conforms` と書いたり、`diverges` の根拠なしの印を出したりしない。
  「ずれを探す」側（埋められない最初の場所の二分探索）の途中で時間切れになったときも同じ（どこが最初のずれか決まらないので、`diverges` とは言わない）
- **`--next` で 2 個目以降を探している途中で上限に達したら**、見つけた分を返し、status は `conforms`（終了コード 0。埋め方が見つかったので、ログが仕様で許されることは確かめられている）。
  `completions.timed_out: true`・`completions.exhausted: false`・警告 **E0902**（`diagnostics`。重大度は warning）が付く。**時間切れを「これで全部」と書くことはない**
- 並行のログ・ITF には効かない（SAT で埋めないため）

#### 確かめたこと

- `crates/uso800-core/tests/partial_completions.rs`（6 件）: `order.uso` の部分ログで、**埋め方の数を総当たり**（未知のセルの候補をすべて試して評価器にかける。1 か所・2 か所・3 か所が未知）で数えた結果と、列挙の `found` が一致する。
  M を埋め方の数より小さく・ちょうど・大きくしたときの `found`・`exhausted`・`unique`、見つけた埋め方が互いに違い、どれも評価器だけで `conforms`、分かっている値が変わらない、
  `unobserved` も列挙される、`--next` なし・ずれるログ・未知のないログは出力が変わらない
- `crates/uso800-core/tests/timeout_enumeration.rs`（4 件）: 最初の解を受け取るコールバックの中で期限を過ぎるまで眠って、解の数え上げ（`solve_many`）・探索（`explore`）が時間切れで止まったとき、「尽きた」とは返さず `time_limit_hit()` が立つこと（時間に頼らない）。期限が最初から切れているときの部分ログは status `timeout`
- `crates/uso800-cli/tests/timeout_trace_next.rs`（18 件）: `--next` の出力・使い方の誤り、重い部分ログ（`fixtures/hard_partial.*`）の `trace --timeout` が `timeout`（終了コード 3・E0902・`result` が `null`）、
  最初の埋め方はすぐ見つかるが「ほかにない」の証明が重いログ（`fixtures/hard_next.*`）の `--next --timeout` が `found: 1`・`exhausted: false`・`timed_out: true`、`simulate`・`testgen`・`enabled` の `--timeout`
- `crates/uso800-mcp/tests/protocol.rs`（5 件追加）: `trace_check` の `next`・`timeout_seconds`、`explore`・`simulate`・`testgen`・`enabled_actions` の `timeout_seconds`

#### [案] と、確認したいこと

1. 列挙の引数の名前: CLI は `--next M`（`check`・`run` の `--next N`（最初の解を含めて N 個）と同じ数え方）、MCP は `next`（`explore` の `count` とは違う名前。CLI に揃えた）。上限は 100（埋め方ごとにログ全体を結果に入れるため）
2. 「違う」の定義（未知のセルが 1 つでも違う）と、`found` が M に届いたあとにもう 1 回解いて `exhausted` を確かめること（`check --next` は届いたら確かめず `exhausted: false` で止める。`trace` は `unique` のために 1 回解いていたので、それに揃えた）
3. 結果の形: `completion` を残し（`--next` なしと同じ形）、`completions` を足す。`list[0]` が `completion` と重複する
4. 時間切れの見せ方: 最初の埋め方が出る前は status `timeout`（`conforms` にも `diverges` にもしない）、途中なら `conforms` のまま `timed_out` と警告 E0902（終了コード 0）。途中の時間切れを終了コード 3 にする案もある（CI で「全部の埋め方を確かめた」ことを頼りにするとき、0 だと見落とす）
5. `trace` の `timeout` の `result` を `null` にすること（`bounds` と `diagnostics` だけ）。部分的な情報（そこまでに足せた制約など）は返さない

## 9. 並行・分散の実装のログ（Round 14）

並行・分散の実装では、ノード（プロセス・サーバー）ごとにログが出て、**ノードをまたぐ全体の順序は分からない**。
TLA+ のトレース検証や線形化可能性の検査と同じ考え方で、「各ノードの順序と、分かっている前後関係を守ったまま全体を 1 列に並べる並べ方のうち、仕様で許されるものがあるか」を調べる。
（この章はすべて [案]。推奨の案で進めた。）

### 9.1 書き方

`states`・`actions` の代わりに、最上位に `nodes` を書く。`sigs`・`static`・`bits`・`unobserved`・メタ情報は今までどおり。最初の状態は `init`（ふつうの状態と同じ形。省略すると、最初の状態は全部未知）。

```json
{
  "sigs":   { "Order": ["o1", "o2"], "Item": ["i1"] },
  "static": { "items": [["o1", "i1"], ["o2", "i1"]] },
  "init":   { "status": [["o1", "Unpaid"], ["o2", "Unpaid"]], "refunded": [] },
  "nodes": {
    "payments":  [ { "name": "pay", "args": { "o": "o1" }, "state": { "status": [["o1", "Paid"], ["o2", "Unpaid"]], "refunded": [] } },
                   { "name": "cancel", "args": { "o": "o2" }, "state": { … } } ],
    "warehouse": [ { "name": "ship", "args": { "o": "o1" }, "state": { … }, "after": ["payments#1"] } ]
  }
}
```

- `nodes`: `{ ノード名: [出来事, …] }`。配列の順が、そのノードの中の順序（必ず守る）。出来事の id は **`ノード名#番号`**（番号は 1 から。例 `payments#1`）
- 出来事: `name`・`args`（`actions` の 1 要素と同じ。省略すると「指定なし」）、`state`（その出来事のあとに観測した値。**部分でよい**。`null`・`unobserved` は第 8 章と同じ意味。`state` を省くと、その出来事のあとの値はすべて未知）、
  `after`（ほかの出来事の id の配列。「その出来事より後に起きた」と分かっているもの。メッセージの受信は送信の `after`、など。同じノードの出来事を書いてもよいが、自分自身は書けない）。`comment`・`description` は読み飛ばす
- `states`・`actions` を `nodes` と一緒に書くと **E0701**。出来事の形の誤りは E0701・E0702・E0704（`args` だけで `name` がない、`args` がオブジェクトでない、は **E0705**）。出来事に知らないキーを書くと **E0701**（書けるのは `name`・`args`・`state`・`after`、読み飛ばす `comment`・`description`）。最上位に書けるキーは `sigs`・`static`・`init`・`nodes`・`bits`・`unobserved` とメタ情報。`after` が知らない出来事・自分自身・前後関係の循環は **E0707**（新しい番号）。出来事が多すぎる（既定 100 個）は **E0706**
- 1 ノードだけのログは、`states`・`actions` のふつうのログと同じ答え（最初の状態は `init`、あとは各出来事の `state`）

### 9.2 意味

並べ方（全順序）を 1 つ決めると、出来事を順に並べた**ふつうのログ**になる（状態 0 は `init`、状態 `i` は `i` 番目の出来事の `state`、`actions[i-1]` はその出来事の action）。
そのログが今の `trace`（部分ログなら第 8 章の SAT）で `conforms` になる並べ方が 1 つでもあれば `conforms`。見つけた並べ方（`merge.order`）と、並べたログ（`merge.merged_log`。そのまま `trace` に渡せる）、埋めた値の 1 つ（`result.partial.completion`）を出す。
なければ `diverges`: いちばん長く並べられた前半（`merge.best_prefix`）と、そこから先で残りの各出来事がなぜ置けないか（`merge.blocked`）を出す。

- 並べ方は「各ノードの順序」と「`after`」を満たすもの（半順序の線形拡大）。ノードをまたぐ関係は、`after` で書いたものだけ
- 各出来事は 1 つの瞬間として扱う（出来事の区間 [呼び出し, 応答] の重なりは扱わない）。区間のある線形化可能性は、区間の終わりを `after` で結んで近似できるが、この版では扱わない

### 9.3 探し方

深さ優先で並べる。各段で「いま置ける出来事」（各ノードの次の出来事で、`after` がすべて置かれたもの）を 1 つ足して前半を作り、前半ごとに今の仕組み（未知がなければ評価器、あれば SAT）で調べて、通らなければその枝を捨てる。

- **枝刈り**は、`init`・`invariant` が「いまの状態だけ」を見る（`'`・`always`・`eventually` などを含まない）ときだけ行う（前半の `conforms` が「あとを足しても直らない」ため）。時相を含む仕様では枝刈りをせず、並べ終えたものだけを調べる（`merge.pruning` が `false`。`diverges` のときは例として 1 つの並べ方のずれを出す）
- **重複の除去**: 観測がすべて揃っている（未知がない）ときは、「各ノードでどこまで消化したか」と「最後の出来事」が同じ前半を覚えて、2 回目からは飛ばす（`merge.memo`・`memo_hits`）。未知があるときは、未知の値が過去の並べ方に依存するので覚えない
- **上限**: 出来事の数（`max_events`、既定 100）と、前半の検査の回数（`max_search`、既定 20000）。後者を超えると **`resource_limit`**（E0901。`diverges` とも `conforms` とも言えない。そこまでで最長の前半は出す）
- 最悪の場合、並べ方の数は指数的（ノードが独立な出来事を持つほど）。観測が部分的で、ずれがあるログでは特に重い（9.6 の目安）

### 9.4 結果 JSON（`result.merge`）

ふつうの `trace` の結果（`result.checked`・`result.divergence`・`result.partial`）に、`result.merge` が加わる。`conforms` は並べ方を見つけた前半、`diverges` は最長の前半に置けない出来事を足したときのずれを `result.divergence` に入れる。

```text
merge: { nodes: {ノード: 出来事の数}, events, node_order_edges, after_edges,
         pruning, memo, searched, memo_hits, limits: { max_events, max_search }, limit_hit,
         order?, merged_log?,                                   -- conforms
         best_prefix?: { length, order },                        -- diverges / resource_limit
         blocked: [ { event, node, status: "cannot_place" | "waiting", waiting_for[], divergence?, message } ],
         example_order?, message, message_en }
```

- `cannot_place`: いま置ける（先行がすべて置かれた）のに、前半のすぐあとに置くと仕様に合わない。`divergence` はそのときのずれ（状態の番号は、並べたログのもの）
- `waiting`: 前後関係の上で、先に置くべき出来事（`waiting_for`）がまだ置かれていない
- 「どこまで調べたか」: `searched`（前半の検査の回数）・`limits`・`pruning`・`memo` が、探索の範囲を示す。**`diverges` は、上限の範囲で並べ方をすべて調べ尽くしたとき**だけ

### 9.5 CLI・MCP

- `uso800 trace` は、ログに `nodes` があれば自動でこの検査をする（オプションは `--max-events N`・`--max-search N` が増える）。表示:
  ずれなし `ノードをまたぐ順序を、こう並べれば辻褄が合います: a#1 → b#1 → …`（`--plain` は `並べ方が見つかりました（仕様で許される全順序）`）。
  ずれあり `いちばん長く並べられた前半: 3 個（…）` と、置けない出来事ごとの理由。どちらも `並べ方の探索: ノード {…}・出来事 N 個・前後関係 N 個・前半の検査 N 回…` の行が付く。終了コードは今までどおり（上限は 3）
- MCP の `trace_check` も同じ（`log` に `nodes` を書く。入力に `max_events`・`max_search`）。出力は `result.result.merge`
- 例: `examples/conformance/order-nodes-ok.json`（payments と warehouse の 2 ノード。`after` が 1 つ）、`order-nodes-bad.json`（`after` を逆向きにしたので、どう並べても合わない）

### 9.6 限界

- 出来事は 1 つの瞬間。区間の重なり（invoke / response）は扱わない。各ノードの時計や、ノード間の時刻のずれの扱いは、`after` を書く側の仕事
- 活性は調べない（今までどおり）。時相の `init`・`invariant` は枝刈りしないので、出来事が多いと探索が重くなる
- 探索は最悪で指数的。観測がすべて揃っているログは、ふつう前半の検査の回数が出来事の数のほぼ数倍（目安: 出来事 60 個で約 0.2 秒）。一部が未知のログで、ずれがあるものは、前半の検査ごとに SAT を解くため重い（目安: 3 ノード・出来事 9 個で約 2 秒、13 個で既定の上限に当たる）
- 未知を含むときは、重複の除去をしない（9.3）。その分、`max_search` に当たりやすい
- `diverges` の「置けない理由」は、最長の前半 1 つについてだけ（ほかの長さの前半は出さない）

### 9.7 [案] と、確認したいこと

1. ログの形: `nodes`・出来事 id `ノード#番号`・`init`・`after`（他のノードの出来事への前後関係のみ）、各出来事は 1 つの瞬間（区間なし）
2. 結果の形: `result.merge`（`order`・`merged_log`・`best_prefix`・`blocked`）、診断 **E0707**（前後関係の誤り）、出来事の上限（E0706、既定 100）と探索の上限（E0901、既定 20000、`resource_limit`）
3. 探し方: 深さ優先・前半ごとの枝刈り（時相のない `init`・`invariant` のときだけ）・観測が揃っているときだけ重複の除去
4. `--max-events`・`--max-search`（MCP は `max_events`・`max_search`）

## 10. 列（`seq`）と部分集合の sig（Round 17）

Round 16 で入れた列（`seq`）と部分集合の sig（`sig B in A`）を、`trace`・`testgen`・部分ログ・並行のログで使えるようにした（それまでは E0390）。ログの形は 1 章のまま、次の約束を足した。**すべて [案]**。

### 10.1 列

- **フィールド**: 列のフィールド（`items: seq Item`）の 1 行は、ほかの矢印の型と同じく、持ち主を先頭にした全部の列 **（持ち主, 添字, 要素）**。添字は JSON の整数（`["q", 0, "a"]`）。結果 JSON の列の形（counterexample-json.md）と同じ。要素のない持ち主の行はない（空の列は、行がないこと）
- **短い形**: 読む側は `["q", ["a", "b"]]`（持ち主, 要素の並び）も受け付け、`["q", 0, "a"], ["q", 1, "b"]` に展開する。`testgen` が出すのは長い形（往復で形が変わらない）。短い形で空の列 `["q", []]` は行なし
- **ずれの見つかり方**: 添字が 0 から連続していない・同じ添字に 2 つの要素がある・長さが `invariant` に反する、は状態の構造の制約（seq の invariant）や `invariant` の違反として見つかる。添字が `bits` の範囲外は E0704、宣言していない atom は E0703
- **引数**: 列の引数（`action load[q: Queue, s: seq Item]`）は、`args` に**要素の並び**（`"s": ["b", "a"]`。空なら `[]`）。書かなければ、評価器が範囲のすべての列（長さ 0 から添字の数まで。上限 20000）から探す。`testgen` の `args` と、ずれの報告の `args` も要素の並び（`s = ["b", "a"]`）。2 項以上の `Int -> T` の引数は、タプルの配列（`[[0, "a"], [1, "b"]]`）
- **部分ログ**: 列のフィールドの値を `null`（未知）にすると、前後の状態と action から SAT が埋める（補ったログは長い形）。列の引数を `args` に書いた部分ログも解ける（Round 20。8.8）。引数を書かなければ SAT が決める
- **`testgen`**: 列を含む状態・引数のケースを出す。`reject`（step）の引数は、列として正しいもの（添字が飛んだ非列は出さない）で、ガードが偽のもの（`#s <= 2` に反する長さ 3 の列など）
- 並行のログ（9 章）も使える

### 10.2 部分集合の sig

- **ログの書き方**: 部分集合の原子は、親の sig と部分集合の sig の**両方**に書く（`"sigs": { "User": ["u1", "u2"], "Admin": ["u2"] }`）。`testgen` の出力も同じ。部分集合に何も入らなければ、書かなくてよい
- **`in` の制約の検査**: 部分集合 sig の原子が、親の sig の和に入っていなければ、状態 0 の構造の違反（「sig Admin が親（User）の和の部分集合になっていません」）。部分集合 sig を型にするフィールド・引数の範囲（`promote[d, a: Admin]` に Admin でない atom を渡すなど）も、構造・引数の範囲の違反として見つかる
- **部分ログ**: 部分集合 sig を型にするフィールドの `null` は、SAT が埋める（埋めた値は部分集合の中に収まる）。`example` は E0390 のまま

### 10.3 確かめたこと（`crates/uso800-core/tests/seq_subset_trace.rs`、20 件）

正しいログが通る・間違えたログが見つかる（添字の飛び・同じ添字に 2 つ・遷移の結果の違い・`invariant` 違反・範囲外の整数・知らない atom）、引数の列、部分ログで列・部分集合のフィールドが埋まる（補ったログを評価器にかけても `conforms`）、`testgen` の往復（accept はすべて `conforms`、reject（step）の再生は `diverges`）、並行のログ、列の引数を持つ述語の回路と評価器の一致（全部の割り当て）。

### 10.4 [案] と、確認したいこと

1. 列のログの形（長い形を正、短い形を受け付けるだけ）、引数の列は要素の並び
2. 列の引数を書いた部分ログ: Round 20 で対応（8.8）
3. 部分集合の原子を親と子の両方に書く約束（子だけに書いてもよくするか）
4. （Round 20）操作の `seq` の引数の Alloy への書き出し: Alloy では `some s: seq T | …` が高階の量化なので、`one sig ActArgs__ { var 操作__引数: seq T }` の毎ステップ自由なフィールドで表す（`alloy_export` の差分テスト用。Alloy 6.2.0 との突き合わせは `tests/temporal_specs/seq_param_action.uso`・`seq_param_two_actions.uso` で一致を確かめた）。公平な操作・`disj` に入る列の引数は理由つきで飛ばす

## 11. いま有効な操作の一覧とランダムなシミュレーション（Round 19）

ねらいは 2 つです。(1) 「ある状態から、どの操作がどの引数で起こせるか」を数える（Electrum の「いま実行できる操作」）。
(2) その数え上げを使って、仕様をランダムに歩かせ、長い実行でだけ破れる性質と、実装に流す長い実行を作る（Quint の `quint run`）。
どちらも Alloy・Electrum・Quint のコードは使わず、文書にある振る舞いから自分で実装した。**すべて [案]**（Round 19 の `docs/decisions.md` に、取り込むときに書く）。

### 11.1 いま有効な操作の一覧（`uso800 enabled`・`enabled_actions`）

状態（具体的な関係の値）1 つを受け取り、`action` ごとに、**ガードを満たす引数の組**をすべて数える（評価器だけ。SAT は使わない）。
「ガード」は `check deadlock` の「実行できる」と同じ定義（本体の最上位の連言のうち、`'` も時相演算子も含まないもの。Round 7・17）。

- **ガードは過大近似**: ガードを満たしても、本体の更新（`'` を含む連言）・フレーム・構造の制約を満たす次の状態があるとは限らない。
  本体が矛盾する action も「有効」と出る。結果の `note` に必ずこのことを書く
- `--body`（MCP は `body: true`）を付けると、ガードを満たす組ごとに「本体・フレーム・構造の制約（と `invariant`）を満たす次の状態があるか」を SAT で調べ、
  `calls[].next_state_exists`（組ごと）・`actions[].next_state_count`（action ごと）・`next_state_total`（結果全体）と、**ガードは真なのに実行できない action**（`guard_only`。本体が矛盾している疑い）を出す。
  次の状態は、渡した状態の宇宙の原子の中で探す（有界。ログなら、ログに出てくる原子だけ）。1 回に調べる組は 200 まで（超えた組は `null`）。`seq` の引数を持つ組は調べられない（`null`）
- 状態の取り方: `--cmd NAME|INDEX [--state N]`（コマンドを解いた反例・例の状態 N。`uso800 eval` と同じ選び方）、`--log LOG.json [--step K]`（実装のログの状態 K。部分ログは 11.6）

```text
uso800 enabled <file.uso> (--cmd NAME|INDEX [--state N] | --log LOG.json [--step K]) [--body] [--timeout SEC] [--json] [--plain]
```

**`--timeout SEC`（Round 25。[案]）**: SAT を使う部分（`--cmd` でコマンドの解を探すとき・`--body`・未知を含むログ）に、全体で 1 つの期限をつける。
上限に達して決着がつかなかったら、終了コード 3。`--json` なら `{ status: "timeout", diagnostics: [E0902] }`、そうでなければ標準エラーに `[E0902] 時間の上限（N 秒）に達したため、決着がつきませんでした`
（「有効な操作がない」「反例・例がない」とは言わない）。評価器だけの数え上げ（`--log` で未知がなく `--body` なし）は SAT も時計も使わないので、効かない。付けなければ今までと同じ。

結果 JSON（`--json`）: `{ schema_version, tool, command: {kind: "enabled"}, status, from, state, result }`。`status` は `"ok"`、`from` は `--cmd` なら `{ "command": N, "state": K }`、`--log` なら `{ "log": ファイル名, "step": K }`、`state` は状態の番号。
`tool.solver` は `--body` を付けたときだけ `batsat`（`--cmd` でコマンドを解くための SAT は数えず、`none` と出る）。`result` は次の形（core の `AllowedJson`）。

| キー | 意味 |
|---|---|
| `enabled` / `disabled` | ガードを満たす組がある / ない action の名前 |
| `guard_only` | （`--body` のとき）ガードは真だが次の状態がない action |
| `total` | ガードを満たす組の総数 |
| `next_state_total` | 本体まで満たす組の総数（`--body` で、全部調べたときだけ。それ以外はキーごと出ない） |
| `stutter_allowed` | `option stutter = off` でなければ `true`（stuttering はいつでも許される） |
| `actions[]` | `name`・`params`・`count`（引数の組の数）・`count_exact`（数え上げを 100000 で打ち切ったら `false`）・`calls[]`（`args` と `next_state_exists`。50 件まで。`--body` なしの `next_state_exists` は `null`）・`listed`・`omitted`・`next_state_count`（`--body` のとき。本体まで満たす組の数） |
| `note` / `note_en` | 近似であることの注意（常に出す） |

**`uso800 trace` への追加**: 遷移のずれ（`divergence.kind` が `transition`）のとき、ずれた遷移の手前の状態で仕様が許す操作を `result.allowed`（上の `AllowedJson`。`--body` なし）として添える。
テキスト表示は「仕様がこの状態で許す操作（ガードを満たすもの）」の節。ずれがない・`invariant`・`structure` のずれ・未知を含むログ（8 章）では出さない。並行のログ（9 章）は、`diverges` で `result.divergence` が遷移のずれのとき、同じ `result.allowed` が付く（状態の番号は、並べたログのもの。`merge.blocked[].divergence` の中には付かない）。

### 11.2 ランダムなシミュレーション（`uso800 simulate`・`simulate`）

```text
uso800 simulate <file.uso> [--runs N] [--steps M] [--seed S] [--scope N] [--bits N] [--invariants claim|assume]
                           [--assert NAME]... [--observe EXPR]... [--out FILE] [--cases FILE] [--rejects K] [--json] [--plain]
```

既定は `--runs 20 --steps 30 --seed 1 --scope 3 --invariants claim --rejects 0`。`--steps` は実行 1 本の**操作の回数**の上限（状態は最大 `steps + 1` 個）。`--assert`・`--observe` は何度でも書ける。
`--out FILE` は、**反例のあった実行のログ**（`violation.log`）だけを書く（反例がなければ何も書かず、標準エラーにその旨を出す）。`--cases FILE` は下の「実装に流す長い実行」。`--plain` は真面目な文言（`--json` なら標準出力は結果 JSON）。

**`--timeout SEC`（Round 25。[案]）**: シミュレーション全体で 1 つの期限。初期状態や次の状態を選ぶ SAT が上限に達したら、status `timeout`
（診断 E0902。終了コード 3。`result` は `null`）。それまでに歩いた実行・見つけた反例は出さない（乱択の途中経過は、どこまでを「調べた」と言うかが決まらないため）。付けなければ今までと同じ。

**実行 1 本の流れ**

1. **初期状態**: 構造の制約・`init`・`invariant` を満たす状態を SAT で 1 つ選ぶ（構造の `fact` があるので、評価器だけでは作りにくい）。
   SAT の解は偏るので、セルごとに乱数で「好み」（確率 1/3 で真）を課し、矛盾したら unsat core にある好みを乱択で 1 つずつ外して解き直す
2. **操作の選び方**: 状態で、ガードを満たす操作と引数を数え上げ（11.1）、**まず候補のある action を一様に、次にその引数の組を一様に**選ぶ
   （引数の多い action に偏らず、`refund` のような稀な action も選ばれる。action ごとに 5000 組で数え上げを打ち切る。打ち切ったら `enumeration_truncated` に数える）
3. **次の状態**: 選んだ操作の本体・フレームを満たす次の状態を SAT で選ぶ（現在の状態を仮定のリテラルで固定。翻訳は 1 回、操作と引数ごとの遷移の回路は使うときに足す）。
   本体が決めない部分は 2. と同じ好みで乱択する。**選べない操作は候補から外して選び直す**（`blocked` に数える）。候補がなくなれば、その実行は `deadlock` で終わる
4. **stuttering は選ばない**（状態が増えず、乱択のステップを無駄にするため）。`option stutter = off` でも関係ない
5. **毎ステップの検査**: 新しい状態で、`invariant` 全部と、`assert` のうち `always P`（P は時相を含まない式、または過去の演算子だけを含む式）の `P` を評価器で見る。
   `always P` でない `assert`、と P が未来の演算子（`always`・`eventually`・`after`・`until`・`releases`・`'`・操作の発生）を含む `assert`（活性など。途中までのトレースでは P の値が決まらない）は `checked.skipped` に理由つきで出して飛ばす。`--assert NAME` で対象を絞れる。時相を含まない `assert P`（`always` なし）は状態 0 だけで見る
6. **反例**: 破れたら、そこまでのトレース（`violation.log`。`uso800 trace` に渡せるログ）を返して止まる（残りの実行は作らない）
7. **実行の終わり方**: `max_steps`（上限）・`deadlock`（有効な操作がない）・`violation`

**`invariant` の扱い（`--invariants`）**: uso800 の `invariant` は「すべての状態で成り立つ前提」（`check` は、破る遷移を黙って除く）。
- `claim`（既定）: 次の状態を選ぶときに `invariant` を**課さない**。新しい状態で破れたら、**action が `invariant` を保っていない**仕様の嘘として返す（`violation.kind: "invariant"`）。
  その `log` を `uso800 trace` に渡すと、遷移はすべて説明でき、**最後の状態の `invariant` だけ**がずれとして出る。破れるまでの状態はすべて `invariant` を満たす
- `assume`: 次の状態にも課す。`invariant` を破る操作は選べない（`blocked`）。仕様の意味どおりの実行だけを歩く。時相を含む `invariant` があると使えない（E0390）

**乱数と再現性**: 自前の **SplitMix64**（状態は 64 ビット 1 つ。出力の列は定義だけで決まり、外部の crate・CPU・Rust の版に依らない。テストが公開されている参照値を固定している）。
実行 `k` の種は `run_seed(seed, k)`（`k = 0` は `seed` そのもの、ほかは `seed` と `k` から混ぜた値）。したがって、`violation.run_seed` を `--seed` に、`--runs 1` にすれば、**その実行だけ**を再現できる
（結果に再現のコマンドを出す）。同じ入力・同じ `uso800` のビルドなら、出力は一字一句同じ。
**限界**: 乱数の列は版をまたいで同じだが、SAT が選ぶ解は、翻訳器・ソルバー（BatSat）の版が変わると変わりうる。版をまたぐ再現は、乱数の列（操作の選び方）までを保証し、次の状態の細部は保証しない

**出す前の自己検査**（`testgen` と同じ）: 作った実行を**すべて**ログとして読み直し、評価器で仕様に照らす（`trace` と同じ検査）。
正常な実行は `conforms`、`invariant` 違反の実行は最後の状態の `invariant` だけがずれ。食い違えば `internal_error`（翻訳器・SAT・評価器の不整合）。
`--cases FILE` のケースも、`testgen` と同じ自己検査を通したものだけが出る。

**結果の出し方（調べた量）**: 乱択なので、見つからなくても成り立つとは言えない。`bounds.complete` は**常に `false`**、`note` にも書く。

```json
{
  "schema_version": "0.1", "tool": { "name": "uso800", "version": "0.1.1", "solver": "batsat" },
  "source": { … }, "command": { "index": null, "kind": "simulate", "name": null },
  "status": "no_violation_found",
  "bounds": { "scopes": { "Status": 4, "Item": 3, "Order": 3 }, "exact": ["Status"], "bits": 4,
              "runs": 20, "steps": 30, "seed": 1, "generator": "splitmix64", "invariants": "claim", "complete": false },
  "diagnostics": [],
  "result": {
    "stats": { "runs_done": 20, "steps_total": 55, "steps_min": 0, "steps_max": 7, "states_total": 75, "distinct_states": 72,
               "ended": { "max_steps": 0, "deadlock": 20, "violation": 0 },
               "actions": [ { "name": "pay", "taken": 16 }, … ], "blocked": 0, "enumeration_truncated": 0 },
    "checked": { "invariants": [], "asserts": [], "skipped": [ { "what": "assert ShippedIsFinal", "reason": "…" }, { "what": "assert EveryOrderShips", "reason": "…" } ] },
    "violation": null,
    "observations": [ { "expr": "some o: Order | o.status = Shipped", "runs_reached": 9, "states_reached": 23, "first_state": 2, "never": false } ],
    "note": "乱択の結果です。反例が見つからなくても、性質が成り立つとは言えません（…）"
  }
}
```

- `status`: `violation`（反例あり）・`no_violation_found`・`unsat`（範囲内に初期状態がない = 仕様が矛盾している可能性）・`unsupported`（action がない・`seq` の引数を持つ操作など）・`resource_limit`・`internal_error`
- `violation`: `kind`（`invariant`・`assert`）・`name`・`run`・`run_seed`・`state`（破れた状態の番号）・`message`・`actions`（操作の列）・`log`
- **到達した状態の数（重複を除く）** `distinct_states` は、原子の名前の付け替えを同じとは見ない（実行ごとに別の初期構造から始めるので、`states_total` に近くなる）
- **観測**（`--observe EXPR`。Quint の `observation` に当たる）: 真偽値の式。成り立つ状態に着いた**実行の数**（`runs_reached`）・延べ状態数・最初の状態の番号を数える。
  1 本の実行でも着かなければ `never: true`（仕様が空か、範囲・長さが足りないかもしれない）。数字は「このシミュレーションの中で」の意味しか持たない（乱択の方式に依存する）
- 終了コード: 0 = 反例なし、1 = 反例あり（または `unsat`）、2 = 仕様の誤り・未対応、3 = 上限、64 = 使い方の誤り、70 = 内部エラー
- 上限: `runs` ≤ 100000、`steps` ≤ 100000（MCP は `runs` ≤ 200、`steps` ≤ 1000、`scope` ≤ 6）

**網羅の指定（`--cover`・`--weight`。Round 31。[案]）**: いつでも起こせる操作（描き直しなど）があると、乱択のトレースがその操作に偏り、返事を書く操作のような深い操作が 113 件のうち 1 件にしか出ない。

- `--cover ACTION[,ACTION…]`: 次の操作を選ぶとき、そのトレースにまだ出ていない指定の操作が起こせるなら、**それらの中から**選ぶ（候補がなければ、ふつうに選ぶ）。トレースは指定の操作をすべて含みやすくなる。`--cases` には、**指定の操作をすべて含み、反例のないトレースだけ**を書く（reject も、そのトレースの途中の状態から作る）。反例の探索（性質の検査）は、含まないトレースでも続ける
- `--weight ACTION=N`（何度でも）: 操作を選ぶときの重み（既定 1。0 は選ばない。すべての操作が 0 か起こせない状態は `deadlock`）。操作の選び方は、候補のある操作を重みに比例して選び、そのあと引数を一様に選ぶ。重みがなければ、これまでと同じ（候補のある操作を一様に）
- 結果: `result.stats.actions[]` に `runs`（その操作を含むトレースの数）・`weight`・`required` が付く（`taken` は延べ回数）。`--cover` を付けたときだけ `result.coverage`（`cover`・`runs_covering`・`unmet`）。含むトレースが 1 本もなければ `unmet: true` と警告 `E0381`。CLI の表示は「網羅の表（操作ごとの、延べ回数・出現したトレースの本数）」
- 操作の名前が仕様にない・重みの書き方が `ACTION=N` でないときは使い方の誤り（`E0380`。終了コード 64）。MCP は `cover`（名前の配列）・`weight`（名前 → 整数）

**実装に流す長い実行（`--cases FILE`・`--rejects K`）**: 実行ごとに、accept のトレース（`kind: "trace"`）を `testgen` と同じ形で `{ "cases": [...] }` に書く。
`--rejects K` を付けると、実行ごとに K 個、**実行の途中の状態でガードが偽になる操作**（実装が拒むべき操作。`kind: "step"`）も書く。
反例のあった実行は書かない。`order-impl replay` など、`testgen` のケースを再生する道具にそのまま渡せる。
**accept のトレースだけでは、ゆるすぎる実装（`cancel-shipped` など）は見つからない**（仕様が許す動きしか再生しないため）。長い実行が深い状態（出荷済み）に着き、そこで reject を作ることで見つかる（`docs/guide/implementation-testing.md` の 13 章）。

### 11.3 MCP

- `simulate`: `source`/`path`・`runs`・`steps`・`seed`・`scope`・`bits`・`invariants`・`asserts`・`observe`・`timeout_seconds`（Round 25。status `timeout`）。出力は `{ schema_version, ok, status, result, diagnostics, errors }`（`result` は上の結果 JSON。`violation.log` は `trace_check` に渡せる）
- `enabled_actions`: `source`/`path` と、`log`/`log_path`+`step`、または `command`+`state`、`body`、`timeout_seconds`（Round 25。上限に達すると `ok: false`・`errors[0].kind: "timeout"`（メッセージに `[E0902]`））。出力の `result` は `AllowedJson`
- どちらも outputSchema つき。仕様のエラー・使い方の誤りは通常の出力

### 11.4 確かめたこと

- `crates/uso800-core/tests/simulate.rs`（13 件）: SplitMix64 の参照値、一覧が総当たり（手で書いたガードと、次の状態の全部を作って評価器で説明できるか）と一致、本体が矛盾する action が `guard_only`、
  `trace` のずれの `allowed`、決定的（同じ種は同じ結果、違う種は違うケース）、カウンタが 15 回で溢れる表明は 14 回では見つからず 15 回で見つかり（`trace` で `conforms`、評価器で `P` が偽、`run_seed` で再現）、
  `invariant` の `claim`（最後の状態の `invariant` だけがずれ）と `assume`（行き止まりで終わる）、成り立つ性質は反例を出さず調べた量を出す、25 本の実行がすべて `conforms`（reject は再生で `diverges`）、観測、未対応・初期状態なし
- `crates/uso800-cli/tests/simulate_cmd.rs`（7 件）・`crates/uso800-mcp/tests/protocol.rs`（3 件追加）
- `scripts/simulate-test.mjs`: ランダムな時相の仕様（`scripts/alloy-gen.mjs` の `genTemporal`）200 件（種 7）のうち 186 件をシミュレーションし、accept 744 件・reject 930 件のケースがすべて `trace` で `conforms`、同じ指定は同じ出力

### 11.6 部分ログの状態からの `enabled`（Round 20）

`uso800 enabled --log LOG.json --step K` と MCP の `enabled_actions`（`log`/`log_path` + `step`）は、ログに未知（`null`・`unobserved`）があっても答える。
状態 K の値が未知を含みうるので、**ログ全体（構造・`init`・`invariant`・説明のついた遷移）が仕様に合う埋め方のすべて**を考え、操作ごとに分ける。

| 判定 | 意味 |
|---|---|
| `enabled` | どの埋め方でも、ガードを満たす引数がある |
| `maybe`（未知によっては有効） | 有効になる埋め方も、ならない埋め方もある |
| `disabled` | どの埋め方でも、ガードを満たす引数がない |

調べ方は SAT 2 回（ログの制約 ＋ 状態 K での `enabled_gate` が真／偽）。有効になる埋め方の 1 つで、ガードを満たす引数の組の例を 5 組まで付ける（`example_calls`）。
ログに合う埋め方がなければ `consistent: false`（判定なし。終了コード 1。`uso800 trace` でずれを調べる）。状態 K に未知がなければ `maybe` は出ず、ふつうの数え上げ（11.1）と同じ判定になる
（`state_has_unknown: false`）。結果は `result`（core の `PartialEnabledJson`）で、`--json` では最上位に `partial: true`、`status` は `"ok"`（`consistent: false` のときは `"log_diverges"`）、`tool.solver` は `batsat`。`result` のキーは `enabled`・`maybe`・`disabled`（action の名前の配列）、`actions[]`（`name`・`params`・`verdict`・`example_calls`）、`consistent`、`state_has_unknown`、`unknown`（`count`・`slots`）、`stutter_allowed`、`note`・`note_en`。
`--body`（次の状態の有無）は未知を含むログでは使えない（無視する）。引数の組の**総数**は出さない（埋め方で変わるため。例だけ）。
確かめたこと（`tests/enabled_partial.rs`・`simulate_cmd.rs`・`protocol.rs`）: `order.uso` の状態 1 を未知にしたログで、状態の全部の埋め方（ログ全体が `conforms` になるもの）を総当たりして評価器で数え上げた判定と一致する・埋め方がなければ `consistent: false`。

### 11.5 [案] と、確認したいこと

1. `invariant` の既定（`claim`: action が `invariant` を保っているかを調べる）。`assume` に変えると「仕様どおりの実行」だけを歩く
2. 操作の選び方（action を一様 → 引数を一様）。引数の組の一様にする案もある
3. stuttering を選ばない
4. 乱数は SplitMix64、実行 `k` の種の混ぜ方（`k = 0` は `seed` そのもの）
5. 既定の範囲（`--scope 3`。`testgen` は 2）・`--runs 20`・`--steps 30`
6. 観測の構文を足さず、CLI の `--observe EXPR`（と MCP の `observe`）にした
7. 結果 JSON の `bounds` の形（`runs`・`steps`・`seed`・`generator`・`invariants`）。`counterexample-json.md` の `bounds` との関係
8. 部分ログの状態からの `enabled`: Round 20 で対応（11.6）
9. `trace` の `allowed` は、ずれた遷移の手前の状態（ずれが `invariant`・`structure` のときは出さない）

## 12. ITF との相互変換（Round 19）

Quint・Apalache が使うトレースの JSON 形式 **ITF（Informal Trace Format）** を、`trace` の入力にし、`testgen` の出力にする。
実装は `crates/uso800-core/src/itf.rs`。ITF の仕様の文書（Apalache の ADR-015）から自分で書いた（Quint・Apalache・itf-rs のコードは使っていない）。
**細部はすべて [案]**（推奨の案で進めた）。診断の番号は **E0720〜E0726**（E0701〜E0707 のログの診断と別の帯にした）。

| 向き | コマンド | MCP |
|---|---|---|
| ITF を読んで検査 | `uso800 trace spec.uso --itf trace.itf.json [--map map.json]` | `trace_check` の `itf`・`itf_path`・`itf_map`・`itf_map_path` |
| ITF をログに変える | `uso800 itf import spec.uso trace.itf.json [--map map.json] [--out FILE] [--plain]` | （`trace_check` が内部でやる） |
| ログを ITF に変える | `uso800 itf export spec.uso log.json [--out FILE] [--plain]` | — |
| テストケースを ITF で出す | `uso800 testgen spec.uso --format itf [--out DIR]`（`DIR/<id>.itf.json`。`--out` なしは ITF の配列を標準出力へ） | `testgen` の `format: "itf"`（`itf` に `{id, itf}` の配列） |

### 12.1 ITF の仕様で確かめたこと・確かめていないこと

文書（ADR-015。2023-09-14 と 2025-11-11 の改訂を含む）で**確かめた**こと（実装はこの範囲）:

- 最上位: `#meta`（任意の JSON）・`params`（文字列の配列。初期状態に値が要る定数の名前）・`vars`（必須。変数名の配列）・`states`（必須）・`loop`（任意。輪の始まりの状態の添字。輪は最後の状態まで）。拡張子の慣習は `.itf.json`
- 状態: `vars` の変数ごとに 1 つの値を持つオブジェクト（任意の `#meta` つき）
- 値: 真偽値・文字列・`{"#bigint": "-123"}`（整数は常にこの形。2023-09-14 の改訂）・配列（列）・`{"#tup": […]}`・`{"#set": […]}`（順序に意味なし）・`{"#map": [[キー, 値], …]}`（キーは任意の式）・レコード（`#` で始まらないキーのオブジェクト）・和型 `{"tag": …, "value": …}`・`{"#unserializable": "…"}`（まれ。ふつう誤り）
- Apalache への入力には `#meta.varTypes` が要る（uso800 の書き出しは埋めない。Apalache への入力は目的ではない）

**確かめていない**こと（読む側は、わかる限りゆるく受ける）:

- Quint の `--mbt` の `mbt::actionTaken`・`mbt::nondetPicks` の実際の JSON。Quint Connect の文書は、どちらも**状態のキー**で（`vars` にも載る）、`actionTaken` は文字列、`nondetPicks` は名前つきのフィールドを持つレコードで各フィールドが `Option`（値が無いことがある）と書く。`Option` が ITF でどう書かれるかは文書にない。読む側は `{"tag":"Some","value":x}`・`{"tag":"None",…}`・素の値のどれも受ける。書く側は素の値で書く
- `loop` と `#meta` の数が `#bigint` でなければならないか（文書の例は素の JSON の数）。読む側は両方を受ける
- 2025-11-11 の和型の改訂の中身（文書は「変更なし」とだけ書く）。unit の和型（`value` が `{"#tup": []}`・`{}`・`null`）だけを、タグ名の原子として読む
- 現行の Apalache・Quint の実際の出力との差（実物の ITF は手元になく、文書の形に合わせた手書きの題材で確かめた）

### 12.2 写像ファイル（JSON。`--map`・`itf_map`）

名前が同じなら既定で対応するので、`{}` や省略でもよい。キーは次のとおり（知らないキーは **E0721**）。

| キー | 意味 |
|---|---|
| `vars` | `{ "ITF の変数": "仕様のキー" \| null \| {"to": "仕様のキー", "owner": "atom"} }`。仕様のキーは、ログの `states` のキーと同じ（`status`・`Owner.name`・`sig:Name`）。`null` は無視。`owner` は、値が atom 1 つ（マップでない）のとき持ち主を決める（持ち主が `one sig` なら省ける） |
| `ignore` | 無視する ITF の変数の配列（Quint だけが持つ内部の変数など） |
| `ignore_unmapped` | `true` なら、対応のない変数を誤り（E0721）にせず無視する |
| `atoms` | `{ "ITF の文字列": "uso800 の原子の名前" }`。enum の値・`one sig` の名前に合わせるのに使う（`"UNPAID": "Unpaid"`） |
| `sigs` | `{ "sig の名前": ["atom", …] }`。どの sig の atom かを宣言する（abstract な sig・部分集合の sig・値に現れない atom） |
| `bits` | 整数のビット幅（1〜16。既定 4） |
| `actions` | `{ "ITF の action の名前": "仕様の action の名前" }` |
| `args` | `{ "action": { "仕様の引数": "nondetPicks の名前" } }`。書かなければ引数と同じ名前 |
| `missing` | ITF にない仕様の `var` のフィールド・`var sig` の扱い。`"unknown"`（既定。部分ログの `unobserved` にして SAT で埋める）か `"empty"`（空とみなす） |

### 12.3 値の写し方

ITF の状態 `i` はログの状態 `i`（番号が揃うので、ずれの報告の場所がそのまま ITF の場所になる）。**フィールド**の値は、列の型に従って行（タプルの配列）に写す。

| ITF の値 | 写し方（置き場所の列の型による） |
|---|---|
| 変数の値の外側が `#map`・レコード | 持ち主 → 値。キー（レコードはフィールド名）が持ち主の atom、値は残りの列に写す |
| 変数の値の外側が `#set`・配列・`#tup` | 持ち主から始まる行の集合（各要素が `#tup` か、1 項なら atom） |
| 変数の値が atom 1 つ | 持ち主が `one sig` のフィールドだけ（`owner` で指定もできる） |
| 文字列 | atom の名前（`atoms` で改名）。列が `String` 型なら `{"str": …}`（仕様に出てくる文字列リテラルだけ） |
| `#bigint`（素の整数も可） | 整数。列が整数でなければ **E0722**、`bits` の範囲外・64 ビット超は **E0723** |
| 真偽値 | 文字列 `"true"`・`"false"` の atom として。ただし `#map`（値が真偽値）のキー → `true` のものだけ入る集合の書き方は使える |
| 和型 `{"tag", "value"}`（value が unit） | タグ名の atom（enum の値） |
| 配列（`seq` のフィールド） | 添字つきの行 `[持ち主, 0, 要素]`…。ほかの型では集合として読む |
| `#map`（入れ子。`A -> B` のフィールド） | キー → 値を、列を 1 つずつ進めて行にする |
| `#unserializable` | その状態のその変数は**未知**（`null`。部分ログとして SAT で埋める） |
| 変数がない（`vars` に載らない仕様の `var`） | `missing` に従う（既定は `unobserved`） |

**写せないもの**（E07xx。場所は `states[i].変数.#map[j].key` のような ITF の位置）:

| 診断 | 例 |
|---|---|
| **E0720** | ITF の形の誤り（オブジェクトでない・`vars`/`states` がない・知らない最上位のキー・状態に変数の値がない・`loop` が範囲外）。並行のログ（`nodes`）は ITF にできない |
| **E0721** | 写像の誤り（知らないキー・値の型）。仕様にないフィールド・sig の名前、対応のない ITF の変数 |
| **E0722** | 集合の集合・集合の中のマップ・payload のある和型・入れ子の `#unserializable`・値の項数が型と合わない・整数を整数でない列に置く |
| **E0723** | 整数が `bits` の範囲外（必要な `bits` を案内する）・64 ビットを超える |
| **E0724** | atom の名前を決められない（enum の値でない文字列。値の一覧と `atoms` の書き方を案内する／abstract な sig・`var sig` の atom で sig が決まらない。`sigs` に書く） |
| **E0725** | `var` でないフィールドの値が、状態によって違う |
| **E0726**（警告） | 最後の状態以外に戻る `loop`（有限のログとして扱う）、仕様にない action の名前（指定なしにする） |

ITF を読んで作ったログを見たいときは `uso800 itf import`（`trace --itf` は内部で同じ変換をする。ログの側の診断 E0701〜E0706 の場所は、変換したログの JSON の位置）。

### 12.4 action（`mbt::actionTaken`・`mbt::nondetPicks`）

- 状態 `i`（`i ≥ 1`）の `mbt::actionTaken` が、遷移 `i-1 → i` の action（`actions[i-1]`）。状態 0 の値（Quint は `"init"`）は読み飛ばす。空の文字列・キーがない状態は「指定なし」（どの action でもよい。SAT・評価器が全部試す）。1 つも名前がなければ、ログに `actions` を付けない
- 名前は `actions` で仕様の名前に直せる。仕様にも `stutter` にもない名前は、警告（E0726）を出して指定なしにする
- `mbt::nondetPicks` は、仕様の action の引数ごとに、同じ名前（か `args` で決めた名前）のフィールドを読む。ほかのフィールドは無視する。値は atom・（`set` の引数は）集合・（`seq` は）配列・（2 項以上は）`#tup` の集合

### 12.5 `loop`

`loop` は**有限のログとして扱う**。最後の状態へ戻る（`loop` = 状態数 − 1）なら、`trace` の「最後の状態が無限に繰り返される」と同じ読みなので、何も言わない。それ以外は、警告 E0726 を出して輪を調べない（活性は有限のログでは調べない。今までどおり `not_checked`）。輪を調べるラッソの検査は、この版にはない。

### 12.6 書く側（ITF へ）と往復

- 変数は、仕様のすべての `var` のフィールド・`var sig` と、`var` でないフィールド（全状態に同じ値を書く）。`unobserved` に書いたものは変数にしない。値が `null`（未知）の状態は `#unserializable`
- フィールドは `#map`（持ち主 → 値）。値は、`one`・`lone` で 1 行だけなら atom、1 項の集合なら `#set`、列なら配列（添字が 0 から連続しないときは `#set` の `#tup`）、2 項以上は `#set` の `#tup`。整数は `#bigint`、`String` は文字列、`var sig` は `#set`
- 遷移の action があれば、`mbt::actionTaken`・`mbt::nondetPicks` を `vars` と各状態に足す（状態 0 は `"init"`、指定なしは空の文字列）
- `sigs`（`var` でない sig の原子の宣言）・`bits`・`testgen` のメタ情報（`id`・`kind`・`expect`・`reason`・`attempt`・`failed_guards`、ログの `description` など）は、ITF の `#meta.uso800`（`sigs`・`bits`・`log_meta`）に入れる（`#meta` は ITF が任意の内容を許す場所。`#meta` には `format: "ITF"` と `source: "uso800 版"` も入る）。読む側はこれを使って元のログに戻す。**ほかのツールが書いた ITF には `#meta.uso800` がない**ので、原子の宣言は写像の `sigs` と値の中身から決める
- 往復（ログ → ITF → ログ）は、行・原子の並びと、省略した空の関係を除いて、元のログに戻る（`crates/uso800-core/tests/itf.rs`）

### 12.7 限界

- 値の世界の違い: ITF の整数は無限、uso800 は有界の原子。集合の集合・payload のある和型・レコードの値（フィールドの束）は写せない。写せないものは黙って落とさず診断にする
- reject のケースは、ITF にすると前置きのトレース（状態の列）と、`#meta.uso800.log_meta.attempt`（拒むべき操作）になる。ITF に「拒む」を表す標準の欄はない。Quint Connect などで再生するときは、`attempt` を自分で読む
- 原子の名前は ITF の文字列そのまま（Quint の型つきの名前 `c1_OF_PERSON` もそのまま）。`one sig`・enum の値の名前の食い違いは `atoms` で直す
- Quint 自体の取り込み（`.qnt`）や、Apalache・Quint の実行はしない。ITF を介して結果だけ受ける
- 並行のログ（`nodes`）は ITF にできない（ITF は 1 本の状態の列）。`trace` が並べた `merge.merged_log` を `itf export` に渡す

### 12.9 Quint の実物の ITF での確認（Round 20。CI の `quint` ジョブ）

手書きの ITF ではなく、**Quint が実際に出す ITF** を通す。Round 20 では CI の `quint` ジョブ（`.github/workflows/ci.yml`・`scripts/quint-itf-test.sh`）で確かめた。いまの方針（decisions.md の 2026-11-26）では、Quint は手元で動かしてよい（CI は手動でだけ起動する）。ただし、この草案を直した時点の環境（2026-11-30）には Quint がなく、実物の Quint では再確認していない。手書きの ITF（`order-quint-run.itf.json`・`order-quint-run-bad.itf.json`）の流れは、`trace --itf --map` で動かして確かめた（前者は終了コード 0、後者は遷移 2→3 のずれで 1）。

- Quint の版は **`@informalsystems/quint@0.31.0`**（`.github/ci-deps/quint` のロックファイルで固定し、`npm ci` で入れる。node 22）。Quint が使う `tar` と `adm-zip` は、既知の脆弱性のない版に差し替えている（`package.json` の `overrides`）。そのため、Quint が Apalache を自分で取ってくる `quint verify` は、この入れ方では動かない（使うのは `quint run` だけ）
- `examples/conformance/order.qnt`: `examples/order.uso` と同じ意味の注文の Quint の仕様（自分で書いた）。`status: str -> str`・`refunded: str -> Set[str]`・Quint だけの `stepCount`。
  action は `payAction`・`shipAction`・`cancelAction`・`refundAction`（`nondet order = …oneOf()` を 1 つ）。写像は `order-quint-run.map.json`
- `examples/conformance/order-cancel-shipped.qnt`: `CANCELLABLE` に `SHIPPED` を足した、わざと違う仕様（出荷済みもキャンセルできる）
- ジョブがすること: `quint run <qnt> --mbt --seed=1 --verbosity=0 --max-steps=15 --n-traces=100 --max-samples=2000 --out-itf=DIR/out_{seq}.itf.json` でトレースを作り、
  すべてに `uso800 trace examples/order.uso --itf F --map examples/conformance/order-quint-run.map.json` を通す。
  **`order.qnt` のトレースは全部「仕様どおり」（終了コード 0）、`order-cancel-shipped.qnt` のトレースは 1 本以上ずれ（終了コード 1）**。0・1 以外は失敗。トレースは成果物に残す
- 手元・`check` ジョブでは、Quint の代わりに手書きの ITF（`order-quint-run.itf.json`・`order-quint-run-bad.itf.json`。Quint の `--mbt` の出力の形をまねた）で、同じスクリプトの同じ流れを通す

**確かめられていない点**（Round 20 の時点の記述。decisions.md の Round 20 の記録では、CI の `quint` ジョブで 100 本ずつ通し、正しい仕様はすべて仕様どおり、出荷済みを取り消せる仕様は、ずれと「出荷済みの取り消しを含む」が 1 本ずつ一致した。以下は、そのジョブを回す前の「未確認」の一覧）: Quint の公式の文書（`quint run --help`・model-based-testing のページ）で確かめたのは、`--mbt`・`--out-itf`（`{seq}` を番号にできる）・`--n-traces`・`--max-steps`・`--max-samples`・`--seed`・`--verbosity`
という引数があること、`--mbt` が状態に `mbt::actionTaken`・`mbt::nondetPicks` を足すこと、`nondetPicks` の値が `{"tag":"Some","value":…}` で書かれること（文書の出力例）、数が `{"#bigint": …}` で書かれること、までである。次は**実物で確かめていない**:

1. `order.qnt` の構文・型が通ること（Quint がない環境で書いた）。`str -> str` のマップ・`Set[str]` の値・`mapBy`・`nondet … oneOf()` の使い方
2. `--n-traces` が違反なしのとき「最も長いトレース N 本」を出すこと（文書の記述）と、出力ファイル名（`{seq}` の置換。置換されなくても `*.itf.json` を全部読むのでよい）
3. `mbt::actionTaken` が、`any { … }` の中の名前つきの action（`payAction` など）になること（文書は「いちばん内側の action」）。ガードが偽の枝（`oneOf()` が空集合）で `nondetPicks` が残らないこと
4. `Set()`（空集合）が `{"#set": []}`、`str -> Set[str]` が `{"#map": [[キー, {"#set": […]}]]}` で書かれること（ITF の文書の形としては想定どおり）
5. 乱択のトレースの中に「出荷済みのキャンセル」が（指定の本数・長さで）含まれること。含まれなければジョブは失敗する（本数・長さ・種を調整する）

### 12.8 [案] と、確認したいこと

1. 写像ファイルの形（12.2）と、名前が同じなら既定で対応すること。対応のない変数を誤り（E0721）にして、無視は `ignore`・`ignore_unmapped` で明示させること
2. ITF にない仕様の `var` を「未知」（`unobserved`）として SAT で埋めること（`missing: "empty"` で空にもできる）。埋めて通ることは「実装がその値を持っていた証拠ではない」（8.6）
3. `loop` は有限のログとして扱い、最後の状態以外に戻るときは警告を出すこと
4. action は `mbt::actionTaken`・`mbt::nondetPicks`（Quint の `--mbt`）だけを標準の入口にし、名前がなければ指定なし（部分ログの規則）にすること。`Option` の読み方（12.1）
5. 診断の番号 E0720〜E0726（別の帯）
6. `testgen --format itf` の出し方（`--out` はディレクトリ。`<id>.itf.json`）、メタ情報を `#meta.uso800` に入れること、reject は `attempt` を持った前置きのトレースになること
7. 整数が `bits` に入らないとき、自動で広げず誤り（E0723）にして必要な `bits` を案内すること
8. （Round 20）Quint の実物の確認は CI の `quint` ジョブだけで行い（版は 0.31.0 に固定）、この環境では未確認（12.9）。写像は `order-quint-run.map.json`、仕様は `order.qnt`
