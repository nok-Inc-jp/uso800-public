# 注文の状態遷移の要件（見本）

`order.uso` の要件です。要件の書き方の決まりは `docs/spec/requirements.md` に、使い方は仕様書の 12 章（`docs/manual/12-requirements-to-proof.md`）にあります。この見本は、`uso800 req check` がエラーも注意も出さない形にそろえてあります。

```sh
uso800 req check examples/requirements/order.requirements.md
uso800 test examples/requirements/order.uso
uso800 check examples/requirements/order.uso --all
```

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-ORD-01 | 注文の状態は、未払い・支払い済み・出荷済み・取り消し済みのどれか 1 つ | 構造 | Status, Order | test oneStatus, test twoStatuses | 注文の状態 |
| REQ-ORD-02 | 注文は、品物を 1 つ以上持つ | 構造 | Order | test orderWithItem, test orderWithoutItem | 注文の品物の数 |
| REQ-ORD-03 | 注文は、未払いで始まり、返金されていない | 構造 | init | test startsUnpaid, test startsPaid | 注文の状態、返金済みか |
| REQ-ORD-04 | 支払いは、未払いの注文にだけできる。支払うと、その注文は支払い済みになり、ほかの注文は変わらない | 操作 | pay | test payUnpaid, test payNotUnpaid, test payMakesPaid, test payKeepsOthers | 注文の状態 |
| REQ-ORD-05 | 出荷は、支払い済みの注文にだけできる。出荷すると、その注文は出荷済みになる | 操作 | ship | run SomeOrderShipped, test shipPaid, test shipNotPaid, test shipMakesShipped | 注文の状態 |
| REQ-ORD-06 | 取り消しは、未払いか支払い済みの注文にだけできる。取り消すと、その注文は取り消し済みになる | 操作 | cancel | test cancelPaid, test cancelShipped, test cancelMakesCancelled | 注文の状態 |
| REQ-ORD-07 | 返金は、取り消し済みで、まだ返金していない注文に 1 回だけできる。返金しても、状態は変わらない | 操作 | refund | test refundCancelled, test refundTwice, test refundKeepsStatus | 注文の状態、返金済みか |
| REQ-ORD-08 | 出荷した注文は、あとから取り消せない（ずっと出荷済み） | 安全性 | ShippedIsFinal | test shippedStays, test cancelShipped | 注文の状態 |
| REQ-ORD-09 | 支払い済みの注文は、いつか出荷されるか、取り消される | 活性 | PaidSettles | test paidSettlesSat, test paidForever | 注文の状態 |
| REQ-ORD-10 | 倉庫は、出荷できる注文を、いつまでも放っておかない | 仮定 | fair ship | | |
| REQ-ORD-11 | 返金済みの注文は、取り消し済みである | 安全性 | RefundedIsCancelled | test refundedCancelled, test refundedNotCancelled | 注文の状態、返金済みか |

## 決まっていないこと

この見本の範囲では、次のことは要件にしていません。決まったら、行を足します（決まるまでは `[案]` を付けた行にして残します）。

- 支払いの期限（期限が切れた未払いの注文を、自動で取り消すか）
- 出荷したあとの返品
- 1 つの注文を、複数回に分けて出荷するか
