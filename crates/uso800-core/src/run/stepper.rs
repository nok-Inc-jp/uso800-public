//! 1 歩ずつ進める部品（Round 19）: ランダムなシミュレーション（`simulate`）と、いま有効な操作の一覧（`enabled`）が使う。
//!
//! - [`InitGen`]: 初期状態（構造の制約・`init`・`invariant` を満たす状態）を SAT で 1 つ選ぶ。
//!   選ぶときに「好み」（セルごとの乱数の値）を課し、矛盾したら、unsat core にある好みを 1 つずつ外していく。
//!   これで、制約が決めきらない部分が、種に応じてばらける（SAT の返す解は、そのままでは同じものに偏る）
//! - [`Stepper`]: 具体的な状態 `cur` と、操作（引数つき）が決まったとき、「その操作の本体・フレームを満たす次の状態」を SAT で選ぶ。
//!   状態 `cur` は仮定のリテラルで固定する（翻訳・CNF は 1 回だけ。操作と引数ごとの遷移の回路は、使うときに足す）
//! - `Rng`: 版をまたいで同じ列を出す、自前の乱数（SplitMix64）
//!
//! 有界: スコープ（sig ごとの原子の数）の範囲の中の話。乱択なので、選ばなかった道については何も言えない。

use std::collections::HashMap;

use uso800_sat::{Lit, SatBackend, SatResult};
use uso800_syntax::Span;

use super::*;
use crate::conformance::{field_varying, sig_varying};
use crate::translate::StepSpec;

/// 部品の失敗。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepError {
    Unsupported(Vec<Reason>),
    Resource(String),
    Internal(String),
    /// `--timeout`（Round 25）の時間の上限に達して、決着がつかなかった。
    Timeout(String),
}

/// ソルバーが `Unknown` を返したときの失敗。時間の上限に達していれば `Timeout`、そうでなければ `Resource`。
fn unknown_step_error() -> StepError {
    if uso800_sat::time_limit_hit() {
        StepError::Timeout(crate::partial::timeout_message().0)
    } else {
        StepError::Resource("ソルバーが結論を出せませんでした".into())
    }
}

pub(crate) fn trans_to_step(e: TransError) -> StepError {
    match trans_error(e) {
        OutcomeKind::Unsupported(r) => StepError::Unsupported(r),
        OutcomeKind::ResourceLimit(s) => StepError::Resource(s),
        _ => StepError::Internal("翻訳に失敗しました".into()),
    }
}

// ---- 乱数 ----

/// SplitMix64（Steele, Lea, Flood 2014）。状態は 64 ビット 1 つで、出力の列は定義だけで決まる
/// （外部の crate の版や CPU に依らない）。暗号の用途には使えない。
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `0..n` の一様な整数（`n >= 1`。64 ビットの乗算の上位を取る。偏りは `n / 2^64` 程度）。
    pub fn below(&mut self, n: usize) -> usize {
        if n <= 1 {
            return 0;
        }
        ((u128::from(self.next_u64()) * n as u128) >> 64) as usize
    }

    /// 確率 `num / den` で `true`。
    pub fn chance(&mut self, num: usize, den: usize) -> bool {
        self.below(den) < num
    }
}

/// 実行 `k`（0 始まり）の種。`k = 0` は `seed` そのもの（`--seed S --runs 1` で、ある実行だけを再現できる）。
pub fn run_seed(seed: u64, k: usize) -> u64 {
    if k == 0 {
        return seed;
    }
    let mut r = Rng::new(seed ^ (k as u64).wrapping_mul(0xD1B5_4A32_D192_ED03));
    r.next_u64()
}

// ---- 範囲 ----

/// スコープの確定と、未対応の検出（`testgen` と同じ走査）。
pub fn resolve_bounds(model: &Model, scope: usize, bits: Option<i64>) -> Result<Bounds, StepError> {
    let meta = Meta {
        kind: TaskKind::Run,
        index: None,
        name: None,
        scope: ScopeSpec {
            default: Some(scope as i64),
            per_sig: Vec::new(),
            steps: Some(1),
            bits,
            seq: None,
            unbounded_steps: false,
            inst: None,
            inst_widen: false,
            widened: Vec::new(),
        },
        span: Span::new(0, 0),
        property_span: None,
        deadlock: false,
        inductive: false,
        suite: None,
        relation: None,
    };
    let goal = Goal {
        body: GoalBody::Nothing,
        negate: false,
    };
    let p = prepare_goal(model, meta, Some(goal), false, None);
    match &p.state {
        State::Unsupported(r) => Err(StepError::Unsupported(r.clone())),
        State::Resource(s) => Err(StepError::Resource(s.clone())),
        _ => p.bounds().cloned().ok_or_else(|| {
            StepError::Resource("スコープを決められません（スコープを小さくしてください）".into())
        }),
    }
}

