# 16. 仕様から Rust の実装そのものを検証する道（設計 Round 28）

調査日: 2026-12-01。Web 検索と、公式ページ・arXiv の取得で確認した。「確認済み」は取得したページの記述、「所見」は調査者の推論や一般知識（要裏取り）。本文を開けず、検索結果の要約や要旨だけで確認したものは「要旨のみ」と書く。確認できなかったことは「未確認」と書く。実験（4 章）は、この環境で実際に動かした結果である。

09 章（Round 12）は Kani・Verus・Creusot・Aeneas に軽く触れただけだった。この章はそれを深め、「uso800 の `action` から Rust の実装の検証条件を作れるか」を調べる。

## 1. 要点（結論）

- 実装そのもの（Rust のコード）を、仕様に対して調べる道は 3 本ある。(a) Kani のハーネスを仕様から生成する（有界・ほぼ自動）、(b) Verus・Creusot の契約を生成する（無界・証明が要る）、(c) Aeneas で Rust を Lean に写し、uso800 の Lean 書き出しと詳細化の定理でつなぐ（無界・最も強いが重い）。
- **(a) は今すぐ作れる。** 4 章の実験で、`examples/order-impl` の 4 操作を、抽象化関数ごしに「ガード・効果・フレーム」で調べる手書きのハーネスを Kani 0.68.0 で動かした。正しい実装は 1 つのハーネスで検証成功（検証時間 6.8 秒。コンパイルは別。確認済み・再実行で 6.0 秒）、わざと壊した 7 版は 7 つとも反例が出た。`trace`・`testgen` が「見つけたログの範囲」でしか見つけられなかったのに対し、Kani は「全入力（有界の状態の全部）」で見つける。
- どの道でも、鍵は **抽象化関数**（実装の状態 → 仕様の状態）と **action の関係**（ガード・効果・フレーム）である。uso800 の Lean 書き出しは、すでに action を「本体とフレーム」の関係として出している（`lean/Examples/Order.lean` の `pay`・`ship` など）。同じ中身を Rust の述語としても出せば、(a)(b)(c) の土台がそろう。
- 検証器は成熟度がまちまちである。Kani は MIT/Apache-2.0 で、AWS が標準ライブラリの検証に使っている。Verus は大規模な実績（SOSP 2024 ほか）があるが、Rust の一部だけを扱い、書き直しが要る。Aeneas は安全な Rust の一部だけ（unsafe・並行は未対応）。
- **おすすめ**: まず (a)。`.uso` の action から Kani のハーネスを生成する（抽象化関数は人が Rust で書く）。(c) は (a) の次に、操作 1 つの小さな試作で費用を測る。(b) は生成より「契約の雛形を出す」程度にとどめ、実装側が Verus・Creusot を使っているときだけ付き合う。
- 信頼の根は、(a) は「Kani/CBMC・ハーネスの生成・抽象化関数・有界（unwind と状態の大きさ）」、(c) は「Charon/Aeneas の翻訳・Lean のカーネル・抽象化関数」。どれも「仕様が要件を言い表していること」は機械では確かめられない（12 章の 12.5 と同じ）。

## 2. 検証器の比較表と個別

### 2.1 比較表

| 道具 | 書き方 | 範囲 | 自動度 | 成熟度 | ライセンス | 導入 |
|---|---|---|---|---|---|---|
| Kani | `#[kani::proof]` のハーネス。契約 `requires`/`ensures`（実験的）・ループ契約（実験的） | 安全でない Rust も UB を検査。有界（unwind）。ループ契約で無界にもできる | 高い（SAT/SMT に丸投げ） | 高い（AWS・標準ライブラリの検証） | MIT/Apache-2.0 | `cargo install` + `cargo kani setup`（Linux/Mac） |
| Verus | Rust の拡張（`requires`・`ensures`・`spec fn`・`proof fn`・ghost）。Z3 | Rust の一部。トレイト・ヒープ・unsafe の一部 | 中（SMT。補題は人が書く） | 高い（OSDI/SOSP の系の大型事例）。ただし「壊れた機能もある」と自称 | MIT（確認済み。リポジトリの LICENSE） | リポジトリのビルド（INSTALL.md）。ブラウザの遊び場あり |
| Creusot | Pearlite（Rust の純粋な断片 + 論理演算子）の注釈。Why3 に写す | 安全な Rust。可変借用は予言変数で扱う | 中（Why3 の SMT。対話もできる） | 研究用から実用へ（CreuSAT などの事例） | LGPL 2.1（確認済み。リポジトリの LICENSE の見出し） | Rust のツールチェーン + opam + Why3 + SMT。やや重い |
| Prusti | 注釈 + Viper | Rust の一部 | 中 | リポジトリは archive されていない（確認済み）。README は Docker での導入に「unmaintained」と付ける。最新の commit の日付は取得できず（未確認） | 未確認 | — |
| Aeneas（+ Charon） | 注釈なし。Rust → 純関数のプログラムを Lean/Coq/F*/HOL4 に出す | 安全な Rust の一部。ループは一部、トレイトは一部、unsafe・並行は未対応 | 低い（証明は Lean で人か AI） | 研究用から実事例へ | Apache-2.0 | OCaml 5 + opam + Charon + Lean のパッケージ |
| hax | 注釈（任意）。Rust → F\*（安定）/ Lean（0.4 で Aeneas 経由。開発中）/ Rocq（実験的） | 安全な Rust の一部 | 低い | F\* は実績あり（暗号） | Apache-2.0 | cargo のサブコマンド |
| Flux | Rust の型に精密化型（refinement type）の注釈 | 安全な Rust。型で扱える性質（範囲・長さ・状態の番号） | 高い（SMT。不変条件が型に入る） | 研究から実用へ。Verify Rust std の承認済みの道具 | MIT（確認済み。リポジトリの LICENSE） | rustc のプラグイン |
| ESBMC（Rust） | ハーネスまたは性質の注釈 | 有界。GOTO への変換経由 | 高い | 2025 年（Rust Foundation の記事は 2025-08-07）に Verify Rust std の承認済みの道具に追加。Kani の別の裏方にする計画あり | 未確認 | — |

