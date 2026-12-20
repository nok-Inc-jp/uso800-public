/-!
# Uso800.Rel

uso800 が `.uso` から書き出す Lean のコードが使う、関係の共通の定義。

意味の約束（docs/spec/lean4.md 4 章、10 章）:

* 原子の型 `α` と、有限の宇宙 `univ : List α` を引数に取る。
* 関係は `α → … → α → Bool` の関数。量化子はすべて `univ` で縛る。
* 推移閉包は宇宙の大きさまで繰り返して正確に表す（近似しない）。
-/

namespace Uso800

/-- リストの部分リスト（`2 ^ n` 個）。 -/
def subsetsOf {β : Type} : List β → List (List β)
  | [] => [[]]
  | x :: xs => (subsetsOf xs) ++ (subsetsOf xs).map (x :: ·)

/-- `u` の部分集合を、`β → Bool` の関数として列挙する（`u` の外は偽）。集合を引数に取る操作（`∃ s ⊆ …`）を、
`decide` できる有限の量化にするために使う（Round 15）。 -/
def subsetFns {β : Type} [DecidableEq β] (u : List β) : List (β → Bool) :=
  (subsetsOf u).map fun s b => s.contains b

/-- 2 項の関係を引数に取る操作のために、`u1 × u2` の部分集合を `α → β → Bool` の関数として列挙する（Round 25）。
組 `(a, b)` のリストの部分集合（`subsetFns`）を、2 引数の関数にしただけ。 -/
def subsetFns2 {α β : Type} [DecidableEq α] [DecidableEq β] (u1 : List α) (u2 : List β) :
    List (α → β → Bool) :=
  (subsetFns (u1.flatMap fun a => u2.map fun b => (a, b))).map fun f a b => f (a, b)

/-- 3 項の関係を引数に取る操作のために、`u1 × u2 × u3` の部分集合を列挙する（Round 25）。 -/
def subsetFns3 {α β γ : Type} [DecidableEq α] [DecidableEq β] [DecidableEq γ]
    (u1 : List α) (u2 : List β) (u3 : List γ) : List (α → β → γ → Bool) :=
  (subsetFns (u1.flatMap fun a => u2.flatMap fun b => u3.map fun c => (a, b, c))).map
    fun f a b c => f (a, b, c)

/-- 長さ `n` 以下の、`u` の原子の並び（`seq` の中身）すべて。 -/
def seqLists {β : Type} (u : List β) : Nat → List (List β)
  | 0 => [[]]
  | n + 1 => [] :: u.flatMap fun x => (seqLists u n).map (x :: ·)

/-- 長さ `n` 以下の列（添字 `i : BitVec N`、要素は `u` の原子）を、`BitVec N → β → Bool` の関数として列挙する。
列の引数を取る操作（`∃ s, …`）を、`decide` できる有限の量化にするために使う（Round 20）。`i.toNat` が長さ以上
（負の添字を含む）なら偽。 -/
def seqFns (N : Nat) {β : Type} [DecidableEq β] (u : List β) (n : Nat) : List (BitVec N → β → Bool) :=
  (seqLists u n).map fun l i b => l[i.toNat]? == some b

/-- `seqLists` は、長さ `n` 以下で要素が `u` の原子の並びすべて（過不足なし）。 -/
theorem mem_seqLists {β : Type} (u : List β) (n : Nat) (l : List β) :
    l ∈ seqLists u n ↔ l.length ≤ n ∧ ∀ x ∈ l, x ∈ u := by
  induction n generalizing l with
  | zero =>
    simp only [seqLists, List.mem_singleton]
    constructor
    · rintro rfl
      simp
    · rintro ⟨h, _⟩
      exact List.length_eq_zero_iff.mp (Nat.le_zero.mp h)
  | succ n ih =>
    cases l with
    | nil => simp [seqLists]
    | cons x xs =>
      simp only [seqLists, List.mem_cons, List.mem_flatMap, List.mem_map, ih]
      constructor
      · rintro (h | ⟨y, hy, zs, ⟨hlen, hall⟩, he⟩)
        · exact absurd h (by simp)
        · have hxy : y = x := (List.cons.inj he).1
          have hzs : zs = xs := (List.cons.inj he).2
          subst hxy; subst hzs
          refine ⟨by simp; omega, ?_⟩
          intro z hz
          rcases hz with rfl | hz'
          · exact hy
          · exact hall z hz'
      · rintro ⟨hlen, hall⟩
        right
        refine ⟨x, hall x (Or.inl rfl), xs, ⟨by simp at hlen; omega, fun z hz => hall z (Or.inr hz)⟩, rfl⟩

/-- `seqFns` が列挙する関数は、長さ `n` 以下で要素が `u` の原子の並びの表す関係すべて。 -/
theorem mem_seqFns {N : Nat} {β : Type} [DecidableEq β] (u : List β) (n : Nat) (f : BitVec N → β → Bool) :
    f ∈ seqFns N u n ↔ ∃ l : List β, (l.length ≤ n ∧ ∀ x ∈ l, x ∈ u) ∧
      f = fun i b => l[i.toNat]? == some b := by
  unfold seqFns
  simp only [List.mem_map, mem_seqLists]
  constructor
  · rintro ⟨l, hl, rfl⟩
    exact ⟨l, hl, rfl⟩
  · rintro ⟨l, hl, rfl⟩
    exact ⟨l, hl, rfl⟩

namespace Rel

variable {α : Type} [DecidableEq α]

/-- 結合 `r >> s` の中身（2 項どうし）。 -/
def comp (u : List α) (r s : α → α → Bool) (a c : α) : Bool :=
  u.any fun b => r a b && s b c

/-- 長さ `n + 1` の道（`r` を `n + 1` 回たどる）。 -/
def pow (u : List α) (r : α → α → Bool) : Nat → α → α → Bool
  | 0 => r
  | n + 1 => fun a c => comp u r (pow u r n) a c

/-- `a` から `r` を 1 回以上たどって着く原子の集まり（宇宙の大きさまで繰り返す）。 -/
def reach (u : List α) (r : α → α → Bool) (a : α) : List α :=
  (List.range u.length).foldl
    (fun s _ => u.filter fun c => s.contains c || s.any fun b => r b c)
    (u.filter fun c => r a c)

/-- 推移閉包 `^r`。 -/
def closure (u : List α) (r : α → α → Bool) (a b : α) : Bool :=
  (reach u r a).contains b

/-- 反射推移閉包 `*r`。 -/
def rclosure (u : List α) (r : α → α → Bool) (a b : α) : Bool :=
  decide (a = b) || closure u r a b

end Rel
end Uso800
