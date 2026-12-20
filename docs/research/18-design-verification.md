# 18. 設計の段の形式検証の先行事例と、uso800 に足す候補（Round 28）

調査日: 2026-12-01。Web 検索と公式ページ・ブログの取得で確認した。「確認済み」は取得したページの記述、「所見」は調査者の推論や一般知識（要裏取り）。本文を開けず、検索結果の要約や要旨だけで確認したものは「要旨のみ」と書く。確認できなかったことは「未確認」と書く。出典の URL は章末にまとめた。

この章の候補はすべて **[案]**。どれを入れるかは人が決める。重なりを避けるため、Forge・Electrum・Quint は 12〜15 章、有界検査と証明・実装の突き合わせは 09 章に譲る。

## 1. 要点（結論）

- 要件（いま uso800 で書いているもの）と実装の間の「設計」の段には、検査の型が 3 つある。(a) **詳細化**（抽象の仕様に対して、詳細な設計が振る舞いを増やしていないか）、(b) **構造の規則**（層・依存・権限・データの流れが規則を破っていないか）、(c) **データ・API・プロトコルの設計**（スキーマの移行、状態を持つ API の契約、分散プロトコル）。
- 詳細化は、Event-B（Rodin）と TLA+ が実務の標準。形は同じで、**具象の状態から抽象の状態への写像を決め、具象の 1 歩が抽象の 0 歩（スタッター）か 1 歩に写ることを示す**。Event-B はそれを「ガードの強化（GRD）・シミュレーション（SIM）・不変条件の保存（INV）」という証明責務に分けて機械的に出す。TLA+ は写像を `INSTANCE … WITH` で書き、`Impl => Abstract` を時相の性質として TLC に検査させる。（確認済み）
- Alloy でも詳細化は書ける（Z のデータ詳細化、Mondex、アーキテクチャ様式の精緻化）。先行例はあるが、**専用の構文や道具は見つからなかった**（未確認）。uso800 の現在の文法でも、具象だけを `var` に持ち、抽象を写像の関数で導けば、前向きのシミュレーション（1 歩）を `assert` と `check` で調べられる（6.1 の実験で確認済み）。
- ただし 6.1 の実験で、**現在の文法では書けない・不便な所が 4 つ**見つかった。(1) 抽象の遷移の関係を `action` から再利用できず、`pred` で二重に書く。(2) 1 歩のシミュレーションは状態の対（`'`）の性質なので、`unbounded steps` と `check inductive` が断る（E0390・E0420）。有界でしか確かめられない。(3) 抽象と具象を別ファイルにして `open` で合わせる道がない（`open` は名前の空間に入れるだけで、`action` 本体から別の操作の発生を呼べない。E0430）。(4) 反例が「どの具象の操作が、どの抽象の遷移を壊したか」の形で出ない。
- アーキテクチャの検査は、Alloy の先行研究（Kim と Garlan のアーキテクチャ様式）と、実務の AWS の自動推論（Zelkova・Tiros）が代表。後者は SMT で解いており、関係論理の有界検査とは道具が違うが、**問いの形（「公開されうるか」「到達できるか」）は uso800 の `check` と同じ**。依存グラフ・IAM などの実データから関係のインスタンスを作って規則を `check` する使い方は、uso800 の `inst`（部分インスタンス）・`test --against` の延長で実現できそう。
- 実績は、設計の段のモデル検査が**実装より前に不具合を見つける**ことを示す（AWS の 2014〜2015 年の報告で、DynamoDB 3 件・S3 のネットワーク 2 件・EBS 3 件など）。MongoDB の報告は逆の教訓も示す。**抽象度の高い仕様と実装のトレースの突き合わせは割に合わず中止した一方、テスト生成は成功した**。
- 候補とおすすめ（6 章）: **A. `refines` の検査（抽象・具象・写像の 3 つ組。1 歩のシミュレーション・スタッター・抽象の活性の保存を一括で出す。有界、のちに 1 歩の帰納性として無界）**を最優先でおすすめ。次に **B. 設計の規則の道具立て（依存グラフ → インスタンス → 規則の `check`。新構文なしでまず手引きと例）**。**C. 設計 ↔ 要件 ↔ 実装の追跡（要件の表に「設計」列）**は小さくて効く。ほかは見送り。

## 2. 詳細化

### 2.1 Event-B / Rodin

確認済み（Rodin Handbook の詳細化の章）:

- 詳細化の証明責務の主なものは次の 3 つ。**GRD（ガードの強化）**: 具象の事象が有効なら、対応する抽象の事象のガードが成り立つ（ラベル `concrete_event/abstract_guard/GRD`）。**SIM（シミュレーション）**: 再利用した変数について、具象の事象の更新が抽象の事象の更新と同じになる（`.../abstract_action/SIM`）。**INV（不変条件の保存）**: 具象の不変条件（抽象とつなぐ**糊の不変条件**を含む）が事象のあとでも成り立つ。
- 具象の事象に無い抽象の引数は、**witness**（`p = …` の形の述語）で値を与える。これは独立の証明責務ではなく、GRD・SIM の中で使う。
- 収束する事象の **variant**（減っていく量）と、デッドロックの自由は、取得したページには書かれていなかった（未確認。再取得でもページに VAR・デッドロックの記述は無かった）。Rodin の証明責務の一覧（GRD・SIM・INV・VAR・FIN・DLK など）は検索結果の要約から分かるが、本文での確認は GRD・SIM・INV の 3 つだけ。INV のラベルは `concrete_event/concrete_invariant/INV`（確認済み）。
- 2025 年の arXiv に、Event-B の詳細化の計算を Python で実装した pyeb がある（確認済み: arXiv 2505.13454。不変条件の保存・ガードの強化などの証明責務を作り、Z3 で検査する。題材は二分探索・平方根など逐次のアルゴリズム）。Rodin の最近の版や 2026 年の変更は未確認。

所見:

