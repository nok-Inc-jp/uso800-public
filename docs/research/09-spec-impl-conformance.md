# 09. 有界検査と定理証明・実装との突き合わせの先行事例（設計 Round 12）

調査日: 2026-11-23。Web 検索と、arXiv・公式ページの取得で確認した。「確認済み」は取得したページの記述、「所見」は調査者の推論や一般知識（要裏取り）。本文を開けず、検索結果の要約や要旨だけで確認したものは「要旨のみ」と書く。確認できなかったことは「未確認」と書く。

## 1. 要点（結論）

- 「有界で反例を探し、見つからなければ証明に進む」は、Isabelle の Nitpick / Quickcheck、Lean の Plausible、TLA+ の TLC → Apalache → TLAPS で、すでに定着した流れ。反例探しは安価な前段、証明は高価な後段という分担になっている。
- uso800 に最も近い先例は Nitpick（Kodkod を使い、仮説 P の否定 ¬P の有限モデルを探す）。uso800 の関係論理 → SAT の部分は、Lean の中で「証明前の反例探し」として使える形に近い。
- 仕様と実装のずれを実際に見つけている実績は、(a) AWS Cedar の Lean モデルと Rust 実装の差分ランダムテスト（バグ 25 件のうち 21 件はテストで発見）、(b) TLA+ のトレース検証（Cirstea ら 2024: 調べた全例でずれを発見。CCF: 6 件）。どちらも「証明」ではなく「テストと突き合わせ」でずれを見つけている。
- 有界から無界へ進むときの壁は、帰納的不変条件を見つけること。検査器は与えられた候補が帰納的かどうかは調べられるが、候補を作るのは人間（Apalache の文書）。Ivy は「帰納性の反例（CTI）」を人に見せて不変条件を育てる方式。
- LLM に証明や仕様を書かせると、検証は通るが中身が空（弱い・自明な仕様）という問題が出る。対策は、仕様自体の検査（反例が出るか、空でないか）と、`sorry`・`assume` の機械的検出。有界検査器は「仕様が空でないか」を調べる道具としても使える。
- Alloy → 定理証明器の変換は先行例がある（Coq, PVS, Athena, KeY, fork algebra → Prover9）。Lean 4 への変換は今回の検索では見つからなかった（未確認）。

## 2. 有界の反例探しと定理証明の組み合わせ

### 2.1 比較表

| 系 | 有界側 | 証明側 | つなぎ方 | 備考 |
|---|---|---|---|---|
| Isabelle | Nitpick（Kodkod → SAT）、Quickcheck、Refute | Sledgehammer（ATP/SMT）、手動証明 | 証明中の任意の場所で `nitpick` を呼ぶ | 反例は人が読む。証明の再利用はない |
| Lean 4 | Plausible（ランダム）、`decide`、`bv_decide`（SAT） | Lean カーネル | `plausible` を定理の前に当てる | `bv_decide` は SAT の UNSAT を LRAT 証明で検査 |
| TLA+ | TLC（明示）、Apalache（SMT の記号的） | TLAPS | TLC → Apalache の帰納性検査 → TLAPS | 不変条件の発見が人手 |
| Ivy | 帰納性の反例（CTI）を提示 | 決定可能な断片で自動 | 人が CTI を見て一般化 | 分散プロトコル向け |
| Veil（Lean 4） | SMT の BMC、`#model_check`、`#temporal_check` | Lean 上で対話証明 | 同じ記述から検査と証明 | 活性の証明は一部（後述） |
| Alloy → 証明器 | Alloy Analyzer | Dynamite(PVS)、Prioni(Athena)、Kelloy(KeY)、Coq | 変換して証明、または証明中に Alloy を呼ぶ | 実用度はまちまち |
| Rust 実装側 | Kani（CBMC の有界検査） | Aeneas(Lean)、Verus、Creusot | 契約でつなぐ | 3 章で扱う |

### 2.2 Isabelle: Nitpick・Quickcheck・Sledgehammer

確認済み:

- Nitpick は Blanchette と Nipkow による Isabelle/HOL の反例生成器。Kodkod（関係論理のモデル探索器）を使い、予想 P の否定 ¬P の有限モデルを探す。翻訳は原子型の濃度に依存し、部分関数は三値論理を二値の Kodkod 論理に符号化して扱う。証明の途中でも `nitpick` を呼べる。（ITP 2010、LPAR 2010 系の資料）
- Nitpick の前身は Weber の Refute。
- ITP 2010 の評価によると、Nitpick は Quickcheck や Refute より多くの式を反証できる。理由は、式の形に構文上の制限をかけないため。TPTP ベンチマークとつないだ評価では、高階証明器 TPS と LEO-II の不具合を 3 件見つけた。
- Quickcheck は Isabelle のコード生成を使うので、実行可能な仕様にしか使えない。入力中にバックグラウンドで反例を探す。
- 「自動証明と自動反証」（FroCoS 2011）で、Sledgehammer（証明側）と Nitpick / Quickcheck（反証側）を並べて使う枠組みが整理されている。

