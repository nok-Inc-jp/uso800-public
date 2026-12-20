# 12. Forge の機能と、uso800 に足す候補（設計 Round 18）

調査日: 2026-11-25。Forge の公式文書（5.0 版）、リポジトリの README とリリースノート、OOPSLA 2024 の論文（PDF を取得してテキスト化）で確認した。「確認済み」は取得したページ・論文の記述、「所見」は調査者の推論（要裏取り）。確認できなかったことは「未確認」と書く。Forge のコードは読んでいない（CLAUDE.md の方針どおり、持ち込まない）。

## 1. 要点（結論）

- Forge は「教育向けの Alloy」。Alloy 5 と同じ解析エンジンを使い（Pardinus の改造版。確認済み）、**言語レベル（Froglet・Relational・Temporal）・テストの構文・部分インスタンス（`inst`）・Sterling の拡張**を足したもの。仕様検証の道具としての能力（関係論理・有界探索・ラッソの時相）は Alloy 6 とほぼ同じで、uso800 はそこをすでに超えている項目が多い（Lean への書き出し、実装との突き合わせ、証明書、無界の検査、MCP）。
- uso800 は Forge の主要な取り入れ項目（`example`・`test expect`・分かりやすいエラー）をすでに実装済み（traceability の X01・X05）。**残っている差は、テスト構文の「型」（`assert … is necessary/sufficient for`、`test suite`）、`run`/`check` への部分インスタンス、目標指向の探索、診断の細かい検査**。
- Forge の「言語レベル」は、学習者向けの機能で、uso800 の目的（仕様の嘘を見つける・実装とのずれを探す・Lean と組み合わせる）には効きにくい。Round 3 の「入れない」（X02）を変える理由は見つからなかった。
- 注意: Forge の `is theorem` は v4.0 で `is checked` に改名された（有界検査であることを名前に出すため。確認済み）。uso800 の `is theorem`（grammar.md 3.8）は、CLAUDE.md の「有界検査の結果には、どこまで調べたかを必ず出す」と合わない名前になっている。

## 2. 一次資料

| 資料 | URL | 確かめたこと |
|---|---|---|
| Forge 公式文書（5.0 版） | https://forge-fm.github.io/forge-documentation/5.0/ | 目次、テスト・`inst`・オプション・整数・時相・Sterling・CnD・ABAC・ヘルパーの各ページ |
| 旧文書（csci1710） | https://csci1710.github.io/forge-documentation/ | 一部のページは 404（構成が変わっている）。Round 2 の出典のうち `running-models/options.html` も 404 だった |
| Forge リポジトリ README | https://github.com/tnelson/Forge | 3 つの言語、MIT ライセンス、Racket + Java 11 以上、「Alloy と同じエンジン」 |
| Forge リリース | https://github.com/tnelson/Forge/releases | v3.0〜v5.2 のノート。**日付に年が出ていない**（日・月・時刻のみ） |
| OOPSLA 2024 論文 | https://tnelson.github.io/publications/forge-oopsla24.pdf | 言語レベル、テストの設計、構成、評価（`pdftotext` で本文を読んだ） |
| Cope and Drag（CnD） | https://www.siddharthaprasad.com/copeanddrag/ | 概要のみ。制約の種類・書式は未確認 |
| Spytial | https://cs.brown.edu/people/sk/Publications/Papers/Published/ptknk-spytial/ | 検索結果の要旨のみ（PLDI 2026 の論文とされる。本文は未読） |

## 3. Forge の機能の一覧

### 3.1 言語レベルとモデル（確認済み）

