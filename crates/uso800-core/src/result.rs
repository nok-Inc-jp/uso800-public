//! 結果 JSON（docs/spec/counterexample-json.md）。CLI の表示・MCP の応答はすべてここから作る。
//!
//! 時間（`translate_ms`・`solve_ms`）は呼び出し側が測って渡す（core は `std::time` を使わない）。
//!
//! 暫定（[案]）:
//! - 時相のコマンドの結果には `result.trace`（状態の列、ラッソの戻り先 `loop_to`、各状態に至った操作）が付く。
//!   最初の状態だけ `relations`（全体）、2 つ目からは `changes`（差分）を持つ
//! - `status` に `unsupported`（まだ対応していない機能）と `internal_error`（自己検査の失敗）を足した
//! - 診断コード `E0390`（未対応）、`E0900`（内部エラー）、`E0901`（上限超過）、`E0902`（決着がつかない）

use std::collections::BTreeMap;

use serde::Serialize;
use serde::ser::SerializeMap;
use sha2::{Digest, Sha256};
use uso800_sat::SatBackend;
use uso800_syntax::diag::SpanJson;
use uso800_syntax::{Diagnostic, DiagnosticJson, LineIndex, Span, codes};

use crate::bounds;
use crate::eval::{Evaluator, RelVal};
use crate::instance::{AtomName, Instance, name_atoms};
use crate::model::*;
use crate::run::{Outcome, OutcomeKind, Prepared, Skolem, TaskKind};
use crate::trace::{Step, Trace};
use crate::translate::Group;

pub const SCHEMA_VERSION: &str = "0.1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Violation,
    Sat,
    Unsat,
    Deadlock,
    SyntaxError,
    TypeError,
    Timeout,
    ResourceLimit,
    Unsupported,
    InternalError,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Violation => "violation",
            Status::Sat => "sat",
            Status::Unsat => "unsat",
            Status::Deadlock => "deadlock",
            Status::SyntaxError => "syntax_error",
            Status::TypeError => "type_error",
            Status::Timeout => "timeout",
            Status::ResourceLimit => "resource_limit",
            Status::Unsupported => "unsupported",
            Status::InternalError => "internal_error",
        }
    }
}

/// 順序を保つ文字列キーの辞書（JSON のオブジェクトとして出す）。
#[derive(Clone, Debug, PartialEq)]
pub struct OrderedMap<T>(pub Vec<(String, T)>);

