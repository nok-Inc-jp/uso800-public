//! `minimize`・`maximize`（最小の反例・例）の型検査（Round 26。docs/spec/grammar.md の 22 章）。
//!
//! 目的の項目は、`atoms`（原子の総数）、整数の式、集合の式（その大きさ。`#` を省いた書き方）のどれか。
//! 式は状態 0 の値で測るので、時相の演算子・`'`・操作の発生は書けない（E0367）。

use uso800_syntax::ast::{self, ExprKind};
use uso800_syntax::codes;

use super::Checker;
use crate::model::*;

impl<'a> Checker<'a> {
    /// 目的の項目を型検査する（エラーのある項目は落とす）。
    pub(crate) fn objective_items(&mut self, items: &[ast::ObjectiveItem]) -> Vec<ObjectiveItem> {
        let mut out = Vec::new();
        for it in items {
            let text = self.text(it.span).trim().to_string();
            if matches!(&it.expr.kind, ExprKind::Name(n) if n == "atoms") {
                out.push(ObjectiveItem {
                    maximize: it.maximize,
                    kind: ObjectiveKind::Atoms,
                    text,
                    span: it.span,
                });
                continue;
            }
            let t = self.expr(&it.expr);
            let t = match &t.sort {
                Sort::Error => continue,
                Sort::Int => t,
                // 集合の式は、その大きさ（`minimize Order` は `minimize #Order`）
                Sort::Rel(_) => {
                    let span = t.span;
                    self.node(TExprKind::Card(Box::new(t)), Sort::Int, span)
                }
                Sort::Bool => {
                    self.error(
                        codes::OBJ_SORT,
                        it.span,
                        "`minimize`・`maximize` の目的は、整数の式か集合の式（その大きさ）か `atoms` でなければなりません".into(),
                        "the objective of `minimize`/`maximize` must be an integer expression, a set expression (its size) or `atoms`".into(),
                    );
                    continue;
                }
            };
            if !self.m.is_current_state_only(&t) {
                self.error(
                    codes::OBJ_TEMPORAL,
                    it.span,
                    "目的の式に時相の演算子・`'`・操作の発生は書けません（目的は状態 0 の値で測ります）".into(),
                    "the objective cannot use temporal operators, `'` or action occurrences (it is measured in state 0)".into(),
                );
                continue;
            }
            out.push(ObjectiveItem {
                maximize: it.maximize,
                kind: ObjectiveKind::Int(t),
                text,
                span: it.span,
            });
        }
        out
    }

    /// コマンドの目的（`check`・`run` の末尾の `minimize …`）。
    pub(super) fn command_objective(
        &mut self,
        obj: Option<&ast::Objective>,
        scope: &ScopeSpec,
        deadlock_or_inductive: bool,
    ) -> Option<Objective> {
        let obj = obj?;
        if deadlock_or_inductive || scope.unbounded_steps {
            self.error(
                codes::OBJ_COMMAND,
                obj.span,
                "`check deadlock`・`check inductive`・`unbounded steps` には `minimize`・`maximize` を付けられません（これらは探すインスタンスの形が違います）".into(),
                "`minimize`/`maximize` cannot be used with `check deadlock`, `check inductive` or `unbounded steps`".into(),
            );
            return None;
        }
        let items = self.objective_items(&obj.items);
        (!items.is_empty()).then_some(Objective { items })
    }
}
