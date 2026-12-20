import Examples.Perm
import Uso800.RelLemmas

/-!
# Tests.PermAcyclic

`Uso800.Rel.closure_iff_transGen_of_univ` の使い方の例。`examples/perm.uso` の
`invariant NoRoleCycle`（`no r: Role | r in r >> ^parent`）から、Lean 標準の `Relation.TransGen` で
「ロールの継承は循環しない」を `sorry` なしで示す。
-/

open Uso800

namespace PermInst

/-- ロールの継承（`parent` の推移閉包）は、どのロールからも自分に戻らない。 -/
theorem role_inherit_acyclic {α : Type} [DecidableEq α] (m : PermInst α)
    (hu : ∀ a, a ∈ m.univ) (h : m.NoRoleCycle) :
    ∀ r, m.Role r = true → ¬ Relation.TransGen (fun x y => m.parent x y = true) r r := by
  intro r hr hcyc
  apply h
  exact ⟨r, hu r, hr, (Rel.closure_iff_transGen_of_univ m.univ m.parent hu r r).2 hcyc⟩

/-- 逆向き: 循環があれば `NoRoleCycle` は成り立たない。 -/
theorem not_noRoleCycle_of_transGen {α : Type} [DecidableEq α] (m : PermInst α)
    (hu : ∀ a, a ∈ m.univ) (r : α) (hr : m.Role r = true)
    (hcyc : Relation.TransGen (fun x y => m.parent x y = true) r r) : ¬ m.NoRoleCycle :=
  fun h => role_inherit_acyclic m hu h r hr hcyc

/-- 親の親も受け継ぐ（2 歩）。推移性の補題の使用例。 -/
theorem grandparent_in_closure {α : Type} [DecidableEq α] (m : PermInst α)
    (hu : ∀ a, a ∈ m.univ) {a b c : α} (h1 : m.parent a b = true) (h2 : m.parent b c = true) :
    Rel.closure m.univ m.parent a c = true :=
  Rel.closure_tail m.univ m.parent (fun _ y _ => hu y)
    (Rel.closure_of_step m.univ m.parent (hu b) h1) h2

end PermInst
