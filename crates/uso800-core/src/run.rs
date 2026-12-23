//! コマンド 1 つを「翻訳 → 求解 → 自己検査」で実行する。
//!
//! 呼び出し側が時間を測れるよう、段階を分けてある（core は `std::time` もファイルも使わない）。
//!
//! ```text
//! let prepared = prepare_command(&model, index)?;   // 翻訳（translate_ms）
//! let outcome = prepared.solve(&mut backend);           // CNF・求解・復元・自己検査（solve_ms）
//! let json = build_result(&prepared, &outcome, &source, solver_name, timing);
//! ```
//!
//! `solve` は SAT の結果を得るたびに、復元した解を評価器（`eval`）で検査する。
//! 不変条件・構造の制約・性質のどれかが解の上で成り立たなければ、`OutcomeKind::Internal` を返す
//! （翻訳器か CNF のバグを意味する。テストでは決して起きないことを確かめる）。
//!
//! 時相（`var`・`action`・`init`・`always` など）を使うコマンドは、`steps` 個の状態のラッソとして翻訳する
//! （`translate::Translator::lasso`）。`steps` を書かなければ [`DEFAULT_STEPS`]。
//!
//! - `check` / `run` は、まず `steps` 個の状態で解く。解が見つかったら、1 からの短い長さを小さい順に試し、
//!   最初に見つかったいちばん短いトレースを報告する。`steps` で解がなければ、ほかの長さは試さない
//!   （[暫定] 長さ `steps` の固定長は、`steps` 以下のラッソを表せるとみなす）。
//! - `check deadlock` は、有限の道 `s0..sk`（`k < steps`）を `k` の小さい順に探す。
//! - `unbounded steps`（Round 17）は、トレースの長さに上限を置かない安全性の検査（k-帰納法。`solve_unbounded`）。

use std::collections::{BTreeSet, HashMap, HashSet};

use uso800_sat::{ClauseRecorder, Cnf, Lit, SatBackend, SatResult};
use uso800_syntax::Span;

use crate::bounds::{self, Bounds, MAX_CELLS};
use crate::circuit::{Circuit, Gate};
use crate::cnf::CnfEncoder;
use crate::eval::{Evaluator, RelVal, Want, disj_ok};
use crate::example::{self, ExamplePlan};
use crate::instance::Instance;
use crate::matrix::BoolMatrix;
use crate::model::*;
use crate::symmetry;
use crate::trace::{InductivePhase, Step, Trace};
use crate::translate::{Cons, Group, LoopMode, TransError, Translator, stray_arrow_mult};

pub mod explore;
pub mod minimize;
pub mod simulate;
pub mod stepper;
pub mod testgen;

/// `steps` を書かなかったときの状態の数（Alloy と同じ 10）。
pub const DEFAULT_STEPS: usize = 10;
/// `steps` の上限（これを超えたら `resource_limit`）。
pub const MAX_STEPS: usize = 256;
/// 無界の検査（`unbounded steps`）で、k を増やす上限の既定値。
pub const DEFAULT_UNBOUNDED_MAX_K: usize = 64;

static UNBOUNDED_MAX_K_DEFAULT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(DEFAULT_UNBOUNDED_MAX_K);

/// 無界の検査の k の上限の既定を、プロセス全体で差し替える（Round 35。ファザー専用。製品は呼ばないので、既定は 64 のまま）。
/// 活性の無界の検査（再帰の直径）は、k が状態の数に近づくと 1 回の求解が極端に重くなる。ファザーは時間でなく k で絞る。
pub fn set_default_unbounded_max_k(k: usize) {
    UNBOUNDED_MAX_K_DEFAULT.store(
        k.clamp(1, MAX_UNBOUNDED_K),
        std::sync::atomic::Ordering::Relaxed,
    );
}
/// 無界の検査の k の上限の、設定できる最大値。
pub const MAX_UNBOUNDED_K: usize = 512;

/// 対応していない理由（日本語と英語）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    pub ja: String,
    pub en: String,
}

/// 何を解くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    Check,
    Run,
    Test(Expectation),
    /// `example`（代入した具体的な解が、構造の制約と本体を満たすか。満たせば `Sat`）。
    Example,
}

/// 結果に載せるコマンドの情報。
#[derive(Clone, Debug)]
pub struct Meta {
    pub kind: TaskKind,
    /// ソース中の通し番号（`test` は `None`）。
    pub index: Option<usize>,
    /// `check` は表明の名前、`run` は名前、`test` はテストの名前。
    pub name: Option<String>,
    pub scope: ScopeSpec,
    /// コマンド（テスト）全体の位置。
    pub span: Span,
    /// `check` の性質（表明の本体・ブロック）の位置。
    pub property_span: Option<Span>,
    /// `check deadlock` か。
    pub deadlock: bool,
    /// `check inductive` か。
    pub inductive: bool,
    /// `test suite for 述語` の中のテスト・example なら、その述語の名前（Round 19）。
    pub suite: Option<String>,
    /// `assert P is … Q` から作ったテストなら、その関係（Round 19）。
    pub relation: Option<crate::model::RelationInfo>,
}

#[derive(Clone, Copy)]
enum GoalBody<'m> {
    /// 本体なしの `run`（事実だけを満たす例を探す）。
    Nothing,
    Expr(&'m TExpr),
    Pred(PredId),
}

#[derive(Clone, Copy)]
struct Goal<'m> {
    body: GoalBody<'m>,
    /// 否定を解く（`check`・`is theorem`）。
    negate: bool,
}

/// 量化子の変数の名前つきの値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skolem {
    pub var: VarId,
    pub name: String,
    pub value: RelVal,
}

#[derive(Clone, Debug)]
pub struct Solved {
    /// 構造だけの解。時相のときは状態 0 の解。
    pub instance: Instance,
    /// 時相のときのトレース。
    pub trace: Option<Box<Trace>>,
    /// `run pred` の引数の値。
    pub params: Vec<Skolem>,
    /// `check` の反例の証拠、または `run` の例の量化子の値。
    pub witness: Vec<Skolem>,
}

#[derive(Clone, Debug)]
pub enum OutcomeKind {
    Sat(Box<Solved>),
    Unsat,
    Unknown,
    Unsupported(Vec<Reason>),
    ResourceLimit(String),
    /// 自己検査の失敗など。
    Internal(String),
}

/// unsat core（矛盾の原因）。要素は制約のまとまり（`Group`）。
///
/// - `must`: どの最小の矛盾にも必ず入るまとまり（「それだけを外して他を全部仮定」すると解ける）
/// - `may`: 見つけた 1 つの最小の矛盾に入っているが、`must` ではないまとまり
/// - `minimal`: 削除による最小化をしたか（まとまりが多いと省く）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreInfo {
    pub must: Vec<Group>,
    pub may: Vec<Group>,
    pub minimal: bool,
}

impl CoreInfo {
    pub fn contains(&self, g: Group) -> bool {
        self.must.contains(&g) || self.may.contains(&g)
    }

    /// 目標（`check` なら表明の否定、`run` なら本体）が原因に入っていないか。
    /// そのとき、前提だけで矛盾しているので、どんな性質も通ってしまう（空振り）。
    pub fn premises_only(&self) -> bool {
        !self.contains(Group::Goal)
    }
}

/// 最小化をする core の大きさの上限（これを超えると解く回数が増えすぎるので省く）。
pub const MINIMIZE_LIMIT: usize = 64;

#[derive(Clone, Debug)]
pub struct Outcome {
    pub kind: OutcomeKind,
    pub vars: usize,
    pub clauses: usize,
    /// `Unsat` のときの unsat core（取れなかったときは `None`）。
    pub core: Option<CoreInfo>,
    /// `Unsat` のとき、証明書の対象になる CNF（求解ごとに 1 つ。`Prepared::set_certify(true)` のときだけ集める）。
    /// ソルバーに渡した CNF と同じ式を、記録用のバックエンドに流し込み直したもの。
    pub cnfs: Vec<Cnf>,
    /// `cnfs` と同じ長さ。各 CNF を作る直前の回路の書き出し（`cert_export`。変換の検算の入力）。
    pub circuits: Vec<String>,
    /// 無界の検査（`unbounded steps`）の決着（Round 17）。ほかのコマンドは `None`。
    pub unbounded: Option<UnboundedInfo>,
    /// 最小化・最大化（`minimize`・`maximize`）の結果（Round 26）。目的のないコマンドは `None`。
    pub minimized: Option<minimize::MinimizedInfo>,
}

/// 無界の検査の決着。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnboundedVerdict {
    /// どんな長さのトレースでも成り立つ（`k`: base が長さ `k` まで、step が長さ `k + 1` の単純な道で決着した）。
    Holds { k: usize },
    /// 反例があった（`k`: 反例のトレースの状態の数。いちばん短い）。
    Violated { k: usize },
    /// `max_k` までで決着しなかった（長さ `max_k` までのトレースでは反例なし）。
    Undecided,
}

/// 無界の検査の方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnboundedMethod {
    /// 安全性（`always P`）: k-帰納法（Round 17）。
    KInduction,
    /// 活性（`always eventually P` など。Round 20）: 輪つきの有界の検査（base）と、初期状態から始まる単純な道の長さ
    /// （再帰の直径。Biere・Cimatti・Clarke・Zhu 1999、Kroening・Strichman 2003）で打ち切る。
    RecurrenceDiameter,
    /// 活性（Round 25。`--liveness k-liveness`）: 輪つきの有界の検査（base。反例はここから）に加えて、
    /// 受理の回数の上限を増やしながら、安全性の k-帰納法で「上限を超えない」ことを示す（Claessen・Sörensson 2012）。
    KLiveness,
}

/// 活性の無界の検査で使う方式（Round 25。既定は `Auto`。Round 45 で `RecurrenceDiameter` から変えた）。安全性には関係しない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum UnboundedLiveness {
    /// 再帰の直径による打ち切り（Round 20）。
    RecurrenceDiameter,
    /// k-liveness（Round 25）。成り立つことの決着にだけ追加で使う（反例は、いつもの輪つきの base から）。
    KLiveness,
    /// 自動（Round 35。`--liveness auto`。Round 45 から既定）。まず k-liveness（k は [`AUTO_KLIVENESS_MAX_K`] まで）、決着しなければ再帰の直径。
    #[default]
    Auto,
}

impl UnboundedLiveness {
    /// CLI の `--liveness` の値から。
    pub fn parse(s: &str) -> Option<UnboundedLiveness> {
        match s {
            "recurrence-diameter" => Some(UnboundedLiveness::RecurrenceDiameter),
            "k-liveness" => Some(UnboundedLiveness::KLiveness),
            "auto" => Some(UnboundedLiveness::Auto),
            _ => None,
        }
    }
}

impl UnboundedMethod {
    /// 結果 JSON の `result.unbounded.method`。
    pub fn as_str(self) -> &'static str {
        match self {
            UnboundedMethod::KInduction => "k-induction",
            UnboundedMethod::RecurrenceDiameter => "recurrence-diameter",
            UnboundedMethod::KLiveness => "k-liveness",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnboundedInfo {
    pub method: UnboundedMethod,
    pub verdict: UnboundedVerdict,
    /// k を増やした上限。
    pub max_k: usize,
    /// 前提（構造・`invariant`・`init`）だけで矛盾している（初期状態がないので、`Holds` は空振り）。
    pub vacuous: bool,
    /// k-liveness で `Holds` に決着したときの詳細（Round 25）。ほかは `None`。
    pub k_liveness: Option<KLivenessProof>,
    /// `--liveness k-liveness` を頼まれた活性の検査か（`method` は、実際に決着をつけた方式）。
    pub requested_k_liveness: bool,
}

/// k-liveness が「成り立つ」を示したときの、数字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KLivenessProof {
    /// 輪（公平性の証拠を 1 周）の回数の上限 `K`（反例の条件が続く間に、輪が `K + 1` 回起きる実行がない）。
    pub rounds: usize,
    /// 帰納法の深さ（`step` の単純な道の状態の数は `depth + 1`）。
    pub depth: usize,
    /// 強い公平性の推測 `g`（強い公平性の対象ごとの「ずっと enabled が偽」か「何度も実行」）の組み合わせの数。
    /// 組み合わせごとに別々に示している（強い公平性がなければ 1）。
    pub guesses: usize,
}

/// k-liveness で、強い公平性の対象（引数の組ごと）の数の上限。推測 `g` の組み合わせ（2 の累乗）を 1 つずつ調べるため。
pub const KLIVENESS_MAX_STRONG: usize = 4;

/// `--liveness auto` の 1 段目（k-liveness）で、k を増やす上限（Round 35）。時間でなく k で打ち切る（決定的）。
/// 上限を超えて決着しない仕様は、2 段目の再帰の直径に進む。
pub const AUTO_KLIVENESS_MAX_K: usize = 8;

/// 再帰の直径で決着しなかったときの、`auto` を勧める一文（`auto` で試したあとは付けない）。
const AUTO_HINT: &str =
    "。活性なら `--liveness auto`（k-liveness を先に試す）で決着することがあります";

impl Outcome {
    /// 「これ以上ない」ことを表す、解のない結果（探索の操作が尽きたときに使う）。
    pub fn exhausted_unsat(vars: usize, clauses: usize) -> Outcome {
        Outcome::plain(OutcomeKind::Unsat, vars, clauses)
    }

    /// 時間の上限で決着がつかなかったことを表す、解のない結果（探索の最初の解を探す途中で時間切れになったときに使う）。
    pub fn timed_out(vars: usize, clauses: usize) -> Outcome {
        Outcome::plain(OutcomeKind::Unknown, vars, clauses)
    }

    fn plain(kind: OutcomeKind, vars: usize, clauses: usize) -> Outcome {
        Outcome {
            kind,
            vars,
            clauses,
            core: None,
            cnfs: Vec::new(),
            circuits: Vec::new(),
            unbounded: None,
            minimized: None,
        }
    }
}

struct Ready<'m> {
    tr: Translator<'m>,
    root: Gate,
    /// 利用者の宣言に結びつくまとまりごとの制約（セレクタ変数で包む）。`Group::Hard` は含まない。
    groups: Vec<(Group, Gate)>,
    /// まとまりを持たない制約（常に成り立たせる）。
    hard: Gate,
    params: Vec<VarId>,
    param_mats: Vec<BoolMatrix>,
    goal: Goal<'m>,
    /// 時相のときの状態の数。
    steps: Option<usize>,
    /// `check deadlock` の道か。
    deadlock: bool,
    /// `check inductive` の段階（そうでなければ `None`）。
    inductive: Option<InductivePhase>,
    /// `check inductive` の性質 `P`（`always P` の `P`）。
    prop: Option<&'m TExpr>,
    /// 目標の論理式（と証拠）を評価する状態（`check inductive` の `step` は 1。ほかは 0）。
    goal_time: usize,
    /// 対称性の除去の述語の数（`option symmetry = off` なら 0）。
    symmetry_preds: usize,
    /// `example` の代入（`example` のときだけ）。
    example: Option<ExamplePlan>,
    /// 無界の検査の step（単純な道。解けたかどうかだけを見て、解の検算・復元はしない）。
    step_only: bool,
    /// `util/ordering` の順序を番号の順に固定した翻訳か（Round 20）。
    order_fixed: bool,
}

enum State<'m> {
    Unsupported(Vec<Reason>),
    Resource(String),
    Ready(Box<Ready<'m>>),
    /// `check deadlock`（長さごとに、解くときに翻訳する）。
    Deadlock,
    /// `check inductive`（`base`、`step` の順に解く）。
    Inductive(Box<Ready<'m>>, Box<Ready<'m>>),
    /// `unbounded steps`（k を増やしながら、長さごとに翻訳して解く）。
    Unbounded(Box<UnboundedPlan<'m>>),
    /// `example` の代入が、sig の構造とそもそも両立しない（原因の sig）。解かずに「満たさない」。
    Contradiction(SigId),
}

/// 無界の検査の対象。
#[derive(Clone, Copy)]
enum UnboundedTarget<'m> {
    /// 安全性 `always P`（`P` は現在の状態だけを見る）。
    Safety(&'m TExpr),
    /// 活性（Round 20）。
    Live(Live<'m>),
}

/// 活性の表明の形（`P`・`Q` は現在の状態だけを見る式）。反例は、公平なトレースのうち「監視」の条件が輪で成り立ち続けるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LiveShape {
    /// `always eventually P`: 反例は、`not P` がずっと成り立つ（`FG not P`）。
    AlwaysEventually,
    /// `eventually P`: 反例は、最初から `not P` がずっと成り立つ（`G not P`）。
    Eventually,
    /// `always (P implies eventually Q)`: 反例は、ある `P` の時点から `not Q` がずっと成り立つ。
    Response,
    /// `eventually always P`: 反例は、`not P` が無限に何度も起きる（`GF not P`）。
    EventuallyAlways,
}

#[derive(Clone, Copy)]
struct Live<'m> {
    shape: LiveShape,
    p: &'m TExpr,
    q: Option<&'m TExpr>,
}

/// 無界の検査の計画。
struct UnboundedPlan<'m> {
    target: UnboundedTarget<'m>,
    /// 目標（表明の否定）。
    goal: Goal<'m>,
    /// 反例の検算・結果の組み立てに使う、長さ 1 の翻訳。
    probe: Ready<'m>,
    /// k を増やす上限。
    max_k: usize,
    /// 活性の方式（Round 25）。
    liveness: UnboundedLiveness,
}

/// 翻訳まで済ませたコマンド。
pub struct Prepared<'m> {
    model: &'m Model,
    pub meta: Meta,
    bounds: Option<Bounds>,
    /// 時相のコマンドの状態の数（探す上限）。静的なら `None`。
    steps: Option<usize>,
    state: State<'m>,
    /// 整数を使うコマンドか。
    uses_int: bool,
    /// スコープの上限の数だと `#X` が整数の幅を超えて桁あふれしうる式（警告 E0332。Round 37）。
    card_overflow: Vec<CardOverflow>,
    /// 充足不能の求解で、証明書用の CNF を集めるか。
    certify: bool,
    /// `minimize`・`maximize`（最小の反例・例。Round 26）。
    objective: Option<Objective>,
}

/// 評価器から見た 1 つの割り当ての判定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub ok: bool,
    pub reason: String,
}

impl Verdict {
    fn pass() -> Verdict {
        Verdict {
            ok: true,
            reason: String::new(),
        }
    }

    fn fail(reason: String) -> Verdict {
        Verdict { ok: false, reason }
    }
}

// ---- 使っている機能の走査 ----

/// `#X` の値が、スコープの上限のままだと整数の幅で表せない式（Round 37）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardOverflow {
    /// 数える集合（sig の名前。`+` でつないだものも）。
    pub what: String,
    /// 取りうる最大の数（スコープの上限）。
    pub max_count: usize,
}

