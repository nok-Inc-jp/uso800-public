# 「反例なし」の証明書 草案（Round 14・Round 15）

状態: 実装済みの草案。書いた時点では、この文書の項目は**すべて [案]** でした。Round 27 の棚卸しで、r14-008（`--certify`・`--certify-dir` と結果の `certificate`）・r14-009（検査器の信頼の根）・r15-003（`--certify[=native|kernel]` と大きさの上限）・r15-004（変換の検算）が [決定] になりました（decisions.md の Round 27）。それ以外は [案] のままです。

根拠の調査: [research/10-certified-results.md](../research/10-certified-results.md)（Round 14 で段階 1「A（LRAT だけ）」、Round 15 で段階 B「変換の検算」と、カーネルだけで確かめる検査を作りました）。

Round 15 の追加（9〜11 章）:

- `--certify=kernel`: LRAT の検査を、Lean のカーネルの評価だけで行う（Lean のコンパイラを信じなくてよい）。遅いので小さい CNF 向け（9 章）
- 変換の検算: CNF を作る直前の回路を書き出し、Lean が回路から CNF を**別の実装で**作り直して、節の集まりまで一致することを確かめる。`--certify` では常に行う（10 章）
- ブラウザ（WASM）の証明書: 見送り（11 章）

## 1. ねらい

uso800 の「反例なし」は、有界の範囲（スコープとステップ数）のうえで「SAT ソルバーが解なしと答えた」という意味です。
信じているものは 3 層あります。

1. SAT ソルバー
2. CNF 変換（回路 → CNF）
3. 仕様 → Rel-IR → 回路 の翻訳（型検査・スコープ確定・ハッシュコンシングを含む）

`--certify` は **1 層目**を消します。ソルバーに渡した CNF が本当に充足不能であることを、
ソルバーの出した証明（LRAT）を **Lean 4 の検証済みの検査器**に通して確かめます。
Round 15 から **2 層目**も確かめます（10 章）。CNF を作る直前の回路を書き出し、Lean が別の実装で CNF を作り直して、
uso800 の CNF と節の集まりが一致することを見ます（検算。証明ではありません）。3 層目は確かめません（8 章）。

## 2. 使い方

```sh
# 反例なし・例なし（UNSAT）の結果に、証明書をつける
uso800 check examples/order.uso --certify
uso800 run   spec.uso --cmd 3 --certify --solver cadical

# CNF と LRAT を残す（あとで自分で検査し直せる）
uso800 check spec.uso --certify --certify-dir proofs/ --json

# LRAT の検査を Lean のカーネルだけで行う（遅い。小さい CNF 向け。9 章）
uso800 check examples/perm.uso --certify=kernel
```

- `--certify` は `check`・`run` で使える（`test` では使えない。終了コード 64）。`--certify=native`（既定。`--certify` だけと同じ）と `--certify=kernel` を選べる。それ以外の値は終了コード 64。
- 一緒に使えないもの（どれも終了コード 64）: `--fork`・`--new`（探索の結果には付けない）、`--minimize`・`--maximize` と、`minimize`・`maximize` のあるコマンド（診断 E0369。「これより小さいインスタンスはない」の UNSAT は証明書の対象にしていない）。`--certify-dir` は `--certify` と一緒に指定する（単独では 64）。MCP のツールには `--certify` に当たる入力がない（CLI だけ）。
- 証明を出すのは **CaDiCaL**（feature `cadical`）。`cargo build --features cadical`（C++ コンパイラが要る）。
  feature なしのビルドで `--certify` や `--solver cadical` を指定すると、終了コード 64 で分かりやすいエラーになる
  （BatSat は証明を出せない。結果を出すソルバーは `--solver` で別に選べる。BatSat の結果に CaDiCaL で証明書をつけてもよい）。
  エラーの文言は、`--certify` が「このビルドでは使えません（CaDiCaL が入っていません。cargo build --features cadical でビルドしてください）」、`--solver cadical` が「ソルバー「cadical」はこのビルドに入っていません（…）」。
