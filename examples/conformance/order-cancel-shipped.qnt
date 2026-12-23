// わざと違う仕様（order.qnt と、CANCELLABLE だけが違う）: 出荷済みの注文もキャンセルできる。
// order.uso は出荷済みをキャンセルできないので、`quint run` のトレースに出荷済みの取り消しが入るとずれとして見つかる。
// `quint run --mbt --out-itf` で作った ITF を `uso800 trace --itf` に通して、仕様どおりかを確かめる（scripts/quint-itf-test.sh）。
// 対応: status は Order.status、refunded は Order.refunded（返金済みなら自分自身を指す）。
//       Quint だけの変数 stepCount は写像で無視する。action の名前は XxxAction（写像 order-quint-run.map.json で pay などに直す）。
module order {
  pure val ORDERS = Set("o1", "o2")
  // キャンセルできる状態（order.uso は Unpaid + Paid だけ。ここに SHIPPED を足したのがわざとの違い）
  pure val CANCELLABLE = Set("UNPAID", "PAID", "SHIPPED")

  var status: str -> str
  var refunded: str -> Set[str]
  var stepCount: int

  action init = all {
    status' = ORDERS.mapBy(_ => "UNPAID"),
    refunded' = ORDERS.mapBy(_ => Set()),
    stepCount' = 0,
  }

  action payAction = {
    nondet order = ORDERS.filter(o => status.get(o) == "UNPAID").oneOf()
    all {
      status' = status.set(order, "PAID"),
      refunded' = refunded,
      stepCount' = stepCount + 1,
    }
  }

  action shipAction = {
    nondet order = ORDERS.filter(o => status.get(o) == "PAID").oneOf()
    all {
      status' = status.set(order, "SHIPPED"),
      refunded' = refunded,
      stepCount' = stepCount + 1,
    }
  }

  action cancelAction = {
    nondet order = ORDERS.filter(o => CANCELLABLE.contains(status.get(o))).oneOf()
    all {
      status' = status.set(order, "CANCELLED"),
      refunded' = refunded,
      stepCount' = stepCount + 1,
    }
  }

  action refundAction = {
    nondet order = ORDERS.filter(o => status.get(o) == "CANCELLED" and refunded.get(o) == Set()).oneOf()
    all {
      status' = status,
      refunded' = refunded.set(order, Set(order)),
      stepCount' = stepCount + 1,
    }
  }

  action step = any { payAction, shipAction, cancelAction, refundAction }
}
