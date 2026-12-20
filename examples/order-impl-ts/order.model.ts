// 生成: uso800 export ts examples/order.uso（編集しない。仕様を変えたら作り直す）
//
// 仕様: examples/order.uso（sha256 33107b20d74f1314ee59fc421cad396d2326b4dd0827a9e0d2bc3a7aa0589d12）
// スコープ: Status 4 値・Item 2 個・Order 3 個（有界。原子の数はちょうどこの数）
//
// 仕様の action のガード・効果・フレームを、実行できる述語にしたもの。依存なし。
// `node --experimental-strip-types`（Node 22.18 以降は既定）でそのまま動く。
// 原子は有界（この数まで）。集合は「宇宙の何番目の原子を含むか」のビット列。

export type Bits = number;
export const N_STATUS: number = 4;
export const OFF_STATUS: number = 0;
export const N_ITEM: number = 2;
export const OFF_ITEM: number = 4;
export const N_ORDER: number = 3;
export const OFF_ORDER: number = 6;
export const UNIV_SIZE: number = 9;
export const UNIV: Bits = 0x1ff;
export const ALL_STATUS: Bits = 0xf;
export const ALL_ITEM: Bits = 0x30;
export const ALL_ORDER: Bits = 0x1c0;

export const bit = (i: number): Bits => 1 << i;
export function atoms(m: Bits): Bits[] {
  const r: Bits[] = [];
  for (let i = 0; i < UNIV_SIZE; i++) if ((m >> i) & 1) r.push(1 << i);
  return r;
}
export const is_lone = (a: Bits): boolean => (a & (a - 1)) === 0;
export const is_one = (a: Bits): boolean => a !== 0 && is_lone(a);
export const key = (...vs: number[]): string => vs.join(",");

/** `enum Status`。 */
export type Status = "Unpaid" | "Paid" | "Shipped" | "Cancelled";
export const STATUS: readonly Status[] = ["Unpaid", "Paid", "Shipped", "Cancelled"];

/** 抽象の状態: 仕様のフィールドの値（持ち主の原子の番号順）。`var` でないフィールドも持つ。 */
export interface State {
  /** `Order.items`: some Item */
  items: number[][];
  /** `Order.status`: var one Status */
  status: Status[];
  /** `Order.refunded`: var lone Order */
  refunded: Array<number | null>;
}

export function row_items(s: State, i: number): Bits {
  return s.items[i].reduce((r: number, v) => r | bit(OFF_ITEM + v), 0);
}

export function row_status(s: State, i: number): Bits {
  return bit(OFF_STATUS + STATUS.indexOf(s.status[i]));
}

export function row_refunded(s: State, i: number): Bits { const v = s.refunded[i]; return v === null ? 0 : bit(OFF_ORDER + v); }

/** 状態として成り立つか（長さ・原子の番号・多重度）。 */
export function well_formed(s: State): boolean {
  return (
    s.items.length === N_ORDER && s.items.every((r) => r.length > 0 && r.every((v) => Number.isInteger(v) && v >= 0 && v < N_ITEM))
    && s.status.length === N_ORDER && s.status.every((v) => STATUS.includes(v))
    && s.refunded.length === N_ORDER && s.refunded.every((v) => v === null || (Number.isInteger(v) && v >= 0 && v < N_ORDER))
  );
}

export function join_items(s: State, x: Bits): Bits {
  let r = 0;
  for (let i = 0; i < N_ORDER; i++) if ((x >> (OFF_ORDER + i)) & 1) r |= row_items(s, i);
  return r;
}

export function join_status(s: State, x: Bits): Bits {
  let r = 0;
  for (let i = 0; i < N_ORDER; i++) if ((x >> (OFF_ORDER + i)) & 1) r |= row_status(s, i);
  return r;
}

export function join_refunded(s: State, x: Bits): Bits {
  let r = 0;
  for (let i = 0; i < N_ORDER; i++) if ((x >> (OFF_ORDER + i)) & 1) r |= row_refunded(s, i);
  return r;
}

/** 仕様の `init`。 */
export function init(c: State): boolean {
  const n = c;
  return atoms(ALL_ORDER).every((o_4) => ((join_status(c, o_4) === bit(OFF_STATUS + 0 /* Unpaid */)) && (join_refunded(c, o_4) === 0)));
}