| 機能 | 内容 | 出典 |
|---|---|---|
| Froglet（`#lang forge/froglet`） | 部分関数だけ。集合・多くの関係演算子がなく、`.` はフィールド参照。式はすべて単一の値。エラーは「sig にそのフィールドはない」のように、習った概念だけで説明する（論文の epistemic closure）。`reachable` を推移閉包の代わりに持つ | 論文 3.2、README |
| Relational Forge（`#lang forge`） | 集合・関係演算子・`one`/`no` などを足す。Alloy 5 にほぼ同じ | 論文 3.2、文書 alloy-user-overview |
| Temporal Forge（`#lang forge/temporal`） | `var`・`'`・`always` `eventually` `next_state` `until` `releases`、過去の `prev_state` `historically` `once`。ラッソで探す。Alloy 6 に近い。`after` を `next_state` に改名（暗黙の連言で二項演算子に見えて混乱するため） | 文書 electrum-overview、alloy-user-overview |
| 言語の選び方 | ファイル先頭の `#lang` で決める。採点側で強制できる | 論文 3.2 |
| Alloy との違い | `fact` と sig の fact がない（述語で書く）。フィールド宣言は多重度 1 つ + sig 名の積だけ。独自のテスト構文。`inst`。`after` → `next_state` | 文書 alloy-user-overview |
| ABAC 用の入力（`#lang forge/domains/abac`） | 許可・拒否の規則だけを書く小さな言語。`compare A B;`（意味の差分）、`query`、`info` | 文書 dsl/abac |
| 暗号プロトコル用の入力 | v4.0 のノートに「crypto domain」とあるが、中身は未確認 | リリースノート |
| 標準ライブラリ | v5.0 から `open util/temporal`・`open util/sequences`（暗黙の import をやめた）。`isSeqOf`・`reachable` など | リリースノート、文書 helpers |
| 型検査・診断 | v4.2.1: 述語名の誤用の検出、述語・関数の循環参照の検出。v5.0.1: 述語・関数の名前が sig・フィールド・ほかの述語と同名なら警告。v5.1: 部分インスタンスの境界の誤りを黙って無視せず、エラーにする | リリースノート |
| スクリプト | Racket のライブラリとして使える。REPL。core 言語（`#lang forge/core`）に展開される | 論文 6 章、README |

### 3.2 テスト（確認済み）

| 構文 | 意味 |
|---|---|
| `example 名前 is { 述語 } for { 具体インスタンス }` | 具体インスタンスが述語を満たすか。具体インスタンスは `inst`。atom は `` `X0 ``。Temporal Forge では使えない（部分インスタンスが全状態に効くため） |
| `test expect { 名前: { … } is sat \| unsat \| checked \| forge_error }` | `checked` は「否定が unsat」（旧 `theorem`）。`forge_error` は「Forge がエラーを出す」こと（主に Forge 自身のテスト用）。スコープと `inst` を付けられる |
| `assert [名前:] [all x: T \|] 述語 is necessary for 述語 [for スコープ]` | 必要条件。`is sufficient for` は十分条件。`is consistent with`（同時に満たせるインスタンスが 1 つはある。空振りの検査）。`is sat` / `is unsat`。量化は `all` だけ。右辺は述語名だけ（任意の式は不可）。`is inconsistent with` はリリースノート（v4.0）にはあるが 5.0 のテストのページには出ていない |
| `test suite for 述語 { … }` | 同じ述語のテストをまとめる。ラベルが中身に出てこないと警告 |
| `option test_keep first \| last` | 最初の失敗で止めるか、全部流して最後の失敗だけ開くか |
| 隠した正解（wheat）に対する実行 | 授業側が配る正解のモデルに対し、学生のテストを流して食い違いを見せる（論文 5.2・7.3）。学生の提出の約 90% が wheat を参照した |

「アサーションは極端に制限してある」のが設計の意図（論文 5.2）。性質を「必要」「十分」の 2 つの型にすることで、学習者が `assert` に何でも書いて空振りする（前提が矛盾している等）ことを防ぎ、`consistent with` で空振りを確かめさせる、という使い方。

### 3.3 境界・部分インスタンス・ソルバー（確認済み）

| 機能 | 内容 |
|---|---|
| 数のスコープ | `for 5 Cat, 2 Dog`、`exactly`。既定は各 sig 4 個。`Int` はビット幅（既定 4 = -8〜7）。**整数は 2 の補数のビットベクタで、あふれると巻き戻る**（`option no_overflow true` で、あふれたときだけ満たす解を除く） |
| `inst` | atom を直接書く境界。`A in …`（上限）、`A ni …`（下限）、`A = …`（ぴったり）、`no A`、`#Int = k`。`r is linear`（順序の対称性を境界で除く。速くなる）、`r is plinear`。名前を付けて再利用できる。`run … for 5 Person for { … }` のように数のスコープと併用 |
| ソルバー | 既定は SAT4J。`MiniSat`・`Glucose`・`MiniSatProver`（unsat core 用）、DIMACS 互換の外部ソルバーのパス |
| オプション | `sb`（対称性の除去の大きさ、既定 20）、`skolem_depth`、`coregranularity`、`core_minimization`（`rce`・`hybrid`）、`verbose`、`run_sterling`、`max_tracelength`（既定 5）・`min_tracelength`（既定 1）、`-o`/`-O`（コマンドラインから上書き） |
| 目標指向の探索（TOMF。実験的） | `option problem_type target` + `PMaxSAT4J`。`target_pi`（目標の部分インスタンスに近い解から出す）、`minimize_int` / `maximize_int`。Relational Forge だけ |
| SMT | 文書・README には出てこない。論文は「SMT を使った班は Forge の外で Z3 を使った（ソフト制約・整数の速さのため）」と書いている。Forge 自身の SMT バックエンドは**未確認** |
| 起動 | Racket のプロセスの起動に 1〜2 秒（論文の 2023 年時点の記述。常駐プロセス化は予定。現在の状況は未確認） |

