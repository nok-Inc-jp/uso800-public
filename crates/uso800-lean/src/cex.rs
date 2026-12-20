//! L2: 反例・例を、原子を `Fin n` にした具体的な値として書き出す（`decide` で Lean にも検査させる）。
//!
//! 整数の仕様（Round 13）は、幅 `N` を調べた幅（インスタンスのビット幅）の具体値にし、整数の列は `BitVec N` の値の
//! 表（`Int` に直して比べる）にする。

use uso800_core::eval::RelVal;
use uso800_core::instance::{Instance, name_atoms};
use uso800_core::model::*;
use uso800_core::run::Skolem;
use uso800_core::trace::Trace;
use uso800_syntax::Span;

use crate::rel::K;
use crate::tr::Gen;

/// インスタンスの原子を `0..n` に詰め直した対応（sig の原子と文字列の原子。整数の原子は値で表す）。
pub struct AtomMap {
    to_fin: Vec<Option<usize>>,
    /// 原子の数（宇宙 `univ` の大きさ）。
    pub n: usize,
    /// 型 `Fin tn` の大きさ。原子が 0 個で、文字列のリテラルの原子（値は何でもよい）が要るときだけ 1。
    pub tn: usize,
}

impl AtomMap {
    /// `need_junk`: 文字列のリテラルのうち、このコマンドに届かないもの（値は何でもよい）が構造体にあるか。
    pub fn new(inst: &Instance, need_junk: bool) -> AtomMap {
        let mut to_fin = vec![None; inst.n];
        let mut n = 0;
        for (a, slot) in to_fin.iter_mut().enumerate() {
            // 整数の原子（`root_of` の外）は、値そのもので表すので番号を振らない
            let sig_atom = a < inst.root_of.len() && inst.is_present(a);
            let str_atom = a >= inst.strs.start && a < inst.strs.start + inst.strs.count();
            if sig_atom || str_atom {
                *slot = Some(n);
                n += 1;
            }
        }
        let tn = if n == 0 && need_junk { 1 } else { n };
        AtomMap { to_fin, n, tn }
    }

    /// 宇宙のリスト（`Fin tn` の先頭 `n` 個）。
    pub fn univ_text(&self) -> String {
        if self.tn == self.n {
            format!("List.finRange {}", self.n)
        } else {
            format!("(List.finRange {}).take {}", self.tn, self.n)
        }
    }

    pub fn fin(&self, a: usize) -> Option<usize> {
        self.to_fin.get(a).copied().flatten()
    }
}

/// 組の 1 つの成分。
#[derive(Clone, Copy)]
enum Cell {
    /// `Fin n` の番号。
    A(usize),
    /// 整数の値。
    I(i64),
    /// 混ざる列（`α ⊕ BitVec N`）の、原子の側（`Fin n` の番号）。
    MA(usize),
    /// 混ざる列の、整数の側（値）。
    MI(i64),
}

fn cell_text(c: Cell) -> String {
    match c {
        Cell::A(a) => a.to_string(),
        Cell::I(v) => format!("({v} : Int)"),
        Cell::MA(a) => format!("(0, ({a} : Int))"),
        Cell::MI(v) => format!("(1, ({v} : Int))"),
    }
}

/// 値を比べる鍵。混ざる列は「(0, 原子の番号) か (1, 整数の値)」の組にして比べる。
fn key_text(var: &str, k: K) -> String {
    match k {
        K::A => format!("{var}.val"),
        K::I => format!("{var}.toInt"),
        K::M => format!("({var}.elim (fun a => (0, (a.val : Int))) (fun b => (1, b.toInt)))"),
    }
}

fn elem_type(k: K) -> &'static str {
    match k {
        K::A => "Nat",
        K::I => "Int",
        K::M => "(Nat × Int)",
    }
}

