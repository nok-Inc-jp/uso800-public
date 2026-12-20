# 10. 内部の設計

この章は、uso800 を作る人・直す人のための地図です。仕様のテキストが SAT ソルバーに渡り、反例になって戻るまでを、ファイルと型の名前で追います。
入門（[2 章](02-tutorial.md)）を読み終えていて、Rust が読める人を想定します。使うだけなら読まなくても困りません。
SAT の言葉は、ここで一度だけ説明します。[CNF](glossary/05-internals.md#cnf) は「節の AND」の形の論理式で、節はリテラル（変数かその否定）の OR です。UNSAT（充足不能）は、論理式を真にする割り当てが 1 つもないことです（[充足可能・充足不能](glossary/03-checking.md#sat)）。
言葉の意味は[用語集](glossary/05-internals.md)で図つきで説明しています。この章は「どのファイルの、どの関数がそれをしているか」を書きます。

[仕様書の目次へ戻る](README.md)

## 10.1 全体の見取り図

uso800 は、仕様を何段かの形に順に作り替えて、最後に SAT ソルバーへ渡します。段の名前と、受け持つファイルは次のとおりです。
詳しい考え方は[変換の流れ](glossary/05-internals.md#pipeline)にあります。

```mermaid
flowchart LR
  src[".uso のテキスト"] --> parse["構文解析<br/>uso800-syntax"]
  parse --> mod["モジュールの展開<br/>modules.rs"]
  mod --> tc["型検査<br/>typeck.rs"]
  tc --> model["Model<br/>model.rs"]
  model --> bd["スコープ確定<br/>bounds.rs"]
  bd --> tr["翻訳<br/>translate.rs と matrix.rs と bitvec.rs"]
  tr --> circ["Circuit<br/>circuit.rs"]
  circ --> cnf["CNF 変換<br/>cnf.rs"]
  cnf --> sat["SatBackend<br/>uso800-sat"]
  sat --> back["読み戻し<br/>run.rs"]
  back --> ev["評価器で検算<br/>eval.rs"]
  ev --> res["結果 JSON<br/>result.rs"]
```

Rel-IR は、この図の「翻訳」の段の名前です。`Rel-IR` という名前の型や専用のモジュールはありません。
`translate.rs` は、型検査で作った `Model`（`model.rs`）と、スコープを確定した `Bounds`（`bounds.rs`）を読みます。
そこから直接、ブール行列（`BoolMatrix`）を作ります。
段とコードの対応は次のとおりです。

| 段 | 入るもの | できるもの | 主なファイル |
|---|---|---|---|
| 構文解析 | テキスト | AST と診断 | `crates/uso800-syntax/src/{lexer,parser,ast}.rs` |
| モジュールの展開 | AST | `open` を展開した平らな AST | `crates/uso800-core/src/modules.rs` |
| 型検査 | AST | 型つきの `Model` | `typeck.rs` と `typeck/` |
| スコープ確定 | `Model` とスコープ | 原子の置き場 `Bounds` | `bounds.rs` |
| 翻訳（Rel-IR） | `Model` と `Bounds` | 行列とゲート | `translate.rs`・`matrix.rs`・`bitvec.rs` |
| 回路 | ゲートの要求 | 共有つきの AND 回路 | `circuit.rs` |
| CNF 変換 | 回路 | 節 | `cnf.rs` |
| 求解 | 節 | 充足可能か・矛盾の原因 | `crates/uso800-sat` |
| 読み戻しと検算 | 真偽の割り当て | `Instance` か `Trace` | `run.rs`・`eval.rs`・`instance.rs`・`trace.rs` |
| 結果 | `Outcome` | 結果 JSON | `result.rs` |

コマンド 1 つの流れは、`run.rs` の次の 2 つの呼び出しにまとまっています。
CLI も MCP もブラウザ版も、同じ 2 つを呼びます。

```text
let prepared = prepare_command(&model, index);   // 翻訳まで（translate_ms）
let outcome  = prepared.solve(&mut backend);     // CNF・求解・読み戻し・検算（solve_ms）
let json     = build_result(&prepared, &outcome, ...);
```

core は `std::time` を使いません。時間は呼び出し側（CLI など）が測って渡します。
WASM に載せるためと、テストを決定的にするためです。

`prepare_command` が返す `Prepared` は、翻訳の結果に応じて次のどれかの状態を持ちます。

| 状態 | 意味 |
|---|---|
| `Ready` | 翻訳できた。普通の `check`・`run` |
| `Unsupported` | まだ対応していない式がある（理由つき。`E0390`） |
| `Resource` | 大きすぎて翻訳をやめた（`E0901`。10.14 節） |
| `Deadlock` | `check deadlock`。有限の道を長さの小さい順に探す |
| `Inductive` | `check inductive`。base と step の 2 つの問題 |
| `Unbounded` | `unbounded steps`。k を増やしながら解く |
| `Contradiction` | `example` の代入が、sig の宣言と食い違っていると、翻訳の前に分かった |

`Unbounded` と `Inductive` の中身は、[4 章](04-semantics.md)の話です。この章は `Ready` を中心に書きます。

## 10.2 読む段: 構文解析・モジュール・型検査

構文解析は `uso800-syntax` が受け持ちます。この crate は入出力に触れない純粋なライブラリで、WASM にもそのまま載ります。
字句（`lexer.rs`）、再帰下降の構文解析（`parser.rs`）、AST（`ast.rs`）、診断（`diag.rs`）に分かれています。
診断の番号は `diag::codes` にまとまっています。百の位が段を表します（`E01xx` が字句、`E02xx` が構文、`E03xx` が型）。

`typeck::load` が、読み込みの入り口です。構文解析のあと、エラーがなければモジュールを展開して、型検査にかけます。

```text
parse → (needs_resolution なら) modules::resolve → typeck::check → Loaded { model, diagnostics }
```

構文エラーがあるときは、型検査をしません。壊れた AST で連鎖した型エラーを出さないためです。
エラーが 1 つでもあれば `model` は `None` になります。警告だけなら `Some(Model)` が返ります。

モジュール（`module`・`open`）は、型検査の前に展開します。`open` したモジュールの宣言を、1 つの平らな AST に混ぜます。
それ以降の段（型検査・翻訳・Lean への書き出し）は、展開した結果だけを読みます。
標準ライブラリ（`util/ordering` など）は `crates/uso800-core/src/stdlib/*.uso` にあり、バイナリに埋め込まれています。
モジュールの読み方は `ModuleSource` で差し替えられます。CLI は `FsSource`（ファイル）、ブラウザは `NoFiles` を使います。

型検査（`typeck.rs`）は、宣言ごとに段階を分けるので、宣言の順序によらず前方参照できます。

1. sig・enum を登録して、継承を解決する
2. 述語・関数・マクロ・表明の名前を登録する
3. フィールドの型を検査する
4. 述語・関数の引数と戻り値の型を決める
5. 部分インスタンス（`inst`）を検査する
6. 述語・関数・マクロの再帰を調べる
7. 本体（`init`・`invariant`・`action`・表明・コマンド・テストなど）を検査する
8. 全体を見終わってから、`check inductive` の対象と、操作の発生の置き場所を調べます。使われていない述語の警告も、ここで出します

式の検査は `typeck/expr.rs`、操作のフレーム（触れていない値は変わらない）の解析は `typeck/frame.rs` にあります。
そのほか、`typeck/` には次のファイルがあります。
`seq.rs` は列、`inst.rs` は部分インスタンス、`objective.rs` は最小化です。`graph.rs` は、述語・関数・マクロの再帰を見つけます。

結果の `Model`（`model.rs`）は、次の段が頼りにする約束を守ります。

- すべての名前は ID（`SigId`・`FieldId` など）に解決済みで、束縛ごとに別の `VarId` を持ちます
- すべての式（`TExpr`）に `Sort`（真偽値・整数・関係）が付きます。関係には項数と各列の型があります
- トップレベルの `let` マクロは、使われた場所で展開済みです
- `enum` は、「abstract な sig と、値ごとの `one sig`」に展開済みです

翻訳器と評価器は、どちらもこの `Model` だけを読みます。だから、型検査が仕様を読み違えると、両方が同じように間違えます。
検算では見つからないこの種の誤りは、メタモルフィックテストで探します（10.18 節）。

詳しくは、[文法 6 章](../spec/grammar.md#6-エラーメッセージの方針)にあります。
型検査の細かい扱いは、[文法 9 章](../spec/grammar.md#9-型検査での細かい扱いround-6-の実装)です。

## 10.3 スコープ確定: 原子の置き場

スコープが決まると、「どの sig に原子が何個あるか」が決まります。`bounds::resolve_with` がこれをして、`Bounds` を返します。
考え方は、Kodkod（Alloy が裏で使う、関係論理を SAT に変える翻訳器）と同じ「境界」です。
仕様の中の名前ごとに、「必ず入る組」の集合（**下限**）と、「入るかもしれない組」まで含めた集合（**上限**）を先に決めます。上限に入らない組は「入らない」です。

宇宙（`Universe`）の原子は、`0..n` の連番です。並べ方は次のとおりです。

```mermaid
flowchart LR
  subgraph universe["宇宙 0 から n-1"]
    direction LR
    p1["根の sig A の置き場<br/>A の子もここ"]
    p2["根の sig B の置き場"]
    ints["整数の原子<br/>2 の bits 乗個"]
    strs["文字列の原子<br/>リテラルごとに 1 つ"]
  end
  p1 --> p2 --> ints --> strs
```

- 最上位の sig（継承の根）ごとに、連続した**置き場**（pool）を持ちます。子の sig は、親と同じ置き場の部分集合です
- `one sig` と `enum` の値は、置き場の中に**専用の原子**（`dedicated_to`）を持ちます。下限も上限も 1 です
- 整数の原子は、整数の集合 `Int` を関係として使うときだけ、sig の原子のあとに足されます。数は `2^bits` です
- 文字列の原子は、仕様に出てくる文字列リテラルごとに 1 つです（同じ文字列は同じ原子）

置き場の大きさは、`max(書かれた数, 下限の合計)` です。足りない分は黙って広げます。
原子の総数が `MAX_ATOMS`（4096）を超えると、`resource_limit` になります。

`Bounds` には、部分インスタンス（`inst`）の境界も入ります。下限にある組は定数 TRUE、上限の外は定数 FALSE になって、SAT の変数を使いません。
`inst` は、境界をあらかじめ狭める仕組みです。固定が多いほど、問題は小さくなります。

## 10.4 関係を真偽の行列にする

翻訳の中心は、関係を `matrix.rs` の `BoolMatrix`（ブール行列）として持つことです。
[Rel-IR](glossary/05-internals.md#rel-ir) の用語集に、出席簿のたとえがあります。ここでは実際の持ち方を書きます。

項数 k の関係は、原子が n 個のとき n^k 個のセルを持ちます。各セルは**回路のゲート**で、「その組が関係に入る」という命題を表します。
セルの決め方は Kodkod と同じです。

| 組の状態（下限・上限との関係） | セルの値 |
|---|---|
| 下限にある（必ず入る） | 定数 TRUE |
| 上限との差にある（入るかもしれない） | 新しい入力（SAT の変数のもと） |
| 上限の外（入らない） | セルを持たない（FALSE） |

セルは疎に持ちます。`cells: Arc<BTreeMap<u64, Gate>>` で、キーは `Σ tᵢ · n^(k-1-i)` と平らにした添字です。
FALSE のセルは持ちません。だから、型で入れない組は、翻訳の途中で自然に消えます。
`Arc` で共有しているので、行列の複製は参照の数を増やすだけです。書き換える（`set`）ときにだけ実際にコピーします。

フィールドの行列は、`build_fields`（`translate.rs`）が作ります。持ち主の sig の行列と、フィールドの型の行列の直積が、入りうる組です。
その組ごとに入力を 1 つ作り、直積のセルと AND したものがフィールドのセルです。
`var` でないフィールドは、全状態で同じ入力を使います。`var` なフィールドは、状態ごとに別の入力です。

関係の演算は、行列の演算になります。

| 関係の式 | 行列の演算 | `matrix.rs` |
|---|---|---|
| `a + b`・`a & b`・`a - b` | セルごとの OR・AND・AND-NOT | `union`・`inter`・`diff` |
| `a . b`（結合） | 行列の積 | `join` |
| `a -> b` | 直積 | `product` |
| `~a` | 転置 | `transpose` |
| `^a`・`*a` | 反復二乗（10.5 節） | `closure`・`refl_closure` |
| `a ++ b` | 上書き | `override_` |
| `a in b` | セルごとの含意の AND | `subset` |
| `some a`・`no a`・`lone a`・`one a` | セルの OR・NOT・数え上げ | `some`・`no`・`lone`・`one` |

結合（`join`）は、疎な行列の特徴を使います。右の行列はキー順に並んでいて、先頭の原子ごとに連続しています。
左のセルごとに、右のその原子の行を、キーの区間で引きます。右の全セルを走査して表を作り直すことはしません。

量化子は、定義域の行列の FALSE でないセルについて展開します。

```text
all x: D | F    =  ∧ₐ ( D[a] → F[x := a] )
some x: D | F   =  ∨ₐ ( D[a] ∧ F[x := a] )
```

`D[a]` は、定義域のセル（原子 a が定義域に入るというゲート）です。定義域が定数なら、`D[a]` は TRUE か FALSE になって、式が簡単になります。

式の翻訳は、`Translator`（`translate.rs`）が受け持ちます。入り口は 3 つです。

| 入り口 | 返すもの |
|---|---|
| `Translator::rel` | 関係の式の `BoolMatrix` |
| `Translator::int` | 整数の式の `IntVal` |
| `Translator::boolean_pn` | 論理式の（肯定のゲート, 否定のゲート） |

同じ式を、同じ束縛・同じ時刻で何度も翻訳しないよう、結果を使い回します。鍵は（式のアドレス, 時刻, 式の自由変数のいまの値）です。
葉の式（変数・sig・フィールド・リテラル）は、作り直すほうが安いので使い回しません。
使い回しを止めても回路が 1 ノードも変わらないことは、`tests/translate_memo.rs` が確かめます。

論理式を（肯定, 否定）の組で翻訳するのは、整数の桁あふれを正しく扱うためです（10.6 節）。

## 10.5 推移閉包は反復二乗で正確に

`^r` は、行列を自分に掛け合わせて、たどれる長さを倍々にして作ります。`matrix.rs` の `closure` です。
考え方は[反復二乗](glossary/05-internals.md#squaring)の用語集にあります。

```text
M := r
繰り返す:  M := M ∪ (M・M)      // たどれる長さが 2 倍になる
止める:    2^回数 ≥ n になったとき、または M が変わらなくなったとき
```

原子が n 個なら、⌈log₂ n⌉ 回の二乗で、長さ n までの道がすべて入ります。近似はしません。
ここでの n は、宇宙の原子の数ではなく、`r` の組に現れる原子から決めます。行か列に現れる原子の数を V、行にも列にも現れる原子の数を I として、V と I + 1 の小さいほうを使います（`walk_bound`）。
最短の道は途中の原子を繰り返さないので、長さはその数を超えません。例えば宇宙が 23 原子でも、`Url -> Url` の関係だけなら、Url の数までで足ります。こうすると二乗の回数が減り、節も減ります（Round 53）。
`*r` は、この結果に `iden`（恒等関係）を足します。

二乗 1 回は、密な行列で n³ 個のゲートを作ります。作り終わってから上限を確かめたのでは遅すぎます。
そこで `closure_within` は、二乗を作る**前**に、ゲートの数を見積もります。見積もりは `join_cost` で、`join` が `and2` を呼ぶ回数です。
ノードの数が `NODE_LIMIT` を超えそうなら、`None` を返します。
翻訳器は `None` を `resource_limit` にします。結合・直積も同じで、`check_cost` が作る前に見積もります。

## 10.6 整数はビットの回路

整数は、`bitvec.rs` の `BitVec` で表します。幅 `bits`（1 から 32）の 2 の補数のビット列で、ビット 0 が最下位です。
各ビットは回路のゲートなので、整数の式は回路のまま SAT に渡ります。

| 演算 | 作り方 |
|---|---|
| 加算・減算 | リップルキャリー加算器（下位から桁上げを順に伝える）。全加算器は `sum = a⊕b⊕c`、`carry = ite(a⊕b, c, a)` |
| 乗算 | 2w ビットに符号拡張した被乗数のシフト加算。乗数の符号ビットの部分積は引く |
| 除算・剰余 | 絶対値に対する復元除算（w 段）。0 方向への切り捨て。剰余の符号は被除数と同じ |
| 個数（`#`・`count`） | 全加算器・半加算器で 3 本を 2 本に圧縮する加算木 |
| 比較 | 最上位ビットを反転した符号なしの比較 |

ハードウェアの加算器・除算器と同じ作りです。

算術演算は `(結果, 桁あふれのゲート)` を返します。桁あふれのゲートは、「正確な結果が w ビットに収まらないとき、かつそのときだけ」真です。
`option overflow = reject`（既定）なら、桁あふれした割り当ては、インスタンスとして数えません。`wrap` なら、丸めた値をそのまま使います。

翻訳器の整数の値は `IntVal { bv, ov }` で、`ov` は「未定義」のゲートです。桁あふれ（`reject` のとき）と、0 での除算・剰余で真になります。
未定義を含む比較式（整数の比較など）は、未定義のときに、真とも偽ともしたくない式です。
`not (a + b > c)` が、桁あふれのせいで真になっては困るからです。
そこで論理式を（肯定のゲート `P`, 否定のゲート `N`）の組に翻訳し、未定義のときは `P` も `N` も偽にします。

- `P` は「定義されていて真」、`N` は「定義されていて偽」です。原子では `P = ¬未定義 ∧ c`、`N = ¬未定義 ∧ ¬c` になります
- `not` は組を入れ替えます。`and`・`or`・量化子・時相演算子は、双対でつなぎます
- 整数の原子を含まない式は `N = ¬P` なので、組を作りません

整数の集合を整数として読む式（`plus[c.use, 1]` の `c.use` など）は、要素の値の和です。一般には、原子の数（`2^bits` 個）の項の加算木で作ります。
ただし `x.f`（`x` は高々 1 つの原子、`f` は `one`・`lone` の 2 項のフィールド）は、多重度の制約が全部の状態で必ず課されるので、高々 1 つの原子の集合です。
このときは加算木を作らず、ビットごとに「その位が 1 の値の原子のゲート」の OR にします（桁あふれもしません）。
答えは変わりません。8 bits・4 遷移の時相の `check` で、節の数が 65 万から 21 万に、時間が 2 分超から 1 秒未満になりました（bugs.md の B41）。
この形を使ったフィールドの制約は、矛盾の原因を絞るときに外さず、必ず `must` に残します（外すと意味がずれるため）。未知を含むログの検査は、制約を 1 つずつ足し引きするので、この形を使いません。

`check` が目標を否定して解くときは、`N` を要求します。これが「桁あふれした反例を出さない」理由です。
詳しくは[文法 4.3](../spec/grammar.md#43-整数)にあります。

整数には、もう 1 つの姿があります。整数の集合 `Int` を関係として使う式（`all x: Int | ...` や `Int` の列）です。
このときは、10.3 節の整数の原子（`2^bits` 個）が宇宙に入り、整数も原子として行列に載ります。
両者のつなぎ目は `translate.rs` にあります。`bits` が大きいと原子が `2^bits` 個に増えるので、`bits` は小さく保つのが基本です。

## 10.7 時相はラッソの展開

時相の仕様（`var`・`action`・`always` など）は、`steps` 個の状態を並べたトレースとして翻訳します。`Translator::lasso` です。
考え方は[ラッソ](glossary/04-temporal.md#lasso)の用語集にあります。

```mermaid
flowchart LR
  s0["状態 0"] --> s1["状態 1"] --> s2["状態 2"] --> s3["状態 3"]
  s3 -. "loops[l] が真なら<br/>状態 l に戻る" .-> s1
```

- 状態ごとに、sig の行列 `sig_mats[t]` とフィールドの行列 `field_mats[t]` を持ちます。`var` でないものは、全状態で同じ行列を共有します
- 戻り先は、入力 `loops[0..N]` で選びます。ちょうど 1 つが真になる制約（`exactly`）を `Group::Hard` に足します
- `in_loop[j]` は「状態 j が輪の中にある」です。`loops[0] ∨ … ∨ loops[j]` で作ります
- 最後の状態の「次」は、戻り先の選択でつないだ行列です（`next_last`）
- 遷移（`transition_gate`）は、どれかの `action` を実行するか、何もしない状態遷移（[stuttering](glossary/04-temporal.md#stutter)）か、のどちらかです。`action` では、引数を「ある値が存在する」として扱い、触れない値が変わらないという[フレーム](glossary/04-temporal.md#frame)の制約も足します

`always`・`eventually`・`until` などは、輪の上の状態を `in_loop` を使って展開します。N 個の状態で、長さ N 以下のすべてのラッソを表せます。
`check`・`run` は、まず `steps` で解きます。見つかったら、1 から短い順に試して、いちばん短いトレースを返します（`shorten`）。

過去の演算子（`once`・`before`・`since` など）は、近似せずに扱います。無限の列の上では、輪を回った位置で過去が長くなるので、値が変わりうるからです。
入れ子の深さが d の式は、ラッソを `(d + 1) × N` 個の位置に展開した列の上で翻訳します（`build_space`）。
位置 p が N 以上のときの状態は、状態の選択 `sel[p][j]`（位置 p の状態が j）で、実際の状態の値を混ぜて作ります。SAT の変数は増えません。
例として、N = 3、d = 1、戻り先が状態 1 のラッソを考えます。位置は 0〜5 の 6 個で、位置 0〜2 は状態 0, 1, 2 そのものです。
位置 3, 4, 5 は、最後の状態 2 から輪を回った分で、状態 1, 2, 1 に対応します。位置 5 の過去には、輪を 1 周した分の履歴が入ります。
実装の詳細は[文法 14.3](../spec/grammar.md#143-ラッソでの過去近似しない)にあります。
展開する位置の数は `MAX_UNROLLED`（1024）が上限です。

公平性は、操作ごと（引数の組ごと）に「実行できる（enabled）」と「実行した（exec）」を各時刻のゲートで持ちます（`FairItem`）。
輪の上で、弱い公平性は「ずっと enabled なら、輪のどこかで実行する」、強い公平性は「何度も enabled なら、何度も実行する」という式になります。
公平性の対象（引数の組）は `MAX_FAIR_INSTANCES`（4096）までです。

`steps` の上限は 256（`MAX_STEPS`）です。式の翻訳の回数にも上限（`WORK_LIMIT`、1000 万）があって、時相演算子の入れ子が深いときに効きます。

詳しくは、[文法 10 章](../spec/grammar.md#10-時相の扱いround-7-の実装)にあります。
過去の演算子は[14.3](../spec/grammar.md#143-ラッソでの過去近似しない)、公平性は[18 章](../spec/grammar.md#18-公平性round-17)です。

## 10.8 回路とハッシュコンシング

翻訳が作るゲートは、すべて `Circuit`（`circuit.rs`）に入ります。AND と否定だけの DAG で、[回路](glossary/05-internals.md#circuit)の用語集の図のとおりです。

```text
Gate = ノード番号 << 1 | 否定ビット        // 否定はビット反転だけ。ゲートを作らない
Node = Const（ノード 0 だけ。FALSE） | Input(InputId) | And(Box<[Gate]>)
```

「または」は、ド・モルガンの法則で AND と否定に直します。`TRUE` は `!FALSE` です。
子のノード番号は、必ず親より小さくなります。だから、番号の順に 1 回なめれば、全部の値が計算できます（`eval_all`）。

`Circuit::and` は、ゲートを作る前に形を整えて、台帳（`table`）を引きます。整えたあとが同じなら、同じノードです（[ハッシュコンシング](glossary/05-internals.md#hash-consing)）。

1. TRUE を捨てます。FALSE が 1 つでもあれば、全体が FALSE です
2. 否定なしの AND の子を平坦化します（子が 64 個以下のものだけ）
3. 重複を捨てます。`x` と `!x` があれば FALSE です
4. 子をソートします。0 個なら TRUE、1 個ならその子です
5. 台帳に同じ形があればそのノードを返し、なければ新しく作ります

平坦化は 64 個までにします。`g = or(g, x)` を何万回も繰り返す鎖が、二乗に膨らむのを防ぐためです。
その代わり、大きい AND の入れ子では、共有や `x` と `!x` が並ぶ形の検出を取りこぼすことがあります。
意味は変わりません（答えは間違えません）。

台帳のキーは自分で作ったゲート番号で、外から入力された値ではありません。だから、悪意のある衝突を防ぐ既定のハッシュ（SipHash）は要りません。
代わりに、軽いハッシュ（FxHash 相当の `FastHasher`）を使います。
走査しない表だけに使うので、結果の並びには影響しません。

回路のノードが 400 万（`NODE_LIMIT`）を超えそうになると、翻訳は `resource_limit` で止まります。

`Circuit::fingerprint` は、ノードの並びのハッシュです。翻訳の工夫が回路を変えないことの確かめ（`tests/translate_memo.rs`）に使います。
回路は実行ごとに同じになります。以前は `override` の表が `HashMap` で、走査順が実行ごとに変わっていたので、`BTreeMap` に直しました。

## 10.9 CNF への変換（Tseitin）

`CnfEncoder`（`cnf.rs`）が、回路を節にして、`SatBackend` に流し込みます。仕組みは[Tseitin 変換](glossary/05-internals.md#tseitin)の用語集のとおりです。

- 入力ノードは、変数 1 つになります。定数ノードは、固定した 1 変数の否定です
- AND ノード `v = AND(c₁ … cₙ)` は、変数 `v` と両方向の節になります。`v → cᵢ` が n 本、`(c₁ ∧ … ∧ cₙ) → v` が 1 本です
- 根から届くノードだけを、必要になったときに 1 回ずつ変換します
- 再帰しません。明示のスタックを使うので、深い回路でもスタックが溢れません

要求を課す入り口は `assert_true` と `assert_guarded` です。

| 要求するゲート | 作る節 |
|---|---|
| TRUE | なし |
| FALSE | 空の節 |
| 否定なしの AND | 子を 1 つずつ個別に要求する（変数を作らない） |
| 否定つきの AND（つまり「または」） | 「子の否定のどれか」という 1 本の節 |

`assert_guarded` は、すべての節に `¬sel` を足します。`sel` はこの要求だけのための変数（セレクタ）です。
`sel` を真と仮定して解くとその要求が効き、仮定しなければ節は常に満たされて効きません。
どの仮定が矛盾にかかわったかは `unsat_core` で返るので（10.12 節の表）、セレクタが矛盾の原因を求める単位になります（10.10 節）。

AND ノードの片方向（`v → cᵢ`）の節だけを出す方法（Plaisted-Greenbaum の極性つき CNF）は、採りません。節は約 22% 減りますが、探索は速くなりませんでした。
見つかるインスタンスが変わって、`lean/Examples/*.lean` や `testgen` の出力まで変わる点も理由です（10.17 節）。

## 10.10 制約のまとまりと、矛盾の原因

制約は、利用者の宣言に結びつけて集めます。`Cons` が、札（`Group`）つきのゲートを持ちます。

| `Group` | 結びつく宣言 |
|---|---|
| `Sig(SigId)` | sig の構造（原子の数の上限と下限・`one sig`・abstract など） |
| `Field(FieldId)` | フィールドの多重度 |
| `Invariant(i)` | `i` 番目の `invariant`（全状態） |
| `Init(i)` | `i` 番目の `init`（状態 0） |
| `Transition` | 遷移（`action` と stuttering） |
| `Fairness` | 公平性の仮定 |
| `Assumed` | `check inductive` の step で仮定する性質 |
| `Goal` | 目標（`check` は表明の否定、`run` は本体） |
| `Hard` | 利用者の宣言に結びつかないもの。常に成り立たせる（ラッソの戻り先は 1 つ、など） |

`group_up` が、札ごとに 1 つのゲートにまとめます。全体の根は、これらの AND です。
求解の流れ（`solve_plain`）は、次のとおりです。

```mermaid
flowchart TB
  start["check か run"] --> kind{"check で<br/>矛盾の原因を求める?"}
  kind -- "はい" --> sel["セレクタつきで先に解く"]
  kind -- "いいえ" --> plain["セレクタなしで解く"]
  sel --> r1{"結果"}
  r1 -- "UNSAT" --> core["analyze_core"]
  r1 -- "SAT" --> plain
  plain --> r2{"結果"}
  r2 -- "SAT" --> back["読み戻して検算"]
  r2 -- "UNSAT" --> core
  core --> out["反例なし と 矛盾の原因"]
```

`check` は反例なしになることが多く、そのときは矛盾の原因のために、セレクタつきで解き直すことになります。
そこで先にセレクタつきで解き、UNSAT ならその解き直しを流用します。SAT なら、これまでと同じインスタンスを得るために、セレクタなしの CNF で解き直します。
SAT の答えは、セレクタの有無に左右されません。これで、反例なしの求解の時間が約 2 割強縮みました。

`analyze_core` は、UNSAT の直後に、[矛盾の原因](glossary/03-checking.md#core)を次の順で求めます。

1. 目標を外した「前提だけ」で解きます。まだ UNSAT なら、前提だけで矛盾しています（[空振り](glossary/03-checking.md#vacuous)）
2. 原因が 64 個（`MINIMIZE_LIMIT`）以下なら、1 つずつ外して解き直して、最小にします
3. 残った各要素 e について、「e だけを外して他を全部仮定」して解きます。SAT なら e は必ず原因に入ります（`must`）。そうでなければ `may` です

結果 JSON の `core.must`・`core.may`・`core.minimal` が、この結果です。`minimal` が偽なら、最小化を省いたものです。
`Prepared::audit_core` は、結果を検算します（要素だけで本当に UNSAT か・最小か・`must` と `may` の区別が正しいか）。`tests/core_audit.rs` が全題材で回します。

順序の固定（`symmetry::fix_orders`）は、`util/ordering` の `first`・`next` を原子の番号どおりに決めてしまう最適化です。
この翻訳では、順序に関する `invariant` が最初から成り立つので、矛盾の原因に `invariant` が入りません。
すると「`invariant` が必要か」が分かりません。そのため UNSAT のあとで矛盾の原因や証明書が要るときは、固定なしの翻訳で解き直します（`solve_order_fixed`）。
証明書の CNF も、固定なしの翻訳のものです。

## 10.11 対称性の除去

同じ置き場の原子を入れ替えても、仕様の式は変わりません（式は個々の原子を名指しできないからです）。入れ替えただけで違うインスタンスは、無駄に探索が広がります。
`symmetry.rs` は、同型なインスタンスを 1 つに絞る制約を、回路の段で足します。[対称性の除去](glossary/03-checking.md#symmetry)の用語集に考え方があります。

作り方は lex-leader（辞書順で最大の 1 つだけを残す方式）です。

1. **クラス**: 原子ごとに「どの sig に入りうるか」の型を求めます。同じ置き場で型が同じ原子を、1 つのクラスにします。専用の原子・整数・文字列の原子は入れません
2. **述語**: クラスの中で隣り合う原子 `(a, b)` ごとに、制約を足します。「`a` と `b` を入れ替えたビット列より、元のビット列が辞書順で大きくない」という制約です
3. **ビット列**: 関係の行列のセル（ゲート）を並べたものです。静的な関係が先で、時相の関係が状態 0, 1, … の順に続きます

隣り合う互換は、クラスの対称群を生成します。だから、どのインスタンスにも、すべての述語を同時に満たす同型なインスタンスがあります。
つまり**充足可能かどうかは変わりません**。比べる位置は 1 つの述語あたり `MAX_COMPARE`（20）までです。これは弱くなるだけで、健全さは保たれます。

足した述語は、回路を大きくします。実際に、同じ仕様を `option symmetry = off` で比べると次のようになりました。

```uso
sig Perm {}
sig Role { grants: set Perm, parent: lone Role }
invariant NoRoleCycle { no r: Role | r in r >> ^parent }
assert NoSelfParent { all r: Role | r.parent != r }
check NoSelfParent for 6
```

| `option symmetry` | 変数 | 節 | 結果 |
|---|---|---|---|
| 既定（有効） | 1404 | 6379 | 反例なし |
| `off` | 850 | 4299 | 反例なし |

結果 JSON の `stats.symmetry_breaking` が、有効かどうかを表します。
述語を強くしたり（比べる長さを 100 に伸ばす、すべての互換を使うなど）、弱くしたりしても、全題材の合計では求解は速くなりませんでした。
重い題材の多くは、対称性ではなく論理（時相・閉包・整数の数え上げ）で UNSAT になるからです。現状のまま使っています。

`example`（原子を名指しする）と、`inst`、`util/ordering` の固定を入れた原子は、対称性の除去の対象にしません。固定と二重に絞ると、インスタンスを落とすからです。

## 10.12 SatBackend: ソルバーの窓口

`uso800-sat` の `SatBackend` trait が、ソルバーの共通の窓口です。ソルバーはこの裏で入れ替えられます。

| メソッド | 仕事 |
|---|---|
| `new_var` | 新しい変数を作り、正のリテラルを返す |
| `add_clause` | 節を足す。空の節は常に充足不能 |
| `solve(assumptions)` | 仮定つきで解く。結果は `Sat`・`Unsat`・`Unknown` |
| `value` | 直前が `Sat` のとき、リテラルの値 |
| `unsat_core` | 直前が `Unsat` のとき、矛盾にかかわった仮定の部分集合（最小は保証しない） |
| `num_vars`・`num_clauses` | 結果 JSON の `stats` 用 |

リテラル `Lit` は DIMACS の符号つき整数で、変数は 1 から始まります。`capabilities()` は、増分求解（節を足しながら続けて解くこと）・仮定・矛盾の原因・中断に対応しているかを返します。

| | BatSat（`BatSatBackend`） | CaDiCaL（`CadicalBackend`） |
|---|---|---|
| 実装 | 純 Rust | C++（`cadical-sys` 0.8） |
| 入り方 | 標準（feature `batsat`、既定） | feature `cadical`。ビルドに C++ のコンパイラが要る |
| WASM | 使える | 使えない |
| 矛盾の原因 | `unsat_core_contains_lit` から | `failed` から |
| [LRAT](glossary/06-proof.md#lrat) の証明（UNSAT の証明の形式。8 章） | 出せない | `lrat_solve` で出せる（`--certify`） |

どちらのソルバーでも、渡す CNF は同じです。答え（状態・最短のトレースの長さ・インスタンスの数）が一致することは、`tests/solver_diff.rs` が全題材で確かめます。
CNF の `Unsat` の証明（LRAT）と、回路から CNF への変換の検算は、[8 章](08-lean-certificate.md)の話です。`--certify` のときだけ、`ClauseRecorder` に同じ回路を流し込み直して、ソルバーに渡した CNF と変数の数・節の数が一致することを確かめます。

### 停止のフック

求解に時間の上限（`--timeout`）をつけられます。上限は**スレッドごと**（thread-local）です。
プロセス全体の値にすると、テストの並列実行や、MCP が同時に動かす複数のリクエストの上限が混ざるからです。

- `set_time_limit(Some(秒))` が上限を決めて、番兵（`TimeLimitGuard`）を返します。番兵を落とすと、前の上限に戻ります
- バックエンドの `solve` は、上限があるときだけ停止のフックを差し込みます（BatSat は `set_stop`、CaDiCaL は `connect_terminator`）
- フックの `Stopper::should_stop` は、64 回に 1 回だけ `Instant::now()` を呼んで、期限を調べます
- 期限が切れると、`solve` は `Unknown` を返します。このとき `time_limit_hit()` が真になるので、探索が「尽きた」のか「時間切れ」なのかを区別できます

上限がないときは、なにも仕掛けません。`Instant::now()` も呼びません。WASM では `now()` が panic するからです。
時間切れは、結果 JSON で `status: "timeout"`・診断 `E0902`、CLI の終了コード 3 になります。

反例・例を見つけたあとの評価器にも、同じ期限をつけられます（Round 44、`Evaluator::with_deadline`）。量化子・内包の数え上げの途中で時々 `Instant::now()` を呼び、期限が切れると `EvalError::Internal`（`is_timeout()` が真）で止まります。上限がなければ、何も仕掛けません。止まった部分（自己検査・証人・`subterms`）は結果から省き、`uso800_sat::note_post_timeout()` で覚えておいて、結果の組み立てが警告 `E0902` を付けます。判定は変えません。

評価器は、**量化の変数を使わない式**（自由変数のない内包表記・`sum`・量化・関数の呼び出しなど）の値を、状態ごとに 1 回だけ求めて使い回します（`closed_vals`）。入れ子の量化の中の `sum x: newest | x.n` を、組ごとに求め直さないためです（bugs.md の O3）。展開したラッソの上（過去の演算子）では使い回しません。

また、`a.k` のように右がフィールドそのものの結合は、フィールドの組の集合を複製せず、先頭の原子で組の並びを二分探索して求めます。原子が多い入れ子の量化で、束縛ごとにフィールド全体を調べ直さないためです。実装は `join_rows` で、bugs.md の B43 にあたります。

## 10.13 読み戻しと検算

`solve` が SAT を返すと、`finish_sat` が回路の全ノードの値を計算します。入力の値は、ソルバーから読みます（`eval_all`）。
そこから、sig の所属とフィールドの組を読み戻して、`Instance`（時相なら `Trace`）を作ります（`decode_instance`・`decode_trace`）。

そのうえで、**評価器**（`eval.rs`）が、別の手で検算します。評価器は、翻訳器とは別に、意味を素直に（組の集合として）書いたものです。
[評価器](glossary/05-internals.md#evaluator)の用語集にある 3 つの用途のうち、検算では次を確かめます。

1. 回路の根のゲートが、本当に真になっている（CNF の取り違えを検出）
2. sig の数・継承・フィールドの型と多重度が成り立つ
3. `invariant`・`init`・各遷移が成り立つ
4. 目標が成り立つ（`check` なら、表明が「定義されていて偽」）

どれかが成り立たなければ、`OutcomeKind::Internal` を返します。結果は `internal_error`（診断は `E0900`、終了コードは 70）で、反例は出しません。
翻訳器か CNF 変換のバグがあるときだけ起きます。テストでは、決して起きないことを確かめます。

検算で守られるのは、反例と例が**本物**であることです。「反例なし」（UNSAT）は評価器では確かめられません。それを確かめる道は、証明書です。

評価器は、反例の「証拠」（witness）も作ります。`check` なら、表明を破る一番外側の `all` の変数の値です。`run` なら、本体を満たす一番外側の `some` の変数の値です。
`Prepared::witness_with` が、評価器の `find_binding` で求めます。SAT の段で量化子を取り除く（スコーレム化）のではありません。答えが見つかったあとで、値に名前を付ける方式です。
`run pred` の引数は、翻訳のときに自由な入力（`fresh_param`）にしてあるので、`decode_params` が読み戻します。用語集の[スコーレム化](glossary/05-internals.md#skolem)も見てください。

`result.rs` の `build_result` が、`Outcome` から結果 JSON を作ります。CLI の表示・DOT・ブラウザの図・MCP は、すべてこの JSON から作ります。結果 JSON が正本です。
詳しくは[5 章](05-results.md)と[counterexample-json.md](../spec/counterexample-json.md)にあります。

評価器は、ほかの用途にも使われます。
`uso800 eval` は `query.rs` が、`trace` は `conformance.rs` が使います。
`enabled` は `enabled.rs` が、`simulate` は `run/simulate.rs` が使います。
これらは SAT を使わない（または、未知の値を埋めるときだけ使う）ので、評価器が仕様の意味の基準になります。

## 10.14 大きさの上限と見積もり

大きすぎる仕様は、メモリを食い切る前に止めます。上限を超えると、`resource_limit`（診断 `E0901`、終了コード 3）になります。
翻訳が重くなりそうなものは、作る前に見積もります。主な上限は次のとおりです。

| 上限 | 値 | 調べる場所 | 見積もる対象 |
|---|---|---|---|
| 原子の総数 `MAX_ATOMS` | 4096 | `bounds.rs` | 置き場の和に、整数・文字列の原子を足した数 |
| 関係のセル数 `MAX_CELLS` | 2^20 | `run.rs` の `prepare_goal_obj` | n^(最大の項数)。翻訳の前に調べる |
| 回路のノード数 `NODE_LIMIT` | 400 万 | `translate.rs` | 結合・直積・閉包は `join_cost`・`product_cost` で作る前に見積もる |
| 式の翻訳の回数 `WORK_LIMIT` | 1000 万 | `translate.rs` の `tick` | 時相演算子の入れ子と `steps` |
| 状態の数 `MAX_STEPS` | 256 | `run.rs` | `steps` |
| 展開する位置の数 `MAX_UNROLLED` | 1024 | `translate.rs` | 過去の演算子の展開 |
| 公平性の対象 `MAX_FAIR_INSTANCES` | 4096 | `translate.rs` | 引数の組の数 |
| ビット幅 `MAX_WIDTH` | 32 | `bitvec.rs` | `bits` |
| ソースの大きさ | 16 MiB | `source_file.rs` | 読み込みのとき |

実際に上限に当たると、次のようになります。まず、推移閉包でノードが足りなくなる例です。

```uso
sig N { next: set N }
assert Trans { all a: N | a >> ^next in a >> *next }
check Trans for 300 N
```

```text
$ uso800 check big.uso --plain
# check Trans
上限超過:
  [E0901] 回路が大きすぎます（推移閉包で、ノード数が上限 4000000 を超えそうです）。スコープを小さくしてください
```

次は、関係のセルの数の例です。原子 40 個の 4 項の関係は 40⁴ = 2 560 000 セルで、2^20 = 1 048 576 を超えます。

```uso
sig A { r: A -> A -> A }
assert T { all a: A | some a.r }
check T for 40 A
```

```text
$ uso800 check ar.uso --plain
# check T
上限超過:
  [E0901] 関係の大きさ（原子 40 個の 4 項）が上限 1048576 セルを超えます（40^4 = 2560000 > 2^20。項数が最大の関係: `r`）。原子の数を減らすか（インスタンスを分けて評価・検査する）、項数の大きい関係を減らしてください
```

`steps` の上限も同じ形で出ます（`check P for 3 A, 300 steps` なら「steps が上限（256）を超えます」）。

どの上限も、「作り始める前」か「作る途中で、次の 1 手が超えそうなとき」に調べます。作り終わってからでは、メモリが先に尽きるからです。
有界の検査の結果には、どこまで調べたかを必ず出します。上限で止まったときは、反例なしとは言いません。

大きさの伸び方を、`examples/order.uso` の `ShippedIsFinal`（3 Order・2 Item）で、`steps` だけを変えて測りました。変数も節も、ほぼ `steps` に比例して増えます。

| steps | 変数 | 節 |
|---|---|---|
| 5 | 1055 | 6897 |
| 10 | 1892 | 13495 |
| 20 | 3542 | 27825 |
| 40 | 6842 | 61276 |

比例して増えるのは、状態ごとに行列と遷移を 1 組ずつ作るからです。これに対して、推移閉包や 3 項以上の関係は、スコープに対して 3 乗や高次で増えます。
なお、`perm.uso` の `check StaffCannotReadSecret` は、変数 1309・節 5780 です。
[変換の流れ](glossary/05-internals.md#pipeline)の用語集と同じ数です。

`bounds.complete` などの項目で、どこまで調べたかを結果に添えます。反例なしの意味は、[4 章](04-semantics.md)にあります。

## 10.15 crate の構成と依存

`crates/` の下には 8 つの crate があります。矢印は「使う」の向きです。

```mermaid
flowchart TB
  syntax["uso800-syntax"]
  sat["uso800-sat"]
  core["uso800-core"]
  lean["uso800-lean"]
  mcp["uso800-mcp"]
  cli["uso800-cli"]
  wasm["uso800-wasm"]
  fuzz["uso800-fuzz"]
  syntax --> core
  sat --> core
  core --> lean
  syntax --> lean
  core --> mcp
  lean --> mcp
  syntax --> mcp
  core --> cli
  lean --> cli
  syntax --> cli
  mcp -. "feature mcp（既定）" .-> cli
  core --> wasm
  sat --> wasm
  syntax --> wasm
  core --> fuzz
  syntax --> fuzz
  fuzz -. "dev-dependencies" .-> cli
  fuzz -. "dev-dependencies" .-> mcp
  fuzz -. "dev-dependencies" .-> wasm
```

| crate | 役目 | 主な外部の依存 |
|---|---|---|
| `uso800-syntax` | 字句・構文解析・AST・診断。純粋 | `serde` |
| `uso800-sat` | `SatBackend`・BatSat・CaDiCaL・時間の上限 | `batsat`（既定）、`cadical-sys`（feature） |
| `uso800-core` | 型検査・翻訳・回路・CNF・評価器・結果 JSON。`trace`・`testgen`・`simulate`・`against` もここ | `serde`・`serde_json`・`sha2` |
| `uso800-lean` | Lean 4 への書き出し | `sha2` |
| `uso800-mcp` | MCP サーバー（stdio） | `rmcp`・`tokio`・`schemars` |
| `uso800-cli` | `uso800` コマンド。証明書（`certify.rs`）もここ | |
| `uso800-wasm` | ブラウザ向け | |
| `uso800-fuzz` | 決定的なファザー。ほかの crate のテストが使う | `batsat` |

core は時間を測らないので、CLI が時間を測り、ブラウザ版が測らなくても、同じ core が動きます。
ファイルを読むのは、`source_file.rs` と、モジュールの `FsSource` だけです。ブラウザ版は、`FsSource` の代わりに `NoFiles` を使います。

feature は次の 2 つです。

| feature | 効果 |
|---|---|
| `uso800-cli` の `mcp`（既定） | `uso800 mcp` を入れる。`--no-default-features` で外せる |
| `cadical` | `uso800-cli`・`uso800-core`・`uso800-sat` に通っていて、`--solver cadical` と `--certify` が使える |

CI は両方のビルドを回しますが、CI の利用枠が少ないので、マージの前の関門は手元の `sh scripts/check-all.sh` です（`QUICK=1` で重いものを省く）。

crate のほかに、リポジトリには次のものがあります。

- `lean/` は Lake のパッケージです。`Uso800.Rel`・`Int`・`Lasso`・`Past`・`RelLemmas`・`Command` が入っています。`examples/*.uso` から生成した `Examples/*.lean` も入っています
- `lean/certcheck/` は、LRAT の検査器と、回路から CNF を作り直す検査器です（別の Lake パッケージ）
- `plugin/` は、Claude Code のプラグインです
- `web/` は、ブラウザ版の画面です（`index.html`・`uso800.mjs`・`uso800.wasm`）
- `examples/order-impl/` は、実装の例です（Rust で、workspace に入っています）

## 10.16 WASM のビルドの違い

ブラウザ版は、`uso800-wasm` を `wasm32-unknown-unknown` 向けにビルドしたものです（`scripts/build-web.sh`）。

```sh
cargo build -p uso800-wasm --target wasm32-unknown-unknown --release
```

同じ core と構文解析をそのまま使います。ネイティブとの違いは、次のとおりです。

| 話題 | ネイティブ（CLI） | WASM |
|---|---|---|
| ソルバー | BatSat、または CaDiCaL | BatSat だけ。C++ は載らない |
| 時間の上限 | `--timeout`（停止のフック） | なし。`Instant::now()` が panic するので呼ばない |
| 止める方法 | 期限で止まる | Web Worker を捨てて作り直す |
| モジュール | ファイルから読む | `NoFiles`（標準ライブラリだけ） |
| 時間の計測 | CLI が測る | 測らない（`translate_ms` などは 0） |
| 載っているもの | 全コマンド | 構文・型のチェック、コマンド一覧、`check`・`run`、探索（`explore`） |

WASM の入り口は、wasm-bindgen を使わない素の C ABI の関数です。
仕様を渡す `uso800_alloc` と、実行する `uso800_parse`・`uso800_check`・`uso800_commands`・`uso800_explore` があります。
結果を読む `uso800_result_ptr`・`uso800_result_len` と、解放する `uso800_result_free`・`uso800_free` もあります。
JS からは、`web/uso800.mjs` がこれを包みます。インポートは空なので、グルーなしで `WebAssembly.instantiate(buf, {})` で動きます。
この crate は、`#[unsafe(no_mangle)]` を使うために `forbid(unsafe_code)` を付けていません。unsafe のブロックは書いていません。

返す JSON は、CLI の `--json` と同じ形です（`scripts/wasm-api-test.mjs` が確かめます）。
wasm の呼び出しは、途中で止められません。だから検査は Web Worker の中で行い、止めるときは Worker ごと捨てます（[Web Worker](glossary/08-tools.md#web-worker)）。

現在の `web/uso800.wasm` は約 2.27 MB（2,268,323 バイト）です。ビルドの設定（`opt-level`・LTO など）は、まだ `Cargo.toml` に書いていません。

詳しくは[9 章](09-web-plugin.md)と[web.md](../spec/web.md)にあります。

## 10.17 翻訳と求解の速さの工夫

Round 14 で、翻訳（型つきの `Model` から回路まで）を、答えを変えずに速くしました。全題材（490 コマンド）の合計で 3.6 秒が 0.44 秒です。
回路は 1 ノードも変わっていません。CNF も、ソルバーに渡る問題も、反例も同じです。記録は[翻訳の速さの調査](../research/11-translation-speed.md)にあります。

遅かった所は、次の 3 つでした。

1. 回路の生成の定数倍（`Vec`・`Box` の確保、SipHash）
2. 疎な行列の演算が、右の行列の大きさに比例していた
3. 量化子の展開で、同じ束縛の同じ式を何度も翻訳していた

採った工夫は次のとおりです。

| 工夫 | 場所 | 効き |
|---|---|---|
| 台帳に軽いハッシュを使う。引くときに `Box` を作らず、作業用の `Vec` を使い回す | `circuit.rs` | 命令数が 42.3 億から 21.4 億（次の項と合わせて） |
| `join` は、右の行列をキーの区間で引く。結果は（キー, ゲート）の列にして、まとめて OR する | `matrix.rs` | 同上 |
| 行列のセルを `Arc<BTreeMap>` で共有する（書き換えるときだけコピー） | `matrix.rs` | 21.4 億から 20.4 億 |
| 式の翻訳の使い回し（鍵は式のアドレス・時刻・自由変数の値） | `translate.rs` | 20.4 億から **2.8 億**。n クイーンの翻訳が 0.19 秒から 0.011 秒 |
| CNF 変換で、変換済みのゲートを一時のスタックなしで返す。ノード番号で引く表にする | `cnf.rs` | `perm` の大きいスコープで約 3 割減 |
| `override` の表を `BTreeMap` に（回路が実行ごとに同じになる） | `matrix.rs` | 決定的になる |

スコープを大きくした `perm`（権限の仕様）の翻訳は、前は 10 から 20 に広げると 33 倍になりました。いまは、ほぼノード数に比例します（1 ノードあたり 0.3〜0.5 マイクロ秒）。

**求解の時間は、翻訳の工夫では縮みません。** Round 14 の調査で、「family の 4 番目のコマンドが遅い」原因は翻訳ではなく、SAT の探索だと分かりました。
Round 15 で縮められたのは、10.10 節の「`check` は先にセレクタつきで解く」だけです。反例なしの求解が 2 割強縮みました。

試して採らなかったものも、記録に残しています。

- 極性つきの CNF: 節が約 22% 減るが、探索は速くならず、見つかるインスタンスが変わる
- BatSat の設定 15 通り: 既定が最善に近く、効きそうなものも運の揺れに埋もれる
- 対称性の除去の強化: 節が増えるだけで、重い題材には効かない
- 矛盾の原因の最小化を、削除から挿入にする: 題材で揺れる割に、得られる原因が変わりうる
- 並列化: WASM でも同じコードを使うので入れない

効きを測る道具は `scripts/bench-translate.mjs` です。時間は他の負荷で揺れるので、BatSat の伝播の数（`solver_stats`）も見ます。
答えが変わらないことは、`scripts/translate-diff.mjs`（前の uso800 と後の uso800 の結果 JSON が一致するか）で確かめます。

## 10.18 テストの置き場の地図

テストは、「何を保証したいか」ごとに置き場が決まっています。表の `tests/` は、`crates/uso800-core/tests/` の下です。
どれも `cargo test --workspace` で回ります。Lean と CaDiCaL に関わるものは、feature や環境変数が要ります。

| 保証したいこと | 置き場 | 内容 |
|---|---|---|
| 翻訳器と評価器の一致 | `differential.rs`・`temporal_brute*.rs`・`int_brute.rs`・`seq_brute.rs` | 自由な入力の全割り当てで、回路の根と評価器の判定が一致する。SAT の結果とも一致する |
| 部品の正しさ | `circuit.rs`・`cnf.rs`・`matrix.rs`・`bitvec.rs` | ハッシュコンシング・Tseitin・行列・ビットの算術を、乱数と総当たりで確かめる |
| 答えが変わらない最適化 | `translate_memo.rs`・`symmetry.rs`・`ordering_fix.rs` | 有効と無効で、回路や充足可能かどうかが同じ |
| 矛盾の原因 | `core_audit.rs` | 全題材で、原因が本当に矛盾し、最小で、`must` と `may` が正しい |
| 2 つのソルバー | `solver_diff.rs`（feature `cadical`） | BatSat と CaDiCaL で、状態・最短の長さ・インスタンスの数が一致する |
| 題材ごとの期待 | `specs/`・`temporal_specs/`・`int_specs/` などと、それを読む `specs.rs`・`temporal.rs`・`int_specs.rs` など | 各 `.uso` の先頭に `// expect: ok, violation, ...` と書く。自己検査も通る |
| 型検査の診断 | `typeck.rs`・`typeck_errors/`、`uso800-syntax/tests/` | 診断の番号・位置・修正案 |
| Alloy の機能の裏づけ | `alloy_trace/`・`alloy_classics/` | `docs/traceability.html` の機能 ID ごとの小さな仕様 |
| 実装との突き合わせ | `conformance.rs`・`partial_log.rs`・`concurrent_log.rs`・`itf.rs`・`simulate.rs` | `trace`・部分ログ・並行のログ・ITF・シミュレーション |
| 端から端 | `uso800-cli/tests/`・`uso800-mcp/tests/` | CLI の各コマンドと MCP のプロトコル |
| Lean との差分 | `uso800-lean/tests/`（`USO800_LEAN=1`、`--release`） | 書き出した Lean が、反例を `decide` で受け入れる |
| ソルバーの窓口 | `uso800-sat/tests/` | `conformance.rs`・`lrat.rs`・`time_limit.rs` |
| 自己検査 | `metamorphic.rs`、`uso800-fuzz/tests/` | 答えが変わらない書き換えと、ファジング（[11 章](11-selfcheck.md)） |

`scripts/` の道具も、場所が決まっています。

| 道具 | 用途 |
|---|---|
| `scripts/check-all.sh` | マージの前の関門。CI と同じ中身 |
| `scripts/bench-translate.mjs`・`translate-diff.mjs` | 翻訳・求解の時間と、前後の結果の一致 |
| `scripts/alloy-gen.mjs`・`alloy-diff.mjs` | ランダムな仕様の生成と、Alloy 6.2.0 本体との突き合わせ |
| `scripts/campaign.mjs` | Lean・証明書・CaDiCaL の総点検（約 80 分） |
| `scripts/fuzz-local.sh` | cargo-fuzz（構文解析・ログの読み込みを変えたとき） |
| `scripts/wasm-api-test.mjs`・`web-e2e.cjs` | ブラウザ版（wasm の答えが CLI と一致するか。Playwright） |

翻訳・評価器・書き出しなど、答えに効く所を変えたときは、`campaign.mjs` と `alloy-diff.mjs` も回します。決まりは[11 章](11-selfcheck.md)と `CLAUDE.md` にあります。
バグを見つけたら、直したあとに回帰テストと一緒に `docs/bugs.md` へ足します。

## 10.19 次に読むもの

- 変換の各段の用語を図で見直す: [用語集の「しくみ」](glossary/05-internals.md)
- 結果 JSON の形と、診断の番号の一覧: [5 章](05-results.md)
- 無界の検査・公平性・活性・最小の反例の意味: [4 章](04-semantics.md)
- 証明書（`--certify`）と Lean への書き出し: [8 章](08-lean-certificate.md)
- ブラウザ版とプラグイン: [9 章](09-web-plugin.md)
- 自己検査（メタモルフィック・ファジング・変異テスト）: [11 章](11-selfcheck.md)
- 設計の根拠（SAT への変換）: [Round 2 の調査](../research/02-sat-encoding.md)
- 設計の根拠（ソルバーと速さ）: [ソルバーの調査](../research/04-solvers.md)・[翻訳の速さの調査](../research/11-translation-speed.md)

[仕様書の目次へ戻る](README.md)
