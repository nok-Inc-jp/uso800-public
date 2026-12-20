# 実物のソフトウェアを検査する手引き（事実を渡して、約束の嘘を探す）

この手引きは、**すでにあるソフトウェア**（自分や他人のリポジトリ）を、uso800 で調べる人のためのものです。ソフトウェアの設定・規則・依存・文書の数を読んで「事実」にして、その事実に対して「約束」（`assert`）が成り立つかを `check` で調べます。Round 30〜108 で、約 60 のソフトウェアをこの形で調べました（記録は （非公開の事例の報告）、動かした材料は （非公開の事例））。この手引きは、その記録から、**事例が 2 つ以上ある型**を選んで、短い仕様の見本で説明します。

[実装のずれを探す手引き](implementation-testing.md)とは、役割が違います。

| 手引き | 調べるもの | 方法 |
|---|---|---|
| [実装のずれを探す手引き](implementation-testing.md) | 実装が、書いた仕様（状態機械）に従っているか | 実装のログを `trace` で仕様に照らす・`testgen` のケースを実装で再生する |
| この手引き | 実物の**事実**（設定・規則・依存・数）が、約束を破っていないか | 事実を `--inst-from` で渡し、`check` で約束を調べる |

見本は `examples/guide/real-software/` にあります。どれも `uso800 check FILE.uso --all --plain --inst-from FILE.json` の形で動き、[`scripts/examples-guide-real-test.mjs`](../../scripts/examples-guide-real-test.mjs)（`sh scripts/check-all.sh` に入っています）が、この手引きに書いた結果（違反・反例なし・エラー）と合うかを確かめています。

| 章 | 中身 | 見本 |
|---|---|---|
| 1 章 | 実物を調べるときの安全の決まり | |
| 2 章 | 型 7 つ（事実を渡す・「もし」の設定の対・失敗しても終了コード 0・宣言的な規則・数の突き合わせ・import の網・上限つきの繰り返し） | 2 章の表 |
| 3 章 | 整数の換算（順位・基準からの差・頭打ち・0/1 の欄・必要な幅の数え方） | `conversion.uso` |
| 4 章 | つまずきやすい所 | |
| 5 章 | この手引きの限界 | |

## 1. 安全の決まり

実物のソフトウェアは、自分のものでも他人のものでも、**壊さない・外に出さない**ことが先です。Round 30〜108 では、次の決まりで調べました。どれも、実物の種類に関わらず使えます。

- **実物は読むだけにします**。ファイルを書き換えない・ビルドしない・インストールしない。実物の中のスクリプトやテストを動かす必要があるときは、**複製の上でだけ**動かします
- **複製は `mktemp -d` で作った一時フォルダに置き**、終わったら消します。実物のフォルダの中に、`__pycache__`・ログ・生成物を作りません（Python は `python3 -I -B` で読むと残りません）
- **ネットワークを使いません**。`pip install`・`npm install`・実物の API・クラウドへの接続は、しません。依存が足りなくて動かせないものは、「未実行」と書いて、合格に数えません
- **鍵・パスワード・個人の情報を、事実にも記録にも写しません**。事実には、数と 0/1 と、構造の名前だけを入れます（「秘密の直書きは 4 つ」のように、数だけを写します）
- **`git status` を、始める前と終わったあとに確かめます**。始める前に空でなければ始めません（未追跡・無視されたファイルも含めて見ます）。終わったあとに空でなければ、何かを作ってしまったということなので、原因を直します
- **「読み」を分けて書きます**。ソフトウェアの動きを仕様に直すとき、実物から読み取れたことと、自分の仮定（実機で確かめていないこと）を分けて書きます。仮定は、仕様の先頭のコメントに書きます

見本の （非公開の事例） は、この決まりを守る形になっています（実物のフォルダを環境変数で受け取り、`git status` が空でなければ止まる）。

## 2. 型

事例が 2 つ以上ある型だけを書きます。1 つの事例しかない型は、書かずに事例を指します。各見本は、わざと間違いを入れた事実を使っているので、結果は「違反」が混ざります。

