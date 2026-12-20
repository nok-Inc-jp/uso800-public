import Uso800.Lasso

/-!
# Uso800.Past

過去の演算子（`before`・`once`・`historically`・`since`・`triggered`）を使う時相の仕様の反例・例（ラッソ）を、
Lean のカーネルで確かめるための共通の定義と補題（docs/spec/lean4.md 17 章）。

意味の約束:

* 仕様の値 `x : X` は「トレースの先頭から数えた位置 `pos x`」を持つ。`shift x n` は位置を `n` 進め、
  `back x d` は位置を `d` 戻す。**過去の演算子は `back` で前の状態を読む**（無限のトレースの意味。
  先頭より前はない: `before` は先頭で偽、`once`・`historically` は先頭を含む `0 .. pos x` の範囲）。
* 「いまの状態だけで決まる式」（時相の演算子を含まない式）は `AtNow x (fun w => …)` と書く。`w` は
  `x` の位置を 0 に取り直した値 `win x`（位置より前は見えない）。これで、式の値が「`x` の位置から先の
  `var` の値」だけで決まることが、型として見える。
* ラッソ（`l` 時刻目以降は周期 `p` で同じ値を繰り返す列）では、位置 `j` の式の値も `j ≥ T` で周期 `p` になる
  （`PerM`）。`T` は式の入れ子の深さで決まる: 状態の式は `l`、未来の演算子は変えず、**過去の演算子は 1 つ
  入れ子になるごとに `p`（`before` は 1）増える**。この補題は、このファイルで `sorry` なしで証明してある。
  `PerM` のインスタンスは式の構造から型クラスの探索で組まれる。
* `Always`・`Eventually` などの `Decidable` は、`∀ j` を `j < T + p` の範囲に縮める補題から作る。
  `decide` が確かめるのは**無限のトレースでの主張そのもの**で、有限の別の意味を使っていない
  （信頼の根は Lean のカーネルと、このファイルの補題だけ）。
-/

set_option linter.unusedSectionVars false
set_option linter.unusedVariables false

namespace Uso800

/-- 位置を持つ値（過去の演算子を使う仕様の構造体）。`pos` はトレースの先頭から数えた位置、`back x d` は位置を
`d` 戻した値、`win x` は位置を 0 に取り直した値（`x` の位置から先の `var` の値だけを持つ）。 -/
class Hist (X : Type) [Shift X] where
  pos : X → Nat
  back : X → Nat → X
  win : X → X
  pos_shift : ∀ m n, pos (Shift.shift m n) = pos m + n
  back_shift : ∀ m j d, pos m = 0 → back (Shift.shift m j) d = Shift.shift m (j - d)

section Defs

variable {X : Type} [Shift X] [Hist X]

/-- いまの状態だけで決まる式 `φ`（時相の演算子を含まない）。`φ` には、位置を 0 に取り直した値を渡す。 -/
def AtNow (x : X) (φ : X → Prop) : Prop := φ (Hist.win x)

/-- `once a`: いまを含め、これまでのどこかで成り立った。 -/
def Once (y : X) (R : X → Prop) : Prop := ∃ d : Nat, d ≤ Hist.pos y ∧ R (Hist.back y d)

/-- `historically a`: いまを含め、これまでずっと成り立った。 -/
def Historically (y : X) (R : X → Prop) : Prop := ∀ d : Nat, d ≤ Hist.pos y → R (Hist.back y d)

/-- `before a`: 前の状態で成り立った（最初の状態では偽）。 -/
def Before (y : X) (R : X → Prop) : Prop := 0 < Hist.pos y ∧ R (Hist.back y 1)

/-- `before` の「偽の側」: 最初の状態か、前の状態で偽の側。 -/
def NotBefore (y : X) (NR : X → Prop) : Prop := Hist.pos y = 0 ∨ NR (Hist.back y 1)

/-- `a since b`: `d` 時刻前（いまを含む）に `b` が成り立ち、そのあと（`d` 時刻前の次からいままで）`a` が成り立ち続けた。 -/
def Since (y : X) (A B : X → Prop) : Prop :=
  ∃ d : Nat, d ≤ Hist.pos y ∧ B (Hist.back y d) ∧ ∀ e : Nat, e < d → A (Hist.back y e)

/-- `a triggered b`（`not (not a since not b)`）: これまでのどの時刻でも、`b` が成り立つか、そのあとに `a` が成り立った。 -/
def Triggered (y : X) (A B : X → Prop) : Prop :=
  ∀ d : Nat, d ≤ Hist.pos y → B (Hist.back y d) ∨ ∃ e : Nat, e < d ∧ A (Hist.back y e)

instance AtNow.decidable (x : X) (φ : X → Prop) [Decidable (φ (Hist.win x))] :
    Decidable (AtNow x φ) :=
  inferInstanceAs (Decidable (φ (Hist.win x)))

instance Once.decidable (y : X) (R : X → Prop) [∀ d, Decidable (R (Hist.back y d))] :
    Decidable (Once y R) :=
  decidable_of_iff (∃ d : Nat, d < Hist.pos y + 1 ∧ R (Hist.back y d))
    ⟨fun ⟨d, hd, h⟩ => ⟨d, Nat.le_of_lt_succ hd, h⟩, fun ⟨d, hd, h⟩ => ⟨d, Nat.lt_succ_of_le hd, h⟩⟩

