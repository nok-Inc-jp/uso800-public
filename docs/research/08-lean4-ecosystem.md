# 08. Lean 4 の道具立て（設計 Round 12）

調査日: 2026-11-23。Web 検索と、公式ドキュメント（Lean Language Reference、Lean API docs）・GitHub README・Reservoir・論文（arXiv）・Lean Zulip アーカイブの取得結果で確認。
確認できなかったことは「未確認」と書く。Lean の最新安定版は 4.36.0（2026-11-16）。ドキュメントの版は 4.36.0 を見ているが、個々の機能がどの版で入ったかは確かめていない。
GitHub の最終コミット日・リリース日は取得できないページがあった。メンテ状況は README・Reservoir・論文の日付で判断している。
Zulip は一次情報ではなく開発者の発言。そのため「そう言われている」の水準で扱う。

目的は「uso800 を Lean 4 と組み合わせ、形式検証で実装の矛盾を洗い出すライブラリにする」ための根拠集め。
この文書は Lean 4 側の道具立てだけを扱う。uso800 側の話は 1 章の表と最後の「uso800 への示唆」に限る。

## 1. 「反例を探す／自動で証明する」道具の現状

### 1.1 比較表

| 道具 | 何をするか | 反例が出るか | 探索の性質 | 信頼の根 | uso800 との距離 |
|---|---|---|---|---|---|
| `plausible`（旧 Mathlib の `slim_check`） | 命題に対するランダムテスト。`plausible` tactic と `Testable.check`。縮小（shrink）あり | 出る（見つかれば） | ランダム標本。網羅しない。有限モデル探索ではない | 反例の確認は評価（`decide` 相当）。「見つからない」は何も保証しない | 補完関係。uso800 の反例を `plausible` の再現入力にもできる |
| `decide` | `Decidable` インスタンスを評価して証明。`Fin n` や有限型の `∀` で総当たり | 偽なら失敗（反例の表示は限定的） | 総当たり。カーネルで評価するので遅い | Lean カーネルのみ | 小さい領域の最終確認に使える |
| `native_decide` | `decide` をコンパイル済みコードで評価 | 同上 | 総当たり、速い | `Lean.ofReduceBool`（コンパイラを信頼の根に加える） | 速さと引き換えに信頼が増える |
| `bv_decide` | `BitVec`/`Bool` のゴールをビットブラスト → CNF → CaDiCaL → LRAT 証明を Lean 内の検査器で確認 | 出る（SAT のとき反例を提示） | SAT による完全探索（ビット幅は有限） | `Lean.ofReduceBool`。SAT ソルバー自体は信頼しない | 構造が uso800 とほぼ同じ（CNF → SAT）。ただし対象は BitVec |
| `omega` | 線形整数算術（`Int`/`Nat`）の決定手続き | 失敗時に反例候補を出す（Zulip の発言。全制約で健全とは限らない） | 決定手続き | カーネル（証明項を出す） | 数の制約の補助 |
| `grind` | SMT 風（合同閉包・E-matching・場合分け・整数/環のソルバー）。証明項を出す | 本ページでは未確認 | 組合せ爆発する探索は想定外（公式が明記） | カーネル | 有限モデル探索の代わりにはならない |
| `simp` | 書き換えによる単純化 | なし | 書き換え | カーネル | 前処理 |
| Aesop | ルールに基づく証明探索の枠組み | なし | 探索 | カーネル | 補助 |
| Duper | 高階の重ね合わせ（superposition）による自動証明と、証明の再構成 | なし | 一階〜高階の自動証明 | カーネル | 補助 |
| lean-auto | Lean のゴールを外部の ATP/SMT 向けに変換する層 | 外部ソルバー次第 | 変換（単相化など） | 再構成する側に依存 | 変換層の先例 |
| lean-smt | ゴールを cvc5 に送り、証明を Lean で再生 | なし（unsat の証明再構成が主） | SMT | カーネル（再構成できた範囲） | SMT 連携の先例 |
| Blaster（IOG） | 最適化後に Z3 へ送る。`#bmc`（有界）、`#kind`（k-帰納法） | 出る | 有界・SMT | 証明は再構成しない（`admit` で閉じる） | 有界検査として最も近い |
| Veil | 状態遷移系の検証。`#check_invariants`、`sat trace`/`unsat trace`（BMC）、`#model_check` | 出る | SMT と明示状態の両方 | 設定による（5 章参照） | 目的は重なる部分が大きい（1.8 節） |
| Lean Disprove（2026） | 反例探索のコマンド。決定手続き・有限列挙・ランダム・外部スクリプトを順に試し、カーネル検査を通ったものだけ REFUTED | 出る | 有界の多段探索 | カーネル（外部の証拠は Lean に持ち上げて検査） | 「外部の反例をカーネルで確かめる」設計が参考 |

### 1.2 plausible

