//! 解（`Instance` または `Trace`）の上で、文字列の式を評価する（`uso800 eval` と MCP の `eval`）。
//!
//! 流れ: 式を構文解析 → 仕様の名前を使って型検査（`typeck::check_query`）→ 評価器（`eval`）で評価。
//!
//! 式の中で使える名前:
//!
//! - 仕様の名前（sig・フィールド・述語・関数・enum の値など）
//! - **証拠の名前**（`check` の反例の `witness`、`run` の `skolems` と引数。例: `s`, `d`）。仕様の名前より優先する
//! - **原子の表示名**（`S0`, `R1` など。JSON の `label`）。仕様の名前や証拠の名前とぶつかるものは使えない。
//!   原子の id（`Staff$0`）は式の文字として書けないので、表示名で書く
//!
//! 時相の解では `state` で評価する状態を選ぶ（省くと 0）。`always`・`eventually`・`x'` はその状態からラッソをたどる。

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use uso800_syntax::ast::File;
use uso800_syntax::{DiagnosticJson, LineIndex, Severity, parse_expression};

use crate::eval::{EvalError, Evaluator, RelVal};
use crate::instance::{AtomName, Instance, name_atoms_for_eval};
use crate::model::*;
use crate::run::Skolem;
use crate::trace::Trace;
use crate::typeck::check_query;

/// 評価する解。
#[derive(Clone, Copy)]
pub enum Solution<'a> {
    Instance(&'a Instance),
    Trace(&'a Trace),
}

impl<'a> Solution<'a> {
    /// 状態の数（構造だけの解は 1）。
    pub fn num_states(&self) -> usize {
        match self {
            Solution::Instance(_) => 1,
            Solution::Trace(t) => t.states.len(),
        }
    }

    /// 状態 `t` の解（範囲外なら最後の状態）。
    pub fn state(&self, t: usize) -> &'a Instance {
        match self {
            Solution::Instance(i) => i,
            Solution::Trace(tr) => &tr.states[t.min(tr.states.len().saturating_sub(1))],
        }
    }

    /// 原子の名前（トレースは、どこかの状態にある原子をまとめた解で付けるので、状態によらず安定する）。
    pub fn names(&self, model: &Model) -> BTreeMap<usize, AtomName> {
        match self {
            Solution::Instance(i) => name_atoms_for_eval(model, i),
            Solution::Trace(t) => name_atoms_for_eval(model, &union_instance(t)),
        }
    }
}

/// どこかの状態に現れる原子・タプルをまとめた解。
fn union_instance(trace: &Trace) -> Instance {
    let mut u = trace.states[0].clone();
    for st in &trace.states[1..] {
        for (s, row) in st.sig_members.iter().enumerate() {
            for (a, &b) in row.iter().enumerate() {
                if b {
                    u.sig_members[s][a] = true;
                }
            }
        }
        for (f, set) in st.fields.iter().enumerate() {
            u.fields[f].extend(set.iter().cloned());
        }
    }
    u
}

/// 式を評価する環境。
#[derive(Clone, Copy)]
pub struct QueryEnv<'a> {
    /// 仕様の構文木（名前を引くのに使う）。
    pub file: &'a File,
    /// 仕様のソース。
    pub source: &'a str,
    pub model: &'a Model,
    pub solution: Solution<'a>,
    /// 式の中で名前で使える値（反例の証拠・`run` の引数・skolem）。
    pub named: &'a [Skolem],
    /// `inst` で名前をつけた原子（名前 → 原子の番号）。値の原子の `inst_name` になる（Round 37）。なければ空。
    pub inst_atoms: &'a [(String, usize)],
}

/// 原子への参照（id とラベル）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AtomRef {
    pub id: String,
    pub label: String,
    /// `inst` で名前をつけた原子なら、その名前（結果の `atoms[].inst_name` と同じ。Round 37）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inst_name: Option<String>,
}

/// 式の値。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum QueryValue {
    Bool {
        value: bool,
    },
    Int {
        /// 未定義（0 での除算、オーバーフローの拒否）のときは `null`。
        value: Option<i64>,
        undefined: bool,
    },
    Set {
        arity: usize,
        /// 上限までのタプル。
        tuples: Vec<Vec<AtomRef>>,
        /// 全体のタプルの数。
        count: usize,
        truncated: bool,
        /// 省いたタプルの数。
        omitted: usize,
    },
}

