// uso800 と Alloy 6.2.0 本体を同じ仕様で動かして、コマンドごとの答えを突き合わせる差分テスト。
//
//   node scripts/alloy-diff.mjs [suite ...] [options]
//
// suite:
//   existing   tests/ 以下と examples/ の既存の仕様すべて（既定）
//   random     ランダムな構造の仕様（sig・フィールド・量化子・閉包・集合演算・多重度・整数・列 seq）
//   temporal   ランダムな小さな時相の仕様（var・action・init・always/eventually/after/until・過去の演算子）
//   fair       temporal の仕様の操作にランダムに公平性（fair・strong fair・fair any）を付けたもの（Round 17）
//   inst       構造の仕様にランダムな `inst`（部分インスタンス。下界・上界・ちょうど）を付けたもの（Round 26）
//   inst-temporal  temporal の仕様に `inst`（`var` のフィールドは状態 0 だけ）を付けたもの（Round 26）
//   counts     解の数の比較（対称性の除去を両方で切り、`--next` と Alloy の `next()` の数を比べる）
//   all        上のすべて
// options:
//   --seed N        乱数の種（既定 1）。同じ種なら同じ仕様が作られる
//   --count N       random / temporal / counts それぞれの仕様の数（既定 100）
//   --jobs N        並列数（既定は CPU の数）
//   --timeout SEC   仕様 1 つあたりの Alloy・uso800 の時間切れ（既定 120）
//   --filter STR    既存の仕様のパスに STR を含むものだけ
//   --profile P     uso800 のビルド（debug|release。既定 debug）
//   --no-build      cargo build を省く
//   --keep DIR      作った .als と .uso を DIR に残す（既定は target/alloy-diff/work）
//   --report FILE   結果の JSON を書く（既定 target/alloy-diff/report.json）
//   --show-skips    比べられなかったコマンドの理由を全部出す
//
// Alloy の jar は環境変数 ALLOY_JAR で受け取る。なければ Maven Central から取得し、sha1 を確かめて
// target/alloy-diff/ にしまう（jar はリポジトリに入れない）。Java 17 以上と javac が必要。
//
// 比べるときの前提と、わかっている意味の違い（食い違いとして出ないよう、生成器か scripts/alloy-diff-known.json で外している）:
//  - 整数: uso800 の既定（reject）は Alloy の `-n`、`option overflow = wrap` は `-n` なしと比べる。ただし reject は、含意・iff の
//    前件や all の本体の桁あふれの扱いが Alloy の `-n` と違う（uso800 は桁あふれした原子を肯定でも否定でも偽、Alloy は巻き戻った値のまま
//    評価する場面がある）。`sum` の桁あふれは、uso800 は正確な合計、Alloy は途中の部分和も見る。0 での除算は uso800 が未定義。
//  - 整数の原子（-8..7 など）は、uso800 では `Int` を名指ししたときだけ宇宙に入る（Alloy の `univ`・`iden`・`*r` には常に入る）。
//    そのため整数を使う仕様の生成では `univ`・`iden`・`*` を使わない。整数を使わない仕様は Alloy に `0 Int` を渡して宇宙をそろえる。
//  - スコープ: Alloy は、abstract な親の下の `lone sig`・数を書いた子 sig に親の原子を専用に割り当てる（兄弟が使える原子が減る）。
//    uso800 は数を「高々」の上限として扱う。生成器は abstract な親の下の子に数と `lone` を書かない。
//  - 矢印の多重度: 入れ子の矢印で、外側の左に多重度があり、外側の右が無しか `some` で、内側に `one`・`some` があると
//    （`B one -> (A -> one A)` など）、Alloy 6.2.0 は外側の左の多重度を課さない。uso800 は課す（Round 23 で 225 通りを確かめた）。
//    生成器はその形を作らない（それ以外の両方に多重度のある形は作る）。
//  - var sig のフィールド: var でないフィールドは、uso800 は「持ち主の原子がある状態でだけ見える定数」、Alloy 6 は Owner -> T の定数
//    なので、原子が増減する仕様では意味が違う。書き出しは「比べられない」として飛ばす。
//  - 解の数: Alloy の `next()` は、Skolem 定数の違いや、子 sig ごとに別の置き場を持つ原子の違いを別の解として数える。
//    そのため解の数の比較は、継承がなく、存在量化（Skolem 化されうる形）を含まない仕様に限る。
//  - 列（`seq`。Round 17 から random の生成に入る）: 範囲外の添字を渡す `setAt`・`insert`・`delete`・`subseq` は、uso800 が元の列を
//    返す設計判断（Alloy の `util/sequniv` とは別）。生成器は添字を 0 だけにして、その位置に要素があるという条件を連言で付ける。
//    列を使う仕様は整数の添字が要るので 4 bits にする（大きい bits では列を含む関係が大きくなりすぎる）。
//  - 過去の演算子（`before` `once` `historically` `since` `triggered`。Round 17 から temporal の生成に入る）: そのまま Alloy 6 の
//    同名の演算子に書き出す。入れ子は 2 段まで。
//  - `check deadlock`・`test expect`・`example` は Alloy に同じ機能がないので比べない。
//
// 終了コード: 0 = 食い違いなし（scripts/alloy-diff-known.json にある既知の差は除く）、1 = 食い違いあり、2 = 実行の失敗。
import { spawn, spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { genStruct, genTemporal, genCount, fairify, genInst, instifyTemporal } from './alloy-gen.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const ALLOY_VERSION = '6.2.0';
const ALLOY_SHA1 = 'f399311928e4e9f5cc8a6c09facc36c6dd4f4b9c';
const ALLOY_URL = `https://repo1.maven.org/maven2/org/alloytools/org.alloytools.alloy.dist/${ALLOY_VERSION}/org.alloytools.alloy.dist-${ALLOY_VERSION}.jar`;

// ---- 引数 ----
const args = process.argv.slice(2);
const opt = {
  suites: [],
  seed: 1,
  count: 100,
  jobs: Math.max(1, os.cpus().length),
  timeout: 120,
  filter: '',
  profile: 'debug',
  build: true,
  keep: path.join(root, 'target/alloy-diff/work'),
  report: path.join(root, 'target/alloy-diff/report.json'),
  showSkips: false,
};
for (let i = 0; i < args.length; i++) {
  const a = args[i];
  const val = () => args[++i];
  if (a === '--seed') opt.seed = Number(val());
  else if (a === '--count') opt.count = Number(val());
  else if (a === '--jobs') opt.jobs = Number(val());
  else if (a === '--timeout') opt.timeout = Number(val());
  else if (a === '--filter') opt.filter = val();
  else if (a === '--profile') opt.profile = val();
  else if (a === '--no-build') opt.build = false;
  else if (a === '--keep') opt.keep = path.resolve(val());
  else if (a === '--report') opt.report = path.resolve(val());
  else if (a === '--show-skips') opt.showSkips = true;
  else if (a.startsWith('--')) {
    console.error(`知らないオプション ${a}`);
    process.exit(2);
  } else opt.suites.push(a);
}
if (opt.suites.length === 0) opt.suites = ['existing'];
if (opt.suites.includes('all')) opt.suites = ['existing', 'random', 'temporal', 'fair', 'counts', 'inst', 'inst-temporal'];

const log = (...m) => console.error(...m);
const cacheDir = path.join(root, 'target/alloy-diff');
fs.mkdirSync(cacheDir, { recursive: true });
fs.mkdirSync(opt.keep, { recursive: true });

// ---- Alloy の jar ----
function sha1(file) {
  return crypto.createHash('sha1').update(fs.readFileSync(file)).digest('hex');
}
function ensureJar() {
  let jar = process.env.ALLOY_JAR;
  if (jar) {
    if (!fs.existsSync(jar)) throw new Error(`ALLOY_JAR が見つかりません: ${jar}`);
  } else {
    jar = path.join(cacheDir, `org.alloytools.alloy.dist-${ALLOY_VERSION}.jar`);
    if (!fs.existsSync(jar) || sha1(jar) !== ALLOY_SHA1) {
      log(`Alloy ${ALLOY_VERSION} を取得します: ${ALLOY_URL}`);
      const r = spawnSync('curl', ['-fsSL', '--retry', '3', '-o', jar, ALLOY_URL], { stdio: 'inherit' });
      if (r.status !== 0) throw new Error('jar を取得できませんでした（ALLOY_JAR で場所を指定することもできます）');
    }
  }
  const got = sha1(jar);
  if (got !== ALLOY_SHA1) {
    throw new Error(`jar の sha1 が違います: ${got}（期待 ${ALLOY_SHA1}）`);
  }
  return jar;
}

function ensureHarness(jar) {
  const outDir = path.join(cacheDir, 'classes');
  const src = path.join(root, 'scripts/alloy/AlloyBatch.java');
  const stamp = path.join(outDir, 'AlloyBatch.class');
  if (!fs.existsSync(stamp) || fs.statSync(stamp).mtimeMs < fs.statSync(src).mtimeMs) {
    fs.mkdirSync(outDir, { recursive: true });
    const r = spawnSync('javac', ['-cp', jar, '-d', outDir, src], { encoding: 'utf8' });
    if (r.status !== 0) throw new Error(`javac に失敗: ${r.stderr}`);
  }
  return outDir;
}

// ---- uso800 のビルド ----
function build() {
  const flags = opt.profile === 'release' ? ['--release'] : [];
  // `--example` を付けると、そのパッケージのほかのターゲット（uso800 のバイナリ）は作られないので、2 回に分ける
  for (const a of [['-p', 'uso800-cli'], ['-p', 'uso800-core', '--example', 'alloy_export']]) {
    const r = spawnSync('cargo', ['build', '-q', ...flags, ...a], { cwd: root, stdio: 'inherit' });
    if (r.status !== 0) throw new Error('cargo build に失敗');
  }
}
const bin = (n) => path.join(root, 'target', opt.profile, n);
const USO = bin('uso800');
const EXPORT = path.join(root, 'target', opt.profile, 'examples/alloy_export');

// ---- 子プロセス ----
function run(cmd, argv, { input, timeout = opt.timeout } = {}) {
  return new Promise((resolve) => {
    const t0 = Date.now();
    const p = spawn(cmd, argv, { stdio: ['pipe', 'pipe', 'pipe'] });
    let out = '';
    let err = '';
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      p.kill('SIGKILL');
    }, timeout * 1000);
    p.stdout.on('data', (d) => (out += d));
    p.stderr.on('data', (d) => (err += d));
    p.on('close', (code) => {
      clearTimeout(timer);
      resolve({ code, out, err, ms: Date.now() - t0, timedOut });
    });
    p.stdin.on('error', () => {});
    p.stdin.end(input ?? '');
  });
}