- Lean の検査器は `lean/certcheck`（`uso800-lrat-check`）。見つけ方は次の順。見つからなければ `skipped`（理由つき）。
  1. 環境変数 `USO800_LRAT_CHECK`（実行ファイルのパス）。変換の検算の検査器 `uso800-cnf-check` は、環境変数 `USO800_CNF_CHECK`、なければ同じディレクトリから探す（見つからなければ検算は `skipped`。証明書は `checked` にならない）
  2. カレントディレクトリと `uso800` の実行ファイルの祖先にある `lean/certcheck`。ビルド済みでなければ `lake build` する（Lean 4.36.0 を `lake`（`~/.elan/bin`）から使う）。`--certify=kernel` はこのディレクトリが要る（`lake env lean` を使う）
- `--certify-dir DIR` を付けると、`DIR/cmd<番号>-<k>.cnf`・`.lrat`・`.circuit`（回路の書き出し）を残す。`--certify=kernel` のときは `.kernel.lean`（検査した Lean のファイル）も残す（付けなければ一時ディレクトリに作って検査後に消す）。
  あとから `lean/certcheck/.lake/build/bin/uso800-lrat-check f.cnf f.lrat`、`uso800-cnf-check f.circuit f.cnf`、`lake env lean f.kernel.lean`（`lean/certcheck` で）で検査し直せる。

## 3. 何をするか

CNF ごとに（`check inductive` は base と step の 2 つ、`check deadlock` は長さごとに複数、無界の検査（k-帰納法）の「どの長さでも成り立つ」は base（k = 1 … K）と step（k = K）の K + 1 個。`certify.rs` のテスト `unbounded_holds_gets_a_check_for_every_base_and_the_step` が確かめる）、次の 1〜5 をする
（Round 15 で、変換の検算の 3 を足した。`--certify=kernel` では 5 が別の方式になる。9 章）:

1. ソルバーに渡したのと同じ式を、記録用のバックエンド（`ClauseRecorder`）に変換器で流し込み直して CNF を得る。
   変数の数・節の数が、実際にソルバーに渡したものと同じことを照合する（違えば内部エラー）。同時に、そのときの回路の書き出しを作る（10 章）
2. DIMACS にして sha256 を取る。assumption を使う求解のときは、assumption を**単位節として足した新しい CNF**にして、assumption なしで解く
   （assumption つきの UNSAT は空節で終わらないため。research/10 の 2.3 節）。いまの `--certify` が対象にする求解は assumption を使わない
   （全制約を課した 1 回の求解）ので、単位節は付かない
3. 変換の検算: 回路の書き出しと DIMACS を、Lean の `uso800-cnf-check` に渡し、回路から作り直した CNF との一致を見る（10 章）
4. 新しい CaDiCaL に DIMACS を**読ませて**、LRAT（テキスト形式）の証明を書かせる。
   節の番号を DIMACS の節の順（1 始まり）にそろえるため、API で節を足さずファイル読み込みにする
5. Lean の検査器（`Std.Tactic.BVDecide.LRAT.check`、`check_sound : check lratProof cnf = true → cnf.Unsat` が Lean で証明済み）に、同じ DIMACS と LRAT を渡す。
   `--certify=kernel` なら、CNF と LRAT を Lean のファイルに埋め込み、カーネルだけに確かめさせる（9 章）

CNF ごとの `status` は、4・5 の LRAT の確認と、3 の変換の検算の**両方**が通ったときだけ `checked`。検算が拒否したら `failed`、検算できなかったら（検査器がない・回路の書き出しがない）`skipped`。

CaDiCaL は、読み込みの時点で矛盾が分かる CNF（空節、逆向きの単位節）には証明に何も書かない。
このときだけ、単位伝播による空節の追加（`<id> 0 <ヒント> 0` の 1 行）を uso800 が補う。補った行が間違っていても、検査器が拒否するだけ。

SAT（反例あり・例あり）の結果には証明書を作らない。反例は評価器で検算済みで、それ以上の確かめは要らない。

`--next` と一緒に使ったときは、最初の求解（解がなければ UNSAT）にだけつく。解を数え尽くした「これで全部」の求解（blocking clause を足した求解）には付かない。

## 4. 結果 JSON の `certificate`（[決定]）

（2026-11-30: 実装に合わせて直した。以前の見出しは「[案]」のままだった。Round 27 で r14-008 が [決定] になっている）

