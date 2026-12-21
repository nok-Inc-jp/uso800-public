#!/usr/bin/env node
// SBOM（ソフトウェアの部品表）を作る（docs/decisions.md の Round 122）。
//   node scripts/sbom.mjs           # sbom/uso800.cdx.json（CycloneDX 1.6）と sbom/uso800.spdx.json（SPDX 2.3）を作り直す
//   node scripts/sbom.mjs --check   # 今の Cargo.lock から作ったものと、置いてあるものが同じかを確かめる（check-all.sh）
//
// 範囲: 配る物（`uso800` コマンドとブラウザ版の WASM）が使う crate。`cargo metadata --locked` の解決から、
// uso800-cli と uso800-wasm を根にして、通常と build の依存をたどる（dev の依存・ファザー・examples は入れない）。
// 既定の feature で入るものは scope "required"、feature `cadical` を足すと入るもの（CaDiCaL）は "optional"。
// Lean のパッケージ（lean/）・ブラウザの画面（web/）・プラグイン（plugin/）は、外の部品を使っていない。
//
// 作るたびに変わる値（作った時刻・通し番号）は、ほかの中身が同じなら、置いてあるものを引き継ぐ（差分を出さない）。
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { execFileSync } from 'node:child_process';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const outDir = path.join(root, 'sbom');
const CDX = path.join(outDir, 'uso800.cdx.json');
const SPDX = path.join(outDir, 'uso800.spdx.json');
const ROOTS = ['uso800-cli', 'uso800-wasm'];
const OPTIONAL_FEATURES = ['uso800-cli/cadical'];

const metadata = (features) => {
  const args = ['metadata', '--format-version', '1', '--locked'];
  if (features.length) args.push('--features', features.join(','));
  return JSON.parse(execFileSync('cargo', args, { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'ignore'] }));
};

// 根から、通常（kind null）と build の依存をたどる
function reachable(meta) {
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const byName = new Map(meta.packages.filter((p) => meta.workspace_members.includes(p.id)).map((p) => [p.name, p.id]));
  const seen = new Set();
  const edges = new Map();
  const stack = ROOTS.map((r) => {
    if (!byName.has(r)) throw new Error(`根の crate がない: ${r}`);
    return byName.get(r);
  });
  while (stack.length) {
    const id = stack.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    const deps = (nodes.get(id)?.deps ?? []).filter((d) => d.dep_kinds.some((k) => k.kind !== 'dev')).map((d) => d.pkg);
    edges.set(id, [...new Set(deps)].sort());
    stack.push(...deps);
  }
  return { seen, edges };
}

// Cargo.lock の checksum（.crate ファイルの SHA-256）
function lockChecksums() {
  const text = fs.readFileSync(path.join(root, 'Cargo.lock'), 'utf8');
  const sums = new Map();
  for (const block of text.split('[[package]]').slice(1)) {
    const name = block.match(/^name = "(.*)"$/m)?.[1];
    const version = block.match(/^version = "(.*)"$/m)?.[1];
    const sum = block.match(/^checksum = "([0-9a-f]{64})"$/m)?.[1];
    if (name && version && sum) sums.set(`${name}@${version}`, sum);
  }
  return sums;
}

// crates.io の古い書き方（MIT/Apache-2.0）を SPDX の式にする
const normLicense = (l) => (l ? l.replace(/\s*\/\s*/g, ' OR ') : null);

const base = metadata([]);
const full = metadata(OPTIONAL_FEATURES);
const req = reachable(base);
const all = reachable(full);
const pkgs = new Map(full.packages.map((p) => [p.id, p]));
const sums = lockChecksums();
const wsRoot = full.workspace_root;
const product = pkgs.get(full.workspace_members.find((id) => pkgs.get(id).name === 'uso800-cli'));
const version = product.version;
const repo = (product.repository ?? '').replace(/\/$/, '');
if (!repo) throw new Error('Cargo.toml の repository がない');

