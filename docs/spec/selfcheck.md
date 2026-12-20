# uso800 の自己検査（Round 22・23）

uso800 自身のバグを探すための検査をまとめる。章ごとに別の観点で、評価器での検算・LRAT の証明書・Alloy 本体などとの突き合わせ（既存）に重ねる。

1. メタモルフィックテスト（答えが変わらないはずの書き換えで、答えが変わらないか）
2. ファジング（どんな入力でも落ちない・内部エラーにならない・止まるか）
3. 変異テストとカバレッジ（テストが見逃すバグと、テストが通っていない所）
4. uso800 で uso800 を検査する（uso800 自身の設計を `.uso` の仕様にして検査し、その仕様から作ったケースを本物の uso800 に当てる）
5. Lean と証明書による総点検（大量の仕様の反例・例を Lean の `decide` で、「反例なし」を LRAT の証明書で確かめ、BatSat と CaDiCaL の答えを比べる）
6. Alloy 6.2.0 本体との突き合わせ（大量の仕様の答えと解の数を、独立した別の実装と比べる。Round 23）

## 1. メタモルフィックテスト

### 1.1 なぜ

uso800 は、SAT の答えを独立した評価器で検算し、UNSAT は LRAT の証明書で確かめ、Alloy 本体・CaDiCaL・総当たり・Lean と突き合わせている。
弱点は、評価器と翻訳が **構文解析・型検査・モジュールの展開を共有している** こと。そこで仕様を読み違えると、両方が同じように間違えて、突き合わせでは見つからない。

メタモルフィックテストは、「答えが変わらないはずの書き換え」を仕様に施して、本当に答えが変わらないかを見る。書き換えた仕様は、読み違えが書き方によって
変わるところ（優先順位・名前の解決・宣言の順序・正規化）を別の道で通るので、共有部分のバグが食い違いとして現れる。

実装: `crates/uso800-core/tests/metamorphic.rs`（関係の検査）と `tests/metamorphic/rewrite.rs`（書き換えの道具）。
書き換えは文字列の差し替えで、構文木の位置（`span`）を使う。整形器は使わないので、差し替えない所のコメントや空白は残る。

### 1.2 書き換え

| 名前 | 内容 |
|---|---|
| `rename` | 仕様の中で宣言した名前（sig・フィールド・述語・関数・操作・表明・enum とその値・量化子や引数の変数）を、衝突しない新しい名前に付け替える（字句の単位で）。名前の大小の頭文字は保つ |
| `reorder-fields-blocks` | sig の中のフィールドの順、ブロック（fact 相当の `invariant`・述語・操作の本体など）の中の式の順を入れ替える |
| `reorder-decls` | sig・enum・`init`・`invariant`・述語・関数・マクロ・操作・表明の宣言の順を入れ替える（`module`・`open`・`option`・コマンド・テストは動かさない） |
| `regroup` | 制約の分け方: `invariant { A B }` ↔ `invariant { A } invariant { B }`（`init` も）、`{ A and B }` ↔ 2 つの式、`{ A B }` → `{ (A) and (B) }` |
| `equiv` | 同値な言い換え（各部分式に確率 35%）。二重否定、ド・モルガン、`implies` ↔ `not … or`・対偶、`iff` の展開、`all` ↔ `no … not`・`some` ↔ `not all not`・`no` の双対、`all a, b: T` の入れ子への分解、`some X` ↔ `#X > 0` ↔ `not no X`、`no`・`lone`・`one` の `#` による言い換え、`X in Y` ↔ `no (X - Y)`、`=`・`!=`・比較の向きの入れ替え、`+`・`&` の可換、`always`/`eventually`/`after`/`once`/`historically` の双対、`until`/`releases`・`since`/`triggered` の双対、`until` の展開、`not` の押し込み |
| `enum-to-sigs` | `enum E { A, B }` → `abstract sig E {}` と `one sig A extends E {}` … |
| `inline-preds` | 述語の呼び出し `p[a, b]` を本体の写し（引数は `let` で束ね、引数名は新しい名前に）に置き換える |
| `noop` | 何もしない追加: 使われない述語・表明、`invariant { no none }`（使われない sig は `univ` の大きさが変わるので足さない） |
| `all` | 上のうち `equiv`・`regroup`・`reorder-*`・`rename`・`noop` を続けて施す |

書き換えが構文・型の検査を通らないとき（`check inductive` の形の制限など）は「成り立たず」として数えて、比べない。
無界の検査（`unbounded steps`）は `always P` など決まった形にだけ対応しているので、書き換えで形が変わって `unsupported` になった場合は比べない
（形の制限であって、答えの食い違いではない。数は出力に出る）。

### 1.3 関係

1. **結果の一致**: 書き換えの前後で、コマンドごとの結果（`ok` / `violation` / `sat` / `unsat` / `deadlock` など）とテストの合否が同じ。`internal_error`（評価器による検算の失敗）にならない
2. **解の数**: 対称性の除去を切って `solve_many` で数えた解の数が、解を変えない書き換えのすべてで同じ（小さなスコープ。300 に達したら比べない）
3. **unsat core**: 名前の付け替えだけなら、unsat core（`must`・`may`・`minimal`）も同じ（宣言の順は変わらないので、`Group` の番号が一致する）。並べ替えを伴うものは、まとまりの番号が変わるので比べない
4. **スコープの単調性**: 普通の `check` / `run`（`check deadlock`・`check inductive` は除く）で反例・例があるとき、`for n` の数（`exactly` と `bits` 以外）を 1 増やしても、`steps` を 1 増やしても、反例・例は残る。`open` のある仕様は（モジュールの引数が `exactly` になるので）除く
5. **エンジンの切り替え**: 対称性の除去の有効・無効、`util/ordering` の順序の固定（`set_order_fixing`）の有効・無効で、結果とテストの合否が同じ（順序の固定は core も）
6. **道具の感度**: 意味を変える書き換え（`all` → `some`）は食い違いとして検出される（`harness_detects_meaning_changes`）

### 1.4 題材と件数

- 同梱の仕様: `crates/uso800-core/tests/` の `specs`・`temporal_specs`・`int_specs`・`alloy_trace`・`alloy_classics`・`seq_specs`・`string_specs`・`liveness`・`fairness`・`inductive`・`unbounded` と `examples/*.uso`
- `scripts/alloy-gen.mjs` の生成器（構造 `struct`・時相 `temporal`（列・過去の演算子を含む）・解の数 `count`）。種は固定。`struct` は `70000..70000+n`、`temporal` は `71000..71000+n`、`count` は `72000..72000+2n`（`n` は下の `USO800_META_COUNT`。`count` だけ 2 倍。`solution_counts_preserved` が使う）。`node` がなければ生成した仕様は使わない（`USO800_META_REQUIRE_NODE=1` なら失敗）
- 件数: 環境変数 `USO800_META_COUNT`（生成器 1 種類あたり。release の既定 25、debug の既定 6）。以下の件数は Round 22 の記録で、題材を足したあとの現在の件数ではない。
  - **release（手元の `sh scripts/check-all.sh` が回す。手動で起動する CI の `check` ジョブも同じ）**: 仕様 265 件・コマンド約 1200 個・書き換え 9 種類 × 2 回、解の数の比較 約 580 回、単調性 約 600 コマンド。約 2 分
  - **debug（`cargo test --workspace`）**: 同梱の仕様は 8 件に 1 件に間引く。約 1 分。`USO800_META_FULL=1` で全部
  - 探索用に `USO800_META_COUNT=300 cargo test --release -p uso800-core --test metamorphic`（仕様 815 件・コマンド 3400 個・解の数の比較 5100 回・単調性 2760 コマンド。約 9 分）

```sh
cargo test --release -p uso800-core --test metamorphic -- --nocapture
```

テスト関数は 5 つ（`rewrites_preserve_answers`・`solution_counts_preserved`・`widening_scopes_keeps_counterexamples`・`engine_switches_keep_answers`・`harness_detects_meaning_changes`）で、1.3 の関係に次のように対応する。関係 1（結果の一致）と 3（unsat core）が `rewrites_preserve_answers`（unsat core は書き換え `rename` のときだけ比べる）、2 が `solution_counts_preserved`、4 が `widening_scopes_keeps_counterexamples`、5 が `engine_switches_keep_answers`、6 が `harness_detects_meaning_changes`。環境変数:

| 環境変数 | 意味 |
|---|---|
| `USO800_META_COUNT` | 生成器 1 種類あたりの仕様の数（release の既定 25、debug の既定 6） |
| `USO800_META_FULL` | `1` で、debug でも同梱の仕様を間引かない（間引きは 8 件に 1 件） |
| `USO800_META_REQUIRE_NODE` | 設定すると、`node` で生成器を動かせないときに失敗する（なければ生成した仕様を使わないだけ） |
| `USO800_META_TRACE` | 設定すると、仕様ごとの基準の答えの時間を出す |

### 1.5 見つかったバグ

Round 22 の時点では、このテストで見つかったバグはなかった（探索用の大きな回し方でも、食い違いは 0 件）。
書き換えに使う機能（優先順位の読み、名前の解決、宣言の順序、`enum` と `abstract sig`＋`one sig` の同一視、`let` による述語の展開、`#` と多重度の同一視、
時相・過去の演算子の双対、スコープの単調性、対称性の除去・順序の固定）は、いずれも答えが一致した。

見つけた食い違いは、ここに「再現する仕様・原因・直し方・回帰テスト」の形で足す。

### 1.6 限界

- 書き換えは文字列の差し替えで、型を知らない。型が合わない書き換えは型検査で弾かれて「成り立たず」になる
- `#X > 0` と `some X` の言い換えは、`#X` が整数の範囲を超える大きな集合（`bits` が 4 なら 8 個以上）では成り立たない（`overflow` の既定は拒否）。`Int`（整数の原子すべて）・`univ`・`iden` を含む式は大きさが必ず範囲を超えうるので、`#` による言い換えをしない（Round 22。変異テストで足した題材 `int_specs/eval_forms.uso` の `some Int`（3 bits で原子 8 個）で、道具の誤検出として見つかった）。sig だけの式は題材のスコープが小さいので当たらないが、広げるときは注意
- 評価器と翻訳が同じ構文木を読むので、構文解析そのものの誤り（たとえば優先順位を一貫して間違える）は、括弧で包んだ書き換えとの食い違いとして見えるときだけ見つかる

### 1.8 `uso800 diff` のメタモルフィックテスト

`crates/uso800-core/tests/diff_metamorphic.rs`。同梱の仕様すべて（`tests/` 以下・`examples/`・`selfcheck/`。読めるもの約 280 件）に、答えがわかっている書き換えを施して、`diff_texts`（`uso800 diff`・`diff_spec`・hook と同じ本体）の答えを見る。見る関係は、同じ仕様の比較は変更なし、空白・コメント・並べ替え・何もしない追加で承認が要らない、表明 `P` を `P and false`・`P and Q` にすると `stronger` か `same_in_scope`、`P or true`・`P or Q` にすると `weaker` か `same_in_scope`、逆向きで強い・弱いが入れ替わる、表明の削除は `assertion_removed`、`invariant`・`init`・`fair` の追加は `assumption_added`、`fair` の削除は承認なし、`strong fair` は `assumption_strengthened`、同じ入力は同じ JSON、の 7 種。release で約 5 秒、debug は 10 件に 1 件に間引く（`USO800_DIFF_FULL=1` で全部）。見つけたバグは B14（名前のない `invariant` の対応づけ）。

## 2. ファジング

「どんな入力でも uso800 が落ちない・`internal_error` にならない・止まる」ことを確かめる。
外部のツールなしで、stable の Rust だけで回せる決定的なファザー（`crates/uso800-fuzz`）が本体で、
`cargo-fuzz`（libFuzzer。nightly）の標的（`fuzz/`）は、カバレッジに導かれて長く回すための追加である（手元で `sh scripts/fuzz-local.sh`）。

### 2.1 神託（何を確かめるか）

| 神託 | 内容 |
|---|---|
| 落ちない | panic しない。スタックオーバーフロー・メモリ不足で落ちない（プロセスのシグナル・終了コード 101） |
| `internal_error` にならない | 結果の `status` が `internal_error`・診断コード `E0900` にならない。終了コード 70 にならない |
| 止まる | 決まった時間の中で終わる。重い入力は `resource_limit`（E0901）か、決着がつかない（`timeout`）で止まる。見張り（既定 120 秒）が超えたら入力を書き出して中断する |
| 診断の範囲 | 診断の `span` がソースの範囲の中（`start <= end <= 長さ`、文字の境界）。メッセージ（日本語・英語）が空でない |
| 決定的 | 同じ入力に同じ出力（実行時間を除く）。求解した結果の JSON を 2 回比べる |

### 2.2 入力の作り方

種は、リポジトリの中の `.uso`（`examples/`・`crates/**` の下すべて。12 KB まで。約 460 本）と、ログの JSON（`examples/conformance/*.json`。ログ・部分ログ・並行のログ・ITF・写像）。
乱数は SplitMix64 で、種（`USO800_FUZZ_SEED`）が同じなら入力の並びも同じ。種から外すもの: 12 KB を超える `.uso`、名前が `hard_` で始まる `.uso`（わざと難しくした題材。上限なしで解くと決着しないのが正しいので、見張りが誤って「止まらない」と報告してしまう。`--timeout` のテスト用）、名前が `-slow.uso` で終わる `.uso`（実際のソフトウェアの検査で見つけた遅さの再現・遅い設計の検査。（非公開の事例）・（非公開の事例）。Round 65・75。cargo-fuzz の種を集める `scripts/fuzz-local.sh` も同じ除外）、重い題材の一覧 `crates/uso800-fuzz/slow-seeds.txt` に書いた `.uso`（debug の `check` で 10 秒を超えるもの。名前を変えずに外す。題材が増えて乱数の選び方がずれると、前からある重い題材が選ばれて見張りに掛かるため。Round 85。一覧が無いファイルを指すと `round85_slow_seeds.rs` が落ちる。`scripts/fuzz-local.sh` も同じ除外）、wasm の入口のファザーだけは （非公開の事例） の下の `.uso` も（実物の事実を渡す前提でスコープが大きく、時間の上限なしでは解き終わらない。Round 66）、`target`・`.git`・`node_modules`・`lean` の下（`corpus.rs`）。

