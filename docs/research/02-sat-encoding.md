# Round 2 調査: 関係論理を SAT に変換する方法

調査日: 2026-11-23 / 対象: Rust 製・Alloy 風仕様検証言語の設計 Round 2
凡例: [確認] = 取得した資料で確認 / [知識] = 今回の取得では確認できていない一般知識（実装前に要再確認）

---

## 1. 全体像（Kodkod 型パイプライン）

```
 仕様(AST) → 型検査 → 展開(scope/bounds確定) → Skolem化 → 関係IR
    → [境界つき行列翻訳] → ブール回路(DAG, 共有あり) → CNF(Tseitin) → SATソルバ
                                   ↑ 対称性除去述語を追加(AND)
 SAT解 → 行列の変数値を読み戻し → 関係インスタンス(反例/例)
 UNSAT → (任意) coreから元の式へ逆引き
```

## 2. Kodkod の方式 [確認: Torlak 博士論文 / TACAS'07]

### 2.1 関係 = ブール行列 + 上下界
- 論理は「関係 R の下界(lower)と上界(upper)」で与える。arity a の関係は宇宙 n 原子上の a 次元行列。
- 各セルの決め方:
  ```
  tuple ∈ lower          → 定数 true
  tuple ∈ upper \ lower  → 新しい SAT 変数
  tuple ∉ upper          → 定数 false
  ```
- 例: `sig Node` を {n0,n1,n2}、`edge: Node->Node` で上界を全組とすると edge は 3x3=9 変数。型で絞れる場合は上界が小さくなり変数が減る。
- 定数 false は上に伝播して消えるので「使わない変数」は作られない（論文では型付き行列より有利と比較）。
- 部分解（一部が固定された問題）は下界として表現でき、固定が多いほど安くなる（Sudoku 6600問で平均約14倍高速、全盤面を与えた場合）。

### 2.2 演算 = 行列演算
| 関係演算 | 行列演算 |
|---|---|
| `a + b`, `a & b`, `a - b` | セルごとの OR / AND / AND-NOT |
| `a . b`（結合） | ブール行列積（OR_k a[i,k] AND b[k,j]） |
| `~a` | 転置 |
| `a -> b` | 外積（直積） |
| `a in b` | AND_ij (a[ij] => b[ij]) |
| `some a` | OR_ij a[ij] |
| `all x: S \| F` | 各 x を具体化した F の AND（量化子の展開） |
| `some x: S \| F` | Skolem化 or OR 展開 |

### 2.3 疎行列
- 非ゼロセルだけを平衡木で保持。セル添字 (i1..ik) → キー Σ ij·n^(k-j)。連続する 1 は範囲ノード 1 つに圧縮（全関係は 1 ノード）。
- 2 行列の OR は O((m1+m2) log(m1+m2))。
- Rust では `BTreeMap<u64, BoolRef>` か、固定サイズの `Vec<Option<BoolRef>>` + 非ゼロ index 配列で足りる。

### 2.4 共有部分の検出（Compact Boolean Circuit, CBC）
- ブール式を DAG の回路（AND/OR/NOT/ITE）で表し、同一部分式を 1 ノードに共有（ハッシュコンシング）。
- 多入力 AND/OR で、|X|^k 個に展開される量化式の 2 入力ゲート数を大幅に減らす。
- 「部分的に正準」: 二分木深さ d (実験では d=3) までの局所的簡約規則（x AND NOT x = false 等）を定数時間で適用。
- 効果: ある問題で共有なし(RBC)だと +258,528 変数 / +324,666 節、解く時間約 36.7 倍。**共有は必須**。
- 実装の要点: ファクトリ関数 `mk_and(children)` がキャッシュ表を引き、定数畳み込み・平坦化・ソート・重複除去・補元検出を行う。

### 2.5 CNF 化
- 回路から Tseitin 変換（ゲートごとに補助変数。片方向 Plaisted-Greenbaum も可 [知識]）。
- 最終的な SAT 変数 = (関係セル変数) + (ゲート補助変数)。

## 3. 推移閉包 (^r, *r)

