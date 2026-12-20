# 探索の操作（Round 19・[案]）

Alloy 6・Electrum の「次の解」の選び方を、uso800 に足したもの。いまの `--next`（いまの解と違う解）に加えて、
前の解（**アンカー**）の**どこを変えるか**を選べる。調査は `docs/research/13-electrum.md`。実装は
`crates/uso800-core/src/run/explore.rs`。結果 JSON の `explore` は [counterexample-json.md](counterexample-json.md) の 11 章。

## 1. 4 つの操作

| 操作 | 同じにするところ | 変えるところ | 時相でない仕様 |
|---|---|---|---|
| `fork K` | 状態 0〜K（K を含む）の全関係（`var` でない sig の所属・フィールド = 構造も含む） | 状態 K より先と戻り先（解全体はアンカーと違う） | 断る（`E0010`） |
| `new init` | 構造（`var` でない sig・フィールド） | 初期状態（状態 0 の `var` の関係） | 断る（`E0010`） |
| `new config` | なし | 構造（`var` でない sig・フィールド） | 使える（`--next` と同じく、アンカーと違うインスタンス） |
| `new trace` | 構造と初期状態（= `fork 0`） | 経路（状態 1 以降・戻り先） | 断る（`E0010`） |

- 長さ（状態の数）はアンカーと同じ。`check`・`run` の通常のコマンドだけ（`check deadlock`・`check inductive`・`unbounded steps` は `E0012`。`example` は `check`・`run` のコマンドではないので、`--fork`・`--new` を付けるところがない）
- `new init` は初期状態が、`new config` は構造が、返すたびに必ず別のもの（それまでに返した解とも違う）。`fork`・`new trace` は解全体が別
- `new trace` と `fork 0` は同じ条件（状態 0 に構造も初期状態も入るため）。名前を分けたのは読みやすさのため [案]
- `fork K` は構造も固定する。`for 3 A` の範囲でも、アンカーの `A` が 2 個なら、返る解の `A` も 2 個（`A` が 3 個の解は、`new config` で探す）（Round 22。`selfcheck/explore.uso` で確かめた）
- `new init`・`new config` が返す解の数は、条件を満たす解の数ではなく、違いを見る部分（初期状態・構造）の**値の種類の数**まで。違いを見る部分がアンカーとも返した解どうしとも違うので、同じ初期状態（構造）で経路だけが違う解は 1 つしか返らない（Round 22。`selfcheck/explore-lasso.uso` の `NewInitCount`）
- `fork K` の K は 0 以上 n-1 以下（n は状態の数。範囲外は `E0011`）。K = n-1 のとき、状態はすべて固定されるので、返るのは**戻り先だけが違う解**（戻り先が違えば別の無限の振る舞い。5 章）（Round 22）

## 2. CLI

```
uso800 run   spec.uso [--cmd X] --fork K            [--anchor N] [--next M]
uso800 check spec.uso [--cmd X] --new init|config|trace [--anchor N] [--next M]
```

- `--anchor N`: 元にする解。`--next` と同じ並びの N 番目（既定 1）。足りなければ `E0013`（探索の元にするインスタンスがありません）。`--fork`・`--new` なしの `--anchor` は使い方の誤り（`64`）
- `--next M`: この探索で見つける解の数の上限（既定 1）。ふつうの `--next N`（最初の解も含めて N 個）とは数え方が違う
- `--timeout SEC`（Round 25）: 探索全体の SAT の時間の上限。時間切れで止まったときは、`explore.exhausted` を `false` のまま、`explore.timed_out: true` と警告 E0902 で知らせる
  （「もう別のインスタンスはありませんでした」とは言わない。インスタンスが 1 つも出る前なら status `timeout`・終了コード 3）。MCP の `explore` も `timeout_seconds` で同じ（`timed_out: true`）。`docs/spec/mcp-cli.md` の 14.1.1
- `--fork` と `--new` は 1 つだけ（両方は `64`）。`--anchor` は探索のときだけ。`--certify` とは組み合わせない（`64`）。`--all` とも、`uso800 test` とも組み合わせない（`64`）。`--new` の値は `init`・`config`・`trace` だけ
- 出力は、見つけたインスタンスごとに 1 つの結果。先頭に `インスタンス #1 から fork 1 で見つけたインスタンス（1/3）`（`--plain` は `探索 [fork 1] インスタンス #1 から: 1/3`）の行が付く。`new init` なら `new init`、`new config` なら `new config`、`new trace` なら `new trace` が `fork 1` の所に入る
- 1 つも見つからないときだけ、`インスタンス #1 から fork 1 で探しましたが、もう別のインスタンスはありませんでした`（`--plain` は `探索 [fork 1] インスタンス #1 から: 別のインスタンスはありません`）と、`スコープ: …（有界の検査です。このスコープでは、ほかにありません）` を出す。1 つ以上見つかって尽きたときは、この行は出さず、JSON の `explore.exhausted` が `true` になる（`--next` の数に届かなくても、何も言わずに終わる）
- 終了コードは元のコマンドと同じ（インスタンスが見つかれば `check` は 1、`run` は 0。見つからなければ `check` は 0、`run` は 1）。使い方・診断（`E0010`〜`E0013` を含む）の誤りは 64（メッセージは標準エラーに `uso800 run: [E0011] …` の形）
- 例（`uso800 run spec.uso --fork 1 --next 3 --plain` の先頭）: `探索 [fork 1] インスタンス #1 から: 1/3`
- 診断のメッセージは、時相でない仕様の `E0010` が `別のインスタンスは `--new config`（または `--next`）で探せます` と案内する。`E0011` は `fork の K は 0 以上 2 以下です（前のインスタンスの状態は 3 個）: K = 7` の形（2026-11-30: 実装に合わせて直した。以前は「解 #1 から…で見つけた解」「もう別の解はありませんでした」「別の解がなければ…」と書いていた）