所見・未確認:

- Nitpick が実際の証明作業でどれだけ手戻りを減らしたかの定量報告は、今回は見つからなかった（未確認）。
- 「Nitpick が出す反例は、有限モデルの抽象化なので、偽の反例が出ることがある」点は文書に注意書きがあると記憶しているが、今回は未確認。uso800 の設計では、反例を Lean 側で再実行して確かめる工程を入れるとよい（5 章）。

### 2.3 Lean 4: Plausible と SAT 連携

確認済み:

- Plausible は Lean 4 のプロパティテストの枠組みで、タクティクとして定理に当てると、乱数入力で反例を探し、縮小（shrinking）した反例を出す。Zulip では「証明や反証の前にテストするとよい」という議論がある。
- Plausible は存在量化（∃）を直接は検査できない。2026 年の論文（Certified Program Synthesis with a Multi-Modal Verifier、要旨のみ）は、不等式の境界で探索を絞る工夫を足している。
- `bv_decide` は、ビットベクトルと Bool の目標をビットブラストして CaDiCaL にかけ、UNSAT なら LRAT 証明を得て、Lean 内の検査器で確かめる。SAT なら反例を出して止まる。反射による証明で、コンパイル結果を公理として加えるため、Lean のコンパイラが信頼の基礎に入る。`bv_check "file.lrat"` で、ソルバーなしで証明ファイルだけを検査できる。LeanSAT のパッケージ自体は「非推奨」と表示されている（`bv_decide` 本体は Lean 本体側にある）。
- Specimen（Lean 4）は、帰納的関係の生成器と検査器を自動で作る開発時のテスト用ライブラリ。

所見:

- 「SAT ソルバーの UNSAT を LRAT 証明で Lean が検査する」構造は、uso800 の「有界の範囲で反例なし」を Lean の中の定理にする道筋になりうる（5 章の構成 C）。ただし、uso800 の CNF 変換が正しいことの証明が別に要る。
- uso800 の標準ソルバー BatSat が LRAT/DRAT 証明を出せるかは未確認。CaDiCaL は出せる（`bv_decide` が使っている）。

### 2.4 Alloy と定理証明器

確認済み（要旨・検索結果のみ。本文は未読）:

| ツール | 対象の証明器 | 特徴 |
|---|---|---|
| Dynamite（Frias, Lopez Pombo, Moscato ら。TACAS 2007、TOSEM 2014 版あり） | PVS（高階論理） | Alloy の完全な計算体系を PVS に埋め込む。証明中の仮説を Alloy Analyzer で自動に解析できる |
| Prioni | Athena | Alloy を一階論理に変換。有限領域しか扱えない |
| Kelloy / Alloy2KeY | KeY | Alloy を KeY の一階論理（KFOL）に変換。有限・無限どちらの領域も扱える |
| fork algebra → Prover9（HASLab, 2012） | Prover9 | 関係論理を fork algebra に写し、無界で検証 |
| Alloy to Coq（Souaf と Loulergue、ICFEM 2019） | Coq | 最初の一歩の試作。完成度は未確認 |
| Portus | SMT（多ソート一階論理） | 有界ではなく SMT で解く変換 |

- Alloy → Lean 4 / Isabelle の変換は、今回の検索では見つからなかった（未確認）。見つからないことが、存在しないことの証拠にはならない。
- 共通の設計上の論点: (1) 関係を集合の集合として持つか、型付きの関係型として持つか、(2) 有限スコープの仮定を証明側でどう外すか、(3) 推移閉包・集合の濃度（`#`）などの扱い。Kelloy の文献は、`Relation` と `Tuple` を型として導入して演算子を定義する方式を取っている。

### 2.5 TLA+ / Apalache / TLAPS / Quint / Ivy / Veil

確認済み:

- TLA+ の「TLC・Apalache・TLAPS の三つ組」の論文（arXiv 2211.07216）の使い分け: 小さい例で TLC により誤りを探し、帰納的不変条件の検査は Apalache（1 遷移だけ見ればよいので得意）、確信がほしい箇所は TLAPS で証明する。
- Apalache は帰納的不変条件を自動では見つけない（人の工夫が要る）。主な難しさは候補の検査ではなく、候補の発見にある（2025 年の LLM による不変条件合成のプレプリントの記述。要旨のみ）。
- 2025 年 10 月の TLA+ メーリングリストに、TLC → TLAPS で「証明済み」とされた不変条件が Apalache の帰納性検査で反例になった例の議論がある。どちらのツールの不具合かは結論が出ていない（取得できた範囲）。有界側と証明側を両方走らせること自体に、取り違え検出の価値があることを示す。
- Ivy（Padon, McMillan, Panda, Sagiv, Shoham、PLDI 2016）は、検証に失敗したとき、帰納性の反例（CTI）を人に見せ、人が一般化して不変条件を育てる。CTI の原因は、システムの誤り、性質の誤り、不変条件が弱すぎる／強すぎる、のどれか（著者のスライド）。決定可能な断片に制限して、検証条件を機械で解けるようにしている。
- Veil（Pîrlea, Gladshtein, Kinsbruner, Zhao, Sergey、CAV 2025）は Lean 4 に埋め込んだ遷移系の検証器。同じ記述から、SMT による有界検査、`#model_check`（明示状態）、`#temporal_check`（時相）、対話的な Lean 証明まで行える。反例は `sat trace` 等で示し、VS Code 拡張で見られる。活性は「`prove_temporal_by` で一部証明できる」と README にあるが、2026 年 3 月の体系化論文（要旨のみ）は「Veil は活性をネイティブには未対応」と書いており、記述が食い違う。成熟度は未確認。
- Quint は TLA+ 系の新しい記述言語で、Apalache で検査し、シミュレータ（乱数）でも動かせる。公式文書は、トレース検証を「モデルベーステスト（MBT）の逆」と位置づけている。