impl<T: Serialize> Serialize for OrderedMap<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ToolJson {
    pub name: &'static str,
    pub version: &'static str,
    pub solver: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SourceJson {
    pub file: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CommandJson {
    /// `test expect` のテストは `null`。
    pub index: Option<usize>,
    pub kind: &'static str,
    pub name: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BoundsJson {
    pub scopes: OrderedMap<usize>,
    pub exact: Vec<String>,
    /// 静的な仕様では `null`。
    pub steps: Option<i64>,
    pub bits: i64,
    /// 列（`seq`）の長さの上限（`N seq`。列を使う仕様だけ。Round 16）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<usize>,
    /// 有界検査では常に `false`（無界の検査でも、原子のスコープが有限なので `false`）。
    pub complete: bool,
    /// トレースの長さに上限を置かない検査（`unbounded steps`。Round 17）なら `true`（このとき `steps` は `null`）。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub steps_unbounded: bool,
    /// 仮定した公平性（`fair action`。Round 17）。このコマンドが公平なトレースだけを調べたときだけ出す
    /// （`check` なら反例のトレースが、`run` なら例のトレースが、これらの公平性を満たす）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fairness: Vec<FairnessJson>,
    /// 使った部分インスタンス（`inst`。Round 26）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inst: Option<InstJson>,
}

/// 結果の `bounds.inst`（Round 26）。コマンドのスコープに付けた部分インスタンスの内容。
#[derive(Clone, Debug, Serialize)]
pub struct InstJson {
    pub name: String,
    /// 名前をつけた原子（`` `o1 `` の `o1`。解の `atoms[].inst_name` と対応する）。
    pub atoms: Vec<String>,
    /// 境界を書いた sig・フィールドの名前（宣言順）。
    pub sigs: Vec<String>,
    pub fields: Vec<String>,
    /// 存在しえない原子（上界を書いた sig の外にある原子）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ghosts: Vec<String>,
    /// `--inst-from` の JSON の原子の数に合わせて、スコープを広げた sig（もとの数と広げた数。Round 35）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub widened: Vec<WidenedJson>,
}

/// 結果の `bounds.inst.widened` の 1 件（Round 35）。
#[derive(Clone, Debug, Serialize)]
pub struct WidenedJson {
    pub sig: String,
    pub from: i64,
    pub to: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FairnessJson {
    /// 操作の名前。
    pub action: String,
    /// `weak`（`fair`）か `strong`（`strong fair`）。
    pub kind: &'static str,
    /// `argument`（引数の組ごと）か `action`（操作全体。`fair any`・引数なし）。
    pub per: &'static str,
}

/// このコマンドで仮定した公平性（なければ空）。
fn fairness_json(p: &Prepared<'_>) -> Vec<FairnessJson> {
    if !p.fairness_assumed() {
        return Vec::new();
    }
    p.model()
        .actions
        .iter()
        .filter_map(|a| {
            a.fair.map(|f| FairnessJson {
                action: a.name.clone(),
                kind: if f.strong { "strong" } else { "weak" },
                per: if f.any || a.params.is_empty() {
                    "action"
                } else {
                    "argument"
                },
            })
        })
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct AtomJson {
    pub id: String,
    pub sig: String,
    pub label: String,
    #[serde(rename = "enum", skip_serializing_if = "Option::is_none")]
    pub is_enum: Option<bool>,
    /// この原子が入っている部分集合 sig（`sig B in A`）の名前（Round 16。時間で変わらない sig だけ。なければ省く）。
    #[serde(rename = "in", skip_serializing_if = "Vec::is_empty")]
    pub in_sigs: Vec<String>,
    /// `inst` で名前をつけた原子なら、その名前（Round 26）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inst_name: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RelationJson {
    pub name: String,
    pub owner: String,
    pub arity: usize,
    /// 列（`f: seq T`）のフィールドか（Round 16）。タプルは（持ち主, 添字, 要素）。表示は `[a, b, c]` にする。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub seq: bool,
    pub tuples: Vec<Vec<String>>,
}

/// 列（`seq`）のフィールドのタプル（持ち主, 添字, 要素）を、持ち主ごとの要素の並びにする（添字の小さい順）。
/// 持ち主は、最初に現れた順。添字は整数の原子の id（`Int$0`・`Int$1` …）の値を数として読む。
pub fn seq_rows(tuples: &[Vec<String>]) -> Vec<(String, Vec<String>)> {
    let mut rows: Vec<(String, Vec<(i64, String)>)> = Vec::new();
    for t in tuples {
        let [owner, idx, elem] = &t[..] else { continue };
        let k = idx
            .rsplit('$')
            .next()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        match rows.iter_mut().find(|(o, _)| o == owner) {
            Some((_, v)) => v.push((k, elem.clone())),
            None => rows.push((owner.clone(), vec![(k, elem.clone())])),
        }
    }
    rows.into_iter()
        .map(|(o, mut v)| {
            v.sort_by_key(|(k, _)| *k);
            (o, v.into_iter().map(|(_, e)| e).collect())
        })
        .collect()
}

/// 1 項は atom の id の配列、2 項以上はタプルの配列。
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ValueJson {
    Atoms(Vec<String>),
    Tuples(Vec<Vec<String>>),
}

#[derive(Clone, Debug, Serialize)]
pub struct SkolemJson {
    pub name: String,
    pub from: String,
    pub value: ValueJson,
}

#[derive(Clone, Debug, Serialize)]
pub struct InstanceJson {
    pub atoms: Vec<AtomJson>,
    pub relations: Vec<RelationJson>,
    pub skolems: Vec<SkolemJson>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SubtermJson {
    pub expr: String,
    pub span: SpanJson,
    pub values_by_state: Vec<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ViolationJson {
    pub property: String,
    pub span: Option<SpanJson>,
    pub witness: OrderedMap<ValueJson>,
    pub subterms: Vec<SubtermJson>,
    pub hint: String,
}

/// unsat core の要素 1 つ（制約のまとまり）。
#[derive(Clone, Debug, Serialize)]
pub struct CoreItemJson {
    /// `invariant NoRoleCycle`、`1番目の invariant`、`sig Staff`、`field Role.parent`、`assert Foo` など。
    pub decl: String,
    /// `invariant` / `init` / `transition` / `sig` / `field` / `goal`。
    pub kind: &'static str,
    pub span: Option<SpanJson>,
}

/// 矛盾の原因（`ok`・`unsat` の結果に付く）。
#[derive(Clone, Debug, Serialize)]
pub struct CoreJson {
    /// どの最小の矛盾にも必ず入る制約。
    pub must: Vec<CoreItemJson>,
    /// 見つけた 1 つの最小の矛盾に入っているが、`must` ではない制約。
    pub may: Vec<CoreItemJson>,
    /// 削除による最小化をしたか。
    pub minimal: bool,
}

/// `--next N` で複数の解を出すとき、何番目の解か。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SolutionJson {
    /// 1 から数えた番号。
    pub index: usize,
    /// 求めた解の数（`--next N` の N）。
    pub of_requested: usize,
    /// これ以上解がないと確かめられたか（最後の解にだけ `true` がありうる）。
    pub exhausted: bool,
    /// 時間の上限（`--timeout`）で、次の解を探している途中で止まったか（最後の解にだけ `true` がありうる。Round 25）。
    /// このとき `exhausted` は `false` で、「これ以上ない」とは確かめられていない。結果の `diagnostics` に警告 `E0902` も付く。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ResultBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<InstanceJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace: Option<TraceJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub violation: Option<ViolationJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub core: Option<CoreJson>,
    /// `check inductive` の結果だけ。[案]（Round 12）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inductive: Option<InductiveJson>,
    /// 無界の検査（`unbounded steps`）の結果だけ。[案]（Round 17）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unbounded: Option<UnboundedJson>,
}

/// 無界の検査（k-帰納法）の結果の付録。
#[derive(Clone, Debug, Serialize)]
pub struct UnboundedJson {
    /// 手法。安全性は `k-induction`、活性は `recurrence-diameter`（Round 20）。
    pub method: &'static str,
    /// `holds`（どんな長さのトレースでも成り立つ。原子のスコープの中で）・`violated`（反例あり）・
    /// `undecided`（`max_k` まで決着せず）。
    pub verdict: &'static str,
    /// `holds`: 決着した k（base が長さ k まで、step が長さ k+1 の単純な道）。`violated`: 反例のトレースの状態の数。
    /// `undecided` では `null`。
    pub k: Option<usize>,
    /// k を増やした上限。
    pub max_k: usize,
    /// 前提（構造・`invariant`・`init`）だけで矛盾していて、`holds` が空振り（初期状態がない）のとき `true`。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub vacuous: bool,
    /// k-liveness（`method` が `"k-liveness"`）で `holds` に決着したときだけ。どの上限で示せたか（Round 25）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub k_liveness: Option<KLivenessJson>,
    /// `--liveness k-liveness` を頼んだ検査なら `true`（`method` は実際に決着をつけた方式）。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub requested_k_liveness: bool,
}

/// k-liveness が「成り立つ」を示した数字。
#[derive(Clone, Debug, Serialize)]
pub struct KLivenessJson {
    /// 輪（公平性の証拠が 1 周）の回数の上限 `K`。反例の条件が続く間に輪が `K + 1` 回起きる実行がない。
    pub rounds: usize,
    /// 帰納法の深さ（`step` は状態 `depth + 1` 個の単純な道）。
    pub depth: usize,
    /// 強い公平性の推測の組み合わせの数（組み合わせごとに別々に示した。強い公平性がなければ 1）。
    pub guesses: usize,
}

/// `check inductive` の結果の付録。
#[derive(Clone, Debug, Serialize)]
pub struct InductiveJson {
    /// CTI が見つかった段階（`base` か `step`）。範囲内で帰納的なら `null`。
    pub phase: Option<&'static str>,
    /// 調べた段階。`base` で CTI が見つかったときは `step` を調べていない。
    pub checked: Vec<&'static str>,
}

/// トレースの「変わらない部分」。
#[derive(Clone, Debug, Serialize)]
pub struct StaticJson {
    /// トレースのどこかの状態に現れる原子すべて。
    pub atoms: Vec<AtomJson>,
    /// `var` でないフィールド。
    pub relations: Vec<RelationJson>,
}

/// 状態に至った操作。`stutter` は `args` を持たない。
#[derive(Clone, Debug, Serialize)]
pub struct ActionJson {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<OrderedMap<ValueJson>>,
}

/// 1 つの関係の、前の状態からの差分。
#[derive(Clone, Debug, Serialize)]
pub struct ChangeJson {
    pub relation: String,
    pub owner: String,
    pub removed: Vec<Vec<String>>,
    pub added: Vec<Vec<String>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StateJson {
    pub i: usize,
    /// この状態に至ったステップの操作。状態 0 は `null`。
    pub action: Option<ActionJson>,
    /// 状態 0 だけ。`var` の関係と、`var sig` の所属（sig 名の 1 項の関係）の全体。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relations: Option<Vec<RelationJson>>,
    /// 状態 1 以降。前の状態との差分（変わらなければ空）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<ChangeJson>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TraceJson {
    #[serde(rename = "static")]
    pub static_part: StaticJson,
    /// 最後の状態の次にどの状態へ戻るか。`check deadlock` の有限の道は `null`。
    pub loop_to: Option<usize>,
    pub states: Vec<StateJson>,
    /// 最後の状態から `loop_to` へ戻る遷移の操作（行き止まりの道にはない）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_action: Option<ActionJson>,
    /// `--loop-state` のときだけ。戻り先へ戻る最後の遷移のあとの状態（`i` は `states` の数。`action` は `loop_action`、
    /// `changes` は最後の状態からの差分。中身は `states[loop_to]` と同じ。再生の道具が、最後の遷移を 1 つの状態として扱えるように出す。Round 31）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_state: Option<StateJson>,
    /// `run` の例の量化子の値・`run pred` の引数。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skolems: Vec<SkolemJson>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StatsJson {
    pub vars: usize,
    pub clauses: usize,
    pub translate_ms: u64,
    pub solve_ms: u64,
    pub symmetry_breaking: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ResultJson {
    pub schema_version: &'static str,
    pub tool: ToolJson,
    pub source: SourceJson,
    pub command: CommandJson,
    pub status: Status,
    /// `--next N` で複数の解を出すときだけ。何番目の解か。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solution: Option<SolutionJson>,
    pub bounds: BoundsJson,
    pub diagnostics: Vec<DiagnosticJson>,
    pub result: Option<ResultBody>,
    pub stats: StatsJson,
    /// `--certify` のときだけ。「反例なし」「例なし」（UNSAT）の証明書の結果。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate: Option<CertificateJson>,
    /// 探索の操作（`--fork`・`--new`）で出した解のときだけ（Round 19）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explore: Option<ExploreJson>,
    /// `minimize`・`maximize`（最小の反例・例）で解を探したときだけ（Round 26）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimized: Option<MinimizedJson>,
    /// `check refinement` の責務 1 つの結果のときだけ（設計の詳細化。Round 29）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refinement: Option<RefinementJson>,
    /// `--unbounded` を頼んだが、そのコマンドには使えず、有界の検査で調べたときだけ（Round 31）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unbounded_fallback: Option<UnboundedFallbackJson>,
    /// `--permute-labels N` のときだけ。見つけたインスタンスの原子の名前（`label`）を、同じ sig の中で並べ替えた版（Round 35）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub label_permutations: Vec<LabelPermutationJson>,
    /// 「反例なし」の `check` の前提（`P implies Q` の `P`）を調べた結果。前提が一度も成り立たない（`vacuous: true`）か、
    /// 調べられなかった（`checked: false`）ときだけ付く（Round 31）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vacuity: Option<VacuityJson>,
    /// `--violators` を頼んだ、反例のある `check` のときだけ。表明を破る原子の件数と一覧（Round 112）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub violators: Option<crate::violators::ViolatorsJson>,
}

/// 表明の前提が成り立つかの調べもの（`E0353`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VacuityJson {
    /// 調べられたか。`false` なら `reason` に飛ばした理由がある。
    pub checked: bool,
    /// 前提が一度も成り立たない（`check` は何も調べていない）。`checked: false` のときは `false`。
    pub vacuous: bool,
    /// 前提 `P` のソースの文字列。
    pub antecedent: String,
    pub reason: String,
    pub reason_en: String,
    /// 前提が成り立つのは、これらの sig が空のときだけ（`E0354`。Round 33）。空なら出さない。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only_when_empty: Vec<String>,
}

/// `--unbounded` を頼んだのに、有界の検査になったこと（Round 31）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UnboundedFallbackJson {
    /// いつも `true`（頼んだ印）。
    pub requested: bool,
    /// 無界にできなかった理由（日本語）。
    pub reasons: Vec<String>,
    /// 同じ理由（英語）。
    pub reasons_en: Vec<String>,
}

/// 設計の詳細化（`check refinement`）の責務 1 つ。反例のときは、破れた遷移と、写した抽象の状態を持つ（Round 29）。
#[derive(Clone, Debug, Serialize)]
pub struct RefinementJson {
    /// `INIT`・`GRD`・`SIM`・`INV`・`EN`。
    pub obligation: &'static str,
    /// `GRD`・`SIM` の、具象の操作の名前。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concrete_action: Option<String>,
    /// `GRD`・`SIM` の、対応する抽象の操作の名前（別名つき。`A/pay`）。スタッターのときはない。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abstract_action: Option<String>,
    /// 具象の操作が `stutters`（抽象の何も変えない遷移）か。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stutter: bool,
    /// `INV` の、抽象の不変条件の呼び名（名前・`#番号`・`Order.status` のような写像の値の型と多重度）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abstract_invariant: Option<String>,
    /// 反例のとき、責務が破れた状態の番号（`GRD`・`SIM` は、その状態から次の状態への遷移）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_state: Option<usize>,
    /// 反例のとき、その遷移の操作の引数（操作の遷移のときだけ）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<OrderedMap<ValueJson>>,
    /// 反例のとき、`at_state` の具象の状態を写した抽象の状態（`var` フィールドごと）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abstract_before: Option<Vec<RelationJson>>,
    /// `GRD`・`SIM` の反例のとき、次の状態を写した抽象の状態。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abstract_after: Option<Vec<RelationJson>>,
}

/// 目的の 1 項目（`minimize atoms`・`maximize #Order`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ObjectiveJson {
    /// `minimize` か `maximize`。
    pub goal: &'static str,
    /// 元の書き方（`atoms`・`#Order`）。
    pub term: String,
}

/// 最小の反例・例の結果（[counterexample-json.md](../../docs/spec/counterexample-json.md)。Round 26）。
/// 最小・最大は、いつも `bounds` の範囲の中での最小・最大。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MinimizedJson {
    /// 目的（書いた順。先の項目ほど優先する）。
    pub objective: Vec<ObjectiveJson>,
    /// この解の目的の値（`objective` と同じ順。評価器で数え直した値）。未定義なら空。
    pub value: Vec<i64>,
    /// 最適と確かめられたか（「これより良い解はない」を、SAT ソルバーの充足不能で確かめたときだけ `true`）。
    pub proven: bool,
    /// ソルバーを呼んだ回数。
    pub iterations: usize,
    /// 時間の上限（`--timeout`）で、最適の確認が途中で止まったか。このとき `proven` は `false`（解は有効）。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
    /// 最小・最大の意味する範囲。常に `bounds`（スコープの中）。
    pub within: &'static str,
    pub message: String,
    pub message_en: String,
}

fn minimized_json(m: &crate::run::minimize::MinimizedInfo) -> MinimizedJson {
    let objective = m
        .terms
        .iter()
        .map(|t| ObjectiveJson {
            goal: if t.maximize { "maximize" } else { "minimize" },
            term: t.text.clone(),
        })
        .collect();
    let (message, message_en) = if m.value.is_empty() && !m.timed_out {
        (
            "目的の値が定まらないため、最小化していません（調べたスコープの中の、最初に見つけたインスタンスです）".to_string(),
            "the objective is undefined, so nothing was minimized (this is the first solution found within the bounds)".to_string(),
        )
    } else if m.proven {
        (
            "調べたスコープ（bounds）の中で最適です（スコープの外にはもっと良いインスタンスがあるかもしれません）"
                .to_string(),
            "optimal within the bounds searched (a better solution may exist outside the bounds)"
                .to_string(),
        )
    } else {
        (
            "最適とは確かめられていません（これまでに見つけた最良のインスタンスです。スコープの中にも、もっと良いインスタンスがあるかもしれません）".to_string(),
            "optimality is not established (this is the best solution found so far; a better one may exist even within the bounds)".to_string(),
        )
    };
    MinimizedJson {
        objective,
        value: m.value.clone(),
        proven: m.proven,
        iterations: m.iterations,
        timed_out: m.timed_out,
        within: "bounds",
        message,
        message_en,
    }
}

/// 探索の操作の情報（[explore.md](../../docs/spec/explore.md)）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ExploreJson {
    /// `fork`・`new_init`・`new_config`・`new_trace`。
    pub op: &'static str,
    /// `fork` の K。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub k: Option<usize>,
    /// 何番目の解からの探索か（1 から。`--next` の並びの番号）。
    pub anchor: usize,
    /// この探索で見つけた解の数（これまで。この結果を含む）。0 なら、別の解はなかった。
    pub found: usize,
    /// 上限（`--next M` の M）。
    pub of_requested: usize,
    /// これ以上ないと確かめられたか。
    pub exhausted: bool,
    /// 時間の上限（`--timeout`）で探索が途中で止まったか（`true` のときだけ付く。Round 25）。`exhausted` は `false`。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
}

/// 証明書の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CertStatus {
    /// すべての CNF の充足不能を、Lean の検査器が確かめた。
    Checked,
    /// 検査器が拒否した、またはソルバーが証明を出せなかった。
    Failed,
    /// 証明書を作らなかった（理由は `reason`）。
    Skipped,
}

/// 検査した CNF 1 つ分。1 つのコマンドの UNSAT が複数の求解でできているとき（帰納性・行き止まり）は複数になる。
#[derive(Clone, Debug, Serialize)]
pub struct CertCheckJson {
    pub status: CertStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// 検査した DIMACS の sha256（`--certify-dir` に残したファイルと突き合わせられる）。
    pub cnf_sha256: String,
    pub variables: usize,
    pub clauses: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lrat_steps: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lrat_bytes: Option<u64>,
    /// ソルバーが証明を出すのにかかった時間（ミリ秒）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prove_ms: Option<u64>,
    /// Lean の検査器が確かめるのにかかった時間（ミリ秒。プロセスの起動と DIMACS・LRAT の読み込みを含む）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cnf_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lrat_file: Option<String>,
    /// 変換の検算（回路から CNF を作り直して、節の集まりが一致するか）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<TranslationJson>,
    /// カーネルだけで確かめた検査（`--certify=kernel`）の詳細。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kernel: Option<KernelJson>,
}

/// 変換の検算 1 つ分（`lean/certcheck` の `uso800-cnf-check`）。
#[derive(Clone, Debug, Serialize)]
pub struct TranslationJson {
    /// `checked`: 一致した。`failed`: 一致しなかった。`skipped`: 検算できなかった。
    pub status: CertStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Lean が回路から作り直した節の数（一致したとき、CNF の節の数と同じ）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_clauses: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_ms: Option<u64>,
    /// `--certify-dir` のときだけ。回路の書き出しのファイル。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub circuit_file: Option<String>,
}

/// カーネルだけで確かめた検査の詳細。
#[derive(Clone, Debug, Serialize)]
pub struct KernelJson {
    /// 定理が依存した公理（`#print axioms` の出力）。`Lean.ofReduceBool` は入らない。
    pub axioms: Vec<String>,
    /// 検査にかかった時間（ミリ秒。Lean の起動・Lean の項の読み込み・カーネルの評価を含む）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_ms: Option<u64>,
    /// `--certify-dir` のときだけ。検査した Lean のファイル。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lean_file: Option<String>,
}

/// 何を確かめて、何を信じているか。
#[derive(Clone, Debug, Serialize)]
pub struct TrustJson {
    /// 確かめたこと。
    pub verified: String,
    /// 確かめていないこと（信じているもの）。
    pub assumed: Vec<String>,
}

/// 「反例なし」の証明書。確かめたのは「この CNF が充足不能」まで。仕様から CNF への変換は確かめていない。
#[derive(Clone, Debug, Serialize)]
pub struct CertificateJson {
    pub status: CertStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub format: &'static str,
    /// 検査の方式。`native`（Lean のコンパイラで動かす検査器）か `kernel`（Lean のカーネルだけで確かめる）。
    pub mode: &'static str,
    /// 証明を出したソルバー（結果の `tool.solver` と違ってよい）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solver: Option<String>,
    /// 証明を確かめた検査器。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checker: Option<String>,
    pub checks: Vec<CertCheckJson>,
    pub trust: TrustJson,
}

/// 元のソース。
#[derive(Clone, Copy, Debug)]
pub struct SourceInfo<'a> {
    pub file: &'a str,
    pub text: &'a str,
}

/// 呼び出し側が測った時間。
#[derive(Clone, Copy, Debug, Default)]
pub struct Timing {
    pub translate_ms: u64,
    pub solve_ms: u64,
}

pub(crate) fn sha256_hex(text: &str) -> String {
    let d = Sha256::digest(text.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// 原子 `a` が `inst` で名前をつけた原子なら、その名前。
fn inst_name_of(p: &Prepared<'_>, a: usize) -> Option<String> {
    p.bounds()?.inst.as_ref()?.name_of(a).map(str::to_string)
}

fn inst_json(p: &Prepared<'_>, b: Option<&bounds::Bounds>) -> Option<InstJson> {
    let plan = b?.inst.as_ref()?;
    let m = p.model();
    Some(InstJson {
        name: plan.name.clone(),
        atoms: plan.atoms.iter().map(|(n, _)| n.clone()).collect(),
        sigs: plan
            .sigs_bounded
            .iter()
            .map(|&s| m.sig(s).name.clone())
            .collect(),
        fields: plan
            .fields_bounded
            .iter()
            .map(|&f| m.field(f).name.clone())
            .collect(),
        ghosts: plan.ghosts.clone(),
        widened: plan
            .widened
            .iter()
            .map(|(sig, from, to)| WidenedJson {
                sig: sig.clone(),
                from: *from,
                to: *to,
            })
            .collect(),
    })
}

fn bounds_json(p: &Prepared<'_>) -> BoundsJson {
    let resolved;
    let b = match p.bounds() {
        Some(b) => Some(b),
        None => {
            resolved = bounds::resolve(p.model(), &p.meta.scope).ok();
            resolved.as_ref()
        }
    };
    let (scopes, exact) = match b {
        Some(b) => (
            b.shown.iter().map(|s| (s.name.clone(), s.count)).collect(),
            b.shown
                .iter()
                .filter(|s| s.exact)
                .map(|s| s.name.clone())
                .collect(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    BoundsJson {
        scopes: OrderedMap(scopes),
        exact,
        steps: p.steps().map(|s| s as i64),
        bits: p.meta.scope.bits.unwrap_or(4),
        seq: p
            .model()
            .fields
            .iter()
            .any(|f| f.seq)
            .then(|| b.map_or(0, |b| b.seq)),
        complete: false,
        steps_unbounded: p.unbounded_max_k().is_some(),
        fairness: fairness_json(p),
        inst: inst_json(p, b),
    }
}

/// 結果のステータス。`None` は求解の結果から決められないとき。
pub fn status_of(kind: TaskKind, o: &OutcomeKind) -> Status {
    let theorem_like = matches!(kind, TaskKind::Check | TaskKind::Test(Expectation::Theorem));
    match o {
        OutcomeKind::Sat(_) => {
            if theorem_like {
                Status::Violation
            } else {
                Status::Sat
            }
        }
        OutcomeKind::Unsat => {
            if theorem_like {
                Status::Ok
            } else {
                Status::Unsat
            }
        }
        OutcomeKind::Unknown => Status::Timeout,
        OutcomeKind::Unsupported(_) => Status::Unsupported,
        OutcomeKind::ResourceLimit(_) => Status::ResourceLimit,
        OutcomeKind::Internal(_) => Status::InternalError,
    }
}

/// コマンドの情報も使ったステータス（`check deadlock` の SAT は `deadlock`、UNSAT は `ok`）。
pub fn status_of_meta(meta: &crate::run::Meta, o: &OutcomeKind) -> Status {
    if meta.deadlock {
        match o {
            OutcomeKind::Sat(_) => return Status::Deadlock,
            OutcomeKind::Unsat => return Status::Ok,
            _ => {}
        }
    }
    // `check inductive`: CTI は `violation`、範囲内で帰納的なら `ok`（`status_of` と同じ）
    status_of(meta.kind, o)
}

/// `test expect` の合否。決められないときは `None`。
pub fn test_passes(expect: Expectation, o: &OutcomeKind) -> Option<bool> {
    match (expect, o) {
        (Expectation::Sat, OutcomeKind::Sat(_)) => Some(true),
        (Expectation::Sat, OutcomeKind::Unsat) => Some(false),
        (Expectation::Unsat, OutcomeKind::Unsat) => Some(true),
        (Expectation::Unsat, OutcomeKind::Sat(_)) => Some(false),
        (Expectation::Theorem, OutcomeKind::Unsat) => Some(true),
        (Expectation::Theorem, OutcomeKind::Sat(_)) => Some(false),
        _ => None,
    }
}

fn value_json(v: &RelVal, ids: &dyn Fn(usize) -> String) -> ValueJson {
    if v.arity == 1 {
        ValueJson::Atoms(v.tuples.iter().map(|t| ids(t[0])).collect())
    } else {
        ValueJson::Tuples(
            v.tuples
                .iter()
                .map(|t| t.iter().map(|&a| ids(a)).collect())
                .collect(),
        )
    }
}

fn from_label(p: &Prepared<'_>) -> String {
    match (p.meta.kind, &p.meta.name) {
        (TaskKind::Check, Some(n)) => format!("assert {n}"),
        (TaskKind::Check, None) => "check".to_string(),
        (TaskKind::Run, Some(n)) => format!("run {n}"),
        (TaskKind::Run, None) => "run".to_string(),
        (TaskKind::Test(_), Some(n)) => format!("test {n}"),
        (TaskKind::Test(_), None) => "test".to_string(),
        (TaskKind::Example, Some(n)) => format!("example {n}"),
        (TaskKind::Example, None) => "example".to_string(),
    }
}

/// 性質の表示名。
pub fn property_label(meta: &crate::run::Meta) -> String {
    match &meta.name {
        Some(n) => n.clone(),
        None => "check ブロック".to_string(),
    }
}

/// 解のフィールドと、引数・証拠の値に出てくる原子。
fn used_atoms<'a>(
    insts: impl Iterator<Item = &'a Instance>,
    skolems: impl Iterator<Item = &'a Skolem>,
) -> std::collections::BTreeSet<usize> {
    let mut used = std::collections::BTreeSet::new();
    for inst in insts {
        for set in &inst.fields {
            for t in set {
                used.extend(t.iter().copied());
            }
        }
    }
    for s in skolems {
        for t in &s.value.tuples {
            used.extend(t.iter().copied());
        }
    }
    used
}

fn instance_json(
    p: &Prepared<'_>,
    inst: &Instance,
    params: &[Skolem],
    witness: &[Skolem],
) -> InstanceJson {
    let m = p.model();
    let names = name_atoms(m, inst);
    let id_of = |a: usize| {
        names
            .get(&a)
            .map_or_else(|| format!("#{a}"), |n| n.id.clone())
    };
    // 整数の原子は、関係や値に出てくるものだけを載せる
    let used = used_atoms(std::iter::once(inst), params.iter().chain(witness));
    let mut atoms: Vec<(&crate::instance::AtomName, usize)> = names
        .iter()
        .filter(|(a, n)| !n.is_value() || used.contains(a))
        .map(|(a, n)| (n, *a))
        .collect();
    atoms.sort_by_key(|(n, _)| n.order);
    let atoms = atoms
        .into_iter()
        .map(|(n, a)| AtomJson {
            id: n.id.clone(),
            sig: n.sig.clone(),
            label: n.label.clone(),
            is_enum: n.is_enum.then_some(true),
            in_sigs: subset_sigs_of(m, inst, a),
            inst_name: inst_name_of(p, a),
        })
        .collect();
    let relations = m
        .fields
        .iter()
        .enumerate()
        .map(|(i, fd)| RelationJson {
            name: fd.name.clone(),
            owner: m.sig(fd.owner).name.clone(),
            arity: fd.arity,
            seq: fd.seq,
            tuples: inst.fields[i]
                .iter()
                .map(|t| t.iter().map(|&a| id_of(a)).collect())
                .collect(),
        })
        .collect();
    let from = from_label(p);
    let skolems = params
        .iter()
        .chain(witness)
        .map(|s| SkolemJson {
            name: s.name.clone(),
            from: from.clone(),
            value: value_json(&s.value, &id_of),
        })
        .collect();
    InstanceJson {
        atoms,
        relations,
        skolems,
    }
}

fn violation_json(
    p: &Prepared<'_>,
    inst: &Instance,
    witness: &[Skolem],
    index: &LineIndex,
    src: &SourceInfo<'_>,
) -> ViolationJson {
    let m = p.model();
    let names = name_atoms(m, inst);
    let id_of = |a: usize| {
        names
            .get(&a)
            .map_or_else(|| format!("#{a}"), |n| n.id.clone())
    };
    let property = property_label(&p.meta);
    let wmap: Vec<(String, ValueJson)> = witness
        .iter()
        .map(|s| (s.name.clone(), value_json(&s.value, &id_of)))
        .collect();
    let hint = if witness.is_empty() {
        format!("{property} が成り立たないインスタンスが見つかりました")
    } else {
        let parts: Vec<String> = witness
            .iter()
            .map(|s| {
                let vals: Vec<String> = s
                    .value
                    .tuples
                    .iter()
                    .map(|t| t.iter().map(|&a| id_of(a)).collect::<Vec<_>>().join("->"))
                    .collect();
                format!("{} = {}", s.name, vals.join(" + "))
            })
            .collect();
        format!("{} のとき {property} が成り立ちません", parts.join("、"))
    };
    ViolationJson {
        property,
        span: p
            .meta
            .property_span
            .map(|sp| SpanJson::new(index, src.file, sp)),
        witness: OrderedMap(wmap),
        subterms: static_subterms(p, inst, witness, index, src),
        hint,
    }
}

/// 静的な反例の `subterms` の深さと件数の上限。
const STATIC_SUBTERM_DEPTH: usize = 3;
const STATIC_SUBTERM_MAX: usize = 30;

/// 静的な反例で、偽になった性質の部分式ごとの真偽（`values_by_state` は 1 要素）。
fn static_subterms(
    p: &Prepared<'_>,
    inst: &Instance,
    witness: &[Skolem],
    index: &LineIndex,
    src: &SourceInfo<'_>,
) -> Vec<SubtermJson> {
    let Some(body) = p.goal_expr() else {
        return Vec::new();
    };
    let m = p.model();
    let mut ev = Evaluator::new(m, inst).with_deadline();
    let mut bound = std::collections::BTreeSet::new();
    for s in witness {
        ev.bind(s.var, s.value.clone());
        bound.insert(s.var);
    }
    let f = strip_bound_all(body, &bound);
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    static_walk(
        &mut ev,
        f,
        STATIC_SUBTERM_DEPTH,
        &mut out,
        &mut seen,
        index,
        src,
    );
    if out.is_empty() {
        push_static(&mut ev, f, &mut out, &mut seen, index, src);
    }
    ev.note_if_timed_out();
    out
}

/// 証拠で束縛した外側の `all` を外す。
fn strip_bound_all<'a>(e: &'a TExpr, bound: &std::collections::BTreeSet<VarId>) -> &'a TExpr {
    match &e.kind {
        TExprKind::Quant {
            quant: Quant::All,
            decls,
            body,
        } if decls
            .iter()
            .all(|d| d.vars.iter().all(|v| bound.contains(v))) =>
        {
            strip_bound_all(body, bound)
        }
        _ => e,
    }
}

fn push_static(
    ev: &mut Evaluator<'_>,
    e: &TExpr,
    out: &mut Vec<SubtermJson>,
    seen: &mut std::collections::HashSet<(usize, usize)>,
    index: &LineIndex,
    src: &SourceInfo<'_>,
) -> Option<bool> {
    let v = ev.eval_bool(e).ok()?;
    if out.len() < STATIC_SUBTERM_MAX && seen.insert((e.span.start, e.span.end)) {
        out.push(SubtermJson {
            expr: snippet(src.text, e.span),
            span: SpanJson::new(index, src.file, e.span),
            values_by_state: vec![v],
        });
    }
    Some(v)
}

/// 連言・含意・`not`・`or`・`iff` の直接の項を出し、偽の項はさらに `depth` 段まで掘る。
fn static_walk(
    ev: &mut Evaluator<'_>,
    e: &TExpr,
    depth: usize,
    out: &mut Vec<SubtermJson>,
    seen: &mut std::collections::HashSet<(usize, usize)>,
    index: &LineIndex,
    src: &SourceInfo<'_>,
) {
    use TExprKind::*;
    if depth == 0 {
        return;
    }
    let subs: Vec<&TExpr> = match &e.kind {
        Not(a) => vec![a],
        And(xs) | Or(xs) => xs.iter().collect(),
        Implies(a, b) | Iff(a, b) => vec![a, b],
        _ => return,
    };
    for x in subs.into_iter().filter(|x| x.sort == Sort::Bool) {
        let Some(v) = push_static(ev, x, out, seen, index, src) else {
            continue;
        };
        // 偽の項だけを掘る（偽になった理由を探すのが目的）
        if !v && matches!(x.kind, And(_) | Or(_) | Implies(..) | Iff(..) | Not(_)) {
            static_walk(ev, x, depth - 1, out, seen, index, src);
        }
    }
}

// ---- トレース ----

/// 時間で変わる sig（`var` か、`var` な sig の子孫）。
fn varying_sigs(m: &Model) -> Vec<bool> {
    (0..m.sigs.len())
        .map(|i| crate::translate::sig_is_varying(m, SigId(i as u32)))
        .collect()
}

/// どこかの状態に現れる原子・タプルをまとめた解（原子の名前を状態によらず安定させるため）。
fn union_instance(trace: &Trace) -> Instance {
    let mut u = trace.states[0].clone();
    for st in &trace.states[1..] {
        for (s, row) in st.sig_members.iter().enumerate() {
            for (a, &b) in row.iter().enumerate() {
                if b {
                    u.sig_members[s][a] = true;
                }
            }
        }
        for (f, set) in st.fields.iter().enumerate() {
            u.fields[f].extend(set.iter().cloned());
        }
    }
    u
}

fn tuples_json(
    set: impl Iterator<Item = Vec<usize>>,
    id_of: &dyn Fn(usize) -> String,
) -> Vec<Vec<String>> {
    set.map(|t| t.iter().map(|&a| id_of(a)).collect()).collect()
}

/// 原子 `a` が入っている、時間で変わらない部分集合 sig の名前（時間で変わるものは状態ごとの関係に出す）。
fn subset_sigs_of(m: &Model, inst: &Instance, a: usize) -> Vec<String> {
    m.sigs
        .iter()
        .enumerate()
        .filter(|(i, sg)| {
            sg.is_subset()
                && !crate::translate::sig_is_varying(m, SigId(*i as u32))
                && inst.sig_members[*i].get(a).copied().unwrap_or(false)
        })
        .map(|(_, sg)| sg.name.clone())
        .collect()
}

/// 状態の「変わりうる関係」（`var` フィールドと、時間で変わる sig の所属）。
/// 各項目は（名前, 持ち主の sig 名, 項数, タプル）。
fn dynamic_relations(m: &Model, st: &Instance) -> Vec<(String, String, usize, Vec<Vec<usize>>)> {
    let varying = varying_sigs(m);
    let mut out = Vec::new();
    for (i, fd) in m.fields.iter().enumerate() {
        if fd.is_var {
            out.push((
                fd.name.clone(),
                m.sig(fd.owner).name.clone(),
                fd.arity,
                st.fields[i].iter().cloned().collect(),
            ));
        }
    }
    for (i, sg) in m.sigs.iter().enumerate() {
        if varying[i] {
            out.push((
                sg.name.clone(),
                sg.name.clone(),
                1,
                st.members(SigId(i as u32))
                    .into_iter()
                    .map(|a| vec![a])
                    .collect(),
            ));
        }
    }
    out
}

fn action_json(
    p: &Prepared<'_>,
    step: &Step,
    id_of: &dyn Fn(usize) -> String,
) -> Option<ActionJson> {
    match step {
        Step::Action { action, args } => Some(ActionJson {
            name: p.model().actions[*action].name.clone(),
            args: Some(OrderedMap(
                args.iter()
                    .map(|(v, val)| (p.model().var(*v).name.clone(), value_json(val, id_of)))
                    .collect(),
            )),
        }),
        Step::Stutter => Some(ActionJson {
            name: "stutter".to_string(),
            args: None,
        }),
        Step::Unexplained => None,
    }
}

fn trace_json(p: &Prepared<'_>, trace: &Trace, params: &[Skolem], witness: &[Skolem]) -> TraceJson {
    let m = p.model();
    let uni = union_instance(trace);
    let names = name_atoms(m, &uni);
    let id_of = |a: usize| {
        names
            .get(&a)
            .map_or_else(|| format!("#{a}"), |n| n.id.clone())
    };
    let used = used_atoms(std::iter::once(&uni), params.iter().chain(witness));
    let mut atoms: Vec<(usize, &AtomName)> = names
        .iter()
        .filter(|(a, n)| !n.is_value() || used.contains(a))
        .map(|(a, n)| (*a, n))
        .collect();
    atoms.sort_by_key(|(_, n)| n.order);
    let atoms = atoms
        .into_iter()
        .map(|(a, n)| AtomJson {
            id: n.id.clone(),
            sig: n.sig.clone(),
            label: n.label.clone(),
            is_enum: n.is_enum.then_some(true),
            in_sigs: subset_sigs_of(m, &uni, a),
            inst_name: inst_name_of(p, a),
        })
        .collect();
    let relations = m
        .fields
        .iter()
        .enumerate()
        .filter(|(_, fd)| !fd.is_var)
        .map(|(i, fd)| RelationJson {
            name: fd.name.clone(),
            owner: m.sig(fd.owner).name.clone(),
            arity: fd.arity,
            seq: fd.seq,
            tuples: tuples_json(uni.fields[i].iter().cloned(), &id_of),
        })
        .collect();
    let dyn_rels: Vec<_> = trace
        .states
        .iter()
        .map(|st| dynamic_relations(m, st))
        .collect();
    let mut states = Vec::with_capacity(trace.states.len());
    for (i, rels) in dyn_rels.iter().enumerate() {
        let action = if i == 0 {
            None
        } else {
            trace
                .steps
                .get(i - 1)
                .and_then(|st| action_json(p, st, &id_of))
        };
        if i == 0 {
            states.push(StateJson {
                i,
                action,
                relations: Some(
                    rels.iter()
                        .map(|(name, owner, arity, tuples)| RelationJson {
                            name: name.clone(),
                            owner: owner.clone(),
                            arity: *arity,
                            seq: m.fields.iter().any(|f| {
                                f.seq
                                    && f.is_var
                                    && f.name == *name
                                    && m.sig(f.owner).name == *owner
                            }),
                            tuples: tuples_json(tuples.iter().cloned(), &id_of),
                        })
                        .collect(),
                ),
                changes: None,
            });
            continue;
        }
        let mut changes = Vec::new();
        for (cur, prev) in rels.iter().zip(&dyn_rels[i - 1]) {
            let removed: Vec<Vec<usize>> = prev
                .3
                .iter()
                .filter(|t| !cur.3.contains(t))
                .cloned()
                .collect();
            let added: Vec<Vec<usize>> = cur
                .3
                .iter()
                .filter(|t| !prev.3.contains(t))
                .cloned()
                .collect();
            if removed.is_empty() && added.is_empty() {
                continue;
            }
            changes.push(ChangeJson {
                relation: cur.0.clone(),
                owner: cur.1.clone(),
                removed: tuples_json(removed.into_iter(), &id_of),
                added: tuples_json(added.into_iter(), &id_of),
            });
        }
        states.push(StateJson {
            i,
            action,
            relations: None,
            changes: Some(changes),
        });
    }
    let loop_action = if trace.finite() {
        None
    } else {
        trace
            .steps
            .get(trace.states.len() - 1)
            .and_then(|st| action_json(p, st, &id_of))
    };
    let from = from_label(p);
    let skolems = params
        .iter()
        .chain(witness)
        .map(|s| SkolemJson {
            name: s.name.clone(),
            from: from.clone(),
            value: value_json(&s.value, &id_of),
        })
        .collect();
    TraceJson {
        static_part: StaticJson { atoms, relations },
        loop_to: (!trace.finite()).then_some(trace.loop_to),
        states,
        loop_action,
        loop_state: None,
        skolems,
    }
}

/// テスト生成のケース（有限のトレースと、拒むべき操作 `attempt`）を、`run --json` の `result.trace` と同じ形にする（Round 33）。
/// 原子の id・表示名は、トレース全体で決める（`attempt` の引数も同じ id）。
pub(crate) fn case_trace_json(
    p: &Prepared<'_>,
    trace: &Trace,
    attempt: Option<&Step>,
) -> (TraceJson, Option<ActionJson>) {
    let tj = trace_json(p, trace, &[], &[]);
    let uni = union_instance(trace);
    let names = name_atoms(p.model(), &uni);
    let id_of = |a: usize| {
        names
            .get(&a)
            .map_or_else(|| format!("#{a}"), |n| n.id.clone())
    };
    let att = attempt.and_then(|st| action_json(p, st, &id_of));
    (tj, att)
}

impl TraceJson {
    /// 戻り先へ戻る最後の遷移のあとの状態を、`loop_state` に足す（`loop_to` が `null` の有限の道では何もしない）。
    /// 状態ごとの関係を `states`（状態 0 の全体と、あとの差分）から作り直し、最後の状態と `states[loop_to]` の差分を取る。
    pub fn add_loop_state(&mut self) {
        use std::collections::BTreeSet;
        let Some(to) = self.loop_to else { return };
        let Some(first) = self.states.first().and_then(|s| s.relations.as_ref()) else {
            return;
        };
        type Rel = BTreeSet<Vec<String>>;
        let keys: Vec<(String, String)> = first
            .iter()
            .map(|r| (r.name.clone(), r.owner.clone()))
            .collect();
        let mut cur: Vec<Rel> = first
            .iter()
            .map(|r| r.tuples.iter().cloned().collect())
            .collect();
        let mut at_to: Option<Vec<Rel>> = (to == 0).then(|| cur.clone());
        for st in self.states.iter().skip(1) {
            for c in st.changes.iter().flatten() {
                if let Some(k) = keys
                    .iter()
                    .position(|(n, o)| *n == c.relation && *o == c.owner)
                {
                    for t in &c.removed {
                        cur[k].remove(t);
                    }
                    for t in &c.added {
                        cur[k].insert(t.clone());
                    }
                }
            }
            if st.i == to {
                at_to = Some(cur.clone());
            }
        }
        let Some(target) = at_to else { return };
        let mut changes = Vec::new();
        for (k, (name, owner)) in keys.iter().enumerate() {
            let removed: Vec<Vec<String>> = cur[k].difference(&target[k]).cloned().collect();
            let added: Vec<Vec<String>> = target[k].difference(&cur[k]).cloned().collect();
            if removed.is_empty() && added.is_empty() {
                continue;
            }
            changes.push(ChangeJson {
                relation: name.clone(),
                owner: owner.clone(),
                removed,
                added,
            });
        }
        self.loop_state = Some(StateJson {
            i: self.states.len(),
            action: self.loop_action.clone(),
            relations: None,
            changes: Some(changes),
        });
    }
}

/// 反例の「焦点」の論理式: 証拠で束縛した外側の `all` を外し、`and` は破れている項に進む。
fn focus<'a>(
    ev: &mut Evaluator<'_>,
    e: &'a TExpr,
    bound: &std::collections::BTreeSet<VarId>,
    t: usize,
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
            focus(ev, body, bound, t)
        }
        TExprKind::And(xs) => {
            for x in xs {
                if let Ok(true) = ev.eval_neg_at(x, t) {
                    return focus(ev, x, bound, t);
                }
            }
            e
        }
        _ => e,
    }
}

