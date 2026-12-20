# Forge・Electrum・Quint の機能を uso800 が持っているか（自己検査）

uso800 が参考にした 3 つの道具（Forge・Electrum・Quint）の機能を一覧にし、uso800 での状態を付けて、主張に証拠があるかを uso800 自身で確かめます。

- 機能の一覧: `forge.json`・`electrum.json`・`quint.json`（形は下）
- 証拠の仕様: `forge/`・`electrum/`・`quint/` の `.uso`（その機能を使い、決まった意味どおりに動くことを `test expect` などで確かめる）
- 主張と証拠の突き合わせ: `node scripts/feature-coverage.mjs target/debug/uso800`（証拠を実際に動かし、結果を `coverage.uso` の事実にして `check` する）
- 要件: `coverage.requirements.md`（`uso800 req check` で調べる）

## 一覧の形

```json
{
  "id": "FG-01",
  "tool": "Forge",
  "name": "機能の名前",
  "source": "docs/research/12-forge.md の 3.2",
  "status": "has",
  "uso800": "uso800 での書き方・コマンド",
  "witness": [
    { "spec": "selfcheck/features/forge/fg01-relation-tests.uso", "run": ["test"], "exit": 0, "stdout": ["合格"] }
  ],
  "tests": ["crates/uso800-core/tests/relation.rs"],
  "gap": "",
  "decision": ""
}
```

`status` は次の 4 つのどれかです。

| status | 意味 | 要るもの |
|---|---|---|
| `has` | ある（書き方が違っても、同じことができる） | `witness` が 1 つ以上。どれも決まった結果で終わる |
| `partial` | 一部だけある | `witness`（ある部分）と `gap`（足りない部分） |
| `not_added` | 足さないと決めた | `decision`（決めた所。`docs/research/15-round18-summary.md` の 4 節や `docs/decisions.md`） |
| `missing` | ない（まだ決めていない） | `gap` |

`witness` の `run` は `uso800` に渡す引数です（`spec` のパスが引数の 2 番目に入ります。`["test"]` なら `uso800 test <spec> --plain`）。`exit` は期待する終了コード、`stdout` は標準出力に含まれるはずの文字列です。`tests` は、同じ機能を確かめている既存のテスト（あるかだけを見ます）。
