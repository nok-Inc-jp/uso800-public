//! MCP ツールの中身。rmcp に依存しない（同期の関数）ので、そのままテストできる。
//!
//! どのツールも、仕様のエラー（構文・型・ファイルが読めない・使い方の誤り）は通常の出力として返す。
//! 内部の障害（panic など）だけが、サーバー側で `isError` になる。文言は常に真面目。

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uso800_core::concurrent::MergeOptions;
use uso800_core::conformance::{ConformStatus, check_log_merge, check_log_text_merge};
use uso800_core::eval::Evaluator;
use uso800_core::model::{
    CheckTarget, CommandKind, FactKind, Model, Quant, Sort, TExpr, TExprKind,
};
use uso800_core::query::{self, QueryEnv, QueryError, Solution, evaluate};
use uso800_core::result::{
    ResultJson, SCHEMA_VERSION, SourceInfo, TestOutcome, Timing, build_result_with,
};
use uso800_core::run::testgen::{GenOptions, generate_json};
use uso800_core::run::{Outcome, OutcomeKind, Skolem, prepare_command};
use uso800_core::sat::{BatSatBackend, SatBackend};
use uso800_syntax::DiagnosticJson;
use uso800_syntax::diag::SpanJson;

use crate::cheatsheet::CHEATSHEET;
use crate::diff::{DiffItem, DiffSummary, diff_specs, tag_diagnostics};
use crate::limits::{Limits, LimitsArg, Omitted, truncate_result};
use crate::schema::{
    DiagnosticObj, EnabledObj, FreeObj, QueryValueObj, ResultObj, SimulateObj, TestEntryObj,
    TestgenObj, TraceCheckObj,
};
use crate::spec::{
    BoundsArg, CommandInfo, CommandRef, Spec, TestInfo, apply_bounds, diag_objs, list_commands,
    list_tests, load_spec, load_spec_with_inst, select_commands,
};
use crate::store::{MAX_STORED, Store, Stored};

// ---- 共通の型 ----

/// 使い方の誤りなど、仕様のエラーではない失敗（通常の出力として返す）。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ToolError {
    /// `usage`（引数の誤り）・`not_found`（result_id・atom・名前がない）・`no_solution`（インスタンスがない結果）・`eval`（評価できない式）。
    pub kind: String,
    pub message: String,
    pub message_en: String,
}

impl ToolError {
    fn new(kind: &str, ja: impl Into<String>, en: impl Into<String>) -> ToolError {
        ToolError {
            kind: kind.to_string(),
            message: ja.into(),
            message_en: en.into(),
        }
    }
}

/// 仕様の入力（`source` か `path` のどちらか一方）。
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct SourceArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
}

impl SourceArgs {
    fn load(&self) -> Result<Spec, Vec<DiagnosticJson>> {
        load_spec(self.source.as_deref(), self.path.as_deref()).map_err(|e| e.diagnostics)
    }
}

// ---- list_commands ----

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct FileInfo {
    /// 仕様が読めたか（エラーがなければ `true`）。
    pub ok: bool,
    pub file: String,
    pub diagnostics: Vec<DiagnosticObj>,
    /// `check` / `run` コマンド（`check` の `command` に名前か番号で指定できる）。
    pub commands: Vec<CommandInfo>,
    /// `test expect` のテストと `example`（`test` ツールが実行するもの。`example` は `expect` が `"example"`）。
    pub tests: Vec<TestInfo>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ListCommandsOut {
    pub schema_version: String,
    /// 文法の早見表（Markdown）。
    pub cheatsheet: String,
    /// `source` か `path` を渡したときだけ。
    pub file: Option<FileInfo>,
}

// ---- parse ----

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ParseOut {
    pub schema_version: String,
    /// 構文・型にエラーがなければ `true`（警告だけでも `true`）。
    pub ok: bool,
    pub diagnostics: Vec<DiagnosticObj>,
}

// ---- check ----

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct CheckArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
    /// コマンドの名前か番号（`list_commands` の `index`）。省くと check と run をすべて実行する。
    pub command: Option<CommandRef>,
    /// スコープの上書き（`default`・`steps`・`bits`・`scopes`）。
    pub bounds: Option<BoundsArg>,
    /// 結果の大きさの上限（`max_atoms`・`max_tuples`・`max_states`）。
    pub limits: Option<LimitsArg>,
    /// コマンドごとの SAT の時間の上限（秒。正の数。小数も可）。省くと上限なし（既定）。
    /// 上限に達したコマンドは `status: "timeout"`（反例が見つかったとも、ないと確かめられたとも言えない）。
    /// 最小化の途中で上限に達したときは、そこまでの最良のインスタンスを返す（status は `violation`・`sat` のまま、`minimized.proven` は `false`）。
    pub timeout_seconds: Option<f64>,
    /// 最小の反例・例を探す（Round 26）。目的は `atoms`（原子の総数）・sig の名前（その原子の数）・整数の式（`sum o: Order | o.size`）を `,` でつないだもの
    /// （先の項目ほど優先。辞書式）。向きを変えるには `maximize #Order` のように書く。結果に `minimized`（値・`proven`・反復の回数）が付く。
    /// 最小は、いつも `bounds` のスコープの中での最小。`check deadlock`・`check inductive`・`unbounded steps` のコマンドには付けられない
    /// （`command` を省いたときは、それらをそのまま実行する。E0365）。ソースの `minimize` を置き換える。
    pub minimize: Option<String>,
    /// `minimize` の最大化版（向きを書かない項目を最大化する）。`minimize` とは一緒に使えない。
    pub maximize: Option<String>,
    /// `true` にすると、「反例なし」の `check` の前提（表明が `P implies Q` の形のときの `P`）が成り立つかの確認をしない
    /// （CLI の `--no-vacuity`）。省くと確認する。前提が一度も成り立たないと、結果に `vacuity` と警告 `E0353` が付く（Round 31）。
    pub no_vacuity: Option<bool>,
    /// `true` にすると、このコマンドだけ公平性の仮定（`fair action`）を外す（CLI の `--no-fairness`。`option fairness = off` と同じ効き目。Round 45）。
    /// 省くと、仕様に書いた公平性を仮定する。結果の `bounds.fairness` は、外したときは出ない。
    pub no_fairness: Option<bool>,
    /// `true` にすると、桁あふれで反例を見落としていないかの確認（警告 `E0333`）をしない（CLI の `--no-overflow-check`。Round 45）。
    /// 確認は既定で行い、整数の演算を使う「反例なし」の `check` だけが対象になる。`no_vacuity` はこの確認を止めない。
    pub no_overflow_check: Option<bool>,
    /// 外のデータから読む部分インスタンス（`inst` と同じ意味。Round 31）。`{"sigs": {"A": ["a1", "a2"]}, "fields": {"f": [["a1", "a2"]]}}`
    /// の形（値が配列なら `=`、`{"in": …, "ni": …}` なら上界・下界。`"@Name"` は `one sig`・enum の値）。
    /// `inst` を書いていない `run`・`check`（`check inductive`・`unbounded steps` を除く）に付く。`inst_from_path` とは一緒に使えない。
    pub inst_from: Option<serde_json::Value>,
    /// 部分インスタンスの JSON ファイルのパス（`inst_from` の代わり）。
    pub inst_from_path: Option<String>,
    /// `true` なら、時相の結果の `trace` に、戻り先へ戻る最後の遷移のあとの状態（`loop_state`）を足す（再生の道具向け。Round 31）。
    pub loop_state: Option<bool>,
    /// 1〜1000 の整数。結果に `label_permutations`（見つけたインスタンスの原子の名前を同じ sig の中で並べ替えた版を、決定的な順に最大この数まで）を足す
    /// （CLI の `--permute-labels N`。Round 35・42）。
    pub permute_labels: Option<usize>,
}

/// `test` ツールの入力。
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct TestArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
    /// テストごとの SAT の時間の上限（秒。正の数。小数も可）。省くと上限なし（既定）。
    /// 上限に達したテストは skipped（status: "timeout"）。
    pub timeout_seconds: Option<f64>,
    /// 参照の仕様（人が承認したもの）のテキスト。渡すと、`source`・`path` のテストを参照の仕様でも実行して、
    /// 結果が食い違うかをテストごとに返す（`against` の出力。Round 26）。
    pub against: Option<String>,
    /// 参照の仕様ファイルのパス（`against` の代わり）。
    pub against_path: Option<String>,
    /// `against` と一緒に: 参照の仕様の変異を作る個数（1〜200）。参照で合格するテストのどれかが変異で不合格になれば、
    /// その変異を殺したことになる。殺せなかった変異は、意味が変わらない変異かもしれない。
    pub mutants: Option<usize>,
    /// 変異を選ぶ種（既定 0。同じ種なら同じ変異）。
    pub seed: Option<u64>,
}

/// `timeout_seconds` の検査（正の有限な数だけ）。
fn check_timeout(t: Option<f64>) -> Result<Option<f64>, (String, String)> {
    match t {
        None => Ok(None),
        Some(s) if s.is_finite() && s > 0.0 => Ok(Some(s)),
        Some(s) => Err((
            format!("timeout_seconds には正の数（秒）が必要です（{s}）"),
            format!("`timeout_seconds` must be a positive number of seconds (got {s})"),
        )),
    }
}

/// 時間の上限（`timeout_seconds`）に達して決着がつかなかったことの `ToolError`（`kind: "timeout"`。診断コード E0902）。
fn timeout_tool_error() -> ToolError {
    let (ja, en) = uso800_core::partial::timeout_message();
    ToolError::new("timeout", format!("[E0902] {ja}"), format!("[E0902] {en}"))
}

/// `trace_check` の `next`（埋め方の数）の上限。
pub const MAX_TRACE_NEXT: usize = 100;

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct CheckOut {
    pub schema_version: String,
    /// コマンドを実行できたか。反例があっても `true`（結果は `results[].status` を見る）。
    pub ok: bool,
    /// コマンドごとの結果 JSON。`result_id` で `explain` と `eval` に渡せる。
    pub results: Vec<ResultObj>,
    /// 仕様の構文・型の診断（エラーがあるときは `results` は空）。
    pub diagnostics: Vec<DiagnosticObj>,
    pub errors: Vec<ToolError>,
}

// ---- explore ----

#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct ExploreArgs {
    /// 元にするインスタンスの `result_id`（`check` か `explore` が返したもの。反例・例のある結果）。
    pub result_id: String,
    /// 操作: `fork`（状態 `k` までは同じで、その先が違う）・`new_init`（構造は同じで、初期状態が違う）・
    /// `new_config`（構造が違う）・`new_trace`（構造も初期状態も同じで、経路が違う）。
    pub op: String,
    /// `fork` の K（状態の番号。0 以上、元のインスタンスの状態の数より小さい）。
    pub k: Option<usize>,
    /// 探すインスタンスの数の上限（既定 1）。
    pub count: Option<usize>,
    /// 結果の大きさの上限。
    pub limits: Option<LimitsArg>,
    /// この探索全体の SAT の時間の上限（秒。正の数。小数も可）。省くと上限なし（既定）。
    /// 上限に達すると、そこまでに見つけたインスタンスを返し、`timed_out: true`（`exhausted` は `false`。「これ以上ない」とは確かめられていない）。
    pub timeout_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ExploreOut {
    pub schema_version: String,
    /// 操作を実行できたか。別のインスタンスがなくても `true`（`found` と `exhausted` を見る）。
    pub ok: bool,
    /// 元にしたインスタンスの `result_id`。
    pub result_id: String,
    pub op: String,
    /// 見つけたインスタンスの数。
    pub found: usize,
    /// これ以上ないと確かめられたか（`found` が `count` に届いて止まったときは `false`。時間切れのときも `false`）。
    pub exhausted: bool,
    /// 時間の上限（`timeout_seconds`）で探索が途中で止まったか（`true` のときだけ付く）。このとき `exhausted` は `false` で、
    /// 診断 `E0902` が `diagnostics` に付く。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
    /// 診断（時間切れの `E0902` だけ。ないときは付かない）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<DiagnosticObj>,
    /// 見つけたインスタンスごとの結果 JSON（`explore` に操作の情報つき。`result_id` で次の `explore`・`explain`・`eval` に渡せる）。
    pub results: Vec<ResultObj>,
    pub errors: Vec<ToolError>,
}

