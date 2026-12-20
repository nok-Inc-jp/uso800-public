#!/bin/sh
# 実装の例を、uso800 の CLI で調べる流れ（CI に入れるときの形）。
#
#   examples/order-impl/ci.sh                         # 正しい実装: すべて通れば終了コード 0
#   BUG=cancel-shipped examples/order-impl/ci.sh      # 間違えた版: ずれが見つかって終了コード 1
#   PARTIAL=1 examples/order-impl/ci.sh               # refunded を記録しない部分ログ
#   USO800=target/debug/uso800 examples/order-impl/ci.sh
#
# 1. testgen: 仕様からテストケースを作る
# 2. replay : ケースを実装で再生する（accept のログを書く。reject を実装が拒むかを調べる）
# 3. trace  : 実装のログ（accept の再生と、ランダムな操作）を仕様に照らす
set -eu
cd "$(dirname "$0")/../.."

USO800=${USO800:-uso800}
OUT=${OUT:-target/order-impl-ci}
SEEDS=${SEEDS:-20}
EXTRA=""
[ -n "${BUG:-}" ] && EXTRA="$EXTRA --bug $BUG"
[ -n "${PARTIAL:-}" ] && EXTRA="$EXTRA --partial"

cargo build -q -p order-impl
IMPL=target/debug/order-impl
rm -rf "$OUT"
mkdir -p "$OUT/logs"
status=0

"$USO800" testgen examples/order.uso --count 10 --steps 5 --rejects 30 --json --out "$OUT/cases.json" >/dev/null
# shellcheck disable=SC2086
"$IMPL" replay "$OUT/cases.json" --out-dir "$OUT/logs" $EXTRA >"$OUT/replay.txt" || status=1
grep ' NG ' "$OUT/replay.txt" || true

seed=1
while [ "$seed" -le "$SEEDS" ]; do
  # shellcheck disable=SC2086
  "$IMPL" random --seed "$seed" $EXTRA >"$OUT/logs/random-$seed.log.json"
  seed=$((seed + 1))
done

for log in "$OUT"/logs/*.log.json; do
  if ! "$USO800" trace examples/order.uso "$log" --plain >"$OUT/trace.txt"; then
    echo "ずれ: $log"
    sed -n 1,3p "$OUT/trace.txt"
    status=1
  fi
done
[ "$status" -eq 0 ] && echo "実装は仕様どおりです（ケース・ランダム $SEEDS 回）"
exit "$status"
