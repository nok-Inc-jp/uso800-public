#!/bin/sh
# 画面（examples/ui/app）を、仕様 examples/ui/screens.uso に照らす流れ（Playwright が要る。手元で回す）。
#
#   examples/ui/ci.sh                             # 正しい画面: すべて通れば終了コード 0
#   BUG=skip-confirm examples/ui/ci.sh            # 確認を飛ばす画面: ずれが見つかって終了コード 1
#   BUG=login-anytime examples/ui/ci.sh           # どの画面にもログインがある: 拒むべき操作を受け付けて終了コード 1
#   USO800=target/debug/uso800 examples/ui/ci.sh
#
# 1. testgen: 仕様からテストケース（accept・reject）を作る
# 2. walk   : Playwright で画面を辿り（順路と、ケースの再生）、ログを書く。reject は操作できるボタンがないかを調べる
# 3. trace  : 画面のログを仕様に照らす
set -eu
cd "$(dirname "$0")/../.."

USO800=${USO800:-uso800}
OUT=${OUT:-target/ui-ci}
EXTRA=""
[ -n "${BUG:-}" ] && EXTRA="--bug $BUG"
SPEC=examples/ui/screens.uso
status=0

rm -rf "$OUT"
mkdir -p "$OUT/logs"

"$USO800" testgen "$SPEC" --count 6 --steps 6 --rejects 40 --json --out "$OUT/cases.json" >/dev/null
# shellcheck disable=SC2086
node examples/ui/app/walk.cjs --out "$OUT/logs" --cases "$OUT/cases.json" $EXTRA || status=1

for log in "$OUT"/logs/*.log.json; do
  if ! "$USO800" trace "$SPEC" "$log" --plain >"$OUT/trace.txt"; then
    echo "ずれ: $log"
    sed -n 1,6p "$OUT/trace.txt"
    status=1
  fi
done
[ "$status" -eq 0 ] && echo "画面は仕様どおりです（順路 2 本・ケースの再生）"
exit "$status"
