# 10. 「反例なし」を Lean 4 で確かめる（設計 Round 12）

調査日: 2026-11-23。Web 検索と公式ドキュメント（Lean API ドキュメント）、docs.rs、crates.io のソース tarball、GitHub README、論文（arXiv・ACM・Springer・Dagstuhl）で確認した。記憶だけで書いた箇所はない。
BatSat 0.6.0 は crates.io から tarball を取得して `src/` を直接読んだ（§2.1）。それ以外のソルバーは実際にビルドして動かしてはいない。
「未確認」「未計測」は、取得できなかった、または手元で測っていないという意味。数字の「推定」は筆者の見積もりで、出典のある数字と区別する。

## 0. 先に結論

- uso800 の「反例なし」には、信じるものが 3 層ある。(1) SAT ソルバー、(2) CNF 変換（Circuit-IR → CNF）、(3) 仕様 → Rel-IR → Circuit-IR の翻訳（型検査・スコープ確定・ハッシュコンシングを含む）。
- (1) は証明書（LRAT）を Lean の検証済み検査器に通せば消せる。これは既製品で足りる。Lean 本体の `Std.Tactic.BVDecide.LRAT` は検証済みで、外から渡した DIMACS + LRAT を theorem にするツール（lrat-catcher）が 2026 年に公開されている。
- (2)(3) は証明書だけでは消えない。Kodkod / Alloy にも検証済みの変換は無い（調べた範囲で見つからなかった）。ここは段階的に詰める。
- BatSat は DRAT/LRAT を出さない。出すなら、CaDiCaL（`--lrat`）を使う経路が最短。BatSat に自前で DRAT を足す道は、コールバックがあるので不可能ではないが、正しさの確認に手間がかかる。

## 1. UNSAT 証明の形式

### 1.1 形式の比較

| 形式 | 中身 | 出力の負担 | 大きさ | 検査の速さ | 検証済み検査器 |
|---|---|---|---|---|---|
| DRAT | 学習節の追加と削除だけ（RUP/RAT）。ヒントなし | 非常に小さい | 最小 | 遅い。検査側が単位伝播を再実行する。ソルビング時間の数倍かかることがある（Freiburg 論文） | 直接の検査器は少ない。drat-trim で LRAT に変換して検査 |
| LRAT | DRAT に「どの節から導いたか」のヒント（antecedent の ID 列）を付けたもの | 高い。ソルバー内で ID とヒントを追う必要がある。CaDiCaL の LRAT 直接出力は SAT Competition 2022 の題材で slow-down 5% 程度と報告（Freiburg 論文） | 大きい（下の実例では DRAT の約 3 倍。トリム後は同程度） | 速い。ヒントに従うだけ | Lean `Std.Tactic.BVDecide.LRAT`、cake_lpr（CakeML）、他に lrat_isa、GRAT 系（本調査では詳細を確認していない） |
| FRAT | LRAT 的ヒントを任意にし、後から LRAT に直す中間形式 | 低い | 中 | 変換が要る | 直接はなし（FRAT-rs などで LRAT へ。本調査では未確認） |
| LPR | LRAT に PR 節（RAT より広い冗長性）を足したもの | LRAT と同程度 | LRAT と同程度 | 速い | cake_lpr |
| LIDRUP / IDRUP | インクリメンタル（assumption つき）向け。LIDRUP は ID とヒント付き | 中 | 中 | 中〜速い | 未確認（CaDiCaL 3.0 が出力する） |
| Varisat 独自形式 | Varisat 同士でのみ有効 | 低い | 最大 | 速い | なし（検査後に LRAT へ変換できる） |

出典のある数字（一つの例題のみ。一般化はできない）: sudoku-N30-10 で DRAT 約 21 GB、素の LRAT 約 70 GB、トリム後 LRAT 約 18 GB。DRAT-trim のトリムに約 5600 秒 + 検査約 800 秒、LRAT-TRIM のトリムに約 260 秒 + 検査約 900 秒（Pollitt の発表資料）。
つまり「DRAT → LRAT 変換（drat-trim）は重い。ソルバーが直接 LRAT を出す方が速い」が定説。Varisat のマニュアルも同じことを書いている。

### 1.2 検証済みの検査器

