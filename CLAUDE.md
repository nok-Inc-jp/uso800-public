# uso800 — Claude Code 向けの指示

uso800（嘘八百）は、ソフトウェア仕様の「嘘」（矛盾や反例）を見つける Rust 製の仕様検証言語です。Alloy の考え方（関係論理・有界モデル探索）を受け継いだ独自の実装で、Java には依存しません。

## まず読むもの

- `docs/decisions.md`：ラウンドごとの決定事項（ここに書かれたことが正）
- `docs/manual/`：話題の順にまとめ直した仕様書（0〜11 章と付録）と、図つきの用語集（`docs/manual/glossary/`）。2026-11-30 の文書ラウンドで全章がそろった（decisions.md の「ドキュメントの整備」）。**実装と仕様（`docs/manual/` と `docs/spec/` の草案）のずれは作らない**（ユーザーの指示。2026-11-30）。実装を変えたら、同じ PR で仕様書と草案も直す。`scripts/docs-sync-check.mjs` が一覧ものを機械的に調べる。言葉は `docs/manual/terms.md` の表記の決まりにそろえる（`scripts/manual-terms-check.mjs` が調べる）
- `docs/spec/grammar.md`：文法の草案
- `docs/spec/counterexample-json.md`：結果 JSON の形
- `docs/spec/mcp-cli.md`：CLI と MCP ツール
- `docs/spec/lean4.md`：Lean 4 との組み合わせ（Round 12〜26。書き出しの実装は 10〜20 章）
- `docs/spec/conformance.md`：実装とのずれを探す（`uso800 trace`・`testgen`・部分ログ・並行のログ・列と部分集合の sig・シミュレーション・ITF）
- `docs/spec/certificate.md`：「反例なし」の LRAT の証明書（Round 14）
- `docs/spec/plugin.md`：Claude Code のプラグイン（Round 14）
- `docs/spec/formalize.md`：形式化の手助け（Round F。`uso800 formalize compare`（式の候補の分かれ目の例）・`draft`（要件の表から下書き）・`import`（SQL・OpenAPI から sig）、`req check` の E1012（読み方が分かれる語）、スキル `uso800-formalize`。見本は `examples/formalize/`）
- `docs/spec/requirements.md`：要件の段階（要件ファイル `X.requirements.md`・`uso800 req check`・`uso800 diff`・`uso800 hook`・スキル `uso800-requirements`・点検役のエージェント・評価の組 `plugin/evals/`。2026-11-30）。仕様書は `docs/manual/12-requirements-to-proof.md`、使い方の手引きは `docs/guide/requirements-howto.md`、見本は `examples/requirements/`
- `docs/spec/explore.md`：反例の周りの探索（fork・new init・new config・new trace。Round 19）
- `docs/spec/web.md`：ブラウザ版の画面（Web Worker・図の配置。Round 15。図のテーマと射影。Round 17）
- `docs/spec/grammar.md` の 13〜16 章：Round 16 で足した Alloy の機能（部分集合の sig・過去の演算子・モジュール・列）。17〜18 章：Round 17 の無界の検査と公平性（17.6 は Round 20 の活性の無界の検査、17.6.5 は Round 25 の k-liveness）。19 章：Round 19 の性質の関係のテスト。20〜23 章：Round 26 の部分インスタンス・操作の発生・最小の反例・参照の仕様に対するテスト
- `docs/guide/implementation-testing.md`：実装（Rust・TypeScript など）を uso800 で調べる手引き
- `docs/guide/real-software-howto.md`：実物のソフトウェアの設定・規則・依存を事実にして調べる手引き（Round 110。安全の決まり・型 7 つ・整数の換算・つまずきやすい所。見本は `examples/guide/real-software/`、検査は `scripts/examples-guide-real-test.mjs`）
- `docs/spec/impl-design.md`：実装とデザイン（設計・UI）の形式検証の設計（Round 28。詳細化を軸にした [案]。調査は `docs/research/16〜20`。Round 29 で `refines`（grammar.md の 24 章）・`uso800 export`（07 章の 7.12）・手引き `docs/guide/design-verification.md`・`ui-verification.md`・`refines-howto.md` を作った）
- `docs/research/`：Round 2・Round 12（Lean 4）・Round 14（翻訳の速さ）・Round 18（Forge・Electrum・Quint。まとめは `15-round18-summary.md`）の調査（設計の根拠）
- `docs/traceability.html`：Alloy の機能と追加機能のトレーサビリティ
- `docs/spec/selfcheck.md`：uso800 の自己検査（メタモルフィック・ファジング・変異テストとカバレッジ・uso800 で uso800。Round 22。Lean と証明書の総点検・Alloy 6.2.0 本体との突き合わせ。Round 23）。Forge・Electrum・Quint の機能を持っているかの一覧と証拠（`selfcheck/features/`・`scripts/feature-coverage.mjs`。7 章。2026-12-01）。見つけたバグは `docs/bugs.md`（直したら回帰テストと一緒にここへ足す）
- `examples/*.uso`：題材（権限モデル・注文の状態遷移）