/** 仕様のすべての 1 状態の `invariant`。 */
export function invariants(c: State): boolean {
  return true;
}

/** `action pay` のガード（実行できる条件）。 */
export function guard_pay(c: State, o: number): boolean {
  const n = c;
  const o_0 = bit(OFF_ORDER + o);
  return (join_status(c, o_0) === bit(OFF_STATUS + 0 /* Unpaid */));
}

/** `action pay` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。 */
export function step_pay(c: State, n: State, o: number): boolean {
  const o_0 = bit(OFF_ORDER + o);
  return ((join_status(c, o_0) === bit(OFF_STATUS + 0 /* Unpaid */)) && (join_status(n, o_0) === bit(OFF_STATUS + 1 /* Paid */)))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => ((o_0) & bit(OFF_ORDER + i)) !== 0 || row_status(c, i) === row_status(n, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_refunded(c, i) === row_refunded(n, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_items(c, i) === row_items(n, i));
}

/** `action ship` のガード（実行できる条件）。 */
export function guard_ship(c: State, o: number): boolean {
  const n = c;
  const o_1 = bit(OFF_ORDER + o);
  return (join_status(c, o_1) === bit(OFF_STATUS + 1 /* Paid */));
}

/** `action ship` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。 */
export function step_ship(c: State, n: State, o: number): boolean {
  const o_1 = bit(OFF_ORDER + o);
  return ((join_status(c, o_1) === bit(OFF_STATUS + 1 /* Paid */)) && (join_status(n, o_1) === bit(OFF_STATUS + 2 /* Shipped */)))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => ((o_1) & bit(OFF_ORDER + i)) !== 0 || row_status(c, i) === row_status(n, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_refunded(c, i) === row_refunded(n, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_items(c, i) === row_items(n, i));
}

/** `action cancel` のガード（実行できる条件）。 */
export function guard_cancel(c: State, o: number): boolean {
  const n = c;
  const o_2 = bit(OFF_ORDER + o);
  return ((join_status(c, o_2) & ~(bit(OFF_STATUS + 0 /* Unpaid */) | bit(OFF_STATUS + 1 /* Paid */))) === 0);
}

/** `action cancel` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。 */
export function step_cancel(c: State, n: State, o: number): boolean {
  const o_2 = bit(OFF_ORDER + o);
  return (((join_status(c, o_2) & ~(bit(OFF_STATUS + 0 /* Unpaid */) | bit(OFF_STATUS + 1 /* Paid */))) === 0) && (join_status(n, o_2) === bit(OFF_STATUS + 3 /* Cancelled */)))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => ((o_2) & bit(OFF_ORDER + i)) !== 0 || row_status(c, i) === row_status(n, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_refunded(c, i) === row_refunded(n, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_items(c, i) === row_items(n, i));
}

/** `action refund` のガード（実行できる条件）。 */
export function guard_refund(c: State, o: number): boolean {
  const n = c;
  const o_3 = bit(OFF_ORDER + o);
  return (join_status(c, o_3) === bit(OFF_STATUS + 3 /* Cancelled */))
    && (join_refunded(c, o_3) === 0);
}

/** `action refund` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。 */
export function step_refund(c: State, n: State, o: number): boolean {
  const o_3 = bit(OFF_ORDER + o);
  return ((join_status(c, o_3) === bit(OFF_STATUS + 3 /* Cancelled */)) && (join_refunded(c, o_3) === 0) && (join_refunded(n, o_3) === o_3))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_status(c, i) === row_status(n, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => ((o_3) & bit(OFF_ORDER + i)) !== 0 || row_refunded(c, i) === row_refunded(n, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_items(c, i) === row_items(n, i));
}

export type ActionName = "pay" | "ship" | "cancel" | "refund";
export const ACTION_NAMES: readonly ActionName[] = ["pay", "ship", "cancel", "refund"];
/** 操作の引数の取りうる値（sig は原子の番号、enum は値の名前）。 */
export const DOMAINS: Record<string, readonly (number | string)[]> = {
  Status: STATUS,
  Item: Array.from({ length: N_ITEM }, (_, i) => i),
  Order: Array.from({ length: N_ORDER }, (_, i) => i),
};
export type Arg = number | string;
export interface ActionSpec {
  params: readonly { name: string; type: string }[];
  guard: (c: State, args: Arg[]) => boolean;
  step: (c: State, n: State, args: Arg[]) => boolean;
}
export const ACTIONS: Record<ActionName, ActionSpec> = {
  pay: {
    params: [{ name: "o", type: "Order" }],
    guard: (c, a) => guard_pay(c, a[0] as number),
    step: (c, n, a) => step_pay(c, n, a[0] as number),
  },
  ship: {
    params: [{ name: "o", type: "Order" }],
    guard: (c, a) => guard_ship(c, a[0] as number),
    step: (c, n, a) => step_ship(c, n, a[0] as number),
  },
  cancel: {
    params: [{ name: "o", type: "Order" }],
    guard: (c, a) => guard_cancel(c, a[0] as number),
    step: (c, n, a) => step_cancel(c, n, a[0] as number),
  },
  refund: {
    params: [{ name: "o", type: "Order" }],
    guard: (c, a) => guard_refund(c, a[0] as number),
    step: (c, n, a) => step_refund(c, n, a[0] as number),
  },
};

/** 操作 1 つ（名前と引数の値）。 */
export interface Op { action: ActionName; args: Arg[] }

/** 引数の全部の組で作った、すべての操作（ガードが偽のものも含む。拒むべき操作の生成に使う）。 */
export function allOps(): Op[] {
  const out: Op[] = [];
  for (const action of ACTION_NAMES) {
    let combos: Arg[][] = [[]];
    for (const prm of ACTIONS[action].params) {
      combos = combos.flatMap((c) => DOMAINS[prm.type]!.map((v) => [...c, v]));
    }
    for (const args of combos) out.push({ action, args });
  }
  return out;
}

/** この状態で、ガードが成り立つ操作の一覧。 */
export function enabled(c: State): Op[] {
  return allOps().filter((o) => ACTIONS[o.action].guard(c, o.args));
}

/** 仕様の `option stutter`（何も変えない遷移を許すか）。 */
export const STUTTER: boolean = true;

/** 2 つの状態が同じか（集合は順序を問わない）。 */
export function same_state(a: State, b: State): boolean {
  return Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_items(a, i) === row_items(b, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_status(a, i) === row_status(b, i))
    && Array.from({ length: N_ORDER }, (_, i) => i).every((i) => row_refunded(a, i) === row_refunded(b, i));
}

export function clone_state(s: State): State {
  return JSON.parse(JSON.stringify(s)) as State;
}

// ---- 実行時の監視器（過去の演算子だけの性質）----
//
// 状態を 1 つずつ渡す（`step`）。過去の演算子ごとに、1 つ前の値だけを覚える。未来の演算子（`eventually` など）は監視できないので、
// そういう `assert` は書き出していない。
export const MONITORED: readonly string[] = [];

export class Monitor {
  private pos = 0;
  private prev: Array<Map<string, boolean>> = Array.from({ length: 0 }, () => new Map());
  private prevArg: Array<Map<string, boolean>> = Array.from({ length: 0 }, () => new Map());

  /** 状態を 1 つ受け取って、いま破れている性質の名前を返す（なければ空）。 */
  step(c: State): string[] {
    const n = c;
    const pos = this.pos;
    const prev = this.prev;
    const prevArg = this.prevArg;
    const cur: Array<Map<string, boolean>> = Array.from({ length: 0 }, () => new Map());
    const arg: Array<Map<string, boolean>> = Array.from({ length: 0 }, () => new Map());
    this.prev = cur;
    this.prevArg = arg;
    this.pos = pos + 1;
    const violated: string[] = [];
    return violated;
  }
}

// ---- ログ（`uso800 trace` のログの形）を読んで、仕様どおりか調べる ----

const SIG_NAMES: readonly string[] = ["Item", "Order"];
const SIG_IDENT: Record<string, string> = { "Item": "Item", "Order": "Order" };
interface FieldMeta { name: string; owner: string; ident: string; isVar: boolean; mult: string; target: string; targetEnum: boolean }
export const FIELDS: readonly FieldMeta[] = [
  { name: "items", owner: "Order", ident: "items", isVar: false, mult: "some", target: "Item", targetEnum: false },
  { name: "status", owner: "Order", ident: "status", isVar: true, mult: "one", target: "Status", targetEnum: true },
  { name: "refunded", owner: "Order", ident: "refunded", isVar: true, mult: "lone", target: "Order", targetEnum: false },
];
export const ENUMS: Record<string, readonly string[]> = { "Status": STATUS };
const COUNTS: Record<string, number> = { "Status": N_STATUS, "Item": N_ITEM, "Order": N_ORDER };

export interface LogAction { name: string; args: Record<string, string> }
export interface DecodedLog { states: State[]; actions: Array<LogAction | null>; atomNames: Record<string, string[]> }

/** ログ（JSON）を、抽象の状態のトレースにする。形が合わないときは Error（メッセージつき）。 */
export function decode_log(log: any): DecodedLog {
  const atomNames: Record<string, string[]> = {};
  for (const sig of SIG_NAMES) {
    const given: string[] | undefined = log.sigs?.[sig];
    const names = given ?? (COUNTS[sig] === 1 ? [sig] : []);
    if (names.length !== COUNTS[sig]) throw new Error(`sig ${sig} の原子が ${names.length} 個（スコープは ${COUNTS[sig]} 個）`);
    atomNames[sig] = names;
  }
  const valueOf = (type: string, name: string): number | string => {
    if (ENUMS[type]) {
      if (!ENUMS[type]!.includes(name)) throw new Error(`enum ${type} に値 ${name} はありません`);
      return name;
    }
    const k = atomNames[type]!.indexOf(name);
    if (k < 0) throw new Error(`原子 ${name} は sig ${type} にありません`);
    return k;
  };
  const decodeState = (st: any): State => {
    const s: any = {};
    for (const f of FIELDS) {
      const rows: any[][] = f.isVar ? (st?.[f.name] ?? st?.[`${f.owner}.${f.name}`] ?? []) : (log.static?.[f.name] ?? log.static?.[`${f.owner}.${f.name}`] ?? []);
      const cells: Array<Array<number | string>> = Array.from({ length: COUNTS[f.owner]! }, () => []);
      for (const t of rows) {
        const o = atomNames[f.owner]!.indexOf(t[0]);
        if (o < 0) throw new Error(`フィールド ${f.name} の持ち主 ${t[0]} が sig ${f.owner} にありません`);
        cells[o]!.push(valueOf(f.target, t[1]));
      }
      s[f.ident] = cells.map((c) => {
        if (f.mult === "one") {
          if (c.length !== 1) throw new Error(`フィールド ${f.name} は one なのに ${c.length} 個の値があります`);
          return c[0];
        }
        if (f.mult === "lone") {
          if (c.length > 1) throw new Error(`フィールド ${f.name} は lone なのに ${c.length} 個の値があります`);
          return c.length ? c[0] : null;
        }
        if (f.mult === "some" && c.length === 0) throw new Error(`フィールド ${f.name} は some なのに空です`);
        return c;
      });
    }
    return s as State;
  };
  const states: State[] = (log.states ?? [{}]).map(decodeState);
  const actions: Array<LogAction | null> = (log.actions ?? []).map((a: any) => (a ? { name: a.name, args: a.args ?? {} } : null));
  return { states, actions, atomNames };
}

export interface Verdict { conforms: boolean; at?: number; reason?: string; monitor?: string[] }

/** ログが仕様で許されるか（`uso800 trace` と同じ判定: 各状態の構造と invariant・最初の状態の init・各遷移が操作か stutter）。 */
export function check_log(log: any, opts: { monitor?: boolean } = {}): Verdict {
  let d: DecodedLog;
  try {
    d = decode_log(log);
  } catch (e) {
    return { conforms: false, reason: `ログを読めません: ${(e as Error).message}` };
  }
  const { states, actions, atomNames } = d;
  const mon = opts.monitor ? new Monitor() : undefined;
  const monitor: string[] = [];
  for (let t = 0; t < states.length; t++) {
    const s = states[t]!;
    if (!well_formed(s)) return { conforms: false, at: t, reason: "状態の構造が合いません" };
    if (!invariants(s)) return { conforms: false, at: t, reason: "invariant が破れています" };
    if (mon) monitor.push(...mon.step(s).map((m) => `状態 ${t}: ${m}`));
  }
  if (!init(states[0]!)) return { conforms: false, at: 0, reason: "init が成り立ちません" };
  const resolve = (a: LogAction): Op | undefined => {
    const spec = (ACTIONS as Record<string, ActionSpec | undefined>)[a.name];
    if (!spec) return undefined;
    const args = spec.params.map((prm) => {
      const v = a.args[prm.name];
      if (v === undefined) return undefined;
      if (ENUMS_BY_IDENT[prm.type]) return ENUMS_BY_IDENT[prm.type]!.includes(v) ? v : undefined;
      const k = atomNames[IDENT_TO_SIG[prm.type]!]!.indexOf(v);
      return k < 0 ? undefined : k;
    });
    if (args.some((x) => x === undefined)) return undefined;
    return { action: a.name as ActionName, args: args as Arg[] };
  };
  for (let t = 0; t + 1 < states.length; t++) {
    const c = states[t]!;
    const n = states[t + 1]!;
    const given = actions[t] ?? null;
    let ok = false;
    if (given && given.name === "stutter") {
      ok = STUTTER && same_state(c, n);
    } else if (given) {
      const op = resolve(given);
      ok = op !== undefined && ACTIONS[op.action].guard(c, op.args) && ACTIONS[op.action].step(c, n, op.args);
    } else {
      ok = (STUTTER && same_state(c, n)) || allOps().some((op) => ACTIONS[op.action].guard(c, op.args) && ACTIONS[op.action].step(c, n, op.args));
    }
    if (!ok) return { conforms: false, at: t, reason: `遷移 ${t} → ${t + 1} が、仕様のどの操作でも説明できません` };
  }
  return opts.monitor && monitor.length ? { conforms: false, monitor, reason: "監視する性質が破れています" } : { conforms: true, monitor };
}

const ENUMS_BY_IDENT: Record<string, readonly string[]> = { "Status": STATUS };
const IDENT_TO_SIG: Record<string, string> = { "Item": "Item", "Order": "Order" };
// ---- 実装との突き合わせ（仕様ベースのテスト）----
//
// 任意の操作の列（**拒むべき操作も含む**）を実装に投げ、毎回、実装の状態を抽象化関数で写したものを仕様に照らす:
// 成功 ⇔ ガード、成功なら仕様の 1 回の遷移（効果とフレーム）、失敗なら状態は変わらない、invariant が保たれる。

/** 人が書く部分: 実装を包む（仕様ベースのテストの入口）。 */
export interface Sut<Impl> {
  /** 仕様の `init` を満たす初期状態の実装を作る。 */
  create(): Impl;
  /** **抽象化関数**: 実装の状態を、仕様の状態に写す。 */
  alpha(impl: Impl): State;
  /** 操作を実行する。受け入れたら true、拒んだら false（拒んだとき状態は変わらないこと）。 */
  apply(impl: Impl, op: Op): boolean;
}

/** 1 つの操作の列を実行して、仕様に照らす。ずれがあれば Error を投げる。 */
export function run_ops<Impl>(sut: Sut<Impl>, ops: Op[]): void {
  const impl = sut.create();
  let s = sut.alpha(impl);
  if (!well_formed(s) || !init(s) || !invariants(s)) throw new Error("初期状態が、仕様の init・invariant を満たしません");
  const trail: string[] = [];
  for (const op of ops) {
    trail.push(`${op.action}(${op.args.join(", ")})`);
    const spec = ACTIONS[op.action];
    const want = spec.guard(s, op.args);
    const ok = sut.apply(impl, op);
    const post = sut.alpha(impl);
    const fail = (why: string) => {
      throw new Error(`${why}（${trail.join(" → ")}）`);
    };
    if (ok !== want) fail(want ? "仕様は許すのに、実装が拒みました（厳しすぎる）" : "仕様は拒むのに、実装が受け入れました（ゆるすぎる）");
    if (ok) {
      if (!spec.step(s, post, op.args)) fail("受け入れたが、結果が仕様の 1 回の遷移（効果とフレーム）と違います");
      if (!invariants(post)) fail("受け入れたあと、invariant が破れました");
    } else if (!same_state(s, post)) {
      fail("拒んだのに、状態が変わりました");
    }
    s = post;
  }
}