`--certify` のときの UNSAT の結果に、最上位の `certificate` が付く（`counterexample-json.md` 5 章）。

```json
"certificate": {
  "status": "checked",
  "format": "lrat",
  "mode": "native",
  "solver": "cadical 3.0.1",
  "checker": "Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check",
  "checks": [
    {
      "status": "checked",
      "cnf_sha256": "10471a0a…",
      "variables": 596, "clauses": 2392,
      "lrat_steps": 484, "lrat_bytes": 21425,
      "prove_ms": 3, "check_ms": 9,
      "cnf_file": "proofs/cmd3-0.cnf", "lrat_file": "proofs/cmd3-0.lrat",
      "translation": {
        "status": "checked", "expected_clauses": 2392, "check_ms": 41,
        "circuit_file": "proofs/cmd3-0.circuit"
      }
    }
  ],
  "trust": {
    "verified": "(1) ソルバーに渡した CNF が充足不能であること（…）。(2) その CNF が、回路から別の実装で作り直した Tseitin 変換と一致すること",
    "assumed": ["仕様から回路への翻訳の正しさ。確かめていない", "…"]
  }
}
```

- `status`: `checked`（すべての CNF を検査器が受理）/ `failed`（検査器が拒否した、またはソルバー同士の答えが食い違った）/ `skipped`（作らなかった。`reason` に理由）
- `reason`: `failed`・`skipped` のときだけ
- `mode`: `native`（既定）か `kernel`（`--certify=kernel`）。`kernel` のときは `checks[].kernel`（`axioms`＝定理が依存した公理、`check_ms`、`--certify-dir` のときは `lean_file`）が付く
- `solver`: 証明を出したソルバー（結果の `tool.solver` と違ってよい）。`checker`: 検査器
- `checks[]`: CNF 1 つごと。`cnf_sha256` は検査した DIMACS のファイルの sha256。`cnf_file`・`lrat_file` は `--certify-dir` のときだけ。
  `translation`: 変換の検算（`status`: `checked`/`failed`/`skipped`、`reason`、`expected_clauses`＝Lean が作り直した節の数、`check_ms`、`circuit_file`＝`--certify-dir` のときだけ）
- `trust`: 確かめたことと、信じていること（8 章）。**必ず付く**
- 調べた範囲は、結果の `bounds` と並べて読む（有界の検査であることは変わらない）

`skipped` になるのは、検査器が見つからない・`lake build` に失敗した・書き込めない、CNF を作る前に矛盾と分かって CNF がない
（理由は「この結果には CNF がありません（翻訳の段階で矛盾と分かったか、調べる状態の数が 0 です）」）、変換の検算ができなかった
（理由は「LRAT は確かめましたが、変換の検算ができませんでした: …」。`uso800-cnf-check` が見つからないときなど）、
`--certify=kernel` で CNF が大きすぎる（9 章）・RAT の行がある、のとき。このビルドに CaDiCaL がなければ、`certificate` の出る入口（`--certify`）で 64 になるので、`skipped` にはならない。

終了コード: `failed` は内部エラーと同じ 70。`checked`・`skipped` は結果の status のまま（`skipped` で「反例なし」は変わらない）。

## 5. CLI の表示

遊び心あり（既定）:

```
-u0 嘘は見つかりませんでした（Hole 5・Pigeon 6・4 bits のスコープで）
  証明書つき！ 「この CNF は充足不能」をLean の検査器で確かめました（CNF 1 件: 596 変数・2392 節）
    cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査
    しかも CNF が回路の Tseitin 変換と一致することも、別の実装（Lean）で確かめました（1/1 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Hole 5・Pigeon 6・4 bits の有界の検査）
```

`--plain`:

```
反例なし（スコープ: Hole 5, Pigeon 6, 4 bits）
証明書: checked（native、CNF 1 件、596 変数・2392 節。cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査。変換の検算: 回路から作り直した CNF との一致 1/1 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Hole 5, Pigeon 6, 4 bits の有界の検査）
```

