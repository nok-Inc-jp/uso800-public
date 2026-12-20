import Uso800.RelLemmas

/-!
# Tests.RelLemmas

`Uso800.RelLemmas` の確認。`lake build` が通ること自体がテスト（`#guard_msgs` が公理の一覧と
`decide` の結果を確かめる）。
-/

open Uso800

/-! ## 公理: `sorry`（`sorryAx`）・`native_decide`（`Lean.ofReduceBool`）を含まない（`#guard_msgs` が一覧の完全一致を見る） -/

/-- info: 'Uso800.Rel.closure_iff_transGen' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms Uso800.Rel.closure_iff_transGen

/-- info: 'Uso800.Rel.closure_iff_transGen_of_univ' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms Uso800.Rel.closure_iff_transGen_of_univ

/-- info: 'Uso800.Rel.rclosure_iff_reflTransGen' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms Uso800.Rel.rclosure_iff_reflTransGen

/-- info: 'Uso800.Rel.closure_trans' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms Uso800.Rel.closure_trans

/-! ## 前提が要ること: 宇宙の外の原子がある関係では同値が崩れる -/

/-- 辺 `0 → 1` があるが、宇宙 `[0]` に `1` がない。 -/
def edgeOut : Nat → Nat → Bool := fun a b => a == 0 && b == 1

-- `TransGen` では届く（`.single`）のに、`closure` は届かない。前提 `∀ x y, r x y → y ∈ u` が要る。
example : Rel.closure [0] edgeOut 0 1 = false := by decide
example : Relation.TransGen (fun x y => edgeOut x y = true) 0 1 := .single (by decide)
example : ¬ (∀ x y, edgeOut x y = true → y ∈ [0]) :=
  fun h => by have := h 0 1 (by decide); simp at this
example : ¬ (Rel.closure [0] edgeOut 0 1 = true ↔
    Relation.TransGen (fun x y => edgeOut x y = true) 0 1) := by
  intro h
  have : Rel.closure [0] edgeOut 0 1 = true := h.2 (.single (by decide))
  revert this; decide

-- 宇宙を広げると（前提が成り立つと）一致する。
example : Rel.closure [0, 1] edgeOut 0 1 = true := by decide

/-! ## 具体例: `decide` の結果と補題が食い違わない -/

def chain : Nat → Nat → Bool := fun a b => b == a + 1 && b < 4

example : Rel.closure [0, 1, 2, 3] chain 0 3 = true := by decide
example : Rel.closure [0, 1, 2, 3] chain 3 0 = false := by decide
example : Rel.rclosure [0, 1, 2, 3] chain 2 2 = true := by decide
example : Rel.closure [0, 1, 2, 3] chain 2 2 = false := by decide

-- 宇宙が全原子を含まない関数でも、行き先が宇宙の中なら補題が使える。
example : Relation.TransGen (fun x y => chain x y = true) 0 3 := by
  refine (Rel.closure_iff_transGen [0, 1, 2, 3] chain ?_ 0 3).1 (by decide)
  intro x y h
  simp only [chain, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at h
  simp; omega

-- 宇宙の外へは届かない。
example : Rel.closure [0, 1, 2, 3] chain 0 7 = false := Rel.not_closure_of_not_mem _ _ (by decide)
