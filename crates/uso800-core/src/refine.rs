//! 設計の詳細化（`refines`。Round 29。docs/spec/grammar.md 24 章）。
//!
//! 作り方: 仕様のファイルを構文解析し、`open` を展開したあと（型検査の前）に、`refines "抽象.uso" as A { … }` と
//! `check refinement for …` を、ふつうの宣言（`fun`・`pred`・`assert`・`check`）に書き下ろす。型検査・翻訳・求解・
//! 結果の組み立ては、書き下ろした結果だけを読む（新しい意味は足さない）。
//!
//! - 抽象の仕様は、別の遷移系として読む。抽象の `action`・`init`・`invariant` は具象の系には加わらず、
//!   責務（`INIT`・`GRD`・`SIM`・`INV`・`EN`）の式の材料としてだけ使う
//! - 抽象の `sig` のうち、具象に同じ名前の `sig` があるものは、同じ原子の集まりとして重ねる。
//!   ほかの抽象の名前（enum・値・述語・関数・マクロ・重ねない sig）には、別名の接頭辞（`A/Paid`）を付ける
//! - 抽象の `var` フィールドは、`map Sig.field[x] = 式` の式で決める（関数の写像）。書き下ろした
//!   `fun refine/map/Sig.field[x: Sig]` が、抽象の状態の値を返す。抽象の式の `x.field`・`x.field'` は、この関数の呼び出しに置き換える
//! - 責務は、具象の系の上の `always` の表明として書く（操作の発生 `c[o]` で、どの具象の操作が起きた 1 歩かを言う）
//!
//! 書き下ろした宣言の位置（`span`）は、`refines` の宣言の位置に寄せる（抽象のファイルの位置は、具象の本文では意味を持たない）。
//! 利用者が書いた式（`map` の式・`simulates` の引数）の位置は、そのまま残す。

use std::collections::{BTreeSet, HashMap, HashSet};

use uso800_syntax::ast::*;
use uso800_syntax::{Diagnostic, Span, codes};

use crate::model::FrameKind;
use crate::modules::{ModError, ModuleSource};

/// 書き下ろした宣言の名前の接頭辞。
pub const PREFIX: &str = "refine/";

/// 責務の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obligation {
    Init,
    Grd,
    Sim,
    Inv,
    En,
}

impl Obligation {
    pub fn as_str(self) -> &'static str {
        match self {
            Obligation::Init => "INIT",
            Obligation::Grd => "GRD",
            Obligation::Sim => "SIM",
            Obligation::Inv => "INV",
            Obligation::En => "EN",
        }
    }
}

/// 書き下ろした表明の名前から読み取った、責務の情報。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObligationInfo {
    pub obligation: Obligation,
    /// `GRD`・`SIM` の、具象の操作の名前。
    pub concrete_action: Option<String>,
    /// `GRD`・`SIM` の、抽象の操作の名前（別名つき。`A/pay`）。スタッターなら `None`。
    pub abstract_action: Option<String>,
    /// `INV` の、抽象の不変条件の呼び名（名前・何番目か・`Order.status` の型と多重度）。
    pub invariant: Option<String>,
}

/// 責務の表明の名前（`refine/GRD/capture@A.pay` など）を読む。
pub fn parse_obligation(name: &str) -> Option<ObligationInfo> {
    let rest = name.strip_prefix(PREFIX)?;
    let (kind, tail) = match rest.split_once('/') {
        Some((k, t)) => (k, Some(t)),
        None => (rest, None),
    };
    let info = |obligation| ObligationInfo {
        obligation,
        concrete_action: None,
        abstract_action: None,
        invariant: None,
    };
    match kind {
        "INIT" => Some(info(Obligation::Init)),
        "EN" => Some(info(Obligation::En)),
        "INV" => Some(ObligationInfo {
            invariant: tail.map(str::to_string),
            ..info(Obligation::Inv)
        }),
        "GRD" | "SIM" => {
            let (c, a) = tail?.split_once('@')?;
            Some(ObligationInfo {
                concrete_action: Some(c.to_string()),
                abstract_action: (a != "stutter").then(|| a.replacen('.', "/", 1)),
                ..info(if kind == "GRD" {
                    Obligation::Grd
                } else {
                    Obligation::Sim
                })
            })
        }
        _ => None,
    }
}

/// 写像の関数の名前の接頭辞（`refine/map/Order.status`）。
pub const MAP_PREFIX: &str = "refine/map/";

/// 写像の関数の名前から `(sig, フィールド)` を読む。
pub fn parse_map_fun(name: &str) -> Option<(&str, &str)> {
    name.strip_prefix(MAP_PREFIX)?.split_once('.')
}

/// 詳細化の宣言があるか（`open` の展開のあと、`expand` が要るか）。
pub fn has_refines(file: &File) -> bool {
    file.decls
        .iter()
        .any(|d| matches!(d.kind, DeclKind::Refines(_)) && !d.imported)
}

pub struct Expanded {
    pub file: File,
    pub diagnostics: Vec<Diagnostic>,
}

// ---- 式の組み立て ----

struct B {
    sp: Span,
}

impl B {
    fn e(&self, kind: ExprKind) -> Expr {
        Expr {
            kind,
            span: self.sp,
            paren: false,
        }
    }
    fn ident(&self, s: &str) -> Ident {
        Ident {
            text: s.to_string(),
            span: self.sp,
        }
    }
    fn name(&self, s: &str) -> Expr {
        self.e(ExprKind::Name(s.to_string()))
    }
    fn call(&self, name: &str, args: Vec<Expr>) -> Expr {
        if args.is_empty() {
            return self.name(name);
        }
        self.e(ExprKind::Call {
            name: self.ident(name),
            args,
        })
    }
    fn occurs(&self, name: &str, args: Vec<Expr>) -> Expr {
        self.e(ExprKind::Call {
            name: self.ident(name),
            args,
        })
    }
    fn bin(&self, op: BinOp, l: Expr, r: Expr) -> Expr {
        self.e(ExprKind::Binary {
            op,
            lhs: Box::new(l),
            rhs: Box::new(r),
        })
    }
    fn truth(&self) -> Expr {
        self.bin(BinOp::Eq, self.e(ExprKind::Univ), self.e(ExprKind::Univ))
    }
    fn and_all(&self, mut xs: Vec<Expr>) -> Expr {
        if xs.is_empty() {
            return self.truth();
        }
        let first = xs.remove(0);
        xs.into_iter()
            .fold(first, |acc, x| self.bin(BinOp::And, acc, x))
    }
    fn or_all(&self, mut xs: Vec<Expr>) -> Expr {
        let first = xs.remove(0);
        xs.into_iter()
            .fold(first, |acc, x| self.bin(BinOp::Or, acc, x))
    }
    fn union_all(&self, mut xs: Vec<Expr>) -> Expr {
        let first = xs.remove(0);
        xs.into_iter()
            .fold(first, |acc, x| self.bin(BinOp::Union, acc, x))
    }
    fn prime(&self, x: Expr) -> Expr {
        self.e(ExprKind::Prime(Box::new(x)))
    }
    fn always(&self, x: Expr) -> Expr {
        self.e(ExprKind::Unary {
            op: UnOp::Always,
            expr: Box::new(x),
        })
    }
    fn vd(&self, name: &str, ty: Expr) -> VarDecl {
        VarDecl {
            disj: false,
            names: vec![self.ident(name)],
            mult: None,
            seq: false,
            ty,
            span: self.sp,
        }
    }
    fn quant(&self, q: Quant, decls: Vec<VarDecl>, body: Expr) -> Expr {
        self.e(ExprKind::Quant {
            quant: q,
            decls,
            body: Box::new(body),
        })
    }
    fn block(&self, exprs: Vec<Expr>) -> Block {
        Block {
            exprs,
            span: self.sp,
        }
    }
    fn decl(&self, kind: DeclKind) -> Decl {
        Decl {
            kind,
            span: self.sp,
            private: false,
            imported: true,
        }
    }
    fn pred(&self, name: &str, params: Vec<VarDecl>, body: Vec<Expr>) -> Decl {
        let body = if body.is_empty() {
            vec![self.truth()]
        } else {
            body
        };
        self.decl(DeclKind::Pred(PredDecl {
            name: self.ident(name),
            params,
            body: self.block(body),
        }))
    }
    fn assert(&self, name: &str, body: Vec<Expr>) -> Decl {
        self.decl(DeclKind::Assert {
            name: self.ident(name),
            body: self.block(body),
        })
    }
}