### 2.6 「有界で反例なし」から無界の証明へ移るときの難しさ

確認済みの事実と所見を分けて書く。

| 難しさ | 内容 | 出典・区分 |
|---|---|---|
| 帰納的不変条件の発見 | 性質そのものは普通は帰納的でない。補助の不変条件を足す必要があり、それを見つけるのが最大の手間 | Apalache 文書・Ivy（確認済み） |
| 帰納性の反例（CTI）の読み解き | CTI が誤りか、不変条件の不足かの区別は人が判断する | Ivy のスライド（確認済み） |
| 有界の結果は証明に直接ならない | 「スコープ n で反例なし」は n 以下の事実で、一般の n には言えない | 一般知識（所見） |
| 小スコープ仮説への依存 | 小さいスコープで多くの誤りは見つかるという経験則に頼る。Alloy の設計思想そのもの | 一般知識（所見） |
| 有界検査器の健全性 | ソルバーや変換の誤りで「反例なし」が偽になりうる。Lean は LRAT で UNSAT 側を検査できるが、変換側は別に要る | `bv_decide` の仕組みからの推論（所見） |
| 二つのツールの意味のずれ | 検査器と証明器で仕様の意味が少しずれると、片方では通り片方では落ちる | 上記 TLA+ メーリングリストの例（確認済み、原因は未確定） |

### 出典（2 章）

- Nitpick ページ: https://www21.in.tum.de/~blanchet/nitpick.html
- Blanchette, Nipkow, ITP 2010: https://www21.in.tum.de/~nipkow/pubs/itp10.pdf
- Blanchette, Bulwahn, Nipkow, FroCoS 2011: https://isabelle.in.tum.de/~nipkow/pubs/frocos11.html
- Lean `bv_decide`: https://lean-lang.org/doc/api/Lean/Elab/Tactic/BVDecide.html
- LeanSAT（Reservoir）: https://reservoir.lean-lang.org/@leanprover/LeanSAT
- Plausible（Reservoir）: https://reservoir.lean-lang.org/@leanprover-community/plausible
- Specimen: https://reservoir.lean-lang.org/@strata-org/specimen
- Dynamite（TOSEM 2014）: https://dynamiteprovingsystem.github.io/img/DynDocuments/dps-tosem2014.pdf
- Alloy to Coq（ICFEM 2019）: https://hal.archives-ouvertes.fr/hal-02317118/file/ICFEM_2019__Alloy_to_Coq.pdf
- Alloy → fork algebra: https://ar5iv.arxiv.org/html/1209.5773
- Alloy → KeY（dual engine）: https://arxiv.org/pdf/1408.0707
- TLA+ Trifecta: https://arxiv.org/pdf/2211.07216
- TLA+ ML スレッド（Apalache と TLAPS の不一致）: https://groups.google.com/g/tlaplus/c/ALxWyiYS6Fo
- Ivy（PLDI 2016）: https://pldi16.sigplan.org/details/pldi-2016-papers/47/Ivy-Safety-Verification-by-Interactive-Generalization
- Veil: https://github.com/verse-lab/veil 、CAV 2025: https://ilyasergey.net/assets/pdf/papers/veil-cav25.pdf
- Veil の活性に関する記述（体系化論文、要旨のみ）: https://arxiv.org/pdf/2608.21935

## 3. 仕様と実装のずれの見つけ方

### 3.1 手法の比較表

| 手法 | 何を突き合わせるか | 向き | 強み | 弱み |
|---|---|---|---|---|
| 差分ランダムテスト（DRT） | 仕様（実行可能モデル）と実装に同じ入力 | 入力 → 出力が決まる関数的な部分 | 自動・高速・不具合の実績が豊富 | 生成器の範囲外は見つからない |
| モデルベーステスト（MBT） | 仕様から作ったトレースを実装で再生 | 状態機械・プロトコル | 仕様側の探索を検査器に任せられる | 見る経路は一部だけ。状態の対応づけが要る |
| トレース検証 | 実装の実行ログが仕様で許されるか | 並行・分散。ログがある | 実際の実行を使える | 計装が要る。非決定の値が記録されないと難しい |
| 詳細化（refinement）の証明 | 抽象化関数で実装の状態を仕様の状態に写す | 少数の重要部品 | 全実行について保証できる | 非常に高コスト |
| Rust → 証明器 | 実装コードそのものを証明器に変換 | 純粋に近い安全な Rust | 実装に直接の保証 | 対応範囲・ツールの成熟度に差 |
| 有界モデル検査（Kani） | 実装コードを有界で検査 | 小さい関数 | 証明より導入が軽い | 有界。契約を超える性質は書きにくい |

