# lean/certcheck — 「反例なし」の証明書の検査器

`uso800 check --certify` が作った CNF（DIMACS）と LRAT の証明、回路の書き出しを、Lean 4 で確かめる小さなプログラムの集まりです。
Lean の core と Std だけを使います（Mathlib なし）。
`lean/`（仕様の書き出しの Lake パッケージ）とは別のパッケージで、`lean/` の `lake build` には影響しません。

```sh
cd lean/certcheck && lake build
.lake/build/bin/uso800-lrat-check f.cnf f.lrat      # LRAT の検査。標準出力に JSON を 1 行。終了コード 0=受理、1=拒否、2=入力が読めない
.lake/build/bin/uso800-cnf-check f.circuit f.cnf    # 変換の検算（回路から CNF を作り直して一致を見る）。終了コード 0=一致、1=不一致、2=入力が読めない
lake env lean f.kernel.lean                          # カーネルだけで確かめる検査（--certify=kernel が書き出すファイル）
```

| ファイル | 役割 |
|---|---|
| `Main.lean`（`uso800-lrat-check`） | DIMACS と LRAT を読み、`Std.Tactic.BVDecide.LRAT.check`（`check_sound` が証明済み）に通す。Lean のコンパイラを信じる |
| `CnfCheck.lean`（`uso800-cnf-check`） | 回路の書き出しから Tseitin の CNF を Lean で作り直し、uso800 の CNF と節の集まりが一致することを確かめる（変換の検算） |
| `Uso800Cert/Kernel.lean`（ライブラリ） | カーネルだけで確かめる RUP の検査器 `goK` と、健全性の定理 `sound`。公理は Lean の標準の 3 つだけ |
| `Uso800Cert/Dimacs.lean` | DIMACS の読み取り（`Main.lean` と `CnfCheck.lean` が共有） |

`uso800 check --certify` は、これらを自分で探して（なければ `lake build` して）呼びます。
環境変数 `USO800_LRAT_CHECK`・`USO800_CNF_CHECK` で実行ファイルの場所を指定することもできます。
信頼の根と限界は [docs/spec/certificate.md](../../docs/spec/certificate.md) の 8〜10 章。
