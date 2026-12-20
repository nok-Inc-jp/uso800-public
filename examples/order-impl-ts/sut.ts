// 人が書く部分: 実装（order.ts の Shop）を、`uso800 export ts` が作ったモデル（order.model.ts）につなぐ。
//
// 書くのは 3 つだけ: 実装を作る（create）・抽象化関数（alpha: 実装の状態 → 仕様の状態）・操作を呼ぶ（apply）。
// 残り（仕様のガード・効果・フレーム、操作の全部の組、突き合わせ）は、生成したモデルが持つ。
import * as M from "./order.model.ts";
import { Shop, type Bug } from "./order.ts";

/** 仕様の範囲（注文 N_ORDER 件・品物 N_ITEM 個。注文はどれも全部の品物を持つ）の実装を作る。`bug` は間違い（なしが正しい実装）。 */
export function makeSut(bug?: Bug): M.Sut<Shop> {
  return {
    create: () => new Shop(Array.from({ length: M.N_ORDER }, () => Array.from({ length: M.N_ITEM }, (_, k) => k)), bug),
    // 抽象化関数: 仕様の `refunded: lone Order` は、返金済みなら自分自身を指す
    alpha: (shop) => ({
      items: shop.orders.map((o) => [...o.items]),
      status: shop.orders.map((o) => o.status),
      refunded: shop.orders.map((o, i) => (o.refunded ? i : null)),
    }),
    apply: (shop, op) => shop.apply(op.action, op.args[0] as number),
  };
}