instance Historically.decidable (y : X) (R : X → Prop) [∀ d, Decidable (R (Hist.back y d))] :
    Decidable (Historically y R) :=
  decidable_of_iff (∀ d : Nat, d < Hist.pos y + 1 → R (Hist.back y d))
    ⟨fun H d hd => H d (Nat.lt_succ_of_le hd), fun H d hd => H d (Nat.le_of_lt_succ hd)⟩

instance Before.decidable (y : X) (R : X → Prop) [Decidable (R (Hist.back y 1))] :
    Decidable (Before y R) :=
  inferInstanceAs (Decidable (_ ∧ _))

instance NotBefore.decidable (y : X) (R : X → Prop) [Decidable (R (Hist.back y 1))] :
    Decidable (NotBefore y R) :=
  inferInstanceAs (Decidable (_ ∨ _))

instance Since.decidable (y : X) (A B : X → Prop) [∀ d, Decidable (A (Hist.back y d))]
    [∀ d, Decidable (B (Hist.back y d))] : Decidable (Since y A B) :=
  decidable_of_iff
    (∃ d : Nat, d < Hist.pos y + 1 ∧ (B (Hist.back y d) ∧ ∀ e : Nat, e < d → A (Hist.back y e)))
    ⟨fun ⟨d, hd, h⟩ => ⟨d, Nat.le_of_lt_succ hd, h⟩, fun ⟨d, hd, h⟩ => ⟨d, Nat.lt_succ_of_le hd, h⟩⟩

instance Triggered.decidable (y : X) (A B : X → Prop) [∀ d, Decidable (A (Hist.back y d))]
    [∀ d, Decidable (B (Hist.back y d))] : Decidable (Triggered y A B) :=
  decidable_of_iff
    (∀ d : Nat, d < Hist.pos y + 1 →
      (B (Hist.back y d) ∨ ∃ e : Nat, e < d ∧ A (Hist.back y e)))
    ⟨fun H d hd => H d (Nat.lt_succ_of_le hd), fun H d hd => H d (Nat.le_of_lt_succ hd)⟩

end Defs

/-! ## 位置の上の補題

`A B : Nat → Prop` は「位置 `q` の式の値」。`T` 以降で周期 `p`（`∀ q ≥ T, A (q + p) ↔ A q`）なら、
過去の演算子の値も、`T + p` 以降で周期 `p`（`before` は `T + 1` 以降）になる。 -/

namespace PastN

variable {p T : Nat} {A B : Nat → Prop}

theorem once_per (h : ∀ q, T ≤ q → (A (q + p) ↔ A q)) {n : Nat} (hn : T + p ≤ n) :
    (∃ x, x ≤ n + p ∧ A x) ↔ (∃ x, x ≤ n ∧ A x) := by
  constructor
  · rintro ⟨x, hx, ha⟩
    by_cases hxn : x ≤ n
    · exact ⟨x, hxn, ha⟩
    · refine ⟨x - p, by omega, ?_⟩
      have := h (x - p) (by omega)
      rw [Nat.sub_add_cancel (by omega)] at this
      exact this.mp ha
  · rintro ⟨x, hx, ha⟩
    exact ⟨x, by omega, ha⟩

theorem hist_per (h : ∀ q, T ≤ q → (A (q + p) ↔ A q)) {n : Nat} (hn : T + p ≤ n) :
    (∀ x, x ≤ n + p → A x) ↔ (∀ x, x ≤ n → A x) := by
  constructor
  · intro H x hx
    exact H x (by omega)
  · intro H x hx
    by_cases hxn : x ≤ n
    · exact H x hxn
    · have := h (x - p) (by omega)
      rw [Nat.sub_add_cancel (by omega)] at this
      exact this.mpr (H (x - p) (by omega))

/-- 位置 `n` の `since`（距離 `d` で書く）。 -/
def SinceN (A B : Nat → Prop) (n : Nat) : Prop :=
  ∃ d, d ≤ n ∧ B (n - d) ∧ ∀ e, e < d → A (n - e)

theorem since_per (hA : ∀ q, T ≤ q → (A (q + p) ↔ A q)) (hB : ∀ q, T ≤ q → (B (q + p) ↔ B q))
    {n : Nat} (hn : T + p ≤ n) : SinceN A B (n + p) ↔ SinceN A B n := by
  have fA : ∀ e, e < p → (A (n + p - e) ↔ A (n - e)) := by
    intro e he
    have := hA (n - e) (by omega)
    have e1 : n - e + p = n + p - e := by omega
    rw [e1] at this
    exact this
  have fB : ∀ e, e < p → (B (n + p - e) ↔ B (n - e)) := by
    intro e he
    have := hB (n - e) (by omega)
    have e1 : n - e + p = n + p - e := by omega
    rw [e1] at this
    exact this
  constructor
  · rintro ⟨d, hd, hb, ha⟩
    by_cases hdp : p ≤ d
    · refine ⟨d - p, by omega, ?_, ?_⟩
      · have e1 : n + p - d = n - (d - p) := by omega
        rw [e1] at hb
        exact hb
      · intro e he
        have := ha (e + p) (by omega)
        have e1 : n + p - (e + p) = n - e := by omega
        rw [e1] at this
        exact this
    · refine ⟨d, by omega, (fB d (by omega)).mp hb, ?_⟩
      intro e he
      exact (fA e (by omega)).mp (ha e he)
  · rintro ⟨d, hd, hb, ha⟩
    by_cases hdp : p ≤ d
    · refine ⟨d + p, by omega, ?_, ?_⟩
      · have e1 : n + p - (d + p) = n - d := by omega
        rw [e1]
        exact hb
      · intro e he
        by_cases hep : e < p
        · exact (fA e hep).mpr (ha e (by omega))
        · have := ha (e - p) (by omega)
          have e1 : n - (e - p) = n + p - e := by omega
          rw [e1] at this
          exact this
    · refine ⟨d, by omega, (fB d (by omega)).mpr hb, ?_⟩
      intro e he
      exact (fA e (by omega)).mpr (ha e he)