### 2.2 Kani

確認済み:

- Kani は、Rust のモデル検査器。`#[kani::proof]` の関数（ハーネス）の中で `kani::any()` により任意の入力を作り、パニック・算術のオーバーフロー・未定義の動作（UB）・`assert!` を検査する。MIT と Apache-2.0 の二重ライセンス。`cargo install --locked kani-verifier` のあと `cargo kani setup`。Linux と Mac が対象（README）。
- 論文 "Kani: A Model Checker for Rust"（ASE 2026 の Industry Showcase Track。arXiv 2607.01504。要旨を確認）によると、仕様記述として関数契約・ループ契約・量化子・関数のスタブがある。保証は「ハーネスが入力を十分に覆うこと」「契約が正しいこと」「unwind が足りること（またはループ契約）」に条件づけられる。Stacked/Tree Borrows のエイリアス違反は扱わない（論文の本文で確認。スレッド・async も対象外）。Rust 標準ライブラリの検証の取り組み（arXiv 2606.17374。本文を確認）では、Autoharness が 16,748 件のハーネスを自動で作り、うち 11,970 件が Kani の対象の UB について検証成功した。手で書いたハーネスは 725 件。各プルリクエストで、承認済みの道具の全検証が走る。（旧版の「変更ごとに 16,000 を超えるハーネスが検証される」は誤り。16,748 は作られた数で、検証成功は 11,970 件。）
- 関数契約（公式文書）: `#[kani::requires(...)]`・`#[kani::ensures(|result| ...)]`・`#[kani::panics_if(...)]`・`#[kani::proof_for_contract(f)]`・`#[kani::stub_verified(f)]`。実行には `-Z function-contracts`。再帰関数には `#[kani::recursion]` が要る。
- ループ契約（公式文書）: `#[kani::loop_invariant(...)]`・`#[kani::loop_decreases(...)]`・`#[kani::loop_modifies(...)]`、フラグ `-Z loop-contracts`。不変条件があればループを展開せずに調べる（無界）。停止は不変条件だけでは示せず、`decreases` を付けない場合は部分正当性のみ。`while let` は未対応。`decreases` の扱いに既知の不具合がある。契約の副作用は検査されないため、不純な契約は不健全にできる。

所見:

- 状態機械の 1 ステップの検査には、契約より、手で書いたハーネスのほうが素直である（4 章）。契約を使うと、呼び出し側の検証でスタブにできる利点があるが、実験的の機能。
- 有界の検査（`#[kani::unwind(n)]`）でも、「状態の大きさ」と「操作列の長さ」の範囲では網羅的である。uso800 の `check ... for 3 Order` と考え方が同じで、結果に「どこまで調べたか」を出す流儀に合う。

### 2.3 Verus

確認済み:

- Microsoft Research と CMU などによる。論文 "Verus: A Practical Foundation for Systems Verification"（SOSP 2024。要旨のみ）は、実装 6.1K 行に対し証明 31K 行の例を報告し、既存より 3〜61 倍速く検証できるとする。OSDI 2024・SOSP 2025 の系の論文（Atmosphere など）で使われている（公式の文献一覧。要旨のみ）。
- Rust を拡張して `forall`・`exists`・`requires`・`ensures`・数学の整数型 `int`・`nat` を足し、Z3 で検証する。「Rust の全機能・全ライブラリを扱うつもりはない」と明記。「機能が壊れていたり欠けていたりする。文書も未完」と README にある。
- ブラウザの遊び場（play.verus-lang.org）がある。

