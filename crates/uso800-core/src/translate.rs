//! 型付き IR（`Model`）→ ブール行列・回路への翻訳（構造・時相・整数。文字列は未対応）。
//!
//! 境界の作り方は Kodkod 型（docs/research/02-sat-encoding.md §1〜§2）:
//! 下限のタプルは TRUE、自由なタプルは新しい入力、上限の外は FALSE（セルを持たない）。
//!
//! 量化子は、範囲の行列の FALSE でないセルについて展開する
//! （`all x: D | F` = ∧ₐ (D[a] → F[x:=a])、`some` = ∨ₐ (D[a] ∧ F[x:=a])）。
//!
//! # 整数とオーバーフロー
//!
//! 整数の式は [`IntVal`]（ビットベクタと「未定義」のゲート）に翻訳する。幅はコマンドの `N bits`。
//! 「未定義」のゲートは、オーバーフロー（`option overflow = reject` のとき）と 0 での除算・剰余
//! （どちらのモードでも）が、式のどこかで起きたとき真になる。
//!
//! 未定義の値を含む**原子の式**（整数の比較など）は、肯定でも否定でも偽にしたい
//! （`not (a + b > c)` が桁あふれのせいで真になってはいけない）。そこで、論理式を
//! （肯定のゲート `P`, 否定のゲート `N`）の組に翻訳する（`bool2`）。`P` は「定義されていて真」、
//! `N` は「定義されていて偽」。原子では `P = ¬未定義 ∧ c`、`N = ¬未定義 ∧ ¬c`。`not` は組を入れ替え、
//! `and`/`or`/`implies`/`iff`/`ite`・量化子・時相演算子は双対でつなぐ（`always` の `N` は `eventually`
//! の `N` の和、`until` の `N` は弱い until）。整数の原子を含まない式は `N = ¬P`（組を作らない）。
//! 内包・多重度（`some e` など）・関係の `ite` の中の論理式は `P` だけを使う。

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::bitvec::{self, BitVec};
use crate::bounds::{Bounds, effective_field_mult, is_ancestor_or_self};
use crate::circuit::{Circuit, FastMap, Gate};
use crate::matrix::BoolMatrix;
use crate::model::Mult as MultKind;
use crate::model::*;

/// 翻訳の失敗。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransError {
    /// まだ対応していない機能。
    Unsupported(String),
    /// 大きすぎる（セル数・回路のノード数）。
    Resource(String),
    /// 型検査を通ったのに起きるはずのない状況。
    Internal(String),
}

pub type TResult<T> = Result<T, TransError>;

/// 式の翻訳の使い回し（`memo_key`）を止めるか。使い回しが回路を変えないこと（止めても同じ回路になること）を
/// テストで確かめるための切り替えで、通常は常に有効。プロセス全体に効く。
static MEMO_DISABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 式の翻訳の使い回しを有効（`true`、既定）・無効（`false`）にする。テストと計測用。
pub fn set_memo_enabled(on: bool) {
    MEMO_DISABLED.store(!on, std::sync::atomic::Ordering::Relaxed);
}

/// `util/ordering` の順序を番号の順に固定する最適化（Round 20）を止めるか。固定ありとなしで答えと
/// unsat core が同じことをテストで確かめるための切り替えで、通常は常に有効。プロセス全体に効く。
static ORDER_FIX_DISABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 順序の固定を有効（`true`、既定）・無効（`false`）にする。テストと計測用。
pub fn set_order_fixing(on: bool) {
    ORDER_FIX_DISABLED.store(!on, std::sync::atomic::Ordering::Relaxed);
}

/// 順序の固定が有効か。
pub fn order_fixing_enabled() -> bool {
    !ORDER_FIX_DISABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// 量化子の展開の葉で呼ぶ関数（束縛が済んだ状態、ここまでの範囲のゲート、変数に割り当てた原子）。
type Leaf<'a, T> = dyn FnMut(&mut T, Gate, &[usize]) -> TResult<()> + 'a;

/// 回路のノード数の上限（これを超えたら `resource_limit`）。
pub const NODE_LIMIT: usize = 4_000_000;

/// 翻訳する式の数の上限（これを超えたら `resource_limit`）。
pub const WORK_LIMIT: u64 = 10_000_000;

fn internal<T>(s: &str) -> TResult<T> {
    Err(TransError::Internal(s.to_string()))
}

fn unsupported<T>(s: &str) -> TResult<T> {
    Err(TransError::Unsupported(s.to_string()))
}

fn is_sum(q: crate::model::Quant) -> bool {
    q == crate::model::Quant::Sum
}

/// 整数の値。`ov` が真なら「未定義」（オーバーフロー・0 での除算。`bv` は巻き戻した値）。
#[derive(Clone, Debug)]
pub struct IntVal {
    pub bv: BitVec,
    pub ov: Gate,
}

#[derive(Clone, Debug)]
enum Val {
    /// （肯定のゲート, 否定のゲート）
    Bool(Gate, Gate),
    Rel(BoolMatrix),
    Int(IntVal),
}

/// 巻き戻した値（幅 `w` の 2 の補数）。
pub fn wrap_value(x: i128, w: usize) -> i64 {
    let m = 1i128 << w;
    let mut r = x.rem_euclid(m);
    if r >= m / 2 {
        r -= m;
    }
    r as i64
}

/// 公平性の対象 1 つ分（操作の引数の組、または操作全体）の、各時刻の enabled・exec（`fairness_items`）。
#[derive(Clone, Debug)]
pub struct FairItem {
    /// 強い公平性か（そうでなければ弱い）。
    pub strong: bool,
    /// 状態 `t` で実行できる。
    pub en: Vec<Gate>,
    /// 状態 `t` から次の状態への遷移が操作を実行している。
    pub ex: Vec<Gate>,
}

/// ラッソの戻り先の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopMode {
    /// 戻り先を自由な入力にする（ちょうど 1 つが真）。`check` / `run` 用。
    Free,
    /// 最後の状態の次は、指定した状態に決まっている。`check deadlock` の道（最後の状態が自分に戻る）用。
    Fixed(usize),
}

/// 制約のまとまり（unsat core の単位）。まとまりごとにセレクタ変数で包んで解く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    /// 利用者の宣言に結びつかない制約（ラッソの戻り先は 1 つ、など）。常に成り立たせる。
    Hard,
    /// sig の構造の制約（数の範囲・`one sig`・abstract・兄弟どうしが重ならない、など）。
    Sig(SigId),
    /// フィールドの多重度の制約。
    Field(FieldId),
    /// `model.facts` の `index` 番目の不変条件（全状態で成り立つ）。
    Invariant(usize),
    /// `model.facts` の `index` 番目の `init`（状態 0 で成り立つ）。
    Init(usize),
    /// 遷移（action と stuttering のまとまり 1 つ）。
    Transition,
    /// 公平性の仮定（`fair action`。ラッソの輪の上の条件。Round 17）。
    Fairness,
    /// 目標の前に仮定する性質（`check inductive` の `step` の、状態 0 で成り立つ `P`）。
    Assumed,
    /// 目標（`check` は表明の否定、`run` は本体）。
    Goal,
}

/// まとまりの札をつけた制約の入れ物。
#[derive(Clone, Debug, Default)]
pub struct Cons {
    pub items: Vec<(Group, Gate)>,
    /// `items` と同じ長さ。各制約がどの状態に課されたか（状態に結びつかない制約は 0）。部分ログの検査が使う。
    pub times: Vec<usize>,
    cur: Option<Group>,
    cur_time: usize,
}

impl Cons {
    pub fn new() -> Cons {
        Cons::default()
    }

    /// これ以降に足す制約のまとまりを決める。
    pub fn set(&mut self, g: Group) {
        self.cur = Some(g);
    }

    /// これ以降に足す制約が課される状態（構造の制約を状態ごとに分けるために使う）。
    pub fn set_time(&mut self, t: usize) {
        self.cur_time = t;
    }

    pub fn push(&mut self, gate: Gate) {
        self.items.push((self.cur.unwrap_or(Group::Hard), gate));
        self.times.push(self.cur_time);
    }

    pub fn extend(&mut self, gates: impl IntoIterator<Item = Gate>) {
        for g in gates {
            self.push(g);
        }
    }
}

pub struct Translator<'m> {
    pub model: &'m Model,
    pub c: Circuit,
    pub bounds: Bounds,
    /// 状態の数（静的な仕様では 1）。
    states: usize,
    /// 時相の翻訳か（`loops` を持つか）。
    lasso: bool,
    loop_mode: LoopMode,
    /// `loops[l]` が真なら、最後の状態の次の状態は `l`。静的な翻訳では空。
    pub loops: Vec<Gate>,
    /// `in_loop[j]` = 戻り先が `j` 以前（状態 `j` が輪の中にある）。
    in_loop: Vec<Gate>,
    /// `[状態][SigId の添字]` の所属（1 項）。
    pub sig_mats: Vec<Vec<BoolMatrix>>,
    /// `[状態][FieldId の添字]` の関係（持ち主を先頭にした `fd.arity` 項）。
    /// `var` でないフィールドは全状態で同じ入力を使い、その状態で存在する原子の行だけが見える。
    pub field_mats: Vec<Vec<BoolMatrix>>,
    /// 時間によって変わる sig（`var` か、`var` な sig の子孫）。
    sig_varying: Vec<bool>,
    /// いまの状態（式を評価する時刻）。
    cur: usize,
    env: Vec<Option<Val>>,
    univs: Vec<BoolMatrix>,
    idens: Vec<BoolMatrix>,
    /// 最後の状態での「次のフィールド」（戻り先の選択でつないだもの）の使い回し。
    next_last: HashMap<usize, BoolMatrix>,
    /// `exists_params` で `set` などの引数を、自由な入力ではなく部分集合の数え上げで展開するか
    /// （否定の中で使う `check deadlock` の「実行できる」用）。
    expand_set_params: bool,
    /// これまでに翻訳した式の数（入れ子の時相演算子で式が何度も翻訳されるので、上限を設ける）。
    work: u64,
    /// 整数のビット幅。
    bits: usize,
    /// オーバーフローを「その解は満たさない」にするか（`option overflow = reject`）。
    reject: bool,
    /// 式（のアドレス）→「未定義になりうる原子を含むか」。
    poison_memo: FastMap<usize, bool>,
    /// 状態 0 でのフィールドの組ごとの自由な入力（フィールドの型と掛ける前の、組が入るかの変数）。`example` が使う。
    pub field_inputs: Vec<HashMap<Vec<usize>, Gate>>,
    /// `example` の原子の名前 → 宇宙の原子の番号（`` `O0 `` を式に書けるように）。`example` 以外では空。
    pub atom_slots: HashMap<String, usize>,
    /// `util/ordering` の順序（`Ord.Lt`）を、対称な原子の番号の順に固定してよいか（Round 20。
    /// 対称性の除去が有効で、原子を名指ししない求解のときだけ立てる。`symmetry::fix_orders` を参照）。
    pub fix_order: bool,
    /// 順序を固定した原子の集合（対称性の除去の対象から外す）。
    pub fixed_classes: Vec<Vec<usize>>,
    /// 操作を実行するとき、引数を指定の原子に決める（部分ログの検査。指定のない引数は範囲から選ぶ）。
    given_args: Vec<(VarId, Vec<usize>)>,
    /// `given_args` の一般形（タプルの全体。2 項以上の引数・列の引数も指定できる）。`step_gate` が使う。
    given_tuples: Vec<(VarId, Vec<Vec<usize>>)>,
    /// 式（のアドレス）→ 自由変数。
    fv_memo: FastMap<usize, Arc<[VarId]>>,
    /// 整数として読むときに、多重度を前提にした形（`int_of_rel_exclusive`）を使ったフィールド。
    /// このフィールドの制約のまとまり（`Group::Field`）は、矛盾の原因を絞るときに外してはいけない（`group_up` が必須の制約に回す）。
    pub exclusive_fields: std::collections::BTreeSet<FieldId>,
    /// 多重度を前提にした整数の形を使ってよいか（既定は真）。構造の制約を 1 つずつ足し引きして探す所（`partial.rs`。
    /// 制約が揃う前の中間の状態でも意味が正確でなければならない）は、偽にする。
    pub allow_exclusive: bool,
    /// 翻訳の使い回し（鍵は `memo_key`）。量化子の本体で束縛に依存しない部分式や、同じ束縛での再翻訳を省く。
    rel_memo: FastMap<Vec<u64>, BoolMatrix>,
    int_memo: FastMap<Vec<u64>, IntVal>,
    bool_memo: FastMap<Vec<u64>, (Gate, Gate)>,
    plain_memo: FastMap<Vec<u64>, Gate>,
    /// 過去の演算子の入れ子の深さ（式ごと）。
    past: PastDepth,
    /// 展開したラッソの上で翻訳しているか（過去の演算子を含む式の中）。
    virt: bool,
    /// 展開したラッソ（長さ `(深さ + 1) × states`）の、使い回し用の置き場。
    spaces: BTreeMap<usize, Space>,
    /// 展開した表の `sel`（実際の表のときは空）。
    sel: Vec<Vec<Gate>>,
    /// 操作の本体の過去の演算子の入れ子の深さ（初めて要るときに求める）。
    trans_depth: Option<usize>,
    /// 公平性の仮定（`fairness_gate`）を課したか。
    fair_imposed: bool,
    /// 引数の組ごとの公平性で、整数の引数を持つ操作の（名前, 引数の組の数）（警告 E0424。Round 64）。
    fair_int_tuples: Vec<(String, usize)>,
}

/// 時間の軸ごとの状態の表（実際の `states` 個、または過去の演算子のために展開した長さのもの）。
struct Space {
    states: usize,
    loops: Vec<Gate>,
    in_loop: Vec<Gate>,
    sig_mats: Vec<Vec<BoolMatrix>>,
    field_mats: Vec<Vec<BoolMatrix>>,
    univs: Vec<BoolMatrix>,
    idens: Vec<BoolMatrix>,
    next_last: HashMap<usize, BoolMatrix>,
    /// `sel[p][j]` = 位置 `p` の状態が `j`（展開した表だけ。実際の表では空で、`p` が `p` 番目の状態）。
    sel: Vec<Vec<Gate>>,
}

/// 過去の演算子のために展開するラッソの位置の数の上限。
const MAX_UNROLLED: usize = 1024;

/// 状態 `t` から次の状態へのステップの指定（部分ログの検査で使う）。
#[derive(Clone, Debug)]
pub enum StepSpec {
    /// 指定なし: どれかの操作、または（許されていれば）stuttering。
    Any,
    /// `stutter`（何も変わらない）。
    Stutter,
    /// 操作 `action` を、指定の引数（`args`。書かなかった引数は範囲から選ぶ）で実行する。
    Action {
        action: usize,
        /// 引数ごとのタプルの全体（1 項なら 1 個の原子、列の引数なら（添字, 要素））。
        args: Vec<(VarId, Vec<Vec<usize>>)>,
    },
}

/// 公平性の対象の 1 つ（引数ごとの原子。操作全体なら空）。
type FairInstance = Vec<(VarId, Vec<usize>)>;

/// 公平性の対象（引数の組）の数の上限。
pub const MAX_FAIR_INSTANCES: usize = 4096;

/// `check deadlock` で `set` の引数を部分集合の数え上げで展開するときの、範囲の大きさの上限。
pub const MAX_SET_EXPAND: usize = 10;

/// 「次の状態」を取る関係。
#[derive(Clone, Copy)]
enum RelRef {
    Field(FieldId),
    Sig(SigId),
}

impl<'m> Translator<'m> {
    /// 静的な翻訳（状態 1 つ。`'` や時相演算子は使えない）。
    pub fn new(model: &'m Model, bounds: Bounds) -> Translator<'m> {
        Translator::build(model, bounds, 1, false, LoopMode::Free)
    }

    /// 時相の翻訳（`states` 個の状態のラッソ）。
    pub fn lasso(
        model: &'m Model,
        bounds: Bounds,
        states: usize,
        mode: LoopMode,
    ) -> Translator<'m> {
        Translator::build(model, bounds, states.max(1), true, mode)
    }