/// 集合の式の要素の数の上限（sig・`+`・`&`・`-` だけ。ほかは分からないので `None`）。
fn card_upper(model: &Model, b: &Bounds, e: &TExpr) -> Option<(String, usize)> {
    match &e.kind {
        TExprKind::Sig(id) => {
            let roots = model.roots_of(*id);
            let pool: usize = roots
                .iter()
                .map(|r| b.universe.pool[r.index()].1)
                .fold(0usize, |a, c| a.saturating_add(c));
            let n = b.sigs[id.index()].max.map_or(pool, |m| m.min(pool));
            Some((model.sig(*id).name.clone(), n))
        }
        TExprKind::Union(l, r) => {
            let (ln, lc) = card_upper(model, b, l)?;
            let (rn, rc) = card_upper(model, b, r)?;
            Some((format!("{ln} + {rn}"), lc.saturating_add(rc)))
        }
        TExprKind::Inter(l, r) => {
            let (ln, lc) = card_upper(model, b, l)?;
            let (rn, rc) = card_upper(model, b, r)?;
            Some((format!("{ln} & {rn}"), lc.min(rc)))
        }
        TExprKind::Diff(l, r) => {
            let (ln, lc) = card_upper(model, b, l)?;
            let (rn, _) = card_upper(model, b, r)?;
            Some((format!("{ln} - {rn}"), lc))
        }
        _ => None,
    }
}

fn card_overflows(model: &Model, roots: &[&TExpr], b: &Bounds) -> Vec<CardOverflow> {
    let max_int = (1usize << (b.bits.max(1) - 1)) - 1;
    let mut out: Vec<CardOverflow> = Vec::new();
    for e in roots {
        e.walk(&mut |n| {
            if let TExprKind::Card(inner) = &n.kind
                && let Some((what, c)) = card_upper(model, b, inner)
            {
                let o = CardOverflow { what, max_count: c };
                if c > max_int && !out.contains(&o) {
                    out.push(o);
                }
            }
        });
    }
    out
}

struct Scan<'m> {
    reasons: Vec<Reason>,
    /// 到達できるすべての式（事実・フィールドの型・目標・操作・呼ばれる述語と関数の本体）。
    roots: Vec<&'m TExpr>,
    /// 時相の翻訳が必要か。
    temporal: bool,
    /// 整数を使うか（式・フィールドの型・呼ばれる述語と関数に整数がある）。
    uses_int: bool,
    /// 宇宙に整数の原子が要るか（`Int` の集合・整数の列を持つ関係、整数を集合として使う式がある）。
    int_atoms: bool,
    /// 文字列（リテラル・`String`）を使うか。使うなら、宇宙に文字列の原子を足す。
    strings: bool,
    /// 桁あふれしうる整数の演算（`plus`・`minus`・`mul`・`sum`）を使うか（警告 E0333 の確認の対象。Round 44）。
    arith: bool,
    /// 到達できる整数のリテラルの最小と最大（なければ `None`）。幅に入らないリテラルも、E0333 の確認の対象にする（Round 78。B61）。
    lit_range: Option<(i64, i64)>,
}

fn scan<'m>(
    model: &'m Model,
    goal: Option<&Goal<'m>>,
    deadlock: bool,
    is_example: bool,
    objective: Option<&'m Objective>,
) -> Scan<'m> {
    let mut reasons: Vec<Reason> = Vec::new();
    let mut roots: Vec<&'m TExpr> = Vec::new();
    let mut pending: Vec<&'m TExpr> = Vec::new();
    for f in &model.facts {
        pending.push(&f.body);
    }
    for a in &model.actions {
        pending.push(&a.body);
        for &v in &a.params {
            if let Some(d) = &model.var(v).domain {
                pending.push(d);
            }
        }
    }
    for fd in &model.fields {
        pending.push(&fd.ty);
    }
    if let Some(g) = goal {
        match g.body {
            GoalBody::Expr(e) => pending.push(e),
            GoalBody::Pred(p) => pending.push(&model.pred(p).body),
            GoalBody::Nothing => {}
        }
        if let GoalBody::Pred(p) = g.body {
            for &v in &model.pred(p).params {
                if let Some(d) = &model.var(v).domain {
                    pending.push(d);
                }
            }
        }
    }
    for it in objective.iter().flat_map(|o| o.items.iter()) {
        if let ObjectiveKind::Int(e) = &it.kind {
            pending.push(e);
        }
    }
    let mut seen_pred: BTreeSet<usize> = BTreeSet::new();
    let mut seen_fun: BTreeSet<usize> = BTreeSet::new();
    let mut feats = Features::default();
    let mut atom = false;
    let mut nested_arrow = false;
    let mut int_atoms = false;
    while let Some(e) = pending.pop() {
        roots.push(e);
        feats = feats.merge(model.features_of(e));
        e.walk(&mut |n| match &n.kind {
            TExprKind::Atom(_) => atom = true,
            TExprKind::CallPred { pred, .. } => {
                if seen_pred.insert(pred.index()) {
                    pending.push(&model.pred(*pred).body);
                    for &v in &model.pred(*pred).params {
                        if let Some(d) = &model.var(v).domain {
                            pending.push(d);
                        }
                    }
                }
            }
            TExprKind::CallFun { fun, .. } if seen_fun.insert(fun.index()) => {
                pending.push(&model.fun(*fun).body);
            }
            _ => {}
        });
        e.walk(&mut |n| match &n.kind {
            TExprKind::IntSet | TExprKind::SeqInts => int_atoms = true,
            TExprKind::CallPred { args, .. } if args.iter().any(|a| a.sort == Sort::Int) => {
                int_atoms = true;
            }
            TExprKind::CallFun { fun, args } => {
                if args.iter().any(|a| a.sort == Sort::Int)
                    || model.fun(*fun).body.sort == Sort::Int
                {
                    int_atoms = true;
                }
            }
            // 整数と集合の比較は、整数をその値の原子にして比べる
            TExprKind::Compare {
                op: CmpOp::In | CmpOp::Eq | CmpOp::Neq,
                lhs,
                rhs,
            } if (lhs.sort == Sort::Int) != (rhs.sort == Sort::Int) => int_atoms = true,
            _ => {}
        });
    }
    // 矢印の多重度は、`->` と `+` だけでつないだ鎖（入れ子も）の中に限る。`&` `-` などの中の多重度は効かせられない
    for fd in &model.fields {
        if stray_arrow_mult(&fd.ty) {
            nested_arrow = true;
        }
    }
    let temporal_model = model.sigs.iter().any(|s| s.is_var)
        || model.fields.iter().any(|f| f.is_var)
        || !model.actions.is_empty()
        || model.facts.iter().any(|f| f.kind == FactKind::Init);
    if atom && !is_example {
        reasons.push(Reason {
            ja: "atom リテラル（`` `A0 ``）は example の中でだけ使えます".into(),
            en: "atom literals (`` `A0 ``) can only be used inside `example`".into(),
        });
    }
    if nested_arrow {
        reasons.push(Reason {
            ja: "`&` `-` などの中にある矢印の多重度は使えません（`A one -> B` や `A one -> B + C -> lone D` のように、型を `->` と `+` だけでつないで書いてください）"
                .into(),
            en: "arrow multiplicities inside `&`, `-` and other operators are not supported; write the type with `->` and `+` only"
                .into(),
        });
    }
    let mut arith = false;
    let mut lit_range: Option<(i64, i64)> = None;
    for e in &roots {
        e.walk(&mut |n| match &n.kind {
            TExprKind::Int(v) => {
                lit_range = Some(lit_range.map_or((*v, *v), |(lo, hi)| (lo.min(*v), hi.max(*v))));
            }
            TExprKind::IntOp {
                op: IntOpKind::Plus | IntOpKind::Minus | IntOpKind::Mul,
                ..
            }
            | TExprKind::Quant {
                quant: Quant::Sum, ..
            } => arith = true,

            _ => {}
        });
    }
    Scan {
        reasons,
        roots,
        arith,
        lit_range,
        temporal: feats.temporal || temporal_model || deadlock,
        uses_int: feats.integer,
        int_atoms,
        strings: feats.string,
    }
}

// ---- 準備 ----

fn trans_error(e: TransError) -> OutcomeKind {
    match e {
        TransError::Unsupported(s) => OutcomeKind::Unsupported(vec![Reason {
            ja: format!("未対応の式があります: {s}"),
            en: format!("unsupported expression: {s}"),
        }]),
        TransError::Resource(s) => OutcomeKind::ResourceLimit(s),
        TransError::Internal(s) => OutcomeKind::ResourceLimit(format!("内部エラー（翻訳）: {s}")),
    }
}

fn prepare_goal<'m>(
    model: &'m Model,
    meta: Meta,
    goal: Option<Goal<'m>>,
    deadlock: bool,
    example: Option<&'m ExampleDef>,
) -> Prepared<'m> {
    prepare_goal_obj(model, meta, goal, deadlock, example, None)
}

/// `prepare_goal` の、目的（`minimize`・`maximize`）を付けられる版。
fn prepare_goal_obj<'m>(
    model: &'m Model,
    mut meta: Meta,
    goal: Option<Goal<'m>>,
    deadlock: bool,
    example: Option<&'m ExampleDef>,
    objective: Option<&'m Objective>,
) -> Prepared<'m> {
    let sc = scan(model, goal.as_ref(), deadlock, example.is_some(), objective);
    if let Some(ex) = example {
        meta.scope = example::scope_for(model, ex);
    }
    // `example` が調べるのは状態 0 だけ（1 状態の世界）
    // `check inductive` は 1 状態・2 状態の問題を別々に解く（`steps` は使わない）
    let unbounded = meta.scope.unbounded_steps;
    let steps = (sc.temporal && !meta.inductive && !unbounded).then(|| {
        if example.is_some() {
            return 1;
        }
        meta.scope.steps.map_or(DEFAULT_STEPS, |s| {
            usize::try_from(s.max(1)).unwrap_or(MAX_STEPS + 1)
        })
    });
    let uses_int = sc.uses_int;
    let roots_ref = &sc.roots;
    let done = |state: State<'m>, bounds: Option<Bounds>, meta: Meta| Prepared {
        model,
        meta,
        card_overflow: bounds
            .as_ref()
            .map_or_else(Vec::new, |b| card_overflows(model, roots_ref, b)),
        bounds,
        steps,
        state,
        uses_int,
        certify: false,
        objective: objective.cloned(),
    };
    if !sc.reasons.is_empty() {
        return done(State::Unsupported(sc.reasons), None, meta);
    }
    if objective.is_some() && (unbounded || meta.inductive || deadlock) {
        return done(State::Unsupported(vec![objective_blocker()]), None, meta);
    }
    if meta.scope.inst.is_some() && (unbounded || meta.inductive) {
        return done(State::Unsupported(vec![inst_blocker()]), None, meta);
    }
    if steps.is_some_and(|s| s > MAX_STEPS) {
        let msg = format!("steps が上限（{MAX_STEPS}）を超えます。小さくしてください");
        return done(State::Resource(msg), None, meta);
    }
    let literals = if sc.strings {
        Model::string_literals_in(&sc.roots)
    } else {
        Vec::new()
    };
    let bounds = match bounds::resolve_with(model, &meta.scope, sc.int_atoms, &literals) {
        Ok(b) => b,
        Err(e) => return done(State::Resource(e.0), None, meta),
    };
    // 関係の大きさ n^項数 の上限
    let n = bounds.universe.n as u64;
    let max_arity = sc
        .roots
        .iter()
        .filter_map(|e| e.sort.arity())
        .chain(model.fields.iter().map(|f| f.arity))
        .max()
        .unwrap_or(1);
    let cells = u32::try_from(max_arity).ok().and_then(|k| n.checked_pow(k));
    if n >= 2 && cells.is_none_or(|c| c > MAX_CELLS) {
        // どの関係が最大の項数か（フィールド名。式だけのときは「式」）と、n^項数 の値を言う（Round 57）
        let widest: Vec<String> = model
            .fields
            .iter()
            .filter(|f| f.arity == max_arity)
            .take(3)
            .map(|f| format!("`{}`", f.name))
            .collect();
        let widest = if widest.is_empty() {
            "式".to_string()
        } else {
            widest.join("・")
        };
        let product = cells.map_or_else(String::new, |c| format!(" = {c}"));
        let mut msg = format!(
            "関係の大きさ（原子 {n} 個の {max_arity} 項）が上限 {MAX_CELLS} セルを超えます（{n}^{max_arity}{product} > 2^20。項数が最大の関係: {widest}）。原子の数を減らすか（インスタンスを分けて評価・検査する）、項数の大きい関係を減らしてください"
        );
        // 整数は幅 N bits で原子を 2^N 個占める。原因が整数の幅なら、そう言って、収まる幅を案内する
        if let Some(ia) = bounds.universe.ints {
            let others = (n as usize).saturating_sub(ia.count());
            let hint = match bounds::max_bits_for_cells(others, max_arity) {
                Some(b) if b < ia.bits => format!(
                    "整数の幅（{} bits）が原子を {} 個占めています（整数以外の原子は {others} 個）。整数の幅を {b} bits 以下にしてください（{b} bits で約 ±{}）",
                    ia.bits,
                    ia.count(),
                    1u64 << (b - 1)
                ),
                _ => format!(
                    "整数の幅（{} bits）が原子を {} 個占めています（整数以外の原子は {others} 個）。整数の幅か、スコープを小さくしてください",
                    ia.bits,
                    ia.count()
                ),
            };
            msg = format!("{msg}。{hint}");
        }
        return done(State::Resource(msg), Some(bounds), meta);
    }
    if unbounded {
        let state = prepare_unbounded(
            model,
            &bounds,
            &meta,
            sc.temporal,
            goal,
            deadlock,
            example.is_some(),
        );
        return done(state, Some(bounds), meta);
    }
    if deadlock {
        return done(State::Deadlock, Some(bounds), meta);
    }
    if meta.inductive {
        let prop = goal.as_ref().and_then(|g| match g.body {
            GoalBody::Expr(e) => match &e.kind {
                TExprKind::Always(p) => Some(&**p),
                _ => None,
            },
            _ => None,
        });
        let Some(prop) = prop else {
            let reasons = vec![Reason {
                ja: "`check inductive` の表明は `always P` の形でなければなりません".into(),
                en: "the assertion of `check inductive` must have the form `always P`".into(),
            }];
            return done(State::Unsupported(reasons), Some(bounds), meta);
        };
        let phases = (
            translate_inductive(model, &bounds, InductivePhase::Base, prop),
            translate_inductive(model, &bounds, InductivePhase::Step, prop),
        );
        let state = match phases {
            (Ok(b), Ok(s)) => State::Inductive(Box::new(b), Box::new(s)),
            (Err(e), _) | (_, Err(e)) => match trans_error(e) {
                OutcomeKind::Unsupported(r) => State::Unsupported(r),
                OutcomeKind::ResourceLimit(s) => State::Resource(s),
                _ => State::Resource("翻訳に失敗しました".into()),
            },
        };
        return done(state, Some(bounds), meta);
    }
    let Some(g) = goal else {
        let reasons = vec![Reason {
            ja: "このコマンドは実行できません".into(),
            en: "this command cannot be run".into(),
        }];
        return done(State::Unsupported(reasons), Some(bounds), meta);
    };
    let plan = match example.map(|ex| example::plan(model, ex, &bounds)) {
        Some(Err(sig)) => return done(State::Contradiction(sig), Some(bounds), meta),
        Some(Ok(p)) => Some(p),
        None => None,
    };
    let state = match translate(model, &bounds, g, steps, plan) {
        Ok(r) => State::Ready(Box::new(r)),
        Err(e) => match trans_error(e) {
            OutcomeKind::Unsupported(r) => State::Unsupported(r),
            OutcomeKind::ResourceLimit(s) => State::Resource(s),
            _ => State::Resource("翻訳に失敗しました".into()),
        },
    };
    done(state, Some(bounds), meta)
}

/// 構造・不変条件・init・遷移・目標をまとめて回路にする。`steps` が `Some(n)` なら `n` 個の状態のラッソ。
fn translate<'m>(
    model: &'m Model,
    bounds: &Bounds,
    goal: Goal<'m>,
    steps: Option<usize>,
    example: Option<ExamplePlan>,
) -> Result<Ready<'m>, TransError> {
    translate_fixing(model, bounds, goal, steps, example, LoopMode::Free, true)
}

/// `translate` の、ラッソの戻り先の決め方を選べる版（無界の検査の base は、最後の状態が自分に戻る道を使う）。
fn translate_with<'m>(
    model: &'m Model,
    bounds: &Bounds,
    goal: Goal<'m>,
    steps: Option<usize>,
    example: Option<ExamplePlan>,
    mode: LoopMode,
) -> Result<Ready<'m>, TransError> {
    translate_fixing(model, bounds, goal, steps, example, mode, false)
}

/// `translate_with` の、`util/ordering` の順序を番号の順に固定してよいかを選べる版（Round 20）。
/// 固定すると変数と節が減って速いが、unsat core の「`invariant` が必要か」を判定できないので、
/// 固定した翻訳（`Ready::order_fixed`）の UNSAT のあとの core は、固定なしの翻訳で求め直す。
fn translate_fixing<'m>(
    model: &'m Model,
    bounds: &Bounds,
    goal: Goal<'m>,
    steps: Option<usize>,
    example: Option<ExamplePlan>,
    mode: LoopMode,
    fix_order: bool,
) -> Result<Ready<'m>, TransError> {
    let mut tr = match steps {
        Some(n) => Translator::lasso(model, bounds.clone(), n, mode),
        None => Translator::new(model, bounds.clone()),
    };
    // `example` は原子を名指しするので、原子を入れ替える前提の固定は使わない
    tr.fix_order = fix_order
        && model.options.symmetry
        && example.is_none()
        && bounds.inst.is_none()
        && crate::translate::order_fixing_enabled();
    if let Some(pl) = &example {
        tr.atom_slots = pl.atoms.clone();
    }
    let mut cons = tr.build_structure()?;
    if let Some(pl) = &example {
        add_example(&mut tr, &mut cons, pl)?;
    }
    add_facts(&mut tr, &mut cons)?;
    cons.set(Group::Transition);
    // `example` は状態 0 だけを調べるので、遷移は課さない
    if steps.is_some() && example.is_none() {
        for t in 0..tr.states() {
            let g = tr.transition_gate(t, model.options.stutter)?;
            cons.push(g);
        }
        // 公平性の仮定（`fair action`）。輪の上の条件で、`unbounded steps` の base では課さない（安全性なので関係しない）
        if matches!(mode, LoopMode::Free) && tr.has_fairness() {
            cons.set(Group::Fairness);
            let g = tr.fairness_gate()?;
            cons.push(g);
        }
    }
    tr.set_time(0);
    cons.set(Group::Goal);
    let mut params = Vec::new();
    let mut param_mats = Vec::new();
    let mut goal_gate = Gate::TRUE;
    match goal.body {
        GoalBody::Nothing => {}
        GoalBody::Expr(e) => goal_gate = pick(&mut tr, e, goal.negate)?,
        GoalBody::Pred(p) => {
            let pd = model.pred(p);
            for &v in &pd.params {
                let (mat, c) = tr.fresh_param(v)?;
                tr.bind_rel(v, mat.clone());
                cons.extend(c);
                params.push(v);
                param_mats.push(mat);
            }
            for grp in &pd.disj_groups {
                for (i, a) in grp.iter().enumerate() {
                    for b in &grp[i + 1..] {
                        let (Some(x), Some(y)) = (
                            pd.params.iter().position(|q| q == a),
                            pd.params.iter().position(|q| q == b),
                        ) else {
                            continue;
                        };
                        let both = param_mats[x].inter(&mut tr.c, &param_mats[y]);
                        cons.push(both.no(&mut tr.c));
                    }
                }
            }
            goal_gate = pick(&mut tr, &pd.body, goal.negate)?;
        }
    }
    cons.push(goal_gate);
    // `example` は atom を原子に固定するので、対称性の除去（原子の入れ替えを前提にする）は使わない
    let symmetry_preds = if example.is_some() {
        0
    } else {
        add_symmetry(&mut tr, &mut cons)
    };
    let (groups, hard, root) = group_up(&mut tr, cons);
    let order_fixed = !tr.fixed_classes.is_empty();
    Ok(Ready {
        tr,
        root,
        groups,
        hard,
        params,
        param_mats,
        goal,
        steps,
        deadlock: false,
        inductive: None,
        prop: None,
        goal_time: 0,
        symmetry_preds,
        example,
        step_only: false,
        order_fixed,
    })
}

