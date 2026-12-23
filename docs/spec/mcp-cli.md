# uso800 CLI と MCP ツール 草案（Round 4）

状態: 草案。[決定] は決めたこと、[案] はこの草案での提案です。

## 1. CLI

```
uso800 check <file.uso> [--cmd NAME|INDEX | --all] [--next N] [--json] [--plain] [--solver batsat|cadical] [--timeout SEC]
uso800 run   <file.uso> [--cmd NAME|INDEX | --all] [--next N] [--json] [--plain] [--solver batsat|cadical] [--timeout SEC]
uso800 test  <file.uso> [--json] [--plain] [--solver batsat|cadical] [--timeout SEC]   # test expect・example・関係のテストをすべて実行
uso800 test  <file.uso> --against REF.uso [--mutants N [--seed S]]   # 参照の仕様でも実行して比べる（18 章）
uso800 eval  <file.uso> [--cmd NAME|INDEX] [--state N] [--expr EXPR | --table NAME] [--inst-from FILE.json]... [--max-tuples N] [--json] [--plain]   # インスタンスの上で式を評価（--expr なしは REPL。--table は述語・関数の表。22 章）
uso800 parse <file.uso> [--json] [--plain] # 構文解析と型検査だけ
uso800 dot   <result.json|->               # 結果 JSON から Graphviz を出力（5 章・10 章）
uso800 req check <X.requirements.md> [<X.uso>] [--json] [--plain]   # 要件ファイルと仕様の突き合わせ（19 章）
uso800 diff  <before.uso> <after.uso> [--json] [--plain]            # assert・invariant・init の差と強さの変化（19 章）
uso800 hook  post-tool-use | stop          # Claude Code の hook から呼ぶ（19 章）
uso800 mcp                                 # MCP サーバー（stdio）
```

`check`・`run` の追加のオプション（`--fork`・`--new`・`--anchor`・`--minimize`・`--maximize`・`--certify`・`--unbounded` など）は 8〜17 章、
`trace`・`testgen`・`simulate`・`enabled`・`itf`・`lean` は 6・11 章に、`export` は 20 章にある。`uso800 --help`（`-h`・`help`）と、`uso800 <コマンド> --help`（`-h`。たとえば `uso800 lean --help`）は、どれも全体の使い方を標準出力に出して終了コード 0。`uso800 --version`（`-V`）は版を出す。
引数なし・知らないコマンドは、使い方を標準エラーに出して `64`。

- [決定相当] `--cmd` を省くと、`check` は `check` コマンドだけ、`run` は `run` コマンドだけをすべて実行する。`--cmd` で名前か番号を渡したときは、コマンドの種類によらず、そのコマンドを実行する（`uso800 run order.uso --cmd 0` は、0 番の `check ShippedIsFinal` を実行する）。ファイルのすべてのコマンドを回すのは `--all`（13 章）（2026-11-30: 実装に合わせて直した。以前は「`--cmd` を省くとファイル内のコマンドをすべて実行する」）
- **未実装**（[案] のまま）: CLI からスコープを上書きする `--steps 12`・`--scope Order=5`。CLI にこのオプションはなく、付けると「知らないオプション」で `64` になる。スコープは `.uso` のコマンドに書く。上書きできるのは MCP の `check` の `bounds` だけ（4 章）（2026-11-30: 以前は「`--steps 12` や `--scope Order=5` で上書きできる」）
- [案] 終了コード: `0` = 反例なし／例あり、`1` = 反例あり／例なし／デッドロックあり、`2` = 仕様のエラー、`3` = 時間やメモリの上限。対象のコマンドが 1 つもないとき（`check` に `check` コマンドがない、など）は `0` で、テキストは「check コマンドがありません」（「run コマンドがありません」）、`--json` は `[]`
- [案] 使い方の誤り（知らないオプション、読めないファイル、まだない機能）は `64`（sysexits の EX_USAGE）。Round 5 の実装で追加
- [案] Round 6 で追加: まだ対応していない機能（status `unsupported`）は `2`、`timeout`・`resource_limit` は `3`、uso800 自身の誤り（`internal_error`）は `70`（EX_SOFTWARE）。複数のコマンドを実行したときは、いちばん大きい値
- [案] `uso800 check` はファイルの `check` コマンドを、`uso800 run` は `run` コマンドをすべて実行する。`--cmd` は名前か番号（`check` と `run` を通した 0 からの番号）で、種類によらず1つ選ぶ。名前は、`check` なら assert の名前（`check deadlock` は `deadlock`）、`run` なら `run 名前 { … }` の名前か述語の名前で、名前のないコマンドは番号で選ぶ。名前が複数に当たったら `64` で候補を出す。名前も番号も当たらないときも `64`（候補を並べる）
- [案] 型検査の警告（E0410 など）は、テキスト表示では stderr に `警告 [E0410] 3:5  メッセージ`（`[コード] 行:桁  メッセージ`）の形で先に出す（Round 7）。`--json` では結果の `diagnostics` に入る。未対応・上限超過などの理由には、エラーだけを出す
- [案] `--json` は、実行したコマンドが1つなら結果のオブジェクト、複数なら配列（`--all` は 13 章の形）。`uso800 test --json` は `{ schema_version, tests: [{ name, expect, outcome: pass|fail|skipped, status, bounds, core?, suite?, relation?, result?, diagnostics? }], suites? }`（`suites` は `test suite` があるときだけ）。`expect` は `sat`・`unsat`・`theorem`・`example`。`example` も実行する（代入したインスタンスが制約と本体を満たせば `pass`、満たさなければ `fail` で、反した制約を `core` に示す）。`skipped` は未対応（`unsupported`）・時間切れ（`timeout`）などで決着しなかったテストで、終了コードは `fail` が `1`、`skipped` はその `status` の終了コード（未対応は `2`、時間切れは `3`）。テキストの合格・不合格の印は、遊び心ありが「合格」「不合格」「おやすみ」、`--plain` が `PASS`・`FAIL`・`SKIP`（2026-11-30: 実装に合わせて直した。以前は「`example` はまだ扱わず `skipped` にする（終了コードには影響しない）」）
- Round 5 で実装したのは `uso800 parse` だけ（いまは上のコマンドがすべてある）。`--json` の出力は MCP の `parse` と同じ形（`{ schema_version, ok, diagnostics }`）。成功したときの表示は、遊び心ありが「読めました！ 宣言 N 個・コマンド M 個」、`--plain` が「OK: 宣言 N, コマンド M」。仕様のエラーは終了コード `2`
- 仕様ファイルの大きさの上限は 14.2 章

### 1.1 表示の口調

[決定] CLI は遊び心あり。`--plain` で真面目な表示になる。JSON と MCP は常に真面目。

| 結果 | 遊び心あり | `--plain` |
|---|---|---|
| 反例あり | `0o0 嘘はっけん！ EveryOrderShips は守られていません` | `違反: EveryOrderShips` |
| 反例なし | `-u0 嘘は見つかりませんでした（Status 4・Item 2・Order 3・10 steps のスコープで）` | `反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）` |
| デッドロック | `0o0 行き止まりはっけん！ 何もできない状態があります` | `デッドロック: state 2 で行き止まり` |
| デッドロックなし | `-u0 行き止まりは見つかりませんでした（… のスコープで）` | `デッドロックなし（スコープ: …）` |
| 例あり | `ほんとの例も見つけました` | `例あり` |
| 例なし | `その条件を満たす例は見つかりませんでした（A 2 のスコープで）` | `例なし（スコープ: A 2）` |
| 時間切れ | `時間切れです` | `タイムアウト` |
| 未対応 | `まだ対応していません:`（理由の診断が続く） | `未対応:` |
| 仕様のエラー | `仕様が読めません（1 か所）` | `エラー: 1 件` |

（2026-11-30: 実装に合わせて直した。以前は `範囲` と書いていたが、画面は `スコープ` で、デッドロックの `--plain` は状態の番号を出す）

- [決定] どちらの口調でも、反例なしのときは「どこまで調べたか」を必ず書く

#### 1.1.1 顔と色

遊び心ありのテキスト表示では、結果の行の先頭に顔を 1 つ付ける。名前の `00` を目、`u` を舌に見立てたもの（実装は `crates/uso800-cli/src/face.rs`）。

| 顔 | 場面 |
|---|---|
| `0u0` | 探しているとき（`0u0 探しています…`） |
| `0o0` | 嘘を見つけた（`嘘はっけん！`） |
| `-u0` | 嘘は見つからなかった。調べた範囲だけなので、片目は開けたまま |
| `-u-` | どんなに長いトレースでも、嘘は見つからない（無界の検査で決着） |
| `-_-` | 空振り（前提が成り立たないので、何も確かめていない） |

