#!/usr/bin/env node
// OpenSSF Scorecard の、手元で機械的に確かめられる項目を調べる（docs/decisions.md の Round 119）。
//   node scripts/openssf-check.mjs
// - Pinned-Dependencies: ワークフローの `uses:` が、すべてコミットのハッシュ（40 桁）で固定されていること
// - Token-Permissions: どのワークフローにも、最上位の `permissions:`（読み取りだけ）があること
// - Security-Policy・Dependency-Update-Tool: SECURITY.md と .github/dependabot.yml があること
// - SBOM: sbom/ に CycloneDX と SPDX の部品表があること（中身が Cargo.lock と合うかは scripts/sbom.mjs --check。Round 122）
// - Dangerous-Workflow: pull_request_target を使わないこと
// - 取ってきてそのまま実行する（curl … | sh）を使わないこと
// Scorecard 本体（scorecard --local .）は Go で入れて別に回す（SECURITY.md・decisions.md を参照）。
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const errors = [];
const wfDir = path.join(root, '.github/workflows');
const workflows = fs.readdirSync(wfDir).filter((f) => /\.ya?ml$/.test(f)).sort();

for (const name of workflows) {
  const rel = `.github/workflows/${name}`;
  const text = fs.readFileSync(path.join(wfDir, name), 'utf8');
  const lines = text.split('\n');
  if (!/^permissions:\s*(read-all\s*)?$/m.test(text)) {
    errors.push(`${rel}: 最上位の permissions: がない`);
  } else if (/^permissions:\s*write-all/m.test(text)) {
    errors.push(`${rel}: 最上位の permissions が write-all`);
  }
  if (/^\s*pull_request_target\s*:/m.test(text)) {
    errors.push(`${rel}: pull_request_target を使っている`);
  }
  lines.forEach((line, i) => {
    const m = line.match(/^\s*(?:-\s+)?uses:\s*(\S+)/);
    if (m && !m[1].startsWith('./') && !/@[0-9a-f]{40}$/.test(m[1])) {
      errors.push(`${rel}:${i + 1}: ハッシュで固定していない: ${m[1]}`);
    }
    if (/\b(curl|wget)\b[^|#]*\|\s*(ba|z)?sh\b/.test(line)) {
      errors.push(`${rel}:${i + 1}: 取ってきてそのまま実行している（ハッシュを確かめてから実行する）`);
    }
  });
}

for (const f of ['SECURITY.md', '.github/dependabot.yml', 'sbom/uso800.cdx.json', 'sbom/uso800.spdx.json']) {
  if (!fs.existsSync(path.join(root, f))) errors.push(`${f} がない`);
}

if (errors.length) {
  for (const e of errors) console.error(`  ${e}`);
  console.error(`OpenSSF の点検: 失敗 ${errors.length} 件`);
  process.exit(1);
}
console.log(`OpenSSF の点検: ワークフロー ${workflows.length} 本、問題なし`);
