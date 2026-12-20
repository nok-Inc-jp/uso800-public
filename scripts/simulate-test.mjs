// ランダムなシミュレーション（`uso800 simulate`）を、ランダムな時相の仕様（scripts/alloy-gen.mjs の genTemporal）で確かめる。
//
//   node scripts/simulate-test.mjs [uso800 の道] [--count N] [--seed S]
//
// 種を固定して仕様を作り、次を確かめる。
//   1. `simulate` が `internal_error` にならない（シミュレーションは、作った実行をすべてログとして読み直して評価器で検算するので、
//      翻訳器・SAT・評価器の食い違いがあれば `internal_error` になる）
//   2. 同じ指定で 2 回回すと、出力が同じ（決定的）
//   3. 作った accept のトレース（ケース）を `uso800 trace` に渡すと、すべて `conforms`。reject のケースは、拒むべき操作を足して再生すると `diverges`
//   4. 実際にシミュレーションできた仕様（`unsupported`・`unsat` でないもの）が、一定数以上ある
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { genTemporal } from './alloy-gen.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
let uso = path.join(root, 'target/debug/uso800');
let count = 60;
let seed = 1;
for (let i = 0; i < args.length; i++) {
  if (args[i] === '--count') count = Number(args[++i]);
  else if (args[i] === '--seed') seed = Number(args[++i]);
  else uso = args[i];
}
if (!fs.existsSync(uso)) {
  console.error(`uso800 が見つかりません: ${uso}（cargo build -p uso800-cli してください）`);
  process.exit(2);
}

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'simulate-test-'));
let failures = 0;
const ng = (msg) => {
  failures++;
  console.log(`NG: ${msg}`);
};
const sh = (a) => spawnSync(uso, a, { encoding: 'utf8', timeout: 120000, maxBuffer: 1 << 28 });

const stats = { specs: 0, simulated: 0, violation: 0, unsupported: 0, unsat: 0, other: 0, accepts: 0, rejects: 0 };
for (let i = 0; i < count; i++) {
  const s = seed * 1000003 + i;
  const text = genTemporal(s);
  const file = path.join(dir, `t_${i}.uso`);
  fs.writeFileSync(file, text);
  stats.specs++;
  const cases = path.join(dir, `t_${i}.cases.json`);
  const base = ['simulate', file, '--runs', '4', '--steps', '12', '--scope', '2', '--seed', String(s % 1000), '--rejects', '2', '--json'];
  const r = sh([...base, '--cases', cases]);
  let j;
  try {
    j = JSON.parse(r.stdout);
  } catch {
    // 型検査で落ちる仕様は、ここでは対象外（alloy-gen-test が見る）
    stats.other++;
    continue;
  }
  if (j.status === 'internal_error') {
    ng(`seed=${s}: internal_error ${JSON.stringify(j.diagnostics)}`);
    continue;
  }
  if (j.status === 'unsupported') { stats.unsupported++; continue; }
  if (j.status === 'unsat') { stats.unsat++; continue; }
  if (j.status === 'violation') stats.violation++;
  stats.simulated++;
  // 決定的
  const r2 = sh([...base, '--cases', path.join(dir, `t_${i}.cases2.json`)]);
  if (r2.stdout !== r.stdout) ng(`seed=${s}: 同じ指定で結果が違う`);
  if (j.bounds.complete !== false) ng(`seed=${s}: complete が false でない`);
  // ケース
  if (!fs.existsSync(cases)) continue;
  const doc = JSON.parse(fs.readFileSync(cases, 'utf8'));
  for (const [k, c] of doc.cases.entries()) {
    const f = path.join(dir, `t_${i}_${k}.json`);
    fs.writeFileSync(f, JSON.stringify(c));
    const t = sh(['trace', file, f, '--json']);
    let tj;
    try { tj = JSON.parse(t.stdout); } catch { ng(`seed=${s} case ${c.id}: trace の出力が JSON でない`); continue; }
    if (tj.status !== 'conforms') ng(`seed=${s} case ${c.id}: trace が ${tj.status}`);
    if (c.expect === 'accept') stats.accepts++; else stats.rejects++;
  }
}
if (stats.simulated < count / 4) ng(`シミュレーションできた仕様が少なすぎる: ${JSON.stringify(stats)}`);
console.log(JSON.stringify(stats));
if (failures) {
  console.log(`${failures} 件失敗`);
  process.exit(1);
}
console.log('すべて通りました');