// ---- explain ----

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct Focus {
    /// この状態の全関係を返す（時相の結果。構造だけの結果は 0）。
    pub state: Option<usize>,
    /// この atom（id か表示名。例 `Order$0`、`O0`）が出てくる関係を返す。
    pub atom: Option<String>,
    /// この性質（assert・invariant の名前、`init`、結果のコマンドの名前）の部分式ごとの値を返す。
    pub property: Option<String>,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct ExplainArgs {
    /// `check` が返した `result_id`。
    pub result_id: String,
    /// 何を調べるか。省くと、切り詰めずに（上限は大きめ）結果の中身を返す。
    pub focus: Option<Focus>,
    /// 結果の大きさの上限。
    pub limits: Option<LimitsArg>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ExplainOut {
    pub schema_version: String,
    pub ok: bool,
    pub result_id: String,
    pub status: Option<String>,
    /// `focus` がないときの、結果の中身（`result`）。`check` よりゆるい上限で切り詰める。
    pub detail: Option<FreeObj>,
    /// `focus.state` の状態。
    pub state: Option<FreeObj>,
    /// `focus.atom` の atom が出てくる関係。
    pub atom: Option<FreeObj>,
    /// `focus.property` の性質の、部分式ごとの値。
    pub property: Option<FreeObj>,
    pub truncated: bool,
    pub omitted: Omitted,
    pub errors: Vec<ToolError>,
}

// ---- eval ----

#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct EvalArgs {
    /// `check` が返した `result_id`。
    pub result_id: String,
    /// 評価する式。反例の証拠の名前（`s`, `d` など）、atom の表示名（`S0` など）、仕様の名前が使える。
    pub expr: String,
    /// 評価する状態（時相の結果。省くと 0）。
    pub state: Option<usize>,
    /// 値の組の数の上限。
    pub limits: Option<LimitsArg>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct EvalOut {
    pub schema_version: String,
    /// 式を評価できたか。構文・型の誤りは `diagnostics` に、使い方の誤りは `errors` に入る。
    pub ok: bool,
    pub result_id: String,
    pub expr: String,
    /// 評価した状態（構造だけの結果では `null`）。
    pub state: Option<usize>,
    /// `bool` / `int` / `set`。
    #[serde(rename = "type")]
    pub type_name: Option<String>,
    pub value: Option<QueryValueObj>,
    /// 1 行の表示（`true`、`3`、`{S0 -> R1}`）。
    pub display: Option<String>,
    pub diagnostics: Vec<DiagnosticObj>,
    pub errors: Vec<ToolError>,
}

// ---- test ----

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct TestSummary {
    pub pass: usize,
    pub fail: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct TestOut {
    pub schema_version: String,
    /// 仕様が読めてテストを実行できたか（不合格があっても `true`）。
    pub ok: bool,
    pub diagnostics: Vec<DiagnosticObj>,
    pub summary: Option<TestSummary>,
    pub tests: Vec<TestEntryObj>,
    /// `test suite for 述語` ごとのまとめ（`test suite` がなければ空。Round 19）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suites: Vec<SuiteObj>,
    /// `against` か `against_path` を渡したときだけ。参照の仕様に対するテストの比較
    /// （`uso800_core::against::AgainstReport`。docs/spec/counterexample-json.md の 15 章。Round 26）。
    /// このとき `tests` は空で、`summary` は仕様のテストそのものの合格・不合格の数。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<FreeObj>,
}

/// `test suite` 1 つ分のまとめ（`uso800_core::result::SuiteJson`）。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct SuiteObj {
    pub pred: String,
    pub pass: usize,
    pub fail: usize,
    pub skipped: usize,
    pub tests: Vec<String>,
}

// ---- diff_spec ----

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct DiffArgs {
    /// 変更前の仕様のテキスト。
    pub before: Option<String>,
    /// 変更後の仕様のテキスト。
    pub after: Option<String>,
    /// 変更前の仕様ファイルのパス（`before` の代わり）。
    pub before_path: Option<String>,
    /// 変更後の仕様ファイルのパス（`after` の代わり）。
    pub after_path: Option<String>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct DiffOut {
    pub schema_version: String,
    /// 2 つの仕様が読めて比べられたか。
    pub ok: bool,
    pub diagnostics: Vec<DiagnosticObj>,
    pub summary: Option<DiffSummary>,
    /// 追加・削除・変更された assert・invariant・init。
    pub items: Vec<DiffItem>,
}

// ---- req_check ----

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct ReqCheckArgs {
    /// 要件ファイル（`X.requirements.md`）のテキストそのもの。
    pub requirements: Option<String>,
    /// 要件ファイルのパス（`requirements` の代わり）。
    pub requirements_path: Option<String>,
    /// 突き合わせる仕様のテキスト。
    pub source: Option<String>,
    /// 突き合わせる仕様ファイル（.uso）のパス。`requirements_path` が `X.requirements.md` の形なら、省くと同じフォルダの `X.uso`。
    pub path: Option<String>,
}

/// 読み取った要件 1 つ（`uso800_core::requirements::Requirement`）。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ReqItemObj {
    pub id: String,
    pub text: String,
    /// `構造`・`操作`・`安全性`・`活性`・`仮定`。
    pub kind: String,
    pub spec: Vec<String>,
    pub examples: Vec<String>,
    pub observe: String,
    /// 要件の文が `[案]` で始まるか。
    pub draft: bool,
}

/// 要件の突き合わせで見つけた問題 1 件（E1001〜E1012）。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ReqIssueObj {
    pub code: String,
    /// `error`（E1001〜E1005）・`warning`（注意）・`info`（ヒント。E1012）。
    pub severity: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// 要件ファイルの行（1 から）。
    pub line: usize,
    pub message: String,
    pub message_en: String,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ReqCheckOut {
    pub schema_version: String,
    /// 仕様が読めて、対応のエラー（E1001〜E1005）がなければ `true`（注意だけでも `true`）。
    pub ok: bool,
    pub requirements: Vec<ReqItemObj>,
    pub issues: Vec<ReqIssueObj>,
    /// 仕様の構文・型の診断（と、入力の指定の誤り）。
    pub diagnostics: Vec<DiagnosticObj>,
}

// ---- trace_check ----

/// `trace_check` の入力の上限（巨大なログで止まらないように）。
pub const MAX_LOG_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct TraceCheckArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
    /// 実装のログ（JSON のオブジェクト: sigs・static・states・actions。docs/spec/conformance.md）。
    /// 一部の値だけを記録したログ（部分ログ）も渡せる。値に `null` を書くと「未知」（`var` のフィールド・`var sig` の所属・
    /// `static` のフィールド）、全状態で記録しないものは最上位の `"unobserved": ["name", …]` に書く。省略は「空」。
    pub log: Option<Value>,
    /// ログのファイル（.json）のパス（`log` の代わり）。
    pub log_path: Option<String>,
    /// ITF（Quint・Apalache のトレース。JSON のオブジェクト: vars・states・loop。docs/spec/conformance.md 12 章）。
    /// `log` の代わりに渡せる。`mbt::actionTaken`・`mbt::nondetPicks` があれば action と引数として使う。
    pub itf: Option<Value>,
    /// ITF のファイル（.itf.json）のパス（`itf` の代わり）。
    pub itf_path: Option<String>,
    /// ITF の変数・値を仕様に対応させる写像（JSON のオブジェクト: vars・ignore・atoms・sigs・bits・actions・args・missing）。
    /// 名前が同じ変数・フィールドは省ける。
    pub itf_map: Option<Value>,
    /// 写像のファイル（.json）のパス（`itf_map` の代わり）。
    pub itf_map_path: Option<String>,
    /// 並行・分散のログ（`nodes`。docs/spec/conformance.md 9 章）の出来事の数の上限（既定 100）。
    pub max_events: Option<usize>,
    /// 並行・分散のログで、並べ方の探索（前半の検査）の回数の上限（既定 20000。超えると `resource_limit`）。
    pub max_search: Option<usize>,
    /// 1 つの遷移で試す引数の組の数の上限（1〜4294967295。既定 1048576 = 2^20。CLI の `--max-assignments N`）。
    /// 超えると、総当たりの前に status `resource_limit`（診断 E0903）。`actions` に引数を全部書いた遷移は 1 組だけなので、関わらない。
    pub max_assignments: Option<usize>,
    /// 部分ログ（`null`・`unobserved`）の埋め方を、最大この個数まで列挙する（1〜100。CLI の `--next M`）。
    /// 省くと、埋め方を 1 つと `unique` だけ返す（これまでと同じ）。渡すと `result.result.partial.completions`
    /// （`found`・`exhausted`・`timed_out`・`list`）が付く。未知のないログ・並行のログ（`nodes`）では効かない。
    pub next: Option<usize>,
    /// SAT（未知を含むログの埋め方）の時間の上限（秒。正の数。小数も可）。省くと上限なし（既定）。
    /// 上限に達して決着がつかないと status は `timeout`（ずれなしとも、ずれありとも言えない。診断 E0902）。
    /// `next` で埋め方を探している途中なら、見つけた分を返し、`completions.timed_out: true`・`exhausted: false`。
    pub timeout_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct TraceCheckOut {
    pub schema_version: String,
    /// ログを検査できたか（ずれがあっても `true`）。仕様かログが読めないときは `false`。
    pub ok: bool,
    /// `conforms`・`diverges`・`invalid_log`・`unsupported`・`resource_limit`（未知を含むログが大きすぎる）・`timeout`（時間の上限。決着がついていない）・`internal_error`（仕様が読めないときは `null`）。
    pub status: Option<String>,
    pub result: Option<TraceCheckObj>,
    /// 仕様の構文・型の診断（エラーがあるときだけ。ログの診断は `result.diagnostics`）。
    pub diagnostics: Vec<DiagnosticObj>,
    pub errors: Vec<ToolError>,
}

// ---- testgen ----

/// `testgen` の入力の上限（重い生成を避ける）。
pub const MAX_GEN_COUNT: usize = 20;
pub const MAX_GEN_STEPS: usize = 30;
pub const MAX_GEN_SCOPE: usize = 6;

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct TestgenArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
    /// accept のケースの数の上限（既定 3、最大 20）。
    pub count: Option<usize>,
    /// トレースの長さ（状態の数。既定 4、最大 30）。
    pub steps: Option<usize>,
    /// 最上位の sig ごとの原子の数の上限（既定 2、最大 6）。
    pub scope: Option<usize>,
    /// 整数のビット幅。
    pub bits: Option<i64>,
    /// action ごとの reject（step）の数の上限（既定 2、最大 10）。
    pub rejects_per_action: Option<usize>,
    /// 出力の形: `json`（既定。ケースはログと同じ形）・`itf`（`result` のほかに、ケースごとの ITF を `itf` に足す）・
    /// `trace`（ケースが、`run` の結果の `trace` と同じ形のトレースを持つ。action のある仕様だけ。Round 33）。
    pub format: Option<String>,
    /// reject を、ガードの項のうちちょうど 1 つだけが偽のものだけにする（Round 33。既定は `false`）。
    pub single_term: Option<bool>,
    /// 生成全体の SAT の時間の上限（秒。正の数。小数も可）。省くと上限なし（既定）。
    /// 上限に達して 1 つもケースを出せないと status は `timeout`。accept を数え上げている途中なら、出せた分を返し、
    /// `bounds.timed_out: true`・`bounds.exhausted: false`（診断 E0902 の警告つき）。
    pub timeout_seconds: Option<f64>,
    /// accept のトレースがどれも必ず含む操作の名前（状態遷移の仕様だけ。Round 31）。結果に操作ごとの出現の数（`coverage`）が付く。
    pub cover: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct TestgenOut {
    pub schema_version: String,
    /// ケースを出せたか（スコープの中に accept がない `unsat` も `true`。仕様が読めない・未対応・上限は `false`）。
    pub ok: bool,
    pub status: Option<String>,
    /// ケースはログと同じ形で、切り詰めない（切るとログとして読めなくなるため。大きさは入力の上限で抑える）。
    pub result: Option<TestgenObj>,
    /// `format` が `itf` のとき: ケースごとの ITF（`{"id": ケースの id, "itf": ITF のトレース}`。`result.cases` と同じ順）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub itf: Option<Vec<Value>>,
    pub diagnostics: Vec<DiagnosticObj>,
    pub errors: Vec<ToolError>,
}

// ---- simulate・enabled_actions ----

pub const MAX_SIM_RUNS: usize = 200;
pub const MAX_SIM_STEPS: usize = 1000;
pub const MAX_SIM_SCOPE: usize = 6;

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct SimulateArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
    /// トレースの数（既定 20、最大 200）。
    pub runs: Option<usize>,
    /// 実行 1 本の操作の回数の上限（既定 30、最大 1000）。
    pub steps: Option<usize>,
    /// 乱数の種（既定 1）。同じ種・同じ指定なら同じ結果。
    pub seed: Option<u64>,
    /// 最上位の sig ごとの原子の数の上限（既定 3、最大 6）。
    pub scope: Option<usize>,
    /// 整数のビット幅。
    pub bits: Option<i64>,
    /// `claim`（既定。次の状態に invariant を課さず、破れたら反例）か `assume`（課す。破る操作は進めない）。
    pub invariants: Option<String>,
    /// 調べる assert の名前（省くと `always P` の形のものすべて）。
    pub asserts: Option<Vec<String>>,
    /// 観測の式（真偽値の式）。成り立つ状態に着いたトレースの数を数える。
    pub observe: Option<Vec<String>>,
    /// シミュレーション全体の SAT の時間の上限（秒。正の数。小数も可）。省くと上限なし（既定）。
    /// 上限に達すると status は `timeout`（決着がついていない。診断 E0902）。
    pub timeout_seconds: Option<f64>,
    /// トレースがどれも含みたい操作の名前（Round 31）。起こせるときは、まだ含んでいない指定の操作を先に選ぶ。
    pub cover: Option<Vec<String>>,
    /// 操作を選ぶ重み（操作の名前 → 0 以上の整数。既定は 1。0 はその操作を選ばない。Round 31）。
    pub weight: Option<std::collections::BTreeMap<String, usize>>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct SimulateOut {
    pub schema_version: String,
    /// シミュレーションできたか（反例があっても `true`）。
    pub ok: bool,
    pub status: Option<String>,
    pub result: Option<SimulateObj>,
    pub diagnostics: Vec<DiagnosticObj>,
    pub errors: Vec<ToolError>,
}

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct EnabledArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
    /// 実装のログ（trace_check と同じ形）。`log_path`・`command` のどれか 1 つ。
    pub log: Option<Value>,
    /// ログのファイル（.json）のパス。
    pub log_path: Option<String>,
    /// ログの状態の番号（既定 0）。
    pub step: Option<usize>,
    /// コマンド（名前か番号）を解いて、その反例・例の状態を使う。
    pub command: Option<String>,
    /// `command` のインスタンスの状態の番号（既定 0）。
    pub state: Option<usize>,
    /// `true` なら、本体まで満たす次の状態があるかも調べる（SAT。ログの原子のスコープで探す）。
    pub body: Option<bool>,
    /// SAT の時間の上限（秒。正の数。小数も可）。省くと上限なし（既定）。上限に達すると `ok: false` で、
    /// `errors` に `kind: "timeout"`（診断 E0902）が付く。
    pub timeout_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct EnabledOut {
    pub schema_version: String,
    pub ok: bool,
    /// 数えた状態の番号。
    pub state: Option<usize>,
    pub result: Option<EnabledObj>,
    pub diagnostics: Vec<DiagnosticObj>,
    pub errors: Vec<ToolError>,
}

// ---- lean_export ----

/// 返す Lean のテキストの文字数の既定の上限。
pub const LEAN_DEFAULT_CHARS: usize = 100_000;
/// 文字数の上限の最大（これより大きい指定は丸める）。
pub const LEAN_MAX_CHARS: usize = 2_000_000;

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct LeanExportArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
    /// Lean のモジュール名（`Examples.Perm` のように `.` で区切る）。省くと、`path` のファイル名から作る（`source` のときは `Spec`）。
    pub module: Option<String>,
    /// `true` なら、uso800 の事前検査（コマンドの実行）をせず、結果を書き出しに含めない（速い）。
    pub no_results: Option<bool>,
    /// 返す Lean のテキストの文字数の上限（既定 100000、最大 2000000）。超えたら先頭から残し、`truncated` が `true` になる。
    pub max_chars: Option<usize>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct LeanStats {
    /// `theorem`（`sorry` つきの文）の数。
    pub theorems: usize,
    /// 反例・例の `example`（Lean の `decide` で検算するもの）の数。
    pub examples: usize,
    /// 反例があるので定理にしなかった表明・テストの数。
    pub refuted: usize,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct LeanExportOut {
    pub schema_version: String,
    /// Lean のコードを書き出せたか。
    pub ok: bool,
    pub module: Option<String>,
    /// Lean のソース（`lean/` の Lake パッケージの中で `lake env lean` で検査する）。`max_chars` で切り詰めることがある。
    pub lean: Option<String>,
    /// 書き出した全体の文字数。
    pub total_chars: usize,
    pub truncated: bool,
    pub stats: Option<LeanStats>,
    /// 書き出せたときの警告（空振りの検査・書き出せなかった反例など）と、仕様の警告。
    pub warnings: Vec<DiagnosticObj>,
    /// 仕様の構文・型のエラー、または Lean にまだ書き出せない箇所（`E06xx`）。
    pub diagnostics: Vec<DiagnosticObj>,
    pub errors: Vec<ToolError>,
}

// ---- エンジン ----

/// サーバーの状態（保存した結果）と、ツールの実装。
pub struct Engine {
    store: Mutex<Store>,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

/// `inst` で名前をつけた原子（名前 → 原子の番号）。
type InstAtoms = Vec<(String, usize)>;

fn solve_with_outcome(
    spec: &Spec,
    model: &Model,
    idx: usize,
    vacuity: bool,
    overflow: bool,
) -> Option<(ResultJson, Outcome, InstAtoms)> {
    let t0 = Instant::now();
    let prepared = prepare_command(model, idx)?;
    let translate_ms = t0.elapsed().as_millis() as u64;
    let mut backend = BatSatBackend::new();
    let t1 = Instant::now();
    let outcome = prepared.solve(&mut backend);
    let solve_ms = t1.elapsed().as_millis() as u64;
    let src = SourceInfo {
        file: &spec.file_name,
        text: &spec.source,
    };
    let mut result = build_result_with(
        &prepared,
        &outcome,
        &src,
        backend.name(),
        Timing {
            translate_ms,
            solve_ms,
        },
        &spec.warnings,
    );
    if overflow {
        uso800_core::result::diagnose_check_overflow::<BatSatBackend>(
            model,
            idx,
            &mut result,
            &src,
        );
    }
    if vacuity {
        uso800_core::result::diagnose_check_vacuity::<BatSatBackend>(model, idx, &mut result, &src);
    }
    // `inst` で名前をつけた原子（`eval` の値の `inst_name` になる。Round 42）
    let inst_atoms = prepared
        .bounds()
        .and_then(|b| b.inst.as_ref())
        .map(|p| p.atoms.clone())
        .unwrap_or_default();
    Some((result, outcome, inst_atoms))
}

fn spec_error_out(ds: &[DiagnosticJson]) -> Vec<DiagnosticObj> {
    diag_objs(ds)
}

fn test_out_failed() -> TestOut {
    TestOut {
        schema_version: SCHEMA_VERSION.to_string(),
        ok: false,
        diagnostics: Vec::new(),
        summary: None,
        tests: Vec::new(),
        suites: Vec::new(),
        against: None,
    }
}

/// `test` の使い方の誤り（`E0002`）。
fn test_usage_error(ja: String, en: String) -> TestOut {
    TestOut {
        diagnostics: diag_objs(&[crate::spec::bad_input_diag(ja, en)]),
        ..test_out_failed()
    }
}

impl Engine {
    pub fn new() -> Engine {
        Engine {
            store: Mutex::new(Store::new(MAX_STORED)),
        }
    }

    /// 保存している結果の数。
    pub fn stored_count(&self) -> usize {
        self.store.lock().map_or(0, |s| s.len())
    }

    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list_commands(&self, a: &SourceArgs) -> ListCommandsOut {
        let file = if a.source.is_none() && a.path.is_none() {
            None
        } else {
            Some(match a.load() {
                Ok(spec) => FileInfo {
                    ok: true,
                    file: spec.file_name.clone(),
                    diagnostics: diag_objs(&spec.diagnostics_json()),
                    commands: list_commands(&spec.model),
                    tests: list_tests(&spec.model),
                },
                Err(ds) => FileInfo {
                    ok: false,
                    file: a.path.clone().unwrap_or_else(|| "<source>".to_string()),
                    diagnostics: spec_error_out(&ds),
                    commands: Vec::new(),
                    tests: Vec::new(),
                },
            })
        };
        ListCommandsOut {
            schema_version: SCHEMA_VERSION.to_string(),
            cheatsheet: CHEATSHEET.to_string(),
            file,
        }
    }

    pub fn parse(&self, a: &SourceArgs) -> ParseOut {
        match a.load() {
            Ok(spec) => ParseOut {
                schema_version: SCHEMA_VERSION.to_string(),
                ok: true,
                diagnostics: diag_objs(&spec.diagnostics_json()),
            },
            Err(ds) => ParseOut {
                schema_version: SCHEMA_VERSION.to_string(),
                ok: false,
                diagnostics: spec_error_out(&ds),
            },
        }
    }

    pub fn check(&self, a: &CheckArgs) -> CheckOut {
        let fail = |diagnostics: Vec<DiagnosticObj>, errors: Vec<ToolError>| CheckOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            results: Vec::new(),
            diagnostics,
            errors,
        };
        let timeout = match check_timeout(a.timeout_seconds) {
            Ok(t) => t,
            Err((ja, en)) => return fail(Vec::new(), vec![ToolError::new("usage", ja, en)]),
        };
        if let Some(n) = a.permute_labels
            && !(1..=1000).contains(&n)
        {
            return fail(
                Vec::new(),
                vec![ToolError::new(
                    "usage",
                    format!("permute_labels には 1〜1000 の整数が必要です（{n}）"),
                    format!("`permute_labels` must be an integer from 1 to 1000 (got {n})"),
                )],
            );
        }
        let inst_json = match (&a.inst_from, &a.inst_from_path) {
            (Some(_), Some(_)) => {
                return fail(
                    Vec::new(),
                    vec![ToolError::new(
                        "usage",
                        "inst_from と inst_from_path は、どちらか一方だけを渡してください",
                        "pass either `inst_from` or `inst_from_path`, not both",
                    )],
                );
            }
            (Some(v), None) => Some(v.to_string()),
            (None, Some(p)) => match uso800_core::source_file::read_source_file(p) {
                Ok(t) => Some(t),
                Err(e) => {
                    let why = match e {
                        uso800_core::source_file::SourceReadError::TooLarge => {
                            "大きすぎます".to_string()
                        }
                        uso800_core::source_file::SourceReadError::Io(e) => e.to_string(),
                    };
                    return fail(
                        Vec::new(),
                        vec![ToolError::new(
                            "usage",
                            format!("inst_from_path {p} を読めません: {why}"),
                            format!("cannot read inst_from_path {p}: {why}"),
                        )],
                    );
                }
            },
            (None, None) => None,
        };
        let spec =
            match load_spec_with_inst(a.source.as_deref(), a.path.as_deref(), inst_json.as_deref())
            {
                Ok(s) => Arc::new(s),
                Err(e) => return fail(spec_error_out(&e.diagnostics), Vec::new()),
            };
        let picked = match select_commands(&spec.model, a.command.as_ref()) {
            Ok(p) => p,
            Err(e) => {
                return fail(
                    Vec::new(),
                    vec![ToolError::new(
                        "usage",
                        e,
                        "unknown command (see `list_commands` for the available commands)",
                    )],
                );
            }
        };
        let mut model = spec.model.clone();
        // この呼び出しだけ、公平性の仮定を外す（`option fairness = off` と同じ。Round 45）
        if a.no_fairness == Some(true) {
            model.options.fairness = false;
        }
        if let Some(b) = &a.bounds {
            for &i in &picked {
                if let Err(e) = apply_bounds(&mut model, i, b) {
                    return fail(
                        Vec::new(),
                        vec![ToolError::new("usage", e, "invalid `bounds`")],
                    );
                }
            }
        }
        // `minimize`・`maximize`: コマンドごとに、目的を付けたモデルを作る（Round 26）
        let objective = match (&a.minimize, &a.maximize) {
            (Some(_), Some(_)) => {
                return fail(
                    Vec::new(),
                    vec![ToolError::new(
                        "usage",
                        "[E0369] minimize と maximize は一緒に使えません（項目は , でつなげます。例: \"minimize\": \"#Order, maximize #Item\"）",
                        "[E0369] `minimize` and `maximize` cannot be used together (join items with commas, e.g. \"#Order, maximize #Item\")",
                    )],
                );
            }
            (Some(t), None) => Some((t.as_str(), false)),
            (None, Some(t)) => Some((t.as_str(), true)),
            (None, None) => None,
        };
        let mut per_command: std::collections::HashMap<usize, Arc<Model>> =
            std::collections::HashMap::new();
        if let Some((text, maximize)) = objective {
            for &i in &picked {
                match uso800_core::run::minimize::override_objective(
                    &model,
                    &spec.parsed.file,
                    &spec.source,
                    i,
                    text,
                    maximize,
                ) {
                    Ok(mut m) => {
                        if let Some(b) = &a.bounds {
                            let _ = apply_bounds(&mut m, i, b);
                        }
                        per_command.insert(i, Arc::new(m));
                    }
                    // 付けられないコマンド（`deadlock` など）は、`command` を省いたときだけ、そのまま実行する
                    Err(ds) if a.command.is_none() && ds.iter().any(|d| d.code == "E0365") => {}
                    Err(ds) => return fail(spec_error_out(&ds), Vec::new()),
                }
            }
        }
        let model = Arc::new(model);
        let lim = Limits::resolve(Limits::CHECK, a.limits);
        let mut results = Vec::new();
        for i in picked {
            let model = per_command.get(&i).unwrap_or(&model).clone();
            // コマンドごとに新しい期限。MCP は解くスレッドが呼び出しごとに違うので、ここ（解く直前）で決める
            let limit = uso800_core::sat::set_time_limit(timeout);
            let Some((mut result, outcome, inst_atoms)) = solve_with_outcome(
                &spec,
                &model,
                i,
                !a.no_vacuity.unwrap_or(false),
                !a.no_overflow_check.unwrap_or(false),
            ) else {
                continue;
            };
            drop(limit);
            if a.loop_state == Some(true)
                && let Some(t) = result.result.as_mut().and_then(|b| b.trace.as_mut())
            {
                t.add_loop_state();
            }
            if let Some(n) = a.permute_labels {
                result.add_label_permutations(n);
            }
            let status = result.status.as_str().to_string();
            let Ok(full) = serde_json::to_value(&result) else {
                continue;
            };
            let mut shown = full.clone();
            let om = truncate_result(&mut shown, &lim);
            let id = self.store().fresh_id();
            if let Some(o) = shown.as_object_mut() {
                o.insert("result_id".into(), json!(id));
                o.insert("truncated".into(), json!(om.any()));
                o.insert(
                    "omitted".into(),
                    serde_json::to_value(om).unwrap_or(Value::Null),
                );
            }
            let solved = match outcome.kind {
                OutcomeKind::Sat(s) => Some(*s),
                _ => None,
            };
            self.store().insert(Stored {
                id,
                spec: spec.clone(),
                model: model.clone(),
                command: i,
                status,
                solved,
                inst_atoms,
                full,
            });
            results.push(ResultObj(shown));
        }
        CheckOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: true,
            results,
            diagnostics: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn find(&self, id: &str) -> Result<Arc<Stored>, ToolError> {
        self.store().get(id).ok_or_else(|| {
            ToolError::new(
                "not_found",
                format!(
                    "result_id「{id}」の結果がありません。サーバーを再起動したか、古い結果が消えた可能性があります（最大 {MAX_STORED} 件）。check をやり直してください"
                ),
                format!("no stored result `{id}` (the server keeps at most {MAX_STORED}); run `check` again"),
            )
        })
    }

    pub fn eval(&self, a: &EvalArgs) -> EvalOut {
        let out = |ok: bool,
                   q: Option<query::QueryOutput>,
                   diagnostics: Vec<DiagnosticObj>,
                   errors: Vec<ToolError>| EvalOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok,
            result_id: a.result_id.clone(),
            expr: q
                .as_ref()
                .map_or_else(|| a.expr.clone(), |q| q.expr.clone()),
            state: q.as_ref().and_then(|q| q.state),
            type_name: q.as_ref().map(|q| q.type_name.to_string()),
            display: q.as_ref().map(query::QueryOutput::display),
            value: q
                .as_ref()
                .and_then(|q| serde_json::to_value(&q.value).ok())
                .map(QueryValueObj),
            diagnostics,
            errors,
        };
        let st = match self.find(&a.result_id) {
            Ok(s) => s,
            Err(e) => return out(false, None, Vec::new(), vec![e]),
        };
        let Some(solved) = &st.solved else {
            return out(
                false,
                None,
                Vec::new(),
                vec![ToolError::new(
                    "no_solution",
                    format!(
                        "この結果（status: {}）には、式を評価できるインスタンス（反例・例）がありません{}",
                        st.status,
                        limit_reason(&st.full, false)
                    ),
                    format!(
                        "this result (status: {}) has no solution (counterexample or example) to evaluate on{}",
                        st.status,
                        limit_reason(&st.full, true)
                    ),
                )],
            );
        };
        let named = named_of(solved);
        let solution = solution_of(solved);
        let env = QueryEnv {
            file: &st.spec.parsed.file,
            source: &st.spec.source,
            model: &st.model,
            solution,
            named: &named,
            inst_atoms: &st.inst_atoms,
        };
        let lim = Limits::resolve(Limits::EXPLAIN, a.limits);
        match evaluate(&env, &a.expr, a.state, lim.tuples) {
            Ok(q) => out(true, Some(q), Vec::new(), Vec::new()),
            Err(QueryError::Spec(ds)) => out(false, None, diag_objs(&ds), Vec::new()),
            Err(QueryError::Usage { ja, en }) => out(
                false,
                None,
                Vec::new(),
                vec![ToolError::new("usage", ja, en)],
            ),
            Err(QueryError::Eval(s)) => out(
                false,
                None,
                Vec::new(),
                vec![ToolError::new("eval", s.clone(), s)],
            ),
        }
    }

    pub fn explore(&self, a: &ExploreArgs) -> ExploreOut {
        use uso800_core::result::ExploreJson;
        use uso800_core::run::explore::ExploreOp;
        let fail = |e: ToolError| ExploreOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            result_id: a.result_id.clone(),
            op: a.op.clone(),
            found: 0,
            exhausted: false,
            timed_out: false,
            diagnostics: Vec::new(),
            results: Vec::new(),
            errors: vec![e],
        };
        let timeout = match check_timeout(a.timeout_seconds) {
            Ok(t) => t,
            Err((ja, en)) => return fail(ToolError::new("usage", ja, en)),
        };
        let st = match self.find(&a.result_id) {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        let op = match (a.op.as_str(), a.k) {
            ("fork", Some(k)) => ExploreOp::Fork(k),
            ("fork", None) => {
                return fail(ToolError::new(
                    "usage",
                    "fork には k（状態の番号）が必要です",
                    "`fork` needs `k` (a state index)",
                ));
            }
            ("new_init", _) => ExploreOp::NewInit,
            ("new_config", _) => ExploreOp::NewConfig,
            ("new_trace", _) => ExploreOp::NewTrace,
            _ => {
                return fail(ToolError::new(
                    "usage",
                    "op は fork・new_init・new_config・new_trace のどれかです",
                    "`op` must be one of fork, new_init, new_config, new_trace",
                ));
            }
        };
        let Some(anchor) = &st.solved else {
            return fail(ToolError::new(
                "no_solution",
                format!(
                    "この結果（status: {}）には、元にできるインスタンス（反例・例）がありません",
                    st.status
                ),
                format!(
                    "this result (status: {}) has no solution to explore from",
                    st.status
                ),
            ));
        };
        let Some(prepared) = prepare_command(&st.model, st.command) else {
            return fail(ToolError::new(
                "not_found",
                "コマンドがありません",
                "no such command",
            ));
        };
        let count = a.count.unwrap_or(1).clamp(1, 1000);
        let mut outs: Vec<Outcome> = Vec::new();
        let t1 = Instant::now();
        // 探索全体で 1 つの期限（解く直前に決める。MCP は呼び出しごとに解くスレッドが違う）
        let limit = uso800_core::sat::set_time_limit(timeout);
        let exhausted = match prepared.explore::<BatSatBackend>(anchor, op, count, |o| outs.push(o))
        {
            Ok(x) => x,
            Err(e) => {
                return fail(ToolError::new(
                    "usage",
                    format!("[{}] {}", e.code, e.ja_mcp),
                    format!("[{}] {}", e.code, e.en_mcp),
                ));
            }
        };
        // 尽きずに止まったとき、時間切れによるものか（尽きたのではない）
        let timed_out = !exhausted && uso800_core::sat::time_limit_hit();
        let timeout_diag = timed_out
            .then(|| diag_objs(&[uso800_core::result::timeout_warning(&st.spec.file_name)]));
        drop(limit);
        let solve_ms = t1.elapsed().as_millis() as u64;
        let lim = Limits::resolve(Limits::CHECK, a.limits);
        let anchor_no = 1;
        let mut results = Vec::new();
        let mut found = 0;
        let total_sat = outs
            .iter()
            .filter(|o| matches!(o.kind, OutcomeKind::Sat(_)))
            .count();
        for o in &outs {
            if !matches!(o.kind, OutcomeKind::Sat(_)) {
                continue;
            }
            found += 1;
            let mut r = build_result_with(
                &prepared,
                o,
                &SourceInfo {
                    file: &st.spec.file_name,
                    text: &st.spec.source,
                },
                "batsat",
                Timing {
                    translate_ms: 0,
                    solve_ms,
                },
                &st.spec.warnings,
            );
            r.explore = Some(ExploreJson {
                op: op.name(),
                k: if let ExploreOp::Fork(k) = op {
                    Some(k)
                } else {
                    None
                },
                anchor: anchor_no,
                found,
                of_requested: count,
                exhausted: false,
                timed_out: timed_out && found == total_sat,
            });
            let status = r.status.as_str().to_string();
            let Ok(full) = serde_json::to_value(&r) else {
                continue;
            };
            let mut shown = full.clone();
            let om = truncate_result(&mut shown, &lim);
            let id = self.store().fresh_id();
            if let Some(obj) = shown.as_object_mut() {
                obj.insert("result_id".into(), json!(id));
                obj.insert("truncated".into(), json!(om.any()));
                obj.insert(
                    "omitted".into(),
                    serde_json::to_value(om).unwrap_or(Value::Null),
                );
                obj.insert("anchor_result_id".into(), json!(a.result_id));
            }
            let solved = match &o.kind {
                OutcomeKind::Sat(s) => Some((**s).clone()),
                _ => None,
            };
            self.store().insert(Stored {
                id,
                spec: st.spec.clone(),
                model: st.model.clone(),
                command: st.command,
                status,
                solved,
                inst_atoms: st.inst_atoms.clone(),
                full,
            });
            results.push(ResultObj(shown));
        }
        ExploreOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: true,
            result_id: a.result_id.clone(),
            op: a.op.clone(),
            found,
            exhausted,
            timed_out,
            diagnostics: timeout_diag.unwrap_or_default(),
            results,
            errors: Vec::new(),
        }
    }

    pub fn explain(&self, a: &ExplainArgs) -> ExplainOut {
        let mut out = ExplainOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            result_id: a.result_id.clone(),
            status: None,
            detail: None,
            state: None,
            atom: None,
            property: None,
            truncated: false,
            omitted: Omitted::default(),
            errors: Vec::new(),
        };
        let st = match self.find(&a.result_id) {
            Ok(s) => s,
            Err(e) => {
                out.errors.push(e);
                return out;
            }
        };
        out.status = Some(st.status.clone());
        let lim = Limits::resolve(Limits::EXPLAIN, a.limits);
        let focus = a.focus.clone().unwrap_or_default();
        let none = focus.state.is_none() && focus.atom.is_none() && focus.property.is_none();
        out.ok = true;
        if none {
            let mut full = st.full.clone();
            out.omitted = truncate_result(&mut full, &lim);
            out.truncated = out.omitted.any();
            let mut detail = serde_json::Map::new();
            for k in ["command", "status", "bounds", "result"] {
                if let Some(v) = full.get(k) {
                    detail.insert(k.to_string(), v.clone());
                }
            }
            out.detail = Some(FreeObj(Value::Object(detail)));
            return out;
        }
        let need_solution = focus.state.is_some() || focus.atom.is_some();
        if need_solution && st.solved.is_none() {
            out.ok = false;
            out.errors.push(ToolError::new(
                "no_solution",
                format!(
                    "この結果（status: {}）にはインスタンス（反例・例）がないので、状態や atom は調べられません",
                    st.status
                ),
                format!("this result (status: {}) has no solution", st.status),
            ));
            return out;
        }
        if let Some(solved) = &st.solved {
            let sol = solution_of(solved);
            let names = sol.names(&st.model);
            if let Some(t) = focus.state {
                if t >= sol.num_states() {
                    out.ok = false;
                    out.errors.push(ToolError::new(
                        "usage",
                        format!(
                            "state {t} はありません（0 から {} まで）",
                            sol.num_states() - 1
                        ),
                        format!("state {t} does not exist (0..={})", sol.num_states() - 1),
                    ));
                } else {
                    let mut rels = query::dump_state(&st.model, sol, t, None);
                    let mut om = Omitted::default();
                    for r in &mut rels {
                        if r.tuples.len() > lim.tuples {
                            om.tuples += r.tuples.len() - lim.tuples;
                            r.tuples.truncate(lim.tuples);
                        }
                    }
                    out.omitted.add(om);
                    out.state = Some(FreeObj(json!({
                        "i": t,
                        "action": state_action(&st.full, t),
                        "relations": rels,
                    })));
                }
            }
            if let Some(key) = &focus.atom {
                match query::find_atom(&names, key) {
                    None => {
                        out.ok = false;
                        let labels: Vec<String> =
                            names.values().map(|n| n.label.clone()).take(20).collect();
                        out.errors.push(ToolError::new(
                            "not_found",
                            format!(
                                "atom「{key}」はこのインスタンスにありません。id（Order$0）か表示名（O0）で指定してください。例: {}",
                                labels.join("、")
                            ),
                            format!("atom `{key}` is not in this solution (use an id like `Order$0` or a label like `O0`)"),
                        ));
                    }
                    Some(atom) => {
                        let n = &names[&atom];
                        let states: Vec<usize> = match focus.state {
                            Some(t) if t < sol.num_states() => vec![t],
                            Some(_) => Vec::new(),
                            None => (0..sol.num_states()).collect(),
                        };
                        let mut per_state = Vec::new();
                        let mut om = Omitted::default();
                        for (k, &t) in states.iter().enumerate() {
                            if k >= lim.states {
                                om.states += states.len() - k;
                                break;
                            }
                            let mut rels = query::dump_state(&st.model, sol, t, Some(atom));
                            for r in &mut rels {
                                if r.tuples.len() > lim.tuples {
                                    om.tuples += r.tuples.len() - lim.tuples;
                                    r.tuples.truncate(lim.tuples);
                                }
                            }
                            // 同じ内容が続く状態は、まとめて分かるように最初だけ返す
                            per_state.push(json!({ "state": t, "relations": rels }));
                        }
                        out.omitted.add(om);
                        out.atom = Some(FreeObj(json!({
                            "atom": { "id": n.id, "label": n.label },
                            "sig": n.sig,
                            "states": per_state,
                        })));
                    }
                }
            }
        }
        if let Some(p) = &focus.property {
            match property_dump(&st, p) {
                Ok(v) => out.property = Some(FreeObj(v)),
                Err(e) => {
                    out.ok = false;
                    out.errors.push(e);
                }
            }
        }
        out.truncated = out.omitted.any();
        out
    }

    pub fn test(&self, a: &TestArgs) -> TestOut {
        let timeout = match check_timeout(a.timeout_seconds) {
            Ok(t) => t,
            Err((ja, en)) => {
                return TestOut {
                    schema_version: SCHEMA_VERSION.to_string(),
                    ok: false,
                    diagnostics: diag_objs(&[crate::spec::bad_input_diag(ja, en)]),
                    summary: None,
                    tests: Vec::new(),
                    suites: Vec::new(),
                    against: None,
                };
            }
        };
        if a.against.is_some() || a.against_path.is_some() {
            return self.test_against(a, timeout);
        }
        if a.mutants.is_some() || a.seed.is_some() {
            return test_usage_error(
                "mutants と seed は against（か against_path）と一緒に使います".into(),
                "`mutants` and `seed` are used together with `against` (or `against_path`)".into(),
            );
        }
        let spec = match (SourceArgs {
            source: a.source.clone(),
            path: a.path.clone(),
        })
        .load()
        {
            Ok(s) => s,
            Err(ds) => {
                return TestOut {
                    schema_version: SCHEMA_VERSION.to_string(),
                    ok: false,
                    diagnostics: spec_error_out(&ds),
                    summary: None,
                    tests: Vec::new(),
                    suites: Vec::new(),
                    against: None,
                };
            }
        };
        let src = SourceInfo {
            file: &spec.file_name,
            text: &spec.source,
        };
        let limit = uso800_core::sat::set_time_limit(timeout);
        let entries = uso800_core::result::run_all_tests::<BatSatBackend>(&spec.model, &src);
        drop(limit);
        let mut sum = TestSummary {
            pass: 0,
            fail: 0,
            skipped: 0,
        };
        for e in &entries {
            match e.outcome {
                TestOutcome::Pass => sum.pass += 1,
                TestOutcome::Fail => sum.fail += 1,
                TestOutcome::Skipped => sum.skipped += 1,
            }
        }
        TestOut {
            against: None,
            schema_version: SCHEMA_VERSION.to_string(),
            ok: true,
            diagnostics: diag_objs(&spec.diagnostics_json()),
            summary: Some(sum),
            suites: uso800_core::result::summarize_suites(&entries)
                .into_iter()
                .map(|s| SuiteObj {
                    pred: s.pred,
                    pass: s.pass,
                    fail: s.fail,
                    skipped: s.skipped,
                    tests: s.tests,
                })
                .collect(),
            tests: entries
                .iter()
                .map(|e| TestEntryObj(serde_json::to_value(e).unwrap_or(Value::Null)))
                .collect(),
        }
    }

    /// 参照の仕様に対するテスト（`against`・`against_path`。Round 26）。
    fn test_against(&self, a: &TestArgs, timeout: Option<f64>) -> TestOut {
        use uso800_core::against::{MAX_MUTANTS, Options, SourceText, run_against};
        if a.against.is_some() && a.against_path.is_some() {
            return test_usage_error(
                "against と against_path は、どちらか一方だけを渡してください".into(),
                "pass either `against` or `against_path`, not both".into(),
            );
        }
        let mutants = a.mutants.unwrap_or(0);
        if a.mutants.is_some() && !(1..=MAX_MUTANTS).contains(&mutants) {
            return TestOut {
                diagnostics: diag_objs(&[crate::spec::code_diag(
                    uso800_syntax::codes::AGAINST_MUTANT_LIMIT,
                    format!("mutants には 1〜{MAX_MUTANTS} の整数が必要です（{mutants}）"),
                    format!("`mutants` must be an integer from 1 to {MAX_MUTANTS} (got {mutants})"),
                )]),
                ..test_out_failed()
            };
        }
        let (spec_name, spec_text) =
            match crate::spec::read_text(a.source.as_deref(), a.path.as_deref()) {
                Ok(x) => x,
                Err(e) => {
                    return TestOut {
                        diagnostics: spec_error_out(&e.diagnostics),
                        ..test_out_failed()
                    };
                }
            };
        let (ref_name, ref_text) =
            match crate::spec::read_text(a.against.as_deref(), a.against_path.as_deref()) {
                Ok(x) => x,
                Err(e) => {
                    return TestOut {
                        diagnostics: spec_error_out(&e.diagnostics),
                        ..test_out_failed()
                    };
                }
            };
        let limit = uso800_core::sat::set_time_limit(timeout);
        let report = run_against::<BatSatBackend>(
            SourceText {
                name: &spec_name,
                text: &spec_text,
            },
            SourceText {
                name: &ref_name,
                text: &ref_text,
            },
            &Options {
                mutants,
                seed: a.seed.unwrap_or(0),
            },
        );
        drop(limit);
        let s = &report.summary;
        TestOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: report.status == "ok",
            diagnostics: diag_objs(&report.diagnostics),
            summary: (report.status == "ok").then_some(TestSummary {
                pass: s.spec_pass,
                fail: s.spec_fail,
                skipped: s.spec_skipped,
            }),
            tests: Vec::new(),
            suites: Vec::new(),
            against: serde_json::to_value(&report).ok().map(FreeObj),
        }
    }

    pub fn trace_check(&self, a: &TraceCheckArgs) -> TraceCheckOut {
        let fail = |diagnostics: Vec<DiagnosticObj>, errors: Vec<ToolError>| TraceCheckOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            status: None,
            result: None,
            diagnostics,
            errors,
        };
        let src = SourceArgs {
            source: a.source.clone(),
            path: a.path.clone(),
        };
        let spec = match src.load() {
            Ok(s) => s,
            Err(ds) => return fail(spec_error_out(&ds), Vec::new()),
        };
        let info = SourceInfo {
            file: &spec.file_name,
            text: &spec.source,
        };
        let mut opts = MergeOptions::default();
        if let Some(n) = a.max_events {
            opts.max_events = n;
        }
        if let Some(n) = a.max_search {
            opts.max_search = n;
        }
        if let Some(n) = a.max_assignments {
            if !(1..=u32::MAX as usize).contains(&n) {
                return fail(
                    Vec::new(),
                    vec![ToolError::new(
                        "usage",
                        format!(
                            "max_assignments は 1〜{} の整数にしてください（{n}）",
                            u32::MAX
                        ),
                        format!(
                            "`max_assignments` must be an integer in 1..={} (got {n})",
                            u32::MAX
                        ),
                    )],
                );
            }
            opts.max_assignments = n;
        }
        if let Some(n) = a.next {
            if !(1..=MAX_TRACE_NEXT).contains(&n) {
                return fail(
                    Vec::new(),
                    vec![ToolError::new(
                        "usage",
                        format!("next は 1〜{MAX_TRACE_NEXT} の整数にしてください（{n}）"),
                        format!("`next` must be an integer in 1..={MAX_TRACE_NEXT} (got {n})"),
                    )],
                );
            }
            opts.completions = n;
        }
        let timeout = match check_timeout(a.timeout_seconds) {
            Ok(t) => t,
            Err((ja, en)) => return fail(Vec::new(), vec![ToolError::new("usage", ja, en)]),
        };
        // 解く直前に決める（MCP は呼び出しごとに解くスレッドが違う）。この関数の終わりまで有効
        let _limit = uso800_core::sat::set_time_limit(timeout);
        let n_given = [
            a.log.is_some(),
            a.log_path.is_some(),
            a.itf.is_some(),
            a.itf_path.is_some(),
        ]
        .iter()
        .filter(|b| **b)
        .count();
        if n_given != 1 {
            return fail(
                Vec::new(),
                vec![ToolError::new(
                    "usage",
                    "log（ログそのもの）・log_path・itf（ITF そのもの）・itf_path のうち、どれか 1 つだけを渡してください",
                    "pass exactly one of `log`, `log_path`, `itf`, `itf_path`",
                )],
            );
        }
        if a.itf.is_some() || a.itf_path.is_some() {
            return self.trace_check_itf(a, &spec, &info, &opts, &fail);
        }
        if a.itf_map.is_some() || a.itf_map_path.is_some() {
            return fail(
                Vec::new(),
                vec![ToolError::new(
                    "usage",
                    "itf_map・itf_map_path は itf・itf_path と一緒に使います",
                    "`itf_map` goes with `itf` or `itf_path`",
                )],
            );
        }
        let result = match (&a.log, &a.log_path) {
            (Some(_), Some(_)) | (None, None) => unreachable!(),
            (Some(v), None) => {
                check_log_merge(&spec.model, &info, &spec.warnings, "<log>", v, &opts)
            }
            (None, Some(p)) => match std::fs::read(p) {
                Ok(bytes) if bytes.len() > MAX_LOG_BYTES => {
                    return fail(
                        Vec::new(),
                        vec![ToolError::new(
                            "usage",
                            format!("ログ {p} が大きすぎます（上限 {MAX_LOG_BYTES} バイト）"),
                            format!("log {p} is too large (limit {MAX_LOG_BYTES} bytes)"),
                        )],
                    );
                }
                Ok(bytes) => check_log_text_merge(
                    &spec.model,
                    &info,
                    &spec.warnings,
                    p,
                    &String::from_utf8_lossy(&bytes),
                    &opts,
                ),
                Err(e) => {
                    return fail(
                        Vec::new(),
                        vec![ToolError::new(
                            "not_found",
                            format!("ログ {p} を読めません: {e}"),
                            format!("cannot read log {p}: {e}"),
                        )],
                    );
                }
            },
        };
        let status = result.status;
        TraceCheckOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: matches!(status, ConformStatus::Conforms | ConformStatus::Diverges),
            status: Some(status.as_str().to_string()),
            result: Some(TraceCheckObj(
                serde_json::to_value(&result).unwrap_or(Value::Null),
            )),
            diagnostics: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// `trace_check` の ITF 入力（`itf`・`itf_path`、写像 `itf_map`・`itf_map_path`）。
    fn trace_check_itf(
        &self,
        a: &TraceCheckArgs,
        spec: &crate::spec::Spec,
        info: &SourceInfo<'_>,
        opts: &MergeOptions,
        fail: &dyn Fn(Vec<DiagnosticObj>, Vec<ToolError>) -> TraceCheckOut,
    ) -> TraceCheckOut {
        let read = |p: &str, what: &str| -> Result<String, ToolError> {
            match std::fs::read(p) {
                Ok(b) if b.len() > MAX_LOG_BYTES => Err(ToolError::new(
                    "usage",
                    format!("{what} {p} が大きすぎます（上限 {MAX_LOG_BYTES} バイト）"),
                    format!("{what} {p} is too large (limit {MAX_LOG_BYTES} bytes)"),
                )),
                Ok(b) => Ok(String::from_utf8_lossy(&b).into_owned()),
                Err(e) => Err(ToolError::new(
                    "not_found",
                    format!("{what} {p} を読めません: {e}"),
                    format!("cannot read {what} {p}: {e}"),
                )),
            }
        };
        let (itf_file, itf_text) = match (&a.itf, &a.itf_path) {
            (Some(v), _) => ("<itf>".to_string(), v.to_string()),
            (None, Some(p)) => match read(p, "ITF") {
                Ok(t) => (p.clone(), t),
                Err(e) => return fail(Vec::new(), vec![e]),
            },
            _ => unreachable!(),
        };
        if a.itf_map.is_some() && a.itf_map_path.is_some() {
            return fail(
                Vec::new(),
                vec![ToolError::new(
                    "usage",
                    "itf_map か itf_map_path のどちらか一方を渡してください",
                    "pass either `itf_map` or `itf_map_path`",
                )],
            );
        }
        let map: Option<(String, String)> = match (&a.itf_map, &a.itf_map_path) {
            (Some(v), _) => Some(("<itf_map>".to_string(), v.to_string())),
            (None, Some(p)) => match read(p, "写像") {
                Ok(t) => Some((p.clone(), t)),
                Err(e) => return fail(Vec::new(), vec![e]),
            },
            _ => None,
        };
        let result = uso800_core::itf::check_itf_text::<BatSatBackend>(
            &spec.model,
            info,
            &spec.warnings,
            &itf_file,
            &itf_text,
            map.as_ref().map(|(f, t)| (f.as_str(), t.as_str())),
            opts,
        );
        let status = result.status;
        TraceCheckOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: matches!(status, ConformStatus::Conforms | ConformStatus::Diverges),
            status: Some(status.as_str().to_string()),
            result: Some(TraceCheckObj(
                serde_json::to_value(&result).unwrap_or(Value::Null),
            )),
            diagnostics: Vec::new(),
            errors: Vec::new(),
        }
    }

    pub fn testgen(&self, a: &TestgenArgs) -> TestgenOut {
        let fail = |diagnostics: Vec<DiagnosticObj>, errors: Vec<ToolError>| TestgenOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            status: None,
            result: None,
            itf: None,
            diagnostics,
            errors,
        };
        let src = SourceArgs {
            source: a.source.clone(),
            path: a.path.clone(),
        };
        let spec = match src.load() {
            Ok(s) => s,
            Err(ds) => return fail(spec_error_out(&ds), Vec::new()),
        };
        let timeout = match check_timeout(a.timeout_seconds) {
            Ok(t) => t,
            Err((ja, en)) => return fail(Vec::new(), vec![ToolError::new("usage", ja, en)]),
        };
        let d = GenOptions::default();
        let in_range = |name: &str, v: Option<usize>, min: usize, max: usize, dflt: usize| match v {
            None => Ok(dflt),
            Some(x) if (min..=max).contains(&x) => Ok(x),
            Some(x) => Err(ToolError::new(
                "usage",
                format!("{name} は {min}〜{max} の整数にしてください（{x}）"),
                format!("`{name}` must be an integer in {min}..={max} (got {x})"),
            )),
        };
        let opts = (|| -> Result<GenOptions, ToolError> {
            Ok(GenOptions {
                count: in_range("count", a.count, 1, MAX_GEN_COUNT, d.count)?,
                steps: in_range("steps", a.steps, 1, MAX_GEN_STEPS, d.steps)?,
                scope: in_range("scope", a.scope, 1, MAX_GEN_SCOPE, d.scope)?,
                bits: a.bits,
                rejects_per_action: in_range(
                    "rejects_per_action",
                    a.rejects_per_action,
                    0,
                    10,
                    d.rejects_per_action,
                )?,
                cover: a.cover.clone().unwrap_or_default(),
                single_term: a.single_term.unwrap_or(false),
                trace_form: a.format.as_deref() == Some("trace"),
            })
        })();
        let opts = match opts {
            Ok(o) => o,
            Err(e) => return fail(Vec::new(), vec![e]),
        };
        let info = SourceInfo {
            file: &spec.file_name,
            text: &spec.source,
        };
        let itf_format = match a.format.as_deref() {
            None | Some("json") | Some("trace") => false,
            Some("itf") => true,
            Some(o) => {
                return fail(
                    Vec::new(),
                    vec![ToolError::new(
                        "usage",
                        format!("format は json・itf・trace のどれかです（{o}）"),
                        format!("`format` must be `json`, `itf` or `trace` (got {o})"),
                    )],
                );
            }
        };
        let limit = uso800_core::sat::set_time_limit(timeout);
        let g = generate_json::<BatSatBackend>(&spec.model, &info, &spec.warnings, &opts);
        drop(limit);
        let itf = if itf_format {
            let mut v = Vec::new();
            for c in &g.cases {
                match uso800_core::itf::log_to_itf(&spec.model, &c.0) {
                    Ok(t) => v.push(serde_json::json!({ "id": c.0["id"], "itf": t })),
                    Err(es) => {
                        return fail(
                            Vec::new(),
                            es.iter()
                                .map(|e| ToolError::new("itf", e.ja.clone(), e.en.clone()))
                                .collect(),
                        );
                    }
                }
            }
            Some(v)
        } else {
            None
        };
        TestgenOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: matches!(g.status, "ok" | "unsat"),
            status: Some(g.status.to_string()),
            result: Some(TestgenObj(serde_json::to_value(&g).unwrap_or(Value::Null))),
            itf,
            diagnostics: Vec::new(),
            errors: Vec::new(),
        }
    }

    pub fn simulate(&self, a: &SimulateArgs) -> SimulateOut {
        use uso800_core::run::simulate::{
            SimInvariants, SimOptions, compile_observation, simulate_json,
        };
        let fail = |diagnostics: Vec<DiagnosticObj>, errors: Vec<ToolError>| SimulateOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            status: None,
            result: None,
            diagnostics,
            errors,
        };
        let src = SourceArgs {
            source: a.source.clone(),
            path: a.path.clone(),
        };
        let spec = match src.load() {
            Ok(s) => s,
            Err(ds) => return fail(spec_error_out(&ds), Vec::new()),
        };
        let timeout = match check_timeout(a.timeout_seconds) {
            Ok(t) => t,
            Err((ja, en)) => return fail(Vec::new(), vec![ToolError::new("usage", ja, en)]),
        };
        let d = SimOptions::default();
        let in_range = |name: &str, v: Option<usize>, max: usize, dflt: usize| match v {
            None => Ok(dflt),
            Some(x) if (1..=max).contains(&x) => Ok(x),
            Some(x) => Err(ToolError::new(
                "usage",
                format!("{name} は 1〜{max} の整数にしてください（{x}）"),
                format!("`{name}` must be an integer in 1..={max} (got {x})"),
            )),
        };
        let invariants = match a.invariants.as_deref() {
            None | Some("claim") => SimInvariants::Claim,
            Some("assume") => SimInvariants::Assume,
            Some(o) => {
                return fail(
                    Vec::new(),
                    vec![ToolError::new(
                        "usage",
                        format!("invariants は claim か assume です（{o}）"),
                        format!("`invariants` must be `claim` or `assume` (got {o})"),
                    )],
                );
            }
        };
        let nums = (|| -> Result<(usize, usize, usize), ToolError> {
            Ok((
                in_range("runs", a.runs, MAX_SIM_RUNS, d.runs)?,
                in_range("steps", a.steps, MAX_SIM_STEPS, d.steps)?,
                in_range("scope", a.scope, MAX_SIM_SCOPE, d.scope)?,
            ))
        })();
        let (runs, steps, scope) = match nums {
            Ok(n) => n,
            Err(e) => return fail(Vec::new(), vec![e]),
        };
        let mut observations = Vec::new();
        for e in a.observe.iter().flatten() {
            match compile_observation(&spec.parsed.file, &spec.source, e) {
                Ok(o) => observations.push(o),
                Err(ds) => {
                    return fail(
                        ds.iter().map(DiagnosticObj::from_diag).collect(),
                        vec![ToolError::new(
                            "usage",
                            format!("observe の式 `{e}` が読めません"),
                            format!("cannot read the observe expression `{e}`"),
                        )],
                    );
                }
            }
        }
        let opts = SimOptions {
            runs,
            steps,
            seed: a.seed.unwrap_or(d.seed),
            scope,
            bits: a.bits,
            invariants,
            asserts: a.asserts.clone().filter(|v| !v.is_empty()),
            observations,
            collect_cases: false,
            rejects_per_run: 0,
            cover: a.cover.clone().unwrap_or_default(),
            weights: a
                .weight
                .as_ref()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), *v)).collect())
                .unwrap_or_default(),
        };
        let info = SourceInfo {
            file: &spec.file_name,
            text: &spec.source,
        };
        let limit = uso800_core::sat::set_time_limit(timeout);
        let r = simulate_json::<BatSatBackend>(&spec.model, &info, &spec.warnings, &opts);
        drop(limit);
        SimulateOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: matches!(r.status, "violation" | "no_violation_found" | "unsat"),
            status: Some(r.status.to_string()),
            result: Some(SimulateObj(serde_json::to_value(&r).unwrap_or(Value::Null))),
            diagnostics: Vec::new(),
            errors: Vec::new(),
        }
    }

    pub fn enabled_actions(&self, a: &EnabledArgs) -> EnabledOut {
        use uso800_core::conformance::{Namer, resolve};
        use uso800_core::enabled::{EnabledOptions, enabled_report};
        use uso800_core::instance::Instance;
        let fail = |diagnostics: Vec<DiagnosticObj>, errors: Vec<ToolError>| EnabledOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            state: None,
            result: None,
            diagnostics,
            errors,
        };
        let usage = |ja: &str, en: &str| fail(Vec::new(), vec![ToolError::new("usage", ja, en)]);
        let timeout = match check_timeout(a.timeout_seconds) {
            Ok(t) => t,
            Err((ja, en)) => return usage(&ja, &en),
        };
        let src = SourceArgs {
            source: a.source.clone(),
            path: a.path.clone(),
        };
        let spec = match src.load() {
            Ok(s) => s,
            Err(ds) => return fail(spec_error_out(&ds), Vec::new()),
        };
        // 解く直前に決める（MCP は呼び出しごとに解くスレッドが違う）。この関数の終わりまで有効
        let _limit = uso800_core::sat::set_time_limit(timeout);
        if spec.model.actions.is_empty() {
            return usage(
                "この仕様には action がありません",
                "the spec has no actions",
            );
        }
        let given = [a.log.is_some(), a.log_path.is_some(), a.command.is_some()]
            .iter()
            .filter(|&&b| b)
            .count();
        if given != 1 {
            return usage(
                "log・log_path・command のどれか 1 つだけを渡してください",
                "pass exactly one of `log`, `log_path` and `command`",
            );
        }
        type Got = (Instance, Namer, Option<uso800_core::bounds::Bounds>, usize);
        let got: Got = if let Some(cmd) = &a.command {
            let idx = match cmd.parse::<usize>() {
                Ok(i) => i,
                Err(_) => {
                    let infos = list_commands(&spec.model);
                    let hits: Vec<usize> = (0..spec.model.commands.len())
                        .filter(|&i| {
                            infos
                                .get(i)
                                .is_some_and(|c| c.name.as_deref() == Some(cmd.as_str()))
                        })
                        .collect();
                    match hits[..] {
                        [i] => i,
                        _ => {
                            return usage(
                                "command は名前か番号で、1 つに決まるものを渡してください",
                                "`command` must name exactly one command (or be its index)",
                            );
                        }
                    }
                }
            };
            let Some(prepared) = prepare_command(&spec.model, idx) else {
                return usage("そのコマンドはありません", "no such command");
            };
            let mut backend = BatSatBackend::new();
            let outcome = prepared.solve(&mut backend);
            let bounds = prepared.bounds().cloned();
            if matches!(outcome.kind, OutcomeKind::Unknown) {
                return fail(Vec::new(), vec![timeout_tool_error()]);
            }
            let OutcomeKind::Sat(solved) = outcome.kind else {
                return fail(
                    Vec::new(),
                    vec![ToolError::new(
                        "no_solution",
                        "そのコマンドには反例・例がないので、状態を取れません",
                        "the command has no counterexample or example to take a state from",
                    )],
                );
            };
            let states: Vec<Instance> = match &solved.trace {
                Some(t) => t.states.clone(),
                None => vec![solved.instance.clone()],
            };
            let k = a.state.unwrap_or(0);
            if k >= states.len() {
                return usage(
                    &format!("state {k} はありません（0 から {} まで）", states.len() - 1),
                    &format!("state {k} does not exist (0..={})", states.len() - 1),
                );
            }
            let namer = Namer::for_states(&spec.model, &states);
            (states[k].clone(), namer, bounds, k)
        } else {
            let log: Value = match (&a.log, &a.log_path) {
                (Some(v), _) => v.clone(),
                (None, Some(p)) => match std::fs::read(p) {
                    Ok(bytes) if bytes.len() > MAX_LOG_BYTES => {
                        return usage("ログが大きすぎます", "the log is too large");
                    }
                    Ok(bytes) => match serde_json::from_slice(&bytes) {
                        Ok(v) => v,
                        Err(_) => {
                            return usage("ログが JSON ではありません", "the log is not JSON");
                        }
                    },
                    Err(e) => {
                        return fail(
                            Vec::new(),
                            vec![ToolError::new(
                                "not_found",
                                format!("ログ {p} を読めません: {e}"),
                                format!("cannot read log {p}: {e}"),
                            )],
                        );
                    }
                },
                _ => return usage("ログがありません", "no log"),
            };
            let r = match resolve(&spec.model, &log) {
                Ok(r) => r,
                Err(es) => {
                    return fail(
                        Vec::new(),
                        es.iter()
                            .map(|e| {
                                ToolError::new(
                                    "usage",
                                    format!("ログの誤り {} {}", e.path, e.ja),
                                    format!("log error {} {}", e.path, e.ja),
                                )
                            })
                            .collect(),
                    );
                }
            };
            let k = a.step.unwrap_or(0);
            if !r.unknown.is_empty() && k < r.states.len() {
                // 未知（null・unobserved）を含むログ: 未知の埋め方すべてについて調べる
                return match uso800_core::partial::enabled_partial::<BatSatBackend>(
                    &spec.model,
                    &r,
                    k,
                    5,
                ) {
                    Ok(p) => EnabledOut {
                        schema_version: SCHEMA_VERSION.to_string(),
                        ok: p.consistent,
                        state: Some(k),
                        result: Some(EnabledObj(serde_json::to_value(&p).unwrap_or(Value::Null))),
                        diagnostics: Vec::new(),
                        errors: Vec::new(),
                    },
                    Err(uso800_core::partial::PartialFailure::Timeout(_)) => {
                        fail(Vec::new(), vec![timeout_tool_error()])
                    }
                    Err(e) => {
                        let m = format!("{e:?}");
                        fail(Vec::new(), vec![ToolError::new("eval", m.clone(), m)])
                    }
                };
            }
            if k >= r.states.len() {
                return usage(
                    &format!(
                        "step {k} はありません（0 から {} まで）",
                        r.states.len() - 1
                    ),
                    &format!("step {k} does not exist (0..={})", r.states.len() - 1),
                );
            }
            (
                r.states[k].clone(),
                r.namer.clone(),
                Some(r.bounds.clone()),
                k,
            )
        };
        let (inst, namer, bounds, k) = got;
        let body = if a.body.unwrap_or(false) {
            bounds.as_ref().map(|b| (b, true))
        } else {
            None
        };
        match enabled_report::<BatSatBackend>(
            &spec.model,
            &inst,
            &namer,
            body,
            &EnabledOptions::default(),
        ) {
            Ok(r) => EnabledOut {
                schema_version: SCHEMA_VERSION.to_string(),
                ok: true,
                state: Some(k),
                result: Some(EnabledObj(serde_json::to_value(&r).unwrap_or(Value::Null))),
                diagnostics: Vec::new(),
                errors: Vec::new(),
            },
            Err(uso800_core::enabled::EnabledError::Timeout(_)) => {
                fail(Vec::new(), vec![timeout_tool_error()])
            }
            Err(e) => fail(
                Vec::new(),
                vec![ToolError::new("eval", e.to_string(), e.to_string())],
            ),
        }
    }

    pub fn lean_export(&self, a: &LeanExportArgs) -> LeanExportOut {
        let fail = |diagnostics: Vec<DiagnosticObj>, errors: Vec<ToolError>| LeanExportOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            module: None,
            lean: None,
            total_chars: 0,
            truncated: false,
            stats: None,
            warnings: Vec::new(),
            diagnostics,
            errors,
        };
        let src = SourceArgs {
            source: a.source.clone(),
            path: a.path.clone(),
        };
        let spec = match src.load() {
            Ok(s) => s,
            Err(ds) => return fail(spec_error_out(&ds), Vec::new()),
        };
        let module = match &a.module {
            Some(m) => m.clone(),
            None => match &a.path {
                Some(p) => uso800_lean::default_module_of(p),
                None => "Spec".to_string(),
            },
        };
        if !valid_lean_module(&module) {
            return fail(
                Vec::new(),
                vec![ToolError::new(
                    "usage",
                    format!(
                        "モジュール名「{module}」は Lean の名前として使えません（例: Examples.Perm）"
                    ),
                    format!(
                        "`module` \"{module}\" is not a valid Lean module name (e.g. Examples.Perm)"
                    ),
                )],
            );
        }
        let max_chars = a
            .max_chars
            .map_or(LEAN_DEFAULT_CHARS, |n| n.clamp(1, LEAN_MAX_CHARS));
        let opts = uso800_lean::Options {
            module: module.clone(),
            include_results: !a.no_results.unwrap_or(false),
        };
        let index = &spec.parsed.line_index;
        let mut warnings: Vec<DiagnosticJson> = spec.diagnostics_json();
        // `inst` つきのコマンド・テストは書き出さない（E0614）
        let (lean_model, inst_warnings) = uso800_core::inst::strip_for_export(&spec.model);
        warnings.extend(
            inst_warnings
                .iter()
                .map(|d| d.to_json(index, &spec.file_name)),
        );
        match uso800_lean::export(&lean_model, &spec.file_name, &spec.source, &opts) {
            Ok(exp) => {
                warnings.extend(
                    exp.warnings
                        .iter()
                        .map(|d| d.to_json(index, &spec.file_name)),
                );
                let total_chars = exp.text.chars().count();
                let truncated = total_chars > max_chars;
                let lean = if truncated {
                    exp.text.chars().take(max_chars).collect()
                } else {
                    exp.text
                };
                LeanExportOut {
                    schema_version: SCHEMA_VERSION.to_string(),
                    ok: true,
                    module: Some(module),
                    lean: Some(lean),
                    total_chars,
                    truncated,
                    stats: Some(LeanStats {
                        theorems: exp.stats.theorems,
                        examples: exp.stats.examples,
                        refuted: exp.stats.refuted,
                    }),
                    warnings: diag_objs(&warnings),
                    diagnostics: Vec::new(),
                    errors: Vec::new(),
                }
            }
            Err(ds) => {
                let ds: Vec<DiagnosticJson> = ds
                    .iter()
                    .map(|d| d.to_json(index, &spec.file_name))
                    .collect();
                let mut out = fail(diag_objs(&ds), Vec::new());
                out.module = Some(module);
                out.warnings = diag_objs(&warnings);
                out
            }
        }
    }

    pub fn req_check(&self, a: &ReqCheckArgs) -> ReqCheckOut {
        use uso800_core::requirements::{SpecIndex, check_requirements, sibling_spec_path};
        let out =
            |ok: bool, report: uso800_core::requirements::ReqReport, ds: Vec<DiagnosticJson>| {
                ReqCheckOut {
                    schema_version: SCHEMA_VERSION.to_string(),
                    ok,
                    requirements: report
                        .requirements
                        .into_iter()
                        .map(|r| ReqItemObj {
                            id: r.id,
                            text: r.text,
                            kind: r.kind,
                            spec: r.spec,
                            examples: r.examples,
                            observe: r.observe,
                            draft: r.draft,
                        })
                        .collect(),
                    issues: report
                        .issues
                        .into_iter()
                        .map(|i| ReqIssueObj {
                            code: i.code,
                            severity: i.severity,
                            id: i.id,
                            line: i.line,
                            message: i.message,
                            message_en: i.message_en,
                        })
                        .collect(),
                    diagnostics: diag_objs(&ds),
                }
            };
        let empty = uso800_core::requirements::ReqReport::default();
        let (_, req_text) = match crate::spec::read_text(
            a.requirements.as_deref(),
            a.requirements_path.as_deref(),
        ) {
            Ok(x) => x,
            Err(e) => {
                let ds = e
                    .diagnostics
                    .into_iter()
                    .map(|d| {
                        if d.code == crate::spec::E_BAD_INPUT {
                            crate::spec::bad_input_diag(
                                "requirements（要件ファイルのテキスト）か requirements_path（ファイルのパス）のどちらか一方だけが必要です".to_string(),
                                "pass exactly one of `requirements` (text) or `requirements_path` (file path)".to_string(),
                            )
                        } else {
                            d
                        }
                    })
                    .collect();
                return out(false, empty, ds);
            }
        };
        // 仕様: source か path。どちらもなければ、要件ファイルの隣の X.uso
        let derived = match (&a.source, &a.path, &a.requirements_path) {
            (None, None, Some(rp)) => sibling_spec_path(rp),
            _ => None,
        };
        if a.source.is_none() && a.path.is_none() && derived.is_none() {
            let d = crate::spec::bad_input_diag(
                "仕様（source か path）が必要です（requirements_path が X.requirements.md の形なら、同じフォルダの X.uso を使います）".to_string(),
                "a spec is required: pass `source` or `path` (with `requirements_path` named X.requirements.md, X.uso beside it is used)".to_string(),
            );
            return out(false, check_requirements(&req_text, None), vec![d]);
        }
        let spec = load_spec(
            a.source.as_deref(),
            derived.as_deref().or(a.path.as_deref()),
        );
        match spec {
            Ok(spec) => {
                let ix = SpecIndex::from_parsed(&spec.parsed);
                let report = check_requirements(&req_text, Some(&ix));
                let ok = !report.has_errors();
                out(ok, report, spec.diagnostics_json())
            }
            Err(e) => out(false, check_requirements(&req_text, None), e.diagnostics),
        }
    }

    pub fn diff_spec(&self, a: &DiffArgs) -> DiffOut {
        let before = SourceArgs {
            source: a.before.clone(),
            path: a.before_path.clone(),
        }
        .load();
        let after = SourceArgs {
            source: a.after.clone(),
            path: a.after_path.clone(),
        }
        .load();
        let (before, after) = match (before, after) {
            (Ok(b), Ok(a)) => (b, a),
            (b, a) => {
                let mut ds = Vec::new();
                if let Err(e) = b {
                    ds.extend(tag_diagnostics("before", &e));
                }
                if let Err(e) = a {
                    ds.extend(tag_diagnostics("after", &e));
                }
                return DiffOut {
                    schema_version: SCHEMA_VERSION.to_string(),
                    ok: false,
                    diagnostics: diag_objs(&ds),
                    summary: None,
                    items: Vec::new(),
                };
            }
        };
        let r = diff_specs(&before, &after);
        DiffOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: true,
            diagnostics: Vec::new(),
            summary: Some(r.summary),
            items: r.items,
        }
    }
}