## 進め方のルール

- **テストは必ず実行する**。通らないものは PR にしない。マージ前にもう一度すべて通す
- 草案の **[案]** は勝手に確定させない。実装で決める必要が出たら、選択肢をまとめて確認する
- **[決定]** と食い違う実装をしたくなったら、先に理由を書いて確認する
- 決めたことは `docs/decisions.md` に追記する（ラウンド単位）
- サブエージェントを使うときは **sonnet か haiku** だけにする（コストのため）
- 変更はブランチを切って PR にする。`main` に直接 push しない
- ユーザーへの質問（AskUserQuestion など）は**日本語で書く**（英語だと伝わらない。ユーザーの指示。Round 26）
- **GitHub Actions（CI）はほぼ使わない**（利用枠がすぐ尽きるため。ユーザーの指示。Round 22）。CI は手動（`workflow_dispatch`）でだけ起動する。マージの前の関門は手元の `sh scripts/check-all.sh`（CI と同じ中身。Alloy 本体・Lean・ブラウザも手元で回す）。途中の push はまとめて減らす
- Alloy・Forge などのコードは持ち込まない。論文・仕様から自分で実装する（著作権のため）

## 必ず回すチェック

まとめて回すときは `sh scripts/check-all.sh`（全部。`QUICK=1` で Lean の release・CaDiCaL の全テスト・Alloy・ブラウザを省く）。個々のチェックは次のとおり。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

WASM の crate を作ったら、次も回す。

```sh
cargo build -p uso800-wasm --target wasm32-unknown-unknown --release
```

Lean の書き出し（`uso800-lean`・`lean/`）を触ったら、次も回す（Lean は `~/.elan/bin`。CI の `lean` ジョブと同じ）。

```sh
(cd lean && lake build)
USO800_LEAN=1 cargo test -p uso800-lean --release
```

Lean との差分テストは debug ビルドでは飛ばす（整数の題材が増えて、debug では遅すぎるため）。必ず `--release` で回す。

`lean/Examples/*.lean` は `examples/*.uso` から生成したもの。書き出しを変えたら作り直してコミットする（CI が差分を見る）。

CaDiCaL（feature `cadical`）や証明書を触ったら、次も回す（CI の `cadical`・`certificate` ジョブと同じ）。

```sh
cargo clippy --workspace --all-targets --features uso800-cli/cadical,uso800-core/cadical,uso800-sat/cadical -- -D warnings
cargo test --workspace --features uso800-cli/cadical,uso800-core/cadical,uso800-sat/cadical
(cd lean/certcheck && lake build) && USO800_LEAN=1 cargo test -p uso800-cli --features cadical --test certify --test certify_kernel --test certify_translation
```

CI の `check` ジョブは、ほかに次も回す（`target/debug/uso800` は mcp feature ありでビルドしたもの）。