/// `example` の代入（sig の所属・フィールドの組がちょうどそれ）を状態 0 に課す。
/// 代入そのものは常に課す制約（`Group::Hard`）。構造の制約が定数で代入と食い違うとき
/// （例: 型の外のタプル、`one sig` の原子を外す）は、その sig・フィールドのまとまりに入れて、core に出す。
fn add_example(
    tr: &mut Translator<'_>,
    cons: &mut Cons,
    pl: &ExamplePlan,
) -> Result<(), TransError> {
    let n_sig = tr.bounds.universe.root_of.len();
    for (s, set) in &pl.sigs {
        for a in 0..n_sig {
            let g = tr.sig_mats[0][s.index()].get(&[a]);
            let want = set.contains(&a);
            let fixed = (g == Gate::FALSE && want) || (g == Gate::TRUE && !want);
            if fixed {
                cons.set(Group::Sig(*s));
                cons.push(Gate::FALSE);
            } else if g != Gate::FALSE && g != Gate::TRUE {
                cons.set(Group::Hard);
                cons.push(if want { g } else { !g });
            }
        }
    }
    for (f, set) in &pl.fields {
        let mat = tr.field_mats[0][f.index()].clone();
        // 代入しなかった組は、フィールドにない
        for (tp, g) in mat.iter() {
            if !set.contains(&tp) {
                if g == Gate::TRUE {
                    cons.set(Group::Field(*f));
                    cons.push(Gate::FALSE);
                } else {
                    cons.set(Group::Hard);
                    cons.push(!g);
                }
            }
        }
        // 代入した組は、フィールドにある。ただし宣言の型（持ち主 -> 型）の中になければならない。
        // 型に合わないときは、そのフィールドのまとまりの矛盾として core に出す
        let fd = tr.model.field(*f);
        let ty = tr.rel(&fd.ty)?;
        let owner = tr.sig_mats[0][fd.owner.index()].clone();
        let allowed = owner.product(&mut tr.c, &ty);
        for tp in set {
            match tr.field_inputs[f.index()].get(tp).copied() {
                Some(x) => {
                    cons.set(Group::Hard);
                    cons.push(x);
                }
                None => {
                    cons.set(Group::Field(*f));
                    cons.push(Gate::FALSE);
                }
            }
            cons.set(Group::Field(*f));
            cons.push(allowed.get(tp));
        }
    }
    tr.set_time(0);
    Ok(())
}

/// 対称性の除去の制約を、常に課す制約（`Group::Hard`）として足す。足した述語の数を返す。
/// `Hard` なので unsat core には出ない。`option symmetry = off` なら何もしない。
fn add_symmetry(tr: &mut Translator<'_>, cons: &mut Cons) -> usize {
    if !tr.model.options.symmetry {
        return 0;
    }
    let (g, n) = symmetry::break_symmetry(tr);
    if n > 0 {
        cons.set(Group::Hard);
        cons.push(g);
    }
    n
}

/// 目標の式のゲート。否定を解く（`check`）ときは「定義されていて偽」のゲート。
/// （整数の原子を含まない式では、肯定のゲートの否定と同じ。）
fn pick(tr: &mut Translator<'_>, e: &TExpr, negate: bool) -> Result<Gate, TransError> {
    let (p, n) = tr.boolean_pn(e)?;
    Ok(if negate { n } else { p })
}

/// 札つきの制約を、まとまりごとの 1 つのゲートにまとめる（まとまりは初めて出た順）。
/// 返すのは（まとまりごとのゲート、まとまりのない制約のゲート、全体の根）。
fn group_up(tr: &mut Translator<'_>, cons: Cons) -> (Vec<(Group, Gate)>, Gate, Gate) {
    let all: Vec<Gate> = cons.items.iter().map(|&(_, g)| g).collect();
    let mut order: Vec<Group> = Vec::new();
    let mut members: HashMap<Group, Vec<Gate>> = HashMap::new();
    for &(grp, g) in &cons.items {
        members
            .entry(grp)
            .or_insert_with(|| {
                order.push(grp);
                Vec::new()
            })
            .push(g);
    }
    let mut hard = Gate::TRUE;
    let mut groups = Vec::new();
    for grp in order {
        let gate = tr.c.and(&members[&grp]);
        if grp == Group::Hard {
            hard = gate;
        } else {
            groups.push((grp, gate));
        }
    }
    let root = tr.c.and(&all);
    (groups, hard, root)
}

/// 不変条件は全状態で、`init` は状態 0 で。
fn add_facts(tr: &mut Translator<'_>, cons: &mut Cons) -> Result<(), TransError> {
    add_facts_with(tr, cons, true)
}

/// `with_init` が偽なら `init` を課さない（`check inductive` の `step` は、任意の状態から始める）。
fn add_facts_with(
    tr: &mut Translator<'_>,
    cons: &mut Cons,
    with_init: bool,
) -> Result<(), TransError> {
    let model = tr.model;
    for (i, f) in model.facts.iter().enumerate() {
        match f.kind {
            FactKind::Invariant(_) => {
                cons.set(Group::Invariant(i));
                for t in 0..tr.states() {
                    tr.set_time(t);
                    cons.push(tr.invariant_gate(&f.body, t)?);
                }
            }
            FactKind::Init if with_init => {
                cons.set(Group::Init(i));
                tr.set_time(0);
                cons.push(tr.boolean(&f.body)?);
            }
            FactKind::Init => {}
        }
    }
    tr.set_time(0);
    Ok(())
}

/// 操作の引数の範囲になる最上位の sig（enum を除く）。`check deadlock` が「空っぽの世界」という
/// 自明な行き止まりを避けるのに使う。
fn deadlock_roots(model: &Model) -> Vec<SigId> {
    let mut out: Vec<SigId> = Vec::new();
    for a in &model.actions {
        for &v in &a.params {
            let Some(Sort::Rel(rt)) = model.var(v).domain.as_deref().map(|d| d.sort.clone()) else {
                continue;
            };
            for col in &rt.columns {
                if let ColType::Atoms(set) = col {
                    for b in set {
                        if let Base::Sig(s) = b
                            && model.sig(*s).enum_kind.is_none()
                            && !out.contains(s)
                        {
                            out.push(*s);
                        }
                    }
                }
            }
        }
    }
    out
}

// ---- 無界の検査（Round 17） ----

fn reason(ja: &str, en: &str) -> Reason {
    Reason {
        ja: ja.into(),
        en: en.into(),
    }
}

/// `unbounded steps` の対象にできる表明の形を調べる。
///
/// - `always P`（安全性）・`P implies always Q`（最初の状態で `P` なら `always Q`。Round 42）。`P`・`Q` は現在の状態だけを見る式
/// - `always eventually P`・`eventually P`・`eventually always P`・`always (P implies eventually Q)`（活性。Round 20）。
///   `P`・`Q` は現在の状態だけを見る式
fn unbounded_target<'m>(model: &Model, e: &'m TExpr) -> Option<UnboundedTarget<'m>> {
    let cur = |x: &TExpr| model.is_current_state_only(x);
    let live = |shape, p: &'m TExpr, q| Some(UnboundedTarget::Live(Live { shape, p, q }));
    match &e.kind {
        TExprKind::Always(a) if cur(a) => Some(UnboundedTarget::Safety(a)),
        // `P implies always Q`（P・Q は現在の状態だけ。Round 42）。前提 P は最初の状態にだけ効く。
        // 反例の探索（base）は表明そのものを調べるので P が効き、帰納の step は Q だけを使う（P を落としても健全）ので、
        // 安全性 `always Q` と同じ道で解ける
        TExprKind::Implies(p, r) if cur(p) => match &r.kind {
            TExprKind::Always(q) if cur(q) => Some(UnboundedTarget::Safety(q)),
            _ => None,
        },
        TExprKind::Always(a) => match &a.kind {
            TExprKind::Eventually(p) if cur(p) => live(LiveShape::AlwaysEventually, p, None),
            TExprKind::Implies(p, r) if cur(p) => match &r.kind {
                TExprKind::Eventually(q) if cur(q) => live(LiveShape::Response, p, Some(&**q)),
                _ => None,
            },
            _ => None,
        },
        TExprKind::Eventually(a) if cur(a) => live(LiveShape::Eventually, a, None),
        TExprKind::Eventually(a) => match &a.kind {
            TExprKind::Always(p) if cur(p) => live(LiveShape::EventuallyAlways, p, None),
            _ => None,
        },
        _ => None,
    }
}

/// `unbounded steps` が使えるコマンドか調べ、使えるなら対象（安全性 `always P` か、活性）を返す。
/// 使えない理由は、すべて並べて返す。
///
/// 条件（無界の検査が正しく働くための条件）:
/// - `check` の、`always P`（安全性）か活性（`unbounded_target`）の形の表明・ブロック。`P`・`Q` は `'` も時相演算子も含まない
/// - 時相の仕様（`var`・`action` などがある）
/// - `invariant`・`init` が現在の状態だけを見る（`'` も時相演算子も含まない）
/// - action の本体が 1 歩の関係（`'` はよいが、時相演算子・過去の演算子は含まない）
/// - stuttering が許されている（`option stutter = off` では、行き止まりの状態から無限のトレースが
///   続かないので、「到達できる」と「無限のトレースがある」が食い違う。action がなければ問題ない）
fn unbounded_prop<'m>(
    model: &'m Model,
    kind: TaskKind,
    deadlock: bool,
    inductive: bool,
    example: bool,
    temporal: bool,
    goal: Option<&Goal<'m>>,
) -> Result<UnboundedTarget<'m>, Vec<Reason>> {
    let mut rs: Vec<Reason> = Vec::new();
    let is_check = kind == TaskKind::Check && !deadlock && !inductive && !example;
    if !is_check {
        rs.push(reason(
            "`unbounded steps` は、`check` の `always P` の形の表明にだけ使えます（`run`・`test`・`example`・`check deadlock`・`check inductive` には使えません）",
            "`unbounded steps` only applies to `check` of an assertion of the form `always P` (not `run`, `test`, `example`, `check deadlock` or `check inductive`)",
        ));
        return Err(rs);
    }
    let prop = goal.and_then(|g| match g.body {
        GoalBody::Expr(e) => unbounded_target(model, e),
        _ => None,
    });
    if prop.is_none() {
        // `always (P implies after Q)` のような「次の状態を見る」性質は、状態 1 つの性質ではなく遷移の性質なので、
        // k-帰納法（状態の性質を数える）の対象にできない。理由をはっきり言う
        if let Some(Goal {
            body: GoalBody::Expr(e),
            ..
        }) = goal
            && let TExprKind::Always(inner) = &e.kind
            && !model.is_current_state_only(inner)
            && !model.has_non_next_temporal(inner)
        {
            rs.push(reason(
                "表明の `always` の中に `after`（次の状態）か `'` があります。`after Q` は「この状態と次の状態の組」についての性質（遷移の性質）で、無界の検査（k-帰納法）は状態 1 つについての性質 `always P` にしか使えないので、有界で調べます。無界で調べたいときは、1 つ前の状態の値を覚える `var`（履歴の変数）を足して、`always P`（P は現在の状態だけ）の形に書き直してください",
                "the `always` body uses `after` (next state) or `'`. A property about a pair of consecutive states (a transition property) is not a property of a single state, and the unbounded check (k-induction) only handles `always P` about one state, so the command is checked within the bounds. To get an unbounded check, add a `var` that remembers the previous value and rewrite it as `always P` about the current state",
            ));
        }
        rs.push(reason(
            "`unbounded steps` が使えるのは、表明が `always P`（安全性）か、`always eventually P`・`eventually P`・`eventually always P`・`always (P implies eventually Q)`（活性）の形で、P・Q に `'` も時相演算子（`always` `eventually` `after` `until` `releases` と過去の演算子）も操作の発生（`a[args]`）も含まないときだけです。最初の状態で `P` なら常に `Q`、という性質は `P implies always Q` の形（P・Q は現在の状態だけ）にすると使えます。含意の中の `always` に `'` や別の時相演算子があるものは、`always (P implies Q)` の形に書き直せるか確かめてください",
            "`unbounded steps` needs the assertion to have the form `always P` (safety), or `always eventually P`, `eventually P`, `eventually always P` or `always (P implies eventually Q)` (liveness), where P and Q have no `'`, no temporal operator and no action occurrence (`a[args]`). \"If P holds in the first state then Q always holds\" can be written `P implies always Q` (P and Q about the current state only); an `always` inside an implication that uses `'` or another temporal operator may be rewritable as `always (P implies Q)`",
        ));
    }
    if !temporal {
        rs.push(reason(
            "時相のない仕様では、トレースの長さが関係しないので `unbounded steps` は使えません",
            "`unbounded steps` is meaningless for a spec without temporal features (no `var`, no `action`)",
        ));
    }
    if !model.options.stutter && !model.actions.is_empty() {
        rs.push(reason(
            "`option stutter = off` で action があるときは、`unbounded steps` は使えません（行き止まりの状態から無限のトレースが続かないため、到達できることと反例があることが食い違います）",
            "`unbounded steps` is not supported with `option stutter = off` and actions (a reachable dead end has no infinite continuation, so reachability and counterexamples differ)",
        ));
    }
    for f in &model.facts {
        if !model.is_current_state_only(&f.body) {
            let (ja, en) = match f.kind {
                FactKind::Init => (
                    "`init` に `'`・時相演算子・操作の発生があるので、`unbounded steps` は使えません",
                    "`init` contains `'`, a temporal operator or an action occurrence, so `unbounded steps` cannot be used",
                ),
                FactKind::Invariant(_) => (
                    "`invariant` に `'`・時相演算子・操作の発生があるので、`unbounded steps` は使えません",
                    "an `invariant` contains `'`, a temporal operator or an action occurrence, so `unbounded steps` cannot be used",
                ),
            };
            rs.push(reason(ja, en));
            break;
        }
    }
    if model
        .actions
        .iter()
        .any(|a| !model.is_one_step_formula(&a.body))
    {
        rs.push(reason(
            "action の本体に時相演算子（`always` `eventually` `after` `until` や過去の演算子）があるので、`unbounded steps` は使えません（`'` だけが使えます）",
            "an action body contains a temporal operator (only `'` is allowed), so `unbounded steps` cannot be used",
        ));
    }
    match (prop, rs.is_empty()) {
        (Some(p), true) => Ok(p),
        _ => Err(rs),
    }
}

/// コマンド `index` に `unbounded steps` が使えない理由（使えるなら空）。CLI の `--unbounded` が、
/// 使えるコマンドだけに適用するのに使う。
pub fn unbounded_blockers(model: &Model, index: usize) -> Vec<Reason> {
    let Some(cmd) = model.commands.get(index) else {
        return vec![reason("コマンドがありません", "no such command")];
    };
    if cmd.scope.inst.is_some() {
        return vec![inst_blocker()];
    }
    let meta = command_meta(model, cmd);
    let (goal, deadlock) = command_goal(model, cmd);
    if cmd.objective.is_some() {
        return vec![objective_blocker()];
    }
    let sc = scan(model, goal.as_ref(), deadlock, false, None);
    match unbounded_prop(
        model,
        meta.kind,
        deadlock,
        meta.inductive,
        false,
        sc.temporal,
        goal.as_ref(),
    ) {
        Ok(_) => Vec::new(),
        Err(rs) => rs,
    }
}

/// `minimize`・`maximize` つきのコマンドに、`unbounded steps`・`check inductive`・`check deadlock` が使えない理由。
fn objective_blocker() -> Reason {
    reason(
        "`minimize`・`maximize` つきのコマンドに、`unbounded steps`・`check inductive`・`check deadlock` は使えません（探すインスタンスの形が違います。最小は有界のスコープの中の最小です）",
        "`minimize`/`maximize` cannot be combined with `unbounded steps`, `check inductive` or `check deadlock` (they search for a different kind of solution; a minimum is only meaningful within the bounds)",
    )
}

/// `inst`（部分インスタンス）つきのコマンドに、`unbounded steps`・`check inductive` が使えない理由。
/// 状態 0 の境界（`var` のフィールド）は、k-帰納法の step や帰納性の検査（任意の状態から始める）と合わない。
fn inst_blocker() -> Reason {
    reason(
        "`inst` つきのコマンドに、`unbounded steps`・`check inductive` は使えません（任意の状態から始める検査なので、状態 0 の境界と合いません）",
        "`inst` cannot be combined with `unbounded steps` or `check inductive` (they start from an arbitrary state, which does not match the state-0 bounds)",
    )
}

fn prepare_unbounded<'m>(
    model: &'m Model,
    bounds: &Bounds,
    meta: &Meta,
    temporal: bool,
    goal: Option<Goal<'m>>,
    deadlock: bool,
    example: bool,
) -> State<'m> {
    let target = match unbounded_prop(
        model,
        meta.kind,
        deadlock,
        meta.inductive,
        example,
        temporal,
        goal.as_ref(),
    ) {
        Ok(p) => p,
        Err(rs) => return State::Unsupported(rs),
    };
    let goal = goal.expect("`unbounded_prop` が成功したなら目標がある");
    // 活性の probe は、公平性の仮定つきの（輪を自由にした）翻訳にする（結果に `bounds.fairness` を出すため）
    let mode = match target {
        UnboundedTarget::Safety(_) => LoopMode::Fixed(0),
        UnboundedTarget::Live(_) => LoopMode::Free,
    };
    match translate_with(model, bounds, goal, Some(1), None, mode) {
        Ok(probe) => State::Unbounded(Box::new(UnboundedPlan {
            target,
            goal,
            probe,
            max_k: UNBOUNDED_MAX_K_DEFAULT.load(std::sync::atomic::Ordering::Relaxed),
            liveness: UnboundedLiveness::default(),
        })),
        Err(e) => match trans_error(e) {
            OutcomeKind::Unsupported(r) => State::Unsupported(r),
            OutcomeKind::ResourceLimit(s) => State::Resource(s),
            _ => State::Resource("翻訳に失敗しました".into()),
        },
    }
}

