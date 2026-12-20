import Uso800.Rel
import Uso800.Lasso

/-!
# Examples.Order

`uso800 lean` が `examples/order.uso` から書き出した Lean 4 のコードです。**直接編集しないでください**（正本は `.uso`）。

- 元のファイル: `examples/order.uso`
- `.uso` の sha256: `33107b20d74f1314ee59fc421cad396d2326b4dd0827a9e0d2bc3a7aa0589d12`
- 意味: docs/spec/lean4.md（原子の型 `α` と有限の宇宙 `m.univ`。量化子はすべて `m.univ` で縛る）
- 定理は `sorry` つきの文だけです。uso800 の事前検査は有界で、無界の証明ではありません

## uso800 の事前検査（有界）

- `check ShippedIsFinal` for exactly Status 4, Item 2, Order 3, 10 steps: 反例なし（有界）
- `check EveryOrderShips` for exactly Status 4, Item 1, Order 2, 6 steps: 反例あり
- `check deadlock` for exactly Status 4, Item 1, Order 2, 8 steps: 行き止まりあり
- `run { … }` for exactly Status 4, Item 2, Order 2, 5 steps: 例あり
-/

open Uso800

set_option linter.unusedVariables false
set_option synthInstance.maxSize 65536
set_option maxRecDepth 65536

structure OrderInst (α : Type) where
  /-- 宇宙（有限の原子のリスト）。量化子はすべてこれで縛る。 -/
  univ : List α
  /-- sig `Status` -/
  Status : α → Bool
  /-- sig `Unpaid` -/
  Unpaid : α → Bool
  /-- sig `Paid` -/
  Paid : α → Bool
  /-- sig `Shipped` -/
  Shipped : α → Bool
  /-- sig `Cancelled` -/
  Cancelled : α → Bool
  /-- sig `Item` -/
  Item : α → Bool
  /-- sig `Order` -/
  Order : α → Bool
  /-- フィールド `Order.items` -/
  items : α → α → Bool
  /-- フィールド `Order.status` -/
  status : Nat → α → α → Bool
  /-- フィールド `Order.refunded` -/
  refunded : Nat → α → α → Bool

namespace OrderInst

/-- 時刻を `n` ずらした値（`var` の値を `n` 時刻先から読む。時相の式の意味は Uso800.Lasso） -/
def shift {α : Type} (m : OrderInst α) (n : Nat) : OrderInst α :=
  { m with status := fun t => m.status (t + n), refunded := fun t => m.refunded (t + n) }

theorem shift_shift {α : Type} (m : OrderInst α) (a b : Nat) : shift (shift m a) b = shift m (a + b) := by
  cases m
  simp only [shift, Nat.add_assoc, Nat.add_comm b a]

instance {α : Type} : Uso800.Shift (OrderInst α) where
  shift := OrderInst.shift
  shift_zero m := by cases m; rfl
  shift_shift := OrderInst.shift_shift

theorem shift_per {α : Type} (m : OrderInst α) (l p : Nat) (h0 : ∀ t, l ≤ t → m.status (t + p) = m.status t) (h1 : ∀ t, l ≤ t → m.refunded (t + p) = m.refunded t) :
    ∀ t, l ≤ t → Uso800.Shift.shift m (t + p) = Uso800.Shift.shift m t := by
  intro t ht
  have e0 : (fun s => m.status (s + (t + p))) = fun s => m.status (s + t) :=
    funext fun s => by rw [← Nat.add_assoc]; exact h0 (s + t) (by omega)
  have e1 : (fun s => m.refunded (s + (t + p))) = fun s => m.refunded (s + t) :=
    funext fun s => by rw [← Nat.add_assoc]; exact h1 (s + t) (by omega)
  show OrderInst.shift m (t + p) = OrderInst.shift m t
  simp only [OrderInst.shift, e0, e1]

