# 17. Rust 以外の実装と、言語によらない実装の検証・突き合わせ（設計 Round 28）

調査日: 2026-12-01。Web 検索と、論文・公式ページ・パッケージ登録簿の取得で確認した。「確認済み」は取得したページ（本文）の記述、「所見」は調査者の推論や一般知識（要裏取り）。本文を開けず、検索結果の要約や要旨だけで確認したものは「要旨のみ」と書く。確認できなかったことは「未確認」と書く。Rust の検証器（Kani・Verus・Creusot・Aeneas など）は別の担当の調査なので扱わない（Round 12 の `09-spec-impl-conformance.md` 3.6 節を参照）。

`09` と重なる話（Cedar の差分テスト、TLA+ のトレース検証、CCF、PObserve の概要、Quint Connect の Rust 版）は、数字を引くだけにして深めない。この章が深めるのは、(1) Rust 以外の言語の検証器、(2) 「ずれなし」を強く調べるテストの作り方（網羅の基準・モデルの出所）、(3) 実行時検証、(4) uso800 が作れそうなもの、である。

## 1. 要点（結論）

- **Rust 以外の実装に「仕様から証明まで」届く道具は、言語ごとにばらばらで、成熟度の差が大きい。** Go の Gobra（Viper 系。SCION ルータ約 4,700 行を検証）と Python の Nagini（同じく Viper 系）は、実システムに使った実績がある。Python の ESBMC-Python と CrossHair は導入が軽いが、有界または不完全。Java は JML を共通語として KeY・OpenJML・JBMC が並ぶが、2018 年の事例研究の評価は「設定が難しい」で、新しい比較は見つからなかった。TypeScript・JavaScript には、いま実用になる検証器を見つけられなかった（Gillian-JS は ES5 の厳格モードが対象）。
- **TypeScript（と Python・Go・Java）の実装では、「証明」より「抽象化関数＋モデルと突き合わせるテスト」のほうが現実的である。** AWS の ShardStore（S3 の保存ノード）は、Rust 実装 44,048 行に対して、参照モデル 450 行と検査の道具 8,422 行（実装の約 20%）で、本番に出る前に 16 件の不具合を止めた（確認済み）。モデルを実装と同じ言語で書き、単体テストと同じ場所に置いたのが続いた理由だ、と著者らは書いている。
- **uso800 の `testgen`・`trace` は、この流れの「モデルを仕様から作る」部分をすでに持っている。** 足りないのは、(a) 網羅の基準（いまは「action ごとに偽のガードの組が違うものを先に選ぶ」だけで、遷移の対・ガードの各項・状態の新しさを数えない）、(b) 仕様をそのまま実行できるモデルとして出す道（人が書くモデルは仕様の二重管理になる。この章の実験で約 40 行）、(c) 本番に常駐できる軽い監視（`trace` は uso800 本体を呼ぶ）、である。
- **実験（4 章の「実験」）**: fast-check で `examples/order-impl-ts` を回した。モデルを手で写して「受け入れるべき操作だけ」を生成すると、5 つの間違いのうち 3 つ（`ship-unpaid`・`cancel-shipped`・`double-refund`、いずれも「ゆるすぎる」型）は 0/50 の種で見つからない。拒むべき操作の生成を足すと見つかるが、`cancel-shipped` は 100 回の実行でも 14/50、`double-refund` は 15/50 にとどまる。一方、`uso800 testgen --count 10 --steps 5 --rejects 30` が出した 128 件（accept 10・reject 118）の再生は、5 つとも 1 回で見つけた。
- **おすすめの順（5 章）**: (1) 言語別の手引き（Python の Hypothesis、Go の rapid、Java の jqwik。ログの形は同じなので小さい）→ (2) `testgen` の網羅の基準（`--cover`）→ (3) 仕様から実行できるモデル（TypeScript から）を出す `uso800 model`、それを土台に実行時モニターと fast-check・Hypothesis の雛形 → (4) ログの逐次検査 → (5) 記号実行の道具へ渡す契約の生成は最後（言語ごとに別物で、見返りが読めない）。

## 2. 言語ごとの検証器

### 2.1 一覧