    fn build(
        model: &'m Model,
        bounds: Bounds,
        states: usize,
        lasso: bool,
        loop_mode: LoopMode,
    ) -> Translator<'m> {
        let n = bounds.universe.n;
        let bounds_bits = bounds.bits;
        let sig_varying = (0..model.sigs.len())
            .map(|i| sig_is_varying(model, SigId(i as u32)))
            .collect();
        Translator {
            model,
            c: Circuit::new(),
            bounds,
            states,
            lasso,
            loop_mode,
            loops: Vec::new(),
            in_loop: Vec::new(),
            sig_mats: Vec::new(),
            field_mats: Vec::new(),
            sig_varying,
            cur: 0,
            env: vec![None; model.vars.len()],
            univs: vec![BoolMatrix::empty(n, 1); states],
            idens: vec![BoolMatrix::empty(n, 2); states],
            next_last: HashMap::new(),
            expand_set_params: false,
            work: 0,
            bits: bounds_bits,
            reject: model.options.overflow == OverflowMode::Reject,
            poison_memo: FastMap::default(),
            atom_slots: HashMap::new(),
            fix_order: false,
            fixed_classes: Vec::new(),
            field_inputs: Vec::new(),
            given_args: Vec::new(),
            given_tuples: Vec::new(),
            fv_memo: FastMap::default(),
            exclusive_fields: std::collections::BTreeSet::new(),
            allow_exclusive: true,
            rel_memo: FastMap::default(),
            int_memo: FastMap::default(),
            bool_memo: FastMap::default(),
            plain_memo: FastMap::default(),
            past: PastDepth::default(),
            virt: false,
            spaces: BTreeMap::new(),
            sel: Vec::new(),
            trans_depth: None,
            fair_imposed: false,
            fair_int_tuples: Vec::new(),
        }
    }

    pub fn n(&self) -> usize {
        self.bounds.universe.n
    }

    /// 状態の数。
    pub fn states(&self) -> usize {
        self.states
    }

    fn tick(&mut self) -> TResult<()> {
        self.work += 1;
        if self.work > WORK_LIMIT {
            return Err(TransError::Resource(
                "翻訳する式が多すぎます（時相演算子の入れ子・steps・整数の量化の組の数のどれかが大きすぎます）。steps・スコープを小さくするか、整数を量化しているなら bits と量化する変数の数を小さくしてください"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// これから作るゲートが `cost` 個ぐらいになりそうなとき、作る前に上限を確かめる
    /// （結合・直積・閉包は `n^3` 個を一度に作るので、作り終わってからでは遅い）。
    fn check_cost(&self, cost: u64) -> TResult<()> {
        if (self.c.num_nodes() as u64).saturating_add(cost) > NODE_LIMIT as u64 {
            return Err(TransError::Resource(format!(
                "回路が大きすぎます（結合・直積・閉包で、ノード数が上限 {NODE_LIMIT} を超えそうです）。スコープを小さくしてください"
            )));
        }
        Ok(())
    }

    fn closure_checked(&mut self, x: &BoolMatrix) -> TResult<BoolMatrix> {
        x.closure_within(&mut self.c, NODE_LIMIT).ok_or_else(|| {
            TransError::Resource(format!(
                "回路が大きすぎます（推移閉包で、ノード数が上限 {NODE_LIMIT} を超えそうです）。スコープを小さくしてください"
            ))
        })
    }

    fn check_limit(&self) -> TResult<()> {
        if self.c.num_nodes() > NODE_LIMIT {
            return Err(TransError::Resource(format!(
                "回路が大きすぎます（ノード数 {} が上限 {NODE_LIMIT} を超えました）。スコープを小さくしてください",
                self.c.num_nodes()
            )));
        }
        Ok(())
    }

    fn singleton(&self, a: usize) -> BoolMatrix {
        BoolMatrix::constant(self.n(), 1, &[vec![a]])
    }

    /// 時刻 `t` で `f` を実行する。
    fn at<T>(&mut self, t: usize, f: impl FnOnce(&mut Self) -> TResult<T>) -> TResult<T> {
        let old = self.cur;
        self.cur = t;
        let r = f(self);
        self.cur = old;
        r
    }

    // ---- 過去の演算子のための、ラッソの展開 ----
    //
    // 過去の演算子の値は、無限の列の上の位置で決まる。ラッソを戻り先の輪で何周か回した位置では、過去が長くなるので
    // 値が変わりうる（`once p` は、1 周目の輪の途中では偽でも、2 周目には真になることがある）。
    // 入れ子の深さ `d` の式の値は、輪の `d` 周目より先では輪の長さの周期で繰り返す（`once`・`historically`・`since`・
    // `triggered` は、いずれも過去の 1 周ぶんを見れば値が決まるため）。そこで、式を `(d + 1) × states` 個の位置の
    // ラッソ（位置 `p` の状態は、`p` の次の状態をたどった先。戻り先は最後の `L` 個の先頭）の上で翻訳する。近似ではない。
    // 位置 `p >= states` の状態は、実際の状態の選択（`S[p][j]`）で混ぜて作る。

    /// 展開したラッソ（`m` 個の位置）の表を作る（実際の状態の表が入っているときだけ呼ぶ）。
    fn build_space(&mut self, m: usize) -> Space {
        let ns = self.states;
        let off = m - ns;
        // sel[p][j] = 位置 p の状態が j
        let mut sel: Vec<Vec<Gate>> = Vec::with_capacity(m);
        for p in 0..m {
            let row: Vec<Gate> = if p < ns {
                (0..ns)
                    .map(|j| if j == p { Gate::TRUE } else { Gate::FALSE })
                    .collect()
            } else {
                let prev = &sel[p - 1];
                let last = prev[ns - 1];
                let mut row = Vec::with_capacity(ns);
                for j in 0..ns {
                    let from_prev = if j > 0 { prev[j - 1] } else { Gate::FALSE };
                    let wrap = self.c.and2(last, self.loops[j]);
                    row.push(self.c.or2(from_prev, wrap));
                }
                row
            };
            sel.push(row);
        }
        let mut loops = vec![Gate::FALSE; m];
        let mut in_loop = vec![Gate::FALSE; m];
        loops[off..].copy_from_slice(&self.loops);
        in_loop[off..].copy_from_slice(&self.in_loop);
        let nsig = self.model.sigs.len();
        let nfield = self.model.fields.len();
        let mut sig_mats: Vec<Vec<BoolMatrix>> = Vec::with_capacity(m);
        let mut field_mats: Vec<Vec<BoolMatrix>> = Vec::with_capacity(m);
        for p in 0..ns {
            sig_mats.push(self.sig_mats[p].clone());
            field_mats.push(self.field_mats[p].clone());
        }
        // 全状態で同じ行列はそのまま使い、違うものだけ状態の選択で混ぜる
        let same = |mats: &[&BoolMatrix]| -> bool {
            let mut k0 = Vec::new();
            mats[0].signature(&mut k0);
            mats[1..].iter().all(|m| {
                let mut k = Vec::new();
                m.signature(&mut k);
                k == k0
            })
        };
        let sig_same: Vec<bool> = (0..nsig)
            .map(|i| same(&(0..ns).map(|t| &self.sig_mats[t][i]).collect::<Vec<_>>()))
            .collect();
        let field_same: Vec<bool> = (0..nfield)
            .map(|i| same(&(0..ns).map(|t| &self.field_mats[t][i]).collect::<Vec<_>>()))
            .collect();
        for row in sel.iter().take(m).skip(ns) {
            let mut srow = Vec::with_capacity(nsig);
            for (i, &same_all) in sig_same.iter().enumerate() {
                if same_all {
                    srow.push(self.sig_mats[0][i].clone());
                } else {
                    let parts = (0..ns)
                        .map(|t| (row[t], self.sig_mats[t][i].clone()))
                        .collect();
                    srow.push(self.guarded_union(parts));
                }
            }
            sig_mats.push(srow);
            let mut frow = Vec::with_capacity(nfield);
            for (i, &same_all) in field_same.iter().enumerate() {
                if same_all {
                    frow.push(self.field_mats[0][i].clone());
                } else {
                    let parts: Vec<(Gate, BoolMatrix)> = (0..ns)
                        .map(|t| (row[t], self.field_mats[t][i].clone()))
                        .collect();
                    // 空の行列（組が 1 つもない）の和は、元の元数のまま空にする
                    let mut u = self.guarded_union(parts);
                    if u.arity() != self.field_mats[0][i].arity() {
                        u = BoolMatrix::empty(self.n(), self.field_mats[0][i].arity());
                    }
                    frow.push(u);
                }
            }
            field_mats.push(frow);
        }
        let mut univs = Vec::with_capacity(m);
        let mut idens = Vec::with_capacity(m);
        #[allow(clippy::needless_range_loop)]
        for p in 0..m {
            if p < ns {
                univs.push(self.univs[p].clone());
                idens.push(self.idens[p].clone());
            } else {
                let (u, i) = self.univ_of(&sig_mats[p]);
                univs.push(u);
                idens.push(i);
            }
        }
        Space {
            states: m,
            loops,
            in_loop,
            sig_mats,
            field_mats,
            univs,
            idens,
            next_last: HashMap::new(),
            sel,
        }
    }

    fn swap_space(&mut self, sp: &mut Space) {
        std::mem::swap(&mut self.states, &mut sp.states);
        std::mem::swap(&mut self.loops, &mut sp.loops);
        std::mem::swap(&mut self.in_loop, &mut sp.in_loop);
        std::mem::swap(&mut self.sig_mats, &mut sp.sig_mats);
        std::mem::swap(&mut self.field_mats, &mut sp.field_mats);
        std::mem::swap(&mut self.univs, &mut sp.univs);
        std::mem::swap(&mut self.idens, &mut sp.idens);
        std::mem::swap(&mut self.next_last, &mut sp.next_last);
        std::mem::swap(&mut self.sel, &mut sp.sel);
    }

    /// 式 `e`（過去の演算子の入れ子の深さ `d` > 0）を、展開したラッソの上で翻訳する。
    fn in_virtual<T>(&mut self, d: usize, f: impl FnOnce(&mut Self) -> TResult<T>) -> TResult<T> {
        let m = (d + 1) * self.states;
        let mut sp = match self.spaces.remove(&m) {
            Some(sp) => sp,
            None => {
                if m > MAX_UNROLLED {
                    return Err(TransError::Resource(format!(
                        "過去の演算子のためにラッソを {m} 個の位置に展開しますが、上限 {MAX_UNROLLED} を超えます。steps か過去の演算子の入れ子を減らしてください"
                    )));
                }
                let sp = self.build_space(m);
                self.check_limit()?;
                sp
            }
        };
        self.swap_space(&mut sp);
        self.virt = true;
        let r = f(self);
        self.virt = false;
        self.swap_space(&mut sp);
        self.spaces.insert(m, sp);
        r
    }

    /// 式が過去の演算子を含み、実際のラッソの上にいるなら、その深さ（展開が要る）。
    fn needs_unroll(&mut self, e: &TExpr) -> Option<usize> {
        if self.virt || !self.lasso {
            return None;
        }
        let model = self.model;
        match self.past.of(model, e) {
            0 => None,
            d => Some(d),
        }
    }

    /// 状態 `t` に課す制約（不変条件・遷移）のゲート。`f` は「いまの位置 `cur` での制約」。
    /// 過去の演算子（入れ子の深さ `d` > 0）を含む制約は、無限のトレースのどの位置でも成り立つ必要がある。輪を回った
    /// 位置では過去が違うので、展開したラッソの、状態が `t` になるすべての位置で `f` が成り立つ、として課す。
    /// （過去を含まなければ、位置によらず値が同じなので、状態 `t` の 1 回で足りる。）
    fn constraint_at(
        &mut self,
        t: usize,
        d: usize,
        f: &mut dyn FnMut(&mut Self) -> TResult<Gate>,
    ) -> TResult<Gate> {
        if d == 0 || !self.lasso || self.virt {
            return self.at(t, |tr| f(tr));
        }
        self.in_virtual(d, |tr| {
            let m = tr.states;
            let mut gs = Vec::new();
            for p in 0..m {
                let s = tr.sel[p][t];
                if s == Gate::FALSE {
                    continue;
                }
                let g = tr.at(p, |tr| f(tr))?;
                gs.push(tr.c.implies(s, g));
                tr.check_limit()?;
            }
            Ok(tr.c.and(&gs))
        })
    }

    /// 不変条件 `e` を状態 `t` に課すゲート（過去の演算子を含むなら、`constraint_at` の意味）。
    pub fn invariant_gate(&mut self, e: &TExpr, t: usize) -> TResult<Gate> {
        let model = self.model;
        let d = self.past.of(model, e);
        self.constraint_at(t, d, &mut |tr| tr.boolean(e))
    }

    /// 操作の本体（呼んだ述語の中も）の過去の演算子の入れ子の深さ。
    fn trans_depth(&mut self) -> usize {
        if let Some(d) = self.trans_depth {
            return d;
        }
        let model = self.model;
        let mut d = 0;
        for a in &model.actions {
            d = d.max(self.past.of(model, &a.body));
        }
        self.trans_depth = Some(d);
        d
    }

    // ---- 式の翻訳の使い回し ----

    /// 式 `e` の自由変数（`e` の外で束縛された変数）。式のアドレスごとに 1 回だけ求める。
    fn free_vars(&mut self, e: &TExpr) -> Arc<[VarId]> {
        let key = e as *const TExpr as usize;
        if let Some(v) = self.fv_memo.get(&key) {
            return v.clone();
        }
        let mut vars: Vec<VarId> = Vec::new();
        match &e.kind {
            TExprKind::Var(v) => vars.push(*v),
            // 呼び出しの本体は、引数（仮引数の束縛）以外に外の変数を使わない
            TExprKind::CallPred { args, .. } | TExprKind::CallFun { args, .. } => {
                for a in args {
                    vars.extend(self.free_vars(a).iter().copied());
                }
            }
            _ => {
                for c in e.children() {
                    vars.extend(self.free_vars(c).iter().copied());
                }
                let bound: Vec<VarId> = match &e.kind {
                    TExprKind::Quant { decls, .. } | TExprKind::Comprehension { decls, .. } => {
                        decls.iter().flat_map(|d| d.vars.iter().copied()).collect()
                    }
                    TExprKind::Let { bindings, .. } => bindings.iter().map(|(v, _)| *v).collect(),
                    _ => Vec::new(),
                };
                if !bound.is_empty() {
                    vars.retain(|v| !bound.contains(v));
                }
            }
        }
        vars.sort_by_key(|v| v.index());
        vars.dedup();
        let rc: Arc<[VarId]> = vars.into();
        self.fv_memo.insert(key, rc.clone());
        rc
    }

    /// 翻訳の使い回しの鍵: 式・時刻・自由変数のいまの値。値が同じなら翻訳の結果（回路のゲート）も同じ。
    /// 使い回さない式（葉など。毎回作ったほうが安い）なら `None`。
    fn memo_key(&mut self, e: &TExpr, tag: u64) -> Option<Vec<u64>> {
        use TExprKind::*;
        if MEMO_DISABLED.load(std::sync::atomic::Ordering::Relaxed) {
            return Option::None;
        }
        if matches!(
            e.kind,
            Var(_)
                | Sig(_)
                | Field(_)
                | Univ
                | None
                | Iden
                | IntSet
                | SeqInts
                | StringSet
                | Int(_)
                | Str(_)
                | Atom(_)
                | Error
        ) {
            return Option::None;
        }
        let fv = self.free_vars(e);
        let mut key = Vec::with_capacity(4 + fv.len() * 6);
        key.push(e as *const TExpr as usize as u64);
        key.push(self.cur as u64);
        key.push(tag | ((self.states as u64) << 8));
        for v in fv.iter() {
            match &self.env[v.index()] {
                Some(Val::Bool(p, n)) => {
                    key.extend([0, u64::from(p.raw()), u64::from(n.raw())]);
                }
                Some(Val::Rel(m)) => {
                    key.push(1);
                    m.signature(&mut key);
                }
                Some(Val::Int(iv)) => {
                    key.extend([2, u64::from(iv.ov.raw()), iv.bv.bits().len() as u64]);
                    key.extend(iv.bv.bits().iter().map(|g| u64::from(g.raw())));
                }
                // 束縛されていない（翻訳の誤り。使い回さず、本来の翻訳にエラーを出させる）
                Option::None => return Option::None,
            }
        }
        Some(key)
    }

    /// 関係の式の翻訳（同じ式・時刻・自由変数の値なら前の結果を使う）。
    pub fn rel(&mut self, e: &TExpr) -> TResult<BoolMatrix> {
        let Some(key) = self.memo_key(e, 0) else {
            return self.rel_inner(e);
        };
        if let Some(m) = self.rel_memo.get(&key) {
            return Ok(m.clone());
        }
        let m = self.rel_inner(e)?;
        self.rel_memo.insert(key, m.clone());
        Ok(m)
    }

    /// 整数の式の翻訳（使い回しつき）。
    pub fn int(&mut self, e: &TExpr) -> TResult<IntVal> {
        let Some(key) = self.memo_key(e, 1) else {
            return self.int_inner(e);
        };
        if let Some(v) = self.int_memo.get(&key) {
            return Ok(v.clone());
        }
        let v = self.int_inner(e)?;
        self.int_memo.insert(key, v.clone());
        Ok(v)
    }

    /// 論理式の（肯定, 否定）の翻訳（使い回しつき）。
    fn bool2(&mut self, e: &TExpr) -> TResult<(Gate, Gate)> {
        if let Some(d) = self.needs_unroll(e) {
            return self.in_virtual(d, |tr| tr.bool2(e));
        }
        let Some(key) = self.memo_key(e, 2) else {
            return self.bool2_inner(e);
        };
        if let Some(&v) = self.bool_memo.get(&key) {
            return Ok(v);
        }
        let v = self.bool2_inner(e)?;
        self.bool_memo.insert(key, v);
        Ok(v)
    }

    /// 整数の原子を含まない論理式の翻訳（使い回しつき）。
    fn boolean_plain(&mut self, e: &TExpr) -> TResult<Gate> {
        if let Some(d) = self.needs_unroll(e) {
            return self.in_virtual(d, |tr| tr.boolean_plain(e));
        }
        let Some(key) = self.memo_key(e, 3) else {
            return self.plain_inner(e);
        };
        if let Some(&v) = self.plain_memo.get(&key) {
            return Ok(v);
        }
        let v = self.plain_inner(e)?;
        self.plain_memo.insert(key, v);
        Ok(v)
    }

    /// 式を評価する時刻を変える（トレースの目標・事実を状態 `t` で翻訳するときに使う）。
    pub fn set_time(&mut self, t: usize) {
        self.cur = t.min(self.states - 1);
    }

    // ---- 境界（sig・フィールド）と構造の制約 ----

    /// ラッソの戻り先・sig の所属・フィールドの行列を作り、構造の制約（数・継承・多重度）を返す。
    pub fn build_structure(&mut self) -> TResult<Cons> {
        let mut cons = Cons::new();
        self.build_loops(&mut cons);
        self.build_sigs(&mut cons)?;
        self.build_univ();
        self.build_fields(&mut cons)?;
        self.cur = 0;
        Ok(cons)
    }

    fn build_loops(&mut self, cons: &mut Cons) {
        cons.set(Group::Hard);
        if !self.lasso {
            return;
        }
        let s = self.states;
        self.loops = match self.loop_mode {
            LoopMode::Free => {
                let ls: Vec<Gate> = (0..s).map(|_| self.c.input()).collect();
                cons.push(self.c.exactly(&ls, 1));
                ls
            }
            LoopMode::Fixed(k) => (0..s)
                .map(|l| if l == k { Gate::TRUE } else { Gate::FALSE })
                .collect(),
        };
        let mut acc = Gate::FALSE;
        self.in_loop = Vec::with_capacity(s);
        for l in 0..s {
            acc = self.c.or2(acc, self.loops[l]);
            self.in_loop.push(acc);
        }
    }

    fn build_univ(&mut self) {
        for t in 0..self.states {
            let (univ, iden) = self.univ_of(&self.sig_mats[t]);
            self.univs[t] = univ;
            self.idens[t] = iden;
        }
    }

    /// ある位置の sig の行列から、その位置に存在する原子の集合と恒等関係を作る。
    fn univ_of(&self, sig_row: &[BoolMatrix]) -> (BoolMatrix, BoolMatrix) {
        let n = self.n();
        let mut univ = BoolMatrix::empty(n, 1);
        let mut iden = BoolMatrix::empty(n, 2);
        for a in 0..n {
            // 整数の原子（sig の原子の後ろ）はいつでもある
            let g = match self.bounds.universe.root_of.get(a) {
                Some(root) => sig_row[root.index()].get(&[a]),
                None => Gate::TRUE,
            };
            univ.set(&[a], g);
            iden.set(&[a, a], g);
        }
        (univ, iden)
    }

    /// sig の所属の入力。`var` な sig は状態ごとに新しい入力、そうでなければ全状態で共有。
    fn sig_input(
        &mut self,
        shared: &mut HashMap<(usize, usize), Gate>,
        s: SigId,
        a: usize,
    ) -> Gate {
        if self.model.sig(s).is_var {
            self.c.input()
        } else {
            *shared
                .entry((s.index(), a))
                .or_insert_with(|| self.c.input())
        }
    }

    /// `sig_input` の、部分インスタンス（`inst`）の境界を見る版。下界にある原子は真、上界の外は偽（変数を使わない）。
    /// `var` な sig には使わない（`inst` は `var` な sig を固定できない。型検査が止める）。
    fn sig_input_b(
        &mut self,
        shared: &mut HashMap<(usize, usize), Gate>,
        s: SigId,
        a: usize,
    ) -> Gate {
        if let Some(p) = &self.bounds.inst
            && !self.model.sig(s).is_var
        {
            if p.sig_lo[s.index()].contains(&a) {
                return Gate::TRUE;
            }
            if let Some(h) = &p.sig_hi[s.index()]
                && !h.contains(&a)
            {
                return Gate::FALSE;
            }
        }
        self.sig_input(shared, s, a)
    }

    #[allow(clippy::needless_range_loop)] // 原子の番号で複数の表を同時に引くので添字ループのほうが読みやすい
    fn build_sigs(&mut self, cons: &mut Cons) -> TResult<()> {
        let m = self.model;
        let n = self.n();
        let nsig = m.sigs.len();
        let any_varying = self.sig_varying.iter().any(|&v| v);
        // 親が先になる順（根 → `extends` の子 → 部分集合 sig（親がすべて先に並んだものから））
        let mut order: Vec<SigId> = (0..nsig)
            .map(|i| SigId(i as u32))
            .filter(|&s| m.sig(s).is_root())
            .collect();
        let mut i = 0;
        while i < order.len() {
            let s = order[i];
            order.extend(m.sig(s).children.iter().copied());
            i += 1;
        }
        let mut pending: Vec<SigId> = (0..nsig)
            .map(|i| SigId(i as u32))
            .filter(|&s| m.sig(s).is_subset())
            .collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|&s| {
                if m.sig(s).subset_of.iter().all(|p| order.contains(p)) {
                    order.push(s);
                    false
                } else {
                    true
                }
            });
            if pending.len() == before {
                return Err(TransError::Internal(
                    "部分集合 sig の親が解決できない".into(),
                ));
            }
        }
        let n_sig_atoms = self.bounds.universe.root_of.len();
        let mut shared: HashMap<(usize, usize), Gate> = HashMap::new();
        let mut all: Vec<Vec<Vec<Gate>>> = Vec::with_capacity(self.states);
        for t in 0..self.states {
            if t > 0 && !any_varying {
                let g = all[0].clone();
                all.push(g);
                continue;
            }
            let mut gates: Vec<Vec<Gate>> = vec![vec![Gate::FALSE; n]; nsig];
            for &s in &order {
                if m.sig(s).is_subset() {
                    // 部分集合 sig: 親（の和）に入っている原子のうち、自由に選んだもの
                    for a in 0..n_sig_atoms {
                        let pgs: Vec<Gate> = m
                            .sig(s)
                            .subset_of
                            .iter()
                            .map(|p| gates[p.index()][a])
                            .filter(|&g| g != Gate::FALSE)
                            .collect();
                        if pgs.is_empty() {
                            continue;
                        }
                        let pg = self.c.or(&pgs);
                        let x = self.sig_input_b(&mut shared, s, a);
                        gates[s.index()][a] = self.c.and2(pg, x);
                    }
                    continue;
                }
                let root = m.root_of(s);
                let (start, size) = self.bounds.universe.pool[root.index()];
                let bound = self.bounds.sigs[s.index()].clone();
                for a in start..start + size {
                    let ded = self.bounds.universe.dedicated_to[a];
                    let g = match m.sig(s).parent {
                        None => {
                            if ded.is_some() || bound.min >= size {
                                Gate::TRUE
                            } else {
                                self.sig_input_b(&mut shared, s, a)
                            }
                        }
                        Some(p) => {
                            let pg = gates[p.index()][a];
                            if pg == Gate::FALSE {
                                Gate::FALSE
                            } else {
                                match ded {
                                    Some(d) if is_ancestor_or_self(m, s, d) => Gate::TRUE,
                                    Some(d) if m.is_subsig(s, d) => {
                                        if m.sig(s).mult == Some(SigMult::One) {
                                            // 祖先の `one sig` の専用の原子は、その子の `one sig` の原子でもある
                                            pg
                                        } else {
                                            let x = self.sig_input_b(&mut shared, s, a);
                                            self.c.and2(pg, x)
                                        }
                                    }
                                    Some(_) => Gate::FALSE,
                                    None => {
                                        if m.sig(s).mult == Some(SigMult::One) {
                                            Gate::FALSE
                                        } else {
                                            let x = self.sig_input_b(&mut shared, s, a);
                                            self.c.and2(pg, x)
                                        }
                                    }
                                }
                            }
                        }
                    };
                    gates[s.index()][a] = g;
                }
            }
            all.push(gates);
        }
        // 行列と、数・継承の制約（状態ごと。時間で変わらない sig は状態 0 だけ）
        let mut mats_all = Vec::with_capacity(self.states);
        for t in 0..self.states {
            cons.set_time(t);
            let gates = &all[t];
            let mut mats = Vec::with_capacity(nsig);
            for (si, row) in gates.iter().enumerate() {
                let mut mat = BoolMatrix::empty(n, 1);
                for (a, &g) in row.iter().enumerate() {
                    mat.set(&[a], g);
                }
                mats.push(mat);
                if t > 0 && !self.sig_varying[si] {
                    continue;
                }
                cons.set(Group::Sig(SigId(si as u32)));
                let live: Vec<Gate> = row.iter().copied().filter(|&g| g != Gate::FALSE).collect();
                let b = &self.bounds.sigs[si];
                if b.min > 0 {
                    cons.push(self.c.at_least(&live, b.min));
                }
                if let Some(mx) = b.max
                    && mx < live.len()
                {
                    cons.push(self.c.at_most(&live, mx));
                }
            }
            mats_all.push(mats);
            for (si, s) in m.sigs.iter().enumerate() {
                if t > 0
                    && !(self.sig_varying[si]
                        || s.children.iter().any(|c| self.sig_varying[c.index()]))
                {
                    continue;
                }
                // 兄弟は重ならない・abstract は子の和
                cons.set(Group::Sig(SigId(si as u32)));
                for a in 0..n {
                    let kids: Vec<Gate> = s
                        .children
                        .iter()
                        .map(|c| gates[c.index()][a])
                        .filter(|&g| g != Gate::FALSE)
                        .collect();
                    if kids.len() >= 2 {
                        cons.push(self.c.at_most(&kids, 1));
                    }
                    if s.is_abstract && !s.children.is_empty() {
                        let any = self.c.or(&kids);
                        let g = self.c.implies(gates[si][a], any);
                        cons.push(g);
                    }
                }
            }
        }
        cons.set_time(0);
        self.sig_mats = mats_all;
        Ok(())
    }

    /// フィールドが時間で変わりうるか（`var`、または型が時間で変わる sig を含む）。
    fn field_varying(&self, fd: &FieldDef) -> bool {
        if fd.is_var || self.sig_varying[fd.owner.index()] {
            return true;
        }
        let mut v = false;
        fd.ty.walk(&mut |n| {
            if let TExprKind::Sig(s) = &n.kind
                && self.sig_varying[s.index()]
            {
                v = true;
            }
        });
        v
    }

    fn build_fields(&mut self, cons: &mut Cons) -> TResult<()> {
        let m = self.model;
        let n = self.n();
        let ns = self.states;
        let mut mats: Vec<Vec<BoolMatrix>> = vec![Vec::with_capacity(m.fields.len()); ns];
        let varying: Vec<bool> = m.fields.iter().map(|fd| self.field_varying(fd)).collect();
        let mut inputs: Vec<HashMap<Vec<usize>, Gate>> = vec![HashMap::new(); m.fields.len()];
        let inst = self.bounds.inst.clone();
        // 番号の順に固定する順序（フィールド → 原子の番号 → 順位）
        let fixed = if self.fix_order {
            crate::symmetry::fix_orders(self)
        } else {
            HashMap::new()
        };
        // 先に全フィールドの行列を作る（型の式は sig しか使わないので順序は問わない）
        for (fi, fd) in m.fields.iter().enumerate() {
            let mut shared: HashMap<Vec<usize>, Gate> = HashMap::new();
            for t in 0..ns {
                if t > 0 && !varying[fi] {
                    let first = mats[0][fi].clone();
                    mats[t].push(first);
                    continue;
                }
                self.cur = t;
                let ty = self.rel(&fd.ty)?;
                let owner = self.sig_mats[t][fd.owner.index()].clone();
                let prod = owner.product(&mut self.c, &ty);
                let mut mat = BoolMatrix::empty(n, fd.arity);
                for (tp, g) in prod.iter() {
                    let x = if let Some(rank) = fixed.get(&fi)
                        && let Some(&r1) = rank.get(&tp[1])
                        && let Some(&r2) = rank.get(&tp[2])
                    {
                        // 順序の固定: 番号の小さい原子が先
                        if r1 < r2 { Gate::TRUE } else { Gate::FALSE }
                    } else if let Some(c) = inst.as_ref().and_then(|p| {
                        // 部分インスタンスの境界。`var` なフィールドは状態 0 だけ
                        if fd.is_var && t > 0 {
                            return None;
                        }
                        if p.field_lo[fi].contains(&tp) {
                            Some(Gate::TRUE)
                        } else if p.field_hi[fi].as_ref().is_some_and(|h| !h.contains(&tp)) {
                            Some(Gate::FALSE)
                        } else {
                            None
                        }
                    }) {
                        c
                    } else if fd.is_var {
                        self.c.input()
                    } else if let Some(&x) = shared.get(&tp) {
                        x
                    } else {
                        let x = self.c.input();
                        shared.insert(tp.clone(), x);
                        x
                    };
                    if t == 0 {
                        inputs[fi].insert(tp.clone(), x);
                    }
                    let cell = self.c.and2(x, g);
                    mat.set(&tp, cell);
                }
                mats[t].push(mat);
                self.check_limit()?;
            }
        }
        self.field_mats = mats;
        self.field_inputs = inputs;
        // 部分インスタンスの下界のタプルは、状態 0 で実際にフィールドに入っていなければならない
        // （入れるかどうかの変数は真に固定してあるので、持ち主・型の条件だけが残る）
        if let Some(p) = &inst {
            for &f in &p.fields_bounded {
                cons.set_time(0);
                cons.set(Group::Field(f));
                for tp in &p.field_lo[f.index()] {
                    let g = self.field_mats[0][f.index()].get(tp);
                    cons.push(g);
                }
            }
        }
        // 多重度
        for (fi, fd) in m.fields.iter().enumerate() {
            for t in 0..ns {
                if t > 0 && !varying[fi] {
                    continue;
                }
                self.cur = t;
                cons.set_time(t);
                cons.set(Group::Field(FieldId(fi as u32)));
                self.field_constraints(fi, fd, cons)?;
                if fd.disj_across {
                    self.disj_across_constraints(fi, fd, cons)?;
                }
            }
        }
        // `disj f, g: T`: 同じ持ち主の中で、値が互いに素
        for group in &m.field_disj {
            for t in 0..ns {
                if t > 0 && !group.iter().any(|f| varying[f.index()]) {
                    continue;
                }
                self.cur = t;
                cons.set_time(t);
                cons.set(Group::Field(group[0]));
                self.disj_group_constraints(group, cons)?;
            }
        }
        cons.set_time(0);
        self.cur = 0;
        Ok(())
    }

    /// `disj f, g: T`（状態 `cur`）: 持ち主の各原子 `a` について `no a.f & a.g`。
    fn disj_group_constraints(&mut self, group: &[FieldId], cons: &mut Cons) -> TResult<()> {
        let t = self.cur;
        let owner = self.sig_mats[t][self.model.field(group[0]).owner.index()].clone();
        for (st, sg) in owner.iter() {
            let s = st[0];
            let rows: Vec<BoolMatrix> = group
                .iter()
                .map(|f| {
                    let fm = self.field_mats[t][f.index()].clone();
                    self.singleton(s).join(&mut self.c, &fm)
                })
                .collect();
            for i in 0..rows.len() {
                for j in i + 1..rows.len() {
                    let both = rows[i].inter(&mut self.c, &rows[j]);
                    let none = both.no(&mut self.c);
                    cons.push(self.c.implies(sg, none));
                }
            }
        }
        self.check_limit()
    }

    /// `f: disj T`（状態 `cur`）: 持ち主が違う原子 `a`・`b` について `no a.f & b.f`。
    fn disj_across_constraints(
        &mut self,
        fi: usize,
        fd: &FieldDef,
        cons: &mut Cons,
    ) -> TResult<()> {
        let t = self.cur;
        let owner = self.sig_mats[t][fd.owner.index()].clone();
        let f = self.field_mats[t][fi].clone();
        let mut rows: Vec<(Gate, BoolMatrix)> = Vec::new();
        for (st, sg) in owner.iter() {
            let row = self.singleton(st[0]).join(&mut self.c, &f);
            rows.push((sg, row));
        }
        for i in 0..rows.len() {
            for j in i + 1..rows.len() {
                let both = rows[i].1.inter(&mut self.c, &rows[j].1);
                let none = both.no(&mut self.c);
                let g = self.c.and2(rows[i].0, rows[j].0);
                cons.push(self.c.implies(g, none));
            }
        }
        self.check_limit()
    }

    /// 状態 `cur` でのフィールド `fi` の多重度の制約。
    fn field_constraints(&mut self, fi: usize, fd: &FieldDef, cons: &mut Cons) -> TResult<()> {
        let t = self.cur;
        let owner = self.sig_mats[t][fd.owner.index()].clone();
        let f = self.field_mats[t][fi].clone();
        let mult = effective_field_mult(fd);
        for (st, sg) in owner.iter() {
            let s = st[0];
            let row = self.singleton(s).join(&mut self.c, &f);
            if mult != DeclMult::Set {
                let mg = self.decl_mult_gate(mult, &row);
                cons.push(self.c.implies(sg, mg));
            }
            self.arrow_constraints(&fd.ty, &row, sg, cons)?;
        }
        self.check_limit()
    }

    /// 矢印の多重度。`rel`（持ち主の行など）が型 `ty` の矢印 `L m -> n R` の上にあるとき、
    /// `guard` のもとで、`L` の各要素 `l` について `l.rel` に `n` を、`R` の各要素 `r` について `rel.r` に `m` を課す。
    /// `L`・`R` がさらに矢印なら、`l.rel`・`rel.r` を新しい `rel` として入れ子の矢印にも同じことをする。
    fn arrow_constraints(
        &mut self,
        ty: &TExpr,
        rel: &BoolMatrix,
        guard: Gate,
        cons: &mut Cons,
    ) -> TResult<()> {
        // `A one -> B + C -> lone D`: 和の各項の多重度は、その項の形（`A -> B`、`C -> D`）の中にある組にだけ課す
        if let TExprKind::Union(a, b) = &ty.kind {
            for part in [a, b] {
                if has_arrow_mult(part) {
                    let shape = self.rel(part)?;
                    let sub = rel.inter(&mut self.c, &shape);
                    self.arrow_constraints(part, &sub, guard, cons)?;
                }
            }
            return Ok(());
        }
        let TExprKind::Product {
            lhs,
            rhs,
            lhs_mult,
            rhs_mult,
        } = &ty.kind
        else {
            return Ok(());
        };
        let (l_nested, r_nested) = (has_arrow_mult(lhs), has_arrow_mult(rhs));
        if lhs_mult.is_none() && rhs_mult.is_none() && !l_nested && !r_nested {
            return Ok(());
        }
        if rhs_mult.is_some() || r_nested {
            let a = self.rel(lhs)?;
            for (at, ag) in a.iter() {
                let mut img = rel.clone();
                for &x in &at {
                    img = self.singleton(x).join(&mut self.c, &img);
                }
                let g = self.c.and2(guard, ag);
                if let Some(rm) = rhs_mult {
                    let mg = self.arrow_mult_gate(*rm, &img);
                    cons.push(self.c.implies(g, mg));
                }
                if r_nested {
                    self.arrow_constraints(rhs, &img, g, cons)?;
                }
            }
        }
        if lhs_mult.is_some() || l_nested {
            let b = self.rel(rhs)?;
            for (bt, bg) in b.iter() {
                let mut pre = rel.clone();
                for &x in bt.iter().rev() {
                    let s1 = self.singleton(x);
                    pre = pre.join(&mut self.c, &s1);
                }
                let g = self.c.and2(guard, bg);
                if let Some(lm) = lhs_mult {
                    let mg = self.arrow_mult_gate(*lm, &pre);
                    cons.push(self.c.implies(g, mg));
                }
                if l_nested {
                    self.arrow_constraints(lhs, &pre, g, cons)?;
                }
            }
        }
        Ok(())
    }

    fn decl_mult_gate(&mut self, m: DeclMult, mat: &BoolMatrix) -> Gate {
        match m {
            DeclMult::One => mat.one(&mut self.c),
            DeclMult::Lone => mat.lone(&mut self.c),
            DeclMult::Some => mat.some(&mut self.c),
            DeclMult::Set => Gate::TRUE,
        }
    }

    fn arrow_mult_gate(&mut self, m: ArrowMult, mat: &BoolMatrix) -> Gate {
        match m {
            ArrowMult::One => mat.one(&mut self.c),
            ArrowMult::Lone => mat.lone(&mut self.c),
            ArrowMult::Some => mat.some(&mut self.c),
        }
    }

    /// 述語の引数のように「自由な関係」を作る。範囲 `domain` の部分集合を表す新しい入力のセルを持つ。
    /// 返すのは（行列, 構造の制約）。制約には宣言の多重度が入る。
    pub fn fresh_param(&mut self, v: VarId) -> TResult<(BoolMatrix, Vec<Gate>)> {
        let lv = self.model.var(v);
        let Some(dom) = lv.domain.as_deref() else {
            return internal("引数の定義域がない");
        };
        let d = self.rel(dom)?;
        let mut mat = BoolMatrix::empty(self.n(), d.arity());
        for (t, g) in d.iter() {
            let x = self.c.input();
            let cell = self.c.and2(x, g);
            mat.set(&t, cell);
        }
        let mg = self.decl_mult_gate(lv.decl_mult, &mat);
        Ok((mat, vec![mg]))
    }

    /// 引数に行列を束縛する。
    pub fn bind_rel(&mut self, v: VarId, m: BoolMatrix) {
        self.env[v.index()] = Some(Val::Rel(m));
    }

    // ---- 操作（action）と遷移 ----

    /// 時刻 `cur` のいまの状態を `cur` として、「状態 `cur` から次の状態への遷移」を表すゲート。
    /// どれかの操作を（どれかの引数で）実行するか、`stutter` が許されていれば何も変わらない。
    /// 操作が 1 つもない仕様では遷移に制約をつけない（`TRUE`）。
    pub fn transition_gate(&mut self, t: usize, allow_stutter: bool) -> TResult<Gate> {
        let d = self.trans_depth();
        self.constraint_at(t, d, &mut |tr| {
            let model = tr.model;
            if model.actions.is_empty() {
                return Ok(Gate::TRUE);
            }
            let mut alts = Vec::new();
            for ai in 0..model.actions.len() {
                alts.push(tr.action_gate(ai)?);
            }
            if allow_stutter {
                alts.push(tr.stutter_gate()?);
            }
            Ok(tr.c.or(&alts))
        })
    }

    /// 操作を必ず 1 つ実行する遷移（stutter を数えない）。`check deadlock` の道のステップ用。
    pub fn action_step_gate(&mut self, t: usize) -> TResult<Gate> {
        let d = self.trans_depth();
        self.constraint_at(t, d, &mut |tr| {
            let model = tr.model;
            let mut alts = Vec::new();
            for ai in 0..model.actions.len() {
                alts.push(tr.action_gate(ai)?);
            }
            Ok(tr.c.or(&alts))
        })
    }

    /// 状態 `t` から次の状態への遷移が、操作 `ai`（どれかの引数）の本体とフレームを満たすゲート（`testgen --cover` で使う）。
    pub fn action_fires_gate(&mut self, t: usize, ai: usize) -> TResult<Gate> {
        let d = self.trans_depth();
        self.constraint_at(t, d, &mut |tr| tr.action_gate(ai))
    }

    /// 状態 `t` から次の状態へのステップが `spec` どおりであるゲート。操作のない仕様では `TRUE`。
    /// `Any` は `transition_gate(t, allow_stutter)` と同じ。`Stutter` は `allow_stutter` のときだけ成り立ちうる。
    pub fn step_gate(&mut self, t: usize, spec: &StepSpec, allow_stutter: bool) -> TResult<Gate> {
        match spec {
            StepSpec::Any => self.transition_gate(t, allow_stutter),
            StepSpec::Stutter => {
                if !allow_stutter {
                    return Ok(Gate::FALSE);
                }
                self.at(t, |tr| tr.stutter_gate())
            }
            StepSpec::Action { action, args } => {
                let d = self.trans_depth();
                self.constraint_at(t, d, &mut |tr| {
                    tr.given_tuples = args.clone();
                    let r = tr.action_gate(*action);
                    tr.given_tuples.clear();
                    r
                })
            }
        }
    }

    /// 状態 `i` と状態 `j` で、すべての `var` の値（`var` のフィールドと `var` の sig）が同じ。
    /// 無界の検査（k-帰納法）の「単純な道」（どの 2 つの状態も違う）に使う。
    pub fn states_equal_gate(&mut self, i: usize, j: usize) -> Gate {
        // 時間で変わらないものは 2 つの状態で同じゲートなので、`equal` は定数の真になる
        let mut gs = Vec::new();
        for f in 0..self.field_mats[i].len() {
            let (a, b) = (self.field_mats[i][f].clone(), self.field_mats[j][f].clone());
            gs.push(a.equal(&mut self.c, &b));
        }
        for s in 0..self.sig_mats[i].len() {
            let (a, b) = (self.sig_mats[i][s].clone(), self.sig_mats[j][s].clone());
            gs.push(a.equal(&mut self.c, &b));
        }
        self.c.and(&gs)
    }

    /// すべての `var` の値が次の状態で変わらない。
    fn stutter_gate(&mut self) -> TResult<Gate> {
        let m = self.model;
        let mut gs = Vec::new();
        for (i, fd) in m.fields.iter().enumerate() {
            if fd.is_var {
                let next = self.next_mat(RelRef::Field(FieldId(i as u32)))?;
                let now = self.field_mats[self.cur][i].clone();
                gs.push(next.equal(&mut self.c, &now));
            }
        }
        for (i, sg) in m.sigs.iter().enumerate() {
            if sg.is_var {
                let next = self.next_mat(RelRef::Sig(SigId(i as u32)))?;
                let now = self.sig_mats[self.cur][i].clone();
                gs.push(next.equal(&mut self.c, &now));
            }
        }
        Ok(self.c.and(&gs))
    }

    // ---- 公平性（Round 17。grammar 18 章） ----

    /// 公平性の仮定を課した翻訳か（`fairness_gate` を呼んだ）。
    pub fn fairness_imposed(&self) -> bool {
        self.fair_imposed
    }

    /// 引数の組ごとの公平性で、整数の引数を持つ操作と引数の組の数（8 組以上のもの。警告 E0424）。
    pub fn fair_int_tuples(&self) -> &[(String, usize)] {
        &self.fair_int_tuples
    }

    /// 公平性の仮定を課す操作があるか（`option fairness = off` なら無し）。
    pub fn has_fairness(&self) -> bool {
        self.lasso
            && self.model.options.fairness
            && self.model.actions.iter().any(|a| a.fair.is_some())
    }

    /// ラッソの輪（戻り先以降の状態）の上で、`p[t]` が無限に何度も起きる（`always eventually p`）。
    fn infinitely_often(&mut self, p: &[Gate]) -> Gate {
        let mut alts = Vec::with_capacity(p.len());
        for (t, &g) in p.iter().enumerate() {
            let inl = self.in_loop[t];
            alts.push(self.c.and2(inl, g));
        }
        self.c.or(&alts)
    }

    /// 操作 `ai` の公平性の「対象」の並び。引数の組ごとなら、引数の範囲に入りうる原子の組すべて
    /// （`(引数, 原子)` の並び）。操作全体（`fair any`・引数なし）なら、指定なしの 1 つだけ。
    fn fair_instances(&mut self, ai: usize) -> TResult<Vec<FairInstance>> {
        let model = self.model;
        let a = &model.actions[ai];
        let per_arg = a.fair.is_some_and(|f| !f.any);
        if !per_arg || a.params.is_empty() {
            return Ok(vec![Vec::new()]);
        }
        let mut out = Vec::new();
        let mut cur = Vec::new();
        self.fair_rec(&a.params, 0, &mut cur, &mut out)?;
        Ok(out)
    }

    fn fair_rec(
        &mut self,
        params: &[VarId],
        idx: usize,
        cur: &mut FairInstance,
        out: &mut Vec<FairInstance>,
    ) -> TResult<()> {
        if idx == params.len() {
            out.push(cur.clone());
            return self.check_limit();
        }
        let model = self.model;
        let v = params[idx];
        let Some(dom) = model.var(v).domain.as_deref() else {
            return internal("引数の定義域がない");
        };
        // 範囲は状態ごとに変わりうる（`var sig`）ので、どこかの状態で入りうる原子を集める
        let mut cands: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        for t in 0..self.states {
            let d = self.at(t, |tr| tr.rel(dom))?;
            if d.arity() != 1 {
                return unsupported("引数の定義域が 1 項でない操作の公平性");
            }
            for (tu, g) in d.iter() {
                if g != Gate::FALSE {
                    cands.insert(tu[0]);
                }
            }
        }
        for a in cands {
            if out.len() >= MAX_FAIR_INSTANCES {
                return unsupported("公平性の対象（引数の組）が多すぎる操作");
            }
            // あとの引数の範囲が前の引数に依るとき（`o: Order, i: o.items`）のために束縛しておく
            self.env[v.index()] = Some(Val::Rel(self.singleton(a)));
            cur.push((v, vec![a]));
            self.fair_rec(params, idx + 1, cur, out)?;
            cur.pop();
        }
        Ok(())
    }

    /// 公平性の対象（操作の引数の組、または操作全体）ごとの、各時刻の enabled・exec のゲート。
    /// `en[t]` は状態 `t` で実行できる（`t < states`）、`ex[t]` は状態 `t` から次の状態への遷移が操作の本体とフレームを
    /// 満たす（`t < edges`。ラッソの最後の状態の次は戻り先）。公平な操作がなければ空。
    pub fn fairness_items(&mut self, edges: usize) -> TResult<Vec<FairItem>> {
        if !self.has_fairness() {
            return Ok(Vec::new());
        }
        let model = self.model;
        let mut out = Vec::new();
        for (ai, action) in model.actions.iter().enumerate() {
            let Some(fair) = action.fair else {
                continue;
            };
            let insts = self.fair_instances(ai)?;
            let has_int = action.params.iter().any(|&v| {
                matches!(&model.var(v).sort, Sort::Int)
                    || matches!(&model.var(v).sort, Sort::Rel(r) if r.is_int_set())
            });
            if has_int && !fair.any && insts.len() >= 8 {
                self.fair_int_tuples
                    .push((action.name.clone(), insts.len()));
            }
            for inst in insts {
                let mut en = Vec::with_capacity(self.states);
                let mut ex = Vec::with_capacity(edges);
                for t in 0..self.states {
                    self.given_args = inst.clone();
                    let e = self.enabled_gate(t, ai);
                    let x = if t < edges {
                        Some(self.at(t, |tr| tr.action_gate(ai)))
                    } else {
                        None
                    };
                    self.given_args.clear();
                    en.push(e?);
                    if let Some(x) = x {
                        ex.push(x?);
                    }
                }
                out.push(FairItem {
                    strong: fair.strong,
                    en,
                    ex,
                });
                self.check_limit()?;
            }
        }
        Ok(out)
    }

    /// 公平性の仮定すべて（ラッソの輪の上）。`fair action` がなければ `TRUE`。
    ///
    /// 弱い公平性: `always eventually (¬enabled(A) ∨ A を実行)`、強い公平性: `always eventually enabled(A) ⇒ always eventually A を実行`。
    /// 「実行」は、その遷移が操作の本体とフレームを満たすこと（stutter や別の操作の遷移は数えない。その遷移が両方を満たしてしまう
    /// 場合は、どちらとも数える）。「enabled」は操作のガード（`check deadlock` と同じ定義）が引数つきで成り立つこと。
    /// 輪は戻り先から最後の状態までで、`in_loop[t]` が輪の中の状態を表す。
    pub fn fairness_gate(&mut self) -> TResult<Gate> {
        if !self.has_fairness() {
            return Ok(Gate::TRUE);
        }
        self.fair_imposed = true;
        let items = self.fairness_items(self.states)?;
        let mut all = Vec::new();
        for it in items {
            let g = if it.strong {
                // `always eventually enabled` ならば `always eventually 実行`
                let ien = self.infinitely_often(&it.en);
                let iex = self.infinitely_often(&it.ex);
                self.c.implies(ien, iex)
            } else {
                // `always eventually (not enabled or 実行)`
                let p: Vec<Gate> = (0..self.states)
                    .map(|t| self.c.or2(!it.en[t], it.ex[t]))
                    .collect();
                self.infinitely_often(&p)
            };
            all.push(g);
        }
        Ok(self.c.and(&all))
    }

    /// 操作 `ai` を、いまの状態でどれかの引数で実行する（`∃ 引数: 本体 ∧ フレーム`）。
    fn action_gate(&mut self, ai: usize) -> TResult<Gate> {
        let model = self.model;
        let a = &model.actions[ai];
        self.exists_params(&a.params, &a.disj_groups, &mut |tr| {
            let body = tr.boolean(&a.body)?;
            let frame = tr.frame_gate(a)?;
            Ok(tr.c.and2(body, frame))
        })
    }

    /// 操作の発生 `a[args]`（Round 26。grammar 21 章）: いまの位置から次の位置への遷移が、操作 `a` を `args` で実行した
    /// ものとして成り立つ（引数が範囲・宣言の多重度・`disj` を満たし、本体とフレームが成り立つ）。引数は呼んだ位置の値で束ねる
    /// （述語の呼び出しと同じ）。公平性の「実行」（`action_gate`）と同じ意味で、引数だけを式で与える。
    /// 整数の引数が桁あふれで未定義なら、引数が空の集合になり、`one` の引数の範囲に入らないので偽。
    fn occurs_gate(&mut self, action: ActionId, args: &[TExpr]) -> TResult<Gate> {
        self.need_lasso()?;
        let model = self.model;
        let a = &model.actions[action.index()];
        let mut vals = Vec::with_capacity(args.len());
        for x in args {
            vals.push(self.arg_val(x)?);
        }
        let mats: Vec<BoolMatrix> = vals.iter().map(|v| self.val_mat(v)).collect();
        // 引数を操作の仮引数に束ねる（範囲は、前の引数を束ねたあとで評価する）
        for (q, m) in a.params.iter().zip(&mats) {
            self.bind_rel(*q, m.clone());
        }
        let mut gs: Vec<Gate> = Vec::new();
        for (q, m) in a.params.iter().zip(&mats) {
            let lv = model.var(*q);
            let Some(dom) = lv.domain.as_deref() else {
                return internal("引数の定義域がない");
            };
            let d = self.rel(dom)?;
            if d.arity() != m.arity() {
                return internal("操作の発生の引数の項数が定義域と合わない");
            }
            gs.push(m.subset(&mut self.c, &d));
            gs.push(self.decl_mult_gate(lv.decl_mult, m));
        }
        for grp in &a.disj_groups {
            for (i, x) in grp.iter().enumerate() {
                for y in &grp[i + 1..] {
                    let (Some(px), Some(py)) = (
                        a.params.iter().position(|q| q == x),
                        a.params.iter().position(|q| q == y),
                    ) else {
                        continue;
                    };
                    let both = mats[px].inter(&mut self.c, &mats[py]);
                    gs.push(both.no(&mut self.c));
                }
            }
        }
        if gs.contains(&Gate::FALSE) {
            return Ok(Gate::FALSE);
        }
        gs.push(self.boolean(&a.body)?);
        gs.push(self.frame_gate(a)?);
        Ok(self.c.and(&gs))
    }

    /// 操作 `ai` のガードを満たす引数があるか（`check deadlock` の「実行できる」の近似）。
    pub fn enabled_gate(&mut self, t: usize, ai: usize) -> TResult<Gate> {
        self.at(t, |tr| {
            let model = tr.model;
            let a = &model.actions[ai];
            let guard = a.guard(model);
            // 「実行できない」は否定の中で使うので、自由な入力ではなく数え上げで展開する
            tr.expand_set_params = true;
            let r = tr.exists_params(&a.params, &a.disj_groups, &mut |tr| {
                let mut gs = Vec::with_capacity(guard.len());
                for g in &guard {
                    gs.push(tr.boolean(g)?);
                }
                Ok(tr.c.and(&gs))
            });
            tr.expand_set_params = false;
            r
        })
    }

    /// 操作 `ai` のガードの項 `k`（`a.guard(model)` の添字）だけが偽で、ほかの項は真になる引数があるか
    /// （`testgen` の reject の網羅用。Round 33）。
    pub fn guard_term_only_false_gate(&mut self, t: usize, ai: usize, k: usize) -> TResult<Gate> {
        self.at(t, |tr| {
            let model = tr.model;
            let a = &model.actions[ai];
            let guard = a.guard(model);
            tr.expand_set_params = true;
            let r = tr.exists_params(&a.params, &a.disj_groups, &mut |tr| {
                let mut gs = Vec::with_capacity(guard.len());
                for (j, g) in guard.iter().enumerate() {
                    let x = tr.boolean(g)?;
                    gs.push(if j == k { tr.c.not(x) } else { x });
                }
                Ok(tr.c.and(&gs))
            });
            tr.expand_set_params = false;
            r
        })
    }

    /// 行列 `m` のタプルのうち、すべての列が `set`（1 項）に入っているものだけを残す。
    fn restrict_all(&mut self, m: &BoolMatrix, set: &BoolMatrix) -> BoolMatrix {
        let mut out = BoolMatrix::empty(self.n(), m.arity());
        for (t, g) in m.iter() {
            let mut gs = vec![g];
            gs.extend(t.iter().map(|&a| set.get(&[a])));
            let x = self.c.and(&gs);
            out.set(&t, x);
        }
        out
    }

    /// 触れなかった `var` の値が変わらない（grammar 3.6 のフレーム）。引数は束縛済みでなければならない。
    ///
    /// `var sig` があるときは、いまの状態と次の状態の**両方に存在する原子だけ**で比べる
    /// （消える原子の行は必ず消え、現れる原子の行は新しく決まるため）。
    fn frame_gate(&mut self, a: &ActionDef) -> TResult<Gate> {
        let mut gs = Vec::new();
        let common = if self.sig_varying.iter().any(|&v| v) {
            let now = self.univs[self.cur].clone();
            let succ = self.succ_states()?;
            let parts: Vec<(Gate, BoolMatrix)> = succ
                .iter()
                .map(|&(g, l)| (g, self.univs[l].clone()))
                .collect();
            let next = self.guarded_union(parts);
            Some(now.inter(&mut self.c, &next))
        } else {
            None
        };
        for (f, kind) in &a.frame.fields {
            let mut now = self.field_mats[self.cur][f.index()].clone();
            match kind {
                FrameKind::Untouched => {
                    let mut next = self.next_mat(RelRef::Field(*f))?;
                    if let Some(c) = &common {
                        next = self.restrict_all(&next, c);
                        now = self.restrict_all(&now, c);
                    }
                    gs.push(next.equal(&mut self.c, &now));
                }
                FrameKind::Rows(ps) => {
                    let mut x = BoolMatrix::empty(self.n(), 1);
                    for p in ps {
                        let Some(Val::Rel(v)) = self.env[p.index()].clone() else {
                            return internal("束縛されていない引数（フレーム）");
                        };
                        x = x.union(&mut self.c, &v);
                    }
                    let univ = self.univs[self.cur].clone();
                    let rest = univ.diff(&mut self.c, &x);
                    let mut next = self.next_mat(RelRef::Field(*f))?;
                    if let Some(c) = &common {
                        next = self.restrict_all(&next, c);
                        now = self.restrict_all(&now, c);
                    }
                    let l = BoolMatrix::dom_restrict(&rest, &mut self.c, &next);
                    let r = BoolMatrix::dom_restrict(&rest, &mut self.c, &now);
                    gs.push(l.equal(&mut self.c, &r));
                }
                FrameKind::Full => {}
            }
        }
        for (sg, kind) in &a.frame.sigs {
            if matches!(kind, FrameKind::Untouched) {
                let now = self.sig_mats[self.cur][sg.index()].clone();
                let next = self.next_mat(RelRef::Sig(*sg))?;
                gs.push(next.equal(&mut self.c, &now));
            }
        }
        Ok(self.c.and(&gs))
    }

    /// 引数を範囲から選んで `leaf` を呼び、`∃ 引数: leaf` を返す。
    /// 1 つの原子を取る引数は範囲のセルごとに展開し、それ以外（`set` など）は自由な入力にする。
    fn exists_params(
        &mut self,
        params: &[VarId],
        disj: &[Vec<VarId>],
        leaf: &mut dyn FnMut(&mut Self) -> TResult<Gate>,
    ) -> TResult<Gate> {
        let mut out = Vec::new();
        self.exists_rec(params, disj, 0, Gate::TRUE, leaf, &mut out)?;
        Ok(self.c.or(&out))
    }

    fn exists_rec(
        &mut self,
        params: &[VarId],
        disj: &[Vec<VarId>],
        idx: usize,
        guard: Gate,
        leaf: &mut dyn FnMut(&mut Self) -> TResult<Gate>,
        out: &mut Vec<Gate>,
    ) -> TResult<()> {
        if idx == params.len() {
            let mut gs = vec![guard];
            for grp in disj {
                for (i, a) in grp.iter().enumerate() {
                    for b in &grp[i + 1..] {
                        let (Some(Val::Rel(x)), Some(Val::Rel(y))) =
                            (self.env[a.index()].clone(), self.env[b.index()].clone())
                        else {
                            continue;
                        };
                        let both = x.inter(&mut self.c, &y);
                        gs.push(both.no(&mut self.c));
                    }
                }
            }
            gs.push(leaf(self)?);
            out.push(self.c.and(&gs));
            return self.check_limit();
        }
        let model = self.model;
        let v = params[idx];
        let lv = model.var(v);
        let Some(dom) = lv.domain.as_deref() else {
            return internal("引数の定義域がない");
        };
        let d = self.rel(dom)?;
        if let Some(tuples) = self
            .given_tuples
            .iter()
            .find(|(gv, _)| *gv == v)
            .map(|(_, a)| a.clone())
        {
            // 指定された引数（タプルの全体）: 範囲に入っていて、宣言の多重度を満たすときだけ成り立つ
            let mut mat = BoolMatrix::empty(self.n(), d.arity());
            let mut gs = vec![guard];
            for tp in &tuples {
                if tp.len() != d.arity() {
                    return internal("引数の組の項数が定義域と合わない");
                }
                gs.push(d.get(tp));
                mat.set(tp, Gate::TRUE);
            }
            gs.push(self.decl_mult_gate(lv.decl_mult, &mat));
            let g2 = self.c.and(&gs);
            if g2 == Gate::FALSE {
                return Ok(());
            }
            self.bind_rel(v, mat);
            return self.exists_rec(params, disj, idx + 1, g2, leaf, out);
        }
        if let Some(atoms) = self
            .given_args
            .iter()
            .find(|(gv, _)| *gv == v)
            .map(|(_, a)| a.clone())
        {
            // 指定された引数: 範囲に入っていて、宣言の多重度を満たすときだけ成り立つ
            if d.arity() != 1 {
                return unsupported("引数の定義域が 1 項でない操作を、ログの引数で指定した");
            }
            let mut mat = BoolMatrix::empty(self.n(), 1);
            let mut gs = vec![guard];
            for &a in &atoms {
                gs.push(d.get(&[a]));
                mat.set(&[a], Gate::TRUE);
            }
            gs.push(self.decl_mult_gate(lv.decl_mult, &mat));
            let g2 = self.c.and(&gs);
            if g2 == Gate::FALSE {
                return Ok(());
            }
            self.bind_rel(v, mat);
            return self.exists_rec(params, disj, idx + 1, g2, leaf, out);
        }
        if lv.decl_mult == DeclMult::One && d.arity() == 1 {
            for (t, g) in d.iter() {
                let g2 = self.c.and2(guard, g);
                if g2 == Gate::FALSE {
                    continue;
                }
                self.env[v.index()] = Some(Val::Rel(self.singleton(t[0])));
                self.exists_rec(params, disj, idx + 1, g2, leaf, out)?;
            }
        } else if self.expand_set_params {
            let cells: Vec<(Vec<usize>, Gate)> = d.iter().collect();
            if cells.len() > MAX_SET_EXPAND {
                return unsupported(
                    "`check deadlock` で、定義域の大きい set の引数を持つ操作（引数の定義域が 10 を超える）",
                );
            }
            for mask in 0u32..(1u32 << cells.len()) {
                let k = mask.count_ones() as usize;
                let ok = match lv.decl_mult {
                    DeclMult::One => k == 1,
                    DeclMult::Lone => k <= 1,
                    DeclMult::Some => k >= 1,
                    DeclMult::Set => true,
                };
                if !ok {
                    continue;
                }
                let mut mat = BoolMatrix::empty(self.n(), d.arity());
                let mut gs = vec![guard];
                for (i, (t, g)) in cells.iter().enumerate() {
                    if (mask >> i) & 1 == 1 {
                        mat.set(t, Gate::TRUE);
                        gs.push(*g);
                    }
                }
                let g2 = self.c.and(&gs);
                if g2 == Gate::FALSE {
                    continue;
                }
                self.bind_rel(v, mat);
                self.exists_rec(params, disj, idx + 1, g2, leaf, out)?;
            }
        } else {
            let (mat, cons) = self.fresh_param(v)?;
            self.bind_rel(v, mat);
            let mut gs = vec![guard];
            gs.extend(cons);
            let g2 = self.c.and(&gs);
            self.exists_rec(params, disj, idx + 1, g2, leaf, out)?;
        }
        Ok(())
    }

    // ---- 式 ----

    // ---- 時相のための補助 ----

    fn need_lasso(&self) -> TResult<()> {
        if self.lasso {
            Ok(())
        } else {
            internal("時相の式を静的な翻訳に使った")
        }
    }

    /// いまの状態の次の状態の候補（選ぶ条件, 状態）。最後の状態以外は 1 つに決まる。
    fn succ_states(&self) -> TResult<Vec<(Gate, usize)>> {
        self.need_lasso()?;
        if self.cur + 1 < self.states {
            return Ok(vec![(Gate::TRUE, self.cur + 1)]);
        }
        Ok(self
            .loops
            .iter()
            .enumerate()
            .filter(|(_, g)| **g != Gate::FALSE)
            .map(|(l, g)| (*g, l))
            .collect())
    }

    /// 条件つきの行列の和（各行列のセルに条件を AND して和をとる）。
    fn guarded_union(&mut self, parts: Vec<(Gate, BoolMatrix)>) -> BoolMatrix {
        let mut it = parts.into_iter();
        let Some((g0, m0)) = it.next() else {
            return BoolMatrix::empty(self.n(), 1);
        };
        let mut out = BoolMatrix::empty(self.n(), m0.arity());
        let mut add = |tr: &mut Self, g: Gate, m: &BoolMatrix| {
            for (t, cell) in m.iter() {
                let x = tr.c.and2(g, cell);
                let y = tr.c.or2(out.get(&t), x);
                out.set(&t, y);
            }
        };
        add(self, g0, &m0);
        for (g, m) in it {
            add(self, g, &m);
        }
        out
    }

    /// 次の状態でのフィールド・sig の値。
    fn next_mat(&mut self, r: RelRef) -> TResult<BoolMatrix> {
        self.need_lasso()?;
        let pick = |tr: &Self, t: usize| match r {
            RelRef::Field(f) => tr.field_mats[t][f.index()].clone(),
            RelRef::Sig(s) => tr.sig_mats[t][s.index()].clone(),
        };
        if self.cur + 1 < self.states {
            return Ok(pick(self, self.cur + 1));
        }
        if let RelRef::Field(f) = r
            && let Some(m) = self.next_last.get(&f.index())
        {
            return Ok(m.clone());
        }
        let succ = self.succ_states()?;
        let parts: Vec<(Gate, BoolMatrix)> =
            succ.iter().map(|&(g, l)| (g, pick(self, l))).collect();
        let m = self.guarded_union(parts);
        if let RelRef::Field(f) = r {
            self.next_last.insert(f.index(), m.clone());
        }
        Ok(m)
    }

    /// 論理式 `a` を全状態で翻訳した値（`values[j]` は状態 `j` で）。
    fn values_all(&mut self, a: &TExpr) -> TResult<Vec<Gate>> {
        let mut out = Vec::with_capacity(self.states);
        for j in 0..self.states {
            out.push(self.at(j, |tr| tr.boolean(a))?);
            self.check_limit()?;
        }
        Ok(out)
    }

    fn rel_inner(&mut self, e: &TExpr) -> TResult<BoolMatrix> {
        use TExprKind::*;
        self.tick()?;
        if e.sort == Sort::Int {
            // 整数を集合として使うときは、その値の原子 1 つ（未定義なら空）
            let iv = self.int(e)?;
            return Ok(self.int_to_set(&iv));
        }
        Ok(match &e.kind {
            Sig(s) => self.sig_mats[self.cur][s.index()].clone(),
            Field(f) => self.field_mats[self.cur][f.index()].clone(),
            Var(v) => match self.env[v.index()].clone() {
                Some(Val::Rel(m)) => m,
                Some(Val::Int(iv)) => self.int_to_set(&iv),
                _ => return internal("束縛されていない変数（関係）"),
            },
            IntSet => self.int_set(),
            SeqInts => self.seq_ints(),
            Univ => self.univs[self.cur].clone(),
            None => BoolMatrix::empty(self.n(), 1),
            Iden => self.idens[self.cur].clone(),
            Union(a, b) => {
                let (x, y) = (self.rel(a)?, self.rel(b)?);
                x.union(&mut self.c, &y)
            }
            Inter(a, b) => {
                let (x, y) = (self.rel(a)?, self.rel(b)?);
                x.inter(&mut self.c, &y)
            }
            Diff(a, b) => {
                let (x, y) = (self.rel(a)?, self.rel(b)?);
                x.diff(&mut self.c, &y)
            }
            Override(a, b) => {
                let (x, y) = (self.rel(a)?, self.rel(b)?);
                x.override_(&mut self.c, &y)
            }
            Join(a, b) => {
                let (x, y) = (self.rel(a)?, self.rel(b)?);
                self.check_cost(x.join_cost(&y))?;
                let r = x.join(&mut self.c, &y);
                self.check_limit()?;
                r
            }
            FieldRef {
                base,
                field,
                primed,
            } => {
                let x = self.rel(base)?;
                let f = if *primed {
                    self.next_mat(RelRef::Field(*field))?
                } else {
                    self.field_mats[self.cur][field.index()].clone()
                };
                x.join(&mut self.c, &f)
            }
            Product { lhs, rhs, .. } => {
                let (x, y) = (self.rel(lhs)?, self.rel(rhs)?);
                self.check_cost(x.product_cost(&y))?;
                let r = x.product(&mut self.c, &y);
                self.check_limit()?;
                r
            }
            DomRestr(s, r) => {
                let (x, y) = (self.rel(s)?, self.rel(r)?);
                BoolMatrix::dom_restrict(&x, &mut self.c, &y)
            }
            RanRestr(r, s) => {
                let (x, y) = (self.rel(r)?, self.rel(s)?);
                BoolMatrix::ran_restrict(&x, &mut self.c, &y)
            }
            Transpose(a) => self.rel(a)?.transpose(),
            Closure(a) => {
                let x = self.rel(a)?;
                let r = self.closure_checked(&x)?;
                self.check_limit()?;
                r
            }
            ReflClosure(a) => {
                let x = self.rel(a)?;
                let cl = self.closure_checked(&x)?;
                let iden = self.idens[self.cur].clone();
                self.check_limit()?;
                cl.union(&mut self.c, &iden)
            }
            IfElse { cond, then, else_ } => {
                let g = self.boolean(cond)?;
                let (x, y) = (self.rel(then)?, self.rel(else_)?);
                BoolMatrix::ite(g, &mut self.c, &x, &y)
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.rel(body)?
            }
            CallFun { fun, args } => {
                let f = self.model.fun(*fun);
                let mut vals = Vec::new();
                for a in args {
                    vals.push(self.arg_val(a)?);
                }
                for (p, v) in f.params.iter().zip(vals) {
                    self.env[p.index()] = Some(v);
                }
                self.rel(&f.body)?
            }
            Comprehension { decls, body } => {
                let arity: usize = decls.iter().map(|d| d.vars.len()).sum();
                let mut mat = BoolMatrix::empty(self.n(), arity);
                self.expand(
                    decls,
                    0,
                    0,
                    Gate::TRUE,
                    &mut Vec::new(),
                    &mut |s, guard, t| {
                        let b = s.boolean(body)?;
                        let g = s.c.and2(guard, b);
                        mat.set(t, g);
                        Ok(())
                    },
                )?;
                mat
            }
            Atom(name) => match self.atom_slots.get(name) {
                Some(&a) => {
                    let mut m = BoolMatrix::empty(self.n(), 1);
                    m.set(&[a], Gate::TRUE);
                    m
                }
                Option::None => return unsupported("atom リテラル（example の外では使えません）"),
            },
            Str(text) => {
                let mut m = BoolMatrix::empty(self.n(), 1);
                if let Some(a) = self.bounds.universe.strs.atom_of(text) {
                    m.set(&[a], Gate::TRUE);
                }
                m
            }
            StringSet => {
                let st = &self.bounds.universe.strs;
                let mut m = BoolMatrix::empty(self.n(), 1);
                for a in st.start..st.start + st.count() {
                    m.set(&[a], Gate::TRUE);
                }
                m
            }
            Prime(a) => {
                let succ = self.succ_states()?;
                let mut parts = Vec::with_capacity(succ.len());
                for (g, s) in succ {
                    let m = self.at(s, |tr| tr.rel(a))?;
                    parts.push((g, m));
                }
                self.guarded_union(parts)
            }
            _ => return internal("関係でない式を関係として翻訳した"),
        })
    }

    fn bind_lets(&mut self, bindings: &[(VarId, TExpr)]) -> TResult<()> {
        for (v, e) in bindings {
            let val = match e.sort {
                Sort::Bool => {
                    let (p, n) = self.bool2(e)?;
                    Val::Bool(p, n)
                }
                Sort::Int => Val::Int(self.int(e)?),
                _ => Val::Rel(self.rel(e)?),
            };
            self.env[v.index()] = Some(val);
        }
        Ok(())
    }

    /// 論理式（「定義されていて真」のゲート `P`）。
    pub fn boolean(&mut self, e: &TExpr) -> TResult<Gate> {
        if self.poison(e) {
            Ok(self.bool2(e)?.0)
        } else {
            self.boolean_plain(e)
        }
    }

    /// 論理式の（肯定, 否定）のゲートの組。整数の原子を含まない式では否定 = 肯定の否定。
    pub fn boolean_pn(&mut self, e: &TExpr) -> TResult<(Gate, Gate)> {
        self.bool2(e)
    }

    fn plain_inner(&mut self, e: &TExpr) -> TResult<Gate> {
        use TExprKind::*;
        self.tick()?;
        Ok(match &e.kind {
            Var(v) => match &self.env[v.index()] {
                Some(Val::Bool(g, _)) => *g,
                _ => return internal("束縛されていない変数（真偽値）"),
            },
            Mult { mult, e } => {
                let x = self.rel(e)?;
                match mult {
                    MultKind::No => x.no(&mut self.c),
                    MultKind::Some => x.some(&mut self.c),
                    MultKind::Lone => x.lone(&mut self.c),
                    MultKind::One => x.one(&mut self.c),
                }
            }
            Compare { op, lhs, rhs } => {
                let (g, ov) = self.compare_core(*op, lhs, rhs)?;
                self.c.and2(!ov, g)
            }
            Not(a) => !self.boolean(a)?,
            And(xs) => {
                let mut gs = Vec::with_capacity(xs.len());
                for x in xs {
                    gs.push(self.boolean(x)?);
                }
                self.c.and(&gs)
            }
            Or(xs) => {
                let mut gs = Vec::with_capacity(xs.len());
                for x in xs {
                    gs.push(self.boolean(x)?);
                }
                self.c.or(&gs)
            }
            Implies(a, b) => {
                let (x, y) = (self.boolean(a)?, self.boolean(b)?);
                self.c.implies(x, y)
            }
            Iff(a, b) => {
                let (x, y) = (self.boolean(a)?, self.boolean(b)?);
                self.c.iff(x, y)
            }
            IfElse { cond, then, else_ } => {
                let g = self.boolean(cond)?;
                let (x, y) = (self.boolean(then)?, self.boolean(else_)?);
                self.c.ite(g, x, y)
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.boolean(body)?
            }
            CallPred { pred, args } => {
                let mut guards = self.pred_setup(*pred, args)?;
                let body = self.boolean(&self.model.pred(*pred).body)?;
                guards.push(body);
                self.c.and(&guards)
            }
            Occurs { action, args } => self.occurs_gate(*action, args)?,
            Quant { quant, decls, body } => self.quant(*quant, decls, body)?,
            Prime(a) | After(a) => {
                let succ = self.succ_states()?;
                let mut gs = Vec::with_capacity(succ.len());
                for (g, s) in succ {
                    let b = self.at(s, |tr| tr.boolean(a))?;
                    gs.push(self.c.and2(g, b));
                }
                self.c.or(&gs)
            }
            Always(a) => {
                self.need_lasso()?;
                let vals = self.values_all(a)?;
                self.always_gate(&vals)
            }
            Eventually(a) => {
                self.need_lasso()?;
                let vals = self.values_all(a)?;
                self.eventually_gate(&vals)
            }
            Until(a, b) => {
                self.need_lasso()?;
                let fs = self.values_all(a)?;
                let gs = self.values_all(b)?;
                self.until_gate(&fs, &gs)
            }
            Releases(a, b) => {
                // a releases b = not (not a until not b)
                self.need_lasso()?;
                let fs: Vec<Gate> = self.values_all(a)?.into_iter().map(|g| !g).collect();
                let gs: Vec<Gate> = self.values_all(b)?.into_iter().map(|g| !g).collect();
                !self.until_gate(&fs, &gs)
            }
            Before(a) => {
                self.need_virt()?;
                if self.cur == 0 {
                    Gate::FALSE
                } else {
                    let t = self.cur - 1;
                    self.at(t, |tr| tr.boolean(a))?
                }
            }
            Once(a) => {
                self.need_virt()?;
                let vals = self.values_upto(a)?;
                self.c.or(&vals)
            }
            Historically(a) => {
                self.need_virt()?;
                let vals = self.values_upto(a)?;
                self.c.and(&vals)
            }
            Since(a, b) => {
                self.need_virt()?;
                let (fs, gs) = (self.values_upto(a)?, self.values_upto(b)?);
                self.since_gate(&fs, &gs)
            }
            Triggered(a, b) => {
                self.need_virt()?;
                let (fs, gs) = (self.values_upto(a)?, self.values_upto(b)?);
                self.triggered_gate(&fs, &gs)
            }
            _ => return internal("論理式でない式を論理式として翻訳した"),
        })
    }

    // ---- 時相演算子（状態ごとの値 `vals[j]` から、いまの状態 `cur` での値を作る） ----

    fn always_gate(&mut self, vals: &[Gate]) -> Gate {
        let t = self.cur;
        let mut gs = Vec::with_capacity(vals.len());
        for (j, &v) in vals.iter().enumerate() {
            if j >= t {
                gs.push(v);
            } else {
                gs.push(self.c.implies(self.in_loop[j], v));
            }
        }
        self.c.and(&gs)
    }

    fn eventually_gate(&mut self, vals: &[Gate]) -> Gate {
        let t = self.cur;
        let mut gs = Vec::with_capacity(vals.len());
        for (j, &v) in vals.iter().enumerate() {
            if j >= t {
                gs.push(v);
            } else {
                gs.push(self.c.and2(self.in_loop[j], v));
            }
        }
        self.c.or(&gs)
    }

    fn until_gate(&mut self, fs: &[Gate], gs: &[Gate]) -> Gate {
        let t = self.cur;
        // 輪に戻ったあと（状態 l..t-1）の続き
        let mut v_chain = vec![Gate::FALSE; t + 1];
        for j in (0..t).rev() {
            let keep = self.c.and2(fs[j], v_chain[j + 1]);
            v_chain[j] = self.c.or2(gs[j], keep);
        }
        let mut conts = Vec::new();
        for (l, &v) in v_chain.iter().enumerate().take(t) {
            conts.push(self.c.and2(self.loops[l], v));
        }
        let mut u = self.c.or(&conts);
        for j in (t..self.states).rev() {
            let keep = self.c.and2(fs[j], u);
            u = self.c.or2(gs[j], keep);
        }
        u
    }

    /// 過去の演算子は展開したラッソの上でだけ翻訳する。
    fn need_virt(&self) -> TResult<()> {
        if self.virt {
            Ok(())
        } else {
            internal("過去の演算子を展開していないラッソで翻訳した")
        }
    }

    /// 論理式 `a` を、位置 0 からいまの位置 `cur` まで翻訳した値。
    fn values_upto(&mut self, a: &TExpr) -> TResult<Vec<Gate>> {
        let t = self.cur;
        let mut out = Vec::with_capacity(t + 1);
        for j in 0..=t {
            out.push(self.at(j, |tr| tr.boolean(a))?);
            self.check_limit()?;
        }
        Ok(out)
    }

    /// 論理式 `a` を、位置 0 からいまの位置まで翻訳した（肯定, 否定）の値。
    fn values_upto2(&mut self, a: &TExpr) -> TResult<(Vec<Gate>, Vec<Gate>)> {
        let t = self.cur;
        let (mut ps, mut ns) = (Vec::new(), Vec::new());
        for j in 0..=t {
            let (p, n) = self.at(j, |tr| tr.bool2(a))?;
            ps.push(p);
            ns.push(n);
            self.check_limit()?;
        }
        Ok((ps, ns))
    }

    /// `a since b`: `S(0) = b(0)`、`S(k) = b(k) or (a(k) and S(k-1))`（最後の位置での値）。
    fn since_gate(&mut self, fs: &[Gate], gs: &[Gate]) -> Gate {
        let mut s = gs[0];
        for k in 1..gs.len() {
            let keep = self.c.and2(fs[k], s);
            s = self.c.or2(gs[k], keep);
        }
        s
    }

    /// `a triggered b`: `T(0) = b(0)`、`T(k) = b(k) and (a(k) or T(k-1))`。
    fn triggered_gate(&mut self, fs: &[Gate], gs: &[Gate]) -> Gate {
        let mut t = gs[0];
        for k in 1..gs.len() {
            let any = self.c.or2(fs[k], t);
            t = self.c.and2(gs[k], any);
        }
        t
    }

    /// `until` の（肯定, 否定）。`(fp, fnn)` は `a` の（肯定, 否定）の値の列、`(gp, gn)` は `b` の。
    fn until_pn(&mut self, fp: &[Gate], fnn: &[Gate], gp: &[Gate], gn: &[Gate]) -> (Gate, Gate) {
        let p = self.until_gate(fp, gp);
        // ¬(a U b) = (¬b) W (¬a ∧ ¬b) = ((¬b) U (¬a ∧ ¬b)) ∨ always ¬b
        let both: Vec<Gate> = fnn
            .iter()
            .zip(gn)
            .map(|(&x, &y)| self.c.and2(x, y))
            .collect();
        let strong = self.until_gate(gn, &both);
        let weak = self.always_gate(gn);
        (p, self.c.or2(strong, weak))
    }

    /// 述語呼び出しの準備: 引数を（呼び出し側の環境で）評価し、`disj` の条件のゲートを返し、
    /// 述語の引数に束縛する。
    fn pred_setup(&mut self, pred: PredId, args: &[TExpr]) -> TResult<Vec<Gate>> {
        let p = self.model.pred(pred);
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.arg_val(a)?);
        }
        // `disj` の引数どうしは重ならない
        let mut guards = Vec::new();
        for g in &p.disj_groups {
            for (i, a) in g.iter().enumerate() {
                for b in &g[i + 1..] {
                    let (Some(x), Some(y)) = (
                        p.params.iter().position(|q| q == a),
                        p.params.iter().position(|q| q == b),
                    ) else {
                        continue;
                    };
                    let mx = self.val_mat(&vals[x]);
                    let my = self.val_mat(&vals[y]);
                    let both = mx.inter(&mut self.c, &my);
                    guards.push(both.no(&mut self.c));
                }
            }
        }
        for (q, v) in p.params.iter().zip(vals) {
            self.env[q.index()] = Some(v);
        }
        Ok(guards)
    }

    /// 引数の値。整数は整数のまま（未定義かどうかを保つ）渡し、それ以外は関係。
    fn arg_val(&mut self, a: &TExpr) -> TResult<Val> {
        if a.sort == Sort::Int {
            Ok(Val::Int(self.int(a)?))
        } else {
            Ok(Val::Rel(self.rel(a)?))
        }
    }

    fn val_mat(&mut self, v: &Val) -> BoolMatrix {
        match v {
            Val::Rel(m) => m.clone(),
            Val::Int(iv) => self.int_to_set(iv),
            Val::Bool(..) => BoolMatrix::empty(self.n(), 1),
        }
    }

    // ---- 整数 ----

    /// オーバーフローを数えるときだけ `g`、数えない（wrap）ときは偽。
    fn ovg(&self, g: Gate) -> Gate {
        if self.reject { g } else { Gate::FALSE }
    }

    fn int_zero(&self) -> IntVal {
        IntVal {
            bv: BitVec::constant(0, self.bits).expect("表せる数の中"),
            ov: Gate::FALSE,
        }
    }

    fn int_const(&self, v: i64) -> IntVal {
        let w = self.bits;
        match BitVec::constant(v, w) {
            Some(bv) => IntVal {
                bv,
                ov: Gate::FALSE,
            },
            None => IntVal {
                bv: BitVec::constant(wrap_value(i128::from(v), w), w).expect("表せる数の中"),
                ov: self.ovg(Gate::TRUE),
            },
        }
    }

    /// 整数の原子すべての集合（`Int`）。整数の原子がなければ空。
    fn int_set(&self) -> BoolMatrix {
        let mut m = BoolMatrix::empty(self.n(), 1);
        if let Some(ia) = self.bounds.universe.ints {
            for a in ia.start..ia.start + ia.count() {
                m.set(&[a], Gate::TRUE);
            }
        }
        m
    }

    /// 列の添字の集合（整数 `0 .. seq-1`）。
    fn seq_ints(&self) -> BoolMatrix {
        let mut m = BoolMatrix::empty(self.n(), 1);
        if let Some(ia) = self.bounds.universe.ints {
            for v in 0..self.bounds.seq as i64 {
                if let Some(a) = ia.atom_of(v) {
                    m.set(&[a], Gate::TRUE);
                }
            }
        }
        m
    }

    /// 整数を集合にする（その値の原子 1 つ。未定義なら空）。
    fn int_to_set(&mut self, iv: &IntVal) -> BoolMatrix {
        let mut m = BoolMatrix::empty(self.n(), 1);
        if let Some(ia) = self.bounds.universe.ints {
            let ok = !iv.ov;
            // 値が定数なら、その値の原子 1 つだけが集合に入る（全原子と比べる回路を作らない。量化した整数の葉で効く）
            if (iv.ov == Gate::FALSE || iv.ov == Gate::TRUE)
                && let Some(v) = iv.bv.as_const()
            {
                if iv.ov == Gate::FALSE
                    && let Some(a) = ia.atom_of(v)
                {
                    m.set(&[a], Gate::TRUE);
                }
                return m;
            }
            for k in 0..ia.count() {
                let cv = BitVec::constant(ia.min() + k as i64, self.bits).expect("表せる数の中");
                let eq = iv.bv.eq(&mut self.c, &cv);
                let g = self.c.and2(ok, eq);
                m.set(&[ia.start + k], g);
            }
        }
        m
    }

    /// 整数の原子の集合を整数にする（要素の値の和。Alloy の `int[e]`）。
    fn int_of_rel(&mut self, m: &BoolMatrix) -> IntVal {
        let w = self.bits;
        let mut terms: Vec<(Gate, BitVec)> = Vec::new();
        if let Some(ia) = self.bounds.universe.ints {
            for (t, g) in m.iter() {
                if let Some(v) = ia.value_of(t[0]) {
                    terms.push((g, BitVec::constant(v, w).expect("表せる数の中")));
                }
            }
        }
        if terms.is_empty() {
            return self.int_zero();
        }
        // 項が 1 つなら、和は「条件を満たすならその値、そうでなければ 0」で、オーバーフローはしない。
        // 量化子で束縛した整数の変数（1 つの原子の集合）が、葉ごとにここを通るので、加算木を作らず直接作る
        if let [(g, v)] = terms.as_slice() {
            let bits: Vec<Gate> = v.bits().iter().map(|&b| self.c.and2(*g, b)).collect();
            return IntVal {
                bv: BitVec::from_bits(bits),
                ov: Gate::FALSE,
            };
        }
        let (bv, o) = bitvec::sum(&mut self.c, &terms);
        IntVal {
            bv,
            ov: self.ovg(o),
        }
    }

    /// 式 `e`（行列 `m`）が、フィールドの多重度のせいで、どのインスタンスでも高々 1 つの原子の集合になるか。
    /// `x.f`（`x` は高々 1 つの原子の集合、`f` は `one`・`lone` の 2 項のフィールド）がそう。
    /// フィールドの多重度は、全部の状態で必ず課される（`build_fields`）ので、その制約を満たさないインスタンスは、そもそも解にならない。
    fn at_most_one_by_field(&mut self, e: &TExpr, m: &BoolMatrix) -> bool {
        let TExprKind::FieldRef { base, field, .. } = &e.kind else {
            return false;
        };
        if !self.allow_exclusive {
            return false;
        }
        let fd = self.model.field(*field);
        let ok = fd.arity == 2
            && matches!(effective_field_mult(fd), DeclMult::One | DeclMult::Lone)
            && m.arity() == 1
            && self.at_most_one_cell(base);
        if ok {
            self.exclusive_fields.insert(*field);
        }
        ok
    }

    /// 式 `base` の行列が、高々 1 つのセルしか持たないか（`rel` を使い回した結果を見る。新しい回路は作らない）。
    fn at_most_one_cell(&mut self, base: &TExpr) -> bool {
        self.rel(base).is_ok_and(|b| b.len() <= 1)
    }

    /// 高々 1 つの原子の集合（`at_most_one_by_field`）を整数にする。和は、その 1 つの値そのものなので、
    /// 加算木を作らずに、ビットごとに「その位が 1 の値の原子のゲート」の OR にする。オーバーフローはしない。
    fn int_of_rel_exclusive(&mut self, m: &BoolMatrix) -> IntVal {
        let w = self.bits;
        let Some(ia) = self.bounds.universe.ints else {
            return self.int_zero();
        };
        let mut per_bit: Vec<Vec<Gate>> = vec![Vec::new(); w];
        for (t, g) in m.iter() {
            if let Some(v) = ia.value_of(t[0]) {
                for (k, slot) in per_bit.iter_mut().enumerate() {
                    if (v >> k) & 1 == 1 {
                        slot.push(g);
                    }
                }
            }
        }
        let bits: Vec<Gate> = per_bit.iter().map(|gs| self.c.or(gs)).collect();
        IntVal {
            bv: BitVec::from_bits(bits),
            ov: Gate::FALSE,
        }
    }

    /// 整数の文脈の `cond => then else else_`。
    fn int_ite(&mut self, cond: &TExpr, then: &TExpr, else_: &TExpr) -> TResult<IntVal> {
        let (cp, cn) = self.bool2(cond)?;
        let t = self.int(then)?;
        let el = self.int(else_)?;
        let bv = BitVec::ite(&mut self.c, cp, &t.bv, &el.bv);
        let branch = self.c.ite(cp, t.ov, el.ov);
        let ov = if cn == !cp {
            branch
        } else {
            let defined = self.c.or2(cp, cn);
            self.c.or2(!defined, branch)
        };
        Ok(IntVal { bv, ov })
    }

    /// 整数の式を翻訳する。整数でない（`Int` の集合の）式は、要素の値の和にする。
    fn int_inner(&mut self, e: &TExpr) -> TResult<IntVal> {
        use TExprKind::*;
        self.tick()?;
        if e.sort != Sort::Int {
            match &e.kind {
                Var(v) => {
                    if let Some(Val::Int(iv)) = &self.env[v.index()] {
                        return Ok(iv.clone());
                    }
                }
                // 関数の本体が整数の集合でも、本体を整数として翻訳する（呼び出しの行列を作って和をとらない。B31 と同じ理由）
                CallFun { fun, args } => {
                    let f = self.model.fun(*fun);
                    let mut vals = Vec::new();
                    for a in args {
                        vals.push(self.arg_val(a)?);
                    }
                    for (p, v) in f.params.iter().zip(vals) {
                        self.env[p.index()] = Some(v);
                    }
                    return self.int(&f.body);
                }
                // 整数の文脈の `c => a else b`（a・b は整数の集合）は、和をとってから選ぶ（選んでから和をとらない）。
                // 要素の値の和は条件の外に出せる（セルごとの ite の和 = ite の和）。選んでから和をとると、
                // 和の加算木が条件の ite を通ることになり、bits を 1 つ増やすごとに SAT が桁違いに遅くなった（B31）
                IfElse { cond, then, else_ } => return self.int_ite(cond, then, else_),
                _ => {}
            }
            let m = self.rel(e)?;
            if self.at_most_one_by_field(e, &m) {
                return Ok(self.int_of_rel_exclusive(&m));
            }
            return Ok(self.int_of_rel(&m));
        }
        Ok(match &e.kind {
            Int(v) => self.int_const(*v),
            Card(a) => {
                let m = self.rel(a)?;
                let gates: Vec<Gate> = m.iter().map(|(_, g)| g).collect();
                let (bv, o) = bitvec::count(&mut self.c, &gates, self.bits);
                IntVal {
                    bv,
                    ov: self.ovg(o),
                }
            }
            IntOp { op, args } => {
                let a = self.int(&args[0])?;
                let b = self.int(&args[1])?;
                let (bv, own) = match op {
                    IntOpKind::Plus => a.bv.add(&mut self.c, &b.bv),
                    IntOpKind::Minus => a.bv.sub(&mut self.c, &b.bv),
                    IntOpKind::Mul => a.bv.mul(&mut self.c, &b.bv),
                    IntOpKind::Div => a.bv.div(&mut self.c, &b.bv),
                    IntOpKind::Rem => a.bv.rem(&mut self.c, &b.bv),
                };
                let mut ovs = vec![a.ov, b.ov];
                match op {
                    IntOpKind::Div | IntOpKind::Rem => {
                        // 0 での除算・剰余は、どちらのモードでも未定義
                        let nb: Vec<Gate> = b.bv.bits().iter().map(|&g| !g).collect();
                        ovs.push(self.c.and(&nb));
                        if *op == IntOpKind::Div {
                            ovs.push(self.ovg(own));
                        }
                    }
                    _ => ovs.push(self.ovg(own)),
                }
                IntVal {
                    bv,
                    ov: self.c.or(&ovs),
                }
            }
            Quant { quant, decls, body } if is_sum(*quant) => {
                let mut terms: Vec<(Gate, BitVec)> = Vec::new();
                let mut ovs: Vec<Gate> = Vec::new();
                self.expand(
                    decls,
                    0,
                    0,
                    Gate::TRUE,
                    &mut Vec::new(),
                    &mut |s, guard, _| {
                        let iv = s.int(body)?;
                        let o = s.c.and2(guard, iv.ov);
                        ovs.push(o);
                        terms.push((guard, iv.bv));
                        Ok(())
                    },
                )?;
                if terms.is_empty() {
                    return Ok(self.int_zero());
                }
                let (bv, o) = bitvec::sum(&mut self.c, &terms);
                ovs.push(self.ovg(o));
                IntVal {
                    bv,
                    ov: self.c.or(&ovs),
                }
            }
            IfElse { cond, then, else_ } => self.int_ite(cond, then, else_)?,
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.int(body)?
            }
            Var(v) => match &self.env[v.index()] {
                Some(Val::Int(iv)) => iv.clone(),
                _ => return internal("束縛されていない変数（整数）"),
            },
            CallFun { fun, args } => {
                let f = self.model.fun(*fun);
                let mut vals = Vec::new();
                for a in args {
                    vals.push(self.arg_val(a)?);
                }
                for (p, v) in f.params.iter().zip(vals) {
                    self.env[p.index()] = Some(v);
                }
                self.int(&f.body)?
            }
            _ => return internal("整数でない式を整数として翻訳した"),
        })
    }

    /// 式が整数の値を返すか（整数の式、または本体が整数の式である関数の呼び出し。B62）。
    /// 関数の呼び出しの型は宣言の型（`one Int` などの集合）なので、`sort` だけで見ると、本体の桁あふれが比較の「未定義」に伝わらず、
    /// 呼び出しが空の集合になって `r.q = f[r]` が偽（反例）になる（同じ式を関数にせず直接書くと、その解は数えない）。
    fn int_valued(&self, e: &TExpr) -> bool {
        match &e.kind {
            _ if e.sort == Sort::Int => true,
            TExprKind::CallFun { fun, .. } => self.int_valued(&self.model.fun(*fun).body),
            _ => false,
        }
    }

    /// 比較。（比較の結果, 未定義のゲート）。
    fn compare_core(&mut self, op: CmpOp, lhs: &TExpr, rhs: &TExpr) -> TResult<(Gate, Gate)> {
        if matches!(op, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge) {
            let a = self.int(lhs)?;
            let b = self.int(rhs)?;
            let g = match op {
                CmpOp::Lt => a.bv.lt(&mut self.c, &b.bv),
                CmpOp::Gt => a.bv.gt(&mut self.c, &b.bv),
                CmpOp::Le => a.bv.le(&mut self.c, &b.bv),
                _ => a.bv.ge(&mut self.c, &b.bv),
            };
            let ov = self.c.or2(a.ov, b.ov);
            return Ok((g, ov));
        }
        if self.int_valued(lhs) && self.int_valued(rhs) {
            let a = self.int(lhs)?;
            let b = self.int(rhs)?;
            let eq = a.bv.eq(&mut self.c, &b.bv);
            let ov = self.c.or2(a.ov, b.ov);
            return Ok((if op == CmpOp::Neq { !eq } else { eq }, ov));
        }
        // 集合どうし（整数と集合の比較は、整数をその値の原子 1 つにして比べる）
        let mut ov = Gate::FALSE;
        let mut mats = Vec::with_capacity(2);
        for side in [lhs, rhs] {
            if self.int_valued(side) {
                let iv = self.int(side)?;
                ov = self.c.or2(ov, iv.ov);
                mats.push(self.int_to_set(&iv));
            } else {
                mats.push(self.rel(side)?);
            }
        }
        let (x, y) = (&mats[0], &mats[1]);
        let g = match op {
            CmpOp::In => x.subset(&mut self.c, y),
            CmpOp::Eq => x.equal(&mut self.c, y),
            _ => !x.equal(&mut self.c, y),
        };
        Ok((g, ov))
    }

    /// 式が「未定義になりうる原子」（整数の比較など）を含むか。含むときだけ（肯定, 否定）の組で翻訳する。
    /// reject のときは整数を使う比較すべて、wrap のときは 0 での除算・剰余を含むものだけ。
    fn poison(&mut self, e: &TExpr) -> bool {
        let key = e as *const TExpr as usize;
        if let Some(&b) = self.poison_memo.get(&key) {
            return b;
        }
        // 操作の発生は 2 値（引数が未定義なら偽。grammar 21 章）。引数・本体の未定義は外に漏らさない
        if matches!(e.kind, TExprKind::Occurs { .. }) {
            self.poison_memo.insert(key, false);
            return false;
        }
        let mut r = match &e.kind {
            TExprKind::Compare { op, lhs, rhs } => {
                self.reject
                    && (matches!(op, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge)
                        || self.int_valued(lhs)
                        || self.int_valued(rhs))
            }
            TExprKind::IntOp {
                op: IntOpKind::Div | IntOpKind::Rem,
                ..
            } => true,
            _ => false,
        };
        if !r {
            r = e.children().into_iter().any(|c| self.poison(c));
        }
        if !r {
            let model = self.model;
            r = match &e.kind {
                TExprKind::CallPred { pred, .. } => self.poison(&model.pred(*pred).body),
                TExprKind::CallFun { fun, .. } => self.poison(&model.fun(*fun).body),
                _ => false,
            };
        }
        self.poison_memo.insert(key, r);
        r
    }

    /// 論理式の（肯定, 否定）の組。
    fn bool2_inner(&mut self, e: &TExpr) -> TResult<(Gate, Gate)> {
        use TExprKind::*;
        if let Var(v) = &e.kind {
            return match &self.env[v.index()] {
                Some(Val::Bool(p, n)) => Ok((*p, *n)),
                _ => internal("束縛されていない変数（真偽値）"),
            };
        }
        if !self.poison(e) {
            let g = self.boolean_plain(e)?;
            return Ok((g, !g));
        }
        self.tick()?;
        Ok(match &e.kind {
            Compare { op, lhs, rhs } => {
                let (g, ov) = self.compare_core(*op, lhs, rhs)?;
                let ok = !ov;
                (self.c.and2(ok, g), self.c.and2(ok, !g))
            }
            Not(a) => {
                let (p, n) = self.bool2(a)?;
                (n, p)
            }
            And(xs) => {
                let (mut ps, mut ns) = (Vec::new(), Vec::new());
                for x in xs {
                    let (p, n) = self.bool2(x)?;
                    ps.push(p);
                    ns.push(n);
                }
                (self.c.and(&ps), self.c.or(&ns))
            }
            Or(xs) => {
                let (mut ps, mut ns) = (Vec::new(), Vec::new());
                for x in xs {
                    let (p, n) = self.bool2(x)?;
                    ps.push(p);
                    ns.push(n);
                }
                (self.c.or(&ps), self.c.and(&ns))
            }
            Implies(a, b) => {
                let (ap, an) = self.bool2(a)?;
                let (bp, bn) = self.bool2(b)?;
                (self.c.or2(an, bp), self.c.and2(ap, bn))
            }
            Iff(a, b) => {
                let (ap, an) = self.bool2(a)?;
                let (bp, bn) = self.bool2(b)?;
                let (t1, t2) = (self.c.and2(ap, bp), self.c.and2(an, bn));
                let (f1, f2) = (self.c.and2(ap, bn), self.c.and2(an, bp));
                (self.c.or2(t1, t2), self.c.or2(f1, f2))
            }
            IfElse { cond, then, else_ } => {
                let (cp, cn) = self.bool2(cond)?;
                let (tp, tn) = self.bool2(then)?;
                let (ep, en) = self.bool2(else_)?;
                let (a1, a2) = (self.c.and2(cp, tp), self.c.and2(cn, ep));
                let (b1, b2) = (self.c.and2(cp, tn), self.c.and2(cn, en));
                (self.c.or2(a1, a2), self.c.or2(b1, b2))
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.bool2(body)?
            }
            CallPred { pred, args } => {
                let mut guards = self.pred_setup(*pred, args)?;
                let (bp, bn) = self.bool2(&self.model.pred(*pred).body)?;
                let all = self.c.and(&guards);
                guards.push(bp);
                let p = self.c.and(&guards);
                let n = self.c.or2(!all, bn);
                (p, n)
            }
            Quant { quant, decls, body } => self.quant2(*quant, decls, body)?,
            Prime(a) | After(a) => {
                let succ = self.succ_states()?;
                let (mut ps, mut ns) = (Vec::new(), Vec::new());
                for (g, s) in succ {
                    let (p, n) = self.at(s, |tr| tr.bool2(a))?;
                    ps.push(self.c.and2(g, p));
                    ns.push(self.c.and2(g, n));
                }
                (self.c.or(&ps), self.c.or(&ns))
            }
            Always(a) => {
                self.need_lasso()?;
                let (ps, ns) = self.values_all2(a)?;
                (self.always_gate(&ps), self.eventually_gate(&ns))
            }
            Eventually(a) => {
                self.need_lasso()?;
                let (ps, ns) = self.values_all2(a)?;
                (self.eventually_gate(&ps), self.always_gate(&ns))
            }
            Until(a, b) => {
                self.need_lasso()?;
                let (fp, fnn) = self.values_all2(a)?;
                let (gp, gn) = self.values_all2(b)?;
                self.until_pn(&fp, &fnn, &gp, &gn)
            }
            Releases(a, b) => {
                // a releases b = not (not a until not b)。`not` は（肯定, 否定）を入れ替える
                self.need_lasso()?;
                let (ap, an) = self.values_all2(a)?;
                let (bp, bn) = self.values_all2(b)?;
                let (up, un) = self.until_pn(&an, &ap, &bn, &bp);
                (un, up)
            }
            Before(a) => {
                self.need_virt()?;
                if self.cur == 0 {
                    (Gate::FALSE, Gate::TRUE)
                } else {
                    let t = self.cur - 1;
                    self.at(t, |tr| tr.bool2(a))?
                }
            }
            Once(a) => {
                self.need_virt()?;
                let (ps, ns) = self.values_upto2(a)?;
                (self.c.or(&ps), self.c.and(&ns))
            }
            Historically(a) => {
                self.need_virt()?;
                let (ps, ns) = self.values_upto2(a)?;
                (self.c.and(&ps), self.c.or(&ns))
            }
            Since(a, b) => {
                self.need_virt()?;
                let (ap, an) = self.values_upto2(a)?;
                let (bp, bn) = self.values_upto2(b)?;
                // 偽: (not a) triggered (not b)
                (self.since_gate(&ap, &bp), self.triggered_gate(&an, &bn))
            }
            Triggered(a, b) => {
                self.need_virt()?;
                let (ap, an) = self.values_upto2(a)?;
                let (bp, bn) = self.values_upto2(b)?;
                // 偽: (not a) since (not b)
                (self.triggered_gate(&ap, &bp), self.since_gate(&an, &bn))
            }
            _ => {
                let g = self.boolean_plain(e)?;
                (g, !g)
            }
        })
    }

    /// 論理式 `a` を全状態で翻訳した（肯定, 否定）の値。
    fn values_all2(&mut self, a: &TExpr) -> TResult<(Vec<Gate>, Vec<Gate>)> {
        let (mut ps, mut ns) = (Vec::new(), Vec::new());
        for j in 0..self.states {
            let (p, n) = self.at(j, |tr| tr.bool2(a))?;
            ps.push(p);
            ns.push(n);
            self.check_limit()?;
        }
        Ok((ps, ns))
    }

    /// 量化子の（肯定, 否定）。
    fn quant2(&mut self, q: Quant, decls: &[QuantDecl], body: &TExpr) -> TResult<(Gate, Gate)> {
        // 各インスタンス（範囲のゲート, 肯定, 否定）
        let mut inst: Vec<(Gate, Gate, Gate)> = Vec::new();
        self.expand(
            decls,
            0,
            0,
            Gate::TRUE,
            &mut Vec::new(),
            &mut |s, guard, _| {
                let (p, n) = s.bool2(body)?;
                inst.push((guard, p, n));
                Ok(())
            },
        )?;
        let mut all_p = Vec::new(); // 範囲に入るなら肯定
        let mut all_n = Vec::new(); // 範囲に入るなら否定
        let mut some_p = Vec::new(); // 範囲に入って肯定
        let mut some_n = Vec::new(); // 範囲に入って否定
        let mut defined = Vec::new();
        for &(g, p, n) in &inst {
            all_p.push(self.c.implies(g, p));
            all_n.push(self.c.implies(g, n));
            some_p.push(self.c.and2(g, p));
            some_n.push(self.c.and2(g, n));
            let d = self.c.or2(p, n);
            defined.push(self.c.implies(g, d));
        }
        Ok(match q {
            Quant::All => (self.c.and(&all_p), self.c.or(&some_n)),
            Quant::Some => (self.c.or(&some_p), self.c.and(&all_n)),
            Quant::No => (self.c.and(&all_n), self.c.or(&some_p)),
            Quant::Lone | Quant::One => {
                let d = self.c.and(&defined);
                let cnt = if q == Quant::Lone {
                    self.c.at_most(&some_p, 1)
                } else {
                    self.c.exactly(&some_p, 1)
                };
                (self.c.and2(d, cnt), self.c.and2(d, !cnt))
            }
            Quant::Sum => return internal("sum を論理式として翻訳した"),
        })
    }

    fn quant(&mut self, q: Quant, decls: &[QuantDecl], body: &TExpr) -> TResult<Gate> {
        let all = q == Quant::All;
        let mut gates: Vec<Gate> = Vec::new();
        self.expand(
            decls,
            0,
            0,
            Gate::TRUE,
            &mut Vec::new(),
            &mut |s, guard, _| {
                let b = s.boolean(body)?;
                let g = if all {
                    s.c.implies(guard, b)
                } else {
                    s.c.and2(guard, b)
                };
                gates.push(g);
                Ok(())
            },
        )?;
        Ok(match q {
            Quant::All => self.c.and(&gates),
            Quant::Some => self.c.or(&gates),
            Quant::No => !self.c.or(&gates),
            Quant::Lone => self.c.at_most(&gates, 1),
            Quant::One => self.c.exactly(&gates, 1),
            Quant::Sum => Gate::FALSE,
        })
    }

    /// 量化子・内包の変数を、範囲の FALSE でないセルごとに束縛して `leaf` を呼ぶ。
    /// `guard` は、これまでの範囲のゲートの AND（`disj` の重複は枝ごと捨てる）。
    fn expand(
        &mut self,
        decls: &[QuantDecl],
        di: usize,
        vi: usize,
        guard: Gate,
        tuple: &mut Vec<usize>,
        leaf: &mut Leaf<'_, Self>,
    ) -> TResult<()> {
        if di == decls.len() {
            self.check_limit()?;
            return leaf(self, guard, tuple);
        }
        let d = &decls[di];
        if vi == d.vars.len() {
            return self.expand(decls, di + 1, 0, guard, tuple, leaf);
        }
        let dom = self.rel(&d.domain)?;
        for (t, g) in dom.iter() {
            let a = t[0];
            if d.disj && tuple[tuple.len() - vi..].contains(&a) {
                continue;
            }
            let guard2 = self.c.and2(guard, g);
            if guard2 == Gate::FALSE {
                continue;
            }
            self.env[d.vars[vi].index()] = Some(Val::Rel(self.singleton(a)));
            tuple.push(a);
            let r = self.expand(decls, di, vi + 1, guard2, tuple, leaf);
            tuple.pop();
            r?;
        }
        Ok(())
    }
}