/-- sig の構造の制約（階層・互いに素・abstract・多重度・宇宙の分割） -/
def sigRules {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  (∀ a ∈ m.univ, ¬ (m.Unpaid a = true ∧ m.Paid a = true)) ∧
  (∀ a ∈ m.univ, ¬ (m.Unpaid a = true ∧ m.Shipped a = true)) ∧
  (∀ a ∈ m.univ, ¬ (m.Unpaid a = true ∧ m.Cancelled a = true)) ∧
  (∀ a ∈ m.univ, ¬ (m.Paid a = true ∧ m.Shipped a = true)) ∧
  (∀ a ∈ m.univ, ¬ (m.Paid a = true ∧ m.Cancelled a = true)) ∧
  (∀ a ∈ m.univ, ¬ (m.Shipped a = true ∧ m.Cancelled a = true)) ∧
  (∀ a ∈ m.univ, m.Status a = true → (m.Unpaid a = true) ∨ (m.Paid a = true) ∨ (m.Shipped a = true) ∨ (m.Cancelled a = true)) ∧
  (∀ a ∈ m.univ, m.Unpaid a = true → m.Status a = true) ∧
  (∃ a ∈ m.univ, m.Unpaid a = true ∧ ∀ b ∈ m.univ, m.Unpaid b = true → b = a) ∧
  (∀ a ∈ m.univ, m.Paid a = true → m.Status a = true) ∧
  (∃ a ∈ m.univ, m.Paid a = true ∧ ∀ b ∈ m.univ, m.Paid b = true → b = a) ∧
  (∀ a ∈ m.univ, m.Shipped a = true → m.Status a = true) ∧
  (∃ a ∈ m.univ, m.Shipped a = true ∧ ∀ b ∈ m.univ, m.Shipped b = true → b = a) ∧
  (∀ a ∈ m.univ, m.Cancelled a = true → m.Status a = true) ∧
  (∃ a ∈ m.univ, m.Cancelled a = true ∧ ∀ b ∈ m.univ, m.Cancelled b = true → b = a) ∧
  (∀ a ∈ m.univ, List.count true [m.Status a, m.Item a, m.Order a] = 1)
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.sigRules) := by
  unfold sigRules; infer_instance

/-- フィールド `Order.items` の構造の制約（型・多重度） -/
def itemsRules {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  (∀ t0 ∈ m.univ, ∀ t1 ∈ m.univ, m.items t0 t1 = true → m.Order t0 = true ∧ m.Item t1 = true) ∧
  (∀ a ∈ m.univ, m.Order a = true → (∃ t2 ∈ m.univ, m.items a t2 = true))
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.itemsRules) := by
  unfold itemsRules; infer_instance

/-- フィールド `Order.status` の構造の制約（型・多重度） -/
def statusRulesAt {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  (∀ t3 ∈ m.univ, ∀ t4 ∈ m.univ, m.status 0 t3 t4 = true → m.Order t3 = true ∧ m.Status t4 = true) ∧
  (∀ a ∈ m.univ, m.Order a = true → ((∃ t5 ∈ m.univ, m.status 0 a t5 = true) ∧ (∀ t6 ∈ m.univ, ∀ t7 ∈ m.univ, m.status 0 a t6 = true → m.status 0 a t7 = true → t6 = t7)))
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.statusRulesAt) := by
  unfold statusRulesAt; infer_instance

/-- フィールド `Order.refunded` の構造の制約（型・多重度） -/
def refundedRulesAt {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  (∀ t8 ∈ m.univ, ∀ t9 ∈ m.univ, m.refunded 0 t8 t9 = true → m.Order t8 = true ∧ m.Order t9 = true) ∧
  (∀ a ∈ m.univ, m.Order a = true → (∀ t10 ∈ m.univ, ∀ t11 ∈ m.univ, m.refunded 0 a t10 = true → m.refunded 0 a t11 = true → t10 = t11))
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.refundedRulesAt) := by
  unfold refundedRulesAt; infer_instance

/-- 構造の制約すべて（sig の階層・多重度・フィールドの型と多重度） -/
def structural {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  m.sigRules ∧
  m.itemsRules
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.structural) := by
  unfold structural; infer_instance

/-- いまの状態（時刻 0）での構造の制約（`var` が関わるもの） -/
def structuralAt {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  m.statusRulesAt ∧
  m.refundedRulesAt
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.structuralAt) := by
  unfold structuralAt; infer_instance

/-- `init`: 初期状態（時刻 0）でだけ成り立つ制約 -/
def init {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  ∀ o ∈ m.univ, m.Order o = true → (∀ t12 ∈ m.univ, m.status 0 o t12 = m.Unpaid t12) ∧ (¬ (∃ t13 ∈ m.univ, m.refunded 0 o t13 = true))
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.init) := by
  unfold init; infer_instance

