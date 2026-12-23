# uso800 文法 草案（Round 4）

状態: 草案。決めたことと、まだ案のものを分けて書きます（Round 5 のレビューで7章の4点を確定）。

- **[決定]**：Round 1〜5 で決めたこと
- **[案]**：この草案での提案。レビューで変えてよいもの

## 1. 方針

- [決定] Alloy の考え方（関係論理、スコープを決めて反例を探す）を受け継ぎ、書き方は読みやすくする
- [決定] `x.f` はフィールド参照だけ。関係の結合は `r >> s`
- [決定] 状態遷移は `action` 構文で書く。操作で触れなかった値は自動で「変わらない」
- [決定] 拡張子は `.uso`
- [決定] 最初の版に `enum`、評価器、文字列、トップレベルのマクロを入れる。言語レベルは入れない
- [案] 記号はすべて ASCII にする（AI が Unicode 記号に置き換えて壊す失敗を避けるため。Round 2 の 06 を参照）。実装済み: ASCII 以外の文字は、コメントと文字列の中でだけ使える。ほかの所に書くと `E0101`（`∀`・`→` などは ASCII の書き方に置き換える修正案つき）。名前も ASCII だけ
- [案] 再帰は禁止する。実装済み（述語・関数・マクロが自分自身を、間接にも呼ぶと `E0308`）

## 2. 字句

| 項目 | 書き方 |
|---|---|
| コメント | `// 行末まで`、`/* 複数行 */`（入れ子にはできない。閉じ忘れは `E0103`） |
| 名前 | `[A-Za-z_][A-Za-z0-9_]*`。ASCII だけ。`util/ordering`・`o/first` のように `/` で名前をつないだものは、字句解析が 1 つの名前にまとめる（15 章）。sig と enum の名前は大文字始まりを推奨（警告 `E0204` のみ。enum の値・フィールド・述語などは警告しない） |
| 整数 | `0`、`42`。`-3` は字句ではなく、式の先頭に置いた `-` と数字の並び（8 章）。`i64` に収まらない数は `E0104` |
| 文字列 | `"text"`（文字列アトムになる）。中の `\` の次は `"` `\` `n` `t` だけ（それ以外の `\` は `E0101`）。閉じ忘れや行をまたぐ文字列は `E0102` |
| atom | `` `O0 ``（バッククォートと名前。`example`・`inst` の値。名前が続かないと `E0105`） |
| 次の状態 | `x'`（プライム） |

予約語:

```
sig abstract extends in one lone some set no all disj var enum
pred fun let action init invariant assert check run test expect example
always eventually after until releases before once historically since triggered steps for but exactly bits
and or not implies iff else univ none iden Int String sum
deadlock option fact seq
```

- 予約語は名前に使えない（`E0205`。エラーにしたうえで名前として読み進める。同じ語を `.` の右に書いても `E0201` は続けない。Round 111）。`fact` は予約語だが、使うと専用のエラー `E0501`（3.4）
- 次の語は予約語ではなく、文脈で決まる普通の名前: `is` `sat` `unsat` `theorem` `checked` `suite` `module` `open` `private` `as` `inst` `ni` `fair` `strong` `any` `inductive` `unbounded` `minimize` `maximize` `atoms` `sufficient` `necessary` `consistent` `inconsistent` `with` など（`option` の名前と値の `stutter` `on` `off` `wrap` `reject` も普通の名前）。続きの形が合うときだけ特別に読む（`inst` は次が名前と `{` のとき、`private` は次が宣言の頭のとき、など）
- 記号の別表記: `!` `&&` `||` `=>` `<=>` は、それぞれ `not` `and` `or` `implies` `iff` と同じ（4.2）

## 3. 宣言

### 3.1 シグネチャとフィールド

```uso
abstract sig Person {}
sig User extends Person {
  roles: set Role,          // 多重度: one（既定）/ lone / some / set
  manager: lone User,
}
one sig Admin extends User {}
sig Guest in Person {}      // 部分集合シグネチャ（13 章）
```

- [案] フィールドの区切りはカンマ。最後のカンマは任意。名前はまとめて宣言できる（`sig A, B extends C {}`、`f, g: set A`）。実装済み
- [案] 矢印の多重度 `A one -> lone B` は**宣言の位置にだけ**書ける。式の中では使えない（Round 2 で挙がった「合成的でない」問題を避ける）
- [決定] 矢印の多重度は `one`・`lone`・`some` だけ。`set` は「制約なし」で書かないのと同じ意味なので、書き方を1つに絞る（`A set -> B` はエラーにして `set` を消す修正案を出す。Round 5）

### 3.2 列挙

```uso
enum Status { Unpaid, Paid, Shipped, Cancelled }
```

`abstract sig Status {}` と、値ごとの `one sig ... extends Status {}` の糖衣です。

### 3.3 可変な値（時相）

```uso
sig Order {
  var status: one Status,
  items: some Item,          // var のないフィールドは状態によらず固定
}
var sig Session {}           // 存在そのものが変わるシグネチャ
```

### 3.4 制約: init と invariant

Alloy の `fact` は、初期状態にだけ効く場合と全状態に効く場合があって紛らわしいので、2つに分けます。

```uso
init {                        // 初期状態でだけ成り立つ
  all o: Order | o.status = Unpaid
}
invariant NoSelfManager {     // すべての状態で成り立つ（名前は任意）
  all u: User | u.manager != u
}
```

- [案] `fact` は予約語に残し、使うと「init か invariant を使ってください」というエラーと修正案を出す。実装済み: エラーは `E0501`（修正案は `fact` を `invariant` に置き換える）。`fact` のあとは名前の有無によらず `invariant` として読み進めるので、続きの誤りも一緒に報告される

### 3.5 述語・関数・マクロ

```uso
pred canAccess[u: User, p: Perm] { p in u.roles >> grants }
fun  perms[u: User]: set Perm    { u.roles >> grants }
let  owned[o] = o.items           // トップレベルのマクロ（型は使う場所で決まる）
```

### 3.6 操作（action）

```uso
action pay[o: Order] {
  o.status = Unpaid              // 前の状態の条件（ガード）
  o.status' = Paid               // 次の状態
}
action cancel[o: Order] {
  o.status in Unpaid + Paid
  o.status' = Cancelled
}
```

- [決定] 操作の本体で触れなかった `var` の値は、自動で変わらない
- [決定] フレームの規則（Round 5 のレビューで、草案の規則 1 を**行単位**に広げた）:
  1. 操作の引数 `x` について、本体に `x.f'` が出てくれば、式の形（`=`、`in`、`no` など）によらず、`f` のうち **`x` の行だけ**が自由になり、他の行は変わらない。式にすると `(univ - X) <: f' = (univ - X) <: f`（`X` は `x.f'` の形で出てきた引数の和）
     - `x.f' = e` はその特別な場合で、`f' = f ++ (x -> e)` と同じになる（一点の更新）
     - `o.status' in Paid + Cancelled` のような非決定的な更新も書ける。他の注文の `status` は変わらない
  2. それ以外の形で `f'` に触れたら（例: 量化子の変数を左辺にした `all o: Order | o.status = Unpaid implies o.status' = Paid`、`f'` そのもの、`(x.f)'`、操作の引数ではない `y.f'`、呼んだ述語・関数の中の `y.f'`）、`f` の自動フレームは効かない。代わりに「`f` の残りの部分が決まっていないかもしれません」という警告（E0410）を出す。`var` な sig（`U'`）も同じ（メッセージは「sig「U」の残りの部分が…」）。警告は操作ごと・フィールド（sig）ごとに 1 回
  3. 本体で一度も `f'` が出てこなければ `f' = f`
  - [決定] （Round 113。r109-005）規則 2 の警告を出さない形は、構文だけで見分けられる次の 2 つだけ（意味は変えない。`f'` に自動のフレームを課さないのは、これまでの E0410 と同じ）。本体の連言（トップレベル）の 1 つであること。
    - 形 1: `all s: T | s.f' = e`。量化子は `all` の 1 変数（`disj` なし）で、本体が `s.f' = e` の 1 本だけ（`and`・`implies` などがない）。定義域が **`f` を宣言した sig `T` そのもの**（部分集合 sig・`var sig`・親 sig・子 sig・式は対象外）
    - 形 2: `all m: T - X | m.f' = m.f`。`T` は形 1 と同じ。`X`（`x`）は**1 つの原子の引数**（`one` の引数）の `+` の和だけ。`X` の各引数 `x` について、同じ操作の本体の連言に `x.f' = …` がある（`implies` や `or` の枝の中は数えない）。右辺は `m.f` そのもの
    - 上の形から少しでも外れたら、これまでどおり E0410（本物の抜けは黙らせない）。警告を個別に静める書き方は足さない
- [決定] （Round 33）規則 1 は**枝ごとには効かない**。`x.f'` が `implies`・`implies … else`・`or` などの一部の枝にしか書かれていないとき、ほかの枝では `f` の `x` の行が自由に変わる（意味は変えない）。この形に警告 `E0411`（「`x.f'` が条件の枝の一部にしか書かれていません。ほかの枝にも `x.f' = x.f` と書いてください」）を出す。操作ごと・フィールドごと・引数ごとに 1 回。位置は、`x.f'` を書いた最初の枝。**警告しない形**: どの枝を通っても書いてある（`or` の全部の枝・`implies … else` の両方の枝・連言の 1 つ）、反対の条件（`g` と `not g`、`a = b` と `a != b`）の `implies` が 2 つあってどちらにも書いてある、前提の連言に `lhs in A + B + C` があって `lhs = A`・`lhs = B`・`lhs = C` の `implies` がそろっている。ほかの形で全部の場合を覆っていても警告が出ることがある（直し方は同じ）。呼んだ述語・関数の中の `x.f'` は数えない（E0410 の対象）
  - [決定] （Round 31）持ち主がちょうど `one sig R` のフィールド `f` への `R.f'`（引数を介さない直接の更新）は、行が 1 つしかないので、警告 E0410 を出さない（`FrameKind::Full` として「`f'` は本体の式だけで決まる」扱い。ほかのフィールドは規則 3 のまま変わらない）。持ち主が `one sig` の親（`sig O` と `one sig R extends O`）のときは、`O` に他の原子がありうるので、これまでどおり E0410
- [案] 遷移は「宣言したどれか1つの操作を、どれかの引数で実行する」とする（Quint の `any` 相当）。引数は存在量化。実装済み（10 章。操作が 1 つもなければ遷移は自由）
- [決定] 何も起きないステップ（stuttering）は既定で**許す**（TLA+ と同じ）。許さないと、行き詰まる系では無限のトレースが作れず、`eventually` の検査が空振りで通ってしまうため。`option stutter = off` で禁止できる（禁止すると、行き止まりのある仕様では無限のトレースがなくなり、`check` は前提だけで矛盾した空振りの警告 `E0331` を付けて「反例なし」になる）
- [案] `check deadlock` は stuttering と関係なく、「到達できる状態で、どの操作も実行できない」状態を探す到達可能性の検査にする。実装済み（10 章）

### 3.7 表明とコマンド

```uso
assert PaidNeverUnpaid {
  always all o: Order | o.status = Paid implies always o.status != Unpaid
}

check PaidNeverUnpaid for 4 Order, 3 Item, 10 steps
run   { some o: Order | eventually o.status = Shipped } for 3 but exactly 1 Admin
check deadlock for 3, 8 steps
```

- スコープ: `for N`（全シグネチャ共通）、`but N X`、`exactly N X`、`N steps`、`N bits`（整数のビット幅）。書かなかったときの既定は、sig が 3（`for N` の N）、`steps` が 10、`bits` が 4。`for` を丸ごと省いてもよい
- [決定] 既定の数のあとは `but` でも `,` でも続けられる。`for 3 but 8 steps` と `for 3, 8 steps` は同じ意味（Round 5）。`but` が書けるのは**既定の数の直後だけ**（`for 3 but 2 A, 5 steps` は書けるが、`for 3 A but 2 B` や `but` を 2 回書くのは構文エラー `E0201`）。既定の数を書かずに `for 3 A, 2 B` と始めるのは書ける
- [決定] Alloy の `for 4 Int`・`for 3 but 4 Int` は書けない（型検査で `E0303`「sig「Int」が見つかりません」。整数の幅は `4 bits` と書く）（2026-11-30: 実装に合わせて書いた）
- [案] コマンド名は `check` では表明の名前、`run` では `run name { ... }` で付けられる。`check` に渡せるのは**表明の名前だけ**で、`check Name { … }` は構文エラー（`E0201`）。名前のない検査は `check { 式 }`（結果の表示は「check ブロック」）。`check inductive 名前`（12 章）、`check deadlock` もある。`run` は `run 述語名`（述語が引数をとるときは存在量化）・`run { 式 }`・`run ラベル { 式 }` の 3 通り。`--cmd` に番号を渡すときは、`check` と `run` を通して 0 から数える
- [決定] 結果には「どの範囲まで調べたか」を必ず出す（「範囲内で反例なし」を「正しい」と誤読させない）

### 3.8 テスト（Forge から）

```uso
test expect {
  adminCanDoAnything: { all p: Perm | canAccess[Admin, p] } for 3 is theorem
  guestsExist:        { some Guest } for 3 is sat
}

example simpleShop is { some Order } for {
  Order = `O0 + `O1
  Item  = `I0
  items = `O0 -> `I0 + `O1 -> `I0
}
```

- `is sat` / `is unsat` / `is theorem`（否定が unsat）。`is checked` は `is theorem` の別名（有界の検査であることを名前で伝える。Round 19）。各テストには `name: { 式 } [for スコープ] is …` の形でスコープも付けられる
- `test suite for 述語 { … }`（Round 19）は 19 章。`example` の意味は 11 章。部分集合 sig（`sig B in A`）のある仕様の `example` は、まだ `E0390`（未実装）
- [案] `example` の具体的な atom は `` `O0 `` のようにバッククォートで書く。実装済み（`for { }` の中は 1 行に 1 つの `名前 = 値` で、区切りのカンマは書かない）

## 4. 式

### 4.1 関係の式

| 書き方 | 意味 | Alloy での書き方 |
|---|---|---|
| `a + b` / `a & b` / `a - b` | 和・積・差 | 同じ |
| `x.f` | フィールド参照（x の f による像） | `x.f` |
| `r >> s` | 関係の結合 | `r.s` |
| `~r` | 転置 | 同じ |
| `^r` / `*r` | 推移閉包 / 反射推移閉包 | 同じ |
| `a -> b` | 直積 | 同じ |
| `s <: r` / `r :> s` | 定義域 / 値域の制限 | 同じ |
| `r ++ s` | 上書き | 同じ |
| `{x: A \| F}` | 集合の内包 | 同じ |
| `F implies e1 else e2`（`F => e1 else e2`） | 条件式（`else` は最も近い `implies` に付く） | `F => e1 else e2` |
| `univ` `none` `iden` | 全体・空・恒等 | 同じ |
| `#e` | 要素の数（整数） | 同じ |
| `p[x, y]` | 述語・関数の呼び出し | 同じ（Alloy の `f[x]` による結合は使わない） |

- [決定] `x.f` の左辺は1項の集合（シグネチャや単一の要素）に限る。多項の関係が左に来たら型エラー（E0302）にし、`>>` を使う修正案を出す（Round 5）
- [案] `x.f.g` のような連続した参照はよい（それぞれ1項になるため）。`.` の右は名前だけで、`x.(f)` のような括弧は書けない（`E0201`。実装済み）
- [案] （Round 65。実装済み）箱の結合 `r[k]`（関係 `r` に値 `k` を当てて引く Alloy の書き方）は書けない。述語・関数の呼び出し `name[args]` だけが `[ ]` を取る。`[` のあとが関係（フィールド）のときの `E0201` の文が、`k >> r`（または `k.f`）と書くよう案内する。3 項のフィールドの 1 つの値を引くときは `k >> g.v` のように、左を絞って結合する（`g.v[k]`・`k.(g.v)` は書けない）
  - [決定]（2026-12-03、ユーザーがおすすめを選んだ） （r42-001。Round 45）: `d.(expr)` の括弧つきの結合は入れない（`x.f` はフィールド参照だけ、のまま）。`E0201` のメッセージに「`d.(expr)` は `d >> (expr)` と書きます」を足し、直し方（`.` を ` >> ` にする）も付ける

### 4.2 論理式

| 書き方 | 意味 |
|---|---|
| `not F`、`F and G`、`F or G`、`F implies G`、`F iff G` | 論理結合子（`!` `&&` `\|\|` `=>` `<=>` も同じ意味の別表記）。`implies` は右結合、`and`・`or`・`iff` は左結合 |
| `a in b`、`a = b`、`a != b` | 包含・等価 |
| `no e`、`some e`、`lone e`、`one e` | 多重度 |
| `all x: A \| F`、`some`、`no`、`lone`、`one` | 量化子。`all disj x, y: A \| F`、`all x: A, y: B \| F` も書ける。定義域に `set`・`lone`・`some` を付けると `E0390`（`one` は付けてよい）。整数の総和 `sum x: A \| e`（4.3）も量化子の一種 |
| `let x = e \| F` | 束縛（`let a = e1, b = e2 \| F` と複数書ける。前から順に見えるので、`b` の式の中で `a` を使える） |

- [決定] 複数の変数をとる量化子は Alloy と同じ意味にする。`no x, y: A | F` は「F を満たす組 (x, y) が1つもない」、`lone`・`one` も組で数える（Round 7。草案の「入れ子と同じ意味」の案は、`no x: A | no y: A | F` が「どの x にも F を満たす y がある」になり読み違えやすいので採らない）

### 4.3 整数

- [決定] 整数は関係と分けた別の型として扱い、ビット幅を明示する（`for ... 5 bits`）。ビット幅は 1〜32（既定 4。範囲外は `E0901`）。幅 N の整数は `-2^(N-1)` 〜 `2^(N-1)-1`
- [決定] オーバーフローの既定は「その解は満たさない」扱いにし、警告を出す。`option overflow = wrap` で巻き戻しにできる。実装の言い方: 桁あふれした式と、0 での除算・剰余は、真でも偽でもない（未定義）扱いで、その式を含む解は数えない。整数を使う結果には、必ず注意（`E0330`）が付く。`wrap` でも 0 での除算・剰余は未定義のまま
- [決定] 演算: `a + b` は和集合と紛らわしいので、整数は `plus[a, b]`、`minus`、`mul`、`div`、`rem`（Alloy と同じ）。`+` の意味は和集合だけ。比較は `<` `>` `<=` `>=` `=`（Round 5）
- `sum x: A | e`: `A` の要素ごとの `e`（整数）の総和。量化子と同じ書き方で、整数を返す。実装済み（2026-11-30: 実装に合わせて直した。以前は「第2段階」）。桁あふれは他の算術と同じ扱い
- 整数と「整数だけの 1 項の関係」（`Int`・`Int` のフィールドの像など）は、比較・整数の演算・引数で互いに使える（9 章）。`#e` は整数

### 4.4 時相

| 書き方 | 意味 |
|---|---|
| `always F` | これ以降すべての状態で |
| `eventually F` | これ以降のどこかの状態で |
| `after F` | 次の状態で |
| `F until G` | G になるまでずっと F |
| `F releases G` | F が成り立つ状態（を含む）まで、ずっと G（F が成り立たなければ G がずっと） |
| `F ; G` | `F and after G`（連接） |
| `before F` | 前の状態で F（最初の状態では偽） |
| `once F` | これまでのどこかで F（いまを含む） |
| `historically F` | これまでずっと F（いまを含む） |
| `F since G` | G が成り立った状態があり、そのあとずっと F |
| `F triggered G` | `not ((not F) since (not G))` |
| `x'` | 次の状態での値 |

`releases`、`;`、過去の演算子（`before`、`historically`、`once`、`since`、`triggered`）は Round 16 で入れました（14 章）。

### 4.5 優先順位（高い順）

| 順位 | 演算子 |
|---|---|
| 1 | `'`（後置） |
| 2 | `.`（フィールド参照）、`[]`（呼び出し） |
| 3 | `~` `^` `*`（前置） |
| 4 | `>>` |
| 5 | `<:` `:>` |
| 6 | `->` |
| 7 | `&` |
| 8 | `++` |
| 9 | `+` `-` |
| 10 | `#` |
| 11 | `no` `some` `lone` `one`（式の多重度）、`in` `=` `!=` `<` `>` `<=` `>=`、否定の比較 `!in` `not in` `not =` `!<` など（2026-12-01） |
| 12 | `not` `always` `eventually` `after` `before` `once` `historically` |
| 13 | `until` `releases` `since` `triggered`（右結合） |
| 13.5 | `;`（連接。右結合。Round 16） |
| 14 | `and` |
| 15 | `implies` `else` |
| 16 | `iff` |
| 17 | `or` |
| 18 | `let`、量化子（本体は右端まで） |

- 結合の向き: `->`・`until` `releases` `since` `triggered`・`;`・`implies`（`else` 付きも）は右結合。`>>` `<:` `:>` `&` `++` `+` `-` `and` `or` `iff` は左結合。`not` `always` などの前置は右に重ねられる。比較（`=` `in` `<` など）は連ねられない（`a = b = c` は `E0201`。8 章）。比較の演算子の直前に `!` か `not` を書くと否定の比較になり、意味は `not (a 演算子 b)` と同じ（Alloy の `!in`・`not in`。木は専用の演算子 `!in`・`!<`・`!>`・`!<=`・`!>=` で、`not =` は `!=` になる。`not (…)` の木にすると、中の比較のソースの範囲が `!` をまたぎ、範囲で書き換える道具（`--against` の変異・メタモルフィックテスト）が `!` を落とすため。否定の比較は変異の対象にしない。`=`・`in`・`<`・`>`・`<=`・`>=` に付けられ、`!=` には付けられない。2026-12-01）。`!` か `not` の次が比較の演算子のときだけこう読むので、改行して並べた次の式の頭の `not` とはぶつからない
- 呼び出し `p[x, y]` は名前の直後にだけ書ける。`'` と `.` は同じ段の後置で、左から順に読む（`x.f'.g` は `((x.f').g)`）
- [案] `or` を `iff` より弱くするのは Alloy と同じ。迷いやすいので、`and` と `or` を括弧なしで混ぜたら警告（`E0203`）を出す。実装済み

## 5. EBNF（抜粋）

```ebnf
file        = { decl } ;
decl        = [ "private" ] ( sigDecl | enumDecl | predDecl | funDecl | macroDecl | assertDecl )
            | initDecl | invDecl | actionDecl | command | testBlock
            | exampleDecl | optionDecl | moduleDecl | openDecl
            | instDecl | testSuite ;   (* private・module・open は 15 章。inst は 20 章。testSuite は 19 章 *)

moduleDecl  = "module" path [ "[" [ "exactly" ] name { "," [ "exactly" ] name } "]" ] ;
openDecl    = [ "private" ] "open" path [ "[" name { "," name } "]" ] [ "as" name ] ;
path        = name { "/" name } ;   (* 字句解析が 1 つの名前にまとめる *)

sigDecl     = [ "var" ] [ "abstract" ] [ mult ] "sig" names
              [ "extends" name | "in" name { "+" name } ] "{" [ fields ] "}" ;   (* in は 13 章 *)
fields      = field { "," field } [ "," ] ;
field       = [ "var" ] [ "disj" ] names ":" [ "disj" ] [ mult | "set" | "seq" ] declExpr ;   (* disj は 13 章、seq は 16 章 *)
declExpr    = expr [ mult ] "->" [ mult ] declExpr | expr ;   (* 矢印多重度は宣言でだけ *)
enumDecl    = "enum" name "{" [ names [ "," ] ] "}" ;

initDecl    = "init" block ;
invDecl     = "invariant" [ name ] block ;   (* "fact" [ name ] block も同じ形に読むが、E0501 のエラー *)
predDecl    = "pred" name [ params ] block ;
funDecl     = "fun" name [ params ] ":" [ mult | "set" | "seq" ] expr block ;
macroDecl   = "let" name [ "[" names "]" ] "=" expr ;
actionDecl  = [ fairness ] "action" name [ params ] block ;   (* fairness は 18 章 *)
assertDecl  = "assert" name block | relAssert ;   (* relAssert（assert P is … Q）は 19 章 *)
params      = "[" param { "," param } "]" ;
param       = [ "disj" ] names ":" [ mult | "set" | "seq" ] expr ;

command     = ( "check" ( [ "inductive" ] name | "deadlock" | block ) | "run" [ name ] [ block ] )
              [ scope ] [ objective ] ;   (* inductive は 12 章（次が名前のときだけ）。objective は 22 章 *)
scope       = "for" ( number [ ( "but" | "," ) item { "," item } ]
                    | item { "," item } ) ;   (* number の直後に名前・steps・bits・seq が来たら typeScope（but は既定の数の直後だけ） *)
item        = typeScope | "unbounded" "steps" | "inst" name ;   (* unbounded steps は 17 章、inst は 20 章 *)
typeScope   = [ "exactly" ] number ( name | "steps" | "bits" | "seq" ) ;   (* Int と書くと E0303。seq は 16 章 *)

testBlock   = "test" "expect" "{" { name ":" block [ scope ] "is" ( "sat" | "unsat" | "theorem" | "checked" ) } "}" ;
exampleDecl = "example" name "is" block "for" "{" { name "=" atomExpr } "}" ;   (* atomExpr は構文では `+` `-` `->` などを含む式を読み、型検査が atom・`one sig`・enum の値の名前を `+` と `->` でつないだ式だけに絞る（E0314）。区切りのカンマはない *)
optionDecl  = "option" name [ "=" ( name | number ) ] ;

block       = "{" { formula } "}" ;                 (* 並べた式は and *)
mult        = "one" | "lone" | "some" ;
names       = name { "," name } ;
```

式（`expr`、`formula`）は 4.5 の優先順位に従います。Round 5 のパーサ（`crates/uso800-syntax`）で決めた細かい扱いは 8 章にまとめました。

## 6. エラーメッセージの方針

- [案] すべてのエラーにコード（例: `E0301`）、位置、日本語と英語のメッセージ、修正案（あれば）を持たせる
- [決定] コードの番号の帯（Round 5）。警告も `E` で始め、エラーか警告かは `severity` で分ける

  | 帯 | 種類 | Round 5 で使っているもの |
  |---|---|---|
  | `E01xx` | 字句 | `E0101` 使えない文字（ASCII 以外の記号は置き換えの修正案つき）、`E0102` 閉じていない文字列、`E0103` 閉じていないコメント、`E0104` 大きすぎる整数、`E0105` バッククォートの後ろに名前がない |
  | `E02xx` | 構文 | `E0201` 予期しないトークン（`A set -> B`・`=` の連なり・`.` の右が名前でない・式の入れ子や鎖が深すぎる、なども）、`E0202` 宣言の外の矢印の多重度、`E0203` `and` と `or` を括弧なしで混ぜた（警告）、`E0204` sig・enum の名前が小文字始まり（警告）、`E0205` 予約語を名前に使った |
  | `E03xx` | 型 | Round 6 で追加（下の表） |
  | `E04xx` | フレーム・状態遷移 | `E0410` 操作の中で `f'` が一部しか決まっていない（警告）。`E0411` `x.f'` が条件の枝の一部にしか書かれていない（警告。Round 33。3.6）。ほかに `E0420`（`check inductive` の形。12 章）、`E0421`（過去の演算子の入れ子が深すぎる。14 章）、`E0422`・`E0423`・`E0424`（公平性。18 章）、`E0430`（操作の発生を操作の本体に書いた。21 章） |
  | `E05xx` | 移行（Alloy から来た人向け） | `E0501` `fact` は使えない（エラー。`fact` を `invariant` に直す修正案つき。3.4） |