### 3.4 Sterling と可視化（確認済み）

| 機能 | 内容 |
|---|---|
| Graph / Table / Source | グラフ、表、ソース。未使用の `Int` は隠す |
| テーマ | 射影（sig の atom を 1 つずつ見る）、スタイル（フォント・線の太さ・フィールドをノードの注記にする）、`theme.json` で保存・読み込み |
| 時間 | Time ドロワー（前後・ループ先の表示）。`Next`（定数を固定）と `Next Config`（定数も変える） |
| 評価器 | 現在のインスタンスで式を評価。atom は `` `名前 ``。時相では最初の状態から |
| カスタム可視化 | Script ビューに JavaScript を貼る（`<svg>` が既定、D3 も可）。D3FX のヘルパー。論文: 26 班中 18 班が自作し、JavaScript が壁になった（「単純な図はヘルパーなしで書けるべき」） |
| CnD（Cope and Drag）・Spytial | v5.0 から Sterling の配置エンジンが CnD になった（dagre を置き換える。破壊的変更）。「左の子は左に置く」のような**空間の制約**を、座標なしで宣言する。制約の種類と書式は**未確認**（文書は別サイトへ誘導するだけ） |
| 実行メニュー・テスト失敗の表示 | v4.0: コマンドを順に実行する代わりに、メニューから選ぶ。v4.1: 通ったテストでインスタンスが出ないものは、メニューに出さない。v5.1: unsat core を可視化に送る |

### 3.5 教育向けの工夫

- 確認済み: 言語レベル、epistemic closure のエラー、`example`/`assert` による段階的なテスト、wheat に対する実行、`test_keep`、`run_sterling`、メニュー、同名・誤用の診断（上の表）。
- **「Toadus Ponens」は一次資料で見つからなかった（未確認）**。検索（"Toadus Ponens" formal methods）は無関係な結果だけを返した。名前が違うか、授業内の非公開の仕組みの可能性がある。実在するものとして扱わない。
- ヒント・採点の自動化: wheat に対する実行（上）は確認済み。それ以外のヒント機能は未確認。

### 3.6 2024〜2026 年の変更（確認済み。年は推定）

リリースのページに年が出ていないため、日付の年は推定。v4.2.1 のノートに「2025 年 6 月の状態」とあるので、v4.2.1 以降（15 Jan）は 2026 年と読むのが自然。

| 版 | 日付（年は推定） | 内容 |
|---|---|---|
| v3.0 | 31 Jan 2024 | 初版（春学期用） |
| v4.0 | 20 Jan（2025 と推定） | 実行メニュー、Froglet は `#lang forge/froglet` だけ、`is theorem` → `is checked`、`is forge_error`、`consistent with` 系 |
| v4.1 | 10 Feb（2025 と推定） | テスト失敗の見せ方、`java_exe_location` |
| v4.2.1 | 15 Jan（2026 と推定） | 述語の誤用・循環の検出、sig が `Int` を継げる、`assert` の名前を省ける |
| v5.0.0 | 26 Jan（2026 と推定） | `util/` の明示 import、CnD の Sterling、型検査の改善 |
| v5.0.1 | 05 Feb | Spytial Sterling 2.3.0、同名の警告 |
| v5.1 | 27 Feb | 入れ子の sig と非ぴったりスコープの高速化、sig の巻き上げ、部分インスタンスのエラー、unsat core を可視化に送る |
| v5.2 | 06 Mar | Temporal の Sterling 対応、ABAC の修正、CI |