/-- 操作 `pay`（本体とフレーム） -/
def pay {α : Type} [DecidableEq α] (m : OrderInst α) (o : α) : Prop :=
  ((∀ t14 ∈ m.univ, m.status 0 o t14 = m.Unpaid t14) ∧ (∀ t15 ∈ m.univ, m.status 1 o t15 = m.Paid t15)) ∧
  (∀ t16 ∈ m.univ, ∀ t17 ∈ m.univ, decide (t16 = o) = false → m.status 0 t16 t17 = m.status 1 t16 t17) ∧
  (∀ t18 ∈ m.univ, ∀ t19 ∈ m.univ, m.refunded 0 t18 t19 = m.refunded 1 t18 t19)
instance {α : Type} [DecidableEq α] (m : OrderInst α) (o : α) : Decidable (m.pay o) := by
  unfold pay; infer_instance

/-- 操作 `ship`（本体とフレーム） -/
def ship {α : Type} [DecidableEq α] (m : OrderInst α) (o : α) : Prop :=
  ((∀ t20 ∈ m.univ, m.status 0 o t20 = m.Paid t20) ∧ (∀ t21 ∈ m.univ, m.status 1 o t21 = m.Shipped t21)) ∧
  (∀ t22 ∈ m.univ, ∀ t23 ∈ m.univ, decide (t22 = o) = false → m.status 0 t22 t23 = m.status 1 t22 t23) ∧
  (∀ t24 ∈ m.univ, ∀ t25 ∈ m.univ, m.refunded 0 t24 t25 = m.refunded 1 t24 t25)
instance {α : Type} [DecidableEq α] (m : OrderInst α) (o : α) : Decidable (m.ship o) := by
  unfold ship; infer_instance

/-- 操作 `cancel`（本体とフレーム） -/
def cancel {α : Type} [DecidableEq α] (m : OrderInst α) (o : α) : Prop :=
  ((∀ t26 ∈ m.univ, m.status 0 o t26 = true → (m.Unpaid t26 || m.Paid t26) = true) ∧ (∀ t27 ∈ m.univ, m.status 1 o t27 = m.Cancelled t27)) ∧
  (∀ t28 ∈ m.univ, ∀ t29 ∈ m.univ, decide (t28 = o) = false → m.status 0 t28 t29 = m.status 1 t28 t29) ∧
  (∀ t30 ∈ m.univ, ∀ t31 ∈ m.univ, m.refunded 0 t30 t31 = m.refunded 1 t30 t31)
instance {α : Type} [DecidableEq α] (m : OrderInst α) (o : α) : Decidable (m.cancel o) := by
  unfold cancel; infer_instance

/-- 操作 `refund`（本体とフレーム） -/
def refund {α : Type} [DecidableEq α] (m : OrderInst α) (o : α) : Prop :=
  ((∀ t32 ∈ m.univ, m.status 0 o t32 = m.Cancelled t32) ∧ (¬ (∃ t33 ∈ m.univ, m.refunded 0 o t33 = true)) ∧ (∀ t34 ∈ m.univ, m.refunded 1 o t34 = decide (t34 = o))) ∧
  (∀ t35 ∈ m.univ, ∀ t36 ∈ m.univ, m.status 0 t35 t36 = m.status 1 t35 t36) ∧
  (∀ t37 ∈ m.univ, ∀ t38 ∈ m.univ, decide (t37 = o) = false → m.refunded 0 t37 t38 = m.refunded 1 t37 t38)
instance {α : Type} [DecidableEq α] (m : OrderInst α) (o : α) : Decidable (m.refund o) := by
  unfold refund; infer_instance

/-- stuttering: すべての `var` の値が次の状態で変わらない -/
def stutter {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  (∀ t39 ∈ m.univ, ∀ t40 ∈ m.univ, m.status 0 t39 t40 = m.status 1 t39 t40) ∧
  (∀ t41 ∈ m.univ, ∀ t42 ∈ m.univ, m.refunded 0 t41 t42 = m.refunded 1 t41 t42)
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.stutter) := by
  unfold stutter; infer_instance

/-- 1 回の遷移: どれかの操作（引数は存在量化）を実行するか、何も変わらない（stuttering）。操作がなければ制約なし -/
def step {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  (∃ o ∈ m.univ, m.Order o = true ∧ (m.pay o)) ∨
  (∃ o ∈ m.univ, m.Order o = true ∧ (m.ship o)) ∨
  (∃ o ∈ m.univ, m.Order o = true ∧ (m.cancel o)) ∨
  (∃ o ∈ m.univ, m.Order o = true ∧ (m.refund o)) ∨
  m.stutter
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.step) := by
  unfold step; infer_instance