- 何か: 「A property testing framework for Lean 4 that integrates into the tactic framework」（README）。Apache-2.0。`plausible` tactic、または `#eval Plausible.Testable.check` で `∀` の命題を試す。
- 反例が見つかると縮小（shrink）して表示する。自作の型には `Repr` と `SampleableExt`（または `Arbitrary`）、`Shrinkable` が要る。代数的データ型には `deriving Arbitrary` がある。
- 限界: ランダム標本であり、有限モデル探索ではない。述語が決定可能でなければ反例を評価できない（Zulip の Eric Wieser の指摘、2024-10）。
- 経緯: Mathlib の `slim_check` から別リポジトリへ移された（Zulip で Henrik Böving が 2024-10-13 に移動を開始）。現行 Mathlib に `slim_check` が残っているかは未確認。
- Zulip（2024-07）で Kim Morrison が「SlimCheck はもっと良くできる。基本的な型の生成器が足りない」と述べている。QuickChick のような生成器の自動導出は提案段階だった（Mike Hicks、2024-10）。その後の `chamelean`（mwhicks1）が検索結果に出たが、中身は未確認。
- README に限界の一覧は無い。版・リリースも無い（Releases が空）。

### 1.3 decide / native_decide と有限型

- `decide` は `Decidable` インスタンスを評価する。`Fin n` や `Fintype` 上の `∀`/`∃` は総当たりで決められる。ただしカーネルでの評価なので、領域が大きいと実用にならない。
- `native_decide` は評価をコンパイル済みコードで行い、結果を `Lean.ofReduceBool` で受ける。Zulip（Mario Carneiro）の説明では、`native_decide` は `ofReduceBool` の薄いラッパー。この公理が入るのでコンパイラが信頼の根に加わる。
- Lean 公式の tactic リファレンスの該当節は、取得できた範囲では `decide`/`native_decide` の説明に届いていない（未確認）。上の記述は Zulip と API docs の間接的な確認による。
- 総当たりは Alloy の「小さいスコープ仮説」と同じ発想だが、探索を SAT に任せない点が違う。uso800 は SAT で探索の枝刈りをしている。

### 1.4 bv_decide（LeanSAT → Lean 本体 `Std.Tactic.BVDecide`）

API docs（`Lean.Elab.Tactic.BVDecide`）から確認できたこと。

- 3 つの tactic: `bv_decide`（SAT ソルバーを呼ぶ）、`bv_check file.lrat`（保存した LRAT を読む。ソルバー無しで検査できる）、`bv_decide?`（`bv_decide` を `bv_check` に書き換える code action）。`bv_normalize` は前処理だけ。
- 流れ: ゴールをビットブラストして CNF にし、CaDiCaL に渡す。SAT なら反例を示して止まる。UNSAT なら LRAT 証明を受け取り、Lean で書かれた LRAT 検査器（健全性の証明つき）で確認する。前処理とビットブラストの証明とつないで元のゴールを示す。
- CaDiCaL の探し方（docs の記述どおり）: `sat.solver` オプション → `lean` 実行ファイルの隣の `cadical` → PATH 上の `cadical`。つまり **CaDiCaL は別プロセスのバイナリ**として呼ばれ、FFI ではない。Lean の配布物に同梱されているかどうかは docs に明記がなく、Lean 4.12 のリリースノートも取得できなかったため、同梱の詳細は未確認。
- オプション: `sat.timeout`（既定 10 秒）、`sat.trimProofs`（既定 true）、`sat.binaryProofs`（既定 true）、`debug.skipKernelTC`（true にすると LRAT 検査を飛ばしソルバーを信頼する）。
- 信頼の根: docs は「proof by reflection と、コンパイル済み検査の結果を公理として加える」と書いている。Lean 4.12.0 のリリースノートの要約と Zulip は `Lean.ofReduceBool` を名指ししている。つまり Lean のコンパイラが信頼の根に入る。SAT ソルバーの正しさは信頼しなくてよい（LRAT 検査器が確かめる）。
- 対象は `BitVec` と `Bool`。関係論理や集合は直接は扱えない。

uso800 にとっての意味は大きい。uso800 も「CNF を作って SAT に投げ、結果を別の仕組みで確かめる」。`bv_decide` と同じ形をしている。違いは、`bv_decide` が証明（LRAT）を Lean に返す点。uso800 が SAT 証明（DRAT/LRAT）を出せれば、同じ検査器の考え方が使える。ただし LRAT を Lean に取り込むのは `bv_decide` の内部 API に依存する（公開 API かどうかは未確認）。

### 1.5 grind / omega / simp

- `grind`: SMT ソルバーに着想を得た tactic。合同閉包、制約伝播、E-matching、案内付きの場合分け、衛星ソルバー（線形整数算術 CutSAT、可換環/体）で構成される。証明項を出す。`Fin n` の折り返し算術を使える。
- 公式ページは「`grind` は探索空間が組合せ的に爆発するゴールのためには設計されていない」と明記している。大きな鳩の巣原理、グラフ彩色、大きな数独は不向き。ビット水準や純ブール問題は `bv_decide` を勧めている。
- 反例の報告については、取得した節に記述が無かった（未確認）。
- `omega`: 線形整数算術。Zulip（Henrik Böving、2024-07）は「`omega` と LeanSAT も反例を出せるが、あらゆる制約で健全というわけではない」と述べた。
- `simp`: 書き換え。前処理に使う。

### 1.6 Aesop / Duper / lean-auto / lean-smt