- [決定] 上の 5 つの対応（2026-12-22。持ち主が選んだ）
- [決定] 顔は遊び心ありの表示だけ。`--plain`・`--json`・MCP の文言は変えない
- [案] 表にない結果のうち、似た意味のものには同じ顔を付ける。行き止まりあり（`行き止まりはっけん！`）と、`uso800 trace` のずれ（`実装の嘘はっけん！`）は `0o0`。行き止まりなしと、シミュレーションで見つからなかったときは `-u0`
- [案] それ以外の結果（例あり・例なし・帰納的かどうか・時間切れ・未対応・仕様のエラー・ログが仕様どおり）には、顔を付けない
- [決定] 端末に直接出すときは、`0o0` の行の「はっけん！」までを赤い太字にする。環境変数 `NO_COLOR` が空でないとき、`TERM=dumb` のとき、パイプやファイルに渡すときは、色を付けない
- [案] `check`・`run`・`simulate` の検査中は、標準エラー出力が端末のときだけ `0u0 探しています…` を出し、終わったら消す。`TERM=dumb`・`--plain`・`--json` では出さない

### 1.2 反例のテキスト表示（例）

```
# check EveryOrderShips
0o0 嘘はっけん！ EveryOrderShips は守られていません
  スコープ: Status 4・Item 1・Order 2・6 steps（有界の検査です）

  static   items: O0=I0
  state 0  status: O0=Unpaid  ← ここから state 0 に戻り続けます
           refunded: （空）

  O0 は Shipped にならないまま、state 0 以降を繰り返します
  （examples/order.uso:46  all o: Order | eventually o.status = Shipped）
```

`uso800 check examples/order.uso --cmd EveryOrderShips` の実際の出力。先頭の `# check 名前` 行は、コマンドごとに付く（`--plain` も同じ）。`--plain` は、`←` の注釈が `[state 0 に戻り続ける]` になる。
（2026-11-30: 実際の出力に貼り直した。以前の例は、名前が `範囲`・`order.uso:46`・状態の数が実際と違った）

## 2. MCP ツール

[決定] 公式の rmcp crate を使い、stdio で始める。サーバーの中で LLM は呼ばない。

| ツール | 入力 | 出力 | 用途 |
|---|---|---|---|
| `list_commands` | `{ source? }` または `{ path? }` | `{ cheatsheet, file }`（文法の早見表と、ファイル内のコマンド・テストの一覧。`file.tests` は `test` ツールが流すもの。`test expect` に続けて `example`。`example` は `expect: "example"`、`relation` はなし） | 最初に読む |
| `parse` | `{ source }` または `{ path }` | `{ ok, diagnostics }` | 構文と型のチェック |
| `check` | `{ source/path, command?, bounds?, limits?, timeout_seconds?, minimize?, maximize?, no_vacuity?, no_fairness?, no_overflow_check?, inst_from?, inst_from_path?, loop_state?, permute_labels? }` | `{ ok, results: [結果 JSON + result_id], … }`（[counterexample-json.md](counterexample-json.md)） | `check` と `run` の両方 |
| `explain` | `{ result_id, focus?: { state?, atom?, property? }, limits? }` | 反例の詳細（切り詰めた部分の続き、部分式の値） | 反例を調べる |
| `eval` | `{ result_id, expr, state? }` | 式の値 | 反例に対して式を評価する |
| `test` | `{ source/path, timeout_seconds?, against/against_path?, mutants?, seed? }` | テストごとの結果 | `test expect`・`example`・関係のテスト |
| `diff_spec` | `{ before, after }`（`before_path`・`after_path` も可） | 変わった assert・invariant・init の一覧 | AI が性質を弱めていないかの確認 |
| `req_check` | `{ requirements, source }` か `{ requirements_path, path? }` | `{ ok, requirements, issues, diagnostics }` | 要件ファイルと仕様の宣言の突き合わせ（19 章） |
| `formalize_compare` | `{ source/path, candidates?, formulas?, scope?, timeout_seconds? }` | `{ ok, candidates, pairs, groups, witnesses, scope, timed_out, issues, diagnostics }` | 式の候補どうしの分かれ目の例（formalize.md の 2 章） |
| `formalize_draft` | `{ requirements/requirements_path, source?/path? }` | `{ ok, text, items, existing, issues, requirement_issues, diagnostics }` | 要件の表から宣言の骨組み（formalize.md の 3 章） |
| `formalize_import` | `{ input/input_path, format? }` | `{ ok, format, text, sigs, issues, diagnostics }` | SQL・JSON Schema・OpenAPI から sig の骨組み（formalize.md の 4 章） |

ツールは全部で 17 個（上の 8 個、`trace_check`・`testgen`（6 章）、`lean_export`（9 章）、`explore`・`simulate`・`enabled_actions`（11 章）、`formalize_compare`・`formalize_draft`・`formalize_import`（[formalize.md](formalize.md)。Round F））。

- [案] `check` は `result_id` を返し、`explain` と `eval` はそれで結果を参照する（同じ大きな JSON を何度も送らない）
- [案] `outputSchema` を付けて `structuredContent` で返し、同じ JSON をテキストでも返す（MCP の推奨）
- [案] 仕様のエラーは通常の応答として返す（`isError` は使わない）。`isError: true` はサーバー内部の障害だけ

### 2.1 Claude Code での流れ

```
意図を聞く → list_commands → .uso を書く
  → parse（エラーなら fix を当てて直す）
  → check（小さい範囲から）
  → 反例があれば explain / eval で調べ、Claude が要約する
  → 仕様（モデル）の誤りなら直す
  → assert・invariant・init を変えたくなったら diff_spec を見せて人が承認する
```

- [決定] AI は性質（assert）を勝手に弱めない。変えるときは人が承認する

## 3. 試作で測ること

| 項目 | 測り方 | 目安（見積もり） |
|---|---|---|
| CLI のバイナリ | `cargo build --release` を strip したあとのサイズ。MCP あり／なしで比べる | 数MB〜15MB |
| WASM | コアだけをビルドしたサイズと、gzip 後のサイズ | 1〜3MB（gzip で1MB前後） |
| 解く速さ | 2つの題材で、スコープ 3〜8・steps 5〜20 の組み合わせごとに `translate_ms` と `solve_ms` を記録 | まだ見積もれない |
| 変数と節の数 | 結果 JSON の `stats` | — |

- **未実装**（[案] のまま）: `bench/` に CSV で残し、CI で前回と比べること。`bench/` はなく、CI にも入っていない。代わりに `scripts/bench-translate.mjs`（`--out` で JSON に残し、`--compare` で前回と比べる）を手元で回す（2026-11-30: 以前は「`bench/` に CSV で残し、CI で前回と比べる」）

## 4. Round 8 の実装（[案]）

### MCP サーバー

- rmcp 3.11（`server`・`macros`・`transport-io`）と tokio（current_thread）。tokio などは `uso800-mcp` だけが使い、core と WASM には入れない
- どのツールも出力は `{ schema_version: "0.1", ok, ... }` のオブジェクトで、`outputSchema` を付けて `structuredContent` とテキストの両方で返す。`ok` は「実行できたか」で、反例があっても `true`
- 仕様の誤りは通常の応答（`diagnostics`）。使い方の誤りは `errors: [{ kind, message, message_en }]`。`kind` は `usage`・`not_found`・`no_solution`・`eval`、時間切れの `timeout`（E0902）。`isError: true` はサーバー内部の障害だけ
- `check` の `bounds.scopes` に仕様にない名前を渡すと使い方の誤り。候補に出すのは sig と enum の型の名前だけ（enum の値は出さない。2026-11-30）
- `check` の出力は常に `results` の配列（MCP の structuredContent はオブジェクトでないといけないため、2章の「複数なら配列」と違う）。各結果に `result_id`（`res_0001` の形）・`truncated`・`omitted`（`{ atoms, tuples, states }`）。`command` を省くと `check` と `run` のコマンドをすべて実行する（CLI の `--all` と同じ。CLI の `check`・`run` は片方だけ）。スコープは `bounds: { default, steps, bits, scopes: { Sig: n } }` で上書きできる。`limits` の既定は `max_atoms` 40・`max_tuples` 40・`max_states` 12（`explain`・`eval` は 400・400・200。最大 100000）。結果は直近の 64 件まで保存する
- `explain { result_id, focus?: { state?, atom?, property? }, limits? }`: `focus` なしは切り詰める前の結果、`state` はその状態の全関係、`atom` は id か表示名でその原子が出てくる関係、`property` は性質（assert・invariant・init の名前、またはコマンドの名前）の式の部分式の値（`{ kind, name, whole, focus }`。`focus` は式・`values_by_state`・`subterms` の木で、深さ 3 まで・各階層 8 項目まで）
- `eval { result_id, expr, state? }`: 値は `{ kind: "bool", value }`・`{ kind: "int", value, undefined }`・`{ kind: "set", arity, tuples, count, truncated, omitted }`。出力にはほかに `display`（文字列表示）と `type` が付く。式の構文・型の誤りは `diagnostics`、状態の番号の誤りは `errors`（`usage`）
- `diff_spec { before, after }`（`before_path`・`after_path` も可）: `items[{ kind, name, change, classification, evidence, risk, note, … }]` と `summary { added, removed, changed, unchanged, needs_approval }`。`kind` は `assert`・`invariant`・`init`・`fair`（操作の公平性。`name` は操作の名前。足す・強めるは `assumption_added`・`assumption_strengthened`、外す・弱めるは承認なし）、`change` は `added`・`removed`・`changed`。`classification` は `same_in_scope` / `stronger` / `weaker` / `incomparable` / `unclassified`。`risk` は `assertion_removed`・`assertion_weakened`・`assertion_unclassified`・`assumption_added`・`assumption_strengthened`（invariant・init・fair の追加、強くなった・どちらでもないもの）で、1つでもあれば `needs_approval: true`
- 診断コード: `E0001` ファイルを読めない、`E0002` `source`・`path` の指定が不正、`E0003` ソースが大きすぎる（14.2）

