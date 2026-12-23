// uso800 の WASM API（web/uso800.mjs 経由）のテスト（node で実行）。
//
//   cargo build -p uso800-wasm --target wasm32-unknown-unknown --release
//   cargo build -p uso800-cli
//   node scripts/wasm-api-test.mjs target/wasm32-unknown-unknown/release/uso800_wasm.wasm [target/debug/uso800]
//
// 第 2 引数（CLI のバイナリ）があれば、`uso800 check/run --json` と同じ形か（時間とファイル名を除いて同じ値か）も確かめる。
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { load } from '../web/uso800.mjs';

const wasmPath = process.argv[2];
const cliPath = process.argv[3];
if (!wasmPath) {
  console.error('usage: node scripts/wasm-api-test.mjs <uso800_wasm.wasm> [uso800 binary]');
  process.exit(64);
}
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (f) => fs.readFileSync(path.join(root, f), 'utf8');

const strip = (v) => {
  if (Array.isArray(v)) return v.map(strip);
  if (v && typeof v === 'object') {
    const o = {};
    for (const [k, x] of Object.entries(v)) {
      if (k === 'translate_ms' || k === 'solve_ms') o[k] = 0;
      else if (k === 'file') o[k] = '<file>';
      else o[k] = strip(x);
    }
    return o;
  }
  return v;
};

let failed = 0;
function expect(name, cond, detail = '') {
  console.log(`${cond ? 'ok  ' : 'FAIL'} ${name}${cond ? '' : ` ${detail}`}`);
  if (!cond) failed++;
}

// インポートが空であること
const bytes = fs.readFileSync(wasmPath);
const imports = WebAssembly.Module.imports(await WebAssembly.compile(bytes));
expect('wasm のインポートは空', imports.length === 0, JSON.stringify(imports));

const uso = await load(bytes);
const perm = read('examples/perm.uso');
const order = read('examples/order.uso');

// parse
const p1 = await uso.parse(perm);
expect('parse perm.uso は ok', p1.ok === true && p1.schema_version === '0.1' && p1.diagnostics.length === 0, JSON.stringify(p1));
const p2 = await uso.parse(order);
expect('parse order.uso は ok', p2.ok === true);
const bad = await uso.parse('sig A {\n  f: set B,\n}\n');
expect('parse 型エラー（未定義の B）は ok=false で行・桁つき', bad.ok === false && bad.diagnostics.length > 0 && bad.diagnostics[0].span.line === 2, JSON.stringify(bad));
const bad2 = await uso.parse('sig {');
expect('parse 構文エラーは ok=false', bad2.ok === false && bad2.diagnostics[0].severity === 'error');
const nonAscii = await uso.parse('// 日本語のコメント（社員）\nsig Staff {}\n');
expect('日本語を含む仕様を読める', nonAscii.ok === true, JSON.stringify(nonAscii));

// commands
const cm = await uso.commands(order);
expect('commands order.uso は 4 つ', cm.ok && cm.commands.length === 4 && cm.commands[0].name === 'ShippedIsFinal', JSON.stringify(cm.commands));

