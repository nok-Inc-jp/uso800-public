# uso800（嘘八百）

[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/nok-Inc-jp/uso800-public/badge)](https://scorecard.dev/viewer/?uri=github.com/nok-Inc-jp/uso800-public)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18429/badge)](https://www.bestpractices.dev/projects/18429)

ソフトウェア仕様の「嘘」を暴く、Rust 製の仕様検証言語です。

仕様のルールを守りつつ、わざとそれを破るデータ（反例）を、決まった大きさ（スコープ）の中で機械的に探します。

やり方は Alloy の考え方（関係で仕様を書き、小さなスコープの中を探す）を受け継いでいます。Java は要らず、単体のバイナリで動くことを目指します。

はじめて使うときは、[入門](docs/manual/02-tutorial.md)から読んでください。話題ごとの仕様書は [仕様書の目次](docs/manual/README.md)にあります。

```
uso800 check order.uso             # 反例（仕様の嘘）を探す
uso800 run   perm.uso              # 仕様を満たす例を探す
uso800 mcp                         # Claude Code から使う MCP サーバー
uso800 lean  perm.uso              # 仕様と反例を Lean 4 に書き出す
uso800 trace order.uso log.json    # 実装のログが仕様どおりかを調べる
uso800 export kani order.uso       # 仕様から Kani のハーネス（Rust）を書き出す（TypeScript は export ts）
```


## 目指すもの

- **構造と振る舞いの両方を検証する**：構造（データの整合性）に加えて、振る舞い（状態が変わる流れで、時相ともいいます）も扱う（Alloy 6 と同じ）
- **読みやすい文法とエラー**：Alloy 風の独自文法
- **ソルバーを差し替えられる**：標準は純 Rust の SAT ソルバー（BatSat）です。SAT ソルバーは、論理式が満たせるかを調べる部品です。CaDiCaL や Z3 も足せる設計です
- **3つの使い方**：CLI、Claude Code（プラグイン／MCP）、ブラウザ（WASM）

## 状況

設計と試作の途中です。決定事項を番号付きの回（Round）に分けて記録しながら、少しずつ仕様を決めています。いまは `uso800 check` / `run` / `test` / `eval` が、構造・状態遷移（時相）・整数・文字列を使う仕様で動きます。`uso800 mcp` で Claude Code から使えます。ブラウザ版は [web/](web/README.md) にあります。

Round 12 から、証明支援系の Lean 4 と組み合わせて使えます。`uso800 lean` で仕様を Lean の定義と定理の文に書き出します（反例は Lean でも検査します）。`check inductive` は、証明の前に、不変条件が帰納的か（最初の状態で成り立ち、1 つ遷移しても保たれるか）を調べます。詳しくは [Lean 4 との組み合わせ](docs/spec/lean4.md) を読んでください。

Rust・TypeScript などの実装とのずれは、`uso800 testgen`（テストケースを作る）と `uso800 trace`（実装のログを仕様に照らす）で見つけます。ログに記録していない値があっても、埋め方を探して調べます。詳しくは [実装とのずれを探す](docs/spec/conformance.md)を読んでください。

動く例と手順は、[実装のずれを探す手引き](docs/guide/implementation-testing.md)にあります。

要件を書くところから始めるときは、[要件から始める使い方](docs/guide/requirements-howto.md)を読んでください。`uso800 req check` で、要件と仕様を突き合わせます。要件の文を式にするところでは、`uso800 formalize` が手伝います。式の候補どうしで答えが分かれる例を探したり、要件の表や DB のスキーマから骨組みを作ったりします（[形式化の手助け](docs/manual/12-requirements-to-proof.md#128-形式化の手助け)）。

Rust の実装の例は `examples/order-impl/`、TypeScript 版は `examples/order-impl-ts/` です。仕様から Kani のハーネスと TypeScript の実行できる仕様を書き出す `uso800 export` は、[手引きの 15 章](docs/guide/implementation-testing.md)にあります。実装を、有界の全部の入力やテストで調べるものです。

Claude Code のプラグインは `plugin/` にあります（入れ方は [plugin/README.md](plugin/README.md)）。

- [Round 2 の調査](docs/research/00-round2-summary.md)
- [Alloy 機能トレーサビリティ](docs/traceability.html)（ブラウザで開いてください）
- [文法の草案](docs/spec/grammar.md)
- 開発は Claude Code で進めます（ルールは [CLAUDE.md](CLAUDE.md)）

## 入手と連絡

Rust（stable。1.100 で確かめています）が要ります。次のコマンドで `uso800` が入ります。

```sh
cargo install --git https://github.com/nok-Inc-jp/uso800-public uso800-cli --locked
```

手元に取ってきたときは、`cargo install --path crates/uso800-cli --locked` でも入ります。MCP サーバーを外すなら `--no-default-features` を付けます。Claude Code のプラグインの入れ方は [plugin/README.md](plugin/README.md) にあります。

- バグの報告と要望: [GitHub の Issue](https://github.com/nok-Inc-jp/uso800-public/issues)
- 脆弱性: Issue には書かず、[SECURITY.md](SECURITY.md) の手順で非公開で知らせてください
- 貢献のしかた: [CONTRIBUTING.md](CONTRIBUTING.md)
- 版ごとの変更: [CHANGELOG.md](CHANGELOG.md)
- 部品表（SBOM）: [sbom/](sbom/) に、使っている crate の一覧（版・ライセンス・SHA-256・依存の関係）を CycloneDX 1.6（`uso800.cdx.json`）と SPDX 2.3（`uso800.spdx.json`）の 2 つの形式で置いています。リリースにも同じものを付けます
- リリース: [GitHub のリリース](https://github.com/nok-Inc-jp/uso800-public/releases)に、Linux x86_64 の `uso800` コマンド・部品表・`SHA256SUMS`・来歴の署名（Sigstore。`*.sigstore.json`）を付けます。取ってきたファイルは `gh attestation verify <ファイル> --repo nok-Inc-jp/uso800-public` で、公開版のリリースのワークフローが作ったものかを確かめられます

## 謝辞

Alloy・Forge・Electrum・Quint の考え方に着想を得た独自の実装です。これらのコードは使っていません。

## 公開版について

このリポジトリは、開発用の非公開のリポジトリから作った公開版です。ほかのソフトウェアを検査した記録（事例・報告）と、開発の記録（決定事項・経緯・バグの一覧）は入れていません。文書の中の「ある事例」「非公開の事例」は、その記録を指します。

## ライセンス

[MIT License](LICENSE) です。脆弱性の知らせ方は [SECURITY.md](SECURITY.md) にあります。
