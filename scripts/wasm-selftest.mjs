// uso800-wasm のセルフテスト（node で実行）。
// BatSat が wasm32-unknown-unknown の上で実際に動くか（ビルドできるだけでなく）を確かめる。
//
//   cargo build -p uso800-wasm --target wasm32-unknown-unknown --release
//   node scripts/wasm-selftest.mjs target/wasm32-unknown-unknown/release/uso800_wasm.wasm
import fs from 'node:fs';

const file = process.argv[2];
if (!file) {
  console.error('usage: node scripts/wasm-selftest.mjs <uso800_wasm.wasm>');
  process.exit(64);
}
const buf = fs.readFileSync(file);
const mod = await WebAssembly.compile(buf);
const imports = WebAssembly.Module.imports(mod);
console.log(`size: ${buf.length} bytes, imports: ${JSON.stringify(imports)}`);
// JS 側のグルーなしで動くこと（インポートが空であること）も確かめる
let ok = imports.length === 0;

const { exports: ex } = await WebAssembly.instantiate(mod, {});
console.log('PHP(n+1, n)  result  vars  clauses  ms');
for (let n = 3; n <= 7; n++) {
  const t = performance.now();
  const r = ex.uso800_selftest_php(n + 1, n);
  const ms = performance.now() - t;
  const vars = ex.uso800_selftest_php_vars(n + 1, n);
  const clauses = ex.uso800_selftest_php_clauses(n + 1, n);
  console.log(`n=${n}  ${r === 0 ? 'UNSAT' : r}  ${vars}  ${clauses}  ${ms.toFixed(1)}`);
  if (r !== 0) ok = false; // 鳩ノ巣原理は常に UNSAT
}
const sat = ex.uso800_selftest_php(3, 3);
console.log(`PHP(3, 3) = ${sat === 1 ? 'SAT' : sat}`);
if (sat !== 1) ok = false;

console.log(ok ? 'ok' : 'FAILED');
process.exit(ok ? 0 : 1);
