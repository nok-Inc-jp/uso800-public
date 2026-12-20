# Claude Code からの利用設計（Round 2 調査）

## 1. Rust で MCP サーバーを作る
- 公式 SDK は rmcp crate（modelcontextprotocol/rust-sdk）。#[tool]/#[prompt] マクロ、server/client、schemars、auth、elicitation。トランスポートは stdio と Streamable HTTP。（https://docs.rs/crate/rmcp/3.1.4 ）
- Claude Code のローカル利用は stdio で十分。HTTP は後から足せる。
- 未確認: 最小 Rust edition、3.x の破壊的変更。
- MCP 仕様は 2025-06-18 と 2025-11-25 版。（https://modelcontextprotocol.io/specification/2025-11-25/server/tools ）

## 2. MCP ツールの結果とエラー（仕様の事実）
- 結果は content に加えて structuredContent（JSON）を返せる。outputSchema を付けると準拠が義務。後方互換のため同じ JSON をテキストでも返すのが推奨。
- エラーは2種類: プロトコルエラー（JSON-RPC error）と業務上の失敗（isError: true）。

## 3. ツール設計案
| ツール | 入力 | 出力（structuredContent の要点） | 用途 |
|---|---|---|---|
| parse | source | ok, errors[{code, message, line, col, expected, hint}] | 構文チェック。修正候補を返す |
| check | source, bounds, properties（任意） | status（ok / violation / syntax_error / bound_exhausted / timeout）, violations[{property, kind, cex_id}], stats, complete | 有界モデル探索 |
| explain | cex_id または反例 | violated, steps[{i, action, vars}], summary_hint | 最短反例と要点。自然言語の要約は Claude が書く |
| list_commands | なし | commands[{name, syntax, example}], keywords | 文法の一覧。最初に読む |
| diff_spec（任意） | before, after | 変わった性質文と構造 | 仕様を弱めていないかの確認 |

設計上の判断:
- 構文エラーは通常応答で ok:false。isError:true は内部障害に限る（設計案）。
- サーバー内で LLM を呼ばない。要約は Claude 本体が行う。
- 反例は BFS で最短にし、上限で切ったら truncated を示す。
- cex_id を返し explain で再取得（トークン節約）。

## 4. エージェントの回し方
```
意図を自然文で伝える
  → list_commands で文法確認 → 仕様を書く
  → parse（errors あり → hint で修正 → parse）
  → check（小さい bounds → ok なら広げる）
  → violation なら explain(cex_id) → Claude が要約
  → 仕様の誤り: モデル本体のみ修正 / 性質文の変更: 人に確認
停止条件: 同じ反例が2回 / 修正回数上限 / bound_exhausted
```
- 構造化エラーが効く（Alloy・TLA+ の研究とも構文誤りが大きな失敗原因）。
- 検証器フィードバックでの修正が効く（DafnyPro 方式）。
- 性質文の凍結: 性質を弱めて通すのを防ぐため、変更は人の承認に限る。
- 反例の自然言語要約は検査器と LLM の分担（ModelWisdom）。効果の定量評価はなし。

## 5. Claude Code プラグインの構成例
```
<plugin>/
├── .claude-plugin/plugin.json
├── .mcp.json        … command に ${CLAUDE_PLUGIN_ROOT}/bin/<cli> mcp
├── skills/spec-writing/SKILL.md, skills/verify-loop/SKILL.md
├── commands/verify.md
├── agents/spec-reviewer.md（任意：仕様の弱め込みを検出）
└── bin/             … CLI 本体（Bash の PATH に載る）
```
- 書き込みが必要な状態は ${CLAUDE_PLUGIN_DATA} に置く。検証は `claude plugin validate`。（https://code.claude.com/docs/en/plugins-reference ）
- 同じバイナリに `mcp` サブコマンドを持たせ、CLI とサーバーを共有する。

## 6. 既存事例（LLM × 形式手法）
- Alloy 修復: GPT-4-Turbo が ARepair 38件中28件を修正（従来ツール最大24件）。Analyzer の結果を要約して渡す方式が最良、フィードバックなしが最悪。（https://arxiv.org/html/2404.11050v2 ）
- TLA+ 生成: 構文通過は最大26.6%、TLC 通過は8.6%。Unicode 記号への置換・他言語文法の混入が繰り返し出た。（https://arxiv.org/pdf/2606.05792 ）
- ModelWisdom（https://arxiv.org/html/2602.12058v1 ）、DafnyPro（https://arxiv.org/html/2601.05385v1 ）、Clover（https://arxiv.org/pdf/2310.17807 ）、AlphaVerus（https://arxiv.org/html/2412.06176v1 、本文未確認）。

## 7. 未解決
- rmcp の最新版と最小 edition。
- parse / check の出力スキーマを先に固定して outputSchema にする。
- 反例の上限とトランケーション表示。
