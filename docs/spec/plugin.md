# Claude Code プラグイン（Round 14 の [案]）

uso800 を Claude Code のプラグインとして配る。置き場所はこのリポジトリの `plugin/`。社内のプラグインの一覧 には足していない（進め方の確認待ち）。

## 1. 公式の文書で確かめた形（Claude Code 2.1.331 で `claude plugin validate` も通した。2026-11-30 に 2.1.332 でも、プラグインと marketplace の両方が `--strict` で通ることを確かめた）

- <https://code.claude.com/docs/en/plugins-reference>（plugin.json の項目・標準の置き場所）
  - マニフェストは `.claude-plugin/plugin.json`。**必須は `name` だけ**（kebab-case。`claude-`・`anthropic-` などで始まる名前は予約）。`version`・`description`・`author`（`name` が必須）は、なければ validate の警告
  - `skills/<名前>/SKILL.md`、`commands/*.md`、`.mcp.json`（プラグインのルート）は標準の置き場所。マニフェストには書かなくても読み込まれる
  - `.claude-plugin/` の中に置くのは plugin.json だけ。ほかはプラグインのルート
  - 未知の最上位キーは捨てられる（validate は警告）
  - `${CLAUDE_PLUGIN_ROOT}` などの変数は MCP の `command`・`args`・`env` で使える（今回は使わない。バイナリは PATH から）
- <https://code.claude.com/docs/en/plugin-marketplaces>（marketplace.json）
  - `.claude-plugin/marketplace.json` に **`name`・`owner`（`name` が必須）・`plugins`**。各エントリは `name` と `source`（リポジトリ内なら `./` で始まる相対パス。`..` は不可）
  - エントリの `name` と plugin.json の `name` は同じにする。インストールは `<エントリ名>@<marketplace 名>`
  - 追加は `claude plugin marketplace add <owner>/<repo>`（GitHub）。公式の予約名（`claude-plugins-official` など）は使えない
- <https://code.claude.com/docs/en/skills>（SKILL.md の frontmatter）
  - 項目はすべて任意（`description` を推奨）。`description` + `when_to_use` は 1,536 文字で切られる。本文は 500 行以内を目安

## 2. 作ったもの

```
.claude-plugin/marketplace.json     marketplace（ルート）。plugin/ を指す
plugin/
  .claude-plugin/plugin.json        マニフェスト
  .mcp.json                         uso800 mcp を起動する MCP サーバーの設定
  skills/uso800-spec-check/         仕様を書く・check・空振り・unsat core・diff_spec・check inductive
  skills/uso800-implementation/     lean_export（uso800 lean）・testgen・trace（部分ログ）
  skills/uso800-requirements/       要件の聞き取り・要件ファイルと仕様・例・req_check（0.2.0）
  skills/uso800-formalize/          読み方の候補を分かれ目の例で絞る・formalize_draft・formalize_import（0.3.0。設計は formalize.md）
  agents/uso800-requirements-reviewer.md   読み取り専用の点検役（sonnet。0.2.0）
  hooks/hooks.json                  PostToolUse と Stop で uso800 hook を呼ぶ（0.2.0）
  commands/doctor.md                /uso800:doctor（バイナリと MCP の確認）
  README.md                         入れ方・使い方
scripts/plugin-test.mjs             検査（CI の check ジョブ）
```

## 3. 検査（`node scripts/plugin-test.mjs [uso800 のパス]`）

1. plugin.json・.mcp.json・marketplace.json・SKILL.md・コマンドの形（上の必須項目、名前の規則、frontmatter、長さ）
2. スキル・コマンド・README に書いた `uso800 <サブコマンド> --オプション` が `uso800 --help` に実在すること。「使う MCP ツール」の節と `mcp__…__名` が `tools/list` に実在すること。逆に、サーバーの全ツールがどこかに載っていること。ツール名に似た綴りの誤りも落とす
3. 要件の段階の部品: `agents/*.md` の frontmatter（name・description・`model`・`tools`）、`hooks/hooks.json` が JSON で設計 4 章の形（PostToolUse の matcher と Stop。`uso800 hook post-tool-use`・`uso800 hook stop` を呼ぶ）、スキル `uso800-requirements` が `req_check` と点検役の名前に触れていること
4. `.mcp.json` の `command`・`args` どおりに（PATH にバイナリのディレクトリを足して）起動し、`initialize` と `tools/list` が取れること
5. `claude` があれば `claude plugin validate`（プラグインと marketplace。`--strict`）。なければ飛ばす

