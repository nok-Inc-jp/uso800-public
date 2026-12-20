#!/usr/bin/env node
// `uso800 export ts` が作る実行できるモデルと、uso800 本体（`trace`）の判定が一致するかを調べる差分テスト（Round 29）。
// 意味の二重化（仕様の意味を、評価器とは別に TypeScript でも持つこと）のずれを見つけるためのもの。
//
//   node scripts/export-ts-test.mjs [uso800 の道] [--seeds N] [--mutants K]
//
// 1. `uso800 simulate` で、仕様どおりの実行（accept）と、拒むべき操作（reject）のケースを作る
// 2. ケースの原子の数ごとに `uso800 export ts --scope …` でモデルを作り、Node（型の剥がし）で読み込む
// 3. accept: `trace` が conforms ⇔ モデルの `check_log` が conforms（どちらも conforms のはず）
//    reject: 拒むべき操作のガードがモデルで偽。その操作を足したログを `trace` に渡した判定とモデルの判定が一致
//    変異: accept のログの値・操作の引数・操作の名前を 1 か所変えたログで、`trace` とモデルの判定が一致
// 4. 過去の演算子の監視器: 題材の `assert`（過去の演算子）を `invariant` に書き直した仕様を `trace` に渡した判定と、
//    モデルの監視器の判定が一致
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL, fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
let uso = path.join(root, 'target/debug/uso800');
let seeds = 6;
let mutants = 8;
for (let i = 0; i < args.length; i++) {
  if (args[i] === '--seeds') seeds = Number(args[++i]);
  else if (args[i] === '--mutants') mutants = Number(args[++i]);
  else uso = args[i];
}
if (!fs.existsSync(uso)) {
  console.error(`uso800 が見つかりません: ${uso}（cargo build -p uso800-cli してください）`);
  process.exit(2);
}
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'export-ts-test-'));
const sh = (a) => spawnSync(uso, a, { encoding: 'utf8', timeout: 120000, maxBuffer: 1 << 28 });

let failures = 0;
const ng = (msg) => {
  failures++;
  if (failures <= 20) console.log(`NG: ${msg}`);
};
const stats = { specs: 0, models: 0, accept: 0, reject: 0, mutants: 0, mutantsDiverge: 0, mutantsOk: 0, skipped: 0, monitor: 0, monitorViolation: 0 };

// 種つきの乱数（mulberry32）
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

const models = new Map(); // 鍵（スペック + スコープ）→ 読み込んだモデル
async function modelFor(spec, scopeText) {
  const key = `${spec}|${scopeText}`;
  if (models.has(key)) return models.get(key);
  const file = path.join(dir, `model_${models.size}.ts`);
  const r = sh(['export', 'ts', spec, '--scope', scopeText, '--out', file, '--plain']);
  if (r.status !== 0) {
    ng(`export ts が失敗 (${spec}, ${scopeText}): ${r.stdout}${r.stderr}`);
    models.set(key, null);
    return null;
  }
  const m = await import(pathToFileURL(file).href);
  stats.models++;
  models.set(key, m);
  return m;
}

// ケースの原子の数から、`--scope` の文字列を作る（ケースに出てこない sig は 0 個。`allSigs` はその仕様の sig の名前）
let allSigs = [];
function scopeOf(log) {
  return allSigs.map((sig) => `${(log.sigs ?? {})[sig]?.length ?? 0} ${sig}`).join(', ');
}

// `trace` の判定: conforms か（true・false）。ログ・仕様の誤りは undefined
function traceVerdict(spec, log, tag) {
  const f = path.join(dir, `log_${tag}.json`);
  fs.writeFileSync(f, JSON.stringify(log));
  const t = sh(['trace', spec, f, '--json']);
  let j;
  try {
    j = JSON.parse(t.stdout);
  } catch {
    return undefined;
  }
  if (j.status === 'conforms') return true;
  if (j.status === 'diverges') return false;
  return undefined;
}

const clone = (x) => JSON.parse(JSON.stringify(x));