// ---- 写像 ----

#[derive(Clone)]
struct MapEntry {
    sig: String,
    field: String,
    /// `refine/map/Sig.field`
    fun: String,
    /// 抽象のフィールドの型（値の範囲。名前は書き換え済み）。
    range: Expr,
    mult: DeclMult,
}

type Maps = HashMap<String, Vec<MapEntry>>;

// ---- 抽象の式の書き換え ----

struct Rw<'a> {
    b: &'a B,
    ren: &'a HashMap<String, String>,
    maps: &'a Maps,
    actions: &'a HashSet<String>,
    /// 局所変数（名前と、1 つの原子か）。
    locals: Vec<Vec<(String, bool)>>,
    counter: usize,
    diags: Vec<Diagnostic>,
}

impl<'a> Rw<'a> {
    fn new(
        b: &'a B,
        ren: &'a HashMap<String, String>,
        maps: &'a Maps,
        actions: &'a HashSet<String>,
    ) -> Rw<'a> {
        Rw {
            b,
            ren,
            maps,
            actions,
            locals: Vec::new(),
            counter: 0,
            diags: Vec::new(),
        }
    }

    fn local(&self, n: &str) -> Option<bool> {
        self.locals
            .iter()
            .rev()
            .find_map(|s| s.iter().rev().find(|(x, _)| x == n).map(|(_, one)| *one))
    }

    fn occurrence_error(&mut self, name: &str) {
        self.diags.push(Diagnostic::error(
            codes::REFINES_UNSUPPORTED,
            self.b.sp,
            format!(
                "抽象の `invariant`・述語・関数に、抽象の操作の発生 `{name}[...]` は使えません（抽象の操作は具象の系に加わらないので、発生を読めません）"
            ),
            format!(
                "an occurrence of the abstract action `{name}[...]` cannot be used in the abstract spec's invariants, predicates or functions (abstract actions are not part of the concrete system)"
            ),
        ));
    }

    fn fresh(&mut self, base: &str) -> String {
        self.counter += 1;
        format!("${base}{}", self.counter)
    }

    fn vd(&mut self, vd: &VarDecl) -> VarDecl {
        VarDecl {
            disj: vd.disj,
            names: vd.names.iter().map(|n| self.b.ident(&n.text)).collect(),
            mult: vd.mult,
            seq: vd.seq,
            ty: self.rw(&vd.ty),
            span: self.b.sp,
        }
    }

    /// 宣言の並びを書き換え、名前を（順に）束縛する。
    fn bind_decls(&mut self, decls: &[VarDecl]) -> Vec<VarDecl> {
        let mut out = Vec::new();
        for d in decls {
            let nd = self.vd(d);
            let one = matches!(d.mult, None | Some(DeclMult::One)) && !d.seq;
            if let Some(top) = self.locals.last_mut() {
                for n in &d.names {
                    top.push((n.text.clone(), one));
                }
            }
            out.push(nd);
        }
        out
    }

    fn map_call(&self, en: &MapEntry, arg: Expr, primed: bool) -> Expr {
        let c = self.b.call(&en.fun, vec![arg]);
        if primed { self.b.prime(c) } else { c }
    }

    /// `base.field`（`primed` なら `base.field'`）を、写像の関数で書き換える。
    fn field_via(&mut self, base: Expr, en: &MapEntry, primed: bool) -> Expr {
        let simple = match &base.kind {
            ExprKind::Name(n) => self.local(n) == Some(true),
            ExprKind::Atom(_) => true,
            _ => false,
        };
        if simple {
            return self.map_call(en, base, primed);
        }
        let o = self.fresh("o");
        let y = self.fresh("y");
        let inner = self.b.bin(
            BinOp::And,
            self.b.bin(BinOp::In, self.b.name(&o), base),
            self.b.bin(
                BinOp::In,
                self.b.name(&y),
                self.map_call(en, self.b.name(&o), primed),
            ),
        );
        let body = self.b.quant(
            Quant::Some,
            vec![self.b.vd(&o, self.b.name(&en.sig))],
            inner,
        );
        self.b.e(ExprKind::Comprehension {
            decls: vec![self.b.vd(&y, en.range.clone())],
            body: Box::new(body),
        })
    }

    /// 裸のフィールド名 `f`（関係全体）を、`{o: S, y: R | y in map[o]}` に書き換える。
    fn bare_field(&mut self, en: &MapEntry) -> Expr {
        let o = self.fresh("o");
        let y = self.fresh("y");
        let body = self.b.bin(
            BinOp::In,
            self.b.name(&y),
            self.map_call(en, self.b.name(&o), false),
        );
        self.b.e(ExprKind::Comprehension {
            decls: vec![
                self.b.vd(&o, self.b.name(&en.sig)),
                self.b.vd(&y, en.range.clone()),
            ],
            body: Box::new(body),
        })
    }

    fn rw(&mut self, e: &Expr) -> Expr {
        let b = self.b;
        let k = match &e.kind {
            ExprKind::Name(n) => {
                if self.local(n).is_some() {
                    ExprKind::Name(n.clone())
                } else if let Some(r) = self.ren.get(n) {
                    ExprKind::Name(r.clone())
                } else if let Some(entries) = self.maps.get(n) {
                    let parts: Vec<Expr> = entries.iter().map(|en| self.bare_field(en)).collect();
                    return b.union_all(parts);
                } else {
                    if self.actions.contains(n) {
                        // 引数のない操作の発生（`go`）
                        self.occurrence_error(n);
                    }
                    ExprKind::Name(n.clone())
                }
            }
            ExprKind::Int(_)
            | ExprKind::Str(_)
            | ExprKind::Atom(_)
            | ExprKind::Univ
            | ExprKind::None
            | ExprKind::Iden => e.kind.clone(),
            ExprKind::Field {
                base,
                field,
                primed,
            } => {
                let nb = self.rw(base);
                if let Some(entries) = self.maps.get(&field.text) {
                    let parts: Vec<Expr> = entries
                        .iter()
                        .map(|en| self.field_via(nb.clone(), en, *primed))
                        .collect();
                    return b.union_all(parts);
                }
                ExprKind::Field {
                    base: Box::new(nb),
                    field: b.ident(&field.text),
                    primed: *primed,
                }
            }
            ExprKind::Prime(x) => ExprKind::Prime(Box::new(self.rw(x))),
            ExprKind::Call { name, args } => {
                let args: Vec<Expr> = args.iter().map(|a| self.rw(a)).collect();
                let n = if let Some(r) = self.ren.get(&name.text) {
                    r.clone()
                } else {
                    if self.actions.contains(&name.text) && self.local(&name.text).is_none() {
                        self.occurrence_error(&name.text);
                    }
                    name.text.clone()
                };
                ExprKind::Call {
                    name: b.ident(&n),
                    args,
                }
            }
            ExprKind::Unary { op, expr } => ExprKind::Unary {
                op: *op,
                expr: Box::new(self.rw(expr)),
            },
            ExprKind::Mult { mult, expr } => ExprKind::Mult {
                mult: *mult,
                expr: Box::new(self.rw(expr)),
            },
            ExprKind::Binary { op, lhs, rhs } => ExprKind::Binary {
                op: *op,
                lhs: Box::new(self.rw(lhs)),
                rhs: Box::new(self.rw(rhs)),
            },
            ExprKind::Arrow {
                lhs,
                lhs_mult,
                rhs_mult,
                rhs,
            } => ExprKind::Arrow {
                lhs: Box::new(self.rw(lhs)),
                lhs_mult: *lhs_mult,
                rhs_mult: *rhs_mult,
                rhs: Box::new(self.rw(rhs)),
            },
            ExprKind::IfElse { cond, then, else_ } => ExprKind::IfElse {
                cond: Box::new(self.rw(cond)),
                then: Box::new(self.rw(then)),
                else_: Box::new(self.rw(else_)),
            },
            ExprKind::Quant { quant, decls, body } => {
                self.locals.push(Vec::new());
                let decls = self.bind_decls(decls);
                let body = self.rw(body);
                self.locals.pop();
                ExprKind::Quant {
                    quant: *quant,
                    decls,
                    body: Box::new(body),
                }
            }
            ExprKind::Comprehension { decls, body } => {
                self.locals.push(Vec::new());
                let decls = self.bind_decls(decls);
                let body = self.rw(body);
                self.locals.pop();
                ExprKind::Comprehension {
                    decls,
                    body: Box::new(body),
                }
            }
            ExprKind::Let { bindings, body } => {
                self.locals.push(Vec::new());
                let mut bs = Vec::new();
                for lb in bindings {
                    let v = self.rw(&lb.value);
                    if let Some(top) = self.locals.last_mut() {
                        top.push((lb.name.text.clone(), false));
                    }
                    bs.push(LetBinding {
                        name: b.ident(&lb.name.text),
                        value: v,
                    });
                }
                let body = self.rw(body);
                self.locals.pop();
                ExprKind::Let {
                    bindings: bs,
                    body: Box::new(body),
                }
            }
            ExprKind::Block(xs) => ExprKind::Block(xs.iter().map(|x| self.rw(x)).collect()),
        };
        Expr {
            kind: k,
            span: b.sp,
            paren: e.paren,
        }
    }

    fn block(&mut self, blk: &Block) -> Vec<Expr> {
        blk.exprs.iter().map(|x| self.rw(x)).collect()
    }
}

