//! 中間表現（`SetE`・`BoolE`）を、Rust と TypeScript の式に印字する。

use uso800_core::model::Model;

use crate::layout::Layout;
use crate::lower::{BoolE, Cmp, MultK, Q, SetE, var_name};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Rust,
    Ts,
}

pub struct Printer<'a> {
    pub lang: Lang,
    pub m: &'a Model,
    pub lay: &'a Layout,
}

/// 定数の名前（`ALL_ORDER`）。
pub fn upper(s: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for ch in s.chars() {
        if ch.is_ascii_uppercase() && prev_lower {
            out.push('_');
        }
        prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        out.push(ch.to_ascii_uppercase());
    }
    out
}

impl Printer<'_> {
    fn rs(&self) -> bool {
        self.lang == Lang::Rust
    }

    pub fn set(&self, e: &SetE) -> String {
        match e {
            SetE::Empty => "0".into(),
            SetE::Univ => "UNIV".into(),
            SetE::All(a) => format!("ALL_{}", upper(&self.lay.atoms[*a].ident)),
            SetE::EnumVal(a, k) => {
                let at = &self.lay.atoms[*a];
                let val = &at.values.as_ref().expect("enum")[*k];
                if self.rs() {
                    format!(
                        "bit(OFF_{} + {}::{} as usize)",
                        upper(&at.ident),
                        at.ident,
                        crate::layout::ident(val)
                    )
                } else {
                    format!("bit(OFF_{} + {k} /* {val} */)", upper(&at.ident))
                }
            }
            SetE::Var(v) => var_name(self.m, *v),
            SetE::Union(a, b) => format!("({} | {})", self.set(a), self.set(b)),
            SetE::Inter(a, b) => format!("({} & {})", self.set(a), self.set(b)),
            SetE::Diff(a, b) => {
                let not = if self.rs() { "!" } else { "~" };
                format!("({} & {not}{})", self.set(a), self.set(b))
            }
            SetE::Join {
                base,
                field,
                primed,
            } => format!(
                "join_{}({}, {})",
                self.lay.fields[*field].ident,
                if *primed { "n" } else { "c" },
                self.set(base)
            ),
            SetE::If(c, a, b) => {
                if self.rs() {
                    format!(
                        "(if {} {{ {} }} else {{ {} }})",
                        self.boolean(c),
                        self.set(a),
                        self.set(b)
                    )
                } else {
                    format!("({} ? {} : {})", self.boolean(c), self.set(a), self.set(b))
                }
            }
            SetE::Let(v, val, body) => {
                let name = var_name(self.m, *v);
                if self.rs() {
                    format!("{{ let {name} = {}; {} }}", self.set(val), self.set(body))
                } else {
                    format!(
                        "(({name}: number) => {})({})",
                        self.set(body),
                        self.set(val)
                    )
                }
            }
            SetE::CallFun(f, args) => {
                let fun = self.m.fun(*f);
                let mut a = vec!["c".to_string(), "n".to_string()];
                a.extend(args.iter().map(|x| self.set(x)));
                format!("fun_{}({})", crate::layout::ident(&fun.name), a.join(", "))
            }
        }
    }

    pub fn boolean(&self, e: &BoolE) -> String {
        let (tt, ff, eq, ne) = if self.rs() {
            ("true", "false", "==", "!=")
        } else {
            ("true", "false", "===", "!==")
        };
        let _ = ff;
        match e {
            BoolE::True => tt.into(),
            BoolE::Cmp(op, a, b) => {
                let (x, y) = (self.set(a), self.set(b));
                match op {
                    Cmp::In => {
                        let not = if self.rs() { "!" } else { "~" };
                        format!("(({x} & {not}{y}) {eq} 0)")
                    }
                    Cmp::Eq => format!("({x} {eq} {y})"),
                    Cmp::Neq => format!("({x} {ne} {y})"),
                }
            }
            BoolE::Mult(k, s) => {
                let x = self.set(s);
                match k {
                    MultK::No => format!("({x} {eq} 0)"),
                    MultK::Some => format!("({x} {ne} 0)"),
                    MultK::Lone => format!("is_lone({x})"),
                    MultK::One => format!("is_one({x})"),
                }
            }
            BoolE::Not(x) => format!("!{}", self.boolean(x)),
            BoolE::And(xs) if xs.is_empty() => tt.into(),
            BoolE::And(xs) => format!(
                "({})",
                xs.iter()
                    .map(|x| self.boolean(x))
                    .collect::<Vec<_>>()
                    .join(" && ")
            ),
            BoolE::Or(xs) if xs.is_empty() => ff.into(),
            BoolE::Or(xs) => format!(
                "({})",
                xs.iter()
                    .map(|x| self.boolean(x))
                    .collect::<Vec<_>>()
                    .join(" || ")
            ),
            BoolE::Implies(a, b) => format!("(!{} || {})", self.boolean(a), self.boolean(b)),
            BoolE::Iff(a, b) => format!("({} {eq} {})", self.boolean(a), self.boolean(b)),
            BoolE::If(c, a, b) => {
                if self.rs() {
                    format!(
                        "(if {} {{ {} }} else {{ {} }})",
                        self.boolean(c),
                        self.boolean(a),
                        self.boolean(b)
                    )
                } else {
                    format!(
                        "({} ? {} : {})",
                        self.boolean(c),
                        self.boolean(a),
                        self.boolean(b)
                    )
                }
            }
            BoolE::Quant { q, var, dom, body } => {
                let v = var_name(self.m, *var);
                let d = self.set(dom);
                let b = self.boolean(body);
                if self.rs() {
                    match q {
                        Q::All => format!("atoms({d}).all(|{v}| {b})"),
                        Q::Some => format!("atoms({d}).any(|{v}| {b})"),
                        Q::One => format!("(atoms({d}).filter(|{v}| {b}).count() == 1)"),
                        Q::Lone => format!("(atoms({d}).filter(|{v}| {b}).count() <= 1)"),
                    }
                } else {
                    match q {
                        Q::All => format!("atoms({d}).every(({v}) => {b})"),
                        Q::Some => format!("atoms({d}).some(({v}) => {b})"),
                        Q::One => format!("(atoms({d}).filter(({v}) => {b}).length === 1)"),
                        Q::Lone => format!("(atoms({d}).filter(({v}) => {b}).length <= 1)"),
                    }
                }
            }
            BoolE::Let(v, val, body) => {
                let name = var_name(self.m, *v);
                if self.rs() {
                    format!(
                        "{{ let {name} = {}; {} }}",
                        self.set(val),
                        self.boolean(body)
                    )
                } else {
                    format!(
                        "(({name}: number) => {})({})",
                        self.boolean(body),
                        self.set(val)
                    )
                }
            }
            BoolE::CallPred(p, args) => {
                let pred = self.m.pred(*p);
                let mut a = vec!["c".to_string(), "n".to_string()];
                a.extend(args.iter().map(|x| self.set(x)));
                format!(
                    "pred_{}({})",
                    crate::layout::ident(&pred.name),
                    a.join(", ")
                )
            }
            BoolE::Temporal(k, vars) => {
                let key: Vec<String> = vars.iter().map(|v| var_name(self.m, *v)).collect();
                format!("cur[{k}].get(key({}))!", key.join(", "))
            }
        }
    }
}
