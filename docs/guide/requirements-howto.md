# 要件から始める使い方

この手引きは、要件を書くところから、uso800 で確かめるところまでを、手を動かす順に説明します。題材は、図書の貸し出しです。できあがりは `examples/requirements/lend.uso` と `lend.requirements.md` にあります。

決まりの細かいところは、仕様書の [12 章「要件から証明まで」](../manual/12-requirements-to-proof.md)と、[要件の段階の草案](../spec/requirements.md)にあります。この手引きでは、使い方だけを扱います。

## 1. 用意するもの

`uso800` のバイナリを入れます。Claude Code から使うときは、プラグインも入れます（3 章）。

```sh
cargo install --path crates/uso800-cli        # このリポジトリの中で
cargo install --git https://github.com/nok-Inc-jp/uso800-public uso800-cli   # それ以外
```

置き方は、仕様 `X.uso` の隣に、要件ファイル `X.requirements.md` を置きます。`uso800 req check` は、この名前の組で仕様を見つけます。

```text
lend.uso                 … 仕様
lend.requirements.md     … 要件ファイル
```

## 2. 手で回す（コマンドだけ）

### 2.1 要件ファイルを書く

要件ファイルは Markdown です。`## 要件` の見出しの下に、6 列の表を 1 つ置きます。表の前後には、自由に説明を書けます。最初は、次のひな形を写して使ってください。

```markdown
# ○○の要件

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-XXX-01 | （要件の文を 1 つ） | 構造 | init | test 名前, test 名前 | （実装で見る値） |
```

列の意味は、次のとおりです。

| 列 | 書くこと |
|---|---|
| ID | `REQ-` で始まる名前。英大文字・数字・`-` だけ。重ねない |
| 要件 | 要件の文。1 行に 1 つ |
| 種類 | `構造`・`操作`・`安全性`・`活性`・`仮定` のどれか |
| 仕様 | この要件を書いた、仕様の宣言の名前。`,` で区切って複数書ける |
| 例 | この要件を確かめる `test 名前`・`run 名前`・`example 名前` |
| 観測 | 実装のログに出して見る値 |

種類と、`仕様` の列に書く宣言の組み合わせは、次のとおりです。

| 種類 | 何を書くか | `仕様` の列に書く宣言 |
|---|---|---|
| 構造 | データの形と、最初の状態 | `sig`・`pred`・`invariant`・`init` |
| 操作 | 起こせる条件と、変わること | `action` |
| 安全性 | 悪いことが起きない | `assert` |
| 活性 | よいことがいつか起きる | `assert` |
| 仮定 | 環境についての前提 | `invariant`・`init`・`fair 名前` |

まだ決まっていない要件は、文の頭に `[案]` を付けて残します。決まったら `[案]` を外します。

### 2.2 仕様を書いて、突き合わせる

図書の貸し出しの要件を、最初は次のように書きました。

```markdown
| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-LEND-01 | 本は、はじめは誰にも貸していない | 構造 | init | | 本の借り手 |
| REQ-LEND-02 | 貸していない本だけを、会員に貸せる | 操作 | borrow | | |
| REQ-LEND-03 | 借りた本は、適切に返せる | 操作 | returnBook | | 本の借り手 |
| REQ-LEND-04 | 1 冊の本を、同時に 2 人へ貸さない | 安全性 | | | 本の借り手 |
| REQ-LEND-05 | 貸した本は、いつか返ってくる | 活性 | NoBookLost | | 本の借り手 |
```

仕様 `lend.uso` には、`init`・`borrow`・`giveBack`・`OneHolder`・`NoBookLost` があります（`fair` はまだ付けていません）。`uso800 req check` で、要件と仕様を突き合わせます。SAT ソルバーは使わないので、すぐ終わります。