| 言語 | 道具 | 方式・書き方 | 自動度 | 成熟度の手がかり | ライセンス |
|---|---|---|---|---|---|
| TypeScript・JavaScript | Gillian-JS（JaVerT 2.0 の後継） | 記号実行・検証。ES5 厳格モード。仕様は JS 用の注釈 | 記号テストは自動、検証は注釈が要る | POPL 2019 / PLDI 2020 / CAV 2021。2026 年時点の更新は確認できず（未確認） | 未確認 |
| 同上 | ESBMC | JS・TS の入口なし | — | 公式ページと 2026 年の概観論文に JS・TS の記述なし（確認済み） | — |
| 同上 | Dafny からの生成 | JavaScript（TS ではない）に出せる | 検証は Dafny、実装も Dafny で書く | Dafny 4.11.0（2025-08-25、Wikipedia の要旨のみ） | 未確認 |
| Python | ESBMC-Python | 型注釈つきの AST → ESBMC の中間表現 → SMT。有界 | 自動 | ISSTA 2024 の道具の発表。Python 3.10 以上（公式ページ） | 公式ページは「許諾の緩い OSS」とだけ書く（名前は未確認） |
| 同上 | Nagini | Viper へ変換。PEP 484 の型注釈が必須。メモリ安全・競合・アサーション | 注釈（契約）が要る | CAV 2018。SCION の Python 実装に使用。PyPI 1.3.1（Python 3.12 以上）。GitHub の README も Python 3.12〜3.14・Java 11 以上 | MPL-2.0（README と PyPI で確認） |
| 同上 | CrossHair | Z3 による記号実行で契約・`assert` の反例を探す。`diff_behavior`（2 つの関数の差）・`cover`（テスト生成）・Hypothesis の裏方 | 自動。不完全で「証明」ではない | PyPI 0.0.115（Python 3.9 以上）。GitHub の星 1.4k | MIT |
| Go | Gobra | Viper へ変換。分離論理風の注釈。ゴルーチン・ミューテックス・チャネルを扱う | 注釈が要る | CAV 2021。SCION ルータ（約 4,700 行の並行 Go）を検証（2024 年の論文。本文で確認。工数は注釈 約 2.5 人年）。2025 年にも成果物の発表 | 未確認 |
| Java | KeY | JML → ダイナミック論理。半対話の証明 | 低〜中 | JDK のクラスの検証の経験報告あり。KeY と JJBMC の併用論文（2023） | 未確認 |
| 同上 | OpenJML | JML → SMT | 中 | 2018 年の事例研究で「設定が難しい・浮動小数点なし」。新しい評価は未確認 | 未確認 |
| 同上 | JBMC / JJBMC / ESBMC（Soot 経由） | 有界モデル検査。JJBMC は JML を付けて JBMC に渡す | 自動 | ESBMC の Java・Kotlin の入口は Soot の Jimple 経由で Kotlin 向けが主（概観論文） | 未確認 |
| C | Frama-C（WP・E-ACSL） | ACSL の契約。WP で証明、E-ACSL で実行時検査 | 中 | 33.0 Arsenic（2026-07-24。Wikipedia の版の表で確認）。32.0 Germanium（2025-12-02）は日付が表になく要旨のみ | 「ほぼ LGPL、一部 BSD」（Wikipedia） |
| C ほか | ESBMC | SMT による有界モデル検査 | 自動 | 9 つの入口（論文は C++03 と C++11 以降を別に数える。言語では 8）、競技会の賞 43 件（SV-COMP 35・Test-Comp 8。確認済み）。ただし概観論文の引用元 107 件のうち 26 件（24%）が ESBMC の研究チームの共著で、第三者の評価は限られる（論文の 1.1 節で確認） | 未確認 |

CBMC・JBMC の最新の版・費用・実績は、今回は取得できなかった（未確認）。

### 2.2 確認したこと（言語ごと）

**TypeScript・JavaScript（確認済み＋要旨のみ。Gillian-JS が ES5 向けなのはリポジトリの README で確認）**

- Gillian は、言語の記憶モデルを差し替えて記号解析を作る基盤で、JavaScript と C に具体化されている。記号テスト・検証・双帰納的推論（bi-abduction）をサポートする（公式文書の記述、検索結果の要旨）。JaVerT 2.0（POPL 2019）は JavaScript のデータ構造ライブラリで全体の記号テストが効くことを示した。Gillian-JS の対象は ECMAScript 5 の厳格モード。CAV 2021 の Part II は、AWS Encryption SDK のメッセージヘッダの読み取り部（JavaScript 版と C 版）を検証し、両方で不具合を報告した（要旨のみ）。
- 所見: 現代の TypeScript（async・クラス・モジュール・ES2015 以降）は対象外と考えるのが安全である。検証したい実装が ES5 厳格モードで書かれている場合は少ない。
- Dafny の出力先は C#・Go・Python・Java・JavaScript（TypeScript はない）。Dafny の JavaScript は Node.js 16 以降、Python は 3.7 の文法、Go は 1.18 と整合する（公式文書の要旨）。Rust への出力は実験的。
- 型だけの検証（Liquid TypeScript など）は、今回の検索では見つからなかった（未確認）。TypeScript で実用的に使えるのは、実質、fast-check（MIT。4.11.0）と、その上のテストの道具になる。第三者の `@firfi/quint-connect`（Apache-2.0。2.1.1）は、`quint run --mbt` の ITF のトレースを TypeScript のドライバで再生し、状態の比較は任意（README）。npm の作者は `dearlordylord`（リポジトリ `dearlordylord/quint-connect-ts`）の個人で、公式の製品ではない（確認済み）。

**Python（確認済み）**

- ESBMC-Python（Farias ら、ISSTA/ECOOP 2024 の道具の発表）は、型注釈を使って AST に型を足し、ESBMC の中間表現にして SMT で解く。平均で数ミリ秒の例を報告し、Ethereum Consensus Specification（Python で書かれた仕様）の実際の不具合を 1 件見つけた（要旨。件数は未確認）。
- CrossHair の README は、契約つきの型注釈つき関数を記号入力で動かして反例を探すと書く。`diff_behavior`（2 つの関数の振る舞いの違い）、`cover`（単体テストの生成）、Hypothesis の裏方（バックエンド）としての利用がある。完全ではなく、CPython のみ（検索結果の要旨）。
- Nagini は静的に型付けされた Python の自動検証器で、メモリ安全・データ競合・ユーザーのアサーションを証明する（PEP 484 の型注釈が必須という点は README では確認できず、未確認）。GitHub の README は Python 3.12〜3.14（64 ビット）、PyPI の最新（1.3.1）は 3.12 以上で、食い違いはない（旧版の「README は 3.9〜3.12」は取り違えだった）。Java 11 以降が要る（Viper の実行環境。README）。

**Go（確認済み＋要旨のみ）**

- Gobra は、注釈つき Go を Viper に変換し、Z3 を裏方にして検証する。2021 年の拡張版の論文は 14 の検証課題を報告（本文で確認）。SCION ルータ（約 4,700 行の最適化された並行 Go）の検証（arXiv 2405.06074）では、プロトコルを Isabelle/HOL でモデル化し、Gobra で実装を検証して両者を結んだ。論文の要旨は、プロトコルと実装の両方に重大な不具合を見つけ、開発者が確認したと書く。工数（本文で確認）: Isabelle のプロトコルの開発は 16,100 行・2〜3 人年、Gobra での注釈と検証は約 2.5 人年・注釈 13,400 行（コード 1 行あたり約 2.8 行）。つまり「証明まで届く」道は、この規模でも人年の単位である。
- Go の性質ベーステストには `pgregory.net/rapid`（MPL-2.0。v1.3.0、2026-03-30。ただしページは「最新の版ではない」と表示する）がある。状態機械のテストを組み立てる `T.Repeat`・`StateMachine` と、失敗の自動縮小がある（pkg.go.dev で確認）。