// ログの値を 1 か所だけ変える（形は保つ: one は 1 つ、lone は 0〜1 個、some は 1 個以上）
function mutate(model, log, r) {
  const m = clone(log);
  m.sigs ??= {};
  const pick = (xs) => xs[Math.floor(r() * xs.length)];
  const kinds = ['value', 'arg', 'action'];
  const kind = pick(kinds);
  if (kind === 'value') {
    const t = Math.floor(r() * m.states.length);
    const fields = model.FIELDS.filter((f) => f.isVar);
    if (fields.length === 0) return undefined;
    const f = pick(fields);
    const owners = m.sigs[f.owner] ?? [];
    if (owners.length === 0) return undefined;
    const o = pick(owners);
    const key = f.name in m.states[t] ? f.name : `${f.owner}.${f.name}`;
    const rows = (m.states[t][key] ?? []).filter((row) => row[0] !== o);
    const mine = (m.states[t][key] ?? []).filter((row) => row[0] === o);
    const targets = f.targetEnum ? model.ENUMS[f.target] : (m.sigs[f.target] ?? []);
    if (targets.length === 0) return undefined;
    const rnd = () => pick(targets);
    let next;
    if (f.mult === 'one') next = [[o, rnd()]];
    else if (f.mult === 'lone') next = r() < 0.4 ? [] : [[o, rnd()]];
    else {
      // set・some: 要素を 1 つ足すか外す
      const cur = mine.map((row) => row[1]);
      const v = rnd();
      const has = cur.includes(v);
      const upd = has ? cur.filter((x) => x !== v) : [...cur, v];
      if (f.mult === 'some' && upd.length === 0) return undefined;
      next = upd.map((x) => [o, x]);
    }
    m.states[t][key] = [...rows, ...next];
    return m;
  }
  const acts = (m.actions ?? []).map((a, i) => [a, i]).filter(([a]) => a && a.name !== 'stutter');
  if (acts.length === 0) return undefined;
  const [a] = pick(acts);
  if (kind === 'arg') {
    const ks = Object.keys(a.args ?? {});
    if (ks.length === 0) return undefined;
    const k = pick(ks);
    const spec = model.ACTIONS[a.name];
    const prm = spec.params.find((p) => p.name === k);
    const dom = prm && m.sigs[Object.keys(m.sigs).find((s) => s === prm.type)];
    if (!dom) return undefined;
    a.args[k] = pick(dom);
    return m;
  }
  const others = model.ACTION_NAMES.filter((n) => n !== a.name && model.ACTIONS[n].params.length === Object.keys(a.args).length);
  if (others.length === 0) return undefined;
  const nn = pick(others);
  const old = a.args;
  a.name = nn;
  a.args = {};
  model.ACTIONS[nn].params.forEach((p, i) => {
    a.args[p.name] = Object.values(old)[i];
  });
  return m;
}

async function runSpec(spec, label) {
  stats.specs++;
  const text = fs.readFileSync(spec, 'utf8');
  const allCases = [];
  for (let seed = 1; seed <= seeds; seed++) {
    const out = path.join(dir, `cases_${label}_${seed}.json`);
    const r = sh(['simulate', spec, '--runs', '4', '--steps', '8', '--scope', '2', '--seed', String(seed), '--rejects', '3', '--cases', out, '--json']);
    if (!fs.existsSync(out)) {
      ng(`${spec}: simulate がケースを作りませんでした（seed ${seed}）: ${r.stdout.slice(0, 200)}`);
      continue;
    }
    allCases.push(...JSON.parse(fs.readFileSync(out, 'utf8')).cases);
  }
  allSigs = [...new Set(allCases.flatMap((c) => Object.keys(c.sigs ?? {})))];
  let n = 0;
  const r = rng(12345);
  for (const c of allCases) {
    const sc = scopeOf(c);
    const m = await modelFor(spec, sc);
    if (!m) continue;
    n++;
    const meta = { id: c.id, kind: c.kind, expect: c.expect };
    delete meta.x;
    if (c.expect === 'accept') {
      stats.accept++;
      const log = clone(c);
      const t = traceVerdict(spec, log, 'a');
      const v = m.check_log(log);
      if (t !== true) ng(`${label} ${c.id}: simulate の accept なのに trace が conforms でない`);
      if (v.conforms !== true) ng(`${label} ${c.id}: モデルが accept のケースを拒んだ: ${v.reason}`);
      // 変異
      for (let k = 0; k < mutants; k++) {
        const mu = mutate(m, log, r);
        if (!mu) continue;
        const tv = traceVerdict(spec, mu, 'm');
        if (tv === undefined) {
          stats.skipped++;
          continue;
        }
        const mv = m.check_log(mu).conforms;
        stats.mutants++;
        if (tv) stats.mutantsOk++;
        else stats.mutantsDiverge++;
        if (tv !== mv) {
          fs.writeFileSync(path.join(dir, `mismatch_${stats.mutants}.json`), JSON.stringify(mu, null, 2));
          ng(`${label} ${c.id}: 変異で判定が違う（trace=${tv ? 'conforms' : 'diverges'}、モデル=${mv ? 'conforms' : 'diverges'}）。ログ: ${path.join(dir, `mismatch_${stats.mutants}.json`)}`);
        }
      }
    } else if (c.expect === 'reject' && c.attempt) {
      stats.reject++;
      // 拒むべき操作: 最後の状態のまま、その操作をしたログ
      const log = clone(c);
      delete log.attempt;
      log.states = [...log.states, clone(log.states[log.states.length - 1])];
      log.actions = [...(log.actions ?? []), c.attempt];
      const tv = traceVerdict(spec, log, 'r');
      const mv = m.check_log(log);
      if (tv !== false) ng(`${label} ${c.id}: reject のケースを trace が受け入れた/読めなかった`);
      if (mv.conforms) ng(`${label} ${c.id}: モデルが、拒むべき操作を受け入れた`);
      // ガードが偽（モデルの enabled に入らない）
      const last = m.decode_log(log).states.at(-2);
      const spec_ = m.ACTIONS[c.attempt.name];
      const args = spec_.params.map((p) => {
        const v = c.attempt.args[p.name];
        return m.DOMAINS[p.type].includes(v) ? v : c.sigs[p.type].indexOf(v);
      });
      if (spec_.guard(last, args)) ng(`${label} ${c.id}: 拒むべき操作のガードがモデルで真`);
    }
  }
  return n;
}