// Alloy の実行器（JVM を使い回す。時間切れなら殺して作り直す）
class AlloyWorker {
  constructor(jar, classDir) {
    this.cp = `${jar}${path.delimiter}${classDir}`;
    this.proc = null;
  }
  start() {
    this.proc = spawn('java', ['-Xss16m', '-cp', this.cp, 'AlloyBatch'], { stdio: ['pipe', 'pipe', 'ignore'] });
    this.buf = '';
    this.pending = null;
    this.proc.stdout.on('data', (d) => {
      this.buf += d;
      let k;
      while ((k = this.buf.indexOf('\n')) >= 0) {
        const line = this.buf.slice(0, k);
        this.buf = this.buf.slice(k + 1);
        if (line.startsWith('{') && this.pending) {
          const p = this.pending;
          this.pending = null;
          p(JSON.parse(line));
        }
      }
    });
    this.proc.on('close', () => {
      if (this.pending) {
        const p = this.pending;
        this.pending = null;
        p({ error: 'Alloy の JVM が終了しました', commands: [] });
      }
      this.proc = null;
    });
  }
  solve(file, { noOverflow = false, symmetry = 20, count = false, countMax = 5000 } = {}) {
    if (!this.proc) this.start();
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.pending = null;
        this.proc.kill('SIGKILL');
        resolve({ error: 'timeout', commands: [] });
      }, opt.timeout * 1000);
      this.pending = (r) => {
        clearTimeout(timer);
        resolve(r);
      };
      this.proc.stdin.write(`${file}\t${noOverflow ? 1 : 0}\t${symmetry}\t${count ? 1 : 0}\t${countMax}\n`);
    });
  }
  close() {
    if (this.proc) this.proc.stdin.end();
  }
}

