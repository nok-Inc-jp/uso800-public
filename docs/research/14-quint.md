# 14. Quint の調査と、uso800 に足す候補（Round 18）

調査日: 2026-11-25。「確認済み」は下記の一次資料（公式の文書・リポジトリの README・変更履歴・ブログ）で確かめた内容、「所見」は調査者の推論や一般知識。確かめられなかったものは「未確認」と書く。Quint のコードは読んでおらず、持ち込まない（文書の記述だけを根拠にした）。Forge・Electrum は別の担当が調べる。

## 1. 要点（結論）

- Quint は TLA+ 系の「実行できる仕様言語」。型・効果（effect）の検査、REPL、ランダムなシミュレーター（`quint run`）、決まった手順のテスト（`quint test`）、Apalache / TLC による検査（`quint verify`）、LSP を 1 つの `quint` コマンドで持つ。ライセンスは Apache-2.0。
- uso800 と Quint は「状態機械（`action`・`any`）」と「反例を見せる」で重なる。違いは、Quint は**関数・集合・マップの値の世界**（無限の整数が既定、状態は具体的な値）、uso800 は**関係論理と有界の原子**（SAT）である点。意味が違うので、言語の機能を写すのではなく、**道具の使い方**から取るのがよい。
- 「実装とのずれを探す」に効く Quint の資産は 3 つ。(1) トレースの JSON 形式 ITF（Apalache が定義。Quint・Apalache・実装側のライブラリが共通で使う）、(2) 仕様から作ったトレースを実装で再生して状態を比べる Quint Connect（Rust。2025 年 12 月に公開）、(3) `--mbt` で各ステップの action 名と `nondet` の選択値をトレースに入れること。uso800 はすでに `trace`・`testgen`・部分ログ・並行のログを持つので、足りないのは **ITF との相互変換**、**ランダムなシミュレーション**、**決まった手順のテスト（run）**、**観測（observation）の到達数**あたり。
- 最優先の見立ては「ITF の入出力」（小〜中）。Quint 側の資産（itf-rs・VS Code のビューア・Quint Connect の Rust / TypeScript 版）に、uso800 のトレースを乗せられる。ただし**意味の写像に危険がある**（整数・集合・原子の名前）。

## 2. 一次資料と確認の方法

一覧は 7 章。主なもの:

- Quint 言語マニュアル・文書（quint.sh/docs の lang・checking-properties・model-checkers・model-based-testing・simulator・choreo・CLI manual（`/docs/quint`））
- GitHub: informalsystems/quint（README・CHANGELOG）、quint-co の quint-connect、itf-rs
- Apalache の ITF の仕様（ADR-015）
- docs.rs の quint-connect 0.1.2 の README

注意: 文書の取得は要約を介しているので、細かい構文・既定値は「要約で確認」と読むこと。`quint test` の節は lang の文書に載っておらず、CLI manual で確認した。

## 3. Quint の機能の一覧

### 3.1 言語

| 機能 | 中身（確認済み） |
|---|---|
| 型 | `bool`・`int`・`str`・`Set[T]`・`List[T]`・タプル（`t._1`）・レコード `{ name: value }`・マップ（関数。`set`・`put` で更新）・演算子の型。和型 `type T = L_1(T_1) \| …` を `match`・`matchVariant` で使う。多相の型宣言（`Option[a]`、v0.19.0） |
| 定義の種類 | `pure val`・`pure def`（状態を読まない）、`val`・`def`（状態の変数を読める）、`action`（遷移。`x' = e` の遅延代入）、`temporal`（時相式）、`run`（有限の実行）。`invariant`・`observation`（v0.34.0 で追加。`quint run`・`verify` が集める） |
| 非決定性 | `nondet x = oneOf(S)`（空でない集合の要素を 1 つ束縛）。シミュレーターは乱択、モデル検査器は全部の選択を考える。`any { }` は有効な action のどれかを非決定的に 1 つ実行、`all { }` は並行合成（1 つでも偽なら副作用を捨てる）。非 action 用に `or { }`・`and { }` |
| 時相 | `always`・`eventually`・`next`・`enabled(A)`・`weakFair(A, e)`・`strongFair(A, e)`・`orKeep`・`mustChange`・`guarantees`。v0.32.0 で `leadsTo`、v0.33.0 で時相式の中の action と `if`-`else` |
| run（決まった手順） | `(init).then(a).then(b)`、`n.reps(_ => a)`、`.fail()`（action が無効なら成功）、`.expect(P)`、`assert`。`test` コマンドが実行する |
| モジュール | 入れ子なし（`::` で擬似的な名前空間）。`import M.name`・`import M.*`・`export`。`import M(Const = …) as X` で定数つきのインスタンス |
| 効果（effect）システム | 状態更新の整合（どの変数を読み書きするか）を検査する（README） |