- [案] その後のラウンドで足した帯: `E06xx` Lean への書き出し（Round 12〜。`lean4.md`。`E0601`〜`E0615`。`E0602` は欠番）、`E07xx` 実装のログ（Round 12〜。`conformance.md`。`E0701`〜`E0707` は実装のログ、`E0720`〜`E0726` は ITF）、`E08xx` モジュール（Round 16。15 章。`E0801`〜`E0810`）。Round 16 のモジュールは、はじめ `E0601`〜`E0609` を使っていて Lean の書き出しのコードとぶつかったので、`E0801`〜`E0809` に付け直した。`E11xx` 実装の検証用コードの書き出し（Round 29。`impl-design.md` の 3.1〜3.4。`E1101` 書き出せない宣言・式、`E1102` 原子が多すぎる、`E1103` 書き出さなかった `invariant`・`assert`〔警告〕）

- [案] 型検査のコード（Round 6。帯は決定、帯の中の番号は案）

  | コード | 意味 |
  |---|---|
  | `E0301` | 真偽値・整数・関係の取り違え（`1 + 2` には `plus[1, 2]`、真偽値どうしの `=` には `iff` を提案） |
  | `E0302` | `x.f` の左辺が1項でない（`x >> f` への修正案つき） |
  | `E0303` | 名前が見つからない（編集距離 2 以内の名前があれば「もしかして」の修正案つき） |
  | `E0304` | 項数（arity）が合わない |
  | `E0305` | 引数の数が合わない |
  | `E0306` | 名前の重複。重複で断った述語・関数の本体の同じ名前は、再帰（E0308）として重ねて出さない（2026-12-01） |
  | `E0307` | フィールドではない、またはその型にそのフィールドがない |
  | `E0308` | 再帰（述語・関数・マクロ） |
  | `E0309` | 知らない `option`、または正しくない値（警告。無視する）。`option` の名前は `stutter`・`overflow`・`symmetry`・`fairness` |
  | `E0310` | スコープの誤り（enum の数と合わない、`one sig`・enum の値に 1 以外、`some sig` に 0、部分集合 sig に数を付けた、同じ sig・`steps`・`bits` を 2 回書いた）。`lone sig` に数を付けてもエラーにならない（高々 1 のまま。2026-11-30: 実装に合わせて書いた） |
  | `E0311` | 継承の誤り（循環、enum を継承など。部分集合 sig まわりは 13 章） |
  | `E0312` | どの sig のフィールドか決まらない（同じ名前のフィールドが複数の sig にある） |
  | `E0313` | `var` でないものに `'` を付けた |
  | `E0314` | `example` の値が atom の式でない |
  | `E0315` | 述語・関数・マクロでないものを呼んだ |
  | `E0316` | `example` の代入どうしの矛盾（別の階層に atom が入る、同じ名前を 2 回代入する、enum に代入するなど。11 章） |
  | `E0317` | `example` の atom の所属が決まらない・本体の atom が代入にない（11 章） |
  | `E0318` | 述語・関数の名前が、どれかの sig のフィールドの名前と同じ（警告。`.f` がフィールドか呼び出しか読み違えやすい。Forge の警告に合わせた。開いたモジュールの宣言は対象外。2026-12-01） |
  | `E0319` | `disj` が変数 1 つだけの宣言に付いている（警告。`all disj a: A, b: A` の `disj` は `a` だけに付くので何も効かず、`a = b` の組が残る。Alloy と同じ。`all disj a, b: A` にまとめる。量化子・内包・引数の宣言。Round 31） |
  | `E0320` | `&`・`in`・`not in`・`=`・`!=` の両辺の型が、どれかの列で交わらない（どちらの列も具体的な原子の型で、共通の根の sig がない）。`&` はいつも空、`in`・`=` は（左が空でなければ）いつも偽、`!=` は（どちらも空でなければ）いつも真。`none` や `univ` を含む型は数えない。判定は変えない（警告。Round 71。B55。Alloy の「無関係」の注意に当たる。ある事例の検査で、`c & (Formula + ArrayFormula)`（c は Cell、右は enum の値）が黙っていつも空になり、「反例なし」が空振りの安心になった） |
  | `E0330` | 整数のビット幅と範囲の警告（桁あふれする解は数えない。Round 7） |
  | `E0331` | 空振り: 前提（invariant など）だけで矛盾していて、どんな表明も通ってしまう（警告。Round 8） |
  | `E0332` | `#X` の桁あふれ: スコープの上限の数が整数の幅の最大値を超え、`#X` を使う式が真でも偽でもなくなりうる（警告。Round 37。4 章の整数・manual 04 の 4.2.5） |
  | `E0333` | 桁あふれで見落とし: 「反例なし」の `check` が、整数の演算（`plus`・`minus`・`mul`・`sum`）や、幅に入らない整数のリテラルの桁あふれを数えないせいで、反例を見落としているかもしれない。幅を上げると反例が出る（警告。Round 44。manual 04 の 4.2.5）。幅を上げた回路が E0901 で動かせないときは、確認できなかったことを同じコードで知らせる（Round 62）。確認の上限は決定的（衝突の数と、もとの検査の節の数。Round 45）で、`--no-overflow-check`（MCP は `no_overflow_check`）で止める（`--no-vacuity` では止まらない） |
  | `E0353` | 空振り: 「反例なし」の `check` の表明が `P implies Q`（`always`・外側の `all` を挟んでもよい）の形で、前提 `P` が同じスコープで一度も成り立たない（警告。Round 31。`counterexample-json.md` の `vacuity`） |
  | `E0354` | 空振り: 前提 `P` は成り立つが、前提に出てくる sig が空のときだけ成り立つ（その sig に原子が 1 つでもあると偽。警告。Round 33。`vacuity.only_when_empty`） |
  | `E0355` | 注意: `check deadlock` の行き止まりが、sig が空（原子が 0 個。スコープは 1 以上）のインスタンス。sig は空でもよいので、操作が原子を要る仕様では空のインスタンスが行き止まりに見える。直し方は `invariant { some X }`（警告。Round 42） |
  | `E0360` | `inst` の書き方の誤り（同じ対象への `=`・`in`・`ni` の重複・混在、`one sig`・enum への境界。Round 26。20 章） |
  | `E0361` | `inst` とコマンドのスコープの数の食い違い（Round 26） |
  | `E0377` | `--inst-from` の部分インスタンスとスコープが合わないコマンドには、`inst` を付けなかった（警告。Round 33。20.10） |
  | `E0362` | `inst` の中の矛盾（重ならない sig に同じ原子、下界が上界の外など。Round 26） |
  | `E0363` | `inst` で固定できない関係（`var` な sig、持ち主・型が `var` なフィールド、列のフィールド。Round 26） |
  | `E0364` | `inst` と組み合わせられないコマンド（`check inductive`・`unbounded steps`。Round 26） |
  | `E0365` | `minimize`・`maximize` を付けられないコマンド（`check deadlock`・`check inductive`・`unbounded steps`。Round 26。22 章） |
  | `E0366` | 目的の式が整数でも集合でも `atoms` でもない（真偽値など。Round 26） |
  | `E0367` | 目的の式に時相の演算子・`'`・操作の発生がある（Round 26） |
  | `E0368` | 警告: 目的の値が（桁あふれ・0 での除算で）どの解でも定まらないので、最小化しなかった（Round 26） |
  | `E0369` | 断り: 最小化と組み合わせられない指定（`--certify`、`--minimize` と `--maximize` の両方など。型検査ではなく、CLI・MCP の引数の検査。Round 26） |
  | `E0390` | まだ対応していない機能（定義域に `set`・`lone`・`some` を付けた量化 `all x: set A`、部分集合 sig のある仕様の `example` など。列を使う仕様の `example` の代入、列の引数を書いた部分ログも）。検査・シミュレーション・テスト生成が断るときの `unsupported` の診断にも使う |
  | そのほか | `E0340`・`E0341`（列。16 章）、`E0350`〜`E0352`（性質の関係のテスト。19 章）、`E0370`〜`E0376`（`--against`。23 章）、`E0614`（`inst` つきを書き出さない。`lean4.md`） |

- [案] 入力の問題（`E00xx`、Round 8 で追加）: `E0001` ファイルを読めない、`E0002` `source`・`path` の指定が不正、`E0003` ソース（`.uso` のテキスト・ファイル・`open` で読むモジュール）が 16 MB を超える（[決定]・Round 24。[mcp-cli.md の 14 章](mcp-cli.md)）。`E0001`〜`E0003` は **MCP だけ**の番号。CLI は、読めない・大きすぎるときは番号のない 1 行（`uso800 parse: nonexist.uso を読めません: …`）を標準エラーに出して終了コード 64（2026-11-30: 実装に合わせて書いた）。Round 19 の探索の操作（[explore.md](explore.md)）の指定の誤り: `E0010` 時相でない仕様に fork・new init・new trace、`E0011` fork の状態の番号が範囲外、`E0012` 探索に対応しないコマンド、`E0013` 元にする解がない（担当ははじめ `E0620`〜`E0623` を使っていて Lean の書き出しの帯とぶつかったので、取り込みで付け直した）
- [案] uso800 自身の問題（`E09xx`、Round 6 で追加）: `E0900` 内部の誤り（解の自己検査に失敗）、`E0901` 上限を超えた（`resource_limit`。`N steps` が 256 を超える・ビット幅が 1〜32 の外・原子の数が 4096 を超える・関係のセルが 2^20 を超える・無界の検査が `--max-k` までに決着しない）、`E0902` ソルバーが決着しなかった（`timeout`。`--timeout` で上限をつけたときは、その秒数に達したと診断に書く。[決定]・Round 24）、`E0903` `trace` が 1 つの遷移で試す引数の組が上限（既定 2^20）を超えた（`resource_limit`。`--max-assignments N`。[決定]・Round 117）
- [案] よくある誤りの例:
  - `E0301`: 集合が必要な場所に真偽値がある（またはその逆）
  - `E0301`（Round 100）: 集合が必要な場所に整数（`S.names + plus[n, 1]` のように、整数 1 つを集合に足す）→ 文が `{ x: Int | x = その値 }` の書き方を案内する。判定は変えない（Round 116: 例は `S.tracked + { x: Int | x = plus[#S.tracked, 1] }`。`var tracked: set Int` に 1 つ足す形で、型検査も実行も通る）
  - `E0340`（Round 111）: `add[a, b]`（Alloy の整数の足し算）→ 文が `plus[a, b]` を案内する（`add` の 1 番目の引数が整数のときだけ。列の誤りには足さない）。判定は変えない
  - `E0205`（Round 111）: 予約語を名前に使った（`var seq: set A`）あと、同じ語を `.` の右に書いた（`a.seq`）→ 連鎖の `E0201` を出さない（`E0205` だけ。宣言で `E0205` になっていない語は、これまでどおり `E0201`）。判定は変えない
  - `E0301`（Round 99）: 整数どうしの `+`（`x in 1 + 2` の取り違え）→ 文が `plus[a, b]` に加えて、「1 か 2」は `x = 1 or x = 2` と書くことを案内する。判定は変えない
  - `E0301`（Round 66）: `p'`（述語・条件に `'`）→ 文が「`'` は `var` のフィールド・sig につく印。次の状態で成り立つことは `after P`」を案内する。判定は変えない
  - `E0305`（Round 66）: 引数のある操作を引数なしで書いた（`put implies p`）→ 文が「`put[引数]`、どの引数でもよいときは `some x: 型 | put[x]`」を案内する。判定は変えない
  - `E0312`（Round 67）: `inst`・`--inst-from` の JSON で、同じ名前のフィールドが複数の sig にある → 文が「どの sig（`A、C`）にあるか・`inst` には持ち主の sig で区別して書く形がないこと・仕様の側でフィールドの名前を分けること」を案内する。判定は変えない。式の中の裸の名前の `E0312`（`x.f` の案内）は変えない
  - `E0360`（Round 68）: `--inst-from` の JSON の `fields` に、trace のログの書き方 `Owner.name` を書いた → 文が「持ち主なしの名前（`name`）で書くこと・`Owner.name` は trace のログだけであること・同じ名前のフィールドが複数の sig にあるときは仕様の側で名前を分けること」を案内する。判定は変えない
  - `E0316`（Round 69）: `--inst-from` の JSON で、enum の値を `@` なしで書いた（`["m1", "Call"]`）→ ただの原子の名前に読まれて enum の階層に入るので、文が「enum の値は `"@Call"` のように `@` を付けて書くこと」を案内する（`inst` を手で書いたときは出ない）。判定は変えない
  - `E0303`（Round 76）: `--inst-from` の JSON の `sigs`・`fields` のキーが、仕様にない名前（綴りの違い）のとき → 位置は足した宣言（仕様のファイルの行ではない）を指すので、文が「`--inst-from` の JSON に書いた名前であること」と、仕様の sig とフィールドの名前の一覧（20 件まで）を案内する（`inst` を手で書いたときは出ない）。判定は変えない
  - `E0360`・`E0317`（Round 74）: `--inst-from` の JSON の整数のフィールドに、引用符で囲んだ値を書いた → 数字だけの文字列（`"3"`）は `E0360` の文が「整数のフィールドの値なら、引用符なしの整数（`3`）で書くこと」を案内する。数字でない文字列（`"x"`）は、原子の名前に読まれて `E0317`（atom の所属が決まらない）になるので、文が「JSON の文字列の値は原子の名前に読まれること・整数は引用符なしで書くこと・sig の原子は `sigs` に書いた名前を使うこと」を案内する（`inst` を手で書いたときの `E0317` は変えない）。判定は変えない
  - `E0302`: `x.f` の左辺が1項ではない → 「`x >> f` と書くつもりでしたか？」
  - `E0307`: `x.f` の `f` が引数のない `fun`（Round 31）→ `x.f` はフィールドだけ（[決定]は変えない）。修正案として `x >> f` を出す。引数つきの `fun`・述語・マクロは、これまでどおり「`f[x, ...]` と書きます」の案内  - `E0410`: 操作の中で `f'` が一部しか決まっていない（警告）
  - `E0501`: `fact` は使えない → `init` か `invariant` を提案
- 形式は [counterexample-json.md](counterexample-json.md) の `diagnostics` と同じ

## 7. Round 4 のレビューで見てほしい点（Round 5 で確認済み）

| 点 | 結果 |
|---|---|
| 1. フレームの規則（3.6 の 1〜3）で直感どおりか | 規則 1 を行単位に広げて確定。`x.f'` が出てくる式なら形を問わず、`x` の行だけが自由になる |
| 2. stuttering を既定で許す判断 | 草案どおり確定（既定で許す、`option stutter = off` で禁止） |
| 3. `x.f` の左辺を1項に限る制約 | 草案どおり確定 |
| 4. 整数の演算を `plus[a, b]` のような関数にすること | 草案どおり確定（`a + b` は和集合のまま） |

## 8. パーサでの細かい扱い（Round 5 の実装）

草案に書いていなかったことを、パーサ（`crates/uso800-syntax`）では次のように扱っています。**[案]** の扱いで、使ってみて変えてよいものです。

- 位置: 行と桁は 1 始まり。桁は**文字数**（バイトではない）。`end_line`／`end_col` は範囲の最後の文字を指す（両端を含む。[counterexample-json.md](counterexample-json.md) の例と同じ）
- ブロックの中の式は区切り記号なしで並べる。そのため、行の先頭が `-`・`+`・`&` などの二項演算子だと前の式の続きと読む（`a` の次の行の `-1 = x` は `(a - 1) = x`）
- 括弧のない `A implies B else C` の `else` は、いちばん近い `implies` に付く
- 比較は連ねられない（`a = b = c` は E0201）
- `x.f'` はプライムが `.` より強く、`x.(f')` と読む。`.` の右は名前だけ。呼び出し `p[...]` は名前の直後だけ（`(e)[x]` は E0201）
- `-3` の負の数は、`-` の直後に数字が続き、式の先頭に来たときだけ。`a - 3` と `a -3` はどちらも差
- `some`・`no`・`lone`・`one` は、直後が `disj` か `名前 :` なら量化子、それ以外は多重度の式
- `Int`・`String` は式の中では名前として読み、宣言の名前に使うと予約語のエラー
- 内包 `{x: A | F}` の本体は式1つ。`enum` の値の最後のカンマ、空の引数 `[]` は許す
- エラーからの復帰: 1つの宣言では最初のエラーだけを出し、次の宣言の先頭から読み直す。宣言の先頭として読み直すのは、`sig`・`abstract`・`enum`・`init`・`invariant`・`pred`・`fun`・`action`・`assert`・`check`・`run`・`test`・`example`・`option`・`fact` の予約語（波括弧の深さによらない。閉じ忘れた `}` が次の宣言を飲み込まないため）と、波括弧の外にある `let`・`var`/`one`/`lone`/`some` で始まる `sig`。診断は 100 件まで
- 入れ子の深さに上限がある（括弧は約 40 段、`not not ...` のような前置の連なりは約 900 段。`a + b + …`・`a.b.c`・`a and b and …` のような左結合の鎖も、入れ子の深さとの合計で約 1000 個まで）。超えると E0201

## 9. 型検査での細かい扱い（Round 6 の実装）

型検査（`crates/uso800-core` の `typeck`）で、草案に書いていなかったことを次のように扱っています。**[案]** の扱いです。

- 名前の空間: sig・enum の値・述語・関数・マクロ・操作（action）は同じ空間。表明（assert）は別の空間（述語と表明は同じ名前でもよい）。フィールドは sig ごと。ローカル変数（引数・量化子・`let`・内包）はそれらを影にする
- 名前を引く順: ローカル → `Int`・`String` → sig → フィールド → 引数なしの述語・関数・マクロ。`p[...]` は整数の組み込み（`plus` など）→ 述語 → 関数 → マクロの順
- フィールドを裸の名前で書くと、関係全体（持ち主の sig を先頭の列に含む）になる。同じ名前のフィールドが複数の sig にあるときは、`x.f` なら `x` の型で決め、裸の名前なら E0312
- `let` の束縛は前から順に。マクロは使った場所で、型の付いた引数を本体に入れてから型検査する（呼び出し側のローカル変数は見えない）
- 量化子や内包の変数に `set`・`lone`・`some` を付けると E0390（高階の量化はまだ扱わない。`one` は付けてよい）
- 整数: `Int` は整数の集合（1項の関係）。整数と「整数だけの1項の関係」は、比較・整数の演算・引数で互いに使える
- スコープ（E0310）: enum に付けた数は値の数と同じでなければならない（`exactly` を付けても同じ）。`one sig` と enum の値には 1 だけ。`some sig` には 1 以上。部分集合 sig には付けられない（親に付ける）。同じ sig・`steps`・`bits` を2回書いたら誤り。`lone sig` に付けた数は、エラーにならず、高々 1 のまま働く。書いていない根の sig は `for N` の N（`for` がなければ 3）。知らない sig 名は E0303
- コマンド: `check Name` の Name は表明。`run Name` で本体がなければ Name は述語、本体があれば Name はただのラベル。コマンドの番号は `check` と `run` を通して 0 から
- `option`: `stutter = on | off`、`overflow = wrap | reject`（`reject` は「その解は満たさない」の既定）、`symmetry = on | off`（対称性の除去。既定は on。Round 8）、`fairness = on | off`（公平性の仮定。既定は on。18 章）。それ以外の名前、これらに正しくない値を付けたときは警告 E0309（その `option` は無視する）
- フレームの解析: 呼んだ述語・関数の中の `'`、`(x.f)'`・裸の `f'`、操作の引数でない式（量化子の変数。持ち主が `one sig` の `Lock.holder'` は例外で警告なし。Round 31）への `x.f'` は「行単位ではない」（Full）と見なして E0410 を出す。`var` な sig への `U'` も同じ。E0410 は操作ごと・フィールド（sig）ごとに1回

## 10. 時相の扱い（Round 7 の実装）

時相の検査（`var`・`'`・`always` など、`init`・`action`・`check deadlock`）で、草案に書いていなかったことを次のように扱っています。**[案]** の扱いです。

- トレース: `N steps` の N 個の状態（書かれていなければ 10、上限 256。`0 steps` は 1 と同じ扱い、257 以上は E0901「steps が上限（256）を超えます」）。最後の状態の次は、どこか1つの状態に戻る（ラッソ）。N 個で、長さ N 以下のすべてのラッソを表せる。反例や例が見つかったら、短い長さから探し直して最短のものを出す。結果の `bounds.steps` は、**頼んだ N のまま**（出したトレースの状態の数ではない。N = 4 で 2 状態の反例が出ても、`bounds.steps` は 4。2026-11-30: 実装に合わせて書いた。以前は「調べた N」）
- `var` の sig の子も状態ごとに変わる。`var` でないフィールドでも、持ち主が `var` の sig なら、その原子がある状態でだけ見える
- フレームの比較は、前と後の両方の状態にある原子だけで行う（sig から原子が消えることがあるため）
- 量化子の範囲は、その時点の状態で決まる。`let` と述語の引数は、呼んだ時点の値で固定する。`(e)'` は `e` 全体を次の状態で、`x.f'` は `x` を今の状態・`f` を次の状態で読む
- 述語・関数の引数の `disj`（`pred p[disj a, b: T]`）は、**呼び出しのたびに課す**（引数が互いに異なる呼び出しだけが真）。引数の多重度（既定の `one`・`lone`・`some`）は、呼び出しでは課さない（型だけを見る。Alloy と同じ）。**Alloy 6.2.0 との違い**: Alloy は `disj` も呼び出しで課さない（Round 23 で本体を動かして確かめた）。Round 24 で、書いたとおりに課す uso800 の意味のままにすると決めた
- 引数を読む時刻: 引数の式は、**呼び出した時刻の値**で束ねて本体に渡す（値渡し。評価器・翻訳・Lean の書き出しで同じ）。本体に時相の演算子（`once`・`before`・`always`・`eventually` など）があっても、本体の中の別の時刻では、その値を定数として使う（`pred hadAll[b: Box, s: set Item] { once (s in b.held) }` を `hadAll[b, b.pick]` と呼ぶと、`s` はいまの `b.pick`）。**Alloy 6.2.0 との違い（Round 25 で見つけ、Round 26 で uso800 の意味のままと決めた）**: Alloy は引数の式を本体に置き換えるので、本体の時相の演算子の中では、引数の `var` を、その時刻で読み直す。違うのは、引数が `var` を読み、本体に時相の演算子があるときだけ（題材 `crates/uso800-lean/tests/temporal_specs/past_pred_var_args`・`past_pred_var_int_args`。selfcheck.md の 6.4）。Alloy と同じ意味が要るときは、述語を呼ばずに本体を書く
- 遷移: どれかの action（引数は存在量化）とフレーム、または stuttering。action が1つもなければ遷移は自由（`option stutter = off` でも）
- `check deadlock`: action だけで進む最短の道で、最後の状態で**どの action のガードも成り立たない**ものを探す。ガードは「本体の連言のうち、`'` と時相演算子を含まないもの」（呼んだ述語の中も含む）。ガードが成り立っても本体が矛盾する action は「実行できる」と見なす（過大近似）。まず action の引数の範囲が空でない道を探し、なければ空の道も探す（空の注文だけの自明な行き止まりを先に出さないため）
- action が1つもない仕様の `check deadlock` は、state 0 を行き止まりとして出す
- 反例の説明: `subterms` は、witness を当てはめたあとの本体の、すぐ下の真偽値の部分式と、その状態ごとの値。`hint` は定型文（`eventually` なら「Order$0 は state 1 で cancel されたあと、Shipped になりません」のように、最後にその原子に触れた action を名前で示す）

## 11. example と入れ子の矢印（Round 9 の実装）

**[案]** の扱いです。

- `example name is { 本体 } for { 代入 }` は「代入した解が、仕様の制約（構造の制約・invariant。時相の仕様なら状態 0 で init も）と本体を満たすか」を調べるテスト。満たせば pass、満たせなければ fail で、反した制約を unsat core で示す
  - `Sig = atoms` に出る sig は、その atom だけからなる。親を代入するなら、`one sig` の子の atom も含める
  - `field = tuples` は、そのフィールドの組がちょうどそれ（持ち主が先頭）
  - 代入しない sig・フィールドは自由（ソルバーが決める）
  - 値の名前（`` status = `O0 -> Paid ``）が使えるのは `one sig` と enum の値だけ。本体にも `` `O0 `` を書ける
  - 診断: `E0316` 代入どうしの矛盾（別の階層に atom が入る、列の型に合わない、enum に代入する、同じ名前を2回代入する）、`E0317` atom の所属が決まらない・本体の atom が代入にない
- 矢印の多重度 `L m -> n R` は、L の各要素 `l` について `l.rel` の数を `n` で、R の各要素 `r` について `rel.r` の数を `m` で制約する。L・R がさらに矢印の鎖なら、その像・原像に同じ規則を再帰的に課す。`A one -> B lone -> C` は右結合で `A one -> (B lone -> C)`。外側と内側の両方に多重度がある場合（`B one -> (A -> one A)` など）も、uso800 は両方に課す。**Alloy 6.2.0 との違い**（Round 11 で気づき、Round 23 で本体を動かして範囲を確かめた）: 外側の左に多重度（`one`・`lone`・`some`）があり、外側の右が無しか `some` で、内側の矢印に `one` か `some` があるとき、Alloy は外側の左の多重度を課さない（`A one -> (B one -> one E)` で、どの `(b, e)` にもちょうど 1 つの `a`、を課さない）。外側の右が `one`・`lone` のときや、内側が `lone` だけのときは、Alloy も課す。`A m -> n (B p -> q E)` の 225 通り（各 4 種、片側だけのものを除く）を 9 つの `run` で比べ、違いは上の条件の 72 通りだけ。uso800 の意味は Alloy の本（Software Abstractions）の定義どおり（Round 24 で、この意味のままにすると決めた）

## 12. 帰納性の検査（Round 12 の実装）

**[案]** の扱いです（Round 12 の L3。`docs/decisions.md` の Round 12 にもまとめた）。Lean 4 で安全性（`always P`）を無界に証明するには帰納的な不変条件が要ります。証明を書く前に、`P` が帰納的かを有界に調べ、帰納的でなければ CTI（counterexample to induction: `P` を満たすのに 1 歩で `P` が崩れる状態の組）を見せます。Ivy・Apalache・Veil と同じ考え方です。