### `uso800 eval`

```
uso800 eval <file.uso> [--cmd NAME|INDEX] [--state N] [--expr EXPR] [--json] [--plain]
```

- `--cmd` を省くと、最初に解（反例・例）があるコマンドを使う。`--expr` がなければ標準入力の REPL（`:state N`・`:help`・`:quit`）
- 式で使える名前: 反例の値の名前（`s` など）、仕様の名前、atom の表示名（`S0` など）
- 終了コード: `0` 評価できた、`1` 解がない、`2` 仕様か式の誤り、`64` 使い方の誤り

### `--next`

- `uso800 check|run <file> --next N`: 最初の解を含めて最大 N 個。2つ目からは「別の例（2/3）」「別の反例（2/3）」、打ち止めなら「これで全部です（全 N 個）」

### 測った値（3章）

| 項目 | 値 |
|---|---|
| CLI のバイナリ（release・strip 後） | mcp あり 5.33 MB、なし 2.04 MB（Round 8 の測定。2026-11-30 の mcp あり・cadical なしの release は strip 後 10.7 MB で、機能が増えた分だけ大きくなっている） |

## 5. Round 9 の実装（[案]）

### `uso800 dot`

```
uso800 dot <result.json | -> [--index N] [--state N]
```

- 結果 JSON（`--json` の出力。`-` は標準入力）から Graphviz の DOT を出す。`digraph uso800 {` で始まり、原子はノード（sig ごとに色分け、enum は楕円）、2項の関係は矢印、3項以上は菱形のノードから各原子への線、1項の関係はノードのラベル
- 配列の結果は `--index`（既定 0）で選ぶ。トレースは `--state`（既定 0）の状態を、状態 0 に差分を当てて復元し、その状態で増えた辺を赤の太線にする
- 解がない結果は終了コード 2（「図にできるインスタンスがありません（status: …。反例・例が見つかった結果を指定してください）」）。`--index`・`--state` が範囲外のときも 2。`check --all --json` の `{ schema_version, summary, results }` も渡せる（`results` を配列として読み、`--index` で選ぶ。2026-11-30）

### ブラウザ（`web/`）

- `scripts/build-web.sh` で wasm をビルドして `web/uso800.wasm` に置き（コミットしない）、`web/` をローカルの HTTP サーバーで開く。使い方は `web/README.md`
- `web/uso800.mjs`: `load()` が `{ parse, commands, check, explore }`（Promise）を返す（`explore` は 12 章）。ブラウザと node の両方で動く
- 例（perm.uso・order.uso）は HTML に埋め込み、`scripts/sync-web-examples.mjs --check` で `examples/` との食い違いを見つける（`scripts/check-all.sh` が回す）

## 6. Round 12 の実装（[案]）

Lean 4 との組み合わせと、実装とのずれを探すコマンドを足しました。詳しくはそれぞれの文書にあります。

### CLI

```
uso800 lean    <file.uso> [--out DIR] [--module NAME] [--no-results] [--plain]
                                      # 仕様と反例を Lean 4 のコードに書き出す（lean4.md の 10 章）
uso800 export  kani <file.uso> [--out FILE] [--scope SPEC | --cmd NAME|INDEX] [--impl PATH] [--unwind N] [--plain]
uso800 export  ts   <file.uso> [--out FILE] [--pbt FILE] [--scope SPEC | --cmd NAME|INDEX] [--plain]
                                      # 仕様から Kani のハーネス（Rust）と実行できるモデル（TypeScript）を書き出す（Round 29。impl-design.md の 3.1・3.2・3.4）
uso800 trace   <file.uso> <log.json|-> [--json] [--plain]
                                      # 実装のログが仕様で許されるかを調べる（conformance.md の 2〜3 章）
uso800 testgen <file.uso> [--count N] [--steps K] [--scope N] [--bits B] [--rejects R] [--cover ACTION[,ACTION…]] [--single-term] [--json] [--out FILE] [--plain] [--format json|itf|trace] [--timeout SEC]
                                      # 実装のテストケース（受け入れるべき・拒むべき）を作る（conformance.md の 4 章）
```

- `check inductive <assert> for …` は新しいコマンドの形で、`uso800 check` がほかの `check` と一緒に実行する（[grammar.md の 12 章](grammar.md)）
- 終了コード: `trace` は `conforms` 0・`diverges` 1・`invalid_log` と `unsupported` 2・`internal_error` 70。`testgen` は範囲内に受け入れるケースがなければ 1。`lean` は書き出せなければ 2（`unsupported` と同じ）。使い方の誤りはどれも 64

### MCP ツール

| ツール | 入力 | 出力 | 用途 |
|---|---|---|---|
| `trace_check` | `{ source/path, log/log_path }` | `trace` の結果 JSON | 実装のログを仕様に照らす |
| `testgen` | `{ source/path, count?, steps?, scope?, … }` | テストケースの JSON | 実装のテストを作る |

- `check` は `check inductive` の結果（`result.inductive`）もそのまま返す。`list_commands` の `target` は `inductive`
- `testgen` の入力の上限は `count` 20・`steps` 30・`scope` 6。ケースは切り詰めない（ログとして読めなくなるため）
- `lean_export` は 9 章（Round 15）で足した

## 7. Round 13 の実装（[案]）

- `uso800 trace` と MCP の `trace_check` は、部分ログ（値の `null`、最上位の `unobserved`）を受ける。未知があるときだけ SAT で埋め、結果に `result.partial` を足す（[conformance.md の 8 章](conformance.md)）。未知を含むログが上限（200 状態）を超えたら status `resource_limit`、終了コード 3
- `uso800 lean` は整数を `BitVec N` で書き出す。整数を使う仕様では、構造体と定理が幅 `N` を引数に取る（[lean4.md の 11 章](lean4.md)）

## 8. Round 14 の実装（[案]）

```
uso800 check|run <file.uso> --solver batsat|cadical   # cadical は feature `cadical` のときだけ（なければ終了コード 64）
uso800 check|run <file.uso> --certify [--certify-dir DIR]   # 「反例なし」の LRAT の証明書を Lean の検査器で確かめる（certificate.md）
```

- `uso800 trace` と MCP の `trace_check` は、ノードごとのログ（`nodes`）も受ける。`--max-events N`・`--max-search N`（MCP は `max_events`・`max_search`。`--max-events` の既定は 100、`--max-search` の既定は 20000）。上限を超えたら `resource_limit`、終了コード 3（[conformance.md の 9 章](conformance.md)）
- `uso800 trace` と MCP の `trace_check` は、1 つの遷移で試す引数の組の数に上限を持つ（Round 117）。`--max-assignments N`（1〜4294967295。MCP は `max_assignments`。既定 1048576 = 2^20）。ログの `actions` に引数が書かれていない遷移で、固定されていない引数の定義域の積（試す action の合計）が上限を超えたら、総当たりの前に status `resource_limit`・診断 `E0903`・終了コード 3 で断る。MCP の `max_assignments` は、0 や 4294967295 を超える値を `usage` のエラーにする（[conformance.md の 2 章](conformance.md)）
- 証明書が `failed` のときの終了コードは 70
- Lean のファイルの中からは `#uso800 check "x.uso"` で呼べる（[lean4.md の 14 章](lean4.md)）

## 9. Round 15 の実装（[案]）

