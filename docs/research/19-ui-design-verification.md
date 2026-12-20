# 19. UI のデザイン（画面・画面遷移・デザインシステム・Figma）の形式検証の道（設計 Round 28）

調査日: 2026-12-01。Web 検索と、公式ページの取得で確認した。「確認済み」は取得したページの記述、「所見」は調査者の推論や一般知識（要裏取り）。本文を開けず、検索結果の要約や要旨だけで確認したものは「要旨のみ」と書く。確認できなかったことは「未確認」と書く。小さな実験は章 6 の 6.1 に書いた（スクラッチ `/tmp/claude-0/r28-d/` に置いた。リポジトリのファイルは変えていない）。

## 1. 要点（結論）

- 画面遷移の検査は、uso800 の得意な形に収まる。画面を `enum`、現在の画面を `var` にして、画面ごとの操作を `action` で書けば、「削除は確認を経る」「モーダルは閉じられる」「行き止まりがない」は、いまの文法のまま `check` できた（6.1）。わざと壊した 3 つの版（モーダルの出口がない・確認を飛ばす削除・戻る操作に公平性がない）は、どれも反例で見つかった。
- 先行研究は厚い。医療機器の UI（PVSio-web・IVY）、モード混乱（Rushby）、状態機械から到達性とテストを作る XState、Web のナビゲーションモデルの到達性解析がある。どれも「画面の状態機械を作り、性質を調べる」という同じ形で、uso800 はその検査側に使える。
- いちばん弱いのは「入力」側。Figma のプロトタイプの遷移（`interactions`）は、REST API のノードの項目としては出るが、公式の MCP サーバーの読み取りのツール（`get_metadata`・`get_design_context` など）の説明には出てこない（確認済み）。フォーラムに要望と、取れなかったという報告がある。ただし MCP の `use_figma` は「ファイルの内容を調べる」こともできると説明され（プラグイン API を走らせるかは説明にない）、`reactions` が読めるかは未確認（実ファイルで試す価値がある）。取り込みは REST API かプラグイン API を直接使う前提にするのが安全。
- デザインシステム側（コントラスト・トークン・コンポーネントの使い方）は、形式検証というより「規則の機械検査」で、既存の lint が多い。uso800 の出番は限られる。WCAG のコントラストは小数の計算なので、整数とビット幅の uso800 では書きにくい（所見）。トークンの整合や「この画面はこのコンポーネントだけ使う」のような関係の制約は書ける。
- 実装との一致は、既存の `uso800 trace` に、Playwright が辿ったログを渡す形で成り立つ（所見）。いまの `trace` の入力 JSON（`sigs`・`states`・`actions`）に、画面の識別子を写すだけでよい。ログの欠けは部分ログで扱える。
- おすすめは、(1) 画面遷移の性質の型集（標準ライブラリ。`util/screen` のような名前）と、(2) Figma の REST API の JSON から `.uso` のインスタンスを作る取り込みの 2 つを先に作ること。(3) Playwright のログを `trace` に通す手引きは、コードを足さずに手引きだけで始められる。

## 2. UI の形式検証の研究と道具

### 2.1 PVSio-web と IVY workbench

確認済み（検索結果の要約。本文は未取得）:

- PVSio-web は、解析に使う数学的なモデルから、動く UI のプロトタイプを作る。プロトタイプは、モデルの動作を確かめ、機器の振る舞いに関する予想を試すのに使う。
- Masci らは、6 社の 9 つの市販の医療機器を形式手法で解析し、使い間違いにつながる設計上の問題を 30 件見つけたと報告している。
- IVY は、UI の形式解析の作業台で、記述言語に Modal Action Logic、検査の裏側に NuSMV を使う。PVSio-web の論文は、IVY などには素早いプロトタイプ生成がないと述べる。
- 検索の範囲では、モード混乱を専用に解析した記述は見つからなかった。モード混乱は Rushby（2002）が扱う（2.2）。

所見:

- 医療機器の UI は、状態が有限で、操作が決まったボタンなので、状態機械として書きやすい。Web アプリは入力欄・非同期・サーバーの状態が混ざるので、そのままは写せない。画面（ページ・モーダル）の層だけを抜き出すのが現実的。
- PVSio-web の「モデルからプロトタイプを作り、人が触って確かめる」流れは、uso800 の `run`（例を探す）と図（DOT・ブラウザ）で近いことができる。UI の見た目まではやらない。

### 2.2 モード混乱とモデル検査

確認済み（検索結果）:

- Rushby「Using Model Checking to Help Discover Mode Confusions and Other Automation Surprises」（Reliability Engineering and System Safety 75(2)、2002）。操作者の頭の中のモデルと、実際のシステムを、それぞれ有限状態の遷移系として書き、モデル検査で 2 つの振る舞いがずれる場面を探す。バグを探す手法で、不在の証明が目的ではない。モード混乱だけなら、モードの遷移だけをモデルにすればよく、モード内の細部は要らない。

所見:

- uso800 で書くなら、「画面の状態機械」と「人の期待（こう押せばこうなるはず）」の 2 つを `var` に持たせ、期待と実際が食い違う状態を `check` で探す形になる。期待の側は `action` で書ける（確認していない）。いまは画面遷移と同じ道具で足りるので、新機能は要らない。

### 2.3 ステートチャート・SCXML・XState

確認済み:

- SCXML 1.0 は W3C 勧告（2015）。Harel のステートチャートの考えに基づく XML 形式で、複合状態と並行状態（`<parallel>`）を持つ。
- XState の `xstate/graph` は、機械の状態と遷移を辿って、イベントの列（パス）を作る。`getShortestPaths` は到達できる各状態への最短の道を 1 本ずつ、`getSimplePaths` は輪のない道をすべて返す。後者は遷移の網羅に向く。`createTestModel` は、パスを作り、各パスの `test` で画面に当てる。`@xstate/graph` は、いまは `xstate` 本体の `xstate/graph` に含まれる（確認済み）。`@xstate/test` の機能がそこに統合されたという記述は、取得したページでは確認できなかった（未確認）。context があると状態が無限になるので、`stopWhen` や `limit` で打ち切る。Stately Studio は Playwright・Vitest 用のテストの道も作れる。

所見:

- XState のモデルベーステストは「状態機械から経路を作り、画面で実行して、各状態の表明を確かめる」もの。uso800 の `testgen`（受け入れるべきログと拒むべきログを出す）と目的が近い。違いは、uso800 は拒むべきケース（ガードの否定）も作ること、時相の性質（活性・公平性）を調べられること。
- XState の機械（JSON）から `.uso` を作る取り込みも考えられる。ただし、context の扱いが無限になりやすい（上記）ので、画面の状態だけを写す。未確認: XState の機械の JSON 形式の細部。

### 2.4 Web のナビゲーションの検査

確認済み（FormTester は論文の PDF の要旨と本文）:

- FormTester（Dixit・Lutteroth・Weber、2015）は、テスト対象のモデルに到達性解析をかけて、不具合で到達できなくなったページや操作を見つける（確認済み）。モデルは、手で書いたテストケースから復元する（記録したセッションから作るのではない。Round 28 第 2 段で訂正）。
- クローラーでナビゲーションモデルを作る研究では、クローラーが届かない部分があり、モデルが全体を覆わないことが課題とされる。
- Playwright と XState を組み合わせた実務の記事は、「モデルは小さく保て。大きいと管理できなくなる」と述べる。

所見: 「到達できない画面（入る辺がない）」「行き止まり（出る辺がない）」は、グラフの検査で足りる（6.1 の `flow.uso`）。uso800 の意味があるのは、遷移に条件・状態（ログイン済みか）・時相の性質がつくとき。

### 2.5 Alloy・Event-B で UI を書いた例

確認済み（検索結果の要旨のみ）:

- 問題フレームの事例（Alloy）で、コースのページ間のナビゲーション（目次・前へ・次へのボタン）を、クリックの制約として書いた例がある。
- タスクモデルの論文が、Alloy Analyzer で対話システムをシミュレーションし、対話の性質を検査して、反例を操作の場面として見せる。
- Android の GUI テストのパターンを Alloy で仕様化・解析した論文（arXiv 2209.01741）がある。
- Web アプリの画面遷移を Alloy で書いた例は、見つからなかった（未確認）。

所見: Event-B の UI への応用は、今回の検索では具体的な出典を確認できなかった（未確認）。Alloy 側でも、UI の検査に使った例は少なく、標準のライブラリはない。uso800 に標準ライブラリを用意する意味はここにある。

### 出典（2 章）

- PVSio-web・IVY 関連（Masci ら）: https://link.springer.com/10.1007/978-3-319-63194-3_14 、https://webarchive.di.uminho.pt/haslab.uminho.pt/masci/files/newtemplates-r1v7b.pdf 、https://webarchive.di.uminho.pt/haslab.uminho.pt/masci/files/masci-fhies14.pdf
- Rushby（モード混乱）: https://www.csl.sri.com/~rushby/abstracts/ress02
- SCXML: https://www.w3.org/TR/scxml/
- xstate/graph: https://stately.ai/docs/xstate-graph 、https://stately.ai/docs/xstate-test
- FormTester: https://www.cs.auckland.ac.nz/~lutteroth/publications/DixitLutterothWeber2015-FormTester.pdf
- Playwright と XState の記事: https://dev.to/ryanroselloog/model-based-testing-using-playwright-and-xstate-what-ive-learnt-so-far-4180
- Alloy の GUI テストのパターン: https://arxiv.org/pdf/2209.01741