| 節 | 型 | 見本（`examples/guide/real-software/`） | 事例 |
|---|---|---|---|
| 2.1 | 事実を `--inst-from` で当てる | `inst-from-facts` | （非公開の事例） |
| 2.2 | 「もし」の設定の対で、直しの効果を見せる（走っている間の事象を捨てる例を含む） | `whatif-exit-code`・`drop-events` | （非公開の事例） |
| 2.3 | 失敗しても、終了コードが 0 | `exit-code-chain` | （非公開の事例） |
| 2.4 | 宣言的な規則（Firestore の規則・認可の表）を読む | `declarative-rules` | （非公開の事例） |
| 2.5 | 文書と実装の数の突き合わせ | `count-match` | （非公開の事例） |
| 2.6 | import の網（循環・使われないもの）を調べる | `import-net` | （非公開の事例） |
| 2.7 | 上限つきの繰り返し（再試行） | `bounded-retry` | （非公開の事例） |

### 2.1 事実を `--inst-from` で当てる

すべての型の土台です。**事実は、実物を読む補助（スクリプト）が作る JSON** で、約束は仕様（`.uso`）に書きます。仕様に `inst` を手で書くより、JSON で渡すほうが、事実が変わるたびに仕様を触らずに済みます。

```uso
enum Layer { Ui, App, Domain }

sig Module {
  layer: one Layer,
  imports: set Module,
}

// 約束: Ui 層は Domain 層を直接 import しない
assert UiSkipsApp {
  all m: Module | m.layer = Ui implies no (m.imports & { x: Module | x.layer = Domain })
}
```

事実（`inst-from-facts.json`）は、sig の原子の名前と、フィールドの組です。**enum の値や `one sig` の名前には、`@` を付けます**（`"@Ui"`）。

```json
{
  "sigs":   { "Module": ["page", "usecase", "model", "util"] },
  "fields": {
    "layer":   [["page", "@Ui"], ["usecase", "@App"], ["model", "@Domain"], ["util", "@Domain"]],
    "imports": [["page", "usecase"], ["page", "model"], ["usecase", "model"], ["model", "util"]]
  }
}
```

```sh
uso800 check examples/guide/real-software/inst-from-facts.uso --all --plain \
  --inst-from examples/guide/real-software/inst-from-facts.json
```

`UiSkipsApp` は「違反」です（`page` が `model` を直接 import している）。もう 1 つの `DomainNeverImportsUi` は「反例なし」です。**「反例なし」は、渡した事実の上で成り立つ、という意味です**。事実が実物を正しく写していることは、uso800 は確かめません。事実を作る補助は、実物の数（ファイルの数・規則の数など）と、事実の数を突き合わせるテストを持つと安心です。

事実が複数のファイルに分かれているとき（たとえば sig の原子はあるスクリプトが、フィールドの組は別のスクリプトが作るとき）は、`--inst-from` を何度でも書けます。同じ sig・同じフィールドが 2 つのファイルにあると `E0360` です（後勝ちにはしません）。

```sh
uso800 check FILE.uso --all --plain --inst-from atoms.json --inst-from fields.json
```

