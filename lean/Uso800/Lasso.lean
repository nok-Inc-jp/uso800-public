/-!
# Uso800.Lasso

時相の仕様の反例・例（ラッソ）を、Lean のカーネルで確かめるための共通の定義と補題。

意味の約束（docs/spec/lean4.md 4 章・12 章）:

* 時相の式は、仕様の構造体の値 `m` の「その時刻以降の列」（`Shift.shift m n` は `m` を `n` 時刻ずらしたもの）
  の上の述語として書く。`Always m R` は `∀ j, R (shift m j)`（無限のトレースの意味）。
* ラッソ（`l` 時刻目以降は周期 `p` で同じ値を繰り返す列）では、`∀ j` は `j < l + p` の範囲に縮められる。
  この縮約の補題（`Lasso.forall_iff` など）は、このファイルで `sorry` なしで証明してある。
  `Decidable` のインスタンスはこの補題で作るので、`decide` が確かめるのは **無限のトレースでの主張そのもの**
  で、有限の別の意味を使っていない（信頼の根は Lean のカーネルと、このファイルの補題だけ）。
* ずらした値 `shift m n` も同じラッソになる（`Lasso` のインスタンス）ので、入れ子の時相演算子も
  インスタンスの探索だけで縮約される。
-/

namespace Uso800

/-- 時刻をずらせる値（時相の仕様の構造体）。`shift m n` は `m` の `n` 時刻目以降の列。 -/
class Shift (X : Type) where
  shift : X → Nat → X
  shift_zero : ∀ m, shift m 0 = m
  shift_shift : ∀ m a b, shift (shift m a) b = shift m (a + b)

/-- `m` は `l` 時刻目以降、周期 `p` で同じ値を繰り返す（ラッソ）。 -/
class Lasso {X : Type} [Shift X] (m : X) (l : outParam Nat) (p : outParam Nat) : Prop where
  pos : 0 < p
  per : ∀ t, l ≤ t → Shift.shift m (t + p) = Shift.shift m t

/-- ずらした値も同じラッソ。 -/
instance Lasso.shift {X : Type} [Shift X] (m : X) (n : Nat) {l p : Nat} [h : Lasso m l p] :
    Lasso (Shift.shift m n) l p where
  pos := h.pos
  per t ht := by
    rw [Shift.shift_shift, Shift.shift_shift, ← Nat.add_assoc]
    exact h.per (n + t) (by omega)

/-- 時相演算子 `always`: 以降のすべての時刻で成り立つ。 -/
def Always {X : Type} [Shift X] (m : X) (R : X → Prop) : Prop :=
  ∀ j : Nat, R (Shift.shift m j)

/-- `eventually`: 以降のどこかの時刻で成り立つ。 -/
def Eventually {X : Type} [Shift X] (m : X) (R : X → Prop) : Prop :=
  ∃ j : Nat, R (Shift.shift m j)

/-- `a until b`: `b` が成り立つ時刻 `k` があり、それより前では `a` が成り立つ。 -/
def Until {X : Type} [Shift X] (m : X) (A B : X → Prop) : Prop :=
  ∃ k : Nat, B (Shift.shift m k) ∧ ∀ j : Nat, j < k → A (Shift.shift m j)

/-- `a releases b`（`not (not a until not b)`）: すべての時刻 `k` で `b` が成り立つか、それより前に `a` が成り立つ。
`b` は `a` が成り立つ時刻まで（その時刻を含む）成り立ち続ける。 -/
def Releases {X : Type} [Shift X] (m : X) (A B : X → Prop) : Prop :=
  ∀ k : Nat, B (Shift.shift m k) ∨ ∃ j : Nat, j < k ∧ A (Shift.shift m j)

/-- `¬ (a until b)` の「偽の側」（整数の仕様で、桁あふれを真でも偽でもなくするための形）。
`NB`・`NA` は `b`・`a` の偽の側。 -/
def NotUntil {X : Type} [Shift X] (m : X) (NA NB : X → Prop) : Prop :=
  (∀ j : Nat, NB (Shift.shift m j)) ∨
    ∃ k : Nat, (∀ j : Nat, j ≤ k → NB (Shift.shift m j)) ∧ NA (Shift.shift m k)

