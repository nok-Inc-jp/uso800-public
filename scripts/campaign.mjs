// Lean と証明書による総点検（Round 23）の駆動スクリプト。同じ種・同じ入力なら同じ仕様・同じ手順で回る。
//
//   node scripts/campaign.mjs [--count N] [--seed S] [--jobs J] [--only lean|cert|kernel|solver] [--report FILE]
//
// 仕様の集め方:
//   固定  examples/・selfcheck/・crates/*/tests/ の .uso（わざと壊した入力 typeck_errors/・fuzz_regressions/・
//         構文エラーの fixtures・モジュールの lib/ は除く。型検査が通らない仕様は「型エラー」として数えて飛ばす）
//   乱択  scripts/alloy-gen.mjs の genStruct・genTemporal・fairify(genTemporal)・genCount を、種 S+i（S 既定 230000）で
//         各 N 件（既定 300）。構造は S+i、時相は S+10000+i、公平性つきの時相は S+20000+i、解の数は S+30000+i
//
// 手順（--only で 1 つに絞れる。何も指定しなければ全部）:
//   lean    `uso800 lean SPEC`（結果つき）で書き出し、`lake env lean` で全部コンパイル。反例・例は `decide` で検算される。
//           書き出しの拒否（E06xx）は「飛ばした」として、コードごとに数える（失敗ではない）
//   cert    `uso800 check SPEC --all --certify --json`。UNSAT（ok・unsat）の結果は、証明書が checked
//           （LRAT を Lean の検査器が受理し、回路から CNF への変換の検算も一致）でなければ失敗。skipped は理由ごとに数える
//   kernel  UNSAT の結果を `--cmd N --certify=kernel` で、Lean のカーネルだけで確かめる（大きさの上限は
//           USO800_KERNEL_MAX_CLAUSES・USO800_KERNEL_MAX_STEPS。既定 1500・400）。上限を超えるものは飛ばして数える。同時に最大 2 つ
//   solver  BatSat（既定）と `--solver cadical` で、各コマンドの結果（status と、時相の反例の長さ）が同じか
//
//   --list           固定の仕様の一覧だけを出して終わる（--corpus・--filter が効く。ビルドも実行もしない）
//   --include-slow   重い題材（`-slow.uso`・crates/uso800-fuzz/slow-seeds.txt・against/timeout.uso。既定では外す。Round 118）も回す
//
// 先に target/release/uso800 を `--features cadical` でビルドし、lean/・lean/certcheck/ を `lake build` する（--no-build で省く）。
// 結果は JSON（既定 target/campaign/report.json）に書く。1 件でも失敗があれば終了コード 1、実行の失敗は 2。
// Lean は ~/.elan/bin（USO800_LAKE で変えられる）。マシンを使いすぎないよう、並列数の既定は 2。
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { genStruct, genTemporal, genCount, fairify } from './alloy-gen.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');

