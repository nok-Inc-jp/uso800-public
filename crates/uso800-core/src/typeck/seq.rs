//! 列（`seq`。Round 16）。
//!
//! - フィールドの型 `f: seq T` は、型検査で `SeqInts -> lone T` の矢印にする。0 から連続した添字だけを持つ
//!   制約は、持ち主ごとの invariant（`__seq_contig`）として足す。
//! - 列の演算（`first[s]`・`add[s, e]` など。Alloy の `util/sequniv` に当たる）は、uso800 の式で書いた
//!   マクロ（[`PRELUDE`]）を、引数の型ごとに 1 つの関数（述語）にして呼ぶ。関数は普通の `FunDef` なので、
//!   翻訳・評価・Lean への書き出しは何も足さずに動く。Alloy への書き出しだけが `seq_op` の印を見て、
//!   `util/sequniv` の同名の関数をそのまま呼ぶ。

use std::collections::HashMap;
use std::sync::OnceLock;

use uso800_syntax::ast::{DeclKind, DeclMult, Ident, MacroDecl};
use uso800_syntax::{Span, codes};

use super::{Bind, Checker};
use crate::model::*;

/// 組み込みの演算の定義（uso800 の式）。名前は `__seq_` で始める（利用者の名前とぶつからないため）。
/// `__seq_Int` は列の添字の集合（`0 .. N-1`。`N seq` の N。Alloy の `seq/Int`）。
const PRELUDE: &str = r"
let __seq_zero = {z: Int | z = 0}
let __seq_inds[s] = s >> univ
let __seq_elems[s] = Int >> s
let __seq_first[s] = __seq_zero >> s
let __seq_at[s, i] = i >> s
let __seq_lastIdx[s] = {i: s >> univ | all j: s >> univ | j <= i}
let __seq_last[s] = __seq_lastIdx[s] >> s
let __seq_afterLastIdx[s] = {i: __seq_Int - (s >> univ) | all j: __seq_Int - (s >> univ) | i <= j}
let __seq_indsOf[s, e] = s >> e
let __seq_idxOf[s, e] = {i: s >> e | all j: s >> e | i <= j}
let __seq_lastIdxOf[s, e] = {i: s >> e | all j: s >> e | j <= i}
let __seq_isEmpty[s] = no s
let __seq_hasDups[s] = #(Int >> s) < #(s >> univ)
let __seq_add[s, e] = s + (__seq_afterLastIdx[s] -> e)
let __seq_butlast[s] = s - (__seq_lastIdx[s] -> univ)
let __seq_rest[s] = {i: __seq_Int, x: Int >> s | some k: s >> univ | i = minus[k, 1] and (k -> x) in s}
let __seq_setAt[s, i, e] = (i in (s >> univ)) => (s ++ (i -> e)) else s
let __seq_insert[s, i, e] = (i in ((s >> univ) + __seq_afterLastIdx[s])) => {j: __seq_Int, x: (Int >> s) + e | (j < i and (j -> x) in s) or (j = i and x in e) or (j > i and some k: s >> univ | k = minus[j, 1] and (k -> x) in s)} else s
let __seq_delete[s, i] = (i in (s >> univ)) => {j: __seq_Int, x: Int >> s | (j < i and (j -> x) in s) or (j >= i and some k: s >> univ | minus[k, 1] = j and (k -> x) in s)} else s
let __seq_append[s, t] = s + {j: __seq_Int, x: Int >> t | some n: __seq_afterLastIdx[s] | some k: t >> univ | k = minus[j, n] and (k -> x) in t}
let __seq_subseq[s, from, to] = {j: __seq_Int, x: Int >> s | from >= 0 and some k: s >> univ | k >= from and k <= to and j = minus[k, from] and (k -> x) in s}
let __seq_contig[s] = all i: s >> univ | all j: __seq_Int | j < i implies j in (s >> univ)
let __seq_valid[s] = (all i: s >> univ | lone (i >> s)) and (all i: s >> univ | all j: __seq_Int | j < i implies j in (s >> univ))
";

/// 引数の種類。
#[derive(Clone, Copy, PartialEq, Eq)]
enum P {
    /// 列（添字の列が整数の 2 項の関係）。
    Seq,
    /// 要素（1 項の集合。整数も可）。
    Elem,
    /// 添字（整数）。
    Idx,
}