**Java（要旨のみ）**

- JML が事実上の共通の仕様言語。KeY は半対話の証明器、JJBMC は JML の仕様つきのコードを JBMC に渡す。KeY と JJBMC の併用の論文（2023）がある。
- jqwik（Java の性質ベーステスト。最新 1.10.2）は `ActionSequence` で操作の列を生成し、`withInvariant` で不変条件を付けられる（利用の手引きで確認）。不変条件を各操作のあとに確かめるかどうかは、取得した文書からは読み取れなかった（未確認。Javadoc の一覧には 1 行の説明しかない）。
- Event-B からの生成には、JML つきの Java を出す EventB2Java（Rodin のプラグイン）がある（3.1 節）。

**C（要旨のみ）**: Frama-C の WP は証明、E-ACSL は同じ ACSL の契約を実行時に検査する。2 つが同じ契約から動く点は、5 章の D・A の参考になる。

### 2.3 所見（言語横断）

- 実用の入口は 2 層に分かれる。**(i) 軽い層**: 性質ベーステスト・記号実行・有界検査（fast-check・Hypothesis・rapid・jqwik・CrossHair・ESBMC）。自動で、書く量が少なく、「ずれなし」は言えない。**(ii) 重い層**: Viper 系（Nagini・Gobra）・KeY・Frama-C WP。人が契約と不変条件を書き、証明まで届く。
- (ii) の道具は、仕様の言語が道具ごとにまったく違う（Viper の注釈・JML・ACSL）。uso800 の関係論理の仕様から契約を機械的に出す場合、道具ごとに別の変換器が要る（5 章 D）。
- どの言語でも「実装の状態 → 仕様の `var` の値」の写像（抽象化関数）は人が書く。ShardStore の著者らも、抽象化に当たる部分（モデルと実装を比べるための関数）は人が書いている。

## 3. 言語によらない方法

### 3.1 (a) 仕様から「正しい実装」を作る

| 方法 | 内容 | 確認できたこと |
|---|---|---|
| Dafny | 仕様と実装を同じ言語で書き、検証してから C#・Go・Python・Java・JavaScript に出す | 出力先は上記。TS はない。Rust は実験的 |
| Event-B のコード生成 | EB2ALL（C・C++・Java・C#。公式 wiki は「ベータ」）、EventB2Java（JML つき Java）、Fürst らの C 向け（最後の詳細化から生成）、Tasking Event-B の Ada（検索結果の要旨） | 生成物は分散・並行は対象外のものが多いと明記する資料がある。公式 wiki の記述は古い |
| P 言語 | 状態機械の仕様と検査（探索）が主。実装のコード生成の範囲は今回未確認 | 4 章 |
| Verus の実行可能仕様 | Rust 専用 | `09` 参照 |

所見: 「仕様から実装を作る」道は、実装を書き直す覚悟のある小さな部品（パーサ・状態機械の核）に向く。既存の TypeScript・Python・Go のコードベースがあるなら、生成した実装を置き換えに使うより、**生成したモデルを横に置いてテストの oracle にする**ほうが現実的である（ShardStore も同じ選択。著者らは、最初に Alloy・SPIN・Python のモデルを検討し、長期の保守の話で「モデルを実装と同じ言語で書く」に変えた）。

### 3.2 (b) モデルベーステストを強くする

**網羅の基準（確認済みは一部）**

- 状態ベースのテストの網羅の基準は、遷移の網羅（all-transitions）・遷移の対の網羅（all-transition-pairs）・往復の経路（round-trip paths）などが体系化されている（2019 年のレビューの記述。検索結果の要旨）。
- ShardStore の著者らは、**コードの網羅（カバレッジ）を実装側で測り**、現在の操作の集合ではたどり着けない箇所（新しいキャッシュなど）を見つける、と書く（確認済み）。引数の偏らせ方（biasing）は、**定量的な裏づけがあるときだけ**足し、基本は既定の乱数を信じる。本番の分布を真似ても効果がなかった例を挙げている。
- 操作の集合を、最小化の癖に合わせて「簡単なもの」から並べる（`enum` の先頭が優先して縮小される）という実務の工夫も書かれている（確認済み）。
- ShardStore が見逃した例が 1 件ある（確認済み）。新しいキャッシュのサイズがテストで大きく設定されていたため、キャッシュミスの経路に届かず、コードレビューで見つかった。テストで設定を小さくしたら自動で見つかった。モデルが実装の内部状態を見ないので、「モデルの状態の網羅」だけでは足りない例である。
- **ModelFuzz**（2024、arXiv 2410.02307、確認済み）: TLA+ のモデルの状態の新しさを網羅の基準にするファザー。実装の実行のイベントをモデルの action に写し、TLC で訪れたモデルの状態を数え、新しい状態に届いた実行を「面白い」として変異する。RedisRaft ではランダムより 2.58 倍の抽象状態、Two-Phase Commit では 1.16 倍。Etcd-raft では網羅の比がなく、ランダムと同程度の網羅だった（5 章。「ランダムのほうが早く見つけた」は今回は確かめられず、未確認）。RedisRaft で 13 件の不具合のうち 12 件を見つけた（ランダムは 8、トレース誘導は 9。5.4 節）。v3 の論文は全体で未知の不具合 12 件（Etcd-raft 1、RedisRaft 11）と書く（5.6 節）。ただし arXiv の最新の要旨のページは 13 件と書いており、版で数が違う。「ModelFuzz だけが見つけた」件数は、要旨が 4、5.4 節が 1、5.6 節が 2、図 7 の表が 3 以上と、箇所で食い違う（v3 で確認）。

**性質ベーステストの状態機械の道具（確認済みは API の存在）**