- MCP に `lean_export`（`{ source/path, module?, no_results?, max_chars? }` → Lean のコード・統計・診断。`max_chars` の既定は 100000、最大 2000000）。ツールは 10 個になった（いまは 13 個。2 章）
- `--certify[=native|kernel]`: `kernel` は Lean のカーネルだけで確かめる（遅い。既定の上限 3000 節・LRAT 800 行、超えたら `skipped`。環境変数 `USO800_KERNEL_MAX_CLAUSES`・`USO800_KERNEL_MAX_STEPS` で変えられ、0 は無制限）。`--certify` の値が native・kernel 以外なら `64`。どちらのモードでも、回路から CNF への変換の検算が動く（[certificate.md の 9〜11 章](certificate.md)）
- `uso800 testgen` の表示: 拒むべきケースに、どのトレースのどの状態か・状態の中身・偽のガードを添える（JSON は変えない）

## 10. Round 17 の実装（[案]）

```
uso800 check <file.uso> --unbounded [--max-k N] [--liveness recurrence-diameter|k-liveness|auto]   # 使える check だけを無界の検査にする（N は 1〜512、既定 64）。--liveness は活性の方式（既定は auto。Round 45 で recurrence-diameter から変えた。auto は k-liveness を k ≤ 8 で先に試してから直径。Round 35。17.6.6。k-liveness だけ・recurrence-diameter だけも選べる。Round 25。grammar.md の 17.6.5）
uso800 dot <result.json|-> [--theme theme.json] [--project Sig|Sig=Atom]... [--dark] [--plain]   # --plain は受け付けて何もしない（2026-12-01）
```

- 追記（2026-11-29）: `uso800 dot` に渡すのは `.uso` ではなく、`check`・`run` の結果 JSON（`-` は標準入力）。初めの版はここを `<file.uso>` と書いていた（実装は初めから結果 JSON）

- `--unbounded`・`--max-k`・`--liveness` は `check` だけ（`run`・`test` に付けると「使えません」で `64`）。`--max-k` が 1〜512 の外なら `64`
- 無界の検査（`unbounded steps`）の書き方と結果は [grammar.md の 17 章](grammar.md)。決着しないときは `resource_limit`（終了コード 3）
- `uso800 dot` のテーマと射影は [web.md の 6・7 章](web.md)
- 公平性（`fair action`）の仮定は、結果 JSON の `bounds.fairness` と CLI の 1 行に出る（[grammar.md の 18 章](grammar.md)）

## 11. Round 19 の実装（[案]）

```
uso800 test <file.uso>                                  # assert P is sufficient for Q などの関係のテストと test suite も実行する
uso800 run|check <file.uso> --fork K | --new init|config|trace [--anchor N] [--next M]
uso800 simulate <file.uso> [--runs N] [--steps M] [--seed S] [--scope N] [--bits B] [--invariants claim|assume]
                           [--assert NAME] [--observe EXPR] [--out FILE] [--cases FILE] [--rejects K] [--timeout SEC] [--json] [--plain]
uso800 enabled <file.uso> (--cmd NAME|INDEX [--state N] | --log LOG.json [--step K]) [--body] [--timeout SEC] [--json] [--plain]
uso800 trace <file.uso> --itf <trace.itf.json> [--map map.json]
uso800 itf export|import <file.uso> <入力> [--map FILE] [--out FILE] [--plain]   # --map は import だけ。--plain は受け付けて何もしない
uso800 testgen <file.uso> … --format itf [--out DIR]                   # DIR に <id>.itf.json を 1 ケース 1 ファイルで書く
```

- 性質の関係のテスト（`assert P is sufficient for Q`・`is necessary for`・`is consistent with`・`is inconsistent with`）、`test suite for 述語`、`is checked`: [grammar.md の 19 章](grammar.md)。結果 JSON は [counterexample-json.md の 9 章](counterexample-json.md)
- 探索の操作（fork・new init・new config・new trace）: [explore.md](explore.md)。指定の誤りは `E0010`〜`E0013`（終了コード 64）。結果 JSON は [counterexample-json.md の 11 章](counterexample-json.md)
- ランダムなシミュレーションと、いま有効な操作の一覧: [conformance.md の 11 章](conformance.md)。`simulate` の結果は常に `bounds.complete: false`（乱択なので、見つからなくても成り立つとは言えない）
- ITF との相互変換: [conformance.md の 12 章](conformance.md)。写せない値は `E0720`〜`E0725`、警告は `E0726`
- MCP: `explore`（`{ result_id, op, k?, count? }`）、`simulate`、`enabled_actions` を足した。`trace_check` に `itf`・`itf_path`・`itf_map`・`itf_map_path`、`testgen` に `format: "itf"`、`test` に `suites` と関係のテストの `relation`。ツールは 13 個になった

## 12. Round 20 の実装（[案]）

- `uso800 check --unbounded`（と `for … but unbounded steps`）は、活性（`always eventually P`・`eventually P`・`always (P implies eventually Q)`・`eventually always P`）にも効く。結果の `result.unbounded.method` は安全性が `k-induction`、活性が決着をつけた方式（`recurrence-diameter` か `k-liveness`。既定は `auto`。[grammar.md の 17.6](grammar.md)）
- `uso800 enabled --log … --step K` と MCP の `enabled_actions` は、未知を含むログ（部分ログ）でも答える。操作ごとに `enabled`（どう埋めても有効）・`maybe`（未知によっては有効）・`disabled`。ログに合う埋め方がなければ `consistent: false`（終了コード 1）（[conformance.md の 11 章](conformance.md)）
- `uso800 trace` は、列の引数を書いた部分ログも受ける（[conformance.md の 8 章](conformance.md)）
- `uso800 lean` は、述語・`invariant`・操作の中の時相演算子、公平性、操作の列の引数を書き出す（[lean4.md の 18 章](lean4.md)）
- ブラウザ版に探索の操作のボタン（[web.md の 9 章](web.md)、[explore.md の 7 章](explore.md)）。wasm の API は `explore(src, {cmd, op, k?, anchor?, count?, via?})`
- CI の `quint` ジョブ: Quint（版を固定）の実物のトレースを `uso800 trace --itf` に通す（`scripts/quint-itf-test.sh`）

## 13. 全部のコマンドを回す（`--all`。イシュー #23）

MCP の `check` ツールは `check` と `run` の両方を回すが、CLI の `check`・`run` は片方だけだった（1 章）。CI で「反例なし」と「空振りしていない（sat）」を 1 回で集めるため、次を足した。

```
uso800 check <file.uso> --all [--json] [--plain] [--solver …] [--certify …] [--unbounded] [--max-k N] [--liveness …]
uso800 run   <file.uso> --all …      # 同じ意味（どちらでも全部のコマンドを回す。ただし --unbounded・--max-k・--liveness は check だけ）
```

- [決定相当] `--all` はファイルのすべてのコマンド（`check`・`check inductive`・`check deadlock`・`unbounded steps`・`run`）を、書いた順（`--cmd` の番号順）に回す。`test`・`example` は含めない（`uso800 test` がある）。`uso800 test` に `--all` は付けられない（`64`）
- [案] `--all` は `--cmd`・`--next`・`--fork`・`--new`・`--anchor` と一緒には使えない（1 つのコマンド向けのオプション。`64`）。`--solver`・`--certify`・`--unbounded`・`--max-k` は、コマンドごとに今までどおり効く
- [案] `--json` は常に 1 つのオブジェクト（コマンドが 0 個でも）:
  ```json
  { "schema_version": "0.1",
    "summary": { "commands": 4,
                 "check": { "total": 2, "ok": 1, "violation": 1, "deadlock": 0 },
                 "run": { "total": 2, "sat": 1, "unsat": 1 },
                 "unsupported": 0, "limit": 0, "error": 0 },
    "results": [ /* 1 コマンドの結果 JSON（--cmd N と同じ形）を、コマンドの順に */ ] }
  ```
  `limit` は `timeout`・`resource_limit`、`error` は `syntax_error`・`type_error`・`internal_error` の数。`results` の各要素は、`--cmd N --json` で単独に回した結果と（`stats` の時間を除いて）同じ。MCP の `check`（`command` を省く）の `results` とも同じ内容で、MCP だけが `result_id`・`truncated`・`omitted` を足す
- [案] テキスト表示は、コマンドごとの今までの表示を順に出し、最後に `集計: コマンド 4 個（check 2: 反例なし 1・反例あり 1・デッドロック 0 / run 2: sat 1・unsat 1）` を 1 行出す（未対応・上限・エラーがあれば末尾に足す）
- [案] 終了コードは、単独の `check`・`run` と同じ規則のまま、全コマンドのいちばん大きい値（1 章）。つまり反例あり・デッドロック・run の unsat（空振り）は `1`、未対応は `2`、上限は `3`。`unsat` を失敗にしない選択肢（`--fail-on-unsat`）は、単独の `run` の挙動と食い違うので作っていない