## 3. デザインシステムの検査

確認済み（検索結果の要旨のみ）:

- Design Lint（Figma のオープンソースのプラグイン）は、既定ではスタイルを使っていないレイヤーだけを見つける。カスタム規則の仕組みがある（確認済み: README）。CI の道具ではなく Figma のプラグイン。
- Figma 自身の色のコントラスト検査があり、AA・AAA を選べる。
- FigmaLint（第三者のプラグイン）は、WCAG のコントラスト比・タッチの大きさ・フォーカスの印・文字の大きさと、変数・スタイルの使用、直書きの値を検出する。
- エクスポートしたトークン（JSON や Style Dictionary の出力）を CI で検査する道具は、今回の検索では見つからなかった。

確認済み（Figma の変数 API。公式文書を取得し、Round 28 第 2 段で確認）:

- 変数の取得（`GET /v1/files/:file_key/variables/local`・`.../published`）は、「Enterprise の組織のフルメンバー」が対象で、`file_variables:read` の権限が要る。作成・更新・削除の `POST` も Enterprise で、`file_variables:write` と、ファイルの編集権限が要る。2026 年 1 月のフォーラムの投稿も、いまも Enterprise が要ると報告している。Enterprise でない場合は、プラグインの中から変数を読む道になる。

所見:

- **何が形式的に書けるか**。(a) トークンの参照の整合（すべての色トークンが定義済み・循環参照がない・モードごとに値がある）は、関係と閉包で書ける。(b) 「コンポーネント X はこの親の中でだけ使う」「ボタンは 1 画面に主役が 1 つ」のような使い方の規則は、sig と関係の制約。(c) ナビゲーションの一貫性（同じ名前のリンクは同じ先、全画面にヘッダーのホームへのリンク）は関係の制約。(d) WCAG のコントラスト比は、相対輝度の計算（べき乗を含む）が要るので、uso800 の整数の表現には載せにくい。前処理で「色の組ごとの比と AA の合否」を関係として渡し、uso800 は「どの組がどの画面で使われるか」を検査するのが現実的。
- 規則の機械検査は lint が強い。uso800 を使う理由は、規則に「どの状態でも」「いつか必ず」のような時相が入るときと、規則どうしの矛盾を `run` で調べたいときに絞られる。
- アクセシビリティの形式化は、今回の検索では具体的な論文を確認していない（未確認）。キーボード操作で全画面に到達できる、フォーカスの罠がない、は画面遷移の性質（到達性・戻れること）として書ける。

### 出典（3 章）

- Design Lint: https://www.github.com/destefanis/design-lint
- Figma のコントラスト検査: https://www.figma.com/solutions/ai-accessibility-checker/
- 変数 API: https://developers.figma.com/docs/rest-api/variables-endpoints
- FigmaLint: https://www.southleft.com/insights/design-systems/designing-for-developers-introducing-figmalint

## 4. Figma からの取り込み

### 4.1 取れるもの

確認済み（公式ページの取得）:

