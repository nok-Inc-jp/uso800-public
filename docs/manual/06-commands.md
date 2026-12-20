# 6. コマンドと MCP

この章は、`uso800` コマンドのサブコマンドごとの**リファレンス**と、MCP サーバー（Claude などの AI から uso800 を呼ぶ窓口）の手引きです。書式・オプション（既定値つき）・終了コード・動かした例を、コマンドごとに引けるようにまとめました。入門（[2 章](02-tutorial.md)）を読み終えて、「このオプションは何だったか」「CI でどの終了コードを見ればよいか」を調べる人を想定しています。

`trace`・`testgen`・`simulate`・`export` の使い方の詳細は [7 章](07-conformance.md)、`lean` と `--certify` の詳細は [8 章](08-lean-certificate.md)にあります。ここでは書式と要点だけを書きます。

[仕様書の目次へ戻る](README.md)

## 6.1 コマンドの地図

`uso800` には 17 個のサブコマンドがあります。`uso800 --help`（`-h`・`help`）と打つと、使い方の一覧が標準出力に出て、終了コードは 0 です。引数なしで動かしたときと、知らないコマンドを打ったときは、同じ一覧が標準エラーに出て、終了コードは 64 です。

| サブコマンド | することの一言 | 節 |
|---|---|---|
| `check` | 表明を破るインスタンス（反例）を探す | [6.3](#63-check-と-run) |
| `run` | 仕様を満たすインスタンス（例）を探す | [6.3](#63-check-と-run) |
| `test` | `test expect`・`example` などのテストを流す。`--against` で参照の仕様とも比べる | [6.8](#68-test) |
| `parse` | 構文解析と型検査だけ（検査はしない） | [6.9](#69-parse) |
| `eval` | 反例・例の上で式を評価する（REPL にもなる） | [6.10](#610-eval) |
| `dot` | 結果 JSON から Graphviz の DOT を出す | [6.11](#611-dot) |
| `trace` | 実装のログが仕様で許されるかを調べる | [6.12](#612-trace-と-itf) |
| `itf` | ログと ITF（Quint・Apalache のトレース）を相互に変換する | [6.12](#612-trace-と-itf) |
| `testgen` | 実装に流すテストケースを仕様から作る | [6.13](#613-testgen) |
| `simulate` | 仕様をランダムにたどって、長いトレースでだけ破れる性質を探す | [6.14](#614-simulate) |
| `enabled` | ある状態で起こせる操作と引数を数える | [6.15](#615-enabled) |
| `lean` | 仕様と検査の結果を Lean 4 のコードに書き出す | [6.16](#616-lean) |
| `export` | 仕様から、Kani のハーネス（Rust）と実行できる仕様（TypeScript）を書き出す | [6.24](#624-export) |
| `req` | 要件ファイルと仕様の宣言を突き合わせる（`req check`） | [6.17](#617-req-check) |
| `diff` | 2 つの仕様の `assert`・`invariant`・`init` の差と、強さの変化 | [6.18](#618-diff) |
| `formalize` | 要件を式にする手助け（式の候補の分かれ目・要件の表からの下書き・スキーマからの骨組み） | [6.19](#619-formalize) |
| `hook` | Claude Code の hook から呼ぶ（問題を `.uso800/issues.json` に残す） | [6.20](#620-hook) |
| `mcp` | MCP サーバー（標準入出力）を起動する | [6.21](#621-mcp-サーバーを起動する) |

ほかに `uso800 --version`（`-V`）があります。出力は `uso800 0.1.0` の形です。

コマンド同士のつながりは、次のとおりです。結果 JSON が正本で、`dot` も `--json` もそこから作ります（[用語集: 反例 JSON](glossary/08-tools.md#json)）。

```mermaid
flowchart LR
  spec["仕様（.uso）"]
  spec --> check["check・run<br/>反例・例を探す"]
  spec --> test["test<br/>テストを流す"]
  spec --> parse["parse<br/>構文と型だけ"]
  spec --> eval["eval<br/>式を評価する"]
  spec --> lean["lean<br/>Lean に書き出す"]
  check --> json["結果 JSON"]
  json --> dot["dot<br/>図（DOT）"]
  spec --> gen["testgen・simulate<br/>テストケース・ランダムなトレース"]
  gen --> impl["実装"]
  impl --> log["実装のログ"]
  log --> trace["trace<br/>ログは仕様で許されるか"]
  spec --> trace
```

この章の例は、リポジトリの `examples/` の題材（`perm.uso`・`order.uso`）を作業用のフォルダにコピーして動かしたものです。出力は実際に動かしたもので、長いものは `……` で省きました。

```sh
mkdir uso800-cli && cd uso800-cli
cp ../examples/perm.uso ../examples/order.uso ../examples/order.requirements.md .
cp ../examples/conformance/order-ok.json ../examples/conformance/order-bad.json .
```

## 6.2 どのコマンドにも共通のこと

### 入力と書き方

仕様のファイルは、`.uso` を 1 つだけ指定します。上限は 16 MB で、読めないときは終了コード 64 です。

値を取るオプションは、`--cmd NAME` のように空白で区切っても、`--cmd=NAME` のように `=` でつないでも書けます。`=` でつなぐ書き方は、`trace` では `--timeout` と `--next` だけ、`itf` では使えません。

知らないオプション・足りない値・まちがった値は、使い方の行を添えて終了コード 64 になります。

```text
$ uso800 check perm.uso --steps 3
uso800 check: 知らないオプション --steps
使い方: uso800 check <file.uso> [--cmd NAME|INDEX | --all] [--next N] [--fork K | --new init|config|trace [--anchor N]] [--json] [--plain] ……
```

[案] 草案（`docs/spec/mcp-cli.md`）には、`check` に `--steps` や `--scope` でスコープを上書きするオプションが書いてあります。実装にはありません。スコープはファイルに書いたものを使い、MCP の `check` だけが `bounds` で上書きできます。

### 表示の口調

CLI の表示は、ふつうは少し遊び心のある口調です。`--plain` を付けると、まじめな口調になります。**口調が違うだけで、スコープ・反例・終了コードは変わりません**。`--json` は常にまじめな文言です（[用語集: CLI と `--plain`](glossary/08-tools.md#cli)）。

どのコマンドがどのオプションを持つかは、次のとおりです。

| コマンド | `--json` | `--plain` | `--timeout` | `--solver` |
|---|---|---|---|---|
| `check`・`run`・`test` | あり | あり | あり | あり |
| `parse`・`eval`・`enabled` | あり | あり | `enabled` だけ | なし |
| `trace`・`testgen`・`simulate` | あり | あり | あり | なし |
| `lean` | なし | あり | なし | なし |
| `req check`・`diff` | あり | あり | なし | なし |
| `dot`・`itf`・`hook`・`mcp` | なし | なし | なし | なし |

### 出力の行き先

結果は標準出力に出ます。型検査の警告は、テキスト表示では標準エラーに先に出ます。`--json` のときは、結果の `diagnostics` に入ります。

たとえば、次の `warn.uso` は、`mode'` を `引数.mode'` の形で書いていないので、警告が出ます。

```uso
enum Mode { Idle, Busy }
sig Job { var mode: one Mode }
init { all j: Job | j.mode = Idle }
action start[j: Job] {
  j.mode = Idle
  Job.mode' = Busy
}
check deadlock for 2 Job, 3 steps
```

```text
警告 [E0410] 6:3  操作「start」: フィールド「mode」の残りの部分が決まっていないかもしれません（`mode'` が「引数.mode'」の形でないため、自動で「変わらない」にならない）
```

`uso800 … | head` のように、読み手が先に閉じたときは、終了コード 141（シェルの SIGPIPE と同じ）で静かに終わります。

### 終了コード

終了コードは、CI で判定に使うための約束です。複数のコマンドを回したときは、いちばん大きい値になります。

| コード | 意味 |
|---|---|
| 0 | 反例なし・例あり・全部合格・ずれなし（調べた結果が「問題なし」） |
| 1 | 反例あり・例なし・デッドロックあり・不合格あり・ずれあり・要件の対応にエラーあり（`req check`）・承認が要る変更あり（`diff`） |
| 2 | 仕様（やログ）の誤り（構文・型）、まだ対応していない機能 |
| 3 | 時間やメモリの上限（`--timeout` を含む）。決着がついていない |
| 64 | 使い方の誤り（知らないオプション、読めないファイル、名前や番号が見つからない） |
| 70 | uso800 自身の誤り（自己検査の失敗。`--certify` の証明書が通らないときも） |
| 141 | 標準出力が先に閉じられた |

コマンドごとに「1」が指すものが少し違います。各節の終わりに、そのコマンドの終了コードを書きました。結果 JSON の `status` との対応は [5 章](05-results.md)にあります。

[案] `--all` で回したとき、`run` の結果が「例なし（unsat）」でも終了コードは 1 になります（単独の `run` と同じ）。これを切り替える案は、必要な人が出るまで保留です（`docs/decisions.md` の Round 27、r21-003）。

## 6.3 check と run

### 書式

```text
uso800 check <file.uso> [--cmd 名前か番号 | --all] [--next N] [--fork K | --new init|config|trace [--anchor N]]
                        [--minimize 項目 | --maximize 項目] [--unbounded [--max-k N] [--liveness 方式]] [--no-vacuity] [--no-overflow-check]
                        [--inst-from FILE.json]... [--loop-state] [--permute-labels N]
                        [--solver batsat|cadical] [--certify[=native|kernel] [--certify-dir DIR]]
                        [--violators] [--timeout SEC] [--json | --brief] [--plain]
uso800 run   <file.uso> （check と同じ。`--unbounded`・`--max-k`・`--liveness`・`--no-vacuity`・`--no-overflow-check`・`--violators` を除く）
```

`check` は表明を破るインスタンス（反例）を、`run` は条件を満たすインスタンス（例）を探します。どちらも、ファイルに書いた**スコープの中だけ**を調べます（[用語集: 有界の検査](glossary/03-checking.md#bounded)）。

### どのコマンドが動くか

`--cmd` と `--all` を付けないと、`check` はファイルの `check` コマンドをすべて動かします。`check 表明名`・`check deadlock`・`check inductive`・`check { … }` が対象です。`run` は `run` コマンドをすべて動かします。

該当するコマンドがないときは、`check コマンドがありません`（`run` なら `run コマンドがありません`）と出て、終了コード 0 です。`--json` なら `[]` です。

`--cmd` は、コマンドを 1 つ選びます。名前か番号で選べます。

- **番号**は、ファイルの先頭から 0 で数えた、`check` と `run` を通した番号です。
- **名前**は、表明の名前・`run` の名前（`run` に名前がなければ、呼ぶ述語の名前）・`deadlock` です。
- `uso800 check` に `run` コマンドの番号を渡すと、そのコマンドが動きます。種類は問いません。
- 名前が複数のコマンドに当たったときは、番号で指定するように促して、終了コード 64 になります。

```text
$ uso800 check order.uso --cmd 99
uso800 check: コマンド番号 99 はありません。あるのは次のとおりです:
  0: check ShippedIsFinal
  1: check EveryOrderShips
  2: check deadlock
  3: run 
```

`--all` は、ファイルの**すべてのコマンド**（`check` も `run` も）を 1 回で動かして、最後に集計を付けます。`--cmd`・`--next`・`--fork`・`--new` とは一緒に使えません。

```text
$ uso800 check order.uso --all --plain
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
  矛盾の原因(must): 遷移（action と stuttering）（order.uso:17）、assert ShippedIsFinal（order.uso:40）

# check EveryOrderShips
違反: EveryOrderShips
  スコープ: Status 4, Item 1, Order 2, 6 steps（有界の検査）

  static   items: O0=I0
  state 0  status: O0=Unpaid  [state 0 に戻り続ける]
           refunded: （空）

  O0 は Shipped にならないまま、state 0 以降を繰り返します
  （order.uso:46  all o: Order | eventually o.status = Shipped）

# check deadlock
デッドロック: state 2 で行き止まり
  ……

# run
例あり
  ……

集計: コマンド 4 個（check 3: 反例なし 1・反例あり 1・デッドロック 1 / run 1: sat 1・unsat 0）
```

最後の行が集計です。この例は反例ありとデッドロックを含むので、終了コードは 1 でした。

### 詳細化を調べる: `check refinement`

`refines` の宣言があるファイルでは、設計の[詳細化](glossary/02-language.md#refinement)を `check refinement for スコープ` と書いて調べます（[3.12.4](03-language.md#3124-refines設計の詳細化)）。責務（`INIT`・`INV`・`GRD`・`SIM`・`EN`）ごとの `check` に展開されるので、結果も責務ごとに出ます。名前は `refine/GRD/ship@A.ship` のような形で、`--cmd` で 1 つだけ選べます。

```sh
uso800 check examples/design/order-2phase.uso --cmd 'refine/EN' --plain
```

```text
# check refinement EN
反例なし（スコープ: CStatus 6, Item 2, Order 2, A/Status 4, 8 steps）
  矛盾の原因(must): assert refine/EN（examples/design/order-2phase.uso:17）
  矛盾の原因(may): init（examples/design/order-2phase.uso:35）、遷移（action と stuttering）（examples/design/order-2phase.uso:37）
```

有界の検査だけです。`unbounded steps`・`minimize`・`check inductive` は付けられません（`E0443`）。MCP の `check` も同じ結果を返します（ツールは足していません）。結果の `refinement` の形は、[5.2.9](05-results.md#529---next探索最小化の付録) にあります。

### オプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--cmd` | 名前か番号 | すべて | コマンドを 1 つ選ぶ。番号は `check` と `run` を通して 0 から数え、選んだコマンドは種類によらず動かす（`uso800 run order.uso --cmd 0` は `check ShippedIsFinal` を動かす） |
| `--all` | なし | 付けない | `check` も `run` もすべて動かして集計する |
| `--next` | 1 以上の整数 | 1 | 互いに違うインスタンスを、最初のものも含めて N 個まで探す（[6.4](#64-インスタンスを増やす変える)） |
| `--fork` | 状態の番号 K | なし | 状態 0〜K は同じで、その先が違うインスタンスを探す |
| `--new` | `init`・`config`・`trace` | なし | 初期状態・構造・トレースのどれかを変えて探す |
| `--anchor` | 1 以上の整数 | 1 | `--fork`・`--new` の元にするインスタンスの番号 |
| `--minimize` | 項目を `,` でつないだもの | なし | 最小の反例・例を探す（[6.5](#65-最小の反例を探す)） |
| `--maximize` | 同上 | なし | 最大の反例・例を探す |
| `--unbounded` | なし | 付けない | `check` だけ。使えるものを、トレースの長さに上限のない検査にする（[6.6](#66-トレースの長さに上限を置かない検査)） |
| `--max-k` | 1〜512 | 64 | `--unbounded` で k を増やす上限 |
| `--liveness` | `recurrence-diameter`・`k-liveness`・`auto` | `auto` | 活性の無界の検査の方式。`auto` は k-liveness を先に試す（Round 45 で既定を `recurrence-diameter` から変えた） |
| `--no-vacuity` | なし | 付けない | `check` だけ。「反例なし」の表明の前提（`P implies Q` の `P`）が成り立つかの確認をやめる（[5.2.9](05-results.md)）。桁あふれの確認（`E0333`）は止まらない（次の行） |
| `--no-overflow-check` | なし | 付けない | `check` だけ。桁あふれで反例を見落としていないかの確認（`E0333`。[4.2.5](04-semantics.md)）をやめる |
| `--no-fairness` | なし | 付けない | `check` と `run`。その実行だけ、公平性の仮定（`fair action`）を外す（`option fairness = off` と同じ効き目。[4.9](04-semantics.md)）。結果の `bounds.fairness` は出ない |
| `--inst-from` | JSON のファイル（複数回書ける） | なし | 外のデータの部分インスタンスを、`inst` のない `run`・`check` に付ける。複数回書くと 1 つにまとめる（同じ sig・フィールドが重なると `E0360`）。スコープが合わないコマンドには付けず、警告 `E0377` を出す（[3.13.1](03-language.md#3131-外のデータから読む--inst-from)） |
| `--loop-state` | なし | 付けない | `--json` の `trace` に、戻り先へ戻る最後の遷移のあとの状態 `loop_state` を足す。再生の道具向け（[5.2.6.2](05-results.md)） |
| `--permute-labels` | 1〜1000 の整数 | なし | `--json` の結果に、見つけたインスタンスの原子の名前を同じ sig の中で並べ替えた版を N 通りまで足す（`label_permutations`。[5.2.9](05-results.md)）。名前の順に頼る実装を調べる差分テスト向け |
| `--solver` | `batsat`・`cadical` | `batsat` | SAT ソルバー（[6.7](#67-時間の上限ソルバー証明書)） |
| `--certify` | `native`・`kernel`（`=` でつなぐ） | 付けない | 「反例なし」「例なし」の証明書を作る |
| `--certify-dir` | ディレクトリ | なし | 証明書の CNF と LRAT を残す場所。`--certify` と一緒に使う |
| `--timeout` | 正の数（秒。小数も可） | 上限なし | コマンドごとの SAT の時間の上限 |
| `--json` | なし | 付けない | 結果 JSON を出す |
| `--violators` | なし | 付けない | `check` だけ。反例で、表明が外側 `all x: S \| …` の形のとき、表明を破る原子の件数と一覧を足す（Round 112。下の「破る原子の件数」）。判定・終了コードは変えない。`run`・`test`・`--fork`・`--new` では使えない（使い方の誤り `64`） |
| `--brief` | なし | 付けない | 結果をコマンドごとに 1 行にする（名前・結果・スコープ。反例のときは違反した表明と、あれば証人）。`--json` とは一緒に使えない（使い方の誤り `64`）。`test` では使えない。`--inst-from` も付けたときは、事実が束縛した sig・欄の数の行を最後に 1 行足す（下） |
| `--plain` | なし | 付けない | まじめな口調にする |

### 結果の形

テキスト表示は、コマンドごとに `# check 名前` か `# run` の見出しで始まります。反例・例には、原子・関係・どの項がうそかの表示が付きます。読み方は[入門](02-tutorial.md)と [5 章](05-results.md)にあります。

`--brief` を付けると、コマンドごとに 1 行だけを出します（長い仕様を `--all` で回したときの一覧向けです）。反例のときは、違反した表明と、あれば証人も同じ行に入ります。

`--brief` と `--inst-from` を一緒に付けると、結果の行のあとに、事実が束縛した sig・欄の数を 1 行足します（Round 112）。事実を一部だけ渡したのか、全部を渡したのかを、1 行で見分けるためです。判定・終了コードは変えません。診断の番号もありません。`--inst-from` を付けないとき、`--brief` を付けないときは出ません。`--inst-from` を複数回書いたときは、まとめたあとの数です。enum と、標準ライブラリの順序の sig は、数に入れません（事実で束縛する対象ではないため）。

```text
$ uso800 check inst-from-facts.uso --all --brief --inst-from inst-from-facts.json
check UiSkipsApp: 反例あり（Layer 3・Module 4・inst inst_from_json）  違反: UiSkipsApp  証人: m = page
check DomainNeverImportsUi: 反例なし（Layer 3・Module 4・inst inst_from_json）
事実で束縛: sig 1 / 欄 2（仕様の sig 1 / 欄 2 のうち）
```

「反例なし」でも、注意が要るものは、同じ行に警告が付きます。桁あふれで反例を見落としているかもしれないとき（`E0333`）と、前提だけで矛盾していて何も確かめていないとき（`E0331`。空振り）です。1 行だけを読んでも、本物の「反例なし」と見分けられます（Round 72 より前は、E0331 は 1 行に出ませんでした）。

```text
$ uso800 check perm.uso --all --brief
check StaffCannotReadSecret: 反例あり（Perm 4・Role 4・User 4・Level 3・Doc 4）  違反: StaffCannotReadSecret  証人: s = S0、d = D0
run: 例あり（Perm 3・Role 3・User 3・Level 3・Doc 3）

集計: コマンド 2 個（check 1: 反例なし 0・反例あり 1・デッドロック 0 / run 1: sat 1・unsat 0）
```

#### 破る原子の件数（`--violators`）

`check` が見つける反例は 1 つ（証人）です。`--inst-from` で実物の事実を渡すと、インスタンスは固定されるので、**証人以外にも表明を破る原子があるか、いくつあるか**を知りたくなります。`--violators` を付けると、反例のインスタンスの上で、表明を破る原子の件数と一覧を足します（Round 112）。

```text
$ uso800 check inst-from-facts.uso --cmd UiSkipsApp --plain --violators --inst-from inst-from-facts.json
…
  違反した m: 1 個（Module 4 個のうち）: page
```

- **数えられる表明**: 外側が `all x: S | 本体` の形のもの（`assert` でも `check { … }` でも。`{ }` で 1 つだけ囲んだものも）。`all a, b: S | …` のように変数が複数なら、破る組の数を `2 組: (a1, b2)、…` の形で出す。`disj` もよい。時相のインスタンス（`var`・`always` など）は、状態 0 で数える。
- **数え方**: 新しい SAT の問いは立てない。評価器で `{ x: S | not (本体) }` を、見つけた反例の上で評価する（`eval --expr` と同じ道具）。定義域 `S` の原子の数（`総数`）も、変数が 1 つのときは出す。
- **並び**: 原子の番号の順。`inst`・`--inst-from` で名前をつけた原子は、その名前で出す。名前が `p2`・`p3`・`p4` のように連番で 3 つ以上続くところは、`p2〜p4` にまとめる。一覧は 200 まで（超えた分は `ほか N 個`、JSON は `truncated`・`omitted`）。
- **数えられない表明**: `some`・`no` など外側が `all` でないもの、量化子に多重度（`one x: …`）や `seq` があるもの、モジュールから来た表明、`check inductive`・`check refinement`。そのときは `違反の件数: この形の表明では出せません。…。破る原子の一覧は \`eval --expr\` で調べられます` の 1 行を出す（診断の番号はない）。
- **変えないもの**: 判定（`status`）・終了コード・`--violators` なしの出力（テキストも JSON も、これまでと 1 バイトも変わらない）。反例のない結果（`反例なし`・`デッドロック` など）には何も足さない。`--all` では、`check` の反例にだけ付く。
- JSON では、結果のトップレベルの `violators` に出る（[5.2.9](05-results.md)）。MCP には付けない（結果 JSON の形は同じだが、入力の `violators` は足していない。MCP の呼び手は `eval` で同じ式を評価できる）。

`--json` の出力は、動かしたコマンドが 1 つなら結果のオブジェクト、複数なら配列です。`--all --json` だけは、集計つきのオブジェクトになります。

```text
$ uso800 check order.uso --all --json
{ "results": [ …各コマンドの結果… ], "schema_version": "0.1", "summary": { …集計… } }
```

`summary` には、コマンドの総数（`commands`）と、`check` の内訳（`total`・`ok`・`violation`・`deadlock`）が入ります。`run` の内訳（`total`・`sat`・`unsat`）と、`unsupported`・`limit`・`error` の数も入ります。

### 終了コード

結果の `status` ごとに決まります。複数なら、いちばん大きい値です。

| `status` | 終了コード |
|---|---|
| `ok`（反例なし）・`sat`（例あり） | 0 |
| `violation`（反例あり）・`unsat`（例なし）・`deadlock` | 1 |
| `syntax_error`・`type_error`・`unsupported` | 2 |
| `timeout`・`resource_limit` | 3 |
| `internal_error`、証明書の `failed` | 70 |

仕様に構文・型の誤りがあるときは、診断を出して終了コード 2 です。

## 6.4 インスタンスを増やす・変える

### `--next`: 別のインスタンスを探す

`--next N` は、互いに違うインスタンスを、**最初に見つけたものも含めて** N 個まで探します（[用語集: 次のインスタンス](glossary/03-checking.md#next)）。2 つ目からは、見出しが `別の反例（2/2）` のように変わります。

```text
$ uso800 check perm.uso --next 2 --plain
# check StaffCannotReadSecret
違反: StaffCannotReadSecret
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（有界の検査）
  ……

# check StaffCannotReadSecret
別の反例（2/2）
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（有界の検査）
  ……
```

`--json` では、結果の配列になります。どの結果にも `solution`（`index`・`of_requested`・`exhausted`）が付きます。「もうほかにない」と確かめた最後の結果だけ、`exhausted` が `true` になります。

### 探索の操作: `--fork` と `--new`

`--next` は「いまのものと違う」インスタンスを出すだけです。**どこを変えるか**を選びたいときは、`--fork` か `--new` を使います（[用語集: 次のインスタンス](glossary/03-checking.md#next)）。草案は [explore.md](../spec/explore.md) です。

| 書き方 | 同じにするところ | 変えるところ | 時相でない仕様 |
|---|---|---|---|
| `--fork K` | 状態 0〜K の全関係（構造も） | 状態 K より先と、戻り先 | 断る（E0010） |
| `--new init` | 構造（`var` でない sig・フィールド） | 初期状態 | 断る（E0010） |
| `--new config` | なし | 構造 | `--next` と同じ |
| `--new trace` | 構造と初期状態（`--fork 0` と同じ） | 状態 1 以降と、戻り先 | 断る（E0010） |

探索には、次の決まりがあります。

| 項目 | 決まり |
|---|---|
| 元にするインスタンス | `--next` と同じ並びの `--anchor N` 番目（既定は 1） |
| `--next M` | ふつうの `--next` と違い、最初のものを数えない。「**この探索で**見つける数の上限」（既定は 1 個） |
| トレースの長さ（状態の数） | 元のインスタンスと同じ |

`explore.uso`（ちょうど 2 つの `Job` が `Idle` か `Busy` から始まる小さな仕様）で、初期状態だけを変えて探すと、こうなります。

```uso
enum Mode { Idle, Busy, Done }

sig Job {
  var mode: one Mode,
}

init {
  all j: Job | j.mode in Idle + Busy
}

action finish[j: Job] {
  j.mode = Busy
  j.mode' = Done
}

run { some j: Job | eventually j.mode = Done } for exactly 2 Job, 4 steps
```

```text
$ uso800 run explore.uso --new init --plain --next 3
# run
探索 [new init] インスタンス #1 から: 1/3
例あり
  スコープ: Mode 3, Job 2, 4 steps（有界の検査）

  state 0  mode: J0=Busy  J1=Idle
  state 1  finish[j=J0]  [state 1 に戻り続ける]
           mode: J0 Busy → Done
```

元にしたインスタンス（#1）は `J0=Busy  J1=Busy` から始まっていました。3 つ頼みましたが、初期状態の違う例は、この 1 つしか見つかりませんでした。元のインスタンスとも、すでに出したものとも違う初期状態だけを数えるためです。何も見つからないときは、`別のインスタンスはありません` と出ます。

使えないコマンドや、指定できない値は、診断のコードつきで終了コード 64 になります。

```text
$ uso800 check order.uso --cmd deadlock --fork 1
uso800 check: [E0012] このコマンドは探索の操作（fork・new init・new config・new trace）に対応していません（通常の `check`・`run` だけです）

$ uso800 check order.uso --cmd EveryOrderShips --fork 1
uso800 check: [E0011] fork の K は 0 以上 0 以下です（前のインスタンスの状態は 1 個）: K = 1
```

探索は `--certify` とは組み合わせられません。`--fork` と `--new` は、どちらか 1 つだけ指定できます。`--anchor` は、`--fork`・`--new` と一緒に使います。

`--timeout` は、探索全体の SAT の時間の上限になります。時間切れで止まったときは、`explore.exhausted` が `false` のままで、`explore.timed_out` が `true` になります。「もうほかにない」とは言いません。

MCP では、同じことを `explore` ツールで行います（[6.22](#622-mcp-のツール)）。

## 6.5 最小の反例を探す

`--minimize` は、スコープの中で**いちばん小さい**反例・例を探します（[用語集: 最小の反例](glossary/03-checking.md#minimize)）。`--maximize` は最大を探します。項目は `,` でつなぎ、先に書いたものほど優先されます（辞書式）。

項目には、次のものを書けます。

- `atoms`: 原子の総数
- sig の名前: その sig の原子の数
- 整数の式: たとえば `sum o: Order | o.size`

```text
$ uso800 check perm.uso --minimize 'Perm, Role, Doc' --plain
# check StaffCannotReadSecret
違反: StaffCannotReadSecret
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4, 3 bits（有界の検査）
  最適化: 最小 Perm = 1, 最小 Role = 1, 最小 Doc = 1（このスコープの中で最適と確かめました。ソルバー 9 回）

  原子:
    Perm   P0
    Role   R0
    Staff  S0
    Admin  Admin
    Level  Public Internal Secret
    Doc    D0
  ……
```

`--minimize` と `--maximize` は、合わせて 1 回しか書けません（項目を増やすなら `,` でつなぎます）。ファイルの `minimize` の記述は、コマンドラインのもので置き換わります。

**最小は、いつもスコープの中での最小です**。スコープを広げれば、もっと小さいものが見つかるかもしれません。結果の `minimized.proven` が `false` のときは、時間切れなどで、最小と確かめていません。

`check deadlock`・`check inductive`・`unbounded steps` のコマンドには付けられません（E0365）。ただし `--all` のときは、付けられないコマンドを、そのまま動かします。

`--certify` とは一緒に使えません（E0369）。「これより小さいインスタンスはない」という UNSAT は、証明書の対象にしていないためです。`uso800 test` でも使えません。

## 6.6 トレースの長さに上限を置かない検査

`check` に `--unbounded` を付けると、使えるコマンドだけが、トレースの長さに上限のない検査になります（[用語集: k-帰納法](glossary/03-checking.md#k-induction)）。草案は [grammar.md の 17 章](../spec/grammar.md)です。

使えるのは、`always P` の形の安全性（悪いことは決して起きない）の表明で、`P` が現在の状態だけを見るものです。活性（良いことがいつかは起きる、`always eventually P` など）は、`--liveness` で選ぶ方式で扱います（[用語集: 安全性と活性](glossary/04-temporal.md#safety-liveness)）。

使えないコマンドは、**書いたとおりの有界の検査のまま**動きます。診断で断るのではなく、そのまま動く点に注意してください。有界で調べたことは、結果の見出しの下の `注意: --unbounded を頼まれましたが、…有界で調べました` の行と、JSON の `unbounded_fallback` で分かります。

原子のスコープ（`3 Order` など）は有限のままです。長さだけに上限がなくなるので、結果の `bounds.complete` は `false` のままです。

`--max-k` は、k を増やす上限です（1〜512、既定 64）。`--liveness` は、活性の方式で、`auto`（既定）・`k-liveness`・`recurrence-diameter` から選びます。`auto` は、k-liveness を k = 8 まで先に試し、決着しなければ再帰の直径に進みます。答えは方式で変わらず、状態が多くて再帰の直径が止まって見えることがなくなります。再帰の直径だけで調べたいときは `--liveness recurrence-diameter` を使います（[用語集: 再発の直径](glossary/04-temporal.md#recurrence-diameter)・[k-liveness](glossary/04-temporal.md#k-liveness)）。ソースに `check 名前 for 3 Proc, unbounded steps` と書いても、同じ検査になります。

`unb.uso` は、`order.uso` の先頭 38 行（`check` の前まで）に、次の表明とコマンドを足したものです。「返金済みなら、いつもキャンセル済み」という性質です。

```uso
assert RefundedIsCancelled {
  always all o: Order | some o.refunded implies o.status = Cancelled
}

check RefundedIsCancelled for 2 Order, 1 Item, 6 steps
```

```text
$ uso800 check unb.uso --unbounded --plain
# check RefundedIsCancelled
反例なし: どの長さのトレースでも成り立つ（k = 1。スコープ: Status 4, Item 1, Order 2, unbounded steps）
  base: 長さ 1 までのトレースに反例なし。step: 長さ 2 の「どの状態も違う道」で、前の 1 状態が成り立つのに最後で破れることはない
  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません
```

k を小さくしすぎると、決着がつかずに終了コード 3 になります。`unb2.uso` は、同じ 38 行に、「出荷した注文は、返金されていない」という表明を足したものです。

```uso
assert ShippedNotRefunded {
  always all o: Order | o.status = Shipped implies no o.refunded
}

check ShippedNotRefunded for 2 Order, 1 Item, 6 steps
```

```text
$ uso800 check unb2.uso --unbounded --max-k 1 --plain
# check ShippedNotRefunded
未決着: k = 1 まで。長さ 1 までのトレースでは反例なし、それより長いものは未確認
  スコープ: Status 4, Item 1, Order 2, unbounded steps
  --max-k で k の上限を増やすか、不変条件（invariant）を強めてください。`check inductive` の CTI が手がかりになります
```

同じ仕様で `--max-k` を省くと（既定の 64）、`k = 6` で決着して、終了コードは 0 になりました。

`--unbounded` は `check` だけにあります。`run`・`test` に付けると、使い方の誤り（64）です。

`check` は、「反例なし」の表明が `P implies Q` の形のとき、前提 `P` が成り立つインスタンスがあるかも、既定で確かめます（5.2.9）。`P` が一度も成り立たなければ、警告 `E0353` が付きます。`P` に出てくる sig が空のときだけ成り立つ場合は、警告 `E0354` です。これは SAT をもう何回か解く（`P` に出てくる sig の数だけ）ので、止めたいときは `--no-vacuity` を付けます。整数の演算（`plus`・`minus`・`mul`・`sum`）を使う「反例なし」では、桁あふれで反例を見落としていないかを、幅を上げて解き直して確かめ、見落としていそうなら警告 `E0333` を付けます（4.2.5）。この確認は `--no-overflow-check` で止まります（`--no-vacuity` では止まりません）。確認の上限は、時間でなく衝突の数ともとの検査の大きさなので、機械の速さで結果が変わることはありません。

## 6.7 時間の上限・ソルバー・証明書

### `--timeout`

`--timeout SEC` は、コマンドごとの SAT の時間の上限です（秒単位で、`0.5` のような小数も書けます）。既定は上限なしです。

上限に達したコマンドは、`status: "timeout"`（診断 E0902）で、終了コード 3 です。**反例が見つかったとも、ないと確かめられたとも言えません**。

反例・例を見つけたあとの後処理（自己検査・証人・部分式の値の評価）にも、同じ期限が効きます。期限に達したら、判定は変えず、省いた部分を除いた結果を返し、警告 `E0902` を付けます（4.15.1）。

```text
$ uso800 check perm.uso --timeout 0.001 --plain
# check StaffCannotReadSecret
タイムアウト
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（決着はついていません）
  [E0902] 時間の上限（0.001 秒）に達したため、決着がつきませんでした（反例が見つかったとも、見つからないと確かめられたとも言えません。調べたスコープは結果の bounds のとおりです）
```

`--timeout` は、`test`（テストごと）・`trace`・`testgen`・`simulate`・`enabled` にもあります。それぞれ、SAT を使う部分にだけ効きます。

### `--solver`

標準のソルバーは BatSat（純 Rust）です。`--solver cadical` で CaDiCaL に切り替えられます（[用語集: SAT ソルバー](glossary/05-internals.md#sat-solver)）。

CaDiCaL は feature `cadical` を付けてビルドしたときだけ使えます。入っていないビルドで選ぶと、終了コード 64 で、ビルドの案内が出ます。

```text
$ uso800 check perm.uso --solver cadical --plain
uso800 check: ソルバー「cadical」はこのビルドに入っていません（cargo build --features cadical でビルドしてください。いまは batsat を使えます）
使い方: uso800 check <file.uso> ……
```

CaDiCaL つきのビルドでは、同じ指定で BatSat のときと同じ反例（`違反: StaffCannotReadSecret`）が出て、終了コードは 1 です。
### `--certify`

`--certify` は、「反例なし」「例なし」（UNSAT）の**証明書**を作ります。ソルバーに渡した CNF が、本当に充足不能であることを、Lean の検査器で確かめます。CNF は SAT ソルバーが読む論理式の形（[用語集: CNF](glossary/05-internals.md#cnf)）で、充足不能は、どう値を決めても真にならないことです（[用語集: 証明書](glossary/06-proof.md#certificate)・[LRAT](glossary/06-proof.md#lrat)）。詳しくは [8 章](08-lean-certificate.md)です。

- `--certify`（か `--certify=native`）は、LRAT を Lean の検査器で確かめます。`--certify=kernel` は、Lean のカーネルの評価だけで確かめます（遅いので、小さい CNF 向けです）。
- CaDiCaL と Lean が要ります。CaDiCaL を入れていないビルドでは、終了コード 64 になります。
- `--certify-dir DIR` を付けると、CNF・LRAT・回路の書き出し（`.cnf`・`.lrat`・`.circuit`）を `DIR` に残します。
- `check` と `run` で使えます。`test`・`--fork`・`--new`・`--minimize`・`--maximize` とは組み合わせられません。
- 証明書が通らないときは、内部の誤りとして終了コード 70 になります。

```sh
uso800 check examples/order.uso --cmd ShippedIsFinal --certify
uso800 run   spec.uso --cmd 3 --certify=kernel --certify-dir proofs/ --json
```

CaDiCaL つきのビルドで `--certify` を付けて動かすと、こうなりました。題材は `order.uso` の `ShippedIsFinal` で、数字は環境で変わります。

```text
$ uso800 check order.uso --cmd ShippedIsFinal --certify
# check ShippedIsFinal
嘘は見つかりませんでした（Status 4・Item 2・Order 3・10 steps のスコープで）
  矛盾の原因: 遷移（action と stuttering）（order.uso:17）、assert ShippedIsFinal（order.uso:40）
  証明書つき！ 「この CNF は充足不能」をLean の検査器で確かめました（CNF 1 件: 1892 変数・13495 節）
    cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査
    しかも CNF が回路の Tseitin 変換と一致することも、別の実装（Lean）で確かめました（1/1 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Status 4・Item 2・Order 3・10 steps の有界の検査）
```

`--certify=kernel` は、この CNF には大きすぎて、`証明書は作りませんでした: カーネルの検査には大きすぎます（13495 節・LRAT 3590 行。上限は 3000 節・800 行）。……` と出ます。

終了コードは 0 で、`--json` の `certificate.status` は `skipped` です。上限は 3000 節・800 行で、この CNF は 13495 節・LRAT 3590 行でした。

環境変数 `USO800_KERNEL_MAX_CLAUSES`・`USO800_KERNEL_MAX_STEPS` で、上限を変えられます（0 は無制限）。

`--certify-dir proofs` を付けると、`proofs/` に `cmd0-0.cnf`・`cmd0-0.lrat`・`cmd0-0.circuit` ができます。反例が見つかった `check` に `--certify` を付けても、証明書は作らず、ふつうの反例の表示になります。信頼の根の読み方は [8 章](08-lean-certificate.md)を見てください。

## 6.8 test

### 書式

```text
uso800 test <file.uso> [--json] [--plain] [--solver batsat|cadical] [--timeout SEC]
uso800 test <file.uso> --against 参照.uso [--mutants N [--seed S]] [--json] [--plain] [--timeout SEC]
```

仕様に書いた `test expect`・`example`・`assert P is … Q`・性質の関係のテスト（`test suite`）を、すべて流します。選ぶオプションはありません。`--cmd`・`--all`・`--next` などを付けると、使い方の誤り（64）です（[用語集: テスト](glossary/02-language.md#test)）。

```text
$ uso800 test perm.uso
合格  adminReadsEverything  is theorem  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4
      矛盾の原因: invariant AdminHasAll（perm.uso:35）、test adminReadsEverything（perm.uso:52）
合格  cycleImpossible  is unsat  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4
      矛盾の原因: invariant NoRoleCycle（perm.uso:24）、test cycleImpossible（perm.uso:53）
テスト 2 件: 2 件が合格、0 件が不合格、0 件はおやすみ
```

`--plain` では、`PASS`・`FAIL`・`SKIP` の印と、`テスト: 2 件中 2 件合格, 0 件不合格, 0 件スキップ` の形になります。時間の上限で決着がつかなかったテストは、不合格ではなく**おやすみ**（`skipped`）になります。

`--json` の出力は `{ schema_version, tests: [...], suites }` です。テストごとに、`name`・`expect`・`outcome`（`pass`・`fail`・`skipped`）・`status`・`bounds` が付きます。

### 終了コード

| 結果 | 終了コード |
|---|---|
| すべて合格 | 0 |
| 不合格が 1 つでもある | 1 |
| おやすみがある | そのテストの `status` に対応する値（時間切れなら 3、未対応なら 2） |
| 仕様の誤り | 2 |

### オプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--against` | 参照の仕様のファイル | なし | テストを参照の仕様でも流して、結果が一致するかを調べる |
| `--mutants` | 1〜200 | なし | 参照の仕様の変異を N 個作って、テストが見つけるかを測る。`--against` と一緒に使う |
| `--seed` | 0 以上の整数 | 0 | 変異を選ぶ種。`--mutants` と一緒に使う |
| `--timeout` | 正の数（秒） | 上限なし | テスト 1 件ごとの SAT の時間の上限 |
| `--solver` | `batsat`・`cadical` | `batsat` | SAT ソルバー |
| `--json`・`--plain` | なし | | 結果 JSON・まじめな口調 |

### `--against`: 参照の仕様と比べる

`--against` は、**人が承認した参照の仕様**に対して、仕様に書いたテストを流します（[用語集: 参照の仕様に対するテスト](glossary/03-checking.md#against)）。草案は [grammar.md の 23 章](../spec/grammar.md) です。AI が書いた仕様が、承認された意図からずれていないかを、テストごとの証拠つきで見せます。

たとえば、`perm.uso` の `NoRoleCycle` の中身を、次のように「直接の親子だけ見る」弱い形に書き換えて、`perm-ai.uso` を作ります。元の `perm.uso` は参照にします。

```uso
invariant NoRoleCycle {
  no r: Role | r in r.parent  // 親子の直接の循環だけ見る
}
```

```text
$ uso800 test perm-ai.uso --against perm.uso
perm-ai.uso のテスト 2 件を、参照の仕様 perm.uso でも流してみました
一致  adminReadsEverything  is theorem  仕様: 合格 / 参照: 合格  (52:3)
食い違い  cycleImpossible  is unsat  仕様: 不合格 / 参照: 合格  (53:3)
      このテストの式について、仕様は参照が許さないインスタンスを許しています（仕様のほうが緩い）
      証拠（仕様の側で見つかったインスタンス。仕様の仕様で検算済み）:
          原子:
            Role   R0 R1
  ……
```

テストごとの判定（`verdict`）は、4 つです。

| 判定 | 意味 | 終了コード |
|---|---|---|
| `agree`（一致） | 両側で同じ結果 | 0 |
| `disagree`（食い違い） | 片方は通り、片方は通らない。証拠のインスタンスかトレースが付く | 1 |
| `inconclusive` | どちらかが決着しなかった（時間の上限・未対応） | 3 |
| `unresolved` | 参照の側で動かせない（テストが使う名前が参照にない、E0370 など） | 2 |

全体の終了コードは、いちばん大きい値です。参照の仕様自身に構文・型の誤りがあるときも 2 です。

### `--mutants`: テストの強さを測る

`--mutants N` を付けると、参照の仕様を小さく壊した変異を N 個まで作って、仕様のテストが見つけるかを測ります。参照で合格するテストのどれかが、変異した参照で不合格になれば、その変異を**殺した**と数えます。

```text
$ uso800 test perm-ai.uso --against perm.uso --mutants 5 --seed 1 --plain
……
mutation: seed 1, 30 candidates, tried 5, killed 1, survived 4 (score 20%)
survived mutants (not killed; may be equivalent):
  #1  perm.uso:20:10  sig Doc  multiplicity of field `level`: change `one` to `lone`
  #2  perm.uso:21:13  sig Doc  multiplicity of field `readable`: change `set` to `lone`
  ……
```

殺せなかった変異は、**意味が変わらない変異かもしれません**。uso800 は、等価かどうかを判定しません。生き残る変異があっても、終了コードは変わりません。

## 6.9 parse

### 書式

```text
uso800 parse <file.uso> [--json] [--plain]
```

構文解析と型検査だけを行います。検査は動かしません。エディタや CI で、「仕様が読めるか」だけを速く確かめたいときに使います。

```text
$ uso800 parse perm.uso
読めました！ 宣言 15 個・コマンド 2 個

$ uso800 parse perm.uso --plain
OK: 宣言 15, コマンド 2
```

誤りがあるときは、位置とコードつきで出ます。

```text
$ uso800 parse bad.uso
仕様が読めません（1 か所）
bad.uso:1:12: error[E0303]: 名前「B」が見つかりません
1 | sig A { f: B }
  |            ^
```

`--json` は `{ schema_version, ok, diagnostics }` の形で、MCP の `parse` ツールと同じです。診断には `code`・`severity`・`message`・`message_en`・`span`・`found` などが付きます。

### 終了コード

| 結果 | 終了コード |
|---|---|
| 読めた | 0 |
| 構文・型の誤りがある | 2 |
| ファイルを読めない・使い方の誤り | 64 |

## 6.10 eval

### 書式

```text
uso800 eval <file.uso> [--cmd 名前か番号] [--state N] [--expr 式 | --table 名前] [--inst-from FILE.json]... [--max-tuples N] [--json] [--plain]
```

コマンドを動かして、見つかった反例（`check`）か例（`run`）の**上で**、式を評価します。反例のどの値がうそなのかを、自分の式で確かめたいときに使います。

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--cmd` | 名前か番号 | 最初にインスタンスが見つかるコマンド | 評価の元にするコマンド。選んだコマンドに反例・例がないときは、あるコマンドの一覧（番号と名前）を案内する |
| `--state` | 状態の番号 | 0 | 時相のインスタンスで、評価する状態 |
| `--expr` | 式 | なし | 1 回だけ評価して終わる。なければ REPL になる |
| `--table` | 述語・関数の名前 | なし | 引数の組の全部とその値を表にする（[述語・関数の表](#述語関数の表--table)）。`--expr` とは一緒に使えない |
| `--inst-from` | JSON のファイル（複数回書ける） | なし | 外のデータの部分インスタンス。`{ sigs, fields }` の形か、`check`・`run` の結果 JSON そのもの（[3.13.1](03-language.md#3131-外のデータから読む--inst-from)） |
| `--max-tuples` | 1〜100000 | 200 | 式の値（集合）に出す組の数の上限。超えた分は省き、省いたことと上げ方を出す（[省かれたとき](#値が省かれたとき--max-tuples)） |
| `--json`・`--plain` | なし | | JSON・まじめな口調 |

### 1 回だけ評価する

```text
$ uso800 eval perm.uso --expr 'Role.grants' --plain
{P0, P1, P2, P3}

$ uso800 eval order.uso --cmd deadlock --state 1 --expr 'Order.status' --plain
[state 1] {Paid}
```

式の中で使える名前は、仕様の宣言（sig・フィールド・述語・関数）、原子の表示名（`S0`・`D0` など）、反例の証拠の名前、`inst`・`--inst-from` で名前をつけた原子（`a1` など）です。原子はバッククォートでも書けます（`` `a1.next ``、`` `S0 ``）。バッククォートは、仕様の名前とぶつかるときにも使えます。インスタンスにない名前を書くと、使える名前の一覧が出ます。証拠の名前とは、反例の表示に出る、`all s: …` の `s` や `d` のような量化された変数の名前です（[用語集: 量化子](glossary/02-language.md#quantifier)）。構文・型の誤りは、位置と修正案つきで出て、終了コード 2 になります。

```text
$ uso800 eval perm.uso --expr 'foo' --plain
エラー: 式に 1 件
  [E0303] 1:1  名前「foo」が見つかりません。もしかして `Doc`？
    foo
    ^^^
    修正案: `Doc` に直す（Doc）
```

`--plain`・REPL の表示（と `--json` の `display`）は、`inst` で名前をつけた原子を、その名前（`t1` など）で出します（ほかの原子の表示名とぶつかるときは `label`）。

`--json` は、`{ schema_version, ok, command, expr, state, type, value, display }` の形です。`value` は、`kind`（`bool`・`int`・`set`）・`count`・`tuples` などを持ちます。`inst`（`--inst-from` を含む）で名前をつけた原子が値に出てくるときは、`tuples` の原子に `inst_name`（`t1` など）が付きます（結果の `atoms[].inst_name` と同じです）。

### 評価するインスタンスがないとき

選んだコマンドが `unsat` などで、評価できる反例・例がないときは、終了コード 1 で、コマンドの一覧（`0: run Foo` の形）と「`--cmd` に名前か番号を渡す」案内を出します。`--json` では `commands`（`index`・`kind`・`name`）と `hint` が付きます。インスタンスがない理由が上限超過（`E0901`）や時間切れ（`E0902`）のときは、その理由（原子の数・項数・積と上限・項数が最大の関係・対処）を「理由:」の行に出します。`--json` では `errors[0].message` に入れ、結果の `diagnostics`（`E0901` など）も付けます。MCP の `eval` も、`check` の結果にある同じ理由を `errors[0].message` に足します（Round 57）。`--cmd` を省いたときの選び方（最初にインスタンスが見つかったコマンド）は変わりません。評価のためだけに `run { some X } for 3` のようなコマンドを足してもかまいません。

### 値が省かれたとき（`--max-tuples`）

集合の値は、既定で 200 組までしか出しません（大きな集合で画面があふれないようにするためです）。超えたときは、黙って切らずに、全部で何組あるか・省いた数・上げ方を出します。

```text
$ uso800 eval big.uso --expr 'A' --plain
{A0, A1, A2, ……, A199, …（あと 50 個）}
注意: 値は全部で 250 組ありますが、200 組で省きました（あと 50 組）。全部見るには --max-tuples 250 以上を付けてください（最大 100000）
```

`--max-tuples N` で上限を変えます。1 から 100000 までで、この外の値は使い方の誤りになり、終了コードは 64 です。`--json` には、いつも `max_tuples`（使った上限）が入り、省いたときは `value.truncated: true`・`value.count`（全部の組の数）・`value.omitted` と、案内の文 `hint` が入ります。MCP の `eval` は、同じ上限を `limits.max_tuples`（既定 400）で決めます。

### 述語・関数の表（`--table`）

静的な述語・関数が、引数の組のすべてでどんな値になるかを、1 回の呼び出しで表にします。引数の定義域の原子を全部試すので、自分で式を 1 つずつ評価しなくて済みます。

```text
$ uso800 eval examples/design/deps.uso --table mayImport --plain
pred mayImport: 16 行（真 10）
from   | to     | 値
Ui     | Ui     | true
Ui     | App    | true
Ui     | Domain | true
Ui     | Infra  | true
App    | Ui     | false
App    | App    | true
……
Infra  | Domain | false
Infra  | Infra  | true
```

- 引数の定義域は、宣言した定義域の式（`from: Layer` の `Layer`）を評価した原子です。引数が `one`（既定）のものだけ扱えます。`set`・`lone`・`some`・`seq` の引数は、組の数が爆発するので「表にできません」と出て、終了コードは 2 です。組の数の上限は 10000 です
- インスタンスは、`--cmd` で選んだコマンドのもの（`--inst-from` を付ければ、その部分インスタンスの上）です。`--cmd` がなければ、仕様の最後に `run { } for K` を足して使います。K は 1 から 4 までで、最初にインスタンスが見つかった K を使います。`enum` だけを引数にとる述語なら、どのインスタンスでも同じ表になります
- 述語は真偽値、関数は値（`{IsDoc, IsSrc}` など）が右端の列に入ります。引数のない述語は 1 行です
- `--json` は `{ schema_version, ok, command, state, table: { name, kind, params, count, true_count, rows } }` の形です。`rows[]` は `{ args, value }` です。名前がない・表にできないときは `ok: false` で、`errors[]` に理由が入ります
- 時相の仕様では `--state N` の状態の上で評価します
- 関数の値（集合）が `--max-tuples` を超えた行があると、表の終わりに「省いた行が N 行あります」と出ます。`--json` の `table` には `max_tuples` と `truncated_rows`（省いた行の数）が入ります

### REPL

`--expr` を省くと、標準入力から 1 行ずつ式を読む REPL になります。端末では `uso800> ` というプロンプトが出ます。

| 入力 | 働き |
|---|---|
| 式 | 評価して、`式 = 値` を出す |
| `:state N` | 評価する状態を N にする（時相のインスタンス） |
| `:help` | ヘルプを出す |
| `:quit`（`:q`） | 終わる |

```text
$ printf 'Order.status\n:state 1\nOrder.status\no.status\n:quit\n' | uso800 eval order.uso --cmd deadlock
反例の上で式を評価します（deadlock）。:help でヘルプ、:quit で終わります
[state 0] Order.status = {Unpaid}
state 1 で評価します
[state 1] Order.status = {Paid}
その式は読めません（1 か所）
  [E0303] 1:1  名前「o」が見つかりません
    o.status
    ^
```

存在しない状態を指定すると、`state 5 はありません（0 から 2 まで）` と出ます。時相でない仕様の状態は 0 だけです。

### 終了コード

| 結果 | 終了コード |
|---|---|
| 評価できた | 0 |
| 評価するインスタンスがない（反例なし・例なし） | 1 |
| 仕様の誤り、式の誤り（REPL では、誤りの式が 1 つでもあれば） | 2 |
| 使い方の誤り（コマンドが見つからないなど） | 64 |

## 6.11 dot

### 書式

```text
uso800 dot <result.json | -> [--index N] [--state N] [--theme FILE] [--project SIG[=ATOM]]... [--dark] [--plain]
```

結果 JSON（`check`・`run` の `--json`）から、Graphviz の DOT を標準出力に出します。結果 JSON を読むだけで、仕様や SAT には触れません。入力が `-` なら、標準入力から読みます。`--plain` は、ほかのコマンドと同じ形で呼べるように受け付けますが、何も変えません（出力は DOT だけです）。

構造のインスタンスは、原子をノード、関係を矢印にします。トレースは、`--state N` の状態の原子と関係を描き、前の状態から変わった関係を赤の太線にします。

```sh
uso800 check perm.uso --json > perm.json
uso800 dot perm.json > perm.dot
dot -Tsvg perm.dot -o perm.svg      # Graphviz（dot コマンド）は別に入れる
```

この環境には Graphviz の `dot` コマンドがなかったので、`uso800 dot` が出す DOT のテキストまでを確かめました。

```text
$ uso800 dot perm.json
digraph uso800 {
  label="check StaffCannotReadSecret (violation)";
  labelloc=t;
  rankdir=LR;
  ……
  "Perm$0" [label="P0\nPerm", shape=box, style="rounded,filled", fillcolor="#cfe2ff"];
  ……
  "Role$0" -> "Perm$1" [label="grants"];
  ……
}
```

### オプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--index` | 0 以上の整数 | 0 | 結果 JSON が配列のとき、何番目の結果を描くか |
| `--state` | 0 以上の整数 | 0 | トレースの何番目の状態を描くか |
| `--theme` | テーマの JSON ファイル | なし | sig の色・形・表示名・隠す、フィールドを辺にするか属性にするか、など |
| `--project` | `Sig` か `Sig=Atom`（何度でも書ける。同じ sig は 1 回） | なし | sig の原子ごとに図を分け、その原子を含む組だけを見せる（射影） |
| `--dark` | なし | 付けない | 暗い背景向けの色にする |

`--index` は、`--next` で複数の結果を出した配列や、`check` を複数動かした配列から 1 つを選ぶためのものです。

`--all --json` のオブジェクト（`summary` と `results`）も渡せます。`results` の配列は、複数の結果の配列と同じに読みます。そのため、`jq` で取り出さなくても、`--index` で何番目かを選べます。反例・例のない結果（`status` が `ok` など）を選ぶと、終了コード 2 です。

テーマの JSON は、ブラウザ版の「図の設定」と同じ形です（[9 章](09-web-plugin.md)）。たとえば、`Doc` を `文書` と呼んで、`grants` の矢印を隠すテーマはこう書きます。

```json
{ "version": 1, "sigs": { "Doc": { "color": "c2", "name": "文書" } }, "fields": { "grants": { "hide": true } } }
```

テーマの誤りはエラーに、知らないキーは警告になります（綴りの間違いに気づけるように）。

存在しない状態や原子を指定すると、理由つきで終了コード 2 になります。

```text
$ uso800 check order.uso --cmd EveryOrderShips --json | uso800 dot - --state 9
uso800 dot: --state 9 の状態がありません（状態は 0〜0 です）
```

### 終了コード

| 結果 | 終了コード |
|---|---|
| DOT を出せた | 0 |
| 図にできない（反例・例のない結果、JSON として読めない、存在しない `--state` など） | 2 |
| 使い方の誤り（ファイルを読めない、知らないオプション） | 64 |

## 6.12 trace と itf

### trace の書式

```text
uso800 trace <file.uso> <log.json | -> [--json] [--plain] [--next M] [--timeout SEC] [--max-events N] [--max-search N] [--max-assignments N]
uso800 trace <file.uso> --itf <trace.itf.json> [--map map.json] [--json] [--plain]
```

実装が出したログ（トレース）が、仕様で許される動きかを調べます（[用語集: トレースの検査](glossary/07-conformance.md#trace-check)・[ログ](glossary/07-conformance.md#log)）。ログの形・意味・限界は [7 章](07-conformance.md)にあります。ログが `-` なら、標準入力から読みます。

```text
$ uso800 trace order.uso order-ok.json
実装は仕様どおりに動いています（状態 5 個・遷移 4 個を調べました）
調べたもの: 状態 5 個・遷移 4 個・init 1 個・invariant 0 個（ログの action 指定つき）
調べていないこと: 活性（eventually・until など「いつか起きる」）は調べません。ログは有限なので確かめられません
```

仕様とずれているときは、最初のずれの場所と、action ごとに合わない理由が出ます。

```text
$ uso800 trace order.uso order-bad.json
実装の嘘はっけん！ 状態 2 → 3 は仕様で許されません
  遷移 2→3: 仕様のどの action（stuttering を含む）でも説明できません。もっとも近い cancel[o = o1]: ガードが偽です: `o.status in Unpaid + Paid`
  このとき変わった値:
    - status: o1 -> Shipped
    + status: o1 -> Cancelled
  action ごとに、合わない理由:
    ……
  このあとにも 1 件のずれがあります:
    ……
```

JSON として読めないログも、同じ形の結果（`invalid_log`、診断 E0701）で返ります。

### trace のオプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--itf` | ITF のファイル | なし | ログの代わりに ITF（Quint・Apalache のトレース）を読む。このとき、位置引数は仕様だけにする |
| `--map` | 写像のファイル | なし | ITF の変数・値を仕様に対応させる。`--itf` と一緒に使う |
| `--next` | 1〜100 | なし | 部分ログ（`null`・`unobserved`）の欠けた値の埋め方を、M 通りまで列挙する |
| `--timeout` | 正の数（秒） | 上限なし | 未知を含むログを SAT で調べるときの時間の上限 |
| `--max-events` | 整数 | 100 | 並行・分散のログ（`nodes`）の出来事の数の上限 |
| `--max-search` | 整数 | 20000 | 並行・分散のログで、並べ方の探索の回数の上限 |
| `--max-assignments` | 1〜4294967295 | 1048576（2^20） | 1 つの遷移で試す引数の組の数の上限。超えると、総当たりの前に `resource_limit`（`E0903`・終了コード 3）で断る。ログの `actions` に引数を全部書いた遷移は 1 組なので、関わらない（[7.3 節](07-conformance.md#引数の組の上限--max-assignments)） |
| `--json`・`--plain` | なし | | JSON・まじめな口調 |

部分ログに `--next` を付けると、埋め方を列挙します（[用語集: 部分ログ](glossary/07-conformance.md#partial-log)）。

```text
$ uso800 trace order.uso order-partial-ok.json --next 3 --plain
適合: ログは仕様で許されます（状態 5 個・遷移 4 個を調べました）
  記録されていない値を 6 個埋めると仕様どおりになります（埋め方は 1 通りとは限りません。ほかの埋め方もあります）
  記録されていない値の埋め方を 2 通り見つけました（これで全部です）
  埋め方 1/2:
    ……
  埋め方 2/2:
    ……
```

[案] `--next` の列挙の途中で時間切れになったときの終了コードは、見つけた分を出して 0 です。CI で使うなら 3 にしたほうがよいかもしれません。決めるのは、困る人が出てからです（r25-002）。

### trace の終了コード

| 結果 | 終了コード |
|---|---|
| ずれなし（`conforms`） | 0 |
| ずれあり（`diverges`） | 1 |
| 仕様かログの誤り、まだ対応していない形 | 2 |
| 上限（`resource_limit`、`timeout`） | 3 |
| 使い方の誤り（ファイルが読めないなど） | 64 |
| 内部エラー | 70 |

### itf: ログと ITF を相互に変換する

```text
uso800 itf export <file.uso> <log.json> [--out FILE] [--plain]
uso800 itf import <file.uso> <trace.itf.json> [--map map.json] [--out FILE] [--plain]
```

`export` は、ログを ITF にします。`import` は、ITF をログにします。`trace --itf` が内部でやる変換を、ファイルとして見られます（変換の表は [7 章](07-conformance.md)）。

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--out` | ファイル | 標準出力 | 変換の結果の書き込み先 |
| `--map` | 写像のファイル | なし | ITF の変数・値の対応。`import` だけで使う |
| `--plain` | なし | なし | 受け付けるだけで、何も変えない（出力は JSON だけ） |

```sh
uso800 itf export order.uso order-ok.json --out ok.itf.json
uso800 itf import order.uso ok.itf.json --out back.json
uso800 trace order.uso back.json --plain    # 適合: ログは仕様で許されます（状態 5 個・遷移 4 個を調べました）
```

変換できたら終了コード 0、仕様・ログ・ITF・写像の誤りは 2、使い方の誤りは 64 です。`--json` と `--plain` はありません。

## 6.13 testgen

### 書式

```text
uso800 testgen <file.uso> [--count N] [--steps K] [--scope N] [--bits N] [--rejects M]
                          [--cover 操作[,操作…]] [--single-term] [--format json|itf|trace] [--out FILE または DIR] [--timeout SEC] [--json] [--plain]
```

仕様から、実装に流すテストケースを作ります（[用語集: testgen](glossary/07-conformance.md#testgen)）。ケースは、`uso800 trace` が読むログと同じ形です。**受け入れるべき**ケース（accept）と、**拒むべき**ケース（reject）があります。

```text
$ uso800 testgen order.uso --count 2 --steps 3 --scope 2 --rejects 1 --plain
テストケース: accept 2 件・reject 4 件（状態遷移の仕様）
  accept-1     trace     状態 3 個: cancel[o=Order$0] → refund[o=Order$0]
  accept-2     trace     状態 3 個: cancel[o=Order$0] → pay[o=Order$1]
  reject-1     step      accept-1 の状態 1（cancel[o=Order$0] のあと）: status={Order$0→Cancelled} で pay[o=Order$0] は拒む [偽のガード: o.status = Unpaid]
  ……
スコープ: Status 4, Item 2, Order 2、長さ 3 状態、accept は最大 2 件（上限で止めたので、ほかにもあるかもしれません）
```

構造だけの仕様（`action` がない仕様）では、accept は制約を満たすインスタンス、reject は `invariant` を 1 つだけ破るインスタンスになります。

### オプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--count` | 1 以上 | 3 | accept のケースの数の上限 |
| `--steps` | 1 以上 | 4 | トレースの長さ（状態の数） |
| `--scope` | 1 以上 | 2 | 最上位の sig ごとの原子の数の上限 |
| `--bits` | 1 以上 | 4 | 整数のビット幅 |
| `--rejects` | 0 以上 | 2 | action ごとの reject（拒むべき遷移）の数の上限。ガードの項ごとに 1 つずつ選ぶ |
| `--single-term` | なし | | reject を、ガードの項のうちちょうど 1 つだけが偽のものだけにする |
| `--cover` | 操作の名前（`,` でつなぐ。何度でも書ける） | なし | accept のトレースが、指定した操作を必ず含むようにする（状態遷移の仕様だけ） |
| `--format` | `json`・`itf`・`trace` | `json` | 出力の形。`itf` は、ケースごとの ITF を出す。`trace` は、ケースを `run --json` の `trace` と同じ形で出す（状態遷移の仕様だけ） |
| `--out` | ファイルかディレクトリ | 標準出力 | `json` ならファイル、`itf` ならケースごとの `ID.itf.json` を書くディレクトリ |
| `--timeout` | 正の数（秒） | 上限なし | 生成全体の SAT の時間の上限 |
| `--json`・`--plain` | なし | | JSON・まじめな口調 |

状態遷移の仕様では、出力の最後に**網羅の表**が付きます。accept のトレースの中に、操作が何回出たかを操作ごとに数えた表です。いつでも起こせる操作に偏って、ある操作がどのトレースにも出ないことを見つけられます。`--cover` で操作を指定すると、accept のトレースはどれも、その操作を 1 回は含みます。

```text
$ uso800 testgen order.uso --count 1 --steps 4 --scope 2 --rejects 0 --cover cancel,refund --plain
テストケース: accept 1 件・reject 0 件（状態遷移の仕様）
  accept-1     trace     状態 4 個: cancel[o=Order$1] → refund[o=Order$1] → cancel[o=Order$0]
網羅の表（accept のトレース 1 本の中の、操作ごとの出現）:
  pay     延べ   0 回・ 0 本に出現
  ship    延べ   0 回・ 0 本に出現
  cancel  延べ   2 回・ 1 本に出現  （--cover）
  refund  延べ   1 回・ 1 本に出現  （--cover）
スコープ: Status 4, Item 2, Order 2、長さ 4 状態、accept は最大 1 件（上限で止めたので、ほかにもあるかもしれません）
```

accept のトレースは、操作の列が互いに違うものから先に選びます。網羅の表の最後に「操作の列の違い」の行が付き、トレースが何通りの列か・2 本ずつの違う位置の数（最小・平均）が分かります。

reject は、**ガードの項ごとに 1 つずつ**選びます。ガードの項のうち 1 つだけが偽（ほかは真）の操作を、項ごとに順に選ぶので、「ほかの条件は満たしているのに、この条件だけ満たさない」という、実装のガードを 1 つずつ試すケースになります。結果の最後に、項ごとの表が付きます。このスコープでは偽にできない項（ほかの項や `invariant` から必ず成り立つもの）は、そう書きます。`--single-term` を付けると、1 項だけ偽のケースだけを出します。

`--steps` が足りなくて、指定した操作を含むトレースが作れないときは、警告 `E0381` が付いて、status は `unsat` です。操作の名前が仕様にないときは、`E0380` で終了コード 64 です。

結果は有界です（`--scope`・`--steps`・`--count` のスコープの中です）。`--format itf --out DIR` なら、`DIR` の中にケースごとの ITF を書きます。そして `ITF を 9 件、… に書きました` の形のメッセージを出します。9 は書いたケースの数です。

```text
$ uso800 testgen order.uso --count 1 --format itf --out cases.itf.json
ITF を 9 件、cases.itf.json に書きました（<id>.itf.json。`uso800 trace --itf` で読めます）
```

`cases.itf.json` はディレクトリで、中に `accept-1.itf.json`・`reject-1.itf.json` などができます。`--out` を省くと、ITF の配列を標準出力に出します。

### 終了コード

| 結果 | 終了コード |
|---|---|
| ケースを出せた | 0 |
| スコープの中に accept のケースがない（仕様が矛盾している） | 1 |
| 仕様の誤り・未対応 | 2 |
| 上限（ケースを 1 つも出せずに時間切れ） | 3 |
| 使い方の誤り | 64 |
| 内部エラー | 70 |

accept の数え上げの途中で時間切れになったときは、出せた分を出して 0 です。結果の `bounds.timed_out` が `true`、`bounds.exhausted` が `false` になり、警告 E0902 が付きます。

## 6.14 simulate

### 書式

```text
uso800 simulate <file.uso> [--runs N] [--steps M] [--seed S] [--scope N] [--bits N] [--invariants claim|assume]
                           [--assert 名前]... [--observe 式]... [--out FILE] [--cases FILE] [--rejects K]
                           [--cover 操作[,操作…]] [--weight 操作=N]... [--timeout SEC] [--json] [--plain]
```

仕様を**ランダムにたどります**。次の手順で進めます。

1. 初期状態を SAT で選びます。
2. 起こせる操作をランダムに 1 つ選んで、進めます。
3. 遷移のたびに、`invariant` と `assert always P` が破れていないかを、式の値を計算する部分（評価器）で見ます。

詳しくは [用語集: simulate](glossary/07-conformance.md#simulate) を見てください。この方法は、長いトレースでだけ破れる性質を探すのに向きます。

乱択なので、**見つからなくても、成り立つとは言えません**。結果の `bounds.complete` は、いつも `false` です。

`sim.uso` は、`order.uso` の先頭 38 行に「キャンセルされる注文はない」というわざと嘘の表明を足したものです。

```text
$ uso800 simulate sim.uso --plain --out sim-log.json
反例: トレース 1（種 5206558337466748783）の状態 1 で、表明 NeverCancelled の `always` の中身が偽になりました
  操作の列（1 回）: cancel[o=Order$1]
  再現: uso800 simulate sim.uso --seed 5206558337466748783 --runs 1 --steps 30 --scope 3
  トレースは --out FILE で書き出せます（uso800 trace に渡せるログの形）
調べたこと: トレース 2 本（頼んだのは 20）・操作 延べ 1 回（1 本あたり 0〜1、上限 30）・状態 延べ 3（重複を除くと 3）
  ……
スコープ: Status 4, Item 3, Order 3、種 1（乱数 splitmix64）。乱択の結果です。反例が見つからなくても、性質が成り立つとは言えません（……）
```

`--out` に書いたログは、そのまま `uso800 trace` に渡せます。`再現:` の行をそのまま打つと、同じ反例が出ます。

### オプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--runs` | 1 以上 | 20 | 作るトレースの本数 |
| `--steps` | 1 以上 | 30 | トレース 1 本の操作の回数の上限（状態は最大 N+1 個） |
| `--seed` | 0 以上の整数 | 1 | 乱数の種。同じ種・同じ指定なら同じ結果 |
| `--scope` | 1 以上 | 3 | 最上位の sig ごとの原子の数の上限 |
| `--bits` | 1 以上 | 4 | 整数のビット幅 |
| `--invariants` | `claim`・`assume` | `claim` | `claim` は、次の状態に `invariant` を課さず、破れたら反例にする。`assume` は課して、破る操作は進めない |
| `--assert` | 表明の名前（何度でも書ける） | `always P` の形のものすべて | 調べる表明 |
| `--observe` | 真偽値の式（何度でも書ける） | なし | 成り立つ状態に着いたトレースの数を数える |
| `--out` | ファイル | なし | 反例のトレースを、`trace` に渡せるログとして書き出す |
| `--cases` | ファイル | なし | たどったトレースを、`testgen` と同じ形のケースとして書き出す |
| `--rejects` | 0 以上 | 0 | `--cases` に添える reject の数（トレース 1 本あたり） |
| `--cases-format` | `log`・`trace` | `log` | `--cases` のケースの形。`trace` は `run --json` の `trace` と同じ形 |
| `--cover` | 操作の名前（`,` でつなぐ。何度でも書ける） | なし | トレースに、まだ出ていない指定の操作を先に選ばせる。`--cases` には、指定の操作をすべて含むトレースだけを書く |
| `--weight` | `操作=N`（N は 0 以上の整数。何度でも書ける） | すべて 1 | 操作を選ぶ重み。0 はその操作を選ばない |
| `--timeout` | 正の数（秒） | 上限なし | 全体の SAT の時間の上限。達したら `timeout`（結果は出さない） |
| `--json`・`--plain` | なし | | JSON・まじめな口調 |

出力には、操作ごとの**網羅の表**が付きます。延べ回数と、その操作を含むトレースの本数を数えた表です。いつでも起こせる操作（描き直しなど）があると、乱択のトレースがそこに偏って、深い操作が数えるほどしか出ません。`--weight 操作=N` で重みを変えるか、`--cover` で指定した操作を先に選ばせると、偏りが和らぎます。

```text
$ uso800 simulate order.uso --runs 20 --steps 8 --cover refund --weight pay=2 --plain
……
  網羅の表（操作ごとの、延べ回数・出現したトレースの本数）:
    pay     延べ   18 回・ 12 本に出現（重み 2）
    ship    延べ   13 回・ 10 本に出現
    cancel  延べ   12 回・  9 本に出現
    refund  延べ   12 回・  9 本に出現（--cover）
  --cover（refund）をすべて含んだトレース: 9 本
……
```

指定した操作をすべて含むトレースが 1 本もなければ、警告 `E0381` が付きます（`--steps` か `--runs` を増やします）。`--cover` と `--weight` を付けなければ、乱数の使い方はこれまでと同じで、同じ種なら同じ結果です。操作の名前が仕様にないときは、`E0380` で終了コード 64 です。

`--observe` の式が真偽値でないときは、終了コード 2 です。

```text
$ uso800 simulate order.uso --observe 'Order.status'
uso800 simulate: --observe の式 `Order.status` が読めません:
  [E0301] 観測の式は真偽値の式でなければなりません
```

シミュレーションで調べない表明が 2 種類あります。`always P` の形でない表明（活性など）と、`P` が未来の演算子を含む表明です。未来の演算子は、`always`・`eventually`・`after`・`until`・`releases`・`'`・操作の発生です。理由は `飛ばした:` の行に出ます。`order.uso` の `ShippedIsFinal` も飛ばします。

### 終了コード

| 結果 | 終了コード |
|---|---|
| 反例が見つからなかった（スコープの中で。成り立つとは言えない） | 0 |
| 反例あり、またはスコープの中に初期状態がない | 1 |
| 仕様の誤り・未対応、`--observe` の式の誤り | 2 |
| 上限（時間） | 3 |
| 使い方の誤り | 64 |
| 内部エラー | 70 |

## 6.15 enabled

### 書式

```text
uso800 enabled <file.uso> (--cmd 名前か番号 [--state N] | --log LOG.json [--step K]) [--body] [--timeout SEC] [--json] [--plain]
```

ある状態で、**どの操作がどの引数で起こせるか**を数えます（[用語集: enabled](glossary/07-conformance.md#enabled)）。状態は、コマンドの反例・例の状態（`--cmd` と `--state`）か、実装のログの状態（`--log` と `--step`）から取ります。`--cmd` と `--log` は、どちらか 1 つだけ指定します。

```text
$ uso800 enabled order.uso --log order-ok.json --step 1 --plain
状態 1 で有効な操作: 4 件（引数の組）
  o pay: 1 通り
      pay[o = o2]
  o ship: 1 通り
      ship[o = o1]
  o cancel: 2 通り
      cancel[o = o1]
      cancel[o = o2]
  x refund: 0 通り
  ガード（本体のうち `'`・時相を含まない連言）だけを見た数え上げです。ガードを満たしても、本体を満たす次の状態があるとは限りません
```

`--json` の `tool.solver` は、`--cmd` のとき `batsat`、`--log` のとき `none` です。`--log` は SAT を使わないためで、`--body` を付けると `batsat` になります。

数えるのは**ガードだけ**です。本体の更新や構造の制約まで満たす次の状態があるとは限りません。注意書きが、いつも最後に付きます。

`--body` を付けると、SAT でも調べます。ガードを満たす組ごとに、本体（起きたあとの状態の決め方）・フレーム（書かれていない値は変わらない決まり、[用語集](glossary/04-temporal.md#frame)）・構造の制約を満たす次の状態があるかを見ます。ガードは真なのに実行できない操作（本体が矛盾している疑い）が見つかります。

### オプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--cmd` | 名前か番号 | なし | コマンドを動かして、その反例・例の状態を使う |
| `--state` | 0 以上の整数 | 0 | `--cmd` のインスタンスの状態の番号 |
| `--log` | ログのファイル | なし | 実装のログの状態を使う |
| `--step` | 0 以上の整数 | 0 | `--log` の状態の番号 |
| `--body` | なし | 付けない | 本体まで満たす次の状態があるかも調べる |
| `--timeout` | 正の数（秒） | 上限なし | SAT を使う部分の時間の上限 |
| `--json`・`--plain` | なし | | JSON・まじめな口調 |

### 終了コード

| 結果 | 終了コード |
|---|---|
| 数えた | 0 |
| 状態を取れない（反例・例がない） | 1 |
| 仕様の誤り・未対応 | 2 |
| 上限（時間） | 3 |
| 使い方の誤り（`--cmd` も `--log` もない、存在しない `--step` など） | 64 |
| 内部エラー | 70 |

## 6.16 lean

### 書式

```text
uso800 lean <file.uso> [--out DIR] [--module NAME] [--no-results] [--plain]
```

仕様と、検査で見つけた反例・例を、Lean 4 のコードに書き出します（[用語集: Lean への書き出し](glossary/06-proof.md#export)）。表明は `sorry` つきの定理に、見つけた反例・例は `decide` で検算できる `example` になります。書き出しの意味と、Lean での証明のしかたは [8 章](08-lean-certificate.md)にあります。

```text
$ uso800 lean perm.uso --out lean-out
嘘八百を Lean に書き出しました: lean-out/Perm.lean
  定理 2 個（sorry つき）・反例と例 2 個（decide で検算）・反例ありで定理にしなかったもの 1 個
```

### オプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--out` | ディレクトリ | 標準出力にコードを出す | 書き出し先。モジュール名の `.` をディレクトリの区切りにして、`DIR/Foo/Bar.lean` に書く |
| `--module` | Lean のモジュール名（`Examples.Perm` の形） | ファイル名から作る（`perm.uso` なら `Perm`） | モジュール名 |
| `--no-results` | なし | 付けない | コマンドを動かさず、事前検査の結果を書き出しに含めない（速い） |
| `--plain` | なし | 付けない | まじめな口調 |

`--out` を省くと、Lean のコードを標準出力に出します。`--module Foo.Bar --out lean-out3` なら、`lean-out3/Foo/Bar.lean` に書きます。

まだ Lean に書き出せない形の仕様は、E06xx の診断つきで終了コード 2 になります。`inst` つきのコマンド・テストは書き出しません（警告 E0614）。

### 終了コード

| 結果 | 終了コード |
|---|---|
| 書き出せた | 0 |
| 仕様の誤り、まだ書き出せない形 | 2 |
| 使い方の誤り（書き込めない、モジュール名が使えないなど） | 64 |

## 6.17 req check

### 書式

```text
uso800 req check <X.requirements.md> [<X.uso>] [--json] [--plain]
```

要件ファイル（仕様の隣の `X.requirements.md`）の `## 要件` の下の表を読み、仕様の宣言と突き合わせます。要件の書き方は [`docs/spec/requirements.md`](../spec/requirements.md) にあります。**SAT は使いません**。表明が成り立つかどうかは、`uso800 check` の仕事です。

`X.uso` を省くと、要件ファイルの名前から決めます（`order.requirements.md` なら、同じフォルダの `order.uso`）。名前がその形でないときは、仕様を指定してください。

要件の表は、次の列をこの順に持ちます。

| 列 | 中身 |
|---|---|
| `ID` | `REQ-` で始まる名前（`REQ-ORD-01`）。ファイルの中で重ならない |
| `要件` | 日本語の文。決まっていない要件は、先頭に `[案]` を付ける |
| `種類` | `構造`・`操作`・`安全性`・`活性`・`仮定` のどれか |
| `仕様` | その要件を書いた宣言の名前（`,` で複数）。`fair 名前` は、公平性を付けた操作 |
| `例` | 満たす例・破る例の名前（`run 名前`・`test 名前`・`example 名前`）。空でもよい（注意になる） |
| `観測` | 実装のログに出す値（自由な文）。`操作` の要件では、空だと注意になる |

リポジトリの `examples/order.requirements.md` を、`order.uso` と突き合わせた例です（出力は長いので、注意の行を省きました）。

```text
$ uso800 req check order.requirements.md
order.requirements.md:21: warning[E1006]: REQ-ORD-09: 活性の要件ですが、仕様に公平性の仮定（`fair action`）が 1 つもありません。何も起きないまま続く実行があるので、「いつか起こる」は成り立たないかもしれません
……
要件 9 件、仕様とぴったり対応しています！（注意 10 件）

$ uso800 req check order.requirements.md --plain | tail -1
OK: 要件 9 件、エラー 0 件、注意 10 件
```

先頭の BOM（Windows のエディタが付けることがあります）は読み飛ばします。表の区切りは半角の `|` で、全角の `｜` は区切りになりません。`[案]` も半角のものだけです。

名前を打ち間違えたり、種類と宣言が合わなかったりすると、エラーになります。

```text
$ uso800 req check bad.requirements.md bad.uso
……
bad.requirements.md:6: error[E1004]: REQ-ORD-02: 「仕様」の名前「ShippedFinal」が、仕様の中にありません
……
bad.requirements.md:7: error[E1005]: REQ-ORD-03: 種類「安全性」の要件には、「仕様」の列に`assert` の名前 1 つ以上が必要です（書いてある名前は、どれも合いません）
……
要件 3 件と仕様のあいだに、食い違いが 2 か所あります（注意 5 件）
```

問題の番号（E1001〜E1012）は [5.6.11](05-results.md#5611-e10xx-要件の突き合わせ) にあります。仕様そのものの誤り（構文・型）は、ふつうの診断（E00xx〜E08xx）で出て、突き合わせはしません。

`--json` は、`{ schema_version, ok, requirements, issues, diagnostics }` の形です。形は [5.2.12](05-results.md#5212-そのほかのコマンドの結果) にあります。MCP の `req_check` ツールも、同じ形を返します。

### オプション

| オプション | 働き |
|---|---|
| `--json` | 結果を JSON で出す（常にまじめな文言） |
| `--plain` | まじめな口調で出す（診断と終了コードは同じ） |

### 終了コード

| 結果 | 終了コード |
|---|---|
| 対応にエラーなし（注意はあってよい） | 0 |
| 対応のエラーあり（E1002〜E1005） | 1 |
| 仕様の誤り（構文・型）、要件ファイルが読めない・表がない（E1001） | 2 |
| 使い方の誤り（仕様のファイルを読めない・決められないを含む） | 64 |

## 6.18 diff

### 書式

```text
uso800 diff <before.uso> <after.uso> [--json] [--plain]
```

2 つの仕様の `assert`・`invariant`・`init` を名前ごとに比べ、追加・削除・変更を出します。変更されたものは、既定のスコープで SAT により分類します。分類は「同じ」「強くなった」「弱くなった」「どちらでもない」です。

MCP の `diff_spec`（[6.22](#622-mcp-のツール)）と同じ比較です。`--json` の形も同じで、`{ schema_version, ok, diagnostics, summary, items }` です。

`order.uso` から、`ShippedIsFinal` とその `check` を消した版と比べました。

```text
$ uso800 diff order.uso order-less.uso --plain
removed assert ShippedIsFinal (要承認: assertion_removed)
  表明が消えました。検証する性質が減っています
要承認: 追加 0・削除 1・変更 0・変更なし 2。検証を弱めるおそれがあります
$ echo $?
1
```

`init` から条件を 1 つ減らした版では、`changed init init [weaker]` と出ます。仮定を弱めても、承認は要りません（弱めた仮定は、許される状態が増えるだけで、検査する性質は減らないため）。ふだんの口調では、まとめの行が「検証が弱まっているかもしれません。人の目で確かめてください」のように変わります。

### オプション

| オプション | 働き |
|---|---|
| `--json` | 結果を JSON で出す |
| `--plain` | まじめな口調で出す |

### 終了コード

| 結果 | 終了コード |
|---|---|
| 承認が要る変更なし | 0 |
| 承認が要る変更あり（`summary.needs_approval: true`。表明の削除・弱化、仮定の追加・強化） | 1 |
| どちらかの仕様に誤りがある（診断に `（before）`・`（after）` が付く） | 2 |
| 使い方の誤り（ファイルを読めないなど） | 64 |

## 6.19 formalize

要件の文を式にする（形式化する）ところを手伝う、3 つのサブコマンドです。決まりの全体は [`docs/spec/formalize.md`](../spec/formalize.md) にあります。流れと使い方は [12 章の 12.8](12-requirements-to-proof.md#128-形式化の手助け) にあります。

### 書式

```text
uso800 formalize compare <file.uso> [NAME ...] [--formula EXPR ...] [--for SCOPE] [--timeout SEC] [--json] [--plain]
uso800 formalize draft   <X.requirements.md> [<X.uso>] [--out FILE] [--json] [--plain]
uso800 formalize import  <schema.sql|schema.json> [--format sql|json] [--out FILE] [--json] [--plain]
```

| サブコマンド | すること |
|---|---|
| `compare` | 要件 1 つを式にした候補（引数のない `pred`・`assert`・`--formula` の式）を 2〜8 個比べ、答えが分かれる例（分かれ目の例）を探す |
| `draft` | 要件の表の「仕様」「例」の列の名前から、仕様にまだない宣言の骨組みを作る |
| `import` | DB のスキーマ（SQL）・JSON Schema・OpenAPI（JSON）から、sig とフィールドの骨組みを作る |

`compare` は、仕様の事実の上で、候補の組ごとに「A なら B」を検査します。反例は「A は満たし、B は満たさない」例です。例ごとに、すべての候補の真偽が付きます。人は例を見て「この例は要件を満たすか」に答え、答えと合わない候補を外します。

リポジトリの `examples/formalize/lend-readings.uso` で、「貸した本は、いつか返ってくる」の 3 通りの読み方を比べた例です（例の表示を短くしました）。

```text
$ uso800 formalize compare lend-readings.uso Eventually NextStep EventuallyAll --for "2 but 5 steps" --plain
# 候補（for 2 but 5 steps）
  Eventually [pred]: always all b: Book | some b.holder implies eventually no b.holder
  NextStep [pred]: always all b: Book | some b.holder implies after no b.holder
  EventuallyAll [pred]: always eventually no Book.holder

# 関係
  NextStep は Eventually より強い（NextStep なら Eventually。逆は成り立たない）
  EventuallyAll は Eventually より強い（EventuallyAll なら Eventually。逆は成り立たない）
  NextStep は EventuallyAll より強い（NextStep なら EventuallyAll。逆は成り立たない）
……
# 例 1（真: Eventually / 偽: NextStep・EventuallyAll）
……
  → 例 1 は、要件を満たしていますか？（はい → Eventually が残る。いいえ → NextStep・EventuallyAll が残る）

候補の意味は 3 通りに分かれます。分かれ目の例 2 個
```

`draft` の下書きは、書き忘れが目立つ形です。`assert` の本体は `some none`（必ず偽）で、本体を書くまで `check` が反例を出します。`test` の項目は `{ } is unsat` で、式を書くまで不合格です。仕様（省くと隣の `X.uso`）にもうある名前は作りません。

`draft` は、要件の文に読み方が分かれる語（E1012）があれば、その読み方を下書きのコメントに添えます。

`import` は、表を sig、外部キーを `one`（`NOT NULL`・主キー）か `lone` のフィールド、値の決まった列を enum、多対多の中間の表を `set` のフィールドにします。数・文字列・日時などの列は、コメントで残します。`pg_dump` の形（`ALTER TABLE` の主キー・外部キー・列、パーティション）と、OpenAPI の `anyOf`・`oneOf`・`nullable` も読みます。

`draft` と `import` は、標準出力に下書きの本文だけを出します。問題と結果の一言は標準エラーです。`uso800 formalize import schema.sql > X.uso` で、そのまま仕様のファイルになります。

```text
$ uso800 formalize import library.sql --plain
……
// 表 books
sig Book {
  holder: lone Member,  // 外部キー holder_id
  state: one BookState,
}
// Book.title: text

OK: sig 2 個・enum 1 個の下書き
```

`--json` の形は、`compare` が `{ schema_version, ok, candidates, pairs, groups, witnesses, scope, timed_out, issues, diagnostics }`、`draft` が `{ schema_version, ok, spec, text, items, existing, issues, requirement_issues }`、`import` が `{ schema_version, ok, format, text, sigs, issues }` です。`witnesses[].result` は結果 JSON なので、`uso800 dot` に渡せます。問題の番号（E1201〜E1212）は [5.6.13](05-results.md#5613-e12xx-形式化の手助け) にあります。

### オプション

| オプション | 働き |
|---|---|
| `--formula EXPR` | `compare`: 式そのものを候補にする（何度でも。名前は `F1`・`F2`…） |
| `--for SCOPE` | `compare`: スコープ（`for` に続く文字。`2 but 5 steps` など）。省くと既定のスコープ |
| `--timeout SEC` | `compare`: 比べる全体の SAT の時間の上限（秒）。達すると残りの検査は `unknown` になり、注意 E1207 が出る（終了コードは 0 のまま） |
| `--out FILE` | `draft`・`import`: 下書きをファイルに書く（あるファイルは上書きしない） |
| `--format sql\|json` | `import`: 入力の形式。省くと拡張子（`.sql`・`.ddl`・`.json`）から決める |
| `--json` | 結果を JSON で出す |
| `--plain` | まじめな口調で出す |

### 終了コード

| 結果 | `compare` | `draft` | `import` |
|---|---|---|---|
| できた | 0 | 0 | 0 |
| 候補・入力の誤り（E1201〜E1204・E1210・E1212） | 1 | 出ない | 1 |
| 仕様の誤り・要件の表が読めない | 2 | 2 | 出ない |
| 使い方の誤り | 64 | 64 | 64 |

## 6.20 hook

### 書式

```text
uso800 hook post-tool-use     # 標準入力に、Claude Code の PostToolUse の JSON
uso800 hook stop              # 標準入力に、Claude Code の Stop の JSON
```

Claude Code の hook から呼びます（プラグインの `hooks.json` は [9 章](09-web-plugin.md)）。**どんな失敗でも、終了コードは 0** です。入力の JSON が読めなくても、知らないサブコマンドでも、Claude Code の作業は止まりません。オプションはありません。

`post-tool-use` は、編集したファイル（`tool_input.file_path`）が `.uso` か `.requirements.md` のときだけ動きます。それ以外は、何も出さずに終わります。

1. `.uso` なら、構文解析と型検査をします。`.uso` が git で追跡されていれば、`HEAD` の版と `uso800 diff` で比べ、表明の削除・弱化（承認が要る変更）を見つけます
2. 対になる `X.requirements.md`（編集したのが要件ファイルなら `X.uso`）があれば、`uso800 req check` をします
3. 見つけた問題を、`.uso800/issues.json` にファイルごとに書きます。置き場は、プロジェクトの根です。根は、`.git` のあるフォルダです。`.git` がなければ、上へたどって最初に `.uso800/` フォルダのあるフォルダです。それもなければ、ファイルのフォルダです。そのファイルの前の分は置き換え、問題がなくなれば、そのファイルの分を消します

Claude Code は編集の hook を並べて動かすことがあります。`issues.json` を書くときは、`.uso800/issues.lock` で順番に待ちます。並べて動いた hook の分が消えることはありません。錠が取れないまま 5 秒たつと、錠なしで進みます。`issues.json` が壊れていたら、空として作り直します。

問題があるときは、標準出力に JSON を出して、Claude に伝えます（止めはしません）。承認が要る変更があるときは、`systemMessage` で、ユーザーにも知らせます。

```text
$ echo '{"cwd":"/work","tool_input":{"file_path":"/work/order.uso"}}' | uso800 hook post-tool-use
{"hookSpecificOutput":{"additionalContext":"uso800 の点検で、次の問題が見つかりました。\n- [要承認] order.uso:39 assertion_removed: assert ShippedIsFinal: 表明が消えました。検証する性質が減っています\nエラーは直してください。……","hookEventName":"PostToolUse"},"systemMessage":"uso800: 検証を弱めるおそれのある変更が 1 件あります（表明の削除・弱化、仮定の追加・強化）。内容を確かめてください: order.uso:39 assert ShippedIsFinal: 表明が消えました。検証する性質が減っています"}
```

`.uso800/issues.json` は、次のようになります。`.gitignore` に入れておくことを勧めます。

```json
{
  "schema_version": "0.1",
  "files": {
    "order.uso": [
      {
        "code": "assertion_removed",
        "severity": "approval",
        "line": 39,
        "message": "assert ShippedIsFinal: 表明が消えました。検証する性質が減っています"
      }
    ]
  }
}
```

`severity` は、次のどれかです。`line` は、そのファイルの行です。

| `severity` | 意味 |
|---|---|
| `error` | 構文・型のエラー、要件の対応のエラー |
| `warning` | 注意 |
| `approval` | 承認が要る変更。`code` には、`diff` の `risk` の値が入る |

`stop` は、作業を終える前に動きます。`cwd` から上へ `.uso800/issues.json` を探します。`error` か `approval` が残っていて、入力の `stop_hook_active` が `false` なら、終えるのを止めます。

```text
$ echo '{"cwd":"/work","stop_hook_active":false}' | uso800 hook stop
{"decision":"block","reason":"uso800: まだ直していない問題があります。直すか、残す理由をユーザーに伝えてください。\n- [要承認] order.uso:39 assertion_removed: assert ShippedIsFinal: 表明が消えました。検証する性質が減っています"}
```

`stop_hook_active` が `true`（すでに 1 回促した）なら、何も出しません。同じことで止め続けないためです。`warning` だけのときも、止めません。

| 入力 | 出力 | 終了コード |
|---|---|---|
| `.uso`・`.requirements.md` 以外の編集 | なし | 0 |
| 問題なし | なし | 0 |
| 問題あり（`post-tool-use`） | `additionalContext`（承認が要る変更があれば `systemMessage` も） | 0 |
| エラーか承認待ちが残っている（`stop`） | `decision: block` と `reason` | 0 |
| `stop_hook_active: true`、注意だけ | なし | 0 |
| 入力が読めない・知らないサブコマンド・内部の失敗 | なし | 0 |

## 6.21 mcp サーバーを起動する

```text
uso800 mcp
```

MCP サーバーを、標準入出力（stdio）で起動します。クライアントが入力を閉じるまで動き続けます。標準出力は MCP のメッセージ専用で、ログなどは標準エラーに出ます。サーバーの中で LLM は呼びません。

オプションはありません。`--no-default-features` で `mcp` feature を外してビルドすると、このサブコマンドはありません。

人が直接打つことはあまりなく、Claude Code などのクライアントに登録して使います。登録のしかたと、ツールの一覧は次の節です。

## 6.22 MCP のツール

### 登録のしかた（Claude Code）

まず、`uso800` のバイナリを PATH の通った場所に入れます。

```sh
cargo install --path crates/uso800-cli      # リポジトリの中で
```

次に、Claude Code に MCP サーバーとして登録します。`-s project` を付けると、プロジェクトの `.mcp.json` に書かれて、チームで共有できます。付けないと、自分だけの設定（`local`）になります。

```text
$ claude mcp add -s project uso800 -- uso800 mcp
Added stdio MCP server uso800 with command: uso800 mcp to project config
File modified: ……/.mcp.json
```

できた `.mcp.json` には、`mcpServers.uso800` が書かれます。中身は、`type: "stdio"`・`command: "uso800"`・`args: ["mcp"]` です。

プロジェクトの `.mcp.json` は、最初に使うとき、Claude Code が承認を求めます（`claude mcp list` では `Pending approval` と出ます）。承認すると、`/mcp` で状態を見られ、ツールは `mcp__uso800__check` のような名前で見えます。

プラグインとして入れる方法もあります。プラグインは、MCP サーバーの設定（同じ `uso800 mcp`）を入れます。あわせて、仕様を書く手順を AI に教えるスキル（Claude Code の機能）と、`/uso800:doctor` コマンドも入れます（[9 章](09-web-plugin.md)）。草案は [plugin.md](../spec/plugin.md) です。

### 手で呼んで確かめる

MCP は、改行区切りの JSON-RPC です。手元で確かめるには、`initialize` と `tools/list` を送ります。

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | uso800 mcp
```

`initialize` の応答には、サーバーの名前（`uso800`）と、使い方の案内（`instructions`）が入っています。案内は「list_commands → .uso を書く → parse → check（小さいスコープから）→ 反例があれば explain と eval で調べる」という流れを教えます。

`tools/list` は、17 個のツールを返します。名前は、この節の「ツールの一覧」のとおりです。

### ツールに共通のこと

- **仕様の渡し方**: ほとんどのツールは、仕様を `source`（テキストそのもの）か `path`（ファイルのパス）のどちらかで受け取ります。両方か、どちらもないときは、E0002 の診断です。読めないファイルは E0001、16 MB を超えるものは E0003 です。
- **ほかの渡し方**: `diff_spec` は `before`・`after`（か `before_path`・`after_path`）で受け取ります。`req_check` と `formalize_draft` は `requirements`（か `requirements_path`）と、`source`／`path` で受け取ります。`formalize_import` は `input`（か `input_path`）で受け取ります。`explain`・`eval`・`explore` は、仕様ではなく `result_id` で受け取ります。
- **応答の形**: どの応答も `schema_version` と、`ok`（成功したか）を持ちます。
- **誤りの返し方**: 仕様の誤りや使い方の誤り（`result_id` が見つからない、コマンドがない、など）は、**通常の応答**で返ります。`diagnostics` か `errors` に入ります。`errors` の `kind` は、`usage`・`not_found`・`no_solution`・`timeout` などです。`isError` は、サーバー内部の障害だけに使います。
- **文言**: 常にまじめです。遊び心があるのは CLI の表示だけです。
- **結果の保存**: `check` は結果 JSON に `result_id`（`res_0001` のような文字列）を付けて、サーバーのメモリに保存します。`explain`・`eval`・`explore` は、`result_id` でその結果を指します。
- **結果が消える時**: **最大 64 件**まで覚えて、古いものから消します。サーバーを再起動すると、全部消えます。
- **結果の切り詰め**: 大きい結果は、次の既定の数で切り詰めます。省いた数は `omitted` に入ります。

  | ツール | 原子 | 関係や値 1 つあたりの組 | 状態 |
  |---|---|---|---|
  | `check` | 40 | 40 | 12 |
  | `explain`・`eval` | 400 | 400 | 200 |

- **切り詰めの変え方**: `limits`（`max_atoms`・`max_tuples`・`max_states`）で変えられます（上限は 100000）。
- **切り詰めない物**: `testgen` のケースは、ログとして読めなくなるので切り詰めません。
- **時間の上限**: 引数の `timeout_seconds`（正の数、小数も可）が、CLI の `--timeout` に当たります。

ツールの呼び方は、次の流れが基本です。

```mermaid
flowchart LR
  lc["list_commands<br/>文法の早見表"] --> parse["parse<br/>構文と型"]
  parse --> check["check<br/>結果に result_id が付く"]
  check --> explain["explain<br/>詳細・部分式の値"]
  check --> eval["eval<br/>式の評価"]
  check --> explore["explore<br/>別のインスタンス"]
  explore --> explain
  explore --> eval
```

### ツールの一覧

17 個のツールを、用途ごとに並べます。

| ツール | 一言 | 返すもの |
|---|---|---|
| `list_commands` | 文法の早見表と、コマンド・テストの一覧（`test` ツールが流す `test expect` と `example`。`example` は `expect` が `"example"`）。最初に読む | `cheatsheet`・`file` |
| `parse` | 構文と型だけの検査 | `ok`・`diagnostics`（`fix` つき） |
| `check` | `check` と `run` の実行 | `results`（`result_id` つき）・`errors` |
| `explain` | `check` の結果の詳細 | `focus` に応じた詳細 |
| `eval` | 結果のインスタンスの上で式を評価する | `type`・`value`・`display` |
| `explore` | 反例・例の周りの探索（`--fork`・`--new` に当たる） | 新しい `result_id` つきの結果 |
| `test` | テストの実行。`against` で参照の仕様とも比べる | `tests`・`summary`・`against` |
| `diff_spec` | 変更前後の `assert`・`invariant`・`init` の比較 | `items`・`summary` |
| `req_check` | 要件ファイルと仕様の宣言の突き合わせ（SAT なし） | `requirements`・`issues`・`diagnostics` |
| `trace_check` | 実装のログ（か ITF）が仕様で許されるか | `status` と `result` |
| `testgen` | 実装に流すテストケースを作る | `result`（ケースと `bounds`） |
| `simulate` | ランダムなシミュレーション | `status` と `result` |
| `enabled_actions` | ある状態で起こせる操作と引数 | `result`（`enabled`・`disabled` など） |
| `lean_export` | Lean 4 への書き出し | `lean`・`stats`・`warnings` |
| `formalize_compare` | 式の候補どうしの分かれ目の例（解釈の分かれ目） | `candidates`・`pairs`・`groups`・`witnesses`・`issues` |
| `formalize_draft` | 要件の表から、宣言の骨組み | `text`・`items`・`existing`・`issues` |
| `formalize_import` | DB のスキーマ・JSON Schema・OpenAPI から、sig の骨組み | `text`・`sigs`・`issues` |

主な入力は、次のとおりです。全部の引数と型は、`tools/list` の `inputSchema` に出ます。

| ツール | 主な入力 |
|---|---|
| `list_commands`・`parse` | `source`／`path` |
| `check` | `source`／`path`・`command`・`bounds`・`limits`・`minimize`・`maximize`・`timeout_seconds`・`no_vacuity`・`no_fairness`・`no_overflow_check`・`inst_from`・`inst_from_path`・`loop_state`・`permute_labels` |
| `explain` | `result_id`・`focus`・`limits` |
| `eval` | `result_id`・`expr`・`state`・`limits` |
| `explore` | `result_id`・`op`・`k`・`count`・`limits`・`timeout_seconds` |
| `test` | `source`／`path`・`against`／`against_path`・`mutants`・`seed`・`timeout_seconds` |
| `diff_spec` | `before`・`after`（か `before_path`・`after_path`） |
| `req_check` | `requirements`／`requirements_path`・`source`／`path` |
| `trace_check` | `source`／`path`・`log`／`log_path`・`itf`／`itf_path`・`itf_map`・`next` ほか |
| `testgen` | `source`／`path`・`count`・`steps`・`scope`・`bits`・`rejects_per_action`・`format` ほか |
| `simulate` | `source`／`path`・`runs`・`steps`・`seed`・`scope`・`invariants`・`asserts`・`observe` ほか |
| `enabled_actions` | `source`／`path`・`log`／`log_path`＋`step`、か `command`＋`state`・`body` ほか |
| `lean_export` | `source`／`path`・`module`・`no_results`・`max_chars` |
| `formalize_compare` | `source`／`path`・`candidates`・`formulas`・`scope`・`timeout_seconds` |
| `formalize_draft` | `requirements`／`requirements_path`・`source`／`path` |
| `formalize_import` | `input`／`input_path`・`format` |

### `check`

CLI の `check` と `run` を合わせたツールです。`command` を**省くと、`check` と `run` をすべて**動かします（CLI の `uso800 check` は `check` だけです）。`command` は、名前（文字列）か番号（整数）です。

`bounds` で、ファイルのスコープを上書きできます。指定した項目だけが変わります。

| キー | 意味 |
|---|---|
| `default` | 全 sig 共通の数（`for N` の N） |
| `steps` | 状態の数（時相の仕様） |
| `bits` | 整数のビット幅 |
| `scopes` | sig ごとのスコープ（`{ "Order": 3 }`）。仕様にない名前は使い方の誤りで、候補には sig と enum の型の名前だけを並べます（enum の値は並べません） |

```json
{ "path": "order.uso", "command": "ShippedIsFinal", "bounds": { "steps": 4, "scopes": { "Order": 2 } } }
```

結果の `bounds` は、次のようになりました。スコープが結果に必ず出る決まりは、MCP でも同じです。

```json
{ "bits": 4, "complete": false, "exact": ["Status"], "scopes": { "Item": 2, "Order": 2, "Status": 4 }, "steps": 4 }
```

`inst_from`（JSON のオブジェクト）か `inst_from_path`（ファイルのパス）を渡すと、CLI の `--inst-from` と同じ意味になります。`loop_state: true` は `--loop-state` です。`permute_labels: N`（1〜1000）は `--permute-labels N` で、結果に `label_permutations` が付きます。`inst` で名前をつけた原子は、`eval` の値の原子に `inst_name` が付きます。

CLI にあって MCP の `check` にないものは、`--next`・`--solver`・`--certify`・`--unbounded` です。`--next` は、`explore` の `count` が代わりになります。無界の検査は、ソースに `unbounded steps` と書けば、MCP の `check` でも動きます。

存在しない名前を渡したときは、`ok: false` で、`errors` に `kind: "usage"` と、あるコマンドの一覧が入ります（`isError` ではありません）。

### `explain` と `eval`

どちらも、`check` が返した `result_id` を指します。同じ大きな結果を何度も送らずに、続きを調べるためのツールです。

`explain` の `focus` で、何を見るかを選びます。

| `focus` | 返すもの |
|---|---|
| 省く | 切り詰める前の結果（上限は大きめ） |
| `{ "state": N }` | その状態の全関係 |
| `{ "atom": "S0" }` | その原子が出てくる関係（`id` か表示名） |
| `{ "property": "名前" }` | その性質（`assert`・`invariant`・`init`、コマンドの名前）の部分式ごとの値 |

`eval` は、`expr` を評価します。式の中では、反例の証拠の名前（`s`・`d` など、[6.10](#610-eval) を見てください）、原子の表示名（`S0` など）、仕様の名前を使えます。時相の結果では、`state` で状態を選びます（省くと 0）。

```json
{ "result_id": "res_0001", "expr": "s.roles" }
```

応答は、次のとおりでした。

```json
{"diagnostics":[],"display":"{R1}","errors":[],"expr":"s.roles","ok":true,"result_id":"res_0001","schema_version":"0.1","state":null,"type":"set","value":{"arity":1,"count":1,"kind":"set","omitted":0,"truncated":false,"tuples":[[{"id":"Role$1","label":"R1"}]]}}
```

`result_id` が見つからないときは、サーバーを再起動したか、古い結果が消えた可能性があると教えてくれます。

### `explore`

CLI の `--fork`・`--new` に当たります。`op` が `fork`・`new_init`・`new_config`・`new_trace` のどれかで、`fork` のときは `k` が要ります。`count` が、見つけるインスタンスの数の上限です。値は 1 から 1000 で、既定は 1 です。

返すのは、`found`（見つけた数）・`exhausted`（`true` なら、このスコープにもう別のインスタンスはない）・`results` です。`results` の各要素は、結果 JSON に新しい `result_id` と `anchor_result_id` が付いたものです。**新しい `result_id` を、次の `explore`・`explain`・`eval` に渡せる**ので、探索を連ねられます。

時間切れで止まったときは、そこまでに見つけたインスタンスを返し、`timed_out` が `true`、`exhausted` が `false` になります。

時相のない仕様に `fork`・`new_init`・`new_trace` を渡すと、`E0010` で断ります。MCP から呼んだときの案内は、CLI のオプション（`--new config`・`--next`）ではなく、MCP の引数の名前で言います。たとえば `op: "new_config"` と `count` を使うよう案内します。CLI の案内は変わりません。

### `test`

`test expect` と `example` を流して、テストごとに `pass`・`fail`・`skipped` を返します。`summary` に、それぞれの数が入ります。

`against`（参照の仕様のテキスト）か `against_path` を渡すと、参照の仕様でも流します。テストごとの `agree`・`disagree`・`inconclusive`・`unresolved` が、`against` に入ります。`mutants`（1〜200）と `seed` を渡すと、変異も作ります。意味は [6.8](#68-test) と同じです。

### `diff_spec`

2 つの仕様を、`assert`・`invariant`・`init` と、操作の公平性（`fair`）ごとに比べます。追加・削除・変更を `items` に返し、変更されたものは、既定のスコープで SAT により分類します。

| `classification` | 意味 |
|---|---|
| `same_in_scope` | 既定のスコープでは同じ意味 |
| `stronger` | 強くなった（許される状態が減った。表明なら、より厳しい性質を検査する） |
| `weaker` | 弱くなった（許される状態が増えた。表明なら、検査が通りやすくなった） |
| `incomparable` | 強くも弱くもない |
| `unclassified` | 分類できない（`reason` に理由が付く） |

変更には、危なさを表す `risk` が付くことがあります。値は 5 つあります。

| 何の変更か | `risk` の値 |
|---|---|
| 表明（`assert`）の変更 | `assertion_removed`・`assertion_weakened`・`assertion_unclassified` |
| 仮定（`invariant`・`init`・`fair`）の変更 | `assumption_added`・`assumption_strengthened` |

公平性は、`kind` が `fair`、`name` が操作の名前の項目になります。`risk` は次のとおりです。

- `fair` を足すと `assumption_added` です（操作が最初から `fair` で増えた場合も含みます）
- 仮定を強めると `assumption_strengthened` です。たとえば、`fair` を `strong fair` にする、`fair any` を引数の組ごとの `fair` にする、などです
- `fair` を外す・弱めるときは、`risk` が付きません。仮定が減って、検証が強くなるだけだからです

`classification` は仮定の向きで、強めれば `stronger`、弱めれば `weaker` です。

`risk` のある変更があると、`summary.needs_approval` が `true` になります。このときは、**人が承認するまで、その変更を使わない**決まりです。AI が性質を勝手に弱めないための安全弁です。

`perm.uso` と、`NoRoleCycle` を弱くした `perm-ai.uso`（[6.8](#68-test)）を比べると、`NoRoleCycle` は `weaker` になりました。`note` は「invariantが弱くなりました（許される状態が増えます）」です（「invariant」と「が」の間に空白は入りません）。

`diff_spec` と `test` の `against` は、補い合います。`diff_spec` は宣言の強さの変化、`against` はテストを通した振る舞いの食い違いを見せます。

### `req_check`

CLI の `req check`（[6.17](#617-req-check)）と同じ突き合わせです。要件ファイルを `requirements`（テキストそのもの）か `requirements_path`（ファイルのパス）で、仕様を `source` か `path` で渡します。`path` を省き、`requirements_path` が `X.requirements.md` の形なら、同じフォルダの `X.uso` を読みます。

応答は、`{ schema_version, ok, requirements, issues, diagnostics }` の形です。

| キー | 中身 |
|---|---|
| `requirements` | 読み取った要件。`id`・`text`・`kind`・`spec`・`examples`・`observe`・`draft` |
| `issues` | 問題。`code`・`severity`・`id`・`line`・`message`・`message_en`。E1001〜E1005 は `error`、それ以外は `warning` |
| `diagnostics` | 仕様の構文・型の診断 |
| `ok` | 仕様が読めて、E1001〜E1005 が 1 つもないときだけ `true` |

仕様を決められないときや、ファイルを読めないときは、通常の応答で `ok: false` になります。このとき `diagnostics` に E0001・E0002 が入ります。

```json
{ "requirements_path": "examples/order.requirements.md" }
```

### `trace_check`・`testgen`・`simulate`・`enabled_actions`

CLI の `trace`・`testgen`・`simulate`・`enabled` と同じ意味です。違いは、入出力が JSON のオブジェクトであることです。

- `trace_check` は、`log`（ログそのもの）か `log_path` を渡します。ITF なら `itf`（か `itf_path`）を渡し、必要なら `itf_map`（か `itf_map_path`）も渡します。`next` は CLI の `--next M` です。
- `trace_check` の `status` は、`conforms`・`diverges`・`invalid_log`・`timeout`・`resource_limit` などです。
- `testgen` の `cover`（操作の名前の配列）は `--cover` です。`simulate` の `cover` と `weight`（操作の名前から整数への対応）は、`--cover`・`--weight` です。
- `testgen` は、`format: "itf"` を渡すと、ケースごとの ITF を `itf` に足します。`single_term`（真偽）と、`format: "trace"` も渡せます。数の上限は、`count` が 20・`steps` が 30・`scope` が 6・`rejects_per_action` が 10 です。
- `simulate` の上限は、`runs` が 200・`steps` が 1000・`scope` が 6 です。
- `enabled_actions` は、ログに未知（`null`・`unobserved`）があると、未知の埋め方すべてについて調べます。結果は、`enabled`（どう埋めても有効）・`maybe`（未知によっては有効）・`disabled` に分けて返します。このとき `body` は使いません。

CLI の上限（たとえば `testgen --count 99`）は、MCP の上限より大きい値も受け付けます。

MCP は、AI が大きすぎる入力で応答を詰まらせないように、上限を超える値を使い方の誤りで断ります。`errors` の `kind` が `usage` で、たとえば「count は 1〜20 の整数にしてください（99）」と出ます。丸めはしません。ただし `lean_export` の `max_chars` と、`limits` の各値は、上限に丸めます。

[案] MCP の `check` では、活性の無界の検査の方式（`--liveness` に当たるもの）を選べません（既定の `auto` で回ります）。まとめて決める項目として保留です（r25-003）。

### `lean_export`

CLI の `lean` に当たりますが、**ファイルには書かず**、Lean のソースを `lean` に入れて返します。ファイルへの保存と `lake build` は、呼び出した側が行います。

`module`・`no_results`・`max_chars` を渡せます。`max_chars` は、返す文字数の上限です（既定 100000、最大 2000000）。超えると先頭から残して、`truncated` が `true` になります。`stats` には、定理の数・反例と例の数・反例があって定理にしなかった数が入ります。

```json
{ "path": "perm.uso", "no_results": true, "max_chars": 200 }
```

この呼び出しの応答は、次のとおりでした（`lean` の中身は省きました）。`no_results` なので、コマンドは動かさず、`examples` は 0 です。

```json
{"diagnostics":[],"errors":[],"lean":"……","module":"Perm","ok":true,"schema_version":"0.1","stats":{"examples":0,"refuted":0,"theorems":3},"total_chars":8888,"truncated":true,"warnings":[]}
```

## 6.23 CLI と MCP の対応

CLI と MCP は、同じ中身（`uso800-core`）を呼びます。入口が違うだけです。

| やりたいこと | CLI | MCP |
|---|---|---|
| 構文と型だけ | `parse` | `parse` |
| 反例・例を探す | `check`・`run` | `check` |
| 外のデータの部分インスタンス | `--inst-from` | `check` の `inst_from`・`inst_from_path` |
| 結果の続きを調べる | `eval`（再計算する） | `explain`・`eval`（`result_id`） |
| 別のインスタンスを探す | `--next`・`--fork`・`--new` | `explore` |
| 最小の反例 | `--minimize`・`--maximize` | `check` の `minimize`・`maximize` |
| テスト | `test` | `test` |
| 参照の仕様と比べる | `test --against` | `test` の `against`、`diff_spec` |
| ログを仕様に照らす | `trace`・`itf` | `trace_check` |
| テストケースを作る | `testgen` | `testgen` |
| ランダムにたどる | `simulate` | `simulate` |
| 有効な操作を数える | `enabled` | `enabled_actions` |
| Lean に書き出す | `lean` | `lean_export` |
| Kani・TypeScript に書き出す | `export` | なし |
| 要件と仕様を突き合わせる | `req check` | `req_check` |
| 仕様の変更の強さを比べる | `diff` | `diff_spec` |
| 式の候補の分かれ目 | `formalize compare` | `formalize_compare` |
| 要件の表から下書き | `formalize draft` | `formalize_draft` |
| スキーマから骨組み | `formalize import` | `formalize_import` |
| 図（DOT）にする | `dot` | なし |
| 証明書 | `--certify` | なし |
| ソルバーを選ぶ | `--solver` | なし |

MCP だけにあるのは、`explain` と `list_commands` です。CLI だけにあるのは、`dot`・`hook`・`export`・`--certify`・`--solver`・`--unbounded` です。`--next` は、MCP では `explore` の `count` が代わりになります。ブラウザ版（WASM）には、MCP も `trace` も入っていません（[9 章](09-web-plugin.md)）。

## 6.24 export

### 書式

```text
uso800 export kani <file.uso> [--out FILE] [--scope SPEC | --cmd NAME|INDEX] [--impl PATH] [--unwind N] [--plain]
uso800 export ts   <file.uso> [--out FILE] [--pbt FILE] [--scope SPEC | --cmd NAME|INDEX] [--plain]
```

仕様の `action` のガード・効果・フレームを、Rust と TypeScript で実行できる述語にして書き出します。`kani` は、Kani（Rust の有界の検査器）のハーネスつきの Rust を、`ts` は TypeScript の実行できる仕様を出します。実装を仕様に照らす使い方と、書き出す中身は [7.12 節](07-conformance.md#712-仕様から実装の検証用コードを作るexport)にあります。

```text
$ uso800 export kani order.uso --scope "2 Order, 1 Item" --out spec_order.rs
嘘八百を Kani のハーネス（Rust）に書き出しました: spec_order.rs
  操作 4 個（pay・ship・cancel・refund）
$ uso800 export ts order.uso --out order.model.ts --pbt order.pbt.ts
嘘八百を実行できる仕様（TypeScript）に書き出しました: order.model.ts
  操作 4 個（pay・ship・cancel・refund）
  fast-check の雛形: order.pbt.ts
```

### オプション

| オプション | 値 | 既定 | 働き |
|---|---|---|---|
| `--out` | ファイル | 標準出力に出す | 書き出し先 |
| `--scope` | `3`・`3 Order, 2 Item`・`Order=3,Item=2` | 最初のコマンドのスコープ | 原子の数。数だけを書くと、すべての sig の数になる。書き出しは、原子の数が「ちょうどこの数」の状態を扱う |
| `--cmd` | コマンドの名前か番号 | 最初のコマンド | そのコマンドのスコープを使う（`--scope` とは同時に指定できない）。コマンドがなければ、各 sig 3 個 |
| `--impl` | Rust の道（`kani` だけ） | `crate::spec_impl::Impl` | 人が書く `Concrete` の実装の型。ハーネスがこの型を使う |
| `--unwind N` | 整数（`kani` だけ） | 持ち主の原子の数などから決める | ハーネスの `#[kani::unwind(N)]` |
| `--pbt` | ファイル（`ts` だけ） | 作らない | fast-check の仕様ベースのテストの雛形も書く |
| `--plain` | なし | 付けない | まじめな口調 |

書き出せない仕様は、診断 E1101（書き出せない宣言・式）・E1102（原子が多すぎます。Rust は 64 個、TypeScript は 30 個までです）つきで、終了コード 2 になります。書き出さなかった `invariant`・`assert` は、警告 E1103 で知らせます。

### 終了コード

| 結果 | 終了コード |
|---|---|
| 書き出せた | 0 |
| 仕様の誤り、書き出せない形 | 2 |
| 使い方の誤り（書き込めない、知らない書き出し先など） | 64 |

## 6.25 次に読むもの

- **結果の読み方**: 反例 JSON の形、`status` の一覧、診断のコードの一覧は [5 章](05-results.md)です。
- **実装との突き合わせ**: `trace`・`testgen`・`simulate`・`enabled`・ITF・部分ログ・並行のログは [7 章](07-conformance.md)です。実装を uso800 で調べる手引きは [`docs/guide/implementation-testing.md`](../guide/implementation-testing.md)にあります。
- **Lean と証明書**: `lean` の書き出しの意味と、`--certify` の信頼の根は [8 章](08-lean-certificate.md)です。
- **Kani と TypeScript の実行できる仕様**: `export` が書き出すものと、実装の検査のしかたは [7.12 節](07-conformance.md#712-仕様から実装の検証用コードを作るexport)です。
- **ブラウザ版とプラグイン**: DOT の図のテーマ（`dot --theme`）と、Claude Code のプラグインは [9 章](09-web-plugin.md)です。
- **根拠の草案**: [mcp-cli.md](../spec/mcp-cli.md)（CLI と MCP）・[explore.md](../spec/explore.md)（探索）・[plugin.md](../spec/plugin.md)（プラグイン）です。

[仕様書の目次へ戻る](README.md)
