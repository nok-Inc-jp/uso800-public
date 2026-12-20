# uso800 仕様書

uso800（嘘八百）の仕様を、**話題の順**にまとめ直した文書です。専門用語は[用語集](glossary/README.md)で、図と例を使って説明します。

`docs/spec/` の草案は、ラウンドごとに書き足した**設計の記録**です。この仕様書は同じ中身を、はじめて読む人にも分かる順に並べ直します。各節から、根拠になった草案の章へリンクします。決まったことの正本は、これまでどおり `docs/decisions.md` です。

## 読む順番

- **はじめて触る人**: [0 章](00-introduction.md)、[用語集の「基本の考え方」](glossary/01-basics.md)、[2 章（入門）](02-tutorial.md)の順に読みます。分からない言葉が出たら、そのつど用語集を引いてください
- **uso800 で仕様を書く人**: [3 章](03-language.md)〜[6 章](06-commands.md)（言語・検査の意味・結果・コマンド）
- **実装と突き合わせたい人**: [7 章](07-conformance.md)と[手引き](../guide/implementation-testing.md)
- **要件から実装まで通して進めたい人**: [12 章](12-requirements-to-proof.md)（要件の書き方・見本・証明までの道筋・信頼の根）
- **実物のソフトウェア（設定・規則・依存・文書の数）を調べたい人**: [実物のソフトウェアを検査する手引き](../guide/real-software-howto.md)（事実を `--inst-from` で渡す型と、整数の換算）
- **設計・UI の画面を調べたい人**: [設計を調べる手引き](../guide/design-verification.md)（導出型の詳細化・層と依存の規則）と、[UI を調べる手引き](../guide/ui-verification.md)（画面遷移・Playwright の画面）
- **uso800 を作る人**: [10 章](10-internals.md)・[11 章](11-selfcheck.md)

## 目次

| 章 | 中身 | 読み手 |
|---|---|---|
| 0 | [はじめに](00-introduction.md)（uso800 とは何か・何ができて何ができないか） | はじめて触る人 |
| 1 | [用語集](glossary/README.md)（すべての用語を図と例で説明する） | すべての人 |
| 2 | [入門](02-tutorial.md)（`examples/perm.uso`・`examples/order.uso` を動かす） | はじめて触る人 |
| 3 | [言語リファレンス](03-language.md)（字句・宣言・式・整数・文字列・列・時相・モジュール・`inst`・テスト） | 仕様を書く人 |
| 4 | [検査の意味](04-semantics.md)（スコープ・有界の検査・ラッソ・帰納性・無界の検査・活性・公平性・最小の反例） | 仕様を書く人 |
| 5 | [結果の読み方](05-results.md)（結果 JSON・CLI の表示・DOT・終了コード・診断の番号の一覧） | 仕様を書く人 |
| 6 | [コマンドと MCP](06-commands.md) | 仕様を書く人 |
| 7 | [実装との突き合わせ](07-conformance.md)（`trace`・`testgen`・部分ログ・並行のログ・ITF・`simulate`） | 実装と突き合わせたい人 |
| 8 | [Lean 4 と証明書](08-lean-certificate.md) | 結果を証明で確かめたい人 |
| 9 | [ブラウザ版と Claude Code のプラグイン](09-web-plugin.md) | すべての人 |
| 10 | [内部の設計](10-internals.md)（変換の流れ・SAT・crate） | uso800 を作る人 |
| 11 | [自己検査](11-selfcheck.md)（メタモルフィック・ファジング・変異テスト・Alloy との突き合わせ） | uso800 を作る人 |
| 12 | [要件から証明まで](12-requirements-to-proof.md)（要件の書き方・見本・形式化の手助け・検査から証明・実装・変更の管理までの道筋・信頼の根） | 要件から実装まで通して進めたい人 |
| 付録 | [まだ決まっていないこと（[案]）の一覧](appendix-open-questions.md) | すべての人 |

実装と突き合わせる手順は、[実装のずれを探す手引き](../guide/implementation-testing.md)に、動く例と一緒にまとめてあります。

手引き（`docs/guide/`）は、動く例つきで手順を説明します。

| 手引き | 中身 | 例 |
|---|---|---|
| [実装のずれを探す手引き](../guide/implementation-testing.md) | 実装（Rust・TypeScript）を仕様に照らす | `examples/order-impl/`・`examples/order-impl-ts/` |
| [実物のソフトウェアを検査する手引き](../guide/real-software-howto.md) | 事実（設定・規則・依存・数）を渡して、約束の嘘を探す。型 7 つ・整数の換算 | `examples/guide/real-software/` |
| [要件から始める使い方](../guide/requirements-howto.md) | 要件ファイルを書いて、仕様と突き合わせる | `examples/requirements/` |
| [設計を調べる手引き](../guide/design-verification.md) | 導出型の詳細化・層と依存の規則 | `examples/design/` |
| [UI を調べる手引き](../guide/ui-verification.md) | 画面遷移の仕様・Playwright の画面を `trace` に照らす | `examples/ui/` |

各章の根拠になった草案（設計の記録）は、次のとおりです。

| 話題 | 草案 |
|---|---|
| 文法・意味 | [docs/spec/grammar.md](../spec/grammar.md) |
| 結果 JSON | [docs/spec/counterexample-json.md](../spec/counterexample-json.md) |
| CLI・MCP | [docs/spec/mcp-cli.md](../spec/mcp-cli.md) |
| 実装との突き合わせ | [docs/spec/conformance.md](../spec/conformance.md) |
| Lean 4・証明書 | [docs/spec/lean4.md](../spec/lean4.md)・[docs/spec/certificate.md](../spec/certificate.md) |
| 探索・ブラウザ・プラグイン | [docs/spec/explore.md](../spec/explore.md)・[docs/spec/web.md](../spec/web.md)・[docs/spec/plugin.md](../spec/plugin.md) |
| 自己検査 | [docs/spec/selfcheck.md](../spec/selfcheck.md) |
| 要件・形式化の手助け | [docs/spec/requirements.md](../spec/requirements.md)・[docs/spec/formalize.md](../spec/formalize.md) |

## 書き方の決まり

- 言葉は [表記の決まり](terms.md) にそろえます（同じものは、いつも同じ言葉で呼びます）。`node scripts/manual-terms-check.mjs` が機械的に調べます
- 例の出力は、実際に動かしたものを貼ります。想像で書きません
- 草案と実装が食い違っていたら、勝手にどちらかに合わせず、確かめてから書きます
- まだ決まっていないこと（[案]）は、そうと分かるように書きます
- 図は Mermaid で描きます（GitHub でそのまま図になり、ダークモードにも合います）。色は指定しません

この決まりは、どの章にも同じように効いています。章をまたいで読んでも、言葉と出力の形が変わらないようにするためです。
