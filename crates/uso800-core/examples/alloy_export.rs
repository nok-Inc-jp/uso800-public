//! 開発用の道具: uso800 の型付きモデル（`typeck::load` の `Model`）から Alloy 6 の `.als` を作る。
//!
//! Alloy 本体との差分テスト（`scripts/alloy-diff.mjs`）が使う。配布物には入らない（cargo の example）。
//!
//! ```sh
//! cargo run -q -p uso800-core --example alloy_export -- spec.uso out.als   # 標準出力に manifest（JSON）
//! ```
//!
//! manifest の形:
//!
//! ```json
//! { "skip": null | "理由",              // 仕様ごと「比べられない」ときの理由（.als は作らない）
//!   "overflow": "reject" | "wrap",      // reject なら Alloy は `-n` で比べる
//!   "symmetry": true,                   // uso800 の `option symmetry`
//!   "temporal": false,
//!   "commands": [ { "uso": 0, "kind": "check", "name": "A", "alloy": 0 | null, "skip": null | "理由" } ],
//!   "tests": [ { "test": 0, "kind": "check" | "run", "name": "P is sufficient for Q", "alloy": 1 | null, "skip": null | "理由" } ] }
//! // `tests` は `assert P is … Q`（性質の関係）を、展開した `check`・`run` として書いたもの（Round 19）
//! ```
//!
//! 書き出しの方針（docs/spec/grammar.md の意味に合わせる）:
//!
//! - `a ; b` は型検査で `a and after b` になるので、そう書き出す（Alloy の `;` と同じ意味）。
//! - 式はすべて括弧で包む（優先順位の違いを避ける）。`r >> s` は `(r . s)`。
//! - 整数と集合の変換は明示する（整数 → 集合は `Int[e]`、集合 → 整数は `int[e]`）。
//! - 時相のない仕様では `invariant` はそのまま `fact`。時相のある仕様では `fact { always ... }`。`init` は状態 0 の `fact`。
//! - `action` は `pred act_NAME[引数] { 本体 and フレーム }`。遷移は
//!   `fact { always ((some 引数 | act_A[..]) or ... or stutter) }`（`option stutter = off` なら stutter なし）。
//!   操作が 1 つもなければ遷移に制約をつけない。
//! - フレーム（grammar 3.6、`ActionDef.frame`）: `Untouched` は `f' = f`、`Rows(xs)` は `(univ - X) <: f' = (univ - X) <: f`、
//!   `Full` は何もしない。`var sig` があるときは、いまと次の両方にある原子だけで比べる（translate.rs の `frame_gate` と同じ）。
//! - 公平な操作（`fair action`。`option fairness = off` でなければ）は、ガードの `pred en_NAME[引数]` と
//!   `fact fair_NAME { all 引数: univ | always eventually (not (範囲 and en_NAME[..]) or (範囲 and act_NAME[..])) }`
//!   （強い公平性は `(always eventually 実行できる) implies (always eventually 実行する)`、`fair any` は引数を `some` で束ねる）。
//! - 操作の `seq` の引数（Round 20）: Alloy では `some s: seq T | ...` が高階の量化になるので、`one sig ActArgs__ { var 操作__引数: seq T }` の
//!   フィールドに置き換え、遷移では `act_NAME[.., ActArgs__.操作__引数]` と呼ぶ（フィールドは毎ステップ自由に選べるので、
//!   ステップごとの存在量化と同じ）。公平な操作・`disj` に入る列の引数は、実行できるかが高階になるので飛ばす。
//! - 書き出せないもの（`set` などの引数を持つ操作、`check deadlock`・`check inductive`・`unbounded steps`、atom リテラルなど）は理由をつけて飛ばす。
#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use uso800_core::bounds::effective_field_mult;
use uso800_core::model::{Mult as MultK, Quant as QuantK, *};
use uso800_core::translate::has_arrow_mult;
use uso800_core::typeck;

type R = Result<String, String>;

/// Alloy の予約語と、自動で開かれる `util/integer` などの名前。モデルの名前がこれに当たったら `_` を足す。
const RESERVED: &[&str] = &[
    "abstract",
    "all",
    "and",
    "as",
    "assert",
    "after",
    "always",
    "but",
    "check",
    "disj",
    "disjoint",
    "else",
    "enum",
    "eventually",
    "exactly",
    "exh",
    "expect",
    "extends",
    "fact",
    "for",
    "fun",
    "historically",
    "iden",
    "iff",
    "implies",
    "in",
    "int",
    "Int",
    "let",
    "lone",
    "module",
    "no",
    "none",
    "not",
    "once",
    "one",
    "open",
    "or",
    "pred",
    "private",
    "releases",
    "run",
    "seq",
    "set",
    "sig",
    "since",
    "some",
    "steps",
    "String",
    "sum",
    "this",
    "triggered",
    "univ",
    "until",
    "var",
    "before",
    // util/integer の関数（自動で開かれる）
    "add",
    "sub",
    "plus",
    "minus",
    "mul",
    "div",
    "rem",
    "negate",
    "signum",
    "eq",
    "gt",
    "lt",
    "gte",
    "lte",
    "zero",
    "nonneg",
    "pos",
    "neg",
    "nonpos",
    "inc",
    "dec",
    "max",
    "min",
    "next",
    "prev",
    "larger",
    "smaller",
    "stutter",
];

struct Ex<'a> {
    m: &'a Model,
    /// 仕様が時相（var・action・時相演算子）を使うか。
    temporal: bool,
    sig_names: Vec<String>,
    field_names: Vec<String>,
    var_names: Vec<String>,
    pred_names: Vec<String>,
    fun_names: Vec<String>,
    /// `seq` の引数 → それを持つ値の式（`ActArgs__.load__s`）。列の引数は Alloy では高階の量化になるので、
    /// 「毎ステップ自由に選ばれる `var` のフィールド」で表す（ステップごとに自由な列の値 = 存在量化と同じ）。
    seq_args: BTreeMap<VarId, String>,
}

/// 列の引数を持たせる `one sig` の名前。
const ARGS_SIG: &str = "ActArgs__";

/// `util/sequniv` の関数・述語の名前（列の演算を使うときは、モデルの名前がこれに当たったら `_` を足す）。
const SEQUNIV: &[&str] = &[
    "first",
    "last",
    "rest",
    "butlast",
    "elems",
    "inds",
    "lastIdx",
    "afterLastIdx",
    "idxOf",
    "lastIdxOf",
    "indsOf",
    "isEmpty",
    "hasDups",
    "add",
    "setAt",
    "insert",
    "delete",
    "append",
    "subseq",
    "isSeq",
];

fn is_reserved(s: &str, seq_ops: bool) -> bool {
    RESERVED.contains(&s) || (seq_ops && SEQUNIV.contains(&s))
}

/// 列の演算（`first[s]` など）を使う仕様か。
fn uses_seq_ops(m: &Model) -> bool {
    m.funs.iter().any(|f| f.seq_op.is_some())
        || m.preds
            .iter()
            .any(|p| p.seq_op.is_some_and(|n| n != "contig" && n != "valid"))
}

/// フィールドの `seq` の制約（`__contig`）を課す invariant か。Alloy では `f: seq T` に含まれるので書き出さない。
fn is_seq_contig_fact(m: &Model, f: &Fact) -> bool {
    match &f.body.kind {
        TExprKind::Quant { body, .. } => matches!(
            &body.kind,
            TExprKind::CallPred { pred, .. } if m.pred(*pred).seq_op == Some("contig")
        ),
        _ => false,
    }
}

