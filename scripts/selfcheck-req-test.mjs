#!/usr/bin/env node
// uso800 で uso800 を検査する: 要件の段階（`uso800 hook`・`req check`・`diff`）のモデルに基づくテスト
//
// モデル（selfcheck/requirements/）:
//   hook-stop.uso     … hook の post-tool-use・stop の状態遷移（要件は hook-stop.requirements.md）
//   req-check.uso     … `req check` の診断・終了コード・ok の判定の規則
//   diff-approval.uso … `diff` の risk・needs_approval・終了コードの判定の規則
//
// 突き合わせ:
//   hook … `uso800 simulate` が作った実行（操作の列）を、本物の `uso800 hook` に流す。ファイルを本当に書き換え（.uso は git に
//          コミットして、表明を消すと「要承認」が出る）、issues.json・標準出力・reason が、実行の各状態と一致するか見る。
//          さらに、実装の観測をログにして、`uso800 trace` で仕様に照らす（`conforms` のはず）
//   req  … 仕様の `run --next` で、判定が決まる入力（要件の表の行の組と、仕様の宣言の種類の組）の例を作り、それを実際の
//          `X.requirements.md` と `X.uso` に書き出して `uso800 req check --json` を回す。診断の（番号, ID）の多重集合・終了コード・ok が、
//          例の中の `Result`（仕様の pred で決まったもの）と一致するか見る
//   diff … 同じく `run --next` の例（項目の種類・変更・分類）を、実際の before・after の仕様に書き出して `uso800 diff --json` を回す。
//          項目ごとの risk・needs_approval・終了コードが一致するか見る
//
// 使い方: node scripts/selfcheck-req-test.mjs target/debug/uso800 [--only hook|req|diff|direct] [--hook-count N] [--req-count N] [--diff-count N] [--seed S] [--keep DIR]
// 件数の既定は hook 40・req 150・diff 80（数十秒）。大きくすれば、そのぶん長く確かめる。

import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync, readFileSync, mkdirSync, existsSync, rmSync, unlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const args = process.argv.slice(2);
const bin = args[0] && !args[0].startsWith('--') ? resolve(args[0]) : null;
if (!bin) {
  console.error('使い方: node scripts/selfcheck-req-test.mjs <uso800> [--only hook|req|diff|direct] [--hook-count N] [--req-count N] [--diff-count N] [--seed S] [--keep DIR] [--models DIR]');
  process.exit(64);
}
const opt = (name, dflt) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : dflt;
};
const ONLY = opt('--only', null);
const HOOK_COUNT = Number(opt('--hook-count', 40));
const REQ_COUNT = Number(opt('--req-count', 150));
const DIFF_COUNT = Number(opt('--diff-count', 80));
const SEED = Number(opt('--seed', 20261130));
const KEEP = opt('--keep', null);
const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const MODELS = opt('--models', join(ROOT, 'selfcheck/requirements')); // 仕様を差し替えて、テストが食い違いに気づくかを確かめるときに使う
const MODEL = (n) => join(MODELS, n);

function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const rand = rng(SEED);
const pick = (xs) => xs[Math.floor(rand() * xs.length)];
const chance = (p) => rand() < p;

const work = mkdtempSync(join(tmpdir(), 'uso800-selfreq-'));
if (KEEP) mkdirSync(KEEP, { recursive: true });
let seq = 0;
const fresh = (prefix) => {
  const d = join(work, `${prefix}-${seq++}`);
  mkdirSync(d, { recursive: true });
  return d;
};

function sh(argv, { input, cwd, env } = {}) {
  const r = spawnSync(bin, argv, { encoding: 'utf8', maxBuffer: 1 << 28, input, cwd, env: { ...process.env, ...(env ?? {}) }, timeout: 120000 });
  if (r.error) throw r.error;
  return r;
}
const json = (r) => {
  try {
    return JSON.parse(r.stdout);
  } catch {
    return null;
  }
};
// `run --next N` は、解が 1 つだけのとき配列にならない
const asList = (x) => (Array.isArray(x) ? x : x && x.status === 'sat' ? [x] : x);
const git = (dir, argv) => {
  const r = spawnSync('git', argv, {
    cwd: dir,
    encoding: 'utf8',
    env: { ...process.env, GIT_AUTHOR_NAME: 't', GIT_AUTHOR_EMAIL: 't@t', GIT_COMMITTER_NAME: 't', GIT_COMMITTER_EMAIL: 't@t' },
  });
  if (r.status !== 0) throw new Error(`git ${argv.join(' ')}: ${r.stderr}`);
};

const failures = [];
const ng = (section, msg) => {
  failures.push(`[${section}] ${msg}`);
  if (failures.length <= 40) console.log(`NG: [${section}] ${msg}`);
};
const stat = {};
const bump = (k, n = 1) => {
  stat[k] = (stat[k] ?? 0) + n;
};

// ============================================================ hook ============================================================

const SPEC_NONE = 'sig A {}\nassert P { all a: A | a = a }\n';
const SPEC_APPROVAL = 'sig A {}\n';
const SPEC_ERROR = 'sig A { f: B }\n';
const REQ_HDR = '## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n';
const REQ_CONTENT = {
  None: `${REQ_HDR}| REQ-A-01 | 注文は未払いで始まる | 構造 | init | test t | 注文の状態 |\n`,
  Warning: `${REQ_HDR}| REQ-A-01 | 注文は未払いで始まる | 構造 | init |  | 注文の状態 |\n`,
  Error: `${REQ_HDR}| REQ-A-01 | 注文は未払いで始まる | 構造 | init | test t | x |\n| REQ-A-01 | 別の要件 | 構造 | init | test t | x |\n`,
};
// フレームの警告（E0410）だけが出る .uso
const SPEC_WARNING = "sig A {}\nassert P { all a: A | a = a }\none sig H { var v: lone H }\naction a[x: H] { all y: H | y = x implies y.v' = x }\n";
const SPEC_CONTENT = { None: SPEC_NONE, Warning: SPEC_WARNING, Approval: SPEC_APPROVAL, Error: SPEC_ERROR };