/// 論理式の直接の部分論理式（これ以上分けられないときは自分自身）。
fn immediate_subformulas(e: &TExpr) -> Vec<&TExpr> {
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

fn snippet(text: &str, span: Span) -> String {
    let s = text.get(span.start..span.end).unwrap_or("");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 設計の詳細化の責務の結果（責務の名前の表明でなければ `None`）。反例なら、反例の `hint` も責務の言葉に書き換える。
fn refinement_json(
    p: &Prepared<'_>,
    o: &Outcome,
    status: Status,
    body: &mut Option<ResultBody>,
) -> Option<RefinementJson> {
    use crate::refine::{Obligation, parse_map_fun, parse_obligation};
    let info = parse_obligation(p.meta.name.as_deref()?)?;
    let step_like = matches!(info.obligation, Obligation::Grd | Obligation::Sim);
    let mut rj = RefinementJson {
        obligation: info.obligation.as_str(),
        concrete_action: info.concrete_action.clone(),
        abstract_action: info.abstract_action.clone(),
        stutter: step_like && info.abstract_action.is_none(),
        abstract_invariant: info.invariant.clone(),
        at_state: None,
        args: None,
        abstract_before: None,
        abstract_after: None,
    };
    let OutcomeKind::Sat(s) = &o.kind else {
        return Some(rj);
    };
    let (true, Some(trace)) = (matches!(status, Status::Violation), s.trace.as_deref()) else {
        return Some(rj);
    };
    let m = p.model();
    let mut ev = Evaluator::for_trace(m, trace);
    let n = trace.states.len();
    // 責務が破れた状態（`always Q` の Q が最初に偽になる状態）
    let t = match p.goal_expr().map(|g| &g.kind) {
        Some(TExprKind::Always(inner)) => (0..n)
            .find(|&t| ev.eval_neg_at(inner, t) == Ok(true))
            .unwrap_or(0),
        _ => 0,
    };
    let uni = union_instance(trace);
    let names = name_atoms(m, &uni);
    let id_of = |a: usize| {
        names
            .get(&a)
            .map_or_else(|| format!("#{a}"), |n| n.id.clone())
    };
    let label_of = |a: usize| {
        names
            .get(&a)
            .map_or_else(|| format!("#{a}"), |n| n.label.clone())
    };
    // 写像の関数を、状態 `at` の原子ごとに評価する
    let mut abstract_at = |at: usize| -> Vec<RelationJson> {
        let mut rels = Vec::new();
        for f in &m.funs {
            let Some((sig, field)) = parse_map_fun(&f.name) else {
                continue;
            };
            let Some(sid) = m.sigs.iter().position(|x| x.name == sig) else {
                continue;
            };
            let Some(&param) = f.params.first() else {
                continue;
            };
            let st = &trace.states[at];
            let mut tuples: Vec<Vec<String>> = Vec::new();
            for a in 0..st.n {
                if !st.sig_members[sid].get(a).copied().unwrap_or(false) {
                    continue;
                }
                ev.set_time(at);
                ev.bind(param, RelVal::atom(a));
                if let Ok(v) = ev.eval_rel(&f.body) {
                    for tup in &v.tuples {
                        let mut row = vec![id_of(a)];
                        row.extend(tup.iter().map(|&x| id_of(x)));
                        tuples.push(row);
                    }
                }
            }
            rels.push(RelationJson {
                name: field.to_string(),
                owner: sig.to_string(),
                arity: 2,
                seq: false,
                tuples,
            });
        }
        rels
    };
    rj.at_state = Some(t);
    let before = abstract_at(t);
    let after = step_like.then(|| abstract_at(trace.succ(t)));
    let step = trace.steps.get(t);
    let mut step_text = String::new();
    if let Some(Step::Action { action, args }) = step {
        let a = &m.actions[*action];
        let shown: Vec<String> = args
            .iter()
            .map(|(v, val)| {
                let ids: Vec<String> = val
                    .tuples
                    .iter()
                    .map(|tup| {
                        tup.iter()
                            .map(|&x| label_of(x))
                            .collect::<Vec<_>>()
                            .join("->")
                    })
                    .collect();
                format!("{}={}", m.var(*v).name, ids.join("+"))
            })
            .collect();
        step_text = format!("{}[{}]", a.name, shown.join(", "));
        rj.args = Some(OrderedMap(
            args.iter()
                .map(|(v, val)| (m.var(*v).name.clone(), value_json(val, &id_of)))
                .collect(),
        ));
    }
    let abs_text = |rels: &[RelationJson]| -> String {
        let label = |id: &str| {
            names
                .values()
                .find(|x| x.id == id)
                .map_or_else(|| id.to_string(), |x| x.label.clone())
        };
        let parts: Vec<String> = rels
            .iter()
            .map(|r| {
                let rows: Vec<String> = r
                    .tuples
                    .iter()
                    .map(|t| {
                        format!(
                            "{}={}",
                            label(&t[0]),
                            t[1..]
                                .iter()
                                .map(|x| label(x))
                                .collect::<Vec<_>>()
                                .join("+")
                        )
                    })
                    .collect();
                let rows = if rows.is_empty() {
                    "（空）".to_string()
                } else {
                    rows.join(" ")
                };
                format!("{}.{}: {}", r.owner, r.name, rows)
            })
            .collect();
        parts.join("、")
    };
    let c = info.concrete_action.clone().unwrap_or_default();
    let a = info.abstract_action.clone().unwrap_or_default();
    let step_name = if step_text.is_empty() {
        c.clone()
    } else {
        step_text.clone()
    };
    let bt = abs_text(&before);
    let at_text = after.as_deref().map(abs_text).unwrap_or_default();
    let hint = match info.obligation {
        Obligation::Init => format!(
            "具象の初期状態（state 0）を写した抽象の状態が、抽象の init を満たしません（INIT。抽象の状態: {bt}）"
        ),
        Obligation::Inv => format!(
            "state {t} の具象の状態を写した抽象の状態が、抽象の不変条件「{}」を破っています（INV。抽象の状態: {bt}）",
            info.invariant.clone().unwrap_or_default()
        ),
        Obligation::En => format!(
            "state {t} を写した抽象の状態（{bt}）では抽象のどれかの操作を起こせるのに、具象はどの操作も起こせません（EN: 具象が厳しすぎる）"
        ),
        Obligation::Grd if a.is_empty() => String::new(),
        Obligation::Grd => format!(
            "state {t} から次の状態への具象の {step_name} は、写した抽象の状態（{bt}）で、抽象の {a} のガードが成り立ちません（GRD: 具象がゆるすぎる。遷移の結果は {at_text}）"
        ),
        Obligation::Sim if a.is_empty() => format!(
            "state {t} から次の状態への具象の {step_name} は抽象では stuttering（何も変えない遷移）のはずなのに、写した抽象の状態が変わっています（SIM。{bt} → {at_text}）"
        ),
        Obligation::Sim => format!(
            "state {t} から次の状態への具象の {step_name} の遷移を写すと（{bt} → {at_text}）、抽象の {a} の本体かフレームを満たしません（SIM: 効果の誤り・触れてはいけない値の変更）"
        ),
    };
    rj.abstract_before = Some(before);
    rj.abstract_after = after;
    if let Some(v) = body.as_mut().and_then(|b| b.violation.as_mut())
        && !hint.is_empty()
    {
        v.hint = hint;
    }
    Some(rj)
}

fn trace_violation_json(
    p: &Prepared<'_>,
    trace: &Trace,
    witness: &[Skolem],
    index: &LineIndex,
    src: &SourceInfo<'_>,
) -> ViolationJson {
    let m = p.model();
    let uni = union_instance(trace);
    let names = name_atoms(m, &uni);
    let id_of = |a: usize| {
        names
            .get(&a)
            .map_or_else(|| format!("#{a}"), |n| n.id.clone())
    };
    let property = property_label(&p.meta);
    let wmap: Vec<(String, ValueJson)> = witness
        .iter()
        .map(|s| (s.name.clone(), value_json(&s.value, &id_of)))
        .collect();
    let witness_text = if witness.is_empty() {
        String::new()
    } else {
        let parts: Vec<String> = witness
            .iter()
            .map(|s| {
                let vals: Vec<String> = s
                    .value
                    .tuples
                    .iter()
                    .map(|t| t.iter().map(|&a| id_of(a)).collect::<Vec<_>>().join("->"))
                    .collect();
                format!("{} = {}", s.name, vals.join(" + "))
            })
            .collect();
        format!("{} のとき ", parts.join("、"))
    };
    let mut subterms = Vec::new();
    // `check inductive` は、P が破れる最後の状態で焦点を決める
    let bad_t = if trace.inductive.is_some() {
        trace.states.len() - 1
    } else {
        0
    };
    let mut hint = format!(
        "{witness_text}{property} が成り立たないトレースが見つかりました（{} 状態、state {} から繰り返し）",
        trace.states.len(),
        trace.loop_to
    );
    if let Some(body) = p.goal_expr() {
        let mut ev = Evaluator::for_trace(m, trace).with_deadline();
        let mut bound = std::collections::BTreeSet::new();
        for s in witness {
            ev.bind(s.var, s.value.clone());
            bound.insert(s.var);
        }
        let f = focus(&mut ev, body, &bound, bad_t);
        for sub in immediate_subformulas(f).into_iter().take(8) {
            let mut vals = Vec::with_capacity(trace.states.len());
            let mut ok = true;
            for t in 0..trace.states.len() {
                match ev.eval_bool_at(sub, t) {
                    Ok(v) => vals.push(v),
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                subterms.push(SubtermJson {
                    expr: snippet(src.text, sub.span),
                    span: SpanJson::new(index, src.file, sub.span),
                    values_by_state: vals,
                });
            }
        }
        if let Some(phase) = trace.inductive {
            hint = inductive_hint(p, trace, phase, &witness_text, snippet(src.text, f.span));
        } else if let Some(h) = derive_hint(m, trace, witness, f, src, &id_of, &mut ev) {
            hint = h;
        }
        ev.note_if_timed_out();
    }
    ViolationJson {
        property,
        span: p
            .meta
            .property_span
            .map(|sp| SpanJson::new(index, src.file, sp)),
        witness: OrderedMap(wmap),
        subterms,
        hint,
    }
}

/// `check inductive` の CTI の説明文。
fn inductive_hint(
    p: &Prepared<'_>,
    trace: &Trace,
    phase: crate::trace::InductivePhase,
    witness_text: &str,
    focus: String,
) -> String {
    let property = property_label(&p.meta);
    match phase {
        crate::trace::InductivePhase::Base => format!(
            "{witness_text}init と不変条件を満たす状態（state 0）で「{focus}」が破れます（{property} は初期状態で成り立ちません）"
        ),
        crate::trace::InductivePhase::Step => {
            let how = match trace.steps.first() {
                Some(Step::Action { action, .. }) => {
                    format!("操作 {} の 1 回の遷移で", p.model().actions[*action].name)
                }
                _ => "1 回の遷移で".to_string(),
            };
            format!(
                "{witness_text}state 0 は「{focus}」を満たしますが、{how} state 1 で破れます。state 0 は到達できない状態かもしれません。{property} が帰納的でないことは嘘（反例）とは限らず、P を強めると帰納的になることがあります"
            )
        }
    }
}

/// 定型の説明文を作る（作れる形でなければ `None`）。
fn derive_hint(
    m: &Model,
    trace: &Trace,
    witness: &[Skolem],
    focus: &TExpr,
    src: &SourceInfo<'_>,
    id_of: &dyn Fn(usize) -> String,
    ev: &mut Evaluator<'_>,
) -> Option<String> {
    let single_atom = |s: &Skolem| {
        (s.value.tuples.len() == 1 && s.value.arity == 1)
            .then(|| s.value.tuples.iter().next().map(|t| t[0]))
    };
    // `A implies B` が破れているときは、B（結論）が起きない理由を説明する
    let focus = match &focus.kind {
        TExprKind::Implies(_, b) => b,
        _ => focus,
    };
    match &focus.kind {
        TExprKind::Eventually(inner) => {
            let [w] = witness else { return None };
            let atom = single_atom(w)??;
            // 逆順に、その原子を引数に持つ最後の操作を探す
            let last = trace
                .steps
                .iter()
                .enumerate()
                .rev()
                .find_map(|(t, st)| match st {
                    Step::Action { action, args }
                        if args.iter().any(|(_, v)| v.tuples.contains(&vec![atom])) =>
                    {
                        Some((t + 1, *action))
                    }
                    _ => None,
                });
            // 目標: `x.f = V` なら右辺の `V`、そうでなければ式そのもの
            let target = match &inner.kind {
                TExprKind::Compare {
                    op: CmpOp::Eq | CmpOp::In,
                    rhs,
                    ..
                } => snippet(src.text, rhs.span),
                _ => snippet(src.text, inner.span),
            };
            let id = id_of(atom);
            Some(match last {
                Some((state, action)) if state < trace.states.len() => format!(
                    "{id} は state {state} で {} されたあと、{target} になりません",
                    m.actions[action].name
                ),
                Some((_, action)) => format!(
                    "{id} は {} されたあと、{target} になりません",
                    m.actions[action].name
                ),
                None => format!(
                    "{id} は {target} にならないまま、state {} 以降を繰り返します",
                    trace.loop_to
                ),
            })
        }
        TExprKind::Always(inner) => {
            let t = (0..trace.states.len()).find(|&t| ev.eval_neg_at(inner, t) == Ok(true))?;
            let w: Vec<String> = witness
                .iter()
                .filter_map(|s| {
                    single_atom(s)
                        .flatten()
                        .map(|a| format!("{} = {}", s.name, id_of(a)))
                })
                .collect();
            let prefix = if w.is_empty() {
                String::new()
            } else {
                format!("{} のとき ", w.join("、"))
            };
            let why = past_reason(inner, t, ev, src)
                .map(|w| format!("（{w}）"))
                .unwrap_or_default();
            Some(format!(
                "{prefix}state {t} で「{}」が破れます{why}",
                snippet(src.text, inner.span)
            ))
        }
        TExprKind::Once(_)
        | TExprKind::Historically(_)
        | TExprKind::Before(_)
        | TExprKind::Since(..)
        | TExprKind::Triggered(..) => {
            let why = past_reason(focus, 0, ev, src)?;
            Some(format!(
                "state 0 で「{}」が破れます（{why}）",
                snippet(src.text, focus.span)
            ))
        }
        _ => None,
    }
}

/// 過去の演算子の結論が、状態 `t` で破れている理由（定型文。作れなければ `None`）。
fn past_reason(
    e: &TExpr,
    t: usize,
    ev: &mut Evaluator<'_>,
    src: &SourceInfo<'_>,
) -> Option<String> {
    let c = match &e.kind {
        TExprKind::Implies(_, b) => b,
        _ => e,
    };
    match &c.kind {
        TExprKind::Before(x) => Some(if t == 0 {
            "state 0 には前の状態がないので、before は成り立ちません".to_string()
        } else {
            format!(
                "state {} で「{}」が成り立っていません",
                t - 1,
                snippet(src.text, x.span)
            )
        }),
        TExprKind::Once(x) if t == 0 => Some(format!(
            "state 0 で「{}」が成り立ちません（それより前の状態はありません）",
            snippet(src.text, x.span)
        )),
        TExprKind::Once(x) => Some(format!(
            "state 0 から state {t} までのどこでも、「{}」が成り立ちません",
            snippet(src.text, x.span)
        )),
        TExprKind::Historically(x) => {
            let j = (0..=t).find(|&j| ev.eval_neg_at(x, j) == Ok(true))?;
            Some(format!(
                "state {j} で「{}」が破れています",
                snippet(src.text, x.span)
            ))
        }
        TExprKind::Since(a, b) => Some(format!(
            "state {t} までに、「{}」が成り立った状態から「{}」がずっと続いていません",
            snippet(src.text, b.span),
            snippet(src.text, a.span)
        )),
        TExprKind::Triggered(a, b) => Some(format!(
            "state {t} までに、「{}」が成り立つ前に「{}」が破れています",
            snippet(src.text, a.span),
            snippet(src.text, b.span)
        )),
        _ => None,
    }
}

/// 時間の上限（`--timeout`）で、探索が途中で止まったことの警告 `E0902`（位置はファイルの先頭。Round 25）。
/// 見つけたインスタンスは有効だが、「これ以上ない」とは確かめられていない。
pub fn timeout_warning(file: &str) -> DiagnosticJson {
    let (ja, en) = match uso800_sat::time_limit_secs() {
        Some(s) => (
            format!(
                "時間の上限（{s} 秒）に達したため、探索を途中で止めました（ここまでに見つけたインスタンスは有効ですが、「これ以上ない」とは確かめられていません）"
            ),
            format!(
                "the time limit ({s} s) was reached and the search stopped early (the solutions found so far are valid, but it is not established that there are no more)"
            ),
        ),
        None => (
            "時間の上限に達したため、探索を途中で止めました".to_string(),
            "the time limit was reached and the search stopped early".to_string(),
        ),
    };
    DiagnosticJson {
        code: "E0902".to_string(),
        severity: uso800_syntax::Severity::Warning,
        message: ja,
        message_en: en,
        span: SpanJson {
            file: file.to_string(),
            line: 1,
            col: 1,
            end_line: 1,
            end_col: 1,
        },
        expected: None,
        found: None,
        fix: None,
    }
}

/// 時間の上限（`--timeout`）で、決着がつかなかったことのエラー `E0902`（位置はファイルの先頭。Round 25）。
pub fn timeout_error(file: &str) -> DiagnosticJson {
    let (ja, en) = crate::partial::timeout_message();
    let mut d = timeout_warning(file);
    d.severity = uso800_syntax::Severity::Error;
    d.message = ja;
    d.message_en = en;
    d
}

fn diag(code: &'static str, span: Span, ja: String, en: String) -> Diagnostic {
    Diagnostic::error(code, span, ja, en)
}

/// 整数を使うコマンドの警告（ビット幅と範囲、オーバーフローの扱い）。
fn int_note(p: &Prepared<'_>) -> Diagnostic {
    let bits = p.bounds().map_or(bounds::DEFAULT_BITS, |b| b.bits);
    let (min, max) = (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1);
    let (ja, en) = match p.model().options.overflow {
        OverflowMode::Reject => (
            format!(
                "整数は {bits} bits（{min}〜{max}）で調べています。桁あふれするインスタンスは数えていません（桁あふれした式は、真でも偽でもない扱いです）。0 での除算・剰余も同じ扱いです。巻き戻したいときは `option overflow = wrap`"
            ),
            format!(
                "integers use {bits} bits ({min} to {max}). Solutions where an arithmetic result overflows are not counted (an overflowing formula is neither true nor false); division or remainder by zero is treated the same way. Use `option overflow = wrap` to wrap around"
            ),
        ),
        OverflowMode::Wrap => (
            format!(
                "整数は {bits} bits（{min}〜{max}）で調べています。桁あふれは巻き戻します（`option overflow = wrap`）。0 での除算・剰余は未定義として、桁あふれと同じく数えません"
            ),
            format!(
                "integers use {bits} bits ({min} to {max}). Overflow wraps around (`option overflow = wrap`); division or remainder by zero is undefined and not counted"
            ),
        ),
    };
    Diagnostic::warning(codes::INT_OVERFLOW_NOTE, p.meta.span, ja, en)
}

/// `#X` が整数の幅を超えうる式の警告（E0332。Round 37）。
fn card_overflow_notes(p: &Prepared<'_>) -> Vec<Diagnostic> {
    let bits = p.bounds().map_or(bounds::DEFAULT_BITS, |b| b.bits);
    let max = (1i64 << (bits - 1)) - 1;
    p.card_overflow()
        .iter()
        .map(|c| {
            // 数 c を表せる最小のビット幅（符号つきなので `c <= 2^(w-1) - 1`）
            let mut need = bits + 1;
            while (1usize << (need - 1)) - 1 < c.max_count {
                need += 1;
            }
            let ja = format!(
                "スコープの上限だと `#{w}` は最大 {n} 個になりえますが、整数は {bits} bits で {max} までしか表せません。`#{w}` を使う式は、{max} を超える数で桁あふれして真でも偽でもない扱いになり、`#{w} >= 3` のような性質が黙って成り立たなくなります。幅を上げてください（`for … , {need} bits`）",
                w = c.what,
                n = c.max_count,
            );
            let en = format!(
                "with this scope `#{w}` can reach {n}, but integers use {bits} bits and only reach {max}. A formula using `#{w}` overflows above {max} and becomes neither true nor false, so properties such as `#{w} >= 3` silently stop holding. Raise the width (`for ..., {need} bits`)",
                w = c.what,
                n = c.max_count,
            );
            Diagnostic::warning(codes::CARD_OVERFLOW, p.meta.span, ja, en)
        })
        .collect()
}

/// 結果 JSON を組み立てる。
pub fn build_result(
    p: &Prepared<'_>,
    o: &Outcome,
    src: &SourceInfo<'_>,
    solver: &str,
    timing: Timing,
) -> ResultJson {
    build_result_with(p, o, src, solver, timing, &[])
}

/// 結果 JSON を組み立てる。`warnings`（型検査などの警告）は `diagnostics` の先頭に載せる。
pub fn build_result_with(
    p: &Prepared<'_>,
    o: &Outcome,
    src: &SourceInfo<'_>,
    solver: &str,
    timing: Timing,
    warnings: &[Diagnostic],
) -> ResultJson {
    build_result_nth(p, o, src, solver, timing, warnings, None)
}

// ---- unsat core ----

/// まとまりの表示名・種類・位置。
fn describe_group(p: &Prepared<'_>, g: Group, index: &LineIndex, file: &str) -> CoreItemJson {
    let m = p.model();
    let span = |sp: Span| Some(SpanJson::new(index, file, sp));
    // 同じ種類の中で何番目か（名前のないものの呼び名に使う）
    let ordinal = |i: usize, init: bool| {
        let same = |k: &FactKind| match k {
            FactKind::Init => init,
            FactKind::Invariant(_) => !init,
        };
        let nth = m.facts[..=i].iter().filter(|f| same(&f.kind)).count();
        let total = m.facts.iter().filter(|f| same(&f.kind)).count();
        (nth, total)
    };
    match g {
        Group::Sig(s) => CoreItemJson {
            decl: format!("sig {}", m.sig(s).name),
            kind: "sig",
            span: span(m.sig(s).span),
        },
        Group::Field(f) => {
            let fd = &m.fields[f.index()];
            CoreItemJson {
                decl: format!("field {}.{}", m.sig(fd.owner).name, fd.name),
                kind: "field",
                span: span(fd.span),
            }
        }
        Group::Invariant(i) => {
            let decl = match &m.facts[i].kind {
                FactKind::Invariant(Some(n)) => format!("invariant {n}"),
                _ => format!("{}番目の invariant", ordinal(i, false).0),
            };
            CoreItemJson {
                decl,
                kind: "invariant",
                span: span(m.facts[i].span),
            }
        }
        Group::Init(i) => {
            let (nth, total) = ordinal(i, true);
            CoreItemJson {
                decl: if total > 1 {
                    format!("{nth}番目の init")
                } else {
                    "init".to_string()
                },
                kind: "init",
                span: span(m.facts[i].span),
            }
        }
        Group::Transition => CoreItemJson {
            decl: "遷移（action と stuttering）".to_string(),
            kind: "transition",
            span: m.actions.first().and_then(|a| span(a.span)),
        },
        Group::Fairness => CoreItemJson {
            decl: "公平性の仮定（fair action）".to_string(),
            kind: "fairness",
            span: m
                .actions
                .iter()
                .find(|a| a.fair.is_some())
                .and_then(|a| span(a.span)),
        },
        Group::Assumed => CoreItemJson {
            decl: format!("{} の仮定（状態 0 で P が成り立つ）", from_label(p)),
            kind: "assumed",
            span: span(p.meta.property_span.unwrap_or(p.meta.span)),
        },
        Group::Goal | Group::Hard => CoreItemJson {
            decl: from_label(p),
            kind: "goal",
            span: span(p.meta.property_span.unwrap_or(p.meta.span)),
        },
    }
}

fn core_json(
    p: &Prepared<'_>,
    core: &crate::run::CoreInfo,
    index: &LineIndex,
    file: &str,
) -> CoreJson {
    let items = |gs: &[Group]| -> Vec<CoreItemJson> {
        gs.iter()
            .map(|&g| describe_group(p, g, index, file))
            .collect()
    };
    CoreJson {
        must: items(&core.must),
        may: items(&core.may),
        minimal: core.minimal,
    }
}

/// 空振りの警告 E0331。前提だけで矛盾しているとき。
fn vacuous_warning(p: &Prepared<'_>, core: &CoreJson) -> Diagnostic {
    let word = match p.meta.kind {
        TaskKind::Check => "check",
        TaskKind::Run => "run",
        TaskKind::Test(_) => "test",
        TaskKind::Example => "example",
    };
    let causes: Vec<String> = core
        .must
        .iter()
        .chain(&core.may)
        .map(|c| match &c.span {
            Some(sp) => format!("{}（{}:{}）", c.decl, sp.file, sp.line),
            None => c.decl.clone(),
        })
        .collect();
    let (list_ja, list_en) = if causes.is_empty() {
        (
            "（構造の制約だけで矛盾しています）".to_string(),
            " (the structural constraints alone are contradictory)".to_string(),
        )
    } else {
        (
            format!("矛盾の原因: {}", causes.join("、")),
            format!(" Cause: {}", causes.join(", ")),
        )
    };
    let any = if word == "run" {
        "どんな例も見つかりません"
    } else {
        "どんな表明も通ってしまいます"
    };
    let any_en = if word == "run" {
        "no example can exist"
    } else {
        "any assertion would pass"
    };
    Diagnostic::warning(
        codes::VACUOUS_CHECK,
        p.meta.span,
        format!(
            "前提（invariant など）だけで矛盾しています。この {word} は空振りです（{any}）。{list_ja}"
        ),
        format!(
            "The premises (invariants etc.) are contradictory on their own, so this {word} is vacuous ({any_en}).{list_en}"
        ),
    )
}

/// `check deadlock` の行き止まりのインスタンスで、空になっている sig の名前（Round 42）。
/// 対象は、子のない最上位の sig（`enum`・`var`・`one`/`lone`/`some`・`abstract`・部分集合 sig は除く）で、
/// スコープが 1 以上なのに、原子が 1 つもないもの。スコープを 0 にしたり `exactly 0` と書いたりした sig は、わざとなので数えない。
fn deadlock_empty_sigs(p: &Prepared<'_>, body: Option<&ResultBody>) -> Vec<String> {
    let Some(body) = body else {
        return Vec::new();
    };
    let atoms: &[AtomJson] = match (&body.instance, &body.trace) {
        (Some(i), _) => &i.atoms,
        (None, Some(t)) => &t.static_part.atoms,
        _ => return Vec::new(),
    };
    let bounds = bounds_json(p);
    p.model()
        .sigs
        .iter()
        .filter(|s| {
            s.parent.is_none()
                && !s.is_subset()
                && s.children.is_empty()
                && s.enum_kind.is_none()
                && !s.is_var
                && !s.is_abstract
                && s.mult.is_none()
        })
        .filter(|s| bounds.scopes.0.iter().any(|(n, k)| *n == s.name && *k >= 1))
        .filter(|s| !atoms.iter().any(|a| a.sig == s.name))
        .map(|s| s.name.clone())
        .collect()
}

/// 無界の検査の決着を JSON にする（無界の検査でなければ `None`）。
fn unbounded_json(o: &Outcome) -> Option<UnboundedJson> {
    use crate::run::UnboundedVerdict;
    let u = o.unbounded?;
    let (verdict, k) = match u.verdict {
        UnboundedVerdict::Holds { k } => ("holds", Some(k)),
        UnboundedVerdict::Violated { k } => ("violated", Some(k)),
        UnboundedVerdict::Undecided => ("undecided", None),
    };
    Some(UnboundedJson {
        method: u.method.as_str(),
        verdict,
        k,
        max_k: u.max_k,
        vacuous: u.vacuous,
        requested_k_liveness: u.requested_k_liveness,
        k_liveness: u.k_liveness.map(|p| KLivenessJson {
            rounds: p.rounds,
            depth: p.depth,
            guesses: p.guesses,
        }),
    })
}

/// 結果 JSON を組み立てる。`solution` は `--next N` で複数の解を出すときの、何番目の解かの印。
pub fn build_result_nth(
    p: &Prepared<'_>,
    o: &Outcome,
    src: &SourceInfo<'_>,
    solver: &str,
    timing: Timing,
    warnings: &[Diagnostic],
    solution: Option<SolutionJson>,
) -> ResultJson {
    let index = LineIndex::new(src.text);
    let status = status_of_meta(&p.meta, &o.kind);
    let mut diagnostics: Vec<Diagnostic> =
        warnings.iter().filter(|d| !d.is_error()).cloned().collect();
    if p.uses_int() && matches!(o.kind, OutcomeKind::Sat(_) | OutcomeKind::Unsat) {
        diagnostics.push(int_note(p));
        diagnostics.extend(card_overflow_notes(p));
    }
    if p.fairness_ignored() {
        diagnostics.push(Diagnostic::warning(
            codes::FAIRNESS_IGNORED,
            p.meta.span,
            "`fair action` の公平性の仮定は、`unbounded steps` では使いません（安全性だけを調べるため。反例は到達できるトレースで、輪が公平とは限りません）",
            "fairness assumptions (`fair action`) are not used with `unbounded steps` (only safety is checked; a counterexample is a reachable prefix whose loop need not be fair)",
        ));
    }
    for (name, n) in p.fair_int_tuples() {
        diagnostics.push(Diagnostic::warning(
            codes::FAIR_MANY_TUPLES,
            p.meta.span,
            format!("`fair action {name}` は引数の組ごとの公平性で、整数の引数の組が {n} 個あります（組ごとに公平性の条件が付くので、検査が重くなります）。操作全体で公平ならよいときは `fair any action` にしてください"),
            format!("`fair action {name}` is fair per argument tuple and has {n} integer argument tuples (each tuple adds a fairness condition, which makes the search heavy); use `fair any action` if fairness of the action as a whole is enough"),
        ));
    }
    let mut body: Option<ResultBody> = None;
    match &o.kind {
        OutcomeKind::Sat(s) => {
            if let Some(trace) = &s.trace {
                let violation = matches!(status, Status::Violation)
                    .then(|| trace_violation_json(p, trace, &s.witness, &index, src));
                body = Some(ResultBody {
                    instance: None,
                    trace: Some(trace_json(p, trace, &s.params, &s.witness)),
                    violation,
                    core: None,
                    inductive: trace.inductive.map(|ph| InductiveJson {
                        phase: Some(ph.as_str()),
                        checked: match ph {
                            crate::trace::InductivePhase::Base => vec!["base"],
                            crate::trace::InductivePhase::Step => vec!["base", "step"],
                        },
                    }),
                    unbounded: unbounded_json(o),
                });
            } else {
                let violation = matches!(status, Status::Violation)
                    .then(|| violation_json(p, &s.instance, &s.witness, &index, src));
                body = Some(ResultBody {
                    instance: Some(instance_json(p, &s.instance, &s.params, &s.witness)),
                    trace: None,
                    violation,
                    core: None,
                    inductive: None,
                    unbounded: None,
                });
            }
        }
        OutcomeKind::Unsat => {
            if let Some(c) = o.core.as_ref().filter(|_| !p.meta.deadlock) {
                let cj = core_json(p, c, &index, src.file);
                // `example` では、前提だけの矛盾は「代入が構造の制約に反する」という失敗の原因（空振りではない）
                if c.premises_only() && p.meta.kind != TaskKind::Example {
                    diagnostics.push(vacuous_warning(p, &cj));
                }
                body = Some(ResultBody {
                    instance: None,
                    trace: None,
                    violation: None,
                    core: Some(cj),
                    inductive: None,
                    unbounded: None,
                });
            }
            if let Some(u) = unbounded_json(o) {
                let b = body.get_or_insert(ResultBody {
                    instance: None,
                    trace: None,
                    violation: None,
                    core: None,
                    inductive: None,
                    unbounded: None,
                });
                if u.vacuous {
                    diagnostics.push(Diagnostic::warning(
                        codes::VACUOUS_CHECK,
                        p.meta.span,
                        "前提（invariant・init など）だけで矛盾しています。初期状態が 1 つもないので、この check は空振りです（どんな表明も通ってしまいます）".to_string(),
                        "The premises (invariants, init, etc.) are contradictory on their own: there is no initial state, so this check is vacuous (any assertion would pass)".to_string(),
                    ));
                }
                b.unbounded = Some(u);
            }
            if p.meta.inductive {
                let b = body.get_or_insert(ResultBody {
                    instance: None,
                    trace: None,
                    violation: None,
                    core: None,
                    inductive: None,
                    unbounded: None,
                });
                b.inductive = Some(InductiveJson {
                    phase: None,
                    checked: vec!["base", "step"],
                });
            }
        }
        OutcomeKind::Unknown => {
            // `--timeout`（Round 24）で上限をつけたときだけ、上限の秒数を書く
            let (ja, en) = match uso800_sat::time_limit_secs() {
                Some(s) => (
                    format!(
                        "時間の上限（{s} 秒）に達したため、決着がつきませんでした（反例が見つかったとも、見つからないと確かめられたとも言えません。調べたスコープは結果の bounds のとおりです）"
                    ),
                    format!(
                        "the time limit ({s} s) was reached and nothing was decided (neither a counterexample nor its absence is established; the searched scope is in `bounds`)"
                    ),
                ),
                None => (
                    "ソルバーが決着をつけられませんでした".to_string(),
                    "the solver could not decide".to_string(),
                ),
            };
            diagnostics.push(diag("E0902", p.meta.span, ja, en));
        }
        OutcomeKind::Unsupported(rs) => {
            for r in rs {
                diagnostics.push(diag(
                    codes::NOT_SUPPORTED_YET,
                    p.meta.span,
                    r.ja.clone(),
                    r.en.clone(),
                ));
            }
        }
        OutcomeKind::ResourceLimit(msg) => {
            if let Some(u) = unbounded_json(o) {
                body = Some(ResultBody {
                    instance: None,
                    trace: None,
                    violation: None,
                    core: None,
                    inductive: None,
                    unbounded: Some(u),
                });
                diagnostics.push(diag(
                    "E0901",
                    p.meta.span,
                    msg.clone(),
                    format!(
                        "{} did not settle up to k = {}: no counterexample among traces of up to {} states, but the property is not proven for all lengths",
                        o.unbounded.map_or("k-induction", |u| u.method.as_str()),
                        o.unbounded.map_or(0, |u| u.max_k),
                        o.unbounded.map_or(0, |u| u.max_k)
                    ),
                ));
            } else {
                diagnostics.push(diag(
                    "E0901",
                    p.meta.span,
                    msg.clone(),
                    format!("resource limit exceeded: {msg}"),
                ));
            }
        }
        OutcomeKind::Internal(msg) => diagnostics.push(diag(
            "E0900",
            p.meta.span,
            format!("内部エラー: {msg}"),
            format!("internal error: {msg}"),
        )),
    }
    // `check deadlock` の行き止まりが、sig が空のインスタンスのとき、注意する（E0355。Round 42）
    if status == Status::Deadlock {
        let empty = deadlock_empty_sigs(p, body.as_ref());
        if !empty.is_empty() {
            let names = empty.join("`・`");
            let fix = empty
                .iter()
                .map(|n| format!("some {n}"))
                .collect::<Vec<_>>()
                .join("・");
            diagnostics.push(Diagnostic::warning(
                codes::DEADLOCK_EMPTY_SIG,
                p.meta.span,
                format!(
                    "この行き止まりは、sig `{names}` が空（原子が 0 個）のインスタンスです。sig は空でもよいので（`sig` は 0 個から）、操作が `{names}` の原子を要る仕様では、空のインスタンスが行き止まりに見えます。実際の行き止まりを探すなら、`invariant {{ {fix} }}` を足してください"
                ),
                format!(
                    "this deadlock is an instance where sig `{names}` is empty (no atoms). A sig may be empty, so when the actions need atoms of it, the empty world looks like a dead end. To look for a real dead end, add `invariant {{ {fix} }}`"
                ),
            ));
        }
    }
    // 反例・例を見つけたあとの後処理が、時間の上限で途中までになったら、そう書く（判定は変わらない。Round 44）
    if uso800_sat::post_timeout_hit() && matches!(o.kind, OutcomeKind::Sat(_)) {
        diagnostics.push(Diagnostic::warning(
            "E0902",
            p.meta.span,
            "時間の上限に達したため、反例・例を見つけたあとの後処理（自己検査・証人・部分式の値）を途中で止めました（インスタンスは有効です。省いた部分は結果にありません）",
            "the time limit was reached during post-processing: the solution is valid but self-check, witness and subterm values may be partial or omitted",
        ));
    }
    let minimized = o.minimized.as_ref().map(minimized_json);
    let refinement = refinement_json(p, o, status, &mut body);
    if let Some(m) = &o.minimized {
        if m.timed_out {
            diagnostics.push(Diagnostic::warning(
                "E0902",
                p.meta.span,
                "時間の上限に達したため、最小の確認を途中で止めました（見つけたインスタンスは有効ですが、最小とは確かめられていません）",
                "the time limit was reached while minimizing: the solution is valid but not proven minimal",
            ));
        } else if m.value.is_empty() {
            diagnostics.push(Diagnostic::warning(
                codes::OBJ_UNDEFINED,
                p.meta.span,
                "目的の値が、桁あふれ・0 での除算でどのインスタンスでも定まらないため、最小化していません",
                "the objective is undefined in every solution (overflow or division by zero), so it was not minimized",
            ));
        }
    }
    let (kind, idx) = match p.meta.kind {
        TaskKind::Check => ("check", p.meta.index),
        TaskKind::Run => ("run", p.meta.index),
        TaskKind::Test(_) => ("test", None),
        TaskKind::Example => ("example", None),
    };
    ResultJson {
        schema_version: SCHEMA_VERSION,
        tool: ToolJson {
            name: "uso800",
            version: env!("CARGO_PKG_VERSION"),
            solver: solver.to_string(),
        },
        source: SourceJson {
            file: src.file.to_string(),
            sha256: sha256_hex(src.text),
        },
        command: CommandJson {
            index: idx,
            kind,
            name: p.meta.name.clone(),
        },
        status,
        solution,
        bounds: bounds_json(p),
        diagnostics: diagnostics
            .iter()
            .map(|d| d.to_json(&index, src.file))
            .collect(),
        result: body,
        stats: StatsJson {
            vars: o.vars,
            clauses: o.clauses,
            translate_ms: timing.translate_ms,
            solve_ms: timing.solve_ms,
            symmetry_breaking: p.symmetry_breaking(),
        },
        certificate: None,
        explore: None,
        minimized,
        refinement,
        unbounded_fallback: None,
        label_permutations: Vec::new(),
        violators: None,
        vacuity: None,
    }
}

// ---- test expect ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TestOutcome {
    Pass,
    Fail,
    Skipped,
}

#[derive(Clone, Debug, Serialize)]
pub struct TestEntryJson {
    pub name: String,
    /// `sat` / `unsat` / `theorem` / `example`。
    pub expect: &'static str,
    pub outcome: TestOutcome,
    pub status: Status,
    pub bounds: Option<BoundsJson>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<DiagnosticJson>,
    /// `unsat`・`theorem` が通ったときの矛盾の原因。`example` が不合格のときは、反した制約。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub core: Option<CoreJson>,
    /// `test suite for 述語` の中のテストなら、その述語の名前（Round 19）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suite: Option<String>,
    /// `assert P is … Q` のテストなら、関係と判定（Round 19）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation: Option<AssertRelationJson>,
    /// `assert P is … Q` の反例・例（インスタンス・トレース）。ほかのテストには付けない（Round 19）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<ResultBody>,
}

/// `assert P is … Q` の結果（Round 19）。
#[derive(Clone, Debug, Serialize)]
pub struct AssertRelationJson {
    /// `sufficient` / `necessary` / `consistent` / `inconsistent`。
    pub kind: &'static str,
    /// P と Q の元の書き方（ソースの文字列）。
    pub p: String,
    pub q: String,
    /// 判定。`holds`（`sufficient`・`necessary` が有界の範囲で成り立った）・`counterexample`（反例あり。`result` にある）・
    /// `consistent`（P と Q が同時に成り立つ例がある。`result` にある）・`vacuous`（P と Q が同時には成り立たない。空振り。`core` が原因）・
    /// `inconsistent`（P と Q が同時には成り立たない）・`unknown`（決着しなかった）。
    pub verdict: &'static str,
    /// `counterexample` のとき、どちらの性質が破れたか（`sufficient` なら Q、`necessary` なら P）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<&'static str>,
    /// P だけで成り立つ解があるか。空振りの診断に使う（`vacuous` と、`holds` の前提側のとき。調べなかったら省く）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p_satisfiable: Option<bool>,
    /// Q だけで成り立つ解があるか。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q_satisfiable: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TestsJson {
    pub schema_version: &'static str,
    pub tests: Vec<TestEntryJson>,
    /// `test suite` ごとのまとめ（`test suite` がなければ空で、出さない。Round 19）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub suites: Vec<SuiteJson>,
}

/// `test suite for 述語` 1 つ分のまとめ（Round 19）。
#[derive(Clone, Debug, Serialize)]
pub struct SuiteJson {
    pub pred: String,
    pub pass: usize,
    pub fail: usize,
    pub skipped: usize,
    /// 入っているテスト・example の名前（書いた順）。
    pub tests: Vec<String>,
}

/// テストの結果を `suite` ごとにまとめる（書いた順に出会った述語から）。
pub fn summarize_suites(entries: &[TestEntryJson]) -> Vec<SuiteJson> {
    let mut out: Vec<SuiteJson> = Vec::new();
    for e in entries {
        let Some(name) = &e.suite else { continue };
        let i = match out.iter().position(|s| &s.pred == name) {
            Some(i) => i,
            None => {
                out.push(SuiteJson {
                    pred: name.clone(),
                    pass: 0,
                    fail: 0,
                    skipped: 0,
                    tests: Vec::new(),
                });
                out.len() - 1
            }
        };
        let s = &mut out[i];
        match e.outcome {
            TestOutcome::Pass => s.pass += 1,
            TestOutcome::Fail => s.fail += 1,
            TestOutcome::Skipped => s.skipped += 1,
        }
        s.tests.push(e.name.clone());
    }
    out
}

/// ソースの `span` の文字列（空白の連続は 1 つにつめる）。
fn source_text(src: &SourceInfo<'_>, span: Span) -> String {
    let t = src.text.get(span.start..span.end).unwrap_or("");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn assert_relation_json(
    p: &Prepared<'_>,
    r: &crate::model::RelationInfo,
    outcome: TestOutcome,
    status: Status,
    src: &SourceInfo<'_>,
) -> AssertRelationJson {
    use crate::model::Relation;
    let kind = match r.kind {
        Relation::Sufficient => "sufficient",
        Relation::Necessary => "necessary",
        Relation::Consistent => "consistent",
        Relation::Inconsistent => "inconsistent",
    };
    let (verdict, failed) = match (r.kind, outcome) {
        (_, TestOutcome::Skipped) => ("unknown", None),
        (Relation::Sufficient, TestOutcome::Pass) | (Relation::Necessary, TestOutcome::Pass) => {
            ("holds", None)
        }
        (Relation::Sufficient, TestOutcome::Fail) => ("counterexample", Some("q")),
        (Relation::Necessary, TestOutcome::Fail) => ("counterexample", Some("p")),
        (Relation::Consistent, TestOutcome::Pass) => ("consistent", None),
        (Relation::Consistent, TestOutcome::Fail) => ("vacuous", None),
        (Relation::Inconsistent, TestOutcome::Pass) => ("inconsistent", None),
        (Relation::Inconsistent, TestOutcome::Fail) => ("consistent", None),
    };
    let _ = (p, status);
    AssertRelationJson {
        kind,
        p: source_text(src, r.p_span),
        q: source_text(src, r.q_span),
        verdict,
        failed,
        p_satisfiable: None,
        q_satisfiable: None,
    }
}

/// `test` と `example` を全部実行して、結果を並べる（`model.tests` の順、次に `model.examples`）。
///
/// 性質の関係のテスト（`assert P is … Q`）は、空振りを診断する（`consistent` が通らなかったとき P だけ・Q だけが成り立つか、
/// `sufficient` が通ったとき P が成り立つか、`necessary` が通ったとき Q が成り立つか。成り立たなければ警告 E0352）。
pub fn run_all_tests<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
) -> Vec<TestEntryJson> {
    let mut entries = Vec::new();
    visit_tests::<B>(model, src, true, &mut |_, e, _| {
        entries.push(e);
        true
    });
    entries
}

/// `test` と `example` を 1 件ずつ実行し、結果（と、あれば反例・例の本体）を `f` に渡す（Round 26。参照の仕様に対するテストが使う）。
///
/// `f` の引数は、`model.tests` の順に続けて `model.examples` の順に数えた番号・結果・反例か例（インスタンスかトレースがあるときだけ）。
/// `f` が `false` を返したら、そこで止める。`diagnose` が `false` なら、性質の関係のテストの空振りの診断（追加の求解）を省く。
pub fn visit_tests<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    diagnose: bool,
    f: &mut dyn FnMut(usize, TestEntryJson, Option<ResultBody>) -> bool,
) {
    for i in 0..model.tests.len() {
        let Some(prepared) = crate::run::prepare_test(model, i) else {
            continue;
        };
        uso800_sat::restart_time_limit();
        let outcome = prepared.solve(&mut B::default());
        let (mut e, w) = build_test_entry_w(&prepared, &outcome, src);
        if diagnose {
            diagnose_relation::<B>(model, i, &mut e, src);
        }
        if !f(i, e, w) {
            return;
        }
    }
    for j in 0..model.examples.len() {
        let Some(prepared) = crate::run::prepare_example(model, j) else {
            continue;
        };
        uso800_sat::restart_time_limit();
        let outcome = prepared.solve(&mut B::default());
        let (e, w) = build_test_entry_w(&prepared, &outcome, src);
        if !f(model.tests.len() + j, e, w) {
            return;
        }
    }
}

/// 「反例なし」の `check` の前提（`P implies Q` の `P`）が、同じスコープで成り立つかを調べ、
/// 一度も成り立たなければ警告 `E0353` と `vacuity` を付ける（Round 31）。調べられない形・状況は、理由つきで `checked: false`。
/// `P implies Q` の形でない表明では、何もしない。
pub fn diagnose_check_vacuity<B: SatBackend + Default>(
    model: &Model,
    index: usize,
    r: &mut ResultJson,
    src: &SourceInfo<'_>,
) {
    if r.status != Status::Ok
        || r.command.kind != "check"
        || r.vacuity.is_some()
        || r.diagnostics.iter().any(|d| d.code == codes::VACUOUS_CHECK)
    {
        return;
    }
    let Some(probe) = crate::run::antecedent_probe(model, index) else {
        return;
    };
    let text = src
        .text
        .get(probe.span.start..probe.span.end)
        .unwrap_or("")
        .trim()
        .to_string();
    let skipped = |ja: &str, en: &str| VacuityJson {
        checked: false,
        vacuous: false,
        antecedent: text.clone(),
        reason: ja.to_string(),
        reason_en: en.to_string(),
        only_when_empty: Vec::new(),
    };
    if probe.unbounded {
        r.vacuity = Some(skipped(
            "無界の検査（`unbounded steps`）では、前提が成り立つトレースがあるかは調べません",
            "the antecedent is not probed for an `unbounded steps` check",
        ));
        return;
    }
    let Some(p) = crate::run::prepare_antecedent(model, index, &probe.body) else {
        return;
    };
    match p.solve(&mut B::default()).kind {
        OutcomeKind::Sat(_) => {
            // 前提に出てくる sig を 1 つずつ「空でない」に限って、成り立たなくなるものを探す（Round 33）
            let mut only_empty: Vec<String> = Vec::new();
            for (sid, sig_expr) in crate::run::antecedent_sigs(model, &probe.body, 6) {
                let some = TExpr::new(
                    TExprKind::Mult {
                        mult: uso800_syntax::ast::Mult::Some,
                        e: Box::new(sig_expr),
                    },
                    Sort::Bool,
                    probe.span,
                );
                let both = TExpr::new(
                    TExprKind::And(vec![probe.body.clone(), some]),
                    Sort::Bool,
                    probe.span,
                );
                let Some(q) = crate::run::prepare_antecedent(model, index, &both) else {
                    continue;
                };
                if matches!(q.solve(&mut B::default()).kind, OutcomeKind::Unsat) {
                    only_empty.push(model.sig(sid).name.clone());
                }
            }
            if !only_empty.is_empty() {
                let names = only_empty.join("・");
                let (ja, en) = (
                    format!(
                        "前提「{text}」は、sig「{names}」が空のときだけ成り立ちます（「{names}」に原子が 1 つでもあると偽）。`P implies Q` は前提が偽なら常に真なので、原子がある実行について、この check は何も調べていません（前提の書き方を見直してください）"
                    ),
                    format!(
                        "the antecedent `{text}` holds only when the sig(s) {names} are empty (it is false as soon as there is an atom), so for any run with such atoms `P implies Q` is trivially true and this check examines nothing there (revisit the antecedent)"
                    ),
                );
                r.vacuity = Some(VacuityJson {
                    checked: true,
                    vacuous: false,
                    antecedent: text.clone(),
                    reason: ja.clone(),
                    reason_en: en.clone(),
                    only_when_empty: only_empty,
                });
                let index_ = LineIndex::new(src.text);
                r.diagnostics.insert(
                    0,
                    Diagnostic::warning(codes::VACUOUS_ANTECEDENT_EMPTY, probe.span, ja, en)
                        .to_json(&index_, src.file),
                );
            }
        }
        OutcomeKind::Unsat => {
            let (ja, en) = (
                format!(
                    "前提「{text}」が成り立つインスタンスが、同じスコープに 1 つもありません。`P implies Q` は前提が偽なら常に真なので、この check は何も調べていません（前提の書き方かスコープを見直してください）"
                ),
                format!(
                    "no instance in this scope satisfies the antecedent `{text}`, so `P implies Q` is trivially true and this check examines nothing (revisit the antecedent or the scope)"
                ),
            );
            r.vacuity = Some(VacuityJson {
                checked: true,
                vacuous: true,
                antecedent: text.clone(),
                reason: ja.clone(),
                reason_en: en.clone(),
                only_when_empty: Vec::new(),
            });
            let index_ = LineIndex::new(src.text);
            r.diagnostics.insert(
                0,
                Diagnostic::warning(codes::VACUOUS_ANTECEDENT, probe.span, ja, en)
                    .to_json(&index_, src.file),
            );
        }
        _ => {
            r.vacuity = Some(skipped(
                "前提が成り立つかを調べきれませんでした（時間の上限など）",
                "could not decide whether the antecedent is satisfiable (e.g. time limit)",
            ));
        }
    }
}

/// 警告 E0333 の確認の求解 1 回に許す、衝突の数の上限（Round 45。決定的な上限）。
/// 時間でなく衝突の数で打ち切るので、同じ入力なら機械の速さにかかわらず、同じ警告が出る（出ない）。
pub const OVERFLOW_RECHECK_MAX_CONFLICTS: u64 = 5_000;

/// 警告 E0333 の確認をするかどうかの、もとの検査の大きさの上限（節の数）。これを超える検査は、確認しない（Round 45。決定的な上限）。
/// 幅を上げると式の大きさは増える（`mul` は幅の 2 乗）ので、もとの検査が大きいと、確認だけで長くかかる。
pub const OVERFLOW_RECHECK_MAX_CLAUSES: usize = 400_000;

/// コマンドが使う整数のリテラルのどれかが、整数の幅（`bits`）に入らないか（Round 78。B61）。
fn literal_outside_width(model: &Model, index: usize, bits: i64) -> bool {
    let Some((lo, hi)) = crate::run::command_literal_range(model, index) else {
        return false;
    };
    let bits = bits.clamp(1, 62);
    let max = (1i64 << (bits - 1)) - 1;
    let min = -(1i64 << (bits - 1));
    lo < min || hi > max
}

/// 「反例なし」の `check` が、桁あふれするインスタンスを数えない（`overflow = reject`）せいで反例を見落としていないかを調べ、
/// 見落としているかもしれなければ警告 `E0333` を付ける（Round 44。bugs.md の O5。意味は変えない。確認の求解を足すだけ）。
///
/// 整数の演算（`plus`・`minus`・`mul`・`sum`）か、その幅に入らない整数のリテラル（Round 78。B61）を使う `check` が「反例なし」のときだけ、幅を 1 つずつ上げて
/// （`bits` の 2 つ先まで。どれも桁あふれは数えないまま）同じコマンドを解き直す。反例が出る最小の幅を、警告に書く。
/// 確認の上限は決定的（Round 45）: もとの検査の節の数が [`OVERFLOW_RECHECK_MAX_CLAUSES`] を超えたら確認しない。
/// 確認の求解 1 回は [`OVERFLOW_RECHECK_MAX_CONFLICTS`] 回の衝突までで、決着しなければ何も言わない
/// （利用者の `--timeout` は、外側の上限としてそのまま効く）。
/// 巻き戻す意味（`overflow = wrap`）で解き直す方法は使わない（`plus[a, b] <= 7` のように、桁あふれそのものが反例の
/// ときに見えないため）。幅を上げると変わるのは桁あふれだけではない（`all i: Int | …` の `Int` も広がる）ので、文面は断定しない。
pub fn diagnose_check_overflow<B: SatBackend + Default>(
    model: &Model,
    index: usize,
    r: &mut ResultJson,
    src: &SourceInfo<'_>,
) {
    if r.status != Status::Ok
        || r.command.kind != "check"
        || model.options.overflow != OverflowMode::Reject
        || !(crate::run::command_uses_arith(model, index)
            || literal_outside_width(model, index, r.bounds.bits))
    {
        return;
    }
    if r.stats.clauses > OVERFLOW_RECHECK_MAX_CLAUSES {
        return;
    }
    // 利用者の `--timeout` が尽きていたら、確認しない
    if let Some(d) = uso800_sat::active_deadline()
        && d <= std::time::Instant::now()
    {
        return;
    }
    let bits = r.bounds.bits;
    let mut found: Option<i64> = None;
    // 幅を上げた回路が上限（E0901）に当たって、確認そのものができなかった幅（Round 62）
    let mut blocked: Option<i64> = None;
    for w in bits + 1..=bits + 2 {
        let mut up = model.clone();
        up.commands[index].scope.bits = Some(w);
        let Some(q) = crate::run::prepare_command(&up, index) else {
            return;
        };
        let _limit = uso800_sat::set_conflict_limit(Some(OVERFLOW_RECHECK_MAX_CONFLICTS));
        match q.solve(&mut B::default()).kind {
            OutcomeKind::Sat(_) => {
                found = Some(w);
                break;
            }
            OutcomeKind::Unsat => {}
            // 回路の大きさの上限（E0901）に当たったら、確認ができなかったことを警告する（Round 62。これより広い幅も動かない）
            OutcomeKind::ResourceLimit(_) => {
                blocked = Some(w);
                break;
            }
            // 衝突の数の上限・時間切れなどで決着しなければ、何も言わない
            _ => return,
        }
    }
    let (ja, en) = if let Some(w) = found {
        (
            format!(
                "整数は {bits} bits で調べていて、整数の演算（`plus`・`minus`・`mul`・`sum`）や、幅に入らない整数のリテラルが桁あふれするインスタンスは数えていません。この「反例なし」は、桁あふれのせいで反例を見落としているかもしれません（`{w} bits` に上げると、反例が出ます）。幅を上げてください（`for … , {w} bits`）"
            ),
            format!(
                "integers use {bits} bits and solutions where an arithmetic result (`plus`, `minus`, `mul`, `sum`) or an integer literal that does not fit overflows are not counted, so this \"no counterexample\" may hide one: with `{w} bits` a counterexample exists. Raise the width (`for ..., {w} bits`)"
            ),
        )
    } else if let Some(w) = blocked {
        let atoms = 1u64 << w.clamp(0, 40);
        (
            format!(
                "整数は {bits} bits で調べていて、整数の演算（`plus`・`minus`・`mul`・`sum`）や、幅に入らない整数のリテラルが桁あふれするインスタンスは数えていません。桁あふれで反例を見落としていないかを、幅を `{w} bits` に上げて解き直して確かめようとしましたが、整数が原子を {atoms} 個占めて回路の大きさの上限（E0901）を超え、確かめられませんでした。この「反例なし」は、桁あふれのせいで反例を隠しているかもしれません。確かめるには、スコープを小さくするか、整数の演算の式（`mul` など）を、積が {bits} bits に入るように直してください"
            ),
            format!(
                "integers use {bits} bits and solutions where an arithmetic result (`plus`, `minus`, `mul`, `sum`) or an integer literal that does not fit overflows are not counted. The overflow re-check (raising the width to `{w} bits` and solving again) could not run: integers would take {atoms} atoms and exceed the circuit size limit (E0901). This \"no counterexample\" may hide a counterexample. To check, shrink the scope or rewrite the arithmetic (e.g. `mul`) so the result fits in {bits} bits"
            ),
        )
    } else {
        return;
    };
    let span = model.commands[index].span;
    let index_ = LineIndex::new(src.text);
    r.diagnostics.insert(
        0,
        Diagnostic::warning(codes::ARITH_OVERFLOW_HIDES, span, ja, en).to_json(&index_, src.file),
    );
}

/// 片方だけが成り立つ解があるか（決着しなければ `None`）。
fn side_satisfiable<B: SatBackend + Default>(
    model: &Model,
    i: usize,
    p_side: bool,
) -> Option<bool> {
    let p = crate::run::prepare_relation_side(model, i, p_side)?;
    match p.solve(&mut B::default()).kind {
        OutcomeKind::Sat(_) => Some(true),
        OutcomeKind::Unsat => Some(false),
        _ => None,
    }
}

fn diagnose_relation<B: SatBackend + Default>(
    model: &Model,
    i: usize,
    e: &mut TestEntryJson,
    src: &SourceInfo<'_>,
) {
    use codes::RELATION_VACUOUS;
    let Some(r) = &mut e.relation else { return };
    let span = model.tests[i].span;
    let (p, q) = (r.p.clone(), r.q.clone());
    let warn = |side: &str, text: &str, what_ja: &str, what_en: &str| {
        Diagnostic::warning(
            RELATION_VACUOUS,
            span,
            format!("{side}「{text}」だけでも成り立つインスタンスがありません。{what_ja}"),
            format!("no solution satisfies `{text}` ({side}) even on its own. {what_en}"),
        )
    };
    let mut extra: Vec<Diagnostic> = Vec::new();
    match (r.kind, r.verdict) {
        ("consistent", "vacuous") => {
            r.p_satisfiable = side_satisfiable::<B>(model, i, true);
            r.q_satisfiable = side_satisfiable::<B>(model, i, false);
            if r.p_satisfiable == Some(false) {
                extra.push(warn(
                    "P",
                    &p,
                    "空振りの原因は P です（前提やスコープを見直してください）",
                    "P is the cause of the vacuity",
                ));
            }
            if r.q_satisfiable == Some(false) {
                extra.push(warn(
                    "Q",
                    &q,
                    "空振りの原因は Q です（前提やスコープを見直してください）",
                    "Q is the cause of the vacuity",
                ));
            }
        }
        ("sufficient", "holds") => {
            r.p_satisfiable = side_satisfiable::<B>(model, i, true);
            if r.p_satisfiable == Some(false) {
                extra.push(warn(
                    "P",
                    &p,
                    "十分条件は P が成り立たないので自明に成り立っています（空振り）",
                    "the sufficiency holds only vacuously, because P is never true",
                ));
            }
        }
        ("necessary", "holds") => {
            r.q_satisfiable = side_satisfiable::<B>(model, i, false);
            if r.q_satisfiable == Some(false) {
                extra.push(warn(
                    "Q",
                    &q,
                    "必要条件は Q が成り立たないので自明に成り立っています（空振り）",
                    "the necessity holds only vacuously, because Q is never true",
                ));
            }
        }
        _ => {}
    }
    for d in extra {
        e.diagnostics
            .push(d.to_json(&LineIndex::new(src.text), src.file));
    }
}

pub fn expect_str(e: Expectation) -> &'static str {
    match e {
        Expectation::Sat => "sat",
        Expectation::Unsat => "unsat",
        Expectation::Theorem => "theorem",
    }
}