- Event-B の強みは、詳細化の条件を**機械が証明責務として全部書き出す**こと。人が書くのは具象の状態・事象・糊の不変条件だけ。uso800 に足すなら、この「責務の書き出し」の部分が移植しやすい。有界検査では、責務をそのまま `check` にでき、反例は「どの事象の、どの責務が破れたか」で返せる。
- 糊の不変条件を**関係**で書ける（写像が関数でなくてもよい）点は、関係論理と相性がよい。Event-B は集合論と述語論理で、関数的な写像を前提にしないため。

### 2.2 TLA+ の refinement mapping

確認済み（Hillel Wayne の 2021 年の記事）:

- 仕様は挙動に関する時相論理の述語で、`Impl` が `Abstract` を詳細化するとは、`ImplSpec => AbstractSpec`（実装が許す挙動はすべて抽象も許す）こと。抽象の安全性・活性が実装に引き継がれる。
- 写像は具象の状態から抽象の状態への関数で、`INSTANCE Abstract WITH 抽象の変数 <- 具象の式` で書き、`Refinement == Mapping!Spec` を TLC に時相の性質として検査させる。
- 限界: 抽象の状態変数のすべてに写像が要る。隠す変数を使う時相の存在量化 `\EE` は TLC が扱えない（確認済み: 脚注 6）。補助の変数も写像が要る。大きい実装では写像が重い（確認済み: 記事の「Refining is Hard」の節は、大きさ・全変数の写像・低レベルの細部・到達性の保証がないこと・普及への疑いを挙げる）。TLA+ にはコードまで詳細化するツールがない（記事の趣旨からの所見）。「詳細化が破れたとき、設計の誤りか写像の誤りかは人が見分ける」は記事の記述としては確認できなかった（所見。Round 28 第 2 段で「確認済み」から外した）。

要旨のみ: Cornell の講義資料は、詳細化を「具象の 1 歩が、抽象の 1 歩か抽象のスタッターに写る」と整理している。TLC が `[Next]_vars` で写像つきの性質を検査した報告がメーリングリストにある。Apalache で写像を検査した報告は、見つけた範囲では無かった（未確認）。

所見:

- 「**写像は具象から抽象への関数**」「**スタッターを許す**」の 2 点が、有界検査でも要になる。uso800 はすでにスタッターを既定で許す（grammar.md の 3.6）ので、抽象の側のスタッターは書きやすい。
- 活性の保存（抽象で成り立つ `eventually` が具象でも成り立つ）には、具象が抽象の進みを**無限にスタッターし続けない**ことが要る（公平性の仮定が絡む）。6.1 の実験でも、公平性なしでは破れ、`fair action` を付けると通った。

### 2.3 Alloy での詳細化

確認済み（検索結果の要約）と要旨のみ:

- Z のデータ詳細化を Alloy Analyzer で検査する研究がある（「抽象と具象の型の間の取り出しの関係を見つける」。シミュレーションの検証）。要旨のみ。
- **Mondex**（Ramananandro、Formal Aspects of Computing 2008）: Z の仕様から Alloy の仕様を作り、Alloy Analyzer で検査した。詳細化の定理を Alloy で検査し、**元の Z の仕様の証明の誤り**を指摘した（確認済み: 著者のページと出版社の要旨に「証明の推論の誤り」とある。個別の誤りの名前〔Abort/AbIgnore の場合分けなど〕は本文で確かめられず、未確認）。中間の「Between」モデルを置き、後ろ向きの詳細化（予言変数つき）を含む（要旨のみ）。スコープは利用者が毎回与える有限のもの。本文は未読。
- **Kim と Garlan**（ISSTA 2006、JSS 2010）は、アーキテクチャ様式の検査で、様式の性質・様式の合成・**ある様式が別の様式を詳細化するか**を扱う（目録の記述のみ。3 章）。
- Alloy 6 の時相の機能を使った詳細化の専用ツールは、見つけた範囲では無かった（未確認）。

所見（Alloy 流の 3 つの書き方）:

1. **同居型**: 抽象と具象の状態を 1 つの仕様に持ち、写像の関係で結ぶ。具象の 1 歩に抽象の 0 または 1 歩を対にした合成の操作を手で書く。仕様が 2 倍になり、対応が正しいことの信用が落ちる（抽象の操作を二度書くため）。
2. **導出型**: 具象の状態だけを持ち、抽象の状態は写像の関数で導く。抽象の遷移は関係として別に書き、`always (具象の 1 歩 ⇒ 抽象の 0〜1 歩)` を検査する。6.1 の実験はこれ。
3. **性質の保存型**: 写像を書かず、抽象の安全性・活性だけを具象の言葉に訳して `check`。写像が要らないが、詳細化そのものの保証にはならない。

### 2.4 Z・VDM・ASM

要旨のみ・一般知識（所見）:

- Z・VDM の詳細化は、データ詳細化（取り出しの関係による前向き・後ろ向きのシミュレーション）と操作の詳細化（事前条件の弱め・事後条件の強め）の条件に分かれる。Event-B のガードの強化・シミュレーションは、この伝統を受けている。ASM（抽象状態機械）の詳細化は、**段階的な詳細化の写像と、1 歩が複数歩に化ける「n 対 m の対応」**を明示する。
- Z の詳細化の検査器を作った報告（Building a refinement checker for Z、arXiv 1106.4092）が検索で出たが、本文は未読（要旨のみ）。

### 2.5 有界検査で詳細化を調べる方法

所見（以上をまとめた uso800 向けの整理）:

