# 13. Electrum と関連する道具の調査（Round 18）

調査日: 2026-11-25。「確認した」は下記の一次資料を実際に読んで確かめたこと、「所見」は調査者の推論、「未確認」は一次資料で確かめられなかったこと。
Forge と Quint は別の担当が調べる（このファイルは Electrum だけ）。Electrum の時相の中身は [03-temporal.md](03-temporal.md)（Round 2）が浅く調べているので、ここでは重ならない部分と、Round 17（無界の検査・公平性）のあとに足りないものを中心に書く。
Electrum・Pardinus・Electrod のコードは読んでいない（持ち込まない）。論文と README・文書だけを読んだ。

## 1. 要点（結論）

- Electrum は Alloy 6 の時相の部分（`var`・`'`・LTL と過去の演算子・ラッソ・`steps`）の元になった研究で、Alloy 6 に取り込まれた（Electrum 1 は 1.2.2（2019 年 7 月）で更新終了、Electrum 2 は Alloy 5 ベースのまま）。uso800 は、時相の言語機能（T01〜T07）・安全性の無界の検査（C05）・公平性（X04）まで、すでに Alloy 6 とほぼ同じところまで来ている。
- 足りないのは、言語よりも**「反例・例を使って探る」道具**（Alloy 6 の `New Fork`・`New Init`・`New Config`・`New Trace`、2019 年の「いま有効なイベントの一覧」つきのシミュレーション）と、**活性の無界の検査**と、**action の発生を式の部品にすること**。
- Electrum 側の無界の検査は nuXmv の k-liveness（IC3 系）に任せている。純 Rust・単体・ブラウザという uso800 の方針では、そのまま真似できない。活性を入れるなら、自前の SAT で liveness-to-safety か k-liveness を組む道になる（費用は大）。
- action の層（ABZ 2018）は、Alloy 6 には入らなかった（Alloy 6 の言語に `act` はない）。uso800 の `action`（Round 4・7）は、この提案とほぼ同じ意味（1 歩 1 action・フレームの自動生成）で、すでに先を行っている部分がある。
- 最近の HASLab の仕事（2022〜2026）は、仕様の修復・LLM が作るテストによる仕様の検証・複数トレースの性質（ハイパープロパティ）。uso800 に直接効くのは「LLM が作るテストで仕様を検証する」の考え方（uso800 は `example`・`test expect` と Claude Code のプラグインを持っている）。

## 2. 一次資料と、確かめたこと

