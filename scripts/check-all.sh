#!/bin/sh
# 手元で CI と同じチェックをすべて回す（Round 22。GitHub Actions の利用枠を守るため、CI は手動でだけ起動する）。
# マージの前の関門はこれ。Alloy 本体（scripts/alloy-diff.mjs が Maven Central から取得して sha1 を確かめる）と
# Lean（~/.elan/bin）も手元で動かす。
#
#   sh scripts/check-all.sh            # 全部
#   QUICK=1 sh scripts/check-all.sh    # 重いもの（Lean の release・CaDiCaL の全テスト・Alloy・ブラウザ）を省く
#
# 環境変数: CARGO_BUILD_JOBS（既定 4）、ALLOY_COUNT（Alloy との差分テストの乱数の仕様の数。既定 60）
set -eu
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
export PATH="$HOME/.elan/bin:$PATH"
QUICK="${QUICK:-}"
ALLOY_COUNT="${ALLOY_COUNT:-60}"
F=uso800-cli/cadical,uso800-core/cadical,uso800-sat/cadical

LOG=target/check-all.log
mkdir -p target
step() { printf '\n== %s\n' "$1"; }
# run N コマンド…: コマンドを回し、出力を $LOG にためて最後の N 行を出す。失敗したら最後の 30 行を出して止まる
run() {
  n=$1; shift
  if "$@" >"$LOG" 2>&1; then
    [ "$n" -gt 0 ] && tail -n "$n" "$LOG" | sed 's/^/  /'
    return 0
  fi
  echo "  失敗: $*"; tail -n 30 "$LOG"; exit 1
}
# tests コマンド…: cargo test を回し、通過・失敗の件数を出す（コンパイルの失敗も失敗）
tests() {
  if "$@" >"$LOG" 2>&1; then
    grep -E '^test result' "$LOG" | awk '{p+=$4; f+=$6} END {printf "  テスト: 通過 %d、失敗 %d\n", p, f}'
    return 0
  fi
  echo "  失敗: $*"; grep -E 'FAILED|panicked|^error' "$LOG" | head -20; tail -n 15 "$LOG"; exit 1
}