| 方法 | 調べること | 有界で |
|---|---|---|
| 前向きシミュレーション（1 歩） | 具象のどの 1 歩も、抽象の 0 または 1 歩に写る | `check` で `always` の中の 1 歩。6.1 の実験で動いた |
| 後ろ向きシミュレーション | 抽象の将来の選択を、具象が後から決める場合（予言変数が要る） | 有界では、トレースを先読みする補助変数で書く。**未実験** |
| スタッターの扱い | 具象の複数の 1 歩が抽象の 1 歩に化ける。抽象の側が進まないスタッターが無限に続かない | 公平性（`fair action`）と `eventually` で調べる。実験で確認 |
| 活性の保存 | 抽象で成り立つ `eventually P` が具象でも | 公平性つきの `check`。実験で確認 |
| 有効性の保存（デッドロック） | 抽象の操作が有効なら、具象のどれかが（いずれ）有効 | `check deadlock` の対と、`enabled` の比べ |

どれも 1 つの写像が正しいことが前提で、**写像の誤りと設計の誤りを反例から見分ける**ことが、利用者にとっての難所になる（TLA+ の記事の指摘と同じ）。

## 3. アーキテクチャ

### 3.1 Alloy によるアーキテクチャ様式（Kim と Garlan）

確認済み（目録・書誌の記述のみ）:

- Jung Soo Kim と David Garlan の ISSTA 2006「Analyzing architectural styles with Alloy」と、JSS 83(7) 2010「Analyzing Architectural Styles」。システムが、アーキテクチャについての述語を満たすか、2 つの様式を合成できるか、**ある様式が別の様式を詳細化するか**を検査する。動機は、様式の数と複雑さが増え、健全な様式を設計することが難しくなっていること。
- C2 様式を Alloy で解析した報告（academia.edu）がある。要旨のみ。

未確認: 論文の本文（様式を Alloy でどう書くか、規模、見つけた誤りの数）。

### 3.2 ADL とモデリング言語

確認済み（検索結果の要約）:

- SysML v2 の形式検証については、2024 年の論文が Gamma・MP-Firebird・Imandra・SAVVS・SysMD の 5 つの道具を評価している。Alloy は含まれていない。NIST の報告（2022 年、2024 年に更新）は、SysML の振る舞いのモデルの論理的な版を Alloy に翻訳し、**振る舞いのモデルが実行可能か**を調べる（SysML v1 向け）。
- AADL: 2025 年に Galois と i3 が SysML v2 向けの AADL ライブラリを開発している（SysML v2 の 2025 年 9 月の版をきっかけにした）。AADL を SysML v2 に変換する規則の研究（SAE 2024）。
- 2025 年に、AADL を SysML v2 または Alloy 経由で形式解析した論文は見つけられなかった（未確認）。

所見:

- ADL（Wright・Darwin など）の本文は今回未取得で、名前の列挙に留まる（未確認）。Wright は CSP でコネクタの振る舞いを書く、Darwin は π 計算で構成を書く、というのが一般知識だが、裏取りは要る。
- 設計の記述の「標準」は、SysML v2・AADL・C4・UML のように分かれ、**どれにも関係論理の道がある**わけではない。uso800 が全部に対応するのは現実的でなく、**関係（表）として取り出せる形**（ブロック・接続・依存の一覧）を入力にするのが現実的。

### 3.3 クラウドの設計・権限・ネットワークの検査（Zelkova・Tiros）

確認済み（一次の論文 FMCAD 2018 の要旨で、SMT・PSPACE 完全・1 日に何百万回・健全な符号化を確認。IAM Access Analyzer for S3 との関係は検索結果の要約）:

- **Zelkova**: IAM・S3 のポリシーと「公開」の意味を論理式にして SMT ソルバーで解く。核の操作は**許容度の比較**（あるポリシーが別のポリシー以下の許容度か）。計算量は PSPACE 完全と報告され、1 日に数百万回呼ばれる。IAM Access Analyzer for S3 が使っている。符号化は健全（Backes らの論文）。
- **Tiros**: ネットワークの接続機構の対応づけを作り、インターネットからの到達性を、通信を送らずに調べる。内部のアルゴリズムの詳細は公開情報の範囲では見つからなかった（未確認）。
- 利用には形式手法の素養が要る、という指摘がある（要旨のみ）。

所見:

- 問いの形は uso800 の `check` と同じ（「どんな世界でも、公開されない」）。違いは解き方（SMT と、有界の SAT）と、入力が**実データ**であること。実データは大きいので、**反例探しより、データを固定して規則を評価する**（`inst` で全部を埋める）使い方になる。この使い方なら、uso800 の評価器（SAT なし）で足りる。
- Zelkova の「許容度の比較」は、uso800 の `assert P is … Q`（性質の関係。19 章）と同じ形。ポリシー P と Q を関係で書けば、「P が Q より弱くない」を `is necessary for` で書ける。

### 3.4 設計の規則を関係論理で書く

所見（既存の uso800 の機能で書ける）:

- 層の違反: `layer: Module -> Int` を持ち、`all a, b: Module | a -> b in uses implies layer[a] >= layer[b]`。
- 循環依存: `no m: Module | m in m.^uses`（`order.uso` と `perm.uso` の `NoRoleCycle` と同形。`perm.uso` の `invariant NoRoleCycle` がそのまま使える）。
- 権限の昇格・データの流れ: `^flows` の閉包で、機密の源から外部の出口へ到達できるか。
- これらは**構造の検査**で、時相は要らない。有界でも、実データを `inst` で埋めれば**無界の事実**として評価できる。

未確認: Alloy でこの種の規則を書いた論文（今回の検索では出なかった）。依存の検査の一般の道具（ArchUnit 系・Apache Causeway の module rules・BEA の IDARWIN の特許）は見つかった。後者は規則を直接書く言語を持つが、「反例を探す」道具ではない。

## 4. データ・API・プロトコルの設計

### 4.1 UML・OCL の整合性

確認済み（検索結果の要約）:

