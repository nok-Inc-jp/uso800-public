---
name: uso800-implementation
description: uso800 の仕様を Lean 4 に書き出して証明する、仕様から実装のテストケースを作る（testgen）、実装のログが仕様どおりかを照らす（trace）。仕様と実装のずれ（Rust・TypeScript などの実装の矛盾）を洗い出したい、仕様を Lean で証明したいときに使う。
when_to_use: 「Lean に書き出して」「sorry を数えて」「実装が仕様どおりか調べて」「テストケースを作って」「ログを仕様に照らして」
---

# 仕様を証明に、実装を仕様に照らす

先に uso800-spec-check スキルの流れで、仕様が `parse` を通り、`check` の反例を潰してあることを前提にします。正本は `.uso` で、実装は Rust・TypeScript など別の言語のものです。

## 守ること

- 有界の結果は証明ではない。**Lean で `sorry` なしに閉じたものだけ**を「証明した」と言う。
- **定理の文を変えない。** 証明が通らないとき、定理を弱める・前提を足す・`axiom` や `native_decide` で逃げる、をしない。通らないなら、どこで詰まったかをユーザーに伝える。
- どこまで調べたか（trace なら状態の数・遷移の数、testgen なら scope・steps・count）を必ず添える。

## 使う MCP ツール

- `lean_export` — 仕様を Lean 4 のコードに書き出す（`lean` に Lean のソース、`stats` に定理の数・反例と例の数、`warnings` に空振り・書き出せなかった反例、書き出せない形は `diagnostics` に E06xx）
- `trace_check` — 実装のログ（状態のトレース、JSON）が仕様で許されるかを調べる
- `testgen` — 仕様から、実装のテストケース（accept と reject）を作る
- `simulate` — 仕様をランダムにたどらせて、不変条件・assert の反例（長いトレースでだけ破れるもの）を探す。乱択なので、見つからなくても成り立つとは言えない。`violation.log` は `trace_check` に渡せる
- `enabled_actions` — ある状態（ログの途中、反例の状態）で、どの操作がどの引数で起こせるか
- `check` — 反例探し。書き出しの前にも後にも使う
- `diff_spec` — 仕様を変えたときの強さの変化

## A. Lean に書き出して証明する

1. `uso800 check` で反例がないことを確かめる。`check inductive` で不変条件が帰納的かも確かめる（uso800-spec-check の 8）。
2. 書き出す: MCP の `lean_export`（`path` か `source`、`module`、速くしたいときは `no_results: true`）で `lean` のテキストを受け取り、`lean/Examples/Spec.lean` に保存する。CLI なら `uso800 lean spec.uso --out lean --module Examples.Spec --plain`。既定では check・run・test expect の結果（スコープと反例）も定理の注釈に入る。定義と定理の文だけがほしいときは `--no-results`。
   - `ok` が `false` なら `diagnostics` を読む（E06xx は「まだ Lean に書き出せない形」。仕様を書き換えるか、その部分を `.uso` の側で確かめる）。`truncated` が `true` なら `max_chars` を増やして取り直す（切り詰めた Lean は保存しない）。
   - `stats.examples` は反例・例の `example … := by decide`（Lean のカーネルが検算する）、`stats.theorems` は `sorry` つきの定理、`stats.refuted` は反例があって定理にしなかった数。`warnings` の E0610（空振り）・E0611（時相の反例を書き出せない）は報告する。
   - `always P` の表明は、帰納法の骨組み（`X_init`・`X_step` の 2 つだけが `sorry`、本体は帰納法で閉じてある）になる。整数の仕様でも同じ（`X_inv` は「`P` の偽の側が成り立たない」）。
3. 生成された `.lean` では、check は `theorem … := by sorry` になっている。`sorry` を 1 つずつ証明で置き換える。**定理の文はそのまま**。
4. `lake build`（Lean は `~/.elan/bin`）で通すことを確かめる。
5. 終わったら `sorry`・`axiom`・`native_decide` の数を数える（例: `grep -cE 'sorry|axiom|native_decide' lean/Examples/Spec.lean`）。**0 でなければ「証明した」と言わない**。残りの数と場所を報告する。
6. 空振り（E0331）の仕様は前提が矛盾しているので、証明が通っても意味がない。`check` の診断で E0331 が出ていないことを確かめる。

## B. 実装のテストケースを作る

`uso800 testgen spec.uso --count 5 --steps 6 --out cases.json`

- `accept`: 仕様で到達できる動き。実装は同じ動きを受け入れなければならない。
- `reject`: ガードが偽の操作（構造だけの仕様なら invariant を 1 つ破るインスタンス）。実装は拒まなければならない。
- ケースの形は `trace` に渡すログと同じ。実装のテストに `cases[]` を読ませ、`accept` は `actions` どおりに実装を動かし、実装の状態をログの形で書き出させる。
- 結果は有界（scope・steps・count のスコープ）。「このテストが通る = 実装が正しい」ではない。

## C. 実装のログを仕様に照らす

`uso800 trace spec.uso impl-log.json`（`-` で標準入力）。終了コード 0 = ずれなし、1 = ずれあり、2 = 仕様かログの誤り。

- ログの形: `sigs`・`static`・`states`・`actions`（例は `examples/conformance/*.json`、詳細は `docs/spec/conformance.md`）。
- `diverges` のときは、最初のずれの場所（状態の番号と action）と理由を日本語で要約する。仕様と実装のどちらが誤りかは決めつけず、ユーザーに確かめる。
- **部分ログ**: 実装が一部の値しか記録していなければ、その値を `null`（未知）にするか、記録しないフィールドを最上位の `"unobserved": ["refunded"]` に並べる。省略は「空」の意味になるので、未知は必ず `null` か `unobserved` で書く。未知があると SAT で埋め方を探し、`conforms` なら埋め方（`result.partial.completion`）、`diverges` なら矛盾に関わる制約（`result.partial.core`）が返る。
- 有限のログなので、活性（`eventually` など）は調べない。

## 往復の確かめ方

`testgen` → 実装で再生 → 実装のログ → `trace`、で `conforms` を確かめる。`conforms` は「このログについて」の話で、実装全体の正しさではない。

## uso800 が見つからないとき

`/uso800:doctor` を実行する。入れ方は `cargo install --path crates/uso800-cli`（リポジトリ内）か `cargo install --git https://github.com/nok-Inc-jp/uso800-public uso800-cli`。Lean は elan（`~/.elan/bin`）が別に要る。