/// `test expect` と `example` の 1 件の結果。
///
/// `example` は、代入を境界にして解けたら `pass`、解けなければ `fail`（`core` に、どの制約に反したかを添える）。
pub fn build_test_entry(p: &Prepared<'_>, o: &Outcome, src: &SourceInfo<'_>) -> TestEntryJson {
    build_test_entry_w(p, o, src).0
}

/// `build_test_entry` に、反例・例の本体（インスタンスかトレースがあるときだけ）を添えたもの。
pub fn build_test_entry_w(
    p: &Prepared<'_>,
    o: &Outcome,
    src: &SourceInfo<'_>,
) -> (TestEntryJson, Option<ResultBody>) {
    let (expect_name, outcome) = match p.meta.kind {
        TaskKind::Test(expect) => (
            expect_str(expect),
            match test_passes(expect, &o.kind) {
                Some(true) => TestOutcome::Pass,
                Some(false) => TestOutcome::Fail,
                None => TestOutcome::Skipped,
            },
        ),
        TaskKind::Example => (
            "example",
            match &o.kind {
                OutcomeKind::Sat(_) => TestOutcome::Pass,
                OutcomeKind::Unsat => TestOutcome::Fail,
                _ => TestOutcome::Skipped,
            },
        ),
        // test・example 以外を渡されたときは skipped にする
        _ => {
            return (
                TestEntryJson {
                    name: p.meta.name.clone().unwrap_or_default(),
                    expect: "sat",
                    outcome: TestOutcome::Skipped,
                    status: status_of(p.meta.kind, &o.kind),
                    bounds: None,
                    diagnostics: Vec::new(),
                    core: None,
                    suite: None,
                    relation: None,
                    result: None,
                },
                None,
            );
        }
    };
    let full = build_result(p, o, src, "", Timing::default());
    let witness = full
        .result
        .as_ref()
        .filter(|b| b.instance.is_some() || b.trace.is_some())
        .cloned();
    let relation = p
        .meta
        .relation
        .as_ref()
        .map(|r| assert_relation_json(p, r, outcome, full.status, src));
    // 性質の関係のテストには、反例・例のインスタンスも付ける
    let (core, result) = if relation.is_some() {
        let core = full.result.as_ref().and_then(|b| b.core.clone());
        (
            core,
            full.result
                .filter(|b| b.instance.is_some() || b.trace.is_some()),
        )
    } else {
        (full.result.and_then(|b| b.core), None)
    };
    (
        TestEntryJson {
            name: p.meta.name.clone().unwrap_or_default(),
            expect: expect_name,
            outcome,
            status: full.status,
            bounds: Some(full.bounds),
            diagnostics: full.diagnostics,
            core,
            suite: p.meta.suite.clone(),
            relation,
            result,
        },
        witness,
    )
}