- **文法を知った変異**（`mutate.rs`）: トークン単位で、削除・複製・入れ替え・語（キーワード・演算子・名前）への置き換え・
  数値の端（0・負・2^31・2^64・巨大）・別の種の断片の挿入・区間の複製と削除・括弧の片側・識別子の置き換え。
  深い入れ子（括弧・`not`・`always`・`once`・量化子・内包・`+` の鎖・`.` の鎖）、長い名前・Unicode・制御文字、
  スコープの端（`for 0`・巨大・`exactly`・`0 Int`・`33 Int`・`100000 steps`）、`open` のパス（`..`・絶対・自己参照・循環）、`option` の値。2 つの種をつなぐ。
- **バイト列の変異**: 1 バイトの置き換え・ビット反転・切り詰め・挿入・削除・区間の複製・不正な UTF-8 の列（CLI と同じ `from_utf8_lossy` を通す）。
- **JSON の変異**（`jsonmut.rs`）: 構造を保って、ノードを端の値（null・真偽・0・-1・`i64::MAX`・`u64::MAX`・`1e308`・巨大な文字列・深い入れ子の配列と連想配列）に置き換える・
  キーの付け替え・要素の複製と削除・配列と連想配列の入れ替え・文字列の端。ときどきバイト列の変異（壊れた JSON）。
  ログ・ITF・写像・`--theme` のテーマ・MCP の引数・`dot` の結果 JSON に使う。
- **極端な形**（`tests/fuzz_spec.rs` の `extreme_shapes_do_not_break_uso800`）: 100・800・20000 個の鎖・入れ子（27 種。debug のビルドは 1 段の枠が大きいので 800 を省く）、スコープの端 21 種、整数リテラルの端、ビット幅の端。8 MB のスタックのスレッド（本物の `uso800` の main スレッドと同じ）で回す。

### 2.3 入口ごとの構成

| テスト | 入口 | 回数（既定。`cargo test`） |
|---|---|---|
| `uso800-fuzz/tests/fuzz_spec.rs` | 構文解析・型検査・モジュール展開・`check`/`run`・`test`（プロセス内。panic は `catch_unwind`） | 300（型検査は毎回、求解は 4 回に 1 回、決定性は 8 回に 1 回）＋極端な形 |
| `uso800-fuzz/tests/fuzz_log.rs` | ログ・部分ログ・並行のログ・ITF・写像（`uso800 trace` の入口） | 300（1 回の中で 2 回検査して決定性も見る） |
| `uso800-fuzz/tests/fuzz_targets.rs` | `cargo-fuzz` の標的の本体（種で動かす。`targets_accept_the_seeds`・`targets_accept_garbage`） | `.uso` の種の先頭 80 本・JSON の種すべて・壊れた入力 6 種 |
| `uso800-mcp/tests/fuzz_mcp.rs`（`mcp_tools_survive_broken_arguments`） | MCP のツール 13 種（`check`・`parse`・`list_commands`・`test`・`trace_check`・`testgen`・`simulate`・`enabled`・`lean`・`diff` と、`check` の結果につなげる `explain`・`eval`・`explore`）（引数の JSON を壊す。`check` → `explain`・`eval`・`explore` の連鎖も） | 150 |
| `uso800-wasm`（`fuzz_browser_entry_points`） | ブラウザの入口（`uso800_parse`・`uso800_commands`・`uso800_check`・`uso800_explore`） | 60 |
| `uso800-fuzz/tests/fuzz_req.rs` | 要件ファイル（`uso800 req check` の読み取り。2.8） | 4000（変異）・2000（書き換え）・4000（構造からの往復）＋極端な形 |
| `uso800-mcp/tests/fuzz_req.rs` | MCP の `req_check` を、コアの結果と比べる（2.8） | 1500 |
| `uso800-cli/tests/fuzz_req.rs`（`req_check_survives_broken_requirement_files`・`req_check_handles_file_system_corners`） | `uso800 req check` のプロセス（`--json`・通常・`--plain`・MCP との一致。2.8） | 150（1 件で 5 回起動）＋ファイルの場面 |
| `uso800-cli/tests/hook_cmd.rs`（難しい場面の 9 件とランダムな編集の列） | `uso800 hook`（2.8） | 場面 9 件＋ランダムな編集の列 60 |
| `uso800-cli/tests/fuzz_cli.rs`（`cli_survives_broken_inputs`・`cli_rejects_garbage_arguments_politely`） | `uso800` のプロセス（12 サブコマンド・引数・仕様・ログ・写像・テーマ・標準入力）。終了コード 101・70・0〜3 と 64 以外・シグナル・時間切れを見る | 60＋引数だけ 100 |

`cargo test --workspace` に足す時間は、debug で数十秒に収めてある。

無界の活性の検査（`unbounded steps`。再帰の直径）は、状態が多いと 1 回の求解が極端に重くなる（docs/bugs.md の B23。種の変異で当たった）。`BudgetSat` は `unbounded` の k を数えないので、ファザーは k の上限を絞る: プロセス内の入口（wasm・MCP・`uso800-fuzz` の神託）は `uso800_fuzz::init` が `uso800_core::run::set_default_unbounded_max_k(16)`（環境変数 `USO800_FUZZ_MAX_K` で変える）、`uso800` のプロセスを起こす `fuzz_cli.rs` は `check` の最後に `--max-k 16` を付ける。製品の既定の上限（64）は変えない。時間でなく k で絞るので、同じ入力に同じ結果になる。回帰の題材は `crates/uso800-core/tests/k_liveness/flags_many.uso`（種にも入る）。

神託の `止まる` を確かめるために、ファザーは SAT ソルバーを、探索の量に上限のあるもの（`budget.rs`。BatSat の `stop` の呼び出しを数える）に差し替える。
Round 22 の時点では、uso800 の本体にソルバーの時間・衝突の上限がなかった（2.6 の「直せなかったもの」）ので、難しい問題でファザー自身が止まらなくなるのを避けるため。数えるだけなので、同じ入力に同じ結果。Round 24 で本体に `--timeout` ができたあとも、時間ではなく量で止めるほうが決定的なので、ファザーは `budget.rs` のまま。

### 2.4 回し方

```sh
# 短く（テストの既定）
cargo test -p uso800-fuzz

# 長く（release。種と入力の数を選ぶ）
USO800_FUZZ_ITERS=40000 USO800_FUZZ_SEED=21 cargo test -p uso800-fuzz --release --test fuzz_spec mutated -- --nocapture
USO800_FUZZ_ITERS=20000 USO800_FUZZ_SEED=3  cargo test -p uso800-fuzz --release --test fuzz_log  -- --nocapture
USO800_FUZZ_ITERS=5000  cargo test -p uso800-mcp  --release --test fuzz_mcp -- --nocapture
USO800_FUZZ_ITERS=3000  cargo test -p uso800-cli  --release --test fuzz_cli -- --nocapture
```

| 環境変数 | 意味 |
|---|---|
| `USO800_FUZZ_ITERS` | 入力の数 |
| `USO800_FUZZ_SEED` | 乱数の種（同じ種で同じ入力） |
| `USO800_FUZZ_TIMEOUT` | 見張りの秒数（既定 120。超えたら入力を書いて abort） |
| `USO800_FUZZ_CLI_TIMEOUT` | CLI の 1 回の秒数（既定 60） |
| `USO800_FUZZ_SAT_BUDGET` | 1 回の求解で許す探索の量（BatSat の `stop` の呼び出しの数。既定 5000。`cargo-fuzz` の標的も 5000） |
| `USO800_FUZZ_OUT` | 見つかった入力を書く先（既定 `target/fuzz-findings`） |
| `USO800_FUZZ_TRACE` | 極端な形のケース名を 1 件ずつ表示 |

問題が見つかると、入力を `target/fuzz-findings/` に書いて（`spec-…uso`・`log-…json`・`hang-…txt`・`slow-…uso`）、テストを失敗させる。

### 2.5 手元と CI

手元が基本（Round 23。ユーザーの指示）。`sh scripts/fuzz-local.sh [秒] [標的 ...]` が、下の `libfuzzer` と同じ中身（種・辞書・上限）を、5 つの標的を並べて回す（要るもの: `rustup toolchain install nightly --profile minimal`・`cargo install cargo-fuzz --locked`）。
`.github/workflows/fuzz.yml` は同じものを CI で回す（PR ごとにも定期にも回さない。手で起動する `workflow_dispatch` だけ。Actions の利用枠のため `schedule` は入れない）。`fuzz-local.sh` の引数は `[秒（既定 300）] [標的 ...（既定 spec log itf spec_and_log req）]`。標的は並べて同時に回し、落ちた入力は `fuzz/artifacts/<標的>/`、ログは `target/fuzz-local/<標的>.log` に残る（終了コード 0 = 落ちた標的なし、1 = あり、2 = ビルドの失敗）。

- `seeded`（stable）: 上の in-repo のファザーを、テストより長く回す（既定 60000 入力・種は実行番号）。失敗したら入力を artifact に残す
- `libfuzzer`（nightly）: `fuzz/` の標的 5 つ（`spec`・`log`・`itf`・`spec_and_log`・`req`）を `cargo-fuzz` で、標的ごとに `seconds`（既定 300 秒）回す。
  種は標的ごと（`spec` は 12 KB 未満の `.uso` すべて、`log` は `examples/conformance/` の `order-ok`・`order-bad`・`order-partial-ok`・`order-nodes-ok`、`itf` は `*.itf.json`、`spec_and_log` は `order.uso` に `order-ok`・`order-partial-ok` をつないだもの、`req` は `examples/requirements/*.requirements.md` の先頭に仕様を選ぶ 1 バイトをつけたもの）、辞書は `fuzz/uso.dict`、`-timeout=30`（止まらない入力を落とす）・`-rss_limit_mb=4096`・`-max_len=20000`。クラッシュは artifact に残す

標的の本体は `uso800_fuzz::targets`（stable でコンパイル・テストされる）で、`fuzz/fuzz_targets/*.rs` は 1 行ずつ。

形式化の手助け（Round F。`docs/spec/formalize.md`）の標的が 3 つあります。既定の標的には入れず、名前を並べて回します（`sh scripts/fuzz-local.sh 600 import formalize_draft formalize_compare`）。

| 標的 | 入力 | 神託 |
|---|---|---|
| `import` | 先頭の 1 バイトで形式（偶数 = SQL、奇数 = JSON）、残りが資料。種は `examples/formalize/library.sql`・`library.openapi.json` | panic しない・決定的・エラーのときは下書きが空・下書きは構文と型の検査を通る |
| `formalize_draft` | 先頭の 1 バイトで仕様あり・なし、残りが要件ファイル。種は見本の要件ファイル 3 つ | panic しない・決定的・下書き（仕様の後ろに足したもの）が構文と型の検査を通る |
| `formalize_compare` | 入力が式の候補。決まった仕様の 2 つの候補と比べる（スコープ `2 but 3 steps`、時間の上限 0.5 秒） | panic しない・分かれ目の例の真偽が組の向きと合う・関係と例の有無が合う・まとまりが候補を分ける |

2026-12-03 に回し、`import` で 3 件のバグを見つけて直しました（`docs/bugs.md` の F1〜F3）。直したあと、3 つとも各 900 秒回して落ちませんでした（`import` 862084 回・`formalize_draft` 824980 回・`formalize_compare` 43786 回）。本物の資料で直したあと（Round F の熟成）にも各 600 秒回し、`import` で 1 件（B31。列の名前 `Let` が予約語 `let` になる）を見つけて直しました。直したあと `import` を 600 秒（464430 回）、`formalize_draft`（662955 回）・`formalize_compare`（37489 回）とも落ちませんでした。

### 2.6 見つかったバグ

回帰の入力は `crates/uso800-fuzz/tests/fuzz_regressions/`（`.uso` は `regressions_stay_fixed`、`.json` は `log_regressions_stay_fixed` が毎回通す）。表の番号は、この章の通し番号と、台帳（bugs.md）の B 番号を並べて書く（台帳の B1 は 4 章の「uso800 で uso800」で見つけたもの、B8 は 5 章、B9 は 2・3 章の道具ではなくテストの題材作りで見つけたもの）。