/-- 位置 `n` の `triggered`（距離 `d` で書く）。 -/
def TrigN (A B : Nat → Prop) (n : Nat) : Prop :=
  ∀ d, d ≤ n → B (n - d) ∨ ∃ e, e < d ∧ A (n - e)

theorem triggered_per (hA : ∀ q, T ≤ q → (A (q + p) ↔ A q)) (hB : ∀ q, T ≤ q → (B (q + p) ↔ B q))
    {n : Nat} (hn : T + p ≤ n) : TrigN A B (n + p) ↔ TrigN A B n := by
  have fA : ∀ e, e < p → (A (n + p - e) ↔ A (n - e)) := by
    intro e he
    have := hA (n - e) (by omega)
    have e1 : n - e + p = n + p - e := by omega
    rw [e1] at this
    exact this
  have fB : ∀ e, e < p → (B (n + p - e) ↔ B (n - e)) := by
    intro e he
    have := hB (n - e) (by omega)
    have e1 : n - e + p = n + p - e := by omega
    rw [e1] at this
    exact this
  unfold TrigN
  constructor
  · intro H d hd
    by_cases hdp : p ≤ d
    · rcases H (d + p) (by omega) with hb | ⟨e, he, ha⟩
      · left
        have e1 : n + p - (d + p) = n - d := by omega
        rw [e1] at hb
        exact hb
      · right
        by_cases hep : p ≤ e
        · refine ⟨e - p, by omega, ?_⟩
          have e1 : n + p - e = n - (e - p) := by omega
          rw [e1] at ha
          exact ha
        · exact ⟨e, by omega, (fA e (by omega)).mp ha⟩
    · rcases H d (by omega) with hb | ⟨e, he, ha⟩
      · exact Or.inl ((fB d (by omega)).mp hb)
      · exact Or.inr ⟨e, he, (fA e (by omega)).mp ha⟩
  · intro H d hd
    by_cases hdp : p ≤ d
    · rcases H (d - p) (by omega) with hb | ⟨e, he, ha⟩
      · left
        have e1 : n - (d - p) = n + p - d := by omega
        rw [e1] at hb
        exact hb
      · right
        refine ⟨e + p, by omega, ?_⟩
        have e1 : n - e = n + p - (e + p) := by omega
        rw [e1] at ha
        exact ha
    · rcases H d (by omega) with hb | ⟨e, he, ha⟩
      · exact Or.inl ((fB d (by omega)).mpr hb)
      · exact Or.inr ⟨e, he, (fA e (by omega)).mpr ha⟩

end PastN

/-! ## 型クラス -/

section Classes

variable {X : Type} [Shift X] [Hist X]

/-- `m` は、位置 0 から始まり、`l` 時刻目以降は周期 `p` で同じ状態を繰り返す列（ラッソ）。
`win_per`: 位置 `t`（`t ≥ l`）から先の `var` の値は、位置 `t + p` から先と同じ。 -/
class PLasso (m : X) (l : outParam Nat) (p : outParam Nat) : Prop where
  pos0 : Hist.pos m = 0
  pos : 0 < p
  win_per : ∀ t, l ≤ t → Hist.win (Shift.shift m (t + p)) = Hist.win (Shift.shift m t)

/-- `y` は、`m0` を何時刻か進めた値（`shift m0 q`）。 -/
class Based (m0 : outParam X) (y : X) : Prop where
  ex : ∃ q, y = Shift.shift m0 q

/-- `g` は、`m0` の何時刻か先の値を、`m0` の何時刻か先の値に移す（`fun x => x`・`fun x => shift x k`）。 -/
class PosFn (m0 : X) (g : X → X) : Prop where
  ex : ∃ c, ∀ j, g (Shift.shift m0 j) = Shift.shift m0 (j + c)

/-- 位置の上の式 `R`（`R (shift m0 j)` は位置 `j` での値）が、`T` 以降で周期 `p`。 -/
class PerM (m0 : X) (p : Nat) (T : outParam Nat) (R : X → Prop) : Prop where
  per : ∀ j, T ≤ j → (R (Shift.shift m0 (j + p)) ↔ R (Shift.shift m0 j))

instance Based.refl (m : X) [PLasso m l p] : Based m m :=
  ⟨⟨0, (Shift.shift_zero m).symm⟩⟩