| 資料 | 確かめたこと |
|---|---|
| Alloy 6 の公式ページ（alloytools.org/alloy6.html） | `var`・`'`・未来と過去の演算子・ラッソ・`for M..N steps`（既定 10）・`1.. steps` が無界・NuSMV/nuXmv（利用者が別に入れる）・可視化（2 つの連続した状態を並べる・可変部分は破線・ラッソの位置の表示）・探索の 4 操作（new config / new trace / new init / new fork）・並列の分解解法（batch / parallel / hybrid） |
| Alloy 6.2.0 のリリースノート（GitHub の releases） | Electrod が整数を含む Alloy 全体を扱う。テキスト表示が連続する状態の差を強調。コマンドラインと LSP サーバー。メタ（`static$`・`var$`）。NuSMV・nuXmv の更新を勧める |
| A. Cunha, "Designing Software with Complex Configurations"（arXiv 2407.13633, 2024） | Alloy 6 の探索の 4 操作の意味の説明、有界の検査は**最短**の例・反例を返すこと、`19..19 steps` で範囲を絞る使い方、`1.. steps` で nuXmv に切り替わること、公平性は組み込みの構文がなく手で書くこと、Echo プロトコルでの時間（安全性は nuXmv で 5 ノード約 1 分、TLC は 13 分。公平性つきの停止性は 4 ノードで約 20 分かかり、TLC より遅い） |
| N. Macedo ら, "Pardinus: A temporal relational model finder"（JAR 2022。nmacedo.github.io/pubs/JAR22.pdf） | 有界（SAT）と完全（SMV）の 2 つのエンジン、nuXmv の完全検査は k-liveness（`check_ltlspec_ic3`）、**経路の反復**（`solveTRLC`・`solveTRLP`、同じ無限の振る舞いを表す別のラッソを除く）、**状態ごとの対称性の除去**（遅く変わるほうを優先）、**分解解法**（先に構造（不変の関係）を解いてから、構造ごとに振る舞いを解く。記号的な範囲（symbolic bounds）・並列）、過去の演算子は入れ子の深さ分だけ輪を展開 |
| J. Brunel ら, "Simulation under Arbitrary Temporal Logic Constraints"（F-IDE 2019, arXiv 1912.10634） | 「いま有効なイベントの型」を状態ごとに問い合わせて、緑（有効）・赤（無効）で見せる。前の状態・後の状態・同じ型の別の引数・別の型のイベントを選び直す 4 つの操作。イベントに `modifies` をつけた Electrum の試作 |
| J. Brunel ら, "Proposition of an Action Layer for Electrum"（ABZ 2018, HAL hal-01774920） | `act` と `modifies`、1 歩ちょうど 1 つの action（interleaving）、stuttering は既定で入れず `act skip {}` で足す、引数は 1 つの原子だけ（集合は不可）、`act` は糖衣で Electrum に翻訳される、action の発生を制約の中で参照できる |
| N. Macedo ら, "Lightweight Specification and Analysis of Dynamic Systems with Rich Configurations"（FSE 2016）。一部だけ読んだ | 有界と無界の 2 つの意味、無界は nuXmv の k-liveness（IC3 系）に SMV を渡して検査する |
| Electrum（github.com/haslab/Electrum）・Electrum 2（github.com/haslab/Electrum2）・haslab.github.io/Electrum | Electrum 1 は 1.2.2（2019 年 7 月）で終了。Electrum 2 は Alloy 5 ベース（最新の安定版 2.1.5）。Electrod は 2.1.2 から同梱、NuSMV・nuXmv は別に入れる。action 付きの版は「試作・検討中」 |
| Electrod（github.com/grayswandyr/electrod） | 関係の一階論理と LTL のモデルを NuSMV・nuXmv の問題に変える。ONERA（Mozilla Public License 2.0）。Alloy 6 の裏方として使う |
| Pardinus（github.com/haslab/Pardinus） | MIT。目標指向のモデル探索（target-oriented）、記号的な範囲、分解・並列、Electrod での無界。最後のリリースは 1.2.0（2020 年 8 月） |
| N. Macedo・H. Pacheco, "Model checking of hyperproperties for high-level relational models"（arXiv 2512.12024。v1 は 2025 年 12 月、v3 は 2026 年 9 月と表示） | HyperPardinus・HyperSMV。トレースに量化する（`trace sig`）。Alloy の最小の拡張として定義。HyperLTL の既存の検査器に頼る |
| J. Cerqueira ら, "Timely specification repair for Alloy 6?"（SEFM 2022） | 時相の仕様の最初の変異に基づく修復。以前に見つかった反例を評価器で当てて候補を速く捨てる |
| A. Cunha・N. Macedo, "Validating Formal Specifications with LLM-generated Test Cases"（arXiv 2510.23350, 2025 年 10 月・2026 年 2 月に改訂） | LLM が自然言語の要求から正例・負例のテストを作り、仕様を検証する。対象は構造の要求（時相ではない）。GPT-5 は「かなり有効」と述べる（具体的な数字は要約のページでは確かめられなかった） |
| Y. Xia ら, "Avoiding the Shoals - A New Approach to Liveness Checking"（CAV 2024, FBK） | `rlive`: 活性を安全性の検査の列に直す SAT ベースの方式。FAIR・k-Liveness などより速いと**著者が**報告している（nuXmv の上の実装） |

## 3. Electrum（と関連する道具）の機能の一覧