/// 活性の無界の検査の「道」: 初期状態から始まる長さ `n` の道 `s0 .. s(n-1)`（遷移は stutter も許す）で、
/// 拡張した状態（`var` の値・監視のビット・公平性の段階）のどの 2 つも違うもの。充足可能なら「この長さの単純な道がある」。
///
/// 拡張した状態の意味（grammar 17.6）:
/// - 監視 `m_t`: 反例の条件の途中経過（`always eventually P` は `not P`、`eventually P` は「ここまで `P` がない」、
///   `always (P implies eventually Q)` は「`P` のあと、まだ `Q` がない」、`eventually always P` は常に真）。履歴だけで決まる
/// - 公平性の段階 `cnt_t`: 要る証拠（弱い公平性の `not enabled or exec`、強い公平性の `exec`（`enabled` が輪でずっと偽の場合は
///   推測 `g` で省く）、`eventually always P` の `not P`）を決まった順に 1 つずつ見つけるための数え方（0 から始まり、
///   証拠を見つけると次へ、最後の次は 0 に戻る）。履歴と推測 `g`（トレース全体で変わらない入力）だけで決まる
///
/// 公平な反例があれば、この拡張した状態の上で「すべて違う状態の輪つきの道」の形の反例がある
/// （最短の道で輪に入り、輪は最短の閉路）ので、反例の状態の数は、この道の最大の長さを超えない。
fn translate_live_path<'m>(
    model: &'m Model,
    bounds: &Bounds,
    live: Live<'m>,
    n: usize,
) -> Result<Ready<'m>, TransError> {
    let mut tr = Translator::lasso(model, bounds.clone(), n, LoopMode::Fixed(n - 1));
    let mut cons = tr.build_structure()?;
    add_facts(&mut tr, &mut cons)?;
    cons.set(Group::Transition);
    for t in 0..n - 1 {
        let g = tr.transition_gate(t, model.options.stutter)?;
        cons.push(g);
    }
    cons.set(Group::Hard);
    let mut p = Vec::with_capacity(n);
    let mut q = Vec::with_capacity(n);
    for t in 0..n {
        tr.set_time(t);
        p.push(tr.boolean(live.p)?);
        if let Some(qe) = live.q {
            q.push(tr.boolean(qe)?);
        }
    }
    tr.set_time(0);
    // 監視のビット
    let mut m: Vec<Gate> = Vec::with_capacity(n);
    for t in 0..n {
        let g = match live.shape {
            LiveShape::AlwaysEventually => !p[t],
            LiveShape::Eventually => {
                if t == 0 {
                    !p[0]
                } else {
                    tr.c.and2(m[t - 1], !p[t])
                }
            }
            LiveShape::Response => {
                let armed = if t == 0 {
                    p[0]
                } else {
                    tr.c.or2(m[t - 1], p[t])
                };
                tr.c.and2(armed, !q[t])
            }
            LiveShape::EventuallyAlways => Gate::TRUE,
        };
        m.push(g);
    }
    // 輪で見つける証拠（辺 `t -> t+1` ごと）
    let mut stages: Vec<Vec<Gate>> = Vec::new();
    for it in tr.fairness_items(n - 1)? {
        let w: Vec<Gate> = if it.strong {
            let guess = tr.c.input();
            (0..n - 1).map(|t| tr.c.or2(guess, it.ex[t])).collect()
        } else {
            (0..n - 1).map(|t| tr.c.or2(!it.en[t], it.ex[t])).collect()
        };
        stages.push(w);
    }
    if live.shape == LiveShape::EventuallyAlways {
        stages.push((0..n - 1).map(|t| !p[t]).collect());
    }
    let c = stages.len();
    let mut cnt: Vec<Vec<Gate>> = Vec::with_capacity(n);
    if c > 0 {
        let mut first = vec![Gate::FALSE; c];
        first[0] = Gate::TRUE;
        cnt.push(first);
        for t in 0..n - 1 {
            let mut next = Vec::with_capacity(c);
            for i in 0..c {
                let prev = (i + c - 1) % c;
                let stay = tr.c.and2(cnt[t][i], !stages[i][t]);
                let come = tr.c.and2(cnt[t][prev], stages[prev][t]);
                next.push(tr.c.or2(stay, come));
            }
            cnt.push(next);
        }
    }
    for i in 0..n {
        for j in i + 1..n {
            let mut eq = vec![tr.states_equal_gate(i, j), tr.c.iff(m[i], m[j])];
            if c > 0 {
                for (&a, &b) in cnt[i].iter().zip(&cnt[j]) {
                    eq.push(tr.c.iff(a, b));
                }
            }
            let same = tr.c.and(&eq);
            cons.push(!same);
        }
    }
    let symmetry_preds = add_symmetry(&mut tr, &mut cons);
    let (groups, hard, root) = group_up(&mut tr, cons);
    Ok(Ready {
        tr,
        root,
        groups,
        hard,
        params: Vec::new(),
        param_mats: Vec::new(),
        goal: Goal {
            body: GoalBody::Nothing,
            negate: false,
        },
        steps: Some(n),
        deadlock: false,
        inductive: None,
        prop: None,
        goal_time: 0,
        symmetry_preds,
        example: None,
        step_only: true,
        order_fixed: false,
    })
}

/// k-liveness（Round 25）の、安全性の問題 1 つ。`base` が真なら `init` から始まる状態 `n` 個の道（`init` から到達できる
/// どの状態でも「輪が `rounds + 1` 回起きた」が偽）、偽なら任意の状態から始まる状態 `n` 個の**単純な道**（帰納法の step。
/// 最後の状態だけで「輪が `rounds + 1` 回起きた」が真、それ以前は偽）。充足不能なら、それぞれの段階が成り立つ。
///
/// 反例になるトレースは、この問題の中で「ある時点から（`armed`）監視 `m` がずっと真で、公平性の証拠が何度も 1 周する」実行。
/// 拡張した状態（`var` の値・監視 `m`・`armed`・証拠の段階・輪の回数 `r`）の上で、17.6.2 の `path` と同じ監視・証拠を使う。
/// - `armed`: 「ここから先は `m` がずっと真」と推測した印（1 度立ったら立ったまま。立ってからは全状態で `m`）
/// - 強い公平性の推測 `guess`（ビット `i` が `i` 番目の強い公平性の対象の `g`。呼ぶ側が全組み合わせを 1 つずつ調べる）:
///   真なら「`armed` の間、`enabled` がずっと偽」。全状態で課す
/// - 証拠の段階: `armed` の間だけ進む。`rot` 番目の証拠が最後（それを見つけて段階が 0 に戻ると、輪が 1 回）
/// - `r`: 輪の回数の温度計（`r[j]` は「`j` 回以上」。`rounds + 1` 回で打ち止め）。base は 0 から、step は自由
///
/// どちらの段階も、制約は同じ（`armed` なら `m`、強い公平性の推測、`invariant`・遷移）で、step は `init` と対称性の除去を使わない。
#[derive(Clone, Copy)]
struct KlSpec {
    /// 輪の回数の上限 `K`。
    rounds: usize,
    /// 最後に数える証拠の番号。
    rot: usize,
    /// 強い公平性の推測 `g`（ビット `i` が `i` 番目の対象）。
    guess: u64,
}

fn translate_kl<'m>(
    model: &'m Model,
    bounds: &Bounds,
    live: Live<'m>,
    n: usize,
    spec: KlSpec,
    base: bool,
) -> Result<(Ready<'m>, usize, usize), TransError> {
    let KlSpec { rounds, rot, guess } = spec;
    let mut tr = Translator::lasso(model, bounds.clone(), n, LoopMode::Fixed(n - 1));
    let mut cons = tr.build_structure()?;
    add_facts_with(&mut tr, &mut cons, base)?;
    cons.set(Group::Transition);
    for t in 0..n - 1 {
        let g = tr.transition_gate(t, model.options.stutter)?;
        cons.push(g);
    }
    cons.set(Group::Hard);
    let mut p = Vec::with_capacity(n);
    let mut q = Vec::with_capacity(n);
    for t in 0..n {
        tr.set_time(t);
        p.push(tr.boolean(live.p)?);
        if let Some(qe) = live.q {
            q.push(tr.boolean(qe)?);
        }
    }
    tr.set_time(0);
    // 監視 m（履歴だけで決まる。step の最初の状態の手前 `m_{-1}` は自由）
    let m_prev = match (live.shape, base) {
        (LiveShape::Eventually, true) => Gate::TRUE,
        (LiveShape::Response, true) => Gate::FALSE,
        (LiveShape::Eventually | LiveShape::Response, false) => tr.c.input(),
        _ => Gate::FALSE,
    };
    let mut m: Vec<Gate> = Vec::with_capacity(n);
    for t in 0..n {
        let before = if t == 0 { m_prev } else { m[t - 1] };
        let g = match live.shape {
            LiveShape::AlwaysEventually => !p[t],
            LiveShape::Eventually => tr.c.and2(before, !p[t]),
            LiveShape::Response => {
                let armed = tr.c.or2(before, p[t]);
                tr.c.and2(armed, !q[t])
            }
            LiveShape::EventuallyAlways => Gate::TRUE,
        };
        m.push(g);
    }
    // armed: 1 度立ったら立ったまま。最初の状態では base も step も自由（base は init から、立てる時点を選べる）
    let mut armed: Vec<Gate> = Vec::with_capacity(n);
    for t in 0..n {
        let g = if t == 0 {
            tr.c.input()
        } else {
            let arm = tr.c.input();
            tr.c.or2(armed[t - 1], arm)
        };
        armed.push(g);
    }
    cons.set(Group::Hard);
    for t in 0..n {
        let c = tr.c.or2(!armed[t], m[t]);
        cons.push(c);
    }
    // 輪で見つける証拠（辺 `t -> t+1` ごと）。強い公平性は、推測 `g` が真なら armed の間 enabled がずっと偽
    let mut stages: Vec<Vec<Gate>> = Vec::new();
    let mut strong = 0usize;
    for it in tr.fairness_items(n - 1)? {
        if it.strong {
            let g = (guess >> strong) & 1 == 1;
            strong += 1;
            if g {
                // ずっと enabled が偽: armed の間は enabled でない。証拠は常にある
                for (&a, &e) in armed.iter().zip(&it.en) {
                    let c = tr.c.or2(!a, !e);
                    cons.push(c);
                }
                stages.push(vec![Gate::TRUE; n - 1]);
            } else {
                stages.push(it.ex[..n - 1].to_vec());
            }
        } else {
            stages.push((0..n - 1).map(|t| tr.c.or2(!it.en[t], it.ex[t])).collect());
        }
    }
    if live.shape == LiveShape::EventuallyAlways {
        stages.push((0..n - 1).map(|t| !p[t]).collect());
    }
    // 数える順序を回す（`rot` 番目の証拠が最後）
    let c = stages.len();
    if c > 0 {
        stages.rotate_left((rot + 1) % c);
    }
    // 段階（one-hot。base は 0 から、step は自由）
    let mut cnt: Vec<Vec<Gate>> = Vec::with_capacity(n);
    if c > 0 {
        if base {
            let mut first = vec![Gate::FALSE; c];
            first[0] = Gate::TRUE;
            cnt.push(first);
        } else {
            let first: Vec<Gate> = (0..c).map(|_| tr.c.input()).collect();
            let one = tr.c.exactly(&first, 1);
            cons.push(one);
            cnt.push(first);
        }
    }
    // 輪の回数の温度計 r[t][j]（j = 1..=rounds+1。r[t][0] は真）
    let mut r: Vec<Vec<Gate>> = Vec::with_capacity(n);
    let top = rounds + 1;
    if base {
        let mut first = vec![Gate::FALSE; top + 1];
        first[0] = Gate::TRUE;
        r.push(first);
    } else {
        let first: Vec<Gate> = (0..=top).map(|_| tr.c.input()).collect();
        for j in 1..=top {
            let c = tr.c.or2(!first[j], first[j - 1]);
            cons.push(c);
        }
        r.push(first);
    }
    for t in 0..n - 1 {
        // 辺 t で、armed なら証拠を進める。段階が 0 に戻ったら輪が 1 回
        let wrap = if c == 0 {
            armed[t]
        } else {
            let mut adv = Vec::with_capacity(c);
            for st in &stages {
                adv.push(tr.c.and2(armed[t], st[t]));
            }
            let mut next = Vec::with_capacity(c);
            for i in 0..c {
                let prev = (i + c - 1) % c;
                let stay = tr.c.and2(cnt[t][i], !adv[i]);
                let come = tr.c.and2(cnt[t][prev], adv[prev]);
                next.push(tr.c.or2(stay, come));
            }
            let w = tr.c.and2(cnt[t][c - 1], adv[c - 1]);
            cnt.push(next);
            w
        };
        let mut nr = Vec::with_capacity(top + 1);
        for j in 0..=top {
            if j == 0 {
                nr.push(Gate::TRUE);
                continue;
            }
            let up = tr.c.and2(wrap, r[t][j - 1]);
            nr.push(tr.c.or2(r[t][j], up));
        }
        r.push(nr);
    }
    // r[t][0] は常に真（step の最初の状態は自由な入力にしたので、真に固定する）
    if !base {
        cons.push(r[0][0]);
    }
    let viol = |t: usize| r[t][top];
    if !base {
        for t in 0..n - 1 {
            cons.push(!viol(t));
        }
        for i in 0..n {
            for j in i + 1..n {
                let mut eq = vec![tr.states_equal_gate(i, j), tr.c.iff(m[i], m[j])];
                eq.push(tr.c.iff(armed[i], armed[j]));
                if c > 0 {
                    for (&a, &b) in cnt[i].iter().zip(&cnt[j]) {
                        eq.push(tr.c.iff(a, b));
                    }
                }
                for (&a, &b) in r[i].iter().zip(&r[j]) {
                    eq.push(tr.c.iff(a, b));
                }
                let same = tr.c.and(&eq);
                cons.push(!same);
            }
        }
    }
    cons.push(viol(n - 1));
    let (groups, hard, root) = group_up(&mut tr, cons);
    let ready = Ready {
        tr,
        root,
        groups,
        hard,
        params: Vec::new(),
        param_mats: Vec::new(),
        goal: Goal {
            body: GoalBody::Nothing,
            negate: false,
        },
        steps: Some(n),
        deadlock: false,
        inductive: None,
        prop: None,
        goal_time: 0,
        symmetry_preds: 0,
        example: None,
        step_only: true,
        order_fixed: false,
    };
    Ok((ready, c, strong))
}

/// 無界の検査の step: 長さ `k + 1` の単純な道 `s0 .. sk`（どの 2 つの状態も違う）。
///
/// 構造と `invariant` は全状態、遷移は action を 1 つ実行（stutter は同じ状態になるので除く。action のない
/// 仕様では遷移に制約をつけない）、`s0 .. s(k-1)` で `P`、`sk` で `¬P`。`init` は課さない。
/// 充足不能なら、どの到達可能な状態も `P` を満たす（base が長さ `k` まで反例なしのとき）。
fn translate_unbounded_step<'m>(
    model: &'m Model,
    bounds: &Bounds,
    prop: &'m TExpr,
    k: usize,
) -> Result<Ready<'m>, TransError> {
    let n = k + 1;
    let mut tr = Translator::lasso(model, bounds.clone(), n, LoopMode::Fixed(n - 1));
    let mut cons = tr.build_structure()?;
    add_facts_with(&mut tr, &mut cons, false)?;
    cons.set(Group::Transition);
    for t in 0..k {
        let g = tr.transition_gate(t, false)?;
        cons.push(g);
    }
    cons.set(Group::Assumed);
    for t in 0..k {
        tr.set_time(t);
        cons.push(tr.boolean(prop)?);
    }
    cons.set(Group::Hard);
    for i in 0..n {
        for j in i + 1..n {
            let same = tr.states_equal_gate(i, j);
            cons.push(!same);
        }
    }
    tr.set_time(k);
    cons.set(Group::Goal);
    cons.push(pick(&mut tr, prop, true)?);
    tr.set_time(0);
    let symmetry_preds = add_symmetry(&mut tr, &mut cons);
    let (groups, hard, root) = group_up(&mut tr, cons);
    Ok(Ready {
        tr,
        root,
        groups,
        hard,
        params: Vec::new(),
        param_mats: Vec::new(),
        goal: Goal {
            body: GoalBody::Expr(prop),
            negate: true,
        },
        steps: Some(n),
        deadlock: false,
        inductive: None,
        prop: Some(prop),
        goal_time: k,
        symmetry_preds,
        example: None,
        step_only: true,
        order_fixed: false,
    })
}

/// `check deadlock` の、長さ `k + 1` の道（最後の状態が自分に戻る）。
/// `strict` のときは、状態 0 で操作の引数の範囲になる sig が空でないことを求める（自明な行き止まりを除く）。
fn translate_deadlock<'m>(
    model: &'m Model,
    bounds: &Bounds,
    k: usize,
    strict: bool,
) -> Result<Ready<'m>, TransError> {
    let mut tr = Translator::lasso(model, bounds.clone(), k + 1, LoopMode::Fixed(k));
    let mut cons = tr.build_structure()?;
    cons.set(Group::Hard);
    if strict {
        for s in deadlock_roots(model) {
            let m = tr.sig_mats[0][s.index()].clone();
            cons.push(m.some(&mut tr.c));
        }
    }
    add_facts(&mut tr, &mut cons)?;
    cons.set(Group::Transition);
    for t in 0..k {
        let g = tr.action_step_gate(t)?;
        cons.push(g);
    }
    cons.set(Group::Goal);
    for ai in 0..model.actions.len() {
        let e = tr.enabled_gate(k, ai)?;
        cons.push(!e);
    }
    let symmetry_preds = add_symmetry(&mut tr, &mut cons);
    let (groups, hard, root) = group_up(&mut tr, cons);
    Ok(Ready {
        tr,
        root,
        groups,
        hard,
        params: Vec::new(),
        param_mats: Vec::new(),
        goal: Goal {
            body: GoalBody::Nothing,
            negate: false,
        },
        steps: Some(k + 1),
        deadlock: true,
        inductive: None,
        prop: None,
        goal_time: 0,
        symmetry_preds,
        example: None,
        step_only: false,
        order_fixed: false,
    })
}

/// `check inductive` の、`phase` の段階の問題。
///
/// - `Base`: 状態 1 つ。構造・不変条件・`init` を満たし、`P` が破れる。
/// - `Step`: 状態 2 つ（`s0 → s1`）。構造と不変条件は両方の状態で、`s0` で `P`、遷移は操作を 1 つ実行する
///   （stutter は `P` を崩さないので除く。操作のない仕様では遷移に制約をつけない）、`s1` で `P` が破れる。
///   `init` は課さない（`s0` は到達可能でなくてよい）。
///
/// どちらも最後の状態は自分に戻る（`loop_to` は JSON に出さない）。
fn translate_inductive<'m>(
    model: &'m Model,
    bounds: &Bounds,
    phase: InductivePhase,
    prop: &'m TExpr,
) -> Result<Ready<'m>, TransError> {
    let n = match phase {
        InductivePhase::Base => 1,
        InductivePhase::Step => 2,
    };
    let mut tr = Translator::lasso(model, bounds.clone(), n, LoopMode::Fixed(n - 1));
    let mut cons = tr.build_structure()?;
    add_facts_with(&mut tr, &mut cons, phase == InductivePhase::Base)?;
    if phase == InductivePhase::Step {
        cons.set(Group::Assumed);
        tr.set_time(0);
        cons.push(tr.boolean(prop)?);
        cons.set(Group::Transition);
        let g = tr.transition_gate(0, false)?;
        cons.push(g);
    }
    let goal_time = n - 1;
    tr.set_time(goal_time);
    cons.set(Group::Goal);
    cons.push(pick(&mut tr, prop, true)?);
    tr.set_time(0);
    let symmetry_preds = add_symmetry(&mut tr, &mut cons);
    let (groups, hard, root) = group_up(&mut tr, cons);
    Ok(Ready {
        tr,
        root,
        groups,
        hard,
        params: Vec::new(),
        param_mats: Vec::new(),
        goal: Goal {
            body: GoalBody::Expr(prop),
            negate: true,
        },
        steps: Some(n),
        deadlock: false,
        inductive: Some(phase),
        prop: Some(prop),
        goal_time,
        symmetry_preds,
        example: None,
        step_only: false,
        order_fixed: false,
    })
}