// ---- 「いまの状態だけ」の判定（AST。ガードの切り出しに使う） ----

struct Purity<'a> {
    callees: HashMap<&'a str, &'a [Expr]>,
    macros: HashMap<&'a str, &'a Expr>,
    actions: HashSet<&'a str>,
}

impl<'a> Purity<'a> {
    fn new(decls: &'a [Decl]) -> Purity<'a> {
        let mut callees: HashMap<&str, &[Expr]> = HashMap::new();
        let mut macros = HashMap::new();
        let mut actions = HashSet::new();
        for d in decls {
            match &d.kind {
                DeclKind::Pred(p) => {
                    callees.insert(&p.name.text, &p.body.exprs);
                }
                DeclKind::Fun(f) => {
                    callees.insert(&f.name.text, &f.body.exprs);
                }
                DeclKind::Macro(m) => {
                    macros.insert(m.name.text.as_str(), &m.body);
                }
                DeclKind::Action(a) => {
                    actions.insert(a.name.text.as_str());
                }
                _ => {}
            }
        }
        Purity {
            callees,
            macros,
            actions,
        }
    }

    fn current_only(&self, e: &Expr, seen: &mut HashSet<String>) -> bool {
        match &e.kind {
            ExprKind::Prime(_) => false,
            ExprKind::Field { primed: true, .. } => false,
            ExprKind::Unary { op, expr } => {
                !matches!(
                    op,
                    UnOp::Always
                        | UnOp::Eventually
                        | UnOp::After
                        | UnOp::Before
                        | UnOp::Once
                        | UnOp::Historically
                ) && self.current_only(expr, seen)
            }
            ExprKind::Binary { op, lhs, rhs } => {
                !matches!(
                    op,
                    BinOp::Until | BinOp::Releases | BinOp::Since | BinOp::Triggered | BinOp::Seq
                ) && self.current_only(lhs, seen)
                    && self.current_only(rhs, seen)
            }
            ExprKind::Call { name, args } => {
                if self.actions.contains(name.text.as_str()) {
                    return false;
                }
                if !args.iter().all(|a| self.current_only(a, seen)) {
                    return false;
                }
                self.callee_ok(&name.text, seen)
            }
            ExprKind::Name(n) => {
                if self.actions.contains(n.as_str()) {
                    return false;
                }
                self.callee_ok(n, seen)
            }
            ExprKind::Field { base, .. } => self.current_only(base, seen),
            ExprKind::Mult { expr, .. } => self.current_only(expr, seen),
            ExprKind::Arrow { lhs, rhs, .. } => {
                self.current_only(lhs, seen) && self.current_only(rhs, seen)
            }
            ExprKind::IfElse { cond, then, else_ } => {
                self.current_only(cond, seen)
                    && self.current_only(then, seen)
                    && self.current_only(else_, seen)
            }
            ExprKind::Quant { decls, body, .. } | ExprKind::Comprehension { decls, body } => {
                decls.iter().all(|d| self.current_only(&d.ty, seen))
                    && self.current_only(body, seen)
            }
            ExprKind::Let { bindings, body } => {
                bindings.iter().all(|b| self.current_only(&b.value, seen))
                    && self.current_only(body, seen)
            }
            ExprKind::Block(xs) => xs.iter().all(|x| self.current_only(x, seen)),
            ExprKind::Int(_)
            | ExprKind::Str(_)
            | ExprKind::Atom(_)
            | ExprKind::Univ
            | ExprKind::None
            | ExprKind::Iden => true,
        }
    }

    fn callee_ok(&self, name: &str, seen: &mut HashSet<String>) -> bool {
        if !seen.insert(name.to_string()) {
            return true;
        }
        let ok = if let Some(body) = self.callees.get(name) {
            body.iter().all(|x| self.current_only(x, seen))
        } else if let Some(body) = self.macros.get(name) {
            self.current_only(body, seen)
        } else {
            true
        };
        seen.remove(name);
        ok
    }

    /// 操作の本体の連言のうち、ガード（いまの状態だけを見るもの）。
    fn guard<'e>(&self, body: &'e Block) -> Vec<&'e Expr> {
        body.exprs
            .iter()
            .filter(|x| self.current_only(x, &mut HashSet::new()))
            .collect()
    }
}

// ---- 展開 ----

fn bad_path(path: &str) -> bool {
    path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
}

fn err(sp: Span, code: &'static str, ja: String, en: String) -> Diagnostic {
    Diagnostic::error(code, sp, ja, en)
}