- REST API のノードの型の文書に、FRAME の `interactions`（「このノードのプロトタイプの操作と、その操作の振る舞い」の一覧）、FRAME と VECTOR の `transitionNodeID`（遷移先のノード ID）、CANVAS の `flowStartingPoints`（プロトタイプの設定にある、フローの開始点の配列）がある。`interactions` の型は `Interaction[]`（`trigger` と `actions` の組。確認済み: REST API のプロパティの型のページ）。
- プラグイン API の `Reaction` は、`trigger`（どう起こすか）と `actions`（何が起こるか）の組。単数の `action` は非推奨。
- `Trigger` の種類（プラグイン API の 12 種。確認済み）: `ON_CLICK`・`ON_HOVER`・`ON_PRESS`・`ON_DRAG`・`ON_MEDIA_END`・`AFTER_TIMEOUT`（ミリ秒）・`MOUSE_UP`・`MOUSE_DOWN`・`MOUSE_ENTER`・`MOUSE_LEAVE`（遅延つき）・`ON_KEY_DOWN`（キーコード）・`ON_MEDIA_HIT`。REST API の型のページの一覧は、`ON_KEY_UP` を持ち、`ON_MEDIA_HIT` は本文にあるが一覧にない（両者でずれがある。確認済み）。
- `Action` の種類（8 種）: `BACK`・`CLOSE`（最前面のオーバーレイを閉じる）・`URL`・`UPDATE_MEDIA_RUNTIME`・`SET_VARIABLE`・`SET_VARIABLE_MODE`・`CONDITIONAL`（条件つきのブロック）・`NODE`。`NODE` は `destinationId`・`navigation`・`transition` を持ち、`navigation` は `NAVIGATE`（画面を置き換え、オーバーレイを閉じる）・`OVERLAY`（オーバーレイで開く）・`SWAP`・`SCROLL_TO`・`CHANGE_TO`（インスタンスの variant を変える）。
- 公式の MCP サーバー（リモートは `https://mcp.figma.com/mcp`）の `get_metadata` は、レイヤー ID・名前・種類・位置・大きさの軽い XML。`get_design_context` はコード生成の参考。`get_variable_defs` は選択に使われている変数とスタイル。ツールの説明ページには、プロトタイプの遷移・トリガー・リアクションの記述がない（確認済み。読み取りのツールは 20 個で、`get_motion_context` はキーフレームの動きであり遷移ではない。`reactions` の語はコメントへの絵文字の反応にだけ出る）。`get_metadata` は「`use_figma` ならもっと詳しく調べられる」と案内している。
- Figma のフォーラムに、MCP でプロトタイプの操作を取れるようにしてほしいという要望（2026 年 2 月 16 日。返信なし）と、スキルでプロトタイプを辿ろうとして MCP から使える出力が得られなかったという報告（2026 年 3 月 21 日。5 月に同じ悩みの返信が 1 件、解決策なし）がある（確認済み: フォーラムのページ）。

所見:

- 公式 MCP の説明にないだけで、返る XML に属性として入っている可能性は残る（未確認。実際のファイルで `get_metadata` を呼べば確かめられる。今回は Figma のファイルがなく、呼んでいない）。説明ページ上は `get_metadata` は「ID・名前・種類・位置・大きさ」のみ。`use_figma` で `node.reactions` を読めるかも未確認。
- 確実な道は、(1) REST API（`GET /v1/files/:key`。トークンが要る）の JSON から `interactions`・`flowStartingPoints` を読む、(2) Figma のプラグインの中で `node.reactions` を読んで JSON に出す、の 2 つ。(2) はファイルの共有範囲に左右されない。

### 4.2 関係のインスタンスへの写し方（所見）

| Figma | uso800 |
|---|---|
| FRAME（トップレベル。プロトタイプの画面） | `Screen` の原子 |
| FRAME のうち `OVERLAY` で開かれるもの | `Screen` の `kind = Modal` |
| `flowStartingPoints` | 初期の画面（`init`） |
| `interactions` の `NODE`/`NAVIGATE` | `edge: Screen -> Screen`（静的）、またはトリガーごとの `action` |
| `BACK`・`CLOSE` | 履歴の列（`seq`）を使う `action`、または「開いた元の画面」の関係 |
| `CONDITIONAL`・`SET_VARIABLE` | 画面の状態の `var`（真偽）と `action` のガード・更新 |
| コンポーネントのインスタンス | `Component` の sig と `in: Screen` の関係 |
| 変数（トークン） | `Token` の sig と、モードごとの値の関係 |

- 静的な関係（`edge`）に写すだけなら、到達性・行き止まり・戻れることは、閉包で調べられる（6.1 の `flow.uso`）。履歴（`BACK`）と条件を入れる場合は、`var` と `action` の形にする。
- 注意: 静的な `edge` には、`BACK` の行き先（直前の画面）が入らない。`BACK` の意味は履歴に依存するので、履歴の列の `var`（または 1 段前の画面の `var`）が要る。
- 注意: トリガーが `AFTER_TIMEOUT` のとき、人の操作なしに遷移する。公平性（`fair action`）の対象にする必要が出る。

### 出典（4 章）

- REST API のノードの型: https://developers.figma.com/docs/rest-api/file-node-types/
- Reaction・Action・Trigger（プラグイン API）: https://developers.figma.com/docs/plugins/api/Reaction 、https://developers.figma.com/docs/plugins/api/Action 、https://developers.figma.com/docs/plugins/api/Trigger
- Figma MCP サーバー: https://developers.figma.com/docs/figma-mcp-server/ 、https://developers.figma.com/docs/figma-mcp-server/tools-and-prompts/
- MCP のプロトタイプの要望（フォーラム）: https://forum.figma.com/suggest-a-feature-11/mcp-support-for-prototype-interactions-50963 、https://forum.figma.com/ask-the-community-7/unable-to-trace-figma-prototype-with-claude-code-52196
- 変数 API: https://developers.figma.com/docs/rest-api/variables-endpoints

