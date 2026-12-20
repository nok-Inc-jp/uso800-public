#!/usr/bin/env node
// Claude Code プラグイン（plugin/）と marketplace の検査。
//   node scripts/plugin-test.mjs [path/to/uso800]
// 1. マニフェスト・marketplace・スキル・コマンドの形（公式の文書の必須項目）
// 2. スキル・コマンド・README に書いた CLI のサブコマンドとオプション、MCP のツール名が実在すること
// 3. plugin/.mcp.json の設定どおりに起動して tools/list が取れること
// 4. `claude` があれば `claude plugin validate`（なければ飛ばす）
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const bin = resolve(process.argv[2] ?? join(root, 'target/debug/uso800'));
let failures = 0;
const fail = (m) => { failures++; console.error(`NG: ${m}`); };
const ok = (m) => console.log(`ok: ${m}`);
const must = (c, m) => (c ? ok(m) : fail(m));

if (!existsSync(bin)) { console.error(`uso800 のバイナリがありません: ${bin}（cargo build -p uso800-cli）`); process.exit(2); }

const readJson = (p) => {
  try { return JSON.parse(readFileSync(join(root, p), 'utf8')); }
  catch (e) { fail(`${p} を JSON として読めない: ${e.message}`); return null; }
};
const walk = (d) => readdirSync(d).flatMap((n) => {
  const p = join(d, n);
  return statSync(p).isDirectory() ? walk(p) : [p];
});

// ---- 1. 形 ----------------------------------------------------------------
const kebab = /^[a-z0-9]+(-[a-z0-9]+)*$/;
const plugin = readJson('plugin/.claude-plugin/plugin.json');
if (plugin) {
  must(typeof plugin.name === 'string' && kebab.test(plugin.name), 'plugin.json: name（必須・kebab-case）');
  must(!/^(claude|anthropic|anthropics|cc-plugin)(-|$)/i.test(plugin.name), 'plugin.json: name が Anthropic 公式の予約名でない');
  for (const k of ['version', 'description']) must(typeof plugin[k] === 'string' && plugin[k], `plugin.json: ${k}`);
  must(plugin.author && typeof plugin.author.name === 'string', 'plugin.json: author.name');
  for (const k of ['homepage', 'repository']) must(!plugin[k] || URL.canParse(plugin[k]), `plugin.json: ${k} が URL`);
  must(Array.isArray(plugin.keywords), 'plugin.json: keywords が配列');
  const known = new Set(['$schema', 'name', 'displayName', 'version', 'description', 'author', 'homepage', 'repository', 'license', 'keywords', 'metadata', 'icon', 'defaultEnabled', 'engines', 'dependencies', 'network', 'userConfig', 'skills', 'commands', 'agents', 'hooks', 'mcpServers']);
  for (const k of Object.keys(plugin)) must(known.has(k), `plugin.json: 未知のキーがない（${k}）`);
}

const mcp = readJson('plugin/.mcp.json');
const server = mcp?.mcpServers?.uso800;
must(!!server && typeof server.command === 'string' && Array.isArray(server.args), '.mcp.json: mcpServers.uso800 に command と args');
must(JSON.stringify(server?.args) === '["mcp"]' && server?.command === 'uso800', '.mcp.json: `uso800 mcp` を起動する');

const mp = readJson('.claude-plugin/marketplace.json');
if (mp) {
  must(typeof mp.name === 'string' && kebab.test(mp.name), 'marketplace.json: name（必須・kebab-case）');
  must(mp.owner && typeof mp.owner.name === 'string', 'marketplace.json: owner.name（必須）');
  must(Array.isArray(mp.plugins) && mp.plugins.length > 0, 'marketplace.json: plugins が配列');
  for (const p of mp.plugins ?? []) {
    must(typeof p.name === 'string' && p.name && p.source !== undefined, `marketplace.json: plugins[${p.name}] に name と source`);
    if (typeof p.source === 'string') {
      must(p.source.startsWith('./') && !p.source.includes('..'), `marketplace.json: source は ./ で始まり .. を含まない（${p.source}）`);
      const m = JSON.parse(readFileSync(join(root, p.source, '.claude-plugin/plugin.json'), 'utf8'));
      must(m.name === p.name, 'marketplace.json: エントリ名と plugin.json の name が同じ');
    }
  }
  must(!/^(claude-plugins-official|anthropic-marketplace|anthropic-plugins|agent-skills|knowledge-work-plugins|life-sciences)$/.test(mp.name), 'marketplace.json: 予約名でない');
}

