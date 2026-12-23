# 03 状態遷移・振る舞いの扱い方（Round 2 調査）

調査日: 2026-11-23。「確認済み」は下記の一次資料で確認した内容、「所見」は調査者の推論や一般知識（要裏取り）。

## 1. 要点（結論）

- MVPは「Alloy 6 のサブセット」を狙う。`var` による可変シグネチャ/関係、プライム `'`、future 演算子 `always / eventually / after / until`、有界トレース長（steps）まで。
- 無限トレースは Electrum 方式の (k,l)-ラッソで表現する。ループ選択変数方式は k に線形で、SAT との相性が良い。
- 過去演算子、`releases`、`;` は構文糖衣または第2段階に回す。
- 無界検査は MVP に入れない。ただしソルバー抽象を、BMCだけでなく「状態遷移系（Init / Trans / Prop）」を渡せる形にしておく。これで後から k-induction と、外部 nuXmv/IC3 バックエンドを足せる。
- 公平性は第2段階。デッドロック検出は MVP でも「有限トレースで遷移不能な状態」として安価に入れられる。
- stuttering は Alloy 6 には自動では入らない（TLA+ とは逆）。ユーザーが `unchanged` を書く方式なので、フレーム条件の補助構文が必要。

## 2. Alloy 6（Electrum 由来）の時相機能

### 2.1 確認済みの仕様

- インスタンスは無限の状態列で、解析器は有限の「ラッソ」トレース（最後の状態が以前の状態か自分自身へ戻る）で表す。[spec]
- `var` を付けたシグネチャ/フィールドは状態ごとに値が変わる。付けないものは静的。[spec]
- 演算子:
  - 未来: `always`, `eventually`, `after`, `until`, `releases`, `;`（`a ; b` は `a and after b`）
  - 過去: `before`, `historically`, `once`, `since`, `triggered`。`before` は状態0で偽。[spec]
- `x'` は「次状態での x の値」で、真偽値ではない。[time docs]
- ファクトや述語は既定では初期状態にのみ適用される。後続状態への制約には時相演算子が必要。[time docs]
- `until` は `(Q releases P) and eventually Q`。つまり右辺がいずれ成立することも要求する。この点は利用者がよく誤解する。[time docs, Hillel Wayne]
- `always eventually x` と `eventually always x` は別物。量化子を時相演算子の外側に置くと初期状態しか拘束しない、という落とし穴もある。[Hillel Wayne]
- トレース長は `for M..N steps`（ループ遷移を含めて数える）。既定は 10 steps。`for 1.. steps` で無界検査になる（完全検査をサポートするソルバーが必要）。[spec]
- 遷移は自由記述で、フレーム条件（変化しない部分）を書かないと次状態が不定になる。`unchanged[b]` のような補助述語を自分で書く。[Hillel Wayne]

### 2.2 ラッソの意味論とエンコード

- Electrum/Pardinus は無限実行を (k,l)-ループとして表す。k+1 個の状態を持ち、最後の状態が状態 l に戻る。bounded モードでは k ≤ n を k=0 から順に増やして探索する。[JAR22]
- 可変関係には「状態」次元が付き、時相演算子はトレース意味論に展開される。[JAR22]
- 過去演算子を使うと、ループ部分を過去演算子のネスト深さ分だけ展開する必要がある。[JAR22]
- 有限スコープなので状態空間が有限になり、「ultimately periodic」性により、あらゆる振る舞いをラッソで網羅できる（完全性の根拠）。[JAR22]
- 一般の BMC 側の標準形（Biere 他）:
  - ループ選択変数 l_0..l_k を用意し、高々1つだけ真にする。l_j が真なら s_k の次は s_j。全て偽なら有限プレフィックス（過小近似）。
  - 固定点意味論で、until は最小不動点、release は最大不動点。
  - サイズは k に線形（約 O(|I| + k·|T| + k·|ψ|)）。旧来のエンコードは O(|ψ|·k^3〜k^4)。
  - 過去演算子まで含めても k と式サイズに線形だが、最短反例は保証できない。仮想展開で最短性を保つと式サイズに2乗になる。[Biere cs/0611029]

### 2.3 バックエンド