// ---- 結果の整形 ----
const unusable = new Set(['unsupported', 'timeout', 'resource_limit']);

function usoVerdict(kind, status) {
  if (kind === 'check') return status === 'ok' ? 'UNSAT' : status === 'violation' ? 'SAT' : null;
  return status === 'sat' ? 'SAT' : status === 'unsat' ? 'UNSAT' : null;
}

function parseUsoJson(text) {
  try {
    const v = JSON.parse(text);
    return Array.isArray(v) ? v : [v];
  } catch {
    return null;
  }
}

const known = (() => {
  const f = path.join(root, 'scripts/alloy-diff-known.json');
  return fs.existsSync(f) ? JSON.parse(fs.readFileSync(f, 'utf8')) : [];
})();
function knownReason(file, cmd) {
  const k = known.find((x) => x.file === file && (x.cmd === undefined || x.cmd === null || x.cmd === cmd));
  return k ? k.reason : null;
}

// 仕様 1 つを比べて、コマンドごとの行を返す
async function compareSpec(lane, spec) {
  const rows = [];
  const base = path.join(opt.keep, spec.id);
  fs.mkdirSync(path.dirname(base), { recursive: true });
  const usoPath = spec.path ?? `${base}.uso`;
  if (spec.text !== undefined) fs.writeFileSync(usoPath, spec.text);
  const alsPath = `${base}.als`;
  const row = (extra) => ({ suite: spec.suite, file: spec.id, ...extra });
  const ex = await run(EXPORT, [usoPath, alsPath]);
  let man;
  try {
    man = JSON.parse(ex.out);
  } catch {
    return [row({ cmd: null, result: 'error', detail: `alloy_export が失敗: ${ex.err.slice(0, 300)}` })];
  }
  if (man.skip) return [row({ cmd: null, result: 'skip', reason: `仕様ごと: ${man.skip}` })];
  const [chk, rn, al] = await Promise.all([
    run(USO, ['check', usoPath, '--json']),
    run(USO, ['run', usoPath, '--json']),
    lane.alloy.solve(alsPath, { noOverflow: man.overflow === 'reject' }),
  ]);
  const usoRes = new Map();
  for (const [r, kind] of [[chk, 'check'], [rn, 'run']]) {
    const js = parseUsoJson(r.out);
    if (r.timedOut) {
      for (const c of man.commands.filter((c) => c.kind === kind)) usoRes.set(c.uso, { status: 'timeout', ms: r.ms });
    } else if (!js) {
      for (const c of man.commands.filter((c) => c.kind === kind)) usoRes.set(c.uso, { status: 'cli_error', ms: r.ms, detail: r.err.slice(0, 200) });
    } else {
      for (const x of js) {
        if (x.command) usoRes.set(x.command.index, { status: x.status, ms: (x.stats?.translate_ms ?? 0) + (x.stats?.solve_ms ?? 0), diag: x.diagnostics });
      }
    }
  }
  const alloyBy = new Map((al.commands ?? []).map((c) => [c.i, c]));
  for (const c of man.commands) {
    const u = usoRes.get(c.uso) ?? { status: 'missing' };
    const base = { cmd: c.uso, kind: c.kind, usoStatus: u.status, usoMs: u.ms };
    if (c.alloy === null) {
      rows.push(row({ ...base, result: 'skip', reason: c.skip ?? 'skip' }));
      continue;
    }
    const a = alloyBy.get(c.alloy);
    if (!a || a.error || a.sat === null || a.sat === undefined) {
      rows.push(row({ ...base, result: 'skip', reason: `Alloy が解けない: ${(a?.error ?? al.error ?? '?').split('\n')[0].slice(0, 160)}`, alloyError: true }));
      continue;
    }
    const av = a.sat ? 'SAT' : 'UNSAT';
    const uv = usoVerdict(c.kind, u.status);
    if (uv === null) {
      if (unusable.has(u.status)) rows.push(row({ ...base, alloy: av, alloyMs: a.ms, result: 'skip', reason: `uso800 が ${u.status}` }));
      else rows.push(row({ ...base, alloy: av, alloyMs: a.ms, result: 'mismatch', detail: `uso800 の状態 ${u.status}` }));
      continue;
    }
    const ok = uv === av;
    const rr = row({ ...base, alloy: av, alloyMs: a.ms, uso: uv, result: ok ? 'match' : 'mismatch' });
    if (!ok) {
      const kr = knownReason(spec.id, c.uso);
      if (kr) rr.result = 'known';
      if (kr) rr.reason = kr;
    }
    rows.push(rr);
  }
  return rows;
}

