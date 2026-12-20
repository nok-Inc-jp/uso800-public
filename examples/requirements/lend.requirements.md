# 図書の貸し出しの要件（手引きの見本）

`lend.uso` の要件です。使い方の手引き（`docs/guide/requirements-howto.md`）で、1 から作る流れの見本に使います。

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-LEND-01 | 本は、はじめは誰にも貸していない | 構造 | init | test startsEmpty, test startsLent | 本の借り手 |
| REQ-LEND-02 | 貸していない本だけを、会員に貸せる。貸すと、その本の借り手はその会員になる | 操作 | borrow | test canBorrow, test borrowLentBook | 本の借り手 |
| REQ-LEND-03 | 借りている本だけを返せる。返すと、その本は誰にも貸していない状態に戻る | 操作 | giveBack | test canGiveBack | 本の借り手 |
| REQ-LEND-04 | 1 冊の本を、同時に 2 人へ貸さない | 安全性 | OneHolder | test twoHolders | 本の借り手 |
| REQ-LEND-05 | 貸した本は、いつか返ってくる | 活性 | NoBookLost | test lentForever | 本の借り手 |
| REQ-LEND-06 | 会員は、借りた本をいつまでも返さないままにはしない | 仮定 | fair giveBack | | |