### 3.2 差分テスト: AWS Cedar（verification-guided development）

確認済み（arXiv 2407.01688、2024）:

- 流れ: (1) 実行可能な形式モデルを Lean で書き、性質を機械的に証明する。(2) 本番コード（Rust）を書き、差分ランダムテスト（DRT）でモデルと一致を確かめる。(3) モデルが覆わない部分は PBT で性質を確かめる。
- 不具合の数: 合計 25 件。証明の作業中に見つけたのが検証器（validator）の 4 件（非停止のバグを含む）、DRT と PBT で見つけたのが 21 件。
- 見つかった不具合の例: 文字列の大きさをバイト・コードポイント・書記素のどれで数えるか、モデルと Rust が食い違った。IPv4 アドレスに Rust は 8 進数を許したがモデルは許さなかった。モデルが IPv6 の `::` を誤って拒否した。パーサが raw 文字列のエスケープを戻さなかった。フォーマッタがレコードのコメントを落とした。検証器が一部の名前空間のエンティティ型を無視した。
- 規模（論文の表 1）: Lean のモデル 1,673 行、Lean の証明 5,714 行（検証器の証明が 4,686 行）、Rust 本体 15,693 行。パーサは Lean にモデル化していない。証明とモデルの比は約 13 対 1。
- DRT の作り方: cargo-fuzz（libFuzzer、カバレッジ誘導）。型を意識した生成器（スキーマ → エンティティ → ポリシー・リクエスト）と、型の合わない条件を出す生成器、式に集中した生成器を併用。AST から作るため、構文的に正しい入力しか出せない（文法ベースの変異は今後の課題と著者が記述）。
- 見逃した不具合: 非停止のバグは、引き金になる入力がまれすぎてテストでは見つからず、証明で見つかった。不正なポリシーに対するパーサの不具合もテストで見逃した。
- 速さ: 認可処理の中央値は Lean が 6 マイクロ秒、Rust が 10 マイクロ秒（論文の表）。AWS のブログは平均で Lean 5、Rust 7 と書いており、数値が少し違う。実行可能な Lean モデルで十分に速く回せる。
- 証明した性質（7 つ）: 禁止が許可に勝つ、既定は拒否、許可は成立した permit が必要、認可の順序非依存、スライスの健全性、検証の健全性、関数の停止性。
- 重要な限界: 証明はモデルに対して成り立つ。Rust との一致はテストで確かめるだけで、証明ではない。
- 開発工数（人月）は論文に書かれていない（未確認）。

所見: Cedar は uso800 と同じ「小さな言語の仕様を先に書く」型だが、仕様は等式的な関数（評価器）であり、関係の制約や反例探しは使っていない。uso800 の強みである「仕様自体の矛盾や反例を有界で探す」段階は、Cedar の流れの前段に足せる。

### 3.3 モデルベーステストと Quint / Apalache

確認済み:

- Quint の公式文書は、トレース検証を MBT の逆（本番・ステージングの記録がモデルで許されるかの確認）と位置づけている。
- Rust 向けに `quint-connect`（Apache-2.0、Informal Systems の著作権表示）がある。Quint の仕様からトレースを作り、Rust のコードで再生する。`QUINT_SEED` で乱数を固定でき、食い違いは差分で出る。TLA+ / Apalache 向けの `tla-connect` もある。どちらも新しい crate（0.0.x〜0.1.x）で、公式製品かどうかは未確認。
- 第三者の記事は、MBT は一部の経路しか見ないので正しさの証明にはならないと書いている。Apalache は長さ有界の全トレースで不変条件を調べるので、その点で違う。
- Informal Systems の事例（Cosmos の interchain-security の `tests/mbt` など）は、検索結果にパッケージが出ただけで、見つかった不具合の数や種類は未確認。

### 3.4 トレース検証: TLA+、CCF、P 言語

確認済み:

- Cirstea, Kuppe, Loillier, Merz（2024、SEFM 版は LNCS）: 分散プログラムの実行が TLA+ の仕様で許されるかを、TLC の制約付きモデル検査として確かめる。Java の計装ライブラリ、トレースと仕様を結ぶ TLA+ 演算子、TLC を回すスクリプトからなる。トレースは仕様の変数の更新だけを記録でき、一部の変数だけでもよい。適用した例すべてで、仕様と実装のずれを見つけた（要旨。システム名と件数は本文未確認）。
- 全体の包含（トレース ⊆ 仕様）ではなく、トレースと仕様の振る舞いの共通部分が空でないことを確かめる。記録されない非決定の値があるため、包含は強すぎるという理由（同論文の記述）。
- CCF（Howard, Kuppe, Ashton, Chamayou, Crooks。NSDI 2025）: TLA+ の仕様（17 の action、13 の変数）に、C++ 実装のトレース検証を組み合わせ、設計と実装の微妙な不具合を 6 件見つけた。CI に組み込み済み。MBT の詳細はこの検索では未確認。
- TraceLink（OOPSLA 2025、要旨のみ）は、実装のトレースから形式モデルへの対応づけの自動化を試みる。OmniLink（2026、要旨のみ）は、並行システムで単一のログでは足りない問題を、線形化可能性の検査で扱う。WiredTiger に適用。
- P 言語の PObserve（公式文書）: 実装のサービスログを P の仕様（全体不変条件）に照らして検査する。ログ解析器が行をイベントに変換する。追加の計装は不要で、設計・テスト・本番のどこでも使えるとされる。AWS での利用実績は公式文書の範囲では未確認。
- Alloy で実装のトレースを確かめる道具: Alloy 6 向けの専用ツールは見つからなかった（未確認）。古い例として、Alloy のモデルから実行時監視を作る Ormolu（MIT の修士論文、2011）がある（DB のクエリに変換）。一般的なトレース検査（Model based trace checking、2011 年ごろの論文）は、既存のモデル検査器やアニメータにログを流す方式を提案している。

所見: uso800 は有界のラッソで状態列を扱うので、有限の実行ログは「状態を全部固定した制約」として与えれば、SAT で「許されるか」を確かめられる。固定すると自由変数がなくなるため、非決定の値が欠けた部分記録は「未知の部分だけを自由にする」と表せる。実装は有限プレフィックスなので、ラッソの末尾（ループ戻り）と区別する意味論の決め（有限トレースは過小近似）が要る。

### 3.5 詳細化（refinement）

確認済みと所見:

- 詳細化写像（Abadi と Lamport）は、実装の状態から仕様の状態への抽象化関数の、並行系への一般化。直接の写像がないときは補助変数を足して写像を作る（TLA+ の補助変数の論文）。
- 詳細化の連鎖を高水準設計から実装まで証明するのは「気が遠くなる作業」で、トレース検証はその代替の安価な不具合探しとして位置づけられている（Cirstea ら）。
- Lean・Coq・Isabelle での詳細化証明の具体例（IronFleet、Verdi など）は、今回の検索では確認できなかった（未確認）。名前は一般知識として知っているが、内容は書かない。

所見: 抽象化関数は uso800 の側から見ると「実装の状態 → uso800 の `var` の値」の写像。トレース検証では、その写像が計装コードの中身になる。

### 3.6 Rust の実装を検証器に持ってくる道具

| 道具 | 方式 | 確認できたこと | uso800 との組み合わせの余地 |
|---|---|---|---|
| Aeneas + Charon | Rust（MIR → LLBC）を純粋な関数に変換し、Lean・Coq・F*・HOL4 で証明 | ICFP 2022（Ho と Protzenko）。後続の借用検査の研究が ICFP 2024。unsafe は対象外とされる（二次資料） | Rust 実装の純粋関数を Lean に出し、uso800 の仕様から作った Lean の仕様と突き合わせる |
| Hax | Rust を F*・Coq・Lean などに変換（Cryspen） | Lean 側は 2026 年 5 月の経験報告では開発中、リポジトリは Charon/Aeneas 経由を推奨と記載。意味のずれの指摘もある（食い違い） | Aeneas と同様。成熟度は要確認 |
| Verus | Rust 内に仕様と証明を書き SMT で検証 | 線形ゴースト型の論文。会議名は今回未確認 | 実装側の契約を uso800 の仕様から生成する案 |
| Creusot | Rust を WhyML（Why3）に変換 | 安全な Rust が中心、SMT で自動、不変条件は手動のことがある | 同上 |
| Kani | MIR を CBMC に渡す有界検査。ループ契約で無界にも進める | arXiv 2607.01504（ASE 2026 industry。要旨・検索結果のみ）。Rust 標準ライブラリの検証で、変更ごとに 16,000 以上のハーネスを検査 | 有界同士で自然。uso800 の反例を Kani のハーネス（入力の具体値）に変換する案 |

- Rust → Lean の AI 証明器を使った経験報告（Klaus, Conejero, Tolmach、2026 年 5 月、arXiv 2605.30106）: Charon/Aeneas または Hax で抽出し、ArkLib と CompPoly が仕様を与え、AI 証明器（Aristotle と Aleph）が証明義務を閉じる。Plonky3 と RISC Zero に適用。Lean のカーネルが全証明を検査するので AI の出力が健全性を壊せない、と著者は述べる。ギャップとして、Lean ツールチェーンのずれ、Aeneas と Hax の抽出の限界、補題・タクティクの不足を挙げる。仕様が意味のあるものかどうかは、この要旨の範囲では扱われていない（本文未確認）。
- 所見: Lean のバージョンが道具ごとに違う問題は、uso800 + Lean の配布設計（lake の lean-toolchain の固定）に直接効く。