| 言語 | 道具 | 形 |
|---|---|---|
| TypeScript | fast-check の `commands`・`modelRun`・`asyncModelRun`（4.11.0。MIT） | `check`（前提）と `run`（実行と比較）を持つコマンドの列。縮小あり。スケジューラで競合も試せる |
| Python | Hypothesis の `RuleBasedStateMachine`（`@rule`・`@precondition`・`@invariant`・`@initialize`。6.170.27。MPL-2.0）。CrossHair を裏方にできる | 前提は `assume` より `@precondition` を勧める（文書） |
| Go | rapid の状態機械 | 上記 |
| Java | jqwik の `ActionSequence` | 上記 |
| Rust | proptest などと `quint-connect`（`09`） | — |

所見: どの道具も、**モデル（操作の前提と更新）を人が書く**。uso800 の仕様に同じ内容がすでにある（`action` のガードと更新）。二重管理がずれの温床になる。これが 5 章 C の動機。

**記号実行との組み合わせ**: CrossHair は Hypothesis の裏方になり、ランダムの入力を SMT の入力に置き換えられる（要旨のみ）。組み合わせの効果を測った報告は見つからなかった（未確認）。

### 3.3 (c) 実行時検証（RV）

- Havelund と Roşu（TACAS 2002）は、**過去の時相論理（ptLTL）の式から、動的計画法の監視器（モニター）を作る**アルゴリズムを示した。生成した監視器は、各イベントで定数時間のうちに式の部分式の真偽を更新し、全体の計算は式の大きさに比例する（要旨）。今回の確かめ直しでは論文のページを開けず、確認できていない。未確認）。
- MonPoly は計量一階時相論理（MFOTL）、DejaVu は一階の過去の時相論理（BDD による符号化）で、時間窓を持たない（2026 年の論文の記述、要旨のみ）。
- PObserve（確認済み）: ログ解析器（利用者が書く）がサービスのログを、時刻つきのイベントに変え、整列器が全体の順に並べ、振り分け器が仕様ごとに配る。**追加の計装は要らない**。統合テストでも本番でも使える。CLI は「数 GB まで」のローカルのログ向けとされる（CLI の文書の要旨）。2025 年の CACM の記事（AWS の「システムの正しさの実践」）が PObserve に触れる（要旨のみ）。
- 所見: uso800 の `trace` は、「全体のログを読み、SAT で許されるか（未知の値も含めて）を調べる」ので、**事後の検査**であり、監視器ではない。過去の演算子（`before`・`once`・`historically` など。`grammar.md` 14 章）は有限のログで評価できるので、**1 状態ずつの更新で動く監視器にできる式の部分集合**がある。時間がないとき（`eventually` など、活性）は監視器にならない（有限のログでは偽にならない）。

### 3.4 (d) 抽象化関数＋差分テストで「ずれなし」を有界に調べる

- **Cedar**: 実行可能な Lean のモデルと Rust を、cargo-fuzz の差分ランダムテストで突き合わせる（`09` 3.2 節）。21 件が差分ランダムテストと性質ベーステストで見つかった（要旨。ほかに証明中に 4 件で、合計 25 件）。
- **ShardStore**: 参照モデル（Rust の簡単な実装。実装の約 1%）と、操作の列を両方に流して結果と状態を比べる適合検査。クラッシュ・ディスク故障を操作に混ぜる（確認済み）。並行性は stateless model checking（別の道具）。
- **TLA+ のトレース検証**（`09` 3.4 節）: CCF で 6 件。
- 所見: 3 つとも「**モデルは実行できる形で、実装と同じリポジトリにある**」。uso800 の `.uso` は検査はできるが、いまのところ「実行できるモデル」ではない（`enabled`・`simulate` は uso800 本体を呼ぶ）。

## 4. 先例の実績

| 先例 | 見つかったもの | 規模・費用 | 出典の区分 |
|---|---|---|---|
| Cedar（AWS） | 不具合 25 件。うち 21 件が差分ランダムテスト・性質ベーステスト、4 件が証明中（要旨で確認） | Lean のモデル 1,673 行・証明 5,714 行・Rust 15,693 行（この回では未再確認）。開発工数は未確認 | 要旨は確認済み、行数は `09` |
| ShardStore（AWS S3） | 本番に出る前に 16 件（クラッシュ整合性・並行性を含む）。1 件は検査が見逃し、コードレビューで発見 | 実装 44,048 行、単体・統合テスト 19,540 行、参照モデル 450 行、機能の検査 4,860 行・クラッシュ 2,661 行・並行 901 行（全体 72,460 行）。検査と参照モデルは全体の 13%・実装の 20%。最初は専門家 2 人が 9 か月（フルタイム）、3 人目が 3 か月。のちに実装チームが引き継ぎ、検査の行の 18% が非専門家の最終更新。「検証で 3〜10 倍」と比べて軽いと著者は書く | 確認済み（論文の本文） |
| CCF（Microsoft） | 6 件 | TLA+ の仕様に 17 の action・13 の変数 | `09` |
| ModelFuzz | 未知の不具合 12 件（RedisRaft 11・Etcd-raft 1） | — | 確認済み（取得した論文） |
| SCION ルータ（Gobra） | プロトコルと実装の重大な不具合（件数は要旨になし） | 約 4,700 行の Go。プロトコルの Isabelle が 2〜3 人年・16,100 行、Gobra の注釈が約 2.5 人年・13,400 行 | 確認済み（論文の本文） |
| Gillian（JS・C） | AWS Encryption SDK のヘッダ読み取り部（JS 版・C 版）で不具合 | 件数・規模は未確認 | 要旨のみ |
| ESBMC-Python | Ethereum Consensus Specification の実際の問題 1 件 | 検証は数ミリ秒 | 要旨のみ |
| P 言語（AWS） | IoT の OTA 更新のプロトコルのモデルで 3 件。S3 の強い整合性のプロトコルを P でモデル化 | 不具合の総数の公表は見つからず | P の事例ページの要旨 |
| TLA+（DynamoDB の複製） | 3 件、最長 35 ステップのトレース | 939 行の TLA+ | 2015 年の CACM の要旨のみ（検索結果の記述） |

