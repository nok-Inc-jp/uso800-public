// 静的な反例の `violation.subterms`（イシュー #22）を、評価器と突き合わせるテスト。
//
//   node scripts/subterms-test.mjs [uso800 の道] [--count N] [--seed S]
//
// 種を固定した乱数の仕様（このファイルの連言・含意・全称の仕様と、scripts/alloy-gen.mjs の静的な仕様）で `check` を回し、
// 反例が出たものについて次を確かめる。
//   1. `subterms` の各項の値が、同じ反例の上で `uso800 eval --cmd N --expr 項` が返す値と一致する
//   2. 連言・含意などを本体にした性質（このファイルの仕様）では、`subterms` が空でなく、偽の項が 1 つ以上ある
//   3. 件数は 30 以下
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { genStruct } from './alloy-gen.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
let uso = path.join(root, 'target/debug/uso800');
let count = 40;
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

// 小さな線形合同法（種を固定）
function rng(s) {
  let x = (s * 2654435761) >>> 0 || 1;
  return () => {
    x = (Math.imul(x, 1664525) + 1013904223) >>> 0;
    return x / 4294967296;
  };
}

const ATOMS = [
  'some Root',
  'no Root',
  'lone Root',
  'no Root.next',
  'some Node.next',
  '#Node > 2',
  '#Node < 2',
  'Root in Node.next',
  'no Node & Root',
  'one Root',
];
const ALL_BODIES = ['some n.next', 'lone n.next', 'n in Root', 'no n.next', 'n.next != n', 'some n.~next'];

function genProp(rand) {
  const pick = (xs) => xs[Math.floor(rand() * xs.length)];
  const atom = () => pick(ATOMS);
  const term = () => {
    const r = rand();
    if (r < 0.15) return `(all n: Node | ${pick(ALL_BODIES)})`;
    if (r < 0.3) return `(${atom()} implies ${atom()})`;
    if (r < 0.4) return `(${atom()} or ${atom()})`;
    if (r < 0.5) return `(${atom()} and ${atom()} and ${atom()})`;
    if (r < 0.55) return `(not ${atom()})`;
    return atom();
  };
  const n = 2 + Math.floor(rand() * 3);
  const parts = Array.from({ length: n }, term);
  const r = rand();
  if (r < 0.15) return `all n: Node | ${pick(ALL_BODIES)} and ${pick(ALL_BODIES)}`;
  if (r < 0.3) return `${atom()} implies (${parts.join(' and ')})`;
  return parts.join(' and ');
}

function genSpec(s) {
  const rand = rng(s);
  const lines = ['sig Node { next: lone Node }', 'sig Root extends Node {}'];
  for (let i = 0; i < 3; i++) {
    lines.push(`assert P${i} { ${genProp(rand)} }`, `check P${i} for ${2 + Math.floor(rand() * 2)}`);
  }
  return lines.join('\n') + '\n';
}

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'subterms-test-'));
let failures = 0;
const ng = (msg) => {
  failures++;
  console.log(`NG: ${msg}`);
};
const run = (a) => spawnSync(uso, a, { encoding: 'utf8', maxBuffer: 1 << 26 });

let violations = 0;
let compared = 0;
let skipped = 0;
let withFalse = 0;

function checkSpec(file, name, ncmd, strict) {
  for (let c = 0; c < ncmd; c++) {
    const r = run(['check', file, '--cmd', String(c), '--json']);
    let j;
    try {
      j = JSON.parse(r.stdout);
    } catch {
      ng(`${name} cmd ${c}: JSON でない出力`);
      continue;
    }
    if (j.status === 'internal_error') {
      ng(`${name} cmd ${c}: internal_error`);
      continue;
    }
    const v = j.result?.violation;
    if (j.status !== 'violation' || !v || j.result?.trace) continue;
    violations++;
    const subs = v.subterms ?? [];
    if (subs.length > 30) ng(`${name} cmd ${c}: subterms が 30 件を超える（${subs.length}）`);
    if (strict && subs.length === 0) ng(`${name} cmd ${c}: subterms が空`);
    if (subs.some((s) => s.values_by_state.length !== 1)) ng(`${name} cmd ${c}: values_by_state が 1 要素でない`);
    if (strict && subs.length > 0 && !subs.some((s) => s.values_by_state[0] === false)) {
      ng(`${name} cmd ${c}: 偽の項がない`);
    } else if (subs.length > 0) {
      withFalse++;
    }
    for (const s of subs) {
      const e = run(['eval', file, '--cmd', String(c), '--expr', s.expr, '--json']);
      let ej;
      try {
        ej = JSON.parse(e.stdout);
      } catch {
        skipped++;
        continue;
      }
      if (!ej.ok || ej.value?.kind !== 'bool') {
        skipped++;
        continue;
      }
      compared++;
      if (ej.value.value !== s.values_by_state[0]) {
        ng(`${name} cmd ${c}: 「${s.expr}」 subterms=${s.values_by_state[0]} eval=${ej.value.value}`);
      }
    }
  }
}

for (let i = 0; i < count; i++) {
  const s = seed + i;
  const f = path.join(dir, `own${s}.uso`);
  fs.writeFileSync(f, genSpec(s));
  checkSpec(f, `own seed=${s}`, 3, true);
}
for (let i = 0; i < Math.max(10, Math.floor(count / 2)); i++) {
  const s = seed + i;
  const f = path.join(dir, `gen${s}.uso`);
  fs.writeFileSync(f, genStruct(s));
  // command の並び（`check` でない番号は結果が violation にならないので飛ばされる）
  const total = (fs.readFileSync(f, 'utf8').match(/^(check|run) /gm) ?? []).length;
  checkSpec(f, `gen seed=${s}`, total, false);
}

// イシューの例
{
  const f = path.join(dir, 'issue22.uso');
  fs.writeFileSync(
    f,
    'sig Node { next: lone Node }\nsig Root extends Node {}\nassert Chain { some Root and no Root.next and (all n: Node | lone n.next) and #Node > 2 }\ncheck Chain for 3\n',
  );
  const j = JSON.parse(run(['check', f, '--json']).stdout);
  const got = (j.result?.violation?.subterms ?? []).map((s) => `${s.expr}=${s.values_by_state[0]}`);
  const want = ['some Root=false', 'no Root.next=true', '(all n: Node | lone n.next)=true', '#Node > 2=false'];
  if (JSON.stringify(got) !== JSON.stringify(want)) ng(`イシュー #22 の例: ${JSON.stringify(got)}`);
}

fs.rmSync(dir, { recursive: true, force: true });
console.log(`反例 ${violations} 件、評価器と突き合わせた項 ${compared} 件（評価できず飛ばした項 ${skipped} 件）、偽の項がある反例 ${withFalse} 件`);
if (violations < 10 || compared < 30) ng(`突き合わせの件数が少なすぎる（反例 ${violations}、項 ${compared}）`);
if (failures) {
  console.log(`${failures} 件失敗`);
  process.exit(1);
}
console.log('OK');