### 12.1 書き方

```
assert Mutex { always (all p, q: Proc | (p.st = Crit and q.st = Crit) implies p = q) }
check inductive Mutex for 3 Proc
```

- `check inductive 名前 [for スコープ]`。`inductive` は予約語にしない（次が名前のときだけ帰納性の検査として読む。`inductive` という名前の表明を `check inductive for 3` で使える）
- 名前は表明。表明の本体は `always P` でなければならず、`P` には `'` も時相演算子（`always` `eventually` `after` `until` `releases` `;`、過去の演算子 `before` `once` `historically` `since` `triggered`）も、操作の発生 `a[args]`（21 章）も含められない（呼んだ述語・関数の中も同じ）。そうでなければ型検査のエラー **E0420**（帯の中の番号は案。`check` が表明より前に書かれていてもよい）
- 名前の表明がなければ E0303
- `steps` は使わない（`for 3 Proc, 5 steps` と書いても無視する。`bounds.steps` は `null`）。`bits` や sig のスコープは他の `check` と同じ

### 12.2 意味

`invariant` はすべての状態で成り立つ前提として使う。2 つの問題を、`base`、`step` の順に解く。

| 段階 | 状態 | 課す制約 | 充足可能なら |
|---|---|---|---|
| `base` | `s0` | 構造・`invariant`・`init`・`¬P` | 帰納的でない（`base`）: 初期状態で `P` が破れる |
| `step` | `s0 → s1` | 構造・`invariant`（両方の状態）、`s0` で `P`、`s0 → s1` はどれかの action とフレーム、`s1` で `¬P` | 帰納的でない（`step`） |

- `step` の `s0` は到達可能でなくてよい（任意の状態。`init` は課さない）
- `step` の遷移は stutter を除く（stutter は `P` を崩さない）。action が 1 つもない仕様では、遷移に制約をつけない（他のコマンドと同じ）
- どちらも充足不能なら「範囲内で帰納的」。これで Lean で `init → P` と `P ∧ step → P'` を証明する見込みが立つ
- `base` で見つかったら `step` は調べない。`ok`（範囲内で帰納的）は有界の結果で、範囲の外の帰納性の証明ではない
- **帰納的でないことは、嘘（反例）とは限らない**。`P` が到達できる状態でいつも成り立っていても、到達できない状態から `P` が崩れることがある。そのときは `P` に補助の条件を足して強め（`assert` の `always` の中で `and` でつなぐ）、もう一度 `check inductive` する。`base` の CTI は、`init` が `P` を満たさないので嘘の可能性が高い
- 対称性の除去は有効・無効のどちらでも同じ答えになる（`P`、`init`、遷移は原子の入れ替えで変わらないため）

### 12.3 結果

- `status`: CTI があれば `violation`、範囲内で帰納的なら `ok`（新しい status は足さない）
- `result.inductive`（形は `counterexample-json.md` の 2.5）と、`result.trace`（CTI。`base` は 1 状態、`step` は 2 状態の有限の道で `loop_to` は `null`）
- `ok` のときも他の `check` と同じく `result.core`（unsat core。`base` と `step` の原因を合わせたもの）と、前提だけで矛盾しているときの空振りの警告 E0331 を出す。unsat core の `step` の `s0` の `P` は「`check inductive` の仮定」（kind `assumed`）として出る
- CLI の表示（遊び心あり）: `帰納的ではありません（CTI はっけん）: Mutex（step）`、`帰納的です！（PState 2・Proc 3・Lock 1 のスコープで）`。`--plain` は `帰納的でない: step`、`帰納的（スコープ: PState 2, Proc 3, Lock 1）`。CTI の最後の状態には、遊び心ありで `← ここで性質が破れます`、`--plain` で `[P が破れる]` を付ける。`base` の CTI には「init が P を満たさないので、P は本当に成り立たないのかもしれません（嘘の可能性が高い）」という注意が付く（2026-11-30: 実装に合わせて直した。以前は「範囲内で帰納的です！（…までの範囲で）」「帰納的（範囲: ...）」）
- 自己検査: CTI は、評価器だけで（全状態の構造・`invariant`、`base` なら `init`、`step` なら `s0` の `P`・遷移を操作で説明できること・`s1` の `¬P`）検算してから出す。合わなければ `internal_error`

## 13. 部分集合の sig・disj・+ の中の矢印（Round 16）

Alloy の sig まわりの機能（トレーサビリティの S04・S07・S08）です。**[案]** の扱いを含みます（`docs/decisions.md` には、確認が済んでから書く）。

### 13.1 部分集合の sig（`sig B in A`）

```uso
sig A {}
sig C {}
sig B in A + C {}              // B の原子は、A か C の原子のうちの一部
sig D in A { owner: set A }    // フィールドも持てる（持ち主は D）
one sig O in A {}              // A の原子のうちのちょうど 1 つ（専用の原子ではない）
lone sig L in A {}
some sig S in A {}
sig E in D {}                  // 部分集合の部分集合
```

- 意味は Alloy と同じ。B の原子は親（`+` でつないだ和）の原子で、**ほかの sig と互いに素でなくてよい**（`extends` の兄弟は互いに素、`in` は重なれる）。`sig D in A` と `sig E in A` の両方に入る原子がありうる
- 部分集合 sig は自分の原子を持たず、原子の名前（`A$0` など）は `extends` の木の sig で決まる。型（`x.f` の `f` の探索や項数の検査）は、親の根の sig の和
- **スコープ**: 部分集合 sig に数は付けられない（`for 3 but 2 B` は **E0310**。親が 1 つのときは親に数を付ける修正案を出す）。B の原子の数は、親の原子の数までに収まる。`one`・`lone`・`some` は B の原子の数の制約（`one sig O in A` は「A の原子のうちちょうど 1 つが O」で、`A` の数は増えない）
- 親は `extends` の sig・部分集合 sig・enum・enum の値のどれでもよい（`sig Warm in Red + Orange` など）。次はエラー（**E0311**）: `abstract` な部分集合 sig、部分集合 sig を `extends` で継承すること、自分自身・循環した部分集合。知らない親は E0303（近い名前の修正案つき）。`extends` に `+` で複数の親を書くと E0201（`+ …` を消す修正案つき）
- `var sig B in A`、`var` な親の部分集合も書ける。所属は状態ごとに変わる（親が `var` なら B も変わりうる。`extends` の子と同じ規則）
- **対称性の除去**: 部分集合 sig の所属も、原子のクラスの見分けに使う（同じ置き場の原子は、どの sig に入りうるかが同じものだけを入れ替えられる）。SAT / UNSAT は有効・無効で変わらない（`tests/subset_sig.rs`）
- 結果 JSON: 原子 `atoms[]` に、その原子が入っている部分集合 sig の名前の配列 `in` を足す（時間で変わらない sig だけ。なければ省く）。時間で変わる sig の所属は `var` な sig と同じく状態ごとの関係として出す。CLI は `部分集合（in）:` の欄、`uso800 dot` は原子の `[B]` の印、ブラウザは図の原子の `A ∈ B` と表で見せる
- **まだ使えない（E0390）**: 部分集合 sig のある仕様の `example`（原子を sig に割り当てる作業が、部分集合では一意に決まらないため）。`trace`（ログの検査）・`testgen`・部分ログ・並行のログは Round 17 から使える（[conformance.md の 10 章](conformance.md)）。ログでは部分集合の原子を、親の sig と部分集合 sig の**両方**に書く（`"User": ["u1", "u2"], "Admin": ["u2"]`）。親に入らない原子は構造の違反（`sig Admin が親（User）の和の部分集合になっていません`）として見つかる
- Lean: 述語 `α → Bool` として書き出す。制約は `∀ a ∈ m.univ, B a = true → A a = true ∨ C a = true`。差分テストに入っている
- Alloy: `sig B in A + C { … }` として書き出せる（`alloy_export`）

### 13.2 `disj` のフィールド

```uso
sig B {}
sig A {
  disj f, g: set B,    // 同じ持ち主 a では、a.f と a.g が互いに素（no a.f & a.g）
  k: disj set B,       // 持ち主が違えば値が互いに素（all disj a, b: A | no a.k & b.k）
}
```

- 名前の前の `disj` は、同じ宣言のフィールドどうし（3 つ以上なら、どの 2 つも）が、**同じ持ち主の中で**互いに素。`: disj` は、**持ち主が違う原子どうし**で値が互いに素（`f: disj one B` は単射になる）
- 多重度（`one` `lone` `some` `set`）との組み合わせは自由。`disj f, g: B`（既定の `one`）は f ≠ g
- 同じ宣言のフィールドは同じ型なので、項数が違うものを `disj` でまとめることは起きない
- `var` なフィールドでは、各状態で成り立つ。持ち主が部分集合 sig でもよい
- 評価器は、構造の検算で `disj` も調べる。Lean は `∀ a, owner a → no (a.f ∩ a.g)` の形、Alloy は `disj f, g: …` と `f: disj …` でそのまま書き出す
- 量化子・引数の `disj`（`all disj a, b: A | …`）は従来どおり

### 13.3 `+` の中の矢印の多重度

```uso
sig S { f: set A -> one B + C lone -> D }    // (A -> one B) + (C lone -> D)
```

- `->` は `+` より強く結ぶので、上は `(A -> one B) + (C lone -> D)`。**和の各項の矢印の多重度は、その項の形の中にある組にだけ課す**: 持ち主 `s` について `s.f & (A -> B)` の各 `a` の像がちょうど 1 つ、`s.f & (C -> D)` の各 `d` の原像が高々 1 つ。項が重なるときは、重なった組に両方の多重度が課される（`A -> one B + A lone -> B` は、どちらも課される）
- 項の中が入れ子の矢印でもよい（`(A -> B some -> lone C) + …`）。`&` `-` など、`+` と `->` 以外の演算子の中の矢印の多重度は、これまでどおり **E0390**
- 既定の多重度: 矢印だけを `+` でつないだ型（`A -> B + C -> D`）で多重度を書かなければ、`A -> B` と同じく `set`（それ以外の型は `one`）
- **Alloy との違い [案]**: Alloy 6.2.0 本体は、フィールドの宣言の和（`+`）の中の矢印の多重度を**構文の誤りとして断る**（`f: (A -> one A) + (B -> B)` も括弧なしの `f: A -> one A + B -> B` も「Multiplicity expression not allowed here.」。Round 23 で本体を動かして確かめた。Round 16 の時点では「効かせないと思われる（未確認）」と書いていた）。uso800 は、断るより、各項に効かせるほうを選んだ（Alloy で書けない仕様が uso800 では書ける、という違い）。差分テストでは、`alloy_export` が多重度を外した型と、各項の制約を表す fact（`all x_: S | all l_: A | one (l_ . (x_.f & (A -> B)))` など）に書き出すので、uso800 の意味を Alloy 本体の論理で突き合わせられる
- Alloy への書き出しができるのは、各項が両側 1 項の `L m -> n R` の形のもの。Lean は入れ子も含めて書き出す

## 14. 過去の演算子・releases・連接（Round 16）

Alloy 6 の時相の機能のうち、Round 7 で後回しにした T05（`releases` と `;`）と T06（過去の演算子）を入れました。細部は **[案]** の扱いです。

### 14.1 構文と優先順位

- 新しい予約語: `releases` `before` `once` `historically` `since` `triggered`（名前には使えない。E0205）。新しい記号: `;`
- `before` `once` `historically` は `not` `always` `after` と同じ 12 段の前置（右結合）。`releases` `since` `triggered` は `until` と同じ 13 段で、**右結合**（`a since b triggered c` は `a since (b triggered c)`。`until` などとの混ぜ書きも右結合）
- `a ; b` は **13.5 段**（`until` より弱く、`and` より強い。右結合）。`a ; b ; c` は `a ; (b ; c)`。**[案]** Alloy の `;` の優先順位とは一致するとは限らないので、書き出し（Alloy・Lean）では必ず括弧で包む。紛らわしいときは括弧を使うこと
- `a ; b` は型検査で `a and after b` に置き換える（連接専用のノードは持たない）。`a` が `and` の連なりなら平らにつなぐ（`(x and y) ; z` は `x and y and after z`）

### 14.2 意味（無限のトレースの上の位置 `i`）

トレースは無限（ラッソを展開したもの）で、位置は 0 から数える。過去の演算子は位置 0 より前を見ない。

| 式 | 位置 `i` で真になる条件 |
|---|---|
| `before F` | `i > 0` かつ位置 `i-1` で F（**最初の状態では偽**。Alloy 6 と同じ。`historically` と `once` は最初の状態でも自分を見る） |
| `once F` | ある `j ≤ i` で F |
| `historically F` | すべての `j ≤ i` で F |
| `F since G` | ある `j ≤ i` で G、かつ `j < k ≤ i` のすべての `k` で F（G が成り立った状態では F は要らない。`until` を時間で裏返した形） |
| `F triggered G` | `not ((not F) since (not G))`。すべての `j ≤ i` で、G か、`j < k ≤ i` のどこかで F |
| `F releases G` | `not ((not F) until (not G))`。すべての `j ≥ i` で、G か、`i ≤ k < j` のどこかで F（G は F が成り立つ状態を含めてそこまで続く） |

`not` に対して、`historically` と `once`、`since` と `triggered`、`releases` と `until`、`always` と `eventually` はそれぞれ双対。整数のオーバーフロー（真でも偽でもない値）は、肯定・否定の組（`P`/`N`）で、これまでの時相演算子と同じ規則で伝わる。

### 14.3 ラッソでの過去（近似しない）

ラッソ（`N` 個の状態、戻り先 `l`、輪の長さ `L = N - l`）を展開した無限の列の上では、戻ったあとの過去が長くなるので、過去を見る式の値は周回ごとに変わりうる（`before p` は、輪の先頭では 1 周目と 2 周目以降で違う）。

- 過去の演算子の入れ子の深さ `d`（呼んだ述語・関数の中も数える）の式の値は、位置 `l + d·L` より先では周期 `L` で繰り返す（`once` `historically` `since` `triggered` はいずれも過去の 1 周分を見れば値が決まり、`before` も同じ。入れ子 1 段ごとに 1 周ぶんの余裕が要る）
- そこで、深さ `d ≥ 1` の式は、ラッソを **`(d + 1) × N` 個の位置に展開した列**の上で翻訳・評価する（位置 `p ≥ N` の状態は、`p-1` の次の状態。戻り先は最後の `L` 個の先頭）。SAT の変数は増やさず、位置 `p ≥ N` の `var` の値は、状態の選択（`S[p][j]` = 位置 `p` の状態が `j`）で実際の状態の値を混ぜて作る。過去を含まない式は今までどおり `N` 個の位置で翻訳する
- **不変条件・操作の本体**に過去の演算子があるときは、「どの位置でも成り立つ」必要がある（`invariant` は `always` の意味）。輪を回った位置（過去が長くなった位置）でだけ破れる解を見逃さないよう、展開した列の、状態が `t` になるすべての位置で制約を課す（操作の引数は位置ごとに別に選んでよい）。過去を含まない制約は今までどおり、状態ごとに 1 回
- 評価器（`Evaluator`）も同じ展開で評価する（反例の自己検査・`hint`・`subterms`・`uso800 eval`）。`subterms` の `values_by_state[t]` は、位置 `t`（1 周目）での値
- 入れ子の深さの上限は 3（超えると型検査の **E0421**）。呼んだ述語の中で超える場合は、展開の位置数の上限（1024）で翻訳のときに「資源の上限」として断る
- テスト: `tests/temporal_brute_past.rs` は、`one sig S { var p: lone S, var q: lone S }` のすべてのトレース（長さ 1〜4 の語 × 戻り先）で、独立に書いた素直な評価（ラッソを十分に長く展開した有限の列の上で、2 通りの長さで評価して一致を確かめる）と、回路・評価器・SAT の結果が一致することを、種を固定した乱数の式（深さ 4、約 300 式）と手書きの式で確かめる。不変条件・操作の本体に過去の演算子がある仕様（`invariant { I }` と `option stutter = off` の `action`）も、独立な意味（`always` の中に入れた式）と突き合わせる。`tests/past_laws.rs` は有名な同値（双対・再帰的な特徴づけ・連接と `after`・`before` と `after` の打ち消しあいなど）が 4 種類の仕様で成り立つことを `check` で確かめる

### 14.4 結果・診断

- `hint`: `always (A implies once B)` のような破れ方に、理由を足す（`before`・`once`・`historically`・`since`・`triggered` の結論が破れたとき）。たとえば `once` は、state 0 なら「state 0 で「B」が成り立ちません（それより前の状態はありません）」、state t（t ≥ 1）なら「state 0 から state t までのどこでも、「B」が成り立ちません」と出る。`before` は「state 0 には前の状態がないので、before は成り立ちません」か「state t-1 で「B」が成り立っていません」（2026-11-30: 実装に合わせて直した。以前は「state t までのどこでも「B」が成り立ちません」の 1 形だけを書いていた）
- `E0421`（型検査）: 過去の演算子の入れ子が深すぎる（3 段まで）
- `E0420`（`check inductive`）: 過去の演算子も `'`・時相演算子と同じく、`P` に含められない
- `E0612`（Lean の書き出し。**警告**）: 過去の演算子を使う仕様のうち、書き出せない形のときだけ、時相の反例・例を書き出さない（コメントを残す）。整数の式（`#`・算術・`sum`）・閉包・`++`・`var` を読む `let` などの中に時相の演算子がある仕様などで、範囲は [lean4.md](lean4.md) の 20.5 節。過去の演算子を使うだけでは E0612 にならない（Round 17・20・25・26 で範囲を狭めた。2026-11-30: 以前は「過去の演算子を使う仕様の反例・例は書き出さない」と書いていた）

### 14.5 書き出し

- Alloy（`crates/uso800-core/examples/alloy_export.rs`）: そのまま `before` `once` `historically` `since` `triggered` `releases` に書き出す（括弧で包む）。`a ; b` は `(a and (after b))`
- Lean 4: `docs/spec/lean4.md` の 16 章

## 15. モジュールと標準ライブラリ（Round 16）

Alloy のモジュール（トレーサビリティの P08・P09・P10・P11・P12）です。**[案]** の扱いを含みます（`docs/decisions.md` には、確認が済んでから書く）。実装は `crates/uso800-core/src/modules.rs`、標準ライブラリは `crates/uso800-core/src/stdlib/*.uso`（バイナリに埋め込んである）。

### 15.1 書き方

```uso
module shop/orders[Item]        // ファイルの先頭に 1 つだけ（省略できる。引数があるときは `open` で使う）
open util/ordering[Step] as o   // 標準ライブラリ。引数は sig の名前、`as` で別名
open lib/shapes                 // 仕様のファイルからの相対パス（lib/shapes.uso）
private sig Hidden {}           // モジュールの外から見えない（sig・enum・pred・fun・let・assert）
check { o/lt[o/first, o/last] } // `別名/名前`
```

