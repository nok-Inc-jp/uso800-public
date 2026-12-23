# Round 2 調査 01: Alloy 6 / Forge / Electrum / Quint の文法と意味論の比較

調査日: 2026-11-23。一次情報（公式ドキュメント・論文）を WebFetch で確認した。確認できなかった点は「未確認」と明記する。

## 0. 要約

- 4言語は2系統に分かれる。Alloy 6・Forge・Electrum は関係論理と有界探索を使い、静的な構造と時相を1つの言語で扱う。Quint は TLA+ 系で、状態機械とアクションを中心に据える。
- 新言語は Alloy 系の「関係論理＋スコープ指定」を軸にしたい。そのうえで、Quint の「action と run」による遷移の書き方と、Forge の「言語レベルと初心者向けエラー」を取り込む構成を提案する。

## 1. 各言語の位置づけ

| 項目 | Alloy 6 | Electrum | Forge | Quint |
|---|---|---|---|---|
| 系統 | 関係論理＋有界探索 | Alloy の時相拡張（Alloy 6 の前身） | Alloy の教育向け再設計 | TLA+ の現代的構文 |
| 開発元 | HASLab ほか | HASLab（Macedo, Brunel, Cunha, Pessoa） | Brown 大学（Nelson, Krishnamurthi ほか） | Informal Systems |
| 主な目的 | 構造と振る舞いの軽量モデリング | 動的システムの軽量仕様 | 教育と軽量形式手法 | 分散システムの仕様と検証 |
| 実装基盤 | Java、Kodkod/Pardinus、SAT4J ほか | Java、SAT による有界モデル検査 | Racket、Pardinus、Sterling 可視化 | TypeScript、Apalache（Z3）、TLC |

## 2. 主要構文の比較

| 概念 | Alloy 6 | Forge | Quint |
|---|---|---|---|
| 集合・型の宣言 | `sig A {}`、`extends`、`in`、`abstract` | `sig`（Alloy と同系統） | `type`（別名、直和型、未解釈型） |
| フィールド | `sig` 内の `f: expr`。矢印多重度 `A one -> lone B`、`disj` が使える | Froglet は部分関数のみ。Relational 以降は関係 | レコード型、`Map` 型 |
| 常に成り立つ制約 | `fact` | `pred` と `inst` 等 | `assume`（定数への前提）、`val` |
| 述語・関数 | `pred`、`fun`（再帰不可） | `pred`、`fun` | `def`、`pure def`（再帰不可。`fold` 等を使う） |
| 検証したい性質 | `assert` | `assert`、`test expect`、`example` | `temporal`、`val`（不変条件）、`run` |
| 探索コマンド | `run`（解探し）、`check`（反例探し） | `run`、`test expect { ... is sat/unsat }` | `quint run`（シミュレータ）、`quint verify`（Apalache または TLC） |
| 多重度 | `one`、`lone`、`some`、`no`、`set` | Relational から。Froglet では限定 | なし（集合・Map の操作で表す） |
| スコープ | `for 4 but 2 Room, exactly 3 Key`、`for 3 steps`、Int のビット幅 | Alloy 同様。時相は `option max_tracelength` 等 | `const N: int` と `--max-steps`（既定 10） |
| 状態遷移 | `var` の可変 sig/field、`x'`、`always`、`after`、`;` | Temporal Forge | `var`、`action`、`x' = e`、`any {}`、`all {}`、`nondet x = oneOf(S)` |
| 時相演算子 | 未来: `always`、`eventually`、`after`、`until`、`releases`、`;`。過去: `before`、`historically`、`once`、`since`、`triggered` | LTL 系（lasso 意味論） | `always`、`eventually`、`next`、`enabled`、`weakFair`、`strongFair` |
| 具体例による検証 | なし（`expect` のみ） | `example`、`test`、スイート | `run`（`.then(...)`、`.expect`、`.fail`） |