| 検査器 | 実装・信頼の根 | 入力 | 備考 |
|---|---|---|---|
| Lean 4 `Std.Tactic.BVDecide.LRAT.Checker` | Lean で書かれ、`check_sound : check lratProof cnf = true → cnf.Unsat` が証明済み。実行は Lean の native 実行（`ofReduceBool` 公理）か、カーネル内の評価 | `Array IntAction`（LRAT）と `Sat.CNF Nat` | RAT 規則も対応。パーサー（テキスト／バイナリ自動判別）は `parseLRATProof`、`loadLRATProof` として公開（Parser と Trim は検証不要。壊れていれば検査が失敗するだけ） |
| cake_lpr | CakeML で検証済み。x64 の機械語まで検証が及ぶ（TACAS 2021）。SAT Competition 2020 の UNSAT 証明の検査に使われた | DIMACS + LPR/LRAT（テキストまたはバイナリ。バイナリは 2024-03 に対応） | README によると 2026-11-01 の更新が「最後の予定」で、同じリポジトリの新しい検査器に置き換わる予定。後継の名前・仕様は **未確認**。ヒープとスタックは既定で各 4 GiB |
| Mathlib `lrat_proof` | Lean で証明項を明示的に作る方式 | DIMACS + LRAT | 大きいと証明項がメモリを使い切る。RAT 規則に未対応。Mathlib の作者は小さい証明向けと発言（Zulip） |

### 1.3 Lean の検査器を外から使えるか（ここが要）

- 公開 API はある。`Std.Tactic.BVDecide.LRAT.Checker.check (lratProof : Array IntAction) (cnf : Sat.CNF Nat) : Bool` と `check_sound`。入力は bv_decide 専用ではなく、任意の CNF と LRAT でよい。
- bv_decide 自体にも `bv_check "proof.lrat"` がある。これは bv_decide の変換後の CNF に対する保存済み証明を使うもので、uso800 の CNF をそのまま渡す用途ではない。
- 外から DIMACS + LRAT を渡す用途は **lrat-catcher**（Stefan Szeider、arXiv 2607.00815、v1 2026-07-01、v2 2026-09-07）が既製品として提供している。
  - コマンド `lrat_reflect name "f.cnf" "f.lrat"`（DIMACS をファイルで渡す）、`lrat_reflect_cnf name (cnf) "f.lrat"`（Lean で定義した CNF を渡す。パーサーが定理の主張に現れない）、`lrat_decide`（ビルド時にソルバーを走らせる）、`lrat_stream`（FIFO で流し込み、証明をファイルに残さない）。
  - 定理は `Unsat` の形で、`#print axioms` に `native_decide` の公理が 1 つ付く（既定）。`+kernel` を付けると公理なしでカーネルだけを信じるが、遅く CNF をリテラルとして埋め込む。
  - Lean ツールチェーンは README 時点で v4.30.0 に固定。Mathlib への依存なし。
  - 制約: コアの LRAT 検査は bounded variable addition に非対応。CaDiCaL 3 以降では `--no-factor` が要る（`lrat_decide` と `lrat_stream` は自動で付ける）。
  - メモリ: 一括の `native_decide` は証明の大きさの約 10 倍のメモリを使うと README に記載。ストリーム／チャンク／コンパクション（生きている節だけ保持）で抑える。
- 信頼の根（`native_decide` 方式）: Lean カーネル + Lean のコンパイラ（`Lean.ofReduceBool` 公理）。`debug.skipKernelTC` を立てると検査自体が飛ぶので、そうしていないことの確認が要る。
- 信頼の根（カーネル方式）: Lean カーネルのみ。ただし大きい証明は遅い。

### 1.4 サイズと速さの目安（Lean 側）

出典のある数字:
- lrat-catcher README: S(4)=44 の例で、約 280 MB の証明 8 つを 1 コアで「数分」。`LeafBench` で PHP(10,9) が約 10 秒。85 GB の R(4,4) 証明は同梱していない。
- 同論文（v2 の要約）: 276 MB の Ramsey 証明で、ストリーム方式の CPU 時間は lrat_isa（Isabelle で検証済みの検査器）の約 15 倍。
- bv_decide（OOPSLA 2025）: SMT-LIB の全体で CoqQFBV より多く解く。LLVM 由来の 7000 件超の SMT 文を検証した。カーネル検査を切った場合の完了率が 91.6%（42319 件）という図があり、カーネルでの検査が無視できない負担であることを示唆する。ただし証明の大きさや検査時間の内訳は **未確認**（論文本文を取得できなかった）。