const skillDirs = readdirSync(join(root, 'plugin/skills'));
must(skillDirs.length >= 3 && skillDirs.includes('uso800-requirements'), `skills/ に ${skillDirs.length} 個`);
const mdFiles = [join(root, 'plugin/README.md')];
for (const d of skillDirs) {
  const f = join(root, 'plugin/skills', d, 'SKILL.md');
  mdFiles.push(f);
  const t = readFileSync(f, 'utf8');
  const fm = t.startsWith('---\n') ? t.slice(4, t.indexOf('\n---', 4)) : null;
  must(fm !== null, `${d}/SKILL.md: 1 行目が --- の frontmatter`);
  const name = fm?.match(/^name:\s*(.+)$/m)?.[1].trim();
  must(name === d, `${d}/SKILL.md: name がディレクトリ名と同じ`);
  const desc = fm?.match(/^description:\s*(.+)$/m)?.[1] ?? '';
  const when = fm?.match(/^when_to_use:\s*(.+)$/m)?.[1] ?? '';
  must(desc.length > 20 && desc.length + when.length <= 1536, `${d}/SKILL.md: description があり、description + when_to_use が 1536 字以内`);
  must(t.split('\n').length <= 500, `${d}/SKILL.md: 500 行以内`);
}
// 要件の段階（0.2.0）: エージェント・hooks.json
const agentDir = join(root, 'plugin/agents');
const agentFiles = existsSync(agentDir) ? readdirSync(agentDir).filter((f) => f.endsWith('.md')) : [];
must(agentFiles.includes('uso800-requirements-reviewer.md'), 'agents/uso800-requirements-reviewer.md がある');
for (const f of agentFiles) {
  const p = join(agentDir, f);
  mdFiles.push(p);
  const t = readFileSync(p, 'utf8');
  const fm = t.startsWith('---\n') ? t.slice(4, t.indexOf('\n---', 4)) : null;
  must(fm !== null, `agents/${f}: 1 行目が --- の frontmatter`);
  const get = (k) => fm?.match(new RegExp(`^${k}:\\s*(.+)$`, 'm'))?.[1].trim();
  must(get('name') === f.replace(/\.md$/, ''), `agents/${f}: name がファイル名と同じ`);
  must((get('description') ?? '').length > 20, `agents/${f}: description`);
  if (f === 'uso800-requirements-reviewer.md') {
    must(get('model') === 'sonnet', `agents/${f}: model: sonnet`);
    must(get('tools') === 'Read, Grep, Glob', `agents/${f}: tools は読み取りだけ（Read, Grep, Glob）`);
  }
}
const hooks = readJson('plugin/hooks/hooks.json');
if (hooks) {
  const post = hooks.hooks?.PostToolUse?.[0];
  const stop = hooks.hooks?.Stop?.[0];
  must(post?.matcher === 'Edit|Write|MultiEdit', 'hooks.json: PostToolUse の matcher が Edit|Write|MultiEdit');
  must(post?.hooks?.[0]?.type === 'command' && /uso800 hook post-tool-use/.test(post.hooks[0].command), 'hooks.json: PostToolUse が uso800 hook post-tool-use を呼ぶ');
  must(stop?.hooks?.[0]?.type === 'command' && /uso800 hook stop/.test(stop.hooks[0].command), 'hooks.json: Stop が uso800 hook stop を呼ぶ');
  for (const h of [post, stop]) must(/command -v uso800 .*\|\| true$/.test(h?.hooks?.[0]?.command ?? ''), 'hooks.json: uso800 がなければ何もせず 0 で終わる');
  must(Object.keys(hooks.hooks ?? {}).length === 2, 'hooks.json: イベントは PostToolUse と Stop だけ');
}
const reqSkill = readFileSync(join(root, 'plugin/skills/uso800-requirements/SKILL.md'), 'utf8');
must(reqSkill.includes('req_check') && reqSkill.includes('uso800-requirements-reviewer'), 'uso800-requirements: req_check と点検役のエージェントに触れている');
for (const f of readdirSync(join(root, 'plugin/commands'))) {
  const p = join(root, 'plugin/commands', f);
  mdFiles.push(p);
  must(/^---\n[\s\S]*?description:/.test(readFileSync(p, 'utf8')), `commands/${f}: frontmatter に description`);
}