## 5. デザインと実装の一致

確認済み: 2.3・2.4 のとおり、XState の `createTestModel` は、パスを作って画面で実行し、各状態の表明を確かめる。Playwright との組み合わせの実務の記事がある。

所見（uso800 との接続）:

1. **同じ仕様に 2 方向から照らす**。画面の状態機械の `.uso`（仕様）を真ん中に置く。
   - デザイン側: Figma の `interactions` から作った `edge`・`action` と、仕様の `action` が、同じ遷移を許すかを調べる。両方を `.uso` にして、片方に許されて他方に許されない遷移を `check` で探す（`uso800 diff` や `test --against` の考え方が使える。細部は未確認）。
   - 実装側: Playwright で画面を辿った記録（URL・見出し・表示中のモーダルから、画面の識別子を決める）を、`uso800 trace` のログの形（`states` と `actions`）に変えて通す。ずれは「遷移 2→3 は、この action では説明できない」と、そのとき許される操作の一覧つきで出る（6.1 で小さく確かめた）。
2. **画面の識別子が鍵**。実装の URL やモーダルの DOM の状態を、仕様の `Screen` の値へ写す関数が要る。これは計装コードの中身で、実装側の仕事になる（`docs/guide/implementation-testing.md` の抽象化関数の考え方と同じ）。
3. **テストの生成**。`uso800 testgen` が出す accept のケース（辿るべき遷移の列）を Playwright のテストの種にし、reject のケース（ガードが偽の操作）を「その画面にそのボタンがない・押せない」の確認に使える。`xstate/graph` のパス生成との違いは、reject を持つことと、有界の時相性質を調べること。
4. **限界**。画面の識別子の写しに隙があると、検査は空振りになる。非同期の読み込み・エラー画面・ネットワークの失敗は、状態の数を増やすので、モデルは小さく保つ（2.4 の記事の教訓）。

### 出典（5 章）

- 2 章・4 章の出典に同じ。

## 6. uso800 への示唆

### 6.1 小さな実験（いまの文法でどこまで書けたか）

置き場所: `/tmp/claude-0/r28-d/`（`ui3.uso`・`bug1.uso`〜`bug3.uso`・`flow.uso`・`good.json`・`good2.json`）。

1. **画面遷移（ログイン → 一覧 → 詳細 → 削除の確認モーダル）**。`enum Screen`、`one sig UI { var screen, var deleted }`、7 つの `action`（`login`・`openDetail`・`back`・`askDelete`・`cancelDelete`・`confirmDelete`・`logout`）で書けた。性質は 3 つ。
   - `DeleteViaConfirm`: 削除が実行された直前の画面は確認モーダル。`always ((some UI.deleted and (not before some UI.deleted)) implies before UI.screen = ConfirmDelete)`。
   - `DetailReturnsToList`: 詳細の画面にいても、いつか一覧かログイン画面に出る。
   - `ModalCloses`: モーダルはいつか閉じる。
   - ほかに `check deadlock`（行き止まり）。
2. **結果**。正しい版（`ui3.uso`）は 4 つとも反例なし（10 steps）。`--unbounded --liveness k-liveness` でも `DetailReturnsToList` は k = 1 で「どの長さでも成り立つ」。
3. **わざと壊した版**:
   - `bug1`（確認モーダルから出る操作を消した）: `ModalCloses` と `DetailReturnsToList` が破れ、`check deadlock` が「state 3 で行き止まり」と出した。`run { eventually some UI.deleted }` は「例なし」になり、削除の機能が死んでいることも分かる。
   - `bug2`（詳細から直接削除する操作 `deleteDirect` を足した）: `DeleteViaConfirm` が破れ、反例は `login → openDetail → deleteDirect` の 3 手。理由に「state 2 で `UI.screen = ConfirmDelete` が成り立っていません」と出る。
   - `bug3`（`back` の強い公平性を外した）: `DetailReturnsToList` が破れる（詳細と確認を行き来し続ける輪）。
4. **ログの突き合わせ**。実装側の記録を模した JSON を `uso800 trace` に渡した。仕様にない `deleteDirect` は、読み込みの段階で「action `deleteDirect` は仕様にありません（あるのは: …）」（E0702）。action の名前を `askDelete` と偽ると、「遷移 2→3 は説明できません」と、変わった値と、その状態で許される操作（`back`・`askDelete`・`logout`）が出た。`uso800 testgen` は accept 3 件・reject 13 件を出した。
5. **Figma 風の静的な形**（`flow.uso`）。`sig Screen { edge: set Screen, kind: one Kind }` に遷移を入れ、`assert AllReachFromHome { Screen in (Home + (Home >> ^edge)) }` で、誰からも入れない画面（Orphan）の反例が出た。「どこからもホームに戻れる」「モーダルに出口がある」は反例なし。