| ID | 機能 | 中身 | 出典 |
|---|---|---|---|
| E01 | 可変の sig・フィールド | `var`。付けないものは構造（不変） | Alloy 6 のページ |
| E02 | プライム | `e'`（式全体の次状態。TLA+ と違い、任意の式に付けられ、時相演算子と自由に組める。stutter 不変性の保証なし） | Cunha 2024 |
| E03 | 未来・過去の LTL | `always`・`eventually`・`after`・`until`・`releases`・`;`、`before`・`historically`・`once`・`since`・`triggered` | Alloy 6 のページ |
| E04 | ラッソと有界検査 | `(k, l)`-ループ、`for M..N steps`、短い長さから探して**最短**を返す | Alloy 6 のページ・Cunha 2024・JAR22 |
| E05 | 無界の検査 | `1.. steps`。Electrod が SMV に変換し、NuSMV（CTL への還元）か nuXmv（k-liveness）が決着をつける。**活性も扱える** | Alloy 6 のページ・JAR22 |
| E06 | 公平性 | 構文なし。`eventually always enabled implies always eventually Next` のように手で書く | Cunha 2024 |
| E07 | action 層（Electrum の提案） | `act`・`modifies`・interleaving・stuttering は `act skip {}`・発生の参照 | ABZ 2018 |
| E08 | 探索 4 操作（Alloy 6 の可視化） | new config（別の構造）・new trace（同じ構造で別の経路）・new init（同じ構造で別の初期状態）・new fork（いまの状態までは同じで、そこから先が違う） | Alloy 6 のページ・Cunha 2024・JAR22 |
| E09 | 同型な経路を返さない反復 | 原子の入れ替えに加えて、同じ無限の振る舞いを表す別のラッソ（輪の展開数・戻り先が違うだけ）も除く | JAR22 |
| E10 | 状態ごとの対称性の除去 | 「それまでの状態すべてで対称な原子」だけを入れ替えとして扱い、変化を遅い状態に寄せる | JAR22 |
| E11 | シミュレーションと「いま有効なイベント」 | 状態を選ぶと、バックグラウンドで検査器に問い合わせて、続けられるイベントの型を緑・赤で示す。公平性などの時相の制約をつけたままシミュレーションできる | F-IDE 2019 |
| E12 | 時相の可視化 | 2 つの連続する状態を並べる・ラッソの位置・可変部分の破線・（6.2.0）テキスト表示で状態間の差を強調・色の維持 | Alloy 6 のページ・6.2.0 のリリースノート |
| E13 | 分解解法・記号的な範囲・並列 | 先に構造（不変の関係）を解き、構造ごとに振る舞いを（並列に）解く。可変の関係の範囲を、不変の関係を使った式で書く | JAR22・Alloy 6 のページ |
| E14 | 目標指向のモデル探索 | 「目標に近い解」を探す（Pardinus。Alloy 6 の GUI では使われない。用途は修復など） | Pardinus の README（詳細は未確認） |
| E15 | 評価器 | 現在のインスタンスで式を評価。時相では `r` が現在、`r'` が次 | Alloy のドキュメント（[05](05-visualization.md)） |
| E16 | 複数トレースの性質（ハイパープロパティ） | `trace sig`・トレースへの量化（HyperPardinus） | arXiv 2512.12024 |
| E17 | 仕様の修復 | 変異 + 以前の反例による枝刈り（Alloy4Fun のような教育向け） | SEFM 2022 |
| E18 | LLM が作るテストで仕様を検証 | 要求から正例・負例を作って、仕様に当てる（構造の要求。時相は対象外） | arXiv 2510.23350 |
| E19 | メタ・CLI・LSP | `static$`・`var$`、コマンドライン、LSP（Alloy 6.2.0） | 6.2.0 のリリースノート |

## 4. uso800 との比較

「あり・一部・なし」の根拠は `docs/traceability.html`（ID）と `docs/spec/grammar.md` の章。