fn command_meta(model: &Model, cmd: &Command) -> Meta {
    let (kind, name, property_span) = match &cmd.kind {
        CommandKind::Check(CheckTarget::Assert(a)) => (
            TaskKind::Check,
            Some(model.assert(*a).name.clone()),
            Some(model.assert(*a).body.span),
        ),
        CommandKind::Check(CheckTarget::Block(e)) => (TaskKind::Check, None, Some(e.span)),
        CommandKind::Check(CheckTarget::Deadlock) => {
            (TaskKind::Check, Some("deadlock".into()), None)
        }
        CommandKind::Check(CheckTarget::Inductive(a)) => (
            TaskKind::Check,
            Some(model.assert(*a).name.clone()),
            Some(model.assert(*a).body.span),
        ),
        CommandKind::Run { name, pred, body } => {
            let n = name
                .clone()
                .or_else(|| pred.map(|p| model.pred(p).name.clone()));
            let _ = body;
            (TaskKind::Run, n, None)
        }
    };
    Meta {
        kind,
        index: Some(cmd.index),
        name,
        scope: cmd.scope.clone(),
        span: cmd.span,
        property_span,
        deadlock: matches!(cmd.kind, CommandKind::Check(CheckTarget::Deadlock)),
        inductive: matches!(cmd.kind, CommandKind::Check(CheckTarget::Inductive(_))),
        suite: None,
        relation: None,
    }
}

/// コマンドの目標（と、`check deadlock` か）。
fn command_goal<'m>(model: &'m Model, cmd: &'m Command) -> (Option<Goal<'m>>, bool) {
    match &cmd.kind {
        CommandKind::Check(CheckTarget::Assert(a)) => (
            Some(Goal {
                body: GoalBody::Expr(&model.assert(*a).body),
                negate: true,
            }),
            false,
        ),
        CommandKind::Check(CheckTarget::Block(e)) => (
            Some(Goal {
                body: GoalBody::Expr(e),
                negate: true,
            }),
            false,
        ),
        CommandKind::Check(CheckTarget::Deadlock) => (None, true),
        CommandKind::Check(CheckTarget::Inductive(a)) => (
            Some(Goal {
                body: GoalBody::Expr(&model.assert(*a).body),
                negate: true,
            }),
            false,
        ),
        CommandKind::Run { pred, body, .. } => {
            let b = match (pred, body) {
                (Some(p), _) => GoalBody::Pred(*p),
                (None, Some(e)) => GoalBody::Expr(e),
                (None, None) => GoalBody::Nothing,
            };
            (
                Some(Goal {
                    body: b,
                    negate: false,
                }),
                false,
            )
        }
    }
}

/// `model.commands` の `index` 番目が、桁あふれしうる整数の演算（`plus`・`minus`・`mul`・`sum`）を使うか
/// （翻訳はしない。警告 E0333 の確認の入口。Round 44）。
pub fn command_uses_arith(model: &Model, index: usize) -> bool {
    let Some(cmd) = model.commands.get(index) else {
        return false;
    };
    let (goal, deadlock) = command_goal(model, cmd);
    scan(
        model,
        goal.as_ref(),
        deadlock,
        false,
        cmd.objective.as_ref(),
    )
    .arith
}

/// `model.commands` の `index` 番目が使う整数のリテラルの最小と最大（なければ `None`。翻訳はしない。
/// 幅に入らないリテラルが「反例なし」を隠していないかを調べる、警告 E0333 の確認の入口。Round 78。B61）。
pub fn command_literal_range(model: &Model, index: usize) -> Option<(i64, i64)> {
    let cmd = model.commands.get(index)?;
    let (goal, deadlock) = command_goal(model, cmd);
    scan(
        model,
        goal.as_ref(),
        deadlock,
        false,
        cmd.objective.as_ref(),
    )
    .lit_range
}

/// `model.commands` の `index` 番目を準備する。範囲外なら `None`。
pub fn prepare_command(model: &Model, index: usize) -> Option<Prepared<'_>> {
    let cmd = model.commands.get(index)?;
    let meta = command_meta(model, cmd);
    let (goal, deadlock) = command_goal(model, cmd);
    Some(prepare_goal_obj(
        model,
        meta,
        goal,
        deadlock,
        None,
        cmd.objective.as_ref(),
    ))
}

/// `model.tests` の `index` 番目を準備する。範囲外なら `None`。
pub fn prepare_test(model: &Model, index: usize) -> Option<Prepared<'_>> {
    let t = model.tests.get(index)?;
    let meta = Meta {
        kind: TaskKind::Test(t.expect),
        index: None,
        name: Some(t.name.clone()),
        scope: t.scope.clone(),
        span: t.span,
        property_span: Some(t.body.span),
        deadlock: false,
        inductive: false,
        suite: t.suite.clone(),
        relation: t.relation.clone(),
    };
    let goal = Goal {
        body: GoalBody::Expr(&t.body),
        negate: t.expect == Expectation::Theorem,
    };
    Some(prepare_goal(model, meta, Some(goal), false, None))
}

/// 性質の関係のテスト（`assert P is … Q`）の、片方だけ（`p_side` なら P、でなければ Q）が成り立つ解があるかを調べる準備をする。
/// 空振りの診断（P だけでも成り立たないのか）に使う。関係のテストでなければ `None`。
pub fn prepare_relation_side(model: &Model, index: usize, p_side: bool) -> Option<Prepared<'_>> {
    let t = model.tests.get(index)?;
    let rel = t.relation.as_ref()?;
    let body: &TExpr = if p_side { &rel.p } else { &rel.q };
    let meta = Meta {
        kind: TaskKind::Test(Expectation::Sat),
        index: None,
        name: Some(t.name.clone()),
        scope: t.scope.clone(),
        span: t.span,
        property_span: Some(body.span),
        deadlock: false,
        inductive: false,
        suite: None,
        relation: None,
    };
    let goal = Goal {
        body: GoalBody::Expr(body),
        negate: false,
    };
    Some(prepare_goal(model, meta, Some(goal), false, None))
}

/// `check` の表明が `P implies Q` の形のときの、前提 `P` の充足可能性の調べもの（Round 31）。
pub struct AntecedentProbe {
    /// 前提が成り立つ解を探す式。`always` や外側の `all` の下にある `P` は、
    /// `eventually (some 変数 | P)` にしてある（「どこかの状態で、どれかの値で成り立つ」）。
    pub body: TExpr,
    /// 元の `P` の位置。
    pub span: Span,
    /// `check` が `unbounded steps` で、無界の検査として解くか（このときは調べない）。
    pub unbounded: bool,
}

/// `check` の表明の `P implies Q`（`always`・外側の `all` を挟んでもよい）から、前提 `P` を取り出す。
/// その形でなければ `None`。
pub fn antecedent_probe(model: &Model, index: usize) -> Option<AntecedentProbe> {
    let cmd = model.commands.get(index)?;
    let whole: &TExpr = match &cmd.kind {
        CommandKind::Check(CheckTarget::Assert(a)) => &model.assert(*a).body,
        CommandKind::Check(CheckTarget::Block(e)) => e,
        _ => return None,
    };
    fn peel<'a>(e: &'a TExpr, decls: &mut Vec<QuantDecl>, always: &mut bool) -> Option<&'a TExpr> {
        match &e.kind {
            TExprKind::Implies(p, _) => Some(p),
            TExprKind::Always(x) => {
                *always = true;
                peel(x, decls, always)
            }
            TExprKind::Quant {
                quant: Quant::All,
                decls: ds,
                body,
            } => {
                decls.extend(ds.iter().cloned());
                peel(body, decls, always)
            }
            TExprKind::And(xs) if xs.len() == 1 => peel(&xs[0], decls, always),
            _ => None,
        }
    }
    let mut decls = Vec::new();
    let mut always = false;
    let p = peel(whole, &mut decls, &mut always)?;
    let span = p.span;
    let mut body = p.clone();
    if !decls.is_empty() {
        body = TExpr::new(
            TExprKind::Quant {
                quant: Quant::Some,
                decls,
                body: Box::new(body),
            },
            Sort::Bool,
            span,
        );
    }
    if always {
        body = TExpr::new(TExprKind::Eventually(Box::new(body)), Sort::Bool, span);
    }
    Some(AntecedentProbe {
        body,
        span,
        unbounded: cmd.scope.unbounded_steps,
    })
}

/// 前提 `body` に（呼んだ述語・関数の中も含めて）出てくる sig の式。空でありうる sig だけ
/// （`one`・`some`・enum の値を除く）。同じ sig は 1 度。`limit` 個まで（追加の求解の費用を抑える。Round 33）。
pub fn antecedent_sigs(model: &Model, body: &TExpr, limit: usize) -> Vec<(SigId, TExpr)> {
    fn go(
        model: &Model,
        e: &TExpr,
        seen: &mut Vec<(bool, u32)>,
        out: &mut Vec<(SigId, TExpr)>,
        limit: usize,
    ) {
        if out.len() >= limit {
            return;
        }
        match &e.kind {
            TExprKind::Sig(s) => {
                let sg = model.sig(*s);
                if sg.mult.is_none() && sg.enum_kind.is_none() && !out.iter().any(|(t, _)| t == s) {
                    out.push((*s, e.clone()));
                }
            }
            TExprKind::CallPred { pred, args } => {
                for a in args {
                    go(model, a, seen, out, limit);
                }
                if !seen.contains(&(true, pred.0)) {
                    seen.push((true, pred.0));
                    go(model, &model.pred(*pred).body, seen, out, limit);
                }
            }
            TExprKind::CallFun { fun, args } => {
                for a in args {
                    go(model, a, seen, out, limit);
                }
                if !seen.contains(&(false, fun.0)) {
                    seen.push((false, fun.0));
                    go(model, &model.fun(*fun).body, seen, out, limit);
                }
            }
            _ => {
                for c in e.children() {
                    go(model, c, seen, out, limit);
                }
            }
        }
    }
    let mut out = Vec::new();
    go(model, body, &mut Vec::new(), &mut out, limit);
    out
}

/// `check` と同じスコープで、前提 `body`（`AntecedentProbe::body`）が成り立つ解を探す準備をする。
pub fn prepare_antecedent<'m>(
    model: &'m Model,
    index: usize,
    body: &'m TExpr,
) -> Option<Prepared<'m>> {
    let cmd = model.commands.get(index)?;
    let mut scope = cmd.scope.clone();
    scope.unbounded_steps = false;
    let meta = Meta {
        kind: TaskKind::Run,
        index: None,
        name: None,
        scope,
        span: cmd.span,
        property_span: Some(body.span),
        deadlock: false,
        inductive: false,
        suite: None,
        relation: None,
    };
    let goal = Goal {
        body: GoalBody::Expr(body),
        negate: false,
    };
    Some(prepare_goal(model, meta, Some(goal), false, None))
}

/// `model.examples` の `index` 番目を準備する。範囲外なら `None`。
/// 代入を境界にして解き、満たせる（`Sat`）なら example は成り立つ。
pub fn prepare_example(model: &Model, index: usize) -> Option<Prepared<'_>> {
    let ex = model.examples.get(index)?;
    let meta = Meta {
        kind: TaskKind::Example,
        index: None,
        name: Some(ex.name.clone()),
        scope: ScopeSpec::default(),
        span: ex.span,
        property_span: Some(ex.body.span),
        deadlock: false,
        inductive: false,
        suite: ex.suite.clone(),
        relation: None,
    };
    let goal = Goal {
        body: GoalBody::Expr(&ex.body),
        negate: false,
    };
    Some(prepare_goal(model, meta, Some(goal), false, Some(ex)))
}

// ---- 求解と復元 ----