const tupleMap = (rel) => new Map((rel ?? []).map(([a, v]) => [a, v]));
const atomSet = (rel) => new Set((rel ?? []).map((t) => t[t.length - 1]));

// `run` の結果（1 つの実行）を、simulate のケースと同じ形に直す
function caseFromRun(res, id) {
  const t = res.result.trace;
  const atomsById = new Map(t.static.atoms.map((a) => [a.id, a]));
  const nm = (id0) => {
    const a = atomsById.get(id0);
    if (!a) return id0;
    if (a.enum) return a.label;
    if (a.sig === 'Hook') return 'Hook';
    return a.id;
  };
  const key = (r) => r.name;
  let cur = new Map(t.states[0].relations.map((r) => [key(r), r.tuples.map((x) => x.map(nm))]));
  const snap = () => Object.fromEntries([...cur].map(([k, v]) => [k, v.map((x) => [...x])]));
  const states = [snap()];
  const actions = [];
  for (const st of t.states.slice(1)) {
    for (const ch of st.changes ?? []) {
      let v = cur.get(ch.relation) ?? [];
      const eq = (a, b) => a.join() === b.join();
      v = v.filter((x) => !ch.removed.some((y) => eq(x, y.map(nm))));
      for (const y of ch.added) v.push(y.map(nm));
      cur.set(ch.relation, v);
    }
    states.push(snap());
    const args = {};
    for (const [k, v] of Object.entries(st.action.args)) args[k] = nm(v[0]);
    actions.push({ name: st.action.name, args });
  }
  const sigs = {};
  for (const a of t.static.atoms) {
    if (a.sig === 'File') {
      (sigs.File ??= []).push(a.id);
      for (const s of a.in ?? []) (sigs[s] ??= []).push(a.id);
    }
  }
  return { id, sigs, states, actions };
}

const TARGETED = [
  'eventually (Hook.out = Block and some f: File | f.worst = Approval) and eventually (Hook.out = Silent and Hook.input = On and blocking)',
  'eventually (Hook.out = Block and #Hook.listed = 2)',
  'eventually (Hook.out = Block and eventually (Hook.fresh = On and eventually (Hook.out = Block)))',
  'eventually (some f: File | f.present = Off and f.worst = Error and eventually (Hook.out = Silent and Hook.input = Off))',
  'eventually (Hook.post = ContextAndSystem and eventually (Hook.post = Quiet and eventually Hook.out = Silent))',
  'eventually (Hook.out = Block and eventually (some f: File | f.worst = None and eventually (Hook.fresh = On and eventually Hook.out = Silent)))',
];

function hookSection() {
  const S = 'hook';
  const spec = MODEL('hook-stop.uso');
  const cases = [];
  const BATCH = 20;
  for (let b = 0; cases.length < HOOK_COUNT; b++) {
    const out = join(work, `hook-sim-${b}.json`);
    const r = sh(['simulate', spec, '--runs', String(BATCH), '--steps', '14', '--seed', String(SEED % 100000 + b), '--scope', '3', '--cases', out, '--json']);
    if (!existsSync(out)) {
      ng(S, `simulate が失敗（終了 ${r.status}）: ${r.stdout.slice(0, 200)}${r.stderr.slice(0, 200)}`);
      return;
    }
    cases.push(...JSON.parse(readFileSync(out, 'utf8')).cases);
  }
  cases.length = HOOK_COUNT;
  // 狙った実行（run で作る）: 止める・要承認・ファイルが消える・新しい依頼のあとの再停止などを必ず通す
  const tp = join(work, 'hook-targeted.uso');
  writeFileSync(tp, readFileSync(spec, 'utf8') + TARGETED.map((f, i) => `run Target${i} { ${f} } for 3 File, 12 steps\n`).join(''));
  const per = Math.max(3, Math.ceil(HOOK_COUNT / 8));
  const nTarget = readFileSync(tp, 'utf8').match(/^run Target/gm).length;
  for (let k = 0; k < nTarget; k++) {
    const r = sh(['run', tp, '--cmd', `Target${k}`, '--next', String(per), '--json']);
    const arr = asList(json(r));
    if (!Array.isArray(arr)) {
      ng(S, `Target${k}: run が結果を返さない（終了 ${r.status}）`);
      continue;
    }
    arr.forEach((res, j) => {
      if (res.status !== 'sat') return;
      cases.push(caseFromRun(res, `target${k}-${j}`));
    });
  }
  for (const c of cases) runHookCase(S, c);
}

