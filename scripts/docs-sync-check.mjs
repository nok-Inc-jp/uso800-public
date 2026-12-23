#!/usr/bin/env node
// 実装と仕様書のずれを、機械的に調べる（2026-11-30。ユーザーの指示「実装と仕様のズレを絶対に無いようにする」）。
//
// 使い方: node scripts/docs-sync-check.mjs
//
// コードから名前の一覧を取り出し、仕様書（docs/manual/）と使い方の表示（uso800 --help）に載っているかを見る。
// 逆に、仕様書の一覧にあってコードにないものも見る。ずれが 1 つでもあれば終了コード 1。
//
//  1. 診断の番号（crates/*/src の "E0000" の形の文字列）と、5 章の診断の一覧（05-results.md）
//  2. MCP のツールの名前（uso800-mcp の #[tool(name = "…")]）と、6 章（06-commands.md）
//  3. 予約語（uso800-syntax の KEYWORDS）と、3 章（03-language.md）
//  4. 結果の status の値（uso800-core の Status::as_str）と、5 章
//  5. CLI のオプション（uso800-cli の *_cmd.rs と main.rs の "--…" の文字列）と、6 章・uso800 --help（main.rs の USAGE）
//  6. 結果の command.kind（uso800-core の TaskKind）と、MCP の出力の型（uso800-mcp の schema.rs）
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');
const problems = [];
const report = (what, msg) => problems.push(`${what}: ${msg}`);

// コメントを除いた Rust のソース（// の行コメントと /* */）。文字列の中の // は残す
function stripRustComments(src) {
  let out = '';
  let i = 0;
  let inStr = false;
  while (i < src.length) {
    const c = src[i];
    if (inStr) {
      out += c;
      if (c === '\\') {
        out += src[i + 1] ?? '';
        i += 2;
        continue;
      }
      if (c === '"') inStr = false;
      i++;
      continue;
    }
    if (c === '"') {
      inStr = true;
      out += c;
      i++;
      continue;
    }
    if (c === '/' && src[i + 1] === '/') {
      while (i < src.length && src[i] !== '\n') i++;
      continue;
    }
    if (c === '/' && src[i + 1] === '*') {
      const end = src.indexOf('*/', i + 2);
      i = end < 0 ? src.length : end + 2;
      continue;
    }
    out += c;
    i++;
  }
  return out;
}

function rustFiles(dir) {
  const out = [];
  const walk = (d) => {
    for (const e of fs.readdirSync(d, { withFileTypes: true })) {
      const p = path.join(d, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.name.endsWith('.rs')) out.push(p);
    }
  };
  walk(path.join(root, dir));
  return out;
}

// ---------- 1. 診断の番号 ----------
{
  const codes = new Set();
  for (const crate of fs.readdirSync(path.join(root, 'crates'))) {
    const src = path.join('crates', crate, 'src');
    if (!fs.existsSync(path.join(root, src)) || crate === 'uso800-fuzz') continue;
    for (const f of rustFiles(src)) {
      // テストのモジュール（#[cfg(test)] 以降）は数えない
      let s = stripRustComments(fs.readFileSync(f, 'utf8'));
      const t = s.indexOf('#[cfg(test)]');
      if (t >= 0) s = s.slice(0, t);
      for (const m of s.matchAll(/"(E\d{4})"/g)) codes.add(m[1]);
    }
  }
  const doc = read('docs/manual/05-results.md');
  const rows = [...doc.matchAll(/^\|\s*`(E\d{4})`\s*\|(.*)$/gm)];
  const listed = new Map(rows.map((m) => [m[1], m[2]]));
  for (const c of [...codes].sort()) {
    if (!listed.has(c)) report('診断の番号', `${c} がコードにあるが、05-results.md の一覧にない`);
  }
  for (const [c, rest] of listed) {
    if (!codes.has(c) && !/欠番|出しません|出さない/.test(rest)) {
      report('診断の番号', `${c} が 05-results.md の一覧にあるが、コードにない（使わない番号なら「欠番」と書く）`);
    }
  }
}

