//! 仕様（`Model`）を、書き出しの中間表現（`Prepared`）にまとめる。Rust と TypeScript で共通。

use std::collections::BTreeSet;

use uso800_core::model::*;
use uso800_syntax::{Diagnostic, Span};

use crate::codes;
use crate::layout::Layout;
use crate::lower::{BoolE, Lowerer, Mode, SetE, TNode, var_name};

/// 操作の引数 1 つ。
#[derive(Clone, Debug)]
pub struct ParamP {
    pub var: VarId,
    pub name: String,
    /// `Layout::atoms` の添字（引数の型）。
    pub atom: usize,
}

/// フレーム（触れていない値は変わらない）の 1 項目。
#[derive(Clone, Debug)]
pub enum FrameP {
    /// フィールド全体が変わらない。
    Same(usize),
    /// 引数の行だけ自由で、ほかの行は変わらない（`Layout::fields` の添字, 行の持ち主を指す引数）。
    Rows(usize, Vec<usize>),
}

#[derive(Clone, Debug)]
pub struct ActionP {
    pub name: String,
    pub ident: String,
    pub params: Vec<ParamP>,
    /// ガード（本体の最上位の連言のうち、今の状態だけを見るもの）。
    pub guard: Vec<BoolE>,
    pub body: BoolE,
    pub frames: Vec<FrameP>,
}

#[derive(Clone, Debug)]
pub struct PredP {
    pub ident: String,
    pub params: Vec<VarId>,
    pub body: BoolE,
}

#[derive(Clone, Debug)]
pub struct FunP {
    pub ident: String,
    pub params: Vec<VarId>,
    pub body: SetE,
}

/// 監視する性質 1 つ。
#[derive(Clone, Debug)]
pub struct MonItem {
    pub label: String,
    /// `true`: すべての状態で成り立つ（`always P`・`invariant`）。`false`: 最初の状態だけ。
    pub always: bool,
    pub body: BoolE,
}

#[derive(Clone, Debug)]
pub struct Prepared {
    pub lay: Layout,
    pub init: Option<BoolE>,
    /// 1 つの状態だけを見る `invariant`（名前）。
    pub invariants: Vec<(String, BoolE)>,
    pub actions: Vec<ActionP>,
    pub preds: Vec<PredP>,
    pub funs: Vec<FunP>,
    /// 監視器の節と、監視する性質（TypeScript だけ）。
    pub nodes: Vec<TNode>,
    pub monitored: Vec<MonItem>,
    pub stutter: bool,
    pub warnings: Vec<Diagnostic>,
}

fn skip_warning(span: Span, what: &str, why: &[Diagnostic]) -> Diagnostic {
    let reason = why
        .first()
        .map_or(String::new(), |d| format!("（{}）", d.message));
    Diagnostic::warning(
        codes::SKIPPED,
        span,
        format!("{what}は書き出しませんでした{reason}"),
        format!("{what} was not exported"),
    )
}