- UML のクラス図と OCL を Alloy に翻訳して検査する研究は多い（UML2Alloy 系、AlloyInEcore、Bremen 大のクラス図・オブジェクト図の整合性解析など）。クラス図の整合性（満たす例が存在するか）・独立性（ある制約が他から導けない）を、USE より桁違いに速く検査できたという報告がある（要旨のみ）。
- 課題は**規模**と、OCL の機能（文字列・コレクションの種類）の翻訳が難しいこと（要旨のみ）。
- 図の整合性は、uso800 では `run`（満たす例があるか）・`check`（制約が他と矛盾しないか）で書ける。UML の `1..*` は `some`、`0..1` は `lone`。**新しい構文は要らない**（所見）。

### 4.2 データ設計とスキーマの移行

確認済み:

- Hillel Wayne の 2019 年の記事は、データの移行を Alloy で検査する 4 段の型を示す。旧表現・新表現・移行・「移行後のデータが元と同値か」。Alloy が**過少な制約の移行**（余分な `Like` の行を作る）と、**重複の記録**、さらに「妥当な新データが、妥当でない旧データと同値になる」不一致（好きと嫌いの両方を持つ旧データ）の 3 件の反例を見つけた（確認済み）。新しいスキーマのほうが豊かなので、「妥当性の同値」は現実的でなく、「同値が妥当性を減らさない」「妥当なデータは移行後も妥当」の 2 つの弱い性質に分けた。2 つの性質（`equivalence_does_not_decrease_validity`・`migrations_stay_valid`）に分けた。両方が通ったかは取得した範囲では確認できなかった（未確認）。

要旨のみ:

- Mediator（Wang ら、スキーマの変更の前後でデータベースを使うアプリの振る舞いが同じかを、関係代数＋更新をリストの理論に符号化して SMT で検査。20 の実際の例で検証）。MIGRATOR は SAT・MaxSAT でスキーマの移行の計画を合成し、まず有界のテストで確かめ、見つからなければ Mediator を呼ぶ。
- 関係論理の有界検査（Alloy・Kodkod）を SQL のスキーマの移行に適用した直接の例は、見つからなかった（未確認）。

所見: Wayne の 4 段の型は、uso800 の現在の文法でそのまま書ける（`sig` と `fact`/`assert`、移行は述語）。`test --against`（23 章）は「旧スキーマ版の仕様」と「新スキーマ版」を比べる道具としても読める。

### 4.3 API の設計と契約

確認済み（検索結果の要約）:

- 状態を持つ REST の API を、時相論理で定式化し、実行時の監視器で違反を見つける（Klein と Namjoshi）。
- Event-B で、状態を持つ REST サービスの設計を詳細化で検証する（Rauf ら）。
- ICST 2026 の IcePick は、API の状態の変化を TLA+ で書き、TLC で到達できる状態をすべて調べ、テストの列を生成する。契約の言語 Glacier が意味の契約を足す。要旨のみ。
- spec_to_rest（プロジェクトの文書）は、Alloy（関係のモデル）・TLA+（状態機械）・Dafny（事前・事後条件）の考え方を合わせた DSL を持つ。意味は英語の散文で、検証された道具の連鎖ではない、と自分で書いている。
- OpenAPI から状態を持つテストを作る道具（Schemathesis）が実務の主流。形式検証ではなくテスト。

所見: OpenAPI は**構文（形）の契約**で、**状態の契約**（`POST` のあとに `GET` できる、など）を持たない。uso800 の `action`（操作）とその `trace`・`testgen`・`simulate` は、状態の契約の側に当たる。OpenAPI から `sig`（リソース）と `action`（`POST`・`PUT`・`DELETE`）の雛形を作り、人が事前・事後条件を足す、という流れは**候補になりうる**が、今回は設計の段の主題からは外れる。

### 4.4 プロトコルと分散の設計

確認済み:

- **AWS（2014 年の報告、CACM 2015。表は論文の PDF で確認済み）**: TLA+/PlusCal を使い、**DynamoDB のレプリケーションとグループ所属の仕様（939 行）で 3 件**の不具合を見つけた（35 ステップのトレースを要するものを含む）。**S3 の耐障害の低レベルのネットワークのアルゴリズム（PlusCal、804 行）で 2 件**と、提案された最適化の不具合。**S3 のデータ再配置のアルゴリズム（PlusCal、645 行）で 1 件**（最初の修正案にも別の不具合）。**EBS のボリューム管理（PlusCal、102 行）で 3 件**。著者は、形式手法は「ほかのどの技法でも見つけられない設計の不具合を見つける」と書く。PlusCal のほうが生産性が高い、という技術者の声も。
- **AWS（2025 年、CACM。Brooker と Desai。**未確認**: 本文は取得できず〔403〕、題名「Systems Correctness Practices at AWS: Leveraging Formal and Semi-formal Methods」と 2025 年 5 月の掲載だけを確認。以下の P・PObserve・S3 の記述は要旨のみ）**: TLA+ が数学に近く、多くの技術者は習熟に苦労した。そこで AWS は **P（通信する状態機械の言語。2019 年から AWS で開発）**を使い、マイクロサービスの文化に合わせた。**PObserve（2023 年）**は、動いているシステムの構造化ログを、P の仕様で許される挙動かどうか事後に検査する。軽い手法（性質ベースのテスト・ファジング・故障の注入。S3 の ShardStore が代表）も並べる。S3 の強い整合性（2020 年 12 月に提供）の設計では、P で中核のプロトコルをすべて書いて検査した。
- **MongoDB**（Davis、Hirschhorn、Schvimer、PVLDB 2020）: 2 つの試み。(1) サーバーのレプリケーションの TLA+ に対する**トレースの検査**（MBTC）は、抽象度の高い仕様では実装との橋渡しの費用が価値を超え、**中止**。(2) Realm Sync の操作変換の仕様から**テストを自動生成**（MBTCG）は成功し、分岐網羅 100% を達成した。（確認済み: 著者のブログに「失敗に終わった。費用が価値を超え、中止した」「分岐網羅 100% を達成」とある。論文の要旨は MBTC を「実用的でない」とだけ書き、100% は要旨にない。）
- **Azure Cosmos DB**（Hackett・Rowe・Kuppe、2022）: 利用者から見える振る舞いに絞った TLA+ の仕様。見つけたのは**公開文書の誤り 2 件**（修正済み。確認済み: arXiv 2210.13661 の要旨）。実装の不具合を見つけたわけではない。「390 行」「28 日間の高優先の障害の原因の説明に使った」は要旨にはなく、未確認（要旨は、依存する別の Azure サービスの過去の大きな障害に触れるのみ）。
- **Ivy・Veil** は 09 章に書いた。

