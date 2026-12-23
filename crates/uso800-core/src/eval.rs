//! 具体的な解（`Instance`）の上で式を評価する評価器。
//!
//! 翻訳器（`translate`）とは別に、意味を素直に（タプルの集合で）書いたもの。次の 3 つに使う。
//!
//! - 反例・例を見つけたあとの**自己検査**（不変条件と性質が本当に成り立つか）
//! - 反例の証拠（witness）と run の skolem（量化子の変数の値）の計算
//! - 翻訳器の**差分テスト**（セルの全割り当てを数え上げて、ソルバーと食い違わないか確かめる）
//!
//! 将来の `uso800 eval` もこれを使う。対応する式は翻訳器と同じ（構造・時相・整数。文字列は未対応）。
//!
//! 整数は幅 `bits`（`Instance::bits`）の 2 の補数で、翻訳器（`translate`）と同じ意味にする。
//! 整数の値は「巻き戻した値と、未定義かどうか」（[`IntVal`]）。未定義は、オーバーフロー（`reject` のとき）と
//! 0 での除算・剰余（どちらのモードでも）。論理式は「定義されていて真」（`P`）と「定義されていて偽」（`N`）の
//! 組で評価し、未定義を含む原子の式は `P` も `N` も偽になる。`eval_bool` は `P`。
//!
//! 時相は**ラッソ**の上で素直に評価する（`Trace`）。式は「いまの状態」`cur` で評価し、`x'`・`after` は
//! 次の状態（最後の状態なら戻り先）、`always`・`eventually`・`until` は `cur` から到達できる状態を
//! たどる順に見る。

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::bounds::{Bounds, effective_field_mult};
use crate::instance::Instance;
use crate::model::Mult as MultKind;
use crate::model::*;
use crate::trace::{InductivePhase, Step, Trace};
use crate::translate::{has_arrow_mult, wrap_value};

pub type Tuple = Vec<usize>;

/// 関係の値（項数つきのタプルの集合）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelVal {
    pub arity: usize,
    pub tuples: BTreeSet<Tuple>,
}

impl RelVal {
    pub fn empty(arity: usize) -> RelVal {
        RelVal {
            arity,
            tuples: BTreeSet::new(),
        }
    }

    pub fn atom(a: usize) -> RelVal {
        RelVal {
            arity: 1,
            tuples: BTreeSet::from([vec![a]]),
        }
    }

    pub fn from_tuples(arity: usize, tuples: impl IntoIterator<Item = Tuple>) -> RelVal {
        RelVal {
            arity,
            tuples: tuples.into_iter().collect(),
        }
    }
}

/// 整数の値（巻き戻した値, 未定義か）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntVal {
    pub v: i64,
    pub ov: bool,
}

#[derive(Clone, Debug)]
pub enum Value {
    /// （肯定, 否定）
    Bool(bool, bool),
    Rel(RelVal),
    Int(IntVal),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalError {
    /// 評価器がまだ扱えない式（時相・整数・文字列など）。
    Unsupported(String),
    /// 型検査を通ったのに起きるはずのない状況。
    Internal(String),
    /// 1 つの遷移で試す引数の組の数が上限を超える（E0903。Round 117）。日本語・英語の文。
    Limit { ja: String, en: String },
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvalError::Unsupported(s) => write!(f, "評価器が未対応の式です: {s}"),
            EvalError::Internal(s) => write!(f, "評価器の内部エラー: {s}"),
            EvalError::Limit { ja, .. } => f.write_str(ja),
        }
    }
}

impl std::error::Error for EvalError {}

/// 評価が期限（`--timeout`）で打ち切られたことを表す `EvalError::Internal` の文（Round 44）。
const TIMEOUT_MSG: &str = "時間の上限に達しました";

impl EvalError {
    /// 期限で打ち切られた評価か（`Evaluator::with_deadline` を付けたときだけ起きる）。
    pub fn is_timeout(&self) -> bool {
        matches!(self, EvalError::Internal(s) if s == TIMEOUT_MSG)
    }
}

type R<T> = Result<T, EvalError>;

fn internal<T>(s: &str) -> R<T> {
    Err(EvalError::Internal(s.to_string()))
}

fn unsupported<T>(s: &str) -> R<T> {
    Err(EvalError::Unsupported(s.to_string()))
}

/// 量化子・内包の変数と、その値。
pub type Binding = Vec<(VarId, RelVal)>;

/// 何を探すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// 式を偽にする束縛（`check` の反例）。
    Falsify,
    /// 式を真にする束縛（`run` の例）。
    Satisfy,
}

pub struct Evaluator<'a> {
    model: &'a Model,
    /// 状態ごとの解（静的な評価では 1 つ）。
    states: &'a [Instance],
    /// 最後の状態の次の状態。
    loop_to: usize,
    /// いまの状態。
    cur: usize,
    env: Vec<Option<Value>>,
    /// 状態ごとの、存在している原子。
    univs: Vec<Vec<usize>>,
    /// 整数のビット幅。
    bits: usize,
    /// オーバーフローを未定義にするか。
    reject: bool,
    /// 式（のアドレス）→「未定義になりうる原子を含むか」。
    poison_memo: BTreeMap<usize, bool>,
    /// `example` の原子の名前 → 宇宙の原子の番号。
    atoms: BTreeMap<String, usize>,
    /// 過去の演算子の入れ子の深さ（式のアドレスごと）。
    past: PastDepth,
    /// 展開したラッソの上にいるとき、位置 → 状態の番号（位置の数 = 長さ）。
    ///
    /// 過去の演算子の値は無限の列の上の位置で決まるので、深さ `d` の式は、ラッソを `(d + 1) × 状態の数` 個の位置に
    /// 展開して評価する（位置 `p` の状態は、次の状態をたどった先。戻り先は最後の「輪の長さ」個の先頭）。
    vmap: Option<Vec<usize>>,
    /// トレースの検査で、公平性の仮定（`fair action`）も確かめるか（既定 `false`）。
    check_fair: bool,
    /// 時相演算子の値のキャッシュ（式のアドレス・位置・展開の長さ・種類 → 世代つきの値）。
    /// 入れ子の時相演算子（`always always … P`）が、位置の数の累乗で遅くならないようにする。
    memo: HashMap<(usize, usize, usize, u8), (u64, u8)>,
    /// 変数の束縛が変わるたびに増える世代（古い世代のキャッシュは使わない）。
    memo_gen: u64,
    /// 式（のアドレス）→ 自由変数がない（量化子・内包・`let` の外の変数を使わない）か。
    closed_memo: HashMap<usize, bool>,
    /// 自由変数のない式の値のキャッシュ（式のアドレス・状態・種類 → 値）。
    /// 入れ子の量化の中にある、量化の変数を使わない内包表記・`sum` などを、組ごとに求め直さないため（Round 44。O3）。
    closed_vals: HashMap<(usize, usize, u8), ClosedVal>,
    /// 評価の期限（`with_deadline` で付けたときだけ。既定はなし）。
    deadline: Option<std::time::Instant>,
    ticks: u32,
    expired: bool,
}

#[derive(Clone, Debug)]
enum ClosedVal {
    Int(IntVal),
    Rel(RelVal),
    Bool(bool),
    Pn(bool, bool),
}

impl<'a> Evaluator<'a> {
    /// `check_trace` で公平性の仮定（`option fairness = off` でなければ、`fair action` すべて）も確かめる（Round 17）。
    pub fn with_fairness(mut self, on: bool) -> Self {
        self.check_fair = on && self.model.options.fairness;
        self
    }

    /// `example` の原子の名前（`` `O0 ``）を式に書けるようにする。
    pub fn with_atoms(mut self, atoms: &std::collections::HashMap<String, usize>) -> Self {
        self.atoms = atoms.iter().map(|(k, v)| (k.clone(), *v)).collect();
        self
    }

