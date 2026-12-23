// Playwright で見本アプリの画面を辿り、`uso800 trace` のログ（docs/spec/conformance.md の 1 章の形）を書き出す。
//
//   node examples/ui/app/walk.cjs --out DIR [--bug skip-confirm|login-anytime] [--cases cases.json]
//
// 1. 手で書いた順路（happy・cancel）を辿り、画面の状態を 1 手ごとに記録する → DIR/walk-*.log.json
// 2. `uso800 testgen examples/ui/screens.uso --json` のケースを再生する
//    - accept（kind: trace）: actions を順に画面で操作し、ログを書く → DIR/accept-*.log.json
//    - reject（kind: step）: states の最後まで進めてから、attempt の操作が画面にあるか調べる。
//      操作できるボタンがあれば NG（仕様が拒むべき操作を、画面が受け付けた）
// ログは `uso800 trace examples/ui/screens.uso <log>` に渡す。
//
// 抽象化関数（画面から仕様の状態を読む所）は observe にある。
//   screen: 見出し（h1）の文字と、モーダル（role=dialog）の有無から決める
//   item  : <main id="app"> の data-item（計装。画面の見た目に出ない値）
// 終了コード: reject を受け付けた・accept の操作が画面にない・読めない画面があれば 1
const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright');

const args = process.argv.slice(2);
const opt = (name, dflt) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : dflt;
};
const outDir = opt('--out', 'target/ui-walk');
const bug = opt('--bug', '');
const casesFile = opt('--cases', '');
fs.mkdirSync(outDir, { recursive: true });

// 仕様の action → 画面の操作（ボタン・リンクの id）
const OPS = {
  login: '#login',
  openDetail: '#open-detail',
  back: '#back',
  askDelete: '#ask-delete',
  cancelDelete: '#cancel-delete',
  confirmDelete: '#confirm-delete',
  logout: '#logout',
};

const SCREEN_BY_HEADING = { ログイン: 'Login', 項目一覧: 'List', 項目の詳細: 'Detail' };

async function observe(page) {
  const heading = (await page.locator('h1').first().textContent()).trim();
  const modal = (await page.getByRole('dialog').count()) > 0;
  const screen = modal ? 'ConfirmDelete' : SCREEN_BY_HEADING[heading];
  if (!screen) throw new Error(`読めない画面です（見出し: ${heading}）`);
  const item = (await page.locator('#app').getAttribute('data-item')) === 'removed' ? 'Removed' : 'Present';
  return { screen: [['UI', screen]], item: [['UI', item]] };
}

// 操作のボタンが画面にあって押せるか
async function available(page, action) {
  const loc = page.locator(OPS[action]);
  return (await loc.count()) > 0 && (await loc.first().isVisible()) && (await loc.first().isEnabled());
}

async function open(browser, url) {
  const page = await browser.newPage();
  page.on('pageerror', (e) => console.error('pageerror', String(e)));
  await page.goto(url);
  return page;
}

// actions を画面で順に操作してログにする。途中で操作が画面になければ failed に理由を入れる
async function walk(page, actions) {
  const states = [await observe(page)];
  const done = [];
  for (const name of actions) {
    if (!(await available(page, name))) return { states, done, failed: `${name} の操作が画面にありません` };
    await page.locator(OPS[name]).first().click();
    done.push({ name, args: { u: 'UI' } });
    states.push(await observe(page));
  }
  return { states, done, failed: null };
}

// 状態の比べ（キーの順に依らない）
const sameState = (a, b) => ['screen', 'item'].every((k) => JSON.stringify(a[k]) === JSON.stringify(b[k]));

const writeLog = (file, description, r) =>
  fs.writeFileSync(path.join(outDir, file), JSON.stringify({ description, states: r.states, actions: r.done }, null, 1));

(async () => {
  const root = __dirname;
  const server = http.createServer((req, res) => {
    const name = req.url.split('?')[0] === '/' ? 'index.html' : req.url.split('?')[0].slice(1);
    const p = path.join(root, name);
    if (!p.startsWith(root) || !fs.existsSync(p)) return res.writeHead(404).end();
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    fs.createReadStream(p).pipe(res);
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const url = `http://127.0.0.1:${server.address().port}/index.html${bug ? `?bug=${encodeURIComponent(bug)}` : ''}`;
  const browser = await chromium.launch();
  let ng = 0;
  const fail = (msg) => {
    console.log(`NG ${msg}`);
    ng++;
  };
  try {
    const happy = ['login', 'openDetail', 'askDelete', 'cancelDelete', 'askDelete', 'confirmDelete', 'logout', 'login'];
    const cancel = ['login', 'openDetail', 'back', 'openDetail', 'logout'];
    for (const [name, actions] of [['happy', happy], ['cancel', cancel]]) {
      const page = await open(browser, url);
      const r = await walk(page, actions);
      await page.close();
      writeLog(`walk-${name}.log.json`, `Playwright の順路 ${name}${bug ? `（bug=${bug}）` : ''}`, r);
      if (r.failed) fail(`walk-${name}: ${r.failed}`);
    }

    if (casesFile) {
      const cases = JSON.parse(fs.readFileSync(casesFile, 'utf8')).cases;
      let accepted = 0;
      let rejected = 0;
      for (const c of cases) {
        const page = await open(browser, url);
        if (c.expect === 'accept') {
          const r = await walk(page, (c.actions || []).map((a) => a.name));
          writeLog(`${c.id}.log.json`, `testgen の ${c.id} を再生した画面のログ`, r);
          if (r.failed) fail(`${c.id}: ${r.failed}`);
          accepted++;
        } else {
          const r = await walk(page, (c.actions || []).map((a) => a.name));
          if (r.failed) fail(`${c.id}: ${r.failed}（ここまでの操作は仕様が許すはず）`);
          else if (!sameState(r.states[r.states.length - 1], c.states[c.states.length - 1])) {
            // 手前の操作で、画面が仕様と違う状態になっている。reject は調べられない（手前のずれは trace が見つける）
            fail(`${c.id}: reject を試す前に、画面が仕様の状態と違います（${JSON.stringify(r.states[r.states.length - 1])}）`);
          } else if (await available(page, c.attempt.name)) {
            fail(`${c.id}: 仕様が拒む操作 ${c.attempt.name} を、画面が受け付けます（${c.reason}）`);
          }
          rejected++;
        }
        await page.close();
      }
      console.log(`再生: accept ${accepted} 件・reject ${rejected} 件`);
    }
  } finally {
    await browser.close();
    server.close();
  }
  process.exit(ng ? 1 : 0);
})().catch((e) => {
  console.error(e);
  process.exit(2);
});