```sh
python3 -c "import yaml; yaml.safe_load(open('.github/workflows/ci.yml'))"   # ワークフローが YAML として読めるか（壊れると CI が1件も動かない）
node scripts/traceability-check.mjs                 # トレーサビリティのページのデータ
node scripts/manual-terms-check.mjs                # 仕様書・手引き・README・画面の言葉の表記のゆれ（決まりは docs/manual/terms.md）
node scripts/docs-sync-check.mjs                   # 実装と仕様書のずれ（診断の番号・MCP のツール・予約語・status・CLI のオプションと --help）
node scripts/openssf-check.mjs                     # OpenSSF Scorecard の手元で見られる項目（Actions のハッシュ固定・permissions・SECURITY.md・dependabot・SBOM。Round 119）
node scripts/vuln-check.mjs                        # ロックファイル（Cargo.lock・package-lock.json）の依存に、公表された脆弱性がない（OSV に聞くので、ネットワークが要る。decisions.md の score-003）
node scripts/sbom.mjs --check                      # 部品表（sbom/ の CycloneDX と SPDX）が Cargo.lock と合っている（依存を変えたら `node scripts/sbom.mjs` で作り直す。Round 122）
sh scripts/sbom-validate.sh                        # 部品表を公式の道具で検査する（cyclonedx-python-lib・spdx-tools を target/sbom-venv に入れる。Round 122）
node scripts/plugin-test.mjs target/debug/uso800    # プラグインのマニフェスト・コマンド名・MCP の起動
node scripts/alloy-gen-test.mjs target/debug/uso800 --count 40   # ランダムな仕様の生成器（型検査が通る・決定的）
node scripts/subterms-test.mjs target/debug/uso800 --count 40   # 静的な反例の部分式の値（subterms）が、評価器の値と一致する
USO800=target/debug/uso800 sh examples/order-impl/ci.sh   # 実装の例（BUG=cancel-shipped なら見つかること）
USO800=target/debug/uso800 sh scripts/itf-order-impl-test.sh   # 実装のログを ITF にしても同じ判定（BUG=cancel-shipped でも）
node scripts/simulate-test.mjs target/debug/uso800 --count 40   # シミュレーションで作った実行が、どれも trace で仕様どおり
QUINT_GOOD_DIR=… QUINT_BAD_DIR=… USO800=target/debug/uso800 sh scripts/quint-itf-test.sh   # 手書きの ITF で Quint の流れ（実物の Quint も手元で動かせる）
cargo test --release -p uso800-core --test metamorphic   # メタモルフィックテスト（Round 22。selfcheck.md の 1 章）
USO800=target/debug/uso800 sh scripts/selfcheck.sh   # uso800 で uso800 を検査する（Round 22。selfcheck.md の 4 章）
node scripts/web-layout-test.mjs                    # ブラウザの図の配置
```

プラグインのスキル・エージェントの文を変えたら、評価の組も手元で回す（`claude plugin eval plugin --runs 1 --ablation none --no-publish --max-cost-usd 5`。回し方は `plugin/evals/README.md`。CI では回さない。ユーザーの指示。2026-11-30）。

文書を書いたら、fude（`nok-Inc-jp/ある事例`。`../ある事例` か `FUDE_DIR`）の機械の点検 `node scripts/fude-audit.mjs --voice` も回す（読みやすさの監査。2026-11-30。誤り 0 件・注意 0 件を目指す。`check-all.sh` には入れていない。外のリポジトリが要るため）。

公開版（`nok-Inc-jp/uso800-public`）を作り直す前と後に、`node scripts/public-drift-check.mjs` を回す（公開版の `main` が、元の版から `scripts/public-export.mjs` で作ったものと同じか。直接の変更が残っていれば止まる。GitHub を読むので `check-all.sh` には入れていない。公開版のコミットには `Source-Commit: <sha>` を書く。Round 121）。

重い総点検（`check-all.sh` には入れていない。翻訳・評価器・書き出しなど、答えに効く所を変えたら回す）: `node scripts/campaign.mjs`（Lean・証明書・CaDiCaL。約 3 時間。重い題材（`-slow.uso`・`slow-seeds.txt`・`against/timeout.uso`）は既定で外す。入れるなら `--include-slow`。`--list` で範囲だけ見られる。selfcheck.md の 5 章）と `node scripts/alloy-diff.mjs existing random temporal fair --count 1000 --seed 23 --profile release`（Alloy 6.2.0。約 4 分。6 章）。構文解析・ログの読み込みを変えたら `sh scripts/fuzz-local.sh`（cargo-fuzz。nightly。標的ごとに既定 300 秒。2 章）も。

ブラウザ（`web/`）を触ったら、Playwright で実際のブラウザも動かす（CI の `web-e2e` ジョブと同じ。この環境には Playwright と Chromium がある）。

```sh
scripts/build-web.sh && node scripts/web-e2e.cjs target/web-shots
```

## 設計の要点（詳しくは docs）

- 変換の流れ: 構文解析 → 型検査 → スコープ確定 → Rel-IR → Circuit-IR（ハッシュコンシング）→ CNF → `SatBackend`（Rel-IR は段の名前。専用の型はなく、`translate.rs` が `model.rs` と `bounds.rs` から直接行列を作る）
- ソルバー: 標準は BatSat（純 Rust、WASM でも使う）。CaDiCaL は feature で切り替え。Z3 は将来
- 推移閉包は反復二乗で正確に。近似はしない
- 反例 JSON が正本。CLI 表示・DOT・ブラウザの図・MCP はすべてここから作る
- CLI は遊び心あり（`--plain` で真面目）。JSON と MCP は常に真面目
- 有界検査の結果には、どこまで調べたかを必ず出す

## crate 構成（Round 5 で確定）