const ids = [...all.seen].sort((a, b) => {
  const pa = pkgs.get(a), pb = pkgs.get(b);
  return pa.name.localeCompare(pb.name) || pa.version.localeCompare(pb.version, undefined, { numeric: true });
});
const isLocal = (p) => p.source === null;
const isRegistry = (p) => p.source?.startsWith('registry+https://github.com/rust-lang/crates.io-index');
for (const id of ids) {
  const p = pkgs.get(id);
  if (!isLocal(p) && !isRegistry(p)) throw new Error(`crates.io 以外から来る crate（扱いを決めていない）: ${p.name} ${p.source}`);
  if (isRegistry(p) && !sums.has(`${p.name}@${p.version}`)) throw new Error(`Cargo.lock に checksum がない: ${p.name}@${p.version}`);
}
const ref = (p) => `pkg:cargo/${p.name}@${p.version}`;
const spdxId = (p) => `SPDXRef-Package-${p.name}-${p.version}`.replace(/[^A-Za-z0-9.-]/g, '-');
const spdxIds = new Set(ids.map((id) => spdxId(pkgs.get(id))));
if (spdxIds.size !== ids.length) throw new Error('SPDX の識別子が重なった');
const download = (p) => `https://crates.io/api/v1/crates/${p.name}/${p.version}/download`;
const srcUrl = (p) => `${repo}/tree/main/${path.relative(wsRoot, path.dirname(p.manifest_path))}`;

// ---- CycloneDX 1.6 ----
function cyclonedx() {
  const component = (p) => {
    const c = {
      type: 'library',
      'bom-ref': ref(p),
      name: p.name,
      version: p.version,
      scope: req.seen.has(p.id) ? 'required' : 'optional',
    };
    if (p.description) c.description = p.description.replace(/\s+/g, ' ').trim();
    const lic = normLicense(p.license);
    if (lic) c.licenses = [{ expression: lic }];
    if (isRegistry(p)) c.hashes = [{ alg: 'SHA-256', content: sums.get(`${p.name}@${p.version}`) }];
    c.purl = ref(p);
    const refs = [];
    if (isRegistry(p)) refs.push({ type: 'distribution', url: download(p) });
    if (p.repository) refs.push({ type: 'vcs', url: p.repository });
    if (isLocal(p)) refs.push({ type: 'vcs', url: srcUrl(p) });
    if (refs.length) c.externalReferences = refs;
    return c;
  };
  return {
    bomFormat: 'CycloneDX',
    specVersion: '1.6',
    serialNumber: `urn:uuid:${crypto.randomUUID()}`,
    version: 1,
    metadata: {
      timestamp: new Date().toISOString().replace(/\.\d+Z$/, 'Z'),
      tools: { components: [{ type: 'application', name: 'uso800 scripts/sbom.mjs', version }] },
      component: {
        type: 'application',
        'bom-ref': 'uso800',
        name: 'uso800',
        version,
        description: 'Specification checker in Rust (the uso800 command and the browser build)',
        licenses: [{ expression: normLicense(product.license) }],
        purl: `pkg:github/${repo.replace('https://github.com/', '')}@v${version}`,
        externalReferences: [{ type: 'vcs', url: repo }],
      },
      supplier: { name: 'nok Inc.', url: ['https://github.com/nok-Inc-jp'] },
    },
    components: ids.map((id) => component(pkgs.get(id))),
    dependencies: [
      { ref: 'uso800', dependsOn: ROOTS.map((r) => ref(pkgs.get(full.workspace_members.find((id) => pkgs.get(id).name === r)))) },
      ...ids.map((id) => ({ ref: ref(pkgs.get(id)), dependsOn: all.edges.get(id).map((d) => ref(pkgs.get(d))) })),
    ],
  };
}