どちらも、結果の見出しと「矛盾の原因」の行のあとに出る（上の例は、証明書の行だけを抜いた。実際に動かして確かめた）。
`--certify=kernel` では、遊び心ありの 1 行目が「Lean のカーネルだけで確かめました」、2 行目が「cadical 3.0.1 の LRAT 証明を Lean 4.36.0 カーネル（decide +kernel）。検査器 lean/certcheck/Uso800Cert/Kernel.lean が検査」になる（`--plain` は `証明書: checked（kernel、…）`）。
`failed` は次のように出す（実際の文言）。`skipped` は理由だけを出す。

```
  証明書がおかしい！ 検査を通りませんでした: 理由          （--plain は「証明書: failed（理由）」）
  この「反例なし」は証明で裏づけられていません
  証明書は作りませんでした: 理由                           （skipped。--plain は「証明書: skipped（理由）」）
```

## 6. Lean の検査器（`lean/certcheck`）

Lake パッケージ（`lean/` とは別。`lean/` の `lake build` には影響しない）。Lean の core と Std だけを使い、Mathlib は使わない。

```sh
cd lean/certcheck && lake build
.lake/build/bin/uso800-lrat-check f.cnf f.lrat     # 標準出力に JSON を 1 行。終了コード 0=受理、1=拒否、2=入力が読めない
```

`Main.lean` が DIMACS（短い `parseDimacs`。`Uso800Cert/Dimacs.lean`）を読み、Lean の `Std.Tactic.BVDecide.LRAT.parseLRATProof` で LRAT を読み、
`Std.Tactic.BVDecide.LRAT.check` に渡す。DIMACS の変数 `v` は検査器の原子 `v-1`、節の番号は CNF の節の順（1 始まり）。
ヘッダーの節の数・変数の範囲（節のリテラルの絶対値がヘッダーの変数の数を超える）と合わなければ入力エラー（終了コード 2。ヘッダーの変数の数が実際より多い分には受理する）。
ファイルそのものが開けないとき（パスの誤りなど）は、Lean の未捕捉の例外になり、終了コードは 1（JSON は出ない。`uso800` は CNF・LRAT を自分で作るので通常は起きない）。

Round 15 で、同じパッケージに次の 2 つを足した（どちらも Lean の core と Std だけ）。

- `CnfCheck.lean`（実行ファイル `uso800-cnf-check`）: 変換の検算（10 章）
- `Uso800Cert/Kernel.lean`（ライブラリ `Uso800Cert`）: カーネルだけで確かめる RUP の検査器と、健全性の証明（9 章）

## 7. テスト

- `crates/uso800-sat/tests/lrat.rs`・`crates/uso800-sat/src/cnf.rs`: LRAT の形、単位節の足し方、単位伝播の反駁
- `crates/uso800-core/tests/solver_diff.rs`: BatSat と CaDiCaL の差分テスト（題材のすべてのコマンドで、ステータス・最短の長さ・解の数・core の有無が一致。CaDiCaL の解を評価器で検算）
- `crates/uso800-cli/tests/certify.rs`: 題材の UNSAT のコマンドすべてに証明書がつき検査器が受理すること（各 CNF の変換の検算も `checked`）。感度の確認（LRAT の行を消す・壊す、CNF の節を恒真に置き換える・消す、別の CNF と組み合わせる、で検査器が拒否すること）
- `crates/uso800-cli/tests/certify_translation.rs`: 変換の検算（10 章）。一致・一致すべき書き換え・感度・入力エラー・CLI の反映
- `crates/uso800-cli/tests/certify_kernel.rs`: カーネルだけで確かめる検査（9 章）。受理・壊した証明の拒否・公理の確認・大きさの上限
- `crates/uso800-cli/src/certify_kernel.rs` の単体テスト: LRAT の読み取り・Lean のファイルの形・公理の読み取り
- `crates/uso800-cli/tests/solver_option.rs`: `--solver`・`--certify` のオプションの扱い（feature の有無）

Lean が要るテストは `lake` が見つからなければ飛ばす。`USO800_LEAN=1` のときは必須（CI の `lean`・`certificate` ジョブ）。

## 8. 信頼の根と限界（正直に）

**確かめたこと**（`--certify` で `checked` のとき。CNF ごと）

