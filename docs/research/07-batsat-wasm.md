# 07. BatSat を wasm32-unknown-unknown で動かす（Round 5 の計測）

計測日: 2026-11-23。Round 2 の [04-solvers.md](04-solvers.md) で「未検証」としていた点（BatSat の WASM 実ビルドとサイズ）を確かめました。

## 環境

- rustc 1.97.0（2026-07-07）、node v22.23.5、binaryen 132（`wasm-opt`、計測のときだけ npm で入れた）
- batsat 0.6.0（Cargo.lock）
- 題材: `crates/uso800-wasm` の `uso800_selftest_php(n+1, n)`。`uso800-sat` の `SatBackend` 経由で鳩ノ巣原理（PHP）を解く。n=8 で 72 変数・297 節
- 再現: `cargo build -p uso800-wasm --target wasm32-unknown-unknown --release` のあと `node scripts/wasm-selftest.mjs target/wasm32-unknown-unknown/release/uso800_wasm.wasm`（CI でも実行）

## 結果の要点

- **ビルドできる**。追加の依存も、ソースの変更も要らない
- **動く**。インポートは空（`WebAssembly.instantiate(buf, {})` だけで動き、JS 側のグルーも WASI も要らない）。n=3〜8 はすべて UNSAT、PHP(3,3) は SAT。トラップや panic はない（BatSat の乱数は固定シードの自前 LCG で、`Instant` やスレッドを使う経路はない）
- **小さい**。既定の release で 98.7KB（gzip 33.7KB）。プロファイルを詰めると 69〜81KB（gzip 25〜30KB）。中身のほとんどは BatSat と std（自明な cdylib は 0.4KB 未満）
- **速い**。opt-level=3 の WASM は native の約 1.2〜1.4 倍の時間。opt-level=z にすると 2〜2.5 倍遅くなる

## サイズ（uso800_wasm.wasm）

プロファイルは環境変数（`CARGO_PROFILE_RELEASE_*`）で切り替えて計測しました。ワークスペースの Cargo.toml にはまだ `[profile.*]` を書いていません。

| 変種 | raw（バイト） | gzip -9 |
|---|---:|---:|
| 既定の release（opt-level=3） | 98,710 | 33,672 |
| opt-level=s | 107,782 | 33,854 |
| opt-level=z | 121,155 | 33,409 |
| lto=true | 98,703 | 33,669 |
| codegen-units=1 | 95,946 | 32,975 |
| panic=abort | 98,710 | 33,670 |
| strip=true | 82,137 | 29,869 |
| opt-level=3 + lto + cgu1 + abort + strip | 80,700 | 29,510 |
| opt-level=s + lto + cgu1 + abort + strip | 74,387 | 27,119 |
| opt-level=z + lto + cgu1 + abort + strip | 68,840 | 25,284 |
| 上の z の組み合わせ + `wasm-opt -Oz` | 56,554 | 23,827 |
| 既定の release + `wasm-opt -Oz` | 70,576 | 28,429 |

- 一番効くのは `strip`（約 −17%）。opt-level=s／z は strip しないと逆に大きくなる
- `panic=abort` は単独ではほぼ効かない（ビルド済みの std は unwind のまま。nightly の `-Zbuild-std` なら変わる可能性がある）
- brotli は未計測（ツールがなかった）

## 実行時間（ミリ秒、1回ずつ）

| n | native（release） | WASM 既定 | WASM opt3 の組み合わせ | WASM z の組み合わせ | z の組み合わせ + wasm-opt -Oz |
|---|---:|---:|---:|---:|---:|
| 6 | 5.9 | 9.6 | 8.3 | 25.0 | 12.5 |
| 7 | 36.6 | 48.4 | 49.9 | 155.9 | 71.5 |
| 8 | 172.7 | 234.4 | 205.9 | 441.8 | 374.1 |

n が小さいところは JIT の立ち上がりで揺れるので省きました。

## 見立て

- BatSat はブラウザで使える。Round 2 の推奨（標準は BatSat、WASM でも同じものを使う）はそのまま進めてよい
- 求解の時間が支配的なので、WASM 向けは opt-level=3 + lto + codegen-units=1 + strip（80.7KB、gzip 29.5KB）が釣り合いがよい。z はサイズが 15% ほど減る代わりに 2 倍以上遅い
- `wasm-opt` は配信前の任意の手順で十分
- 中断（タイムアウト）はまだ `SatBackend` にない。ブラウザでは Worker ごと止める運用になる
- `uso800-core`（パーサ・型検査・CNF 変換）を載せるとサイズの様子が変わるので、そのときにもう一度測る
