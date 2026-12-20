# 2. 入門

この章では、リポジトリに入っている 2 つの題材を、実際に動かしながら読みます。仕様を書き、uso800 に「嘘」（反例）を探させ、見つかった反例を読んで仕様を直す、という流れを 1 周します。

- **権限の仕様**（`examples/perm.uso`）: 時間の流れがない、**構造**の仕様です。反例の読み方と、仕様の直し方を覚えます
- **注文の仕様**（`examples/order.uso`）: 状態が変わっていく、**振る舞い**の仕様です。トレース（状態の流れ）の反例と、公平性（「起こせる操作はいつか起こる」という仮定の一種）を覚えます

分からない言葉が出てきたら、リンク先の[用語集](glossary/README.md)を引いてください。この章の出力は、どれも実際に動かしたものです。

[仕様書の目次へ戻る](README.md)

## 2.1 uso800 を用意する

uso800 は Rust で書かれた、1 つの実行ファイルです。Rust（`cargo`）が入っていれば、このリポジトリの中で次のように入れられます。

```sh
cargo install --path crates/uso800-cli
```

入れずに試すなら、`cargo build --release -p uso800-cli` でビルドして、`target/release/uso800` を使ってください。

この章では、作業用のフォルダに題材をコピーして使います。題材を書き換えても、リポジトリの元のファイルは変わりません。

```sh
mkdir uso800-tutorial && cd uso800-tutorial
cp ../examples/perm.uso ../examples/order.uso .
```

（`../examples/` の部分は、リポジトリの場所に合わせてください。）

## 2.2 はじめての仕様を読む（perm.uso）

`perm.uso` は、社内の文書を「誰が読めるか」を決める権限の仕様です。ユーザーはロール（役割）を持ち、ロールは権限を与え、文書は「この権限があれば読める」と決まっています。

```uso
sig Perm {}

sig Role {
  grants: set Perm,
  parent: lone Role,           // 親ロールの権限を受け継ぐ
}

abstract sig User {
  roles: set Role,
}
sig Staff extends User {}
one sig Admin extends User {}

enum Level { Public, Internal, Secret }

sig Doc {
  level: one Level,
  readable: set Perm,          // この文書を読める権限
}
```

前半は「どんな**もの**があり、どう**つながる**か」の宣言です。