確認済み: ライセンスは MIT（リポジトリの LICENSE）。README は「Rust の一部をサポートし、広げている」「機能が壊れていたり欠けていたりし、文書も未完」と書き、ガイドは「Rust の全機能・全ライブラリのサポートは意図しない」と書く。文献一覧に OSDI 2024（Anvil・VeriSMo）と SOSP 2025（Atmosphere・CortenMM）がある。所見・要旨のみ: FMCAD 2026 のチュートリアル（Hance）があり、2026 年時点でも活動中である。LLM による証明の自動生成（AutoVerus・VeruSAGE・KVerus。いずれも要旨のみ）が出ており、証明の人手を減らす方向が進んでいる。

### 2.4 Creusot

確認済み: Rust のコードを Why3 の中間言語 Coma に写し、Why3 で検証条件を解く演繹的検証器。仕様は Pearlite（純粋で不変な Rust の断片に論理演算子を足したもの）で書く。パニック・オーバーフロー・assert の失敗がないことを調べ、注釈で機能の正しさも示せる。RustHorn の系統（可変借用を予言変数で扱う）。導入は `rustup`・`opam` が要り、リポジトリで `./INSTALL`、`cargo creusot --help` で確認する。事例に CreuSAT（検証済みの SAT ソルバー）、Krabka（Kafka ブローカーの一部）。

確認済み: ライセンスは LGPL 2.1（リポジトリの LICENSE の見出し）。未確認: サポートする Rust の範囲の一覧（ガイドを見る必要がある）。

### 2.5 Prusti・Flux・ESBMC

- Prusti（確認済み: Viper 上の Rust 検証器の試作）: 現在の保守状況は今回確認できなかった。2026 年に新しく採るなら、他を先に見るのが無難（所見）。
- Flux（論文 PLDI 2023 の要旨を確認。学位論文 2025 は未確認）: 精密化型の検査器。Prusti より仕様の行数が半分、検証時間が 1 桁短いと報告する（要旨。ただし Prusti のほうが表現力が高く、深い性質を示せるとも書く）。Verify Rust std の承認済みの道具に入っている（本文で確認。承認済みは Kani・ESBMC・Flux・VeriFast。Verus・Creusot などは審査中）。uso800 の「状態の番号（`Status` の enum）」のような有限の状態は、型の注釈で書けそうだが、関係の仕様（`o.refunded' = o` など）とは遠い（所見）。
- ESBMC（確認済み、Rust Foundation の記事。2025-08-07）: 2025 年に Verify Rust std の承認済みの道具に追加され、Kani の別の裏方にする計画がある。Rust 対応は GOTO への変換（Goto-Transcoder）経由。今回は動かしていない。

### 2.6 Aeneas と hax

確認済み:

- Aeneas（Apache-2.0。リポジトリの LICENSE.md で確認。README には書かれていない）: 「安全な Rust の一部を関数的な形に写す」。Charon が Rust を LLBC に変換し、Aeneas が Lean・F\*・Coq・HOL4 に出す。Lean と HOL4 が最も成熟。ループは一部対応（入れ子のループからの `return`、外側のループへの `break`/`continue` は未対応）。トレイトも一部（可変参照で具体化する場合は未対応）。unsafe と並行は未対応（分離論理の作業待ち）。
- Runtime Verification の経験報告（arXiv 2605.30106、2026 年 5 月 28 日。v2 は 7 月 2 日。要旨を確認）: 本番の暗号コード（Plonky3 の FRI 折りたたみ・体の演算、RISC Zero の Merkle 検証）を Charon + Aeneas（または hax）で Lean 4 に出し、AI の証明器（Aristotle・Aleph）で証明を埋めた。Lean のカーネルが全証明を検査するので、AI の出力は健全性を損なえない。課題は、Lean のツールチェーンの版のずれ、Aeneas・hax の抽出の限界、補題・タクティクの不足。
- Linux の Rust コード（Binder の逆直列化）を Lean 4 で検証した、との Runtime Verification の記事（2026 年 8 月 5 日。ベンダーの主張。確認済み: 範囲は逆直列化の部分だけで、`size_of` の公理が一つ残り、union のコードは作り直した版を検証している）。
- hax 0.4: Lean の裏方を Charon と Aeneas 経由にし、従来のものは `legacy-lean` に改名。README は Lean を勧める。F\* は安定、Rocq は実験的。

所見: uso800 の Lean 書き出しは Lean 4 なので、Aeneas の出力と同じ言語で定理を言える。ただし Aeneas の出力は「関数（`Result` を返す純関数）」、uso800 の書き出しは「`OrderInst` の関係（時刻 0 と 1 の値を `Bool` の関数で持つ）」で、表現が違う。つなぎには抽象化関数と、表現の橋の補題が要る（5 章の C）。

## 3. 関係の仕様から実装へ（先例）

### 3.1 詳細化（refinement）と抽象化関数

所見（一般知識）: 状態機械の詳細化は、実装の状態 `c` から仕様の状態 `α(c)` への抽象化関数を決め、次を示す。

