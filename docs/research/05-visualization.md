# 05. 反例（インスタンス・トレース）の見せ方 — Round 2 調査

対象: Rust製「Alloy風の独自文法の仕様検証言語」（構造＋状態遷移を検証 / CLI・Claude Code(MCP)・ブラウザ(WASM)）
テーマ: 反例の可視化、テキスト・DOT・ブラウザ描画、LLM向けJSON、状態遷移トレースの差分表示、「なぜ反例か」の説明

---

## 1. 既存ツールの見せ方

### 1.1 Alloy Analyzer の Visualizer

- **Projection（射影）**: 複雑なモデルを部分ビューに分ける。射影した signature 以外の関係は、対象 atom のラベルとして表示される。 (出典: https://alloy.readthedocs.io/en/latest/tooling/visualizer.html)
- **Trace 表示（時相モデル）**: 変数を持つモデルでは状態列を 1 本のトレースとして見せ、左が現在・右が次の状態。状態をクリックして移動できる。 (同上)
- **再探索の種類**: New Config / New Init / New Trace / New Fork の 4 種。New Fork は既存の途中ステップを残し、別の後続ステップを探す。 (同上)
- **Instance > Next**: 次の解を出すが、過去の解には戻れない（戻るにはモデルを再実行）。 (同上)
- **テキスト / ツリー / 表**: Txt、Tree、Table の 3 出力。表では atom を `Root⁰` のような読みやすい名前で表示する。 (同上)
- **Evaluator**: 現在のインスタンス上で式を評価する。時相モデルでは `r` が現在状態、`r'` が次状態を指す。 (同上)
- **Theme**: signature / field ごとに色・形・枠線・ラベル・表示の on/off を設定し、保存・読込・リセットができる。Magic Layout で初期テーマを自動生成する。 (https://alloy.readthedocs.io/en/latest/tooling/themes.html)
  - 「識別子フィールドを属性として atom 内に表示し、矢印を消す」「値を持たない補助 signature を隠す」などの操作ができる。
  - パラメータなし関数を `$` 接頭辞の派生要素として表示し、計算済みの部分集合（例: 空のディレクトリ）を強調できる。
  - 同一モデルに対して複数テーマを持ち、観点ごとに使い分けるのが推奨されている。
- **Export**: Graphviz 図または XML にエクスポートでき、XML は再評価なしで読み直せる。 (visualizer.html)

**Alloy 可視化の既知の問題（研究論文より）**
- 配置が行単位の不透明なアルゴリズムに固定され、行をまたいだ移動ができない。 (https://ar5iv.labs.arxiv.org/html/1811.10817)
- 射影を変えると、状態ごとに行った配置調整が失われる。
- 状態遷移の変化が見えず、トレースの進み方が追いにくい。
- 論文の提案: signature/relation ごとの **layout manager**（Linear / Grid / Circular / Tree / Random / Absolute など）と **transition manager**（位置の補間アニメーション、接続だけ更新など）を分離する。配置の指定は JSON ファイルで行う。
- 論文の試作は Cytoscape で描画し、N 項関係・継承は未対応で、エンドユーザー評価もまだ。

### 1.2 Sterling（Forge / Alloy 向け可視化）

- **Graph / Table / Source** の 3 ビュー。インスタンスは 1 つずつ表示し、Next で次の解を要求する。 (Sterling User Guide: https://sterling-js.github.io/docs/guide)
- **Graph**: atom をノード、field の tuple を辺とする。
  - 射影（signature ごとに、ある atom の視点から描く）、signature ごとのスタイル継承、Hide Disconnected Nodes。
  - Edge の Show As Attribute（辺をソース側ノードのラベルにする）。
  - レイアウトは Quick Layout（Circle / Grid / Row / Layered）と、Dagre（Sugiyama 系）によるカスタム設定。
  - ラベル配置（Center / Join / Spread）と Bundle Factor による曲線化。
- **Table**: signature・field・skolem 変数を表にする。skolem は強調行として出せる。
- **Evaluator**: 式を入力して結果を text / table で見る。
- **カスタム可視化**: Script view で素の JavaScript を書き、`instance` / `instances`（時相モデルのみ）から atom・tuple を取り出し、`new Stage()` / `TextBox` などで描く。`<svg>` が既定で、D3 を直接使うこともできる。TypeScript や外部ライブラリの読み込みは制限がある。 (https://csci1710.github.io/forge-documentation/sterling/custom-basics.html)
- ガイドに、トレースの段階を移動する専用の操作や、Graphviz・Cytoscape の利用は記載されていない。

### 1.3 Alloy の unsat core（「なぜ解がないか」）

- 「Minisat with Unsat Core」を有効にし、解が見つからなかった run/check で **Core** を押すと、核となる制約が赤で強調される。 (https://alloytools.org/quickguide/unsat.html)
- **太字の赤 = 必ず核に含まれる**、**薄い赤 = 含まれる可能性がある**（確実ではない）の 2 段階。
- 最小化の方式:
  - **Slow**: 局所的最小（その制約を 1 つ外すと充足可能になる）。全体の最小とは限らない。
  - **Fast**: 計算は軽いが、薄い赤の偽陽性を含みうる。
- 粒度: 既定は仕様の**トップレベル連言**単位。否定の押し込み・skolem 化・量化子展開の 4 段階で細かくできるが、計算量が増える。
- 例として、`!(A \/ !B)` は式全体が強調されるが、`!A /\ B` にすると `B` だけを特定できる。

### 1.4 Alloy / Sterling から得られる設計上の教訓

| 観点 | 既存ツールの課題 | 本言語への示唆 |
|---|---|---|
| 配置 | 射影や状態を変えると配置が崩れる | atom ID と配置をキーで保持し、状態間で位置を固定する |
| 遷移 | 状態の差分が見えにくい | ステップごとに added / removed / changed を計算して表示する |
| 履歴 | Next で戻れない | 解・状態の履歴スタックを持つ |
| 説明 | 核の粒度が粗いと原因を絞れない | 核に must / may の区別と粒度レベルを持たせる |
| 再利用 | テーマの保存は手作業 | 表示設定を仕様とは別ファイルで保存・共有できるようにする |

---

## 2. 描画方式の比較

### 2.1 テキスト（CLI・MCP・LLM 向け）
- Alloy の Txt / Table / Tree に相当する出力を用意する。
- 状態ごとの**差分表**（変わったセルだけを示す）を第一の表示にすると、トレースが短くても長くても読める。
- 色はターミナル向けに ANSI を使い、`--plain` で無効化できるようにする。MCP では構造化 JSON を返す。

### 2.2 Graphviz（DOT）
- DOT は `digraph` と `->`、属性リスト、`subgraph cluster_*` によるクラスタ、**HTML 風ラベル**（`<...>`）をサポートする。 (https://graphviz.org/doc/info/lang.html)
- HTML ラベルは XML として正しい必要がある。`&`・`<`・`>`・`"` のエスケープが必要。
- 用途: 静的な 1 状態のグラフ（signature をクラスタにし、atom をノード、field を辺にする）。HTML ラベルで属性表を埋め込める。
- 注意: 状態が多いトレースを 1 枚に詰めると読みにくい。状態ごとに別図にする。

### 2.3 ブラウザ（WASM 版）
- **Cytoscape.js**: 描画・インタラクションがブラウザで完結し、グラフは JSON で完全にシリアライズ・復元できる。 (https://js.cytoscape.org/)
  - レイアウトは `preset`（位置固定）、`grid`、`circle`、`breadthfirst`、`cose` / `fcose`、`dagre`、`elk` など。
  - スタイルシートで data フィールドから見た目を決められる（ノードの色を状態に応じて変える等）。
  - 選択・ドラッグ・イベントを備える。PNG/SVG 書き出しは取得した範囲では確認できなかった（要検証）。
  - Node.js でも動くため、CLI 側の画像化（cytosnap 系）も選択肢になる。
- **D3**: 自由度は最大だが、実装量が増える。Sterling が `<svg>` モードで D3 を使う点は参考になる。
- **推奨**: 第一候補は Cytoscape.js。配置を `preset` で固定し、状態間のアニメーションは位置の補間で行う（Alloy 論文の transition manager の考え方）。

### 2.4 テキストと図の使い分け
| 用途 | 推奨 |
|---|---|
| CI・端末での即時確認 | テキスト（差分表） |
| 仕様作者の検討 | ブラウザ（Cytoscape）でトレースを操作 |
| 資料・レビュー用の静的図 | DOT → SVG/PNG |
| Claude Code（LLM）への受け渡し | 構造化 JSON（次節） |

---

## 3. LLM が読みやすい反例 JSON（案）

### 3.1 設計方針
- **値は型付きの JSON**にする（atom は文字列 ID、集合は配列、タプルは配列の配列）。
- **状態は差分も持つ**。LLM は全状態を読むより、どこで何が変わったかを読むほうが速く正確である。
- **違反箇所を機械可読に示す**: 違反した論理式の ID、その式の評価に使った値（反例の witness）。
- **stable ID**: atom ID はトレース全体で不変にする（Alloy の `Node$0` 形式に近い）。
- **既存形式との関係**: Apalache の ITF は状態列を表せるが、違反した invariant を含まない（ADR-015）。ITF 互換の `states` を含めつつ、`violation` を拡張フィールドとして追加する案が現実的。

### 3.2 スキーマ例

```json
{
  "schema": "spec-counterexample/0.1",
  "verdict": "violated",
  "spec": { "name": "Booking", "hash": "sha256:..." },
  "scope": { "Room": 2, "Guest": 2, "steps": 4 },
  "property": {
    "id": "inv_no_double_booking",
    "kind": "invariant",
    "text": "all r: Room | lone r.booked_by",
    "span": { "file": "booking.spec", "line": 12, "col": 3, "end_line": 12, "end_col": 36 }
  },
  "signatures": [
    { "name": "Room",  "atoms": ["Room$0", "Room$1"] },
    { "name": "Guest", "atoms": ["Guest$0", "Guest$1"] }
  ],
  "trace": {
    "vars": ["booked_by"],
    "loop_start": null,
    "states": [
      {
        "index": 0,
        "values": { "booked_by": [] },
        "diff": null
      },
      {
        "index": 1,
        "action": "book(Room$0, Guest$0)",
        "values": { "booked_by": [["Room$0", "Guest$0"]] },
        "diff": { "added": [["Room$0", "Guest$0"]], "removed": [], "changed": [] }
      },
      {
        "index": 2,
        "action": "book(Room$0, Guest$1)",
        "values": { "booked_by": [["Room$0", "Guest$0"], ["Room$0", "Guest$1"]] },
        "diff": { "added": [["Room$0", "Guest$1"]], "removed": [], "changed": [] }
      }
    ]
  },
  "violation": {
    "at_state": 2,
    "expr_id": "e17",
    "witness": { "r": "Room$0", "bound": ["Guest$0", "Guest$1"] },
    "subexpr_values": [
      { "expr": "r.booked_by", "value": ["Guest$0", "Guest$1"] },
      { "expr": "lone r.booked_by", "value": false }
    ],
    "explanation_hint": "Room$0 has two guests at state 2; the transition book(Room$0, Guest$1) introduced the second."
  },
  "core": {
    "method": "minimal-local",
    "granularity": "conjunct",
    "items": [
      { "id": "c3", "span": { "line": 12 }, "certainty": "must" },
      { "id": "c5", "span": { "line": 20 }, "certainty": "may" }
    ]
  },
  "render": {
    "layout_key": "signature",
    "highlight": { "states": [2], "atoms": ["Room$0"] }
  }
}
```

### 3.3 フィールドの意図
- `verdict`: `violated` / `satisfied` / `unsat` / `unknown` の 4 値に限定する（Alloy の「インスタンスが無い」を `unsat` として分ける）。
- `diff`: 状態遷移の差分を明示する。`changed` は `{before, after}` を持たせる拡張が可能。
- `violation.subexpr_values`: Alloy の Evaluator に相当する「違反箇所の内訳」。LLM が式の真偽を再計算しなくてよい。
- `core.items[].certainty`: Alloy の太字・薄い赤に対応する `must` / `may`。
- `render`: 描画側（CLI・ブラウザ）が強調や配置キーを解釈するためのヒント。表示の本体は JSON に持たせない。

---

## 4. 状態遷移トレースの見せ方

1. **ステップ表示**: 1 行 = 1 状態。列 = 変数。変化したセルだけ色を変える（差分ハイライト）。
2. **差分ビュー**: `diff` を `+ / - / ~` で示す。長いトレースでは変化の無い変数を折りたたむ。
3. **アクションラベル**: 各遷移に、どの操作で起きたかを表示する（JSON の `action`）。
4. **違反ステップ**: 違反した状態を赤枠で示し、直前の遷移へ 1 クリックで戻れるようにする。
5. **ループ**: `loop_start` を使い、ループ先頭を矢印で示す（ITF の `loop` と同じ考え方）。
6. **履歴**: 次の解に進んでも前の解へ戻れるようにする（Alloy の Next は戻れない点の改善）。
7. **ブラウザでの遷移**: 状態間は atom の位置を保ったまま、変化した要素だけをアニメーションさせる（Alloy 論文の transition manager 案）。

---

## 5. 「なぜ反例なのか」を説明する工夫

### 5.1 違反式のハイライトと評価値
- 違反した論理式を木構造で表示し、違反した部分式には評価値（真偽・集合の中身）を併記する。
- 量化子では witness（例: `all r | …` の r が `Room$0`）を示す。
- 時相式（`always` など）では違反の起きた状態番号を示す。

### 5.2 unsat core（解なしの説明）
- 核の表示は Alloy の方式を基本にする: 「必ず含まれる」（must）と「含まれる可能性」（may）を色・記号で分ける。
- 最小化の方式を選べるようにする: 速いが偽陽性がある方式と、局所的最小を保証する方式。
- 粒度を選べるようにする。既定は仕様の連言単位で、必要に応じてネスト（否定の押し込み、量化子の展開）を細かくする。
- 注意: 粗い粒度では「式全体が赤い」だけになり原因が分からない。既定で連言に分解して示す。

### 5.3 違反と核の併用
- 反例（違反あり）では核は使わず、違反式の評価値と差分で説明する。
- 解なし（unsat）では核を使い、どの制約の組合せで矛盾したかを示す。
- MCP / LLM には、違反式の ID と核の項目 ID を結び付けて返すと、修正案の提示がしやすい。

---

## 6. 提案（Round 2 の決定候補）

1. **反例 JSON を正本とする**。テキスト・DOT・ブラウザ表示はすべて、この JSON から生成する。
2. **状態は差分付きで持つ**。表示・LLM 向けの説明の両方で使う。
3. **atom ID を仕様内で安定させる**（`Room$0` 形式）。配置キーを signature 単位で保持し、射影や状態の切替で配置が崩れないようにする。
4. **表示の 3 段階**: CLI はテキスト差分表、WASM はブラウザ描画（Cytoscape.js、`preset` レイアウト）、資料用に DOT 出力。
5. **核は `must` / `may` と最小化方式・粒度の 3 軸で返す**。既定は局所的最小・連言粒度。
6. **表示テーマは仕様とは別ファイル**（JSON）で保存し、Alloy の Theme 機能に相当する再利用性を持たせる。
7. **解の履歴を持つ**: Next で前後に移動できる UI を標準にする。
8. **ITF 互換の出力**も用意し、TLA+ 系ツールとの相互運用を残す（違反情報は拡張フィールドに置く）。

---

## 7. 未確認事項・残課題

- Cytoscape.js の PNG / SVG 書き出しは、取得範囲では確認できなかった。実装前に公式 API を確認する。
- Quint の反例表示形式は、リダイレクトのため取得できなかった（https://quint-lang.org/docs/checking-properties 経由）。
- Alloy 論文の提案は、2018 年時点の試作（ERTMS 例）で、エンドユーザー評価は未実施。
- LLM 向け JSON の効果（読解精度・トークン量）は未検証。Round 3 で小規模な比較実験を検討する。

---

## 出典

- Alloy Visualizer: https://alloy.readthedocs.io/en/latest/tooling/visualizer.html
- Alloy Themes: https://alloy.readthedocs.io/en/latest/tooling/themes.html
- Alloy 可視化の改善（論文）: https://ar5iv.labs.arxiv.org/html/1811.10817
- Alloy 可視化の実践ガイド: https://practicalalloy.github.io/chapters/structural-topics/topics/visualization/index.html
- Alloy Unsat Core クイックガイド: https://alloytools.org/quickguide/unsat.html
- Sterling User Guide: https://sterling-js.github.io/docs/guide
- Forge / Sterling カスタム可視化: https://csci1710.github.io/forge-documentation/sterling/custom-basics.html
- Apalache ADR-015（Informal Trace Format）: https://apalache.informal.systems/docs/adr/015adr-trace.html
- Graphviz DOT 言語: https://graphviz.org/doc/info/lang.html
- Cytoscape.js: https://js.cytoscape.org/