読み取れること（所見）:

- **見つけているのは、ほぼ「モデルとの差」か「設計の誤り」**で、型や言語の機能の誤りは主役でない。uso800 の「仕様の嘘を探す」と「実装のずれを探す」の両方に当たる。
- 工数は「**モデルを実装と同じ言語で保守する**」ことで下がっている（ShardStore の 450 行）。モデルの出所が別の言語（Lean・TLA+）だと、モデルの専門家が要る（Cedar の証明 5,714 行）。
- 検査が見逃す例（ShardStore の cache、Cedar の非停止）は、**モデルの状態の網羅ではなく、実装の内部の経路**が原因だった。モデルの状態で測る網羅（ModelFuzz 型）と、実装のコードの網羅は、両方要る。

### 実験: fast-check で `examples/order-impl-ts` を回す（小さい実験）

**やったこと**（スクラッチ `/tmp/claude-0/r28-b/fc/`。リポジトリは変えていない。uso800 は `--release` でビルドして使った）:

1. `order.ts`（実装と `abstractState`）をそのまま使い、fast-check 4.11.0 の `commands`・`modelRun` で、モデルを `order.uso` のガードと更新から**手で写して**（約 40 行）書いた。コマンドは 2 種類: `Accept`（モデルのガードが真の操作。実装が受け入れ、状態がモデルと一致すること）、`Reject`（ガードが偽の操作。実装が拒み、状態が変わらないこと）。注文は 1〜3 個、列は最大 30 操作。
2. 間違いごとに、種を 1〜50 に変えて、1・10・100 回の実行（`numRuns`）で何種で見つかったかを数えた（正しい実装は 0 件で、誤検出なし）。
3. 比較として、`uso800 testgen order.uso --count 10 --steps 5 --rejects 30`（128 件。accept 10・reject 118）を同じ TypeScript 実装に再生した（`accept` の途中で拒否されたか、`reject` の操作を実装が受け入れたかだけを見る簡易の再生）。

**結果**（50 種のうち見つかった数）:

| 間違い | 型 | accept のみ（N=1 / 10 / 100） | accept＋reject（N=1 / 10 / 100） | testgen の 128 件の再生 |
|---|---|---|---|---|
| `ship-unpaid` | ゆるすぎる | 0 / 0 / 0 | 15 / 48 / 50 | reject を 10 件受け入れた |
| `cancel-shipped` | ゆるすぎる | 0 / 0 / 0 | 0 / 0 / **14** | 2 件 |
| `double-refund` | ゆるすぎる | 0 / 0 / 0 | 0 / 2 / **15** | 13 件 |
| `refund-rewrites-status` | 余計に書き換える | 8 / 41 / 50 | 1 / 21 / 50 | 26 件（status が書き換わるため、あとの reject が通る） |
| `cancel-touches-next` | 余計に書き換える | 15 / 47 / 50 | 10 / 41 / 50 | accept で 10 件拒否、reject で 13 件 |

読み取れること:

- 「ゆるすぎる」3 つは、**拒むべき操作を生成しない限り原理的に見つからない**（`docs/guide/implementation-testing.md` 7 章の Rust 版の表と同じ傾向。TypeScript の実装でも成り立つことを確かめた）。
- 拒むべき操作を足しても、`cancel-shipped`（出荷してから同じ注文をキャンセルする）と `double-refund`（返金を 2 回）は、**特定の順序と引数がそろわないと起きない**ので、100 回の実行（1 回あたり最大 30 操作）でも 14〜15 種 /50 にとどまる。`testgen` は「偽のガードの組が違うもの」を状態ごとに数え上げるので、1 回で当たる。
- 逆に、fast-check のモデルは**手で 40 行書いた**。`order.uso` のガードの写し間違いは、実装のずれと区別がつかない（この実験では写し間違いは出なかったが、構造上起こりうる）。

**限界**: 玩具の仕様（4 つの action・注文 1〜3 個）。fast-check の既定の乱数と生成の設定（`maxCommands: 30`・注文の個数 1〜3）に結果が依存する。testgen の再生は状態の比較（フレーム）を見ていないので、`refund-rewrites-status` の 26 件は「あとの reject が通った」件数で、フレームの違反そのものではない（フレームは `trace` が見る。`implementation-testing.md` 7 章）。統計は 50 種の個数だけで、信頼区間は出していない。

## 5. uso800 への示唆

前提: 以下はどれも [案]。決定ではない。反例 JSON が正本、有界の結果にはどこまで調べたかを出す、という既存の原則に合わせる。

### 5.1 候補 E: 言語別の手引き（Python・Go・Java）

- **何の話か**: `docs/guide/implementation-testing.md` 8 章は「他の言語でも同じ形のログを出せばよい」と一文で済ませている。Python（Hypothesis の `RuleBasedStateMachine`）、Go（rapid）、Java（jqwik の `ActionSequence`）で、抽象化関数・ログの出力・`testgen` の再生・`trace` の呼び出しを、`order-impl-ts` と同じ粒度の例にする。
- **よい点**: 実装は小さい（ログの形は言語を見ない）。ShardStore の「モデルを実装と同じ場所に」の考えと合う。Hypothesis は CrossHair を裏方にできる（記号実行の入口にもなる）。
- **気になる点**: 例を増やすと保守が増える。CI を使わない方針なので、手元の `check-all.sh` に入れる負担がある。言語ごとの道具の版が動く（Hypothesis・rapid の API が版で変わる）。
- **おすすめ**: **やる**。まず Python 1 つ（CrossHair の `diff_behavior` を試す枝は、ここで確かめる）。

### 5.2 候補 B: `testgen` の網羅の基準を強める