instance Based.back (m0 y : X) (d : Nat) [Based m0 y] [PLasso m0 l p] : Based m0 (Hist.back y d) :=
  ⟨by
    obtain ⟨q, hq⟩ := Based.ex (m0 := m0) (y := y)
    exact ⟨q - d, by rw [hq, Hist.back_shift _ _ _ PLasso.pos0]⟩⟩

instance Based.shift (m0 y : X) (k : Nat) [Based m0 y] : Based m0 (Shift.shift y k) :=
  ⟨by
    obtain ⟨q, hq⟩ := Based.ex (m0 := m0) (y := y)
    exact ⟨q + k, by rw [hq, Shift.shift_shift]⟩⟩

instance PosFn.id (m0 : X) : PosFn m0 (fun x => x) :=
  ⟨⟨0, fun j => by simp⟩⟩

instance PosFn.shift (m0 : X) (g : X → X) (k : Nat) [h : PosFn m0 g] :
    PosFn m0 (fun x => Shift.shift (g x) k) :=
  ⟨by
    obtain ⟨c, hc⟩ := h.ex
    exact ⟨c + k, fun j => by
      show Shift.shift (g (Shift.shift m0 j)) k = _
      rw [hc, Shift.shift_shift, Nat.add_assoc]⟩⟩

/-- 位置 `n` の値の言い換え。 -/
theorem pos_of_shift (m0 : X) [PLasso m0 l p] (n : Nat) : Hist.pos (Shift.shift m0 n) = n := by
  rw [Hist.pos_shift, PLasso.pos0]; omega

theorem back_of_shift (m0 : X) [PLasso m0 l p] (n d : Nat) :
    Hist.back (Shift.shift m0 n) d = Shift.shift m0 (n - d) :=
  Hist.back_shift _ _ _ PLasso.pos0

/-- `R` は `m0` の位置 `j` での値が `T` 以降で周期 `p`。位置 `q + j ≥ T + p` なら、`j` を `p` 戻しても同じ。 -/
theorem PerM.fold {m0 : X} {p T : Nat} (R : X → Prop) [h : PerM m0 p T R] (q j : Nat)
    (hj : T + p ≤ q + j) (hpj : p ≤ j) :
    R (Shift.shift (Shift.shift m0 q) j) ↔ R (Shift.shift (Shift.shift m0 q) (j - p)) := by
  rw [Shift.shift_shift, Shift.shift_shift]
  have := h.per (q + j - p) (by omega)
  rw [Nat.sub_add_cancel (show p ≤ q + j by omega)] at this
  have e : q + (j - p) = q + j - p := by omega
  rw [e]
  exact this

theorem PerM.mono {m0 : X} {p T : Nat} (R : X → Prop) [h : PerM m0 p T R] {T' : Nat} (hT : T ≤ T') :
    ∀ j, T' ≤ j → (R (Shift.shift m0 (j + p)) ↔ R (Shift.shift m0 j)) :=
  fun j hj => h.per j (by omega)

theorem PerM.congr {m0 : X} {p T : Nat} {R R' : X → Prop} (e : ∀ x, R x ↔ R' x) [h : PerM m0 p T R] :
    PerM m0 p T R' :=
  ⟨fun j hj => by rw [← e, ← e]; exact h.per j hj⟩

/-! ### `PerM` のインスタンス（式の構造に沿って組む） -/

instance PerM.atNow {m0 : X} [PLasso m0 l p] {φ : X → Prop} : PerM m0 p l (fun x => AtNow x φ) :=
  ⟨fun j hj => by
    show φ (Hist.win (Shift.shift m0 (j + p))) ↔ φ (Hist.win (Shift.shift m0 j))
    rw [PLasso.win_per j hj]⟩

/-- 位置によらない式（`x` を含まない）。 -/
instance (priority := low) PerM.const {m0 : X} {p : Nat} {C : Prop} : PerM m0 p 0 (fun _ => C) :=
  ⟨fun _ _ => Iff.rfl⟩

instance (priority := high) PerM.not {m0 : X} {p T : Nat} {A : X → Prop} [h : PerM m0 p T A] :
    PerM m0 p T (fun x => ¬ A x) :=
  ⟨fun j hj => not_congr (h.per j hj)⟩

instance PerM.and {m0 : X} {p T1 T2 : Nat} {A B : X → Prop} [h1 : PerM m0 p T1 A]
    [h2 : PerM m0 p T2 B] : PerM m0 p (max T1 T2) (fun x => A x ∧ B x) :=
  ⟨fun j hj =>
    and_congr (h1.per j (by omega)) (h2.per j (by omega))⟩

instance PerM.or {m0 : X} {p T1 T2 : Nat} {A B : X → Prop} [h1 : PerM m0 p T1 A]
    [h2 : PerM m0 p T2 B] : PerM m0 p (max T1 T2) (fun x => A x ∨ B x) :=
  ⟨fun j hj =>
    or_congr (h1.per j (by omega)) (h2.per j (by omega))⟩

instance PerM.imp {m0 : X} {p T1 T2 : Nat} {A B : X → Prop} [h1 : PerM m0 p T1 A]
    [h2 : PerM m0 p T2 B] : PerM m0 p (max T1 T2) (fun x => A x → B x) :=
  ⟨fun j hj =>
    imp_congr (h1.per j (by omega)) (h2.per j (by omega))⟩

