# 貢献のしかた（Contributing）

uso800 へのバグの報告・要望・Pull Request を歓迎します。ここに、送り方と、変更が満たすべき決まりをまとめます。

## バグの報告と要望

- バグと要望は、GitHub の Issue に書いてください: https://github.com/nok-Inc-jp/uso800-public/issues
- バグの報告には、次を入れてもらえると早く直せます
  - 版（`uso800 --version` の出力か、コミット）
  - 再現の手順（なるべく小さい仕様ファイルと、打ったコマンド）
  - 起きたことと、期待したこと
- **脆弱性は Issue に書かないでください**。[SECURITY.md](SECURITY.md) の手順で、非公開で知らせてください

## Pull Request の流れ

1. リポジトリを fork して、ブランチを切ります
2. 変更して、下の「マージの前に通すチェック」を手元で通します
3. `main` に向けて Pull Request を出します。何を・なぜ変えたかを書いてください
4. `main` は保護してあり、Pull Request を通してだけ変わります

公開のリポジトリ（`uso800-public`）は、開発用のリポジトリから作り直しています。公開のリポジトリで受け取った Pull Request は、開発用のリポジトリに取り込んでから、公開のリポジトリを作り直します。取り込んだことは、Pull Request にコメントで知らせます。

## 変更が満たすべき決まり

### コード

- Rust のコードは `cargo fmt` で整えます
- `cargo clippy --workspace --all-targets -- -D warnings` で、警告を 0 にします（警告はエラーとして扱います）
- Alloy・Forge などほかの実装のコードは持ち込みません。論文や仕様書を読んで、自分で書いてください（著作権のため）

### テスト

- **新しい機能と、バグの直しには、自動のテストを足します**。バグを直したときは、そのバグを再現するテスト（回帰テスト）を足します
- テストはすべて通してから出します。通らないものはマージしません
- テストの場所: 各 crate の `tests/`（CLI は `crates/uso800-cli/tests/`）、ファザーで見つけた入力は `crates/uso800-fuzz/tests/fuzz_regressions/`

### 依存

- 依存（`Cargo.lock`）を変えたら、`node scripts/sbom.mjs` で部品表（`sbom/`）を作り直して、同じ Pull Request に入れます。合っていないと `scripts/check-all.sh` が止まります
- ロックファイル（`Cargo.lock`・`package-lock.json`）を変えたら、`node scripts/vuln-check.mjs` で、入る版に公表された脆弱性がないかを調べます（[OSV](https://osv.dev) に聞きます）。1 件でもあると `scripts/check-all.sh` が止まります
- crates.io 以外（git・別のレジストリ）から来る crate は、部品表の作り方を決めていないので、足す前に Issue で相談してください

### 文書

- 実装と仕様書（`docs/manual/`・`docs/spec/`）のずれは作りません。振る舞いを変えたら、同じ Pull Request で仕様書も直します
- 言葉は [docs/manual/terms.md](docs/manual/terms.md) の表記の決まりにそろえます

## マージの前に通すチェック

まとめて回すときは、次の 1 つで足ります（Lean・Alloy・ブラウザなど重いものを飛ばす版です）。

```sh
QUICK=1 sh scripts/check-all.sh
```

少なくとも、次の 3 つは通してください。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

次の所を触ったときは、それぞれ下のものも回してください。

```sh
# Lean の書き出し（crates/uso800-lean・lean/）
(cd lean && lake build)
USO800_LEAN=1 cargo test -p uso800-lean --release

# CaDiCaL（feature cadical）・証明書
cargo test --workspace --features uso800-cli/cadical,uso800-core/cadical,uso800-sat/cadical

# ブラウザ版（web/・crates/uso800-wasm）
scripts/build-web.sh && node scripts/web-e2e.cjs target/web-shots
```

## ライセンス

送ってもらった変更は、このリポジトリと同じ [MIT License](LICENSE) で公開します。

---

## English summary

- Report bugs and request features in GitHub Issues: https://github.com/nok-Inc-jp/uso800-public/issues. Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md), not in Issues.
- To contribute, fork the repository, create a branch and open a pull request against `main`. `main` is protected and changes only through pull requests. The public repository is regenerated from the development repository, so merged changes are applied there first.
- Requirements: code formatted with `cargo fmt`; no warnings from `cargo clippy --workspace --all-targets -- -D warnings`; all tests pass (`cargo test --workspace`, or `QUICK=1 sh scripts/check-all.sh`).
- New functionality and every bug fix must come with automated tests (a regression test for bug fixes).
- If you change behaviour, update the reference documentation (`docs/manual/`, `docs/spec/`) in the same pull request.
- If you change dependencies (`Cargo.lock`), regenerate the SBOM in `sbom/` with `node scripts/sbom.mjs` in the same pull request.
- Do not copy code from other implementations such as Alloy or Forge.
- Contributions are licensed under the MIT License.
