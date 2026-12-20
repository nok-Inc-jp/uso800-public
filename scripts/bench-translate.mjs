// 翻訳（量化子の展開・行列の演算・回路の生成）の速さを測る。release の example `bench_translate` を回して、
// 題材ごと・コマンドごとの translate_us（翻訳）・solve_us（CNF 変換 + 求解 + 復元 + 自己検査）・変数と節の数を表にする。
//
//   node scripts/bench-translate.mjs [options]
//
// options:
//   --out FILE        結果の JSON を書く（既定 target/bench/translate.json）
//   --compare FILE    前に取った JSON と比べる（同じ題材・コマンドの translate_us の比と、変数・節の数・状態の一致）
//   --bin PATH        測る example の実行ファイル（既定は target/release/examples/bench_translate をビルドして使う）
//   --reps N          1 コマンドあたりの繰り返し（中央値を取る。既定 5）
//   --runs N          全体を何周するか（周ごとの中央値の中央値。既定 1）
//   --top N           表に出す行数（翻訳の時間が長い順。既定 25）
//   --no-corpus       tests/ と examples/ の既存の題材を測らない
//   --no-scaled       スコープを大きくした題材（下の SCALED）を測らない
//   --solve           スコープを大きくした題材でも求解までする（既定は翻訳だけ。大きいと求解が終わらない）
//   --markdown        表を Markdown で出す（docs に貼る用）
//   --by-solve        求解の時間が長い順の表にする。--compare と使うと、求解の時間・節の数・伝播の数（探索の量。
//                     時間と違って他の負荷で揺れない）の前後を並べる。回路（ノード）と status が前後で同じかを確かめる
//                     （CNF を変える最適化では、変数・節の数は変わってよい）
//
// 時間は他の負荷で揺れる。同じ条件で `--reps 5 --runs 3` などにして中央値を使う。変数・節・ノードの数は揺れない。
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const opt = {
  out: path.join(root, 'target/bench/translate.json'),
  compare: null,
  bin: null,
  reps: 5,
  runs: 1,
  top: 25,
  corpus: true,
  scaled: true,
  solve: false,
  markdown: false,
  bySolve: false,
};
for (let i = 0; i < args.length; i++) {
  const a = args[i];
  const val = () => args[++i];
  if (a === '--out') opt.out = val();
  else if (a === '--compare') opt.compare = val();
  else if (a === '--bin') opt.bin = val();
  else if (a === '--reps') opt.reps = Number(val());
  else if (a === '--runs') opt.runs = Number(val());
  else if (a === '--top') opt.top = Number(val());
  else if (a === '--no-corpus') opt.corpus = false;
  else if (a === '--no-scaled') opt.scaled = false;
  else if (a === '--solve') opt.solve = true;
  else if (a === '--markdown') opt.markdown = true;
  else if (a === '--by-solve') opt.bySolve = true;
  else {
    console.error(`知らないオプション: ${a}`);
    process.exit(2);
  }
}

// スコープを大きくした題材。base の仕様の文字列を置き換えて作る（target/bench/specs/ に書く）。
// 置き換えの結果が元と同じなら（パターンが当たらなければ）エラーにする。
const SCALED = [];
for (const n of [4, 6, 8, 10, 12, 20]) {
  SCALED.push({
    name: `perm_s${n}`,
    base: 'examples/perm.uso',
    subst: [
      [/check StaffCannotReadSecret for 4, 3 bits/, `check StaffCannotReadSecret for ${n}, 3 bits`],
      [/\} for 3\n/, `} for ${n}\n`],
    ],
    // test expect は測らない（コマンドだけ）
    strip: /test expect \{[\s\S]*$/,
  });
}
for (const n of [8, 12, 16, 24]) {
  SCALED.push({
    name: `family_s${n}`,
    base: 'crates/uso800-core/tests/alloy_classics/family.uso',
    subst: [[/for 6 Person/g, `for ${n} Person`]],
  });
}
for (const [name, base, subst] of [
  ['address_book_s6', 'crates/uso800-core/tests/alloy_classics/address_book.uso', [[/for 4\b/g, 'for 6'], [/for 3\b/g, 'for 5']]],
  ['filesystem_s8', 'crates/uso800-core/tests/alloy_classics/filesystem.uso', null],
  ['closure_chain_s8', 'crates/uso800-core/tests/alloy_classics/closure_chain.uso', null],
  ['acyclic_total_s8', 'crates/uso800-core/tests/alloy_classics/acyclic_total.uso', null],
  ['order_s5', 'examples/order.uso', [[/3 Order, 2 Item, 10 steps/, '5 Order, 3 Item, 14 steps']]],
]) {
  if (subst) SCALED.push({ name, base, subst });
}