/// 組のリストを `contains` で調べる関数（`kinds` は各列の種類）。
fn tuple_fn(kinds: &[K], tuples: &[Vec<Cell>]) -> String {
    let arity = kinds.len();
    let vars: Vec<String> = if arity == 1 {
        vec!["a".to_string()]
    } else {
        (0..arity).map(|i| format!("a{i}")).collect()
    };
    if tuples.is_empty() {
        return if arity == 1 {
            "fun _ => false".to_string()
        } else {
            format!("fun {} => false", vec!["_"; arity].join(" "))
        };
    }
    let list = tuples
        .iter()
        .map(|t| {
            if arity == 1 {
                cell_text(t[0])
            } else {
                format!(
                    "({})",
                    t.iter()
                        .map(|c| cell_text(*c))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let key = if arity == 1 {
        key_text(&vars[0], kinds[0])
    } else {
        format!(
            "({})",
            vars.iter()
                .zip(kinds)
                .map(|(v, k)| key_text(v, *k))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let list = if kinds.iter().any(|k| *k != K::A) {
        // 成分の型を決めるため、リストに型を付ける
        let ty = kinds
            .iter()
            .map(|k| elem_type(*k))
            .collect::<Vec<_>>()
            .join(" × ");
        format!("([{list}] : List ({ty}))")
    } else {
        format!("[{list}]")
    };
    format!("fun {} => {list}.contains {key}", vars.join(" "))
}

/// 組の成分を、列の種類に合わせてインスタンスの原子から作る。sig の原子が宇宙の外なら `None`。
fn cells(inst: &Instance, map: &AtomMap, kinds: &[K], t: &[usize]) -> Option<Vec<Cell>> {
    t.iter()
        .zip(kinds)
        .map(|(&a, k)| match k {
            K::A => map.fin(a).map(Cell::A),
            K::I => inst.int_value(a).map(Cell::I),
            K::M => map
                .fin(a)
                .map(Cell::MA)
                .or_else(|| inst.int_value(a).map(Cell::MI)),
        })
        .collect()
}

/// 関係の値を `Fin n`・`BitVec N` の上の関数にする。原子が宇宙の外なら `None`。
fn rel_val_fn(inst: &Instance, v: &RelVal, map: &AtomMap, kinds: &[K]) -> Option<String> {
    let mut ts: Vec<Vec<Cell>> = Vec::new();
    for t in &v.tuples {
        ts.push(cells(inst, map, kinds, t)?);
    }
    Some(tuple_fn(kinds, &ts))
}

/// 文字列のフィールド（`String` の集合と、リテラルごとの原子）の値。このコマンドに届くリテラルの原子は
/// インスタンスの文字列の原子、届かないリテラルは何でもよい（先頭の原子）。
fn str_fields(g: &Gen<'_>, inst: &Instance, map: &AtomMap) -> String {
    if !g.str_spec {
        return String::new();
    }
    let xs: Vec<Vec<Cell>> = (0..inst.strs.count())
        .filter_map(|k| map.fin(inst.strs.start + k).map(|x| vec![Cell::A(x)]))
        .collect();
    let mut out = format!("  {} := {}\n", g.str_name, tuple_fn(&[K::A], &xs));
    for (k, text) in g.lits.iter().enumerate() {
        let x = inst
            .strs
            .atom_of(text)
            .and_then(|a| map.fin(a))
            .unwrap_or(0);
        out.push_str(&format!("  {} := ({x} : Fin {})\n", g.lit_names[k], map.tn));
    }
    out
}

/// インスタンスを `S (Fin n)`（整数の仕様は `S (Fin n) bits`）の定義として書き出す。
/// 時相のインスタンス（ラッソ）は `trace_def`。
pub fn instance_def(
    g: &Gen<'_>,
    s: &str,
    def_name: &str,
    doc: &str,
    inst: &Instance,
    map: &AtomMap,
) -> Option<String> {
    let model = g.model;
    if inst.ints.is_some() && !g.int_spec {
        return None;
    }
    let names = name_atoms(model, inst);
    let legend: Vec<String> = names
        .iter()
        .filter_map(|(a, n)| map.fin(*a).map(|k| format!("{k} = {}", n.id)))
        .collect();
    let ty = if g.int_spec {
        format!("{s} (Fin {}) {}", map.tn, inst.bits)
    } else {
        format!("{s} (Fin {})", map.tn)
    };
    let mut out = format!(
        "/-- {doc}\n    原子: {} -/\ndef {def_name} : {ty} where\n  univ := {}\n",
        legend.join(", "),
        map.univ_text()
    );
    if g.seq_spec {
        out.push_str(&format!("  seqN := {}\n", inst.seq));
    }
    if g.int_ctx {
        out.push_str(&format!("  ints := {}\n", inst.ints.is_some()));
    }
    for (i, name) in g.nm.sigs.iter().enumerate() {
        let xs: Vec<Vec<Cell>> = inst
            .members(SigId(i as u32))
            .into_iter()
            .filter_map(|a| map.fin(a).map(|k| vec![Cell::A(k)]))
            .collect();
        out.push_str(&format!("  {name} := {}\n", tuple_fn(&[K::A], &xs)));
    }
    out.push_str(&str_fields(g, inst, map));
    for (i, _) in model.fields.iter().enumerate() {
        let kinds = g.field_kinds(FieldId(i as u32)).ok()?;
        let tuples: Vec<Vec<Cell>> = inst.fields[i]
            .iter()
            .filter_map(|t| cells(inst, map, &kinds, t))
            .collect();
        out.push_str(&format!(
            "  {} := {}\n",
            g.nm.fields[i],
            tuple_fn(&kinds, &tuples)
        ));
    }
    Some(out)
}

/// `run pred` の引数の値を Lean の項にする（原子は `(k : Fin n)`、整数は `some` の値、関係は関数）。
pub fn param_terms(
    g: &Gen<'_>,
    pred: PredId,
    params: &[Skolem],
    inst: &Instance,
    map: &AtomMap,
) -> Option<Vec<String>> {
    let p = g.model.pred(pred);
    let mut out = Vec::new();
    for &v in &p.params {
        let sk = params.iter().find(|s| s.var == v)?;
        if g.is_int_param(v) {
            let [t] = sk.value.tuples.iter().collect::<Vec<_>>()[..] else {
                return None;
            };
            let x = inst.int_value(t[0])?;
            out.push(format!("(some (BitVec.ofInt {} ({x})))", inst.bits));
        } else if g.atom_params.contains(&v) {
            let [t] = sk.value.tuples.iter().collect::<Vec<_>>()[..] else {
                return None;
            };
            out.push(format!("({} : Fin {})", map.fin(t[0])?, map.tn));
        } else {
            let lv = g.model.var(v);
            let Sort::Rel(rt) = &lv.sort else {
                return None;
            };
            let kinds = g.kinds_of_rt(rt, Span::default()).ok()?;
            out.push(format!("({})", rel_val_fn(inst, &sk.value, map, &kinds)?));
        }
    }
    Some(out)
}

/// どこかの状態に現れる原子・組をまとめたインスタンス（原子の番号と名前を、状態によらず安定させるため）。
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

/// 列の種類から、`Fin n`・`BitVec N` の上の関数の型（`Fin 3 → Fin 3 → Bool`）を作る。
fn fn_ty(kinds: &[K], n: usize, bits: usize) -> String {
    let mut parts: Vec<String> = kinds
        .iter()
        .map(|k| match k {
            K::A => format!("Fin {n}"),
            K::I => format!("BitVec {bits}"),
            K::M => format!("(Fin {n} ⊕ BitVec {bits})"),
        })
        .collect();
    parts.push("Bool".to_string());
    parts.join(" → ")
}

/// 時相の反例・例（ラッソ）を、`var` の値を `Nat → …` の周期的な関数にした具体値として書き出す。
///
/// 状態 `0..k-1` と戻り先 `l`（最後の状態の次の状態）から、時刻 `t` の値を `Lasso.fold k l t` 番目の状態の値にする。
/// `Uso800.Lasso` のインスタンス（`l` 時刻目以降は周期 `k - l`）も一緒に書く。有限の道（行き止まり・CTI）は書き出せない。
pub fn trace_def(g: &Gen<'_>, s: &str, def_name: &str, doc: &str, trace: &Trace) -> Option<String> {
    if trace.finite() || trace.states.is_empty() {
        return None;
    }
    let model = g.model;
    let st0 = &trace.states[0];
    if st0.ints.is_some() && !g.int_spec {
        return None;
    }
    let k = trace.states.len();
    let l = trace.loop_to.min(k - 1);
    let p = k - l;
    let union = union_instance(trace);
    let map = AtomMap::new(&union, g.str_spec && !g.lits.is_empty());
    let names = name_atoms(model, &union);
    let legend: Vec<String> = names
        .iter()
        .filter_map(|(a, n)| map.fin(*a).map(|i| format!("{i} = {}", n.id)))
        .collect();
    let bits = st0.bits;
    let ty = if g.int_spec {
        format!("{s} (Fin {}) {bits}", map.tn)
    } else {
        format!("{s} (Fin {})", map.tn)
    };
    let base = def_name.trim_matches(['«', '»']).to_string();
    let mut helpers = String::new();
    let mut hyps = String::new();
    let mut body = format!("  univ := {}\n", map.univ_text());
    if g.seq_spec {
        body.push_str(&format!("  seqN := {}\n", st0.seq));
    }
    if g.int_ctx {
        body.push_str(&format!("  ints := {}\n", st0.ints.is_some()));
    }
    let mut hcount = 0usize;
    // 時刻ごとの表（`var` の値）の定義を作り、その名前を返す
    let mut table = |kinds: &[K], per_state: Vec<String>| -> String {
        let h = crate::names::quote(&format!("{base}_v{hcount}"));
        hcount += 1;
        let mut t = format!(
            "def {h} (s : Nat) : {} :=\n  match s with\n",
            fn_ty(kinds, map.tn, bits)
        );
        for (i, f) in per_state.iter().enumerate() {
            t.push_str(&format!("  | {i} => {f}\n"));
        }
        t.push_str(&format!("  | _ => {}\n\n", tuple_fn(kinds, &[])));
        helpers.push_str(&t);
        h
    };
    for (i, name) in g.nm.sigs.iter().enumerate() {
        let sid = SigId(i as u32);
        if model.sig(sid).is_var {
            let per: Vec<String> = trace
                .states
                .iter()
                .map(|st| {
                    let xs: Vec<Vec<Cell>> = st
                        .members(sid)
                        .into_iter()
                        .filter_map(|a| map.fin(a).map(|x| vec![Cell::A(x)]))
                        .collect();
                    tuple_fn(&[K::A], &xs)
                })
                .collect();
            let h = table(&[K::A], per);
            body.push_str(&format!(
                "  {name} := fun t => {h} (Uso800.Lasso.fold {k} {l} t)\n"
            ));
            hyps.push_str(&format!(
                " (fun t ht => congrArg {h} (Uso800.Lasso.fold_period (k := {k}) (l := {l}) (p := {p}) rfl ht))"
            ));
        } else {
            let xs: Vec<Vec<Cell>> = st0
                .members(sid)
                .into_iter()
                .filter_map(|a| map.fin(a).map(|x| vec![Cell::A(x)]))
                .collect();
            body.push_str(&format!("  {name} := {}\n", tuple_fn(&[K::A], &xs)));
        }
    }
    body.push_str(&str_fields(g, st0, &map));
    for (i, fd) in model.fields.iter().enumerate() {
        let kinds = g.field_kinds(FieldId(i as u32)).ok()?;
        let name = &g.nm.fields[i];
        if fd.is_var {
            let mut per = Vec::new();
            for st in &trace.states {
                let tuples: Vec<Vec<Cell>> = st.fields[i]
                    .iter()
                    .filter_map(|t| cells(st, &map, &kinds, t))
                    .collect();
                per.push(tuple_fn(&kinds, &tuples));
            }
            let h = table(&kinds, per);
            body.push_str(&format!(
                "  {name} := fun t => {h} (Uso800.Lasso.fold {k} {l} t)\n"
            ));
            hyps.push_str(&format!(
                " (fun t ht => congrArg {h} (Uso800.Lasso.fold_period (k := {k}) (l := {l}) (p := {p}) rfl ht))"
            ));
        } else {
            let tuples: Vec<Vec<Cell>> = st0.fields[i]
                .iter()
                .filter_map(|t| cells(st0, &map, &kinds, t))
                .collect();
            body.push_str(&format!("  {name} := {}\n", tuple_fn(&kinds, &tuples)));
        }
    }
    if g.past_spec {
        body.push_str("  uso_now := 0\n");
    }
    let mut out = helpers;
    out.push_str(&format!(
        "/-- {doc}\n    原子: {}\n    ラッソ: 状態 0〜{} の次は状態 {l}（時刻 {l} 以降は周期 {p}） -/\ndef {def_name} : {ty} where\n{body}\n",
        legend.join(", "),
        k - 1
    ));
    if g.past_spec {
        out.push_str(&format!(
            "/-- 上の値は、位置 0 から始まり、時刻 {l} 以降、周期 {p} で同じ値を繰り返す（`Uso800.PLasso`。過去の演算子の値も、入れ子の深さぶん遅れて周期的になる）。 -/\ninstance : Uso800.PLasso {def_name} {l} {p} where\n  pos0 := rfl\n  pos := by decide\n  win_per := {s}.win_per {def_name} {l} {p}{hyps}\n\n"
        ));
    } else {
        out.push_str(&format!(
            "/-- 上の値は、時刻 {l} 以降、周期 {p} で同じ値を繰り返す（`Uso800.Lasso`）。 -/\ninstance : Uso800.Lasso {def_name} {l} {p} where\n  pos := by decide\n  per := {s}.shift_per {def_name} {l} {p}{hyps}\n\n"
        ));
    }
    Some(out)
}
