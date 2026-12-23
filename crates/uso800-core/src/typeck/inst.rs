//! `inst`（部分インスタンス）の型検査（Round 26。docs/spec/grammar.md の 20 章）。
//!
//! 値の式の読み方（原子・`one sig` の名前・`+`・`->`）と、原子の所属する階層の決め方は `example` と同じ道具
//! （`example_assign`・`example_atoms`）を使う。ここでは、`inst` ならではの検査（演算子の組み合わせ・固定できない関係・
//! 境界の矛盾）と、スコープ・コマンドとの付き合わせを足す。

use std::collections::BTreeMap;

use uso800_syntax::ast::{self, DeclKind, File, InstOp};
use uso800_syntax::{Span, codes};

use super::Checker;
use crate::inst as core_inst;
use crate::model::*;

impl<'a> Checker<'a> {
    /// すべての `inst` を型検査して `model.insts` に足す（`sig`・フィールドの登録のあと、コマンドの前）。
    pub(super) fn build_insts(&mut self, file: &'a File) {
        for d in &file.decls {
            let DeclKind::Inst(decl) = &d.kind else {
                continue;
            };
            if self.inst_names.contains_key(&decl.name.text) {
                self.error(
                    codes::DUPLICATE_NAME,
                    decl.name.span,
                    format!("inst「{}」は既に宣言されています", decl.name.text),
                    format!("inst `{}` is already declared", decl.name.text),
                );
                continue;
            }
            self.inst_ctx = true;
            self.inst_json_ctx = decl.name.text == crate::inst_json::INST_FROM_NAME;
            let def = self.inst_def(decl, d.span);
            self.inst_ctx = false;
            self.inst_json_ctx = false;
            self.inst_names
                .insert(decl.name.text.clone(), self.m.insts.len());
            self.m.insts.push(def);
        }
    }

    fn inst_def(&mut self, decl: &ast::InstDecl, span: Span) -> InstDef {
        let mut assignments: Vec<InstAssign> = Vec::new();
        // ターゲットごとに、書いた演算子
        let mut seen: Vec<(ExampleTarget, Vec<InstOp>)> = Vec::new();
        for it in &decl.items {
            let a = ast::Assignment {
                name: it.name.clone(),
                value: it.value.clone(),
                span: it.span,
            };
            let Some(ea) = self.example_assign(&a) else {
                continue;
            };
            if !self.inst_target_ok(ea.target, it.name.span) {
                continue;
            }
            let name = &it.name.text;
            let ops = match seen.iter_mut().find(|(t, _)| *t == ea.target) {
                Some((_, ops)) => ops,
                None => {
                    seen.push((ea.target, Vec::new()));
                    &mut seen.last_mut().expect("push した直後").1
                }
            };
            let clash = ops.contains(&it.op)
                || (it.op == InstOp::Exact && !ops.is_empty())
                || ops.contains(&InstOp::Exact);
            if clash {
                let (ja, en) = if ops.contains(&it.op) {
                    (
                        format!(
                            "「{name}」に `{}` を 2 回書いています。1 行にまとめてください（`+` でつなぎます）",
                            it.op.text()
                        ),
                        format!(
                            "`{name}` has two `{}` lines; join them into one with `+`",
                            it.op.text()
                        ),
                    )
                } else {
                    (
                        format!(
                            "「{name}」に `=` と `in`・`ni` を一緒には書けません（`=` は下界も上界も決めます）"
                        ),
                        format!(
                            "`{name}` cannot have `=` together with `in` or `ni` (`=` fixes both bounds)"
                        ),
                    )
                };
                self.error(codes::INST_DECL, it.span, ja, en);
                continue;
            }
            ops.push(it.op);
            assignments.push(InstAssign {
                target: ea.target,
                op: it.op,
                tuples: ea.tuples,
                span: it.span,
            });
        }
        // 原子の所属は、同じ対象の行をまとめた形で決める（`example_atoms` は同じ対象の重複を許さない）
        let mut merged: BTreeMap<usize, ExampleAssign> = BTreeMap::new();
        let mut order: Vec<usize> = Vec::new();
        for a in &assignments {
            let key = match a.target {
                ExampleTarget::Sig(s) => s.index(),
                ExampleTarget::Field(f) => self.m.sigs.len() + f.index(),
            };
            match merged.get_mut(&key) {
                Some(m) => m.tuples.extend(a.tuples.iter().cloned()),
                None => {
                    order.push(key);
                    merged.insert(
                        key,
                        ExampleAssign {
                            target: a.target,
                            tuples: a.tuples.clone(),
                            span: a.span,
                        },
                    );
                }
            }
        }
        let merged: Vec<ExampleAssign> = order
            .into_iter()
            .filter_map(|k| merged.remove(&k))
            .collect();
        let atoms = self.example_atoms(&merged, None, span);
        // `one sig` の階層には、名前をつけた原子を足せない（原子は 1 つに決まっている。その sig の名前で指す）
        for (n, r) in &atoms {
            if self.m.sig(*r).mult == Some(SigMult::One) {
                let sn = self.m.sig(*r).name.clone();
                // `--inst-from` の JSON から作った `inst` では、`one sig`・enum の値の名前に `@` を付ける（grammar.md 20.10）
                let (hint_ja, hint_en) = if decl.name.text == "inst_from_json" {
                    (
                        format!(
                            "（`--inst-from` の JSON では、`\"@{sn}\"` のように `@` を付けて書きます）"
                        ),
                        format!(" (in the `--inst-from` JSON, write `\"@{sn}\"`, with the `@`)"),
                    )
                } else {
                    (String::new(), String::new())
                };
                self.error(
                    codes::INST_DECL,
                    span,
                    format!(
                        "atom `{n} は `one sig {sn}` の階層に入りますが、`one sig` の原子は 1 つに決まっています。その原子は名前（{sn}）で書いてください{hint_ja}"
                    ),
                    format!(
                        "the atom `{n} would be in `one sig {sn}`, which has exactly one atom; refer to it by the name `{sn}`{hint_en}"
                    ),
                );
            }
        }
        let def = InstDef {
            name: decl.name.text.clone(),
            span,
            assignments,
            atoms,
        };
        // inst だけで分かる矛盾
        let (_, conflicts) = core_inst::analyze(&self.m, &def);
        for c in conflicts {
            self.error(codes::INST_CONFLICT, c.span, c.ja, c.en);
        }
        def
    }