## 4. uso800 との比較

| 機能 | Forge | uso800（あり・一部・なし） | 差 |
|---|---|---|---|
| 関係論理・有界探索・ラッソ | あり（Pardinus） | あり（C01〜C04、T01〜T06） | 同等。uso800 は過去の演算子・公平性（X04）・無界の検査（C05）まで |
| 言語レベル | 3 段階 | なし（X02。`level` は構文エラー） | 学習者向け。Round 3 の決定のまま |
| 学習者向けのエラー | epistemic closure | あり（X05。E0301 など、原因の箇所と修正案、日本語） | 方針は同じ。uso800 は日本語の用語対訳つき |
| `.` の混乱への対処 | Froglet で `.` をフィールド参照に限る | あり（E02。`x.f` はフィールド参照、結合は `>>`） | uso800 は全レベルで区別している |
| `example` | あり（`inst`。Temporal は不可） | あり（X01。時相の仕様も状態 0 で検査） | uso800 のほうが広い。ただし書式は `example … for { 代入 }` で、名前付きの再利用はない（grammar.md 3.8） |
| `test expect` | `sat` / `unsat` / `checked` / `forge_error` | あり（`sat` / `unsat` / `theorem`） | `theorem` と `checked` は意味が同じで名前が違う。`forge_error` はなし |
| `assert … is necessary / sufficient / consistent with` | あり | **なし**（`assert 名前 { … }` と `check 名前` だけ。P06） | 糖衣。同じことは `check` と `run` で書けるが、読みやすさと「空振りの検査」の型がない |
| `test suite for` | あり | **なし** | テストの整理。`list_commands` と名前の規則で代わりにできるか未検討 |
| 部分インスタンス（`inst`） | `run`・`check`・`test expect`・`example` に付く。`ni`・`in`・`=`・`no` | **一部**（`example` の `for { 代入 }` のみ。`run`・`check` には付かない） | 反例の再現・実装のログから作った部分インスタンスの上での検査・速さ |
| `is linear`（順序の境界での固定） | あり | 一部（`util/ordering` は lex-leader で絞る。Round 16 の [案]③、Round 17 の候補 3 に「強くする」が残っている） | 境界で固定すると対称性の除去より確実で速いが、意味の確認が要る |
| 目標指向の探索（`target_pi`・`minimize_int`） | あり（実験的。PMaxSAT4J） | なし | 最小の反例・目標に近い解 |
| ソルバーの差し替え | SAT4J・MiniSat・Glucose・外部 DIMACS | あり（A08。BatSat・CaDiCaL。外部 DIMACS はなし） | uso800 は WASM で動く BatSat と、LRAT の証明書（X15）を持つ。外部 DIMACS を足すと証明書の経路から外れる |
| SMT バックエンド | なし（論文）。新しい版は未確認 | なし（CLAUDE.md: Z3 は将来） | 同じ。整数の速さ・ソフト制約が理由で、学生が Z3 に移った（論文 7.1） |
| 整数 | ビットベクタ、巻き戻し（`no_overflow` で任意に除く） | あり（I01〜I05。**既定は巻き戻した解を除く**。`option overflow = wrap`） | uso800 のほうが安全側（Round 4 の決定）。Forge の既定は巻き戻し |
| 対称性の除去・Skolem 化・unsat core | `sb`・`skolem_depth`・`core_minimization` | あり（A07・A09・A10。core の最小化の有無は未確認） | `core_minimization` 相当（最小の核）があるかは未調査 |
| 診断（述語の誤用・同名・循環） | v4.2.1・v5.0.1 | 一部（再帰は E0308 で断る＝P04。同名の警告は未確認） | 小さな検査の追加 |
| Sterling（グラフ・表・テーマ・射影・時間・評価器） | あり | あり（A02〜A06。ブラウザ・DOT・テキスト。テーマ・射影は Round 17） | ほぼ同等。uso800 の正本は結果 JSON |
| カスタム可視化（JavaScript） | あり（D3FX など） | なし（結果 JSON から自分で作れる） | 教育向け。JSON が正本なので、足す必然は薄い |
| 配置の制約（CnD・Spytial） | あり（v5.0〜） | なし（ブラウザの図は自動配置。Round 15 で改善） | 図の読みやすさ。依存が増える |
| 実行メニュー・テスト失敗の見せ方 | あり | 一部（`list_commands`、`test` の結果 JSON） | UI の話 |
| 隠した正解に対するテスト（wheat） | あり（授業の仕組み） | 近いもの: `diff_spec`（X07）、`testgen`・`trace`（X13・X14） | 「参照の仕様に対してテストを流す」入口がない |
| ABAC など領域別の入力 | あり（`compare`・`query`） | なし。ただし権限モデルの題材（`examples/*.uso`）と `diff_spec` はある | 小さな DSL は保守の負担が大きい |
| スクリプト（Racket ライブラリ・REPL） | あり | あり（Rust ライブラリ、MCP、CLI、WASM。A12・X06） | 同等 |
| 実装との突き合わせ・Lean・証明書・無界検査 | なし | あり（X11〜X15、C05） | uso800 のほうが先 |
| 起動の速さ | Racket が 1〜2 秒（2023 年時点） | 単体バイナリ・WASM | uso800 が有利（所見） |