/// Lean のモジュール名として使える形か（`Examples.Perm`）。
fn valid_lean_module(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|p| {
            !p.is_empty()
                && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !p.chars().next().is_some_and(|c| c.is_ascii_digit())
        })
}

// ---- インスタンスと名前 ----

fn solution_of(s: &uso800_core::run::Solved) -> Solution<'_> {
    match &s.trace {
        Some(t) => Solution::Trace(t),
        None => Solution::Instance(&s.instance),
    }
}

fn named_of(s: &uso800_core::run::Solved) -> Vec<Skolem> {
    s.params.iter().chain(&s.witness).cloned().collect()
}

/// 結果 JSON の `trace.states[t].action`（状態 0 や構造だけの結果では `null`）。
fn state_action(full: &Value, t: usize) -> Value {
    full.pointer(&format!("/result/trace/states/{t}/action"))
        .cloned()
        .unwrap_or(Value::Null)
}

// ---- 性質の部分式 ----

/// 反例の「焦点」の論理式: 証拠で束縛した外側の `all` を外し、`and` は破れている項に進む。
fn focus_expr<'a>(
    ev: &mut Evaluator<'_>,
    e: &'a TExpr,
    bound: &BTreeSet<uso800_core::model::VarId>,
) -> &'a TExpr {
    match &e.kind {
        TExprKind::Quant {
            quant: Quant::All,
            decls,
            body,
        } if decls
            .iter()
            .all(|d| d.vars.iter().all(|v| bound.contains(v))) =>
        {
            focus_expr(ev, body, bound)
        }
        TExprKind::And(xs) => {
            for x in xs {
                if let Ok(true) = ev.eval_neg_at(x, 0) {
                    return focus_expr(ev, x, bound);
                }
            }
            e
        }
        _ => e,
    }
}