// ---- 解の復元・固定 ----

fn gate_val(vals: &[bool], g: Gate) -> bool {
    vals[g.index()] ^ g.is_negated()
}

fn decode_state(model: &Model, tr: &Translator<'_>, vals: &[bool], t: usize) -> Instance {
    let uni = &tr.bounds.universe;
    let mut inst = Instance::empty_with_ints(model, uni.root_of.clone(), uni.ints, tr.bounds.bits)
        .with_seq(tr.bounds.seq)
        .with_strings(uni.strs.clone());
    for (si, mat) in tr.sig_mats[t].iter().enumerate() {
        for (tp, g) in mat.iter() {
            if gate_val(vals, g) {
                inst.sig_members[si][tp[0]] = true;
            }
        }
    }
    for (fi, mat) in tr.field_mats[t].iter().enumerate() {
        for (tp, g) in mat.iter() {
            if gate_val(vals, g) {
                inst.fields[fi].insert(tp);
            }
        }
    }
    inst
}

/// 状態のセル（sig の所属か、フィールドのタプル）と、そのゲートのリテラル。
#[derive(Clone, Debug)]
struct Cell {
    kind: CellKind,
    lit: Lit,
}

#[derive(Clone, Debug)]
enum CellKind {
    Sig(usize, usize),
    Field(usize, Vec<usize>),
}

/// 状態 `t` のセル（定数のゲートは除く）。`only_varying` なら、時間で変わるものだけ。
fn cells_of<B: SatBackend>(
    model: &Model,
    tr: &Translator<'_>,
    enc: &mut CnfEncoder,
    backend: &mut B,
    t: usize,
    only_varying: bool,
) -> Vec<Cell> {
    let mut out = Vec::new();
    for (si, mat) in tr.sig_mats[t].iter().enumerate() {
        if only_varying && !sig_varying(model, SigId(si as u32)) {
            continue;
        }
        for (tp, g) in mat.iter() {
            if g == Gate::TRUE || g == Gate::FALSE {
                continue;
            }
            let lit = enc.lit(&tr.c, backend, g);
            out.push(Cell {
                kind: CellKind::Sig(si, tp[0]),
                lit,
            });
        }
    }
    for (fi, mat) in tr.field_mats[t].iter().enumerate() {
        if only_varying && !field_varying(model, &model.fields[fi]) {
            continue;
        }
        for (tp, g) in mat.iter() {
            if g == Gate::TRUE || g == Gate::FALSE {
                continue;
            }
            let lit = enc.lit(&tr.c, backend, g);
            out.push(Cell {
                kind: CellKind::Field(fi, tp),
                lit,
            });
        }
    }
    out
}

fn cell_value(inst: &Instance, c: &Cell) -> bool {
    match &c.kind {
        CellKind::Sig(si, a) => inst.sig_members[*si][*a],
        CellKind::Field(fi, tp) => inst.fields[*fi].contains(tp),
    }
}

/// 好みを課して解く。矛盾したら、unsat core にある好みを 1 つ（乱択）外して解き直す。
/// 好みを全部外しても解けなければ `Unsat`。
fn solve_preferring<B: SatBackend>(
    backend: &mut B,
    base: &[Lit],
    prefs: Vec<Lit>,
    rng: &mut Rng,
) -> SatResult {
    const MAX_DROPS: usize = 256;
    let mut cur = prefs;
    for _ in 0..MAX_DROPS {
        let mut asm = base.to_vec();
        asm.extend(cur.iter().copied());
        match backend.solve(&asm) {
            SatResult::Sat => return SatResult::Sat,
            SatResult::Unknown => return SatResult::Unknown,
            SatResult::Unsat => {
                let core: Vec<Lit> = backend.unsat_core().unwrap_or(asm);
                let cands: Vec<usize> =
                    (0..cur.len()).filter(|&i| core.contains(&cur[i])).collect();
                if cands.is_empty() {
                    // 好みとは関係なく、土台だけで矛盾している
                    return SatResult::Unsat;
                }
                let i = cands[rng.below(cands.len())];
                cur.swap_remove(i);
            }
        }
    }
    backend.solve(base)
}