// ---- 引数 ----
const opt = {
  count: 300,
  seed: 230000,
  jobs: 2,
  only: null,
  report: path.join(root, 'target/campaign/report.json'),
  build: true,
  filter: '',
  corpus: null,
  timeout: 240, // 求解 1 回あたり（秒）
  leanTimeout: 600,
  kernelClauses: 1500,
  kernelSteps: 400,
  kernelTimeout: 900,
  kernelJobs: 2,
  keep: path.join(root, 'target/campaign/work'),
  list: false,
  includeSlow: false,
};
{
  const a = process.argv.slice(2);
  for (let i = 0; i < a.length; i++) {
    const v = () => a[++i];
    switch (a[i]) {
      case '--count': opt.count = Number(v()); break;
      case '--seed': opt.seed = Number(v()); break;
      case '--jobs': opt.jobs = Number(v()); break;
      case '--only': opt.only = v(); break;
      case '--report': opt.report = path.resolve(v()); break;
      case '--no-build': opt.build = false; break;
      case '--resume': opt.resume = true; break; // 前回と同じ実行ファイル・手順の仕様ごとの結果（target/campaign/cache）を使い回す
      case '--filter': opt.filter = v(); break;
      case '--corpus': opt.corpus = v(); break; // fixed | random-struct | random-temporal | random-fair | random-count（カンマ区切り）
      case '--timeout': opt.timeout = Number(v()); break;
      case '--lean-timeout': opt.leanTimeout = Number(v()); break;
      case '--kernel-max-clauses': opt.kernelClauses = Number(v()); break;
      case '--kernel-max-steps': opt.kernelSteps = Number(v()); break;
      case '--kernel-jobs': opt.kernelJobs = Number(v()); break;
      case '--list': opt.list = true; break; // 固定の仕様の一覧だけを 1 行 1 件で出して終わる（ビルドも実行もしない）
      case '--include-slow': opt.includeSlow = true; break; // 重い題材（`-slow.uso`・slow-seeds.txt・against/timeout.uso）も回す
      case '--keep': opt.keep = path.resolve(v()); break;
      default:
        console.error(`知らない引数 ${a[i]}\n使い方: node scripts/campaign.mjs [--count N] [--seed S] [--jobs J] [--only lean|cert|kernel|solver] [--report FILE] [--no-build] [--filter STR] [--corpus LIST] [--list] [--include-slow]`);
        process.exit(2);
    }
  }
}
if (opt.only && !['lean', 'cert', 'kernel', 'solver'].includes(opt.only)) {
  console.error('--only は lean・cert・kernel・solver のどれか');
  process.exit(2);
}
const want = (s) => !opt.only || opt.only === s;
const U = path.join(root, 'target/release/uso800');
const leanDir = path.join(root, 'lean');
const elan = path.join(os.homedir(), '.elan/bin');
const env = { ...process.env, PATH: `${elan}:${process.env.PATH}` };
const lake = process.env.USO800_LAKE || path.join(elan, 'lake');
const log = (...m) => console.error(...m);

// ---- ビルド ----
function sh(cmd, args, cwd, extraEnv = {}) {
  const r = spawnSync(cmd, args, { cwd, env: { ...env, ...extraEnv }, stdio: 'inherit' });
  if (r.status !== 0) {
    console.error(`失敗: ${cmd} ${args.join(' ')}`);
    process.exit(2);
  }
}
if (opt.build && !opt.list) {
  sh('cargo', ['build', '--release', '-p', 'uso800-cli', '--features', 'cadical'], root, { CARGO_BUILD_JOBS: '2' });
  sh(lake, ['build'], leanDir);
  sh(lake, ['build'], path.join(leanDir, 'certcheck'));
}
if (!opt.list && !fs.existsSync(U)) {
  console.error(`${U} がありません（--no-build を外すか、cargo build --release -p uso800-cli --features cadical）`);
  process.exit(2);
}