/// 論理式の直接の部分論理式（これ以上分けられないときは自分自身）。
fn subformulas(e: &TExpr) -> Vec<&TExpr> {
    use TExprKind::*;
    let subs: Vec<&TExpr> = match &e.kind {
        Not(a) | Always(a) | Eventually(a) | After(a) | Prime(a) | Before(a) | Once(a)
        | Historically(a) => vec![a],
        And(xs) | Or(xs) => xs.iter().collect(),
        Implies(a, b)
        | Iff(a, b)
        | Until(a, b)
        | Releases(a, b)
        | Since(a, b)
        | Triggered(a, b) => vec![a, b],
        IfElse { cond, then, else_ } => vec![cond, then, else_],
        Let { body, .. } => vec![body],
        _ => Vec::new(),
    };
    let subs: Vec<&TExpr> = subs.into_iter().filter(|x| x.sort == Sort::Bool).collect();
    if subs.is_empty() { vec![e] } else { subs }
}

fn snippet(text: &str, span: uso800_syntax::Span) -> String {
    let s = text.get(span.start..span.end).unwrap_or("");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Walk<'a, 'e> {
    ev: &'a mut Evaluator<'e>,
    spec: &'a Spec,
    n_states: usize,
}

impl Walk<'_, '_> {
    fn values(&mut self, e: &TExpr) -> Option<Vec<bool>> {
        (0..self.n_states)
            .map(|t| self.ev.eval_bool_at(e, t).ok())
            .collect()
    }

    fn node(&mut self, e: &TExpr, depth: usize) -> Option<Value> {
        let values = self.values(e)?;
        let mut children = Vec::new();
        if depth < 2 {
            let subs = subformulas(e);
            if !(subs.len() == 1 && std::ptr::eq(subs[0], e)) {
                for s in subs.into_iter().take(8) {
                    if let Some(c) = self.node(s, depth + 1) {
                        children.push(c);
                    }
                }
            }
        }
        Some(json!({
            "expr": snippet(&self.spec.source, e.span),
            "span": SpanJson::new(&self.spec.parsed.line_index, &self.spec.file_name, e.span),
            "values_by_state": values,
            "subterms": children,
        }))
    }
}

fn command_goal(model: &Model, idx: usize) -> Option<&TExpr> {
    match &model.commands.get(idx)?.kind {
        CommandKind::Check(CheckTarget::Assert(a) | CheckTarget::Inductive(a)) => {
            Some(&model.assert(*a).body)
        }
        CommandKind::Check(CheckTarget::Block(e)) => Some(e),
        CommandKind::Check(CheckTarget::Deadlock) => None,
        CommandKind::Run { pred: Some(p), .. } => Some(&model.pred(*p).body),
        CommandKind::Run { body: Some(e), .. } => Some(e),
        CommandKind::Run { .. } => None,
    }
}

/// `focus.property` の中身。
fn property_dump(st: &Stored, name: &str) -> Result<Value, ToolError> {
    let model: &Model = &st.model;
    // 名前の候補（assert・invariant・init）
    let mut cands: Vec<(String, &'static str, &TExpr)> = Vec::new();
    for a in &model.asserts {
        cands.push((a.name.clone(), "assert", &a.body));
    }
    let (mut n_inv, mut n_init) = (0usize, 0usize);
    for f in &model.facts {
        match &f.kind {
            FactKind::Invariant(n) => {
                n_inv += 1;
                let key = n.clone().unwrap_or_else(|| format!("invariant#{n_inv}"));
                cands.push((key, "invariant", &f.body));
            }
            FactKind::Init => {
                n_init += 1;
                let key = if n_init == 1 {
                    "init".to_string()
                } else {
                    format!("init#{n_init}")
                };
                cands.push((key, "init", &f.body));
            }
        }
    }
    let cmd_name = crate::spec::command_name(model, st.command);
    let is_goal = cmd_name.as_deref() == Some(name) || name == "violation" || name == "goal";
    let goal = command_goal(model, st.command);
    let (kind, body, with_witness): (&str, &TExpr, bool) = if is_goal && goal.is_some() {
        ("command", goal.ok_or_else(unreachable_tool)?, true)
    } else if let Some((_, k, e)) = cands.iter().find(|(n, _, _)| n == name) {
        (k, e, false)
    } else {
        let names: Vec<String> = cmd_name
            .into_iter()
            .chain(cands.iter().map(|(n, _, _)| n.clone()))
            .collect();
        return Err(ToolError::new(
            "not_found",
            format!(
                "性質「{name}」はありません。指定できるのは: {}",
                names.join("、")
            ),
            format!("no property `{name}`"),
        ));
    };
    let (mut ev, n_states) = match &st.solved {
        Some(s) => match &s.trace {
            Some(t) => (Evaluator::for_trace(model, t), t.states.len()),
            None => (Evaluator::new(model, &s.instance), 1),
        },
        None => {
            return Err(ToolError::new(
                "no_solution",
                format!(
                    "この結果（status: {}）にはインスタンス（反例・例）がないので、性質の値は調べられません",
                    st.status
                ),
                format!("this result (status: {}) has no solution", st.status),
            ));
        }
    };
    let mut bound = BTreeSet::new();
    if with_witness && let Some(s) = &st.solved {
        for sk in s.params.iter().chain(&s.witness) {
            ev.bind(sk.var, sk.value.clone());
            bound.insert(sk.var);
        }
    }
    let f = if with_witness {
        focus_expr(&mut ev, body, &bound)
    } else {
        body
    };
    let mut w = Walk {
        ev: &mut ev,
        spec: &st.spec,
        n_states,
    };
    let tree = w.node(f, 0).ok_or_else(|| {
        ToolError::new(
            "eval",
            "この性質の値を評価器で求められませんでした",
            "the evaluator could not evaluate this property",
        )
    })?;
    let whole = snippet(&st.spec.source, body.span);
    Ok(json!({
        "name": name,
        "kind": kind,
        "whole": whole,
        "focus": tree,
    }))
}

fn unreachable_tool() -> ToolError {
    ToolError::new(
        "eval",
        "内部の状態が不正です",
        "inconsistent internal state",
    )
}

/// 結果 JSON の診断から、上限超過・時間切れの理由（`E0901`・`E0902`）を取り出す（なければ空）。
/// `eval` が「なぜインスタンスがないか」を黙らないために使う（Round 57）。
fn limit_reason(full: &Value, en: bool) -> String {
    let key = if en { "message_en" } else { "message" };
    let parts: Vec<String> = full
        .get("diagnostics")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|d| {
            matches!(
                d.get("code").and_then(Value::as_str),
                Some("E0901" | "E0902")
            )
        })
        .filter_map(|d| {
            let code = d.get("code")?.as_str()?;
            let m = d.get(key)?.as_str()?;
            Some(format!("[{code}] {m}"))
        })
        .collect();
    if parts.is_empty() {
        String::new()
    } else if en {
        format!(". Reason: {}", parts.join(" / "))
    } else {
        format!("。理由: {}", parts.join(" / "))
    }
}
