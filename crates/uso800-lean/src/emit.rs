//! 宣言の書き出し（`structure`・構造の制約・述語・関数・invariant・操作・遷移・`facts`・表明）。

use uso800_core::bounds::effective_field_mult;
use uso800_core::model::*;
use uso800_core::translate::has_arrow_mult;
use uso800_syntax::{Diagnostic, Span};

use crate::codes;
use crate::rel::*;
use crate::tr::*;

/// 構造体のあとに続く定義の本体と、あとの段が使う名前。
pub struct Emitted {
    pub structure: String,
    /// 名前空間 `<S>` の中身。
    pub body: String,
    pub spec_temporal: bool,
}

/// 表明・テスト・ブロックの本体の定義（真の側）と、あれば偽の側の定義の名前。
pub struct PropItem {
    pub text: String,
    /// 「定義されていて偽」の側の定義の名前。桁あふれ・0 での除算がありうるときだけ。
    pub neg: Option<String>,
}

/// `Decidable` のインスタンスの付け方。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dec {
    /// 付けない。
    No,
    /// 無条件に付ける（時相でない定義）。
    Static,
    /// ラッソの証拠 `[Uso800.Lasso m l p]` つきで付ける（時相の定義。反例の `decide` で使う）。
    Lasso,
}

/// 未来の時相の演算子の書き出し。これを含む定義の `Decidable` は、ラッソの証拠が要る。
/// 連言を分けるときの 1 つの定義の項の数の上限（`prop_def_conj`）。
const CONJ_CHUNK: usize = 32;

const FUTURE_COMBINATORS: [&str; 5] = [
    "Uso800.Always ",
    "Uso800.Eventually ",
    "Uso800.Until ",
    "Uso800.Releases ",
    "Uso800.NotUntil ",
];

/// 操作を引数で存在量化した式の中身（`action_exists_kind`）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum ActKind {
    /// 操作の定義の呼び出し（本体とフレームを満たす遷移）。
    Exec,
    /// ガード（本体の最上位の連言のうち、`'` も時相演算子も含まないもの）。
    Enabled,
    /// 本体とフレームをその場に展開する（過去の演算子を使う仕様で、本体に時相の演算子がある操作。Round 20）。
    Inline,
}

/// 述語・関数のどちらか。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Def {
    Pred(usize),
    Fun(usize),
}

fn ty_binders(binders: &[(String, String)]) -> String {
    binders
        .iter()
        .map(|(n, t)| format!(" ({n} : {t})"))
        .collect()
}

fn arg_names(binders: &[(String, String)]) -> String {
    binders.iter().map(|(n, _)| format!(" {n}")).collect()
}

impl<'m> Gen<'m> {
    /// 時相の仕様か（`var`・`init`・`action`・時相の式がある）。
    pub fn spec_temporal(&self) -> bool {
        let m = self.model;
        m.sigs.iter().any(|s| s.is_var)
            || m.fields.iter().any(|f| f.is_var)
            || !m.actions.is_empty()
            || m.facts.iter().any(|f| f.kind == FactKind::Init)
            || self.all_roots().iter().any(|e| self.expr_temporal(e))
    }

    /// 構造体の型（整数の仕様は幅 `N` も引数）。
    pub fn struct_ty(&self, s: &str) -> String {
        if self.int_spec {
            format!("{s} α N")
        } else {
            format!("{s} α")
        }
    }