つまり Lean の検査器は「数百 MB の証明を数分」の桁。検証済みの中では速くないが、Alloy 風の小スコープなら足りる見込み（§4）。

## 2. Rust から証明を出せるソルバー

### 2.1 BatSat（uso800 の既定）

crates.io の batsat 0.6.0 の tarball を読んだ結果:

- `src/drat.rs` に `Proof`（`Vec<i32>` を DRAT のテキストに整形する構造体、`create_clause` / `delete_clause`）がある。**ただしソルバー本体（`core.rs`）はこの型を使っていない**。ファイル末尾の TODO に「core から証明の処理を外し、`on_axiom` / `on_learnt` のコールバックで記録する」とあり、未完成。
- `Callbacks` トレイトに `on_new_clause(&mut self, c: &[Lit], src: clause::Kind)`（`Kind` は Axiom / Learnt / Theory）と `on_delete_clause(&mut self, c: &[Lit])` がある。学習節の追加（`core.rs` の 2 か所）と削除（GC 時）で呼ばれる。
- したがって「コールバックで学習節と削除を記録し、DRAT として書き出す」ことは外から実装できる。`drat.rs` の `Proof` をそのまま使える。
- 注意点（`core.rs` を読んで気づいた疑い。**動かして確かめてはいない**）:
  1. `remove_satisfied` は、レベル 0 で偽のリテラルを節から取り除く（節を短くする）際に、コールバックを呼ばない（ソースのコメントに「証明検査器に節の削除を伝える必要はないはず」とある）。DRAT の検査器は単位伝播で同じ事実を導くので、追加が要らない可能性が高いが、その後に同じ節が `on_delete_clause` で短い形で通知されると、検査器側に一致する節が無く削除が無視される（drat-trim は警告して無視する）。健全性は壊れないが、検査が遅くなりうる。
  2. 学習節の最小化・単位節の扱いが DRAT の RUP として通るかは、drat-trim で実測するしかない。
  3. 最後の空節（UNSAT の終了）を証明に書く処理は、自前で足す必要がある（`on_result` で Unsat のとき `0` を追記）。
- LRAT にはならない（ヒントが取れない）。BatSat から出せるのは DRAT まで。LRAT が要るなら drat-trim（`-L LEMMAS`、LRAT 形式でコア補題を出力する。man page で確認。`-L` は UT Austin の古いページには載っていない）で変換する。

### 2.2 比較表

| ソルバー | 証明の形式 | 出し方 | 検証済み検査器へ | assumption つきの扱い | 備考 |
|---|---|---|---|---|---|
| BatSat 0.6.0 | なし（`drat.rs` は未配線）。自前コールバックで DRAT 可 | `Callbacks::on_new_clause` / `on_delete_clause` | DRAT → drat-trim → LRAT → Lean / cake_lpr | assumption 下の UNSAT では空節に至らない（§2.3） | 純 Rust、WASM 可。LRAT 直接は不可 |
| Varisat 0.2.2（2020） | 独自形式、DRAT、バイナリ DRAT、LRAT、CLRAT | `Solver::write_proof(target, ProofFormat)`（節追加前に呼ぶ）。`enable_self_checking`、`add_proof_processor` もある。CLI は `--proof`、`--proof-format`、`--self-check`、`--check --write-lrat` | 独自形式 → 検査しつつ LRAT に変換が高速（マニュアル） | `assume` と `failed_core` がある。proof と assumption の関係は **未確認** | 純 Rust。ただし 2020 年から停滞。RAT 等を使う前処理の有無は **未確認** |
| CaDiCaL（cadical-sys 0.8.0、rustsat-cadical 0.7.5） | DRAT（既定）、LRAT（v1.7.0 以降）、FRAT・VeriPB（v1.9.0 以降）、IDRUP・LIDRUP（v2.0.0 以降） | rustsat-cadical の `CaDiCaL::trace_proof(path, ProofFormat)`。`ProofFormat::Lrat { binary }` がある。`TraceProof` / `ProofTracerHandle` は v2.0.0 以降 | LRAT を直接 Lean / cake_lpr へ | 通常の LRAT では assumption 下の最終矛盾は空節にならない。IDRUP / LIDRUP が対応形式（CaDiCaL 3.0 の説明）。Lean 側の対応は **未確認** | C++。WASM 不可。大きなスコープ向けの feature。`cadical-sys` は `ProofTracer` を公開するが、LRAT の記述は確認できなかった（docs.rs の一覧から） |
| splr 0.19.0 | 確認した範囲では未確認 | - | - | incremental が無い | 本調査では未確認 |
| Kissat | DRAT/LRAT（本体の機能。rustsat-kissat 経由の呼び方は **未確認**） | - | - | incremental なし | - |

