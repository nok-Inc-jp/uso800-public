//! 式・論理式を Lean に翻訳する（L1 の中心）。
//!
//! - 関係 → `Rel`（`Bool` の関数。`rel.rs`）、論理式 → `Prop` の文字列
//! - 量化子はすべて `m.univ` で縛る。`all x: D | P` は `∀ x ∈ m.univ, D x = true → P`
//! - 時相（`var`・`'`・`always` …）は、いまの時刻を「仕様の値 `m_k` の `off` 時刻先」（`Time`）で持ち回って
//!   `m_k.status off a b` のように書く。`always` などは、ずらした値を `fun m_k => …` に束縛する
//!   `Uso800.Always` など（`lean/Uso800/Lasso.lean`）
//! - 整数（Round 13）は `int.rs`。整数の列は `BitVec N`、整数の式は `IV N = Option (BitVec N)`、
//!   桁あふれのある論理式は「真」と「偽」の 2 つの `Prop` の組に訳す

use std::collections::{HashMap, HashSet};

use uso800_core::model::*;
use uso800_syntax::{Diagnostic, Span};

use crate::codes;
use crate::names::{DeclNames, Locals};
use crate::rel::*;

pub type Res<T> = Result<T, Box<Diagnostic>>;

/// 局所変数の束縛先。
#[derive(Clone)]
pub enum Bind {
    /// 原子 1 つ（量化子の変数・原子として渡す引数）。`K::I` なら `BitVec N` の変数。
    Atom(String, K),
    /// 関係の値（関係の引数・`let`）。
    Rel(Rel),
    /// 論理式の値（`let`）。（真の側, 偽の側）。
    Prop(String, String),
    /// 整数の値（整数の引数・`let`）。Lean の項（`IV N`）。
    Int(String),
}

/// 宣言ごとに割り当てた Lean の名前。
pub struct Names {
    pub sigs: Vec<String>,
    pub fields: Vec<String>,
    pub preds: Vec<String>,
    /// 述語の「偽の側」の定義の名前（桁あふれがありうる述語だけ）。
    pub preds_neg: Vec<Option<String>>,
    pub funs: Vec<String>,
    pub actions: Vec<String>,
    pub asserts: Vec<String>,
    /// `model.facts` の添字ごと（`init` は空文字）。
    pub facts: Vec<String>,
    pub tests: Vec<String>,
}

pub struct Gen<'m> {
    pub model: &'m Model,
    pub dn: DeclNames,
    pub nm: Names,
    pub locals: Locals,
    pub fr: Fresh,
    pub(crate) env: HashMap<VarId, Bind>,
    /// 原子として渡す引数（述語・関数・操作）。
    pub atom_params: HashSet<VarId>,
    /// いまの時刻（時相でない文脈では `None`）。
    pub(crate) time: Option<Time>,
    pub has_var_sig: bool,
    /// 過去の演算子（`before` `once` `historically` `since` `triggered`）を使う仕様か。構造体に現在の位置 `uso_now`
    /// を持たせ、`shift` はそれを進めるだけにする（過去を読めるように、`var` の値は絶対の時刻で持つ）。Round 16。
    pub past_spec: bool,
    /// 述語・関数が時刻を引数に取るか。
    pub temporal_pred: Vec<bool>,
    pub temporal_fun: Vec<bool>,
    /// 述語・関数の本体が時相の演算子（`always`・`once` など。呼んだ述語・関数の中も含む）を含むか。
    /// 過去の演算子を使う仕様（Round 17）では、これらを呼ぶ式は「いまの状態だけで決まる式」として書けない。
    pub topop_pred: Vec<bool>,
    pub topop_fun: Vec<bool>,
    /// 本体に時相の演算子がある関数の本体が、桁あふれで未定義になりうる式を含むか（Round 26。書き出せない）。
    pub topop_fun_poison: bool,
    /// 過去の演算子を使う仕様で、いま「いまの状態だけで決まる式」（`Uso800.AtNow` の中）を訳しているか。
    pub(crate) in_atom: bool,
    /// 過去の演算子を使う仕様で、反例・例を Lean で `decide` できる形に書けない理由（書けるなら `None`）。
    pub past_cex_why: Option<&'static str>,
    /// ラッソの証拠つきの `Decidable` を付けた定義の名前（これを呼ぶ定義も、ラッソの証拠が要る）。
    pub lasso_defs: std::cell::RefCell<Vec<String>>,
    /// すべての `Decidable` の instance を `noncomputable` にするか（連言を分けた大きな仕様。`export` が 2 回目に立てる）。
    pub all_nc: bool,
    /// 整数を使う仕様か（構造体が幅 `N` を引数に取る）。
    pub int_spec: bool,
    /// 整数の原子が宇宙に入りうるか（`Int` の集合などを使う）。
    pub int_atoms: bool,
    /// 列（`seq`）を使う仕様か（構造体に長さの上限 `seqN : Nat` が入る。Round 16。添字は `0 ≤ i < seqN`）。
    pub seq_spec: bool,
    /// 文字列（リテラル・`String`）を使う仕様か（構造体に `String` の集合 `str_name` と
    /// リテラルごとの原子 `lit_names` が入る。Round 14）。
    pub str_spec: bool,
    /// `String` の集合のフィールド名。
    pub str_name: String,
    /// 仕様に出てくる文字列リテラル（ソースの出現順、重複なし）と、そのフィールド名（`lit_0` …）。
    pub lits: Vec<String>,
    pub lit_names: Vec<String>,
    /// コマンドごとの文字列の文脈（`String` に入るリテラルの番号の列。重複なし）と、その `Prop` の定義の名前。
    /// どのコマンドも同じなら 1 つで、`facts` に入れる。違うなら、コマンドの文を書くときに仮定として足す。
    /// 整数の原子が宇宙に入るかも、コマンドごとに違う場合（`univ`・`iden` を使うコマンドで整数の原子が入らない
    /// ものがある。Round 15）は、文脈に「整数の原子が入るか」も含める（構造体のフィールド `ints`）。
    pub ctxs: Vec<(Vec<usize>, bool, String)>,
    /// 整数の原子の有無がコマンドごとに違う（構造体に `ints : Bool` を足す）か。
    pub int_ctx: bool,
    /// `option overflow = reject`（桁あふれを未定義にする）。
    pub rej: bool,
    /// 式（のアドレス）→「未定義になりうる原子を含むか」。
    pub(crate) poison_memo: HashMap<usize, bool>,
}

pub fn err(
    code: &'static str,
    span: Span,
    ja: impl Into<String>,
    en: impl Into<String>,
) -> Box<Diagnostic> {
    Box::new(Diagnostic::error(code, span, ja, en))
}

/// いまの時刻。「仕様の値 `model`（Lean の式）を `off` 時刻ずらした状態」。
///
/// `var` の値は `model.f off`（フィールドの時刻の引数に `off`）で読む。`always` などは、
/// ずらした値を `fun m_1 => …` に束縛して、その中を時刻 0 として書く（Uso800.Lasso）。
#[derive(Clone, Debug)]
pub struct Time {
    pub model: String,
    pub off: u32,
}

impl Time {
    /// 仕様の値 `model` の時刻 0。
    pub fn at(model: impl Into<String>) -> Time {
        Time {
            model: model.into(),
            off: 0,
        }
    }

    /// 定義の本体の「いま」（定義の引数 `m` の時刻 0）。
    pub fn cur() -> Time {
        Time::at("m")
    }

    /// 次の時刻（`'`・`after`）。
    pub fn next(&self) -> Time {
        Time {
            model: self.model.clone(),
            off: self.off + 1,
        }
    }

    /// 過去の演算子のための、いまの位置（トレースの先頭から数えた時刻。`uso_now` の持つ位置に `off` を足す）。
    pub fn pos(&self) -> String {
        if self.off == 0 {
            format!("{}.uso_now", self.model)
        } else {
            format!("({}.uso_now + {})", self.model, self.off)
        }
    }

    /// `var` の値を読む時刻の引数。過去を読める仕様（`past_spec`）では、絶対の時刻（`uso_now + off`）。
    pub fn read_at(&self, past_spec: bool) -> String {
        if past_spec {
            self.pos()
        } else {
            self.off.to_string()
        }
    }

    /// この時刻を時刻 0 とする仕様の値（述語の呼び出し・`always` の基準）。
    pub fn model_expr(&self) -> String {
        if self.off == 0 {
            self.model.clone()
        } else {
            format!("(Uso800.Shift.shift {} {})", self.model, self.off)
        }
    }
}

/// 式が過去の演算子を含むか（呼んだ述語・関数の中は `roots_of` が別に調べる）。
pub fn has_past_op(e: &TExpr) -> bool {
    let mut found = false;
    e.walk(&mut |n| {
        found |= matches!(
            n.kind,
            TExprKind::Before(_)
                | TExprKind::Once(_)
                | TExprKind::Historically(_)
                | TExprKind::Since(..)
                | TExprKind::Triggered(..)
        );
    });
    found
}

/// 仕様のすべての式の根（宣言の本体・型・コマンドの本体）。
pub fn roots_of(m: &Model) -> Vec<&TExpr> {
    let mut v: Vec<&TExpr> = Vec::new();
    v.extend(m.preds.iter().map(|p| &p.body));
    v.extend(m.funs.iter().map(|p| &p.body));
    v.extend(m.asserts.iter().map(|p| &p.body));
    v.extend(m.facts.iter().map(|p| &p.body));
    v.extend(m.actions.iter().map(|p| &p.body));
    v.extend(m.tests.iter().map(|p| &p.body));
    v.extend(m.fields.iter().map(|p| &p.ty));
    for lv in &m.vars {
        if let Some(d) = &lv.domain {
            v.push(d);
        }
    }
    for c in &m.commands {
        match &c.kind {
            CommandKind::Check(CheckTarget::Block(b)) => v.push(b),
            CommandKind::Run { body: Some(b), .. } => v.push(b),
            _ => {}
        }
    }
    v
}

/// 目標から届く式の走査の結果。
pub struct Reach {
    /// 届く文字列リテラルの番号（`Gen::lits` の添字、昇順）。
    pub lits: Vec<usize>,
    /// 宇宙に整数の原子が入るか（uso800 の `run.rs` の走査と同じ規則）。
    pub int_atoms: bool,
    /// `univ`・`iden` を使うか。
    pub univ: bool,
}

/// （整数を使う仕様か, 整数の原子が宇宙に入りうるか）。後者は `run.rs` の走査と同じ規則。
fn int_flags(model: &Model) -> (bool, bool) {
    let mut spec = false;
    let mut atoms = false;
    for e in roots_of(model) {
        let (s, a) = int_flags_of(model, e);
        spec |= s;
        atoms |= a;
    }
    (spec, atoms)
}

/// 式 1 つの（整数を使うか, 整数の原子が宇宙に入りうるか）。
fn int_flags_of(model: &Model, e: &TExpr) -> (bool, bool) {
    let spec = model.features_of(e).integer;
    let mut atoms = false;
    e.walk(&mut |n| match &n.kind {
        TExprKind::IntSet | TExprKind::SeqInts => atoms = true,
        TExprKind::CallPred { args, .. } if args.iter().any(|a| a.sort == Sort::Int) => {
            atoms = true;
        }
        TExprKind::CallFun { fun, args } => {
            if args.iter().any(|a| a.sort == Sort::Int) || model.fun(*fun).body.sort == Sort::Int {
                atoms = true;
            }
        }
        TExprKind::Compare {
            op: CmpOp::In | CmpOp::Eq | CmpOp::Neq,
            lhs,
            rhs,
        } if (lhs.sort == Sort::Int) != (rhs.sort == Sort::Int) => atoms = true,
        _ => {}
    });
    (spec, atoms)
}

