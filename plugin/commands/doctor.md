---
description: uso800 のバイナリが入っているか・MCP サーバーが動くかを確かめる
allowed-tools: Bash(uso800 --help), Bash(command -v uso800)
---

uso800 の環境を確かめてください。

1. `command -v uso800` で場所を調べる。見つからなければ、次を案内する（勝手に実行しない。入れてよいか聞く）。
   - リポジトリの中にいるとき: `cargo install --path crates/uso800-cli`
   - そうでないとき: `cargo install --git https://github.com/nok-Inc-jp/uso800-public uso800-cli`
   - 入れたあと `~/.cargo/bin` が PATH にあることを確かめ、Claude Code を再起動（または `/reload-plugins`）する
2. 見つかったら `uso800 --help` を実行し、サブコマンドの一覧を見せる。
3. MCP ツール（`list_commands` など）が見えるかを確かめる。見えなければ、`/mcp` で uso800 サーバーの状態を見るように案内する。
4. Lean に書き出すなら `lake` が `~/.elan/bin` にあるかも確かめる（なくても check・trace・testgen は使える）。