CaDiCaL の LRAT 出力の根拠: Freiburg の論文（Pollitt・Fleury・Biere）は、CaDiCaL が LRAT を直接出す設計で、SAT Competition 2022 の題材で証明を出さない場合の slow-down が 0.3%、LRAT 出力の slow-down が 5% と報告している。CaDiCaL 3.0（SAT 2026）は antecedent hint 付きの線形 LRAT とインクリメンタル API の両立が実装上の難所だったと述べる。

### 2.3 assumption つき（incremental）求解の注意

uso800 は `check` で assumption と unsat core を使う設計（04-solvers.md §3）。証明書との関係では次の点に注意する。

- assumption 下の UNSAT は、「空節の導出」ではなく「assumption の否定の節」の導出で終わる。通常の DRAT / LRAT の検査器は空節を要求するので、そのままでは検査器に通らない。
- 一番簡単な回避: **証明書を出す実行は別に行い、assumption を単位節として CNF に足してから、assumption なしで解く**。証明を出す必要があるのは「反例なし」と報告する最終の 1 回だけでよい。コア抽出用のセレクタ付きの実行とは分ける。
- 学習節の再利用（incremental）で前の求解の節が残る場合、証明は全求解を通した 1 本になる。assumption は求解ごとに変わるため、証明書の対象にする CNF は「その時点までに足したすべての節」になる。一度の `check` を新しいソルバー・新しい CNF で実行するなら、この問題は起きない。
- Varisat は `failed_core` の最小性を保証しない。CaDiCaL の IDRUP / LIDRUP は assumption つきを扱えるが、Lean の検査器が LIDRUP を受けるかは **未確認**（LRAT のみ確認）。
- unsat core（どの制約が矛盾したか）の正しさは、LRAT 検査では保証されない。コアに含まれる assumption だけで再度 UNSAT になることを、別の求解で確かめる運用が現実的（これも証明書を出せる）。

## 3. 変換（関係論理 → CNF）の正しさ

### 3.1 先行研究

| 話題 | 内容 | 出典（URL は節末） |
|---|---|---|
| Kodkod の変換の正しさ | Torlak と Jackson の論文は変換の健全性を定理として述べる（紙の上の証明）。機械検査はされていない | Kodkod 論文 |
| Alloy / Kodkod の機械検証 | 調べた範囲では見つからなかった。Alloy → Coq の翻訳の「第一歩」（ICFEM 2019）があるが、変換の検証ではない。Nitpick（Isabelle の反例探索）は Kodkod を使うが、結果を Isabelle のカーネルで検査しない | ICFEM 2019、Nitpick 論文 |
| UNSAT の検査（Kodkod 側） | Kodkod の UNSAT 証明（DRAT 等）を検査器に通す仕組みの文献は見つからなかった。コア抽出（最小 unsat core）はある | Kodkod 資料 |
| Lean での検証済みビットブラストと Tseitin | `Std.Sat.AIG.toCNF` は AIG の Tseitin 変換で、`toCNF_equisat`（AIG が充足不能と CNF が充足不能が同値）が証明済み | Lean API |
| 検証済みの SAT エンコーディング | Codel と Avigad（FMCAD 2023）は Lean 3 で SAT のエンコーディング（at-most-one、パリティ、Tseitin 風の再帰的エンコード）の正しさを示す | FMCAD 2023 |
| 検証済み CNF 変換（Dafny） | Tseitin ベースの CNF 変換が機能的正しさと停止性まで機械検査された、という論文がある（著者・年は本調査で未確認） | 検索結果 |
| 変換の検証（翻訳検証）で SAT エンコーディングを扱う研究 | 「出力 CNF を元の式と照らして検査する」という枠組みで SAT エンコーディングを扱う文献は、調べた範囲では見つからなかった。**未確認** | - |