/-- いまの状態（時刻 0）で成り立つべき制約（構造の制約のうち `var` が関わるものと、`var` を読む invariant） -/
def stateInv {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  m.structuralAt
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.stateInv) := by
  unfold stateInv; infer_instance

/-- 時刻によらない制約（構造の制約と、`var` を読まない invariant） -/
def staticFacts {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  m.structural
instance {α : Type} [DecidableEq α] (m : OrderInst α) : Decidable (m.staticFacts) := by
  unfold staticFacts; infer_instance

/-- 仕様の制約すべて（時刻によらない制約・init・すべての状態での invariant と遷移） -/
def facts {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  m.staticFacts ∧
  m.init ∧
  Uso800.Always m (fun m_1 => m_1.stateInv ∧ m_1.step)
instance {α : Type} [DecidableEq α] (m : OrderInst α) {l p : Nat} [Uso800.Lasso m l p] : Decidable (m.facts) := by
  unfold facts; infer_instance

/-- 表明 `ShippedIsFinal` -/
def ShippedIsFinal {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  Uso800.Always m (fun m_1 => (∀ o ∈ m.univ, m.Order o = true → (∀ t43 ∈ m.univ, m_1.status 0 o t43 = m.Shipped t43) → (Uso800.Always m_1 (fun m_2 => (∀ t44 ∈ m.univ, m_2.status 0 o t44 = m.Shipped t44)))))
instance {α : Type} [DecidableEq α] (m : OrderInst α) {l p : Nat} [Uso800.Lasso m l p] : Decidable (m.ShippedIsFinal) := by
  unfold ShippedIsFinal; infer_instance

/-- 表明 `EveryOrderShips` -/
def EveryOrderShips {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  ∀ o ∈ m.univ, m.Order o = true → Uso800.Eventually m (fun m_1 => (∀ t45 ∈ m.univ, m_1.status 0 o t45 = m.Shipped t45))
instance {α : Type} [DecidableEq α] (m : OrderInst α) {l p : Nat} [Uso800.Lasso m l p] : Decidable (m.EveryOrderShips) := by
  unfold EveryOrderShips; infer_instance

/-- `run { … }`（コマンド 3）の本体 -/
def run_3 {α : Type} [DecidableEq α] (m : OrderInst α) : Prop :=
  ∃ o ∈ m.univ, m.Order o = true ∧ (Uso800.Eventually m (fun m_1 => (∀ t46 ∈ m.univ, m_1.status 0 o t46 = m.Shipped t46)))
instance {α : Type} [DecidableEq α] (m : OrderInst α) {l p : Nat} [Uso800.Lasso m l p] : Decidable (m.run_3) := by
  unfold run_3; infer_instance

end OrderInst

namespace OrderInst.thm

/-- 表明 `ShippedIsFinal`。
uso800 の事前検査（有界。スコープの外は調べていません）:
- `check ShippedIsFinal` for exactly Status 4, Item 2, Order 3, 10 steps: 反例なし（有界）
`.uso` の sha256: 33107b20d74f1314ee59fc421cad396d2326b4dd0827a9e0d2bc3a7aa0589d12 -/
theorem ShippedIsFinal {α : Type} [DecidableEq α] (m : OrderInst α) (h : m.facts) :
    m.ShippedIsFinal := by
  sorry

end OrderInst.thm

def cex_EveryOrderShips_v0 (s : Nat) : Fin 6 → Fin 6 → Bool :=
  match s with
  | 0 => fun a0 a1 => [(5, 0)].contains (a0.val, a1.val)
  | _ => fun _ _ => false

def cex_EveryOrderShips_v1 (s : Nat) : Fin 6 → Fin 6 → Bool :=
  match s with
  | 0 => fun _ _ => false
  | _ => fun _ _ => false

/-- uso800: `check EveryOrderShips` for exactly Status 4, Item 1, Order 2, 6 steps が見つけた反例（有界の検査）。`m.facts` を満たし、表明 `EveryOrderShips` を満たさない。
    原子: 0 = Status$Unpaid, 1 = Status$Paid, 2 = Status$Shipped, 3 = Status$Cancelled, 4 = Item$0, 5 = Order$0
    ラッソ: 状態 0〜0 の次は状態 0（時刻 0 以降は周期 1） -/
def cex_EveryOrderShips : OrderInst (Fin 6) where
  univ := List.finRange 6
  Status := fun a => [0, 1, 2, 3].contains a.val
  Unpaid := fun a => [0].contains a.val
  Paid := fun a => [1].contains a.val
  Shipped := fun a => [2].contains a.val
  Cancelled := fun a => [3].contains a.val
  Item := fun a => [4].contains a.val
  Order := fun a => [5].contains a.val
  items := fun a0 a1 => [(5, 4)].contains (a0.val, a1.val)
  status := fun t => cex_EveryOrderShips_v0 (Uso800.Lasso.fold 1 0 t)
  refunded := fun t => cex_EveryOrderShips_v1 (Uso800.Lasso.fold 1 0 t)

/-- 上の値は、時刻 0 以降、周期 1 で同じ値を繰り返す（`Uso800.Lasso`）。 -/
instance : Uso800.Lasso cex_EveryOrderShips 0 1 where
  pos := by decide
  per := OrderInst.shift_per cex_EveryOrderShips 0 1 (fun t ht => congrArg cex_EveryOrderShips_v0 (Uso800.Lasso.fold_period (k := 1) (l := 0) (p := 1) rfl ht)) (fun t ht => congrArg cex_EveryOrderShips_v1 (Uso800.Lasso.fold_period (k := 1) (l := 0) (p := 1) rfl ht))


/-- Lean のカーネルでも検査する（`decide`）。 -/
example : cex_EveryOrderShips.facts ∧ ¬ cex_EveryOrderShips.EveryOrderShips := by
  decide

def cex_run_3_v0 (s : Nat) : Fin 7 → Fin 7 → Bool :=
  match s with
  | 0 => fun a0 a1 => [(6, 0)].contains (a0.val, a1.val)
  | 1 => fun a0 a1 => [(6, 1)].contains (a0.val, a1.val)
  | 2 => fun a0 a1 => [(6, 2)].contains (a0.val, a1.val)
  | _ => fun _ _ => false

def cex_run_3_v1 (s : Nat) : Fin 7 → Fin 7 → Bool :=
  match s with
  | 0 => fun _ _ => false
  | 1 => fun _ _ => false
  | 2 => fun _ _ => false
  | _ => fun _ _ => false

/-- uso800: `run { … }` for exactly Status 4, Item 2, Order 2, 5 steps が見つけた例（有界の検査）。
    原子: 0 = Status$Unpaid, 1 = Status$Paid, 2 = Status$Shipped, 3 = Status$Cancelled, 4 = Item$0, 5 = Item$1, 6 = Order$0
    ラッソ: 状態 0〜2 の次は状態 2（時刻 2 以降は周期 1） -/
def cex_run_3 : OrderInst (Fin 7) where
  univ := List.finRange 7
  Status := fun a => [0, 1, 2, 3].contains a.val
  Unpaid := fun a => [0].contains a.val
  Paid := fun a => [1].contains a.val
  Shipped := fun a => [2].contains a.val
  Cancelled := fun a => [3].contains a.val
  Item := fun a => [4, 5].contains a.val
  Order := fun a => [6].contains a.val
  items := fun a0 a1 => [(6, 4), (6, 5)].contains (a0.val, a1.val)
  status := fun t => cex_run_3_v0 (Uso800.Lasso.fold 3 2 t)
  refunded := fun t => cex_run_3_v1 (Uso800.Lasso.fold 3 2 t)

/-- 上の値は、時刻 2 以降、周期 1 で同じ値を繰り返す（`Uso800.Lasso`）。 -/
instance : Uso800.Lasso cex_run_3 2 1 where
  pos := by decide
  per := OrderInst.shift_per cex_run_3 2 1 (fun t ht => congrArg cex_run_3_v0 (Uso800.Lasso.fold_period (k := 3) (l := 2) (p := 1) rfl ht)) (fun t ht => congrArg cex_run_3_v1 (Uso800.Lasso.fold_period (k := 3) (l := 2) (p := 1) rfl ht))


/-- Lean のカーネルでも検査する（`decide`）。 -/
example : cex_run_3.facts ∧ cex_run_3.run_3 := by
  decide