### 3.1 反復二乗法（Kodkod 方式）[確認: 方式のみ。サイズ数値は論文抜粋に記載なし]
```
M0 = r
M1 = M0 | (M0 . M0)      -- 長さ ≤2 の道
M2 = M1 | (M1 . M1)      -- 長さ ≤4
...
M_k : 2^k ≥ n（n=原子数）になるまで  → ^r = M_ceil(log2 n)
*r = ^r | iden
```
- 行列積 1 回 = O(n^3) ゲート（疎なら減る）。回数は ceil(log2 n)。合計 **O(n^3 log n)** ゲート [知識: 理論値、論文の数値ではない]。
- 論文の結論でも「閉包で Kodkod はスケールが悪い」と明記 [確認]。
- 緩和策:
  - 上界/下界が小さければ疎行列で劇的に減る（型で道が張れない所は false）。
  - 閉包の対象が「関数的（各ノードの出次数 ≤1）」と分かれば鎖展開でほぼ線形にできる（Portus の scalar 関数向け最適化: サイズ k の鎖展開 [確認]）。
  - `^r` がそのまま `some`, `no`, `in` 等に使われるときの部分最適（例: `no iden & ^r` = 非循環）は専用の述語エンコード（順序変数: 各ノードに rank を付け辺が rank を増やすと制約）で O(n^2 × bit) 程度にできる [知識]。**ただし Kodkod はこれを標準では行わない**。独自言語の差別化ポイント候補。
  - 状態遷移の到達可能性は閉包でなく「ステップ展開」(k 歩)で表すのが本筋（4.2節）。

### 3.2 参考: SMT 系
- FORTRESS: 反復二乗で ceil(log k) 個の補助定義、Portus は「公理でなく定義」の方が Z3 で速いと報告 [確認]。
- 公理ベースの近似閉包は不健全な反例を出す（El Ghazi らの報告: 9 件中 3 件）[確認]。**閉包は必ず正確(有界で完全)に実装すること**。

## 4. 対称性の除去

### 4.1 なぜ必要か
- 原子は名前以外区別がない → n! 通りの同型解。UNSAT の証明で全て潰す必要があり、爆発的に遅くなる。

### 4.2 lex-leader [確認: Torlak 論文/Shlyakhter]
- 対称性 l (原子の置換) に対し、状態空間ビット列 V を固定順に並べ、述語 `V ≤_lex l(V)` を追加。各同値類で最小の解（のうち少なくとも 1 つ）が残るので **SAT/UNSAT は保存**される。
- 全置換は n! 個で非現実的 → **隣接原子の互換 (i i+1) だけ**を使う部分的な破りが定番（Shlyakhter; Alloy 3 以降）[知識: 本文チャプタは取得できず]。
- Kodkod: 境界から**対称クラス(原子の同値類)を貪欲に検出**し (GBP: greedy base partitioning)、グラフ自己同型より速い。ミリ秒で検出（例 8ms）、完全検出は 35% タイムアウト・残りも約 8125 倍遅い [確認]。
- 検出アルゴリズム概略:
  ```
  1. 原子を「同じ型/同じ境界内位置」で初期クラスタに分割
  2. 各関係の上下界が「クラス内の原子入替で不変」かを確認、不変でなければクラスを細分
  3. 残ったクラス内で隣接互換の lex-leader 述語を生成
  ```
- 下界・定数に現れる原子は対称でない（Pardinus も定数原子を含む境界式は対称除去で無視）[確認]。