**書きにくかった所**（実装との食い違いではなく、この題材での使いにくさの記録）:

- 「どの画面からも一覧に戻れる」は、本来「どの状態からも、行き先を選べば一覧に着く経路がある」という分岐時間（CTL の `AG EF`）の性質。uso800 は線形時間（LTL）なので、そのままは書けない。代わりに (a) 公平性を仮定した `eventually`（`strong fair action back`。弱い公平性では足りず、実験でも `bug3` で破れた）か、(b) 静的な `edge` の閉包（上の 5.）で近似した。人にとっては、「公平性の仮定が何を意味するか」を説明しないと、この性質の読み方が伝わらない。`enabled` を使った「可能性」の言い方は、別の機能（`uso800 enabled`）に切り出されている（今回は未使用）。
- 初回の書き方では、フレーム条件の警告 E0410 が全 action で出た（`UI.screen'` のように引数を介さないと、残りの部分が「変わらない」にならないという警告）。`one sig` でも、引数 `u: UI` を取って `u.screen'` と書く必要があった。UI の単一状態を書く題材では、毎回この形にするので、型集（標準ライブラリ）の側でテンプレートを用意するとよい。
- ゴースト変数（`deleted`）を使った。**ただし必須ではなかった**（Round 28 第 2 段で訂正）。操作の発生 `a[args]` は、有界の `check`・`run` の表明の中に書ける（grammar.md の 21.1・21.4。`always` の中身に入れてよい）。`always (all u: UI | confirmDelete[u] implies u.screen = ConfirmDelete)` は、正しい版で反例なし、`deleteDirect` を混ぜた版で破れる（再実験で確認）。発生が書けないのは、無界の検査（`unbounded steps`）・`check inductive`（E0390・E0420）・Lean への書き出し（E0615）のとき。無界の検査でも使いたい性質だけ、ゴースト変数が要る。ゴースト変数を使った版では、何も起きないステップ（stuttering）で値が残るので、初回は「立ち上がりの 1 回だけ」を見る式（`not before some UI.deleted`）に直す必要があった。最初に書いた性質（`UI.deleted'` を使う形）は、誤った反例を出した（自分の書き間違い）。
- `fact` は使えない（E0501）。`invariant` に置き換える。`s.*edge` のような右辺に関係の式を置く形は使えず、`s >> ^edge` と書く。Alloy 経験者は最初につまずく（診断の文面に修正案が出るので、立ち直りは早かった）。
- 図: `one sig Home in Screen` のような部分集合の sig は、図では原子が `S0` と出て、`Home` の名前にならなかった（`in` の仕様）。画面の名前を原子の名前として見せたいなら、`enum` か `one sig ... extends` を使う（`Login`・`Detail` は名前のまま出た）。

### 6.2 候補ごとの評価

**候補 A: 画面遷移の標準ライブラリ（`util/screen` のような型と述語の集まり）**

- 何の話か: `Screen`・`Modal`・`Transition` の型と、「到達できる」「行き止まりがない」「戻れる」「モーダルは閉じられる」「破壊的な操作の前に確認がある」などの述語・表明の雛形を、`module` として用意する（grammar.md の 15 章の標準ライブラリの仕組みを使う）。
- よい点: いまの文法で足りる（6.1）。新しい言語機能が要らない。UI 担当者が、仕様の書き方より先に「検査したい性質」を選べる。
- 気になる点: 画面ごとに `action` を書く必要があり、フレーム条件の書き方（`u.screen'`）が冗長。型集の「雛形」と「利用者の仕様」のつなぎ方（`open` と引数）が、実際に使いやすいかは未確認。LTL の限界（6.1）を、述語の名前と説明でどう伝えるかが要る。
- おすすめ: **高い**。コストが小さく、効果が見える。まず 5〜6 個の述語から。

**候補 B: Figma のフローから `.uso` を作る取り込み**

- 何の話か: Figma の REST API の JSON（`interactions`・`flowStartingPoints`）か、プラグインが吐いた JSON から、`Screen` と `edge`（または `action`）の `.uso` を生成する小さな変換器（別の CLI か `uso800 import figma`）。
- よい点: デザインの段階で、到達できない画面・行き止まり・確認の抜けを見つけられる。要件の段階（`docs/manual/12`）より前の、デザインレビューに使える。
- 気になる点: 公式の MCP の読み取りのツールからは取れない（確認済み。`use_figma` 経由は未確認。4.1）。REST API のトークンが前提で、`interactions` の型は確認済み（`trigger` と `actions`）。`BACK`・`CONDITIONAL`・オーバーレイの意味の写しを、いくつか決める必要がある（4.2）。Figma の仕様が変わると壊れる。
- おすすめ: **中**。A の後に、変換の対象を `NODE`/`NAVIGATE`・`OVERLAY`・`CLOSE`・`BACK` に絞って試作する。実際の Figma のファイルで `interactions` が取れるかを先に確かめる（ユーザーの確認が要る）。