function runHookCase(S, c) {
  const dir = fresh('hook');
  const files = c.sigs?.File ?? [];
  const specFiles = new Set(c.sigs?.SpecFile ?? []);
  const name = new Map(files.map((a, k) => [a, specFiles.has(a) ? `s${k}.uso` : `r${k}.requirements.md`]));
  const abs = (a) => join(dir, name.get(a));
  const write = (a, w) => writeFileSync(abs(a), specFiles.has(a) ? SPEC_CONTENT[w] : REQ_CONTENT[w]);
  git(dir, ['init', '-q']);
  for (const a of files) write(a, 'None');
  git(dir, ['add', '-A']);
  git(dir, ['commit', '-q', '--allow-empty', '-m', 'init']);

  const tag = `${c.id}`;
  const obsStates = [];
  // 実装の観測（ログ）。先頭は仕様の初期状態と同じ
  const readIssues = () => {
    const p = join(dir, '.uso800/issues.json');
    if (!existsSync(p)) return {};
    return JSON.parse(readFileSync(p, 'utf8')).files ?? {};
  };
  const worstOf = (issues) => {
    if (!issues || issues.length === 0) return 'None';
    const sevs = issues.map((i) => i.severity);
    if (sevs.includes('approval')) return 'Approval';
    if (sevs.includes('error')) return 'Error';
    return 'Warning';
  };
  const snapshot = (st0, patch) => {
    // 状態の観測。issues.json と ファイルの有無から作る
    const iss = readIssues();
    const worst = files.map((a) => [a, worstOf(iss[name.get(a)])]);
    const present = files.map((a) => [a, existsSync(abs(a)) ? 'On' : 'Off']);
    return {
      worst,
      present,
      active: [['Hook', patch.active]],
      input: [['Hook', patch.input]],
      out: [['Hook', patch.out]],
      post: [['Hook', patch.post]],
      listed: patch.listed.map((a) => ['Hook', a]),
      fresh: [['Hook', patch.fresh]],
      edited: (patch.edited ?? []).map((a) => ['Hook', a]),
    };
  };
  const model = (i) => {
    const s = c.states[i];
    return {
      worst: tupleMap(s.worst),
      present: tupleMap(s.present),
      active: s.active[0][1],
      input: s.input[0][1],
      out: s.out[0][1],
      post: s.post[0][1],
      listed: new Set((s.listed ?? []).map((t) => t[t.length - 1])),
      fresh: s.fresh[0][1],
      edited: new Set((s.edited ?? []).map((t) => t[t.length - 1])),
    };
  };
  // 初期状態の観測
  let cur = { active: 'Off', input: 'Off', out: 'Idle', post: 'NoPost', listed: [], fresh: 'Off' };
  obsStates.push(snapshot(null, cur));

  for (let i = 0; i < c.actions.length; i++) {
    const act = c.actions[i];
    const pre = model(i);
    const post = model(i + 1);
    let obs;
    if (act.name === 'edit') {
      const a = act.args.f;
      write(a, act.args.w);
      const r = sh(['hook', 'post-tool-use'], { input: JSON.stringify({ tool_input: { file_path: abs(a) }, cwd: dir }) });
      if (r.status !== 0) ng(S, `${tag} 手順 ${i}: post-tool-use の終了コードが ${r.status}`);
      const o = r.stdout.trim() ? JSON.parse(r.stdout) : null;
      const hasCtx = !!o?.hookSpecificOutput?.additionalContext;
      const hasSys = !!o?.systemMessage;
      const p = !o ? 'Quiet' : hasSys ? 'ContextAndSystem' : hasCtx ? 'Context' : 'Quiet';
      obs = { active: pre.active, input: pre.input, out: 'Idle', post: p, listed: [], fresh: 'Off', edited: [a] };
      bump(`hook.edit.${act.args.w}`);
    } else if (act.name === 'removeFile') {
      unlinkSync(abs(act.args.f));
      obs = { active: pre.active, input: pre.input, out: 'Idle', post: 'NoPost', listed: [], fresh: 'Off' };
      bump('hook.remove');
    } else if (act.name === 'restoreFile') {
      const a = act.args.f;
      write(a, pre.worst.get(a) ?? 'None');
      obs = { active: pre.active, input: pre.input, out: 'Idle', post: 'NoPost', listed: [], fresh: 'Off' };
      bump('hook.restore');
    } else if (act.name === 'stop') {
      const r = sh(['hook', 'stop'], { input: JSON.stringify({ cwd: dir, stop_hook_active: pre.active === 'On' }) });
      if (r.status !== 0) ng(S, `${tag} 手順 ${i}: stop の終了コードが ${r.status}`);
      let out = 'Silent';
      let listed = [];
      if (r.stdout.trim()) {
        const o = JSON.parse(r.stdout);
        if (o.decision === 'block') {
          out = 'Block';
          const keys = [...String(o.reason).matchAll(/^- \[[^\]]+\] (\S+?):\d+ /gm)].map((m) => m[1]);
          listed = files.filter((a) => keys.includes(name.get(a)));
          if (keys.length !== new Set(keys).size) ng(S, `${tag} 手順 ${i}: reason に同じファイルが重なって並ぶ: ${o.reason}`);
        } else out = `Other:${r.stdout.trim().slice(0, 80)}`;
      }
      // 環境の決まり: block を出したら、Claude Code は次から stop_hook_active を true にする
      obs = { active: out === 'Block' ? 'On' : pre.active, input: pre.active, out, post: 'NoPost', listed, fresh: 'Off' };
      bump(`hook.stop.${out}${pre.active === 'On' ? '.active' : ''}`);
    } else if (act.name === 'newPrompt') {
      obs = { active: 'Off', input: pre.input, out: 'Idle', post: 'NoPost', listed: [], fresh: 'On' };
      bump('hook.newPrompt');
    } else {
      ng(S, `${tag}: 知らない操作 ${act.name}`);
      continue;
    }
    const st = snapshot(null, obs);
    obsStates.push(st);
    // 実装の観測と、仕様の状態 i+1 の突き合わせ
    for (const a of files) {
      const w = st.worst.find((x) => x[0] === a)[1];
      const want = post.worst.get(a) ?? 'None';
      if (w !== want) ng(S, `${tag} 手順 ${i} ${act.name}: ${name.get(a)} の重さが ${w}（仕様は ${want}）`);
      const pr = existsSync(abs(a)) ? 'On' : 'Off';
      if (pr !== (post.present.get(a) ?? 'Off')) ng(S, `${tag} 手順 ${i}: ${name.get(a)} の有無 ${pr}（仕様は ${post.present.get(a)}）`);
    }
    if (act.name === 'edit' && [...post.edited].join() !== act.args.f) ng(S, `${tag} 手順 ${i}: 仕様の edited が ${[...post.edited]}`);
    if (act.name === 'edit' && obs.post !== post.post) ng(S, `${tag} 手順 ${i} edit(${act.args.w}): post-tool-use の出力 ${obs.post}（仕様は ${post.post}）`);
    if (act.name === 'stop') {
      if (obs.out !== post.out) ng(S, `${tag} 手順 ${i} stop(active=${pre.active}): 出力 ${obs.out}（仕様は ${post.out}）`);
      const a1 = [...obs.listed].sort().join();
      const a2 = [...post.listed].sort().join();
      if (a1 !== a2) ng(S, `${tag} 手順 ${i} stop: reason に並んだファイル [${a1}]（仕様は [${a2}]）`);
    }
  }

  // 実装の観測のログを、仕様に照らす
  const log = { states: obsStates, actions: c.actions };
  if (c.sigs) log.sigs = c.sigs;
  if (c.static) log.static = c.static;
  const lp = join(dir, 'obs-log.json');
  writeFileSync(lp, JSON.stringify(log));
  const tr = json(sh(['trace', MODEL('hook-stop.uso'), lp, '--json']));
  if (!tr || tr.status !== 'conforms') ng(S, `${tag}: 実装の観測のログが仕様に合わない（trace: ${tr?.status} ${JSON.stringify(tr?.result?.divergence ?? tr?.diagnostics ?? '').slice(0, 300)}）`);
  else bump('hook.trace_conforms');
  bump('hook.cases');
  bump('hook.steps', c.actions.length);
  if (KEEP && failures.length) writeFileSync(join(KEEP, `hook-${c.id}.json`), JSON.stringify(log));
}