namespace Lasso

variable {X : Type} [Shift X] {m : X} {l p : Nat} [h : Lasso m l p]

/-- 周期を 1 つ戻しても、ずらした値は同じ。 -/
theorem shift_sub {k : Nat} (hk : l + p ≤ k) :
    Shift.shift m (k - p) = Shift.shift m k := by
  have := h.per (k - p) (by omega)
  rw [Nat.sub_add_cancel (by omega)] at this
  exact this.symm

/-- `∀ j` は `j < l + p` に縮められる。 -/
theorem forall_iff (R : X → Prop) :
    (∀ j : Nat, R (Shift.shift m j)) ↔ ∀ j : Nat, j < l + p → R (Shift.shift m j) := by
  refine ⟨fun H j _ => H j, fun H j => ?_⟩
  induction j using Nat.strongRecOn with
  | _ j ih =>
    by_cases hj : j < l + p
    · exact H j hj
    · have e : Shift.shift m j = Shift.shift m (j - p) := (shift_sub (by omega)).symm
      rw [e]
      exact ih (j - p) (by have := h.pos; omega)

/-- 存在の縮約: `k ≥ l + p` の証拠は、周期を 1 つ戻した `k - p` でも成り立つなら、`k < l + p` に縮められる。 -/
theorem exists_reduce (hp : 0 < p) (Q : Nat → Prop) (hQ : ∀ k, l + p ≤ k → Q k → Q (k - p)) :
    (∃ k : Nat, Q k) ↔ ∃ k : Nat, k < l + p ∧ Q k := by
  refine ⟨fun ⟨k, hk⟩ => ?_, fun ⟨k, _, hk⟩ => ⟨k, hk⟩⟩
  induction k using Nat.strongRecOn with
  | _ k ih =>
    by_cases hlt : k < l + p
    · exact ⟨k, hlt, hk⟩
    · exact ih (k - p) (by omega) (hQ k (by omega) hk)

theorem exists_iff (R : X → Prop) :
    (∃ j : Nat, R (Shift.shift m j)) ↔ ∃ j : Nat, j < l + p ∧ R (Shift.shift m j) :=
  exists_reduce h.pos _ fun k hk H => by rwa [shift_sub hk]

theorem until_iff (A B : X → Prop) :
    (∃ k : Nat, B (Shift.shift m k) ∧ ∀ j : Nat, j < k → A (Shift.shift m j)) ↔
      ∃ k : Nat, k < l + p ∧ B (Shift.shift m k) ∧ ∀ j : Nat, j < k → A (Shift.shift m j) :=
  (exists_reduce h.pos (fun k => B (Shift.shift m k) ∧ ∀ j : Nat, j < k → A (Shift.shift m j))
    fun k hk ⟨hb, ha⟩ =>
      ⟨by rwa [shift_sub hk], fun j hj => ha j (by omega)⟩).trans
    ⟨fun ⟨k, hk, H⟩ => ⟨k, hk, H⟩, fun ⟨k, hk, H⟩ => ⟨k, hk, H⟩⟩

theorem notUntil_iff (NA NB : X → Prop) :
    (∃ k : Nat, (∀ j : Nat, j ≤ k → NB (Shift.shift m j)) ∧ NA (Shift.shift m k)) ↔
      ∃ k : Nat, k < l + p ∧ (∀ j : Nat, j ≤ k → NB (Shift.shift m j)) ∧ NA (Shift.shift m k) :=
  (exists_reduce h.pos (fun k => (∀ j : Nat, j ≤ k → NB (Shift.shift m j)) ∧ NA (Shift.shift m k))
    fun k hk ⟨hb, ha⟩ =>
      ⟨fun j hj => hb j (by omega), by rwa [shift_sub hk]⟩).trans
    ⟨fun ⟨k, hk, H⟩ => ⟨k, hk, H⟩, fun ⟨k, hk, H⟩ => ⟨k, hk, H⟩⟩

end Lasso