impl<'a> Ex<'a> {
    fn new(m: &'a Model) -> Ex<'a> {
        let mut used: BTreeSet<String> = BTreeSet::new();
        let seq_ops = uses_seq_ops(m);
        let fresh = |base: &str, used: &mut BTreeSet<String>| -> String {
            // モジュールの宣言（`ordering/first`）は、Alloy の名前に使えない `/` を `_` にする（展開して書き出す）
            let mut n = base.replace('/', "_");
            if is_reserved(&n, seq_ops) {
                n.push('_');
            }
            while used.contains(&n) {
                n.push('_');
            }
            used.insert(n.clone());
            n
        };
        let sig_names: Vec<String> = m.sigs.iter().map(|s| fresh(&s.name, &mut used)).collect();
        let pred_names: Vec<String> = m.preds.iter().map(|s| fresh(&s.name, &mut used)).collect();
        let fun_names: Vec<String> = m.funs.iter().map(|s| fresh(&s.name, &mut used)).collect();
        // フィールド名: 同じ名前が複数の sig にあるときは持ち主の名前をつなぐ。
        let mut field_names = Vec::new();
        let mut field_used: BTreeSet<String> = BTreeSet::new();
        for fd in &m.fields {
            let same = m.fields.iter().filter(|g| g.name == fd.name).count();
            let mut n = if same > 1 {
                format!("{}__{}", fd.name, m.sig(fd.owner).name)
            } else {
                fd.name.clone()
            };
            if is_reserved(&n, seq_ops) || used.contains(&n) {
                n.push('_');
            }
            while field_used.contains(&n) || used.contains(&n) {
                n.push('_');
            }
            field_used.insert(n.clone());
            field_names.push(n);
        }
        // 変数名: すべて別の名前にする（影を避ける）。
        let mut var_names = Vec::new();
        let mut var_used: BTreeSet<String> = BTreeSet::new();
        for (i, v) in m.vars.iter().enumerate() {
            let mut n = v.name.clone();
            if is_reserved(&n, seq_ops)
                || used.contains(&n)
                || field_used.contains(&n)
                || var_used.contains(&n)
            {
                n = format!("{}_{}", v.name, i);
            }
            var_used.insert(n.clone());
            var_names.push(n);
        }
        let temporal = model_is_temporal(m);
        let mut seq_args = BTreeMap::new();
        for a in &m.actions {
            for &p in &a.params {
                if m.var(p).seq {
                    seq_args.insert(
                        p,
                        format!("{ARGS_SIG}.{}__{}", a.name, var_names[p.index()]),
                    );
                }
            }
        }
        Ex {
            m,
            temporal,
            sig_names,
            field_names,
            var_names,
            pred_names,
            fun_names,
            seq_args,
        }
    }

    // ---- 式 ----

    /// 式の「自然な」種類。`CallFun` で本体が整数の関数は、Alloy では集合を返す。
    fn natural_is_int(&self, e: &TExpr) -> bool {
        if e.sort != Sort::Int {
            return false;
        }
        !matches!(&e.kind, TExprKind::CallFun { fun, .. } if self.m.fun(*fun).body.sort == Sort::Int)
    }

    fn rel(&self, e: &TExpr) -> R {
        let s = self.raw(e)?;
        Ok(if self.natural_is_int(e) {
            format!("Int[{s}]")
        } else {
            s
        })
    }

    fn int(&self, e: &TExpr) -> R {
        let s = self.raw(e)?;
        Ok(if self.natural_is_int(e) {
            s
        } else {
            format!("int[{s}]")
        })
    }

    fn as_sort(&self, e: &TExpr, want: &Sort) -> R {
        match want {
            Sort::Int => self.int(e),
            Sort::Bool => self.raw(e),
            _ => self.rel(e),
        }
    }

    fn args(&self, args: &[TExpr], params: &[VarId]) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for (a, p) in args.iter().zip(params) {
            out.push(self.as_sort(a, &self.m.var(*p).sort)?);
        }
        Ok(out)
    }

    fn quant_decls(&self, decls: &[QuantDecl]) -> R {
        let mut parts = Vec::new();
        for d in decls {
            let names: Vec<&str> = d
                .vars
                .iter()
                .map(|v| self.var_names[v.index()].as_str())
                .collect();
            parts.push(format!(
                "{}{}: {}",
                if d.disj { "disj " } else { "" },
                names.join(", "),
                self.rel(&d.domain)?
            ));
        }
        Ok(parts.join(", "))
    }

    /// 式を Alloy にする。整数の式は整数、関係は関係、真偽値は真偽値のまま（変換しない）。
    fn raw(&self, e: &TExpr) -> R {
        use TExprKind::*;
        let b2 = |op: &str, a: &TExpr, b: &TExpr| -> R {
            Ok(format!("({} {op} {})", self.rel(a)?, self.rel(b)?))
        };
        Ok(match &e.kind {
            Error => return Err("型エラーの式".into()),
            Sig(s) => self.sig_names[s.index()].clone(),
            Field(f) => self.field_names[f.index()].clone(),
            Var(v) => self.var_names[v.index()].clone(),
            Univ => "univ".into(),
            None => "none".into(),
            Iden => "iden".into(),
            IntSet => "Int".into(),
            SeqInts => return Err("seq の添字の集合（組み込みの演算の定義の中だけ）".into()),
            StringSet => "String".into(),
            Int(n) => {
                if *n < 0 {
                    format!("({n})")
                } else {
                    n.to_string()
                }
            }
            Str(s) => format!(
                "\"{}\"",
                s.replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
                    .replace('\t', "\\t")
            ),
            Atom(_) => return Err("atom リテラル".into()),
            Union(a, b) => b2("+", a, b)?,
            Inter(a, b) => b2("&", a, b)?,
            Diff(a, b) => b2("-", a, b)?,
            Override(a, b) => b2("++", a, b)?,
            Join(a, b) => b2(".", a, b)?,
            DomRestr(a, b) => b2("<:", a, b)?,
            RanRestr(a, b) => b2(":>", a, b)?,
            Product {
                lhs,
                lhs_mult,
                rhs_mult,
                rhs,
            } => {
                if lhs_mult.is_some() || rhs_mult.is_some() {
                    return Err("式の中の矢印の多重度".into());
                }
                b2("->", lhs, rhs)?
            }
            Transpose(a) => format!("~{}", self.rel(a)?),
            Closure(a) => format!("^{}", self.rel(a)?),
            ReflClosure(a) => format!("*{}", self.rel(a)?),
            FieldRef {
                base,
                field,
                primed,
            } => format!(
                "({}.{}{})",
                self.rel(base)?,
                self.field_names[field.index()],
                if *primed { "'" } else { "" }
            ),
            Prime(a) => format!("({})'", self.raw(a)?),
            Card(a) => format!("(#{})", self.rel(a)?),
            IntOp { op, args } => {
                let name = match op {
                    IntOpKind::Plus => "plus",
                    IntOpKind::Minus => "minus",
                    IntOpKind::Mul => "mul",
                    IntOpKind::Div => "div",
                    IntOpKind::Rem => "rem",
                };
                let mut xs = Vec::new();
                for a in args {
                    xs.push(self.int(a)?);
                }
                format!("{name}[{}]", xs.join(", "))
            }
            Mult { mult, e } => {
                let w = match mult {
                    MultK::No => "no",
                    MultK::Some => "some",
                    MultK::Lone => "lone",
                    MultK::One => "one",
                };
                format!("({w} {})", self.rel(e)?)
            }
            Compare { op, lhs, rhs } => {
                let ord = matches!(op, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge);
                let both_int = lhs.sort == Sort::Int && rhs.sort == Sort::Int;
                let (a, b) = if ord || (both_int && matches!(op, CmpOp::Eq | CmpOp::Neq)) {
                    (self.int(lhs)?, self.int(rhs)?)
                } else {
                    (self.rel(lhs)?, self.rel(rhs)?)
                };
                let o = match op {
                    CmpOp::In => "in",
                    CmpOp::Eq => "=",
                    CmpOp::Neq => "!=",
                    CmpOp::Lt => "<",
                    CmpOp::Gt => ">",
                    CmpOp::Le => "=<",
                    CmpOp::Ge => ">=",
                };
                format!("({a} {o} {b})")
            }
            Not(a) => format!("(not {})", self.raw(a)?),
            And(v) => {
                if v.is_empty() {
                    "(univ = univ)".into()
                } else {
                    let mut xs = Vec::new();
                    for x in v {
                        xs.push(self.raw(x)?);
                    }
                    format!("({})", xs.join(" and "))
                }
            }
            Or(v) => {
                if v.is_empty() {
                    "(univ != univ)".into()
                } else {
                    let mut xs = Vec::new();
                    for x in v {
                        xs.push(self.raw(x)?);
                    }
                    format!("({})", xs.join(" or "))
                }
            }
            Implies(a, b) => format!("({} implies {})", self.raw(a)?, self.raw(b)?),
            Iff(a, b) => format!("({} iff {})", self.raw(a)?, self.raw(b)?),
            IfElse { cond, then, else_ } => {
                let want = &e.sort;
                format!(
                    "({} implies {} else {})",
                    self.raw(cond)?,
                    self.as_sort(then, want)?,
                    self.as_sort(else_, want)?
                )
            }
            Quant { quant, decls, body } => {
                let w = match quant {
                    QuantK::All => "all",
                    QuantK::Some => "some",
                    QuantK::No => "no",
                    QuantK::Lone => "lone",
                    QuantK::One => "one",
                    QuantK::Sum => "sum",
                };
                let bs = if *quant == QuantK::Sum {
                    self.int(body)?
                } else {
                    self.raw(body)?
                };
                format!("({w} {} | {bs})", self.quant_decls(decls)?)
            }
            Let { bindings, body } => {
                let mut s = String::new();
                for (v, x) in bindings {
                    let _ = write!(
                        s,
                        "(let {} = {} | ",
                        self.var_names[v.index()],
                        self.raw(x)?
                    );
                }
                s.push_str(&self.raw(body)?);
                for _ in bindings {
                    s.push(')');
                }
                s
            }
            Comprehension { decls, body } => {
                format!("{{{} | {}}}", self.quant_decls(decls)?, self.raw(body)?)
            }
            // `a . f[x]` は `(a . f)[x]` と読まれる（`[ ]` は `.` より弱い）ので、呼び出しは括弧で包む
            // 列の演算は、`util/sequniv` の同名の関数・述語をそのまま呼ぶ
            // 引数 `s: seq T` が列である制約（`__valid`）は、Alloy の `seq T` の宣言に含まれる
            CallPred { pred, .. } if self.m.pred(*pred).seq_op == Some("valid") => {
                "(univ = univ)".to_string()
            }
            CallPred { pred, args } => format!(
                "({}[{}])",
                self.m
                    .pred(*pred)
                    .seq_op
                    .map_or_else(|| self.pred_names[pred.index()].clone(), str::to_string),
                self.args(args, &self.m.pred(*pred).params)?.join(", ")
            ),
            CallFun { fun, args } => {
                let f = self.m.fun(*fun);
                let xs = self.args(args, &f.params)?;
                match f.seq_op {
                    // uso800 の `at[s, i]` は Alloy の `s[i]`（箱の結合）
                    Some("at") => format!("({} . {})", xs[1], xs[0]),
                    Some(n) => format!("({n}[{}])", xs.join(", ")),
                    Option::None => format!("({}[{}])", self.fun_names[fun.index()], xs.join(", ")),
                }
            }
            Always(a) => format!("(always {})", self.raw(a)?),
            Eventually(a) => format!("(eventually {})", self.raw(a)?),
            After(a) => format!("(after {})", self.raw(a)?),
            Until(a, b) => format!("({} until {})", self.raw(a)?, self.raw(b)?),
            Releases(a, b) => format!("({} releases {})", self.raw(a)?, self.raw(b)?),
            Before(a) => format!("(before {})", self.raw(a)?),
            Once(a) => format!("(once {})", self.raw(a)?),
            Historically(a) => format!("(historically {})", self.raw(a)?),
            Since(a, b) => format!("({} since {})", self.raw(a)?, self.raw(b)?),
            Triggered(a, b) => format!("({} triggered {})", self.raw(a)?, self.raw(b)?),
            // 操作の発生（Round 26）: 範囲・多重度・`disj` を明示した `occ_NAME` を呼ぶ（Alloy は述語の呼び出しで課さないため）
            Occurs { action, args } => {
                let a = &self.m.actions[action.index()];
                if a.params.iter().any(|p| self.m.var(*p).seq) {
                    return Err(format!(
                        "操作 {} の発生: seq の引数を持つ操作の発生は Alloy に書き出さない",
                        a.name
                    ));
                }
                format!(
                    "(occ_{}[{}])",
                    a.name,
                    self.args(args, &a.params)?.join(", ")
                )
            }
        })
    }

