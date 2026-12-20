# 11. 自己検査

uso800 は「仕様の嘘を見つける道具」です。では、uso800 自身が嘘をついていないことは、どうやって確かめているのでしょうか。この章は、uso800 が自分の答えを確かめる仕組みの全体を、検査ごとに説明します。順番は「何を見つけるか・どう回すか・見つけたもの・限界」です。

読み手は、uso800 を作る・直す開発者と、uso800 の答えをどこまで信じてよいか知りたい人です。各検査の草案は [`docs/spec/selfcheck.md`](../spec/selfcheck.md) にあり、ここはその要点を、実装と手元の出力で確かめ直してまとめたものです。

[仕様書の目次へ戻る](README.md)

## 11.1 全体の見取り図

uso800 は、仕様を論理式（[回路](glossary/05-internals.md#circuit)から [CNF](glossary/05-internals.md#cnf) まで）に直します。それを [SAT ソルバー](glossary/05-internals.md#sat-solver)に解かせて、答えを出します。この流れは[しくみの章](10-internals.md)にあります。

答えが間違う道は、1 本ではありません。

- SAT ソルバーが間違える道
- 仕様を回路に直す翻訳が間違える道
- 仕様を読み違える道
- そもそも落ちる道、止まらない道

検査は、道ごとに別の角度から当てます。

最初に、各検査が何を疑っているかを一覧にします。

| 検査 | 疑っていること | 回す所 | 目安の時間 |
|---|---|---|---|
| 検算（評価器） | SAT ソルバーが返したインスタンスが、本当に仕様を満たすか | `check`・`run` のたびに自動 | 常に |
| メタモルフィックテスト | 書き方を変えると答えが変わらないか | `cargo test`・release | 約 2 分 |
| ファジング | 壊れた入力で落ちない・止まるか | `cargo test`・`fuzz-local.sh` | 数十秒〜長時間 |
| 変異テストとカバレッジ | テストは穴だらけでないか | 手元の `cargo mutants`・`cargo llvm-cov` | 約 10 分〜 |
| uso800 で uso800 | uso800 の設計は、実装とずれていないか | `scripts/selfcheck.sh` | 数分 |
| 総点検 | 答えは、Lean・証明書という別の道でも通るか | `scripts/campaign.mjs` | 約 80 分 |
| Alloy との差分テスト | 独立した別の実装と答えが合うか | `scripts/alloy-diff.mjs` | 約 4 分〜 |

これらは、上から下へ「ふだんの手軽な検査」から「時間をかける総点検」へ並んでいます。ふだんの変更は上の数本で守り、答えに効く所（翻訳・評価器・書き出し）を変えたときだけ、下の重いものを回します。

```mermaid
flowchart TB
  spec["仕様（.uso）"]
  front["構文解析・型検査・スコープ確定"]
  tr["翻訳（Rel-IR → 回路 → CNF）"]
  sat["SAT ソルバー"]
  ev["評価器で検算"]
  ans["答え（反例・例・反例なし）"]
  spec --> front --> tr --> sat --> ev --> ans
  meta["メタモルフィック<br/>書き方を変えて比べる"] -.-> front
  fuzz["ファジング<br/>壊れた入力"] -.-> front
  camp["総点検<br/>Lean・証明書・CaDiCaL"] -.-> sat
  alloy["Alloy 本体との差分"] -.-> ans
  selfc["uso800 で uso800"] -.-> ans
```

この図の見方は、実線が通常の処理、点線が検査の当て先です。評価器だけは通常の処理の中に入っていて、答えを出す前に毎回働きます。

草案の用語集にも、各検査の「たとえ」つきの説明があります。迷ったら[自己検査の用語](glossary/09-selfcheck.md#selfcheck)を引いてください。

### 数字について

この章の数字（仕様の件数・コマンドの数・回した回数・時間）は、草案に記録された時点のものです。多くは Round 22・23（2026 年 11 月）の記録です。コードを変えれば件数も時間も変わります。数字は「その時点でこれだけ回って食い違いが 0 件だった」という記録として読んでください。いまの状態を知りたいときは、手元でコマンドを回し直します。

## 11.2 検算：評価器が毎回確かめる

検査の土台は、答えを出すたびに働く検算です。SAT ソルバーが反例や例を返すと、uso800 は[評価器](glossary/05-internals.md#evaluator)を使います。そのインスタンスが本当に仕様を満たすかを、翻訳とは別の手で計算し直すのです。

評価器は、翻訳器とは別に、意味を素直に（組の集合として）書いたものです。確かめるのは、sig の数・継承・フィールドの型と多重度（構造）、`invariant`、目標（表明や `run` の本体）です。

検算に失敗すると、結果は `internal_error`（診断 `E0900`、終了コード 70）になります。反例も例も出しません。ユーザーには「uso800 の間違いです」と分かる形で返すためです。

```mermaid
flowchart LR
  sat["SAT ソルバーが答えを返す"] --> dec["回路の値から<br/>インスタンスに読み戻す"]
  dec --> ev["評価器が構造・invariant・目標を確かめる"]
  ev -- "合う" --> show["反例・例として出す"]
  ev -- "合わない" --> ie["internal_error（E0900）"]
```

評価器の検算は、ほかの検査の「神託」（合否を判定する基準）にもなります。メタモルフィックテストは `internal_error` にならないことを確かめ、ファジングも同じです。総点検は、評価器とは別の Lean で同じ反例を計算し直します。

検算の限界は、次の 2 つです。

- 検算できるのは、見つかった反例や例が本物かどうかだけです。「反例なし」はインスタンスがないことなので、評価器では確かめられません。それは証明書の仕事です（11.7）
- 評価器と翻訳器（仕様を回路に直す部分）は、同じ構文解析・型検査・モジュールの展開を使っています。仕様を読み違えると、両方が同じように間違えて、検算では見つかりません。メタモルフィックテストと Alloy との差分テストは、この弱点を突くためのものです

評価器と検算の使い方は、[結果の章](05-results.md)と[しくみの章](10-internals.md)にもあります。

## 11.3 メタモルフィックテスト

### 何を見つけるか

答えが変わらないはずの書き換えを仕様に施して、本当に答えが変わらないかを見ます。正解を知らなくても、言い換えて答えが変われば、どこかが間違っています。

書き方を変えると、構文解析・名前の解決・宣言の順序・正規化で通る処理の枝が変わります。枝の片方にだけバグがあれば、書き換えの前後で答えが食い違います。ここでの正規化は、同じ意味の式を決まった形にそろえる処理です。詳しい用語は[メタモルフィックテスト](glossary/09-selfcheck.md#metamorphic)にあります。

たとえば、次の 2 つの表明は、`all` と `not some` の双対で、同じ意味のはずです。

`m1.uso` は、次の 3 行です。`m2.uso` は、2 行目を `assert NoSelfParent { not (some r: Role | r in r.parent) }` に替えたものです。

```uso
sig Role { parent: lone Role }
assert NoSelfParent { all r: Role | not (r in r.parent) }
check NoSelfParent for 3
```

どちらも `check NoSelfParent for 3` で、同じ反例が見つかります。実際に動かすと、違反の形は同じです。

```text
$ uso800 check m1.uso --plain
# check NoSelfParent
違反: NoSelfParent
  スコープ: Role 3（有界の検査）

  原子:
    Role  R0 R1 R2
  関係:
    parent  R0 -> R0, R1 -> R1, R2 -> R2

  r = R0 のとき NoSelfParent が成り立ちません
  （m1.uso:2  assert NoSelfParent { all r: Role | not (r in r.parent) }）
```

書き換えた側（`m2.uso`）でも、同じ原子・同じ関係の反例が返りました。違うのは、最後の説明の 1 行だけです（`NoSelfParent が成り立たないインスタンスです`）。終了コードはどちらも 1 で、結果の種類（`violation`）と反例は一致しています。

### 書き換えの種類

書き換えは 9 種類あります（`all` を含む）。どれも、構文木が持つ位置（`span`）をもとに、文字列を差し替えます。ほかの所（コメント・空白）はそのまま残ります。

| 名前 | 内容 |
|---|---|
| `rename` | 宣言した名前を、衝突しない新しい名前に付け替える |
| `reorder-fields-blocks` | フィールドの順や、ブロック内の式の順を入れ替える |
| `reorder-decls` | sig・述語・操作・表明などの宣言の順を入れ替える |
| `regroup` | 制約の分け方を変える（`invariant { A B }` と 2 つの `invariant`、など） |
| `equiv` | 同値な言い換え（二重否定・ド・モルガン・`implies` の展開・量化子の双対・時相演算子の双対・`#` による言い換えなど） |
| `enum-to-sigs` | `enum E { A, B }` を `abstract sig E {}` と `one sig A extends E {}` … に直す |
| `inline-preds` | 述語の呼び出し `p[a, b]` を、本体の写し（引数は `let` で束ねる）に置き換える |
| `noop` | 何もしない追加（使われない述語・表明、`invariant { no none }`） |
| `all` | `equiv`・`regroup`・`reorder-*`・`rename`・`noop` を続けて施す |

名前の付け替えの対象は、sig・フィールド・述語・操作・表明・enum の値・量化子の変数などです。`equiv` の言い換えには、二重否定・ド・モルガン・`implies` の展開・量化子の双対・時相演算子の双対などが入っています。

### 比べる関係

書き換えの前後で、次の 6 つを比べます。

1. 結果の一致を見ます。次の 3 点を確かめます
   - コマンドごとの結果の種類（`ok`・`violation`・`sat`・`unsat`・`deadlock` など）が同じ
   - テストの合否が同じ
   - `internal_error` にならない
2. インスタンスの数を見ます。対称性の除去を切って数えた数が、インスタンスを変えないすべての書き換えで同じことです（小さなスコープだけで、300 に達したら比べません）
3. 矛盾の原因（unsat core）を見ます。名前の付け替え（`rename`）のときだけ、原因の区分 `must`・`may`・`minimal`（[矛盾の原因](glossary/03-checking.md#core)の分け方）も同じはずです。並べ替えを伴う書き換えは、まとまりの番号が変わるので比べません
4. スコープの単調性を見ます。反例・例があるとき、`for n` の数や `steps` を 1 増やしても、反例・例は残るはずです。`exactly` と `bits` は増やしません。`check deadlock`・`check inductive` と、`open` のある仕様は除きます
5. エンジンの切り替えを見ます。対称性の除去と、`util/ordering` の順序の固定を、入れても切っても、答えは同じはずです
6. 道具の感度を見ます。意味を変える書き換え（量化子の `all` を `some` に変える）は、食い違いとして見つかるはずです

6 つめは、検査の道具自身の確認です。何も見つけられない検査は、道具が壊れていても「バグなし」に見えるからです。このテストは `harness_detects_meaning_changes` が毎回確かめます。

### どう回すか

```sh
cargo test --release -p uso800-core --test metamorphic -- --nocapture
```

- 件数は、環境変数 `USO800_META_COUNT`（生成器 1 種類あたり、release の既定は 25、debug の既定は 6）で変えられます
- 題材は、同梱の仕様（`crates/uso800-core/tests/` と `examples/`）と、`scripts/alloy-gen.mjs` の生成器が作るランダムな仕様（構造・時相・インスタンスの数）です
- 種は固定なので、毎回同じ仕様ができます。`node` がなければ、生成した仕様は使いません（`USO800_META_REQUIRE_NODE` を設定すると、代わりに失敗します）
- テスト関数は 5 つです（`rewrites_preserve_answers`・`solution_counts_preserved`・`widening_scopes_keeps_counterexamples`・`engine_switches_keep_answers`・`harness_detects_meaning_changes`）。上の 1〜6 のうち、1 と 3 が最初の関数、2・4・5・6 が順に残りの 4 つです

| 回し方 | 件数（Round 22 の記録。題材が増えたので、いまの件数とは違います） | 時間 |
|---|---|---|
| release の既定（`check-all.sh` が回す） | 仕様 265 件・コマンド約 1200 個・書き換え 9 種類 × 2 回 | 約 2 分 |
| debug（`cargo test --workspace`） | 同梱の仕様を 8 件に 1 件に間引く（`USO800_META_FULL=1` で全部）。生成する仕様も 6 件ずつ | 約 1 分 |
| 探索用（`USO800_META_COUNT=300`） | 仕様 815 件・コマンド 3400 個・インスタンスの数の比較 5100 回 | 約 9 分 |

### 見つけたもの

Round 22 の時点では、このテストで見つかった uso800 のバグは 0 件でした。探索用の大きな回し方でも、食い違いは 0 件でした。優先順位の読み・名前の解決・宣言の順序・`enum` と `abstract sig` の同一視・時相演算子の双対・スコープの単調性・対称性の除去は、いずれも答えが一致しました。

見つかったのは、道具の側の誤りが 1 件です。

`some Int` を `#(Int) > 0` に書き換えると、3 ビットでは `#` が桁あふれします。整数を 3 ビットで表すと、数え上げの `#` が表せる最大値を超えて、結果が変わるためです（[整数の幅](glossary/03-checking.md#bits)）。そこで、整数・`univ`・`iden` を含む式には `#` の書き換えをしないことにしました。意味が変わる書き換えを、書き換えの側が作っていた例です。

### 限界

- 書き換えは文字列の差し替えで、型を知りません。型が合わなくなった書き換えは、型検査で弾かれて「比べない」扱いになります
- [無界の検査](glossary/03-checking.md#k-induction)（`unbounded steps`）は、決まった形にだけ対応しています。書き換えで形が変わって `unsupported` になったものは、比べません
- 構文解析そのものの一貫した誤り（優先順位を一貫して間違える、など）は、括弧で包んだ書き換えとの食い違いとして見えるときだけ見つかります

詳しくは [selfcheck.md の 1 章](../spec/selfcheck.md#1-メタモルフィックテスト)にあります。

## 11.4 ファジング

### 何を見つけるか

でたらめな入力や、わざと壊した入力を流して、「落ちない・`internal_error` にならない・止まる」ことを確かめます。確かめるのは、答えの正しさではなく、頑丈さです。用語は[ファジング](glossary/09-selfcheck.md#fuzzing)にあります。

壊れた入力は、落ちずに診断（エラーの番号と位置）を返すのが正しい動きです。

`chain.uso` は、次の 3 行です。2 行目の `A + A + … + A` は、`A` が 1500 個つながっています（ここでは `…` で略しています）。

```uso
sig A {}
pred p { some A + A + A + … + A }
run p for 3
```

これを読ませると、次のとおりです。出力のあとに、ソースの 2 行目が続きますが、長いので略します。

```text
$ uso800 check chain.uso --plain
エラー: 1 件
chain.uso:2:3941: error[E0201]: 式の鎖が長すぎます（演算子をつなげすぎです。括弧で分けるか、述語に分けてください）
……
```

2:3941 は、2 行目の 3941 桁目を指します。終了コードは 2 です。鎖の長さの上限は 1000 で、超えると構文の誤り（E0201）で断ります。この上限は、ファジングが見つけたバグ B2 の直しです（11.10）。

### 5 つの神託

ここでの神託は、入力ごとに守るべき確かめる項目（合否を判定する基準）です。

| 神託 | 内容 |
|---|---|
| 落ちない | panic しない。スタックオーバーフローやメモリ不足で落ちない |
| `internal_error` にならない | `E0900`・終了コード 70 にならない |
| 止まる | 決まった時間で終わる。重い入力は `resource_limit`（E0901）か `timeout` で止まる |
| 診断の位置 | 診断の `span` がソースの長さの内側にあり、文字の境界に合う |
| 決定的 | 同じ入力に同じ出力（実行時間を除く） |

### 入力の作り方

種は、リポジトリの中の約 460 本の `.uso` と、ログの JSON（`examples/conformance/*.json`）です。`.uso` は `examples/` と `crates/` の下から、12 KB までのものを集めます。名前が `hard_` で始まる `.uso` は、わざと難しくした題材なので、種から外します。実際のソフトウェアの検査で見つけた「遅い」不足の再現（名前が `-slow.uso` で終わるもの。（非公開の事例） と、遅い設計の検査）も、同じく外します（Round 65・75）。cargo-fuzz の種を集める `scripts/fuzz-local.sh` も、同じ除外です。上限なしで解くと決着しないのが正しく、見張りが「止まらない」と誤って報告するためです。乱数は SplitMix64 で、種（`USO800_FUZZ_SEED`）が同じなら、入力の並びも同じです。

入力の壊し方は、3 つに分かれます。

- 文法を知った変異です。トークン単位の削除・複製・入れ替えや、端の数値（0・負・2 の 31 乗・巨大）を使います。別の種の断片の挿入・深い入れ子・スコープの端（`for 0`・`100000 steps`）・`open` のパス（`..`・循環）も試します
- バイト列の変異です。1 バイトの置き換え・ビット反転・切り詰め・不正な UTF-8 を使います
- JSON の変異です。構造を保ったまま、ノードを端の値や深い入れ子に置き換えます。ログ・ITF・写像・MCP の引数に使います

### 入口ごとの構成

入口ごとにテストがあり、既定の回数は `cargo test --workspace` に数十秒を足す程度に収めてあります。

| 入口 | テスト | 回数（既定） |
|---|---|---|
| 構文解析・型検査・求解・`test` | `crates/uso800-fuzz/tests/fuzz_spec.rs` | 300 ＋ 極端な形 |
| ログ・部分ログ・ITF・写像（`uso800 trace` の入口） | `fuzz_log.rs` | 300 |
| `cargo-fuzz` の標的の本体 | `fuzz_targets.rs` | 種すべて |
| MCP のツール 13 種 | `uso800-mcp/tests/fuzz_mcp.rs` | 150 |
| ブラウザの入口（WASM） | `uso800-wasm` の `fuzz_browser_entry_points` | 60 |
| CLI のプロセス | `uso800-cli/tests/fuzz_cli.rs` | 60 ＋ 引数だけ 100 |
| 要件ファイル（`uso800 req check` の読み取り） | `uso800-fuzz/tests/fuzz_req.rs` | 変異 4000・書き換え 2000・構造からの往復 4000 ＋ 極端な形 |
| MCP の `req_check`（コアの結果との一致） | `uso800-mcp/tests/fuzz_req.rs` | 1500 |
| `uso800 req check` のプロセス | `uso800-cli/tests/fuzz_req.rs` | 150（1 件で 5 回起動）＋ ファイルの場面 |
| `uso800 hook`（並べて動かす・壊れた `issues.json`・変なパス） | `uso800-cli/tests/hook_cmd.rs` | 場面 9 件 ＋ ランダムな編集の列 60 |

極端な形（`extreme_shapes_do_not_break_uso800`）は、100・800・20000 個の鎖や入れ子（27 種）、スコープの端 21 種などです。

神託の「止まる」を確かめるため、ファザーは SAT ソルバーを、探索の量に上限のあるもの（`budget.rs`）に差し替えます。この上限は、BatSat の `stop` の呼び出しを数えるものです。時間で止めると、機械の速さで結果が変わります。量で止めれば、同じ入力に同じ結果になります。本体に時間切れ（`--timeout`）ができたあとも、決定性のために、この差し替えは残しています。`--timeout` は 11.10 の O1 にあります。

### どう回すか

短く回すのは、テストの既定です。

```sh
cargo test -p uso800-fuzz
```

長く回すときは、release で入力の数と種を選びます。

```sh
USO800_FUZZ_ITERS=40000 USO800_FUZZ_SEED=21 cargo test -p uso800-fuzz --release --test fuzz_spec mutated -- --nocapture
USO800_FUZZ_ITERS=20000 USO800_FUZZ_SEED=3  cargo test -p uso800-fuzz --release --test fuzz_log -- --nocapture
USO800_FUZZ_ITERS=5000  cargo test -p uso800-mcp  --release --test fuzz_mcp -- --nocapture
USO800_FUZZ_ITERS=3000  cargo test -p uso800-cli  --release --test fuzz_cli -- --nocapture
```

環境変数は次のとおりです。

| 環境変数 | 意味 |
|---|---|
| `USO800_FUZZ_ITERS` | 入力の数 |
| `USO800_FUZZ_SEED` | 乱数の種 |
| `USO800_FUZZ_TIMEOUT` | 見張りの秒数（既定 120。超えたら入力を書いて中断） |
| `USO800_FUZZ_CLI_TIMEOUT` | CLI の 1 回の秒数（既定 60） |
| `USO800_FUZZ_SAT_BUDGET` | 1 回の求解で許す探索の量（既定 5000） |
| `USO800_FUZZ_OUT` | 見つかった入力を書く先（既定 `target/fuzz-findings`） |
| `USO800_FUZZ_TRACE` | 設定すると、極端な形のケース名を 1 件ずつ出す |

問題が見つかると、入力を `target/fuzz-findings/` に書いて、テストを失敗させます。

さらに長く、カバレッジに導かれて回したいときは、`cargo-fuzz`（libFuzzer、nightly）の標的を使います。

```sh
sh scripts/fuzz-local.sh            # 5 つの標的を、標的ごとに 300 秒
sh scripts/fuzz-local.sh 600 spec   # 標的と秒数を選ぶ
```

標的は `spec`・`log`・`itf`・`spec_and_log`・`req` の 5 つで、並べて同時に回ります。`req` は要件ファイル（`X.requirements.md`）の読み取りです。

準備として、次の 2 つを入れます。

```sh
rustup toolchain install nightly --profile minimal
cargo install cargo-fuzz --locked
```

cargo-fuzz に渡す設定は、次のとおりです。libFuzzer が使います。

- 種は、`.uso` とログの JSON です
- 辞書は、`fuzz/uso.dict` です
- 1 回の入力の上限は、`-timeout=30`（秒）・`-rss_limit_mb=4096`（メモリ）・`-max_len=20000`（バイト数）です

落ちた入力は `fuzz/artifacts/<標的>/` に、ログは `target/fuzz-local/<標的>.log` に残ります。終了コードは、どれも落ちなければ 0、落ちた標的があれば 1、ビルドの失敗は 2 です。

構文解析やログの読み込みを変えたときは、このスクリプトも回します。

### 見つけたもの

回帰の入力は `crates/uso800-fuzz/tests/fuzz_regressions/` に入っていて、毎回通します。ファジングが見つけたバグは、台帳の B2〜B7 の 6 件です。

- 長い鎖でスタックオーバーフローしました（B2）。鎖の長さに上限 1000 を課しました
- `always` を 26 段入れ子にすると 30 秒以上かかりました（B3）。評価器の時相演算子の値をキャッシュしました
- 200 個の原子の推移閉包で、1 分以上かかりメモリも尽きました（B4）。作る前に大きさを見積もって断ります
- ITF の `{"tag":"Some"}` で panic した（B5）
- 使い方の誤りが `internal_error` になっていました（B6・B7）。`unsupported`（E0390）で返します

B4 の例は、直したあとの動きとして次のとおりです。`closure.uso` は、次の 2 行です。200 個の原子の推移閉包は、時間をかけず、大きさの上限で断ります。終了コードは 3 です。

```uso
sig N { nxt: lone N }
check { *nxt = ^nxt + iden } for exactly 200 N
```

```text
$ uso800 check closure.uso --plain
# check
上限超過:
  [E0901] 回路が大きすぎます（推移閉包で、ノード数が上限 4000000 を超えそうです）。スコープを小さくしてください
```

### 回した量

Round 22・23 の記録では、`.uso` の入力が約 10 万（求解したコマンドは約 3 万）、ログ類が約 8 万でした。MCP が約 4 万、ブラウザの入口が 1500、CLI が約 3000 回の起動です。`cargo-fuzz` は、4 標的を 600 秒ずつ回して約 101 万回で、落ちた入力はありませんでした。バグを見つけて直したあとは、それぞれ問題なしです。要件ファイルと hook のファジングは、2026-11-30 に足しました。見つけたバグは、先頭の BOM・並べて動く hook の上書き・hook の読み込みの上限の 3 件です（B15〜B17）。要件ファイルの読み取りは 20 万件、MCP との一致は 4 万件、CLI は 6000 件（3 万回の起動）を回しました。hook のランダムな編集の列は 1500 手、`cargo-fuzz` の `req` は 600 秒で約 31 万回です。どれも、落ちた入力はありませんでした。

### 限界

- 確かめるのは「落ちない・止まる」などで、答えの正しさではありません
- ファザーは SAT ソルバーを、量に上限のあるものに差し替えています。本番のソルバーで止まらない入力は、ここでは見えません（Round 24 で本体に `--timeout` ができた理由です。11.10 の O1）

詳しくは [selfcheck.md の 2 章](../spec/selfcheck.md#2-ファジング)にあります。

## 11.5 変異テストとカバレッジ

### 何を見つけるか

「テストが通る」ことと「テストがバグを見つける」ことは別です。この 2 つの検査は、バグそのものではなく、テストの穴を見つけます。用語は[変異テスト](glossary/09-selfcheck.md#mutation)と[カバレッジ](glossary/09-selfcheck.md#coverage)にあります。

- 変異テストは、ソースに小さな変更（`>` を `>=` にする、`!` を消す、など）を 1 つ入れて、テストが失敗するかを見ます。失敗すれば「殺した」、通れば「生き残り」です。生き残りは、テストの穴か、変えてもプログラムの動きが変わらない変異（等価な変異）です
- カバレッジは、テストが実行した行を測ります。1 度も通らない行は、そこにバグがあっても誰も気づけません

```mermaid
flowchart LR
  code["ソースコード"] --> mutant["少しだけ壊す"]
  mutant --> test["テストを実行"]
  test -- "失敗" --> killed["殺した<br/>テストは気づく"]
  test -- "通った" --> survived["生き残り<br/>穴か、等価な変異"]
```

### どう回すか

手元で回すのが基本です。道具を入れます。

```sh
cargo install --locked cargo-mutants cargo-llvm-cov
rustup component add llvm-tools-preview
```

カバレッジは約 10 分です。

```sh
cargo llvm-cov -p uso800-core -p uso800-syntax -p uso800-sat --json --summary-only --output-path target/cov.json
cargo llvm-cov report --lcov --output-path target/cov.lcov
```

変異テストは、意味の中心の小さなファイルから回します。

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo mutants -p uso800-core -j 2 --timeout 120 --minimum-test-timeout 60 \
  -f crates/uso800-core/src/circuit.rs -f crates/uso800-core/src/cnf.rs -f crates/uso800-core/src/symmetry.rs \
  --output target/mut -- --test circuit --test cnf --test matrix --test bitvec --test symmetry --test differential
```

テストを絞る（`-- --test …`）のは速さのためです。絞ったテストが見逃しても、絞らなかったテストが殺すことがあります。生き残りは、広いテストの組で回し直して確かめます。

変異を分けて回すときは `--shard k/n` を使い、`k` は 0 始まりです。CI の `quality.yml` もありますが、手動でだけ起動します（11.9）。

分岐のカバレッジは、stable の `cargo llvm-cov` では測れないので、行・関数・region（分岐を含む小さな区間）だけを見ています。

### 見つけたもの（Round 22）

カバレッジは、全体で 88.95% から 90.71% に上がりました（未到達の行は 2630 から 2215）。主なファイルは次のとおりです。

| ファイル | 前 | 後 |
|---|---|---|
| `uso800-core/src/eval.rs`（評価器） | 89.2% | 93.7% |
| `uso800-core/src/typeck/expr.rs`（型検査） | 84.2% | 94.7% |
| `uso800-sat/src/cnf.rs` | 67.1% | 98.5% |

通っていなかった所のうち、意味に関わるもの（整数が桁あふれして「未定義」になる経路、型検査の診断、ログの読み取りの診断など）に、テストを足しました。残した未到達は、意図したものです。証明書の書き出しは別の feature のテストが通し、型検査が先に弾く「保険」の枝は到達しません。

変異テストは、意味の中心のファイルで測りました。

| 対象 | 変異 | 殺した | タイムアウト | 生き残り | 実行不能 |
|---|---|---|---|---|---|
| `circuit.rs`・`cnf.rs`・`symmetry.rs`（絞ったテスト） | 208 | 132 | 13 | 31 | 32 |
| 上の生き残りを、広いテストで回し直し | 64 | 43 | 0 | 17 | 4 |
| `matrix.rs`・`bitvec.rs` の半分 | 149 | 109 | 10 | 1 | 29 |
| `matrix.rs`・`bitvec.rs` のもう半分 | 148 | 105 | 1 | 5 | 37 |
| `eval.rs` の 1/12（標本） | 77 | 41 | 0 | 7 | 29 |

タイムアウトは、変異で無限に繰り返すようになったもので、見つけたものに数えます。実行不能は、コンパイルできない変異です。`--shard 0/2` の実行中にメモリ不足で子プロセスが kill されたので、その行の「殺した」は多めかもしれません。

生き残りは 1 つずつ見て、テストを足したものと、等価な変異に分けました。

- テストを足して殺した例です。`assert_guarded` のセレクタの向きは、絞ったテストでは反転させても気づかれませんでした。矛盾の原因の単位を決める所なので、直接のテストを足しました。同様に `node_lit`・`BoolMatrix::is_empty`・`check_width` などにテストを足し、計 8 件ほど埋めました
- 等価な変異の例です。ハッシュを全部同じ値にしても、遅くなるだけで表の中身は変わりません。[対称性の除去](glossary/03-checking.md#symmetry)には、別の変異もあります。どの並びを残しても答えの種類（SAT か UNSAT か）は変わらず、見つかるインスタンスだけが変わるものです

未決のものも、記録に残っています。順序の固定（対称性の除去の一部）の条件（12 件）は、`ordering_fix.rs` の結果を確かめるテストはありますが、条件そのものを直接測るテストはまだありません。`translate.rs` は回していません。

バグそのものは 0 件でした。見つけたのは、テストの穴です。

### 限界

- 測ったのは一部のファイルと `eval.rs` の標本だけで、全体ではありません
- カバレッジが高くても、答えが正しい証明にはなりません。そこで変異テストと組み合わせます

詳しくは [selfcheck.md の 3 章](../spec/selfcheck.md#3-変異テストとカバレッジround-22)にあります。

## 11.6 uso800 で uso800 を検査する

### 何を見つけるか

uso800 の設計を `.uso` の仕様に書き、uso800 自身で矛盾や反例を探します。さらに、その仕様から作ったケースや予想を、本物の実装（CLI）に当てて、仕様どおりに動くかを見ます。設計書と実装のずれが見つかります。

仕様は `selfcheck/` にあります。

| 仕様 | 書いたこと |
|---|---|
| `selfcheck/explore.uso` | 探索の操作（`fork`・`new init`・`new config`・`new trace`）の条件。入れ子・アンカーが返らない・繰り返しで重ならない・尽きたら漏れがない |
| `selfcheck/explore-lasso.uso` | 同じ操作の、戻り先つきのインスタンス 12 個の個数 |
| `selfcheck/partial-enabled.uso` | 部分ログからの「いま有効な操作」の判定（enabled・maybe・disabled）の定義と法則 |
| `selfcheck/all-exitcode.uso` | `--all` の終了コードは、各コマンドを単独で回した終了コードの最大値 |

`selfcheck/explore-target.uso` は、探索の操作を当てる側の仕様（長さ 3 のインスタンスが 12 個）で、`run` が 1 つだけあります。仕様どおり、ほかの仕様では、どの `check` もスコープの中で「反例なし」、`run` は sat です。`selfcheck/` のフォルダに移って回すと、次のようになります。

```text
$ uso800 check all-exitcode.uso --all --plain
……
集計: コマンド 5 個（check 4: 反例なし 4・反例あり 0・デッドロック 0 / run 1: sat 1・unsat 0）
$ uso800 test explore.uso --plain
……
テスト: 4 件中 4 件合格, 0 件不合格, 0 件スキップ
```

`uso800 test` の関係のテスト（`is sufficient for`・`is inconsistent with` など）も使っています。

### 仕様から作ったケースを実装に当てる

仕様の条件や個数から、予想を作り、別のプロセスの uso800 に当てて突き合わせます。

| スクリプト | 仕様 | 実装に当てるもの | 答え合わせ |
|---|---|---|---|
| `scripts/selfcheck-partial-test.mjs` | `partial-enabled.uso` | `uso800 enabled --log 部分ログ --step K`（SAT で埋める） | 未知の値の全部の埋め方を総当たりし、`uso800 trace`（評価器）で合うものだけ残して判定する |
| `scripts/selfcheck-explore-test.mjs` | `explore.uso`・`explore-lasso.uso` | `run --fork 0/1/2`・`--new trace/init/config` | 全インスタンスから、仕様の条件で「返るべき集合」を作って比べる |
| `scripts/selfcheck-all-test.mjs` | `all-exitcode.uso` | `check --all`・`run --all` | コマンドを 1 つずつ `--cmd N` で回した結果の数え上げ・最大の終了コードと一致 |

部分ログの検査では、`uso800 testgen` で作った accept のケース 24 件（既定）を使います。わざと一部を未知（`null`）にし、既知の値を壊して、矛盾や絞り込みを作ります。

未知の値の全部の埋め方（1 件あたり 16 または 256 通り）を総当たりして、SAT の答えと突き合わせます。3 種類（enabled・maybe・disabled）のどれかが 1 件も出ないと、検査は空振り（テストが何も確かめていない状態）として失敗します。

### どう回すか

```sh
USO800=target/debug/uso800 sh scripts/selfcheck.sh
```

このスクリプトは、まず `selfcheck/*.uso` の全コマンド（`check --all`）と関係のテスト（`uso800 test`）を回します。続けて、3 つの `selfcheck-*-test.mjs` を回します。部分ログの件数は `PARTIAL_COUNT`（既定 30）で変えられます。`check-all.sh` にも入っています。

わざと反例が出る対象は、`selfcheck/fixtures/` に置きます。`selfcheck/*.uso` には、反例なし・sat のものだけを置く決まりだからです。

```sh
node scripts/selfcheck-partial-test.mjs target/debug/uso800 --count 40 --seed 3   # 種・件数を変える
```

### 見つけたもの

実装のバグが 1 件（B1）、設計書の穴が 3 点、仕様側の誤りを uso800 が指した例が 1 件ありました。

B1 は、`uso800 run 仕様 --next 30 | head -c 300` のように、標準出力の読み手が先に閉じると panic するものです。

標準出力の読み手が先に閉じると、書き込みが失敗して（`Broken pipe`）、uso800 が異常終了（panic）し、終了コード 101 になっていました。Rust は SIGPIPE を無視するので、`println!` が panic するのです。`main` の panic フックで、`Broken pipe` だけは静かに終了コード 141 で終わるようにしました。直したあとの動きは次のとおりです。

```text
$ uso800 run perm.uso --next 30 --plain | { exec 0<&-; sleep 1; }; echo "rc=${PIPESTATUS[0]}"
rc=141
```

`perm.uso` は `examples/perm.uso` です。読み手の側が、標準入力をすぐ閉じる例です（bash の例です）。`head -c 200` のように、読み手が出力を受け取ってから閉じる場合は、書き込みが先に終わって終了コードが 0 になることもあります。読み手が先に閉じる場面の回帰テストは `crates/uso800-cli/tests/broken_pipe.rs` が受け持ちます。このテストは、読み手を閉じたまま `check examples/order.uso --all --plain` を起動し、標準エラーに `panicked` やバックトレースが出ないことを見ます。

設計書の穴は、探索の仕様（`explore.md`）で見つかりました。実装を動かして確かめたのに、文書に書かれていなかった 3 点です。

- `fork K` が同じにする状態 0〜K の全関係には、`var` でない sig の所属も含まれます
- `new init`・`new config` は、条件を満たすインスタンスの数ではなく、初期状態や構造の値の種類の数で尽きます
- `fork K` の K が最後の状態のときは、戻り先だけが違うインスタンスが返ります

[決定] は変えず、文書に足しました。

仕様側の誤りを uso800 が指した例もあります。関係のテストの `for exactly 16 Sol` を書き忘れると、既定のスコープで `invariant` が矛盾し、`E0331`（前提だけで矛盾）と `E0352` の警告が出ます。`is consistent with` は `vacuous` で不合格になりました。空振りの検出が、仕様を書く側の誤りも見つけた例です。

### 参考にした道具の機能を持っているか

uso800 は、Forge・Electrum・Quint を参考にしています。その機能を一覧にし、uso800 での状態（ある・一部・足さない・ない）を付けました。「ある」と言う機能には、uso800 で書いた証拠の仕様を付けて、実際に動かします。

一覧と実行の結果は、uso800 の仕様（`selfcheck/features/coverage-data.uso`）に書き出します。そのうえで、「主張には証拠か理由がある」という規則を `check` します。証拠のない主張があれば、その機能が反例に出ます。

```sh
node scripts/feature-coverage.mjs target/debug/uso800
```

2026-12-01 の結果は、116 件のうち、ある 68・一部 23・足さない 10・ない 15 でした。証拠 206 個はすべて決まった結果で終わり、規則の `check` も反例なしでした。点検の中で見つけた 3 つの不足（Alloy の `!in`・`not in`、`dot`・`itf` の `--plain`、フィールドと同じ名前の述語の警告）は直しました。わざと偽りの主張を入れると、その機能が反例に出ることも確かめました。

詳しくは [selfcheck.md の 7 章](../spec/selfcheck.md#7-forgeelectrumquint-の機能を-uso800-が持っているか2026-12-01)にあります。

### 限界

- 仕様は設計の抽象で、実装そのものの証明ではありません。有界の検査なので、調べるのは各ファイルの `for` のスコープの中だけです
- モジュールの名前の解決・並行のログの並べ方・無界の検査の論法は、まだ仕様にしていません
- 部分ログの検査は、status だけを未知にしています。複数の field の組み合わせや `seq` の未知は、総当たりが重いので入れていません

詳しくは [selfcheck.md の 4 章](../spec/selfcheck.md#4-uso800-で-uso800-を検査する)にあります。

## 11.7 総点検：Lean・証明書・CaDiCaL

### 何を見つけるか

uso800 が出す答えを、評価器とは別の道で、大量に確かめます。評価器と翻訳が同じ型検査の結果を共有する弱点を、別の道（Lean の意味・LRAT の証明書・別の SAT ソルバー）で補います。用語は[総点検](glossary/09-selfcheck.md#campaign)にあります。

4 つの手順があります。

| 手順 | 回すもの | 合格の条件 |
|---|---|---|
| `lean` | `uso800 lean` で書き出して、`lake env lean` にかける | Lean が受理する。反例・例は Lean の `decide`（有限の命題を計算で判定する命令）で検算されるので、意味が食い違えば落ちる |
| `cert` | `uso800 check SPEC --all --certify` | 「反例なし」すべてに証明書が付き、`checked`（LRAT と、CNF への変換の検算の両方） |
| `kernel` | UNSAT のコマンドごとに `--cmd N --certify=kernel` | Lean のカーネルだけが受理する（小さい CNF だけ） |
| `solver` | `--solver cadical` と既定（BatSat）の比較 | 結果の種類が同じ。時相の反例は最短の長さも同じ |

反例・例（SAT 側）は Lean の `decide` で、「反例なし」（UNSAT 側）は LRAT の証明書で確かめる、という分担です。証明書の仕組みは[Lean と証明書の章](08-lean-certificate.md)で説明しています。

```mermaid
flowchart TB
  specs["仕様<br/>固定の題材 + ランダム"]
  lean["lean<br/>反例・例を decide で検算"]
  cert["cert<br/>反例なしを LRAT で確認"]
  kernel["kernel<br/>Lean のカーネルだけで確認"]
  solver["solver<br/>BatSat と CaDiCaL が同じ答えか"]
  specs --> lean
  specs --> cert
  specs --> kernel
  specs --> solver
```

### 仕様の集め方

仕様は 2 種類から集めます。

- 固定の題材です。Round 23 の記録は 330 件で、いまは 376 件です。`examples/`・`selfcheck/`・`crates/` の `.uso` から、わざと壊した入力（`typeck_errors/`・`fuzz_regressions/`・構文エラーの題材）、`open` される側のライブラリ、`hard_*.uso`（わざと難しくした題材）を除いて集めます。型検査が通らない仕様は「型エラー」として数えて飛ばします
- ランダムな仕様（4 種類 × 300 件）です。`scripts/alloy-gen.mjs` の生成器が、固定の種から作ります。種類は、構造（`random:struct`）・時相（`random:temporal`）・公平性つきの時相（`random:fair`）です。もう 1 つは、インスタンスの数を比べる小さな構造（`random:count`）です

同じ種なら、仕様も手順も同じです。

### どう回すか

```sh
node scripts/campaign.mjs                              # 全部（ビルド込み。約 80 分）
node scripts/campaign.mjs --no-build --count 20        # ランダムな仕様を 20 件ずつに減らして試す
node scripts/campaign.mjs --no-build --only cert       # 手順を 1 つだけ（lean | cert | kernel | solver）
node scripts/campaign.mjs --no-build --corpus fixed    # 固定だけ
node scripts/campaign.mjs --no-build --filter alloy_classics --resume   # 絞る・前回の結果を使い回す
```

ほかの指定は次のとおりです。

| 指定 | 意味 |
|---|---|
| `--count N` | ランダムな仕様の数（種類ごと。既定 300） |
| `--seed S` | 乱数の種（既定 230000） |
| `--jobs J` | 並列数（既定 2。マシンを使いすぎないための値です） |
| `--timeout SEC` | 求解 1 回あたりの時間（既定 240） |
| `--lean-timeout SEC` | Lean 1 回あたりの時間（既定 600） |
| `--kernel-max-clauses N`・`--kernel-max-steps N` | カーネルの検査を回す大きさの上限（既定 1500・400） |
| `--kernel-jobs J` | カーネルの検査の並列数（既定 2） |
| `--report FILE` | 結果の JSON の置き場（既定 `target/campaign/report.json`） |
| `--keep DIR` | 作った仕様の置き場（既定 `target/campaign/work`） |
| `--resume` | 前回の結果を使い回す |

結果の JSON には、題材ごとの件数・失敗した仕様（`failures`）・除外した仕様（`skips`）が入ります。1 件でも失敗があれば終了コード 1、実行そのものの失敗（ビルド・知らない引数など）は終了コード 2 です。

ビルドには C++ コンパイラと、Lean（`~/.elan/bin`）が要ります。重いので、`check-all.sh` には入れていません。翻訳・評価器・書き出しなど、答えに効く所を変えたときに回します。

### 見つけたもの（Round 23）

種 230000・各 300 件・並列 2 の記録です（約 80 分）。仕様 1530 件・コマンド 5910 個（反例・例の側が 3495 個、反例なしの側が 2394 個）で、結果は次のとおりでした。

- Lean の拒否は B8 の 1 件だけで、直したあとは 0 件でした。書き出しの拒否（E06xx）は 1 件も出ませんでした
- 証明書は、反例なし側の 2394 個すべてが `checked`（`skipped`・`failed` は 0）
- カーネルの検査は、大きさの上限（CNF の節 1500・LRAT 400 行）に収まる 1712 個すべてが `checked` です。上限を超える 682 個（28%）は回していません
- BatSat と CaDiCaL は、5910 個すべてで一致（時相の反例は最短の長さも）
- 時間切れは 0 件でした。`decide` が重すぎて、反例の検算を飛ばしたものが 3 件あります（書き出しだけを Lean に通しました）

見つかったバグは B8 です。ランダムな仕様（種 230261）の書き出しを、Lean が `failed to synthesize instance of type class Decidable` で拒否しました。

原因は、書き出しが付ける `synthInstance.maxSize` の 4096 が小さすぎたことです。量化子の入れ子と列の操作を重ねた大きい式で、`Decidable` の探索が打ち切られました。上限を 65536 に上げて直し、回帰テスト（`decidable_deep_seq.uso`）を足しました。

### 限界

- 証明書が確かめるのは、全制約を課した 1 つの CNF が充足不能であること（UNSAT）だけです。仕様から回路への翻訳の正しさは、証明書の外にあります（[信頼の根](glossary/06-proof.md#trust-root)）。
- 無界の検査（`--next`・`--unbounded`）は、回していません。使う論法は、[k-帰納法](glossary/03-checking.md#k-induction)と[活性の論法](glossary/04-temporal.md#k-liveness)です
- カーネルの検査は小さい CNF だけで、残りは Lean のコンパイラを信じる検査です
- `decide` は、有界の小さな宇宙にしか使えません。ランダムな仕様も小さなスコープ（1〜3・整数 4 ビット前後）で、生成器が作らない構文（モジュール・`open`・`example` など）は、固定の題材に頼ります
- BatSat と CaDiCaL の比較は、状態と最短の長さです。反例そのもの（どの原子か）は比べません

詳しくは [selfcheck.md の 5 章](../spec/selfcheck.md#5-lean-と証明書による総点検round-23)にあります。

## 11.8 Alloy 6.2.0 本体との差分テスト

### 何を見つけるか

同じ仕様を、uso800 と Alloy 6.2.0 本体の両方に解かせて、コマンドごとの答え（SAT・UNSAT）とインスタンスの数を比べます。Alloy は、uso800 の評価器・証明書・Lean のどれとも独立した別の実装です。食い違えば、uso800 の読み違いか、意味の違いのどちらかです。用語は[差分テスト](glossary/09-selfcheck.md#differential)にあります。

uso800 自身は Alloy にも Java にも依存しません。比べるときだけ、手元で Alloy を動かします。

### どう回すか

```sh
node scripts/alloy-diff.mjs existing random temporal fair --count 1000 --seed 23 --profile release   # 約 4 分
node scripts/alloy-diff.mjs counts --count 500 --seed 23 --profile release --no-build                # インスタンスの数
node scripts/alloy-diff.mjs existing --filter tests/modules --no-build                               # 題材を絞る
```

題材の種類（suite）は、`existing`・`random`・`temporal`・`fair`・`counts`・`inst`・`inst-temporal`・`all` です。指定しないと `existing` です。`existing` は `tests/` と `examples/` の既存の仕様で、`all` は残りのすべてです。`inst`・`inst-temporal` は、部分インスタンス（`inst`）をランダムに付けた仕様です。主な指定は次のとおりです。

| 指定 | 意味 |
|---|---|
| `--seed N` | 乱数の種（既定 1）。同じ種なら同じ仕様 |
| `--count N` | 乱択の仕様の数（既定 100） |
| `--jobs N` | 並列数（既定は CPU の数） |
| `--timeout SEC` | 仕様 1 つあたりの時間切れ（既定 120） |
| `--filter STR` | 既存の仕様のパスを絞る |
| `--profile P` | uso800 のビルド（`debug` か `release`。既定は `debug`） |
| `--report FILE` | 結果の JSON の置き場（既定 `target/alloy-diff/report.json`） |
| `--show-skips` | 比べられなかった理由を全部出す |
| `--no-build` | `cargo build` を省く |

要るものは、Java 17 以上と `javac` です。Alloy の jar の扱いは次のとおりです。

- 環境変数 `ALLOY_JAR` で渡せます
- なければ Maven Central から取得し、sha1 を確かめて `target/alloy-diff/` にしまいます（リポジトリには入れません）

終了コードは、食い違いなしで 0、食い違いありで 1、実行の失敗で 2 です。

### 比べられないものと、既知の意味の違い

比べるのは答えとインスタンスの数で、反例そのものは比べません。Alloy に同じ機能がないもの（`check deadlock`・`check inductive`・`unbounded steps`・`test`・`example`）と、Alloy では高階の量化になる形（`one` 以外の操作の引数）は比べられません。

設計判断として Alloy と意味を変えた所は、理由つきで `scripts/alloy-diff-known.json` に書き、「既知」として数えます。生成器もその形を避けます。

| 違い | uso800 | Alloy 6.2.0 |
|---|---|---|
| 入れ子の矢印の多重度（矢印が 2 つ以上つながり、それぞれに多重度が付く形） | 外側と内側の両方を課す | ある 72 通りで、外側の左を課さない |
| 述語の引数の `disj` | 呼び出しで、引数が互いに異なることを課す | 課さない |
| 述語の引数を読む時刻 | 呼び出した時刻の値で束ねる | 本体に置き換えて、本体の時相演算子の中で読み直す |
| 整数の桁あふれ | 桁あふれした値は、偽として扱う（reject） | 桁あふれして反対側に巻き戻った値のまま、計算する場面がある |
| `univ` の整数・文字列の原子 | 名指ししたときだけ宇宙に入る | 常に入る |

これらの違いは、いずれも uso800 の意味のまま残すと決めたものです（`docs/decisions.md`）。

### 見つけたもの（Round 23）

主な結果は次のとおりです。

| 回したもの | 仕様 | コマンド | 一致 | 食い違い | 既知 | 比べられず |
|---|---|---|---|---|---|---|
| 既存の題材と、乱択の構造・時相・公平性つき時相 各 1000 件 | 3200 | 12805 | 12735 | 0 | 9 | 61 |
| インスタンスの数（対称性の除去を切って比べる） | 500 | 1261 | 1255 | 0 | 0 | 6 |
| 広げた題材（列・活性・性質の関係・モジュールなど） | 107 | 661 | 541 | 0 | 16 | 104 |
| 入れ子の矢印に両方の多重度を書く生成器（構造） | 1200 | 4796 | 4796 | 0 | 0 | 0 |
| 同じ生成器の時相・公平性つき時相・インスタンスの数 | 1200 | 4193 | 4193 | 0 | 0 | 0 |

合計 23716 コマンドのうち、比べられたのは 23545 コマンド（比べられなかった 171 を除く）で、食い違いは 0 件でした。uso800 のバグは見つかっていません。

見つかったのは、次の 3 つです。

- 書き出しの穴です。2 項以上の関数の戻り値に `one` を付けていて、Alloy が拒みました（26 コマンドが比べられませんでした）。`set` で書き出すように直しました
- 比べる題材の漏れです。列・活性・性質の関係・モジュールなどが一覧になかったので、足しました
- 生成器の届かない所です。入れ子の矢印の両方に多重度を書く形を作ると、1 件の食い違いが出ました。調べると、Alloy 6.2.0 が外側の左の多重度を課さない 72 通りが見つかりました。uso800 は両方を課します

### 限界

- 乱択の仕様は小さいスコープ（1〜3・整数 4 ビット前後）です。種を変えれば別の仕様が出ますが、いまの結果は使った種の仕様だけのものです
- 意味の違いに当たる形（整数の `univ`・`iden`・`*` など）は、生成器が作りません。その形は、既知の題材だけで見ています

詳しくは [selfcheck.md の 6 章](../spec/selfcheck.md#6-alloy-620-本体との突き合わせround-23)にあります。

## 11.9 手元の検査一式と CI

### 方針

GitHub Actions（CI）は、利用枠がすぐ尽きるため、ほとんど使いません。ユーザーの指示です（Round 22）。`.github/workflows/` の `ci.yml`・`fuzz.yml`・`quality.yml` は、どれも手動の起動（`workflow_dispatch`）だけです。`schedule` も入れていません。

マージの前の関門は、手元の `sh scripts/check-all.sh` です。CI の `check` ジョブと同じ中身で、Alloy 本体・Lean・ブラウザも手元で回します。Alloy の jar・Quint・`cargo-fuzz` などの外部の道具も、手元で動かします。「CI でないと回せない」検査は設けません。

### check-all.sh

```sh
sh scripts/check-all.sh            # 全部
QUICK=1 sh scripts/check-all.sh    # 重いものを省く
```

環境変数は、`CARGO_BUILD_JOBS`（既定 4）と `ALLOY_COUNT`（Alloy との差分テストの乱択の仕様の数で、既定 60）です。回す順番と中身は次のとおりです。

| 段 | 中身 |
|---|---|
| fmt と YAML | `cargo fmt --check`・ワークフローが YAML として読めるか |
| clippy | stable と 1.100、CaDiCaL の feature あり・なしの 4 通り（`-D warnings`） |
| `cargo test --workspace` | 全 crate のテスト（ファジング・回帰を含む） |
| メタモルフィック（release） | 11.3 の検査 |
| `--no-default-features` | `mcp` を外したビルドと clippy |
| wasm とブラウザの例 | WASM のビルド・自己テスト・配置の検査 |
| `check` ジョブのスクリプト | トレーサビリティ・表記の決まり・実装と仕様書のずれ（`docs-sync-check.mjs`）・プラグイン・生成器・部分式・実装の例・ITF・シミュレーション・Quint・`selfcheck.sh` |
| Lean | `lake build`・`lean/Examples` の作り直し（差分があれば失敗） |
| CaDiCaL と Lean | 証明書・差分テストを含む全テスト、Lean の release テスト |
| Alloy | 11.8 の差分テストを小さな件数（種 1）で。インスタンスの数の比較は 40 件 |
| ブラウザ | Playwright |

`QUICK=1` は、`selfcheck.sh` までを回して終わります。Lean（`lake build` から release のテストまで）・CaDiCaL の全テスト・証明書・Alloy・ブラウザを省きます。途中の変更を手早く確かめるときに使い、マージの前は全部を回します。

通れば最後に「すべて通りました」と出て、失敗すれば、失敗したコマンドと、ログ（`target/check-all.log`）の最後の 30 行を出して止まります。

### 変更に応じて何を回すか

`check-all.sh` に入れていない重い検査は、変更の種類で選びます。

| 触った所 | 追加で回すもの |
|---|---|
| 翻訳・評価器・書き出し | `node scripts/campaign.mjs`（約 80 分）と、`alloy-diff.mjs`（約 4 分） |
| 構文解析・ログの読み込み | `sh scripts/fuzz-local.sh` |
| Lean の書き出し（`uso800-lean`・`lean/`） | `lake build` と `USO800_LEAN=1 cargo test -p uso800-lean --release` |
| CaDiCaL・証明書 | CaDiCaL の feature を付けた clippy・テストと、`certcheck` の `lake build` |
| ブラウザ（`web/`） | `scripts/build-web.sh && node scripts/web-e2e.cjs target/web-shots` |

手元の Rust と CI の stable がずれると、CI だけが落ちることがあります。そのため、`check-all.sh` は 1.100 の clippy も回します。

## 11.10 バグの台帳と回帰テストの決まり

### 台帳

自己検査と、Lean・Alloy 系の検証で見つけた uso800 自身のバグは、`docs/bugs.md` に 1 件ずつ記録します。各行に、見つけた道具・症状・原因・直し・回帰テストを書きます。

台帳の決まりは 3 つです。

1. 見つけて直したら、回帰テストと一緒に台帳へ足す
2. 回帰テストは、`cargo test --workspace` か `sh scripts/check-all.sh` で毎回回るものにする
3. 直さなかったものは「直していないもの」に分けて、[案] として残します（未決の項目は、`docs/decisions.md` で [案] と書く決まりです）。直すかどうかを決めるのは人です

2026-11-30 の時点で、見つかったバグは 21 件（B1〜B21）です。B10〜B13 は、仕様と実装を突き合わせて見つけました（中でも B10 は、`simulate` の偽の反例です）。B14〜B21 は、要件の段階（`req check`・`diff`・hook）の難しいテストと、重い総点検で見つけました。B18 は、Lean への書き出しが uso800 と違う意味になっていたものです。

| # | 見つけた道具 | 症状（要約） | 直し |
|---|---|---|---|
| B1 | uso800 で uso800 | `run … \| head` で、読み手が先に閉じると panic | `Broken pipe` だけ静かに終了コード 141 |
| B2 | ファジング | 長い鎖（約 5000 個）でスタックオーバーフロー | 鎖の長さの上限 1000（E0201） |
| B3 | ファジング | `always` の 26 段の入れ子で 30 秒以上 | 時相演算子の値をキャッシュ |
| B4 | ファジング | 200 個の原子の閉包で 1 分以上・メモリ不足 | 作る前に見積もって E0901 |
| B5 | ファジング | ITF の `{"tag":"Some"}` で panic | `value` があるときだけ開く |
| B6 | ファジング | `simulate` の誤った指定が `internal_error` | `unsupported`（E0390） |
| B7 | ファジング | `testgen --scope 6` が `internal_error` | `unsupported` で返す |
| B8 | 総点検 | Lean が `Decidable` の探索で拒否 | 探索の上限を 65536 に |
| B9 | テストの題材作り | `testgen --bits 6` の accept のケースが `internal_error` | ログに既定と違う `bits` を書く |
| B10 | 仕様と実装の突き合わせ | `simulate` が、`always P` の `P` に未来の演算子を含む表明で偽の反例を出す | そういう表明は理由つきで飛ばす |
| B11 | 仕様書の出力の動かし直し | `--certify=kernel` に相対の `--certify-dir` を渡すと `failed` | パスを絶対にしてから Lean に渡す |
| B12 | 仕様と実装の突き合わせ | 証明書の検査器が、ファイルを開けないと終了コード 1・JSON なし | JSON の 1 行と終了コード 2 |
| B13 | 仕様と実装の突き合わせ | ログの `static` の `sig:名前` が黙って無視される | `E0702` |
| B14 | `diff` のメタモルフィックテスト | 名前のない `invariant` の並べ替えで「要承認」が出る | 宣言が同じもの同士を先に対応づける |
| B15 | 要件ファイルのメタモルフィックテスト | 先頭に BOM があると、要件ファイルが読めない（E1001） | 入口で BOM を外す |
| B16 | hook の難しい場面 | hook を同時に動かすと、問題の記録が消える | 錠（`.uso800/issues.lock`）で排他する |
| B17 | hook の難しい場面 | 大きなファイルを上限なしで読む・`..` を含むパスで根を誤る | 16 MB の上限・パスを正規化してから根を探す |
| B18 | 重い総点検（Lean） | ガードつきの `all` の本体の `iff` を、Lean が別の意味に読む | 本体を括弧で包む |
| B19 | uso800 で uso800（Lean） | Lean の予約語（`matches` など）の名前が書き出せない | 予約語の一覧に足す |
| B20 | uso800 で uso800（Lean） | `var` を読む述語を内包表記で使うと書き出せない | 証拠なしの `Decidable` を付ける |
| B21 | uso800 で uso800（要件） | `fair 名前` の名前が操作でないとき、仕様書は E1004、実装は E1005 | 実装を仕様書に合わせて E1004 |

B9 は、時間切れのテストの題材を作っていて見つかったものです。ログを書く側が `bits` を書かず、読み直す側が既定の 4 ビットで調べていました。

見つからなかった道具も、記録します。メタモルフィックテストは、書き換え 9 種類 × 仕様 815 件・コマンド 3400 個で食い違い 0 件でした。変異テストとカバレッジは、バグではなくテストの穴を見つけ、テストを足しました。Alloy との差分テストは、23716 コマンドで食い違い 0 件でした。`cargo-fuzz` も、約 101 万回で落ちた入力がありませんでした。

### 直していなかったものと、その後

Round 22 の時点では、直していないものが 2 つありました。Round 24 で、どちらも直しました。

| # | 内容 | 直し方 |
|---|---|---|
| O1 | SAT ソルバーに時間・衝突の上限がなく、難しい充足不能の問題で何十秒も決着しない | `check`・`run`・`test` の `--timeout SEC`（MCP は `timeout_seconds`）。指定したときだけ効く。時間切れは `status: "timeout"`・診断 `E0902`・終了コード 3 |
| O2 | ソースファイルの読み込みに大きさの上限がない（`uso800 check /dev/zero` は読み続ける） | 16 MB まで。超えたら断る（CLI は終了コード 64、MCP は `E0003`） |

### 回帰テストの置き場

バグごとに、回帰テストを足します。

- ファジングが見つけた入力は、`crates/uso800-fuzz/tests/fuzz_regressions/` に置きます。`regressions_stay_fixed` が毎回通します。B2 の `chain_*.uso` や B4 の `closure_200_atoms.uso` などが入っています
- CLI や MCP の振る舞いは、各 crate の `tests/` に足します（B1 の `broken_pipe.rs`、O1 の `timeout_and_size.rs` など）
- 書き出しの穴は、`crates/uso800-lean/tests/` の題材に足します（B8 の `seq_specs/decidable_deep_seq.uso`）
- 総点検が見つけたものは、総点検の入力でなく、毎回回るテストへ移します。総点検は重いので、見つけたバグを、そこで見張り続ける必要がないようにするためです

### バグ 0 の意味

台帳の外に、まだ見つかっていないバグがないという意味ではありません。「バグ 0」は、その検査が、その条件で見つけられなかった、という記録です。各検査が何を確かめ、何を確かめないかは、11.11 にまとめます。

## 11.11 どこまで信じてよいか

最後に、答えをどこまで信じてよいかを、検査の側から整理します。

| 答え | 確かめるもの | 確かめないもの |
|---|---|---|
| 反例・例 | 評価器の検算（毎回）。総点検では Lean の `decide`（小さい宇宙） | 仕様の読み違い（評価器と翻訳が同じ型検査を共有） |
| 反例なし | 証明書（LRAT）。小さい CNF はカーネルまで | 仕様から回路への翻訳の正しさ（証明書の外） |
| 答えの種類（SAT か UNSAT か） | Alloy 6.2.0 本体との差分。BatSat と CaDiCaL の突き合わせ | Alloy と意味を変えた既知の違い |
| 書き方による差 | メタモルフィックテスト | 型を知らない書き換えの穴 |
| 落ちない・止まる | ファジング | 答えの正しさ |
| テストそのものの質 | 変異テスト・カバレッジ | 測っていないファイル |

言い換えると、uso800 の「反例」は、評価器で検算された本物の反例です。ただし、その反例が「仕様の意図どおりの読み方」かは、検算では分かりません。仕様を読み違えたときのずれは、検算では見つかりません。見つけるのは、別の実装との差分（Alloy）と、書き換えて比べる検査（メタモルフィック）です。どちらも間接的です。

「反例なし」は、有界の検査では、スコープの内側だけの話です。結果には、必ずどこまで調べたかが出ます。証明書は、そのスコープの中で SAT ソルバーが UNSAT と答えたことを確かめます。翻訳の正しさを証明する代わりに、Alloy との突き合わせと総点検で、大量の仕様に当てて見張っています。

信頼の根については、[信頼の根](glossary/06-proof.md#trust-root)と[Lean と証明書の章](08-lean-certificate.md)にもあります。

## 11.12 次に読むもの

- 証明書と Lean の書き出しの仕組みは、[Lean と証明書の章](08-lean-certificate.md)にあります。総点検の `cert`・`kernel`・`lean` の手順の背景です
- 実装を調べる検査（`uso800 trace`・`testgen`）は、[実装との突き合わせの章](07-conformance.md)にあります。11.6 の `enabled` や探索の操作を使う側の説明です
- 結果の形と `internal_error` の扱いは、[結果の読み方の章](05-results.md)にあります
- 評価器・翻訳・回路など、検査が当たる先の内部は、[しくみの章](10-internals.md)にあります
- 検査の詳細な記録と限界は、[selfcheck.md](../spec/selfcheck.md)とバグの台帳にあります

[仕様書の目次へ戻る](README.md)