// 解の数の比較（構造だけ・整数なし・対称性の除去なしの仕様）
async function compareCounts(lane, spec) {
  const rows = [];
  const base = path.join(opt.keep, spec.id);
  fs.mkdirSync(path.dirname(base), { recursive: true });
  const usoPath = `${base}.uso`;
  fs.writeFileSync(usoPath, spec.text);
  const alsPath = `${base}.als`;
  const row = (extra) => ({ suite: spec.suite, file: spec.id, ...extra });
  const ex = await run(EXPORT, [usoPath, alsPath]);
  let man;
  try {
    man = JSON.parse(ex.out);
  } catch {
    return [row({ cmd: null, result: 'error', detail: 'alloy_export が失敗' })];
  }
  if (man.skip) return [row({ cmd: null, result: 'skip', reason: man.skip })];
  const al = await lane.alloy.solve(alsPath, { symmetry: 0, count: true, countMax: 3000, noOverflow: man.overflow === 'reject' });
  const alloyBy = new Map((al.commands ?? []).map((c) => [c.i, c]));
  for (const c of man.commands) {
    if (c.alloy === null) continue;
    const a = alloyBy.get(c.alloy);
    const r = await run(USO, [c.kind, usoPath, '--cmd', String(c.uso), '--next', '3000', '--json']);
    const js = parseUsoJson(r.out);
    if (!a || a.error || a.count === undefined || !js) {
      rows.push(row({ cmd: c.uso, kind: c.kind, result: 'skip', reason: `数えられない: ${a?.error ?? r.err.slice(0, 100)}` }));
      continue;
    }
    const sols = js.filter((x) => x.solution);
    const usoCount = sols.length;
    const usoDone = sols.length > 0 ? sols[sols.length - 1].solution.exhausted : js[0]?.status === 'ok' || js[0]?.status === 'unsat';
    if (!a.exhausted || (!usoDone && usoCount < 3000)) {
      rows.push(row({ cmd: c.uso, kind: c.kind, result: 'skip', reason: '数え切れない（上限）' }));
      continue;
    }
    // 数えるのは sig・フィールドの値の組（原子に名前をつけた解）の数。Alloy は子 sig ごとに別の原子の置き場を持つので、継承や
    // 多重度つきの sig があると同じ形の解を別々に数える。そのため解の数の比較は継承のない仕様に限る（alloy-gen の genCount）
    rows.push(row({ cmd: c.uso, kind: c.kind, uso: usoCount, alloy: a.count, alloyDistinct: a.distinct, result: usoCount === a.count ? 'match' : 'mismatch', detail: `解の数 uso800=${usoCount} Alloy=${a.count}（見た目の違いは ${a.distinct}）` }));
  }
  return rows;
}

