/-!
# DIMACS の読み取り

`uso800-lrat-check`（LRAT の検査）と `uso800-cnf-check`（変換の検算）が共有する。
どちらの検査でも、ここは信頼の根に入る（短い）。
-/

namespace Uso800Cert

/-- DIMACS の CNF（読み取った結果）。 -/
structure Dimacs where
  numVars : Nat
  clauses : Array (Array Int)

/-- DIMACS を読む。ヘッダー（`p cnf V C`）が先に要り、節の数と変数の範囲がヘッダーと合わなければエラー。
`c` で始まる行は注釈、`0` で節が終わる。 -/
def parseDimacs (text : String) : Except String Dimacs := do
  let mut header : Option (Nat × Nat) := none
  let mut clauses : Array (Array Int) := #[]
  let mut cur : Array Int := #[]
  for line in text.splitOn "\n" do
    let toks : List String :=
      ((line.map fun c => if c.isWhitespace then ' ' else c).splitOn " ").filter (fun t => t != "")
    let first := toks.headD ""
    if first == "" || first.startsWith "c" then
      continue
    if first == "p" then
      match toks with
      | ["p", "cnf", v, c] =>
        match v.toNat?, c.toNat? with
        | some v, some c =>
          if header.isSome then throw "p 行が 2 つあります"
          header := some (v, c)
        | _, _ => throw s!"p 行を読めません: {line}"
      | _ => throw s!"p 行を読めません: {line}"
      continue
    let some (numVars, _) := header | throw "p 行より前に節があります"
    for t in toks do
      match t.toInt? with
      | none => throw s!"整数ではありません: {t}"
      | some 0 =>
        clauses := clauses.push cur
        cur := #[]
      | some n =>
        if n.natAbs > numVars then throw s!"変数の範囲を超えています: {n}"
        cur := cur.push n
  let some (numVars, numClauses) := header | throw "p 行がありません"
  if !cur.isEmpty then throw "最後の節が 0 で終わっていません"
  if clauses.size != numClauses then
    throw s!"節の数が p 行（{numClauses}）と違います（{clauses.size}）"
  return { numVars, clauses }

end Uso800Cert