/// 好みのリテラル（セルごとに、確率 `1/3` で真）。
fn random_prefs(cells: &[Cell], rng: &mut Rng) -> Vec<Lit> {
    cells
        .iter()
        .map(|c| if rng.chance(1, 3) { c.lit } else { !c.lit })
        .collect()
}

// ---- 初期状態 ----

/// 初期状態を選ぶ部品。
pub struct InitGen<'m, B: SatBackend> {
    model: &'m Model,
    tr: Translator<'m>,
    backend: B,
    enc: CnfEncoder,
    cells: Vec<Cell>,
    /// 構造・`init`・`invariant` を課すセレクタ。
    sel: Lit,
}

impl<'m, B: SatBackend + Default> InitGen<'m, B> {
    pub fn new(model: &'m Model, bounds: &Bounds) -> Result<InitGen<'m, B>, StepError> {
        let temporal = model.features().temporal;
        let mut tr = if temporal {
            Translator::lasso(model, bounds.clone(), 1, LoopMode::Fixed(0))
        } else {
            Translator::new(model, bounds.clone())
        };
        let cons = tr.build_structure().map_err(trans_to_step)?;
        let mut gates: Vec<Gate> = cons.items.iter().map(|&(_, g)| g).collect();
        for f in &model.facts {
            tr.set_time(0);
            match f.kind {
                FactKind::Invariant(_) => {
                    gates.push(tr.invariant_gate(&f.body, 0).map_err(trans_to_step)?)
                }
                FactKind::Init => gates.push(tr.boolean(&f.body).map_err(trans_to_step)?),
            }
        }
        tr.set_time(0);
        let mut backend = B::default();
        let mut enc = CnfEncoder::new();
        let sel = backend.new_var();
        for g in gates {
            enc.assert_guarded(&tr.c, &mut backend, g, Some(sel));
        }
        let cells = cells_of(model, &tr, &mut enc, &mut backend, 0, false);
        Ok(InitGen {
            model,
            tr,
            backend,
            enc,
            cells,
            sel,
        })
    }

    /// 構造の制約・`init`・`invariant` を満たす状態を 1 つ選ぶ。なければ `None`（範囲内に初期状態がない）。
    pub fn pick(&mut self, rng: &mut Rng) -> Result<Option<Instance>, StepError> {
        let prefs = random_prefs(&self.cells, rng);
        match solve_preferring(&mut self.backend, &[self.sel], prefs, rng) {
            SatResult::Unsat => Ok(None),
            SatResult::Unknown => Err(unknown_step_error()),
            SatResult::Sat => {
                let enc = &self.enc;
                let backend = &self.backend;
                let vals = self.tr.c.eval_all(&|id| {
                    enc.input_lit(id)
                        .and_then(|l| backend.value(l))
                        .unwrap_or(false)
                });
                Ok(Some(decode_state(self.model, &self.tr, &vals, 0)))
            }
        }
    }
}

// ---- 1 歩 ----

/// 遷移の指定（操作の番号と、引数ごとの原子）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct StepKey {
    action: usize,
    args: Vec<(usize, Vec<usize>)>,
}

/// 具体的な状態から、操作 1 つぶんだけ進める部品。
pub struct Stepper<'m, B: SatBackend> {
    model: &'m Model,
    tr: Translator<'m>,
    backend: B,
    enc: CnfEncoder,
    /// 状態 0 のセル（毎回、いまの状態の値に固定する）。
    pins: Vec<Cell>,
    /// 状態 1 の、時間で変わるセル（好みを課す）。
    next_cells: Vec<Cell>,
    /// 構造・（`assume_invariants` なら）次の状態の `invariant` を課すセレクタ。
    base_sel: Lit,
    steps: HashMap<StepKey, Lit>,
    /// 遷移の回路を作った数（統計）。
    pub gates_built: usize,
}