// ---- 仕様の一覧 ----
function listExisting() {
  const dirs = [
    'crates/uso800-core/tests/alloy_classics',
    'crates/uso800-core/tests/specs',
    'crates/uso800-core/tests/temporal_specs',
    'crates/uso800-core/tests/int_specs',
    'crates/uso800-core/tests/alloy_trace',
    'crates/uso800-core/tests/string_specs',
    'crates/uso800-core/tests/example_specs',
    'crates/uso800-core/tests/fairness',
    // Round 26: 操作の発生 `a[args]`（Alloy には `occ_NAME` に展開して書き出す）
    'crates/uso800-core/tests/occurrence',
    // Round 23: 列・活性・性質の関係・帰納法・無界の検査・モジュール・自己検査・Lean の書き出しの題材も（Alloy に同じ機能がないコマンドは比べられずに数える）
    'crates/uso800-core/tests/seq_specs',
    'crates/uso800-core/tests/liveness',
    'crates/uso800-core/tests/relation',
    'crates/uso800-core/tests/inductive',
    'crates/uso800-core/tests/unbounded',
    // Round 26: 部分インスタンス（`inst`）は、名前をつけた原子の存在量化として Alloy に書き出す
    'crates/uso800-core/tests/inst_specs',
    // Round 26: 最小の反例・例（`minimize`・`maximize`）。Alloy への書き出しは目的を無視する（SAT・UNSAT は変わらない）
    'crates/uso800-core/tests/minimize_specs',
    'crates/uso800-core/tests/modules',
    'crates/uso800-lean/tests/int_specs',
    'crates/uso800-lean/tests/string_specs',
    'crates/uso800-lean/tests/temporal_specs',
    'selfcheck',
    'examples',
  ];
  const out = [];
  for (const d of dirs) {
    const full = path.join(root, d);
    // モジュールの題材は 1 件が 1 ディレクトリ（`main.uso` と、open される `lib/`）
    const files = d.endsWith('/modules')
      ? fs.readdirSync(full).filter((s) => fs.existsSync(path.join(full, s, 'main.uso'))).sort().map((s) => `${s}/main.uso`)
      : fs.readdirSync(full).filter((f) => f.endsWith('.uso')).sort();
    for (const f of files) {
      const rel = `${d}/${f}`;
      if (opt.filter && !rel.includes(opt.filter)) continue;
      out.push({ suite: `existing:${d.startsWith('crates/uso800-lean') ? 'lean_' : ''}${path.basename(d)}`, id: rel.replace(/\.uso$/, ''), path: path.join(full, f) });
    }
  }
  return out;
}