1. 初期: 実装の初期状態 `c0` について `init(α(c0))`。
2. 各操作 `f` について、実装が `c → c'` と進むなら、仕様のどれかの action `a` と引数 `x` があって `a(x, α(c), α(c'))`、または `α(c) = α(c')`（stuttering）。
3. 必要なら、実装が「拒む」ときは仕様でも許されない（`enabled` の一致）。

2 で安全性（「悪いことは起こらない」）が実装に降りる。3 は仕様が許す操作を実装が拒むバグ（実験の `StrictCancel`）を見つける。活性は、公平性の仮定が実装でも成り立つことを別に示す必要がある（12.6 と同じ）。

### 3.2 Alloy 系の実装検査（要旨のみ・未確認を含む）

要旨のみ（検索結果の要約。本文は読んでいない）:

- TestEra: Java のメソッド・事前条件・事後条件・大きさの上限を入力に、Alloy Analyzer で入力を列挙し、Java のオブジェクトに戻して実行し、出力を Alloy の事後条件で検査する。つまり「仕様 → 入力の生成 → 実行 → 出力を仕様の世界に戻して検査」。uso800 の `testgen`・`trace` と同じ型である。
- JForge: Alloy の流儀の有界検証器。Java の仕様言語 JFSL を持つ。TACO は JML 付きの Java を SAT で有界検証する。TACO の論文は、Miniatur と JForge が同じ一般方式（コードと注釈を SAT に翻訳する）だと述べている。つまりコード自体を SAT に落として、仕様を満たさない実行を探す。

未確認（今回の検索では出てこなかった。所見として記憶にあるもの）: Karun（Jackson と Vaziri の初期の仕事。Java のコードを Alloy に近い形で検査）、Squander（Java のコードを Kodkod で解く。仕様注釈からヒープの動作を探索）、Korat（Java の述語から構造を網羅的に生成するテスト）。出典を確かめるまで、設計の根拠には使わない。

所見: これらは「コードを関係論理・SAT に直接翻訳する」道で、Kani の CBMC が実質同じ仕事を Rust の MIR（中間表現）に対してやっている。Rust にはこの目的の完成品がすでにあるので、uso800 が自前で Rust → SAT の翻訳器を作る理由はない。uso800 の役目は、仕様側の述語（ガード・効果・フレーム）と、ハーネスの形を出すところにある。

### 3.3 action → 実装の関数の契約への写し方（所見）

`action pay[o: Order] { o.status = Unpaid; o.status' = Paid }` の場合、uso800 の Lean 書き出しは次の 3 つを 1 つの関係にしている。

- ガード（`o.status = Unpaid`）: 事前の状態だけを見る式。
- 効果（`o.status' = Paid`）: 事後の状態の式。
- フレーム（触れていない `var` と、別の `o` の値は変わらない）: 書き出しが自動で足す。

実装の関数 `pay(&mut self, id) -> Result<(), E>` への契約は次のとおり。

| 仕様 | Rust の契約 |
|---|---|
| ガード | `requires`（成功の場合の前提）、および「`Ok` ⇔ ガード」（enabled の一致） |
| 効果 + フレーム | `ensures`: `α(post) = update(α(pre), …)` または `step_pay(α(pre), α(post), o)` |
| 拒否 | `Err` なら `α(post) = α(pre)`（stuttering）。仕様が許す操作を拒まない（完全性）も別に調べる |
| 状態の不変条件（`fact`・型の制約） | `α(pre)` について仮定し、`α(post)` について確かめる（帰納的）。「実装の内部の不変条件」は別に要る |

要点は、契約が実装の内部（`Vec` の中身）ではなく、`α` ごしの述語になること。契約を「述語を呼ぶ関数」の形にすると、同じ述語を Kani のハーネス・Verus の `spec fn`・Lean の定理で共有できる（所見）。

## 4. 実験の結果

環境: この環境（Linux）。作業は `/tmp/claude-0/r28-a/` だけ。リポジトリのファイルは変えていない。

### 4.1 Kani の導入

```
$ cargo install --locked kani-verifier
  Installed package `kani-verifier v0.68.0` (executables `cargo-kani`, `kani`)
$ cargo kani setup
  ... nightly-2026-08-21-x86_64-unknown-linux-gnu installed - rustc 1.100.0-nightly
[5/5] Successfully completed Kani first-time setup.
```

ネットワークの失敗はなかった。`cargo install` は数分（コンパイル）、`setup` は専用の nightly（rustc 1.100.0-nightly）を入れる。CLAUDE.md にある CI の Rust は 1.100 で、版は近い。Kani は自分の nightly を使うので、プロジェクトの stable とは別に動く（所見: 手元の Rust の版とは独立だが、ディスクは食う）。

### 4.2 ハーネス

`examples/order-impl/src/shop.rs` を、スクラッチのクレート `proj/` にコピーした。変更は 3 点だけ。(1) `Status` と `Bug` に `#[cfg_attr(kani, derive(kani::Arbitrary))]` を付けた。(2) 状態を任意にするため、`#[cfg(kani)]` の `set_for_proof` を足した（`orders` が非公開のため）。(3) `src/proofs.rs` にハーネスを書いた。

