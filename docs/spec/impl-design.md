# 実装とデザインの形式検証 草案（Round 28）

この草案は、uso800 の検証を「仕様」の段から、**設計**・**実装**・**UI のデザイン**の段へ広げる設計です。Round 28 は調査ラウンドで、決めるのは人です。**Round 29 で、ユーザーが選んだ 4 つを実装しました**: 2.1〜2.4（`refines` の有界の検査。細部は 2.7）、3.1・3.2・3.4（`uso800 export kani`・`uso800 export ts`。docs/manual/07-conformance.md の 7.12）、2.5・4.1・4.2 の見本と手引き。各節の「実装した（Round 29）」「見本と手引きを作った（Round 29）」に細部があります。それ以外（2.3 の無界・活性、2.6、3.3、3.5 の「ガードの項ごとの拒否」、3.6、4.1 の `util/screen`、4.3 など）は、まだ未実装（[案]）です。**Round 31 で、2.5 の外のデータの入口（`--inst-from`）と、3.5 の操作ごとの網羅（`--cover`）を足しました**。

根拠の調査は次の 4 つです（どれも第 2 段で確かめ直した）。

- [16. Rust の実装そのものの検証](../research/16-rust-impl-verification.md)（Kani の実験つき）
- [17. Rust 以外の言語の実装と、言語によらない方法](../research/17-impl-verification-other-langs.md)（fast-check の実験つき）
- [18. ソフトウェアの設計の検証](../research/18-design-verification.md)（詳細化を今の文法で書いた実験つき）
- [19. UI のデザインの検証](../research/19-ui-design-verification.md)（画面遷移を今の文法で書いた実験つき）

まとめは [20. Round 28 のまとめ](../research/20-round28-summary.md) にあります。

## 1. 考え方: どの段も「詳細化」

設計・実装・UI のデザインは、どれも「仕様より細かいもの（具象）が、仕様（抽象）の許す動きしかしないか」という同じ問いになります。この問いを**詳細化**（refinement）と呼びます。

```mermaid
flowchart LR
  spec["仕様（抽象）<br/>X.uso"]
  design["設計（具象）<br/>X.design.uso"]
  rust["実装（Rust）"]
  other["実装（TS・Python など）"]
  figma["UI のデザイン<br/>Figma のフロー"]
  web["UI の実装<br/>ブラウザの画面"]
  design -- "refines<br/>（uso800 の SAT）" --> spec
  rust -- "抽象化関数＋Kani<br/>（有界の網羅）" --> spec
  rust -. "Aeneas → Lean<br/>（証明・試作）" .-> spec
  other -- "実行できるモデル・監視<br/>（テスト）" --> spec
  figma -- "取り込み → inst<br/>（SAT・評価器）" --> spec
  web -- "Playwright のログ → trace<br/>（テスト）" --> spec
```

どの矢印も、次の 2 つでできています。

1. **抽象化関数** α: 具象の状態 → 抽象の状態。人が書く（設計なら `.uso` の関数、実装なら Rust・TS の関数、UI なら画面の識別子の写し）
2. **1 歩の責務**: 具象の 1 歩が、α のもとで抽象の 0 歩（スタッター）か 1 歩に写ること。Event-B の分け方にならって、責務を 4 つに名前を付けて出す

| 責務 | 意味 | 破れたときに分かること |
|---|---|---|
| `GRD` | 具象の操作が起こせるなら、写した先で抽象の操作も起こせる | 具象がゆるすぎる（抽象が禁じることを許す） |
| `SIM` | 具象の操作の結果を写すと、抽象の操作の結果（効果＋フレーム）と一致する | 効果の誤り・触れてはいけない値の変更 |
| `INV` | 抽象の不変条件と、抽象と具象をつなぐ条件（糊の不変条件）が保たれる | 写せない状態に入る |
| `EN` | 抽象の操作が起こせる状態では、具象もどれかの操作を起こせる（実装なら「`Ok` ⇔ ガード」） | 具象が厳しすぎる（デッドロック・正しい要求を拒む） |

`EN` は Event-B の標準の責務にはありません。実装の検査（16 の実験の `StrictCancel`、`trace` の「拒みすぎ」）で効いたので、uso800 では最初から入れます [案 r28-001]。

段ごとに、検査の強さと信頼の根が違います。これを結果に必ず出します（「有界検査の結果には、どこまで調べたかを必ず出す」の決まりの延長）。