    /// 境界を書いてよい対象か（`one sig`・enum・`var` な sig・固定できないフィールドは不可）。
    fn inst_target_ok(&mut self, t: ExampleTarget, at: Span) -> bool {
        match t {
            ExampleTarget::Sig(s) => {
                let sg = self.m.sig(s).clone();
                if (sg.mult == Some(SigMult::One) && !sg.is_subset()) || sg.enum_kind.is_some() {
                    self.error(
                        codes::INST_DECL,
                        at,
                        format!(
                            "「{}」は `one sig`（enum の値・enum を含む）なので、原子が宣言で決まっています。境界は書けません",
                            sg.name
                        ),
                        format!(
                            "`{}` is a `one` sig (or an enum), whose atoms are fixed by its declaration; it cannot be bounded",
                            sg.name
                        ),
                    );
                    return false;
                }
                if crate::translate::sig_is_varying(&self.m, s) {
                    self.error(
                        codes::INST_UNSUPPORTED_TARGET,
                        at,
                        format!(
                            "「{}」は時間で変わる sig（`var`）なので、`inst` では固定できません。`var` でない sig と、`var` なフィールドの状態 0 だけを書けます",
                            sg.name
                        ),
                        format!(
                            "`{}` is a `var` sig and cannot be fixed by an `inst`; only non-`var` sigs and state 0 of `var` fields can be",
                            sg.name
                        ),
                    );
                    return false;
                }
                true
            }
            ExampleTarget::Field(f) => {
                let fd = self.m.field(f).clone();
                let reason = if fd.seq {
                    Some((
                        "列（`seq`）のフィールドは整数の添字を持つので、`inst` では固定できません",
                        "a `seq` field has integer indices and cannot be fixed by an `inst`",
                    ))
                } else if !core_inst::field_is_static(&self.m, f) && !self.var_field_ok(&fd) {
                    Some((
                        "持ち主か型に `var` な sig があるので、`inst` では固定できません",
                        "its owner or type involves a `var` sig, so it cannot be fixed by an `inst`",
                    ))
                } else {
                    None
                };
                if let Some((ja, en)) = reason {
                    self.error(
                        codes::INST_UNSUPPORTED_TARGET,
                        at,
                        format!("フィールド「{}」: {ja}", fd.name),
                        format!("field `{}`: {en}", fd.name),
                    );
                    return false;
                }
                true
            }
        }
    }