// ---- 2. CLI とツール名の実在 -------------------------------------------------
const help = spawnSync(bin, ['--help'], { encoding: 'utf8' });
const helpText = (help.stdout || '') + (help.stderr || '');
// 使い方の行を「サブコマンド -> 行のテキスト（複数行のオプションも含める）」に分ける
const subs = new Map();
{
  let cur = null;
  for (const line of helpText.split('\n')) {
    const m = line.match(/^\s{2}uso800\s+(\S+)(.*)$/);
    // 同じサブコマンドの行が複数ある（trace・formalize など）ときは、つなげる
    if (m) { cur = m[1]; subs.set(cur, (subs.has(cur) ? subs.get(cur) + ' ' : '') + m[2]); } else if (cur && /^\s{10,}/.test(line)) subs.set(cur, subs.get(cur) + ' ' + line);
  }
}
must(subs.size >= 8, `uso800 --help からサブコマンド ${subs.size} 個を読めた`);

// 別の人が実装中のツール（サーバーにまだなければ許す。あれば実在を確かめる）
const PENDING_TOOLS = new Set([]); // サーバーにまだ無いツール（作っている途中だけ使う）
// MCP のツール一覧（3 で取る）を先に取得
const tools = await listTools();
const toolNames = new Set(tools.map((t) => t.name));

const spans = (text) => [
  ...[...text.matchAll(/`([^`\n]+)`/g)].map((m) => m[1]),
  ...[...text.matchAll(/^```[^\n]*\n([\s\S]*?)^```/gm)].flatMap((m) => m[1].split('\n')),
];
const usedTools = new Set();
for (const f of mdFiles) {
  const rel = f.slice(root.length + 1);
  const text = readFileSync(f, 'utf8');
  for (const s of spans(text)) {
    const m = s.match(/(?:^|[\s(])uso800\s+([a-z][a-z-]*)(.*)$/);
    if (!m) continue;
    const sub = m[1];
    if (!subs.has(sub)) { fail(`${rel}: 存在しないサブコマンド「uso800 ${sub}」（${s}）`); continue; }
    for (const flag of m[2].match(/--[a-z][a-z-]*/g) ?? []) {
      if (!subs.get(sub).includes(flag)) fail(`${rel}: uso800 ${sub} に ${flag} がない（${s}）`);
    }
  }
  // 「使う MCP ツール」節の箇条書きと mcp__…__名 の参照
  const sec = text.match(/## 使う MCP ツール\n([\s\S]*?)(?=\n## |$)/)?.[1] ?? '';
  for (const m of sec.matchAll(/^- `([a-z_]+)`/gm)) {
    usedTools.add(m[1]);
    if (!toolNames.has(m[1]) && !PENDING_TOOLS.has(m[1])) fail(`${rel}: MCP ツール「${m[1]}」がサーバーにない`);
  }
  for (const m of text.matchAll(/mcp__[a-z0-9_]+__([a-z_]+)/g)) {
    usedTools.add(m[1]);
    if (!toolNames.has(m[1]) && !PENDING_TOOLS.has(m[1])) fail(`${rel}: MCP ツール「${m[0]}」がサーバーにない`);
  }
  // snake_case のバッククォートで、ツール名と先頭 4 文字が同じなのに一致しないもの（diff_sepc など）は綴りの誤りとみなす
  for (const m of text.matchAll(/`([a-z]+_[a-z_]+)`/g)) {
    const near = [...toolNames].some((t) => t.slice(0, 4) === m[1].slice(0, 4));
    if (near && !toolNames.has(m[1])) fail(`${rel}: 「${m[1]}」は MCP ツール名に似ているが存在しない`);
  }
}
for (const t of toolNames) must(usedTools.has(t) || mdFiles.some((f) => readFileSync(f, 'utf8').includes(`\`${t}\``)), `MCP ツール ${t} がスキルか README に載っている`);
ok(`CLI サブコマンド ${[...subs.keys()].join(' ')} / MCP ツール ${[...toolNames].join(' ')}`);