function listRandom(kind) {
  const out = [];
  for (let i = 0; i < opt.count; i++) {
    const seed = opt.seed * 1000003 + i;
    const text =
      kind === 'random'
        ? genStruct(seed)
        : kind === 'temporal'
          ? genTemporal(seed)
          : kind === 'fair'
            ? fairify(genTemporal(seed), seed)
            : kind === 'inst'
              ? genInst(seed)
              : kind === 'inst-temporal'
                ? instifyTemporal(genTemporal(seed), seed)
                : genCount(seed);
    out.push({ suite: kind, id: `${kind}/s${opt.seed}_${String(i).padStart(4, '0')}`, text });
  }
  return out;
}

// ---- 実行 ----
async function pool(specs, fn, jar, classDir) {
  const queue = [...specs];
  const results = [];
  let done = 0;
  const lanes = Array.from({ length: Math.min(opt.jobs, queue.length || 1) }, () => ({ alloy: new AlloyWorker(jar, classDir) }));
  await Promise.all(
    lanes.map(async (lane) => {
      for (;;) {
        const s = queue.shift();
        if (!s) break;
        try {
          results.push(...(await fn(lane, s)));
        } catch (e) {
          results.push({ suite: s.suite, file: s.id, cmd: null, result: 'error', detail: String(e) });
        }
        done++;
        if (done % 25 === 0) log(`  ${done}/${specs.length}`);
      }
      lane.alloy.close();
    }),
  );
  return results;
}

function summarize(rows) {
  const by = new Map();
  for (const r of rows) {
    const s = by.get(r.suite) ?? { files: new Set(), match: 0, mismatch: 0, known: 0, skip: 0, error: 0, skips: new Map() };
    s.files.add(r.file);
    s[r.result]++;
    if (r.result === 'skip') s.skips.set(r.reason.replace(/[`0-9]+/g, '#').slice(0, 70), (s.skips.get(r.reason.replace(/[`0-9]+/g, '#').slice(0, 70)) ?? 0) + 1);
    by.set(r.suite, s);
  }
  return by;
}

