# UI を調べる手引き（画面遷移の仕様と、Playwright の画面）

UI の設計の誤りには、仕様の「嘘」と同じ形のものがあります。確認なしに削除できてしまう、モーダルから出られない、どこからも入れない画面がある、などです。この手引きは、**いまの uso800 の文法のまま**で、画面遷移を仕様に書いて調べる方法と、実際のブラウザの画面を仕様に照らす方法を、動く見本で説明します。

| 章 | 中身 | 見本 |
|---|---|---|
| 1 章 | 画面遷移の書き方 | `examples/ui/screens.uso` |
| 2 章 | 性質の型集（そのまま写して使える 4 つの型） | 同上 |
| 3 章 | 壊した設計での反例 | 同上 |
| 4 章 | 遷移の表（静的なグラフ）で調べる | `examples/ui/screens-static.uso` |
| 5 章 | Playwright で実際の画面を辿り、`uso800 trace` に照らす | `examples/ui/app/`・`examples/ui/ci.sh` |

設計の根拠は[草案 impl-design.md の 4 章](../spec/impl-design.md)と[調査 19](../research/19-ui-design-verification.md)です。標準ライブラリ（`util/screen`）はまだありません（[案 r28-017]）。この手引きの書き方は、そのひな型になるものです。

## 1. 画面遷移の書き方

型どおりに書くと、次のとおりです。

- **画面**は `enum`
- **今の画面**は `var`（UI は 1 つなので `one sig` に入れる）
- **操作**（ボタン・リンク）は `action` で書きます。ガードが「どの画面でできるか」、本体が「どの画面へ行くか」を表します

```uso
enum Screen { Login, List, Detail, ConfirmDelete }
enum Item { Present, Removed }

one sig UI {
  var screen: one Screen,
  var item: one Item,          // 一覧にある 1 件の項目。確認のあとで消える
}

init { UI.screen = Login and UI.item = Present }

action login[u: UI]       { u.screen = Login         and u.screen' = List }
action openDetail[u: UI]  { u.screen = List and u.item = Present and u.screen' = Detail }
action back[u: UI]        { u.screen = Detail        and u.screen' = List }
action askDelete[u: UI]   { u.screen = Detail        and u.screen' = ConfirmDelete }
fair action cancelDelete[u: UI]  { u.screen = ConfirmDelete and u.screen' = Detail }
fair action confirmDelete[u: UI] { u.screen = ConfirmDelete and u.screen' = List and u.item' = Removed }
action logout[u: UI]      { u.screen in List + Detail and u.screen' = Login }
```

```mermaid
flowchart LR
  Login -- login --> List
  List -- openDetail --> Detail
  Detail -- back --> List
  Detail -- askDelete --> ConfirmDelete
  ConfirmDelete -- cancelDelete --> Detail
  ConfirmDelete -- confirmDelete<br/>item を消す --> List
  List -- logout --> Login
  Detail -- logout --> Login
```

書き方の注意が 3 つあります。