1. ソルバーに渡した CNF が充足不能であること。CaDiCaL の出した LRAT を、Lean の検証済み LRAT 検査器が受理した（`--certify=kernel` なら、Lean のカーネルだけが評価して受理した。9 章）
2. その CNF が、uso800 が書き出した回路から、別の実装（Lean の `uso800-cnf-check`）で作り直した Tseitin 変換と、節の集まり（変数の付け替えを除いて）まで一致すること（10 章）

**確かめていないこと（信じているもの）**

- 仕様から回路（Circuit-IR）への翻訳（型検査・スコープ確定・Rel-IR・回路の構築・ハッシュコンシング）。3 層目。翻訳が間違っていれば、CNF は充足不能でも仕様の「反例なし」は間違いうる。
  この層は反例の評価器による検算（SAT の側）と、Alloy との差分テストなどで守っている
- 回路の書き出し（`crates/uso800-core/src/cert_export.rs`）が、変換器に渡した回路を忠実に写していること。書き出しは uso800 の関数で、検算の入力になる。
  回路の書き出しが間違っていれば、検算が通っても変換の正しさは言えない（ただし、書き出しを間違えて、しかも CNF と一致する、という偶然は起きにくい。10 章の感度のテスト）
- 変換の検算は「いまの作り方」に対するもの。Tseitin の両方向の節、根の AND を平坦に要求する、という形が期待になっている。変換の作り方を変えたら、`CnfCheck.lean` を合わせて直す（合わなければ不一致になるので、気づかずに通ることはない）
- 検算の検査器（`CnfCheck.lean`）の正しさ。これはネイティブに動かしていて、証明していない（Lean のコンパイラを信じている）。約 220 行（コメントを含む）
- 証明書の CNF は、ソルバーに渡した CNF を**同じ変換器で作り直した**もの。変数の数・節の数は照合するが、節の中身が同じことまでは確かめていない
  （変換は決まった順序で動くので同じはずだが、確認はしていない。検算が確かめるのは、証明書の CNF と回路の関係）
- Lean のカーネル。`native`（既定）では、さらに Lean のコンパイラ。`native` の検査器は `check` を**ネイティブにコンパイルして実行**する。`check_sound` は論理的な定義についての定理で、
  コンパイル結果が定義どおりに動くことは Lean のコンパイラを信じている（`native_decide` と同じ種類の信頼）。`kernel` ではコンパイラを信じない（9 章）
- DIMACS の読み取り（`lean/certcheck/Uso800Cert/Dimacs.lean` の `parseDimacs`、約 35 行。`native` と検算で使う）。`kernel` では、CNF のデータは uso800 が Lean のファイルに直接書き出す
  （DIMACS の sha256 を添える）。どちらも、LRAT のパーサーは壊れていれば検査が失敗するだけなので、信頼に入らない
- `kernel` では、さらに `Sat`・`litVal`（CNF の意味の定義。10 行弱）と、定理 `sound` の主張を信じている（`lean/certcheck/Uso800Cert/Kernel.lean`）。検査器そのもの（`goK`）は、`sound` で健全性が証明されているので信じなくてよい
- 有界であること。範囲（`bounds`）より大きい世界は調べていない。`certificate` は「無界に成り立つ」とは言わない

**限界**

- CaDiCaL は C++ で、WASM（ブラウザ）では使えない。ブラウザの結果には証明書がつかない（11 章）
- `check inductive`・`check deadlock` のように複数の求解でできた UNSAT は、すべての CNF の検査が通ったときだけ `checked`
- 大きい CNF では LRAT が大きくなる（題材 405 件の LRAT は合計で約 21 MB、Lean の `native` の検査は最も遅いもので 0.2 秒。research/10 の見積もりでは数百 MB の証明で数分）。`native` には時間・メモリの上限は設けていない。`kernel` には大きさの上限がある（9 章）
- bounded variable addition（`factor`）は LRAT に書けないので切っている（CaDiCaL の速さがわずかに落ちる）
- 証明書の対象は「全制約を課した 1 回の求解」だけ。unsat core（矛盾の原因）の正しさは、証明書では保証されない
- `--next` の「これで全部」の求解には付かない（blocking clause を足した求解の CNF は記録していない）
- `test` ブロック・`example` の UNSAT は対象外

## 9. カーネルだけで確かめる検査（`--certify=kernel`、Round 15）