if (!ONLY || ONLY === 'hook') hookSection();
// ============================================================ req check ============================================================

// `run --next` の結果（1 つの例）から、静的な関係を取り出す
function staticRels(res) {
  const t = res.result.instance;
  const atoms = new Map(t.atoms.map((a) => [a.id, a]));
  const nm = (x) => {
    const a = atoms.get(x);
    return a?.enum ? a.label : x;
  };
  const rels = new Map(t.relations.map((r) => [r.name, r.tuples.map((u) => u.map(nm))]));
  return {
    atoms: t.atoms,
    get: (n) => rels.get(n) ?? [],
    // 持ち主 → 値の一覧
    map: (n) => {
      const m = new Map();
      for (const [a, ...vs] of rels.get(n) ?? []) {
        if (!m.has(a)) m.set(a, []);
        m.get(a).push(...vs);
      }
      return m;
    },
  };
}

const KIND_JA = { Structure: '構造', Operation: '操作', Safety: '安全性', Liveness: '活性', Assumption: '仮定' };
const ANY_BASE = 'sig Base { var v: lone Base }\n';

function declSource(k, dk) {
  switch (dk) {
    case 'KSig': return { name: `Sig${k}`, text: `sig Sig${k} {}\n` };
    case 'KPred': return { name: `p${k}`, text: `pred p${k} { some Base }\n` };
    case 'KInvariant': return { name: `i${k}`, text: `invariant i${k} { all b: Base | lone b.v }\n` };
    case 'KInit': return { name: 'init', text: 'init { no Base.v }\n' };
    case 'KAction': return { name: `a${k}`, text: `action a${k}[b: Base] { b.v' = b.v }\n` };
    case 'KFairAction': return { name: `fa${k}`, text: `fair action fa${k}[b: Base] { b.v' = b.v }\n` };
    case 'KAssert': return { name: `as${k}`, text: `assert as${k} { all b: Base | b.v = b.v }\n` };
    case 'KFun': return { name: `fn${k}`, text: `fun fn${k}: set Base { Base }\n` };
  }
  throw new Error(dk);
}

const LITERALS = [
  'some r: Req | r.kind = Liveness',
  'some r: Req | r.kind = Operation',
  'some r: Req | r.kind = Assumption',
  'some r: Req | r.kind = Structure',
  'some r: Req | r.draft = On',
  'some r: Req | r.vague = On',
  'some r: Req | r.badShape = On',
  'some r: Req | r.dupId = On',
  'some r: Req | r.badSpec = On',
  'some r: Req | r.badExample = On',
  'some r: Req | r.hasExample = Off',
  'some r: Req | r.observe = Off',
  'some r: Req | some r.fairs',
  'some Result.e1004', 'some Result.e1005', 'some Result.e1006', 'some Result.e1007',
  'some Result.e1008', 'some Result.e1010', 'some Result.e1011',
  'Env.specValid = Off', 'Env.tableOk = Off', 'Env.specValid = On', 'Env.tableOk = On',
  'Result.exit = One', 'Result.exit = Zero', 'Result.exit = Two',
  'no Decl', 'some d: Decl | d.dkind = KFairAction', 'some d: Decl | d.dkind = KAssert',
  'some r: Req | #r.specs > 1',
];

