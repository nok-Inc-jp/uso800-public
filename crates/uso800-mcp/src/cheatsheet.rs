//! `list_commands` が返す文法の早見表（docs/spec/grammar.md の要点）。

/// 文法の早見表。短く、Markdown。
pub const CHEATSHEET: &str = r#"# uso800 文法の早見表（拡張子 .uso）

仕様の「嘘」（矛盾や反例）を、スコープを決めた有界の検査で見つける言語です。結果は「このスコープでは」という意味で、証明ではありません。

## 宣言
- `sig User { roles: set Role, manager: lone User }`  フィールドの多重度は one（既定）/ lone / some / set。`abstract sig`、`one sig`、`sig B extends A`
- `enum Status { Unpaid, Paid }`  値は one sig として使える
- `var` を付けると状態で変わる値（時相）: `var status: one Status`、`var sig Session {}`
- `init { ... }` 初期状態だけで成り立つ / `invariant 名前 { ... }` すべての状態で成り立つ（`fact` は使えない）
- `pred p[x: A] { ... }`、`fun f[x: A]: set B { ... }`、`let m[x] = x.f`（再帰は禁止）
- `action pay[o: Order] { o.status = Unpaid  o.status' = Paid }`  触れなかった var は自動で変わらない。何も起きない遷移（stuttering）は許す
- `assert 名前 { ... }` 検証したい性質
- `open util/ordering[A] as o` 標準ライブラリ（util/ordering・boolean・integer・relation。順序は `first` `last` `lt[a, b]`、次は `a >> next`）。`open lib/x` は相対パスのファイル。`o/first` で別名つきの参照、`private` で外から隠す

## コマンド
- `check 名前 for 4 Order, 3 Item, 10 steps, 4 bits` 表明の反例を探す。`check deadlock for ...`、`check { ... } for ...`
- `check inductive 名前 for 3 Order` 表明（`always P`、P は `'` も時相演算子もない式）が帰納的かを調べる。帰納的でなければ CTI（1 状態か 2 状態の道）を返す。CTI は嘘とは限らず、P を強めると帰納的になることがある（Lean で無界に証明する前の見込みに使う）
- `run { ... } for 3` / `run 名前 { ... }` 満たす例を探す
- スコープ: `for N`（全 sig 共通）、`but N X`（または `, N X`）、`exactly N X`、`N steps`、`N bits`
- `test expect { 名前: { ... } for 4 is sat|unsat|theorem }`
- 最小の反例・例: コマンドの末尾に `minimize atoms`（原子の総数）、`minimize #Order, #Item`（先の項目ほど優先）、`maximize sum o: Order | o.size`（整数の式）。結果の `minimized.proven` が true なら、bounds のスコープの中で最小と確かめてある（スコープの外は分からない）。MCP の `check` の `minimize`・`maximize` でも指定できる

## 式
- 集合: `a + b`（和）`a & b`（積）`a - b`（差）`a -> b`（直積）`~r`（転置）`^r`（推移閉包）`*r`（反射推移閉包）`s <: r` `r :> s` `r ++ s`
- `x.f` はフィールド参照だけ。関係の結合は `r >> s`。`x.f` の左辺は 1 項（多項なら `>>` を使う）
- `{x: A | F}` 内包、`#e` 要素の数（整数）、`p[x, y]` 述語・関数の呼び出し、`univ` `none` `iden`
- 論理: `not and or implies iff`、`a in b` `a = b` `a != b`、`no/some/lone/one e`、`all/some/no/lone/one x: A | F`、`let x = e | F`
- 整数: `plus[a, b]` `minus` `mul` `div` `rem`、比較は `< > <= >= =`。ビット幅は `N bits`、桁あふれは既定で「そのインスタンスは満たさない」
- 時相: `always F`、`eventually F`、`after F`、`F until G`、`x'`（次の状態の値）
- 操作の発生: 操作の名前に引数を付けて式に書く（`always (all o: Order | ship[o] implies once pay[o])`）。「いまの位置からの遷移がその操作の本体とフレームを満たす」で、操作の本体の中には書けない。過去の演算子は `before once` `historically` `since` `triggered`
- コメントは `// 行末まで` と `/* ... */`。記号は ASCII だけ（`→` や `∀` は使えない）

## ツールの使い方
1. `parse`（構文と型。エラーには `fix` が付くことがあるので当てて直す）
2. `check`（小さいスコープから。結果には `result_id` が付く）
3. 反例があれば `explain`（状態・atom・性質ごとの詳細）と `eval`（反例の上で式を評価）で調べる
4. assert・invariant・init を変えたくなったら `diff_spec` で強さの変化を見せ、人が承認する（性質を勝手に弱めない）
"#;