## 5. uso800 に足す候補（すべて [案]。決めつけない）

優先度は「uso800 の目的に効くか」で付けた。費用は 小（数日以内）・中・大。

### 候補 F1: テストの構文 — `assert … is necessary/sufficient/consistent with`、`test suite for`、`is checked`

- **何ができるか**: `assert P is sufficient for Q`（P ⇒ Q）、`is necessary for`（Q ⇒ P）、`is consistent with`（P と Q が同時に満たせる）を、`check`/`run` の糖衣として書ける。`test suite for 述語 { … }` で、同じ述語のテスト（`example`・`test expect`・`assert`）をまとめる。`test expect` の `theorem` に別名 `checked` を足す（あるいは改名）。
- **目的への効き**: 「仕様の嘘」の見つけ方の定型になる。とくに `consistent with` は、AI が書いた仕様が前提の矛盾で空振りしていないか（Round 12 の「仕様が空でないか」。09 の 5 章）を、1 行で確かめる型になる。MCP の `diff_spec` と合わせて、AI が仕様を弱めて通す問題にも効く（所見）。`checked` は「有界の検査である」ことを名前で伝える（CLAUDE.md の原則）。
- **費用**: 小（構文解析と、既存の `check`/`run` への展開。結果 JSON は既存の形でよい）。`test suite` は結果のグルーピングが要るので小〜中。
- **危険**: 意味の違い — Forge の `assert` は右辺が述語名だけ・量化は `all` だけ。uso800 でどこまで広げるか（任意の式を許すか）は確認が要る。`theorem` の改名は既存の `.uso` と文書（grammar.md、題材）を壊す（別名として残せば小さい）。ライセンス: 構文の発想だけで、コードは使わない。保守: 小。
- **優先度**: 高。

