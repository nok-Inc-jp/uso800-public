# uso800 と Lean 4 の組み合わせ 草案（Round 12）

状態: 設計の記録と、実装の記録です。1〜9 章は Round 12 の設計の草案で、実装に合わせて書き直してあります（実装がない部分は「**未実装**（[案] のまま）」と書きました）。10 章以降は、実装した内容の記録です。以下の細部は、断りがなければ **[案]** の扱いです（2026-11-30: 実装に合わせて直した。以前は「この文書の項目はすべて [案]」）。実装と食い違ったときは実装が正で、仕様書は [docs/manual/08-lean-certificate.md](../manual/08-lean-certificate.md) です。

根拠の調査は次の3つです。

- [research/08-lean4-ecosystem.md](../research/08-lean4-ecosystem.md)：Lean 4 の道具立て
- [research/09-spec-impl-conformance.md](../research/09-spec-impl-conformance.md)：有界検査と定理証明の組み合わせ方と、実装とのずれの見つけ方の先行事例
- [research/10-certified-results.md](../research/10-certified-results.md)：「反例なし」を Lean 4 で確かめる方法

## 1. ねらい

uso800 と Lean 4 は得意なことが違います。

| | uso800 | Lean 4 |
|---|---|---|
| 何をするか | 嘘（反例）を見つける | 嘘がないことを証明する |
| 範囲 | 有界（スコープとステップ数まで） | 無界 |
| 手間 | 自動。数秒で答えが出る | 証明を書く（人か AI） |
| 確かさ | 反例は評価器で検算する。「反例なし」はソルバーと変換を信じる | カーネルが証明を検査する |

この2つに**実装**を加えた3つを、同じ仕様でつなぎます。

```
                       仕様（.uso）
        ┌────────────────┼────────────────┐
  ① 有界で反例探し    ② Lean で無界の証明     ③ 実装との突き合わせ
  uso800 check        theorem … := by …     テスト生成・トレース検査・差分テスト
  反例 → 仕様を直す    証明（人か AI）         ずれ → 実装か仕様を直す
        └──────── 反例は Lean の decide でも検査する ────────┘
```

「実装の矛盾」は次の3種類を指すと考えています。

1. **仕様そのものの矛盾**: 仕様どうしが食い違う、言いたいことが言えていない（いまの uso800 の役目）
2. **仕様と実装のずれ**: 実装が、仕様の許さない動きをする（③で見つける）
3. **有界の検査では見えない嘘**: 小さいスコープでは成り立つが、大きくすると崩れる（②で証明して潰す）

## 2. 先行事例から分かったこと（調査の要点）

- **Lean 4 には Isabelle の Nitpick に当たる有限モデル探索器がない**（08 の 1.7 節）。Nitpick は Alloy と同じ Kodkod を使い、証明の前に反例を探す道具で、uso800 はこの場所に入れる。近いものに Lean Disprove（2026）、Blaster の `#bmc`、Veil の `sat trace` があるが、関係論理と推移閉包を正確に扱うものはない
- **Lean の `bv_decide` は uso800 と同じ形**（CNF → CaDiCaL → LRAT 証明を Lean の中の検査器で確かめる）。CaDiCaL は FFI ではなく**別プロセス**で呼ぶ。Lean からつなぐなら、まず外部プロセスと JSON が現実的（Lean の FFI は公式に「不安定」とされている）
- **実装とのずれを実際に見つけているのは、証明よりテストと突き合わせ**。AWS Cedar は Lean のモデルと Rust の実装の差分テストで 21 件、証明で 4 件の不具合を見つけた（09 の 3.2 節）。TLA+ のトレース検証（実装のログを仕様に照らす）は、調べたすべての例でずれを見つけている。Alloy 系に同じ種類の道具はない
- **有界から無界へ進むときの壁は帰納的不変条件**。Ivy・Apalache・Veil は「帰納性の反例（CTI）」を見せて、人が不変条件を育てる
- **AI に証明を書かせると、性質を弱めて通す問題が出る**。仕様を固定する、`sorry` などを機械的に数える、前提が空でないかを確かめる、が対策になる（09 の 4.2 節）。uso800 の空振りの警告（E0331）と `diff_spec` がそのまま使える
- **「反例なし」を Lean で確かめる道は、半分まで見えている**。Lean の LRAT 検査器（`Std.Tactic.BVDecide.LRAT`）は外から使え、DIMACS と LRAT を Lean の定理にする lrat-catcher もある。ただし BatSat は証明を出さず、LRAT を出すには CaDiCaL が要る。また「関係論理 → CNF」の変換を機械検証した先例はない（10 章）

## 3. 部品の候補

L は Lean とつなぐ部品、I は実装とつなぐ部品です。

| 記号 | 部品 | 何をするか | Lean | 先例 |
|---|---|---|---|---|
| L1 | 仕様の書き出し | `.uso` を Lean の定義と定理の文にする。sig・フィールド → 関係、invariant・pred・assert → `Prop`、check → `theorem … := by sorry`。定理の注釈に「有界の事前検査: どの範囲で反例なし」を書く | 要る | Kelloy・Dynamite（Alloy → 証明器） |
| L2 | 反例の書き出し | 反例・例を有限の具体値として書き出し、`example : ¬ 表明 反例 := by decide` で Lean にも検査させる。uso800 の意味と Lean の意味が食い違えば、uso800 自身の誤りも見つかる | 要る | Lean Disprove |
| L3 | 帰納性の検査 | 「Inv を満たす**任意の**状態から1歩進むと Inv が崩れるか」を有界で調べ、崩れたら CTI を出す。Lean で帰納法の証明を書く前に、当たりをつける | 要らない | Ivy・Apalache・Veil |
| L4 | Lean から呼ぶ | Lake のパッケージ `Uso800`。`#uso800 check "perm.uso"` などのコマンドが `uso800` を別プロセスで呼び、結果 JSON を読み、反例を `decide` で検査する | 要る | `bv_decide`（CaDiCaL を別プロセス） |
| L5 | 「反例なし」の証明書 | UNSAT の CNF と LRAT 証明を出し、Lean の検査器で確かめる | 要る | `bv_decide`・lrat-catcher |
| I1 | テストの生成 | `run --next` の例やトレースを、実装のテストケース（JSON）として出す。対称性を除いた「本質的に違う」例を網羅できる | 要らない | Quint・Apalache の MBT |
| I2 | トレースの検査 | 実装のログ（JSON の状態の列）が仕様で許されるかを調べる。許されなければ、どの状態のどの action でずれたかを反例 JSON の形で返す | 要らない | TLA+ のトレース検証・CCF・PObserve |
| I3 | 差分テスト | L1 の定義を実行できる形でも書き出し、本番の実装と同じ入力で比べる | 要る | Cedar |
| I4 | 詳細化の証明 | Lean で書いた実装に抽象化関数 `abs : 実装の状態 → 仕様の状態` を付け、実装の1歩が仕様の1歩（か stuttering）になることを証明する。uso800 で有界に先に確かめる | 要る | IronFleet など |

実装の状態（2026-11-30）:

| 部品 | 状態 |
|---|---|
| L1・L2 | 実装済み（`uso800 lean`・MCP `lean_export`。10〜20 章） |
| L3 | 実装済み。ただし Lean の部品ではなく uso800 の `check inductive`（[grammar.md の 12 章](grammar.md)）。Lean には、`always P` の表明の帰納法の骨組みとして書き出す（12.5 節） |
| L4 | 実装済み（`#uso800`。14 章） |
| L5 | 実装済み（`--certify`。[certificate.md](certificate.md)） |
| I1・I2 | 実装済み（`uso800 testgen`・`uso800 trace`。[conformance.md](conformance.md)） |
| I3 | **未実装**（[案] のまま）。書き出した Lean の定義を実行して本番の実装と比べる道はない。リポジトリにある差分テスト `lean_difftest` は、uso800 の評価器と書き出した Lean の意味を突き合わせるもので、実装との差分テストではない |
| I4 | **未実装**（[案] のまま） |

## 4. Lean への書き出しの意味（L1・L2）

uso800 の意味（有限の原子、有界の整数、ラッソのトレース）と、Lean の意味（無界）の違いをはっきりさせます。ここを曖昧にすると「有界で通った」と「Lean で証明した」が混ざります。

| 論点 | 実装（10〜20 章） | 理由 |
|---|---|---|
| 原子 | 型引数 `α`（`DecidableEq`）。仕様ごとに `structure <名前>Inst (α : Type)` を作り、sig・フィールドを持たせる（整数を使う仕様は `(α : Type) (N : Nat)`。11 章） | 仕様をそのまま関係で書けて、変換が素直 |
| 有限であること | 構造体の `univ : List α`（有限の宇宙）を持たせ、**量化子をすべて `m.univ` で縛る**（`∀ x ∈ m.univ, …`）。`∀ x, x ∈ univ` のような前提は置かない。`--infinite` のように宇宙の有限性を外す書き出しは**未実装**（[案] のまま） | Alloy の意味は有限。「単射なら全射」のように有限でだけ成り立つ性質を、無限でも成り立つと誤って主張しないため |
| sig | `α → Bool`（`Prop` ではなく `Bool` の関数）。階層は「子は親に含まれる」「兄弟は互いに素」などの制約 `sigRules` に書く | 1つの型で全部の sig を扱え、`extends` の多重も書ける。`Bool` なので `decide` が速い |
| フィールド | n 項の関係 `α → α → Bool` など。型・多重度（`one`・`lone`・`some`・矢印の多重度）は `<field>Rules` に書く（`facts` に入る） | uso800 の構造の制約と1対1 |
| 関係の演算 | 関係は `Uso800.Rel` という型ではなく、**`Bool` の関数**（`Uso800.Rel` は名前空間）。結合・和・差・積・転置・上書きなどは、書き出しが `m.univ.any fun …`・`&&`・`||` で展開した式にする（ベータ簡約済みで読める）。ライブラリ `lean/Uso800/Rel.lean` にあるのは、結合 `Rel.comp`・道 `Rel.pow`・推移閉包 `Rel.closure`・反射推移閉包 `Rel.rclosure`・部分集合や列の列挙（`subsetFns`・`seqFns` など）だけ | 書き出しを短く、読みやすくする。推移閉包は、宇宙の大きさだけ「着く集まり」を繰り返して正確に求める（近似しない）。`Relation.TransGen` との同値の補題は 14 章 |
| 整数 | `N` ビットの有界の整数として `BitVec N`（桁あふれは uso800 と同じく「満たさない」。未定義は `IV N = Option (BitVec N)` の `none`）。幅 `N` は定理の引数。`Int`（無界）で書く `--int=unbounded` は**未実装**（[案] のまま） | 忠実な意味がまず正しい。`bv_decide` も使える |
| 文字列 | リテラルごとの原子（uso800 と同じ）。Round 14 で実装（13 章） | |
| 時相 | トレースを `Nat → …`（`var` の値の時刻から値）にし、遷移は action の選言と stuttering。`always` は ∀、`eventually` は ∃（Round 14: 「ずらした値の上の述語」で書く。12 章）。安全性の表明（`always P`）には、帰納法の骨組み（init → Inv、Inv ∧ 1歩 → Inv'、本体は帰納法で閉じる）も出す。時相のライブラリは `lean/Uso800/Lasso.lean`・`Past.lean`（`Uso800.Temporal` という名前のファイルはない） | uso800 のラッソは有界の近似。Lean では無限のトレースで書くのが本来の意味 |
| 反例（L2） | 原子を `Fin n` にした具体的な `Inst`。関係は `decide` できる形（`Bool` の値、組のリストの `contains`）で書く | Lean のカーネルだけで反例を確かめられる |
| Mathlib | 使わない（Lean の core と Std だけ） | Mathlib は大きく、Lean の版に合わせた追従も重い。`Set`・`Fintype` なしでも上の書き方で足りる |

例（`examples/perm.uso` を `uso800 lean examples/perm.uso --no-results` で書き出したものの抜粋。2026-11-30 に動かして貼り直した）:

```lean
import Uso800.Rel
open Uso800

structure PermInst (α : Type) where
  /-- 宇宙（有限の原子のリスト）。量化子はすべてこれで縛る。 -/
  univ : List α
  /-- sig `Perm` -/
  Perm : α → Bool
  Role : α → Bool
  …
  /-- フィールド `Role.grants` -/
  grants : α → α → Bool
  …

namespace PermInst

/-- 関数 `effective` -/
def effective {α : Type} [DecidableEq α] (m : PermInst α) (r : α → Bool) : α → Bool :=
  fun t15 => (m.univ.any fun t16 => (m.univ.any fun t17 => r t17 && (Rel.rclosure m.univ m.parent t17 t16)) && m.grants t16 t15)

/-- 述語 `canRead` -/
def canRead {α : Type} [DecidableEq α] (m : PermInst α) (u : α → Bool) (d : α) : Prop :=
  ∃ t20 ∈ m.univ, (m.perms u t20 && m.readable d t20) = true
instance … : Decidable (m.canRead u d) := by unfold canRead; infer_instance

/-- invariant `NoRoleCycle` -/
def NoRoleCycle {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  ¬ (∃ r ∈ m.univ, m.Role r = true ∧ ((Rel.closure m.univ m.parent r r) = true))

/-- 仕様の制約すべて（構造の制約と invariant） -/
def facts {α : Type} [DecidableEq α] (m : PermInst α) : Prop :=
  m.structural ∧ m.NoRoleCycle ∧ m.AdminHasAll ∧ m.SecretNeedsPerm
end PermInst

namespace PermInst.thm
/-- test `adminReadsEverything`（is theorem）。… -/
theorem adminReadsEverything {α : Type} [DecidableEq α] (m : PermInst α) (h : m.facts) :
    m.adminReadsEverything := by
  sorry
end PermInst.thm

/-- uso800: `check StaffCannotReadSecret` for Perm 4, Role 4, … が見つけた反例（有界の検査）。… -/
def cex_StaffCannotReadSecret : PermInst (Fin 17) where
  univ := List.finRange 17
  Perm := fun a => [0, 1, 2, 3].contains a.val
  …
  grants := fun a0 a1 => [(4, 1), (4, 2), (4, 3), (5, 0), …].contains (a0.val, a1.val)
  …
/-- Lean のカーネルでも検査する（`decide`）。 -/
example : cex_StaffCannotReadSecret.facts ∧ ¬ cex_StaffCannotReadSecret.StaffCannotReadSecret := by
  decide
```

反例があることが分かっている表明は、`theorem` ではなく、L2 の反例の `example`（否定が成り立つ）として書き出します。具体値の `cex` で `decide` が通るよう、関係はすべて `Bool` の値の表（決定可能な形）です。

## 5. 信頼の根を結果に書く

いまも「どこまで調べたか」を必ず出しています（CLAUDE.md）。Lean とつなぐと「何を信じた結果か」も分かれるので、結果 JSON と Lean の注釈に書きます。

| 結果 | 何を信じるか | 結果 JSON の印 |
|---|---|---|
| 反例あり（評価器で検算） | uso800 の評価器 | 印は付けない（検算は毎回行う） |
| 反例あり（Lean でも検査） | Lean のカーネル | 結果 JSON には印がない。`uso800 lean` が `example … := by decide` を書き出し、Lean が検査する |
| 反例なし（有界） | ソルバーと変換 | 印は付けない（結果に「どこまで調べたか」だけが出る） |
| 反例なし（LRAT を Lean で検査、L5） | 翻訳（CNF より前）だけ | `--certify` を付けたときの `certificate.trust`（[certificate.md](certificate.md)） |
| Lean で証明した（無界） | Lean のカーネル | Lean の側（uso800 の結果ではない） |

草案には、結果 JSON に `checked_by: ["evaluator", "lean"]` や `trust: "solver"` を書く案がありましたが、**未実装**（[案] のまま）です。結果 JSON にあるのは、`--certify` を付けたときの `certificate.trust` だけです（2026-11-30: 実装に合わせて直した。以前は表の 3 列目に `checked_by`・`trust: "solver"`・`trust: "translation"` を書いていた）。

## 6. AI が性質を弱めて通すのを防ぐ

- 書き出した `theorem` の文は uso800 が作り、文のハッシュを Lean の注釈と結果 JSON に残す。Lean の側で文が変わったら（弱められたら）`diff_spec` と同じように「人の承認が要る」印を付ける。**未実装**（[案] のまま）。実装にあるのは、注釈に `.uso` ファイル全体の sha256 を残すことだけ（定理の文ごとのハッシュ・結果 JSON への記録・承認の印はない）
- Lean のファイルの `sorry`・`axiom`・`native_decide`（コンパイラを信じる）の数を数えて報告する。**未実装**（[案] のまま）。いまは、`lake env lean` の `declaration uses sorry` の警告と `#print axioms` を人が見る。`uso800 lean` の `--out` の完了の表示と MCP の `stats` に出るのは、書き出した `theorem` の数（`sorry` つき）・`example` の数・反例ありで定理にしなかった数だけ
- 結果つきで書き出すときに、前提が矛盾していないか（空振り E0331）を調べる。矛盾していれば `E0610` の警告を出し、定理の注釈にも書く（書き出しは止めない。`--no-results` では調べない）。前提が矛盾していると、Lean でもどんな定理も証明できてしまう（2026-11-30: 実装に合わせて直した。以前は「書き出す前に必ず調べる」）

## 7. 配り方

| 置き場 | 中身 |
|---|---|
| `crates/uso800-lean`（新しい crate） | L1・L2 の書き出し（`Model` と結果 JSON から Lean のコードを作る） |
| CLI | `uso800 lean <file.uso> [--out DIR] [--module NAME] [--no-results] [--plain]`、`uso800 trace <file.uso> <log.json>`（I2） |
| MCP | `lean_export`（15.4 節。ファイルへの保存はしない）、`trace_check`（I2） |
| `lean/`（このリポジトリの中の Lake パッケージ `Uso800`） | `Uso800.Rel`・`Uso800.Int`・`Uso800.Lasso`・`Uso800.Past`・`Uso800.RelLemmas`（意味のライブラリと補題。`Uso800.Temporal` という名前はない）、`Uso800.Command`（`#uso800`。L4）。`uso800` のバイナリは、`set_option`・環境変数・`lean` の隣・PATH の順に探す（14.2 節） |
| Claude Code のプラグイン | 「uso800 で反例を潰す → Lean で証明する → 実装と突き合わせる」の流れのスキル |

Lean のパッケージは Lean の版（毎月出る）への追従が要ります。FFI を使わないのは、この手間を減らすためでもあります。

## 8. 進める順番

| 段 | 中身 | ねらい |
|---|---|---|
| 1 | L1・L2・L3 と `lean/` の意味のライブラリ。題材は `examples/perm.uso` と `examples/order.uso` | 有界で潰してから、Lean で無界に証明する流れを通す |
| 2 | I1・I2（テストの生成とトレースの検査） | Lean がなくても、実装とのずれを見つけられる |
| 3 | L4・I3（Lean から呼ぶ、差分テスト） | Lean の中だけで回る使い方 |
| 4 | L5・I4（証明書、詳細化の証明） | 確かさを上げる。L5 は CaDiCaL の feature（A08）と一緒に |

進み具合（2026-11-30）: 段 1〜3 は実装した（I3 を除く）。段 4 は L5（証明書）だけ実装し、I4 は未実装（[案] のまま）。

## 9. この環境で Lean を動かすこと

Round 12 の最初は、Lean のツールチェーン（elan）の取得・実行が環境の安全判定で止められました（Round 10 で Alloy の jar が止められたのと同じ理由）。その後、許可をもらって入れ直し、いまは手元（この環境）で Lean が動きます（`lean/lean-toolchain` は `leanprover/lean4:v4.36.0`。`~/.elan/bin`）。書き出した Lean のコードの検査は、次の手順です（2026-11-30: 実装に合わせて直した。以前は「許可が要る」「CI でだけ回す」の 2 案を書いていた）。

- `(cd lean && lake build)`: 共通の定義・補題・`Examples`・`Tests`
- `USO800_LEAN=1 cargo test -p uso800-lean --release`: 書き出しの差分テスト（`lean_difftest` など）。`lake` が見つからなければ飛ばし、`USO800_LEAN=1` のときは失敗にする。`lake` の場所は `USO800_LAKE`、`~/.elan/bin/lake`、PATH の順に探す
- 書き出したファイルを手で検査するときは、`lean/` の Lake パッケージの中で `lake env lean <ファイル>`