ハーネスの骨子（抜粋。抽象化関数 `alpha` は `trace.rs` の `abstract_state` と同じ形）:

```rust
fn guard(op: Op, a: &Abs, o: usize) -> bool {          // 仕様のガード
    match op {
        Op::Pay    => a.status[o] == Status::Unpaid,
        Op::Ship   => a.status[o] == Status::Paid,
        Op::Cancel => matches!(a.status[o], Status::Unpaid | Status::Paid),
        Op::Refund => a.status[o] == Status::Cancelled && !a.refunded[o],
    }
}
fn effect_frame(op, pre, post, o) -> bool { /* pre の o だけを更新したものが post と等しい */ }

#[kani::proof] #[kani::unwind(4)]
fn step_refines_spec() {
    let mut s = init_shop(BUG);          // 2 注文。status と refunded は任意（kani::any）
    let op = /* 4 操作のどれか（任意） */; let id: usize = kani::any(); kani::assume(id < 2);
    let pre = alpha(&s);  let r = s.apply(op, id);  let post = alpha(&s);
    if guard(op, &pre, id) { assert!(r.is_ok()); assert!(effect_frame(op, &pre, &post, id)); }
    else                   { assert!(r.is_err()); assert!(post == pre); }
}
```

つまり「任意の状態・任意の操作・任意の注文」について、ガードが成り立てば成功して効果とフレームが仕様どおり、成り立たなければ拒んで状態が変わらない、を 1 つのハーネスで確かめる。`Shop` の中の `Vec` と `Result` はそのまま通った。

### 4.3 結果

正しい実装（`bug = None`）:

```
SUMMARY:  ** 0 of 1179 failed (12 unreachable)
VERIFICATION:- SUCCESSFUL
Verification Time: 6.780157s
Manual Harness Summary:  Complete - 1 successfully verified harnesses, 0 failures, 1 total.
```

わざと壊した 7 版（`Bug` の各値を `Some(...)` にした）。失敗した表明は次のとおり。

| 入れた間違い | 失敗した表明 | 意味 |
|---|---|---|
| ShipUnpaid | `r.is_err()` | ガードを破って成功した（受理しすぎ） |
| PayCancelled | `r.is_err()` | 同上 |
| CancelShipped | `r.is_err()` | 同上（`ShippedIsFinal` を破る原因） |
| DoubleRefund | `r.is_err()` | 同上 |
| StrictCancel | `r.is_ok()` | 仕様が許す操作を拒んだ（厳しすぎ。完全性） |
| RefundRewritesStatus | `effect_frame(...)` | フレーム（`status` に触れない）を破った |
| CancelTouchesNext | `effect_frame(...)` | フレーム（別の注文を変えない）を破った |

7 つとも見つかり、正しい版は通った。`order-impl` の既存のテスト（`trace`・`testgen`・部分ログ）が見つけているものと同じ 7 つで、見つけ方が「ログの範囲」から「有界の状態の全部」に変わった。

### 4.4 この実験の限界

- 範囲は **注文 2 件・1 ステップ**。`Vec` の長さ（`unwind(4)`）と状態の個数に有界である。注文の数を増やすと状態が増える（`kani::any_vec` や、数を変えた複数のハーネスで調べる）。
- 「任意の状態」から始めるので、到達できない状態で失敗する偽の反例が出うる。仕様の `fact`・型の制約・不変条件を `kani::assume` として足す必要がある（この例では不要だった）。
- ハーネスの「ガード」と「効果」は **手で書いた**。uso800 の `.uso` から機械的に出したものではない。ここが一番の作業になる（5 章の A の費用）。
- 活性（`EveryOrderShips` など）と、複数のステップにまたがる性質は調べていない。帰納的な 1 ステップの検査なので、安全性だけが対象。
- スレッド・非同期・外部の入出力があると、そのままでは扱えない（所見）。

## 5. uso800 への示唆

### 候補 A: `.uso` の action から Kani のハーネスを生成する（おすすめ）