## 3.1 要件の段階（0.2.0。設計の正本は [requirements.md](requirements.md)）

- スキル `uso800-requirements`: 聞き取り → 種類ごとに分ける → あいまいな語の言い換え → `X.requirements.md` と `X.uso` → 満たす例・破る例 → 観測する値 → `req_check`・`check`・`run`・`test` → 点検役 → スコープつきの報告。MCP のツールは `mcp__plugin_uso800_uso800__名前` の形で見えると書いた。ほかのスキルと同じく、有界の結果を言い切らない・性質を承認なしに弱めない
- エージェント `uso800-requirements-reviewer`: `model: sonnet`、`tools: Read, Grep, Glob`（読み取り専用）。意味のずれ・抜け・あいまいな語・仮定の多すぎ・活性の前提・観測できない値・例の質を、3 段の重さ（`blocker`・`should`・`nit`）で返し、最後に JSON（`line`・`severity`・`summary`）の配列を返す
- hook `hooks/hooks.json`: `PostToolUse`（`Edit|Write|MultiEdit`）で `uso800 hook post-tool-use`、`Stop` で `uso800 hook stop`。`uso800` が PATH になければ何もしない（`command -v uso800 … || true`）。問題は `.uso800/issues.json` に残るので、`.uso800/` を `.gitignore` に入れることを勧める
- `req_check`（MCP）・`uso800 req check`・`uso800 hook` は別に実装している。`scripts/plugin-test.mjs` は、それらがまだ入っていない版のバイナリでも落ちないようにしてある（`req_check` は、サーバーにあれば実在を確かめ、なければ許す）

## 4. [案] として決めたこと（確認したい）

- **marketplace**: このリポジトリのルートに `marketplace.json` を置く（名前 `uso800-marketplace`、プラグイン 1 つ）。利点は、社内のプラグインの一覧 を待たずに `marketplace add nok-Inc-jp/uso800-public` で入れられること。社内のプラグインの一覧 に足すときは `git-subdir`（`nok-Inc-jp/uso800-public` の `plugin`）で指す
- **バイナリは同梱しない**。`cargo install` で入れてもらい、MCP は PATH の `uso800` を使う。同梱（`bin/` やリリースのバイナリのダウンロード）は、リリースの配り方が決まってから
- **スキルは 3 つ**（仕様の検査 / 実装との突き合わせ / 要件の段階）に分けた（Round F で、形式化の手助けの `uso800-formalize` を足して 4 つ。0.3.0）。コマンドは `doctor` だけ（公式は新しいものにはスキルを勧めている）
- **MCP のサーバー名は `uso800`**。スキルではツールを短い名前（`check` など）で書いた（Claude Code 側の接頭辞の付き方は公式の文書で確かめていない）
- バージョンは `0.1.0`（Cargo のワークスペースの版とは別に管理）。`author` は `nok Inc.`
- `LICENSE` と `icon` がない（`claude plugin validate --profile directory` は LICENSE がないと不合格、icon は警告）。Anthropic のディレクトリに出す予定がなければ要らない。ライセンスの決定はこちらではしていない
- 部分ログ・testgen・Lean の書き出しは、CLI でも MCP でも回せる（MCP には `trace_check`・`testgen` と、Round 15 で足した `lean_export` がある。2026-11-30 に要件の突き合わせの `req_check` を足して、計 14 個で、`scripts/plugin-test.mjs` が `tools/list` と README の表を突き合わせる。`check inductive` の専用ツールはなく、仕様に書けば MCP の `check` が実行する）。`lean_export` は Lean のテキストを返すだけで、ファイルへの保存と `lake build` は呼び出し側（スキルの手順）が行う

## 5. 確認したいこと

- 社内のプラグインの一覧 に足す進め方（上の 1・2 の手順でよいか）
- ライセンスを決めて（2026-11-30 時点で `claude plugin validate plugin --profile directory` は `LICENSE_MISSING` で不合格、`ICON_MISSING` は警告。通常の `--strict` は通る） `LICENSE` / `plugin.json` の `license` を入れるか
- ~~MCP に `lean`（書き出し）のツールを足すか~~（Round 15 で `lean_export` を足した。名前は [案]。入力は `source`/`path`・`module`・`no_results`・`max_chars`、出力は `lean`・`stats`・`warnings`・`diagnostics`）。ツールの説明は `crates/uso800-mcp/src/server.rs` にある
- バイナリの配り方（`cargo install` のままか、リリースのバイナリか）