    /// `var` なフィールドで、持ち主・型が `var` な sig でないもの（状態 0 だけを固定できる）。
    fn var_field_ok(&self, fd: &FieldDef) -> bool {
        use crate::translate::sig_is_varying;
        if !fd.is_var || sig_is_varying(&self.m, fd.owner) {
            return false;
        }
        let mut v = false;
        fd.ty.walk(&mut |n| {
            if let TExprKind::Sig(s) = &n.kind
                && sig_is_varying(&self.m, *s)
            {
                v = true;
            }
        });
        !v
    }

    /// スコープの `inst 名前` を解き、スコープの数と食い違わないかを確かめる（E0361）。
    pub(super) fn scope_inst(&mut self, out: &mut ScopeSpec, name: &ast::Ident, scope_span: Span) {
        let Some(&idx) = self.inst_names.get(&name.text) else {
            let cands = self.inst_names.keys().cloned().collect();
            self.unknown_name(&name.text, name.span, "inst", cands);
            return;
        };
        out.inst = Some(idx);
        out.inst_widen = name.text == crate::inst_json::INST_FROM_NAME;
        if let Err(errs) = core_inst::adjust_scope(&self.m, out, idx) {
            for (ja, en) in errs {
                self.error(codes::INST_SCOPE, scope_span, ja, en);
            }
        }
        // 整数の値が、このコマンドの整数の幅に入るか（入らなければ形の誤り E0360。Round 37）
        let bits = out
            .bits
            .map_or(crate::bounds::DEFAULT_BITS as i64, |b| b.clamp(1, 32));
        let (lo, hi) = (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1);
        let bad: Vec<(i64, Span)> = self.m.insts[idx]
            .assignments
            .iter()
            .flat_map(|a| {
                a.tuples.iter().flatten().filter_map(move |x| match x {
                    ExampleAtom::Int(n) if *n < lo || *n > hi => Some((*n, a.span)),
                    _ => None,
                })
            })
            .collect();
        let mut seen: Vec<i64> = Vec::new();
        for (n, sp) in bad {
            if seen.contains(&n) {
                continue;
            }
            seen.push(n);
            // `--inst-from` が自動で付けた部分インスタンスなら、位置をそのコマンドのスコープにする。読み込みの側
            // （`load_with_inst_json`）が、幅に入るコマンドがほかにあれば、このコマンドにだけ付けずに読み直す
            // （警告 E0377）。ほかのコマンドの幅で、ファイル全体を失敗にしない（Round 60。B44）
            let sp = if out.inst_widen { scope_span } else { sp };
            self.error(
                codes::INST_DECL,
                sp,
                format!(
                    "整数 {n} は、このコマンドの整数の幅（{bits} bits。{lo}〜{hi}）に入りません。`N bits` で幅を上げてください（ただし整数の幅は原子を 2^N 個占めるので、ほかの原子と合わせて関係の上限（E0901）に収まる幅、たとえば 2 項の関係なら 9 bits まで（ほかの原子が 512 個以下のとき）にしてください）"
                ),
                format!(
                    "the integer {n} does not fit the integer width of this command ({bits} bits; {lo} to {hi}); raise it with `N bits` (an integer width takes 2^N atoms, so keep it where all atoms still fit the relation size limit E0901; for a binary relation, up to 9 bits while the other atoms number 512 or fewer)"
                ),
            );
        }
    }

    /// `inst` と組み合わせられないコマンド（`check inductive`・`unbounded steps`）を E0364 にする。
    pub(super) fn inst_command_check(
        &mut self,
        scope: &ScopeSpec,
        inductive: bool,
        scope_span: Option<Span>,
    ) {
        if scope.inst.is_none() {
            return;
        }
        let Some(sp) = scope_span else { return };
        if inductive {
            self.error(
                codes::INST_COMMAND,
                sp,
                "`check inductive` には `inst` を付けられません（任意の状態から始める検査なので、固定した状態 0 と合いません）".into(),
                "`inst` cannot be used with `check inductive` (it starts from an arbitrary state, which does not match a fixed state 0)".into(),
            );
        }
        if scope.unbounded_steps {
            self.error(
                codes::INST_COMMAND,
                sp,
                "`unbounded steps` には `inst` を付けられません（k-induction の step は任意の状態から始めるため、状態 0 の境界と合いません）".into(),
                "`inst` cannot be used with `unbounded steps` (the induction step starts from an arbitrary state)".into(),
            );
        }
    }
}