// check
const permCmds = (await uso.commands(perm)).commands;
const permCheck = await uso.check(perm, 0);
expect('check perm.uso #0 は violation で instance を持つ', permCheck.status === 'violation' && permCheck.result.instance?.atoms.length > 0 && permCheck.result.violation, permCheck.status);
expect('perm.uso の command は check StaffCannotReadSecret', permCmds[0].kind === 'check' && permCheck.command.name === 'StaffCannotReadSecret');
const permRun = await uso.check(perm, 1);
expect('run perm.uso #1 は sat', permRun.status === 'sat' && permRun.result.instance);
const orderCheck = await uso.check(order, 1);
expect('check order.uso EveryOrderShips は violation で trace を持つ', orderCheck.status === 'violation' && orderCheck.result.trace?.states.length >= 1 && orderCheck.result.violation, orderCheck.status);
const orderRun = await uso.check(order, 3);
expect('run order.uso #3 は trace（3 状態・ループあり）', orderRun.status === 'sat' && orderRun.result.trace.states.length === 3 && orderRun.result.trace.loop_to === 2, orderRun.status);
const orderDead = await uso.check(order, 2);
expect('check order.uso deadlock は deadlock', orderDead.status === 'deadlock' && orderDead.result.trace.loop_to === null, orderDead.status);
const okCheck = await uso.check(order, 0);
expect('check order.uso ShippedIsFinal は ok（反例なし）で bounds を持つ', okCheck.status === 'ok' && okCheck.bounds.complete === false && Object.keys(okCheck.bounds.scopes).length > 0, okCheck.status);
const all = await uso.check(order);
expect('コマンドを省くと全コマンドの配列', Array.isArray(all) && all.length === 4, String(all.length));
const errCheck = await uso.check('sig A {\n  f: set B,\n}\n', 0);
expect('check で仕様エラーなら diagnostics を返す', errCheck.ok === false && errCheck.diagnostics.length > 0);
const outOfRange = await uso.check(perm, 99);
expect('範囲外のコマンド番号はエラーを返す', outOfRange.ok === false && typeof outOfRange.error === 'string');

// check inductive（帰納性の検査）
const mutexFile = 'crates/uso800-core/tests/inductive/mutex.uso';
const mutex = read(mutexFile);
const indCmds = (await uso.commands(mutex)).commands;
expect('commands mutex.uso は 4 つ（check inductive を含む）', indCmds.length === 4 && indCmds[1].kind === 'check' && indCmds[1].name === 'Mutex');
const indStep = await uso.check(mutex, 1);
expect('check inductive Mutex は step の CTI（2 状態、loop_to は null）', indStep.status === 'violation' && indStep.result.inductive.phase === 'step' && indStep.result.trace.states.length === 2 && indStep.result.trace.loop_to === null, JSON.stringify(indStep.result?.inductive));
const indOk = await uso.check(mutex, 2);
expect('check inductive MutexStrong は ok（範囲内で帰納的）', indOk.status === 'ok' && indOk.result.inductive.phase === null && indOk.bounds.complete === false, indOk.status);
const indBase = await uso.check(mutex, 3);
expect('check inductive SomeoneCrit は base の CTI（1 状態）', indBase.status === 'violation' && indBase.result.inductive.phase === 'base' && indBase.result.trace.states.length === 1, indBase.status);