CI（GitHub Actions）は手動でしか動かさない（CLAUDE.md）ので、マージの前の関門は手元の `sh scripts/check-all.sh` です。

## 10. Round 12 の実装（L1 仕様の書き出し・L2 反例の書き出し）

草案の 8 章の段 1 のうち、L1 と L2 を実装しました。以下はすべて **[案]** の扱いです（実装で決める必要があったことを、まとめて確認してもらうために書きます）。

### 10.1 できたこと

| 部品 | 中身 |
|---|---|
| `crates/uso800-lean`（新しい crate） | `Model` と、コマンドの結果から Lean のモジュール（文字列）を作る。`uso800-core`・`uso800-syntax` にだけ依存 |
| `uso800 lean <file.uso> [--out DIR] [--module NAME] [--no-results] [--plain]` | 既定では、ファイルのコマンド（`check`・`run`・`test expect`）を実行して、範囲と反例を書き出しに反映する。`--no-results` は定義と定理の文だけ。`--out DIR` なら `DIR/<モジュールの階層>.lean` に書き、`wrote <パス> (theorems: N, examples: N, refuted: N)`（`--plain` でないときは日本語の 2 行）を表示する。なければ標準出力。警告（`E0610`・`E0611`・`E0612`・`E0614` など）は標準エラーに `警告 [コード] 行:列  文面` と出す。仕様の構文・型のエラーと、書き出せない形（`E06xx` のエラー）は終了コード 2、使い方の誤り（知らないオプション・モジュール名が Lean の名前として使えない・書けない出力先）は 64。`--help` はない（知らないオプションとして使い方を出す）。`inst` つきのコマンド・テストは外してから書き出す（`E0614`） |
| `lean/`（Lake パッケージ） | `Uso800/Rel.lean`（共通の定義）と、`Examples/Perm.lean`（`examples/perm.uso` から生成）・`Examples/Order.lean`（`order.uso` から生成。時相なので L1 だけ） |
| 差分テスト（`crates/uso800-lean/tests/lean_difftest.rs`） | uso800 のテスト題材（`alloy_classics`・`specs`・`alloy_trace`・`example_specs`・`temporal_specs`・`examples`）のうち書き出せるものを Lean でコンパイルし、反例・例を `decide` で確かめる |
| CI | `lean` ジョブ（手動の `workflow_dispatch` でだけ起動。普段は手元の `sh scripts/check-all.sh` が同じ中身）: elan を入れて `lake build`、`lean/Examples` を生成し直して差分がないこと、差分テスト |

### 10.2 書き出しの形

```
import Uso800.Rel
/-! 出どころ・.uso の sha256・uso800 の事前検査の一覧 -/
structure PermInst (α : Type) where   -- univ : List α、sig と field は Bool の関数
namespace PermInst
  def sigRules / <field>Rules / structural   -- 構造の制約（instance Decidable つき）
  def <述語> / <関数> / <invariant> / facts   -- facts = structural ∧ invariant すべて
  def <表明> / <test の本体> / <check ブロック>   -- Prop（時相の仕様は時刻 0 で読む）
end PermInst
namespace PermInst.thm
  theorem <名前> {α} [DecidableEq α] (m : PermInst α) (h : m.facts) : m.<名前> := by sorry
end PermInst.thm
def cex_<名前> : PermInst (Fin n) where …      -- L2
example : cex_<名前>.facts ∧ ¬ cex_<名前>.<名前> := by decide
```

- 構造体の名前は、モジュール名の最後の部分から作る（`Examples.Perm` → `PermInst`）。`--module` の既定は、ファイル名（拡張子なし）を英数字以外で区切り、各部分の頭を大文字にして続けたもの（`perm.uso` → `Perm`、`order-impl.uso` → `OrderImpl`。数字で始まるなら頭に `Spec` を付ける。`default_module_of`）
- 定理は `<構造体>.thm` の名前空間に置く（`Prop` の定義と同じ名前を使えるように）。定理の注釈に、`check` ごとの範囲と結果（例: ``check StaffCannotReadSecret` for Perm 4, Role 4, …: 反例なし（有界）``）と `.uso` の sha256 を書く
- `check` を書いていない表明も定理にする（「uso800 の `check` はありません（未検査）」と書く）。`--no-results` のときは、すべての表明・テストを定理にする
- 反例が出た表明（`check` が `violation`）と、不合格のテストは `theorem` にしない。反例は L2 の `example` になる（草案 4 章どおり）
- `test expect … is theorem` は `m.facts → 本体`、`is unsat` は `m.facts → ¬ 本体`、`is sat` は定理にせず、見つかった例を L2 の `example : cex.facts ∧ cex.本体` にする
- `check { … }`（名前のないブロック）は `check_<番号>` の名前の `def` と定理にする。`run { … }` は `run_<番号>`（`run 名前 { … }` なら名前）の `def` と、例の `example`。`<番号>` は、ファイルの中のコマンドの 0 から数える通し番号（`check`・`run` などを区別せず書いた順。`perm.uso` の 2 つ目のコマンド `run { … }` は `run_1`）`run 述語` は、引数に見つかった値を渡した `example : cex.facts ∧ cex.述語 引数`
- `check deadlock` は書き出さない（事前検査の一覧には載せる）

### 10.3 意味の細かい扱い

| 論点 | 扱い |
|---|---|
| 関係 | `α → … → α → Bool`。式は Rust 側でクロージャ（引数の変数名から `Bool` の項を作る）として組み立てるので、結合などはベータ簡約済みの読める項になる（`m.roles u`、`m.univ.any fun t => …`） |
| 量化子 | すべて `m.univ` で縛る（`all x: D | P` は `∀ x ∈ m.univ, D x = true → P`、`some` は `∃ x ∈ m.univ, D x = true ∧ P`）。`lone`・`one` は本体を別の変数名で 2 回訳した「2 つとも満たすなら等しい」の形。`disj` は `x ≠ y` を足す |
| `univ`・`iden` | `var` の sig がなければ `univ` は `true`（量化子の変数はいつも `m.univ` の要素なので）。あれば、その時刻の最上位の sig の和 |
| 宇宙の分割 | 宇宙の原子は、ちょうど 1 つの最上位の sig に属する（`List.count true [...] = 1`）。`var` の最上位の sig があるときは、高々 1 つ（`≤ 1`。時刻ごと） |
| sig の制約 | 子 ⊆ 親、兄弟は互いに素、`abstract`（子があるとき）は子の和、`one`・`lone`・`some` sig。enum は `abstract sig` と値の `one sig` の展開どおり |
| フィールドの制約 | 持ち主の sig と型に収まる、行（持ち主ごとの像）の多重度（`one`・`lone`・`some`。矢印の型で書かなければ `set`）、矢印の多重度（入れ子も、`eval` の `arrow_holds` と同じ規則） |
| 推移閉包 | `Uso800.Rel.closure`/`rclosure`。`a` から 1 回以上たどって着く原子の集まりを、宇宙の大きさだけ繰り返して求める（近似しない）。`decide` が速いように、草案の `pow` ではなく「着く集まり」の繰り返しで書いた（`Relation.TransGen` との同値の補題は、あとで） |
| 引数 | 述語・関数の引数は、**呼び出しがすべて原子の変数（量化子の変数・原子の引数）を渡す**ときだけ、`one` の 1 つの原子を取る引数を `(u : α)` にする。それ以外（`Admin` のような sig や集合を渡す、`set` の引数）は関数 `(u : α → Bool)`。uso800 の評価器は呼び出しで引数の個数（`one`）を検査しないので、その意味に合わせた。`disj` の引数は述語の定義に「別々」の条件を足す |
| `if … then … else` | 論理式は `(c ∧ a) ∨ (¬c ∧ b)`（`Decidable` を要求しない）。関係は `bif decide (c) then … else …` |
| 整数・文字列 | 整数は Round 13 で書き出せる（[11 章](#11-整数の書き出しround-13)）。文字列は Round 14 で書き出せる（[13 章](#13-文字列と整数の混ざる宇宙round-14)。Round 12 まで: 式の中に文字列があれば `E0602`）。`for 3 but 4 bits` のようにスコープに `bits` を書いただけでは、整数を使っているとは見なさない |
| `Decidable` | `Prop` の定義には `instance : Decidable … := by unfold …; infer_instance`。大きい構造の制約は、sig 全体とフィールドごとの定義に分けて（`sigRules`・`<field>Rules`）インスタンスの探索を軽くした。さらに `set_option synthInstance.maxSize 65536` を付ける（Round 23 で 4096 から上げた。量化子と列の操作を重ねた大きい式で、4096 では探索が打ち切られて `Decidable` が見つからないことがあった。bugs.md の B8）。時相の定義には、ラッソの証拠 `[Uso800.Lasso m l p]` つきで付ける（Round 14。12.2 節。Round 12 では付けなかった） |
| 長い連言 | `sigRules`・`<field>Rules`・`structural`・`staticFacts`・`facts`・`stateInv`・述語・操作・`init`・`stutter`・`fairness` など、連言が 32 項を超える定義は、32 項ごとの小さな定義（`<名前>__part<段>_<番号>`。それぞれに `Decidable`）に分け、元の定義はそれらの連言にする（32 項を超える段がまだ残るなら、さらに段を重ねる）。意味は変わらず、項が 32 以下の定義は今までと同じ出力（Round 39。bugs.md の B24: one sig・enum の値・フィールドが多い仕様で、数百項の右に入れ子の `∧` が、Lean の再帰の深さの上限と `Decidable` の探索の上限を超えた）。32 項を超える連言・選言（`∧`・`∨`）は、式の中でも 16 項ずつの括弧の組に分けて入れ子を浅くする（200 個の子を持つ abstract sig の「どれかの子」の選言で、`Decidable` が見つからなかった）。分けた定義が 1 つでもある仕様では、時間の大半が数百の `instance` のコンパイルになるので、すべての `Decidable` の `instance` と、値を返す関数の `def` を `noncomputable` にして書き直す（関数の本体の `decide` がその `instance` を使うため。bugs.md の B63。`decide` はカーネルで簡約するので機械語は要らない。coverage-data.uso の 79 秒が 24 秒になった測定から）。あわせて、ファイルの先頭に `set_option maxRecDepth 65536` を付ける（既定は 512。分けても、`decide` や `unfold` が深い式を辿るときの余裕のため。`maxHeartbeats` は変えない: 分けたあとは既定で通る） |
| `decide` | 通常の `decide`（`+kernel` なし）。題材の最も重いもので数秒（差分テストで確認） |

### 10.4 時相の仕様（L1。反例・例は 12 章）

**Round 14 で書き出しの形を変えた**（12.2 節）。Round 12 は時刻の項（`i`・`0`・`(i + 1)`）を持ち回って `m.status i a b`・`∀ j : Nat, i ≤ j → …` と書いたが、いまは「ずらした値の上の述語」で書く。意味は同じ（無限のトレース）。

| 論点 | 扱い |
|---|---|
| 状態 | `var` のフィールド・`var` の sig の値は `Nat → …`（時刻から値）。いまの状態は `m.status 0 a b`、次の状態は `m.status 1 a b`（`x.f'` は `f` を次の時刻で、`(e)'` は `e` 全体を次の時刻で）。`always` などは、ずらした値 `Uso800.Shift.shift m n` を `fun m_1 => …` に束縛して、その中を時刻 0 として書く |
| `init`・`invariant` | `init` は時刻 0（`m.init`）。`invariant` は、時刻に依存するもの（`var` を読む・時相の式）は「いまの状態」で読む定義にして、`stateInv` にまとめ、`facts` の `Always` の下に置く。依存しないものは `staticFacts` |
| 遷移 | `step` = どれかの操作（引数は存在量化。引数の範囲に入ることも条件）とフレーム、または `stutter`。操作がなければ `True`。`option stutter = off` のときは `stutter` を足さない。`facts = staticFacts ∧ init ∧ Always m (fun m_1 => m_1.stateInv ∧ m_1.step)` |
| フレーム | `model.rs` の `FrameInfo` どおり。`Untouched`: 次の時刻の値が同じ。`Rows(引数)`: 引数の行以外が同じ。`Full`: 何もしない。`var` の sig があるときは、前後の両方の時刻に存在する原子だけで比べる（`eval`・`translate` と同じ） |
| 時相演算子 | `Always m R` = `∀ j, R (shift m j)`、`Eventually` = `∃ j`、`after a` = `a` を 1 時刻ずらして読む、`Until m A B` = `∃ k, B (shift m k) ∧ ∀ j < k, A (shift m j)`。uso800 は有限のラッソで調べるので、Lean の無限のトレースの意味とは、有界の近似の分だけ違う（反例は、ラッソなら無限のトレースにもなる） |
| 述語・関数 | `var` を読む・`'`・時相演算子を使う述語・関数（それを呼ぶものも）は、「いまの状態」を `m` の時刻 0 として読む。別の時刻で呼ぶときは、ずらした値に対して呼ぶ（`(Uso800.Shift.shift m 1).isHot`）。時刻の引数は取らない |
| 表明・テスト・ブロック | 時刻 0（`m` そのもの）で読む。`Decidable` のインスタンスは、ラッソの証拠つき（`[Uso800.Lasso m l p]`。反例の `decide` 用） |
| L2 | 時相の反例・例はラッソの具体値で書き出す（12.3 節）。有限の道（`check deadlock`・`check inductive` の CTI）は書き出さない（結果の一覧の注釈に載る）。ラッソにできない有限の道の反例は警告 `E0611`。~~集合を引数に取る操作のある仕様も書き出さない~~（Round 15 で書き出せるようにした。15.1 節。2026-11-30: 実装に合わせて直した。以前は「集合を引数に取る操作のある仕様は書き出さない（`E0611`）」） |

### 10.5 名前の規則

- 宣言の名前（sig・フィールド・述語・関数・操作・invariant・表明・テスト）は、名前空間の中で衝突しないようにする。衝突したらフィールドは `持ち主_名前`、それでも衝突すれば `_2`, `_3` …
- 書き出しが自分で使う名前（`univ`・`structural`・`structuralAt`・`facts`・`init`・`step`・`stutter`・`stepNow`・`fairness`・`thm`、構造体が自動で作る `mk`・`rec`・`casesOn` など、名前空間の中で取り違える `decide`・`Bool`・`Nat`・`List`・`Fin`・`Rel` など）と同じ名前の宣言には番号を付ける（例: `sig Bool` のフィールドは `Bool_2`、`pred decide` は `decide_2`）
- Lean の予約語（`end`・`at`・`fun` など）と、ASCII の英数字と `_` 以外を含む名前、数字で始まる名前は `«end»` のように囲む
- 局所変数（引数・量化子）は、その時点で有効な名前と衝突しないように `_1`, `_2` … を付ける。`m`（仕様の値）・`h`・`decide`・`true`・`t<数字>`（書き出しが作る一時変数）などと同じ名前は避ける（例: `all m: Node | …` は `m_1`）
- コメントに入れる文字列（ファイル名など）は、`/-` と `-/` を崩してコメントが閉じない・開かないようにする
- 原子は、解に出てくる順に `Fin n` の番号を付ける。注釈に `0 = Perm$0, 1 = Perm$1, …` の対応を書く

### 10.6 診断コード（帯 `E06xx`。帯と番号は [案]）

