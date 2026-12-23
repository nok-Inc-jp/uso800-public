// ランダムな仕様の生成器（scripts/alloy-gen.mjs）のテスト。Alloy 本体は使わない（Alloy との突き合わせは alloy-diff.mjs）。
//
//   node scripts/alloy-gen-test.mjs [uso800 の道] [--count N] [--seed S]
//
// 種を固定して仕様を作り、次を確かめる。
//   1. 同じ種なら同じ仕様ができる（生成が決まった順序で動く）
//   2. uso800 の型検査が通る（エラーの診断がない）。列（`seq`）と過去の演算子（`before` `once` `historically` `since`
//      `triggered`）を使う仕様が、一定数以上ある（生成器が実際に出している）
//   3. `uso800 check` と `uso800 run` が最後まで動き、`internal_error` にならない。反例・例は uso800 の評価器で検算されるので、
//      回路と評価器の食い違いがあれば `internal_error` になる
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { genStruct, genTemporal, genCount } from './alloy-gen.mjs';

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

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'alloy-gen-test-'));
let failures = 0;
const ng = (msg) => {
  failures++;
  console.log(`NG: ${msg}`);
};

const kinds = [
  ['struct', genStruct],
  ['temporal', genTemporal],
  ['count', genCount],
];
const stats = { seq: 0, past: 0, specs: 0, commands: 0, limit: 0 };
const SEQ_RE = /\b(isEmpty|hasDups|first|last|rest|butlast|append|setAt|insert|delete|subseq|idxOf|lastIdxOf|elems|inds)\[|: seq /;
const PAST_RE = /\((before|once|historically) |\) (since|triggered) /;

for (const [kind, gen] of kinds) {
  for (let i = 0; i < count; i++) {
    const s = seed * 1000003 + i;
    const text = gen(s);
    if (gen(s) !== text) ng(`${kind} seed=${s}: 同じ種で違う仕様ができた`);
    const file = path.join(dir, `${kind}_${i}.uso`);
    fs.writeFileSync(file, text);
    stats.specs++;
    if (SEQ_RE.test(text)) stats.seq++;
    if (PAST_RE.test(text)) stats.past++;
    for (const cmd of ['check', 'run']) {
      const r = spawnSync(uso, [cmd, file, '--json'], { encoding: 'utf8', timeout: 120000, maxBuffer: 1 << 28 });
      let js;
      try {
        js = JSON.parse(r.stdout);
      } catch {
        ng(`${kind} seed=${s} (${cmd}): JSON を読めない（終了コード ${r.status}）\n${r.stderr.slice(0, 300)}`);
        continue;
      }
      for (const j of Array.isArray(js) ? js : [js]) {
        stats.commands++;
        // 関係が大きすぎる（E0901）は、上限に当たっただけ（alloy-diff も飛ばす）。数を数えて、多すぎないことだけ確かめる
        const errs = (j.diagnostics ?? []).filter((d) => d.severity === 'error' && d.code !== 'E0901');
        if ((j.diagnostics ?? []).some((d) => d.code === 'E0901')) stats.limit++;
        if (errs.length) ng(`${kind} seed=${s} (${cmd}): ${errs.map((d) => `${d.code} ${d.message}`).join(' / ')}`);
        if (j.status === 'internal_error' || j.status === 'error') ng(`${kind} seed=${s} (${cmd}): status=${j.status}`);
      }
    }
  }
}

console.log(`仕様 ${stats.specs} 個・コマンド ${stats.commands} 個（列を使う仕様 ${stats.seq}・過去の演算子を使う仕様 ${stats.past}・上限 E0901 に当たったコマンド ${stats.limit}）`);
if (stats.limit > stats.commands * 0.03) ng(`上限（E0901）に当たったコマンドが多すぎます（${stats.limit} / ${stats.commands}）`);
const need = Math.max(2, Math.floor(count / 20));
if (stats.seq < need) ng(`列を使う仕様が少なすぎます（${stats.seq} < ${need}）`);
if (stats.past < need) ng(`過去の演算子を使う仕様が少なすぎます（${stats.past} < ${need}）`);
fs.rmSync(dir, { recursive: true, force: true });
if (failures) {
  console.log(`${failures} 件の失敗`);
  process.exit(1);
}
console.log('OK');