結論: 「関係論理 → CNF」を検証した先行例は見つからなかった。uso800 が最初のひとつになりうるが、研究的な負担は大きい。

### 3.2 Lean の中で変換を実行する（反射）方式

bv_decide が参考になる。bv_decide は、ビットベクトルの式をビットブラストして AIG にする部分を **Lean の中で書き、正しさを証明している**（OOPSLA 2025 の論文は「Lean のコンパイラとカーネルだけを信じる」と主張）。AIG → CNF は `Std.Sat.AIG.toCNF`（検証済み Tseitin）。CNF の UNSAT は外部の CaDiCaL が出した LRAT を、検証済みの検査器で確かめる。つまり bv_decide は次の 3 層全部を Lean に取り込んでいる。

1. 変換器（ビットブラスト）を Lean で書き、`toCNF` と合わせて健全性を証明
2. UNSAT の検査は LRAT 検査器（`check_sound`）
3. 最終の定理は、元の式（BitVec の命題）についての主張になる

uso800 が同じことをするなら、Rel-IR → Circuit-IR → CNF の部分を Lean で書き、「Circuit が評価して偽ならば元の関係論理の式も偽」という定理を証明することになる。仕様の構文解析・型検査・スコープ確定は別の層で、これも検証が要る。

### 3.3 落としどころの比較

| 案 | 内容 | 手間 | 効果（何を信じなくて済むか） | 弱点 |
|---|---|---|---|---|
| A. LRAT だけ | uso800 が出した CNF と、CaDiCaL の LRAT を Lean の検査器に通し、「この CNF は充足不能」を theorem にする（lrat-catcher） | 小（数日〜1 週間ほど。推定） | (1) SAT ソルバー。検査が通れば、ソルバーのバグ・assumption の取り違えを排除できる | 「この CNF が仕様の正しい翻訳か」は保証されない |
| B. CNF 変換の検算 | Circuit-IR（ゲートの木）を Lean に出力し、Lean 側で `toCNF` 相当を実行して、uso800 の出した CNF と同一であることを `decide` / `native_decide` で確かめる。`Std.Sat.AIG` に Circuit-IR を写せるなら `toCNF_equisat` が使える | 中（Circuit-IR の AIG 化。n 項ゲート、真偽定数、否定の扱いを AIG の 2 入力 AND + 反転に直す。数週間。推定） | (2) CNF 変換。変換が Circuit の Tseitin と等価であることが保証される | Circuit-IR の中身（関係の演算をブール回路に落とす部分）は未検証のまま |
| C. 小規模の一致確認（differential） | Rel-IR の評価器と Circuit の評価器を Lean 側にも書き、小スコープ（例: 2〜3 原子）で全モデルを列挙し、SAT 側の結果と一致することを確かめる | 中 | (3) の一部。バグの発見に有効。**証明ではない** | スコープが小さいときだけ。「反例なし」の定理にはならない |
| D. 関係論理 → Circuit を Lean で実装し、健全性を証明 | Rel-IR の意味（有界の関係）を Lean で定義し、行列表現と回路化が意味を保つことを示す | 大（研究規模。月〜年。推定） | (3) の主要部分。仕様の「関係論理の式」から CNF までを一貫して保証 | 推移閉包の反復二乗、整数、順序、シンメトリ破りなどに順に対応が要る。構文解析・型検査・スコープ確定は別途 |
| E. Lean に仕様を翻訳して Lean で解く | 仕様を Lean の命題に翻訳し、`decide` や bv_decide 風の機構で解く | 中〜大 | uso800 の変換を使わないので、独立した照合になる | uso800 と別の実装を保守することになる。有界の意味（スコープ）を Lean 側で定義しないと比較できない |

方針の見通し: A は早く効果が出る。B で (2) まで進められる。C は並行して回せる検算。D は将来の研究課題。E は D の代わりにはならないが、小さい例の照合には使える。

## 4. 規模の目安

入力: Alloy 風の小スコープ。変数が数千〜数万、節が数万〜数十万。

出典のある数字との照合:

- lrat-catcher: PHP(10,9) が約 10 秒（変数は 90、節は数百。ただし組合せ的に難しい問題）。
- lrat-catcher README: 約 280 MB の証明を 1 コアで数分。検査の速さは、おおまかに 1 MB/s 前後の桁（推定。README の「数分」には求解・準備が含まれるかもしれず、**未確認**）。
- 一括 `native_decide` のメモリは証明の約 10 倍（README）。
- CaDiCaL の LRAT 出力の slow-down は約 5%（Freiburg 論文、SAT Competition 2022 の題材）。

筆者の見積もり（推定、**未計測**）:

- Alloy の「反例なし」は、多くが数千〜数十万の衝突で終わる（小スコープで難しくない問題）。LRAT 1 行を 50〜200 バイトとすると、証明は 数 MB〜数百 MB。トリム後は数分の一〜半分。
- 検査は数秒〜数分。一括 `native_decide` のメモリは最大でも数 GB。
- 例外: 対称性が強く解けない問題（鳩の巣型。シンメトリ破りが効かない構造）は、証明が指数的に膨らむ。この場合、検査より先にソルバーが時間切れになる。証明書が出せないことと、仕様に反例がないことは別。結果 JSON に「証明書なし（時間切れ）」と出すべき。
- DRAT → LRAT の drat-trim 変換は、ソルバーの求解より遅くなりうる（Varisat のマニュアル、Freiburg 論文）。BatSat + drat-trim の経路は、小さい問題の検証・デバッグ用と考えるのが安全。

実測が必要な項目（次ラウンドの計測）:

1. `examples/*.uso` の check を CaDiCaL（LRAT）で解いて、証明の大きさと lrat-catcher の検査時間を測る
2. BatSat + `on_new_clause` で出した DRAT を drat-trim（`-L`）に通し、検査が通るか・変換時間を測る
3. スコープを上げていったときの証明の大きさの伸び

## 5. uso800 への示唆（段階的な案）

[案] のものは決定ではない。CLAUDE.md の方針どおり、確認のうえで進める。

### 段階 0: 準備（変更が小さい）

- `SatBackend` に証明書のための口を足す案。`Capabilities` に `proof: Option<ProofFormat>`（None / Drat / Lrat）を足し、`fn write_proof(&mut self, path)`（求解の前に呼ぶ）のような口を持たせる。assumption と証明の関係（§2.3）から、**証明書を出す求解は新しい CNF・assumption なし**とする約束にする。
- 反例なしの JSON に `certificate` を足す案（`status: "none" | "lrat" | "drat"`、CNF のハッシュ、ソルバー名と版、変数・節の数）。有界検査の結果には「どこまで調べたか」を出す方針と同じ扱いで、**「どこまで確かめたか」（SAT ソルバーまで／CNF 変換まで）を段階で出す**。
- `uso800 dimacs` のように CNF を DIMACS で書き出す機能。これがあれば、外部の検査器（Lean、cake_lpr、drat-trim）が使える。

### 段階 1: A（LRAT だけ）

- CaDiCaL バックエンド（feature）に、`rustsat-cadical` の `trace_proof(path, ProofFormat::Lrat { binary: true })` を接続する。CaDiCaL の版の組み合わせ（`cadical_version` の cfg が v1.7.0 / v2.0.0 などで分かれる）に注意。
- Lean 側のパッケージ（別リポジトリまたは `lean/` ディレクトリ）に、lrat-catcher の `lrat_reflect` を使って「この DIMACS は UNSAT」という theorem を作る小さなプロジェクトを置く。
- `uso800 check --certify` のような CLI で、CNF と LRAT を出し、Lean を呼んで確かめる（Lean は外部コマンド。`lake build` の成否を結果に反映）。
- 効果: ソルバーのバグを排除。BatSat と CaDiCaL の結果が食い違ったときの原因切り分けにも使える。
- 注意: lrat-catcher の README は Lean v4.30.0 と書く。CI で Lean を入れる負担と、版の追従が要る（Lean のツールチェーンは頻繁に上がる。本調査では `lean-toolchain` の固定が公式推奨かは未確認）。

### 段階 2: BatSat から DRAT を出す（WASM / 純 Rust の経路）