| 書き方 | 意味 | 用語集 |
|---|---|---|
| `sig Perm {}` | 「権限」という種類のものがある | [sig](glossary/02-language.md#sig) |
| `grants: set Perm` | ロールは権限を何個でも（0 個も）与える | [フィールド](glossary/02-language.md#field)・[多重度](glossary/02-language.md#multiplicity) |
| `parent: lone Role` | ロールは親のロールを 0 個か 1 個持つ | [多重度](glossary/02-language.md#multiplicity) |
| `abstract sig User` | ユーザーは、必ず `Staff` か `Admin` のどちらか | [sig](glossary/02-language.md#sig) |
| `one sig Admin` | `Admin` はちょうど 1 人 | [sig](glossary/02-language.md#sig) |
| `enum Level { … }` | 機密の段階は `Public`・`Internal`・`Secret` の 3 つだけ | [enum](glossary/02-language.md#enum) |
| `level: one Level` | 文書は段階をちょうど 1 つ持つ | [多重度](glossary/02-language.md#multiplicity) |

図にすると、こうなります（矢印はフィールド）。

```mermaid
flowchart LR
  Staff["Staff"] -.->|"の一種"| User["User"]
  Admin["Admin（1 人だけ）"] -.->|"の一種"| User
  User -->|"roles"| Role["Role"]
  Role -->|"parent（0〜1 個）"| Role
  Role -->|"grants"| Perm["Perm"]
  Doc["Doc"] -->|"readable"| Perm
  Doc -->|"level（ちょうど 1 つ）"| Level["Level<br/>Public・Internal・Secret"]
```

後半は、**ルール**と**確かめたいこと**です。

```uso
invariant NoRoleCycle {
  no r: Role | r in r >> ^parent  // ロールの継承は循環しない
}

// ロールが持つ権限（親から受け継いだぶんも含む）
fun effective[r: set Role]: set Perm { r >> *parent >> grants }

fun perms[u: User]: set Perm { effective[u.roles] }

pred canRead[u: User, d: Doc] { some perms[u] & d.readable }

invariant AdminHasAll {
  all p: Perm | p in perms[Admin]
}

invariant SecretNeedsPerm {
  all d: Doc | d.level = Secret implies some d.readable
}

// 嘘かもしれない仕様: 「Staff は Secret の文書を読めない」
assert StaffCannotReadSecret {
  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]
}

check StaffCannotReadSecret for 4, 3 bits
run { some s: Staff, d: Doc | canRead[s, d] } for 3
```

| 書き方 | 意味 | 用語集 |
|---|---|---|
| `invariant NoRoleCycle { … }` | いつも守られている**前提**（ロールの親をたどって自分に戻ってこない） | [fact と invariant](glossary/02-language.md#fact) |
| `r >> ^parent` | `r` から `parent` を 1 回以上たどって着くロール全部 | [結合](glossary/01-basics.md#join)・[推移閉包](glossary/01-basics.md#closure) |
| `r >> *parent >> grants` | `r` 自身と、その親・親の親…が与える権限全部（`*` は 0 回以上） | [推移閉包](glossary/01-basics.md#closure) |
| `fun`・`pred` | 名前を付けた式（`fun`）と、名前を付けた条件（`pred`） | [pred と fun](glossary/02-language.md#pred-fun) |
| `some e` | 式 `e` が**空でない**（1 つ以上ある） | [多重度](glossary/02-language.md#multiplicity) |
| `a & b` | `a` と `b` の**共通部分**（両方に入っているもの） | [関係論理](glossary/01-basics.md#relational-logic) |
| `a in b` | `a` が `b` に**含まれる** | [関係論理](glossary/01-basics.md#relational-logic) |
| `all s: Staff, d: Doc \| …` | すべての Staff `s` と、すべての文書 `d` について | [量化子](glossary/02-language.md#quantifier) |
| `assert StaffCannotReadSecret` | **確かめたいこと**。「Staff は Secret の文書を読めない」 | [表明（assert）](glossary/02-language.md#assert) |
| `check … for 4, 3 bits` | 表明を破る例を探す。sig ごとに原子を 4 個まで、整数は 3 ビット | [コマンド](glossary/02-language.md#command)・[スコープ](glossary/02-language.md#scope) |
| `run { … } for 3` | 条件を満たす例を探す。sig ごとに原子を 3 個まで | [コマンド](glossary/02-language.md#command) |

`invariant` と `assert` の違いが大事です。`invariant` は「そうなっている」と**仮定する**ルール、`assert` は「そうなっているはず」と**確かめたい**ことです。

`check` は、すべての `invariant` を守りながら、`assert` だけを破る[インスタンス](glossary/01-basics.md#instance)を探します。見つかれば、それが[反例](glossary/01-basics.md#counterexample)です。

## 2.3 反例を探す（check）

```sh
uso800 check perm.uso
```

```text
# check StaffCannotReadSecret
嘘はっけん！ StaffCannotReadSecret は守られていません
  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4（有界の検査です）

  原子:
    Perm   P0 P1 P2 P3
    Role   R0 R1 R2 R3
    Staff  S0 S1
    Admin  Admin
    Level  Public Internal Secret
    Doc    D0 D1 D2
  関係:
    grants    R0 -> P1, R0 -> P2, R0 -> P3, R1 -> P0, R2 -> P0, R2 -> P3, R3 -> P0, R3 -> P2
    parent    R2 -> R0
    roles     Admin -> R0, Admin -> R1, S0 -> R1, S1 -> R0
    level     D0 -> Secret, D1 -> Public, D2 -> Public
    readable  D0 -> P0

  s = S0、d = D0 のとき StaffCannotReadSecret が成り立ちません
  どの項がうそ？
    真  d.level = Secret
    偽 <-  not canRead[s, d]
    真  canRead[s, d]
  （perm.uso:45  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]）
```

「嘘はっけん！」は、表明を破るインスタンスが見つかった、という意味です。上から順に読みます。

1. **スコープ**: どこまで調べたかです。`Perm 4` は「権限は 4 個まで」という意味です。`User 4` は Staff と Admin を合わせて 4 人まで、`Level 3` は enum なのでちょうど 3 個です。「有界の検査です」は、この大きさの中だけを調べた、という意味です（[有界の検査](glossary/03-checking.md#bounded)）
2. **原子**: このインスタンスにある「もの」の一覧です（[原子](glossary/01-basics.md#atom)）。`P0`〜`P3` は権限、`S0`・`S1` は Staff です。スコープは上限なので、文書は 4 個までのうち 3 個だけ使っています
3. **関係**: フィールドの中身です。`R1 -> P0` は「ロール R1 は権限 P0 を与える」という 1 つの[組](glossary/01-basics.md#tuple)です
4. **値**: 表明の `all s, d` のうち、`s = S0`・`d = D0` で破れた、ということです
5. **どの項がうそ？**: 表明の中の項（式の部分）ごとの値です（[部分式の値](glossary/03-checking.md#subterms)）。`<-` の付いた `not canRead[s, d]` が偽、つまり「S0 は D0 を読めてしまう」が原因です

関係を、関係するところだけ図にすると、理由が見えます。

```mermaid
flowchart LR
  S0["S0（Staff）"] -->|"roles"| R1["R1"]
  R1 -->|"grants"| P0["P0"]
  D0["D0（Secret）"] -->|"readable"| P0
```

Staff の S0 がロール R1 を持ち、R1 が権限 P0 を与え、Secret の文書 D0 は P0 で読めます。どのルールも破っていないので、「Staff は Secret の文書を読めない」は**この仕様では成り立たない**のです。仕様のどこにも「Staff に Secret を読む権限を渡してはいけない」と書いていないからです。

`check` の終了コードは、反例が見つかったら `1`、見つからなければ `0` です。表示を真面目にしたいときは `--plain` を付けます（「嘘はっけん！」が「違反:」になります）。

## 2.4 反例を調べる（eval）

反例の上で、好きな式の値を聞けます。`s`・`d` には、反例の値（S0・D0）が入っています。

```sh
uso800 eval perm.uso --expr "canRead[s, d]"
uso800 eval perm.uso --expr "s.roles"
uso800 eval perm.uso --expr "perms[s]"
uso800 eval perm.uso --expr "d.readable"
```

```text
canRead[s, d] = true
s.roles = {R1}
perms[s] = {P0}
d.readable = {P0}
```

`perms[s]`（S0 の権限）と `d.readable`（D0 を読める権限）が、どちらも `{P0}` で重なっています。`--expr` を付けずに `uso800 eval perm.uso` とすると、式を 1 行ずつ打てる対話の画面になります。

## 2.5 仕様を直す

反例が出たときの直し方は、2 つあります。**表明がまちがっている**（本当は Staff も読めてよい）なら、表明を直します。**ルールが足りない**（Staff に Secret を読む権限を渡してはいけない）なら、ルールを足します。

ここでは、ルールが足りなかったことにします。`perm.uso` の `check` の行の前に、次のルールを足してください。

```uso
// 直し 1: Staff のロールは、Secret の文書を読む権限を与えない
invariant StaffRolesNoSecret {
  all s: Staff, d: Doc | d.level = Secret implies no s.roles.grants & d.readable
}
```

`s.roles.grants` は「`s` のロールが与える権限」、`&` は共通部分、`no` は「空である」です。もう一度 `check` します。

```sh
uso800 check perm.uso
```

```text
# check StaffCannotReadSecret
嘘はっけん！ StaffCannotReadSecret は守られていません
  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4（有界の検査です）

  原子:
    Perm   P0 P1 P2 P3
    Role   R0 R1 R2 R3
    Staff  S0 S1
    Admin  Admin
    Level  Public Internal Secret
    Doc    D0 D1
  関係:
    grants    R1 -> P1, R1 -> P2, R1 -> P3, R2 -> P0, R3 -> P0, R3 -> P3
    parent    R0 -> R2, R1 -> R2
    roles     Admin -> R1, Admin -> R2, S1 -> R0
    level     D0 -> Secret, D1 -> Public
    readable  D0 -> P0, D0 -> P2, D0 -> P3, D1 -> P3

  s = S1、d = D0 のとき StaffCannotReadSecret が成り立ちません
  どの項がうそ？
    真  d.level = Secret
    偽 <-  not canRead[s, d]
    真  canRead[s, d]
  （perm.uso:45  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]）
```

まだ反例があります。今度は S1 です。図にします。

```mermaid
flowchart LR
  S1["S1（Staff）"] -->|"roles"| R0["R0（自分では何も与えない）"]
  R0 -->|"parent"| R2["R2"]
  R2 -->|"grants"| P0["P0"]
  D0["D0（Secret）"] -->|"readable"| P0
```

S1 のロール R0 は、自分では権限を何も与えません。だから「直し 1」は守っています。ところが R0 の**親** R2 が P0 を与えていて、R0 はそれを受け継ぎます。直し 1 は、親から受け継ぐ権限を数え忘れていたのです。

このように、uso800 は「直したつもり」の穴も、具体的な例で見せてくれます。親を 0 回以上たどる `*parent` を使って、受け継いだ権限も数えます。

```uso
// 直し 2: 親のロールから受け継いだ権限も数える
invariant StaffRolesNoSecret {
  all s: Staff, d: Doc | d.level = Secret implies no s.roles >> *parent >> grants & d.readable
}
```

```text
# check StaffCannotReadSecret
嘘は見つかりませんでした（Perm 4・Role 4・User 4・Level 3・Doc 4 のスコープで）
  矛盾の原因: invariant StaffRolesNoSecret（perm.uso:49）、assert StaffCannotReadSecret（perm.uso:45）
```

反例がなくなりました。読むときに、2 つ気をつけてください。

- **「このスコープで」見つからなかった、という意味です**。権限 5 個・ロール 5 個…のインスタンスは調べていません。ただ、仕様の誤りの多くは小さなインスタンスで見つかることが知られています（[小さなスコープの仮説](glossary/03-checking.md#small-scope)）
- **矛盾の原因**は、「反例がない」ことを支えている宣言です（[矛盾の原因](glossary/03-checking.md#core)）。足した `StaffRolesNoSecret` は、表明とほぼ同じ内容です。そのため、矛盾の原因として挙がります。ルールが仕様として正しいか（本当にそういう運用にするか）は、人が決めることです

## 2.6 例を探す（run）

ルールを足しすぎると、どんなインスタンスも作れなくなり、「反例なし」が無意味になることがあります（[空振り](glossary/03-checking.md#vacuous)）。`run` で、「Staff が何かの文書を読める」例がまだ作れるかを確かめます。

```sh
uso800 run perm.uso
```

```text
# run
ほんとの例も見つけました
  スコープ: Perm 3・Role 3・User 3・Level 3・Doc 3（有界の検査です）

  原子:
    Perm   P0
    Role   R0
    Staff  S0
    Admin  Admin
    Level  Public Internal Secret
    Doc    D0
  関係:
    grants    R0 -> P0
    parent    （空）
    roles     Admin -> R0, S0 -> R0
    level     D0 -> Public
    readable  D0 -> P0

  例の値: s = S0、d = D0
```

Staff の S0 が、Public の文書 D0 を読める例です。ルールを足しても、ふつうの使い方はできることが分かりました。`run` の終了コードは、例が見つかったら `0`、見つからなければ `1` です。

別の例も見たいときは `--next N` を付けます。`uso800 run perm.uso --next 2` は 2 つの例を出します。2 つめの見出しは「別の例（2/2）」になります（[インスタンスの列挙と探索](glossary/03-checking.md#next)）。

## 2.7 テストを書く（test expect）

`perm.uso` の最後には、テストが書いてあります。

```uso
test expect {
  adminReadsEverything: { all d: Doc | some d.readable implies canRead[Admin, d] } for 4 is theorem
  cycleImpossible:      { some r: Role | r in r >> ^parent } for 4 is unsat
}
```

`is theorem` は「スコープの中で、いつも成り立つはず」です。`is unsat` は「スコープの中で、満たすインスタンスはないはず」です（[テスト](glossary/02-language.md#test)）。

```sh
uso800 test perm.uso
```

```text
合格  adminReadsEverything  is theorem  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4
      矛盾の原因: invariant AdminHasAll（perm.uso:35）、test adminReadsEverything（perm.uso:57）
合格  cycleImpossible  is unsat  スコープ: Perm 4・Role 4・User 4・Level 3・Doc 4
      矛盾の原因: invariant NoRoleCycle（perm.uso:24）、test cycleImpossible（perm.uso:58）
テスト 2 件: 2 件が合格、0 件が不合格、0 件はおやすみ
```

どちらも合格です。矛盾の原因を見ると、`adminReadsEverything` は `AdminHasAll` のおかげで成り立つと分かります。`cycleImpossible` は `NoRoleCycle` のおかげです。

ルールを消したり変えたりしたときに、テストが壊れて知らせてくれます。

## 2.8 状態が変わる仕様（order.uso）

ここからは 2 つめの題材です。`order.uso` は、注文が「未払い → 支払い済み → 出荷済み」と変わっていく仕様です。

```uso
enum Status { Unpaid, Paid, Shipped, Cancelled }

sig Item {}

sig Order {
  items: some Item,
  var status: one Status,
  var refunded: lone Order,    // 返金済みなら自分自身を指す（簡略化）
}

init {
  all o: Order | o.status = Unpaid and no o.refunded
}

action pay[o: Order] {
  o.status = Unpaid
  o.status' = Paid
}

action ship[o: Order] {
  o.status = Paid
  o.status' = Shipped
}

action cancel[o: Order] {
  o.status in Unpaid + Paid
  o.status' = Cancelled
}

action refund[o: Order] {
  o.status = Cancelled
  no o.refunded
  o.refunded' = o              // status は触れていないので変わらない
}
```

新しく出てくる書き方です。

| 書き方 | 意味 | 用語集 |
|---|---|---|
| `var status: one Status` | 時間とともに変わるフィールド。`var` のない `items` は変わらない | [状態と var](glossary/04-temporal.md#state) |
| `init { … }` | 最初の状態の条件（注文はみな未払いで、返金なし） | [状態と var](glossary/04-temporal.md#state) |
| `action pay[o: Order] { … }` | 状態を 1 つ進める操作。`'` の付かない行は**ガード**（起こせる条件）、`'` の付いた行は次の状態 | [操作（action）](glossary/04-temporal.md#action) |
| `a + b` | `a` と `b` の**和集合**（`Unpaid + Paid` は未払いか支払い済み） | [関係論理](glossary/01-basics.md#relational-logic) |
| 書いていないフィールド | 変わらない（`pay` は `refunded` を変えない） | [フレーム条件](glossary/04-temporal.md#frame) |

操作を図にすると、こうなります。

```mermaid
stateDiagram-v2
  [*] --> Unpaid
  Unpaid --> Paid: pay
  Paid --> Shipped: ship
  Unpaid --> Cancelled: cancel
  Paid --> Cancelled: cancel
  Cancelled --> Cancelled: refund（refunded を立てる）
```

uso800 は、最初の状態から操作を 1 つずつ起こしてできる状態の流れ（[トレース](glossary/04-temporal.md#trace)）を調べます。遷移は、操作を 1 つ起こすか、**何も変えない**（[stuttering](glossary/04-temporal.md#stutter)）かのどちらかです。何も変えない遷移は、いつでも起こりえます。「しばらく誰も何もしない」を表すためです。

確かめたいことは 3 つ書いてあります。

```uso
// 出荷した注文がキャンセルされることはない
assert ShippedIsFinal {
  always all o: Order | o.status = Shipped implies always o.status = Shipped
}

// 嘘かもしれない仕様: 「注文はいつか必ず出荷される」
// キャンセルできるうえ、何も起きないステップ（stuttering）も許すので反例が出るはず
assert EveryOrderShips {
  all o: Order | eventually o.status = Shipped
}

check ShippedIsFinal for 3 Order, 2 Item, 10 steps
check EveryOrderShips for 2 Order, 1 Item, 6 steps
check deadlock for 2 Order, 1 Item, 8 steps     // すべて出荷・返金済みになると何もできない
```

`always` は「これからずっと」、`eventually` は「いつか」です（[時相の演算子](glossary/04-temporal.md#ltl)）。

`10 steps` はトレースの状態の数の上限です（[ステップ数](glossary/04-temporal.md#steps)）。`check deadlock` は表明ではなく、「どの操作も起こせない状態」を探す特別なコマンドです（[デッドロック](glossary/03-checking.md#deadlock)）。

## 2.9 トレースの反例を読む

```sh
uso800 check order.uso
```

コマンドを指定しないと、すべての `check` を順に調べます。

```text
# check ShippedIsFinal
嘘は見つかりませんでした（Status 4・Item 2・Order 3・10 steps のスコープで）
  矛盾の原因: 遷移（action と stuttering）（order.uso:17）、assert ShippedIsFinal（order.uso:40）

# check EveryOrderShips
嘘はっけん！ EveryOrderShips は守られていません
  スコープ: Status 4・Item 1・Order 2・6 steps（有界の検査です）

  static   items: O0=I0
  state 0  status: O0=Unpaid  ← ここから state 0 に戻り続けます
           refunded: （空）

  O0 は Shipped にならないまま、state 0 以降を繰り返します
  （order.uso:46  all o: Order | eventually o.status = Shipped）

# check deadlock
行き止まりはっけん！ 何もできない状態があります
  スコープ: Status 4・Item 1・Order 2・8 steps（有界の検査です）

  static   items: O0=I0
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  pay[o=O0]
           status: O0 Unpaid → Paid
  state 2  ship[o=O0]  ← ここで行き止まり（どの操作も実行できません）
           status: O0 Paid → Shipped

  state 2 では、どの操作も実行できません
```

**ShippedIsFinal** は、注文 3 個・状態 10 個までのトレースで、反例がありませんでした。出荷済みから変える操作がないので、当然の結果です。

**EveryOrderShips** の反例は、状態が 1 つだけです。注文 O0 が未払いのまま、「state 0 に戻り続けます」と出ます。誰も何もしない（stuttering）まま、時間が永遠に続くトレースです。

「いつか必ず」の反例は、このように**輪**を持つトレース（[ラッソ](glossary/04-temporal.md#lasso)）で出てきます。輪の中で一度も出荷されなければ、「いつか出荷される」は成り立ちません。

```mermaid
flowchart LR
  s0["state 0<br/>O0 = Unpaid"] -->|"stuttering（何も変えない）"| s0
```

**deadlock** は、O0 を支払って出荷すると、どの操作も起こせなくなる、と教えてくれます。出荷済みの注文には、もう何もすることがないからです。これが困ることかどうか（「注文の処理が終わった」だけなのか）は、仕様を書く人が決めます。

## 2.10 公平性を足す

EveryOrderShips の反例は、「誰も何もしない」という、少し意地悪なトレースでした。実際のシステムでは、支払いや出荷はいつか行われる、と仮定したいことがあります。この仮定が[公平性](glossary/04-temporal.md#fairness)です。

`order.uso` の `pay` と `ship` の前に `fair` を付けます。

```uso
fair action pay[o: Order] {
  o.status = Unpaid
  o.status' = Paid
}

fair action ship[o: Order] {
  o.status = Paid
  o.status' = Shipped
}
```

`fair action pay[o: Order]` は、「注文ごとに、`pay` を起こせる状態がずっと続くなら、いつか `pay` が起きる」という仮定です。出力の「弱い」は、弱い公平性のことです。起こせる状態が途切れずに続くときだけ、いつか起きると仮定します。起こせたり起こせなかったりを繰り返すときまでは仮定しません。そこまで仮定するのが強い公平性です（[公平性](glossary/04-temporal.md#fairness)）。

```sh
uso800 check order.uso --cmd EveryOrderShips
```

```text
# check EveryOrderShips
嘘はっけん！ EveryOrderShips は守られていません
  スコープ: Status 4・Item 1・Order 2・6 steps（有界の検査です）
  公平性を仮定しています（公平なトレースだけを調べました）: pay（弱い・引数の組ごと）、ship（弱い・引数の組ごと）

  static   items: O0=I0
  state 0  status: O0=Unpaid
           refunded: （空）
  state 1  cancel[o=O0]  ← ここから state 1 に戻り続けます
           status: O0 Unpaid → Cancelled

  O0 は state 1 で cancel されたあと、Shipped になりません
  （order.uso:46  all o: Order | eventually o.status = Shipped）
```

「何もしない」反例は消え、本当の理由が出てきました。**キャンセルされた注文は、出荷されません**。

```mermaid
flowchart LR
  s0["state 0<br/>O0 = Unpaid"] -->|"cancel"| s1["state 1<br/>O0 = Cancelled"]
  s1 -->|"stuttering"| s1
```

キャンセルは正しい機能なので、今度は表明のほうがまちがっています。「いつか出荷か、キャンセルで終わる」に直して、ファイルの最後に足します。

```uso
// 直した表明: 注文はいつか必ず「出荷」か「キャンセル」で終わる
assert EveryOrderEnds {
  all o: Order | eventually o.status in Shipped + Cancelled
}
check EveryOrderEnds for 2 Order, 1 Item, 6 steps
```

```sh
uso800 check order.uso --cmd EveryOrderEnds
```

```text
# check EveryOrderEnds
嘘は見つかりませんでした（Status 4・Item 1・Order 2・6 steps のスコープで）
  公平性を仮定しています（公平なトレースだけを調べました）: pay（弱い・引数の組ごと）、ship（弱い・引数の組ごと）
  矛盾の原因: 遷移（action と stuttering）（order.uso:17）、公平性の仮定（fair action）（order.uso:17）、assert EveryOrderEnds（order.uso:56）
  ほかに関わりうるもの: init（order.uso:13）
```

成り立ちました。結果に「公平性を仮定しています」と必ず出るのは、**仮定つきの結果**だからです。実装が本当に「いつか支払い・出荷する」かどうかは、仕様の外の話です。

## 2.11 結果を JSON と図にする

CLI の表示は人が読むためのものです。プログラムで読むときは `--json` を付けます。JSON が結果のもとになるデータで、CLI の表示・図・ブラウザ版は、どれもここから作っています（[反例 JSON](glossary/08-tools.md#json)）。

```sh
uso800 check order.uso --cmd EveryOrderShips --json > result.json
jq '{status, bounds}' result.json
```

```text
{
  "status": "violation",
  "bounds": {
    "scopes": {
      "Status": 4,
      "Item": 1,
      "Order": 2
    },
    "exact": [
      "Status"
    ],
    "steps": 6,
    "bits": 4,
    "complete": false,
    "fairness": [
      {
        "action": "pay",
        "kind": "weak",
        "per": "argument"
      },
      {
        "action": "ship",
        "kind": "weak",
        "per": "argument"
      }
    ]
  }
}
```

`bounds` が「どこまで調べたか」です。`complete: false` は「スコープの中だけを調べた（すべてを調べたわけではない）」という印で、有界の検査ではいつも `false` です。

この JSON から、Graphviz の図（DOT）を作れます（[DOT](glossary/08-tools.md#dot)）。`--state 1` は、トレースの state 1 の図です。

```sh
uso800 dot result.json --state 1 > state1.dot
dot -Tsvg state1.dot > state1.svg     # Graphviz が入っていれば
```

図をその場で動かして見たいときは、[ブラウザ版](../../web/README.md)も使えます。

## 2.12 まとめ: 終了コード

| コマンド | 0 | 1 | 2 |
|---|---|---|---|
| `check` | 反例なし | 反例あり（デッドロックあり） | 仕様の誤り |
| `run` | 例あり | 例なし | 仕様の誤り |
| `test` | すべて合格 | 不合格あり | 仕様の誤り |
| `eval` | 評価できた | 評価するインスタンスがない | 仕様か式の誤り |

ほかに、時間やメモリの上限に当たったときは `3`、使い方の誤りは `64` です。詳しくは[6 章（コマンドと MCP）](06-commands.md)と、[コマンドの草案](../spec/mcp-cli.md)を見てください。

## 2.13 次に読むもの

- 書き方をもっと知りたい: [用語集の「言語」](glossary/02-language.md)、[文法の草案](../spec/grammar.md)
- 検査の意味（スコープ・帰納性・無界の検査）: [用語集の「検査」](glossary/03-checking.md)
- 時間の流れ（ラッソ・安全性と活性・公平性）: [用語集の「時間と振る舞い」](glossary/04-temporal.md)
- 書いた仕様と、Rust・TypeScript の実装を突き合わせたい: [実装のずれを探す手引き](../guide/implementation-testing.md)
- Claude Code から使いたい: [MCP](glossary/08-tools.md#mcp)・[プラグイン](glossary/08-tools.md#plugin)

[仕様書の目次へ戻る](README.md)
