//! 式の木（`TExpr`）を、書き出し用の小さな中間表現に直す。
//!
//! 集合（1 項の関係）は「宇宙のビット列」、論理式は真偽値。書き出せない形は E1101。
//! 過去の演算子は、監視器（TypeScript）のときだけ「節」（`TNode`）にして取り出す。

use std::collections::BTreeSet;

use uso800_core::model::*;
use uso800_syntax::ast::{Mult as AMult, Quant as AQuant};
use uso800_syntax::{Diagnostic, Span};

use crate::codes;
use crate::layout::{Layout, ident};

#[derive(Clone, Debug)]
pub enum SetE {
    Empty,
    Univ,
    /// 置き場（根の sig・`enum`）の原子すべて。
    All(usize),
    /// `enum` の値（置き場, 値の番号）。
    EnumVal(usize, usize),
    Var(VarId),
    Union(Box<SetE>, Box<SetE>),
    Inter(Box<SetE>, Box<SetE>),
    Diff(Box<SetE>, Box<SetE>),
    /// `base.field`（`primed` なら次の状態の値）。`field` は `Layout::fields` の添字。
    Join {
        base: Box<SetE>,
        field: usize,
        primed: bool,
    },
    If(Box<BoolE>, Box<SetE>, Box<SetE>),
    Let(VarId, Box<SetE>, Box<SetE>),
    CallFun(FunId, Vec<SetE>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    In,
    Eq,
    Neq,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Q {
    All,
    Some,
    One,
    Lone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultK {
    No,
    Some,
    Lone,
    One,
}

#[derive(Clone, Debug)]
pub enum BoolE {
    True,
    Cmp(Cmp, SetE, SetE),
    Mult(MultK, SetE),
    Not(Box<BoolE>),
    And(Vec<BoolE>),
    Or(Vec<BoolE>),
    Implies(Box<BoolE>, Box<BoolE>),
    Iff(Box<BoolE>, Box<BoolE>),
    If(Box<BoolE>, Box<BoolE>, Box<BoolE>),
    Quant {
        q: Q,
        var: VarId,
        dom: SetE,
        body: Box<BoolE>,
    },
    Let(VarId, SetE, Box<BoolE>),
    CallPred(PredId, Vec<SetE>),
    /// 監視器の節 `nodes[k]` の、いまの位置での値（鍵は束縛した変数の値）。
    Temporal(usize, Vec<VarId>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PastK {
    Before,
    Once,
    Historically,
    Since,
    Triggered,
}

/// 監視器の節（過去の演算子 1 つ）。
#[derive(Clone, Debug)]
pub struct TNode {
    pub kind: PastK,
    pub a: BoolE,
    /// `since`・`triggered` の右辺（`before`・`once`・`historically` は `None`）。
    pub b: Option<BoolE>,
    /// 節が読む、外側の量化子の変数と、その型（置き場の添字）。節の値は、この変数の値の組ごとに持つ。
    pub free: Vec<(VarId, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// ふつうの述語（過去の演算子は断る）。
    Plain,
    /// 監視器（過去の演算子を節として取り出す）。
    Monitor,
}

#[derive(Clone, Copy)]
enum Binder {
    /// 量化子の変数（値は 1 つの原子）。型の置き場の添字。
    Quant(VarId, usize),
    /// `let`・述語の引数など、値が任意の集合の変数。
    Other(VarId),
}

pub struct Lowerer<'a> {
    pub m: &'a Model,
    pub lay: &'a Layout,
    pub mode: Mode,
    pub diags: Vec<Diagnostic>,
    pub nodes: Vec<TNode>,
    pub preds_used: BTreeSet<usize>,
    pub funs_used: BTreeSet<usize>,
    binders: Vec<Binder>,
}

pub fn var_name(m: &Model, v: VarId) -> String {
    format!("{}_{}", ident(&m.var(v).name), v.0)
}

impl<'a> Lowerer<'a> {
    pub fn new(m: &'a Model, lay: &'a Layout, mode: Mode) -> Lowerer<'a> {
        Lowerer {
            m,
            lay,
            mode,
            diags: Vec::new(),
            nodes: Vec::new(),
            preds_used: BTreeSet::new(),
            funs_used: BTreeSet::new(),
            binders: Vec::new(),
        }
    }

    pub fn fail(&mut self, span: Span, ja: impl Into<String>, en: impl Into<String>) {
        self.diags
            .push(Diagnostic::error(codes::UNSUPPORTED, span, ja, en));
    }

    fn unsupported(&mut self, e: &TExpr, what: &str) {
        self.fail(
            e.span,
            format!("{what}は書き出せません（書き出せるのは、enum・sig・var フィールドと、集合の演算・量化子・論理演算だけです）"),
            "this construct is not supported by the export (only enums, sigs, var fields, set operations, quantifiers and logic)",
        );
    }

    /// 引数・量化子の変数の型（置き場の添字）。1 つの置き場の原子だけを取る変数に限る。
    pub fn atoms_of_var(&self, v: VarId) -> Option<usize> {
        match &self.m.var(v).sort {
            Sort::Rel(r) if r.arity == 1 => match &r.columns[0] {
                ColType::Atoms(s) if s.len() == 1 => match s.iter().next() {
                    Some(Base::Sig(id)) => self.lay.atom_of_sig(self.m.root_of(*id)),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
    }

    pub fn set(&mut self, e: &TExpr) -> SetE {
        use TExprKind::*;
        match &e.kind {
            Sig(s) => {
                if let Some((a, k)) = self.lay.enum_value(*s) {
                    SetE::EnumVal(a, k)
                } else if let Some(a) = self.lay.atom_of_sig(*s) {
                    SetE::All(a)
                } else {
                    self.unsupported(e, &format!("sig「{}」", self.m.sig(*s).name));
                    SetE::Empty
                }
            }
            Univ => SetE::Univ,
            None => SetE::Empty,
            Var(v) => SetE::Var(*v),
            Union(a, b) => SetE::Union(Box::new(self.set(a)), Box::new(self.set(b))),
            Inter(a, b) => SetE::Inter(Box::new(self.set(a)), Box::new(self.set(b))),
            Diff(a, b) => SetE::Diff(Box::new(self.set(a)), Box::new(self.set(b))),
            FieldRef {
                base,
                field,
                primed,
            } => self.join(e, base, *field, *primed),
            Join(a, b) => match &b.kind {
                Field(f) => self.join(e, a, *f, false),
                _ => {
                    self.unsupported(e, "関係の結合（`.`）");
                    SetE::Empty
                }
            },
            IfElse { cond, then, else_ } => {
                let c = self.boolean(cond);
                SetE::If(
                    Box::new(c),
                    Box::new(self.set(then)),
                    Box::new(self.set(else_)),
                )
            }
            Let { bindings, body } => {
                let mut out: Vec<(VarId, SetE)> = Vec::new();
                for (v, x) in bindings {
                    let s = self.set(x);
                    out.push((*v, s));
                    self.binders.push(Binder::Other(*v));
                }
                let b = self.set(body);
                for _ in bindings {
                    self.binders.pop();
                }
                out.into_iter()
                    .rev()
                    .fold(b, |acc, (v, s)| SetE::Let(v, Box::new(s), Box::new(acc)))
            }
            CallFun { fun, args } => {
                let f = self.m.fun(*fun);
                if f.seq_op.is_some() || f.ret.arity != 1 || f.params.len() != args.len() {
                    self.unsupported(e, &format!("関数「{}」の呼び出し", f.name));
                    return SetE::Empty;
                }
                self.funs_used.insert(fun.index());
                let a: Vec<SetE> = args.iter().map(|x| self.set(x)).collect();
                SetE::CallFun(*fun, a)
            }
            Atom(n) => {
                self.unsupported(e, &format!("原子の名前 `{n}`"));
                SetE::Empty
            }
            _ => {
                self.unsupported(e, &describe(e));
                SetE::Empty
            }
        }
    }

    fn join(&mut self, e: &TExpr, base: &TExpr, field: FieldId, primed: bool) -> SetE {
        let Some(f) = self.lay.field_of(field) else {
            self.unsupported(e, &format!("フィールド「{}」", self.m.field(field).name));
            return SetE::Empty;
        };
        if primed && !self.m.field(field).is_var {
            self.unsupported(e, "`var` でないフィールドの `'`");
        }
        SetE::Join {
            base: Box::new(self.set(base)),
            field: f,
            primed,
        }
    }

    pub fn boolean(&mut self, e: &TExpr) -> BoolE {
        use TExprKind::*;
        if e.sort != Sort::Bool && !matches!(e.kind, IfElse { .. }) {
            self.unsupported(e, &describe(e));
            return BoolE::True;
        }
        match &e.kind {
            Compare { op, lhs, rhs } => {
                let k = match op {
                    CmpOp::In => Cmp::In,
                    CmpOp::Eq => Cmp::Eq,
                    CmpOp::Neq => Cmp::Neq,
                    _ => {
                        self.unsupported(e, "整数の比較");
                        return BoolE::True;
                    }
                };
                if lhs.sort == Sort::Int || rhs.sort == Sort::Int {
                    self.unsupported(e, "整数の式");
                    return BoolE::True;
                }
                let (a, b) = (self.set(lhs), self.set(rhs));
                BoolE::Cmp(k, a, b)
            }
            Mult { mult, e: x } => {
                let k = match mult {
                    AMult::No => MultK::No,
                    AMult::Some => MultK::Some,
                    AMult::Lone => MultK::Lone,
                    AMult::One => MultK::One,
                };
                BoolE::Mult(k, self.set(x))
            }
            Not(x) => BoolE::Not(Box::new(self.boolean(x))),
            And(xs) => BoolE::And(xs.iter().map(|x| self.boolean(x)).collect()),
            Or(xs) => BoolE::Or(xs.iter().map(|x| self.boolean(x)).collect()),
            Implies(a, b) => BoolE::Implies(Box::new(self.boolean(a)), Box::new(self.boolean(b))),
            Iff(a, b) => BoolE::Iff(Box::new(self.boolean(a)), Box::new(self.boolean(b))),
            IfElse { cond, then, else_ } => BoolE::If(
                Box::new(self.boolean(cond)),
                Box::new(self.boolean(then)),
                Box::new(self.boolean(else_)),
            ),
            Quant { quant, decls, body } => self.quant(e, *quant, decls, body),
            Let { bindings, body } => {
                let mut out: Vec<(VarId, SetE)> = Vec::new();
                for (v, x) in bindings {
                    if x.sort == Sort::Bool || x.sort == Sort::Int {
                        self.unsupported(e, "集合でない値の `let`");
                    }
                    let s = self.set(x);
                    out.push((*v, s));
                    self.binders.push(Binder::Other(*v));
                }
                let b = self.boolean(body);
                for _ in bindings {
                    self.binders.pop();
                }
                out.into_iter()
                    .rev()
                    .fold(b, |acc, (v, s)| BoolE::Let(v, s, Box::new(acc)))
            }
            CallPred { pred, args } => {
                let p = self.m.pred(*pred);
                if p.seq_op.is_some() || p.params.len() != args.len() {
                    self.unsupported(e, &format!("述語「{}」の呼び出し", p.name));
                    return BoolE::True;
                }
                self.preds_used.insert(pred.index());
                BoolE::CallPred(*pred, args.iter().map(|x| self.set(x)).collect())
            }
            Before(a) => self.past(e, PastK::Before, a, Option::None),
            Once(a) => self.past(e, PastK::Once, a, Option::None),
            Historically(a) => self.past(e, PastK::Historically, a, Option::None),
            Since(a, b) => self.past(e, PastK::Since, a, Some(b)),
            Triggered(a, b) => self.past(e, PastK::Triggered, a, Some(b)),
            Always(_) | Eventually(_) | After(_) | Until(..) | Releases(..) => {
                self.fail(
                    e.span,
                    "未来の演算子（`always` `eventually` `after` `until` `releases`）は監視できません",
                    "future-time operators cannot be monitored",
                );
                BoolE::True
            }
            Occurs { .. } => {
                self.unsupported(e, "操作の発生 `a[args]`");
                BoolE::True
            }
            _ => {
                self.unsupported(e, &describe(e));
                BoolE::True
            }
        }
    }

    fn quant(&mut self, e: &TExpr, quant: AQuant, decls: &[QuantDecl], body: &TExpr) -> BoolE {
        let q = match quant {
            AQuant::All => Q::All,
            AQuant::Some | AQuant::No => Q::Some,
            AQuant::One => Q::One,
            AQuant::Lone => Q::Lone,
            AQuant::Sum => {
                self.unsupported(e, "`sum`");
                return BoolE::True;
            }
        };
        // 変数ごとの入れ子にする。`disj` は「前の変数と違う」を足す
        let mut flat: Vec<(VarId, SetE, Vec<VarId>)> = Vec::new();
        for d in decls {
            if d.domain.sort.arity() != Some(1) {
                self.unsupported(e, "1 項でない定義域の量化子");
                return BoolE::True;
            }
            let dom = self.set(&d.domain);
            for (i, &v) in d.vars.iter().enumerate() {
                // `disj` は、同じ宣言の前の変数すべてと違う原子
                let prev: Vec<VarId> = if d.disj {
                    d.vars[..i].to_vec()
                } else {
                    Vec::new()
                };
                flat.push((v, dom.clone(), prev));
            }
        }
        if flat.len() > 1 && matches!(q, Q::One | Q::Lone) {
            self.unsupported(e, "変数が複数の `one`・`lone` の量化子");
            return BoolE::True;
        }
        for (v, dom, _) in &flat {
            // 定義域の式から型が分かるときはそれを、そうでなければ変数の型を使う
            let a = match dom {
                SetE::All(a) => Some(*a),
                _ => self.atoms_of_var(*v),
            };
            match a {
                Some(a) => self.binders.push(Binder::Quant(*v, a)),
                None => self.binders.push(Binder::Other(*v)),
            }
        }
        let mut b = self.boolean(body);
        for _ in &flat {
            self.binders.pop();
        }
        // 内側から包む。`disj`: all → `a != b implies …`、some → `a != b and …`
        for (v, dom, prev) in flat.into_iter().rev() {
            if !prev.is_empty() {
                let ne = BoolE::And(
                    prev.iter()
                        .map(|&p| BoolE::Cmp(Cmp::Neq, SetE::Var(v), SetE::Var(p)))
                        .collect(),
                );
                b = if q == Q::All {
                    BoolE::Implies(Box::new(ne), Box::new(b))
                } else {
                    BoolE::And(vec![ne, b])
                };
            }
            b = BoolE::Quant {
                q,
                var: v,
                dom,
                body: Box::new(b),
            };
        }
        if quant == AQuant::No {
            BoolE::Not(Box::new(b))
        } else {
            b
        }
    }

    fn past(&mut self, e: &TExpr, kind: PastK, a: &TExpr, b: Option<&TExpr>) -> BoolE {
        if self.mode != Mode::Monitor {
            self.unsupported(e, "過去の演算子（TypeScript の監視器だけが扱います）");
            return BoolE::True;
        }
        // 節が読む外側の変数を集める（`let`・述語の引数の変数は、値が任意の集合なので断る）
        let mut used: Vec<VarId> = Vec::new();
        let mut collect = |x: &TExpr| {
            x.walk(&mut |t| {
                if let TExprKind::Var(v) = &t.kind
                    && !used.contains(v)
                {
                    used.push(*v);
                }
            });
        };
        collect(a);
        if let Some(b) = b {
            collect(b);
        }
        let mut free: Vec<(VarId, usize)> = Vec::new();
        let mut bad = false;
        for b in &self.binders {
            match *b {
                Binder::Quant(v, t) if used.contains(&v) => free.push((v, t)),
                Binder::Other(v) if used.contains(&v) => bad = true,
                _ => {}
            }
        }
        if bad {
            self.unsupported(
                e,
                "過去の演算子の中で、`let`・述語の引数の変数を読むこと（量化子の変数だけ読めます）",
            );
            return BoolE::True;
        }
        let la = self.boolean(a);
        let lb = b.map(|x| self.boolean(x));
        let keys: Vec<VarId> = free.iter().map(|(v, _)| *v).collect();
        self.nodes.push(TNode {
            kind,
            a: la,
            b: lb,
            free,
        });
        BoolE::Temporal(self.nodes.len() - 1, keys)
    }
}

/// 式の種類の名前（診断に出す）。
fn describe(e: &TExpr) -> String {
    use TExprKind::*;
    match &e.kind {
        Closure(_) | ReflClosure(_) => "推移閉包（`^` `*`）".into(),
        Transpose(_) => "転置（`~`）".into(),
        Card(_) => "集合の濃度（`#`）".into(),
        Int(_) | IntSet | IntOp { .. } | SeqInts => "整数".into(),
        Str(_) | StringSet => "文字列".into(),
        Iden => "`iden`".into(),
        Product { .. } => "矢印（`->`）".into(),
        DomRestr(..) | RanRestr(..) => "`<:`・`:>`".into(),
        Override(..) => "`++`".into(),
        Comprehension { .. } => "集合の内包表記".into(),
        Field(_) => "裸のフィールド名（関係全体）".into(),
        Prime(_) => "フィールド参照以外への `'`".into(),
        Quant { .. } => "`sum`".into(),
        Compare { .. } => "整数の比較".into(),
        _ => "この形の式".into(),
    }
}