- **何の話か**: いまの reject は「action ごとに M 個。偽のガードの組が違うものを先に、状態が短いものを優先」。accept は「本質的に違う」トレースを N 個。これに次の基準を足し、`--cover` で選び、**達成した網羅と、足りなかった部分**を結果に出す。(1) **遷移の網羅**（`init` から到達できる状態で、どの action も 1 回は成功する）、(2) **遷移の対の網羅**（action a の直後に b。`cancel` → `refund` など）、(3) **ガードの項ごとの網羅**（連言の各項について「その項だけが偽」の reject。MC/DC の簡略版）、(4) **状態の新しさ**（ModelFuzz 型の考えを、実装側のファザーに渡すための状態の列挙）。
- **よい点**: `testgen` の「どこまで調べたか」（`exhausted`・`skipped`）の考えにそのまま乗る。ガードの項ごとの reject は、4 章の実験の「ゆるすぎる」型に効く（`cancel-shipped` は「`status in Unpaid + Paid`」の項だけが偽、のケース）。実験では 128 件で足りた。
- **気になる点**: 到達できない組み合わせの扱い（`skipped` に理由を書く）。数が増えるので、`--count`・`--rejects` との関係の決めが要る。ShardStore は「引数の偏りは裏づけがあるときだけ」と書く。uso800 の選び方も、先に基準を数え、実測（変異テスト `selfcheck`）で効きを確かめてから既定にするのがよい。
- **おすすめ**: **やる**（ガードの項ごとの reject が先。小〜中）。(4) は 5.4 の後。

### 5.3 候補 C/A: 仕様から「実行できるモデル」を出す（`uso800 model`）と、そこから作る実行時モニター・テストの雛形

- **何の話か**: `.uso` の `action` のガード・更新・フレーム、`invariant`、過去の演算子の安全性の部分を、**言語の中の関数**（まず TypeScript、次に Python・Rust）として書き出す。形は `enabled(state): Call[]`・`step(state, call): State | null`・`check(state): string[]`（破れた invariant）。関係・集合・`one`/`lone`・限量子・閉包・整数の小さい部分は、小さい実行時ライブラリ（約数百行）で扱う。
  - **C: 雛形の生成**: fast-check・Hypothesis の `commands`/`rule` の雛形に、上のモデルをつなぐ。人は抽象化関数と、実装を呼ぶ `run` だけ書けばよい（4 章の実験の手書きの 40 行がなくなる）。
  - **A: 実行時モニター**: 実装のイベントごとに `step` と `check` を呼ぶ。`uso800` を呼ばず、本番のプロセス内（または PObserve のようなログ解析器の後ろ）で動く。違反は `trace` と同じ形の `divergence`（遷移・どの条件が偽か）で出す。
- **よい点**: ShardStore・Cedar の「モデルは実行できて、実装の隣にある」を、**仕様の二重管理なし**で得られる。`uso800 trace` と**同じ答えを返す**ことを自動で突き合わせられる（uso800 の自己検査の文化に合う。変換器の誤りを `trace` が見つける）。Frama-C が WP と E-ACSL に同じ契約を使うのと同じ形。PObserve は、実際に AWS で、設計の仕様をログの検査に使っている。
- **気になる点**: (1) 仕様の言語の全体を実行する器は大きい。まず**安全性の部分**（ガード・更新・フレーム・invariant・過去の演算子）に絞る。`eventually`・公平性などの活性は監視できない（有限のログでは偽にならない）と明記する。(2) 整数・`seq`・部分集合の sig・`ordering` の意味を、評価器（Rust）と別の言語で**そろえ続ける**負担がある（`docs/spec/` の意味の二重実装になる）。`selfcheck` の差分（生成したモデル対 `trace`）で守る前提でないと危ない。(3) 非決定（`step` が複数の次の状態を許す）の扱い: 実装の更新が 1 つに決まる抽象化なら `step` は「許すか」の判定にし、更新を実装の状態から読む（`trace` と同じく、次の状態は実装が与える）。(4) 本番で動かすなら、性能と、状態を抽象化関数で取るコスト。
- **おすすめ**: **やる価値が高いが、最大の候補**。段階を切る: ① TypeScript の `model`（ガード・更新・フレーム・invariant、整数なし）＋ `trace` との差分の自動テスト → ② fast-check の雛形 → ③ 過去の演算子と、Python・Rust への展開。決定の前に、対象の言語の範囲と「意味の二重実装」の守り方（差分の網羅）を確認したい。

### 5.4 候補 G: ログの逐次検査（`uso800 trace --follow`）

- **何の話か**: 長い本番のログを、全体を読み込まずに、1 状態ずつ検査して続ける。PObserve の流れ（ログ解析器→検査）に近い。部分ログ（未知の値）の扱いは、いまの SAT の探索をそのまま使う窓つきの方式（直近 K 状態）になる。
- **よい点**: `trace` の既存の意味を壊さずに、大きいログに使える。5.3 の A の前段になる。
- **気になる点**: 部分ログの探索は全体の整合を見るので、窓にすると「ずれなし」の意味が弱まる（`conforms` の代わりに「窓の中では許される」）。結果にその範囲を必ず出す。
- **おすすめ**: **保留**。5.3 の後。需要（本当に GB 級のログを使うか）を先に聞く。

### 5.5 候補 D: 記号実行・証明の道具に渡す前提条件・事後条件の生成

