// 生成: uso800 export ts examples/order.uso（雛形。`Sut`（書き出したコードの中の型）を実装して使う）
//
// 仕様: examples/order.uso（sha256 33107b20d74f1314ee59fc421cad396d2326b4dd0827a9e0d2bc3a7aa0589d12）
// スコープ: Status 4 値・Item 2 個・Order 3 個（有界。原子の数はちょうどこの数）
//
// 任意の操作の列（**拒むべき操作も含む**）を実装に投げて、毎回、実装の状態を抽象化関数で写したものを仕様に照らす:
//   成功 ⇔ ガード、成功なら仕様の 1 回の遷移（効果とフレーム）、失敗なら状態は変わらない、invariant が保たれる。
// ガードが偽の操作を生成しないと、「ゆるすぎる」間違い（拒むべき操作を受け入れる）は見つからない（docs/research/17）。
// fast-check が要る（`npm install --save-dev fast-check`）。
import fc from "fast-check";
import * as M from "./order.model.ts";

// 人が書くのは `M.Sut`（実装を包む型）の実装だけ。`M.run_ops` が 1 つの操作の列を仕様に照らす。

/** fast-check で回す。`ops` は拒むべき操作も含めて、操作の全部の組から選ぶ。 */
export function model_test<Impl>(sut: M.Sut<Impl>, opts: { numRuns?: number; maxLength?: number; seed?: number } = {}): fc.RunDetails<[M.Op[]]> {
  const op = fc.constantFrom(...M.allOps());
  return fc.check(
    fc.property(fc.array(op, { maxLength: opts.maxLength ?? 30 }), (ops) => M.run_ops(sut, ops)),
    { numRuns: opts.numRuns ?? 200, seed: opts.seed, verbose: 0 },
  );
}