| 機能 | Electrum・Alloy 6 | uso800 | 差 |
|---|---|---|---|
| E01〜E03 時相の言語 | 上のとおり | あり（T01〜T07。過去・`releases`・`;` は Round 16） | なし。Alloy 6.2.0 との差分テストで一致（X16） |
| E04 有界の検査・最短の反例 | `M..N steps`、最短 | 一部（`N steps` だけ。短い長さから探し直して最短。grammar.md 10 章） | `M..N steps`（`19..19` など範囲を絞る）が書けない。`1..` は E0201 |
| E05 無界・安全性 | nuXmv | 一部（C05。k-帰納法。grammar.md 17 章。外部の検査器なし） | 安全性だけ。決着しないことがある（`max_k`）。反例なしの証明書は付く（X15） |
| E05 無界・活性 | nuXmv の k-liveness | なし（`E0390`。grammar.md 17.3） | 活性（`eventually` など）と、公平性の下の活性の無界の検査 |
| E06 公平性 | 手書き | あり（X04。`fair action`。Alloy へは `fact` で書き出して照合） | uso800 のほうが書きやすい。無界の検査では公平性を無視する（`E0423`） |
| E07 action 層 | 提案だけ（Alloy 6 には入らなかった） | あり（X09。1 歩 1 action・フレーム自動・stutter は既定で許す（[決定] Round 5）） | 意味の違い 2 つ（下に書く）。action の**発生**を式の中で参照できるかは未確認（grammar.md に書き方がない。公平性の内部の `enabled`・`exec` は式に出していない） |
| E08 探索 4 操作 | あり（GUI） | 一部（A01: `--next N` は「いまと違う解」だけ。構造を固定する・経路を固定する・いまの状態までを固定して先を変える、はない） | **new fork**・new init・new config・new trace がない。経路の固定なしの `--next` は「別のラッソ」と「別の振る舞い」が区別できない（E09 参照） |
| E09 同型な経路を返さない | あり | 未確認（`--next` が、同じ無限の振る舞いの別のラッソ（輪の展開数・戻り先の違い）を重ねて返すかを確かめていない） | 確かめて、必要なら足す |
| E10 状態ごとの対称性の除去 | あり | 一部（A09: lex-leader。時相の仕様で状態をまたぐ比べ方をしているかは未確認） | 同上。確かめる |
| E11 いま有効なイベントの一覧 | あり（試作） | 一部（`check deadlock` と公平性は「ガードが成り立つ」を内部で持つ。X03・X04。外に出す MCP ツール・CLI はない） | 状態（または実装のログの途中）で「次に起こせる action」を出す |
| E12 時相の可視化 | 2 状態を並べる・差を強調 | 一部（A05: 前後への移動・変化したセルの強調・ブラウザの図。Round 15・17） | 「2 状態を並べる」見せ方があるかは未確認 |
| E13 分解解法・記号的な範囲 | あり（並列） | なし | 単一スレッドの WASM・小さい題材では効果が小さいと見られる（所見） |
| E14 目標指向の探索 | あり | なし | uso800 の目的では急がない |
| E15 評価器 | あり | あり（A06。`uso800 eval`・MCP） | なし |
| E16 ハイパープロパティ | あり（2025〜2026） | なし | uso800 の目的から遠い |
| E17 仕様の修復 | あり | なし（X07 `diff_spec` は「弱めたか」の判定） | Claude が直す前提なので、道具は検査と説明に集中する |
| E18 LLM のテストで検証 | 研究 | 一部（X01 `example`・`test expect`。Claude Code のプラグイン（X18）） | プラグインの手順（skill）として整える余地 |
| E19 CLI・LSP | あり | CLI・MCP・ブラウザはあり。LSP はなし（未調査） | 本調査の範囲外 |

**意味の違い（action 層と uso800 の `action`）**

| 点 | Electrum の action 層 | uso800 |
|---|---|---|
| stuttering | 既定で入れない（`act skip {}` で足す） | 既定で入れる（TLA+ と同じ。`option stutter = off` で切る。[決定] Round 5） |
| 引数 | 1 つの原子だけ（集合は不可） | 原子（`seq` や `set` も書ける。公平性の「引数の組ごと」は 1 つの原子の引数だけ。E0422） |
| フレーム | `modifies` に書いたものだけが変わりうる | 本体で触れなかった値は自動で変わらない（行単位。Round 5） |
| 発生の参照 | 制約の中で書ける（論文より） | 未確認 |

