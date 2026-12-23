//! テスト・デバッグ用の S 式表示（完全に括弧を付ける）。

use crate::ast::{Expr, ExprKind, VarDecl};

fn decls(ds: &[VarDecl]) -> String {
    let parts: Vec<String> = ds
        .iter()
        .map(|d| {
            let names: Vec<&str> = d.names.iter().map(|n| n.text.as_str()).collect();
            let mut s = String::new();
            if d.disj {
                s.push_str("disj ");
            }
            s.push_str(&names.join(","));
            s.push_str(": ");
            if let Some(m) = d.mult {
                s.push_str(m.as_str());
                s.push(' ');
            }
            s.push_str(&d.ty.to_sexp());
            s
        })
        .collect();
    format!("[{}]", parts.join(", "))
}

impl Expr {
    /// 例: `a + b * c` ではなく `(+ a (...))` の形。
    pub fn to_sexp(&self) -> String {
        match &self.kind {
            ExprKind::Name(s) => s.clone(),
            ExprKind::Int(n) => n.to_string(),
            ExprKind::Str(s) => format!("{s:?}"),
            ExprKind::Atom(s) => format!("`{s}"),
            ExprKind::Univ => "univ".into(),
            ExprKind::None => "none".into(),
            ExprKind::Iden => "iden".into(),
            ExprKind::Field {
                base,
                field,
                primed,
            } => format!(
                "(. {} {}{})",
                base.to_sexp(),
                field.text,
                if *primed { "'" } else { "" }
            ),
            ExprKind::Prime(e) => format!("(' {})", e.to_sexp()),
            ExprKind::Call { name, args } => {
                let mut s = format!("(call {}", name.text);
                for a in args {
                    s.push(' ');
                    s.push_str(&a.to_sexp());
                }
                s.push(')');
                s
            }
            ExprKind::Unary { op, expr } => format!("({} {})", op.as_str(), expr.to_sexp()),
            ExprKind::Mult { mult, expr } => format!("({} {})", mult.as_str(), expr.to_sexp()),
            ExprKind::Binary { op, lhs, rhs } => {
                format!("({} {} {})", op.as_str(), lhs.to_sexp(), rhs.to_sexp())
            }
            ExprKind::Arrow {
                lhs,
                lhs_mult,
                rhs_mult,
                rhs,
            } => {
                let l = lhs_mult.map_or(String::new(), |m| format!("{} ", m.as_str()));
                let r = rhs_mult.map_or(String::new(), |m| format!("{} ", m.as_str()));
                format!("(-> {}{} {}{})", l, lhs.to_sexp(), r, rhs.to_sexp())
            }
            ExprKind::IfElse { cond, then, else_ } => format!(
                "(ite {} {} {})",
                cond.to_sexp(),
                then.to_sexp(),
                else_.to_sexp()
            ),
            ExprKind::Quant {
                quant,
                decls: ds,
                body,
            } => format!("({} {} {})", quant.as_str(), decls(ds), body.to_sexp()),
            ExprKind::Let { bindings, body } => {
                let bs: Vec<String> = bindings
                    .iter()
                    .map(|b| format!("{} = {}", b.name.text, b.value.to_sexp()))
                    .collect();
                format!("(let [{}] {})", bs.join(", "), body.to_sexp())
            }
            ExprKind::Comprehension { decls: ds, body } => {
                format!("(set {} {})", decls(ds), body.to_sexp())
            }
            ExprKind::Block(es) => {
                let mut s = String::from("(block");
                for e in es {
                    s.push(' ');
                    s.push_str(&e.to_sexp());
                }
                s.push(')');
                s
            }
        }
    }
}