- **何の話か**: `uso800 kani` のような生成コマンド（または `testgen` の出力形式の 1 つ）で、各 `action` の「ガード・効果・フレーム」を Rust の述語に出し、実装の呼び出しと抽象化関数をつなぐハーネスの雛形を作る。抽象化関数 `alpha` と、実装の操作を呼ぶ `apply` は人が書く（`examples/order-impl/src/trace.rs` の `abstract_state` と同じ立場）。4 章の手書きのハーネスの自動版。
- **よい点**: (1) 追加の注釈が実装に要らない。(2) 導入が軽い（`cargo install`）。(3) `trace`・`testgen` で見つかる 7 つの間違いを、網羅的に見つけた（4 章）。(4) 述語は Lean の書き出しと同じ式の木から出せるので、既存の実装の延長。(5) 結果に「注文 N 件・unwind n まで」を出す流儀に合う。(6) MIT/Apache-2.0 で、Kani 自体は同梱しない。
- **気になる点**: (1) 有界である（無界の保証ではない）。(2) 関係の式を実行できる Rust の述語に翻訳するのが主な費用。有限の宇宙の上の `all`/`some`/`in`/`+`/`.`/`'` ぐらいの断片から始め、推移閉包・集合の濃度などは範囲外にして診断を出すのがよい（所見）。(3) 仕様の `fact`・不変条件を `assume` に、その逆（実装が保つ不変条件）を `assert` にする扱いを決める必要がある。(4) 抽象化関数が間違っていれば、見つかるのは写し方のずれだけ（12.6 と同じ）。(5) Kani は Linux/Mac のみ。独自の nightly を入れる。契約・ループ契約は実験的。(6) 活性と複数ステップは対象外。
- **信頼の根**: Kani/CBMC・ハーネスの生成（述語の翻訳）・抽象化関数・有界（注文の数・unwind）。
- **おすすめ**: 試作する価値が高い。最初の範囲は「`enum` と `lone`/`one` の `var` フィールドだけの仕様」（`order.uso` と同じ種類）に絞る。出力は述語とハーネスの雛形、実行は利用者が `cargo kani` で行う（uso800 は Kani を呼ばない。MCP から呼ぶのは後でよい）。

### 候補 B: Verus・Creusot の契約を生成する

- **何の話か**: 3.3 の表のとおり、`requires`・`ensures` を出す。Verus なら `spec fn` の述語と `ensures`、Creusot なら Pearlite の `#[requires]`・`#[ensures]`。
- **よい点**: 無界の保証（任意の大きさの `Vec` でも）。ループ・再帰を含む実装でも、不変条件を人か AI が書けば通る。Verus は大型の実績がある。AI による証明の生成が進んでいる（AutoVerus ほか。要旨のみ）。
- **気になる点**: (1) 実装を Verus の方言に書き直す（`verus!{}` の中）か、Pearlite の注釈を付ける必要がある。既存の実装には侵襲的。(2) 証明の人手（補題・ループ不変条件）が重い。Kani のように丸投げでは通らない。(3) 道具ごとに対応する Rust の範囲が違い、実装が範囲外だと使えない。(4) ライセンスは Verus が MIT、Creusot が LGPL 2.1（確認済み）。導入は Verus がリポジトリのビルド、Creusot は OCaml・Why3 が要り重い。(5) 道具が 2 つに分かれ、保守が二重になる。
- **信頼の根**: Z3 または Why3 + SMT・道具の翻訳・契約と抽象化関数。
- **おすすめ**: 生成はしない。A の述語を、道具が読める形で出す「契約の雛形」を将来の選択肢に残すだけにする。実装側がすでに Verus か Creusot を使っているときだけ、述語の出力形式を足す。

### 候補 C: Aeneas で Rust を Lean にし、uso800 の Lean 書き出しと詳細化の定理でつなぐ

- **何の話か**: `charon cargo --preset=aeneas` と `aeneas -backend lean` で実装を Lean の関数にし、`uso800 lean` の書き出し（`OrderInst`・`pay`・`step`）に対して、「実装の各操作が、抽象化関数ごしに、仕様の action の関係に含まれる」を Lean の定理にする。12.6 の「1 つめの道」を具体にしたもの。12.6 の [案]「操作ごとの『ガードと効果』の補題の雛形」の延長にある。
- **よい点**: 無界の保証（注文の数に依らない）で、Lean のカーネルが検査する。uso800 の「反例なし／証明済み」と同じ土台の上に、実装の定理を置ける。Aeneas の出力を使う事例がある（暗号・Linux の一部。ベンダーの報告）。AI の証明器で補題を埋める道が現実になってきた（2605.30106）。
- **気になる点**: (1) 安全な Rust の一部だけ。unsafe・並行は不可、ループ・トレイトにも制約がある。(2) 表現のずれ: uso800 の書き出しは、時刻 0/1 の値を持つ `Bool` の関数の束（`OrderInst`）で、Aeneas の出力は `Result` を返す純関数。抽象化関数を `OrderInst` に写す橋の補題が要る。無界にするには、`univ : List α` の有限の宇宙を実装の `Vec` の添字に結ぶ必要がある。(3) 導入が重い（OCaml 5・opam・Charon の固定版・Lean のパッケージ）。Lean の版のずれの報告もある。(4) 定理の証明が必要。雛形は出せても、すべては自動にならない。(5) uso800 の Lean 書き出しは有界のスコープごと（`Fin 6` など）なので、「任意の大きさ」の定理にするには、書き出しの形を変える必要が出るかもしれない（所見。未調査）。
- **信頼の根**: Charon/Aeneas の翻訳（Rust の意味の写し）・Lean のカーネル・抽象化関数・書き出しが仕様の意味を写していること（8.13 の信頼の根と同じ）。
- **おすすめ**: A の次。`order-impl` の `cancel` 1 つだけを対象に、Aeneas で Lean に出して、手で定理を書いて、費用（行数・時間・詰まる所）を測る小さな試作から始める。結果を見て、書き出しに雛形を足すか決める。