- `module 名前[exactly S, T]`: 引数は sig の名前（`open` の引数に置き換わる）。`exactly` のついた引数に渡した sig は、**スコープがちょうどの数になる**（書かなければ既定の数。`for 2 but 3 A` なら 3 個ちょうど）。名前は何でもよい（ファイルの場所と合わせなくてよい）
- `open パス[引数, ...] [as 別名]`: パスは `/` でつないだ名前。標準ライブラリ（15.3）なら埋め込みのもの、それ以外は **`open` を書いたファイルのあるフォルダからの相対** の `パス.uso`（モジュールの中の `open` は、そのモジュールのファイルからの相対 **[案]**）。`..` や絶対パスは書けない（仕様を 1 か所に置く）。**`..`・先頭の `/`・`./`・`\`・`C:`・`~`・拡張子 `.uso` を書くと、専用の E0810 が 1 件だけ出る**（その `open` の行は読み飛ばす。#21）。標準ライブラリの名前（`util/…`）は、同じ名前のファイルがあっても標準ライブラリが先
- 字句: `util/ordering`・`o/first` のように、`/` の両側が名前（空白なし）のものは 1 つの名前として読む。`/` は、宣言する名前には使えない（E0201）

### 15.2 名前の見え方

- モジュールの宣言の名前には `別名/` が前につく（`open util/ordering[A]` の `first` は `ordering/first`。結果 JSON・診断・図にもこの名前で出る）。別名を書かなければ、パスの最後の部分（`ordering`）。**修飾なしの名前（`first`）でも、修飾した名前でも参照できる**。修飾の形は、別名を書いたとき（`open util/ordering[A] as o`）は `o/first` だけ、書かなかったとき（`open util/ordering[A]`）は `ordering/first` とパス全体の `util/ordering/first` の両方（別名を書くと、パスの形の `ordering/first`・`util/ordering/first` は E0804 になる。2026-11-30: 実装に合わせて明確にした）
- 優先順位: 局所変数・引数 → モジュールの引数 → 自分の宣言 → 開いたモジュールの名前。**自分の宣言は、開いたモジュールの同じ名前より優先する**（別名つきなら開いたほうも使える）。2 つ以上の開いたモジュールに同じ名前があって修飾なしで参照したら **E0809**（`別名/名前` と書く）
- 開いたモジュールが `open` しているモジュールの名前は、**推移的には見えない**（根の仕様は `util/ordering` を開いたモジュールの `first` を直接は参照できない）
- フィールド名には接頭辞をつけない（`x.f` の `f` は、これまでどおり `x` の型で決まる。モジュールの sig のフィールドも同じ）。`x.o/f` は検査したうえで `x.f` になる。`private` な sig のフィールドは、その sig を参照できなければ使われない
- 同じモジュールを同じ引数で何度（別名を変えて、あるいは別のモジュールから）開いても、**宣言は 1 つだけ**（別名は共有する）。引数が違えば別の実体（`open util/ordering[A] as oa` と `[B] as ob` は別の順序）。同じ別名で別の実体を開くと **E0803**
- モジュールの中の `check`・`run`・`test expect`・`example`・`option` は捨てる（根の仕様のものだけが効く）。`init`・`invariant`・`action` は、そのまま仕様に加わる
- `private`: モジュールの外から参照すると **E0805**。根の仕様の `private` は、付けても何も変わらない

### 15.3 標準ライブラリ

| パス | 中身（uso800 の文法で書き直したもの。Alloy のファイルは持ち込んでいない） |
|---|---|
| `util/ordering[exactly elem]` | 全順序。`first` `last` `next` `prev`（関係）、`prevs[e]` `nexts[e]`、`lt` `gt` `lte` `gte`、`larger` `smaller`、`max[es]` `min[es]`。`x >> next` が次の原子 |
| `util/boolean` | `Bool`、`True`・`False`、`isTrue` `isFalse`、`Not` `And` `Or` `Xor` `Nand` `Nor` |
| `util/integer` | `add` `sub` `negate` `inc` `dec` `signum`、`eq` `lt` `gt` `lte` `gte`、`zero` `pos` `neg` `nonpos` `nonneg`、`larger` `smaller`、`max[es]` `min[es]`（整数の集合の最大・最小。空なら空。Round 40）（`plus` `minus` `mul` `div` `rem` は組み込み） |
| `util/graph[node]`（Round 17） | 点は `node` の全部の原子、辺は `node -> node` の関係 `r`。`noSelfLoops` `undirected`（`~r in r`）`acyclic` `dag`（`acyclic` と同じ）`weaklyConnected`（向きを無視してどの 2 点にも道がある）`stronglyConnected` `rootedAt[r, root]`（root からすべての点へ行ける）`ring`（どの点も出る辺・入る辺がちょうど 1 本で、全体がつながる）`forest`（閉路なし・親は高々 1 つ）`tree`（森で根が高々 1 つ。点がなければ空の木）`treeRooted[r, root]`（森で、root からすべての点へ行ける）、関数 `roots`（入る辺のない点）`leaves`（出る辺のない点）`innerNodes`（どちらもある点）、`isLeaf[r, n]` |
| `util/relation` | `dom` `ran`、`total` `functional` `function` `injective` `surjective` `bijective`、`reflexive` `irreflexive` `symmetric` `antisymmetric` `transitive` `acyclic` `complete`、`preorder` `equivalence` `partialOrder` `totalOrder`（引数は関係 `r` と、性質を見る集合 `s`） |

`util/graph` は意味を数学の定義から自分で書いた（Alloy のファイルは持ち込まない）。点が n 個のとき、述語を満たす辺の関係の数は数学の数と合う（`tests/graph_lib.rs`。総当たりの判定とも突き合わせた）: `noSelfLoops` は 2^(n(n-1))、`dag` は 1, 1, 3, 25, 543（ラベルつきの DAG）、`forest` は (n+1)^(n-1)、`tree` は n^(n-1)（n ≥ 1）、`treeRooted[r, x]` は n^(n-2)（Cayley の公式）、`ring` は (n-1)!。**[案]** `tree` は点がなければ成り立つ（`lone roots`）、`undirected` は自己ループを許す、`roots` は「入る辺のない点」、`dag` は `acyclic` の別名（Alloy の `util/graph` の細かい定義は確かめていない）。

`util/ordering` の意味（Alloy と同じ）:

- `open util/ordering[A]` で `A` のスコープは **ちょうど** の数になる（`for 4` なら 4 個ちょうど）。順序は、`A` の原子 n 個の全順序のうちの 1 つ。**対称性の除去を切ると n! 通りの順序がすべて別の解として数えられる**（`tests/ordering.rs`）。有効にすると、原子の入れ替えで移りあう解は絞られる（順序は原子の番号の順に固定する。[15.6](#156-順序の固定round-20)）
- `A` が `enum`、または子がすべて `one sig` の sig のときは、**順序は宣言の順に決まる**（`enum Color { Red, Green, Blue }` なら `first = Red`。Alloy と同じ。子のほかの原子は、子のあとに並ぶ）
- `Ord`・`Lt` は `private`（別名なしで開いて `ordering/Ord` と書いても E0805。`as o` で開いたときの `o/Ord` も E0805）。順序は `one sig` 1 つと、その上の全順序の `invariant` で表す

別名なしで同じモジュールを別の引数で 2 回開く（`open util/ordering[A]` と `[B]`）と E0803。`as` で見分ける。

### 15.4 診断

| コード | 意味 |
|---|---|
| `E0801` | モジュールのファイルが見つからない・読めない（標準ライブラリにない `util/…` も） |
| `E0802` | `open` が循環している（`a.uso → b.uso → a.uso` と経路を出す。自分自身を開くのも） |
| `E0803` | 別名がぶつかっている（同じ別名で別の実体） |
| `E0804` | 別名の誤り（`x/f` の `x` という別名がない、モジュールに `f` がない） |
| `E0805` | `private` を外から使った |
| `E0806` | 引数の数・種類が合わない（引数は sig か enum の名前）。引数つきのモジュールを引数なしで開く、など |
| `E0807` | `module` が先頭でない・2 つ目、またはルートの仕様が引数つきの `module` |
| `E0808` | この環境では開けない（ブラウザではユーザーのファイルを開けない） |
| `E0809` | 修飾なしの名前が複数のモジュールにあり、決められない |
| `E0810` | `open` のパスに書けない形（`..`・絶対パス・`./`・`\`・ドライブ名・`.uso` など）。字句の段階で見つけ、その行を読み飛ばす **[案]**（#21） |

- モジュールの中の構文エラー・型エラーは、**`open` の行**に出る（位置は `open` の位置。メッセージに `モジュール lib/x（ファイル）の 行:桁:` を含める。コードは元のまま）。モジュールのファイルが警告だけのときは、警告を出さない
- 日本語と英語の両方のメッセージを持つ

### 15.5 ブラウザ・CLI・MCP・書き出し

- CLI・MCP（`source`・`path` のどちらでも）は同じ `typeck::load` を使うので、`open` の解決は同じ（`path` のファイルのフォルダから。`source` は `<source>` で、実行したフォルダ（cwd）から）
- ブラウザ（wasm）は 1 ファイルの仕様だけを持つ。**標準ライブラリの `open` はブラウザでも使える**。ユーザーのファイルの `open` は **E0808**「この環境では、標準ライブラリ（util/ordering など）以外のモジュール `パス` は開けません（ブラウザは 1 ファイルの仕様だけを扱います。仕様を 1 つのファイルにまとめてください）」**[案]**（2026-11-30: 実装の文言に合わせた。以前は「ブラウザでは使えません。…」と書いていた）
- `uso800 eval` の式（反例の上で評価する式）では、モジュールの名前を `ordering/first` のように **修飾して** 書く（式の名前の解決は展開後の名前を使う）
- Lean・Alloy への書き出しは、**展開した仕様**を書き出す（`open` は残らない）。Alloy の名前は `/` を `_` にする（`ordering_first`）。順序の sig は `exactly N A` を足す
- Alloy との違い: ① 標準ライブラリは uso800 の文法で書き直した別物（名前と意味は Alloy の util に合わせたが、`x.next` ではなく `x >> next` と書く）。② モジュールの宣言の名前に `別名/` がつく（Alloy も `別名/名前` で参照するが、展開後の名前として結果にも出る）。③ 順序の対称性の除去は、順序を原子の番号の順に固定する（15.6。Alloy も順序を境界で固定する）。④ `open` の相対パスは、`open` を書いたファイルから（Alloy は根のフォルダから。`lib/a.als` の中の `open b` は、Alloy 6.2.0 では根のフォルダの `b.als` を探し、`open lib/b` なら `lib/b.als` が開く。Round 23 で本体を動かして確かめた）

### 15.6 順序の固定（Round 20）

`util/ordering` の順序は、対称性の除去が有効なとき、**原子の番号の順に固定する**（`Ord.Lt` を定数にする）。変数と節が大きく減って速くなる（順序の関係だけで `n²` 個の変数と、全順序の制約が要らなくなる）。**答えは変わらない**。

- **固定してよい条件**: 順序の sig `E`（`open util/ordering[E]`）の原子が、どの状態でも `E` に入ると決まっていて（スコープがちょうど。`exactly` のおかげで常にそうなる）、それがちょうど 1 つの対称クラス（境界が同じ原子の集まり。`one sig`・enum の値・`example` の名指しの原子は入らない）になっていること。`E` が enum・`one sig` の子だけの sig なら、順序は宣言の順に決まっているので、この固定は使わない。`var sig`・部分集合の sig でも使わない
- **なぜ答えが変わらないか**: クラスの原子は入れ替えても境界が変わらず、仕様の式は個々の原子を名指しできない。`Ord.Lt` は全順序（`invariant` が課す）なので、どの解も、`E` の原子を入れ替えて `Ord.Lt` を「番号の小さいほうが先」にした解に移せる。逆に、固定した解は元の仕様の解でもある。だから解があるかどうかは同じ。固定した原子のクラスは lex-leader の対象から外す（固定と二重に絞ると、解を落とす）。ほかのクラスの lex-leader はそのまま使える（`Lt` は ほかのクラスの入れ替えで動かない）
- **unsat core は変えない**: 固定すると、順序の `invariant`（と `Lt` の型）が常に真になり、「`invariant` が必要か」が判定できなくなる（Round 17 で取り下げた理由）。そこで **充足不能になったときの core は、固定しない翻訳で解き直して求める**（固定した翻訳で判定したあと、`core` が要るときだけ。手順は固定なしのときとまったく同じなので、`must`・`may`・`minimal` も同じ）。証明書（`certify`）も、固定しない翻訳の CNF から作る。解が見つかる（反例・例が出る）ときは、固定した翻訳の解がそのまま答えになる
- **解の数**: `option symmetry = off` では固定しない（順序の付け方 n! 通りがそのまま数えられる）。有効のときは、順序が 1 通りに決まるので、`--next` の数え上げは lex-leader だけのときより少なくなりうる（同型な解を数えない）。出てくる反例・例では、順序は原子の番号の順になる（`first` が一番小さい番号の原子）
- 時相の `check`・`run`（`steps`）と、`--next`・短いトレースを探す再翻訳にも使う。`check inductive`・`check deadlock`・`unbounded steps` の翻訳・`testgen`・`trace`・`example` は、これまでどおり固定しない（固定で速くなる効果より、手を入れる範囲を小さくすることを選んだ）**[案]**
- 確かめ方: `tests/ordering_fix.rs` が、`util/ordering` を使う `.uso` すべてと、種を固定した乱数の仕様で、固定ありとなしの答えと core（`must`・`may`・`minimal`）が同じことを確かめる

## 16. 列（seq）（Round 16）

Alloy の `seq`（トレーサビリティの I06）です。**[案]** の扱いを含みます（`docs/decisions.md` には、確認が済んでから書く）。意味は Alloy 6 の言語仕様と、標準ライブラリ `util/sequniv` に合わせています（仕様から自分で書いたもので、Alloy のコードは持ち込んでいません）。

### 16.1 型と大きさ

```uso
sig Item {}
sig Box {
  items: seq Item,           // 列。添字は 0, 1, 2 …（0 から連続）
  var log: seq Item,         // var にもできる（すべての状態で 0 から連続）
}
fun f[]: seq Item { ... }    // 戻り値の型にも書ける
```

- `seq T` は「添字の整数から `T` への部分関数で、使われている添字が 0 から連続しているもの」。`T` は 1 項の集合（整数も可。`seq Int`）。多重度（`set` など）とは同時に書けない
- 中身は、フィールドの型が `SeqInts -> lone T`（`SeqInts` は添字の集合 `0 .. N-1`）で、持ち主ごとに「`i` が使われていれば `i-1` も使われている」という invariant が足される（unsat core には `invariant seq_Box_items` のように出る）。裸のフィールド名 `items` は `Box -> Int -> Item` の 3 項の関係
- **長さの上限は `N seq`**（`for 4 but 3 seq`、`for 5 seq`）。書かなければ `for N` の N（`for` もなければ 3）。整数のビット幅で表せる添字の数（`2^(bits-1)`。4 bits なら 8）を超えるときは、**書いていれば E0341**、書いていなければ（`for 12` の 12 など）黙ってその数で頭打ちにする。`exactly` は付けられない（E0310）。結果 JSON の `bounds.seq` に出る
- 添字は整数の原子なので、列を使うと宇宙に整数の原子が入る（警告 E0330 が付く）。添字は負にならない
- **`seq` を書ける場所**: フィールドの型、`fun` の戻り値の型、述語・関数・`action` の引数（Round 17）。**書けない場所（E0340）**: 量化子（`all s: seq T | …` は高階の量化）、`seq (A -> B)` のような 1 項でない要素。`seq` は予約語になった
- **引数の `seq`（Round 17）**: `pred p[s: seq T]`・`action load[q: Queue, s: seq T]`。型は `SeqInts -> lone T` の部分集合で、本体に「`s` が列である」制約（各添字に高々 1 つの要素、添字は 0 から連続）が連言で足される。`run p` は列を引数として探す。評価器は引数の列を、長さ 0 から添字の数までの全部の列から数え上げる（上限 20000。超えると未対応）。`fun` の引数の `seq` は型を決めるだけで、制約は足さない（呼び出す側の列は、すでに列）。Lean への書き出しは `Int -> T` の引数として書き出される。Alloy への書き出しでは、述語の引数は `seq T`、`run 述語` は Alloy の `run 述語名`。`action` の `seq` の引数は、Alloy では高階の量化になるので、書き出しで飛ばす

### 16.2 演算（Alloy の `util/sequniv`）

**確かめ方について**: 演算の定義は、Alloy の `util/sequniv` のコードを見ずに、名前と仕様の言葉から自分で書いた。端（いっぱいの列への `add`、範囲外の添字、`subseq` の `from < 0` など）の扱いは Alloy 本体で確かめられていない **[案]** で、範囲内の使い方は CI の `alloy-diff`（`alloy_trace/I06*.uso`）が Alloy 本体と突き合わせる。端で食い違いが出たら、Alloy に合わせるか、意味を変える理由を決定に書く。

名前を呼ぶだけで使える（`open` は要らない）。引数 `s` は添字が整数の 2 項の関係（`b.items`、演算の結果など）、`e` は 1 項の集合（整数も可）、`i`・`from`・`to` は整数。利用者が同じ名前の述語・関数・マクロ・フィールドを定義していたら、**そちらが優先**される（定義を書いたとおりに動く）。

| 書き方 | 意味 |
|---|---|
| `first[s]` / `last[s]` | 最初・最後の要素（空なら空） |
| `rest[s]` / `butlast[s]` | 最初・最後を除いた列（添字は詰める） |
| `elems[s]` / `inds[s]` | 要素の集合 / 使われている添字の集合 |
| `lastIdx[s]` | 最後の添字（空なら空） |
| `afterLastIdx[s]` | 次に使える添字。`0 .. N-1` のうち使われていない最小のもの。**いっぱいなら空** |
| `idxOf[s, e]` / `lastIdxOf[s, e]` / `indsOf[s, e]` | `e` が現れる最小の添字 / 最大の添字 / 添字の集合 |
| `isEmpty[s]` / `hasDups[s]` | 空か / 同じ要素が 2 回以上現れるか（`#elems[s] < #inds[s]`） |
| `add[s, e]` | 末尾に足す（`s + (afterLastIdx[s] -> e)`）。**いっぱいなら `s` のまま** |
| `setAt[s, i, e]` | 添字 `i` の要素を `e` にする。`i` が使われていなければ `s` のまま |
| `insert[s, i, e]` | 添字 `i` に `e` を入れて、あとを 1 つずつずらす。`i` は使われている添字か `afterLastIdx`。そうでなければ `s` のまま。いっぱいの列では、はみ出した最後の要素は落ちる |
| `delete[s, i]` | 添字 `i` を消して、あとを詰める。`i` が使われていなければ `s` のまま |
| `append[s, t]` | `s` のあとに `t` をつなぐ。いっぱいで入らない分は落ちる |
| `subseq[s, from, to]` | 添字が `from` 以上 `to` 以下の部分を、添字 0 から並べ直す。`from` が負なら空 |
| `at[s, i]`（uso800 の追加） | 添字 `i` の要素（Alloy の `s[i]`。uso800 には `[ ]` の結合がないので名前をつけた） |

- 添字や要素が範囲外のときの扱い（`setAt`・`insert`・`delete` が `s` のまま、など）と `subseq` の `from < 0` は、Alloy の定義が仕様から確かめられないので **[案]**。Alloy との差分テストは、範囲内だけを比べる
- 演算の引数の形が違えば E0340（「N 番目の引数には列が必要」など）、個数が違えば E0305。Alloy の整数の足し算 `add[a, b]` は列の `add[s, e]` に解決されるので、1 番目の引数が整数（整数のフィールドを含む）のときの E0340 の文は「整数の足し算は `plus[a, b]` と書きます」を添える（Round 111。B66。判定は変えない）
- 実装: 演算は uso800 の式で書いた定義（`typeck/seq.rs`）を、引数の型ごとに 1 つの関数（述語）にして呼ぶ。翻訳・評価・Lean は普通の関数として扱う。評価器の結果は、Rust で書いた別の実装との総当たり（`tests/seq_brute.rs`）で確かめている

### 16.3 整数との関係

- 添字の整数は、ほかの整数と同じく 2 の補数で、桁あふれの既定は「その解は満たさない」（Round 7）。演算の定義は、桁あふれしうる計算（`i + 1` など）を避け、`minus[k, 1]` のように既にある添字から逆に求める。そのため、**列の演算の結果が桁あふれで消えることはない**
- `afterLastIdx`・`add` は `0 .. N-1` の中だけで決まる（Alloy の `seq/Int` と同じ作りにした [案]）。`N = 2^(bits-1)`（添字が整数の最大値に届く）のコマンドは、Alloy 本体の扱いが仕様から確かめられないので、Alloy への書き出しでは差分テストから外す

### 16.4 見せ方・書き出し

- 結果 JSON: 列のフィールドの関係に `"seq": true`、`bounds.seq`（[counterexample-json.md](counterexample-json.md)）。CLI は `items  B0: [I0, I2]`（要素のない持ち主は `[]`）、`uso800 dot` は持ち主から要素への辺に `items[0]` のように添字を付け（添字の整数のノードは出さない）、ブラウザは表に `B0: [I0, I2]`、図に同じ辺を出す
- Lean: 構造体に長さの上限 `seqN : Nat` が入り、`SeqInts` は `0 ≤ i.toInt < m.seqN`。列の演算は普通の関数として書き出される。反例・例は `decide` で検算される
- Alloy（`alloy_export`）: `f: seq T` と `open util/sequniv`、演算は `first[s]` のまま、スコープは `N seq`。`seq` の invariant は書き出さない（Alloy の `seq` に含まれるため）。演算を使うと、名前が `util/sequniv` とぶつかる sig・フィールド・述語に `_` を足す
- `trace`（ログの検査）・`testgen`・部分ログ・並行のログ（Round 17 から。列のフィールドは（持ち主, 添字, 要素）の行、または短い形 `[持ち主, [要素, …]]`。引数の列は要素の並び。[conformance.md の 10 章](conformance.md)）
- **まだ使えない**: 列の引数を書いた部分ログ（E0390）。`example` の代入に列のフィールドは書けない（E0314。添字の整数は atom リテラルにならない）。代入しなければソルバーが決める

## 17. 無界の検査（Round 17）

トレースの長さに上限を置かずに、安全性（`always P`）を調べる。トレーサビリティの C05（Alloy の `for 1.. steps`）に当たる。方式は k-帰納法（Sheeran・Singh・Stålmarck 2000 の「単純な道」つきの k-induction）で、外部のモデル検査器（nuXmv など）は使わない。細部は **[案]** の扱い。

### 17.1 書き方

```
assert Mutex { always (all p, q: Proc | (p.st = Crit and q.st = Crit) implies p = q) }
check Mutex for 3 Proc, unbounded steps          // 全体の数なしでも、`for 3 but unbounded steps` でも同じ
```

- スコープに `unbounded steps` を書く。`for 3 but unbounded steps`・`for 3, unbounded steps`・`for 2 Proc, unbounded steps`・`for unbounded steps`（数なし）のどれも読める。`unbounded` は予約語にしない（`steps` が続くときだけ特別）。`N steps` と一緒に書いても、`N` は使わない（`bounds.steps` は `null`）
- CLI: `uso800 check 仕様 --unbounded` は、使える `check`（17.3 の安全性と、17.6 の活性）だけを無界にする（使えないものは、書いたとおりの有界の検査のまま）。`--max-k N` は k を増やす上限（1〜512、既定 64）
- 原子のスコープ（`3 Proc` など）は**有限のまま**。無界なのはトレースの長さだけで、「原子の数が何個でも」ではない。結果の `bounds.complete` は `false` のままにする
- Alloy の `for 1.. steps` の書き方は読めない（E0201）。Alloy への書き出し（`alloy_export`）は、無界の検査のコマンドを「比べない」で飛ばす（Alloy に同じ機能がない）

### 17.2 方式（k-帰納法）

状態は `var` のフィールド・`var sig` の値の組で、原子のスコープが有限なので、状態の数 `S` は有限（`S ≤ 2^(var の関係のセルの数)`）。構造（`var` でない sig・フィールド）は 1 つ選んで、トレース全体で同じにする。`k = 1, 2, …` の順に、2 つの問題を解く。

| 段階 | 道 | 課す制約 | 充足可能なら |
|---|---|---|---|
| `base_k` | 長さ `k` の道（最後の状態は自分に戻る） | 構造・`invariant`・`init`・遷移（action か stutter）・`¬always P` | 反例。`k` を小さい順に試すので、いちばん短いトレース |
| `step_k` | 長さ `k + 1` の**単純な道** `s0 … sk` | 構造・`invariant`（全状態）・`s0 … s(k-1)` で `P`・遷移は action を 1 つ実行（stutter は同じ状態を作るので除く）・どの 2 つの状態も違う（すべての `var` の値のどれかが違う）・`sk` で `¬P`。`init` は課さない | 決着せず。`k + 1` へ |

- `base_k` が充足可能なら反例（`status: violation`）。評価器で検算してから出す（`check` と同じ）
- `step_k` が充足不能なら、「どの長さのトレースでも成り立つ」（`status: ok`、`result.unbounded.verdict = "holds"`、`k` に決着した `k`）
- 正しさ: `P` が破れる到達可能な状態があるなら、`P` が破れるまでの最短の道 `s0 … sd` は単純で（同じ状態が 2 度あれば近道がある）、`s0 … s(d-1)` では `P` が成り立つ。`d ≥ k` なら、その末尾の `k + 1` 状態が `step_k` の解になる。だから `step_k` が充足不能なら `d < k` で、`base_k`（長さ `k` までの反例なし）がすでに調べている
- **必ず決着する（完全性）**: どの 2 つの状態も違う道は、状態の数 `S` より長くなれない。`k ≥ S` なら `step_k` は必ず充足不能になる（`base_k` が反例を出さなければ `holds`）。だから `max_k` が `S` 以上なら、必ずどちらかに決着する。`S` は大きくなりうるので、実際には `max_k`（既定 64）で止める。**決着せず**のときは、長さ `max_k` までのトレースに反例がないことだけが分かる（17.4）
- 遷移は `translate` と同じ（`invariant` も全状態）。stutter は `base` で許し（最後の状態が自分に戻る）、`step` では単純な道なので使わない。action がなければ遷移は自由（他のコマンドと同じ）
- 前提（構造・`invariant`・`init`）だけで矛盾していると、初期状態がないので `holds` は空振りになる。結果に `result.unbounded.vacuous: true` と警告 **E0331** を付ける

### 17.3 使える性質と、断るもの

使える（すべて満たすときだけ）:

- `check` の、表明が `always P` の形で、`P` が現在の状態だけを見る式（`'` も時相演算子 `always` `eventually` `after` `until` `releases` も過去の演算子も操作の発生 `a[args]`（21 章）も含まない。呼んだ述語・関数の中も同じ。`check inductive` と同じ条件）。`check 名前` でも `check { always P }` でもよい
- （Round 42）`P implies always Q` の形（最初の状態で `P` なら、その先ずっと `Q`）も、`P`・`Q` が現在の状態だけを見る式なら使える。base（反例の探索）は表明そのものを調べるので `P` が効き、帰納の step は `Q` だけを使う（`P` を落としても健全。step は「`Q` が `k` 状態続けば次も `Q`」を示すだけで、`P` は最初の状態の条件にすぎない）。結果の `method` は `"k-induction"` のまま。`always (P implies always Q)` や、含意の中の `always` に `'` がある形は使えない（`always (P implies Q)` に書き直せることが多い）
- 時相の仕様（`var` や action がある）
- `invariant` と `init` が現在の状態だけを見る（`'`・時相演算子・操作の発生がない）
- action の本体が 1 歩の関係（`'` は使えるが、時相演算子・過去の演算子は使えない）
- `option stutter = off` でないか、action がない。stutter がないと、行き止まりの状態から無限のトレースが続かないので、「到達できる」と「無限のトレースの反例になる」が食い違う（`check deadlock` が別にある）

使えないときは、これまでの「未対応」と同じ `status: unsupported`（診断 `E0390`）で、理由を日本語と英語で全部並べる。`run`・`test`・`example`・`check deadlock`・`check inductive` も断る。活性（`always eventually P` など）は Round 20 から使える（17.6）。`P` が時相演算子を含む入れ子の活性（`eventually (a until b)` など）は断る。

**活性（Round 20）**: 安全性の k-帰納法は「状態の性質が不変」を示す方式で、輪を要する性質は示せない。活性は別の方式（17.6）で扱う。

### 17.4 結果

`result.unbounded`（形は [counterexample-json.md](counterexample-json.md) の 7 章）:

| `verdict` | `status` | 意味 |
|---|---|---|
| `holds` | `ok` | 原子のスコープの中で、どんな長さのトレースでも成り立つ。`k` は決着した k |
| `violated` | `violation` | 反例（`result.trace`。いちばん短いもの。`k` はその状態の数。最後の状態が自分に戻る） |
| `undecided` | `resource_limit`（E0901） | k の上限（`max_k`）まで決着せず。長さ `max_k` までのトレースに反例がないことだけが分かる |

- `bounds.steps` は `null`、`bounds.steps_unbounded` は `true`（有界の検査の結果と区別する印）。`bounds.complete` は `false`
- 決着しなかった（`undecided`）のは、`P` が帰納的でなく、状態の数が大きいとき。`--max-k` を増やすか、`invariant` を足して `P` を強める。`check inductive` の CTI（`P` を満たすのに 1 歩で破れる状態の組）が、何を足せばよいかの手がかりになる
- CLI（遊び心あり）: `-u- どんなに長いトレースでも、嘘は見つかりません！（k = 6 で決着。Proc 3・C 1・unbounded steps のスコープで）`、`決着がつきませんでした（k = 64 まで試しました）`、反例のときは `0o0 嘘はっけん！ … は守られていません`（`スコープ: …・unbounded steps（原子の数は有界、トレースの長さは無制限の検査です。最短の反例は状態 7 個）`）。`--plain`: `反例なし: どの長さのトレースでも成り立つ（k = 6。スコープ: Proc 3, C 1, unbounded steps）`、`未決着: k = 64 まで。長さ 64 までのトレースでは反例なし、それより長いものは未確認`。スコープには `unbounded steps` と出す。「トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです」と必ず添える（2026-11-30: 実装に合わせて直した。以前は「範囲」と書いていた）
- `result.unbounded` のキーは `method`（`"k-induction"`・`"recurrence-diameter"`・`"k-liveness"`）・`verdict`・`k`（未決着は `null`）・`max_k`。前提だけで矛盾しているときは `vacuous: true` が付く
- `--certify`: `holds` のときは、`base_1 … base_k` と `step_k` の充足不能の CNF すべてを証明書の対象にする。「反例なし」の証明書と同じ形で、「単純な道の論法（17.2）が正しい」ことは検査器の外（信頼の根）
- unsat core は出さない（k ごとの問題の寄せ集めなので、1 つの原因にならない。`check deadlock` と同じ）

### 17.5 テスト

- `tests/unbounded/*.uso`: 答えの分かっている題材（4 ビットのカウンタが 16 状態目で破れる・8 状態の輪で `k = 6` で決着・相互排除・ガードのない相互排除・action のない仕様・前提だけで矛盾・断る場合）。有界の `10 steps` が見逃すものを無界が見つけること
- 突き合わせ: 種を固定した乱数の小さな仕様（旗・カウンタ・process、合わせて 340 個）で、無界の検査の答えが、状態の数より長い有界の検査（ラッソ）と一致すること（成り立つ/破れる、反例なら最短の長さまで）。対称性の除去の有効・無効でも同じ答え
- 反例は評価器で検算する（`verify_trace`）。`alloy_trace/C05.uso`

### 17.6 活性（Round 20）

`unbounded steps` を、安全性（`always P`）に加えて**活性**の表明にも使えるようにする。反例は、輪のあるトレース（ラッソ）で、公平性（18 章）を仮定するときは公平なものだけ。外部のモデル検査器（nuXmv・Electrod など）のコードは持ち込まず、論文の考え方から自分で実装した。細部は **[案]** の扱い。

#### 17.6.1 使える形

`P`・`Q` は現在の状態だけを見る式（`'` も時相演算子も過去の演算子も操作の発生も含まない。呼んだ述語・関数の中も同じ。17.3 の `always P` の `P` と同じ条件）。

| 表明 | 反例（公平なトレースで成り立つこと） | 監視 `m_t`（履歴だけで決まる） |
|---|---|---|
| `always eventually P` | ある時点から `not P` がずっと（`FG not P`） | `not P_t` |
| `eventually P` | 最初から `not P` がずっと（`G not P`） | `m_{t-1} and not P_t`（`m_{-1}` は真） |
| `always (P implies eventually Q)` | ある `P` の時点から `not Q` がずっと | `(m_{t-1} or P_t) and not Q_t`（`m_{-1}` は偽） |
| `eventually always P` | `not P` が無限に何度も（`GF not P`） | 常に真（証拠として `not P` を要る） |

反例は `FG m`（監視がずっと真）と、公平性の証拠（弱い公平性・強い公平性・`eventually always P` の `not P`）が輪で何度も起きること。`check 名前` でも `check { … }` でもよい。そのほかの条件は 17.3 と同じ（時相の仕様・`invariant` と `init` が現在の状態だけ・action の本体が 1 歩の関係・`option stutter = off` で action があるときは断る）。`check { always (P implies eventually always Q) }` など、上の表にない形と、`P` に時相演算子がある入れ子（`eventually (a until b)`）は、これまでどおり未対応（`E0390`）。CLI の `--unbounded` は、これらの活性にも効く。

#### 17.6.2 方式（輪つきの base と、再帰の直径による打ち切り）

`k = 1, 2, …` の順に、2 つの問題を解く。方式の名前は `recurrence-diameter`（Biere・Cimatti・Clarke・Zhu 1999 の BMC の完全性の閾値、Kroening・Strichman 2003 の再帰の直径）。

| 段階 | 道 | 課す制約 | 充足可能なら |
|---|---|---|---|
| `base_k` | 状態 `k` 個の**ラッソ**（輪の戻り先は自由） | 構造・`invariant`・`init`・遷移（action か stutter）・公平性の仮定（`fair action`。`option fairness = off` でなければ）・表明の否定 | 反例。`k` を小さい順に試すので、いちばん短い輪つきのトレース。評価器で検算してから出す（公平性も） |
| `path_{k+1}` | `init` から始まる状態 `k + 1` 個の道（遷移は stutter も許す） | 構造・`invariant`・`init`・遷移・**拡張した状態**（下）のどの 2 つも違う | 充足可能なら決着せず。`k + 1` へ |

