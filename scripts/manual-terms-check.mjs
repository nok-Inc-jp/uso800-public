#!/usr/bin/env node
// 人が読む日本語の表記のゆれを調べる。決まりは docs/manual/terms.md。
// 使い方: node scripts/manual-terms-check.mjs [ファイルかディレクトリ ...]
//   既定は、仕様書（docs/manual）・プラグインの文書（plugin）・ブラウザ版の画面（web）・Rust のソースの文字列（crates/*/src）
//
// - Markdown: コードブロック（```uso など）と、`...` のインラインコードは調べない。CLI の出力（```text）と Mermaid の図は調べる
// - Rust・Lean（lean/Uso800 の #uso800 の表示）: 文字列リテラルの中だけを調べる（コメント・識別子・tests は調べない）。英字の決まり（atom など）は JSON のキーと重なるので外す
// - リンク先（](...)）と HTML のコメント・アンカーは調べない
// - 行に <!-- 表記: 例外 -->（Rust・HTML では「表記: 例外」というコメント）がある行は調べない
// - terms.md（決まりそのもの）は調べない
import fs from 'node:fs';
import path from 'node:path';

const RULES = [
  { re: /世界/g, use: 'インスタンス' },
  // 「解」はインスタンスの意味では使わない。SAT ソルバーの答えの意味で、しくみ・証明の用語集でだけ使う。
  // 解く・解か・解け・解き（動詞）、理解・分解・解決・解説・構文解析などは対象外。
  {
    re: /(?<![理分読見正誤難図求])解(?![決説析釈消除放体答かきくけこ])/g,
    use: 'インスタンス（SAT ソルバーの答えなら、しくみ・証明の用語集だけで「解」）',
    except: ['glossary/05-internals.md', 'glossary/06-proof.md'],
  },
  { re: /モデル/g, use: 'インスタンス（仕様全体なら「仕様」）' },
  { re: /状態の列/g, use: 'トレース' },
  { re: /(長い|短い|無限の|無限に続く|有限の|公平な|公平でない|意地悪な|置き去りになる|見える|続ける|起きない|という)実行/g, use: 'トレース（「実行」は操作・コマンドを実行する意味だけ）' },
  { re: /実行(の例|の列|全体)/g, use: 'トレース' },
  { re: /ステップ(?!数)/g, use: '遷移（`N steps` の名前なら「ステップ数」）' },
  { re: /歩/g, use: '遷移' },
  { re: /範囲/g, use: 'スコープ（量化子・引数の動く集合なら「定義域」、整数なら「表せる数」）' },
  { re: /アトム/g, use: '原子' },
  { ascii: true, re: /(?<!（)\batoms?\b/g, use: '原子（JSON のキーならコードとして書く。英語を添えるなら「原子（atom）」）' },
  { re: /タプル/g, use: '組' },
  { re: /(?<!sig（)シグネチャ/g, use: 'sig' },
  { re: /(?<!グ)ループ/g, use: '輪' },
  { re: /スタッタリング/g, use: 'stuttering' },
  { ascii: true, re: /(?<!矛盾の原因（)unsat core/g, use: '矛盾の原因（初出だけ「矛盾の原因（unsat core）」）' },
  { re: /不充足コア/g, use: '矛盾の原因' },
  { re: /(?<!スタック)オーバーフロー/g, use: '桁あふれ' },
  { re: /有界検査|有界モデル検査/g, use: '有界の検査' },
  { re: /フェアネス/g, use: '公平性' },
  { re: /パース/g, use: '構文解析' },
  { re: /型チェック/g, use: '型検査' },
  { re: /エクスポート/g, use: '書き出し' },
];

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const args = process.argv.slice(2);
// 既定: 仕様書・プラグインの文書・人が読む文字列（Rust のソースの文字列・ブラウザ版の画面）
const DEFAULT_TARGETS = ['docs/manual', 'docs/guide', 'README.md', 'plugin', 'web/index.html', 'web/README.md', 'crates', 'lean/Uso800'];
// crates の下で調べないもの: 自己検査のファザー（人が読む文字列ではない）
const targets = (args.length ? args : DEFAULT_TARGETS).map((t) => path.resolve(root, t));

// 調べるファイル。crates の下は src の .rs だけ（tests・benches・fuzz の題材は除く）
function list(p) {
  if (!fs.existsSync(p)) return [];
  const st = fs.statSync(p);
  if (st.isFile()) return /\.(md|rs|html|lean)$/.test(p) ? [p] : [];
  const name = path.basename(p);
  if (p.split(path.sep).slice(-3).join('/') === 'plugin/evals/results') return []; // eval の出力（手元で作る。コミットしない）
  if (['target', 'node_modules', 'tests', 'benches', 'fuzz', 'corpus', 'uso800-fuzz', 'examples'].includes(name)) return [];
  return fs.readdirSync(p).sort().flatMap((n) => list(path.join(p, n)));
}

