import Std.Tactic.BVDecide.LRAT
import Uso800Cert.Dimacs

/-!
# uso800-lrat-check

uso800 の「反例なし」の証明書を確かめる小さなプログラム。

    uso800-lrat-check <f.cnf> <f.lrat>

`f.cnf`（DIMACS）が充足不能であることを、Lean 4 core の LRAT 検査器
`Std.Tactic.BVDecide.LRAT.check` で確かめる。この関数は `check_sound`
（`check lratProof cnf = true → cnf.Unsat`）が Lean で証明されている。

信頼するもの: Lean のカーネルと `check_sound` の証明、Lean のコンパイラ（`check` をネイティブで走らせる）、
そして下の DIMACS の読み取り（`parseDimacs`、短い）。ソルバー（CaDiCaL）と LRAT のパーサーは
壊れていれば検査が失敗するだけなので、信頼しなくてよい。

標準出力に JSON を 1 行出す。終了コード: 0 = 受理、1 = 検査器が拒否、2 = 入力が読めない。
-/

open Std.Sat Std.Tactic.BVDecide Uso800Cert

/-- 整数のリテラルの列から `CNF.Clause` を作る（変数 `v` は原子 `v - 1`、DIMACS の添字は 1 始まり）。 -/
def toClause (lits : Array Int) : CNF.Clause Nat :=
  CNF.Clause.ofLiterals <| lits.toList.map fun l => (l.natAbs - 1, decide (l > 0))

def toCNF (d : Dimacs) : CNF Nat :=
  ⟨d.clauses.map toClause⟩

def jsonStr (s : String) : String :=
  "\"" ++ (s.replace "\\" "\\\\" |>.replace "\"" "\\\"" |>.replace "\n" "\\n") ++ "\""

def main (args : List String) : IO UInt32 := do
  let [cnfPath, lratPath] := args
    | IO.eprintln "使い方: uso800-lrat-check <f.cnf> <f.lrat>"
      return 2
  -- ファイルが開けないときも、ほかの読めない入力と同じく JSON の 1 行と終了コード 2
  let text ← match (← (IO.FS.readFile cnfPath).toBaseIO) with
    | .ok t => pure t
    | .error e =>
      IO.println s!"\{\"status\":\"error\",\"reason\":{jsonStr s!"CNF のファイルを開けません: {e}"}}"
      return 2
  let dimacs ← match parseDimacs text with
    | .ok d => pure d
    | .error e =>
      IO.println s!"\{\"status\":\"error\",\"reason\":{jsonStr s!"DIMACS を読めません: {e}"}}"
      return 2
  let proofBytes ← match (← (IO.FS.readBinFile lratPath).toBaseIO) with
    | .ok b => pure b
    | .error e =>
      IO.println s!"\{\"status\":\"error\",\"reason\":{jsonStr s!"LRAT のファイルを開けません: {e}"}}"
      return 2
  let proof ← match LRAT.parseLRATProof proofBytes with
    | .ok p => pure p
    | .error e =>
      IO.println s!"\{\"status\":\"error\",\"reason\":{jsonStr s!"LRAT を読めません: {e}"}}"
      return 2
  let cnf := toCNF dimacs
  if LRAT.check proof cnf then
    IO.println s!"\{\"status\":\"checked\",\"variables\":{dimacs.numVars},\"clauses\":{dimacs.clauses.size},\"lrat_steps\":{proof.size}}"
    return 0
  else
    IO.println s!"\{\"status\":\"failed\",\"reason\":{jsonStr "LRAT 検査器が証明を受理しませんでした"},\"variables\":{dimacs.numVars},\"clauses\":{dimacs.clauses.size},\"lrat_steps\":{proof.size}}"
    return 1