仕様書の説明は [manual 3.13.1](../manual/03-language.md#3131-外のデータから読む--inst-from) にあります。

### 2.2 「もし」の設定の対で、直しの効果を見せる

実物の設定のまま調べると「反例あり」になる約束について、**直し方を 1 つだけ変えた設定**（「もし」の設定）を作り、同じ仕様に当てて、反例が消えることを見せます。直しを入れる前に、その直しが本当に効くのかが分かります。実物の設定の JSON と、「もし」の設定の JSON を、並べて置きます。

`whatif-exit-code.uso` は、スクリプトが失敗した段の終了コードを返すかどうかを、0/1 の欄 `keepExit` で表します。

```uso
sig Cfg  { keepExit: one Int }       // 0/1 の欄
sig Step { code: one Int }           // 失敗した段の終了コード

fun finalCode[c: Cfg, s: Step]: Int {
  c.keepExit = 1 => s.code else 0
}

assert FailureIsReported {
  all c: Cfg, s: Step | s.code != 0 implies finalCode[c, s] != 0
}
```

```sh
uso800 check examples/guide/real-software/whatif-exit-code.uso --all --plain \
  --inst-from examples/guide/real-software/whatif-exit-code-real.json    # 実物: keepExit = 0
uso800 check examples/guide/real-software/whatif-exit-code.uso --all --plain \
  --inst-from examples/guide/real-software/whatif-exit-code-fixed.json   # もし: keepExit = 1
```

実物の設定は「違反」、「もし」の設定は「反例なし」です。2 つの結果を並べて、「終了コードを保てば直る」と言えます。

**走っている間に来た事象を捨てる**型（`drop-events.uso`）も、同じ対で見せられます。更新のスクリプトが走っている間に環境が変わっても、その事象を捨てる設定（`ignoreNew = 1`）だと、設定ファイルがアドレスに追いつかないことがあります。待たせる設定（`ignoreNew = 0`）に変えると、追いつきます。

```sh
uso800 check examples/guide/real-software/drop-events.uso --all --plain \
  --inst-from examples/guide/real-software/drop-events-real.json     # 捨てる: 違反（トレースが出る）
uso800 check examples/guide/real-software/drop-events.uso --all --plain \
  --inst-from examples/guide/real-software/drop-events-queued.json   # 待たせる: 反例なし
```

`drop-events-real.json` の反例は、`start` で読んだアドレスを `write` が書くあいだに、アドレスが変わって捨てられ、書いた値が古いまま残るトレースです（約束は `eventually always T.url = T.ip`）。debug のビルドでは「待たせる」側が数秒かかります。重い検査は release のバイナリで回してください（4 章）。

注意が 2 つあります。(1) 「もし」の設定は、**実物が持っていない設定の仮定**です。「待たせる設定にすれば直る」は、仕様の上で言えることで、実物でそう動くかは別に確かめます。(2) どちらの設定が実物かを、JSON のファイル名と仕様の先頭のコメントに書きます。

### 2.3 失敗しても、終了コードが 0

シェルのスクリプトは、複数の段を続けて呼ぶと、最後の段の終了コードだけを返すことがあります（先の段が失敗しても、全体は成功に見える）。CI やスクリプトの呼び出し側が、失敗に気づけません。

`exit-code-chain.uso` は、2 つの段（`first`・`second`）を持つスクリプトを、「いまのまま」と「直した版」の 2 つの関数で書き、同じ約束を当てます。

```uso
fun reportedAsIs: Int { Script.second.code }
fun reportedFixed: Int { Script.first.code != 0 => Script.first.code else Script.second.code }

assert AsIsReportsFailure {
  (Script.first.code != 0 or Script.second.code != 0) implies reportedAsIs != 0
}
assert FixedReportsFailure {
  (Script.first.code != 0 or Script.second.code != 0) implies reportedFixed != 0
}
```

事実は、1 つ目の段が失敗（1）、2 つ目が成功（0）です。`one sig Script` には、`"@Script"` を付けます。

```text
# check AsIsReportsFailure
違反: AsIsReportsFailure
...
# check FixedReportsFailure
反例なし（スコープ: Stage 2, Script 1, inst inst_from_json, 4 bits）
```

事実を作る補助は、実物のスクリプトから、段の終了コードを（実物を動かさずに）読みます。**読めた形だけを事実にして、読めなかった形は「未実行」と書きます**。

### 2.4 宣言的な規則（Firestore の規則・認可の表）を読む

Firestore のセキュリティ規則・ポリシーの設定のような、**実行しない規則**は、「どのコレクションの、どの操作を、誰に許すか」の表にして渡します。規則の言語を全部読む評価器を作る必要はなく、表にできた形だけを事実にします。

```uso
enum Op  { Read, Write }
enum Who { Anyone, Signed, Owner }

sig Coll { sensitive: one Int }     // 0/1 の欄: 個人の情報を持つ
sig Rule { coll: one Coll, op: one Op, who: one Who }

assert SensitiveNotPublic {
  all r: Rule | r.coll.sensitive = 1 implies r.who != Anyone
}
assert WriteNeedsSignIn {
  all r: Rule | r.op = Write implies r.who != Anyone
}
```

見本の事実では、`SensitiveNotPublic` が「反例なし」、`WriteNeedsSignIn` が「違反」です（`tags` を誰でも書ける規則 `r4` が見つかる）。事例では、次の 3 つの観点がよく使われました。

- **「見知らぬ人」の定義を先に決める**（未ログイン・別のユーザー・開発用の逃げ道を使う人）
- **書いてあるとおりの版と、意図の版を並べる**。開発用の逃げ道を外した「意図の版」でも開くものは、別の穴です（2.2 の「もし」の対と同じ形）
- **コレクションとコードの名前を突き合わせる**。規則のないコレクション・規則だけが知っているコレクションを探します。**規則のファイルがリポジトリにないこと自体**が、見つけたことになる事例もあります（（非公開の事例））

規則の評価器は、事例ごとに作った小さなもので、規則の言語の全部は読めません。読めない形は、事実にせず、「読めなかった」と書きます。

### 2.5 文書と実装の数の突き合わせ

文書に書いてある数（「6 段のチュートリアル」「18 の部品」）と、コードから数えた数を、項目ごとに事実にして並べます。食い違う項目と、その数が分かります。

```uso
sig Item { inDoc: one Int, inCode: one Int }

assert DocMatchesCode { all i: Item | i.inDoc = i.inCode }
assert NoMismatch     { #{ i: Item | i.inDoc != i.inCode } = 0 }
```

見本の事実（文書 6・コード 8 の項目を 1 つ含む。Item は 3 つ）では、どちらも「違反」です。反例は、食い違う原子を 1 つ見せます。**表明が `all x: S | …` の形なら、`check --violators` を付けると、破る原子の件数と一覧が足されます**（Round 112。`  違反した i: 1 個（Item 3 個のうち）: tour_steps` の 1 行）。連番の名前（`p23`〜`p32`）は `p23〜p32` にまとまります。`#{ … } = 0` のような `all` でない形は数えられない旨が出るので、**`eval` で一覧を作って数えます**。

```sh
uso800 check examples/guide/real-software/count-match.uso --cmd DocMatchesCode --plain --violators \
  --inst-from examples/guide/real-software/count-match.json
```

```sh
uso800 eval examples/guide/real-software/count-match.uso --inst-from examples/guide/real-software/count-match.json \
  --expr '{ i: Item | i.inDoc != i.inCode }' --plain
```

文書の数を事実にするとき、文書の書き方（表・箇条書き）を読む補助は、読み違えやすい所です。補助の側に、文書の数と事実の数を突き合わせるテストを置きます。

### 2.6 import の網（循環・使われないもの）を調べる

ソースの import を解決して、`sig Mod { imports: set Mod }` にします。推移閉包は `>> ^imports` と書きます（`.^` は書けません。[manual 3.5.3](../manual/03-language.md#353-結合-と)）。

```uso
sig Mod { imports: set Mod }
one sig Entry { start: one Mod }

assert Acyclic      { no m: Mod | m in m >> ^imports }
assert AllReachable { all m: Mod | m = Entry.start or m in Entry.start >> ^imports }
```

見本の事実には、循環（`cycA` と `cycB`）と、どこからも import されない `unused` が入っています。どちらの約束も「違反」です。型を重ねると、層の規則（2.1 の `layer`）と合わせて、「層をまたぐ import」も同じ事実で調べられます。

import の解決（`@/` のような別名・動的な `import()`・型だけの import）は、事例ごとに作った読む補助の仕事です。解決できなかった import は、数えて「未解決」と書きます。

### 2.7 上限つきの繰り返し（再試行）

再試行の回数・待ち時間のように、上限のある繰り返しは、上限を**設定として事実で渡し**、時相の約束（`always`・`eventually`）で調べます。

```uso
sig Cfg { max: one Int }
one sig R { var tries: one Int, var ok: one Int }

fair action attempt {
  R.ok = 0
  all c: Cfg | R.tries < c.max
  R.tries' = plus[R.tries, 1]
  R.ok' = 0 or R.ok' = 1
}

assert NeverOverMax      { all c: Cfg | always R.tries <= c.max }
assert EventuallySucceeds { eventually R.ok = 1 }
```

`NeverOverMax` は「反例なし」、`EventuallySucceeds` は「違反」です（毎回失敗すると、上限で止まって成功しない）。「再試行すればいつか成功する」と文書に書いてあるときの嘘を、見つけられます。**整数の `var` を持つ時相の検査は、debug のビルドだと遅いので、値を小さく絞ります**（4 章）。

### 2.8 新しい事例に使える共通の部品（（非公開の事例））

事例ごとに `facts.py` の `make()` と、`run.sh` の前後の `git status` の確かめを写していると、`"@名前"` の規則や検査の文がずれます。新しい事例は、（非公開の事例） を使えます（既存の事例は書き直していません。偽の部品は事例の側に置きます。使い方は `_common/README.md`）。

- `facts_common.make(sigs, fields)`：空の sig と、`"@名前"` だけの sig を `sigs` から外します（`"@名前"` は `fields` の側にだけ書きます）
- `guard.sh`：`gitdirty`・`guard_before`（汚れていれば終了コード 2）・`guard_after`（汚れていれば `BAD`）

### 2.9 整数 1 つを集合に足す・`simulate` の時間

- **整数 1 つを集合に足す**ときは、`{ x: Int | x = 値 }` で 1 要素の集合にします。`S.tracked + plus[#S.tracked, 1]` は `E0301` です。`action add { S.tracked' = S.tracked + { x: Int | x = plus[#S.tracked, 1] } }`（`var tracked: set Int`）と書くと通ります（Round 116。型検査と実行で確かめました）
- **`trace` で整数の引数が多い `action` を調べるとき**は、ログの `actions` に引数を全部書いてください（`args`）。書かないと、`trace` は引数の定義域の組（整数なら `2^bits` 個ずつの積）を総当たりで試します。1 つの遷移で 1048576（2^20）組を超えると、調べる前に `resource_limit`（`E0903`・終了コード 3）で断ります。ログの `bits` を下げるか、`--max-assignments N` で上限を上げることもできます（Round 117）
- **`simulate` の時間**は、実行の本数（`--runs`）と遷移の数（`--steps`）に比例し、`--bits` が 1 つ上がると 3〜4 倍になります。長く回すときは release ビルドを使ってください（測った値は research/22）

## 3. 整数の換算

実物の数（金額・件数・座標・日数）は、そのままでは uso800 の整数に載りません。整数の幅が 1 ビット増えるごとに、原子の数が 2 倍になるからです（2 項の関係なら、9 bits 前後が上限です。[manual 4.15.2](../manual/04-semantics.md#4152-大きさの上限e0901)）。実物の事実では、約 19 の事例が、この上限に当たりました。そのため、**数を小さい整数に換算して、事実にします**。見本は `conversion.uso` と `conversion.json` です。

```sh
uso800 check examples/guide/real-software/conversion.uso --all --plain \
  --inst-from examples/guide/real-software/conversion.json
```

### 3.1 順位

約束が、数の**大小と等しさ**だけを使うなら、順位に直します。料金 120 円・4,800 円・98,000 円は、`0`・`1`・`2` になります。差や比は失われるので、約束が足し算・引き算を使うなら、使えません。

### 3.2 基準からの差

約束が、ある**境目との差**だけを使うなら、基準を引きます。期限までの日数から 180 を引くと（「日数 − 180」）、180 日が境目の約束は「差が正か負か」で書けます。`conversion.uso` の `StaleIsFlagged`（差が正なら警告を出している）は、見本の事実で「違反」になります（`enterprise` は、差が 20 なのに警告がない）。

### 3.3 頭打ち

約束が、「ある数以上」を区別しないなら、頭打ちにします。件数 900 を 31 で打ち切ると（`cap = 31` は「31 件以上」）、大きな数の幅が要りません。`CapStaysInWidth`（頭打ちは 31 を超えない）が、事実の上で成り立つことを確かめます。

### 3.4 0/1 の欄

約束が「はい・いいえ」だけを使うなら、0 か 1 の欄にします（「幅に入るか」「警告を出したか」）。`flagged` が、見本の 0/1 の欄です。

### 3.5 必要な幅の数え方

事実の最大の値 `M` と最小の値 `m` から、必要な幅 `N` は、次の式で数えます。`N bits` は `-2^(N-1)` 〜 `2^(N-1) - 1` を表せます。

```text
N = 1 + ceil(log2(max(M + 1, -m)))
```

見本の事実は、最大 31（`cap`）・最小 -5（`diff`）なので、`N = 1 + ceil(log2(32)) = 6` です。`for 3 Plan, 6 bits` と書いています。計算は、次の 1 行でできます。

```sh
node -e 'const M=31,m=-5;console.log(1+Math.ceil(Math.log2(Math.max(M+1,-m))))'   # 6
```

幅が足りないと、`E0360` です（5 bits にすると、31 と 20 が入りません）。

```text
エラー: 6 件
...: error[E0360]: 整数 31 は、このコマンドの整数の幅（5 bits。-16〜15）に入りません。`N bits` で幅を上げてください（...
```

換算せずに実物の数（120・4,800・98,000）をそのまま入れた `conversion-raw.json` も、`E0360` になります。98,000 は 18 bits が要り、幅を上げても `E0901` の上限に当たります。数えた幅に、**約束の中で計算する値の余裕**（足し算の結果が `M` を超えるなど）を足してください。足りないと、桁あふれの警告（`E0333`）や、結果の取りこぼしが出ます（[manual 4.2.5](../manual/04-semantics.md#425-整数のビット幅と桁あふれ)）。

### 3.6 換算の正しさは、uso800 は確かめない

換算した事実が、**約束の意味を変えていない**ことは、uso800 は確かめません。順位は差を捨て、頭打ちは大きな数の違いを捨てます。次の 3 つを守ってください。

- **換算のしかたを、仕様の先頭のコメントに書きます**（`conversion.uso` の先頭の例）。実物の値と、欄の値の対応が分かるように
- **換算の前と後で、約束が同じ意味になるかを、約束ごとに考えます**。順位は大小の約束だけ・差は境目の約束だけ・頭打ちは「以上」の約束だけに使います
- **事実を作る補助に、換算の表のテストを書きます**（境目の値・頭打ちの値・順位の同順位）

## 4. つまずきやすい所

実物の検査で、何度も出た所をまとめます（Round 109 の棚卸し）。どれも仕様書に書いてあることで、新しい機能ではありません。詳しい一覧は research/21 にあります。

- **`one sig` と enum の値は、`"@名前"` と書きます**。`fields` の値の側に `"@Gate"` と書き、`sigs` には書きません。`@` を付けないと `E0360`・`E0316` になります（[manual 3.13.1](../manual/03-language.md#3131-外のデータから読む--inst-from)）。`one sig` を事実で埋められないと思って、普通の sig に置き直す必要はありません
- **整数は 9 bits（-256〜255）前後までです**。整数の幅が 1 つ増えるごとに原子が 2 倍になり、ほかの原子と合わせて「原子の数の、最大の項数乗」が 2^20 を超えると `E0901` です（[manual 4.15.2](../manual/04-semantics.md#4152-大きさの上限e0901)）。円・件数・ポートのような大きな数は、3 章の換算を使います
- **幅を上げても桁あふれの警告（`E0333`）が消えないことがあります**。幅を上げて解き直す確認が、原子の数の上限で止まるためです。「反例なし」は、桁あふれのインスタンスを数えていません（[manual 4.2.5](../manual/04-semantics.md#425-整数のビット幅と桁あふれ)）
- **結合は `x >> f`・`x >> ^f` です**。`x.^f`・`d.(e)`・`r[k]` は書けません（[manual 3.5.3](../manual/03-language.md#353-結合-と)）。診断の文が書き直しを案内します
- **`fact` は使えません**。`init` か `invariant` を使います（[manual 3.4.1](../manual/03-language.md#341-invariant-と-init)）。`invariant` は `check` の前提として効くので、同じ約束の `assert` が空振りします。状態機械を `trace` に当てる仕様と、`check` で表明を調べる仕様は、2 つのファイルに分けると簡単です
- **`eval` は集合を 200 組までしか出しません**。`--max-tuples N`（1〜100000）で増やせます（[manual 6 章](../manual/06-commands.md#値が省かれたとき--max-tuples)）
- **整数を含む時相の検査や、整数を 2 つ以上量化する検査は、debug ビルドだと release の数倍かかります**（事例では 5〜6 倍）。重い検査は `cargo build --release` のバイナリで回してください
- **`E0410`（フレームの警告）は、Round 113 から、次の 2 つの形では出ません**。`all x: T | x.f' = …`（`T` が `f` を宣言した sig そのもので、本体がこの 1 本だけ）と、`all m: T - n | m.f' = m.f`（`n` は引数で、`n.f' = …` も同じ操作に書いてある。`all m: T | m != n implies m.f' = m.f` は対象外なので、`T - n` に書き換えてください）です。ほかの量化した書き方（部分集合 sig・条件つきの本体・式の定義域など）には、いまも出ます。判定は保守的なので、本物の抜けは警告の文の指す操作を見れば分かります（[manual 3.10.1](../manual/03-language.md#3101-フレームの規則)）

## 5. この手引きの限界

- 見本は、**型の形を見せるための小さな仕様**です。実物の検査の仕様は、事例ごとに、読んだ実物の形に合わせて書いてあります（（非公開の事例））
- 「反例なし」は、渡した事実とスコープの上でのことです。事実が実物を写していること・換算が約束の意味を変えないことは、uso800 は確かめません
- 型の分け方は、書き手の判断です。事例が増えれば、型を足します（事例が 2 つ以上あるものだけ）
- 実物の検査で見つけた不具合は、実物の持ち主に報告するかどうかを、人が決めます。この手引きは、報告の手順を決めません