- Alloy 6 は SAT（bounded）のほかに NuSMV / nuXmv に対応する。ただし利用者が別途インストールする必要がある。[alloy6.html]
- 完全検査（`1.. steps`）は小さなモデルで、かつ有界検査で反例が出なかった後に使うよう推奨されている。メモリ不足や長時間化がありうる。[alloy6.html]
- nuXmv の完全モードは k-liveness アルゴリズム（`check_ltlspec_ic3`）、つまり IC3 系を使う。[JAR22]
- 性能評価（JAR22）:
  - 充足可能な問題では bounded SAT/SMV ともに大きなサイズまで扱える。
  - 充足不能（反例なし）の問題は、小さい間は SMV が速いことが多く、サイズが増えると SAT が勝つ。
  - Glucose は MiniSAT より安定して速い。

## 3. BMC と k-induction

| 手法 | 何が言えるか | 必要なもの | 弱点 |
|---|---|---|---|
| BMC（長さ k まで） | 長さ k 以内に反例が「ない」/あれば反例トレース | 遷移を k 回展開 | 反例なしは「k まで」の保証にとどまる |
| BMC + ラッソ | 活性（eventually 等）の反例（無限ループ）も探せる | ループ選択変数 | 上記と同じ。式サイズは k に線形 |
| k-induction | 安全性の無界証明（base: k 以内で反例なし、step: k+1 連続で P が成り立てば次も P） | 単純パス制約（状態が全て異なる）で完全になる | 制約が O(n^2) 個の不等式、帰納的でない性質は k を上げても通らないことがある |
| IC3/PDR | 安全性の無界証明（帰納的不変量を自動生成） | 専用実装（フレーム列、クラウゼ一般化） | 実装が重い。純 Rust で自作するのは MVP では過大 |

- k-induction（Sheeran-Singh-Stålmarck）:
  - base case は初期状態から長さ k までで P が成り立つこと。
  - step case は、P が成り立つ k+1 個の連続状態があるとき次状態でも P が成り立つこと。
  - 単純パス（全状態が異なる）制約を足すと、有限状態系で完全になる。足さないと不完全。[FMCAD00]
- 所見: k-induction は BMC の SAT 入力にほぼそのまま乗る。MVP の次の段階で入れるのに最も安い無界手法。IC3 は外部（nuXmv や ABC 等）に任せる方針が現実的。

## 4. TLA+ / Quint との比較

| 観点 | Alloy 6 | TLA+ | Quint |
|---|---|---|---|
| 状態 | `var` シグネチャ/フィールド（関係） | 変数（値の集合・関数） | `var`（値・Map 等） |
| 遷移 | 述語。`always (stepA or stepB ...)` を自分で書く | `Next == A \/ B ...`、`[][Next]_vars` | `action step = any { A, B }`、`init`/`step` を CLI が参照 |
| 次状態 | `x'` を式中に書く（関係として等式化） | `x' = e` | `x' = e`（1ステップに各変数1回、未代入はツールが検出） |
| stuttering | 自動では入らない。明示（`unchanged` や no-op 述語）が必要 | `[Next]_vars` で標準的に許す | `orKeep`（TLA+ の `[A]_x` 相当）で明示 |
| フレーム条件 | 手書き（`unchanged` 補助） | `UNCHANGED vars` | `unchanged(x)` と、全変数の代入チェック |
| 公平性 | 標準構文なし（`always eventually enabled => ...` で自作） | `WF_vars(A)`, `SF_vars(A)` | `weakFair`, `strongFair` |
| 検査 | SAT（有界）/ nuXmv（有界・無界） | TLC（明示状態）/ TLAPS | simulator / Apalache（SMT）/ TLC |
| 非決定性 | 関係なので自然 | `\E x \in S : ...` | `nondet x = oneOf(S)` |

- Quint の確認済み事項: `all { ... }` は並列合成（代入順序なし）、`any { ... }` は有効な action を非決定的に1つ選ぶ。時相では `always`, `eventually`, `next`, `unchanged`, `orKeep`, `weakFair`, `strongFair`, `enabled` が TLA+ に対応づけられている。[Quint lang.md]
- TLA+ ではデッドロックが「無限の stuttering」として現れる。TLC の deadlock チェックが過検出する場合があり、設定で切る例が紹介されている。[Ilya Sergey PFM24]
- 弱い公平性: action A が継続的に有効なら A がいずれ実行される。強い公平性: A が繰り返し有効なら実行される。[同上]

## 5. 公平性とデッドロック