## 5. uso800 に足す候補（すべて **[案]**）

優先度は、uso800 の目的（仕様の嘘を見つける・実装とのずれを探す・Lean 4 と組み合わせる）への効き方で付けた。決めつけない。確認は Round 18 のまとめでする。

### 候補 A: 探索の 4 操作（fork・init・config・trace）

- **できるようになること**: 「ここまでは同じで、ここから先が違う」例・反例（`fork`）、同じ構造で別の初期状態（`init`）、別の構造（`config`）、同じ構造で別の経路（`trace`）を取り出す。CLI は `uso800 run|check … --next N --fork K`（K は状態の添字）、MCP は前の結果 JSON と操作名を渡す形（[案]）。
- **効き方**: 仕様の嘘を見つけるときは、1 つの反例の周りを探すことが多い（Alloy 6 の公式ページ・Cunha 2024 もこの使い方を勧めている）。Claude が反例を見て「この状態の次に起こせる別のことは？」と聞ける。`testgen` の「本質的に違うケース」も、構造を固定したまま経路だけを変える、といった絞り方ができる。
- **費用**: 小〜中。新しいソルバーは要らない。いまの CNF に「状態 0〜K は前の解と同じ」「構造は同じ（または違う）」「いまの解は除く」という節を足すだけ（JAR22 の定義に近いが、実装は自分で書く）。結果 JSON にどの構造・初期状態か（スコープの中の部分）を表す印が要る。
- **危険**: 小。意味の違いは出ない（既存の検査に条件を足すだけ）。`--next` の対称性の除去との兼ね合い（解の数が変わる）に注意。
- **優先度**: 高。

### 候補 B: 「いま有効な action」の一覧（状態・実装のログの途中から）

- **できるようになること**: 反例・例の状態 `i` で、どの action が（どの引数で）起こせるかを列挙する。`uso800 enabled spec.uso --state i`（[案]）と MCP ツール。実装のログ（`trace`）の途中でも、「ここから仕様は何を許すか」を返す。
- **効き方**: 実装とのずれを探すとき、ログが拒否された直後に「仕様が許す次の action」が出ると、ずれの原因が読める（いま `trace` はずれた遷移と action ごとの合わない理由を出す）。F-IDE 2019 の「緑・赤」の考え方。
- **費用**: 小。ガードの評価は `check deadlock` と公平性（X03・X04）がすでに持っている。引数の列挙は評価器で足りる。
- **危険**: 小。ガードは「本体の連言のうち `'` と時相演算子を含まないもの」という過大近似（Round 7）。本体が矛盾する action も「有効」と出る。この点を結果に書く。
- **優先度**: 高（候補 A と一緒に作ると安い）。

### 候補 C: action の発生を式の部品にする（`did`・`occurs` のような書き方）

- **できるようになること**: `always (all o: Order | ship[o] implies once pay[o])` のように、遷移そのものを時相の式に書ける（SE-LTL の「状態とイベント」の考え方。F-IDE 2019・ABZ 2018）。書き方（`occurs ship[o]` など）は [案]。
- **効き方**: 「出荷は支払いのあとだけ」のような、状態の列ではなく**起きたこと**についての嘘が、そのまま書ける。実装のログ（action の列）の性質ともそのまま対応する。
- **費用**: 中。公平性の `exec(A)`（その状態から次の状態への遷移が A の本体とフレームを満たす）はすでにある（grammar.md 18 章）。式に出す構文と、型検査・Alloy への書き出し（`exec` を述語に展開）・Lean（`E0612`・`E0613` の延長）が要る。
- **危険**: 中。stutter と他の action の遷移は「どの action の発生でもない」と数える。Alloy 6 には構文がないので、Alloy への書き出しは展開（既存の公平性と同じやり方）。意味の細部（引数が範囲外のとき、遷移が複数の action で成り立つとき）は確認が要る。
- **優先度**: 中。

