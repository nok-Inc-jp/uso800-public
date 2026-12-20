# 用語集 8: 道具の用語

uso800 を使うときの入口（コマンド・JSON・Claude Code・ブラウザ・図）と、考え方を借りた先行の道具、中身の部品（crate）の言葉です。

[用語集の目次へ戻る](README.md)

---

<a id="cli"></a>

## CLI と `--plain`（遊び心ありの表示とまじめな表示）

> **一言で**: `uso800` というコマンドです。ふつうの表示は少しふざけた口調で、`--plain` を付けるとまじめな表示になります。

**たとえ**: 同じ人が、友だちには「やっちゃった！」、会社の報告書には「不具合を確認しました」と書き分けるようなものです。言っている中身は同じで、口調だけが違います。

```mermaid
flowchart LR
  run["uso800 check 仕様"]
  json["結果 JSON<br/>正本"]
  play["遊び心ありの表示<br/>嘘はっけん！"]
  plain["--plain<br/>違反: …"]
  run --> json
  json --> play
  json --> plain
```

どちらの表示も、同じ結果 JSON から作ります。口調が違っても、スコープ・反例・終了コードは変わりません。

**uso800 では**: 主なコマンドは次のとおりです（`uso800 --help` で全部見られます）。

| コマンド | することの一言 |
|---|---|
| `check` | 反例（仕様の嘘）を探す |
| `run` | 仕様を満たす例を探す |
| `test` | `test expect`・`example`・性質の関係のテストを実行する |
| `parse` | 構文と型のチェックだけ |
| `eval` | 反例・例の上で式を評価する |
| `dot` | 結果 JSON から図（DOT）を出す |
| `trace`・`testgen`・`simulate`・`enabled`・`itf` | 実装との突き合わせ（[用語集 7](07-conformance.md)） |
| `lean` | Lean 4 のコードに書き出す（[用語集 6](06-proof.md#export)） |
| `mcp` | MCP サーバー（stdio）を起動する |

反例が見つかったときと、見つからなかったときの表示は、次のように変わります（`examples/order.uso` の出力です）。

```text
$ uso800 check examples/order.uso --cmd EveryOrderShips
# check EveryOrderShips
嘘はっけん！ EveryOrderShips は守られていません
  スコープ: Status 4・Item 1・Order 2・6 steps（有界の検査です）

  static   items: O0=I0
  state 0  status: O0=Unpaid  ← ここから state 0 に戻り続けます
           refunded: （空）

  O0 は Shipped にならないまま、state 0 以降を繰り返します
  （examples/order.uso:46  all o: Order | eventually o.status = Shipped）

$ uso800 check examples/order.uso --cmd EveryOrderShips --plain
# check EveryOrderShips
違反: EveryOrderShips
  スコープ: Status 4, Item 1, Order 2, 6 steps（有界の検査）

  static   items: O0=I0
  state 0  status: O0=Unpaid  [state 0 に戻り続ける]
           refunded: （空）

  O0 は Shipped にならないまま、state 0 以降を繰り返します
  （examples/order.uso:46  all o: Order | eventually o.status = Shipped）

$ uso800 check examples/order.uso --cmd ShippedIsFinal
# check ShippedIsFinal
嘘は見つかりませんでした（Status 4・Item 2・Order 3・10 steps のスコープで）
  矛盾の原因: 遷移（action と stuttering）（examples/order.uso:17）、assert ShippedIsFinal（examples/order.uso:40）
```

反例なしのときも、**どこまで調べたか（スコープ）を必ず書く**のが決まりです。終了コードは次のとおりです。複数のコマンドを回したときは、いちばん大きい値になります。

| 終了コード | 意味 |
|---|---|
| 0 | 反例なし・例あり |
| 1 | 反例あり・例なし・デッドロックあり |
| 2 | 仕様の誤り・未対応 |
| 3 | 時間やメモリの上限 |
| 64 | 使い方の誤り |
| 70 | uso800 自身の誤り |

よく使う付け足しは、次のとおりです。

- `--cmd NAME|INDEX`（コマンドを 1 つ選ぶ）
- `--all`（全部のコマンド）
- `--json`（結果 JSON）
- `--next N`（別のインスタンスを N 個まで）
- `--solver batsat|cadical`
- `--timeout SEC`（SAT の時間の上限）

**気をつけること**: `--json` と MCP は**常にまじめな文言**です（遊び心があるのは CLI の表示だけ）。機械で読むときは `--json` を使います。

**詳しくは**: [CLI と MCP ツール](../../spec/mcp-cli.md#1-cli)、[反例 JSON](#json)、[有界の検査](03-checking.md#bounded)

---

<a id="json"></a>

## 反例 JSON（結果 JSON）

> **一言で**: uso800 の結果を表す JSON です。**これが正本**で、CLI の表示も図も MCP の応答も、すべてここから作ります。

**たとえ**: 診断書の原本です。患者さんへの説明（CLI の表示）も、他の病院への紹介状（MCP）も、レントゲン写真の図（DOT）も、同じ原本を写して作ります。あとから食い違いが起きないようにするためです。

```mermaid
flowchart TB
  json["結果 JSON<br/>正本"]
  cli["CLI の表示<br/>遊び心あり・--plain"]
  dot["DOT・ブラウザの図"]
  mcp["MCP の応答"]
  lean["Lean への書き出しの結果"]
  json --> cli
  json --> dot
  json --> mcp
  json --> lean
```

**uso800 では**: `--json` で出ます。`examples/order.uso` の `ShippedIsFinal`（反例なし）の外側です（`stats` の値は実行ごとに変わります）。

```json
{
  "schema_version": "0.1",
  "tool": { "name": "uso800", "version": "0.1.0", "solver": "batsat" },
  "source": { "file": "examples/order.uso", "sha256": "33107b20d74f1314ee59fc421cad396d2326b4dd0827a9e0d2bc3a7aa0589d12" },
  "command": { "index": 0, "kind": "check", "name": "ShippedIsFinal" },
  "status": "ok",
  "bounds": {
    "scopes": { "Status": 4, "Item": 2, "Order": 3 },
    "exact": ["Status"],
    "steps": 10,
    "bits": 4,
    "complete": false
  },
  "diagnostics": [],
  "result": { "core": { "must": [ …… ], "may": [], "minimal": true } },
  "stats": { "vars": 1892, "clauses": 13495, "translate_ms": 1, "solve_ms": 107, "symmetry_breaking": true }
}
```

**`status`**（結果の種類）の主なものは次のとおりです。

| `status` | 意味 |
|---|---|
| `ok` | `check` で、スコープ内に反例がなかった |
| `violation` | `check` で反例が見つかった（`result` に `instance` か `trace` と、破れた式の位置・部分式の値） |
| `sat` / `unsat` | `run` で例が見つかった／スコープ内に例がなかった |
| `deadlock` | `check deadlock` で、何もできない状態が見つかった |
| `syntax_error` / `type_error` | 仕様の誤り（`diagnostics` を見る） |
| `timeout` / `resource_limit` | 時間・大きさの上限で決着しなかった（診断 E0902・E0901） |
| `unsupported` | まだ対応していない機能を使っている（E0390） |
| `internal_error` | uso800 自身の誤り（E0900。インスタンスの自己検査に失敗したときなど） |

**`bounds`**（どこまで調べたか）には、`scopes`（sig ごとの原子の数）と `exact`（ちょうどの指定）が入ります。さらに、`steps`（時相の長さで、時相のない検査は `null`）、`bits`（整数のビット幅）、`complete` も入ります。**有界の検査では `complete` は常に `false`** です。`ok` でも「このスコープでは」という意味だと読めるようにするための決まりです。

[`trace`](07-conformance.md#trace-check)・[`testgen`](07-conformance.md#testgen)・[`simulate`](07-conformance.md#simulate) の結果も、同じ外側（`schema_version`・`tool`・`source`・`command`・`status`・`bounds`・`diagnostics`・`result`）を使います。

**気をつけること**: `status` が `ok` なのは「反例が見つからなかった」で、「正しい」ではありません。`bounds` といっしょに読みます。SAT ソルバーが出したインスタンスは出す前に評価器で検算していて、合わなければ `internal_error` になります。

**詳しくは**: [結果 JSON の草案](../../spec/counterexample-json.md#1-全体の形)、[有界の検査](03-checking.md#bounded)、[評価器と検算](05-internals.md#evaluator)

---

<a id="mcp"></a>

## MCP（Model Context Protocol）: `uso800 mcp`

> **一言で**: Claude などの AI から、uso800 を「道具」として呼べるようにするしくみです。`uso800 mcp` で、その窓口になるサーバーが立ち上がります。

**たとえ**: レストランの注文票です。お客さん（AI）が厨房（uso800）の中に入る必要はなく、決まった形の注文票（ツール名と引数）を渡せば、決まった形の料理（結果 JSON）が返ってきます。

```mermaid
flowchart LR
  ai["Claude など<br/>MCP のクライアント"]
  server["uso800 mcp<br/>標準入出力で話す"]
  core["uso800 の中身<br/>検査・評価・書き出し"]
  ai -- "ツールを呼ぶ<br/>check・explain …" --> server
  server --> core
  core -- "結果 JSON" --> server
  server -- "structuredContent と<br/>テキスト" --> ai
```

**uso800 では**: `uso800 mcp` を起動すると、標準入出力（stdio）で MCP を話します。サーバーの中で LLM は呼びません。ツールは 14 個あります（実際に `tools/list` で確かめた一覧）。

| ツール | することの一言 |
|---|---|
| `list_commands` | 文法の早見表と、ファイル内のコマンド一覧（最初に読む） |
| `parse` | 構文と型のチェック |
| `check` | `check` と `run` の実行 |
| `explain`・`eval` | 反例の詳細・式の評価（`result_id` で結果を指す） |
| `explore` | 反例の周りの探索（fork・new init など） |
| `test` | `test expect`・`example`・性質の関係のテスト |
| `diff_spec` | 変更前後の `assert`・`invariant`・`init` の差と、強くなったか弱くなったか |
| `req_check` | 要件ファイル（`X.requirements.md`）と仕様の宣言の突き合わせ |
| `trace_check`・`testgen`・`simulate`・`enabled_actions` | 実装との突き合わせ（[用語集 7](07-conformance.md)） |
| `lean_export` | Lean 4 への書き出し |

`check` を呼ぶと、結果の配列（`results`）が返り、各結果に `result_id`（`res_0001` …）が付きます。同じ大きな JSON を何度も送らずに、`explain`・`eval` が `result_id` で参照します。

**気をつけること**: MCP の出力は常にまじめな文言です。

仕様のエラーは通常の応答（`diagnostics`）で返り、`isError` はサーバー内部の障害だけに使います。大きな結果は、既定で原子 40・組 40・状態 12 に切り詰めます（`explain` で続きを見られます）。**ただし `testgen` のケースは、ログとして読めなくなるので切り詰めません**（代わりに入力の上限があります）。

ブラウザ版（[WASM](#wasm)）には MCP も `trace` も入っていません。AI が性質（`assert`）を勝手に弱めないよう、変えるときは `diff_spec` を見せて人が承認する決まりです。

**詳しくは**: [MCP ツール](../../spec/mcp-cli.md#2-mcp-ツール)、[Claude Code のプラグイン](#plugin)、[反例 JSON](#json)

---

<a id="plugin"></a>

## Claude Code のプラグイン

> **一言で**: Claude Code に uso800 を入れるための一式です。MCP サーバーの設定と、「仕様の嘘を洗い出す流れ」を書いたスキルがまとまっています。

**たとえ**: 家電の「セット販売」です。本体（`uso800` のバイナリ）は別に買う（`cargo install`）必要がありますが、取扱説明書（スキル）と配線（MCP の設定）がひとまとめで付いてきます。

```mermaid
flowchart TB
  bin["uso800 のバイナリ<br/>cargo install で別に入れる"]
  subgraph plugin["プラグイン uso800"]
    mcp["MCP サーバーの設定<br/>.mcp.json"]
    sk1["スキル<br/>uso800-spec-check"]
    sk2["スキル<br/>uso800-implementation"]
    cmd["コマンド<br/>/uso800:doctor"]
  end
  mcp -- "uso800 mcp を起動" --> bin
  cmd -- "動くか確かめる" --> bin
```

**uso800 では**: `plugin/` に置いてあり、ルートの `.claude-plugin/marketplace.json` から入れます。

```sh
cargo install --path crates/uso800-cli                 # バイナリ（このリポジトリの中で）
claude plugin marketplace add nok-Inc-jp/uso800-public
claude plugin install uso800@uso800-marketplace
```

入れたあと Claude Code を再起動（か `/reload-plugins`）して、`/uso800:doctor` で確かめます。手元で試すだけなら `claude --plugin-dir ./plugin` で読み込めます。

| 種類 | 名前 | 内容 |
|---|---|---|
| MCP サーバー | `uso800` | `uso800 mcp`（stdio）。ツールは [MCP](#mcp) の 14 個 |
| スキル | `uso800-spec-check` | 仕様を書く → `check` で反例を潰す → 空振り・矛盾の原因（unsat core）・`diff_spec` → `check inductive` |
| スキル | `uso800-implementation` | Lean への書き出し・`testgen`・`trace` で、実装のログを仕様に照らす |
| コマンド | `/uso800:doctor` | バイナリと MCP サーバーの状態を確かめる |

スキルには、有界の結果を「正しい」と言い切らないこと、性質を勝手に弱めないこと、`sorry`（Lean で証明を省いた所）が残る間は「証明した」と言わないことが書いてあります。

**気をつけること**: プラグインは**バイナリを含みません**（PATH から `uso800` を起動します）。公開用のライセンスと、公開の一覧（社内のプラグインの一覧）への登録は、まだ決まっていません。[案]のままで、人が決めるまで進めません。

**詳しくは**: [plugin/README.md](../../../plugin/README.md)、[プラグインの草案](../../spec/plugin.md)、[MCP](#mcp)

---

<a id="wasm"></a>

## WASM とブラウザ版

> **一言で**: uso800 をブラウザの中だけで動かす版です。仕様はどこにも送られません。

**たとえ**: 料理を宅配で頼む（サーバーに送る）のではなく、材料と調理器具が入った「持ち運びキット」をブラウザに渡して、手元で作ってもらう形です。

```mermaid
flowchart LR
  subgraph browser["ブラウザの中だけ"]
    html["index.html<br/>画面"]
    mjs["uso800.mjs<br/>呼び出し口"]
    wasm["uso800.wasm<br/>検査の本体"]
    html --> mjs --> wasm
  end
  user["あなたの仕様"]
  user --> html
  net["ネットワーク"]
  user -. "送らない" .-> net
```

**uso800 では**: `uso800-wasm` crate を `wasm32-unknown-unknown` 向けにビルドして、`web/uso800.wasm` に置きます。画面は `web/index.html`、呼び出し口は `web/uso800.mjs` です。**この 3 つのファイルだけで動きます**（外部のライブラリや、外のサーバーから読み込むものは使いません）。

SAT ソルバーは、純 Rust の BatSat を使います。

```sh
scripts/build-web.sh                  # wasm を作って web/uso800.wasm に置く
python3 -m http.server -d web 8000    # http://localhost:8000/ を開く（file:// では wasm を読めない）
```

画面には、仕様の入力欄・例の読み込み・コマンドの選択・結果（原子と関係の図と表、トレースの状態の切り替え）・結果 JSON があります。JS からは次のように呼べます（CLI の `--json` と同じ形が返ります）。

```js
import { load } from './uso800.mjs';
const uso = await load();
await uso.parse(src);        // { schema_version, ok, diagnostics }
await uso.check(src, 0);     // 結果 JSON
```

**気をつけること**: ブラウザ版には、次の機能が入っています。入っていない機能もあります。

- 入っている: 構文・型のチェック、コマンド一覧、`check`・`run`、反例の周りの探索（`explore`）
- 入っていない: `trace`・`testgen`・MCP・証明書・Lean への書き出し・`--timeout`（時間の上限）

SAT の途中の進み具合は出せないので、経過時間だけを出します。

**詳しくは**: [ブラウザ版の画面と動き](../../spec/web.md)、[web/README.md](../../../web/README.md)、[Web Worker](#web-worker)、[SAT ソルバー](05-internals.md#sat-solver)

---

<a id="web-worker"></a>

## Web Worker

> **一言で**: ブラウザの中で、重い計算を「別の係」にまかせるしくみです。検査をしている間も、画面は固まりません。

**たとえ**: 店のレジ係と、奥の厨房です。注文（検査）が重くても、レジ（画面）は止まらずにお客さん（入力）の相手を続けられます。厨房が手間取りすぎたら、厨房ごと取り替えて、最初からやり直せます。

```mermaid
flowchart LR
  main["画面<br/>メインスレッド"]
  worker["Worker<br/>wasm で検査"]
  main -- "仕様を渡す" --> worker
  worker -- "結果 JSON" --> main
  stop["止めるボタン"]
  stop -- "Worker を捨てて<br/>作り直す" --> worker
```

**uso800 では**: 検査は Worker の中で動かします。Worker のソースは `web/index.html` の中に文字列で持っていて、別ファイルにはしません。実行中は、実行ボタンが「実行中…」になり、経過時間つきのスピナーが出ます。その間も、仕様の入力と例の切り替えはできます。構文・型のチェックのような軽いものは、画面側でそのつど行うので、検査の実行中でも診断は更新されます。

**止めるボタン**は、Worker を捨てて新しく作り直します。wasm の呼び出しは途中で止められないので、これが唯一の止め方です。止めると「止めました（N 秒で中断）。スコープ・stepsを小さくして、もう一度実行してみてください。」と出ます。止めたあとも、新しい Worker でまた検査できます。

**気をつけること**: Worker が作れない環境では、メインスレッドで実行します。そのときは**止められず、画面が固まることがあります**。この旨は画面にも出ます。自動で止める時間切れは設けていません（止めるのは人が決める）。

**詳しくは**: [web.md の 2 章](../../spec/web.md#2-web-worker-での実行)、[WASM とブラウザ版](#wasm)

---

<a id="dot"></a>

## DOT と Graphviz（`uso800 dot`・テーマ・射影）

> **一言で**: 結果 JSON を、Graphviz という図を描く道具が読める文字列（DOT）に変えるコマンドです。見た目はテーマで、見る部分は射影で変えられます。

**たとえ**: 地図の「測量データ」を、地図帳の「印刷用の版」に変える作業です。データは同じでも、色や記号（テーマ）を変えたり、1 つの市だけ切り出したり（射影）して、見やすい地図に仕立てます。

```mermaid
flowchart LR
  json["結果 JSON<br/>--json の出力"]
  dot["uso800 dot"]
  text["DOT<br/>digraph uso800 { … }"]
  gv["Graphviz<br/>dot -Tsvg"]
  img["図"]
  theme["テーマ JSON<br/>--theme"]
  proj["射影<br/>--project"]
  json --> dot --> text --> gv --> img
  theme --> dot
  proj --> dot
```

**uso800 では**: 入力は、**仕様ではなく結果 JSON**（`--json` の出力で、`-` なら標準入力）です。原子はノード、2 項の関係は矢印になります。`EveryOrderShips` の反例（状態 0）です。

```text
$ uso800 check examples/order.uso --cmd EveryOrderShips --json > result.json
$ uso800 dot result.json --state 0
digraph uso800 {
  label="check EveryOrderShips (violation)  state 0/0  (next: state 0)";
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
  "Order$0" -> "Status$Unpaid" [label="status"];
}
```

- `--index N`: 結果が配列のとき（`check --all --json` の `results` も読めます）、N 番目を描きます。
- `--state N`: トレースの N 番目の状態を描きます。
- **テーマ**（`--theme FILE`）: 図の見た目だけを決める JSON です。sig ごとの色・形・表示名・隠す、フィールドを辺で見せるか原子の属性で見せるか、などを決めます。仕様にも結果 JSON にも書かない、別のファイルです（ブラウザの「図の設定」と同じ JSON）。`--dark` は暗い背景用の配色です。

  ```json
  { "version": 1,
    "sigs": { "Order": { "color": "c2", "name": "注文" } },
    "fields": { "items": { "hide": true } } }
  ```

  これを渡すと、`Order` の原子のラベルの 2 行目（sig の名前）が「注文」になり、`items` の辺が消えます。
- **射影**（`--project SIG[=ATOM]`）: 時刻のような次元を 1 つ選んで固定し、その次元を除いた図を描きます。たとえば、`Time` が時刻を表す sig のとき、`status: Order -> Status -> Time` を `Time = T0` に射影します。すると、時刻 `T0` のときの `Order -> Status` の辺だけが描けます。一般には、ある sig の原子を 1 つ選び、その原子を含む組だけを、その原子の列を除いて描きます。`--project Time` なら、`Time` の原子ごとに 1 つずつ図を出します。

**気をつけること**: `uso800 dot` の入力は結果 JSON です（`.uso` を直接渡すと「JSON として読めません」と出て、終了コード 2 になります）。Graphviz 自体（`dot -Tsvg`）は uso800 に含まれないので、別に入れます。図の配置は、ブラウザ版では同じ入力なら同じ配置になります。

**詳しくは**: [図のテーマと射影](../../spec/web.md#6-図のテーマround-17a03)、[反例 JSON](#json)、[トレース](04-temporal.md#trace)

---

<a id="alloy"></a>

## Alloy・Forge・Electrum・Quint

> **一言で**: uso800 が考え方を借りた、先行する仕様の検証の道具たちです。**コードは 1 行も持ち込んでいません**（論文と文書から自分で実装しました）。

**たとえ**: 料理の本の先達たちです。「材料の切り方（関係論理）」「味見の仕方（テストの書き方）」「冷蔵庫の中身の見せ方（反例の探索）」を、それぞれの本から学びました。レシピは読みましたが、他人の調理場（ソースコード）は借りていません。

```mermaid
flowchart TB
  alloy["Alloy<br/>関係論理と有界探索"]
  electrum["Electrum<br/>Alloy に時間を足した"]
  forge["Forge<br/>Alloy の教育向け再設計"]
  quint["Quint<br/>TLA+ 系の状態機械"]
  uso["uso800"]
  alloy -- "sig・スコープ・check と run" --> uso
  electrum -- "var・時相・反例の周りの探索" --> uso
  forge -- "example・test expect・inst" --> uso
  quint -- "action・simulate・ITF" --> uso
```

**uso800 では**: 先行の道具との関係は、次のとおりです。

| 道具 | どんなもの | uso800 が考え方を借りたところ |
|---|---|---|
| **Alloy** | 関係論理と有界探索で、仕様の反例を探す（Java 製） | 関係論理・`sig`・スコープ・`check`/`run`・`assert`。Alloy 6 の `var`・`'`・過去の演算子・`util/ordering` など |
| **Electrum** | Alloy に「時間」を足した研究。Alloy 6 に取り込まれた | 時相（[ラッソ](04-temporal.md#lasso)・[`steps`](04-temporal.md#steps)）、[反例の周りを探す 4 つの操作](03-checking.md#next)（fork・new init・new config・new trace）、[いま有効な操作の一覧](07-conformance.md#enabled)、[操作の発生](04-temporal.md#occurrence) |
| **Forge** | Alloy の教育向けの再設計（Brown 大学） | [`example`・`test expect`](02-language.md#test)・[性質の関係のテスト](03-checking.md#against)・わかりやすいエラー・部分インスタンス（[`inst`](02-language.md#inst)）・`is checked`（`test expect` の書き方の 1 つ） |
| **Quint** | TLA+ 系の、実行できる状態機械の仕様言語 | [`action`](04-temporal.md#action)（1 回の遷移に 1 つの操作）、[ランダムなシミュレーション](07-conformance.md#simulate)、[ITF](07-conformance.md#itf)（トレースの形式） |

3 つ（Forge・Electrum・Quint）は、Round 18 で文書と論文を調べ、足す候補を出しました。候補のうち、選んだものを作っています。外部の検査器（nuXmv・Apalache・TLC）を呼ぶ案は、「純 Rust・単体バイナリ・ブラウザでも動く」という方針と合わないので採りませんでした。

Alloy 6.2.0 の本体は、uso800 の部品としては使いません（uso800 は Java に依存しません）。ただし、**答えを突き合わせるためだけ**に、手元の差分テストで動かします（[差分テスト](09-selfcheck.md#differential)）。

**気をつけること**: uso800 の意味は、Alloy と**同じではない**点があります。たとえば、整数の桁あふれは reject、`x.next` は `x >> next` と書く、`open` の相対パスは書いたファイルから数える、などです。違いは `docs/decisions.md` に記録されています。Alloy・Forge などのコードは、著作権のため持ち込まない決まりです。

**詳しくは**: [Alloy・Forge・Electrum・Quint の文法と意味の比較](../../research/01-languages.md)、[Forge の調査](../../research/12-forge.md)、[Electrum の調査](../../research/13-electrum.md)、[Quint の調査](../../research/14-quint.md)、[Round 18 のまとめ](../../research/15-round18-summary.md)、[ITF](07-conformance.md#itf)

---

<a id="crate"></a>

## crate（クレート）

> **一言で**: Rust の「部品の単位」です。uso800 は、役目ごとに分けた crate をつないで作ってあります。

**たとえ**: レゴのブロックの箱です。「読む係」「考える係」「SAT を解く係」「画面の係」と、箱ごとに役目が決まっていて、必要な箱だけを組み合わせてコマンドやブラウザ版を作ります。

```mermaid
flowchart TB
  syntax["uso800-syntax<br/>字句・構文解析・AST・診断"]
  sat["uso800-sat<br/>SatBackend と BatSat・CaDiCaL"]
  core["uso800-core<br/>型検査・Rel-IR・Circuit-IR<br/>CNF 変換・反例の組み立て"]
  lean["uso800-lean<br/>Lean 4 への書き出し"]
  mcp["uso800-mcp<br/>MCP サーバー"]
  cli["uso800-cli<br/>uso800 コマンド"]
  wasm["uso800-wasm<br/>ブラウザ向け"]
  fuzz["uso800-fuzz<br/>ファジング"]
  syntax --> core
  sat --> core
  core --> lean
  core --> mcp
  lean --> mcp
  core --> cli
  lean --> cli
  mcp -. "feature mcp" .-> cli
  core --> wasm
  core --> fuzz
  syntax --> lean
  syntax --> mcp
  syntax --> cli
  syntax --> wasm
  syntax --> fuzz
  sat --> wasm
```

**uso800 では**: `crates/` の下に 8 つあります（矢印は「使う」の向きです）。

| crate | 役目 |
|---|---|
| `uso800-syntax` | 字句・構文解析、AST（構文木）、診断（エラー・警告）。[構文解析](05-internals.md#parse) |
| `uso800-core` | 型検査、[Rel-IR](05-internals.md#rel-ir)、[Circuit-IR](05-internals.md#circuit)、[CNF 変換](05-internals.md#cnf)、反例の組み立て。`trace`・`testgen`・`simulate` もここ |
| `uso800-sat` | `SatBackend` trait（Rust の用語で、差し替えの仕組み）と、BatSat（標準）・CaDiCaL（feature `cadical`。ビルド時のオプション）の実装。[SAT ソルバー](05-internals.md#sat-solver) |
| `uso800-cli` | `uso800` コマンド。`mcp` feature は既定で入る（`--no-default-features` で外せる） |
| `uso800-mcp` | MCP サーバー（`rmcp`、stdio） |
| `uso800-wasm` | ブラウザ向け（`wasm32-unknown-unknown`） |
| `uso800-lean` | Lean 4 への書き出し |
| `uso800-fuzz` | uso800 自身を壊しにいく、決定的なファザー（[ファジング](09-selfcheck.md#fuzzing)） |

crate のほかに、リポジトリには次もあります。

- `lean/`: Lean のパッケージです（`Uso800.Rel` など）
- `lean/certcheck/`: LRAT の検査器です
- `plugin/`: Claude Code のプラグインです
- `web/`: ブラウザ版の画面です
- `examples/order-impl/`: Rust の実装の例です（workspace に入っています）

変換の流れ（構文解析 → 型検査 → … → CNF → SAT ソルバー）は、これらの crate をまたいで進みます。

**詳しくは**: [変換の流れ](05-internals.md#pipeline)、[SAT ソルバー](05-internals.md#sat-solver)、[WASM とブラウザ版](#wasm)、[MCP](#mcp)

---

[← 前: 実装との突き合わせの用語](07-conformance.md) ・ [用語集の目次へ戻る](README.md) ・ [次: 自己検査の用語 →](09-selfcheck.md)
