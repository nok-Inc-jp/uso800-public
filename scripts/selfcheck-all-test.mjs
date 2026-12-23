#!/usr/bin/env node
// uso800 で uso800 を検査する: `check --all` の集計と終了コード（docs/spec/mcp-cli.md の 13 章）
//
// モデル: selfcheck/all-exitcode.uso（終了コード = 各コマンドを単独で回したときの最大値・0 になるのは全部 0 のときだけ）
// 突き合わせ: ファイルごとに、`--all --json` と、コマンドを 1 つずつ `--cmd N --json` で回した結果を比べる
//   - `summary` の個数 = 単独の結果の status の数え上げ
//   - 終了コード = 単独の終了コードの最大値（コマンド 0 個は 0）
//   - `results[i]` = 単独の結果（`stats` の時間を除いて同じ）
//   - `--all` は `--cmd`・`--next`・`--fork`・`--new`・`--anchor` と一緒だと 64（使い方の誤り）
//
// 使い方: node scripts/selfcheck-all-test.mjs target/debug/uso800

import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const bin = process.argv[2];
if (!bin) {
  console.error('使い方: node scripts/selfcheck-all-test.mjs <uso800>');
  process.exit(64);
}
const run = (argv) => {
  const r = spawnSync(bin, argv, { encoding: 'utf8', maxBuffer: 1 << 28 });
  let json = null;
  try {
    json = JSON.parse(r.stdout);
  } catch {
    /* JSON でない出力 */
  }
  return { status: r.status, json, stderr: r.stderr };
};
// キーの順序によらない比較（時間を含む `stats` は除く）
const canon = (v) =>
  Array.isArray(v)
    ? v.map(canon)
    : v && typeof v === 'object'
      ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, canon(v[k])]))
      : v;
const strip = (o) => {
  const c = JSON.parse(JSON.stringify(o));
  delete c.stats;
  return JSON.stringify(canon(c));
};

const dir = mkdtempSync(join(tmpdir(), 'uso800-all-'));
const tmp = (name, src) => {
  const p = join(dir, name);
  writeFileSync(p, src);
  return p;
};
const files = [
  'selfcheck/fixtures/all-mix.uso',
  'selfcheck/explore-target.uso',
  'examples/perm.uso',
  tmp('empty.uso', 'sig A {}\n'), // コマンドが 0 個
  tmp('badtype.uso', 'sig A { f: B }\ncheck deadlock for 2 A\n'), // 型エラー
];

const failures = [];
const expect = (c, m) => {
  if (!c) failures.push(m);
};

for (const f of files) {
  const all = run(['check', f, '--all', '--json']);
  const name = f.startsWith(dir) ? f.slice(dir.length + 1) : f;
  const sum = all.json?.summary;
  if (!sum) {
    // 型エラーなど: 診断（ok: false）で、終了コード 2
    expect(all.json && all.json.ok === false && all.status === 2, `${name}: エラーのファイルが 2 で診断を返さない（終了 ${all.status}）`);
    console.log(`${name.padEnd(34)} 診断（終了 ${all.status}）`);
    continue;
  }
  const n = sum.commands;
  expect(all.json.results.length === n, `${name}: results の数 ${all.json.results.length} ≠ commands ${n}`);
  const tally = { ok: 0, violation: 0, deadlock: 0, sat: 0, unsat: 0, unsupported: 0, limit: 0, error: 0 };
  let max = 0;
  for (let i = 0; i < n; i++) {
    const one = run(['check', f, '--cmd', String(i), '--json']);
    max = Math.max(max, one.status);
    const st = one.json.status;
    if (st === 'ok' || st === 'violation' || st === 'deadlock' || st === 'sat' || st === 'unsat') tally[st]++;
    else if (st === 'unsupported') tally.unsupported++;
    else if (st === 'timeout' || st === 'resource_limit') tally.limit++;
    else tally.error++;
    expect(strip(all.json.results[i]) === strip(one.json), `${name}: results[${i}] が単独の結果と違う`);
  }
  const got = {
    ok: sum.check.ok,
    violation: sum.check.violation,
    deadlock: sum.check.deadlock,
    sat: sum.run.sat,
    unsat: sum.run.unsat,
    unsupported: sum.unsupported,
    limit: sum.limit,
    error: sum.error,
  };
  expect(JSON.stringify(got) === JSON.stringify(tally), `${name}: 集計 ${JSON.stringify(got)} ≠ 単独の数え上げ ${JSON.stringify(tally)}`);
  expect(sum.check.total === tally.ok + tally.violation + tally.deadlock, `${name}: check.total`);
  expect(sum.run.total === tally.sat + tally.unsat, `${name}: run.total`);
  expect(all.status === max, `${name}: 終了コード ${all.status} ≠ 単独の最大 ${max}`);
  // `run --all` も同じ
  const viaRun = run(['run', f, '--all', '--json']);
  expect(viaRun.status === all.status && JSON.stringify(viaRun.json.summary) === JSON.stringify(sum), `${name}: run --all が check --all と違う`);
  console.log(`${name.padEnd(34)} コマンド ${n} 個・終了コード ${all.status}（単独の最大 ${max}）`);
}

// 1 つのコマンド向けのオプションとの組み合わせは使い方の誤り（64）
for (const extra of [['--cmd', '0'], ['--next', '2'], ['--fork', '0'], ['--new', 'init'], ['--anchor', '2']]) {
  const r = run(['check', 'selfcheck/fixtures/all-mix.uso', '--all', ...extra, '--json']);
  expect(r.status === 64, `--all ${extra.join(' ')} の終了コードが ${r.status}（64 のはず）`);
}
// モデルの要点: 反例あり・unsat が混ざったファイルは 0 にならない
expect(run(['check', 'selfcheck/fixtures/all-mix.uso', '--all', '--json']).status !== 0, 'all-mix が 0');
// コマンドが 0 個なら 0
expect(run(['check', files[3], '--all', '--json']).status === 0, 'コマンド 0 個の終了コードが 0 でない');

if (failures.length > 0) {
  console.error(`不一致 ${failures.length} 件`);
  for (const f of failures) console.error('  ' + f);
  process.exit(1);
}
console.log('OK: --all の集計と終了コードは、単独の結果と一致しました');
