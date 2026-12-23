// 差分テストで見つかった食い違いを、小さな仕様に縮める道具（デルタデバッグ）。
//
//   ALLOY_JAR=... node scripts/alloy-reduce.mjs <spec.uso> <コマンド番号> [--profile release]
//
// 食い違いが続く限り、(1) 余分な行（ほかのコマンド・invariant・述語）を消し、(2) コマンドの本体の括弧のかたまりを
// その子のかたまりに置き換える、を繰り返す。縮めた仕様を標準出力に出す。
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const [specPath, cmdArg, ...rest] = process.argv.slice(2);
const profile = rest.includes('--profile') ? rest[rest.indexOf('--profile') + 1] : 'debug';
const jar = process.env.ALLOY_JAR;
if (!specPath || cmdArg === undefined || !jar) {
  console.error('usage: ALLOY_JAR=... node scripts/alloy-reduce.mjs <spec.uso> <command index> [--profile release]');
  process.exit(2);
}
const USO = path.join(root, 'target', profile, 'uso800');
const EXPORT = path.join(root, 'target', profile, 'examples/alloy_export');
const classDir = path.join(root, 'target/alloy-diff/classes');
const work = path.join(root, 'target/alloy-diff/reduce');
fs.mkdirSync(work, { recursive: true });

const java = spawn('java', ['-Xss16m', '-cp', `${jar}${path.delimiter}${classDir}`, 'AlloyBatch'], { stdio: ['pipe', 'pipe', 'ignore'] });
let buf = '';
let waiting = null;
java.stdout.on('data', (d) => {
  buf += d;
  let k;
  while ((k = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, k);
    buf = buf.slice(k + 1);
    if (line.startsWith('{') && waiting) {
      const w = waiting;
      waiting = null;
      w(JSON.parse(line));
    }
  }
});
const alloy = (file, noOverflow) =>
  new Promise((resolve) => {
    waiting = resolve;
    java.stdin.write(`${file}\t${noOverflow ? 1 : 0}\t20\t0\t1\n`);
  });

const sh = (cmd, args) => spawnSync(cmd, args, { encoding: 'utf8', timeout: 60000 });

// 食い違うか（食い違い = true）。コマンド番号は、縮める途中で変わるので、本体の目印（`// target` を含む行）で探す
function mismatch(text, idx) {
  const f = path.join(work, 'r.uso');
  fs.writeFileSync(f, text);
  const ex = sh(EXPORT, [f, path.join(work, 'r.als')]);
  let man;
  try {
    man = JSON.parse(ex.stdout);
  } catch {
    return Promise.resolve(false);
  }
  if (man.skip) return Promise.resolve(false);
  const c = man.commands.find((c) => c.uso === idx);
  if (!c || c.alloy === null) return Promise.resolve(false);
  const r = sh(USO, [c.kind, f, '--cmd', String(idx), '--json']);
  let js;
  try {
    js = JSON.parse(r.stdout);
  } catch {
    return Promise.resolve(false);
  }
  const x = Array.isArray(js) ? js[0] : js;
  const st = x?.status;
  const u = c.kind === 'check' ? (st === 'ok' ? 'UNSAT' : st === 'violation' ? 'SAT' : null) : st === 'sat' ? 'SAT' : st === 'unsat' ? 'UNSAT' : null;
  if (!u) return Promise.resolve(false);
  return alloy(path.join(work, 'r.als'), man.overflow === 'reject').then((a) => {
    const cc = (a.commands ?? []).find((q) => q.i === c.alloy);
    if (!cc || cc.error || cc.sat === null || cc.sat === undefined) return false;
    return (cc.sat ? 'SAT' : 'UNSAT') !== u;
  });
}

// 括弧のかたまり
function groups(s) {
  const out = [];
  const st = [];
  for (let i = 0; i < s.length; i++) {
    if (s[i] === '(' || s[i] === '{') st.push(i);
    else if (s[i] === ')' || s[i] === '}') {
      const a = st.pop();
      if (a !== undefined) out.push([a, i]);
    }
  }
  return out;
}

let lines = fs.readFileSync(specPath, 'utf8').split('\n').filter((l) => l.length > 0 || true);
const isCmd = (l) => /^(check|run)\b/.test(l);
// 対象のコマンドの行番号
function cmdLines(ls) {
  return ls.map((l, i) => [l, i]).filter(([l]) => isCmd(l)).map(([, i]) => i);
}
let target = Number(cmdArg);
const tline = cmdLines(lines)[target];
lines[tline] = lines[tline] + ' // TARGET';
const text = (ls) => ls.join('\n').replace(/ \/\/ TARGET/g, '');
const idxOf = (ls) => cmdLines(ls).findIndex((i) => ls[i].includes('// TARGET'));

if (!(await mismatch(text(lines), idxOf(lines)))) {
  console.error('この仕様・コマンドでは食い違いが再現しません');
  process.exit(1);
}
let changed = true;
let rounds = 0;
while (changed && rounds++ < 40) {
  changed = false;
  // 1. 行を消す
  for (let i = lines.length - 1; i >= 0; i--) {
    const l = lines[i];
    if (l.includes('// TARGET') || l.startsWith('//') || l.startsWith('option')) continue;
    if (!(isCmd(l) || /^(invariant|pred|fun|init|action|assert)\b/.test(l))) continue;
    const t = lines.slice(0, i).concat(lines.slice(i + 1));
    if (await mismatch(text(t), idxOf(t))) {
      lines = t;
      changed = true;
    }
  }
  // 2. 対象のコマンドと invariant の式を縮める
  for (let li = 0; li < lines.length; li++) {
    if (!(lines[li].includes('// TARGET') || /^(invariant|pred)\b/.test(lines[li]))) continue;
    let progress = true;
    while (progress) {
      progress = false;
      const l = lines[li];
      const gs = groups(l).sort((a, b) => b[1] - b[0] - (a[1] - a[0]));
      outer: for (const [a, b] of gs) {
        const kids = gs.filter(([c, d]) => c > a && d < b).filter(([c, d]) => !gs.some(([e, f]) => e > a && f < b && e < c && f > d));
        // 子（直下のかたまり）に置き換える
        for (const [c, d] of kids) {
          const nl = l.slice(0, a) + l.slice(c, d + 1) + l.slice(b + 1);
          const t = lines.slice();
          t[li] = nl;
          if (await mismatch(text(t), idxOf(t))) {
            lines = t;
            progress = true;
            changed = true;
            break outer;
          }
        }
      }
    }
  }
}
console.log(text(lines));
java.stdin.end();