```text
$ uso800 req check lend.requirements.md
lend.requirements.md:5: warning[E1007]: 仕様の assert「OneHolder」（仕様の 21 行目）が、どの要件の「仕様」の列からも指されていません
lend.requirements.md:7: warning[E1008]: REQ-LEND-01: 「例」が空です。この要件を満たす例・破る例を 1 つは書いてください
lend.requirements.md:8: warning[E1008]: REQ-LEND-02: 「例」が空です。この要件を満たす例・破る例を 1 つは書いてください
lend.requirements.md:8: warning[E1010]: REQ-LEND-02: 操作の要件で、「観測」が空です。実装のログに出す値を書いてください
lend.requirements.md:9: error[E1004]: REQ-LEND-03: 「仕様」の名前「returnBook」が、仕様の中にありません
lend.requirements.md:9: warning[E1008]: REQ-LEND-03: 「例」が空です。この要件を満たす例・破る例を 1 つは書いてください
lend.requirements.md:9: warning[E1009]: REQ-LEND-03: 要件の文に、あいまいな語「適切に」があります。数・条件・名前で言い換えてください
lend.requirements.md:10: error[E1005]: REQ-LEND-04: 種類「安全性」の要件ですが、「仕様」の列が空です。`assert` の名前 1 つ以上が必要です
lend.requirements.md:10: warning[E1008]: REQ-LEND-04: 「例」が空です。この要件を満たす例・破る例を 1 つは書いてください
lend.requirements.md:11: warning[E1006]: REQ-LEND-05: 活性の要件ですが、仕様に公平性の仮定（`fair action`）が 1 つもありません。何も起きないまま続く実行があるので、「いつか起こる」は成り立たないかもしれません
lend.requirements.md:11: warning[E1008]: REQ-LEND-05: 「例」が空です。この要件を満たす例・破る例を 1 つは書いてください
要件 5 件と仕様のあいだに、食い違いが 2 か所あります（注意 9 件）
```

行の頭の `lend.requirements.md:9` は、要件ファイルの行です。`error` は対応の誤りで、終了コードは 1 になります。`warning` は注意で、終了コードは 0 のままです。終了コードは次のとおりです。

| 終了コード | 意味 |
|---|---|
| 0 | 対応の誤りなし（注意はあってよい） |
| 1 | 対応の誤りあり（E1002〜E1005） |
| 2 | 仕様が読めない、または要件ファイルが読めない（E1001） |
| 64 | 使い方の誤り |

仕様のファイルが `X.uso` の名前でないときは、2 つ目の引数で渡します（`uso800 req check lend.requirements.md lend.uso`）。CI のような機械で読むときは、`--json` を付けます。

### 2.3 指摘を 1 つずつ直す

指摘の番号ごとの直し方は、次のとおりです。

| 番号 | 直し方 |
|---|---|
| E1004 | `仕様` の列の名前を、仕様の宣言の名前に合わせる。ここでは `returnBook` を `giveBack` に直す |
| E1005 | 種類に合う宣言を書く。ここでは `安全性` の要件に `OneHolder` を書く |
| E1007 | 要件のない `assert` に、要件の行を足す。要らない `assert` なら消す（消すときは人が承認する） |
| E1008 | 満たす例と破る例を書き、`例` の列に名前を書く（2.4） |
| E1009 | あいまいな語を、条件で言い換える。「適切に返せる」は「借りている本だけを返せる。返すと、誰にも貸していない状態に戻る」 |
| E1010 | 実装のログで見る値を書く。ここでは「本の借り手」 |
| E1006 | 活性の要件には、仮定が要る。返す操作に `fair` を付け、その仮定を `仮定` の行に書く |

E1006 は、`uso800 check` でも確かめられます。`fair` がないと、本を借りたまま何も起きない流れが反例になります。

```text
$ uso800 check lend.uso --cmd NoBookLost --plain
違反: NoBookLost
  スコープ: Member 2, Book 2, 6 steps（有界の検査）

  state 0  holder: （空）
  state 1  borrow[b=B0, m=M1]  [state 1 に戻り続ける]
           holder: B0 （なし） → M1
……
```

返す操作を `fair action giveBack` にすると、この反例は消えます。これは「会員は、借りた本をいつまでも返さないままにはしない」という仮定です。仮定は要件と分けて、人が承認します。そのため、要件の表に `仮定` の行を足します。