- LeanHammer（CMU、arXiv 2506.07477）の構成: 前提選択（LeanPremise）→ lean-auto が外部 ATP へ翻訳 → Duper が証明を再構成 → Aesop が証明探索層。`hammer` tactic で呼ぶ。評価では、既存の前提選択より 21% 多くのゴールを解いたと報告している（論文の主張）。
- lean-auto（arXiv 2505.14929）: Lean 4 から ATP への翻訳が主目的。自分では証明探索しない。
- lean-smt（ufmg-smite、Apache-2.0、README は beta と記載）:
  - cvc5 に **Lean の FFI で**つないでいる（論文）。cvc5 に Lean 向けの API を追加した、と論文にある。別プロセスの呼び出しではない。
  - cvc5 の証明は CPC 形式（662 超の規則）。lean-smt は約 200 規則（約 30%）に対応し、Lean の定理（163 規則）、専用 tactic（37 規則）、検証済みの reflection（5 規則）で再構成する。再構成できない段階は利用者が手で埋める。
  - 理論は UF、線形整数/実数算術（量化子つき）。ビットベクタは実験的（README）。
  - 評価: Sledgehammer 由来の 5,000 問のうち 2,868 問を解いて証明まで通した。SMT-LIB の対応範囲では 21,595 問中 15,271 問（71%）の証明を検査できた（Ethos は 98%）。
  - 導入は `lakefile` の `require smt from git ...`。cvc5 の入手・ビルド方法は README からは読み取れなかった（未確認）。
  - 2026-01 の論文 querysmt（Clune ら、arXiv 2601.14495）は、cvc5 のヒントで既存の Lean 自動化を動かす方式（ステップ再生ではない）。
- Blaster（IOG）: Z3 を**外部プロセス**として呼ぶ。Lean v4.24.0 対応と記載。解けても証明は再構成せず `admit` で閉じる。つまり反例探索には使えるが、証明を信頼の根にはできない。

### 1.7 Isabelle の Nitpick に当たるものは Lean 4 にあるか

- Nitpick（Blanchette・Nipkow、ITP 2010）は、高階論理の予想の否定の有限モデルを、関係論理の有限モデル探索器 **Kodkod** で探す。Kodkod は Alloy の下回りでもあり、uso800 の設計と同じ系統。高階の量化子は skolem 化するか k 要素のベクトルに置き換え、無限型は有限部分集合で近似し、帰納的述語は有界に展開する（論文）。
- Lean 4 では 2024-07 の Zulip で「Nitpick 式のツールは知る限り存在しない」（Henrik Böving）、「誰も作っていないように見える」（Jannis Limperg）という回答だった。2024-10 時点でも状況は同じ。
- 2026 年の検索結果にも、Nitpick 相当の確立した有限モデル探索器は出てこなかった。近いものは次のとおり。
  - Lean Disprove（ICML 2026 の発表）: 有限列挙・ランダム・SAT/SMT スクリプトを段階的に試し、カーネル検査を通ったものだけを REFUTED とする。有限モデル探索器と説明されてはいない。
  - Blaster の `#bmc`: 状態機械の有界検査。
  - Veil の `sat trace`/`#model_check`: 遷移系に限定した検査。
  - 2026 年の別論文（検索結果の要約）が「Lean 4 には nitpick の類似物がない」と述べているが、論文そのものは確認していない（未確認）。
- 結論: **「関係論理の有限モデル探索を、一般の Lean の命題（Prop）に対して行う道具」は、確認できた範囲では空いている**。ただし、これは「確認できなかった」であって「存在しないと証明した」ではない。2026 年の新しい Zulip の議論や未登録のパッケージは見落としている可能性がある。
- 空いている理由の推測（根拠は薄い）: Nitpick が使う Kodkod は JVM 上にあり、Lean から使うには SAT 化の層を自前で持つ必要がある。uso800 はこの層をすでに持っている。

### 1.8 Veil（Lean 4 の状態遷移系の検証フレームワーク）

確認できたこと。

- 論文: Pîrlea, Gladshtein, Kinsbruner, Zhao, Sergey「Veil: A Framework for Automated and Interactive Verification of Transition Systems」、CAV 2025。リポジトリ verse-lab/veil、Apache-2.0。現在は Veil 2.0 で、README は「安全性と活性（liveness）の specify・implement・model-check・prove」を掲げる。POPL 2026 でチュートリアルがあった。
- 仕様の書き方: 状態（relation/function/individual、未解釈の sort）、action（require/ensure、非決定的な値 `*`）、invariant/safety。**Alloy・Ivy・mypyvy に着想を得た一階論理ベース**だと論文に書かれている。
- 検証の流れ: DSL から一階論理の検証条件を作り、SMT で自動に解く。lean-auto または lean-smt で Lean のゴールを SMT に変換し、**cvc5 または Z3**で解く。既定は 1 クエリ 5 秒のタイムアウトで、片方が解けなければもう片方を試す。
- 自動化が失敗したら、Lean の通常の tactic で対話的に証明する（高階が要る性質もここで扱える）。`solve_clause` は SMT で閉じるか、偽なら最小化したモデルを反例として出し、unknown なら返す。
- 有界検査: `sat trace {...}` は「この action 列が実行可能か」を、`unsat trace` は「この列が起こり得ない」ことを SMT の BMC（`bmc_sat`/`bmc` tactic）で調べる。実行が空虚でないことの確認に使う。
- 検証条件の生成器は、仕様言語の意味論に対して**健全性が証明されている**（"foundational"）。
- README の `#model_check`（明示状態）、`#temporal_check`（時相性質）、`#simulate`、`#updr`（不変条件の合成）を確認。記号的モデル検査の詳細は README にない（未確認）。
- 脚注: Lean-SMT による証明再構成は Veil では**既定でオフ**（論文 2.4 節の脚注）。つまり SMT の「成功」はソルバーを信頼した結果になる。
- Lean 版は `lean-toolchain` の指定による。README に版の記載は無く未確認。Windows は WSL2 のみ（README）。
- スケール: README は 2,033 コミット・star 437。最終コミット日は未確認。

