// 前後の差分テスト: 翻訳の最適化の前の uso800 と後の uso800 で、全題材のすべてのコマンドの答えが一致することを確かめる。
//
//   node scripts/translate-diff.mjs --base PATH/to/old/uso800 [--new target/release/uso800] [options]
//
// 比べるもの（題材 = tests/ 以下の全 .uso と examples/*.uso、それぞれ対称性の除去が既定のものと
// `option symmetry = off` を足したものの 2 通り）:
//   - `check` / `run`（全コマンド）の結果 JSON 全体（時間の欄 translate_ms・solve_ms を除く）。
//     status・bounds・反例/例のインスタンス・トレースの長さ・unsat core・変数と節の数がすべて一致する。
//   - `test`（test expect と example）の結果 JSON 全体。
//   - `--next N`: コマンドごとに最大 N 個の互いに異なる解を数え（`// count: i=K` のあるコマンドは K+2 個まで）、
//     解の数・「これ以上ない」の印・各解の JSON が一致する。
//   - `trace`（examples/conformance/ の実装のログ）。
// 最適化は回路を変えない方針（同じゲート番号 → 同じ CNF → 同じ解）なので、JSON は完全に一致するはず。
// 一致しないときは、どの題材のどのコマンドかを出して終了コード 1 で終わる。
//
// options:
//   --base PATH     最適化の前の uso800（必須。`git worktree` や `git archive` で別の場所にビルドしたもの）
//   --new PATH      最適化の後の uso800（既定 target/release/uso800）
//   --next N        `--next` で数える解の数の上限（既定 6）
//   --jobs N        並列数（既定 2）
//   --timeout SEC   1 回の実行の時間切れ（既定 120。どちらかが時間切れなら「飛ばした」に数える）
//   --filter STR    題材のパスに STR を含むものだけ
//   --extra DIR     題材を足す（DIR 以下の .uso。スコープを大きくした版など）
//   --semantic      答えの意味だけを比べる（CNF の作り方を変える最適化用。下の「意味だけ」を参照）
//
// `--semantic`（Round 15: 極性つきの CNF・core の求め方など、**CNF が変わる**最適化の前後を比べる）:
//   CNF が変われば、ソルバーが見つける解・変数と節の数・unsat core の中身は変わってよい。そこで次だけを比べる。
//   - 終了コード、コマンド、status、bounds、診断
//   - トレースの長さ（`result.trace.states` の数。最短の長さ）
//   - `--next` の解の数（count の題材は対称性の除去を切って数える）と、各解の status
//   - core があるかどうかと `minimal`（core の中身が本当に矛盾していることは tests/core_audit.rs で確かめる）
//   - `test` の各項目の name・expect・outcome・status・bounds
//   解の中身（インスタンス・トレースの値）は比べない（反例は評価器で検算済み）。
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const opt = {
  base: null,
  neu: path.join(root, 'target/release/uso800'),
  next: 6,
  jobs: 2,
  timeout: 120,
  filter: '',
  extra: [],
  semantic: false,
};
for (let i = 0; i < args.length; i++) {
  const a = args[i];
  const val = () => args[++i];
  if (a === '--base') opt.base = val();
  else if (a === '--new') opt.neu = val();
  else if (a === '--next') opt.next = Number(val());
  else if (a === '--jobs') opt.jobs = Number(val());
  else if (a === '--timeout') opt.timeout = Number(val());
  else if (a === '--filter') opt.filter = val();
  else if (a === '--extra') opt.extra.push(val());
  else if (a === '--semantic') opt.semantic = true;
  else {
    console.error(`知らないオプション: ${a}`);
    process.exit(2);
  }
}
if (!opt.base) {
  console.error('--base が必要です');
  process.exit(2);
}

function walk(dir, out) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith('.uso')) out.push(p);
  }
  return out;
}
let specs = [
  ...walk(path.join(root, 'crates/uso800-core/tests'), []),
  ...fs.readdirSync(path.join(root, 'examples')).filter((f) => f.endsWith('.uso')).map((f) => path.join(root, 'examples', f)),
  ...opt.extra.flatMap((d) => walk(d, [])),
].filter((p) => p.includes(opt.filter));
// typeck_errors などの「エラーになるはずの」仕様は parse の段階で落ちる。両方が同じエラーなら一致として数える。

const work = fs.mkdtempSync(path.join(os.tmpdir(), 'uso800-tdiff-'));