| # | 入力 | 症状 | 原因 | 直し |
|---|---|---|---|---|
| 1（bugs.md の B2） | `a + a + … + a`（20000 個）。`.f` の鎖・`and` の鎖・`;` の鎖も | `uso800 parse`/`check` がスタックオーバーフローで落ちる（SIGABRT）。約 5000 個から | 左結合の鎖は繰り返しで読むが、左（`;` は右）に深い AST になり、あとの段（型検査・翻訳・書き出し）が再帰で読む。括弧・前置演算子の入れ子には上限（`MAX_DEPTH`）があったが、鎖にはなかった | 構文解析で鎖の長さに上限（`MAX_CHAIN` = 1000。現在の入れ子の深さとの合計）を課し、E0201 で断る（`chain_*.uso`） |
| 2（B3） | `run { always always … (26 個) some A } for 2 but 3 steps` | 30 秒以上かかる（`always` が 1 つ増えるごとに 2 倍。`once`・`until` の入れ子も同様） | 自己検査の評価器（`eval.rs`）が、時相演算子の中身を位置の数の累乗で評価していた。翻訳（SAT）側は多項式 | 時相演算子の値を（式・位置・展開の長さ・変数の世代）でキャッシュ（`always_nested_40.uso` ほか 4 本） |
| 3（B4） | `check … for exactly 200 N`（`sig N { nxt: lone N }` の `^nxt`・`*nxt`・`nxt >> nxt >> nxt`） | 200 個で 1 分以上、1000 個では事実上止まらず、メモリも使い切る | 結合・閉包は密な行列で n^3 個のゲートを一度に作る。ノード数の上限（E0901）は、作り終わってから確かめていた | `BoolMatrix::join_cost`・`product_cost`・`closure_within` で、作る前に見積もって E0901（`closure_200_atoms.uso`） |
| 4（B5） | ITF の `mbt::nondetPicks` が `{"tag":"Some","init":"o1"}`（要素が 2 つ、`tag` が `Some`、`value` がない） | `uso800 trace --itf` が panic（`itf.rs`） | `m["value"]` の添字アクセスが、キーの有無を確かめずに panic した | `value` があるときだけ開く（`itf_some_without_value.itf.json`） |
| 5（B6） | `uso800 simulate --assert Missing`（MCP の `simulate` の `asserts`）。`runs`・`steps`・`scope` が 0 のときも | status `internal_error`・E0900・終了コード 70 | 使う側の指定の誤りを `Fail::Internal` にしていた | `unsupported`（E0390。終了コード 2）で返す（`bad_simulate_options_are_not_internal_errors`） |
| 6（B7） | `testgen --scope 6`（`seq` の引数を持つ操作の仕様。MCP の `testgen` も） | status `internal_error`・終了コード 70 | 評価器が「範囲が大きい `seq` の引数を持つ操作の検算」を断る（`EvalError::Unsupported`）のを、`GenError::Internal` に丸めていた | `unsupported` で返す。`simulate` の作ったトレースの検算も同じ（`testgen_big_seq_scope_is_unsupported_not_internal`） |

直せなかったもの（[案]。決めるのは人）:

- **ソルバーに時間・衝突の上限がない**（**Round 24 で直した**。`check`・`run`・`test` の `--timeout SEC` と MCP の `timeout_seconds`。いまは `trace`・`testgen`・`simulate`・`enabled` にも付いている。指定したときだけ効き、既定は上限なし。時間切れは status `timeout`・診断 `E0902`・終了コード 3。bugs.md の O1。下の記述は Round 22 の時点のもの）: `check E for 1 C, unbounded steps`（`always eventually` の活性）に、独立な `var` を持つ別の仕様を足すと、BatSat が 30 秒以上決着しない
  （`CLAUDE.md` の「k-liveness」の残りと同じ種類）。`resource_limit`（E0901）は翻訳の大きさの上限で、求解の時間は測っていない。
  対応するには `SatBackend` に探索の量の上限（`--max-conflicts` など）を足し、`Unknown` を `timeout` として返す必要がある。
  既定値を決めると、いま長くかかって解けている仕様が変わりうるので、決めずに残してある。ファザーは `budget.rs` で包んで避けている。
  同じ種類で見つかったもの: 種を変異させた `mutex_peterson.uso` の `run … for exactly 63 Proc, 4 steps`（100 秒以上）、
  `check { all n: Node | not (n in n >> ^next) } for 63`（鳩の巣原理に似た充足不能の問題。30 秒以上）、
  `run … for exactly 15 Node, 12 steps`（30 秒以上）。どれも翻訳は速く、時間は BatSat の求解。
- ソースファイルの読み込みに大きさの上限がない（`uso800 check /dev/zero` は読み続ける）。ファザーでは試していない（メモリを使い切るため）。**Round 24 で直した**（bugs.md の O2。16 MiB まで。CLI は終了コード 64、MCP は `E0003`）。上の記述は Round 22 の時点のもの。

### 2.7 回した量（この環境。release）

| 入口 | 入力の数 | 結果 |
|---|---|---|
| `.uso`（構文・型検査・求解・`test`。決定性の確認つき） | 約 100000（型検査を通ったのは約 2 割。求解したコマンド約 3 万） | 上の 1〜3 を見つけて直したあと、40000 件・4000 件×複数の種で、問題なし |
| ログ・部分ログ・並行のログ・ITF・写像 | 約 80000（種 2・3・77。1 件ごとに 2 回検査） | 上の 4 を見つけて直したあと、20000 件（種 77）で問題なし |
| MCP のツール 13 種 | 約 40000（種 4・5・41・42・43） | 上の 5・6 を見つけて直したあと、問題なし（`lean` の `no_results: false` が、巨大なスコープの仕様で止まらなかったのは、上の SAT の件） |
| ブラウザの入口 | 1500（種 12） | 問題なし |
| `cargo-fuzz`（libFuzzer。Round 23。`sh scripts/fuzz-local.sh 600`） | 4 標的 × 600 秒: `spec` 42553 回・`log` 231748 回・`itf` 268654 回・`spec_and_log` 470671 回（計 約 101 万回。カバレッジの辺 `spec` 27691） | 落ちた入力・止まらない入力・メモリの使いすぎ（4 GB）なし |
| CLI（プロセス） | 約 3000 回の起動（引数だけ壊したもの 150 を含む） | 上の 5 を見つけた。直したあと、手元で 3000 回（種 23。Round 23）を回し直して問題なし |

### 2.8 要件ファイルと hook のファジング（2026-11-30）

`uso800 req check`（要件ファイル `X.requirements.md` の読み取りと突き合わせ）と、`uso800 hook`（`.uso800/issues.json` を書く）の頑丈さを確かめる。
設計は [requirements.md](requirements.md)、仕様書は `docs/manual/06-commands.md` の 6.17・6.20。

**生成器**（`crates/uso800-fuzz/src/reqfuzz.rs`。種は `examples/requirements/` の 2 組と小さな 1 組）:

- 表の作り方（列）: 列の数の過不足・全角の `｜`・`\|`・タブ・全角の空白の飾り・先頭の `|` なし・巨大な表（3000 行）・とても長い行（10 万文字）・制御文字
- 表の作り方（見出し）: 見出しの崩れ（`##要件`・`### 要件`・全角の空白）・区切り行の崩れ・表の途中の空行・コードブロックの中の偽の表（閉じない `~~~` も）・見出し `## 要件` が 2 つ・表が 2 つ
- 表の作り方（セル）: ID の重なりと形（`req-1`・`REQ--1`・全角の数字）・`[案]` の位置（前・中・全角 `［案］`）
- 表の作り方（仕様の列）: `a,,b`・先頭と末尾の `,`・`fair  名前`（空白 2 つ）・`fair`・`fair a b`・存在しない名前
- 種の変異: 行の削除・複製・入れ替え、列の入れ替え、名前を 1 文字変える、行をつなぐ・切る、ID を別の行と同じにする
- バイト列: BOM・CRLF・`\r` だけの改行・U+2028・不正な UTF-8（`0xff`・途中で切れた 2 バイト・サロゲート）・切り詰め・でたらめな文字列

**神託**（`check_bytes`・`check_report`）:

- 落ちない・同じ入力で同じ結果・JSON にできる
- `line` が 1 以上で、ファイルの行数（空のファイルは 1）以内
- 番号（E1001〜E1011）と重さが合う（E1001〜E1005 が `error`）。`issues` は `(line, code)` の順。E1001 のときは、要件が 0 件
- 読み取った要件の ID の形と種類が正しい。`draft` が文の先頭の `[案]` と合う
- 要件ごとの注意が、列の中身と合う。E1008 は「例」が空で `仮定` でないとき、E1010 は `操作` で「観測」が空のとき、E1011 は `[案]` で「仕様」が空のとき。E1009 の数は、あいまいな語の数。E1003 の数は、重なった ID の数
- 仕様のあるなしで、読み取った要件と、仕様に関わらない問題（E1001〜E1003・E1008〜E1011）が変わらない

**意味を変えない書き換え**（`metamorphic`）: 次の書き換えで、結果が変わらないこと。

- CRLF・行末の空白・セルのまわりの空白（全角・タブ）・末尾の改行なし
- 前に足す行（問題の `line` がその分ずれるだけ）・前に足すコードブロックの中の偽の表・あとに足す別の節
- 先頭の BOM（見出しが 1 行目にあるときも）

