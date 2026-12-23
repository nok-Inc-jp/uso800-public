import Std.Data.HashMap
import Std.Data.HashSet
import Uso800Cert.Dimacs

/-!
# uso800-cnf-check — 変換の検算（回路 → CNF）

    uso800-cnf-check <circuit.txt> <f.cnf>

uso800 が CNF を作る直前の回路（Circuit-IR の、根から届く部分）の書き出しと、uso800 が出した CNF（DIMACS）を受け取り、
**この Lean のプログラムが回路から CNF を作り直して**、uso800 の CNF と節の集まり（重複も数えた多重集合）が一致することを確かめる。
uso800 の Rust の変換器（`crates/uso800-core/src/cnf.rs`）は使わない。別の実装による検算（translation validation）。

## 回路の書き出し（行ごと）

    uso800-circuit 1
    root <g>            根のゲート（`g = 節点番号 * 2 + 否定ビット`。0 = FALSE、1 = TRUE）
    n <i> c             節点 i は定数 FALSE
    n <i> i             節点 i は入力
    n <i> a <g> <g> …   節点 i は n 項 AND（子はゲート）
    v <i> <lit>         節点 i（否定なし）に uso800 が割り当てた CNF のリテラル（DIMACS の整数）

## 期待する CNF（Tseitin 変換。「いまの作り方」）

- 根の要求: `TRUE` は何もしない。`FALSE` は空節。否定なしの AND は子を個別に要求する。否定つきの AND は
  「子の否定の選言」の 1 節。それ以外（入力・定数・その否定）は単位節。同じゲートの要求は 1 回だけ。
- 要求から届いたゲートの節点ごとに（子を辿って閉包を取って）、`v` = その節点のリテラル、`lit(c)` = 子ゲートのリテラル（否定ビットを反映）として:
  AND は `(¬v ∨ lit(c))`（子ごと）と `(v ∨ ¬lit(c₁) ∨ … ∨ ¬lit(cₙ))`、定数は `(¬v)`（節点のリテラルが偽に固定される）、入力は節なし。
- リテラルを割り当てるのは、閉包に入った節点だけ（`v` の行の節点の集まりが閉包と一致する）。割り当てた変数は互いに異なり、1..変数の数をちょうど埋める。

節の中のリテラルの順と節の順は問わない。リテラルの割り当て（`v` の行）は uso800 の主張だが、検算の中で検査される（閉包・単射・全射）。

標準出力に JSON を 1 行。終了コード: 0 = 一致、1 = 不一致、2 = 入力が読めない。
-/

open Uso800Cert

inductive Node where
  | const
  | input
  | and (ch : Array Nat)

structure Circ where
  root : Nat
  nodes : Std.HashMap Nat Node
  lits : Std.HashMap Nat Int

def parseNat (s : String) : Except String Nat :=
  match s.toNat? with
  | some n => pure n
  | none => throw s!"自然数ではありません: {s}"

def parseCircuit (text : String) : Except String Circ := do
  let mut rootG : Option Nat := none
  let mut nodes : Std.HashMap Nat Node := {}
  let mut lits : Std.HashMap Nat Int := {}
  let mut seenHeader := false
  for line in text.splitOn "\n" do
    let toks := (line.splitOn " ").filter (· != "")
    match toks with
    | [] => continue
    | ["uso800-circuit", "1"] => seenHeader := true
    | ["root", g] => rootG := some (← parseNat g)
    | ["n", i, "c"] => nodes := nodes.insert (← parseNat i) .const
    | ["n", i, "i"] => nodes := nodes.insert (← parseNat i) .input
    | "n" :: i :: "a" :: gs =>
      let mut ch : Array Nat := #[]
      for g in gs do ch := ch.push (← parseNat g)
      nodes := nodes.insert (← parseNat i) (.and ch)
    | ["v", i, l] =>
      match l.toInt? with
      | some l => lits := lits.insert (← parseNat i) l
      | none => throw s!"整数ではありません: {l}"
    | _ => throw s!"読めない行です: {line}"
  if !seenHeader then throw "ヘッダー（uso800-circuit 1）がありません"
  let some root := rootG | throw "root の行がありません"
  return { root, nodes, lits }

/-- 期待する節を作る状態。 -/
structure Gen where
  c : Circ
  clauses : Array (Array Int) := #[]
  /-- 要求したゲート（同じゲートは 1 回だけ）。 -/
  asserted : Std.HashSet Nat := {}
  /-- リテラルが要る節点（閉包に入れる予定・入れた）。 -/
  need : Std.HashSet Nat := {}
  work : Array Nat := #[]

abbrev GenM := StateT Gen (Except String)

/-- ゲートのリテラル（節点を閉包に入れる）。 -/
def litOf (g : Nat) : GenM Int := do
  let s ← get
  let n := g / 2
  let some l := s.c.lits[n]? | throw s!"節点 {n} に v の行（リテラルの割り当て）がありません"
  if !s.need.contains n then
    set { s with need := s.need.insert n, work := s.work.push n }
  return if g % 2 == 1 then -l else l

def push (cl : Array Int) : GenM Unit :=
  modify fun s => { s with clauses := s.clauses.push cl }

/-- 節点 `n` の定義の節（`litOf` で子を閉包に入れる）。 -/
def define (n : Nat) : GenM Unit := do
  let s ← get
  let some node := s.c.nodes[n]? | throw s!"節点 {n} が回路の書き出しにありません"
  let some v := s.c.lits[n]? | throw s!"節点 {n} に v の行がありません"
  match node with
  | .const => push #[-v]
  | .input => pure ()
  | .and ch =>
    let mut big : Array Int := #[v]
    for g in ch do
      let l ← litOf g
      push #[-v, l]
      big := big.push (-l)
    push big