function run(bin, argv) {
  return new Promise((resolve) => {
    const p = spawn(bin, argv, { stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    let err = '';
    let killed = false;
    const t = setTimeout(() => {
      killed = true;
      p.kill('SIGKILL');
    }, opt.timeout * 1000);
    p.stdout.on('data', (d) => (out += d));
    p.stderr.on('data', (d) => (err += d));
    p.on('close', (code) => {
      clearTimeout(t);
      resolve({ code, out, err, timeout: killed });
    });
  });
}

// 時間の欄を落として、JSON を正規化した文字列にする。
function norm(text) {
  try {
    // `--semantic` のときは、変数と節の数（CNF の作り方で変わる）も落とす
    const drop = opt.semantic ? ['translate_ms', 'solve_ms', 'vars', 'clauses'] : ['translate_ms', 'solve_ms'];
    return JSON.stringify(JSON.parse(text), (k, v) => (drop.includes(k) ? undefined : v));
  } catch {
    return text.replace(/\d+ ?ms/g, '');
  }
}

// 意味だけの比較用の正規化（`--semantic`）。解の中身・変数と節の数・core の中身は落とす。
function semEntry(e) {
  if (e === null || typeof e !== 'object') return e;
  if (Array.isArray(e.tests)) {
    return {
      tests: e.tests.map((t) => ({ name: t.name, expect: t.expect, outcome: t.outcome, status: t.status, bounds: t.bounds })),
    };
  }
  const r = e.result ?? {};
  return {
    command: e.command,
    status: e.status,
    bounds: e.bounds,
    diagnostics: (e.diagnostics ?? []).map((d) => d.code),
    states: r.trace?.states?.length ?? null,
    core: r.core ? { minimal: r.core.minimal, premises: r.core.must?.length > 0 || r.core.may?.length > 0 } : null,
    symmetry: e.stats?.symmetry_breaking,
  };
}
function semantic(text, sorted) {
  try {
    const j = JSON.parse(text);
    if (!Array.isArray(j)) return JSON.stringify(semEntry(j));
    const v = j.map((e) => JSON.stringify(semEntry(e)));
    // `--next` の解は、CNF が変わると見つかる順が変わる（集まりは同じ）
    return JSON.stringify(sorted ? v.sort() : v);
  } catch {
    return text.replace(/\d+ ?ms/g, '');
  }
}

const stats = { compared: 0, same: 0, skipped: 0, diff: [] };

async function both(label, argv, exact = false) {
  const [a, b] = await Promise.all([run(opt.base, argv), run(opt.neu, argv)]);
  if (a.timeout || b.timeout) {
    stats.skipped++;
    return null;
  }
  stats.compared++;
  const same = a.code === b.code && (opt.semantic && !exact ? semantic(a.out, argv.includes('--next')) === semantic(b.out, argv.includes('--next')) : norm(a.out) === norm(b.out));
  if (same) stats.same++;
  else stats.diff.push(`${label}: 終了コード ${a.code} / ${b.code}`);
  return { a, b, same };
}

function counts(src) {
  const m = src.match(/^\/\/ count:\s*(.*)$/m);
  const r = new Map();
  if (m) for (const kv of m[1].split(',')) {
    const [k, v] = kv.trim().split('=');
    if (v !== undefined) r.set(Number(k), Number(v));
  }
  return r;
}

async function checkSpec(file) {
  const rel = path.relative(root, file);
  const src = fs.readFileSync(file, 'utf8');
  const variants = [['', file]];
  if (!/option symmetry\s*=\s*off/.test(src)) {
    const p = path.join(work, `${path.basename(path.dirname(file))}_${path.basename(file)}`);
    fs.writeFileSync(p, 'option symmetry = off\n' + src);
    variants.push(['[symmetry off] ', p]);
  }
  const cnt = counts(src);
  for (const [tag, f] of variants) {
    const label = `${tag}${rel}`;
    for (const mode of ['check', 'run']) {
      const r = await both(`${label} ${mode}`, [mode, f, '--json']);
      if (!r || r.a.code === 2 || r.a.code === 1) continue; // 仕様のエラー（コマンドなし）などは次へ
      let n = 0;
      try {
        n = JSON.parse(r.a.out).length;
      } catch {
        continue;
      }
      for (let i = 0; i < n; i++) {
        // どの mode のコマンド番号かは、結果 JSON の command.index
        let idx;
        try {
          idx = JSON.parse(r.a.out)[i].command.index;
        } catch {
          continue;
        }
        const want = cnt.has(idx) ? cnt.get(idx) + 2 : opt.next;
        await both(`${label} ${mode} --cmd ${idx} --next ${want}`, [mode, f, '--cmd', String(idx), '--next', String(want), '--json']);
      }
    }
    await both(`${label} test`, ['test', f, '--json']);
  }
}

async function main() {
  const queue = [...specs];
  const workers = Array.from({ length: opt.jobs }, async () => {
    while (queue.length) await checkSpec(queue.shift());
  });
  await Promise.all(workers);
  // 実装のログ（trace）
  const confDir = path.join(root, 'examples/conformance');
  if (fs.existsSync(confDir) && !opt.filter) {
    const spec = path.join(root, 'examples/order.uso');
    for (const f of fs.readdirSync(confDir).filter((x) => x.endsWith('.json'))) {
      await both(`trace ${f}`, ['trace', spec, path.join(confDir, f), '--json'], true);
    }
  }
  console.log(`比べた実行 ${stats.compared} 回: 一致 ${stats.same}、食い違い ${stats.diff.length}、時間切れで飛ばした ${stats.skipped}`);
  for (const d of stats.diff) console.log(`  食い違い: ${d}`);
  fs.rmSync(work, { recursive: true, force: true });
  process.exit(stats.diff.length ? 1 : 0);
}
main();