```
crates/
  uso800-syntax   … 字句・構文解析、AST、診断（diagnostics）
  uso800-core     … 型検査、Rel-IR、Circuit-IR、CNF 変換、反例の組み立て
  uso800-sat      … SatBackend trait と BatSat / CaDiCaL の実装
  uso800-cli      … `uso800` コマンド（`mcp` サブコマンドは feature で分ける）
  uso800-mcp      … MCP サーバー（rmcp、stdio）
  uso800-wasm     … ブラウザ向け
  uso800-lean     … Lean 4 への書き出し（Round 12〜14）
  uso800-export   … 仕様から Kani のハーネス（Rust）と実行できるモデル（TypeScript）を書き出す（Round 29。`uso800 export kani|ts`）
  uso800-fuzz     … 決定的なファザー（種を固定した入力の生成。Round 22。selfcheck.md の 2 章）
lean/             … Lake パッケージ（Uso800.Rel・Int・Lasso・RelLemmas・Command と、生成した Examples）
lean/certcheck/   … LRAT の検査器（別の Lake パッケージ。Round 14）
plugin/           … Claude Code のプラグイン（ルートの .claude-plugin/marketplace.json から入れる。Round 14）
examples/order-impl/ … 実装の例（Rust。workspace に入っている。Round 14）
```

`uso800-cli` の `mcp` feature は既定で入る（`--no-default-features` で外せる）。CI では両方をビルドする。

## 次のタスク（Round 30 から。ノンストップで回す）

Round 15〜26 は「尽きるまで回す・Claude がマージする」の指示で進めた（`docs/decisions.md` の Round 15・20・26）。**2026-11-27 に、ユーザーの指示でラウンドを回すのを止めた**（回答が追いつかないため）。再開の指示があるまで、新しいラウンドは始めない。**2026-12-01 に、ユーザーの指示で Round 28（実装とデザインの形式検証の調査と設計）を行った**（decisions.md の Round 28。最初に作る 4 つはユーザーが選んだ）。**続けて Round 29 で、その 4 つ（`refines` の有界の検査・`uso800 export kani|ts`・設計と UI の手引きと見本）を作った**（ユーザーの指示「ノンストップで」。decisions.md の Round 29。残りは [案]）。**2026-12-02 に、ユーザーの指示「ここはノンストップで続けて欲しい。ある事例とか実際のソフトウェアを検査して欲しい」で、ラウンドを止めずに回すことにした**（Round 30 から。実際のソフトウェアの検査と、そこで見つかった uso800 の不足の直し）。Round 22 からは、マージの前の関門は手元の `sh scripts/check-all.sh`（CI は使わない）。**Round 18 の残りの候補は、ユーザーが選んだもの（Round 26 で済んだ）だけを作る**。**別のセッション（main。PR #43・#44）で、形式化の手助けを Round F として作った**（`uso800 formalize`。番号が重ならないように、ラウンドは F、バグは F1〜、直していないものは FO1〜。decisions.md の Round F）。ライセンスと 社内のプラグインの一覧 は人が決めるまで進めない。

- [案] の棚卸しは Round 27 で済んだ（decisions.md の Round 27。132 件を [決定]、保留 14 件は [案] のまま）。これから [案] を足すときも、確認のページと同じく「何の話か・よい点・気になる点・おすすめ」を付けて聞く（ユーザーの指示。2026-11-27）
- Round 26 と Round 27 の記録は `main` にマージ済み（PR #31。2026-11-27。ユーザーがマージした）。Round 26 の重い総点検は途中まで（`campaign.mjs` は未実施。decisions.md の Round 26 の見つけたこと）
- 止める前の候補（再開したら）: Round 26 で作ったものの残り（`inst` と操作の発生の Lean への書き出し・最小の反例の `--certify`・`inst` と実行時のスコープの上書き）、Lean の小さな残り（4 項以上の関係の引数 `E0603`・`var` を読む `let` などの `E0612`）、`scripts/fuzz-local.sh` の種集めから、わざと難しくした題材を外す。作りかけは、ブランチ `claude/wip-r27-lean-inst`・`claude/wip-r27-lean-occurrence`・`claude/wip-r27-minimize-certify` に push してある（テストは通していない書きかけ。Round 26 の途中の版から分かれているので、使うときは `main` を取り込む）
- Alloy の jar・Quint・cargo-fuzz などの外部の道具は、**手元（この環境）で動かす**（ユーザーの指示。Round 22。Alloy は `node scripts/alloy-diff.mjs` が Maven Central から取得して sha1 を確かめる）。「CI でしかできない」とは言わない

手元の Rust と CI の stable がずれると CI だけが落ちることがあります。チェックは CI と同じ版（いまは 1.100）でも回してください。