- ブラウザ版や CaDiCaL の無い環境でも証明書を出したい場合、BatSat の `Callbacks` で DRAT を記録する。出力は drat-trim（`-L`）で LRAT にして Lean に渡す。
- 必ず drat-trim で実測して、§2.1 の疑い（`remove_satisfied` の短縮と削除の不一致）を確かめる。
- LRAT を直接出せない・変換が遅いため、BatSat 経路は「小さい問題向け」と明記する。大きいものは CaDiCaL。
- Varisat を証明用の第 3 のバックエンドにする案もある（LRAT 出力と自己検査あり）。ただし 2020 年から停滞しており、性能も劣る。保守の負担が増えるので、第一候補にはしない。

### 段階 3: B（CNF 変換の検算）

- Circuit-IR を Lean に書き出し、Lean 側で Tseitin を実行して CNF の同一性を確かめる。Lean の `Std.Sat.AIG.toCNF` を使える形に Circuit-IR を寄せられるかが分岐点。uso800 のゲート（n 項 AND/OR、否定、定数）を AIG に直す変換の正しさも、検査に含める。
- 同時に C（Rel-IR と Circuit の評価器の差分テスト）を回す。Rust 側にはすでに反例を検算する評価器があるので、その流用が効く。
- この段階で結果 JSON の `certificate.level` を「CNF まで確認」に上げる。

### 段階 4: D（変換の検証。研究課題）

- 関係論理の有界意味と、Rel-IR・Circuit-IR への翻訳の保存を、Lean で証明する。bv_decide の構成（Lean 内でビットブラストを書き、`toCNF_equisat` とつなぐ）が手本。
- 順序と範囲の見積もり: 基本の関係演算（和・積・結合・転置）→ 量化子 → 閉包（反復二乗）→ 整数・カウント。段階 1〜3 の成果を使うので、後回しにしてよい。
- uso800 は CLAUDE.md で「Alloy・Forge のコードは持ち込まない」としている。Lean 側の定義も、論文と仕様から自分で書く。

### 判断してほしいこと

1. 段階 1（LRAT だけ）を Round 12 の対象にしてよいか。Lean をどこに置くか（本リポジトリ内か、別リポジトリか）。
2. 結果 JSON の `certificate` の形（`counterexample-json.md` の拡張）。`stats` と同様に「どこまで確かめたか」を出す案でよいか。
3. CaDiCaL feature（A08）と同時に進めるか。証明書は CaDiCaL が最短なので、CaDiCaL の導入を先にする手もある。
4. B 以降の人手の見込み。D は研究規模なので、やるかどうか自体を決めたい。

## 6. 未確認・未解決

- lrat-catcher の論文本文の数字（検査速度、メモリ、cake_lpr・lrat_isa との比較表）は、PDF を読み取れず確認できなかった。README と要約の範囲。
- cake_lpr の後継検査器（README は 2026-11-01 に「新しい検査器に置き換わる」と記載）の名前・仕様。
- bv_decide の論文本文にある LRAT の大きさ・検査時間の内訳。
- CaDiCaL の assumption つきの LRAT / LIDRUP を Lean の検査器で扱えるか。
- `rustsat-cadical` の `TraceProof` / `ProofTracerHandle` の詳細な使い方と、`conclude` の扱い。ソースが取得できた部分（`trace_proof`、`ProofFormat`）だけ確認した。
- BatSat のコールバック経由の DRAT が drat-trim を通るか（実測が必要）。
- Varisat の assumption と証明の関係。
- 手元でのビルド・実行はしていない。規模の見積もりは §4 のとおりすべて推定。

## 7. 出典

