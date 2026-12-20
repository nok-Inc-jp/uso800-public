import Uso800.Rel

/-!
# Uso800.RelLemmas

`Uso800.Rel.closure`（推移閉包）・`Uso800.Rel.rclosure`（反射推移閉包）と、Lean 標準の
`Relation.TransGen`・`Relation.ReflTransGen` の同値の補題（docs/spec/lean4.md 14 章）。

`sorry`・`axiom`・`native_decide` は使わない。

前提の形:

* `hr : ∀ x y, r x y = true → y ∈ u` — 関係が宇宙の中の原子だけを結ぶ（辺の行き先が宇宙の中）。
  書き出した仕様では、宇宙が全原子を含むなら（`∀ x, x ∈ u`）自動的に成り立つ。
  外すと成り立たない（`Tests/RelLemmas.lean` に反例がある）。
* 宇宙 `u` に重複があってもよい（`Nodup` は要らない）。
-/

namespace Uso800
namespace Rel

variable {α : Type} [DecidableEq α]

set_option linter.unusedSectionVars false
set_option linter.unusedVariables false

/-- `reach` の 1 歩。 -/
def reachStep (u : List α) (r : α → α → Bool) (s : List α) : List α :=
  u.filter fun c => s.contains c || s.any fun b => r b c

/-- `g` を `n` 回適用する。 -/
def iter {σ : Type} (g : σ → σ) : Nat → σ → σ
  | 0, s => s
  | n + 1, s => g (iter g n s)

theorem foldl_range_eq_iter {σ : Type} (g : σ → σ) (n : Nat) (s : σ) :
    (List.range n).foldl (fun s _ => g s) s = iter g n s := by
  induction n with
  | zero => rfl
  | succ n ih => rw [List.range_succ, List.foldl_append, ih]; rfl

theorem reach_eq (u : List α) (r : α → α → Bool) (a : α) :
    reach u r a = iter (reachStep u r) u.length (u.filter fun c => r a c) :=
  foldl_range_eq_iter (reachStep u r) u.length _


theorem mem_reachStep {u : List α} {r : α → α → Bool} {s : List α} {c : α} :
    c ∈ reachStep u r s ↔ c ∈ u ∧ (c ∈ s ∨ ∃ b ∈ s, r b c = true) := by
  simp [reachStep, List.mem_filter]

theorem mem_reach_init {u : List α} {r : α → α → Bool} {a c : α} :
    c ∈ u.filter (fun c => r a c) ↔ c ∈ u ∧ r a c = true := by
  simp [List.mem_filter]

/-- 初期値が宇宙の中なら、何回繰り返しても宇宙の中。 -/
theorem iter_subset_univ (u : List α) (r : α → α → Bool) (s0 : List α)
    (h0 : ∀ c ∈ s0, c ∈ u) : ∀ k, ∀ c ∈ iter (reachStep u r) k s0, c ∈ u
  | 0, c, hc => h0 c hc
  | k + 1, c, hc => (mem_reachStep.1 hc).1

/-- 繰り返しは単調（宇宙の中にある初期値は残る）。 -/
theorem iter_mono (u : List α) (r : α → α → Bool) (s0 : List α)
    (h0 : ∀ c ∈ s0, c ∈ u) : ∀ k, ∀ c ∈ s0, c ∈ iter (reachStep u r) k s0
  | 0, c, hc => hc
  | k + 1, c, hc =>
    mem_reachStep.2 ⟨h0 c hc, Or.inl (iter_mono u r s0 h0 k c hc)⟩

/-- 健全性: `reach` に入る原子は `TransGen` で届く。 -/
theorem iter_sound (u : List α) (r : α → α → Bool) (a : α) (s0 : List α)
    (h0 : ∀ c ∈ s0, Relation.TransGen (fun x y => r x y = true) a c) :
    ∀ k, ∀ c ∈ iter (reachStep u r) k s0, Relation.TransGen (fun x y => r x y = true) a c
  | 0, c, hc => h0 c hc
  | k + 1, c, hc => by
    rcases (mem_reachStep.1 hc).2 with h | ⟨b, hb, hbc⟩
    · exact iter_sound u r a s0 h0 k c h
    · exact .tail (iter_sound u r a s0 h0 k b hb) hbc

theorem countP_lt_countP (u : List α) (p q : α → Bool) (hpq : ∀ x, p x = true → q x = true)
    (d : α) (hd : d ∈ u) (hq : q d = true) (hp : p d = false) :
    u.countP p < u.countP q := by
  induction u with
  | nil => simp at hd
  | cons x xs ih =>
    have hle : xs.countP p ≤ xs.countP q := List.countP_mono_left (fun x _ h => hpq x h)
    rcases List.mem_cons.1 hd with rfl | hd'
    · simp only [List.countP_cons, hp, hq]
      simp
      omega
    · have := ih hd'
      simp only [List.countP_cons]
      have : (if p x = true then 1 else 0) ≤ (if q x = true then 1 else 0) := by
        by_cases h : p x = true
        · simp [h, hpq x h]
        · simp [h]
      omega

