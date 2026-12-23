<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo-dark.svg">
  <img src="docs/brand/logo-light.svg" width="320" alt="uso800 のロゴ（00 が大きな目になっている）">
</picture>

# uso800（嘘八百）

[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/nok-Inc-jp/uso800-public/badge)](https://scorecard.dev/viewer/?uri=github.com/nok-Inc-jp/uso800-public)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18429/badge)](https://www.bestpractices.dev/projects/18429)

uso800 は、ソフトウェアの仕様に潜む「嘘」を見つける、Rust 製の仕様検証言語です。ここでいう嘘とは、仕様の中の矛盾や、「こうなるはず」が破れてしまう具体的な状況のことです。

仕様を `.uso` ファイルに書いて `uso800 check` を実行すると、「はず」を破る状況を機械が探します。見つかれば、誰が何を持っているときに破れるのかを、1 つの具体的な例（反例）で見せます。

## 30 秒で分かる例

社内の文書を誰が読めるかを、ロール（役割）と権限で決めるとします。「スタッフは機密の文書を読めない」はずです。[examples/perm.uso](examples/perm.uso) では、この「はず」を次のように書いています。

```uso
assert StaffCannotReadSecret {
  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]
}

check StaffCannotReadSecret for 4, 3 bits
```

調べると、破れる状況が見つかります（出力から、関係のある行だけを抜き出しました）。

```text
$ uso800 check examples/perm.uso
0o0 嘘はっけん！ StaffCannotReadSecret は守られていません
  関係:
    grants    R0 -> P0, R0 -> P1
    roles     Admin -> R0, S0 -> R0
    level     D0 -> Secret, D1 -> Internal, D2 -> Internal, D3 -> Internal
    readable  D0 -> P1

  s = S0、d = D0 のとき StaffCannotReadSecret が成り立ちません
```

スタッフ `S0` は、管理者と同じロール `R0` を持っています。`R0` には権限 `P1` があり、`P1` があれば機密の文書 `D0` を読めます。この仕様には、「機密の文書を読める権限を、スタッフのロールに持たせない」という決まりがどこにもありませんでした。

この仕様を直して、嘘が見つからなくなるまでの流れは、[入門](docs/manual/02-tutorial.md)で 1 つずつたどれます。

## こんなときに使う

- **権限やデータの決まりを確かめたい**: 読めてはいけない人が読める組み合わせや、親子関係の循環を探します
- **状態の移り変わりを確かめたい**: 出荷したあとの注文がキャンセルされないか、途中で行き止まりにならないかを調べます（[examples/order.uso](examples/order.uso)）
- **要件の抜けやあいまいさに気づきたい**: 要件の表と仕様を突き合わせ、読み方が分かれる文では、答えが分かれる例を出します
- **実装が仕様どおりに動いているかを見たい**: 実装のログを仕様に照らしたり、仕様からテストケースを作ったりします

## 入れ方と最初の検査

Rust の stable が要ります（1.100 で確かめています）。Java は要りません。

リポジトリを取ってきて入れると、見本もすぐに試せます。

```sh
git clone https://github.com/nok-Inc-jp/uso800-public
cd uso800-public
cargo install --path crates/uso800-cli --locked
uso800 check examples/perm.uso
```

上の例と同じ「嘘はっけん！」が出れば、準備はできています。嘘が見つかったときの終了コードは 1 です。

コマンドだけが要るときは、次の 1 行で入ります。

```sh
cargo install --git https://github.com/nok-Inc-jp/uso800-public uso800-cli --locked
```

Linux（x86_64、glibc 2.34 以上）なら、Rust を入れなくても使えます。[GitHub のリリース](https://github.com/nok-Inc-jp/uso800-public/releases)から `uso800-v0.1.1-x86_64-unknown-linux-gnu.tar.gz` を取ってきて展開すると、`uso800` コマンドが入っています。このリポジトリのワークフローが作ったファイルかどうかは、GitHub の CLI で確かめられます。

```sh
gh attestation verify uso800-v0.1.1-x86_64-unknown-linux-gnu.tar.gz --repo nok-Inc-jp/uso800-public
```

表示の言い回しは少し遊んでいます。`--plain` を付けると真面目な言い方になり、`--json` を付けるとほかのプログラムから読めます。

## できること

### 仕様を調べる

```sh
uso800 check examples/order.uso   # 「はず」を破る反例を探す
uso800 run   examples/perm.uso    # 仕様を満たす例を探す
uso800 test  examples/perm.uso    # 仕様に書いたテストを実行する
```

データの構造に加えて、状態が変わっていく流れ（時相）、整数、文字列も扱えます。書き方は[言語リファレンス](docs/manual/03-language.md)にあります。要件の文から始めるときは、`uso800 req` と `uso800 formalize` を使います（[要件から始める使い方](docs/guide/requirements-howto.md)）。

### 証明へつなぐ

`uso800 lean` は、仕様と反例を定理証明支援系 Lean 4 のコードに書き出します。証明そのものは、人か AI が書きます。先に反例を探しておけば、成り立たない定理を証明しようとして時間を使わずに済みます（[Lean 4 と証明書](docs/manual/08-lean-certificate.md)）。

### 実装と比べる

- `uso800 trace`: 実装のログが、仕様で許される動きかを調べます
- `uso800 testgen`: 仕様から、実装のテストケースを作ります
- `uso800 export`: 仕様から、Kani（Rust の検証の道具）のハーネスと、TypeScript で実行できる仕様を書き出します

手順は[実装のずれを探す手引き](docs/guide/implementation-testing.md)に、動く例は [Rust 版](examples/order-impl/)と [TypeScript 版](examples/order-impl-ts/)にあります。

### AI の道具やブラウザから使う

`uso800 mcp` は、MCP に対応した AI の道具から使えるサーバーです（[登録のしかた](docs/manual/06-commands.md#622-mcp-のツール)）。ブラウザ版は、手元でビルドして開きます。反例が図で見え、仕様は外に送られません（[ブラウザ版の使い方](web/README.md)）。

## 分かること・分からないこと

**「反例なし」は、「仕様が正しい」という意味ではありません。** uso800 は、ユーザーは 4 人まで、文書は 4 つまで、のように大きさの上限（スコープ）を決めて、その中を調べます。上限の外に反例が残っている可能性はあります。そのため、結果には、どこまで調べたかを必ず出します。

小さなスコープでも役に立つのは、仕様の間違いの多くが小さな例で現れる、という経験則があるからです。トレースの長さを限らない検査（`--unbounded`）もありますが、「もの」の数には、こちらでも上限があります。

考え方は、仕様検証の道具 Alloy から受け継ぎました。ただし、文法は独自なので、Alloy のファイルはそのままでは読めません。整数の桁あふれの扱いなど、意味が違う所もあります。違いとできないことは、[はじめに](docs/manual/00-introduction.md)に詳しく書いています。

## いまの状態

設計と試作の途中の版（0.1.1）です。ここまでに挙げた機能は動きますが、文法やコマンドは、これから変わることがあります。版ごとの変更は [CHANGELOG.md](CHANGELOG.md) に書いています。文書は日本語だけです。

## もっと知る

- はじめて使う: [入門](docs/manual/02-tutorial.md)と、図つきの[用語集](docs/manual/glossary/README.md)
- 仕様書を話題から探す: [仕様書の目次](docs/manual/README.md)
- 実物の設定や規則を調べる: [実物のソフトウェアを検査する手引き](docs/guide/real-software-howto.md)
- 設計や画面を調べる: [設計を調べる手引き](docs/guide/design-verification.md)と [UI を調べる手引き](docs/guide/ui-verification.md)
- 内部のしくみを知る: [内部の設計](docs/manual/10-internals.md)と[自己検査](docs/manual/11-selfcheck.md)

## 連絡・貢献・安全性

- バグの報告と要望: [GitHub の Issue](https://github.com/nok-Inc-jp/uso800-public/issues)
- 脆弱性: Issue には書かず、[SECURITY.md](SECURITY.md) の手順で非公開で知らせてください
- 貢献のしかた: [CONTRIBUTING.md](CONTRIBUTING.md)
- 部品表（SBOM）: 使っている crate の一覧を [sbom/](sbom/) に置いています（CycloneDX と SPDX）。リリースにも付けています

## 謝辞

Alloy・Forge・Electrum・Quint の考え方に着想を得た、独自の実装です。これらのコードは使っていません。

## 公開版について

このリポジトリは、開発用の非公開のリポジトリから作った公開版です。ほかのソフトウェアを検査した記録（事例・報告）と、開発の記録（決定事項・経緯・バグの一覧）は入れていません。文書の中の「ある事例」「非公開の事例」は、その記録を指します。

## ライセンス

[MIT License](LICENSE) です。