    // ---- 宣言 ----

    /// 宣言の型（矢印の多重度つきでもよい）。
    fn decl_type(&self, e: &TExpr) -> R {
        match &e.kind {
            TExprKind::Product {
                lhs,
                lhs_mult,
                rhs_mult,
                rhs,
            } => {
                let l = self.decl_type(lhs)?;
                let r = self.decl_type(rhs)?;
                let lm = lhs_mult.map_or(String::new(), |m| format!(" {}", m.as_str()));
                let rm = rhs_mult.map_or(String::new(), |m| format!(" {}", m.as_str()));
                let lp = if matches!(lhs.kind, TExprKind::Product { .. }) {
                    format!("({l})")
                } else {
                    l
                };
                let rp = if matches!(rhs.kind, TExprKind::Product { .. }) {
                    format!("({r})")
                } else {
                    r
                };
                Ok(format!("{lp}{lm} ->{rm} {rp}"))
            }
            // `A one -> B + C -> lone D`: 多重度を外した型にする（多重度は `union_arrow_facts` の fact で課す）
            TExprKind::Union(a, b) if has_arrow_mult(e) => Ok(format!(
                "({} + {})",
                self.plain_arrow(a)?,
                self.plain_arrow(b)?
            )),
            _ => self.rel(e),
        }
    }

    /// 矢印の多重度を外した型の式。
    fn plain_arrow(&self, e: &TExpr) -> R {
        match &e.kind {
            TExprKind::Product { lhs, rhs, .. } => Ok(format!(
                "({} -> {})",
                self.plain_arrow(lhs)?,
                self.plain_arrow(rhs)?
            )),
            TExprKind::Union(a, b) => Ok(format!(
                "({} + {})",
                self.plain_arrow(a)?,
                self.plain_arrow(b)?
            )),
            _ => self.rel(e),
        }
    }

    /// `+` でつないだ矢印の型（`A one -> B + C -> lone D`）の多重度を、フィールド `f` の fact にする。
    /// 和の各項 `L m -> n R`（`L`・`R` は 1 項）について、持ち主 `x_` ごとに、`x_.f & (L -> R)` の
    /// `L` の各要素の像が `n`、`R` の各要素の原像が `m`。
    fn union_arrow_facts(&self, f: FieldId) -> Result<Vec<String>, String> {
        let fd = self.m.field(f);
        let fname = &self.field_names[f.index()];
        let owner = &self.sig_names[fd.owner.index()];
        let always = if self.temporal && fd.is_var {
            "always "
        } else {
            ""
        };
        let mut out = Vec::new();
        let mut parts: Vec<&TExpr> = Vec::new();
        let mut stack = vec![&fd.ty];
        while let Some(e) = stack.pop() {
            match &e.kind {
                TExprKind::Union(a, b) => {
                    stack.push(b);
                    stack.push(a);
                }
                _ => parts.push(e),
            }
        }
        for part in parts {
            if !has_arrow_mult(part) {
                continue;
            }
            let TExprKind::Product {
                lhs,
                rhs,
                lhs_mult,
                rhs_mult,
            } = &part.kind
            else {
                return Err("`+` の中の矢印の多重度が、単純な `L m -> n R` の形ではない".into());
            };
            if lhs.sort.arity() != Some(1)
                || rhs.sort.arity() != Some(1)
                || has_arrow_mult(lhs)
                || has_arrow_mult(rhs)
            {
                return Err(
                    "`+` の中の矢印の多重度は、両側が 1 項の `L m -> n R` だけ書き出せる".into(),
                );
            }
            let (l, r) = (self.rel(lhs)?, self.rel(rhs)?);
            let shape = format!("(x_.{fname} & ({l} -> {r}))");
            let mut conj = Vec::new();
            if let Some(n) = rhs_mult {
                conj.push(format!("(all l_: {l} | {} (l_ . {shape}))", n.as_str()));
            }
            if let Some(m) = lhs_mult {
                conj.push(format!("(all r_: {r} | {} ({shape} . r_))", m.as_str()));
            }
            out.push(format!(
                "fact {{ {always}(all x_: {owner} | {}) }}",
                conj.join(" and ")
            ));
        }
        Ok(out)
    }