struct OpInfo {
    /// 利用者が書く名前（Alloy の `util/sequniv` と同じ）。
    name: &'static str,
    /// 述語か（真偽値を返す）。
    pred: bool,
    params: &'static [P],
    /// 定義のマクロの引数名（`PRELUDE` と同じ順）。
    names: &'static [&'static str],
}

const OPS: &[OpInfo] = &[
    op("first", false, &[P::Seq], &["s"]),
    op("last", false, &[P::Seq], &["s"]),
    op("rest", false, &[P::Seq], &["s"]),
    op("butlast", false, &[P::Seq], &["s"]),
    op("elems", false, &[P::Seq], &["s"]),
    op("inds", false, &[P::Seq], &["s"]),
    op("lastIdx", false, &[P::Seq], &["s"]),
    op("afterLastIdx", false, &[P::Seq], &["s"]),
    op("idxOf", false, &[P::Seq, P::Elem], &["s", "e"]),
    op("lastIdxOf", false, &[P::Seq, P::Elem], &["s", "e"]),
    op("indsOf", false, &[P::Seq, P::Elem], &["s", "e"]),
    op("isEmpty", true, &[P::Seq], &["s"]),
    op("hasDups", true, &[P::Seq], &["s"]),
    op("add", false, &[P::Seq, P::Elem], &["s", "e"]),
    op("setAt", false, &[P::Seq, P::Idx, P::Elem], &["s", "i", "e"]),
    op(
        "insert",
        false,
        &[P::Seq, P::Idx, P::Elem],
        &["s", "i", "e"],
    ),
    op("delete", false, &[P::Seq, P::Idx], &["s", "i"]),
    op("append", false, &[P::Seq, P::Seq], &["s", "t"]),
    op(
        "subseq",
        false,
        &[P::Seq, P::Idx, P::Idx],
        &["s", "from", "to"],
    ),
    // Alloy の `s[i]`（箱の結合）に当たる。uso800 には `[ ]` の結合がないので、名前をつけた
    op("at", false, &[P::Seq, P::Idx], &["s", "i"]),
    // フィールド `f: seq T` の「0 から連続している」制約（利用者は書かない）
    op("__contig", true, &[P::Seq], &["s"]),
    // 述語・操作の引数 `s: seq T` が「列である」制約（添字ごとに高々 1 つの要素で、0 から連続）
    op("__valid", true, &[P::Seq], &["s"]),
];

const fn op(
    name: &'static str,
    pred: bool,
    params: &'static [P],
    names: &'static [&'static str],
) -> OpInfo {
    OpInfo {
        name,
        pred,
        params,
        names,
    }
}

/// 利用者が書ける列の演算の名前（「もしかして」の候補）。
pub(crate) fn op_names() -> impl Iterator<Item = &'static str> {
    OPS.iter().map(|o| o.name).filter(|n| !n.starts_with("__"))
}

/// 組み込みの演算の定義（解析済み）。
fn prelude() -> &'static [MacroDecl] {
    static P: OnceLock<Vec<MacroDecl>> = OnceLock::new();
    P.get_or_init(|| {
        let parsed = uso800_syntax::parse("<seq-prelude>", PRELUDE);
        assert!(
            !parsed.has_errors(),
            "seq の定義の構文エラー: {:?}",
            parsed.diagnostics
        );
        parsed
            .file
            .decls
            .into_iter()
            .filter_map(|d| match d.kind {
                DeclKind::Macro(m) => Some(m),
                _ => None,
            })
            .collect()
    })
}

/// 型検査の `macro_names` に入れる組み込みのマクロ。
pub(crate) fn builtin_macros<'a>() -> HashMap<String, &'a MacroDecl> {
    prelude().iter().map(|m| (m.name.text.clone(), m)).collect()
}

fn op_by_name(name: &str) -> Option<&'static OpInfo> {
    OPS.iter().find(|o| o.name == name)
}

/// `name` が利用者の書ける列の演算で、引数がちょうど `n` 個か。
///
/// 開いたモジュールの名前（`util/ordering` の `first` など、引数 0 個）と列の演算（`first[s]`）が
/// 同じ名前のとき、呼び出し側は引数の数で見分ける（Alloy が引数で見分けるのと同じ考え方）。
pub(crate) fn is_seq_op_with_arity(name: &str, n: usize) -> bool {
    op_by_name(name).is_some_and(|o| !o.name.starts_with("__") && o.params.len() == n)
}