### 候補 D: 活性の無界の検査（liveness-to-safety または k-liveness）

- **できるようになること**: `check X for 3 but unbounded steps` が `eventually`・`always eventually` を含む性質（公平性の仮定つきも）に使える。いまは `E0390`。
- **効き方**: 「注文はいつか必ず出荷される」のような活性の嘘が、有界の `N steps` では「N までに見つからない」としか言えない。無界にすると「公平な実行ではどの長さでも成り立つ」と言える。Round 17 で公平性が入ったので、組になる。
- **費用**: 大。方式は 2 つ。(1) liveness-to-safety（影の状態をもう 1 組持って、ラッソを安全性に直す。状態が 2 倍になる。Biere らの研究。今回は読んでいない＝未確認）。(2) k-liveness（失敗を数える安全性の検査を k を上げて繰り返す。nuXmv が使い、JAR22 が言及。今回は元の論文を読んでいない＝未確認）。どちらも自前の SAT（k-帰納法）の上に書ける（所見）。完全性（必ず決着するか）は方式ごとに確かめる必要がある。CAV 2024 の rlive は速いと著者が報告しているが、nuXmv の中の実装で、移植の費用は未確認。
- **危険**: 中。「決着しない」が増える可能性（Round 17 の `undecided` と同じ扱い）。公平性との組み合わせが難しい（公平性は輪の上の条件で、k-liveness の「失敗の回数」と相性を見る必要がある）。証明書（X15）との接続は、安全性の部品に分けられれば再利用できるが、未確認。
- **優先度**: 中（実装の検査では安全性が主。活性は仕様の嘘を見つける用途で効く）。

### 候補 E: `M..N steps`・`exactly N steps` と、`1.. steps` の受理

- **できるようになること**: Alloy 6 の `for 19..19 steps`（長さを絞って速くする）と `for 1.. steps`（`unbounded steps` と同じ意味）が読める。
- **効き方**: Alloy の仕様・資料から持ってきた人が、そのまま書ける。Cunha 2024 の例（`19..19 steps`）が動く。
- **費用**: 小。構文解析と、探索の長さの範囲（下限を飛ばす）だけ。
- **危険**: 小。「最短の反例」の定義（下限を指定すると最短でなくなる）を結果に書く。`1..` を無界に写すのは意味の違いが出ないが、Alloy へ書き出すときは `1..` に戻すと外部の検査器が要るので、いまの「比べない」を保つ。
- **優先度**: 低〜中。

### 候補 F: 経路の同型の除去（`--next` で同じ無限の振る舞いを重ねない）

- **できるようになること**: `--next`・`testgen` が、「輪を何回展開したか」「戻り先がどこか」だけが違う同じ無限の振る舞いを別の解として返さない。状態ごとの対称性の除去（E10）も確かめる。
- **効き方**: `testgen` の「本質的に違うケース」が本当に本質的に違うものになる。反例の列挙の無駄が減る。
- **費用**: 小〜中（まず現状を確かめる。重なっていなければ何もしない）。JAR22 の定義は読んだが、実装は自分で。
- **危険**: 小。解の数（`// count:`）の数え方が変わる可能性。Alloy 本体との差分（X16）で、数え方の違いを Round 11 の表に追記する。
- **優先度**: 中（まず確かめる）。

### 候補 G: 「LLM が作る例・テストで仕様を検証する」手順をプラグインに

- **できるようになること**: 自然言語の要求から、Claude が `example`・`test expect`（正例・負例）を作り、`uso800 test` で仕様に当てる、という手順を `plugin/` の skill として整える。
- **効き方**: 仕様の嘘（要求と仕様のずれ）を、反例を待たずに見つける。Cunha・Macedo 2025 の考え方（ただし構造の要求だけの研究で、時相は対象外。有効性の数字は未確認）。
- **費用**: 小（skill の文章と例）。
- **危険**: 小。検証の質は Claude の出力しだいなので、`diff_spec`（X07）で「テストを弱めて通した」を見張る。
- **優先度**: 中。