/// 整数を使う仕様か（構造体が幅 `N` を引数に取る）。
pub fn model_uses_int(model: &Model) -> bool {
    int_flags(model).0
}

impl<'m> Gen<'m> {
    pub fn new(model: &'m Model) -> Gen<'m> {
        let (int_spec, int_atoms) = int_flags(model);
        let mut seq_spec = false;
        for e in roots_of(model) {
            e.walk(&mut |n| seq_spec |= matches!(n.kind, TExprKind::SeqInts));
        }
        let mut dn = DeclNames::new();
        let mut locals = Locals::default();
        if seq_spec {
            dn.reserve("seqN");
            locals.reserve(&["seqN"]);
        }
        if int_spec {
            for r in [
                "N", "IV", "allBV", "allM", "cnt", "Option", "BitVec", "some", "none",
            ] {
                dn.reserve(r);
            }
            locals.reserve(&[
                "N", "IV", "allBV", "cnt", "Option", "BitVec", "some", "none",
            ]);
        }
        let str_spec = roots_of(model).iter().any(|e| model.features_of(e).string);
        let lits = if str_spec {
            Model::string_literals_in(&roots_of(model))
        } else {
            Vec::new()
        };
        let str_name = if str_spec {
            dn.take("strs", None)
        } else {
            String::new()
        };
        let lit_names = (0..lits.len())
            .map(|k| dn.take(&format!("lit_{k}"), None))
            .collect::<Vec<_>>();
        let sigs = model
            .sigs
            .iter()
            .map(|s| dn.take(&s.name, None))
            .collect::<Vec<_>>();
        let fields = model
            .fields
            .iter()
            .map(|f| {
                let alt = format!("{}_{}", model.sig(f.owner).name, f.name);
                dn.take(&f.name, Some(&alt))
            })
            .collect::<Vec<_>>();
        let preds = model
            .preds
            .iter()
            .map(|p| dn.take(&p.name, None))
            .collect::<Vec<_>>();
        let funs = model
            .funs
            .iter()
            .map(|p| dn.take(&p.name, None))
            .collect::<Vec<_>>();
        let actions = model
            .actions
            .iter()
            .map(|p| dn.take(&p.name, None))
            .collect::<Vec<_>>();
        let asserts = model
            .asserts
            .iter()
            .map(|p| dn.take(&p.name, None))
            .collect::<Vec<_>>();
        let mut k = 0;
        let facts = model
            .facts
            .iter()
            .map(|f| match &f.kind {
                FactKind::Init => String::new(),
                FactKind::Invariant(Some(n)) => dn.take(n, None),
                FactKind::Invariant(None) => {
                    k += 1;
                    dn.take(&format!("invariant_{k}"), None)
                }
            })
            .collect::<Vec<_>>();
        let tests = model
            .tests
            .iter()
            .map(|t| dn.take(&t.name, None))
            .collect::<Vec<_>>();
        let mut g = Gen {
            model,
            dn,
            nm: Names {
                sigs,
                fields,
                preds,
                preds_neg: vec![None; model.preds.len()],
                funs,
                actions,
                asserts,
                facts,
                tests,
            },
            locals,
            fr: Fresh::default(),
            env: HashMap::new(),
            atom_params: HashSet::new(),
            time: None,
            has_var_sig: model.sigs.iter().any(|s| s.is_var),
            past_spec: roots_of(model).iter().any(|e| has_past_op(e)),
            temporal_pred: vec![false; model.preds.len()],
            temporal_fun: vec![false; model.funs.len()],
            topop_pred: vec![false; model.preds.len()],
            topop_fun: vec![false; model.funs.len()],
            topop_fun_poison: false,
            in_atom: false,
            past_cex_why: None,
            lasso_defs: Default::default(),
            all_nc: false,
            int_spec,
            int_atoms,
            seq_spec,
            str_spec,
            str_name,
            lits,
            lit_names,
            ctxs: Vec::new(),
            int_ctx: false,
            rej: model.options.overflow == OverflowMode::Reject,
            poison_memo: HashMap::new(),
        };
        g.compute_temporal_defs();
        g.compute_topop_defs();
        if g.past_spec {
            let m = g.model;
            g.topop_fun_poison = m
                .funs
                .iter()
                .enumerate()
                .any(|(i, f)| g.topop_fun[i] && g.poison(&f.body));
            g.past_cex_why = g.past_cex_unsupported();
        }
        g.compute_atom_params();
        g.compute_neg_names();
        g.compute_int_ctx();
        g.compute_ctxs();
        g
    }

    // ---- 前処理 ----

    /// 桁あふれがありうる（偽の側が `¬` と違う）述語に、偽の側の定義の名前を割り当てる。
    fn compute_neg_names(&mut self) {
        let m = self.model;
        for (i, p) in m.preds.iter().enumerate() {
            if self.poison(&p.body) {
                let base = format!("{}_neg", p.name);
                self.nm.preds_neg[i] = Some(self.dn.take(&base, None));
            }
        }
    }

    /// 述語・関数が時刻に依存するか（`var` を読む・`'` や時相演算子を使う・そういう述語を呼ぶ）。
    fn compute_temporal_defs(&mut self) {
        let m = self.model;
        loop {
            let mut changed = false;
            for (i, p) in m.preds.iter().enumerate() {
                if !self.temporal_pred[i] && self.expr_temporal(&p.body) {
                    self.temporal_pred[i] = true;
                    changed = true;
                }
            }
            for (i, p) in m.funs.iter().enumerate() {
                if !self.temporal_fun[i] && self.expr_temporal(&p.body) {
                    self.temporal_fun[i] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// 式が時刻に依存するか。
    pub fn expr_temporal(&self, e: &TExpr) -> bool {
        if self.model.features_of(e).temporal {
            return true;
        }
        let mut found = false;
        e.walk(&mut |n| match &n.kind {
            TExprKind::CallPred { pred, .. } if self.temporal_pred[pred.index()] => found = true,
            TExprKind::CallFun { fun, .. } if self.temporal_fun[fun.index()] => found = true,
            _ => {}
        });
        found
    }

    /// 述語・関数の本体が時相の演算子を含むか（呼んだ述語・関数の中も）の前処理。
    fn compute_topop_defs(&mut self) {
        let m = self.model;
        loop {
            let mut changed = false;
            for (i, p) in m.preds.iter().enumerate() {
                if !self.topop_pred[i] && self.has_temporal_op(&p.body) {
                    self.topop_pred[i] = true;
                    changed = true;
                }
            }
            for (i, p) in m.funs.iter().enumerate() {
                if !self.topop_fun[i] && self.has_temporal_op(&p.body) {
                    self.topop_fun[i] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// 式が時相の演算子（未来・過去のどちらも）を含むか。時相の演算子を含む述語・関数を呼ぶ式も含む。
    /// `'`・`after` は時刻を読む位置を変えるだけなので、これには入らない。
    pub fn has_temporal_op(&self, e: &TExpr) -> bool {
        let mut found = false;
        e.walk(&mut |n| match &n.kind {
            TExprKind::Always(_)
            | TExprKind::Eventually(_)
            | TExprKind::Until(..)
            | TExprKind::Releases(..)
            | TExprKind::Before(_)
            | TExprKind::Once(_)
            | TExprKind::Historically(_)
            | TExprKind::Since(..)
            | TExprKind::Triggered(..) => found = true,
            TExprKind::CallPred { pred, .. } if self.topop_pred[pred.index()] => found = true,
            TExprKind::CallFun { fun, .. } if self.topop_fun[fun.index()] => found = true,
            _ => {}
        });
        found
    }

    /// 過去の演算子を使う仕様の反例・例を、Lean で `decide` できる形に書けない理由（Round 17）。書けるなら `None`。
    ///
    /// 時相の演算子（未来・過去）は、論理演算・量化子・`'`・`after`・`let`・述語の呼び出しだけでつながっている必要がある
    /// （式の構造から周期性の補題を型クラスで組むため）。時相の演算子を含む述語の呼び出しは、本体を呼び出しの場所で展開する
    /// （`inline_pred`。Round 20）。述語・操作・invariant・`init` の本体も、同じ形に限る。
    /// Round 26: 本体に時相の演算子がある関数の呼び出しも、本体を呼び出しの場所で展開する（`inline_fun`）。関係の式
    /// （内包表記・条件式・集合演算・結合・`some`・`in` など）の中の時相の演算子は、`Prop` の関数（`relp.rs`）に訳す。
    /// 整数の式（`#`・算術・`sum`）・閉包・`++` の中の時相の演算子と、4 項以上の関係になる `var` を読む式を
    /// 述語・関数に渡す呼び出しは、まだ扱えない。
    pub fn past_cex_unsupported(&self) -> Option<&'static str> {
        let m = self.model;
        if self.topop_fun_poison {
            return Some("本体に時相の演算子がある関数が、桁あふれで未定義になりうる式を含む");
        }
        let mut goals: Vec<&TExpr> = Vec::new();
        goals.extend(m.preds.iter().map(|p| &p.body));
        goals.extend(m.funs.iter().map(|p| &p.body));
        goals.extend(m.actions.iter().map(|p| &p.body));
        goals.extend(m.facts.iter().map(|p| &p.body));
        goals.extend(m.asserts.iter().map(|p| &p.body));
        goals.extend(m.tests.iter().map(|p| &p.body));
        for c in &m.commands {
            match &c.kind {
                CommandKind::Check(CheckTarget::Block(b)) => goals.push(b),
                CommandKind::Run { body: Some(b), .. } => goals.push(b),
                _ => {}
            }
        }
        let mut why: Option<&'static str> = None;
        for e in goals {
            e.walk(&mut |n| {
                if !self.has_temporal_op(n) {
                    return;
                }
                if n.sort == Sort::Int {
                    why.get_or_insert("整数の式の中に時相の演算子がある");
                    return;
                }
                match &n.kind {
                    TExprKind::Not(_)
                    | TExprKind::And(_)
                    | TExprKind::Or(_)
                    | TExprKind::Implies(..)
                    | TExprKind::Iff(..)
                    | TExprKind::Prime(_)
                    | TExprKind::After(_)
                    | TExprKind::Always(_)
                    | TExprKind::Eventually(_)
                    | TExprKind::Until(..)
                    | TExprKind::Releases(..)
                    | TExprKind::Before(_)
                    | TExprKind::Once(_)
                    | TExprKind::Historically(_)
                    | TExprKind::Since(..)
                    | TExprKind::Triggered(..) => {}
                    TExprKind::IfElse { .. }
                    | TExprKind::Union(..)
                    | TExprKind::Inter(..)
                    | TExprKind::Diff(..)
                    | TExprKind::Join(..)
                    | TExprKind::Product { .. }
                    | TExprKind::DomRestr(..)
                    | TExprKind::RanRestr(..)
                    | TExprKind::Transpose(_)
                    | TExprKind::FieldRef { .. }
                    | TExprKind::Mult { .. }
                    | TExprKind::Compare { .. } => {
                        if !self.relp_shape_ok(n) {
                            why.get_or_insert(
                                "時相の演算子を含む関係の式が、書き出せない形（列の種類が合わない・整数の式を含む・この比較）",
                            );
                        }
                    }
                    TExprKind::CallPred { pred, args } if self.topop_pred[pred.index()] => {
                        // `var` を読む引数は、呼び出しの時刻の値に束縛して渡す（`hoist_arg`。Round 25）。
                        // 引数の中に時相の演算子がある・4 項以上の関係の引数は扱えない
                        let params = &m.pred(*pred).params;
                        if params.iter().zip(args).any(|(&pv, a)| {
                            self.expr_temporal(a) && !self.hoistable_arg(pv, a)
                        }) {
                            why.get_or_insert(
                                "時相の演算子を含む述語に、4 項以上の関係の値になる `var` を読む式を引数として渡している",
                            );
                        }
                    }
                    TExprKind::CallFun { fun, args } if self.topop_fun[fun.index()] => {
                        let f = m.fun(*fun);
                        let ok_ret = match (self.sort_kinds(&f.body), self.kinds_of_rt(&f.ret, f.span)) {
                            (Ok(a), Ok(b)) => a == b && matches!(f.body.sort, Sort::Rel(_)),
                            _ => false,
                        };
                        if !ok_ret {
                            why.get_or_insert("本体に時相の演算子がある関数の戻り値の型が、本体の型と違う");
                        }
                        if f.params.iter().zip(args).any(|(&pv, a)| {
                            self.expr_temporal(a) && !self.hoistable_arg(pv, a)
                        }) {
                            why.get_or_insert(
                                "時相の演算子を含む関数に、4 項以上の関係の値になる `var` を読む式を引数として渡している",
                            );
                        }
                    }
                    TExprKind::Quant { quant, decls, .. } if *quant != Quant::Sum => {
                        if decls.iter().any(|d| self.has_temporal_op(&d.domain)) {
                            why.get_or_insert("量化子の定義域に時相の演算子がある");
                        }
                    }
                    TExprKind::Comprehension { decls, .. } => {
                        if decls.iter().any(|d| self.has_temporal_op(&d.domain)) {
                            why.get_or_insert("内包表記の定義域に時相の演算子がある");
                        } else if !self.relp_shape_ok(n) {
                            why.get_or_insert("時相の演算子を含む内包表記の列の種類が合わない");
                        }
                    }
                    TExprKind::Let { bindings, .. } => {
                        if bindings.iter().any(|(_, b)| self.has_temporal_op(b)) {
                            why.get_or_insert("`let` の束縛の中に時相の演算子がある");
                        } else if bindings.iter().any(|(_, b)| self.expr_temporal(b)) {
                            // `var` を読む `let` の束縛を、本体の別の時刻の式に入れると、`PerM.atNow` の `φ` が
                            // 束縛された時刻に依ってしまう（引数と同じ。`hoist_arg` は引数だけ）
                            why.get_or_insert("`var` を読む `let` の束縛が、時相の演算子を含む本体の中にある");
                        }
                    }
                    _ => {
                        why.get_or_insert(
                            "時相の演算子が、論理演算・量化子・let・述語・関数の呼び出し・関係の式以外（閉包・`++` など）の中にある",
                        );
                    }
                }
            });
            if why.is_some() {
                break;
            }
        }
        why
    }

    /// 時相の演算子を含む関係の式 `n`（と、その直接の子）の列の種類が、`relp.rs` で組める形か。
    fn relp_shape_ok(&self, n: &TExpr) -> bool {
        use TExprKind::*;
        // 整数の式は、時相の演算子を含まないものだけ（葉。値は 1 つの整数の集合として読む）
        let k = |e: &TExpr| -> Option<Vec<K>> {
            if matches!(e.sort, Sort::Rel(_)) || (e.sort == Sort::Int && !self.has_temporal_op(e)) {
                self.sort_kinds(e).ok()
            } else {
                Option::None
            }
        };
        match &n.kind {
            IfElse { then, else_, .. } => {
                // 論理式の条件式は論理演算として扱う
                n.sort == Sort::Bool || (k(n).is_some() && k(then) == k(n) && k(else_) == k(n))
            }
            Union(a, b) | Inter(a, b) | Diff(a, b) => {
                k(n).is_some() && k(a) == k(n) && k(b) == k(n)
            }
            Join(a, b) => match (k(a), k(b), k(n)) {
                (Some(ka), Some(kb), Some(kn)) => {
                    !ka.is_empty()
                        && !kb.is_empty()
                        && ka[ka.len() - 1] == kb[0]
                        && ka[..ka.len() - 1]
                            .iter()
                            .chain(&kb[1..])
                            .copied()
                            .collect::<Vec<_>>()
                            == kn
                }
                _ => false,
            },
            Product { lhs, rhs, .. } => match (k(lhs), k(rhs), k(n)) {
                (Some(a), Some(b), Some(kn)) => {
                    a.iter().chain(&b).copied().collect::<Vec<_>>() == kn
                }
                _ => false,
            },
            DomRestr(s, r) => match (k(s), k(r), k(n)) {
                (Some(a), Some(b), Some(kn)) => b == kn && a[..] == kn[..1],
                _ => false,
            },
            RanRestr(r, s) => match (k(r), k(s), k(n)) {
                (Some(b), Some(a), Some(kn)) => b == kn && a[..] == kn[kn.len() - 1..],
                _ => false,
            },
            Transpose(a) => match (k(a), k(n)) {
                (Some(a), Some(kn)) => a.iter().rev().copied().collect::<Vec<_>>() == kn,
                _ => false,
            },
            FieldRef { base, field, .. } => match (k(base), k(n), self.field_kinds(*field)) {
                (Some(kb), Some(kn), Ok(fk)) => {
                    !kb.is_empty()
                        && !fk.is_empty()
                        && kb[kb.len() - 1] == fk[0]
                        && kb[..kb.len() - 1]
                            .iter()
                            .chain(&fk[1..])
                            .copied()
                            .collect::<Vec<_>>()
                            == kn
                }
                _ => false,
            },
            Prime(a) => k(a).is_some() && k(a) == k(n),
            Mult { e, .. } => k(e).is_some(),
            Compare { op, lhs, rhs } => {
                matches!(op, CmpOp::In | CmpOp::Eq | CmpOp::Neq)
                    && k(lhs).is_some()
                    && k(lhs) == k(rhs)
            }
            Comprehension { decls, .. } => {
                let mut ks: Vec<K> = Vec::new();
                for d in decls {
                    let Some(dk) = k(&d.domain) else {
                        return false;
                    };
                    for _ in &d.vars {
                        ks.push(dk[0]);
                    }
                }
                k(n) == Some(ks)
            }
            _ => false,
        }
    }

    /// 時相の演算子を含む述語・関数に、`var` を読む 2・3 項の関係を引数として渡す呼び出しがあるか
    /// （Round 26。`hoist_arg` が `Uso800.subsetFns2`・`subsetFns3` で列挙するので、`decide` の再帰が深くなる）。
    pub fn has_wide_hoist(&self) -> bool {
        let m = self.model;
        let mut found = false;
        for e in self.all_roots() {
            e.walk(&mut |n| {
                let (params, args) = match &n.kind {
                    TExprKind::CallPred { pred, args } if self.topop_pred[pred.index()] => {
                        (&m.pred(*pred).params, args)
                    }
                    TExprKind::CallFun { fun, args } if self.topop_fun[fun.index()] => {
                        (&m.fun(*fun).params, args)
                    }
                    _ => return,
                };
                for (&pv, a) in params.iter().zip(args) {
                    if self.expr_temporal(a)
                        && matches!(&m.var(pv).sort, Sort::Rel(rt) if rt.arity >= 2)
                    {
                        found = true;
                    }
                }
            });
        }
        found
    }

    /// 2 項以上の関係を引数に取る操作（列でない）があるか（Round 25。`Uso800.subsetFns2`・`subsetFns3` で列挙する）。
    pub fn has_rel_action_params(&self) -> bool {
        self.model.actions.iter().any(|a| {
            a.params.iter().any(|&p| {
                let lv = self.model.var(p);
                !lv.seq && matches!(&lv.sort, Sort::Rel(rt) if rt.arity > 1)
            })
        })
    }

    /// 整数を取る引数（`x: Int`。`one` で、整数だけの 1 項）か。Lean では `IV N`（未定義もありうる値）で渡す。
    pub fn is_int_param(&self, v: VarId) -> bool {
        let lv = self.model.var(v);
        lv.decl_mult == DeclMult::One
            && matches!(&lv.sort, Sort::Rel(rt) if rt.arity == 1 && rt.columns[0].is_int_only())
    }

    /// 原子として渡せる引数（呼び出しがすべて原子の変数を渡す、1 つの原子を取る引数）を決める。
    fn compute_atom_params(&mut self) {
        let m = self.model;
        let is_one = |v: VarId| {
            let lv = m.var(v);
            lv.decl_mult == DeclMult::One
                && lv.sort.arity() == Some(1)
                && !matches!(&lv.sort, Sort::Rel(rt) if rt.columns[0].is_int_only())
                // 整数と原子が混ざる列の引数は、`α` 1 つでは渡せない（関数として渡す）
                && !matches!(&lv.sort, Sort::Rel(rt)
                    if self.kinds_of_rt(rt, Span::default()).is_ok_and(|k| k == [K::M]))
        };
        let mut cand: HashSet<VarId> = HashSet::new();
        for p in &m.preds {
            cand.extend(p.params.iter().copied().filter(|&v| is_one(v)));
        }
        for p in &m.funs {
            cand.extend(p.params.iter().copied().filter(|&v| is_one(v)));
        }
        // 操作の引数は、遷移のところで原子として存在量化する
        let mut atomic: HashSet<VarId> = HashSet::new();
        for a in &m.actions {
            for &v in &a.params {
                if is_one(v) {
                    atomic.insert(v);
                }
            }
        }
        // 量化子・内包の変数は原子
        for e in self.all_roots() {
            e.walk(&mut |n| {
                if let TExprKind::Quant { decls, .. } | TExprKind::Comprehension { decls, .. } =
                    &n.kind
                {
                    for d in decls {
                        atomic.extend(d.vars.iter().copied());
                    }
                }
            });
        }
        loop {
            let mut changed = false;
            let roots = self.all_roots();
            for e in roots {
                e.walk(&mut |n| {
                    let (params, args) = match &n.kind {
                        TExprKind::CallPred { pred, args } => (&m.pred(*pred).params, args),
                        TExprKind::CallFun { fun, args } => (&m.fun(*fun).params, args),
                        _ => return,
                    };
                    for (p, a) in params.iter().zip(args) {
                        if !cand.contains(p) {
                            continue;
                        }
                        // 文字列のリテラルは原子 1 つ（`lit_k`）
                        let ok = matches!(&a.kind, TExprKind::Str(_))
                            || matches!(&a.kind, TExprKind::Var(v)
                                if atomic.contains(v) || cand.contains(v));
                        if !ok {
                            cand.remove(p);
                            changed = true;
                        }
                    }
                });
            }
            if !changed {
                break;
            }
        }
        // 候補の引数が、原子でない変数（候補から落ちたもの）を渡されていないことは上の繰り返しで保証される
        self.atom_params = cand.union(&atomic).copied().collect::<HashSet<_>>();
        // 量化子の変数は `atom_params` には要らない（引数ではない）が、害もない
    }

    /// 目標から届く式の走査（文字列リテラル・整数の原子が宇宙に入るか・`univ`/`iden` を使うか）。
    pub fn reach_of(&self, goal: &[&'m TExpr], goal_pred: Option<PredId>) -> Reach {
        let m = self.model;
        let mut pending: Vec<&'m TExpr> = Vec::new();
        for f in &m.facts {
            pending.push(&f.body);
        }
        for a in &m.actions {
            pending.push(&a.body);
            for &v in &a.params {
                if let Some(d) = &m.var(v).domain {
                    pending.push(d);
                }
            }
        }
        for fd in &m.fields {
            pending.push(&fd.ty);
        }
        pending.extend(goal.iter().copied());
        if let Some(p) = goal_pred {
            pending.push(&m.pred(p).body);
            for &v in &m.pred(p).params {
                if let Some(d) = &m.var(v).domain {
                    pending.push(d);
                }
            }
        }
        let mut seen_pred: HashSet<usize> = HashSet::new();
        let mut seen_fun: HashSet<usize> = HashSet::new();
        let mut roots: Vec<&'m TExpr> = Vec::new();
        while let Some(e) = pending.pop() {
            roots.push(e);
            e.walk(&mut |n| match &n.kind {
                TExprKind::CallPred { pred, .. } => {
                    if seen_pred.insert(pred.index()) {
                        pending.push(&m.pred(*pred).body);
                        for &v in &m.pred(*pred).params {
                            if let Some(d) = &m.var(v).domain {
                                pending.push(d);
                            }
                        }
                    }
                }
                TExprKind::CallFun { fun, .. } if seen_fun.insert(fun.index()) => {
                    pending.push(&m.fun(*fun).body);
                }
                _ => {}
            });
        }
        let mut idx: Vec<usize> = Model::string_literals_in(&roots)
            .iter()
            .filter_map(|l| self.lits.iter().position(|x| x == l))
            .collect();
        idx.sort_unstable();
        let (mut int_atoms, mut univ) = (false, false);
        for e in &roots {
            let (_, a) = int_flags_of(m, e);
            int_atoms |= a;
            e.walk(&mut |n| {
                if matches!(n.kind, TExprKind::Univ | TExprKind::Iden) {
                    univ = true;
                }
            });
        }
        Reach {
            lits: idx,
            int_atoms,
            univ,
        }
    }

    /// 目標（表明・テスト・ブロック・`run` の述語）の一覧。（式, 述語, 位置）
    #[allow(clippy::type_complexity)]
    fn goals(&self) -> Vec<(Vec<&'m TExpr>, Option<PredId>, Span)> {
        let m = self.model;
        let mut out: Vec<(Vec<&'m TExpr>, Option<PredId>, Span)> = Vec::new();
        for a in &m.asserts {
            out.push((vec![&a.body], None, a.span));
        }
        for t in &m.tests {
            out.push((vec![&t.body], None, t.span));
        }
        for c in &m.commands {
            match &c.kind {
                CommandKind::Check(CheckTarget::Block(b)) => out.push((vec![b], None, c.span)),
                CommandKind::Run {
                    body: Some(b),
                    pred: None,
                    ..
                } => out.push((vec![b], None, c.span)),
                CommandKind::Run { pred: Some(p), .. } => out.push((vec![], Some(*p), c.span)),
                _ => {}
            }
        }
        out
    }

    /// 整数の原子が宇宙に入るかが、目標によって違い、入らない目標が `univ`・`iden` を使うか調べる
    /// （uso800 は、コマンドから届く式に `Int` の集合などがあるときだけ宇宙に整数の原子を入れる。Round 11 の
    /// 「意味の違い」2。Lean の `univ`（`m.allM`）は、そのままだと仕様全体で決めるので、その目標はずれる。
    /// Round 15 から、構造体のフィールド `ints` で持ち、コマンドの文脈に入れる）。
    fn compute_int_ctx(&mut self) {
        if !self.int_atoms {
            return;
        }
        self.int_ctx = self.goals().iter().any(|(goal, pred, _)| {
            let r = self.reach_of(goal, *pred);
            !r.int_atoms && r.univ
        });
    }

    /// 目標の文脈の鍵: （届く文字列リテラルの番号, 整数の原子が宇宙に入るか。`int_ctx` のときだけ意味がある）。
    fn ctx_key(&self, goal: &[&'m TExpr], goal_pred: Option<PredId>) -> (Vec<usize>, bool) {
        let r = self.reach_of(goal, goal_pred);
        let lits = if self.str_spec { r.lits } else { Vec::new() };
        (lits, self.int_ctx && r.int_atoms)
    }

    /// すべての目標（表明・テスト・`check`/`run` のブロック・`run` の述語）の文脈（届く文字列リテラルと、
    /// 整数の原子の有無）を集める。
    fn compute_ctxs(&mut self) {
        if !self.str_spec && !self.int_ctx {
            return;
        }
        let mut sets: Vec<(Vec<usize>, bool)> = Vec::new();
        for (goal, pred, _) in self.goals() {
            let v = self.ctx_key(&goal, pred);
            if !sets.contains(&v) {
                sets.push(v);
            }
        }
        if sets.is_empty() {
            sets.push(self.ctx_key(&[], None));
        }
        let single = sets.len() == 1;
        let base = if self.int_ctx { "ctx" } else { "strCtx" };
        self.ctxs = sets
            .into_iter()
            .enumerate()
            .map(|(i, (v, ints))| {
                let name = if single {
                    self.dn.take(base, None)
                } else {
                    self.dn.take(&format!("{base}_{}", i + 1), None)
                };
                (v, ints, name)
            })
            .collect();
    }

    /// 文脈が目標ごとに違うか（違うなら、目標の文に仮定として文脈を足す。同じなら `facts` に入っている）。
    pub fn ctx_per_goal(&self) -> bool {
        self.ctxs.len() > 1
    }

    /// 目標の文脈の名前（目標ごとに違うときだけ。そうでなければ `None`）。
    pub fn goal_ctx(&self, goal: &[&'m TExpr], goal_pred: Option<PredId>) -> Option<String> {
        if !self.ctx_per_goal() {
            return None;
        }
        let v = self.ctx_key(goal, goal_pred);
        self.ctxs
            .iter()
            .find(|(c, i, _)| (c.clone(), *i) == v)
            .map(|(_, _, n)| n.clone())
    }

    /// 仕様のすべての式の根（宣言の本体・型・コマンドの本体）。
    pub fn all_roots(&self) -> Vec<&'m TExpr> {
        roots_of(self.model)
    }

    // ---- 時刻 ----

    pub fn set_time(&mut self, t: Option<Time>) -> Option<Time> {
        std::mem::replace(&mut self.time, t)
    }

    pub fn now(&self, span: Span) -> Res<Time> {
        self.time.clone().ok_or_else(|| {
            err(
                codes::UNSUPPORTED_EXPR,
                span,
                "時刻のない場所で `var` の値を読んでいます（書き出せません）",
                "a `var` value is read where there is no time (cannot export)",
            )
        })
    }

    pub fn with_time<T>(&mut self, t: Time, f: impl FnOnce(&mut Self) -> T) -> T {
        let old = self.time.replace(t);
        let r = f(self);
        self.time = old;
        r
    }

    // ---- 名前・束縛 ----

    pub fn bind(&mut self, v: VarId, b: Bind) {
        self.env.insert(v, b);
    }

    /// 束縛されている変数の関係としての値。
    pub fn env_rel(&self, v: VarId) -> Option<Rel> {
        match self.env.get(&v)? {
            Bind::Atom(x, k) => Some(Rel::Atom(x.clone(), *k)),
            Bind::Rel(r) => Some(r.clone()),
            Bind::Int(t) => Some(self.cast_int(t)),
            Bind::Prop(..) => None,
        }
    }

    /// 型 `α → … → Bool` の文字列。
    pub fn fn_type(kinds: &[K]) -> String {
        fn_type_of(kinds)
    }

    /// 引数（述語・関数・操作）を束縛し、（名前, Lean の型）の列を返す。
    pub fn bind_params(&mut self, params: &[VarId], span: Span) -> Res<Vec<(String, String)>> {
        let mut out: Vec<(String, String)> = Vec::new();
        for &p in params {
            let lv = self.model.var(p);
            let Sort::Rel(rt) = &lv.sort else {
                return Err(self.int_unsupported(span, "整数でも関係でもない引数"));
            };
            let kinds = self.kinds_of_rt(rt, span)?;
            let name = self.locals.alloc(&lv.name);
            if self.is_int_param(p) {
                out.push((name.clone(), "IV N".to_string()));
                self.env.insert(p, Bind::Int(name));
            } else if self.atom_params.contains(&p) {
                out.push((name.clone(), "α".to_string()));
                self.env.insert(p, Bind::Atom(name, K::A));
            } else {
                out.push((name.clone(), fn_type_of(&kinds)));
                self.env.insert(p, Bind::Rel(Rel::Named(name, kinds)));
            }
        }
        Ok(out)
    }

    /// `disj` の引数どうしが別々であること。
    pub fn disj_props(&mut self, groups: &[Vec<VarId>], params: &[VarId]) -> Vec<String> {
        let mut out = Vec::new();
        for g in groups {
            for (i, a) in g.iter().enumerate() {
                for b in &g[i + 1..] {
                    if !params.contains(a) || !params.contains(b) {
                        continue;
                    }
                    let (Some(x), Some(y)) = (self.env.get(a).cloned(), self.env.get(b).cloned())
                    else {
                        continue;
                    };
                    out.push(self.distinct(&x, &y));
                }
            }
        }
        out
    }

    fn bind_rel_of(&self, b: &Bind) -> Rel {
        match b {
            Bind::Atom(x, k) => Rel::Atom(x.clone(), *k),
            Bind::Rel(r) => r.clone(),
            Bind::Int(t) => self.cast_int(t),
            Bind::Prop(..) => Rel::Empty(1),
        }
    }

    fn distinct(&mut self, x: &Bind, y: &Bind) -> String {
        match (x, y) {
            (Bind::Atom(a, ka), Bind::Atom(b, kb)) if ka == kb => format!("{a} ≠ {b}"),
            _ => {
                let both = Rel::inter(&self.bind_rel_of(x), &self.bind_rel_of(y), &self.fr);
                self.mult_prop(Mult::No, &both)
            }
        }
    }

    /// 整数まわりでまだ書き出せない形（E0601）。
    pub fn int_unsupported(&self, span: Span, what: &str) -> Box<Diagnostic> {
        err(
            codes::INT_UNSUPPORTED,
            span,
            format!("整数の書き出しで、{what} は、まだ Lean に書き出せません"),
            format!("{what} cannot be exported to Lean yet (integers)"),
        )
    }

    pub fn unsupported(&self, span: Span, what: &str) -> Box<Diagnostic> {
        err(
            codes::UNSUPPORTED_EXPR,
            span,
            format!("{what} は、まだ Lean に書き出せません"),
            format!("{what} cannot be exported to Lean yet"),
        )
    }

    // ---- 列の種類 ----

    fn kind_of_col(&self, c: &ColType, span: Span) -> Res<K> {
        // 整数の原子が宇宙に入らない仕様では、整数と他の原子が混ざる列は作れない（`Int` を名指ししないので）
        let mixed = || {
            if self.int_atoms {
                Ok(K::M)
            } else {
                Err(self.int_unsupported(
                    span,
                    "整数と sig の原子が同じ列に混ざる型（整数の原子が宇宙に入らない仕様）",
                ))
            }
        };
        match c {
            ColType::Univ => {
                if self.int_atoms {
                    mixed()
                } else {
                    Ok(K::A)
                }
            }
            ColType::Atoms(s) => {
                let has_int = s.contains(&Base::Int);
                let has_other = s.iter().any(|b| !matches!(b, Base::Int));
                if has_int && has_other {
                    mixed()
                } else if has_int {
                    Ok(K::I)
                } else {
                    Ok(K::A)
                }
            }
        }
    }

    /// 関係の型の列の種類。
    pub fn kinds_of_rt(&self, rt: &RelType, span: Span) -> Res<Vec<K>> {
        rt.columns
            .iter()
            .map(|c| self.kind_of_col(c, span))
            .collect()
    }

    /// フィールドの列の種類（持ち主の列を含む）。
    pub fn field_kinds(&self, f: FieldId) -> Res<Vec<K>> {
        let fd = self.model.field(f);
        let mut ks = vec![K::A];
        match &fd.ty.sort {
            Sort::Rel(rt) => ks.extend(self.kinds_of_rt(rt, fd.span)?),
            _ => return Err(self.int_unsupported(fd.span, "関係でない型のフィールド")),
        }
        if ks.len() != fd.arity {
            return Err(self.unsupported(fd.span, "項数が合わないフィールドの型"));
        }
        Ok(ks)
    }

    // ---- 関係 ----

    pub fn sig_rel(&self, s: SigId, span: Span) -> Res<Rel> {
        let sg = self.model.sig(s);
        let n = &self.nm.sigs[s.index()];
        if sg.is_var {
            let t = self.now(span)?;
            Ok(Rel::Named(
                format!("{}.{n} {}", t.model, t.read_at(self.past_spec)),
                vec![K::A],
            ))
        } else {
            Ok(Rel::Named(format!("m.{n}"), vec![K::A]))
        }
    }

    pub fn field_rel(&self, f: FieldId, primed: bool, span: Span) -> Res<Rel> {
        let fd = self.model.field(f);
        let n = &self.nm.fields[f.index()];
        let kinds = self.field_kinds(f)?;
        if fd.is_var {
            let t = self.now(span)?;
            let t = if primed { t.next() } else { t };
            Ok(Rel::Named(
                format!("{}.{n} {}", t.model, t.read_at(self.past_spec)),
                kinds,
            ))
        } else {
            Ok(Rel::Named(format!("m.{n}"), kinds))
        }
    }

    /// 宇宙（`univ`）のうち、sig・文字列の原子の部分（型 `α`）。`var` の sig があるときは、その時点で
    /// 存在する原子（最上位の sig の和）と文字列。
    pub fn univ_atoms_rel(&self, _span: Span) -> Res<Rel> {
        if !self.has_var_sig || self.time.is_none() {
            return Ok(Rel::konst(vec![K::A], true));
        }
        let mut roots: Vec<Rel> = self
            .model
            .sigs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_root())
            .filter_map(|(i, _)| self.sig_rel(SigId(i as u32), Span::default()).ok())
            .collect();
        if self.str_spec {
            roots.push(Rel::Named(format!("m.{}", self.str_name), vec![K::A]));
        }
        Ok(Rel::make(vec![K::A], move |x| {
            let parts: Vec<String> = roots.iter().map(|r| r.apply(x)).collect();
            format!("({})", parts.join(" || "))
        }))
    }

    /// 宇宙（`univ`）。整数の原子が宇宙に入る仕様では、整数と原子が混ざる列（`K::M`。`α ⊕ BitVec N`）。
    pub fn univ_rel(&self, span: Span) -> Res<Rel> {
        let u = self.univ_atoms_rel(span)?;
        if !self.int_atoms {
            return Ok(u);
        }
        // `var` の sig がなければ、`m.allM` のどの値も宇宙の原子
        if !self.has_var_sig || self.time.is_none() {
            return Ok(Rel::konst(vec![K::M], true));
        }
        let z = self.fr.next();
        Ok(Rel::make(vec![K::M], move |x| {
            format!(
                "(Sum.elim (fun {z} => {}) (fun _ => true) {})",
                u.apply(std::slice::from_ref(&z)),
                x[0]
            )
        }))
    }

    pub fn rel(&mut self, e: &TExpr) -> Res<Rel> {
        use TExprKind::*;
        if e.sort == Sort::Int {
            let t = self.int_term(e)?;
            return Ok(self.cast_int(&t));
        }
        Ok(match &e.kind {
            Sig(s) => self.sig_rel(*s, e.span)?,
            Field(f) => self.field_rel(*f, false, e.span)?,
            Var(v) => match self.env_rel(*v) {
                Some(r) => r,
                Option::None => return Err(self.unsupported(e.span, "束縛されていない変数")),
            },
            Univ => self.univ_rel(e.span)?,
            None => Rel::Empty(1),
            IntSet => Rel::konst(vec![K::I], true),
            // 列の添字の集合 `0 .. seqN-1`（構造体のフィールド `seqN`）
            SeqInts => Rel::make(vec![K::I], |x| {
                format!(
                    "(decide (0 ≤ ({0}).toInt ∧ ({0}).toInt < (m.seqN : Int)))",
                    x[0]
                )
            }),
            Iden => {
                let u = self.univ_rel(e.span)?;
                let k = u.kinds()[0];
                Rel::make(vec![k, k], move |x| {
                    format!("(decide ({} = {}) && {})", x[0], x[1], u.apply(&x[..1]))
                })
            }
            // 文字列のリテラルはそれぞれ別の原子（構造体の `lit_k`）、`String` はそのコマンドから届くリテラルの集合
            Str(text) => match self.lits.iter().position(|l| l == text) {
                Some(k) => Rel::Atom(format!("m.{}", self.lit_names[k]), K::A),
                Option::None => return Err(self.unsupported(e.span, "文字列のリテラル")),
            },
            StringSet => Rel::Named(format!("m.{}", self.str_name), vec![K::A]),
            Union(a, b) => {
                let (x, y) = (self.rel(a)?, self.rel(b)?);
                Rel::union(&x, &y, &self.fr)
            }
            Inter(a, b) => Rel::inter(&self.rel(a)?, &self.rel(b)?, &self.fr),
            Diff(a, b) => Rel::diff(&self.rel(a)?, &self.rel(b)?, &self.fr),
            Override(a, b) => Rel::override_(&self.rel(a)?, &self.rel(b)?, &self.fr),
            Join(a, b) => {
                let (x, y) = (self.rel(a)?, self.rel(b)?);
                Rel::join(&x, &y, &self.fr)
            }
            FieldRef {
                base,
                field,
                primed,
            } => {
                let b = self.rel(base)?;
                let f = self.field_rel(*field, *primed, e.span)?;
                Rel::join(&b, &f, &self.fr)
            }
            Product { lhs, rhs, .. } => Rel::product(&self.rel(lhs)?, &self.rel(rhs)?),
            DomRestr(s, r) => Rel::dom_restrict(&self.rel(s)?, &self.rel(r)?, &self.fr),
            RanRestr(r, s) => Rel::ran_restrict(&self.rel(r)?, &self.rel(s)?, &self.fr),
            Transpose(a) => Rel::transpose(&self.rel(a)?),
            Closure(a) | ReflClosure(a) => {
                let r = self.rel(a)?;
                Rel::closure(&r, matches!(e.kind, ReflClosure(_)), &self.fr)
            }
            IfElse { cond, then, else_ } => {
                let c = self.prop(cond)?;
                let (a, b) = (self.rel(then)?, self.rel(else_)?);
                let ks = if a.is_empty_lit() {
                    b.kinds()
                } else if b.is_empty_lit() {
                    a.kinds()
                } else {
                    Rel::join_kinds(&a.kinds(), &b.kinds())
                };
                let (Some(a), Some(b)) = (a.coerce_to(&ks, &self.fr), b.coerce_to(&ks, &self.fr))
                else {
                    return Err(self.int_unsupported(e.span, "整数と sig の原子が混ざる条件式"));
                };
                Rel::make(ks, move |x| {
                    format!("(bif decide ({c}) then {} else {})", a.apply(x), b.apply(x))
                })
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.rel(body)?
            }
            CallFun { fun, args } => {
                let f = self.model.fun(*fun);
                let s = self.call_fun_text(*fun, args, e.span)?;
                if f.body.sort == Sort::Int {
                    // 整数を返す関数。集合として使うときは、その値の原子 1 つ
                    return Ok(self.cast_int(&format!("({s})")));
                }
                let kinds = self.kinds_of_rt(&f.ret, e.span)?;
                Rel::Named(s, kinds)
            }
            Comprehension { decls, body } => {
                let mark = self.locals.mark();
                let (names, kinds, guards) = self.bind_decls(decls)?;
                let b = self.prop(body)?;
                self.locals.release(mark);
                let flat: Vec<String> = guards.into_iter().flatten().chain([b]).collect();
                Rel::Named(
                    format!("(fun {} => decide ({}))", names.join(" "), and_all(&flat)),
                    kinds,
                )
            }
            Prime(a) => {
                let t = self.now(e.span)?.next();
                self.with_time(t, |s| s.rel(a))?
            }
            _ => return Err(self.unsupported(e.span, "この形の式")),
        })
    }

    pub(crate) fn bind_lets(&mut self, bindings: &[(VarId, TExpr)]) -> Res<()> {
        for (v, e) in bindings {
            let b = match &e.sort {
                Sort::Bool => {
                    let (p, n) = self.pn(e)?;
                    Bind::Prop(wrap(&p), wrap(&n))
                }
                Sort::Int => Bind::Int(self.int_term(e)?),
                Sort::Rel(_) => Bind::Rel(self.rel(e)?),
                _ => return Err(self.int_unsupported(e.span, "この種類の `let`")),
            };
            self.env.insert(*v, b);
        }
        Ok(())
    }

    /// 引数の項。整数を取る引数は `IV N`、原子として渡す引数は原子の変数名、そうでなければ関数の値。
    pub(crate) fn arg_term(&mut self, param: VarId, a: &TExpr) -> Res<String> {
        if self.is_int_param(param) {
            return self.int_term(a);
        }
        let r = self.rel(a)?;
        if self.atom_params.contains(&param) {
            match r {
                Rel::Atom(x, K::A) => Ok(x),
                _ => Err(self.unsupported(a.span, "原子でない値を原子の引数に渡す呼び出し")),
            }
        } else {
            // 引数の型が `univ`（整数の原子が宇宙に入る仕様では `α ⊕ BitVec N`）のとき、`sig` の集合などは
            // 混ざる列に上げて渡す（標準ライブラリの `util/relation` など、引数が `set univ` の述語。Round 16）
            let r = match &self.model.var(param).sort {
                Sort::Rel(rt) => match self.kinds_of_rt(rt, a.span) {
                    Ok(kinds) => r.coerce_to(&kinds, &self.fr).unwrap_or(r),
                    Err(_) => r,
                },
                _ => r,
            };
            Ok(r.as_fn(&self.fr))
        }
    }

    // ---- 量化子 ----

    /// 量化子の宣言を束縛し、変数名・列の種類と、変数ごとの条件（定義域に入る・`disj`）を返す。
    #[allow(clippy::type_complexity)]
    pub(crate) fn bind_decls(
        &mut self,
        decls: &[QuantDecl],
    ) -> Res<(Vec<String>, Vec<K>, Vec<Vec<String>>)> {
        let mut names: Vec<String> = Vec::new();
        let mut kinds: Vec<K> = Vec::new();
        let mut guards: Vec<Vec<String>> = Vec::new();
        let atomize = self.past_spec && !self.in_atom && self.time.is_some();
        for d in decls {
            let dom = self.rel(&d.domain)?;
            let k = dom.kinds()[0];
            let skip = (matches!(d.domain.kind, TExprKind::Univ) && !self.has_var_sig)
                // `Int` 全体（`BitVec N` のすべての値）は、定義域の条件が要らない
                || matches!(d.domain.kind, TExprKind::IntSet);
            let mut mine: Vec<String> = Vec::new();
            for &v in &d.vars {
                let n = self.locals.alloc(&self.model.var(v).name);
                self.env.insert(v, Bind::Atom(n.clone(), k));
                let mut g = Vec::new();
                if !skip {
                    if atomize {
                        // 過去の演算子を使う仕様の、時相の演算子を含む量化子の定義域の条件は、
                        // 「いまの状態だけで決まる式」として `Uso800.AtNow` に包む
                        let t = self.now(d.domain.span)?;
                        let mark = self.locals.mark();
                        let w = self.locals.alloc("w");
                        let old = std::mem::replace(&mut self.in_atom, true);
                        let r = self.with_time(
                            Time {
                                model: w.clone(),
                                off: t.off,
                            },
                            |s| s.rel(&d.domain),
                        );
                        self.in_atom = old;
                        self.locals.release(mark);
                        let domw = r?;
                        g.push(format!(
                            "Uso800.AtNow {} (fun {w} => {})",
                            t.model,
                            is_true(&domw.apply(std::slice::from_ref(&n)))
                        ));
                    } else {
                        g.push(is_true(&dom.apply(std::slice::from_ref(&n))));
                    }
                }
                if d.disj {
                    for o in &mine {
                        g.push(format!("{n} ≠ {o}"));
                    }
                }
                names.push(n.clone());
                kinds.push(k);
                guards.push(g);
                mine.push(n);
            }
        }
        Ok((names, kinds, guards))
    }

    /// 量化子（桁あふれがない形。偽の側は `¬`）。
    fn quant_plain(
        &mut self,
        q: Quant,
        decls: &[QuantDecl],
        body: &TExpr,
        span: Span,
    ) -> Res<String> {
        match q {
            Quant::Sum => Err(self.int_unsupported(span, "論理式の位置の `sum`")),
            Quant::All | Quant::Some | Quant::No => {
                let mark = self.locals.mark();
                let (names, kinds, guards) = self.bind_decls(decls)?;
                let b = self.prop(body)?;
                self.locals.release(mark);
                // `∀ x ∈ D, ガード → P ↔ Q` は `(ガード → P) ↔ Q` と読まれる（`↔` は `→` より弱い）
                let b = guarded_body(&guards, b);
                let all = q == Quant::All;
                let mut rest = if all { b } else { wrap(&b) };
                for ((n, k), g) in names.iter().zip(&kinds).zip(&guards).rev() {
                    let dom = k.dom();
                    rest = if all {
                        if g.is_empty() {
                            format!("∀ {n} ∈ {dom}, {rest}")
                        } else {
                            format!("∀ {n} ∈ {dom}, {} → {rest}", and_all(g))
                        }
                    } else if g.is_empty() {
                        format!("∃ {n} ∈ {dom}, {rest}")
                    } else {
                        format!("∃ {n} ∈ {dom}, {} ∧ {rest}", and_all(g))
                    };
                }
                if q == Quant::No {
                    Ok(format!("¬ ({rest})"))
                } else {
                    Ok(rest)
                }
            }
            Quant::Lone | Quant::One => {
                // 本体を 2 回（別々の変数名で）訳し、「満たす組が 2 つ以上なら等しい」と書く
                let mut copies: Vec<(Vec<String>, Vec<K>, String)> = Vec::new();
                let mark = self.locals.mark();
                for _ in 0..2 {
                    // 2 つ目の変数名が 1 つ目と重ならないよう、解放は最後にまとめてする
                    let (names, kinds, guards) = self.bind_decls(decls)?;
                    let b = self.prop(body)?;
                    let flat: Vec<String> = guards.into_iter().flatten().chain([b]).collect();
                    copies.push((names, kinds, and_all(&flat)));
                }
                self.locals.release(mark);
                let (xs, kx, px) = copies.remove(0);
                let (ys, ky, py) = copies.remove(0);
                let lone = format!(
                    "{}{}{} → {} → {}",
                    forall_prefix(&xs, &kx),
                    forall_prefix(&ys, &ky),
                    wrap(&px),
                    wrap(&py),
                    tuple_eq(&xs, &ys)
                );
                if q == Quant::Lone {
                    Ok(lone)
                } else {
                    let some = format!("{}{}", exists_prefix(&xs, &kx), px);
                    Ok(format!("({some}) ∧ ({lone})"))
                }
            }
        }
    }

    /// 量化子（桁あふれがありうる形。（真の側, 偽の側））。評価器の `eval_quant_pn` と同じ。
    #[allow(clippy::type_complexity)]
    fn quant_pn(
        &mut self,
        q: Quant,
        decls: &[QuantDecl],
        body: &TExpr,
        span: Span,
    ) -> Res<(String, String)> {
        let neg = |p: &str| format!("¬ {}", wrap(p));
        match q {
            Quant::Sum => Err(self.int_unsupported(span, "論理式の位置の `sum`")),
            Quant::All | Quant::Some | Quant::No => {
                let mark = self.locals.mark();
                let (names, kinds, guards) = self.bind_decls(decls)?;
                let (bp, bn) = self.pn(body)?;
                self.locals.release(mark);
                let (bp, bn) = (guarded_body(&guards, bp), guarded_body(&guards, bn));
                let forall = |b: &str| {
                    let mut rest = b.to_string();
                    for ((n, k), g) in names.iter().zip(&kinds).zip(&guards).rev() {
                        rest = if g.is_empty() {
                            format!("∀ {n} ∈ {}, {rest}", k.dom())
                        } else {
                            format!("∀ {n} ∈ {}, {} → {rest}", k.dom(), and_all(g))
                        };
                    }
                    rest
                };
                let exists = |b: &str| {
                    let mut rest = wrap(b);
                    for ((n, k), g) in names.iter().zip(&kinds).zip(&guards).rev() {
                        rest = if g.is_empty() {
                            format!("∃ {n} ∈ {}, {rest}", k.dom())
                        } else {
                            format!("∃ {n} ∈ {}, {} ∧ {rest}", k.dom(), and_all(g))
                        };
                    }
                    rest
                };
                Ok(match q {
                    Quant::All => (forall(&bp), exists(&bn)),
                    Quant::Some => (exists(&bp), forall(&bn)),
                    _ => (forall(&bn), exists(&bp)),
                })
            }
            Quant::Lone | Quant::One => {
                let mut copies: Vec<(Vec<String>, Vec<K>, Vec<String>, String, String)> =
                    Vec::new();
                let mark = self.locals.mark();
                for _ in 0..2 {
                    let (names, kinds, guards) = self.bind_decls(decls)?;
                    let (bp, bn) = self.pn(body)?;
                    let flat: Vec<String> = guards.into_iter().flatten().collect();
                    copies.push((names, kinds, flat, bp, bn));
                }
                self.locals.release(mark);
                let (xs, kx, gx, px, nx) = copies.remove(0);
                let (ys, ky, gy, py, _) = copies.remove(0);
                // すべての組で、本体が定義されている
                let defined = format!(
                    "{}{} → {}",
                    forall_prefix(&xs, &kx),
                    and_all(&gx),
                    or_all(&[px.clone(), nx])
                );
                let fx = and_all(&gx.iter().cloned().chain([px.clone()]).collect::<Vec<_>>());
                let fy = and_all(&gy.iter().cloned().chain([py]).collect::<Vec<_>>());
                let lone = format!(
                    "{}{}{} → {} → {}",
                    forall_prefix(&xs, &kx),
                    forall_prefix(&ys, &ky),
                    wrap(&fx),
                    wrap(&fy),
                    tuple_eq(&xs, &ys)
                );
                let core = if q == Quant::Lone {
                    lone
                } else {
                    format!("({}{}) ∧ ({lone})", exists_prefix(&xs, &kx), fx)
                };
                Ok((
                    format!("({defined}) ∧ ({core})"),
                    format!("({defined}) ∧ {}", neg(&format!("({core})"))),
                ))
            }
        }
    }

    // ---- 論理式 ----

    pub fn mult_prop(&mut self, m: Mult, r: &Rel) -> String {
        let k = r.arity();
        let kinds = r.kinds();
        if let Rel::Atom(..) = r {
            return match m {
                Mult::No => "False",
                _ => "True",
            }
            .to_string();
        }
        let some = |fr: &Fresh| {
            let vs = fr.many(k);
            format!("{}{}", exists_prefix(&vs, &kinds), is_true(&r.apply(&vs)))
        };
        let lone = |fr: &Fresh| {
            let xs = fr.many(k);
            let ys = fr.many(k);
            let vs: Vec<String> = xs.iter().chain(&ys).cloned().collect();
            let ks: Vec<K> = kinds.iter().chain(&kinds).copied().collect();
            format!(
                "{}{} → {} → {}",
                forall_prefix(&vs, &ks),
                is_true(&r.apply(&xs)),
                is_true(&r.apply(&ys)),
                tuple_eq(&xs, &ys)
            )
        };
        match m {
            Mult::Some => some(&self.fr),
            Mult::No => format!("¬ ({})", some(&self.fr)),
            Mult::Lone => lone(&self.fr),
            Mult::One => format!("({}) ∧ ({})", some(&self.fr), lone(&self.fr)),
        }
    }

    /// 論理式（真の側）。
    pub fn prop(&mut self, e: &TExpr) -> Res<String> {
        Ok(self.pn(e)?.0)
    }

    /// 論理式の（真の側, 偽の側）。桁あふれがありうる式は、評価器の `eval_pn` と同じ規則で訳す。
    /// ありえない式は、偽の側が真の側の否定。
    pub fn pn(&mut self, e: &TExpr) -> Res<(String, String)> {
        use TExprKind::*;
        let neg = |p: &str| format!("¬ {}", wrap(p));
        if let Var(v) = &e.kind {
            return match self.env.get(v) {
                Some(Bind::Prop(p, n)) => Ok((p.clone(), n.clone())),
                _ => Err(self.unsupported(e.span, "論理式でない変数")),
            };
        }
        if self.past_spec && !self.in_atom && self.time.is_some() && !self.has_temporal_op(e) {
            return self.atom_pn(e);
        }
        if self.past_spec
            && self.past_cex_why.is_none()
            && let CallPred { pred, args } = &e.kind
            && self.topop_pred[pred.index()]
        {
            // 時相の演算子を含む述語の呼び出し（過去の演算子を使う仕様）は、本体をその場に展開する（Round 20）
            return self.inline_pred(*pred, args, e.span);
        }
        if self.past_spec
            && self.past_cex_why.is_none()
            && !self.in_atom
            && self.time.is_some()
            && matches!(e.kind, Mult { .. } | Compare { .. })
            && self.has_temporal_op(e)
            && !self.poison(e)
        {
            // 時相の演算子を含む関係の式（本体に時相の演算子がある関数の呼び出しなど）の `some`・`in` など（Round 26）
            return self.rel_prop_pn(e);
        }
        if !self.poison(e) {
            let p = self.prop_plain(e)?;
            let n = neg(&p);
            return Ok((p, n));
        }
        Ok(match &e.kind {
            Compare { op, lhs, rhs } => self.compare_pn(*op, lhs, rhs, true, e.span)?,
            Not(a) => {
                let (p, n) = self.pn(a)?;
                (n, p)
            }
            And(xs) => {
                let (mut ps, mut ns) = (Vec::new(), Vec::new());
                for x in xs {
                    let (p, n) = self.pn(x)?;
                    ps.push(p);
                    ns.push(n);
                }
                (and_all(&ps), or_all(&ns))
            }
            Or(xs) => {
                let (mut ps, mut ns) = (Vec::new(), Vec::new());
                for x in xs {
                    let (p, n) = self.pn(x)?;
                    ps.push(p);
                    ns.push(n);
                }
                (or_all(&ps), and_all(&ns))
            }
            Implies(a, b) => {
                let ((ap, an), (bp, bn)) = (self.pn(a)?, self.pn(b)?);
                (or_all(&[an, bp]), and_all(&[ap, bn]))
            }
            Iff(a, b) => {
                let ((ap, an), (bp, bn)) = (self.pn(a)?, self.pn(b)?);
                (
                    or_all(&[
                        and_all(&[ap.clone(), bp.clone()]),
                        and_all(&[an.clone(), bn.clone()]),
                    ]),
                    or_all(&[and_all(&[ap, bn]), and_all(&[an, bp])]),
                )
            }
            IfElse { cond, then, else_ } => {
                let ((cp, cn), (tp, tn), (ep, en)) =
                    (self.pn(cond)?, self.pn(then)?, self.pn(else_)?);
                (
                    or_all(&[and_all(&[cp.clone(), tp]), and_all(&[cn.clone(), ep])]),
                    or_all(&[and_all(&[cp, tn]), and_all(&[cn, en])]),
                )
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.pn(body)?
            }
            CallPred { pred, args } => (
                self.call_pred_text(*pred, args, false, e.span)?,
                self.call_pred_text(*pred, args, true, e.span)?,
            ),
            Quant { quant, decls, body } => self.quant_pn(*quant, decls, body, e.span)?,
            Prime(a) | After(a) => {
                let t = self.now(e.span)?.next();
                self.with_time(t, |s| s.pn(a))?
            }
            Always(a) => {
                let t = self.now(e.span)?;
                let (mv, p, n) = self.temporal_body(a)?;
                let me = t.model_expr();
                (
                    format!("Uso800.Always {me} (fun {mv} => {})", p),
                    format!("Uso800.Eventually {me} (fun {mv} => {})", n),
                )
            }
            Eventually(a) => {
                let t = self.now(e.span)?;
                let (mv, p, n) = self.temporal_body(a)?;
                let me = t.model_expr();
                (
                    format!("Uso800.Eventually {me} (fun {mv} => {})", p),
                    format!("Uso800.Always {me} (fun {mv} => {})", n),
                )
            }
            Until(a, b) => {
                let t = self.now(e.span)?;
                let mark = self.locals.mark();
                let mv = self.locals.alloc("m");
                let ra = self.with_time(Time::at(mv.clone()), |s| s.pn(a));
                let rb = self.with_time(Time::at(mv.clone()), |s| s.pn(b));
                self.locals.release(mark);
                let ((pa, na), (pb, nb)) = (ra?, rb?);
                let me = t.model_expr();
                (
                    format!(
                        "Uso800.Until {me} (fun {mv} => {}) (fun {mv} => {})",
                        wrap(&pa),
                        wrap(&pb)
                    ),
                    format!(
                        "Uso800.NotUntil {me} (fun {mv} => {}) (fun {mv} => {})",
                        wrap(&na),
                        wrap(&nb)
                    ),
                )
            }
            Releases(a, b) => {
                // a releases b = not (not a until not b)。偽の側は `until`
                let t = self.now(e.span)?;
                let mark = self.locals.mark();
                let mv = self.locals.alloc("m");
                let ra = self.with_time(Time::at(mv.clone()), |s| s.pn(a));
                let rb = self.with_time(Time::at(mv.clone()), |s| s.pn(b));
                self.locals.release(mark);
                let ((pa, na), (pb, nb)) = (ra?, rb?);
                let me = t.model_expr();
                (
                    format!(
                        "Uso800.Releases {me} (fun {mv} => {}) (fun {mv} => {})",
                        wrap(&pa),
                        wrap(&pb)
                    ),
                    format!(
                        "Uso800.Until {me} (fun {mv} => {}) (fun {mv} => {})",
                        wrap(&na),
                        wrap(&nb)
                    ),
                )
            }
            Once(a) | Historically(a) => {
                let t = self.now(e.span)?;
                let (mv, p, n) = self.temporal_body(a)?;
                let me = t.model_expr();
                if matches!(e.kind, Once(_)) {
                    (
                        format!("Uso800.Once {me} (fun {mv} => {p})"),
                        format!("Uso800.Historically {me} (fun {mv} => {n})"),
                    )
                } else {
                    (
                        format!("Uso800.Historically {me} (fun {mv} => {p})"),
                        format!("Uso800.Once {me} (fun {mv} => {n})"),
                    )
                }
            }
            Before(a) => {
                let t = self.now(e.span)?;
                let (mv, p, n) = self.temporal_body(a)?;
                let me = t.model_expr();
                (
                    format!("Uso800.Before {me} (fun {mv} => {p})"),
                    format!("Uso800.NotBefore {me} (fun {mv} => {n})"),
                )
            }
            Since(a, b) | Triggered(a, b) => {
                let t = self.now(e.span)?;
                let mark = self.locals.mark();
                let mv = self.locals.alloc("m");
                let ra = self.with_time(Time::at(mv.clone()), |s| s.pn(a));
                let rb = self.with_time(Time::at(mv.clone()), |s| s.pn(b));
                self.locals.release(mark);
                let ((pa, na), (pb, nb)) = (ra?, rb?);
                let me = t.model_expr();
                let (pa, na, pb, nb) = (wrap(&pa), wrap(&na), wrap(&pb), wrap(&nb));
                if matches!(e.kind, Since(..)) {
                    (
                        format!("Uso800.Since {me} (fun {mv} => {pa}) (fun {mv} => {pb})"),
                        format!("Uso800.Triggered {me} (fun {mv} => {na}) (fun {mv} => {nb})"),
                    )
                } else {
                    (
                        format!("Uso800.Triggered {me} (fun {mv} => {pa}) (fun {mv} => {pb})"),
                        format!("Uso800.Since {me} (fun {mv} => {na}) (fun {mv} => {nb})"),
                    )
                }
            }
            _ => {
                let p = self.prop_plain(e)?;
                let n = neg(&p);
                (p, n)
            }
        })
    }

    /// 過去の演算子を使う仕様の、「いまの状態だけで決まる式」（時相の演算子を含まない式）。`x` の位置を 0 に取り直した値 `w`
    /// を束縛した `Uso800.AtNow x (fun w => …)` に包む。式の値が `x` の位置から先の `var` の値だけで決まることを、型で
    /// 見えるようにするため（周期性の補題 `PerM.atNow` が、式の中身を見ずに使える。docs/spec/lean4.md 17 章）。
    fn atom_pn(&mut self, e: &TExpr) -> Res<(String, String)> {
        let t = self.now(e.span)?;
        let mark = self.locals.mark();
        let w = self.locals.alloc("w");
        let old = std::mem::replace(&mut self.in_atom, true);
        let r = self.with_time(
            Time {
                model: w.clone(),
                off: t.off,
            },
            |s| s.pn(e),
        );
        self.in_atom = old;
        self.locals.release(mark);
        let (p, n) = r?;
        let at = |b: &str| format!("Uso800.AtNow {} (fun {w} => {b})", t.model);
        if self.poison(e) {
            Ok((at(&p), at(&n)))
        } else {
            let a = at(&p);
            let n = format!("¬ {}", wrap(&a));
            Ok((a, n))
        }
    }

    /// `always`・`eventually` の本体を、ずらした値を束縛した `fun` の中で訳す（真の側・偽の側）。
    fn temporal_body(&mut self, a: &TExpr) -> Res<(String, String, String)> {
        let mark = self.locals.mark();
        let mv = self.locals.alloc("m");
        let r = self.with_time(Time::at(mv.clone()), |s| s.pn(a));
        self.locals.release(mark);
        let (p, n) = r?;
        Ok((mv, wrap(&p), wrap(&n)))
    }

    fn temporal_body_plain(&mut self, a: &TExpr) -> Res<(String, String)> {
        let mark = self.locals.mark();
        let mv = self.locals.alloc("m");
        let r = self.with_time(Time::at(mv.clone()), |s| s.prop(a));
        self.locals.release(mark);
        Ok((mv, r?))
    }

    /// 論理式（桁あふれがない形。真の側）。
    fn prop_plain(&mut self, e: &TExpr) -> Res<String> {
        use TExprKind::*;
        Ok(match &e.kind {
            Var(v) => match self.env.get(v) {
                Some(Bind::Prop(p, _)) => p.clone(),
                _ => return Err(self.unsupported(e.span, "論理式でない変数")),
            },
            Mult { mult, e: x } => {
                let r = self.rel(x)?;
                self.mult_prop(*mult, &r)
            }
            Compare { op, lhs, rhs } => self.compare_pn(*op, lhs, rhs, false, e.span)?.0,
            Not(a) => {
                let p = self.prop(a)?;
                format!("¬ {}", wrap(&p))
            }
            And(xs) => {
                let ps = xs.iter().map(|x| self.prop(x)).collect::<Res<Vec<_>>>()?;
                and_all(&ps)
            }
            Or(xs) => {
                let ps = xs.iter().map(|x| self.prop(x)).collect::<Res<Vec<_>>>()?;
                or_all(&ps)
            }
            Implies(a, b) => {
                let (x, y) = (self.prop(a)?, self.prop(b)?);
                format!("{} → {}", wrap(&x), wrap(&y))
            }
            Iff(a, b) => {
                let (x, y) = (self.prop(a)?, self.prop(b)?);
                format!("{} ↔ {}", wrap(&x), wrap(&y))
            }
            IfElse { cond, then, else_ } => {
                let (c, a, b) = (self.prop(cond)?, self.prop(then)?, self.prop(else_)?);
                format!(
                    "({} ∧ {}) ∨ (¬ {} ∧ {})",
                    wrap(&c),
                    wrap(&a),
                    wrap(&c),
                    wrap(&b)
                )
            }
            Let { bindings, body } => {
                self.bind_lets(bindings)?;
                self.prop(body)?
            }
            CallPred { pred, args } => self.call_pred_text(*pred, args, false, e.span)?,
            Quant { quant, decls, body } => self.quant_plain(*quant, decls, body, e.span)?,
            Prime(a) | After(a) => {
                let t = self.now(e.span)?.next();
                self.with_time(t, |s| s.prop(a))?
            }
            Always(a) => {
                let t = self.now(e.span)?;
                let (mv, b) = self.temporal_body_plain(a)?;
                format!(
                    "Uso800.Always {} (fun {mv} => {})",
                    t.model_expr(),
                    wrap(&b)
                )
            }
            Eventually(a) => {
                let t = self.now(e.span)?;
                let (mv, b) = self.temporal_body_plain(a)?;
                format!(
                    "Uso800.Eventually {} (fun {mv} => {})",
                    t.model_expr(),
                    wrap(&b)
                )
            }
            Until(a, b) => {
                let t = self.now(e.span)?;
                let mark = self.locals.mark();
                let mv = self.locals.alloc("m");
                let pa = self.with_time(Time::at(mv.clone()), |s| s.prop(a));
                let pb = self.with_time(Time::at(mv.clone()), |s| s.prop(b));
                self.locals.release(mark);
                format!(
                    "Uso800.Until {} (fun {mv} => {}) (fun {mv} => {})",
                    t.model_expr(),
                    wrap(&pa?),
                    wrap(&pb?)
                )
            }
            Releases(a, b) => {
                let t = self.now(e.span)?;
                let mark = self.locals.mark();
                let mv = self.locals.alloc("m");
                let pa = self.with_time(Time::at(mv.clone()), |s| s.prop(a));
                let pb = self.with_time(Time::at(mv.clone()), |s| s.prop(b));
                self.locals.release(mark);
                format!(
                    "Uso800.Releases {} (fun {mv} => {}) (fun {mv} => {})",
                    t.model_expr(),
                    wrap(&pa?),
                    wrap(&pb?)
                )
            }
            Once(a) | Historically(a) | Before(a) => {
                let t = self.now(e.span)?;
                let (mv, b) = self.temporal_body_plain(a)?;
                let op = match e.kind {
                    Once(_) => "Once",
                    Historically(_) => "Historically",
                    _ => "Before",
                };
                format!("Uso800.{op} {} (fun {mv} => {})", t.model_expr(), wrap(&b))
            }
            Since(a, b) | Triggered(a, b) => {
                let t = self.now(e.span)?;
                let mark = self.locals.mark();
                let mv = self.locals.alloc("m");
                let pa = self.with_time(Time::at(mv.clone()), |s| s.prop(a));
                let pb = self.with_time(Time::at(mv.clone()), |s| s.prop(b));
                self.locals.release(mark);
                let op = if matches!(e.kind, Since(..)) {
                    "Since"
                } else {
                    "Triggered"
                };
                format!(
                    "Uso800.{op} {} (fun {mv} => {}) (fun {mv} => {})",
                    t.model_expr(),
                    wrap(&pa?),
                    wrap(&pb?)
                )
            }
            _ => return Err(self.unsupported(e.span, "この形の論理式")),
        })
    }

    /// 述語の呼び出し。`negated` なら「偽の側」の定義（桁あふれがありうる述語）を呼ぶ。
    /// 引数を、述語の本体を展開するときの束縛にする（`arg_term` の束縛版）。
    fn arg_bind(&mut self, param: VarId, a: &TExpr) -> Res<Bind> {
        if self.is_int_param(param) {
            return Ok(Bind::Int(self.int_term(a)?));
        }
        let r = self.rel(a)?;
        if self.atom_params.contains(&param) {
            return match r {
                Rel::Atom(x, K::A) => Ok(Bind::Atom(x, K::A)),
                _ => Err(self.unsupported(a.span, "原子でない値を原子の引数に渡す呼び出し")),
            };
        }
        let r = match &self.model.var(param).sort {
            Sort::Rel(rt) => match self.kinds_of_rt(rt, a.span) {
                Ok(kinds) => r.coerce_to(&kinds, &self.fr).unwrap_or(r),
                Err(_) => r,
            },
            _ => r,
        };
        Ok(Bind::Rel(r))
    }

    /// 時相の演算子を含む述語の呼び出しを、本体の展開で書く（真の側, 偽の側）。過去の演算子を使う仕様の反例・例は、
    /// 式の周期性を式の構造から型クラスで組む（`Uso800.PerM`）ので、述語の本体が `m.univ` などで呼び出しのモデルに
    /// 依存して見える形（`m.pred args`）のままだと組めない。呼び出しの時刻で本体を展開すれば、ほかの式と同じ形になる。
    /// 引数は、述語を呼んだ時刻の値で渡す（評価器と同じ）。`var` を読む引数は、展開した本体の中の別の時刻の
    /// 式に入りうるので、扱えない（E0603）。
    fn inline_pred(&mut self, pred: PredId, args: &[TExpr], span: Span) -> Res<(String, String)> {
        let p = self.model.pred(pred);
        let mark = self.locals.mark();
        let mut saved: Vec<(VarId, Option<Bind>)> = Vec::new();
        let r = self.bind_call_args(&p.params, args);
        let (binds, hoisted) = match r {
            Ok(x) => x,
            Err(e) => {
                self.locals.release(mark);
                return Err(e);
            }
        };
        for (pv, b) in binds {
            saved.push((pv, self.env.get(&pv).cloned()));
            self.env.insert(pv, b);
        }
        let disj = self.disj_props(&p.disj_groups, &p.params);
        let body = self.pn(&p.body);
        for (pv, old) in saved.into_iter().rev() {
            match old {
                Some(b) => self.env.insert(pv, b),
                None => self.env.remove(&pv),
            };
        }
        self.locals.release(mark);
        let (bp, bn) = body?;
        let _ = span;
        let (pos, neg) = if disj.is_empty() {
            (bp, bn)
        } else {
            let mut parts = disj.clone();
            parts.push(bp);
            (
                and_all(&parts),
                or_all(&[format!("¬ {}", wrap(&and_all(&disj))), bn]),
            )
        };
        if hoisted.is_empty() {
            return Ok((pos, neg));
        }
        // 束縛した値は引数の値で一意に決まるので、偽の側も同じ量化子で包んでよい
        Ok((
            format!("{hoisted}{}", wrap(&pos)),
            format!("{hoisted}{}", wrap(&neg)),
        ))
    }

    /// 述語・関数の呼び出しの引数を、本体を展開するときの束縛にする（`var` を読む引数は `hoist_arg` で値に束縛する）。
    /// 返すのは（引数ごとの束縛, `hoist_arg` の前置きをつなげたもの）。
    pub(crate) fn bind_call_args(
        &mut self,
        params: &[VarId],
        args: &[TExpr],
    ) -> Res<(Vec<(VarId, Bind)>, String)> {
        let mut binds: Vec<(VarId, Bind)> = Vec::new();
        let mut hoisted = String::new();
        for (pv, a) in params.iter().zip(args) {
            if self.expr_temporal(a) {
                // `var` を読む引数は、呼び出しの時刻の値を `∃ v, (v = 引数) ∧ …` で束縛して、本体には定数として渡す
                let (b, pre) = self.hoist_arg(*pv, a)?;
                hoisted.push_str(&pre);
                binds.push((*pv, b));
            } else {
                binds.push((*pv, self.arg_bind(*pv, a)?));
            }
        }
        Ok((binds, hoisted))
    }

    /// `var` を読む引数を `hoist_arg` で束縛して渡せるか（整数か、1 項の関係。引数の中に時相の演算子がない）。
    pub fn hoistable_arg(&self, param: VarId, a: &TExpr) -> bool {
        if self.has_temporal_op(a) {
            return false;
        }
        if self.is_int_param(param) {
            return true;
        }
        // 1〜3 項の関係（2・3 項は `Uso800.subsetFns2`・`subsetFns3`。Round 26）
        matches!(&self.model.var(param).sort, Sort::Rel(rt) if (1..=3).contains(&rt.arity))
    }

    /// 時相の演算子を含む述語の呼び出しで、`var` を読む引数（`a`）を、呼び出しの時刻の値として束縛する（Round 25）。
    ///
    /// 引数の式をそのまま本体に渡すと、本体の中の別の時刻のモデル `m_2` の式に、呼び出しの時刻のモデル `m_1`（`fun` で
    /// 束縛された変数）が残り、`Uso800.PerM.atNow` の `φ` が束縛された時刻に依ってしまう。そこで、有限の値の一覧を
    /// 量化子で走らせ、「その値が、呼び出しの時刻の引数の値に等しい」ことだけを `Uso800.AtNow m_1 (fun w => …)` で読む。
    /// 本体には、量化子で束縛した定数 `v` を渡す。`v` は引数の値で一意に決まるので、意味は評価器の `pred_setup`
    /// （呼んだ時刻の値で渡す）と同じ。返すのは（本体の束縛, `∃ v ∈ …, AtNow … ∧ ` の前置き）。
    fn hoist_arg(&mut self, param: VarId, a: &TExpr) -> Res<(Bind, String)> {
        if !self.hoistable_arg(param, a) {
            return Err(self.unsupported(
                a.span,
                "時相の演算子を含む述語・関数に、4 項以上の関係の値になる `var` を読む式を引数として渡す呼び出し",
            ));
        }
        let t = self.now(a.span)?;
        let v = self.locals.alloc(&self.model.var(param).name);
        let mark = self.locals.mark();
        let w = self.locals.alloc("w");
        let old = std::mem::replace(&mut self.in_atom, true);
        let wt = Time {
            model: w.clone(),
            off: t.off,
        };
        let r = if self.is_int_param(param) {
            // 整数: `IV N`（未定義もありうる）の値すべてを走らせる
            self.with_time(wt, |s| s.int_term(a)).map(|term| {
                (
                    Bind::Int(v.clone()),
                    "(none :: (allBV N).map some)".to_string(),
                    format!("{v} = {term}"),
                )
            })
        } else {
            let Sort::Rel(rt) = &self.model.var(param).sort else {
                self.in_atom = old;
                self.locals.release(mark);
                return Err(self.int_unsupported(a.span, "整数でも関係でもない引数"));
            };
            let kinds = self.kinds_of_rt(rt, a.span);
            self.with_time(wt, |s| {
                let r = s.rel(a)?;
                let kinds = kinds?;
                let r = r.coerce_to(&kinds, &s.fr).unwrap_or(r);
                let named = Rel::Named(v.clone(), r.kinds());
                let eq = s.set_compare(CmpOp::Eq, &named, &r, a.span)?;
                // 部分集合の列挙（`Uso800.subsetFns`。定義域の外の原子は含まれない。量化子はすべて宇宙で縛るので同じ意味）
                let doms: Vec<&str> = r.kinds().iter().map(|k| k.dom_p()).collect();
                let dom = match doms[..] {
                    [a] => format!("(Uso800.subsetFns {a})"),
                    [a, b] => format!("(Uso800.subsetFns2 {a} {b})"),
                    [a, b, c] => format!("(Uso800.subsetFns3 {a} {b} {c})"),
                    _ => return Err(s.unsupported(a.span, "4 項以上の関係の引数")),
                };
                Ok((Bind::Rel(named), dom, eq))
            })
        };
        self.in_atom = old;
        self.locals.release(mark);
        let (b, dom, eq) = r?;
        Ok((
            b,
            format!(
                "∃ {v} ∈ {dom}, Uso800.AtNow {} (fun {w} => {eq}) ∧ ",
                t.model
            ),
        ))
    }

    fn call_pred_text(
        &mut self,
        pred: PredId,
        args: &[TExpr],
        negated: bool,
        span: Span,
    ) -> Res<String> {
        let p = self.model.pred(pred);
        let name = if negated {
            match &self.nm.preds_neg[pred.index()] {
                Some(n) => n.clone(),
                // 桁あふれがない述語の偽の側は、真の側の否定
                None => {
                    let t = self.call_pred_text(pred, args, false, span)?;
                    return Ok(format!("¬ {}", wrap(&t)));
                }
            }
        } else {
            self.nm.preds[pred.index()].clone()
        };
        let mut s = format!("m.{name}");
        if self.temporal_pred[pred.index()] {
            s = format!("{}.{name}", self.now(span)?.model_expr());
        }
        for (pv, a) in p.params.iter().zip(args) {
            s = format!("{s} {}", self.arg_term(*pv, a)?);
        }
        Ok(s)
    }
}

/// ガードつきの `∀` の本体。`↔` を含むなら括弧で包む（`→` は `↔` より強く結びつくため）。
fn guarded_body(guards: &[Vec<String>], body: String) -> String {
    if body.contains('↔') && guards.iter().any(|g| !g.is_empty()) {
        wrap(&body)
    } else {
        body
    }
}
