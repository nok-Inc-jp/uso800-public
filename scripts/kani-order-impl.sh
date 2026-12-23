#!/bin/sh
# 注文の実装（examples/order-impl）を、仕様から作った Kani のハーネスで調べる（手で回す。check-all には入れない）。
#
#   sh scripts/kani-order-impl.sh                 # 正しい実装（通る）と、間違えた 7 版（どれも見つかる）
#   sh scripts/kani-order-impl.sh ship-unpaid     # 指定した間違いだけ（正しい実装は回さない）
#   sh scripts/kani-order-impl.sh correct         # 正しい実装だけ
#   JOBS=1 sh scripts/kani-order-impl.sh          # ハーネスの並列数（既定 2。メモリが足りなければ 1）
#
# 要るもの: Kani（`cargo install --locked kani-verifier && cargo kani setup`。動作確認は 0.68.0）、uso800（target/debug/uso800）。
# 検査の範囲は「注文 2 件・品物 1 個・unwind 4 まで」（生成したファイルの先頭に書いてある）。
# 3 件にすると CBMC がメモリを使い切るので、この範囲にしている。
set -eu
cd "$(dirname "$0")/.."

USO800=${USO800:-target/debug/uso800}
JOBS=${JOBS:-2}
GEN=examples/order-impl/src/spec_order.rs
OUT=target/kani-order-impl
mkdir -p "$OUT"

# 1. 生成したハーネスが、仕様の最新と同じか（違えば作り直す）
"$USO800" export kani examples/order.uso --scope "2 Order, 1 Item" --unwind 4 --out "$OUT/spec_order.rs" --plain >/dev/null
if ! diff -q "$OUT/spec_order.rs" "$GEN" >/dev/null; then
  echo "生成したハーネス（$GEN）が古いです。次で作り直してください:"
  echo "  $USO800 export kani examples/order.uso --scope \"2 Order, 1 Item\" --unwind 4 --out $GEN"
  exit 1
fi

run() { # run NAME BUG   → 終了コード 0 = 全ハーネスが通った、1 = どれかが破れた
  name=$1; bug=$2
  start=$(date +%s)
  if [ -n "$bug" ]; then
    ORDER_BUG="$bug" cargo kani -p order-impl -j "$JOBS" --output-format terse >"$OUT/$name.log" 2>&1 && rc=0 || rc=1
  else
    cargo kani -p order-impl -j "$JOBS" --output-format terse >"$OUT/$name.log" 2>&1 && rc=0 || rc=1
  fi
  end=$(date +%s)
  failed=$(grep -E '^Verification failed for - ' "$OUT/$name.log" | sed 's/.*proofs:://' | tr '\n' ' ')
  echo "  $name: $([ $rc -eq 0 ] && echo '全ハーネスが通りました' || echo "破れたハーネス: ${failed:-（ビルドの失敗かもしれません: $OUT/$name.log）}") ($((end - start)) 秒)"
  return $rc
}

want="${*:-all}"
status=0
echo "Kani: 注文 2 件・品物 1 個・unwind 4 まで（全部の状態・引数で）"
case " $want " in
*" all "* | *" correct "*)
  run correct "" || { echo "NG: 正しい実装が検査を通りません（$OUT/correct.log）"; status=1; } ;;
esac
bugs="ship-unpaid pay-cancelled cancel-shipped strict-cancel refund-rewrites-status cancel-touches-next double-refund"
[ "$want" != "all" ] && [ "$want" != "correct" ] && bugs="$want"
case " $want " in
*" correct "*) bugs="" ;;
esac
for b in $bugs; do
  if run "$b" "$b"; then
    echo "NG: 間違い $b が見つかりませんでした"; status=1
  fi
done
[ "$status" -eq 0 ] && echo "すべて期待どおりです（正しい実装は通り、間違いはどれも見つかりました）"
exit "$status"