function reqSection() {
  const S = 'req';
  const model = readFileSync(MODEL('req-check.uso'), 'utf8');
  const per = 4;
  const nRuns = Math.ceil(REQ_COUNT / per);
  const cmds = [];
  for (let i = 0; i < nRuns; i++) {
    const lits = [];
    if (chance(0.8)) lits.push('Env.tableOk = On and some Req');
    if (chance(0.75)) lits.push('Env.specValid = On');
    if (chance(0.3)) lits.push('Result.exit = Zero');
    const n = Math.floor(rand() * 4);
    for (let j = 0; j < n; j++) lits.push(pick(LITERALS));
    const nreq = Math.floor(rand() * 5);
    const ndecl = Math.floor(rand() * 6);
    cmds.push(`run Gen${i} { ${lits.length ? lits.map((l) => `(${l})`).join(' and ') : 'some univ'} } for ${nreq} Req, ${ndecl} Decl\n`);
  }
  const gp = join(work, 'req-gen.uso');
  writeFileSync(gp, model + cmds.join(''));
  let done = 0;
  for (let i = 0; i < nRuns; i++) {
    const r = sh(['run', gp, '--cmd', `Gen${i}`, '--next', String(per), '--json']);
    const arr = asList(json(r));
    if (!Array.isArray(arr)) {
      if (arr?.status === 'unsat') bump('req.gen_unsat');
      else ng(S, `Gen${i}: run が結果を返さない（終了 ${r.status}）${JSON.stringify({ status: arr?.status, d: arr?.diagnostics }).slice(0, 400)}`);
      continue;
    }
    arr.forEach((res, j) => {
      if (res.status !== 'sat') {
        bump('req.gen_unsat');
        return;
      }
      runReqInstance(S, `Gen${i}.${j}`, staticRels(res));
      done++;
    });
  }
  bump('req.instances', done);
}

function runReqInstance(S, tag, inst) {
  const atoms = inst.atoms;
  const reqs = atoms.filter((a) => a.sig === 'Req').map((a) => a.id);
  const decls = atoms.filter((a) => a.sig === 'Decl').map((a) => a.id);
  const one = (n, a, d) => inst.map(n).get(a)?.[0] ?? d;
  const set = (n, a) => inst.map(n).get(a) ?? [];
  const env = atoms.find((a) => a.sig === 'Env').id;
  const result = atoms.find((a) => a.sig === 'Result').id;
  const tableOk = one('tableOk', env) === 'On';
  const specValid = one('specValid', env) === 'On';

  // 仕様（X.uso）
  const dk = new Map(decls.map((d) => [d, one('dkind', d)]));
  const dsrc = new Map();
  let spec = ANY_BASE;
  decls.forEach((d, k) => {
    const x = declSource(k, dk.get(d));
    dsrc.set(d, x);
    if (!(x.name === 'init' && spec.includes('init {'))) spec += x.text;
  });
  spec += 'test expect {\n  t0: { some univ } is sat\n}\n';
  if (!specValid) spec += 'sig Zed { z: Missing }\n';

  // 行の順: 重なる ID の行は、相手の行のあとに置く
  const flag = (n, r) => one(n, r) === 'On';
  const ordered = [...reqs.filter((r) => !flag('dupId', r)), ...reqs.filter((r) => flag('dupId', r))];
  const idOf = new Map();
  let firstNormal = null;
  ordered.forEach((r, k) => {
    if (flag('badShape', r)) idOf.set(r, `NOID-${k}`);
    else if (flag('dupId', r)) idOf.set(r, idOf.get(firstNormal));
    else {
      idOf.set(r, `REQ-T-${k}`);
      firstNormal ??= r;
    }
  });
  let table = tableOk ? '## 要件\n\n' : '## 一覧\n\n';
  table += '| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n';
  for (const r of ordered) {
    const items = [];
    for (const d of set('specs', r)) items.push(dsrc.get(d).name);
    for (const d of set('fairs', r)) items.push(`fair ${dsrc.get(d).name}`);
    if (flag('badSpec', r)) items.push('Nope');
    const ex = [];
    if (flag('hasExample', r)) ex.push(flag('badExample', r) ? 'test Missing' : 'test t0');
    const text = `${flag('draft', r) ? '[案] ' : ''}注文は${flag('vague', r) ? '適切に' : ''}未払いで始まる`;
    table += `| ${idOf.get(r)} | ${text} | ${KIND_JA[one('kind', r)]} | ${items.join(', ')} | ${ex.join(', ')} | ${flag('observe', r) ? '注文の状態' : ''} |\n`;
  }
  const dir = fresh('req');
  const sp = join(dir, 'x.uso');
  const rp = join(dir, 'x.requirements.md');
  writeFileSync(sp, spec);
  writeFileSync(rp, table);

  // 仕様（モデル）が言う診断
  const want = [];
  const add = (code, id) => want.push(`${code} ${id}`);
  if (one('e1001', result) === 'On') add('E1001', '-');
  for (const code of ['E1002', 'E1003', 'E1004', 'E1005', 'E1006', 'E1008', 'E1009', 'E1010', 'E1011']) {
    for (const r of set(code.toLowerCase(), result)) add(code, code === 'E1002' ? '*' : idOf.get(r));
  }
  for (const d of set('e1007', result)) add('E1007', dsrc.get(d).name);
  const wantExit = { Zero: 0, One: 1, Two: 2 }[one('exit', result)];
  const wantOk = one('ok', result) === 'On';

  const run = sh(['req', 'check', rp, sp, '--json']);
  const j = json(run);
  if (!j) {
    ng(S, `${tag}: req check の出力が JSON でない（終了 ${run.status}）: ${run.stdout.slice(0, 200)}${run.stderr.slice(0, 200)}`);
    return;
  }
  const got = (j.issues ?? []).map((i) => {
    if (i.code === 'E1002') return `E1002 *`;
    if (i.code === 'E1007') return `E1007 ${(i.message.match(/\bas\d+\b/) ?? ['?'])[0]}`;
    return `${i.code} ${i.id ?? '-'}`;
  });
  // E1004 は、本物は名前（項目）ごとに 1 件。仕様は行ごとに「ある」だけを言うので、行ごとにまとめて比べる
  const norm = (xs) => [...xs.filter((x) => !x.startsWith('E1004 ')), ...new Set(xs.filter((x) => x.startsWith('E1004 ')))].sort();
  const a = norm(want).join(' | ');
  const b = norm(got).join(' | ');
  const keep = () => {
    if (KEEP) {
      writeFileSync(join(KEEP, `req-${tag}.x.uso`), spec);
      writeFileSync(join(KEEP, `req-${tag}.x.requirements.md`), table);
    }
  };
  if (a !== b) {
    ng(S, `${tag}: 診断が違う。仕様: [${a}] 本物: [${b}]\n${table}${spec}`);
    keep();
  }
  if (run.status !== wantExit) {
    ng(S, `${tag}: 終了コード ${run.status}（仕様は ${wantExit}）`);
    keep();
  }
  if (j.ok !== wantOk) {
    ng(S, `${tag}: ok=${j.ok}（仕様は ${wantOk}）`);
    keep();
  }
  bump('req.rows', reqs.length);
  bump(`req.exit${run.status}`);
  for (const w of want) bump(`req.diag.${w.split(' ')[0]}`);
}