impl<'m> Prepared<'m> {
    pub fn model(&self) -> &'m Model {
        self.model
    }

    /// 整数を使うコマンドか。
    /// 充足不能の求解で、証明書用の CNF（`Outcome::cnfs`）を集めるようにする。
    pub fn set_certify(&mut self, on: bool) {
        self.certify = on;
    }

    /// このコマンドが公平性の仮定（`fair action`）を課した翻訳か（時相の `check`・`run` で、`option fairness = off` でない）。
    pub fn fairness_assumed(&self) -> bool {
        self.ready().is_some_and(|r| r.tr.fairness_imposed())
    }

    /// 引数の組ごとの公平性で、整数の引数の組が多い操作（名前, 組の数）。警告 E0424 の材料。
    pub fn fair_int_tuples(&self) -> Vec<(String, usize)> {
        self.ready()
            .map(|r| r.tr.fair_int_tuples().to_vec())
            .unwrap_or_default()
    }

    /// 安全性の `unbounded steps` のコマンドで、公平な操作があるのに公平性を使わなかったか（警告 E0423 の条件）。
    /// 活性の `unbounded steps` は、公平性を仮定して調べる（Round 20）ので、含まない。
    pub fn fairness_ignored(&self) -> bool {
        matches!(&self.state, State::Unbounded(u) if matches!(u.target, UnboundedTarget::Safety(_)))
            && self.model().options.fairness
            && self.model().actions.iter().any(|a| a.fair.is_some())
    }

    pub fn uses_int(&self) -> bool {
        self.uses_int
    }

    /// スコープの上限だと `#X` が桁あふれしうる式（警告 E0332）。
    pub fn card_overflow(&self) -> &[CardOverflow] {
        &self.card_overflow
    }

    /// 無界の検査（`unbounded steps`）か。k を増やす上限を返す（そうでなければ `None`）。
    pub fn unbounded_max_k(&self) -> Option<usize> {
        match &self.state {
            State::Unbounded(u) => Some(u.max_k),
            _ => None,
        }
    }

    /// 無界の検査で、k を増やす上限を決める（1 以上、[`MAX_UNBOUNDED_K`] まで）。ほかのコマンドでは何もしない。
    pub fn set_unbounded_max_k(&mut self, k: usize) {
        if let State::Unbounded(u) = &mut self.state {
            u.max_k = k.clamp(1, MAX_UNBOUNDED_K);
        }
    }

    /// 活性の無界の検査の方式を決める（Round 25）。安全性・ほかのコマンドでは何もしない。
    pub fn set_unbounded_liveness(&mut self, m: UnboundedLiveness) {
        if let State::Unbounded(u) = &mut self.state {
            u.liveness = m;
        }
    }

    /// 確定した範囲（準備できなかったときは `None`）。
    pub fn bounds(&self) -> Option<&Bounds> {
        self.bounds.as_ref()
    }

    /// 対称性の除去を有効にして解くか（`option symmetry` が `on` で、実際に翻訳・求解するコマンドか）。
    /// 結果の `stats.symmetry_breaking` になる。
    pub fn symmetry_breaking(&self) -> bool {
        self.model.options.symmetry
            && match &self.state {
                State::Ready(r) => r.example.is_none(),
                State::Deadlock | State::Inductive(..) | State::Unbounded(_) => true,
                _ => false,
            }
    }

    /// 翻訳したコマンドの、対称性の除去の述語の数（`check deadlock` や準備できなかったコマンドは `None`）。
    pub fn symmetry_predicates(&self) -> Option<usize> {
        match &self.state {
            State::Inductive(base, _) => Some(base.symmetry_preds),
            _ => self.ready().map(|r| r.symmetry_preds),
        }
    }

    /// 時相のコマンドで探す状態の数の上限（`steps`。書かなければ既定）。静的なら `None`。
    pub fn steps(&self) -> Option<usize> {
        self.steps
    }

    /// 目標の論理式（`check` の性質、本体つきの `run`）。
    pub fn goal_expr(&self) -> Option<&'m TExpr> {
        let r = match &self.state {
            State::Inductive(base, _) => base,
            _ => self.ready()?,
        };
        match r.goal.body {
            GoalBody::Expr(e) => Some(e),
            GoalBody::Pred(p) => Some(&self.model.pred(p).body),
            GoalBody::Nothing => None,
        }
    }

    /// 未対応のときの理由。
    pub fn unsupported(&self) -> Option<&[Reason]> {
        match &self.state {
            State::Unsupported(r) => Some(r),
            _ => None,
        }
    }

    fn ready(&self) -> Option<&Ready<'m>> {
        match &self.state {
            State::Ready(r) => Some(r),
            State::Unbounded(u) => Some(&u.probe),
            _ => None,
        }
    }

    /// 回路の入力の数（差分テスト用）。
    pub fn num_inputs(&self) -> usize {
        self.ready().map_or(0, |r| r.tr.c.num_inputs())
    }

    fn gate_val(vals: &[bool], g: Gate) -> bool {
        vals[g.index()] ^ g.is_negated()
    }

    /// 状態 `t` の解。
    fn decode_instance(&self, r: &Ready<'m>, vals: &[bool], t: usize) -> Instance {
        let m = self.model;
        let uni = &r.tr.bounds.universe;
        let mut inst =
            Instance::empty_with_ints(m, uni.root_of.clone(), uni.ints, r.tr.bounds.bits)
                .with_seq(r.tr.bounds.seq)
                .with_strings(uni.strs.clone());
        for (si, mat) in r.tr.sig_mats[t].iter().enumerate() {
            for (tp, g) in mat.iter() {
                if Self::gate_val(vals, g) {
                    inst.sig_members[si][tp[0]] = true;
                }
            }
        }
        for (fi, mat) in r.tr.field_mats[t].iter().enumerate() {
            for (tp, g) in mat.iter() {
                if Self::gate_val(vals, g) {
                    inst.fields[fi].insert(tp);
                }
            }
        }
        inst
    }

    fn decode_params(&self, r: &Ready<'m>, vals: &[bool]) -> Vec<Skolem> {
        let m = self.model;
        let mut sk = Vec::new();
        for (v, mat) in r.params.iter().zip(&r.param_mats) {
            let tuples = mat
                .iter()
                .filter(|(_, g)| Self::gate_val(vals, *g))
                .map(|(t, _)| t);
            sk.push(Skolem {
                var: *v,
                name: m.var(*v).name.clone(),
                value: RelVal::from_tuples(mat.arity(), tuples),
            });
        }
        sk
    }

    fn decode(&self, r: &Ready<'m>, vals: &[bool]) -> (Instance, Vec<Skolem>) {
        (
            self.decode_instance(r, vals, 0),
            self.decode_params(r, vals),
        )
    }

    /// トレースを復元する（ステップの説明はまだ付けない）。戻り先がちょうど 1 つに決まっていなければ `None`。
    fn decode_trace(&self, r: &Ready<'m>, vals: &[bool]) -> Option<Trace> {
        let mut chosen =
            r.tr.loops
                .iter()
                .enumerate()
                .filter(|(_, g)| Self::gate_val(vals, **g))
                .map(|(l, _)| l);
        let loop_to = chosen.next()?;
        if chosen.next().is_some() {
            return None;
        }
        let states = (0..r.tr.states())
            .map(|t| self.decode_instance(r, vals, t))
            .collect();
        Some(Trace {
            states,
            loop_to,
            deadlock: r.deadlock,
            inductive: r.inductive,
            steps: Vec::new(),
        })
    }

    /// 各ステップを、評価器で操作・stutter に結びつける。
    fn label_steps(&self, trace: &mut Trace) -> Result<(), crate::eval::EvalError> {
        let n = trace.states.len();
        let count = if trace.finite() { n - 1 } else { n };
        let mut steps = Vec::with_capacity(count);
        {
            let mut ev = Evaluator::for_trace(self.model, trace);
            for t in 0..count {
                steps.push(if self.model.actions.is_empty() {
                    if ev.vars_unchanged(t) {
                        Step::Stutter
                    } else {
                        Step::Unexplained
                    }
                } else {
                    ev.explain_step(t)?
                });
            }
        }
        trace.steps = steps;
        Ok(())
    }

    /// 入力の割り当てを与えて、（根のゲートの値, 解, 引数の値）を求める。差分テスト用。
    pub fn eval_under(&self, assign: &[bool]) -> Option<(bool, Instance, Vec<Skolem>)> {
        let r = self.ready()?;
        let vals =
            r.tr.c
                .eval_all(&|id| assign.get(id.index()).copied().unwrap_or(false));
        let (inst, sk) = self.decode(r, &vals);
        Some((Self::gate_val(&vals, r.root), inst, sk))
    }

    /// 時相のコマンドで、入力の割り当てを与えて（根のゲートの値, トレース, 引数の値）を求める。差分テスト用。
    /// 戻り先がちょうど 1 つに決まっていない割り当てでは、トレースは `None`（根は偽になる）。
    pub fn eval_under_trace(&self, assign: &[bool]) -> Option<(bool, Option<Trace>, Vec<Skolem>)> {
        let r = self.ready()?;
        r.steps?;
        let vals =
            r.tr.c
                .eval_all(&|id| assign.get(id.index()).copied().unwrap_or(false));
        let trace = self.decode_trace(r, &vals);
        Some((
            Self::gate_val(&vals, r.root),
            trace,
            self.decode_params(r, &vals),
        ))
    }

    /// 評価器だけで「構造の制約・不変条件・目標」が成り立つかを判定する。
    pub fn verify(&self, inst: &Instance, params: &[Skolem]) -> Result<Verdict, String> {
        let Some(r) = self.ready() else {
            return Err("準備できていないコマンドです".into());
        };
        self.verify_ready(r, inst, params, false)
            .map_err(|e| e.to_string())
    }

    /// 評価器だけで、トレースが「構造・不変条件・init・遷移・目標」を満たすかを判定する。
    /// トレースがない（戻り先が決まっていない）割り当ては不成立。
    pub fn verify_trace(
        &self,
        trace: Option<&Trace>,
        params: &[Skolem],
    ) -> Result<Verdict, String> {
        // `check inductive` は、トレースの段階に合う問題で判定する
        let r = match (&self.state, trace.and_then(|t| t.inductive)) {
            (State::Inductive(base, _), Some(InductivePhase::Base)) => Some(&**base),
            (State::Inductive(_, step), Some(InductivePhase::Step)) => Some(&**step),
            _ => self.ready(),
        };
        let Some(r) = r else {
            return Err("準備できていないコマンドです".into());
        };
        let Some(trace) = trace else {
            return Ok(Verdict::fail("ラッソの戻り先が決まっていません".into()));
        };
        self.verify_trace_ready(r, trace, params, false)
            .map_err(|e| e.to_string())
    }

    /// `bounded` なら、評価に時間の上限（`--timeout`）の期限をつける（反例・例を見つけたあとの自己検査用。Round 44）。
    fn verify_ready(
        &self,
        r: &Ready<'m>,
        inst: &Instance,
        params: &[Skolem],
        bounded: bool,
    ) -> Result<Verdict, crate::eval::EvalError> {
        let m = self.model;
        let mut ev = self.evaluator(r, inst);
        if bounded {
            ev = ev.with_deadline();
        }
        if let Some(why) = ev.check_structure(&r.tr.bounds)? {
            return Ok(Verdict::fail(why));
        }
        if let Some(why) = Self::check_example(r, inst) {
            return Ok(Verdict::fail(why));
        }
        if let Some(why) = Self::check_inst(r, inst) {
            return Ok(Verdict::fail(why));
        }
        for f in &m.facts {
            if let FactKind::Invariant(name) = &f.kind
                && !ev.eval_bool(&f.body)?
            {
                return Ok(Verdict::fail(format!(
                    "不変条件{}が成り立っていません",
                    name.as_ref().map_or(String::new(), |n| format!(" {n} "))
                )));
            }
        }
        self.verify_goal(r, &mut ev, params)
    }

    fn verify_trace_ready(
        &self,
        r: &Ready<'m>,
        trace: &Trace,
        params: &[Skolem],
        bounded: bool,
    ) -> Result<Verdict, crate::eval::EvalError> {
        let mut ev = Evaluator::for_trace(self.model, trace).with_fairness(r.tr.fairness_imposed());
        if bounded {
            ev = ev.with_deadline();
        }
        if let Some(pl) = &r.example {
            // `example` は状態 0 だけ（構造・不変条件・init・代入・本体）を調べる
            ev = ev.with_atoms(&pl.atoms);
            if let Some(why) = ev.check_initial_state(&r.tr.bounds)? {
                return Ok(Verdict::fail(why));
            }
            if let Some(why) = Self::check_example(r, &trace.states[0]) {
                return Ok(Verdict::fail(why));
            }
        } else if let Some(why) = Self::check_inst(r, &trace.states[0]) {
            return Ok(Verdict::fail(why));
        } else if let (Some(phase), Some(prop)) = (r.inductive, r.prop) {
            // CTI は、段階ごとの条件を評価器だけで確かめる（目標の `¬P` もその中で確かめる）
            return Ok(match ev.check_inductive_trace(&r.tr.bounds, phase, prop)? {
                Some(why) => Verdict::fail(why),
                None => Verdict::pass(),
            });
        } else if let Some(why) = ev.check_trace(&r.tr.bounds, trace.deadlock)? {
            return Ok(Verdict::fail(why));
        }
        self.verify_goal(r, &mut ev, params)
    }

    /// 解の上で評価する評価器（`example` なら、原子の名前を式に書けるようにする）。
    fn evaluator<'a>(&'a self, r: &Ready<'m>, inst: &'a Instance) -> Evaluator<'a> {
        let ev = Evaluator::new(self.model, inst);
        match &r.example {
            Some(pl) => ev.with_atoms(&pl.atoms),
            None => ev,
        }
    }

    /// `example` の代入が、解の上でちょうど成り立っているか。
    fn check_example(r: &Ready<'m>, inst: &Instance) -> Option<String> {
        let pl = r.example.as_ref()?;
        for (s, set) in &pl.sigs {
            let got: std::collections::BTreeSet<usize> = inst.members(*s).into_iter().collect();
            if &got != set {
                return Some(format!("sig #{} が代入と一致しません", s.index()));
            }
        }
        for (f, set) in &pl.fields {
            let got: std::collections::BTreeSet<Vec<usize>> =
                inst.fields[f.index()].iter().cloned().collect();
            if &got != set {
                return Some(format!("フィールド #{} が代入と一致しません", f.index()));
            }
        }
        None
    }

    /// 部分インスタンス（`inst`）の境界を、解（トレースなら状態 0）が守っているか。
    /// 翻訳が境界を定数として組み込んだことを、評価器とは別の手で確かめる（Round 26）。
    fn check_inst(r: &Ready<'m>, inst: &Instance) -> Option<String> {
        let p = r.tr.bounds.inst.as_ref()?;
        let m = r.tr.model;
        for (i, sg) in m.sigs.iter().enumerate() {
            let s = SigId(i as u32);
            let got: std::collections::BTreeSet<usize> = inst.members(s).into_iter().collect();
            if let Some(a) = p.sig_lo[i].iter().find(|a| !got.contains(a)) {
                return Some(format!(
                    "inst の下界の原子（番号 {a}）が sig {} にありません",
                    sg.name
                ));
            }
            if let Some(h) = &p.sig_hi[i]
                && let Some(a) = got.iter().find(|a| !h.contains(a))
            {
                return Some(format!(
                    "sig {} に、inst の上界の外の原子（番号 {a}）があります",
                    sg.name
                ));
            }
        }
        for (i, fd) in m.fields.iter().enumerate() {
            let got: std::collections::BTreeSet<&Vec<usize>> = inst.fields[i].iter().collect();
            if let Some(t) = p.field_lo[i].iter().find(|t| !got.contains(t)) {
                return Some(format!(
                    "inst の下界の組 {t:?} がフィールド {} にありません",
                    fd.name
                ));
            }
            if let Some(h) = &p.field_hi[i]
                && let Some(t) = got.iter().find(|t| !h.contains(**t))
            {
                return Some(format!(
                    "フィールド {} に、inst の上界の外の組 {t:?} があります",
                    fd.name
                ));
            }
        }
        None
    }

    /// 引数（run pred）と目標。状態 0 で評価する。
    fn verify_goal(
        &self,
        r: &Ready<'m>,
        ev: &mut Evaluator<'_>,
        params: &[Skolem],
    ) -> Result<Verdict, crate::eval::EvalError> {
        let m = self.model;
        ev.set_time(0);
        for p in params {
            let lv = m.var(p.var);
            if let Some(d) = &lv.domain {
                let dom = ev.eval_rel(d)?;
                if !p.value.tuples.is_subset(&dom.tuples) {
                    return Ok(Verdict::fail(format!(
                        "引数 {} が宣言の定義域の外です",
                        p.name
                    )));
                }
            }
            let k = p.value.tuples.len();
            let ok = match lv.decl_mult {
                DeclMult::One => k == 1,
                DeclMult::Lone => k <= 1,
                DeclMult::Some => k >= 1,
                DeclMult::Set => true,
            };
            if !ok {
                return Ok(Verdict::fail(format!(
                    "引数 {} の多重度が破れています",
                    p.name
                )));
            }
            ev.bind(p.var, p.value.clone());
        }
        // 否定を解くときは「定義されていて偽」、そうでなければ「定義されていて真」が成り立つこと
        let negate = r.goal.negate;
        let eval_goal =
            |ev: &mut Evaluator<'_>, e: &TExpr| -> Result<bool, crate::eval::EvalError> {
                if negate {
                    ev.eval_neg(e)
                } else {
                    ev.eval_bool(e)
                }
            };
        let holds = match r.goal.body {
            GoalBody::Nothing => true,
            GoalBody::Expr(e) => eval_goal(ev, e)?,
            GoalBody::Pred(p) => {
                let pd = m.pred(p);
                let vals: Vec<RelVal> = pd
                    .params
                    .iter()
                    .map(|v| {
                        params
                            .iter()
                            .find(|s| s.var == *v)
                            .map_or_else(|| RelVal::empty(1), |s| s.value.clone())
                    })
                    .collect();
                if negate {
                    !disj_ok(&pd.disj_groups, &pd.params, &vals) || ev.eval_neg(&pd.body)?
                } else {
                    disj_ok(&pd.disj_groups, &pd.params, &vals) && ev.eval_bool(&pd.body)?
                }
            }
        };
        if !holds {
            return Ok(Verdict::fail(if r.goal.negate {
                "性質がインスタンスの上で成り立ってしまいます（反例ではありません）".into()
            } else {
                "目標がインスタンスの上で成り立っていません".into()
            }));
        }
        Ok(Verdict::pass())
    }

    fn witness_with(
        &self,
        r: &Ready<'m>,
        ev: &mut Evaluator<'_>,
        params: &[Skolem],
    ) -> Vec<Skolem> {
        let m = self.model;
        ev.set_time(r.goal_time);
        for p in params {
            ev.bind(p.var, p.value.clone());
        }
        let (e, want) = match r.goal.body {
            GoalBody::Expr(e) => (
                e,
                if r.goal.negate {
                    Want::Falsify
                } else {
                    Want::Satisfy
                },
            ),
            GoalBody::Pred(p) => (&m.pred(p).body, Want::Satisfy),
            GoalBody::Nothing => return Vec::new(),
        };
        match ev.find_binding(e, want) {
            Ok(b) => b
                .into_iter()
                .map(|(v, value)| Skolem {
                    var: v,
                    name: m.var(v).name.clone(),
                    value,
                })
                .collect(),
            Err(e) => {
                if e.is_timeout() {
                    uso800_sat::note_post_timeout();
                }
                Vec::new()
            }
        }
    }

    /// CNF にして求解し、SAT なら解を復元して自己検査する。UNSAT なら unsat core（`Outcome::core`）を付ける。
    ///
    /// 時相のコマンドは、`steps` 個の状態で解けたあと、より短い長さを小さい順に試してもっとも短い
    /// トレースを返す（短い長さの求解には `B::default()` の新しいソルバーを使う）。
    pub fn solve<B: SatBackend + Default>(&self, backend: &mut B) -> Outcome {
        match &self.state {
            State::Unsupported(r) => Outcome::plain(OutcomeKind::Unsupported(r.clone()), 0, 0),
            State::Resource(s) => Outcome::plain(OutcomeKind::ResourceLimit(s.clone()), 0, 0),
            State::Ready(r) => self.solve_ready_min(r, backend).0,
            State::Deadlock => self.solve_deadlock(backend),
            State::Inductive(base, step) => self.solve_inductive(base, step, backend),
            State::Unbounded(u) => self.solve_unbounded(u, backend),
            State::Contradiction(s) => Outcome {
                kind: OutcomeKind::Unsat,
                vars: 0,
                clauses: 0,
                core: Some(CoreInfo {
                    must: vec![Group::Sig(*s)],
                    may: Vec::new(),
                    minimal: true,
                }),
                cnfs: Vec::new(),
                circuits: Vec::new(),
                unbounded: None,
                minimized: None,
            },
        }
    }

    /// `Ready` の求解（最短の長さの再探索と、`minimize`・`maximize` の最小化まで）。
    /// 最小化したときは、目的を課した翻訳（`--next` が同じ最適値の別の解を探すのに使う）も返す。
    fn solve_ready_min<B: SatBackend + Default>(
        &self,
        r: &Ready<'m>,
        backend: &mut B,
    ) -> (Outcome, Option<Ready<'m>>) {
        if self.objective.is_some() && self.certify {
            // 「これより小さい解はない」の UNSAT は、証明書の翻訳の検算の対象外
            let reasons = vec![reason(
                "`minimize`・`maximize` には `--certify` を使えません（最小の主張の UNSAT は、証明書の対象にしていません）",
                "`--certify` cannot be used with `minimize`/`maximize` (the UNSAT behind a minimality claim is not covered by certificates)",
            )];
            return (
                Outcome::plain(OutcomeKind::Unsupported(reasons), 0, 0),
                None,
            );
        }
        let first = self.solve_ready(r, backend, true);
        // `example` は状態 0 だけを調べる（短いトレースを探さない）
        let first = match (
            r.steps,
            matches!(first.kind, OutcomeKind::Sat(_)),
            r.example.is_none(),
        ) {
            (Some(n), true, true) => self.shorten::<B>(r, n, first),
            _ => first,
        };
        if self.objective.is_some() && matches!(first.kind, OutcomeKind::Sat(_)) {
            let s = self.minimize::<B>(r, first);
            return (s.outcome, s.ready);
        }
        (first, None)
    }

    /// 最初の解（`solve` と同じ）に続けて、互いに異なる解を合計 `max` 個まで探す。
    /// 解（または決着）が出るたびに `on_solution` を呼ぶ。最初の呼び出しは必ずある。
    ///
    /// 戻り値は「これ以上解がないと確かめられたか」。`max` 個に達して止まったときや、
    /// 決着がつかなかったときは `false`。
    ///
    /// 解の違いは、sig の所属・フィールドの値（時相なら全状態）・ラッソの戻り先で決める。
    /// 次の解は、最初の解と同じ長さ（時相のとき）で探す。`check deadlock` は最初の解だけ。
    pub fn solve_many<B: SatBackend + Default>(
        &self,
        backend: &mut B,
        max: usize,
        mut on_solution: impl FnMut(Outcome),
    ) -> bool {
        let (first, min_ready) = match &self.state {
            State::Ready(r) if self.objective.is_some() => self.solve_ready_min(r, backend),
            _ => (self.solve(backend), None),
        };
        let solved = match &first.kind {
            OutcomeKind::Sat(s) if max > 1 => Some(s.clone()),
            _ => None,
        };
        let min_info = first.minimized.clone();
        on_solution(first);
        let (Some(mut solved), State::Ready(r)) = (solved, &self.state) else {
            return false;
        };
        // 最小化したときは、目的の値が最適（時間切れなら、見つけた値以上）の解だけを探す
        if self.objective.is_some() && min_ready.is_none() {
            return false;
        }
        // 最初の解と同じ長さで、新しいソルバーに解き直す
        let owned;
        let r: &Ready<'m> = match (&solved.trace, r.steps, self.bounds.as_ref()) {
            _ if min_ready.is_some() => {
                owned = min_ready.unwrap();
                &owned
            }
            (Some(t), Some(n), Some(bounds)) if t.states.len() != n => {
                match translate(
                    self.model,
                    bounds,
                    r.goal,
                    Some(t.states.len()),
                    r.example.clone(),
                ) {
                    Ok(x) => {
                        owned = x;
                        &owned
                    }
                    Err(_) => return false,
                }
            }
            _ => r,
        };
        let mut backend = B::default();
        let mut enc = CnfEncoder::new();
        enc.assert_true(&r.tr.c, &mut backend, r.root);
        for _ in 1..max {
            let clause = self.block_clause(r, &mut enc, &mut backend, &solved);
            backend.add_clause(&clause);
            let kind = match backend.solve(&[]) {
                SatResult::Unsat => return true,
                SatResult::Unknown => return false,
                SatResult::Sat => {
                    let vals = r.tr.c.eval_all(&|id| {
                        enc.input_lit(id)
                            .and_then(|l| backend.value(l))
                            .unwrap_or(false)
                    });
                    self.finish_sat(r, &vals)
                }
            };
            let next = match &kind {
                OutcomeKind::Sat(s) => Some(s.clone()),
                _ => None,
            };
            let mut out = Outcome::plain(kind, backend.num_vars(), backend.num_clauses());
            // 目的の値は、この解から数え直す（最適が確かめられているなら、最初の解と同じ値のはず）
            if let (Some(info), Some(s)) = (&min_info, &next) {
                match self.objective_values(s) {
                    Ok(v) if info.proven && v != info.value => {
                        out.kind = OutcomeKind::Internal(format!(
                            "最適と確かめた値 {:?} と、別のインスタンスの目的の値 {v:?} が食い違います",
                            info.value
                        ));
                    }
                    Ok(v) => {
                        let mut i = info.clone();
                        i.value = v;
                        out.minimized = Some(i);
                    }
                    Err(e) => out.kind = OutcomeKind::Internal(e),
                }
            }
            on_solution(out);
            match next {
                Some(s) => solved = s,
                None => return false,
            }
        }
        false
    }

    /// 解 `solved` と違う解だけを許す節（解を決めているゲートのどれかが、いまと違う値になる）。
    /// 解を決めるのは、sig の所属・フィールドのタプル（状態ごと）とラッソの戻り先。
    fn block_clause<B: SatBackend>(
        &self,
        r: &Ready<'m>,
        enc: &mut CnfEncoder,
        backend: &mut B,
        solved: &Solved,
    ) -> Vec<Lit> {
        let states: Vec<&Instance> = match &solved.trace {
            Some(t) => t.states.iter().collect(),
            None => vec![&solved.instance],
        };
        let mut seen: HashSet<Gate> = HashSet::new();
        let mut clause: Vec<Lit> = Vec::new();
        let mut add = |g: Gate, val: bool, enc: &mut CnfEncoder, backend: &mut B| {
            let pos = g.positive();
            if pos == Gate::TRUE.positive() || !seen.insert(pos) {
                return;
            }
            let val = val ^ g.is_negated();
            let l = enc.lit(&r.tr.c, backend, pos);
            clause.push(if val { !l } else { l });
        };
        for (t, inst) in states.iter().enumerate().take(r.tr.states()) {
            for (si, mat) in r.tr.sig_mats[t].iter().enumerate() {
                for (tp, g) in mat.iter() {
                    add(g, inst.sig_members[si][tp[0]], enc, backend);
                }
            }
            for (fi, mat) in r.tr.field_mats[t].iter().enumerate() {
                for (tp, g) in mat.iter() {
                    add(g, inst.fields[fi].contains(&tp), enc, backend);
                }
            }
        }
        if let Some(t) = &solved.trace {
            for (l, &g) in r.tr.loops.iter().enumerate() {
                add(g, l == t.loop_to, enc, backend);
            }
        }
        clause
    }

    /// 長さ `n` で解けた `first` より短いトレースがないか、`1..n` を小さい順に試す。
    fn shorten<B: SatBackend + Default>(&self, r: &Ready<'m>, n: usize, first: Outcome) -> Outcome {
        let (Some(bounds), Some(goal)) = (self.bounds.as_ref(), r.goal_opt()) else {
            return first;
        };
        for len in 1..n {
            let Ok(r2) = translate(self.model, bounds, goal, Some(len), r.example.clone()) else {
                break;
            };
            let mut b = B::default();
            let o = self.solve_ready(&r2, &mut b, false);
            match o.kind {
                OutcomeKind::Unsat => {}
                OutcomeKind::Unknown
                | OutcomeKind::ResourceLimit(_)
                | OutcomeKind::Unsupported(_) => {
                    break;
                }
                _ => return o,
            }
        }
        first
    }

    /// `check inductive`: `base`、`step` の順に解く。どちらかが SAT なら、その CTI を返す。
    /// どちらも UNSAT なら UNSAT（範囲内で帰納的）で、core は両方の段階のものを合わせる。
    fn solve_inductive<B: SatBackend + Default>(
        &self,
        base: &Ready<'m>,
        step: &Ready<'m>,
        backend: &mut B,
    ) -> Outcome {
        let ob = self.solve_ready(base, backend, true);
        if !matches!(ob.kind, OutcomeKind::Unsat) {
            return ob;
        }
        let os = self.solve_ready(step, &mut B::default(), true);
        if !matches!(os.kind, OutcomeKind::Unsat) {
            return os;
        }
        Outcome {
            kind: OutcomeKind::Unsat,
            vars: ob.vars.max(os.vars),
            clauses: ob.clauses.max(os.clauses),
            core: merge_cores(ob.core, os.core),
            cnfs: ob.cnfs.into_iter().chain(os.cnfs).collect(),
            circuits: ob.circuits.into_iter().chain(os.circuits).collect(),
            unbounded: None,
            minimized: None,
        }
    }

    /// 無界の検査（k-帰納法）。`k = 1, 2, …` の順に、base（長さ `k` の道で `P` が破れるか）と
    /// step（長さ `k + 1` の単純な道で、前の `k` 状態が `P` で最後が `¬P` か）を解く。
    ///
    /// - base が充足可能: 反例（いちばん短いトレース。最後の状態が自分に戻る）。評価器で検算してある
    /// - step が充足不能: base（長さ `k` まで反例なし）と合わせて、どの長さのトレースでも成り立つ
    /// - どちらでもなければ `k + 1` へ。`max_k` まで決着しなければ `Undecided`
    ///
    /// 状態の数が有限なので、単純な道の長さは状態の数までしかなく、`k` が状態の数に届けば step は必ず充足不能になる
    /// （`max_k` が十分大きければ必ず決着する）。
    /// 無界の検査の入口。活性で `--liveness auto` のときだけ、2 段で解く（Round 35）。
    ///
    /// 1 段目は k-liveness（k の上限は [`AUTO_KLIVENESS_MAX_K`] か `max_k` の小さいほう）。決着（成り立つ・反例）すればそれを返す。
    /// 決着しない（または k-liveness が使えない仕様）なら、2 段目は再帰の直径で `max_k` まで。答えは方式で変わらない
    /// （どちらも正しい方式で、決着したものを返すだけ）。上限は k という決定的な量なので、同じ入力には同じ結果になる。
    fn solve_unbounded<B: SatBackend + Default>(
        &self,
        u: &UnboundedPlan<'m>,
        backend: &mut B,
    ) -> Outcome {
        let is_live = matches!(u.target, UnboundedTarget::Live(_));
        if !(is_live && u.liveness == UnboundedLiveness::Auto) {
            return self.solve_unbounded_as(u, backend, u.liveness, u.max_k);
        }
        let first = self.solve_unbounded_as(
            u,
            backend,
            UnboundedLiveness::KLiveness,
            u.max_k.min(AUTO_KLIVENESS_MAX_K),
        );
        // 決着しなかった（k の上限）か、k-liveness が使えない仕様。求解の打ち切り（時間・予算）は、ここには入れない
        let undecided = match first.kind {
            OutcomeKind::Unsupported(_) => true,
            OutcomeKind::ResourceLimit(_) => first
                .unbounded
                .is_some_and(|i| i.verdict == UnboundedVerdict::Undecided),
            _ => false,
        };
        if !undecided {
            return first;
        }
        let mut second = self.solve_unbounded_as(
            u,
            &mut B::default(),
            UnboundedLiveness::RecurrenceDiameter,
            u.max_k,
        );
        if let OutcomeKind::ResourceLimit(m) = &mut second.kind {
            *m = m.replace(AUTO_HINT, "");
        }
        if let Some(i) = second.unbounded.as_mut() {
            // 2 つの方式を試した、という印（決着しなければ、メッセージは「両方を試した」になる）
            i.requested_k_liveness = true;
            // 決着しなかったときの方式の名前は、`--liveness k-liveness` で決着しなかったときと同じ
            if i.verdict == UnboundedVerdict::Undecided {
                i.method = UnboundedMethod::KLiveness;
            }
        }
        second
    }

    fn solve_unbounded_as<B: SatBackend + Default>(
        &self,
        u: &UnboundedPlan<'m>,
        backend: &mut B,
        liveness: UnboundedLiveness,
        max_k: usize,
    ) -> Outcome {
        let Some(bounds) = self.bounds.as_ref() else {
            return Outcome::plain(
                OutcomeKind::Internal("スコープが決まっていません".into()),
                0,
                0,
            );
        };
        let (prop, live) = match u.target {
            UnboundedTarget::Safety(prop) => (Some(prop), None),
            UnboundedTarget::Live(l) => (None, Some(l)),
        };
        let kl_requested = live.is_some() && liveness == UnboundedLiveness::KLiveness;
        // 方式の名前は、決着をつけたもの。k-liveness を頼まれても、反例（輪つきの base）と再帰の直径で決着したものは
        // `recurrence-diameter`。決着せず（どちらも試した）のときだけ `k-liveness`
        let method = if kl_requested {
            UnboundedMethod::KLiveness
        } else if live.is_some() {
            UnboundedMethod::RecurrenceDiameter
        } else {
            UnboundedMethod::KInduction
        };
        let info = |verdict, vacuous| {
            let decided_by_diameter = kl_requested
                && matches!(
                    verdict,
                    UnboundedVerdict::Holds { .. } | UnboundedVerdict::Violated { .. }
                );
            Some(UnboundedInfo {
                method: if decided_by_diameter {
                    UnboundedMethod::RecurrenceDiameter
                } else {
                    method
                },
                verdict,
                max_k,
                vacuous,
                k_liveness: None,
                requested_k_liveness: kl_requested,
            })
        };
        let mut cnfs: Vec<Cnf> = Vec::new();
        let mut circuits: Vec<String> = Vec::new();
        let (mut vars, mut clauses) = (0usize, 0usize);
        let mut first = true;
        // k-liveness は、強い公平性の対象の数が多いと使えない（推測の組み合わせを 1 つずつ調べるため）
        let mut kl_strong: Option<usize> = None;
        if let (Some(l), true) = (live, kl_requested) {
            match translate_kl(
                self.model,
                bounds,
                l,
                2,
                KlSpec {
                    rounds: 0,
                    rot: 0,
                    guess: 0,
                },
                true,
            ) {
                Ok((_, _, strong)) if strong > KLIVENESS_MAX_STRONG => {
                    return Outcome::plain(
                        OutcomeKind::Unsupported(vec![reason(
                            &format!(
                                "k-liveness は、強い公平性の対象（`strong fair action` の引数の組ごと）が {KLIVENESS_MAX_STRONG} 個までの仕様にだけ使えます（この仕様は {strong} 個）。`--liveness recurrence-diameter` を使うか、スコープ（原子の数）を小さくしてください"
                            ),
                            &format!(
                                "k-liveness supports at most {KLIVENESS_MAX_STRONG} strong-fairness items (`strong fair action` per argument tuple); this spec has {strong}. Use `--liveness recurrence-diameter` or a smaller scope"
                            ),
                        )]),
                        0,
                        0,
                    );
                }
                Ok((_, _, strong)) => kl_strong = Some(strong),
                Err(e) => return Outcome::plain(trans_error(e), 0, 0),
            }
        }
        for k in 1..=max_k {
            // 安全性の base は最後の状態が自分に戻る道。活性の base は、輪の戻り先が自由なラッソ（公平性の仮定つき）
            let mode = if live.is_some() {
                LoopMode::Free
            } else {
                LoopMode::Fixed(k - 1)
            };
            let rb = match translate_with(self.model, bounds, u.goal, Some(k), None, mode) {
                Ok(r) => r,
                Err(e) => return Outcome::plain(trans_error(e), vars, clauses),
            };
            let mut ob = if std::mem::take(&mut first) {
                self.solve_ready(&rb, backend, false)
            } else {
                self.solve_ready(&rb, &mut B::default(), false)
            };
            vars = vars.max(ob.vars);
            clauses = clauses.max(ob.clauses);
            match ob.kind {
                OutcomeKind::Unsat => {
                    cnfs.append(&mut ob.cnfs);
                    circuits.append(&mut ob.circuits);
                }
                OutcomeKind::Sat(_) => {
                    ob.unbounded = info(UnboundedVerdict::Violated { k }, false);
                    return ob;
                }
                _ => return ob,
            }
            let rs = match (prop, live) {
                (Some(prop), _) => translate_unbounded_step(self.model, bounds, prop, k),
                (None, Some(l)) => translate_live_path(self.model, bounds, l, k + 1),
                (None, None) => unreachable!("対象は安全性か活性のどちらか"),
            };
            let rs = match rs {
                Ok(r) => r,
                Err(e) => return Outcome::plain(trans_error(e), vars, clauses),
            };
            let mut os = self.solve_ready(&rs, &mut B::default(), false);
            vars = vars.max(os.vars);
            clauses = clauses.max(os.clauses);
            match os.kind {
                OutcomeKind::Unsat => {
                    cnfs.append(&mut os.cnfs);
                    circuits.append(&mut os.circuits);
                    let vacuous = self.premises_unsat::<B>(bounds);
                    return Outcome {
                        kind: OutcomeKind::Unsat,
                        vars,
                        clauses,
                        core: None,
                        cnfs,
                        circuits,
                        unbounded: info(UnboundedVerdict::Holds { k }, vacuous),
                        minimized: None,
                    };
                }
                OutcomeKind::Sat(_) => {}
                _ => return os,
            }
            // k-liveness（Round 25）: 輪の回数の上限 `K = k - 1`、帰納法の深さ `d = k`。強い公平性の推測 `g` の組み合わせごとに、
            // 証拠を数える順序を回して、どれかで示せればよい。すべての組み合わせで示せたときだけ「成り立つ」
            if let (Some(l), UnboundedMethod::KLiveness) = (live, method) {
                let (rounds, depth) = (k - 1, k);
                let strong = kl_strong.unwrap_or(0);
                let mut kl_cnfs: Vec<Cnf> = Vec::new();
                let mut kl_circuits: Vec<String> = Vec::new();
                let mut proved = true;
                'guesses: for guess in 0..(1u64 << strong) {
                    let mut rot = 0;
                    let mut rots = 1;
                    let mut found = false;
                    while rot < rots {
                        let spec = KlSpec { rounds, rot, guess };
                        let (rb, c, _) =
                            match translate_kl(self.model, bounds, l, depth, spec, true) {
                                Ok(r) => r,
                                Err(e) => return Outcome::plain(trans_error(e), vars, clauses),
                            };
                        rots = c.max(1);
                        let mut okb = self.solve_ready(&rb, &mut B::default(), false);
                        vars = vars.max(okb.vars);
                        clauses = clauses.max(okb.clauses);
                        match okb.kind {
                            OutcomeKind::Unsat => {
                                let (rs, _, _) = match translate_kl(
                                    self.model,
                                    bounds,
                                    l,
                                    depth + 1,
                                    spec,
                                    false,
                                ) {
                                    Ok(r) => r,
                                    Err(e) => {
                                        return Outcome::plain(trans_error(e), vars, clauses);
                                    }
                                };
                                let mut oks = self.solve_ready(&rs, &mut B::default(), false);
                                vars = vars.max(oks.vars);
                                clauses = clauses.max(oks.clauses);
                                match oks.kind {
                                    OutcomeKind::Unsat => {
                                        kl_cnfs.append(&mut okb.cnfs);
                                        kl_circuits.append(&mut okb.circuits);
                                        kl_cnfs.append(&mut oks.cnfs);
                                        kl_circuits.append(&mut oks.circuits);
                                        found = true;
                                        break;
                                    }
                                    OutcomeKind::Sat(_) => {}
                                    _ => return oks,
                                }
                            }
                            OutcomeKind::Sat(_) => {}
                            _ => return okb,
                        }
                        rot += 1;
                    }
                    if !found {
                        proved = false;
                        break 'guesses;
                    }
                }
                if proved {
                    cnfs.append(&mut kl_cnfs);
                    circuits.append(&mut kl_circuits);
                    let vacuous = self.premises_unsat::<B>(bounds);
                    let mut i = info(UnboundedVerdict::Holds { k }, vacuous);
                    if let Some(i) = i.as_mut() {
                        i.method = UnboundedMethod::KLiveness;
                        i.k_liveness = Some(KLivenessProof {
                            rounds,
                            depth,
                            guesses: 1 << strong,
                        });
                    }
                    return Outcome {
                        kind: OutcomeKind::Unsat,
                        vars,
                        clauses,
                        core: None,
                        cnfs,
                        circuits,
                        unbounded: i,
                        minimized: None,
                    };
                }
            }
        }
        let msg = format!(
            "k の上限（{}）まで試しましたが、無界の決着がつきませんでした（長さ {} までのトレースでは反例なし）{}",
            max_k,
            max_k,
            if live.is_some() && !kl_requested {
                AUTO_HINT
            } else {
                ""
            }
        );
        let mut o = Outcome::plain(OutcomeKind::ResourceLimit(msg), vars, clauses);
        o.unbounded = info(UnboundedVerdict::Undecided, false);
        o
    }

    /// 前提（構造・`invariant`・`init`）だけで充足不能か（初期状態が 1 つもないと、安全性は空振りで成り立つ）。
    fn premises_unsat<B: SatBackend + Default>(&self, bounds: &Bounds) -> bool {
        let goal = Goal {
            body: GoalBody::Nothing,
            negate: false,
        };
        match translate_with(self.model, bounds, goal, Some(1), None, LoopMode::Fixed(0)) {
            Ok(r) => {
                let mut b = B::default();
                matches!(self.solve_ready(&r, &mut b, false).kind, OutcomeKind::Unsat)
            }
            Err(_) => false,
        }
    }

    fn solve_deadlock<B: SatBackend + Default>(&self, backend: &mut B) -> Outcome {
        let (Some(bounds), Some(n)) = (self.bounds.as_ref(), self.steps) else {
            return Outcome::plain(
                OutcomeKind::Internal("スコープが決まっていません".into()),
                0,
                0,
            );
        };
        let mut last = Outcome::plain(OutcomeKind::Unsat, 0, 0);
        let mut cnfs: Vec<Cnf> = Vec::new();
        let mut circuits: Vec<String> = Vec::new();
        // まず自明でない行き止まり（引数の範囲が空でない）を探し、なければ空も許して探す
        let passes: &[bool] = if deadlock_roots(self.model).is_empty() {
            &[false]
        } else {
            &[true, false]
        };
        let mut first = true;
        for &strict in passes {
            for k in 0..n {
                let r = match translate_deadlock(self.model, bounds, k, strict) {
                    Ok(r) => r,
                    Err(e) => return Outcome::plain(trans_error(e), 0, 0),
                };
                // 行き止まりの検査には core を付けない（長さごとの検査の寄せ集めなので、1 つの原因にならない）
                let mut o = if first {
                    first = false;
                    self.solve_ready(&r, backend, false)
                } else {
                    self.solve_ready(&r, &mut B::default(), false)
                };
                match o.kind {
                    OutcomeKind::Unsat => {
                        cnfs.append(&mut o.cnfs);
                        circuits.append(&mut o.circuits);
                        last = o;
                    }
                    _ => return o,
                }
            }
        }
        last.cnfs = cnfs;
        last.circuits = circuits;
        last
    }

    /// 回路を CNF にして、まとまりごとのセレクタ変数で包む。返すのは（変換器、（まとまり、セレクタ）の列）。
    /// セレクタをすべて assumption に入れて解けば、全部の制約を課したことになる。
    fn encode<B: SatBackend>(
        &self,
        r: &Ready<'m>,
        backend: &mut B,
    ) -> (CnfEncoder, Vec<(Group, Lit)>) {
        let mut enc = CnfEncoder::new();
        enc.assert_true(&r.tr.c, backend, r.hard);
        let mut sels = Vec::with_capacity(r.groups.len());
        for &(grp, g) in &r.groups {
            if g == Gate::TRUE {
                continue;
            }
            let sel = backend.new_var();
            enc.assert_guarded(&r.tr.c, backend, g, Some(sel));
            sels.push((grp, sel));
        }
        (enc, sels)
    }

    /// 求解する。まず制約をそのまま課して解く（SAT の解はセレクタの有無に左右されない）。
    /// `Unsat` で `want_core` のときだけ、新しいソルバーにまとまりごとのセレクタつきで入れ直して core を求める。
    fn solve_ready<B: SatBackend + Default>(
        &self,
        r: &Ready<'m>,
        backend: &mut B,
        want_core: bool,
    ) -> Outcome {
        if r.order_fixed {
            return self.solve_order_fixed(r, backend, want_core);
        }
        self.solve_plain(r, backend, want_core)
    }

    /// 順序を固定した翻訳の求解。まず固定した翻訳で解く（解が見つかれば、それが答え）。
    ///
    /// 充足不能のとき、core（`want_core`）や証明書（`certify`）が要るなら、固定なしの翻訳で解き直す。
    /// 固定すると順序の `invariant` が常に真になり、「`invariant` が必要か」を判定できなくなるので、
    /// core と証明書は、固定なしのとき（Round 19 まで）とまったく同じ手順で求める。
    /// 固定ありとなしで、解があるかどうかは同じ（`symmetry::fix_orders` の健全さ）。
    fn solve_order_fixed<B: SatBackend + Default>(
        &self,
        r: &Ready<'m>,
        backend: &mut B,
        want_core: bool,
    ) -> Outcome {
        // 証明書は固定なしの翻訳の CNF にする（固定した式の証明書を、仕様の翻訳と結びつける検査は作らない）
        let certify = self.certify;
        let fixed = if certify {
            None
        } else {
            let f = self.solve_plain(r, backend, false);
            if !matches!(f.kind, OutcomeKind::Unsat) || !want_core {
                return f;
            }
            Some(f)
        };
        match self.unfixed_of(r) {
            Some(u) => {
                let mut b = B::default();
                let mut o = self.solve_plain(&u, &mut b, want_core);
                if let (Some(f), OutcomeKind::Unsat) = (&fixed, &o.kind) {
                    // 変数・節の数は、固定した翻訳のもの（実際に判定に使った式の大きさ）を報告する
                    o.vars = f.vars;
                    o.clauses = f.clauses;
                }
                o
            }
            None => self.solve_plain(r, backend, want_core),
        }
    }

    /// 順序を固定した翻訳 `r` の、固定しない版（固定していなければ `None`）。
    fn unfixed_of(&self, r: &Ready<'m>) -> Option<Ready<'m>> {
        if !r.order_fixed {
            return None;
        }
        let (bounds, goal) = (self.bounds.as_ref()?, r.goal_opt()?);
        translate_fixing(
            self.model,
            bounds,
            goal,
            r.steps,
            r.example.clone(),
            LoopMode::Free,
            false,
        )
        .ok()
    }

    fn solve_plain<B: SatBackend + Default>(
        &self,
        r: &Ready<'m>,
        backend: &mut B,
        want_core: bool,
    ) -> Outcome {
        let mut enc = CnfEncoder::new();
        enc.assert_true(&r.tr.c, backend, r.root);
        // `check`（目標を否定して解く）は「反例なし」になることが多く、そのときは core のために、
        // セレクタつきで解き直すことになる。そこで先にセレクタつきで解き、充足不能ならその解き直しを
        // 流用して、制約をそのまま課した求解を省く。充足可能なら、これまでと同じ解を得るために、
        // セレクタなしで解き直す（SAT の解はセレクタの有無に左右されない）。
        let mut with_sel: Option<(B, Vec<(Group, Lit)>)> = None;
        let res = if want_core && r.goal.negate {
            let mut b2 = B::default();
            let (_, sels) = self.encode(r, &mut b2);
            let assumps: Vec<Lit> = sels.iter().map(|x| x.1).collect();
            match b2.solve(&assumps) {
                SatResult::Unsat => {
                    with_sel = Some((b2, sels));
                    SatResult::Unsat
                }
                SatResult::Unknown => SatResult::Unknown,
                SatResult::Sat => backend.solve(&[]),
            }
        } else {
            backend.solve(&[])
        };
        let mut core = None;
        let mut cnfs = Vec::new();
        let mut circuits = Vec::new();
        let kind = match res {
            SatResult::Unsat => {
                if self.certify {
                    // ソルバーが見たのと同じ式を、記録用のバックエンドに流し込み直す（変換は決まった順で行う）
                    let mut rec = ClauseRecorder::new();
                    let mut enc2 = CnfEncoder::new();
                    enc2.assert_true(&r.tr.c, &mut rec, r.root);
                    if rec.num_vars() != backend.num_vars()
                        || rec.num_clauses() != backend.num_clauses()
                    {
                        return Outcome::plain(
                            OutcomeKind::Internal(
                                "証明書用に作り直した CNF が、ソルバーに渡した CNF と一致しません"
                                    .into(),
                            ),
                            backend.num_vars(),
                            backend.num_clauses(),
                        );
                    }
                    circuits.push(crate::cert_export::export_cone(&r.tr.c, r.root, &enc2));
                    cnfs.push(rec.into_cnf());
                }
                if want_core {
                    let (mut b2, sels) = match with_sel {
                        Some(x) => x,
                        None => {
                            let mut b2 = B::default();
                            let (_, sels) = self.encode(r, &mut b2);
                            let assumps: Vec<Lit> = sels.iter().map(|x| x.1).collect();
                            // 全部を課した求解は、さきほどと同じく充足不能のはず（そうでなければ core は出さない）
                            if b2.solve(&assumps) != SatResult::Unsat {
                                return Outcome {
                                    kind: OutcomeKind::Unsat,
                                    vars: backend.num_vars(),
                                    clauses: backend.num_clauses(),
                                    core: None,
                                    cnfs,
                                    circuits,
                                    unbounded: None,
                                    minimized: None,
                                };
                            }
                            (b2, sels)
                        }
                    };
                    core = analyze_core(&mut b2, &sels, &r.tr.exclusive_fields);
                }
                OutcomeKind::Unsat
            }
            SatResult::Unknown => OutcomeKind::Unknown,
            SatResult::Sat => {
                let vals = r.tr.c.eval_all(&|id| {
                    enc.input_lit(id)
                        .and_then(|l| backend.value(l))
                        .unwrap_or(false)
                });
                self.finish_sat(r, &vals)
            }
        };
        Outcome {
            kind,
            vars: backend.num_vars(),
            clauses: backend.num_clauses(),
            core,
            cnfs,
            circuits,
            unbounded: None,
            minimized: None,
        }
    }

    /// core の検算（テスト・開発用）。静的・時相の `check` / `run`（`Ready`）だけを調べ、ほかは `Ok`。
    ///
    /// 新しいソルバーに、まとまりごとのセレクタつきで制約を入れ直し、
    /// 1. `core` の要素だけを仮定して充足不能であること（本当に矛盾していること）
    /// 2. `core.minimal` なら、どの要素を 1 つ外しても充足可能であること（最小であること）
    /// 3. `must` の要素は、それだけを外すと充足可能になり、`may` の要素は、外してもまだ充足不能であること
    ///
    /// を確かめる。破れていれば、その内容を `Err` で返す。
    pub fn audit_core<B: SatBackend + Default>(&self, core: &CoreInfo) -> Result<(), String> {
        let State::Ready(r) = &self.state else {
            return Ok(());
        };
        // core は固定なしの翻訳で求めたもの（`solve_order_fixed`）なので、検算も固定なしの翻訳で行う
        let owned;
        let r: &Ready<'m> = match self.unfixed_of(r) {
            Some(u) => {
                owned = u;
                &owned
            }
            None => r,
        };
        let mut b = B::default();
        let (_, sels) = self.encode(r, &mut b);
        let members: Vec<(Group, Lit)> = core
            .must
            .iter()
            .chain(&core.may)
            .map(|g| {
                sels.iter()
                    .find(|(h, _)| h == g)
                    .copied()
                    .ok_or_else(|| format!("core の要素 {g:?} が制約の中にありません"))
            })
            .collect::<Result<_, _>>()?;
        let lits: Vec<Lit> = members.iter().map(|x| x.1).collect();
        if b.solve(&lits) != SatResult::Unsat {
            return Err(format!("core {members:?} だけでは矛盾していません"));
        }
        if core.minimal {
            for (k, (g, _)) in members.iter().enumerate() {
                let rest: Vec<Lit> = lits
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| i != k)
                    .map(|(_, &l)| l)
                    .collect();
                if b.solve(&rest) == SatResult::Unsat {
                    return Err(format!("最小と言っているが、{g:?} を外しても矛盾している"));
                }
            }
        }
        // 前提だけで矛盾する空振りのときは、目標を除いた前提の中で考える
        let vacuous = core.premises_only();
        let universe: Vec<(Group, Lit)> = sels
            .iter()
            .copied()
            .filter(|(g, _)| !(vacuous && *g == Group::Goal))
            .collect();
        for (is_must, g) in core
            .must
            .iter()
            .map(|g| (true, g))
            .chain(core.may.iter().map(|g| (false, g)))
        {
            let others: Vec<Lit> = universe
                .iter()
                .filter(|(h, _)| h != g)
                .map(|x| x.1)
                .collect();
            let sat = b.solve(&others) == SatResult::Sat;
            if sat != is_must {
                return Err(format!(
                    "{g:?} は {} のはずが、これだけを外すと{}",
                    if is_must { "must" } else { "may" },
                    if sat {
                        "充足可能になる"
                    } else {
                        "矛盾が残る"
                    }
                ));
            }
        }
        Ok(())
    }

    fn finish_sat(&self, r: &Ready<'m>, vals: &[bool]) -> OutcomeKind {
        // 根のゲートが本当に真か（CNF の取り違えを検出）
        if !Self::gate_val(vals, r.root) {
            return OutcomeKind::Internal(
                "SAT ソルバーの答えが回路の根を満たしていません（CNF 変換の不整合）".into(),
            );
        }
        if r.step_only {
            // 無界の検査の step。決着に使うのは「充足可能か」だけ（解の検算・復元はしない）
            return OutcomeKind::Sat(Box::new(Solved {
                instance: self.decode_instance(r, vals, 0),
                trace: None,
                params: Vec::new(),
                witness: Vec::new(),
            }));
        }
        if r.steps.is_some() {
            return self.finish_sat_trace(r, vals);
        }
        let (inst, params) = self.decode(r, vals);
        // 期限に達したら、自己検査は省く（SAT の答えは回路の根で確かめ済み。判定は失わない。Round 44）
        match self.verify_ready(r, &inst, &params, true) {
            Ok(v) if v.ok => self.sat_with_witness(r, inst, params),
            Err(e) if e.is_timeout() => {
                uso800_sat::note_post_timeout();
                self.sat_with_witness(r, inst, params)
            }
            Ok(v) => OutcomeKind::Internal(format!(
                "自己検査に失敗しました（翻訳器の不整合）: {}",
                v.reason
            )),
            Err(e) => OutcomeKind::Internal(format!("自己検査で評価できませんでした: {e}")),
        }
    }

    fn sat_with_witness(&self, r: &Ready<'m>, inst: Instance, params: Vec<Skolem>) -> OutcomeKind {
        let mut ev = self.evaluator(r, &inst).with_deadline();
        let witness = self.witness_with(r, &mut ev, &params);
        OutcomeKind::Sat(Box::new(Solved {
            instance: inst,
            trace: None,
            params,
            witness,
        }))
    }

    fn finish_sat_trace(&self, r: &Ready<'m>, vals: &[bool]) -> OutcomeKind {
        let Some(mut trace) = self.decode_trace(r, vals) else {
            return OutcomeKind::Internal("ラッソの戻り先が 1 つに決まっていません".into());
        };
        let params = self.decode_params(r, vals);
        match self.verify_trace_ready(r, &trace, &params, true) {
            Ok(v) if v.ok => {}
            Err(e) if e.is_timeout() => uso800_sat::note_post_timeout(),
            Ok(v) => {
                return OutcomeKind::Internal(format!(
                    "自己検査に失敗しました（翻訳器の不整合）: {}",
                    v.reason
                ));
            }
            Err(e) => {
                return OutcomeKind::Internal(format!("自己検査で評価できませんでした: {e}"));
            }
        }
        // `example` は遷移を課さないので、ステップの説明はしない
        if r.example.is_none()
            && let Err(e) = self.label_steps(&mut trace)
        {
            return OutcomeKind::Internal(format!("遷移の説明で評価できませんでした: {e}"));
        }
        let witness = {
            let mut ev = Evaluator::for_trace(self.model, &trace).with_deadline();
            if let Some(pl) = &r.example {
                ev = ev.with_atoms(&pl.atoms);
            }
            self.witness_with(r, &mut ev, &params)
        };
        OutcomeKind::Sat(Box::new(Solved {
            instance: trace.states[0].clone(),
            trace: Some(Box::new(trace)),
            params,
            witness,
        }))
    }

    /// 回路そのもの（統計やデバッグ用）。
    pub fn circuit(&self) -> Option<&Circuit> {
        self.ready().map(|r| &r.tr.c)
    }
}