pub fn prepare(
    model: &Model,
    scope: &ScopeSpec,
    max_atoms: usize,
    lang: &str,
    monitor: bool,
) -> Result<Prepared, Vec<Diagnostic>> {
    let lay = Layout::build(model, scope)?;
    if let Some(d) = lay.check_size(max_atoms, lang, Span::default()) {
        return Err(vec![d]);
    }
    let mut lw = Lowerer::new(model, &lay, Mode::Plain);
    let mut warnings = Vec::new();
    let mut init = None;
    let mut invariants = Vec::new();
    let mut monitored: Vec<MonItem> = Vec::new();

    for f in &model.facts {
        match &f.kind {
            FactKind::Init => {
                let before = lw.diags.len();
                let b = lw.boolean(&f.body);
                if lw.diags.len() == before {
                    init = Some(match init.take() {
                        Some(prev) => BoolE::And(vec![prev, b]),
                        None => b,
                    });
                }
            }
            FactKind::Invariant(name) => {
                let label = name
                    .clone()
                    .unwrap_or_else(|| format!("invariant {}", invariants.len() + monitored.len()));
                if model.is_current_state_only(&f.body) {
                    let (d0, n0) = (lw.diags.len(), lw.nodes.len());
                    let b = lw.boolean(&f.body);
                    if lw.diags.len() == d0 {
                        invariants.push((label, b));
                    } else {
                        let why: Vec<Diagnostic> = lw.diags.drain(d0..).collect();
                        lw.nodes.truncate(n0);
                        warnings.push(skip_warning(f.span, &format!("`{label}`"), &why));
                    }
                } else if monitor {
                    let (d0, n0) = (lw.diags.len(), lw.nodes.len());
                    lw.mode = Mode::Monitor;
                    let b = lw.boolean(&f.body);
                    lw.mode = Mode::Plain;
                    if lw.diags.len() == d0 {
                        monitored.push(MonItem {
                            label,
                            always: true,
                            body: b,
                        });
                    } else {
                        let why: Vec<Diagnostic> = lw.diags.drain(d0..).collect();
                        lw.nodes.truncate(n0);
                        warnings.push(skip_warning(f.span, &format!("`{label}`"), &why));
                    }
                } else {
                    warnings.push(Diagnostic::warning(
                        codes::SKIPPED,
                        f.span,
                        format!(
                            "`{label}` は 1 つの状態だけを見る式でないので、Rust のハーネスの前提には入れませんでした（過去の演算子は `uso800 export ts` の監視器が扱います）"
                        ),
                        "invariant is not a single-state formula; not assumed in the Rust harness",
                    ));
                }
            }
        }
    }

    let mut actions = Vec::new();
    for a in &model.actions {
        if let Some(p) = lower_action(&mut lw, model, &lay, a) {
            actions.push(p);
        }
    }

    if monitor {
        for a in &model.asserts {
            let (d0, n0) = (lw.diags.len(), lw.nodes.len());
            lw.mode = Mode::Monitor;
            // 先頭の `always` を外す（すべての状態で成り立つ）。なければ最初の状態だけ
            let mut body = &a.body;
            let mut always = false;
            while let TExprKind::Always(x) = &body.kind {
                body = x;
                always = true;
            }
            let b = lw.boolean(body);
            lw.mode = Mode::Plain;
            if lw.diags.len() == d0 {
                monitored.push(MonItem {
                    label: format!("assert {}", a.name),
                    always,
                    body: b,
                });
            } else {
                let why: Vec<Diagnostic> = lw.diags.drain(d0..).collect();
                lw.nodes.truncate(n0);
                warnings.push(skip_warning(
                    a.span,
                    &format!("`assert {}`（監視器）", a.name),
                    &why,
                ));
            }
        }
    }

    // 呼ばれた述語・関数（呼び先がさらに呼ぶものも）
    let mut preds: Vec<PredP> = Vec::new();
    let mut funs: Vec<FunP> = Vec::new();
    let mut done_p: BTreeSet<usize> = BTreeSet::new();
    let mut done_f: BTreeSet<usize> = BTreeSet::new();
    loop {
        let todo_p: Vec<usize> = lw.preds_used.difference(&done_p).copied().collect();
        let todo_f: Vec<usize> = lw.funs_used.difference(&done_f).copied().collect();
        if todo_p.is_empty() && todo_f.is_empty() {
            break;
        }
        for i in todo_p {
            done_p.insert(i);
            let p = model.pred(PredId(i as u32));
            let body = lw.boolean(&p.body);
            preds.push(PredP {
                ident: crate::layout::ident(&p.name),
                params: p.params.clone(),
                body,
            });
        }
        for i in todo_f {
            done_f.insert(i);
            let f = model.fun(FunId(i as u32));
            let body = lw.set(&f.body);
            funs.push(FunP {
                ident: crate::layout::ident(&f.name),
                params: f.params.clone(),
                body,
            });
        }
    }

    if lw.diags.iter().any(Diagnostic::is_error) {
        return Err(lw.diags);
    }
    let nodes = std::mem::take(&mut lw.nodes);
    Ok(Prepared {
        lay,
        init,
        invariants,
        actions,
        preds,
        funs,
        nodes,
        monitored,
        stutter: model.options.stutter,
        warnings,
    })
}

fn lower_action(lw: &mut Lowerer, model: &Model, lay: &Layout, a: &ActionDef) -> Option<ActionP> {
    if !a.disj_groups.is_empty() {
        lw.fail(
            a.span,
            format!("操作「{}」の `disj` の引数は書き出せません", a.name),
            format!("disj parameters of action {} are not supported", a.name),
        );
        return None;
    }
    let mut params = Vec::new();
    for &v in &a.params {
        let lv = model.var(v);
        match lw.atoms_of_var(v) {
            Some(atom) if lv.decl_mult == uso800_syntax::ast::DeclMult::One => {
                params.push(ParamP {
                    var: v,
                    name: lv.name.clone(),
                    atom,
                })
            }
            _ => {
                lw.fail(
                    a.span,
                    format!(
                        "操作「{}」の引数「{}」は書き出せません（sig か enum の原子を 1 つ取る引数だけ。`set` の引数・整数は未対応）",
                        a.name, lv.name
                    ),
                    format!("parameter {} of action {} is not supported", lv.name, a.name),
                );
                return None;
            }
        }
    }
    let before = lw.diags.len();
    let guard: Vec<BoolE> = a.guard(model).into_iter().map(|g| lw.boolean(g)).collect();
    let body = lw.boolean(&a.body);
    if lw.diags.len() != before {
        return None;
    }
    // フレーム
    let mut frames = Vec::new();
    for (fid, kind) in &a.frame.fields {
        let Some(fi) = lay.field_of(*fid) else {
            continue;
        };
        match kind {
            FrameKind::Untouched => frames.push(FrameP::Same(fi)),
            FrameKind::Rows(vars) => {
                let idx: Vec<usize> = vars
                    .iter()
                    .filter_map(|v| params.iter().position(|p| p.var == *v))
                    .collect();
                frames.push(FrameP::Rows(fi, idx));
            }
            FrameKind::Full => {}
        }
    }
    // `var` でないフィールドは変わらない
    for (i, f) in lay.fields.iter().enumerate() {
        if !f.is_var {
            frames.push(FrameP::Same(i));
        }
    }
    if !a.frame.sigs.is_empty() {
        lw.fail(
            a.span,
            "`var sig` は書き出せません".to_string(),
            "var sigs are not supported".to_string(),
        );
        return None;
    }
    let _ = var_name;
    Some(ActionP {
        name: a.name.clone(),
        ident: crate::layout::ident(&a.name),
        params,
        guard,
        body,
        frames,
    })
}