```markdown
| REQ-LEND-06 | 会員は、借りた本をいつまでも返さないままにはしない | 仮定 | fair giveBack | | |
```

### 2.4 満たす例と破る例を書く

例は、要件が仕様に入っていることを確かめるテストです。満たす例は `is sat`（作れる）、破る例は `is unsat`（作れない）にします。仕様の末尾に、`test expect` で書きます。

```uso
test expect {
  startsEmpty:     { no Book.holder } for 2 Book, 2 Member, 3 steps is sat
  startsLent:      { some Book.holder } for 2 Book, 2 Member, 3 steps is unsat
  canBorrow:       { eventually some Book.holder } for 2 Book, 2 Member, 3 steps is sat
  borrowLentBook:  { eventually some b: Book | some b.holder and some b.holder' and b.holder' != b.holder } for 2 Book, 2 Member, 6 steps is unsat
  canGiveBack:     { eventually (some Book.holder and eventually no Book.holder) } for 1 Book, 1 Member, 4 steps is sat
  twoHolders:      { eventually some b: Book | not lone b.holder } for 2 Book, 2 Member, 6 steps is unsat
  lentForever:     { eventually some b: Book | always some b.holder } for 2 Book, 2 Member, 6 steps is unsat
}
```

たとえば `borrowLentBook` は、「貸している本を、返さずに別の会員へ貸す」流れが作れないことを確かめます。REQ-LEND-02 の「貸していない本だけを貸せる」の破る例です。名前を、要件の表の `例` の列に書きます。

```markdown
| REQ-LEND-02 | 貸していない本だけを、会員に貸せる。貸すと、その本の借り手はその会員になる | 操作 | borrow | test canBorrow, test borrowLentBook | 本の借り手 |
```

すべて直したら、もう一度突き合わせます。

```text
$ uso800 req check lend.requirements.md
要件 6 件、仕様とぴったり対応しています！（注意 0 件）
```

`req check` が見るのは、名前と種類の対応だけです。例が本当に成り立つかは、`uso800 test` と `uso800 check` で調べます。

```text
$ uso800 test lend.uso --plain
PASS  startsEmpty  is sat  スコープ: Member 2, Book 2, 3 steps
……
テスト: 7 件中 7 件合格, 0 件不合格, 0 件スキップ
$ uso800 check lend.uso --all --plain
# check OneHolder
反例なし（スコープ: Member 2, Book 3, 6 steps）
……
# check NoBookLost
反例なし（スコープ: Member 2, Book 2, 6 steps）
……
```

結果は、書いたスコープの中だけの話です。報告するときは、「本 3 冊・会員 2 人・6 steps まで反例なし」のように、どこまで調べたかを必ず添えます。

### 2.5 仕様を変えるときは `uso800 diff`

表明（`assert`）や仮定を書き換えると、検証が知らないうちに弱くなることがあります。`uso800 diff` は、変える前と後の仕様を比べて、強さの変化を分類します。

2.3 で `fair` を付ける前の仕様では、`NoBookLost` に反例がありました。反例を消すために、`fair` を付けずに表明のほうを弱めたとします。

```text
$ diff before.uso after.uso
26c26
<   always all b: Book | some b.holder implies eventually no b.holder
---
>   always all b: Book | some b.holder implies eventually (no b.holder or some Member)
$ uso800 diff before.uso after.uso
changed assert NoBookLost [weaker] (要承認: assertion_weakened)
  表明が弱くなりました。検査が通りやすくなっているので、変えてよいか人が確認してください
追加 0・削除 0・変更 1・変更なし 2。検証が弱まっているかもしれません。人の目で確かめてください
```

会員が 1 人でもいれば `some Member` が成り立つので、この表明は何も言っていないのと同じです。`diff` は「弱くなった」と分類し、終了コード 1 で人の承認を求めます。

承認が要る変更は、表明の削除・弱化と、`invariant`・`init`・`fair` の追加・強化です。

