#!/bin/sh
# cargo-fuzz（libFuzzer。nightly）の標的を手元で回す（.github/workflows/fuzz.yml と同じ中身。Round 23）。
#
#   sh scripts/fuzz-local.sh [秒（既定 300）] [標的 ...（既定 spec log itf spec_and_log）]
#
# 要るもの: `rustup toolchain install nightly --profile minimal` と `cargo install cargo-fuzz --locked`。
# 標的は並べて同時に回す。落ちた入力は fuzz/artifacts/<標的>/ に残る（コーパスと一緒に git には入れない）。
# 形式化の手助け（Round F）の標的は import・formalize_draft・formalize_compare（既定には入れない。名前を並べて回す）。
# 終了コード: 0 = どの標的も落ちなかった、1 = 落ちた標的がある。
set -u
cd "$(dirname "$0")/.."
SECONDS_EACH=${1:-300}
[ $# -gt 0 ] && shift
TARGETS=${*:-spec log itf spec_and_log req}

seed() {
  mkdir -p "fuzz/corpus/$1"
  case "$1" in
    spec)
      # わざと難しくした題材（hard_*.uso と、時間切れを確かめる against/timeout.uso）は種にしない。上限なしで解くと
      # 決着しないのが正しいので、libFuzzer が「止まらない」と誤って報告する（決定的なファザーの crates/uso800-fuzz/src/corpus.rs も hard_*.uso を外している）。
      # 実際のソフトウェアの検査で、遅いと分かって `-slow.uso` と名づけたもの（Round 65・75）も、同じ理由で種にしない（corpus.rs と同じ除外）
      # 前の回で入った種も消す
      rm -f fuzz/corpus/spec/*_hard_*.uso fuzz/corpus/spec/*_against_timeout.uso fuzz/corpus/spec/*-slow.uso
      find examples crates -name '*.uso' -size -12k ! -name 'hard_*' ! -name '*-slow.uso' ! -path '*/against/timeout.uso' \
        -exec sh -c 'cp "$1" "fuzz/corpus/spec/$(echo "$1" | tr / _)"' _ {} \;
      # 重い題材の一覧（crates/uso800-fuzz/slow-seeds.txt。Round 85）も、corpus.rs と同じく外す
      sed 's/#.*//' crates/uso800-fuzz/slow-seeds.txt | while read -r f; do
        [ -n "$f" ] && rm -f "fuzz/corpus/spec/$(echo "$f" | tr / _)"
      done
      ;;
    log)
      cp examples/conformance/order-ok.json examples/conformance/order-bad.json examples/conformance/order-partial-ok.json examples/conformance/order-nodes-ok.json fuzz/corpus/log/
      ;;
    itf)
      cp examples/conformance/*.itf.json fuzz/corpus/itf/
      ;;
    req)
      # 先頭の 1 バイト（仕様の選び方）をつけた、要件ファイルの種
      i=0
      for f in examples/requirements/*.requirements.md; do
        { printf "\\00$i"; cat "$f"; } > "fuzz/corpus/req/$(basename "$f")"
        i=$((i+1))
      done
      ;;
    import)
      # 先頭の 1 バイト（偶数 = SQL、奇数 = JSON）をつけた種
      { printf '\000'; cat examples/formalize/library.sql; } > fuzz/corpus/import/library.sql
      { printf '\001'; cat examples/formalize/library.openapi.json; } > fuzz/corpus/import/library.json
      ;;
    formalize_draft)
      i=0
      for f in examples/order.requirements.md examples/requirements/*.requirements.md; do
        { printf "\00$((i % 2))"; cat "$f"; } > "fuzz/corpus/formalize_draft/$i.md"
        i=$((i+1))
      done
      ;;
    formalize_compare)
      printf 'always lone B.h' > fuzz/corpus/formalize_compare/lone
      printf 'always all b: B | some b.h implies after no b.h' > fuzz/corpus/formalize_compare/after
      printf 'eventually no B.h' > fuzz/corpus/formalize_compare/eventually
      ;;
    spec_and_log)
      for f in examples/conformance/order-ok.json examples/conformance/order-partial-ok.json; do
        { cat examples/order.uso; printf '\0\0\0'; cat "$f"; } > "fuzz/corpus/spec_and_log/$(basename "$f")"
      done
      ;;
  esac
}

cargo +nightly fuzz build || exit 2
mkdir -p target/fuzz-local
pids=""
for t in $TARGETS; do
  seed "$t"
  mkdir -p "fuzz/artifacts/$t"
  cargo +nightly fuzz run "$t" -- \
    -max_total_time="$SECONDS_EACH" -timeout=30 -rss_limit_mb=4096 -max_len=20000 \
    -dict=fuzz/uso.dict > "target/fuzz-local/$t.log" 2>&1 &
  pids="$pids $!:$t"
done
status=0
for p in $pids; do
  pid=${p%%:*}; t=${p#*:}
  if wait "$pid"; then
    echo "  $t: 落ちなかった（$(tr '\r' '\n' < "target/fuzz-local/$t.log" | sed -n 's/^Done \([0-9]*\) runs.*/\1/p' | tail -1) 回。ログ target/fuzz-local/$t.log）"
  else
    echo "  $t: 落ちた（fuzz/artifacts/$t/。ログ target/fuzz-local/$t.log）"
    status=1
  fi
done
exit $status