| 段 | 検査の強さ | 信頼の根 |
|---|---|---|
| 設計（`refines`） | 有界（のちに帰納で無界） | uso800 の翻訳・SAT・写像 |
| 実装（Rust・Kani） | 有界の網羅（状態の大きさと unwind まで全部） | Kani/CBMC・生成した述語・抽象化関数 |
| 実装（Rust・Aeneas） | 無界の証明 | Charon/Aeneas の翻訳・Lean のカーネル・抽象化関数 |
| 実装（TS など） | テスト（網羅の基準つき） | 実行できるモデルの生成・抽象化関数・生成器 |
| UI のデザイン（Figma） | 取り込んだインスタンスについて全部 | 取り込み・Figma の API |
| UI の実装（Playwright） | 辿ったログの範囲 | ログの計装・抽象化関数 |

## 2. 設計の段: `refines`

**Round 29 で、2.1〜2.4（`refines` の有界の検査）を実装した。** 実装で決めた細部は 2.7、書き方は [grammar.md の 24 章](grammar.md#24-設計の詳細化refinescheck-refinementround-29)、手引きは [guide/refines-howto.md](../guide/refines-howto.md)。以下の 2.2 の例は草案の書き方で、実装では `map Order.status[o] = …`（持ち主の名前を `[o]` で書く）、抽象の名前は `A/Status`、`A.pay[o]` の別名と操作の間は `.` と書く。

### 2.1 何を足すか [案 r28-002]

抽象の `.uso`・具象の `.uso`・写像を書いて、具象が抽象を詳細化するかを検査します。18 の実験で、今の文法でも「具象だけを `var` に持ち、抽象を写像の関数で導く」形なら 1 歩のシミュレーションを有界で書けると確かめました。ただし不便な所が 4 つあり、これを解くのが `refines` です。

1. 抽象の遷移を `action` から使い回せず、`pred` に二重に書く（`action` の本体から別の操作の発生は E0430）
2. 1 歩のシミュレーションは `'` を含むので、`unbounded steps`（E0390）と `check inductive`（E0420）が断る
3. `open` で抽象を取り込むと、抽象の `action`・`init` が具象と同じ遷移系に混ざる
4. 反例が責務の名前で出ない

### 2.2 書き方（例。構文は [案 r28-003]）

```uso
// order-2phase.uso（具象: 支払いを承認と確定の 2 段に分けた設計）
refines "order.uso" as A {
  map Order.status = absStatus[o.cs]      // 抽象の var を、具象の式で決める（関数の写像）
  action auth[o]    stutters              // 抽象にとってはスタッター
  action capture[o] simulates A.pay[o]    // 具象の操作 → 抽象の操作（引数の対応）
  action ship[o]    simulates A.ship[o]
  action void[o]    simulates A.cancel[o]
}
check refinement for 2 Order, 8 steps
```

- `refines` のブロックは、抽象の仕様を**別の遷移系**として読みます。抽象の `action`・`init`・`invariant` は具象の系には加わらず、責務の式の材料としてだけ使います
- 写像（`map`）は、最初は**関数**に限ります（抽象の `var` の値を具象の式で決める）。関係の写像（後ろ向きのシミュレーション・予言変数）は後回しにします [案 r28-004]
- 抽象の `var` の全部に `map` が要ります。抜けは型検査の誤りにします
- 具象の操作ごとに、`simulates`（抽象の 1 歩）か `stutters`（抽象の 0 歩）を書きます。書かない操作は誤りにします（黙ってスタッター扱いにしない）

### 2.3 調べ方

- **有界**: 具象の系の上で、各責務を `always` の性質として SAT で調べます。翻訳では、抽象の状態は写像で導くので、宇宙は具象の 1 つで足ります（18 の実験と同じ形）
- **無界** [案 r28-005]: 責務は「1 歩の帰納」（状態の対の性質）なので、`check inductive` を状態の対の式まで広げれば無界にできる見込みです。最初は有界だけで出し、帰納は次の段にします
- **活性**: 抽象の `eventually` が、具象の公平性のもとで保たれるかを、別の責務 `LIVE` として調べます（18 の実験で、具象に足した操作がスタッターになり、進みが公平性に頼ることが表に出た）

### 2.4 結果の形

`check` の結果 JSON に、責務の名前と、具象の操作・抽象の操作の対を足します [案 r28-006]。

```json
{
  "status": "counterexample",
  "refinement": {
    "obligation": "GRD",
    "concrete_action": "ship",
    "abstract_action": "A.ship",
    "abstract_before": { "Order.status": { "O0": "Unpaid" } }
  }
}
```

CLI の表示は「具象の `ship[O0]` は、抽象では `Unpaid → Shipped` で、抽象の `ship` のガードが成り立たない（GRD）」のように出します。

### 2.5 設計の規則（アーキテクチャ）[案 r28-007]

層の違反・循環依存・機密の流れのような規則は、今の文法でそのまま書けます（関係と推移閉包）。足すのは入口だけです。

- まず、見本（`examples/design/`）と手引きを足します。新しい構文は足しません
- **見本と手引きを作った（Round 29）**: 見本は `examples/design/layers.uso`（層の違反・循環依存・機密の流れ。規則どうしが矛盾しないか・空でないかを `run` で、言えるはずのことを `check` で調べる）と `examples/design/derived-refinement.uso`（2.1 の導出型の詳細化）、手引きは [設計を調べる手引き](../guide/design-verification.md)。壊した版で反例が出ることは `scripts/examples-design-ui-test.mjs` が確かめる
- 依存グラフなどの外のデータを JSON で読む入口は、**作った（Round 31）**: `uso800 check rules.uso --inst-from deps.json`（`run`・`eval` も。MCP は `inst_from`）。JSON は `inst` の宣言に直して、`inst` のないコマンドに付ける（[grammar.md の 20.10](grammar.md)）。見本は `examples/design/deps.uso` と `deps-good.json`・`deps-bad.json`。名指しした部品の集合を部分集合の sig にしたいという事例の要望も、`inst` が根の 1 つの部分集合 sig に対応して（20.4）、満たした
- uso800 の強みは、規則そのものの検査（規則どうしが矛盾しないか、空でないか）にあります。実データの照合だけなら、ArchUnit などの専用の道具のほうが向きます

### 2.6 要件の表との追跡 [案 r28-008]

要件ファイルの表に `設計` の列を足し、`REQ-ID` から「設計の `.uso` の宣言」と「`refines` の責務」をたどれるようにします。`uso800 req check` と `uso800 diff` が設計の列も調べます。`refines` の後に作ります（単独では列に書く中身がない）。

### 2.7 実装した（Round 29）

- **構文**（[案 r28-003] を実装で決めた）: `refines "抽象.uso" as A { map シグ.フィールド[x] = 式  action 具象の操作[引数] simulates A.抽象の操作[式…]  action 具象の操作[引数] stutters }` と、`check refinement for スコープ`。`refines`・`map`・`simulates`・`stutters` は**予約語にしない**（決まった場所だけで特別に読む。予約語の一覧・`docs-sync-check` は変えていない）。`map` で持ち主の名前を省くと `this`。`simulates` の別名は `.` でも `/` でもよい。`refines` は 1 つのファイルに 1 つ。抽象の仕様に `refines` があるものは断る（連鎖は 1 段ずつ）
- **作り方**: 構文解析・`open` の展開のあと、型検査の前に、`fun`・`pred`・`assert`・`check` に書き下ろす（`crates/uso800-core/src/refine.rs`）。型検査・翻訳・求解・結果の組み立てには、新しい意味を足していない。責務は、具象の系の上の `always` の表明で、どの具象の操作の遷移かは操作の発生（21 章）で言う。抽象の仕様は、型検査を単独で通し、フレームの情報（3.10.1）を型検査の結果から取る
- **名前**: 抽象の sig のうち、具象に同じ名前の sig があるものは重ねる（同じ原子の集まり。スコープは具象の指定）。ほかの抽象の名前は `A/名前`。重ねた sig の抽象のフィールドは、具象には足さず、`map` の式を値とする関数 `refine/map/シグ.フィールド[x]` に置き換える（`x.f'` は呼び出しを `'` で包む）。抽象の静的なフィールドは、具象に同じ名前のフィールドがあればそれ、なければ `map`
- **責務** [案 r28-001 の `EN` を含む]: `INIT`・`INV`・`GRD`・`SIM`・`EN`。名前は `refine/INIT`・`refine/INV/名前`・`refine/GRD/c@A.a`・`refine/SIM/c@A.a`・`refine/SIM/c@stutter`・`refine/EN`。`INV` には、抽象の不変条件のほかに、`map` の値が型と多重度（`one`・`lone`・`some`）を守ることも入る。`EN` のガードは「本体のうち `'`・時相の演算子・発生を含まない連言」で、`check deadlock` と同じ近似（抽象のガードだけ成り立って本体を満たす次の状態がない場合は、`EN` が偽の反例を出しうる。具象の側は、ガードだけ満たして本体を満たす次の状態がない場合に、見逃しうる）
- **診断**（[案]。番号は帯の中の案）: `E0440`（宣言）・`E0441`（`map`）・`E0442`（操作の対応）・`E0443`（`unbounded steps` など断る指定）・`E0444`（まだ扱えない形）・`E0445`（警告。`simulates` されない抽象の操作）。抽象のファイルがない・開けない・パスの形は `E0801`・`E0808`・`E0810`。Lean は `E0603`
- **結果**（[案 r28-006]）: 結果 JSON に `refinement`（`obligation`・`concrete_action`・`abstract_action`・`stutter`・`abstract_invariant`。反例のときは `at_state`・`args`・`abstract_before`・`abstract_after`）。草案の `{ "Order.status": { "O0": "Unpaid" } }` ではなく、状態の `relations` と同じ形（`RelationJson`）の配列にした（図・DOT・ほかの道具が同じ読み方をできる）。CLI は見出しに責務の名前と操作の対を出し、反例の説明を責務の言葉にする
- **見本**: `examples/design/order-2phase.uso`（反例なし。`examples/order.uso` を詳細化する。支払いを承認と確定の 2 段にした設計）。わざと誤った版（`GRD`・`SIM`・`INIT`・`INV`・`EN` がそれぞれ破れる）は `crates/uso800-cli/tests/refines_cmd.rs`
- **実装しなかったこと**: 無界（`check inductive` の拡張。[案 r28-005]）、活性（`LIVE`）、関係の写像（[案 r28-004]）、複数の `refines`、抽象の `var sig`、矢印の型のフィールドの `map`、Lean への書き出し、要件の表の `設計` の列（[案 r28-008]）

## 3. 実装の段

### 3.1 共通の土台: 操作の述語の書き出し [案 r28-009]

どの言語でも、要るのは「`action` のガード・効果・フレームを、その言語で実行できる述語にしたもの」です。Lean への書き出しは、すでに `action` を「本体とフレーム」の関係として出しています。同じ式の木から、Rust と TypeScript の述語も出します。

- 対象の断片は、最初は `order.uso` と同じ種類に絞ります: `enum`、`lone`・`one` の `var` フィールド、`all`・`some`・`in`・`=`・`+`・`.`・`'`。推移閉包・集合の濃度・列などは、範囲外の診断を出します（Lean の `E06xx` と同じ流儀）
- 抽象化関数は人が書きます。uso800 は型（抽象の状態の構造体）と、述語と、雛形だけを出します

**実装した（Round 29。ユーザーが作ることを決めた。名前や細部は実装で決めた）**:

- crate `uso800-export`（`uso800-lean` と同じ立場。`uso800_core::model::Model` を読む）。CLI は `uso800 export kani|ts <file.uso> [--out FILE]`。MCP のツールは足していない
- 対象の断片: `enum`・根の sig（`extends` も `in` もない）・`one sig`・sig か `enum` を指す 1 項のフィールド（`one`・`lone`・`some`・`set`。`var` でもそうでなくてもよい）・引数つきの `action`（引数は 1 つの原子）・`invariant`・`init`、式は `all`・`some`・`no`・`one`・`lone`・`in`・`=`・`!=`・`+`・`-`・`&`・`.`・`x.f'`・`and`・`or`・`not`・`implies`・`iff`・`if`・`let`・述語と関数の呼び出し
- 範囲外は新しい診断の帯 **E11xx**（`E1101` 書き出せない宣言・式、`E1102` 原子が多すぎる〔Rust は 64 個、TypeScript は 30 個〕、`E1103` 警告: 書き出さなかった `invariant`・`assert`）。docs/manual/05-results.md の 5.6.12
- 表し方: 原子は全体で 1 本の連番（宇宙）に並べ、集合は「どの原子を含むか」のビット列（Rust は `u64`、TypeScript は `number`）。状態の型 `State` は、フィールドごとに持ち主の原子の番号順の配列（`one` は値、`lone` は `Option`・`null`、`some`・`set` は `bool` の配列・値の配列）。`var` でないフィールドも持つ（どの操作でも変わらない）。enum は Rust の `enum`・TypeScript の文字列の和型
- 原子の数は「ちょうどこの数」の有界。`--scope`（`3`・`3 Order, 2 Item`・`Order=3,Item=2`）か、`--cmd` で選んだコマンドのスコープ。省くと最初のコマンドのスコープ（`order.uso` は `3 Order, 2 Item`）
- 意味: ガード `guard_X` は、本体の最上位の連言のうち今の状態だけを見る式（`ActionDef::guard`。`check deadlock` と同じ近似）。1 回の遷移 `step_X` は、本体の全体と、フレーム（docs/manual/03-language.md の 3.10.1。引数 `x` について `x.f'` が出てくれば `f` の `x` の行だけ自由、`f'` が出てこなければ変わらない、それ以外の形は課さない）と、`var` でないフィールドが変わらないこと
- 意味の二重化を防ぐ差分テスト（3.4）を、Rust 側（`examples/order-impl/tests/export_diff.rs`）と TypeScript 側（`scripts/export-ts-test.mjs`）に置いた

### 3.2 Rust: Kani のハーネスの生成 [案 r28-010]

16 の実験で、手書きのハーネスが、正しい実装を 6.8 秒で検証し、わざと壊した 7 版をどれも反例で見つけました（`trace`・`testgen` が見つける間違いと同じ 7 つ。ただし「見つけたログの範囲」ではなく「有界の全入力」で）。これを生成します。

```sh
uso800 export kani order.uso --out tests/kani_order.rs   # 名前は [案]
cargo kani                                                # 実行は利用者
```

- 出すもの: 抽象の状態の型、各 `action` の述語（`guard_pay(&A, o)`・`step_pay(&A, &A, o)`）、操作ごとのハーネスの雛形（任意の状態・任意の引数で、`Ok` ⇔ ガード、成功なら `step` が成り立つ、失敗なら状態は変わらない）
- 人が書くもの: 抽象化関数 `alpha(&impl) -> A` と、実装の操作を呼ぶ `apply`（`examples/order-impl/src/trace.rs` の `abstract_state` と同じ立場）
- 到達できない状態からの偽の反例を避けるため、仕様の `invariant` を `kani::assume` に入れます。実装が不変条件を保つことは、別のハーネスで `assert` します
- uso800 は Kani を同梱せず、呼びもしません（MCP から呼ぶのは後）。結果に「注文 N 件・unwind n まで」を出す流儀は、生成したハーネスのコメントと、手引きで守ります
- 受け入れ条件: `examples/order-impl` に生成したハーネスを置き、既存の 7 つの間違い（`BUG=…`）が全部見つかること

**実装した（Round 29）**:

- コマンドは `uso800 export kani <file.uso> [--out FILE] [--scope SPEC | --cmd NAME|INDEX] [--impl PATH] [--unwind N]`。出力は 1 つの Rust のファイル（`examples/order-impl/src/spec_order.rs`）。名前は案の `export kani` をそのまま使った
- 出すもの: 状態の型 `State`・`enum`・`guard_X`・`step_X`・`init`・`invariants`、人が書く `trait Concrete`（`from_abstract`・`alpha`・`representable`・`apply_X`）、操作ごとの検査 `check_X`（成功 ⇔ ガード・成功なら `step_X` と `invariant`・失敗なら状態は変わらない）、`#[cfg(kani)]` の `proof_X`。人が書くのは `Concrete` の実装だけ（案の「抽象化関数と apply を持つ trait の実装」）
- `representable`（案にはなかった）: 仕様は許すが実装の型に入らない状態を、Kani の前提から外す。`examples/order-impl` では `refunded` が `bool`（仕様は自分以外の注文も指せる）と、品物の組み合わせ（可変長の `Vec` が記号的になって検証が遅くなる）を外している
- 間違いの切り替え: `ORDER_BUG=cancel-shipped cargo kani`（コンパイル時の環境変数。`examples/order-impl/src/spec_impl.rs` の `BUG`）。`cargo test` では `thread_local` の上書き（Kani のときは使わない）
- 範囲: `--unwind` を省くと、持ち主の原子の数などから決める。注文 3 件・品物 2 個では、手元の 16 GB の環境で CBMC がメモリを使い切った。受け入れの範囲は注文 2 件・品物 1 個・unwind 4
- 手で回すスクリプト `scripts/kani-order-impl.sh`（`check-all` には入れない。Kani は手元に入っていることが前提）。結果（Kani 0.68.0・CBMC 6.11.0。手元の 4 コア・16 GB で、ハーネスを 2 つずつ並べて回した）: 正しい実装は 4 つのハーネスがすべて通り（215 秒）、間違えた 7 版はどれも、1 つのハーネスだけが破れた（`ship-unpaid`→`proof_ship`、`pay-cancelled`→`proof_pay`、`cancel-shipped`・`strict-cancel`・`cancel-touches-next`→`proof_cancel`、`refund-rewrites-status`・`double-refund`→`proof_refund`。126〜238 秒）。研究 16 の手書きのハーネス（6.8 秒）より遅いのは、生成した述語が集合のビット列で一般に書かれていることと、実装の状態を `Vec` で作り直す `from_abstract` による
- workspace のビルド・テストは Kani なしで通る（Kani の部分は `#[cfg(kani)]`。使う crate は `[lints.rust] unexpected_cfgs` で `cfg(kani)` を許す）

### 3.3 Rust: Aeneas → Lean の試作 [案 r28-011]

`order-impl` の `cancel` 1 つだけを Aeneas で Lean に出し、uso800 の Lean への書き出しと「実装の操作は、抽象化関数ごしに仕様の操作の関係に含まれる」の定理でつなぎます。費用（行数・時間・詰まった所）を測るのが目的で、機能にはしません。道具が重く（OCaml・Charon の固定版）、安全な Rust の一部しか扱えないためです。

### 3.4 Rust 以外: 実行できるモデルと監視 [案 r28-012]

TypeScript・Python・Go・Java には、いま実用になる「証明」の道具がそろっていません（17）。現実的なのは、抽象化関数とモデルを突き合わせるテストです（AWS ShardStore は、モデルと検査の道具が実装の約 20% で、本番の前に 16 件を止めた）。17 の実験では、モデルを手で写すと約 40 行の二重管理になり、生成器の作り方しだいで「ゆるすぎる」間違いを 50 回中 0 回しか見つけませんでした。

そこで、仕様から実行できるモデルを出します。

```sh
uso800 export model order.uso --lang ts --out src/order.model.ts   # 名前は [案]
```

- 出すもの: 抽象の状態の型、操作ごとの `enabled`・`step`、不変条件の判定、fast-check（Python なら Hypothesis）のモデルベーステストの雛形（**拒むべき操作も生成する**。17 の実験で効いた）
- **実行時の監視**: 過去の演算子（`before`・`once`・`historically`・`since`・`triggered`）だけの性質は、1 状態ずつ更新する監視器にできます（1 つ前の値を持つだけ）。これを同じモデルに入れ、本番やステージングで常駐できるようにします。未来の演算子（`eventually` など）は監視できないので、範囲外の診断にします
- **二重の意味を防ぐ**: 生成したモデルと uso800 の評価器の意味がずれる危険があります。`simulate` の結果を生成したモデルで再生し、`trace` の判定と一致するかを差分テストにします（`scripts/simulate-test.mjs` の延長）
- 最初は TypeScript だけにします（`examples/order-impl-ts` がある）

**実装した（Round 29）**:

- コマンドは `uso800 export ts <file.uso> [--out FILE] [--pbt FILE] [--scope SPEC | --cmd NAME|INDEX]`（案の `export model --lang ts` ではなく、`export kani` と並べた）。出力は依存のない 1 つの TypeScript（`examples/order-impl-ts/order.model.ts`）。Node の型の剥がしでそのまま動く書き方（`enum`・名前空間・引数のプロパティを使わず、`import` に `.ts` を付ける）。Node 22.23 で確かめた
- 出すもの: `State`・`guard_X`・`step_X`・`init`・`invariants`・`ACTIONS`・`allOps`（引数の全部の組。拒むべき操作を含む）・`enabled`・`same_state`・`Monitor`・`decode_log`・`check_log`（`trace` と同じ判定）・`Sut`・`run_ops`（操作の列を仕様に照らす）
- fast-check の雛形は `--pbt FILE`（`model_test`。操作は `allOps()` の全部から選ぶので、拒むべき操作も生成する）。依存なしで同じ検査を回す `examples/order-impl-ts/model-check.ts` と、fast-check の `mbt.ts` を例に置いた。fast-check は `npm install` が要るので、`mbt.ts` は手で回す
- 実行時の監視器 `Monitor.step(state)`: 過去の演算子（`before`・`once`・`historically`・`since`・`triggered`）だけの `assert` と `invariant` を、状態を 1 つずつ渡して調べる。過去の演算子ごとに 1 つ前の値だけを覚える（`since`・`triggered` は左右の式の値から再帰的に、`before` は 1 つ前の式の値）。過去の演算子の中で量化子の変数を読むときは、変数の値の組ごとに覚える（`let`・述語の引数の変数を読む形は E1103）。`assert` の先頭の `always P` は「すべての状態で P」、`always` がなければ「最初の状態で」。未来の演算子を含む `assert` は E1103 で書き出さない
- 差分テスト `scripts/export-ts-test.mjs`（`check-all.sh` の check ジョブの段に入れた）: `uso800 simulate` のケース（accept・reject）と、そのログを 1 か所だけ変えた変異で、`trace` の判定とモデルの `check_log` の判定が一致すること。過去の演算子の `assert` は `invariant` に書き直した仕様で、`trace` と監視器の判定が一致すること。`order.uso` と `examples/export/library.uso` で回す
- TypeScript の集合は 31 ビットの `number` なので、原子は 30 個まで（E1102）

### 3.5 `testgen` の網羅の基準 [案 r28-013]

`testgen` に `--cover` を足し、何を網羅したかを結果に出します。候補は、遷移（操作ごと）・遷移の対・ガードの項ごとの拒否・状態の新しさ。最初は「ガードの項ごとの拒否」から作ります（ゆるすぎる間違いを見つける力が、17 の実験でいちばん効いた所）。

- **一部を作った（Round 31）**: 「遷移（操作ごと）」の網羅を作った。`testgen --cover ACTION[,ACTION…]` は、accept のトレースがどれも指定した操作を含むようにし、`simulate --cover` は指定の操作を先に選ぶ（`--weight ACTION=N` で操作の選びやすさも変えられる）。結果に操作ごとの出現の数（網羅の表）が付く（[conformance.md の 4 章の末尾と 11.2](conformance.md)）。実際のソフトウェアの 100 件で、ある操作が 0 回・別の操作が 453 回だった偏りを、これで直せる
- **「ガードの項ごとの拒否」を作った（Round 33）**: `testgen` の reject を、ガードの項のうちちょうど 1 つだけが偽のものにして項ごとに 1 件ずつ選び、結果に項ごとの網羅（`reject_coverage`）を付けた。偽にできない項は、そう書く（`unfalsifiable`）。`--single-term` で 1 項だけ偽のものだけを出す。あわせて、accept のトレースは操作の列が互いに違うものを先に選ぶ。細部は [conformance.md の 4 章](conformance.md)
- 「遷移の対」「状態の新しさ」の網羅は、まだ [案] のまま

### 3.6 そのほか（後回し）

- Python（Hypothesis）・Go（rapid）・Java（jqwik）の手引き。ログの形は同じなので小さい。まず Python 1 つ [案 r28-014]
- Verus・Creusot・CrossHair・Nagini・Gobra・JML の契約の生成は、作りません。3.1 の述語の出力の形を足すだけにとどめ、実装側がその道具を使っているときだけ付き合います [案 r28-015]
- ログの逐次検査（`trace --follow`）は、需要を聞いてから [案 r28-016]

## 4. UI のデザインの段

### 4.1 画面遷移の標準ライブラリと性質の型集 [案 r28-017]

19 の実験で、画面を `enum`、今の画面を `var`、画面ごとの操作を `action` にすれば、「削除は確認を経る」「モーダルはいつか閉じる」「行き止まりがない」を今の文法のまま検査でき、わざと壊した 3 つの版もどれも反例で見つかりました。新しい機能は要りません。書き方をそろえるために、標準ライブラリ `util/screen` と、性質の型集を足します。

- 型: 画面・モーダル・遷移（画面の対）・戻る操作
- 性質の型集（「直前の操作」は、ゴースト変数でなく操作の発生 `confirmDelete[u]` で書く。発生は有界の `check` の表明に書ける）: 破壊的な操作の前に確認がある・モーダルは閉じられる・行き止まりがない・誰からも入れない画面がない（遷移の閉包で静的に調べる）
- **見本と手引きを作った（Round 29）**: `examples/ui/screens.uso`（画面は `enum`・今の画面は `var`・操作は `action`。確認の前置・モーダルの出口・行き止まり・到達できない画面）と `examples/ui/screens-static.uso`（遷移の表の閉包）、手引きは [UI を調べる手引き](../guide/ui-verification.md)。`util/screen`（標準ライブラリ）はまだない。確認の前置は、ゴースト変数なしで「項目が消える遷移のときの画面は確認の画面」と書けた
- 注意を書く: 「どの画面からもホームに戻れる」は、分岐の時間の性質（CTL の AG EF）で、LTL では書けません。遷移のグラフの閉包（静的）か、強い公平性つきの `eventually` で近づけます。分岐の時間の検査そのものを足すかは、別に決めます [案 r28-018]

### 4.2 UI の実装との一致: Playwright のログ → `trace` [案 r28-019]

コードを足さず、手引きと見本で始めます。Playwright で画面を辿り、画面の識別子と操作を `trace` のログの形（`sigs`・`states`・`actions`）で書き出して、仕様に照らします。拒まれるべき操作を試すテスト（`testgen` の reject のケース）も Playwright で再生します。見本はブラウザで動く小さな画面にし、`scripts/web-e2e.cjs` と同じく手元で回します。

**見本と手引きを作った（Round 29）**: `examples/ui/app/`（依存なしの小さな画面。`?bug=skip-confirm`・`?bug=login-anytime` で壊した版になる）・`examples/ui/app/walk.cjs`（Playwright で画面を辿ってログを書き、`testgen` の accept を再生し、reject は「その操作のボタンが画面にあって押せるか」で調べる）・`examples/ui/ci.sh`。手引きは [UI を調べる手引き](../guide/ui-verification.md)の 5 章。`scripts/check-all.sh` のブラウザの段で回す

### 4.3 Figma からの取り込み [案 r28-020]

Figma の REST API のノードには、プロトタイプの遷移（`interactions`。きっかけと動作の組）と開始点（`flowStartingPoints`）があります。公式の MCP サーバーの読み取りのツールには遷移を返すものがなく、ファイルを調べる `use_figma` で `reactions` が読めるかは確かめていません。そこで次の順にします。

1. 実際の Figma のファイルで、REST API と MCP（`use_figma`）から遷移が取れるかを確かめる（ファイルを借りる必要がある）
2. 取れたら、REST API の JSON から、画面と遷移のインスタンス（`inst`）を作る取り込み（`uso800 import figma`。名前は [案]）を作る。uso800 は Figma に接続せず、利用者が取った JSON を読む
3. 取り込んだインスタンスに 4.1 の性質を当てる。デザイン（Figma）と実装（Playwright のログ）を同じ仕様に照らせば、デザインと実装のずれも見つかる

色のコントラスト・トークンの整合は、既存の lint のほうが向きます（WCAG のコントラストは小数の計算で、整数とビット幅の uso800 では書きにくい）。足しません [案 r28-021]。

## 5. 作る順（おすすめ）

| 順 | もの | 段 | 大きさ | 新しい構文 |
|---|---|---|---|---|
| 1 | 手引きと見本: 導出型の詳細化・層と依存の規則・画面遷移（`util/screen` の前に見本だけ）・Playwright → `trace` | 設計・UI | 小 | なし |
| 2 | 操作の述語の書き出し（3.1）と Kani のハーネスの生成（3.2） | 実装 | 中 | なし（CLI だけ） |
| 3 | `refines` の有界の検査（2.1〜2.4） | 設計 | 中〜大 | あり |
| 4 | `util/screen` と性質の型集（4.1） | UI | 小 | なし |
| 5 | 実行できるモデル（TS）と監視・モデルベーステストの雛形（3.4）、`testgen --cover`（3.5） | 実装 | 中 | なし |
| 6 | 要件の表の `設計` の列（2.6） | 設計 | 小 | なし |
| 7 | `refines` の帰納による無界（2.3） | 設計 | 中 | なし |
| 8 | Figma の確認と取り込み（4.3）、Aeneas の試作（3.3） | UI・実装 | 中 | なし |

## 6. 確認したいこと（[案] の一覧）

`docs/decisions.md` の Round 28 に、「何の話か・よい点・気になる点・おすすめ」つきで並べてあります。

## 7. 限界

- どの段でも、「仕様が要件を言い表していること」と「抽象化関数が正しいこと」は機械では確かめられません。抽象化関数が誤っていれば、見つかるのは写し方のずれだけです（12 章の 12.5 と同じ）
- Kani・`refines` の有界の検査は、スコープの外の反例を見逃します
- 実行できるモデル・Playwright のログは、テストです。証明ではありません
- 活性は、Kani・監視器では扱えません。`refines` の `LIVE` と、仕様の段の検査で扱います
