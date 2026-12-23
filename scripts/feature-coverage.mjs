#!/usr/bin/env node
// Forge・Electrum・Quint の機能を uso800 が持っているか、を uso800 自身で確かめる（docs/spec/selfcheck.md の 7 章）
//
//   node scripts/feature-coverage.mjs target/debug/uso800 [--json OUT]
//
// 1. selfcheck/features/{forge,electrum,quint}.json を読み、形を確かめる（ID・状態・要る欄・ファイルがあるか）
// 2. 証拠（witness）を 1 つずつ実際に動かし、決まった終了コードと出力で終わるかを見る
// 3. 一覧と実行の結果を selfcheck/features/coverage-data.uso に書き出し、coverage.uso の規則で check する
//    （主張に証拠がなければ反例になる）。規則そのもののテストと要件ファイルの req check も回す
// 4. 道具ごと・状態ごとの数と、一部・ない・足さないの一覧を出す
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const args = process.argv.slice(2);
const uso = args.find((a) => !a.startsWith('--')) ?? 'target/debug/uso800';
const jsonOut = args.includes('--json') ? args[args.indexOf('--json') + 1] : null;
const DIR = 'selfcheck/features';
const TOOLS = [
  ['forge', 'Forge', 'FG'],
  ['electrum', 'Electrum', 'EL'],
  ['quint', 'Quint', 'QN'],
];
const STATUS = { has: 'Has', partial: 'Partial', not_added: 'NotAdded', missing: 'Missing' };

const errors = [];
const err = (m) => errors.push(m);

// ---- 1. 一覧を読む ----
const features = [];
for (const [file, tool, prefix] of TOOLS) {
  const p = join(DIR, `${file}.json`);
  if (!existsSync(p)) {
    err(`${p} がありません`);
    continue;
  }
  let list;
  try {
    list = JSON.parse(readFileSync(p, 'utf8'));
  } catch (e) {
    err(`${p} が JSON として読めません: ${e.message}`);
    continue;
  }
  if (!Array.isArray(list) || list.length === 0) err(`${p}: 機能が 1 つもありません`);
  for (const f of list ?? []) {
    const where = `${p} の ${f.id ?? '(ID なし)'}`;
    if (!new RegExp(`^${prefix}-\\d{2,3}$`).test(f.id ?? '')) err(`${where}: ID は ${prefix}-01 の形にします`);
    if (f.tool !== tool) err(`${where}: tool は ${tool} のはずです（${f.tool}）`);
    if (!(f.status in STATUS)) err(`${where}: status が ${Object.keys(STATUS).join('・')} のどれでもありません（${f.status}）`);
    for (const k of ['name', 'source']) if (!f[k]) err(`${where}: ${k} が空です`);
    for (const t of f.tests ?? []) {
      // `*` を含むパスは、フォルダがあるかだけを見る
      const base = t.includes('*') ? t.slice(0, t.lastIndexOf('/')) : t;
      if (!existsSync(base)) err(`${where}: tests の ${t} がありません`);
    }
    for (const w of f.witness ?? []) {
      if (!w.spec || !existsSync(w.spec)) err(`${where}: witness の spec ${w.spec} がありません`);
      if (!Array.isArray(w.run) || w.run.length === 0) err(`${where}: witness の run が空です`);
    }
    features.push({ ...f, witness: f.witness ?? [] });
  }
}
const ids = features.map((f) => f.id);
for (const id of new Set(ids)) if (ids.filter((x) => x === id).length > 1) err(`ID ${id} が重なっています`);

// ---- 2. 証拠を動かす ----
let wn = 0;
for (const f of features) {
  f.witness.forEach((w, i) => {
    w.atom = `${f.id.replace('-', '')}_w${i + 1}`;
    if (!w.spec || !existsSync(w.spec) || !Array.isArray(w.run) || w.run.length === 0) {
      w.passed = false;
      return;
    }
    const argv = [w.run[0], w.spec, ...w.run.slice(1), '--plain'];
    const r = spawnSync(uso, argv, { encoding: 'utf8', timeout: 300_000, maxBuffer: 64 << 20 });
    const out = (r.stdout ?? '') + (r.stderr ?? '');
    const exit = r.status;
    const want = w.exit ?? 0;
    const miss = (w.stdout ?? []).filter((s) => !out.includes(s));
    w.passed = exit === want && miss.length === 0;
    wn++;
    if (!w.passed) {
      const why = exit !== want ? `終了コード ${exit}（期待は ${want}）` : `出力に ${JSON.stringify(miss)} がない`;
      err(`${f.id} の証拠 ${w.atom}: uso800 ${argv.join(' ')} → ${why}\n${out.split('\n').slice(-8).join('\n')}`);
    }
  });
}