impl<'m, B: SatBackend + Default> Stepper<'m, B> {
    /// `assume_invariants` が真なら、次の状態にも `invariant` を課す（満たさない操作は「進めない」）。
    /// 偽なら課さない（次の状態で `invariant` が破れるかを、あとで評価器で見る）。
    pub fn new(
        model: &'m Model,
        bounds: &Bounds,
        assume_invariants: bool,
    ) -> Result<Stepper<'m, B>, StepError> {
        let mut tr = Translator::lasso(model, bounds.clone(), 2, LoopMode::Fixed(1));
        let cons = tr.build_structure().map_err(trans_to_step)?;
        let mut gates: Vec<Gate> = cons.items.iter().map(|&(_, g)| g).collect();
        if assume_invariants {
            for f in &model.facts {
                if let FactKind::Invariant(_) = f.kind {
                    tr.set_time(1);
                    gates.push(tr.invariant_gate(&f.body, 1).map_err(trans_to_step)?);
                }
            }
        }
        tr.set_time(0);
        let mut backend = B::default();
        let mut enc = CnfEncoder::new();
        let base_sel = backend.new_var();
        for g in gates {
            enc.assert_guarded(&tr.c, &mut backend, g, Some(base_sel));
        }
        let pins = cells_of(model, &tr, &mut enc, &mut backend, 0, false);
        let next_cells = cells_of(model, &tr, &mut enc, &mut backend, 1, true);
        Ok(Stepper {
            model,
            tr,
            backend,
            enc,
            pins,
            next_cells,
            base_sel,
            steps: HashMap::new(),
            gates_built: 0,
        })
    }

    fn step_sel(&mut self, action: usize, args: &[(VarId, RelVal)]) -> Result<Lit, StepError> {
        let a = &self.model.actions[action];
        let mut key_args: Vec<(usize, Vec<usize>)> = Vec::new();
        for (v, rv) in args {
            let lv = self.model.var(*v);
            if lv.seq || rv.arity != 1 {
                return Err(StepError::Unsupported(vec![Reason {
                    ja: format!(
                        "引数 {} は列（`seq`）か 1 項でない関係です。次の状態を SAT で求められません",
                        lv.name
                    ),
                    en: format!(
                        "parameter {} is a `seq` or not unary; the next state cannot be computed by SAT",
                        lv.name
                    ),
                }]));
            }
            key_args.push((v.index(), rv.tuples.iter().map(|t| t[0]).collect()));
        }
        key_args.sort();
        let key = StepKey {
            action,
            args: key_args,
        };
        if let Some(&l) = self.steps.get(&key) {
            return Ok(l);
        }
        if a.params.len() != args.len() {
            return Err(StepError::Internal(
                "操作の引数の数が合いません".to_string(),
            ));
        }
        let spec = StepSpec::Action {
            action,
            args: args
                .iter()
                .map(|(v, rv)| (*v, rv.tuples.iter().cloned().collect()))
                .collect(),
        };
        self.tr.set_time(0);
        let g = self
            .tr
            .step_gate(0, &spec, self.model.options.stutter)
            .map_err(trans_to_step)?;
        let sel = self.backend.new_var();
        self.enc
            .assert_guarded(&self.tr.c, &mut self.backend, g, Some(sel));
        self.gates_built += 1;
        self.steps.insert(key, sel);
        Ok(sel)
    }

    fn base_assumptions(&mut self, cur: &Instance, sel: Lit) -> Vec<Lit> {
        let mut asm = vec![self.base_sel, sel];
        asm.extend(
            self.pins
                .iter()
                .map(|c| if cell_value(cur, c) { c.lit } else { !c.lit }),
        );
        asm
    }

    /// 状態 `cur` から、操作 `action`（引数 `args`）で進める次の状態を 1 つ選ぶ（好みで、決まらない部分をばらす）。
    /// 本体・フレームを満たす次の状態がなければ `None`。
    pub fn step(
        &mut self,
        cur: &Instance,
        action: usize,
        args: &[(VarId, RelVal)],
        rng: &mut Rng,
    ) -> Result<Option<Instance>, StepError> {
        let sel = self.step_sel(action, args)?;
        let base = self.base_assumptions(cur, sel);
        let prefs = random_prefs(&self.next_cells, rng);
        match solve_preferring(&mut self.backend, &base, prefs, rng) {
            SatResult::Unsat => Ok(None),
            SatResult::Unknown => Err(unknown_step_error()),
            SatResult::Sat => {
                let enc = &self.enc;
                let backend = &self.backend;
                let vals = self.tr.c.eval_all(&|id| {
                    enc.input_lit(id)
                        .and_then(|l| backend.value(l))
                        .unwrap_or(false)
                });
                Ok(Some(decode_state(self.model, &self.tr, &vals, 1)))
            }
        }
    }

    /// 状態 `cur` から、操作 `action`（引数 `args`）で、本体・フレームを満たす次の状態があるか。
    pub fn can_step(
        &mut self,
        cur: &Instance,
        action: usize,
        args: &[(VarId, RelVal)],
    ) -> Result<bool, StepError> {
        let sel = self.step_sel(action, args)?;
        let base = self.base_assumptions(cur, sel);
        match self.backend.solve(&base) {
            SatResult::Sat => Ok(true),
            SatResult::Unsat => Ok(false),
            SatResult::Unknown => Err(unknown_step_error()),
        }
    }
}
