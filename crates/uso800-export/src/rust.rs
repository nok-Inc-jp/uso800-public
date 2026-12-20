//! Rust への書き出し: 抽象の状態・述語・Kani のハーネス。

use std::fmt::Write;

use uso800_core::model::Model;

use crate::Header;
use crate::expr::{Lang, Printer, upper};
use crate::layout::{AtomSig, FieldL, M, ident};
use crate::lower::var_name;
use crate::prepare::{ActionP, FrameP, Prepared};

pub struct RustOptions {
    /// 実装側の型の道（`crate::spec_impl::ShopImpl`）。
    pub impl_path: String,
    /// Kani の `unwind`（`None` なら宇宙の大きさから決める）。
    pub unwind: Option<usize>,
}

/// 状態の型の中の、フィールド 1 つの Rust の型。
fn field_type(at: &[AtomSig], f: &FieldL) -> String {
    let owner = &at[f.owner];
    let t = &at[f.target];
    let elem = if t.is_enum() {
        t.ident.clone()
    } else {
        "usize".to_string()
    };
    let cell = match f.mult {
        M::One => elem,
        M::Lone => format!("Option<{elem}>"),
        M::Some | M::Set => format!("[bool; N_{}]", upper(&t.ident)),
    };
    format!("[{cell}; N_{}]", upper(&owner.ident))
}

fn row_fn(at: &[AtomSig], f: &FieldL) -> String {
    let t = &at[f.target];
    let off = format!("OFF_{}", upper(&t.ident));
    let one = |v: &str| {
        if t.is_enum() {
            format!("bit({off} + {v} as usize)")
        } else {
            format!("bit({off} + {v})")
        }
    };
    let body = match f.mult {
        M::One => one(&format!("self.{}[i]", f.ident)),
        M::Lone => format!(
            "match self.{}[i] {{ Some(v) => {}, None => 0 }}",
            f.ident,
            one("v")
        ),
        M::Some | M::Set => format!(
            "let mut r = 0; for k in 0..N_{} {{ if self.{}[i][k] {{ r |= bit({off} + k); }} }} r",
            upper(&t.ident),
            f.ident
        ),
    };
    format!(
        "    pub fn row_{}(&self, i: usize) -> Set {{\n        {body}\n    }}\n",
        f.ident
    )
}

fn param_ty(at: &[AtomSig], a: usize) -> String {
    if at[a].is_enum() {
        at[a].ident.clone()
    } else {
        "usize".into()
    }
}

/// 引数の値を、集合（1 つの原子）にする式。
fn param_mask(at: &[AtomSig], a: usize, name: &str) -> String {
    let t = &at[a];
    if t.is_enum() {
        format!("bit(OFF_{} + {name} as usize)", upper(&t.ident))
    } else {
        format!("bit(OFF_{} + {name})", upper(&t.ident))
    }
}

fn params_sig(p: &Prepared, a: &ActionP) -> String {
    a.params
        .iter()
        .map(|x| format!(", {}: {}", ident(&x.name), param_ty(&p.lay.atoms, x.atom)))
        .collect()
}

fn args_pass(a: &ActionP) -> String {
    a.params
        .iter()
        .map(|x| format!(", {}", ident(&x.name)))
        .collect()
}

