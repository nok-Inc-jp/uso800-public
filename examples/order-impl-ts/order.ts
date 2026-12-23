// examples/order.uso（注文の状態遷移）の TypeScript 実装の例。依存なし。
// Rust 版（examples/order-impl）と同じ形のログを出す。`node` だけで動く（Node 22.18 以降は .ts をそのまま実行できる）。

export type Status = "Unpaid" | "Paid" | "Shipped" | "Cancelled";
export type Op = "pay" | "ship" | "cancel" | "refund";
export const OPS: Op[] = ["pay", "ship", "cancel", "refund"];

// わざと入れる間違い（Rust 版の Bug の一部）。なし（undefined）が正しい実装。
export type Bug = "ship-unpaid" | "cancel-shipped" | "refund-rewrites-status" | "cancel-touches-next" | "double-refund";
export const BUGS: Bug[] = ["ship-unpaid", "cancel-shipped", "refund-rewrites-status", "cancel-touches-next", "double-refund"];

interface Order {
  items: number[];
  status: Status;
  refunded: boolean;
}

export class Shop {
  orders: Order[];
  bug: Bug | undefined;
  constructor(items: number[][], bug?: Bug) {
    this.orders = items.map((it) => ({ items: it, status: "Unpaid", refunded: false }));
    this.bug = bug;
  }

  /** 成功したら true。拒んだら false（状態は変わらない）。 */
  apply(op: Op, id: number): boolean {
    const o = this.orders[id];
    if (!o) return false;
    switch (op) {
      case "pay":
        if (o.status !== "Unpaid") return false;
        o.status = "Paid";
        return true;
      case "ship":
        if (o.status !== "Paid" && !(this.bug === "ship-unpaid" && o.status === "Unpaid")) return false;
        o.status = "Shipped";
        return true;
      case "cancel": {
        const ok = o.status === "Unpaid" || o.status === "Paid" || (this.bug === "cancel-shipped" && o.status === "Shipped");
        if (!ok) return false;
        o.status = "Cancelled";
        const next = this.orders[id + 1];
        if (this.bug === "cancel-touches-next" && next && (next.status === "Unpaid" || next.status === "Paid")) {
          next.status = "Cancelled";
        }
        return true;
      }
      case "refund":
        if (o.status !== "Cancelled") return false;
        if (o.refunded && this.bug !== "double-refund") return false;
        o.refunded = true;
        if (this.bug === "refund-rewrites-status") o.status = "Unpaid";
        return true;
    }
  }
}

const atom = (i: number) => `o${i}`;

/** 抽象化関数: 実装の状態 → 仕様の var のフィールド（status・refunded）の値。 */
export function abstractState(shop: Shop) {
  return {
    status: shop.orders.map((o, i) => [atom(i), o.status]),
    refunded: shop.orders.flatMap((o, i) => (o.refunded ? [[atom(i), atom(i)]] : [])),
  };
}

/** 計装: 受け入れた操作と、その後の状態をログに残す。 */
export class TracedShop {
  shop: Shop;
  states: ReturnType<typeof abstractState>[];
  actions: { name: Op; args: { o: string } }[] = [];
  items: number[][];
  nItems: number;
  constructor(items: number[][], nItems: number, bug?: Bug) {
    this.items = items;
    this.nItems = nItems;
    this.shop = new Shop(items, bug);
    this.states = [abstractState(this.shop)];
  }
  call(op: Op, id: number): boolean {
    if (!this.shop.apply(op, id)) return false;
    this.actions.push({ name: op, args: { o: atom(id) } });
    this.states.push(abstractState(this.shop));
    return true;
  }
  /** uso800 のログ（`uso800 trace` に渡せる）。`partial` なら refunded を記録しない（unobserved）。 */
  toLog(partial = false) {
    const states = partial ? this.states.map(({ status }) => ({ status })) : this.states;
    return {
      sigs: {
        Order: this.items.map((_, i) => atom(i)),
        Item: Array.from({ length: this.nItems }, (_, k) => `i${k}`),
      },
      static: { items: this.items.flatMap((ks, i) => ks.map((k) => [atom(i), `i${k}`])) },
      ...(partial ? { unobserved: ["refunded"] } : {}),
      states,
      actions: this.actions,
    };
  }
}

/** 種つきの乱数（mulberry32）。 */
export function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** ランダムな操作を実装に投げて、ログを返す。 */
export function randomRun(seed: number, bug?: Bug, attempts = 60): TracedShop {
  const r = rng(seed);
  const below = (n: number) => Math.floor(r() * n);
  const nOrders = 1 + below(3);
  const nItems = 1 + below(2);
  const items = Array.from({ length: nOrders }, () => {
    const mask = 1 + below((1 << nItems) - 1);
    return Array.from({ length: nItems }, (_, k) => k).filter((k) => (mask >> k) & 1);
  });
  const t = new TracedShop(items, nItems, bug);
  for (let i = 0; i < attempts; i++) t.call(OPS[below(4)], below(nOrders));
  return t;
}