- 公平性（所見）: ラッソ上では `WF(A)` を `always eventually (not enabled(A) or A)` に展開できる。ラッソ内だけで評価する式として書け、新しい仕組みは不要。構文糖衣で提供できる。
- デッドロック（所見）: Alloy 6 は「次状態がない」状態を許さない（トレースは無限）ため、遷移が全て不能な状態は「ステップ述語が充足不能」として現れ、有限トレース長でも探索で見つかる。検査は `run { init and always step }` が充足可能かどうかや、`enabled(step)` を示す補助で書ける。TLA+ の deadlock は stuttering の自己ループで見えるので、仕組みが異なる点に注意。
- MVP に入れるなら、「到達可能状態で `step` が全て不成立」を検査する専用コマンド（`check deadlock`）が、利用者の期待に最も合う（所見）。

## 6. MVP 範囲の提案

### 入れる（第1版）

1. `var sig` / `var` フィールド、静的と可変の区別。
2. プライム `'`（次状態参照）。
3. 時相演算子: `always`, `eventually`, `after`, `until`。`releases` は `until` の双対として内部で導出する。
4. 状態遷移の書き方:
   - `init` 述語と `action`（Quint 風の名前付き遷移）。
   - `step = A or B ...` に相当する構文（`any { }` 糖衣）。
   - `unchanged(x, y)` と、「action で触れていない `var` を自動で unchanged にする」フレーム補助（Alloy のよくある落とし穴を避ける）。
5. 有界トレース: `for N steps`、ラッソ（ループ選択変数、k に線形）。既定は Alloy と同じ 10 steps を踏襲。
6. `check`（反例探索）と `run`（例示）。反例はトレース（状態列とループ位置）で出力。
7. デッドロック検査 `check deadlock`（有界）。
8. 反例の最短化: k を 0 から順に増やす（Electrum と同じ反復）。

### 後回し（第2版以降）

- 過去演算子（`before`, `historically`, `once`, `since`, `triggered`）。ループの展開が必要でエンコードが複雑化するため。
- `releases`, `;` の公開（糖衣）。
- 公平性構文（`fair`/`weakFair`）。
- k-induction（無界の安全性証明）。SAT エンコードの再利用で最安。
- 無界の外部バックエンド（nuXmv / IC3）。ソルバー差し替え層に「遷移系 IR」を渡す口を用意するだけにする。
- 複数の `var` を持つ量化付き遷移の対称性簡約（Electrum は状態ごとの対称性破りを使う）。

### 設計上の注意

- 時相演算子ごとにスコープが切り替わり、演算子の外で量化した値を中へ持ち込めない（Alloy の仕様）。利用者がハマるので、型検査/警告を早めに入れる。
- `until` が「右辺がいずれ成立」を要求する点は仕様書に明記する。
- 時相演算子の外の述語は初期状態の評価になる（Alloy 同様）。紛らわしいので `always` を省略した場合の警告を出す案がある。
- IR は「Init(s0) / Trans(s,s') / Prop(trace)」の3つで保持し、BMC・k-induction・外部 MC のどれにも落とせるようにする。

## 7. 出典

- Alloy 6 言語仕様（Temporal）: https://alloytools.org/spec.html
- Alloy 6 リリース/ソルバー: https://alloytools.org/alloy6.html
- Alloy ドキュメント Time: https://alloy.readthedocs.io/en/latest/language/time.html
- Hillel Wayne, "Alloy 6": https://hillelwayne.com/post/alloy6/
- Electrum / Pardinus（JAR22）: https://repositorium.uminho.pt/bitstream/1822/89201/1/JAR22.pdf
- Electrum 参考（counterexample exploration）: https://arxiv.org/pdf/1912.10634
- Biere 他, Linear Encodings of Bounded LTL Model Checking: https://arxiv.org/pdf/cs/0611029
- Sheeran, Singh, Stålmarck, Checking Safety Properties Using Induction and a SAT-Solver: https://www.di.ens.fr/~pouzet/cours/mpri/sheeran-FMCAD00.pdf
- Quint 言語マニュアル: https://github.com/informalsystems/quint/blob/main/doc/lang.md
- Quint 言語基礎: https://quint.sh/docs/language-basics
- Specifying Liveness in TLA+（公平性・deadlock・stuttering）: https://ilyasergey.net/PFM24/week-06-tla.html