### 候補 H: 独立な検査器での答え合わせ（SMV や AIGER の書き出し）

- **できるようになること**: uso800 の回路（Circuit-IR）や遷移系から SMV（または別の形式）を書き出して、外部の検査器（nuXmv など）に渡して、無界の答え（`holds`・`violated`）を**突き合わせる**（実行は利用者の側。uso800 は書き出すだけ）。
- **効き方**: 無界・活性の答えを、別の実装で確かめられる。Alloy 本体との差分（X16）と同じ位置づけで、本体には入れない。
- **費用**: 大。関係の論理を有限の真偽値の遷移系にする翻訳（Electrod がしていること）を、自分で書く必要がある。Electrod のコードは読まない。
- **危険**: 外部の道具への依存（nuXmv のライセンス・入手性は今回は確かめていない＝未確認）。単体・純 Rust・ブラウザの方針とは、「書き出すだけで呼ばない」なら両立する。呼ぶのは `scripts/` の差分テスト（CI）だけにする。
- **優先度**: 低（活性の無界（候補 D）を入れた後に、答え合わせの手段として考える）。

### 候補の要約

| 候補 | 費用 | 優先度 |
|---|---|---|
| A 探索の 4 操作（fork ほか） | 小〜中 | 高 |
| B いま有効な action の一覧 | 小 | 高 |
| C action の発生を式に | 中 | 中 |
| D 活性の無界の検査 | 大 | 中 |
| E `M..N steps`・`1..` | 小 | 低〜中 |
| F 経路の同型の除去（まず現状を確かめる） | 小〜中 | 中 |
| G LLM のテストで検証する手順 | 小 | 中 |
| H SMV の書き出しで答え合わせ | 大 | 低 |

## 6. 足さないほうがよいもの

| 機能 | 理由 |
|---|---|
| nuXmv・NuSMV・Electrod を呼んで無界の検査をする | 外部の道具が要る（Electrum 側も「利用者が別に入れる」前提）。uso800 の「単体バイナリ・ブラウザでも動く」に合わない。無界は k-帰納法（Round 17）と、候補 D の自前の方式で進める。ライセンスと入手性も未確認 |
| 分解解法・記号的な範囲・並列 | 効果は大きい構造のときの並列で、ブラウザ（単一スレッド）には効かない。範囲の宣言を足すと言語が複雑になる。いまの SAT の速さの課題（Round 15）で先に出るのは別の工夫（CaDiCaL・翻訳のメモ化） |
| ハイパープロパティ（HyperPardinus） | 複数トレースへの量化は、uso800 の「仕様の嘘・実装とのずれ・Lean」に直接は効かない。HyperLTL の検査器に頼る前提で、外部依存が大きい。研究としては新しい（2025〜2026）ので、動向だけ見る |
| 仕様の自動修復 | Claude が直す前提で、uso800 は検査と説明（反例・unsat core・`diff_spec`）に集中するほうが役割がはっきりする |
| Electrum の action 層の「stutter は既定で入れない」・引数は 1 原子だけ | uso800 は [決定] Round 5（stutter を既定で許す）と、集合の引数の需要があるので、合わせない。Alloy への書き出し・照合は今のままで通る |
| 目標指向の探索 | 修復など Pardinus の別の用途のため。いまは要らない |
| 複数の SAT ソルバー（SAT4J・Lingeling・Yices など） | uso800 は BatSat と CaDiCaL の 2 つで足りる（Round 4・15） |
| Alloy 6 のメタ（`static$`・`var$`） | 反射の機能は、uso800 の目的から遠い |
| Electrum 1・2 の `Time` や Alloy 5 流の書き方 | Alloy 6 に置き換わっている。Electrum 1 は 2019 年に更新終了 |

## 7. 出典（URL と確かめたこと）