### 候補 F2: `run`・`check` への部分インスタンス（`inst` 相当）と、名前付きの再利用

- **何ができるか**: `run p for 3 for { Order = `O0 + `O1, items in `O0 -> `I0 }` のように、atom の上限・下限・ぴったりを書く（`in` / `ni` / `=` / `no`）。`inst 名前 { … }` で名前を付けて、`example`・`run`・`check`・`test expect` で使い回す。
- **目的への効き**: (1) 実装のログから作った状態を土台に「ここから先で、仕様に反する未来があるか」を調べられる（`trace` の部分ログ（Round 13）に近いが、`run`/`check` の範囲で）。(2) 反例を人が少し書き換えて、その周りを探せる（AI が反例を絞り込むのにも使える）。(3) 境界が決まる分、変数が減り、速くなりうる（Forge の論文も「大きく速くなる問題がある」とする）。(4) Lean への書き出し・証明書は、境界を制約として書き出す形なら変わらない（所見。要確認）。
- **費用**: 中（スコープの解釈、原子の対称性の除去との整合、結果 JSON の `bounds` への記録。時相の仕様では「全状態に効く」か「状態 0 だけ」かを決める必要がある。Forge は全状態に効き、状態ごとは書けない）。
- **危険**: 意味の違い — 対称性の除去（lex-leader）は、境界で原子を固定したときに、固定と矛盾しない形にしないと答えが変わる（Round 16 の `util/ordering` で似た問題があった）。`example` の現在の書式（代入）との統一。Alloy にはない構文なので、Alloy への書き出しは別の書き方が要る。ライセンス・保守: 小。
- **優先度**: 高〜中。

### 候補 F3: 目標指向の探索（最小の反例・目標に近い解）

- **何ができるか**: `check … minimize #Order`（原子の数が最小の反例）、`minimize <整数式>`、`target { 部分インスタンス }`（目標に近い解から出す）。
- **目的への効き**: 反例が小さいほど、人と AI が読みやすい（Round 15 までに「最短のトレース」は `steps` で実現済み。原子の最小化は未実装）。「自分の実装のこの状態に近い反例」を探せれば、`trace` の差分の説明にも効く（所見）。
- **費用**: 中〜大（SAT の反復で最小化する素朴な方法なら中。MaxSAT なら大。無界の検査・証明書との組み合わせは別に考える）。
- **危険**: Forge でも**実験的**（Relational Forge のみ、専用ソルバー）で、仕様が変わりうる。有界・最小の保証をどう JSON に書くか。保守: 中。
- **優先度**: 中。

### 候補 F4: 参照の仕様（wheat）に対するテストの実行

- **何ができるか**: `uso800 test spec.uso --against reference.uso` のように、**別の仕様（人が承認した参照）に対して**、テスト（`example`・`assert`・`test expect`）を流して食い違いを見る。あるいは参照の仕様に変異（性質を少し弱める・強める）を入れて、テストが変異を見つけるかを測る（これは Forge の機能ではなく、Examplar の chaff の考え方。論文は wheat しか使っていない）。
- **目的への効き**: 「AI が書いた仕様が、人が決めた意図を外していないか」を、反例つきで見せられる。`diff_spec`（同じ・強い・弱い・どちらでもない）の補完になる。実装側のテストの質を測る道具にもなる（09 の「変異で感度を確かめる」）。
- **費用**: 中（`diff_spec` の仕組みの再利用。変異の生成は大）。
- **危険**: 「参照が正しい」という前提が人に依存する（Forge の学生の批評でも wheat が過剰に制約していた例がある。論文 7.3.2）。保守: 中。
- **優先度**: 中。

