import Uso800.Rel

/-!
# Examples.Perm

`uso800 lean` が `examples/perm.uso` から書き出した Lean 4 のコードです。**直接編集しないでください**（正本は `.uso`）。

- 元のファイル: `examples/perm.uso`
- `.uso` の sha256: `61bd42e66fe666c88cf268104e665c5561c9b8cbc40477a2981a57a0d29999b4`
- 意味: docs/spec/lean4.md（原子の型 `α` と有限の宇宙 `m.univ`。量化子はすべて `m.univ` で縛る）
- 定理は `sorry` つきの文だけです。uso800 の事前検査は有界で、無界の証明ではありません

## uso800 の事前検査（有界）

- `check StaffCannotReadSecret` for Perm 4, Role 4, User 4, exactly Level 3, Doc 4: 反例あり
- `run { … }` for Perm 3, Role 3, User 3, exactly Level 3, Doc 3: 例あり
- test `adminReadsEverything` is theorem（Perm 4, Role 4, User 4, exactly Level 3, Doc 4）: 合格
- test `cycleImpossible` is unsat（Perm 4, Role 4, User 4, exactly Level 3, Doc 4）: 合格
-/

open Uso800

set_option linter.unusedVariables false
set_option synthInstance.maxSize 65536
set_option maxRecDepth 65536

structure PermInst (α : Type) where
  /-- 宇宙（有限の原子のリスト）。量化子はすべてこれで縛る。 -/
  univ : List α
  /-- sig `Perm` -/
  Perm : α → Bool
  /-- sig `Role` -/
  Role : α → Bool
  /-- sig `User` -/
  User : α → Bool
  /-- sig `Staff` -/
  Staff : α → Bool
  /-- sig `Admin` -/
  Admin : α → Bool
  /-- sig `Level` -/
  Level : α → Bool
  /-- sig `Public` -/
  Public : α → Bool
  /-- sig `Internal` -/
  Internal : α → Bool
  /-- sig `Secret` -/
  Secret : α → Bool
  /-- sig `Doc` -/
  Doc : α → Bool
  /-- フィールド `Role.grants` -/
  grants : α → α → Bool
  /-- フィールド `Role.parent` -/
  parent : α → α → Bool
  /-- フィールド `User.roles` -/
  roles : α → α → Bool
  /-- フィールド `Doc.level` -/
  level : α → α → Bool
  /-- フィールド `Doc.readable` -/
  readable : α → α → Bool

namespace PermInst

/-- sig の構造の制約（階層・互いに素・abstract・多重度・宇宙の分割） -/
def sigRules {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  (∀ a ∈ m.univ, ¬ (m.Staff a = true ∧ m.Admin a = true)) ∧
  (∀ a ∈ m.univ, m.User a = true → (m.Staff a = true) ∨ (m.Admin a = true)) ∧
  (∀ a ∈ m.univ, m.Staff a = true → m.User a = true) ∧
  (∀ a ∈ m.univ, m.Admin a = true → m.User a = true) ∧
  (∃ a ∈ m.univ, m.Admin a = true ∧ ∀ b ∈ m.univ, m.Admin b = true → b = a) ∧
  (∀ a ∈ m.univ, ¬ (m.Public a = true ∧ m.Internal a = true)) ∧
  (∀ a ∈ m.univ, ¬ (m.Public a = true ∧ m.Secret a = true)) ∧
  (∀ a ∈ m.univ, ¬ (m.Internal a = true ∧ m.Secret a = true)) ∧
  (∀ a ∈ m.univ, m.Level a = true → (m.Public a = true) ∨ (m.Internal a = true) ∨ (m.Secret a = true)) ∧
  (∀ a ∈ m.univ, m.Public a = true → m.Level a = true) ∧
  (∃ a ∈ m.univ, m.Public a = true ∧ ∀ b ∈ m.univ, m.Public b = true → b = a) ∧
  (∀ a ∈ m.univ, m.Internal a = true → m.Level a = true) ∧
  (∃ a ∈ m.univ, m.Internal a = true ∧ ∀ b ∈ m.univ, m.Internal b = true → b = a) ∧
  (∀ a ∈ m.univ, m.Secret a = true → m.Level a = true) ∧
  (∃ a ∈ m.univ, m.Secret a = true ∧ ∀ b ∈ m.univ, m.Secret b = true → b = a) ∧
  (∀ a ∈ m.univ, List.count true [m.Perm a, m.Role a, m.User a, m.Level a, m.Doc a] = 1)
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.sigRules) := by
  unfold sigRules; infer_instance

/-- フィールド `Role.grants` の構造の制約（型・多重度） -/
def grantsRules {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∀ t0 ∈ m.univ, ∀ t1 ∈ m.univ, m.grants t0 t1 = true → m.Role t0 = true ∧ m.Perm t1 = true
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.grantsRules) := by
  unfold grantsRules; infer_instance