/// `example` を実行せずに skipped として報告する（いまは使っていない。`prepare_example` で実行できる）。
pub fn skipped_example(name: &str) -> TestEntryJson {
    TestEntryJson {
        name: name.to_string(),
        expect: "example",
        outcome: TestOutcome::Skipped,
        status: Status::Unsupported,
        bounds: None,
        diagnostics: Vec::new(),
        core: None,
        suite: None,
        relation: None,
        result: None,
    }
}

/// 原子の id → 表示名の辞書（CLI の表示用）。`inst` で名前をつけた原子は、その名前で出す（`label` は `S0` などのまま。JSON の `label` は変えない。Round 33）。
/// 名前が、ほかの原子の表示名とぶつかるときは、`label` のまま。
pub fn label_map(inst: &InstanceJson) -> BTreeMap<String, String> {
    display_labels(&inst.atoms)
        .into_iter()
        .zip(&inst.atoms)
        .map(|(shown, a)| (a.id.clone(), shown))
        .collect()
}

/// 原子ごとの表示名（`atoms` と同じ順）。`inst_name` があればそれ、ぶつかるときは `label`。
pub fn display_labels(atoms: &[AtomJson]) -> Vec<String> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for a in atoms {
        *count
            .entry(a.inst_name.as_deref().unwrap_or(&a.label))
            .or_default() += 1;
    }
    atoms
        .iter()
        .map(|a| match a.inst_name.as_deref() {
            Some(n)
                if count.get(n) == Some(&1)
                    && !atoms.iter().any(|b| b.inst_name.is_none() && b.label == n) =>
            {
                n.to_string()
            }
            _ => a.label.clone(),
        })
        .collect()
}

