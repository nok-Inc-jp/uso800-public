#!/usr/bin/env node
// uso800 で uso800 を検査する: モデルに基づくテスト（部分ログの enabled・maybe・disabled）
//
// 仕様: selfcheck/partial-enabled.uso（判定の定義と法則）。題材の仕様: examples/order.uso
//
// 流れ:
//   1. `uso800 testgen examples/order.uso` で、仕様が許す実行（accept のケース）を作る
//   2. ケースの状態の一部を未知（null）にした部分ログを作る（ときどき、既知の状態の値を壊して矛盾したログにする）
//   3. 実装（`uso800 enabled --log 部分ログ --step K`。SAT で埋める）の判定を取る
//   4. 答え（oracle）は、未知の値の全部の埋め方を総当たりし、`uso800 trace`（評価器）でログ全体が
//      仕様に合う埋め方だけを残し、その各状態 K を `uso800 enabled`（既知の状態の数え上げ）にかけて作る。
//      どの埋め方でも有効 = enabled、どの埋め方でもない = disabled、両方 = maybe、合う埋め方なし = consistent:false
//   5. 実装と oracle が一致することと、partial-enabled.uso の法則（action ごとにちょうど 1 つの判定・
//      状態 K に未知がなければ maybe なし）を確かめる
//
// 使い方: node scripts/selfcheck-partial-test.mjs target/debug/uso800 [--count N] [--seed S] [--keep DIR]

import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const args = process.argv.slice(2);
const bin = args[0];
if (!bin) {
  console.error('使い方: node scripts/selfcheck-partial-test.mjs <uso800> [--count N] [--seed S] [--keep DIR]');
  process.exit(64);
}
const opt = (name, dflt) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : dflt;
};
const COUNT = Number(opt('--count', 30));
const SEED = Number(opt('--seed', 20260));
const KEEP = opt('--keep', null);
const SPEC = 'examples/order.uso';
const STATUSES = ['Unpaid', 'Paid', 'Shipped', 'Cancelled'];
const ACTIONS = ['pay', 'ship', 'cancel', 'refund'];

function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const rand = rng(SEED);
const pick = (xs) => xs[Math.floor(rand() * xs.length)];

const dir = mkdtempSync(join(tmpdir(), 'uso800-selfcheck-'));
if (KEEP) mkdirSync(KEEP, { recursive: true });
let fileNo = 0;
function run(argv, json) {
  const r = spawnSync(bin, argv, { encoding: 'utf8', maxBuffer: 1 << 28 });
  if (r.error) throw r.error;
  let out = null;
  if (json) {
    try {
      out = JSON.parse(r.stdout);
    } catch {
      throw new Error(`JSON でない出力: ${argv.join(' ')}\n${r.stdout}\n${r.stderr}`);
    }
  }
  return { status: r.status, out };
}
function writeLog(log) {
  const p = join(dir, `log-${fileNo++}.json`);
  writeFileSync(p, JSON.stringify(log));
  return p;
}

// ---- ケースの生成 ----
const tg = run(['testgen', SPEC, '--count', String(COUNT * 2), '--steps', '4', '--scope', '2', '--rejects', '0', '--json'], true).out;
const cases = tg.cases.filter((c) => c.kind === 'trace' && c.expect === 'accept');
if (cases.length === 0) {
  console.error('testgen のケースがありません');
  process.exit(1);
}

// ---- 総当たりの oracle ----
function* product(n) {
  // STATUSES^n
  const idx = new Array(n).fill(0);
  for (;;) {
    yield idx.map((i) => STATUSES[i]);
    let k = n - 1;
    while (k >= 0 && ++idx[k] === STATUSES.length) idx[k--] = 0;
    if (k < 0) return;
  }
}

function oracle(base, unknownStates, step) {
  const orders = base.sigs.Order;
  const valid = []; // 合う埋め方ごとの enabled の集合
  let fills = 0;
  const gen = function* (i) {
    if (i === unknownStates.length) {
      yield [];
      return;
    }
    for (const a of product(orders.length)) for (const rest of gen(i + 1)) yield [a, ...rest];
  };
  for (const f of gen(0)) {
    fills++;
    const log = JSON.parse(JSON.stringify(base));
    unknownStates.forEach((s, i) => {
      log.states[s].status = orders.map((o, j) => [o, f[i][j]]);
    });
    const p = writeLog(log);
    const t = run(['trace', SPEC, p, '--json'], true).out;
    if (t.status !== 'conforms') continue;
    const e = run(['enabled', SPEC, '--log', p, '--step', String(step), '--json'], true).out;
    if (e.partial) throw new Error('完全なログなのに partial が true');
    valid.push(new Set(e.result.enabled));
  }
  const verdict = {};
  if (valid.length === 0) return { consistent: false, verdict, fills, valid: 0 };
  for (const a of ACTIONS) {
    const n = valid.filter((s) => s.has(a)).length;
    verdict[a] = n === valid.length ? 'enabled' : n === 0 ? 'disabled' : 'maybe';
  }
  return { consistent: true, verdict, fills, valid: valid.length };
}