### 3.2 道具

| 道具 | 中身（確認済み） |
|---|---|
| `quint run` | ランダムなシミュレーション。不変条件を見る。`--max-samples`（既定 10000）・`--max-steps`（既定 20）・`--seed`・`--n-traces`・`--out-itf`・`--mbt`・`--invariant(s)`・`--observation`・`--hide`・`--backend`（typescript / rust。v0.31.0 で Rust が既定）。時相の性質は扱えない。反例は最短とは限らない（simulator の文書。CLI manual は「最短の違反を探す」と書いていて食い違う。未確認） |
| `quint test` | 名前が `Test` で終わる定義（run）を実行。`--match`・`--max-samples`・`--seed`。`--out-itf`（v0.21.2 で `--output` から改名） |
| `quint verify` | 既定は Apalache（SMT・有界。`--max-steps` 既定 10。不変条件に強く、時相は一部）。`--backend=tlc`（v0.31.0）は全状態の列挙で、時相も扱えるが、有限の集合が要る。`--inductive-invariant`（v0.26.0）、`--temporal`、`--observation`・`--search-observations`、`--random-transitions`（記号的なシミュレーション）、`--out-itf`。Apalache の実行には Java（v0.33.0 の時点で 21 以上）が要る |
| 観測の数え方 | `observation` は全シミュレーションで数えられ、「N 本のトレースのうち M 本で観測（P%）」と出る。`--observation` で到達した最初のトレースで止まる。`[not observed]` は警告で失敗にはしない。`--witnesses`（v0.23.0）は `observation` に置き換わり非推奨（v0.34.0） |
| 反例の見せ方 | `[State 0] { balances: … }` の番号つきの状態の列と、最後に `[violation]`。`--verbosity` 0〜5。実行ごとに seed を出して再現できる。複数の不変条件のうち、どれが破れたかを出す（v0.25.1） |
| REPL・型検査・コンパイル | REPL（v0.29.0 で命令を受け取れる）、`typecheck`・`parse`、`compile`（TLA+・JSON への変換。`--flatten`） |
| IDE | LSP、VS Code の拡張。ITF Trace Viewer の拡張（MBT の文書が言及） |
| LLM との連携 | Quint LLM Kit、Quint Agent Skills（README に名前がある。中身は未確認。検索の結果では Claude 向けのスキルの一覧とされる。第三者の記事は役割の分担を書くが未確認） |

### 3.3 トレースと実装の接続

| 部品 | 中身 |
|---|---|
| ITF（Informal Trace Format） | Apalache の ADR-015 が定義。JSON。`#meta`・`params`・`vars`・`states`・`loop`（ラッソの輪の始まりの添字）。整数は常に `{"#bigint": "123"}`、タプルは `{"#tup": […]}`、集合は `{"#set": […]}`、マップは `{"#map": [[k, v], …]}`、レコードは普通のオブジェクト、和型は `{"tag": …, "value": …}`、表せない値は `{"#unserializable": …}`。Apalache への入力には `#meta.varTypes` が要る |
| `--mbt` | 各状態に `mbt::actionTaken`（その状態に至った action）と `mbt::nondetPicks`（`nondet` の選択値）を足す（v0.20.0 で実験的に追加、v0.22.4 で名前を現在のものに） |
| Quint Connect（Rust） | quint-co/quint-connect（Apache-2.0、Informal Systems、2025 年）。crate は 0.1.2（docs.rs で確認）。`Driver` trait の `step`（`switch!` で action 名を Rust の関数に対応づけ）、`State<D>` trait で実装の状態を仕様の形に変換し、各ステップで比べて差分を出す。`#[quint_test]`（1 つの Quint のテスト）・`#[quint_run]`（シミュレーションで複数のトレース）。`QUINT_SEED`・`QUINT_VERBOSE`。Rust 1.70 以上と PATH 上の quint が要る。例は tictactoe と two_phase_commit |
| itf-rs | ITF を serde で Rust の型に読む crate（Apache-2.0）。「API はまだ変わる」と README が書く |
| 他言語の Connect | TypeScript（`@firfi/quint-connect`）・Elixir・Clojure に**第三者**の移植がある（検索で名前を確認しただけ。中身は未確認。公式ではない） |
| トレースの検証（逆向き） | 実装のログがモデルで許されるかを調べる。MBT の文書は「専用のページは予定」と書く。ブログ「Reliable Software in the LLM Era」は作業中と書く。**まだ道具としては確認できない**（未確認） |
| Choreo | 分散プロトコルを書く枠組み。message soup・`choreo::cue` の listener・`Transition`（`post_state` と `effects`）・環境（遅延・欠落・ビザンチン）の分離。例は 2PC・Tendermint・Alpenglow・Monad BFT。成熟度は書かれていない。Quint Connect は Choreo の仕様向けに `state`・`nondet` のパスを設定できる |