// ---- 3. .mcp.json どおりに起動 ---------------------------------------------
async function listTools() {
  const env = { ...process.env, PATH: `${dirname(bin)}:${process.env.PATH}` };
  // 設定の command が "uso800" なら、PATH にバイナリのあるディレクトリを足して、そのまま起動する
  const tmp = join(dirname(bin), 'uso800');
  const cfg = JSON.parse(readFileSync(join(root, 'plugin/.mcp.json'), 'utf8')).mcpServers.uso800;
  const cmd = cfg.command === 'uso800' && !existsSync(tmp) ? bin : cfg.command;
  const child = spawn(cmd, cfg.args, { env, stdio: ['pipe', 'pipe', 'inherit'] });
  const lines = [];
  let buf = '';
  const waiters = [];
  child.stdout.on('data', (d) => {
    buf += d;
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const l = buf.slice(0, i); buf = buf.slice(i + 1);
      if (l.trim()) { try { lines.push(JSON.parse(l)); } catch { /* ログ行 */ } }
    }
    waiters.splice(0).forEach((w) => w());
  });
  const send = (o) => child.stdin.write(JSON.stringify(o) + '\n');
  const reply = async (id) => {
    const deadline = Date.now() + 30000;
    for (;;) {
      const r = lines.find((x) => x.id === id);
      if (r) return r;
      if (Date.now() > deadline) throw new Error('MCP サーバーの応答待ちが 30 秒を超えた');
      await new Promise((res) => { waiters.push(res); setTimeout(res, 200); });
    }
  };
  try {
    send({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'plugin-test', version: '0' } } });
    const init = await reply(1);
    must(init.result?.serverInfo?.name === 'uso800', '`uso800 mcp` が initialize に応える（serverInfo.name = uso800）');
    send({ jsonrpc: '2.0', method: 'notifications/initialized' });
    send({ jsonrpc: '2.0', id: 2, method: 'tools/list', params: {} });
    const r = await reply(2);
    const ts = r.result?.tools ?? [];
    must(ts.length > 0, `.mcp.json の設定で起動して tools/list が取れた（${ts.length} 個）`);
    return ts;
  } catch (e) {
    fail(`MCP サーバーの起動・一覧: ${e.message}`);
    return [];
  } finally {
    child.kill();
  }
}

// ---- 4. claude plugin validate ----------------------------------------------
const which = spawnSync('claude', ['--version'], { encoding: 'utf8' });
if (which.status === 0) {
  for (const target of [join(root, 'plugin'), root]) {
    const r = spawnSync('claude', ['plugin', 'validate', target, '--strict'], { encoding: 'utf8' });
    must(r.status === 0, `claude plugin validate ${target === root ? '.（marketplace）' : 'plugin'} --strict（${which.stdout.trim()}）`);
    if (r.status !== 0) console.error((r.stdout || '') + (r.stderr || ''));
  }
} else console.log('skip: claude コマンドがないので claude plugin validate は飛ばす');

console.log(failures ? `\n${failures} 件失敗` : '\nすべて通りました');
process.exit(failures ? 1 : 0);