// ---- 本体 ----
const stats = { cases: 0, consistent: 0, inconsistent: 0, maybe: 0, enabled: 0, disabled: 0, unknownAtK: 0, fills: 0 };
const failures = [];
let n = 0;
for (const c of cases) {
  if (n >= COUNT) break;
  const len = c.states.length;
  const base = {
    sigs: c.sigs,
    static: c.static,
    states: JSON.parse(JSON.stringify(c.states)),
  };
  if (rand() < 0.6) base.actions = c.actions;
  // 完全な状態から始め、「記録されていない」ことにするのは status だけ（refunded は全状態で記録あり）
  const m = 1 + Math.floor(rand() * 2);
  const unknownStates = [];
  while (unknownStates.length < Math.min(m, len)) {
    const s = Math.floor(rand() * len);
    if (!unknownStates.includes(s)) unknownStates.push(s);
  }
  unknownStates.sort((a, b) => a - b);
  // ときどき既知の状態の値を壊す（合わない・絞られるログを作る）
  if (rand() < 0.35) {
    const known = [...Array(len).keys()].filter((s) => !unknownStates.includes(s));
    if (known.length > 0) {
      const s = pick(known);
      const row = pick(base.states[s].status);
      row[1] = pick(STATUSES);
    }
  }
  const step = Math.floor(rand() * len);
  // oracle は、未知の状態の status を埋めた完全なログで調べる（部分ログは status を null にしたもの）
  const orc = oracle(base, unknownStates, step);
  const partial = JSON.parse(JSON.stringify(base));
  for (const s of unknownStates) partial.states[s].status = null;
  const p = writeLog(partial);
  const r = run(['enabled', SPEC, '--log', p, '--step', String(step), '--json'], true);
  const res = r.out.result;
  n++;
  stats.cases++;
  stats.fills += orc.fills;
  const where = `case ${c.id} 未知の状態=${JSON.stringify(unknownStates)} step=${step} 埋め方=${orc.fills}（合う ${orc.valid}）`;
  const fail = (why) => {
    failures.push(`${where}: ${why}`);
    if (KEEP) writeFileSync(join(KEEP, `fail-${failures.length}.json`), JSON.stringify(partial, null, 2));
  };
  if (!res || (r.out.status !== 'ok' && r.out.status !== 'log_diverges')) {
    fail(`実装が結果を返さない: ${JSON.stringify(r.out).slice(0, 200)}`);
    continue;
  }
  if (res.consistent !== orc.consistent) {
    fail(`consistent: 実装 ${res.consistent} / oracle ${orc.consistent}`);
    continue;
  }
  if (!orc.consistent) {
    stats.inconsistent++;
    // 法則: 一貫していなければ、どの action にも判定が付かない（終了コード 1）
    if (r.out.status !== 'log_diverges') fail(`consistent:false の status が ${r.out.status}（log_diverges のはず）`);
    if (r.status !== 1) fail(`consistent:false の終了コードが ${r.status}（1 のはず）`);
    if ((res.enabled ?? []).length + (res.maybe ?? []).length + (res.disabled ?? []).length !== 0) fail('consistent:false なのに判定がある');
    continue;
  }
  stats.consistent++;
  if (unknownStates.includes(step)) stats.unknownAtK++;
  const got = {};
  for (const a of res.enabled) got[a] = 'enabled';
  for (const a of res.maybe) got[a] = (got[a] ? 'DUP:' : '') + 'maybe';
  for (const a of res.disabled) got[a] = (got[a] ? 'DUP:' : '') + 'disabled';
  for (const a of ACTIONS) {
    // 法則: action ごとにちょうど 1 つの判定
    if (!got[a] || got[a].startsWith('DUP')) fail(`${a}: 判定が 0 個か 2 個以上（${got[a]}）`);
    else if (got[a] !== orc.verdict[a]) fail(`${a}: 実装 ${got[a]} / oracle ${orc.verdict[a]}`);
    else stats[got[a]]++;
  }
  // 法則: 状態 K に未知がなければ maybe は出ない（state_has_unknown: false）
  if (res.state_has_unknown === false && res.maybe.length > 0) fail('状態 K に未知がないのに maybe');
  if (res.state_has_unknown !== unknownStates.includes(step)) fail(`state_has_unknown が ${res.state_has_unknown}（未知の状態: ${unknownStates}、step ${step}）`);
}

console.log(`部分ログの enabled: ${stats.cases} 件（合う ${stats.consistent}・矛盾 ${stats.inconsistent}、状態 K が未知 ${stats.unknownAtK}、総当たりした埋め方 ${stats.fills}）`);
console.log(`  action ごとの判定: enabled ${stats.enabled}・maybe ${stats.maybe}・disabled ${stats.disabled}`);
// 空振りの防止: 全部が同じ判定だと何も確かめていない
if (stats.maybe === 0 || stats.inconsistent === 0 || stats.enabled === 0 || stats.disabled === 0) {
  failures.push(`空振り: 判定の種類が揃っていません（${JSON.stringify(stats)}）。--count か --seed を変えてください`);
}
if (failures.length > 0) {
  console.error(`不一致 ${failures.length} 件`);
  for (const f of failures.slice(0, 20)) console.error('  ' + f);
  process.exit(1);
}
console.log('OK: 実装は oracle（総当たり + trace + enabled）と一致しました');
