import Std.Data.TreeMap

/-!
# カーネルだけで確かめる LRAT 検査（RUP の検査器と、その健全性の証明）

`uso800 check --certify=kernel` が書き出す Lean のファイルは、この `Uso800Cert.Kernel` を import し、
CNF（DIMACS の整数の列）と LRAT の証明を Lean の項として埋め込んで、

    theorem unsat : ∀ a : Nat → Bool, ¬ Sat a cnf

を `decide +kernel`（Lean のカーネルが `goK … = true` を評価する）で示す。`Lean.ofReduceBool`
（`native_decide` の公理）は使わない。使う公理は Lean の標準の `propext`・`Classical.choice`・`Quot.sound` だけ。

なぜ core の `Std.Tactic.BVDecide.LRAT.check` を使わないか: core の検査器は、割り当てに
`Std.HashMap`（`USize`・`System.Platform.numBits` に依存）を、本体に整礎再帰を使っていて、
カーネルの評価が途中で止まる。ここでは `Std.TreeMap` と構造再帰だけで、RUP の検査器を自分で書き、
健全性を証明した（約 100 行）。

信頼するもの: Lean のカーネル、このファイルの定義 `Sat`（CNF の意味）と、定理 `sound` の主張。
検査器 `goK` と LRAT のデータは信頼しなくてよい（`sound` が、`goK = true` なら充足不能と言っている）。

意味: DIMACS の変数 `v`（1 始まり）は `a v`。リテラルは符号化した自然数（`+v` は `2v`、`-v` は `2v+1`）。
-/

namespace Uso800Cert

/-- リテラルの符号化: DIMACS のリテラル `+v` は `2v`、`-v` は `2v+1`（`v` は 1 始まりの変数）。
`var l = l / 2` が変数、`pol l` が極性（正なら `true`）。Lean の式の読み込みを速くするため、`Int` は使わない。 -/
def var (l : Nat) : Nat := l / 2

def pol (l : Nat) : Bool := l % 2 == 0

/-- リテラル `l` の値（正のリテラルなら変数の値そのもの、負ならその否定）。 -/
def litVal (a : Nat → Bool) (l : Nat) : Bool := a (var l) == pol l

/-- CNF（節の列。節はリテラルの列）が割り当て `a` で満たされる。 -/
def Sat (a : Nat → Bool) (cnf : List (List Nat)) : Prop :=
  ∀ c ∈ cnf, ∃ l ∈ c, litVal a l = true

/-- 検査器が持つ節の表（番号 → 節）。 -/
abbrev Formula := Std.TreeMap Nat (List Nat)

/-- 表のすべての節が `a` で満たされる。 -/
def FSat (a : Nat → Bool) (F : Formula) : Prop :=
  ∀ (i : Nat) (c : List Nat), F[i]? = some c → ∃ l ∈ c, litVal a l = true

/-- 割り当て（変数 → 値）。 -/
abbrev Asg := Std.TreeMap Nat Bool

/-- `a` が割り当て `asg` と矛盾しない。 -/
def Cons (a : Nat → Bool) (asg : Asg) : Prop :=
  ∀ v b, asg[v]? = some b → a v = b

/-- リテラル `l` が `asg` のもとで偽と決まっている。 -/
def falsified (asg : Asg) (l : Nat) : Bool := asg[var l]? == some (!pol l)

/-- 節の否定（すべてのリテラルを偽にする割り当て）。 -/
def negAsg (c : List Nat) : Asg :=
  c.foldl (fun m l => m.insert (var l) (!pol l)) {}

/-- ヒントの節を順に単位伝播して、矛盾（全部偽の節）に至れば `true`。 -/
def prop (F : Formula) (asg : Asg) : List Nat → Bool
  | [] => false
  | h :: hs =>
    match F[h]? with
    | none => false
    | some c =>
      match c.filter (fun l => !falsified asg l) with
      | [] => true
      | [l] => prop F (asg.insert (var l) (pol l)) hs
      | _ => false