一方、成り立っている表明を書き換えたときは、`same_in_scope`（同じ意味）と判定されることがあります。スコープの中で、どちらも常に成り立つからです。次は、反例のない `OneHolder` に `or some Member` を足した例です。

```text
$ uso800 diff lend-before.uso lend-after.uso
changed assert OneHolder [same_in_scope]
  表明の書き方が変わりましたが、既定のスコープでは同じ意味です
追加 0・削除 0・変更 1・変更なし 2。承認が要る変更はありません
```

`fair` も比べます。公平性は「この操作は、起こせるならいつか起こる」という仮定なので、足すと仮定が増えて、活性の反例が隠れることがあります。2.3 のように返す操作を `fair action giveBack` にすると、次のように承認を求めます。

```text
$ uso800 diff lend-nofair.uso lend.uso
added fair giveBack (要承認: assumption_added)
  公平性（fair）が付きました。仮定が増えると、反例（活性の違反）が隠れることがあります
追加 1・削除 0・変更 0・変更なし 3。検証が弱まっているかもしれません。人の目で確かめてください
```

`fair` を `strong fair` にする（仮定を強める）ときも `assumption_strengthened` で承認を求めます。

逆に、`fair` を外すときや、`strong fair` を `fair` にするときは、承認は要りません。仮定が減って、検証が強くなるだけだからです（`removed fair giveBack` と出て、終了コードは 0 です）。なお、`fair any action` は、引数の組ごとの `fair action` より弱い仮定です。

## 3. Claude Code で回す

### 3.1 プラグインを入れる

```sh
claude plugin marketplace add nok-Inc-jp/uso800-public
claude plugin install uso800@uso800-marketplace
```

手元のチェックアウトで試すだけなら、`claude --plugin-dir ./plugin` で読み込めます。入れたら Claude Code を起動し直し、`/uso800:doctor` で `uso800` と MCP サーバーが動くかを確かめます。

プラグインには、要件の段階のために次の 3 つが入っています。

| もの | 名前 | 働き |
|---|---|---|
| スキル | `uso800-requirements` | 要件を聞き取り、要件ファイルと仕様を一緒に作って確かめる |
| エージェント | `uso800-requirements-reviewer` | 要件ファイルと仕様を読み、機械では見つからない問題を返す（読み取り専用） |
| hook | `hooks/hooks.json` | 編集の直後に調べ、作業を終える前に 1 回だけ促す |

### 3.2 頼み方

スキルは、言い方で始まります。スキルの名前を書かなくてもかまいません。たとえば、次のように頼みます。

- 「図書館の貸し出しの要件を整理して、形式検証できる形にして」
- 「この要件定義（下に貼ります）から、uso800 の仕様を起こして」
- 「受け入れ条件を、抜けがないか機械で確かめられる形で書いて」

スキルは、次の順に進めます。

1. 要件を聞き取り、種類ごとに分ける（あいまいな語は、言い換えを聞く）
2. `X.requirements.md` と `X.uso` を一緒に作る
3. 満たす例と破る例を、要件ごとに作る
4. `req_check`・`check`・`run`・`test` で確かめる
5. 点検役のエージェントに読ませる
6. どこまで調べたか（スコープ）と、置いた仮定を添えて報告する

決まらないことは `[案]` で残し、人に聞きます。性質を、人の承認なしに弱めることはしません。

すでに要件ファイルがあるときは、「この要件ファイルを点検して」と頼めば、点検役が読みます。点検役の指摘には、重さ（直さないと進めない・直したほうがよい・好みの問題）が付きます。

MCP のツール `req_check` は、`uso800 req check` と同じ突き合わせをします。引数には、要件ファイルのパス（`requirements_path`）を渡します。

### 3.3 hook の動き

プラグインを入れると、hook も自動で入ります。`.uso` と `.requirements.md` を編集するたびに、`uso800 hook post-tool-use` が次を調べます。

- 仕様が読めるか（構文と型）
- 要件ファイルと仕様の対応（`req check` と同じ）
- 最後のコミット（`git show HEAD:`）からの強さの変化（`diff` と同じ）