- Alloy 6 の公式ページ: https://alloytools.org/alloy6.html — 時相・探索の 4 操作・`steps`・無界・可視化（読んだ）
- Alloy 6.2.0 のリリースノート: https://github.com/AlloyTools/org.alloytools.alloy/releases — Electrod が整数に対応・テキスト表示の差の強調・CLI・LSP（読んだ。6.2.0 の日付は「9 日（1 月）。ファイルの時刻は 2025 年」とあり、年は一次資料の表示から推測）
- A. Cunha, Designing Software with Complex Configurations: https://arxiv.org/pdf/2407.13633 — 探索の 4 操作の説明・最短・`19..19 steps`・`1.. steps`・公平性・時間の数字（読んだ）
- N. Macedo ら, Pardinus（JAR 2022）: https://nmacedo.github.io/pubs/JAR22.pdf — 経路の反復・状態ごとの対称性の除去・分解解法・nuXmv の k-liveness（読んだ。評価の表は数字を拾っていない）
- J. Brunel ら, Simulation under Arbitrary Temporal Logic Constraints（F-IDE 2019）: https://arxiv.org/pdf/1912.10634 — 読んだ
- J. Brunel ら, Proposition of an Action Layer for Electrum（ABZ 2018）: https://hal.archives-ouvertes.fr/hal-01774920 — 読んだ（6 ページ。翻訳の全部の規則は読んでいない）
- N. Macedo ら, Lightweight Specification and Analysis of Dynamic Systems with Rich Configurations（FSE 2016）: https://perso.ens-lyon.fr/denis.kuperberg/papers/electrum.pdf — 無界が nuXmv の k-liveness であることだけ確かめた（全体は読んでいない）
- Electrum: https://github.com/haslab/Electrum ・ Electrum 2: https://github.com/haslab/Electrum2 ・ https://haslab.github.io/Electrum — 版・状態・同梱の Electrod（読んだ）
- Electrod: https://github.com/grayswandyr/electrod — 入力・出力・ライセンス（README だけ）
- Pardinus: https://github.com/haslab/Pardinus — 機能一覧・MIT・最後のリリース（README だけ）
- HyperPardinus: https://arxiv.org/pdf/2512.12024 — 要旨・貢献・動機の例（序盤だけ読んだ）
- Cerqueira ら, Timely specification repair for Alloy 6?（SEFM 2022）: https://haslab.github.io/SpecRep/pubs/SEFM22.pdf — 要旨・枝刈りの考え方（読んだ）
- Cunha・Macedo, Validating Formal Specifications with LLM-generated Test Cases: https://arxiv.org/abs/2510.23350 — 要旨だけ
- Xia ら, Avoiding the Shoals（CAV 2024）: https://es-static.fbk.eu/people/griggio/papers/cav24.pdf — 要旨だけ
- uso800 側: `docs/decisions.md`（Round 7・17）、`docs/traceability.html`、`docs/research/03-temporal.md`・`05-visualization.md`、`docs/spec/grammar.md` の 10・17・18 章

**未確認**:

- Electrum の ASE 2018 のツール論文の全文、Electrod の SMV への翻訳の細部、nuXmv・NuSMV のライセンス条件
- k-liveness（Claessen・Sörensson, FMCAD 2012）と liveness-to-safety（Biere・Artho・Schuppan 2002）の元の論文（JAR22 と CAV 2024 の記述だけから。uso800 での完全性・実装の費用は未検討）
- Alloy 6 の可視化で「2 つの状態を並べる」見せ方の細部、`new init`・`new fork` の正確な定義（JAR22 は「経路の一部を変える操作を Alloy 6 が使う」と書くだけ。Alloy 6 のページの説明を信じた）
- uso800 の `--next` が、同じ無限の振る舞いの別のラッソを重ねて返すか、時相の仕様で対称性の除去が状態をまたぐ比べ方をしているか、action の発生を式に書けるか（上の表の「未確認」）
- Electrum の action 層が Alloy 6 に入らなかった理由（Alloy 6 のページに `act` がないこと、Electrum のページが「検討中」としていることから、入っていないことは確認した。理由は書かれていない）
- HASLab の 2023〜2026 年の仕事の網羅（検索で見つかったものだけ。arXiv 2512.12024・2510.23350 以外に、時相の機能に関わる大きな新機能は見つからなかった）
