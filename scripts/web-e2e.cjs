// ブラウザの画面のテスト（Playwright の Chromium）。CI の `web-e2e` ジョブでも回す。手順は web/README.md・docs/spec/web.md。
//
//   scripts/build-web.sh
//   node scripts/web-e2e.cjs [スクリーンショットの出力先ディレクトリ]
//
// perm.uso と order.uso で実行し、図・表・トレースの前後ボタンを確かめ、
// 明るい表示と暗い表示、スマートフォン幅のスクリーンショットを保存する。
// さらに、図のドラッグ・ズーム、重い仕様の実行中も画面が反応すること（Web Worker）、止めるボタン、止めたあとの再実行を確かめる。
// Round 17: 図のテーマ（隠す・色・形・表示名・属性・保存・誤りの知らせ）と射影（原子の選択・前後・トレース・列・部分集合 sig）を、明るい・暗い・スマホ幅で確かめる。
const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright');

const root = path.join(__dirname, '..', 'web');
const outDir = process.argv[2] || path.join(require('node:os').tmpdir(), 'uso800-web-e2e');
fs.mkdirSync(outDir, { recursive: true });

const types = { '.html': 'text/html; charset=utf-8', '.mjs': 'text/javascript', '.wasm': 'application/wasm' };
const server = http.createServer((req, res) => {
  const p = path.join(root, req.url === '/' ? 'index.html' : decodeURIComponent(req.url.split('?')[0]));
  if (!p.startsWith(root) || !fs.existsSync(p)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { 'content-type': types[path.extname(p)] || 'application/octet-stream' });
  fs.createReadStream(p).pipe(res);
});

let failed = 0;
function expect(name, cond, detail = '') {
  console.log(`${cond ? 'ok  ' : 'FAIL'} ${name}${cond ? '' : ` ${detail}`}`);
  if (!cond) failed++;
}

