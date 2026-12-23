# lean/ — uso800 の Lean 4 パッケージ

uso800 の仕様（`.uso`）を Lean 4 の定義と定理の文に書き出したものを置き、Lean で検査するためのパッケージです。
設計は [docs/spec/lean4.md](../docs/spec/lean4.md)（実装の細部は 10 章）。Lean 4.36.0、Mathlib は使いません（Lean の core だけ）。

| ファイル | 中身 |
|---|---|
| `Uso800/Rel.lean` | 書き出したコードが使う共通の定義（結合・推移閉包・反射推移閉包）。推移閉包は宇宙の大きさまで繰り返して正確に表す |
| `Uso800/Int.lean` | 整数（`BitVec N`）の共通の定義。`IV N = Option (BitVec N)`（`none` は未定義）、`allBV N`、`plus`・`minus`・`mul`・`div`・`rem`・`sum`・比較 |
| `Uso800/Lasso.lean` | 時相の仕様の共通の定義と補題。`Shift`（時刻をずらす）・`Lasso`（周期的な列）・`Always`・`Eventually`・`Until`、ラッソで `∀ j`・`∃ j` を `j < l + p` に縮める補題（`sorry` なしで証明）と、それから作る `Decidable` のインスタンス |
| `Uso800/Past.lean` | 過去の演算子（`once`・`before`・`since` など）を使う仕様の共通の定義と補題。`Hist`（位置・`back`・`win`）、`PerM`（式の値の周期性を式の構造から組む型クラス）、`Always` などの `Decidable`（`sorry`・`Classical` なし。docs/spec/lean4.md 17 章） |
| `Uso800/RelLemmas.lean` | `Rel.closure` と `Relation.TransGen` の同値の補題（`closure_iff_transGen`・`rclosure_iff_reflTransGen` ほか。`sorry` なし。docs/spec/lean4.md 14 章） |
| `Uso800/Command.lean` | `#uso800` コマンド（Lean のファイルから `uso800` を呼ぶ） |
| `Tests/` | 補題の確認（公理・前提が要ること）と、補題を使った例（`Perm` の「ロールの継承は循環しない」） |
| `Examples/Perm.lean` | `examples/perm.uso` から生成したもの（構造だけの仕様。反例を `decide` で検査） |
| `Examples/Order.lean` | `examples/order.uso` から生成したもの（時相の仕様。反例・例はラッソの具体値で `decide` する） |

## 使い方

```sh
# .uso から Lean を書き出す（結果を反映する。--no-results なら定義と定理の文だけ）
uso800 lean examples/perm.uso --module Examples.Perm --out lean

# Lean で検査する（sorry の警告は出る。decide の反例の検査はすべて通る）
cd lean && lake build
```

`Examples/*.lean` は生成物です。**直接編集しないでください**（正本は `.uso`）。`.uso` を変えたら、上のコマンドで生成し直して
コミットします。CI は、生成し直しても変わらないことを確かめます。

## 書き出しの形（要点）

- `structure <Spec>Inst (α : Type)`: sig とフィールドは `Bool` の関数（`var` は `Nat → …`）。`univ : List α` が有限の宇宙
- 名前空間 `<Spec>Inst` の中に、構造の制約 `structural`、invariant・述語・関数・表明の `def`、`facts`（前提すべて）
- 表明と `test expect … is theorem` は `<Spec>Inst.thm` の中の `theorem … (h : m.facts) : … := by sorry`。注釈に、uso800 で調べた範囲と結果と `.uso` の sha256
- 反例（`check` の違反）と例（`run`）は `Fin n` の具体値の `def cex_…` と `example : cex.facts ∧ ¬ cex.X := by decide`。
  反例があると分かった表明は `theorem` にしません
- 時相の仕様（`var`・`init`・`action`）は、式を「ずらした値」の上の述語（`Uso800.Always m (fun m_1 => …)`）で書きます。反例・例はラッソ（`Uso800.Lasso.fold`）の具体値で、`decide` が無限のトレースでの主張を確かめます（docs/spec/lean4.md 12 章）。`always P`（`P` は状態の式）の表明は、帰納法の骨組み（`X_init`・`X_step` が `sorry`、本体 `X` はそこから帰納法で閉じる）にします
- 整数（`Int`・`#`・`plus`）は `BitVec N` で書き出します（構造体と定理が幅 `N` を引数に取る。docs/spec/lean4.md 11 章）。整数と原子が混ざる列（`univ`・`iden`・`Sig + Int`）は `α ⊕ BitVec N`（`m.allM`）で書きます。文字列は、リテラルごとの原子（構造体の `lit_k`）と `String` の集合 `strs` で書き出します（docs/spec/lean4.md 13 章）

## `#uso800`（Lean から uso800 を呼ぶ）

```lean
import Uso800

#uso800 check "examples/perm.uso"                          -- 反例あり: warning（範囲・関係つき）
#uso800 check "examples/perm.uso" "StaffCannotReadSecret"  -- コマンド名（か番号）を選ぶ
#uso800 run   "examples/perm.uso"                          -- 例あり: info
#uso800 test  "examples/perm.uso"
#uso800 parse "examples/perm.uso"
```

`uso800 … --json` の結果を読んで、反例なし（どこまで調べたか）・反例あり・仕様のエラーを Lean のメッセージ（info・warning・error）で出します。
`uso800` のバイナリは、`set_option uso800.bin "…"`、環境変数 `USO800_BIN`、`lean` の隣、`PATH` の順に探します。
見つからないときはエラー（`set_option uso800.optional true` なら警告で飛ばす）。ファイルをコンパイルするたびに走る（`#eval` と同じ）ので、
`lake build` の対象には入れていません。

## `Relation.TransGen` の補題

```lean
Uso800.Rel.closure_iff_transGen (u) (r) (hr : ∀ x y, r x y = true → y ∈ u) a b :
  Rel.closure u r a b = true ↔ Relation.TransGen (fun x y => r x y = true) a b
-- 宇宙が全原子を含む（∀ x, x ∈ u）形: closure_iff_transGen_of_univ。反射推移閉包: rclosure_iff_reflTransGen
```

書き出した定理の証明では、`Rel.closure m.univ m.parent a b = true` をこの補題で `TransGen` に書き直してから進めます
（使用例: `Tests/PermAcyclic.lean`）。

## 差分テスト

```sh
USO800_LEAN=1 cargo test -p uso800-lean --release -- --nocapture
```

uso800 のテスト題材（`alloy_classics` など）のうち書き出せるものを Lean で全部コンパイルし、反例・例を `decide` で確かめます。
uso800 の評価器と Lean の意味が食い違えば落ちます。`lake` が見つからないときは飛ばします（`USO800_LEAN=1` のときは失敗）。

`USO800_LEAN=1 cargo test -p uso800-lean --release --test lean_command` は、`#uso800` と補題を、実際の `uso800` のバイナリで確かめます。