// ---------- 2. MCP のツール ----------
{
  const src = read('crates/uso800-mcp/src/server.rs');
  const tools = [...src.matchAll(/#\[tool\(\s*name\s*=\s*"([a-z_]+)"/g)].map((m) => m[1]);
  const doc = read('docs/manual/06-commands.md');
  for (const t of tools) {
    if (!doc.includes(`\`${t}\``)) report('MCP のツール', `${t} が 06-commands.md にない`);
  }
  const count = tools.length;
  const counts = [...doc.matchAll(/MCP[^。\n]{0,40}?(\d+)\s*(?:個|の)ツール|(\d+)\s*個のツール/g)].map((m) => Number(m[1] || m[2]));
  for (const n of counts) {
    if (n !== count) report('MCP のツール', `06-commands.md に「${n} 個のツール」とあるが、コードは ${count} 個`);
  }
}

// ---------- 3. 予約語 ----------
{
  const src = read('crates/uso800-syntax/src/token.rs');
  const start = src.indexOf('const KEYWORDS');
  const block = src.slice(start, src.indexOf('];', start));
  const kws = [...block.matchAll(/\("([a-z]+)",/g)].map((m) => m[1]);
  // 3 章の「予約語」の節の、最初の ```text の中の語
  const doc = read('docs/manual/03-language.md');
  const sec = doc.indexOf('### 3.2.3 予約語');
  const open = doc.indexOf('```text', sec);
  const close = doc.indexOf('```', open + 7);
  const words = new Set(doc.slice(open + 7, close).split(/\s+/).filter(Boolean));
  if (sec < 0 || open < 0) report('予約語', '03-language.md に「3.2.3 予約語」の一覧が見つからない');
  for (const k of kws) {
    if (!words.has(k)) report('予約語', `${k} が 03-language.md の予約語の一覧にない`);
  }
  // 一覧にあって KEYWORDS にない語は、構文解析が別の所で予約している語（Int・String）だけ許す
  const syntax = rustFiles('crates/uso800-syntax/src').map((f) => fs.readFileSync(f, 'utf8')).join('\n');
  for (const w of words) {
    if (!kws.includes(w) && !syntax.includes(`"${w}"`)) {
      report('予約語', `${w} が 03-language.md の予約語の一覧にあるが、構文解析は予約していない`);
    }
  }
}

// ---------- 4. 結果の status ----------
{
  const src = read('crates/uso800-core/src/result.rs');
  const start = src.indexOf('impl Status');
  const block = src.slice(start, src.indexOf('\n}\n', start));
  const values = [...block.matchAll(/=>\s*"([a-z_]+)"/g)].map((m) => m[1]);
  const doc = read('docs/manual/05-results.md');
  for (const v of values) {
    if (!doc.includes(`\`${v}\``)) report('結果の status', `${v} が 05-results.md にない`);
  }
}

// ---------- 5. CLI のオプション ----------
{
  const doc = read('docs/manual/06-commands.md');
  const main = read('crates/uso800-cli/src/main.rs');
  const usageStart = main.indexOf('const USAGE');
  const usage = main.slice(usageStart, main.indexOf('";', usageStart));
  const files = ['main.rs', ...fs.readdirSync(path.join(root, 'crates/uso800-cli/src')).filter((f) => f.endsWith('_cmd.rs'))];
  const opts = new Map(); // オプション → 出てきたファイル
  for (const f of files) {
    const s = stripRustComments(read(path.join('crates/uso800-cli/src', f)));
    // 引数を読む所の "--xxx" だけを拾う（match の腕・== の比較・starts_with）
    for (const m of s.matchAll(/"(--[a-z][a-z0-9-]*)"\s*(?:=>|\||\))/g)) {
      if (!opts.has(m[1])) opts.set(m[1], f);
    }
  }
  for (const [o, f] of [...opts].sort()) {
    if (!new RegExp('`[^`]*' + o.replace(/-/g, '\\-') + '(?![a-z-])').test(doc)) {
      report('CLI のオプション', `${o}（${f}）が 06-commands.md にない`);
    }
    if (!new RegExp(o.replace(/-/g, '\\-') + '(?![a-z-])').test(usage)) {
      report('CLI のオプション', `${o}（${f}）が uso800 --help（main.rs の USAGE）にない`);
    }
  }
}

// ---------- 6. MCP の出力の型の command.kind ----------
{
  const result = read('crates/uso800-core/src/result.rs');
  const kinds = new Set([...result.matchAll(/TaskKind::\w+(?:\(_\))? => \("([a-z]+)", /g)].map((m) => m[1]));
  const schema = read('crates/uso800-mcp/src/schema.rs');
  const m = schema.match(/"kind": \{ "enum": \[([^\]]*)\] \},\s*"name"/);
  const listed = new Set(m ? [...m[1].matchAll(/"([a-z]+)"/g)].map((x) => x[1]) : []);
  if (!m) report('MCP の出力の型', 'schema.rs に command.kind の enum が見つからない');
  for (const k of kinds) if (!listed.has(k)) report('MCP の出力の型', `command.kind の ${k} が schema.rs の enum にない`);
  for (const k of listed) if (!kinds.has(k)) report('MCP の出力の型', `schema.rs の command.kind の ${k} を、結果のコードは出さない`);
}

if (problems.length) {
  for (const p of problems) console.log(p);
  console.log(`実装と仕様書のずれが ${problems.length} 件あります`);
  process.exit(1);
}
console.log('実装と仕様書のずれは見つかりませんでした（診断の番号・MCP のツール・予約語・status・CLI のオプション・MCP の出力の型）');