所見:

- 実績の多くは**プロトコルの設計の段で、実装の前に**不具合を見つけたもの。uso800 は「操作の列と関係の構造」の言語で、**ネットワークの非同期通信を直接書く言語ではない**。分散の設計は、メッセージを関係（`Msg: src -> dst -> payload`）で持ち、`var` で状態を変えれば書ける（Alloy 6 の流儀）が、有界（スコープ 3〜4 ノード・10 ステップ前後）が前提になる。
- MongoDB の教訓は、uso800 の設計に直結する。**設計の仕様と実装を直接つなぐと費用が膨らむ**。uso800 がすでに持つ `testgen`（テスト生成）と `trace`（ログの検査）の道を、**設計の段の仕様**にも当てる（設計の仕様 → テスト生成）ほうが、まず確実。

## 5. 実績

| 事例 | 段 | 成果 | 道具 | 確認の度合い |
|---|---|---|---|---|
| AWS DynamoDB のレプリケーションなど | プロトコルの設計 | 不具合 3 件（35 ステップのものを含む） | TLA+ / TLC | 確認済み（論文の表。35 ステップは Lamport の抜粋でも） |
| AWS S3 のネットワーク・再配置 | プロトコルの設計 | 不具合 2 件＋1 件（修正案にも 1 件）＋最適化の不具合 | PlusCal / TLC | 確認済み（論文の表） |
| AWS EBS | プロトコルの設計 | 不具合 3 件 | PlusCal | 確認済み（論文の表と本文） |
| AWS S3 の強い整合性 | プロトコルの設計 | 2020 年 12 月に提供 | P | 要旨のみ |
| Mondex（Z → Alloy） | 詳細化 | 元の Z の証明の推論の誤りを指摘 | Alloy | 確認済み（著者の記述。個別の誤りは未確認） |
| MongoDB Realm Sync | プロトコル → 実装 | 分岐網羅 100% のテスト生成 | TLA+ | 確認済み（著者のブログ） |
| MongoDB サーバー | プロトコル → 実装 | トレースの検査は中止 | TLA+ | 確認済み（著者のブログ） |
| Azure Cosmos DB | 設計の仕様 | 公開文書の誤り 2 件（障害の原因の説明は未確認） | TLA+ | 要旨で確認 |
| データの移行（Wayne） | データ設計 | 過少な制約・重複の記録 | Alloy | 取得して確認 |
| AWS Zelkova | 権限の設計 | 1 日に何百万回の検査 | SMT | 確認済み（FMCAD 2018 の要旨） |

所見: 上の数字は、**不具合の件数が少ない（各 1〜3 件）が、ほかの技法では見つからないもの**という点が共通する。件数を競う指標ではなく、「設計の誤りは実装後に直すと高い」という文脈で読む。AWS の最新の不具合の総数は、今回は未確認。

## 6. uso800 への示唆

### 6.1 実験の結果（現在の文法で詳細化を書いてみた）

`/tmp/claude-0/r28-c/refine.uso`（リポジトリの外。抜粋は 7 章に載せる）。`order.uso` の注文を抽象とし、支払いを `CUnpaid → CAuthorized → CCaptured` の 2 段に分けた具象を作った。具象の状態だけを `var` に持ち、抽象の状態は写像の関数 `abs[s]`（`=>` ... `else` の入れ子）で導いた。

- **書けて、動いた**: `assert Simulation { always all o: Order | aSim[abs[o.cs], abs[o.cs']] }`（1 歩のシミュレーション。スタッターを許す）。良い設計では「反例なし」。
- **設計の誤りを見つけた**: 具象の `ship` のガードに `CUnpaid` を足す誤りを混ぜると、`Simulation` が `ship[o=O0]`（`CUnpaid → CShipped`。抽象では `AUnpaid → AShipped` で `aStep` に無い）という 1 歩の反例を返した。
- **活性（スタッター）**: `Authorized` の注文が、公平性なしでは `Paid` に留まり続ける反例（state 1 に戻り続ける）が出る。`auth`・`capture`・`ship` を `fair action` にすると、`always (abs[o.cs] = APaid implies eventually abs[o.cs] != APaid)` が通った。**具象に追加した操作（`capture` など）が抽象のスタッターになり、進みは公平性に頼る**ことが、そのまま表に出る。
- **書けなかった・不便だった所**（新しい構文の根拠）:
  1. 抽象の遷移の関係を `action` から使い回せない。`action` の本体から別の `action` の発生は呼べない（E0430）。`pred aStep[x, y]` を**二重に書く**ことになり、抽象の仕様（`order.uso`）が変わってもついてこない。
  2. `Simulation` を `unbounded steps` にすると E0390（`'` を含むため）。1 歩のシミュレーションは**状態の対の性質**で、`check inductive` が現在の状態の式だけを前提にする（E0420）ので、無界にする道がない。Event-B は、同じことを 1 事象 1 責務の「帰納の 1 歩」として証明する。
  3. `open order` で抽象の仕様を取り込んでも、`action` や `init` が**そのまま仕様に加わる**（grammar.md の 15.2）ので、抽象と具象が同じ遷移系に混ざる。抽象を**別の系**として持つ道がない。
  4. 反例が「具象の `ship` が、抽象の遷移に写らない」とは出ず、`always` の中の式が破れた、と出る。責務（GRD・SIM・INV）ごとの出し分けがない。