impl Checker<'_> {
    /// `name[args]` が列の演算なら、その呼び出し（`CallFun`・`CallPred`）にする。列の演算でなければ `None`。
    /// 利用者が同じ名前の述語・関数・マクロを定義していれば、呼び出し側が先にそちらを選ぶ。
    pub(crate) fn seq_call(&mut self, name: &Ident, targs: &[TExpr], span: Span) -> Option<TExpr> {
        let op = op_by_name(&name.text).filter(|o| !o.name.starts_with("__"))?;
        Some(self.seq_call_op(op, name, targs, span))
    }

    fn seq_call_op(
        &mut self,
        op: &'static OpInfo,
        name: &Ident,
        targs: &[TExpr],
        span: Span,
    ) -> TExpr {
        let fail = |c: &mut Self| -> TExpr {
            if op.pred {
                TExpr::new(TExprKind::Error, Sort::Bool, span)
            } else {
                let _ = c;
                TExpr::error(span)
            }
        };
        if targs.len() != op.params.len() {
            self.error(
                codes::ARG_COUNT,
                span,
                format!(
                    "「{}」の引数は {} 個ですが、{} 個渡しています",
                    name.text,
                    op.params.len(),
                    targs.len()
                ),
                format!(
                    "`{}` takes {} argument(s), but {} given",
                    name.text,
                    op.params.len(),
                    targs.len()
                ),
            );
            return fail(self);
        }
        // 引数の型を決める
        let mut types: Vec<RelType> = Vec::new();
        let mut ok = true;
        for (k, (a, p)) in targs.iter().zip(op.params).enumerate() {
            match self.seq_param_type(op, k, a, *p) {
                Some(t) => types.push(t),
                None => ok = false,
            }
        }
        if !ok {
            return fail(self);
        }
        let Some((id, is_pred)) = self.seq_instance(op, &types, span) else {
            return fail(self);
        };
        if is_pred {
            TExpr::new(
                TExprKind::CallPred {
                    pred: PredId(id),
                    args: targs.to_vec(),
                },
                Sort::Bool,
                span,
            )
        } else {
            let ret = self.m.funs[id as usize].ret.clone();
            TExpr::new(
                TExprKind::CallFun {
                    fun: FunId(id),
                    args: targs.to_vec(),
                },
                Sort::Rel(ret),
                span,
            )
        }
    }

    /// 列の演算の引数 `a`（`k` 番目）の、関数の引数としての型。形が合わなければ診断を出して `None`。
    fn seq_param_type(&mut self, op: &OpInfo, k: usize, a: &TExpr, p: P) -> Option<RelType> {
        let int_set = RelType::unary(ColType::of(Base::Int));
        match (&a.sort, p) {
            (Sort::Error, _) => None,
            (Sort::Int, P::Idx | P::Elem) => Some(int_set),
            (Sort::Rel(r), P::Idx) if r.is_int_set() => Some(int_set),
            (Sort::Rel(r), P::Elem) if r.arity == 1 => Some(r.clone()),
            (Sort::Rel(r), P::Seq) if r.arity == 2 => {
                if r.columns[0].may_contain(Base::Int) {
                    Some(RelType::new(vec![
                        ColType::of(Base::Int),
                        r.columns[1].clone(),
                    ]))
                } else {
                    self.error(
                        codes::SEQ_USE,
                        a.span,
                        format!(
                            "「{}」の {} 番目の引数は列（添字が整数の 2 項の関係）ですが、先頭の列が整数ではありません",
                            op.name,
                            k + 1
                        ),
                        format!(
                            "argument {} of `{}` must be a sequence (a binary relation indexed by integers), but its first column is not an integer",
                            k + 1,
                            op.name
                        ),
                    );
                    None
                }
            }
            (sort, p) => {
                let (ja, en) = match p {
                    P::Seq => ("列（2 項の関係）", "a sequence (a binary relation)"),
                    P::Elem => ("要素（1 項の集合）", "an element (a unary set)"),
                    P::Idx => ("整数", "an integer"),
                };
                let got_ja = match sort {
                    Sort::Bool => "真偽値".to_string(),
                    Sort::Int => "整数".to_string(),
                    Sort::Rel(r) => format!("{} 項の関係", r.arity),
                    Sort::Error => "?".to_string(),
                };
                let got_en = match sort {
                    Sort::Bool => "a boolean".to_string(),
                    Sort::Int => "an integer".to_string(),
                    Sort::Rel(r) => format!("a relation of arity {}", r.arity),
                    Sort::Error => "?".to_string(),
                };
                // Alloy の `add[a, b]`（整数の足し算）の取り違え（Round 111。r89-001）。uso800 の整数の足し算は `plus[a, b]`
                let int_add = op.name == "add"
                    && k == 0
                    && matches!(p, P::Seq)
                    && match sort {
                        Sort::Int => true,
                        Sort::Rel(r) => r.is_int_set(),
                        _ => false,
                    };
                let (hint_ja, hint_en) = if int_add {
                    (
                        "。整数の足し算は `plus[a, b]` と書きます（`add` は列の末尾に要素を足す関数です）",
                        " (integer addition is written `plus[a, b]`; `add` appends an element to a sequence)",
                    )
                } else {
                    ("", "")
                };
                self.error(
                    codes::SEQ_USE,
                    a.span,
                    format!(
                        "「{}」の {} 番目の引数には{ja}が必要ですが、{got_ja}が渡されています{hint_ja}",
                        op.name,
                        k + 1
                    ),
                    format!(
                        "argument {} of `{}` must be {en}, but {got_en} was given{hint_en}",
                        k + 1,
                        op.name
                    ),
                );
                None
            }
        }
    }

    /// 演算 `op` の、引数の型 `types` のときの関数（述語）を作る（同じ型ならすでにあるものを使う）。
    /// 返すのは（番号, 述語か）。
    fn seq_instance(
        &mut self,
        op: &'static OpInfo,
        types: &[RelType],
        span: Span,
    ) -> Option<(u32, bool)> {
        let key = (op.name, types.to_vec());
        if let Some(&(id, p)) = self
            .seq_instances
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
        {
            return Some((id, p));
        }
        let macro_name = format!("__seq_{}", op.name.trim_start_matches("__"));
        let md = *self.macro_names.get(&macro_name)?;
        // 引数（関数の引数の変数）
        let mut params: Vec<VarId> = Vec::new();
        let mut frame: Vec<(String, Bind)> = Vec::new();
        for (n, t) in op.names.iter().zip(types) {
            let id = Ident {
                text: (*n).to_string(),
                span,
            };
            let v = self.new_var(&id, Sort::Rel(t.clone()), DeclMult::Set);
            frame.push(((*n).to_string(), Bind::Var(v)));
            params.push(v);
        }
        // 定義の本体を、引数を変数にして型検査する（展開中のマクロの呼び出しは、その中の名前だけを見る）
        let saved = std::mem::take(&mut self.scopes);
        self.scopes.push(frame);
        let errs_before = self.diags.len();
        self.macro_stack.push(macro_name.clone());
        let body = self.expr(&md.body);
        self.macro_stack.pop();
        self.scopes = saved;
        if self.diags.len() != errs_before || body.is_error() {
            // 引数の形は呼び出し側で確かめてあるので、ここに来るのは定義の誤り。診断は呼び出しの位置に付け替える
            let moved: Vec<_> = self.diags.drain(errs_before..).collect();
            for mut d in moved {
                d.span = span;
                self.diags.push(d);
            }
            return None;
        }
        let name = format!("__seq_{}", op.name.trim_start_matches("__"));
        // `util/sequniv` にある名前（`at` と `contig` は uso800 の追加。書き出しが特別に扱う）
        let seq_op: Option<&'static str> = Some(op.name.trim_start_matches("__"));
        let (id, is_pred) = if op.pred {
            let id = self.m.preds.len() as u32;
            self.m.preds.push(PredDef {
                name,
                span,
                params,
                disj_groups: Vec::new(),
                body,
                seq_op,
            });
            (id, true)
        } else {
            let ret = match &body.sort {
                Sort::Rel(r) => r.clone(),
                _ => return None,
            };
            let id = self.m.funs.len() as u32;
            self.m.funs.push(FunDef {
                name,
                span,
                params,
                disj_groups: Vec::new(),
                ret,
                ret_mult: DeclMult::Set,
                body,
                seq_op,
            });
            (id, false)
        };
        self.seq_instances.push((key, (id, is_pred)));
        Some((id, is_pred))
    }

    /// フィールド `f: seq T` の型（`SeqInts -> lone T`）。`elem` は `T` の式（1 項でなければ診断）。
    pub(crate) fn seq_field_type(&mut self, elem: TExpr, span: Span) -> TExpr {
        match &elem.sort {
            Sort::Error => return TExpr::error(span),
            Sort::Rel(r) if r.arity == 1 => {}
            Sort::Int => {}
            s => {
                let ja = match s {
                    Sort::Rel(r) => format!("{} 項の関係", r.arity),
                    _ => "真偽値".to_string(),
                };
                self.error(
                    codes::SEQ_USE,
                    elem.span,
                    format!("`seq` の要素の型は 1 項の集合ですが、{ja}です"),
                    "the element type of `seq` must be a unary set".to_string(),
                );
                return TExpr::new(
                    TExprKind::Error,
                    Sort::Rel(RelType::unary(ColType::Univ)),
                    span,
                );
            }
        }
        let elem_cols = match &elem.sort {
            Sort::Rel(r) => r.columns.clone(),
            _ => vec![ColType::of(Base::Int)],
        };
        let idx = TExpr::new(
            TExprKind::SeqInts,
            Sort::Rel(RelType::unary(ColType::of(Base::Int))),
            span,
        );
        let mut cols = vec![ColType::of(Base::Int)];
        cols.extend(elem_cols);
        TExpr::new(
            TExprKind::Product {
                lhs: Box::new(idx),
                lhs_mult: None,
                rhs_mult: Some(ArrowMult::Lone),
                rhs: Box::new(elem),
            },
            Sort::Rel(RelType::new(cols)),
            span,
        )
    }

    /// 述語・操作の引数 `s: seq T`（`params` のうち `seq` を付けたもの）が列である、という制約の式。
    pub(crate) fn seq_param_facts(&mut self, params: &[VarId], span: Span) -> Vec<TExpr> {
        let mut out = Vec::new();
        for &v in params {
            if !self.seq_params.contains(&v) {
                continue;
            }
            let sort = self.m.vars[v.index()].sort.clone();
            let arg = TExpr::new(TExprKind::Var(v), sort, span);
            let valid = self.seq_call_op(
                op_by_name("__valid").expect("__valid"),
                &Ident {
                    text: "__valid".to_string(),
                    span,
                },
                &[arg],
                span,
            );
            if !valid.is_error() {
                out.push(valid);
            }
        }
        out
    }

    /// `seq` のフィールドごとに、持ち主の各原子で「添字が 0 から連続している」invariant を足す。
    pub(crate) fn seq_field_facts(&mut self) {
        let fields: Vec<FieldId> = (0..self.m.fields.len())
            .filter(|&i| {
                // 型に誤りがあるフィールドは、診断だけを出して制約は足さない
                self.m.fields[i].seq && !matches!(self.m.fields[i].ty.kind, TExprKind::Error)
            })
            .map(|i| FieldId(i as u32))
            .collect();
        for f in fields {
            let (owner, span, label) = {
                let fd = self.m.field(f);
                (
                    fd.owner,
                    fd.span,
                    format!("seq_{}_{}", self.m.sig(fd.owner).name, fd.name),
                )
            };
            let id = Ident {
                text: "o".to_string(),
                span,
            };
            let o = self.new_var(&id, Sort::Rel(self.m.sig_type(owner)), DeclMult::One);
            let ty = self.m.sig_type(owner);
            let field_ty = self.m.field_type(f);
            let owner_expr = TExpr::new(TExprKind::Sig(owner), Sort::Rel(ty.clone()), span);
            let ovar = TExpr::new(TExprKind::Var(o), Sort::Rel(ty), span);
            let row_ty = RelType::new(field_ty.columns[1..].to_vec());
            let row = TExpr::new(
                TExprKind::FieldRef {
                    base: Box::new(ovar),
                    field: f,
                    primed: false,
                },
                Sort::Rel(row_ty),
                span,
            );
            let contig = self.seq_call_op(
                op_by_name("__contig").expect("__contig"),
                &Ident {
                    text: "__contig".to_string(),
                    span,
                },
                &[row],
                span,
            );
            if contig.is_error() {
                continue;
            }
            let body = TExpr::new(
                TExprKind::Quant {
                    quant: Quant::All,
                    decls: vec![QuantDecl {
                        vars: vec![o],
                        disj: false,
                        domain: owner_expr,
                    }],
                    body: Box::new(contig),
                },
                Sort::Bool,
                span,
            );
            self.m.facts.push(Fact {
                kind: FactKind::Invariant(Some(label)),
                span,
                body,
            });
        }
    }
}