### 出典（3 章）

- Cedar 論文: https://arxiv.org/abs/2407.01688 、HTML: https://arxiv.org/html/2407.01688v1
- AWS Open Source Blog（Cedar と Lean）: https://aws.amazon.com/blogs/opensource/lean-into-verified-software-development
- Lean use case（Cedar）: https://lean-lang.org/use-cases/cedar/
- トレース検証（Cirstea ら 2024）: https://arxiv.org/abs/2404.16075
- CCF（NSDI 2025）: https://www.usenix.org/conference/nsdi25/presentation/howard 、https://arxiv.org/abs/2406.17455
- TraceLink（OOPSLA 2025）: https://www.cs.ubc.ca/~bestchai/papers/oopsla25-trace-link.pdf
- OmniLink: https://arxiv.org/pdf/2601.11836
- PObserve: https://p-org.github.io/P/advanced/pobserve/pobserve
- quint-connect: https://docs.rs/crate/quint-connect/latest/source/README.md 、tla-connect: https://docs.rs/crate/tla-connect/0.0.4
- Quint 文書（検索経由）: https://docsearch.algolia.com/mcp/docs/repo/quint-co/quint
- Ormolu: https://libmast.utm.my/Record/mit-1721.1%2F76996
- TLA+ の補助変数: https://arxiv.org/pdf/1703.05121
- Aeneas（ICFP 2022）: https://arxiv.org/abs/2206.07185 、https://github.com/AeneasVerif/aeneas
- Charon: https://arxiv.org/html/2410.18042v1
- Hax: https://github.com/cryspen/hax
- Rust → Lean の経験報告: https://arxiv.org/abs/2605.30106
- Kani: https://arxiv.org/abs/2607.01504
- Rust 検証ツールの概観: https://arxiv.org/pdf/2410.01981
- Verus: https://www.microsoft.com/en-us/research/publication/verus-verifying-rust-programs-using-linear-ghost-types/

## 4. AI エージェント（LLM）と形式検証

### 4.1 LLM に証明・仕様を書かせる事例

確認済み:

- AlphaProof（Hubert ら、Nature、2025-11-12）: Lean 内で強化学習。8,000 万の文を自動形式化して訓練。AlphaGeometry 2 と合わせ IMO 2024 で 28 点（銀メダル相当）。難問には推論時の強化学習を使い、数日かかる場合がある。
- DeepSeek-Prover-V2（2025）: miniF2F-test で 671B モデルが 88.9%（pass@8192。pass@32 では 82.4%）。PutnamBench は 658 問中 49 問（資料により 47 問と食い違う）。部分目標への分解を使う。
- ベンチマーク「vericoding」（2025）: Dafny 3,029 件・Verus/Rust 2,334 件の仕様。市販モデルの成功率は Lean 27%、Verus/Rust 44%、Dafny 82%（検索結果の要約。本文未確認）。
- Claude や GPT で Lean を書く具体的な報告は、今回の検索では見つからなかった（未確認）。AlphaProof 系・DeepSeek 系の数学の証明の成績は、ソフトウェア仕様の証明の成績とは別物なので、そのまま当てはめない（所見）。

### 4.2 「性質を弱めて通してしまう」問題と対策

確認済み（いずれも要旨・検索結果のみ）:

- 検証が通っても、仕様が自明（`ensures true`）や弱いだけの場合がある。Lahiri らの意図の形式化の研究は、実装に対するテストでは空の仕様を見つけにくいとし、検証器で仕様を記号的にテストする方法を提案する。人手のラベルとの一致は多くの場合で良いと報告。
- Re:Form（Dafny の強化学習、2025）: 失敗の内訳は、弱い仕様 52.2%、検証できない仕様 44.3%、自明な仕様 3.5%。自明な仕様で不正をする例は少なく、弱い・ずれた仕様が主。
- AxDafny（2026）: 仕様を固定し、証明の回避（`assume`、`{:verify false}`）を機械的に検査する。ベンチマーク作りでは空・不足の課題を除き、LLM 審査で 5.6% の仕様に意味のずれを指摘。
- 「Verified but Vacuous」（2026-11 ごろ）と VerusEval（2026）は、検証器の受理だけでは足りないという問題設定。PDF の本文は読めず、要旨も取れなかった（未確認）。

対策のまとめ（所見を含む）:

| 対策 | 内容 | uso800 が手を貸せるか |
|---|---|---|
| 仕様を固定する | LLM に触らせる範囲（仕様）と書かせる範囲（証明・実装）を分け、仕様の差分をレビュー必須にする | Lean 側の規約で対応。uso800 の `.uso` を正本にして Lean 側の仕様を生成すれば、書き換えを検出できる |
| 抜け道の検出 | `sorry`、`axiom`、`assume` 相当、`native_decide` の乱用を機械的に検出（`#print axioms`） | Lean 側の道具。uso800 は関係しない |
| 仕様が空でないことの検査 | 前提が矛盾していないか（充足可能性）、結論が自明に真でないか、`pred` が少なくとも 1 つのインスタンスを持つか | 得意分野。`run` で充足可能性を、変異（性質を少し変えて反例が出るか）で感度を確かめる |
| 仕様の変異検査 | 仕様を小さく壊して、性質が落ちる（反例が出る）ことを確認 | 有界検査が安価に使える（所見） |
| 人のレビュー | 仕様の意味を人が読む。反例の図は読みやすい | 反例 JSON と図が使える |

