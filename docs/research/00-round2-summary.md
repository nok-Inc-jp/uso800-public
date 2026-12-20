# 仕様検証言語 Round 2 調査まとめ

調査日: 2026-11-23
詳細は同じフォルダの 01〜06 を参照。

## Round 1 の決定事項（前提）
- 検証対象: 構造の整合性と状態遷移の両方（Alloy 6 相当）
- 文法: Alloy の考え方を受け継いだ独自文法（読みやすい書き方とエラー）
- ソルバー: 差し替えられる設計。最初は純 Rust の SAT で単体バイナリ
- 使い方: CLI、Claude Code（プラグイン／MCP）、ブラウザ（WASM）

## 全体の構成案
```
仕様 → 構文解析 → 型検査 → スコープ確定 → Rel-IR（具体化した関係）
  → Circuit-IR（共有つきブール回路）→ CNF（Tseitin）→ SatBackend
SAT  → 反例 JSON（正本）→ テキスト / DOT / ブラウザ図 / MCP
UNSAT → unsat core → 元の式とソース位置へ逆引き
```
- コアは1つのライブラリにまとめる。CLI・MCP（`mcp` サブコマンド）・WASM は薄い外側にする。

## 領域ごとの要点

### 1. 言語（01-languages.md）
- 受け継ぐ: 関係論理、`run`/`check` とスコープ、`var` とラッソの時相、Forge のテスト構文（`example`、`test expect`）と言語レベル
- 変える: 結合 `.` とフィールド参照の記法を分ける／多重度を合成的にする／フレーム条件の書き忘れを検出する／整数の扱いを明示する／結果に「有界であること」を必ず書く
- 初心者の最多ミスは「制約がゆるすぎる」こと

### 2. SAT への変換（02-sat-encoding.md）
- Kodkod 方式: 関係は上下界つきのブール行列。結合は行列積、量化子は展開
- 疎行列と、共有つきの回路（ハッシュコンシング）は必須（共有なしでは約36倍遅い例）
- 推移閉包は反復二乗（ceil(log n) 回）。近似はせず、有界で正確に実装する
- 対称性の除去は lex-leader。主に UNSAT 側に効く。ON/OFF の差分テストで確認する
- 整数は2の補数のビットベクタ。オーバーフローは巻き戻しにせず「満たせない＋警告」を既定にする案
- unsat core は assumption の選択子による簡易版から始める。回路の各ゲートに origin（ExprId）を持たせる

### 3. 状態遷移（03-temporal.md）
- MVP: `var`、`'`、always／eventually／after／until、init と action、未変更の値を自動で unchanged にする補助、`for N steps` のラッソ BMC、`check`/`run`、デッドロック検査
- 後回し: 過去演算子、releases、公平性、k-induction、外部 nuXmv での無界検査
- 要確認（調査担当の見立て）: 公平性の展開、デッドロックの扱い、k-induction が最も安いという判断

### 4. ソルバー（04-solvers.md）
- 標準: BatSat（純 Rust、MIT、assumption・unsat core あり）。単体バイナリと WASM で共通
- 高速オプション: CaDiCaL（C++、ネイティブのみ、feature で切り替え）
- 将来の SMT: Z3（ネイティブのみ）／予備: Varisat（停滞気味）
- splr は速いが incremental と core がないので不向き
- 自前の薄い trait（new_var / add_clause / solve(assumptions) / value / unsat_core / capabilities）を作り、RustSAT は1つのバックエンドとして使う
- 未検証: BatSat の WASM ビルドとサイズ、Alloy 的な問題でのベンチ

### 5. 反例の見せ方（05-visualization.md）
- 反例 JSON を正本にし、表示はすべてそこから作る
- CLI はテキストの差分表、ブラウザは Cytoscape.js、資料用は DOT
- JSON には、型つきの値、atom の安定 ID、状態ごとの差分、違反した式の ID と部分式の値、core（必ず／可能性）、表示のヒントを持たせる
- 状態遷移は、変化したセルのハイライトと違反ステップの強調。表示テーマは仕様と別ファイルにする

### 6. Claude Code から使う（06-claude-code.md）
- MCP は公式の rmcp crate、stdio で始める
- ツール: parse / check / explain / list_commands（任意で diff_spec）。structuredContent と outputSchema で型つきにする
- サーバー内で LLM は呼ばない。反例の要約は Claude 本体がする
- 回し方: 書く → parse → 小さい範囲で check → explain → 直す。性質文（assert）は凍結し、変えるときは人が承認する
- 研究でも、検証器の結果を返すと LLM の修正の成功率が上がった（Alloy 修復で 38件中28件）

## Round 3 で決めたいこと
1. 名前とリポジトリ（社内のプラグインの一覧 に足すか、別リポジトリにするか）
2. MVP の範囲（上の「状態遷移の MVP」＋構造のどこまでを最初の版に入れるか）
3. 文法の具体的な方針（結合とフィールド参照の記法、多重度、整数）
4. 反例 JSON のスキーマと MCP ツールの入出力を先に固めるか
5. 最初の試作の題材（例: 権限モデル、注文の状態遷移）

## 未確認のまま残っている点
- BatSat の WASM 実ビルド、rmcp の最小 edition、Shlyakhter の対称性除去の詳細、Quint の反例表示