## 14. 時間の上限と、ソースの大きさの上限（[決定]・Round 24）

Round 22 で残した 2 つ（`docs/bugs.md` の O1・O2）を、ユーザーが決めたとおりに入れた。

### 14.1 `--timeout SEC`（SAT の時間の上限）

```
uso800 check|run|test <file.uso> --timeout SEC     # SEC は正の数（小数も可。例 0.5）。0・負・数でない値は 64
```

- **既定は上限なし**。`--timeout` を付けなければ、挙動も結果もこれまでと同じ（SAT の中で時計を見ることもしない）
- 上限は **コマンドごと**。`check`・`run` は 1 コマンドごとに、`--all` はコマンドごとに、`test` は `test`・`example` 1 つごとに、新しい期限を数え始める（翻訳を始める前から数える。翻訳そのものは途中で止めない）。`--next N`・`--fork`・`--new` では、1 コマンドの探索全体で 1 つの期限
- 上限に達したコマンドの status は `timeout`（診断 `E0902`。「時間の上限（N 秒）に達したため、決着がつきませんでした」）。反例が見つかったとも、ないと確かめられたとも言えない。結果の `bounds` は、調べようとしていた範囲で、テキスト表示にも `スコープ:` を出す（`タイムアウト`（`--plain`）・`時間切れです` の行のあとに、`スコープ: …（決着はついていません）` と E0902 の説明が続く）。終了コードは `3`（`--all` や `test` では、いちばん大きい値）。`test` では、その項目が `skipped`（status `timeout`）になる
- `--next N` で 2 個目以降を探している途中で上限に達したら、そこで打ち切る（「これ以上ない」とは確かめられていない扱い。Round 25 で、最後の解に `solution.timed_out: true` と警告 E0902 を付けるようにした。14.1.1）
- `--certify` と一緒でも、時間切れのコマンドには証明書がない（「反例なし」と言えていないため）
- BatSat・CaDiCaL のどちらでも効く。MCP のサーバーはスレッドごとに上限を持つので、呼び出し同士で混ざらない
- ブラウザ版（WASM）は上限を持たない

MCP: `check` と `test` に任意の引数 `timeout_seconds`（正の数。省くと上限なし）。`check` は 1 コマンドごと、`test` は 1 項目ごと。正の数でないときは、`check` は `errors`（`kind: "usage"`）、`test` は診断 `E0002`。MCP の出力は常に真面目なまま。
Round 25 で、`trace`・`simulate`・`testgen`・`enabled`（と MCP の `trace_check`・`simulate`・`testgen`・`enabled_actions`・`explore`）にも広げた（14.1.1）。

### 14.1.1 ほかの SAT を使うコマンド・ツールへ広げた（Round 25）

`--timeout SEC`（と MCP の `timeout_seconds`）を、SAT を使う残りのコマンド・ツールにも足した。値の検査（正の有限な数だけ。0・負・数でない値は CLI が `64`、MCP は `errors`（`kind: "usage"`））、
「付けなければ挙動も結果も今までと同じ」、BatSat・CaDiCaL のどちらでも効く、ブラウザ版（WASM）には持たない、は 14.1 と同じ。

| コマンド | MCP のツール | 上限の単位 | 上限に達したとき |
|---|---|---|---|
| `uso800 trace <file> <log> [--timeout SEC]` | `trace_check`（`timeout_seconds`） | 1 回の検査 | **未知を含む（部分）ログだけ**に効く（未知がないログは SAT を使わない）。最初の埋め方が出る前なら status `timeout`（**E0902**・終了コード 3。ずれなしとも、ずれありとも言わない。`result` は `null`）。`--next` で 2 個目以降の途中なら、見つけた分を返して `conforms`・`completions.timed_out: true`・警告 E0902（終了コード 0）。`conformance.md` の 8.9 |
| `uso800 simulate <file> [--timeout SEC]` | `simulate`（`timeout_seconds`） | シミュレーション全体 | status `timeout`（E0902・終了コード 3）。途中経過は出さない |
| `uso800 testgen <file> [--timeout SEC]` | `testgen`（`timeout_seconds`） | 生成全体 | accept が 1 つもなければ status `timeout`（E0902・終了コード 3）。数え上げの途中なら、出せた分を出して `ok`・`bounds.timed_out: true`・`bounds.exhausted: false`・警告 E0902（終了コード 0）。reject を探す途中なら、その reject を `skipped`（理由に時間の上限）に入れて `bounds.timed_out: true` |
| `uso800 enabled <file> (--cmd … \| --log …) [--timeout SEC]` | `enabled_actions`（`timeout_seconds`） | 1 回の数え上げ | 終了コード 3。`--json` は `status: "timeout"`・診断 E0902、そうでなければ標準エラー。MCP は `ok: false`・`errors[0].kind: "timeout"` |
| `uso800 check\|run <file> --fork K \| --new …`（`--next M`） | `explore`（`timeout_seconds`） | 探索全体 | 下の「数え上げが時間切れで止まったとき」 |

**数え上げが時間切れで止まったとき（`check|run --next`・`--fork`・`--new`・`explore`・`trace --next`）**: 「これ以上ない」（`exhausted: true`）と**言わない**。
時間切れで止まったときだけ、`timed_out: true` のキーが付く（時間切れでなければ、キー自体を出さないので、出力は今までと同じ）。

- `check|run --next N`（`result.solution`）・`--fork`・`--new`（`result.explore`）: 最後の解に `timed_out: true`（`exhausted` は `false`）。結果の `diagnostics` に警告 **E0902**
  （「時間の上限（N 秒）に達したため、探索を途中で止めました…「これ以上ない」とは確かめられていません」）。終了コードは見つけた解の status のまま（反例ありなら 1 など）
- 探索で 1 つも解が出る前に時間切れ（元にする解を探す途中も含む）: status `timeout`（E0902・終了コード 3）。`explore.found` は 0、`explore.exhausted` は `false`、`explore.timed_out` は `true`。
  「別の解はありません」「E0013（元にする解がありません）」とは言わない（以前は、元にする解を探す途中の時間切れが E0013 で終了コード 64 になっていた。直した）
- MCP の `explore`: `timed_out: true`・`exhausted: false`・`diagnostics` に E0902（`found` は見つけた分。0 でもよい）。上限は呼び出しごと
- `trace --next`: `result.partial.completions.timed_out`（`conformance.md` の 8.9）

CLI の確かめ: `crates/uso800-cli/tests/timeout_trace_next.rs`（18 件）、core: `crates/uso800-core/tests/timeout_enumeration.rs`（4 件）、MCP: `crates/uso800-mcp/tests/protocol.rs`（5 件追加）。
「重い」題材は `crates/uso800-cli/tests/fixtures/hard_*.uso`（`hard_partial`・`hard_next`・`hard_machine`）。

### 14.2 ソースファイルの大きさの上限（16 MB）

- `.uso` のソース（CLI の `check`・`run`・`test`・`parse`・`eval`・`lean`・`simulate`・`testgen`・`trace`・`enabled`・`itf` に渡す仕様のファイル、`open` で読む別のモジュール、MCP の `path` と `source`）は、**16 MiB（16 * 1024 * 1024 バイト）を超えたら断る**。ファイルは、大きさを先に調べるのではなく、上限 + 1 バイトまでしか読まない（`/dev/zero` のような、大きさが 0 で終わりのないファイルも、すぐ断る）
- 断り方は、読めないファイルと同じ。CLI は標準エラーに「`<ファイル> が大きすぎます（ソースの上限は 16 MB）`」を出して終了コード `64`。MCP は診断 `E0003`（読めないは `E0001`）で、ほかの仕様のエラーと同じく `isError` にはしない。`open` で読むモジュールが大きすぎるときは、モジュールを読めない診断（ふつうの仕様のエラー）になる
- ログ（`trace` の JSON・ITF）はこの上限の対象外。MCP の `trace_check` のログには、これまでどおりの別の上限（`MAX_LOG_BYTES`）がある

## 15. k-liveness（Round 25。[案]）