**候補 C: 性質の型集（「どの画面からもホームに戻れる」「モーダルは必ず閉じられる」「破壊的な操作の前に確認がある」など）**

- 何の話か: A の述語に、読み方の説明と反例の例をつけた「UI の設計レビュー用のチェックリスト」。`docs/guide/` の手引きと、`examples/` の見本として出す。要件の段階（`X.requirements.md`）の表の形に合わせて、要件 ID と対応づける。
- よい点: 文書と見本だけでも価値がある。モード混乱・到達不能・行き止まり・確認の抜けという、UI の設計でよく言われる問題の名前と、uso800 の表明が 1 対 1 になる。
- 気になる点: 「分岐時間の性質を線形時間でどう言うか」の説明を、利用者に分かる言葉でしなければならない。性質を足しすぎると、検査が遅くなる。
- おすすめ: **高い**（A とセット）。

**候補 D: Playwright の画面遷移のログを `uso800 trace` に通す**

- 何の話か: Playwright のテストが辿った画面の列を、`trace` のログ JSON にして仕様と突き合わせる手引き（`docs/guide/` に 1 本）と、小さな例（`examples/` に TypeScript のスクリプト。`order-impl-ts` と同じ形）。
- よい点: コードを足さずに、手引きと見本だけで始められる。実装との突き合わせという、uso800 の既存の強みに乗れる。部分ログ（`unobserved`）で、画面の識別子が取れない所を扱える。
- 気になる点: 画面の識別子の写しが、毎回の実装ごとの作業になる。非同期の読み込み中の状態を、画面とみなすかの決めが要る。Playwright の実物を、この環境で動かして確かめていない（CLAUDE.md には Playwright と Chromium があると書かれているので、手元で確かめられる）。
- おすすめ: **高い**（コストが最も小さい）。A・C の見本ができたら、同じ見本で続ける。

**候補 E: XState の機械・SCXML の取り込み**

- 何の話か: XState の機械の JSON や SCXML から、`.uso` の `action` と `enum` を作る。
- よい点: すでに XState で UI を書いている開発者には、入口が低い。
- 気になる点: context（任意の値）をどう切り捨てるかが難しい。XState の機械の JSON の形の細部は未確認。Quint の ITF のように、既存の仕組みがある（`itf`）のに比べ、XState の利用者数と引き換えにできる効果が不明。
- おすすめ: **低い**（利用者の要望が出てから）。

**候補 F: デザインシステムの規則（コントラスト・トークン）の検査**

- 何の話か: トークンの整合や、コンポーネントの使い方の規則を、関係の制約として書く。
- よい点: 時相をまたぐ規則と、規則どうしの矛盾の検査には向く。
- 気になる点: 既存の lint（Design Lint・FigmaLint）と、Figma 自身のコントラスト検査が先にある。コントラストは小数の計算で、uso800 は前処理に頼る。uso800 でやる利点が薄い。
- おすすめ: **低い**。やるなら、トークンの参照の整合と、画面ごとのコンポーネントの使い方を 1 つの見本にする程度。

### 6.3 推奨の順序（所見）

1. 候補 A と C を 1 つのラウンドで作る（`util/screen` と、性質の型集の見本・手引き）。
2. 続けて D（Playwright の手引きと例）。
3. Figma の実ファイルで `interactions` が取れるかを確かめてから、B を試作する。
4. E・F は要望が出てから。

### 6.4 ユーザーに確認したいこと

- 想定する利用者は、デザイナーか、フロントエンドの開発者か。A・C・D は後者、B は前者に向く。
- Figma のファイル（またはトークン）を、この調査の続きで使ってよいか。使えれば、B の入力が取れるか（`get_metadata` や REST API）を実際に確かめられる。
- 分岐時間の性質（`AG EF`）を言える機能は、必要か。必要なら、別のラウンドで設計する（コストが大きい）。いまは公平性と閉包で足りる。

### 出典（6 章）

- 実験の材料は、リポジトリの `examples/order.uso`・`docs/spec/conformance.md`・`docs/spec/grammar.md` と、`/tmp/claude-0/r28-d/` の `.uso`・`.json`。外部の出典は 2〜4 章に同じ。