## 3. MCP の `explore`

`{ result_id, op: "fork"|"new_init"|"new_config"|"new_trace", k?, count?, limits? }`。`result_id` は `check`（か `explore`）の結果。
返すのは `{ ok, result_id, op, found, exhausted, results: [結果 JSON + result_id + anchor_result_id], errors }`（時間切れのときは `timed_out: true` と `diagnostics`（E0902）も付く。どちらも、付かないときはキー自体がない）。`count` の既定は 1 で、1〜1000 に丸める。`anchor` は渡した `result_id` の 1 つだけ（CLI の `--anchor` に当たるものはない。別の解を元にするなら、その `result_id` を渡す）。
見つけた解は保存され（直近 64 件まで）、その `result_id` を次の `explore`・`explain`・`eval` に渡せる（探索を連ねられる）。
指定の誤りは `ok: false` と `errors[0]`（`kind: "usage"`。`message` の先頭に `[E0010]`・`[E0011]` など。`fork` に `k` がない・`op` が違うときは番号なしの `usage`）。元の結果に反例・例がないときは `kind: "no_solution"`（CLI の `E0013` に当たる）。
`E0010` の案内は、CLI では `--new config`（または `--next`）、MCP では `op: "new_config"`（と `count`）と、呼び出し元の引数の名前で言う（2026-11-30）。

## 4. 作り方と、対称性の除去との兼ね合い

アンカーと同じ長さで翻訳し直した CNF に、「同じにする」セルの単位節と、「アンカー（と、それまでに返した解）と違う」節
（違いを見るセルだけで作る。`fork`・`new trace` は全セルと戻り先、`new init` は状態 0 の `var`、`new config` は構造）を足して、
尽きるまで繰り返す。返した解は、CNF とは独立に、アンカーとの比較で条件を確かめる（食い違えば内部エラー）。

対称性の除去（lex-leader）は、`option symmetry` のとおり**切らない**。アンカーも同じ制約を満たす解なので、固定しても矛盾しない。
入れ替えが固定したセルの値を動かす述語は、固定部分がアンカーと同じなので、同じ値の別の解も満たす。残る述語は、固定部分を動かさない
入れ替え（固定部分の自己同型）だけで、同型な解を 1 つにまとめるだけ。よって除去が有効なときの結果は、「固定部分の自己同型を除いた、
条件を満たす解」を漏れなく返す。述語は隣り合う互換・先頭 20 セルだけなので、完全な同型の除去ではない（同型な解が重なって残ることはあるが、漏れない）。
`option symmetry = off` なら、ラベルを区別した全解（条件を満たす違いの全部）を、重なりなく返す。

## 5. ラッソの重複（候補 F の確認）

「同じ無限の振る舞いの、別のラッソ（展開の回数・戻り先だけが違う）」は、`--next` や探索の操作では**起きない**。解の探索は最短の長さ n で行い
（`solve` は短い長さから試す）、n より短い表現を持つ振る舞いは、最短が n でなくなるので解にならない。n ちょうどの表現は一意。
n より長い長さで探すと重複する（`crates/uso800-core/tests/explore.rs` の `lasso_duplicates_only_beyond_the_shortest_length`：長さ 2 で重複 0 組、長さ 3 で 1 組）。
ただし、`--steps` を最短に絞らない使い方（将来の「長さを指定して探す」）を足すときは、輪の簡約（戻り先の直前の状態と最後の状態が等しいものや、輪が周期的なものを除く）が要る。

## 6. 見送ったもの

- 結果 JSON を渡す形（`--from result.json`）: JSON の atom の id は存在する原子を詰めて番号を振り直したもの（`Order$0`…）で、宇宙の原子と 1 対 1 に戻せない。代わりに `--anchor N`（決まった並びの N 番目）と、MCP の `result_id`（解を保存してある）にした
- 無界の検査・`check deadlock`・`check inductive` の探索

## 7. ブラウザ（Round 20・[案]）

反例・例のカードに 4 つのボタン（fork・初期状態・構造・経路）を出す。wasm の `explore(src, req)` は CLI の `--fork`・`--new`・`--anchor`・`--next` の `--json` と同じ結果を返し、
`via` で探索の連鎖をたどる（状態を持たない）。いま見ている状態が fork の K。時相でない仕様は「構造を変える」だけ。詳しくは [web.md](web.md) の 9 章。