impl QueryValue {
    /// 真偽値なら、その値。
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            QueryValue::Bool { value } => Some(*value),
            _ => None,
        }
    }
}

/// 評価の結果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QueryOutput {
    pub expr: String,
    /// 評価した状態（構造だけの解では `null`）。
    pub state: Option<usize>,
    /// `bool` / `int` / `set`。
    #[serde(rename = "type")]
    pub type_name: &'static str,
    pub value: QueryValue,
}

impl QueryOutput {
    /// 1 行の表示（`true`、`3`、`{S0 -> R1, S0 -> R2}`）。
    pub fn display(&self) -> String {
        match &self.value {
            QueryValue::Bool { value } => value.to_string(),
            QueryValue::Int { value: Some(v), .. } => v.to_string(),
            QueryValue::Int { value: None, .. } => "（未定義）".to_string(),
            QueryValue::Set {
                tuples,
                omitted,
                count,
                ..
            } => {
                if *count == 0 {
                    return "{}".to_string();
                }
                // `inst` で名前をつけた原子は、その名前で出す（ぶつかるときは `label`。結果の表示と同じ）
                let all: Vec<&AtomRef> = tuples.iter().flatten().collect();
                let shown = |a: &AtomRef| -> String {
                    match a.inst_name.as_deref() {
                        Some(n)
                            if !all.iter().any(|b| {
                                b.id != a.id && b.inst_name.as_deref().unwrap_or(&b.label) == n
                            }) =>
                        {
                            n.to_string()
                        }
                        _ => a.label.clone(),
                    }
                };
                let mut items: Vec<String> = tuples
                    .iter()
                    .map(|t| t.iter().map(&shown).collect::<Vec<_>>().join(" -> "))
                    .collect();
                if *omitted > 0 {
                    items.push(format!("…（あと {omitted} 個）"));
                }
                format!("{{{}}}", items.join(", "))
            }
        }
    }
}

/// 評価できなかった理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    /// 構文・型の誤り（式の中の位置の診断）。
    Spec(Vec<DiagnosticJson>),
    /// `state` が範囲外など、使い方の誤り。
    Usage { ja: String, en: String },
    /// 評価器が扱えない式（文字列など）。
    Eval(String),
}

impl QueryError {
    /// 日本語の 1 行の説明。
    pub fn message(&self) -> String {
        match self {
            QueryError::Spec(ds) => ds
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect::<Vec<_>>()
                .join(" / "),
            QueryError::Usage { ja, .. } => ja.clone(),
            QueryError::Eval(s) => s.clone(),
        }
    }
}

/// 式に使える原子の表示名（`S0` など）。整数の原子は名前にできない。
fn atom_vars(model: &Model, sol: Solution<'_>) -> Vec<(String, Sort, usize)> {
    let names = sol.names(model);
    let inst = sol.state(0);
    let mut out = Vec::new();
    for (&a, n) in &names {
        if n.is_int {
            continue;
        }
        let Some(root) = inst.root_of.get(a) else {
            continue;
        };
        out.push((
            n.label.clone(),
            Sort::Rel(RelType::unary(ColType::of(Base::Sig(*root)))),
            a,
        ));
    }
    out
}

/// 集合の値を JSON の形にする。`max_tuples` を超えた分は省く。
pub fn set_value(r: &RelVal, names: &BTreeMap<usize, AtomName>, max_tuples: usize) -> QueryValue {
    let r_of = |a: usize| match names.get(&a) {
        Some(n) => AtomRef {
            id: n.id.clone(),
            label: n.label.clone(),
            inst_name: None,
        },
        None => AtomRef {
            id: format!("#{a}"),
            label: format!("#{a}"),
            inst_name: None,
        },
    };
    let count = r.tuples.len();
    let tuples: Vec<Vec<AtomRef>> = r
        .tuples
        .iter()
        .take(max_tuples)
        .map(|t| t.iter().map(|&a| r_of(a)).collect())
        .collect();
    QueryValue::Set {
        arity: r.arity,
        omitted: count.saturating_sub(tuples.len()),
        truncated: count > tuples.len(),
        count,
        tuples,
    }
}

