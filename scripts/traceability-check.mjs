// docs/traceability.html のデータ（F: Alloy の機能、X: 追加機能）を確かめる。
//
//   node scripts/traceability-check.mjs
//
// 確かめること:
// 1. 各行の形（F は 10 項目、X は 8 項目）と、実装の状況の値（done・partial・todo・later・no）
// 2. 根拠に挙げたテストのファイルが実在する（`/` を含まない名前は alloy_trace/ の題材）
// 3. alloy_trace/*.uso の `// alloy: ID` が、ページの F か X の項目に対応している
// 4. ID が重複していない
// 最後に網羅率（done の数）を出す。
import { readFileSync, existsSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const html = readFileSync(join(root, 'docs/traceability.html'), 'utf8');

function extract(name) {
  const m = html.match(new RegExp(`const ${name}\\s*=\\s*(\\[[\\s\\S]*?\\]);\\s*\\n`));
  if (!m) throw new Error(`const ${name} が見つかりません`);
  // データは JSON に近い配列リテラル。自分のリポジトリのファイルなので、そのまま評価する
  return Function(`"use strict"; return (${m[1]});`)();
}

const F = extract('F');
const X = extract('X');
const TESTDIR = (html.match(/const TESTDIR\s*=\s*"([^"]+)"/) || [])[1];
const STATUS = new Set(['done', 'partial', 'todo', 'later', 'no']);

let failures = 0;
const ng = (msg) => {
  failures++;
  console.log(`NG: ${msg}`);
};

if (!TESTDIR) ng('TESTDIR が見つかりません');

// 根拠の書き方: `/` を含まない名前は alloy_trace/ の題材。`/` を含むものはリポジトリの根からの道か、
// crates/uso800-core/tests/ からの道（`typeck_errors/*.uso` のような * も使える）
function evidenceExists(t) {
  const cands = t.includes('/') ? [t, 'crates/uso800-core/tests/' + t] : [TESTDIR + t];
  return cands.some((c) => {
    if (!c.includes('*')) return existsSync(join(root, c));
    const d = join(root, dirname(c));
    const re = new RegExp('^' + c.split('/').pop().replace(/[.]/g, '\\.').replace(/\*/g, '.*') + '$');
    return existsSync(d) && readdirSync(d).some((f) => re.test(f));
  });
}

const ids = new Set();
function checkRows(rows, kind, width, statusIdx, testsIdx) {
  for (const r of rows) {
    const id = r[0];
    if (!Array.isArray(r) || r.length !== width) {
      ng(`${kind} ${id}: 項目の数が ${width} ではありません（${Array.isArray(r) ? r.length : typeof r}）`);
      continue;
    }
    if (ids.has(id)) ng(`${kind} ${id}: ID が重複しています`);
    ids.add(id);
    if (!STATUS.has(r[statusIdx])) ng(`${kind} ${id}: 実装の状況「${r[statusIdx]}」が不正です`);
    const tests = r[testsIdx];
    if (!Array.isArray(tests)) {
      ng(`${kind} ${id}: テストの欄が配列ではありません`);
      continue;
    }
    for (const t of tests) {
      if (!evidenceExists(t)) ng(`${kind} ${id}: 根拠のファイル ${t} がありません`);
    }
    if (r[statusIdx] === 'done' && tests.length === 0) ng(`${kind} ${id}: done なのに根拠のテストがありません`);
  }
}

checkRows(F, 'F', 10, 7, 9);
checkRows(X, 'X', 8, 5, 7);

// alloy_trace/*.uso の `// alloy: ID` が F か X の項目に対応しているか
const fIds = new Set([...F, ...X].map((r) => r[0]));
const dir = join(root, TESTDIR || '');
if (TESTDIR && existsSync(dir)) {
  for (const f of readdirSync(dir).filter((f) => f.endsWith('.uso'))) {
    const src = readFileSync(join(dir, f), 'utf8');
    const m = src.match(/^\/\/ alloy: ([A-Z][0-9]+)/m);
    if (!m) continue;
    if (!fIds.has(m[1])) ng(`${TESTDIR}${f}: // alloy: ${m[1]} がページの項目にありません`);
  }
}

const count = (rows, idx) => rows.reduce((c, r) => ((c[r[idx]] = (c[r[idx]] || 0) + 1), c), {});
const cf = count(F, 7);
const done = cf.done || 0;
console.log(`Alloy の機能 ${F.length} 項目: ${JSON.stringify(cf)}（動く ${done} 項目・${Math.round((done / F.length) * 100)}%）`);
console.log(`追加機能 ${X.length} 項目: ${JSON.stringify(count(X, 5))}`);

if (failures) {
  console.log(`\n${failures} 件失敗`);
  process.exit(1);
}
console.log('\nすべて通りました');