/-- フィールド `Role.parent` の構造の制約（型・多重度） -/
def parentRules {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  (∀ t2 ∈ m.univ, ∀ t3 ∈ m.univ, m.parent t2 t3 = true → m.Role t2 = true ∧ m.Role t3 = true) ∧
  (∀ a ∈ m.univ, m.Role a = true → (∀ t4 ∈ m.univ, ∀ t5 ∈ m.univ, m.parent a t4 = true → m.parent a t5 = true → t4 = t5))
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.parentRules) := by
  unfold parentRules; infer_instance

/-- フィールド `User.roles` の構造の制約（型・多重度） -/
def rolesRules {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∀ t6 ∈ m.univ, ∀ t7 ∈ m.univ, m.roles t6 t7 = true → m.User t6 = true ∧ m.Role t7 = true
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.rolesRules) := by
  unfold rolesRules; infer_instance

/-- フィールド `Doc.level` の構造の制約（型・多重度） -/
def levelRules {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  (∀ t8 ∈ m.univ, ∀ t9 ∈ m.univ, m.level t8 t9 = true → m.Doc t8 = true ∧ m.Level t9 = true) ∧
  (∀ a ∈ m.univ, m.Doc a = true → ((∃ t10 ∈ m.univ, m.level a t10 = true) ∧ (∀ t11 ∈ m.univ, ∀ t12 ∈ m.univ, m.level a t11 = true → m.level a t12 = true → t11 = t12)))
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.levelRules) := by
  unfold levelRules; infer_instance

/-- フィールド `Doc.readable` の構造の制約（型・多重度） -/
def readableRules {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∀ t13 ∈ m.univ, ∀ t14 ∈ m.univ, m.readable t13 t14 = true → m.Doc t13 = true ∧ m.Perm t14 = true
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.readableRules) := by
  unfold readableRules; infer_instance

/-- 構造の制約すべて（sig の階層・多重度・フィールドの型と多重度） -/
def structural {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  m.sigRules ∧
  m.grantsRules ∧
  m.parentRules ∧
  m.rolesRules ∧
  m.levelRules ∧
  m.readableRules
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.structural) := by
  unfold structural; infer_instance

/-- 関数 `effective` -/
def effective {α : Type} [DecidableEq α] (m : PermInst α) (r : α → Bool) : α → Bool :=
  fun t15 => (m.univ.any fun t16 => (m.univ.any fun t17 => r t17 && (Rel.rclosure m.univ m.parent t17 t16)) && m.grants t16 t15)

/-- 関数 `perms` -/
def perms {α : Type} [DecidableEq α] (m : PermInst α) (u : α → Bool) : α → Bool :=
  m.effective (fun t18 => (m.univ.any fun t19 => u t19 && m.roles t19 t18))

/-- 述語 `canRead` -/
def canRead {α : Type} [DecidableEq α] (m : PermInst α) (u : α → Bool) (d : α) : Prop :=
  ∃ t20 ∈ m.univ, (m.perms u t20 && m.readable d t20) = true
instance {α : Type} [DecidableEq α] (m : PermInst α) (u : α → Bool) (d : α) : Decidable (m.canRead u d) := by
  unfold canRead; infer_instance

/-- invariant `NoRoleCycle` -/
def NoRoleCycle {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ¬ (∃ r ∈ m.univ, m.Role r = true ∧ ((Rel.closure m.univ m.parent r r) = true))
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.NoRoleCycle) := by
  unfold NoRoleCycle; infer_instance

/-- invariant `AdminHasAll` -/
def AdminHasAll {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∀ p ∈ m.univ, m.Perm p = true → m.perms m.Admin p = true
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.AdminHasAll) := by
  unfold AdminHasAll; infer_instance

/-- invariant `SecretNeedsPerm` -/
def SecretNeedsPerm {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∀ d ∈ m.univ, m.Doc d = true → (∀ t21 ∈ m.univ, m.level d t21 = m.Secret t21) → (∃ t22 ∈ m.univ, m.readable d t22 = true)
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.SecretNeedsPerm) := by
  unfold SecretNeedsPerm; infer_instance

/-- 仕様の制約すべて（構造の制約と invariant） -/
def facts {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  m.structural ∧
  m.NoRoleCycle ∧
  m.AdminHasAll ∧
  m.SecretNeedsPerm
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.facts) := by
  unfold facts; infer_instance

/-- 表明 `StaffCannotReadSecret` -/
def StaffCannotReadSecret {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∀ s ∈ m.univ, m.Staff s = true → ∀ d ∈ m.univ, m.Doc d = true → (∀ t23 ∈ m.univ, m.level d t23 = m.Secret t23) → (¬ (m.canRead (fun t24 => decide (t24 = s)) d))
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.StaffCannotReadSecret) := by
  unfold StaffCannotReadSecret; infer_instance

/-- test `adminReadsEverything` の本体 -/
def adminReadsEverything {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∀ d ∈ m.univ, m.Doc d = true → (∃ t25 ∈ m.univ, m.readable d t25 = true) → (m.canRead m.Admin d)
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.adminReadsEverything) := by
  unfold adminReadsEverything; infer_instance

