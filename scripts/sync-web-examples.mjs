// web/index.html に埋め込んだ例（examples/*.uso）を、実ファイルに合わせる。
//
//   node scripts/sync-web-examples.mjs           # 書き換える
//   node scripts/sync-web-examples.mjs --check   # 食い違っていたら終了コード 1
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const htmlPath = path.join(root, 'web', 'index.html');
const names = ['perm.uso', 'order.uso'];
const examples = Object.fromEntries(
  names.map((n) => [n, fs.readFileSync(path.join(root, 'examples', n), 'utf8')]),
);
// `</script>` が入っても HTML が壊れないよう `<` をエスケープする（JSON としては同じ値）
const json = JSON.stringify(examples).replace(/</g, '\\u003c');
const html = fs.readFileSync(htmlPath, 'utf8');
const re = /(<script type="application\/json" id="examples">)([\s\S]*?)(<\/script>)/;
if (!re.test(html)) {
  console.error('web/index.html に examples の script がありません');
  process.exit(2);
}
const next = html.replace(re, (_, a, _b, c) => `${a}${json}${c}`);
if (process.argv.includes('--check')) {
  if (next !== html) {
    console.error('web/index.html の例が examples/*.uso と違います。`node scripts/sync-web-examples.mjs` で直してください');
    process.exit(1);
  }
  console.log('ok: web/index.html の例は examples/*.uso と同じです');
} else {
  fs.writeFileSync(htmlPath, next);
  console.log(next === html ? '変更なし' : 'web/index.html の例を更新しました');
}
