//! uso800 のコア: 型検査 → スコープ確定 → Rel-IR → Circuit-IR → CNF → `SatBackend`、
//! そして反例 JSON の組み立て。
//!
//! - `circuit` … 共有つき（ハッシュコンシング）のブール回路
//! - `cnf` … 回路から CNF への変換（Tseitin）と `SatBackend` への受け渡し
//! - `matrix` … 関係を表すブール行列と、関係演算（結合・閉包など）
//! - `bitvec` … 整数を表すビットベクタの回路（2 の補数。オーバーフローの検出つき）
//! - `model` … 名前を解決し型を付けた仕様（型付き IR）
//! - `modules` … `module`・`open`・`private` の展開と標準ライブラリ（util/ordering など）
//! - `typeck` … AST から `model` を作る型検査
//! - `bounds` … スコープの確定と宇宙（原子の置き場）
//! - `translate` … `model` の式を行列・回路へ翻訳（構造・時相・整数・文字列）
//! - `conformance` … 実装のログ（状態の列）が仕様で許されるかの検査（トレースの検査）と、ログの形
//! - `eval` … 具体的な解の上で式を評価する評価器（自己検査・証拠・差分テスト）
//! - `example` … `example`（具体的な解がテストを満たすか）の代入を原子に直す
//! - `instance` … 具体的な解と、原子の名前
//! - `run` … コマンド 1 つの「翻訳 → 求解 → 自己検査」（`prepare_command` / `Prepared::solve`）
//! - `symmetry` … 対称性の除去（lex-leader。クラスの隣り合う原子の互換ごとの述語）
//! - `query` … 解の上で文字列の式を評価する（`uso800 eval`・MCP）
//! - `trace` … 状態遷移の解（ラッソ）と各ステップの説明
//! - `diff` … 2 つの仕様の `assert`・`invariant`・`init` の比較（`uso800 diff`・MCP の `diff_spec`）
//! - `requirements` … 要件ファイル（`X.requirements.md`）の読み取りと、仕様との突き合わせ（`uso800 req check`）
//! - `result` … 結果 JSON（counterexample-json.md）の組み立て
#![forbid(unsafe_code)]

pub mod against;
pub mod bitvec;
pub mod bounds;
pub mod cert_export;
pub mod circuit;
pub mod cnf;
pub mod concurrent;
pub mod conformance;
pub mod diff;
pub mod enabled;
pub mod eval;
pub mod example;
pub mod formalize;
pub mod inst;
pub mod inst_json;
pub mod instance;
pub mod itf;
pub mod matrix;
pub mod model;
pub mod modules;
pub mod partial;
pub mod query;
pub mod refine;
pub mod requirements;
pub mod result;
pub mod run;
pub mod source_file;
pub mod stack;
pub mod symmetry;
pub mod trace;
pub mod translate;
pub mod typeck;
pub mod violators;

pub use uso800_sat as sat;
pub use uso800_syntax as syntax;