uso800 との関係。

| 観点 | Veil | uso800 |
|---|---|---|
| 目的 | 分散プロトコルなどの遷移系の安全性・活性の検証 | 仕様の矛盾・反例の発見 |
| 論理 | 一階論理（決定可能な断片を狙う）。Lean 内なので高階も可 | 関係論理（Alloy 系）。推移閉包を含む |
| 探索 | SMT（cvc5/Z3）、明示状態のモデル検査 | 有界スコープ + SAT |
| 結果 | 成功/失敗/unknown と最小化したモデル | 反例 JSON（どこまで調べたかを必ず付ける） |
| 実装との接続 | Lean の中で実装を書く（`implementing` を掲げる）。Rust などの外部実装との接続は未確認 | 言語非依存の反例 JSON と MCP |
| 証明 | 必要なら Lean で対話的に証明できる | 証明は出さない（有界検査） |

重なるのは「状態と遷移を書いて、不変条件の反例を探す」部分。違うのは、Veil は **Lean の中に閉じる**ことと、uso800 は **Lean の外の実装・仕様**を対象にできることと、関係論理（推移閉包・集合演算）を第一級で持つこと。
Veil の `sat trace` と uso800 の `run` は近い。Veil に関係論理の有界検査（推移閉包）が入っているかは未確認。

出典:
- https://lean-lang.org/doc/api/Lean/Elab/Tactic/BVDecide.html
- https://lean-lang.org/doc/reference/4.36.0/The--grind--tactic/
- https://github.com/leanprover-community/plausible
- https://leanprover-community.github.io/archive/stream/270676-lean4/topic/Model.20finding.2FAutomatic.20counter.20example.20generation.20in.20Lean.html
- https://leanprover-community.github.io/archive/stream/270676-lean4/topic/ofReduceBool.20and.20all.20that.html
- https://arxiv.org/html/2505.15796v1 （lean-smt）
- https://arxiv.org/abs/2601.14495 （querysmt）
- https://arxiv.org/pdf/2506.07477 （LeanHammer）、https://arxiv.org/pdf/2505.14929 （lean-auto）
- https://github.com/ufmg-smite/lean-smt
- https://reservoir.lean-lang.org/@input-output-hk/Blaster
- https://icml.cc/virtual/2026/82610 （Lean Disprove）
- https://github.com/verse-lab/veil 、https://ilyasergey.net/assets/pdf/papers/veil-cav25.pdf
- https://www21.in.tum.de/~nipkow/pubs/itp10.pdf （Nitpick）

## 2. Lean 4 から外部のプログラム・ライブラリを使う方法

### 2.1 比較表

| 方法 | 実例 | 長所 | 短所 |
|---|---|---|---|
| 外部プロセス（`IO.Process`） | `bv_decide` の CaDiCaL、Blaster の Z3 | 実装が単純。クラッシュが Lean に波及しない。ソルバーを差し替えやすい | プロセス起動の費用。バイナリの入手と版合わせが利用者の負担 |
| FFI（`@[extern]` + C ABI） | lean-smt の cvc5（Lean 向け API を追加）、lean-cvc5 | 呼び出しが速い。オブジェクトを直接渡せる | ビルドが難しい。Lean のオブジェクト表現・参照カウントに依存。公式は「不安定」と明記 |
| 自前の直列化（JSON など）で別プロセスと通信 | Zulip で Chase Norman が JSON over stdio、Arthur Paulino がバイト列の自前プロトコルを推奨 | Lean の内部表現に依存しない | 仕様を自分で決める |
| Rust が Lean を呼ぶ側 | lean-rs クレート（Rust から Lean のコンパイル済みライブラリを呼ぶ） | Rust 側のアプリに Lean を組み込める | 向きが逆。uso800 を Lean から使う用途とは別 |

### 2.2 外部プロセスの呼び出し

- `IO.Process`（`IO.Process.output`/`spawn`）で呼ぶのが基本。Lean の標準 API であることは知られているが、今回のページ取得では API docs そのものを確認していない（未確認）。実例の確認は次の 2 つ。
  - `bv_decide`: `sat.solver` で名前かパスを指定し、既定は `lean` の隣の `cadical`、次に PATH。結果は LRAT ファイル（既定はバイナリ形式）で受ける。`bv_check` で LRAT を保存・再利用できる。
  - Blaster: 最適化したゴールを SMT-LIB にして Z3 を外部プロセスで呼ぶ。
- tactic や `#command` の中から外部プロセスを呼んでよい。`#eval` でも tactic でも `IO` を使える（`#reduce` だけはカーネル評価に依存するため例外。Zulip の Henrik Böving の説明）。
- 失敗時の扱い（タイムアウト、バイナリが見つからない）を `bv_decide` は `sat.timeout` で扱っている。uso800 も「どこまで調べたか」を返す設計なので、タイムアウトを結果に含める形が自然。

### 2.3 FFI

