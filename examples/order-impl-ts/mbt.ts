// fast-check で、TypeScript の実装をモデルベーステストする（`uso800 export ts --pbt` が作った order.pbt.ts を使う）。
//
//   cd examples/order-impl-ts && npm install && node mbt.ts [--bug NAME] [--runs N] [--seed S]
//
// 依存なしの model-check.ts と同じ検査を、fast-check の縮小（最小の反例）つきで回す。手で回す（check-all には入れない）。
import { model_test } from "./order.pbt.ts";
import { BUGS, type Bug } from "./order.ts";
import { makeSut } from "./sut.ts";

const args = process.argv.slice(2);
const opt = (name: string) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const bug = opt("--bug") as Bug | undefined;
if (bug && !BUGS.includes(bug)) {
  console.error(`知らない間違い ${bug}（${BUGS.join(", ")}）`);
  process.exit(64);
}
const seed = opt("--seed") === undefined ? undefined : Number(opt("--seed"));
const r = model_test(makeSut(bug), { numRuns: Number(opt("--runs") ?? 200), seed });
if (r.failed) {
  console.log(`ずれました（${bug ?? "正しい実装"}）: ${r.errorInstance instanceof Error ? r.errorInstance.message : String(r.error)}`);
  console.log(`  最小の操作の列: ${JSON.stringify(r.counterexample?.[0])}`);
  process.exit(1);
}
console.log(`${r.numRuns} 回の列がすべて仕様どおりでした（${bug ?? "正しい実装"}）`);
