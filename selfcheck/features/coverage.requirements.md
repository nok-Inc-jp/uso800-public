# Forge・Electrum・Quint の機能の一覧の要件

`coverage.uso` の要件です。uso800 が参考にした 3 つの道具（Forge・Electrum・Quint）の機能を一覧にし、uso800 での状態を付けた主張に、証拠か理由がそろっているかを決めます。一覧は `forge.json`・`electrum.json`・`quint.json`、証拠は `forge/`・`electrum/`・`quint/` の仕様です。`scripts/feature-coverage.mjs` が証拠を実際に動かし、結果を `coverage-data.uso` に書き出して、この規則で `check` します（`docs/spec/selfcheck.md` の 7 章）。

```sh
uso800 req check coverage.requirements.md
uso800 test coverage.uso
node scripts/feature-coverage.mjs target/debug/uso800
```

## 範囲

- 道具は Forge・Electrum（Alloy 6 の時相を含む）・Quint の 3 つ。機能の出どころは `docs/research/12-forge.md`・`13-electrum.md`・`14-quint.md`
- 状態は、ある・一部・足さないと決めた・ない、の 4 つ。書き方が違っても、同じことができれば「ある」とする
- 証拠は「その機能を使って、決まった意味どおりに動く」ことを確かめる uso800 の仕様と、それを動かすコマンド。動かして、決まった終了コードと出力で終われば「通った」とする

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-FC-01 | 機能は、3 つの道具のどれか 1 つのもので、状態を 1 つだけ持つ。状態は、ある・一部・足さないと決めた・ない、の 4 つ | 構造 | Tool, Status, Feature | test hasPassed, test notAddedOk | 一覧の `tool`・`status` |
| REQ-FC-02 | 「ある」と言う機能には、証拠が 1 つ以上あり、どの証拠も通っている | 安全性 | evidenced, backed, ClaimsBacked | test hasNoWitness, test hasFailedWitness, test hasPassed | 一覧の `witness`、証拠を動かした終了コードと出力 |
| REQ-FC-03 | 「一部」と言う機能には、通った証拠と、足りない所の説明の両方がある | 安全性 | backed, ClaimsBacked | test partialNoGap, test partialNoWitness, test partialOk | 一覧の `witness`・`gap` |
| REQ-FC-04 | 「足さないと決めた」と言う機能には、決めた所（調査の節や決定事項）が書いてある。証拠は要らない | 安全性 | backed, ClaimsBacked | test notAddedNoReason, test notAddedOk | 一覧の `decision` |
| REQ-FC-05 | 「ない」と言う機能には、足りない所の説明がある | 安全性 | backed, ClaimsBacked | test missingNoGap, test missingOk | 一覧の `gap` |
| REQ-FC-06 | 3 つの道具のどれも、一覧に 1 つ以上の機能がある | 安全性 | EveryToolListed | test toolUnlisted | 一覧の `tool` |
| REQ-FC-07 | どの証拠も、どれかの機能のもの（宙に浮いた証拠はない） | 安全性 | NoOrphanWitness | test orphanWitness | 一覧の `witness` と、証拠のファイル |
| REQ-FC-08 | 規則は空振りしない。主張が破れた一覧も、すべての主張が通る一覧も作れる | 構造 | backed | test claimsCanFail, test claimsCanHold | `coverage-data.uso` の `run Consistent` |