`native` の検査は、Lean の検査器を**コンパイルして実行**する。コンパイル結果が定義どおりに動くことは、Lean のコンパイラを信じている。
`--certify=kernel` は、検査を **Lean のカーネルの評価だけ**で行う（`decide +kernel`。`native_decide` の公理 `Lean.ofReduceBool` を使わない）。

### 方式

CNF と LRAT を Lean のファイル（`cmd<番号>-<k>.kernel.lean`）に埋め込み、`lake env lean` に読ませる。

```lean
import Uso800Cert.Kernel
open Uso800Cert
set_option maxRecDepth 1000000
set_option maxHeartbeats 0
def cnfData : List (List Nat) := [[2,5],[3],...]   -- リテラルは +v → 2v、-v → 2v+1
def proof : List Step := [.add 5 [2,5] [1,3], .del [1,2], ..., .add 99 [] [7,8]]
theorem chk : goK (mkF 1 {} cnfData) proof = true := by decide +kernel
theorem unsat : ∀ a : Nat → Bool, ¬ Sat a cnfData := sound cnfData proof chk
#print axioms unsat
```

- `Sat`・`litVal`（CNF の意味）と `sound`（`goK … = true` なら、どんな割り当てでも CNF は満たされない）は `lean/certcheck/Uso800Cert/Kernel.lean`。
  公理は Lean の標準の `propext`・`Classical.choice`・`Quot.sound` だけ。uso800 は `#print axioms` の出力を読み、**この 3 つ以外が 1 つでもあれば失敗**にする
  （名簿方式。Lean 4.36 では `native_decide` は `Lean.ofReduceBool` ではなく補助の公理 `…native_decide.ax…` を作るので、名前で禁じるのではなく許すものを決めている。テストで確認）
- 検査器 `goK` は、core の `Std.Tactic.BVDecide.LRAT.check` ではなく、**自分で書いた RUP の検査器**（`Std.TreeMap` と構造再帰。定義は約 50 行）。
  core の検査器はカーネルで評価できない: 割り当てが `Std.HashMap`（`USize`・`System.Platform.numBits` に依存して簡約が止まる）、本体が整礎再帰（`termination_by`。カーネルでは簡約が止まる）。
  そのため、core の検証済みの検査器の補題は使えず、健全性（`sound`）を自分で証明した（`Kernel.lean` 全体で約 270 行、コメントを含む）
- RUP の行（追加と削除）だけを扱う。RAT の行（ヒントに負の数がある行）は `skipped`（理由つき）。CaDiCaL は `factor` を切れば RUP だけを出すので、題材では起きていない
- ファイルのリテラルは自然数に符号化している（`Int` の数値の読み込みが遅く、369 節で 20 秒かかったため）。符号化は `Sat` の定義の中で復号する

### 使える範囲と速さ（測定。このリポジトリの題材）

カーネルの評価は遅く、メモリを使う。小さい CNF 向け。

| CNF | LRAT | 時間 | メモリ |
|---|---|---|---|
| 14 変数・36 節 | 11 行 | 0.5〜1.6 秒 | わずか |
| 82 変数・285 節 | 24 行 | 2.4〜6.2 秒 | |
| 116 変数・369 節（鳩ノ巣 Hole 3・Pigeon 4） | 78 行 | 4.3 秒 | |
| 175 変数・626 節 | 81 行 | 6.9 秒 | |
| 187 変数・825 節 | 228 行 | 26.6 秒 | |
| 335 変数・1366 節 | 51 行 | 12.6 秒 | |
| 406 変数・1298 節 | 350 行 | 約 20 秒 | 約 3.3 GB |
| 596 変数・2392 節（鳩ノ巣 Hole 5・Pigeon 6） | 484 行 | 約 50〜56 秒 | 約 7.3 GB |

（`native` は、同じ題材で最も遅いものでも 0.2 秒。時間は、`lake env lean` の起動とファイルの読み込みを含む。debug ビルドの uso800 での目安で、並行して走らせると遅くなる。
2026-11-30 に release ビルド（CaDiCaL つき）で測り直したところ、変数・節・LRAT の行数は表のとおりで、時間は 116 変数・369 節が 2.8 秒、406 変数・1298 節が 12.7 秒、596 変数・2392 節が 32.9 秒だった。）