- `uso800 check 仕様 --unbounded --liveness k-liveness`: 活性の無界の検査で、再帰の直径に**加えて** k-liveness を試す（`--liveness recurrence-diameter` は再帰の直径だけ。既定は `auto`。`check` だけ。ほかのコマンドは使い方のエラー）。反例は今までどおり輪つきの base から出る。`--max-k` が上限
- 結果 JSON は `result.unbounded.method`（決着をつけた方式）・`requested_k_liveness`・`k_liveness`（[counterexample-json.md の 12 章](counterexample-json.md)）。強い公平性の対象が 4 個を超えると `unsupported`（`E0390`）
- `uso800 check 仕様 --unbounded --liveness auto`（Round 35）: まず k-liveness を k ≤ 8 で、決着しなければ再帰の直径を `--max-k` まで（[grammar.md の 17.6.6](grammar.md)）。答えは方式で変わらない。再帰の直径が重くて止まって見える仕様のため
- MCP の `check` ツールは `--unbounded`・`--max-k` と同じく、この選択を持たない（`unbounded steps` と書いた仕様は、既定の方式で回る）

## 16. 部分インスタンス（`inst`。Round 26。[案]）

`inst 名前 { … }` と、コマンドのスコープの `inst 名前`（`grammar.md` の 20 章）は、仕様のテキストの一部なので、CLI も MCP も**追加の引数なしで**使える。

- CLI: `uso800 check|run|test` は、そのまま。`--next N`・`--fork K`・`--new …`・`--certify`・`--solver`・`--timeout` も、境界のうえの問題として動く。結果 JSON の `bounds.inst`・`atoms[].inst_name` は [counterexample-json.md の 13 章](counterexample-json.md)。通常の表示では、範囲の行に `inst 名前` が入り、`inst 名前: o1=O0, …` の行が付く
- MCP: `check`・`test`・`explore`・`eval`・`list_commands` などは、`source`・`path` の仕様に書かれた `inst` をそのまま使う。`bounds`（スコープの上書き）が `inst` の数と食い違うと、そのコマンドは `resource_limit`（`E0901`）で、理由が診断に出る
- `uso800 lean`・MCP の `lean_export`: `inst` つきのコマンド・テストは書き出さず、警告 `E0614` で知らせる（結果は境界で絞った問題への主張で、スコープ全体の定理とは食い違うため）
- `check inductive`・`unbounded steps` に `inst` は付けられない（`E0364`）。`--unbounded` は `inst` つきのコマンドには効かない（有界の検査のまま）
- 診断の終了コードは、型検査のエラー（`E0360`〜`E0364` ほか）と同じ 2（MCP は `ok: false` と診断）

## 17. 最小の反例・例（`minimize`・`maximize`。Round 26。[案]）

`check`・`run` コマンドの末尾の `minimize 目的, …`・`maximize 目的, …`（`grammar.md` の 22 章）は仕様のテキストの一部なので、そのまま使える。コマンドラインと MCP からは、ソースを書き換えずに目的を指定・置き換えもできる。

- CLI: `uso800 check|run FILE [--cmd …] --minimize SPEC`（または `--maximize SPEC`。どちらか 1 回だけ）
  - `SPEC` は、ソースの目的と同じ書き方: `atoms`・`Order, Item`（sig の名前は、その原子の数）・`#Order, maximize #Item`・`sum o: Order | o.size`。`--maximize` は、向きを書かない項目を最大化する
  - ソースに書いた目的を置き換える。選んだコマンドすべてに付ける。`--all` では、付けられないコマンド（`check deadlock`・`check inductive`・`unbounded steps`）を、標準エラーに `[E0365]` と出して、そのまま実行する。`--cmd` で明示したそのようなコマンドは、終了コード 64 で断る
  - 目的の式の診断（`E0303`・`E0366`・`E0367` など）は、標準エラーに `[コード] 説明` で出し、終了コード 64。ソースの `minimize` の誤りは、ほかの型検査のエラーと同じ（終了コード 2・診断 JSON）
  - `--certify` とは一緒に使えない（`E0369`。引数の検査で終了コード 64。ソースに目的のあるコマンドを `--certify` で選んだときも同じ）。`--fork`・`--new` は使える（元にする解が最小の解になる。別の解には目的を課さない）。`--next N` は最適な解だけを数える。`--timeout` は 22.3 のとおり（最適の確認の途中で時間切れなら、そこまでの最良の解を `proven: false` で返し、終了コードは解のあるときと同じ）
  - `uso800 test` では使えない
- MCP: `check` の `minimize`・`maximize`（文字列。同じ書き方。両方は指定できない: `errors` に `E0369`）。`command` を省くと、付けられるコマンドすべてに付ける（付けられないものはそのまま）。明示したコマンドに付けられないとき・目的の式が誤っているときは、`ok: false` と診断（`E0365`・`E0366`・`E0367`・`E0303` ほか）。`bounds`（スコープの上書き）・`timeout_seconds` と一緒に使える。結果の `result_id` で `explain`・`eval`・`explore` に渡せる
- `uso800 lean`・MCP の `lean_export` は目的を無視する（SAT・UNSAT は変わらないので、定理・`run`・`check` は目的なしのもの）。Alloy への書き出し `alloy_export` は CLI にも MCP にもなく、core の example（`crates/uso800-core/examples/alloy_export.rs`）だけにある（2026-11-30: 以前は `alloy_export` を CLI・MCP の機能のように並べていた）
- 結果 JSON の `minimized`（値・`proven`・`iterations`・`timed_out`）は [counterexample-json.md の 14 章](counterexample-json.md)

## 18. 参照の仕様に対するテスト（`--against`。Round 26。[案]）

`grammar.md` の 23 章。構文は足さない。

```
uso800 test <spec.uso> --against <reference.uso> [--mutants N [--seed S]] [--json] [--plain] [--solver batsat|cadical] [--timeout SEC]
```

- `spec.uso` のテストを、仕様と参照の両方で実行して、テストごとの結果と一致（`agree`・`disagree`・`inconclusive`・`unresolved`）を出す。食い違いには、解を持つ側の証拠（インスタンスかトレース）が付く
- `--mutants N`（1〜200。範囲外は E0376 で使い方の誤り 64）: 参照の変異を N 個作り、参照で合格するテストが変異で不合格になれば「殺した」。`--seed S`（既定 0）で選び方が決まる（`--mutants` なしの `--seed`、`--against` なしの `--mutants`・`--seed`、`check`・`run` での `--against` は 64）
- 終了コード: `0` 全部一致、`1` 食い違いあり、`2` 仕様・参照のエラーか、参照で実行できないテストあり（E0370・E0371・E0372）、`3` 決着しないテストあり（時間の上限など）、`64` 使い方の誤り（参照のファイルを読めないのも 64）。いちばん大きい値。生き残った変異は終了コードに影響しない。`--timeout` はテスト 1 件ごと
- 表示: 遊び心のある表示（「一致」「食い違い」「決着せず」「実行不可」。全部一致なら「全部一致しました」）と `--plain`（`AGREE`・`DISAGREE`・`INCONCLUSIVE`・`UNRESOLVED`）。変異は「殺せなかった変異（意味が変わらない変異かもしれません）」を、位置・宣言・変えた内容つきで並べる。`--json` は [counterexample-json.md の 15 章](counterexample-json.md)（`{ schema_version, status, spec, reference, tests, summary, … }`。`status` は `ok`・`spec_error`・`reference_error`）
- MCP の `test`: `against`（参照のテキスト）か `against_path`、`mutants`、`seed` を足した。出力の `against` に上の JSON（`status`・`tests`・`summary`・`diagnostics`・`mutation`）が入り、`tests` は空、`summary` は仕様のテストそのものの合格・不合格の数、`ok` は比べられたか。仕様・参照が読めないときは `ok: false` で `against.status` が `spec_error`・`reference_error`。使い方の誤りは診断（`against` と `against_path` の両方・`mutants`/`seed` だけは E0002、`mutants` の範囲は E0376、参照のファイルは E0001）

## 19. 要件の段階（`req check`・`diff`・`hook`。2026-11-30。[決定]）

要件ファイル（`X.requirements.md`）と仕様の突き合わせ、仕様の差の CLI、Claude Code の hook を足した。決まりと、診断 E1001〜E1011・終了コード・`--json` の形は [requirements.md](requirements.md)（1〜4 章と、実装で決めた 8 章）にある。

- `uso800 req check` と MCP の `req_check`: 読み取りと突き合わせは `uso800_core::requirements` の同じ関数。SAT は使わない。終了コードは `0`・`1`（対応のエラー）・`2`（仕様の誤り・E1001）・`64`
- `uso800 diff`: MCP の `diff_spec` と同じ比較（`uso800_core::diff`。`--no-default-features` のビルドでも使える）。終了コードは `0`・`1`（承認が要る変更あり）・`2`・`64`。`--json` の形は `diff_spec` と同じ
- `uso800 hook post-tool-use | stop`: 終了コードは常に `0`。問題は `.uso800/issues.json` に残す
- ツールは 14 個になった（`req_check`）

## 20. 設計の詳細化（`check refinement`。Round 29。[案]）

