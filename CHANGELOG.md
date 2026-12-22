# 変更の記録（Changelog）

版ごとの主な変更を書きます。版の付け方は [Semantic Versioning](https://semver.org/lang/ja/) に従います（1.0.0 までは、0.x の間で互換のない変更が入ることがあります）。

## [未公開]

まだありません。

## [0.1.0] - 2026-12-22

最初の公開版です。

### できること

- **仕様の検査**: `uso800 check`（反例を探す）・`run`（例を探す）・`test`・`eval`。構造・状態遷移（時相）・整数・文字列を扱います。部分集合の sig・過去の演算子・モジュール・列・部分インスタンスも使えます
- **無界の検査**: `check inductive`（不変条件が帰納的か）と、活性の性質の検査（公平性つき）
- **Lean 4 との組み合わせ**: `uso800 lean` で、仕様と反例を Lean の定義と定理の文に書き出します。「反例なし」には LRAT の証明書（`--certify`）を付けられます
- **実装とのずれを探す**: `uso800 trace`（実装のログを仕様に照らす。ITF も読みます）・`testgen`（テストケースを作る）・シミュレーション
- **実装への書き出し**: `uso800 export kani|ts`（Kani のハーネスと、TypeScript の実行できるモデル）・`refines`（詳細化の有界の検査）
- **要件から始める**: `uso800 req check`（要件と仕様の突き合わせ）・`diff`・`hook`・`formalize`（式の候補の分かれ目の例・要件の表や SQL・OpenAPI からの下書き）
- **使い方**: CLI（`--plain` で遊びのない表示）・MCP サーバー（`uso800 mcp`）・Claude Code のプラグイン（`plugin/`）・ブラウザ版（WASM。`web/`）
- **ソルバー**: 標準は純 Rust の BatSat。feature `cadical` で CaDiCaL に切り替えられます

### 品質と安全

- 自己検査: メタモルフィックテスト・ファザー（cargo-fuzz と、種を固定したファザー）・変異テスト・Alloy 6.2.0 との突き合わせ
- **部品表（SBOM）**: `sbom/uso800.cdx.json`（CycloneDX 1.6）と `sbom/uso800.spdx.json`（SPDX 2.3）。`uso800` コマンドとブラウザ版が使う crate 110 個（うち 15 個は feature `cadical` のときだけ）の版・ライセンス・SHA-256・依存の関係を書いています。`Cargo.lock` から `node scripts/sbom.mjs` で作り、このリリースにも付けています
- **リリースの添付**: Linux x86_64 の `uso800` コマンド・部品表・`SHA256SUMS`・来歴（SLSA の build provenance）の署名つきの束（Sigstore。`uso800-v0.1.0.sigstore.json`）。`gh attestation verify <ファイル> --repo nok-Inc-jp/uso800-public` で確かめられます
- OpenSSF Scorecard への対応: Actions のハッシュ固定・最小の権限・CodeQL・Dependabot・[SECURITY.md](https://github.com/nok-Inc-jp/uso800-public/blob/main/SECURITY.md)・依存に公表された脆弱性がないかの点検（`node scripts/vuln-check.mjs`）
- ライセンス: [MIT License](https://github.com/nok-Inc-jp/uso800-public/blob/main/LICENSE)

### 公表された脆弱性の直し

ありません。

[未公開]: https://github.com/nok-Inc-jp/uso800-public/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/nok-Inc-jp/uso800-public/releases/tag/v0.1.0