時間はおおよそ「LRAT の行数 × 節の数」に比例し、メモリは節の数と行数に応じて増える。
題材の UNSAT の 376 件（`check`）のうち、既定の上限（2 つとも超えない）に収まるのは 301 件。
それより大きいものは、`kernel` では `skipped`（理由つき）にし、`native` での確認を勧める。

大きさの上限（既定）: 節 3000 まで・LRAT 800 行まで。環境変数 `USO800_KERNEL_MAX_CLAUSES`・`USO800_KERNEL_MAX_STEPS` で変えられる（0 は無制限）。**[案]**

### 信頼

- 信じるもの: Lean のカーネル（コンパイラは信じない）、`Sat`・`litVal` の定義と `sound` の主張（`Kernel.lean`）、Lean のファイルに埋め込んだ CNF のデータ
- 信じなくてよいもの: 検査器 `goK`（`sound` が証明済み）、LRAT のデータ、ソルバー
- 変換の検算（10 章）は、`kernel` でも `native` のまま（Lean のコンパイラを信じる検算）

## 10. 変換の検算（回路 → CNF、Round 15）

research/10 の段階 B。「仕様から CNF への変換」のうち、**回路（Circuit-IR）から CNF への Tseitin 変換**を確かめる。
証明ではなく、別の実装による**検算**（translation validation）。

### 方式（案 B の「Lean の中で作り直す」を採った）

research/10 の段階 B は、Circuit-IR を Lean に出して Tseitin を作り直す案だった。実装は 2 通りあった:

| 案 | 手間 | 効果 |
|---|---|---|
| (a) Lean の `Std.Sat.AIG.toCNF`（検証済みの Tseitin）に写して使う | 大。n 項 AND を 2 入力 AND に直す必要があり、CNF の形が uso800 のものと一致しない。同一性ではなく「充足不能の同値」しか言えない | 検証済みの変換に頼れるが、uso800 の CNF そのものの検算にならない |
| (b) Lean で、uso800 と同じ形の Tseitin を**自分で書き直す**（採用） | 小（約 220 行、コメントを含む）。節の集まりが一致することを直接確かめられる | uso800 の Rust の変換器と独立した実装での検算。Lean 側の実装は証明していない（ネイティブ実行） |

(b) を採った。uso800 の外の独立した小さな実装を別言語で書く案もあったが、`lean/certcheck` が既にあり、Lean なら将来、検算の検査器自体を証明に格上げする道がある。

### 流れ

1. uso800 が CNF を作る直前の回路のうち、根から届く節点を、行ごとのテキスト（`cmd<番号>-<k>.circuit`）に書き出す（`crates/uso800-core/src/cert_export.rs`）。節点（定数・入力・n 項 AND）、根のゲート、変換器が各節点に割り当てた CNF のリテラル
2. Lean の `uso800-cnf-check <circuit> <cnf>` が、**回路だけから**期待する節を作る（根の要求の展開、届いた節点の Tseitin の節）。uso800 の Rust の変換器は使わない
3. 割り当て（節点 → リテラル）が、期待する節点の集まりをちょうど覆い、変数が互いに異なり 1..変数の数をちょうど埋めることを確かめる。そのうえで、期待する節の集まりと CNF の節の集まりを、節の中と節の順を無視して（重複は数えて）比べる
4. 一致なら `matched`（終了コード 0）、不一致なら `mismatch`（1、最初の食い違いを理由に出す）、読めない入力は 2

### 期待する CNF（「いまの作り方」）

- 根の要求: TRUE は何もしない。FALSE は空節。否定なしの AND は子を個別に要求する。否定つきの AND は「子の否定の選言」の 1 節。それ以外（入力・定数・その否定）は単位節。同じゲートの要求は 1 回だけ
- 届いたゲートの節点ごと: AND は `(¬v ∨ lit(c))`（子ごと）と `(v ∨ ¬lit(c₁) ∨ … ∨ ¬lit(cₙ))`。定数は `(¬v)`。入力は節なし

### 結果