- **拡張した状態** = `var` の値の組 + 監視のビット `m_t` + 公平性の段階 `cnt_t`。`cnt_t` は、輪で見つける証拠の列（弱い公平性の `not enabled or exec`、強い公平性の `exec`、`eventually always P` の `not P`。公平性の対象ごとに 1 つ）を、決まった順に 1 つずつ見つけるための数え方で、0 から始まり、証拠を見つけると次へ進み、最後の次は 0 に戻る。強い公平性は「輪でずっと `enabled` が偽」でもよいので、そのどちらかをトレース全体で変わらない入力 `g`（対象ごと。`g` が真なら「ずっと `enabled` が偽」で証拠を省く）として推測する。`path` では `g` は自由な入力で、どの `g` でも道を探せる
- `base_k` が充足可能なら反例（`status: violation`、`result.unbounded.verdict = "violated"`、`k` は反例の状態の数）。`path_{k+1}` が充足不能なら、`base_1 … base_k` がすべて充足不能のとき「成り立つ」（`status: ok`、`verdict = "holds"`、決着した `k`）
- 前提だけで矛盾していて初期状態がないとき（`path_2` がすぐ充足不能）は、17.2 と同じく `vacuous: true` と警告 `E0331` を付ける
- 状態の数は有限なので、道は必ず途切れる。`k` が拡張した状態の道の最大の長さ（`D`）に届けば、必ず決着する。届かなければ**決着せず**（`resource_limit`・`E0901`・`verdict = "undecided"`）。`D` は状態の数の指数になりうるので、実際には `max_k`（既定 64、`--max-k`）で止める

**健全性（「成り立つ」と言ったら本当に成り立つ）**: 反例があるなら、反例は輪つきのトレースの形（有限の状態の数なので、公平な無限のトレースがあれば、輪つきの公平なものもある）。公平な反例のうち、拡張した状態の上で「`init` から最短の道で輪に入り、輪は証拠を 1 周する最短の閉路」を取ると、道・輪に出てくる拡張した状態はすべて違う（`init` からの最短の道の途中は輪の外、輪は最短の閉路なので）。したがって、これは `init` から始まる「どの 2 つも違う道」で、その状態の数は `D` 以下。`path_{k+1}` が充足不能なら `D ≤ k`、つまり反例があれば、状態 `k` 個以下のラッソの反例が（`base_1 … base_k` のどれかで）見つかるはずで、見つからなければ反例はない。`g` の推測が正しいこと（公平な反例は、強い公平性の対象ごとに「ずっと `enabled` が偽」か「`exec` が何度も」のどちらかを満たす）も、この論法の一部。`base` は有界の検査と同じ翻訳（`translate`）を使うので、反例の意味は有界の `check` と同じ。反例は評価器でも検算する。

**完全性**: 17.2（安全性）と同じく「`max_k` が `D` 以上なら必ず決着する」で、`max_k` で止めたら「決着せず」。反例があるなら、`D` に関わらず、反例の状態の数の `k` で必ず見つかる（`max_k` がそれ以上なら）。「成り立つ」と言えるのは `D` まで調べたときだけで、`D` が大きい仕様（独立に動く process が多い、など）では、成り立つ活性が決着しないことがある。安全性の k-帰納法のような「不変条件を強めて小さい `k` で決着する」手がなく、決着しないときは `--max-k` を増やすか、範囲（原子の数）を小さくするしかない。これは**この方式の弱点**で、決着の速さを狙うなら k-liveness（Claessen・Sörensson 2012）を、`--liveness k-liveness` で**追加で**使える（Round 25。17.6.5）。

**公平性との組み合わせ**: 公平性（`fair action`）は仮定として使う。`base` は輪の上の公平性の条件（18.2。`translate` と同じ翻訳）を課し、`path` は拡張した状態の `cnt` と `g` で、同じ条件を「輪で証拠が見つかる」形で数える。公平性がなければ `cnt` はなく、`always eventually P` などの反例は、ふつうの「`init` から始まる単純なラッソ」になる。`option fairness = off` では公平性を使わない。公平性の仮定は結果の `bounds.fairness` に出る。**E0423（公平性を使わない警告）は、安全性の `unbounded steps` だけ**に付く（活性では公平性を使うので付かない）。

**k-liveness と liveness-to-safety を使わなかった理由**（[案]）:
- liveness-to-safety（Biere・Artho・Schuppan 2002）は、状態を 1 組複製して輪を見つける安全性に直し、k-帰納法に渡す。複製した状態と輪の記録のぶん、状態の数が 2 乗になり、輪を閉じる性質は局所的に確かめられないので、帰納法の深さが再帰の直径まで要る。この回の方式（輪つきの base と直径）と同じ弱点を、より大きい状態の上で持つ
- k-liveness（Claessen・Sörensson 2012）は、「`not P` の状態を通る回数」を数えて、その上限 `k` を増やしながら安全性の検査に帰着する。決着は速くなりうるが、数える変数が状態に入り、帰納法の初期値が自由だと数えた値の整合を取れず（`k` ごとに別の問題で、安全性の部分も帰納的でないと決着しない）、強い公平性は推測の組み合わせが要る。この回は、健全性を最優先して、論法が短く、有界の検査と同じ翻訳を使える方式にした。k-liveness は Round 25 で、既定を変えずに、opt-in の追加の方式として足した（17.6.5）

#### 17.6.3 結果

17.4 と同じ形。`result.unbounded.method` は、`"recurrence-diameter"`（安全性は `"k-induction"`。既定の方式が `auto`〔17.6.6。Round 45〕になってからは、k-liveness で示したときは `"k-liveness"`）。`k` は、`holds` なら決着した `k`（`base_k` までと、状態 `k + 1` 個の道がないこと）、`violated` なら反例の状態の数（いちばん短い）。反例の `result.trace` は輪つきのトレースで、`loop_to` は輪の戻り先（17.4 の安全性と違って、最後の状態とは限らない）。公平性を仮定したときは `bounds.fairness` を出し、評価器が公平性も確かめる。`bounds.steps` は `null`、`bounds.steps_unbounded` は `true`、`bounds.complete` は `false`（原子のスコープは有限のまま。これも 17.4 と同じ）。

CLI（遊び心あり）は 17.4 と同じ言い方で、方式の名前を添える。`--plain` の `決着せず` には、直径まで調べると決着することを書く。

#### 17.6.4 テスト

- `tests/liveness/*.uso`: 答えの分かっている題材（公平性なしでは破れ、公平性ありでは成り立つ旗の仕様・片方だけ動き続ける反例・弱い公平性だけでは破れ、強い公平性なら成り立つ仕様・4 ビットのカウンタが 12 で止まり、13 状態の輪でしか破れない `always eventually`（有界の `12 steps` は見逃し、`13 steps` は見つける）・3 ビットのカウンタが回り続けて成り立つ活性・`always (P implies eventually Q)`・`eventually always P`・安全性の k-帰納法がそのまま使えること）
- 突き合わせ: 種を固定した乱数の小さな仕様（旗 2〜4 個・process 1〜2 個、`fair`・`strong fair`・`fair any`・公平性なし・`option fairness = off`、4 つの形の性質。合わせて 260 個）で、無界の検査の答えが、十分長い有界の検査（ラッソ。拡張した状態の数の（公平性の証拠の数 + 2）倍の steps）と一致する（成り立つ/破れる、反例なら最短の長さまで）。対称性の除去の有効・無効でも同じ答え（k も同じ）
- 反例は評価器で検算する（`verify_trace`。公平性も）。`alloy_trace/C05.uso` と `docs/traceability.html` の C05 は安全性の無界の検査のまま（活性は X 系の追加機能）

#### 17.6.5 k-liveness（Round 25。opt-in・追加の方式。[案]）

再帰の直径（17.6.2）は、`init` から始まる「どの状態も違う道」の最大の長さ `D` まで調べないと「成り立つ」と言えない。反例に関係のない状態（独立に動く旗・process）が多いと `D` が状態の数に近づき、成り立つ活性が決着しない。k-liveness は「反例の条件が続く間に、公平性の証拠が何周できるか」の上限を示すことで、`D` に届く前に決着できる場合がある。k-liveness は、既定の方式 `auto`（17.6.6）の 1 段目として使われる。単独で使うときは `--liveness k-liveness`。

**使い方**: `uso800 check 仕様 --unbounded --liveness k-liveness`（再帰の直径だけで調べるときは `--liveness recurrence-diameter`。既定は `auto`）。ファイルに `unbounded steps` と書いたコマンドにも効く。`--max-k` は k の上限で、k-liveness の上限も同じ。安全性（`always P`）には何もしない（k-帰納法のまま）。MCP の `check` ツールは `--unbounded`・`--max-k` と同じく、この選択を持たない（既定の方式 `auto` で回る。r25-003。Round 45 で既定が `auto` になった）。

**方式**: 17.6.2 と同じ `k = 1, 2, …` の繰り返しの中で、各 `k` に、再帰の直径の 2 つの問題（輪つきの `base_k` と `path_{k+1}`）に**続けて**、次を解く。

1. 輪つきの `base_k`: 反例（公平な輪つきのトレース）があれば、ここから出る。**反例は、いつもこの探索から**（k-liveness 側は反例を作らない）。評価器で検算する（公平性も）ので、反例の形も、いちばん短い長さも、既定と同じ
2. `path_{k+1}` が充足不能なら、再帰の直径で「成り立つ」（17.6.2）
3. そうでなければ k-liveness を試す。輪の回数の上限 `K = k - 1`、帰納法の深さ `d = k` で、安全性の問題「輪が `K + 1` 回起きた状態に届かない」を 2 つ解く。
   - **拡張した状態の系**: `var` の値 + 監視 `m`（17.6.1 の表）+ `armed` + 証拠の段階 + 輪の回数 `r`（0〜`K + 1` の温度計）。`armed` は「ここから先は `m` がずっと真」と推測した印で、1 度立ったら立ったまま、立っている間は全状態で `m` を課す。証拠の段階は 17.6.2 の `cnt` と同じ数え方（弱い公平性は `not enabled or exec`、強い公平性は `exec`、`eventually always P` は `not P`）だが、`armed` の間だけ進み、**決めた順序**の最後の証拠を見つけて段階が 0 に戻ると、輪が 1 回。`r` はその回数を `K + 1` で打ち止めに数える
   - **強い公平性**の推測 `g`（対象ごと。真なら「`armed` の間、`enabled` がずっと偽」で、証拠は常にあるものとして、`armed` の全状態で `not enabled` を課す。偽なら証拠は `exec` だけ）は、**すべての組み合わせを 1 つずつ**調べる（`2^s` 通り。`s` は強い公平性の対象の数）。すべての組み合わせで示せたときだけ「成り立つ」
   - **証拠の順序**: 最後に数える証拠を 1 つずつ選び直して（回して）試す。どれか 1 つで示せればよい（組み合わせごとに別の順序でもよい）。どの順序でも、反例の輪は証拠を何周でもする
   - `base`（`init` から始まる状態 `d` 個の道。`init`・`invariant`・遷移を課し、`r` は 0 から）が「`K + 1` 回に届かない」、`step`（`init` を課さない、**どの拡張した状態も違う**状態 `d + 1` 個の道。`r` と段階は自由。最初の `d` 状態で「`K + 1` 回に届かない」、最後の状態で届く）が充足不能なら、`K` で示せた
   - 示せた `K`・`d`・`g` の組み合わせの数を、結果に書く（下）。どの `(K, d)` でも示せなければ、次の `k` へ

**健全性（短く）**: 「成り立たない」ならば反例（公平な輪つきの実行）があり、その実行では、ある時点から `m` がずっと真で（`armed` をその時点に立てる）、公平性の証拠が（強い公平性は、`g` を実行に合わせて選んで）何周でも起きる。したがって `init` から始まる拡張した状態の系に、どんな `K` でも `r` が `K + 1` に届く道がある（反例の実行の、`armed` を立てた時点からの周回を数える）。`base` と `step` が充足不能なら、k-帰納法（17.2 と同じ論法: `init` から `r = K + 1` に届く最短の道は、拡張した状態がどれも違うので、長さが `d` 以上なら、その末尾の `d + 1` 状態が `step` の解になる。`step` の制約は、`base` の系の制約と同じか、それより緩い）で、系に `r = K + 1` に届く道はない。矛盾なので反例はない。`step` の最初の状態は、`r`・段階・`armed`・`m` を自由にした（到達できない値も許す）ので、問題が緩くなって決着しにくくなるだけで、健全性は保たれる。対称性の除去は、証拠の並び順が原子の入れ替えで変わるので、この 2 つの問題では使わない

**完全性**: `K` を増やしても、`step` の自由な最初の状態（到達できない `r`・段階）が邪魔をして、再帰の直径より遅くなることもある（このとき `holds` は再帰の直径で決着する。方式は両方を同じ `k` の中で試すので、k-liveness を頼んでも、`holds` の `k` は既定より大きくならない）。k-liveness が効くのは、**反例の条件が続く間は、公平な操作の証拠が出せない**形（例: 公平な操作を実行すると、反例の条件が崩れる。`eventually done` で、公平な `go` が `done` を立てる）で、証拠のない旗・process が多いとき。そのときは `K = 0`・`d = 1`（`k = 1`）で決着する。反例のあるとき・`max_k` に届いたときは、既定と同じ（決着しないときは `undecided`、`status: resource_limit`、終了コード 3）

**断るもの**: 強い公平性の対象（`strong fair action` の引数の組ごと）が **4 個**を超える仕様（`g` の組み合わせが `2^s` なので）。`status: unsupported`・診断 `E0390`、理由に「`--liveness recurrence-diameter` を使うか範囲を小さくする」を書く。弱い公平性・公平性なし・`fair any`・`strong fair any`（1 つの対象）・`option fairness = off` は断らない。安全性には効かない（断りもしない）。[案]: 上限 4 は経験で決めた（`g` の組み合わせを並べる実装の都合）。ほかの形（17.6.1 の表にない活性）は、これまでどおり未対応（`E0390`）

**結果**（`result.unbounded`。[counterexample-json.md の 12 章](counterexample-json.md)）: `method` は**決着をつけた方式**で、k-liveness で示したときだけ `"k-liveness"`（`k_liveness` に `rounds`（`K`）・`depth`（`d`）・`guesses`（`g` の組み合わせの数）を書く）。反例（輪つきの base）と、再帰の直径で決着したものは `"recurrence-diameter"` のまま。どちらも決着しなかったときは `"k-liveness"`。頼んだことは `requested_k_liveness: true` で分かる。`bounds.steps_unbounded`・`bounds.complete`・`bounds.fairness` は 17.6.3 と同じ。CLI（遊び心あり）は、示したときに「公平性の証拠が 1 周する回数は `K` 回を超えない」と書く。`--certify` は、`base` と `step` の CNF を集めるだけで、再帰の直径と同じ手順（k-帰納法の論法が正しいことは検査器の外）。

**テスト**: `crates/uso800-core/tests/k_liveness/*.uso`（独立に反転する旗が 4 つあって `max-k: 8` では再帰の直径が決着しない仕様 3 つ: 公平な `go` が `done` を立てる・公平な操作が 2 つあって順序を回すと示せる・強い公平性の `go`。反例のある仕様は、どちらの方式でも同じ反例）。既存の `tests/liveness/*.uso` 25 コマンドは、k-liveness を頼んでも答えも方式も `k` も同じ（食い違いなし）。乱数の仕様（旗・process、公平性あり・なし・`option fairness = off`、合計 310 個、対称性の除去の有効・無効で 620 回）で、k-liveness を頼んだ答えが、十分長い有界の検査（ラッソ）と矛盾しない（成り立つと言ったら有界でも反例なし。反例なら最短の長さまで同じ）。種を変えた追加の旗の仕様 2125 個（4250 回）でも食い違いなし（`USO800_KL_EXTRA=1500 USO800_KL_SEED=…`）。

#### 17.6.6 自動の方式 `--liveness auto`（Round 35。Round 45 から既定。[決定]（2026-12-03、ユーザーがおすすめを選んだ））

再帰の直径（17.6.2）は、状態が多いと 1 回の求解が極端に重くなる。独立に動く `lone` の `var` が 5 つ（状態 32 通り）の仕様で、k が 40 を超えたあたりから急に遅くなり（k = 38 で累計 1.6 秒、44 で 8 秒、48 で 50 秒）、既定の `--max-k`（64）には届かない。「長さ k+1 の、状態がどれも違う道がない」を示す問題が、鳩の巣原理に似た形だからである。`--max-k` に届く前の 1 回の求解が重いので、`undecided` にもならず、止まって見える（docs/bugs.md の B23）。同じ仕様を k-liveness は k = 1 で示す。

**使い方**: `uso800 check 仕様 --unbounded`（`--liveness auto` が既定。Round 45 で、`recurrence-diameter` から変えた）。`unbounded steps` と書いたコマンドにも効く。再帰の直径だけで調べたいときは `--liveness recurrence-diameter`。安全性（`always P`）には何もしない（k-帰納法のまま）。

**方式**: 2 段で解く。上限は時間でなく k という決定的な量なので、同じ入力には同じ結果になる。

1. 1 段目: `--liveness k-liveness`（17.6.5）を、k の上限 `min(max_k, 8)` で解く。決着（成り立つ・反例）すれば、それが答え。強い公平性の対象が 4 個を超える仕様（17.6.5 の「断るもの」）は、ここで断らずに 2 段目へ進む
2. 2 段目: 決着しなければ、再帰の直径（17.6.2）を、`max_k` までの最初から解く。1 段目の求解は引き継がない

どちらも健全なので、答え（成り立つ・反例の有無と、いちばん短い反例の長さ）は方式で変わらない。1 段目の上限（8）は、1 段目の費用の上限として決めた（k ≤ 8 までは、状態が 32 通りの仕様で、再帰の直径も含めて累計 0.02 秒未満）。既存の題材（`tests/k_liveness/` の 8 コマンド）で k-liveness が示すのに要る k は、どれも 1 だった。k が 8 を超えて要る仕様は、2 段目に回る（k-liveness は、`max_k` まで試した結果が決着しないときと同じ）。2 段目が重いこと（k-liveness でも示せず、直径も状態の数に近づく）は直らない。

**結果**: `result.unbounded.method` は、決着をつけた方式（k-liveness で示せば `"k-liveness"`、反例と再帰の直径で決着したものは `"recurrence-diameter"`、どちらも決着しなければ `"k-liveness"` で `undecided`）。`requested_k_liveness` は `true`（k-liveness を試したので）。新しい項目は足さない。

**注意**: `--liveness recurrence-diameter` を選んで `max_k` まで決着しなかったとき、`resource_limit` のメッセージ（CLI の出力にも）に、`--liveness auto` を勧める一文が付く（既定の `auto` では付かない）。「1 回の求解が重い」ことを時間で見分けて勧めると、同じ入力に同じ結果にならないので、**決着しなかったときだけ**勧める（決定的）。止まって見える場合は、`--timeout SEC`（`status: timeout`）で止められる。

**[決定]（2026-12-03、ユーザーがおすすめを選んだ） 既定を `auto` にする**（r35-001。Round 45）:
- 何の話か: 活性の無界の検査の既定の方式を、`recurrence-diameter`（r20-001・r25-003 の [決定]）から `auto` に変えた
- よい点: 状態が多い仕様で止まって見えることがなくなる。答えは変わらない。決着する仕様は、k-liveness が示せるものが増える
- 気になる点: k-liveness が示せないが直径は軽い仕様で、1 段目（k ≤ 8）の分だけ時間が増える（1 段目は小さい k なので、測った範囲では目に見えない）。結果 JSON の `method` が `"k-liveness"` になる仕様が増える。反例の形・長さは変わらない
- 変えたこと: 判定（成り立つ・反例の有無・いちばん短い反例の長さ）は変わらない。変わるのは `result.unbounded.method`・説明と、これまで `max_k` で決着しなかった仕様のいくつかが決着するようになること（`--max-k` で届かなかった活性が、k-liveness で示せる場合）。MCP の `check` は活性の方式を選べないので、既定の `auto` で回る

## 18. 公平性（Round 17）

action に「公平性」を付ける。トレースのうち、公平性の仮定を満たすものだけを調べる。トレーサビリティの X04。意味は TLA+ の弱い公平性 `WF(A)`・強い公平性 `SF(A)` と同じ考え方（[research/03-temporal.md](../research/03-temporal.md) の 4〜5 章）で、コードは参考にせず、ラッソの上の式として自分で実装した。細部は **[案]** の扱い。

### 18.1 書き方

```uso
fair action pay[o: Order] { ... }               // 弱い公平性（引数の組ごと）
strong fair action ship[o: Order] { ... }       // 強い公平性（引数の組ごと）
fair any action serve[p: Proc] { ... }          // 弱い公平性（操作全体）
strong fair any action serve[p: Proc] { ... }   // 強い公平性（操作全体）
option fairness = off                           // 公平性の仮定をすべて外す（既定は on）
```

- `fair`・`strong`・`any` は予約語にしない。`fair action`・`fair any action`・`strong fair …` の形のときだけ特別に読む（`sig fair {}` のような名前は今までどおり使える）
- 公平性は **action の宣言に付けた性質**で、仕様全体（TLA+ の `Spec == Init ∧ □[Next] ∧ WF…`）に効く。`check`・`run` のどちらも、時相のコマンドはすべて公平なトレースだけを調べる。仕様の書き方（文法）としては、コマンドごとに外す書き方は入れない（比べたいときは `option fairness = off`）。**例外は、実行ごとの切り替え**: CLI の `--no-fairness`（`check`・`run`。`test` には付けない）と MCP の `check` の `no_fairness: true` は、その実行だけ公平性の仮定を外す（`option fairness = off` と同じ効き目。仕様ファイルも文法も変わらない）。外したコマンドは、結果の `bounds.fairness` が出ず、公平性を仮定しない結果になる（[決定]（2026-12-03、ユーザーがおすすめを選んだ）。r42-002。Round 45）
- **粒度**: 既定は引数の組ごと。`fair action pay[o: Order]` は「`all o | WF(pay[o])`」で、注文ごとに公平（どの注文にもいつか順番が回る）。`any` を付けると操作全体で 1 つの `WF(∃o. pay[o])` になり、誰かに順番が回ればよい（片方の注文だけが動き続けてもよい）。引数のない操作では同じ意味
- 引数の組ごとにできるのは、引数がすべて `one`（既定）のとき。`set`・`lone`・`some` の引数がある操作は `fair any` だけ使える
- **性能（Round 64）**: 引数の組ごとは、組の数だけ公平性の条件（`always eventually …`）を課す。整数の引数（`v: Int`）は組が 2^bits 個あり、条件が「引数の範囲に入る」などで偽になる組は畳まれるが、残る組ごとに別々の条件が付く。**回路・CNF の大きさは `fair any` とほぼ同じ**（ある事例の `fair-arg-action-slow.uso`: 14.7k 変数・133k 節 に対し `fair any` 14.3k・131.6k）で、増えるのは求解の時間（release 12 秒 対 2.2 秒）。意味が違う（組ごとは「どの値にも順番が回る」、`fair any` は「どれかに回る」）ので、符号化では縮めない。組が 8 個以上の整数の引数で警告 E0424（`fair any action` を案内）
- 公平にできないとき（E0422）: 本体に時相演算子・過去の演算子がある（公平性は 1 歩の遷移の関係にだけ付けられる）、引数の組ごとなのに `one` でない引数がある

### 18.2 意味

ラッソの輪（戻り先から最後の状態まで）を使う。`enabled(A)` は、その状態で A の引数つきの**ガード**が成り立つこと（`check deadlock` の「実行できる」と同じ定義。本体の連言のうち `'`・時相演算子を含まないもの）。`exec(A)` は、その状態から次の状態への遷移が A の本体とフレームを満たすこと。

| 公平性 | 条件（輪の上で） |
|---|---|
| 弱い | `always eventually (not enabled(A) or exec(A))`（輪のどこかで「実行できない」か「実行した」） |
| 強い | `(always eventually enabled(A)) implies (always eventually exec(A))`（輪のどこかで実行できるなら、輪のどこかで実行した） |

- 引数の組ごとは、組ごとに上の条件を課す（`enabled`・`exec` は引数を固定した式。引数が範囲 `Order` などに入っているかも状態ごとに見る）。操作全体（`any`）は、引数を存在量化した `enabled`・`exec`
- 近似はしない。輪は有限の位置の列なので、`always eventually P` は「輪の中のどこかの状態で P」、含意は否定と選言で表す。SAT の翻訳と、評価器の別実装の両方があり、突き合わせている（18.5）
- `exec(A)` は A の遷移か、A の本体とフレームを満たすだけの遷移（何も変わらなくても）。stutter や別の操作の遷移は数えない。ただし 1 つの遷移が複数の操作を満たすときは、どれの実行とも数える
- **`enabled` はガードで決める**（[案]）。ガードは成り立つのに、本体が（`'` の条件などで）矛盾して実行できない操作を公平にすると、いつも「実行できる」のに実行されないので、公平なトレースが 1 つもなくなる（どの検査も空振りになる）。TLA+ の `ENABLED` は本体も見るが、それを SAT の否定の中で正確に表すには量化の入れ子が要るので、`check deadlock` と同じ定義にした。空振りのときは警告 E0331 が付く（原因に「公平性の仮定」が出る）
- stuttering が許されている（既定）と、公平でない無限の stutter は公平性が排除する（操作が実行できるのに動かない輪は反例にならない）。`option stutter = off` と組み合わせてもよい

### 18.3 どのコマンドに効くか

| コマンド | 公平性 |
|---|---|
| 時相の `check`・`run`（`N steps`） | 効く。反例・例のトレースが公平。結果 JSON の `bounds.fairness` に仮定を出す |
| `check deadlock` | 効かない（有限の道。行き止まりは公平性と関係ない） |
| `check inductive`・`example`・静的なコマンド | 効かない（トレースの輪を使わない） |
| `unbounded steps`（安全性 `always P`） | **使わない**（安全性だけを調べるため。反例は到達できる状態の列で、輪が公平とは限らない）。警告 E0423 を付ける（[案]。断らずに、公平性を無視して調べる） |
| `unbounded steps`（活性。Round 20） | **効く**（17.6。反例は公平な輪つきのトレース。E0423 は付かない） |
| `uso800 trace`・`testgen`・部分ログ | 効かない（実装のログ・テストの生成は、実装が公平かを問わない） |

### 18.4 結果・書き出し

- 結果 JSON: `bounds.fairness`（`[{ action, kind: "weak"|"strong", per: "argument"|"action" }]`。公平性を仮定したコマンドだけ。[counterexample-json.md](counterexample-json.md) の 8 章）。反例のトレースは評価器で検算し、評価器が公平性の条件も直接確かめる。unsat core に `kind: "fairness"`（公平性の仮定）が出る
- CLI: `公平性を仮定しています（公平なトレースだけを調べました）: pay（弱い・引数の組ごと）`（`--plain` は `公平性を仮定: …`）
- Alloy への書き出し（`alloy_export`）: ガードを `pred en_NAME[引数]`、公平性を `fact fair_NAME { all 引数: univ | always eventually (not (範囲 and en_NAME[..]) or (範囲 and act_NAME[..])) }`（強いは `(always eventually 実行できる) implies (always eventually 実行する)`、`any` は引数を `some` で束ねる）として書き、Alloy 6.2.0 本体と答えを突き合わせる（`scripts/alloy-diff.mjs` の `fair`・`existing`）
- Lean への書き出し: **Round 20 で書き出せるようにした**（[lean4.md](lean4.md) の 18.3 節）。公平性の仮定 `fairness`（輪の上の `always eventually …`）を `facts` の最後の連言にするので、時相の `check`・`run` の反例・例は公平なトレースだけになり、定理の文も公平性を前提に持つ。「有効」は操作のガード、「実行」は本体とフレームを満たす遷移（`fairness_gate` と同じ）。引数の組ごとの公平性で引数が原子でない操作だけ E0613 のまま（`fair any` か `option fairness = off` で書き出せる）