/-- test `cycleImpossible` の本体 -/
def cycleImpossible {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∃ r ∈ m.univ, m.Role r = true ∧ ((Rel.closure m.univ m.parent r r) = true)
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.cycleImpossible) := by
  unfold cycleImpossible; infer_instance

/-- `run { … }`（コマンド 1）の本体 -/
def run_1 {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ∃ s ∈ m.univ, m.Staff s = true ∧ ∃ d ∈ m.univ, m.Doc d = true ∧ (m.canRead (fun t26 => decide (t26 = s)) d)
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.run_1) := by
  unfold run_1; infer_instance

end PermInst

namespace PermInst.thm

/-- test `adminReadsEverything`（is theorem）。
uso800 の事前検査（有界。スコープの外は調べていません）:
- test `adminReadsEverything` is theorem（Perm 4, Role 4, User 4, exactly Level 3, Doc 4）: 合格
`.uso` の sha256: 61bd42e66fe666c88cf268104e665c5561c9b8cbc40477a2981a57a0d29999b4 -/
theorem adminReadsEverything {α : Type} [DecidableEq α] (m : PermInst α) (h : m.facts) :
    m.adminReadsEverything := by
  sorry

/-- test `cycleImpossible`（is unsat）。
uso800 の事前検査（有界。スコープの外は調べていません）:
- test `cycleImpossible` is unsat（Perm 4, Role 4, User 4, exactly Level 3, Doc 4）: 合格
`.uso` の sha256: 61bd42e66fe666c88cf268104e665c5561c9b8cbc40477a2981a57a0d29999b4 -/
theorem cycleImpossible {α : Type} [DecidableEq α] (m : PermInst α) (h : m.facts) :
    ¬ m.cycleImpossible := by
  sorry

end PermInst.thm

/-- uso800: `check StaffCannotReadSecret` for Perm 4, Role 4, User 4, exactly Level 3, Doc 4 が見つけた反例（有界の検査）。`m.facts` を満たし、表明 `StaffCannotReadSecret` を満たさない。
    原子: 0 = Perm$0, 1 = Perm$1, 2 = Role$0, 3 = Admin$0, 4 = Staff$0, 5 = Level$Public, 6 = Level$Internal, 7 = Level$Secret, 8 = Doc$0, 9 = Doc$1, 10 = Doc$2, 11 = Doc$3 -/
def cex_StaffCannotReadSecret : PermInst (Fin 12) where
  univ := List.finRange 12
  Perm := fun a => [0, 1].contains a.val
  Role := fun a => [2].contains a.val
  User := fun a => [3, 4].contains a.val
  Staff := fun a => [4].contains a.val
  Admin := fun a => [3].contains a.val
  Level := fun a => [5, 6, 7].contains a.val
  Public := fun a => [5].contains a.val
  Internal := fun a => [6].contains a.val
  Secret := fun a => [7].contains a.val
  Doc := fun a => [8, 9, 10, 11].contains a.val
  grants := fun a0 a1 => [(2, 0), (2, 1)].contains (a0.val, a1.val)
  parent := fun _ _ => false
  roles := fun a0 a1 => [(3, 2), (4, 2)].contains (a0.val, a1.val)
  level := fun a0 a1 => [(8, 7), (9, 6), (10, 6), (11, 6)].contains (a0.val, a1.val)
  readable := fun a0 a1 => [(8, 1)].contains (a0.val, a1.val)

/-- Lean のカーネルでも検査する（`decide`）。 -/
example : cex_StaffCannotReadSecret.facts ∧ ¬ cex_StaffCannotReadSecret.StaffCannotReadSecret := by
  decide

/-- uso800: `run { … }` for Perm 3, Role 3, User 3, exactly Level 3, Doc 3 が見つけた例（有界の検査）。
    原子: 0 = Perm$0, 1 = Role$0, 2 = Role$1, 3 = Admin$0, 4 = Staff$0, 5 = Staff$1, 6 = Level$Public, 7 = Level$Internal, 8 = Level$Secret, 9 = Doc$0 -/
def cex_run_1 : PermInst (Fin 10) where
  univ := List.finRange 10
  Perm := fun a => [0].contains a.val
  Role := fun a => [1, 2].contains a.val
  User := fun a => [3, 4, 5].contains a.val
  Staff := fun a => [4, 5].contains a.val
  Admin := fun a => [3].contains a.val
  Level := fun a => [6, 7, 8].contains a.val
  Public := fun a => [6].contains a.val
  Internal := fun a => [7].contains a.val
  Secret := fun a => [8].contains a.val
  Doc := fun a => [9].contains a.val
  grants := fun a0 a1 => [(2, 0)].contains (a0.val, a1.val)
  parent := fun _ _ => false
  roles := fun a0 a1 => [(3, 1), (3, 2), (4, 2), (5, 1)].contains (a0.val, a1.val)
  level := fun a0 a1 => [(9, 8)].contains (a0.val, a1.val)
  readable := fun a0 a1 => [(9, 0)].contains (a0.val, a1.val)

/-- Lean のカーネルでも検査する（`decide`）。 -/
example : cex_run_1.facts ∧ cex_run_1.run_1 := by
  decide