step "fmt と ワークフローの YAML"
cargo fmt --all -- --check
for y in .github/workflows/*.yml; do python3 -c "import yaml,sys; yaml.safe_load(open(sys.argv[1]))" "$y"; done

step "clippy（stable・1.100 × cadical あり・なし）"
cargo clippy -q --workspace --all-targets -- -D warnings
cargo +1.100 clippy -q --workspace --all-targets -- -D warnings
cargo clippy -q --workspace --all-targets --features "$F" -- -D warnings
cargo +1.100 clippy -q --workspace --all-targets --features "$F" -- -D warnings

step "cargo test --workspace"
tests cargo test -q --workspace

step "メタモルフィックテスト（release）"
tests cargo test -q --release -p uso800-core --test metamorphic

step "--no-default-features"
cargo build -q -p uso800-cli --no-default-features
cargo clippy -q -p uso800-cli --no-default-features -- -D warnings

step "wasm とブラウザの例"
cargo build -q -p uso800-wasm --target wasm32-unknown-unknown --release
cargo build -q -p uso800-cli
W=target/wasm32-unknown-unknown/release/uso800_wasm.wasm
node scripts/wasm-selftest.mjs "$W" >/dev/null
node scripts/wasm-api-test.mjs "$W" target/debug/uso800 >/dev/null
node scripts/sync-web-examples.mjs --check >/dev/null
run 1 node scripts/web-layout-test.mjs

step "check ジョブのスクリプト"
run 1 node scripts/traceability-check.mjs
run 1 node scripts/manual-terms-check.mjs
run 1 node scripts/docs-sync-check.mjs
run 1 node scripts/openssf-check.mjs
run 1 node scripts/vuln-check.mjs   # ロックファイルの依存に、公表された脆弱性がないこと（OSV に聞くので、ネットワークが要る）
run 1 node scripts/sbom.mjs --check
run 1 sh scripts/sbom-validate.sh
run 1 node scripts/plugin-test.mjs target/debug/uso800
run 1 node scripts/alloy-gen-test.mjs target/debug/uso800 --count 40
run 1 node scripts/subterms-test.mjs target/debug/uso800 --count 40
USO800=target/debug/uso800 sh examples/order-impl/ci.sh >/dev/null
USO800=target/debug/uso800 PARTIAL=1 sh examples/order-impl/ci.sh >/dev/null
if BUG=cancel-shipped USO800=target/debug/uso800 sh examples/order-impl/ci.sh >/dev/null 2>&1; then
  echo "間違えた版（cancel-shipped）のずれが見つかりませんでした"; exit 1
fi
run 1 env USO800=target/debug/uso800 sh scripts/itf-order-impl-test.sh
run 1 env USO800=target/debug/uso800 BUG=cancel-shipped sh scripts/itf-order-impl-test.sh
run 1 node scripts/simulate-test.mjs target/debug/uso800 --count 40
run 1 node scripts/export-ts-test.mjs target/debug/uso800
run 0 node examples/order-impl-ts/model-check.ts
# 生成した Kani のハーネスと TypeScript のモデルが、仕様の最新と同じか（違えば作り直してコミットする。Kani そのものは scripts/kani-order-impl.sh で手で回す）
rm -rf target/export-fresh && mkdir -p target/export-fresh
target/debug/uso800 export kani examples/order.uso --scope "2 Order, 1 Item" --unwind 4 --out target/export-fresh/spec_order.rs --plain >/dev/null
target/debug/uso800 export ts examples/order.uso --out target/export-fresh/order.model.ts --pbt target/export-fresh/order.pbt.ts --plain >/dev/null 2>&1
for f in spec_order.rs:examples/order-impl/src/spec_order.rs order.model.ts:examples/order-impl-ts/order.model.ts order.pbt.ts:examples/order-impl-ts/order.pbt.ts; do
  diff -q "target/export-fresh/${f%%:*}" "${f#*:}" >/dev/null || { echo "生成物が古いです: ${f#*:}（uso800 export で作り直してください）"; exit 1; }
done
rm -rf target/quint-hand && mkdir -p target/quint-hand/good target/quint-hand/bad
cp examples/conformance/order-quint-run.itf.json target/quint-hand/good/
cp examples/conformance/order-quint-run-bad.itf.json target/quint-hand/bad/
run 1 env QUINT_GOOD_DIR=target/quint-hand/good QUINT_BAD_DIR=target/quint-hand/bad USO800=target/debug/uso800 sh scripts/quint-itf-test.sh
run 1 env USO800=target/debug/uso800 sh scripts/selfcheck.sh
run 1 node scripts/examples-design-ui-test.mjs target/debug/uso800   # 設計・UI の見本（正しい版は反例なし・壊した版は反例あり）
run 1 node scripts/examples-guide-real-test.mjs target/debug/uso800   # 実物の検査の手引きの見本（手引きの文と結果が合うこと）

if [ -n "$QUICK" ]; then
  printf '\nQUICK=1: Lean の release・CaDiCaL の全テスト・証明書・Alloy・ブラウザは省きました\n'
  exit 0
fi

step "Lean（lake build・lean/Examples の作り直し）"
(cd lean && lake build >/dev/null)
(cd lean/certcheck && lake build >/dev/null)
target/debug/uso800 lean examples/perm.uso --module Examples.Perm --out lean --plain >/dev/null
target/debug/uso800 lean examples/order.uso --module Examples.Order --out lean --plain >/dev/null
git diff --exit-code --stat -- lean/Examples

step "CaDiCaL と Lean（証明書・差分テスト）"
tests env USO800_LEAN=1 cargo test -q --workspace --features "$F"
tests env USO800_LEAN=1 cargo test -q -p uso800-lean --release

step "Alloy 6.2.0 本体との差分テスト"
run 4 node scripts/alloy-diff.mjs existing random temporal fair --count "$ALLOY_COUNT" --seed 1 --jobs "$CARGO_BUILD_JOBS"
run 2 node scripts/alloy-diff.mjs counts --count 40 --seed 1 --jobs "$CARGO_BUILD_JOBS" --no-build --report target/alloy-diff/report-counts.json

step "ブラウザ（Playwright）"
scripts/build-web.sh >/dev/null
node scripts/web-e2e.cjs target/web-shots > target/web-e2e.log 2>&1 || { tail -20 target/web-e2e.log; exit 1; }
printf '  web-e2e: %s 項目\n' "$(grep -c '^ok' target/web-e2e.log)"
# 画面の見本（examples/ui。Playwright で画面を辿って trace に照らす。壊した版はずれが見つかること）
run 1 env USO800=target/debug/uso800 sh examples/ui/ci.sh
for b in skip-confirm login-anytime; do
  if BUG=$b USO800=target/debug/uso800 sh examples/ui/ci.sh >/dev/null 2>&1; then
    echo "間違えた画面（$b）のずれが見つかりませんでした"; exit 1
  fi
done

printf '\nすべて通りました\n'