### 4.3 反例を LLM に返すと修正の成功率が上がるという報告

確認済み:

- Alloy の仕様修復（Hasan ら、2024、arXiv 2404.11050）: ARepair のベンチマーク 38 件での Correct@6。反例などの報告を返す設定の効果は次のとおり。ただし「自動フィードバック」は二つのエージェント（修復と指示）の構成で、一つのエージェントのときと比べているので、フィードバックだけの効果とは分けられない（論文自身が分離していない）。

| モデル | フィードバックなし | 一般的なフィードバック | 自動フィードバック（二エージェント） |
|---|---|---|---|
| GPT-3.5-Turbo | 10.5% | 15.8% | 47.4% |
| GPT-4-32k | 39.5% | 42.1% | 57.9% |
| GPT-4-Turbo | 44.7% | 50.0% | 73.4% |
| GPT-4o | 63.2% | 71.1% | 73.4% |

  最高は GPT-4-Turbo と GPT-4o の 28/38（約 73%）。従来手法の最良 BeAFix は 24/38（63.2%）。Alloy4Fun の表は百分率と件数が合わず、概数として扱うべき。
- Verus の証明修復: ExVerus（ICML 2026）は、具体的な失敗例（反例）を生成して修復を導く。従来法より多くのプログラムを証明できる、と要旨にある（数値は本文を読めず未確認）。TopoVerus（NeurIPS 2026 のポスター、arXiv 2611.13627）は、471 問の 7 ベンチマークで Safe-Pass@1 が 61.6%、Claude Sonnet 4.5 を上回る（要旨）。反例を足すと既存の修復法の成功率が 64.3% 改善する、とも記載（基準の定義は未確認）。
- Dafny と Lean について反例フィードバックの効果を調べた研究は、今回の検索では見つからなかった（未確認）。

所見: 反例が効く条件は、(1) 具体的で短い、(2) どの性質のどの部分が破れたかが分かる、(3) 実装のコードの語彙で説明できる、の 3 点だと考えられる。uso800 の反例 JSON は (1)(2) を満たしやすい。(3) は実装側への対応づけ（抽象化関数）の設計次第。

### 出典（4 章）

- AlphaProof（Nature 2025）: https://research.google/pubs/olympiad-level-formal-mathematical-reasoning-with-reinforcement-learning/
- DeepSeek-Prover-V2: https://arxiv.org/abs/2504.21801
- vericoding ベンチマーク: https://arxiv.org/html/2509.22908v1
- 意図の形式化（Lahiri ら）: https://arxiv.org/html/2406.09757v2
- Re:Form: https://arxiv.org/pdf/2507.16331
- AxDafny: https://arxiv.org/pdf/2606.32007
- Verified but Vacuous: https://arxiv.org/pdf/2611.05590
- VerusEval: https://arxiv.org/pdf/2610.26464
- Alloy 仕様修復（LLM）: https://arxiv.org/html/2404.11050v2
- ExVerus: https://arxiv.org/pdf/2603.25810
- TopoVerus（Curriculum proof repair）: https://arxiv.org/pdf/2611.13627

## 5. uso800 への示唆

前提: uso800 は関係論理と状態遷移（`var`・action・ラッソ）を SAT で有界に検査する。反例 JSON が正本。以下は、Lean 4 と組み合わせたときに取りうる構成の候補で、どれも [案]。決定ではない。

### 構成 A: 仕様の前段検査 + Lean への仕様の書き出し（Nitpick 型）

- 内容: `.uso` で仕様の矛盾・反例を有界で潰してから、同じ仕様を Lean の定義（`structure`・`inductive` の遷移関係・性質の `theorem` の骨組み）として書き出す。証明は Lean で（人か LLM が）行う。Lean 側では、証明に入る前に uso800 の反例が出ないことを前提にする。
- 良い点: Nitpick と同じ分担で、先例がある。uso800 の強み（安価な反例探し）がそのまま使える。実装が一番軽い。
- 難しい点: 関係・集合・推移閉包の Lean での表現を決める必要がある（Kelloy・Dynamite と同じ論点）。有限スコープの仮定を外した無界の意味（uso800 の `var`・ラッソは有界の意味）との差を明示しないと、「有界で通った」と「Lean で証明した」が混同される。

### 構成 B: Lean の実行可能モデル + 実装との差分テスト（Cedar 型）