struct AbsSig<'a> {
    name: String,
    decl: &'a SigDecl,
}

/// 具象の操作 1 つの情報。
struct ConcAction<'a> {
    decl: &'a ActionDecl,
    /// 引数の名前（平らに並べたもの）。
    params: Vec<String>,
}

fn flat_names(params: &[VarDecl]) -> Vec<String> {
    params
        .iter()
        .flat_map(|v| v.names.iter().map(|n| n.text.clone()))
        .collect()
}

/// `file`（`open` を展開したもの）の `refines` と `check refinement` を、ふつうの宣言に書き下ろす。
pub fn expand(file: &File, file_name: &str, src: &dyn ModuleSource) -> Expanded {
    let mut diags: Vec<Diagnostic> = Vec::new();
    let refs: Vec<(usize, &Decl, &RefinesDecl)> = file
        .decls
        .iter()
        .enumerate()
        .filter(|(_, d)| !d.imported)
        .filter_map(|(i, d)| match &d.kind {
            DeclKind::Refines(r) => Some((i, d, r)),
            _ => None,
        })
        .collect();
    let Some(&(_, rdecl, r)) = refs.first() else {
        return Expanded {
            file: file.clone(),
            diagnostics: diags,
        };
    };
    let fail = |diags: Vec<Diagnostic>| Expanded {
        file: file.clone(),
        diagnostics: diags,
    };
    let sp = rdecl.span;
    let b = B { sp };
    if refs.len() > 1 {
        diags.push(err(
            refs[1].1.span,
            codes::REFINES_DECL,
            "`refines` は 1 つのファイルに 1 つだけ書けます".to_string(),
            "only one `refines` is allowed per file".to_string(),
        ));
        return fail(diags);
    }
    let alias = r.alias.text.clone();
    // 別名が、開いたモジュールの別名とぶつからないこと
    let taken = file.decls.iter().any(|d| match &d.kind {
        DeclKind::Open(o) => {
            o.alias.as_ref().map_or_else(
                || o.path.text.rsplit('/').next().unwrap_or(""),
                |a| a.text.as_str(),
            ) == alias
        }
        _ => false,
    });
    if taken || alias.contains('/') {
        diags.push(err(
            r.alias.span,
            codes::REFINES_DECL,
            format!("別名「{alias}」は、`open` の別名とぶつかるか、`/` を含んでいます。別の別名にしてください"),
            format!("the alias `{alias}` clashes with an `open` alias or contains `/`"),
        ));
        return fail(diags);
    }

    // 1. 抽象の仕様を読む
    let Some((abs_file, abs_text, abs_name)) = load_abstract(file_name, r, sp, src, &mut diags)
    else {
        return fail(diags);
    };
    let (am, adiags) = crate::typeck::check(&abs_file, &abs_text);
    let abs_errs: Vec<&Diagnostic> = adiags.iter().filter(|d| d.is_error()).collect();
    if let Some(d0) = abs_errs.first() {
        let (line, _) = uso800_syntax::LineIndex::new(&abs_text).position(d0.span.start);
        diags.push(err(
            r.path_span,
            codes::REFINES_DECL,
            format!(
                "抽象の仕様 {abs_name} に型の誤りがあります（{abs_name}:{line}: {}）",
                d0.message
            ),
            format!(
                "the abstract spec {abs_name} has a type error ({abs_name}:{line}: {})",
                d0.message_en
            ),
        ));
        return fail(diags);
    }

    // 2. 抽象の宣言を集める
    let mut asigs: Vec<AbsSig> = Vec::new();
    let mut aenums: Vec<&EnumDecl> = Vec::new();
    let mut aactions: Vec<&ActionDecl> = Vec::new();
    let mut ren: HashMap<String, String> = HashMap::new();
    let conc_sigs: HashMap<String, HashSet<String>> = {
        let mut m: HashMap<String, HashSet<String>> = HashMap::new();
        for d in &file.decls {
            if let DeclKind::Sig(sd) = &d.kind {
                for n in &sd.names {
                    let fs = m.entry(n.text.clone()).or_default();
                    for f in &sd.fields {
                        for fname in &f.names {
                            fs.insert(fname.text.clone());
                        }
                    }
                }
            }
        }
        m
    };
    let prefixed = |n: &str| format!("{alias}/{n}");
    for d in &abs_file.decls {
        match &d.kind {
            DeclKind::Sig(sd) => {
                if sd.is_var {
                    diags.push(unsupported(
                        sp,
                        "抽象の `var sig`（時間で変わる原子の集まり）は、まだ詳細化できません",
                        "an abstract `var sig` is not supported by `refines` yet",
                    ));
                }
                for n in &sd.names {
                    asigs.push(AbsSig {
                        name: n.text.clone(),
                        decl: sd,
                    });
                    if !conc_sigs.contains_key(&n.text) {
                        ren.insert(n.text.clone(), prefixed(&n.text));
                    }
                }
            }
            DeclKind::Enum(ed) => {
                aenums.push(ed);
                ren.insert(ed.name.text.clone(), prefixed(&ed.name.text));
                for v in &ed.variants {
                    ren.insert(v.text.clone(), prefixed(&v.text));
                }
            }
            DeclKind::Pred(p) => {
                ren.insert(p.name.text.clone(), prefixed(&p.name.text));
            }
            DeclKind::Fun(f) => {
                ren.insert(f.name.text.clone(), prefixed(&f.name.text));
            }
            DeclKind::Macro(m) => {
                ren.insert(m.name.text.clone(), prefixed(&m.name.text));
            }
            DeclKind::Action(a) => aactions.push(a),
            _ => {}
        }
    }
    if !diags.is_empty() {
        return fail(diags);
    }
    let identified = |n: &str| conc_sigs.contains_key(n);

    // 3. 写像を集める
    let mut map_items: HashMap<(String, String), &RefineMap> = HashMap::new();
    for it in &r.items {
        if let RefineItem::Map(m) = it {
            let key = (m.sig.text.clone(), m.field.text.clone());
            if map_items.insert(key.clone(), m).is_some() {
                diags.push(err(
                    m.span,
                    codes::REFINES_MAP,
                    format!("`map {}.{}` が 2 回書かれています", key.0, key.1),
                    format!("`map {}.{}` is written twice", key.0, key.1),
                ));
            }
        }
    }
    let mut maps: Maps = HashMap::new();
    let mut map_decls: Vec<Decl> = Vec::new();
    // 抽象のフィールド名がどの sig にあるか
    let mut field_owners: HashMap<String, Vec<String>> = HashMap::new();
    for s in &asigs {
        for f in &s.decl.fields {
            for n in &f.names {
                field_owners
                    .entry(n.text.clone())
                    .or_default()
                    .push(s.name.clone());
            }
        }
    }
    let mut used_maps: HashSet<(String, String)> = HashSet::new();
    // 型（フィールドの範囲）を書き換えるための、写像なしの書き換え器
    let empty_maps: Maps = HashMap::new();
    let no_actions: HashSet<String> = HashSet::new();
    for s in &asigs {
        if !identified(&s.name) {
            continue;
        }
        for f in &s.decl.fields {
            for n in &f.names {
                let key = (s.name.clone(), n.text.clone());
                let var = f.is_var || s.decl.is_var;
                let m = map_items.get(&key).copied();
                if m.is_none() {
                    if var {
                        diags.push(err(
                            sp,
                            codes::REFINES_MAP,
                            format!(
                                "抽象の `var` フィールド `{}.{}` に `map` がありません（`map {}.{}[x] = 具象の式` と書いてください）",
                                s.name, n.text, s.name, n.text
                            ),
                            format!(
                                "the abstract `var` field `{}.{}` has no `map` (write `map {}.{}[x] = <concrete expr>`)",
                                s.name, n.text, s.name, n.text
                            ),
                        ));
                    } else if !conc_sigs
                        .get(&s.name)
                        .is_some_and(|fs| fs.contains(&n.text))
                    {
                        diags.push(err(
                            sp,
                            codes::REFINES_MAP,
                            format!(
                                "抽象の静的なフィールド `{}.{}` に対応するものがありません（具象の `{}` に同じ名前のフィールドを書くか、`map {}.{}[x] = …` と書いてください）",
                                s.name, n.text, s.name, s.name, n.text
                            ),
                            format!(
                                "the abstract static field `{}.{}` has no counterpart (declare a field of the same name in the concrete `{}`, or write `map {}.{}[x] = …`)",
                                s.name, n.text, s.name, s.name, n.text
                            ),
                        ));
                    }
                    continue;
                }
                let m = m.unwrap();
                used_maps.insert(key.clone());
                if f.seq || matches!(f.ty.kind, ExprKind::Arrow { .. }) {
                    diags.push(unsupported(
                        m.span,
                        "`map` できるのは、値の列が 1 つのフィールド（`f: one T`・`lone T`・`some T`・`set T`）だけです（矢印の型・`seq` は未対応）",
                        "only fields with a single value column (`f: one/lone/some/set T`) can be mapped (arrow types and `seq` are not supported)",
                    ));
                    continue;
                }
                let mut rw0 = Rw::new(&b, &ren, &empty_maps, &no_actions);
                let range = rw0.rw(&f.ty);
                diags.append(&mut rw0.diags);
                let fun = format!("{MAP_PREFIX}{}.{}", s.name, n.text);
                let binder = m
                    .binder
                    .as_ref()
                    .map_or_else(|| "this".to_string(), |x| x.text.clone());
                let en = MapEntry {
                    sig: s.name.clone(),
                    field: n.text.clone(),
                    fun: fun.clone(),
                    range: range.clone(),
                    mult: f.mult.unwrap_or(DeclMult::One),
                };
                maps.entry(n.text.clone()).or_default().push(en);
                map_decls.push(b.decl(DeclKind::Fun(FunDecl {
                    name: b.ident(&fun),
                    params: vec![VarDecl {
                        disj: false,
                        names: vec![Ident {
                            text: binder,
                            span: m.span,
                        }],
                        mult: None,
                        seq: false,
                        ty: b.name(&s.name),
                        span: m.span,
                    }],
                    ret_mult: Some(DeclMult::Set),
                    ret_seq: false,
                    ret: range,
                    body: Block {
                        exprs: vec![m.value.clone()],
                        span: m.span,
                    },
                })));
            }
        }
    }
    for (key, m) in &map_items {
        if !used_maps.contains(key) {
            let known = asigs.iter().any(|s| {
                s.name == key.0
                    && s.decl
                        .fields
                        .iter()
                        .any(|f| f.names.iter().any(|n| n.text == key.1))
            });
            if !known {
                diags.push(err(
                    m.span,
                    codes::REFINES_MAP,
                    format!(
                        "`map {}.{}`: 抽象の仕様に、そのような sig のフィールドがありません",
                        key.0, key.1
                    ),
                    format!(
                        "`map {}.{}`: the abstract spec has no such field",
                        key.0, key.1
                    ),
                ));
            } else if !identified(&key.0) {
                diags.push(err(
                    m.span,
                    codes::REFINES_MAP,
                    format!(
                        "`map {}.{}`: 具象に同じ名前の sig `{}` がないので、写せません（抽象の `var` フィールドを持つ sig は、具象にも同じ名前で書いてください）",
                        key.0, key.1, key.0
                    ),
                    format!(
                        "`map {}.{}`: the concrete spec has no sig named `{}`",
                        key.0, key.1, key.0
                    ),
                ));
            }
        }
    }
    // 写像のあるフィールド名が、写像のない別のフィールドと同じ名前だと、書き換えを決められない
    for (fname, entries) in &maps {
        let owners = field_owners.get(fname).cloned().unwrap_or_default();
        let mapped: BTreeSet<&str> = entries.iter().map(|e| e.sig.as_str()).collect();
        if owners.iter().any(|o| !mapped.contains(o.as_str())) {
            diags.push(unsupported(
                sp,
                &format!("抽象のフィールド名 `{fname}` が、`map` のないフィールドとも重なっています（名前を変えてください）"),
                &format!("the abstract field name `{fname}` is also used by a field without a `map` (rename one of them)"),
            ));
        }
    }
    // 抽象の重ねない sig の `var` フィールド
    for s in &asigs {
        if identified(&s.name) {
            continue;
        }
        if s.decl.fields.iter().any(|f| f.is_var) {
            diags.push(unsupported(
                sp,
                &format!(
                    "抽象の sig `{}` は具象にないので重ねられず、その `var` フィールドは詳細化できません（具象にも同じ名前の sig を書いてください）",
                    s.name
                ),
                &format!("the abstract sig `{}` has no concrete counterpart, so its `var` fields cannot be refined (declare a sig of the same name in the concrete spec)", s.name),
            ));
        }
    }
    if diags.iter().any(Diagnostic::is_error) {
        return fail(diags);
    }

    // 4. 具象の操作と、対応
    let conc_actions: Vec<ConcAction> = file
        .decls
        .iter()
        .filter_map(|d| match &d.kind {
            DeclKind::Action(a) => Some(ConcAction {
                decl: a,
                params: flat_names(&a.params),
            }),
            _ => None,
        })
        .collect();
    let mut ritems: HashMap<String, &RefineAction> = HashMap::new();
    for it in &r.items {
        if let RefineItem::Action(a) = it {
            if !conc_actions.iter().any(|c| c.decl.name.text == a.name.text) {
                diags.push(err(
                    a.name.span,
                    codes::REFINES_ACTION,
                    format!("具象の仕様に、操作「{}」がありません", a.name.text),
                    format!("the concrete spec has no action `{}`", a.name.text),
                ));
            } else if ritems.insert(a.name.text.clone(), a).is_some() {
                diags.push(err(
                    a.name.span,
                    codes::REFINES_ACTION,
                    format!("操作「{}」の対応が 2 回書かれています", a.name.text),
                    format!("the action `{}` is mapped twice", a.name.text),
                ));
            }
        }
    }
    for c in &conc_actions {
        if !ritems.contains_key(&c.decl.name.text) {
            diags.push(err(
                sp,
                codes::REFINES_ACTION,
                format!(
                    "具象の操作「{}」に、`simulates` か `stutters` がありません（黙って stuttering 扱いにはしません）",
                    c.decl.name.text
                ),
                format!(
                    "the concrete action `{}` has neither `simulates` nor `stutters` (it is not silently treated as a stutter)",
                    c.decl.name.text
                ),
            ));
        }
    }
    let abs_action = |n: &str| aactions.iter().find(|a| a.name.text == n).copied();
    let mut simulated: HashSet<String> = HashSet::new();
    for c in &conc_actions {
        let Some(item) = ritems.get(&c.decl.name.text) else {
            continue;
        };
        if item.params.len() != c.params.len() {
            diags.push(err(
                item.name.span,
                codes::REFINES_ACTION,
                format!(
                    "操作「{}」の引数の数が合いません（具象の宣言は {} 個、ここは {} 個）",
                    c.decl.name.text,
                    c.params.len(),
                    item.params.len()
                ),
                format!(
                    "the number of parameters of `{}` differs (declared {}, here {})",
                    c.decl.name.text,
                    c.params.len(),
                    item.params.len()
                ),
            ));
        }
        if let RefineActionKind::Simulates {
            alias: al,
            action,
            args,
        } = &item.kind
        {
            if al.text != alias {
                diags.push(err(
                    al.span,
                    codes::REFINES_ACTION,
                    format!(
                        "別名「{}」は `refines` の別名「{alias}」と違います",
                        al.text
                    ),
                    format!(
                        "the alias `{}` differs from the `refines` alias `{alias}`",
                        al.text
                    ),
                ));
                continue;
            }
            let Some(aa) = abs_action(&action.text) else {
                let names: Vec<&str> = aactions.iter().map(|a| a.name.text.as_str()).collect();
                diags.push(err(
                    action.span,
                    codes::REFINES_ACTION,
                    format!(
                        "抽象の仕様に、操作「{}」がありません（ある操作: {}）",
                        action.text,
                        names.join("・")
                    ),
                    format!(
                        "the abstract spec has no action `{}` (available: {})",
                        action.text,
                        names.join(", ")
                    ),
                ));
                continue;
            };
            simulated.insert(action.text.clone());
            let n = flat_names(&aa.params).len();
            if args.len() != n {
                diags.push(err(
                    item.span,
                    codes::REFINES_ACTION,
                    format!(
                        "抽象の操作「{}」の引数は {n} 個ですが、{} 個書かれています",
                        action.text,
                        args.len()
                    ),
                    format!(
                        "the abstract action `{}` takes {n} argument(s), {} given",
                        action.text,
                        args.len()
                    ),
                ));
            }
        }
    }
    if diags.iter().any(Diagnostic::is_error) {
        return fail(diags);
    }
    for a in &aactions {
        if !simulated.contains(&a.name.text) {
            diags.push(Diagnostic::warning(
                codes::REFINES_UNUSED_ACTION,
                sp,
                format!(
                    "抽象の操作「{}」は、どの具象の操作にも `simulates` されていません（`EN` の責務で、起こせる状態があれば具象も何かを起こせるかは調べます）",
                    a.name.text
                ),
                format!(
                    "the abstract action `{}` is not simulated by any concrete action (the `EN` obligation still checks that the concrete system can move whenever it could)",
                    a.name.text
                ),
            ));
        }
    }

    // 5. 書き下ろす
    let action_names: HashSet<String> = aactions.iter().map(|a| a.name.text.clone()).collect();
    let mut out: Vec<Decl> = Vec::new();
    // 5.1 抽象の sig・enum・述語・関数・マクロ
    {
        let mut rw = Rw::new(&b, &ren, &maps, &action_names);
        for d in &abs_file.decls {
            match &d.kind {
                DeclKind::Sig(sd) => {
                    if sd.names.iter().all(|n| identified(&n.text)) {
                        continue;
                    }
                    let mut nsd = sd.clone();
                    nsd.names = sd
                        .names
                        .iter()
                        .map(|n| b.ident(ren.get(&n.text).map_or(&n.text, |x| x)))
                        .collect();
                    if let Some(p) = &mut nsd.parent {
                        p.name = b.ident(ren.get(&p.name.text).map_or(&p.name.text, |x| x));
                        for m in &mut p.more {
                            *m = b.ident(ren.get(&m.text).map_or(&m.text, |x| x));
                        }
                    }
                    nsd.fields = sd
                        .fields
                        .iter()
                        .map(|f| Field {
                            is_var: f.is_var,
                            disj: f.disj,
                            names: f.names.iter().map(|n| b.ident(&n.text)).collect(),
                            ty_disj: f.ty_disj,
                            mult: f.mult,
                            seq: f.seq,
                            ty: rw.rw(&f.ty),
                            span: sp,
                        })
                        .collect();
                    out.push(b.decl(DeclKind::Sig(nsd)));
                }
                DeclKind::Enum(ed) => {
                    out.push(b.decl(DeclKind::Enum(EnumDecl {
                        name: b.ident(&ren[&ed.name.text]),
                        variants: ed.variants.iter().map(|v| b.ident(&ren[&v.text])).collect(),
                    })));
                }
                DeclKind::Pred(p) => {
                    rw.locals.push(Vec::new());
                    let params = rw.bind_decls(&p.params);
                    let body = rw.block(&p.body);
                    rw.locals.pop();
                    out.push(b.decl(DeclKind::Pred(PredDecl {
                        name: b.ident(&ren[&p.name.text]),
                        params,
                        body: b.block(body),
                    })));
                }
                DeclKind::Fun(f) => {
                    rw.locals.push(Vec::new());
                    let params = rw.bind_decls(&f.params);
                    let ret = rw.rw(&f.ret);
                    let body = rw.block(&f.body);
                    rw.locals.pop();
                    out.push(b.decl(DeclKind::Fun(FunDecl {
                        name: b.ident(&ren[&f.name.text]),
                        params,
                        ret_mult: f.ret_mult,
                        ret_seq: f.ret_seq,
                        ret,
                        body: b.block(body),
                    })));
                }
                DeclKind::Macro(m) => {
                    rw.locals
                        .push(m.params.iter().map(|p| (p.text.clone(), false)).collect());
                    let body = rw.rw(&m.body);
                    rw.locals.pop();
                    out.push(b.decl(DeclKind::Macro(MacroDecl {
                        name: b.ident(&ren[&m.name.text]),
                        params: m.params.iter().map(|p| b.ident(&p.text)).collect(),
                        body,
                    })));
                }
                _ => {}
            }
        }
        diags.append(&mut rw.diags);
    }
    out.extend(map_decls);

    // 5.2 抽象の操作 → 述語（本体＋フレーム、ガード）
    let mut all_maps_flat: Vec<MapEntry> = maps.values().flatten().cloned().collect();
    all_maps_flat.sort_by(|a, c| a.fun.cmp(&c.fun));
    let abs_purity = Purity::new(&abs_file.decls);
    let step_name = |a: &str| format!("{alias}/{a}");
    let guard_name = |a: &str| format!("{alias}/{a}$guard");
    {
        let mut rw = Rw::new(&b, &ren, &maps, &action_names);
        for a in &aactions {
            let pnames = flat_names(&a.params);
            rw.locals.push(Vec::new());
            let params = rw.bind_decls(&a.params);
            let mut body = rw.block(&a.body);
            // 抽象の操作のフレーム（触れなかった `var` は変わらない）
            if let Some(ad) = am.actions.iter().find(|x| x.name == a.name.text) {
                for (fid, kind) in &ad.frame.fields {
                    let fd = &am.fields[fid.index()];
                    if !fd.is_var {
                        continue;
                    }
                    let owner = am.sig(fd.owner).name.clone();
                    let Some(en) = maps
                        .get(&fd.name)
                        .and_then(|v| v.iter().find(|e| e.sig == owner))
                    else {
                        continue;
                    };
                    let x = "$r";
                    let cur = b.call(&en.fun, vec![b.name(x)]);
                    let same = b.bin(BinOp::Eq, b.prime(cur.clone()), cur);
                    let cond = match kind {
                        FrameKind::Untouched => None,
                        FrameKind::Rows(vs) => {
                            let idx: Vec<Option<usize>> = vs
                                .iter()
                                .map(|v| ad.params.iter().position(|p| p == v))
                                .collect();
                            if idx.iter().any(Option::is_none) || idx.is_empty() {
                                continue;
                            }
                            let ps: Vec<Expr> = idx
                                .iter()
                                .flatten()
                                .filter_map(|&i| pnames.get(i))
                                .map(|n| b.name(n))
                                .collect();
                            if ps.is_empty() {
                                continue;
                            }
                            Some(b.bin(BinOp::NotIn, b.name(x), b.union_all(ps)))
                        }
                        FrameKind::Full => continue,
                    };
                    let body_e = match cond {
                        Some(c) => b.bin(BinOp::Implies, c, same),
                        None => same,
                    };
                    body.push(b.quant(Quant::All, vec![b.vd(x, b.name(&owner))], body_e));
                }
            }
            let guard: Vec<Expr> = abs_purity
                .guard(&a.body)
                .into_iter()
                .map(|g| rw.rw(g))
                .collect();
            rw.locals.pop();
            out.push(b.pred(&step_name(&a.name.text), params.clone(), body));
            out.push(b.pred(&guard_name(&a.name.text), params, guard));
        }
        diags.append(&mut rw.diags);
    }
    if diags.iter().any(Diagnostic::is_error) {
        return fail(diags);
    }
    // 5.3 抽象の状態が変わらないこと（スタッター）
    let unchanged = format!("{PREFIX}unchanged");
    {
        let mut body = Vec::new();
        for en in &all_maps_flat {
            let cur = b.call(&en.fun, vec![b.name("$r")]);
            body.push(b.quant(
                Quant::All,
                vec![b.vd("$r", b.name(&en.sig))],
                b.bin(BinOp::Eq, b.prime(cur.clone()), cur),
            ));
        }
        out.push(b.pred(&unchanged, Vec::new(), body));
    }
    // 5.4 具象の操作のガード
    let conc_purity = Purity::new(&file.decls);
    let cguard = |c: &str| format!("{PREFIX}guard/{c}");
    for c in &conc_actions {
        let g: Vec<Expr> = conc_purity
            .guard(&c.decl.body)
            .into_iter()
            .cloned()
            .collect();
        out.push(b.pred(&cguard(&c.decl.name.text), c.decl.params.clone(), g));
    }

    // 5.5 責務の表明
    let mut obligations: Vec<String> = Vec::new();
    // INIT
    let mut init_rw = Rw::new(&b, &ren, &maps, &action_names);
    let mut init_body: Vec<Expr> = Vec::new();
    let mut invs: Vec<(Option<String>, Vec<Expr>)> = Vec::new();
    for d in &abs_file.decls {
        match &d.kind {
            DeclKind::Init(blk) => init_body.extend(init_rw.block(blk)),
            DeclKind::Invariant { name, body } => {
                invs.push((name.as_ref().map(|n| n.text.clone()), init_rw.block(body)));
            }
            _ => {}
        }
    }
    diags.append(&mut init_rw.diags);
    if diags.iter().any(Diagnostic::is_error) {
        return fail(diags);
    }
    if !init_body.is_empty() {
        let n = format!("{PREFIX}INIT");
        out.push(b.assert(&n, init_body));
        obligations.push(n);
    }
    // INV: 抽象の不変条件、と、写像の値の型・多重度
    for en in &all_maps_flat {
        let call = b.call(&en.fun, vec![b.name("$r")]);
        let mut parts = vec![b.bin(BinOp::In, call.clone(), en.range.clone())];
        let m = match en.mult {
            DeclMult::One => Some(Mult::One),
            DeclMult::Lone => Some(Mult::Lone),
            DeclMult::Some => Some(Mult::Some),
            DeclMult::Set => None,
        };
        if let Some(m) = m {
            parts.push(b.e(ExprKind::Mult {
                mult: m,
                expr: Box::new(call),
            }));
        }
        let q = b.quant(
            Quant::All,
            vec![b.vd("$r", b.name(&en.sig))],
            b.and_all(parts),
        );
        let n = format!("{PREFIX}INV/{}.{}", en.sig, en.field);
        out.push(b.assert(&n, vec![b.always(q)]));
        obligations.push(n);
    }
    for (i, (name, body)) in invs.into_iter().enumerate() {
        if body.is_empty() {
            continue;
        }
        let label = name.unwrap_or_else(|| format!("#{}", i + 1));
        let n = format!("{PREFIX}INV/{label}");
        out.push(b.assert(&n, vec![b.always(b.and_all(body))]));
        obligations.push(n);
    }
    // GRD・SIM
    for c in &conc_actions {
        let item = ritems[&c.decl.name.text];
        // 量化子: 具象の宣言の引数の型に、`simulates` の行の名前を付ける
        let mut decls = Vec::new();
        let mut k = 0;
        for vd in &c.decl.params {
            let names: Vec<Ident> = vd
                .names
                .iter()
                .map(|_| {
                    let id = Ident {
                        text: item.params[k].text.clone(),
                        span: sp,
                    };
                    k += 1;
                    id
                })
                .collect();
            decls.push(VarDecl {
                disj: vd.disj,
                names,
                mult: vd.mult,
                seq: vd.seq,
                ty: vd.ty.clone(),
                span: vd.span,
            });
        }
        let occ_args: Vec<Expr> = item.params.iter().map(|p| b.name(&p.text)).collect();
        let occ = b.occurs(&c.decl.name.text, occ_args);
        let wrap = |body: Expr| -> Expr {
            let imp = b.bin(BinOp::Implies, occ.clone(), body);
            let q = if decls.is_empty() {
                imp
            } else {
                b.quant(Quant::All, decls.clone(), imp)
            };
            b.always(q)
        };
        match &item.kind {
            RefineActionKind::Stutters => {
                let n = format!("{PREFIX}SIM/{}@stutter", c.decl.name.text);
                out.push(b.assert(&n, vec![wrap(b.name(&unchanged))]));
                obligations.push(n);
            }
            RefineActionKind::Simulates { action, args, .. } => {
                let tag = format!("{}@{alias}.{}", c.decl.name.text, action.text);
                let g = b.call(&guard_name(&action.text), args.clone());
                let n = format!("{PREFIX}GRD/{tag}");
                out.push(b.assert(&n, vec![wrap(g)]));
                obligations.push(n);
                let s = b.call(&step_name(&action.text), args.clone());
                let n = format!("{PREFIX}SIM/{tag}");
                out.push(b.assert(&n, vec![wrap(s)]));
                obligations.push(n);
            }
        }
    }
    // EN
    if !aactions.is_empty() && !conc_actions.is_empty() {
        let enabled = |name: String, params: &[VarDecl]| -> Expr {
            let mut decls = Vec::new();
            let mut args = Vec::new();
            for (i, vd) in params.iter().enumerate() {
                let mut names = Vec::new();
                for (j, _) in vd.names.iter().enumerate() {
                    let nm = format!("$a{i}_{j}");
                    args.push(b.name(&nm));
                    names.push(b.ident(&nm));
                }
                decls.push(VarDecl {
                    disj: vd.disj,
                    names,
                    mult: vd.mult,
                    seq: vd.seq,
                    ty: vd.ty.clone(),
                    span: vd.span,
                });
            }
            let call = b.call(&name, args);
            if decls.is_empty() {
                call
            } else {
                b.quant(Quant::Some, decls, call)
            }
        };
        // 抽象の側の引数の型は、書き換え済みの述語の宣言から取る
        let abs_enabled: Vec<Expr> = out
            .iter()
            .filter_map(|d| match &d.kind {
                DeclKind::Pred(p)
                    if aactions
                        .iter()
                        .any(|a| guard_name(&a.name.text) == p.name.text) =>
                {
                    Some(enabled(p.name.text.clone(), &p.params))
                }
                _ => None,
            })
            .collect();
        let conc_enabled: Vec<Expr> = conc_actions
            .iter()
            .map(|c| enabled(cguard(&c.decl.name.text), &c.decl.params))
            .collect();
        let n = format!("{PREFIX}EN");
        let body = b.always(b.bin(
            BinOp::Implies,
            b.or_all(abs_enabled),
            b.or_all(conc_enabled),
        ));
        out.push(b.assert(&n, vec![body]));
        obligations.push(n);
    }

    // 6. `check refinement` を、責務ごとの `check` にする
    let mut decls: Vec<Decl> = Vec::new();
    for d in &file.decls {
        if let DeclKind::Check(c) = &d.kind {
            let is_ref = matches!(&c.target, CheckTarget::Name(n) if n.text == "refinement")
                && !file.decls.iter().any(
                    |x| matches!(&x.kind, DeclKind::Assert { name, .. } if name.text == "refinement"),
                );
            let is_ind = matches!(&c.target, CheckTarget::Inductive(n) if n.text == "refinement")
                && !file.decls.iter().any(
                    |x| matches!(&x.kind, DeclKind::Assert { name, .. } if name.text == "refinement"),
                );
            if is_ind {
                diags.push(err(
                    d.span,
                    codes::REFINES_COMMAND,
                    "`check inductive` では詳細化を調べられません（詳細化の検査は有界だけです。`check refinement for … N steps` と書いてください）".to_string(),
                    "refinement cannot be checked with `check inductive` (bounded only; write `check refinement for … N steps`)".to_string(),
                ));
                continue;
            }
            if is_ref {
                if c.objective.is_some() {
                    diags.push(err(
                        d.span,
                        codes::REFINES_COMMAND,
                        "`check refinement` に `minimize`・`maximize` は付けられません".to_string(),
                        "`minimize`/`maximize` cannot be used with `check refinement`".to_string(),
                    ));
                    continue;
                }
                if c.scope.as_ref().is_some_and(|s| {
                    s.items
                        .iter()
                        .any(|t| matches!(t.target, ScopeTarget::UnboundedSteps))
                }) {
                    diags.push(err(
                        d.span,
                        codes::REFINES_COMMAND,
                        "`check refinement` は有界の検査だけです（`unbounded steps` は使えません。無界の詳細化は、今のところ扱いません）".to_string(),
                        "`check refinement` is bounded only (`unbounded steps` is not supported)".to_string(),
                    ));
                    continue;
                }
                for n in &obligations {
                    decls.push(Decl {
                        kind: DeclKind::Check(CheckDecl {
                            target: CheckTarget::Name(Ident {
                                text: n.clone(),
                                span: d.span,
                            }),
                            scope: c.scope.clone(),
                            objective: None,
                        }),
                        span: d.span,
                        private: false,
                        imported: false,
                    });
                }
                continue;
            }
        }
        decls.push(d.clone());
    }
    decls.extend(out);
    Expanded {
        file: File { decls },
        diagnostics: diags,
    }
}