| コード | 意味 |
|---|---|
| `E0601` | 整数まわりで、まだ書き出せない形（整数の列を含む関係の閉包など。Round 14 の残りの形は [13.6 節](#136-診断e0601e0602)。Round 13 までは、整数と sig の原子が同じ列に混ざる型・`univ` や `iden` を経由する式も。Round 12 までは、整数を使う仕様すべて）（エラー） |
| `E0602` | **欠番**（Round 14 で文字列を書き出せるようになった。Round 12・13 では「文字列を使う仕様は書き出せない」） |
| `E0603` | その他、まだ書き出せない式・宣言（エラー。例: ~~2 項以上の範囲を持つ操作の引数~~〔Round 20 で列 `seq T` の引数、Round 25 で 2・3 項の関係の引数と、整数・混ざる列の要素を持つ列の引数が書き出せるようになった。残るのは 4 項以上の関係の引数〕、原子でない値を原子の引数に渡す呼び出し〔`compute_atom_params` が先に落とすので、いまの題材では出ない守りの診断〕、時相の演算子を含む述語・関数に、4 項以上の関係の値になる `var` を読む式を渡す呼び出し〔過去の演算子を使う仕様。19・20 章。Round 26 で 2・3 項は書き出せるようになった〕） |
| `E0610` | 警告: 前提だけで矛盾していて空振りの検査（`E0331`）がある。定理の前提 `m.facts` が矛盾しているかもしれない（定理の注釈にも書く） |
| `E0611` | 警告: 表明の時相の反例を書き出せない（ラッソにできない有限の道。Round 15 で、集合を引数に取る操作は書き出せるようになり、有限の道だけになった。Round 14 で意味を変更。それまでは時相の反例すべて）。その表明は定理にしない。`check deadlock`・`check inductive` の CTI は、もともと書き出さず、この警告も出ない（結果の一覧の注釈に載るだけ） |
| `E0612` | 警告: 過去の演算子を使う仕様の時相の反例・例を書き出せない（Round 16 から。Round 17・20・25・26 で範囲を狭めた。残るのは、整数の式（`#`・算術・`sum`）・閉包・`++`・`var` を読む `let` などの中に時相の演算子がある仕様と、4 項以上の関係になる `var` を読む式を述語・関数に渡す呼び出しがある仕様など。20.5 節）。仕様と定理の文は書き出す |
| `E0613` | エラー: 公平性の書き出しで、まだ書き出せない形（Round 17 の「公平性を仮定する仕様はすべて断る」から、Round 20 で範囲を狭め、Round 25 で整数の引数を書き出せるようにした。残るのは、引数の組ごとの公平性（`fair action`）で、引数が原子でも整数でもない操作〔整数と原子が混ざる `one univ` の引数など〕。`fair any action` か `option fairness = off` で書き出せる。18.3・19.2 節） |
| `E0614` | 警告: `inst`（部分インスタンス。[grammar.md の 20 章](grammar.md)）つきのコマンド・テストを書き出さなかった（Round 26。結果は境界で絞った問題への主張で、スコープ全体を主張する定理・反例と食い違うため。`uso800_core::inst::strip_for_export` が外す。仕様の宣言・`inst` なしのコマンドは、これまでどおり書き出す） |
| `E0615` | エラー: 操作の発生 `a[args]`（Round 26。[grammar.md の 21 章](grammar.md)）を使う仕様は書き出せない（遷移を読む式を Lean の述語にする書き出しは未対応）。発生を、操作の本体とフレームを展開した式に書き換えれば書き出せる。意味のずれた書き出しを黙って出さないための断りで、`uso800 lean` の前に確かめる |

書き出せないときの終了コードは 2（仕様の構文・型のエラーと同じ。動作は 10.1 節）。例（`E0603`。`uso800 lean w4.uso --plain` を動かした出力）:

```
エラー: Lean に書き出せない箇所 1 件
w4.uso:3:1: error[E0603]: 4 項以上の定義域を持つ操作の引数 は、まだ Lean に書き出せません
```

### 10.7 差分テストの結果

`lean_difftest` は、題材 123 件（書き出し 104 件と、`examples`・`alloy_classics` の結果なし版 19 件）を Lean でコンパイルし、反例・例 142 件を `decide` で確かめる。書き出せずに除外した題材は 43 件で、整数・文字列を使うもの（`#`・`plus`・`Int`・`String`）と、型検査が通らない診断用の題材。`decide` が重すぎて除外したものはない（最も重いもので十数秒、ほとんどは 1〜2 秒）。このテストは、実際に食い違いを 1 件見つけた（`one`・`lone` の量化子で変数名が重なった、書き出し側の誤り。直した）。uso800 の評価器の側の食い違いは 0 件。

（Round 13 で整数の題材も通すようになった。数は [11.8 節](#118-差分テストの結果)）

`lake` が見つからなければ飛ばす（`USO800_LEAN=1` のときは失敗にする。CI の `lean` ジョブがこれ）。`lake` の場所は `USO800_LAKE`、`~/.elan/bin/lake`、PATH の順に探す。

### 10.8 まだやっていないこと・確認したいこと

- ~~文字列の書き出し。`E0602` で断っている~~: Round 14 で書き出せるようにした（13 章。整数は Round 13、11 章）
- ~~時相の反例の再検査（L2 の時相版）~~: Round 14 で書き出せるようにした（12.3 節。ラッソを `Nat → …` の周期的な関数にして、補題と `decide` で確かめる）
- ~~帰納法の骨組み~~: Round 14 で書き出せるようにした（12.5 節。`X_init`・`X_step` が `sorry`、本体は帰納法で閉じる。`check inductive` の結果は注釈。CTI は反例ではないので表明の定理を `example` に変えない）
- `Relation.TransGen` と `Uso800.Rel.closure` が同値であることの補題（証明を書くときに要る）
- ~~MCP の `lean_export`~~: Round 15 で足した（15.4 節）
- 確認したいこと: (1) 引数を原子にする条件（10.3）でよいか。`canRead[Admin, d]` のように sig を渡すと、その引数は関数になり、読みにくい。「`one sig` を渡すときは、その原子を取り出す」にもできる。 (2) 反例がある表明も、注釈つきの `theorem` として残したいか（いまは `example` だけ）。 (3) 空振り（`E0331`）の検査があるとき、定理を書き出さずに止める方がよいか（いまは警告と注釈）。 (4) 定理を `<構造体>.thm` に置く形でよいか


## 11. 整数の書き出し（Round 13）

Round 13 の決定（整数は `BitVec N`、幅 `N` も定理の引数）に沿って、`uso800 lean` が整数を書き出せるようにしました。意味は uso800 の評価器（`crates/uso800-core/src/eval.rs`）と同じです。以下の細部は、断りがなければ **[案]** です。

### 11.1 できたこと

| 部品 | 中身 |
|---|---|
| `lean/Uso800/Int.lean`（新規） | 整数の共通の定義。`IV N = Option (BitVec N)`、`allBV N`、`IV.plus`・`minus`・`mul`・`div`・`rem`・`sum`・`ofSet`・`toSet`・`ite`・比較（`lt`・`le`・`gt`・`ge`・`eq`・`ne`） |
| `uso800 lean` | 整数を使う仕様（`Int`・`#`・`plus` など・比較・`sum`）を書き出す。`E0601` は限られた形だけ（11.7 節。混在列は Round 14 で書けるようになった。13 章） |
| 差分テスト | これまで `E0601` で除外していた整数の題材（`int_specs`・`alloy_trace` の `#` など）と、書き出し側で足した整数の題材（`crates/uso800-lean/tests/int_specs`）を Lean の `decide` で確かめる（11.8 節） |

### 11.2 型と形

| 論点 | 扱い |
|---|---|
| 構造体 | 整数を使う仕様だけ、`structure <Spec>Inst (α : Type) (N : Nat)`。整数を使わない仕様は今までどおり（`N` を引数に取らない） |
| 整数の列 | その列の型を `BitVec N` にする。`age: one Int` なら `age : α → BitVec N → Bool`、`f: Int -> Int` なら `f : α → BitVec N → BitVec N → Bool`。`Int` の集合（`vals: set Int`）は `α → BitVec N → Bool` |
| 宣言の頭 | 述語・関数・表明の `def` は `{α : Type} {N : Nat} [DecidableEq α] (m : <Spec>Inst α N)`。`Decidable` のインスタンスも同じ形 |
| 整数の式 | `IV N = Option (BitVec N)`。`none` は「未定義」（桁あふれ・0 での除算、およびそれを含む式）。リテラルは `IV.lit N <rej> c`、`#e` は `IV.ofNat N <rej> (数え上げ)` |
| 整数の引数 | `x: Int`（`one`）の引数は `IV N`。呼び出しでは、整数の式はそのまま、量化子の `Int` の変数は `some x`、整数の集合の式は `IV.ofSet`（要素の値の和）を渡す。整数を返す関数（`fun f[…]: Int { plus[…] }`）も `IV N` を返す。`set Int` の引数は `BitVec N → Bool` |
| 量化子 | `all i: Int | …` は `∀ i ∈ allBV N, …`（`allBV N` は `BitVec N` のすべての値。`Int` 全体は範囲の条件が要らない）。`sig` の原子は今までどおり `m.univ`。操作の整数の引数は `∃ n ∈ allBV N, …`（呼び出しは `some n`） |
| `overflow` | `option overflow = reject`（既定）か `wrap` かは書き出し時に決まるので、演算の最初の引数（`true` / `false`）に直接書く。`IV.plus true a b`（桁あふれは `none`）、`IV.plus false a b`（巻き戻し）。`div`・`rem` の 0 での除算は、どちらでも `none` |
| 宇宙の扱い | uso800 は `Int` の集合などを使うときだけ、宇宙に整数の原子（`2^bits` 個）を足す（`bounds.rs`）。書き出しでは整数を sig の原子と別の型 `BitVec N` にしたので、宇宙 `m.univ` には整数が入らない（sig の原子の分割の制約も変わらない）。`BitVec N` の全部の値は `allBV N` で数える。整数と原子が混ざる列（`univ`・`iden`・`Sig + Int`。Round 13 は `E0601`）は、Round 14 で `α ⊕ BitVec N` の列にして書き出せるようにした（[13.4 節](#134-整数と原子が混ざる列univ・iden・sig--int)） |

### 11.3 演算の意味（Round 7 の表と同じ）

| 式 | Lean | 備考 |
|---|---|---|
| `plus`・`minus`・`mul` | `IV.plus rej a b` など | 子の値（巻き戻した `N` ビットの値）を `Int` に直して厳密に計算し、`N` ビットに収める。範囲外のとき、`rej` なら `none`、そうでなければ巻き戻す。子が `none` なら `none` |
| `div`・`rem` | `IV.div rej a b`・`IV.rem a b` | 0 方向への切り捨て（`Int.tdiv`・`Int.tmod`。`-7 / 2 = -3`、`-7 % 2 = -1`）。0 での除算は `rej` によらず `none`。`div[-8, -1]` は 8 が範囲外なので `rej` なら `none`、wrap なら `-8` |
| `#e` | `IV.ofNat N rej (数え上げ)` | 組の数。幅を超えると `none`（wrap なら巻き戻し） |
| `sum x: D \| e` | `IV.sum N rej (リスト)` | 範囲に入る組ごとの本体の値を並べ、1 つでも `none` なら `none`、そうでなければ値の和を `N` ビットに収める |
| 集合 → 整数 | `IV.ofSet N rej r` | 要素の値の和（空なら 0）。`plus[b.vals, 0]` のように、整数が要る場所に集合を書いたとき |
| 整数 → 集合 | `IV.toSet`（`decide (v = some x)`） | その値の原子 1 つ（`none` なら空）。`b.size = 3` のように、集合と整数を `=`・`in` で混ぜたとき |
| 条件式 `c => a else b` | `IV.ite c.真 c.偽 a b` | 条件が（定義されていて）真なら `a`、偽なら `b`、未定義なら `none`。条件が時相演算子（`always` など）を含むと `Decidable` が要るので `E0601` |
| 比較 | `IV.lt a b = some true` など | `Option Bool`（どちらかが `none` なら `none`）。真の側は `= some true`、偽の側は `= some false`。比較は幅 `N` の符号つきの大小（`x.toInt` の比較） |

### 11.4 論理式は「真」と「偽」の 2 つの `Prop` に訳す

uso800 は、桁あふれした原子の式を「肯定でも否定でも偽」（Round 7）にしています。Lean の `¬` では「偽」の側が「真でない」になってしまうので、桁あふれ・0 での除算がありうる論理式は、評価器の `eval_pn` と同じ規則で（真の側, 偽の側）の組に訳します。

- 「ありうる」かどうかは評価器の `poison` と同じ規則で決める（`reject` のとき整数の比較は常に、`div`・`rem` は常に。それを含む式・呼ぶ述語・関数も）。ありえない式は、偽の側が真の側の `¬`
- 書き出す `def X : Prop` は「真」の側。ありうる式（述語・表明・テスト・`check { … }` と `run { … }` の本体）には、偽の側の `def X_neg` を足す（述語の呼び出しは `X_neg` を呼ぶ）
- `not` は真と偽を入れ替える。`and` は（すべて真, どれかが偽）、`or` は（どれかが真, すべて偽）、`implies` は（`a` が偽 ∨ `b` が真, `a` が真 ∧ `b` が偽）。量化子は `all` が（すべて真, どれかが偽）、`some` が（どれかが真, すべて偽）、`no` が（すべて偽, どれかが真）。`lone`・`one` は「すべての組で本体が定義されている」ことも条件にする
- 時相演算子は、`always` が（すべての時刻で真, どれかの時刻で偽）、`eventually` が（どれかの時刻で真, すべての時刻で偽）、`until` の偽の側は `¬(a U b) = (¬b) W (¬a ∧ ¬b)`
- 桁あふれがない（`wrap` で `div`・`rem` もない）仕様は、これまでどおり `X` だけを書く（`X_neg` は書かない）

**反例なし（uso800）は、「偽の側が成り立つ解がない」です**（定義されていない解は反例に数えない）。そこで、桁あふれがありうる本体の定理の結論は `m.X` ではなく **`¬ m.X_neg`** にする（[案]。Round 13 の依頼の「`: m.X`」から変えた点で、理由は次のとおり: `check { all x: Int | plus[x, 1] > x } for 4 bits` は uso800 では「反例なし」だが、`m.X` を結論にすると、桁あふれする `x = 7` で真にならないので、どの幅でも証明できない文になってしまう）。桁あふれがない本体は今までどおり `m.X`。反例の `example` は、偽の側がある本体は `cex.facts ∧ cex.X_neg`、ない本体は `cex.facts ∧ ¬ cex.X`。`is unsat` と `is sat` は真の側 `X` で書く（uso800 もそう解く）。

### 11.5 定理（すべての幅）

```lean
theorem MinusSelf {α : Type} [DecidableEq α] (N : Nat) (hN : 1 ≤ N) (m : T α N) (h : m.facts) :
    m.MinusSelf := by
  sorry
```

- `N` は定理の引数で、「すべてのビット幅で成り立つ」を主張する（実装の 64 ビットも含む）。`1 ≤ N` を足したのは、uso800 が `N ≥ 1` でしか動かず（幅 0 の整数はない）、`N = 0` の例外で定理が偽にならないようにするため（[案]）
- 定理の注釈の「uso800 の事前検査」には、調べた幅を書く（`` `check MinusSelf` for A 3, 4 bits: 反例なし（有界） ``）。「すべての幅の主張」と「有界で調べた幅」の違いを注釈に 1 行足す（「整数の仕様: これは『すべてのビット幅 `N`（1 以上）で成り立つ』という主張。uso800 の事前検査は、上に書いた幅だけを調べた有界の結果」）
- 幅によって真偽が変わる主張（`bits.uso`: `x > 6` が 4 bits で成り立つ・3 bits で成り立たない）は、定理にすると偽になりうる。uso800 の結果は注釈に幅つきで残るので、人が気づける

### 11.6 反例・例

反例・例は、幅を uso800 が調べた幅（既定 4）の具体値にして、`decide` で確かめる。

```lean
def cex_NonNeg : TInst (Fin 1) 4 where
  univ := List.finRange 1
  A := fun a => [0].contains a.val
  n := fun a0 a1 => ([(0, (-3 : Int))] : List (Nat × Int)).contains (a0.val, a1.toInt)

example : cex_NonNeg.facts ∧ cex_NonNeg.NonNeg_neg := by
  decide
```

- 整数の列の値は、`Fin n` の番号（sig の原子）と `BitVec` の値（`a1.toInt` で `Int` に直して比べる）の組のリスト。整数の原子は `Fin n` の番号を持たない
- `run pred` の整数の引数は `(some (BitVec.ofInt 4 (7)))`
- 時相の仕様の反例の再検査は、これまでどおりまだ（`E0611`）

### 11.7 診断

| コード | 意味 |
|---|---|
| `E0601` | 整数まわりで、まだ書き出せない形（エラー）: ~~(1) 整数と sig の原子が同じ列に混ざる型（`f: set (A + Int)` など）、(2) 整数の原子が宇宙に入る仕様での `univ`・`iden`~~（(1)(2) は **Round 14 で書き出せるようにした**。13.4 節。残る形は 13.6 節）、~~(3) 整数の列を含む関係の `^`・`*`~~（**Round 15 で書き出せるようにした**。15.3 節）、(4) 時相演算子を条件にした整数の条件式、(5) 整数の列が 2 つ以上ある関係を整数として使う式（評価器は先頭の列だけを数える）、(6) 整数の引数で行を指す操作のフレーム |
| `E0602` | 文字列を使う仕様は、まだ書き出せない（Round 14 で書き出せるようにした。欠番） |

`E0603` は変えない（原子でない値を原子の引数に渡す呼び出しなど）。

### 11.8 差分テストの結果

`lean_difftest` は、題材（結果つきの書き出し）と、整数の題材・`examples`・`alloy_classics` の結果なしの書き出しを、Lean でコンパイルし、反例・例を `decide` で確かめる。Round 13 で、これまで `E0601` で除外していた整数の題材を通すようにした。

| 項目 | Round 12 | Round 13 |
|---|---|---|
| Lean でコンパイルした題材 | 123 件 | 228 件（整数の題材 + 結果なしの書き出し） |
| `decide` で確かめた反例・例 | 142 件 | 263 件 |
| 除外 | 43 件（整数・文字列と型検査が通らないもの） | 17 件（下の理由） |

- 除外の理由は、(1) 型検査が通らない診断用の題材（`*_unsupported`・`*_diag`。15 件）、(2) 文字列を使う（`alloy_trace_S11`。1 件。`E0602`。**Round 14 で通すようにした**）、(3) `decide` が重すぎて反例・例の検査だけ外した題材（`specs_arrow_mults`。13 原子・4 項の関係の `facts` の確かめが 200000 heartbeats を超え、`decide +kernel` でも終わらない。結果なしの書き出しの型検査だけ通す。1 件）
- 食い違い（uso800 の評価器と Lean の意味の違い）は 0 件。書き出し側の誤りは、最初の実装では出なかった（実装の途中で `allBV N` のメソッド呼び出しの括弧の誤りなど、Lean の型検査で落ちたものは直した）
- 差分テストが意味の食い違いを実際に見つけられることは、`IV.div` を `Int.tdiv` から `/`（`Int.ediv`）に変えると、書き出し側で足した題材 `signs.uso` が落ちることで確かめた（元の `ops.uso` だけでは落ちない。負の数どうしの割り算の題材を足した理由）
- 重い題材: `alloy_trace_S07_nested`（47 秒）、`alloy_trace_S07_count`（28 秒）。矢印の多重度のある 3 項以上の関係で、整数を使うので新しく通るようになった

### 11.9 まだやっていないこと・確認したいこと

- ~~整数と sig の原子が混ざる列（`univ` を経由する式など）~~: Round 14 で `α ⊕ BitVec N` の列にして書けるようにした（13.4 節。読みにくくならない工夫も）
- 整数の引数に集合を渡す呼び出し: 評価器は、引数の値（整数または集合）をそのまま束縛して、整数として使う場所で和を取る。書き出しは、整数の引数を `IV N` にして、集合は渡すときに和を取る。集合として使う場所（`#x`・`x in s` など）で、渡した集合が空・複数要素のときだけ食い違う（`one` のフィールドの値のように 1 要素なら一致）。[案]
- ~~整数の列を含む関係の閉包（E0601）~~（Round 15 で書き出せるようにした。15.3 節）、`Relation.TransGen` との同値の補題（Round 14 の 14 章）
- 確認したいこと: (1) 桁あふれがありうる本体の定理を `¬ m.X_neg` にする形（11.4 節）でよいか。「`m.X`（定義されていて真）を結論にする」案にもできるが、`reject` の既定ではほとんどの整数の主張が証明できなくなる。(2) 定理に `1 ≤ N` を足す形でよいか。(3) ~~整数の原子が宇宙に入る仕様での `univ`（E0601）を、`Sum` の原子で書けるようにするか~~: Round 14 で `α ⊕ BitVec N` で書けるようにした（13 章）


## 12. 時相の反例と帰納法の骨組み（Round 14）

Round 12 で「時相の反例の再検査（L2 の時相版）はまだ」としていた部分を実装しました。もう 1 つ、`always P` の形の安全性の表明に、帰納法の骨組みを書き出します。以下の細部は、断りがなければ **[案]** です。

### 12.1 できたこと

| 部品 | 中身 |
|---|---|
| `lean/Uso800/Lasso.lean`（新規） | 時相の共通の定義と補題。`Shift`（時刻をずらす）・`Lasso`（`l` 時刻目以降は周期 `p`）・`Always`・`Eventually`・`Until`・`NotUntil`、ラッソで `∀ j`・`∃ j` を `j < l + p` に縮める補題、`Lasso.fold`（ラッソの時刻から状態の番号）。**`sorry` なしで証明**（`#print axioms` は `propext`・`Quot.sound` だけ） |
| `uso800 lean`（時相の反例・例） | `check` の反例・`run` の例・`test` の反例を、ラッソ（状態の列と戻り先）の具体値にして書き出し、`example : cex.facts ∧ ¬ cex.X := by decide` で Lean のカーネルに確かめさせる（12.3 節） |
| `uso800 lean`（帰納法の骨組み） | `always P`（`P` はいまの状態だけを見る式）の表明を、`X_init`（`sorry`）・`X_step`（`sorry`）・本体 `X`（**2 つの補題から帰納法で閉じてあり、`sorry` なし**）にする（12.5 節） |
| 書き出しの形の変更 | 時相の式を、時刻の番号（`i`・`j`）を持ち回る形から、「ずらした値の上の述語」の形に変えた（12.2 節）。`Examples/Order.lean` も生成し直した |
| テスト | 差分テストに時相の題材を加え、感度の確認（ラッソの戻る位置のずらし・状態の入れ替え）と、補題を手で証明した版（全体が `sorry` なし）を加えた（12.7 節） |

### 12.2 書き出しの形の変更（時相の式）

Round 12 の形（`status : Nat → …` を `m.status i o t` と時刻 `i` で読み、`always` は `∀ j : Nat, i ≤ j → …`）のままだと、反例の検査で `Nat` の量化子を有限に縮めるために、**書き出した式ごとに** 周期性の証明が要ります。式の形によらず補題 1 つで縮められるように、時相の式を「その時刻以降の列」（`Uso800.Shift.shift m n`）の上の述語として書く形に変えました（意味は同じ）。

```lean
-- 以前: ∀ j : Nat, i ≤ j → (∀ t ∈ m.univ, m.status j o t = m.Shipped t)
Uso800.Always m (fun m_1 => ∀ t ∈ m.univ, m_1.status 0 o t = m.Shipped t)
```

| 論点 | 扱い |
|---|---|
| `shift` | 仕様ごとに `def shift (m : <S> α) (n : Nat) : <S> α`（`var` の値だけ `fun t => m.f (t + n)` にした値）と、`Uso800.Shift` のインスタンス（`shift_zero`・`shift_shift` の証明つき。生成して `sorry` なしで通る）。時相の仕様だけ |
| 時刻の持ち方 | 述語・関数・invariant・操作・`init`・表明は、時刻の引数 `(i : Nat)` を取らず、「いまの状態＝ `m` の時刻 0」で読む（`m.status 0 o t`、`'` は `m.status 1 o t`）。`always` などは、ずらした値を `fun m_1 => …` に束縛して、その中を時刻 0 として書く。`after a`（`a'`）は時刻を 1 進めて読む。述語の呼び出しは、いまの時刻の値に対して `(Uso800.Shift.shift m 1).isHot` のように呼ぶ |
| 時相演算子 | `Uso800.Always m R` = `∀ j, R (shift m j)`、`Eventually` = `∃ j`、`Until m A B` = `∃ k, B (shift m k) ∧ ∀ j < k, A (shift m j)`。無限のトレースの意味のまま（Round 12 の `∀ j ≥ i`・`∃ j ≥ i`・`until` と同じ） |
| `facts` | `staticFacts`（時刻によらない制約）∧ `init` ∧ `Always m (fun m_1 => m_1.stateInv ∧ m_1.step)`。`stateInv` は「いまの状態の制約」（構造の制約のうち `var` が関わるものと、`var` を読む invariant）。`staticFacts` と `stateInv` は Round 12 の `facts` の中身を分けただけ |
| `Decidable` | 時相の定義にも `instance … {l p : Nat} [Uso800.Lasso m l p] : Decidable (m.X)`（`unfold X; infer_instance`）を付ける。`Always` などの `Decidable` は `Lasso.lean` の補題から作る（12.4 節）。静的な定義は今までどおり無条件 |
| 整数 | 偽の側の式（`X_neg`）の `until` は `Uso800.NotUntil`。それ以外は Round 13 と同じ |

### 12.3 時相の反例・例（ラッソ）

uso800 の反例・例は、状態 `0 .. k-1` と、最後の状態の次の状態 `l`（戻る位置。`loop_to`）です。Lean の値は次のように書きます。

```lean
def cex_run_3_v0 (s : Nat) : Fin 7 → Fin 7 → Bool :=      -- フィールド `status` の、状態ごとの値
  match s with
  | 0 => fun a0 a1 => [(2, 0), (3, 0)].contains (a0.val, a1.val)
  | 1 => …
  | _ => fun _ _ => false
def cex_run_3 : OrderInst (Fin 7) where
  univ := List.finRange 7
  …
  status := fun t => cex_run_3_v0 (Uso800.Lasso.fold 3 2 t)  -- 時刻 t の状態は、fold 3 2 t 番目
instance : Uso800.Lasso cex_run_3 2 1 where                    -- 時刻 2 以降は周期 1
  pos := by decide
  per := OrderInst.shift_per cex_run_3 2 1 (fun t ht => congrArg cex_run_3_v0 (Uso800.Lasso.fold_period (k := 3) (l := 2) (p := 1) rfl ht)) …
example : cex_run_3.facts ∧ cex_run_3.run_3 := by decide
```

- `Lasso.fold k l t` = `t < k` なら `t`、そうでなければ `l + (t - l) % (k - l)`。`l ≤ t` で周期 `k - l`（`Lasso.fold_period`。証明済み）
- `Uso800.Lasso` の証拠は、書き出しが作る `shift_per`（`var` のフィールドが周期的なら `shift` も周期的）と `fold_period` から作る。**証明は生成物の中にあり、Lean が検査する**
- `var` の sig は、フィールドと同じく状態ごとの表。原子は、どこかの状態に現れるものすべてに `Fin n` の番号を付ける（状態によって sig への所属が変わる）
- 反例・例の `statement`（`cex.facts ∧ ¬ cex.X`・`cex.facts ∧ cex.run_N`・`run pred` の `cex.facts ∧ cex.pred args`）は静的な仕様と同じ。`run pred` の時相の述語も書き出す（Round 12 は除外していた）

### 12.4 信頼の根（縮約の補題）

`decide` が確かめるのは、**無限のトレースでの主張そのもの**です（`∀ j : Nat`・`∃ j : Nat` の意味のまま）。有限の別の意味を書いて確かめているのではありません。

| 部分 | 何を信頼するか |
|---|---|
| `Lasso.forall_iff` など | `lean/Uso800/Lasso.lean` の補題。`sorry`・`axiom`・`native_decide` なし（テストで確かめる。`#print axioms` は `propext`・`Quot.sound`） |
| `Always.decidable` など | 上の補題から作る（`decidable_of_iff`）。ラッソの証拠 `[Lasso m l p]` が要る |
| 入れ子の時相演算子 | ずらした値もラッソ（`instance : Lasso (shift m n) l p`。`shift_shift` から証明済み）なので、内側の `Always` も同じ補題で縮む。式ごとの周期性の証明は要らない |
| `shift`・`shift_shift`・`shift_per`・反例の `Lasso` のインスタンス | 書き出しが作る。Lean のカーネルが検査する（`sorry` なし） |
| `fold` | 反例の状態の並べ方。`fold_period` で周期性が示される。**状態の中身が仕様を満たすか**は `decide` が確かめる |

第一の案（補題と `decide`）が通ったので、有限のラッソの意味の別の定義を書き出す代案は使っていない。

### 12.5 帰納法の骨組み

対象は、表明が `always P` で、`P` が `'` も時相演算子も（呼んだ述語・関数の中も）含まない場合（`check inductive` の対象と同じ形。`is_current_state_only`）。反例のある表明・整数の仕様（偽の側がある）は対象外。

```lean
def X_inv (m) : Prop := …                      -- P（いまの状態だけを見る式）
theorem X_init (m) (hs : m.staticFacts) (hi : m.init) (hv : m.stateInv) : m.X_inv := by sorry
theorem X_step (m) (hs : m.staticFacts) (hv : m.stateInv)
    (hv' : (Uso800.Shift.shift m 1).stateInv) (hp : m.X_inv) (hst : m.step) :
    (Uso800.Shift.shift m 1).X_inv := by sorry
theorem X (m) (h : m.facts) : m.X := by         -- sorry なし: X_init と X_step から帰納法で閉じる
  obtain ⟨hs, hi, hall⟩ := h
  have key : ∀ j, (Uso800.Shift.shift m j).X_inv := by
    intro j; induction j with
    | zero => …  exact X_init m hs hi h0
    | succ j ih => …  exact X_step (Uso800.Shift.shift m j) hs … ih …
  exact key
```

- 利用者が証明するのは `X_init` と `X_step` の 2 つだけ。`X_step` の `hst` は 1 歩の遷移（stutter も含む）。前後の両方の状態の制約（`hv`・`hv'`）は、`check inductive` の `step`（両方の状態に構造・`invariant` を課す）と同じ
- `check inductive X` の結果は、補題と本体の注釈に書く: 範囲内で帰納的／**帰納的でない（step の CTI）: 到達できない状態から崩れる。`P` を強めた不変条件が要るかもしれない**／帰納的でない（base の CTI）: `init` が `P` を満たさないので表明そのものが偽の可能性が高い／`check inductive` が書かれていない（未検査）。**CTI は反例ではないので、骨組みは書く**（`example` には変えない）
- 範囲内で帰納的でも、無界の証明が楽とは限らない（`X_init`・`X_step` は Lean での証明が要る）。`X` が `sorry` なしなのは、2 つの補題を認めたときの帰納法の部分だけ
- 名前: `X` は表明の名前。補題と `P` の定義は `X_init`・`X_step`・`X_inv`（`Mutex` の表明なら `Mutex_init`・`Mutex_step`・`Mutex_inv`。衝突したら番号）

### 12.6 対象外・診断（`E0611` の意味の変更）

| 論点 | 扱い |
|---|---|
| `check deadlock`・`check inductive` の CTI | 有限の道（ラッソではない）なので書き出さない。注釈（結果の一覧と定理の注釈）で知らせる。`check deadlock` はもともと書き出さない |
| 集合・`lone`・`some` の引数を取る操作 | ~~`step` の `∃ s : α → Bool, …` は `Decidable` が見つからないので、時相の反例・例は書き出さない（`temporal_decidable`）。定理の文だけは書く~~ **Round 15 で書き出せるようにした**（範囲の部分集合の列挙 `Uso800.subsetFns`。15.1 節） |
| 文字列 | Round 12 のまま（`E0602`）だったが、Round 14（13 章）で書き出せるようにした（`strs`・`lit_k` は時刻によらない静的なフィールド。`var` のフィールドが文字列を持ってもよい） |
| `E0611`（警告） | 意味を「時相の反例を書き出せない（有限の道・~~集合を引数に取る操作~~）」に変更。その表明は定理にしない（集合を引数に取る操作は Round 15 で書き出せるようにしたので、有限の道だけ） |

### 12.7 テスト

- 差分テスト（`lean_difftest`）: 時相の題材すべて（`temporal_specs`・`alloy_trace`・`alloy_classics` の状態遷移のもの・`examples/order.uso`・`crates/uso800-lean/tests/temporal_specs`）の反例・例を `decide` で確かめる。**結果は 12.8 節**
- 感度の確認（`lean_rejects_mutated_lasso_counterexamples`）: 元の例は通るが、ラッソの戻る位置を 0 にずらす／状態の中身を入れ替えると、Lean の `decide` が落ちる
- 骨組み（`inductive_skeleton_closes_with_hand_proved_lemmas`）: `invariant_follows.uso`（表明が invariant から出る）で、書き出したまま `sorry` が補題 2 つだけ、補題を手で証明すると全体が `sorry` なし（`#print axioms` に `sorryAx` が出ない）
- 縮約の補題（`lasso_lemmas_depend_on_no_sorry_or_native_code`・`lasso_library_has_no_sorry_axiom_or_native_decide`）: `Lasso.lean` に `sorry` などがなく、補題とインスタンスが依存する公理は `propext`・`Quot.sound` だけ
- 書き出しのテスト（`export`）: Order の反例・例が書き出される、骨組みの形（`mutex_inductive`・`chain_inductive`）、他の形の表明は骨組みにしない

### 12.8 差分テストの結果

`lean_difftest` は、題材（結果つきの書き出し）と、整数の題材・`examples`・`alloy_classics` の結果なしの書き出しを Lean でコンパイルし、反例・例を `decide` で確かめる。Round 14 で、時相の仕様の反例・例も `decide` で確かめるようにした。

| 項目 | Round 13 | Round 14 |
|---|---|---|
| Lean でコンパイルした題材 | 228 件 | 232 件（`crates/uso800-lean/tests/temporal_specs` の 4 件を追加） |
| `decide` で確かめた反例・例 | 263 件 | 345 件（うち時相の反例・例が 82 件） |
| 除外 | 17 件 | 17 件（同じ。型検査が通らない診断用の題材 15 件、文字列 1 件、`decide` が重い `specs_arrow_mults` 1 件） |
| 食い違い（評価器と Lean の意味の違い） | 0 件 | 0 件 |

- 時相の反例・例 82 件の内訳: `alloy_classics`（hotel・mutex・philosophers・leader_ring・river_crossing）、`alloy_trace`（A05・C04・P01・S09・T01〜T04・T07・X03・X09）、`temporal_specs`（frame・init_only・lasso_ops・stutter_on・var_sigs）、`examples/order.uso`、整数と時相の題材（`int_specs_temporal*`・`leanint_account`）、`crates/uso800-lean/tests/temporal_specs/until_after`（入れ子の `always`・`eventually`・`after`・`until`）。`var` の sig の題材（`var_sigs`）と整数の題材も通る
- 時相の仕様のうち、書き出せなかった反例・例は 0 件。除外が残るのは、ラッソでない有限の道（`check deadlock`・`check inductive` の CTI。もともと書き出さない）と、集合を引数に取る操作のある仕様（`deadlock_set_param`。反例・例がない題材で、定義と定理の型検査だけ通す）
- 差分テストが食い違いを見つけられることは、感度の確認で確かめた（12.7 節）: ラッソの戻る位置のずらし・状態の入れ替え・状態を空にする変異の 5 件が、すべて Lean の `decide` で落ちる
- 速さ: 時相の反例・例も、重いもので数秒〜十数秒（`alloy_classics_mutex_peterson` 約 15 秒）。全体は約 85 秒（release。Round 13 は約 70 秒）
- 書き出し側の誤り・評価器との食い違いは、実装の途中で 2 件見つけて直した: (1) 述語の呼び出しに `m_1.shift 1` と書くと、`Lasso` の証拠が `Uso800.Shift.shift` の形でないと見つからない（`Uso800.Shift.shift m 1` と書くことにした）、(2) 集合を引数に取る操作のある仕様は `step` の `Decidable` が見つからない（`temporal_decidable` で、その仕様の時相の `Decidable` を付けない）。uso800 の評価器の側の食い違いは 0 件

### 12.9 まだやっていないこと・確認したいこと

- ~~文字列、整数と原子が混ざる `univ`~~（Round 14 の 13 章で書き出せるようにした）、`Relation.TransGen` との同値の補題（別の担当）
- ~~集合を引数に取る操作のある仕様の時相の反例~~（Round 15 で、範囲の部分集合の列挙で書き直して書き出せるようにした。15.1 節）
- 確認したいこと: (1) 時相の式を「ずらした値の上の述語」の形に変えたこと（12.2 節。Round 12 の `(i : Nat)` を取る形から、読む人にとって違いが出る）。(2) 骨組みの補題の仮定の形（`staticFacts`・`stateInv`・`hv'`・`hst` に stutter を含める）でよいか。(3) `X_step` で stutter を除いて、本体で stutter を自動で閉じる案（`P` が `var` の値だけによる式なら閉じられるが、`var` の sig の存在も絡むので見送った）。(4) ~~整数の仕様（`X_neg` がある表明）の骨組み~~（Round 15 で書き出せるようにした。15.2 節）


## 13. 文字列と、整数の混ざる宇宙（Round 14）

Round 12・13 で「まだ書き出せない」としていた 2 つを書き出せるようにしました。意味は uso800 の評価器（`crates/uso800-core/src/eval.rs`）と同じです。細部は、断りがなければ **[案]** です。

- 文字列: リテラルごとに別々の原子、`String` は**そのコマンドから届く**リテラルの集合（Round 7・8・11 の決定）、比較は原子の等しさ
- 整数と原子が混ざる宇宙: `Int` の集合などを使う仕様で、`univ`・`iden`・`Sig + Int` の列に整数の原子が入る（Round 13 では `E0601`）

### 13.1 できたこと

| 部品 | 中身 |
|---|---|
| 文字列の書き出し | 構造体に `String` の集合 `strs : α → Bool` とリテラルごとの原子 `lit_k : α`。文字列の原子は sig の原子と同じ型 `α` で、宇宙 `m.univ` に入る（13.2 節）。`E0602` はなくした（欠番） |
| コマンドごとの文脈 `strCtx` | `String` に入るのは、そのコマンドから届くリテラルだけ（Round 11 の直し）。どのコマンドも同じなら `facts` に入れ、違うときは定理・反例の文に仮定として足す（13.3 節） |
| 混ざる列 | 整数と原子が同じ列に混ざるときだけ、その列の型を `α ⊕ BitVec N` にする（`K::M`）。宇宙の全体は `m.allM`（13.4 節）。読みやすくする小さな補助 `Uso800.onA`・`onI`（`lean/Uso800/Int.lean`） |
| 反例・例 | 文字列の原子を `Fin n` に含める。混ざる列の値は `(0, 原子の番号)` か `(1, 整数の値)` の鍵で表す（13.5 節） |
| 診断 | `E0601` の対象を縮めた（13.6 節）。`E0602` は欠番 |
| テスト | 文字列・混ざる宇宙の題材 18 件（書き出し側で足した 11 件: `crates/uso800-lean/tests/string_specs` 8 件・`int_specs/univ*.uso` 3 件、uso800 の `string_specs` 6 件、`alloy_trace/S11`）、感度の確認 3 本（13.7 節） |

### 13.2 文字列の表し方

```lean
structure UniqueInst (α : Type) (N : Nat) where
  univ : List α
  User : α → Bool
  /-- `String`: 文字列の原子の集合（そのコマンドから届く文字列リテラルだけ。`strCtx` で決まる） -/
  strs : α → Bool
  /-- 文字列のリテラル "bob" の原子（リテラルごとに別の原子） -/
  lit_0 : α
  /-- 文字列のリテラル "amy" の原子（リテラルごとに別の原子） -/
  lit_1 : α
  name : α → α → Bool
```

| 論点 | 扱い |
|---|---|
| 原子の型 | 文字列の原子は sig の原子と同じ型 `α` の値（構造体に `lit_k : α`）。文字列の中身（`"bob"`）は、コメントにだけ出る（`"` `\` 改行は逃がし、`/-` `-/` は崩す）。Lean の `String` 型は使わない。uso800 の文字列は「リテラルごとの原子」で、文字の並びを扱わない（`concat` などもない）ので、原子の等しさだけで足りる |
| `"bob"` | `m.lit_0`（そのリテラルの原子。同じ文字列は同じ `lit_k`。番号は仕様に出る順。名前は `dn` が割り当てるので、sig の名前が `lit_0` でも取り違えない） |
| `String` | `m.strs`（1 項の関係。`one`・`lone`・`some` や `in`・`=`・`#String` の意味は sig と同じ） |
| 宇宙の分割 | 宇宙の原子は、ちょうど 1 つの最上位の sig か `String` に属する（`List.count true [m.User a, m.strs a] = 1`）。文字列の原子は sig の原子と別。`var` の sig があるときは高々 1 つ（文字列の原子は状態によらず宇宙にある） |
| `univ`・`iden` | `m.univ` に文字列の原子が入っているので、そのまま。`var` の sig があるときの `univ` は「その時刻の最上位の sig の和 ∨ `m.strs`」 |
| フィールドの型 | `name: one String` は `∀ t0 ∈ m.univ, ∀ t1 ∈ m.univ, m.name t0 t1 = true → m.User t0 = true ∧ m.strs t1 = true` と多重度。ほかのフィールドと同じ |
| 引数 | 文字列のリテラルは原子 1 つなので、`one` の引数に渡せる（`named[p, "bob"]` は `m.named p m.lit_0`。述語の引数は `(s : α)`）。10.3 節の「呼び出しがすべて原子を渡すときだけ原子の引数」の規則に、リテラルを足した |
| 文字列の値の整数への変換 | 整数でない原子は値を持たないので、和は 0（Round 13 の `int_of_rel` と同じ）。`#String` は個数 |

文字列を使わない仕様は、今までの書き出しと同じ（フィールドも定義も増えない。`lean/Examples/*.lean` は変わらない）。

### 13.3 コマンドごとの文脈（`strCtx`）

uso800 は、コマンドから届く式（全部の `invariant`・`init`・`action`・フィールドの型、コマンドの目標、そこから呼ばれる述語と関数の本体。`run.rs` の `scan` と同じ規則）に出てくる文字列リテラルだけを、そのコマンドの `String` の原子にする（Round 11）。同じ仕様でも、`check A` と `check B` で `String` の中身が違うことがある（`#String = 1` が `check A` では成り立ち、`check B`〔`"b"` を使う〕では成り立たない）。Lean の構造体は 1 つなので、この違いを**文脈**の `Prop` で表す。

```lean
/-- 文字列の原子: `String` に入るのは、このコマンドから届く文字列リテラル（"bob", "amy"）だけ。リテラルはそれぞれ別の原子で、宇宙に入る。 -/
def strCtx (m : UniqueInst α N) : Prop :=
  ([m.lit_0, m.lit_1].Nodup) ∧
  (∀ a ∈ m.univ, m.strs a = true ↔ (a = m.lit_0 ∨ a = m.lit_1)) ∧
  (m.lit_0 ∈ m.univ) ∧ (m.lit_1 ∈ m.univ)
```

| 場合 | 書き出し |
|---|---|
| すべての目標（表明・テスト・`check`/`run` のブロック・`run` の述語）で届くリテラルが同じ | `strCtx` は 1 つで、`facts` に入れる（時相の仕様は `staticFacts`）。定理の形は今までどおり `(h : m.facts)`。典型（`invariant` にだけリテラルがある仕様）はこちら |
| 目標によって違う | 違いごとに `strCtx_1`・`strCtx_2` … を定義し、定理に仮定 `(hs : m.strCtx_k)` を足す（`facts` には入れない）。反例・例の文は `cex.facts ∧ cex.strCtx_k ∧ …`。定理の注釈に、`hs` の意味を 1 行書く。帰納法の骨組み（12.5 節）は書かない（補題が文脈の仮定を持たないので） |
| 目標に届かないリテラル | その目標の文脈では `String` に入らない。原子の値は何でもよい（構造体のフィールドには値が要るので、反例では先頭の原子にする。原子が 1 つもない反例は、型を `Fin 1`・宇宙を空リストにする） |

[案]: 文脈を構造体に入れず、`facts` を目標ごとに作る案もあったが、述語・関数・invariant の定義は目標によらず 1 つなので、構造体の `strs` を変える形にした。

### 13.4 整数と原子が混ざる列（`univ`・`iden`・`Sig + Int`）

Round 13 の「整数は `BitVec N`、原子は `α`」を変えず、**混ざる列だけ** `α ⊕ BitVec N`（`Sum`）にする。整数の原子が宇宙に入る仕様（`Int` の集合・整数のフィールドなどを使う。`Gen::int_atoms`）の次の列が対象。

| 式・型 | 列の種類 |
|---|---|
| `univ`・`iden`、`ColType::Univ` のフィールドの型・引数・戻り値、`Sig + Int` などの型 | 混ざる（`K::M` = `α ⊕ BitVec N`） |
| sig・文字列・それらの `+` | `α`（`K::A`） |
| `Int`・整数のフィールドの列・`x: Int` の量化子 | `BitVec N`（`K::I`） |

| 論点 | 扱い |
|---|---|
| 宇宙の全体 | 名前空間に `def allM (m) : List (α ⊕ BitVec N) := m.univ.map Sum.inl ++ (allBV N).map Sum.inr` を足す（混ざる列を使うときだけ）。`all x: univ | …` は `∀ x ∈ m.allM, …`。`univ` 自体は定数 `true`（`m.allM` の値はすべて宇宙の原子）。`var` の sig があるときは `Sum.elim (その時刻の sig の和) (fun _ => true)` |
| `+`（和）・`=` | 列の種類が違えば、両辺を混ざる列に持ち上げる |
| `&`・結合 `>>`・`<:`・`:>` | 混ざる列の側を、相手の種類に**狭める**（`Sum.inl`・`Sum.inr` で包んで渡す）。結果の列は狭い方（`A & M` は `A`）。`A` と `I` は交わらない（空） |
| `-`（差）・`in` | 左辺の種類に右辺を合わせる（右辺が `M` なら狭める、左辺が `M` なら右辺を持ち上げる） |
| 整数への変換 | 混ざる列の集合を整数として使うと、整数の側だけを足す（原子の側は 0。Round 13 の `ofSet`） |
| 引数 | 混ざる列の引数は、原子 1 つの引数にはせず関数 `(x : (α ⊕ BitVec N) → Bool)` で渡す（`run isInt` の例の引数も関数） |

**読みやすさ**（[案]。定理の文を人が読む前提で）:

```lean
-- 持ち上げを毎回 `Sum.elim (fun t => …) (fun _ => false) x` と書くと読みにくいので、次の形で書く
def check_0 … : Prop :=            -- all x: univ | x in Acct + Int
  ∀ x ∈ m.allM, ((Uso800.onA m.Acct x) || x.isRight) = true
```

- `Uso800.onA f x`（原子の側だけ `f`、整数の側は偽）・`Uso800.onI g x`（整数の側だけ）。`Int` 全体のような定数は `x.isLeft`・`x.isRight`。1 項の名前だけの関係でなければ `Sum.elim` のまま
- 混ざる列を作るのは、`univ`・`iden`・`Sig + Int` など**必要なところだけ**。整数の原子が宇宙に入らない仕様（`Int` を名指ししない）は、Round 13 までと同じで `α` だけ。`A + Int` の結合・交わりは狭めて、整数の全部の値（`2^N` 個）を数えない
- 整数と原子が同じ列に入るのは Lean 側の型の都合で、uso800 の宇宙（原子の番号）と同じ集合を表す。反例では、整数の側の値は具体的なビット幅 `N`（調べた幅）の `BitVec` になる

### 13.5 反例・例

```lean
def cex_run_0 : UniqueInst (Fin 4) 4 where
  univ := List.finRange 4
  User := fun a => [0, 1].contains a.val
  strs := fun a => [2, 3].contains a.val                  -- 文字列の原子（sig の原子のあとに番号を振る）
  lit_0 := (2 : Fin 4)                                    -- "bob" の原子
  lit_1 := (3 : Fin 4)                                    -- "amy" の原子
  name := fun a0 a1 => [(0, 3), (1, 2)].contains (a0.val, a1.val)
example : cex_run_0.facts ∧ cex_run_0.run_0 := by decide
```

- 原子 `Fin n` は、sig の原子 → 文字列の原子の順（uso800 の宇宙の順）。注釈に `0 = User$0, 2 = String$0, …` の対応を書く
- 混ざる列の値は、`[(0, (3 : Int)), (1, (-2 : Int))].contains (鍵)` の形（`(0, 原子の番号)`・`(1, 整数の値)`）。型は `(Fin n ⊕ BitVec bits)`
- 時相の反例（ラッソ）も、文字列の原子は状態によらず同じ（`strs`・`lit_k` は静的なフィールド）

### 13.6 診断（`E0601`・`E0602`）

| コード | 意味（Round 14） |
|---|---|
| `E0601` | 整数まわりで、まだ書き出せない形: ~~(1) 整数を含む列がある関係の `^`・`*`（混ざる列を含む）~~（Round 15 で書き出せるようにした。15.3 節）、(2) 時相演算子を条件にした整数の条件式、(3) 整数の列が 2 つ以上ある関係を整数として使う式、(4) 整数の引数で行を指す操作のフレーム、~~(5) `univ`・`iden` を使うコマンドで、uso800 の宇宙に整数の原子が入らない場合~~（Round 15 で書き出せるようにした。構造体の `ints : Bool` とコマンドの文脈 `ctx_k`。15.3 節。Round 14 までは、uso800 が整数の原子を「コマンドから届く式」で決める〔Round 11 の「意味の違い」2〕のに Lean の宇宙は仕様全体で決めるので、宇宙がずれるため断っていた） |
| `E0602` | 欠番（Round 12・13 は「文字列を使う仕様は書き出せない」だった） |
| `E0603`・`E0610`・`E0611` | 変更なし |

### 13.7 テスト

- 書き出しの単体テスト（`crates/uso800-lean/tests/export.rs`）: 文字列の構造体・宇宙の分割・`strCtx`（`facts` に入る場合と仮定の場合）・特殊文字・反例の番号付け・`Sum` の列・`allM`・`^` の `E0601`・宇宙の違いの `E0601`
- 差分テスト（`lean_difftest`）: これまで除外していた文字列の題材（`alloy_trace/S11`・uso800 の `string_specs`）と、書き出し側で足した文字列・混ざる宇宙の題材（`crates/uso800-lean/tests/string_specs`・`int_specs/univ*.uso`）の反例・例をすべて `decide` で確かめる。結果は次の表
- 感度の確認（3 本）:
  - `lean_rejects_mutated_string_atoms`: 反例の 2 つのリテラルの原子を取り違える・同じ原子にする・`String` の集合を空にすると、Lean の `decide` が落ちる（5 件。`check` の反例は、届くリテラルが `"x"` だけなので「同じ原子にする」は効かない。そのリテラルは文脈に入らないから）
  - `lean_rejects_wrong_string_context`: 反例を別のコマンドの文脈 `strCtx_k` で検査する・`String` を空にすると落ちる（2 件）
  - `lean_rejects_universe_without_int_atoms`: `m.allM` から整数の原子を落とすと、整数の原子が鍵の反例が落ちる

| 項目 | Round 14（前半。時相） | Round 14（文字列・混ざる宇宙） |
|---|---|---|
| Lean でコンパイルした題材 | 232 件 | **264 件** |
| `decide` で確かめた反例・例 | 345 件 | **403 件**（うち文字列の題材 47 件〔uso800 の `string_specs` 13・`S11` 2・書き出し側 32〕、整数の原子が宇宙に入る題材 11 件〔`univ*.uso`。`mixed_univ.uso` は文字列の題材に数えた〕） |
| 除外 | 17 件 | **16 件**: 型検査が通らない診断用の題材 15 件（`*_unsupported`・`*_diag`）、`decide` が重い `specs_arrow_mults` 1 件。**文字列を理由にした除外は 0 件**（`alloy_trace_S11` を通した） |
| 食い違い（評価器と Lean の意味の違い） | 0 件 | **0 件** |

実装の途中で見つけた書き出し側の誤り・設計上の穴:

1. `Sum.inr x` を型の注釈なしで `Sum.elim` の引数にすると、Lean が `α` を決められない（`don't know how to synthesize implicit argument`）。`(Sum.inr x : α ⊕ BitVec N)` と注釈を付けた（差分テストの Lean のコンパイルで見つかった）
2. 整数の原子が宇宙に入るかをコマンドごとに決める uso800 と、仕様全体で決める Lean がずれる場合（13.6 節 (5)）。コマンドごとの走査（`Gen::reach_of`）で検出して `E0601` にした。差分テストの題材には、この形はなかった
3. 感度の確認で、`check` の反例に対して「2 つのリテラルを同じ原子にする」変異が通った。**変異の設計の誤り**で、そのコマンドの文脈に入らないリテラルは値が自由なため（13.3 節）。uso800 の評価器の食い違いではない。変異の対象を文脈に入るリテラルに限った

### 13.8 まだやっていないこと・確認したいこと

- 文字列の中身（長さ・連結・部分文字列）は uso800 にもない。Lean の `String` との対応は要らない
- ~~整数の原子の有無をコマンドごとに変える（13.6 節 (5)）~~: Round 15 で、構造体に `ints : Bool` を足し、`allM` と文脈に入れて書き出せるようにした（15.3 節）
- ~~混ざる列を含む関係の閉包（`E0601`）~~（Round 15 で書き出せるようにした。15.3 節）、`Relation.TransGen` との同値の補題（Round 14 の 14 章で済み）
- 文脈が目標ごとに違う仕様の、帰納法の骨組み（12.5 節。いまは書かない）
- 確認したいこと: (1) 文字列の原子を `α` の値（`lit_k`）にして、文字列の中身をコメントにだけ出す形でよいか（Lean の `String` を使う案もあるが、uso800 に文字列の演算がないので原子の等しさで足りる）。(2) コマンドごとに違う文脈を定理の仮定 `(hs : m.strCtx_k)` として足す形でよいか（どのコマンドも同じなら `facts` に入れるので、典型の仕様の定理の形は変わらない）。(3) 混ざる列を `α ⊕ BitVec N` にして、`univ` を `m.allM` の上で量化する形でよいか（Alloy は整数の原子を常に宇宙に入れる。uso800 は `Int` を名指ししたときだけ。Round 11 の「意味の違い」2 の確認の続き）。(4) `Uso800.onA`・`onI` を足したが、`lean/Uso800/Int.lean` の中でよいか（`Rel.lean` は変えていない）

## 14. TransGen の補題と #uso800（Round 14）

状態: 実装済み。細部は **[案]**（推奨の案で進めた。最後にまとめて確認する）。書き出し（`crates/uso800-lean/src`）は変えていない。

### 14.1 `Rel.closure` と `Relation.TransGen` の同値（`lean/Uso800/RelLemmas.lean`）

`sorry`・`axiom`・`native_decide` なしで証明した。`#print axioms` は `[propext, Classical.choice, Quot.sound]` だけ
（`Tests/RelLemmas.lean` の `#guard_msgs` が一覧の完全一致を見る。`lake build` が通ること自体がテスト）。

```lean
theorem Uso800.Rel.closure_iff_transGen {α : Type} [DecidableEq α]
    (u : List α) (r : α → α → Bool) (hr : ∀ x y, r x y = true → y ∈ u) (a b : α) :
    Rel.closure u r a b = true ↔ Relation.TransGen (fun x y => r x y = true) a b

theorem Uso800.Rel.closure_iff_transGen_of_univ … (hu : ∀ x, x ∈ u) (a b : α) :
    Rel.closure u r a b = true ↔ Relation.TransGen (fun x y => r x y = true) a b
```

- **前提の形** [案]: 「関係が宇宙の外へ辺を出さない」（`hr : ∀ x y, r x y = true → y ∈ u`）だけ。宇宙が全原子を含む（`∀ x, x ∈ u`）なら自動で成り立つので、`_of_univ` の形も添えた。始点 `a` が宇宙の中にある必要も、`u` に重複がないこともいらない
- **前提が要ること**: `u = [0]`・辺 `0 → 1` では、`TransGen` は `1` に届くが `closure` は届かない（`Tests/RelLemmas.lean` に `decide` の反例）
- **証明の筋**: `reach` を「1 歩の関数の `|u|` 回の繰り返し」に直し、(a) 入る原子はすべて `TransGen` で届く（帰納法）、(b) `k` 回目の集合は「`r` で閉じている」か「宇宙の中の大きさが `k + 1` 以上」（`k` で帰納法）。`k = |u|` なら大きさが `|u|` を超えられないので閉じている。閉じた集合は初期値を含むので、`TransGen` の帰納法で全部入る。最短路の長さの議論（鳩の巣原理）は使わない
- **反射推移閉包**: Lean の core に `ReflTransGen` がない（Mathlib のもの）ので、`Rel.ReflTransGen r a b := a = b ∨ Relation.TransGen r a b` を定義し、`rclosure_iff_reflTransGen`（`_of_univ` つき）を示した [案]
- 添えた補題: `closure_of_step`（1 歩）、`closure_trans`・`closure_tail`（推移性）、`mem_of_closure`・`not_closure_of_not_mem`（宇宙の外へは届かない）、`rclosure_of_closure`・`rclosure_refl`
- **使い方の例**（`lean/Tests/PermAcyclic.lean`。`Examples.Perm` を import）: `NoRoleCycle`（`no r: Role | r in r >> ^parent`）から、`TransGen` の言葉で「ロールの継承は循環しない」（`role_inherit_acyclic`）を `sorry` なしで示す。書き出した定理の証明では、`Rel.closure …` を含む前提・結論を、この補題で `TransGen` に書き直してから、`TransGen` の帰納法や推移性で進める

### 14.2 `#uso800`（`lean/Uso800/Command.lean`）

```lean
import Uso800

#uso800 check "examples/perm.uso"                       -- ファイルの check をすべて
#uso800 check "examples/perm.uso" "StaffCannotReadSecret"   -- コマンド名（か番号）を選ぶ
#uso800 run   "examples/perm.uso"
#uso800 test  "examples/perm.uso"
#uso800 parse "examples/perm.uso"
```

`uso800 <sub> <file> --json` を `IO.Process.output` で呼び、結果 JSON（正本）を `Lean.Json` で読んでメッセージにする。

| 結果 | メッセージ |
|---|---|
| `ok`（反例なし） | info。範囲（スコープ、`exactly`、ビット幅、ステップ数）と「有界の検査」であること |
| `violation`・`unsat`・`deadlock` | warning。ヒントと、反例の関係（時相はトレースの状態数とループ先） |
| `sat`（例あり） | info |
| 仕様の誤り（`diagnostics`）・未対応・`internal_error` | error（診断の符号・文面・位置） |
| `timeout`・`resource_limit` | warning |
| `test` の合格・失敗 | info・error |

- **バイナリの探し方** [案]（`bv_decide` が `lean` の隣の `cadical`、次に PATH を探すのと同じ考え方）: (1) `set_option uso800.bin "…"`、(2) 環境変数 `USO800_BIN`、(3) `lean` の実行ファイルの隣、(4) `PATH`。(1)(2) は、指した場所になければほかへ進まずエラー。見つからなければエラーで、探した場所と入れ方を出す。`set_option uso800.optional true` なら警告にして飛ばす（CI などで `uso800` がなくても通したいファイル用）
- **副作用** [案]: `#eval` と同じで、ファイルがコンパイルされるたびに `uso800` が走る（結果のキャッシュはしない。仕様が変わったのに古い結果が出るほうが危ないため）。`lake build` の対象（`defaultTargets`）には `#uso800` を書いたファイルを入れないので、`uso800` のない CI で `lake build` は壊れない。`Uso800.lean` は `Uso800.Command` を import する（`import Uso800` で使える）
- 相対パスの `.uso` は、Lean を走らせている場所（`lake build` なら `lean/`）、なければその `.lean` ファイルのある場所から探す [案]
- `test`・`parse` にはコマンド名（2 つ目の文字列）を付けられない（`check`・`run` だけ。付けるとエラー）
- 反例をその場で `decide` するところまではしない（書き出しは `uso800 lean` の役目）

### 14.3 テスト

- `lake build`（`Tests` も既定の対象）: 補題が通る、公理の一覧、前提を外すと崩れる例、`PermAcyclic`
- `crates/uso800-lean/tests/lean_command.rs`: 実際の `uso800` のバイナリで `lake env lean` を走らせ、反例あり（warning と範囲）・反例なし（info と範囲）・仕様のエラー（error と位置）・バイナリなし（error と探した場所／optional で warning）・`set_option uso800.bin` の優先・`run`/`test`/`parse`/コマンド名の選択を確かめる。補題のファイルが `sorry` なしで通ることも確かめる。`lake` が見つからなければ飛ばし、`USO800_LEAN=1` のときは必須
- CI の `lean` ジョブで回る（`USO800_LEAN=1 cargo test -p uso800-lean --release`）

### 14.4 まだやっていないこと・確認したいこと

- 確認したいこと（[案] のまま進めた点）: 14.1 の前提の形と `ReflTransGen` の自前定義、14.2 のバイナリの探し順・毎回実行・optional の扱い、`#uso800` の書式（種類は識別子、コマンド名は 2 つ目の文字列）
- 結果の `core`（矛盾の原因）や `--json` の `stats` は出していない。`Lean.Json` で読む部分は `Uso800.Cmd.render` に集めてあるので、増やすのは容易
- 反例の関係の表示は原子の id のまま（`Role$0`）。`label` での表示に変える案がある


## 15. Round 15 の残り（集合を引数に取る操作・整数の骨組み・混ざる列の閉包・MCP の `lean_export`）

12.9・13.8 の「まだやっていないこと」を進めた。以下の細部は、断りがなければ **[案]** です。

### 15.1 集合を引数に取る操作の時相の反例・例

`action flip[s: some A]`・`set`・`lone` の引数は、これまで `step` の中で `∃ s : α → Bool, …` と書いていた。この形は `Decidable` が見つからず、その仕様の時相の反例・例は書き出さなかった（`E0611`）。

```lean
-- Round 15: 範囲 `A` に入る原子の部分集合を列挙して存在量化する
(∃ s ∈ Uso800.subsetFns (m.univ.filter fun t14 => m.A t14), (∃ t15 ∈ m.univ, s t15 = true) ∧ (m.flip_some s)) ∨
(∃ s ∈ Uso800.subsetFns (m.univ.filter fun t16 => m.A t16), (m.reset s)) ∨ …
```

| 論点 | 扱い |
|---|---|
| `Uso800.subsetFns`（`lean/Uso800/Rel.lean`） | `subsetFns u` は `u` の部分リストを `β → Bool` の関数（`u` の外は偽）にして並べたリスト（`2 ^ u.length` 個）。`subsetsOf` は部分リストの列挙。`sorry` なしの 2 つの `def` だけで、補題は要らない |
| 意味が同じこと | 元の `∃ s : α → Bool, (∀ v ∈ m.univ, s v → 範囲 v) ∧ 多重度 ∧ …` は、`s` が `m.univ` の外でどう振る舞っても、量化子がすべて `m.univ` で縛られているので、結果は `s` の `m.univ` への制限だけで決まる。範囲に入る原子の部分集合を列挙すれば、すべての制限が尽くされる。範囲の条件（`s v → 範囲 v`）は、列挙する原子を範囲に入るものに絞ったので要らない。多重度（`one`・`lone`・`some`）は今までどおり `s` の条件として足す。**この同値は補題にしていない**（書き出す式の形の議論）。差分テストの評価器との照合で確かめる |
| 整数・混ざる列の範囲 | 範囲の列の種類に合わせて `allBV N`（`BitVec N`）・`m.allM`（`α ⊕ BitVec N`）を絞る。`2 ^ (2 ^ N)` 個の部分集合になるので、整数の集合を引数に取る操作は `decide` が重い（小さい幅だけ） |
| `Decidable` | `temporal_decidable`（集合を引数に取る操作があると時相の `Decidable` を付けない）をやめた。`facts`・`step` の `Decidable` は常に付く |
| `E0611` | 有限の道（`check deadlock`・`check inductive` の CTI）だけ |
| 速さ | 部分集合の数が `2 ^ |範囲|`。原子 4 つ・操作 3 つで `decide` は 1 秒以内（`set_param_trace.uso`） |

### 15.2 整数の仕様の帰納法の骨組み

`always P` の表明で、整数の演算で桁あふれ・0 での除算がありうる（偽の側 `X_neg` がある）ものも、骨組みにする。12.5 節との違いは `X_inv` の意味だけ。

```lean
-- P の偽の側（定義されていて偽）が、いまの状態で成り立たない。P は真か、桁あふれ・0 での除算で未定義
def X_inv {α} {N} [DecidableEq α] (m : S α N) : Prop := ¬ (∃ a ∈ m.univ, … = some false)
theorem X_init {α} [DecidableEq α] (N : Nat) (hN : 1 ≤ N) (m : S α N) (hs : m.staticFacts) (hi : m.init) (hv : m.stateInv) : m.X_inv := by sorry
theorem X_step … (hp : m.X_inv) (hst : m.step) : (Uso800.Shift.shift m 1).X_inv := by sorry
theorem X … (h : m.facts) : ¬ m.X_neg := by     -- 本体: 帰納法で key を作り、Eventually の証拠と矛盾させる
  …
  intro hneg
  obtain ⟨j, hj⟩ := hneg
  exact key j hj
```

- 結論は 11.4 節と同じ `¬ m.X_neg`（uso800 の「反例なし」は、定義されていて偽になる解がない、なので）。`X_inv` を「`P` が真」ではなく「`P` の偽の側が成り立たない」にしたのは、桁あふれで未定義になる状態でも `X_neg` は成り立たないので、`P` が真の状態に限ると帰納法が余計に強くなりすぎるため
- 補題は幅 `N` と `hN` を引数に取る（11.5 節と同じ。「すべての幅で成り立つ」を主張する）。本体は `X_init N hN …`・`X_step N hN …` で呼ぶ
- `X_init`・`X_step` の `sorry` だけが残り、本体は `sorry` なし。偽の側がない（桁あふれがありえない）整数の表明は 12.5 節と同じ形
- 手で証明した例（差分テスト `int_inductive_skeleton_closes_with_hand_proved_lemmas`）: 表明が invariant `NonNeg`（`a.bal >= 0`）そのもののとき、補題は invariant の「真の側」と「偽の側」の矛盾（`some true = some false`）から出る。補題 2 つを手で埋めると全体が `sorry` なしで通り、本体の公理は `propext`・`Quot.sound` だけ
- 文脈（文字列・整数の原子の有無）がコマンドごとに違う仕様は、今までどおり骨組みにしない（`ctx_per_goal`）

### 15.3 混ざる列の閉包と、整数の原子の有無がコマンドごとに違う場合

**閉包 `^`・`*`**（`E0601` の (1) を解消）。`Rel.closure`・`Rel.rclosure` は元から原子の型 `α` について多相なので、宇宙のリストと関係を差し替えるだけで書ける。

| 関係の列 | 閉じる宇宙 |
|---|---|
| 原子 × 原子（今までどおり） | `m.univ` |
| 整数 × 整数（`Int -> Int` の行など） | `allBV N`（`BitVec N`） |
| 混ざる列・原子 × 整数（`A + Int`・`A -> Int` など） | 両列を `α ⊕ BitVec N` に上げて `m.allM` |

- 原子と整数は交わらない（`Sum.inl` と `Sum.inr`）ので、`A -> Int` の閉包は元と同じ（整数の先へは進めない）。uso800 の評価器（宇宙の原子の上の行列）と同じ
- `Rel.closure` と `Relation.TransGen` の同値の補題（14 章）は `α` について多相なので、`α ⊕ BitVec N` の上でもそのまま使える

**整数の原子の有無がコマンドごとに違う**（`E0601` の (5) を解消）。uso800 は、コマンドから届く式に `Int` の集合などがあるときだけ宇宙に整数の原子を入れる（Round 11 の「意味の違い」2）。`univ`・`iden` を使うコマンドのうち整数の原子が入らないものがある仕様だけ、次の形にする。

```lean
structure UCInst (α : Type) (N : Nat) where
  univ : List α
  ints : Bool        -- 整数の原子が宇宙に入るか（`ctx_k` で決まる）
  …
def allM … := m.univ.map Sum.inl ++ (if m.ints then (allBV N).map Sum.inr else [])
def ctx_1 … : Prop := m.ints = false      -- コマンドの文脈（文字列の文脈 `strCtx_k` と同じ仕組み。両方あれば 1 つの `ctx_k` に入る）
theorem check_0 … (h : m.facts) (hs : m.ctx_1) : …
example : cex.facts ∧ cex.ctx_1 ∧ ¬ cex.check_0 := by decide     -- 反例は `ints := false`（uso800 の解に整数の原子があるか）
```

- どのコマンドも同じなら `facts` に入れる（文字列の文脈と同じ規則）。整数の原子の有無が全コマンドで同じ仕様（今まで書き出せていたもの）は、フィールドも文脈も足さない（書き出しは変わらない）
- 文脈の名前は、整数の原子の有無が絡むときは `ctx`・`ctx_k`（文字列だけのときは今までどおり `strCtx`・`strCtx_k`）
- **残る `E0601`**: (2) 時相演算子を条件にした整数の条件式、(3) 整数の列が 2 つ以上ある関係を整数として使う式、(4) 整数の引数で行を指す操作のフレーム。(2) は条件式の偽の側を `Prop` の対にする必要があり、(3) は評価器が先頭の列だけを数える意味（Lean の側に対応する自然な形がない）、(4) は引数で行を指すフレームの書き方が未定。無理に書くと意味がずれるので、断ったままにした

### 15.4 MCP の `lean_export`

名前は [案]。`uso800 lean` と同じ書き出しを、MCP から呼べる（`crates/uso800-mcp/src/engine.rs` の `Engine::lean_export`）。

| 入力 | 中身 |
|---|---|
| `source` / `path` | 仕様のテキスト・ファイル（どちらか一方。ほかのツールと同じ） |
| `module` | Lean のモジュール名（`Examples.Perm`）。省くと `path` のファイル名から（`source` のときは `Spec`）。Lean の名前として使えなければ `errors[].kind = "usage"` |
| `no_results` | `true` なら、コマンドを実行せず結果を書き出しに含めない（速い）。`--no-results` と同じ |
| `max_chars` | 返す Lean のテキストの文字数の上限（既定 100000、最大 2000000）。超えたら先頭から残し `truncated: true`、全体の文字数は `total_chars` |

| 出力 | 中身 |
|---|---|
| `ok` | Lean のコードを書き出せたか。構文・型のエラーや、Lean にまだ書き出せない形（`E06xx`）は `ok: false` と `diagnostics`（`isError` にはしない。ほかのツールと同じ） |
| `lean` | Lean のソース（切り詰めることがある。切り詰めたものは保存しない） |
| `stats` | `theorems`（`sorry` つきの定理の数）・`examples`（`decide` で検算する反例・例の数）・`refuted`（反例があって定理にしなかった表明・テストの数） |
| `warnings` | 空振りの検査（`E0610`）・時相の反例を書き出せなかったもの（`E0611`）・仕様の警告 |

- ファイルへの保存と `lake build` はしない（呼び出し側の手順）。MCP サーバーは Lean を呼ばない
- プラグインのスキル `uso800-implementation` に、手順（`lean_export` → 保存 → `lake build` → `sorry` の数え方）と、`stats`・`warnings` の読み方を足した。`node scripts/plugin-test.mjs` が、スキルに書いたツール名の実在を確かめる

### 15.5 テスト

- 書き出しの単体テスト（`export.rs`）: 混ざる列・整数だけの列・原子の列の閉包の形、整数の原子の有無がコマンドごとに違う仕様の `ints`・`ctx_k`・仮定、集合を引数に取る操作の時相の反例（`subsetFns`・`E0611` が出ない・`deadlock` の `Decidable`）、整数の骨組み（`X_inv` が `¬`、本体が `¬ m.X_neg`、`sorry` は補題の 4 つだけ）。今まで「断る」ことを確かめていたテスト 2 件は、書き出せることを確かめるテストに変えた
- 差分テスト（`lean_difftest`）: 新しい題材を足した（`temporal_specs/set_param_trace.uso`・`set_param_inductive.uso`、`int_specs/inductive.uso`・`invariant_follows.uso`・`closure_mixed.uso`・`univ_by_command.uso`）。全部の反例・例を `decide` で確かめる
- 感度の確認（5 本・合計 15 件がすべて `decide` で落ちる）
  - `lean_rejects_mutated_set_param_traces`（4 件）: 状態の入れ替え 2 件・状態を空にする 1 件・引数の部分集合の列挙を空にする 1 件
  - `lean_rejects_mutated_closure_over_mixed_columns`（4 件）: 混ざる列の `f` と `Int -> Int` の `m` を空にして、閉包が元と同じになる（反例・例が崩れる）
  - `lean_rejects_wrong_int_atom_context`（3 件）: `ints` の反転 2 件・文脈の取り違え 1 件
  - 既存の 3 本（時相のラッソ・文字列・混ざる宇宙）も引き続き通る
- 整数の帰納法の骨組み（`int_inductive_skeleton_closes_with_hand_proved_lemmas`）: 書き出したままでは `sorry` が補題 2 つだけ、補題を手で証明すると `sorry` なし（`#print axioms` は `propext`・`Quot.sound`）
- MCP（`crates/uso800-mcp/tests/protocol.rs`）: ツールの数（Round 15 の時点で 10。いまは 13）、`lean_export` の正常（Lean のコード・統計・`path`・`no_results`）、診断（構文エラー・ファイルがない・入力なし・モジュール名の誤り・`E0601`）、上限（`max_chars` の切り詰めと丸め）

### 15.6 差分テストの結果

| 項目 | Round 14（文字列・混ざる宇宙） | Round 15 |
|---|---|---|
| Lean でコンパイルした題材 | 264 件 | **274 件** |
| `decide` で確かめた反例・例 | 403 件 | **415 件** |
| 除外 | 16 件 | **16 件**（変わらず。型検査が通らない診断用の題材 15 件、`decide` が重い `specs_arrow_mults` 1 件） |
| 食い違い（評価器と Lean の意味の違い） | 0 件 | **0 件** |

- 新しく書き出せるようになった題材の反例・例は、すべて `decide` を通った（集合を引数に取る操作の時相の反例・例 3 件、混ざる列・整数の閉包 5 件、整数の原子の有無がコマンドごとに違う 3 件。ほかに骨組みの題材）。Round 14 まで `E0611`・`E0601` で書き出さなかった形で、除外に入っていたものはなかった（差分テストの題材になかった）ので、除外の件数は変わらない
- 書き出し側の誤りは、実装の途中で出なかった（Lean の型検査・`decide` で落ちたものは 0 件）。uso800 の評価器の側の食い違いも 0 件

### 15.7 まだやっていないこと・確認したいこと

- 残る `E0601`（15.3 節の (2)(3)(4)）
- 集合を引数に取る操作の `decide` は、範囲が大きいと重い（部分集合の数 `2 ^ |範囲|`）。`TOO_HEAVY` に入れた題材はない
- 確認したいこと: (1) 集合を引数に取る操作を、範囲の部分集合の列挙（`Uso800.subsetFns`）で書く形でよいか。同値の補題は書いていない（15.1 節）。(2) 整数の骨組みの `X_inv` を「`P` の偽の側が成り立たない」にしたこと（15.2 節）。(3) 整数の原子の有無がコマンドごとに違うときの `ints : Bool` と `ctx_k`（15.3 節。Round 11 の「意味の違い」2 の確認の続き）。(4) MCP のツール名 `lean_export` と、入力・出力の形（15.4 節）。`lean`（書き出し）という短い名前にする案もある

## 16. releases・連接・過去の演算子（Round 16）

### 16.1 `releases` と `;`

- `a releases b` は `Uso800.Releases m A B`（`∀ k, B (shift m k) ∨ ∃ j < k, A (shift m j)`）。偽の側は `Uso800.Until m NA NB`。`lean/Uso800/Lasso.lean` に `Releases.iff_not_until`（`¬ Until …` との同値。`sorry`・`Classical.choice` なし）と `Releases.decidable`（ラッソで `decide` できる）を足した
- `a ; b` は型検査で `a and after b` になっているので、そのまま書き出す
- 反例・例は今までどおり `decide` で確かめる（差分テストの題材: `alloy_trace/T05.uso`、`temporal_specs/releases_seq.uso`。感度の確認も足した）

### 16.2 過去の演算子

過去を読むには前の状態が要るので、**過去の演算子を使う仕様だけ**、書き出しの形を次のようにする（それ以外の仕様の書き出しは変わらない）。**Round 17 で書き換えた（17 章）。** 構造体・`shift` の考え方は Round 16 のまま、演算子と `Decidable` の形が変わった。

| 論点 | 扱い |
|---|---|
| 構造体 | `uso_now : Nat`（いまの位置。トレースの先頭から数える）を足す。`var` の値は絶対の時刻（`Nat → …`）のまま。`var` を読むときの時刻は `m.uso_now + off` |
| `shift`・`back`・`win` | `shift m n` は `{ m with uso_now := m.uso_now + n }`（位置を進めるだけ）、`back m d` は `uso_now - d`、`win m` は位置を 0 に取り直した値（17 章）。`Uso800.Shift` と `Uso800.Hist` のインスタンスを書く |
| `facts` | `m.uso_now = 0 ∧ …`（`m` はトレースの先頭。過去は先頭から数える） |
| 演算子 | `Uso800.Once m_1 (fun m_2 => …)` = `∃ d ≤ pos m_1, R (back m_1 d)`、`Historically` = `∀ d ≤ pos`、`Before` = `0 < pos ∧ R (back m_1 1)`（偽の側は `NotBefore`）、`Since`・`Triggered`。未来の演算子（`Always` など）と同じく、モデルを束縛する `fun` を取る。無限のトレースの意味のまま |

~~**反例・例は書き出さない（E0612）**~~（Round 16 の制約。Round 17 で解いた。述語・関数・操作・fact の中に時相の演算子がある仕様だけ E0612 のまま残ったが、Round 20 で述語・invariant・操作・`init` の中は書き出せるようにした。関数の中と `var` を読む引数だけが残る。18.2 節）。

### 16.3 Round 16 の確認事項への答え（Round 17）

「過去を使う仕様の反例を Lean で確かめる必要があるか」: 確かめられるようにした（17 章）。位置を `Nat` で持つ形（`PerM`）に近い方法で、`Lasso.lean` の書き換えは過去の定義を `Past.lean` に移すだけで済んだ。

## 17. 過去の演算子の反例（Round 17）

過去の演算子（`before`・`once`・`historically`・`since`・`triggered`）を使う時相の仕様の反例・例を、Lean のカーネルで `decide` できる形に書き出す。以下の細部は、断りがなければ **[案]**。

### 17.1 なぜ難しかったか

ラッソの縮約（12 章）は「`shift m (t + p) = shift m t`（構造体として等しい）」に頼った。過去を読む仕様では `shift` が位置 `uso_now` を進めるので、`shift m (t+p)` と `shift m t` は等しくない。**位置が違っても、式の値が周期的になる**ことを、式の構造から示す必要がある。

### 17.2 方式

1. **式を 2 層にする。** 時相の演算子（`always`・`once` など）を含まない式（状態の式）は、位置を 0 に取り直した値 `win x`（`x` の位置から先の `var` の値だけを持つ。生成した `win`）の上の述語 `Uso800.AtNow x (fun w => …)` に包む。時相の演算子は、その上の骨組み（論理演算・量化子・`'`・`after` でつながる）。
2. **周期性は `win` の等式 1 つから出る。** 反例のラッソ（`l` 時刻目以降は周期 `p`）から、生成した補題 `win_per`（`var` のフィールドの周期性から。`shift_per` と同じ作り）で `win (shift m (t+p)) = win (shift m t)`（`t ≥ l`）が出る。これが `PLasso m l p`（`pos m = 0`・`0 < p`・`win_per`）。
3. **式の値の周期性 `PerM m0 p T R`**（`R (shift m0 (j+p)) ↔ R (shift m0 j)` が `j ≥ T` で成り立つ）を、式の構造から型クラスの探索で組む。`Past.lean` のインスタンス:

| 式 | `T` | 理由 |
|---|---|---|
| `AtNow x φ` | `l` | `win_per` |
| `¬`・`∧`・`∨`・`→`・`↔`・`∀ t ∈ L`・`∃ t ∈ L` | 子の `max` | 各位置で同じ形 |
| `x` を含まない式 | 0 | 定数 |
| `always`・`eventually`・`until`・`releases`・（整数の）`NotUntil` | 子の `max`（変わらない） | 位置 `j + i`（`i ≥ 0`）は `j` 以上 |
| `once`・`historically`・`since`・`triggered` | `max(子) + p` | 位置 `n ≥ T + p` で、`n + p` までの履歴は `n` までの履歴を周期で延ばしただけ（`PastN.once_per` など） |
| `before`・`NotBefore` | `T + p`（`T + 1` で足りるが揃えた） | 1 つ前の位置 |

   入れ子の過去の演算子は 1 つ入れ子になるごとに `T` が `p` 増える（uso800 本体が使う「入れ子の深さ `d` なら `(d+1)×steps` に展開」と同じ考え方）。`after`・`'` の下の演算子は、モデルが `shift x k`（`PosFn`）になるだけ。
4. **`Decidable`。** `Always y R`（`y` は `m0` を進めた値。`Based m0 y`）は、`R` が `PerM m0 p T` なら `j < T + p` に縮む（`forall_reduce`。`Eventually`・`Until`・`NotUntil`・`Releases` も）。過去の演算子（`Once` など）は履歴が `pos y` で有限なので、縮約なしで `Decidable`。`decide` が確かめるのは**無限のトレースでの主張そのもの**。

補題の主な文（`lean/Uso800/Past.lean`。すべて `sorry`・`axiom`・`native_decide`・`Classical` なし）:

```lean
theorem PastN.once_per (h : ∀ q, T ≤ q → (A (q + p) ↔ A q)) (hn : T + p ≤ n) :
    (∃ x, x ≤ n + p ∧ A x) ↔ (∃ x, x ≤ n ∧ A x)
theorem PastN.since_per (hA : …) (hB : …) (hn : T + p ≤ n) : SinceN A B (n + p) ↔ SinceN A B n
theorem forall_reduce [Based m0 y] (hp : 0 < p) (R) [PerM m0 p T R] :
    (∀ j, R (shift y j)) ↔ ∀ j, j < T + p → R (shift y j)
```

### 17.3 信頼の根

`#print axioms` は、補題・インスタンスも、書き出した反例の `decide`（`cex.facts ∧ ¬ cex.X`）も `[propext, Quot.sound]` だけ（`Classical.choice` も使わない。テストで確かめる）。反例の値・`win`・`win_per`・`PLasso` の証拠は生成物で、Lean のカーネルが検査する。`native_decide` は使わない。

### 17.4 書き出しの形の変更

- `Uso800.Hist` に `pos`・`back`・`win`（と、`pos_shift`・`back_shift` の法則）。Round 16 の `Hist.back`（`back` だけ）と、`Nat` 版の `Once n R` などは置き換えた（`Lasso.lean` から `Past.lean` へ）
- 過去の演算子は、`Uso800.Once m_1 (fun m_2 => …)` のようにモデルを束縛する（`always` と同じ形）。`(Uso800.Hist.back m_1 d).f …` と書いていた式は、`AtNow` の中の `w.f w.uso_now …`
- 量化子の範囲の条件（時相の演算子を含む量化子）も `AtNow` に包む
- `facts` の `Always m (fun m_1 => AtNow m_1 (fun w => w.stateInv ∧ w.step))`。`stateInv`・`step` などの `Decidable` は、未来の演算子を含まないのでラッソの証拠なし。未来の演算子を含む定義だけ `[Uso800.PLasso m l p]` つき
- 反例・例は `cex.uso_now := 0`・`instance : Uso800.PLasso cex l p`（`win_per` は生成した補題）

### 17.5 範囲と、残る E0612

書き出せる: `check`・`run`・表明・テストの本体で、時相の演算子（未来・過去）が論理演算・量化子（`all`・`some`・`no`・`lone`・`one`）・`'`・`after`・`;` でつながっているもの。入れ子の深さ 3・未来と過去の混在・整数（`reject`）・操作と `init` のある仕様・集合を引数に取る操作（`put[b, i]`）は題材で確かめた。`let`・文字列・列・`wrap` との組み合わせは、型としては通るはずだが題材では確かめていない。

**E0612 のまま**（Round 17 の時点）: 述語・関数・操作・invariant・init の**中に**時相の演算子がある仕様（その仕様の反例・例のみ。仕様と定理の文は書き出す。この仕様の未来の演算子を含む定義には `Decidable` を付けない）。理由: 呼ぶ側の式の周期性を、述語の本体から組めない（本体の `m.univ` が呼び出しのモデルに依存して見える）。状態の式だけの述語（`some`・比較・`var` の読み）は問題ない。**Round 20 で、述語・invariant・操作・`init` の中は書き出せるようにした（述語ごとに `PerM` のインスタンスを作る案は採らず、呼び出しの場所で本体を展開する。18.2 節）。**

### 17.6 テスト

- 差分テスト（`lean_difftest`）: 過去の演算子を使う題材（`alloy_trace/T06`、`temporal_specs/past_nested`・`past_quant`・`past_int`・`past_laws_*`（core の `past_laws.rs` の有名な同値 30 + 偽の法則 5 を 4 つの仕様で）・`past_pred_op`（E0612 の確認））の反例・例をすべて `decide`。結果は 17.7 節
- 感度の確認（`lean_rejects_mutated_past_counterexamples`）: 戻る位置のずらし・状態の入れ替え・状態を空にする（過去の値が変わる）が、すべて落ちる
- 公理（`lasso_lemmas_depend_on_no_sorry_or_native_code`）: `Past.lean` の補題・インスタンスの `#print axioms` に `sorryAx`・`ofReduceBool`・`Classical.choice` がない。`lasso_library_has_no_sorry_axiom_or_native_decide` が `Past.lean` にも `sorry` などがないことを確かめる

### 17.7 差分テストの結果

| 項目 | Round 17 |
|---|---|
| Lean でコンパイルした題材 | 321 件 |
| `decide` で確かめた反例・例 | 541 件（うち過去の演算子を使う題材は 60 件） |
| 食い違い（評価器と Lean の意味の違い） | 0 件 |
| 除外 | 16 件（Round 14 と同じ内訳。過去の演算子の題材は除外なし） |

速さ: 最も遅い題材は `alloy_trace_S07_nested` 約 46 秒、過去の題材では `past_quant` 約 33 秒。全体は約 270 秒（release）。

### 17.8 [案]・確認したいこと

- 式の周期性を型クラスで組む方式（`PerM`）にした。代案の深い埋め込み（式を帰納型にして評価器を書く）は、読みやすさを落とすので採らなかった
- `T` は、`before` で `T + 1` にできるが、`+ p` で揃えた（縮約の範囲が少し広がるだけ）
- ~~述語・関数の中の時相の演算子は未対応のまま（17.5 節）。対応するなら、述語ごとに `PerM` のインスタンスを生成する案がある~~ Round 20 で、述語・invariant・操作・`init` の中は、呼び出しの場所で本体を展開して書き出せるようにした（18.2 節）。インスタンスを生成する案は、本体の `m.univ` が呼び出しのモデルに依存して見える問題が解けないので採らなかった


## 18. 述語の中の時相演算子・公平性・列の引数（Round 20）

Round 17〜19 で残っていた Lean への書き出しの 3 つを片付けました。以下の細部は、断りがなければ **[案]** です。

### 18.1 できたこと

| 部品 | 中身 |
|---|---|
| 述語・invariant・操作・`init` の中の時相演算子（過去の演算子を使う仕様） | 17.5 節の `E0612` を解いた。時相の演算子を含む述語の呼び出しは、本体を**呼び出しの場所で展開**する（18.2 節）。本体に時相の演算子がある invariant・操作は、`facts` の `always` の中で展開して並べる |
| 公平性（`fair action`・`strong fair action`・`fair any action`） | `E0613` で断っていたのをやめた。公平性の仮定 `fairness`（輪の上の `always eventually …`）を `facts` の最後の連言にする。「有効」はガード、「実行」は本体とフレームを満たす遷移（18.3 節） |
| 操作の列（`seq T`）の引数 | `E0603` で断っていたのをやめた。長さが `seqN` 以下の並びを `Uso800.seqFns` で列挙して存在量化する（18.4 節） |
| 新しい補題 | `lean/Uso800/Rel.lean` に `seqLists`・`seqFns` と、過不足なく列挙する補題 `mem_seqLists`・`mem_seqFns`。`sorry` なし、`#print axioms` は `propext`・`Quot.sound` だけ |
| テスト | 差分テストに題材を足し（18.6 節）、感度の確認（公平でないラッソ・述語の中の時相演算子の反例の変異・列の長さの上限）と、補題の公理のテストを足した |

### 18.2 述語・invariant・操作の中の時相演算子

**17.8 節の案（述語ごとに `PerM` のインスタンスを生成する）は採らなかった。** 述語の定義は `def wasP (m) : Prop := Once m (fun m_1 => AtNow m_1 (fun w => ∃ t ∈ m.univ, …))` のように、量化子の範囲を定義の引数 `m` の `m.univ` で書く。呼ぶ側の式 `fun x => x.wasP` の周期性を `PerM.once` などで組むには、本体の `m.univ` が `x`（束縛された変数）に依らない必要があるが、展開すると `x.univ` に見える。インスタンスの型で `L : List α` を `x` に依らない値として取っているので、`@[reducible]` にしても合わない。`PerM.forallMem` を「`univ` は `shift` で変わらない」補題で一般化する手もあるが、補題と信頼の根が増える。

**採った方式: 呼び出しの場所で本体を展開する（`inline_pred`）。** 過去の演算子を使う仕様で、時相の演算子を含む述語（`topop_pred`。呼んだ述語の中に時相の演算子があるものも）の呼び出しは、本体を呼び出しの時刻（`Time`）で訳した式に置き換える。`m.univ` は定理・反例のモデル `m` のままなので、ほかの式と同じ形（`Once m_1 (fun m_2 => AtNow m_2 (fun w => …))`）になり、`PerM` は今までのインスタンスだけで組める。述語の定義そのもの（`def wasP`）は今までどおり書く（仕様の読み手のため。呼び出しには使わない）。

| 論点 | 扱い |
|---|---|
| 引数 | 述語を呼んだ時刻の値で渡す（評価器の `pred_setup` と同じ）。原子・集合（sig など）・整数・`disj` のある述語・入れ子の呼び出しは題材で確かめた（`past_pred_args`）。**`var` を読む式を引数にした呼び出しは、Round 20 では扱えなかった（E0612）**: 引数の式は呼び出しの時刻の値だが、展開した本体の中では別の時刻のモデルの式の中に入りうる。式の中に外側の `m_1` が残ると、`PerM.atNow` の `φ` が束縛された変数に依ってしまう。**Round 25 で、1 項の関係・整数の引数は書き出せるようにした**（19.1 節） |
| invariant | 本体に時相の演算子がある invariant は、窓（位置を 0 に取り直した値 `win`）の上では過去を読めない（`w.stateInv` の中の `once` は、いまだけを見る）。`stateInv` には入れず、`facts` の `always` の中で `m_1` の上に展開して並べる。それ以外の invariant は今までどおり `stateInv`（`AtNow` の中） |
| 操作 | 本体に時相の演算子がある操作（述語の呼び出しを含む）は、`step` の選択肢のうちそれだけを展開し（`m.act args` の呼び出しではなく本体とフレーム。フレームは `AtNow` に包む）、ほかの選択肢と stuttering は `stepNow`（新しい定義）にして `AtNow` に包む。`step` そのもの（全部の選択肢の `m.act args`）は今までどおり書く（窓でない値には正しい） |
| `init` | 位置 0 で 1 回読むだけで `always` の中に入らないので、変更なし（本体の述語の呼び出しは展開される） |
| 該当がない仕様 | 書き出しは変わらない（`stepNow` は出ない。`facts` の形も同じ） |
| 帰納法の骨組み | 過去の演算子を使う仕様では書かない（普通の `sorry` の定理にする）。`facts` の `always` の中身が窓の上の式で、骨組みの `(shift m j).stateInv` を取り出せないため。Round 17 までは、そういう仕様に `always P`（`P` はいまの状態だけ）の表明があると、骨組みの証明が型検査を通らなかった（題材になかった） |

**まだ E0612 のもの**: (1) 関数の本体に時相の演算子がある仕様（関係を返す式の中に時相の演算子があるのは、集合の内包表記の形で、もともと対象外。**Round 26 で解いた**。20 章）、(2) 時相の演算子を含む述語への `var` を読む引数、(3) 17.5 節の形以外（内包表記・算術などの中の時相の演算子）。この仕様は、仕様と定理の文を書き出す（述語の呼び出しは展開せず `m_1.pred args` のまま。意味は同じで、`Decidable` は付けない）。

### 18.3 公平性

公平性の「有効」（`enabled`）と「実行」（`exec`）の意味は、uso800 本体（`crates/uso800-core/src/translate.rs` の `fairness_gate`）と同じにした（grammar.md の 18 章）。

```lean
-- 操作 `step` を実行できる（ガード: 本体の `'`・時相演算子を含まない連言）
def fair_en_step {α} [DecidableEq α] (m : FAltInst α) (p : α) : Prop :=
  (m.P p = true) ∧ (¬ (∃ t ∈ m.univ, m.ran 0 p t = true))
-- 操作 `step` を実行する（本体とフレームを満たす遷移）
def fair_ex_step … (m) (p : α) : Prop := (m.P p = true) ∧ (m.step_2 p)
def fairness (m) : Prop :=
  ∀ p ∈ m.univ, (Uso800.Always m (fun m_1 => Uso800.Eventually m_1 (fun m_2 =>
    ¬ m_2.fair_en_step p ∨ m_2.fair_ex_step p)))
def facts (m) : Prop := … ∧ Uso800.Always m (fun m_1 => m_1.stateInv ∧ m_1.step) ∧ m.fairness
```

| 論点 | 扱い |
|---|---|
| 弱い公平性 | `always eventually (¬ enabled ∨ exec)` |
| 強い公平性 | `(always eventually enabled) → (always eventually exec)` |
| 引数の組ごと（`fair action`） | 引数を `∀ a ∈ m.univ` で全称量化し、`fair_en_`・`fair_ex_` は引数が範囲に入っていること（範囲の式と `disj`）も含める。範囲は状態ごとに変わりうる（`var sig`）が、`m.univ` で全称量化すれば同じ意味（範囲に入らない原子は「有効でない」ので弱い公平性を満たし、強い公平性の前件が偽になる） |
| 操作全体（`fair any`・引数なし） | 引数を存在量化した `fair_en_`・`fair_ex_`（`step` の選択肢と同じ形。`set`・`lone`・`some` の引数は `subsetFns`、列の引数は `seqFns`） |
| 無限のトレースの意味 | `Uso800.Always m (fun m_1 => Uso800.Eventually m_1 …)` は、ラッソの輪の上で「輪のどこかで成り立つ」ことと同じ（`Lasso.forall_iff`・`exists_iff`）。uso800 の `infinitely_often` と合う |
| どこに入れるか | `facts` の最後の連言 `m.fairness`。反例・例は公平なラッソでなければ `decide` が落ちる（uso800 は時相の `check`・`run` の反例・例を公平なトレースに限る）。定理の文 `m.facts → m.X` も公平性を前提に持つので、活性の表明の定理が偽にならない |
| `option fairness = off` | 公平性の定義を書かない（`facts` も今までどおり） |
| 過去の演算子を使う仕様 | 「有効」「実行」は、いまの状態だけで決まる式なので `Uso800.AtNow m_2 (fun w => ¬ w.fair_en_… ∨ w.fair_ex_…)` に包む（周期性は式の構造から組まれる）。`fair_en_` は窓の中で読むので、本体の中でさらに `AtNow` には包まない |
| 帰納法の骨組み | 骨組みの本体は、`facts` の最後の `m.fairness` を `_hf` で捨てる（`X_init`・`X_step` の仮定は変わらない） |

**範囲と E0613**（Round 25 で整数の引数を書き出せるようにした。19.2 節）: 引数の組ごとの公平性（`fair action`）で、引数が原子でも整数でもない操作（`atom_params` に入らない引数）だけ、書き出せないので `E0613` のまま（エラー。`fair any action` にするか `option fairness = off` を付ける）。操作の本体に時相の演算子がある公平な操作は、uso800 側が E0422 で断っている。

**[案]**: (1) 公平性は `unbounded steps` のコマンドには課されない（uso800 は E0423 の警告で無視する。安全性には効かないため）が、Lean の定理の文は、公平性が課されるかによらず `facts`（公平性つき）を前提に持つ。安全性の定理なら、公平性の前提は余分なだけで、文は弱くなるが偽にはならない。`unbounded steps` のコマンドごとに前提を変えると、書き出しが複雑になるので、揃えた。(2) `facts` に入れる案のほか、定理ごとに別の仮定 `(hf : m.fairness)` にする案もあった。反例・例の文（`cex.facts ∧ ¬ cex.X`）を変えずに済み、uso800 の「公平なトレースだけを調べる」とそのまま合うので、`facts` に入れた。

### 18.4 操作の列（`seq`）の引数

操作の引数 `s: seq T` は、値が（添字, 要素）の 2 項の関係で、範囲は `SeqInts -> lone T`（2 項）。今までは `action_exists` が「2 項以上の範囲を持つ操作の引数」として断っていた（E0603）。

- `∃ s ∈ Uso800.seqFns N (m.univ.filter fun v => T v) m.seqN, …` と書く。`Uso800.seqFns N u n` は、長さ `n` 以下の `u` の原子の並び（`Uso800.seqLists u n`）を、`BitVec N → β → Bool`（添字 `i` に要素 `b` があるか: `l[i.toNat]? == some b`）にしたものの一覧
- 「`s` が列である」制約（各添字に高々 1 つの要素・添字は 0 から連続）は、型検査が操作の本体に連言で足している（grammar.md の 16 章）ので、列挙は長さと要素の範囲だけを見ればよい。添字は `0 ≤ i < seqN`（`i.toNat` が長さ以上なら偽。負の添字も偽）
- 範囲は **「集合を引数に取る操作」の部分集合の列挙**（`subsetFns`。Round 15）と同じ考え方で、`2^(添字の数 × 要素の数)` の部分集合ではなく、並びだけを数える（`Σ k^j`）。`decide` が速い
- 補題 `mem_seqLists`・`mem_seqFns`（`Rel.lean`）: 列挙が過不足ないこと。`#print axioms` は `propext`・`Quot.sound` だけ（`Classical.choice` も `sorryAx` もない）
- 範囲の外（Round 20 の時点）: 整数・混ざる列の要素を持つ列（`seq Int`）の引数。`E0603`（`allBV N` の長さ `n` の並びは、4 bit でも 16^n で重い）。**Round 25 で書き出せるようにした**（19.3 節。重さは変わらないので、小さい幅で使う）。整数の仕様でない（`N` がない）仕様の列は、そもそも書けない

### 18.5 信頼の根

`native_decide` は使わない。新しい補題は `sorry` なしで、`#print axioms` は標準の公理だけ（テスト `seq_enumeration_lemmas_depend_on_no_sorry_or_native_code`）。

| 部分 | 何を信頼するか |
|---|---|
| `mem_seqLists`・`mem_seqFns` | `Rel.lean` の補題。列の引数の列挙が、長さ `seqN` 以下・要素が範囲の並びと過不足なく同じ |
| 展開した述語・invariant・操作 | 書き出しが作る式。意味は uso800 の評価器と、差分テストで突き合わせる（18.7 節）。式の周期性の補題（`PerM`）は Round 17 のまま |
| 公平性の `fairness` | `Uso800.Always`・`Uso800.Eventually`（Round 14 の補題。ラッソの `Decidable`）だけで組む。新しい補題はない |

### 18.6 テスト

- 差分テスト（`lean_difftest`）: 題材に `crates/uso800-core/tests/fairness/*.uso`（公平性。Round 17 の題材 6 件）を足し、`crates/uso800-lean/tests/temporal_specs/` に `fair_past`（公平性と過去の演算子）・`fair_multi`（強い公平性・引数 2 つ・`fair any` と集合の引数）・`fair_inductive`（帰納法の骨組みと公平性）・`past_defs`（述語・invariant の中の過去・未来の演算子、述語の入れ子の呼び出し）・`past_items`（操作・invariant・`init` の中の時相の演算子）・`past_pred_args`（述語の引数の形）・`seq_action_param`（列の引数）を足した。`past_pred_op` は E0612 の確認から、反例・例の確認に変えた
- 感度の確認（`lean_rejects_unfair_lassos`）: 反例・例の輪を 1 状態が自分に戻る形（stutter では成り立つが、公平な操作を実行しない）に変えると、Lean の `decide` が落ちる。同じ変異で `m.fairness` を外すと通る（落ちた理由が公平性であることの確認）。引数の組ごと・`fair any`・過去の演算子との組み合わせで確かめる
- 感度の確認（`lean_rejects_mutated_counterexamples_with_temporal_definitions`）: 述語・invariant・操作の中に時相の演算子がある仕様の反例・例の状態を空にする・入れ替えると、`decide` が落ちる
- 感度の確認（`lean_rejects_wrong_seq_bound_for_action_params`）: 列の引数を取る操作の反例・例の `seqN` を小さくすると、`decide` が落ちる
- 公理（`seq_enumeration_lemmas_depend_on_no_sorry_or_native_code`）: `Rel.lean` の新しい補題の `#print axioms`
- 書き出しのテスト（`export`）: 公平性の書き出しの形（弱い・強い・`any`・`option fairness = off`・整数の引数の `E0613`）、展開の形（述語の呼び出しが展開される・`stepNow`・`facts` の `always` の中身）、`var` を読む引数が E0612 のまま

### 18.7 差分テストの結果

| 項目 | Round 17 | Round 20 |
|---|---|---|
| Lean でコンパイルした題材 | 321 件 | 347 件（公平性の題材 6 件と、`temporal_specs` の `fair_past`・`fair_multi`・`fair_inductive`・`past_defs`・`past_items`・`past_pred_args`・`seq_action_param` を追加。ほかの増加は Round 18・19 の題材） |
| `decide` で確かめた反例・例 | 541 件 | 587 件 |
| 食い違い（評価器と Lean の意味の違い） | 0 件 | 0 件 |
| 除外 | 16 件 | 15 件（`decide` が重い `specs_arrow_mults` 1 件と、型検査が通らない診断用の題材 14 件。公平性・過去の演算子・列の引数の題材は除外なし） |

- 感度の確認の変異: 公平でないラッソ 3 件（公平性を外すと通る）、述語・invariant・操作の中に時相の演算子がある仕様の反例・例の変異 16 件、列の引数の長さの上限 1 件。ほかの感度の確認（Round 14〜17 の分）も通る。変異は全部 Lean の `decide` で落ちる
- 差分テスト全体（17 テスト）は 304 秒（release。`alloy_trace_S07_nested` 39 秒が最長）。同じマシンで別の作業が走っているときは、この数倍かかった
- 実装の途中で見つけた誤り（評価器の側の食い違いは 0 件）: (1) 過去の演算子を使う仕様で `always P`（`P` はいまの状態だけ）の表明があると、帰納法の骨組みが型検査を通らなかった（`facts` の中身が窓の上の式のため）。過去の演算子を使う仕様では骨組みを書かないことにした。(2) 本体に過去の演算子がある invariant・操作を窓の上（`w.stateInv`・`w.step`）に置くと、過去が見えなくなる（Round 17 の E0612 の仕様では `facts` の意味が違っていた）。`facts` の `always` の中で展開して並べることにした

### 18.8 [案]・確認したいこと

- 述語の中の時相演算子は、インスタンスを生成する案でなく、呼び出しの場所での展開にした（18.2 節）。展開は書き出しが長くなる（述語を何度も呼ぶ式）が、補題が増えず、読めば元の式と同じ形になる
- `var` を読む引数・関数の中の時相演算子は E0612 のまま。引数を「呼び出し時刻の値」として束縛する（Lean の `let` に近い形）には、`PerM` を「外側の時刻に依る式」に広げる補題が要る
- 公平性を `facts` に入れた（18.3 節）。`unbounded steps` のコマンドでも前提に入る
- 公平性の対象を `m.univ` で全称量化した（uso800 は「範囲に入りうる原子」だけを数える。同じ意味だが、`decide` は `m.univ` の大きさに比例）
- 列の引数は、要素が原子の列だけ。`seq Int` の引数は E0603


## 19. Round 25: E0612・E0613・E0603 の残りを減らす

Round 20 の後に残っていた 3 つの診断のうち、安全に書き出せるものを書き出せるようにしました。**意味は変えない**（書き出した定理・反例は、uso800 が言うことと同じときだけ真になる）。以下の細部は、断りがなければ **[案]** です。

### 19.1 `var` を読む引数を渡す述語の呼び出し（E0612 の一部）

**問題（18.2 節）**: 時相の演算子を含む述語（`pred hadAll[b, s] { once (s in b.held) }`）の呼び出しは、本体を呼び出しの場所で展開する。引数の式（`b.held`）は呼び出しの時刻 `m_1` の値だが、それをそのまま本体に入れると、本体の中の別の時刻のモデル `m_2` の式に `m_1` が残り、周期性の補題 `PerM.atNow` の `φ` が `fun` で束縛された `m_1` に依ってしまう。

**方式（`tr.rs` の `hoist_arg`）**: 引数の値を、呼び出しの時刻で有限の値の一覧から選んで束縛し、本体にはその定数を渡す。

```lean
∃ s ∈ (Uso800.subsetFns m.univ), Uso800.AtNow m_1 (fun w => ∀ t ∈ m.univ, s t = w.Q w.uso_now t) ∧
  (Uso800.Once m_1 (fun m_2 => Uso800.AtNow m_2 (fun w => ∀ t ∈ m.univ, s t = true → w.P w.uso_now t = true)))
```

| 論点 | 扱い |
|---|---|
| 1 項の関係の引数 | 宇宙の部分集合 `Uso800.subsetFns`（操作の集合の引数と同じ列挙）を走らせ、`AtNow m_1` の中で「`s` が引数の値に等しい」だけを読む。本体の `s` は定数 |
| 整数の引数 | `IV N`（未定義もありうる）の値すべて `(none :: (allBV N).map some)` を走らせ、`n = 引数の項` を `AtNow` の中で読む |
| 偽の側 | 束縛した値は引数の値で一意に決まるので、偽の側（桁あふれの扱い）も同じ量化子で包む（`∃ v, v = 引数 ∧ 本体の偽の側`） |
| 周期性 | `AtNow` の `φ` が量化子の変数 `s` に依るだけで、`m_1` には依らない。`PerM.existsMem` が量化子の変数ごとに instance を組むので、補題は増えない |
| `'`（次の状態） | `AtNow` の窓の時刻の `off` をそのまま使う（`b.held'` を引数にできる。題材 `past_pred_var_args` の `D`） |
| 信頼の根 | 新しい補題・公理はない。列挙は `subsetFns`（Round 15）のまま。意味は差分テストで評価器と突き合わせる |

**まだ E0612 のもの**: (1) **2 項以上の関係になる引数**（`has[a.r]`、`r: A -> A`）: 部分集合の列挙が 2^(n²) になり重いうえ、`subsetFns` は 1 項だけ。(2) **関数の中の時相の演算子**: 関数の値は命題ではなく関係なので、`AtNow` に包んだ命題の骨組みに載らない。式の値（集合）の周期性を組む別の型クラスが要る。この 2 つは、書き出しを足さずに断る（仕様と定理の文は書き出す）。

### 19.2 公平性の整数の引数（E0613 の一部）

引数の組ごとの公平性（`fair action`・`strong fair action`）の引数が整数（`n: Int`）のとき、`fair_en_`・`fair_ex_` の引数を `BitVec N` にして、`∀ n ∈ allBV N` で全称量化する（`m.act a (some n)`。範囲の条件は `Int` なので常に成り立つ）。uso800 は「範囲に入りうる原子」を数える（整数の原子も含む）ので、同じ集合を走る。題材 `fair_int_arg`（弱い・強い）。

**まだ E0613 のもの**: 整数と原子が混ざる `one univ` の引数など、`α` でも `BitVec N` でもない型の引数。`fair any action` か `option fairness = off` で書き出せる。（`set`・`lone`・`some` の引数は、uso800 側が E0422 で「引数の組ごとの公平性にできない」と断る。）

### 19.3 `E0603` の引数の形

| 形 | 扱い |
|---|---|
| 整数の列（`s: seq Int`）・混ざる列（`seq (Item + Int)`） | `Uso800.seqFns N (要素の宇宙.filter …) m.seqN`。要素の宇宙は `allBV N`・`m.allM`（`seqFns` は要素の型に依らない）。題材 `seq_int_action_param`・`seq_mixed_action_param`。数は `Σ k^j`（`k` = 要素の数）で、`decide` が重い（幅は 2〜3 bit まで） |
| 2・3 項の関係（`e: Node -> Node`） | `Uso800.subsetFns2`・`subsetFns3`（`Rel.lean`。組のリストの部分集合 `subsetFns` を、関数にしただけ）で列挙し、「引数の組が範囲に入る」と宣言の多重度（既定は `one` = 組が 1 つだけ）を条件にする。`decide` の再帰が深くなるので、該当する仕様の反例・例には `set_option maxRecDepth 100000 in` を付ける（意味は変わらない）。題材 `rel_action_param` |
| 4 項以上の関係 | まだ `E0603`（列挙が大きすぎる） |
| 原子でない値を原子の引数に渡す呼び出し | `compute_atom_params` が、原子でない値を渡される引数を先に「原子の引数」から外すので、いまの題材では出ない（守りの診断として残す） |

`subsetFns2`・`subsetFns3` の完全性・健全性の補題は、`subsetFns` と同じく用意していない（列挙が足りないと `decide` が落ちる。差分テストと、列挙を空にした変異で確かめる）。

### 19.4 テスト

- 差分テスト（`lean_difftest`）: `temporal_specs` に `fair_int_arg`・`past_pred_var_args`・`past_pred_var_int_args`・`seq_int_action_param`・`seq_mixed_action_param`・`rel_action_param` を足した（どれも反例・例を `decide`）
- 感度の確認: 公平でないラッソ（`fair_int_arg` の輪を残高 1 の 1 状態にする。公平性を外すと通る）、述語・操作の中の変異（`past_pred_var_args`・`past_pred_var_int_args`・`fair_int_arg`・`seq_*`・`rel_action_param` の状態を空にする・入れ替える）、列の長さの上限 `seqN` を小さくする（`seq_int_action_param` を足した）、2 項の関係の引数の列挙を空にする（新しい `lean_rejects_empty_enumeration_for_relation_action_params`）
- 書き出しのテスト（`export`）: `var` を読む引数の束縛の形・2 項以上の引数が E0612 のまま・整数の引数の公平性の形・集合の `one univ` 引数が E0613 のまま・4 項の引数が E0603 のまま

### 19.5 差分テストの結果

| 項目 | Round 25 |
|---|---|
| Lean でコンパイルした題材 | 367 件（Round 25 の題材 6 件を含む） |
| `decide` で確かめた反例・例 | 622 件（Round 25 の題材は 17 件） |
| 食い違い（評価器と Lean の意味の違い） | 0 件 |
| 除外 | 15 件（Round 20 と同じ内訳） |
| 感度の確認（変異） | 全部 Lean の `decide` で落ちる（公平でないラッソ 4 件・述語などの中の変異 50 件・列の上限の変異 2 件・列挙を空にする 1 件ほか） |

### 19.6 [案]・確認したいこと

- `var` を読む引数は「値を列挙して `AtNow` の中で等しいかだけ見る」方式にした。引数が 1 項の関係なら 2^|宇宙| 個を走るので、宇宙が大きい（原子が 8 を超える）仕様では `decide` が重い。代案は `PerM` を「外側の時刻に依る式」に広げる補題だが、補題と信頼の根が増えるので採らなかった
- 関数の中の時相の演算子は E0612 のまま。値が関係の式の周期性は、命題の `PerM` では扱えない（`IfElse` の条件に時相の演算子がある形などで足りるなら、命題に直す案はある）

## 20. Round 26: 関数の中の時相演算子（E0612 の残り）

Round 25 の後に残っていた E0612 のうち、「本体に時相の演算子がある関数」と、時相の演算子を含む述語・関数に渡す 2・3 項の関係の `var` を読む引数を、書き出せるようにしました。**意味は変えない**（書き出した定理・反例は、uso800 が言うことと同じときだけ真になる）。以下の細部は、断りがなければ **[案]** です。

### 20.1 問題

19.6 節: 「関数の値は命題ではなく関係なので、`AtNow` に包んだ命題の骨組みに載らない」。関数 `fun everHeld[b: Box]: set Item { {i: Item | once (i in b.held)} }` を呼ぶ式（`b.held in everHeld[b]` など）は、述語の呼び出し（18.2 節）と同じく、本体の中の `m.univ` などが呼び出しのモデルに依存して見えるため、呼ぶ側の式の周期性（`PerM`）を型クラスで組めない。述語は呼び出しの場所で本体を展開すれば済んだが、関数の値は `Rel`（`Bool` の関数）で、そのまま展開しても時相の演算子（`Prop`）は `Bool` の中に入れられない。

### 20.2 方式: 展開して、関係の式を `Prop` の関数に訳す

案は 2 つあった。

- (a) `{x: A | once φ}` を `decide` で `Bool` にして、有限の集合として作る。**採らなかった。** `decide (Uso800.Always …)` などの `Decidable` は、ラッソ（`PLasso`）の上でしか作れない（17.2 節）。定理の文・定義のように、ラッソを持たない場所に `decide (…)` を書くと、型検査が通らない。`Decidable` を作らずに済ませるには、`Bool` の演算（`&&`・`||`・`!`・`bif`・`List.any`）ごとに `PerM` の補題を足す必要もある。
- (b) 集合の値の周期性の型クラスを別に作る。補題と信頼の根が増えるので採らなかった。

**採った方式（`crates/uso800-lean/src/relp.rs`）: 関数の呼び出しを呼び出しの場所で展開し（`inline_fun`。述語の `inline_pred` と同じ）、時相の演算子を含む関係の式は `Bool` の関数（`Rel`）ではなく `Prop` の関数（`RelP`）に訳す。** `RelP` は、引数の組（量化子の変数）を渡すと「その組が含まれる」という `Prop` の項を返すクロージャで、`decide` は使わない。含まれるかどうかは `Prop` のまま、論理演算・量化子・`AtNow`・時相の演算子で組む。すると、周期性は今までの `PerM` のインスタンス（`and`・`or`・`not`・`imp`・`iff`・`forallMem`・`existsMem`・`atNow`・各時相演算子）だけで組める。**新しい補題・公理は 1 つもない。**

| 関係の式 | `RelP`（組 `x…` が含まれる条件） |
|---|---|
| 時相の演算子を含まない部分（葉） | `Rel` で今までどおり訳し、`var` を読むなら `Uso800.AtNow m_1 (fun w => 葉 x… = true)`、読まなければ `葉 x… = true` |
| 本体に時相の演算子がある関数の呼び出し | 本体を呼び出しの時刻で訳した `RelP`（引数は述語と同じ。`var` を読む引数は `hoist_arg`） |
| 内包表記 `{x: D \| φ}` | `(fun x => 範囲の条件 ∧ φ) a`（`φ` は時相の演算子を含む論理式。今までの `pn`） |
| `c => a else b` | `(c ∧ a) ∨ (¬ c ∧ b)`（`c` は論理式。時相の演算子を含んでもよい） |
| `a + b`・`a & b`・`a - b` | `∨`・`∧`・`∧ ¬` |
| `a >> b`・`x.f`・`x.f'` | `∃ z ∈ 範囲, a(…, z) ∧ b(z, …)`（フィールドは葉） |
| `a -> b`・`s <: r`・`r :> s`・`~a` | `∧`、引数の並べ替え |
| `'`（フィールド以外） | 次の時刻で訳す |
| `some`・`no`・`lone`・`one`・`in`・`=`・`!=` | 今までの `mult_prop`・`set_compare` と同じ形の量化（`∃ vs ∈ 範囲, …`・`∀ vs ∈ 範囲, a → b`・`a ↔ b`） |

呼ぶ側の論理式（`pn`）は、時相の演算子を含む `Mult`・`Compare` を `RelP` で訳す（`rel_prop_pn`）。それまでは、これらの形は E0612 で断っていたので、書き出しの変わる仕様はない（`lean/Examples` は変わらない）。

**関数の定義そのもの**: 本体に時相の演算子がある関数の定義（`def everHeld … : α → Prop := fun t0 => …`）は、`Bool` でなく `Prop` の関数で書く（`always` などの `Decidable` を定義の場所では作れないため。呼び出しには使わない。読み手のため）。反例・例を書き出せない仕様（E0612）の定義は、今までどおり `Bool` の関数。

### 20.3 引数

- 引数は、述語と同じく、呼び出した時刻の値で渡す（評価器の `pred_setup` と同じ）。時相でない引数は `arg_bind`、`var` を読む引数は `hoist_arg`（19.1 節）で値に束縛する。
- Round 26 で、`hoist_arg` を **2・3 項の関係の引数**にも広げた（`Uso800.subsetFns2`・`subsetFns3`。`Rel.lean` に Round 25 からある。新しい補題は要らない）。述語（`pred hadRel[r: Box -> Item, b: Box]`）と関数の両方。列挙が `2^(n²)` になり `decide` の再帰が深くなるので、該当する仕様の反例・例には `set_option maxRecDepth 100000 in` を付ける（`has_wide_hoist`。意味は変わらない）。4 項以上は E0612（E0603）のまま。
- 関数の本体に出る整数の集合（`set Int`・`{k: Int | …}`）・整数の引数（`seenAs[c.n]`）も書き出せる（`option overflow = wrap` のとき。20.5 節）。

### 20.4 健全性

- **信頼の根は増えない。** `lean/Uso800/*.lean` は変えていない（補題・公理・`sorry` なし。`Classical.choice` なし）。変わるのは、書き出しの翻訳（`relp.rs`・`tr.rs`・`emit.rs`）だけで、翻訳が間違っていれば、Lean の `decide` が uso800 の評価器と食い違うか、`PerM` のインスタンスが組めずに型検査が落ちる（どちらも差分テストで見つかる）。
- 時相の演算子を含まない部分は、今までと同じ `Rel` の翻訳に `AtNow` を被せるだけ。時相の演算子を含む部分は `Prop` の論理構造（量化子の範囲は `m.univ` などの、時刻によらない一覧）で、`Rel` の `Bool` の演算（`&&`・`.any` など）を通らない。
- 時相の演算子を含む関係の式の列の種類が合わない（`univ` と sig の混在など）・整数の式を含む形は、書き出さずに E0612 で断る（`relp_shape_ok`。`RelP` は列の種類の変換をしない）。

### 20.5 まだ E0612 のもの

過去の演算子を使う仕様で、次のいずれかがある仕様（その仕様の反例・例のみ。仕様と定理の文は書き出す）:

1. **整数の式の中の時相の演算子**: `#everHeld[b]`・算術・`sum`。整数の式は `IV N`（未定義もありうる）で、`Prop` の関数にならない。
2. **閉包（`^`・`*`）・上書き（`++`）の中の時相の演算子**: `Rel.closure` などの `Bool` の関数を通る（`RelP` にしていない）。
3. **`var` を読む `let` の束縛が、時相の演算子を含む本体の中にある**（述語の中も）: 束縛の値を別の時刻の式に入れると、`PerM.atNow` の `φ` が束縛された時刻に依る。引数と違って `hoist_arg` を `let` には使っていない。
4. **4 項以上の関係の値になる `var` を読む式を、述語・関数に渡す呼び出し**。
5. **量化子・内包表記の範囲に時相の演算子がある**（`all x: f[] | …` で `f` の本体に時相の演算子がある）。
6. **本体に時相の演算子がある関数の本体が、桁あふれで未定義になりうる式を含む**（`option overflow = reject` で整数の比較を含む関数）。桁あふれの偽の側（`¬` でない）を `RelP` に持たせていない。`option overflow = wrap` なら書き出せる。
7. 関数の戻り値の型の列の種類が、本体の型と違う・`Join` の連結する列の種類が違うなど、列の種類が合わない関係の式。

### 20.6 テスト

- 差分テスト（`lean_difftest`）: `temporal_specs` に `past_fun_comp`（内包表記・条件式・集合演算・入れ子の呼び出し・`before`/`once`/`historically`/`since`/`eventually`/`always`・操作のガード・invariant・`'`・集合の引数）・`past_fun_rel`（2 項の関係を返す関数・結合・転置・積・制限・`lone`/`one`・2 項の関係の引数・呼び出しの時刻の値で束縛する確認）・`past_fun_future`（未来の演算子と過去の演算子が混ざる関数・`until`・`releases`・`after`・条件式・入れ子）・`past_fun_int`（整数の集合・整数の引数）・`past_fun_var_sig`（`var sig` の部分集合と `univ`）を足した。どれも反例・例を `decide` で確かめる。
- 感度の確認: 上の 5 つの題材の反例・例の状態を空にする・入れ替える変異が、Lean の `decide` で落ちる。
- 書き出しのテスト（`export`）: 関数の呼び出しが展開される形（`decide` を使わない・`m_1.f` と書かない・定義が `α → Prop`）、2 項の関係の引数の束縛（`subsetFns2`・`maxRecDepth`）、4 項は E0612 のまま、整数の式・閉包・`var` を読む `let` が E0612 のまま。

### 20.7 差分テストの結果

| 項目 | Round 25 | Round 26 |
|---|---|---|
| Lean でコンパイルした題材 | 367 件 | 373 件（Round 26 の題材 5 件を含む） |
| `decide` で確かめた反例・例 | 622 件 | 659 件（Round 26 の題材は 37 件） |
| 食い違い（評価器と Lean の意味の違い） | 0 件 | 0 件 |
| 除外 | 15 件 | 15 件（同じ内訳） |
| 感度の確認（述語・関数などの中の変異） | 50 件 | 112 件（Round 26 の題材で 62 件増。全部 Lean の `decide` で落ちる） |

実装の途中で見つけたこと（評価器の側の食い違いは 0 件）:

- 感度の確認で、`past_fun_var_sig` の反例の「状態 0 と 1 を入れ替え」が落ちなかった。反例が「空の状態と満杯の状態」の 2 周期で、入れ替えても反例のままだったため（書き出しの誤りではない）。題材に `init { no Live  no Mark }` を足して、初期状態を固定した。
- 2 項の関係の引数（`Uso800.subsetFns2`）の反例・例は、`maxRecDepth` の既定では `decide` が落ちる（`has_wide_hoist` で `set_option maxRecDepth 100000 in` を付けるようにした）。
- 最初に考えた「`Bool` に `decide` する」方式（20.2 節の (a)）は、`Decidable` が定理の文・定義（ラッソのない場所）で作れないので、試す前に外し、`Prop` の関数（`RelP`）にした。

### 20.8 [案]・確認したいこと

- 関数の定義を `Prop` の関数で書いた（20.2 節）。反例・例が書き出せる仕様では、呼び出しは展開されるので定義は使われない。定義を書かずにコメントだけにする案もある（定義は読み手のためだけなので）。
- 整数の式の中の時相の演算子（`#everHeld[b] > 1` など）を書き出すには、桁あふれの偽の側と `IV N` を含む `PerM` の別のインスタンスが要る。需要が出るまで E0612 のまま。
- 閉包を `RelP` にするには、`Rel.closure` を `Prop` の関数（反復二乗の `∃`）で書き直す必要がある。時相の演算子を含む関係の閉包は、題材で見たことがない。