`refines "抽象.uso" as A { … }` と `check refinement for …`（`grammar.md` の 24 章）は、仕様のテキストの一部なので、CLI も MCP も**追加の引数なしで**使える。ツールは足さない。

- CLI: `uso800 check spec.uso` が、責務（`INIT`・`INV`・`GRD`・`SIM`・`EN`）ごとの `check` を回す。`--cmd 'refine/GRD/ship@A.ship'` で 1 つだけ選べる。`--unbounded`・`--minimize`・`--certify` は、責務の `check` には効かない（`unbounded steps`・`minimize` を書くと `E0443`）。結果 JSON の `refinement` は [counterexample-json.md の 16 章](counterexample-json.md)
- MCP: `check` の `path`（抽象の仕様は、`path` のファイルからの相対で読む）が、責務ごとの結果を `results` に返す。`source` で渡すときは、サーバーを動かしているフォルダ（cwd）からの相対で抽象の仕様を探す（`open` と同じ）。`command` には責務の名前を渡せる。ブラウザ（WASM）は 1 ファイルだけなので、`E0808`
- `uso800 lean`・MCP の `lean_export`: `refines` を使う仕様は書き出せない（`E0603`）

## 22. Round 31 の追加（[案]）

実際のソフトウェア（依存の向き・拡張の返事の決まり・書き込みの守り）を調べて足りなかった所を足した。

```
uso800 check|run <file.uso> … [--inst-from FILE.json]... [--loop-state] [--permute-labels N]
uso800 eval      <file.uso> [--cmd NAME|INDEX] [--state N] (--expr EXPR | --table NAME) [--inst-from FILE.json]... [--max-tuples N] [--json] [--plain]
uso800 testgen   <file.uso> … [--cover ACTION[,ACTION…]]
uso800 simulate  <file.uso> … [--cover ACTION[,ACTION…]] [--weight ACTION=N]...
```

- **`--inst-from FILE.json`**（`check`・`run`・`eval`。**複数回書ける**。Round 111）: 外の JSON の部分インスタンスを、`inst` のないコマンドに付ける。複数回書くと 1 つにまとめる（同じ sig の名前・同じフィールドの名前が 2 つ以上のファイルにあれば `E0360`。grammar.md の 20.10）。MCP の `inst_from` は 1 つのまま。JSON の形・付け方・診断は [grammar.md の 20.10](grammar.md)。スコープ（整数の幅は、幅に入るコマンドがほかにあるとき。Round 60）が合わないコマンドには付けず、警告 `E0377`（Round 33）。`eval` で選んだコマンドに付けられなかったときも、標準エラーに `E0377` を出す（値はそのコマンドで見つけたインスタンスのもの。Round 60）。MCP の `check` の `inst_from`（JSON のオブジェクト）・`inst_from_path`（ファイル）が同じ中身。`{ sigs, fields }` の形のほか、`check`・`run` の結果 JSON（`instance`・`trace` の `static`）も渡せる（Round 50。grammar.md の 20.10）。`eval` は、選んだコマンドに解がないとき、コマンドの一覧と `--cmd` の案内を出す（終了コード 1。`--json` は `commands`・`hint`。解がない理由が上限超過・時間切れなら、`E0901`・`E0902` の文を `errors[0].message`（`message_en`）に足し、`diagnostics` にも付ける（Round 57。MCP の `eval` は `check` の結果の同じ診断を `errors[0].message` に足す）。式の中では `inst` の名前 `a1`・`` `a1 `` も書ける）
- **`--loop-state`**（`check`・`run`。MCP の `check` の `loop_state: true`）: 結果 JSON の `trace` に、戻り先へ戻る最後の遷移のあとの状態 `loop_state` を足す（[counterexample-json.md の 17 章](counterexample-json.md)）。再生の道具が、最後の遷移を 1 つの状態として扱える
- **`--permute-labels N`**（`check`・`run`。1〜1000。`test` には付けない。MCP の `check` の `permute_labels: N` も同じ。Round 42）: 結果 JSON に `label_permutations` を足す。見つけたインスタンスの原子の `label` を、同じ sig の中で入れ替えた版を、決定的な順に最大 N 通り（[counterexample-json.md の 19 章](counterexample-json.md)）。`--next` の列挙は対称性の除去で名前だけが違う形を 1 つしか出さないので、ファイルの名前の順などに頼る実装の癖には、この版で届く
- **`eval --table NAME`**: 述語・関数 `NAME` の、引数の組の全部とその値の表（[counterexample-json.md の 17 章](counterexample-json.md)）。引数の定義域は、宣言した定義域の式（`z: Flag` の `Flag`）を評価した原子。引数が `one`（既定）のものだけ扱う（`set`・`lone`・`some`・`seq` の引数は、組の数が爆発するので「表にできません」。終了コード 2）。組の数の上限は 10000。インスタンスは、`--cmd` で選んだコマンドの解（`--inst-from` を付けていれば、その部分インスタンスのうえ）。`--cmd` がなければ、仕様の最後に `run { } for K`（K は 1 から 4 まで。最初にインスタンスが見つかった K）を足して使う。述語は 1 回の内包式 `{p1: D1, p2: D2 | NAME[p1, p2]}` で真になる組を求め、関数は行ごとに評価する。`--expr` とは一緒に使えない（64）。静的な述語・関数が、有限の定義域のすべての組で正しいかを、1 回の呼び出しで見るためのもの（差分テストの道具が式を 1 つずつ評価していた所）
- **`testgen --cover ACTION[,ACTION…]`**（MCP の `testgen` の `cover`）: accept のトレースがどれも、指定した操作を 1 回は含む（SAT の制約で課す。`steps` が足りなければ作れず、警告 `E0381`・status は `unsat`）。結果に操作ごとの網羅の表 `coverage`（accept のトレースだけを数える）。状態遷移の仕様だけ
- **`testgen` の reject の網羅・`--single-term`・`--format trace`**（Round 33。MCP の `testgen` の `single_term`・`format: "trace"`）: reject をガードの項ごとに選び（結果に `reject_coverage`）、`--single-term` は 1 項だけ偽のものだけを出す。accept のトレースは操作の列が違うものを先に選び、網羅の表に違いの数が付く。`--format trace` は、ケースを `run --json` の `result.trace` と同じ形で出す。`simulate --cases-format log|trace` も同じ。細部は [conformance.md の 4 章](conformance.md)
- **`simulate --cover ACTION[,ACTION…]`**（MCP の `simulate` の `cover`）: 起こせるときは、そのトレースにまだ出ていない指定の操作を先に選ぶ。`--cases` には、指定の操作をすべて含むトレースだけを入れる。結果の `result.coverage`（`cover`・`runs_covering`・`unmet`）。1 本もなければ警告 `E0381`
- **`simulate --weight ACTION=N`**（何度でも。MCP の `simulate` の `weight`）: 操作を選ぶ重み（既定 1。0 はその操作を選ばない。操作の中の引数は一様）。`pay=3` なら、起こせるときに `pay` が重み 1 の操作の 3 倍選ばれやすい。重みも `--cover` も付けなければ、これまでと同じ乱数の使い方（種が同じなら同じ結果）。`testgen` は SAT の列挙なので重みはなく、`--cover` で網羅する
- 診断: `E0380`（`--cover`・`--weight` の操作の名前が仕様にない・操作のない仕様に付けた。終了コード 64）、`E0381`（指定の操作を含むトレースがない。警告）。`E0360`（`--inst-from` の JSON の誤り）

## 21. 実装の検証用コードの書き出し（`export`。Round 29。[案]）

```
uso800 export kani <file.uso> [--out FILE] [--scope SPEC | --cmd NAME|INDEX] [--impl PATH] [--unwind N] [--plain]
uso800 export ts   <file.uso> [--out FILE] [--pbt FILE] [--scope SPEC | --cmd NAME|INDEX] [--plain]
```

- 仕様から、Kani のハーネスつきの Rust（`kani`）と、実行できるモデルの TypeScript（`ts`）を書き出す。中身と限界は [impl-design.md の 3.1・3.2・3.4](impl-design.md)、使い方は [実装のずれを探す手引き](../guide/implementation-testing.md)の 15 章
- `--out` を省くと標準出力。`--pbt` は fast-check の雛形を別のファイルに書く（`ts` だけ）。`--impl`・`--unwind` は `kani` だけ。使えないほうに付けると、使い方の誤りで `64`
- `--scope`（`3`・`3 Order, 2 Item`・`Order=3,Item=2`）は原子の数。省くと最初のコマンドのスコープ（`--cmd` でほかのコマンドを選べる。2 つは同時に指定できない）。原子の数は「ちょうどこの数」として書き出す
- 終了コード: `0` 書き出せた、`2` 仕様の誤りか、書き出せない形（診断 E1101・E1102。警告 E1103）、`64` 使い方の誤り
- MCP のツールは足さない（Kani・TypeScript の実行は利用者がする）

## 22. Round 31 の追加（前提の確認・`--unbounded` の見出し。[案]）

- `uso800 check <file.uso> … [--no-vacuity]`: 「反例なし」の `check` の前提（表明が `P implies Q` の形のときの `P`）が同じスコープで成り立つかを調べる確認をやめる。確認は既定で行い、前提が一度も成り立たなければ警告 `E0353` と結果の `vacuity` を付ける。前提に出てくる sig が空のときだけ成り立つなら、警告 `E0354` と `vacuity.only_when_empty`（Round 33）を付ける（[counterexample-json.md の 17 章](counterexample-json.md)）。`check` だけ（`run`・`test` に付けると「使えません」で `64`）。確認は、もう 1 回 SAT を解くので、時間が倍近くかかることがある
- MCP の `check` ツールの入力に `no_vacuity`（`true` で確認しない）を足した。出力は CLI の `--json` と同じ（`vacuity`）
- Round 44: `no_vacuity` は、桁あふれで反例を見落としていないかの確認（警告 `E0333`。counterexample-json.md の 20 章）も止めた（Round 45 で、専用の `no_overflow_check` に分けた。24 章）。`timeout_seconds` は、反例・例を見つけたあとの後処理（自己検査・証人・部分式の値）にも効き、期限に達したら判定は変えずに省いて警告 `E0902` を付ける
- `--unbounded` を頼んだのに有界で調べたコマンドには、結果 JSON に `unbounded_fallback`、CLI に 1 行の注意が付く（反例のときは見出しの下、「反例なし」のときはその 1 行の下）

## 23. Round 37 の追加（`--brief`・`eval` の `inst_name`。[案]）

- `uso800 check|run <file.uso> … [--brief]`: 結果をコマンドごとに 1 行にする（`# check 名前` の見出し・原子・関係は出さない）。形は `check Name: 反例あり（スコープ）  違反: 表明  証人: s = S0、d = D0`（違反と証人は反例のときだけ。証人がなければ省く）。`--all` の集計行はそのまま付く。`--json` とは一緒に使えない（使い方の誤りで `64`）。`test` には付けない。MCP には付けない（結果 JSON が常に全部。Round 42 で、`brief` を MCP に足すかは見送った: 1 行の表示は CLI の表示の層にあり、MCP の結果 JSON から人が 1 行を作る道具は `result_id` つきの JSON で足りるため）。警告 `E0331`（前提だけで矛盾。どんな表明も通る空振り）がある結果は、`E0333`（桁あふれ）と同じく 1 行にも出す（`-_- 空振り注意！ [E0331] …`。`--plain` は `警告 [E0331] …`。Round 72。bugs.md の B56。それまでは 1 行にだけ「反例なし」と出て、本物の「反例なし」と見分けがつかなかった）。`--no-vacuity` は E0331 を止めない（表明の前提の確認 E0353 を止めるだけ）
- `uso800 eval … --json` の値の原子に `inst_name`（`inst` で名前をつけた原子だけ。counterexample-json.md の 20 章）
- 警告 `E0332`（`#X` の桁あふれ。grammar.md の診断の表）、`--inst-from` の整数（grammar.md の 20.10）、`q.^f` の修正案（E0201 の `fix`: `.^` を ` >> ^` に直す）

