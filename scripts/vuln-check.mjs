#!/usr/bin/env node
// ロックファイルに入っている依存に、公表された脆弱性がないかを OSV（https://osv.dev）で調べる
// （docs/decisions.md の score-002・score-003）。
//   node scripts/vuln-check.mjs                    # git で管理しているロックファイルをすべて調べる
//   node scripts/vuln-check.mjs <ロックファイル>…  # 渡したものだけを調べる
// - OpenSSF Scorecard の Vulnerabilities と同じデータを使う。1 件でもあれば、その項目の点が下がる
// - 送るのは、公開の置き場（crates.io・npm）から取る依存の名前と版だけ。自分の crate（Cargo.lock に source がないもの）は送らない
// - 読めるのは Cargo.lock と package-lock.json。ほかの種類のロックファイルが増えたら、見落とさないように失敗にする
// 終了コード: 0 = 0 件、1 = 脆弱性がある、2 = 調べられなかった（ネットワーク・読めないロックファイル）
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const API = 'https://api.osv.dev/v1/querybatch';
const BATCH = 1000; // OSV の 1 回の上限
const UNSUPPORTED = /(^|\/)(npm-shrinkwrap\.json|yarn\.lock|pnpm-lock\.yaml|bun\.lockb?|requirements[^/]*\.txt|poetry\.lock|uv\.lock|pdm\.lock|Pipfile\.lock|go\.mod|pom\.xml|Gemfile\.lock|composer\.lock|gradle\.lockfile|pubspec\.lock)$/;

const stop = (msg) => {
  console.error(`脆弱性の点検: 調べられませんでした: ${msg}`);
  process.exit(2);
};

function readCargoLock(text) {
  return text.split(/^\[\[package\]\]$/m).slice(1).flatMap((block) => {
    const get = (key) => block.match(new RegExp(`^${key} = "(.*)"$`, 'm'))?.[1];
    return get('source')?.startsWith('registry+') ? [{ ecosystem: 'crates.io', name: get('name'), version: get('version') }] : [];
  });
}

function readPackageLock(text) {
  const { packages } = JSON.parse(text);
  if (!packages) throw new Error('packages がない（lockfileVersion 1 は読めない）');
  return Object.entries(packages).flatMap(([key, p]) =>
    key.includes('node_modules/') && !p.link && p.version
      ? [{ ecosystem: 'npm', name: p.name ?? key.split('node_modules/').pop(), version: p.version }]
      : []);
}

// deps と同じ順に、脆弱性の番号の配列を返す
function queryOsv(deps) {
  const found = deps.map(() => []);
  let todo = deps.map((d, i) => ({ i, query: { package: { ecosystem: d.ecosystem, name: d.name }, version: d.version } }));
  while (todo.length) {
    const batch = todo.splice(0, BATCH);
    const out = execFileSync('curl', ['-fsS', '--retry', '3', '--max-time', '60', '--data-binary', '@-', API], {
      input: JSON.stringify({ queries: batch.map((b) => b.query) }), encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['pipe', 'pipe', 'inherit'],
    });
    const { results } = JSON.parse(out);
    if (results?.length !== batch.length) throw new Error('OSV の答えの数が、聞いた数と合わない');
    results.forEach((r, k) => {
      const { i, query } = batch[k];
      found[i].push(...(r.vulns ?? []).map((v) => v.id));
      if (r.next_page_token) todo.push({ i, query: { ...query, page_token: r.next_page_token } });
    });
  }
  return found;
}

let files = process.argv.slice(2);
if (files.some((f) => f.startsWith('-'))) {
  console.error('使い方: node scripts/vuln-check.mjs [<ロックファイル>…]');
  process.exit(64);
}
if (!files.length) {
  const tracked = execFileSync('git', ['ls-files', '-z'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 }).split('\0');
  const unknown = tracked.filter((f) => UNSUPPORTED.test(f));
  if (unknown.length) stop(`この種類のロックファイルは読めません（読めるようにしてから足す）: ${unknown.join('、')}`);
  files = tracked.filter((f) => /(^|\/)(Cargo\.lock|package-lock\.json)$/.test(f)).map((f) => path.join(root, f));
}
if (!files.length) stop('ロックファイルが見つからない');

const deps = [];
for (const file of files) {
  try {
    const text = fs.readFileSync(file, 'utf8');
    const list = path.basename(file) === 'Cargo.lock' ? readCargoLock(text) : readPackageLock(text);
    for (const d of list) deps.push({ ...d, file: path.relative(root, path.resolve(file)) });
  } catch (e) {
    stop(`${file}: ${e.message}`);
  }
}

let found;
try {
  found = queryOsv(deps);
} catch (e) {
  stop(`OSV（${API}）: ${e.message.split('\n')[0]}`);
}

const bad = deps.flatMap((d, i) => (found[i].length ? [{ ...d, ids: found[i] }] : []));
if (bad.length) {
  for (const b of bad) {
    console.error(`  ${b.file}: ${b.name} ${b.version}（${b.ids.length} 件）`);
    for (const id of b.ids) console.error(`    https://osv.dev/${id}`);
  }
  const ids = new Set(bad.flatMap((b) => b.ids));
  console.error(`脆弱性の点検: ${bad.length} 個の依存に、公表された脆弱性が ${ids.size} 件（直った版に上げるか、差し替える）`);
  process.exit(1);
}
console.log(`脆弱性の点検: ロックファイル ${files.length} 個・依存 ${deps.length} 個、公表された脆弱性 0 件`);