// ---- 探索の操作（Round 20。fork・new init・new config・new trace） ----
// 仕様は一時ファイルに書き、CLI の `--fork`・`--new`・`--anchor`・`--next` と同じ結果か確かめる（CLI があるとき）
const LIGHT = [
  'enum Color { Red, Green, Blue }',
  'sig Light {',
  '  var c: one Color,',
  '}',
  'init { all l: Light | l.c in Red + Green }',
  "action paint[l: Light, k: Color] { l.c' = k }",
  'assert NeverBlue { always all l: Light | l.c != Blue }',
  'run { some l: Light | eventually l.c = Blue } for 2 Light, 3 steps',
  'check NeverBlue for 2 Light, 4 steps',
  'check NeverBlue for 1 Light, 4 steps',
  '',
].join('\n');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'uso800-wasm-explore-'));
const lightFile = path.join(tmp, 'light.uso');
fs.writeFileSync(lightFile, LIGHT);
const states = (r) => r.result?.trace?.states?.length;
const sigOf = (r) => JSON.stringify(r.result?.trace ?? r.result?.instance ?? null);
// 状態 0..k の中身（初期状態と、差分を当てた各状態）を取り出す: 関係ごとのタプル
const prefixOf = (r, k) => {
  const t = r.result.trace;
  const cur = new Map((t.states[0].relations ?? []).map((x) => [x.name, JSON.stringify(x.tuples)]));
  const out = [JSON.stringify([...cur])];
  for (let i = 1; i <= k; i++) {
    for (const c of t.states[i].changes ?? []) {
      const set = new Set(JSON.parse(cur.get(c.relation) ?? '[]').map((x) => JSON.stringify(x)));
      for (const x of c.removed) set.delete(JSON.stringify(x));
      for (const x of c.added) set.add(JSON.stringify(x));
      cur.set(c.relation, JSON.stringify([...set].sort().map((x) => JSON.parse(x))));
    }
    out.push(JSON.stringify([...cur]));
  }
  return out;
};
const lightCmds = (await uso.commands(LIGHT)).commands;
expect('commands light.uso は run 1 つ・check 2 つ', lightCmds.length === 3 && lightCmds[0].kind === 'run' && lightCmds[1].name === 'NeverBlue', JSON.stringify(lightCmds));
const lightCheck = await uso.check(LIGHT, 1);
expect('light.uso の check NeverBlue は反例（2 状態のトレース）', lightCheck.status === 'violation' && states(lightCheck) === 2, lightCheck.status);
const asList = (x) => (Array.isArray(x) ? x : [x]);
const forkR = asList(await uso.explore(LIGHT, { cmd: 1, op: 'fork', k: 1, count: 4 }));
expect('fork 1: 解が見つかる（explore に op・k・anchor・found が入る）', forkR.length >= 1 && forkR.every((r, i) => r.status === 'violation' && r.explore.op === 'fork' && r.explore.k === 1 && r.explore.anchor === 1 && r.explore.found === i + 1), JSON.stringify(forkR.map((r) => r.explore)));
expect('fork 1: 状態 0〜1 は元の解と同じ', forkR.every((r) => JSON.stringify(prefixOf(r, 1)) === JSON.stringify(prefixOf(lightCheck, 1))));
expect('fork 1: 元の解とは違う（戻り先）', forkR.every((r) => sigOf(r) !== sigOf(lightCheck)));
const forkRuns = asList(await uso.explore(LIGHT, { cmd: 1, op: 'fork', k: 0, count: 3 }));
expect('fork 0: 状態 0 は同じで先が違う', forkRuns.length >= 1 && forkRuns.every((r) => JSON.stringify(prefixOf(r, 0)) === JSON.stringify(prefixOf(lightCheck, 0)) && sigOf(r) !== sigOf(lightCheck)));
const initR = asList(await uso.explore(LIGHT, { cmd: 1, op: 'new_init', count: 5 }));
expect('new init: 初期状態が毎回違う', initR.length >= 2 && new Set(initR.map((r) => JSON.stringify(prefixOf(r, 0)))).size === initR.length && initR.every((r) => JSON.stringify(prefixOf(r, 0)) !== JSON.stringify(prefixOf(lightCheck, 0))), JSON.stringify(initR.map((r) => r.explore)));
const cfgR = asList(await uso.explore(LIGHT, { cmd: 1, op: 'new_config', count: 3 }));
expect('new config: 構造（Light の数）が違う解', cfgR.length >= 1 && cfgR.every((r) => r.explore.op === 'new_config' && r.result.trace.static.atoms.length !== lightCheck.result.trace.static.atoms.length), JSON.stringify(cfgR.map((r) => r.explore)));
const traceR = asList(await uso.explore(LIGHT, { cmd: 1, op: 'new_trace', count: 3 }));
expect('new trace: 初期状態は同じで経路が違う', traceR.length >= 1 && traceR.every((r) => JSON.stringify(prefixOf(r, 0)) === JSON.stringify(prefixOf(lightCheck, 0)) && sigOf(r) !== sigOf(lightCheck)));
// 尽きたとき: 解が 1 つしかないコマンドで、別の解はない（found 0・exhausted）
const noMore = await uso.explore(order, { cmd: 3, op: 'new_init' });
expect('尽きたとき: found 0・exhausted・解なし', !Array.isArray(noMore) && noMore.explore.found === 0 && noMore.explore.exhausted === true && noMore.result?.trace === undefined && noMore.result?.instance === undefined, JSON.stringify(noMore.explore));
// 断る・元の解がない
const e10 = await uso.explore(perm, { cmd: 0, op: 'fork', k: 0 });
expect('時相でない仕様で fork は E0010', e10.ok === false && e10.code === 'E0010' && e10.error.includes('[E0010]'), JSON.stringify(e10));
const e11 = await uso.explore(LIGHT, { cmd: 1, op: 'fork', k: 5 });
expect('fork の K が範囲外は E0011', e11.ok === false && e11.code === 'E0011', JSON.stringify(e11));
const e12 = await uso.explore(order, { cmd: 2, op: 'new_config' });
expect('check deadlock は E0012', e12.ok === false && e12.code === 'E0012', JSON.stringify(e12));
const e13 = await uso.explore(order, { cmd: 0, op: 'new_config' });
expect('反例のないコマンドは E0013', e13.ok === false && e13.code === 'E0013', JSON.stringify(e13));
const eu = await uso.explore(LIGHT, { cmd: 1, op: 'bogus' });
expect('op が不正なら usage', eu.ok === false && eu.code === 'usage');
const eb = await uso.explore('sig {', { cmd: 0, op: 'new_config' });
expect('仕様エラーなら diagnostics', eb.ok === false && Array.isArray(eb.diagnostics) && eb.diagnostics.length > 0);
// 探索をたどる（via）: 探索で見つけた解を元に、さらに探せる
const via1 = asList(await uso.explore(LIGHT, { cmd: 1, op: 'new_trace', count: 2 }));
const viaChain = asList(await uso.explore(LIGHT, { cmd: 1, op: 'fork', k: 0, count: 1, via: [{ op: 'new_trace', pick: 1 }] }));
expect('via: 探索で見つけた解を元にさらに探せる（状態 0 は元の解と同じ）', via1.length >= 1 && viaChain.length >= 1 && viaChain[0].status === 'violation' && JSON.stringify(prefixOf(viaChain[0], 0)) === JSON.stringify(prefixOf(via1[0], 0)) && sigOf(viaChain[0]) !== sigOf(via1[0]), JSON.stringify(viaChain.map((r) => r.explore)));
const viaBad = await uso.explore(LIGHT, { cmd: 1, op: 'fork', k: 0, via: [{ op: 'new_init', pick: 99 }] });
expect('via: 足りない解は E0013', viaBad.ok === false && viaBad.code === 'E0013', JSON.stringify(viaBad));
// perm.uso（時相でない）: new config は使える
const permCfg = asList(await uso.explore(perm, { cmd: 0, op: 'new_config', count: 2 }));
expect('perm.uso: new config で別の構造の反例', permCfg.length >= 1 && permCfg[0].status === 'violation' && permCfg[0].explore.op === 'new_config');