## 24. Round 45 の追加（`--no-fairness`・`--no-overflow-check`・既定の活性の方式 `auto`。[決定]（2026-12-03、ユーザーがおすすめを選んだ））

- `uso800 check|run <file.uso> … [--no-fairness]`: その実行だけ、公平性の仮定（`fair action`）を外す（`option fairness = off` と同じ効き目。仕様ファイルは変えない）。`check` と `run` だけ（`test` に付けると「使えません」で `64`）。結果の `bounds.fairness` は出ない（counterexample-json.md の `bounds.fairness`）。MCP の `check` ツールの入力に `no_fairness`（`true` で外す）を足した。grammar.md の 18.1 の「コマンドごとに外す書き方は入れない」は、仕様の書き方（文法）についての決定で、そのまま（r42-002）
- `uso800 check <file.uso> … [--no-overflow-check]`: 桁あふれで反例を見落としていないかの確認（警告 `E0333`）をやめる。`check` だけ（`run`・`test` に付けると `64`）。MCP の `check` の入力に `no_overflow_check` を足した。**`--no-vacuity`（`no_vacuity`）は、この確認を止めなくなった**（Round 44 では兼ねていた。前提の空振りの確認だけに戻した。r44-001）。確認の上限は、時間でなく衝突の数・もとの検査の節の数で決める（決定的。counterexample-json.md の `E0333`）
- 既定の活性の方式は `auto`（`--liveness` を付けない `--unbounded`・`unbounded steps` の活性。MCP の `check` も）。判定は方式で変わらず、`method` と説明が変わりうる（r35-001。grammar.md の 17.6.6）
- `d.(expr)` は書けないまま。`E0201` のメッセージが `d >> (expr)` への書き直しを勧め、直し方（`fix`）も付く（r42-001）

## 25. Round 48 の追加（`eval --max-tuples`・整数の幅の案内。[案]）

ある事例（Round 46）と ある事例（Round 47）の検査で、2 回続けて出た不足を直した。

- `uso800 eval <file.uso> … [--max-tuples N]`: 式の値（集合）に出す組の数の上限（1〜100000。既定 200。範囲の外は使い方の誤りで `64`）。MCP の `eval` の `limits.max_tuples` と同じ働き（MCP の既定は 400）。上限を超えたときは、全部の組の数・省いた数・上げ方を `注意:` の行で出す（黙って切らない）。`--json` は、いつも `max_tuples` を持ち、省いたときは `value.truncated: true` と案内の文 `hint` を持つ。`--table` は、省いた行があるとき、表の終わりに注意の行を出し、JSON の `table` に `max_tuples` と `truncated_rows` を持つ（[counterexample-json.md の 21 章](counterexample-json.md)）
- `E0901`（関係のセル数の上限）が、整数の幅（`N bits`）が原因のとき、そう言う。整数は幅 N bits で原子を 2^N 個占めるので、ほかの原子が 1 つでもあると 2 項の関係は 10 bits で 2^20 セルを超える（9 bits まで）。メッセージに、整数の幅・占める原子の数・収まる最大の幅を出す。整数がなくても、原子の数と項数・その積と 2^20・項数が最大の関係の名前・対処（原子を減らす・インスタンスを分ける）を出す（Round 57）。`E0360`（`inst` の整数が幅に入らない）の「`N bits` で幅を上げてください」にも、この上限に収まる範囲にする注意を足した。上限そのもの（2^20 セル）は変えていない（O4 のまま。型のついた列で数える持ち方への変更は、人が決める）

## 26. Round 112 の追加（`check --violators`・`--brief` の束縛の数。[決定]）

- `uso800 check <file.uso> … [--violators]`: 反例が出た `check` の結果に、表明を破る原子の件数と一覧を足す（r109-008。r92-002）。表明が外側 `all x: S | …` の形のものだけ（それ以外は、数えられない理由と `eval --expr` の案内を 1 行）。評価器で `{ x: S | not (本体) }` を反例の上で評価する（新しい SAT の問いはない）。判定・終了コード・`--violators` なしの出力は変えない。テキストは `  違反した r: 3 個（Rec 5 個のうち）: r2、r4、r5`（変数が複数なら `違反した (a, b): 2 組: …`。連番は `p2〜p6`）。`--json` は結果のトップレベルの `violators`（counterexample-json.md の 22 章）。`run`・`test`・`--fork`・`--new` と一緒には使えない（使い方の誤りで `64`）。`--all` では `check` の反例にだけ付く。「反例が出ることを期待する」印（r86-001）は含めない
- `uso800 check|run <file.uso> … --brief --inst-from FILE.json`: 結果の行のあとに、`事実で束縛: sig 3 / 欄 5（仕様の sig 4 / 欄 7 のうち）` を 1 行足す（r109-007）。数は `bounds.inst` の sig・欄の数と、仕様の sig（enum と標準ライブラリの順序の sig を除く）・欄の数。`--inst-from` を複数回書いたときはまとめたあとの数。`--inst-from` なし・`--brief` なしでは出ない。判定は変えない。診断の番号は足さない
- MCP は変えない（`check` ツールの入力に `violators` は足さない。`brief` を足さないのと同じ理由: 1 行の表示は CLI の表示の層にある。件数は、呼び手が `eval` で同じ式を評価すれば出せる）