### 4.3 効果
- UNSAT 証明（= 「反例なし」の確認）で特に効く。SAT 側（反例探し）は元から見つかりやすいので効果は小。
- 述語サイズが問題。関係を並べる順（変数順）で効きが変わる。
- 時間付き（遷移系）では「前の全状態まで対称だった原子のみ対称」とする時間方向の対称除去が必要 [確認: Pardinus JAR'22]。不変関係（初期構造）を最優先で並べる。

## 5. 整数の扱い

- Alloy: Int は常にビット幅で有限。既定 4bit = -8..7（2 の補数）、**オーバーフローは巻き戻し**（5+1+6 = -4）[確認: Practical Alloy]。
- ビット幅を上げると SAT 化が大幅に遅くなる [確認]。`f.size > 10` が 4bit だと 10 が表現不能で反例が見つからない例あり（巻き戻りは反例を隠す）[確認]。
- Kodkod の内部は整数を 2 の補数ビットベクタ（回路）で表し、加算は桁上げ加算器、比較・乗算も回路 [知識]。
- 言語設計への示唆:
  1. 整数は**ビット幅をスコープで明示**（既定 4〜5bit）。
  2. オーバーフロー方針を選べるようにする: (a) wrap（Alloy 互換）、(b) **overflow を「制約違反=不可解」にする**（Alloy の Prevent overflows 相当、既定にすると安全）、(c) 検出して警告。**既定は (b)+警告表示を推奨**（反例が隠れる件を警告）。
  3. 整数を「原子集合 Int」とビット回路の両対応にすると複雑。**最初は整数を原子に持たず、ビットベクタ値（`Bv<N>`）の別型**にして、関係と混ぜない案が実装が楽。
  4. 順序だけ要る場合は `ordering`（全順序）の方が軽い [確認: 公式推奨]。

## 6. 反例の最小化と unsat core

- unsat core: Kodkod は**再利用型コア抽出 (RCE)**: 解決(resolution)証明を出す SAT（MiniSat）の学習節を再利用しつつ繰返し絞込み。平均で NCE 比約 14 倍、SCE 比約 7 倍速。OCE が最速だがコアは最小の約 2.6 倍大きい [確認]。
- 使い道:
  - 「仕様が矛盾している/反例なし」の理由として、どの式(ファクト・アサーション)が関与するかを表示。
  - 回路ノード → 元の AST 式の対応表（ソースマップ）が必要。**IR 設計時に各ゲートに origin(ExprId) を付ける**。
- 純 Rust SAT で証明ログ(DRAT/resolution)を出すのは追加実装。**簡易版**: 各トップレベル式に「選択子リテラル」を付け assumption で解き、UNSAT 時の最終衝突の assumption 集合 (analyze_final) を返す → 最小とは限らないが安価 [知識]。さらに削除ベース最小化（1 式ずつ外して再 SAT）を任意で。
- 反例の最小化（人に見やすい例）: Pardinus の target-oriented model finding は「目標からの距離を最小化」する [確認: 存在のみ。詳細は未取得]。簡易版は、セル変数の true 数を最小化する逐次的な追加制約（カーディナリティ制約を減らしていく）、または 1 つずつ要素を false 固定して再 SAT。

## 7. Pardinus など後継の工夫 [確認: JAR'22 抜粋]

- Kodkod に **LTL（過去演算子込み）**を追加。可変関係に状態次元を足し、`k+1` 状態・ループ戻り先 `l ≤ k` の (k,l)-loop を探す。k=0 から n まで増やし最初の成功で停止。
- 過去演算子があるとループ状態の真理値が展開回数に依存 → ループを ⌊φ⌋（過去演算子の入れ子深さ）回展開すれば健全。
- 列挙: SAT ソルバを生かしたまま「前の解を除外する節」を足す増分求解（ループ除外には loop_i 変数）。
- 完全(非有界)検査用に SMV 系 (NuSMV/nuXmv) バックエンド、分解戦略・並列戦略。小さいと SMV、大きいと SAT が勝つ傾向。Glucose が MiniSat より一貫して速い。
- 意味: 我々の言語の「状態遷移の有界探索」は **Pardinus 型（状態次元付き関係を展開）か、素朴な k ステップ展開**。ループ検出（活性・liveness）をやらない最初の版では (k,l)-loop は不要で、**安全性(always)だけなら単純展開で足りる**。

## 8. Rust 実装向け中間表現 (IR) 案

### 8.1 層構成
```
Surface AST  →(型検査/展開)→  Rel-IR(関係式, 境界つき)  →(行列翻訳)→  Circuit-IR(ブール回路DAG)  →(Tseitin)→  CNF
                                  ▲ origin 付与                         ▲ 共有・簡約              ▲ SatBackend trait
```

### 8.2 Rust スケッチ
```rust
// ---- Rel-IR: 具体化済み（scopeが決まった後）の関係式 ----
pub struct Universe { atoms: Vec<Atom> }        // 原子 0..n
pub struct RelDecl { name: Sym, arity: u8, lower: TupleSet, upper: TupleSet }

pub enum RelExpr {
    Var(RelId), Const(TupleSet),
    Union(Box<RelExpr>, Box<RelExpr>), Inter(..), Diff(..),
    Join(..), Product(..), Transpose(..),
    Closure(Box<RelExpr>),        // ^r  （*r は Closure | Iden）
    Iden, Univ,
    IfThen(Box<Formula>, Box<RelExpr>, Box<RelExpr>),
    Comprehension(Vec<(VarId, RelExpr)>, Box<Formula>),
}
pub enum IntExpr { Const(i64), Card(Box<RelExpr>), Add(..), Sub(..), Cmp(..), SumOf(..) }
pub enum Formula {
    In(RelExpr, RelExpr), Eq(..), Some(RelExpr), No(RelExpr), One(RelExpr), Lone(RelExpr),
    Not(..), And(Vec<Formula>), Or(Vec<Formula>), Implies(..), Iff(..),
    Forall(Vec<(VarId, RelExpr)>, Box<Formula>), Exists(..),
    IntCmp(IntExpr, Op, IntExpr),
    Origin(ExprId, Box<Formula>),     // core/ソースマップ用
}

// ---- Circuit-IR: ハッシュコンシングされたブール回路 ----
#[derive(Copy, Clone, Eq, PartialEq, Hash)]
pub struct Lit(i32);                  // 符号付き: 負 = NOT（NOTをノードにしない）
pub enum Gate { Const(bool), Input(VarId), And(Box<[Lit]>), Or(Box<[Lit]>), Ite(Lit, Lit, Lit) }
pub struct Circuit { nodes: Vec<Gate>, cache: HashMap<Gate, NodeId>, origin: Vec<Option<ExprId>> }
impl Circuit { fn mk_and(&mut self, xs: impl IntoIterator<Item=Lit>) -> Lit; /* 定数畳込・平坦化・ソート・重複・補元・深さd簡約 */ }

// ---- 行列 ----
pub struct BoolMatrix { arity: u8, n: usize, cells: BTreeMap<u64, Lit> }   // 疎。欠落 = false

// ---- ソルバ差し替え ----
pub trait SatBackend {
    fn new_var(&mut self) -> Var;
    fn add_clause(&mut self, c: &[Lit]);
    fn solve(&mut self, assumptions: &[Lit]) -> SatResult;   // Sat / Unsat / Unknown
    fn value(&self, v: Var) -> Option<bool>;
    fn unsat_assumptions(&self) -> Vec<Lit> { vec![] }        // core用（任意実装）
}
```

### 8.3 設計上の決定事項（案）
1. NOT はノードにせず Lit の符号で持つ（AIG 流。メモリ・簡約が楽）。
2. 全 AND/OR は多入力・順序正規化・ハッシュコンシング。
3. 量化子は必ず**具体化してから**回路化（具体化する前に Skolem 化で存在量化を消す）。
4. `Origin` をゲートに紐づけ、core→元式の逆引きを可能に。
5. 推移閉包は IR の `Closure` として保持し、翻訳時に (a) 反復二乗 (b) 鎖展開（関数的な場合）(c) 特殊パターン（非循環）を選ぶ最適化パスを置く。
6. 対称除去は「境界(Universe+RelDecl)」だけから生成する独立モジュール（回路に AND を足すだけ）。ON/OFF 可能にしてテストで UNSAT/SAT 一致を差分検証。
7. 状態遷移は `Relation[t]`（時刻次元）を持つ展開 pass で Rel-IR を k ステップ分に具体化（Pardinus 型の簡易版）。

## 9. 実装順序の提案
1. 疎ブール行列 + CBC + Tseitin + 純 Rust CDCL（または DPLL から）→ 構造検証が動く。
2. 反復二乗の閉包 + 簡約テスト。
3. 隣接互換 lex-leader（クラス検出は単純な型/境界ベースから）。差分テスト（ON/OFF で結果一致）。
4. 整数（ビットベクタ、overflow 方針）。
5. 状態遷移展開（k ステップ）。
6. core（assumption ベース）→ 反例最小化。

---

## 出典 (URL)
- Torlak, "A Constraint Solver for Software Engineering: Finding Models and Cores of Large Relational Specifications" (MIT 博士論文): https://dspace.mit.edu/bitstream/1721.1/46789/2/428811198-MIT.pdf
- Torlak & Jackson, "Kodkod: A Relational Model Finder" (TACAS 2007): https://link.springer.com/doi/10.1007/978-3-540-71209-1_49
- Shlyakhter, "Generating effective symmetry-breaking predicates for search problems" (MIT 博士論文; Ch.4 は未取得): https://dspace.mit.edu/bitstream/1721.1/30184/2/60680023-MIT.pdf
- Macedo, Brunel, Cunha et al., "Pardinus: A Temporal Relational Model Finder" (JAR 2022): https://repositorium.uminho.pt/bitstream/1822/89201/1/JAR22.pdf (概要: https://link.springer.com/article/10.1007/s10817-022-09642-2)
- Pardinus リポジトリ: https://github.com/haslab/Pardinus
- Target-oriented relational model finding: https://repositorio.inesctec.pt/handle/123456789/4143 (本文未取得)
- Portus (SMT での閉包・Kodkod 比較): https://arxiv.org/pdf/2411.15978v3
- Practical Alloy, Working with integers: https://practicalalloy.github.io/chapters/structural-topics/topics/integers/index.html
- Preventing Arithmetic Overflows in Alloy (ABZ'12): https://people.csail.mit.edu/aleks/website/papers/abz12-overflow.pdf

## 未確認・要追加調査
- 反復二乗のゲート数の公式な数値（論文本文の該当節）、非循環専用エンコードの実測。
- Shlyakhter の lex-leader 本文（隣接互換、述語サイズ、効果の数値）。
- Kodkod の整数回路の詳細（加算器・乗算の実装、Skolem 化の詳細）。
- target-oriented の本文、増分求解 + 純 Rust SAT の証明ログ対応。
