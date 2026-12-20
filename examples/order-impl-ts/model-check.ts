// 生成したモデル（order.model.ts）で、TypeScript の実装をモデルベーステストする（依存なし。fast-check は要らない）。
//
//   node model-check.ts [--runs N] [--length L] [--bug NAME]
//
// 拒むべき操作を含む、すべての操作から無作為に選んだ列を実装に投げ、実装の状態を抽象化関数（sut.ts）で写したものを、
// 仕様のガード・効果・フレームに照らす。正しい実装は全部通る（終了コード 0）。間違えた版（--bug）は見つかる（終了コード 1）。
// 引数なしで回すと、正しい実装と、すべての間違いを調べて、期待どおりなら終了コード 0。
import * as M from "./order.model.ts";
import { BUGS, rng, type Bug } from "./order.ts";
import { makeSut } from "./sut.ts";

const args = process.argv.slice(2);
const opt = (name: string) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const runs = Number(opt("--runs") ?? 200);
const length = Number(opt("--length") ?? 30);
const only = opt("--bug") as Bug | undefined;
if (only && !BUGS.includes(only)) {
  console.error(`知らない間違い ${only}（${BUGS.join(", ")}）`);
  process.exit(64);
}

const ops = M.allOps();

/** 間違いを入れた実装を、無作為な操作の列で調べる。見つかったら最初のずれ（と、何回目の列か）を返す。 */
function search(bug: Bug | undefined): { run: number; message: string } | undefined {
  const sut = makeSut(bug);
  for (let run = 0; run < runs; run++) {
    const r = rng(run + 1);
    const seq = Array.from({ length }, () => ops[Math.floor(r() * ops.length)]!);
    try {
      M.run_ops(sut, seq);
    } catch (e) {
      return { run: run + 1, message: (e as Error).message };
    }
  }
  return undefined;
}

if (only) {
  const f = search(only);
  console.log(f ? `${only}: ${f.run} 回目の列で見つかりました: ${f.message}` : `${only}: 見つかりませんでした（${runs} 回）`);
  process.exit(f ? 1 : 0);
}

let bad = 0;
const correct = search(undefined);
console.log(correct ? `NG 正しい実装がずれました: ${correct.message}` : `正しい実装: ${runs} 回の列（長さ ${length}）がすべて仕様どおり`);
if (correct) bad++;
for (const bug of BUGS) {
  const f = search(bug);
  console.log(f ? `${bug}: ${f.run} 回目の列で見つかりました（${f.message}）` : `NG ${bug}: 見つかりませんでした`);
  if (!f) bad++;
}
process.exit(bad ? 1 : 0);