fn unsupported(sp: Span, ja: &str, en: &str) -> Diagnostic {
    err(
        sp,
        codes::REFINES_UNSUPPORTED,
        ja.to_string(),
        en.to_string(),
    )
}

/// 抽象の仕様を読んで、`open` を展開した AST とそのテキスト・名前を返す。
fn load_abstract(
    file_name: &str,
    r: &RefinesDecl,
    sp: Span,
    src: &dyn ModuleSource,
    diags: &mut Vec<Diagnostic>,
) -> Option<(File, String, String)> {
    let path = r.path.strip_suffix(".uso").unwrap_or(&r.path);
    if bad_path(path) {
        diags.push(err(
            r.path_span,
            codes::MODULE_PATH,
            format!(
                "`refines` のパス「{}」に、`..`・絶対パス・`\\`・`:` など書けない形があります（仕様のファイルのあるフォルダからの相対パスだけ）",
                r.path
            ),
            format!(
                "the `refines` path `{}` is not allowed (only paths relative to the spec's folder, without `..`, `\\` or `:`)",
                r.path
            ),
        ));
        return None;
    }
    let mf = match src.load(file_name, path) {
        Ok(f) => f,
        Err(ModError::NotFound(at)) => {
            diags.push(err(
                r.path_span,
                codes::MODULE_NOT_FOUND,
                format!("`refines` の抽象の仕様のファイル `{at}` が見つかりません"),
                format!("`refines`: the abstract spec file `{at}` was not found"),
            ));
            return None;
        }
        Err(ModError::Unavailable(p)) => {
            diags.push(err(
                r.path_span,
                codes::MODULE_UNAVAILABLE,
                format!(
                    "この環境では、`refines` の抽象の仕様 `{p}` を開けません（ブラウザは 1 ファイルの仕様だけを扱います）"
                ),
                format!("the abstract spec `{p}` of `refines` cannot be opened here (the browser handles a single file)"),
            ));
            return None;
        }
        Err(ModError::Io(msg)) => {
            diags.push(err(
                r.path_span,
                codes::MODULE_NOT_FOUND,
                format!("`refines` の抽象の仕様を読めません: {msg}"),
                format!("`refines`: cannot read the abstract spec: {msg}"),
            ));
            return None;
        }
    };
    let parsed = uso800_syntax::parse(&mf.name, &mf.text);
    if let Some(d0) = parsed.diagnostics.iter().find(|d| d.is_error()) {
        let (line, _) = parsed.line_index.position(d0.span.start);
        diags.push(err(
            r.path_span,
            codes::REFINES_DECL,
            format!(
                "抽象の仕様 {} に構文の誤りがあります（{}:{line}: {}）",
                mf.name, mf.name, d0.message
            ),
            format!(
                "the abstract spec {} has a syntax error ({}:{line}: {})",
                mf.name, mf.name, d0.message_en
            ),
        ));
        return None;
    }
    if parsed
        .file
        .decls
        .iter()
        .any(|d| matches!(d.kind, DeclKind::Refines(_)))
    {
        diags.push(err(
            sp,
            codes::REFINES_DECL,
            format!(
                "抽象の仕様 {} 自身が `refines` を持っています（詳細化の連鎖は、1 段ずつ別々に調べてください）",
                mf.name
            ),
            format!(
                "the abstract spec {} itself has a `refines` (check chains one step at a time)",
                mf.name
            ),
        ));
        return None;
    }
    let file = if crate::modules::needs_resolution(&parsed.file) {
        let res = crate::modules::resolve(&parsed.file, &mf.name, src);
        if let Some(d0) = res.diagnostics.iter().find(|d| d.is_error()) {
            diags.push(err(
                r.path_span,
                codes::REFINES_DECL,
                format!(
                    "抽象の仕様 {} の `open` を展開できません: {}",
                    mf.name, d0.message
                ),
                format!(
                    "cannot expand the `open`s of the abstract spec {}: {}",
                    mf.name, d0.message_en
                ),
            ));
            return None;
        }
        res.file
    } else {
        parsed.file
    };
    Some((file, mf.text, mf.name))
}
