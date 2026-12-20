/-!
# Uso800.Int

uso800 が `.uso` から書き出す Lean のコードが使う、整数（`BitVec N`）の共通の定義。
意味は uso800 の評価器（`crates/uso800-core/src/eval.rs`）と同じ。

* 整数の値は `IV N = Option (BitVec N)`。`none` は「未定義」（桁あふれ・0 での除算、およびそれを含む式）。
* 演算は、子の値（巻き戻した `N` ビットの値）を `Int` に直して厳密に計算し、`N` ビットに収める。
  範囲外のとき、`rej = true`（`option overflow = reject`、既定）なら未定義、`rej = false`（`wrap`）なら巻き戻す。
* 0 での `div`・`rem` は、`rej` によらず未定義。`div`・`rem` は 0 方向への切り捨て（`Int.tdiv`・`Int.tmod`）。
* 比較は `Option Bool`（未定義なら `none`）。論理式の「真」の側は `= some true`、「偽」の側は `= some false`。
-/

namespace Uso800

/-- `N` ビットのすべての値（`ofNat` の順）。`Int` の量化子 `all i: Int | …` はこれで縛る。 -/
def allBV (n : Nat) : List (BitVec n) := (List.range (2 ^ n)).map (BitVec.ofNat n)

/-- 整数の値。`none` は未定義。 -/
abbrev IV (n : Nat) := Option (BitVec n)

namespace IV

variable {n : Nat}

/-- `x` を `n` ビットに収める。範囲外のとき、`rej` なら未定義、そうでなければ巻き戻す。 -/
def mk (n : Nat) (rej : Bool) (x : Int) : IV n :=
  if rej && !decide ((BitVec.ofInt n x).toInt = x) then none else some (BitVec.ofInt n x)

/-- 整数のリテラル。 -/
def lit (n : Nat) (rej : Bool) (c : Int) : IV n := mk n rej c

/-- 個数（`#e`）。 -/
def ofNat (n : Nat) (rej : Bool) (k : Nat) : IV n := mk n rej (k : Int)

def plus (rej : Bool) : IV n → IV n → IV n
  | some x, some y => mk n rej (x.toInt + y.toInt)
  | _, _ => none

def minus (rej : Bool) : IV n → IV n → IV n
  | some x, some y => mk n rej (x.toInt - y.toInt)
  | _, _ => none

def mul (rej : Bool) : IV n → IV n → IV n
  | some x, some y => mk n rej (x.toInt * y.toInt)
  | _, _ => none

/-- 0 方向への切り捨ての除算。0 での除算は未定義。 -/
def div (rej : Bool) : IV n → IV n → IV n
  | some x, some y => if y.toInt = 0 then none else mk n rej (Int.tdiv x.toInt y.toInt)
  | _, _ => none

/-- 割り算の余り（符号は割られる数と同じ）。0 での剰余は未定義。 -/
def rem : IV n → IV n → IV n
  | some x, some y => if y.toInt = 0 then none else some (BitVec.ofInt n (Int.tmod x.toInt y.toInt))
  | _, _ => none

/-- `sum x: A | e`。1 つでも未定義なら未定義。そうでなければ値の和を `n` ビットに収める。 -/
def sum (n : Nat) (rej : Bool) (xs : List (IV n)) : IV n :=
  if xs.any Option.isNone then none
  else mk n rej (xs.foldl (fun s x => s + (x.map BitVec.toInt).getD 0) 0)

/-- 整数の集合（`BitVec n → Bool`）を整数にする（要素の値の和。空なら 0）。 -/
def ofSet (n : Nat) (rej : Bool) (r : BitVec n → Bool) : IV n :=
  mk n rej ((allBV n).foldl (fun s x => if r x then s + x.toInt else s) 0)

/-- 整数を集合にする（その値の原子 1 つ。未定義なら空）。 -/
def toSet (v : IV n) : BitVec n → Bool := fun x => decide (v = some x)

/-- 条件式 `c => a else b`。条件が真なら `a`、偽（定義されていて偽）なら `b`、未定義なら未定義。 -/
def ite (p q : Prop) [Decidable p] [Decidable q] (a b : IV n) : IV n :=
  if p then a else if q then b else none

def lt : IV n → IV n → Option Bool
  | some x, some y => some (decide (x.toInt < y.toInt))
  | _, _ => none

def le : IV n → IV n → Option Bool
  | some x, some y => some (decide (x.toInt ≤ y.toInt))
  | _, _ => none

def gt (a b : IV n) : Option Bool := lt b a

def ge (a b : IV n) : Option Bool := le b a

def eq : IV n → IV n → Option Bool
  | some x, some y => some (decide (x = y))
  | _, _ => none

def ne : IV n → IV n → Option Bool
  | some x, some y => some (decide (x ≠ y))
  | _, _ => none

end IV

/-- 原子と整数が混ざる列（`α ⊕ BitVec n`。`univ`・`Sig + Int` など）で、原子の側だけを見る述語（整数の側は偽）。 -/
def onA {α : Type} {n : Nat} (f : α → Bool) : α ⊕ BitVec n → Bool := Sum.elim f (fun _ => false)

/-- 混ざる列で、整数の側だけを見る述語（原子の側は偽）。 -/
def onI {α : Type} {n : Nat} (g : BitVec n → Bool) : α ⊕ BitVec n → Bool :=
  Sum.elim (fun _ => false) g

/-- 要素の個数の和（`#e` の数え上げに使う）。 -/
def cnt {β : Type} (l : List β) (f : β → Nat) : Nat := (l.map f).foldl (· + ·) 0

end Uso800