/-- `releases` は `until` の否定の双対。 -/
theorem Releases.iff_not_until {X : Type} [Shift X] (m : X) (A B : X → Prop)
    [∀ j, Decidable (A (Shift.shift m j))] [∀ j, Decidable (B (Shift.shift m j))] :
    Releases m A B ↔ ¬ Until m (fun x => ¬ A x) (fun x => ¬ B x) := by
  unfold Releases Until
  constructor
  · rintro H ⟨k, hb, ha⟩
    rcases H k with h | ⟨j, hj, h⟩
    · exact hb h
    · exact ha j hj h
  · intro H k
    by_cases hb : B (Shift.shift m k)
    · exact Or.inl hb
    · right
      have : Decidable (∃ j : Nat, j < k ∧ A (Shift.shift m j)) := inferInstance
      exact Decidable.byContradiction fun hc => H ⟨k, hb, fun j hj ha => hc ⟨j, hj, ha⟩⟩

instance Always.decidable {X : Type} [Shift X] (m : X) {l p : Nat} [Lasso m l p] (R : X → Prop)
    [∀ j, Decidable (R (Shift.shift m j))] : Decidable (Always m R) :=
  decidable_of_iff _ (Lasso.forall_iff R).symm

instance Eventually.decidable {X : Type} [Shift X] (m : X) {l p : Nat} [Lasso m l p] (R : X → Prop)
    [∀ j, Decidable (R (Shift.shift m j))] : Decidable (Eventually m R) :=
  decidable_of_iff _ (Lasso.exists_iff R).symm

instance Until.decidable {X : Type} [Shift X] (m : X) {l p : Nat} [Lasso m l p] (A B : X → Prop)
    [∀ j, Decidable (A (Shift.shift m j))] [∀ j, Decidable (B (Shift.shift m j))] :
    Decidable (Until m A B) :=
  decidable_of_iff _ (Lasso.until_iff A B).symm

instance Releases.decidable {X : Type} [Shift X] (m : X) {l p : Nat} [Lasso m l p] (A B : X → Prop)
    [∀ j, Decidable (A (Shift.shift m j))] [∀ j, Decidable (B (Shift.shift m j))] :
    Decidable (Releases m A B) :=
  decidable_of_iff _ (Releases.iff_not_until m A B).symm

instance NotUntil.decidable {X : Type} [Shift X] (m : X) {l p : Nat} [Lasso m l p] (NA NB : X → Prop)
    [∀ j, Decidable (NA (Shift.shift m j))] [∀ j, Decidable (NB (Shift.shift m j))] :
    Decidable (NotUntil m NA NB) :=
  have : Decidable (∀ j : Nat, NB (Shift.shift m j)) :=
    decidable_of_iff _ (Lasso.forall_iff NB).symm
  have : Decidable (∃ k : Nat, (∀ j : Nat, j ≤ k → NB (Shift.shift m j)) ∧ NA (Shift.shift m k)) :=
    decidable_of_iff _ (Lasso.notUntil_iff NA NB).symm
  inferInstanceAs (Decidable (_ ∨ _))

/-- ラッソの時刻 `t` が指す状態の番号。状態は `0 .. k-1`、最後の状態の次は `l`（戻る位置）。 -/
def Lasso.fold (k l t : Nat) : Nat :=
  if t < k then t else l + (t - l) % (k - l)

/-- `k = l + p` のとき、`fold` は `l` 時刻目以降、周期 `p` で繰り返す。 -/
theorem Lasso.fold_period {k l p : Nat} (hk : k = l + p) {t : Nat} (ht : l ≤ t) :
    Lasso.fold k l (t + p) = Lasso.fold k l t := by
  subst hk
  have h1 : l + p - l = p := by omega
  have h2 : t + p - l = (t - l) + p := by omega
  unfold Lasso.fold
  rw [h1]
  by_cases hp : p = 0
  · subst hp; simp
  · by_cases hlt : t < l + p
    · have a1 : ¬ (t + p < l + p) := by omega
      simp only [a1, hlt, ↓reduceIte]
      rw [h2, Nat.add_mod_right, Nat.mod_eq_of_lt (by omega)]
      omega
    · have a1 : ¬ (t + p < l + p) := by omega
      simp only [a1, hlt, ↓reduceIte]
      rw [h2, Nat.add_mod_right]

end Uso800