- **試さなかったこと**: 後ろ向きのシミュレーション（予言変数）、抽象と具象を同居させる合成の操作（2.3 の 1）の実験（`two.uso` で E0430 を確認しただけ）、`test --against` を詳細化の道具に使う試み。

### 6.2 候補ごとの整理

#### A. `refines` の検査（詳細化の組を書く構文）

- **何の話か**: 抽象の `.uso`・具象の `.uso`・写像を書き、「具象が抽象を詳細化するか」を有界で検査する新しいコマンド。例えば次のような形（**構文は例示。[案]**）。

  ```uso
  refines "order.uso" {                // 抽象
    map status = abs[o.cs]             // 写像（具象の式 → 抽象の var）
    stutter: capture, void             // 抽象にとってスタッターな具象の操作
    action auth  simulates pay         // 具象の操作 → 抽象の操作（引数の対応つき）
    action ship  simulates ship
  }
  check refinement for 2 Order, 8 steps
  ```

  責務を Event-B 流に分けて出す。**GRD**（具象が有効なら抽象のガードが成り立つ）、**SIM**（更新が写像のもとで一致）、**INV**（糊の不変条件の保存）、**活性**（公平性つきで、抽象の `eventually` が保たれるか）。
- **よい点**: (1) 6.1 の不便な所の 1〜4 をすべて解く。抽象の `action` を二度書かず、別の系として持てる。(2) 反例が責務の名前で返る。(3) 1 歩の責務は**状態の対の帰納**として、`check inductive` の延長で**無界にできる見込み**がある（Event-B の GRD・SIM・INV と同じ形。要設計）。(4) 要件の表（`REQ-ID`）に「設計の詳細化」を足す先が決まる。(5) 実績（Mondex の Z の誤り、TLA+ の標準）が厚い。
- **気になる点**: (1) 写像を**関数**に限るか、**関係**まで許すか（後ろ向きのシミュレーションと予言変数は難しい）。関数だけなら実装が小さい。(2) 操作の引数の対応（`pay[o]` ↔ `auth[o]`）の書き方。1 対多（具象の 1 歩が抽象の 0 歩・1 歩・複数歩に写る）をどこまで許すか。(3) 抽象を**別の系**として持つのは、エンジンの変更が大きい（今は 1 つのファイル＝1 つの遷移系）。ただし、翻訳側では「具象の系の上の 1 歩の式」に落とせるので、**同じ宇宙の中に抽象の状態を導出する形**で足りる見込み。(4) 有界検査の範囲外では、設計が抽象を詳細化していても、スコープが小さいと見逃す（Mondex も有界）。
- **おすすめ**: **高**。まず新構文なしで、手引き（`docs/guide/`）に「導出型の詳細化」の書き方と、公平性の使い方を書く（小）。そのうえで `refines` を実装する（中〜大）。順は、(1) 関数の写像と 1 歩の責務の有界検査、(2) 責務ごとの反例、(3) 帰納による無界、(4) 後ろ向き。

#### B. 設計の規則の道具立て（アーキテクチャの検査）

- **何の話か**: コード・依存グラフ・IAM・コンポーネント図から**関係のインスタンス**（`inst`・JSON）を作り、設計の規則（層の違反・循環依存・機密の流れ・許容度の比較）を `check` で検査する。入力の変換器（Cargo・npm・Go の依存、AWS のポリシーなど）は外に置き、uso800 は**インスタンスの読み込みと規則の評価**だけを受け持つ。
- **よい点**: (1) 規則は関係論理で短く書ける（3.4）。(2) 実データを固定して評価するなら SAT が要らず、速い（評価器のみ）。(3) `inst`（Round 26）と `test --against`（性質の差の確認）が使える。(4) Claude Code のプラグインで「依存グラフを取り出して規則を `check`」の流れを作れる。
- **気になる点**: (1) 入力の形式の標準がない（SysML v2・AADL・C4 のどれを取るか）。(2) 実データの規則は、uso800 でなく ArchUnit などの専用の道具のほうが適する場合が多い。uso800 の価値は、**規則が互いに矛盾しないか・空でないか**（規則の側の嘘）と、**設計の案のスコープ内の反例探し**にある。(3) 3.4 の規則は今のままでも書ける。足すのは「JSON のインスタンスを読む」入口くらい。
- **おすすめ**: **中**。まず `examples/` に「層と依存の規則」の見本と手引きを足す（小）。インスタンスの JSON を読む `inst` の入口（例えば `uso800 check spec.uso --inst data.json`）は、需要を確かめてから。

#### C. 設計 ↔ 要件 ↔ 実装の追跡

- **何の話か**: 要件の表（`X.requirements.md`）に**設計の列**を足し、`REQ-ID` から「設計の仕様（`.uso`）の宣言」「詳細化の組」「実装のテスト（`testgen`・`trace`）」をたどる。`uso800 req check` が設計の列も調べる。
- **よい点**: 12 章の道筋に**設計の段が入る**。小さくて既存の仕組み（要件の表・`req check`・`diff`・`hook`）に乗る。変更の管理（`uso800 diff`）が、詳細化の組の変更も拾える。
- **気になる点**: 設計が 1 つのファイルで足りる小さな仕様では、列が増えるだけ。**A がないと、列に書く中身がない**。
- **おすすめ**: **高（A と同時）**。A の後に足す。単独では小さすぎる。

#### D. プロトコルの設計の見本とテスト生成の延長

- **何の話か**: 分散のプロトコル（リーダー選出・2 相コミット）を `examples/` に足し、`testgen`・`trace` で実装と突き合わせる流れを見本にする。AWS・MongoDB の実績に倣う。
- **よい点**: 既存の機能だけで済む。MongoDB の教訓（トレースの検査は中止、テスト生成は成功）に沿う。
- **気になる点**: uso800 は非同期通信・故障の注入を直接は持たない。メッセージを関係で持つ書き方の慣習が要る。TLA+・P ほどの実績はない。
- **おすすめ**: **中**。見本と手引きだけ。言語の拡張はしない。