### 3.4 新しい動き（2024〜2026。CHANGELOG で確認）

- 2024: 多相の型、`compile`、`--mbt`（v0.20）、`--n-traces`（v0.21）、`verify --apalache-version`
- 2025: `--witnesses`（v0.23）、Rust のシミュレーター（v0.24、`--backend`）、`--hide`、複数の `--invariants`（v0.25.1）、`--inductive-invariant`（v0.26）、`apalache::generate`（v0.27）、REPL の命令・マルチスレッド（v0.29）、Quint Connect の公開（12 月、MBT の文書）
- 2026: `--seed` と val の分割代入（v0.30）、TLC の backend・Rust が `run`・`test` の既定（v0.31）、`leadsTo`（v0.32）、時相式の中の action（v0.33）、`invariant`・`observation` の宣言（v0.34、11 月）

## 4. uso800 との比較

「あり・一部・なし」の根拠は docs/traceability.html の ID か、ファイル。

| 機能 | Quint | uso800 | 差 |
|---|---|---|---|
| 状態機械の action | `action`・`any`・`all`・`x' = e` | あり（X09。grammar.md 3.6） | uso800 は関係の更新（行単位のフレーム規則）。Quint は `UNCHANGED` を書かせず `all` で並行合成。**意味は近い**（Round 4 で Quint の `any` を参考にした） |
| 非決定的な選択 | `nondet x = oneOf(S)` | 一部（action の引数が存在量化） | 引数は有界の原子の上。値の式で選ぶ場合の書き方は違う |
| 値の世界 | 整数（無限）・マップ・和型・リスト | 一部（有界の整数、`seq`（grammar 16 章）、`enum`、関係） | 設計が違う。uso800 は関係と有界。写像は 5 章で扱う |
| 不変条件の検査 | `invariant`・`--invariants` | あり（`check`、`invariant`） | 同じ。uso800 は SAT で網羅（有界）、Quint run は乱択 |
| ランダムなシミュレーション | `quint run`（乱択・seed・`--n-traces`） | なし（`run --next` は SAT で別の解を列挙。決定的）。実装側の差分テストの乱数は例の実装（`examples/order-impl`）にある | **大きな差**。実装のログを作る側としても、仕様の動きを見る側としても使える |
| 決まった手順のテスト | `run`（`.then`・`.expect`・`.fail()`・`.reps`）、`quint test` | 一部（`test expect { … is sat }`・`example`（X01）。手順を action の列で書く構文はない） | 「この手順は通る」「この状態で、この操作は拒まれる」を書く構文がない。`trace` に JSON のログを渡せばできる |
| 到達の観測 | `observation`・`--observation`・到達した割合 | 一部（`run`（到達できる例）、`check deadlock`（X03））。数える機能はない | 仕様が「空でないか」「この状態に行けるか」を見るのに効く。`run` で 1 件は出せる |
| 無界の検査 | Apalache（有界）・TLC（有限なら全部）・`--inductive-invariant` | あり（C05 の `unbounded steps`（k-帰納法）、X12 `check inductive`） | uso800 の無界の検査は `always P` の安全性のみ。Quint の `verify` は TLC で活性も（有限の範囲） |
| 時相・公平性 | `always`・`eventually`・`next`・`weakFair`・`strongFair`・`leadsTo`・`enabled` | あり（X04 公平性、時相は Alloy 6 方式。Round 7・16・17） | `leadsTo`（`P ~> Q`）は uso800 では `always (P implies eventually Q)` と書ける（所見） |
| 反例の見せ方 | 番号つきの状態の列（`[violation]`）。seed | あり（反例 JSON が正本。X10・X05） | uso800 のほうが細かい（unsat core・図）。**Quint の「どの不変条件が破れたか」「seed の出力」は同等か上** |
| トレースの形式 | ITF（Apalache 由来の JSON） | あり（独自の JSON。conformance.md 1 章）。ITF との変換はなし | 5 章の B1 |
| 仕様 → 実装のテスト | `--mbt`・Quint Connect | あり（X13 `testgen`。accept / reject） | uso800 には「拒むべき操作」（reject）がある。Quint Connect の側は 1 つの言語の Driver まで面倒を見る |
| 実装 → 仕様の検査 | トレースの検証（計画中。未確認） | あり（X14 `trace`・部分ログ・並行のログ） | **uso800 のほうが進んでいる**（文書の範囲で） |
| 状態の突き合わせ | Quint Connect が各ステップで比べ、差分を出す | あり（`trace` の `diverges` とずれの報告） | 同じ考え方。uso800 は言語に依らない JSON、Quint Connect は Rust の型と serde |
| モジュール・インスタンス | `import`・`export`・`import M(C = …) as X` | あり（grammar 15 章。`util/*` の標準ライブラリ） | 定数のインスタンス化（パラメーター）は Alloy の `open M[S]` に対応（所見） |
| 型・効果の検査 | 型・効果システム | あり（型検査。Round 6。効果システムはなし） | Quint の効果は「action が読み書きする変数」の検査。uso800 は action 本体にフレーム規則がある |
| REPL | あり | 一部（`eval`（X06）、ブラウザ） | 低い優先度 |
| IDE・LSP | LSP・VS Code | なし（診断は CLI・MCP・ブラウザ） | 費用が大きい |
| LLM との連携 | LLM Kit・Agent Skills | あり（X06・X18 プラグイン・MCP） | 同じ方向 |
| 活性・無限の性質のシミュレーション | simulator は不変条件のみ | あり（ラッソ。Round 7） | uso800 のほうが強い |
| 外部の検査器 | Apalache（SMT）・TLC | なし（BatSat・CaDiCaL。Z3 は将来。CLAUDE.md） | 依存が増える。5 章で扱わない |