### 18.5 テスト

- `tests/fairness/*.uso`: 公平性ありとなし（`option fairness = off`）の結果の期待（先頭の `// expect:`・`// expect-off:`）。2 つのプロセスが 1 度ずつ動く題材（公平でないと片方が動かない反例が出る）、引数の組ごと（全員）と操作全体（誰か）の違い、弱い公平性では反例が残り強い公平性では消える扉、ガードは成り立つのに本体が矛盾する操作（空振り）。「反例なし」が空振りでないことと、公平性なしで出た反例が評価器に公平性で断られることも確かめる
- 総当たりとの突き合わせ（`tests/fairness.rs`）: 自由な入力（`var` の関係・戻り先）のすべての割り当てで、回路の根の値と評価器（公平性を含む）の判定が一致し、SAT の答えが一致する。弱い・強い・引数の組ごと・操作全体・引数なし・`var sig` の引数・`set` の引数（`fair any`）。種を固定した乱数の小さな仕様（200 個）
- `alloy_trace/X04.uso`・`X04_strong.uso`: トレーサビリティ。Alloy 6.2.0 との突き合わせは `scripts/alloy-diff.mjs fair`（時相の乱数の仕様の操作に公平性をランダムに付ける）

## 19. 性質の関係とテストのまとめ（Round 19）

Forge のテストの書き方（`assert … is sufficient for …`・`test suite for …`・`is checked`）を、uso800 の「嘘を見つける型」として入れた（調査は `docs/research/12-forge.md` の F1・F5、`14-quint.md` の B4）。細部は **[案]**。新しいソルバーの仕組みはなく、既存の `check`・`run` と同じ翻訳で解く（コード・文書の写しはなく、考え方だけを自分で実装した）。

### 19.1 `assert P is … Q`

```uso
pred Some    { some A }
pred HasEdge { some x }

assert HasEdge is sufficient for Some                   // HasEdge ならば Some
assert Some    is necessary for HasEdge                 // HasEdge ならば Some（Some は HasEdge の必要条件）
assert Some    is consistent with HasEdge               // Some と HasEdge が同時に成り立つ解がある
assert HasEdge is inconsistent with Empty               // 同時に成り立つ解がない
assert named: { some A } is sufficient for { all a: A | some a.x } for 3 but 4 steps
```

```
relAssert = "assert" [ name ":" ] expr "is" ( "sufficient" "for" | "necessary" "for"
                                           | "consistent" "with" | "inconsistent" "with" ) expr [ scope ] ;
```

- P と Q は**論理式なら何でもよい**（[案]。Forge は右辺が述語名だけ）。述語の名前（引数なしなら `Some`、引数つきは `all o: Order | paid[o]` のように量化する）・`{ … }`・括弧・時相の式が書ける。`assert 名前 { … }`（`check` で使う表明）とは、名前の次が `{` かどうかで区別する
- `scope` は `check`・`run` と同じ（`for 3 but 5 steps`・`exactly`・`inst 名前` など）。時相の仕様でも動く。`unbounded steps` は構文では書けるが、`test` では使えない（そのテストは「決着しませんでした」のスキップになり、診断 E0390 が付く。2026-11-30: 以前は「`unbounded steps` 以外のすべて」と書いていた）
- 意味（`expect` は `test expect` と同じ語）:

| 書き方 | 展開（解くもの） | 通る条件 | 通らないとき |
|---|---|---|---|
| `P is sufficient for Q` | `P implies Q` を `is theorem`（`check` と同じ） | 範囲内で反例なし（`holds`） | P を満たすのに Q を満たさない解（`counterexample`。`failed: "q"`） |
| `P is necessary for Q` | `Q implies P` を `is theorem` | 範囲内で反例なし（`holds`） | Q を満たすのに P を満たさない解（`counterexample`。`failed: "p"`） |
| `P is consistent with Q` | `P and Q` を `is sat` | 同時に成り立つ解がある（`consistent`。例を返す） | 同時には成り立たない（`vacuous`。空振り。unsat core が原因） |
| `P is inconsistent with Q` | `P and Q` を `is unsat` | 同時に成り立たない（`inconsistent`） | 同時に成り立つ例がある（`consistent`。例を返す） |

- **空振りの診断**（警告 `E0352`）: `consistent` が通らないとき、P だけ・Q だけで成り立つ解があるかを調べて結果に `p_satisfiable`・`q_satisfiable` を付け、成り立たない側に警告を出す（「P だけでも成り立たない」「どちらも単独では成り立つが同時には成り立たない」を区別できる）。`sufficient` が通ったとき P が、`necessary` が通ったとき Q が成り立たない（自明に成り立っているだけ）場合も同じ警告
- ラベルを省くと、P と Q がどちらも名前だけなら `P is sufficient for Q`、それ以外は `assert_N`（`N` は関係のテストの通し番号）が名前になる
- 「どこまで調べたか」は `test expect` と同じく `bounds` に出る。`sufficient`・`necessary` の `holds` は**有界の範囲内**の結果（反例が見つからなかっただけ）
- 実行は `uso800 test`・MCP の `test` ツール（`run`・`check` のコマンド一覧には出ない）

### 19.2 `test suite for 述語 { … }`

```uso
test suite for canRead {
  assert { all u: User, d: Doc | canRead[u, d] } is sufficient for { all u: User, d: Doc | hasPerm[u, d] }
  example staffCanRead is { canRead[`U0, `D0] } for { … }
  test expect { t1: { some u: User, d: Doc | canRead[u, d] } for 3 is sat }
}
```

- 引数つきの述語は、`assert P is … Q` の P・Q に名前だけでは書けない（E0305。19.1）。上の例のように量化して呼ぶ（2026-11-30: 例が名前だけだったのを直した）
- 中に置けるのは `example`・`assert P is … Q`・`test expect { … }` だけ（旧形の `assert 名前 { … }` と入れ子の `test suite` は E0201）。述語名が未知なら E0303
- 結果は通常のテストと同じに並び、各件に `suite`（述語の名前）が付く。まとめ（`suites`: 述語ごとの合格・不合格・おやすみの数と名前）も出る
- **警告 `E0350`**: スイートの述語が本体（`assert` なら P・Q のどちらか）に出てこないテスト・`example`（Forge の考え方。別の述語のテストを置いたかもしれない）。出てくるかは直接の呼び出しで見る（ほかの述語を経由した呼び出しは数えない）
- 開いたモジュールの中のスイートは、`check`・`run`・テストと同じく捨てる

### 19.3 `is checked`（`is theorem` の別名）

`test expect { t: { … } for 3 is checked }` は `is theorem` と同じ意味。有界の検査であることを名前で伝える別名で、**改名はしない**（`theorem` も使える）。結果 JSON の `expect` は常に `"theorem"`。

### 19.4 使われていない述語の警告（`E0351`）

どの `run`・`check`・`assert`・事実（`init`・`invariant`）・操作・テスト・`example`・ほかの述語・関数からも呼ばれていない述語に警告を出す。名前が `_` で始まるもの、開いたモジュールの述語は対象外。エラーがある仕様、`run`・`check`・テスト・`example` が 1 つもない仕様（述語を並べただけの部品）には出さない。

### 19.5 書き出し・テスト

- Lean: 関係のテストは `test`（`is theorem`・`is sat`・`is unsat`）として既存の書き出しで出る（反例は `cex_…`、例は `example`）
- Alloy（`alloy_export`）: `sufficient`・`necessary` は `check { 含意 }`、`consistent`・`inconsistent` は `run { P and Q }` として書き出し、manifest の `tests` に番号を載せる（`commands` の番号は変えない）
- `tests/relation.rs`・`tests/relation/*.uso`: 手で決めた答え、反例・例の評価器による検算、`check`・`run` との突き合わせ（静的 160 件・時相 60 件。種を固定した乱数）、空振りの診断、スイート・`checked`・E0350・E0351、構文・型エラー

| コード | 種類 | 意味 |
|---|---|---|
| `E0350` | 警告 | `test suite for P` の中のテストの本体に P が出てこない |
| `E0351` | 警告 | どこからも使われていない述語 |
| `E0352` | 警告 | `assert P is … Q` が P（または Q）だけでも成り立たず、空振り |

## 20. 部分インスタンス（`inst`）（Round 26）

Forge の部分インスタンス（`inst`・`for … inst …`。調査は `docs/research/12-forge.md` の F2・F7、`15-round18-summary.md` の「部分インスタンス」）を入れた。`run`・`check` に「この sig・この関係はこの値」と一部の解を決めて探す。決めた分は、Kodkod と同じく**境界（下界・上界）**として翻訳に組み込むので、決めたタプルには SAT の変数を使わない（事実として足すのとは違う）。細部は **[案]**。

### 20.1 書き方

```uso
sig Item {}
sig Order { items: set Item, next: lone Order, var status: one Status }
enum Status { Unpaid, Paid }

inst Small {
  Order  = `o1 + `o2          // = : 下界も上界もこの値（ちょうどこれ）
  Item  in `i1 + `i2          // in : 上界（これより多くは入らない）
  Item  ni `i1                // ni : 下界（これは必ず入る）
  items  = `o1 -> `i1         // フィールド（持ち主を先頭にした組）
  next  in `o1 -> `o2 + `o2 -> `o1
  status ni `o1 -> Unpaid     // var のフィールドは状態 0 だけ（20.4）。`=` だと o2 の status が空になり、`one` に反して UNSAT
}

run P for 3 but inst Small
run P for inst Small
check Safe for 4 Item, 6 steps, inst Small
```

