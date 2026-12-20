# uso800 プラグイン（Claude Code）

uso800（嘘八百）の MCP サーバーと、「仕様の嘘を洗い出す」流れを書いたスキルをまとめた Claude Code プラグインです。

## 入れ方

1. **`uso800` のバイナリを入れる**（プラグインはバイナリを含みません。`uso800 mcp` を PATH から起動します）

   ```sh
   cargo install --path crates/uso800-cli        # このリポジトリの中で
   cargo install --git https://github.com/nok-Inc-jp/uso800-public uso800-cli   # それ以外
   ```

   `~/.cargo/bin` が PATH にあることを確かめてください。Lean に書き出すときは、別に elan（`~/.elan/bin`）が要ります。

2. **プラグインを入れる**（どちらか）

   ```sh
   claude plugin marketplace add nok-Inc-jp/uso800-public     # リポジトリを marketplace として追加
   claude plugin install uso800@uso800-marketplace
   ```

   手元のチェックアウトで試すだけなら、`claude --plugin-dir ./plugin` で読み込めます。

3. Claude Code を再起動（または `/reload-plugins`）し、`/uso800:doctor` で確かめます。

## 入っているもの

| 種類 | 名前 | 内容 |
|---|---|---|
| MCP サーバー | `uso800` | `uso800 mcp`（stdio）。ツール: `list_commands` `parse` `check` `explain` `eval` `explore` `test` `diff_spec` `req_check` `trace_check` `testgen` `simulate` `enabled_actions` `lean_export` |
| スキル | `uso800-spec-check` | 仕様を書く → `check` で反例を潰す → 空振り（E0331）・矛盾の原因（unsat core）・`diff_spec`・参照の仕様に対するテスト（`test` の `against`）→ `check inductive` |
| スキル | `uso800-implementation` | `lean_export`（または `uso800 lean`）で Lean に書き出して証明、`uso800 testgen` でテストを作る、`uso800 trace` で実装のログを照らす |
| スキル | `uso800-requirements` | 要件を聞き取り、種類（構造・操作・安全性・活性・仮定）ごとに分け、`X.requirements.md` と `X.uso` を一緒に作る → 満たす例・破る例 → `req_check`・`check`・`run`・`test` → 点検役に読ませる → 調べたスコープつきで報告 |
| スキル | `uso800-formalize` | 要件の文を式にするとき。読み方が分かれる所（`req_check` の E1012）ごとに式の候補を書き → `formalize_compare` で分かれ目の例を出し → 人に「この例は要件を満たすか」を聞いて絞る。`formalize_draft`（要件の表から骨組み）・`formalize_import`（DB のスキーマ・OpenAPI から sig）も |
| エージェント | `uso800-requirements-reviewer` | 読み取り専用（sonnet）。要件ファイルと仕様を読み、機械では見つからない問題（意味のずれ・抜け・あいまいな語・仮定の多すぎ・観測できない値）を重さつきで返す。最後に JSON（`line`・`severity`・`summary`）も返す |
| hook | `hooks/hooks.json` | `.uso`・`.requirements.md` を編集すると `uso800 hook post-tool-use` が調べ、問題を `.uso800/issues.json` に残す。作業を終える前（Stop）に、直していない誤りがあれば 1 回だけ促す。編集は止めない。`uso800` が PATH になければ何もしない |
| コマンド | `/uso800:doctor` | バイナリと MCP サーバーの状態を確かめる |

## 使う流れ

```
意図を聞く → list_commands → .uso を書く → parse
  → check（小さい範囲から）→ 反例なら explain / eval で調べて要約
  → check inductive（不変条件が帰納的か）
  → uso800 lean（Lean に書き出し、sorry を 1 つずつ証明。定理の文は変えない）
  → uso800 testgen（実装のテストケース）→ 実装で再生 → uso800 trace（ログを仕様に照らす）
```

要件から始めるときは、先に `uso800-requirements` の流れ（要件の聞き取り → 要件ファイルと仕様 → 例 → `req_check`・`check` → 点検役）を使います。頼み方・hook の動き・困ったときは、[要件から始める使い方](../docs/guide/requirements-howto.md)にあります。

hook が残す `.uso800/` は作業用の置き場なので、プロジェクトの `.gitignore` に入れてください（`echo '.uso800/' >> .gitignore`）。

守ること: 有界の結果を「正しい」と言い切らない（どこまで調べたかを必ず伝える）。性質（assert・invariant・init）は勝手に弱めない（変えるときは `diff_spec` を見せて人が承認する）。`sorry` が残る間は「証明した」と言わない。

## 確かめ方（開発者向け）

```sh
cargo build -p uso800-cli
node scripts/plugin-test.mjs        # 形・CLI とツール名の実在・.mcp.json どおりの起動・claude plugin validate
```

## 社内のプラグインの一覧 に足す手順（確認待ち）

社内のプラグインの一覧 は別のリポジトリなので、まだ触っていません。進め方を確認してから、次を行います（[案]）。

1. 社内のプラグインの一覧 の一覧（marketplace）に、このリポジトリの `plugin/` を指すエントリを足す（`git-subdir` で `nok-Inc-jp/uso800-public` の `plugin`）
2. 一覧の README に uso800 の行を足す（`uso800` のバイナリが別途要ることを書く）

詳しくは [docs/spec/plugin.md](../docs/spec/plugin.md)。