- 公式リファレンス（4.36.0）の記述: `@[extern]` で C のシンボルに束縛、`@[export]` で Lean の定数を C に公開する。型の対応は `UInt8`〜`UInt64`・`USize` が固定幅整数、`Char` が `uint32_t`、`Float` が `double`、`Nat`/`Int` は `lean_object *`。`lean_object *` の引数は既定で**所有**（呼ぶ側が消費するか `lean_dec` する）、`@&` で借用。モジュールの初期化子 `initialize_<package>_<Module>` を先に呼ぶ必要がある。
- 公式は「このインターフェースは内部用で、不安定とみなすべき」と明記している。複合構造体は値渡しできない。
- `#eval` から `extern` 実装を呼ぶには、モジュールを共有ライブラリにしてロードする必要がある。Lake の `precompileModules` が自動化する。エディタ上の `#eval` では動かず、コンパイル済みバイナリでは動く、という事例が Zulip にある。
- リファレンスの該当ページに `leanc` でのリンクや Lake の `extern_lib` の説明は無かった（Lake 側は別ページ。確認した範囲では `extern_lib` を「静的ライブラリ・ターゲットとして、そのパッケージと依存先のバイナリにリンクされる」と説明する記述まで）。

### 2.4 Rust との FFI の実例

- 実例は「あるが、整備されていない」。
  - Zulip（2022-12 と 2025-01）で Henrik Böving は「Rust は C ABI を公開できるので C++ 層（cxx）は不要。`lean_object` を引数にして普通の C FFI として呼べる」と述べた。
  - テンプレート: yatima-inc/RustFFI.lean（Reservoir では lurk-lab/RustFFI.lean として表示）。Lake の FFI 例を基にしている。固定された toolchain は `nightly-2022-12-08`、例は `1 + 2` だけ。Arthur Paulino は 2025-01 に「最後のコミットが 2 年前。flaky で highly experimental」と述べた。
  - `lean4_sys` クレート（docs.rs、1 リリース）の例に、Lake の `extern_lib` から `buildCargo` で Rust をビルドする記述がある。実在する最も近い例だが、成熟度は未確認。
  - lean-rs クレート（0.1.x〜0.10.x の多数のリリース）は、**Rust が Lean を呼ぶ**向き。ビルド補助 `lean-toolchain`（Lake のビルド、リンク、rpath）と `lean-rs-worker`（ワーカープロセスで隔離）がある。向きは逆だが、リンクの落とし穴の実例として参考になる。MIT/Apache-2.0。
- 落とし穴（Zulip の報告）:
  - staticlib を `leanc` でリンクするとシステムのシンボルが足りない（`pthread_atfork` の未定義、`-lstdc++` が要る）。
  - 共有ライブラリで使う場合は crate-type を `cdylib` にし、Lake 側も shared に変える。`--load-dynlib` は Rust 側の依存を引き込まないことがある。
  - `extern_lib` のパスは、依存パッケージとして使われるとずれる。`pkg.dir` を使うのが定石。
  - macOS では `libc++.1.dylib` が見つからず `install_name_tool` で直した例がある。
  - 文字列を渡したときのセグフォルトの未解決の報告（2023）がある。
- これらは WASM とも相性が悪い（cvc5 や CaDiCaL と同じ問題）。uso800 の標準は純 Rust の BatSat で WASM でも動くが、Lean 側から FFI で呼ぶ経路は native 限定になる。

### 2.5 Lake パッケージとして配る・外部バイナリの扱い

- Lake の `require ... from git` が基本。Reservoir（reservoir.lean-lang.org）はパッケージ索引で、`[[require]] name/scope/rev` の形で参照できる（lean-smt の README の導入例）。
- `extern_lib` は、非 Lean の静的ライブラリのターゲットを、パッケージと依存先のバイナリにリンクする。複数の `extern_lib` の宣言順は制御できず、互いに依存させられない（Zulip）。回避策は `moreLinkArgs` で手動リンク。
- `precompileModules := true` で各モジュールをネイティブ共有ライブラリにする。ただし `.so` を `extern_lib` が見つけない問題が報告されている。
- 外部バイナリの同梱: 2025-01 の Zulip で「`lake upload` にタグを付けると `.lake/build` を GitHub リリースの成果物としてアップロードできる」との回答があった。**Reservoir 自身がバイナリをホストするか、`lake build` 時に自動で取得されるかは未確認**。古い可能性がある。
- 外部バイナリ（CaDiCaL や Z3）の取り方で確認できた実例: `bv_decide` は `lean` の隣の `cadical` を使う（Lean の配布側の責任）。Blaster は Z3 を利用者がビルドする前提（v5.4.0 のタグ、README に矛盾あり）。lean-smt は cvc5 の入手方法が README から読めなかった。**「Reservoir 経由で外部バイナリを自動取得する決まった作法」は確認できなかった**。
- uso800 の場合の選択肢（確認できた範囲からの整理）:
  1. 利用者が `uso800` バイナリを PATH に入れる（`cadical` と同じ扱い）。Lean 側は `IO.Process` で呼ぶ。
  2. GitHub リリースに各 OS 向けのバイナリを置き、Lake の `post_update` フックなどで取得する（実例は未確認）。
  3. Rust staticlib を `extern_lib` で `cargo` ビルドする（`lean4_sys` の例の方式。上記の落とし穴がある）。

### 2.6 Lean の中で JSON を読む