- 題材の UNSAT のコマンド（`check`・`run`。405 件）の CNF すべてで一致（`certify.rs` の全題材のテストが、各 CNF の `translation.status == checked` と、`expected_clauses` が CNF の節の数と同じことを確かめる）
- 感度（`certify_translation.rs`。題材の中くらいの CNF 9 件（鳩ノ巣・注文・順列・時相・帰納・整数・文字列の題材から）に、変異を加えて検算が不一致にすること）:
  - 回路の書き出しを 1 か所変える: 子の否定の反転・子を 1 つずらす・`v`（割り当て）の行を消す・節点の行を消す・根の否定の反転、**451 件がすべて不一致**。2 つの割り当ての入れ替えは 89 件のうち 88 件（残り 1 件は回路の対称性による同じ CNF で、欠陥ではない）
  - CNF を 1 か所変える: リテラルの反転・別の変数への置き換え・節の削除・節の重複・単位節の追加・リテラルを 1 つ減らす、**714 件がすべて不一致**
  - 一致すべき書き換え（節の順・節の中の順の並べ替え、変数の付け替え）は一致する
- CLI: 検算が不一致なら証明書は `failed`、検算できなければ `skipped`（LRAT が通っていても `checked` とは言わない）。偽の検査器を差し込むテスト

### 限界

- 確かめるのは「CNF が、書き出した回路の Tseitin 変換である」こと。回路が仕様の正しい翻訳かは確かめていない
- 回路の書き出しが回路を忠実に写しているかは、書き出しの関数を信じている
- 検算の検査器はネイティブ実行で、証明していない
- 変換の作り方（`cnf.rs`・`symmetry.rs` など）が変わったら、`CnfCheck.lean` の期待を合わせる必要がある
- 研究課題（段階 D）: 回路の意味と関係論理の式の意味が一致することの証明。やっていない

## 11. ブラウザ（WASM）の証明書: 見送り（Round 15）

research/10 の段階 2（BatSat の `Callbacks` で DRAT を記録する）は、**見送った**。理由:

- BatSat の `Callbacks`（`on_new_clause`・`on_delete_clause`）で DRAT は書けるが、LRAT のヒントは取れない。DRAT を検査するには、検査器が自分で単位伝播を再実行する必要がある。
  Lean に ヒントなしの（DRAT の）検査器を足すか、drat-trim で LRAT に変換する必要がある。drat-trim のような外部バイナリは取ってこない方針なので、前者になる
- BatSat は、レベル 0 で偽のリテラルを節から取り除くとき（`remove_satisfied`）にコールバックを呼ばない（research/10 の 2.1 節）。DRAT の検査器が同じ事実を導けるかは実測が要り、削除の対応がずれて遅くなることもある
- ブラウザの中で Lean の検査器は動かない。結果として「ブラウザが DRAT を出し、あとでデスクトップの Lean が検査する」形になり、ブラウザの利用者にとっての価値（その場で確かめる）が薄い
- 作るべきものは、ヒントなしの検査器（Lean で書き直し・健全性の証明）と、BatSat の記録の正しさの確認で、今回の範囲（カーネルの検査・変換の検算）より大きい

今後やるなら、(1) BatSat から DRAT を出す（`Callbacks`）、(2) ヒントなしの RUP 検査を `Uso800Cert/Kernel.lean` に足す（`prop` が既に「単位伝播で矛盾まで」を持つので、ヒントを探す版にする）、(3) ブラウザは DRAT を書き出して保存するだけにする、の順が最短。

## 12. 今後の候補

- 検算の検査器（`CnfCheck.lean`）を証明に格上げする（回路の意味と CNF の充足可能性の同値を Lean で証明する。`Std.Sat.AIG.toCNF_equisat` の流用も候補）
- 回路の書き出しの正しさを、評価器との差分テストで守る（研究/10 の段階 C）
- 仕様 → 回路の翻訳の検証（段階 D。研究規模）
- 証明を Lean の定理（`Unsat`）にして残す（lrat-catcher の `lrat_reflect` など）。`kernel` は、定理 `unsat` を作るが、保存はしていない（`--certify-dir` の `.kernel.lean` が、そのまま定理を含む）
- BatSat から DRAT を出す（11 章）
- カーネルの検査の速さ（`Std.TreeMap` の代わりに配列、ヒントの前処理など）