**構造からの往復**（`roundtrip`）: 構造（ID・文・種類・仕様の項目・例の項目・観測）を、区切り（`,`・`、`・`，`）・`` ` `` の囲み・空白・`\|`・行末の `|` の省略・CRLF をばらつかせて表に書き、読み取った要件が元の構造と一致すること。

**入口ごと**:

- コア（プロセス内）: 上の神託と、書き換えと、構造からの往復
- MCP の `req_check`: コアの結果と、`issues`・`requirements`・`ok` が一致する（テキストでも、ファイルでも）
- CLI のプロセス: 終了コードが 0・1・2 のどれか。`--json` が JSON で、`schema_version`・`ok`・`issues`・`requirements`・`diagnostics` を持つ。`ok` と終了コードが合う（仕様の誤りか E1001 なら 2、対応のエラーなら 1）。同じ入力で同じ出力。通常表示と `--plain` の診断の番号の並びが、`--json` と同じ。`--plain` の最後の行が、終了コードと合う。MCP と一致する
- `cargo-fuzz` の標的 `req`: 先頭の 1 バイトで仕様を選び、残りを要件ファイルにして、`check_bytes` を呼ぶ
- 仕様のほうを壊す変種（型の誤り・BOM つきの壊れた仕様）も混ぜる

**hook**（`crates/uso800-cli/tests/hook_cmd.rs`）の神託:

- 終了コードは常に 0。標準出力は、空か 1 行の JSON
- `issues.json` は、常に読める JSON
- Stop は 1 回だけ止める（`stop_hook_active` が `true` なら止めない）
- 別のファイルの問題は残る。直したら、`issues.json` から消える

場面は次のとおり。

| テスト | 場面 |
|---|---|
| `malformed_inputs_never_break_the_hook` | 空・壊れた JSON・`null`・配列・`tool_input` や `file_path` がない・型が違う・NUL を含むパス・不正な UTF-8・BOM・10 万個の `[`・深い入れ子・5 MB の余計な項目・17 MB の入力・引数の誤り |
| `no_git_no_head_untracked_and_deleted` | git でないフォルダ・コミット 0 個（`HEAD` なし）・追跡されていないファイル・削除したファイル・消して作り直したファイル |
| `odd_paths_names_and_locations` | 空白・日本語・`..` を含むパス・`cwd` の外のファイル・git の外の別の場所・シンボリックリンク（ファイル・ループ・壊れたリンク・フォルダ） |
| `broken_or_unwritable_store` | `issues.json` が空・でたらめ・`[]`・`null`・形が違う・途中で切れている・BOM つき・場所がフォルダ・`.uso800` がファイル・読み取り専用のフォルダ（root では効かないので、書けてしまうなら飛ばす） |
| `tools_and_repeated_calls` | `Write`・`MultiEdit`・`Edit`・知らないツール名・同じ入力を続けて 2 回（出力が同じ・問題が重ならない） |
| `stop_blocks_once_and_other_files_stay` | Stop の止めかた・別のファイルの問題が残る・直すと消える・30 件を超える問題 |
| `parallel_hooks_do_not_lose_or_break_issues` | 12 個の hook を同時に動かして、全部の分が残る・書き込み中に読んでも壊れていない・錠と一時ファイルが残らない |
| `stale_and_held_locks_do_not_block_the_hook` | 古い錠は捨てる・ほかが持つ錠は数秒で諦めて進む |
| `big_and_odd_spec_files` | 20 MB の `.uso`・不正な UTF-8・BOM・NUL・空・CRLF・不正な UTF-8 の要件ファイル |
| `random_edit_sequences_keep_the_store_consistent` | 仕様と要件ファイルをランダムに書き換えては hook を呼ぶ。`issues.json` の要件ファイルの分が、同じ入力の `req check --json` の問題と一致する。Stop が `issues.json` と合う |

回し方（環境変数は 2.4 と同じ。`fuzz_req` は `USO800_FUZZ_ITERS`・`USO800_FUZZ_SEED`、hook のランダムな列も同じ）:

```sh
USO800_FUZZ_ITERS=200000 USO800_FUZZ_SEED=41 cargo test -p uso800-fuzz --release --test fuzz_req mutated -- --nocapture
USO800_FUZZ_ITERS=40000  USO800_FUZZ_SEED=43 cargo test -p uso800-mcp  --release --test fuzz_req -- --nocapture
USO800_FUZZ_ITERS=6000   USO800_FUZZ_SEED=44 cargo test -p uso800-cli  --release --test fuzz_req -- --nocapture
USO800_FUZZ_ITERS=1500   USO800_FUZZ_SEED=45 cargo test -p uso800-cli  --release --test hook_cmd random -- --nocapture
sh scripts/fuzz-local.sh 600 req
```

見つかったバグ（bugs.md の B15・B16・B17）:

| # | 入力 | 症状 | 原因 | 直し |
|---|---|---|---|---|
| 1（B15） | 先頭に BOM、見出し `## 要件` が 1 行目 | E1001「見出しが見つかりません」（`req check`・MCP・hook） | 見出しを `trim_end() == "## 要件"` で探すので、BOM が付いた 1 行目だけ一致しない | `check_requirements` の入口で先頭の BOM を外す |
| 2（B16） | 12 個の hook を同時に動かす | `issues.json` に 6 件しか残らない（Stop が見落とす） | 読む・直す・書くに排他がなく、あとから書いた hook が上書き。一時ファイルの名前も共通 | `.uso800/issues.lock` の中で読み直して書く。一時ファイルはプロセスごと |
| 3（B17） | 20 MB の `.uso`・`b/../x.uso` のようなパス | 上限なしで読む（16 MB の上限はほかのコマンドだけ）・文字の上だけで上へたどって、別の `.git` を根にしうる | `read_to_string` を直接使い、`ancestors()` をそのまま使っていた | `read_source_file`（16 MB・不正な UTF-8 は置き換え）・親のフォルダを `canonicalize` してから根を探す |

ほかに、設計どおりだが知っておくこと（直していない）:

- 全角の `｜` は表の区切りではなく、全角の `｜` で書いた表は「表に要件の行が 1 つもない」（E1001）になる。全角の `［案］` は `[案]` と見なさない。`\r` だけの改行は行を分けない
- `.git` も `.uso800/` もないフォルダでは、hook の根がファイルのフォルダになり、stop は `cwd` より深いフォルダのファイルの問題を見つけられない（`.uso800/` を根の目印にすることにした。requirements.md の 8.5）

回した量（この環境。release。2026-11-30）:

| 入口 | 入力の数 | 時間 | 結果 |
|---|---|---|---|
| コアの読み取り（変異。種 41。約 2 GB のテキスト） | 200000 | 21 秒 | 問題なし（B15 は、書き換えのテストが先に見つけた） |
| 意味を変えない書き換え（種 42） | 100000 | 5 秒 | B15 を見つけて直したあと、問題なし |
| 構造からの往復（種 47） | 300000 | 11 秒 | 問題なし |
| MCP `req_check` とコアの一致（種 43） | 40000（4 回に 1 回はファイルでも） | 19 秒 | 問題なし |
| CLI のプロセス（種 44） | 6000 件（30000 回の起動） | 56 秒 | 問題なし |
| hook のランダムな編集の列（種 45） | 1500 手（1 手ごとに hook・`req check`・Stop を起動） | 13 秒 | 問題なし |
| `cargo-fuzz` の標的 `req`（libFuzzer。330 秒） | 161076 回 | 330 秒 | 落ちた入力・止まらない入力なし |
| `cargo-fuzz` の標的 `req`（libFuzzer。`sh scripts/fuzz-local.sh 600 req`） | 313200 回 | 600 秒 | 落ちた入力・止まらない入力なし |

## 3. 変異テストとカバレッジ（Round 22）

「テストが通る」ことと「テストがバグを見つける」ことは別。ここでは、テストが見逃すバグの種類（変異テスト）と、
テストが通っていない所（カバレッジ）を測り、穴を埋めた。

### 3.1 回し方（手元が基本）

```sh
cargo install --locked cargo-mutants cargo-llvm-cov
rustup component add llvm-tools-preview

# カバレッジ（約 10 分）
cargo llvm-cov -p uso800-core -p uso800-syntax -p uso800-sat --json --summary-only --output-path target/cov.json
cargo llvm-cov report --lcov --output-path target/cov.lcov      # 行ごとの通っていない所

# 変異テスト（意味の中心の小さなファイルから。テストはそのファイルに効くものだけ）
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo mutants -p uso800-core -j 2 --timeout 120 --minimum-test-timeout 60 \
  -f crates/uso800-core/src/circuit.rs -f crates/uso800-core/src/cnf.rs -f crates/uso800-core/src/symmetry.rs \
  --output target/mut -- --test circuit --test cnf --test matrix --test bitvec --test symmetry --test differential
```

- `--shard k/n` の `k` は 0 始まり（`0/2` と `1/2`）。
- テストの絞り込み（`-- --test …`）は速さのため。絞ったテストが見逃しても、絞らなかったテストが殺すことがある。
  生き残りは、広いテストの組（`ordering_fix`・`specs`・`core_audit`・`solver_diff` など）で回し直して確かめた。
- CI は `.github/workflows/quality.yml`（`workflow_dispatch` だけ。Actions の利用枠のため、定期実行はしない）。
  カバレッジの要約と変異の一覧は成果物（artifact）に残る。基本は手元で回す。変異の対象は 2 組だけ（`circuit.rs`・`cnf.rs`・`symmetry.rs` と、`matrix.rs`・`bitvec.rs`。後者は `int_brute` のテストも回す）。`eval.rs` の標本は手元で `--shard` を付けて回したもので、CI には入っていない。
- 分岐（branch）のカバレッジは、stable の `cargo llvm-cov` では測れないので、行・関数・region だけを見た。

### 3.2 カバレッジ（`uso800-core`・`uso800-syntax`・`uso800-sat` のテスト）

（Round 22 の測定値。この表の数は、その後に足したテストや機能の分は含まない。）

| ファイル | 前（行・未到達） | 後 |
|---|---|---|
| 全体 | 88.95%（2630 行） | 90.71%（2215 行） |
| `uso800-core/src/translate.rs` | 92.4%（169） | 95.7%（96） |
| `uso800-core/src/eval.rs` | 89.2%（210） | 93.7%（123） |
| `uso800-core/src/circuit.rs` | 95.9%（10） | 95.9%（10） |
| `uso800-core/src/cnf.rs` | 97.3%（3） | 100%（0） |
| `uso800-core/src/matrix.rs` | 100% | 100% |
| `uso800-core/src/bitvec.rs` | 98.7%（4） | 100%（0） |
| `uso800-core/src/symmetry.rs` | 98.3%（3） | 98.3%（3） |
| `uso800-core/src/conformance.rs` | 87.1%（274） | 91.4%（183） |
| `uso800-core/src/typeck/expr.rs` | 84.2%（149） | 94.7%（50） |
| `uso800-sat/src/cnf.rs` | 67.1%（56） | 98.5%（3） |

意味に関わる所で通っていなかったもの（足したテスト）:

- 評価器（`eval.rs`）の、整数が桁あふれして「未定義」になる経路の、過去の演算子（`once`・`historically`・`since`・`triggered`・`before`）と
  `releases`、整数を返す関数、`disj` つきの述語・操作 → `int_brute.rs` に総当たりを足した（回路と評価器の答えを全割り当てで突き合わせる）。
  `let` の集合・真偽値 → `int_specs/eval_forms.uso`
- 型検査の診断（引数・戻り値の項数と種類、量化子の範囲、重複した変数、条件式の種類、比較）→ `typeck_errors/q22_*.uso`
- ログの読み取りの診断（形・名前・原子・タプル・上限・曖昧な名前）→ `tests/log_errors.rs`
- 未対応の理由（atom リテラル、入れ子の矢印の多重度）→ `tests/unsupported_reasons.rs`
- `ClauseRecorder`・`Cnf::with_units`（証明書の経路。cadical なしでは通らなかった）→ `uso800-sat/src/cnf.rs` の単体テスト

残っている未到達（意図したもの）: 証明書の書き出し（`cert_export.rs`・`run.rs` の `certify`。`cadical` feature のテストが通す）、
`itf.rs`・`query.rs`・`testgen`・`simulate` の一部（CLI・MCP のテストが通す。この測定は core のテストだけ）、
実行器の「保険」の枝（型検査が先に弾くもの。例: `check inductive` の形の検査は E0420 が先に出る）。

### 3.3 変異テスト

| 範囲 | 変異の数 | 殺した | タイムアウト | 生き残り | 実行不能 |
|---|---|---|---|---|---|
| `circuit.rs`・`cnf.rs`・`symmetry.rs`（絞ったテスト） | 208 | 132 | 13 | 31 | 32 |
| 上の生き残りを、広いテストの組で回し直し | 64 | 43 | 0 | 17 | 4 |
| `matrix.rs`・`bitvec.rs` の半分（`--shard 1/2`） | 149 | 109 | 10 | 1 | 29 |
| `matrix.rs`・`bitvec.rs` のもう半分（`--shard 0/2`） | 148 | 105 | 1 | 5 | 37 |
| `eval.rs` の 1/12（`--shard 1/12`、標本） | 77 | 41 | 0 | 7 | 29 |

（タイムアウトは、変異で無限ループになったもので、検出されたものとして数える。「実行不能」はコンパイルできない変異。）
測った範囲は、`circuit.rs`・`cnf.rs`・`symmetry.rs`・`matrix.rs`・`bitvec.rs` の全体と `eval.rs` の標本。`translate.rs` は回していない。
注意: `--shard 0/2` の実行中に、メモリ不足で子プロセスが 1 つ以上 kill された。kill されたテストは「失敗 = 殺した」に
数えられるので、その実行の「殺した」は多めかもしれない。

#### 生き残りの扱い

**テストを足して殺したもの**

- `CnfEncoder::assert_guarded` のセレクタの向き（`!sel` の `!` を消す）。unsat core の単位で、絞ったテストには直接のテストがなかった。
  → `tests/cnf.rs::assert_guarded_imposes_the_formula_only_when_the_selector_holds`
- `CnfEncoder::node_lit`（常に `None`）。証明書の書き出しだけが使う。→ `node_lit_reports_only_converted_nodes`
- `BoolMatrix::is_empty`（常に `true`）→ `tests/matrix.rs::is_empty_and_len_follow_the_non_false_cells`
- `check_width`（検査を消す）・`BitVec::bits`（空を返す）→ `tests/bitvec.rs` の `width_mismatch_panics`・`zero_width_is_rejected`・`too_wide_is_rejected`・`bits_are_lsb_first_and_match_the_width`
- 評価器の `let`（集合・真偽値）の枝 → `int_specs/eval_forms.uso`

**等価な変異（意味が変わらない・結果に出ない）**

- `FastHasher::write_u64`・`write_usize` を空にする（`circuit.rs`）: ハッシュが全部同じ値になるだけで、表の中身は変わらない（遅くなるだけ）。
- `Circuit::at_least` の `k - 1` を `k + 1`・`k / 1` にする: カウンタの段が増えるだけで、`row[k - 1]` は同じ値。
- `bitvec::sum` の `(k - 1)`（`ceil(log2 k)` の計算）の変異・`count` の `>` → `>=`: 幅に余分な符号拡張が増える・空の桁が 1 つ増えるだけで、値は同じ。
- `symmetry::break_symmetry` の `sig_static`・`field_static` の判定と並べ替え（`==` → `!=`、`filter` の `!`）: 辞書順に比べるビット列の並びが変わるだけ。
  どの並びでも健全（SAT / UNSAT は変わらない）で、変わるのは「どの同型な解を残すか」だけ。
- `symmetry::all_classes` の `Gate::FALSE`・`Gate::TRUE` の枝: 所属が定数の原子は、専用の原子（クラスから除かれる）にしか現れず、
  実際の境界では到達しない（`tests/symmetry.rs::atoms_with_fixed_membership_are_not_swapped_with_free_ones` で、上界・`exactly` の仕様を有効・無効で突き合わせた）。

**未決（低リスクと見て、足していない）**

- `symmetry::fix_orders` の条件（`&&` → `||`、`<` → `<=`、`!` の削除など 12 件）。順序の固定は最適化で、
  `tests/ordering_fix.rs`（固定あり・なしで SAT / UNSAT と core が同じ）が結果を守っている。条件を緩める変異は、
  固定しなくてよい場合まで固定しても結果が変わらない形で残る。固定の条件を直接測るテスト（固定された翻訳の大きさ）は、まだない。
- `eval.rs`: `Evaluator::var_rel` の整数の変数の枝（302 行）。到達する式を作れなかった。
- `translate.rs`・`eval.rs` の残り（全体の標本は 1/12 のみ）は未測定。

### 3.4 見つかったバグ

なし。足したテストはすべて、既存の実装で通った（バグの発見ではなく、テストの穴を埋めた）。
ただし、**テストの穴**は見つかった（上の「テストを足して殺したもの」。たとえば `assert_guarded` のセレクタの向きは、
絞ったテストの組では、反転させても気づかれなかった）。

## 4. uso800 で uso800 を検査する

uso800 の設計を `.uso` の仕様に書き、uso800 で矛盾や反例を探す。さらに、その仕様から作ったケースや予想を、本物の実装（CLI）に当てる。
置き場所は `selfcheck/`。回し方は `sh scripts/selfcheck.sh`（手元の `check-all.sh` と、CI の `check` ジョブが同じものを回す）。

### 4.1 題材と仕様の要点

| 仕様 | 題材（設計・実装） | 書いたこと |
|---|---|---|
| `selfcheck/explore.uso` | 探索の操作（`docs/spec/explore.md`・`run/explore.rs`） | 解を（構造・状態 0〜2）の 4 つの Bit で表し、fork 0・fork 1・new init・new config・new trace の条件を `pred` に。入れ子・アンカーが返らない・「アンカーと違う解は new config・new init・fork 0 のちょうど 1 つに入る」を `assert`。繰り返し（`action emit`）は「違いを見る部分が、アンカーとも返した解とも違う解だけを返す」を書き、重なりがない・尽きたら漏れがない・尽きるところまで行ける（`run`）を確かめた。関係のテスト（`is sufficient for`・`is consistent with` など）も使った |
| `selfcheck/explore-lasso.uso` | 同上（戻り先つき） | 戻り先を持つ解 12 個の個数（fork 0 = 5・fork 1 = 2・fork 2 = 2・new init = 1）をモデルに書いた。fork K の K が最後の状態だと、返るのは戻り先だけが違う解 |
| `selfcheck/partial-enabled.uso` | 部分ログからの「いま有効な操作」（`conformance.md` 11.6・`partial.rs`） | ログに合う埋め方の集合 `Log.valid`・埋め方ごとの状態 K のガード。実装の 2 回の SAT（`ログ ∧ ガード`・`ログ ∧ ¬ガード`）の組が、文書の定義（enabled・maybe・disabled）と一致する・各 action がちょうど 1 つの判定・矛盾したログは判定なし・状態 K が決まっていれば maybe なし・ログが伸びると maybe は enabled か disabled に動くだけで、enabled と disabled は入れ替わらない |
| `selfcheck/all-exitcode.uso` | `--all` の集計と終了コード（`mcp-cli.md` 13 章） | 終了コードは「各コマンドを単独で回した終了コードの最大値」。最大値が 1 つに決まる・0 になるのは全部 0 のときだけ・足すと減らない・分けて回しても同じ |
| `selfcheck/requirements/hook-stop.uso` | `uso800 hook`（post-tool-use・stop）の状態遷移（`requirements.md` の 4 章・8.5 節。4.7） | ファイルごとの「問題のいちばん重い重さ」・ファイルの有無・`stop_hook_active` の入力・出力を状態にし、`edit`・`removeFile`・`restoreFile`・`stop`・`newPrompt` の 5 つの操作で書いた。止める条件・「1 回だけ止める」・reason に並ぶファイル・post-tool-use の出力が、編集したファイルの問題で決まることを `assert` に |
| `selfcheck/requirements/req-check.uso` | `uso800 req check` の診断と終了コードの判定（`requirements.md` の 1・2 章・8.1〜8.3 節） | 要件の表の 1 行（`Req`）と仕様の宣言（`Decl`）から、E1001〜E1011・終了コード・`ok` が決まる規則を `pred` で書き、結果（`Result`）を関係にした |
| `selfcheck/requirements/diff-approval.uso` | `uso800 diff` の承認の判定（`requirements.md` の 3 章・8.4 節） | 項目の種類（assert・invariant・init・fair）・変更・分類から、`risk`・`needs_approval`・終了コードが決まる規則。宣言も変わったときは分類できない |

どの `check` も範囲内で「反例なし」、`run` は sat（空振りなし）。`uso800 test` の関係のテストも通る。

### 4.2 uso800 が仕様の中で見つけたこと

- **空振りの検出が効いた**: `explore.uso` の関係のテストを最初 `for exactly 16 Sol` なしで書くと、`invariant AllSolutions` が既定の範囲（3）で矛盾し、`E0331`（前提だけで矛盾）と `E0352`（P だけでも成り立たない）の警告が出て、`is consistent with` は `vacuous` で不合格になった。範囲を直したら通った（機能の意図どおり。仕様側の誤りを uso800 が指した例）
- **設計文書の穴（explore.md）**: 次の 3 点は実装を動かして確かめたが、文書には書かれていない。[決定] は変えず、振る舞いの説明として [explore.md](explore.md) の 1 章に足した（Round 22）。
  1. `fork K` が同じにする「状態 0〜K の全関係」には、`var` でない sig の所属（構造）も含まれる。`sig A` の範囲が `for 3 A` でも、アンカーの `A` の原子の集まりが固定されるので、「A の原子が 2 個の解」から fork すると「A が 3 個の解」は返らない（`for 3` の探索の感覚とずれる。1 章の表の「状態 0〜K の全関係」に「`var` でない sig・フィールドを含む」と足す案）
  2. `new init`・`new config` は、返す解の「違いを見る部分」が**アンカーとも返した解どうしとも**違うので、条件を満たす解の数ではなく、初期状態・構造の**値の種類の数**で尽きる。1 章の表は条件の説明に読めるので、「個数は値の種類まで」と足す案（`explore-lasso.uso` の `NewInitCount`）
  3. `fork K` の K が最後の状態（`n-1`）のとき、返るのは「戻り先だけが違う解」（5 章の「重複しない」は同じ振る舞いの別の表現のことで、戻り先が違えば別の振る舞い）。`fork` の K の範囲（0 以上 n-1 以下）の説明に足す案
- **実装の不具合 1 件**（4.4 に記す）: 標準出力を閉じた読み手（`uso800 … | head`）で panic

### 4.3 モデルに基づくテスト（uso800 で uso800 を）

仕様（モデル）から、予想・条件・ケースを作り、本物の実装に当てて突き合わせる。実装は別のプロセス（CLI）を呼び、評価器と SAT の別の道・全探索で答えを作る。

| スクリプト | モデル | ケース・予想の作り方 | 実装に当てるもの | 答え合わせ |
|---|---|---|---|---|
| `scripts/selfcheck-partial-test.mjs` | `partial-enabled.uso` | `uso800 testgen examples/order.uso --count 48 --steps 4 --scope 2 --rejects 0`（状態は 4 ステップまで・Order 2 つ）の accept のケース 24 件（`--count` の既定 24。`--seed` の既定は 20260）。status を 1〜2 状態ぶん未知（`null`）にし、`actions` を 60% の確率で付け、35% の確率で既知の状態の値を壊して矛盾・絞り込みを作る。ステップ K も乱択（種は固定） | `uso800 enabled --log 部分ログ --step K`（SAT で埋める）の `enabled`・`maybe`・`disabled`・`consistent` | 未知の値の全部の埋め方（1 件あたり 16 または 256）を総当たりし、`uso800 trace`（評価器）でログ全体が合うものだけ残し、各々を `uso800 enabled`（既知の状態の数え上げ）にかけて「全部で有効 = enabled・どれでもない = disabled・両方 = maybe・合う埋め方なし = consistent:false」。法則（action ごとに 1 つの判定・矛盾は終了コード 1 と `log_diverges`・`state_has_unknown`）も確かめる。判定の種類が揃わない（空振り）なら失敗 |
| `scripts/selfcheck-explore-test.mjs` | `explore.uso`・`explore-lasso.uso` | `selfcheck/explore-target.uso`（長さ 3 の解 12 個）の全解（`--next 50`）から、モデルの条件で「返るべき解の集合」を作る | `uso800 run --fork 0/1/2`・`--new trace/init/config` の `--next 50` | 集合が一致（漏れも重なりもない）・アンカーが返らない・`exhausted`・new init は初期状態が重ならない・K が範囲外は 64 |
| `scripts/selfcheck-all-test.mjs` | `all-exitcode.uso` | 反例あり・デッドロック・unsat を混ぜた `selfcheck/fixtures/all-mix.uso`、`examples/perm.uso`、コマンドなし、型エラーのファイル | `check --all`・`run --all` の `summary`・`results`・終了コード | コマンドを 1 つずつ `--cmd N` で回した結果の数え上げ・最大の終了コード・各結果（`stats` の時間以外）と一致。`--all` と `--cmd`・`--next`・`--fork`・`--new`・`--anchor` の組み合わせは 64 |
| `scripts/selfcheck-req-test.mjs` | `hook-stop.uso`・`req-check.uso`・`diff-approval.uso`（4.7） | 仕様の `simulate`・`run --next` で作った例を、実際の要件ファイル・仕様・ファイル・git の履歴に書き出す | 本物の `uso800 hook`・`req check`・`diff` | 状態・診断・`risk`・終了コードが、仕様の例と一致する（詳しくは 4.7） |

ケース数: 部分ログ 24 件（総当たりした埋め方 3700 通りほど。2026-11-30 に回して 3732 通り・合う 20・矛盾 4。種を変えて 40 件 × 3 回も確かめた）・探索の操作 6 通り（12 解）・`--all` のファイル 5 つ。

### 4.4 見つけたバグ

台帳（bugs.md）の B1。

| 項目 | 内容 |
|---|---|
| 再現 | `uso800 run 仕様 --next 30 \| head -c 300` のように、標準出力の読み手が先に閉じる |
| 原因 | Rust は SIGPIPE を無視するので `println!` が `Broken pipe` で panic し、メッセージとバックトレースが標準エラーに出た（終了コード 101） |
| 直し | `main` で panic フックを入れ、`Broken pipe` の panic だけは静かに終了コード 141 で終わる（それ以外の panic はそのまま）。`crates/uso800-cli/src/main.rs` |
| 回帰テスト | `crates/uso800-cli/tests/broken_pipe.rs`（読み手を閉じて起動し、標準エラーに `panicked`・バックトレースがないこと。フックを外すと失敗することを確かめた） |

部分ログの `enabled`・`--all`・探索の操作は、モデル・総当たりと食い違いはなかった（上の件数の範囲で）。

### 4.5 回し方（手元と CI）

```sh
USO800=target/debug/uso800 sh scripts/selfcheck.sh     # 全部
uso800 check selfcheck/explore.uso --all               # 1 つの仕様の全コマンド（check は反例なし・run は sat なら終了コード 0）
uso800 test  selfcheck/explore.uso                     # 関係のテスト（assert P is sufficient for Q など）
node scripts/selfcheck-partial-test.mjs target/debug/uso800 --count 40 --seed 3   # 種・件数を変えて回す
node scripts/selfcheck-req-test.mjs target/debug/uso800 --seed 3                  # 要件の段階（4.7）。種・件数を変えて回す
```

手元の関門 `scripts/check-all.sh`（`QUICK=1` でも回る）と、CI の `check` ジョブ（手動だけ）に 1 ステップ足した。`scripts/selfcheck.sh` は、各 `selfcheck/*.uso` に `check --all --plain` と `test --plain` を回し（`selfcheck/requirements/*.uso` は `req check` も。注意が残れば失敗）、4 つの `selfcheck-*-test.mjs` を回す（環境変数 `USO800`・`PARTIAL_COUNT`。どれかが失敗すれば止まる）。`selfcheck/*.uso` は `--all` の集計で、反例なし・sat のものだけを置く（わざと反例が出る対象は `selfcheck/fixtures/`）。

### 4.6 限界と、やっていないこと

- モデルは設計の**抽象**で、実装そのものの証明ではない（有界の検査。範囲は各ファイルの `for`）。ラッソの戻り先は `explore-lasso.uso` だけに入れた
- モジュールの名前の解決（`open … as`・`private`・E0809・E0802）、並行のログの並べ方、無界の検査の論法（17 章）のメタな検査は、まだ書いていない
- 部分ログのモデルに基づくテストは、status だけを未知にした（`refunded` の `unobserved`・複数の field の組み合わせ・`seq`・`var sig` の未知は、総当たりが重くなるので入れていない）

### 4.7 要件の段階（`req check`・`hook`・`diff`）を uso800 で検査する

要件の段階（[requirements.md](requirements.md)）そのものを、要件ファイルから始めて検査する。要件を `selfcheck/requirements/X.requirements.md` に書き、仕様 `X.uso` にして、仕様から作った入力を本物の `uso800 req check`・`uso800 hook`・`uso800 diff` に当てる。

| 仕様と要件ファイル | 題材 | 要件 | コマンド | `test expect` |
|---|---|---|---|---|
| `hook-stop` | `uso800 hook`（post-tool-use・stop）の状態遷移 | 12 件（構造 1・仮定 1・操作 4・安全性 6） | 8（check 6・run 2） | 19 件 |
| `req-check` | `uso800 req check` の診断（E1001〜E1011）・終了コード・`ok` | 23 件（構造 13・仮定 1・安全性 9） | 11（check 10・run 1） | 42 件 |
| `diff-approval` | `uso800 diff` の `risk`・`needs_approval`・終了コード | 12 件（構造 4・安全性 8） | 11（check 9・run 2） | 32 件 |

どの要件ファイルも `uso800 req check` でエラー 0・注意 0、どの仕様も `check --all` で反例なし（`run` は sat）、`uso800 test` は全部合格。`sh scripts/selfcheck.sh` が、この 3 つを毎回確かめる（要件ファイルに注意が 1 件でも残ると失敗）。

#### 要件を、プラグインで作った手順と費用

1. `claude -p --plugin-dir plugin --model sonnet --max-budget-usd 3 --permission-mode acceptEdits --allowedTools "Read,Write,Edit,Bash,Skill,mcp__plugin_uso800_uso800__*"` で、スキル `uso800-requirements` に「hook の Stop の要件を状態遷移として整理して、要件ファイルと仕様を作って」と頼んだ（`req check` の規則と `diff` の承認の判定も同じ頼み方）。プロンプトは標準入力で渡す（`--allowedTools` は引数を複数取るので、後ろに置いた文を、取り込んでしまう）
2. スキルは、要件の表（種類ごとの `仕様`・`例`・`観測`）と仕様を作り、自分で `req_check`・`check`・`test` を回して直し、点検役のエージェントにも読ませた。1 件あたり 0.66〜0.99 USD（3 件で 2.45 USD）
3. 出てきたものは、人が直した。直した所は各ファイルの冒頭に書いてある。主なものは 4 つ。実際の実装に合わせて状態を足した（post-tool-use・ファイルが消える・戻る・編集したファイル）。突き合わせの対象（`Result`）と入力の制約（`InputShape`）を足した。Lean に書き出せない書き方を避けた。`StructureRule` を実装に合わせて片方向にした
4. `uso800-requirements-reviewer` に、直した 3 組を点検させた（0.34〜0.38 USD。3 件で 1.08 USD）。指摘は blocker 5・should 21・nit 10 件で、ほとんどを反映した（反映しなかったのは、定義の言い直しになる `assert` を実装との突き合わせで補うと書いて済ませたもの）。下の「点検役が見つけたこと」を参照

費用は全部で 3.53 USD（上限 10 USD の範囲）。

#### モデルに基づくテスト

`scripts/selfcheck-req-test.mjs`（`--only hook|req|diff|direct`・`--hook-count`・`--req-count`・`--diff-count`・`--seed`・`--keep DIR`・`--models DIR`・`--strict`）。

| 部分 | モデル | 入力の作り方 | 実装に当てるもの | 答え合わせ |
|---|---|---|---|---|
| `hook` | `hook-stop.uso` | `uso800 simulate`（乱択。1 回 20 本ずつ・14 ステップ・Files 3 つまで）と、狙った `run`（要承認で止める・ファイルが消えて止めない・新しい依頼のあとの再停止など 6 つ）の例 | 本物の `uso800 hook post-tool-use`・`stop`。ファイルを本当に書き換え（要件ファイルは表の形の誤りで、`.uso` は型の誤り・フレームの警告・git の `HEAD` と比べた表明の削除で、なし・注意・エラー・要承認を作る）、`git init` したフォルダで回す | 手順ごとに、issues.json の各ファイルの重さ・ファイルの有無・post-tool-use の出力（なし・additionalContext・systemMessage つき）・stop の出力と reason に並んだファイルが、仕様の状態と一致する。実装の観測をログにして `uso800 trace` にかけ、`conforms` になる。終了コードは常に 0 |
| `req` | `req-check.uso` | 仕様の `run --next 4` に、ランダムな条件（種類・案・あいまいな語・ID の重なり・例や仕様の名前の誤り・表や仕様が読めないなど）を足した例。1 つの例を、実際の表と仕様に書き出す | `uso800 req check X.requirements.md X.uso --json` | 診断の（番号, ID）の多重集合・終了コード・`ok` が、例の `Result`（`pred` で決まったもの）と一致する |
| `diff` | `diff-approval.uso` | 同じく `run --next 4` と条件。例を、項目ごとの before・after（assert・invariant・init の本文を強さの組で作る・fair の語を変える・宣言を足して比べられなくする）に書き出す | `uso800 diff before.uso after.uso --json` | 項目ごとの `change`・`classification`・`risk`、`needs_approval`、終了コードが一致する |
| `direct` | （モデルの外） | .uso を編集したとき対の要件ファイルの分も置き換わる・reason は 30 件まで・壊れた入力でも終了コード 0・E1002 だけの表・既知のずれ | 同上 | 決まった答え |

テストが食い違いに気づくかも確かめた（`--models` で仕様を 1 か所壊して回す）。壊したのは 3 か所。hook の stop が `stop_hook_active` を無視する。E1010 が安全性の行にも出る。`assumption_added` が `init` だけに付く。どれも食い違いとして見つかった（NG は、それぞれ 1 件・7 件・26 件）。

件数と結果（2026-11-30。種 777。この環境）:

| 部分 | 件数 | 時間 | 結果 |
|---|---|---|---|
| `hook` | 1767 本（`simulate` 1500 + 狙った `run` 267）・21828 手順（編集 3064 = なし 856・注意 811・エラー 1030・要承認 367、stop 7243 = block 677・無出力 6566（うち `stop_hook_active` が true で止める対象があったもの 384）、新しい依頼 7011、ファイルが消える 2617、戻る 1893） | 約 9 分 | 食い違い 0。1767 本とも `trace` が `conforms` |
| `req` | 11777 例（表の行 12302）。診断は E1001 907・E1002 423・E1003 599・E1004 3432・E1005 1226・E1006 1931・E1007 1089・E1008 3899・E1009 2913・E1010 968・E1011 6099。終了コード 0 が 5754・1 が 4918・2 が 1105 | 約 68 分 | 食い違い 0 |
| `diff` | 3127 例（項目 6393 = assert 1842・invariant 1550・init 741・fair 2260。分類の 5 種類・変更の 3 種類・`risk` の 5 種類が全部出た）。終了コード 0 が 1068・1 が 2059 | 約 11 分 | 食い違い 0 |

（`--req-count 20000` は、解のない条件が混ざるので、例が 11777 になった。条件を足した `run` の 1 回に約 0.8 秒かかる）

Lean と証明書の総点検（`campaign.mjs`。この 3 つの仕様の 30 コマンド）: Lean への書き出しは 3 つとも通った（直す前の S2〜S5 は下）。UNSAT 25 件の証明書は 25 件とも checked、BatSat と CaDiCaL の答えは 30 件とも一致した。Lean のカーネルだけの検査（kernel）は、25 件とも大きさの上限を超えて飛ばされた。

#### 見つけたこと

| 番号 | 分類 | 内容 |
|---|---|---|
| S1 | 仕様書と実装のずれ（`requirements.rs`） | `仕様` の列の `fair 名前` の名前が操作でなく sig などのとき、`requirements.md` の 8.2 は E1004、本物は E1005（`[案]` の行でも）。再現: `sig Base { var v: lone Base }` `sig Sig0 {}` の `x.uso` と、`\| REQ-A-01 \| 倉庫は放っておかない \| 仮定 \| fair Sig0 \| \| \|` の行だけの表で `uso800 req check x.requirements.md` を回す。**直した**（2026-11-30。実装を仕様書に合わせ、`fair 名前` の名前が操作でないときは E1004 を出す。`requirements.rs` の単体テスト `fair_on_a_non_action_is_e1004`）。直したあとは、この形の入力も外さずに回し、`directSection` でも E1004 だけが出ることを確かめる |
| S2 | Lean への書き出し（`tr.rs`）: `↔` の括弧 | `all i: A \| (some i.f) iff i.g = X` のように、量化子の中に `iff` を置くと、`∀ i ∈ m.univ, m.A i = true → p ↔ q` と書き出され、Lean は `(A i = true → p) ↔ q` と読む。`A` の外の原子では右が偽になって、**uso800 の見つけた例を `decide` が「偽」と答える**。再現: `enum Change { Added, Removed, Changed }` `enum Class { Stronger, Weaker }` `sig Item { change: one Change, class: lone Class }` `invariant X { all i: Item \| (some i.class) iff i.change = Changed }` `test expect { t: { some Item } for 2 Item is sat }` を `uso800 lean` で書き出し、`lake env lean` で回す。ガードの後ろ（`tr.rs` の 1525 行・1594 行あたり）に置く本体が、先頭の層に `↔` を持つとき、括弧で包めば直る。書き出しの差分テストの題材にこの形がなかった |
| S3 | Lean への書き出し: 予約語 | `pred matches[a: A] { some a }` のように、述語に Lean の `matches` を名前にすると、書き出しがコンパイルできない（`unexpected token 'matches'`）。名前のエスケープ（`«matches»`）が要る |
| S4 | Lean への書き出し: 述語を内包表記で | `var` を読む述語を、操作の中の集合の内包表記（`{ f: File \| blocks[f] }`）で使うと、`Decidable (m.File f = true ∧ m.blocks f)` が見つからず、書き出しがコンパイルできない。再現: `enum Flag { On, Off }` `sig File { var present: one Flag }` `sig Hook { var listed: set File }` `pred blocks[f: File] { f.present = On }` `action stop[h: Hook] { h.listed' = { f: File \| blocks[f] } }` を書き出す |
| S5 | 総点検の限界 | `scripts/campaign.mjs` の lean の手順は、`decide` が `maxHeartbeats` に当たったものだけを「重い」として分ける。26 原子の例で `maximum recursion depth` に当たったものは失敗になる（`diff-approval` の `some disj a, b, c, d: Item` の例）。この仕様では例を小さくして避けた。**直した**（2026-11-30。`maximum recursion depth` も「decide が重い」として分ける。ただし同じファイルに `decide` が命題を偽と証明したエラーがあれば、分けずに失敗にする） |

S2〜S4 は、uso800 の仕様を Lean に書き出す総点検（`node scripts/campaign.mjs --only lean --corpus fixed --filter selfcheck/requirements`）で見つかった。仕様の側は、S2〜S4 を避ける書き方にしてある（各ファイルのコメント）。直ったら、書き方を元に戻してよい。S1〜S5 は、すべて直した（2026-11-30。S1 は B21、S2 は B18 と同じ原因、S3 は B19、S4 は B20）。仕様の側の S2〜S4 を避ける書き方は、そのまま残している（直したあとの書き出しでも通る）。

#### 点検役が見つけたこと

- `hook-stop`: `edit` が 1 ファイルだけを更新するモデル（実装は `.uso` の編集で対の要件ファイルの分も置き換える）・.uso に注意が出ないと決めていた（実装は `typeck` の警告を `warning` にする。仕様の側を外した）・`fixedNoBlock` が初期状態でも通る・post-tool-use の出力の `assert` が「どれか 1 ファイル」だけを見ていた・ファイルが戻る場合がない・30 件の上限。反映して、`edited`・`restoreFile`・`directSection` を足した
- `req-check`: 表にない要件（`Result`・`InputShape`）・E1001・E1002 の重さ・ファイル名の誤り・仕様が読めないときの E1011 のモデル。反映し、E1011 は `specValid = Off` の例でも本物と一致した
- `diff-approval`: `StructureRule` の向き（宣言が変わっていなくても検査が最後までできないときは `unclassified` になる）・`risk` を `lone` にすると「高々 1 つ」の `assert` が空振りになる・`emptyReport` が要件と違うものを見ていた。反映した

#### 回し方（要件の段階）

```sh
USO800=target/debug/uso800 sh scripts/selfcheck.sh    # 全部（要件の段階は、件数が小さい既定。REQ_HOOK_COUNT・REQ_REQ_COUNT・REQ_DIFF_COUNT で変える）
node scripts/selfcheck-req-test.mjs target/debug/uso800 --hook-count 1500 --req-count 20000 --diff-count 6000 --seed 777   # 大きく
uso800 req check selfcheck/requirements/hook-stop.requirements.md
node scripts/campaign.mjs --no-build --only lean --corpus fixed --filter selfcheck/requirements   # Lean への書き出し
```

#### 限界

- モデルは、入力を表の行と宣言の種類に抽象している。要件の文の中身（あいまいな語の判定・文字の比べ方）は、`vague` などの印で表した
- hook のモデルは、ファイル 1 つの編集を 1 つの操作にした。`HEAD` との差の中身は `diff` のモデルで確かめ、hook では「要承認が出る・消える」だけを見ている。30 件の上限・対の要件ファイル・壊れた入力は、モデルの外の `direct` で見ている
- `diff` の `unclassified` は、宣言が変わったときだけを作っている（検査が最後までできないなどの原因を作る入力は、作り方がない）
- MCP の `req_check`・`diff_spec` は、CLI と同じ関数を呼ぶので、ここでは CLI だけを見た
- CaDiCaL つきの `target/release/uso800` は、この作業で `cargo build --release -p uso800-cli --features cadical` を作り直して置いた（元のものは CaDiCaL なしだった）


## 5. Lean と証明書による総点検（Round 23）

uso800 が出す答えを、**uso800 の評価器とは別の道**で大量に確かめる。反例・例（SAT 側）は Lean の `decide`、「反例なし」（UNSAT 側）は LRAT の証明書、さらに BatSat と CaDiCaL の答えの一致を見る。
どれも既存の機能（`uso800 lean`・`--certify`・`--certify=kernel`・`--solver cadical`）を、固定の題材と乱択の仕様に大量に回すだけで、新しい機能は足していない。Alloy 本体との突き合わせは別の道（`scripts/alloy-diff.mjs`）で、6 章に書く。

### 5.1 何を確かめるか

| 手順 | 回すもの | 合格の条件 |
|---|---|---|
| `lean` | `uso800 lean SPEC --module … --out …`（結果つき）→ `lake env lean` | Lean が受理する（エラーなし）。反例・例は `example : cex.facts ∧ ¬ cex.X := by decide`（時相はラッソの具体値）なので、uso800 の評価器と Lean の意味が食い違えば落ちる。書き出しの拒否（E06xx）は「飛ばした」として、コードごとに数える（失敗にしない） |
| `cert` | `uso800 check SPEC --all --certify --json` | UNSAT の結果（`ok`・`unsat`）すべてに `certificate` が付き、`status` が `checked`（CaDiCaL の LRAT を Lean の検査器が受理し、回路から CNF への変換の検算も `checked`）。`skipped` は理由ごとに数える。コマンドの状態は、証明書なしの実行と同じ |
| `kernel` | UNSAT のコマンドごとに `--cmd N --certify=kernel`（`USO800_KERNEL_MAX_CLAUSES=1500`・`USO800_KERNEL_MAX_STEPS=400`。同時に 2 つまで） | `checked`（Lean のカーネルだけが受理。使った公理は `propext`・`Classical.choice`・`Quot.sound` だけ）。上限を超えるものは回さず「大きさの上限」として数える |
| `solver` | `uso800 check SPEC --all --solver cadical --json` と、既定（BatSat）の結果の比較 | コマンドごとに、状態（ok・violation・deadlock・sat・unsat・unsupported）が同じで、時相の反例は最短の長さ（状態の数）も同じ（同じ長さの別の反例は構わない） |

`--all` は `--certify` と組み合わせられる（コマンドごとに証明書がつく）ので、仕様 1 件ごとに `--all` で回し、コマンドの番号ごとに結果を見る。`--certify=kernel` だけは、`--cmd N` で 1 コマンドずつ。

### 5.2 仕様の集め方

- **固定**（Round 23 の時点で 330 件。2026-11-30 の時点では、題材が増えて 383 件。Round 118 の時点では、実際のソフトウェアの事例（（非公開の事例））が増えて、重い題材を外して 842 件・外す前は 928 件）: `examples/`・`selfcheck/`・`crates/` の下の `.uso` のうち、わざと壊した入力（`typeck_errors/`・`fuzz_regressions/`・構文エラーの `crates/uso800-syntax/tests/errors/`）と、`open` される側（モジュールの `lib/`・標準モジュール `stdlib/`）を除いたもの（`scripts/campaign.mjs` の `EXCLUDE`）。`crates/uso800-cli/tests/fixtures/hard_*.uso`（わざと難しくした題材。7 本。`--timeout` のテスト用）も、ファザーの種（`corpus.rs`）と同じく除く（2026-11-30 に `EXCLUDE` に足した。それまでは除いておらず、1 本ごとに `--timeout`（既定 240 秒）まで解いて「時間切れ」として飛ばしていた）。`open` を使う仕様は、自分のパスのまま回す（モジュールの解決が通る）。型検査が通らない仕様は「型エラー」として数えて飛ばした（35 件。どれも「型エラーを期待する」題材: `alloy_trace/*_diag.uso`・`*_unsupported.uso`・エラーを確かめるモジュールの題材）
- **重い題材は既定で外す**（Round 118。決定 r97-005 の (b)。ファザーの種と同じ規則）: `-slow.uso` で終わる名前（44 件）・`crates/uso800-core/tests/against/timeout.uso`（1 件）・`crates/uso800-fuzz/slow-seeds.txt` の一覧（41 件。debug の `check` が 10 秒を超える題材。`corpus.rs` の `slow_seeds` と同じ読み方で、`#` から後は書き添え）。合わせて 86 件。`hard_*.uso`（`--timeout` のテスト用。上限なしで解くと決着しないのが正しい）は前から外していて、`--include-slow` でも戻さない。ファザーだけの規則（12KB を超える題材を外す）は持ち込まない。外した題材を回したいときは `--include-slow`（固定が 842 件から 928 件になる）。何が回るかは `node scripts/campaign.mjs --list [--corpus fixed] [--include-slow]` で見られる（ビルドも実行もしない。検査は `scripts/campaign-scope-test.mjs`）。
- **乱択**（4 種類 × 300 件 = 1200 件。`scripts/alloy-gen.mjs`。Alloy との差分テストとは別の種）:

| 種類 | 生成器 | 種 |
|---|---|---|
| `random:struct` | `genStruct`（sig・継承・多重度・量化子・閉包・集合演算・整数・文字列・列 `seq`） | 230000+i |
| `random:temporal` | `genTemporal`（var・action・always/eventually/until・過去の演算子） | 240000+i |
| `random:fair` | `fairify(genTemporal)`（操作に `fair`・`strong fair` をランダムに付ける） | 250000+i |
| `random:count` | `genCount`（解の数を比べるための小さな構造） | 260000+i |

`fairify` は、`alloy-diff.mjs` の中にあったものを `alloy-gen.mjs` に移した（`alloy-diff.mjs` の振る舞いは同じ）。

### 5.3 結果（種 230000・各 300 件・並列 2）

**Round 118 の測り直し（所要時間）**: 範囲は固定 842 件（重い題材を外した）+ 乱択 1200 件 = 2042 件。release ビルド・並列 2 で、**先頭の 640 件（固定の 842 件のうち、`crates/`・`examples/` の途中まで）に 124 分**かかった（実測。この間に失敗は 2 件。1 件は campaign.mjs の誤検出（B68）、もう 1 件は （非公開の事例） の Lean の検算が 600 秒の上限に当たったもの）。2 時間を超えると見たので止め、残りは抜き取りで見積もった（見積り）: 残りの固定のうち （非公開の事例）（34 件）が 780 秒（1 件 23 秒）、`selfcheck/features/forge`（44 件）が 11 秒、乱択は各種類 20 件ずつ 80 件が 96 秒（1 件 1.2 秒）。これを残りの固定 202 件（事例が約 90 件・`selfcheck/` が約 110 件）と乱択 1200 件に当てると、約 36 分 + 24 分で、**全体は約 3 時間（見積り）**。前の「約 80 分」は 383 件の時代の数で、事例が増えて大きく超えた（重い題材を外しても。固定の 842 件の約 4 割が事例で、1 件あたりが大きい）。全体を 1 回で通した実測はまだない。

（Round 23 の記録。固定の題材の件数は、その時点の 330 件の分で、いまの 383 件の分ではない。）

| 題材 | 仕様 | 型エラーで除外 | コマンド | sat 側 | UNSAT 側 | Lean 受理 | `decide` した反例・例 | 証明書 `checked` | カーネル `checked` | 一致 |
|---|---|---|---|---|---|---|---|---|---|---|
| `examples/` | 2 | 0 | 6 | 5 | 1 | 2 | 4 | 1/1 | 0/1 | 6/6 |
| `selfcheck/` | 6 | 0 | 46 | 14 | 32 | 6 | 16 | 32/32 | 4/32 | 46/46 |
| `crates/uso800-core/tests` | 262 | 35 | 1034 | 430 | 587 | 227 | 426 | 587/587 | 447/587 | 1034/1034 |
| `crates/uso800-cli/tests` | 13 | 0 | 19 | 7 | 8 | 13 | 9 | 8/8 | 8/8 | 19/19 |
| `crates/uso800-lean/tests` | 47 | 0 | 481 | 191 | 290 | 47 | 190 | 290/290 | 203/290 | 481/481 |
| 乱択 構造 | 300 | 0 | 1201 | 652 | 549 | 300 | 645 | 549/549 | 531/549 | 1201/1201 |
| 乱択 時相 | 300 | 0 | 1182 | 836 | 346 | 300 | 836 | 346/346 | 150/346 | 1182/1182 |
| 乱択 公平性つき時相 | 300 | 0 | 1184 | 826 | 358 | 300 | 826 | 358/358 | 146/358 | 1184/1184 |
| 乱択 解の数 | 300 | 0 | 757 | 534 | 223 | 300 | 534 | 223/223 | 223/223 | 757/757 |
| **合計** | **1530** | **35** | **5910** | **3495** | **2394** | **1495** | **3486** | **2394/2394** | **1712/2394** | **5910/5910** |

（コマンドの内訳: sat 側は `violation`・`deadlock`・`sat`、UNSAT 側は `ok`・`unsat`。そのほか未対応 `unsupported` が 21 コマンド（`crates/uso800-cli/tests/fixtures` と `crates/uso800-core/tests` の、未対応を確かめる題材）。）

- Lean の拒否は **0 件**。書き出しの拒否（E06xx）は、この題材・乱択では 1 件も出なかった（「飛ばした」の数は 0）
- 証明書は UNSAT 側 2394 コマンドすべてが `checked`（LRAT と変換の検算の両方）。`skipped`・`failed` は 0
- カーネルの検査は、上限（節 1500 まで・LRAT 400 行まで）に収まる 1712 コマンドすべてが `checked`（公理は標準の 3 つだけ）。上限を超える 682 コマンド（28%）は回していない
- BatSat と CaDiCaL は 5910 コマンドすべてで一致（時相の反例は最短の長さも）
- 時間切れ（求解 240 秒・Lean 600 秒）は 0 件
- `decide` が重すぎて、結果なし（`--no-results`）の書き出しだけを Lean に通したものが 3 件（`specs/arrow_mults.uso`（既存の差分テストの `TOO_HEAVY` と同じ）、乱択の構造 2 件（種 230025・230295）。Lean の計算量の上限 `maxHeartbeats` に当たる。Lean の受理 1495 件に含む。この 3 件の反例・例は `decide` で確かめていない）

### 5.4 見つけたバグ

1 件（bugs.md の B8）。ランダムな構造の仕様（種 230261）の書き出しを Lean が `failed to synthesize instance of type class Decidable` で拒否した。
書き出しが付けていた `set_option synthInstance.maxSize 4096` が、量化子（`one`・`all` の入れ子）と列の操作（`delete`・`setAt`・`first`）を重ねた述語には小さすぎ、インスタンス探索が打ち切られていた
（8192 で通る。上限を 65536 に上げた）。回帰テストは `crates/uso800-lean/tests/seq_specs/decidable_deep_seq.uso`（`lean_difftest` が通す）。直したあとに全体を回し直し、上の表はその結果。

### 5.5 回し方

```sh
node scripts/campaign.mjs                              # 全部（ビルド込み。固定 842 件（重い題材を外した）+ 乱択 300 件 × 4。約 3 時間（Round 118 の見積り））
node scripts/campaign.mjs --list --corpus fixed        # 回す固定の仕様の一覧だけ（ビルドも実行もしない）。--include-slow で重い題材も入れる
node scripts/campaign.mjs --no-build --count 20        # 乱択を 20 件ずつに減らして試す
node scripts/campaign.mjs --no-build --only cert       # 手順を 1 つだけ（lean | cert | kernel | solver）
node scripts/campaign.mjs --no-build --corpus fixed    # 固定だけ（random-struct・random-temporal・random-fair・random-count も選べる）
node scripts/campaign.mjs --no-build --filter alloy_classics --resume   # 絞る・前回の結果を使い回す
```

`--include-slow`（重い題材も回す。5.2 章）・`--list`（回す固定の仕様の一覧を出して終わる）・`--seed S`（既定 230000）・`--jobs J`（既定 2。マシンを使いすぎないため）・`--report FILE`（既定 `target/campaign/report.json`）・`--kernel-max-clauses`（既定 1500）・`--kernel-max-steps`（既定 400）・`--kernel-jobs`（既定 2）・`--timeout`（求解 1 回あたり。既定 240 秒）・`--lean-timeout`（既定 600 秒）・`--keep DIR`（作った仕様の置き場）・`--resume`（前回の結果を使い回す）。
同じ種なら、仕様も手順も同じ。1 件でも失敗があれば終了コード 1、実行そのものの失敗（ビルド・実行ファイルがない・知らない引数）は 2。レポートには、題材ごとの件数と、失敗した仕様（`failures[]`）、除外した仕様（`skips[]`）が入る。
ビルドには C++ コンパイラと、Lean（`~/.elan/bin`）が要る。CI には入れていない（利用枠のため。手元で回す）。

### 5.6 限界と、やっていないこと

- **証明書は UNSAT の「全制約を課した 1 回の求解」だけ**（certificate.md 8 章）。`--next`（解を数え尽くす求解）・`test`・`example`・`--unbounded` の帰納・活性の論法は回していない。SAT 側（反例・例）は評価器の検算と Lean の `decide`（最初の 1 つの解だけ）で、証明書はない
- **仕様から回路への翻訳の正しさは、証明書の外**（certificate.md 8 章の「信じていること」のまま）。ここでの確かめは、翻訳の結果（CNF）が回路と一致し、その CNF が充足不能なこと、反例・例を Lean の意味で検算したこと。Lean 側の意味の書き出し（`Uso800.Rel` など）と uso800 の評価器の食い違いは、反例・例の `decide` で間接的に確かめるだけ
- **カーネルの検査は小さい CNF だけ**（節 1500 まで・LRAT 400 行まで。UNSAT 2394 コマンドのうち 1712）。大きいものは `native` の検査（上の `cert`）だけで、Lean のコンパイラを信じている。上限を上げる（既定は 3000・800）と、メモリを 7 GB ほど使うものがあり、並行して重い処理がある環境では回していない
- `decide` が重い 3 件は、反例・例の検算なし。Lean の `decide` は、有界の小さな宇宙（原子の数が少ない仕様）にしか使えない
- 乱択の仕様は小さい範囲（スコープ 1〜3・整数 4 bits 前後）。生成器が作らない構文（モジュール・`open`・`enum` の入れ子・`example`・`test`・`expect` など）は、固定の題材に頼る。種を変えれば別の仕様が出るが、いまの結果は種 230000 の範囲だけ
- BatSat と CaDiCaL の比較は、状態と最短の長さ。反例そのもの（どの原子か）は比べない（別の解でよい）。証明書の求解は CaDiCaL だけで、BatSat の UNSAT の証明は出せない（BatSat と CaDiCaL が同じ「UNSAT」と答えたことと、CaDiCaL の証明が検査器を通ることを確かめている）
- 書き出しの拒否（E06xx）は 1 件も出ず、「飛ばす」側の経路は、この総点検では通っていない（`lean_difftest` と単体テストにある）
- Alloy 本体との突き合わせは、この章の外（6 章）

## 6. Alloy 6.2.0 本体との突き合わせ（Round 23）

uso800 と Alloy 6.2.0 本体に同じ仕様を解かせ、コマンドごとの答え（SAT・UNSAT）と解の数を比べる。道具は既存の `scripts/alloy-diff.mjs`（Round 11 から。jar は Maven Central から取得して sha1 を確かめる）。
Round 23 では、件数を大きくし、比べる題材を広げ、書き出しの穴と生成器の届かない所を埋めた。すべて手元（この環境）で回した（CI は使っていない）。
Alloy の意味と食い違ったときは、uso800 の評価器・LRAT の証明書・Lean（5 章）のどれとも独立な「別の実装」との食い違いなので、uso800 の読み違いか、意味の違いかのどちらかになる。

### 6.1 結果

（Round 23 の記録。「既存の題材（8 か所）」は当時の数で、いまは列・活性・モジュール・操作の発生・部分インスタンス・最小の反例の題材なども含めて約 22 か所を読む。`scripts/alloy-diff.mjs` の `listExisting`。）

| 回したもの | 種 | 仕様 | コマンド | 一致 | 食い違い | 既知 | 比べられず |
|---|---|---|---|---|---|---|---|
| 既存の題材（8 か所）と、乱択の構造・時相・公平性つき時相 各 1000 件 | 23 | 3200 | 12805 | 12735 | 0 | 9 | 61 |
| 解の数（両方で対称性の除去を切り、`--next` と `next()` の数を比べる） | 23 | 500 | 1261 | 1255 | 0 | 0 | 6 |
| 広げた題材（列・活性・性質の関係・帰納法・無界・モジュール・自己検査・Lean の題材） | – | 107 | 661 | 541 | 0 | 16 | 104 |
| 入れ子の矢印の両方に多重度を書く生成器（6.3）で、乱択の構造 | 2300・2310 | 1200 | 4796 | 4796 | 0 | 0 | 0 |
| 同じ生成器の時相・公平性つき時相・解の数 | 2310 | 1200 | 4193 | 4193 | 0 | 0 | 0 |

- 一致したコマンドの内訳は、最初の行で SAT 8171・UNSAT 4564
- 「既知」は `scripts/alloy-diff-known.json` に理由つきで書いた、意味の違い（6.4）。「比べられず」は、Alloy に同じ機能がないもの（`check deadlock`・`check inductive`・`unbounded steps` など）、
  型エラーを確かめる題材（モジュールの誤りなど）、Alloy の時間切れ（`selfcheck/` の 17 個）、Alloy が解けないもの（`Translation capacity exceeded` など）、数え切れないもの（解の数が上限を超える）
- 時間（一致した 12735 コマンドの合計）: uso800 48 秒・Alloy 378 秒

### 6.2 書き出しの穴（uso800 のバグではない）

- **2 項以上の関数の戻り値**: 書き出しが `fun f: A -> B (one) { … }` のように多重度 `one` を付け、Alloy が拒んでいた（26 コマンドが「Alloy が解けない」で比べられなかった）。
  uso800 は関数の戻り値の多重度を課さないので、2 項以上は `set` で書き出す（`crates/uso800-core/examples/alloy_export.rs`）。直したあと 26 コマンドすべてが一致
- **比べる題材の漏れ**: 列・活性・性質の関係・帰納法・無界の検査・モジュール・`selfcheck/`・`crates/uso800-lean/tests/` の題材が一覧になかった。足した
  （モジュールは 1 件が 1 ディレクトリなので `*/main.uso` を読む）

### 6.3 生成器の届かない所

入れ子の矢印（`A m -> (B m -> m E)`）で、外側と内側の両方に多重度を書く形を、乱択の生成器が作っていなかった。作るようにしたところ、1 件の食い違い（種 2310 の 116 番目）が出た。
小さくして 225 通り（外側の左右・内側の左右に、無し・`one`・`lone`・`some`。`4 × 4 × 4 × 4 = 256` のうち、内側が両方とも無しの形を除く）を 1 つずつ Alloy と比べると、
**外側の左に多重度があり、外側の右が無しか `some` で、内側に `one`・`some` があるとき（72 通り）だけ、Alloy 6.2.0 は外側の左の多重度を課さない**。
uso800 はどの形でも両方を課す（Alloy の本の意味のとおり）。生成器はこの 72 通りだけ避け、ほかの両方に多重度のある形は作る。
固定の回帰題材は `crates/uso800-core/tests/alloy_trace/S07_nested_outer.uso`（Alloy と違うコマンドは既知）。grammar.md の 11 章と decisions.md の Round 11 にも書いた。

### 6.4 意味の違い（既知）

Round 11・16 で決めた設計判断の違いに加え、Round 23 で 2 つ見つけた（Round 24 で、どちらも uso800 の意味のままと決めた）。Round 25 で、もう 1 つ見つけた（述語の引数を読む時刻。Round 26 で uso800 の意味のままと決めた）。

| 違い | uso800 | Alloy 6.2.0 | 題材 |
|---|---|---|---|
| 入れ子の矢印の多重度（6.3） | 両方を課す | 72 通りで外側の左を課さない | `alloy_trace/S07_nested_outer`（3 コマンド） |
| 述語の引数の `disj` | 呼び出しで、引数が互いに異なることを課す（引数の多重度 `one` などは、どちらも課さない） | 課さない | `crates/uso800-lean/tests/temporal_specs/past_pred_args`・`crates/uso800-core/tests/alloy_trace/P02_param_disj`（各 1 コマンド） |
| 述語の引数を読む時刻（Round 25。Round 26 で uso800 の意味のまま） | 呼び出した時刻の値で束ねる（値渡し） | 引数の式を本体に置き換え、本体の時相の演算子の中では別の時刻で読み直す | `crates/uso800-lean/tests/temporal_specs/past_pred_var_args`・`past_pred_var_int_args`（2 コマンド。Round 25 で Lean に書き出せるようにした題材で、初めて比べられた） |
| 整数の桁あふれ（Round 11 の決定）・`sum` の桁あふれ・0 での除算 | reject（桁あふれした原子は偽）。`sum` は正確な合計が収まるかを見る。0 での除算は未定義 | 巻き戻った値のまま評価する場面がある。`sum` は途中の部分和も見る。0 での除算にも値がある | `crates/uso800-lean/tests/int_specs`（8 コマンド）と `crates/uso800-core/tests` の `int_specs`・`alloy_trace/L04_multi`（7 コマンド） |
| `univ` の整数・文字列の原子（Round 11・16 の決定） | 名指ししたときだけ宇宙に入る・文字列はコマンドごと | 常に入る | Lean の `int_specs`・`string_specs` の 7 コマンド |

既知の違いは、`scripts/alloy-diff-known.json` に合計 29 コマンド（上の表の合計。理由つき）。

ほかに、Alloy 6.2.0 で確かめた文書の記述: `+` の中の矢印の多重度は、Alloy では構文の誤り（grammar.md の 13.3）。`open` の相対パスは、根の仕様のフォルダから解決される（15 章）。

### 6.5 回し方

```sh
# 比べる題材（suite）: existing（既定）・random・temporal・fair・inst・inst-temporal・counts・all。--count の既定は 100、--seed の既定は 1、--timeout の既定は 120 秒
node scripts/alloy-diff.mjs existing random temporal fair --count 1000 --seed 23 --profile release   # 6.1 の最初の行（約 4 分）
node scripts/alloy-diff.mjs counts --count 500 --seed 23 --profile release --no-build                # 解の数
node scripts/alloy-diff.mjs existing --filter tests/modules --no-build                               # 題材を絞る
```

`sh scripts/check-all.sh` も、小さな件数（種 1。`existing random temporal fair` は `ALLOY_COUNT`（既定 60）、`counts` は 40）で同じものを回す（`QUICK=1` では省く）。終了コードは 0 = 食い違いなし（既知を除く）、1 = 食い違いあり、2 = 実行の失敗。`inst`・`inst-temporal`（Round 26。部分インスタンスの題材）は 6.1 の記録にない。Java 17 以上と `javac` が要る。

### 6.6 限界と、やっていないこと

- 比べるのは答え（SAT・UNSAT）と解の数で、反例そのものは比べない（別の解でよい）。uso800 の反例は評価器と Lean（5 章）で別に確かめる
- Alloy に同じ機能がないもの（`check deadlock`・`check inductive`・`unbounded steps`・`test`・`example`）と、Alloy では高階の量化になる形（`one` 以外の操作の引数）は比べられない
- 意味の違いに当たる形は、生成器が作らない（整数を使う仕様の `univ`・`iden`・`*`、abstract な親の下の子の数、範囲外の添字の列の操作、上の 72 通り）。その形は既知の題材だけで見ている
- 乱択の範囲は小さい（スコープ 1〜3・整数 4 bits 前後）。種を変えれば別の仕様が出るが、いまの結果は上の種の範囲だけ

## 7. Forge・Electrum・Quint の機能を uso800 が持っているか（2026-12-01）

uso800 が参考にした 3 つの道具（[Round 18 の調査](../research/15-round18-summary.md)）の機能を一覧にし、uso800 での状態を付けた主張に、証拠か理由がそろっているかを、uso800 自身で確かめる。Round 18 の比較表は、その後の Round 19〜26 で作ったものを反映していないので、いまの実装で付け直した。

### 7.1 作り

| もの | 置き場 | 中身 |
|---|---|---|
| 機能の一覧 | `selfcheck/features/{forge,electrum,quint}.json` | 機能ごとに ID（`FG-`・`EL-`・`QN-`）・出どころ・状態・uso800 での書き方・証拠・既存のテスト・足りない所・決めた所 |
| 証拠の仕様 | `selfcheck/features/{forge,electrum,quint}/` | その機能を使い、決まった意味どおりに動くことを確かめる `.uso`（`test expect`・関係のテスト・`check`・`simulate`・`trace --itf` など）。どれも、成り立つ側と成り立たない側の両方を持つ（空振りしない） |
| 規則 | `selfcheck/features/coverage.uso`（要件は `coverage.requirements.md`） | 「ある」には通った証拠、「一部」には通った証拠と足りない所、「足さない」には決めた所、「ない」には足りない所が要る。規則は `invariant` にせず `assert` にする（主張の誤りが「一覧が作れない」になって、`check` が空振りで通るのを防ぐ） |
| 突き合わせ | `scripts/feature-coverage.mjs` | 証拠を実際に動かし、一覧と結果を `coverage-data.uso`（生成。`open coverage`）に書き出して `check` する。規則のテストと `req check` も回す |

状態は 4 つ。書き方が違っても同じことができれば「ある」とする。「足さない」は、`docs/decisions.md` か調査のまとめの 4 節に載っているものだけにする（調査の個別の文書が勧めているだけのものは「ない」）。Round 18 の「足さないもの」は、2026-12-01 にユーザーが [決定] にした。

### 7.2 結果

| 道具 | 機能 | ある | 一部 | 足さない | ない |
|---|---|---|---|---|---|
| Forge | 36 | 21 | 7 | 3 | 5 |
| Electrum（Alloy 6 の時相を含む） | 36 | 24 | 3 | 5 | 4 |
| Quint | 44 | 23 | 13 | 2 | 6 |
| 計 | 116 | 68 | 23 | 10 | 15 |

- 証拠 206 個を動かし、206 個が決まった終了コードと出力で終わった。`coverage-data.uso` の `check`（`ClaimsBacked`・`EveryToolListed`・`NoOrphanWitness`）は反例なし、`run Consistent` は sat。規則のテスト 14 件は合格、要件ファイルはエラー 0・注意 0
- 空振りしないことの確認: FG-07（ない）をわざと「ある」にすると、`ClaimsBacked` の反例が「f = FG07」と名指しした
- 「一部」の多くは、uso800 が有界の関係論理であることから来る（Quint の無限の整数・値としてのマップ・レコード・和型、Quint の手順の構文 `.then`・`.fail()`、時相の式の中の `enabled`）。ほかは、`inst` の制限（`var` は状態 0 だけ）、`is linear` の構文、ソルバーと対称性の設定、Electrum の状態ごとの対称性の除去と、時相の制約つきのシミュレーション
- 「ない」: `is forge_error`・`option test_keep`・目標に近い解（`target`）・図の配置の制約（CnD）・領域別の入力言語、`for M..N steps`・目標指向の探索・LSP・メタ（`static$`）、効果の検査・LSP と VS Code・Choreo・TLA+ への書き出し・`q::debug`・`--witnesses`（Quint 自身が非推奨）。作るかどうかは決めていない

### 7.3 見つけて直したこと（2026-12-01。ユーザーが「全部おすすめで」と決めた）

- Alloy の否定の比較 `x !in y`・`x not in y` を受け付けなかった（E0201）。比較の演算子の直前の `!`・`not` を否定の比較として読むようにした（grammar.md の 4 章。`!=` には付けない）。トレーサビリティの L02 に足し、`alloy_trace/L02_negated.uso` で `not (x in y)` と同じ答えになることを確かめる
- `uso800 dot` と `uso800 itf export|import` が `--plain` を受け付けなかった（終了コード 64）。受け付けて何もしないようにした（出力は DOT・JSON だけ）。FG-27 は `dot` の証拠を足して「ある」にした
- 述語・関数と同じ名前のフィールドがあっても何も出なかった（Forge v5.0.1 は警告）。警告 E0318 を足した。sig と同じ名前の述語に E0306 と E0308（再帰）が重ねて出ていたのを、E0306 だけにした。FG-33 は「ある」にした
- Round 18 の「足さないもの」（外部の検査器を呼ぶ・言語レベル・JavaScript の可視化スクリプト・外部の SAT ソルバー・Quint の値の世界）を [決定] にした

### 7.4 回し方

```sh
node scripts/feature-coverage.mjs target/debug/uso800   # 約 25 秒（debug）。scripts/selfcheck.sh からも呼ぶ
```

一覧を直したら、このスクリプトを回して `coverage-data.uso` を書き直し、コミットする。機能を足したら、証拠の仕様を足して状態を「ある」か「一部」にする。

### 7.5 限界

- 一覧は、調査（`docs/research/12〜14`）に載った機能から作った。3 つの道具のすべての機能を網羅したとは限らない。各道具の最新の版との突き合わせはしていない
- 証拠は「uso800 がその機能を、調べた意味どおりに動かす」ことを確かめる。元の道具と同じ入力で同じ答えになることまでは、Electrum（Alloy 6.2.0 との差分テスト。6 章）と Quint の ITF（`scripts/quint-itf-test.sh`）のほかは確かめていない
- 状態の判定（特に「一部」と「ある」の境）は人の判断を含む。規則が確かめるのは、判定に証拠か理由が付いていることまで