#### E. UML・OCL・OpenAPI・スキーマの入口

- **何の話か**: クラス図（UML・Mermaid）・OpenAPI・SQL のスキーマから `.uso` の雛形を作る。
- **よい点**: 設計の入口が広がる。
- **気になる点**: 入力ごとに変換器と保守が要る。OCL の翻訳は重い（4.1）。OpenAPI は状態の契約を持たない（4.3）。需要が不明。
- **おすすめ**: **低**。見送り。スキーマの移行（4.2 の Wayne の型）は手引きの例として足す程度。

#### F. 外部の設計の道具との橋

- **何の話か**: Event-B（Rodin）・TLA+・P との間で、仕様を書き出す・読み込む。
- **よい点**: 既存の資産が使える。
- **気になる点**: 09・15 章でも「外部の検査器は足さない」と結論した。uso800 の方針（純 Rust・単体）と合わない。
- **おすすめ**: **低**。足さない。

### 6.3 おすすめの順

1. 手引きの追加（導出型の詳細化・層と依存の規則・スキーマの移行の見本）。コードの変更なし。小。
2. **A: `refines` の検査**（まず関数の写像・1 歩の責務・有界）。中。
3. **C: 要件の表に設計の列**（A と同時）。小。
4. B の `inst` の JSON の入口（需要を見てから）。D は見本だけ。E・F は見送り。

### 6.4 確認したいこと

- `refines` の構文の形（独立のブロックか、`check` の拡張か）と、写像を関数に限ってよいか。
- 無界の検査（帰納の 1 歩）を最初から目標にするか、有界から始めるか。
- 設計の段で、利用者に求める入力を「uso800 の仕様」までとするか、「依存グラフなどの外のデータ」まで広げるか。

## 7. 付録: 実験の抜粋（`/tmp/claude-0/r28-c/refine.uso`）

```uso
enum AStatus { AUnpaid, APaid, AShipped, ACancelled }
enum CStatus { CUnpaid, CAuthorized, CCaptured, CShipped, CCancelled, CVoided }
sig Order { var cs: one CStatus }

fun abs[s: CStatus]: AStatus {
  (s = CUnpaid => AUnpaid else
   s in CAuthorized + CCaptured => APaid else
   s = CShipped => AShipped else ACancelled)
}
pred aStep[x: AStatus, y: AStatus] {
  (x = AUnpaid and y = APaid) or (x = APaid and y = AShipped) or
  (x in AUnpaid + APaid and y = ACancelled)
}
pred aSim[x: AStatus, y: AStatus] { x = y or aStep[x, y] }   // スタッターを許す

action auth[o: Order]    { o.cs = CUnpaid     o.cs' = CAuthorized }
action capture[o: Order] { o.cs = CAuthorized o.cs' = CCaptured }
action ship[o: Order]    { o.cs = CCaptured   o.cs' = CShipped }
action void[o: Order]    { o.cs = CAuthorized o.cs' = CVoided }
action cancel[o: Order]  { o.cs = CUnpaid     o.cs' = CCancelled }

assert Simulation { always all o: Order | aSim[abs[o.cs], abs[o.cs']] }
check Simulation for 2 Order, 8 steps          // 反例なし
// ship のガードを o.cs in CCaptured + CUnpaid にすると、1 歩の反例（CUnpaid → CShipped）
// check ... for 2 Order, unbounded steps       // E0390（未対応）
```

結果（`target/debug/uso800 check … --plain`）: 良い設計は「反例なし（Order 2, 8 steps）」、誤りを混ぜた版は 1 歩の反例、公平性なしの活性は「state 1 に戻り続ける」反例、`fair action` を付けると反例なし。

## 出典

- Rodin Handbook（詳細化）: https://stups.hhu-hosting.de/handbook/rodin/current/html/tut_refinement.html
- Event-B の詳細化の計算の Python 実装（pyeb、arXiv 2505.13454、要旨のみ）: https://arxiv.org/pdf/2505.13454
- Hillel Wayne, Specification Refinement（2021-07-13）: https://www.hillelwayne.com/post/refinement/
- TLA+ Trifecta（TLC・Apalache・TLAPS。arXiv 2211.07216）: https://arxiv.org/pdf/2211.07216
- Cornell CS6480 の講義資料（TLA+ の詳細化。要旨のみ）: https://www.cs.cornell.edu/courses/cs6480/2020sp/schedule/slides/Lecture4.pdf
- Mondex と Alloy（Ramananandro, FAC 2008）: https://www.normalesup.org/~ramanana/research/mondex ・ https://link.springer.com/doi/10.1007/s00165-007-0058-z
- Z のデータ詳細化の検査器（arXiv 1106.4092、要旨のみ）: https://arxiv.org/pdf/1106.4092
- Kim と Garlan, Analyzing Architectural Styles（JSS 2010）: https://kilthub.cmu.edu/articles/journal_contribution/Analyzing_Architectural_Styles/6603509 ・ https://dblp.org/rec/journals/jss/KimG10
- SysML v2 の形式検証（要旨のみ）: https://es-static.fbk.eu/tools/saws2/papers/MODEVVA2024/pdf/MODEVVA2024.pdf
- NIST の SysML と Alloy（要旨のみ）: https://www.nist.gov/node/1887936
- Galois の AADL ライブラリ（SysML v2。要旨のみ）: https://www.galois.com/articles/galois-releases-aadl-library-for-sysmlv2
- Backes ら, Semantic-based Automated Reasoning for AWS Access Policies using SMT（FMCAD 2018）: https://cs.utexas.edu/~hunt/FMCAD/FMCAD18/papers/paper3.pdf
- AWS Security Blog, Zelkova: https://aws.amazon.com/blogs/security/protect-sensitive-data-in-the-cloud-with-automated-reasoning-zelkova
- UML・OCL → Alloy（要旨のみ）: https://core.ac.uk/download/55624963.pdf ・ https://arxiv.org/pdf/2403.02652 ・ https://agra.informatik.uni-bremen.de/doc/konf/2010-date-satuml.pdf
- Hillel Wayne, Formally modeling migrations（2019-10-09）: https://www.hillelwayne.com/post/formally-modeling-migrations/
- Mediator（スキーマの移行の同値検査。要旨のみ）: https://arxiv.org/pdf/1710.07660
- 状態を持つ REST の形式検証（Event-B・時相論理・IcePick。要旨のみ）: https://research.ucc.ie/en/publications/formal-verification-of-stateful-services-with-rest-apis-using-eve/ ・ https://conf.researchr.org/details/icst-2026/icst-2026-research/43/Systematic-API-Testing-Through-Model-Checking-and-Executable-Contracts ・ https://hardmax71.github.io/spec_to_rest/spec-language/
- Newcombe ら, How Amazon Web Services Uses Formal Methods（CACM 2015。検索結果の要約）: https://cacm.acm.org/magazines/2015/4/184701-how-amazon-web-services-uses-formal-methods/fulltext ・ https://6826.csail.mit.edu/2019/papers/formal-methods-amazon.pdf
- Brooker と Desai, Systems Correctness Practices at Amazon Web Services（CACM 2025）: https://cacm.acm.org/practice/systems-correctness-practices-at-amazon-web-services
- P 言語と事例: https://p-org.github.io/P/casestudies
- Davis ら, eXtreme Modelling in Practice（PVLDB 2020）: https://arxiv.org/abs/2006.00915 ・ https://emptysqua.re/blog/extreme-modelling-in-practice/
- Hackett ら, Understanding Inconsistency in Azure Cosmos DB with TLA+（要旨のみ）: https://arxiv.org/abs/2210.13661
- 層の違反の測り方（要旨のみ）: https://arxiv.org/pdf/2106.03079

