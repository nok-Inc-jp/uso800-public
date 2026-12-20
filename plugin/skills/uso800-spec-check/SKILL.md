---
name: uso800-spec-check
description: uso800（.uso）で仕様を書き、check で反例（仕様の嘘）を探して潰し、不変条件が帰納的かを調べる。仕様の矛盾・抜け・状態遷移の穴を洗い出したい、権限の仕様や注文の状態遷移などを検証したい、Alloy 風の有界の検査をしたいときに使う。
when_to_use: 「仕様の矛盾を探して」「この状態遷移は安全か」「反例を出して」「uso800」「.uso を書いて」
---

# uso800 で仕様の嘘を探す

uso800 は、仕様の「嘘」（矛盾や反例）を**有界の**探索で見つけます。結果は「このスコープでは」という意味で、証明ではありません。

## 守ること（最初に読む）

- **有界の結果を「正しい」と言い切らない。** `ok`（反例なし）は「scope・steps・bits のスコープの中で見つからなかった」だけ。ユーザーには必ず、どこまで調べたか（結果 JSON の bounds と scope）を添えて伝える。
- **性質（assert・invariant・init）を勝手に弱めない。** 反例が出たときの第一の疑いは仕様側の誤り。性質を変えたくなったら `diff_spec` で強さの変化を見せ、人が承認するまで使わない。
- 反例を「バグ」と決めつけず、まず `explain` と `eval` で何が起きているかを調べ、要約して見せる。

## 使う MCP ツール

- `list_commands` — 文法の早見表と、仕様の check/run/test の一覧。**最初に呼ぶ**（文法は記憶で書かない）
- `parse` — 構文と型の検査。エラーには `fix` が付くことがあるので当てて直す
- `check` — 反例探し（check）・例探し（run）。`bounds` で scope を上書きでき、結果に `result_id` が付く
- `explain` — `result_id` の詳細（状態・原子・性質の部分式ごとの値）
- `eval` — 反例の上で式を評価する
- `test` — `test expect` と `example` の実行（`against_path` で参照の仕様にも流し、食い違いを証拠つきで返す。`mutants` で参照の変異をテストが殺すかを測る）
- `diff_spec` — 変更前後の assert・invariant・init の強さを比べる

## 流れ

1. **意図を聞く。** 何を仕様に書くか（登場するもの・状態・守りたい性質）を確かめる。題材の例は、リポジトリの `examples/perm.uso`（権限）と `examples/order.uso`（注文の状態遷移）。
2. **書く。** `list_commands` の早見表に沿って `.uso` を書く。記号は ASCII のみ。小さく始める。
3. **`parse`。** エラーの `fix` を当てる。
4. **`check`（小さいスコープから）。** CLI なら `uso800 check spec.uso --cmd 名前`。CI で `check` の反例なしと `run` の sat を一度に集めるなら `uso800 check spec.uso --all --json`（`results` と `summary`）。scope は 3〜4、steps は 5〜6 くらいから。
   - 反例が出たら `explain`（`focus.state` / `focus.atom` / `focus.property`）と `eval` で調べ、**何が起きたかを日本語で要約**する。仕様の誤りなら仕様を直し、仕様どおりの設計の穴ならそのまま報告する。
   - 反例がなければ、スコープを少し広げて再実行する。スコープを広げても出ないことと、スコープの中で証明できたことは別。
5. **空振りに注意。** 診断に **E0331**（前提だけで矛盾していて、どんな表明も通ってしまう）が出たら、その `ok` は信用できない。invariant や init が強すぎないかを疑い、`uso800 run spec.uso` で前提を満たす例が存在することを確かめる。
6. **矛盾の原因（unsat core）の読み方。** `ok` や `unsat` の結果には `result.core`（矛盾の原因）が付く。要素は `decl`（`invariant NoRoleCycle`、`field Order.items`、`assert X` など）と `kind`（invariant・init・transition・sig・field・goal）。`run` が `unsat` のとき、core に出た宣言どうしが衝突している。最小とは限らない（`minimal: false`）。
7. **`diff_spec`。** assert・invariant・init を変えたら、変更前後を `diff_spec` に渡す。`weaker`・`incomparable`・`risk` 付き・`needs_approval: true` は人の承認を待つ。
   - 人が承認した参照の仕様（`reference.uso`）があるときは、仕様に書いたテスト（`test expect`・`example`・`assert P is … Q`）を参照にも流す: `test` に `against_path`（か `against`）を渡す（CLI は `uso800 test spec.uso --against reference.uso`）。`against.tests[]` の `verdict` が `disagree` なら食い違い（`witness` が、成り立つ側のインスタンス・トレース）。`spec_allows_more` は仕様が参照より緩い、`spec_allows_less` は厳しい。`unresolved`（E0370・E0371）は参照にない名前・合わない使い方なので、テストか仕様を直す。食い違いは**そのまま人に見せて**判断を仰ぐ（参照を黙って直さない）。テストの質は `mutants`（例: 20）で測れる: 生き残った変異は、テストが足りない所の手がかり（意味が変わらない変異のこともある）。
8. **帰納性。** 不変条件を証明に進める前に、仕様に `check inductive 名前 for 3 Order` を書いて帰納的かを調べる（`always P` の形の assert）。帰納的でなければ CTI（1 状態か 2 状態の道）が返る。CTI は本物の嘘とは限らず、P を強めると帰納的になることが多い。CTI の状態が到達可能かを `run` で確かめる。

## 伝え方のひな形

- 反例あり: 「scope 4・10 steps のスコープで、〜という反例がありました（コマンド名）。原因は〜です」
- 反例なし: 「scope 4・10 steps のスコープでは反例が見つかりませんでした。証明ではありません。Lean での証明に進む場合は uso800-implementation スキルの流れ（uso800 lean）に進めます」

## uso800 が見つからないとき

`uso800` コマンドが PATH になければ MCP サーバーも起動できません。`/uso800:doctor` を実行するか、次を案内します（入れる前にユーザーに聞く）。

- リポジトリ内: `cargo install --path crates/uso800-cli`
- それ以外: `cargo install --git https://github.com/nok-Inc-jp/uso800-public uso800-cli`

入れたら `~/.cargo/bin` が PATH にあることを確かめ、Claude Code を再起動する。