impl<'m> Ready<'m> {
    fn goal_opt(&self) -> Option<Goal<'m>> {
        (!self.deadlock).then_some(self.goal)
    }
}

// ---- unsat core ----

/// `check inductive` の 2 つの段階の core を 1 つにまとめる。
///
/// 要素は、どちらかの段階で `must` なら `must`、そうでなければ `may`。
/// 目標（`Goal`）は、どちらの段階の core にも入っているときだけ残す。
/// どちらかの段階が前提だけで矛盾していた（`premises_only`）なら、まとめた core にも `Goal` を入れない
/// （空振りの警告を出せるように）。どちらかの core が取れなかったら、まとめた core も取れない。
fn merge_cores(a: Option<CoreInfo>, b: Option<CoreInfo>) -> Option<CoreInfo> {
    let (a, b) = (a?, b?);
    let vacuous = a.premises_only() || b.premises_only();
    let mut must: Vec<Group> = Vec::new();
    let mut may: Vec<Group> = Vec::new();
    for g in a.must.iter().chain(&b.must) {
        if !must.contains(g) {
            must.push(*g);
        }
    }
    for g in a.may.iter().chain(&b.may) {
        if !must.contains(g) && !may.contains(g) {
            may.push(*g);
        }
    }
    if vacuous {
        must.retain(|g| *g != Group::Goal);
        may.retain(|g| *g != Group::Goal);
    }
    Some(CoreInfo {
        must,
        may,
        minimal: a.minimal && b.minimal,
    })
}