// ---- 3. 一覧を uso800 の仕様に書き出して check する ----
const ws = features.flatMap((f) => f.witness.map((w) => w.atom));
const fs = features.map((f) => f.id.replace('-', ''));
const lines = [
  '// 生成したファイルです。手で直さないでください（node scripts/feature-coverage.mjs が書き出します）',
  '// Forge・Electrum・Quint の機能の一覧（selfcheck/features/*.json）と、証拠を動かした結果',
  'open coverage',
  '',
];
const chunk = (xs, n) => Array.from({ length: Math.ceil(xs.length / n) }, (_, i) => xs.slice(i * n, i * n + n));
for (const c of chunk(ws, 8)) lines.push(`one sig ${c.join(', ')} extends Witness {}`);
for (const c of chunk(fs, 8)) lines.push(`one sig ${c.join(', ')} extends Feature {}`);
const set = (xs) => (xs.length ? xs.join(' + ') : 'none');
lines.push('', 'invariant listed {');
lines.push(`  Witness = ${set(ws)}`);
lines.push(`  Feature = ${set(fs)}`);
for (const f of features) {
  const a = f.id.replace('-', '');
  const wit = f.witness.map((w) => w.atom);
  lines.push(`  ${a}.tool = ${f.tool} and ${a}.status = ${STATUS[f.status] ?? 'Missing'} and ${a}.witnesses = ${set(wit)}`);
}
lines.push(`  Run.passed = ${set(features.flatMap((f) => f.witness.filter((w) => w.passed).map((w) => w.atom)))}`);
lines.push(`  Notes.gap = ${set(features.filter((f) => (f.gap ?? '').trim()).map((f) => f.id.replace('-', '')))}`);
lines.push(`  Notes.decision = ${set(features.filter((f) => (f.decision ?? '').trim()).map((f) => f.id.replace('-', '')))}`);
lines.push('}', '');
const scope = `for 3 but ${Math.max(ws.length, 1)} Witness, ${Math.max(fs.length, 1)} Feature`;
lines.push('// 一覧が作れること（空振りの検出）');
lines.push(`run Consistent {} ${scope}`);
lines.push('// 主張に証拠か理由があること（REQ-FC-02〜07）');
for (const a of ['ClaimsBacked', 'EveryToolListed', 'NoOrphanWitness']) lines.push(`check ${a} ${scope}`);
const dataPath = join(DIR, 'coverage-data.uso');
writeFileSync(dataPath, lines.join('\n') + '\n');

const run = (argv) => spawnSync(uso, argv, { encoding: 'utf8', timeout: 600_000, maxBuffer: 64 << 20 });
const chk = run(['check', dataPath, '--all', '--json']);
let results = [];
try {
  const j = JSON.parse(chk.stdout);
  results = Array.isArray(j) ? j : (j.results ?? [j]);
} catch {
  err(`coverage-data.uso の check の出力が読めません（終了コード ${chk.status}）\n${chk.stdout}${chk.stderr}`);
}
for (const r of results) {
  const name = r.command?.name ?? r.command ?? '?';
  const st = r.status;
  if (name === 'Consistent' ? st !== 'sat' : st !== 'ok') {
    err(`coverage-data.uso の ${name}: ${st}（Consistent は sat、ほかは反例なしのはず）`);
  }
}
if (results.length !== 4) err(`coverage-data.uso のコマンドが 4 個ではありません（${results.length} 個）`);
const t = run(['test', join(DIR, 'coverage.uso'), '--plain']);
if (t.status !== 0) err(`coverage.uso の規則のテストが通りません\n${t.stdout}${t.stderr}`);
const q = run(['req', 'check', join(DIR, 'coverage.requirements.md'), '--plain']);
if (q.status !== 0 || !q.stdout.includes('エラー 0 件、注意 0 件')) err(`coverage.requirements.md の req check\n${q.stdout}${q.stderr}`);

// ---- 4. まとめ ----
const count = (tool, st) => features.filter((f) => f.tool === tool && f.status === st).length;
console.log('機能の一覧（ある・一部・足さないと決めた・ない）');
for (const [, tool] of TOOLS) {
  const n = features.filter((f) => f.tool === tool).length;
  console.log(`  ${tool.padEnd(8)} ${n} 個: ある ${count(tool, 'has')}・一部 ${count(tool, 'partial')}・足さない ${count(tool, 'not_added')}・ない ${count(tool, 'missing')}`);
}
for (const st of ['partial', 'missing']) {
  const xs = features.filter((f) => f.status === st);
  if (xs.length) console.log(`${st === 'partial' ? '一部' : 'ない'}:`);
  for (const f of xs) console.log(`  ${f.id} ${f.name}: ${f.gap}`);
}
console.log(`証拠: ${wn} 個を動かし、${features.flatMap((f) => f.witness).filter((w) => w.passed).length} 個が決まった結果で終わりました`);
console.log(`規則: coverage-data.uso の check ${results.length} 個、coverage.uso のテスト、要件ファイルの req check`);
if (jsonOut) writeFileSync(jsonOut, JSON.stringify({ features, errors }, null, 2));
if (errors.length) {
  console.log(`\n問題 ${errors.length} 件:`);
  for (const e of errors) console.log(`- ${e}`);
  process.exit(1);
}
console.log('OK: どの主張にも、証拠か理由があります');