instance PerM.iff {m0 : X} {p T1 T2 : Nat} {A B : X → Prop} [h1 : PerM m0 p T1 A]
    [h2 : PerM m0 p T2 B] : PerM m0 p (max T1 T2) (fun x => (A x ↔ B x)) :=
  ⟨fun j hj =>
    iff_congr (h1.per j (by omega)) (h2.per j (by omega))⟩

instance PerM.forallMem {α : Type} {m0 : X} {p T : Nat} {L : List α} {B : α → X → Prop}
    [h : ∀ t, PerM m0 p T (B t)] : PerM m0 p T (fun x => ∀ t, t ∈ L → B t x) :=
  ⟨fun j hj => forall_congr' fun t => imp_congr Iff.rfl ((h t).per j hj)⟩

instance PerM.existsMem {α : Type} {m0 : X} {p T : Nat} {L : List α} {B : α → X → Prop}
    [h : ∀ t, PerM m0 p T (B t)] : PerM m0 p T (fun x => ∃ t, t ∈ L ∧ B t x) :=
  ⟨fun j hj => exists_congr fun t => and_congr Iff.rfl ((h t).per j hj)⟩

/-! 未来の演算子（`T` は変わらない） -/

instance PerM.always {m0 : X} {p T : Nat} {g : X → X} [PosFn m0 g] {R : X → Prop} [h : PerM m0 p T R] :
    PerM m0 p T (fun x => Always (g x) R) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Always (g (Shift.shift m0 (j + p))) R ↔ Always (g (Shift.shift m0 j)) R
    rw [hc, hc]
    unfold Always
    refine forall_congr' fun i => ?_
    rw [Shift.shift_shift, Shift.shift_shift]
    have := h.per (j + c + i) (by omega)
    rw [show j + p + c + i = j + c + i + p by omega]
    exact this⟩

instance PerM.eventually {m0 : X} {p T : Nat} {g : X → X} [PosFn m0 g] {R : X → Prop}
    [h : PerM m0 p T R] : PerM m0 p T (fun x => Eventually (g x) R) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Eventually (g (Shift.shift m0 (j + p))) R ↔ Eventually (g (Shift.shift m0 j)) R
    rw [hc, hc]
    unfold Eventually
    refine exists_congr fun i => ?_
    rw [Shift.shift_shift, Shift.shift_shift]
    have := h.per (j + c + i) (by omega)
    rw [show j + p + c + i = j + c + i + p by omega]
    exact this⟩