## 確かめ直し（Round 28 第 2 段）

確かめた日: 2026-12-01。別の担当が、書いた人の結論に頼らず、一次資料と実験を取り直した。

**実験の再現**: `target/debug/uso800 check <file> --all` で `/tmp/claude-0/r28-c/` の 8 ファイルを再実行した。6.1 の結果はすべて再現した。`refine.uso` は Simulation 反例なし・NoInfiniteStutter に反例（公平性なし）、`bug1.uso`（ship のガードの誤り）は `ship[o=O0]`（CUnpaid → CShipped）の 1 歩の反例、`fair.uso` は 4 つとも反例なし、`unb.uso`・`ind.uso` は E0390、`two.uso` は E0430（`action cauth[a: A] { apay[a] }`）。`check inductive` に `'` を含む表明を渡すと E0420（別に確認）。`open` は仕様のファイルからの相対パスの `.uso` を取り込め、モジュールの `init`・`invariant`・`action` はそのまま仕様に加わる（grammar.md の 15.1・15.2）ので、6.1 の書けなかった所の 3 も正しい。

**直した所**:

| 何を | 資料 | どう直したか |
|---|---|---|
| AWS の表（DynamoDB 939 行 3 件・S3 804 行 2 件・EBS 102 行 3 件・35 ステップ） | Newcombe ら（CACM 2015）の PDF の表と本文 | 「検索結果の要約」から「確認済み」へ。S3 の再配置（645 行 PlusCal・1 件＋修正案に 1 件）の行数を足した |
| MongoDB の「中止」「分岐網羅 100%」 | 著者のブログ（emptysqua.re）。論文の要旨 | ブログで確認済み。論文の要旨は「実用的でない」とだけ書き、100% は要旨にない旨を注記 |
| Cosmos DB の「390 行」「28 日間の障害の説明」 | arXiv 2210.13661 の要旨 | 要旨にないので未確認に落とした。「公開文書の誤り 2 件」は確認済み |
| Zelkova の SMT・PSPACE 完全・数百万回 | Backes ら（FMCAD 2018）の PDF の要旨 | 確認済みに変えた（1 日に「何百万回」） |
| Mondex の Z の証明の誤り | 著者のページ・出版社の要旨 | 「証明の推論の誤り」は確認済み。Abort/AbIgnore の個別の指摘は本文未読のため未確認に落とした |
| Wayne の詳細化の記事の限界 | Hillel Wayne, Specification Refinement | `\EE` を TLC が扱えないこと・写像が全変数に要ること・大きさの問題は確認済み。「設計の誤りか写像の誤りかを人が見分ける」は記事に見当たらず、所見に落とした |
| Wayne の移行の記事 | Hillel Wayne, Formally modeling migrations | 反例は 2 件でなく 3 件（妥当性の不一致を足した）。弱い 2 性質の名前を足した。「両方とも通った」は未確認に落とした |
| pyeb | arXiv 2505.13454 | 確認済み（Z3 で証明責務を検査。題材は逐次のアルゴリズム）。 |
| Rodin | Rodin Handbook | GRD・SIM・INV の 3 つのラベルは確認済み。VAR・デッドロックは再取得でも無く、未確認のまま |
| Brooker と Desai（CACM 2025）の P・PObserve・S3 | CACM のページは 403 で取得できず、検索で題名と掲載日だけ | 本文は未確認と明記した（要旨のみのまま） |

**確かめられなかったまま**: Kim と Garlan（dblp は取得できず）、SysML v2・NIST・Galois の記述、Cornell の講義資料、spec_to_rest の自己記述、IcePick（ICST 2026 の発表ページで IcePick・TLA+・TLC・Glacier は確認。結果の数字は無い）。

**結論への影響**: なし。1 章の要点と 6.3 のおすすめの順（手引き → A → C → B → D）は変えない。MongoDB の教訓（トレースの検査は中止・テスト生成は成功）と AWS の件数は一次資料で支えられた。`refines` が 6.1 の不便な 4 点を解くという A の根拠は、再実験でも変わらない。