/// sig が時間で変わりうるか（自分か、`extends` の祖先か、部分集合の親が `var`）。
pub fn sig_is_varying(model: &Model, s: SigId) -> bool {
    fn go(model: &Model, s: SigId, depth: usize) -> bool {
        if depth > model.sigs.len() {
            return false;
        }
        let sg = model.sig(s);
        sg.is_var
            || sg.parent.is_some_and(|p| go(model, p, depth + 1))
            || sg.subset_of.iter().any(|&p| go(model, p, depth + 1))
    }
    go(model, s, 0)
}

/// 型の式が、矢印の鎖（`->` だけでつないだ部分。`+` でつないだ鎖も含む）の中に、多重度つきの矢印を含むか。
/// 括弧の中の矢印も鎖の一部。`&` `-` などの中にある矢印の多重度は鎖の外（[`stray_arrow_mult`]）。
pub fn has_arrow_mult(e: &TExpr) -> bool {
    match &e.kind {
        TExprKind::Product {
            lhs,
            rhs,
            lhs_mult,
            rhs_mult,
        } => lhs_mult.is_some() || rhs_mult.is_some() || has_arrow_mult(lhs) || has_arrow_mult(rhs),
        TExprKind::Union(a, b) => has_arrow_mult(a) || has_arrow_mult(b),
        _ => false,
    }
}

/// フィールドの型に、多重度を効かせられない場所（`&` `-` などの中）の矢印の多重度があるか。
/// （`->` と `+` だけでつないだ鎖の中の多重度は、入れ子でも効く。）
pub fn stray_arrow_mult(e: &TExpr) -> bool {
    match &e.kind {
        TExprKind::Product { lhs, rhs, .. } => stray_arrow_mult(lhs) || stray_arrow_mult(rhs),
        TExprKind::Union(a, b) => stray_arrow_mult(a) || stray_arrow_mult(b),
        _ => {
            let mut found = false;
            e.walk(&mut |n| {
                if let TExprKind::Product {
                    lhs_mult, rhs_mult, ..
                } = &n.kind
                    && (lhs_mult.is_some() || rhs_mult.is_some())
                {
                    found = true;
                }
            });
            found
        }
    }
}