async function main() {
  const jar = ensureJar();
  const classDir = ensureHarness(jar);
  if (opt.build) build();
  const t0 = Date.now();
  let rows = [];
  for (const suite of opt.suites) {
    log(`== ${suite}`);
    if (suite === 'existing') rows.push(...(await pool(listExisting(), compareSpec, jar, classDir)));
    else if (suite === 'random') rows.push(...(await pool(listRandom('random'), compareSpec, jar, classDir)));
    else if (suite === 'temporal') rows.push(...(await pool(listRandom('temporal'), compareSpec, jar, classDir)));
    else if (suite === 'fair') rows.push(...(await pool(listRandom('fair'), compareSpec, jar, classDir)));
    else if (suite === 'inst') rows.push(...(await pool(listRandom('inst'), compareSpec, jar, classDir)));
    else if (suite === 'inst-temporal') rows.push(...(await pool(listRandom('inst-temporal'), compareSpec, jar, classDir)));
    else if (suite === 'counts') rows.push(...(await pool(listRandom('counts'), compareCounts, jar, classDir)));
    else {
      console.error(`知らない suite: ${suite}`);
      process.exit(2);
    }
  }
  fs.mkdirSync(path.dirname(opt.report), { recursive: true });
  fs.writeFileSync(opt.report, JSON.stringify({ seed: opt.seed, count: opt.count, rows }, null, 1));
  const sum = summarize(rows);
  console.log('suite                       仕様  コマンド  一致  食い違い  既知  比べられず');
  let bad = 0;
  for (const [suite, s] of sum) {
    const cmds = s.match + s.mismatch + s.known + s.skip;
    console.log(`${suite.padEnd(26)} ${String(s.files.size).padStart(5)} ${String(cmds).padStart(8)} ${String(s.match).padStart(5)} ${String(s.mismatch + s.error).padStart(8)} ${String(s.known).padStart(5)} ${String(s.skip).padStart(9)}`);
    bad += s.mismatch + s.error;
    const sat = rows.filter((r) => r.suite === suite && r.result === 'match' && r.alloy === 'SAT').length;
    const unsat = rows.filter((r) => r.suite === suite && r.result === 'match' && r.alloy === 'UNSAT').length;
    if (sat + unsat > 0) console.log(`    （一致のうち SAT ${sat}、UNSAT ${unsat}）`);
    const skips = [...s.skips.entries()].sort((a, b) => b[1] - a[1]);
    for (const [why, n] of opt.showSkips ? skips : skips.slice(0, 5)) console.log(`    比べられず ${String(n).padStart(4)}  ${why}`);
  }
  const badRows = rows.filter((r) => r.result === 'mismatch' || r.result === 'error');
  if (badRows.length > 40) console.log(`（食い違いが ${badRows.length} 件あります。先頭の 40 件だけ表示します。全部はレポートの JSON を見てください）`);
  for (const r of badRows.slice(0, 40)) {
    console.log(`食い違い: ${r.file} cmd=${r.cmd} (${r.kind}) uso800=${r.uso ?? r.usoStatus} Alloy=${r.alloy ?? '-'} ${r.detail ?? ''}`);
  }
  // 時間（代表的なもの）
  const timed = rows.filter((r) => r.result === 'match' && r.usoMs !== undefined && r.alloyMs !== undefined);
  if (timed.length) {
    const tot = (k) => timed.reduce((a, r) => a + r[k], 0);
    console.log(`時間（一致したコマンドの合計）: uso800 ${tot('usoMs')} ms / Alloy ${tot('alloyMs')} ms（${timed.length} コマンド）`);
  }
  const slow = [...timed].sort((a, b) => Math.max(b.usoMs, b.alloyMs) - Math.max(a.usoMs, a.alloyMs)).slice(0, 8);
  if (slow.length && opt.suites.includes('existing')) {
    console.log('時間の大きいコマンド（uso800 は翻訳 + 求解、Alloy は求解。ms）:');
    for (const r of slow) console.log(`    ${String(r.usoMs).padStart(7)} / ${String(r.alloyMs).padStart(7)}  ${r.file} #${r.cmd} (${r.alloy})`);
  }
  console.log(`経過 ${((Date.now() - t0) / 1000).toFixed(1)} 秒、レポート ${path.relative(root, opt.report)}`);
  process.exit(bad > 0 ? 1 : 0);
}

main().catch((e) => {
  console.error(e);
  process.exit(2);
});