- **`one sig` でも、操作は引数 `u: UI` を取って `u.screen'` と書きます**。`UI.screen'` と書くと、触れていない `var` が「変わらない」ことにならず、警告 E0410 が出ます（[フレームの規則](../manual/glossary/04-temporal.md#フレームの規則触れなかった値は変わらない)）
- **確認のモーダルの出口（`cancelDelete`・`confirmDelete`）は `fair`** にします。ユーザーが何も選ばないまま永遠に止まる動きを除くための仮定です。「ユーザーはいつか選ぶ」という前提を、仕様に書いたことになります
- **画面の中身（入力欄の文字・スクロール位置）は書きません**。仕様に入れるのは、画面の遷移と、遷移に関係のあるデータ（`item`）だけです。非同期の読み込み中・エラー画面を足すと状態が増えるので、はじめは小さく保ちます

## 2. 性質の型集

見本には、4 つの型が入っています。自分の画面に写して使ってください。

### 2.1 破壊的な操作の前に確認がある

「項目が消えるのは、確認のモーダルを出しているときだけ」と書きます。

```uso
assert DeleteNeedsConfirm {
  always ((UI.item = Present and UI.item' = Removed) implies UI.screen = ConfirmDelete)
}
check DeleteNeedsConfirm for 1, 10 steps
```

「確認のあとか」ではなく、**「消える遷移のときの画面は、確認の画面か」**を見ています。直前に確認したかどうかを覚えておく変数（ゴースト変数）は要りません。確認の操作の発生で書く方法もあります（`confirmDelete[u]`、[用語集](../manual/glossary/04-temporal.md#操作の発生ship-を式に書く)）。ただ、上の形なら、後から足した別の削除の操作まで見つかります（3.1）。

### 2.2 モーダルは閉じられる

```uso
assert ModalCloses {
  always (UI.screen = ConfirmDelete implies eventually UI.screen != ConfirmDelete)
}
check ModalCloses for 1, 10 steps
```

出口の操作が `fair` でないと、モーダルに留まり続ける輪が許されて、この表明は破れます（3.2）。

### 2.3 行き止まりがない

```uso
check deadlock for 1, 10 steps
```

`check deadlock` は、どの操作も起こせない状態を探します。行き止まりの画面があると、その状態に着く道が反例として出ます。

### 2.4 誰からも入れない画面がない

「どの画面も、ほかの画面から着ける」は、**到達できる例がある**ことなので、画面ごとに `run` で書きます。

```uso
run ReachList          { eventually UI.screen = List }          for 1, 6 steps
run ReachDetail        { eventually UI.screen = Detail }        for 1, 6 steps
run ReachConfirmDelete { eventually UI.screen = ConfirmDelete } for 1, 6 steps
run CanRemove          { eventually UI.item = Removed }         for 1, 8 steps
```

「例なし」になった画面は、到達できません。到達できない画面の `run` は、`CanRemove` のように機能（削除）が死んでいることも教えます。画面の数が多いときは、4 章の静的な書き方のほうが、まとめて調べられます。

### 2.5 どこからでも戻れる性質は、そのままでは書けません

UI の要件で多い「どの画面からも一覧に戻れる」は、本来は「**どの状態からも**、行き先を選べば一覧に着く**道がある**」という性質です。これは、道の分かれ方を言う時間の性質（CTL の `AG EF`）で、uso800 の時相論理（LTL）では書けません。いまの近づけ方は 2 つです。

- **強い公平性つきの `eventually`**: 戻る操作を `strong fair action` にします。そして `always (UI.screen = Detail implies eventually UI.screen = List)` のように書きます。「戻る操作ができる状態が何度も来るなら、いつか戻る」という仮定のもとで成り立つ性質になります。弱い公平性では足りないことがあります
- **遷移のグラフの閉包**: 4 章の `AllReturnHome` です。どの画面からも一覧に着く道が**グラフの上にある**ことを、静的に調べます

どちらも、本物の `AG EF` と同じではありません。公平性を仮定した性質は「ユーザーがそう動くなら」であり、閉包は「道がある」だけで、そこに着くまでの途中の状態を見ません。分岐の時間の検査そのものを足すかは、まだ決まっていません（[案 r28-018]）。

## 3. 壊した設計で反例を見る

### 3.1 確認なしで削除できる

詳細の画面に、確認を出さず項目を消すボタン（`deleteDirect`）を足します。

```uso
action deleteDirect[u: UI] { u.screen = Detail and u.item = Present and u.screen' = List and u.item' = Removed }
```

```text
# check DeleteNeedsConfirm
違反: DeleteNeedsConfirm
  スコープ: Screen 4, Item 2, UI 1, 10 steps（有界の検査）
  公平性を仮定: cancelDelete（弱い・引数の組ごと）、confirmDelete（弱い・引数の組ごと）

  state 0  screen: UI=Login
           item: UI=Present
  state 1  login[u=UI]
           screen: UI Login → List
  state 2  openDetail[u=UI]
           screen: UI List → Detail
  state 3  deleteDirect[u=UI]  [state 3 に戻り続ける]
           screen: UI Detail → List
           item: UI Present → Removed

  state 2 で「((UI.item = Present and UI.item' = Removed) implies UI.screen = ConfirmDelete)」が破れます
```

反例は 3 回の操作です（ログイン → 詳細 → 直接削除）。

### 3.2 モーダルから出られない

出口の操作の `fair` を外すと（ユーザーが選ばないままでもよいことにすると）、モーダルに留まり続ける輪が許されます。

```text
# check ModalCloses
違反: ModalCloses
  スコープ: Screen 4, Item 2, UI 1, 10 steps（有界の検査）

  state 0  screen: UI=Login
           item: UI=Present
  state 1  login[u=UI]
           screen: UI Login → List
  state 2  openDetail[u=UI]
           screen: UI List → Detail
  state 3  askDelete[u=UI]  [state 3 に戻り続ける]
           screen: UI Detail → ConfirmDelete

  state 3 で「(UI.screen = ConfirmDelete implies eventually UI.screen != ConfirmDelete)」が破れます
```

出口の操作そのものを消すと、`check deadlock` が「state 3 で行き止まり」を、`CanRemove` の `run` が「例なし」（削除の機能が死んでいる）を出します。見本のテストは、この 3 つの壊した版を確かめています（`node scripts/examples-design-ui-test.mjs target/debug/uso800`）。

## 4. 遷移の表（静的なグラフ）で調べる

Figma のフローや、実装のリンクの一覧のように、**遷移の表**がすでにあるときは、時間を使わない書き方が手軽です（`examples/ui/screens-static.uso`）。

```uso
sig Screen { edge: set Screen, kind: one Kind }
one sig Home, Login, Detail, Confirm extends Screen {}

invariant Flow {
  Home.edge = Detail + Login
  Login.edge = Home
  Detail.edge = Home + Confirm
  Confirm.edge = Detail + Home
  kind = Home -> Page + Login -> Page + Detail -> Page + Confirm -> Modal
}

assert AllReachFromHome { Screen in (Home + (Home >> ^edge)) }              // 誰からも入れない画面がない
assert AllReturnHome    { all s: Screen | Home in (s + (s >> ^edge)) }      // どの画面からもホームに着く道がある
assert ModalHasExit     { all m: Screen | m.kind = Modal implies some m.edge }
assert NoDeadEnd        { all s: Screen | some s.edge }
```

閉包は `Home >> ^edge`（1 回以上たどる）と書きます。

「誰からも入れない画面」を足すと、`AllReachFromHome` が反例を出します。モーダルの出口を消すと、`AllReturnHome`・`ModalHasExit`・`NoDeadEnd` が反例を出します。時間のある 1〜3 章の書き方と違い、**遷移の条件（ログイン済みか）や、データ（項目が消えたか）は書けません**。表の誤りを調べるときに使い、確認の順序のような性質は 2 章の書き方で調べます。

反例や例の図に画面の名前を出したいときは、見本のように `one sig ... extends` を使います。`one sig Home in Screen` のような部分集合の sig は、図で原子の名前が `S0` のようになるためです。

## 5. Playwright で実際の画面を調べる

仕様の画面遷移が正しくても、実際の画面（実装）が仕様どおりとは限りません。Playwright でブラウザの画面を辿って、画面の状態を[`uso800 trace`](../manual/07-conformance.md) のログの形で書き出せば、仕様に照らせます。考え方は[実装のずれを探す手引き](implementation-testing.md)と同じです。実装がブラウザの画面になっただけです。

```text
   仕様 screens.uso ──testgen──▶ ケース（accept / reject）──▶ Playwright で画面を操作 ──▶ 画面のログ
        ▲                                                                                   │
        └──────────────────────────────── trace ◀──────────────────────────────────────────┘
```

### 5.1 見本

| ファイル | 役割 |
|---|---|
| `examples/ui/app/index.html` | 依存なしの小さな画面（ログイン → 一覧 → 詳細 → 削除の確認のモーダル）。URL の `?bug=名前` で、わざと壊した版になる |
| `examples/ui/app/walk.cjs` | Playwright で画面を辿り、ログを書く。`testgen` のケースも再生する |
| `examples/ui/ci.sh` | `testgen` → `walk.cjs` → `trace` を通しで回す |

```sh
USO800=target/debug/uso800 sh examples/ui/ci.sh                          # 正しい画面: 終了コード 0
BUG=skip-confirm  USO800=target/debug/uso800 sh examples/ui/ci.sh        # 確認を飛ばす画面: 終了コード 1
BUG=login-anytime USO800=target/debug/uso800 sh examples/ui/ci.sh        # どの画面にもログインがある: 終了コード 1
```

Playwright は、`require('playwright')` で読めるようにしておきます。`npm i -D playwright` と `npx playwright install chromium` を回してください。

### 5.2 画面の識別子を決める（抽象化関数）

実装と仕様をつなぐ鍵は、**画面から仕様の状態を読む関数**です。`walk.cjs` の `observe` がそれです。

| 仕様の状態 | 画面からの読み方 |
|---|---|
| `screen` | 見出し（`h1`）の文字と、モーダル（`role=dialog`）の有無。モーダルがあれば `ConfirmDelete`、なければ見出しの文字で `Login`・`List`・`Detail` |
| `item` | `<main id="app">` の `data-item`（画面の見た目に出ない値を、テストのために持たせた） |

見出しの文字や `data-item` のように、**テストのために画面が出す手がかり**が要ります。URL・見出し・`aria` の属性など、変わりにくいものを選びます。非同期の読み込み中の状態を画面とみなすかは、実装ごとに決めてください（見本は、読み込みのない画面です）。

仕様の操作（`action`）は、画面のボタンに対応づけます（`walk.cjs` の `OPS`）。

### 5.3 順路と accept のケース

`walk.cjs` は、2 種類の順路を画面で辿ります。1 つは手で書いた順路（ログイン → 詳細 → 削除の確認 → やめる → もう一度確認 → 削除 → ログアウト → ログイン）です。もう 1 つは、`testgen` の accept のケース（仕様が許す操作の列）です。1 回の操作ごとに `observe` で状態を読み、書き出したログは `uso800 trace` に渡します。

```sh
uso800 trace examples/ui/screens.uso target/ui-ci/logs/walk-happy.log.json --plain
```

壊した画面は `?bug=skip-confirm` で開きます。詳細の「削除」が、確認を出さずに項目を消す画面です。削除の確認を試すところで、画面が仕様と違う動きをします。

```text
ずれ: target/ui-ci/logs/walk-happy.log.json
不一致: 遷移 2→3
  遷移 2→3: ログが示す action askDelete[u = UI] では説明できません。次の状態が更新の式と合いません: `u.screen' = ConfirmDelete`。フレームも破れています: item から (UI -> Present) が消えた、item に (UI -> Removed) が増えた
  このとき変わった値:
    - screen: UI -> Detail
    + screen: UI -> List
    - item: UI -> Present
```

読み方は、「`askDelete` の操作のあと、画面は確認のモーダルではなく一覧に移り、項目が消えた」です。同じ画面を `walk.cjs` が辿ると、さらに次の知らせも出ます。

```text
NG walk-happy: cancelDelete の操作が画面にありません
```

モーダルが出なかったので、「やめる」のボタンがありません。

### 5.4 reject のケース

`testgen` の reject のケースは、仕様が拒むべき操作です（「一覧の画面で `login` を押す」など）。`walk.cjs` は、そこまでの操作で画面を進めてから、**その操作のボタンが画面にあって押せるか**を調べます。押せたら NG です（仕様が拒む操作を、画面が受け付けた）。

`?bug=login-anytime`（一覧・詳細にも「ログイン」ボタンが出る）では、こうなります。

```text
NG reject-1: 仕様が拒む操作 login を、画面が受け付けます（状態 1 で action login[u = UI] を実行しようとしても、ガード `u.screen = Login` が偽です。実装はこの操作を拒まなければなりません）
```

画面を変えない（押しても何も起きない）ボタンの誤りは、accept のログだけでは見つかりません。reject を試して、はじめて見つかります。

reject を試す前に、画面が仕様の状態と違っていれば（手前の操作でずれていれば）、`walk.cjs` はその旨を NG として出します。reject の判定が、ずれた状態の上で意味をなさなくなるのを防ぐためです。手前のずれそのものは `trace` が見つけます。

### 5.5 限界

- **辿った画面と操作だけ**を調べています。ログにない画面・操作は調べていません。`testgen` の件数（`--count`・`--rejects`）を増やすと広がります
- 画面の識別子の読み方（`observe`）が間違っていれば、検査は空振りします。仕様の状態と画面の手がかりの対応は、人が決めて、人が確かめます
- 非同期の読み込み・エラー画面・ネットワークの失敗は、状態を増やします。仕様は小さく保ってください
- 画面の見た目（色・配置・アクセシビリティ）は調べません
- Playwright は手元で回します（CI の利用枠を使わないため）。`sh scripts/check-all.sh` のブラウザの段に入っています（`QUICK=1` では省きます）
- Figma のフローからの取り込みは、まだありません（[案 r28-020]）

つまり、この手引きの方法は、辿った画面と操作について、画面が仕様どおりに動くかを確かめます。辿っていない所の保証はないので、仕様を小さく保ち、ログの数を増やしながら使ってください。