    fn col_type(&self, c: &ColType) -> String {
        match c {
            ColType::Univ => "univ".into(),
            ColType::Atoms(s) => {
                let parts: Vec<String> = s
                    .iter()
                    .map(|b| match b {
                        Base::Sig(id) => self.sig_names[id.index()].clone(),
                        Base::Int => "Int".into(),
                        Base::Str => "String".into(),
                    })
                    .collect();
                if parts.is_empty() {
                    "none".into()
                } else {
                    format!("({})", parts.join(" + "))
                }
            }
        }
    }

    fn rel_type(&self, r: &RelType) -> String {
        r.columns
            .iter()
            .map(|c| self.col_type(c))
            .collect::<Vec<_>>()
            .join(" -> ")
    }

    fn mult_kw(m: DeclMult) -> &'static str {
        match m {
            DeclMult::One => "one",
            DeclMult::Lone => "lone",
            DeclMult::Some => "some",
            DeclMult::Set => "set",
        }
    }

    /// 列の引数の型 `seq T`。
    fn seq_dom(&self, lv: &LocalVar) -> R {
        let Some(d) = &lv.domain else {
            return Err("seq の引数に型がない".into());
        };
        let TExprKind::Product { rhs, .. } = &d.kind else {
            return Err("seq の引数の型が想定の形でない".into());
        };
        Ok(format!("seq {}", self.rel(rhs)?))
    }

    fn params(&self, params: &[VarId], disj: &[Vec<VarId>]) -> R {
        let mut parts = Vec::new();
        let mut done: BTreeSet<VarId> = BTreeSet::new();
        for &p in params {
            if done.contains(&p) {
                continue;
            }
            let lv = self.m.var(p);
            let dom = match &lv.domain {
                Some(d) if lv.seq => {
                    let TExprKind::Product { rhs, .. } = &d.kind else {
                        return Err("seq の引数の型が想定の形でない".into());
                    };
                    format!("seq {}", self.rel(rhs)?)
                }
                Some(d) => self.rel(d)?,
                None => "univ".to_string(),
            };
            let group = disj.iter().find(|g| g.first() == Some(&p));
            if let Some(g) = group {
                let names: Vec<&str> = g
                    .iter()
                    .map(|v| self.var_names[v.index()].as_str())
                    .collect();
                for v in g {
                    done.insert(*v);
                }
                parts.push(format!(
                    "disj {}: {} {dom}",
                    names.join(", "),
                    Self::mult_kw(lv.decl_mult)
                ));
            } else {
                parts.push(if lv.seq {
                    format!("{}: {dom}", self.var_names[p.index()])
                } else {
                    format!(
                        "{}: {} {dom}",
                        self.var_names[p.index()],
                        Self::mult_kw(lv.decl_mult)
                    )
                });
            }
        }
        Ok(parts.join(", "))
    }

    fn sig_decl(&self, id: SigId) -> R {
        let s = self.m.sig(id);
        let mut out = String::new();
        if s.is_var {
            out.push_str("var ");
        }
        if s.is_abstract {
            out.push_str("abstract ");
        }
        match s.mult {
            Some(SigMult::One) => out.push_str("one "),
            Some(SigMult::Lone) => out.push_str("lone "),
            Some(SigMult::Some) => out.push_str("some "),
            None => {}
        }
        let _ = write!(out, "sig {}", self.sig_names[id.index()]);
        if let Some(p) = s.parent {
            let _ = write!(out, " extends {}", self.sig_names[p.index()]);
        } else if s.is_subset() {
            let ps: Vec<&str> = s
                .subset_of
                .iter()
                .map(|p| self.sig_names[p.index()].as_str())
                .collect();
            let _ = write!(out, " in {}", ps.join(" + "));
        }
        out.push_str(" {");
        let mut fs = Vec::new();
        for &f in &s.fields {
            let fd = self.m.field(f);
            let is_arrow = matches!(fd.ty.kind, TExprKind::Product { .. });
            // `disj f, g: T` は 1 つの宣言にまとめる（2 つ目以降のフィールドは飛ばす）
            let group = self.m.field_disj.iter().find(|g| g.contains(&f));
            if group.is_some_and(|g| g[0] != f) {
                continue;
            }
            let names = match group {
                Some(g) => format!(
                    "disj {}",
                    g.iter()
                        .map(|x| self.field_names[x.index()].as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                None => self.field_names[f.index()].clone(),
            };
            // 矢印の型に多重度（`lone A lone -> one A`）がつくとき、Alloy では 1 つの宣言に書けない
            // （`lone (A lone -> one A)` は構文エラー）。矢印の型だけを宣言し、フィールドの多重度は別の fact で課す。
            // `+` でつないだ矢印（`A one -> B + C -> lone D`）は、多重度を外した型を宣言し、多重度は別の fact で課す。
            if fd.seq {
                // `f: seq T`（Alloy の `seq` は `Int -> lone T` と、0 から連続した添字の制約）
                let TExprKind::Product { rhs, .. } = &fd.ty.kind else {
                    return Err("seq のフィールドの型が想定の形でない".into());
                };
                fs.push(format!(
                    "\n  {}{}: seq {}",
                    if fd.is_var { "var " } else { "" },
                    names,
                    self.rel(rhs)?
                ));
                continue;
            }
            let ty = self.decl_type(&fd.ty)?;
            let mult = if is_arrow {
                String::new()
            } else {
                format!("{} ", Self::mult_kw(effective_field_mult(fd)))
            };
            fs.push(format!(
                "\n  {}{}: {}{}{}",
                if fd.is_var { "var " } else { "" },
                names,
                if fd.disj_across { "disj " } else { "" },
                mult,
                ty
            ));
        }
        out.push_str(&fs.join(","));
        out.push_str("\n}");
        Ok(out)
    }

    // ---- 操作 ----

    fn has_var_sig(&self) -> bool {
        self.m.sigs.iter().any(|s| s.is_var)
    }

    fn frame(&self, a: &ActionDef) -> Result<Vec<String>, String> {
        let mut gs = Vec::new();
        let common = self.has_var_sig();
        let restrict = |f: &str, arity: usize| -> String {
            if common {
                let cols = vec!["(univ & univ')"; arity].join(" -> ");
                format!("({f} & ({cols}))")
            } else {
                f.to_string()
            }
        };
        for (f, kind) in &a.frame.fields {
            let fname = &self.field_names[f.index()];
            let arity = self.m.field(*f).arity;
            match kind {
                FrameKind::Untouched => {
                    gs.push(format!(
                        "({} = {})",
                        restrict(&format!("{fname}'"), arity),
                        restrict(fname, arity)
                    ));
                }
                FrameKind::Rows(ps) => {
                    let xs: Vec<&str> = ps
                        .iter()
                        .map(|p| self.var_names[p.index()].as_str())
                        .collect();
                    let rest = format!("(univ - ({}))", xs.join(" + "));
                    gs.push(format!(
                        "({rest} <: {} = {rest} <: {})",
                        restrict(&format!("{fname}'"), arity),
                        restrict(fname, arity)
                    ));
                }
                FrameKind::Full => {}
            }
        }
        for (s, kind) in &a.frame.sigs {
            if matches!(kind, FrameKind::Untouched) {
                let n = &self.sig_names[s.index()];
                gs.push(format!("({n}' = {n})"));
            }
        }
        Ok(gs)
    }

    fn stutter_pred(&self) -> String {
        let mut gs = Vec::new();
        for (i, fd) in self.m.fields.iter().enumerate() {
            if fd.is_var {
                let n = &self.field_names[i];
                gs.push(format!("({n}' = {n})"));
            }
        }
        for (i, s) in self.m.sigs.iter().enumerate() {
            if s.is_var {
                let n = &self.sig_names[i];
                gs.push(format!("({n}' = {n})"));
            }
        }
        if gs.is_empty() {
            gs.push("(univ = univ)".into());
        }
        format!("pred stutter__ {{ {} }}", gs.join(" and "))
    }

    /// 公平な操作 `a` のガード（`'` も時相演算子も含まない最上位の連言）を `pred en_NAME[引数] { ... }` にする。
    fn enabled_pred(&self, a: &ActionDef) -> R {
        let mut gs = Vec::new();
        for g in a.guard(self.m) {
            gs.push(self.raw(g)?);
        }
        if gs.is_empty() {
            gs.push("(univ = univ)".into());
        }
        Ok(format!(
            "pred en_{}[{}] {{ {} }}",
            a.name,
            self.params(&a.params, &a.disj_groups)?,
            gs.join(" and ")
        ))
    }

    /// 公平性の事実（grammar 18 章）。「実行できる」は `en_NAME`（ガード）、「実行する」は `act_NAME`（本体とフレーム）。
    /// 弱い: `always eventually (not 実行できる or 実行する)`、強い: `(always eventually 実行できる) implies (always eventually 実行する)`。
    /// 引数の組ごと（既定）は、引数を `univ` で量化し、範囲に入っていること（状態ごとに評価）を中に書く。
    fn fairness_fact(&self, a: &ActionDef, f: Fair) -> R {
        let act = format!("act_{}", a.name);
        let en = format!("en_{}", a.name);
        let join = |en_t: &str, act_t: &str| -> String {
            if f.strong {
                format!("((always eventually {en_t}) implies (always eventually {act_t}))")
            } else {
                format!("(always eventually (not {en_t} or {act_t}))")
            }
        };
        if f.any || a.params.is_empty() {
            let en_t =
                self.exists_over(&a.params, &a.disj_groups, &self.call_text(&en, &a.params))?;
            let act_t =
                self.exists_over(&a.params, &a.disj_groups, &self.call_text(&act, &a.params))?;
            return Ok(format!(
                "fact fair_{} {{ {} }}",
                a.name,
                join(&en_t, &act_t)
            ));
        }
        let mut quants = Vec::new();
        let mut mem = Vec::new();
        let mut done: BTreeSet<VarId> = BTreeSet::new();
        for &p in &a.params {
            let lv = self.m.var(p);
            if let Some(d) = &lv.domain {
                mem.push(format!("{} in {}", self.var_names[p.index()], self.rel(d)?));
            }
            if done.contains(&p) {
                continue;
            }
            if let Some(g) = a.disj_groups.iter().find(|g| g.first() == Some(&p)) {
                for v in g {
                    done.insert(*v);
                }
                let ns: Vec<&str> = g
                    .iter()
                    .map(|v| self.var_names[v.index()].as_str())
                    .collect();
                quants.push(format!("disj {}: univ", ns.join(", ")));
            } else {
                quants.push(format!("{}: univ", self.var_names[p.index()]));
            }
        }
        let mem = if mem.is_empty() {
            "(univ = univ)".to_string()
        } else {
            mem.join(" and ")
        };
        let en_t = format!("({mem} and {})", self.call_text(&en, &a.params));
        let act_t = format!("({mem} and {})", self.call_text(&act, &a.params));
        Ok(format!(
            "fact fair_{} {{ all {} | {} }}",
            a.name,
            quants.join(", "),
            join(&en_t, &act_t)
        ))
    }

    /// 操作の発生 `a[args]` の述語 `occ_NAME[引数]`（Round 26）: 引数が範囲・宣言の多重度・`disj` を満たし、
    /// 本体とフレーム（`act_NAME`）が成り立つ。Alloy は述語の引数の範囲・多重度・`disj` を呼び出しで課さないので、本体に書く。
    fn occurs_pred(&self, a: &ActionDef) -> R {
        let mut conds: Vec<String> = Vec::new();
        for &p in &a.params {
            let lv = self.m.var(p);
            let name = &self.var_names[p.index()];
            if let Some(d) = &lv.domain {
                conds.push(format!("{name} in {}", self.rel(d)?));
            }
            match lv.decl_mult {
                DeclMult::One => conds.push(format!("one {name}")),
                DeclMult::Lone => conds.push(format!("lone {name}")),
                DeclMult::Some => conds.push(format!("some {name}")),
                DeclMult::Set => {}
            }
        }
        for g in &a.disj_groups {
            for (i, x) in g.iter().enumerate() {
                for y in &g[i + 1..] {
                    conds.push(format!(
                        "no ({} & {})",
                        self.var_names[x.index()],
                        self.var_names[y.index()]
                    ));
                }
            }
        }
        conds.push(self.call_text(&format!("act_{}", a.name), &a.params));
        Ok(format!(
            "pred occ_{}[{}] {{ {} }}",
            a.name,
            self.params(&a.params, &a.disj_groups)?,
            conds.join(" and ")
        ))
    }

    /// `some 引数 | call`（引数は 1 つの原子を取るものだけ）。`disj` のグループはまとめる。
    fn exists_over(&self, params: &[VarId], disj: &[Vec<VarId>], call: &str) -> R {
        if params.is_empty() {
            return Ok(call.to_string());
        }
        let mut quants = Vec::new();
        let mut done: BTreeSet<VarId> = BTreeSet::new();
        for &p in params {
            if done.contains(&p) {
                continue;
            }
            let lv = self.m.var(p);
            if lv.seq {
                // 列の引数は量化せず、呼ぶときに `ActArgs__` のフィールドを渡す
                done.insert(p);
                continue;
            }
            if lv.decl_mult != DeclMult::One {
                return Err(format!("引数 {} が one 以外（高階の量化になる）", lv.name));
            }
            let dom = match &lv.domain {
                Some(d) => self.rel(d)?,
                None => "univ".to_string(),
            };
            if let Some(g) = disj.iter().find(|g| g.first() == Some(&p)) {
                for v in g {
                    done.insert(*v);
                }
                let ns: Vec<&str> = g
                    .iter()
                    .map(|v| self.var_names[v.index()].as_str())
                    .collect();
                quants.push(format!("disj {}: {dom}", ns.join(", ")));
            } else {
                quants.push(format!("{}: {dom}", self.var_names[p.index()]));
            }
        }
        if quants.is_empty() {
            return Ok(call.to_string());
        }
        Ok(format!("(some {} | {call})", quants.join(", ")))
    }

    fn call_text(&self, name: &str, params: &[VarId]) -> String {
        format!(
            "{name}[{}]",
            params
                .iter()
                .map(|p| self
                    .seq_args
                    .get(p)
                    .cloned()
                    .unwrap_or_else(|| self.var_names[p.index()].clone()))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }

    // ---- コマンド ----

    /// 部分インスタンス（`inst`）を、Alloy の式にする（Round 26）。
    ///
    /// 名前をつけた原子は存在量化した変数（互いに別の原子）にして、境界を `=`・`in`・包含の式で書く。
    /// uso800 の `inst` は原子を入れ替えても同じ意味（原子の名前は仕様の式から見えない）なので、
    /// 「境界を満たす原子の選び方がある」と同じ。状態 0 の値だけを決めるので、時相の仕様でも、
    /// 時相演算子の外（初期状態）に書けばよい。
    ///
    /// 下界（`=`・`ni`）に出てくる原子は必ず存在する。上界（`in`）にしか出てこない原子は、あってもなくてもよい
    /// （置き場の原子が、その sig に入らなくてもよい）ので、「あるものの組み合わせ」ごとに場合分けする
    /// （ない原子を含む組は、集合から外す）。上界を書いた sig に入れない原子は、必ずない。
    fn inst_formula(&self, idx: usize) -> R {
        use uso800_core::inst::{Atom, analyze};
        let inst = &self.m.insts[idx];
        let (an, _) = analyze(self.m, inst);
        // 必ずある原子（下界のどこかに出てくる）
        let mut must: BTreeSet<String> = BTreeSet::new();
        for set in &an.sig_lo {
            for a in set {
                if let Atom::Named(n) = a {
                    must.insert(n.clone());
                }
            }
        }
        for set in &an.field_lo {
            for t in set {
                for a in t {
                    if let Atom::Named(n) = a {
                        must.insert(n.clone());
                    }
                }
            }
        }
        // 必ずない原子（上界を書いた sig の外）
        let ghost = |n: &str| {
            inst.atoms.iter().any(|(m, r)| {
                m == n
                    && an.sig_hi[r.index()]
                        .as_ref()
                        .is_some_and(|h| !h.contains(&Atom::Named(n.to_string())))
            })
        };
        let optional: Vec<&str> = inst
            .atoms
            .iter()
            .map(|(n, _)| n.as_str())
            .filter(|n| !must.contains(*n) && !ghost(n))
            .collect();
        if optional.len() > 6 {
            return Err("inst の名前だけの原子（上界にしか出てこない原子）が多すぎる".into());
        }
        let var = |n: &str| format!("inst__{n}");
        let mut cases: Vec<String> = Vec::new();
        for mask in 0u32..(1u32 << optional.len()) {
            // この場合にある原子
            let present = |n: &str| {
                !ghost(n)
                    && (must.contains(n)
                        || optional
                            .iter()
                            .position(|o| *o == n)
                            .is_some_and(|k| mask >> k & 1 == 1))
            };
            let atom = |a: &Atom| -> String {
                match a {
                    Atom::Named(n) => var(n),
                    Atom::Sig(v) => self.sig_names[v.index()].clone(),
                    Atom::Int(n) => n.to_string(),
                }
            };
            let tuple_ok = |t: &[Atom]| {
                t.iter()
                    .all(|a| !matches!(a, Atom::Named(n) if !present(n)))
            };
            let mut conds: Vec<String> = Vec::new();
            for a in &inst.assignments {
                let tuples: Vec<String> = a
                    .tuples
                    .iter()
                    .filter(|t| tuple_ok(t))
                    .map(|t| t.iter().map(&atom).collect::<Vec<_>>().join(" -> "))
                    .collect();
                let set = if tuples.is_empty() {
                    // 空集合も、対象の項数に合わせる（Alloy の `none` は 1 項）
                    let arity = match a.target {
                        ExampleTarget::Sig(_) => 1,
                        ExampleTarget::Field(f) => self.m.field(f).arity,
                    };
                    vec!["none"; arity].join(" -> ")
                } else {
                    tuples.join(" + ")
                };
                let rel = match a.target {
                    ExampleTarget::Sig(s) => self.sig_names[s.index()].clone(),
                    ExampleTarget::Field(f) => self.field_names[f.index()].clone(),
                };
                conds.push(match a.op {
                    InstOp::Exact => format!("{rel} = {set}"),
                    InstOp::Upper => format!("{rel} in {set}"),
                    InstOp::Lower => format!("{set} in {rel}"),
                });
            }
            let mut groups: Vec<String> = Vec::new();
            let mut roots: Vec<SigId> = Vec::new();
            for (_, r) in &inst.atoms {
                if !roots.contains(r) {
                    roots.push(*r);
                }
            }
            for r in roots {
                let names: Vec<String> = inst
                    .atoms
                    .iter()
                    .filter(|(n, x)| *x == r && present(n))
                    .map(|(n, _)| var(n))
                    .collect();
                if !names.is_empty() {
                    groups.push(format!(
                        "disj {}: {}",
                        names.join(", "),
                        self.sig_names[r.index()]
                    ));
                }
            }
            let body = if conds.is_empty() {
                "no none".to_string()
            } else {
                conds.join(" and ")
            };
            cases.push(if groups.is_empty() {
                format!("({body})")
            } else {
                format!("(some {} | {body})", groups.join(", "))
            });
        }
        Ok(format!("({})", cases.join(" or ")))
    }

    fn scope(&self, sc: &ScopeSpec) -> String {
        let mut s = format!("for {}", sc.default.unwrap_or(3));
        let mut items: Vec<String> = Vec::new();
        for ss in &sc.per_sig {
            let sg = self.m.sig(ss.sig);
            if sg.enum_kind.is_some() || sg.mult == Some(SigMult::One) {
                continue;
            }
            // `open util/ordering[A]` の `A`（`force_exact`）は、Alloy の ordering と同じく exactly
            items.push(format!(
                "{}{} {}",
                if ss.exactly || sg.force_exact {
                    "exactly "
                } else {
                    ""
                },
                ss.count,
                self.sig_names[ss.sig.index()]
            ));
        }
        for (i, sg) in self.m.sigs.iter().enumerate() {
            if sg.force_exact
                && sg.is_root()
                && sg.enum_kind.is_none()
                && sg.mult != Some(SigMult::One)
                && !sc.per_sig.iter().any(|x| x.sig.index() == i)
            {
                items.push(format!(
                    "exactly {} {}",
                    sc.default.unwrap_or(3),
                    self.sig_names[i]
                ));
            }
        }
        let bits = self.bits_for(sc);
        items.push(format!("{bits} Int"));
        if self.uses_seq() {
            items.push(format!("{} seq", self.seq_for(sc)));
        }
        if self.temporal
            && let Some(n) = sc.steps
        {
            items.push(format!("{n} steps"));
        }
        s.push_str(" but ");
        s.push_str(&items.join(", "));
        s
    }

    fn bits_for(&self, sc: &ScopeSpec) -> i64 {
        if self.uses_int() {
            sc.bits.unwrap_or(4)
        } else {
            0
        }
    }

    fn uses_seq(&self) -> bool {
        self.m.fields.iter().any(|f| f.seq) || uses_seq_ops(self.m) || !self.seq_args.is_empty()
    }

    /// コマンドの `N seq`（uso800 の `Bounds::seq` と同じ決め方）。
    fn seq_for(&self, sc: &ScopeSpec) -> usize {
        let bits = self.bits_for(sc).max(1) as usize;
        let n = sc
            .seq
            .or(sc.default)
            .map_or(3, |n| usize::try_from(n.max(0)).unwrap_or(0));
        n.min(uso800_core::bounds::max_seq_for_bits(bits))
    }

    fn uses_int(&self) -> bool {
        let f = self.m.features();
        f.integer
    }
}

/// 時相（`var`・操作・`'`・時相演算子）を使う仕様か。`init` だけ・`steps` だけでは時相としない。
fn model_is_temporal(m: &Model) -> bool {
    if m.sigs.iter().any(|s| s.is_var) || m.fields.iter().any(|f| f.is_var) || !m.actions.is_empty()
    {
        return true;
    }
    let mut t = false;
    let mut look = |e: &TExpr| {
        e.walk(&mut |n| {
            if matches!(
                n.kind,
                TExprKind::Prime(_)
                    | TExprKind::Always(_)
                    | TExprKind::Eventually(_)
                    | TExprKind::After(_)
                    | TExprKind::Until(..)
                    | TExprKind::Releases(..)
                    | TExprKind::Before(_)
                    | TExprKind::Once(_)
                    | TExprKind::Historically(_)
                    | TExprKind::Since(..)
                    | TExprKind::Triggered(..)
                    | TExprKind::Occurs { .. }
            ) {
                t = true;
            }
        })
    };
    for f in &m.facts {
        look(&f.body);
    }
    for p in &m.preds {
        look(&p.body);
    }
    for p in &m.funs {
        look(&p.body);
    }
    for p in &m.asserts {
        look(&p.body);
    }
    for c in &m.commands {
        match &c.kind {
            CommandKind::Check(CheckTarget::Block(b)) => look(b),
            CommandKind::Run { body: Some(b), .. } => look(b),
            _ => {}
        }
    }
    t
}

/// 操作の発生 `a[args]` で名指しされている操作の番号（式のどこかに出てくるもの）。
fn occurring_actions(m: &Model) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let mut look = |e: &TExpr| {
        e.walk(&mut |n| {
            if let TExprKind::Occurs { action, .. } = &n.kind {
                out.insert(action.index());
            }
        })
    };
    for f in &m.facts {
        look(&f.body);
    }
    for p in &m.preds {
        look(&p.body);
    }
    for p in &m.funs {
        look(&p.body);
    }
    for p in &m.asserts {
        look(&p.body);
    }
    for t in &m.tests {
        look(&t.body);
    }
    for x in &m.examples {
        look(&x.body);
    }
    for c in &m.commands {
        match &c.kind {
            CommandKind::Check(CheckTarget::Block(b)) => look(b),
            CommandKind::Run { body: Some(b), .. } => look(b),
            _ => {}
        }
    }
    out
}

struct CmdInfo {
    uso: usize,
    kind: &'static str,
    name: String,
    text: Option<String>,
    skip: Option<String>,
}

fn export(m: &Model) -> Result<(String, Vec<CmdInfo>, Vec<CmdInfo>), String> {
    let ex = Ex::new(m);
    // var でない部分集合 sig が var な親（の和）を持つとき: uso800 は所属が状態ごとに変わるが、Alloy 6 では
    // 定数の sig が時間で変わる sig の部分集合になれるかが仕様から確かめられない。意味が違いうるので比べない。
    for s in &m.sigs {
        if s.is_subset()
            && !s.is_var
            && s.subset_of
                .iter()
                .any(|p| uso800_core::translate::sig_is_varying(m, *p))
        {
            return Err(format!(
                "var でない部分集合 sig {} が var な親を持つ（uso800 は所属が状態ごとに変わる。Alloy 6 との意味の違いが確かめられない）",
                s.name
            ));
        }
    }
    let mut out = String::new();
    out.push_str("// uso800 から書き出した Alloy 6（alloy_export。差分テスト用）\n\n");
    if uses_seq_ops(m) {
        out.push_str("open util/sequniv\n\n");
    }
    for (i, _) in m.sigs.iter().enumerate() {
        out.push_str(&ex.sig_decl(SigId(i as u32))?);
        out.push('\n');
    }
    if !ex.seq_args.is_empty() {
        let mut fs = Vec::new();
        for a in &m.actions {
            for &p in &a.params {
                if let Some(e) = ex.seq_args.get(&p) {
                    let f = e.trim_start_matches(&format!("{ARGS_SIG}."));
                    fs.push(format!("var {f}: {}", ex.seq_dom(m.var(p))?));
                }
            }
        }
        let _ = writeln!(out, "one sig {ARGS_SIG} {{ {} }}", fs.join(", "));
    }
    out.push('\n');
    // 操作の引数に set などがあるものは、Alloy では高階の量化になるので書き出さない。
    // `seq` の引数は、毎ステップ自由に選ばれる `var` のフィールドで表す（公平な操作・`disj` の引数に入るものは書き出さない）
    for a in &m.actions {
        for &p in &a.params {
            if m.var(p).seq {
                if a.disj_groups.iter().any(|g| g.contains(&p)) {
                    return Err(format!(
                        "action {} の seq の引数 {} が disj に入っている",
                        a.name,
                        m.var(p).name
                    ));
                }
                if m.options.fairness && a.fair.is_some() {
                    return Err(format!(
                        "公平な action {} が seq の引数 {} を持つ（Alloy では実行できるかの量化が高階になる）",
                        a.name,
                        m.var(p).name
                    ));
                }
                continue;
            }
            if m.var(p).decl_mult != DeclMult::One {
                return Err(format!(
                    "action {} の引数 {} が one 以外（Alloy では高階の量化になる）",
                    a.name,
                    m.var(p).name
                ));
            }
        }
    }
    for (i, fd) in m.fields.iter().enumerate() {
        let is_arrow = matches!(fd.ty.kind, TExprKind::Product { .. });
        if is_arrow && fd.mult_written && fd.mult != DeclMult::Set {
            let always = if ex.temporal && fd.is_var {
                "always "
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "fact {{ {always}(all x_: {}  | {} (x_.{})) }}",
                ex.sig_names[fd.owner.index()],
                Ex::mult_kw(fd.mult),
                ex.field_names[i]
            );
        }
    }
    for (i, fd) in m.fields.iter().enumerate() {
        if matches!(fd.ty.kind, TExprKind::Union(..)) && has_arrow_mult(&fd.ty) {
            for fact in ex.union_arrow_facts(FieldId(i as u32))? {
                let _ = writeln!(out, "{fact}");
            }
        }
    }
    // var でないフィールドが、時間で変わる sig（var sig）を持ち主か型の列に持つとき:
    // uso800 は「持ち主の原子がある状態でだけ見える定数」、Alloy 6 は「Owner -> T の定数」になって、
    // 原子が増減する仕様は矛盾する（`var sig S { f: one P }` と `eventually some S` が両立しない）。意味が違うので比べない。
    for fd in &m.fields {
        if fd.is_var {
            continue;
        }
        let mut var_col = m.sig(fd.owner).is_var;
        fd.ty.walk(&mut |n| {
            if let TExprKind::Sig(s) = &n.kind
                && m.sig(*s).is_var
            {
                var_col = true;
            }
        });
        if var_col {
            return Err(format!(
                "var でないフィールド {} が var sig に関わる（uso800 は原子がある状態でだけ見える定数、Alloy 6 は Owner -> T の定数で意味が違う）",
                fd.name
            ));
        }
    }
    for f in &m.facts {
        if is_seq_contig_fact(m, f) {
            continue;
        }
        let body = ex.raw(&f.body)?;
        match &f.kind {
            FactKind::Init => {
                let _ = writeln!(out, "fact {{ {body} }}");
            }
            FactKind::Invariant(_) => {
                if ex.temporal {
                    let _ = writeln!(out, "fact {{ always {body} }}");
                } else {
                    let _ = writeln!(out, "fact {{ {body} }}");
                }
            }
        }
    }
    for (i, p) in m.preds.iter().enumerate() {
        if p.seq_op.is_some() {
            continue;
        }
        let _ = writeln!(
            out,
            "pred {}[{}] {{ {} }}",
            ex.pred_names[i],
            ex.params(&p.params, &p.disj_groups)?,
            ex.raw(&p.body)?
        );
    }
    for (i, p) in m.funs.iter().enumerate() {
        if p.seq_op.is_some() {
            continue;
        }
        let body = ex.rel(&p.body)?;
        let _ = writeln!(
            out,
            "fun {}[{}]: {} ({}) {{ {} }}",
            ex.fun_names[i],
            ex.params(&p.params, &p.disj_groups)?,
            // Alloy は 2 項以上の戻り値の型に `one`・`lone`・`some` を書けない（「単項の集合でなければならない」）。
            // 戻り値の多重度は uso800 も Alloy も制約として課さないので、`set` にする（Round 23。`util/ordering` の `next` など）
            if p.ret.arity > 1 {
                "set"
            } else {
                Ex::mult_kw(p.ret_mult)
            },
            ex.rel_type(&p.ret),
            body
        );
    }
    if !m.actions.is_empty() {
        let mut alts = Vec::new();
        for a in &m.actions {
            let pname = format!("act_{}", a.name);
            let mut body = vec![ex.raw(&a.body)?];
            body.extend(ex.frame(a)?);
            let _ = writeln!(
                out,
                "pred {pname}[{}] {{ {} }}",
                ex.params(&a.params, &a.disj_groups)?,
                body.join(" and ")
            );
            let call = ex.call_text(&pname, &a.params);
            alts.push(ex.exists_over(&a.params, &a.disj_groups, &call)?);
        }
        // 操作の発生（Round 26）で使われる操作の `occ_NAME`
        let occurring = occurring_actions(m);
        for (ai, a) in m.actions.iter().enumerate() {
            if occurring.contains(&ai) {
                let _ = writeln!(out, "{}", ex.occurs_pred(a)?);
            }
        }
        out.push_str(&ex.stutter_pred());
        out.push('\n');
        if m.options.stutter {
            alts.push("stutter__".into());
        }
        let _ = writeln!(
            out,
            "fact transitions__ {{ always ({}) }}",
            alts.join(" or ")
        );
        // 公平性（`fair action`）。`option fairness = off` なら出さない
        if m.options.fairness {
            for a in &m.actions {
                if let Some(f) = a.fair {
                    let _ = writeln!(out, "{}", ex.enabled_pred(a)?);
                    let _ = writeln!(out, "{}", ex.fairness_fact(a, f)?);
                }
            }
        }
    }
    let mut cmds = Vec::new();
    for c in &m.commands {
        // 部分インスタンス: 置き場の大きさに合わせたスコープで、`inst` の式を本体に足す
        let eff_scope = match c.scope.inst {
            Some(i) => uso800_core::inst::adjust_scope(m, &c.scope, i).unwrap_or(c.scope.clone()),
            None => c.scope.clone(),
        };
        let ifm = c.scope.inst.map(|i| ex.inst_formula(i));
        let sc = ex.scope(&eff_scope);
        // `check`: 反例は「inst を満たし、表明が破れる」。`run`: 「inst を満たし、本体が成り立つ」
        let with_check = |s: String| match &ifm {
            Some(Ok(f)) => format!("{f} implies ({s})"),
            _ => s,
        };
        let with_run = |s: String| match &ifm {
            Some(Ok(f)) => format!("{f} and ({s})"),
            _ => s,
        };
        // 添字が整数の最大値に届く長さ（`2^(bits-1)` seq）は、Alloy 本体の扱いが仕様から確かめられないので比べない
        let seq_edge = ex.uses_seq() && {
            let bits = ex.bits_for(&c.scope).max(1) as usize;
            ex.seq_for(&c.scope) >= uso800_core::bounds::max_seq_for_bits(bits)
        };
        let (kind, name, text): (&'static str, String, Result<String, String>) = match &c.kind {
            CommandKind::Check(CheckTarget::Deadlock) => (
                "check",
                "deadlock".into(),
                Err("check deadlock は Alloy に同じ機能がない".into()),
            ),
            CommandKind::Check(CheckTarget::Inductive(a)) => (
                "check",
                m.assert(*a).name.clone(),
                Err("check inductive は Alloy に同じ機能がない".into()),
            ),
            CommandKind::Check(CheckTarget::Assert(a)) => (
                "check",
                m.assert(*a).name.clone(),
                ex.raw(&m.assert(*a).body)
                    .map(|s| format!("check cmd_{} {{ {} }} {sc}", c.index, with_check(s))),
            ),
            CommandKind::Check(CheckTarget::Block(b)) => (
                "check",
                String::new(),
                ex.raw(b)
                    .map(|s| format!("check cmd_{} {{ {} }} {sc}", c.index, with_check(s))),
            ),
            CommandKind::Run {
                name,
                pred: Some(p),
                body: None,
            } => (
                "run",
                name.clone().unwrap_or_else(|| m.pred(*p).name.clone()),
                if m.pred(*p).params.iter().any(|&v| m.var(v).seq)
                    && m.pred(*p)
                        .params
                        .iter()
                        .all(|&v| m.var(v).seq || m.var(v).decl_mult == DeclMult::One)
                {
                    // 引数に `seq` がある述語は、Alloy の `run 述語名` に任せる（引数は存在量化。`seq` は高階）
                    if c.scope.inst.is_some() {
                        Err("inst と、`seq` の引数のある述語の run".into())
                    } else {
                        Ok(format!("run {} {sc}", ex.pred_names[p.index()]))
                    }
                } else {
                    ex.exists_over(
                        &m.pred(*p).params,
                        &m.pred(*p).disj_groups,
                        &ex.call_text(&ex.pred_names[p.index()], &m.pred(*p).params),
                    )
                    .map(|s| format!("run cmd_{} {{ {} }} {sc}", c.index, with_run(s)))
                },
            ),
            CommandKind::Run { name, body, .. } => (
                "run",
                name.clone().unwrap_or_default(),
                match body {
                    Some(b) => ex
                        .raw(b)
                        .map(|s| format!("run cmd_{} {{ {} }} {sc}", c.index, with_run(s))),
                    None => Err("本体のない run".into()),
                },
            ),
        };
        // 無界の検査（k-帰納法）は Alloy に同じ機能がない
        let text = if c.scope.unbounded_steps {
            Err("unbounded steps（無界の検査）は Alloy に同じ機能がない".to_string())
        } else {
            text
        };
        let text = match (&ifm, text) {
            (Some(Err(e)), _) => Err(e.clone()),
            (_, t) => t,
        };
        let text = if seq_edge {
            Err(
                "seq の長さが整数の添字の数いっぱい（Alloy 本体の扱いが確かめられない）"
                    .to_string(),
            )
        } else {
            text
        };
        match text {
            Ok(t) => cmds.push(CmdInfo {
                uso: c.index,
                kind,
                name,
                text: Some(t),
                skip: None,
            }),
            Err(e) => cmds.push(CmdInfo {
                uso: c.index,
                kind,
                name,
                text: None,
                skip: Some(e),
            }),
        }
    }
    // `assert P is … Q`（性質の関係）は、展開した `check`・`run` として書き出す（Round 19）。
    // `sufficient`・`necessary` は `check { 含意 }`、`consistent`・`inconsistent` は `run { P and Q }`
    let mut tests = Vec::new();
    for (i, t) in m.tests.iter().enumerate() {
        let Some(rel) = &t.relation else { continue };
        let sc = ex.scope(&t.scope);
        let (kind, word) = match rel.kind {
            Relation::Sufficient | Relation::Necessary => ("check", "check"),
            Relation::Consistent | Relation::Inconsistent => ("run", "run"),
        };
        let text = if t.scope.unbounded_steps {
            Err("unbounded steps（無界の検査）は Alloy に同じ機能がない".to_string())
        } else if t.scope.inst.is_some() {
            Err(
                "inst つきの性質の関係は書き出さない（check・run の inst は存在量化で書き出す）"
                    .to_string(),
            )
        } else {
            ex.raw(&t.body)
                .map(|s| format!("{word} test_{i} {{ {s} }} {sc}"))
        };
        let (text, skip) = match text {
            Ok(t) => (Some(t), None),
            Err(e) => (None, Some(e)),
        };
        tests.push(CmdInfo {
            uso: i,
            kind,
            name: t.name.clone(),
            text,
            skip,
        });
    }
    Ok((out, cmds, tests))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("使い方: alloy_export <spec.uso> <out.als>");
        std::process::exit(2);
    }
    let src = std::fs::read_to_string(&args[0]).expect("読めません");
    let loaded = typeck::load(&args[0], &src);
    let mut manifest = serde_json::Map::new();
    let Some(model) = loaded.model.as_ref().filter(|_| !loaded.has_errors()) else {
        manifest.insert("skip".into(), "uso800 の構文・型エラー".into());
        println!("{}", serde_json::Value::Object(manifest));
        return;
    };
    manifest.insert(
        "overflow".into(),
        match model.options.overflow {
            OverflowMode::Reject => "reject",
            OverflowMode::Wrap => "wrap",
        }
        .into(),
    );
    manifest.insert("symmetry".into(), model.options.symmetry.into());
    manifest.insert("temporal".into(), model_is_temporal(model).into());
    match export(model) {
        Err(e) => {
            manifest.insert("skip".into(), e.into());
        }
        Ok((als, cmds, tests)) => {
            let mut body = als;
            let mut alloy_idx = 0usize;
            let mut list = Vec::new();
            let mut sorted: BTreeMap<usize, &CmdInfo> = BTreeMap::new();
            for c in &cmds {
                sorted.insert(c.uso, c);
            }
            for c in sorted.values() {
                let mut o = serde_json::Map::new();
                o.insert("uso".into(), c.uso.into());
                o.insert("kind".into(), c.kind.into());
                o.insert("name".into(), c.name.clone().into());
                if let Some(t) = &c.text {
                    body.push_str(t);
                    body.push('\n');
                    o.insert("alloy".into(), alloy_idx.into());
                    alloy_idx += 1;
                } else {
                    o.insert("alloy".into(), serde_json::Value::Null);
                }
                o.insert(
                    "skip".into(),
                    c.skip.clone().map_or(serde_json::Value::Null, Into::into),
                );
                list.push(serde_json::Value::Object(o));
            }
            // 性質の関係のテスト。`uso` はテストの番号（`uso800 test` の順）。Alloy の番号は `commands` の続き
            let mut tlist = Vec::new();
            for c in &tests {
                let mut o = serde_json::Map::new();
                o.insert("test".into(), c.uso.into());
                o.insert("kind".into(), c.kind.into());
                o.insert("name".into(), c.name.clone().into());
                if let Some(t) = &c.text {
                    body.push_str(t);
                    body.push('\n');
                    o.insert("alloy".into(), alloy_idx.into());
                    alloy_idx += 1;
                } else {
                    o.insert("alloy".into(), serde_json::Value::Null);
                }
                o.insert(
                    "skip".into(),
                    c.skip.clone().map_or(serde_json::Value::Null, Into::into),
                );
                tlist.push(serde_json::Value::Object(o));
            }
            std::fs::write(&args[1], body).expect("書き込めません");
            manifest.insert("skip".into(), serde_json::Value::Null);
            manifest.insert("commands".into(), list.into());
            manifest.insert("tests".into(), tlist.into());
        }
    }
    println!("{}", serde_json::Value::Object(manifest));
}