- 内容: 仕様を Lean の実行可能な関数（評価器・遷移関数）として持ち、Rust の実装と差分ランダムテストを回す。uso800 は (1) 仕様が矛盾していないことの検査、(2) 反例や充足例を「具体的なテスト入力」として出す、の 2 点を担う。
- 良い点: 不具合の実績が最も具体的（Cedar: 25 件、うち 21 件がテストで発見）。実装を Lean に変換する必要がなく、導入が軽い。
- 難しい点: 仕様が等式的な関数でないと差分が取れない。関係的・非決定的な仕様（uso800 の得意分野）は、そのままでは実行できない。実行可能なモデルを別に書くと二重管理になる。生成器の範囲外は見つからない（Cedar も認める限界）。

### 構成 C: 有界の結果を Lean で検査する（`bv_decide` 型）

- 内容: uso800 の CNF 変換の結果を、CaDiCaL の LRAT 証明つきで Lean に渡し、「スコープ n では反例なし」を Lean の定理として検査する。反例が出る場合は Lean 側で具体値を再実行して確かめる。
- 良い点: 有界の結果の信頼が上がり、「ソルバーが嘘をついた」可能性を消せる。Lean の `bv_decide` の仕組みを参考にできる。
- 難しい点: CNF 変換（関係 → 回路 → CNF）の正しさは別に証明か検証が要る。それをしないと、保証は「CNF が UNSAT」までで、「仕様が有界で成り立つ」までは届かない。現在の標準ソルバー BatSat が LRAT を出せるかは未確認で、CaDiCaL の feature（A08）に依存する可能性が高い。

### 構成 D: 実装のトレース検証（TLA+ / PObserve 型）

- 内容: 実装の実行ログ（または Kani・テストの出力）を、uso800 の遷移仕様に照らして「許されるか」を SAT で調べる。ログは `var` の値を固定する制約として与え、未記録の値は自由にする。ずれたら、どの action でずれたかを反例 JSON に近い形で返す。
- 良い点: Cirstea ら（全例でずれを発見）と CCF（6 件）の実績がある。Lean は不要で単独でも成立し、あとで Lean と合流できる。LLM エージェントにとって、ずれの場所が具体的に分かる反例になる。
- 難しい点: 計装（ログの採り方）と抽象化関数の設計が利用者の負担になる。有限ログとラッソの意味のずれ、並行系でログの順序が定まらない問題（OmniLink）がある。MBT（仕様側からテストを作る方向）は別途要る。

### 構成 E: Aeneas / Kani で実装側を Lean・有界検査に載せる

- 内容: Rust の実装を Aeneas で Lean に変換し、uso800 から出した Lean の仕様に対して証明する。または Kani のハーネスに uso800 の反例を使う。AI 証明器が証明義務を閉じる（Klaus らの経験報告の流れ）。
- 良い点: 実装そのものに対する最も強い保証が得られる可能性がある。Lean カーネルが AI の出力を検査するので、証明は信頼できる。
- 難しい点: 対象が純粋に近い安全な Rust に限られる。ツールの Lean バージョンのずれ、抽出の限界が報告されている。仕様が弱くて通ってしまう問題（4.2）の対策が別に要る。工数が最も大きい。

### 組み合わせの優先順位（所見）

1. まず A と D（uso800 単独で価値が出て、先例がある）。D は A の仕様をそのまま使える。
2. 次に B（仕様を関数的に書ける領域だけ）。
3. C は CaDiCaL の feature と CNF 変換の検証方針が決まってから。
4. E は調査を続けてから（Hax の Lean 対応と Aeneas の対応範囲の再確認）。

### 4.2 の対策を uso800 に取り込む案

- 「仕様が空でない」検査: 前提の充足可能性、`pred` が少なくとも 1 つのインスタンスを持つか、性質が自明に真でないか。Lean に仕様を渡す前に必ず走らせる。
- 仕様の変異検査: 性質や制約を 1 つずつ壊して、反例が出ることを確かめる（感度の確認）。
- 結果 JSON に「どこまで調べたか」（スコープ・ステップ数）を既に出す方針（CLAUDE.md）を、Lean への書き出しにも付ける。Lean の定理の注釈に「有界の事前検査: スコープ n で反例なし」と書く。

### 未確認として残したこと

- Alloy → Lean 4 / Isabelle の変換の既存例。
- Nitpick の導入で証明の手戻りがどれだけ減ったかの定量報告。Sledgehammer の効果。
- Informal Systems の MBT 事例の不具合の件数と種類。
- Cirstea ら 2024 の対象システムの名前と件数、CCF の MBT の詳細。
- Hax の Lean 対応の現状（資料間で食い違い）、Verus・Creusot の会議での位置づけ、Aeneas の対象範囲（loops など二次資料のみ）。
- Veil の活性の対応状況（資料間で食い違い）。
- Claude や GPT で Lean を書いた報告、Dafny・Lean での反例フィードバックの効果、ExVerus の数値。
- IronFleet・Verdi など、Lean・Coq・Isabelle の詳細化証明の具体例。
- BatSat が LRAT / DRAT 証明を出せるか。
- 2026 年の arXiv 番号（26xx.xxxxx）の論文は、検索結果の要約または要旨で確認しており、本文を読めていないものが多い。引用するときは各ページを開いて確認すること。