補足（Alloy 6 の `fact`）: `fact` は初期状態で成り立つ制約として扱われる。全状態に効かせたいときは `always` で包む。ただし sig の fact（署名付き事実）は全状態に効く。初心者がつまずきやすい非対称性である。

## 3. 意味論の違い

### 3.1 関係論理と型
- Alloy 系は「すべてが関係（集合は1項関係）」で、スカラーも1要素の集合として扱う（既定で `one`）。結合 `.` は関係の合成であり、フィールドアクセスに見えるが別物である。
- 型検査は弱く、arity エラー、disjointness（常に空になる式）、冗長性の3種を報告する。サブタイプにキャストは要らない。
- Forge は Froglet で `.` をフィールドアクセスとして扱い、集合を持たせないことで、型エラーを学習段階に合わせて出す。
- Quint は静的型付き（Apalache の型系）で、`Set[T]`、`List[T]`、タプル、レコード、関数、直和型を持つ。関係論理ではなく、一般的な関数型・集合論的な表現になる。

### 3.2 整数
- Alloy: スコープでビット幅を指定する（符号ビット込み。4 ビットなら -8〜7）。オーバーフローするインスタンスは探索から除外される。比較演算子は暗黙に `sum` を適用し、`=` は関係の等価のままである。
- Forge: 論文によれば Alloy と同様にビットベクタ演算で、オーバーフローする。性能のために SMT ソルバーへ切り替えた学生グループもいた。
- Quint: `int` は組み込みで無限整数（Apalache は SMT）。TLC では有限集合から選ぶ必要がある。
- 示唆: 整数の意味論（有界か、オーバーフローを除外するか）は検証結果の信頼性に直結する。仕様に明示すべきである。

### 3.3 時相
- Alloy 6 / Electrum: 無限トレースを lasso（有限列が先頭側のどこかにループバックする形）で表す。`for M..N steps` で有界、`for 1.. steps` で完全検証（NuSMV/nuXmv が必要）。既定は 10 ステップ。
- Forge: Temporal Forge も lasso 意味論。ただし `example` は未対応で、状態ごとの partial instance もまだ使えない。
- Quint: 状態機械（`var` と `action`）が中心で、時相式は補助的である。Apalache は有界で不変条件が中心、時相性質は部分的な対応。TLC は時相も扱えるが、状態空間は有限である必要がある。
- Electrum 論文: イベントは関係論理とプライム式で宣言的に書き、`modifies` 句で frame を固定する。評価は最大トレース長 10 で、SAT ベース（Glucose）の有界モデル検査だった。

### 3.4 ソルバーとバックエンド
- Forge は既定 SAT4J。MiniSat、Glucose、DIMACS 互換の外部ソルバーに差し替えられる（`option solver`）。unsat core や対称性破り（`sb`）、Skolem 化のオプションもある。
- Alloy 6 は SAT 系に加え、完全検証用に NuSMV/nuXmv を使う。
- Quint は Apalache（Z3 による SMT）と TLC（明示的状態列挙）を差し替えられる。
- 示唆: 「ソルバー差し替え可能」は先行例がある。DIMACS 互換が最小の共通インターフェースになる。

## 4. 初心者がつまずく点とエラーメッセージ

### 4.1 Alloy（Alloy4Fun 約 9.3 万件の提出の分析）
- 約 25% が正解。最終的に約 67% が正解に到達するが、約 3 分の 1 は断念する。
- 最頻の誤りは制約が緩すぎること（underconstrained）。一階・時相の問題で約 15%。
- 演算子の取り違えが多い。部分集合と積集合、含意と同値、推移閉包と反射推移閉包など。空集合での振る舞いが原因で気づきにくい。
- 量化子の範囲の誤り。親 sig を使うべきところで拡張 sig を使い、対象が狭くなる。
- 時相演算子を式の先頭にまとめて置く傾向がある。
- 構文エラーは「概ね分かりやすい」と評価され、約 2 回で直る。型エラーは評価が低い。集合と真偽値の取り違えを説明しない。有効な部分式をハイライトして誤誘導する。
- 論文の提言: 「集合が必要なのに真偽値」を明示する。実際の原因箇所をハイライトする。多重度キーワード追加などの修正案を提示する。