pub fn emit(model: &Model, p: &Prepared, h: &Header, o: &RustOptions) -> String {
    let pr = Printer {
        lang: Lang::Rust,
        m: model,
        lay: &p.lay,
    };
    let at = &p.lay.atoms;
    let mut s = String::new();
    let w = &mut s;
    let _ = writeln!(
        w,
        "//! 生成: {}（編集しない。仕様を変えたら作り直す）\n//!\n//! 仕様: {}（sha256 {}）\n//! スコープ: {}\n//!\n//! 人が書くのは、`Concrete` の実装（抽象化関数 `alpha` と、実装の操作を呼ぶ `apply_*`）だけです。\n//! Kani の実行（`cargo kani`）は利用者がします。結果は「この数の原子・この unwind まで、全部の入力で」成り立つことを言います。\n//! `cfg(kani)` を使うので、使う crate の Cargo.toml に `[lints.rust] unexpected_cfgs = {{ level = \"warn\", check-cfg = ['cfg(kani)'] }}` を足してください。\n#![allow(dead_code, unused_variables, unused_parens, unused_mut, non_snake_case, clippy::all)]\n",
        h.command, h.source, h.sha, h.scope_text
    );

    // 定数
    let _ = writeln!(w, "/// 集合: 宇宙の原子のビット列。");
    let _ = writeln!(w, "pub type Set = u64;");
    for a in at {
        let kind = if a.is_enum() { "enum" } else { "sig" };
        let _ = writeln!(
            w,
            "/// {kind} `{}` の原子の数と、宇宙での最初の番号。",
            a.name
        );
        let _ = writeln!(w, "pub const N_{}: usize = {};", upper(&a.ident), a.count);
        let _ = writeln!(w, "pub const OFF_{}: usize = {};", upper(&a.ident), a.off);
    }
    let _ = writeln!(w, "/// 宇宙の原子の数。");
    let _ = writeln!(w, "pub const UNIV_SIZE: usize = {};", p.lay.total);
    let _ = writeln!(w, "pub const UNIV: Set = {:#x};", p.lay.all_mask());
    for (i, a) in at.iter().enumerate() {
        let _ = writeln!(
            w,
            "pub const ALL_{}: Set = {:#x};",
            upper(&a.ident),
            p.lay.mask(i)
        );
    }
    let _ = writeln!(w);
    let _ = writeln!(
        w,
        "pub const fn bit(i: usize) -> Set {{\n    1u64 << i\n}}\n\n/// 集合の原子を 1 つずつ（1 つの原子の集合として）取り出す。\npub fn atoms(m: Set) -> impl Iterator<Item = Set> {{\n    (0..UNIV_SIZE).filter(move |i| (m >> i) & 1 == 1).map(|i| 1u64 << i)\n}}\n\npub fn is_lone(a: Set) -> bool {{\n    a & a.wrapping_sub(1) == 0\n}}\n\npub fn is_one(a: Set) -> bool {{\n    a != 0 && is_lone(a)\n}}\n"
    );

    // enum
    for a in at.iter().filter(|a| a.is_enum()) {
        let vals = a.values.as_ref().expect("enum");
        let _ = writeln!(w, "/// `enum {}`。", a.name);
        let _ = writeln!(w, "#[derive(Clone, Copy, PartialEq, Eq, Debug)]");
        let _ = writeln!(w, "#[cfg_attr(kani, derive(kani::Arbitrary))]");
        let _ = writeln!(w, "pub enum {} {{", a.ident);
        for v in vals {
            let _ = writeln!(w, "    {},", ident(v));
        }
        let _ = writeln!(w, "}}\n");
        let _ = writeln!(w, "impl {} {{", a.ident);
        let _ = writeln!(
            w,
            "    pub const ALL: [{}; {}] = [{}];",
            a.ident,
            vals.len(),
            vals.iter()
                .map(|v| format!("{}::{}", a.ident, ident(v)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let _ = writeln!(w, "    /// 仕様での値の名前（ログに書く名前）。");
        let _ = writeln!(
            w,
            "    pub fn name(self) -> &'static str {{\n        match self {{"
        );
        for v in vals {
            let _ = writeln!(w, "            {}::{} => \"{v}\",", a.ident, ident(v));
        }
        let _ = writeln!(w, "        }}\n    }}\n}}\n");
    }

    // 状態
    let _ = writeln!(
        w,
        "/// 抽象の状態: 仕様のフィールドの値（持ち主の原子の番号順）。"
    );
    let _ = writeln!(
        w,
        "/// `var` でないフィールドも持つ（どの操作でも変わらない）。"
    );
    let _ = writeln!(w, "#[derive(Clone, PartialEq, Eq, Debug)]");
    let _ = writeln!(w, "#[cfg_attr(kani, derive(kani::Arbitrary))]");
    let _ = writeln!(w, "pub struct State {{");
    for f in &p.lay.fields {
        let tn = &at[f.target].name;
        let m = match f.mult {
            M::One => "one",
            M::Lone => "lone",
            M::Some => "some",
            M::Set => "set",
        };
        let var = if f.is_var { "var " } else { "" };
        let _ = writeln!(
            w,
            "    /// `{}.{}`: {var}{m} {tn}",
            at[f.owner].name, f.name
        );
        let _ = writeln!(w, "    pub {}: {},", f.ident, field_type(at, f));
    }
    let _ = writeln!(w, "}}\n");
    let _ = writeln!(w, "impl State {{");
    for f in &p.lay.fields {
        w.push_str(&row_fn(at, f));
        let _ = writeln!(w);
    }
    let _ = writeln!(
        w,
        "    /// 状態として成り立つか（原子の番号が上限未満・`some` フィールドが空でない）。"
    );
    let _ = writeln!(w, "    pub fn well_formed(&self) -> bool {{");
    let mut conds: Vec<String> = Vec::new();
    for f in &p.lay.fields {
        let t = &at[f.target];
        match (f.mult, t.is_enum()) {
            (M::One, false) => conds.push(format!(
                "self.{}.iter().all(|&v| v < N_{})",
                f.ident,
                upper(&t.ident)
            )),
            (M::Lone, false) => conds.push(format!(
                "self.{}.iter().all(|v| v.is_none_or(|x| x < N_{}))",
                f.ident,
                upper(&t.ident)
            )),
            (M::Some, _) => conds.push(format!(
                "self.{}.iter().all(|r| r.iter().any(|&b| b))",
                f.ident
            )),
            _ => {}
        }
    }
    if conds.is_empty() {
        conds.push("true".into());
    }
    let _ = writeln!(w, "        {}", conds.join("\n            && "));
    let _ = writeln!(w, "    }}\n}}\n");

    // 結合
    let _ = writeln!(w, "// ---- フィールドの結合 `x.f`（x は原子の集合）----\n");
    for f in &p.lay.fields {
        let o = &at[f.owner];
        let _ = writeln!(
            w,
            "pub fn join_{}(s: &State, x: Set) -> Set {{\n    let mut r = 0;\n    for i in 0..N_{} {{\n        if (x >> (OFF_{} + i)) & 1 == 1 {{\n            r |= s.row_{}(i);\n        }}\n    }}\n    r\n}}\n",
            f.ident,
            upper(&o.ident),
            upper(&o.ident),
            f.ident
        );
    }

    // 述語・関数
    if !p.preds.is_empty() || !p.funs.is_empty() {
        let _ = writeln!(w, "// ---- 述語・関数 ----\n");
    }
    for d in &p.preds {
        let params: String = d
            .params
            .iter()
            .map(|v| format!(", {}: Set", var_name(model, *v)))
            .collect();
        let _ = writeln!(
            w,
            "pub fn pred_{}(c: &State, n: &State{params}) -> bool {{\n    {}\n}}\n",
            d.ident,
            pr.boolean(&d.body)
        );
    }
    for d in &p.funs {
        let params: String = d
            .params
            .iter()
            .map(|v| format!(", {}: Set", var_name(model, *v)))
            .collect();
        let _ = writeln!(
            w,
            "pub fn fun_{}(c: &State, n: &State{params}) -> Set {{\n    {}\n}}\n",
            d.ident,
            pr.set(&d.body)
        );
    }

    // init・invariant
    let _ = writeln!(w, "// ---- init・invariant（1 つの状態の式）----\n");
    let init = p
        .init
        .as_ref()
        .map_or("true".to_string(), |b| pr.boolean(b));
    let _ = writeln!(
        w,
        "/// 仕様の `init`。\npub fn init(c: &State) -> bool {{\n    let n = c;\n    {init}\n}}\n"
    );
    let harness_start = w.len();
    for (i, (label, b)) in p.invariants.iter().enumerate() {
        let _ = writeln!(
            w,
            "/// 仕様の `{label}`。\npub fn invariant_{i}(c: &State) -> bool {{\n    let n = c;\n    {}\n}}\n",
            pr.boolean(b)
        );
    }
    let all: Vec<String> = (0..p.invariants.len())
        .map(|i| format!("invariant_{i}(c)"))
        .collect();
    let _ = writeln!(
        w,
        "/// 仕様のすべての `invariant`。\npub fn invariants(c: &State) -> bool {{\n    {}\n}}\n",
        if all.is_empty() {
            "true".to_string()
        } else {
            all.join(" && ")
        }
    );

    // action
    let _ = writeln!(
        w,
        "// ---- action: ガードと 1 回の遷移（効果 + フレーム）----\n"
    );
    for a in &p.actions {
        emit_action(w, model, p, &pr, a);
    }

    // Kani が展開する繰り返し: フレームの繰り返し（持ち主の原子の数）と、量化子（宇宙の大きさ）。`init` は含めない
    let harness_text = &w[harness_start..];
    let mut default_unwind = at.iter().map(|a| a.count).max().unwrap_or(1).max(2) + 2;
    if harness_text.contains("atoms(") {
        default_unwind = default_unwind.max(p.lay.total + 2);
    }
    // 実装側の trait と検査
    let _ = writeln!(
        w,
        "// ---- 実装との突き合わせ ----\n\n/// 人が書く部分: 実装の状態と、抽象化関数・操作。\npub trait Concrete: Sized {{\n    /// 抽象の状態を表す実装の状態を作る（`alpha` の逆向き。`alpha(from_abstract(s)) == s` になること）。\n    fn from_abstract(s: &State) -> Self;\n    /// **抽象化関数**: 実装の状態を、仕様の状態に写す。\n    fn alpha(&self) -> State;\n    /// 実装の型が表せる抽象の状態か（既定はすべて）。仕様は許すが実装の型には入らない状態（`lone` を `bool` で持つ、など）を外す。\n    /// Kani の前提（`kani::assume`）に入る。\n    fn representable(s: &State) -> bool {{\n        true\n    }}"
    );
    for a in &p.actions {
        let _ = writeln!(
            w,
            "    /// 操作 `{}`。受け入れたら `true`、拒んだら `false`（拒んだとき実装の状態は変わらないこと）。\n    fn apply_{}(&mut self{}) -> bool;",
            a.name,
            a.ident,
            params_sig(p, a)
        );
    }
    let _ = writeln!(w, "}}\n");
    for a in &p.actions {
        let inv = if p.invariants.is_empty() {
            String::new()
        } else {
            "        assert!(invariants(&post), \"受け入れたあと、仕様の invariant が破れた\");\n"
                .to_string()
        };
        let _ = writeln!(
            w,
            "/// 操作 `{name}` の検査: 任意の状態 `s`・引数で、成功 ⇔ ガード、成功なら `step_{id}`、失敗なら状態は変わらない。\npub fn check_{id}<C: Concrete>(s: &State{sig}) {{\n    let mut c = C::from_abstract(s);\n    assert!(c.alpha() == *s, \"抽象化関数: alpha(from_abstract(s)) が s と違う\");\n    let ok = c.apply_{id}({args});\n    let post = c.alpha();\n    assert!(ok == guard_{id}(s{args2}), \"成功 ⇔ ガード が破れた\");\n    if ok {{\n        assert!(step_{id}(s, &post{args2}), \"成功したのに、仕様の 1 回の遷移（効果とフレーム）と違う\");\n{inv}    }} else {{\n        assert!(post == *s, \"拒んだのに、状態が変わった\");\n    }}\n}}\n",
            name = a.name,
            id = a.ident,
            sig = params_sig(p, a),
            args = a
                .params
                .iter()
                .map(|x| ident(&x.name))
                .collect::<Vec<_>>()
                .join(", "),
            args2 = args_pass(a),
        );
    }

    // Kani のハーネス
    let unwind = o.unwind.unwrap_or(default_unwind);
    let _ = writeln!(
        w,
        "// ---- Kani のハーネス（`cargo kani`）----\n//\n// 検査するスコープ: {}。unwind {unwind}。\n// 状態は任意（`State` の全部）。ただし `well_formed` と仕様の `invariant` を満たすものだけ（`kani::assume`）。\n// このスコープの外（もっと多い原子・長い列）で破れる間違いは見つけません。\n#[cfg(kani)]\nmod proofs {{\n    use super::*;\n    type Impl = {};\n",
        h.scope_text, o.impl_path
    );
    for a in &p.actions {
        let mut body = String::new();
        let _ = writeln!(body, "        let s: State = kani::any();");
        let _ = writeln!(body, "        kani::assume(s.well_formed());");
        let _ = writeln!(body, "        kani::assume(Impl::representable(&s));");
        if !p.invariants.is_empty() {
            let _ = writeln!(body, "        kani::assume(invariants(&s));");
        }
        for x in &a.params {
            let n = ident(&x.name);
            let ty = param_ty(at, x.atom);
            let _ = writeln!(body, "        let {n}: {ty} = kani::any();");
            if !at[x.atom].is_enum() {
                let _ = writeln!(
                    body,
                    "        kani::assume({n} < N_{});",
                    upper(&at[x.atom].ident)
                );
            }
        }
        let _ = writeln!(
            body,
            "        check_{}::<Impl>(&s{});",
            a.ident,
            args_pass(a)
        );
        let _ = writeln!(
            w,
            "    /// 操作 `{}`。\n    #[kani::proof]\n    #[kani::unwind({unwind})]\n    fn proof_{}() {{\n{body}    }}\n",
            a.name, a.ident
        );
    }
    let _ = writeln!(w, "}}");
    s
}

fn emit_action(w: &mut String, model: &Model, p: &Prepared, pr: &Printer, a: &ActionP) {
    let at = &p.lay.atoms;
    let sig = params_sig(p, a);
    let binds: String = a
        .params
        .iter()
        .map(|x| {
            format!(
                "    let {} = {};\n",
                var_name(model, x.var),
                param_mask(at, x.atom, &ident(&x.name))
            )
        })
        .collect();
    let guard = if a.guard.is_empty() {
        "true".to_string()
    } else {
        a.guard
            .iter()
            .map(|g| pr.boolean(g))
            .collect::<Vec<_>>()
            .join("\n        && ")
    };
    let _ = writeln!(
        w,
        "/// `action {}` のガード（実行できる条件）。\npub fn guard_{}(c: &State{sig}) -> bool {{\n    let n = c;\n{binds}    {guard}\n}}\n",
        a.name, a.ident
    );
    // 1 回の遷移 = 本体 + フレーム
    let mut parts = vec![pr.boolean(&a.body)];
    for f in &a.frames {
        match f {
            FrameP::Same(fi) => {
                let f = &p.lay.fields[*fi];
                parts.push(format!(
                    "(0..N_{}).all(|i| c.row_{}(i) == n.row_{}(i))",
                    upper(&at[f.owner].ident),
                    f.ident,
                    f.ident
                ));
            }
            FrameP::Rows(fi, idx) => {
                let f = &p.lay.fields[*fi];
                let free = if idx.is_empty() {
                    "0".to_string()
                } else {
                    idx.iter()
                        .map(|&k| var_name(model, a.params[k].var))
                        .collect::<Vec<_>>()
                        .join(" | ")
                };
                parts.push(format!(
                    "(0..N_{}).all(|i| ({free}) & bit(OFF_{} + i) != 0 || c.row_{}(i) == n.row_{}(i))",
                    upper(&at[f.owner].ident),
                    upper(&at[f.owner].ident),
                    f.ident,
                    f.ident
                ));
            }
        }
    }
    let _ = writeln!(
        w,
        "/// `action {}` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。\npub fn step_{}(c: &State, n: &State{sig}) -> bool {{\n{binds}    {}\n}}\n",
        a.name,
        a.ident,
        parts.join("\n        && ")
    );
}