### 候補 D: 既存の実装との突き合わせ（`testgen`・`trace`）に Kani のハーネスを加えるだけの最小案

- **何の話か**: A の簡略版。述語は生成せず、`testgen` が出している「ケースの表」を `#[kani::proof]` の形に変換して、有限のケースを `kani::any()` に広げる。
- **よい点**: 述語の翻訳が要らない。
- **気になる点**: 「ガード・効果・フレーム」を式として持たないので、全入力の検査にならない（ケースの表を広げただけになる）。A の価値の大半が出ない（所見）。
- **おすすめ**: 採らない。

### まとめ（どの順で）

1. 候補 A を、`order.uso` と同じ範囲の断片で試作する（`examples/order-impl` に `kani` のハーネスを足して、既存の 7 つの間違いが全部見つかることを受け入れ条件にする）。
2. 候補 C を、`cancel` 1 つで費用を測る。
3. 候補 B は、述語の出力形式を足す程度。
4. 12.6 の文を、実装まで証明できない（いまの uso800 は）という言い方のまま、「Kani は有界の網羅、Aeneas は Lean の証明」と言い分けて書き足す。docs/manual を変えるときは、`scripts/docs-sync-check.mjs` に注意する（CLAUDE.md の決まり）。

どれも [案] で、確認の上で決める。実装の言語は Rust 以外（TypeScript など）にも広がるが、この調査は Rust だけを扱った。

## 出典

- Kani の README（MIT/Apache-2.0・導入）: https://raw.githubusercontent.com/model-checking/kani/main/README.md
- Kani の関数契約: https://model-checking.github.io/kani/reference/experimental/contracts.html
- Kani のループ契約: https://model-checking.github.io/kani/reference/experimental/loop-contracts.html
- Kani: A Model Checker for Rust（ASE 2026 産業トラック。要旨のみ）: https://arxiv.org/abs/2607.01504
- Verifying the Rust Standard Library（要旨のみ）: https://arxiv.org/pdf/2606.17374
- Verify Rust std の承認済みの道具: https://model-checking.github.io/verify-rust-std/tools.html
- ESBMC が Verify Rust std に加わった記事（Rust Foundation）: https://rustfoundation.org/media/expanding-the-rust-formal-verification-ecosystem-welcoming-esbmc/
- Verus（GitHub）: https://github.com/verus-lang/verus
- Verus のガイド: https://verus-lang.github.io/verus/guide/
- Verus: A Practical Foundation for Systems Verification（要旨のみ）: https://www.microsoft.com/en-us/research/publication/verus-a-practical-foundation-for-systems-verification/
- Verus の文献一覧: https://verus-lang.github.io/verus/publications-and-projects
- Creusot の README: https://raw.githubusercontent.com/creusot-rs/creusot/master/README.md
- Aeneas（GitHub）: https://github.com/AeneasVerif/aeneas
- A Rust-to-Lean Verification Pipeline with AI Provers（RV。2026 年 5 月）: https://arxiv.org/abs/2605.30106
- Verifying Linux's Rust Code: From Binder To Lean 4（RV のブログ。ベンダーの主張）: https://runtimeverification.com/blog/verifying-linux-rust-code-from-binder-to-lean4
- hax のブログ（2026）: https://hax.cryspen.com/blog/archive/2026/
- hax の README: https://raw.githubusercontent.com/cryspen/hax/main/README.md
- Flux: Liquid Types for Rust（PLDI 2023）: https://arxiv.org/abs/2207.04034
- Prusti プロジェクト（要旨のみ）: https://link.springer.com/10.1007/978-3-031-06773-0_5
- TestEra（要旨のみ）: https://users.ece.utexas.edu/%7Ekhurshid/papers/TestEra-ASE-J.pdf
- TACO（Galeotti ら。TSE 2013。要旨のみ）: https://www.st.cs.uni-saarland.de/publications/files/galeotti-tse-2013.pdf
- JForge の学位論文（MIT。要旨のみ）: https://dspace.mit.edu/bitstream/1721.1/33097/2/62220045-MIT.pdf

## 確かめ直し（Round 28 第 2 段）

確かめ直した日: 2026-12-01。別の担当が一次資料（公式ページ・arXiv の本文・各リポジトリの LICENSE と README・crates.io）を開き直し、実験を再実行した。

### 再現した実験

