//! 反例の上で、表明を破る原子の件数と一覧を数える（`uso800 check --violators`。Round 112。r109-008）。
//!
//! 表明が（空の括弧・1 つだけの `{ }` を外して）外側の `all x: S | 本体` の形のとき、
//! 評価器で `{ x: S | not (本体) }` を反例のインスタンスの上で評価する（新しい SAT の符号化はしない）。
//! 判定・終了コードは変えない。時相のインスタンスは状態 0 で数える。

use serde::Serialize;
use uso800_syntax::ast::{self, DeclKind, ExprKind, Quant};

use crate::model::{CheckTarget, CommandKind, Model};
use crate::query::{AtomRef, QueryEnv, QueryValue, Solution, evaluate};
use crate::run::Solved;

/// 結果 JSON の `violators`（`--violators` を頼んだ、反例のある `check` のときだけ）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ViolatorsJson {
    /// 数えられたか。外側が `all` の表明でなければ `false`（理由は `reason`）。
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_en: Option<String>,
    /// 量化子の変数の名前（`all a, b: S` なら `["a", "b"]`）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vars: Vec<String>,
    /// 変数の範囲（`S` のソースの文字列。変数が 1 つのときだけ）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// 表明を破る原子（変数が複数なら組）の数。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// 範囲 `S` の原子の数（変数が 1 つのときだけ）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<usize>,
    /// 破る原子（組）。上限（`max_tuples`）までで、並びは原子の番号の順。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tuples: Vec<Vec<AtomRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub omitted: Option<usize>,
}

fn unavailable(ja: &str, en: &str) -> ViolatorsJson {
    ViolatorsJson {
        available: false,
        reason: Some(ja.to_string()),
        reason_en: Some(en.to_string()),
        vars: Vec::new(),
        domain: None,
        count: None,
        total: None,
        tuples: Vec::new(),
        truncated: None,
        omitted: None,
    }
}

const NOT_ALL_JA: &str =
    "この形の表明では出せません。外側が `all x: S | …` の表明だけ対応しています";
const NOT_ALL_EN: &str = "only assertions whose outermost form is `all x: S | …` are supported";

/// `index` 番のコマンド（反例のある `check`）の反例 `solved` の上で、表明を破る原子を数える。
pub fn compute(
    file: &ast::File,
    source: &str,
    model: &Model,
    index: usize,
    solved: &Solved,
    inst_atoms: &[(String, usize)],
    max_tuples: usize,
) -> ViolatorsJson {
    let cmd = &model.commands[index];
    let CommandKind::Check(target) = &cmd.kind else {
        return unavailable(NOT_ALL_JA, NOT_ALL_EN);
    };
    // 表明の本体（並べた式）を、AST から探す。モジュールから来た宣言は位置がずれているので扱わない
    let exprs: Option<&[ast::Expr]> = match target {
        CheckTarget::Assert(id) => {
            let name = &model.assert(*id).name;
            file.decls.iter().find_map(|d| match &d.kind {
                DeclKind::Assert { name: n, body } if !d.imported && n.text == *name => {
                    Some(body.exprs.as_slice())
                }
                _ => None,
            })
        }
        CheckTarget::Block(_) => file.decls.iter().find_map(|d| match &d.kind {
            DeclKind::Check(c) if !d.imported && d.span == cmd.span => match &c.target {
                ast::CheckTarget::Block(b) => Some(b.exprs.as_slice()),
                _ => None,
            },
            _ => None,
        }),
        _ => None,
    };
    let Some(exprs) = exprs else {
        return unavailable(NOT_ALL_JA, NOT_ALL_EN);
    };
    // 1 つだけの式（`{ }` の入れ子は外す）が `all` か
    let mut cur = match exprs {
        [e] => e,
        _ => return unavailable(NOT_ALL_JA, NOT_ALL_EN),
    };
    while let ExprKind::Block(v) = &cur.kind {
        match v.as_slice() {
            [e] => cur = e,
            _ => return unavailable(NOT_ALL_JA, NOT_ALL_EN),
        }
    }
    let ExprKind::Quant {
        quant: Quant::All,
        decls,
        body,
    } = &cur.kind
    else {
        return unavailable(NOT_ALL_JA, NOT_ALL_EN);
    };
    if decls.iter().any(|d| d.mult.is_some() || d.seq) {
        return unavailable(
            "量化子に多重度（`one`・`lone` など）や `seq` がある表明では出せません",
            "quantifiers with a multiplicity or `seq` are not supported",
        );
    }
    let text = |s: uso800_syntax::Span| source.get(s.start..s.end).map(str::to_string);
    let (Some(body_text), Some(decl_texts)) = (
        text(body.span),
        decls
            .iter()
            .map(|d| text(d.span))
            .collect::<Option<Vec<_>>>(),
    ) else {
        return unavailable(NOT_ALL_JA, NOT_ALL_EN);
    };
    let vars: Vec<String> = decls
        .iter()
        .flat_map(|d| d.names.iter().map(|n| n.text.clone()))
        .collect();
    let named: Vec<_> = solved
        .params
        .iter()
        .chain(&solved.witness)
        .cloned()
        .collect();
    let solution = match &solved.trace {
        Some(t) => Solution::Trace(t),
        None => Solution::Instance(&solved.instance),
    };
    let env = QueryEnv {
        file,
        source,
        model,
        solution,
        named: &named,
        inst_atoms,
    };
    let expr = format!("{{ {} | not ({body_text}) }}", decl_texts.join(", "));
    let out = match evaluate(&env, &expr, None, max_tuples) {
        Ok(o) => o,
        Err(e) => {
            let m = e.message();
            return unavailable(
                &format!("評価できなかったので出せません（{m}）"),
                &format!("could not evaluate ({m})"),
            );
        }
    };
    let QueryValue::Set {
        tuples,
        count,
        truncated,
        omitted,
        ..
    } = out.value
    else {
        return unavailable(NOT_ALL_JA, NOT_ALL_EN);
    };
    // 変数が 1 つなら、範囲の原子の数も出す
    let (domain, total) = match decls.as_slice() {
        [d] if d.names.len() == 1 => {
            let ty = text(d.ty.span);
            let total = ty
                .as_deref()
                .and_then(|t| evaluate(&env, t, None, 1).ok())
                .and_then(|o| match o.value {
                    QueryValue::Set { count, .. } => Some(count),
                    _ => None,
                });
            (ty, total)
        }
        _ => (None, None),
    };
    ViolatorsJson {
        available: true,
        reason: None,
        reason_en: None,
        vars,
        domain,
        count: Some(count),
        total,
        tuples,
        truncated: Some(truncated),
        omitted: Some(omitted),
    }
}
