# uso800 のブラウザ版

仕様をブラウザの中だけで検証する画面です。外部のライブラリや CDN は使わず、
`index.html`・`uso800.mjs`・`uso800.wasm` の 3 つだけで動きます（仕様はどこにも送られません）。

## 使い方

```sh
scripts/build-web.sh                 # wasm を作って web/uso800.wasm に置く
python3 -m http.server -d web 8000   # http://localhost:8000/ を開く
```

`file://` では wasm を読めないので、HTTP サーバーで配信してください。
`web/uso800.wasm` は生成物なのでコミットしません（`.gitignore`）。

サイズ重視で作るときは、プロファイルを環境変数で上書きします（Cargo.toml は変えません）。

```sh
CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_LTO=true \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_STRIP=true scripts/build-web.sh
```

## 画面

- 左: 仕様の入力欄、例の読み込み（perm.uso / order.uso）、コマンドの選択、実行ボタン。入力すると構文・型を自動で調べ、誤りは行・桁つきで出します
- 右: 結果。構造のインスタンスは原子と 2 項の関係の図（SVG）と表、トレースは状態ごとの切り替え（前・次・状態の番号・矢印キー）、反例なし・例なしはスコープと矛盾の原因（unsat core）、空振りの警告
- 結果 JSON（正本）は「結果 JSON」から見られ、保存できます。`uso800 dot result.json` で Graphviz の DOT にできます
- 検査は Web Worker の中で行うので、重い仕様でも画面は固まりません。実行中は経過時間が出て、「止める」で中断できます（Worker を捨てて作り直します）。Worker を使えない環境では、メインスレッドで実行します（止められません）
- 図は sig ごとにまとまる配置です。原子はドラッグで動かせ、背景のドラッグで移動、「＋」「－」「全体」かピンチ・Ctrl+ホイールでズームできます。トレースでは、状態を切り替えても（動かした後でも）原子の位置は保たれます

- 「図の設定（テーマ）」: sig ごとの色・形・表示名・ラベル・非表示と、フィールドを辺か原子の属性で見せるかを決めます。設定はこのブラウザの中（localStorage）にだけ保存され、JSON の読み書きもできます（`uso800 dot --theme FILE` と同じ形）
- 図の上の「射影」: ある sig の原子を 1 つ選び、その原子を含む組だけをその列を除いて描きます。◀ ▶ で前後に送れます（トレースでも保たれます。`uso800 dot --project Sig`）

- 反例・例のそばの「別のインスタンスを探す」: 状態 K までは同じで先を変える（fork。K はいま見ている状態）・初期状態を変える・構造を変える・経路を変える（Round 20。時相でない仕様は構造だけ）。同じボタンをもう一度押すと次の別のインスタンス、尽きたら知らせ、探索の途中も「止める」で中断できます（`uso800 check/run --fork K | --new X` と同じ結果）

画面の動き・Worker・配置・テーマ・射影の詳細は [docs/spec/web.md](../docs/spec/web.md)。

## JS の API（`uso800.mjs`）

```js
import { load } from './uso800.mjs';   // ブラウザでも node でも使えます
const uso = await load();                // 既定は同じ場所の uso800.wasm
await uso.parse(src);                    // { schema_version, ok, diagnostics }
await uso.commands(src);                 // { ok, diagnostics, commands: [{ index, kind, name }] }
await uso.check(src, 0);                 // 結果 JSON（CLI の --json と同じ形）。cmd を省くと全コマンド
await uso.explore(src, { cmd: 0, op: 'fork', k: 1, count: 3 });  // 探索の操作。CLI の --fork 1 --next 3 --json と同じ（op: fork / new_init / new_config / new_trace）
```

wasm の C ABI は `crates/uso800-wasm/src/lib.rs` の冒頭にあります（インポートは空）。

## テスト

```sh
# wasm の API（node）。CLI の --json と同じ形かも確かめる（CI でも回します）
cargo build -p uso800-wasm --target wasm32-unknown-unknown --release
cargo build -p uso800-cli
node scripts/wasm-api-test.mjs target/wasm32-unknown-unknown/release/uso800_wasm.wasm target/debug/uso800

# 埋め込んだ例が examples/*.uso と同じか（違うときは --check を外して直す）
node scripts/sync-web-examples.mjs --check

# 図の配置（node だけ。重ならない・同じ入力なら同じ配置・交差が少ない・sig でまとまる）
node scripts/web-layout-test.mjs

# 画面（Playwright の Chromium。CI の web-e2e ジョブでも回します）。スクリーンショットも保存します
scripts/build-web.sh
node scripts/web-e2e.cjs target/web-shots
```