// ---- 名前の並べ替え（`--permute-labels`。Round 35） ----

/// 結果の `label_permutations` の 1 件。原子の `id`（と関係のタプル）は変えずに、`label` だけを同じ sig の中で入れ替えた版。
#[derive(Clone, Debug, Serialize)]
pub struct LabelPermutationJson {
    /// 1 から。
    pub index: usize,
    /// 原子の `id` → 新しい `label`（並べ替えた sig の原子だけ。元の `label` のままの原子も含む）。
    pub labels: OrderedMap<String>,
    /// 静的な結果（`instance`）なら、`label` を入れ替えたインスタンスそのもの。トレースの結果では省く（`labels` を `trace.static.atoms` に当てる）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<InstanceJson>,
}

/// 原子の `label` を、同じ sig の原子どうしで入れ替えた版を、決定的な順に最大 `n` 通り作る（元の並びは含まない）。
/// 1 通り目は、sig ごとに並びを逆にしたもの。2 通り目からは、通し番号を種にした擬似乱数でシャッフルする。重複は飛ばす。
/// 列挙・整数・`enum` の原子は入れ替えない（`Int` の値・`enum` の値の名前には意味があるため）。
pub fn permute_labels(atoms: &[AtomJson], n: usize) -> Vec<OrderedMap<String>> {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, a) in atoms.iter().enumerate() {
        if a.is_enum == Some(true) || a.sig == "Int" {
            continue;
        }
        match groups.iter_mut().find(|(s, _)| *s == a.sig) {
            Some((_, v)) => v.push(i),
            None => groups.push((a.sig.clone(), vec![i])),
        }
    }
    groups.retain(|(_, v)| v.len() >= 2);
    let mut out: Vec<OrderedMap<String>> = Vec::new();
    if groups.is_empty() || n == 0 {
        return out;
    }
    let mut seen: std::collections::BTreeSet<Vec<usize>> = std::collections::BTreeSet::new();
    let identity: Vec<usize> = groups.iter().flat_map(|(_, v)| v.iter().copied()).collect();
    seen.insert(identity);
    let mut k: u64 = 0;
    while out.len() < n && k < 50 * n as u64 + 50 {
        k += 1;
        let mut state = k.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x2545_F491_4F6C_DD1D;
        let mut next = || {
            // splitmix64
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        // perm[j] = j 番目の位置の原子が、もとの何番目の原子の名前を取るか
        let mut perm: Vec<usize> = Vec::new();
        let mut map: Vec<(String, String)> = Vec::new();
        for (_, v) in &groups {
            let mut order: Vec<usize> = v.clone();
            if k == 1 {
                order.reverse();
            } else {
                for i in (1..order.len()).rev() {
                    let j = (next() % (i as u64 + 1)) as usize;
                    order.swap(i, j);
                }
            }
            for (pos, &src) in v.iter().zip(&order) {
                map.push((atoms[*pos].id.clone(), atoms[src].label.clone()));
            }
            perm.extend(order);
        }
        if seen.insert(perm) {
            out.push(OrderedMap(map));
        }
    }
    out
}

impl ResultJson {
    /// `--permute-labels N`: 見つけたインスタンス（`result.instance`、なければトレースの `static`）の原子の名前を並べ替えた版を、`label_permutations` に足す。
    pub fn add_label_permutations(&mut self, n: usize) {
        let Some(body) = self.result.as_ref() else {
            return;
        };
        let atoms: &[AtomJson] = match (&body.instance, &body.trace) {
            (Some(i), _) => &i.atoms,
            (None, Some(t)) => &t.static_part.atoms,
            _ => return,
        };
        let perms = permute_labels(atoms, n);
        let inst = body.instance.clone();
        self.label_permutations = perms
            .into_iter()
            .enumerate()
            .map(|(k, labels)| {
                let instance = inst.as_ref().map(|i| {
                    let mut c = i.clone();
                    for a in &mut c.atoms {
                        if let Some((_, l)) = labels.0.iter().find(|(id, _)| *id == a.id) {
                            a.label = l.clone();
                        }
                    }
                    c
                });
                LabelPermutationJson {
                    index: k + 1,
                    labels,
                    instance,
                }
            })
            .collect();
    }
}
