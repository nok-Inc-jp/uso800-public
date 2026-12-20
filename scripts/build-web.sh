#!/usr/bin/env bash
# ブラウザ版のビルド: wasm を作って web/uso800.wasm にコピーする。
#
#   scripts/build-web.sh
#
# サイズ重視のプロファイル（research/07 の推奨）で作るなら、環境変数で上書きする:
#   CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_LTO=true \
#   CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_STRIP=true scripts/build-web.sh
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -p uso800-wasm --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/uso800_wasm.wasm web/uso800.wasm
node scripts/sync-web-examples.mjs
ls -l web/uso800.wasm
echo "できました。次で開けます: python3 -m http.server -d web 8000  →  http://localhost:8000/"