(async () => {
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const url = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch();
  const errors = [];
  // 画面の字・枠・塗りに緑がないか（brand-006）。図（svg）の中の sig ごとの色分けは、判定の色ではないので見ない
  const greens = (page) => page.evaluate(() => {
    const isGreen = (v) => { const m = v.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s/]+([\d.]+))?/); if (!m || m[4] === '0') return false; const [r, g, b] = [m[1], m[2], m[3]].map(Number); return g > r + 20 && g > b + 20; };
    return [...document.querySelectorAll('body *:not(svg):not(svg *)')].filter((e) => e.getClientRects().length > 0)
      .filter((e) => { const c = getComputedStyle(e); return [c.color, c.backgroundColor, c.borderTopColor].some(isGreen); })
      .map((e) => `${e.tagName.toLowerCase()}.${e.className}`).slice(0, 8);
  });
  try {
    for (const scheme of ['light', 'dark']) {
      const ctx = await browser.newContext({ colorScheme: scheme, viewport: { width: 1280, height: 900 } });
      const page = await ctx.newPage();
      page.on('pageerror', (e) => errors.push(String(e)));
      page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
      await page.goto(url);
      await page.waitForSelector('html[data-ready="1"]');
      const runCmd = async (label) => {
        await page.selectOption('#cmd', { label });
        await page.click('#run');
        await page.waitForSelector('#result article.result');
        await page.waitForFunction(() => !document.getElementById('run').disabled);
      };

      // perm.uso: 反例の図と表
      await page.click('#ex-perm');
      await runCmd('0: check StaffCannotReadSecret');
      expect(`[${scheme}] perm: 反例あり`, (await page.textContent('#result .badge')).includes('反例あり'));
      expect(`[${scheme}] perm: SVG の図に原子がある`, (await page.locator('svg.graph .node').count()) > 5);
      expect(`[${scheme}] perm: 矢印がある`, (await page.locator('svg.graph .edge path').count()) > 0);
      expect(`[${scheme}] perm: 表がある`, (await page.locator('#result table').count()) >= 2);
      expect(`[${scheme}] perm: 調べた範囲が出る`, (await page.textContent('#result .bounds')).includes('Perm 4'));
      await page.screenshot({ path: path.join(outDir, `perm-${scheme}.png`), fullPage: true });

      // order.uso: トレース
      await page.click('#ex-order');
      await runCmd('3: run （無名）');
      expect(`[${scheme}] order: 例あり`, (await page.textContent('#result .badge')).includes('例あり'));
      const label = () => page.textContent('[data-testid="state-label"]');
      expect(`[${scheme}] trace: 状態 0 から`, (await label()).includes('状態 0 / 2'), await label());
      await page.click('#trace-next');
      expect(`[${scheme}] trace: 次で状態 1（pay）`, (await label()).includes('状態 1 / 2') && (await label()).includes('pay'), await label());
      expect(`[${scheme}] trace: 変化した関係が強調される`, (await page.locator('svg.graph .edge.added').count()) >= 1);
      expect(`[${scheme}] trace: 表の変化チップ`, (await page.locator('.chip.added').count()) >= 1);
      await page.screenshot({ path: path.join(outDir, `order-trace-state1-${scheme}.png`), fullPage: true });
      await page.click('#trace-next');
      expect(`[${scheme}] trace: 状態 2（ship）でループ先の説明`, (await page.textContent('#result .loopnote')).includes('状態 2 に戻り'));
      expect(`[${scheme}] trace: 最後で次ボタンは無効`, await page.locator('#trace-next').isDisabled());
      await page.click('#trace-prev');
      await page.click('#trace-prev');
      expect(`[${scheme}] trace: 前で状態 0 に戻る`, (await label()).includes('状態 0 / 2'));
      expect(`[${scheme}] trace: 状態 0 では前ボタンが無効`, await page.locator('#trace-prev').isDisabled());
      expect(`[${scheme}] trace: ループ先の印`, (await page.locator('.stepper .pill.loop').count()) === 1);
      await page.screenshot({ path: path.join(outDir, `order-trace-state0-${scheme}.png`), fullPage: true });

      // 反例なし（bounds）
      await runCmd('0: check ShippedIsFinal');
      expect(`[${scheme}] order: 反例なしと範囲`, (await page.textContent('#result')).includes('このスコープでは') && (await page.textContent('#result .bounds')).includes('steps'));
      const okBadge = await page.evaluate(() => {
        const c = getComputedStyle(document.querySelector('#result .badge.st-ok')), t = getComputedStyle(document.body);
        const lum = (v) => { const f = (x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }; const m = v.match(/[\d.]+/g).map(Number); return 0.2126 * f(m[0]) + 0.7152 * f(m[1]) + 0.0722 * f(m[2]); };
        const [hi, lo] = [lum(c.color), lum(c.backgroundColor)].sort((x, y) => y - x);
        return { fill: c.backgroundColor, text: t.color, ratio: (hi + 0.05) / (lo + 0.05) };
      });
      expect(`[${scheme}] 反例なしの札は、文字の色（墨か白）で塗る`, okBadge.fill === okBadge.text && okBadge.ratio >= 7, JSON.stringify(okBadge));
      const g = await greens(page);
      expect(`[${scheme}] 反例なしの画面に緑がない`, g.length === 0, g.join(' '));
      await page.screenshot({ path: path.join(outDir, `order-ok-${scheme}.png`), fullPage: true });

      // 診断
      await page.fill('#src', 'sig A {\n  f: set B,\n}\n');
      await page.waitForFunction(() => document.querySelector('#spec-diags .diag li'));
      expect(`[${scheme}] 診断: 行・桁つき`, /2行 \d+桁/.test(await page.textContent('#spec-diags')));
      await page.click('#run');
      await page.waitForSelector('#result .diag li');
      expect(`[${scheme}] 診断: 結果にも出る`, (await page.textContent('#result')).includes('仕様にエラーがあります'));
      await page.screenshot({ path: path.join(outDir, `error-${scheme}.png`), fullPage: true });

      // 部分集合 sig（`sig B in A`）の所属: 図の原子に `A ∈ B`、表に部分集合の行
      await page.fill('#src', 'sig A {}\nsig B in A {}\nrun { some B and some A - B } for exactly 2 A\n');
      await page.click('#run');
      await page.waitForSelector('#result .badge');
      expect(`[${scheme}] 部分集合 sig: 例あり`, (await page.textContent('#result .badge')).includes('例あり'));
      expect(`[${scheme}] 部分集合 sig: 図の原子に A ∈ B`, (await page.locator('svg.graph .node text.t2', { hasText: 'A ∈ B' }).count()) === 1);
      expect(`[${scheme}] 部分集合 sig: 表に部分集合の行`, (await page.locator('#result tr[data-subset="B"]').count()) === 1);
      await page.screenshot({ path: path.join(outDir, `subset-${scheme}.png`), fullPage: true });

      // 列（`seq`）: 表は `B0: [I0, I1]`、図は添字つきの辺（添字の整数のノードは出ない）
      await page.fill('#src', 'sig Item {}\nsig Box { items: seq Item }\nrun { some b: Box | #b.items = 2 and not hasDups[b.items] } for exactly 2 Item, 1 Box, 3 seq\n');
      await page.click('#run');
      await page.waitForSelector('#result .badge');
      expect(`[${scheme}] seq: 例あり`, (await page.textContent('#result .badge')).includes('例あり'));
      expect(`[${scheme}] seq: 表に [a, b] の列`, /\[I\d, I\d\]/.test(await page.locator('#result .chip[data-seq]').first().textContent()), await page.textContent('#result'));
      expect(`[${scheme}] seq: 範囲に 3 seq`, (await page.textContent('#result .bounds')).includes('3 seq'));
      expect(`[${scheme}] seq: 図の辺に添字`, (await page.locator('svg.graph .edge text', { hasText: 'items[1]' }).count()) >= 1, await page.locator('svg.graph').innerHTML());
      await page.screenshot({ path: path.join(outDir, `seq-${scheme}.png`), fullPage: true });
      await ctx.close();
    }


    // ---- Web Worker・止めるボタン・図の操作 ----
    {
      const ctx = await browser.newContext({ colorScheme: 'light', viewport: { width: 1280, height: 900 } });
      const page = await ctx.newPage();
      page.on('pageerror', (e) => errors.push(String(e)));
      page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
      await page.goto(url);
      await page.waitForSelector('html[data-ready="1"]');
      expect('Worker が使われる', (await page.getAttribute('html', 'data-worker')) === '1');

      // 図: ドラッグ・ズーム
      await page.click('#ex-perm');
      await page.selectOption('#cmd', { label: '0: check StaffCannotReadSecret' });
      await page.click('#run');
      await page.waitForSelector('svg.graph .node');
      const node = page.locator('svg.graph .node[data-atom]').first();
      const tr0 = await node.getAttribute('transform');
      await node.scrollIntoViewIfNeeded();
      const box = await node.boundingBox();
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width / 2 + 60, box.y + box.height / 2 + 40, { steps: 5 });
      await page.mouse.up();
      const tr1 = await node.getAttribute('transform');
      expect('原子をドラッグで動かせる', tr0 !== tr1, `${tr0} -> ${tr1}`);
      const vb0 = await page.getAttribute('svg.graph', 'viewBox');
      await page.click('.zoom-in');
      const vb1 = await page.getAttribute('svg.graph', 'viewBox');
      expect('拡大で viewBox が小さくなる', parseFloat(vb1.split(' ')[2]) < parseFloat(vb0.split(' ')[2]), `${vb0} -> ${vb1}`);
      await page.click('.zoom-fit');
      expect('「全体」で viewBox が変わる', (await page.getAttribute('svg.graph', 'viewBox')) !== vb1);
      const bgBox = await page.locator('svg.graph').boundingBox();
      const vb2 = await page.getAttribute('svg.graph', 'viewBox');
      await page.mouse.move(bgBox.x + 6, bgBox.y + 6);
      await page.mouse.down();
      await page.mouse.move(bgBox.x + 46, bgBox.y + 36, { steps: 4 });
      await page.mouse.up();
      expect('背景のドラッグで移動できる', (await page.getAttribute('svg.graph', 'viewBox')) !== vb2);

      // トレース: 状態を切り替えても、動かした原子の位置は保たれる
      await page.click('#ex-order');
      await page.selectOption('#cmd', { label: '3: run （無名）' });
      await page.click('#run');
      await page.waitForSelector('#trace-next');
      const pos = () => page.$$eval('svg.graph .node[data-atom]', (ns) => ns.map((n) => n.getAttribute('transform')).join('|'));
      const p0 = await pos();
      await page.click('#trace-next');
      expect('トレース: 状態を変えても原子が動かない', (await pos()) === p0);
      const n1 = page.locator('svg.graph .node[data-atom]').first();
      const b1 = await n1.boundingBox();
      await page.mouse.move(b1.x + b1.width / 2, b1.y + b1.height / 2);
      await page.mouse.down();
      await page.mouse.move(b1.x + b1.width / 2 + 50, b1.y + b1.height / 2 + 30, { steps: 4 });
      await page.mouse.up();
      const moved = await pos();
      await page.click('#trace-next');
      expect('トレース: 動かした位置は次の状態でも保たれる', (await pos()) === moved);

      // 重い仕様: 実行中も画面が反応する・止められる・止めたあとにまた検査できる
      const heavy = 'sig P { h: one H }\nsig H {}\npred inj { all disj a, b: P | a.h != b.h }\nrun inj for exactly 44 P, exactly 43 H\n';
      await page.fill('#src', heavy);
      await page.waitForFunction(() => document.querySelectorAll('#cmd option').length === 2); // コマンド一覧が新しい仕様に追いつくまで待つ
      await page.selectOption('#cmd', 'all');
      await page.click('#run');
      await page.waitForSelector('html[data-running="1"]');
      expect('実行中: 止めるボタンが出る', await page.locator('#stop').isVisible());
      expect('実行中: 実行ボタンは無効', await page.locator('#run').isDisabled());
      const t1 = await page.textContent('#run-status-text');
      await page.waitForTimeout(1200);
      const t2 = await page.textContent('#run-status-text');
      expect('実行中: 経過時間が進む（メインスレッドは固まっていない）', t1 !== t2 && (await page.getAttribute('html', 'data-running')) === '1', `${t1} / ${t2}`);
      // 入力できる・ほかのボタンが押せる（固まっていれば、ここが時間切れになる）
      const t0 = Date.now();
      await page.fill('#src', heavy + '// 実行中に編集\n');
      await page.click('#ex-perm');
      expect('実行中: 入力と例の切り替えができる（1 秒以内）', Date.now() - t0 < 1500, `${Date.now() - t0} ms`);
      await page.screenshot({ path: path.join(outDir, 'running-light.png'), fullPage: true });
      await page.click('#stop');
      await page.waitForSelector('#result [data-status="cancelled"]');
      expect('止める: 止めたと表示される', (await page.textContent('#result')).includes('止めました'));
      expect('止める: 実行ボタンが戻る', !(await page.locator('#run').isDisabled()) && (await page.textContent('#run')) === '実行');
      expect('止める: 止めるボタンが消える', !(await page.locator('#stop').isVisible()));
      await page.screenshot({ path: path.join(outDir, 'stopped-light.png'), fullPage: true });
      // 止めたあと、また検査できる（Worker は作り直されている）
      await page.selectOption('#cmd', { label: '0: check StaffCannotReadSecret' });
      await page.click('#run');
      await page.waitForSelector('#result article.result');
      expect('止めたあとにまた検査できる', (await page.textContent('#result .badge')).includes('反例あり'));
      await ctx.close();
    }


    // ---- Round 17: 図のテーマと射影（明るい・暗い・スマートフォンの幅） ----
    const TIMED = 'sig Time {}\nenum Status { Open, Paid }\nsig Order { status: set Status -> Time }\nrun { all o: Order | some o.status } for exactly 2 Order, exactly 2 Time\n';
    const SEQ = 'sig Item {}\nsig Box { items: seq Item }\nrun { some b: Box | #b.items = 2 and not hasDups[b.items] } for exactly 2 Item, 1 Box, 3 seq\n';
    // 塗りと文字の色のコントラスト比（WCAG の相対輝度）。color-mix の計算結果（rgb() か color(srgb ...)）を読む
    const contrastOf = (page, sel) => page.evaluate((sel) => {
      const parse = (v) => {
        let m = v.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/);
        if (m) return [m[1], m[2], m[3]].map(Number);
        m = v.match(/color\(srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)/);
        return m ? [m[1], m[2], m[3]].map((x) => Number(x) * 255) : null;
      };
      const lum = (c) => { const f = (x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
      const g = document.querySelector(sel);
      if (!g) return null;
      const shape = g.querySelector('rect, ellipse, polygon');
      const text = g.querySelector('text.t1');
      const a = parse(getComputedStyle(shape).fill), b = parse(getComputedStyle(text).fill);
      if (!a || !b) return { error: `${getComputedStyle(shape).fill} / ${getComputedStyle(text).fill}` };
      const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
      return { ratio: (hi + 0.05) / (lo + 0.05) };
    }, sel);
    const themeScenario = async (tag, scheme, viewport) => {
      const ctx = await browser.newContext({ colorScheme: scheme, viewport, deviceScaleFactor: viewport.width < 600 ? 2 : 1 });
      const page = await ctx.newPage();
      page.on('pageerror', (e) => errors.push(String(e)));
      page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
      await page.goto(url);
      await page.waitForSelector('html[data-ready="1"]');
      const nodes = (sel = '') => page.locator(`svg.graph .node[data-atom]${sel}`).count();
      const overflow = () => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      const applyJson = async (obj) => { await page.fill('#theme-json', typeof obj === 'string' ? obj : JSON.stringify(obj)); await page.click('#theme-apply'); };
      const run = async (label) => {
        await page.selectOption('#cmd', { label });
        await page.click('#run');
        await page.waitForSelector('#result article.result');
        await page.waitForFunction(() => !document.getElementById('run').disabled);
      };
      await page.click('#theme-panel > summary');
      expect(`[${tag}] テーマ: 結果が出る前は、行がなく説明が出る`, (await page.textContent('#theme-form')).includes('結果を出すと'));

      // --- perm: フォームで隠す・JSON で色・形・表示名・属性・辺の色
      await page.click('#ex-perm');
      await run('0: check StaffCannotReadSecret');
      const before = await nodes();
      expect(`[${tag}] テーマ: 結果を出すと sig の設定の行が出る`, (await page.locator('#theme-form tr[data-sig]').count()) >= 5 && (await page.locator('#theme-form tr[data-field]').count()) >= 3);
      expect(`[${tag}] テーマ: Perm の原子が図にある`, (await nodes('[data-atom^="Perm$"]')) > 0);
      await page.locator('#theme-form tr[data-sig="Perm"] input[data-k="hide"]').check();
      expect(`[${tag}] テーマ: 隠した sig の原子が図から消える`, (await nodes('[data-atom^="Perm$"]')) === 0 && (await nodes()) < before && (await nodes('[data-atom^="Role$"]')) > 0);
      expect(`[${tag}] テーマ: 凡例に「非表示」と出る`, (await page.locator('.legend [data-sig="Perm"]').textContent()).includes('非表示'));
      expect(`[${tag}] テーマ: grants の辺（隠した Perm へ）も消える`, (await page.locator('svg.graph .edge text', { hasText: /^grants$/ }).count()) === 0);
      expect(`[${tag}] テーマ: JSON 欄に反映される`, JSON.parse(await page.inputValue('#theme-json')).sigs.Perm.hide === true);

      await applyJson({ sigs: { Perm: { hide: true }, Role: { color: '#0b3d91', shape: 'hexagon', name: 'ロール' }, Staff: { shape: 'ellipse', color: 'c4' }, Doc: { label: 'short', shape: 'rect' } }, fields: { 'Role.parent': { color: '#c0392b', style: 'dashed', name: '親' }, 'Doc.level': { as: 'attr', name: '機密' } } });
      expect(`[${tag}] テーマ: 適用できた`, (await page.textContent('#theme-msg')).includes('適用しました'));
      expect(`[${tag}] テーマ: 六角形の原子`, (await page.locator('svg.graph .node[data-atom^="Role$"] polygon').count()) > 0);
      expect(`[${tag}] テーマ: 楕円の原子・四角の原子`, (await page.locator('svg.graph .node[data-atom^="Staff$"] ellipse').count()) > 0 && (await page.locator('svg.graph .node[data-atom^="Doc$"] rect[rx="0"]').count()) > 0);
      expect(`[${tag}] テーマ: 表示名が原子の sig の行に出る`, (await page.locator('svg.graph .node[data-atom^="Role$"] text.t2', { hasText: 'ロール' }).count()) > 0);
      expect(`[${tag}] テーマ: short は sig の行を出さない`, (await page.locator('svg.graph .node[data-atom^="Doc$"] text.t2').count()) === 0);
      expect(`[${tag}] テーマ: 属性（機密: ...）が原子の中に出て、辺にはならない`, (await page.locator('svg.graph .node[data-atom^="Doc$"] text.t3', { hasText: /^機密: / }).count()) > 0 && (await page.locator('svg.graph .edge text', { hasText: /^(level|機密)$/ }).count()) === 0);
      expect(`[${tag}] テーマ: 辺の表示名・色・破線`, (await page.locator('svg.graph .edge.custom').count()) === (await page.locator('svg.graph .edge text', { hasText: /^親$/ }).count()));
      const c = await contrastOf(page, 'svg.graph .node.custom');
      expect(`[${tag}] テーマ: 自分で選んだ色の上の文字が読める（コントラスト 4.5 以上）`, c && c.ratio >= 4.5, JSON.stringify(c));
      const cp = await contrastOf(page, 'svg.graph .node[data-atom^="Staff$"]');
      expect(`[${tag}] テーマ: パレットの色（c4）の上の文字も読める`, cp && cp.ratio >= 4.5, JSON.stringify(cp));
      expect(`[${tag}] テーマ: 凡例の表示名と色`, (await page.locator('.legend [data-sig="Role"]').textContent()).includes('ロール'));
      expect(`[${tag}] テーマ: 図の配置で原子が重ならない`, await page.evaluate(() => {
        const bs = [...document.querySelectorAll('svg.graph .node[data-atom]')].map((n) => n.getBoundingClientRect());
        for (let i = 0; i < bs.length; i++) for (let j = i + 1; j < bs.length; j++) {
          const a = bs[i], b = bs[j];
          if (a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) return false;
        }
        return true;
      }));
      expect(`[${tag}] テーマ: 横にはみ出さない`, (await overflow()) <= 0, `overflow=${await overflow()}`);
      await page.screenshot({ path: path.join(outDir, `theme-perm-${tag}.png`), fullPage: true });

      // 誤ったテーマは、前の設定のまま・場所つきのエラー
      const nBefore = await nodes();
      await applyJson({ sigs: { Role: { color: 'red', shape: 'star' } } });
      const msg = await page.textContent('#theme-msg');
      expect(`[${tag}] テーマ: 誤りは場所つきで知らせ、前の設定のまま`, msg.includes('sigs.Role.color') && msg.includes('sigs.Role.shape') && (await nodes()) === nBefore && (await page.locator('svg.graph .node[data-atom^="Role$"] polygon').count()) > 0, msg);
      await applyJson('{ 壊れた');
      expect(`[${tag}] テーマ: JSON として読めないときも知らせる`, (await page.textContent('#theme-msg')).includes('JSON として読めません'));
      await applyJson({ sigs: { Role: { colour: 'c1' } } });
      expect(`[${tag}] テーマ: 知らないキーは警告（適用はする）`, (await page.textContent('#theme-msg')).includes('sigs.Role.colour'));

      // 保存: 再読み込みしても残る（このブラウザの中だけ）
      await applyJson({ sigs: { Perm: { hide: true } } });
      await page.reload();
      await page.waitForSelector('html[data-ready="1"]');
      await page.click('#ex-perm');
      await run('0: check StaffCannotReadSecret');
      expect(`[${tag}] テーマ: 再読み込みしても保存されている`, (await nodes('[data-atom^="Perm$"]')) === 0 && (await nodes('[data-atom^="Role$"]')) > 0);
      // 初期化
      await page.click('#theme-panel > summary');
      await page.click('#theme-reset');
      expect(`[${tag}] テーマ: 初期化で元に戻る`, (await nodes('[data-atom^="Perm$"]')) > 0 && (await nodes()) === before);

      // --- 射影: 時刻つきの関係
      await page.fill('#src', TIMED);
      await page.waitForFunction(() => document.querySelectorAll('#cmd option').length === 2);
      await run('0: run （無名）');
      const raw = JSON.parse(await page.locator('details.raw pre').first().textContent());
      const status = raw[0] ? raw[0].result.instance.relations.find((r) => r.name === 'status').tuples : raw.result.instance.relations.find((r) => r.name === 'status').tuples;
      const edgeCount = () => page.locator('svg.graph .edge text', { hasText: /^status$/ }).count();
      const allBefore = await edgeCount();
      expect(`[${tag}] 射影: 射影の前は 3 項の関係なので辺にならない`, allBefore === 0, `${allBefore}`);
      expect(`[${tag}] 射影: 射影できる sig の選択肢（Order・Time・Status）`, (await page.locator('.proj-sig option').allTextContents()).sort().join(',') === ['Order', 'Status', 'Time', 'なし'].sort().join(','), (await page.locator('.proj-sig option').allTextContents()).join(','));
      await page.selectOption('.proj-sig', 'Time');
      expect(`[${tag}] 射影: 原子の選択・前後ボタンが出る`, (await page.locator('.proj-atom option').allTextContents()).join(',') === 'T0,T1' && (await page.textContent('.proj-count')).trim() === '1 / 2');
      expect(`[${tag}] 射影: 射影した sig の原子は図から消える`, (await nodes('[data-atom^="Time$"]')) === 0);
      expect(`[${tag}] 射影: 前ボタンは先頭で無効`, await page.locator('.proj-prev').isDisabled());
      const atomIds = async () => (await page.$$eval('svg.graph .node[data-atom]', (ns) => ns.map((n) => `${n.dataset.atom}@${n.getAttribute('transform')}`))).sort();
      const sets = [];
      for (const t of ['Time$0', 'Time$1']) {
        const want = new Set(status.filter((x) => x.includes(t)).map((x) => `${x[0]}>${x[1]}`));
        const got = new Set(await page.$$eval('svg.graph .edge', (es) => es.map((e) => e.querySelector('text').textContent)));
        // 辺のラベルは status。端点は DOM にないので、辺の数（同じ組は曲げて別の辺）で定義と照らす
        expect(`[${tag}] 射影 ${t}: 辺の数が「その原子を含むタプルの数」と同じ`, (await edgeCount()) === status.filter((x) => x.includes(t)).length, `${await edgeCount()} vs ${want.size}`);
        expect(`[${tag}] 射影 ${t}: 注の文`, (await page.textContent('[data-testid="proj-note"]')).includes(`射影: Time = ${t === 'Time$0' ? 'T0' : 'T1'}`));
        sets.push(await atomIds());
        if (t === 'Time$0') await page.click('.proj-next');
      }
      expect(`[${tag}] 射影: 前後に送っても原子の位置は動かない`, JSON.stringify(sets[0]) === JSON.stringify(sets[1]));
      expect(`[${tag}] 射影: 次ボタンは末尾で無効・前ボタンは使える`, (await page.locator('.proj-next').isDisabled()) && !(await page.locator('.proj-prev').isDisabled()));
      await page.screenshot({ path: path.join(outDir, `proj-timed-${tag}.png`), fullPage: true });
      await page.selectOption('.proj-atom', '0');
      expect(`[${tag}] 射影: 原子を選んで戻れる`, (await page.textContent('.proj-count')).trim() === '1 / 2');
      await page.selectOption('.proj-sig', '');
      expect(`[${tag}] 射影: 「なし」で射影を外すと Time の原子が戻る`, (await nodes('[data-atom^="Time$"]')) === 2);
      // 射影とテーマを重ねる: 属性にした status は、射影した図では 2 項（Status と値）が属性に残る
      await applyJson({ fields: { status: { as: 'attr', name: '状態' } } });
      await page.selectOption('.proj-sig', 'Time');
      expect(`[${tag}] 射影 + テーマ: 状態が属性の行になる`, (await page.locator('svg.graph .node[data-atom^="Order$"] text.t3', { hasText: /^状態: / }).count()) === 2);
      await page.click('#theme-reset');

      // --- 射影: トレース（状態を送っても射影は保たれ、原子の位置も保たれる）
      const orderSrc = fs.readFileSync(path.join(__dirname, '..', 'examples', 'order.uso'), 'utf8')
        .replace('run { some o: Order | eventually o.status = Shipped } for 2, 5 steps', 'run { some o: Order | eventually o.status = Shipped } for exactly 2 Order, 1 Item, 5 steps');
      await page.fill('#src', orderSrc);
      await page.waitForFunction(() => document.querySelectorAll('#cmd option').length === 5);
      await run('3: run （無名）');
      expect(`[${tag}] 射影: トレースでも選べる`, (await page.locator('.proj-sig option').allTextContents()).includes('Order'));
      const posOf = () => page.$$eval('svg.graph .node[data-atom]', (ns) => ns.map((n) => `${n.dataset.atom}@${n.getAttribute('transform')}`).join('|'));
      const marksOf = () => page.$$eval('svg.graph .node[data-atom]', (ns) => ns.map((n) => `${n.dataset.atom}:${[...n.querySelectorAll('text.t3')].map((t) => t.textContent).join(',')}`).filter((x) => !x.endsWith(':')).sort().join('|'));
      const nStates = await page.locator('.stepper .pill').count();
      await page.selectOption('.proj-sig', 'Order');
      expect(`[${tag}] 射影: トレースで Order の原子が図から消える`, (await nodes('[data-atom^="Order$"]')) === 0 && (await page.textContent('.proj-count')).trim() === '1 / 2');
      const pos0 = await posOf();
      const perOrder = [];
      for (let k = 0; k < 2; k++) {
        const ms = [];
        for (let i = 0; i < nStates; i++) { await page.locator('.stepper .pill').nth(i).click(); ms.push(await marksOf()); }
        perOrder.push(ms);
        if (k === 0) await page.click('.proj-next');
      }
      expect(`[${tag}] 射影: どの状態でも、その注文の status が 1 つの Status の印（[status]）になる`, perOrder.every((ms) => ms.every((m) => m.includes('[status]'))), JSON.stringify(perOrder));
      expect(`[${tag}] 射影: 注文を切り替えると、ある状態で印の位置が変わる`, perOrder[0].some((m, i) => m !== perOrder[1][i]), JSON.stringify(perOrder));
      expect(`[${tag}] 射影: 注文を切り替えても状態を送っても原子が動かない`, (await posOf()) === pos0);
      await page.locator('.stepper .pill').nth(1).click();
      expect(`[${tag}] 射影: 状態を送っても射影は保たれる`, (await page.textContent('[data-testid="proj-note"]')).includes('Order = O1') && (await nodes('[data-atom^="Order$"]')) === 0);
      await page.screenshot({ path: path.join(outDir, `proj-trace-${tag}.png`), fullPage: true });

      // --- 射影: 列（seq）は持ち主に射影すると、添字ごとの印
      await page.fill('#src', SEQ);
      await page.waitForFunction(() => document.querySelectorAll('#cmd option').length === 2);
      await run('0: run （無名）');
      await page.selectOption('.proj-sig', 'Box');
      expect(`[${tag}] 射影: 列は items[0]・items[1] の印になる`, (await page.locator('svg.graph .node text.t3', { hasText: '[items[0]]' }).count()) === 1 && (await page.locator('svg.graph .node text.t3', { hasText: '[items[1]]' }).count()) === 1);
      // 部分集合 sig への射影
      await page.fill('#src', 'sig A { f: set A }\nsig B in A {}\nrun { some B and some A - B and all a: A | some a.f } for exactly 3 A\n');
      await page.waitForFunction(() => document.querySelectorAll('#cmd option').length === 2);
      await run('0: run （無名）');
      expect(`[${tag}] 射影: 部分集合 sig も選べる`, (await page.locator('.proj-sig option').allTextContents()).includes('B'));
      await page.selectOption('.proj-sig', 'B');
      expect(`[${tag}] 射影: 部分集合 sig の原子を選ぶと、その原子が図から消える`, (await nodes()) === 3 - (await page.locator('.proj-atom option').count()) && (await page.locator('.proj-atom option').count()) >= 1);
      expect(`[${tag}] 射影・テーマ: ページが横にはみ出さない`, (await overflow()) <= 0, `overflow=${await overflow()}`);
      await page.screenshot({ path: path.join(outDir, `proj-subset-${tag}.png`), fullPage: true });
      await ctx.close();
    };
    await themeScenario('light', 'light', { width: 1280, height: 900 });
    await themeScenario('dark', 'dark', { width: 1280, height: 900 });
    await themeScenario('phone', 'light', { width: 375, height: 800 });


    // ---- Round 20: 探索の操作（fork・new init・new config・new trace）のボタン ----
    const LIGHT = 'enum Color { Red, Green, Blue }\nsig Light {\n  var c: one Color,\n}\ninit { all l: Light | l.c in Red + Green }\naction paint[l: Light, k: Color] { l.c\' = k }\nassert NeverBlue { always all l: Light | l.c != Blue }\nrun { some l: Light | eventually l.c = Blue } for 2 Light, 3 steps\ncheck NeverBlue for 2 Light, 4 steps\n';
    // 文字色と背景色のコントラスト比（computed の rgb() どうし）
    const contrastText = (page, fgSel, bgSel) => page.evaluate(([fgSel, bgSel]) => {
      const parse = (v) => { const m = v.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/); return m ? [m[1], m[2], m[3]].map(Number) : null; };
      const lum = (c) => { const f = (x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
      const fg = document.querySelector(fgSel), bg = document.querySelector(bgSel);
      if (!fg || !bg) return null;
      const a = parse(getComputedStyle(fg).color), b = parse(getComputedStyle(bg).backgroundColor);
      if (!a || !b) return { error: `${getComputedStyle(fg).color} / ${getComputedStyle(bg).backgroundColor}` };
      const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
      return { ratio: (hi + 0.05) / (lo + 0.05) };
    }, [fgSel, bgSel]);
    const exploreScenario = async (tag, scheme, viewport) => {
      const ctx = await browser.newContext({ colorScheme: scheme, viewport, deviceScaleFactor: viewport.width < 600 ? 2 : 1 });
      const page = await ctx.newPage();
      page.on('pageerror', (e) => errors.push(String(e)));
      page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
      await page.goto(url);
      await page.waitForSelector('html[data-ready="1"]');
      const overflow = () => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      const run = async (label) => {
        await page.selectOption('#cmd', { label });
        await page.click('#run');
        await page.waitForSelector('#result article.result');
        await page.waitForFunction(() => !document.getElementById('run').disabled);
      };
      const pillCount = () => page.locator('.stepper .pill').count();
      const pill = (i) => page.locator('.stepper .pill').nth(i).click();
      const stateNo = async () => Number(/状態 (\d+) \//.exec(await page.textContent('[data-testid="state-label"]'))[1]);
      // 全状態の中身（状態ごとの関係の表・操作・ループの説明）。状態を送って読むので、終わったら元の状態に戻す
      const snap = async () => {
        const keep = await stateNo();
        const n = await pillCount();
        const out = [];
        for (let i = 0; i < n; i++) {
          await pill(i);
          out.push({
            label: (await page.textContent('[data-testid="state-label"]')).replace(/\s+/g, ' '),
            rel: await page.locator(`h3:has-text("状態 ${i} の関係") + .table-wrap`).innerText(),
            loop: (await page.locator('#result .loopnote').allInnerTexts()).join('|'),
          });
        }
        await pill(keep);
        return out;
      };
      const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
      const explore = async (op) => {
        await page.click(`.explore-btn[data-op="${op}"]`);
        await page.waitForFunction(() => document.documentElement.dataset.exploring === undefined);
      };
      const status = () => page.textContent('[data-testid="explore-status"]');
      const btn = (op) => page.locator(`.explore-btn[data-op="${op}"]`);

      // --- 時相の仕様（check）: ボタンの出し分け・fork・new init・new trace・new config
      await page.fill('#src', LIGHT);
      await page.waitForFunction(() => document.querySelectorAll('#cmd option').length === 3);
      await run('1: check NeverBlue');
      expect(`[${tag}] 探索: 反例あり`, (await page.textContent('#result .badge')).includes('反例あり'));
      expect(`[${tag}] 探索: 時相の仕様では 4 つのボタン`, (await page.locator('.explore-btn').count()) === 4);
      expect(`[${tag}] 探索: 最初は元の解（印なし）で「元の解に戻る」は出ない`, (await page.locator('[data-testid="explore-chip"]').count()) === 0 && !(await page.locator('.explore-back').isVisible()));
      expect(`[${tag}] 探索: fork のボタンはいま見ている状態（0）を K にする`, (await btn('fork').textContent()).includes('状態 0 までは同じ'));
      const base = await snap();
      expect(`[${tag}] 探索: 反例は 2 状態`, base.length === 2, JSON.stringify(base));
      const baseNodes = await page.locator('svg.graph .node[data-atom]').count();
      await page.screenshot({ path: path.join(outDir, `explore-1-base-${tag}.png`), fullPage: true });

      // fork 1: 状態 1 までは同じで、戻り先だけが違う。ボタンの文言は見ている状態に追従する
      await pill(1);
      expect(`[${tag}] 探索: 状態を送ると fork のボタンの K も変わる`, (await btn('fork').textContent()).includes('状態 1 までは同じ'));
      await explore('fork');
      expect(`[${tag}] 探索: fork で解が入れ替わる（印が出る）`, (await page.locator('[data-testid="explore-chip"]').count()) === 1 && (await page.locator('.explore-back').isVisible()));
      expect(`[${tag}] 探索: fork の結果は fork した状態（1）を開く`, (await stateNo()) === 1, String(await stateNo()));
      expect(`[${tag}] 探索: 状況の知らせ`, (await status()).includes('状態 0〜1 は同じ'), await status());
      const f1 = await snap();
      expect(`[${tag}] 探索: fork 1 は状態 0〜1 が元の解と同じ（表・操作）`, same(f1.map((x) => [x.label.replace(/\/ \d+/, ''), x.rel]), base.map((x) => [x.label.replace(/\/ \d+/, ''), x.rel])), JSON.stringify([f1, base]));
      expect(`[${tag}] 探索: fork 1 は先（戻り先）が違う`, f1[1].loop !== base[1].loop && f1[1].loop.includes('状態 1 に戻り'), `${f1[1].loop} / ${base[1].loop}`);
      expect(`[${tag}] 探索: 尽きたので fork のボタンは無効（取り消し線）で、これで全部と知らせる`, (await btn('fork').isDisabled()) && (await btn('fork').getAttribute('data-done')) === '1' && (await status()).includes('これで全部'), await status());
      await page.screenshot({ path: path.join(outDir, `explore-2-fork-${tag}.png`), fullPage: true });

      // いまの解（fork の結果）を元に、経路を変える。同じボタンをもう一度押すと次の別の解
      await pill(0);
      await explore('new_trace');
      const t1 = await snap();
      expect(`[${tag}] 探索: 探索の結果からさらに探せる（経路が違う・初期状態は同じ）`, same(t1[0].rel, f1[0].rel) && !same(t1.map((x) => x.loop + x.label), f1.map((x) => x.loop + x.label)), JSON.stringify([t1, f1]));
      expect(`[${tag}] 探索: 道筋の表示`, (await page.textContent('[data-testid="explore-trail"]')).includes('元のインスタンス → fork 1（1 番目） → new trace（1 番目）'), await page.textContent('[data-testid="explore-trail"]'));
      expect(`[${tag}] 探索: 同じ操作のボタンは「次の別の解」になる`, (await btn('new_trace').textContent()).includes('次の別のインスタンス'));
      await explore('new_trace');
      const t2 = await snap();
      expect(`[${tag}] 探索: もう一度押すと、さっきとも違う別の解`, same(t2[0].rel, t1[0].rel) && !same(t2.map((x) => x.loop + x.label), t1.map((x) => x.loop + x.label)), JSON.stringify([t2, t1]));
      expect(`[${tag}] 探索: 道筋は 2 番目に進む`, (await page.textContent('[data-testid="explore-trail"]')).includes('new trace（2 番目）'));

      // 元の解に戻る
      await page.click('.explore-back');
      const back = await snap();
      expect(`[${tag}] 探索: 「元の解に戻る」で元の解（印も消える）`, same(back, base) && (await page.locator('[data-testid="explore-chip"]').count()) === 0 && !(await page.locator('.explore-back').isVisible()));

      // new init: 初期状態が毎回違う。尽きるまで押す
      const inits = new Set([JSON.stringify(base[0].rel)]);
      let presses = 0;
      while ((await btn('new_init').getAttribute('data-done')) !== '1' && presses < 8) {
        await explore('new_init');
        presses++;
        const s0 = (await snap())[0].rel;
        if ((await status()).includes('もう別のインスタンスはありません')) break;
        expect(`[${tag}] 探索: new init は初期状態が違う解（${presses} 回目）`, !inits.has(JSON.stringify(s0)), s0);
        inits.add(JSON.stringify(s0));
      }
      expect(`[${tag}] 探索: new init は複数の初期状態を順に返し、尽きて止まる`, inits.size >= 3 && (await btn('new_init').getAttribute('data-done')) === '1' && (await btn('new_init').isDisabled()), `${inits.size} ${presses}`);
      await page.screenshot({ path: path.join(outDir, `explore-3-init-exhausted-${tag}.png`), fullPage: true });
      await page.click('.explore-back');

      // new config: 構造（Light の数）が違う
      await explore('new_config');
      expect(`[${tag}] 探索: new config は構造が違う（原子の数が変わる）`, (await page.locator('svg.graph .node[data-atom]').count()) !== baseNodes, `${await page.locator('svg.graph .node[data-atom]').count()} / ${baseNodes}`);

      // テーマと射影は、別の解に移っても保たれる
      await page.click('.explore-back');
      await page.click('#theme-panel > summary');
      await page.fill('#theme-json', JSON.stringify({ sigs: { Light: { color: '#0b3d91', shape: 'hexagon' } } }));
      await page.click('#theme-apply');
      await page.selectOption('.proj-sig', 'Color');
      const projAtom = await page.locator('.proj-atom option').first().textContent();
      expect(`[${tag}] 探索: 射影を選べた（Color = ${projAtom}）`, (await page.locator('.proj-note').count()) === 1);
      await pill(0);
      await explore('new_trace');
      expect(`[${tag}] 探索: 別の解でもテーマ（六角形）が効く`, (await page.locator('svg.graph .node[data-atom^="Light$"] polygon').count()) >= 1);
      expect(`[${tag}] 探索: 別の解でも射影（Color）が保たれる`, (await page.inputValue('.proj-sig')) === 'Color' && (await page.locator('.proj-note').count()) === 1);
      await page.screenshot({ path: path.join(outDir, `explore-4-theme-proj-${tag}.png`), fullPage: true });

      // 見た目: 横にはみ出さない・文字が読める
      expect(`[${tag}] 探索: 横にはみ出さない`, (await overflow()) <= 0, `overflow=${await overflow()}`);
      const cb = await contrastText(page, '.explore-btn:not(:disabled)', '.explore-btn:not(:disabled)');
      expect(`[${tag}] 探索: ボタンの文字が読める（コントラスト 4.5 以上）`, cb && cb.ratio >= 4.5, JSON.stringify(cb));
      const cs = await contrastText(page, '[data-testid="explore-status"]', '.explore');
      expect(`[${tag}] 探索: 状況の文字が読める（コントラスト 4.5 以上）`, cs && cs.ratio >= 4.5, JSON.stringify(cs));
      const ct = await contrastText(page, '[data-testid="explore-trail"]', '.explore');
      expect(`[${tag}] 探索: 道筋の文字が読める（コントラスト 4.5 以上）`, ct && ct.ratio >= 4.5, JSON.stringify(ct));
      if (viewport.width < 600) {
        const bw = await page.evaluate(() => Math.max(...[...document.querySelectorAll('.explore-btn')].map((b) => b.getBoundingClientRect().right)));
        expect(`[${tag}] 探索: スマホ幅でボタンが画面の中に収まる`, bw <= viewport.width, String(bw));
      }

      // --- 尽きたとき（order.uso の run は初期状態が 1 つだけ）
      await page.click('#ex-order');
      await run('3: run （無名）');
      expect(`[${tag}] 探索: order の run にもボタン`, (await page.locator('.explore-btn').count()) === 4);
      const o0 = await snap();
      await explore('new_init');
      expect(`[${tag}] 探索: 尽きたとき「もう別の解はありません」で、解はそのまま`, (await status()).includes('もう別のインスタンスはありません') && same(await snap(), o0), await status());
      expect(`[${tag}] 探索: 尽きた操作のボタンは無効になる`, (await btn('new_init').isDisabled()) && (await btn('new_init').getAttribute('data-done')) === '1');
      expect(`[${tag}] 探索: ほかのボタンは使える`, !(await btn('new_config').isDisabled()) && !(await btn('fork').isDisabled()));
      await page.screenshot({ path: path.join(outDir, `explore-5-exhausted-${tag}.png`), fullPage: true });

      // --- 時相でない仕様（perm）: 構造を変えるボタンだけ
      await page.click('#ex-perm');
      await run('0: check StaffCannotReadSecret');
      expect(`[${tag}] 探索: 時相でない仕様は「構造を変える」だけ`, (await page.locator('.explore-btn').count()) === 1 && (await btn('new_config').count()) === 1 && (await page.locator('.explore-btn[data-op="fork"], .explore-btn[data-op="new_init"], .explore-btn[data-op="new_trace"]').count()) === 0);
      expect(`[${tag}] 探索: 時相でないことの説明`, (await page.textContent('[data-testid="explore-trail"]')).includes('時相でない仕様'));
      const p0 = await page.locator('h3:text-is("関係") + .table-wrap').innerText();
      await explore('new_config');
      expect(`[${tag}] 探索: 別の構造の反例に移る`, (await page.textContent('#result .badge')).includes('反例あり') && (await page.locator('[data-testid="explore-chip"]').count()) === 1 && (await page.locator('h3:text-is("関係") + .table-wrap').innerText()) !== p0);
      await explore('new_config');
      expect(`[${tag}] 探索: もう一度押すと、さらに別の解`, (await page.textContent('[data-testid="explore-trail"]')).includes('new config（2 番目）'));
      await page.screenshot({ path: path.join(outDir, `explore-6-static-${tag}.png`), fullPage: true });

      // --- 出さないもの: 反例なし・deadlock・無界の検査・帰納性
      await page.click('#ex-order');
      await run('0: check ShippedIsFinal');
      expect(`[${tag}] 探索: 反例なしにはボタンがない`, (await page.locator('.explore').count()) === 0);
      await run('2: check deadlock');
      expect(`[${tag}] 探索: deadlock にはボタンがない`, (await page.locator('.explore').count()) === 0);
      await page.fill('#src', fs.readFileSync(path.join(__dirname, '..', 'crates/uso800-core/tests/inductive/mutex.uso'), 'utf8'));
      await page.waitForFunction(() => document.querySelectorAll('#cmd option').length === 5);
      await run('1: check Mutex');
      expect(`[${tag}] 探索: check inductive にはボタンがない`, (await page.locator('.explore').count()) === 0, await page.textContent('#result .badge'));
      await ctx.close();
    };
    await exploreScenario('light', 'light', { width: 1280, height: 900 });
    await exploreScenario('dark', 'dark', { width: 1280, height: 900 });
    await exploreScenario('phone', 'light', { width: 375, height: 800 });

    // 探索の「止める」: Worker の中で重い呼び出しを止められる。止めたあとも探索・検査ができる
    {
      const ctx = await browser.newContext({ colorScheme: 'light', viewport: { width: 1280, height: 900 } });
      // 重い探索の代わりに、Worker の中の explore を 8 秒の同期の待ちに差し替える（wasm の同期呼び出しと同じく、メッセージを受け付けない）
      // 1 回目の読み込みはメインスレッド、2 回目が最初の Worker、3 回目が「止めた」あとに作り直した Worker
      let loads = 0;
      await ctx.route('**/uso800.mjs', async (route) => {
        const res = await route.fetch();
        let body = await res.text();
        if (++loads === 2) body = body.replace('async explore(src, req) {', 'async explore(src, req) {\n      { const t = Date.now(); while (Date.now() - t < 8000) { /* 同期の待ち */ } }');
        await route.fulfill({ response: res, body, headers: { ...res.headers(), 'content-type': 'text/javascript' } });
      });
      const page = await ctx.newPage();
      page.on('pageerror', (e) => errors.push(String(e)));
      page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
      await page.goto(url);
      await page.waitForSelector('html[data-ready="1"]');
      await page.fill('#src', LIGHT);
      await page.waitForFunction(() => document.querySelectorAll('#cmd option').length === 3);
      await page.selectOption('#cmd', { label: '1: check NeverBlue' });
      await page.click('#run');
      await page.waitForSelector('.explore-btn');
      await page.click('.explore-btn[data-op="new_trace"]');
      await page.waitForSelector('html[data-exploring="1"]');
      expect('探索を止める: 探索中は止めるボタンが出て、ボタンと実行は無効', (await page.locator('.explore-stop').isVisible()) && (await page.locator('.explore-btn[data-op="new_init"]').isDisabled()) && (await page.locator('#run').isDisabled()));
      const t1 = await page.textContent('[data-testid="explore-status"]');
      await page.waitForTimeout(1200);
      const t2 = await page.textContent('[data-testid="explore-status"]');
      expect('探索を止める: 探索中も経過時間が進む（画面は固まらない）', t1 !== t2 && (await page.getAttribute('html', 'data-exploring')) === '1', `${t1} / ${t2}`);
      const tt = Date.now();
      await page.fill('#src', LIGHT + '// 探索中に編集\n');
      expect('探索を止める: 探索中も入力できる', Date.now() - tt < 1500);
      await page.screenshot({ path: path.join(outDir, 'explore-7-running.png'), fullPage: true });
      await page.click('.explore-stop');
      await page.waitForFunction(() => document.documentElement.dataset.exploring === undefined);
      expect('探索を止める: 止めたと表示され、解はそのまま', (await page.textContent('[data-testid="explore-status"]')).includes('止めました') && (await page.locator('[data-testid="explore-chip"]').count()) === 0);
      expect('探索を止める: ボタンと実行が戻る', !(await page.locator('.explore-btn[data-op="new_init"]').isDisabled()) && !(await page.locator('#run').isDisabled()) && !(await page.locator('.explore-stop').isVisible()));
      // 止めたあと（Worker は作り直された）、また探索も検査もできる
      await page.fill('#src', LIGHT);
      await page.click('.explore-btn[data-op="new_init"]');
      await page.waitForFunction(() => document.documentElement.dataset.exploring === undefined);
      expect('探索を止める: 止めたあとにまた探索できる', (await page.locator('[data-testid="explore-chip"]').count()) === 1, await page.textContent('[data-testid="explore-status"]'));
      await page.click('#run');
      await page.waitForFunction(() => !document.getElementById('run').disabled && document.querySelector('#result .explore-btn') && !document.querySelector('[data-testid="explore-chip"]'));
      expect('探索を止める: 止めたあとにまた検査できる', (await page.textContent('#result .badge')).includes('反例あり'));
      await ctx.close();
    }

    // スマートフォンの幅
    const phone = await browser.newContext({ viewport: { width: 375, height: 800 }, deviceScaleFactor: 2, colorScheme: 'light' });
    const page = await phone.newPage();
    await page.goto(url);
    await page.waitForSelector('html[data-ready="1"]');
    await page.click('#ex-order');
    await page.selectOption('#cmd', { label: '3: run （無名）' });
    await page.click('#run');
    await page.waitForSelector('#result article.result');
    await page.waitForSelector('svg.graph');
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect('スマートフォン幅: ページが横にはみ出さない', overflow <= 0, `overflow=${overflow}`);
    await page.screenshot({ path: path.join(outDir, 'order-phone.png'), fullPage: true });
    await phone.close();

    // イシュー #22: 静的な反例の部分式の値（明るい・暗い・スマホ幅）
    for (const [tag, scheme, viewport] of [['light', 'light', { width: 1280, height: 900 }], ['dark', 'dark', { width: 1280, height: 900 }], ['phone', 'dark', { width: 375, height: 800 }]]) {
      const ctx = await browser.newContext({ colorScheme: scheme, viewport, deviceScaleFactor: viewport.width < 600 ? 2 : 1 });
      const pg = await ctx.newPage();
      pg.on('pageerror', (e) => errors.push(String(e)));
      await pg.goto(url);
      await pg.waitForSelector('html[data-ready="1"]');
      await pg.fill('#src', 'sig Node { next: lone Node }\nsig Root extends Node {}\nassert Chain { some Root and no Root.next and (all n: Node | lone n.next) and #Node > 2 }\ncheck Chain for 3\n');
      await pg.click('#run');
      await pg.waitForSelector('#result article.result');
      await pg.waitForFunction(() => !document.getElementById('run').disabled);
      expect(`[${tag}] 静的な反例: 部分式の表が出る`, (await pg.locator('#result .subterm-false').count()) === 2 && (await pg.locator('#result .subterm-true').count()) === 2);
      const g = await greens(pg);
      expect(`[${tag}] 静的な反例: 画面に緑がない`, g.length === 0, g.join(' '));
      const ov = await pg.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(`[${tag}] 静的な反例: ページが横にはみ出さない`, ov <= 0, `overflow=${ov}`);
      await pg.screenshot({ path: path.join(outDir, `subterms-${tag}.png`), fullPage: true });
      await ctx.close();
    }
  } finally {
    await browser.close();
    server.close();
  }
  expect('コンソールにエラーが出ない', errors.length === 0, errors.join(' / '));
  console.log(`スクリーンショット: ${outDir}`);
  process.exit(failed ? 1 : 0);
})();