## 5. uso800 に足す候補（すべて [案]）

優先度は「uso800 の目的（仕様の嘘を見つける・実装とのずれを探す・Lean 4 と組み合わせる）への効き」と費用の見立て。決めつけない。

### B1. ITF との相互変換（`trace` の入力に ITF を読む・`testgen` の出力に ITF を書く）

- できること: (a) Quint の `--out-itf` や Apalache のトレース、実装側が書く ITF を、そのまま `uso800 trace` に渡す。(b) `uso800 testgen` のケースを ITF で書き出し、itf-rs・ITF Trace Viewer・第三者の TypeScript 版 Connect で読む。
- 効き方: 実装 → 仕様の検査（X14）に、**Quint を使う実装の資産**（ログの出力器・ビューア）をつなげる。仕様の言語が違っても、ログの形は共通にできる。Lean との関係は薄い。
- 費用: 小〜中。読む側（ITF → ログ JSON）は、`#bigint`・`#set`・`#map`・`#tup`・レコード・和型・`loop` を conformance.md 1 章の形に写す。書く側はその逆。変換の表を決める作業が中心。
- 危険:
  - **意味の違い**: ITF の値は具体的な値（整数は無限、集合や関数）、uso800 は有界の原子の関係。ITF のレコードやマップから、関係（持ち主, 値の行）への写し方、和型の `tag` を enum の値や sig に写す方法、整数がビット幅を超える場合、集合の集合などを**写せない値**として診断（E07xx の新しい番号）に落とす規則が要る。
  - ITF の `vars` ごとの対応（どの変数が uso800 のどのフィールドか）を利用者が書く必要がある（写像ファイル）。自動では決まらない。
  - ITF は `#meta.varTypes` を Apalache の入力に要求する。書き出しはこれを埋めないと Apalache に渡せない（Apalache への入力は目的ではないので、埋めなくてもよい）。
  - ITF の `loop` は uso800 の時相のラッソに近いが、**ログは有限のことが多い**（部分ログの規則を使う）。
  - ITF の細部（`#meta` の `varTypes` の書式、`{"tag":…}` の厳密さ）は ADR-015 の要約で確認しただけで、現行の Apalache の実際の出力との差は未確認。
