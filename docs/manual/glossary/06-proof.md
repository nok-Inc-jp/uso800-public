# 用語集 6: 証明の用語

uso800 は、有界のスコープで「嘘」を探す道具です。スコープの外まで成り立つことを言いたいとき、あるいは「反例なし」の答えを疑いたいときに、Lean 4 という証明の道具と組み合わせます。この章は、そのための言葉です。

[用語集の目次へ戻る](README.md)

---

<a id="theorem"></a>

## 定理と証明（theorem・proof）

> **一言で**: 定理は「どんな場合でも成り立つ」と言い切る文です。証明は、それが本当に成り立つ理由を、1 段ずつ書き下したものです。

**たとえ**: 「白鳥はみんな白い」という主張を考えます。黒い白鳥を 1 羽見せれば、「白鳥はみんな白い」は嘘だと分かります（反例）。しかし、白い白鳥を何百羽見ても、「みんな白い」とは言い切れません。言い切るには、「白鳥の遺伝のしくみから、白以外にはなりえない」のような理由（証明）が要ります。

uso800 の `check` は、決めたスコープ（[スコープ](02-language.md#scope)）の中を全部調べます。スコープの中に反例がなければ、「そのスコープでは」成り立つと分かります。スコープの外は分かりません。定理は、スコープに関係なく成り立つことを言います。

```mermaid
flowchart TB
  q["性質 P<br/>Staff は Secret を読めない"]
  q --> chk["uso800 check<br/>決めたスコープの中を全部調べる"]
  q --> thm["Lean の定理<br/>スコープに関係なく成り立つ"]
  chk -- "反例あり" --> lie["嘘が見つかった<br/>反例が証拠"]
  chk -- "反例なし" --> bnd["このスコープでは成り立つ<br/>スコープの外は分からない"]
  bnd -. "証明を書く" .-> thm
  thm -- "証明できた" --> all["どの大きさでも成り立つ"]
```

**uso800 では**: 定理も証明も、Lean が確かめます。uso800 が仕様から書き出す定理は、文だけです。証明の中身は `sorry`（Lean の「ここはまだ証明していません」の印）になっています。

```lean
theorem adminReadsEverything {α : Type} [DecidableEq α] (m : PermInst α) (h : m.facts) :
    m.adminReadsEverything := by
  sorry
```

「インスタンス `m` が仕様の制約（`m.facts`）を満たすなら、`adminReadsEverything` が成り立つ」と読みます。`sorry` を本物の証明に置き換えるのは、人や AI の仕事です。

証明が書けた例が `lean/Tests/PermAcyclic.lean` にあります。「ロールの継承は循環しない」（`NoRoleCycle`）から、Lean 標準の言葉で「親をどれだけたどっても自分には戻らない」を示します。`sorry` はありません。

```lean
theorem role_inherit_acyclic {α : Type} [DecidableEq α] (m : PermInst α)
    (hu : ∀ a, a ∈ m.univ) (h : m.NoRoleCycle) :
    ∀ r, m.Role r = true → ¬ Relation.TransGen (fun x y => m.parent x y = true) r r := by
  intro r hr hcyc
  apply h
  exact ⟨r, hu r, hr, (Rel.closure_iff_transGen_of_univ m.univ m.parent hu r r).2 hcyc⟩
```

```text
$ lake env lean Tests/PermAcyclic.lean
（何も出ず、終了コード 0。Lean が証明を受け入れた）
```

**気をつけること**: 反例が出た表明は、定理にしません（偽の文を定理にしても証明できないからです）。反例のほうを、`example` として書き出します（[Lean への書き出し](#export)）。また、前提（`invariant` など）が矛盾していると、Lean ではどんな定理でも証明できてしまいます。書き出す前に、uso800 の「空振り」の警告（`E0331`・[空振り](03-checking.md#vacuous)）がないか確かめてください。

**詳しくは**: [有界の検査](03-checking.md#bounded)、[反例](01-basics.md#counterexample)、[Lean 4 との組み合わせ（1 章）](../../spec/lean4.md#1-ねらい)

---

<a id="lean"></a>

## Lean 4

> **一言で**: 証明を書いて、機械に正しさを確かめさせる道具（定理証明支援系）です。プログラミング言語でもあります。

**たとえ**: 厳しい採点者です。答案（証明）の 1 行ずつを、ごく小さな採点基準（カーネル）だけで確かめます。基準を通れば合格で、1 行でも飛ばせば不合格です。

uso800 と Lean は、得意なことが違います。

| | uso800 | Lean 4 |
|---|---|---|
| 何をするか | 嘘（反例）を見つける | 嘘がないことを証明する |
| 調べる広さ | 有界（スコープとステップ数まで） | 無界 |
| 手間 | 自動。数秒で答えが出る | 証明を書く（人か AI） |
| 確かさ | 反例は評価器で検算する。「反例なし」はソルバーと変換を信じる | カーネルが証明を検査する |

```mermaid
flowchart LR
  uso["uso800"]
  uso --> ex["書き出し<br/>uso800 lean"]
  uso --> cmd["#uso800 コマンド<br/>Lean の中から uso800 を呼ぶ"]
  uso --> cert["証明書の検査器<br/>lean/certcheck"]
  ex --> lean["Lean 4<br/>カーネルが検査"]
  cmd --> lean
  cert --> lean
```

**uso800 では**: Lean との付き合い方は 3 つあります。

1. **書き出し**: 仕様と反例を Lean のコードにします（[Lean への書き出し](#export)）
2. **`#uso800` コマンド**: Lean のファイルの中から uso800 を呼びます。たとえば `#uso800 check "examples/perm.uso"` と書くと、Lean がファイルを読むたびに uso800 が動き、結果が Lean のメッセージとして出ます
3. **証明書**: 「反例なし」の裏づけを、Lean の検査器で確かめます（[証明書](#certificate)）

つなぎ方は、外部のコマンドを呼び出す方法だけです（他言語の関数を直接呼ぶ FFI は使いません）。つまり、外部のコマンドを呼ぶだけで、Lean の内部には入り込みません。Lean は標準の部品（core と Std）だけを使い、巨大な数学ライブラリ（Mathlib）は使いません。版は `lean/lean-toolchain` に書かれた 4.36.0 です。

```text
$ lean --version
Lean (version 4.36.0, x86_64-unknown-linux-gnu, commit 611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9, Release)
```

Lean のファイルは `lean/`（Lake というビルドの道具のパッケージ）に置いてあります。共通の定義は `lean/Uso800/Rel.lean`（関係の演算）・`Int.lean`（整数）・`Lasso.lean`（時間）などです。

**気をつけること**: Lean が受け入れるのは、書かれた文を「本当に」証明したときだけです。ただし `sorry`（穴）や `native_decide`（Lean のコンパイラを信じる検査）が混ざっていると、その分は信頼が弱くなります（[信頼の根](#trust-root)）。

**詳しくは**: [Lean 4 の調査](../../research/08-lean4-ecosystem.md)、[uso800 と Lean 4 の組み合わせ](../../spec/lean4.md)、[定理と証明](#theorem)

---

<a id="export"></a>

## Lean への書き出し（`uso800 lean`）

> **一言で**: 仕様（`.uso`）と、見つかった反例・例を、Lean 4 のコードにして書き出すコマンドです。

**たとえ**: 設計図の翻訳です。日本語の設計図（仕様）を、証明の専門家が読める言語に訳して渡します。訳した図面には、「この図面は〇〇のスコープで調べました」という注記と、「もとの図面の指紋（sha256）」が付きます。

```mermaid
flowchart LR
  uso["perm.uso<br/>正本"] --> cmd["uso800 lean"]
  cmd --> lean["Perm.lean<br/>書き出したコード"]
  lean --> s["structure<br/>インスタンスの型"]
  lean --> f["def<br/>構造の制約・invariant・表明"]
  lean --> t["theorem ... := by sorry<br/>無界の主張（証明はこれから）"]
  lean --> c["def cex_...<br/>example := by decide<br/>見つかった反例"]
```

**uso800 では**: 書き方は次のとおりです。Lean が入っていなくても、コードを書き出すだけなら動きます。

```text
uso800 lean <file.uso> [--out DIR] [--module NAME] [--no-results] [--plain]
```

`--out DIR` を付けると、モジュールの階層に沿ってファイルを作ります。次の `counter_wrap.uso` は、この章の下の[BitVec](#bitvec)の項と同じ仕様です。

```uso
option overflow = wrap
sig Counter { n: one Int }

assert PlusOneBigger {
  all c: Counter | plus[c.n, 1] > c.n
}

check PlusOneBigger for 3 but 4 bits
```

```text
$ uso800 lean counter_wrap.uso --out out --module Examples.Counter
嘘八百を Lean に書き出しました: out/Examples/Counter.lean
  定理 0 個（sorry つき）・反例と例 1 個（decide で検算）・反例ありで定理にしなかったもの 1 個
```

`examples/perm.uso` を書き出すと、次のような部品が並びます（長いので一部を抜き出しています）。

```lean
structure PermInst (α : Type) where
  /-- 宇宙（有限の原子のリスト）。量化子はすべてこれで縛る。 -/
  univ : List α
  /-- sig `Perm` -/
  Perm : α → Bool
  ……
  /-- フィールド `Role.grants` -/
  grants : α → α → Bool
  ……

/-- invariant `NoRoleCycle` -/
def NoRoleCycle {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ¬ (∃ r ∈ m.univ, m.Role r = true ∧ ((Rel.closure m.univ m.parent r r) = true))
```

- 原子は型 `α` の値です。sig は「原子 → 真偽」、フィールドは「原子 → 原子 → 真偽」の関数です
- 量化子は、有限の宇宙 `m.univ` の中だけを動きます（有限であることは、Alloy 系の意味に合わせています）
- 推移閉包は `Rel.closure`（`lean/Uso800/Rel.lean`）です。宇宙の大きさだけ繰り返して正確に求めます

反例が見つかった表明は、定理にしません。代わりに、反例そのものを具体的な値にして、`decide`（計算して確かめる）で検算する `example` にします。

```lean
def cex_StaffCannotReadSecret : PermInst (Fin 17) where
  univ := List.finRange 17
  Perm := fun a => [0, 1, 2, 3].contains a.val
  ……
  roles := fun a0 a1 => [(8, 4), (8, 5), (9, 5), (10, 4)].contains (a0.val, a1.val)
  ……

/-- Lean のカーネルでも検査する（`decide`）。 -/
example : cex_StaffCannotReadSecret.facts ∧ ¬ cex_StaffCannotReadSecret.StaffCannotReadSecret := by
  decide
```

「`facts`（仕様の制約）を満たし、表明は満たさないインスタンス」を、Lean のカーネルが計算で確かめます。実際に、整数の反例（[BitVec](#bitvec) の例）を書き出して `lake env lean` に通すと、何も出ずに通ります。

`--no-results` を付けると、uso800 の事前検査の結果（有界）を注釈に書かず、定義と定理の文だけを出します。MCP からは `lean_export` ツールで同じことができます。

**気をつけること**:
- 書き出したファイルは、**直接編集しません**（正本は `.uso`）。
- 定理の注釈には、「スコープの外は調べていません」と、`.uso` の sha256 が書かれます。
- `lean/Examples/*.lean` は `examples/*.uso` から生成したもので、書き出しを変えたら作り直します。
- 書き出せない形（Lean に直せない式）は、`E06xx`（たとえば `E0601`）の診断で断ります（[診断の帯](05-internals.md#parse)）。
- 時相の仕様（`order.uso` など）は、ラッソの上で書き出されます（[ラッソ](04-temporal.md#lasso)）。

**詳しくは**: [lean4.md の 10 章（書き出しの形）](../../spec/lean4.md#10-round-12-の実装l1-仕様の書き出しl2-反例の書き出し)、[MCP と CLI](../../spec/mcp-cli.md)、[BitVec](#bitvec)

---

<a id="bitvec"></a>

## BitVec（整数をビット幅つきで書き出す）

> **一言で**: 整数を、決まった桁数のビットの並びで表す Lean の型です。uso800 の「`N bits` の整数」と同じ意味で書き出すために使います。

**たとえ**: 走行距離計です。ビットが 4 つしかない整数は、7（`0111`）の次に 8 を表せません。次の `1000` は負の数（-8）になってしまいます。9999 の次が 0000 に戻る車のメーターと同じで、決まった桁を超えると、桁あふれします。

4 ビットの整数は、先頭のビットが 1 なら負の数、という表し方（2 の補数）で -8〜7 を持ちます。

| 値 | 4 ビット |
|---|---|
| 7 | `0111` |
| 1 | `0001` |
| 0 | `0000` |
| -1 | `1111` |
| -8 | `1000` |

`7 + 1` を 4 ビットで計算すると `1000` で、これは -8 です。桁あふれで、符号が変わってしまいます。

```mermaid
flowchart LR
  v7["7<br/>0111"] -- "+ 1" --> v8["桁あふれ"]
  v8 -- "wrap<br/>巻き戻す" --> m8["-8<br/>1000"]
  v8 -- "reject（既定）<br/>未定義にする" --> undef["値なし<br/>解に数えない"]
```

**uso800 では**: 同じ表明でも、桁あふれの扱いで答えが変わります。

```uso
sig Counter { n: one Int }

assert PlusOneBigger {
  all c: Counter | plus[c.n, 1] > c.n
}

check PlusOneBigger for 3 but 4 bits
```

```text
$ uso800 check counter.uso --plain
# check PlusOneBigger
反例なし（スコープ: Counter 3, 4 bits）
  矛盾の原因(must): assert PlusOneBigger（counter.uso:4）
  注意: 整数は 4 bits（-8〜7）で調べています。桁あふれするインスタンスは数えていません（桁あふれした式は、真でも偽でもない扱いです）。0 での除算・剰余も同じ扱いです。巻き戻したいときは `option overflow = wrap`
```

先頭に `option overflow = wrap` を足すと（`counter_wrap.uso`）、`7 + 1` が -8 に巻き戻るので、反例が出ます。反例が出たので、終了コードは 1 です。

```text
$ uso800 check counter_wrap.uso --plain
# check PlusOneBigger
違反: PlusOneBigger
  スコープ: Counter 3, 4 bits（有界の検査）

  原子:
    Counter  C0
    Int      7
  関係:
    n  C0 -> 7

  c = C0 のとき PlusOneBigger が成り立ちません
  （counter_wrap.uso:5  all c: Counter | plus[c.n, 1] > c.n）
  注意: 整数は 4 bits（-8〜7）で調べています。桁あふれは巻き戻します（`option overflow = wrap`）。0 での除算・剰余は未定義として、桁あふれと同じく数えません
```

Lean への書き出しでは、整数を `BitVec N`（`N` ビット）で表します。値がないこと（桁あふれ・0 での割り算）を表せるように、実際の型は `Option (BitVec N)` です。

```lean
structure CounterInst (α : Type) (N : Nat) where
  univ : List α
  Counter : α → Bool
  n : α → BitVec N → Bool
```

整数の足し算は `IV.plus` で、最初の引数が桁あふれの扱いです（`true` なら未定義にする reject、`false` なら巻き戻す wrap）。書き出した反例は、4 ビットの具体値で書かれます。

```lean
def cex_PlusOneBigger : CounterInst (Fin 1) 4 where
  univ := List.finRange 1
  Counter := fun a => [0].contains a.val
  n := fun a0 a1 => ([(0, (7 : Int))] : List (Nat × Int)).contains (a0.val, a1.toInt)

example : cex_PlusOneBigger.facts ∧ ¬ cex_PlusOneBigger.PlusOneBigger := by
  decide
```

**気をつけること**:
- 定理のほうは、幅 `N` を引数にした「すべての幅で成り立つ」という文になります（`(N : Nat) (hN : 1 ≤ N)`）。uso800 が調べたのは 4 ビットなど、書かれた幅だけなので、幅によって真偽が変わる主張は、定理にすると偽になることがあります。注釈に、調べた幅が書かれます。
- 桁あふれがありうる表明の定理は、結論が `¬ m.PlusOneBigger_neg` の形になります。桁あふれしたインスタンスは数えない、という uso800 の意味に合わせた形です。

**詳しくは**: [ビット幅と桁あふれ](03-checking.md#bits)、[lean4.md の 11 章（整数の書き出し）](../../spec/lean4.md#11-整数の書き出しround-13)

---

<a id="lrat"></a>

## LRAT

> **一言で**: SAT ソルバーが「解がない」と答えるときの、検算用の証明です。どの節を使えば矛盾が出るかのヒントが付いているので、機械がすばやく確かめられます。

**たとえ**: 数学の証明にある「この式は、1 行目と 2 行目と 3 行目から出る」という出典の注記です。注記があれば、読む側は全部を探し直さず、示された行だけを見れば確かめられます。

小さな例です。次の CNF（[CNF](05-internals.md#cnf)）を考えます。

```text
p cnf 2 3
1 0        節 1: a
-1 2 0     節 2: ¬a または b
-2 0       節 3: ¬b
```

`a` は真と決まり、すると節 2 で `b` も真と決まり、節 3（`b` は偽）と食い違います。この食い違いを、LRAT では次の 1 行で書きます。

```text
4 0 1 2 3 0
```

読み方は「新しい節 4 は空節（文字がない = 矛盾そのもの）で、節 1・2・3 を順に使えば出る」です。1 つ目の `4` が新しい節の番号、続く `0` までが文字（なし）、その後が使う節の番号、最後の `0` が行の終わりです。

```mermaid
flowchart LR
  c1["節 1<br/>a"] --> p["単位伝播<br/>a は真"]
  c2["節 2<br/>¬a または b"] --> p2["b は真"]
  p --> p2
  c3["節 3<br/>¬b"] --> x["b が偽で食い違い<br/>= 空節 4"]
  p2 --> x
```

**uso800 では**: Lean の検査器（`lean/certcheck` をビルドしてできる `uso800-lrat-check`）に、CNF と証明を渡せます。

```text
$ uso800-lrat-check tiny.cnf tiny.lrat
{"status":"checked","variables":2,"clauses":3,"lrat_steps":1}
```

ヒントを間違えると（`4 0 1 3 0` と、節 2 を飛ばすと）、検査器は受け入れません。

```text
$ uso800-lrat-check tiny.cnf bad.lrat
{"status":"failed","reason":"LRAT 検査器が証明を受理しませんでした","variables":2,"clauses":3,"lrat_steps":1}
```

本物の証明は、CaDiCaL が書きます。下の[証明書](#certificate)の `small.uso`（CNF 106 変数・414 節）では、証明は 41 行でした。最後の行が空節です。

```text
415 1 0 87 134 61 242 243 155 0
416 -4 0 415 5 0
……
455 0 448 450 414 0
```

元の節は 1〜414 番なので、新しい節は 415 番から始まります。

LRAT を出せるのは CaDiCaL だけです（BatSat は出せません）。Lean 側の検査器は、Lean に入っている `Std.Tactic.BVDecide.LRAT.check` です。「`check` が真なら、その CNF は充足不能」という定理（`check_sound`）が証明済みです。

**気をつけること**: LRAT が確かめるのは「この CNF が解なし」までです。仕様を CNF にする翻訳が正しいかは、別の話です（[信頼の根](#trust-root)）。

**詳しくは**: [証明書の調査（形式の比較）](../../research/10-certified-results.md)、[certificate.md の 6 章](../../spec/certificate.md)、[SAT ソルバー](05-internals.md#sat-solver)

---

<a id="certificate"></a>

## 証明書（`--certify`）

> **一言で**: 「反例なし」「例なし」の答えに、ソルバーの「解なし」を裏づける証明（証明書）を付けるオプションです。

**たとえ**: 領収書です。店員が「合計 1000 円です」と言うだけでなく、レシートを出します。レシートがあれば、あとで別の人が計算し直せます。

```mermaid
flowchart TB
  unsat["SAT ソルバーが<br/>解なしと答えた"]
  unsat --> p["CaDiCaL が<br/>LRAT の証明を書く"]
  unsat --> rec["同じ式から CNF を<br/>作り直す"]
  p --> chk1["Lean の検査器が<br/>LRAT を検査"]
  rec --> chk2["Lean が回路から<br/>CNF を別の実装で作り直して照合<br/>変換の検算"]
  chk1 --> ok{"両方通った?"}
  chk2 --> ok
  ok -- "はい" --> checked["checked"]
  ok -- "拒否" --> failed["failed（終了コード 70）"]
  ok -- "検査器がない・大きすぎる" --> skipped["skipped（理由つき）"]
```

**uso800 では**: `check` と `run` に `--certify` を付けます（`test` では使えません）。証明を出すのは CaDiCaL なので、CaDiCaL つきのビルド（`cargo build --features cadical`）が要ります。例に使う `small.uso` は、`next` をたどって自分に戻る `Node` がない（`Acyclic`）なら、`next` で自分自身を指す `Node` もない、という仕様です。

```uso
sig Node { next: set Node }

invariant Acyclic { no n: Node | n in n >> ^next }

assert NoSelfLoop {
  no n: Node | n in n >> next
}
check NoSelfLoop for 3
```

```text
$ uso800 check small.uso --certify --plain
# check NoSelfLoop
反例なし（スコープ: Node 3）
  矛盾の原因(must): invariant Acyclic（small.uso:3）、assert NoSelfLoop（small.uso:6）
証明書: checked（native、CNF 1 件、106 変数・414 節。cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査。変換の検算: 回路から作り直した CNF との一致 1/1 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Node 3 の有界の検査）
```

`--plain` なしでは、次のように出ます。

```text
$ uso800 check small.uso --certify
# check NoSelfLoop
-u0 嘘は見つかりませんでした（Node 3 のスコープで）
  矛盾の原因: invariant Acyclic（small.uso:3）、assert NoSelfLoop（small.uso:6）
  証明書つき！ 「この CNF は充足不能」をLean の検査器で確かめました（CNF 1 件: 106 変数・414 節）
    cadical 3.0.1 の LRAT 証明を Lean 4.36.0 Std.Tactic.BVDecide.LRAT.check が検査
    しかも CNF が回路の Tseitin 変換と一致することも、別の実装（Lean）で確かめました（1/1 件）
  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: Node 3 の有界の検査）
```

確かめているのは、次の 2 つです。

1. ソルバーに渡した CNF が、本当に解なしであること（LRAT を Lean の検査器が受け入れた）
2. その CNF が、回路から別の実装（Lean で書き直した [Tseitin 変換](05-internals.md#tseitin)）で作り直した CNF と一致すること（変換の検算）

`status` は 3 種類です。LRAT と変換の検算の**両方**が通ったときだけ `checked` です。

| `status` | 意味 | 終了コード |
|---|---|---|
| `checked` | すべての CNF が検査を通った | 結果のまま |
| `failed` | 検査器が拒否した | 70（内部エラーと同じ） |
| `skipped` | 検査できなかった（理由つき。検査器が見つからない、CNF が大きすぎるなど）。「反例なし」の答えは変わらない | 結果のまま |

検査器にわざと間違った証明を渡して拒否させると（環境変数 `USO800_LRAT_CHECK` で検査器を差し替えます）、次のようになります。

```text
$ uso800 check small.uso --certify --plain
# check NoSelfLoop
反例なし（スコープ: Node 3）
  矛盾の原因(must): invariant Acyclic（small.uso:3）、assert NoSelfLoop（small.uso:6）
証明書: failed（LRAT 検査器が証明を受理しませんでした）
  この「反例なし」は証明で裏づけられていません
```

結果 JSON には、最上位に `certificate` が付きます。次は `--certify=kernel --json` の結果から抜き出したもので、`……` の行は略した所です。

```json
"certificate": {
  "status": "checked",
  "format": "lrat",
  "mode": "kernel",
  "solver": "cadical 3.0.1",
  "checker": "Lean 4.36.0 カーネル（decide +kernel）。検査器 lean/certcheck/Uso800Cert/Kernel.lean",
  "checks": [
    {
      "status": "checked",
      "variables": 106,
      "clauses": 414,
      "lrat_steps": 41,
      ……
      "translation": {
        "status": "checked",
        "expected_clauses": 414,
        ……
      },
      "kernel": {
        "axioms": [
          "propext",
          "Classical.choice",
          "Quot.sound"
        ],
        ……
      }
    }
  ],
  "trust": {
    "verified": ……,
    "assumed": [
      "仕様から回路（Circuit-IR）への翻訳（型検査・スコープ確定・Rel-IR・回路の構築・ハッシュコンシング）の正しさ。確かめていない",
      ……
    ]
  }
}
```

`trust` は、確かめたことと、信じていることを書いた欄で、**必ず付きます**。

`--certify` だけを付けた場合（`native` といい、既定です）は、LRAT の検査を Lean のコンパイラで動かします。`--certify=kernel` を付けると、コンパイラを使わず、Lean のカーネルの評価だけで行います（`decide +kernel`）。その代わり遅く、メモリも使うので、小さい CNF 向けです。

```text
$ uso800 check small.uso --certify=kernel --plain
# check NoSelfLoop
反例なし（スコープ: Node 3）
  矛盾の原因(must): invariant Acyclic（small.uso:3）、assert NoSelfLoop（small.uso:6）
証明書: checked（kernel、CNF 1 件、106 変数・414 節。cadical 3.0.1 の LRAT 証明を Lean 4.36.0 カーネル（decide +kernel）。検査器 lean/certcheck/Uso800Cert/Kernel.lean が検査。変換の検算: 回路から作り直した CNF との一致 1/1 件）
```

大きすぎるものは、既定で（節が 3000 個、LRAT が 800 行を超えると）`skipped` になります。

```text
$ uso800 check examples/order.uso --cmd 0 --certify=kernel --plain
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
  矛盾の原因(must): 遷移（action と stuttering）（examples/order.uso:17）、assert ShippedIsFinal（examples/order.uso:40）
証明書: skipped（カーネルの検査には大きすぎます（13495 節・LRAT 3590 行。上限は 3000 節・800 行）。環境変数 USO800_KERNEL_MAX_CLAUSES・USO800_KERNEL_MAX_STEPS で上限を変えられます（0 は無制限）。--certify（native）なら確かめられます）
```

`--certify-dir DIR` を付けると、`cmd0-0.cnf`（CNF）・`.lrat`（証明）・`.circuit`（回路）が `DIR` に残ります。`--certify=kernel` なら、Lean のファイル `.kernel.lean` も残ります。あとから自分で検査し直せます。

**気をつけること**:
- 決まったこと: 証明書の仕様の文書（`certificate.md`）は、冒頭に「すべて [案]」と書かれたままです。そのうち、`--certify` の形・JSON の `certificate`・大きさの上限と `skipped`・変換の検算を常に動かすことは、[決定] になっています。
- ブラウザ（WASM）の証明書: 見送りました（[案]のままです）。BatSat がヒントつきの証明を出せず、ブラウザでは Lean も動かないためです。
- 証明書の対象外のもの: `test` ブロック・`example` の UNSAT、`--next` の「これで全部」の判定、矛盾の原因（unsat core）の正しさです。確かめるのは「CNF が解なし」までで、有界の検査であることは変わりません（[信頼の根](#trust-root)）。

記録の番号（`docs/decisions.md` の r14-008・r15-003・r15-004）は、詳しくはの先で読めます。

**詳しくは**: [certificate.md](../../spec/certificate.md)、[証明書の調査](../../research/10-certified-results.md)、[LRAT](#lrat)、[信頼の根](#trust-root)

---

<a id="trust-root"></a>

## 信頼の根（trust root）

> **一言で**: 「これだけは疑わずに信じる」と決めた部品の集まりです。結果を信じることは、この部品を信じることと同じです。

**たとえ**: 家計簿の監査です。税理士がレシートと帳簿を突き合わせても、「税理士が正直であること」と「電卓が壊れていないこと」までは、疑いきれません。疑いのもとを減らすほど、信じる部品は小さくなります。

uso800 の「反例なし」は、次の 3 つの部品を信じています。

1. 翻訳（型検査・スコープ確定・Rel-IR・回路）
2. CNF への変換（Tseitin）
3. SAT ソルバーの答え（CNF は解なし）

```mermaid
flowchart TB
  spec["仕様"] --> tr["1. 翻訳<br/>型検査・スコープ確定・Rel-IR・回路"]
  tr --> cv["2. CNF への変換<br/>Tseitin"]
  cv --> sv["3. SAT ソルバーの答え<br/>CNF は解なし"]
  sv -- "LRAT を Lean が検査" --> v1["確かめた"]
  cv -- "回路から Lean が作り直して照合" --> v2["確かめた（検算）"]
  tr -. "確かめていない" .-> a["信じている"]
```

`--certify` は、2 と 3 を確かめます。1 は確かめません。

| | 証明書なし | `--certify`（`checked`） |
|---|---|---|
| SAT ソルバー | 信じる | 確かめた（LRAT を Lean が検査） |
| CNF への変換 | 信じる | 確かめた（別の実装との照合。証明ではなく検算） |
| 仕様から回路への翻訳 | 信じる | **信じる**（評価器による反例の検算と、Alloy との差分テストで守っている） |

**uso800 では**: 証明書つきの結果にも、まだ信じているものがあります。`trust.assumed` と同じ内容で、主なものは次のとおりです。

- 仕様から回路への翻訳（型検査・スコープ確定・Rel-IR・ハッシュコンシングを含む）が正しいこと
- 回路の書き出し（`cert_export`）が、回路を忠実に写していること
- 変換の検算の検査器（`lean/certcheck/CnfCheck.lean`、約 230 行）の正しさです。これは Lean の**コンパイラ**で動かしていて、証明はしていません
- `native`（既定）では、Lean のコンパイラも信じます（検査を機械語にして動かすためで、`native_decide` と同じ種類の信頼です）
- `--certify=kernel` では、コンパイラを信じません。信じるのは、Lean の**カーネル**と、`Sat`・`litVal`（CNF の意味の定義で、10 行弱）と、定理 `sound` の主張だけです
- 有界であることです。スコープ（`bounds`）より大きいインスタンスは、調べていません

反例のほうの信頼の根は、別です。反例は評価器で検算していて（[評価器と検算](05-internals.md#evaluator)）、その評価器を信じます。書き出した反例の `decide` は、Lean のカーネルが検算します（[Lean への書き出し](#export)）。

`--certify=kernel` では、定理が使った公理（証明の出発点の約束）を、Lean が出す `#print axioms` で読みます。Lean 標準の 3 つ（`propext`・`Classical.choice`・`Quot.sound`）以外が 1 つでも混ざると、uso800 は失敗にします。

**気をつけること**: 「証明書がある」は「仕様が正しい」ではありません。「仕様から作った CNF に解がない」ことだけを裏づけます。仕様自体が思ったとおりに書けているかは、反例と例を見て、人が判断します。

**詳しくは**: [certificate.md の 8 章（信頼の根と限界）](../../spec/certificate.md#8-信頼の根と限界正直に)、[certificate.md の 9 章（カーネルだけの検査）](../../spec/certificate.md#9-カーネルだけで確かめる検査--certifykernelround-15)、[証明書](#certificate)、[変換の流れ](05-internals.md#pipeline)

---

[用語集の目次へ戻る](README.md) ・ [← 前: しくみ（内部）の用語](05-internals.md) ・ [次: 実装との突き合わせの用語 →](07-conformance.md)