- **何の話か**: 各 `action` から、`requires` = ガード、`ensures` = 更新とフレームを、CrossHair（PEP 316 の契約。Python）・Nagini（Viper の注釈）・Gobra・JML（KeY・OpenJML・JBMC）・ACSL（Frama-C）の文法で出す。実装の状態と仕様の値の写像は、道具の言語で書いた関数にする。
- **よい点**: 軽い層（CrossHair）は自動で反例を探すので、モデルの非決定や整数の細部を人が読まずに確かめられる。重い層（Viper 系・KeY・Frama-C）は、証明まで行ける。
- **気になる点**: (1) 道具ごとに別の変換器で、保守が重い。(2) uso800 の仕様は関係（集合）の値で、道具の側の言語（リスト・辞書・ヒープ）に写すときに意味が変わる。写像の誤りを検出する手がない。(3) 重い層は人が不変条件を書く（`09` の 2.6 節と同じ壁）。(4) 軽い層で見つけた「ずれ」は、テスト（候補 C）でも見つかる。上積みが読めない。
- **おすすめ**: **後回し**。まず 5.1 の Python の手引きで、CrossHair に**手で書いた**契約を載せ、見つかるものが増えるかを小さく確かめる（実験が先）。

### 5.6 候補 H: LLM が書いた実装の採点役

- **何の話か**: Claude Code のプラグイン（`plugin/`）の流れで、LLM が TypeScript・Python で書いた実装を、`testgen` の accept・reject と `trace` で採点し、ずれの反例（どの遷移・どのガードか）を LLM に返す。`09` の 4.3 節（反例を返すと修復の成功率が上がる）の延長。
- **よい点**: 新しい機能は少ない。5.1・5.2 ができれば、手引き＋スキルで済む。
- **気になる点**: 効果の測定が要る（`plugin/evals/` の評価の組に足す）。
- **おすすめ**: 5.1・5.2 の後に、評価の組の一件として。

### 5.7 おすすめの順

1. 5.1（Python の手引き 1 つ。小）→ 2. 5.2（ガードの項ごとの reject。小〜中）→ 3. 5.3（`uso800 model` の TypeScript 版。大。範囲の決定が要る）→ 4. 5.4・5.6 → 5. 5.5。

## 出典

### 1〜2 章

- Gillian の文書（JS・symbolic testing）: https://gillianplatform.github.io/sphinx/js/index.html 、https://gillianplatform.github.io/sphinx/_sources/js/symbolic-testing.rst.txt
- Gillian（PLDI 2020）: https://www.doc.ic.ac.uk/~sja3417/publications/GillianPLDI2020.pdf 、arXiv 版: https://arxiv.org/pdf/2105.14769
- JaVerT 2.0（POPL 2019）: https://www.doc.ic.ac.uk/~gcs817/papers/popl.pdf
- Gillian Part II（CAV 2021）: https://doi.org/doi:10.1007/978-3-030-81688-9_38
- ESBMC の公式ページ: https://esbmc.github.io/ 、ESBMC の概観論文（2026）: https://arxiv.org/html/2605.26169v2
- ESBMC-Python: https://arxiv.org/html/2407.03472v1
- CrossHair: https://github.com/pschanely/CrossHair 、PyPI: https://pypi.org/project/crosshair-tool
- Nagini: https://github.com/marcoeilers/nagini 、CAV 2018: https://link.springer.com/10.1007/978-3-319-96145-3_33 、PyPI: https://pypi.org/project/nagini
- Gobra（拡張版）: https://arxiv.org/pdf/2105.13840 、2025 年の成果物: https://zenodo.org/records/15756716
- SCION ルータ（Protocols to Code）: https://arxiv.org/abs/2405.06074
- Java の事例研究（2018）: https://arxiv.org/pdf/1809.03162 、KeY の経験報告: https://arxiv.org/pdf/1811.10818 、JJBMC と KeY（2023）: https://doi.org/10.1145/3594729
- jqwik の Javadoc: https://jqwik.net/docs/1.9.2/javadoc/net/jqwik/api/stateful/package-summary.html
- rapid: https://pkg.go.dev/pgregory.net/rapid
- Frama-C: https://frama-c.com/html/documentation.html 、https://en.wikipedia.org/wiki/Frama-C
- Dafny: https://dafny.org/dafny/Installation 、https://en.wikipedia.org/wiki/Dafny
- fast-check（モデルベースの文書）: https://fast-check.dev/docs/advanced/model-based-testing/ 、npm: https://www.npmjs.com/package/fast-check
- `@firfi/quint-connect`: https://app.unpkg.com/@firfi/quint-connect@2.1.0/files/README.md
- Hypothesis の状態機械: https://hypothesis.readthedocs.io/en/latest/stateful.html
- 版・ライセンスは PyPI・npm の登録簿（`pypi.org/pypi/<name>/json`、`registry.npmjs.org/<name>/latest`）で 2026-12-01 に確認

### 3 章

- EB2ALL・Event-B のコード生成: https://wiki.event-b.org/index.php/Code_Generation 、https://arxiv.org/pdf/2008.02935 、https://www.arxiv.org/pdf/1602.02004
- 状態ベースの網羅の基準: https://link.springer.com/10.1007/978-3-030-31157-5_5
- ModelFuzz: https://arxiv.org/html/2410.02307v3
- Havelund と Roşu（TACAS 2002）: https://fsl.cs.illinois.edu/publications/havelund-rosu-2002-tacas.html
- DejaVu・MonPoly の説明を含む 2026 年の論文: https://arxiv.org/pdf/2610.08928
- PObserve: https://p-org.github.io/P/advanced/pobserve/pobserve 、https://p-org.github.io/P/advanced/pobserve/pobservecli 、https://p-org.github.io/P/advanced/pobserve/logparser
- AWS の「システムの正しさの実践」（CACM 2025）: https://cacm.acm.org/practice/systems-correctness-practices-at-amazon-web-services
- P の事例: https://p-org.github.io/P/casestudies

### 4 章

- ShardStore（SOSP 2021）: https://jamesbornholt.com/papers/shardstore-sosp21.pdf
- Cedar・CCF・TLA+ のトレース検証: `docs/research/09-spec-impl-conformance.md` の出典
- 実験の素材: `examples/order-impl-ts/`・`examples/order.uso`・`docs/guide/implementation-testing.md` 7 章

## 確かめ直し（Round 28 第 2 段）