if (!ONLY || ONLY === 'req') reqSection();

// ============================================================ diff ============================================================

const BODY = {
  // [before, after]（S は項目ごとの sig）。after ⇒ before だけ = stronger
  Stronger: ['all s: S | lone s.w', 'all s: S | no s.w'],
  Weaker: ['all s: S | no s.w', 'all s: S | lone s.w'],
  Incomparable: ['some S', 'no S'],
  SameInScope: ['all s: S | s.w = s.w', 'all s: S | s.w in s.w'],
  Unclassified: ['some S', 'no S'],
};
const FAIR_WORDS = {
  // [before, after] の宣言の頭
  Stronger: ['fair action', 'strong fair action'],
  Weaker: ['strong fair action', 'fair action'],
  Incomparable: ['strong fair any action', 'fair action'],
};
const CLASS_WORD = { Stronger: 'stronger', Weaker: 'weaker', Incomparable: 'incomparable', Unclassified: 'unclassified', SameInScope: 'same_in_scope' };
const DIFF_LITERALS = [
  'some i: Item | i.kind = KAssert and i.change = Removed',
  'some i: Item | i.kind = KAssert and i.change = Changed',
  'some i: Item | i.kind = KAssert and i.class = Weaker',
  'some i: Item | i.kind = KAssert and i.class = Incomparable',
  'some i: Item | i.kind = KAssert and i.class = Stronger',
  'some i: Item | i.kind = KAssert and i.class = SameInScope',
  'some i: Item | i.kind = KAssert and i.class = Unclassified',
  'some i: Item | i.kind = KInvariant and i.change = Added',
  'some i: Item | i.kind = KInvariant and i.class = Stronger',
  'some i: Item | i.kind = KInvariant and i.class = Weaker',
  'some i: Item | i.kind = KInvariant and i.class = Incomparable',
  'some i: Item | i.kind = KInvariant and i.change = Removed',
  'some i: Item | i.kind = KInit and i.change = Added',
  'some i: Item | i.kind = KInit and i.change = Changed',
  'some i: Item | i.kind = KFair and i.change = Added',
  'some i: Item | i.kind = KFair and i.change = Removed',
  'some i: Item | i.kind = KFair and i.class = Stronger',
  'some i: Item | i.kind = KFair and i.class = Weaker',
  'some i: Item | i.kind = KFair and i.class = Incomparable',
  'Report.structChanged = Yes',
  'Report.structChanged = No',
  'Report.exit = Zero',
  'Report.exit = One',
  'all i: Item | i.kind = KAssert',
];

function diffSection() {
  const S = 'diff';
  const model = readFileSync(MODEL('diff-approval.uso'), 'utf8');
  const per = 4;
  const nRuns = Math.ceil(DIFF_COUNT / per);
  const cmds = [];
  for (let i = 0; i < nRuns; i++) {
    const lits = [];
    // 宣言が変わっていないのに分類できない（検査が最後までできないなど）入力は、作り方がないので外す
    lits.push('(Report.structChanged = No implies (no i: Item | i.class = Unclassified))');
    if (chance(0.3)) lits.push('Report.exit = Zero');
    const n = 1 + Math.floor(rand() * 3);
    for (let j = 0; j < n; j++) lits.push(pick(DIFF_LITERALS));
    const nitem = 1 + Math.floor(rand() * 5);
    cmds.push(`run Gen${i} { ${lits.map((l) => `(${l})`).join(' and ')} } for ${nitem} Item\n`);
  }
  const gp = join(work, 'diff-gen.uso');
  writeFileSync(gp, model + cmds.join(''));
  let done = 0;
  for (let i = 0; i < nRuns; i++) {
    const r = sh(['run', gp, '--cmd', `Gen${i}`, '--next', String(per), '--json']);
    const arr = asList(json(r));
    if (!Array.isArray(arr)) {
      if (arr?.status === 'unsat') bump('diff.gen_unsat');
      else ng(S, `Gen${i}: run が結果を返さない（終了 ${r.status}）${JSON.stringify({ status: arr?.status, d: arr?.diagnostics }).slice(0, 400)}`);
      continue;
    }
    arr.forEach((res, j) => {
      if (res.status !== 'sat') {
        bump('diff.gen_unsat');
        return;
      }
      runDiffInstance(S, `Gen${i}.${j}`, staticRels(res));
      done++;
    });
  }
  bump('diff.instances', done);
}

