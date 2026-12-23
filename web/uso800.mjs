// uso800 の WASM を呼ぶ薄いラッパー（ブラウザと node の両方で使える ES module）。
//
//   import { load } from './uso800.mjs';
//   const uso = await load();                    // 既定は同じ場所の uso800.wasm
//   const r = await uso.check(src);              // 結果 JSON（CLI の --json と同じ形）
//
// wasm のインポートは空なので、JS のグルーは文字列の受け渡しだけ。
const enc = new TextEncoder();
const dec = new TextDecoder();

/** wasm を読み込む。`source` は URL・ファイルのパス・ArrayBuffer・Response のいずれか。 */
export async function load(source) {
  const bytes = await fetchBytes(source ?? new URL('./uso800.wasm', import.meta.url));
  const { instance } = await WebAssembly.instantiate(bytes, {});
  return wrap(instance.exports);
}

async function fetchBytes(source) {
  if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) return source;
  if (typeof Response !== 'undefined' && source instanceof Response) return source.arrayBuffer();
  const url = source instanceof URL ? source : new URL(String(source), import.meta.url);
  if (url.protocol === 'file:') {
    // node: fetch は file: を読めないので fs を使う（ブラウザでは通らない分岐）
    const fs = await import('node:fs/promises');
    return fs.readFile(url);
  }
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url} を読めません（${res.status}）`);
  return res.arrayBuffer();
}

function wrap(ex) {
  // 文字列を渡して、結果 JSON を読み戻す（`extra` があれば 2 つ目の文字列も渡す）
  function call(src, fn, extra) {
    const bytes = enc.encode(src);
    const ptr = ex.uso800_alloc(bytes.length);
    // メモリが増える（grow）と view が無効になるので、書き込みの直前に作る
    new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes);
    const bytes2 = extra === undefined ? null : enc.encode(extra);
    let ptr2 = 0;
    if (bytes2) {
      ptr2 = ex.uso800_alloc(bytes2.length);
      new Uint8Array(ex.memory.buffer, ptr2, bytes2.length).set(bytes2);
    }
    let handle = 0;
    try {
      handle = bytes2 ? fn(ptr, bytes.length, ptr2, bytes2.length) : fn(ptr, bytes.length);
      const rp = ex.uso800_result_ptr(handle);
      const rl = ex.uso800_result_len(handle);
      const text = dec.decode(new Uint8Array(ex.memory.buffer, rp, rl));
      return JSON.parse(text);
    } finally {
      if (handle) ex.uso800_result_free(handle);
      ex.uso800_free(ptr, bytes.length);
      if (bytes2) ex.uso800_free(ptr2, bytes2.length);
    }
  }
  return {
    /** 構文・型のチェック。`{schema_version, ok, diagnostics}` */
    async parse(src) {
      return call(src, (p, l) => ex.uso800_parse(p, l));
    },
    /** コマンドの一覧。`{ok, diagnostics, commands: [{index, kind, name}]}` */
    async commands(src) {
      return call(src, (p, l) => ex.uso800_commands(p, l));
    },
    /** 反例・例を探す。`cmd` を省くと全コマンド。結果が 1 つならオブジェクト、複数なら配列。 */
    async check(src, cmd) {
      const i = cmd === undefined || cmd === null ? -1 : cmd | 0;
      return call(src, (p, l) => ex.uso800_check(p, l, i));
    },
    /**
     * 探索の操作（fork・new init・new config・new trace）。CLI の `check/run --cmd N --fork K | --new X [--anchor A] [--next M] --json` と同じ結果
     * （見つけた解ごとに 1 つ。1 つならオブジェクト、複数なら配列。断るときは `{ok:false, code, error}`）。
     * `req = { cmd, op: 'fork'|'new_init'|'new_config'|'new_trace', k?, anchor = 1, count = 1, via? }`。
     * `via` は `[{ op, k?, pick }]`：元の解から順に「`op` で探した `pick` 番目の解」をたどった先を、探索の元にする。
     */
    async explore(src, req) {
      return call(src, (p, l, rp, rl) => ex.uso800_explore(p, l, rp, rl), JSON.stringify(req));
    },
  };
}
