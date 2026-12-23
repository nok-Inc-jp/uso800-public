// ランダムな操作の列を TypeScript の実装に投げ、ログを `uso800 trace` に判定させる（差分テスト）。
//
//   node check.ts [--runs N] [--bug NAME] [--partial] [--uso800 PATH]
//
// 正しい実装は全部 conforms（終了コード 0）。間違えた版（--bug）は diverges（終了コード 1）になる。
// uso800 は PATH の `uso800`、または --uso800 / 環境変数 USO800 で指す。
import { spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { BUGS, randomRun, type Bug } from "./order.ts";

const args = process.argv.slice(2);
const opt = (name: string) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const runs = Number(opt("--runs") ?? 20);
const bug = opt("--bug") as Bug | undefined;
const partial = args.includes("--partial");
const uso800 = opt("--uso800") ?? process.env.USO800 ?? "uso800";
if (bug && !BUGS.includes(bug)) {
  console.error(`知らない間違い ${bug}（${BUGS.join(", ")}）`);
  process.exit(64);
}

const spec = join(dirname(fileURLToPath(import.meta.url)), "..", "order.uso");
const dir = mkdtempSync(join(tmpdir(), "order-ts-"));
let diverged = 0;
for (let seed = 0; seed < runs; seed++) {
  const logPath = join(dir, `run-${seed}.json`);
  writeFileSync(logPath, JSON.stringify(randomRun(seed, bug).toLog(partial), null, 2));
  const r = spawnSync(uso800, ["trace", spec, logPath, "--json"], { encoding: "utf8" });
  if (r.error) {
    console.error(`uso800 を起動できません（${uso800}）: ${r.error.message}`);
    process.exit(70);
  }
  // 終了コード: 0 = conforms、1 = diverges、2 = ログか仕様の誤り
  if (r.status === 1) {
    diverged++;
    const d = JSON.parse(r.stdout).result?.divergence;
    console.log(`種 ${seed}: diverges（遷移 ${d?.transition?.from} → ${d?.transition?.to}）ログ: ${logPath}`);
  } else if (r.status !== 0) {
    console.error(`種 ${seed}: uso800 trace が終了コード ${r.status}\n${r.stdout}${r.stderr}`);
    process.exit(2);
  }
}
console.log(`${runs} 回中 ${diverged} 回ずれました（${bug ?? "正しい実装"}${partial ? "・部分ログ" : ""}）`);
process.exit(diverged > 0 ? 1 : 0);
