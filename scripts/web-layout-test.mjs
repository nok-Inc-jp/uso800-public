// web/index.html の図の配置（layoutGraph）のテスト（node。ブラウザは要らない）。
//
//   node scripts/web-layout-test.mjs
//
// index.html の `LAYOUT-BEGIN` から `LAYOUT-END` までは DOM に触らない純粋な計算なので、取り出して動かす。
// 確かめること: (1) 原子どうしが重ならない（長方形の間にすき間がある）、(2) 同じ入力なら同じ配置、
// (3) 辺の交差が少ない（輪は 0）、(4) 同じ sig の原子がまとまる、(5) 空・1 個・つながりのない原子、
// (6) 大きなインスタンスでも時間内に重なりなく終わる。
// Round 17: `THEME-BEGIN`〜`THEME-END`（テーマの検証・射影・図にするものの組み立て）も取り出して確かめる。
// (7) テーマの値の検証、(8) 射影が定義どおり（その原子を含むタプルから、その列を除いたもの）、(9) 隠す・属性・色・形が図に反映される、
// (10) テーマで原子の大きさが変わっても（属性の行・楕円・六角形・short）重ならない。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const html = fs.readFileSync(path.join(root, 'web', 'index.html'), 'utf8');
const m = html.match(/\/\* LAYOUT-BEGIN[\s\S]*?\/\* LAYOUT-END \*\//);
if (!m) {
  console.error('web/index.html に LAYOUT-BEGIN / LAYOUT-END がありません');
  process.exit(2);
}
const tm = html.match(/\/\* THEME-BEGIN[\s\S]*?\/\* THEME-END \*\//);
if (!tm) {
  console.error('web/index.html に THEME-BEGIN / THEME-END がありません');
  process.exit(2);
}
const { layoutGraph, nodeSize, countCrossings, rng, normalizeTheme, sigStyle, fieldStyle, applyProjection, buildView, projectableSigs, fillCss, edgeCss, textOn } = new Function(
  `${m[0]}\n${tm[0]}\nreturn { layoutGraph, nodeSize, countCrossings, rng, normalizeTheme, sigStyle, fieldStyle, applyProjection, buildView, projectableSigs, fillCss, edgeCss, textOn };`,
)();

let failed = 0;
function expect(name, cond, detail = '') {
  console.log(`${cond ? 'ok  ' : 'FAIL'} ${name}${cond ? '' : ` ${detail}`}`);
  if (!cond) failed++;
}

const atom = (id, sig, extra = {}) => ({ id, label: id.replace('$', ''), sig, ...extra });
const make = (sig, n, extra) => Array.from({ length: n }, (_, i) => atom(`${sig}$${i}`, sig, extra));

/** 原子の長方形どうしの、いちばん小さいすき間（負なら重なり）。 */
function minGap(atoms, pos) {
  const sz = atoms.map(nodeSize);
  let g = Infinity;
  for (let i = 0; i < atoms.length; i++) {
    for (let j = i + 1; j < atoms.length; j++) {
      const gx = Math.abs(pos[i].x - pos[j].x) - (sz[i].w + sz[j].w) / 2;
      const gy = Math.abs(pos[i].y - pos[j].y) - (sz[i].h + sz[j].h) / 2;
      g = Math.min(g, Math.max(gx, gy));
    }
  }
  return g;
}
const edgeIdx = (atoms, pairs) => {
  const ix = new Map(atoms.map((a, i) => [a.id, i]));
  return pairs.map(([a, b]) => [ix.get(a), ix.get(b)]).filter(([a, b]) => a !== undefined && b !== undefined && a !== b);
};
const cross = (lay, atoms, pairs) => countCrossings(lay.pos, edgeIdx(atoms, pairs));
const inside = (lay, atoms) => {
  const sz = atoms.map(nodeSize);
  return lay.pos.every((p, i) => p.x - sz[i].w / 2 >= 0 && p.y - sz[i].h / 2 >= 0 && p.x + sz[i].w / 2 <= lay.W && p.y + sz[i].h / 2 <= lay.H);
};
const MIN = 8; // 原子どうしの最小のすき間（配置の GAP は 12）

// ---- 小さい題材 ----
const ring = make('N', 12);
const ringPairs = ring.map((a, i) => [a.id, ring[(i + 1) % 12].id]);
const lr = layoutGraph(ring, ringPairs);
expect(`輪 12: 原子が重ならない（すき間 >= ${MIN}）`, minGap(ring, lr.pos) >= MIN, `gap=${minGap(ring, lr.pos)}`);
expect('輪 12: 辺が交差しない', cross(lr, ring, ringPairs) === 0, `${cross(lr, ring, ringPairs)}`);
expect('輪 12: 全部が入れ物の中', inside(lr, ring));

const tree = make('T', 15);
const treePairs = tree.slice(1).map((a, i) => [tree[Math.floor(i / 2)].id, a.id]);
const lt = layoutGraph(tree, treePairs);
expect('二分木 15: 重ならない', minGap(tree, lt.pos) >= MIN, `gap=${minGap(tree, lt.pos)}`);
expect('二分木 15: 交差が 2 つ以下', cross(lt, tree, treePairs) <= 2, `${cross(lt, tree, treePairs)}`);

const grid = [];
const gridPairs = [];
for (let y = 0; y < 4; y++) for (let x = 0; x < 4; x++) grid.push(atom(`G$${y * 4 + x}`, 'G'));
for (let y = 0; y < 4; y++) {
  for (let x = 0; x < 4; x++) {
    if (x < 3) gridPairs.push([`G$${y * 4 + x}`, `G$${y * 4 + x + 1}`]);
    if (y < 3) gridPairs.push([`G$${y * 4 + x}`, `G$${(y + 1) * 4 + x}`]);
  }
}
const lg = layoutGraph(grid, gridPairs);
expect('格子 4x4: 重ならない', minGap(grid, lg.pos) >= MIN, `gap=${minGap(grid, lg.pos)}`);
expect('格子 4x4: 交差が 4 つ以下', cross(lg, grid, gridPairs) <= 4, `${cross(lg, grid, gridPairs)}`);

// ---- 決定性 ----
expect('同じ入力なら同じ配置', JSON.stringify(layoutGraph(ring, ringPairs)) === JSON.stringify(lr));
expect('辺の順番を変えても、重ならない配置になる', minGap(ring, layoutGraph(ring, [...ringPairs].reverse()).pos) >= MIN);

// ---- sig ごとのまとまり（perm.uso のような形）----
const users = make('User', 5), roles = make('Role', 4), docs = make('Doc', 6);
const permAtoms = [...users, ...roles, ...docs];
const permPairs = [];
users.forEach((u, i) => permPairs.push([u.id, roles[i % 4].id]));
roles.forEach((r, i) => { permPairs.push([r.id, docs[i].id]); permPairs.push([r.id, docs[i + 2].id]); });
const lp = layoutGraph(permAtoms, permPairs);
const dist = (a, b) => Math.hypot(lp.pos[a].x - lp.pos[b].x, lp.pos[a].y - lp.pos[b].y);
let intra = 0, ni = 0, inter = 0, nx = 0;
for (let i = 0; i < permAtoms.length; i++) {
  for (let j = i + 1; j < permAtoms.length; j++) {
    if (permAtoms[i].sig === permAtoms[j].sig) { intra += dist(i, j); ni++; } else { inter += dist(i, j); nx++; }
  }
}
expect('sig ごとにまとまる（同じ sig の平均距離 < 違う sig の平均距離）', intra / ni < inter / nx, `${(intra / ni).toFixed(0)} vs ${(inter / nx).toFixed(0)}`);
expect('3 つの sig: 重ならない', minGap(permAtoms, lp.pos) >= MIN);
expect('3 つの sig: 交差が 5 つ以下', cross(lp, permAtoms, permPairs) <= 5, `${cross(lp, permAtoms, permPairs)}`);

// ---- enum の値と one sig（order.uso のような形）----
const statuses = ['Unpaid', 'Paid', 'Shipped', 'Cancelled'].map((v) => ({ id: `Status$${v}`, label: v, sig: 'Status', enum: true }));
const orders = make('Order', 3), items = make('Item', 2);
const oAtoms = [...orders, ...items, ...statuses];
const oPairs = [];
orders.forEach((o, i) => { oPairs.push([o.id, statuses[i].id]); oPairs.push([o.id, items[i % 2].id]); });
const lo = layoutGraph(oAtoms, oPairs);
expect('enum と sig: 重ならない', minGap(oAtoms, lo.pos) >= MIN, `gap=${minGap(oAtoms, lo.pos)}`);
const ei = oAtoms.map((a, i) => (a.enum ? i : -1)).filter((i) => i >= 0);
let enumSpread = 0;
for (const i of ei) for (const j of ei) enumSpread = Math.max(enumSpread, Math.hypot(lo.pos[i].x - lo.pos[j].x, lo.pos[i].y - lo.pos[j].y));
expect('enum の値はまとまって置かれる', enumSpread < 420, `spread=${enumSpread.toFixed(0)}`);

// ---- 端の場合 ----
expect('原子 0 個', layoutGraph([], []).pos.length === 0);
const one = [atom('A$0', 'A')];
expect('原子 1 個: 入れ物の中', inside(layoutGraph(one, []), one));
const lonely = make('L', 9);
expect('つながりのない原子 9 個: 重ならない', minGap(lonely, layoutGraph(lonely, []).pos) >= MIN);
const s3 = make('S', 3);
const selfl = layoutGraph(s3, [['S$0', 'S$0'], ['S$0', 'S$1'], ['S$1', 'S$0'], ['S$2', 'S$9']]);
expect('自己ループ・双方向・未知の原子があっても動く', selfl.pos.length === 3 && selfl.pos.every((p) => Number.isFinite(p.x) && Number.isFinite(p.y)));

// ---- 大きなインスタンス ----
const rand = rng(7);
const big = [...make('A', 40), ...make('B', 40), ...make('C', 40), ...make('D', 30)];
const bigPairs = [];
for (let i = 0; i < 160; i++) {
  bigPairs.push([big[Math.floor(rand() * big.length)].id, big[Math.floor(rand() * big.length)].id]);
}
const t0 = performance.now();
const lb = layoutGraph(big, bigPairs);
const ms = performance.now() - t0;
expect(`大 150 原子・160 辺: 重ならない（${ms.toFixed(0)} ms）`, minGap(big, lb.pos) >= MIN, `gap=${minGap(big, lb.pos)}`);
expect('大 150 原子: 3 秒以内', ms < 3000, `${ms.toFixed(0)} ms`);
const huge = make('H', 400);
const hugePairs = huge.slice(1).map((a, i) => [huge[Math.floor(rand() * (i + 1))].id, a.id]);
const t1 = performance.now();
const lh = layoutGraph(huge, hugePairs);
const ms1 = performance.now() - t1;
expect(`巨大 400 原子: 重ならず、6 秒以内（${ms1.toFixed(0)} ms）`, minGap(huge, lh.pos) >= 4 && ms1 < 6000, `gap=${minGap(huge, lh.pos)} ${ms1.toFixed(0)}ms`);

// ---- Round 17: テーマ ----
{
  const ok = normalizeTheme({ version: 1, defaults: { label: 'short' }, sigs: { Order: { color: '#102030', shape: 'hexagon', name: '注文', hide: false } }, fields: { 'Order.status': { as: 'attr', style: 'dashed' } } });
  expect('テーマ: 正しい値は通る', ok.errors.length === 0 && ok.warnings.length === 0, JSON.stringify(ok));
  const bad = normalizeTheme({ sigs: { A: { color: 'red', shape: 'star', hide: 1, label: 'x' } }, fields: { f: { as: 'node', style: 'wavy', color: '#12' } } });
  expect('テーマ: 誤った値は 1 つずつエラー（色・形・hide・label・as・style・色）', bad.errors.length === 7, JSON.stringify(bad.errors));
  expect('テーマ: エラーに場所が書いてある', bad.errors.some((e) => e.startsWith('sigs.A.color')) && bad.errors.some((e) => e.startsWith('fields.f.as')));
  const unk = normalizeTheme({ sigs: { A: { colour: 'c1' } }, extra: 1 });
  expect('テーマ: 知らないキーは警告だけ', unk.errors.length === 0 && unk.warnings.length === 2, JSON.stringify(unk));
  expect('テーマ: オブジェクト以外・version 違いはエラー', normalizeTheme([]).errors.length === 1 && normalizeTheme({ version: 2 }).errors.length === 1);
  const th = normalizeTheme({ defaults: { label: 'short', field: 'attr' }, sigs: { Order: { name: '注文' } }, fields: { status: { as: 'edge' }, 'Order.status': { color: 'c3' } } }).theme;
  expect('テーマ: sig の既定値（表示名・ラベルの既定）', sigStyle(th, 'Order').name === '注文' && sigStyle(th, 'Order').label === 'short' && sigStyle(th, 'Item').name === 'Item');
  expect('テーマ: Owner.name の指定が先（見つかったほうだけを使う）', fieldStyle(th, 'Order', 'status').color === 'c3' && fieldStyle(th, 'Order', 'status').as === 'attr');
  expect('テーマ: name だけの指定は持ち主を問わない', fieldStyle(th, 'Cart', 'status').as === 'edge' && fieldStyle(th, 'Cart', 'other').as === 'attr');
  expect('色: 暗い表示のための混ぜ方（--cmix）とパレット名', fillCss('#112233', 0).includes('var(--cmix)') && fillCss('c4', 0) === 'var(--c4)' && fillCss(undefined, 9) === 'var(--c1)' && edgeCss('c0').includes('#2c4478'));
  expect('色: 濃い塗りの上は白い字、薄い塗りの上は黒い字', textOn('#0b3d91') === '#ffffff' && textOn('#fff3b0') === '#1a1a1a');
}

// ---- Round 17: 射影（Rust の dot_cmd.rs と同じ題材・同じ定義） ----
const timedAtoms = [
  atom('Order$0', 'Order'), atom('Order$1', 'Order'), atom('Item$0', 'Item'),
  atom('Time$0', 'Time', { label: 'T0' }), atom('Time$1', 'Time', { label: 'T1' }),
  atom('Status$Open', 'Status', { label: 'Open', enum: true }), atom('Status$Paid', 'Status', { label: 'Paid', enum: true }),
];
const timedRels = [
  { name: 'status', owner: 'Order', seq: false, tuples: [['Order$0', 'Status$Open', 'Time$0'], ['Order$0', 'Status$Paid', 'Time$1'], ['Order$1', 'Status$Open', 'Time$0'], ['Order$1', 'Status$Open', 'Time$1']] },
  { name: 'next', owner: 'Time', seq: false, tuples: [['Time$0', 'Time$1']] },
  { name: 'items', owner: 'Order', seq: false, tuples: [['Order$0', 'Item$0']] },
];
const tsort = (ts) => ts.map((t) => t.join('>')).sort();
{
  for (const t of ['Time$0', 'Time$1']) {
    const pj = applyProjection(timedAtoms, timedRels, [], [], [{ sig: 'Time', atomId: t }]);
    const want = timedRels[0].tuples.filter((x) => x.includes(t)).map((x) => x.filter((y) => y !== t));
    expect(`射影 ${t}: status は「その原子を含むタプルから、その列を除いたもの」`, JSON.stringify(tsort(pj.rels[0].tuples)) === JSON.stringify(tsort(want)), JSON.stringify(pj.rels[0].tuples));
    expect(`射影 ${t}: 関係のない items はそのまま`, pj.rels[2].tuples.length === 1 && pj.rels[2].tuples[0].length === 2);
    expect(`射影 ${t}: 射影した sig の原子は隠れる`, pj.hidden.has('Time$0') && pj.hidden.has('Time$1') && !pj.hidden.has('Order$0'));
  }
  const p0 = applyProjection(timedAtoms, timedRels, [], [], [{ sig: 'Time', atomId: 'Time$0' }]);
  expect('射影: Time$0 で next = {(T1)}（1 項になる）。印がつく', JSON.stringify(p0.rels[1].tuples) === '[["Time$1"]]' && p0.rels[1].mark === true);
  const p1 = applyProjection(timedAtoms, timedRels, [], [], [{ sig: 'Time', atomId: 'Time$1' }]);
  expect('射影: 2 つの射影を合わせると元の (持ち主, 値) をすべて覆う', JSON.stringify(tsort([...p0.rels[0].tuples, ...p1.rels[0].tuples])) === JSON.stringify(tsort([['Order$0', 'Status$Open'], ['Order$1', 'Status$Open'], ['Order$0', 'Status$Paid'], ['Order$1', 'Status$Open']])));
  const ord = applyProjection(timedAtoms, timedRels, [], [], [{ sig: 'Order', atomId: 'Order$0' }]);
  expect('射影: Order$0 で items = {(Item$0)}・status は時刻つきの 2 項', JSON.stringify(ord.rels[2].tuples) === '[["Item$0"]]' && ord.rels[0].tuples.length === 2 && ord.rels[0].tuples.every((t) => t.length === 2));
  const two = applyProjection(timedAtoms, timedRels, [], [], [{ sig: 'Time', atomId: 'Time$1' }, { sig: 'Order', atomId: 'Order$0' }]);
  expect('射影: 2 つの sig に順に射影できる', JSON.stringify(two.rels[0].tuples) === '[["Status$Paid"]]' && two.hidden.size === 4, JSON.stringify(two.rels[0]));
  // 変化の印（トレースの added・removed）も同じ関係として射影される
  const chg = applyProjection(timedAtoms, timedRels, [{ rel: 'status', tuple: ['Order$0', 'Status$Paid', 'Time$1'] }, { rel: 'items', tuple: ['Order$0', 'Item$0'] }], [{ rel: 'status', tuple: ['Order$1', 'Status$Open', 'Time$0'] }], [{ sig: 'Time', atomId: 'Time$1' }]);
  expect('射影: 変化の印も、その原子を含むものだけ・その列を除く（影響のない関係はそのまま）', JSON.stringify(chg.added) === JSON.stringify([{ rel: 'status', tuple: ['Order$0', 'Status$Paid'] }, { rel: 'items', tuple: ['Order$0', 'Item$0'] }]) && chg.removed.length === 0, JSON.stringify(chg));
  // 列（seq）: 持ち主に射影すると、添字ごとの 1 項の関係
  const seqAtoms = [atom('Box$0', 'Box'), atom('Item$0', 'Item'), atom('Item$1', 'Item'), atom('Int$0', 'Int', { label: '0' }), atom('Int$1', 'Int', { label: '1' })];
  const seqRels = [{ name: 'items', owner: 'Box', seq: true, tuples: [['Box$0', 'Int$0', 'Item$1'], ['Box$0', 'Int$1', 'Item$0']] }];
  const sq = applyProjection(seqAtoms, seqRels, [], [], [{ sig: 'Box', atomId: 'Box$0' }]);
  expect('射影: 列は持ち主に射影すると items[0]・items[1] の 1 項の関係', sq.rels.some((r) => r.name === 'items[0]' && JSON.stringify(r.tuples) === '[["Item$1"]]' && r.mark) && sq.rels.some((r) => r.name === 'items[1]'), JSON.stringify(sq.rels));
  expect('射影: 射影できる sig は原子がタプルに出てくるもの', JSON.stringify(projectableSigs(timedAtoms, [timedRels])) === JSON.stringify(['Order', 'Item', 'Time', 'Status']), JSON.stringify(projectableSigs(timedAtoms, [timedRels])));
}

// ---- Round 17: 図にするもの ----
{
  const th = normalizeTheme({
    sigs: { Status: { hide: true }, Order: { name: '注文', shape: 'hexagon', color: '#102030' }, Item: { label: 'short' } },
    fields: { status: { as: 'attr', name: '状態' }, items: { color: 'c5', style: 'dashed', name: '品' } },
  }).theme;
  const v = buildView(timedAtoms, timedRels, th);
  const ids = v.atoms.map((a) => a.id);
  expect('図: 隠した sig の原子は出ない', !ids.some((i) => i.startsWith('Status$')) && ids.includes('Order$0'));
  expect('図: 属性にしたフィールドは辺にしない', !v.edges.some((e) => e.rel === 'status' || e.rel === '状態'));
  const o0 = v.atoms.find((a) => a.id === 'Order$0');
  expect('図: 属性の行（値は 2 列目以降を → でつなぐ。隠した sig の値も属性には出る）', o0.extra.map((e) => e.text).join('|') === '状態: Open→T0, Paid→T1', JSON.stringify(o0.extra));
  expect('図: 表示名・形・色・short が原子に入る', o0.sigName === '注文' && o0.shape === 'hexagon' && o0.color === '#102030' && v.atoms.find((a) => a.id === 'Item$0').short === true);
  const items = v.edges.find((e) => e.rel === '品');
  expect('図: 辺の表示名・色・線の種類', items && items.color === 'c5' && items.line === 'dashed' && items.from === 'Order$0' && items.to === 'Item$0', JSON.stringify(v.edges));
  // 重なり: 属性の行・楕円・六角形・short が混ざっても、原子は重ならない
  const lay = layoutGraph(v.atoms, v.pairs);
  expect(`図の配置: テーマで大きさが変わっても重ならない（gap=${minGap(v.atoms, lay.pos).toFixed(1)}）`, minGap(v.atoms, lay.pos) >= MIN && inside(lay, v.atoms));
  const plain = buildView(timedAtoms, timedRels, normalizeTheme({}).theme);
  expect('図: テーマなしは全原子・2 項の辺だけ', plain.atoms.length === 7 && plain.edges.length === 2 && plain.atoms.every((a) => a.extra.length === 0));
  // 大きさ
  const base = nodeSize(atom('A$0', 'A'));
  const hex = nodeSize({ ...atom('A$0', 'A'), shape: 'hexagon' });
  const ell = nodeSize({ ...atom('A$0', 'A'), shape: 'ellipse' });
  const sh = nodeSize({ ...atom('A$0', 'A'), short: true });
  const ex = nodeSize({ ...atom('A$0', 'A'), extra: [{ text: 'status: Open→T0, Paid→T1', kind: 'norm' }, { text: 'x: y', kind: 'norm' }] });
  expect('大きさ: 楕円・六角形は広い、short は低い、属性の行は高さと幅を増やす', ell.w > base.w && ell.h > base.h && hex.w > base.w && sh.h < base.h && ex.h === base.h + 26 && ex.w > base.w, JSON.stringify({ base, hex, ell, sh, ex }));
  expect('大きさ: トレースの extraBox は最大の行数・長さで固定される', nodeSize({ ...atom('A$0', 'A'), extra: [], extraBox: { n: 3, len: 30 } }).h === base.h + 39);
  // 同じ入力なら同じ配置（テーマがあっても決定的）
  const lay2 = layoutGraph(v.atoms, v.pairs);
  expect('図の配置: テーマがあっても決定的', JSON.stringify(lay.pos) === JSON.stringify(lay2.pos));
}
{
  // 大きなインスタンス + 属性の行: 重ならずに終わる
  const th = normalizeTheme({ sigs: { A: { shape: 'ellipse' }, B: { shape: 'hexagon', name: 'ビー' }, C: { label: 'short' } }, fields: { f: { as: 'attr' } } }).theme;
  const as = [...make('A', 20), ...make('B', 20), ...make('C', 20)];
  const rs = [{ name: 'f', owner: 'A', seq: false, tuples: as.slice(0, 20).map((a, i) => [a.id, as[20 + (i % 20)].id]) },
    { name: 'g', owner: 'B', seq: false, tuples: as.slice(20, 40).map((a, i) => [a.id, as[40 + ((i * 7) % 20)].id]) }];
  const v = buildView(as, rs, th);
  const lay = layoutGraph(v.atoms, v.pairs);
  expect('図の配置: テーマつき 60 原子（属性の行つき）も重ならない', minGap(v.atoms, lay.pos) >= MIN, `gap=${minGap(v.atoms, lay.pos)}`);
}

console.log(failed ? `FAILED (${failed})` : 'ok');
process.exit(failed ? 1 : 0);