// ---- プロセス ----
function run(cmd, args, { cwd = root, timeoutSec = opt.timeout, extraEnv = {} } = {}) {
  return new Promise((resolve) => {
    const t0 = Date.now();
    const p = spawn(cmd, args, { cwd, env: { ...env, ...extraEnv }, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
    const out = [];
    const err = [];
    let timedOut = false;
    p.stdout.on('data', (d) => out.push(d));
    p.stderr.on('data', (d) => err.push(d));
    const timer = setTimeout(() => {
      timedOut = true;
      try { process.kill(-p.pid, 'SIGKILL'); } catch { /* 終わっていた */ }
    }, timeoutSec * 1000);
    p.on('close', (code, signal) => {
      clearTimeout(timer);
      resolve({
        code, signal, timedOut,
        out: Buffer.concat(out).toString(),
        err: Buffer.concat(err).toString(),
        ms: Date.now() - t0,
      });
    });
    p.on('error', (e) => {
      clearTimeout(timer);
      resolve({ code: null, signal: null, timedOut: false, out: '', err: String(e), ms: Date.now() - t0 });
    });
  });
}
const uso = (args, o) => run(U, args, o);
function parseJson(r) {
  try { return JSON.parse(r.out); } catch { return null; }
}
// Lean の診断の「エラー」の行。単語の `error` だけで調べると、警告の行に出る仕様のパス（`errors.uso` など）に当たって、通った書き出しを失敗に数える（Round 118 の B68）
const LEAN_ERROR = /:\d+:\d+: error\b/;
const head = (s, n = 12) => s.split('\n').slice(0, n).join('\n');

// ---- 仕様を集める ----
function walk(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith('.uso')) out.push(p);
  }
  return out;
}
// `decide` が重すぎて、反例・例の検算を外す題材（lean_difftest.rs の TOO_HEAVY と同じ。結果なし `--no-results` の書き出しだけを Lean に通す）
const TOO_HEAVY = ['crates/uso800-core/tests/specs/arrow_mults.uso'];
const EXCLUDE = [
  /\/typeck_errors\//, // 型エラーのわざとの入力
  /\/fuzz_regressions\//, // ファジングの再現（壊れた入力を含む）
  /crates\/uso800-syntax\/tests\/errors\//, // 構文エラーのわざとの入力
  /\/modules\/[^/]*\/lib\//, // モジュールのライブラリ側（`open` する側の仕様から読まれる）
  /crates\/uso800-core\/src\/stdlib\//, // 標準のモジュール（`open` から読まれる）
  /\/hard_[^/]*\.uso$/, // わざと難しくした題材（`--timeout` のテスト用）。ファザーの種（corpus.rs）と同じく外す。`--include-slow` でも戻さない（上限なしで解くと決着しないのが正しい）
];
// 重い題材（Round 118。ファザーの種と同じ規則。決定 r97-005 の (b)）。`--include-slow` で戻す。
// `-slow.uso`・`against/timeout.uso` と、crates/uso800-fuzz/slow-seeds.txt の一覧（corpus.rs の slow_seeds と同じ読み方）。大きさの上限（12k）はファザーだけの規則なので持ち込まない
const SLOW_NAME = [/-slow\.uso$/, /(^|\/)against\/timeout\.uso$/];
function slowSeeds() {
  const f = path.join(root, 'crates/uso800-fuzz/slow-seeds.txt');
  if (!fs.existsSync(f)) return new Set();
  return new Set(fs.readFileSync(f, 'utf8').split('\n').map((l) => l.replace(/#.*/, '').trim()).filter(Boolean));
}
function fixedCorpus() {
  const files = [];
  for (const top of ['examples', 'selfcheck', 'crates']) {
    const d = path.join(root, top);
    if (fs.existsSync(d)) walk(d, files);
  }
  const out = [];
  const slow = slowSeeds();
  for (const f of files.sort()) {
    const rel = path.relative(root, f);
    if (EXCLUDE.some((re) => re.test(`/${rel}`))) continue;
    if (!opt.includeSlow && (slow.has(rel) || SLOW_NAME.some((re) => re.test(rel)))) continue;
    let corpus;
    if (rel.startsWith('examples/')) corpus = 'fixed:examples';
    else if (rel.startsWith('selfcheck/')) corpus = 'fixed:selfcheck';
    else {
      const m = /^crates\/([^/]+)\/tests\/(.+)\/[^/]+$/.exec(rel);
      corpus = `fixed:tests/${m ? m[1].replace('uso800-', '') : '?'}`;
    }
    out.push({ id: rel.replace(/\.uso$/, '').replace(/[^A-Za-z0-9]+/g, '_'), corpus, path: f, rel });
  }
  return out;
}
function randomCorpus(kind) {
  const base = { struct: 0, temporal: 10000, fair: 20000, count: 30000 }[kind];
  const dir = path.join(opt.keep, kind);
  fs.mkdirSync(dir, { recursive: true });
  const out = [];
  for (let i = 0; i < opt.count; i++) {
    const seed = opt.seed + base + i;
    const text = { struct: genStruct, temporal: genTemporal, count: genCount }[kind === 'fair' ? 'temporal' : kind](seed);
    const spec = kind === 'fair' ? fairify(text, seed) : text;
    const file = path.join(dir, `s${seed}.uso`);
    fs.writeFileSync(file, spec);
    out.push({ id: `${kind}_${seed}`, corpus: `random:${kind}`, path: file, rel: path.relative(root, file), seed });
  }
  return out;
}

// ---- 1 件の仕様 ----
const UNSAT = new Set(['ok', 'unsat']);
const norm = (s) => String(s).replace(/\d+/g, 'N').slice(0, 90);
const sem = { kernel: 0, q: [] };
async function kernelSlot(fn) {
  while (sem.kernel >= opt.kernelJobs) await new Promise((r) => sem.q.push(r));
  sem.kernel++;
  try { return await fn(); } finally {
    sem.kernel--;
    const r = sem.q.shift();
    if (r) r();
  }
}

function cmdSummary(results) {
  return results.map((r) => ({
    index: r.command?.index,
    kind: r.command?.kind,
    name: r.command?.name ?? null,
    status: r.status,
    states: r.result?.trace?.states?.length ?? null,
  }));
}

async function checkSpec(s) {
  const res = { id: s.id, corpus: s.corpus, path: s.rel, seed: s.seed ?? null, failures: [] };
  const fail = (step, detail) => res.failures.push({ step, detail: String(detail).slice(0, 3000) });
  // 基準: BatSat の `check --all`
  const base = await uso(['check', s.path, '--all', '--json']);
  const bj = parseJson(base);
  if (base.timedOut) { res.typeck = true; res.base = { timeout: true }; res.skippedAll = 'timeout'; return res; }
  if (!bj) { fail('base', `JSON が読めない（終了コード ${base.code}）: ${head(base.err)}`); return res; }
  if (bj.ok === false) { res.typeck = false; res.skippedAll = 'type-error'; return res; }
  res.typeck = true;
  if (!bj.results) { fail('base', `results がない: ${head(base.out, 5)}`); return res; }
  const cmds = cmdSummary(bj.results);
  res.commands = cmds;
  if (base.signal || [70, 101].includes(base.code)) fail('base', `異常終了 ${base.code}/${base.signal}: ${head(base.err)}`);
  for (const c of cmds) if (c.status === 'internal_error') fail('base', `internal_error コマンド ${c.index}`);
  const unsatCmds = cmds.filter((c) => UNSAT.has(c.status));

  // lean
  if (want('lean')) {
    const mod = `Campaign.${s.id.replace(/^[^A-Za-z]+/, 'S')}`;
    const outDir = path.join(opt.keep, '..', 'lean', s.id);
    fs.rmSync(outDir, { recursive: true, force: true });
    const heavy = TOO_HEAVY.includes(s.rel);
    const ex = await uso(['lean', s.path, '--module', mod, '--out', outDir, '--plain', ...(heavy ? ['--no-results'] : [])], { timeoutSec: opt.timeout });
    if (ex.timedOut) res.lean = { state: 'timeout', step: 'export' };
    else if (ex.code === 0) {
      const m = /theorems: (\d+), examples: (\d+), refuted: (\d+)/.exec(ex.out);
      const file = path.join(outDir, ...mod.split('.')) + '.lean';
      const lc = await run(lake, ['env', 'lean', file], { cwd: leanDir, timeoutSec: opt.leanTimeout });
      const text = lc.out + lc.err;
      if (lc.timedOut) { res.lean = { state: 'timeout', step: 'lean' }; fail('lean', `Lean が ${opt.leanTimeout} 秒で終わらない: ${file}`); }
      else if (lc.code !== 0 || LEAN_ERROR.test(text)) {
        // `decide` が Lean の既定の計算量の上限（maxHeartbeats）に当たったものは、既知の限界（lean4.md・lean_difftest.rs の TOO_HEAVY と同じ種類）。
        // 結果なし（`--no-results`）の書き出しを Lean に通し、通れば「decide が重い」として分けて数える。それ以外のエラーは失敗。
        // 大きな例で `decide` が再帰の深さの上限（maximum recursion depth）に当たったものも、同じ種類の限界として扱う
        // （selfcheck.md の 4.7 の S5）。ただし `decide` が命題を偽と証明したエラー（答えの食い違い）が同じファイルにあれば、重いとは扱わない
        const heavyLimit = /maximum number of heartbeats|maximum recursion depth/.test(text) && !/proved that the proposition/.test(text);
        if (heavyLimit && !heavy) {
          const ex2 = await uso(['lean', s.path, '--module', mod, '--out', outDir, '--plain', '--no-results'], { timeoutSec: opt.timeout });
          const lc2 = ex2.code === 0 ? await run(lake, ['env', 'lean', file], { cwd: leanDir, timeoutSec: opt.leanTimeout }) : null;
          if (lc2 && lc2.code === 0 && !LEAN_ERROR.test(lc2.out + lc2.err)) {
            res.lean = { state: 'accepted', noResults: true, decideHeavy: true, theorems: m ? +m[1] : 0, examples: 0, refuted: 0 };
            fs.rmSync(outDir, { recursive: true, force: true });
          } else {
            res.lean = { state: 'failed' };
            fail('lean', `${file}（--no-results でも通らない）\n${head(lc2 ? lc2.out + lc2.err : ex2.out + ex2.err)}`);
          }
        } else {
          res.lean = { state: 'failed' };
          fail('lean', `${file}\n${head(text)}`);
        }
      } else {
        res.lean = { state: 'accepted', noResults: heavy, theorems: m ? +m[1] : 0, examples: m ? +m[2] : 0, refuted: m ? +m[3] : 0 };
        if (fs.existsSync(file)) fs.rmSync(outDir, { recursive: true, force: true });
      }
    } else if (ex.code === 2 && /Lean に書き出せない/.test(ex.out)) {
      const codes = [...new Set([...ex.out.matchAll(/\[(E0\d+)\]/g)].map((x) => x[1]))];
      res.lean = { state: 'skipped', codes: codes.length ? codes : ['?'] };
    } else {
      res.lean = { state: 'failed' };
      fail('lean-export', `終了コード ${ex.code}/${ex.signal}: ${head(ex.out + ex.err)}`);
    }
  }

  // cert
  const certInfo = new Map();
  if (want('cert') || want('kernel')) {
    if (unsatCmds.length === 0) res.cert = { commands: 0, note: 'UNSAT なし' };
    else if (want('cert')) {
      const r = await uso(['check', s.path, '--all', '--certify', '--json'], { timeoutSec: opt.timeout * 2 });
      const j = parseJson(r);
      res.cert = { commands: unsatCmds.length, checked: 0, failed: 0, skipped: {}, translationChecked: 0 };
      if (r.timedOut) { res.cert.timeout = true; fail('cert', '証明書つきの求解が時間切れ'); }
      // minimize・maximize のあるコマンドは、--certify の対象外（E0369。仕様どおりの拒否）。飛ばしたとして数える
      else if (!j?.results && /E0369/.test(r.err ?? '')) res.cert.skipped['E0369（minimize・maximize）'] = unsatCmds.length;
      else if (!j?.results) fail('cert', `JSON が読めない（終了コード ${r.code}）: ${head(r.err)}`);
      else {
        if (j.results.length !== cmds.length) fail('cert', 'コマンド数が基準と違う');
        for (const [i, c] of cmds.entries()) {
          const x = j.results[i];
          if (!x) continue;
          if (x.status !== c.status) fail('cert', `コマンド ${c.index}: 状態が基準（${c.status}）と違う（--certify では ${x.status}）`);
          if (!UNSAT.has(c.status)) continue;
          const cert = x.certificate;
          if (!cert) { fail('cert', `コマンド ${c.index} (${c.status}): 証明書がない`); res.cert.failed++; continue; }
          certInfo.set(c.index, cert);
          if (cert.status === 'checked') {
            const bad = (cert.checks || []).filter((k) => k.translation?.status !== 'checked');
            if (bad.length) { fail('cert', `コマンド ${c.index}: LRAT は checked だが変換の検算が ${bad[0].translation?.status}`); res.cert.failed++; }
            else { res.cert.checked++; res.cert.translationChecked += (cert.checks || []).length; }
          } else if (cert.status === 'skipped') {
            const why = norm(cert.reason ?? '?');
            res.cert.skipped[why] = (res.cert.skipped[why] || 0) + 1;
          } else {
            res.cert.failed++;
            fail('cert', `コマンド ${c.index}: 証明書 ${cert.status}: ${cert.reason ?? ''}`);
          }
        }
      }
    }
  }

  // solver
  if (want('solver')) {
    const r = await uso(['check', s.path, '--all', '--solver', 'cadical', '--json']);
    const j = parseJson(r);
    res.solver = { commands: cmds.length, agree: 0, disagree: 0 };
    if (r.timedOut) { res.solver.timeout = true; fail('solver', 'cadical が時間切れ'); }
    else if (!j?.results) fail('solver', `JSON が読めない（終了コード ${r.code}）: ${head(r.err)}`);
    else {
      const cj = cmdSummary(j.results);
      for (const [i, c] of cmds.entries()) {
        const d = cj[i];
        // 時相の反例は、最短の長さが同じ（同じ長さの別の反例は構わない）
        if (d && d.status === c.status && d.states === c.states) res.solver.agree++;
        else {
          res.solver.disagree++;
          fail('solver', `コマンド ${c.index}: BatSat ${c.status}/${c.states} と CaDiCaL ${d?.status}/${d?.states}`);
        }
      }
      if (cj.length !== cmds.length) fail('solver', 'コマンド数が違う');
    }
  }

  // kernel
  if (want('kernel')) {
    res.kernel = { commands: unsatCmds.length, checked: 0, failed: 0, skipped: {} };
    for (const c of unsatCmds) {
      const cert = certInfo.get(c.index);
      // 証明書の大きさが上限を超えるものは、カーネルの検査に送らない（上限を超えると kernel は skipped にする）
      if (cert?.checks) {
        const big = cert.checks.find((k) => k.clauses > opt.kernelClauses || k.lrat_steps > opt.kernelSteps);
        if (big) { res.kernel.skipped['大きさの上限（節または LRAT の行）'] = (res.kernel.skipped['大きさの上限（節または LRAT の行）'] || 0) + 1; continue; }
      }
      const r = await kernelSlot(() =>
        uso(['check', s.path, '--cmd', String(c.index), '--certify=kernel', '--json'], {
          timeoutSec: opt.kernelTimeout,
          extraEnv: { USO800_KERNEL_MAX_CLAUSES: String(opt.kernelClauses), USO800_KERNEL_MAX_STEPS: String(opt.kernelSteps) },
        }));
      const j = parseJson(r);
      const cert2 = j?.certificate;
      if (r.timedOut) { res.kernel.failed++; fail('kernel', `コマンド ${c.index}: ${opt.kernelTimeout} 秒で終わらない`); }
      else if (!cert2 && /E0369/.test(r.err ?? '')) { const k = 'E0369（minimize・maximize）'; res.kernel.skipped[k] = (res.kernel.skipped[k] || 0) + 1; }
      else if (!cert2) { res.kernel.failed++; fail('kernel', `コマンド ${c.index}: 証明書がない（終了コード ${r.code}）: ${head(r.err)}`); }
      else if (cert2.status === 'checked') {
        const axioms = (cert2.checks || []).flatMap((k) => k.kernel?.axioms || []);
        const okAx = axioms.every((a) => ['propext', 'Classical.choice', 'Quot.sound'].includes(a));
        if (!okAx) { res.kernel.failed++; fail('kernel', `コマンド ${c.index}: 想定外の公理 ${axioms}`); }
        else res.kernel.checked++;
      } else if (cert2.status === 'skipped') {
        const why = norm(cert2.reason ?? '?');
        res.kernel.skipped[why] = (res.kernel.skipped[why] || 0) + 1;
      } else { res.kernel.failed++; fail('kernel', `コマンド ${c.index}: ${cert2.status}: ${cert2.reason ?? ''}`); }
    }
  }
  return res;
}

function fingerprint() {
  const st = fs.statSync(U);
  return JSON.stringify([st.mtimeMs, st.size, opt.only, opt.kernelClauses, opt.kernelSteps, opt.timeout, opt.leanTimeout, fs.readFileSync(fileURLToPath(import.meta.url)).length]);
}
async function cached(s) {
  const dir = path.join(root, 'target/campaign/cache');
  const file = path.join(dir, `${s.id}.json`);
  const fp = fingerprint();
  if (opt.resume) {
    try {
      const c = JSON.parse(fs.readFileSync(file, 'utf8'));
      if (c.fp === fp && c.src === fs.readFileSync(s.path, 'utf8').length) return c.res;
    } catch { /* なければ解く */ }
  }
  const res = await checkSpec(s);
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(file, JSON.stringify({ fp, src: fs.readFileSync(s.path, 'utf8').length, res }));
  return res;
}

// ---- 集計 ----
function bump(o, k, n = 1) { o[k] = (o[k] || 0) + n; }
function addInto(o, p) { for (const [k, v] of Object.entries(p)) bump(o, k, v); }
function aggregate(results) {
  const groups = {};
  for (const r of results) {
    const g = (groups[r.corpus] ??= {
      specs: 0, typeError: 0, timeout: 0, commands: 0, sat: 0, unsat: 0, otherStatus: {},
      lean: { accepted: 0, acceptedNoResults: 0, decideHeavy: 0, skipped: {}, failed: 0, timeout: 0, decideExamples: 0 },
      cert: { unsatCommands: 0, checked: 0, failed: 0, skipped: {} },
      kernel: { unsatCommands: 0, checked: 0, failed: 0, skipped: {} },
      solver: { commands: 0, agree: 0, disagree: 0 },
    });
    g.specs++;
    if (r.skippedAll === 'type-error') { g.typeError++; continue; }
    if (r.skippedAll === 'timeout') { g.timeout++; continue; }
    for (const c of r.commands || []) {
      g.commands++;
      if (UNSAT.has(c.status)) g.unsat++;
      else if (['sat', 'violation', 'deadlock'].includes(c.status)) g.sat++;
      else bump(g.otherStatus, c.status);
    }
    if (r.lean) {
      if (r.lean.state === 'accepted') { g.lean.accepted++; if (r.lean.noResults) g.lean.acceptedNoResults++; if (r.lean.decideHeavy) g.lean.decideHeavy++; g.lean.decideExamples += r.lean.examples; }
      else if (r.lean.state === 'skipped') for (const c of r.lean.codes) bump(g.lean.skipped, c);
      else if (r.lean.state === 'timeout') g.lean.timeout++;
      else g.lean.failed++;
    }
    if (r.cert && r.cert.checked !== undefined) {
      g.cert.unsatCommands += r.cert.commands; g.cert.checked += r.cert.checked; g.cert.failed += r.cert.failed;
      addInto(g.cert.skipped, r.cert.skipped);
    }
    if (r.kernel) {
      g.kernel.unsatCommands += r.kernel.commands; g.kernel.checked += r.kernel.checked; g.kernel.failed += r.kernel.failed;
      addInto(g.kernel.skipped, r.kernel.skipped);
    }
    if (r.solver) { g.solver.commands += r.solver.commands; g.solver.agree += r.solver.agree; g.solver.disagree += r.solver.disagree; }
  }
  return groups;
}

// ---- 実行 ----
if (opt.list) {
  for (const s of fixedCorpus()) if (!opt.filter || s.rel.includes(opt.filter)) console.log(s.rel);
  process.exit(0);
}
const wantCorpus = (c) => !opt.corpus || opt.corpus.split(',').includes(c);
const specs = [];
if (wantCorpus('fixed')) specs.push(...fixedCorpus());
for (const k of ['struct', 'temporal', 'fair', 'count']) if (wantCorpus(`random-${k}`)) specs.push(...randomCorpus(k));
const todo = specs.filter((s) => !opt.filter || s.rel.includes(opt.filter));
log(`仕様 ${todo.length} 件（固定 ${todo.filter((s) => s.corpus.startsWith('fixed')).length}・乱択 ${todo.filter((s) => s.corpus.startsWith('random')).length}）、並列 ${opt.jobs}、手順 ${opt.only ?? 'lean cert kernel solver'}`);

const results = [];
const queue = [...todo];
let done = 0;
const t0 = Date.now();
function writeReport(final) {
  const groups = aggregate(results);
  const failures = results.flatMap((r) => r.failures.map((f) => ({ spec: r.path, corpus: r.corpus, seed: r.seed, ...f })));
  const total = { specs: 0, commands: 0, sat: 0, unsat: 0, typeError: 0 };
  for (const g of Object.values(groups)) for (const k of Object.keys(total)) total[k] += g[k];
  const report = {
    schema: 'uso800-campaign/1',
    final,
    options: { count: opt.count, seed: opt.seed, jobs: opt.jobs, only: opt.only, kernelMaxClauses: opt.kernelClauses, kernelMaxSteps: opt.kernelSteps },
    elapsedSec: Math.round((Date.now() - t0) / 1000),
    total,
    groups,
    failureCount: failures.length,
    failures,
    skips: results.filter((r) => r.skippedAll).map((r) => ({ spec: r.path, why: r.skippedAll })),
  };
  fs.mkdirSync(path.dirname(opt.report), { recursive: true });
  fs.writeFileSync(opt.report, JSON.stringify(report, null, 1));
  return report;
}
await Promise.all(
  Array.from({ length: Math.max(1, opt.jobs) }, async () => {
    for (;;) {
      const s = queue.shift();
      if (!s) break;
      let r;
      try { r = await cached(s); } catch (e) {
        r = { id: s.id, corpus: s.corpus, path: s.rel, seed: s.seed ?? null, failures: [{ step: 'driver', detail: String(e.stack || e) }] };
      }
      results.push(r);
      done++;
      if (r.failures.length) log(`失敗 ${r.path}: ${r.failures.map((f) => f.step).join(',')}`);
      if (done % 20 === 0) { log(`  ${done}/${todo.length} 件（${Math.round((Date.now() - t0) / 1000)} 秒）`); writeReport(false); }
    }
  }));
results.sort((a, b) => (a.path < b.path ? -1 : 1));
const report = writeReport(true);
log(`\n総点検の結果（${report.elapsedSec} 秒）: 仕様 ${report.total.specs}・コマンド ${report.total.commands}（sat 側 ${report.total.sat}・UNSAT 側 ${report.total.unsat}）・型エラーで除外 ${report.total.typeError}`);
for (const [name, g] of Object.entries(report.groups)) {
  log(`  ${name}: 仕様 ${g.specs} lean ${g.lean.accepted}/失敗 ${g.lean.failed}/飛ばし ${JSON.stringify(g.lean.skipped)} cert ${g.cert.checked}/${g.cert.unsatCommands}（失敗 ${g.cert.failed}・skipped ${JSON.stringify(g.cert.skipped)}） kernel ${g.kernel.checked}/${g.kernel.unsatCommands}（失敗 ${g.kernel.failed}） solver 一致 ${g.solver.agree}/${g.solver.commands}`);
}
log(`失敗 ${report.failureCount} 件。レポート: ${opt.report}`);
for (const f of report.failures.slice(0, 20)) log(`- [${f.step}] ${f.spec}: ${f.detail.split('\n')[0]}`);
process.exit(report.failureCount ? 1 : 0);