確かめ直した日: 2026-12-01。別の担当が、論文の本文・公式ページ・リポジトリ・PyPI/npm を開き直し、実験を再実行した。

### 再現した実験

- 4 章の fast-check の実験を、`/tmp/claude-0/r28-b/fc/mbt.ts` で再実行した（確認済み）。fast-check 4.11.0。全 11 行（正しい実装 2 行・間違い 5 つ × 2 モード）の数が、文書の表とすべて一致した。`ship-unpaid` は accept のみで 0/0/0、accept＋reject で 15/48/50。`cancel-shipped` は 0/0/14、`double-refund` は 0/2/15。`refund-rewrites-status` は 8/41/50 と 1/21/50、`cancel-touches-next` は 15/47/50 と 10/41/50。正しい実装は誤検出 0 件。種を固定しているので、同じ結果になるのは当然ではあるが、実装とモデルに手を入れていないことは確かめられた。
- 表の最右列（`testgen` の 128 件の再生）は、今回は再実行していない（未再現）。

### 直した所

| 何を | 資料 | 直し方 |
|---|---|---|
| Nagini の「README は Python 3.9〜3.12、PyPI は 3.12 以上で食い違い」 | GitHub の README | 誤り。README は Python 3.12〜3.14・Java 11 以上と書き、PyPI（1.3.1・3.12 以上）と合う。食い違いの記述を削った。PEP 484 の必須は README に書かれておらず、未確認に変えた |
| Gobra・SCION の工数（未確認だった） | arXiv 2405.06074 の本文 | 確認済みに変えた。Isabelle のプロトコルが 16,100 行・2〜3 人年、Gobra の注釈が 13,400 行・約 2.5 人年。「証明まで届く道」の費用を示す数字なので 1 章の「実システムに使った実績」を支える。14 の検証課題（2105.13840）も本文で確認 |
| ESBMC の「9 つの言語」 | arXiv 2605.26169 の本文 | 「9 つの入口」に直した。C++03 と C++11 以降を別に数えるので、言語では 8。賞 43 件（35＋8）・JS/TS の入口なし・自己引用 24%（引用元 107 件のうち 26 件）は確認済みに変えた |
| ModelFuzz の不具合の数 | arXiv 2410.02307 の v3 の本文と最新の要旨のページ | v3 は 12 件（Etcd-raft 1・RedisRaft 11）、最新の要旨のページは 13 件で、版で違う。「ModelFuzz だけが見つけた」件数は 4（要旨）・1・2・3 以上（表）と 4 通りあった。RedisRaft の 12/13 対ランダム 8、2.58 倍・1.16 倍は確認済み。「Etcd-raft でランダムのほうが早く見つけた」は確かめられず未確認に変えた |
| Cedar の「25 件のうち 21 件」 | arXiv 2407.01688 の要旨 | 21 件が差分ランダムテストと性質ベーステスト、ほかに証明中に 4 件（合計 25）と直した。行数（1,673・5,714・15,693）は今回は再確認していない |
| jqwik の「不変条件を各操作のあとに確かめる」 | jqwik の Javadoc と利用の手引き | `ActionSequence` が列を生成し `withInvariant` を付けられるのは確認。「各操作のあと」は読み取れず、未確認に変えた |
| `@firfi/quint-connect` が公式かどうか | npm の登録情報 | 作者は個人（`dearlordylord`）で、公式ではないと確認 |
| rapid | pkg.go.dev | MPL-2.0・v1.3.0（2026-03-30）・`T.Repeat`・`StateMachine`・縮小を確認。ページは「最新の版ではない」と表示する |
| Frama-C | Wikipedia の版の表 | 33.0 Arsenic（2026-07-24）は確認。32.0 の日付は表になく、要旨のまま。ライセンスは「ほぼ LGPL、一部 BSD」 |
| PObserve | P の公式ページ | ログ解析器は利用者が書く、計装は要らない、CLI は「数 GB まで」を確認 |
| Havelund・Roşu（TACAS 2002） | 論文のページ（取得に失敗） | 要旨の記述に「未確認」を足した |

### 確かめられたもの（直さなかった）

ShardStore のすべての数字（実装 44,048 行・単体テスト 19,540 行・参照モデル 450 行・機能の検査 4,860 行・クラッシュ 2,661 行・並行 901 行・合計 72,460 行・全体の 13%・実装の 20%・専門家 2 人 9 か月と 3 人目 3 か月・18%・16 件・見逃し 1 件・Alloy/SPIN/Python を検討・3〜10 倍との比較）。fast-check の API（`commands`・`modelRun`・`asyncModelRun`・`scheduledModelRun`・縮小）、Hypothesis の状態機械（`@rule`・`@precondition`・`@invariant`・`@initialize`、`precondition` を勧める文）、fast-check・CrossHair・Hypothesis・Nagini のライセンスと版（PyPI・npm）、CrossHair の GitHub の星 1.4k・`diff_behavior`・`cover`・Hypothesis の裏方、Dafny の出力先と版（4.11.0。JavaScript は Node 16、Python は 3.7、Go は 1.18、Rust は部分的な対応）、Gillian-JS が ES5 向けであること（リポジトリの README）。

### 確かめられなかったもの（未確認のまま）

Gobra・KeY・OpenJML・Event-B の生成器の個別のライセンス、CrossHair の「CPython のみ」、Gillian の「厳格モード」の限定（README は ES5 とだけ書く）、DejaVu・MonPoly の記述、P 言語の事例、TLA+（DynamoDB）の数字、`testgen` の 128 件の再生の結果。

### 結論への影響

1 章の要点と 5 章のおすすめの順は変わらない。直したのは数字と版・ライセンスの食い違いで、設計の判断を動かすものはない。ひとつだけ補強になったのは Gobra の工数（約 2.5 人年と 13,400 行の注釈）で、「重い層は人が契約を書く費用が大きく、TypeScript・Python・Go では証明よりモデルとの突き合わせが現実的」という 1 章の判断を支える数字になった。