### 4.2 Forge 論文が挙げる Alloy の落とし穴
- `.` が結合なのにフィールドアクセスに見え、逆向きの結合で混乱する。
- すべての式が集合であることが、Java などの経験と食い違う。
- 糖衣構文が合成的でない。`keys in Room lone -> Key` の `lone` は部分式 `Room lone -> Key` の意味を変えない。
- 高度な量化子が基本の量化子と同じに振る舞わない。`no x, y: A | ...` は入れ子の `no` と等価でない。
- `expect` が対称性破りの設定を兼ねる。ファイル内にテストのスイートがない。具体的な atom を名指ししにくい。
- 既定の可視化が分かりにくい、または誤解を招く。

### 4.3 Alloy 6（Hillel Wayne の初期印象）
- ドキュメントが貧弱。時相のスコープ（演算子の入れ子で変数の指す値が変わる）が難しい。可視化はステップ間でノード配置が動く。
- 遷移の記述漏れ（underspecified transition）が黙って反例になる。TLA+ は次状態が未指定だとエラーにするが、Alloy には同等の検査がない。

### 4.4 Forge の工夫
- 言語レベル 3 段階: Froglet（部分関数のみ。集合・関係演算なし）、Relational Forge（集合と関係演算子を追加）、Temporal Forge（LTL 演算子を追加）。
- エラーメッセージは学習済みの概念だけで書く（論文の言う epistemic closure）。例: Froglet は「sig にそのフィールドはない」と出し、結合の説明をしない。
- テスト構文: `example`（具体インスタンス）、`assert`（`necessary` と `sufficient`）、`test expect { ... is sat }`、スイート。学生が使った割合は、課題により、アサーション中心（メモリ課題で 77%）と example 中心（river 課題でアサーション 19%）に分かれた。
- 評価: 中間プロジェクト 77 件中 59 件が Froglet。学生は逆向き結合を嫌い、静かに unsat になるより明示的な型エラーを好んだ。Temporal Forge は好評だが、無限トレースとプライムは難しい。

### 4.5 Quint
- 型が必須で、`CASE` と `UNCHANGED` を廃し、再帰を禁止する（`map`/`filter`/`fold` を使う）。TLA+ の分かりにくい点を削った設計である。
- `any`/`all` による非決定性、`nondet x = oneOf(S)`、`run` による具体的なシナリオ記述で、遷移の組み立てが読みやすい。
- 弱点: Apalache は時相性質の対応が部分的で、有界。TLC は有限状態が前提。

## 5. 新言語への提案

### 5.1 受け継ぐべき点
1. 関係論理を中心にした構造記述（sig、field、多重度）。構造の整合性検証にはこの表現力が効く。
2. `run`（解探し）と `check`（反例探し）の二本立てと、スコープ指定（`for 4 but exactly 2 X`）。
3. Alloy 6 の `var` と `'` による可変フィールドと、lasso 意味論の有界時相検証。`for M..N steps` に相当するステップ上限を残す。
4. Electrum 由来の考え方: 構造（静的）と遷移（動的）を同じ言語、同じ関係論理で書く。
5. Forge のテスト構文（`example`、`test expect`、`assert` の `necessary`/`sufficient`、スイート）。仕様自体のテストを標準機能にする。
6. Forge の言語レベルと、学習段階に合わせたエラー（epistemic closure）。
7. ソルバー差し替え。DIMACS 互換を最小インターフェースにする設計が、Forge に先例がある。
8. Quint の `run`（具体シナリオ記述）。反例の再生や仕様の動作確認に使える。