- 優先度の見立て: **高**（小さく、Quint に限らず Apalache 系の資産に開く。ただし Quint を使う実装の利用者がいるかは未確認なので、需要は人に確認したい）。

### B2. ランダムなシミュレーション（`uso800 simulate`）

- できること: 仕様の `init` から、action（と引数）を乱択して長いトレースを作り、不変条件を毎ステップ見る。seed を出して再現する。トレースを `trace` と同じログの形で書く（`--n-traces`・`--out`）。
- 効き方: (1) **仕様の嘘を見つける**: SAT が重い大きなスコープ（原子の数が多い）でも、有界検査より先に動かして早く反例を見つける（Quint の文書の使い方「まず simulator、止まったら検査器」）。(2) **実装とのずれ**: 仕様の側から長い実行を作って実装に流す（`testgen` は本質的に違う短いケースが中心。長い乱択の実行は別の取りこぼしを拾う。docs/guide/implementation-testing.md 5 章の `cancel-shipped` が既定の `testgen` で見つからない問題への補完）。(3) 実装側の乱数による差分テスト（いまは例の実装が自前で持つ）を、仕様から作れる。
- 費用: 中。評価器（`trace` が使う）に、いまの状態から「有効な action と引数」を数え上げる関数が要る（`check deadlock` や `testgen` の reject が似たことをしているので、再利用できる見込み）。引数の範囲は有界の原子なので、乱択は一様。
- 危険:
  - 反例の意味: 見つからなくても「ない」とは言えない。結果に `complete: false` と、試した実行の数・長さ・seed を必ず出す（CLAUDE.md の「どこまで調べたか」）。
  - 乱数の再現性: Rust 側の乱数の生成器の版に依存する。seed が版をまたいで再現するかの方針が要る。
  - `init` の状態の選び方（init を満たす状態を SAT で選ぶか、評価器で作れるか）。構造の `fact` が絡むとき、有効な状態を乱択で作るのは難しい。**まず SAT で 1 つ初期状態を選び、そこから先を乱択**が現実的（[案]）。
  - 時相の性質は見られない（Quint の simulator と同じ制約）。
- 優先度の見立て: **高**（実装との差分テストと、大きなスコープでの早い反例の両方に効く）。

### B3. 決まった手順のテスト（`run` に相当する手順の構文）

- できること: 「この action 列は通る」「この状態で、この操作は拒まれる」を、仕様の中に書く。Quint の `(init).then(a).then(b).expect(P)`・`.fail()` に相当。uso800 の案: `scenario S { init; pay[o1]; ship[o1]; expect o1.status = Shipped; not cancel[o1] }` のような形（文法は決めない）。
- 効き方: **仕様の嘘を見つける**（意図した手順が本当に通るか、拒まれるべきものが拒まれるか。Alloy の `example` と `test expect` の action 版）。実装のテストとしても、手順を `testgen` の accept / reject と同じ形（ログ JSON）で出せる。Lean への書き出しは、有限のトレースの命題として書ける見込み（所見）。
- 費用: 中。構文・型検査・評価（`trace` の評価器を使うので、原子の名前の束縛が要る）。手順の引数は具体的な原子を名指しする必要があり、`sig` の `one sig` や `example` の束縛とのつなぎ方を決める。
- 危険: 構文を足すので、[決定] の `test expect`・`example`（X01）と役割が重なる。`test expect` を拡張するだけで済むか（action 列を条件にする）を検討したい。Quint の `run` は値の世界なので、原子の名前の導入が uso800 では本質的に違う。
- 優先度の見立て: **中**（有用だが、`trace` に JSON のログを渡せば同じことはすでにできる。構文の価値は、仕様と手順を 1 つのファイルに置けること）。

### B4. 観測（observation）と到達の数え方