function sh(cmd, argv, o = {}) {
  const r = spawnSync(cmd, argv, { encoding: 'utf8', maxBuffer: 1 << 28, ...o });
  if (r.status !== 0) {
    console.error(r.stdout, r.stderr);
    process.exit(2);
  }
  return r.stdout;
}

let bin = opt.bin;
if (!bin) {
  sh('cargo', ['build', '--release', '-q', '-p', 'uso800-core', '--example', 'bench_translate'], {
    cwd: root,
    env: { ...process.env, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? '2' },
  });
  bin = path.join(root, 'target/release/examples/bench_translate');
}

// ---- 題材 ----
const corpus = [];
if (opt.corpus) {
  const dirs = ['specs', 'alloy_classics', 'example_specs', 'int_specs', 'string_specs', 'temporal_specs'];
  for (const d of dirs) {
    const dir = path.join(root, 'crates/uso800-core/tests', d);
    for (const f of fs.readdirSync(dir).sort()) if (f.endsWith('.uso')) corpus.push(path.join(dir, f));
  }
  for (const f of fs.readdirSync(path.join(root, 'examples')).sort())
    if (f.endsWith('.uso')) corpus.push(path.join(root, 'examples', f));
}
const scaled = [];
if (opt.scaled) {
  const dir = path.join(root, 'target/bench/specs');
  fs.mkdirSync(dir, { recursive: true });
  for (const s of SCALED) {
    let src = fs.readFileSync(path.join(root, s.base), 'utf8');
    if (s.strip) src = src.replace(s.strip, '');
    let out = src;
    for (const [re, rep] of s.subst) {
      const next = out.replace(re, rep);
      if (next === out && !out.includes(String(rep))) {
        console.error(`${s.name}: 置き換えが当たりません: ${re}`);
        process.exit(2);
      }
      out = next;
    }
    const p = path.join(dir, `${s.name}.uso`);
    fs.writeFileSync(p, out);
    scaled.push(p);
  }
}

function runAll(files, extra) {
  const rows = [];
  for (const f of files) {
    const r = spawnSync(bin, ['--reps', String(opt.reps), ...extra, f], { encoding: 'utf8', maxBuffer: 1 << 28 });
    if (r.status !== 0) {
      console.error(`${f}: 失敗\n${r.stderr}`);
      process.exit(2);
    }
    for (const l of r.stdout.split('\n')) if (l.trim()) rows.push(JSON.parse(l));
  }
  return rows;
}
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

const all = [];
for (let run = 0; run < opt.runs; run++) {
  const rows = [...runAll(corpus, []), ...runAll(scaled, opt.solve ? [] : ['--translate-only'])];
  all.push(rows);
}
const rows = all[0].map((r, i) => ({
  ...r,
  file: path.relative(root, r.file),
  translate_us: median(all.map((x) => x[i].translate_us)),
  solve_us: median(all.map((x) => x[i].solve_us)),
}));
fs.mkdirSync(path.dirname(opt.out), { recursive: true });
fs.writeFileSync(opt.out, JSON.stringify(rows, null, 1));

// ---- 表 ----
const key = (r) => `${r.file}#${r.cmd}`;
const prev = opt.compare ? new Map(JSON.parse(fs.readFileSync(opt.compare, 'utf8')).map((r) => [key(r), r])) : null;
const ms = (us) => (us / 1000).toFixed(us < 10000 ? 2 : 1);
const sum = (xs, f) => xs.reduce((a, r) => a + f(r), 0);