- `Lean.Data.Json`（`import Lean.Data.Json`）に、`Lean.Json.parse : String → Except String Json`、`ToJson`/`FromJson` クラス（`deriving ToJson, FromJson` が使える）、`fromJson?` がある。構造体の自動導出で、反例 JSON を Lean の型に読める。
- 空文字列は `Json.parse` が失敗する、などの細かい振る舞いは Zulip の報告ベース。大きな JSON での速度は未確認。
- uso800 の反例 JSON（`docs/spec/counterexample-json.md`）を Lean の `structure` に `deriving FromJson` で対応させる設計は成り立つ。数値の扱い（`JsonNumber` は十進の仮数と指数）や、`null` を許す省略可能なフィールドの扱いは、実装時に確かめる。

出典:
- https://lean-lang.org/doc/reference/4.36.0/Run-Time-Code/Foreign-Function-Interface/
- https://github.com/leanprover/lean4/blob/master/doc/dev/ffi.md （本文は Language Reference へ移動済み）
- https://leanprover-community.github.io/archive/stream/270676-lean4/topic/FFI.20to.20Rust.2FC.2B.2B.html
- https://leanprover-community.github.io/archive/stream/270676-lean4/topic/Lake.2BAlloy.3A.20Using.20external.20C.20library.html
- https://leanprover-community.github.io/archive/stream/270676-lean4/topic/Lake.20shipping.20pre-compiled.20binaries.3F.html
- https://docs.rs/crate/lean4_sys/0.1.0
- https://docs.rs/crate/lean-rs/0.1.3
- https://reservoir.lean-lang.org/@lurk-lab/RustFFI.lean
- https://lean-lang.org/doc/api/Lean/Data/Json/FromToJson.html
- https://leanprover-cookbook.github.io/lean-metaprogramming-recipes/Data-Structures/JSON/

## 3. Lean 4 で「実装」を書いて検証する実例

### 3.1 AWS Cedar（verification-guided development）

論文「How We Built Cedar: A Verification-Guided Approach」（arXiv 2407.01688、2024）と Lean FRO のユースケースページで確認。

流れ:
1. Cedar（認可ポリシー言語）の**実行可能で読める Lean のモデル**を書き、性質を機械的に証明する（forbid が permit に勝つ、既定は拒否、検証器の健全性、停止性 など）。
2. 本番の実装は Rust で書く。**差分ランダムテスト（DRT）**で Rust と Lean モデルの出力が一致するか確かめる。
3. モデルに対応物がない部分（パーサなど）と、まだ証明していない予想の性質は、Rust 本体に対する**性質ベーステスト（PBT）**で確かめる。
4. リリースの条件は「モデル・証明・差分テストがすべて最新であること」（Lean FRO ページの引用）。

数字（論文）:

| 項目 | 値 |
|---|---|
| Lean のモデル | 1,673 行（集合/写像 244、評価器+認可器 897、検証器 532） |
| Lean の証明 | 5,714 行（モデルの約 13.4 倍） |
| Rust の本番コード | 15,693 行（テスト 20,458、その他 31,391）。Lean モデルは Rust の約 1/10 |
| DRT | cargo-fuzz（libFuzzer）で入力を生成。型（スキーマ）に沿って、エンティティ → ポリシー → リクエストの順に生成し、ill-typed を含む生成器もある。ECS で毎日、1 対象あたり 4 vCPU・8 GB で 6 時間 |
| 実行速度 | 認可の中央値は Lean 6 µs、Rust 10 µs（論文）。別資料では 1 入力あたり Lean 5 µs、Rust 7 µs |
| ビルド | 証明の検査とモデルのコンパイルで約 3 分 |

見つかったもの:
- 証明の過程で検証器のバグが **4 件**（停止しないバグを含む。停止性の証明を作る中で見つかった。DRT では入力がほとんど生成されず見逃した）。
- DRT と PBT で **21 件**。例: Rust の IP アドレス解析パッケージのバグ（独自のパーサを書くことにした）、文字列サイズ関数が Rust と Lean で違う定義（バイト/コードポイント/書記素。機能を取りやめた）、パーサが生文字列をアンエスケープしない、フォーマッタがレコードのコメントを落とす。
- 「テストは入力の標本での一致であって、全入力での一致の証明ではない」（資料の注意書き）。

論文・ページから**読み取れなかったこと**: Lean モデルを Rust のテスト基盤から呼ぶ方式（FFI か、コンパイル済みバイナリか）。検索では `cedar-spec` の `cedar-drt` と `cedar-lean` のディレクトリが出たが、README は取得できていない（未確認）。人月・費用も報告されていない。Dafny から Lean への移植が RFC 0032 にある（2 つのモデルが共存した期間がある）。

uso800 に効く点:
- 「小さい Lean モデル（Rust の 1/10）が仕様の正本で、本番実装は別」という構図は、uso800 の `.uso` を正本とする設計と同型。
- Cedar は**実装と仕様のずれ**を、証明（4 件）と差分テスト（21 件）の二本立てで見つけた。差分テストの入力は型に沿って生成している。uso800 の有界モデル探索は、この入力生成器の代わりに「仕様を満たす／破る入力を網羅的に出す」役ができる可能性がある（推測。Cedar の資料にこの話は無い）。
- DRT は標本検査であり、uso800 の有界検査も有界。どちらも「どこまで調べたか」を結果に残すべき、という点は共通。

### 3.2 SampCert