/// 仮定の部分集合 `subset`（`sels` の添字）だけで解いた結果。
enum Trial {
    /// 充足不能。値は、矛盾に関わった仮定の添字（昇順）。
    Unsat(Vec<usize>),
    Sat,
    Unknown,
}

fn trial<B: SatBackend>(
    backend: &mut B,
    sels: &[(Group, Lit)],
    subset: &[usize],
    locked: &[usize],
) -> Trial {
    // 外せない制約は、いつも仮定に入れる
    let mut all: Vec<usize> = subset.to_vec();
    all.extend(locked.iter().copied().filter(|i| !subset.contains(i)));
    all.sort_unstable();
    let assumps: Vec<Lit> = all.iter().map(|&i| sels[i].1).collect();
    match backend.solve(&assumps) {
        SatResult::Sat => Trial::Sat,
        SatResult::Unknown => Trial::Unknown,
        SatResult::Unsat => Trial::Unsat(last_core(backend, sels, &all)),
    }
}

/// 直前の `Unsat` の core を、`subset` の中の添字（昇順）で返す。取れなければ `subset` 全体。
fn last_core<B: SatBackend>(backend: &B, sels: &[(Group, Lit)], subset: &[usize]) -> Vec<usize> {
    let Some(core) = backend.unsat_core() else {
        return subset.to_vec();
    };
    let lits: HashSet<Lit> = core.into_iter().collect();
    subset
        .iter()
        .copied()
        .filter(|&i| lits.contains(&sels[i].1))
        .collect()
}

/// 全部の制約を課して `Unsat` だった直後に呼び、矛盾の原因を求める。
///
/// 1. 目標を外した「前提だけ」で解く。まだ `Unsat` なら、前提だけで矛盾している（空振り）。
///    そのときは目標を含まない core から始める
/// 2. core が `MINIMIZE_LIMIT` 以下なら、1 つずつ外して解き、削除による最小化をする（目標を最初に外してみる）
/// 3. 最小化した（または最初の）core の各要素 e について、「e だけを外して他を全部仮定」して解く。
///    `Sat` なら e はどの矛盾にも必ず入る（`must`）。そうでなければ `may`
fn analyze_core<B: SatBackend>(
    backend: &mut B,
    sels: &[(Group, Lit)],
    exclusive_fields: &std::collections::BTreeSet<crate::model::FieldId>,
) -> Option<CoreInfo> {
    // 多重度を前提にした整数の形（B41）を使ったフィールドの制約は、外すと意味がずれるので、外さずに必ず core に残す
    let locked: Vec<usize> = (0..sels.len())
        .filter(|&i| matches!(sels[i].0, Group::Field(f) if exclusive_fields.contains(&f)))
        .collect();
    if !backend.capabilities().unsat_core {
        return None;
    }
    let all: Vec<usize> = (0..sels.len()).collect();
    let mut cur = last_core(backend, sels, &all);
    let goal = sels.iter().position(|(g, _)| *g == Group::Goal);
    // must の判定に使う全体。前提だけで矛盾する（空振り）なら、目標を除いた前提だけで考える。
    // 目標を含めると、目標が一部の前提の代わりになり、本当は欠かせない前提が may に見えてしまう
    let mut universe = all.clone();
    if let Some(gi) = goal {
        let premises: Vec<usize> = all.iter().copied().filter(|&i| i != gi).collect();
        if let Trial::Unsat(c) = trial(backend, sels, &premises, &locked) {
            cur = c;
            universe = premises;
        }
    }
    // 外せない制約は、証明に使われなくても core に残す
    for &l in &locked {
        if !cur.contains(&l) {
            cur.push(l);
        }
    }
    let minimal = cur.len() <= MINIMIZE_LIMIT;
    if minimal {
        // 目標を最初に外してみる（前提だけで矛盾するなら、目標を含まない原因を優先する）
        if let Some(gi) = goal
            && let Some(p) = cur.iter().position(|&i| i == gi)
        {
            let x = cur.remove(p);
            cur.insert(0, x);
        }
        let mut i = 0;
        while i < cur.len() {
            if locked.contains(&cur[i]) {
                i += 1;
                continue;
            }
            let rest: Vec<usize> = cur
                .iter()
                .enumerate()
                .filter(|&(k, _)| k != i)
                .map(|(_, &x)| x)
                .collect();
            match trial(backend, sels, &rest, &locked) {
                Trial::Unsat(c) => {
                    // 順序（目標が先頭）を保って、core に残った要素だけにする
                    cur = rest.into_iter().filter(|x| c.contains(x)).collect();
                }
                _ => i += 1,
            }
        }
    }
    cur.sort_unstable();
    let (mut must, mut may) = (Vec::new(), Vec::new());
    for &e in &cur {
        if locked.contains(&e) {
            must.push(sels[e].0);
            continue;
        }
        let others: Vec<usize> = universe.iter().copied().filter(|&i| i != e).collect();
        match trial(backend, sels, &others, &locked) {
            Trial::Sat => must.push(sels[e].0),
            _ => may.push(sels[e].0),
        }
    }
    Some(CoreInfo { must, may, minimal })
}