/-- LRAT の 1 行（RUP の追加と削除だけ）。`add id c hints`: 節 `c`（空なら空節）を番号 `id` で加える。 -/
inductive Step where
  | add (id : Nat) (c : List Nat) (hints : List Nat)
  | del (ids : List Nat)

/-- 証明を 1 行ずつ検査する。空節を加えるところまで来て受理されれば `true`。 -/
def goK (F : Formula) : List Step → Bool
  | [] => false
  | .add id c hints :: rest =>
    if prop F (negAsg c) hints then
      if c.isEmpty then true else goK (F.insert id c) rest
    else false
  | .del ids :: rest => goK (ids.foldl (fun m i => m.erase i) F) rest

/-- CNF の節に番号（`i` から）を振った表。 -/
def mkF (i : Nat) (m : Formula) : List (List Nat) → Formula
  | [] => m
  | c :: cs => mkF (i + 1) (m.insert i c) cs

/-! ## 健全性 -/

theorem natAbs_eq_of_cmp {a b : Nat} (h : compare a b = .eq) : a = b := Nat.compare_eq_eq.mp h

theorem insert_get? (t : Std.TreeMap Nat α) (k k' : Nat) (x : α) :
    (t.insert k x)[k']? = if k = k' then some x else t[k']? := by
  rw [Std.TreeMap.getElem?_insert]
  by_cases h : k = k'
  · simp [h]
  · have : compare k k' ≠ .eq := fun hc => h (Nat.compare_eq_eq.mp hc)
    simp [h, this]

theorem falsified_litVal {a : Nat → Bool} {asg : Asg} {l : Nat}
    (hc : Cons a asg) (hf : falsified asg l = true) : litVal a l = false := by
  unfold falsified at hf
  have hf' : asg[var l]? = some (!pol l) := by simpa using hf
  have := hc _ _ hf'
  unfold litVal
  rw [this]
  cases pol l <;> rfl

theorem cons_insert {a : Nat → Bool} {asg : Asg} {l : Nat}
    (hc : Cons a asg) (hl : litVal a l = true) :
    Cons a (asg.insert (var l) (pol l)) := by
  intro v b h
  rw [insert_get?] at h
  split at h
  · rename_i hv
    cases h
    subst hv
    unfold litVal at hl
    simpa using hl
  · exact hc v b h

theorem prop_sound {F : Formula} {a : Nat → Bool} (hF : FSat a F) :
    ∀ (hs : List Nat) (asg : Asg), Cons a asg → prop F asg hs = true → False := by
  intro hs
  induction hs with
  | nil => intro asg _ h; simp [prop] at h
  | cons h hs ih =>
    intro asg hc hp
    simp only [prop] at hp
    split at hp
    · simp at hp
    · rename_i c hcl
      obtain ⟨l', hl'c, hl'v⟩ := hF h c hcl
      split at hp
      · rename_i hnil
        have : falsified asg l' = true := by
          apply Classical.byContradiction
          intro hn
          have hn' : falsified asg l' = false := by simpa using hn
          have hmem : l' ∈ c.filter (fun l => !falsified asg l) := by
            simp [List.mem_filter, hn', hl'c]
          rw [hnil] at hmem
          simp at hmem
        have := falsified_litVal hc this
        simp [this] at hl'v
      · rename_i l hone
        by_cases hf : falsified asg l' = true
        · have := falsified_litVal hc hf
          simp [this] at hl'v
        · have hmem : l' ∈ c.filter (fun l => !falsified asg l) := by
            simp [List.mem_filter, hf, hl'c]
          rw [hone] at hmem
          have : l' = l := by simpa using hmem
          subst this
          exact ih _ (cons_insert hc hl'v) hp
      · simp at hp

theorem cons_negAsg {a : Nat → Bool} (c : List Nat) (hc : ∀ l ∈ c, litVal a l = false) :
    Cons a (negAsg c) := by
  have key : ∀ (c : List Nat) (m : Asg), (∀ l ∈ c, litVal a l = false) → Cons a m →
      Cons a (c.foldl (fun m l => m.insert (var l) (!pol l)) m) := by
    intro c
    induction c with
    | nil => intro m _ hm; simpa using hm
    | cons l cs ih =>
      intro m hcs hm
      simp only [List.foldl_cons]
      apply ih
      · intro l' hl'; exact hcs l' (by simp [hl'])
      · intro v b h
        rw [insert_get?] at h
        split at h
        · rename_i hv
          cases h
          subst hv
          have := hcs l (by simp)
          unfold litVal at this
          cases hd : pol l <;> simp_all
        · exact hm v b h
  apply key c _ hc
  intro v b h
  simp at h

theorem fsat_erase {a : Nat → Bool} {F : Formula} (h : FSat a F) (i : Nat) : FSat a (F.erase i) := by
  unfold FSat at *
  intro j c hj
  rw [Std.TreeMap.getElem?_erase] at hj
  split at hj
  · simp at hj
  · exact h j c hj

theorem fsat_foldl_erase {a : Nat → Bool} (ids : List Nat) :
    ∀ F : Formula, FSat a F → FSat a (ids.foldl (fun m i => m.erase i) F) := by
  induction ids with
  | nil => intro F h; simpa using h
  | cons i is ih => intro F h; exact ih _ (fsat_erase h i)

theorem fsat_insert {a : Nat → Bool} {F : Formula} {i : Nat} {c : List Nat}
    (h : FSat a F) (hc : ∃ l ∈ c, litVal a l = true) : FSat a (F.insert i c) := by
  unfold FSat at *
  intro j d hj
  rw [insert_get?] at hj
  split at hj
  · cases hj; exact hc
  · exact h j d hj

theorem goK_sound (proof : List Step) :
    ∀ (F : Formula) (a : Nat → Bool), goK F proof = true → FSat a F → False := by
  induction proof with
  | nil => intro F a h; simp [goK] at h
  | cons step rest ih =>
    intro F a h hF
    match step with
    | .add id c hints =>
      simp only [goK] at h
      split at h
      · rename_i hp
        have hsat : ∃ l ∈ c, litVal a l = true := by
          apply Classical.byContradiction
          intro hn
          have hall : ∀ l ∈ c, litVal a l = false := by
            intro l hl
            apply Classical.byContradiction
            intro hne
            exact hn ⟨l, hl, by simpa using hne⟩
          exact prop_sound hF hints _ (cons_negAsg c hall) hp
        split at h
        · rename_i hemp
          have : c = [] := by simpa using hemp
          subst this
          simp at hsat
        · exact ih _ a h (fsat_insert hF hsat)
      · simp at h
    | .del ids =>
      simp only [goK] at h
      exact ih _ a h (fsat_foldl_erase ids _ hF)

theorem mkF_mem :
    ∀ (cs : List (List Nat)) (i : Nat) (m : Formula) (j : Nat) (c : List Nat),
      (mkF i m cs)[j]? = some c → m[j]? = some c ∨ c ∈ cs := by
  intro cs
  induction cs with
  | nil => intro i m j c h; left; simpa [mkF] using h
  | cons c0 cs ih =>
    intro i m j c h
    simp only [mkF] at h
    rcases ih _ _ _ _ h with h1 | h1
    · rw [insert_get?] at h1
      split at h1
      · cases h1; right; simp
      · left; exact h1
    · right; simp [h1]

/-- 受理されれば、CNF はどんな割り当てでも満たされない。 -/
theorem sound (cnf : List (List Nat)) (proof : List Step)
    (h : goK (mkF 1 {} cnf) proof = true) : ∀ a : Nat → Bool, ¬ Sat a cnf := by
  intro a hs
  apply goK_sound proof _ a h
  intro j c hj
  rcases mkF_mem cnf 1 {} j c hj with h1 | h1
  · simp at h1
  · exact hs c h1

end Uso800Cert