// ---- SPDX 2.3 ----
function spdx() {
  const pkg = (p) => {
    const s = {
      SPDXID: spdxId(p),
      name: p.name,
      versionInfo: p.version,
      supplier: isLocal(p) ? 'Organization: nok Inc.' : 'NOASSERTION',
      downloadLocation: isRegistry(p) ? download(p) : `git+${repo}.git`,
      filesAnalyzed: false,
      licenseConcluded: 'NOASSERTION',
      licenseDeclared: normLicense(p.license) ?? 'NOASSERTION',
      copyrightText: 'NOASSERTION',
      externalRefs: [{ referenceCategory: 'PACKAGE-MANAGER', referenceType: 'purl', referenceLocator: ref(p) }],
    };
    if (isRegistry(p)) s.checksums = [{ algorithm: 'SHA256', checksumValue: sums.get(`${p.name}@${p.version}`) }];
    if (p.description) s.summary = p.description.replace(/\s+/g, ' ').trim();
    if (p.repository) s.homepage = p.repository;
    if (!req.seen.has(p.id)) s.comment = 'Included only with the optional cargo feature `cadical`.';
    return s;
  };
  const rootIds = ROOTS.map((r) => spdxId(pkgs.get(full.workspace_members.find((id) => pkgs.get(id).name === r))));
  const relationships = [
    ...rootIds.map((r) => ({ spdxElementId: 'SPDXRef-DOCUMENT', relationshipType: 'DESCRIBES', relatedSpdxElement: r })),
  ];
  for (const id of ids) {
    for (const d of all.edges.get(id)) {
      relationships.push({ spdxElementId: spdxId(pkgs.get(id)), relationshipType: 'DEPENDS_ON', relatedSpdxElement: spdxId(pkgs.get(d)) });
    }
  }
  return {
    spdxVersion: 'SPDX-2.3',
    dataLicense: 'CC0-1.0',
    SPDXID: 'SPDXRef-DOCUMENT',
    name: `uso800-${version}`,
    documentNamespace: `${repo}/sbom/uso800-${version}-${crypto.randomUUID()}`,
    creationInfo: {
      created: new Date().toISOString().replace(/\.\d+Z$/, 'Z'),
      creators: ['Organization: nok Inc.', `Tool: uso800-scripts-sbom.mjs-${version}`],
    },
    documentDescribes: rootIds,
    packages: ids.map((id) => pkg(pkgs.get(id))),
    relationships,
  };
}

// 作るたびに変わる値を除いた中身
const stableCdx = (b) => JSON.stringify({ ...b, serialNumber: null, metadata: { ...b.metadata, timestamp: null } });
const stableSpdx = (d) => JSON.stringify({ ...d, documentNamespace: null, creationInfo: { ...d.creationInfo, created: null } });
const read = (f) => (fs.existsSync(f) ? JSON.parse(fs.readFileSync(f, 'utf8')) : null);

const cdx = cyclonedx();
const sp = spdx();
const oldCdx = read(CDX);
const oldSp = read(SPDX);
const sameCdx = oldCdx && stableCdx(oldCdx) === stableCdx(cdx);
const sameSp = oldSp && stableSpdx(oldSp) === stableSpdx(sp);
const optional = cdx.components.filter((c) => c.scope === 'optional').length;
const summary = `部品 ${cdx.components.length} 個（うち feature cadical だけ ${optional} 個）`;

if (process.argv.includes('--check')) {
  if (!sameCdx || !sameSp) {
    console.error(`SBOM が Cargo.lock と合っていません（${!sameCdx ? 'uso800.cdx.json ' : ''}${!sameSp ? 'uso800.spdx.json' : ''}）。node scripts/sbom.mjs で作り直してください`);
    process.exit(1);
  }
  console.log(`SBOM: Cargo.lock と同じ。${summary}`);
  process.exit(0);
}
fs.mkdirSync(outDir, { recursive: true });
if (!sameCdx) fs.writeFileSync(CDX, JSON.stringify(cdx, null, 2) + '\n');
if (!sameSp) fs.writeFileSync(SPDX, JSON.stringify(sp, null, 2) + '\n');
console.log(`SBOM: ${sameCdx && sameSp ? '変わりなし' : '作り直した'}。${summary}`);
