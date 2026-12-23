#!/usr/bin/env node
// 実物の検査の手引き（docs/guide/real-software-howto.md）の見本（examples/guide/real-software/）の検査（Round 110）。
//
//   node scripts/examples-guide-real-test.mjs target/debug/uso800
//
// 各見本を `check --all --plain --inst-from` で回し、手引きに書いた結果（違反・反例なし・エラー）と一致することを確かめる。
// 手引きの文と見本がずれたら、ここが落ちる。
import { spawnSync } from 'node:child_process';

const uso = process.argv[2] ?? 'target/debug/uso800';
const dir = 'examples/guide/real-software';

// expect: check ごとの結果。v = 違反（反例あり）・ok = 反例なし。error を持つものは、型検査のエラー（終了コード 2）でその文字列が出ること
const cases = [
  { spec: 'inst-from-facts', facts: 'inst-from-facts', expect: { UiSkipsApp: 'v', DomainNeverImportsUi: 'ok' } },
  { spec: 'whatif-exit-code', facts: 'whatif-exit-code-real', expect: { FailureIsReported: 'v' } },
  { spec: 'whatif-exit-code', facts: 'whatif-exit-code-fixed', expect: { FailureIsReported: 'ok' } },
  { spec: 'drop-events', facts: 'drop-events-real', expect: { UrlCatchesUp: 'v' } },
  { spec: 'drop-events', facts: 'drop-events-queued', expect: { UrlCatchesUp: 'ok' }, slow: true },
  { spec: 'exit-code-chain', facts: 'exit-code-chain', expect: { AsIsReportsFailure: 'v', FixedReportsFailure: 'ok' } },
  { spec: 'declarative-rules', facts: 'declarative-rules', expect: { SensitiveNotPublic: 'ok', WriteNeedsSignIn: 'v' } },
  { spec: 'count-match', facts: 'count-match', expect: { DocMatchesCode: 'v', NoMismatch: 'v' } },
  { spec: 'import-net', facts: 'import-net', expect: { Acyclic: 'v', AllReachable: 'v' } },
  { spec: 'bounded-retry', facts: 'bounded-retry', expect: { NeverOverMax: 'ok', EventuallySucceeds: 'v' } },
  { spec: 'conversion', facts: 'conversion', expect: { HigherRankHasMoreQuota: 'ok', StaleIsFlagged: 'v', CapStaysInWidth: 'ok' } },
  { spec: 'conversion', facts: 'conversion-raw', error: 'E0360' },
];

let fail = 0;
for (const c of cases) {
  if (c.slow && process.env.SKIP_SLOW) continue;
  const r = spawnSync(uso, ['check', `${dir}/${c.spec}.uso`, '--all', '--plain', '--inst-from', `${dir}/${c.facts}.json`], { encoding: 'utf8' });
  const out = (r.stdout ?? '') + (r.stderr ?? '');
  const label = `${c.spec} + ${c.facts}`;
  if (c.error) {
    if (r.status !== 2 || !out.includes(c.error)) {
      console.log(`NG  ${label}: 終了コード 2 と ${c.error} を期待しましたが、${r.status}`);
      fail = 1;
    } else console.log(`ok  ${label}（${c.error}）`);
    continue;
  }
  const got = {};
  let cur = null;
  for (const line of out.split('\n')) {
    const m = line.match(/^# check (\S+)/);
    if (m) cur = m[1];
    else if (cur && line.startsWith('違反:')) { got[cur] = 'v'; cur = null; }
    else if (cur && line.startsWith('反例なし')) { got[cur] = 'ok'; cur = null; }
  }
  const want = JSON.stringify(c.expect);
  const have = JSON.stringify(Object.fromEntries(Object.keys(c.expect).map((k) => [k, got[k]])));
  const code = Object.values(c.expect).includes('v') ? 1 : 0;
  if (want !== have || r.status !== code) {
    console.log(`NG  ${label}: 期待 ${want}（終了コード ${code}）、結果 ${have}（終了コード ${r.status}）`);
    fail = 1;
  } else console.log(`ok  ${label}`);
}
process.exit(fail);