- 「Verified Foundations for Differential Privacy」（PLDI 2025、arXiv 2412.01671）。差分プライバシーの基礎を Lean 4 で機械化（証明 12,000 行超）。離散ラプラス・ガウスのサンプラーを Lean から抽出して AWS の差分プライバシー機能で使う。
- 確認できた範囲では、SampCert 自体の実装バグを証明で見つけたという報告は無い。論文は疎ベクトル技法（Sparse Vector Technique）の既存の誤りに言及している。
- uso800 への関係は薄い（実装→仕様のずれの検出ではなく、検証済み実装の抽出）。

### 3.3 Rust を Lean に持ってくる道具

| 道具 | 内容 | 成熟度・制約 |
|---|---|---|
| Charon + Aeneas | Charon が Rust を LLBC（MIR 由来の型付き中間表現）に変換。Aeneas が LLBC から純粋関数のコードを生成。Lean/F*/Coq/HOL4 の後端 | Apache-2.0。**安全な Rust の部分集合**。unsafe・並行は未対応。ループ内の `return` や外側へ `break` なども未対応。各関数は `Result α`（ok / fail=panic / div=非停止）の関数になる。Lean と HOL4 の後端が最も成熟（README）。翻訳は ICFP 2022、借用検査の健全性は ICFP 2024 |
| Hax（Cryspen） | Rust 検証ツール。`cargo hax into lean` で `proofs/lean` に出力。新しい Lean 後端は Charon + Aeneas を使う（旧エンジンは `legacy-lean`）。Apache-2.0 | README は Lean を推奨としているが、2026-05 の Runtime Verification の体験報告（arXiv 2605.30106）は「Lean 後端は開発中で F* のほうが成熟」「Rust の意味論と抽出結果にずれがある場合が独立の分析で指摘されている」と書いている。どちらが現状に近いかは未確認 |
| lean-rs | Rust から Lean を呼ぶ（逆向き） | 2 章参照 |

- いずれも、Rust の**コードそのもの**を Lean の関数に変換して証明する流儀で、Cedar の「別モデルを書いて差分テスト」とは対になる。
- uso800 は仕様（`.uso`）側の道具なので、Rust コードを Lean に取り込む Aeneas/Hax とは競合しない。組み合わせは考えられる（Aeneas で出した関数が満たすべき性質の反例を uso800 で先に探す）が、この節の資料に裏づけはない。
- Lean 標準ライブラリや Lean の本体で、実装と仕様のずれを Lean で見つけた事例は、今回の調査では**確認できなかった**（未確認）。

出典:
- https://arxiv.org/html/2407.01688v1 （Cedar）、https://arxiv.org/pdf/2407.01688
- https://lean-lang.org/use-cases/cedar/
- https://aws.amazon.com/blogs/opensource/lean-into-verified-software-development （本文は取得できず、検索結果の要約のみ）
- https://cedar-policy.github.io/rfcs/0032-port-formalization-to-lean.html
- https://github.com/cedar-policy/cedar-spec
- https://arxiv.org/html/2412.01671v3 （SampCert）
- https://github.com/AeneasVerif/aeneas
- https://github.com/cryspen/hax 、https://hax.cryspen.com/manual/lean/quick_start/
- https://arxiv.org/pdf/2605.30106

## 4. 全体の整理

### 4.1 Lean 側で「空いている場所」

| 場所 | 現状（確認できた範囲） | 埋める道具 |
|---|---|---|
| 有限モデル探索（Prop に対して） | Nitpick 相当が無い（Zulip 2024、2026 の検索でも見つからず） | uso800（関係論理 → SAT） |
| ランダムでない網羅的な反例探索（スコープ付き） | `plausible` はランダム。`decide` は小領域のみ。`bv_decide` は BitVec のみ | uso800 |
| 実装（Rust など）と仕様の矛盾の洗い出し | Cedar は自前の差分テスト基盤。汎用の道具は未確認 | uso800 の反例 JSON を入力にした再現・差分テスト |
| 遷移系の有界検査 | Veil（`sat trace`）、Blaster（`#bmc`）が先行 | 重なるので差別化が要る |
| 反例を Lean のカーネルで確かめる | Lean Disprove の設計（2026） | uso800 の反例を `decide` で再検査する |

### 4.2 信頼の根の比較

| 方式 | 信頼するもの |
|---|---|
| `decide` / `simp` / `grind` / `omega` | Lean カーネル |
| `bv_decide`（既定） | カーネル + `Lean.ofReduceBool`（コンパイラ）。SAT ソルバーは信頼しない（LRAT を検査） |
| `bv_decide`（`debug.skipKernelTC`） | 上に加えて SAT ソルバー |
| lean-smt | カーネル（再構成できた段階）。再構成できなければ手で埋める |
| Veil の自動検証（既定） | SMT ソルバー（再構成が既定オフ） |
| Blaster | Z3（`admit` で閉じる） |
| uso800 の反例 | 反例は Lean 側で評価して再検査できる。「反例なし」は有界の範囲に限る |

## 5. 未確認の一覧