見つけた問題は、プロジェクトの根の `.uso800/issues.json` に残ります。Claude には問題の一覧が伝わり、承認が要る変更があるときは、ユーザーにも 1 行で知らせます。編集そのものは止めません。

Claude が作業を終える前（Stop）に、直していない誤りか、承認が要る変更が残っていれば、`uso800 hook stop` が 1 回だけ促します。Claude は、直すか、残す理由をユーザーに伝えます。注意（`warning`）だけなら、促しません。

`.uso800/` は作業用の置き場なので、`.gitignore` に入れてください。

`.git` のないフォルダで使うときは、先にプロジェクトの根で `mkdir .uso800` をしておいてください。下のフォルダのファイルの問題も、根の `.uso800/issues.json` に集まります。作っておかないと、問題はファイルごとのフォルダに残り、作業を終える前の確認で見落とすことがあります。

```sh
echo '.uso800/' >> .gitignore
```

`uso800` が PATH にないときは、hook は何もしません。

プラグインを入れずに hook だけ使うときは、プロジェクトの `.claude/settings.json` に、次を書きます。

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "matcher": "Edit|Write|MultiEdit",
        "hooks": [{ "type": "command", "command": "uso800 hook post-tool-use" }]
      }
    ],
    "Stop": [
      { "hooks": [{ "type": "command", "command": "uso800 hook stop" }] }
    ]
  }
}
```

## 4. 評価の組を回す（プラグインを直す人向け）

スキルや点検役の文を変えたら、評価の組で確かめます。評価の組は `plugin/evals/` にあり、手元で手で回します。CI には入れません。

```sh
claude plugin eval plugin --runs 1 --ablation none --no-publish --max-cost-usd 5
```

1 回の通しで、およそ 2〜3 USD かかります。測るものと、最後に回した結果は、`plugin/evals/README.md` にあります。直す前後を比べるときは、ばらつきを見るために `--runs 3` にします。

## 5. 困ったとき

| 起きたこと | 確かめること |
|---|---|
| E1001（要件ファイルが読めない） | `## 要件` の見出しと、その下の表があるか |
| E1002（表の行の形が違う） | 見出しの 6 列・ID の形・種類の語・`例` の書き方（`test 名前` など） |
| E1004（名前が仕様の中にない） | 宣言の名前の綴り。`例` の列の `test 名前` の名前も、仕様の中を探す |
| 終了コード 2 | 仕様そのものが読めない。先に `uso800 parse X.uso` で直す |
| hook が何も言わない | `uso800` が PATH にあるか。`.uso`・`.requirements.md` 以外のファイルは調べない |
| Stop で止まった | `.uso800/issues.json` を見る。2 回目は止めない |
| `.git` のないフォルダで、下のフォルダの問題で止まらない | 根で `mkdir .uso800` をする（3.3） |
| 表明を変えたのに「承認が要る変更はありません」 | 成り立っている表明の書き換えは、同じ意味と判定されることがある（2.5） |
| 活性の要件が反例になる | 仮定（`fair`）が足りない。仮定を足したら、`仮定` の行で人が承認する |

## 6. 次に読むもの

- 要件の書き方の考え方と、要件から証明までの道筋: [12 章](../manual/12-requirements-to-proof.md)
- `req check`・`diff`・`hook` の細かい動き: [6 章](../manual/06-commands.md)
- 診断 `E10xx` の一覧: [5 章](../manual/05-results.md)
- 実装とのずれを探す: [実装のずれを探す手引き](implementation-testing.md)
- プラグインの全体: [9 章](../manual/09-web-plugin.md)と [plugin/README.md](../../plugin/README.md)

要件の表を先に作っておくと、仕様・例・実装のログが、要件の ID でつながります。あとから仕様を変えたときも、`req check` と `diff` が、どの要件に響くかを教えてくれます。まずは、`examples/requirements/lend.requirements.md` を写して、自分の題材で 1 行ずつ埋めてみてください。