### 候補 F5: 診断の追加（述語の誤用・同名・循環・`after` の読みにくさ）

- **何ができるか**: 述語・関数の名前が sig・フィールド・ほかの述語と同じなら警告、述語の循環参照の検出（再帰は E0308 でもう断っているので、その経路で十分か確認）、述語を定義しただけで `run`/`check` から使われていない場合の警告（Forge の文書の「よくある間違い」）、`test suite` のラベルが中身に出てこない警告。
- **目的への効き**: AI が書いた仕様の「静かな間違い」（使われていない `invariant` 的な述語・名前の衝突）を見つける。
- **費用**: 小。
- **危険**: 警告が増えすぎる（Round 5 の診断の方針）。保守: 小。
- **優先度**: 中〜低。

### 候補 F6: 図の配置の制約（CnD・Spytial 風）

- **何ができるか**: 結果 JSON の図に、「この関係の先は右に置く」「この sig の原子は 1 列にそろえる」といった配置の指定（別ファイル。テーマと同じ扱い）を与える。
- **目的への効き**: 反例の図が読みやすくなる（Round 15 の配置の改善の続き）。直接の目的（嘘を見つける）には間接的。
- **費用**: 中（配置エンジンの制約ソルバー化。CnD は MIT ライセンスで、内部は JavaScript）。
- **危険**: 制約の種類と書式が未確認で、設計の根拠が足りない。依存の追加（保守が大きい）。Spytial の論文は未読。
- **優先度**: 低。

### 候補 F7: `is linear`（順序の対称性を境界で除く）

- **何ができるか**: `util/ordering` や 1 本の線になるフィールドで、順序を境界で固定する（atom の並びを決めてしまう）。F2 の `inst` に含める形でもよい。
- **目的への効き**: 順序を使う仕様の求解が速くなる（Round 17 の候補 3 の「対称性の除去を強くする」と同じ目的）。
- **費用**: 小〜中。**危険**: 固定してよい条件（順序が他の制約と独立か）の確認。F2 より先に単独でも実装できる。
- **優先度**: 中〜低。

## 6. 足さないほうがよいもの

| もの | 理由 |
|---|---|
| 言語レベル（Froglet など。X02） | 学習者向け。uso800 の使い手は主に AI と、実装を書く人で、機能を絞る利点が薄い。レベルごとの文法・エラー・文書を保つ保守が大きい。すでに「`.` の混乱」は文法で解決済み（E02）。誤りの説明（X05）は全レベル共通で出している |
| `fact` / sig の fact | uso800 は Round 4 で `init`/`invariant` に分けた（P01）。Forge も `fact` を持たないが、理由が違う（述語だけで書かせる）。足さない |
| `after` → `next_state` の改名 | Forge の理由（暗黙の連言で二項に見える）は uso800 の「ブロックの並びは and」にも当てはまりうるが、実際の混乱は**未確認**。まず診断（F5）で様子を見て、必要なら別名にする |
| ABAC など領域別の DSL | 小さな言語ごとに、文法・エラー・文書・テストが要る。uso800 の `diff_spec` と権限モデルの題材（`examples/*.uso`）で近いことができる。足すなら `.uso` の中のライブラリ（Round 16 のモジュール）として |
| カスタム可視化（JavaScript の貼り付け） | uso800 は結果 JSON が正本で、図は JSON から作れる。教育向けの機能で、論文でも JavaScript が学生の壁だった |
| Racket のようなスクリプト環境・REPL | uso800 には MCP・CLI・Rust ライブラリがあり、同じ役割を果たす |
| 外部 DIMACS ソルバーの指定 | 足すことはできるが、LRAT の証明書（X15）は CaDiCaL の出力に依存する。外部のソルバーは「証明書なし」になるので、使うと「反例なし」の保証が下がる。必要になったら `--certify` と排他にして足す |
| Forge 独自の SMT バックエンド | Forge には（確認できた範囲では）ない。uso800 の「Z3 は将来」（CLAUDE.md）は Forge とは独立の課題 |
| Forge のコード・テスト・文書の転載 | CLAUDE.md の方針。構文の発想は参考にするが、実装は仕様（文書・論文）から自分で書く |

