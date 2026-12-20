# uso800 hook（post-tool-use と stop）の要件

`hook-stop.uso` の要件です。元の文は `docs/spec/requirements.md` の 4 章と 8.5 節、実装は `crates/uso800-cli/src/hook_cmd.rs` です。
状態は、`.uso800/issues.json` の各ファイルの問題のいちばん重い重さ（`File.worst`）・ファイルがあるか（`File.present`）・入力の `stop_hook_active`（`Hook.active`）・直近の出力（`Hook.out`・`Hook.post`・`Hook.listed`）です。
本物の `uso800 hook` との突き合わせは `scripts/selfcheck-req-test.mjs` が行います（`docs/spec/selfcheck.md` の 4.7）。

この版は、プラグインのスキル `uso800-requirements` が作った版（Stop だけの状態機械）を、post-tool-use・ファイルが消える場合・stop_hook_active が Block のあとで true になる環境の決まりを足して、人が直したものです。

```sh
uso800 req check selfcheck/requirements/hook-stop.requirements.md
uso800 check selfcheck/requirements/hook-stop.uso --all
uso800 test selfcheck/requirements/hook-stop.uso
```

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-HK-01 | 点検の対象のファイルは、問題のいちばん重い重さ（なし・注意・エラー・承認が要る変更のどれか 1 つ）と、ファイルがあるかを持つ。.uso のファイルと要件ファイルがあり、承認が要る変更（git の `HEAD` との差）が出るのは .uso だけ | 構造 | File, SpecFile, Worst, Hook | test approvalOnlySpec, test specWarning | issues.json の severity |
| REQ-HK-02 | はじめは、どのファイルにも問題がなく、stop_hook_active は false で、hook の出力もない | 仮定 | init | test startsClean, test startsIdle | issues.json、stop_hook_active |
| REQ-HK-03 | ファイルを編集すると、そのファイルの分の問題が置き換わる。問題が 0 件ならそのファイルの分が消える。問題があれば additionalContext を、承認が要る変更があれば systemMessage も標準出力に出し、問題がなければ何も出さない | 操作 | edit | test contextOnError, test systemOnApproval, test quietOnClean | 標準出力の JSON、issues.json |
| REQ-HK-04 | ファイルが消えても issues.json のその分は残るが、stop はそのファイルの問題を数えない。同じ名前で戻ると（hook は呼ばれない）、また数える | 操作 | removeFile, restoreFile | test removedFileKeepsWorst, test removedFileNoBlock, test restoredBlocksAgain | issues.json、stop の出力 |
| REQ-HK-05 | Claude が止まろうとすると、止める対象（あるファイルに、エラーか承認が要る変更が残っている）があり stop_hook_active が false のときだけ block を出し、reason に止める対象のファイルを並べる（30 件まで。残りは「ほか N 件」と書く）。ほかは何も出さない。block を出すと、次の stop から stop_hook_active は true になる | 操作 | stop | test blockOnError, test blockOnApproval, test warningOnlySilent, test silentWhileActive, test secondStopSilent | 標準出力（block の JSON か空）、reason のファイル名、終了コード 0 |
| REQ-HK-06 | 新しい依頼が始まると、stop_hook_active は false に戻る | 操作 | newPrompt | test newPromptBlocksAgain | stop_hook_active |
| REQ-HK-07 | stop_hook_active が true で呼ばれたら、止めない | 安全性 | NoBlockWhenInputActive | test noBlockOnActiveInput, test silentWhileActive | 標準出力、stop_hook_active |
| REQ-HK-08 | 止めたときの reason には、止める対象のファイルだけが、全部並ぶ（1 ファイル 1 件のとき。30 件の上限は REQ-HK-05） | 安全性 | BlockListsBlockingFiles | test blockOnError | reason のファイル名 |
| REQ-HK-09 | 止める対象がなければ（直したら・注意だけなら・ファイルが消えたら）止めない | 安全性 | NoBlockWithoutBlocking | test noBlockOnWarning, test fixedNoBlock | 標準出力 |
| REQ-HK-10 | 1 回だけ止める。止めたら stop_hook_active が true になり、新しい依頼まで true のまま | 安全性 | BlockOncePerPrompt | test secondStopSilent, test newPromptBlocksAgain | 標準出力、stop_hook_active |
| REQ-HK-11 | 止める対象があり、stop_hook_active が false なら、必ず止める（止め漏れがない） | 安全性 | NoMissedBlock | test blockOnApproval | 標準出力 |
| REQ-HK-12 | post-tool-use の出力は、編集したファイルの問題で決まる。何も出さないのは問題が 0 件のときだけで、問題が 0 件なら何も出さない。additionalContext だけを出すのは注意かエラー、systemMessage も出すのは承認が要る変更があるとき | 安全性 | PostOutputMatchesWorst | test contextOnError, test quietOnClean | 標準出力の JSON |

## 決まっていないこと

- 入力の JSON が壊れている・issues.json がない・`cwd` がない場合は、何も出さない（4 章）。仕様には書かず、本物のテストで確かめる（`scripts/selfcheck-req-test.mjs`）
- 問題が 30 件を超えると、reason は先頭 30 件だけを並べる。仕様は 1 ファイル 1 件で、この境目に入らないので、`scripts/selfcheck-req-test.mjs` の個別の確かめ（`directSection`）で確かめる
- .uso を編集すると対の要件ファイルの分も置き換わる（要件ファイルを編集したときは、その分だけ）。モデルは 1 ファイルずつなので、これも個別の確かめで見る
- `stop_hook_active` が true になる時期（block のあと・新しい依頼で false に戻る）は Claude Code が決めることで、`stop` と `newPrompt` の中に環境の決まりとして書いた。uso800 の hook が守るのは「入力が true なら止めない」だけ
