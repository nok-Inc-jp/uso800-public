// 重い総点検（scripts/campaign.mjs）の範囲の検査（Round 118）。`--list` で固定の仕様の一覧だけを出させ、
// 重い題材（`-slow.uso`・`slow-seeds.txt`・`against/timeout.uso`・`hard_*.uso`）が既定で外れ、`--include-slow` で戻ることを確かめる。
// 使い方: node scripts/campaign-scope-test.mjs
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const list = (...extra) => {
  const r = spawnSync('node', ['scripts/campaign.mjs', '--list', '--corpus', 'fixed', ...extra], { cwd: root, encoding: 'utf8' });
  if (r.status !== 0) throw new Error(`campaign --list が失敗 (${r.status}): ${r.stderr}`);
  return r.stdout.split('\n').filter(Boolean);
};
let bad = 0;
const check = (ok, msg) => { if (!ok) { bad++; console.error(`失敗: ${msg}`); } };

const def = list();
const inc = list('--include-slow');
const slow = fs.readFileSync(path.join(root, 'crates/uso800-fuzz/slow-seeds.txt'), 'utf8')
  .split('\n').map((l) => l.replace(/#.*/, '').trim()).filter(Boolean);
check(slow.length > 0, 'slow-seeds.txt が空');
check(def.length > 0, '既定の一覧が空');
for (const s of slow) {
  check(!def.includes(s), `既定の一覧に重い題材 ${s} が入っている`);
  check(inc.includes(s), `--include-slow の一覧に ${s} がない`);
}
check(def.every((p) => !p.endsWith('-slow.uso')), '既定の一覧に -slow.uso が入っている');
check(def.every((p) => !p.endsWith('against/timeout.uso')), '既定の一覧に against/timeout.uso が入っている');
check(inc.some((p) => p.endsWith('-slow.uso')), '--include-slow の一覧に -slow.uso がない');
check(inc.some((p) => p.endsWith('against/timeout.uso')), '--include-slow の一覧に against/timeout.uso がない');
check(def.every((p) => !/(^|\/)hard_[^/]*\.uso$/.test(p)) && inc.every((p) => !/(^|\/)hard_[^/]*\.uso$/.test(p)), 'hard_*.uso は --include-slow でも外れたまま（上限なしで解くと決着しないのが正しい題材）');
check(inc.length > def.length, '--include-slow のほうが多くない');
check(inc.filter((p) => !def.includes(p)).length === inc.length - def.length, '既定は --include-slow の部分集合');
// B68: Lean の出力のエラー判定は、単語の `error` でなく診断の行（`:行:列: error`）で見る（仕様のパスに `errors` があると誤検出した）
const src = fs.readFileSync(path.join(root, 'scripts/campaign.mjs'), 'utf8');
check(!/\/error\/\.test/.test(src), 'campaign.mjs が単語の /error/ で Lean の出力を調べている（B68）');
const m = /const LEAN_ERROR = (\/.*\/);/.exec(src);
check(!!m, 'LEAN_ERROR が見つからない');
if (m) {
  const re = eval(m[1]); // 自分のリポジトリのソースの正規表現リテラル
  check(!re.test('/x/examples_real_repo_report_spec_errors.lean:217:8: warning: declaration uses `sorry`'), 'パスの errors を誤検出する');
  check(re.test('/x/a.lean:12:3: error: unknown identifier'), '本物のエラー行を見逃す');
}
if (bad) process.exit(1);
console.log(`campaign-scope: ok（既定 ${def.length} 件・--include-slow ${inc.length} 件）`);