if (cliPath) {
  const cliExplore = (file, sub, n, args) => {
    let out;
    try {
      out = execFileSync(cliPath, [sub, file, '--cmd', String(n), ...args, '--json'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
    } catch (e) {
      out = e.stdout; // 反例ありは終了コード 1
    }
    return JSON.parse(out);
  };
  const cases = [
    ['fork 1', { cmd: 1, op: 'fork', k: 1, count: 4 }, ['--fork', '1', '--next', '4'], 'check'],
    ['fork 0', { cmd: 1, op: 'fork', k: 0, count: 3 }, ['--fork', '0', '--next', '3'], 'check'],
    ['new init', { cmd: 1, op: 'new_init', count: 5 }, ['--new', 'init', '--next', '5'], 'check'],
    ['new config', { cmd: 1, op: 'new_config', count: 3 }, ['--new', 'config', '--next', '3'], 'check'],
    ['new trace', { cmd: 1, op: 'new_trace', count: 3 }, ['--new', 'trace', '--next', '3'], 'check'],
    ['new trace --anchor 2', { cmd: 1, op: 'new_trace', anchor: 2, count: 2 }, ['--new', 'trace', '--anchor', '2', '--next', '2'], 'check'],
    ['run: fork 1', { cmd: 0, op: 'fork', k: 1, count: 3 }, ['--fork', '1', '--next', '3'], 'run'],
    ['run: new init（尽きる）', { cmd: 0, op: 'new_init', count: 9 }, ['--new', 'init', '--next', '9'], 'run'],
    ['尽きたとき（order.uso）', { cmd: 3, op: 'new_init' }, ['--new', 'init'], 'run', 'order'],
  ];
  for (const [name, req, args, sub, which] of cases) {
    const mine = await uso.explore(which === 'order' ? order : LIGHT, req);
    const theirs = cliExplore(which === 'order' ? path.join(root, 'examples/order.uso') : lightFile, sub, req.cmd, args);
    const a = JSON.stringify(strip(mine));
    const b = JSON.stringify(strip(theirs));
    expect(`CLI の --json と同じ: ${name}`, a === b, `\nwasm: ${a.slice(0, 300)}\ncli:  ${b.slice(0, 300)}`);
  }
  const permFile = path.join(root, 'examples/perm.uso');
  const orderFile = path.join(root, 'examples/order.uso');
  {
    const mine = await uso.explore(perm, { cmd: 0, op: 'new_config', count: 2 });
    const theirs = cliExplore(permFile, 'check', 0, ['--new', 'config', '--next', '2']);
    expect('CLI の --json と同じ: perm.uso new config', JSON.stringify(strip(mine)) === JSON.stringify(strip(theirs)));
  }
  // 断る: CLI は終了コード 64 と stderr に `[E0010] …`
  for (const [name, specFile, src, req, args] of [
    ['E0010', permFile, perm, { cmd: 0, op: 'fork', k: 0 }, ['--fork', '0']],
    ['E0011', lightFile, LIGHT, { cmd: 1, op: 'fork', k: 5 }, ['--fork', '5']],
    ['E0012', orderFile, order, { cmd: 2, op: 'new_config' }, ['--new', 'config']],
    ['E0013', orderFile, order, { cmd: 0, op: 'new_config' }, ['--new', 'config']],
  ]) {
    const mine = await uso.explore(src, req);
    let stderr = '';
    try {
      execFileSync(cliPath, ['check', specFile, '--cmd', String(req.cmd), ...args, '--json'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
    } catch (e) {
      stderr = String(e.stderr);
    }
    expect(`CLI と同じ診断で断る: ${name}`, mine.ok === false && mine.code === name && stderr.includes(`[${name}]`) && stderr.includes(mine.error.slice(mine.error.indexOf(']') + 2)), `\nwasm: ${mine.error}\ncli: ${stderr}`);
  }
}
fs.rmSync(tmp, { recursive: true, force: true });

// 繰り返し呼んでもメモリが壊れない
for (let i = 0; i < 20; i++) await uso.parse(perm);
expect('繰り返し呼べる', (await uso.parse(perm)).ok === true);

// CLI の --json と同じ形か
if (cliPath) {
  const cli = (sub, file, idx) => {
    let out;
    try {
      out = execFileSync(cliPath, [sub, path.join(root, file), '--cmd', String(idx), '--json'], { encoding: 'utf8' });
    } catch (e) {
      out = e.stdout; // 反例ありは終了コード 1
    }
    return JSON.parse(out);
  };
  for (const [sub, file, idx, mine] of [
    ['check', 'examples/perm.uso', 0, permCheck],
    ['run', 'examples/perm.uso', 1, permRun],
    ['check', 'examples/order.uso', 1, orderCheck],
    ['check', 'examples/order.uso', 0, okCheck],
    ['run', 'examples/order.uso', 3, orderRun],
    ['check', mutexFile, 1, indStep],
    ['check', mutexFile, 2, indOk],
    ['check', mutexFile, 3, indBase],
  ]) {
    const theirs = cli(sub, file, idx);
    const a = JSON.stringify(strip(mine));
    const b = JSON.stringify(strip(theirs));
    expect(`CLI の --json と同じ: ${sub} ${file} #${idx}`, a === b, `\nwasm: ${a.slice(0, 300)}\ncli:  ${b.slice(0, 300)}`);
  }
}

console.log(failed ? `${failed} 件失敗` : 'すべて ok');
process.exit(failed ? 1 : 0);