/// 式 `expr_src` を評価する。`state` は時相の解で評価する状態（省くと 0）。
pub fn evaluate(
    env: &QueryEnv<'_>,
    expr_src: &str,
    state: Option<usize>,
    max_tuples: usize,
) -> Result<QueryOutput, QueryError> {
    let is_trace = matches!(env.solution, Solution::Trace(_));
    let n_states = env.solution.num_states();
    let t = state.unwrap_or(0);
    if t >= n_states {
        let (ja, en) = if is_trace {
            (
                format!(
                    "state {t} はありません（state は 0 から {} まで）",
                    n_states - 1
                ),
                format!("state {t} does not exist (states are 0..={})", n_states - 1),
            )
        } else {
            (
                format!(
                    "このインスタンスには状態がありません（state {t} は指定できません。0 だけです）"
                ),
                format!("this solution has no states (state {t} is out of range; only 0)"),
            )
        };
        return Err(QueryError::Usage { ja, en });
    }

    // 構文解析
    let parsed = parse_expression(expr_src);
    let index = LineIndex::new(expr_src);
    let to_json = |ds: &[uso800_syntax::Diagnostic]| -> Vec<DiagnosticJson> {
        ds.iter().map(|d| d.to_json(&index, "<expr>")).collect()
    };
    let Some(ast) = parsed.expr else {
        return Err(QueryError::Spec(to_json(&parsed.diagnostics)));
    };

    // 型検査（証拠の名前 → 原子の表示名の順）
    let locals: Vec<(String, Sort)> = env
        .named
        .iter()
        .map(|s| (s.name.clone(), env.model.var(s.var).sort.clone()))
        .collect();
    let mut atoms = atom_vars(env.model, env.solution);
    // `inst`・`--inst-from` で名前をつけた原子は、その名前（`a1`）でも書ける（仕様の名前とぶつかるときは `` `a1 ``）
    for (n, a) in env.inst_atoms {
        if let Some(sort) = atoms
            .iter()
            .find(|(_, _, x)| x == a)
            .map(|(_, s, _)| s.clone())
        {
            atoms.push((n.clone(), sort, *a));
        }
    }
    let soft: Vec<(String, Sort)> = atoms
        .iter()
        .map(|(n, s, _)| (n.clone(), s.clone()))
        .collect();
    let checked = check_query(env.file, env.source, &ast, expr_src, &locals, &soft);
    let Some(texpr) = checked.expr else {
        return Err(QueryError::Spec(to_json(&checked.diagnostics)));
    };

    // 評価
    let qmodel = &checked.model;
    let mut ev = match env.solution {
        Solution::Instance(i) => Evaluator::new(qmodel, i),
        Solution::Trace(tr) => Evaluator::for_trace(qmodel, tr),
    };
    // 同じ名前なら、あとで束縛した（証拠の）ほうが使われるので、束縛した変数の番号で値を引く
    let atom_by_name: BTreeMap<&str, usize> =
        atoms.iter().map(|(n, _, a)| (n.as_str(), *a)).collect();
    let named_by_name: BTreeMap<&str, &Skolem> =
        env.named.iter().map(|s| (s.name.as_str(), s)).collect();
    // バッククォートの原子（`` `a1 ``）は、`inst` の名前か原子の表示名で引く
    let mut by_backtick: std::collections::HashMap<String, usize> =
        atoms.iter().map(|(n, _, a)| (n.clone(), *a)).collect();
    for (n, a) in env.inst_atoms {
        by_backtick.insert(n.clone(), *a);
    }
    ev = ev.with_atoms(&by_backtick);
    for (name, v) in &checked.bound {
        if let Some(s) = named_by_name.get(name.as_str()) {
            ev.bind(*v, s.value.clone());
        } else if let Some(&a) = atom_by_name.get(name.as_str()) {
            ev.bind(*v, RelVal::atom(a));
        }
    }
    ev.set_time(t);
    let names = env.solution.names(env.model);
    let map_err = |e: EvalError| {
        let m = e.to_string();
        if m.contains("atom リテラル") {
            let mut known: Vec<&str> = env.inst_atoms.iter().map(|(n, _)| n.as_str()).collect();
            known.extend(atoms.iter().map(|(n, _, _)| n.as_str()));
            known.sort_unstable();
            known.dedup();
            let shown: Vec<String> = known.iter().take(20).map(|n| format!("`{n}")).collect();
            QueryError::Eval(format!(
                "バッククォートの原子の名前が、このインスタンスにありません。使えるのは {}{} です（`inst`・`--inst-from` の名前か、原子の表示名）",
                if shown.is_empty() {
                    "（なし）".to_string()
                } else {
                    shown.join("・")
                },
                if known.len() > 20 { "…" } else { "" }
            ))
        } else {
            QueryError::Eval(m)
        }
    };
    let (type_name, value) = match &texpr.sort {
        Sort::Bool => (
            "bool",
            QueryValue::Bool {
                value: ev.eval_bool(&texpr).map_err(map_err)?,
            },
        ),
        Sort::Int => {
            let iv = ev.eval_int(&texpr).map_err(map_err)?;
            (
                "int",
                QueryValue::Int {
                    value: (!iv.ov).then_some(iv.v),
                    undefined: iv.ov,
                },
            )
        }
        Sort::Rel(_) => {
            let r = ev.eval_rel(&texpr).map_err(map_err)?;
            let mut v = set_value(&r, &names, max_tuples);
            if let QueryValue::Set { tuples, .. } = &mut v {
                for a in tuples.iter_mut().flatten() {
                    a.inst_name = env
                        .inst_atoms
                        .iter()
                        .find(|(_, x)| names.get(x).is_some_and(|n| n.id == a.id))
                        .map(|(n, _)| n.clone());
                }
            }
            ("set", v)
        }
        Sort::Error => {
            return Err(QueryError::Eval("式の型が決まりません".to_string()));
        }
    };
    Ok(QueryOutput {
        expr: expr_src.trim().to_string(),
        state: is_trace.then_some(t),
        type_name,
        value,
    })
}