instance PerM.until {m0 : X} {p T1 T2 : Nat} {g : X → X} [PosFn m0 g] {A B : X → Prop}
    [h1 : PerM m0 p T1 A] [h2 : PerM m0 p T2 B] :
    PerM m0 p (max T1 T2) (fun x => Until (g x) A B) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Until (g (Shift.shift m0 (j + p))) A B ↔ Until (g (Shift.shift m0 j)) A B
    rw [hc, hc]
    unfold Until
    refine exists_congr fun k => and_congr ?_ (forall_congr' fun i => imp_congr Iff.rfl ?_)
    · rw [Shift.shift_shift, Shift.shift_shift]
      have := h2.per (j + c + k) (by omega)
      rw [show j + p + c + k = j + c + k + p by omega]
      exact this
    · rw [Shift.shift_shift, Shift.shift_shift]
      have := h1.per (j + c + i) (by omega)
      rw [show j + p + c + i = j + c + i + p by omega]
      exact this⟩

instance PerM.notUntil {m0 : X} {p T1 T2 : Nat} {g : X → X} [PosFn m0 g] {NA NB : X → Prop}
    [h1 : PerM m0 p T1 NA] [h2 : PerM m0 p T2 NB] :
    PerM m0 p (max T1 T2) (fun x => NotUntil (g x) NA NB) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show NotUntil (g (Shift.shift m0 (j + p))) NA NB ↔ NotUntil (g (Shift.shift m0 j)) NA NB
    rw [hc, hc]
    unfold NotUntil
    refine or_congr (forall_congr' fun i => ?_) (exists_congr fun k => and_congr
      (forall_congr' fun i => imp_congr Iff.rfl ?_) ?_)
    · rw [Shift.shift_shift, Shift.shift_shift]
      have := h2.per (j + c + i) (by omega)
      rw [show j + p + c + i = j + c + i + p by omega]
      exact this
    · rw [Shift.shift_shift, Shift.shift_shift]
      have := h2.per (j + c + i) (by omega)
      rw [show j + p + c + i = j + c + i + p by omega]
      exact this
    · rw [Shift.shift_shift, Shift.shift_shift]
      have := h1.per (j + c + k) (by omega)
      rw [show j + p + c + k = j + c + k + p by omega]
      exact this⟩

instance PerM.releases {m0 : X} {p T1 T2 : Nat} {g : X → X} [PosFn m0 g] {A B : X → Prop}
    [h1 : PerM m0 p T1 A] [h2 : PerM m0 p T2 B] :
    PerM m0 p (max T1 T2) (fun x => Releases (g x) A B) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Releases (g (Shift.shift m0 (j + p))) A B ↔ Releases (g (Shift.shift m0 j)) A B
    rw [hc, hc]
    unfold Releases
    refine forall_congr' fun k => or_congr ?_ (exists_congr fun i => and_congr Iff.rfl ?_)
    · rw [Shift.shift_shift, Shift.shift_shift]
      have := h2.per (j + c + k) (by omega)
      rw [show j + p + c + k = j + c + k + p by omega]
      exact this
    · rw [Shift.shift_shift, Shift.shift_shift]
      have := h1.per (j + c + i) (by omega)
      rw [show j + p + c + i = j + c + i + p by omega]
      exact this⟩

/-! 過去の演算子（`T` が増える） -/

/-- 位置 `n` での `once` の言い換え。 -/
theorem once_at (m0 : X) [PLasso m0 l p] (n : Nat) (R : X → Prop) :
    Once (Shift.shift m0 n) R ↔ ∃ x, x ≤ n ∧ R (Shift.shift m0 x) := by
  unfold Once
  rw [pos_of_shift]
  constructor
  · rintro ⟨d, hd, h⟩
    rw [back_of_shift] at h
    exact ⟨n - d, by omega, h⟩
  · rintro ⟨x, hx, h⟩
    refine ⟨n - x, by omega, ?_⟩
    rw [back_of_shift, show n - (n - x) = x by omega]
    exact h

theorem historically_at (m0 : X) [PLasso m0 l p] (n : Nat) (R : X → Prop) :
    Historically (Shift.shift m0 n) R ↔ ∀ x, x ≤ n → R (Shift.shift m0 x) := by
  unfold Historically
  rw [pos_of_shift]
  constructor
  · intro H x hx
    have := H (n - x) (by omega)
    rw [back_of_shift, show n - (n - x) = x by omega] at this
    exact this
  · intro H d hd
    rw [back_of_shift]
    exact H _ (by omega)

theorem since_at (m0 : X) [PLasso m0 l p] (n : Nat) (A B : X → Prop) :
    Since (Shift.shift m0 n) A B ↔
      PastN.SinceN (fun x => A (Shift.shift m0 x)) (fun x => B (Shift.shift m0 x)) n := by
  unfold Since PastN.SinceN
  rw [pos_of_shift]
  simp only [back_of_shift]

theorem triggered_at (m0 : X) [PLasso m0 l p] (n : Nat) (A B : X → Prop) :
    Triggered (Shift.shift m0 n) A B ↔
      PastN.TrigN (fun x => A (Shift.shift m0 x)) (fun x => B (Shift.shift m0 x)) n := by
  unfold Triggered PastN.TrigN
  rw [pos_of_shift]
  simp only [back_of_shift]

instance PerM.once {m0 : X} {p T : Nat} [PLasso m0 l p] {g : X → X} [PosFn m0 g] {R : X → Prop}
    [h : PerM m0 p T R] : PerM m0 p (T + p) (fun x => Once (g x) R) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Once (g (Shift.shift m0 (j + p))) R ↔ Once (g (Shift.shift m0 j)) R
    rw [hc, hc, show j + p + c = (j + c) + p by omega, once_at, once_at]
    exact PastN.once_per (A := fun x => R (Shift.shift m0 x)) h.per (by omega)⟩

instance PerM.historically {m0 : X} {p T : Nat} [PLasso m0 l p] {g : X → X} [PosFn m0 g]
    {R : X → Prop} [h : PerM m0 p T R] : PerM m0 p (T + p) (fun x => Historically (g x) R) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Historically (g (Shift.shift m0 (j + p))) R ↔ Historically (g (Shift.shift m0 j)) R
    rw [hc, hc, show j + p + c = (j + c) + p by omega, historically_at, historically_at]
    exact PastN.hist_per (A := fun x => R (Shift.shift m0 x)) h.per (by omega)⟩

instance PerM.since {m0 : X} {p T1 T2 : Nat} [PLasso m0 l p] {g : X → X} [PosFn m0 g]
    {A B : X → Prop} [h1 : PerM m0 p T1 A] [h2 : PerM m0 p T2 B] :
    PerM m0 p (max T1 T2 + p) (fun x => Since (g x) A B) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Since (g (Shift.shift m0 (j + p))) A B ↔ Since (g (Shift.shift m0 j)) A B
    rw [hc, hc, show j + p + c = (j + c) + p by omega, since_at, since_at]
    exact PastN.since_per (T := max T1 T2) (A := fun x => A (Shift.shift m0 x))
      (B := fun x => B (Shift.shift m0 x)) (fun q hq => h1.per q (by omega))
      (fun q hq => h2.per q (by omega)) (by omega)⟩

instance PerM.triggered {m0 : X} {p T1 T2 : Nat} [PLasso m0 l p] {g : X → X} [PosFn m0 g]
    {A B : X → Prop} [h1 : PerM m0 p T1 A] [h2 : PerM m0 p T2 B] :
    PerM m0 p (max T1 T2 + p) (fun x => Triggered (g x) A B) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Triggered (g (Shift.shift m0 (j + p))) A B ↔ Triggered (g (Shift.shift m0 j)) A B
    rw [hc, hc, show j + p + c = (j + c) + p by omega, triggered_at, triggered_at]
    exact PastN.triggered_per (T := max T1 T2) (A := fun x => A (Shift.shift m0 x))
      (B := fun x => B (Shift.shift m0 x)) (fun q hq => h1.per q (by omega))
      (fun q hq => h2.per q (by omega)) (by omega)⟩

instance PerM.before {m0 : X} {p T : Nat} [PLasso m0 l p] {g : X → X} [PosFn m0 g] {R : X → Prop}
    [h : PerM m0 p T R] : PerM m0 p (T + p) (fun x => Before (g x) R) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show Before (g (Shift.shift m0 (j + p))) R ↔ Before (g (Shift.shift m0 j)) R
    rw [hc, hc]
    unfold Before
    rw [pos_of_shift, pos_of_shift, back_of_shift, back_of_shift]
    have hp := PLasso.pos (m := m0)
    have := h.per (j + c - 1) (by omega)
    rw [show j + c - 1 + p = j + p + c - 1 by omega] at this
    rw [show j + p + c - 1 = j + p + c - 1 from rfl]
    constructor
    · rintro ⟨_, hr⟩
      exact ⟨by omega, this.mp hr⟩
    · rintro ⟨_, hr⟩
      exact ⟨by omega, this.mpr hr⟩⟩

instance PerM.notBefore {m0 : X} {p T : Nat} [PLasso m0 l p] {g : X → X} [PosFn m0 g] {R : X → Prop}
    [h : PerM m0 p T R] : PerM m0 p (T + p) (fun x => NotBefore (g x) R) :=
  ⟨fun j hj => by
    obtain ⟨c, hc⟩ := PosFn.ex (m0 := m0) (g := g)
    show NotBefore (g (Shift.shift m0 (j + p))) R ↔ NotBefore (g (Shift.shift m0 j)) R
    rw [hc, hc]
    unfold NotBefore
    rw [pos_of_shift, pos_of_shift, back_of_shift, back_of_shift]
    have hp := PLasso.pos (m := m0)
    have := h.per (j + c - 1) (by omega)
    rw [show j + c - 1 + p = j + p + c - 1 by omega] at this
    constructor
    · rintro (h0 | hr)
      · exact absurd h0 (Nat.ne_of_gt (by omega))
      · exact Or.inr (this.mp hr)
    · rintro (h0 | hr)
      · exact absurd h0 (Nat.ne_of_gt (by omega))
      · exact Or.inr (this.mpr hr)⟩

/-! ### 縮約の補題と `Decidable`

`Based m0 y`（`y` は `m0` を何時刻か進めた値）で、`R` が `T` 以降周期 `p` なら、`∀ j`・`∃ j` は `j < T + p` に縮む。 -/

theorem forall_reduce {m0 y : X} [Based m0 y] {p T : Nat} (hp : 0 < p) (R : X → Prop)
    [h : PerM m0 p T R] :
    (∀ j : Nat, R (Shift.shift y j)) ↔ ∀ j : Nat, j < T + p → R (Shift.shift y j) := by
  obtain ⟨q, rfl⟩ := Based.ex (m0 := m0) (y := y)
  refine ⟨fun H j _ => H j, fun H j => ?_⟩
  induction j using Nat.strongRecOn with
  | _ j ih =>
    by_cases hj : j < T + p
    · exact H j hj
    · rw [PerM.fold (m0 := m0) (p := p) (T := T) R q j (by omega) (by omega)]
      exact ih (j - p) (by omega)

theorem exists_reduce' {m0 y : X} [Based m0 y] {p T : Nat} (hp : 0 < p) (Q : Nat → Prop)
    (hQ : ∀ k, T + p ≤ k → Q k → Q (k - p)) :
    (∃ k : Nat, Q k) ↔ ∃ k : Nat, k < T + p ∧ Q k := by
  refine ⟨fun ⟨k, hk⟩ => ?_, fun ⟨k, _, hk⟩ => ⟨k, hk⟩⟩
  induction k using Nat.strongRecOn with
  | _ k ih =>
    by_cases hlt : k < T + p
    · exact ⟨k, hlt, hk⟩
    · exact ih (k - p) (by omega) (hQ k (by omega) hk)

theorem until_reduce {m0 y : X} [Based m0 y] {p T1 T2 : Nat} (hp : 0 < p) (A B : X → Prop)
    [h1 : PerM m0 p T1 A] [h2 : PerM m0 p T2 B] :
    Until y A B ↔ ∃ k : Nat, k < max T1 T2 + p ∧ B (Shift.shift y k) ∧
      ∀ j : Nat, j < k → A (Shift.shift y j) := by
  obtain ⟨q, rfl⟩ := Based.ex (m0 := m0) (y := y)
  have h2' : PerM m0 p (max T1 T2) B := ⟨fun j hj => h2.per j (by omega)⟩
  refine ⟨fun ⟨k, hb, ha⟩ => ?_, fun ⟨k, _, hk⟩ => ⟨k, hk⟩⟩
  revert hb ha
  induction k using Nat.strongRecOn with
  | _ k ih =>
    intro hb ha
    by_cases hlt : k < max T1 T2 + p
    · exact ⟨k, hlt, hb, ha⟩
    · have hb' : B (Shift.shift (Shift.shift m0 q) (k - p)) :=
        (PerM.fold (m0 := m0) (p := p) (T := max T1 T2) B q k (by omega) (by omega)).mp hb
      exact ih (k - p) (by omega) hb' (fun j hj => ha j (by omega))

theorem notUntil_reduce {m0 y : X} [Based m0 y] {p T1 T2 : Nat} (hp : 0 < p) (NA NB : X → Prop)
    [h1 : PerM m0 p T1 NA] [h2 : PerM m0 p T2 NB] :
    (∃ k : Nat, (∀ j : Nat, j ≤ k → NB (Shift.shift y j)) ∧ NA (Shift.shift y k)) ↔
      ∃ k : Nat, k < max T1 T2 + p ∧ (∀ j : Nat, j ≤ k → NB (Shift.shift y j)) ∧
        NA (Shift.shift y k) := by
  obtain ⟨q, rfl⟩ := Based.ex (m0 := m0) (y := y)
  have h1' : PerM m0 p (max T1 T2) NA := ⟨fun j hj => h1.per j (by omega)⟩
  refine ⟨fun ⟨k, hb, ha⟩ => ?_, fun ⟨k, _, hk⟩ => ⟨k, hk⟩⟩
  revert hb ha
  induction k using Nat.strongRecOn with
  | _ k ih =>
    intro hb ha
    by_cases hlt : k < max T1 T2 + p
    · exact ⟨k, hlt, hb, ha⟩
    · have ha' : NA (Shift.shift (Shift.shift m0 q) (k - p)) :=
        (PerM.fold (m0 := m0) (p := p) (T := max T1 T2) NA q k (by omega) (by omega)).mp ha
      exact ih (k - p) (by omega) (fun j hj => hb j (by omega)) ha'

instance Always.pdecidable (y : X) [Based m0 y] [PLasso m0 l p] (R : X → Prop) [PerM m0 p T R]
    [∀ j, Decidable (R (Shift.shift y j))] : Decidable (Always y R) :=
  decidable_of_iff _ (forall_reduce (m0 := m0) (y := y) (PLasso.pos m0) R).symm

instance Eventually.pdecidable (y : X) [Based m0 y] [PLasso m0 l p] (R : X → Prop) [h : PerM m0 p T R]
    [∀ j, Decidable (R (Shift.shift y j))] : Decidable (Eventually y R) :=
  have hd : Decidable (∃ k : Nat, k < T + p ∧ R (Shift.shift y k)) := inferInstance
  decidable_of_iff _ (show (∃ k : Nat, k < T + p ∧ R (Shift.shift y k)) ↔ Eventually y R from
    ⟨fun ⟨k, _, hk⟩ => ⟨k, hk⟩, fun H => by
      obtain ⟨q, rfl⟩ := Based.ex (m0 := m0) (y := y)
      have := (exists_reduce' (m0 := m0) (y := Shift.shift m0 q) (p := p) (T := T) (PLasso.pos m0)
        (fun k => R (Shift.shift (Shift.shift m0 q) k))
        (fun k hk H => (PerM.fold (m0 := m0) (p := p) (T := T) R q k (by omega) (by omega)).mp H)).mp H
      exact this⟩)

instance Until.pdecidable (y : X) [Based m0 y] [PLasso m0 l p] (A B : X → Prop)
    [PerM m0 p T1 A] [PerM m0 p T2 B] [∀ j, Decidable (A (Shift.shift y j))]
    [∀ j, Decidable (B (Shift.shift y j))] : Decidable (Until y A B) :=
  decidable_of_iff _ (until_reduce (m0 := m0) (y := y) (PLasso.pos m0) A B).symm

instance NotUntil.pdecidable (y : X) [Based m0 y] [PLasso m0 l p] (NA NB : X → Prop)
    [PerM m0 p T1 NA] [PerM m0 p T2 NB] [∀ j, Decidable (NA (Shift.shift y j))]
    [∀ j, Decidable (NB (Shift.shift y j))] : Decidable (NotUntil y NA NB) :=
  have : Decidable (∀ j : Nat, NB (Shift.shift y j)) :=
    decidable_of_iff _ (forall_reduce (m0 := m0) (y := y) (T := T2) (PLasso.pos m0) NB).symm
  have : Decidable (∃ k : Nat, (∀ j : Nat, j ≤ k → NB (Shift.shift y j)) ∧ NA (Shift.shift y k)) :=
    decidable_of_iff _ (notUntil_reduce (m0 := m0) (y := y) (PLasso.pos m0) NA NB).symm
  inferInstanceAs (Decidable (_ ∨ _))

instance Releases.pdecidable (y : X) [Based m0 y] [PLasso m0 l p] (A B : X → Prop)
    [PerM m0 p T1 A] [PerM m0 p T2 B] [∀ j, Decidable (A (Shift.shift y j))]
    [∀ j, Decidable (B (Shift.shift y j))] : Decidable (Releases y A B) :=
  have : PerM m0 p T1 (fun x => ¬ A x) := inferInstance
  have : PerM m0 p T2 (fun x => ¬ B x) := inferInstance
  decidable_of_iff _ (Releases.iff_not_until y A B).symm

end Classes

end Uso800