/-- 閉じている: 集合から `r` で 1 歩進んだ先も集合の中。 -/
def Closed (r : α → α → Bool) (s : List α) : Prop :=
  ∀ c ∈ s, ∀ d, r c d = true → d ∈ s

theorem not_closed {r : α → α → Bool} {s : List α} (h : ¬ Closed r s) :
    ∃ c ∈ s, ∃ d, r c d = true ∧ d ∉ s := by
  apply Classical.byContradiction
  intro hne
  apply h
  intro c hc d hcd
  apply Classical.byContradiction
  intro hd
  exact hne ⟨c, hc, d, hcd, hd⟩

/-- 集合の大きさ（宇宙の中で数える）。 -/
def size (u : List α) (s : List α) : Nat := u.countP fun x => s.contains x

theorem size_le (u s : List α) : size u s ≤ u.length := List.countP_le_length

/-- 閉じていないなら、1 歩進むごとに大きさが 1 以上増える。そうでなければ閉じている。 -/
theorem iter_closed_or_size (u : List α) (r : α → α → Bool) (hr : ∀ x y, r x y = true → y ∈ u)
    (s0 : List α) (h0 : ∀ c ∈ s0, c ∈ u) :
    ∀ k, Closed r (iter (reachStep u r) k s0) ∨ k + 1 ≤ size u (iter (reachStep u r) k s0)
  | 0 => by
    by_cases hc : Closed r s0
    · exact Or.inl hc
    · right
      have hc := not_closed hc
      obtain ⟨c, hcs, _⟩ := hc
      show 1 ≤ size u s0
      unfold size
      apply Nat.succ_le_of_lt
      rw [List.countP_pos_iff]
      exact ⟨c, h0 c hcs, by simpa using hcs⟩
  | k + 1 => by
    have sub := iter_subset_univ u r s0 h0 k
    rcases iter_closed_or_size u r hr s0 h0 k with hc | hs
    · left
      intro c hc' d hcd
      have hck : c ∈ iter (reachStep u r) k s0 := by
        rcases (mem_reachStep.1 hc').2 with h | ⟨b, hb, hbc⟩
        · exact h
        · exact hc b hb c hbc
      exact mem_reachStep.2 ⟨hr c d hcd, Or.inl (hc c hck d hcd)⟩
    · by_cases hc : Closed r (iter (reachStep u r) k s0)
      · left
        intro c hc' d hcd
        have hck : c ∈ iter (reachStep u r) k s0 := by
          rcases (mem_reachStep.1 hc').2 with h | ⟨b, hb, hbc⟩
          · exact h
          · exact hc b hb c hbc
        exact mem_reachStep.2 ⟨hr c d hcd, Or.inl (hc c hck d hcd)⟩
      · right
        have hc := not_closed hc
        obtain ⟨c, hcs, d, hcd, hd⟩ := hc
        have hlt : size u (iter (reachStep u r) k s0) < size u (iter (reachStep u r) (k + 1) s0) := by
          unfold size
          apply countP_lt_countP u _ _ _ d (hr c d hcd)
          · exact mem_reachStep.2 ⟨hr c d hcd, Or.inr ⟨c, hcs, hcd⟩⟩ |> fun h => by simpa [iter] using h
          · simpa using hd
          · intro x hx
            have : x ∈ iter (reachStep u r) k s0 := by simpa using hx
            simpa [iter] using mem_reachStep.2 ⟨sub x this, Or.inl this⟩
        omega

/-- **推移閉包の同値**: 関係が宇宙の中の原子だけを結ぶなら、`closure` は `Relation.TransGen` と一致する。 -/
theorem closure_iff_transGen (u : List α) (r : α → α → Bool) (hr : ∀ x y, r x y = true → y ∈ u)
    (a b : α) :
    closure u r a b = true ↔ Relation.TransGen (fun x y => r x y = true) a b := by
  unfold closure
  rw [reach_eq]
  have h0 : ∀ c ∈ u.filter (fun c => r a c), c ∈ u := fun c hc => (mem_reach_init.1 hc).1
  constructor
  · intro h
    refine iter_sound u r a _ (fun c hc => ?_) _ b (by simpa using h)
    exact .single (mem_reach_init.1 hc).2
  · intro h
    have hcl : Closed r (iter (reachStep u r) u.length (u.filter fun c => r a c)) := by
      rcases iter_closed_or_size u r hr _ h0 u.length with hc | hs
      · exact hc
      · have := size_le u (iter (reachStep u r) u.length (u.filter fun c => r a c))
        omega
    have key : b ∈ iter (reachStep u r) u.length (u.filter fun c => r a c) := by
      induction h with
      | single hab => exact iter_mono u r _ h0 _ _ (mem_reach_init.2 ⟨hr _ _ hab, hab⟩)
      | tail _ hbc ih => exact hcl _ ih _ hbc
    simpa using key

/-- 宇宙がすべての原子を含むとき（書き出した仕様で使う形）。 -/
theorem closure_iff_transGen_of_univ (u : List α) (r : α → α → Bool) (hu : ∀ x, x ∈ u)
    (a b : α) :
    closure u r a b = true ↔ Relation.TransGen (fun x y => r x y = true) a b :=
  closure_iff_transGen u r (fun _ y _ => hu y) a b

/-- 反射推移閉包の関係（`a = b` か `TransGen`）。Lean の core に `ReflTransGen` はない（Mathlib のもの）ので、
同じ意味をこの形で書く。 -/
def ReflTransGen (r : α → α → Prop) (a b : α) : Prop :=
  a = b ∨ Relation.TransGen r a b

/-- **反射推移閉包の同値**。 -/
theorem rclosure_iff_reflTransGen (u : List α) (r : α → α → Bool)
    (hr : ∀ x y, r x y = true → y ∈ u) (a b : α) :
    rclosure u r a b = true ↔ ReflTransGen (fun x y => r x y = true) a b := by
  unfold rclosure ReflTransGen
  rw [Bool.or_eq_true, closure_iff_transGen u r hr, decide_eq_true_iff]

theorem rclosure_iff_reflTransGen_of_univ (u : List α) (r : α → α → Bool) (hu : ∀ x, x ∈ u)
    (a b : α) :
    rclosure u r a b = true ↔ ReflTransGen (fun x y => r x y = true) a b :=
  rclosure_iff_reflTransGen u r (fun _ y _ => hu y) a b

/-! ### 証明で使いやすい補題 -/

/-- 閉包に入る原子は宇宙の中。 -/
theorem mem_of_closure (u : List α) (r : α → α → Bool) {a b : α}
    (h : closure u r a b = true) : b ∈ u := by
  unfold closure at h
  rw [reach_eq] at h
  have h0 : ∀ c ∈ u.filter (fun c => r a c), c ∈ u := fun c hc => (mem_reach_init.1 hc).1
  exact iter_subset_univ u r _ h0 _ b (by simpa using h)

/-- 1 歩は閉包に入る（行き先が宇宙の中なら）。 -/
theorem closure_of_step (u : List α) (r : α → α → Bool) {a b : α} (hb : b ∈ u)
    (h : r a b = true) : closure u r a b = true := by
  unfold closure
  rw [reach_eq]
  have h0 : ∀ c ∈ u.filter (fun c => r a c), c ∈ u := fun c hc => (mem_reach_init.1 hc).1
  simpa using iter_mono u r _ h0 _ b (mem_reach_init.2 ⟨hb, h⟩)

/-- 推移性（行き先が宇宙の中の関係で）。 -/
theorem closure_trans (u : List α) (r : α → α → Bool) (hr : ∀ x y, r x y = true → y ∈ u)
    {a b c : α} (h1 : closure u r a b = true) (h2 : closure u r b c = true) :
    closure u r a c = true := by
  rw [closure_iff_transGen u r hr] at *
  exact h1.trans h2

/-- 閉包から 1 歩を足す。 -/
theorem closure_tail (u : List α) (r : α → α → Bool) (hr : ∀ x y, r x y = true → y ∈ u)
    {a b c : α} (h1 : closure u r a b = true) (h2 : r b c = true) :
    closure u r a c = true :=
  closure_trans u r hr h1 (closure_of_step u r (hr _ _ h2) h2)

/-- 閉包に入るなら反射推移閉包にも入る。 -/
theorem rclosure_of_closure (u : List α) (r : α → α → Bool) {a b : α}
    (h : closure u r a b = true) : rclosure u r a b = true := by
  unfold rclosure; simp [h]

theorem rclosure_refl (u : List α) (r : α → α → Bool) (a : α) : rclosure u r a a = true := by
  unfold rclosure; simp

/-- 宇宙の外の原子へは届かない。 -/
theorem not_closure_of_not_mem (u : List α) (r : α → α → Bool) {a b : α}
    (hb : b ∉ u) : closure u r a b = false := by
  cases h : closure u r a b
  · rfl
  · exact absurd (mem_of_closure u r h) hb

end Rel
end Uso800