function runDiffInstance(S, tag, inst) {
  const items = inst.atoms.filter((a) => a.sig === 'Item').map((a) => a.id);
  const rep = inst.atoms.find((a) => a.sig === 'Report').id;
  const one = (n, a, d) => inst.map(n).get(a)?.[0] ?? d;
  const reported = new Set(inst.map('items').get(rep) ?? []);
  const structChanged = one('structChanged', rep) === 'Yes';
  const hasFair = items.some((i) => one('kind', i) === 'KFair');
  let pre = hasFair ? 'sig Base { var v: lone Base }\n' : '';
  pre += 'sig Unch { w: set Unch }\nassert U0 { some univ }\n';
  let before = pre;
  let after = pre;
  const names = new Map();
  items.forEach((it, k) => {
    const kind = one('kind', it);
    const change = one('change', it);
    const cls = one('class', it);
    if (kind === 'KFair') {
      const nm = `fa${k}`;
      names.set(it, nm);
      const decl = (head) => `${head} ${nm}[b: Base] { b.v' = b.v }\n`;
      if (change === 'Added') {
        before += decl('action');
        after += decl('fair action');
      } else if (change === 'Removed') {
        before += decl('fair action');
        after += decl('action');
      } else {
        before += decl(FAIR_WORDS[cls][0]);
        after += decl(FAIR_WORDS[cls][1]);
      }
      return;
    }
    const sg = `sig S${k} { w: set S${k} }\n`;
    before += sg;
    after += sg;
    const bodies = change === 'Changed' ? BODY[cls] : ['some S', 'some S'];
    const withS = (b) => b.replaceAll(/\bS\b/g, `S${k}`);
    const mk = (b) => {
      const body = withS(b);
      if (kind === 'KAssert') return { name: `A${k}`, text: `assert A${k} { ${body} }\n` };
      if (kind === 'KInvariant') return { name: `I${k}`, text: `invariant I${k} { ${body} }\n` };
      return { name: 'init', text: `init { ${body} }\n` };
    };
    const bd = mk(bodies[0]);
    const ad = mk(bodies[1]);
    names.set(it, bd.name);
    if (change !== 'Added') before += bd.text;
    if (change !== 'Removed') after += ad.text;
  });
  if (structChanged) after += 'sig Extra {}\n';
  const dir = fresh('diff');
  const bp = join(dir, 'before.uso');
  const ap = join(dir, 'after.uso');
  writeFileSync(bp, before);
  writeFileSync(ap, after);
  const run = sh(['diff', bp, ap, '--json']);
  const j = json(run);
  const dump = () => `\n--- before\n${before}--- after\n${after}`;
  if (!j || j.ok === false) {
    ng(S, `${tag}: diff が読めない（終了 ${run.status}）: ${(run.stdout + run.stderr).slice(0, 300)}${dump()}`);
    return;
  }
  const real = new Map(j.items.map((x) => [`${x.kind} ${x.name}`, x]));
  const RISK = { AssertionRemoved: 'assertion_removed', AssertionWeakened: 'assertion_weakened', AssertionUnclassified: 'assertion_unclassified', AssumptionAdded: 'assumption_added', AssumptionStrengthened: 'assumption_strengthened' };
  const KINDW = { KAssert: 'assert', KInvariant: 'invariant', KInit: 'init', KFair: 'fair' };
  let bad = false;
  for (const it of items) {
    const kind = KINDW[one('kind', it)];
    const x = real.get(`${kind} ${names.get(it)}`);
    if (!x) {
      ng(S, `${tag}: 項目 ${kind} ${names.get(it)} が diff に出ない${dump()}`);
      bad = true;
      continue;
    }
    const change = one('change', it).toLowerCase();
    if (x.change !== change) {
      ng(S, `${tag}: ${kind} ${names.get(it)} の change ${x.change}（仕様は ${change}）${dump()}`);
      bad = true;
    }
    const cls = one('class', it, null);
    const wantCls = cls ? CLASS_WORD[cls] : null;
    if ((x.classification ?? null) !== wantCls) {
      ng(S, `${tag}: ${kind} ${names.get(it)} の分類 ${x.classification}（仕様は ${wantCls}）${dump()}`);
      bad = true;
    }
    const wantRisk = one('risk', it, null);
    const w = wantRisk ? RISK[wantRisk] : null;
    if ((x.risk ?? null) !== w) {
      ng(S, `${tag}: ${kind} ${names.get(it)} の risk ${x.risk}（仕様は ${w}）${dump()}`);
      bad = true;
    }
    bump(`diff.${kind}.${change}${cls ? '.' + cls : ''}`);
  }
  if (j.items.length !== items.length) {
    ng(S, `${tag}: 項目が ${j.items.length} 件（仕様は ${items.length} 件）: ${j.items.map((x) => `${x.kind} ${x.name} ${x.change}`).join(', ')}${dump()}`);
    bad = true;
  }
  const wantNeeds = one('needsApproval', rep) === 'Yes';
  if (j.summary.needs_approval !== wantNeeds) {
    ng(S, `${tag}: needs_approval=${j.summary.needs_approval}（仕様は ${wantNeeds}）${dump()}`);
    bad = true;
  }
  const wantExit = one('exit', rep) === 'One' ? 1 : 0;
  if (run.status !== wantExit) {
    ng(S, `${tag}: 終了コード ${run.status}（仕様は ${wantExit}）${dump()}`);
    bad = true;
  }
  if (bad && KEEP) {
    writeFileSync(join(KEEP, `diff-${tag}.before.uso`), before);
    writeFileSync(join(KEEP, `diff-${tag}.after.uso`), after);
  }
  void reported;
  bump(`diff.exit${run.status}`);
}

if (!ONLY || ONLY === 'diff') diffSection();

// ============================================================ 個別の確かめ（モデルの外） ============================================================

