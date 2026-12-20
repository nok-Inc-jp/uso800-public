# セキュリティの方針（Security Policy）

uso800 の脆弱性を見つけたときの知らせ方と、こちらの対応をまとめます。

## 対象の版

| 版 | 直すか |
|---|---|
| `main` の最新 | 直す |
| 0.1.x（いまの版） | 直す |
| それより前 | 直さない |

## 知らせ方

脆弱性は、**公開の Issue や Pull Request に書かないでください**。

- GitHub のこのリポジトリの「Security」タブから「Report a vulnerability」（非公開の報告）で知らせてください: https://github.com/nok-Inc-jp/uso800-public/security/advisories/new
- その画面が使えないときは、リポジトリの持ち主（nok Inc.）に、GitHub を通して非公開で連絡してください

報告には、次を入れてもらえると早く直せます。

- 影響を受ける版（`uso800 --version` の出力やコミット）
- 再現の手順（仕様ファイル・コマンド・入力のログなど、なるべく小さいもの）
- 起きること（落ちる・止まらない・ファイルの外への書き込み・誤った「反例なし」など）

## こちらの対応

- 7 日以内に、受け取ったことを返します
- 30 日以内をめどに、直すか、直さない理由を返します
- 直したら、報告した人と相談して公開の時期を決めます。希望があれば、報告した人の名前を記録に残します

## uso800 にとっての脆弱性

uso800 は、手元で仕様を調べる道具です。次のようなものを脆弱性として扱います。

- 細工した仕様ファイル・ログ（`uso800 trace` の入力・ITF）・JSON で、落ちる、止まらない、メモリを使い尽くす
- MCP サーバー（`uso800 mcp`）やブラウザ版で、渡したファイルの外を読んだり書いたりできる
- 証明書（`--certify`）の検査をすり抜けて、正しくない「反例なし」が受理される

有界の検査で反例が見つからないのは、調べた範囲の外に反例がないことを意味しません。これは仕様どおりの振る舞いで、脆弱性ではありません。

## English summary

Please do not report security issues in public issues or pull requests.
Use GitHub's private vulnerability reporting: https://github.com/nok-Inc-jp/uso800-public/security/advisories/new
We acknowledge reports within 7 days and aim to respond with a fix or an assessment within 30 days.
