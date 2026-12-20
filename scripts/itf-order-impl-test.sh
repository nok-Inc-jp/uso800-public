#!/bin/sh
# 実装の例（examples/order-impl）のログを ITF に変えて `trace --itf` に通す（Round 19。examples/order-impl は変えない）。
#
#   USO800=target/debug/uso800 sh scripts/itf-order-impl-test.sh             # 正しい実装: すべて通る
#   USO800=target/debug/uso800 BUG=cancel-shipped sh scripts/itf-order-impl-test.sh   # 間違い: ITF でも同じようにずれが見つかる
#   PARTIAL=1 ...                                                          # refunded を記録しない部分ログ
#
# 各ログについて、元のログの `trace` と、ITF に変えたあとの `trace --itf` の終了コードが同じなことを確かめる
# （正しい実装は 0、間違いは 1 になるものがある）。終了コードが食い違えば失敗。
# BUG を付けたときは、ずれが 1 件以上見つかることも確かめる。
set -eu
cd "$(dirname "$0")/.."

USO800=${USO800:-uso800}
OUT=${OUT:-target/itf-order-impl}
SEEDS=${SEEDS:-20}
EXTRA=""
[ -n "${BUG:-}" ] && EXTRA="$EXTRA --bug $BUG"
[ -n "${PARTIAL:-}" ] && EXTRA="$EXTRA --partial"

cargo build -q -p order-impl
IMPL=target/debug/order-impl
rm -rf "$OUT"
mkdir -p "$OUT/logs" "$OUT/itf"

"$USO800" testgen examples/order.uso --count 10 --steps 5 --rejects 30 --json --out "$OUT/cases.json" >/dev/null
# shellcheck disable=SC2086
"$IMPL" replay "$OUT/cases.json" --out-dir "$OUT/logs" $EXTRA >"$OUT/replay.txt" || true
seed=1
while [ "$seed" -le "$SEEDS" ]; do
  # shellcheck disable=SC2086
  "$IMPL" random --seed "$seed" $EXTRA >"$OUT/logs/random-$seed.log.json"
  seed=$((seed + 1))
done

status=0
total=0
diverged=0
for log in "$OUT"/logs/*.log.json; do
  name=$(basename "$log" .log.json)
  total=$((total + 1))
  code_log=0
  "$USO800" trace examples/order.uso "$log" --plain >/dev/null || code_log=$?
  "$USO800" itf export examples/order.uso "$log" --out "$OUT/itf/$name.itf.json"
  code_itf=0
  "$USO800" trace examples/order.uso --itf "$OUT/itf/$name.itf.json" --plain >"$OUT/trace.txt" || code_itf=$?
  if [ "$code_log" -ne "$code_itf" ]; then
    echo "終了コードが食い違います: $log（ログ $code_log・ITF $code_itf）"
    sed -n 1,3p "$OUT/trace.txt"
    status=1
  fi
  [ "$code_itf" -eq 1 ] && diverged=$((diverged + 1))
done
echo "ログ $total 件を ITF にして調べました（ずれ $diverged 件）"
if [ -n "${BUG:-}" ] && [ "$diverged" -eq 0 ]; then
  echo "BUG=$BUG なのに、ITF でずれが見つかりませんでした"
  status=1
fi
if [ -z "${BUG:-}" ] && [ "$diverged" -ne 0 ]; then
  echo "正しい実装なのに、ITF でずれが見つかりました"
  status=1
fi
exit "$status"