// 監視器: assert（過去の演算子）を invariant に書き直した仕様で trace と突き合わせる
async function runMonitor(spec, label) {
  const text = fs.readFileSync(spec, 'utf8');
  const inv = text.replace(/assert (\w+) \{\n\s*always ([^\n]*)\n\}/g, 'invariant $1 {\n  $2\n}');
  if (inv === text) return;
  const invSpec = path.join(dir, `${label}.inv.uso`);
  fs.writeFileSync(invSpec, inv);
  const baseCases = [];
  for (let seed = 1; seed <= seeds; seed++) {
    const out = path.join(dir, `mcases_${label}_${seed}.json`);
    sh(['simulate', spec, '--runs', '6', '--steps', '8', '--scope', '2', '--seed', String(100 + seed), '--rejects', '0', '--cases', out, '--json']);
    if (fs.existsSync(out)) baseCases.push(...JSON.parse(fs.readFileSync(out, 'utf8')).cases);
  }
  allSigs = [...new Set(baseCases.flatMap((c) => Object.keys(c.sigs ?? {})))];
  const r = rng(777);
  for (const c of baseCases.filter((x) => x.expect === 'accept')) {
    const m = await modelFor(spec, scopeOf(c));
    if (!m) continue;
    const logs = [clone(c)];
    for (let k = 0; k < mutants; k++) {
      const mu = mutate(m, c, r);
      if (mu) logs.push(mu);
    }
    for (const log of logs) {
      // 変異のログの action の整合は問わない（invariant の判定だけを見るため、操作の指定を外す）
      delete log.actions;
      // 遷移が説明できるかは別なので、状態ごとの invariant だけ見る仕様（操作なし）を作る
      const t = traceVerdictInvariantsOnly(invSpec, log);
      const mon = new m.Monitor();
      const viol = [];
      const d = m.decode_log(log);
      d.states.forEach((s, i) => {
        viol.push(...mon.step(s).map((x) => `${i}:${x}`));
        if (!m.invariants(s)) viol.push(`${i}:invariants`);
      });
      stats.monitor++;
      if (viol.length) stats.monitorViolation++;
      if (t === undefined) continue;
      if (t !== (viol.length === 0)) ng(`${label} ${c.id}: 監視器の判定が違う（trace=${t ? 'conforms' : 'diverges'}、監視器=${viol.join(',') || '破れなし'}）`);
    }
  }
}

// 操作の指定がないログでは、trace は遷移を全 action で説明する。状態の列が操作で説明できないとき（変異）は
// 遷移の diverges と invariant の diverges が区別できないので、invariant だけの仕様（action と stutter を何でも許す）で調べる
function traceVerdictInvariantsOnly(spec, log) {
  const text = fs.readFileSync(spec, 'utf8').replace(/option stutter = off\n/, '');
  // action をすべて「何でもあり」にすると意味が変わるので、action の部分を取り除いた仕様を使う
  const noActions = text.replace(/action \w+\[[^\]]*\] \{[^}]*\}\n?/g, '');
  const f = path.join(dir, 'inv_only.uso');
  fs.writeFileSync(f, noActions);
  return traceVerdict(f, log, 'i');
}

const specs = [
  [path.join(root, 'examples/order.uso'), 'order'],
  [path.join(root, 'examples/export/library.uso'), 'library'],
  [path.join(root, 'examples/requirements/lend.uso'), 'lend'],
];
for (const [spec, label] of specs) {
  const n = await runSpec(spec, label);
  await runMonitor(spec, label);
  console.log(`${label}: ケース ${n} 件`);
}
console.log(
  `書き出したコード ${stats.models} 個・accept ${stats.accept}・reject ${stats.reject}・変異 ${stats.mutants}（trace が conforms ${stats.mutantsOk}・diverges ${stats.mutantsDiverge}）・監視器 ${stats.monitor}（破れ ${stats.monitorViolation}）・読めず除外 ${stats.skipped}`,
);
if (stats.mutantsDiverge === 0 || stats.accept === 0) {
  console.log('NG: 変異で diverges になったものがない（テストが効いていない）');
  failures++;
}
if (failures) {
  console.log(`差分テスト: ${failures} 件のずれがあります`);
  process.exit(1);
}
console.log('差分テスト: trace とモデルの判定は、すべて一致しました');