- CaDiCaL が Lean の配布物に同梱されているか（docs は「lean の隣、または PATH」とだけ書く）。Lean 4.12.0 のリリースノートは取得できなかった。
- `bv_decide` の LRAT 検査器や内部 API が、他の SAT 利用者から公開 API として使えるか。
- `native_decide` / `decide` の公式リファレンスの記述（取得範囲の外）。
- `grind` の反例報告機能。
- Veil: 使用する Lean 版、最終コミット日、記号的モデル検査の詳細、関係論理（推移閉包）の扱い、外部実装との接続。
- lean-smt: cvc5 の入手・ビルド方法、Lean の対応版。
- Reservoir が外部バイナリを配るか、`lake build` で自動取得できるか。
- Cedar の DRT で Lean モデルを呼ぶ方式（FFI かバイナリか）。`cedar-lean` の README。
- Lean 標準ライブラリ・Lean 本体での「実装と仕様のずれ」の事例。
- 2026 年に Nitpick 相当の有限モデル探索器が出ていないこと（見つからなかっただけで、無いことの証明ではない）。
- `lean4_sys` クレートと `chamelean` の成熟度・中身。

## 6. uso800 への示唆

以下は調査から言える範囲の示唆。**[案]** は確定ではない。

1. **「Lean の有限モデル探索器」という場所は空いているように見える（1.7 節）。**
   Nitpick 相当が Lean 4 に無いことは Zulip と 2026 年の検索で確認できた。uso800 は Kodkod と同じ系統（関係論理 → SAT）で、推移閉包を正確に持つ。位置づけを「Lean の Nitpick」に置く案は筋が通る。ただし「無い」の確認は薄いので、設計を確定する前に Zulip で改めて聞くとよい。
2. **Lean ↔ uso800 の接続は、まず外部プロセス + JSON が現実的 [案]。**
   `bv_decide`（CaDiCaL）と Blaster（Z3）が同じ方式で、`IO.Process` + `Lean.Json`（`deriving FromJson`）で組める。FFI は Lean の内部表現に依存し、公式が「不安定」と明記している。Rust staticlib の実例は 2022〜2025 年のテンプレートが古く、落とし穴が多い（2.4 節）。FFI は 2 段目の候補とする。
   これは CLAUDE.md の「反例 JSON が正本」と整合する。Lean 側は JSON を読むだけでよく、uso800 の内部には依存しない。
3. **Lean 側が担う役は「反例の再検査」と「仕様 ↔ 実装の差分」にするのがよい [案]。**
   - Lean Disprove の設計（外部の反例はカーネルで検査してから信頼する）に倣い、uso800 が出した反例を、Lean の `decide`（または `#eval`）で再検査する。これで「反例が嘘」という事態を防げる。反例の有無の判定は有界なので、Lean 側の証明項にはしない。
   - Cedar の流儀（小さいモデルが正本、実装と差分テスト）のモデル側を `.uso` が担う。uso800 の有界探索が、差分テストの入力を網羅的に出す。Cedar の資料には無い案で、効果は検証が要る。
4. **Veil と競合しない棲み分けを先に決める。**
   Veil は Lean の中で遷移系を一階論理 + SMT で検証し、`sat trace`（BMC）も持つ。uso800 は関係論理・推移閉包・Lean の外の対象・反例 JSON（どこまで調べたかを必ず付ける）が違い。Veil との連携（Veil の状態遷移の記述から uso800 の `.uso` を生成する、または逆）は可能性としてあるが、DSL の対応が取れるかは**未確認**。
5. **SAT 証明（DRAT/LRAT）を出すかは設計の分かれ目 [案]。**
   `bv_decide` は LRAT を Lean の検査器で確かめるので、SAT ソルバーを信頼しない。uso800 が UNSAT（有界の範囲で反例なし）を LRAT 付きで返せれば、同じ仕組みで Lean に取り込める余地がある。ただし 04-solvers.md のとおり、BatSat は証明出力を持たず（Varisat と CaDiCaL にはある）、Lean 側の LRAT 検査器の公開 API の有無は未確認。「有界の範囲で反例なし」を Lean の定理に持ち上げるには、uso800 の CNF 変換自体の正しさも要る。**今は主張しない（スコープ外）としておくのが安全。**
6. **信頼の根を結果に明示する（CLAUDE.md の方針の延長）。**
   4.2 節の表のとおり、Lean の道具は信頼の根が分かれている。uso800 の結果にも「反例（Lean で再検査済み）」と「反例なし（有界・ソルバーを信頼）」を区別して出す。
7. **配布は「`uso800` バイナリを PATH に置く」から始める [案]。**
   Reservoir で外部バイナリを自動取得する作法は確認できなかった（2.5 節）。`cadical` を PATH から探す `bv_decide` の方式と揃える。Lake パッケージは Lean 側のラッパー（JSON の型、`#uso` 系のコマンド、再検査の補助）に限る。
8. **Lean の版に追従する費用を見積もる。**
   Lean は 2026 年に 4.33〜4.36 と月次で進み、Blaster は 4.24 対応、RustFFI は 2022 年の nightly に固定されている。Lake パッケージは `lean-toolchain` の追従が継続的な作業になる。FFI を避けるのは、この費用を下げる意味もある。
9. **次に確かめること。**
   - Lean 側の最小の試作: `uso800 check --json` を `IO.Process` で呼び、反例 JSON を `FromJson` で読み、`decide` で再検査する。
   - Lean Zulip で「Nitpick 相当の有限モデル探索器」と「LRAT 検査器の再利用」を質問する。
   - Veil の `#model_check` と uso800 の `run` の対応を、`examples/*.uso`（権限モデル・注文の状態遷移）の 1 つで比べる。
   - Cedar の `cedar-drt` を読み、Lean モデルの呼び出し方式を確かめる。