// 調べない部分を、同じ長さの空白に置き換える（列の位置を保つ）
const blank = (s) => s.replace(/[^\n]/g, ' ');
function prose(line) {
  return line
    .replace(/`[^`]*`/g, blank)
    .replace(/\]\([^)]*\)/g, blank)
    .replace(/<!--.*?-->/g, blank)
    .replace(/<a\s+id="[^"]*"><\/a>/g, blank);
}

let bad = 0;
let files = 0;
function report(file, lineNo, line, col, rules, rel) {
  for (const r of rules) {
    if (r.except && r.except.includes(rel)) continue;
    for (const hit of line.matchAll(r.re)) {
      if (col && (hit.index < col[0] || hit.index >= col[1])) continue;
      bad++;
      const ctx = line.slice(Math.max(0, hit.index - 14), hit.index + hit[0].length + 14).trim();
      console.log(`${path.relative(root, file)}:${lineNo}: 「${hit[0]}」→ ${r.use}  …${ctx}…`);
    }
  }
}

// Markdown: 文章・Mermaid の図・CLI の出力（```text）を調べる。ほかのコードブロックとインラインコードは調べない
function checkMarkdown(file) {
  const rel = path.relative(path.join(root, 'docs/manual'), file).split(path.sep).join('/');
  let fence = null;
  fs.readFileSync(file, 'utf8').split('\n').forEach((line, i) => {
    const m = line.match(/^\s*```(\S*)/);
    if (m) {
      fence = fence === null ? (m[1] || 'code') : null;
      return;
    }
    if (fence !== null && fence !== 'mermaid' && fence !== 'text') return;
    if (line.includes('<!-- 表記: 例外 -->')) return;
    // CLI の出力の中の英字（`minimize atoms` の atoms など）はキーワードなので、英字の決まりは文章にだけ使う
    if (fence === 'text') report(file, i + 1, line, null, NON_ASCII_RULES, rel);
    else report(file, i + 1, prose(line), null, RULES, rel);
  });
}

// Rust: 文字列リテラルの中だけを調べる（コメント・識別子は調べない）。英字の決まり（atom など）は JSON のキーと重なるので外す
function rustStrings(src, lean = false) {
  const out = []; // [開始, 終了)
  const lc = lean ? '--' : '//';
  const bo = lean ? '/-' : '/*';
  const bc = lean ? '-/' : '*/';
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (src.startsWith(lc, i)) { while (i < src.length && src[i] !== '\n') i++; continue; }
    if (src.startsWith(bo, i)) { const e = src.indexOf(bc, i + 2); i = e < 0 ? src.length : e + 2; continue; }
    if (c === "'") {
      const m = src.slice(i).match(/^'(\\.|\\u\{[0-9a-fA-F]+\}|[^\\'\n])'/u);
      i += m ? m[0].length : 1;
      continue;
    }
    const raw = lean ? null : src.slice(i).match(/^b?r(#*)"/);
    if (raw && (i === 0 || !/[A-Za-z0-9_]/.test(src[i - 1]))) {
      const close = '"' + raw[1];
      const s0 = i + raw[0].length;
      const e = src.indexOf(close, s0);
      out.push([s0, e < 0 ? src.length : e]);
      i = e < 0 ? src.length : e + close.length;
      continue;
    }
    if (c === '"') {
      let j = i + 1;
      while (j < src.length && src[j] !== '"') j += src[j] === '\\' ? 2 : 1;
      out.push([i + 1, j]);
      i = j + 1;
      continue;
    }
    i++;
  }
  return out;
}
const NON_ASCII_RULES = RULES.filter((r) => !r.ascii);
function checkRust(file) {
  const src = fs.readFileSync(file, 'utf8');
  const lean = file.endsWith('.lean');
  if (!/[^\x00-\x7f]/.test(src)) return;
  const starts = [0];
  for (let i = 0; i < src.length; i++) if (src[i] === '\n') starts.push(i + 1);
  const lines = src.split('\n');
  for (const [a, b] of rustStrings(src, lean)) {
    // 文字列が複数行にわたるときは、行ごとに切って調べる
    let ln = starts.findLastIndex((s) => s <= a);
    for (; ln < lines.length && starts[ln] < b; ln++) {
      if (lines[ln].includes('表記: 例外')) continue;
      const lo = Math.max(a, starts[ln]) - starts[ln];
      const hi = Math.min(b, starts[ln] + lines[ln].length) - starts[ln];
      report(file, ln + 1, lines[ln], [lo, hi], NON_ASCII_RULES, '');
    }
  }
}

// HTML（ブラウザ版の画面）: コメントを除いた全体を調べる
function checkHtml(file) {
  const src = fs.readFileSync(file, 'utf8').replace(/<!--[\s\S]*?-->/g, blank).replace(/\/\*[\s\S]*?\*\//g, blank);
  src.split('\n').forEach((line, i) => {
    if (line.includes('表記: 例外')) return;
    const code = line.replace(/(^|\s)\/\/.*$/, (m, p) => p + blank(m.slice(p.length)));
    report(file, i + 1, code, null, NON_ASCII_RULES, '');
  });
}

for (const file of targets.flatMap(list)) {
  if (path.basename(file) === 'terms.md') continue;
  files++;
  if (file.endsWith('.md')) checkMarkdown(file);
  else if (file.endsWith('.rs') || file.endsWith('.lean')) checkRust(file);
  else checkHtml(file);
}
console.log(`${files} 個のファイルで、表記の決まりに合わない所が ${bad} 個`);
process.exit(bad ? 1 : 0);
