# 0. はじめに

uso800 とは何か、何ができて何ができないか、どの章から読めばよいかが分かります。uso800 を使うか迷っている人と、これから仕様を書く人のための、いちばん短い入口です。

この章に出る言葉は、リンク先の[用語集](glossary/README.md)で、図と例つきで説明しています。

[仕様書の目次へ戻る](README.md)

## 0.1 uso800 とは何か

uso800（嘘八百）は、ソフトウェアの[形式仕様](glossary/01-basics.md#formal-spec)に潜む「嘘」を探す道具です。ここでいう嘘とは、仕様の中の矛盾や、仕様が言いたかったことに反する具体的な状況のことです。

使い方は 3 つの手順の繰り返しです。

1. 仕様を `.uso` ファイルに書きます。「どんなものがあり、どうつながるか」と「いつも成り立ってほしいこと（表明。`assert` で書きます）」を書きます
2. uso800 に「この仕様に反することは起こらないか」と調べさせます
3. 起こりうるなら、uso800 が具体的な状況を見せます。これが[反例](glossary/01-basics.md#counterexample)です。反例を読んで、仕様かその前提を直します

文章の仕様書は、読む人の頭の中でしか検査されません。形式仕様なら、機械が見落としなく検査して、反例という具体物を返してくれます。

```mermaid
flowchart LR
  spec["仕様<br/>（.uso ファイル）"]
  tool["uso800"]
  ok["反例なし<br/>（どこまで調べたかも出る）"]
  cex["反例<br/>（具体的な状況）"]
  fix["仕様を直す"]
  spec --> tool
  tool --> ok
  tool --> cex
  cex --> fix
  fix --> spec
```

### 反例を見る

`examples/perm.uso` は、文書を誰が読めるかを決める権限の仕様です。「`Staff` は `Secret` の文書を読めない」という表明を調べると、次の反例が返ります。

```text
# check StaffCannotReadSecret
違反: StaffCannotReadSecret
  スコープ: Perm 4, Role 4, User 4, Level 3, Doc 4（有界の検査）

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
  部分式の値:
    真  d.level = Secret
    偽  not canRead[s, d]
    真  canRead[s, d]
  （perm.uso:45  all s: Staff, d: Doc | d.level = Secret implies not canRead[s, d]）
```

これは、スタッフ `S0` がロール `R1` を通じて、`Secret` の文書 `D0` を読めてしまう状況です。仕様の書き漏らし（`Secret` の文書には権限を足さない、という制約がない）が、具体的な 1 つのインスタンスとして見えます。出力の読み方は、[2 章（入門）](02-tutorial.md)で 1 つずつ説明します。

この出力は、`uso800 check perm.uso --plain` の結果です。`--plain` を付けない通常の表示は、少し遊び心のある言い回しになります。JSON と MCP の出力は、いつも真面目な言い方です。

## 0.2 何を土台にしているか

uso800 は、Alloy の考え方を受け継いだ、独自の実装です。Alloy は、仕様の検証でよく知られた道具で、2 つの考え方でできています。

- **関係論理**: 仕様を「もの（[原子](glossary/01-basics.md#atom)）」と、ものどうしの「関係」だけで書きます。データ構造も、権限も、状態の遷移も、同じ書き方で書けます
- **小さなスコープでの探索**: 原子の数に上限（[スコープ](glossary/03-checking.md#small-scope)）を決め、その中のすべてのインスタンスを調べます。調べ方は、仕様を論理式に直して、[SAT ソルバー](glossary/05-internals.md#sat-solver)に解かせるものです

小さなスコープで十分なのは、「仕様の嘘は小さな状況で現れることが多い」という経験則があるからです。権限の例の反例も、ロールが 4 つ、文書が 4 つの状況で見つかりました。

uso800 は、この考え方を Rust で作り直したものです。Alloy の本体は Java で動きますが、uso800 は Java に依存しません。

| 項目 | uso800 の決まり |
|---|---|
| 言語 | Rust。Alloy・Forge などのコードは持ち込まず、論文と文書から自分で実装した |
| 配り方 | Java なしの、単体のバイナリ。WASM（ブラウザで動く形式）にして、ブラウザの中でも動かせる |
| SAT ソルバー | 標準は純 Rust の BatSat。CaDiCaL（C++）は、ビルドの設定で切り替える |
| 文法 | Alloy 風の独自文法。読みやすい書き方とエラーを目指している |

Alloy と意味が同じとは限りません。たとえば、整数の[桁あふれ](glossary/03-checking.md#bits)は、巻き戻さずに、そのインスタンスを除外します。違いは `docs/decisions.md` に記録してあります。

詳しくは、[用語集の「Alloy・Forge・Electrum・Quint」](glossary/08-tools.md#alloy)を見てください。調査は[Round 2（開発の 1 区切りで、経緯は `docs/decisions.md`）のまとめ](../research/00-round2-summary.md)にあります。

## 0.3 何ができるか

uso800 の機能は、大きく 4 つに分かれます。

```mermaid
flowchart TB
  spec["仕様（.uso）"]
  subgraph s1["1. 仕様の嘘を探す"]
    check["check / run / test<br/>有界の検査"]
    unb["無界の検査<br/>（トレースの長さを限らない）"]
  end
  subgraph s2["2. 証明へつなぐ"]
    lean["Lean 4 への書き出し"]
    cert["「反例なし」の証明書"]
  end
  subgraph s3["3. 実装とのずれを探す"]
    trace["trace / testgen / simulate"]
  end
  subgraph s4["4. いろいろな所から使う"]
    cli["CLI"]
    mcp["Claude Code（MCP）"]
    web["ブラウザ"]
  end
  spec --> s1
  spec --> s2
  spec --> s3
  s4 -. "どれも同じ結果 JSON から" .-> s1
```

**仕様の嘘を探します。** 中心になるのは `check`（表明を破る反例を探す）と `run`（仕様を満たす例を探す）です。構造だけでなく、状態が変わっていく振る舞い（時相）も書けます。整数と文字列も使えます。`test` は、書いておいた期待（`example`・`test expect`）が当たっているかを確かめます。

**反例の周りを探ります。** 反例が 1 つ見つかったら、`--next` で、別の反例を出せます。「状態 K（K は番号）までは同じで、先が違う」反例も取り出せます。反例の値を使って、式を評価することもできます（`uso800 eval`）。

**証明へつなげます。** `uso800 lean` は、仕様と反例を Lean 4（定理証明支援系）のコードに書き出します。有界の検査が通ったあとで、Lean で証明する足場になります。LRAT（SAT ソルバーの答えを後から検査できる形式）による「反例なし」の証明書も作れます。

**実装とのずれを探します。** `uso800 trace` は、Rust や TypeScript などの実装が出したログを、仕様に照らして検査します。`uso800 testgen` は実装のテストケースを、`uso800 simulate` は乱択（ランダムな選び方）で長いトレースを作ります。

`uso800 export` は、仕様から Kani のハーネス（Rust）と実行できる仕様（TypeScript）を書き出します。書き出したものを使うと、実装を、有界の全部の入力かテストで調べられます。

これらの結果は、どの使い方でも同じ結果 JSON が正本です。CLI の表示も、図も、MCP（Claude Code とやり取りする仕組み）の返事も、ここから作ります。

## 0.4 何ができないか

uso800 の「反例なし」は、「仕様が正しい」という意味ではありません。ここを取り違えると、いちばん危険です。

**有界の検査は、スコープの外を見ません。** `check` は、指定したスコープの中だけを調べます。「反例なし」は、「このスコープの中には反例がない」という意味です。スコープを広げれば、反例が現れるかもしれません。

そのため、uso800 は結果に、どこまで調べたかを必ず出します。

```text
# check ShippedIsFinal
反例なし（スコープ: Status 4, Item 2, Order 3, 10 steps）
  矛盾の原因(must): 遷移（action と stuttering）（order.uso:17）、assert ShippedIsFinal（order.uso:40）
```

この出力の `10 steps` は、トレースの状態の数の上限です。11 個目の状態で初めて壊れる仕様は、この検査では見つかりません。

実際に、見逃す例があります。4 ビットのカウンタが、16 個目の状態で 15 に達する仕様（`counter.uso`）です。

```uso
// 4 ビットのカウンタ。0000 から 1111 まで 15 回の操作が要る
enum Bit { O, I }
one sig C { var b0: one Bit, var b1: one Bit, var b2: one Bit, var b3: one Bit }

init { C.b0 = O  C.b1 = O  C.b2 = O  C.b3 = O }

action inc0[c: C] { c.b0 = O  c.b0' = I }
action inc1[c: C] { c.b0 = I  c.b1 = O  c.b0' = O  c.b1' = I }
action inc2[c: C] { c.b0 = I  c.b1 = I  c.b2 = O  c.b0' = O  c.b1' = O  c.b2' = I }
action inc3[c: C] { c.b0 = I  c.b1 = I  c.b2 = I  c.b3 = O  c.b0' = O  c.b1' = O  c.b2' = O  c.b3' = I }

assert Never15 { always not (C.b0 = I and C.b1 = I and C.b2 = I and C.b3 = I) }

check Never15 for 1 C, 10 steps
```

「15 にはならない」という表明 `Never15` を、10 steps で調べます（`uso800 check counter.uso --plain`）。有界の検査は、反例なしと答えます。

```text
# check Never15
反例なし（スコープ: Bit 2, C 1, 10 steps）
  矛盾の原因(must): init（counter.uso:5）、遷移（action と stuttering）（counter.uso:7）、assert Never15（counter.uso:12）
```

`--unbounded` を付けると（`uso800 check counter.uso --plain --unbounded`）、トレースの長さを限らない検査になり、嘘が見つかります。出力は、最初の 3 行だけを載せます。

```text
# check Never15
違反: Never15
  スコープ: Bit 2, C 1, unbounded steps（原子は有界、トレースの長さは無制限。k-induction、反例は状態 16 個）
```

ただし、無界の検査にも限りがあります。

- **無界なのは、トレースの長さだけです。** 原子の数（スコープ）は、無界の検査でも有限のままです。「原子がいくつあっても成り立つ」とは言えません
- **使える性質に限りがあります。** 安全性（「悪いことは起きない」）と、活性（「いつか良いことが起きる」）の一部が対象です。対象外の性質を書いた `check` は、無界にはならず、有界の検査のままです
- **決着がつかないことがあります。** 試す長さの上限 `k` まで試しても決まらなければ、「未決着」と答えます

詳しくは、[文法の草案の 17〜18 章](../spec/grammar.md)を見てください。用語集では、[有界](glossary/03-checking.md#bounded)・[帰納性](glossary/03-checking.md#inductive)・[k-induction](glossary/03-checking.md#k-induction)が参考になります。

**証明までは自動ではありません。** Lean 4 に書き出した定理の文には `sorry`（証明が未完の印）が付いています。証明は、人か AI が書きます。uso800 の事前検査は有界で、定理の証明ではありません。反例が見つかった場合は、反例が本物であることを、Lean の `decide`（Lean が自動で真偽を決める命令）でも確かめます。

**「反例なし」の証明書にも、信じるものが残ります。** 証明書（LRAT）は、SAT ソルバーが「充足不能（反例なし）」と言ったことを、Lean の検査器で確かめます。SAT ソルバーに渡す形式（CNF）への変換も、別の実装で作り直して照合します。しかし、仕様から[回路](glossary/05-internals.md#circuit)（論理式を部品の組み合わせで表したもの）への翻訳そのものは、検査しません。`--certify` は、CaDiCaL を入れたビルドでだけ使えます。

**実装とのずれ探しも、見つからなければ安心、とは言えません。** `trace` は、受け取ったログ 1 本について、仕様が許すかを判定します。ログに出ていない動きは、調べられません。`simulate` は乱択なので、見つからなくても成り立つとは言えません。

**ほかにもできないことがあります。** 他の形式検証の道具（nuXmv・Apalache・TLC）は呼びません。Quint の無限の整数のような値は、そのままは扱いません。uso800 は原子の数が有限であることを前提にしているからです。

## 0.5 ほかの道具との位置づけ

uso800 は、ほかの道具を置き換えるものではありません。考え方を借りた道具と、役割が重なる所と違う所を、短く並べます。ここに書くのは、`docs/research/` の調査で確かめられたことだけです。

| 道具 | 得意なこと | uso800 との関係 |
|---|---|---|
| Alloy | 関係論理と有界探索で、構造の仕様の反例を探す。Java 製 | 考え方の元。uso800 は同じ種類の検査を、Java なしの単体のバイナリで行う。意味に違いがある（0.2 節） |
| Forge・Electrum | Forge は教育向けの Alloy。Electrum は Alloy に時間を足したもの | テストの書き方（`example`・`test expect`・`inst`）と、反例の周りの探索を借りた |
| TLA+・Quint | 状態機械の仕様。Quint は実行できる仕様言語で、トレースの形式（ITF）を持つ | `action`・シミュレーション・ITF を借りた。uso800 は原子の数が有限であることを前提にし、無限の整数などは入れない |
| Lean 4 | 定理の証明。無界で、カーネルが証明を検査する | 有界の検査で嘘を探し、残った定理を Lean で証明する、という分業。書き出しの形は 8 章 |

uso800 の得意は、「証明を書く前に、嘘を安く見つける」ことです。反例は数秒で出ることが多く、証明を書く前に、仕様のまちがいを直せます。

実装のログを仕様に照らす検査は、調べた限りでは、Forge・Electrum・Quint のどれよりも進んでいます。Quint のトレースの検証は計画中だと、調査で分かったためです。ただし、これは調べた時点（Round 18、開発の 1 区切り）の見立てです。

## 0.6 どう使えるか

同じ仕様と結果を、3 つの方法で使えます。

**コマンドラインで使います。** 入門では、`uso800 check`・`run` を手で動かします。ビルドした 1 つのバイナリがあれば、動きます。

**Claude Code で使います。** `uso800 mcp` は、Claude Code から使える MCP サーバーです。Claude Code のプラグインを入れると、仕様を書く・検査する・反例から直す、という流れを、会話の中で進められます。AI が仕様を弱めて検査を通してしまう危険があるので、表明（`assert`）を変えるときは人が確かめる、という作法にしています。

**ブラウザで使います。** `web/` の画面は、uso800 を WASM にしたものです。サーバーなしで、ブラウザの中だけで動き、反例を図で見られます。

3 つとも、同じ結果 JSON から作られます。そのため、CLI で見つけた反例と、ブラウザの図と、Claude Code の説明は、いつも同じ内容です。

```mermaid
flowchart LR
  uso["仕様（.uso）"] --> core["uso800 のコア"]
  core --> json["結果 JSON<br/>（正本）"]
  json --> cli["CLI の表示"]
  json --> dot["DOT・ブラウザの図"]
  json --> mcpout["MCP の返事"]
  json --> leanout["Lean への書き出し"]
```

## 0.7 名前の由来

uso800 は、「嘘八百」から取りました。嘘八百は、「たくさんの嘘」という意味の言い回しです。

名前を決めたのは、開発の 3 回目の区切り（Round 3）です。最初は、道具らしい名前（墨・秤・曲尺）を考えました。「もっとユーモラスに」という希望で方向を変え、矛と盾（hokotate）は硬すぎたので、最終的に嘘八百になりました。

仕様の嘘を暴く道具、という役目を、そのまま名前にしたわけです。出力が少し遊び心のある言い回しなのも、同じ気分からです。真面目な出力が要るときは、`--plain` を付けてください。JSON と MCP は、いつも真面目です。

名前ができるまでの流れは、uso800 ができるまでにあります。

## 0.8 誰がどの章を読むか

目次の「読む順番」と同じ内容を、もう少しくわしく書きます。

```mermaid
flowchart TB
  start["0 章 はじめに（ここ）"]
  gloss["用語集の<br/>「基本の考え方」"]
  tut["2 章 入門"]
  write["3〜6 章<br/>言語・検査の意味・結果・コマンド"]
  conf["7 章<br/>実装との突き合わせ"]
  proof["8 章<br/>Lean 4 と証明書"]
  ui["9 章<br/>ブラウザと Claude Code"]
  build["10〜11 章<br/>内部の設計・自己検査"]
  req["12 章<br/>要件から証明まで"]
  start --> gloss --> tut
  tut --> write
  tut --> conf
  write --> proof
  tut --> ui
  write --> build
  write --> req
```

| あなたは | 読む章 |
|---|---|
| はじめて触る | 用語集の[基本の考え方](glossary/01-basics.md)、[2 章（入門）](02-tutorial.md)。分からない言葉が出たら、そのつど用語集を引く |
| 仕様を書く | 3 章（[言語](03-language.md)）、4 章（[検査の意味](04-semantics.md)）、5 章（[結果の読み方](05-results.md)）、6 章（[コマンドと MCP](06-commands.md)） |
| 要件の文から始めて、実装まで通して進めたい | [12 章（要件から証明まで）](12-requirements-to-proof.md)。要件の書き方・見本・道筋・信頼の根 |
| 実装が仕様どおりか調べたい | [7 章（実装との突き合わせ）](07-conformance.md)。動く例は[手引き](../guide/implementation-testing.md) |
| 証明や証明書まで進めたい | [8 章（Lean 4 と証明書）](08-lean-certificate.md) |
| ブラウザや Claude Code から使いたい | [9 章（ブラウザ版とプラグイン）](09-web-plugin.md) |
| uso800 を作る・直す | [10 章（内部の設計）](10-internals.md)、[11 章（自己検査）](11-selfcheck.md) |
| まだ決まっていないことを知りたい | [付録（まだ決まっていないこと）](appendix-open-questions.md) |

表記の決まり（たとえば、状況は「インスタンス」、時間の流れは「トレース」と呼ぶ）は、[表記の決まり](terms.md)にあります。仕様書の言葉は、この決まりにそろえてあります。

## 0.9 次に読むもの

- [用語集の「基本の考え方」](glossary/01-basics.md)で、形式仕様・インスタンス・反例・関係論理・原子・組・関係の言葉を押さえます
- [2 章（入門）](02-tutorial.md)で、権限の仕様と注文の仕様を、実際に動かしながら読みます
- 設計の経緯は、決定事項と、uso800 ができるまでにあります

[仕様書の目次へ戻る](README.md)