// ---- 状態の中身（MCP の `explain` が使う）----

/// 関係 1 つの中身。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RelationDump {
    pub name: String,
    /// `field` か `sig`（sig の所属は 1 項の関係として出す）。
    pub kind: &'static str,
    pub owner: String,
    pub arity: usize,
    pub tuples: Vec<Vec<AtomRef>>,
}

/// 状態 `t` の、すべての関係（フィールドと sig の所属）。`atom` があれば、その原子が出てくる関係だけ。
pub fn dump_state(
    model: &Model,
    sol: Solution<'_>,
    t: usize,
    atom: Option<usize>,
) -> Vec<RelationDump> {
    let names = sol.names(model);
    let inst = sol.state(t);
    let r_of = |a: usize| match names.get(&a) {
        Some(n) => AtomRef {
            id: n.id.clone(),
            label: n.label.clone(),
            inst_name: None,
        },
        None => AtomRef {
            id: format!("#{a}"),
            label: format!("#{a}"),
            inst_name: None,
        },
    };
    let keep = |tuple: &[usize]| atom.is_none_or(|x| tuple.contains(&x));
    let mut out = Vec::new();
    for (i, sg) in model.sigs.iter().enumerate() {
        let tuples: Vec<Vec<AtomRef>> = inst
            .members(SigId(i as u32))
            .into_iter()
            .filter(|&a| keep(&[a]))
            .map(|a| vec![r_of(a)])
            .collect();
        if atom.is_some() && tuples.is_empty() {
            continue;
        }
        out.push(RelationDump {
            name: sg.name.clone(),
            kind: "sig",
            owner: sg.name.clone(),
            arity: 1,
            tuples,
        });
    }
    for (i, fd) in model.fields.iter().enumerate() {
        let tuples: Vec<Vec<AtomRef>> = inst.fields[i]
            .iter()
            .filter(|t| keep(t))
            .map(|t| t.iter().map(|&a| r_of(a)).collect())
            .collect();
        if atom.is_some() && tuples.is_empty() {
            continue;
        }
        out.push(RelationDump {
            name: fd.name.clone(),
            kind: "field",
            owner: model.sig(fd.owner).name.clone(),
            arity: fd.arity,
            tuples,
        });
    }
    out
}

/// 原子の id か表示名から、原子の番号を探す。
pub fn find_atom(names: &BTreeMap<usize, AtomName>, key: &str) -> Option<usize> {
    names
        .iter()
        .find(|(_, n)| n.id == key)
        .or_else(|| names.iter().find(|(_, n)| n.label == key))
        .map(|(a, _)| *a)
}

/// 原子の番号の集合（重複を除く）。
pub fn atoms_of(r: &RelVal) -> BTreeSet<usize> {
    r.tuples.iter().flatten().copied().collect()
}