### 1. 証明形式と検査器
- Lean API: `Std.Tactic.BVDecide.LRAT.Checker`（`check`、`check_sound`）: https://lean-lang.org/doc/api/Std/Tactic/BVDecide/LRAT/Checker.html
- Lean API: LRAT パーサー（`parseLRATProof`、`loadLRATProof`）: https://lean-lang.org/doc/api/Std/Tactic/BVDecide/LRAT/Parser.html
- Lean API: bv_decide / bv_check（信頼の根、オプション）: https://lean-lang.org/doc/api/Lean/Elab/Tactic/BVDecide.html
- Lean API: `Lean.Meta.Tactic.BVDecide.LRAT.Cert`: https://lean-lang.org/doc/api/Lean/Meta/Tactic/BVDecide/LRAT/Cert.html
- Bhat・Böving ほか「Interactive Bitvector Reasoning using Verified Bit-Blasting」OOPSLA 2025: https://dl.acm.org/doi/10.1145/3763167 、 https://theory.stanford.edu/~barrett/pubs/BBC+25-abstract.html
- Szeider「Streaming LRAT Certificates into Lean Theorems」arXiv 2607.00815（2026-07-01、v2 2026-09-07）: https://arxiv.org/abs/2607.00815
- lrat-catcher（README、Lean v4.30.0、コマンド一覧）: https://github.com/leansolving/lrat-catcher
- Szeider「LRAT-Catcher: Importing SAT Solver Certificates into Lean 4 by Reflection」（要約のミラー）: https://docshare.wps.com/document/lrat-catcher-importing-sat-solver-certificates-into-lean-4-by-reflection/82556/_payload.json
- Mathlib `Tactic.Sat.FromLRAT`（`lrat_proof`）: https://florisvandoorn.com/LeanCourse25/docs/Mathlib/Tactic/Sat/FromLRAT.html 、 Zulip: https://leanprover-community.github.io/archive/stream/287929-mathlib4/topic/Status.20of.20.60Tactic.2FSat.2FFromLRAT.60.html
- cake_lpr（Tan・Heule・Myreen、TACAS 2021）: https://pmc.ncbi.nlm.nih.gov/articles/PMC7984575/ 、 https://github.com/tanyongkiam/cake_lpr 、 https://cakeml.org/checkers.html
- Pollitt・Fleury・Biere（CaDiCaL の LRAT 直接出力と LRAT-TRIM。MBMV 2023、SAT 2023。題名は本調査では未確認）: https://cca.informatik.uni-freiburg.de/papers/PolittFleuryBiere-MBMV23.pdf 、 https://m-fleury.github.io/ox-hugo/PolittFleuryBiere-SAT2023.pdf
- Pollitt 発表資料（sudoku-N30-10 の数字）: https://d3s.mff.cuni.cz/files/resources/avm23/Pollitt.pdf
- drat-trim（`-L` / `-l`）: https://www.mankier.com/1/drat-trim 、 https://www.cs.utexas.edu/~marijn/drat-trim/
- DRAT 形式と DRAT-trim: https://arxiv.org/pdf/1610.06229
- LRAT の論文: https://www.cs.utexas.edu/%7Emarijn/publications/lrat.pdf

### 2. Rust のソルバー
- batsat 0.6.0 ソース（`src/drat.rs`、`callbacks.rs`、`core.rs`）: https://docs.rs/crate/batsat/latest/source/src/drat.rs 、 https://crates.io/api/v1/crates/batsat/0.6.0/download
- Varisat のマニュアル（証明）: https://jix.github.io/varisat/manual/0.2.0/cli/proofs.html 、 https://docs.rs/varisat/0.2.2/varisat/solver/struct.Solver.html
- rustsat-cadical 0.7.5 ソース: https://docs.rs/rustsat-cadical/0.7.5/src/rustsat_cadical/lib.rs.html
- cadical-sys: https://docs.rs/cadical-sys/latest/cadical_sys/
- CaDiCaL 3.0（SAT 2026）: https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.SAT.2026.40
- インクリメンタル証明（LIDRUP、Fazekas ほか、LPAR 2024）: https://cca.informatik.uni-freiburg.de/papers/FazekasPollittFleuryBiere-LPAR24.pdf
- Kiesl・Reiter「Proofs for Incremental SAT with Inprocessing」: https://benjaminkiesl.github.io/publications/proofs_for_incremental_sat_with_inprocessing.pdf

### 3. 変換の正しさ
- Kodkod（Torlak・Jackson、TACAS 2007）: https://groups.csail.mit.edu/sdg/pubs/2007/tacas07-torlak-jackson.pdf
- Lean API: `Std.Sat.AIG.CNF`（`toCNF`、`toCNF_equisat`）: https://lean-lang.org/doc/api/Std/Sat/AIG/CNF.html
- Alloy → Coq（ICFEM 2019）: https://link.springer.com/chapter/10.1007/978-3-030-32409-4_28
- Nitpick（Blanchette・Nipkow）: https://www21.in.tum.de/~nipkow/pubs/itp10.pdf
- Codel・Avigad「Verifying SAT encodings」（FMCAD 2023）: 検索結果で確認（URL 未取得。詳細は **未確認**）
- 04-solvers.md（同フォルダ）: `docs/research/04-solvers.md`
