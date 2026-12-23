# 8. Lean 4 と証明書

uso800 の「反例なし」は、決めたスコープの中だけの話です。この章では、その外まで言い切る道（Lean 4 への書き出し）と、「反例なし」の答えそのものを疑う道（証明書）を扱います。仕様を `uso800 lean` で Lean のコードにする人、`--certify` の結果を読む人、何を信じた結果なのかを知りたい人に向けています。

入門（[2 章](02-tutorial.md)）を読み終えていれば足ります。Lean を書いたことがなくても、書き出したコードを読むところまでは追えるように書きました。出力は、特に断りがなければ実際に動かしたものです。

[仕様書の目次へ戻る](README.md)

## 8.1 全体像

uso800 と [Lean 4](glossary/06-proof.md#lean) は、得意なことが違います。uso800 は、スコープの中を全部調べて、嘘（反例）を数秒で見つけます。Lean は、嘘がないことを無界に証明しますが、証明は人か AI が書きます。

2 つをつなぐ道は 3 本あります。

```mermaid
flowchart LR
  uso["uso800"]
  uso -- "1. 書き出し<br/>uso800 lean" --> lean["Lean 4<br/>カーネルが検査"]
  uso -- "2. #uso800 コマンド<br/>Lean の中から呼ぶ" --> lean
  uso -- "3. 証明書<br/>--certify" --> chk["Lean の検査器<br/>lean/certcheck"]
  chk --> lean
```

| 道 | 何をするか | 何が手に入るか |
|---|---|---|
| 書き出し（8.2〜8.9） | 仕様・反例・例を Lean のコードにする | 無界の定理の文（証明はこれから）と、反例の Lean による検算 |
| `#uso800`（8.11） | Lean のファイルの中から `uso800` を呼ぶ | Lean のエディタ上で、結果がメッセージとして出る |
| 証明書（8.12） | 「反例なし」の裏づけを Lean の検査器で確かめる | [SAT ソルバー](glossary/05-internals.md#sat-solver)と、仕様を [CNF](glossary/05-internals.md#cnf)（ソルバーに渡す論理式の形）にする変換を、信じなくてよくなる |

どの道も、Lean とは外部のコマンドと JSON だけでつながります。Lean の FFI（外部の関数を直接呼ぶ仕組み）は使いません。Lean 側は core と Std だけを使い、数学ライブラリの Mathlib は使いません。

Lean の版は `lean/lean-toolchain` に書かれた 4.36.0 です。この章のコマンドは、Lean を `~/.elan/bin` から使う前提で書いています。

## 8.2 `uso800 lean`: 仕様を Lean のコードにする

`uso800 lean` は、`.uso` を Lean 4 のコードにして出します。Lean が入っていなくても動きます（書き出すだけで、Lean は呼びません）。

```text
uso800 lean <file.uso> [--out DIR] [--module NAME] [--no-results] [--plain]
```

| オプション | 意味 |
|---|---|
| `--out DIR` | モジュールの階層に沿って `DIR/<階層>.lean` に書く。なければ標準出力 |
| `--module NAME` | Lean のモジュール名（`Examples.Perm` のように `.` で区切れる）。既定はファイル名の頭を大文字にしたもの（`perm.uso` なら `Perm`） |
| `--no-results` | コマンド（`check`・`run`・`test`）を動かさず、定義と定理の文だけを書く |
| `--plain` | 遊び心のない表示にする |

まず、`examples/perm.uso`（権限の仕様で、[2 章](02-tutorial.md)に出てきます）を書き出します。作業用のフォルダにコピーして動かしています。

```text
$ uso800 lean perm.uso --out out --module Examples.Perm
嘘八百を Lean に書き出しました: out/Examples/Perm.lean
  定理 2 個（sorry つき）・反例と例 2 個（decide で検算）・反例ありで定理にしなかったもの 1 個
```

`--out` を付けなければ、Lean のコードが標準出力に出ます。`--plain` を付けると、最後の 2 行は次の形になります。

```text
wrote out/Examples/Perm.lean (theorems: 2, examples: 2, refuted: 1)
```

書き出しは、既定では、ファイルの中の `check`・`run`・`test expect` を動かして、結果（調べたスコープ・見つかった反例・例）を反映します。`--no-results` を付けると、動かさずに書き出すので速く、結果は一切入りません。そのとき、`check` を書いていない表明も含め、すべての表明とテストが定理の文になります。

```text
$ uso800 lean perm.uso --no-results | grep -n 'theorem\|sorry\|example'
11:- 定理は `sorry` つきの文だけです。uso800 の事前検査は有界で、無界の証明ではありません
187:theorem StaffCannotReadSecret {α : Type} [DecidableEq α] (m : PermInst α) (h : m.facts) :
189:  sorry
191:/-- test `adminReadsEverything`（is theorem）。
194:theorem adminReadsEverything {α : Type} [DecidableEq α] (m : PermInst α) (h : m.facts) :
196:  sorry
201:theorem cycleImpossible {α : Type} [DecidableEq α] (m : PermInst α) (h : m.facts) :
203:  sorry
```

結果を反映した書き出しでは、`StaffCannotReadSecret` に反例が見つかっているので、この表明は定理になりません（8.4）。`--no-results` では反例を探さないので、定理の文になります（定理の注釈の `test … (is theorem)` も、`grep` に引っかかります）。

エラーのときの終了コードは次のとおりです。

| 終了コード | 意味 |
|---|---|
| 0 | 書き出せた（警告があってもよい） |
| 2 | 仕様に構文・型のエラーがある、または Lean にまだ書き出せない形がある |
| 64 | コマンドラインの使い方の誤り（ファイルがない・知らないオプション・モジュール名が Lean の名前として使えない、など） |

`uso800 lean --help` は、全コマンドの使い方を標準出力に出して、終了コード 0 で終わります。

MCP からは、`lean_export` ツールで同じことができます。入力は `source` か `path`、`module`、`no_results`、`max_chars` です。`max_chars` は返す文字数の上限で、既定は 100000、最大は 2000000 です。

出力は `ok`・`module`・`lean`・`total_chars`・`truncated`・`stats`・`warnings`・`diagnostics`・`errors` です。`lean` は Lean のコード、`truncated` は `max_chars` で切ったか、`stats` は定理・例・反例ありの数です。MCP サーバーは Lean を呼ばず、ファイルへの保存も `lake build` も呼び出し側の仕事です。

詳しくは [lean4.md の 10 章](../spec/lean4.md#10-round-12-の実装l1-仕様の書き出しl2-反例の書き出し)と [15.4 節](../spec/lean4.md#154-mcp-の-lean_export)を見てください。

## 8.3 書き出したコードの読み方

書き出したファイルは、次の部品が順に並んだものです。

```mermaid
flowchart TB
  head["冒頭のコメント<br/>出どころ・.uso の sha256・事前検査の一覧"]
  head --> st["structure PermInst<br/>インスタンスの型"]
  st --> ns["namespace PermInst<br/>構造の制約・述語・関数・invariant・表明・facts"]
  ns --> th["namespace PermInst.thm<br/>theorem ... := by sorry"]
  ns --> cx["def cex_...<br/>example ... := by decide<br/>見つかった反例・例"]
```

### 8.3.1 インスタンスの型

仕様の sig とフィールドは、`structure`（構造体）のフィールドになります。名前は、モジュール名の最後の部分から作ります（`Examples.Perm` なら `PermInst`）。

```lean
structure PermInst (α : Type) where
  /-- 宇宙（有限の原子のリスト）。量化子はすべてこれで縛る。 -/
  univ : List α
  /-- sig `Perm` -/
  Perm : α → Bool
  ……
  /-- フィールド `Role.grants` -/
  grants : α → α → Bool
  /-- フィールド `Role.parent` -/
  parent : α → α → Bool
```

`PermInst α` の値が、仕様のインスタンス 1 つにあたります。

- **原子**は、型 `α` の値です
- 有限の原子の一覧が `univ` です。量化子（`all`・`some` など）は、すべて `univ` の中だけを動きます
- `univ` を有限にするのは、有限でだけ成り立つ性質を、無限でも成り立つと誤って主張しないためです。Alloy 系と同じ意味にもなります
- **sig** は「原子 → 真偽」、**フィールド**は「原子 → 原子 → 真偽」の関数です（関数が真を返す組が、関係に入る組です）。3 項以上の関係は、引数が増えます
- `var` のフィールド（状態によって変わる値）は、時刻を最初の引数に取ります（8.7）

関係を表す専用の型はありません。関係はただの `Bool` を返す関数で、結合・推移閉包などの演算は、`lean/Uso800/Rel.lean` にある関数（`Rel.closure` など）として書かれています。

### 8.3.2 構造の制約・述語・表明

sig の階層・多重度・フィールドの型といった構造の制約は、`structural` にまとまります。述語・関数・`invariant`・`assert` は、それぞれ同じ名前の `def` になります。

```lean
/-- invariant `NoRoleCycle` -/
def NoRoleCycle {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ¬ (∃ r ∈ m.univ, m.Role r = true ∧ ((Rel.closure m.univ m.parent r r) = true))
instance {α : Type} [DecidableEq α] (m : PermInst α) : Decidable (m.NoRoleCycle) := by
  unfold NoRoleCycle; infer_instance
```

元の仕様は `no r: Role | r in r >> ^parent` でした。uso800 が式を組み立て直すので、`>>`（結合）は `Rel.join` などの関数に展開されます。`Decidable` のインスタンスは、`decide` で反例を検算するために付けます（8.5）。

仕様の制約すべてを、`facts` が 1 つにまとめます。

```lean
/-- 仕様の制約すべて（構造の制約と invariant） -/
def facts {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  m.structural ∧
  m.NoRoleCycle ∧
  m.AdminHasAll ∧
  m.SecretNeedsPerm
```

「`m.facts` を満たす `m`」が、仕様の `fact`・`invariant` を守るインスタンスです。以降の定理も反例も、この `facts` を前提にします。

**長い連言は分けます。** one sig・enum の値・フィールドが多い仕様では、`sigRules`（sig の構造の制約の連言）などが数百項になります。右に入れ子の `∧` がそこまで深いと、Lean の再帰の深さの上限と、`Decidable` の instance の探索が尽きます。そこで uso800 は、連言が 32 項を超える定義を、32 項ごとの小さな定義（`sigRules__part0_0`、`sigRules__part0_1` のように `<名前>__part<段>_<番号>`、それぞれに `Decidable`）に分け、元の定義をそれらの連言にします。意味は変わりません。項が 32 以下の定義は、分けずに今までと同じ形です。32 項を超える `∧`・`∨` は、式の中でも 16 項ずつの括弧に分けます。連言を分けた仕様では、`Decidable` のインスタンスをすべて `noncomputable` にします。値を返す関数の定義も、本体の `decide` がそのインスタンスを使うので、`noncomputable` にします（bugs.md の B63）。`decide` はカーネルで計算するので機械語は要らず、数百のインスタンスをコンパイルすると時間がかかりすぎるためです。ファイルの先頭には `set_option maxRecDepth 65536` も付きます。

### 8.3.3 推移閉包

`^r`（推移閉包）は `Rel.closure`、`*r` は `Rel.rclosure` です。「`a` から 1 回以上たどって着く原子の集まり」を、宇宙の大きさの回数だけ求め直して作ります。近似はしません。

```lean
def reach (u : List α) (r : α → α → Bool) (a : α) : List α :=
  (List.range u.length).foldl
    (fun s _ => u.filter fun c => s.contains c || s.any fun b => r b c)
    (u.filter fun c => r a c)

def closure (u : List α) (r : α → α → Bool) (a b : α) : Bool :=
  (reach u r a).contains b
```

`decide` が速く終わるように、この形にしています。Lean 標準の `Relation.TransGen` との同値は、別に証明してあります（8.10）。

### 8.3.4 名前の付き方

宣言の名前は、名前空間の中で衝突しないように付きます。フィールドの名前が衝突したら `持ち主_名前`、それでも衝突したら `_2`、`_3` と番号が付きます。書き出しが自分で使う名前（`univ`・`facts`・`step` など）や、Lean の予約語と同じ名前は、番号を付けるか `«end»` のように囲みます。

局所変数（量化子の変数）は、`t15` のような名前になります。仕様の中の変数名が `m`（インスタンスの名前）と同じなら `m_1` に変わります。

## 8.4 定理: 文は uso800 が作り、証明はこれから

表明（`assert`）と `test expect … is theorem` は、`theorem` の文になります。

```lean
namespace PermInst.thm

/-- test `adminReadsEverything`（is theorem）。
uso800 の事前検査（有界。スコープの外は調べていません）:
- test `adminReadsEverything` is theorem（Perm 4, Role 4, User 4, exactly Level 3, Doc 4）: 合格
`.uso` の sha256: 61bd42e66fe666c88cf268104e665c5561c9b8cbc40477a2981a57a0d29999b4 -/
theorem adminReadsEverything {α : Type} [DecidableEq α] (m : PermInst α) (h : m.facts) :
    m.adminReadsEverything := by
  sorry

end PermInst.thm
```

「どんなインスタンス `m` でも、`m.facts` を満たすなら `adminReadsEverything` が成り立つ」と読みます。宇宙の大きさ（原子の数）は決まっていないので、スコープに縛られない、無界の主張です。

### 8.4.1 文の作り方と `sorry`

- **文は uso800 が作ります**。人や AI が定理の文を書き換えて弱めると、証明が通っても意味がなくなります。そこで、文は仕様から機械的に作り、`.uso` の sha256 を注釈に残します。`.uso` を直したら、書き出し直します
- **証明は `sorry` のままです**。`sorry` は Lean の「ここはまだ証明していません」の印で、Lean は警告を出して通します。本物の証明に置き換えるのは、人や AI の仕事です
- **注釈に、uso800 が事前に調べた結果が入ります**。どのスコープで調べたか、反例なしだったか、が書かれます。有界の結果で、スコープの外は調べていないことも書かれます
- 定理は `<構造体名>.thm` という名前空間に置きます。`Prop` の定義と同じ名前の定理を置けるようにするためです

書き出したファイルは、**直接編集しません**。正本は `.uso` で、直したいときは `.uso` を直して書き出し直します。証明を書くときは、別の `.lean` ファイルから書き出したモジュールを `import` して、定理を使います（8.10）。

### 8.4.2 反例が出た表明は定理にしない

偽の文は、証明できません。そこで、`check` が反例を見つけた表明は、`theorem` にせず、反例を `example` として残します（8.5）。さきほどの `perm.uso` で、`StaffCannotReadSecret` が定理にならなかったのは、このためです。

| 元のコマンド | 書き出し |
|---|---|
| 表明（`check` で反例なし、または `check` なし） | `theorem`（`m.facts → 表明`） |
| 表明（`check` が反例を返した） | 定理にしない。反例を `def cex_…` と `example` にする |
| `test expect … is theorem` | `theorem`（`m.facts → 本体`） |
| `test expect … is unsat` | `theorem`（`m.facts → ¬ 本体`） |
| `test expect … is sat` | 定理にしない。見つかった例を `example` にする |
| 名前のない `check { … }` | `check_<番号>` の名前の `def` と定理（番号は仕様の中のコマンドの番号で、0 から） |
| `run { … }`・`run 述語` | `run_<番号>`（`run 名前 { … }` なら名前）の `def` と、例の `example` |
| `check deadlock` | 書き出さない（冒頭の事前検査の一覧には載る） |
| `check inductive` | 結果を定理の注釈に書く。`always P` の表明なら骨組みになる（8.7.3） |

### 8.4.3 前提が矛盾していないか

前提 `m.facts` が矛盾していると、Lean ではどんな定理でも証明できてしまいます。そこで、uso800 の[空振り](glossary/03-checking.md#vacuous)（`E0331`）の警告がある `check` を書き出すときは、`E0610` の警告を出します。定理の注釈にも書きます。

```uso
sig Node { next: one Node }
invariant NoCycle { no n: Node | n in n >> ^next }
invariant NotEmpty { some Node }
assert Anything {
  all n: Node | n in n
}
check Anything for 3
```

`next` はどの `Node` にも 1 つあり、`NoCycle` はたどって戻ることを禁じ、`NotEmpty` は `Node` が 1 つはあることを求めます。この 3 つは両立しません。

```text
$ uso800 check vac.uso --plain
# check Anything
反例なし（スコープ: Node 3）
  警告 [E0331] 前提（invariant など）だけで矛盾しています。この check は空振りです（どんな表明も通ってしまいます）。
  矛盾の原因(must): field Node.next（vac.uso:1）、invariant NoCycle（vac.uso:2）、invariant NotEmpty（vac.uso:3）
$ uso800 lean vac.uso --out out8
警告 [E0610] 4:8  `check Anything` は、前提だけで矛盾していて空振りです（E0331）。定理の前提 `m.facts` が矛盾しているかもしれません
嘘八百を Lean に書き出しました: out8/Vac.lean
  定理 1 個（sorry つき）・反例と例 0 個（decide で検算）・反例ありで定理にしなかったもの 0 個
```

証明を書く前に、まずこの警告が出ていないか確かめてください。

### 8.4.4 `sorry` を数える

Lean は、`sorry` を含む宣言ごとに警告を出します。書き出したファイルを `lake env lean` に通すと、`sorry` のある定理が一覧になります（`perm.uso` の例で、手順は 8.10 です）。

```text
$ lake env lean Mine/Perm.lean
Mine/Perm.lean:199:8: warning: declaration uses `sorry`
Mine/Perm.lean:207:8: warning: declaration uses `sorry`
```

この 2 つが、`adminReadsEverything` と `cycleImpossible` です。反例の `example` は `decide` で通るので、警告が出ません。

`sorry`・`axiom`・`native_decide` の数を uso800 が機械的に数えて報告する、という案が草案（[lean4.md の 6 章](../spec/lean4.md#6-ai-が性質を弱めて通すのを防ぐ)）にあります。**これは実装されていません**。いまは、`sorry` の警告と `#print axioms` を、人が確かめます。

## 8.5 反例と例を Lean に検算させる

見つかった反例と例は、Lean のカーネルにも検算させます。原子に `Fin n` の番号を付けた具体的なインスタンスを書き出し、`decide` で「`facts` を満たし、表明は満たさない」ことを確かめます。

```lean
/-- uso800: `check StaffCannotReadSecret` for Perm 4, Role 4, User 4, exactly Level 3, Doc 4 が見つけた反例（有界の検査）。……
    原子: 0 = Perm$0, 1 = Perm$1, ……, 8 = Admin$0, 9 = Staff$0, 10 = Staff$1, 11 = Level$Public, …… -/
def cex_StaffCannotReadSecret : PermInst (Fin 17) where
  univ := List.finRange 17
  Perm := fun a => [0, 1, 2, 3].contains a.val
  Role := fun a => [4, 5, 6, 7].contains a.val
  User := fun a => [8, 9, 10].contains a.val
  Staff := fun a => [9, 10].contains a.val
  Admin := fun a => [8].contains a.val
  ……
  grants := fun a0 a1 => [(4, 1), (4, 2), (4, 3), (5, 0), (6, 0), (6, 3), (7, 0), (7, 2)].contains (a0.val, a1.val)
  parent := fun a0 a1 => [(6, 4)].contains (a0.val, a1.val)
  roles := fun a0 a1 => [(8, 4), (8, 5), (9, 5), (10, 4)].contains (a0.val, a1.val)
  ……

/-- Lean のカーネルでも検査する（`decide`）。 -/
example : cex_StaffCannotReadSecret.facts ∧ ¬ cex_StaffCannotReadSecret.StaffCannotReadSecret := by
  decide
```

集合は「原子の番号のリスト」、関係は「組のリスト」で書かれています。コメントに、番号と uso800 の原子の名前（`Perm$0` など）の対応が付きます。

この検算の意味は、2 つあります。

- 反例が仕様の制約を本当に満たしているかどうかを、評価器とは別の実装（Lean のカーネル）が確かめます
- uso800 の意味と Lean に書いた意味が食い違っていれば、`decide` が落ちて、uso800 自身の誤りが見つかります

`run` の例も同じ形で、`example : cex_run_1.facts ∧ cex_run_1.run_1 := by decide` になります。

書き出したファイルを、`lean/` の Lake パッケージの中で `lake env lean` に通した結果は、次のとおりです。反例の `example` は、何も出ずに通ります。

```text
$ lake env lean Mine/Perm.lean
Mine/Perm.lean:199:8: warning: declaration uses `sorry`
Mine/Perm.lean:207:8: warning: declaration uses `sorry`
$ echo $?
0
```

警告は、8.4.4 で見た `sorry` の 2 つだけです。もし、`decide` が「偽だ」と言ってきたら、それは書き出しか評価器のバグです。uso800 は、題材の数百件の反例・例を、リポジトリのテスト（`lean_difftest`）で Lean に確かめさせていて、食い違いは見つかっていません。

## 8.6 整数は `BitVec N`

整数を使う仕様は、整数を `N` ビットの [`BitVec N`](glossary/06-proof.md#bitvec) で書き出します。`N` は、構造体と定理の引数になります。

```uso
sig Counter { n: one Int }

assert PlusOneBigger {
  all c: Counter | plus[c.n, 1] > c.n
}

check PlusOneBigger for 3 but 4 bits
```

```text
$ uso800 lean counter.uso --out out4
嘘八百を Lean に書き出しました: out4/Counter.lean
  定理 1 個（sorry つき）・反例と例 0 個（decide で検算）・反例ありで定理にしなかったもの 0 個
```

```lean
structure CounterInst (α : Type) (N : Nat) where
  univ : List α
  Counter : α → Bool
  n : α → BitVec N → Bool

theorem PlusOneBigger {α : Type} [DecidableEq α] (N : Nat) (hN : 1 ≤ N) (m : CounterInst α N) (h : m.facts) :
    ¬ m.PlusOneBigger_neg := by
  sorry
```

整数まわりには、読むときに気をつける点が 3 つあります。

1. **定理は、`N` ビットのすべての `N` に対する主張です**。`(N : Nat) (hN : 1 ≤ N)` が定理の引数で、実装の 64 ビットも含みます
   - uso800 が調べたのは、`4 bits` などの書かれた幅だけです。注釈に「上に書いた幅だけを調べた有界の結果」と添えられます
   - 幅によって真偽が変わる主張は、定理にすると偽になりえます。そのときは、注釈の幅を見てください
2. **結論が `¬ m.PlusOneBigger_neg` の形になります**。式 `X` が[桁あふれ](glossary/03-checking.md#bits)すると、uso800 では `X` も `not X` も成り立ちません（`option overflow = reject`、既定）。
   一方、Lean の `¬X` は「`X` が成り立たない」なので、桁あふれのときに真になってしまいます。
   そこで、論理式を 2 つの `Prop` に訳します。`X` は「真になる条件」、`X_neg` は「偽になる条件」です。
   「反例なし」は「偽になる条件を満たすインスタンスがない」ことなので、結論は `¬ m.X_neg` になります。桁あふれがない本体は、これまでどおり `m.X` が結論です
3. **値がないことは `none` で表します**。整数の式の型は `Option (BitVec N)` で、桁あふれ・0 での割り算は `none` です。`option overflow = wrap` のときは、足し算などが巻き戻ります。`IV.plus` などの最初の引数が、`reject` なら `true`、`wrap` なら `false` です

整数の反例は、幅を uso800 が調べた幅に固定した具体値で書き出し、同じように `decide` で確かめます。整数の列の値は、`Fin n` の番号と `BitVec` の値の組のリストになります。

整数の原子を uso800 本体の宇宙にいつ入れるか（Alloy との違い）は、まだ [案] のままです（`docs/decisions.md` の Round 27 の保留、r07-005）。Lean への書き出しでは、整数を sig の原子と別の型（`BitVec N`）で持つので、この点には左右されません。

詳しくは [lean4.md の 11 章](../spec/lean4.md#11-整数の書き出しround-13)を見てください。

## 8.7 時相の仕様はラッソで書き出す

`var`・`init`・`action` を使う、状態が変わっていく仕様も書き出せます。ここでは `examples/order.uso`（注文の仕様で、[2 章](02-tutorial.md)に出てきます）を例にします。

```text
$ uso800 lean order.uso --out out2
嘘八百を Lean に書き出しました: out2/Order.lean
  定理 1 個（sorry つき）・反例と例 2 個（decide で検算）・反例ありで定理にしなかったもの 1 個
```

### 8.7.1 時刻のあるフィールドとずらした値

`var` のフィールドは、時刻 `Nat` を最初の引数に取ります。

```lean
  /-- フィールド `Order.status` -/
  status : Nat → α → α → Bool
```

いまの状態は時刻 0 で、`m.status 0 o t` と読みます。次の状態（`'` の付いた値）は `m.status 1 o t` です。時相の式（`always`・`eventually`・`until` など）は、時刻をずらした値の上の述語として書かれます。

```lean
/-- 時刻を `n` ずらした値（`var` の値を `n` 時刻先から読む。時相の式の意味は Uso800.Lasso） -/
def shift {α : Type} (m : OrderInst α) (n : Nat) : OrderInst α :=
  { m with status := fun t => m.status (t + n), refunded := fun t => m.refunded (t + n) }
```

```lean
-- assert ShippedIsFinal の本体の形（短く縮めたもの）
Uso800.Always m (fun m_1 => ∀ o ∈ m.univ, … → Uso800.Always m_1 (fun m_2 => … m_2.status 0 o t44 …))
```

`Uso800.Always m R` は、すべての時刻 `j` で、`m` を `j` だけずらした値が `R` を満たす、という意味です。`Eventually` は、ある時刻 `j` で満たす、という意味です。`fun m_1 => …` の中では、ずらした値を新しい「いま」（時刻 0）として読めます。

仕様全体の制約は、次の形になります。

```lean
def facts … :=
  m.staticFacts ∧ m.init ∧ Uso800.Always m (fun m_1 => m_1.stateInv ∧ m_1.step)
```

`step` は、どれかの操作（`action`）が起きるか、何もしない遷移（stuttering）が起きる、という選言です。操作の本体と、触れなかった値が変わらないというフレームの条件も、`step` に入っています。

### 8.7.2 反例はラッソの具体値で検算する

uso800 の時相の反例は、トレース（状態を順に並べたもの）と、最後の状態の次に戻る先（戻り先）を持つ、[ラッソ](glossary/04-temporal.md#lasso)です。Lean の `decide` は、この有限の形から、無限のトレースでの主張を確かめます。

```lean
def cex_EveryOrderShips_v0 (s : Nat) : Fin 6 → Fin 6 → Bool :=
  match s with
  | 0 => fun a0 a1 => [(5, 0)].contains (a0.val, a1.val)
  | _ => fun _ _ => false

def cex_EveryOrderShips : OrderInst (Fin 6) where
  univ := List.finRange 6
  ……
  status := fun t => cex_EveryOrderShips_v0 (Uso800.Lasso.fold 1 0 t)
  ……

/-- 上の値は、時刻 0 以降、周期 1 で同じ値を繰り返す（`Uso800.Lasso`）。 -/
instance : Uso800.Lasso cex_EveryOrderShips 0 1 where
  pos := by decide
  per := OrderInst.shift_per cex_EveryOrderShips 0 1 (fun t ht => congrArg …)

example : cex_EveryOrderShips.facts ∧ ¬ cex_EveryOrderShips.EveryOrderShips := by
  decide
```

ここで `k` はトレースの長さ、`l` は戻り先の位置です。上の `fold 1 0 t` は、長さ 1・戻り先 0 と読みます。

`Uso800.Lasso.fold k l t` は、時刻 `t` の状態が、トレースの何番目の状態かを求める関数です。`t` が `k` 未満ならそのまま、そうでなければ `l` 以降を周期 `k - l` で繰り返します。「時刻 `l` 以降は周期 `p`」という証拠 `Uso800.Lasso cex l p` は、書き出しが作り、Lean のカーネルが検査します。

Lean が確かめるのは、無限のトレースについての主張そのものです。`∀ j : Nat`・`∃ j : Nat` の意味のままで、有限に縮めた別の主張ではありません。

`lean/Uso800/Lasso.lean` の補題が、周期的な列の上では `j < l + p` の有限個を調べれば足りることを示しています。この補題は `sorry` なしで証明してあります。依存する公理は、Lean 標準の `propext`・`Quot.sound` だけです（テストで確かめています）。

違いが出るのは、uso800 の探索の側です。有限のラッソしか探さないので、反例なしは有界の結果にとどまります。見つかったラッソの反例は、無限のトレースの反例としてそのまま使えます。

公平性（`fair action`・`strong fair action`）を仮定する仕様は、`facts` の最後に `m.fairness` が付きます。反例と例は、公平なラッソでなければ `decide` が落ちます。`option fairness = off` を付けると、公平性の定義は書かれません。

### 8.7.3 `always P` の表明は帰納法の骨組みになる

表明が `always P` の形で、`P` が「いまの状態だけを見る式」（`'` も時相演算子も含まない）のとき、書き出しは帰納法の骨組みを出します。[帰納性の検査](glossary/03-checking.md#inductive)（`check inductive`）の対象と同じ形です。

```uso
enum State { Closed, Open }
sig Door { var state: one State, var locked: lone Door }
init { all d: Door | d.state = Closed and no d.locked }
action open[d: Door]  { d.state = Closed  no d.locked  d.state' = Open }
action close[d: Door] { d.state = Open    d.state' = Closed }
action lock[d: Door]  { d.state = Closed  no d.locked  d.locked' = d }
invariant LockedMeansClosed { all d: Door | some d.locked implies d.state = Closed }
assert LockedStaysClosed { always all d: Door | some d.locked implies d.state = Closed }
check LockedStaysClosed for 2 Door, 5 steps
check inductive LockedStaysClosed for 2 Door
```

```text
$ uso800 check door.uso --plain
# check LockedStaysClosed
反例なし（スコープ: State 2, Door 2, 5 steps）
  ……
# check inductive LockedStaysClosed
帰納的（スコープ: State 2, Door 2）
  base（init なら P）と step（P を満たす状態から 1 回遷移しても P）の両方で、CTI は見つかりませんでした
  このスコープのうえでの結果です。Lean で無界に証明する前の見込みとして使ってください
  ……
$ uso800 lean door.uso --out out3
嘘八百を Lean に書き出しました: out3/Door.lean
  定理 1 個（sorry つき）・反例と例 0 個（decide で検算）・反例ありで定理にしなかったもの 0 個
```

書き出されたのは、2 つの補題と、それらから帰納法で閉じた本体です。

```lean
theorem LockedStaysClosed_init {α : Type} [DecidableEq α] (m : DoorInst α) (hs : m.staticFacts) (hi : m.init) (hv : m.stateInv) :
    m.LockedStaysClosed_inv := by
  sorry

theorem LockedStaysClosed_step {α : Type} [DecidableEq α] (m : DoorInst α) (hs : m.staticFacts) (hv : m.stateInv) …
    ((Uso800.Shift.shift m 1)).LockedStaysClosed_inv := by
  sorry

theorem LockedStaysClosed {α : Type} [DecidableEq α] (m : DoorInst α) (h : m.facts) :
    m.LockedStaysClosed := by
  obtain ⟨hs, hi, hall⟩ := h
  have key : ∀ j : Nat, (Uso800.Shift.shift m j).LockedStaysClosed_inv := by
    intro j
    induction j with
    | zero => …  exact LockedStaysClosed_init m hs hi h0
    | succ j ih => …  exact LockedStaysClosed_step (Uso800.Shift.shift m j) hs … ih …
  exact key
```

利用者が証明するのは、`_init`（初期状態で `P`）と `_step`（`P` を満たす状態から 1 回の遷移で `P` が保たれる）の 2 つだけです。本体は、この 2 つを認めれば帰納法で閉じていて、`sorry` がありません。`_step` の遷移には、何もしない遷移（stuttering）も含まれます。

```text
$ lake env lean Mine/Door.lean
Mine/Door.lean:200:8: warning: declaration uses `sorry`
Mine/Door.lean:206:8: warning: declaration uses `sorry`
```

[`check inductive`](glossary/03-checking.md#inductive) の結果は、補題と本体の注釈に書かれます。帰納的でないとき（CTI、つまり帰納性を崩す状態が出たとき）は、「到達できない状態から崩れる。`P` を強めた不変条件が要るかもしれない」と注釈に出ます。CTI は反例ではないので、骨組みは書かれたままです（`example` には変わりません）。整数の仕様の骨組みも書けます。

スコープの中で帰納的でも、Lean での証明が楽とは限りません。`_init` と `_step` は、Lean で実際に証明する必要があります。

### 8.7.4 過去の演算子と公平性

過去の演算子（`before`・`once`・`since` など）を使う仕様も、反例・例まで書き出せる形が増えています。まだ書き出せない形は、`E0612`・`E0613`（8.9）で断ります。仕様と定理の文は書き出されるので、証明を書く道は残ります。

## 8.8 文字列と、整数の混ざる列

文字列を使う仕様は、リテラルごとの原子として書き出します。Lean の `String` 型は使いません。

次の `unique.uso` を書き出すと、構造体は次の形になります。

```uso
sig User { name: one String }
invariant Bob { some u: User | u.name = "bob" }
assert Distinct { all a, b: User | a.name = b.name implies a = b }
check Distinct for 3
```

```lean
structure UniqueInst (α : Type) where
  /-- 宇宙（有限の原子のリスト）。量化子はすべてこれで縛る。 -/
  univ : List α
  /-- sig `User` -/
  User : α → Bool
  /-- `String`: 文字列の原子の集合（そのコマンドから届く文字列リテラルだけ。`strCtx` で決まる） -/
  strs : α → Bool
  /-- 文字列のリテラル "bob" の原子（リテラルごとに別の原子） -/
  lit_0 : α
  /-- フィールド `User.name` -/
  name : α → α → Bool
```

整数を使わない仕様なので、型の引数に `N` は付きません。

`"bob"` は `m.lit_0` になり、`String` は集合 `m.strs` です。uso800 の文字列は「リテラルごとの原子」なので、同じ意味です。

`univ`・`iden`・`Sig + Int` のように、整数と sig の原子が同じ列に混ざる式は、その列だけ `α ⊕ BitVec N`（原子か整数のどちらか）の型で書きます。読みにくくならないように、定義の名前が付きます。

## 8.9 書き出せない形（`E06xx`）

Lean への書き出しは、仕様のすべての形に対応しているわけではありません。まだ書き出せない形は、`E06xx` の診断で断ります。意味のずれた書き出しを黙って出さないための断りです。

| コード | 種類 | 意味 |
|---|---|---|
| `E0601` | エラー | 整数まわりで、まだ書き出せない形（時相演算子を条件にした整数の条件式、整数の列が 2 つ以上ある関係を整数として使う式、整数の引数で行を指す操作のフレーム） |
| `E0602` | 欠番 | 文字列を使う仕様は、書き出せるようになったので欠番 |
| `E0603` | エラー | その他、まだ書き出せない式・宣言（4 項以上の関係を引数に取る操作、時相の演算子を含む述語・関数に 4 項以上の関係の `var` を読む式を渡す呼び出しなど） |
| `E0610` | 警告 | 前提だけで矛盾していて空振り（8.4.3）。定理の前提 `m.facts` が矛盾しているかもしれない |
| `E0611` | 警告 | 表明の時相の反例を書き出せない（ラッソにできない有限の道）。その表明は定理にしない。`check deadlock`・`check inductive` の CTI は、もともと書き出さないので、この警告も出ない |
| `E0612` | 警告 | 過去の演算子を使う仕様の時相の反例・例を書き出せない形が残っている（整数の式・閉包・`++`・`var` を読む `let` などの中に時相の演算子がある仕様、4 項以上の関係になる `var` を読む式を述語・関数に渡す呼び出しがある仕様など）。仕様と定理の文は書き出す |
| `E0613` | エラー | 公平性の書き出しで、まだ書き出せない形（引数の組ごとの公平性 `fair action` で、引数が原子でも整数でもない操作）。`fair any action` か `option fairness = off` で書き出せる |
| `E0614` | 警告 | `inst`（部分インスタンス）つきのコマンド・テストを書き出さなかった |
| `E0615` | エラー | 操作の発生 `a[args]` を使う仕様は書き出せない |

エラーのときは、書き出しは行われず、終了コードは 2 です。`E0615` の例を見ます。次の `occ.uso` は、`ship[o]`（操作 `ship` の発生）を式に使っています。

```uso
sig Order { var paid: lone Order, var shipped: lone Order }
init { no paid  no shipped }
action pay[o: Order]  { no o.paid  o.paid' = o }
action ship[o: Order] { some o.paid  no o.shipped  o.shipped' = o }
// 発送の操作は、支払いのあとにしか起きない
invariant ShipAfterPay { all o: Order | ship[o] implies once pay[o] }
```

```text
$ uso800 lean occ.uso --out out5
この仕様は、まだ Lean に書き出せません（1 か所。嘘八百の Lean 版は修行中です）
occ.uso:6:41: error[E0615]: 操作の発生 `ship[...]` を使う仕様は、Lean に書き出せません（遷移を読む式の書き出しは未対応です）。発生を、操作の本体とフレームを展開した式に書き換えれば書き出せます
6 | invariant ShipAfterPay { all o: Order | ship[o] implies once pay[o] }
  |                                         ^^^^^^^

$ echo $?
2
```

警告のときは、書き出しは進み、断った部分だけが抜けます。`E0614` は、`inst` で境界を絞った問題への結果が、スコープ全体の定理や反例と食い違うので、そのコマンドだけを書き出さない、という警告です。

次の `inst.uso` の最後のコマンドが、`inst Small`（`Node` を 2 つの原子 `n1`・`n2` に決める部分インスタンス）つきです。

```uso
sig Node { next: set Node }
inst Small { Node = `n1 + `n2 }
assert NoSelfLoop { no n: Node | n in n >> next }
check NoSelfLoop for 3
check NoSelfLoop for inst Small
```

```text
$ uso800 lean inst.uso --out out7
警告 [E0614] 5:1  このコマンドは `inst Small` つきなので、Lean には書き出しません（結果は境界で絞った問題への主張で、スコープ全体の定理とは食い違うため）
嘘八百を Lean に書き出しました: out7/Inst.lean
  定理 0 個（sorry つき）・反例と例 1 個（decide で検算）・反例ありで定理にしなかったもの 1 個
```

`inst` なしのコマンドと、仕様の宣言は、これまでどおり書き出されます。

`check deadlock` のように、もともと書き出さないもの（有限のトレースで終わる結果）は、エラーにはならず、冒頭の事前検査の一覧にだけ載ります。

書き出せる形は、ラウンドごとに増えています。残っている形の最新の一覧は、[lean4.md の 10.6 節](../spec/lean4.md#106-診断コード帯-e06xx帯と番号は-案)と、新しい章（17〜20 章）にあります。

## 8.10 `lean/` の Lake パッケージ

書き出したコードが使う共通の定義と補題は、リポジトリの `lean/`（Lake という Lean のビルドの道具のパッケージ）にあります。

| ファイル | 中身 |
|---|---|
| `Uso800/Rel.lean` | 関係の共通の定義（結合・推移閉包・反射推移閉包・部分集合の列挙） |
| `Uso800/Int.lean` | 整数（`BitVec N`）の定義。`IV N = Option (BitVec N)`・`plus`・`div`・比較など |
| `Uso800/Lasso.lean` | 時相の定義と補題。`Shift`・`Lasso`・`Always`・`Eventually`・`Until`。`sorry` なし |
| `Uso800/Past.lean` | 過去の演算子の定義と補題 |
| `Uso800/RelLemmas.lean` | `Rel.closure` と Lean 標準の `Relation.TransGen` の同値の補題。`sorry` なし |
| `Uso800/Command.lean` | `#uso800` コマンド（8.11） |
| `Examples/Perm.lean`・`Order.lean` | `examples/*.uso` から生成したもの（生成物。直接編集しない） |
| `Tests/` | 補題の確認と、補題を使った証明の例 |

`Examples/*.lean` を、書き出しを変えたあとで作り直す手順は、次のとおりです。

```sh
uso800 lean examples/perm.uso --module Examples.Perm --out lean
```

### 8.10.1 書き出したファイルを Lean に通す

`lean/` の中で、`lake build` はパッケージ全体をビルドします（重いので、普段は不要です）。1 つのファイルだけ確かめるときは、`lake env lean` を使います。

```sh
export PATH=$HOME/.elan/bin:$PATH
cd lean
mkdir -p Mine && cp /path/to/Perm.lean Mine/Perm.lean
lake env lean Mine/Perm.lean
```

書き出したファイルの先頭は `import Uso800.Rel`（時相の仕様なら `import Uso800.Lasso` なども）です。`Uso800` がビルド済みなら、`lake env lean` は数秒で終わります。書き出しだけを使いたいときは、`lean/` を手元に置き、そこでこの手順を取ります。

### 8.10.2 推移閉包の補題と、証明の例

`Rel.closure`（宇宙の大きさだけ繰り返す方式）と、Lean 標準の `Relation.TransGen` は、同じ関係を表します。その同値を示した補題が `RelLemmas.lean` にあります。

```lean
theorem Uso800.Rel.closure_iff_transGen_of_univ … (hu : ∀ x, x ∈ u) (a b : α) :
    Rel.closure u r a b = true ↔ Relation.TransGen (fun x y => r x y = true) a b
```

書き出した定理の証明では、`Rel.closure …` を含む前提・結論を、この補題で `TransGen` に書き直してから、`TransGen` の帰納法や推移性で進めます。使い方の例が `lean/Tests/PermAcyclic.lean` にあります。`perm.uso` の `NoRoleCycle` から、「ロールの継承は循環しない」を `sorry` なしで示しています。

```lean
theorem role_inherit_acyclic {α : Type} [DecidableEq α] (m : PermInst α)
    (hu : ∀ a, a ∈ m.univ) (h : m.NoRoleCycle) :
    ∀ r, m.Role r = true → ¬ Relation.TransGen (fun x y => m.parent x y = true) r r := by
  intro r hr hcyc
  apply h
  exact ⟨r, hu r, hr, (Rel.closure_iff_transGen_of_univ m.univ m.parent hu r r).2 hcyc⟩
```

補題の前提は「関係が宇宙の外へ辺を出さない」ことだけです。前提がないと、`closure` は `TransGen` と食い違います（`Tests/RelLemmas.lean` に `decide` の反例があります）。補題が依存する公理は、`propext`・`Classical.choice`・`Quot.sound` だけで、`lake build` が通ることがそのままテストです。

### 8.10.3 Lean の側のテスト

`lean_difftest`（`crates/uso800-lean/tests/`）が、書き出せるテスト題材を Lean でコンパイルし、反例・例を `decide` で確かめます。debug ビルドでは飛ばすので、`--release` で回します（`USO800_LEAN=1 cargo test -p uso800-lean --release`）。

ラッソの戻る位置をずらすなどの変異を加えると、`decide` が落ちることも確かめています。

## 8.11 `#uso800`: Lean の中から uso800 を呼ぶ

Lean のファイルの中に、`#uso800` コマンドを書けます。Lean がそのファイルを読むたびに、`uso800` が動き、結果が Lean のメッセージとして出ます。

```lean
import Uso800

#uso800 check "perm.uso"
#uso800 run "perm.uso"
#uso800 check "order.uso" "ShippedIsFinal"
```

```text
$ lake env lean Mine/Cmd.lean
Mine/Cmd.lean:3:0: warning: uso800 check StaffCannotReadSecret: 反例あり（スコープ: Doc 4, Level 3（exactly）, Perm 4, Role 4, User 4、ビット幅 3）
  s = Staff$0、d = Doc$0 のとき StaffCannotReadSecret が成り立ちません
  grants: Role$0 -> Perm$1, Role$0 -> Perm$2, ……
  parent: Role$2 -> Role$0
  roles: Admin$0 -> Role$0, Admin$0 -> Role$1, Staff$0 -> Role$1, Staff$1 -> Role$0
  level: Doc$0 -> Level$Secret, Doc$1 -> Level$Public, Doc$2 -> Level$Public
  readable: Doc$0 -> Perm$0
uso800 run #1: 例あり（スコープ: Doc 3, Level 3（exactly）, Perm 3, Role 3, User 3、ビット幅 4）
  ……
uso800 check ShippedIsFinal: 反例なし（スコープ: Item 2, Order 3, Status 4（exactly）、ビット幅 4、10 steps）。有界の検査なので、このスコープの外の反例は否定できません
```

書き方は `#uso800 <種類> "ファイル" ["コマンド名か番号"]` です。種類は `check`・`run`・`test`・`parse` です。コマンド名か番号を付けられるのは `check` と `run` だけで、`test`・`parse` に付けるとエラーです。内部では `uso800 <種類> <ファイル> --json` を呼び、結果 JSON（正本）を読んでメッセージにします。

| 結果 | メッセージの種類 |
|---|---|
| 反例なし・例あり・テストの合格と飛ばし | info（反例なしには、有界の検査であることが添えられる） |
| 反例あり・例なし・デッドロック・時間切れ | warning（反例の関係つき） |
| 仕様の誤り・未対応・テストの失敗・内部エラー | error（診断のコード・文面・位置） |

覚えておくことは次のとおりです。

- **`uso800` の探し順**は、(1) `set_option uso800.bin "…"`、(2) 環境変数 `USO800_BIN`、(3) `lean` の隣、(4) `PATH` です。(1)(2) は、指した場所になければエラーです。どこにもなければ、探した場所と入れ方を出すエラーになります。`set_option uso800.optional true` なら、警告にして飛ばします
- **相対パスの `.uso`** は、Lean を動かしている場所（`lake build` なら `lean/`）から探し、なければその `.lean` ファイルのある場所から探します
- **ファイルをコンパイルするたびに動きます**（`#eval` と同じ）。結果のキャッシュはしません。仕様が変わったのに古い結果が出るほうが危ないためです。`lake build` の対象には、`#uso800` を書いたファイルを入れていません
- 反例をその場で `decide` するところまではしません。それは `uso800 lean` の役目です

詳しくは [lean4.md の 14.2 節](../spec/lean4.md#142-uso800leanuso800commandlean)を見てください。

## 8.12 反例なしの証明書（`--certify`）

`uso800 check` が「反例なし」と答えるとき、その答えは「SAT ソルバーが充足不能と言った」ことに基づいています。ソルバーも、仕様を CNF にする変換も、人が書いたプログラムです。`--certify` は、この答えに[証明書](glossary/06-proof.md#certificate)（領収書のようなもの）を付けて、Lean の検査器に確かめさせます。

この節の出力は、次の小さな仕様 `small.uso` で動かしたものです。`invariant Acyclic` は、`next` をたどって自分に戻る `Node` がない、という制約です。`assert NoSelfLoop` は、`next` で自分自身を指す `Node` がない、という表明で、これを `check` します。

```uso
sig Node { next: set Node }

invariant Acyclic { no n: Node | n in n >> ^next }

assert NoSelfLoop {
  no n: Node | n in n >> next
}
check NoSelfLoop for 3
```

### 8.12.1 何を確かめるか

「反例なし」は、3 つの部品を信じた結果です。`--certify` は、そのうち 2 つを確かめます。

```mermaid
flowchart TB
  spec["仕様"] --> tr["1. 翻訳<br/>型検査・スコープ確定・Rel-IR・回路"]
  tr --> cv["2. CNF への変換<br/>Tseitin 変換"]
  cv --> sv["3. SAT ソルバーの答え<br/>この CNF は充足不能"]
  sv -- "LRAT の証明を Lean が検査" --> v1["確かめた"]
  cv -- "回路から Lean が作り直して照合" --> v2["確かめた（検算）"]
  tr -. "確かめていない" .-> a["信じている"]
```

- **ソルバーの答え**: ソルバー（CaDiCaL）が、[LRAT](glossary/06-proof.md#lrat) という形式の証明を書き、Lean の検査器が確かめます。証明が通れば、渡した CNF は本当に充足不能です
- **CNF への変換**（[Tseitin 変換](glossary/05-internals.md#tseitin)）: uso800 が CNF を作る直前の[回路](glossary/05-internals.md#circuit)を書き出し、Lean が回路から CNF を、別の実装で作り直します。節の集まりが一致することを見ます。これは証明ではなく、検算（translation validation）です
- **確かめないこと**: 仕様から回路への翻訳は、確かめません。ここは、反例の評価器による検算と、Alloy との差分テストなどで守っています

### 8.12.2 使い方

証明を出せるのは CaDiCaL だけです。CaDiCaL つきのビルド（`cargo build --features cadical`）が必要で、C++ のコンパイラが要ります。CaDiCaL なしのビルドで指定すると、終了コード 64 のエラーになります。

```text
$ uso800 check perm.uso --certify --plain
uso800 check: --certify はこのビルドでは使えません（CaDiCaL が入っていません。cargo build --features cadical でビルドしてください）
使い方: uso800 check <file.uso> [--cmd NAME|INDEX | --all] …
```

`--certify` は `check` と `run` で使えます。`test` では使えません。`native`・`kernel` 以外の値も使えません。どちらも終了コード 64 で、使い方の行が付きます（`…` は略した所です）。

```text
$ uso800 test perm.uso --certify
uso800 test: uso800 test では --certify は使えません
使い方: uso800 test <file.uso> [--against REF.uso [--mutants N [--seed S]]] …
$ uso800 check perm.uso --certify=foo
uso800 check: --certify の値は native か kernel です（foo）
使い方: uso800 check <file.uso> [--cmd NAME|INDEX | --all] …
```

MCP のツールには、`--certify` に当たる入力がありません（CLI だけです）。

| 指定 | 意味 |
|---|---|
| `--certify` または `--certify=native` | LRAT を、Lean の検査器（コンパイルして動かす）で確かめる。既定 |
| `--certify=kernel` | LRAT を、Lean のカーネルの評価だけで確かめる。遅いので、小さい CNF 向け（8.12.5） |
| `--certify-dir DIR` | CNF・LRAT・回路の書き出しを `DIR` に残す（8.12.6） |

CaDiCaL つきのビルドで `--certify` を付けると、次のようになります。`small.uso` は、この節の冒頭の仕様です。

```text
$ uso800 check small.uso --certify --plain
# check NoSelfLoop
反例なし（スコープ: Node 3）
  矛盾の原因(must): invariant Acyclic（small.uso:3）、assert NoSelfLoop（small.uso:6）
証明書: checked（native、CNF 1 件、106 変数・414 節。cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査。変換の検算: 回路から作り直した CNF との一致 1/1 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Node 3 の有界の検査）
```

最後の行が大事です。証明書が付いても、有界の検査であることと、翻訳を確かめていないことは、必ず書かれます。`--plain` なしでは、同じ内容が次のように出ます。

```text
  証明書つき！ 「この CNF は充足不能」をLean の検査器で確かめました（CNF 1 件: 106 変数・414 節）
    cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査
    しかも CNF が回路の Tseitin 変換と一致することも、別の実装（Lean）で確かめました（1/1 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Node 3 の有界の検査）
```

付くのは「反例なし」「例なし」（充足不能）の結果だけです。反例や例が見つかった結果には付きません。反例は評価器で検算済みで、それ以上の確かめは要らないからです。

次の結果には、証明書が付きません。

- `--next` を付けたときの、「これで全部」の求解（反例を除いた求解）です。最初の求解にだけ付きます
- 時間切れ（`--timeout`）のコマンドです。「反例なし」と言えていないためです
- `--minimize`・`--maximize` を付けたコマンド（`--certify` と一緒に指定すると `E0369` で、終了コードは 64 です）
- `--fork`・`--new` を付けた探索の結果（一緒に指定すると、終了コードは 64 です。`--certify-dir` だけを付けた場合も 64 です）
- `test` ブロックと `example` の充足不能

無界の検査（`--unbounded`）が成り立った（`holds`）ときは、base と step の CNF のすべてが証明書の対象です。k-liveness の方式で `--certify` が使えるのは一部だけで、細かい決めは [案] のままです（8.13.3）。

### 8.12.3 流れ

CNF ごとに（`check inductive` は base と step の 2 つ、`check deadlock` は長さごとに複数）、次の順で進みます。

```mermaid
flowchart TB
  unsat["SAT ソルバーが<br/>充足不能と答えた"] --> rec["同じ式から CNF を作り直す<br/>変数の数・節の数を照合"]
  rec --> dim["DIMACS にして sha256 を取る"]
  dim --> tv["変換の検算<br/>回路から作り直した CNF との一致"]
  dim --> cad["CaDiCaL に DIMACS を読ませて<br/>LRAT の証明を書かせる"]
  cad --> lk["Lean の検査器が LRAT を検査<br/>native か kernel"]
  tv --> ok{"両方通った?"}
  lk --> ok
  ok -- "はい" --> checked["checked"]
  ok -- "拒否された" --> failed["failed<br/>終了コード 70"]
  ok -- "検査器がない・大きすぎるなど" --> skipped["skipped<br/>理由つき"]
```

ソルバーに渡したのと同じ式から、もう一度 CNF を作って、証明書にします。変数の数と節の数は照合しますが、節の中身までは照合していません。

CaDiCaL は、読み込みの時点で矛盾が分かる CNF には、証明に何も書きません。たとえば、空節（リテラルが 0 個の節で、矛盾そのものです）や、逆向きの単位節（リテラル 1 個だけの節 `a` と `¬a`）を含む CNF です。このときだけ、空節を導く 1 行を uso800 が補います。補った行が間違っていても、検査器が拒否するだけです。

Lean の検査器は、`lean/certcheck`（`lean/` とは別の Lake パッケージ）にあります。見つけ方は次の順で、見つからなければ `skipped`（理由つき）です。

1. 環境変数 `USO800_LRAT_CHECK`（検査器の実行ファイルのパス）です。変換の検算の検査器 `uso800-cnf-check` は、`USO800_CNF_CHECK`、なければ同じディレクトリを探します
2. カレントディレクトリと `uso800` の実行ファイルの祖先にある `lean/certcheck` です。ビルド済みでなければ `lake build` します

### 8.12.4 結果の `status` と JSON

`status` は、CNF ごとにも全体にも付き、3 種類です。

| `status` | 意味 | 終了コード |
|---|---|---|
| `checked` | すべての CNF で、LRAT の確認と変換の検算の**両方**が通った | 結果のまま |
| `failed` | 検査器が拒否した（またはソルバー同士の答えが食い違った） | 70（内部エラーと同じ） |
| `skipped` | 検査できなかった（理由つき）。「反例なし」の答えは変わらない | 結果のまま |

`skipped` になる場合は、次の 7 通りです。

- 検査器が見つからない
- `lake build` に失敗した
- 検査に使うファイルを書き込めない
- 変換の検算ができなかった（`uso800-cnf-check` が見つからないときなど）
- 翻訳の段階で矛盾と分かったか、調べる状態の数が 0 なので、CNF がない
- `--certify=kernel` で、CNF が大きすぎる
- `--certify=kernel` で、証明に RAT の行（単位伝播だけでは導けない、RUP より強い形の行、8.12.5）がある

`failed` のときは、次のように出ます。これは、本物の検査器の前に、LRAT のヒントを 1 か所壊す小さなスクリプトを `USO800_LRAT_CHECK` に指して、わざと拒否させたものです。

```text
$ USO800_LRAT_CHECK=$PWD/badchk.sh uso800 check small.uso --certify --plain
# check NoSelfLoop
反例なし（スコープ: Node 3）
  矛盾の原因(must): invariant Acyclic（small.uso:3）、assert NoSelfLoop（small.uso:6）
証明書: failed（LRAT 検査器が証明を受理しませんでした）
  この「反例なし」は証明で裏づけられていません
$ echo $?
70
```

`skipped` のときは、理由が付きます。たとえば、`USO800_LRAT_CHECK` が指す場所に検査器がなければ、次のようになります。

```text
$ USO800_LRAT_CHECK=/nonexistent uso800 check small.uso --certify --plain
……
証明書: skipped（USO800_LRAT_CHECK が指す /nonexistent がありません）
```

結果 JSON には、最上位に `certificate` が付きます（`--certify=kernel` の結果の抜粋）。

```json
"certificate": {
  "status": "checked",
  "format": "lrat",
  "mode": "kernel",
  "solver": "cadical 3.0.1",
  "checks": [ { "status": "checked", "variables": 106, "clauses": 414, "lrat_steps": 41,
                "translation": { "status": "checked", "expected_clauses": 414 },
                "kernel": { "axioms": ["propext", "Classical.choice", "Quot.sound"] } } ],
  "trust": { "verified": "……", "assumed": [ "仕様から回路（Circuit-IR）への翻訳……の正しさ。確かめていない", …… ] }
}
```

| キー | 中身 |
|---|---|
| `status`・`reason` | 上の表。`reason` は `failed`・`skipped` のときだけ |
| `mode` | `native` か `kernel` |
| `solver` | 証明を出したソルバー。結果の `tool.solver` と違ってよい（BatSat の結果に CaDiCaL で証明書を付けてもよい） |
| `checker` | 検査器の名前 |
| `checks[]` | CNF ごと。`cnf_sha256`・`variables`・`clauses`・`lrat_steps`・`translation`（変換の検算の結果）。`kernel` のときは `kernel`（依存した公理・時間） |
| `trust` | 確かめたこと（`verified`）と信じていること（`assumed`）。**必ず付く** |

調べたスコープは、結果の `bounds` と並べて読みます。証明書が付いても、有界の検査であることは変わりません。

### 8.12.5 `--certify=kernel`: カーネルだけで確かめる

`native` の検査は、Lean の検査器をコンパイルして動かします。コンパイル結果が定義どおりに動くことは、Lean のコンパイラを信じています（`native_decide` と同じ種類の信頼です）。

`--certify=kernel` は、検査を Lean のカーネルの評価だけで行います（`decide +kernel`）。CNF と LRAT を Lean のファイルに埋め込み、`lake env lean` に読ませます。

```lean
import Uso800Cert.Kernel
open Uso800Cert

def cnfData : List (List Nat) := [[2], [3, 4], [5]]   -- リテラルは +v → 2v、-v → 2v+1
def proof : List Step := [.add 4 [] [1, 2, 3]]

theorem chk : goK (mkF 1 {} cnfData) proof = true := by decide +kernel
theorem unsat : ∀ a : Nat → Bool, ¬ Sat a cnfData := sound cnfData proof chk

#print axioms unsat
```

`Sat`（CNF の意味）と `sound` は、`lean/certcheck/Uso800Cert/Kernel.lean` にあります。`sound` は、`goK … = true` ならどんな割り当てでも CNF は満たされない、という定理です。この小さな CNF（`a`・`¬a ∨ b`・`¬b` の 3 節）を `lake env lean` に通すと、カーネルが受理します。

```text
$ lake env lean tiny.kernel.lean
'unsat' depends on axioms: [propext, Classical.choice, Quot.sound]
```

LRAT を壊すと（ヒントから節 2 を落として `.add 4 [] [1, 3]` にすると）、カーネルが拒否します。

```text
$ lake env lean bad.kernel.lean
bad.kernel.lean:7:56: error: Tactic `decide` proved that the proposition
  goK (mkF 1 ∅ cnfData) proof = true
is false
'unsat' depends on axioms: [propext, sorryAx, Classical.choice, Quot.sound]
```

最後の行に `sorryAx` が混ざっています。拒否された定理は、エラーの代わりに `sorry` で通されるためです（下の公理の検査は、これを見つけます）。

公理とは、Lean が前提として認める命題です。uso800 は、`#print axioms` の出力を読みます。**Lean 標準の 3 つ（`propext`・`Classical.choice`・`Quot.sound`）以外が 1 つでもあれば失敗**にします。壊した証明で `sorryAx`（`sorry` が使う公理）が混ざったときも、これで見つかります。`native_decide` が作る補助の公理も、同じやり方で弾きます。

カーネルの評価は遅く、メモリを使います。そこで、大きさの上限（既定は節 3000・LRAT 800 行）を超えると、`skipped` になります。

```text
$ uso800 check examples/order.uso --cmd 0 --certify=kernel --plain
……
証明書: skipped（カーネルの検査には大きすぎます（13495 節・LRAT 3590 行。上限は 3000 節・800 行）。環境変数 USO800_KERNEL_MAX_CLAUSES・USO800_KERNEL_MAX_STEPS で上限を変えられます（0 は無制限）。--certify（native）なら確かめられます）
```

環境変数 `USO800_KERNEL_MAX_CLAUSES`・`USO800_KERNEL_MAX_STEPS` で上限を変えられます（0 は無制限）。目安は次のとおりです。表は測定値で、時間に `lake env lean` の起動を含みます。右から 2 番目の列は、release ビルドで測り直した値です。

| CNF | LRAT | 時間 | release での時間 | メモリ |
|---|---|---|---|---|
| 14 変数・36 節 | 11 行 | 0.5〜1.6 秒 | 未測定 | わずか |
| 106 変数・414 節（`small.uso`） | 41 行 | 未測定 | 約 2.5 秒 | |
| 116 変数・369 節 | 78 行 | 約 4 秒 | 2.8 秒 | |
| 406 変数・1298 節 | 350 行 | 約 20 秒 | 12.7 秒 | 約 3.3 GB |
| 596 変数・2392 節 | 484 行 | 約 50〜56 秒 | 32.9 秒 | 約 7.3 GB |

`native` は、同じ題材で最も遅いものでも 0.2 秒です。まず `native` で確かめ、コンパイラも信じたくないときに、小さい CNF で `kernel` を使うのが現実的です。

`kernel` の検査器（`goK`）は、Lean の `Std.Tactic.BVDecide.LRAT.check` ではなく、自分で書いた RUP（単位伝播だけで矛盾を導く）の検査器です。Lean 標準の検査器は、ハッシュ表と、終わることを Lean に示す形の再帰（整礎再帰）を使っています。そのため、カーネルの評価が途中で止まってしまいます。

`goK` の健全性は、`sound` で証明してあります。RUP より強い形の行（RAT で、ヒントに負の数がある行）は扱えず、`skipped` になります。CaDiCaL の `factor` の設定を切れば、RUP だけが出ます。

### 8.12.6 `--certify-dir` と、自分で検査し直す

`--certify-dir DIR` を付けると、証明書の材料が `DIR` に残ります。

| ファイル | 中身 |
|---|---|
| `cmd<番号>-<k>.cnf` | ソルバーに渡した CNF（DIMACS） |
| `cmd<番号>-<k>.lrat` | CaDiCaL の証明（テキスト形式） |
| `cmd<番号>-<k>.circuit` | 回路の書き出し（変換の検算の入力） |
| `cmd<番号>-<k>.kernel.lean` | `--certify=kernel` のときだけ。検査した Lean のファイル |

あとから、検査器を直接動かして、検査し直せます。`small.uso` の証明書の材料に、`lean/certcheck` の検査器を通した結果を示します。

```text
$ uso800-lrat-check cmd0-0.cnf cmd0-0.lrat
{"status":"checked","variables":106,"clauses":414,"lrat_steps":41}
$ uso800-cnf-check cmd0-0.circuit cmd0-0.cnf
{"status":"matched","expected_clauses":414,"clauses":414,"variables":106}
$ lake env lean cmd0-0.kernel.lean     # lean/certcheck の中で
'unsat' depends on axioms: [propext, Classical.choice, Quot.sound]
```

LRAT は、CNF の節 414 個のあとに、新しい節として 415 番から続きます。

```text
415 1 0 87 134 61 242 243 155 0
416 -4 0 415 5 0
……
```

読み方は「新しい節 415 は空節ではなく単位節（リテラル 1 だけ）で、節 87・134・… から導ける」です。最後の行が、空節（矛盾そのもの）を導きます。

小さな例で、検査器の動きを見ます。次の CNF は、`a`・`¬a ∨ b`・`¬b` の 3 節で、充足不能です。

```text
$ cat tiny.cnf
p cnf 2 3
1 0
-1 2 0
-2 0
$ echo '4 0 1 2 3 0' > tiny.lrat
$ uso800-lrat-check tiny.cnf tiny.lrat
{"status":"checked","variables":2,"clauses":3,"lrat_steps":1}
```

`4 0 1 2 3 0` は、「節 1・2・3 を順に使えば、空節（節 4）が出る」という意味です。ヒントを間違えると、検査器は拒否します（終了コード 1）。

```text
$ echo '4 0 1 3 0' > bad.lrat
$ uso800-lrat-check tiny.cnf bad.lrat
{"status":"failed","reason":"LRAT 検査器が証明を受理しませんでした","variables":2,"clauses":3,"lrat_steps":1}
```

終了コードは、0 が受理、1 が拒否、2 が入力を読めない、です。ファイルを開けないときも、JSON の 1 行と終了コード 2 になります。

```text
$ uso800-lrat-check nofile.cnf tiny.lrat
{"status":"error","reason":"CNF のファイルを開けません: no such file or directory (error code: 2)\n  file: nofile.cnf"}
```

変換の検算の検査器も、同じように使えます。回路の書き出しは、行ごとの簡単なテキストです。

```text
uso800-circuit 1
root <g>            根のゲート（g = 節点番号 * 2 + 否定ビット）
n <i> c             節点 i は定数 FALSE
n <i> i             節点 i は入力
n <i> a <g> <g> …   節点 i は n 項 AND（子はゲート）
v <i> <lit>         節点 i に変換器が割り当てた CNF のリテラル
```

入力 2 つの AND を根にした回路で、確かめます。ゲートは「節点番号 × 2 + 否定ビット」なので、根の `6` は節点 3 の否定なしです。根が否定なしの AND なら、子を個別に要求するので、期待する CNF は単位節 2 つです。

```text
$ cat toy.circuit
uso800-circuit 1
root 6
n 1 i
v 1 1
n 2 i
v 2 2
n 3 a 2 4
$ cat toy.cnf
p cnf 2 2
1 0
2 0
$ uso800-cnf-check toy.circuit toy.cnf
{"status":"matched","expected_clauses":2,"clauses":2,"variables":2}
$ cat toy-bad.cnf
p cnf 2 2
1 0
-2 0
$ uso800-cnf-check toy.circuit toy-bad.cnf
{"status":"mismatch","reason":"節の集まりが一致しません（整列した 0 番目: 期待 [1 0]、CNF [-2 0]）","expected_clauses":2,"clauses":2,"variables":2}
```

検算は、節の順と節の中の順を無視し、変数の付け替えを除いて、節の集まりが一致するかを見ます。リテラルの反転・節の削除・節の重複などは、すべて不一致になります（リポジトリのテストで、変異 1000 件以上が不一致になることを確かめています）。

詳しくは [certificate.md の 2〜4 章と 9〜10 章](../spec/certificate.md)を見てください。

## 8.13 信頼の根: 何を信じた結果か

結果を信じることは、その結果の下にある部品を信じることです。どこまで確かめたかを、結果の種類ごとに整理します。

### 8.13.1 結果の種類ごと

| 結果 | 信じるもの | 結果での印 |
|---|---|---|
| 反例あり・例あり | uso800 の評価器（[評価器と検算](glossary/05-internals.md#evaluator)）。印は付かず、毎回検算しています | なし |
| 反例あり・例あり（書き出して `decide`） | 上に加えて、Lean のカーネルが検算した | Lean 側で `example` が通る |
| 反例なし（有界） | 翻訳・CNF への変換・SAT ソルバー | なし |
| 反例なし（`--certify` が `checked`） | 翻訳（と、評価器による検算の守り）。変換とソルバーは確かめた | `certificate.trust` |
| 反例なし（`--certify=kernel` が `checked`） | 同上。Lean のコンパイラも信じなくてよい | `certificate.mode: "kernel"` |
| Lean で証明した（無界） | Lean のカーネル。`sorry` が残っていないか、`#print axioms` で確かめる | Lean 側（uso800 の結果ではない） |

草案には、結果 JSON に `checked_by: ["evaluator", "lean"]` や `trust: "solver"` を書く案もありました。**いまの実装にはありません**。結果 JSON にあるのは、`--certify` を付けたときの `certificate.trust` だけです。

### 8.13.2 信じている部品

`--certify` が `checked` のとき、確かめたのは次の 2 つです。

1. ソルバーに渡した CNF が充足不能であること
2. その CNF が、回路から別の実装で作り直した Tseitin 変換と、節の集まりまで一致すること

それでも、次のものは信じています。`certificate.trust.assumed` に、ほぼ同じ文が書かれます。

| 信じているもの | 理由・守り |
|---|---|
| 仕様から回路への翻訳（型検査・スコープ確定・Rel-IR・回路の構築・[ハッシュコンシング](glossary/05-internals.md#hash-consing)） | 確かめていない。反例の評価器による検算（SAT の側）と、Alloy との差分テストなどで守っている |
| 回路の書き出し（`cert_export`）が、変換器に渡した回路を忠実に写していること | uso800 の関数。書き出しを間違えて、しかも CNF と一致する偶然は起きにくい（変異のテストで確かめた） |
| 変換の検算の検査器（`CnfCheck.lean`、約 220 行） | ネイティブに動かしていて、証明していない（Lean のコンパイラを信じる） |
| 検算は「いまの作り方」に対するもの | 検算は、変換器のいまの作り方を前提に組んであります（[Tseitin 変換](glossary/05-internals.md#tseitin)で各ゲートの両方向の節を出し、根の AND は子を 1 つずつ単位節で要求する）。作り方を変えたら `CnfCheck.lean` も直します。合わなければ不一致になるだけで、黙って通ることはありません |
| 証明書の CNF が、ソルバーに渡した CNF と同じこと | 同じ変換器で作り直した。変数の数・節の数は照合するが、節の中身の一致までは確かめていない |
| Lean のカーネル | 信じる。`native` では、さらに Lean のコンパイラ |
| CNF のファイル（DIMACS）の読み取り（`Dimacs.lean` の `parseDimacs`、約 35 行） | `native` と検算で使う。`kernel` では、CNF のデータを uso800 が Lean のファイルに直接書き出す。LRAT のパーサーは、壊れていれば検査が失敗するだけなので、信頼に入らない |
| `kernel` での、CNF の意味の定義（`Sat`・`litVal`。10 行弱）と、定理 `sound` の主張 | 検査器 `goK` そのものは、`sound` で証明済みなので信じなくてよい |
| 有界であること | 調べたスコープより大きいインスタンスは調べていない。証明書は「無界に成り立つ」とは言わない |

`kernel` では、Lean のコンパイラを信じなくてよくなります。信じるのは、カーネルと、`Sat`・`litVal` の定義と、`sound` の主張です。ソルバー・LRAT のデータ・検査器 `goK` は、信じなくてよい側に入ります。ただし、変換の検算は `kernel` でもネイティブのままです。

証明書の対象は、「全制約を課した 1 回の求解」です。矛盾の原因（unsat core）の正しさは、証明書では保証されません。

反例のほうの信頼の根は、別です。評価器を信じ、書き出した `decide` が Lean のカーネルで検算します。

### 8.13.3 まだ決まっていないこと（[案]）

Round 27 の棚卸し（`docs/decisions.md`）で、この章の話題のほとんどが [決定] になりました。確定した主なものは次のとおりです。

- Lean とのつなぎ方は外部プロセスと JSON で、Lean 側は core と Std だけ
- 整数は `BitVec N` で、桁あふれがありうる本体の定理は `¬ m.X_neg`
- `#uso800` の書き方と探し順
- `--certify[=native|kernel]`・`--certify-dir`・結果の `certificate`・失敗は終了コード 70
- 大きさの上限と `skipped` があること、変換の検算を常に動かすこと

決定の番号は、`docs/decisions.md` の Round 27 にあります。
番号は r12-003・r12-004・r13-005・r13-007・r14-006・r14-008・r15-003・r15-004 です。

次の項目は、**[案] のまま**（保留）です。

| 番号 | 話題 | いまの扱い |
|---|---|---|
| r15-005 | ブラウザ（WASM）の証明書 | 見送り。BatSat がヒントつきの証明を出せず、ブラウザでは Lean も動かない |
| r25-003 | k-liveness 方式と `--certify` | 一部だけ使える。強い公平性は 4 個まで、MCP から方式は選べない |
| r07-005 | 整数の原子を宇宙に入れる条件 | `Int` の集合や整数の列を使うときだけ追加（`2^bits` 個）。Alloy との違いは、まとめて確認する項目 |

草案の細部のうち、次のものは**実装がありません**。

- 結果 JSON の `checked_by`・`trust: "solver"`（8.13.1）
- 定理の文のハッシュによる「弱められたら承認が要る」印と、`sorry`・`axiom`・`native_decide` の数の機械的な報告です（8.4.4 を参照）。注釈に残るのは `.uso` の sha256 だけです
- 定理を証明するための、帰納的不変条件を育てる補助（`check inductive` の CTI は出るが、Lean 側の補助はない）

今後の候補は、まだ着手していません。

- 変換の検算の検査器を、証明に格上げする
- 回路の書き出しの正しさを、評価器との差分テストで守る
- 仕様から回路への翻訳そのものを検証する（研究規模）
- BatSat から DRAT を出して、ブラウザで証明書を作る
- カーネルの検査を速くする

詳しくは [certificate.md の 12 章](../spec/certificate.md#12-今後の候補)にあります。

## 8.14 次に読むもの

- 反例の読み方・`check inductive` の見方: [2 章（入門）](02-tutorial.md)・[5 章（結果の読み方）](05-results.md)
- 無界の検査（k-帰納法・k-liveness）と、スコープの外へ出る別の道: [4 章（検査の意味）](04-semantics.md)
- コマンドの全オプション・MCP のツール: [6 章（コマンドと MCP）](06-commands.md)
- 変換の流れ（回路・CNF・ソルバー）と crate: [10 章（内部の設計）](10-internals.md)
- 用語集: [証明の用語](glossary/06-proof.md)
- 草案（設計の記録）: [lean4.md](../spec/lean4.md)・[certificate.md](../spec/certificate.md)

[仕様書の目次へ戻る](README.md)
