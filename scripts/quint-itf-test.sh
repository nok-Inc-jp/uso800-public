#!/bin/sh
# Quint の実物の ITF を `uso800 trace --itf` に通す（Round 20。CI の `quint` ジョブが回す。docs/spec/conformance.md の 12.9）。
#
#   USO800=target/debug/uso800 sh scripts/quint-itf-test.sh
#
# 1. examples/conformance/order.qnt（examples/order.uso と同じ意味の Quint の仕様）から
#    `quint run --mbt --out-itf` でトレースを作り、すべて `uso800 trace --itf --map` で「仕様どおり」（終了コード 0）になること
# 2. examples/conformance/order-cancel-shipped.qnt（出荷済みもキャンセルできる、わざと違う仕様）のトレースを同じように通すと、
#    ずれ（終了コード 1）が 1 件以上見つかること（0 と 1 以外の終了コードは失敗）
#
# Quint が手元にないときは、トレースの置き場を渡すと、Quint の実行を省いて同じ流れを確かめる（手書きの ITF で確かめる用）:
#   QUINT_GOOD_DIR=DIR QUINT_BAD_DIR=DIR USO800=... sh scripts/quint-itf-test.sh
# 環境変数: QUINT（quint のコマンド。既定 quint）、TRACES（トレースの数。既定 100）、STEPS（1 本の最大ステップ。既定 15）、OUT（作業場所）
set -eu
cd "$(dirname "$0")/.."

USO800=${USO800:-uso800}
QUINT=${QUINT:-quint}
TRACES=${TRACES:-100}
STEPS=${STEPS:-15}
OUT=${OUT:-target/quint-itf}
SPEC=examples/order.uso
MAP=examples/conformance/order-quint-run.map.json

rm -rf "$OUT"
mkdir -p "$OUT/good" "$OUT/bad"

gen() { # gen QNT DIR
  # --n-traces は「最も長いトレースを N 本」残す（違反がないとき）。{seq} は番号に置き換わる
  "$QUINT" run "$1" --mbt --seed=1 --verbosity=0 --max-steps="$STEPS" --n-traces="$TRACES" \
    --max-samples=$((TRACES * 20)) --out-itf="$2/out_{seq}.itf.json"
}

if [ -n "${QUINT_GOOD_DIR:-}" ]; then
  good=$QUINT_GOOD_DIR
else
  "$QUINT" --version
  gen examples/conformance/order.qnt "$OUT/good"
  good=$OUT/good
fi
if [ -n "${QUINT_BAD_DIR:-}" ]; then
  bad=$QUINT_BAD_DIR
else
  gen examples/conformance/order-cancel-shipped.qnt "$OUT/bad"
  bad=$OUT/bad
fi

# ITF のトレースに「出荷済み（SHIPPED）の注文が、次の状態で取り消し（CANCELLED）になる」遷移があれば 1、なければ 0。
# order.uso はこの遷移だけを許さないので、uso800 の判定（ずれ）と 1 本ずつ一致するはず（わざとの違い以外の理由でずれていないことを確かめる）。
shipped_cancel() {
  node -e '
    const t = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
    const st = t.states.map((s) => new Map((s.status && s.status["#map"]) || []));
    let hit = 0;
    for (let i = 0; i + 1 < st.length; i++)
      for (const [o, v] of st[i]) if (v === "SHIPPED" && st[i + 1].get(o) === "CANCELLED") hit = 1;
    process.stdout.write(String(hit));
  ' "$1"
}

# run DIR → 標準出力に「通った数 ずれた数」。0・1 以外の終了コードは失敗。
# ずれ（終了コード 1）と、出荷済みの取り消しを含むことが、1 本ずつ一致しなければ失敗
run_dir() {
  ok=0
  div=0
  n=0
  for f in "$1"/*.itf.json; do
    [ -e "$f" ] || { echo "ITF がありません: $1" >&2; exit 1; }
    n=$((n + 1))
    code=0
    "$USO800" trace "$SPEC" --itf "$f" --map "$MAP" --plain >"$OUT/last.txt" 2>&1 || code=$?
    case $code in
      0) ok=$((ok + 1)) ;;
      1) div=$((div + 1)); cp "$OUT/last.txt" "$OUT/diverge-$n.txt" ;;
      *) echo "trace が終了コード $code: $f" >&2; cat "$OUT/last.txt" >&2; exit 1 ;;
    esac
    want=$(shipped_cancel "$f")
    if [ "$code" -ne "$want" ]; then
      echo "判定が食い違い: $f（uso800 の終了コード $code、出荷済みの取り消しを含む=$want）" >&2
      cat "$OUT/last.txt" >&2
      exit 1
    fi
  done
  echo "$ok $div"
}

set -- $(run_dir "$good")
echo "order.qnt: 仕様どおり $1 本、ずれ $2 本"
if [ "$2" -ne 0 ] || [ "$1" -lt 1 ]; then
  echo "失敗: order.qnt のトレースは、すべて仕様どおりのはず" >&2
  exit 1
fi
set -- $(run_dir "$bad")
echo "order-cancel-shipped.qnt: 仕様どおり $1 本、ずれ $2 本"
if [ "$2" -lt 1 ]; then
  echo "失敗: 出荷済みをキャンセルできる仕様のトレースから、ずれが見つかるはず" >&2
  exit 1
fi
echo "OK"
