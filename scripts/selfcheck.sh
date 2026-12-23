#!/bin/sh
# uso800 で uso800 を検査する（docs/spec/selfcheck.md の 4 章。CI の `check` ジョブと同じ）
#
#   USO800=target/debug/uso800 sh scripts/selfcheck.sh
#
# 1. selfcheck/*.uso の全部のコマンドを回す（`check --all`）。check は反例なし、run は sat のはず（終了コード 0）
# 2. 関係のテスト（`assert P is sufficient for Q` など）と test expect を回す（`uso800 test`）
# 3. selfcheck/requirements/*.uso（要件の段階そのものの仕様）は、要件ファイルも調べる（`req check` はエラー 0・注意 0）
# 4. モデルに基づくテスト: 仕様の条件・個数・判定の定義を、本物の実装（CLI）と突き合わせる
# 5. Forge・Electrum・Quint の機能の一覧の主張に、証拠か理由があるか（selfcheck/features。selfcheck.md の 7 章）
set -eu
USO800="${USO800:-target/debug/uso800}"

for f in selfcheck/*.uso; do
  echo "== $f"
  # パイプにすると終了コードが tail のものになるので、いったん変数に入れる（失敗したら set -e で止まる）
  out=$("$USO800" check "$f" --all --plain) || { echo "$out"; exit 1; }
  echo "$out" | tail -1
  out=$("$USO800" test "$f" --plain) || { echo "$out"; exit 1; }
  echo "$out" | tail -1
done

for f in selfcheck/requirements/*.uso; do
  echo "== $f"
  req="${f%.uso}.requirements.md"
  out=$("$USO800" req check "$req" --plain) || { echo "$out"; exit 1; }
  echo "$out" | tail -1
  case "$out" in *"エラー 0 件、注意 0 件"*) ;; *) echo "$out"; echo "要件ファイルに注意が残っています: $req"; exit 1 ;; esac
  out=$("$USO800" check "$f" --all --plain) || { echo "$out"; exit 1; }
  echo "$out" | tail -1
  out=$("$USO800" test "$f" --plain) || { echo "$out"; exit 1; }
  echo "$out" | tail -1
done

node scripts/selfcheck-explore-test.mjs "$USO800"
node scripts/selfcheck-all-test.mjs "$USO800"
node scripts/selfcheck-partial-test.mjs "$USO800" --count "${PARTIAL_COUNT:-30}"
node scripts/selfcheck-req-test.mjs "$USO800" --hook-count "${REQ_HOOK_COUNT:-24}" --req-count "${REQ_REQ_COUNT:-120}" --diff-count "${REQ_DIFF_COUNT:-60}"
node scripts/feature-coverage.mjs "$USO800"
