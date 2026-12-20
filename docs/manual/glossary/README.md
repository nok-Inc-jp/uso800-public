# uso800 用語集

uso800 の文書に出てくる専門用語を、図と例でやさしく説明します。形式手法をはじめて触る人にも読めるように書いています。

[仕様書の目次へ戻る](../README.md)

## 読み方

どの用語も、次の順で説明しています。

| 見出し | 中身 |
|---|---|
| **一言で** | いちばん短い説明。まずここだけ読めば大丈夫です |
| **たとえ** | 身近なものにたとえた説明 |
| 図 | 関係やしくみを絵にしたもの（GitHub ではそのまま図になります） |
| **uso800 では** | uso800 での書き方と、実際に動かした出力 |
| **気をつけること** | 読み違えやすい所（ない用語もあります） |
| **詳しくは** | 仕様の草案（`docs/spec/`）や、ほかの用語へのリンク |

図の見方:

- 丸（`((P0))`）は[原子](01-basics.md#atom)です
- 角の丸い箱は、原子にその種類を添えたものです
- 四角い箱は、考え方や手順です
- 実線の矢印は関係の組（`S0 -> R1`）や処理の流れ、点線の矢印は「たどった結果」や補足です

例の出力は、`examples/` の題材などを実際に動かしたものです（`--plain` は遊び心のない表示で、[CLI](08-tools.md#cli)の節にあります）。出力の一部を「……」で省いた所があります。

## 分野ごとの一覧

### 1. [基本の考え方](01-basics.md)

- [形式仕様](01-basics.md#formal-spec)
- [仕様の「嘘」](01-basics.md#uso)
- [インスタンス・例](01-basics.md#instance)
- [反例](01-basics.md#counterexample)
- [関係論理](01-basics.md#relational-logic)
- [原子](01-basics.md#atom)
- [組と項数](01-basics.md#tuple)
- [関係](01-basics.md#relation)
- [結合（`>>` と `.`）](01-basics.md#join)
- [推移閉包（`^` と `*`）](01-basics.md#closure)
- [宇宙・空・恒等](01-basics.md#univ)

### 2. [言語の用語](02-language.md)

- [sig（シグネチャ）](02-language.md#sig)
- [フィールド](02-language.md#field)
- [多重度](02-language.md#multiplicity)
- [enum（列挙）](02-language.md#enum)
- [init と invariant（Alloy の fact）](02-language.md#fact)
- [述語・関数・マクロ](02-language.md#pred-fun)
- [量化子](02-language.md#quantifier)
- [表明（assert）](02-language.md#assert)
- [コマンド（check・run）](02-language.md#command)
- [スコープ](02-language.md#scope)
- [部分集合の sig](02-language.md#subset-sig)
- [部分インスタンス（inst）](02-language.md#inst)
- [列（seq）](02-language.md#seq)
- [モジュール](02-language.md#module)
- [詳細化（refines）](02-language.md#refinement)
- [テスト（test expect・example・性質の関係）](02-language.md#test)

### 3. [検査の用語](03-checking.md)

- [有界の検査](03-checking.md#bounded)
- [小スコープ仮説](03-checking.md#small-scope)
- [充足可能・充足不能](03-checking.md#sat)
- [ビット幅と桁あふれ](03-checking.md#bits)
- [対称性の除去](03-checking.md#symmetry)
- [矛盾の原因（unsat core）](03-checking.md#core)
- [空振り](03-checking.md#vacuous)
- [部分式の値](03-checking.md#subterms)
- [インスタンスの列挙と探索](03-checking.md#next)
- [最小の反例](03-checking.md#minimize)
- [デッドロック](03-checking.md#deadlock)
- [帰納的な不変条件と CTI](03-checking.md#inductive)
- [k-帰納法と無界の検査](03-checking.md#k-induction)
- [参照の仕様に対するテスト](03-checking.md#against)

### 4. [時間と振る舞いの用語](04-temporal.md)

- [状態と var](04-temporal.md#state)
- [操作（action）](04-temporal.md#action)
- [フレームの規則](04-temporal.md#frame)
- [トレース](04-temporal.md#trace)
- [ラッソ](04-temporal.md#lasso)
- [ステップ数](04-temporal.md#steps)
- [stuttering](04-temporal.md#stutter)
- [時相論理と未来の演算子](04-temporal.md#ltl)
- [過去の演算子](04-temporal.md#past)
- [安全性と活性](04-temporal.md#safety-liveness)
- [公平性](04-temporal.md#fairness)
- [操作の発生](04-temporal.md#occurrence)
- [再帰の直径](04-temporal.md#recurrence-diameter)
- [k-liveness](04-temporal.md#k-liveness)

### 5. [しくみ（内部）の用語](05-internals.md)

- [変換の流れ](05-internals.md#pipeline)
- [構文解析・型検査・診断](05-internals.md#parse)
- [Rel-IR](05-internals.md#rel-ir)
- [回路（Circuit-IR）](05-internals.md#circuit)
- [ハッシュコンシング](05-internals.md#hash-consing)
- [CNF](05-internals.md#cnf)
- [Tseitin 変換](05-internals.md#tseitin)
- [SAT ソルバー（BatSat・CaDiCaL）](05-internals.md#sat-solver)
- [反復二乗](05-internals.md#squaring)
- [スコーレム化（例の値）](05-internals.md#skolem)
- [評価器と検算](05-internals.md#evaluator)

### 6. [証明の用語](06-proof.md)

- [定理と証明](06-proof.md#theorem)
- [Lean 4](06-proof.md#lean)
- [Lean への書き出し](06-proof.md#export)
- [BitVec](06-proof.md#bitvec)
- [LRAT](06-proof.md#lrat)
- [証明書（`--certify`）](06-proof.md#certificate)
- [信頼の根](06-proof.md#trust-root)

### 7. [実装との突き合わせの用語](07-conformance.md)

- [実装とのずれ](07-conformance.md#conformance)
- [実装のログ](07-conformance.md#log)
- [トレースの検査（`uso800 trace`）](07-conformance.md#trace-check)
- [部分ログ](07-conformance.md#partial-log)
- [並行のログ](07-conformance.md#concurrent-log)
- [テストの生成（`testgen`）](07-conformance.md#testgen)
- [シミュレーション（`simulate`）](07-conformance.md#simulate)
- [いま有効な操作（`enabled`）](07-conformance.md#enabled)
- [ITF](07-conformance.md#itf)

### 8. [道具の用語](08-tools.md)

- [CLI と `--plain`](08-tools.md#cli)
- [反例 JSON](08-tools.md#json)
- [MCP](08-tools.md#mcp)
- [Claude Code のプラグイン](08-tools.md#plugin)
- [WASM とブラウザ版](08-tools.md#wasm)
- [Web Worker](08-tools.md#web-worker)
- [DOT と Graphviz](08-tools.md#dot)
- [Alloy・Forge・Electrum・Quint](08-tools.md#alloy)
- [crate](08-tools.md#crate)

### 9. [自己検査の用語](09-selfcheck.md)

- [自己検査](09-selfcheck.md#selfcheck)
- [メタモルフィックテスト](09-selfcheck.md#metamorphic)
- [ファジング](09-selfcheck.md#fuzzing)
- [変異テスト](09-selfcheck.md#mutation)
- [カバレッジ](09-selfcheck.md#coverage)
- [差分テスト（Alloy との突き合わせ）](09-selfcheck.md#differential)
- [総点検](09-selfcheck.md#campaign)

## 文書の中の印

| 印 | 意味 |
|---|---|
| **[決定]** | 決まったこと。実装もこれに合わせます（`docs/decisions.md` が正本） |
| **[案]** | まだ決まっていない提案。変わることがあります |
| **Round N** | 「ラウンド」は、uso800 が少しずつ設計と実装を進めてきた区切りです。「Round 16 で足した」は、その回に決めて作ったという意味です（経緯） |
| **E0302** などの番号 | 診断（エラー・警告）の番号です。[構文解析・型検査・診断](05-internals.md#parse)を見てください |