## 確かめ直し（Round 28 第 2 段）

確かめた日: 2026-12-01。別の担当が、書いた人の結論に頼らず、公式文書と実験を取り直した。

**実験の再現**: `target/debug/uso800 check <file> --all` で `/tmp/claude-0/r28-d/` を再実行した。`ui3.uso` は 4 コマンドとも反例なし（10 steps）で、`--unbounded --liveness k-liveness` でも `DetailReturnsToList`・`ModalCloses` は k = 1 で成り立つ。`bug1.uso` は `ModalCloses`・`DetailReturnsToList` が破れ、`check deadlock` が「state 3 で行き止まり」、`run { eventually some UI.deleted }` は例なし。`bug2.uso` は `DeleteViaConfirm` が破れる（`login → openDetail → deleteDirect`）。`bug3.uso` は `DetailReturnsToList` が破れる。`flow.uso` は Orphan の反例。`ui.uso` は E0410 の警告が全 action に出る。`trace` は `deleteDirect` で E0702、`askDelete` と偽ると「遷移 2→3」の不一致と、許される操作 `back`・`askDelete`・`logout`。`testgen` は accept 3・reject 13。文書の結果はすべて再現した。

**直した所**:

| 何を | 資料 | どう直したか |
|---|---|---|
| 「操作の発生を表明に書けない」（6.1 のゴースト変数の理由） | grammar.md の 21.1・21.4、再実験（`/tmp/claude-0/occ2.uso`・`occ3.uso`） | 誤り。有界の `check` の表明には書ける。ゴースト変数は必須でなく、無界の検査のときだけ要る、に直した。候補 A の型集は発生を使った述語で書ける |
| 変数 API が Enterprise 限定か | developers.figma.com の variables-endpoints、2026 年 1 月のフォーラムの報告 | 「変更の有無は未確認」を「確認済み」に。書き込み（POST）も Enterprise で `file_variables:write` が要る旨を足した |
| `interactions` の型 | REST API のプロパティの型のページ | `Interaction[]`（`trigger` と `actions`）を確認済みに。REST の Trigger の一覧は `ON_KEY_UP` を持ち、プラグイン API と少しずれる旨を足した |
| Trigger 12 種・Action 8 種・`navigation` 5 種 | プラグイン API の Trigger・Action のページ | そのとおりと確認済み |
| 公式 MCP がプロトタイプの遷移を返すか | Figma MCP の tools-and-prompts のページ（読み取り 20 個・書き込み 15 個・Weave 9 個・プロンプト 1 個）と概要のページ | 読み取りのツールには遷移を返すものが無いことを確認済みに。一方 `use_figma` は「ファイルの内容を調べる」とあり、`reactions` を読めるかは未確認、と足した（結論の「取れない可能性が高い」を弱めた） |
| フォーラムの 2 件 | forum.figma.com の 2 つのページ | 日付（2026-02-16・2026-03-21）と返信の有無を確認済みに |
| FormTester | 論文の PDF | 到達性解析は確認済み。モデルの出所は「記録したセッション」でなく「手で書いたテストケース」に訂正 |
| Design Lint | GitHub の README | 既定はスタイル未使用の検出のみ、カスタム規則あり、を確認済みに |
| PVSio-web の「9 機器・6 社・30 件」 | 検索結果の要約（論文の題名と要旨の言い換え）。Springer のページは認証で取得できず | 要旨のみのまま |
| Rushby（2002）、SCXML（2015 年 9 月 1 日の W3C 勧告・`<parallel>`）、xstate/graph の 5 つの語 | SRI の要旨・W3C・Stately の文書 | 確認済み。ただし「`@xstate/test` が `xstate/graph` に統合」は、取得したページに `@xstate/graph` の統合の記述のみで、`@xstate/test` の記述は無かった（未確認に落とした） |

**確かめられなかったまま**: リモートの MCP の URL（`https://mcp.figma.com/mcp`）、Figma 自身のコントラスト検査・FigmaLint の機能、Alloy でのナビゲーションの例、Event-B での UI の例、Playwright と XState の記事の中身。

**結論への影響**: おすすめの順（A と C → D → 実ファイルで確認してから B → E・F は後）は変えない。ただし 2 点を足す。(1) 候補 A・C の述語は、操作の発生を使えば短く書ける（有界の検査のとき）。ゴースト変数の説明が要らなくなり、型集が書きやすくなる。(2) 候補 B の入力は、REST API・プラグインに加え、MCP の `use_figma` 経由で `reactions` が読めるかも、実ファイルでの確認の項目に入れる。「公式の MCP から取れない」は、読み取りのツールについてだけ確認済みで、`use_figma` については未確認。