    /// 宣言の頭の暗黙の引数（整数の仕様は `{N : Nat}` も）。
    pub fn implicit(&self) -> &'static str {
        if self.int_spec {
            "{α : Type} {N : Nat} [DecidableEq α]"
        } else {
            "{α : Type} [DecidableEq α]"
        }
    }

    fn def_header(&self, s: &str, name: &str, binders: &[(String, String)], ret: &str) -> String {
        // `all_nc` のとき、値を返す定義（関数）も `noncomputable` にする。本体の `decide` が述語の
        // `noncomputable` な `Decidable` を使うと、コンパイルできない（bugs.md B63。`Prop` の定義は
        // コンパイルしないので、そのままでよい）
        let nc = if self.all_nc && ret != "Prop" {
            "noncomputable "
        } else {
            ""
        };
        format!(
            "{nc}def {name} {} (m : {}){} : {ret} :=",
            self.implicit(),
            self.struct_ty(s),
            ty_binders(binders)
        )
    }

    fn instance_text(&self, s: &str, name: &str, binders: &[(String, String)], dec: Dec) -> String {
        let lasso = if dec == Dec::Lasso && self.past_spec {
            " {l p : Nat} [Uso800.PLasso m l p]"
        } else if dec == Dec::Lasso {
            " {l p : Nat} [Uso800.Lasso m l p]"
        } else {
            ""
        };
        // 分けた連言を持つ仕様（`export` が 2 回目に `all_nc` を立てる）の instance は、コンパイルしない（`noncomputable`）。
        // `decide` はカーネルで簡約するので、コンパイルした機械語は要らず、数百の instance があると、コンパイルが
        // 全体の時間の大半になる（連言の部分から呼ぶ定義も、同じ理由で `noncomputable` でないとコンパイルが通らない）
        let nc = if self.all_nc { "noncomputable " } else { "" };
        format!(
            "{nc}instance {} (m : {}){lasso}{} : Decidable (m.{name}{}) := by\n  unfold {name}; infer_instance\n",
            self.implicit(),
            self.struct_ty(s),
            ty_binders(binders),
            arg_names(binders)
        )
    }

    /// 連言 `parts` の `Prop` の定義。項が `CONJ_CHUNK` を超えるときは、`CONJ_CHUNK` 個ずつの小さな定義
    /// （`<name>__part<段>_<番号>`。それぞれに `Decidable`）に分け、元の定義はそれらの連言にする
    /// （Round 39。bugs.md B24: 数百項の右に入れ子の `∧` で、Lean の再帰の深さ・`Decidable` の探索が尽きた）。
    /// 項が少なければ、分けずに今までと同じ出力。`wrap_parts` は各項を括弧で包むか（`and_all_lines` と同じ）。
    #[allow(clippy::too_many_arguments)]
    fn prop_def_conj(
        &self,
        s: &str,
        name: &str,
        binders: &[(String, String)],
        parts: &[String],
        wrap_parts: bool,
        dec: Dec,
        doc: Option<&str>,
    ) -> String {
        let join = |ps: &[String]| {
            if wrap_parts {
                and_all_lines(ps)
            } else {
                ps.join(" ∧\n  ")
            }
        };
        if parts.len() <= CONJ_CHUNK {
            return self.prop_def(s, name, binders, &join(parts), dec, doc);
        }
        let (open, inner, close) = match name.strip_prefix('«').and_then(|n| n.strip_suffix('»'))
        {
            Some(n) => ("«", n, "»"),
            None => ("", name, ""),
        };
        let args = arg_names(binders);
        let base_doc = doc.unwrap_or(name);
        let mut out = String::new();
        let mut cur: Vec<String> = parts.to_vec();
        let mut level = 0;
        while cur.len() > CONJ_CHUNK {
            let mut next = Vec::new();
            for (i, chunk) in cur.chunks(CONJ_CHUNK).enumerate() {
                let cn = format!("{open}{inner}__part{level}_{i}{close}");
                out.push_str(&self.prop_def(
                    s,
                    &cn,
                    binders,
                    &join(chunk),
                    dec,
                    Some(&format!("{base_doc}（長い連言を分けた一部）")),
                ));
                next.push(format!("m.{cn}{args}"));
            }
            cur = next;
            level += 1;
        }
        out.push_str(&self.prop_def(s, name, binders, &join(&cur), dec, doc));
        out
    }

    /// `Prop` の定義（決定可能にできるものは `Decidable` のインスタンスも）。
    fn prop_def(
        &self,
        s: &str,
        name: &str,
        binders: &[(String, String)],
        body: &str,
        decidable: Dec,
        doc: Option<&str>,
    ) -> String {
        // 過去の演算子を使う仕様（Round 17）: 過去の演算子と「いまの状態だけで決まる式」は、ラッソの証拠が要らずに
        // 決められる。未来の演算子（`always` など）があるときだけ、ラッソの証拠 `PLasso` つきで決める
        // 未来の演算子（と、それを使う定義の呼び出し）がなければ、ラッソの証拠は要らない（Round 28。bugs.md B21:
        // `var` を読むだけの述語を、内包表記の中で `decide` するとき、証拠がなくて `Decidable` が見つからなかった）
        let needs_lasso = FUTURE_COMBINATORS.iter().any(|k| body.contains(k))
            || self
                .lasso_defs
                .borrow()
                .iter()
                .any(|n| body.contains(&format!("m.{n}")));
        let decidable = if decidable == Dec::Lasso && !needs_lasso {
            Dec::Static
        } else if self.past_spec && decidable == Dec::Lasso && self.past_cex_why.is_some() {
            // 反例を書き出せない仕様（述語の中に時相の演算子がある、など）の未来の演算子は、決められない
            Dec::No
        } else {
            decidable
        };
        if decidable == Dec::Lasso {
            self.lasso_defs.borrow_mut().push(name.to_string());
        }
        let mut out = String::new();
        if let Some(d) = doc {
            out.push_str(&format!("/-- {d} -/\n"));
        }
        out.push_str(&self.def_header(s, name, binders, "Prop"));
        out.push_str(&format!("\n  {body}\n"));
        if decidable != Dec::No {
            out.push_str(&self.instance_text(s, name, binders, decidable));
        }
        out.push('\n');
        out
    }

    // ---- structure ----

    pub fn emit_structure(&self, s: &str) -> Res<String> {
        let m = self.model;
        let params = if self.int_spec {
            "(α : Type) (N : Nat)"
        } else {
            "(α : Type)"
        };
        let mut out = format!(
            "structure {s} {params} where\n  /-- 宇宙（有限の原子のリスト）。量化子はすべてこれで縛る。 -/\n  univ : List α\n"
        );
        if self.seq_spec {
            out.push_str(
                "  /-- 列（`seq`）の長さの上限（`N seq` の N。添字は `0 ≤ i < seqN`。uso800 の `Bounds::seq`） -/\n  seqN : Nat\n",
            );
        }
        if self.int_ctx {
            out.push_str(
                "  /-- 整数の原子が宇宙に入るか（`m.allM`。uso800 はコマンドごとに決める。`ctx` で決まる） -/\n  ints : Bool\n",
            );
        }
        for (i, sg) in m.sigs.iter().enumerate() {
            let t = if sg.is_var { "Nat → " } else { "" };
            let kind = if sg.is_var { "var sig" } else { "sig" };
            out.push_str(&format!(
                "  /-- {kind} `{}` -/\n  {} : {t}α → Bool\n",
                sg.name, self.nm.sigs[i]
            ));
        }
        if self.str_spec {
            out.push_str(&format!(
                "  /-- `String`: 文字列の原子の集合（そのコマンドから届く文字列リテラルだけ。`strCtx` で決まる） -/\n  {} : α → Bool\n",
                self.str_name
            ));
            for (k, text) in self.lits.iter().enumerate() {
                out.push_str(&format!(
                    "  /-- 文字列のリテラル {} の原子（リテラルごとに別の原子） -/\n  {} : α\n",
                    crate::names::doc_text(text),
                    self.lit_names[k]
                ));
            }
        }
        for (i, f) in m.fields.iter().enumerate() {
            let t = if f.is_var { "Nat → " } else { "" };
            out.push_str(&format!(
                "  /-- フィールド `{}.{}` -/\n  {} : {t}{}\n",
                m.sig(f.owner).name,
                f.name,
                self.nm.fields[i],
                Gen::fn_type(&self.field_kinds(FieldId(i as u32))?)
            ));
        }
        if self.past_spec {
            out.push_str(
                "  /-- いまの位置（トレースの先頭から数えた時刻）。過去の演算子が前の状態を読めるように、`var` の値は絶対の時刻で持ち、`shift` はこれを進める。 -/\n  uso_now : Nat\n",
            );
        }
        Ok(out)
    }

    // ---- 構造の制約 ----

    /// sig の制約。`(静的, 時刻つき)`。
    fn sig_props(&mut self) -> Res<(Vec<String>, Vec<String>)> {
        let m = self.model;
        let mark = self.locals.mark();
        let a = self.locals.alloc("a");
        let b = self.locals.alloc("b");
        let (mut st, mut tm) = (Vec::new(), Vec::new());
        let an = std::slice::from_ref(&a);
        let bn = std::slice::from_ref(&b);
        let sp = Span::default();
        for (idx, sg) in m.sigs.iter().enumerate() {
            let sid = SigId(idx as u32);
            let sr = self.sig_rel(sid, sp)?;
            let mut push = |temporal: bool, p: String| {
                if temporal {
                    tm.push(p);
                } else {
                    st.push(p);
                }
            };
            if let Some(p) = sg.parent {
                let pr = self.sig_rel(p, sp)?;
                push(
                    sg.is_var || m.sig(p).is_var,
                    format!(
                        "∀ {a} ∈ m.univ, {} → {}",
                        is_true(&sr.apply(an)),
                        is_true(&pr.apply(an))
                    ),
                );
            }
            if sg.is_subset() {
                // 部分集合 sig（`sig B in A + C`）: B の原子は、親の和の原子
                let mut parts = Vec::new();
                let mut var = sg.is_var;
                for &p in &sg.subset_of {
                    parts.push(is_true(&self.sig_rel(p, sp)?.apply(an)));
                    var |= m.sig(p).is_var;
                }
                push(
                    var,
                    format!(
                        "∀ {a} ∈ m.univ, {} → {}",
                        is_true(&sr.apply(an)),
                        or_all(&parts)
                    ),
                );
            }
            for (ci, &c1) in sg.children.iter().enumerate() {
                for &c2 in &sg.children[ci + 1..] {
                    let (r1, r2) = (self.sig_rel(c1, sp)?, self.sig_rel(c2, sp)?);
                    push(
                        m.sig(c1).is_var || m.sig(c2).is_var,
                        format!(
                            "∀ {a} ∈ m.univ, ¬ ({} ∧ {})",
                            is_true(&r1.apply(an)),
                            is_true(&r2.apply(an))
                        ),
                    );
                }
            }
            if sg.is_abstract && !sg.children.is_empty() {
                let mut parts = Vec::new();
                let mut var = sg.is_var;
                for &c in &sg.children {
                    parts.push(is_true(&self.sig_rel(c, sp)?.apply(an)));
                    var |= m.sig(c).is_var;
                }
                push(
                    var,
                    format!(
                        "∀ {a} ∈ m.univ, {} → {}",
                        is_true(&sr.apply(an)),
                        or_all(&parts)
                    ),
                );
            }
            match sg.mult {
                Some(SigMult::One) => push(
                    sg.is_var,
                    format!(
                        "∃ {a} ∈ m.univ, {} ∧ ∀ {b} ∈ m.univ, {} → {b} = {a}",
                        is_true(&sr.apply(an)),
                        is_true(&sr.apply(bn))
                    ),
                ),
                Some(SigMult::Lone) => push(
                    sg.is_var,
                    format!(
                        "∀ {a} ∈ m.univ, ∀ {b} ∈ m.univ, {} → {} → {a} = {b}",
                        is_true(&sr.apply(an)),
                        is_true(&sr.apply(bn))
                    ),
                ),
                Some(SigMult::Some) => push(
                    sg.is_var,
                    format!("∃ {a} ∈ m.univ, {}", is_true(&sr.apply(an))),
                ),
                None => {}
            }
        }
        // 宇宙の原子は、ちょうど 1 つの最上位の sig に属する（`var` の sig があるときは、高々 1 つ）
        let roots: Vec<SigId> = (0..m.sigs.len())
            .map(|i| SigId(i as u32))
            .filter(|&s| m.sig(s).is_root())
            .collect();
        if !roots.is_empty() || self.str_spec {
            let any_var = roots.iter().any(|&r| m.sig(r).is_var);
            let mut terms = Vec::new();
            for &r in &roots {
                terms.push(self.sig_rel(r, sp)?.apply(an));
            }
            // 文字列の原子は、sig の原子とは別（`String` も最上位の sig と同じ扱い）
            if self.str_spec {
                terms.push(format!("m.{} {a}", self.str_name));
            }
            if any_var {
                tm.push(format!(
                    "∀ {a} ∈ m.univ, List.count true [{}] ≤ 1",
                    terms.join(", ")
                ));
            } else if terms.len() == 1 {
                st.push(format!("∀ {a} ∈ m.univ, {}", is_true(&terms[0])));
            } else {
                st.push(format!(
                    "∀ {a} ∈ m.univ, List.count true [{}] = 1",
                    terms.join(", ")
                ));
            }
        }
        self.locals.release(mark);
        Ok((st, tm))
    }

    fn arrow_ok(&mut self, m: ArrowMult, r: &Rel) -> String {
        let mult = match m {
            ArrowMult::One => Mult::One,
            ArrowMult::Lone => Mult::Lone,
            ArrowMult::Some => Mult::Some,
        };
        self.mult_prop(mult, r)
    }

    /// 矢印の多重度（入れ子も）。`row` は型 `ty` の矢印の上にある組の関係。
    fn arrow_prop(&mut self, ty: &TExpr, row: &Rel) -> Res<Option<String>> {
        // `A one -> B + C -> lone D`: 和の各項の多重度は、その項の形の中にある組にだけ課す
        if let TExprKind::Union(a, b) = &ty.kind {
            let mut parts: Vec<String> = Vec::new();
            for part in [a, b] {
                if has_arrow_mult(part) {
                    let shape = self.rel(part)?;
                    let sub = Rel::inter(row, &shape, &self.fr);
                    if let Some(p) = self.arrow_prop(part, &sub)? {
                        parts.push(p);
                    }
                }
            }
            return Ok(if parts.is_empty() {
                None
            } else {
                Some(and_all(&parts))
            });
        }
        let TExprKind::Product {
            lhs,
            rhs,
            lhs_mult,
            rhs_mult,
        } = &ty.kind
        else {
            return Ok(None);
        };
        let (a, b) = (self.rel(lhs)?, self.rel(rhs)?);
        let (la, lb) = (a.arity(), b.arity());
        let mut parts: Vec<String> = Vec::new();
        if rhs_mult.is_some() || has_arrow_mult(rhs) {
            let xs = self.fr.many(la);
            let (row2, xs2) = (row.clone(), xs.clone());
            let img = Rel::make(b.kinds(), move |y| {
                let mut args = xs2.clone();
                args.extend(y.iter().cloned());
                row2.apply(&args)
            });
            let mut inner = Vec::new();
            if let Some(mm) = rhs_mult {
                inner.push(self.arrow_ok(*mm, &img));
            }
            if let Some(p) = self.arrow_prop(rhs, &img)? {
                inner.push(p);
            }
            parts.push(format!(
                "{}{} → {}",
                forall_prefix(&xs, &a.kinds()),
                is_true(&a.apply(&xs)),
                and_all(&inner)
            ));
        }
        if lhs_mult.is_some() || has_arrow_mult(lhs) {
            let ys = self.fr.many(lb);
            let (row2, ys2) = (row.clone(), ys.clone());
            let pre = Rel::make(a.kinds(), move |x| {
                let mut args = x.to_vec();
                args.extend(ys2.iter().cloned());
                row2.apply(&args)
            });
            let mut inner = Vec::new();
            if let Some(mm) = lhs_mult {
                inner.push(self.arrow_ok(*mm, &pre));
            }
            if let Some(p) = self.arrow_prop(lhs, &pre)? {
                inner.push(p);
            }
            parts.push(format!(
                "{}{} → {}",
                forall_prefix(&ys, &b.kinds()),
                is_true(&b.apply(&ys)),
                and_all(&inner)
            ));
        }
        Ok(if parts.is_empty() {
            None
        } else {
            Some(and_all(&parts))
        })
    }

    /// フィールドの制約。`(時刻つきか, 制約の列)`。
    fn field_props(&mut self, f: FieldId) -> Res<(bool, Vec<String>)> {
        let m = self.model;
        let fd = m.field(f);
        let mark = self.locals.mark();
        let a = self.locals.alloc("a");
        let temporal = fd.is_var || m.sig(fd.owner).is_var || self.expr_temporal(&fd.ty);
        let owner = self.sig_rel(fd.owner, fd.span)?;
        let ty = self.rel(&fd.ty)?;
        let fr = self.field_rel(f, false, fd.span)?;
        let k = fd.arity;
        let mut props = Vec::new();
        // 持ち主の原子と、型の中の組だけ
        let vs = self.fr.many(k);
        props.push(format!(
            "{}{} → {} ∧ {}",
            forall_prefix(&vs, &fr.kinds()),
            is_true(&fr.apply(&vs)),
            is_true(&owner.apply(&vs[..1])),
            is_true(&ty.apply(&vs[1..]))
        ));
        // 行（持ち主ごとの像）の多重度
        let Rel::Named(fname, _) = &fr else {
            return Err(self.unsupported(fd.span, "フィールドの参照"));
        };
        let row = Rel::Named(format!("{fname} {a}"), fr.kinds()[1..].to_vec());
        let mult = match effective_field_mult(fd) {
            DeclMult::One => Some(Mult::One),
            DeclMult::Lone => Some(Mult::Lone),
            DeclMult::Some => Some(Mult::Some),
            DeclMult::Set => None,
        };
        if let Some(mu) = mult {
            let p = self.mult_prop(mu, &row);
            props.push(format!(
                "∀ {a} ∈ m.univ, {} → {}",
                is_true(&owner.apply(std::slice::from_ref(&a))),
                wrap(&p)
            ));
        }
        if has_arrow_mult(&fd.ty)
            && let Some(p) = self.arrow_prop(&fd.ty, &row)?
        {
            props.push(format!(
                "∀ {a} ∈ m.univ, {} → {}",
                is_true(&owner.apply(std::slice::from_ref(&a))),
                wrap(&p)
            ));
        }
        // `disj f, g: T`（同じ持ち主の中で値が互いに素）
        if let Some(group) = m.field_disj.iter().find(|g| g[0] == f) {
            for &g in &group[1..] {
                let gr = self.field_rel(g, false, fd.span)?;
                let Rel::Named(gname, _) = &gr else {
                    return Err(self.unsupported(fd.span, "フィールドの参照"));
                };
                let grow = Rel::Named(format!("{gname} {a}"), gr.kinds()[1..].to_vec());
                let both = Rel::inter(&row, &grow, &self.fr);
                let p = self.mult_prop(Mult::No, &both);
                props.push(format!(
                    "∀ {a} ∈ m.univ, {} → {}",
                    is_true(&owner.apply(std::slice::from_ref(&a))),
                    wrap(&p)
                ));
            }
        }
        // `f: disj T`（持ち主が違えば値が互いに素）
        if fd.disj_across {
            let b = self.locals.alloc("b");
            let row_b = Rel::Named(format!("{fname} {b}"), fr.kinds()[1..].to_vec());
            let both = Rel::inter(&row, &row_b, &self.fr);
            let p = self.mult_prop(Mult::No, &both);
            props.push(format!(
                "∀ {a} ∈ m.univ, ∀ {b} ∈ m.univ, {} → {} → {a} ≠ {b} → {}",
                is_true(&owner.apply(std::slice::from_ref(&a))),
                is_true(&owner.apply(std::slice::from_ref(&b))),
                wrap(&p)
            ));
        }
        self.locals.release(mark);
        Ok((temporal, props))
    }

    /// 構造の制約の定義一式。`structural`（と時刻つきの `structuralAt`）の定義を返す。
    fn emit_structural(&mut self, s: &str, diags: &mut Vec<Diagnostic>) -> String {
        let mut out = String::new();
        let mark = self.locals.mark();
        let old = self.set_time(Some(Time::cur()));
        let mut static_names: Vec<String> = Vec::new();
        let mut temporal_names: Vec<String> = Vec::new();
        match self.sig_props() {
            Ok((st, tm)) => {
                if !st.is_empty() {
                    let n = self.dn.take("sigRules", None);
                    out.push_str(&self.prop_def_conj(
                        s,
                        &n,
                        &[],
                        &st,
                        true,
                        Dec::Static,
                        Some("sig の構造の制約（階層・互いに素・abstract・多重度・宇宙の分割）"),
                    ));
                    static_names.push(n);
                }
                if !tm.is_empty() {
                    let n = self.dn.take("sigRulesAt", None);
                    out.push_str(&self.prop_def_conj(
                        s,
                        &n,
                        &[],
                        &tm,
                        true,
                        Dec::Lasso,
                        Some("`var` の sig の構造の制約（時刻 0 で）"),
                    ));
                    temporal_names.push(n);
                }
            }
            Err(d) => diags.push(*d),
        }
        for i in 0..self.model.fields.len() {
            let fid = FieldId(i as u32);
            match self.field_props(fid) {
                Ok((temporal, props)) => {
                    let base = format!("{}Rules", self.nm.fields[i].trim_matches(['«', '»']));
                    let doc = format!(
                        "フィールド `{}.{}` の構造の制約（型・多重度）",
                        self.model.sig(self.model.field(fid).owner).name,
                        self.model.field(fid).name
                    );
                    if temporal {
                        let n = self.dn.take(&format!("{base}At"), None);
                        out.push_str(&self.prop_def_conj(
                            s,
                            &n,
                            &[],
                            &props,
                            true,
                            Dec::Lasso,
                            Some(&doc),
                        ));
                        temporal_names.push(n);
                    } else {
                        let n = self.dn.take(&base, None);
                        out.push_str(&self.prop_def_conj(
                            s,
                            &n,
                            &[],
                            &props,
                            true,
                            Dec::Static,
                            Some(&doc),
                        ));
                        static_names.push(n);
                    }
                }
                Err(d) => diags.push(*d),
            }
        }
        let refs = |ns: &[String]| ns.iter().map(|n| format!("m.{n}")).collect::<Vec<_>>();
        let static_refs = if static_names.is_empty() {
            vec!["True".to_string()]
        } else {
            refs(&static_names)
        };
        out.push_str(&self.prop_def_conj(
            s,
            "structural",
            &[],
            &static_refs,
            false,
            Dec::Static,
            Some("構造の制約すべて（sig の階層・多重度・フィールドの型と多重度）"),
        ));
        if !temporal_names.is_empty() {
            out.push_str(&self.prop_def_conj(
                s,
                "structuralAt",
                &[],
                &refs(&temporal_names),
                false,
                Dec::Lasso,
                Some("いまの状態（時刻 0）での構造の制約（`var` が関わるもの）"),
            ));
        }
        self.set_time(old);
        self.locals.release(mark);
        out
    }

    /// コマンドの文脈（`String` に入るリテラルの原子と、整数の原子が宇宙に入るか）の定義。
    fn emit_str_ctx(&self, s: &str) -> String {
        let mut out = String::new();
        for (lits, ints, name) in &self.ctxs {
            let ls: Vec<String> = lits
                .iter()
                .map(|&k| format!("m.{}", self.lit_names[k]))
                .collect();
            let eqs: Vec<String> = ls.iter().map(|l| format!("a = {l}")).collect();
            let mut parts: Vec<String> = Vec::new();
            let mut doc = String::new();
            if self.str_spec {
                if ls.len() > 1 {
                    parts.push(format!("[{}].Nodup", ls.join(", ")));
                }
                if ls.is_empty() {
                    parts.push(format!("∀ a ∈ m.univ, m.{} a = false", self.str_name));
                } else {
                    parts.push(format!(
                        "∀ a ∈ m.univ, m.{} a = true ↔ ({})",
                        self.str_name,
                        eqs.join(" ∨ ")
                    ));
                }
                parts.extend(ls.iter().map(|l| format!("{l} ∈ m.univ")));
                let shown: Vec<String> = lits
                    .iter()
                    .map(|&k| crate::names::doc_text(&self.lits[k]))
                    .collect();
                doc.push_str(&format!(
                    "文字列の原子: `String` に入るのは、このコマンドから届く文字列リテラル（{}）だけ。リテラルはそれぞれ別の原子で、宇宙に入る。",
                    if shown.is_empty() {
                        "なし".to_string()
                    } else {
                        shown.join(", ")
                    }
                ));
            }
            if self.int_ctx {
                parts.push(format!("m.ints = {ints}"));
                if !doc.is_empty() {
                    doc.push('\n');
                }
                doc.push_str(if *ints {
                    "整数の原子: このコマンドの宇宙には整数の原子が入る（`m.allM` に整数のすべての値が入る）。"
                } else {
                    "整数の原子: このコマンドの宇宙には整数の原子が入らない（uso800 は、コマンドから届く式に `Int` の集合などがあるときだけ整数の原子を宇宙に入れる）。"
                });
            }
            out.push_str(&self.prop_def_conj(s, name, &[], &parts, true, Dec::Static, Some(&doc)));
        }
        out
    }

    // ---- 述語・関数 ----

    fn defs_in_order(&self) -> Vec<Def> {
        let m = self.model;
        let mut order: Vec<Def> = Vec::new();
        let mut seen: Vec<Def> = Vec::new();
        fn visit(g: &Gen<'_>, d: Def, order: &mut Vec<Def>, seen: &mut Vec<Def>) {
            if seen.contains(&d) {
                return;
            }
            seen.push(d);
            let body = match d {
                Def::Pred(i) => &g.model.preds[i].body,
                Def::Fun(i) => &g.model.funs[i].body,
            };
            let mut deps = Vec::new();
            body.walk(&mut |n| match &n.kind {
                TExprKind::CallPred { pred, .. } => deps.push(Def::Pred(pred.index())),
                TExprKind::CallFun { fun, .. } => deps.push(Def::Fun(fun.index())),
                _ => {}
            });
            for x in deps {
                visit(g, x, order, seen);
            }
            order.push(d);
        }
        for i in 0..m.preds.len() {
            visit(self, Def::Pred(i), &mut order, &mut seen);
        }
        for i in 0..m.funs.len() {
            visit(self, Def::Fun(i), &mut order, &mut seen);
        }
        order
    }

    fn emit_pred(&mut self, s: &str, i: usize) -> Res<String> {
        let m = self.model;
        let p = &m.preds[i];
        let mark = self.locals.mark();
        let mut binders: Vec<(String, String)> = Vec::new();
        let temporal = self.temporal_pred[i];
        let old = if temporal {
            self.set_time(Some(Time::cur()))
        } else {
            self.set_time(None)
        };
        let dec = if temporal { Dec::Lasso } else { Dec::Static };
        let r = (|| {
            binders.extend(self.bind_params(&p.params, p.span)?);
            let disj = self.disj_props(&p.disj_groups, &p.params);
            let (bp, bn) = self.pn(&p.body)?;
            let mut parts = disj.clone();
            parts.push(bp);
            let name = self.nm.preds[i].clone();
            let doc = format!("述語 `{}`", p.name);
            let mut text = self.prop_def_conj(s, &name, &binders, &parts, true, dec, Some(&doc));
            if let Some(nn) = self.nm.preds_neg[i].clone() {
                // 桁あふれがありうる述語: 「定義されていて偽」の側
                let nbody = if disj.is_empty() {
                    bn
                } else {
                    or_all(&[format!("¬ {}", wrap(&and_all(&disj))), bn])
                };
                let ndoc = format!(
                    "述語 `{}` の偽の側（定義されていて偽。桁あふれ・0 での除算は真でも偽でもない）",
                    p.name
                );
                text.push_str(&self.prop_def(s, &nn, &binders, &nbody, dec, Some(&ndoc)));
            }
            Ok(text)
        })();
        self.set_time(old);
        self.locals.release(mark);
        r
    }

    fn emit_fun(&mut self, s: &str, i: usize) -> Res<String> {
        let m = self.model;
        let f = &m.funs[i];
        let mark = self.locals.mark();
        let mut binders: Vec<(String, String)> = Vec::new();
        let temporal = self.temporal_fun[i];
        let old = if temporal {
            self.set_time(Some(Time::cur()))
        } else {
            self.set_time(None)
        };
        let r = (|| {
            binders.extend(self.bind_params(&f.params, f.span)?);
            let name = self.nm.funs[i].clone();
            if f.body.sort == Sort::Int {
                // 整数を返す関数（値は `IV N`。未定義もありうる）
                let text = self.int_term(&f.body)?;
                return Ok(format!(
                    "/-- 関数 `{}`（整数。`none` は未定義） -/\n{}\n  {}\n\n",
                    f.name,
                    self.def_header(s, &name, &binders, "IV N"),
                    text
                ));
            }
            if self.past_spec && self.past_cex_why.is_none() && self.topop_fun[i] && temporal {
                // 本体に時相の演算子がある関数（過去の演算子を使う仕様。Round 26）: 呼び出しは本体を呼び出しの場所で
                // 展開する（`inline_fun`）ので、この定義は読み手のため。集合は `Bool` でなく `Prop` の関数で書く
                // （`always` などの `Decidable` は、ラッソの上でしか作れないので、`decide` を使わない）
                let body = self.relp(&f.body)?;
                let kinds = self.kinds_of_rt(&f.ret, f.span)?;
                let vs = self.fr.many(kinds.len());
                let mut ty = String::new();
                for k in &kinds {
                    ty.push_str(k.ty());
                    ty.push_str(" → ");
                }
                ty.push_str("Prop");
                return Ok(format!(
                    "/-- 関数 `{}`（本体に時相の演算子がある。呼び出しは本体を展開する。値は `Prop` の関数） -/\n{}\n  fun {} => {}\n\n",
                    f.name,
                    self.def_header(s, &name, &binders, &ty),
                    vs.join(" "),
                    body.apply(&vs)
                ));
            }
            let body = self.rel(&f.body)?;
            if body.arity() != f.ret.arity {
                return Err(self.unsupported(f.span, "戻り値の項数が宣言と合わない関数"));
            }
            let text = self.fr_fn_bare(&body);
            let kinds = self.kinds_of_rt(&f.ret, f.span)?;
            Ok(format!(
                "/-- 関数 `{}` -/\n{}\n  {}\n\n",
                f.name,
                self.def_header(s, &name, &binders, &Gen::fn_type(&kinds)),
                text
            ))
        })();
        self.set_time(old);
        self.locals.release(mark);
        r
    }

    fn fr_fn_bare(&self, r: &Rel) -> String {
        r.as_fn_bare(&self.fr)
    }

    // ---- invariant・init・操作・遷移 ----

    fn emit_invariants(
        &mut self,
        s: &str,
        diags: &mut Vec<Diagnostic>,
    ) -> (String, Vec<(usize, bool)>) {
        let mut out = String::new();
        let mut info = Vec::new();
        for (k, f) in self.model.facts.iter().enumerate() {
            let FactKind::Invariant(name) = &f.kind else {
                continue;
            };
            let temporal = self.expr_temporal(&f.body);
            let mark = self.locals.mark();
            let binders: Vec<(String, String)> = Vec::new();
            let old = if temporal {
                self.set_time(Some(Time::cur()))
            } else {
                self.set_time(None)
            };
            match self.prop(&f.body) {
                Ok(p) => {
                    let n = self.nm.facts[k].clone();
                    let doc = match name {
                        Some(n) => format!("invariant `{n}`"),
                        None => "invariant（名前なし）".to_string(),
                    };
                    let dec = if temporal { Dec::Lasso } else { Dec::Static };
                    out.push_str(&self.prop_def(s, &n, &binders, &p, dec, Some(&doc)));
                    info.push((k, temporal));
                }
                Err(d) => diags.push(*d),
            }
            self.set_time(old);
            self.locals.release(mark);
        }
        (out, info)
    }

    fn emit_init(&mut self, s: &str, diags: &mut Vec<Diagnostic>) -> Option<String> {
        let mut parts = Vec::new();
        let old = self.set_time(Some(Time::cur()));
        for f in &self.model.facts {
            if f.kind == FactKind::Init {
                match self.prop(&f.body) {
                    Ok(p) => parts.push(p),
                    Err(d) => diags.push(*d),
                }
            }
        }
        self.set_time(old);
        if parts.is_empty() {
            return None;
        }
        Some(self.prop_def_conj(
            s,
            "init",
            &[],
            &parts,
            true,
            Dec::Lasso,
            Some("`init`: 初期状態（時刻 0）でだけ成り立つ制約"),
        ))
    }

    /// 時刻 `t` の状態と次の状態で、フィールド・sig の値が同じ。
    fn equal_rows(
        &mut self,
        now: &Rel,
        next: &Rel,
        guards: impl Fn(&[String], &[K]) -> Vec<String>,
    ) -> String {
        let vs = self.fr.many(now.arity());
        let kinds = now.kinds();
        let g = guards(&vs, &kinds);
        let eq = format!("{} = {}", now.apply(&vs), next.apply(&vs));
        if g.is_empty() {
            format!("{}{eq}", forall_prefix(&vs, &kinds))
        } else {
            format!("{}{} → {eq}", forall_prefix(&vs, &kinds), and_all(&g))
        }
    }

    fn frame_props(&mut self, a: &ActionDef, t: &Time) -> Res<Vec<String>> {
        let nt = t.next();
        let mut out = Vec::new();
        // 前後の両方の状態にある原子だけで比べる（`var` の sig があるとき）
        let common: Option<(Rel, Rel)> = if self.has_var_sig {
            let old = self.set_time(Some(t.clone()));
            let u0 = self.univ_atoms_rel(a.span);
            self.set_time(Some(nt.clone()));
            let u1 = self.univ_atoms_rel(a.span);
            self.set_time(old);
            Some((u0?, u1?))
        } else {
            None
        };
        let common_guard = move |vs: &[String], ks: &[K]| -> Vec<String> {
            match &common {
                Some((u0, u1)) => vs
                    .iter()
                    .zip(ks)
                    .filter(|(_, k)| **k == K::A)
                    .flat_map(|(v, _)| {
                        let one = std::slice::from_ref(v);
                        [is_true(&u0.apply(one)), is_true(&u1.apply(one))]
                    })
                    .collect(),
                None => Vec::new(),
            }
        };
        let old = self.set_time(Some(t.clone()));
        let r = (|| -> Res<()> {
            for (f, kind) in &a.frame.fields {
                let fd = self.model.field(*f);
                let now = self.field_rel(*f, false, fd.span)?;
                let next = self.field_rel(*f, true, fd.span)?;
                match kind {
                    FrameKind::Untouched => {
                        let p = self.equal_rows(&now, &next, &common_guard);
                        out.push(p);
                    }
                    FrameKind::Rows(ps) => {
                        let mut x: Option<Rel> = None;
                        for p in ps {
                            let r = self.var_rel(*p, fd.span)?;
                            x = Some(match x {
                                Some(acc) => Rel::union(&acc, &r, &self.fr),
                                None => r,
                            });
                        }
                        let Some(x) = x else { continue };
                        if x.kinds() != [K::A] {
                            return Err(
                                self.int_unsupported(a.span, "整数の引数で行を指す操作のフレーム")
                            );
                        }
                        let p = self.equal_rows(&now, &next, |vs, ks| {
                            let mut g = vec![format!("{} = false", x.apply(&vs[..1]))];
                            g.extend(common_guard(vs, ks));
                            g
                        });
                        out.push(p);
                    }
                    FrameKind::Full => {}
                }
            }
            for (sg, kind) in &a.frame.sigs {
                if matches!(kind, FrameKind::Untouched) {
                    let now = self.sig_rel(*sg, a.span)?;
                    let next = self.with_time(nt.clone(), |s| s.sig_rel(*sg, a.span))?;
                    out.push(self.equal_rows(&now, &next, |_, _| Vec::new()));
                }
            }
            Ok(())
        })();
        self.set_time(old);
        r?;
        Ok(out)
    }

    fn emit_action(&mut self, s: &str, ai: usize) -> Res<String> {
        let m = self.model;
        let a = &m.actions[ai];
        let mark = self.locals.mark();
        let mut binders: Vec<(String, String)> = Vec::new();
        let old = self.set_time(Some(Time::cur()));
        let r = (|| {
            binders.extend(self.bind_params(&a.params, a.span)?);
            let mut parts = self.disj_props(&a.disj_groups, &a.params);
            parts.push(self.prop(&a.body)?);
            parts.extend(self.frame_props(a, &Time::cur())?);
            let name = self.nm.actions[ai].clone();
            Ok(self.prop_def_conj(
                s,
                &name,
                &binders,
                &parts,
                true,
                Dec::Lasso,
                Some(&format!("操作 `{}`（本体とフレーム）", a.name)),
            ))
        })();
        self.set_time(old);
        self.locals.release(mark);
        r
    }

    /// 操作 `ai` を時刻 `t` でどれかの引数で実行する（`∃ 引数, …`）。
    fn action_exists(&mut self, ai: usize, t: &Time) -> Res<String> {
        self.action_exists_kind(ai, t, ActKind::Exec)
    }

    /// 操作 `ai` の引数を存在量化する式。`kind` が `Exec` なら操作の定義の呼び出し（`m.act args`）、`Enabled` なら
    /// ガード（`ActionDef::guard`。公平性の「実行できる」。Round 20）。
    fn action_exists_kind(&mut self, ai: usize, t: &Time, kind: ActKind) -> Res<String> {
        let m = self.model;
        let a = &m.actions[ai];
        let mark = self.locals.mark();
        let old = self.set_time(Some(t.clone()));
        let r = (|| {
            let mut prefix: Vec<String> = Vec::new();
            let mut args: Vec<String> = Vec::new();
            for &p in &a.params {
                let lv = m.var(p);
                let Some(dom) = lv.domain.as_deref() else {
                    return Err(self.unsupported(a.span, "引数の定義域のない操作"));
                };
                if lv.seq {
                    // 列の引数（`s: seq T`。Round 20）: 長さが `m.seqN` 以下の、定義域 `T` の原子の並びを列挙する
                    // （`Uso800.seqFns`）。「`s` が列である」制約は操作の本体に連言で足されているので、列挙は
                    // 長さと要素の定義域だけを見ればよい（添字は `0 ≤ i < seqN`）
                    let TExprKind::Product { rhs, .. } = &dom.kind else {
                        return Err(self.unsupported(a.span, "定義域の形が `seq T` でない列の引数"));
                    };
                    let er = self.rel(rhs)?;
                    // 要素は原子・整数・原子と整数の混ざり（Round 25）。添字は `BitVec N`（整数の仕様のみ）
                    if !self.int_spec || er.arity() != 1 {
                        return Err(self.unsupported(a.span, "整数の仕様でない列の引数"));
                    }
                    let ek = er.kinds()[0];
                    let n = self.locals.alloc(&lv.name);
                    let v = self.fr.next();
                    let within = format!(
                        "{}.filter fun {v} => {}",
                        ek.dom_p(),
                        er.apply(std::slice::from_ref(&v))
                    );
                    self.bind(p, Bind::Rel(Rel::Named(n.clone(), vec![K::I, ek])));
                    prefix.push(format!("∃ {n} ∈ Uso800.seqFns N ({within}) m.seqN, "));
                    args.push(n);
                    continue;
                }
                let dr = self.rel(dom)?;
                if dr.arity() > 1 {
                    // 2・3 項の関係の引数（`s: A -> B`。Round 25）: 定義域の組の部分集合を列挙する
                    // （`Uso800.subsetFns2`・`subsetFns3`。定義域の外の組は含まれない）
                    if dr.arity() > 3 {
                        return Err(self.unsupported(a.span, "4 項以上の定義域を持つ操作の引数"));
                    }
                    let kinds = dr.kinds();
                    let n = self.locals.alloc(&lv.name);
                    let vs = self.fr.many(dr.arity());
                    self.bind(p, Bind::Rel(Rel::Named(n.clone(), kinds.clone())));
                    let doms: Vec<String> = kinds.iter().map(|k| k.dom_p().to_string()).collect();
                    // 2 項以上の引数の既定の多重度は `one`（組が 1 つだけ）
                    let mult = match lv.decl_mult {
                        DeclMult::One => Some(Mult::One),
                        DeclMult::Lone => Some(Mult::Lone),
                        DeclMult::Some => Some(Mult::Some),
                        DeclMult::Set => None,
                    };
                    let mp = mult
                        .map(|mu| {
                            let r = Rel::Named(n.clone(), kinds.clone());
                            format!("({}) ∧ ", self.mult_prop(mu, &r))
                        })
                        .unwrap_or_default();
                    // 定義域に入る組だけに絞る: `∀ 組, 引数 組 → 定義域 組`
                    let sub = {
                        let r = Rel::Named(n.clone(), kinds.clone());
                        format!(
                            "{}{} → {}",
                            forall_prefix(&vs, &kinds),
                            is_true(&r.apply(&vs)),
                            is_true(&dr.apply(&vs))
                        )
                    };
                    let en = format!("Uso800.subsetFns{} {}", dr.arity(), doms.join(" "));
                    prefix.push(format!("∃ {n} ∈ {en}, ({sub}) ∧ {mp}"));
                    args.push(n);
                    continue;
                }
                let n = self.locals.alloc(&lv.name);
                let k = dr.kinds()[0];
                if self.is_int_param(p) {
                    // 整数の引数: `BitVec N` の値を存在量化し、`some` で包んで渡す
                    args.push(format!("(some {n})"));
                    self.bind(p, Bind::Atom(n.clone(), k));
                    prefix.push(format!(
                        "∃ {n} ∈ {}, {} ∧ ",
                        k.dom(),
                        is_true(&dr.apply(std::slice::from_ref(&n)))
                    ));
                    continue;
                }
                args.push(n.clone());
                if self.atom_params.contains(&p) {
                    self.bind(p, Bind::Atom(n.clone(), k));
                    prefix.push(format!(
                        "∃ {n} ∈ {}, {} ∧ ",
                        k.dom(),
                        is_true(&dr.apply(std::slice::from_ref(&n)))
                    ));
                } else {
                    // `set`・`lone`・`some` の引数は、定義域の部分集合（宇宙の部分集合の列挙。Round 15）を
                    // 存在量化する。`∃ s : α → Bool` だと `decide` できないので、定義域に入る原子の部分集合を
                    // `Uso800.subsetFns` で並べる（定義域の外の原子は含まれない。量化子はすべて宇宙で縛るので同じ意味）
                    self.bind(p, Bind::Rel(Rel::Named(n.clone(), vec![k])));
                    let v = self.fr.next();
                    let within = format!(
                        "{}.filter fun {v} => {}",
                        k.dom_p(),
                        dr.apply(std::slice::from_ref(&v))
                    );
                    let mult = match lv.decl_mult {
                        DeclMult::One => Some(Mult::One),
                        DeclMult::Lone => Some(Mult::Lone),
                        DeclMult::Some => Some(Mult::Some),
                        DeclMult::Set => None,
                    };
                    let mp = mult
                        .map(|mu| {
                            let r = Rel::Named(n.clone(), vec![k]);
                            format!("({}) ∧ ", self.mult_prop(mu, &r))
                        })
                        .unwrap_or_default();
                    prefix.push(format!("∃ {n} ∈ Uso800.subsetFns ({within}), {mp}"));
                }
            }
            let mut inner = self.disj_props(&a.disj_groups, &a.params);
            match kind {
                ActKind::Exec => inner.push(format!(
                    "{}.{}{}",
                    t.model_expr(),
                    self.nm.actions[ai],
                    args.iter().map(|x| format!(" {x}")).collect::<String>()
                )),
                ActKind::Enabled => {
                    for g in a.guard(m) {
                        inner.push(self.prop(g)?);
                    }
                }
                ActKind::Inline => {
                    inner.push(self.prop(&a.body)?);
                    // フレームは、いまの状態と次の状態だけを見る式なので、`Uso800.AtNow` に包む
                    let mark = self.locals.mark();
                    let w = self.locals.alloc("w");
                    let old = std::mem::replace(&mut self.in_atom, true);
                    let fr = self.frame_props(
                        a,
                        &Time {
                            model: w.clone(),
                            off: t.off,
                        },
                    );
                    self.in_atom = old;
                    self.locals.release(mark);
                    let fr = fr?;
                    if !fr.is_empty() {
                        inner.push(format!(
                            "Uso800.AtNow {} (fun {w} => {})",
                            t.model,
                            and_all(&fr)
                        ));
                    }
                }
            }
            let mut s = and_all(&inner);
            if !prefix.is_empty() {
                s = wrap(&s);
            }
            Ok(format!("{}{s}", prefix.concat()))
        })();
        self.set_time(old);
        self.locals.release(mark);
        r
    }

    /// 過去の演算子を使う仕様で、本体に時相の演算子がある操作か。
    fn topop_action(&self, ai: usize) -> bool {
        self.past_spec && self.has_temporal_op(&self.model.actions[ai].body)
    }

    fn has_topop_action(&self) -> bool {
        (0..self.model.actions.len()).any(|ai| self.topop_action(ai))
    }

    /// 過去の演算子を使う仕様で、本体に時相の演算子がある invariant か（`facts` の添字）。
    fn topop_invariant(&self, k: usize) -> bool {
        self.past_spec && self.has_temporal_op(&self.model.facts[k].body)
    }

    fn emit_step(&mut self, s: &str, diags: &mut Vec<Diagnostic>) -> String {
        let m = self.model;
        let mut out = String::new();
        let mark = self.locals.mark();
        let ti = Time::cur();
        // stuttering: すべての `var` の値が次の状態で変わらない
        let mut eqs: Vec<String> = Vec::new();
        let old = self.set_time(Some(ti.clone()));
        for (i, f) in m.fields.iter().enumerate() {
            if f.is_var
                && let (Ok(now), Ok(next)) = (
                    self.field_rel(FieldId(i as u32), false, f.span),
                    self.field_rel(FieldId(i as u32), true, f.span),
                )
            {
                eqs.push(self.equal_rows(&now, &next, |_, _| Vec::new()));
            }
        }
        for (i, sg) in m.sigs.iter().enumerate() {
            if sg.is_var {
                let sid = SigId(i as u32);
                if let (Ok(now), Ok(next)) = (
                    self.sig_rel(sid, sg.span),
                    self.with_time(ti.next(), |s| s.sig_rel(sid, sg.span)),
                ) {
                    eqs.push(self.equal_rows(&now, &next, |_, _| Vec::new()));
                }
            }
        }
        self.set_time(old);
        out.push_str(&self.prop_def_conj(
            s,
            "stutter",
            &[],
            &eqs,
            true,
            Dec::Lasso,
            Some("stuttering: すべての `var` の値が次の状態で変わらない"),
        ));
        let mut alts = Vec::new();
        let mut alts_now = Vec::new();
        for ai in 0..m.actions.len() {
            match self.action_exists(ai, &ti) {
                Ok(p) => {
                    if !self.topop_action(ai) {
                        alts_now.push(p.clone());
                    }
                    alts.push(p)
                }
                Err(d) => diags.push(*d),
            }
        }
        if m.options.stutter && !m.actions.is_empty() {
            alts.push("m.stutter".to_string());
            alts_now.push("m.stutter".to_string());
        }
        let body = if m.actions.is_empty() {
            "True".to_string()
        } else {
            or_all_lines(&alts)
        };
        if self.has_topop_action() {
            // 本体に時相の演算子がある操作は、いまの状態だけで決まる式ではない（`Uso800.AtNow` の中では過去を読めない）。
            // `facts` では、それ以外の選択肢だけの `stepNow` を `AtNow` に包み、時相の演算子がある操作は展開して並べる
            out.push_str(&self.prop_def(
                s,
                "stepNow",
                &[],
                &or_all_lines(&alts_now),
                Dec::Lasso,
                Some("1 回の遷移のうち、本体に時相の演算子がない操作と stuttering（過去の演算子を使う仕様で `facts` が使う）"),
            ));
        }
        out.push_str(&self.prop_def(
            s,
            "step",
            &[],
            &body,
            Dec::Lasso,
            Some("1 回の遷移: どれかの操作（引数は存在量化）を実行するか、何も変わらない（stuttering）。操作がなければ制約なし"),
        ));
        self.locals.release(mark);
        out
    }

    // ---- 公平性（Round 20。docs/spec/lean4.md 18 章） ----

    /// 公平性の仮定を書き出すか（`option fairness = off` でなく、`fair action` がある）。
    pub fn fair_export(&self) -> bool {
        self.model.options.fairness && self.model.actions.iter().any(|a| a.fair.is_some())
    }

    /// 公平な操作ごとの「実行できる」（ガード）・「実行する」（本体とフレームを満たす遷移）の定義と、公平性の仮定
    /// `fairness`（輪の上の `always eventually …`。uso800 の `fairness_gate` と同じ意味）。
    ///
    /// - 弱い: `always eventually (¬ enabled ∨ exec)`、強い: `(always eventually enabled) → (always eventually exec)`
    /// - 引数の組ごと: 引数を宇宙で全称量化し、`enabled`・`exec` は引数の定義域に入っていることも見る。操作全体（`any`）・
    ///   引数なし: 引数を存在量化する（`action_exists_kind`）
    /// - 過去の演算子を使う仕様では、いまの状態だけで決まる式なので `Uso800.AtNow` に包む（周期性を式の構造から組むため）
    fn emit_fairness(&mut self, s: &str) -> Res<String> {
        let m = self.model;
        let mut out = String::new();
        let mut conj: Vec<String> = Vec::new();
        for (ai, a) in m.actions.iter().enumerate() {
            let Some(f) = a.fair else { continue };
            let per_arg = !f.any && !a.params.is_empty();
            let base = self.nm.actions[ai].trim_matches(['«', '»']).to_string();
            let en = self.dn.take(&format!("fair_en_{base}"), None);
            let ex = self.dn.take(&format!("fair_ex_{base}"), None);
            let mark = self.locals.mark();
            let old = self.set_time(Some(Time::cur()));
            let old_atom = std::mem::replace(&mut self.in_atom, self.past_spec);
            type Parts = (Vec<(String, String)>, String, String);
            let r = (|| -> Res<Parts> {
                if per_arg {
                    // 原子の引数は `α`、整数の引数は `BitVec N`（呼び出しは `some` で包む。Round 25）
                    if let Some(p) = a
                        .params
                        .iter()
                        .find(|&&p| !self.atom_params.contains(&p) && !self.is_int_param(p))
                    {
                        return Err(err(
                            codes::FAIRNESS_NOT_EXPORTED,
                            a.span,
                            format!(
                                "公平な操作「{}」の引数 `{}` が原子・整数でないので、引数の組ごとの公平性は Lean に書き出せません（`fair any` なら書き出せます）",
                                a.name,
                                m.var(*p).name
                            ),
                            format!(
                                "the fairness of action `{}` per argument cannot be exported to Lean: parameter `{}` is neither an atom nor an integer (`fair any` can be)",
                                a.name,
                                m.var(*p).name
                            ),
                        ));
                    }
                    let mut binders: Vec<(String, String)> = Vec::new();
                    let mut call_args: Vec<String> = Vec::new();
                    for &p in &a.params {
                        let n = self.locals.alloc(&m.var(p).name);
                        if self.is_int_param(p) {
                            binders.push((n.clone(), "BitVec N".to_string()));
                            call_args.push(format!("(some {n})"));
                            self.env.insert(p, Bind::Atom(n, K::I));
                        } else {
                            binders.push((n.clone(), "α".to_string()));
                            call_args.push(n.clone());
                            self.env.insert(p, Bind::Atom(n, K::A));
                        }
                    }
                    let mut head: Vec<String> = Vec::new();
                    for (&p, (n, _)) in a.params.iter().zip(&binders) {
                        let Some(dom) = m.var(p).domain.as_deref() else {
                            return Err(self.unsupported(a.span, "引数の定義域のない操作"));
                        };
                        let dr = self.rel(dom)?;
                        head.push(is_true(&dr.apply(std::slice::from_ref(n))));
                    }
                    head.extend(self.disj_props(&a.disj_groups, &a.params));
                    let mut en_parts = head.clone();
                    for g in a.guard(m) {
                        en_parts.push(self.prop(g)?);
                    }
                    let mut ex_parts = head;
                    ex_parts.push(format!(
                        "m.{}{}",
                        self.nm.actions[ai],
                        call_args
                            .iter()
                            .map(|x| format!(" {x}"))
                            .collect::<String>()
                    ));
                    Ok((binders, and_all_lines(&en_parts), and_all_lines(&ex_parts)))
                } else {
                    let t = Time::cur();
                    let e = self.action_exists_kind(ai, &t, ActKind::Enabled)?;
                    let x = self.action_exists_kind(ai, &t, ActKind::Exec)?;
                    Ok((Vec::new(), e, x))
                }
            })();
            self.in_atom = old_atom;
            self.set_time(old);
            self.locals.release(mark);
            let (binders, en_body, ex_body) = r?;
            out.push_str(&self.prop_def(
                s,
                &en,
                &binders,
                &en_body,
                Dec::Lasso,
                Some(&format!(
                    "操作 `{}` を実行できる（公平性の「有効」。ガード: 本体の `'`・時相演算子を含まない連言）",
                    a.name
                )),
            ));
            out.push_str(&self.prop_def(
                s,
                &ex,
                &binders,
                &ex_body,
                Dec::Lasso,
                Some(&format!(
                    "操作 `{}` を実行する（公平性の「実行」: 本体とフレームを満たす遷移）",
                    a.name
                )),
            ));
            // 公平性の条件（輪の上の `always eventually`）
            let mark = self.locals.mark();
            let names: Vec<String> = if per_arg {
                a.params
                    .iter()
                    .map(|&p| self.locals.alloc(&m.var(p).name))
                    .collect()
            } else {
                Vec::new()
            };
            let (m1, m2, w) = (
                self.locals.alloc("m"),
                self.locals.alloc("m"),
                self.locals.alloc("w"),
            );
            let args: String = names.iter().map(|n| format!(" {n}")).collect();
            let atom = |f: &dyn Fn(&str) -> String| -> String {
                if self.past_spec {
                    format!("Uso800.AtNow {m2} (fun {w} => {})", f(&w))
                } else {
                    f(&m2)
                }
            };
            let always_eventually = |body: &str| {
                format!("Uso800.Always m (fun {m1} => Uso800.Eventually {m1} (fun {m2} => {body}))")
            };
            let cond = if f.strong {
                let en_i = atom(&|v| format!("{v}.{en}{args}"));
                let ex_i = atom(&|v| format!("{v}.{ex}{args}"));
                format!(
                    "({}) → ({})",
                    always_eventually(&en_i),
                    always_eventually(&ex_i)
                )
            } else {
                let body = atom(&|v| format!("¬ {v}.{en}{args} ∨ {v}.{ex}{args}"));
                always_eventually(&body)
            };
            let quant: String = names
                .iter()
                .zip(&a.params)
                .map(|(n, &p)| {
                    let d = if self.is_int_param(p) {
                        K::I.dom()
                    } else {
                        K::A.dom()
                    };
                    format!("∀ {n} ∈ {d}, ")
                })
                .collect();
            conj.push(if quant.is_empty() {
                cond
            } else {
                format!("{quant}({cond})")
            });
            self.locals.release(mark);
        }
        out.push_str(&self.prop_def_conj(
            s,
            "fairness",
            &[],
            &conj,
            true,
            Dec::Lasso,
            Some("公平性の仮定（`fair action`・`strong fair action`）。ラッソの輪の上の `always eventually …`（uso800 の `fairness_gate` と同じ意味）"),
        ));
        Ok(out)
    }

    /// 過去の演算子を使う仕様の `facts` の `always` の中身（時刻 `m_1`）で、本体に時相の演算子がある invariant・操作を
    /// 展開して並べたもの（Round 20）。いまの状態だけで決まる部分は `Uso800.AtNow` に包む。
    fn always_body_with_temporal_items(&mut self, tinv: &[usize]) -> Res<String> {
        let m = self.model;
        let mark = self.locals.mark();
        let m1 = self.locals.alloc("m");
        let t = Time::at(m1.clone());
        let old = self.set_time(Some(t.clone()));
        let r = (|| -> Res<String> {
            let mut parts: Vec<String> = Vec::new();
            if self.has_topop_action() {
                parts.push(format!("Uso800.AtNow {m1} (fun w => w.stateInv)"));
                let mut alts: Vec<String> = Vec::new();
                let has_now =
                    m.options.stutter || (0..m.actions.len()).any(|ai| !self.topop_action(ai));
                if has_now {
                    alts.push(format!("Uso800.AtNow {m1} (fun w => w.stepNow)"));
                }
                for ai in 0..m.actions.len() {
                    if self.topop_action(ai) {
                        alts.push(self.action_exists_kind(ai, &t, ActKind::Inline)?);
                    }
                }
                parts.push(or_all_lines(&alts));
            } else {
                parts.push(format!("Uso800.AtNow {m1} (fun w => w.stateInv ∧ w.step)"));
            }
            for &k in tinv {
                parts.push(self.prop(&m.facts[k].body)?);
            }
            Ok(and_all_lines(&parts))
        })();
        self.set_time(old);
        self.locals.release(mark);
        r
    }

    fn emit_facts(
        &mut self,
        s: &str,
        inv: &[(usize, bool)],
        temporal: bool,
        has_init: bool,
        diags: &mut Vec<Diagnostic>,
    ) -> String {
        let mut stat: Vec<String> = vec!["m.structural".to_string()];
        // 文字列の文脈がどのコマンドでも同じなら、`facts` に入れる（違うなら、コマンドごとに仮定として足す）
        if !self.ctxs.is_empty() && !self.ctx_per_goal() {
            stat.push(format!("m.{}", self.ctxs[0].2));
        }
        let mut each: Vec<String> = Vec::new();
        if temporal && self.has_structural_at() {
            each.push("m.structuralAt".to_string());
        }
        // 本体に時相の演算子がある invariant（過去の演算子を使う仕様）は、窓（位置 0 に取り直した値）の上では過去を
        // 読めないので、`stateInv` には入れず、`facts` で展開して並べる（Round 20）
        let mut tinv: Vec<usize> = Vec::new();
        for &(k, t) in inv {
            let n = &self.nm.facts[k];
            if t && self.topop_invariant(k) {
                tinv.push(k);
            } else if t {
                each.push(format!("m.{n}"));
            } else {
                stat.push(format!("m.{n}"));
            }
        }
        if temporal {
            let mut out = String::new();
            out.push_str(&self.prop_def_conj(
                s,
                "stateInv",
                &[],
                &each,
                true,
                Dec::Lasso,
                Some("いまの状態（時刻 0）で成り立つべき制約（構造の制約のうち `var` が関わるものと、`var` を読む invariant）"),
            ));
            out.push_str(&self.prop_def_conj(
                s,
                "staticFacts",
                &[],
                &stat,
                false,
                Dec::Static,
                Some("時刻によらない制約（構造の制約と、`var` を読まない invariant）"),
            ));
            let mut parts = vec!["m.staticFacts".to_string()];
            if self.past_spec {
                // 過去は先頭から数えるので、`m` はトレースの先頭（位置 0）
                parts.insert(0, "m.uso_now = 0".to_string());
            }
            if has_init {
                parts.push("m.init".to_string());
            }
            if self.past_spec && (!tinv.is_empty() || self.has_topop_action()) {
                match self.always_body_with_temporal_items(&tinv) {
                    Ok(b) => parts.push(format!("Uso800.Always m (fun m_1 => {b})")),
                    Err(d) => {
                        diags.push(*d);
                        parts.push("True".to_string());
                    }
                }
            } else if self.past_spec {
                parts.push(
                    "Uso800.Always m (fun m_1 => Uso800.AtNow m_1 (fun w => w.stateInv ∧ w.step))"
                        .to_string(),
                );
            } else {
                parts.push("Uso800.Always m (fun m_1 => m_1.stateInv ∧ m_1.step)".to_string());
            }
            if self.fair_export() {
                // 公平性の仮定（Round 20）。uso800 は時相の `check`・`run` の反例・例を公平なトレースに限る
                parts.push("m.fairness".to_string());
            }
            out.push_str(&self.prop_def_conj(
                s,
                "facts",
                &[],
                &parts,
                false,
                Dec::Lasso,
                Some("仕様の制約すべて（時刻によらない制約・init・すべての状態での invariant と遷移）"),
            ));
            return out;
        }
        self.prop_def_conj(
            s,
            "facts",
            &[],
            &stat,
            false,
            Dec::Static,
            Some("仕様の制約すべて（構造の制約と invariant）"),
        )
    }

    /// `var` の sig（`true`、添字）とフィールド（`false`、添字）の一覧。`shift_per` の引数の順。
    pub fn var_items(&self) -> Vec<(bool, usize)> {
        let m = self.model;
        let mut v: Vec<(bool, usize)> = Vec::new();
        for (i, sg) in m.sigs.iter().enumerate() {
            if sg.is_var {
                v.push((true, i));
            }
        }
        for (i, f) in m.fields.iter().enumerate() {
            if f.is_var {
                v.push((false, i));
            }
        }
        v
    }

    fn var_names(&self) -> Vec<String> {
        self.var_items()
            .into_iter()
            .map(|(is_sig, i)| {
                if is_sig {
                    self.nm.sigs[i].clone()
                } else {
                    self.nm.fields[i].clone()
                }
            })
            .collect()
    }

    /// 時刻をずらす `shift`・`Uso800.Shift` のインスタンスと、反例が使う `shift_per`（時相の仕様）。
    pub fn emit_shift(&self, s: &str) -> String {
        let vars = self.var_names();
        let sty = self.struct_ty(s);
        let imp = if self.int_spec {
            "{α : Type} {N : Nat}"
        } else {
            "{α : Type}"
        };
        if self.past_spec {
            return self.emit_shift_past(s, imp, &sty);
        }
        let upd = vars
            .iter()
            .map(|n| format!("{n} := fun t => m.{n} (t + n)"))
            .collect::<Vec<_>>()
            .join(", ");
        let body = if vars.is_empty() {
            "m".to_string()
        } else {
            format!("{{ m with {upd} }}")
        };
        let mut out = String::new();
        out.push_str(&format!(
            "/-- 時刻を `n` ずらした値（`var` の値を `n` 時刻先から読む。時相の式の意味は Uso800.Lasso） -/\ndef shift {imp} (m : {sty}) (n : Nat) : {sty} :=\n  {body}\n\n"
        ));
        out.push_str(&format!(
            "theorem shift_shift {imp} (m : {sty}) (a b : Nat) : shift (shift m a) b = shift m (a + b) := by\n  cases m\n  simp only [shift, Nat.add_assoc, Nat.add_comm b a]\n\n"
        ));
        out.push_str(&format!(
            "instance {imp} : Uso800.Shift ({sty}) where\n  shift := {s}.shift\n  shift_zero m := by cases m; rfl\n  shift_shift := {s}.shift_shift\n\n"
        ));
        // 反例の `Lasso` の証拠: `var` のフィールドが周期的なら `shift` も周期的
        let hyps = vars
            .iter()
            .enumerate()
            .map(|(i, n)| format!(" (h{i} : ∀ t, l ≤ t → m.{n} (t + p) = m.{n} t)"))
            .collect::<String>();
        let haves = vars
            .iter()
            .enumerate()
            .map(|(i, n)| {
                format!(
                    "  have e{i} : (fun s => m.{n} (s + (t + p))) = fun s => m.{n} (s + t) :=\n    funext fun s => by rw [← Nat.add_assoc]; exact h{i} (s + t) (by omega)\n"
                )
            })
            .collect::<String>();
        let rws = vars
            .iter()
            .enumerate()
            .map(|(i, _)| format!(", e{i}"))
            .collect::<String>();
        out.push_str(&format!(
            "theorem shift_per {imp} (m : {sty}) (l p : Nat){hyps} :\n    ∀ t, l ≤ t → Uso800.Shift.shift m (t + p) = Uso800.Shift.shift m t := by\n  intro t ht\n{haves}  show {s}.shift m (t + p) = {s}.shift m t\n  simp only [{s}.shift{rws}]\n\n"
        ));
        out
    }

    /// 過去の演算子を使う仕様の `shift`（位置 `uso_now` を進めるだけ）・`back`（戻すだけ）・`win`（位置を 0 に取り直す）と、
    /// `Uso800.Shift`・`Uso800.Hist` のインスタンス、反例の `PLasso` の証拠に使う `win_per`（Round 17）。
    /// `var` の値は絶対の時刻で持つので、過去（`uso_now` より前）も読める。
    fn emit_shift_past(&self, s: &str, imp: &str, sty: &str) -> String {
        let vars = self.var_names();
        let mut out = String::new();
        out.push_str(&format!(
            "/-- 位置を `n` 進めた値（`var` の値は絶対の時刻のまま。時相の式の意味は Uso800.Past） -/\ndef shift {imp} (m : {sty}) (n : Nat) : {sty} :=\n  {{ m with uso_now := m.uso_now + n }}\n\n"
        ));
        out.push_str(&format!(
            "theorem shift_shift {imp} (m : {sty}) (a b : Nat) : shift (shift m a) b = shift m (a + b) := by\n  cases m\n  simp only [shift, Nat.add_assoc]\n\n"
        ));
        out.push_str(&format!(
            "instance {imp} : Uso800.Shift ({sty}) where\n  shift := {s}.shift\n  shift_zero m := by cases m; rfl\n  shift_shift := {s}.shift_shift\n\n"
        ));
        out.push_str(&format!(
            "/-- 位置を `d` 戻した値（過去の演算子が使う。`d` が位置より大きいときは先頭で止まるが、過去の演算子は `d ≤ uso_now` の定義域でしか使わない）。 -/\ndef back {imp} (m : {sty}) (d : Nat) : {sty} :=\n  {{ m with uso_now := m.uso_now - d }}\n\n"
        ));
        let upd = vars
            .iter()
            .map(|n| format!("{n} := fun s => m.{n} (m.uso_now + s)"))
            .collect::<Vec<_>>()
            .join(", ");
        let sep = if vars.is_empty() { "" } else { ", " };
        out.push_str(&format!(
            "/-- 位置を 0 に取り直した値（`var` の値は、いまの位置から先だけを持つ）。「いまの状態だけで決まる式」はこの値の上で書く（`Uso800.AtNow`）。 -/\ndef win {imp} (m : {sty}) : {sty} :=\n  {{ m with {upd}{sep}uso_now := 0 }}\n\n"
        ));
        out.push_str(&format!(
            "instance {imp} : Uso800.Hist ({sty}) where\n  pos := fun m => m.uso_now\n  back := {s}.back\n  win := {s}.win\n  pos_shift := fun m n => rfl\n  back_shift := by\n    intro m j d h\n    show {s}.back ({s}.shift m j) d = {s}.shift m (j - d)\n    have h' : m.uso_now = 0 := h\n    simp only [{s}.back, {s}.shift, h']\n    simp\n\n"
        ));
        // 反例の `PLasso` の証拠: `var` のフィールドが周期的なら、`win` した値も周期的
        let hyps = vars
            .iter()
            .enumerate()
            .map(|(i, n)| format!(" (h{i} : ∀ t, l ≤ t → m.{n} (t + p) = m.{n} t)"))
            .collect::<String>();
        let haves = vars
            .iter()
            .enumerate()
            .map(|(i, n)| {
                format!(
                    "  have e{i} : (fun s => m.{n} (m.uso_now + (t + p) + s)) = fun s => m.{n} (m.uso_now + t + s) :=\n    funext fun s => by\n      rw [show m.uso_now + (t + p) + s = (m.uso_now + t + s) + p by omega]\n      exact h{i} _ (by omega)\n"
                )
            })
            .collect::<String>();
        let rws = vars
            .iter()
            .enumerate()
            .map(|(i, _)| format!(", e{i}"))
            .collect::<String>();
        out.push_str(&format!(
            "theorem win_per {imp} (m : {sty}) (l p : Nat){hyps} :\n    ∀ t, l ≤ t → Uso800.Hist.win (Uso800.Shift.shift m (t + p)) = Uso800.Hist.win (Uso800.Shift.shift m t) := by\n  intro t ht\n{haves}  show {s}.win ({s}.shift m (t + p)) = {s}.win ({s}.shift m t)\n  simp only [{s}.win, {s}.shift{rws}]\n\n"
        ));
        out
    }

    fn has_structural_at(&self) -> bool {
        self.model.sigs.iter().any(|s| s.is_var)
            || self
                .model
                .fields
                .iter()
                .any(|f| f.is_var || self.model.sig(f.owner).is_var || self.expr_temporal(&f.ty))
    }

    /// 表明・テスト・ブロックの本体を `Prop` の定義にする。時相の仕様では時刻 0 で評価する。
    /// 桁あふれ・0 での除算がありうる本体は、「偽の側」（定義されていて偽）の定義 `<name>_neg` も書く。
    pub fn emit_prop_item(
        &mut self,
        s: &str,
        name: &str,
        body: &TExpr,
        doc: &str,
    ) -> Res<PropItem> {
        let temporal = self.spec_temporal();
        let old = self.set_time(temporal.then(Time::cur));
        let r = self.pn(body);
        self.set_time(old);
        let (p, n) = r?;
        let dec = if temporal { Dec::Lasso } else { Dec::Static };
        let mut text = self.prop_def(s, name, &[], &p, dec, Some(doc));
        let neg = if self.poison(body) {
            let base = name.trim_matches(['«', '»']).to_string();
            let nn = self.dn.take(&format!("{base}_neg"), None);
            let ndoc = format!(
                "{doc}の偽の側（定義されていて偽。桁あふれ・0 での除算は真でも偽でもない）"
            );
            text.push_str(&self.prop_def(s, &nn, &[], &n, dec, Some(&ndoc)));
            Some(nn)
        } else {
            None
        };
        Ok(PropItem { text, neg })
    }

    /// 帰納法の骨組みの `always P` の `P`（いまの状態だけを見る式）を、いまの状態（時刻 0）で読む `Prop` の定義にする。
    /// `negated` なら、本体の「偽の側」（定義されていて偽）が成り立たない、という `Prop` にする
    /// （整数の仕様で、桁あふれ・0 での除算がありうる本体。Round 15）。
    pub fn emit_state_prop(
        &mut self,
        s: &str,
        name: &str,
        body: &TExpr,
        doc: &str,
        negated: bool,
    ) -> Res<String> {
        let old = self.set_time(Some(Time::cur()));
        let r = if negated {
            self.pn(body).map(|(_, n)| format!("¬ {}", wrap(&n)))
        } else {
            self.prop(body)
        };
        self.set_time(old);
        let p = r?;
        Ok(self.prop_def(s, name, &[], &p, Dec::Lasso, Some(doc)))
    }

    /// 本体の名前の割り当て（`check { … }`・`run { … }` のブロック）。
    pub fn take_name(&mut self, base: &str) -> String {
        self.dn.take(base, None)
    }

    /// 仕様全体の宣言を書き出す。
    pub fn emit(&mut self, s: &str, diags: &mut Vec<Diagnostic>) -> Emitted {
        let temporal = self.spec_temporal();
        let structure = match self.emit_structure(s) {
            Ok(t) => t,
            Err(d) => {
                diags.push(*d);
                String::new()
            }
        };
        let mut body = String::new();
        if temporal {
            body.push_str(&self.emit_shift(s));
        }
        body.push_str(&self.emit_structural(s, diags));
        if !self.ctxs.is_empty() {
            body.push_str(&self.emit_str_ctx(s));
        }
        for d in self.defs_in_order() {
            let r = match d {
                Def::Pred(i) => self.emit_pred(s, i),
                Def::Fun(i) => self.emit_fun(s, i),
            };
            match r {
                Ok(t) => body.push_str(&t),
                Err(d) => diags.push(*d),
            }
        }
        let (inv_text, inv) = self.emit_invariants(s, diags);
        body.push_str(&inv_text);
        let mut has_init = false;
        if temporal {
            if let Some(t) = self.emit_init(s, diags) {
                body.push_str(&t);
                has_init = true;
            }
            for ai in 0..self.model.actions.len() {
                match self.emit_action(s, ai) {
                    Ok(t) => body.push_str(&t),
                    Err(d) => diags.push(*d),
                }
            }
            body.push_str(&self.emit_step(s, diags));
            if self.fair_export() {
                match self.emit_fairness(s) {
                    Ok(t) => body.push_str(&t),
                    Err(d) => diags.push(*d),
                }
            }
        }
        body.push_str(&self.emit_facts(s, &inv, temporal, has_init, diags));
        Emitted {
            structure,
            body,
            spec_temporal: temporal,
        }
    }

    pub fn var_rel(&self, v: VarId, span: Span) -> Res<Rel> {
        self.env_rel(v)
            .ok_or_else(|| self.unsupported(span, "束縛されていない引数"))
    }
}

/// 項を行ごとに `∧` でつなぐ（定義の右辺用）。
fn and_all_lines(parts: &[String]) -> String {
    match parts.len() {
        0 => "True".to_string(),
        1 => parts[0].clone(),
        _ => parts
            .iter()
            .map(|p| wrap(p))
            .collect::<Vec<_>>()
            .join(" ∧\n  "),
    }
}

fn or_all_lines(parts: &[String]) -> String {
    match parts.len() {
        0 => "False".to_string(),
        1 => parts[0].clone(),
        _ => parts
            .iter()
            .map(|p| wrap(p))
            .collect::<Vec<_>>()
            .join(" ∨\n  "),
    }
}