    pub fn new(model: &'a Model, inst: &'a Instance) -> Evaluator<'a> {
        Evaluator::over(model, std::slice::from_ref(inst), 0)
    }

    /// トレースの上で評価する。
    pub fn for_trace(model: &'a Model, trace: &'a Trace) -> Evaluator<'a> {
        Evaluator::over(model, &trace.states, trace.loop_to)
    }

    fn over(model: &'a Model, states: &'a [Instance], loop_to: usize) -> Evaluator<'a> {
        Evaluator {
            model,
            states,
            loop_to: loop_to.min(states.len().saturating_sub(1)),
            cur: 0,
            env: vec![None; model.vars.len()],
            univs: states.iter().map(Instance::present_atoms).collect(),
            bits: states.first().map_or(4, |s| s.bits),
            reject: model.options.overflow == OverflowMode::Reject,
            poison_memo: BTreeMap::new(),
            atoms: BTreeMap::new(),
            past: PastDepth::default(),
            vmap: None,
            check_fair: false,
            memo: HashMap::new(),
            memo_gen: 0,
            closed_memo: HashMap::new(),
            closed_vals: HashMap::new(),
            deadline: None,
            ticks: 0,
            expired: false,
        }
    }

    /// このスレッドの時間の上限（`uso800_sat::set_time_limit`）を、評価の期限にする。上限がなければ何もしない
    /// （`Instant::now()` も呼ばない）。期限に達すると、量化子・内包の数え上げが `is_timeout` の誤りで止まる
    /// （反例・例を見つけたあとの後処理に付ける。Round 44）。
    #[must_use]
    pub fn with_deadline(mut self) -> Self {
        self.deadline = uso800_sat::active_deadline();
        self
    }

    /// 期限（`with_deadline`）に達して、評価が打ち切られたことがあるか。あれば `uso800_sat::note_post_timeout` で覚える
    /// （後処理で省いた部分があることを、結果に書くため）。
    pub fn note_if_timed_out(&self) {
        if self.expired {
            uso800_sat::note_post_timeout();
        }
    }

    /// 期限に達したか（数え上げの途中で時々だけ時計を見る）。
    fn check_deadline(&mut self) -> R<()> {
        let Some(d) = self.deadline else {
            return Ok(());
        };
        if !self.expired {
            self.ticks = self.ticks.wrapping_add(1);
            if self.ticks % 256 == 1 && std::time::Instant::now() >= d {
                self.expired = true;
            }
        }
        if self.expired {
            Err(EvalError::Internal(TIMEOUT_MSG.to_string()))
        } else {
            Ok(())
        }
    }

    /// 式 `e` が、外で束縛された変数を使わないか。
    fn is_closed(&mut self, e: &TExpr) -> bool {
        let key = e as *const TExpr as usize;
        if let Some(&b) = self.closed_memo.get(&key) {
            return b;
        }
        let r = Self::free_vars_of(e).is_empty();
        self.closed_memo.insert(key, r);
        r
    }

    /// 式 `e` の自由変数（呼び出しの本体は、引数以外に外の変数を使わない）。
    fn free_vars_of(e: &TExpr) -> Vec<VarId> {
        let mut vars: Vec<VarId> = Vec::new();
        match &e.kind {
            TExprKind::Var(v) => vars.push(*v),
            TExprKind::CallPred { args, .. } | TExprKind::CallFun { args, .. } => {
                for a in args {
                    vars.extend(Self::free_vars_of(a));
                }
            }
            _ => {
                for c in e.children() {
                    vars.extend(Self::free_vars_of(c));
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
        vars
    }

    /// 値を使い回してよい式の鍵（展開したラッソの上ではなく、自由変数がなく、葉でない式だけ）。
    fn closed_key(&mut self, e: &TExpr, mode: u8) -> Option<(usize, usize, u8)> {
        use TExprKind::*;
        if self.vmap.is_some()
            || matches!(
                e.kind,
                Error
                    | Sig(_)
                    | Field(_)
                    | Var(_)
                    | Univ
                    | None
                    | Iden
                    | IntSet
                    | SeqInts
                    | StringSet
                    | Int(_)
                    | Str(_)
                    | Atom(_)
            )
            || !self.is_closed(e)
        {
            return Option::None;
        }
        Some((e as *const TExpr as usize, self.cur, mode))
    }

    /// いまの状態の解。
    pub fn instance(&self) -> &'a Instance {
        &self.states[self.cs()]
    }

    fn inst(&self) -> &'a Instance {
        &self.states[self.cs()]
    }

    /// 整数の原子。解が整数の原子を持たないとき（`run {}` の解に、あとから `Int` を使う式を評価するとき）は、
    /// 解の原子の外（`n` 以降）に、幅 `bits` の整数の原子が全部あるものとする（`check` の意味と同じ。B25）。
    fn ints(&self) -> Option<crate::bounds::IntAtoms> {
        Some(self.inst().eval_ints())
    }

    /// 位置 `p` の状態の番号（展開していなければ `p` のまま）。
    fn sidx(&self, p: usize) -> usize {
        match &self.vmap {
            Some(m) => m[p],
            None => p,
        }
    }

    /// いまの位置の状態の番号。
    fn cs(&self) -> usize {
        self.sidx(self.cur)
    }

    /// 位置の数。
    fn npos(&self) -> usize {
        match &self.vmap {
            Some(m) => m.len(),
            None => self.states.len(),
        }
    }

    /// 式 `e` が過去の演算子を含み、展開していないラッソの上にいるなら、その深さ。
    fn needs_unroll(&mut self, e: &TExpr) -> Option<usize> {
        if self.vmap.is_some() {
            return None;
        }
        let model = self.model;
        match self.past.of(model, e) {
            0 => None,
            d => Some(d),
        }
    }

    /// 式 `e`（過去の演算子の入れ子の深さ `d`）を、展開したラッソの上で評価する。
    fn in_virtual<T>(&mut self, d: usize, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let n = self.states.len();
        let m = (d + 1) * n;
        let mut map = Vec::with_capacity(m);
        let mut s = 0;
        for _ in 0..m {
            map.push(s);
            s = self.succ(s);
        }
        self.vmap = Some(map);
        let r = f(self);
        self.vmap = None;
        r
    }

    /// 評価する状態を変える。
    pub fn set_time(&mut self, t: usize) {
        self.cur = t.min(self.states.len().saturating_sub(1));
    }

    /// 状態 `t` の次の状態。
    pub fn succ(&self, t: usize) -> usize {
        let n = self.npos();
        if t + 1 < n {
            t + 1
        } else if self.vmap.is_some() {
            // 展開したラッソの戻り先: 最後の「輪の長さ」個の先頭
            n - self.states.len() + self.loop_to
        } else {
            self.loop_to
        }
    }

    /// `t` から到達できる状態を、ラッソをたどる順に（繰り返しなしで）返す。
    pub fn reachable(&self, t: usize) -> Vec<usize> {
        let mut seen = vec![false; self.npos()];
        let mut out = Vec::new();
        let mut j = t;
        while !seen[j] {
            seen[j] = true;
            out.push(j);
            j = self.succ(j);
        }
        out
    }

    fn at<T>(&mut self, t: usize, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let old = self.cur;
        self.cur = t;
        let r = f(self);
        self.cur = old;
        r
    }

    /// 状態 `t` で論理式を評価する（`P`: 定義されていて真）。
    pub fn eval_bool_at(&mut self, e: &TExpr, t: usize) -> R<bool> {
        self.at(t, |ev| ev.eval_bool(e))
    }

    /// 状態 `t` で論理式の否定を評価する（`N`: 定義されていて偽）。
    pub fn eval_neg_at(&mut self, e: &TExpr, t: usize) -> R<bool> {
        self.at(t, |ev| ev.eval_neg(e))
    }

    /// 変数に値を束縛する（述語の引数・skolem など）。
    pub fn bind(&mut self, v: VarId, r: RelVal) {
        self.memo_gen += 1;
        self.env[v.index()] = Some(Value::Rel(r));
    }

    fn var_rel(&self, v: VarId) -> R<RelVal> {
        match &self.env[v.index()] {
            Some(Value::Rel(r)) => Ok(r.clone()),
            Some(Value::Int(iv)) => Ok(self.cast_int(*iv)),
            _ => internal("束縛されていない変数（関係）"),
        }
    }

    // ---- 関係 ----

    pub fn eval_rel(&mut self, e: &TExpr) -> R<RelVal> {
        // 値のコピーが再計算より安い、重い式（内包表記・関数の呼び出し・閉包）だけ使い回す
        let costly = matches!(
            e.kind,
            TExprKind::Comprehension { .. }
                | TExprKind::CallFun { .. }
                | TExprKind::Closure(_)
                | TExprKind::ReflClosure(_)
        ) && e.sort != Sort::Int;
        let key = if costly { self.closed_key(e, 0) } else { None };
        let Some(key) = key else {
            return self.eval_rel_raw(e);
        };
        if let Some(ClosedVal::Rel(v)) = self.closed_vals.get(&key) {
            return Ok(v.clone());
        }
        let v = self.eval_rel_raw(e)?;
        self.closed_vals.insert(key, ClosedVal::Rel(v.clone()));
        Ok(v)
    }

    fn eval_rel_raw(&mut self, e: &TExpr) -> R<RelVal> {
        use TExprKind::*;
        if e.sort == Sort::Int {
            let iv = self.eval_int(e)?;
            return Ok(self.cast_int(iv));
        }
        Ok(match &e.kind {
            IntSet => RelVal::from_tuples(
                1,
                self.ints()
                    .map(|ia| (ia.start..ia.start + ia.count()).map(|a| vec![a]))
                    .into_iter()
                    .flatten(),
            ),
            SeqInts => RelVal::from_tuples(
                1,
                self.ints()
                    .map(|ia| {
                        let seq = self.inst().seq;
                        (0..seq as i64)
                            .filter_map(move |v| ia.atom_of(v))
                            .map(|a| vec![a])
                    })
                    .into_iter()
                    .flatten(),
            ),
            Sig(s) => RelVal::from_tuples(1, self.inst().members(*s).into_iter().map(|a| vec![a])),
            Field(f) => RelVal {
                arity: self.model.field(*f).arity,
                tuples: self.inst().fields[f.index()].clone(),
            },
            Var(v) => self.var_rel(*v)?,
            Univ => RelVal::from_tuples(1, self.univs[self.cs()].iter().map(|&a| vec![a])),
            None => RelVal::empty(1),
            Iden => RelVal::from_tuples(2, self.univs[self.cs()].iter().map(|&a| vec![a, a])),
            Union(a, b) => {
                let (x, y) = (self.eval_rel(a)?, self.eval_rel(b)?);
                RelVal {
                    arity: x.arity,
                    tuples: &x.tuples | &y.tuples,
                }
            }
            Inter(a, b) => {
                let (x, y) = (self.eval_rel(a)?, self.eval_rel(b)?);
                RelVal {
                    arity: x.arity,
                    tuples: &x.tuples & &y.tuples,
                }
            }
            Diff(a, b) => {
                let (x, y) = (self.eval_rel(a)?, self.eval_rel(b)?);
                RelVal {
                    arity: x.arity,
                    tuples: &x.tuples - &y.tuples,
                }
            }
            Override(a, b) => {
                let (x, y) = (self.eval_rel(a)?, self.eval_rel(b)?);
                let dom: BTreeSet<usize> = y.tuples.iter().map(|t| t[0]).collect();
                let mut out = y.tuples.clone();
                out.extend(x.tuples.iter().filter(|t| !dom.contains(&t[0])).cloned());
                RelVal {
                    arity: x.arity,
                    tuples: out,
                }
            }
            Join(a, b) => {
                let x = self.eval_rel(a)?;
                // 右がフィールドそのものなら、複製せずに引く
                if let Field(f) = &b.kind {
                    let ft = &self.inst().fields[f.index()];
                    join_rows(&x, self.model.field(*f).arity, ft)?
                } else {
                    let y = self.eval_rel(b)?;
                    join(&x, &y)?
                }
            }
            FieldRef {
                base,
                field,
                primed,
            } => {
                let ft = if *primed {
                    self.succ(self.cur)
                } else {
                    self.cur
                };
                let x = self.eval_rel(base)?;
                // フィールドの組の集合は複製せず、行ごとに先頭の原子で引く（Round 58。U2）
                join_rows(
                    &x,
                    self.model.field(*field).arity,
                    &self.states[self.sidx(ft)].fields[field.index()],
                )?
            }
            Product { lhs, rhs, .. } => {
                let (x, y) = (self.eval_rel(lhs)?, self.eval_rel(rhs)?);
                let mut out = BTreeSet::new();
                for s in &x.tuples {
                    for t in &y.tuples {
                        out.insert([s.as_slice(), t.as_slice()].concat());
                    }
                }
                RelVal {
                    arity: x.arity + y.arity,
                    tuples: out,
                }
            }
            DomRestr(s, r) => {
                let (x, y) = (self.eval_rel(s)?, self.eval_rel(r)?);
                let set: BTreeSet<usize> = x.tuples.iter().map(|t| t[0]).collect();
                RelVal {
                    arity: y.arity,
                    tuples: y
                        .tuples
                        .into_iter()
                        .filter(|t| set.contains(&t[0]))
                        .collect(),
                }
            }
            RanRestr(r, s) => {
                let (x, y) = (self.eval_rel(r)?, self.eval_rel(s)?);
                let set: BTreeSet<usize> = y.tuples.iter().map(|t| t[0]).collect();
                RelVal {
                    arity: x.arity,
                    tuples: x
                        .tuples
                        .into_iter()
                        .filter(|t| set.contains(&t[t.len() - 1]))
                        .collect(),
                }
            }
            Transpose(a) => {
                let x = self.eval_rel(a)?;
                RelVal::from_tuples(2, x.tuples.iter().map(|t| vec![t[1], t[0]]))
            }
            Closure(a) => {
                let x = self.eval_rel(a)?;
                closure(&x)
            }
            ReflClosure(a) => {
                let x = self.eval_rel(a)?;
                let mut c = closure(&x);
                c.tuples
                    .extend(self.univs[self.cs()].iter().map(|&a| vec![a, a]));
                c
            }
            IfElse { cond, then, else_ } => {
                if self.eval_bool(cond)? {
                    self.eval_rel(then)?
                } else {
                    self.eval_rel(else_)?
                }
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.eval_rel(body)?
            }
            CallFun { fun, args } => {
                let f = self.model.fun(*fun);
                let vals = self.eval_args(args)?;
                self.bind_vals(&f.params, vals);
                self.eval_rel(&f.body)?
            }
            Comprehension { decls, body } => {
                let arity: usize = decls.iter().map(|d| d.vars.len()).sum();
                let mut out = BTreeSet::new();
                self.enumerate(decls, 0, 0, &mut Vec::new(), &mut |s, t| {
                    if s.eval_bool(body)? {
                        out.insert(t.to_vec());
                    }
                    Ok(false)
                })?;
                RelVal { arity, tuples: out }
            }
            Atom(name) => match self.atoms.get(name) {
                Some(&a) => RelVal::from_tuples(1, [vec![a]]),
                Option::None => return unsupported("atom リテラル（example の外では使えません）"),
            },
            Str(text) => RelVal::from_tuples(1, self.inst().strs.atom_of(text).map(|a| vec![a])),
            StringSet => {
                let st = &self.inst().strs;
                RelVal::from_tuples(1, (st.start..st.start + st.count()).map(|a| vec![a]))
            }
            Prime(a) => {
                let s = self.succ(self.cur);
                self.at(s, |ev| ev.eval_rel(a))?
            }
            _ => return internal("関係でない式を関係として評価した"),
        })
    }

    /// 引数の値。整数は整数のまま（未定義かどうかを保つ）渡す。
    fn eval_args(&mut self, args: &[TExpr]) -> R<Vec<Value>> {
        args.iter()
            .map(|a| {
                if a.sort == Sort::Int {
                    Ok(Value::Int(self.eval_int(a)?))
                } else {
                    Ok(Value::Rel(self.eval_rel(a)?))
                }
            })
            .collect()
    }

    fn bind_vals(&mut self, params: &[VarId], vals: Vec<Value>) {
        self.memo_gen += 1;
        for (p, v) in params.iter().zip(vals) {
            self.env[p.index()] = Some(v);
        }
    }

    fn val_rel(&self, v: &Value) -> RelVal {
        match v {
            Value::Rel(r) => r.clone(),
            Value::Int(iv) => self.cast_int(*iv),
            Value::Bool(..) => RelVal::empty(1),
        }
    }

    /// 操作の発生 `a[args]`（grammar 21 章）: いまの位置からの遷移が、操作 `a` を `args`（呼んだ位置の値）で実行したものとして
    /// 成り立つか（引数が範囲・宣言の多重度・`disj` を満たし、本体とフレームが成り立つ）。翻訳器の `occurs_gate` とは別に素直に書いた。
    fn eval_occurs(&mut self, action: ActionId, args: &[TExpr]) -> R<bool> {
        let model = self.model;
        let a = &model.actions[action.index()];
        let vals = self.eval_args(args)?;
        let rels: Vec<RelVal> = vals.iter().map(|v| self.val_rel(v)).collect();
        if !disj_ok(&a.disj_groups, &a.params, &rels) {
            return Ok(false);
        }
        self.bind_vals(&a.params, rels.iter().cloned().map(Value::Rel).collect());
        for (q, r) in a.params.iter().zip(&rels) {
            let lv = model.var(*q);
            let Some(dom) = lv.domain.as_deref() else {
                return internal("引数の定義域がない");
            };
            let d = self.eval_rel(dom)?;
            let k = r.tuples.len();
            let mult_ok = match lv.decl_mult {
                DeclMult::One => k == 1,
                DeclMult::Lone => k <= 1,
                DeclMult::Some => k >= 1,
                DeclMult::Set => true,
            };
            if !mult_ok || !r.tuples.is_subset(&d.tuples) {
                return Ok(false);
            }
        }
        if !self.eval_bool(&a.body)? {
            return Ok(false);
        }
        self.frame_holds(a, self.cur)
    }

    fn bind_lets(&mut self, bindings: &[(VarId, TExpr)]) -> R<()> {
        for (v, e) in bindings {
            let val = match e.sort {
                Sort::Bool => {
                    let (p, n) = self.eval_pn(e)?;
                    Value::Bool(p, n)
                }
                Sort::Int => Value::Int(self.eval_int(e)?),
                _ => Value::Rel(self.eval_rel(e)?),
            };
            self.memo_gen += 1;
            self.env[v.index()] = Some(val);
        }
        Ok(())
    }

    // ---- 論理式 ----

    /// 論理式（`P`: 定義されていて真）。
    pub fn eval_bool(&mut self, e: &TExpr) -> R<bool> {
        if self.poison(e) {
            Ok(self.eval_pn(e)?.0)
        } else {
            self.eval_bool_plain(e)
        }
    }

    /// 論理式の否定（`N`: 定義されていて偽）。整数の原子を含まなければ `!P`。
    pub fn eval_neg(&mut self, e: &TExpr) -> R<bool> {
        if self.poison(e) {
            Ok(self.eval_pn(e)?.1)
        } else {
            Ok(!self.eval_bool_plain(e)?)
        }
    }

    fn is_temporal(e: &TExpr) -> bool {
        use TExprKind::*;
        matches!(
            e.kind,
            Always(_)
                | Eventually(_)
                | Until(..)
                | Releases(..)
                | Since(..)
                | Triggered(..)
                | Once(_)
                | Historically(_)
        )
    }

    fn memo_key(&self, e: &TExpr, mode: u8) -> (usize, usize, usize, u8) {
        (
            std::ptr::from_ref(e) as usize,
            self.cur,
            self.vmap.as_ref().map_or(0, Vec::len),
            mode,
        )
    }

    /// 使い回してよい論理式か（量化・比較・呼び出しなど、評価が重いもの）。
    fn closed_bool_kind(e: &TExpr) -> bool {
        matches!(
            e.kind,
            TExprKind::Quant { .. }
                | TExprKind::Compare { .. }
                | TExprKind::CallPred { .. }
                | TExprKind::Mult { .. }
        )
    }

    fn eval_bool_plain(&mut self, e: &TExpr) -> R<bool> {
        if Self::closed_bool_kind(e)
            && let Some(key) = self.closed_key(e, 2)
        {
            if let Some(ClosedVal::Bool(b)) = self.closed_vals.get(&key) {
                return Ok(*b);
            }
            let b = self.eval_bool_plain_memo(e)?;
            self.closed_vals.insert(key, ClosedVal::Bool(b));
            return Ok(b);
        }
        self.eval_bool_plain_memo(e)
    }

    fn eval_bool_plain_memo(&mut self, e: &TExpr) -> R<bool> {
        if !Self::is_temporal(e) {
            return self.eval_bool_plain_raw(e);
        }
        let key = self.memo_key(e, 0);
        if let Some(&(g, v)) = self.memo.get(&key)
            && g == self.memo_gen
        {
            return Ok(v != 0);
        }
        // 評価の途中で変数が束縛し直されたら、結果は使い回さない（開始時の世代で入れる）
        let g0 = self.memo_gen;
        let r = self.eval_bool_plain_raw(e)?;
        self.memo.insert(key, (g0, u8::from(r)));
        Ok(r)
    }

    fn eval_bool_plain_raw(&mut self, e: &TExpr) -> R<bool> {
        use TExprKind::*;
        if let Some(d) = self.needs_unroll(e) {
            return self.in_virtual(d, |ev| ev.eval_bool_plain(e));
        }
        Ok(match &e.kind {
            Var(v) => match &self.env[v.index()] {
                Some(Value::Bool(b, _)) => *b,
                _ => return internal("束縛されていない変数（真偽値）"),
            },
            Mult { mult, e } => {
                let r = self.eval_rel(e)?;
                let k = r.tuples.len();
                match mult {
                    MultKind::No => k == 0,
                    MultKind::Some => k >= 1,
                    MultKind::Lone => k <= 1,
                    MultKind::One => k == 1,
                }
            }
            Compare { op, lhs, rhs } => {
                let (g, ov) = self.eval_cmp(*op, lhs, rhs)?;
                g && !ov
            }
            Not(a) => self.eval_neg(a)?,
            And(xs) => {
                for x in xs {
                    if !self.eval_bool(x)? {
                        return Ok(false);
                    }
                }
                true
            }
            Or(xs) => {
                for x in xs {
                    if self.eval_bool(x)? {
                        return Ok(true);
                    }
                }
                false
            }
            Implies(a, b) => self.eval_neg(a)? || self.eval_bool(b)?,
            Iff(a, b) => {
                let (ap, an) = self.eval_pn(a)?;
                let (bp, bn) = self.eval_pn(b)?;
                (ap && bp) || (an && bn)
            }
            IfElse { cond, then, else_ } => {
                let (cp, cn) = self.eval_pn(cond)?;
                if cp {
                    self.eval_bool(then)?
                } else if cn {
                    self.eval_bool(else_)?
                } else {
                    false
                }
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.eval_bool(body)?
            }
            CallPred { pred, args } => {
                let p = self.model.pred(*pred);
                let vals = self.eval_args(args)?;
                let rels: Vec<RelVal> = vals.iter().map(|v| self.val_rel(v)).collect();
                let disjoint = disj_ok(&p.disj_groups, &p.params, &rels);
                self.bind_vals(&p.params, vals);
                disjoint && self.eval_bool(&p.body)?
            }
            Occurs { action, args } => self.eval_occurs(*action, args)?,
            Quant { quant, decls, body } => self.eval_quant(*quant, decls, body)?,
            Prime(a) => {
                let s = self.succ(self.cur);
                self.at(s, |ev| ev.eval_bool(a))?
            }
            After(a) => {
                let s = self.succ(self.cur);
                self.at(s, |ev| ev.eval_bool(a))?
            }
            Always(a) => {
                for j in self.reachable(self.cur) {
                    if !self.at(j, |ev| ev.eval_bool(a))? {
                        return Ok(false);
                    }
                }
                true
            }
            Eventually(a) => {
                for j in self.reachable(self.cur) {
                    if self.at(j, |ev| ev.eval_bool(a))? {
                        return Ok(true);
                    }
                }
                false
            }
            Until(a, b) => {
                for j in self.reachable(self.cur) {
                    if self.at(j, |ev| ev.eval_bool(b))? {
                        return Ok(true);
                    }
                    if !self.at(j, |ev| ev.eval_bool(a))? {
                        return Ok(false);
                    }
                }
                false
            }
            Releases(a, b) => {
                // a releases b = not (not a until not b)
                for j in self.reachable(self.cur) {
                    if !self.at(j, |ev| ev.eval_bool(b))? {
                        return Ok(false);
                    }
                    if self.at(j, |ev| ev.eval_bool(a))? {
                        return Ok(true);
                    }
                }
                true
            }
            Before(a) => {
                if self.cur == 0 {
                    false
                } else {
                    let t = self.cur - 1;
                    self.at(t, |ev| ev.eval_bool(a))?
                }
            }
            Once(a) => {
                for j in 0..=self.cur {
                    if self.at(j, |ev| ev.eval_bool(a))? {
                        return Ok(true);
                    }
                }
                false
            }
            Historically(a) => {
                for j in 0..=self.cur {
                    if !self.at(j, |ev| ev.eval_bool(a))? {
                        return Ok(false);
                    }
                }
                true
            }
            Since(a, b) => {
                // 最後の位置から戻り、b が成り立つ位置に着く前に a が切れたら偽
                for j in (0..=self.cur).rev() {
                    if self.at(j, |ev| ev.eval_bool(b))? {
                        return Ok(true);
                    }
                    if !self.at(j, |ev| ev.eval_bool(a))? {
                        return Ok(false);
                    }
                }
                false
            }
            Triggered(a, b) => {
                // not ((not a) since (not b))
                for j in (0..=self.cur).rev() {
                    if !self.at(j, |ev| ev.eval_bool(b))? {
                        return Ok(false);
                    }
                    if self.at(j, |ev| ev.eval_bool(a))? {
                        return Ok(true);
                    }
                }
                true
            }
            _ => return internal("論理式でない式を論理式として評価した"),
        })
    }

    // ---- 整数 ----

    /// オーバーフローを数えるときだけ `b`、数えない（wrap）ときは偽。
    fn ovg(&self, b: bool) -> bool {
        self.reject && b
    }

    fn in_range(&self, x: i128) -> bool {
        let half = 1i128 << (self.bits - 1);
        (-half..half).contains(&x)
    }

    fn mk_int(&self, exact: i128, ov: bool) -> IntVal {
        IntVal {
            v: wrap_value(exact, self.bits),
            ov: ov || self.ovg(!self.in_range(exact)),
        }
    }

    /// 整数を集合にする（その値の原子 1 つ。未定義・整数の原子がなければ空）。
    fn cast_int(&self, iv: IntVal) -> RelVal {
        let atom = if iv.ov {
            None
        } else {
            self.ints().and_then(|ia| ia.atom_of(iv.v))
        };
        RelVal::from_tuples(1, atom.map(|a| vec![a]))
    }

    /// 整数の原子の集合を整数にする（要素の値の和）。
    fn int_of_rel(&self, r: &RelVal) -> IntVal {
        let sum: i128 = r
            .tuples
            .iter()
            .filter_map(|t| self.ints().and_then(|ia| ia.value_of(t[0])))
            .map(i128::from)
            .sum();
        self.mk_int(sum, false)
    }

    pub fn eval_int(&mut self, e: &TExpr) -> R<IntVal> {
        let Some(key) = self.closed_key(e, 1) else {
            return self.eval_int_raw(e);
        };
        if let Some(ClosedVal::Int(v)) = self.closed_vals.get(&key) {
            return Ok(*v);
        }
        let v = self.eval_int_raw(e)?;
        self.closed_vals.insert(key, ClosedVal::Int(v));
        Ok(v)
    }

    fn eval_int_raw(&mut self, e: &TExpr) -> R<IntVal> {
        use TExprKind::*;
        if e.sort != Sort::Int {
            match &e.kind {
                Var(v) => {
                    if let Some(Value::Int(iv)) = &self.env[v.index()] {
                        return Ok(*iv);
                    }
                }
                CallFun { fun, args } if self.model.fun(*fun).body.sort == Sort::Int => {
                    let f = self.model.fun(*fun);
                    let vals = self.eval_args(args)?;
                    self.bind_vals(&f.params, vals);
                    return self.eval_int(&f.body);
                }
                _ => {}
            }
            let r = self.eval_rel(e)?;
            return Ok(self.int_of_rel(&r));
        }
        Ok(match &e.kind {
            Int(c) => self.mk_int(i128::from(*c), false),
            Card(a) => {
                let r = self.eval_rel(a)?;
                self.mk_int(r.tuples.len() as i128, false)
            }
            IntOp { op, args } => {
                let a = self.eval_int(&args[0])?;
                let b = self.eval_int(&args[1])?;
                let (x, y) = (i128::from(a.v), i128::from(b.v));
                let child = a.ov || b.ov;
                match op {
                    IntOpKind::Plus => self.mk_int(x + y, child),
                    IntOpKind::Minus => self.mk_int(x - y, child),
                    IntOpKind::Mul => self.mk_int(x * y, child),
                    IntOpKind::Div => {
                        if y == 0 {
                            IntVal { v: 0, ov: true }
                        } else {
                            self.mk_int(x / y, child)
                        }
                    }
                    IntOpKind::Rem => {
                        if y == 0 {
                            IntVal { v: 0, ov: true }
                        } else {
                            IntVal {
                                v: (x % y) as i64,
                                ov: child,
                            }
                        }
                    }
                }
            }
            Quant { quant, decls, body } if *quant == crate::model::Quant::Sum => {
                let mut sum: i128 = 0;
                let mut child = false;
                self.enumerate(decls, 0, 0, &mut Vec::new(), &mut |s, _| {
                    let iv = s.eval_int(body)?;
                    sum += i128::from(iv.v);
                    child |= iv.ov;
                    Ok(false)
                })?;
                self.mk_int(sum, child)
            }
            IfElse { cond, then, else_ } => {
                let (cp, cn) = self.eval_pn(cond)?;
                if cp {
                    self.eval_int(then)?
                } else {
                    let mut iv = self.eval_int(else_)?;
                    iv.ov |= !cn;
                    iv
                }
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.eval_int(body)?
            }
            Var(v) => match &self.env[v.index()] {
                Some(Value::Int(iv)) => *iv,
                _ => return internal("束縛されていない変数（整数）"),
            },
            CallFun { fun, args } => {
                let f = self.model.fun(*fun);
                let vals = self.eval_args(args)?;
                self.bind_vals(&f.params, vals);
                self.eval_int(&f.body)?
            }
            _ => return internal("整数でない式を整数として評価した"),
        })
    }

    /// 比較。（比較の結果, 未定義か）。
    fn eval_cmp(&mut self, op: CmpOp, lhs: &TExpr, rhs: &TExpr) -> R<(bool, bool)> {
        if matches!(op, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge) {
            let a = self.eval_int(lhs)?;
            let b = self.eval_int(rhs)?;
            let g = match op {
                CmpOp::Lt => a.v < b.v,
                CmpOp::Gt => a.v > b.v,
                CmpOp::Le => a.v <= b.v,
                _ => a.v >= b.v,
            };
            return Ok((g, a.ov || b.ov));
        }
        if lhs.sort == Sort::Int && rhs.sort == Sort::Int {
            let a = self.eval_int(lhs)?;
            let b = self.eval_int(rhs)?;
            let eq = a.v == b.v;
            return Ok((if op == CmpOp::Neq { !eq } else { eq }, a.ov || b.ov));
        }
        let mut ov = false;
        let mut sets = Vec::with_capacity(2);
        for side in [lhs, rhs] {
            if side.sort == Sort::Int {
                let iv = self.eval_int(side)?;
                ov |= iv.ov;
                sets.push(self.cast_int(iv));
            } else {
                sets.push(self.eval_rel(side)?);
            }
        }
        let (x, y) = (&sets[0], &sets[1]);
        let g = match op {
            CmpOp::In => x.tuples.is_subset(&y.tuples),
            CmpOp::Eq => x.tuples == y.tuples,
            _ => x.tuples != y.tuples,
        };
        Ok((g, ov))
    }

    /// 式が「未定義になりうる原子」を含むか（翻訳器の `poison` と同じ規則）。
    fn poison(&mut self, e: &TExpr) -> bool {
        let key = e as *const TExpr as usize;
        if let Some(&b) = self.poison_memo.get(&key) {
            return b;
        }
        // 操作の発生は 2 値（引数が未定義なら偽。grammar 21 章。翻訳器の `poison` と同じ）
        if matches!(e.kind, TExprKind::Occurs { .. }) {
            self.poison_memo.insert(key, false);
            return false;
        }
        let mut r = match &e.kind {
            TExprKind::Compare { op, lhs, rhs } => {
                self.reject
                    && (matches!(op, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge)
                        || lhs.sort == Sort::Int
                        || rhs.sort == Sort::Int)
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

    /// 論理式の（肯定 `P`, 否定 `N`）。
    pub fn eval_pn(&mut self, e: &TExpr) -> R<(bool, bool)> {
        if Self::closed_bool_kind(e)
            && let Some(key) = self.closed_key(e, 3)
        {
            if let Some(ClosedVal::Pn(p, n)) = self.closed_vals.get(&key) {
                return Ok((*p, *n));
            }
            let r = self.eval_pn_memo(e)?;
            self.closed_vals.insert(key, ClosedVal::Pn(r.0, r.1));
            return Ok(r);
        }
        self.eval_pn_memo(e)
    }

    fn eval_pn_memo(&mut self, e: &TExpr) -> R<(bool, bool)> {
        if !Self::is_temporal(e) {
            return self.eval_pn_raw(e);
        }
        let key = self.memo_key(e, 2);
        if let Some(&(g, v)) = self.memo.get(&key)
            && g == self.memo_gen
        {
            return Ok((v & 1 != 0, v & 2 != 0));
        }
        let g0 = self.memo_gen;
        let r = self.eval_pn_raw(e)?;
        self.memo
            .insert(key, (g0, u8::from(r.0) | (u8::from(r.1) << 1)));
        Ok(r)
    }

    fn eval_pn_raw(&mut self, e: &TExpr) -> R<(bool, bool)> {
        use TExprKind::*;
        if let Some(d) = self.needs_unroll(e) {
            return self.in_virtual(d, |ev| ev.eval_pn(e));
        }
        if let Var(v) = &e.kind {
            return match &self.env[v.index()] {
                Some(Value::Bool(p, n)) => Ok((*p, *n)),
                _ => internal("束縛されていない変数（真偽値）"),
            };
        }
        if !self.poison(e) {
            let b = self.eval_bool_plain(e)?;
            return Ok((b, !b));
        }
        Ok(match &e.kind {
            Compare { op, lhs, rhs } => {
                let (g, ov) = self.eval_cmp(*op, lhs, rhs)?;
                (g && !ov, !g && !ov)
            }
            Not(a) => {
                let (p, n) = self.eval_pn(a)?;
                (n, p)
            }
            And(xs) => {
                let (mut p, mut n) = (true, false);
                for x in xs {
                    let (xp, xn) = self.eval_pn(x)?;
                    p &= xp;
                    n |= xn;
                }
                (p, n)
            }
            Or(xs) => {
                let (mut p, mut n) = (false, true);
                for x in xs {
                    let (xp, xn) = self.eval_pn(x)?;
                    p |= xp;
                    n &= xn;
                }
                (p, n)
            }
            Implies(a, b) => {
                let (ap, an) = self.eval_pn(a)?;
                let (bp, bn) = self.eval_pn(b)?;
                (an || bp, ap && bn)
            }
            Iff(a, b) => {
                let (ap, an) = self.eval_pn(a)?;
                let (bp, bn) = self.eval_pn(b)?;
                ((ap && bp) || (an && bn), (ap && bn) || (an && bp))
            }
            IfElse { cond, then, else_ } => {
                let (cp, cn) = self.eval_pn(cond)?;
                let (tp, tn) = self.eval_pn(then)?;
                let (ep, en) = self.eval_pn(else_)?;
                ((cp && tp) || (cn && ep), (cp && tn) || (cn && en))
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.eval_pn(body)?
            }
            CallPred { pred, args } => {
                let p = self.model.pred(*pred);
                let vals = self.eval_args(args)?;
                let rels: Vec<RelVal> = vals.iter().map(|v| self.val_rel(v)).collect();
                let disjoint = disj_ok(&p.disj_groups, &p.params, &rels);
                self.bind_vals(&p.params, vals);
                let (bp, bn) = self.eval_pn(&p.body)?;
                (disjoint && bp, !disjoint || bn)
            }
            Quant { quant, decls, body } => self.eval_quant_pn(*quant, decls, body)?,
            Prime(a) | After(a) => {
                let s = self.succ(self.cur);
                self.at(s, |ev| ev.eval_pn(a))?
            }
            Always(a) => {
                let (mut p, mut n) = (true, false);
                for j in self.reachable(self.cur) {
                    let (xp, xn) = self.at(j, |ev| ev.eval_pn(a))?;
                    p &= xp;
                    n |= xn;
                }
                (p, n)
            }
            Eventually(a) => {
                let (mut p, mut n) = (false, true);
                for j in self.reachable(self.cur) {
                    let (xp, xn) = self.at(j, |ev| ev.eval_pn(a))?;
                    p |= xp;
                    n &= xn;
                }
                (p, n)
            }
            Until(a, b) => {
                let reach = self.reachable(self.cur);
                let mut p = false;
                for &j in &reach {
                    if self.at(j, |ev| ev.eval_bool(b))? {
                        p = true;
                        break;
                    }
                    if !self.at(j, |ev| ev.eval_bool(a))? {
                        break;
                    }
                }
                // ¬(a U b) = (¬b) W (¬a ∧ ¬b)
                let mut n = true;
                for &j in &reach {
                    let nb = self.at(j, |ev| ev.eval_neg(b))?;
                    if !nb {
                        n = false;
                        break;
                    }
                    if self.at(j, |ev| ev.eval_neg(a))? {
                        break;
                    }
                }
                (p, n)
            }
            Releases(a, b) => {
                // a releases b = not (not a until not b)。`not` は（肯定, 否定）を入れ替える
                let reach = self.reachable(self.cur);
                let (mut ap, mut an, mut bp, mut bn) = (vec![], vec![], vec![], vec![]);
                for &j in &reach {
                    let (x, y) = self.at(j, |ev| ev.eval_pn(a))?;
                    ap.push(x);
                    an.push(y);
                    let (x, y) = self.at(j, |ev| ev.eval_pn(b))?;
                    bp.push(x);
                    bn.push(y);
                }
                let (up, un) = until_pn_lists(&an, &ap, &bn, &bp);
                (un, up)
            }
            Before(a) => {
                if self.cur == 0 {
                    (false, true)
                } else {
                    let t = self.cur - 1;
                    self.at(t, |ev| ev.eval_pn(a))?
                }
            }
            Once(a) | Historically(a) => {
                let (mut some_p, mut all_n) = (false, true);
                let (mut all_p, mut some_n) = (true, false);
                for j in 0..=self.cur {
                    let (x, y) = self.at(j, |ev| ev.eval_pn(a))?;
                    some_p |= x;
                    all_n &= y;
                    all_p &= x;
                    some_n |= y;
                }
                if matches!(e.kind, Once(_)) {
                    (some_p, all_n)
                } else {
                    (all_p, some_n)
                }
            }
            Since(a, b) | Triggered(a, b) => {
                let k = self.cur;
                let (mut ap, mut an, mut bp, mut bn) = (vec![], vec![], vec![], vec![]);
                for j in 0..=k {
                    let (x, y) = self.at(j, |ev| ev.eval_pn(a))?;
                    ap.push(x);
                    an.push(y);
                    let (x, y) = self.at(j, |ev| ev.eval_pn(b))?;
                    bp.push(x);
                    bn.push(y);
                }
                // S(k) = b or (a and S(k-1))、T(k) = b and (a or T(k-1))。偽は双対
                let since = |ap: &[bool], bp: &[bool]| {
                    let mut s = bp[0];
                    for k in 1..bp.len() {
                        s = bp[k] || (ap[k] && s);
                    }
                    s
                };
                let trig = |ap: &[bool], bp: &[bool]| {
                    let mut t = bp[0];
                    for k in 1..bp.len() {
                        t = bp[k] && (ap[k] || t);
                    }
                    t
                };
                if matches!(e.kind, Since(..)) {
                    (since(&ap, &bp), trig(&an, &bn))
                } else {
                    (trig(&ap, &bp), since(&an, &bn))
                }
            }
            _ => {
                let b = self.eval_bool_plain(e)?;
                (b, !b)
            }
        })
    }

    fn eval_quant_pn(&mut self, q: Quant, decls: &[QuantDecl], body: &TExpr) -> R<(bool, bool)> {
        // 各インスタンスの（肯定, 否定）
        let mut inst: Vec<(bool, bool)> = Vec::new();
        self.enumerate(decls, 0, 0, &mut Vec::new(), &mut |s, _| {
            inst.push(s.eval_pn(body)?);
            Ok(false)
        })?;
        let all_p = inst.iter().all(|x| x.0);
        let all_n = inst.iter().all(|x| x.1);
        let some_p = inst.iter().any(|x| x.0);
        let some_n = inst.iter().any(|x| x.1);
        let defined = inst.iter().all(|x| x.0 || x.1);
        let count = inst.iter().filter(|x| x.0).count();
        Ok(match q {
            Quant::All => (all_p, some_n),
            Quant::Some => (some_p, all_n),
            Quant::No => (all_n, some_p),
            Quant::Lone => (defined && count <= 1, defined && count > 1),
            Quant::One => (defined && count == 1, defined && count != 1),
            Quant::Sum => return internal("sum を論理式として評価した"),
        })
    }

    fn eval_quant(&mut self, q: Quant, decls: &[QuantDecl], body: &TExpr) -> R<bool> {
        let mut count = 0usize;
        let mut falsified = false;
        let all = q == Quant::All;
        self.enumerate(decls, 0, 0, &mut Vec::new(), &mut |s, _| {
            let b = s.eval_bool(body)?;
            if all {
                if !b {
                    falsified = true;
                    return Ok(true);
                }
            } else if b {
                count += 1;
                if count >= 2 {
                    return Ok(true);
                }
            }
            Ok(false)
        })?;
        Ok(match q {
            Quant::All => !falsified,
            Quant::Some => count >= 1,
            Quant::No => count == 0,
            Quant::Lone => count <= 1,
            Quant::One => count == 1,
            Quant::Sum => false,
        })
    }

    /// 量化子の変数の割り当てをすべて数え上げる。`f` が `true` を返したら打ち切って `true` を返す。
    fn enumerate(
        &mut self,
        decls: &[QuantDecl],
        di: usize,
        vi: usize,
        tuple: &mut Vec<usize>,
        f: &mut dyn FnMut(&mut Self, &[usize]) -> R<bool>,
    ) -> R<bool> {
        if di == decls.len() {
            return f(self, tuple);
        }
        let d = &decls[di];
        if vi == d.vars.len() {
            return self.enumerate(decls, di + 1, 0, tuple, f);
        }
        let dom = self.eval_rel(&d.domain)?;
        for t in dom.tuples {
            self.check_deadline()?;
            let a = t[0];
            if d.disj && tuple[tuple.len() - vi..].contains(&a) {
                continue;
            }
            self.memo_gen += 1;
            self.env[d.vars[vi].index()] = Some(Value::Rel(RelVal::atom(a)));
            tuple.push(a);
            let stop = self.enumerate(decls, di, vi + 1, tuple, f)?;
            tuple.pop();
            if stop {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // ---- 証拠（witness）と skolem ----

    /// 式を偽（または真）にする、いちばん外側の量化子の変数の値を探す。
    /// `Falsify` は `all`、`Satisfy` は `some` を見る。`and` の中も順に見る。見つからなければ空。
    pub fn find_binding(&mut self, e: &TExpr, want: Want) -> R<Binding> {
        let mut out = Vec::new();
        // 途中で評価に失敗しても、そこまでに見つけた束縛は返す（証拠は説明のためのもの。Round 31）
        if let Err(err) = self.find_binding_into(e, want, &mut out) {
            if err.is_timeout() {
                uso800_sat::note_post_timeout();
            }
            if out.is_empty() {
                return Err(err);
            }
        }
        Ok(out)
    }

    fn find_binding_into(&mut self, e: &TExpr, want: Want, out: &mut Binding) -> R<()> {
        match &e.kind {
            TExprKind::Quant { quant, decls, body }
                if (want == Want::Falsify && *quant == Quant::All)
                    || (want == Want::Satisfy && *quant == Quant::Some) =>
            {
                let target = want == Want::Satisfy;
                let mut found: Option<Vec<usize>> = None;
                self.enumerate(decls, 0, 0, &mut Vec::new(), &mut |s, t| {
                    let hit = if target {
                        s.eval_bool(body)?
                    } else {
                        s.eval_neg(body)?
                    };
                    if hit {
                        found = Some(t.to_vec());
                        return Ok(true);
                    }
                    Ok(false)
                })?;
                let Some(atoms) = found else { return Ok(()) };
                let mut k = 0;
                for d in decls {
                    for v in &d.vars {
                        let r = RelVal::atom(atoms[k]);
                        k += 1;
                        self.bind(*v, r.clone());
                        out.push((*v, r));
                    }
                }
                self.find_binding_into(body, want, out)?;
            }
            TExprKind::And(xs) => {
                for x in xs {
                    match want {
                        Want::Falsify if self.eval_neg(x)? => {
                            self.find_binding_into(x, want, out)?;
                            break;
                        }
                        Want::Satisfy => self.find_binding_into(x, want, out)?,
                        _ => {}
                    }
                }
            }
            // ここから下は `check` の反例（`Falsify`）だけ。`run` の skolem は外側の `some` のままにする（Round 31）。
            // `no x | P` が偽: P を満たす x が反証になる
            TExprKind::Quant {
                quant: Quant::No,
                decls,
                body,
            } if want == Want::Falsify => {
                let mut found: Option<Vec<usize>> = None;
                self.enumerate(decls, 0, 0, &mut Vec::new(), &mut |s, t| {
                    if s.eval_bool(body)? {
                        found = Some(t.to_vec());
                        return Ok(true);
                    }
                    Ok(false)
                })?;
                let Some(atoms) = found else { return Ok(()) };
                let mut k = 0;
                for d in decls {
                    for v in &d.vars {
                        let r = RelVal::atom(atoms[k]);
                        k += 1;
                        self.bind(*v, r.clone());
                        out.push((*v, r));
                    }
                }
            }
            // `not P` が偽: P が真になる束縛
            TExprKind::Not(inner) if want == Want::Falsify => {
                self.find_binding_into(inner, Want::Satisfy, out)?;
            }
            // `P implies Q` が偽: P が真で Q が偽。Q の中の量化子を見る
            TExprKind::Implies(p, q) if want == Want::Falsify => {
                if self.eval_bool(p)? && self.eval_neg(q)? {
                    self.find_binding_into(q, want, out)?;
                }
            }
            // `or` が偽: どの項も偽。最初の量化子を持つ項から束縛を取る
            TExprKind::Or(xs) if want == Want::Falsify => {
                for x in xs {
                    let before = out.len();
                    self.find_binding_into(x, want, out)?;
                    if out.len() > before {
                        break;
                    }
                }
            }
            TExprKind::Let { bindings, body } if want == Want::Falsify => {
                self.bind_lets(bindings)?;
                self.find_binding_into(body, want, out)?;
            }
            // 述語の呼び出しが偽: 引数を束縛して、本体の中の量化子を見る（入れ子の呼び出しも）
            TExprKind::CallPred { pred, args } if want == Want::Falsify => {
                let p = self.model.pred(*pred);
                let vals = self.eval_args(args)?;
                self.bind_vals(&p.params, vals);
                if self.eval_neg(&p.body)? {
                    self.find_binding_into(&p.body, want, out)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    // ---- 構造（sig・フィールドの制約） ----

    /// sig の数・継承・フィールドの型と多重度が、境界の宣言どおりか。破れていれば理由を返す。
    pub fn check_structure(&mut self, bounds: &Bounds) -> R<Option<String>> {
        let m = self.model;
        for (i, s) in m.sigs.iter().enumerate() {
            let id = SigId(i as u32);
            let members: BTreeSet<usize> = self.inst().members(id).into_iter().collect();
            let b = &bounds.sigs[i];
            if members.len() < b.min || b.max.is_some_and(|mx| members.len() > mx) {
                return Ok(Some(format!(
                    "sig {} の原子の数 {} がスコープ（{}〜{}）の外です",
                    s.name,
                    members.len(),
                    b.min,
                    b.max.map_or("∞".to_string(), |x| x.to_string())
                )));
            }
            if let Some(p) = s.parent {
                let pm: BTreeSet<usize> = self.inst().members(p).into_iter().collect();
                if !members.is_subset(&pm) {
                    return Ok(Some(format!(
                        "sig {} が親 {} の部分集合になっていません",
                        s.name,
                        m.sig(p).name
                    )));
                }
            }
            if s.is_subset() {
                let mut pm: BTreeSet<usize> = BTreeSet::new();
                for &p in &s.subset_of {
                    pm.extend(self.inst().members(p));
                }
                if !members.is_subset(&pm) {
                    return Ok(Some(format!(
                        "sig {} が親（{}）の和の部分集合になっていません",
                        s.name,
                        s.subset_of
                            .iter()
                            .map(|&p| m.sig(p).name.as_str())
                            .collect::<Vec<_>>()
                            .join(" + ")
                    )));
                }
            }
            let mut union: BTreeSet<usize> = BTreeSet::new();
            for (ci, &c) in s.children.iter().enumerate() {
                let cm: BTreeSet<usize> = self.inst().members(c).into_iter().collect();
                if union.intersection(&cm).next().is_some() {
                    return Ok(Some(format!(
                        "sig {} の子（{} など）が重なっています",
                        s.name,
                        m.sig(s.children[ci]).name
                    )));
                }
                union.extend(cm);
            }
            if s.is_abstract && !s.children.is_empty() && union != members {
                return Ok(Some(format!(
                    "abstract な sig {} が子の和と一致しません",
                    s.name
                )));
            }
        }
        for (i, fd) in m.fields.iter().enumerate() {
            let fid = FieldId(i as u32);
            if let Some(why) = self.check_field(fid, fd)? {
                return Ok(Some(why));
            }
        }
        Ok(self.check_disj())
    }

    /// `disj` のフィールド（`disj f, g: T` は同じ持ち主の中で、`f: disj T` は持ち主が違えば、値が互いに素）。
    fn check_disj(&self) -> Option<String> {
        let m = self.model;
        let row = |f: FieldId, a: usize| -> BTreeSet<Tuple> {
            self.inst().fields[f.index()]
                .iter()
                .filter(|t| t[0] == a)
                .map(|t| t[1..].to_vec())
                .collect()
        };
        for group in &m.field_disj {
            let owner = self.inst().members(m.field(group[0]).owner);
            for &a in &owner {
                for (i, &f) in group.iter().enumerate() {
                    for &g in &group[i + 1..] {
                        let (rf, rg) = (row(f, a), row(g, a));
                        if rf.intersection(&rg).next().is_some() {
                            return Some(format!(
                                "disj フィールド {} と {} の値が原子 #{a} で重なっています",
                                m.field(f).name,
                                m.field(g).name
                            ));
                        }
                    }
                }
            }
        }
        for (i, fd) in m.fields.iter().enumerate().filter(|(_, fd)| fd.disj_across) {
            let f = FieldId(i as u32);
            let owner = self.inst().members(fd.owner);
            for (k, &a) in owner.iter().enumerate() {
                let ra = row(f, a);
                for &b in &owner[k + 1..] {
                    if ra.intersection(&row(f, b)).next().is_some() {
                        return Some(format!(
                            "disj フィールド {} の値が持ち主 #{a} と #{b} で重なっています",
                            fd.name
                        ));
                    }
                }
            }
        }
        None
    }

    /// 矢印の多重度（入れ子も）が `row`（型 `ty` の矢印の上にある組の集合）で成り立つか。
    /// 左の各要素 `l` について `l.row` の数を `n` で、右の各要素 `r` について `row.r` の数を `m` で調べ、
    /// 左右が矢印なら、その像・原像について同じことを再帰的に調べる。
    fn arrow_holds(&mut self, ty: &TExpr, row: &[Tuple]) -> R<bool> {
        // `A one -> B + C -> lone D`: 和の各項の多重度は、その項の形の中にある組にだけ課す
        if let TExprKind::Union(a, b) = &ty.kind {
            for part in [a, b] {
                if has_arrow_mult(part) {
                    let shape = self.eval_rel(part)?;
                    let sub: Vec<Tuple> = row
                        .iter()
                        .filter(|t| shape.tuples.contains(*t))
                        .cloned()
                        .collect();
                    if !self.arrow_holds(part, &sub)? {
                        return Ok(false);
                    }
                }
            }
            return Ok(true);
        }
        let TExprKind::Product {
            lhs,
            rhs,
            lhs_mult,
            rhs_mult,
        } = &ty.kind
        else {
            return Ok(true);
        };
        let a = self.eval_rel(lhs)?;
        let b = self.eval_rel(rhs)?;
        let width = a.arity + b.arity;
        let row: Vec<&Tuple> = row.iter().filter(|t| t.len() == width).collect();
        if rhs_mult.is_some() || has_arrow_mult(rhs) {
            for x in &a.tuples {
                let img: Vec<Tuple> = row
                    .iter()
                    .filter(|t| t.starts_with(x))
                    .map(|t| t[a.arity..].to_vec())
                    .collect();
                if let Some(mm) = rhs_mult
                    && !arrow_ok(*mm, img.len())
                {
                    return Ok(false);
                }
                if !self.arrow_holds(rhs, &img)? {
                    return Ok(false);
                }
            }
        }
        if lhs_mult.is_some() || has_arrow_mult(lhs) {
            for y in &b.tuples {
                let pre: Vec<Tuple> = row
                    .iter()
                    .filter(|t| t.ends_with(y))
                    .map(|t| t[..a.arity].to_vec())
                    .collect();
                if let Some(mm) = lhs_mult
                    && !arrow_ok(*mm, pre.len())
                {
                    return Ok(false);
                }
                if !self.arrow_holds(lhs, &pre)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn check_field(&mut self, fid: FieldId, fd: &FieldDef) -> R<Option<String>> {
        let owner: BTreeSet<usize> = self.inst().members(fd.owner).into_iter().collect();
        let ty = self.eval_rel(&fd.ty)?;
        let rel = &self.inst().fields[fid.index()];
        let sname = &self.model.sig(fd.owner).name;
        for t in rel {
            if !owner.contains(&t[0]) || !ty.tuples.contains(&t[1..]) {
                return Ok(Some(format!(
                    "フィールド {sname}.{} の組が宣言の型の外です",
                    fd.name
                )));
            }
        }
        // 行（持ち主ごとの像）
        let mut rows: BTreeMap<usize, BTreeSet<Tuple>> =
            owner.iter().map(|&a| (a, BTreeSet::new())).collect();
        for t in rel {
            if let Some(r) = rows.get_mut(&t[0]) {
                r.insert(t[1..].to_vec());
            }
        }
        let m = effective_field_mult(fd);
        for (s, row) in &rows {
            let ok = match m {
                DeclMult::One => row.len() == 1,
                DeclMult::Lone => row.len() <= 1,
                DeclMult::Some => !row.is_empty(),
                DeclMult::Set => true,
            };
            if !ok {
                return Ok(Some(format!(
                    "フィールド {sname}.{} の多重度（{}）が原子 #{s} で破れています",
                    fd.name,
                    m.as_str()
                )));
            }
        }
        for (s, row) in &rows {
            let tuples: Vec<Tuple> = row.iter().cloned().collect();
            if !self.arrow_holds(&fd.ty, &tuples)? {
                return Ok(Some(format!(
                    "フィールド {sname}.{} の矢印の多重度が原子 #{s} で破れています",
                    fd.name
                )));
            }
        }
        Ok(None)
    }
}

// ---- 操作（action）・遷移・トレース ----

/// フレームが破れた対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameTarget {
    Field(FieldId),
    Sig(SigId),
}

/// フレームの破れ 1 件（触れないはずの組・原子の、消えたものと増えたもの）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameDiff {
    pub target: FrameTarget,
    pub removed: Vec<Tuple>,
    pub added: Vec<Tuple>,
}

/// ある引数の割り当てで操作が説明できなかった理由。
#[derive(Clone, Debug)]
pub struct ActionFailure<'a> {
    pub args: Vec<(VarId, RelVal)>,
    /// 宣言の範囲の外（または多重度が合わない）の引数。
    pub bad_domain: Vec<VarId>,
    /// 偽になったガード（`'`・時相を含まない本体の連言）。
    pub failed_guards: Vec<&'a TExpr>,
    /// 偽になった更新（`'` を含む本体の連言）。
    pub failed_updates: Vec<&'a TExpr>,
    /// `failed_updates` のうち、整数の演算が幅からあふれて値が決まらなかったもの（Round 77。B60）。
    /// 「偽」ではなく「決まらない」（`eval_pn` が真にも偽にも言い切れない）。説明に桁あふれのことを足すために持つ。
    pub overflowed_updates: Vec<&'a TExpr>,
    pub frame: Vec<FrameDiff>,
}

impl ActionFailure<'_> {
    /// 小さいほど「実行された操作に近い」。（偽の総数, 引数・ガードの偽の数, 更新の偽の数）。
    pub fn score(&self) -> (usize, usize, usize) {
        let guards = self.bad_domain.len() + self.failed_guards.len();
        (
            guards + self.failed_updates.len() + self.frame.len(),
            guards,
            self.failed_updates.len(),
        )
    }
}

/// 偽になった全称の量化（`all x: S | body`）で、`body` が偽になる変数の割り当て（Round 62）。
#[derive(Clone, Debug)]
pub struct ForallWitness {
    /// 量化子の変数（宣言の順）。
    pub vars: Vec<VarId>,
    /// `body` が偽になる原子の割り当て（`vars` と同じ順。多くても `FORALL_WITNESS_MAX` 行）。
    pub rows: Vec<Vec<usize>>,
    /// 上限で打ち切って、まだほかにもあるか。
    pub more: bool,
}

/// [`ForallWitness`] に載せる行の上限。
pub const FORALL_WITNESS_MAX: usize = 5;

/// 操作 1 つを試すときの、引数の割り当ての数（[`Evaluator::count_assignments`]）。
#[derive(Clone, Copy, Debug)]
pub struct AssignCount {
    /// 数。`exact` が偽なら、数えるのを止めた時点の値（上限を超えている）。
    pub n: u128,
    /// 正確な数か。
    pub exact: bool,
}

/// 操作 1 つが、あるステップを説明できるかの分析。
#[derive(Clone, Debug)]
pub struct ActionAnalysis<'a> {
    /// 調べた引数の割り当ての数。
    pub assignments: usize,
    /// 説明できた引数の割り当て。
    pub matched: Option<Vec<(VarId, RelVal)>>,
    /// 説明できなかったときの、もっとも近い割り当て（割り当てが 1 つもなければ `None`）。
    pub best: Option<ActionFailure<'a>>,
}

/// 本体の最上位の連言（入れ子の `And` は平らにする）。
pub fn conjuncts(e: &TExpr) -> Vec<&TExpr> {
    match &e.kind {
        TExprKind::And(xs) => xs.iter().flat_map(conjuncts).collect(),
        _ => vec![e],
    }
}

/// 操作の引数の定義域の評価結果の入れ物（`assign_params_with` 1 回ぶん。Round 117）。
/// 前の引数に依らない定義域だけ、状態 `cur` とともに取っておく。
struct DomainCache {
    /// 引数ごとの「定義域が前の引数に依らないか」（最初に必要になったとき調べる）。
    closed: Vec<Option<bool>>,
    vals: Vec<Option<(usize, std::rc::Rc<RelVal>)>>,
}

impl DomainCache {
    fn new(n: usize) -> DomainCache {
        DomainCache {
            closed: vec![None; n],
            vals: vec![None; n],
        }
    }
}

/// 引数が `set`（多重度 `One` でない）のとき、範囲の部分集合を数え上げる上限（範囲の大きさ）。
const MAX_SET_PARAM_DOMAIN: usize = 16;
/// `seq` の引数の値（列）の数え上げの上限。
const MAX_SEQ_PARAM_VALUES: usize = 20000;

impl<'a> Evaluator<'a> {
    /// 操作の引数のすべての割り当てを数え上げる。`f` が `true` を返したら打ち切って `true` を返す。
    /// 引数の範囲は、前の引数を束縛したあとの「いまの状態」で評価する。
    fn assign_params(
        &mut self,
        params: &'a [VarId],
        idx: usize,
        f: &mut dyn FnMut(&mut Self) -> R<bool>,
    ) -> R<bool> {
        self.assign_params_with(params, idx, &[], f)
    }

    /// `assign_params` と同じ。ただし `fixed` にある引数は、その値に決めて数え上げない
    /// （範囲の中にあるかは調べない。呼び出し側が確かめる）。
    fn assign_params_with(
        &mut self,
        params: &'a [VarId],
        idx: usize,
        fixed: &[(VarId, RelVal)],
        f: &mut dyn FnMut(&mut Self) -> R<bool>,
    ) -> R<bool> {
        let mut cache = DomainCache::new(params.len());
        self.assign_params_rec(params, idx, fixed, &mut cache, f)
    }

    /// 引数 `idx` の定義域の値。前の引数に依らない定義域（自由変数に引数を含まない）は、`cache` に取っておいて
    /// 使い回す（組ごとに評価し直さない。Round 117。値は変わらない）。
    fn param_domain(
        &mut self,
        params: &[VarId],
        idx: usize,
        cache: &mut DomainCache,
    ) -> R<std::rc::Rc<RelVal>> {
        let lv = self.model.var(params[idx]);
        let Some(dom) = lv.domain.as_deref() else {
            return internal("引数の定義域がない");
        };
        let closed = *cache.closed[idx]
            .get_or_insert_with(|| Self::free_vars_of(dom).iter().all(|x| !params.contains(x)));
        if closed
            && let Some((t, d)) = &cache.vals[idx]
            && *t == self.cur
        {
            return Ok(d.clone());
        }
        let d = std::rc::Rc::new(self.eval_rel(dom)?);
        if closed {
            cache.vals[idx] = Some((self.cur, d.clone()));
        }
        Ok(d)
    }

    fn assign_params_rec(
        &mut self,
        params: &'a [VarId],
        idx: usize,
        fixed: &[(VarId, RelVal)],
        cache: &mut DomainCache,
        f: &mut dyn FnMut(&mut Self) -> R<bool>,
    ) -> R<bool> {
        if idx == params.len() {
            return f(self);
        }
        let v = params[idx];
        if let Some((_, val)) = fixed.iter().find(|(x, _)| *x == v) {
            self.bind(v, val.clone());
            return self.assign_params_rec(params, idx + 1, fixed, cache, f);
        }
        let lv = self.model.var(v);
        let d = self.param_domain(params, idx, cache)?;
        if lv.decl_mult == DeclMult::One && d.arity == 1 {
            for t in &d.tuples {
                self.bind(v, RelVal::atom(t[0]));
                if self.assign_params_rec(params, idx + 1, fixed, cache, f)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        if lv.seq && d.arity == 2 {
            // 列の引数: 添字 0..k-1 に要素を 1 つずつ置いた列だけを数え上げる
            let mut idxs: Vec<(i64, usize)> = Vec::new();
            let mut elems: Vec<usize> = Vec::new();
            for t in &d.tuples {
                let Some(i) = self.ints().and_then(|ia| ia.value_of(t[0])) else {
                    continue;
                };
                if !idxs.iter().any(|x| x.1 == t[0]) {
                    idxs.push((i, t[0]));
                }
                if !elems.contains(&t[1]) {
                    elems.push(t[1]);
                }
            }
            idxs.sort();
            let mut seqs: Vec<Vec<Tuple>> = vec![Vec::new()];
            let mut frontier: Vec<Vec<Tuple>> = vec![Vec::new()];
            for &(_, ia) in &idxs {
                let mut next: Vec<Vec<Tuple>> = Vec::new();
                for base in &frontier {
                    for &e in &elems {
                        if d.tuples.contains(&vec![ia, e]) {
                            let mut v = base.clone();
                            v.push(vec![ia, e]);
                            next.push(v);
                        }
                    }
                }
                seqs.extend(next.iter().cloned());
                frontier = next;
                if seqs.len() > MAX_SEQ_PARAM_VALUES {
                    return unsupported("定義域が大きい `seq` の引数を持つ操作の検算");
                }
            }
            for sq in seqs {
                self.bind(v, RelVal::from_tuples(2, sq));
                if self.assign_params_rec(params, idx + 1, fixed, cache, f)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        let tuples: Vec<Tuple> = d.tuples.iter().cloned().collect();
        if tuples.len() > MAX_SET_PARAM_DOMAIN {
            return unsupported("定義域が大きい set の引数を持つ操作の検算");
        }
        for mask in 0u32..(1u32 << tuples.len()) {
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
            let chosen = tuples
                .iter()
                .enumerate()
                .filter(|(i, _)| (mask >> i) & 1 == 1)
                .map(|(_, t)| t.clone());
            self.bind(v, RelVal::from_tuples(d.arity, chosen));
            if self.assign_params_rec(params, idx + 1, fixed, cache, f)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn param_vals(&self, params: &[VarId]) -> R<Vec<RelVal>> {
        params.iter().map(|&v| self.var_rel(v)).collect()
    }

    /// 状態 `t` から次の状態へ、`var` の値がすべて変わらないか。
    pub fn vars_unchanged(&self, t: usize) -> bool {
        let s = self.succ(t);
        let (a, b) = (&self.states[self.sidx(t)], &self.states[self.sidx(s)]);
        let fields_same = self
            .model
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.is_var)
            .all(|(i, _)| a.fields[i] == b.fields[i]);
        let sigs_same = self
            .model
            .sigs
            .iter()
            .enumerate()
            .filter(|(_, g)| g.is_var)
            .all(|(i, _)| a.sig_members[i] == b.sig_members[i]);
        fields_same && sigs_same
    }

    /// 操作 `a` のフレーム（触れていない `var` の値が変わらない）が、状態 `t` → 次の状態で成り立つか。
    /// 引数は束縛済みでなければならない。
    fn frame_holds(&self, a: &ActionDef, t: usize) -> R<bool> {
        Ok(self.frame_violations(a, t)?.is_empty())
    }

    /// 操作 `a` のフレームが破れた箇所（触れないはずの行・原子が、状態 `t` → 次の状態で変わっている）。
    /// 引数は束縛済みでなければならない。破れがなければ空。
    pub fn frame_violations(&self, a: &ActionDef, t: usize) -> R<Vec<FrameDiff>> {
        let s = self.succ(t);
        let (ts, ss) = (self.sidx(t), self.sidx(s));
        let (x, y) = (&self.states[ts], &self.states[ss]);
        // `var sig` があるときは、いまと次の両方に存在する原子だけで比べる
        let common: Option<BTreeSet<usize>> = self.model.sigs.iter().any(|g| g.is_var).then(|| {
            self.univs[ts]
                .iter()
                .copied()
                .filter(|a| self.univs[ss].contains(a))
                .collect()
        });
        let stable = |tp: &Tuple| {
            common
                .as_ref()
                .is_none_or(|c| tp.iter().all(|a| c.contains(a)))
        };
        let mut out = Vec::new();
        for (f, kind) in &a.frame.fields {
            let i = f.index();
            let (p, q): (BTreeSet<&Tuple>, BTreeSet<&Tuple>) = match kind {
                FrameKind::Untouched => (
                    x.fields[i].iter().filter(|tp| stable(tp)).collect(),
                    y.fields[i].iter().filter(|tp| stable(tp)).collect(),
                ),
                FrameKind::Rows(ps) => {
                    let mut free: BTreeSet<usize> = BTreeSet::new();
                    for p in ps {
                        for tp in &self.var_rel(*p)?.tuples {
                            free.insert(tp[0]);
                        }
                    }
                    let keep = |tp: &&Tuple| !free.contains(&tp[0]) && stable(tp);
                    (
                        x.fields[i].iter().filter(keep).collect(),
                        y.fields[i].iter().filter(keep).collect(),
                    )
                }
                FrameKind::Full => continue,
            };
            if p != q {
                out.push(FrameDiff {
                    target: FrameTarget::Field(*f),
                    removed: p.difference(&q).map(|t| (*t).clone()).collect(),
                    added: q.difference(&p).map(|t| (*t).clone()).collect(),
                });
            }
        }
        for (sg, kind) in &a.frame.sigs {
            if matches!(kind, FrameKind::Untouched) {
                let (p, q) = (&x.sig_members[sg.index()], &y.sig_members[sg.index()]);
                if p != q {
                    let atoms = |a: &Vec<bool>, b: &Vec<bool>| -> Vec<Tuple> {
                        (0..a.len())
                            .filter(|&i| a[i] && !b[i])
                            .map(|i| vec![i])
                            .collect()
                    };
                    out.push(FrameDiff {
                        target: FrameTarget::Sig(*sg),
                        removed: atoms(p, q),
                        added: atoms(q, p),
                    });
                }
            }
        }
        Ok(out)
    }

    /// 操作 `ai` を状態 `t` で試すときの、引数の割り当ての数（`given` で決まっている引数は数えない。`disj` は考えない）。
    /// 総当たりに入る前に数える（Round 117）。定義域が前の引数に依らず、`set` でも `seq` でもない引数だけなら、
    /// 定義域の大きさの積。そうでなければ、数え上げを `cap` を超えたところで止めて数える（そのとき `exact` は偽）。
    pub fn count_assignments(
        &mut self,
        ai: usize,
        t: usize,
        given: &[(VarId, RelVal)],
        cap: u128,
    ) -> R<AssignCount> {
        let model = self.model;
        let a = &model.actions[ai];
        let old = self.cur;
        self.cur = t;
        let r = (|| -> R<AssignCount> {
            let mut cache = DomainCache::new(a.params.len());
            let mut total: u128 = 1;
            for (i, p) in a.params.iter().enumerate() {
                if given.iter().any(|(x, _)| x == p) {
                    continue;
                }
                let lv = model.var(*p);
                let Some(dom) = lv.domain.as_deref() else {
                    return internal("引数の定義域がない");
                };
                let closed = *cache.closed[i].get_or_insert_with(|| {
                    Self::free_vars_of(dom)
                        .iter()
                        .all(|x| !a.params.contains(x))
                });
                if !closed || lv.seq || lv.decl_mult != DeclMult::One {
                    return self.count_by_enumeration(a, given, cap);
                }
                let d = self.param_domain(&a.params, i, &mut cache)?;
                if d.arity != 1 {
                    return self.count_by_enumeration(a, given, cap);
                }
                total = total.saturating_mul(d.tuples.len() as u128);
            }
            Ok(AssignCount {
                n: total,
                exact: true,
            })
        })();
        self.cur = old;
        r
    }

    fn count_by_enumeration(
        &mut self,
        a: &'a ActionDef,
        given: &[(VarId, RelVal)],
        cap: u128,
    ) -> R<AssignCount> {
        let mut n: u128 = 0;
        let over = self.assign_params_with(&a.params, 0, given, &mut |_| {
            n += 1;
            Ok(n > cap)
        })?;
        Ok(AssignCount { n, exact: !over })
    }

    /// 状態 `t` → 次の状態のステップを、操作 `ai` で説明できるかを調べ、できなければ理由（もっとも近い引数の
    /// 割り当てで、偽になったガード・更新・破れたフレーム）を返す。`given` は引数のうち値が決まっているもの
    /// （残りは範囲から数え上げる）。トレースの検査（`conformance`）が使う。
    pub fn analyze_action(
        &mut self,
        ai: usize,
        t: usize,
        given: &[(VarId, RelVal)],
    ) -> R<ActionAnalysis<'a>> {
        let model = self.model;
        let a = &model.actions[ai];
        let conj = conjuncts(&a.body);
        let mut out = ActionAnalysis {
            assignments: 0,
            matched: None,
            best: None,
        };
        let old = self.cur;
        self.cur = t;
        let is_fixed: Vec<bool> = a
            .params
            .iter()
            .map(|p| given.iter().any(|(x, _)| x == p))
            .collect();
        let mut chk_cache = DomainCache::new(a.params.len());
        let r = self.assign_params_with(&a.params, 0, given, &mut |ev| {
            let vals = ev.param_vals(&a.params)?;
            if !disj_ok(&a.disj_groups, &a.params, &vals) {
                return Ok(false);
            }
            out.assignments += 1;
            let mut f = ActionFailure {
                args: a.params.iter().copied().zip(vals.iter().cloned()).collect(),
                bad_domain: Vec::new(),
                failed_guards: Vec::new(),
                failed_updates: Vec::new(),
                overflowed_updates: Vec::new(),
                frame: Vec::new(),
            };
            for (i, (v, val)) in a.params.iter().zip(&vals).enumerate() {
                let lv = model.var(*v);
                if lv.domain.is_none() {
                    continue;
                }
                let k = val.tuples.len();
                let mult_ok = match lv.decl_mult {
                    DeclMult::One => k == 1,
                    DeclMult::Lone => k <= 1,
                    DeclMult::Some => k >= 1,
                    DeclMult::Set => true,
                };
                // 数え上げた引数は、定義域から取った値なので、定義域の中にある。ログが決めた引数だけ確かめる
                // （組ごとに定義域を評価し直さない。Round 117）
                let in_domain = !is_fixed[i] || {
                    let dom = ev.param_domain(&a.params, i, &mut chk_cache)?;
                    val.tuples.is_subset(&dom.tuples)
                };
                if !in_domain || !mult_ok {
                    f.bad_domain.push(*v);
                }
            }
            for c in &conj {
                if !ev.eval_bool(c)? {
                    if model.is_current_state_only(c) {
                        f.failed_guards.push(c);
                    } else {
                        f.failed_updates.push(c);
                        // 偽と言い切れない（桁あふれで値が決まらない）更新は、そう分かるようにしておく
                        let (p, n) = ev.eval_pn(c)?;
                        if !p && !n {
                            f.overflowed_updates.push(c);
                        }
                    }
                }
            }
            f.frame = ev.frame_violations(a, t)?;
            if f.score() == (0, 0, 0) {
                out.matched = Some(f.args);
                return Ok(true);
            }
            if out.best.as_ref().is_none_or(|b| f.score() < b.score()) {
                out.best = Some(f);
            }
            Ok(false)
        });
        self.cur = old;
        r?;
        Ok(out)
    }

    /// 偽になったガード（連言の 1 つ）が `all x: S | body` なら、`body` が偽になる原子を集める（Round 62）。
    /// 状態 `t`・引数 `args` のもとで評価する。`all` でない式・評価できない式は `None`（説明は足さない）。
    pub fn forall_witness(
        &mut self,
        t: usize,
        args: &[(VarId, RelVal)],
        guard: &TExpr,
    ) -> Option<ForallWitness> {
        let TExprKind::Quant {
            quant: Quant::All,
            decls,
            body,
        } = &guard.kind
        else {
            return None;
        };
        let old = self.cur;
        self.cur = t;
        for (v, val) in args {
            self.bind(*v, val.clone());
        }
        let mut rows: Vec<Vec<usize>> = Vec::new();
        let mut more = false;
        let r = self.enumerate(decls, 0, 0, &mut Vec::new(), &mut |s, tup| {
            if !s.eval_bool(body)? {
                if rows.len() >= FORALL_WITNESS_MAX {
                    more = true;
                    return Ok(true);
                }
                rows.push(tup.to_vec());
            }
            Ok(false)
        });
        self.cur = old;
        if r.is_err() || rows.is_empty() {
            return None;
        }
        let vars = decls.iter().flat_map(|d| d.vars.iter().copied()).collect();
        Some(ForallWitness { vars, rows, more })
    }

    /// 状態 `t` で、操作 `ai` のガードが偽になる引数の割り当てを、`max` 個まで集める（テスト生成用）。
    /// 返すのは（引数の割り当て, 偽になったガードの連言）。
    #[allow(clippy::type_complexity)]
    pub fn failing_guards(
        &mut self,
        ai: usize,
        t: usize,
        max: usize,
    ) -> R<Vec<(Vec<(VarId, RelVal)>, Vec<&'a TExpr>)>> {
        let model = self.model;
        let a = &model.actions[ai];
        let guard = a.guard(model);
        let mut out = Vec::new();
        let old = self.cur;
        self.cur = t;
        let r = self.assign_params(&a.params, 0, &mut |ev| {
            let vals = ev.param_vals(&a.params)?;
            if !disj_ok(&a.disj_groups, &a.params, &vals) {
                return Ok(false);
            }
            let mut failed = Vec::new();
            for g in &guard {
                if !ev.eval_bool(g)? {
                    failed.push(*g);
                }
            }
            if !failed.is_empty() {
                out.push((a.params.iter().copied().zip(vals).collect(), failed));
            }
            Ok(out.len() >= max)
        });
        self.cur = old;
        r?;
        Ok(out)
    }

    /// 状態 `t` で、操作 `ai` のガードが偽になる引数の割り当てを、ガードの項ごとに集める（`testgen` の reject 用。Round 33）。
    ///
    /// 返すのは（引数の割り当て, 偽になった項の番号（`a.guard(model)` の添字）の昇順）。
    /// ちょうど 1 項だけが偽になるものは、項ごとに `per_term` 個まで、2 項以上が偽になるものは `multi` 個まで集める。
    /// 引数の割り当ては `visit_cap` 組まで見る（打ち切ったら、返り値の 2 番目が `true`）。
    #[allow(clippy::type_complexity)]
    pub fn guard_failures(
        &mut self,
        ai: usize,
        t: usize,
        per_term: usize,
        multi: usize,
        visit_cap: usize,
    ) -> R<(Vec<(Vec<(VarId, RelVal)>, Vec<usize>)>, bool)> {
        let model = self.model;
        let a = &model.actions[ai];
        let guard = a.guard(model);
        let mut out: Vec<(Vec<(VarId, RelVal)>, Vec<usize>)> = Vec::new();
        let mut single_n = vec![0usize; guard.len()];
        let mut multi_n = 0usize;
        let mut visited = 0usize;
        let mut truncated = false;
        let old = self.cur;
        self.cur = t;
        let r = self.assign_params(&a.params, 0, &mut |ev| {
            let vals = ev.param_vals(&a.params)?;
            if !disj_ok(&a.disj_groups, &a.params, &vals) {
                return Ok(false);
            }
            visited += 1;
            if visited > visit_cap {
                truncated = true;
                return Ok(true);
            }
            let mut failed = Vec::new();
            for (k, g) in guard.iter().enumerate() {
                if !ev.eval_bool(g)? {
                    failed.push(k);
                }
            }
            let keep = match failed.len() {
                0 => false,
                1 => {
                    let k = failed[0];
                    if single_n[k] < per_term {
                        single_n[k] += 1;
                        true
                    } else {
                        false
                    }
                }
                _ => {
                    if multi_n < multi {
                        multi_n += 1;
                        true
                    } else {
                        false
                    }
                }
            };
            if keep {
                out.push((a.params.iter().copied().zip(vals).collect(), failed));
            }
            Ok(false)
        });
        self.cur = old;
        r?;
        Ok((out, truncated))
    }

    /// 状態 `t` で、操作 `ai` のガード（`'`・時相を含まない最上位の連言）を満たす引数の割り当てを、`max` 個まで集める
    /// （`uso800 enabled`・`simulate` 用）。返すのは（割り当て, 上限で打ち切ったか）。
    /// 本体の更新（`'` を含む連言）は見ない: ガードを満たしても、本体を満たす次の状態があるとは限らない。
    #[allow(clippy::type_complexity)]
    pub fn enabled_assignments(
        &mut self,
        ai: usize,
        t: usize,
        max: usize,
    ) -> R<(Vec<Vec<(VarId, RelVal)>>, bool)> {
        let model = self.model;
        let a = &model.actions[ai];
        let guard = a.guard(model);
        let mut out: Vec<Vec<(VarId, RelVal)>> = Vec::new();
        let mut truncated = false;
        let old = self.cur;
        self.cur = t;
        let r = self.assign_params(&a.params, 0, &mut |ev| {
            let vals = ev.param_vals(&a.params)?;
            if !disj_ok(&a.disj_groups, &a.params, &vals) {
                return Ok(false);
            }
            for g in &guard {
                if !ev.eval_bool(g)? {
                    return Ok(false);
                }
            }
            if out.len() >= max {
                truncated = true;
                return Ok(true);
            }
            out.push(a.params.iter().copied().zip(vals).collect());
            Ok(false)
        });
        self.cur = old;
        r?;
        Ok((out, truncated))
    }

    /// 状態 `t` → 次の状態のステップを、操作 `ai` が引数付きで説明できるか。できれば引数を返す。
    pub fn find_action_args(&mut self, ai: usize, t: usize) -> R<Option<Vec<(VarId, RelVal)>>> {
        let model = self.model;
        let a = &model.actions[ai];
        let mut found: Option<Vec<(VarId, RelVal)>> = None;
        let old = self.cur;
        self.cur = t;
        let r = self.assign_params(&a.params, 0, &mut |ev| {
            let vals = ev.param_vals(&a.params)?;
            if !disj_ok(&a.disj_groups, &a.params, &vals) {
                return Ok(false);
            }
            if !ev.eval_bool(&a.body)? || !ev.frame_holds(a, t)? {
                return Ok(false);
            }
            found = Some(a.params.iter().copied().zip(vals).collect());
            Ok(true)
        });
        self.cur = old;
        r?;
        Ok(found)
    }

    /// 状態 `t` → 次の状態のステップが何で起きたか。操作を先に探し、なければ値が同じなら stutter。
    pub fn explain_step(&mut self, t: usize) -> R<Step> {
        for ai in 0..self.model.actions.len() {
            if let Some(args) = self.find_action_args(ai, t)? {
                return Ok(Step::Action { action: ai, args });
            }
        }
        Ok(if self.vars_unchanged(t) {
            Step::Stutter
        } else {
            Step::Unexplained
        })
    }

    /// `explain_step` と同じだが、`prefer` の操作を先に探す。ステップが複数の操作の本体とフレームを満たす
    /// （どちらでも同じ状態の移り変わりになる）とき、利用者が指定した操作（`testgen --cover`）に説明を寄せるため。
    pub fn explain_step_prefer(&mut self, t: usize, prefer: &[usize]) -> R<Step> {
        for &ai in prefer {
            if let Some(args) = self.find_action_args(ai, t)? {
                return Ok(Step::Action { action: ai, args });
            }
        }
        self.explain_step(t)
    }

    /// 状態 `t` で、操作 `ai` のガード（`'`・時相を含まない最上位の連言）を満たす引数があるか。
    pub fn action_enabled(&mut self, ai: usize, t: usize) -> R<bool> {
        let model = self.model;
        let a = &model.actions[ai];
        let guard = a.guard(model);
        let old = self.cur;
        self.cur = t;
        let r = self.assign_params(&a.params, 0, &mut |ev| {
            let vals = ev.param_vals(&a.params)?;
            if !disj_ok(&a.disj_groups, &a.params, &vals) {
                return Ok(false);
            }
            for g in &guard {
                if !ev.eval_bool(g)? {
                    return Ok(false);
                }
            }
            Ok(true)
        });
        self.cur = old;
        r
    }

    /// 公平性の仮定（`fair action`）が、トレースの輪（戻り先から最後の状態まで）の上で成り立つか。破れていれば理由を返す。
    ///
    /// 翻訳器とは別に、素直に書いた検査: 対象（操作、引数の組ごとなら全原子の組）ごとに、輪の各状態で
    /// 「実行できる」（ガードが成り立つ）と「実行した」（遷移が本体とフレームを満たす）を評価して数える。
    /// 弱い公平性は、輪のどこかで「実行できない」か「実行した」。強い公平性は、輪のどこかで実行できるなら、輪のどこかで実行した。
    pub fn check_fairness(&mut self) -> R<Option<String>> {
        let model = self.model;
        let n = self.states.len();
        let lo = self.loop_to;
        for (ai, a) in model.actions.iter().enumerate() {
            let Some(fair) = a.fair else { continue };
            let insts: Vec<Vec<(VarId, RelVal)>> = if fair.any || a.params.is_empty() {
                vec![Vec::new()]
            } else {
                let natoms = self.states.first().map_or(0, |s| s.root_of.len());
                let mut out: Vec<Vec<(VarId, RelVal)>> = vec![Vec::new()];
                for &p in &a.params {
                    let mut next = Vec::new();
                    for base in &out {
                        for atom in 0..natoms {
                            let mut v = base.clone();
                            v.push((p, RelVal::atom(atom)));
                            next.push(v);
                        }
                    }
                    if next.len() > crate::translate::MAX_FAIR_INSTANCES {
                        return unsupported("公平性の対象（引数の組）が多すぎる操作の検算");
                    }
                    out = next;
                }
                out
            };
            for fixed in insts {
                let (mut some_enabled, mut some_exec, mut some_idle_or_exec) =
                    (false, false, false);
                for t in lo..n {
                    let en = self.fair_enabled(ai, t, &fixed)?;
                    let ex = self.fair_executed(ai, t, &fixed)?;
                    some_enabled |= en;
                    some_exec |= ex;
                    some_idle_or_exec |= !en || ex;
                }
                let ok = if fair.strong {
                    !some_enabled || some_exec
                } else {
                    some_idle_or_exec
                };
                if !ok {
                    let who = if fixed.is_empty() {
                        a.name.clone()
                    } else {
                        let args: Vec<String> =
                            fixed.iter().map(|(_, v)| format!("{v:?}")).collect();
                        format!("{}[{}]", a.name, args.join(", "))
                    };
                    return Ok(Some(if fair.strong {
                        format!(
                            "強い公平性が破れています: {who} は輪の上で実行できる状態があるのに、輪の上で一度も実行されていません"
                        )
                    } else {
                        format!(
                            "弱い公平性が破れています: {who} は輪のすべての状態で実行できるのに、輪の上で一度も実行されていません"
                        )
                    }));
                }
            }
        }
        Ok(None)
    }

    /// 公平性の対象（`fixed` は引数の組。空なら操作全体）が、状態 `t` でこの引数の範囲・`disj` に入っているか。
    fn fair_instance_ok(&mut self, ai: usize, t: usize, fixed: &[(VarId, RelVal)]) -> R<bool> {
        let model = self.model;
        let a = &model.actions[ai];
        let old = self.cur;
        self.cur = t;
        let mut ok = true;
        for (v, val) in fixed {
            self.bind(*v, val.clone());
            let Some(dom) = model.var(*v).domain.as_deref() else {
                return internal("引数の定義域がない");
            };
            let d = self.eval_rel(dom)?;
            if !val.tuples.is_subset(&d.tuples) {
                ok = false;
                break;
            }
        }
        if ok {
            let vals: Vec<RelVal> = a
                .params
                .iter()
                .map(|p| {
                    fixed
                        .iter()
                        .find(|(v, _)| v == p)
                        .map_or_else(|| RelVal::empty(1), |(_, r)| r.clone())
                })
                .collect();
            ok = disj_ok(&a.disj_groups, &a.params, &vals);
        }
        self.cur = old;
        Ok(ok)
    }

    /// 状態 `t` で、操作 `ai`（`fixed` の引数の組。空なら、どの引数でも）が実行できるか（ガードが成り立つか）。
    fn fair_enabled(&mut self, ai: usize, t: usize, fixed: &[(VarId, RelVal)]) -> R<bool> {
        if fixed.is_empty() {
            return self.action_enabled(ai, t);
        }
        if !self.fair_instance_ok(ai, t, fixed)? {
            return Ok(false);
        }
        let model = self.model;
        let guard = model.actions[ai].guard(model);
        let old = self.cur;
        self.cur = t;
        let mut ok = true;
        for g in &guard {
            if !self.eval_bool(g)? {
                ok = false;
                break;
            }
        }
        self.cur = old;
        Ok(ok)
    }

    /// 状態 `t` → 次の状態の遷移が、操作 `ai`（`fixed` の引数の組。空なら、どの引数でも）の本体とフレームを満たすか。
    fn fair_executed(&mut self, ai: usize, t: usize, fixed: &[(VarId, RelVal)]) -> R<bool> {
        if fixed.is_empty() {
            return Ok(self.find_action_args(ai, t)?.is_some());
        }
        if !self.fair_instance_ok(ai, t, fixed)? {
            return Ok(false);
        }
        let model = self.model;
        let a = &model.actions[ai];
        let old = self.cur;
        self.cur = t;
        let r = self
            .eval_bool(&a.body)
            .and_then(|b| if b { self.frame_holds(a, t) } else { Ok(false) });
        self.cur = old;
        r
    }

    /// トレースが「構造・不変条件・init・遷移」を満たすか。破れていれば理由を返す。
    /// `deadlock` のときは、最後の状態からの遷移を求めず、代わりにどの操作も実行できないことを確かめる
    /// （途中のステップは stutter では説明できない）。評価する状態は 0 に戻す。
    /// 状態 0 だけを調べる（`example` 用）: 構造の制約・不変条件・`init`。遷移は調べない。
    pub fn check_initial_state(&mut self, bounds: &Bounds) -> R<Option<String>> {
        self.cur = 0;
        let r = self.check_initial_inner(bounds);
        self.cur = 0;
        r
    }

    fn check_initial_inner(&mut self, bounds: &Bounds) -> R<Option<String>> {
        let model = self.model;
        if let Some(why) = self.check_structure(bounds)? {
            return Ok(Some(why));
        }
        for f in &model.facts {
            match &f.kind {
                FactKind::Invariant(name) if !self.eval_bool(&f.body)? => {
                    return Ok(Some(format!(
                        "不変条件{}が成り立っていません",
                        name.as_ref().map_or(String::new(), |n| format!(" {n} "))
                    )));
                }
                FactKind::Init if !self.eval_bool(&f.body)? => {
                    return Ok(Some("init が成り立っていません".into()));
                }
                _ => {}
            }
        }
        Ok(None)
    }

    pub fn check_trace(&mut self, bounds: &Bounds, deadlock: bool) -> R<Option<String>> {
        let r = self.check_trace_inner(bounds, deadlock);
        self.cur = 0;
        r
    }

    /// 全状態で、構造の制約と不変条件が成り立つか。評価する状態は 0 に戻す。
    fn check_every_state(&mut self, bounds: &Bounds) -> R<Option<String>> {
        let model = self.model;
        for t in 0..self.states.len() {
            self.cur = t;
            if let Some(why) = self.check_structure(bounds)? {
                return Ok(Some(format!("state {t}: {why}")));
            }
            for f in &model.facts {
                if let FactKind::Invariant(name) = &f.kind
                    && !self.eval_bool(&f.body)?
                {
                    return Ok(Some(format!(
                        "state {t}: 不変条件{}が成り立っていません",
                        name.as_ref().map_or(String::new(), |n| format!(" {n} "))
                    )));
                }
            }
        }
        // 過去の演算子を含む不変条件は、輪を回った位置（過去が長くなった位置）でも成り立つ必要がある
        for f in &model.facts {
            let FactKind::Invariant(name) = &f.kind else {
                continue;
            };
            let d = self.past.of(model, &f.body);
            if d == 0 {
                continue;
            }
            let bad = self.in_virtual(d, |ev| {
                for p in 0..ev.npos() {
                    if !ev.at(p, |ev| ev.eval_bool(&f.body))? {
                        return Ok(Some(p));
                    }
                }
                Ok(None)
            })?;
            if let Some(p) = bad {
                self.cur = 0;
                return Ok(Some(format!(
                    "位置 {p}（輪を回った先）: 不変条件{}が成り立っていません",
                    name.as_ref().map_or(String::new(), |n| format!(" {n} "))
                )));
            }
        }
        self.cur = 0;
        Ok(None)
    }

    /// `check inductive` の CTI（`phase` に応じた 1 状態・2 状態の道）が成り立つか。
    /// 全状態で構造の制約と不変条件を満たし、
    /// `Base`: 状態 0 で `init` が成り立ち `prop` が破れる。
    /// `Step`: 状態 0 で `prop` が成り立ち、状態 0 から 1 への遷移が（stutter ではない）操作で説明でき、状態 1 で `prop` が破れる。
    pub fn check_inductive_trace(
        &mut self,
        bounds: &Bounds,
        phase: InductivePhase,
        prop: &TExpr,
    ) -> R<Option<String>> {
        let r = self.check_inductive_inner(bounds, phase, prop);
        self.cur = 0;
        r
    }

    fn check_inductive_inner(
        &mut self,
        bounds: &Bounds,
        phase: InductivePhase,
        prop: &TExpr,
    ) -> R<Option<String>> {
        let model = self.model;
        let n = self.states.len();
        let want = match phase {
            InductivePhase::Base => 1,
            InductivePhase::Step => 2,
        };
        if n != want {
            return Ok(Some(format!("状態の数が {n} 個です（{want} 個のはず）")));
        }
        if let Some(why) = self.check_every_state(bounds)? {
            return Ok(Some(why));
        }
        match phase {
            InductivePhase::Base => {
                self.cur = 0;
                for f in &model.facts {
                    if f.kind == FactKind::Init && !self.eval_bool(&f.body)? {
                        return Ok(Some("init が state 0 で成り立っていません".into()));
                    }
                }
            }
            InductivePhase::Step => {
                if !self.eval_bool_at(prop, 0)? {
                    return Ok(Some("state 0 で性質が成り立っていません".into()));
                }
                if !model.actions.is_empty() {
                    match self.explain_step(0)? {
                        Step::Action { .. } => {}
                        _ => {
                            return Ok(Some(
                                "state 0 から 1 への遷移が、どの操作でも説明できません".into(),
                            ));
                        }
                    }
                }
            }
        }
        let last = n - 1;
        if !self.eval_neg_at(prop, last)? {
            return Ok(Some(format!(
                "state {last} で性質が破れていません（CTI ではありません）"
            )));
        }
        Ok(None)
    }

    fn check_trace_inner(&mut self, bounds: &Bounds, deadlock: bool) -> R<Option<String>> {
        let model = self.model;
        let n = self.states.len();
        if let Some(why) = self.check_every_state(bounds)? {
            return Ok(Some(why));
        }
        self.cur = 0;
        for f in &model.facts {
            if f.kind == FactKind::Init && !self.eval_bool(&f.body)? {
                return Ok(Some("init が state 0 で成り立っていません".into()));
            }
        }
        if !model.actions.is_empty() || deadlock {
            let steps = if deadlock { n - 1 } else { n };
            for t in 0..steps {
                let ok = match self.explain_step(t)? {
                    Step::Action { .. } => true,
                    Step::Stutter => !deadlock && model.options.stutter,
                    Step::Unexplained => false,
                };
                if !ok {
                    return Ok(Some(format!(
                        "state {t} から次の状態への遷移が、どの操作でも（許された stutter でも）説明できません"
                    )));
                }
            }
        }
        // 過去の演算子を含む操作の本体は、輪を回った位置でも、どれかの操作（か stutter）で説明できる必要がある
        let mut d = 0;
        for a in &model.actions {
            d = d.max(self.past.of(model, &a.body));
        }
        if d > 0 && !deadlock {
            let bad = self.in_virtual(d, |ev| {
                for p in n..ev.npos() {
                    let ok = match ev.explain_step(p)? {
                        Step::Action { .. } => true,
                        Step::Stutter => model.options.stutter,
                        Step::Unexplained => false,
                    };
                    if !ok {
                        return Ok(Some(p));
                    }
                }
                Ok(None)
            })?;
            if let Some(p) = bad {
                return Ok(Some(format!(
                    "位置 {p}（輪を回った先）から次の状態への遷移が、どの操作でも（許された stutter でも）説明できません"
                )));
            }
        }
        if self.check_fair
            && !deadlock
            && let Some(why) = self.check_fairness()?
        {
            return Ok(Some(why));
        }
        if deadlock {
            for (ai, action) in model.actions.iter().enumerate() {
                if self.action_enabled(ai, n - 1)? {
                    return Ok(Some(format!(
                        "最後の状態（state {}）で操作 {} が実行できてしまいます",
                        n - 1,
                        action.name
                    )));
                }
            }
        }
        Ok(None)
    }
}

fn arrow_ok(m: ArrowMult, cnt: usize) -> bool {
    match m {
        ArrowMult::One => cnt == 1,
        ArrowMult::Lone => cnt <= 1,
        ArrowMult::Some => cnt >= 1,
    }
}

/// `disj` の引数どうしが重ならないか。
/// `until` の（肯定, 否定）。`(fp, fnn)` は `a` の（肯定, 否定）、`(gp, gn)` は `b` の、到達する状態を順にたどった値。
fn until_pn_lists(fp: &[bool], fnn: &[bool], gp: &[bool], gn: &[bool]) -> (bool, bool) {
    let mut p = false;
    for j in 0..fp.len() {
        if gp[j] {
            p = true;
            break;
        }
        if !fp[j] {
            break;
        }
    }
    // ¬(a U b) = (¬b) W (¬a ∧ ¬b)
    let mut n = true;
    for j in 0..fp.len() {
        if !gn[j] {
            n = false;
            break;
        }
        if fnn[j] {
            break;
        }
    }
    (p, n)
}

pub fn disj_ok(groups: &[Vec<VarId>], params: &[VarId], vals: &[RelVal]) -> bool {
    for g in groups {
        for (i, a) in g.iter().enumerate() {
            for b in &g[i + 1..] {
                let (Some(x), Some(y)) = (
                    params.iter().position(|p| p == a),
                    params.iter().position(|p| p == b),
                ) else {
                    continue;
                };
                if vals[x]
                    .tuples
                    .intersection(&vals[y].tuples)
                    .next()
                    .is_some()
                {
                    return false;
                }
            }
        }
    }
    true
}

/// `x . y` を、`y` の組の集合（`rows`。項数 `y_arity`）をそのまま使って求める（Round 58。U2）。
///
/// `join` は右の関係の全部の組から先頭の原子の索引を毎回作るので、`a.k` を量化の束縛ごとに求める式では、
/// フィールドの組の数に比例する時間が束縛の数だけかかっていた。`rows` は組の辞書順に並んでいるので、
/// 先頭が `x` の行の最後の原子と等しい組だけを範囲で引く（`O(log |rows| + 見つかった組の数)`）。答えは `join` と同じ。
fn join_rows(x: &RelVal, y_arity: usize, rows: &BTreeSet<Tuple>) -> R<RelVal> {
    if x.arity + y_arity < 3 {
        return internal("結合の結果が 0 項になる");
    }
    let mut out = BTreeSet::new();
    for s in &x.tuples {
        let last = s[s.len() - 1];
        for t in rows.range(vec![last]..) {
            if t[0] != last {
                break;
            }
            out.insert([&s[..s.len() - 1], &t[1..]].concat());
        }
    }
    Ok(RelVal {
        arity: x.arity + y_arity - 2,
        tuples: out,
    })
}

fn join(x: &RelVal, y: &RelVal) -> R<RelVal> {
    if x.arity + y.arity < 3 {
        return internal("結合の結果が 0 項になる");
    }
    let mut by_first: BTreeMap<usize, Vec<&Tuple>> = BTreeMap::new();
    for t in &y.tuples {
        by_first.entry(t[0]).or_default().push(t);
    }
    let mut out = BTreeSet::new();
    for s in &x.tuples {
        if let Some(rows) = by_first.get(&s[s.len() - 1]) {
            for t in rows {
                out.insert([&s[..s.len() - 1], &t[1..]].concat());
            }
        }
    }
    Ok(RelVal {
        arity: x.arity + y.arity - 2,
        tuples: out,
    })
}

fn closure(x: &RelVal) -> RelVal {
    let mut cur = x.tuples.clone();
    loop {
        let mut next = cur.clone();
        for a in &cur {
            for b in &cur {
                if a[1] == b[0] {
                    next.insert(vec![a[0], b[1]]);
                }
            }
        }
        if next == cur {
            return RelVal {
                arity: 2,
                tuples: cur,
            };
        }
        cur = next;
    }
}

#[cfg(test)]
mod round58_tests {
    use super::*;

    /// `join_rows`（フィールドを引く結合）が、元の `join` と同じ答えを返す（Round 58。U2）。
    /// 種を固定した乱数で、左右の項数・組の数・原子の数を変えて突き合わせる。
    #[test]
    fn join_rows_equals_join() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |m: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % m as u64) as usize
        };
        for _ in 0..500 {
            let atoms = 1 + next(6);
            let (xa, ya) = (1 + next(3), 1 + next(3));
            if xa + ya < 3 {
                continue;
            }
            let mk = |arity: usize, n: usize, next: &mut dyn FnMut(usize) -> usize| {
                RelVal::from_tuples(
                    arity,
                    (0..n).map(|_| (0..arity).map(|_| next(atoms)).collect::<Vec<_>>()),
                )
            };
            let x = mk(xa, next(12), &mut next);
            let y = mk(ya, next(12), &mut next);
            let want = join(&x, &y).unwrap();
            let got = join_rows(&x, y.arity, &y.tuples).unwrap();
            assert_eq!(got, want, "x={x:?} y={y:?}");
        }
    }
}