function directSection() {
  const S = 'direct';
  // 1. .uso を編集すると、対の要件ファイルの分も置き換わる。要件ファイルを編集したときは、その分だけ
  {
    const dir = fresh('direct');
    git(dir, ['init', '-q']);
    writeFileSync(join(dir, 'x.uso'), SPEC_NONE);
    writeFileSync(join(dir, 'x.requirements.md'), `${REQ_HDR}| REQ-A-01 | 注文は未払いで始まる | 構造 | Nope | test t0 | x |\n`);
    const r = sh(['hook', 'post-tool-use'], { input: JSON.stringify({ tool_input: { file_path: join(dir, 'x.uso') }, cwd: dir }) });
    const o = r.stdout.trim() ? JSON.parse(r.stdout) : null;
    const iss = JSON.parse(readFileSync(join(dir, '.uso800/issues.json'), 'utf8')).files;
    if (r.status !== 0) ng(S, `対の要件ファイル: 終了コード ${r.status}`);
    if (!iss['x.requirements.md']?.some((i) => i.code === 'E1004' && i.severity === 'error')) ng(S, `.uso の編集で、対の要件ファイルの E1004 が issues.json に入らない: ${JSON.stringify(iss)}`);
    if (!o?.hookSpecificOutput?.additionalContext?.includes('E1004')) ng(S, '.uso の編集の出力に、対の要件ファイルの E1004 がない');
    // 要件ファイルだけ直して編集 → その分だけ消える
    writeFileSync(join(dir, 'x.requirements.md'), REQ_CONTENT.None.replace('init | test t', 'A | '));
    sh(['hook', 'post-tool-use'], { input: JSON.stringify({ tool_input: { file_path: join(dir, 'x.requirements.md') }, cwd: dir }) });
    const iss2 = JSON.parse(readFileSync(join(dir, '.uso800/issues.json'), 'utf8')).files;
    if ((iss2['x.requirements.md'] ?? []).some((i) => i.severity === 'error')) ng(S, `要件ファイルを直しても issues.json にエラーが残る: ${JSON.stringify(iss2)}`);
    bump('direct.sibling');
  }
  // 2. reason は 30 件まで、残りは「ほか N 件」
  {
    const dir = fresh('direct');
    mkdirSync(join(dir, '.uso800'));
    writeFileSync(join(dir, 'a.uso'), SPEC_NONE);
    const issues = Array.from({ length: 35 }, (_, k) => ({ code: 'E0001', severity: 'error', line: k + 1, message: `m${k}` }));
    writeFileSync(join(dir, '.uso800/issues.json'), JSON.stringify({ schema_version: '0.1', files: { 'a.uso': issues } }));
    const r = sh(['hook', 'stop'], { input: JSON.stringify({ cwd: dir, stop_hook_active: false }) });
    const o = JSON.parse(r.stdout);
    const lines = o.reason.split('\n').filter((l) => l.startsWith('- ['));
    if (lines.length !== 30 || !o.reason.includes('ほか 5 件')) ng(S, `35 件のとき、reason が 30 件 + ほか 5 件でない（${lines.length} 行）`);
    bump('direct.limit30');
  }
  // 3. 壊れた入力・知らないサブコマンドでも、終了コード 0 で何も出さない
  for (const [sub, input] of [['stop', 'これは JSON ではない'], ['post-tool-use', '{'], ['stop', '{}'], ['post-tool-use', '{"tool_input":{"file_path":"/nonexistent/x.uso"}}'], ['bogus', '{}'], ['stop', '']]) {
    const r = sh(['hook', sub], { input, cwd: fresh('direct') });
    if (r.status !== 0 || r.stdout.trim() !== '') ng(S, `hook ${sub} に ${JSON.stringify(input)}: 終了 ${r.status}・出力 ${JSON.stringify(r.stdout)}`);
    bump('direct.hook_garbage');
  }
  // 4. 行が E1002 だけの表は、E1001 にならない（行はある）。行が 0 件の表は E1001
  {
    const dir = fresh('direct');
    writeFileSync(join(dir, 'x.uso'), SPEC_NONE);
    writeFileSync(join(dir, 'x.requirements.md'), `${REQ_HDR}| bad | 注文 | 構造 | A | | |\n`);
    const j = json(sh(['req', 'check', join(dir, 'x.requirements.md'), '--json']));
    const codes = (j?.issues ?? []).map((i) => i.code);
    if (!codes.includes('E1002') || codes.includes('E1001')) ng(S, `E1002 だけの表: ${codes}`);
    writeFileSync(join(dir, 'y.requirements.md'), REQ_HDR);
    writeFileSync(join(dir, 'y.uso'), SPEC_NONE);
    const j2 = json(sh(['req', 'check', join(dir, 'y.requirements.md'), '--json']));
    if (!(j2?.issues ?? []).some((i) => i.code === 'E1001')) ng(S, '行が 0 件の表が E1001 にならない');
    bump('direct.table');
  }
  // 5. `fair 名前` の名前が操作でない（sig など）ときは E1004（requirements.md の 8.2。直す前は E1005 だった。selfcheck.md の 4.7 の S1）
  {
    const dir = fresh('direct');
    writeFileSync(join(dir, 'x.uso'), `sig Base { var v: lone Base }\nsig Sig0 {}\ninit { no Base.v }\n`);
    writeFileSync(join(dir, 'x.requirements.md'), `${REQ_HDR}| REQ-A-01 | 倉庫は出荷を放っておかない | 仮定 | fair Sig0 | | |\n`);
    const j = json(sh(['req', 'check', join(dir, 'x.requirements.md'), '--json']));
    const codes = (j?.issues ?? []).filter((i) => i.severity === 'error').map((i) => i.code);
    if (codes.includes('E1004') && !codes.includes('E1005')) bump('direct.fair_nonaction_E1004');
    else ng(S, `fair <sig> は E1004 だけのはず: ${codes}`);
  }
}

if (!ONLY || ONLY === 'direct') directSection();


// ============================================================ 結果 ============================================================
console.log(JSON.stringify(stat));
rmSync(work, { recursive: true, force: true });
if (failures.length) {
  console.log(`失敗 ${failures.length} 件`);
  process.exit(1);
}
console.log('OK: 要件の段階のモデルに基づくテスト');
