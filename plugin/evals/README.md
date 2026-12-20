# uso800 プラグインの評価の組

`claude plugin eval`（Claude Code 2.1.332）で回す、手元用の評価の組です。CI には入れません（設計は `docs/spec/requirements.md` の 6 章）。

## 測ること

| ケース | 測ること | 採点 |
|---|---|---|
| `trigger-organize`・`trigger-from-doc`・`trigger-no-gaps`・`trigger-contradiction` | 言い方を変えた頼み（スキル名は書かない）で、スキル `uso800-requirements` が発火するか | `tool_used`（`Skill`） |
| `trigger-negative` | 関係ない頼み（Rust の関数を速くする）で、uso800 のスキルが発火しないか | `tool_used`（`min: 0, max: 0`） |
| `req-file-library`・`req-file-payment` | 3〜4 個の要件の文から、`X.requirements.md` と `X.uso` を決まりどおり作れるか（`## 要件` の表・列の見出し・ID・種類の語・`[案]`・種類の分け方・仮定・あいまいな語の扱い・報告にスコープを添える） | `file_exists`・`regex`（ファイルの中身）・`llm` |
| `trigger-formalize-reading`・`trigger-formalize-schema` | 読み方で迷う要件・DB のスキーマから仕様を起こす頼みで、スキル `uso800-formalize` が発火するか（Round F） | `tool_used`（`Skill`） |
| `formalize-compare` | 3 通りの読み方の候補（`scaffold.sh` が置く）を `formalize_compare` で比べ、分かれ目の例を説明して、勝手に選ばず人に問うか。結果が有界だと添えるか（Round F） | `tool_used`（`formalize_compare`）・`llm` |
| `review-semantic`・`review-ambiguous`・`review-frame-liveness` | わざと不備を入れた要件ファイルと仕様（`scaffold.sh` が置く）を、点検役 `uso800-requirements-reviewer` が見つけるか（意味のずれ・あいまいな語・`観測` の抜け・「変わらないこと」の抜け・活性の公平性の抜け・最後の JSON） | `tool_used`（`Agent`）・`llm`・`regex` |

## 回し方

`uso800` が PATH に要ります。`req-file-*` は実物の MCP サーバーを使い、モックは使いません。`review-*` は `--scaffold` が要ります（`scaffold.sh` を実行するため）。

```sh
export PATH=$PWD/target/debug:$PATH
# 発火（Read・Skill だけ。1 ケース 0.05 USD ほど）
claude plugin eval plugin --case 'trigger-*' --runs 1 --ablation none --no-publish --trust-plugin --max-cost-usd 1.5 --model sonnet -j 3
# 点検役
claude plugin eval plugin --case 'review-*' --runs 1 --ablation none --no-publish --trust-plugin --scaffold --max-cost-usd 2 --model sonnet -j 3
# 形式化の手助け（実物の MCP サーバーを使う。Round F）
claude plugin eval plugin --case 'formalize-*' --runs 1 --ablation none --no-publish --trust-plugin --scaffold --allow-real-servers \
  --allow-tools 'mcp__plugin_uso800_uso800__*' --max-cost-usd 1 --model sonnet
# 要件ファイルの作成（実物の MCP サーバーと Write・Edit を許す）
claude plugin eval plugin --case 'req-file-*' --runs 1 --ablation none --no-publish --trust-plugin --allow-real-servers \
  --allow-tools Write Edit 'mcp__plugin_uso800_uso800__*' --max-cost-usd 4 --model sonnet -j 2
```

結果（JSON・report.html）は `plugin/evals/results/` に出ます。`.gitignore` に入れてあるので、コミットしません。LLM の採点は判定役の LLM（既定 haiku）の 3 票中 2 票で合格です。

## Round F で足したケースの結果（2026-12-03。sonnet・各 3 回・ablation なし）

スキルの文に `timeout_seconds` を書き足したあと、発火の 7 ケースと `formalize-compare` を 3 回ずつ、計 24 回回して、24 回とも合格でした（どの回も点は 1.00）。費用は、発火が約 1.15 USD、`formalize-compare` が約 0.25 USD でした。発火のうち 2 ケースで「最大のターン数に達した」と出ますが、`max_turns: 4` で打ち切る作りのためで、採点（スキルが呼ばれたか）は合格です。

### その前の結果（2026-12-02。sonnet・各 1 回・ablation なし）

発火の 7 ケース（新しい `trigger-formalize-reading`・`trigger-formalize-schema` と、前からの 5 ケース）と `formalize-compare` を回して、8 件とも合格でした（点はどれも 1.00）。新しいスキル `uso800-formalize` が、前からの 4 ケースで `uso800-requirements` の発火を奪っていないことも、ここで確かめました。費用は、発火が約 0.39 USD、`formalize-compare` が約 0.08 USD でした。

## 最後に回した結果（2026-11-30。sonnet・各 3 回・ablation なし）

10 ケースを 3 回ずつ、計 30 回回して、30 回とも合格でした（どの回も点は 1.00）。費用は、発火が約 0.80 USD、点検役が約 0.97 USD、要件ファイルが約 2.42 USD で、全体で約 4.2 USD でした。3 回のあいだで、結果のばらつきは見えませんでした。

## その前に回した結果（2026-11-30。sonnet・各 1 回・ablation なし）

| ケース | 点 | 合否 | 費用（USD） |
|---|---|---|---|
| trigger-organize | 1.00 | 合格 | 0.05 |
| trigger-from-doc | 1.00 | 合格 | 0.05 |
| trigger-no-gaps | 1.00 | 合格 | 0.06 |
| trigger-contradiction | 1.00 | 合格 | 0.06 |
| trigger-negative | 1.00 | 合格 | 0.04 |
| review-semantic | 1.00 | 合格 | 0.11 |
| review-ambiguous | 1.00 | 合格 | 0.10 |
| review-frame-liveness | 1.00 | 合格 | 0.11 |
| req-file-library | 1.00 | 合格（採点の直し後に回し直し） | 0.23 |
| req-file-payment | 1.00 | 合格 | 0.48 |

費用は全体で約 2.3 USD でした。`req-file-library` は、最初の回で 2 件落ちました。見出しの正規表現に複数行の指定（`flags: m`）が無かったことと、種類の分け方の判定が細かすぎたことが原因です。どちらも採点の側の誤りで、スキルの誤りではありません。採点を直して回し直しました。

## 注意

- LLM の採点は、回すたびに少し揺れます。直す前後を比べるときは `--runs 3` にしてください（上の最後の結果は 3 回ずつ）。
- `trigger-*` は `max_turns: 4` で打ち切るので、スキルの中身のあとの流れは測りません。
