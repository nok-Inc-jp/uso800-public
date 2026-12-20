#!/usr/bin/env node
// uso800 で uso800 を検査する: モデルに基づくテスト（探索の操作 fork K・new init・new config・new trace）
//
// モデル: selfcheck/explore.uso・selfcheck/explore-lasso.uso（条件・個数・「漏れも重なりもない」）
// 対象の仕様: selfcheck/explore-target.uso（長さ 3 の解が 12 個）
//
// `uso800 run … --next 50` で全解（12 個）を取り、モデルの条件から「返るべき解の集合」を作る。
// `uso800 run … --fork K|--new … --next 50` の結果が、その集合と一致する（漏れも重なりもない）ことと、
// 返した解がアンカーと違うことを確かめる。new init は返す解どうしの初期状態も違う。new config は構造がないので 0 個。
//
// 使い方: node scripts/selfcheck-explore-test.mjs target/debug/uso800

import { spawnSync } from 'node:child_process';

const bin = process.argv[2];
if (!bin) {
  console.error('使い方: node scripts/selfcheck-explore-test.mjs <uso800>');
  process.exit(64);
}
const SPEC = 'selfcheck/explore-target.uso';

function run(argv) {
  const r = spawnSync(bin, argv, { encoding: 'utf8', maxBuffer: 1 << 28 });
  const d = JSON.parse(r.stdout);
  return { status: r.status, results: Array.isArray(d) ? d : [d] };
}

// 解 → [v0, v1, v2, 戻り先]
function shape(res) {
  const t = res.result.trace;
  const vals = [];
  let cur = null;
  for (const s of t.states) {
    if (s.i === 0) {
      cur = s.relations.find((r) => r.name === 'v').tuples.map((x) => x[x.length - 1]);
    } else {
      for (const c of s.changes ?? []) {
        if (c.relation !== 'v') continue;
        cur = cur.filter((x) => !c.removed.some((y) => y[y.length - 1] === x));
        cur = cur.concat(c.added.map((y) => y[y.length - 1]));
      }
    }
    if (cur.length !== 1) throw new Error(`S.v は one のはず: ${JSON.stringify(cur)}`);
    vals.push(cur[0]);
  }
  return JSON.stringify([...vals, t.loop_to]);
}

const failures = [];
const expect = (cond, msg) => {
  if (!cond) failures.push(msg);
};

const all = run(['run', SPEC, '--next', '50', '--json']).results.filter((r) => r.result?.trace).map(shape);
expect(all.length === 12, `全解が 12 個のはず（${all.length} 個）`);
expect(new Set(all).size === 12, '全解に重なりがある');
const anchor = JSON.parse(all[0]);

// モデルの条件（explore-lasso.uso）。解 = [v0, v1, v2, lp]
const same = (a, b, n) => a.slice(0, n).every((x, i) => x === b[i]);
const differs = (a, b) => JSON.stringify(a) !== JSON.stringify(b);
const model = {
  'fork 0': (s) => same(anchor, s, 1) && differs(anchor, s), // 状態 0 まで同じ
  'fork 1': (s) => same(anchor, s, 2) && differs(anchor, s),
  'fork 2': (s) => same(anchor, s, 3) && differs(anchor, s), // 状態 2 まで同じ = 戻り先だけが違う
  'new trace': (s) => same(anchor, s, 1) && differs(anchor, s), // = fork 0
  'new init': (s) => s[0] !== anchor[0], // 状態 0 が違う（返す解どうしの状態 0 も違う）
  'new config': () => false, // 構造がない
};
const cli = {
  'fork 0': ['--fork', '0'],
  'fork 1': ['--fork', '1'],
  'fork 2': ['--fork', '2'],
  'new trace': ['--new', 'trace'],
  'new init': ['--new', 'init'],
  'new config': ['--new', 'config'],
};

for (const [name, argv] of Object.entries(cli)) {
  const r = run(['run', SPEC, ...argv, '--next', '50', '--json']);
  const found = r.results.filter((x) => x.result?.trace).map(shape);
  const last = r.results[r.results.length - 1].explore;
  expect(last.exhausted === true, `${name}: 尽きたと報告するはず（${JSON.stringify(last)}）`);
  expect(new Set(found).size === found.length, `${name}: 同じ解を 2 回返した`);
  expect(!found.includes(JSON.stringify(anchor)), `${name}: アンカー自身を返した`);
  for (const f of found) expect(all.includes(f), `${name}: 全解にない解 ${f}`);
  const want = all.map((s) => JSON.parse(s)).filter(model[name]);
  if (name === 'new init') {
    // 初期状態が、アンカーとも返した解どうしとも違う: 状態 0 の別の値 1 通りにつき 1 個
    const inits = found.map((f) => JSON.parse(f)[0]);
    expect(new Set(inits).size === inits.length, 'new init: 返した解の初期状態が重なった');
    expect(inits.every((v) => v !== anchor[0]), 'new init: アンカーと同じ初期状態');
    const distinct = new Set(want.map((s) => s[0])).size;
    expect(found.length === distinct, `new init: ${found.length} 個（モデルは ${distinct} 個）`);
  } else {
    const wantSet = new Set(want.map((s) => JSON.stringify(s)));
    expect(found.length === wantSet.size, `${name}: ${found.length} 個（モデルは ${wantSet.size} 個）`);
    for (const f of found) expect(wantSet.has(f), `${name}: 条件を満たさない解 ${f}`);
  }
  console.log(`${name.padEnd(10)} 実装 ${String(found.length).padStart(2)} 個`);
}

// 長さの外: fork の K が範囲外なら診断（E0013 ではなく BAD_FORK）。終了コード 64
const bad = spawnSync(bin, ['run', SPEC, '--fork', '3', '--json'], { encoding: 'utf8' });
expect(bad.status === 64, `fork 3（状態は 3 個）の終了コードが ${bad.status}（64 のはず）`);

if (failures.length > 0) {
  console.error(`不一致 ${failures.length} 件`);
  for (const f of failures) console.error('  ' + f);
  process.exit(1);
}
console.log('OK: 探索の操作は、モデルの条件と個数に一致しました');