### 5.2 変えるべき点
1. `.` を結合と兼用せず、フィールドアクセスと関係結合を文法上で区別する案（例: `x.f` と `x ⋈ r` など別記号）を検討する。Forge が指摘した落とし穴への対処になる。
2. 糖衣構文を合成的にする。`lone`、`one` などの多重度は、置かれた式の意味を一貫して変える、または宣言位置に限定する。複数変数の `no x, y` も入れ子と同じ意味にする。
3. 型エラーを強化する。「集合が必要なのに真偽値（またはその逆）」を明記し、実際の原因箇所を示し、修正案を出す。空集合になる式（disjointness）の警告は、現状も有用なので維持する。
4. 遷移の記述漏れ（frame 条件の欠落）を検出する。Electrum の `modifies`、Quint の `UNCHANGED` 廃止と `all {}` の考え方を参考に、明示的な frame 指定、または未指定フィールドの警告を用意する。Hillel Wayne の指摘への対応になる。
5. 整数の意味論を明示する。有界ビット幅でオーバーフローを除外する既定は、結果を誤解させやすい。オーバーフロー時の扱いを仕様側で選べるようにし、警告を出す。
6. `fact` と sig の fact で初期状態への効き方が違う非対称性をなくす。初期状態用、全状態用を別構文にする（例: `init` と `invariant`）。
7. `expect` と対称性破りの兼用をやめる。スコープ超過などの「有界の限界」を結果に必ず表示し、「スコープ内では反例なし」を「正しい」と誤読させない。
8. 再帰を禁止し（Alloy、Quint と同じ）、代わりに閉包と fold 相当を用意する。
9. 日本語の利用者向けに、エラーメッセージと用語の対訳を最初から設計に含める。

### 5.3 設計上の未決事項（Round 3 以降へ）
- 完全検証（無限ステップ）をサポートするか。Alloy 6 は NuSMV/nuXmv が必要で、純 Rust の SAT のみでは有界までになる。まずは有界に限定し、結果に必ず上限を併記する案が妥当。
- 言語レベルを Forge 方式の 3 段階にするか、機能フラグ方式にするか。
- Quint 型の action 構文（`any`/`all`）を採用するか、Alloy 型の述語＋プライム式のみにするか。

## 6. 注意（未確認事項）
- Alloy 6 の公式ドキュメント（readthedocs）は取得に失敗した。Alloy 6 の記述は alloytools.org の仕様ページと Alloy 6 紹介ページに基づく。
- Electrum 論文では、lasso 意味論の詳細と SMV への変換は確認できなかった（論文の本文に記載がないか、取得結果に含まれなかった）。lasso については Alloy 6 紹介ページで確認した。
- Forge の整数と Temporal Forge の `max_tracelength` に関する詳細な設定は、取得できたオプションページに記載がなく未確認。整数のビットベクタ性は OOPSLA'24 論文の記述による。
- Quint の `quint run` シミュレータの詳細ページは未取得。
- `util/ordering` と `enum` は仕様ページに記載がなく未確認。

## 7. 出典 URL
- Alloy 言語リファレンス: https://alloytools.org/spec.html
- Alloy 6 紹介: https://alloytools.org/alloy6.html
- Hillel Wayne, Alloy 6 の印象: https://hillelwayne.com/post/alloy6/
- Electrum 論文（arXiv）: https://arxiv.org/pdf/1912.10634
- Forge ドキュメント: https://csci1710.github.io/forge-documentation/
- Forge オプション: https://csci1710.github.io/forge-documentation/running-models/options.html
- Forge 論文（OOPSLA 2024）: https://tnelson.github.io/publications/forge-oopsla24.pdf
- Quint 言語: https://quint.sh/docs/lang
- Quint モデル検査器: https://quint.sh/docs/model-checkers
- Alloy4Fun 初心者分析（arXiv 2402.06624）: https://arxiv.org/html/2402.06624v3