/-- 根の要求を展開する（`assert_true` に相当）。 -/
def assertTop (root : Nat) : GenM Unit := do
  let mut stack : Array Nat := #[root]
  while !stack.isEmpty do
    let g := stack.back!
    stack := stack.pop
    if g == 1 then continue
    if g == 0 then
      push #[]
      continue
    let s ← get
    if s.asserted.contains g then continue
    set { s with asserted := s.asserted.insert g }
    let some node := s.c.nodes[g / 2]? | throw s!"節点 {g / 2} が回路の書き出しにありません"
    match node with
    | .and ch =>
      if g % 2 == 0 then
        stack := stack ++ ch
      else
        let mut cl : Array Int := #[]
        for x in ch do cl := cl.push (-(← litOf x))
        push cl
    | _ => push #[← litOf g]

def drain : GenM Unit := do
  repeat
    let s ← get
    match s.work.back? with
    | none => break
    | some n =>
      set { s with work := s.work.pop }
      define n

def lexLt (a b : Array Int) : Bool :=
  let rec go (i : Nat) (fuel : Nat) : Bool :=
    match fuel with
    | 0 => false
    | fuel + 1 =>
      match a[i]?, b[i]? with
      | none, none => false
      | none, some _ => true
      | some _, none => false
      | some x, some y => if x < y then true else if y < x then false else go (i + 1) fuel
  go 0 (a.size + b.size + 1)

def normalize (cls : Array (Array Int)) : Array (Array Int) :=
  (cls.map fun c => c.qsort (· < ·)).qsort lexLt

def showClause (c : Array Int) : String :=
  " ".intercalate (c.toList.map toString) ++ " 0"

def jsonStr (s : String) : String :=
  "\"" ++ (s.replace "\\" "\\\\" |>.replace "\"" "\\\"" |>.replace "\n" "\\n") ++ "\""

def report (status : String) (reason : Option String) (expected actual vars : Nat) : String :=
  let r := match reason with
    | some r => s!",\"reason\":{jsonStr r}"
    | none => ""
  s!"\{\"status\":\"{status}\"{r},\"expected_clauses\":{expected},\"clauses\":{actual},\"variables\":{vars}}"

def main (args : List String) : IO UInt32 := do
  let [circPath, cnfPath] := args
    | IO.eprintln "使い方: uso800-cnf-check <circuit.txt> <f.cnf>"
      return 2
  -- ファイルが開けないときも、ほかの読めない入力と同じく JSON の 1 行と終了コード 2
  let circText ← match (← (IO.FS.readFile circPath).toBaseIO) with
    | .ok t => pure t
    | .error e =>
      IO.println (report "error" (some s!"回路の書き出しのファイルを開けません: {e}") 0 0 0)
      return 2
  let cnfText ← match (← (IO.FS.readFile cnfPath).toBaseIO) with
    | .ok t => pure t
    | .error e =>
      IO.println (report "error" (some s!"CNF のファイルを開けません: {e}") 0 0 0)
      return 2
  let circ ← match parseCircuit circText with
    | .ok c => pure c
    | .error e =>
      IO.println (report "error" (some s!"回路の書き出しを読めません: {e}") 0 0 0)
      return 2
  let dimacs ← match parseDimacs cnfText with
    | .ok d => pure d
    | .error e =>
      IO.println (report "error" (some s!"DIMACS を読めません: {e}") 0 0 0)
      return 2
  -- 期待する節を作り直す
  let run : GenM Unit := do
    assertTop circ.root
    drain
  let (clauses, gen) ← match (run.run { c := circ }) with
    | .ok ((), s) => pure (s.clauses, s)
    | .error e =>
      IO.println (report "mismatch" (some e) 0 dimacs.clauses.size dimacs.numVars)
      return 1
  let fail (why : String) : IO UInt32 := do
    IO.println (report "mismatch" (some why) clauses.size dimacs.clauses.size dimacs.numVars)
    return 1
  -- リテラルの割り当て: 閉包と一致・単射・1..変数の数をちょうど埋める
  let assigned := circ.lits.toList.map (·.1)
  if assigned.length != gen.need.size || assigned.any (!gen.need.contains ·) then
    return ← fail s!"v の行の節点の集まり（{assigned.length} 個）が、回路から作り直した閉包（{gen.need.size} 個）と一致しません"
  let vars := circ.lits.toList.map (fun (_, l) => l.natAbs)
  let varSet : Std.HashSet Nat := Std.HashSet.ofList vars
  if varSet.size != vars.length then
    return ← fail "2 つの節点に同じ変数が割り当てられています"
  if vars.length != dimacs.numVars || vars.any (fun v => v == 0 || v > dimacs.numVars) then
    return ← fail s!"割り当てた変数（{vars.length} 個）が、CNF の変数（1..{dimacs.numVars}）をちょうど埋めていません"
  -- 節の集まりの比較
  let exp := normalize clauses
  let act := normalize dimacs.clauses
  if exp.size != act.size then
    return ← fail s!"節の数が違います（期待 {exp.size}、CNF {act.size}）"
  for i in [0:exp.size] do
    if exp[i]! != act[i]! then
      return ← fail s!"節の集まりが一致しません（整列した {i} 番目: 期待 [{showClause exp[i]!}]、CNF [{showClause act[i]!}]）"
  IO.println (report "matched" none exp.size act.size dimacs.numVars)
  return 0
