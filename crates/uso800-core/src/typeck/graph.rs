//! 述語・関数・マクロの呼び出しグラフと、再帰の検出。

use std::collections::{HashMap, HashSet};

use uso800_syntax::Span;
use uso800_syntax::ast::{DeclKind, Expr, ExprKind, File, VarDecl};

fn refs_decls(ds: &[VarDecl], bound: &mut Vec<String>, out: &mut HashSet<String>) {
    for d in ds {
        refs(&d.ty, bound, out);
        for n in &d.names {
            bound.push(n.text.clone());
        }
    }
}

fn refs(e: &Expr, bound: &mut Vec<String>, out: &mut HashSet<String>) {
    match &e.kind {
        ExprKind::Name(n) => {
            if !bound.contains(n) {
                out.insert(n.clone());
            }
        }
        ExprKind::Call { name, args } => {
            out.insert(name.text.clone());
            for a in args {
                refs(a, bound, out);
            }
        }
        ExprKind::Field { base, .. } => refs(base, bound, out),
        ExprKind::Prime(x) => refs(x, bound, out),
        ExprKind::Unary { expr, .. } | ExprKind::Mult { expr, .. } => refs(expr, bound, out),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Arrow { lhs, rhs, .. } => {
            refs(lhs, bound, out);
            refs(rhs, bound, out);
        }
        ExprKind::IfElse { cond, then, else_ } => {
            refs(cond, bound, out);
            refs(then, bound, out);
            refs(else_, bound, out);
        }
        ExprKind::Quant { decls, body, .. } | ExprKind::Comprehension { decls, body } => {
            let n = bound.len();
            refs_decls(decls, bound, out);
            refs(body, bound, out);
            bound.truncate(n);
        }
        ExprKind::Let { bindings, body } => {
            let n = bound.len();
            for b in bindings {
                refs(&b.value, bound, out);
                bound.push(b.name.text.clone());
            }
            refs(body, bound, out);
            bound.truncate(n);
        }
        ExprKind::Block(es) => {
            for x in es {
                refs(x, bound, out);
            }
        }
        ExprKind::Int(_)
        | ExprKind::Str(_)
        | ExprKind::Atom(_)
        | ExprKind::Univ
        | ExprKind::None
        | ExprKind::Iden => {}
    }
}

/// 再帰している述語・関数・マクロ（名前と宣言の位置）。
pub(crate) fn recursive_decls(file: &File) -> Vec<(String, Span)> {
    let mut nodes: Vec<(String, Span, HashSet<String>)> = Vec::new();
    let mut seen = HashSet::new();
    for d in &file.decls {
        let mut out = HashSet::new();
        let mut bound = Vec::new();
        let (name, span) = match &d.kind {
            DeclKind::Pred(p) => {
                refs_decls(&p.params, &mut bound, &mut out);
                for e in &p.body.exprs {
                    refs(e, &mut bound, &mut out);
                }
                (&p.name.text, p.name.span)
            }
            DeclKind::Fun(f) => {
                refs_decls(&f.params, &mut bound, &mut out);
                for e in &f.body.exprs {
                    refs(e, &mut bound, &mut out);
                }
                (&f.name.text, f.name.span)
            }
            DeclKind::Macro(m) => {
                bound.extend(m.params.iter().map(|p| p.text.clone()));
                refs(&m.body, &mut bound, &mut out);
                (&m.name.text, m.name.span)
            }
            _ => continue,
        };
        if seen.insert(name.clone()) {
            nodes.push((name.clone(), span, out));
        }
    }
    let idx: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.0.as_str(), i))
        .collect();
    let succ: Vec<Vec<usize>> = nodes
        .iter()
        .map(|n| {
            n.2.iter()
                .filter_map(|r| idx.get(r.as_str()).copied())
                .collect()
        })
        .collect();
    let mut res = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let mut stack = succ[i].clone();
        let mut vis = HashSet::new();
        let mut cyc = false;
        while let Some(x) = stack.pop() {
            if x == i {
                cyc = true;
                break;
            }
            if vis.insert(x) {
                stack.extend(&succ[x]);
            }
        }
        if cyc {
            res.push((n.0.clone(), n.1));
        }
    }
    res
}