```ebnf
instDecl  = "inst" name "{" { name ( "=" | "in" | "ni" ) atomExpr } "}" ;
scope     = "for" ( … 既存 … | "inst" name { ( "," | "but" ) typeScope | ( "," | "but" ) "inst" name } ) ;
                                                        (* inst は 1 つだけ。`for` の直後・`,`・`but` の後ろに置ける *)
atomExpr  = 原子（`` `o1 ``）、`one sig`・enum の値の名前、整数（整数の列だけ。Round 37）、`none` を、`+` と `->` でつないだ式
```

- `inst` は予約語にしない（宣言の頭で、次が名前と `{` のときだけ）。`inst` という名前の sig・述語もそのまま使える
- 原子は `example` と同じく、バッククォートつき（`` `o1 ``）で書く。**その inst の中だけで通じる新しい名前**で、sig・フィールドの宣言とは別の名前空間（[案]。裸の名前にしなかったのは、sig・enum の値・フィールドの名前とぶつかるため。`example` と書き方をそろえた）。`one sig`・enum の値は、その名前でそのまま原子を指せる（`status = `o1 -> Paid`）
- 1 行は「sig かフィールドの名前、演算子、値」。値は組の集合で、フィールドの組は持ち主を先頭にした全部の列（`example` と同じ）
- 同じ対象には、`=` を 1 行だけ、または `in` と `ni` を 1 行ずつ（E0360）
- `=` はそのフィールドの値を**すべて**決める。多重度（`one` など）を満たさない持ち主が出れば UNSAT（`one` のフィールドを一部の持ち主だけ決めるなら `ni`）。2026-11-30: 例の `status = `o1 -> Unpaid` は `o2` の `status` を空にして UNSAT になるので、`ni` に直した
- 書かなかった sig・フィールドは自由（スコープだけで決まる）
- コマンドには `inst` を 1 つだけ付けられる。`test expect`・`assert P is … Q` のスコープにも付けられる

### 20.2 意味

- 名前をつけた原子は、その sig の階層の根の置き場（pool）の原子 1 つに結びつく。別々の名前は別の原子
- `S = X`: S の原子はちょうど X（下界 = 上界）。`S in X`: S ⊆ X。`S ni X`: X ⊆ S。フィールドも同じで、`=` は下界・上界ともその組の集合
- 下界は親の sig にも伝わる（`U ni `a` なら、U の親にも `a` が入る）。`one sig`・enum の値の原子は、その sig と祖先の下界に必ず入る。**上界（`=`・`in`）を書いた親の sig に `one sig` の子がいるなら、その原子も上界に書く**（`A = `a1 + O`。書かないと「O は A に必ず入りますが、A の上界にありません」の E0362。2026-11-30: 実装に合わせて明確にした）
- 上界を書いた sig は、上界の外の原子を持たない。置き場は上界の原子の数（`=` なら `exactly`）になる
- 構造の制約（`invariant`・`init`・多重度・継承）は、境界のうえでそのまま効く。`inst` の境界がそれと食い違えば、そのコマンドは UNSAT になる（`check` なら「反例なし」）。矛盾が **`inst` だけで分かる**場合は、実行の前に型検査が E0362 で止める
- 結果の解は、ふつうの解と同じ形。境界を満たすことは、評価器が解のあとで別の手で確かめる（境界を破る解は `internal_error`）

### 20.3 スコープとの関係

`inst` は境界なので、sig の数は inst が決める。食い違いは E0361 で止め、スコープを黙って変えない。

| 場合 | 扱い |
|---|---|
| 根の sig に `=`・`in`（上界）がある | 置き場は上界の原子の数。数を書いていなければ inst が勝つ（`for 3` でも `Order = `o1 + `o2` なら 2 つ）。`=` ならちょうど、`in` なら高々 |
| 上のとき、数を書いていて合わない | `exactly N` は N と上界の数が違えば E0361。`N X`（高々）は N が上界の数より小さければ E0361 |
| 上界がなく、原子を名指す | 置き場は max(スコープの数, `one sig` の数 + 名指した原子の数)。`for N` だけなら広げる。数を書いていて足りなければ E0361 |
| 根でない sig に数を書いた | 下界の数より小さい（`N X` が `ni` の数より小さい）、`exactly N` が上界の数より大きい、なら E0361 |
| 数を書いていない根の sig | 既定（`for N`、なければ 3）。上の規則で広げる・絞る |

結果の `bounds.scopes` は、inst で書き換えたあとの置き場の大きさを出す。

### 20.4 `var`（状態 0）

固定できるのは、**時間で変わらない sig**（`var sig`・その子孫は不可。E0363）と、**持ち主・型に `var` な sig を含まないフィールド**。

- `var` でないフィールド（`items`）: 全状態で同じ値。境界は全状態に効く
- `var` なフィールド（`var status`）: **状態 0 の値だけ**を決める（`init` に書くのと同じ意味。あとの状態は操作で変わる）。上界（`in`）も状態 0 だけに効く
- 持ち主・型が `var sig` のフィールド・列（`seq`）のフィールドは固定できない（E0363）
- **部分集合 sig（`sig B in A`）（2026-12-02。Round 31）**: **根が 1 つの**部分集合 sig（親が `A` だけ、または同じ根の木の中の sig だけ）は、そのまま固定できる。`B = `a1`・`B in `a1 + `a2`・`B ni `a1` の意味は、ふつうの sig と同じ（原子は親の根の置き場の原子で、`B` は親の和の部分集合）。下界は、親が 1 つなら親にも伝わる（`B ni `a2` なら `A` の下界にも `a2` が入るので、`A` の上界に `a2` がなければ E0362）。**親が複数の根にまたがる**（`sig M in A + D`）sig に境界を書くと、原子がどの根の置き場に入るか決まらないので E0390（診断に「根が 1 つの sig に分けるか、フィールドの `inst` だけにする」と出す）。部分集合 sig を型にするフィールドは、これまでどおり固定できる。**`example` は、部分集合 sig のある仕様では、まだ E0390**（`example` の本体の原子の割り当ては、`inst` と違って部分集合では一意に決まらないため。`inst` なら、`inst` の中の名指しだけで決まる）

### 20.5 診断

| コード | 種類 | 意味 |
|---|---|---|
| `E0360` | エラー | `inst` の書き方の誤り: 同じ対象への `=`・`in`・`ni` の重複・混在、`one sig`・enum への境界 |
| `E0361` | エラー | `inst` とコマンドのスコープの数の食い違い（20.3） |
| `E0362` | エラー | `inst` の中の矛盾: 同じ親の子（重ならない sig）に同じ原子、下界が上界の外、`one sig` の原子が上界にない、`lone sig` に 2 つ以上、フィールドの下界が上界の外 |
| `E0363` | エラー | 固定できない関係（`var` な sig、持ち主・型が `var` なフィールド、列のフィールド） |
| `E0364` | エラー | `inst` と組み合わせられないコマンド（`check inductive`・`unbounded steps`。k-帰納法の step と帰納性の検査は任意の状態から始めるので、状態 0 の境界と合わない） |
| `E0614` | 警告 | `inst` つきのコマンド・テストを Lean に書き出さなかった |

そのほか、`example` と同じ道具を使うので、次も同じコードで出る: `E0303`（知らない sig・フィールド・inst の名前。「もしかして」つき）、`E0304`（項数）、`E0306`（inst の名前の重複）、`E0314`（値が原子の式でない）、`E0316`（原子が別の階層に入る・列の型に合わない）、`E0317`（原子がどの sig に入るか決められない）、`E0390`（`inst` では、複数の根にまたがる部分集合 sig に境界を書いたとき。20.4）。

### 20.6 対称性の除去

境界に出てくる原子（名前をつけた原子、境界のタプルの原子）は、ほかの原子と扱いが違う（入れ替えると境界が変わる）ので、対称性の除去（lex-leader。`symmetry.rs`）の対象から外す（`util/ordering` の順序の固定も使わない）。名前のない原子は、どの境界でも「それ以外」として同じ扱いなので、これまでどおり入れ替えを使う。

- 健全さ: 名前をつけていない原子の入れ替えで境界は変わらない。仕様の式は個々の原子を名指しできない。だから、同型な解（名前のない原子を入れ替えて移りあう解）のうち辞書順で最小のものが、必ず残る
- `tests/inst.rs` の `symmetry_breaking_keeps_every_class_of_unnamed_atoms`（乱択のうち境界が矛盾せず、解を数え切れるもの 24 件）が、有効・無効の解の同型類（名前のない原子の全入れ替えで最小の形）が一致することを確かめる。除外（名前をつけた原子を対象から外す処理）を外すと、この 2 つのテスト（`named_atoms_are_never_moved_by_symmetry_breaking` と共に）が落ちることを確かめた（変異テスト）

### 20.7 ほかの機能との組み合わせ

| 機能 | 扱い |
|---|---|
| `--next`・解の列挙 | そのまま使える（境界のうえの解を数える） |
| `explore`（`--fork`・`--new`、MCP の `explore`） | そのまま使える（同じ境界のうえで探す） |
| `--certify` | そのまま使える（境界は回路に入るので、CNF の検算は同じ。`assumed` に挙げる「仕様から回路への翻訳」に境界も含む） |
| `check deadlock` | 使える |
| `check inductive`・`unbounded steps` | E0364（型検査）。`--unbounded` は、`inst` つきのコマンドには効かない（書いたとおりの有界の検査のまま）。スコープの上書きなどで実行の段階まで来ても、`unsupported`（E0390）で断る |
| `--solver cadical`・`--timeout` | そのまま |
| `uso800 lean`・MCP の `lean` | `inst` つきのコマンド・テストは書き出さない（E0614）。結果は境界で絞った問題への主張で、スコープ全体の定理と食い違うため |
| Alloy への書き出し（`alloy_export`・`alloy-diff`） | 名前をつけた原子を存在量化した式にして、`run` の本体に連言で足す（`check` は `(inst の式) implies P`）。スコープは置き場の大きさに合わせる。下界（`=`・`ni`）に出る原子は必ずあるので `some disj` で量化し、**上界（`in`）にしか出ない原子は「あってもなくてもよい」**ので、あるものの組み合わせごとに場合分けする（ない原子を含む組は集合から外す。6 個まで）。`seq` の引数のある述語の `run` と、性質の関係のテストは比べない（理由つきの skip）。ランダムな仕様と `inst` の突き合わせは `alloy-diff.mjs` の `inst`・`inst-temporal` の 2 つのスイート |
| `testgen`・`simulate`・`enabled`・`trace` | `inst` は使わない（これらは自分のスコープで動く） |
| `--inst-from FILE.json`（複数回書ける。`check`・`run`・`eval`・MCP の `check`（1 つ）） | 外の JSON から `inst` を作って、`inst` のないコマンドに付ける（20.10。Round 31） |

### 20.8 [案] の一覧

1. 原子はバッククォートつき（`example` と同じ）。裸の名前にしない
2. `inst` は予約語にしない
3. `=` / `in` / `ni` の 3 つ（下界・上界・ちょうど）。`ni` は Kodkod の下界にあたる
4. 結びつけ方: スコープの末尾に `inst 名前`（`for inst S`・`for 3 but inst S`・`for 3 Order, inst S`）。1 コマンドに 1 つ
5. inst がスコープに勝つ場面（`for N` だけのとき）と、E0361 で止める場面（数を書いたとき）の分け方
6. `var` のフィールドは状態 0 だけ。`var sig` は固定できない
7. 部分集合 sig: 根が 1 つのものは `inst` で固定できる（2026-12-02 に足した）。複数の根にまたがるもの（`sig M in A + D`）への境界と、部分集合 sig のある仕様の `example` は E0390
11. 外のデータからの入口（`--inst-from FILE.json`）は 20.10 の形（Round 31）
8. `check inductive`・`unbounded steps` は E0364
9. Lean は書き出さない（E0614）。Alloy は存在量化
10. 診断コード `E0360`〜`E0364`・`E0614`

### 20.9 テスト

- `crates/uso800-core/tests/inst.rs`: 構文・型検査の診断、**`inst` と、同じ境界を `one sig`＋`invariant`（fact の代わり）で書いた仕様の差分**（対称性の除去を切って全部の解を数え、解の集合・SAT / UNSAT・置き場の大きさを比べる。手書き 8 件×3 の目標と、種つきの乱択 250 件×4 の目標。oracle が表せるのは存在が決まっている原子だけなので、上界にしか出ない原子には `ni` を足して比べる。上界だけの原子は総当たりのテストで見る）、総当たり（回路の入力の全割り当てで、回路と評価器が一致し、境界なしの問題の解から境界で濾した集合と一致する）、固定したタプルが入力を使わないこと、対称性、評価器が境界を破る解を拒むこと、子の sig・enum・`var` のフィールド（状態 0 の `init` との差分）
- `crates/uso800-core/tests/inst_fixtures.rs`: 題材 3 件（18 コマンド）の状態が `// expect:` どおり。対称性の除去の有無でも同じ
- `crates/uso800-cli/tests/inst_cmd.rs`・`crates/uso800-mcp/tests/inst.rs`: CLI・MCP の結果 JSON（`bounds.inst`・`atoms[].inst_name`）、`--next` の解の数（fact 版と同じ）、`explore`、`test`、`lean`（E0614）、`--unbounded`、診断
- `crates/uso800-core/tests/inst_specs/`: 題材（`shop`・`tree`・`temporal`）。`scripts/alloy-diff.mjs` の `existing` に入っていて、Alloy 6.2.0 と 16 コマンド一致（`check deadlock` 2 件は比べられない）
- Alloy 6.2.0 との差分（`node scripts/alloy-diff.mjs inst inst-temporal --count 150 --seed 11`）: `inst` の乱択 150 仕様（469 コマンドのうち比べられた 434）と、temporal に `inst` を付けた 150 仕様（603 コマンド）で、**食い違い 0 件**。比べられない分は、境界が矛盾していて型検査が断ったもの（E036x）と、Alloy が数 0 の `some sig` を解けないもの

### 20.10 外のデータから読む（`--inst-from`。Round 31）

依存グラフ・設定・ファイルの一覧のような、**仕様の外にある事実**を、`inst` の文字を自分で組み立てずに渡す入口（実際のソフトウェアを調べた事例で、事実の抽出器が `inst G { … }` の文字を連結していた所）。細部は **[案]**。

- 渡し方: CLI の `uso800 check|run|eval FILE.uso --inst-from FILE.json`。**`--inst-from` は複数回書ける**（下の [決定] Round 111）。MCP の `check` の `inst_from`（JSON のオブジェクトそのもの）か `inst_from_path`（ファイルのパス。両方は使えない）。`test`・`testgen`・`simulate`・`trace`・`enabled`・`lean`・`export` には付けない（`test` に付けると使い方の誤りで 64）
- しくみ: JSON を `inst inst_from_json { … }` の宣言の文字に直し、仕様のソースの最後に足して読む。そのあと、**`inst` を書いていない `run`・`check`** のスコープに `inst inst_from_json` を付ける。`but inst X` を自分で書いたコマンドはそのまま。`check inductive`・`unbounded steps` つきのコマンドには付けない（付けると E0364 になるため）。意味・診断・スコープとの関係（20.2・20.3）は、書いた `inst` と同じ。足した宣言のあとのソースが「このソース」になるので、診断の位置・結果の `source.sha256` は、足したあとの文字に対するもの（足した宣言は最後の行にある）。仕様に `inst_from_json` という名前の `inst` があると E0306
- [案] （Round 35）**スコープの数が JSON の原子の数に満たないコマンドは、広げて調べる**（以前は E0361 で `inst` なしに調べるしかなく、利用者が大きなスコープの `run` を足した写しを作っていた）。広げるのは、自動で付けた `inst`（`inst_from_json`）だけで、次の場合に、その sig のスコープを `inst` が要る数にする。結果の `bounds.inst.widened` に `sig`・`from`・`to` を出す（`bounds.scopes` は広げたあとの数）。広げてよいかの決め方:
  - **広げる**: 根の sig に上界（`=`・`in`）があり、`N X`（高々）の N が上界の原子の数より小さい。上界がなく、`N X` の N が「`one sig` の数 + 名指した原子の数」より小さい。根でない sig で、`N X`（または `for N` だけ）の N が下界（`=`・`ni`）の原子の数より小さい
  - **広げない**: `exactly N` を書いた sig（意図して決めた数なので、E0361 のあとの E0377 の道に従う）。`but inst X` を自分で書いたコマンド（これまでどおり E0361）
  - 数を書かない根の sig（`for 2` だけ）は、もともと `inst` が数を決めるので、広げたとは数えない（`widened` に出さない）
  - 広げる数は、必要な数だけ（`for 2 A` に原子 3 つなら 3）。ほかの sig のスコープ・`for N` の既定は変えない
- [決定] （Round 111。r109-003）**`--inst-from` の複数回指定**: `check`・`run`・`eval` で `--inst-from` を何度でも書ける（`--inst-from=F` の形も）。各ファイルを `{ sigs, fields }` の形に直し（結果 JSON も 1 つずつ直す）、`sigs` のキーと `fields` のキーを集めて 1 つの JSON にしてから、1 つのときと同じ道で読む。**同じ sig の名前・同じフィールドの名前が 2 つ以上のファイルにあれば `E0360`**（中身が同じでも、後勝ちにしない。メッセージに 2 つのファイルの名前と、重なった名前）。原子の名前の重なりは見ない（sig のキーが別なら、別の階層の sig に同じ名前の原子が出れば、1 つのファイルに書いたときと同じ `E0316`）。知らないキー・形の誤りは、そのファイルの名前つきの `E0360`。1 つしか渡さないときは、これまでと同じ（バイトまで同じ出力）。ファイルを渡す順は結果に影響しない（名前の順に並べて読む）。MCP の `inst_from`・`inst_from_path` は 1 つのまま（複数はまとめて 1 つの JSON にして渡す）
- [決定] （Round 33）スコープが合わないコマンド（`for exactly 3 A` と、JSON が決めた原子の数 2 が食い違うなど。型検査が `inst` とスコープの食い違い E0361 にするもの）は、**付けずに調べる**: 自動で付けた `inst` が原因の E0361 は、そのコマンドだけ `inst` なしで読み直し、警告 `E0377`（位置はコマンドの宣言。メッセージに E0361 の理由を添える）にする。ファイル全体は失敗にしない（以前は、1 つのコマンドの食い違いで全体が E0361 で失敗した）。指定の形（`--inst-from-only check` のようなオプション）は作らない。`but inst X` を自分で書いたコマンドの食い違いは、これまでどおり E0361
- [決定] （Round 33）表示: `inst` で名前をつけた原子は、CLI の表示（原子の一覧・関係・証人・トレースの状態）で、その名前（`p`）で出す。名前が、ほかの原子の表示名とぶつかるときは `label`（`A0`）のまま。結果 JSON の `label` は変えない（`id`・`label` を鍵にする道具を変えないため）。名前と解の原子の対応の行（`inst S: p=A0, q=A1`）は、これまでどおり出す
- JSON の形（簡単な形にした。結果 JSON のインスタンス（`atoms`・`relations`）の形は、原子の `id`・`label` と所属する sig を別々に持つ読み出し用の形で、書き込み用には長すぎるため使わない）:

```json
{
  "sigs":   { "Module": ["page", "usecase", "model", "store"],
              "Item":   { "ni": ["i1"], "in": ["i1", "i2"] } },
  "fields": { "layer":   [["page", "@Ui"], ["usecase", "@App"]],
              "imports": [["page", "usecase"], ["usecase", "model"]],
              "refunded": [] }
}
```

- `sigs`: sig の名前 → 原子の名前の並び。`fields`: フィールドの名前 → 組（持ち主を先頭にした原子の名前の並び）の並び。どちらのキーも省いてよい。ほかのキーは E0360（綴りの誤りを黙って捨てない）
- 値が配列なら `=`（ちょうどこれ）。`{ "ni": […], "in": […] }` なら下界・上界（`inst` の `ni`・`in`。どちらか 1 つでもよい）。空の配列は `none`（その sig・フィールドは空にそろう）
- 原子の名前は `inst` の `` `名前 ``（英数字と `_`。数字で始めない。そうでない名前は E0360）。名前は、その JSON の中だけで通じる。`"@Paid"` のように `@` を付けると、`one sig`・enum の値の名前（`Paid`）を指す（Round 65。実装済み）`one sig` の名前を `@` なしで書くと E0360 になる。その文が「`--inst-from` の JSON では `"@Pal"` のように `@` を付けて書きます」と案内する（`inst` を手で書いたときは出ない）
- JSON の形の誤り・読めない JSON は、CLI では標準エラーに `[E0360] …` と出して終了コード 64、MCP では `ok: false` と診断 `E0360`。JSON の名前が仕様にない sig・フィールドを指すとき、配列の項数が合わないときなどは、型検査の診断（E0303・E0304・E0316・E0317 など）で、位置は足した宣言の中
- 整数（Round 37。[案]）: 整数のフィールドの値は JSON の整数で書ける（`"size": [["t1", 3]]`）。`inst` の文では `size = `t1 -> 3`（整数のリテラル。負は `-2`）になる。**`inst` でも整数のリテラルを書ける**が、書けるのは整数の列（型に `Int` を含む列）だけで、`example` には書けない（E0314）。sig の原子に整数は書けない（E0316）。コマンドの整数の幅（`N bits`、既定 4）に入らない数は E0360（`N bits` で幅を上げる）。`--inst-from` が自動で付けたコマンドでは、幅に入るコマンドが 1 つでもあれば、入らないコマンドは Round 33 の [決定]（スコープが合わないコマンドには付けずに E0377）の道に従う。どのコマンドにも入らないときは、これまでどおり E0360（Round 60。B44。以前は別のコマンドの幅で、ファイル全体が E0360 で失敗した）
- 結果 JSON（Round 50。[案]）: `check`・`run` の `--json` の結果（全体・`result`・`result.instance`・`result.trace`）も、そのまま渡せる。原子の名前は `atoms[].inst_name`、なければ `label`（`inst` の名前として使えないときは、`id` の英数字以外を `_` にしたもの）。`enum` の値・`one sig` の原子は `@名前`、整数の原子は整数。`trace` は `static`（`var` でない sig・フィールド）だけを写す。`var` なフィールド・`var sig` の所属・`skolems` は写さない。配列（`--next` の結果）・`result` が `null`・写せるものがない結果は E0360。同じ名前のフィールドが複数の sig にあるときも E0360（`inst` の行は裸の名前なので書き分けられない）
- `eval` の式では、`inst` の名前を `a1`（仕様の名前とぶつからないとき）か `` `a1 ``（バッククォート。ぶつかっても使える）と書ける。原子の表示名（`` `A0 ``）も同じ。インスタンスにない名前は、使える名前の一覧つきの誤り（Round 50。[案]）
- 長い一覧（Round 43。バグの直し。細部は [案]）: 1 つの sig・フィールドの原子・組が 200 個を超えるときは、200 項ずつ括弧に包んで `+` でつなぐ（`inst` の文では `(原子 0 + … + 原子 199) + (原子 200 + …)` の形）。構文解析器は 1 つの `+` の鎖を 1000 項までしか読まず、それを超えると E0201「式の鎖が長すぎます」になって、利用者は自動で作った文字を直せなかった。意味は括弧なしの 1 つの鎖と同じ。別の上限として、関係は全原子の組の表（原子数の arity 乗）で持つので、原子が千を超える sig の 2 項以上の関係は `E0901`（上限超過）になる
- 限界: 値は JSON で作った事実だけ（文字列のフィールドは固定できない。整数は上の形で固定できる）。`var` なフィールドは状態 0 だけ（20.4）。JSON の中身を見て仕様を書き換えることはしない

見本は `examples/design/deps.uso`（規則）と `deps-good.json`・`deps-bad.json`（事実）。使い方は [設計を調べる手引き](../guide/design-verification.md)の 2.6。

## 21. 操作の発生（Round 26）

「**どの操作が起きたか**」を、時相の式の部品として書けるようにする。`always (all o: Order | ship[o] implies once pay[o])` のように、状態の列ではなく**起きたこと**についての嘘が書ける（Electrum の action 層の「発生の参照」・SE-LTL の「状態とイベント」。調査は [research/13-electrum.md](../research/13-electrum.md) の候補 C、[15-round18-summary.md](../research/15-round18-summary.md)）。公平性（18 章）の「実行」と同じ意味を、式に出したもの。細部はすべて **[案]** の扱い。

### 21.1 書き方

```uso
action pay[o: Order]  { o.status = Unpaid  o.status' = Paid }
action ship[o: Order] { o.status = Paid    o.status' = Shipped }

assert PaidFirst  { always (all o: Order | ship[o] implies once pay[o]) }       // 出荷は支払いのあとだけ
assert Strict     { always (all o: Order | ship[o] implies before once pay[o]) } // 厳密に前の遷移で
assert Immediate  { always (all o: Order | pay[o] implies after ship[o]) }       // 支払いの次の遷移で出荷
```

- [案] **操作の名前に `[引数]` を付けて、論理式の位置に書く**（`ship[o]`）。新しい予約語は足さない。引数のない操作は `go`・`go[]` のどちらでもよい。述語の呼び出し `p[x]` と同じ見た目だが、名前が**操作**なら発生、**述語**なら呼び出しになる。そのため、操作の名前は述語・関数・マクロ・sig と同じ名前空間にした（`pred pay` と `action pay` を同時に宣言すると、あとから宣言したほうに **E0306**）。操作の宣言どうしの重複も E0306
- 候補は `happens ship[o]`・`occurs ship[o]` のような予約語を足す書き方もあった。ASCII だけで読みやすく、予約語が増えず（既存の仕様の名前が壊れない）、操作と述語が名前で見分けられるので、書き方を足さない案にした。将来、読み分けの要望が出たら予約語の別名を足せる
- 引数は述語の呼び出しと同じ検査（引数の数 E0305、項数 E0304、型 E0301）。引数には**式**を書ける（`ship[o]`・`add[W.on']`・`clear[W.on]`・`swap[A, B]`）
- 書ける場所: `assert`・`check`・`run` の式、`invariant`・`init`・述語・関数・`test expect`・性質の関係（19 章）。`init` は状態 0 の遷移 0 → 1 を読む。モジュールの中の操作を、修飾名で外から書くことはできない（未対応。モジュールの中の操作の名前は E0303 になる）
- 書けない場所: **操作の本体**（呼んだ述語・関数の中も）は **E0430**。操作の本体は 1 歩の遷移の関係で、発生は別の操作の本体（や自分自身）の展開になるため

### 21.2 意味

位置 `i`（無限のトレースの上。過去の演算子と同じ）で `a[e1, …, en]` が真になる条件は、次の 4 つがすべて成り立つこと。

1. **引数の値**: `e1 … en` を、位置 `i` で評価した値（述語の呼び出しと同じ値渡し。`W.on'` は次の状態の値、`o.status` は今の値。本体の中の別の時刻では、この値を定数として使う）。操作の宣言の引数を `p1 … pn` として、`pk` に `ek` の値を束ねる
2. **範囲と多重度**: 各 `pk` の値が、`pk` の宣言の範囲（`o: Order` なら `Order`。前の引数を束ねたあとで位置 `i` で評価する）に含まれ、宣言の多重度（既定の `one` なら 1 つの原子、`some`・`lone`・`set`）を満たす。`disj` の引数は互いに素
3. **本体**: 操作の本体が、位置 `i` から次の位置への遷移で成り立つ（`'` は次の位置の値）
4. **フレーム**: 操作の本体で触れていない `var` の値が、遷移で変わらない（3.6 のフレームの規則どおり。`x.f'` に触れた引数の行だけが自由）

つまり `ship[o]` は「操作 `ship` を引数 `o` で実行した遷移」で、公平性（18.2）の `exec(ship)` の引数を式で与えたもの。**発生は 2 値**（真か偽）で、整数の引数が桁あふれして未定義のときは偽（`not` で包むと真）。操作の本体が未定義になる遷移も、発生ではない。

### 21.3 決めたこと（すべて [案]）

| 論点 | 決め方 |
|---|---|
| **1 つの遷移が複数の操作・引数で説明できる**（非決定性） | 「遷移が本体とフレームを満たす」ことが発生で、**遷移が選んだ操作は 1 つに決めない**。説明できる操作・引数の組は**すべて**発生になる（`setX` の遷移は、`setXorY` の発生でもある。`add[A]` と `add[B]` が同じ遷移で両方真になることはないが、それは本体が許さないため）。結果のトレースの `steps`（ステップごとの操作の説明）は表示用で、式の意味には使わない。公平性の `exec`（18.2）と同じ。**SAT が選んだ引数・操作の違いで、式の値が変わらない** |
| **stuttering の遷移** | 何も変えない遷移（stuttering）も、本体とフレームを満たす操作の発生になる（`action nop { F.x' = F.x }` は stuttering で発生する。`action setX { no F.x and F.x' = F }` は発生しない）。どの操作の発生でもない遷移は、本体を満たさない遷移（と、操作が 1 つもない仕様の遷移）だけ。stuttering を「操作が起きない」として特別扱いはしない（Electrum の `skip` 操作と同じ）。`option stutter = off` なら、stuttering の遷移そのものがなくなる |
| **ラッソの最後の位置** | 最後の状態 `N-1` の遷移は、輪の戻り先 `l` への戻り辺。位置 `N-1` の発生は「状態 `N-1` → 状態 `l`」の遷移を読む（`after` や `'` と同じ。過去の演算子で展開した位置でも同じ）。状態 1 つの輪の遷移は「自分に戻る」（変わらない）遷移で、変化を伴う操作は発生しない |
| **`once` が今の遷移を含む** | `once F` は位置 `i` を含むので、位置 `i` の遷移の発生も含む（`ship[o] implies once pay[o]` の `once pay[o]` は、`ship[o]` と同じ遷移の `pay[o]` も含む。同じ遷移では起きない操作どうしなら問題ない）。厳密に「前の遷移」と言いたいときは `before once pay[o]`（`before` は最初の位置で偽） |
| **引数が原子でない**（整数・`set`・`some`・`lone`・列 `seq`） | 引数の値をそのまま束ねる。整数の引数は `Int` の値（桁あふれで未定義なら発生は偽）、`set`・`some`・`lone` の引数は集合の式を渡せる（`clear[W.on]`。空集合は `some` に反して偽。`one` の引数に 2 つ以上の原子を渡すと偽）、列の引数は、列であることの条件（本体に足されたもの）を含めて成り立つとき |
| **範囲外の引数** | 発生は偽（エラーではない）。`ship[o]` の `o` が `Order` の外にいる（`var sig` の原子が今の状態にいない）とき偽 |
| **操作の本体に過去の演算子がある** | 発生の式は、本体の過去の演算子の入れ子の深さも数える（述語を呼ぶのと同じ。14.3 の展開の長さは `(深さ + 1) × steps`）。E0421（入れ子が深すぎる）の数え方は変えない（呼んだ述語・操作の中は翻訳のときに調べる） |
| **公平性との関係** | 公平性（18 章）の仮定の意味は変わらない（`exec`・ガードの定義は同じ）。発生を使う式には公平なトレースだけを調べる仮定がそのまま効く（`strong fair action ship` なら、`pay[o] implies eventually ship[o]` が成り立つ）。`check deadlock` は公平性と関係なし |

### 21.4 どのコマンドで使えるか

| コマンド | 発生 |
|---|---|
| 時相の `check`・`run`（`N steps`）・`test`・性質の関係 | 使える。反例・例は評価器で検算（評価器は翻訳器とは別に、素直に書き直したもの） |
| `check deadlock` | 使える（`invariant` の中など）。行き止まりの最後の状態は「自分に戻る」ものとして読む（他の時相の演算子と同じ） |
| `check inductive` | **断る**（`E0420`）。P は現在の状態だけを見る式でなければならない |
| `unbounded steps`（k-帰納法・k-liveness を含む） | **断る**（`status: unsupported`・`E0390`。理由に「`'` も時相演算子も操作の発生も含まない」を書く）。`invariant`・`init` に発生があっても同じ。無界の検査は、状態の性質（`'` なし）の不変条件を前提にしているため |
| 実装のログ（`uso800 trace`・部分ログ・`--itf`） | `invariant`・`init` の中の発生を評価する。**ログの `actions`（操作の名前）は使わず**、遷移が本体とフレームを満たすかで決める（`actions` を省いても結果が変わらない）。最後の状態の遷移は「最後の状態が自分に戻る」ものとして読む。詳しくは [conformance.md](conformance.md) の 2 章 |
| `testgen`・`simulate`・`enabled`・探索（fork など） | `invariant`・`init` の発生は、`check`・`run` と同じ翻訳・評価器で扱う |
| Lean への書き出し | **断る**（`E0615`。エラー）。遷移を読む式の書き出しは未対応。発生を本体とフレームの式に展開すれば書き出せる（[lean4.md](lean4.md) の 10.6） |
| Alloy への書き出し（`alloy_export`） | `pred occ_NAME[引数] { 範囲・多重度・disj の条件 and act_NAME[引数] }` に展開して書き出し、Alloy 6.2.0 と突き合わせる（21.6） |

### 21.5 診断

| コード | 種類 | 意味 |
|---|---|---|
| `E0430` | エラー | 操作の発生を操作の本体（呼んだ述語・関数の中も）に書いた |
| `E0306` | エラー | 操作の名前が、述語・関数・マクロ・sig・ほかの操作と重複している（操作を述語と同じ名前空間にしたため） |
| `E0420` | エラー | `check inductive` の P に発生が入っている（メッセージに発生を足した） |
| `E0390` | 未対応 | `unbounded steps` に発生（の入った性質・`invariant`・`init`）がある |
| `E0615` | エラー（Lean） | 発生を含む仕様は Lean に書き出せない（`uso800 lean`） |

### 21.6 書き出し・テスト

- **Alloy**: `a[args]` は `occ_NAME[args]` を呼ぶ。`occ_NAME` は、操作の本体とフレームの述語 `act_NAME` を呼ぶ前に、引数が範囲に入り（`o in Order`）、宣言の多重度を満たし（`one o`）、`disj` の引数が互いに素（`no (a & b)`）であることを本体に書く（Alloy は述語の呼び出しで引数の範囲・多重度・`disj` を課さないため）。`seq` の引数を持つ操作の発生は比べない（理由つきで飛ばす）。引数の式を述語の本体に置き換える Alloy の意味は、引数が `var` を読み、本体が `'` で式全体を包むときに uso800（値渡し）と違いうる（grammar 10 章・Round 25 の違いと同じ。発生の引数は原子の変数・定数・`W.on'` など、違いが出ない形で比べる）
- `tests/occurrence.rs`・`tests/occurrence/*.uso`: 手で決めた答え（`// expect:`）、型検査、本体とフレームを手で展開した式との同値（`check` で `iff`。展開を 1 つ壊すと破れる）、公平性・無界・`check inductive`・`check deadlock`・ログ・部分ログとの組み合わせ
- `tests/temporal_brute_occurs.rs`: 総当たり。仕様 1（`one sig S { var p, var q }`。引数のない操作 3 つと、本体に過去の演算子がある操作）はすべての長さ 1〜4 のラッソで、仕様 2（3 つの原子の集合の状態。引数のある操作 4 つ。`one`・`disj`・`some`）は長さ 1〜3 で、独立に書いた素直な意味（展開したラッソの上の評価）と、回路・評価器・SAT が一致する。式は種を固定した乱数と手書き
- `scripts/alloy-diff.mjs existing --filter occurrence`: 上の `.uso` を Alloy 6.2.0 と突き合わせる

### 21.7 [案]・確認したいこと

1. 書き方（操作の名前 + `[引数]` を式の位置に。予約語を足さない）と、名前空間を述語と同じにして重複を E0306 にしたこと
2. 発生は「遷移が本体とフレームを満たす」（選んだ操作を 1 つに決めない）。stuttering の遷移も、本体とフレームを満たす操作の発生になる
3. `once pay[o]` が同じ遷移の発生を含むこと（厳密に前なら `before once`）
4. ログの検査で、`actions` の名前を発生の意味に使わないこと
5. 無界の検査・`check inductive` で断ること。Lean は断る（E0615）
6. モジュールの中の操作を外から修飾名で書けないこと

## 22. 最小の反例・最小の例（`minimize`・`maximize`）（Round 26）

Forge の目標指向の探索（調査は [research/12-forge.md](../research/12-forge.md) の候補 F3、[15-round18-summary.md](../research/15-round18-summary.md)）のうち、**最小の反例・最小の例**を入れた。反例（`check`）や例（`run`）は小さいほど、人にも AI にも読みやすい。コマンドの末尾に目的を書くと、SAT ソルバーを繰り返し呼んで、目的がいちばん良い解を探す（MaxSAT も新しいソルバーも使わない）。細部は **[案]**。

**「最小」は、いつも調べた範囲（`bounds`）の中での最小**。スコープを広げれば、もっと小さい解が見つかることがある（結果にもそう書く）。

### 22.1 書き方

```uso
run Busy for 4 minimize atoms                     // 原子の総数が最小の例
check Safe for 3 Item, 6 steps minimize atoms     // 原子の総数が最小の反例
run Busy for 4 minimize #Order, #Item             // まず Order の数を、同じなら Item の数を最小に（辞書式）
run Busy for 4 minimize #Order, maximize #Item    // 項目ごとに向きを変えられる
run Busy for 4 but inst Small maximize sum o: Order | o.size   // 整数の式の最大化。inst とも組み合わせられる
run Busy for 4 minimize Order, Item               // 集合の式は、その大きさ（`#Order, #Item` と同じ）
```

```ebnf
objective   = ( "minimize" | "maximize" ) item { "," [ "minimize" | "maximize" ] item } ;
item        = "atoms" | expr ;   (* expr は整数の式か集合の式（その大きさ） *)
```

- `minimize`・`maximize` は**予約語にしない**（`inst` と同じ。`sig minimize {}`・`for 3 minimize` も、目的の式が続かなければそのまま sig の名前）。目的は、コマンドのスコープ（あれば）のあとに書く。`for` の中には書かない
- **項目は先に書いたものほど優先**（辞書式）。前の項目が最適と分かったら、その値に固定して、次の項目を最適にする。向きの語を書かない項目は、直前の向きを引き継ぐ（`minimize a, b` は両方最小。`minimize a, maximize b`）
- `atoms` は予約語にしない（その名前の sig・フィールドがあっても、項目が `atoms` だけなら **`atoms` の意味が勝つ**。自分の名前を使うときは `#atoms`）
- 整数の式は、**状態 0 の値**で測る（時相の仕様でも。`var` のフィールドは状態 0 の値）。時相の演算子・`'`・操作の発生は書けない（E0367）。集合の式は `#` を省いた書き方で、大きさ（組の数）を測る。真偽値の式は E0366
- 値が桁あふれ・0 での除算で未定義になる解は、目的が定まらないので、最小化の対象にしない（`option overflow` の既定の「満たさない」と同じ見方）。**どの解も未定義なら、最小化せずに最初の解を返し、警告 E0368**
- コマンドラインと MCP の指定（22.6）は、ソースに書いた目的を置き換える

### 22.2 何を測るか

| 項目 | 値 |
|---|---|
| `atoms` | 存在する原子の数。**根の sig の置き場の原子**のうち、`one sig`・enum の値の専用の原子を除いたもの。整数・文字列の原子は数えない（`Int` は数えない）。部分集合 sig・`extends` の子は、根の原子として 1 度だけ数える。時相の仕様では、**どれかの状態に存在する原子**（静的な sig の原子と、`var sig` の原子で一度でも現れたもの）を数える |
| `#Order`・`#o.items`・`Order`（大きさ） | 整数の式の値。状態 0 で測る。`var sig` の `#V` は、状態 0 にいる原子の数 |
| `sum o: Order \| o.size` など | 整数の式の値（状態 0） |

`atoms` は、`#Order, #Item, …` を足したものとは違う（`one sig`・enum を除く。`extends` の重複を数えない）。時相のときの `atoms` は状態を通した数で、`#V` は状態 0 の数。目的に応じて使い分ける。

### 22.3 探し方と、「最小」の保証

1. 通常の求解をする。時相の仕様は、これまでどおり**最短のトレースの長さ**を先に決める（`shorten`）。解がなければ、そこで終わり（`minimized` は付かない）
2. 見つけた長さ（静的なら 1 状態）の翻訳を作り直し（順序の固定は使わない）、目的を回路にする。`atoms` は、存在する原子のゲートを数える加算回路（`bitvec::count`）。整数の式は翻訳器の `int`
3. 「いまの値より**真に良い**」を表すゲート（定数との比較）を assumption にして解く。SAT なら新しい解で値を更新して繰り返し、**UNSAT なら、その項目は最適**と確かめた（その値に固定して次の項目へ）。加算回路は 1 度だけ作る
4. 最後の解を復元し、評価器で検算する。**目的の値は、復元した解から数え直し**（`atoms` は `Instance` から、整数の式は評価器）、回路の値と食い違えば `internal_error`
5. 改善のたびに「真に良くなったか」を確かめる（そうでなければ `internal_error`。比較の回路が壊れて止まらなくなることを防ぐ）

**`proven: true` は、すべての項目で「より良い解はない」を UNSAT で得たときだけ**。その解はスコープの中で最適で、辞書式の意味で最適。

- **時間の上限**（`--timeout`・MCP の `timeout_seconds`）に達したとき: 最初の解が見つかったあとなら、**そこまでの最良の解を返し、`status` は `violation`・`sat` のまま**（解は本物）。`minimized.proven` は `false`、`timed_out: true`、警告 `E0902`。最初の解を見つける前に時間切れなら、これまでどおり `status: timeout`（`minimized` なし）
- **長さ優先**: 時相の仕様は、**先に最短の長さ**を決め、**その長さの中で**目的を最適にする（長さを延ばせば原子が減るかは見ない）。最短の長さの再探索が時間切れで途中なら、見つかった長さの中の最小（`shorten` と同じ「最短とは限らない」の扱い）
- **`--next`**: 最適（時間切れなら、見つけた値と同じ以上）の解だけを、互いに異なる解として探す。つまり**最適な解を全部数える**（`solution.exhausted: true` が「最適な解はこれで全部」）
- 解は元のコマンドと同じ形（`result.instance`・`result.trace`）。目的の値は `minimized.value`

### 22.4 ほかの機能との組み合わせ（すべて [案]）

| 機能 | 扱い |
|---|---|
| 対称性の除去（lex-leader） | 使う。原子の数も整数の式の値も、原子の入れ替えで変わらないので、**最小値は除去の有無で同じ**（総当たりのテストで確かめた）。順序の固定（`util/ordering`）は、最小化の翻訳では使わない |
| `inst` | 使える。下界は存在を強いるので、`atoms` は下界の分を含む。上界・`=` は最小化でも守る。名前をつけた原子の数え方は、ふつうの原子と同じ |
| `--next` | 22.3 のとおり（最適な解だけ） |
| `explore`（`--fork`・`--new`、MCP の `explore`） | **元にする解は最小の解**。探索で出す別の解は、目的を課さない（`minimized` は付けない） |
| `--certify` | **断る**（`E0369`）。「これより小さい解はない」の UNSAT は、証明書（LRAT と翻訳の検算）の対象にしていない。ライブラリの `Prepared::solve` に `set_certify(true)` で頼むと `unsupported` |
| `check inductive`・`check deadlock`・`unbounded steps`（`--unbounded` を含む） | **断る**（`E0365`）。`--unbounded` は、目的つきのコマンドには効かない（書いたとおりの有界の検査のまま）。`--all` の `--minimize` は、付けられないコマンドをそのまま実行する |
| `test expect`・`example`・性質の関係 | 付けない（目的は `check`・`run` だけ） |
| Lean への書き出し・Alloy への書き出し | **目的を無視する**（SAT・UNSAT は変わらない。Lean の定理・Alloy の `run`・`check` は、目的なしのもの）。`scripts/alloy-diff.mjs` は、目的つきの仕様もそのまま比べられる |
| `--solver cadical` | そのまま使える（assumption のあるバックエンド） |

### 22.5 診断

| コード | 種類 | 意味 |
|---|---|---|
| `E0365` | エラー | `check deadlock`・`check inductive`・`unbounded steps` に目的を付けた（型検査）。`--minimize` を、明示したそのようなコマンドに付けたときも |
| `E0366` | エラー | 目的の式が整数でも集合でも `atoms` でもない（真偽値など） |
| `E0367` | エラー | 目的の式に時相の演算子・`'`・操作の発生がある |
| `E0368` | 警告 | 目的がどの解でも未定義（桁あふれ・0 での除算）。最小化せずに最初の解を返した。`minimized.value` は空 |
| `E0369` | 断り | `--certify` と目的の併用、`--minimize` と `--maximize` の同時指定。CLI は終了コード 64、MCP は `ok: false` と `errors` |
| `E0902` | 警告 | 時間の上限で最適の確認が止まった（`minimized.timed_out`）。既存の診断 |

知らない名前（目的の式の中）は `E0303`（もしかして付き）。

### 22.6 コマンドラインと MCP

- `uso800 check|run FILE --minimize SPEC`・`--maximize SPEC`（どちらか 1 回だけ）。`SPEC` は `atoms`・`Order, Item`・`#Order, maximize #Item`・`sum o: Order | o.size`。`--maximize` は、向きを書かない項目を最大化する。ソースの目的を置き換える。選んだコマンドすべてに付ける（`--all` では、付けられないものを除く）。詳しくは [mcp-cli.md の 17 章](mcp-cli.md)
- MCP の `check` の `minimize`・`maximize`（文字列）。同じ書き方

### 22.7 [案] の一覧

1. 書き方: コマンドの末尾の `minimize`・`maximize`（予約語にしない）。**却下した案**: スコープの中に書く（`for 4 minimize atoms`）— スコープは「どこまで調べるか」で、目的は「何を探すか」なので分けた。`but` でつなぐ形 — sig 名と区別がつきにくい。専用の宣言 `objective Name { … }` を作って名前で呼ぶ — 1 行で書けず、命名の負担が大きい。`optimize` — 向きが読めない。Forge の「式を並べる」書き方に近い形を採った
2. 目的は、`atoms`・整数の式・集合の式（大きさ）。複数は辞書式（先に書いた項目が優先）。向きは項目ごと
3. `atoms` の数え方（根の置き場の原子。`one sig`・enum 以外。時相はどれかの状態に存在する原子）。**却下した案**: 状態 0 の原子だけ（`var sig` が後で現れると数えない）、全状態の延べ数（トレースが長いほど大きくなり、長さの最短化と競合する）
4. 時相の仕様は、最短の長さを先に、その長さの中で最小化（長さ優先）
5. 整数の式は状態 0 で測る。未定義の解は対象にしない。どの解も未定義なら最小化せず E0368
6. `proven` は UNSAT で確かめたときだけ。時間切れなら最良の解を `proven: false`・`status` はそのまま
7. `--next` は最適な解だけ。`explore` の元は最小の解で、別の解は目的を課さない
8. `--certify`・`check inductive`・`check deadlock`・`unbounded steps` は断る。Lean・Alloy は無視
9. コマンドライン `--minimize`・`--maximize`（ソースを置き換える）、MCP の `check` の `minimize`・`maximize`
10. 診断コード `E0365`〜`E0369`、結果 JSON の `minimized`

### 22.8 テスト

- `crates/uso800-core/tests/minimize.rs`: **総当たり**。目的を外した同じコマンドを、対称性の除去なしで `solve_many` に全部数えさせ（解の数が 4000 を超える仕様は飛ばす）、解ごとに目的の値を**テスト側で数え直して**（`atoms` は `Instance` から、整数の式は評価器で）、真の最小・最大（辞書式・最大化を含む）を求め、`minimize` つきの結果（対称性の除去あり・なし）の `minimized.value`・`proven` と突き合わせる。同時に、`--next` 相当が最適な解だけを（総当たりと同じ数だけ）返すこと、返した解の値が最適であることを確かめる。静的の乱択 40 仕様（総当たりできたコマンド 94）、整数の乱択 20 仕様（75）、時相の乱択 20 仕様（76）、手書きの題材（一般・`one sig`・enum・`extends`・整数・時相・`inst`・全解が未定義）
- `crates/uso800-core/tests/minimize_fixtures.rs`・`tests/minimize_specs/*.uso`: 題材 3 件（15 コマンド）の状態・目的の値・`proven` が `// expect:`・`// value:` どおり。対称性の除去の有無でも同じ。`scripts/alloy-diff.mjs` の `existing` にも入っていて、Alloy 側は目的を無視する（3 bits の整数の最大化は、`2 + 2` が桁あふれするので 3）
- `crates/uso800-core/tests/minimize_syntax.rs`: 構文（予約語にしないこと・`inst` の宣言との区別）、型検査の診断（E0365〜E0367）、E0368、`inst` の下界・上界、結果 JSON の形、`set_certify` の断り
- `crates/uso800-cli/tests/minimize_cmd.rs`・`crates/uso800-mcp/tests/minimize.rs`: CLI・MCP の結果 JSON とテキスト、`--minimize`・`--maximize`、診断と断り、`--next`、`explore`、`--unbounded`、`inst`、**時間切れ**（`tests/fixtures/hard_minimize.uso`: 鳩の巣。最良の解 11 には届くが「12 個目は入らない」の確認が重いので、`--timeout 3` で `proven: false`・`status: sat`・E0902）
- **変異テスト**: 原子の数の回路（存在するゲートの 1 つを落とす）を壊すと、総当たりのテストが落ちることを確かめた。比較（`<` を `<=` に）を壊すと、改善の検査（`internal_error`）で止まって落ちる

### 22.9 既知の限界

- 最小は有界の範囲の中だけ。範囲を広げた結果は保証しない
- 目的は状態 0 の値（`atoms` だけ、全状態の存在を見る）。トレース全体を通した整数の目的（「どこかの状態で最大」など）は書けない
- 反復は、いまの値より良い値を assumption で探す線形の探索。値の範囲が大きい整数の目的（ビット幅が大きい）では、反復の数が多くなることがある（各回は、前の解より真に良い値に跳ぶ）
- `--certify` と組み合わせられない。「これより小さい解はない」の証明書は未対応

## 23. 参照の仕様に対するテスト（`--against`・変異。Round 26）

Forge の「隠した正解（wheat）に対するテスト」（調査は `docs/research/12-forge.md` の F4、`15-round18-summary.md`）と、Examplar の変異（chaff。論文は wheat しか使っていない）の考え方を入れた。**構文は足さない**。`uso800 test spec.uso --against reference.uso`（MCP の `test` の `against`・`against_path`）が、`spec.uso` に書いたテストを、仕様自身と、人が承認した参照の仕様の両方で実行して、結果が一致するかをテストごとに報告する。AI が書いた仕様が、人が承認した意図からずれていないかを、証拠つきで見せる（`diff_spec` は assert・invariant・init の強さの変化、こちらはテストを通した振る舞いの食い違い。補い合う）。細部は **[案]**。

### 23.1 比べるもの

- 対象は `spec.uso` の `example`・`test expect`・`assert P is … Q`・`test suite for P { … }` の中のもの（テスト 1 件ごと）。`run`・`check`・`inst` の宣言そのものは対象にしない
- 各テストを、仕様の側（そのまま `uso800 test` と同じ）と参照の側で解き、結果（`pass`・`fail`・`skipped`）を比べる。判定は 4 つ:

| `verdict` | 意味 | 終了コード |
|---|---|---|
| `agree` | 両側で同じ結果（どちらも通る・どちらも通らない） | 0 |
| `disagree` | 片方は通り、片方は通らない | 1 |
| `inconclusive` | どちらかが決着しなかった（時間の上限・未対応など） | 3 |
| `unresolved` | 参照の側で実行できない（名前・型が合わない。23.2） | 2 |

- 終了コードは、全テストのいちばん大きい値（仕様か参照が読めないときは 2）。**両側で通らない**テストは `agree`（テストの誤りは `uso800 test` が教える。参照からのずれではない）。変異（23.4）が生き残っても終了コードは変えない
- `disagree` のときの `direction`（このテストの式についての向き。仕様全体の強さではない）: `spec_allows_more`（参照が許さない解を仕様は許す。`sat` 系で仕様だけが通る・`unsat` 系で参照だけが通る）、`spec_allows_less`（参照が許す解を仕様は許さない）。`sat` 系は `is sat`・`example`・`consistent with`、`unsat` 系は `is unsat`・`is theorem`・`sufficient`・`necessary`・`inconsistent with`
- 証拠（`witness`）: 食い違ったとき、解（インスタンス・トレース）を持つ側の結果。`sat` 系は通った側、`unsat` 系は通らなかった側（`side` が `spec` か `reference`）。その側の仕様の解として自己検査（評価器）を通っている。「仕様では通るが参照では通らない」なら、仕様が参照の意図を外しているか、テストが意図を外している

### 23.2 名前の解決（[案]）

テストは仕様のソースのまま参照に**移植**して解く。移植先は、参照のソースから自分のテスト・`example` を空白にしたもの。移植の単位は、`example` 1 つ・`assert P is … Q` 1 つ・`test expect` の中の 1 件（`test suite for P { … }` の中のものは、その `test suite` で包む）。1 件の誤りで、ほかのテストを止めない。

- テストが使う述語・関数・sig・フィールド・enum の値などの名前は、**参照の宣言**に解決する。仕様に同名の宣言があっても、参照のものを使う（これが「参照に対して流す」の意味）
- 仕様にだけある補助の**述語・関数・`let`・`inst`**は、テストから名前でたどれるもの（呼ばれるものを呼ぶものまで）を、参照に同じ名前の宣言（sig・フィールド・述語・操作など何でも）がなければ、そのまま持ち込む。名前が参照にもあれば持ち込まず、参照のものが使われる
- 参照にない名前（型検査の `E0303`・`E0307`）は `E0370`、それ以外の型の誤り（引数の数・スコープ・式の型など）は `E0371`（どちらもそのテストだけが `unresolved`。診断の位置は仕様のファイル。「参照では [E0303] …」と、参照の側の診断を添える）
- 引数の数は同じで、述語・関数の引数・戻り値の**型の書き方**が仕様と参照で違う（`pred about[x: User]` と `pred about[d: Doc]` など）ときは、型検査が通るので実行するが、そのテストに警告 `E0371` を付ける（参照の宣言で解く）
- 仕様にテストがないときは警告 `E0373`

### 23.3 時相・`inst`・時間の上限

- 時相のテスト（`for 2 but 4 steps`・`always`・`eventually`・操作の発生）は、そのまま参照の `var`・`action` に対して解く。証拠はトレース
- テストのスコープの `inst 名前` も移植する。仕様にだけある `inst` は持ち込み、参照にもある名前は参照のものを使う
- `--timeout SEC`（MCP は `timeout_seconds`）は、これまでどおり**テスト 1 件ごと**（仕様の側・参照の側・変異ごとのテストのそれぞれに、新しい期限）。決着しなかった件は `inconclusive`

### 23.4 変異（chaff。[案]）

`--mutants N`（1〜200。MCP は `mutants`）と `--seed S`（既定 0）で、参照の仕様を小さく変えた変異を N 個まで作り、仕様のテストが見つけるかを測る。

- 変異の対象は参照の `init`・`invariant`・`pred`・`fun`・`action`・`let` の本体と、sig・フィールドの多重度。`assert`・`check`・`run`・テストは変えない。文書の順に候補を並べ、種で決まる並べ替えで選ぶ（同じ入力・同じ種なら同じ変異）。型検査を通らない候補は捨てる（`invalid`）
- 種類（`operator`）: `drop_conjunct`（ブロックの 1 つを常に真にする）・`drop_and_lhs`・`drop_and_rhs`・`swap_connective`（`and`↔`or`・`implies`↔`iff`）・`swap_comparison`（`=`↔`!=`・`<`・`<=`・`>`・`>=`・`in`↔`=`）・`swap_setop`（`+`・`&`・`-`・`++`）・`drop_negation`・`swap_quantifier`（`all`・`some`・`no`・`lone`・`one`）・`swap_multiplicity`（式の多重度）・`swap_temporal`（`always`↔`eventually`・`after` を外す）・`drop_closure`・`int_off_by_one`・`field_multiplicity`・`sig_multiplicity`
- **殺す**: 参照で合格するテストのどれかが、変異した参照で不合格になること（参照で通らないテストは数えない。`baseline_tests` が合格するテストの数）。決着しなかったテストは数えず、`inconclusive_tests` に数を出す。最初に殺したテストで止める（`killed_by`）
- 殺せなかった変異は `survived`。**意味が変わらない変異（等価な変異）かもしれない**ので、出力は「殺せなかった（等価かもしれない）」と書く。等価かどうかを安く見分ける方法はないので、判定しない（`note: "not_killed_may_be_equivalent"`）。参照で通るテストがなければ警告 `E0374`、変異できる所がなければ警告 `E0375`、個数が範囲外なら `E0376`（使い方の誤り）
- スコア `killed / tested` は、テストの質の目安（弱いテストは変異を見逃す）。参照が正しいことは保証しない

### 23.5 診断

| コード | 種類 | 意味 |
|---|---|---|
| `E0370` | エラー | テストが使う名前が参照の仕様にない（そのテストは `unresolved`） |
| `E0371` | エラー・警告 | 名前はあるが、参照の宣言と合わない使い方（エラー: `unresolved`）。引数の型の書き方だけが違うときは警告 |
| `E0372` | エラー | 参照の仕様自身に構文・型のエラーがある（参照の診断が続く。終了コード 2） |
| `E0373` | 警告 | 仕様にテストが 1 つもない |
| `E0374` | 警告 | 参照で合格するテストがなく、変異を殺せない |
| `E0375` | 警告 | 参照から型検査を通る変異を作れない |
| `E0376` | エラー | `--mutants`・`mutants` が 1〜200 の外（CLI は使い方の誤り 64） |

### 23.6 [案]・確認したいこと

1. 名前の解決: テストは参照の宣言に解決する。仕様にだけある補助（述語・関数・`let`・`inst`）は、参照に同じ名前がなければ持ち込む。引数の数以外の型の違い（型の書き方）は警告にとどめて実行する
2. 両側で通らないテストは `agree`（終了コード 0）。生き残る変異も終了コードを変えない。「参照からのずれ」だけを終了コードにする
3. `direction` はテストの式についてだけ言い、仕様全体の強さ（`diff_spec` の分類）とは別
4. 変異の種類と、等価かもしれない変異の扱い（判定しない・注意を出す）。変異は参照の本体だけで、`assert` は変えない
5. 変異の個数の上限 200・最初に殺したテストで止めること

### 23.7 テスト

- `tests/against.rs`・`tests/against/*`（core）: 手で決めた答えの対（同じ・弱い・強い・比べられない・時相・`inst`）。証拠は、`example` に直して別の道で解いて、その側の仕様の解で、もう一方の仕様では解でないことを確かめる。名前の解決（E0370・E0371・E0372・E0373・仕様にだけある補助）、変異（同じ種で同じ・型検査を通る・弱いテストが見逃す・強いテストが殺す）、時間の上限
- `crates/uso800-cli/tests/against_cmd.rs`: 終了コード・JSON・テキスト（遊び心と `--plain`）・使い方の誤り・変異
- `crates/uso800-mcp/tests/against.rs`: MCP の入出力と、`diff_spec` との突き合わせ（`invariant`・`init` を種で書き換えた 60 組。`diff_spec` が「項目がすべて `same_in_scope`」なら、テストはすべて一致する。27 組が一致、28 組が食い違い）
- テストの確かめ: 食い違いの判定をわざと壊す（すべて `agree` にする・向きを逆にする・変異を殺す判定を壊す）と、テストが落ちる

## 24. 設計の詳細化（`refines`・`check refinement`）（Round 29）

設計（具象）が仕様（抽象）の許す動きしかしないかを、有界で調べる（根拠と全体の設計は [impl-design.md](impl-design.md) の 1〜2 章、調査は [research/18-design-verification.md](../research/18-design-verification.md)）。ユーザーが作ることを決め、写像は関数に限り、有界から始めると決めた（decisions.md の Round 28）。**この章の細部（構文・名前・書き下ろしの形）は、実装で決めた [案]**。

### 24.1 書き方

```uso
// order-2phase.uso（具象: 支払いを承認と確定の 2 段に分けた設計）
enum CStatus { CUnpaid, CAuthorized, CCaptured, CShipped, CCancelled, CVoided }
sig Item {}
sig Order { items: some Item, var cs: one CStatus, var cref: lone Order }

refines "order.uso" as A {
  map Order.status[o]   = absStatus[o.cs]    // 抽象の var フィールドを、具象の式で決める
  map Order.refunded[o] = o.cref
  action auth[o]    simulates A.pay[o]       // 具象の操作 → 抽象の操作（引数の対応）
  action capture[o] stutters                 // 抽象にとっては 何も変えない遷移
  action ship[o]    simulates A.ship[o]
  action void[o]    simulates A.cancel[o]
  action cancel[o]  simulates A.cancel[o]
  action refund[o]  simulates A.refund[o]
}

fun absStatus[s: CStatus]: A/Status {          // 抽象の名前は `別名/名前`
  (s = CUnpaid => A/Unpaid else s in CAuthorized + CCaptured => A/Paid else
   s = CShipped => A/Shipped else A/Cancelled)
}
// …具象の init・action…
check refinement for 2 Order, 2 Item, 8 steps
```

- [案] `refines "パス" as 別名 { 項目… }`: ファイルに 1 つだけ（2 つ目は `E0440`）。パスは、仕様のファイルのあるフォルダからの相対（`open` と同じ規則。`..`・絶対パス・`\`・`:` は `E0810`。`.uso` は書いても書かなくてもよい）。ブラウザ（WASM）のように 1 ファイルしか扱えない環境では `E0808`。抽象の仕様に `refines` があるものは `E0440`（連鎖は 1 段ずつ別々に調べる）。別名が `open` の別名とぶつかるときも `E0440`
- [案] `refines`・`map`・`simulates`・`stutters` は**予約語にしない**（`refines` は次が文字列のとき、`map` は `refines` の中の項目の頭、`simulates`・`stutters` は `action 名前[引数]` の次のときだけ特別に読む。`fair`・`inst` と同じ流儀）。`as` も同じ
- [案] `map シグ.フィールド[x] = 式`: 抽象の `var` フィールド 1 つを、具象の式で決める。`x` は持ち主の原子（省くと名前は `this`）。式は具象の名前で書き、値は抽象のフィールドの型に入る集合（`one` のフィールドなら 1 つの原子）。写像は**関数**（持ち主ごとに値が 1 通りに決まる）。関係の写像（後ろ向きのシミュレーション・予言変数）は扱わない
- [案] `action 具象の操作[名前…] simulates 別名.抽象の操作[式…]` / `stutters`: 具象の操作の引数に付ける名前（宣言の引数と順に対応）と、抽象の操作の引数の式（具象の名前で書く）。**具象のすべての操作に**どちらかが要る（抜けは `E0442`。黙ってstuttering扱いにはしない）
- [案] `check refinement for スコープ`: 責務ごとの `check` に展開される（24.3）。`refinement` という名前の表明が仕様にあれば、そちらの `check` として読む（`refines` があっても、`check refinement` は表明の名前を優先）

### 24.2 名前の対応

- **sig**: 抽象の sig のうち、具象に**同じ名前の sig** があるものは、同じ原子の集まりとして重ねる（スコープも具象の指定がそのまま効く）。具象にない抽象の sig・enum・enum の値・述語・関数・マクロは、`別名/名前`（`A/Paid`）の名前で具象の仕様に取り込まれる（具象の名前とはぶつからない。具象の式からも `A/Paid` と書いて参照する）
- **フィールド**: 重ねた sig の抽象のフィールドは、具象の sig には足さない。抽象の `var` フィールドには `map` が要る（抜けは `E0441`）。抽象の静的なフィールドは、具象の同じ sig に同じ名前のフィールドがあればそれ（型は検査で食い違いが出る）、なければ `map` が要る（`E0441`）。`map` の対象が抽象にない・重なる sig でない・同じ対象への 2 回目は `E0441`
- 抽象の式の `x.f`・`x.f'`・裸の `f` は、`map` の式を値とする関数 `refine/map/シグ.f[x]` の呼び出し（`'` なら呼び出し全体を `'` で包む）に書き換わる。同じ名前のフィールドが `map` のないほかの sig にもあると、書き換えを決められないので `E0444`
- 抽象の `init`・`invariant`・述語・関数は、具象の系には**加わらない**（責務の式の材料としてだけ使う）。抽象の `action` は、本体とフレームを `A/操作`、ガード（本体のうち `'`・時相の演算子・操作の発生を含まない連言）を `A/操作$guard` として述語に書き下ろす。フレームは抽象の仕様の型検査が決めたもの（3.10.1）を、`map` の関数で読み直す
- 抽象の `assert`・`check`・`run`・`option`・テストは使わない

### 24.3 責務

具象の系（具象の `init`・`invariant`・遷移）の上で、各責務を `always` の表明として調べる。表明は、操作の発生 `c[o]`（21 章。「遷移が `c` の本体とフレームを満たす」）で、どの具象の操作の 1 回の遷移かを言う。

| 責務 | 表明の名前 | 式 |
|---|---|---|
| `INIT` | `refine/INIT` | 抽象の `init`（写した状態で。具象の `init` のもとで成り立つ） |
| `INV` | `refine/INV/名前` | `always` 抽象の `invariant`。`map` ごとに `refine/INV/シグ.フィールド`（写した値が型に入り、`one`・`lone`・`some` の多重度を満たす） |
| `GRD` | `refine/GRD/c@別名.a` | `always all 引数 \| c[引数] implies A/a$guard[式…]` |
| `SIM` | `refine/SIM/c@別名.a` | `always all 引数 \| c[引数] implies A/a[式…]`（本体とフレーム） |
| `SIM`（stuttering） | `refine/SIM/c@stutter` | `always all 引数 \| c[引数] implies`（写した抽象の `var` がすべて変わらない） |
| `EN` | `refine/EN` | `always ((どれかの抽象の操作のガードが成り立つ) implies (どれかの具象の操作のガードが成り立つ))` |

- 操作の発生（21 章）は、遷移が選んだ操作を 1 つに決めない。同じ遷移が 2 つの具象の操作の発生になるときは、**両方の**責務を満たす必要がある（片方だけを選んだ解釈にはしない）。2 つの操作が同じ遷移を許し、抽象への対応が違うなら、`GRD`・`SIM` のどちらかが破れる
- 何も起きない遷移（stuttering）は、具象の状態が変わらないので、写した抽象の状態も変わらない。`map` は具象の状態だけで決まる関数なので、責務は要らない
- `EN` のガードは、本体のうち `'` などを含まない連言だけで見る（`check deadlock` と同じ近似。ガードを満たしても本体を満たす次の状態があるとは限らない）。抽象の操作がない・具象の操作がないときは `EN` を作らない
- 責務は、`init` を持たない抽象なら `INIT` を作らない。ほかの責務も、対象がなければ作らない
- 責務の `check` は、上の順（`INIT`、`INV`、操作ごとの `GRD`・`SIM`、`EN`）に並ぶ。スコープ（`for … N steps`）は、すべての責務に同じものが付く。結果は責務ごとに出る（`--cmd 'refine/GRD/ship@A.ship'` で 1 つだけ選べる）
- どの具象の操作にも `simulates` されない抽象の操作があると警告 `E0445`（`EN` が、起こせる状態なら具象も何か起こせるかを見る）

### 24.4 断るもの

- `check refinement` に `unbounded steps`・`minimize`・`maximize`、`check inductive refinement`: `E0443`（無界の詳細化は、今のところ扱わない）
- 抽象の `var sig`、矢印の型・`seq` の `var` フィールドへの `map`、抽象の `invariant`・述語・関数の中の操作の発生（抽象の操作は具象の系に加わらない）、重ねない抽象の sig の `var` フィールド: `E0444`
- Lean への書き出し: `E0603`（範囲外）。責務の表明が操作の発生を使うため
- 公平性（`fair action`）と活性（`LIVE`）は扱わない（抽象の `fair` は無視する）

### 24.5 結果

責務ごとの結果 JSON に、`refinement` が付く（[counterexample-json.md](counterexample-json.md) の 12 章）。反例のとき、破れた状態の番号と、具象の状態を `map` で写した抽象の状態、その 1 回の遷移の操作の引数が入る。CLI の表示は、見出しを `# check refinement GRD ship → A/ship` の形にし、反例の説明に責務の名前と操作の対を出す。どこまで調べたか（スコープと `steps`）は、これまでどおり結果の `bounds` と表示に出る。

### 24.6 診断

| コード | 種類 | 意味 |
|---|---|---|
| `E0440` | エラー | 宣言の誤り（`refines` が 2 つ・抽象の仕様に構文・型の誤り・別名がぶつかる・連鎖） |
| `E0441` | エラー | `map` の誤り（抜け・重複・対象がない・重ねられない sig） |
| `E0442` | エラー | 具象の操作の対応の誤り（`simulates`・`stutters` の抜け・抽象の操作がない・引数の数・別名） |
| `E0443` | エラー | `check refinement` と組み合わせられない指定 |
| `E0444` | エラー | まだ扱えない形 |
| `E0445` | 警告 | どの具象の操作にも `simulates` されない抽象の操作がある |
| `E0801`・`E0808`・`E0810` | エラー | 抽象の仕様のファイルがない・開けない環境・パスの形（`open` と同じ） |

### 24.7 実装した細部（[案]）

- 展開は、構文解析と `open` の展開のあと、型検査の前（`uso800_core::refine`）。型検査・翻訳・求解・結果の組み立ては、書き下ろした宣言（`fun`・`pred`・`assert`・`check`。位置は `refines` の宣言に寄せる）だけを読む。新しい意味は、型検査より先には足していない
- 書き下ろした名前は、接頭辞 `refine/`（写像の関数 `refine/map/…`・責務の表明・ガードの述語）と `別名/`（抽象の名前）で、利用者の名前とはぶつからない
- 見本は `examples/design/order-2phase.uso`（反例なし）。使い方は [guide/refines-howto.md](../guide/refines-howto.md)

### 24.8 テスト

- `crates/uso800-cli/tests/refines_cmd.rs`: 見本が全責務で反例なし、わざと誤った版で `GRD`・`SIM`（効果・フレーム・stuttering）・`INIT`・`INV`・`EN` がそれぞれ破れる、JSON の形、表示、診断（`E0440`〜`E0445`・`E0801`・`E0810`）、Lean の範囲外、無界の断り
- `crates/uso800-mcp/tests/refines.rs`: MCP の `check`（`path`）で同じ結果になる