- できること: `observation OrderShipped { some o: Order | o.status = Shipped }` のような「見たい状態」の宣言と、`check`・`simulate` で「到達できたか」「何本中何本で」を出す。到達できなければ「仕様が空かもしれない」と警告する。
- 効き方: **仕様の嘘（vacuous）の検出**。不変条件が成り立つのは、そもそもそこに行けないからかもしれない。Round 12 の調査（LLM が空の仕様を書く問題）への対策になる（09 章）。X03（デッドロック検査）に近い。
- 費用: 小〜中。有界の検査では `run` で 1 件探すだけ（到達の有無）。数える機能は B2 の上に作る。
- 危険: 名前（`observation` という予約語を増やす。`run` との関係）。到達の割合は乱択の方式に依存するので、数字の意味を「このシミュレーションの中で」と限定して書く必要がある。
- 優先度の見立て: **中**（B2 とセットなら効く。単独では `run` で足りる）。

### B5. 「どの不変条件が破れたか」の一覧と seed の出力（小さい改善）

- できること: `check` で複数の `invariant` を一度に調べ、破れたものを全部出す（Quint v0.25.1）。再現のための seed・コマンドを結果に入れる（B2 の後）。
- 効き方: AI が仕様を直す往復で情報が増える。uso800 の MCP の結果はすでに細かいので、効きは小。
- 費用: 小。危険: 小。優先度: **低**。いまの出力との重複を確かめてから。

### B6. 実装側の Driver の雛形（Quint Connect に相当する、言語ごとの小さなライブラリ）

- できること: `uso800 testgen` のケース JSON を読み、実装の `step` を呼び、状態を仕様の形に直して `trace` に渡す、Rust と TypeScript の薄い雛形。Quint Connect の `Driver`・`State` の分け方を参考にする（コードは写さない）。
- 効き方: 「実装とのずれを探す」の**導入の手間**を減らす。いまは手引き（`docs/guide/implementation-testing.md`）と例（`examples/order-impl`・`order-impl-ts`）で、利用者が書く。
- 費用: 中〜大（言語ごとの保守）。危険: 保守・版。利用者が少ないうちは例で足りる。
- 優先度の見立て: **低**（例を磨くほうが先）。

### B7. 外部の検査器（Apalache・TLC）への書き出し

- 書き出しの案は 5 章に載せるが、優先度は**低**。理由は 6 章。

### 上位 5 件の並べ方（見立て）

1. B1 ITF との相互変換（高）
2. B2 ランダムなシミュレーション（高）
3. B3 決まった手順のテスト（中）
4. B4 観測と到達の数え方（中）
5. B5 破れた不変条件の一覧と seed（低だが小さい）

組み合わせ: B1 + B2 で「Quint のトレースを `trace` に渡す」と「uso800 で長い実行を作って Quint 系の道具で見る」の両方が通る。B2 の乱択で作った実行を `trace` で自己検査する形にすれば、`testgen` と同じ「出す前の自己検査」（conformance.md 4 章）が使える。

## 6. 足さないほうがよいもの（理由つき）

| 項目 | 理由 |
|---|---|
| Quint の構文・型（和型・マップ・無限の整数）の取り込み | 関係論理と有界の原子という設計の軸が崩れる。値の世界は別の言語（Quint）に任せて、ITF で橋をかけるほうが小さい |
| `UNCHANGED` を書かせない `all { }` の並行合成 | uso800 はすでに行単位のフレーム規則（[決定]、grammar 3.6）。意味が違うので混ぜると、仕様の読み方が二重になる |
| Apalache・TLC への書き出し・呼び出し | 値の世界への翻訳が重い。Java 21 以上など外部の依存が増える（文書で確認）。uso800 は Java に依存しない方針（CLAUDE.md）。必要なら ITF（B1）で結果だけ受ける |
| 効果（effect）システム | action が読み書きする変数の検査。uso800 は関係の更新とフレーム規則で、同じ種類の間違い（書き忘れ）を `unchanged` 相当で直接扱う。診断の追加で足りるかは別に検討 |
| LSP・VS Code の拡張 | 費用が大きい。ブラウザ・CLI・MCP・プラグインがすでにある |
| Choreo 相当の枠組み | 分散プロトコルのライブラリ。uso800 の「並行のログ」（conformance.md 9 章）と用途が違う。需要の確認が先 |
| 第三者の Quint Connect 移植（TypeScript・Elixir など）との直接の連携 | 公式ではなく、中身は未確認。B1 の ITF を通せば足りる |
| `--witnesses` の個別の取り込み | Quint 自身が非推奨にした（v0.34.0）。B4 の観測で置き換える |