const header = opt.bySolve
  ? prev
    ? ['題材', 'cmd', '前 求解ms', '後 求解ms', '倍率', '前 節', '後 節', '前 伝播', '後 伝播', '一致']
    : ['題材', 'cmd', '求解ms', '変数', '節', '伝播', 'ノード', 'status']
  : prev
  ? ['題材', 'cmd', '前 翻訳ms', '後 翻訳ms', '倍率', '変数', '節', 'ノード', '一致']
  : ['題材', 'cmd', '翻訳ms', '求解ms', '変数', '節', 'ノード', '入力'];
const lines = [];
const sorted = [...rows]
  .sort((a, b) => (opt.bySolve ? b.solve_us - a.solve_us : b.translate_us - a.translate_us))
  .slice(0, opt.top);
let mismatch = 0;
for (const r of rows) {
  const p = prev?.get(key(r));
  if (p && (opt.bySolve ? false : p.vars !== r.vars || p.clauses !== r.clauses) || (p && (p.nodes !== r.nodes || p.status !== r.status))) mismatch++;
}
for (const r of sorted) {
  const p = prev?.get(key(r));
  const short = r.file.replace(/^crates\/uso800-core\/tests\//, '');
  if (opt.bySolve) {
    if (prev) {
      const same = p && p.nodes === r.nodes && p.status === r.status;
      lines.push([short, r.cmd, p ? ms(p.solve_us) : '-', ms(r.solve_us), p ? (p.solve_us / Math.max(1, r.solve_us)).toFixed(2) + 'x' : '-', p ? p.clauses : '-', r.clauses, p?.props ?? '-', r.props ?? '-', p ? (same ? 'o' : 'x') : '-']);
    } else {
      lines.push([short, r.cmd, ms(r.solve_us), r.vars, r.clauses, r.props ?? '-', r.nodes, r.status]);
    }
  } else if (prev) {
    const same = p && p.vars === r.vars && p.clauses === r.clauses && p.nodes === r.nodes && p.status === r.status;
    lines.push([
      r.file.replace(/^crates\/uso800-core\/tests\//, ''),
      r.cmd,
      p ? ms(p.translate_us) : '-',
      ms(r.translate_us),
      p ? (p.translate_us / Math.max(1, r.translate_us)).toFixed(1) + 'x' : '-',
      r.vars,
      r.clauses,
      r.nodes,
      p ? (same ? 'o' : 'x') : '-',
    ]);
  } else {
    lines.push([
      r.file.replace(/^crates\/uso800-core\/tests\//, ''),
      r.cmd,
      ms(r.translate_us),
      ms(r.solve_us),
      r.vars,
      r.clauses,
      r.nodes,
      r.inputs,
    ]);
  }
}
const fmt = (cells) =>
  opt.markdown ? `| ${cells.join(' | ')} |` : cells.map((c, i) => (i < 2 ? String(c).padEnd(i ? 4 : 40) : String(c).padStart(11))).join(' ');
console.log(fmt(header));
if (opt.markdown) console.log(`|${header.map(() => '---').join('|')}|`);
for (const l of lines) console.log(fmt(l));
console.log('');
console.log(`コマンド ${rows.length} 個、翻訳の合計 ${ms(sum(rows, (r) => r.translate_us))} ms、求解の合計 ${ms(sum(rows, (r) => r.solve_us))} ms`);
if (prev) {
  const both = rows.filter((r) => prev.has(key(r)));
  console.log(
    `前との比較: 共通 ${both.length} 個、翻訳の合計 ${ms(sum(both, (r) => prev.get(key(r)).translate_us))} ms -> ${ms(sum(both, (r) => r.translate_us))} ms、` +
      `求解の合計 ${ms(sum(both, (r) => prev.get(key(r)).solve_us))} ms -> ${ms(sum(both, (r) => r.solve_us))} ms、` +
      `節の合計 ${sum(both, (r) => prev.get(key(r)).clauses)} -> ${sum(both, (r) => r.clauses)}、` +
      `伝播の合計 ${sum(both, (r) => prev.get(key(r)).props ?? 0)} -> ${sum(both, (r) => r.props ?? 0)}、` +
      `${opt.bySolve ? '回路・status' : '回路・CNF'} の食い違い ${mismatch} 個`,
  );
  if (mismatch) process.exitCode = 1;
}