## 7. 確かめられなかったこと

- **「Toadus Ponens」の実在**（検索で何も出なかった。学習者向けの検査かどうかも不明）。
- Forge のリリースの日付の年（ページに出ていない。v4.2.1 のノートの「2025 年 6 月」から推定した）。
- Forge 自身の SMT バックエンド（`backend` オプションなど）。2024 年の論文は SMT を使う班は Forge の外で Z3 を使ったと書くが、現在のリポジトリのソースは読めなかった（GitHub のリポジトリは、このセッションでは API で読めなかった。README とリリースのページだけ）。
- `max_tracelength` の上限、Temporal Forge の `example` の対応状況（5.0 の文書では「非対応」のまま）。
- `is inconsistent with` の現在の構文（リリースノートにあるが、5.0 のテストのページにはない）。
- `is faithful`・`inst` を `and` でつなぐ書き方（文書のページにない）。
- CnD・Spytial の制約の種類と書式、Spytial の論文の本文。
- 起動の速さ（常駐プロセス化されたかどうか）。
- 暗号プロトコル用の入力言語（`crypto` ドメイン）の中身。
- 旧文書（csci1710）は一部 404 で、Round 2 の `01-languages.md` の出典の 1 つ（`running-models/options.html`）はいまは開けない。新しい URL は上の表（forge-fm.github.io/forge-documentation/5.0/…）。
- 本文書の uso800 側の記述は `docs/traceability.html`・`docs/spec/grammar.md`・`docs/decisions.md` の記述に基づく。コードで動作を再確認していない（cargo は走らせていない）。

## 8. 出典

- Forge 文書（5.0）: https://forge-fm.github.io/forge-documentation/5.0/ — 目次、`testing-chapter/testing`、`building-models/alloy-user-overview`、`running-models/options`、`running-models/concrete-instance-bounds`、`running-models/optimization`、`running-models/bounds`、`running-models/running`、`running-models/sterling-visualizer`、`electrum/electrum-overview`、`forge-standard-library/integers`・`helpers`・`constants-and-keywords`、`sterling/cnd`、`dsl/abac`、`glossary` を取得（取得時の要約に頼った箇所がある。構文の細部は原文で再確認が望ましい）。
- Forge リポジトリ: https://github.com/tnelson/Forge（README・Releases・Wiki のホーム）。
- Nelson ほか, "Forge: A Tool and Language for Teaching Formal Methods", OOPSLA 2024（PACMPL 8, Article 116）: https://tnelson.github.io/publications/forge-oopsla24.pdf — PDF を取得して本文を読んだ（3.2 言語レベル、5 章 テスト、6 章 構成、7 章 評価）。
- Cope and Drag: https://www.siddharthaprasad.com/copeanddrag/ — 概要のみ。
- Spytial（Prasad ほか）: https://cs.brown.edu/people/sk/Publications/Papers/Published/ptknk-spytial/ — 検索結果の要旨のみ。
- uso800 側: `docs/traceability.html`、`docs/spec/grammar.md`（3.8・5 章・13〜18 章）、`docs/decisions.md`、`docs/research/01-languages.md`・`05-visualization.md`・`09-spec-impl-conformance.md`・`10-certified-results.md`。