## 7. 出典（確認したこと）

- Quint の README https://github.com/informalsystems/quint : 機能（型・効果・LSP・REPL・シミュレーター・Apalache）、ライセンス Apache-2.0、関連道具の名前（Quint LLM Kit、Quint Connect、Trace Explorer、Agent Skills）。リリースの欄は空で読めなかった
- 変更履歴 https://github.com/informalsystems/quint/blob/main/CHANGELOG.md : v0.19〜v0.34.0 の変更（3.4 の各項目）。版の日付は要約から。2026 年の版の日付は取得した要約のまま（原文の再確認は未実施）
- 言語マニュアル https://quint.sh/docs/lang : 型・定義の種類・`nondet`・`any`/`all`・モジュール・run の構文・時相の演算子。`quint test`・`maxSamples` は載っていない
- Checking properties https://quint.sh/docs/checking-properties : `invariant`・`--invariants`・`observation`・出力の形・`--inductive-invariant`。`--witnesses`・`test` は載っていない
- Model checkers https://quint.sh/docs/model-checkers : Apalache と TLC の違い、有界性、`--max-steps` 既定 10。`--init`・`--step`・Java は載っていない
- CLI manual https://quint.sh/docs/quint : 各コマンドとオプション。`lint`・`indent` は未実装と書かれている。`run` の説明が「最短の違反を探す」で、simulator の文書と食い違う
- Simulator https://quint.sh/docs/simulator : 不変条件のみ・反例は最短とは限らない・seed。乱択の方式（`any` の選び方・既定の標本数）は載っていない（未確認）
- Model-based testing https://quint.sh/docs/model-based-testing : `--mbt`・`mbt::actionTaken`・`mbt::nondetPicks`・Quint Connect（2025 年 12 月）・トレースの検証は「予定」
- Choreo https://quint.sh/docs/choreo : 目的・message soup・listener・例。成熟度・トレースは載っていない
- ITF の仕様（Apalache ADR-015） https://apalache-mc.org/docs/adr/015adr-trace.html : 3.3 の表
- quint-connect https://github.com/informalsystems/quint-connect と https://docs.rs/crate/quint-connect/latest/source/README.md : Apache-2.0、0.1.2、`Driver`・`State`、`QUINT_SEED`・`QUINT_VERBOSE`、Rust 1.70 以上。GitHub の画面では公開された版は表示されなかった（crate は docs.rs にある）
- itf-rs https://github.com/informalsystems/itf-rs : Apache-2.0、serde で ITF を読む、API は変わりうる
- Web 検索（Quint Connect・LLM Kit・第三者の移植）: ブログ https://quint-lang.org/posts/quint_connect 、https://quint-lang.org/posts/llm_era（検索結果の見出しと要約のみ。本文は取得していない）。第三者の移植（`@firfi/quint-connect` など）と LLM Kit の中身は**未確認**
- uso800 側: CLAUDE.md、docs/decisions.md（Round 17）、docs/traceability.html（X01〜X18）、docs/spec/conformance.md（1・4 章）、docs/spec/grammar.md（3.6・13〜18 章）、docs/guide/implementation-testing.md、docs/research/01・03・09

### 未確認（確かめられなかったこと）

- Quint の `run`（simulator）の乱択の方式（`any` の選び方、既定の標本数の扱い）、反例が最短かどうか（文書が食い違う）
- 「トレースの検証」（実装のログをモデルで検査）の道具が実在するか。MBT の文書は「予定」、ブログは「作業中」としか書いていない
- Quint LLM Kit・Agent Skills の中身。第三者の移植の品質・保守
- ITF の現行の実際の出力と ADR-015 の差（`#meta` の書式など）、Apalache の現行版の要件の細部
- 2026 年の CHANGELOG の日付の再確認（要約で得たもの）
- Quint を使う実装の利用者が uso800 の想定する人の中にどれだけいるか（需要。人に確認したい）
