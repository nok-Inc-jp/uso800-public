#!/usr/bin/env node
// 設計と UI の見本（examples/design/*.uso・examples/ui/screens.uso・screens-static.uso）の検査（Round 29）。
//
//   node scripts/examples-design-ui-test.mjs target/debug/uso800
//
// 正しい版は、check がすべて反例なし・run がすべて例あり（例外は base で書いたもの）になること。
// わざと壊した版（variants）は、決めた check が反例ありになること（ほかは変わらないこと）。
// 壊した版は、正しい版の文字列を置き換えて作る（置き換えの元が見つからなければテストの誤り）。
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const uso = process.argv[2] ?? 'target/debug/uso800';
const dir = mkdtempSync(join(tmpdir(), 'uso800-examples-'));

// base: 正しい版で、既定（check は ok・run は sat）と違うものだけ書く
const files = [
  {
    path: 'examples/design/derived-refinement.uso',
    base: {},
    variants: [
      {
        name: 'ship のガードがゆるい（CUnpaid からも出荷できる）',
        replace: [['fair action ship[o: Order]    { o.cs = CCaptured ', 'fair action ship[o: Order]    { o.cs in CCaptured + CUnpaid ']],
        expect: { Simulation: 'violation', ShipIsAShip: 'violation' },
      },
      {
        name: 'capture の公平性がない（進みが公平性に頼る）',
        replace: [['fair action capture', 'action capture']],
        expect: { NoInfiniteStutter: 'violation' },
      },
      {
        name: '意図とずれた写像（Captured を Shipped に写す。Simulation は通るが、操作ごとの責務が破れる）',
        replace: [['s in CAuthorized + CCaptured => APaid else', 's = CAuthorized => APaid else s = CCaptured => AShipped else']],
        expect: { CaptureStutters: 'violation', ShipIsAShip: 'violation' },
      },
    ],
  },
  {
    path: 'examples/design/layers.uso',
    base: { GatewayReachesSecret: 'unsat' },
    variants: [
      {
        name: '機密の流れの規則（NoLeak）を外す',
        replace: [['invariant NoLeak', 'pred NoLeak']],
        expect: { GatewayCannotCallSecretHolder: 'violation', GatewayReachesSecret: 'sat' },
      },
      {
        name: '層の規則（NoUpwardCall）を外す',
        replace: [['invariant NoUpwardCall', 'pred NoUpwardCall']],
        expect: { InfraCallsInfraOnly: 'violation' },
      },
    ],
  },
  {
    path: 'examples/ui/screens.uso',
    base: {},
    variants: [
      {
        name: '確認なしで削除できるボタンを足した（skip-confirm）',
        replace: [
          [
            'action logout[u: UI]',
            "action deleteDirect[u: UI] { u.screen = Detail and u.item = Present and u.screen' = List and u.item' = Removed }\naction logout[u: UI]",
          ],
        ],
        expect: { DeleteNeedsConfirm: 'violation' },
      },
      {
        name: '確認のモーダルに出口がない',
        replace: [
          ["fair action cancelDelete[u: UI]  { u.screen = ConfirmDelete and u.screen' = Detail }", ''],
          ["fair action confirmDelete[u: UI] { u.screen = ConfirmDelete and u.screen' = List and u.item' = Removed }", ''],
        ],
        expect: { ModalCloses: 'violation', deadlock: 'deadlock', CanRemove: 'unsat' },
      },
      {
        name: 'モーダルの出口に公平性がない（ユーザーが選ばないままでもよい）',
        replace: [
          ['fair action cancelDelete', 'action cancelDelete'],
          ['fair action confirmDelete', 'action confirmDelete'],
        ],
        expect: { ModalCloses: 'violation' },
      },
    ],
  },
  {
    path: 'examples/ui/screens-static.uso',
    base: {},
    variants: [
      {
        name: '誰からも入れない画面を足した（Orphan）',
        replace: [
          ['Detail, Confirm extends Screen', 'Detail, Confirm, Orphan extends Screen'],
          ['Screen = Home + Login + Detail + Confirm }', 'Screen = Home + Login + Detail + Confirm + Orphan }'],
          ['  Confirm.edge = Detail + Home\n', '  Confirm.edge = Detail + Home\n  Orphan.edge = Home\n'],
          ['+ Confirm -> Modal', '+ Confirm -> Modal + Orphan -> Page'],
        ],
        expect: { AllReachFromHome: 'violation' },
      },
      {
        name: '確認のモーダルの出口を消した',
        replace: [['Confirm.edge = Detail + Home', 'no Confirm.edge']],
        expect: { AllReturnHome: 'violation', ModalHasExit: 'violation', NoDeadEnd: 'violation' },
      },
    ],
  },
];

function run(path) {
  const r = spawnSync(uso, ['check', path, '--all', '--json'], { encoding: 'utf8', maxBuffer: 1 << 28 });
  if (!r.stdout) throw new Error(`${path}: 出力がありません: ${r.stderr}`);
  const out = {};
  for (const x of JSON.parse(r.stdout).results) out[x.command.name] = { kind: x.command.kind, status: x.status };
  return out;
}

let failed = 0;
const ng = (msg) => {
  console.log(`  NG ${msg}`);
  failed++;
};

for (const f of files) {
  console.log(f.path);
  const src = readFileSync(f.path, 'utf8');
  const good = run(f.path);
  for (const [name, x] of Object.entries(good)) {
    const want = f.base[name] ?? (x.kind === 'check' ? 'ok' : 'sat');
    if (x.status !== want) ng(`正しい版: ${name} は ${want} のはずが ${x.status}`);
  }
  console.log(`  正しい版: ${Object.keys(good).length} 件を確かめた`);
  let n = 0;
  for (const v of f.variants) {
    let s = src;
    for (const [from, to] of v.replace) {
      if (!s.includes(from)) throw new Error(`${f.path}: 置き換えの元がありません: ${from}`);
      s = s.replace(from, to);
    }
    const p = join(dir, `v${++n}-${f.path.split('/').pop()}`);
    writeFileSync(p, s);
    const bad = run(p);
    let ok = true;
    for (const [name, x] of Object.entries(bad)) {
      const baseWant = f.base[name] ?? (x.kind === 'check' ? 'ok' : 'sat');
      const want = v.expect[name] ?? baseWant;
      if (x.status !== want) {
        ng(`${v.name}: ${name} は ${want} のはずが ${x.status}`);
        ok = false;
      }
    }
    if (ok) console.log(`  壊した版: ${v.name}: ${Object.keys(v.expect).join('・')} が見つかった`);
  }
}
if (failed) {
  console.log(`失敗 ${failed} 件`);
  process.exit(1);
}
console.log('見本の検査: すべて通りました');