- 4 章の Kani の実験を、`/tmp/claude-0/r28-a/proj` で再実行した（確認済み）。Kani 0.68.0・CBMC 6.11.0。正しい実装は 1179 件の検査のうち 0 件が失敗（12 件は到達不能）で「検証成功」。検証時間は 5.9〜6.0 秒（文書の 6.8 秒と同程度）。わざと壊した 7 版は 7 つとも失敗し、失敗した検査は文書の表と同じ（`r.is_err()` が 4 版、`r.is_ok()` が `StrictCancel`、`effect_frame` が 2 版）。いずれも失敗は 1 件だけ。
- 注意: 失敗した版の出力には、`Check N:` や `Description` の行が大量に並び、その中の `Description` には検証と関係のない行（`__rust_alloc` の表明など）も混ざる。見るべきなのは `Failed Checks:` の行と `SUMMARY` の失敗数である。この文書を書いた担当の `bugs.out` は、その行だけを抜き出した形だった。
- 4.3 の「6.8 秒。コンパイルを含む」は誤り。`Verification Time` は CBMC の時間で、コンパイルは含まない（キャッシュありの再実行で全体は約 9 秒）。本文を直した。

### 直した所

| 何を | 資料 | 直し方 |
|---|---|---|
| 「変更ごとに 16,000 を超えるハーネスが検証される」（2.2） | arXiv 2606.17374 の PDF の本文（要旨には数字がない） | 誤り。16,748 件は自動生成された数で、検証成功は 11,970 件。手書きは 725 件。各プルリクエストで全検証が走るのは本文で確認。書き換えた |
| ESBMC が承認済みの道具に入った年（2.1 の表・2.5） | Rust Foundation の記事（日付 2025-08-07） | 「2026 年」を「2025 年」に直した |
| Verus のライセンス | リポジトリの LICENSE | 未確認 → MIT（確認済み） |
| Creusot のライセンス | リポジトリの LICENSE | 未確認 → LGPL 2.1（確認済み） |
| Flux のライセンス | リポジトリの LICENSE | 未確認 → MIT（確認済み） |
| Aeneas・hax のライセンス | LICENSE.md・LICENSE・hax の README | Apache-2.0 を確認。Aeneas は README ではなく LICENSE.md が根拠 |
| Flux の「検証時間が桁違いに短い」 | arXiv 2207.04034 の要旨 | 「1 桁短い」（約 10 倍）に直した。仕様の行数が半分は要旨どおり。Prusti のほうが表現力が高いとの但し書きを足した |
| Prusti の「Docker のイメージは 4 年以上更新なし」 | GitHub のページ | 「4 年以上」は確かめられず。README は Docker の導入に unmaintained と付けるだけで、リポジトリは archive されていない。そう書き直した（最新の commit の日付は未確認のまま） |
| Kani の Stacked/Tree Borrows | 論文本文（arXiv 2607.01504 の PDF） | 要旨のみ → 本文で確認済み（モデル化しない。スレッド・async も対象外） |
| Verify Rust std の承認済みの道具 | 2606.17374 の本文 | Kani・ESBMC・Flux・VeriFast を確認。Verus・Creusot は審査中と分かった |
| Verus の「全機能を扱うつもりはない」「壊れた機能もある」 | ガイドと README | ガイドの「support all Rust features and libraries は意図しない」、README の「Features may be broken and/or missing」を確認 |
| Verus の SOSP 2024 の数字（3〜61 倍・6.1K 行・31K 行） | Microsoft Research の論文ページ | 確認済み（要旨）。OSDI 2024・SOSP 2025 の事例も文献一覧で確認 |
| RV の経験報告の日付、Binder の記事 | arXiv 2605.30106（2026-05-28。v2 は 07-02）、RV のブログ（2026-08-05） | 確認済み。Binder は逆直列化の部分だけで、`size_of` の公理が残り、union は作り直した版という限定を足した |

### 確かめられたもの（直さなかった）

Kani の README（MIT/Apache-2.0・導入・Linux/Mac）、関数契約・ループ契約の属性とフラグ・`while let` 未対応・`decreases` の既知の不具合・副作用を検査しない点、Aeneas の対応範囲（Lean と HOL4 が最も成熟、ループ・トレイト・unsafe・並行の制約）、hax 0.4 の Lean の裏方（Charon + Aeneas）、RV の経験報告の内容（Plonky3・RISC Zero・Aristotle・Aleph・Lean のカーネルの引用）、Creusot の導入手順と CreuSAT・Krabka。

### 確かめられなかったもの（未確認のまま）

Prusti の最新の commit の日付、TestEra・TACO・JForge の内容（要旨のみのまま）、Karun・Squander・Korat（未確認のまま）、AutoVerus などの LLM による証明（要旨のみのまま）、Flux の学位論文（2025）、FMCAD 2026 のチュートリアル。

### 結論への影響

1 章の要点と 5 章のおすすめ（A を先に、C は費用を測る、B は雛形まで）は変わらない。直したのは数字（16,000 の件、ESBMC の年、「コンパイルを含む」）とライセンスだけで、設計の判断を動かすものではない。ライセンスが確かめられたので、B の「導入・ライセンスが未確認」という気になる点は消えた（Creusot は LGPL 2.1 なので、uso800 が同梱せずに道具として呼ぶだけなら問題は小さいが、法的な判断は所見）。
