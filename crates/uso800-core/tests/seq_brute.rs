//! 列（`seq`）の総当たりの突き合わせ（Round 16）。
//!
//! 1. **数と構造**: 小さいスコープで、列のフィールドのセルの割り当てをすべて数え上げ、回路と評価器が同じ
//!    判定をすること、「列として正しい」割り当ての数が数学の数（長さ k までの列の数 `1 + n + n² + … + nᵏ`）と
//!    一致すること。
//! 2. **演算**: 正しい列のすべてで、演算の結果を評価器で求め、Rust で書いた別の実装（仕様の言葉をそのまま
//!    書いたもの）と突き合わせる（添字・要素は代表的な値すべて）。
//! 3. **翻訳**: 演算を使った論理式について、回路の根の値と評価器の判定が、すべての割り当てで同じこと。
//!    SAT ソルバーの結果が「根が真になる割り当てがあるか」と同じこと（対称性の除去の有効・無効の両方）。

use std::collections::BTreeSet;

use uso800_core::bounds::IntAtoms;
use uso800_core::eval::{Evaluator, RelVal};
use uso800_core::instance::Instance;
use uso800_core::model::*;
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck::{self, check_query};
use uso800_syntax::parse_expression;

// ---- 仕様の言葉をそのまま書いた、列の演算の見本（要素は原子の番号） ----

/// 列の長さの上限 `n_max`（`N seq`）のもとでの演算。
struct Ref {
    n_max: usize,
}

impl Ref {
    fn first(&self, s: &[usize]) -> Vec<usize> {
        s.first().copied().into_iter().collect()
    }
    fn last(&self, s: &[usize]) -> Vec<usize> {
        s.last().copied().into_iter().collect()
    }
    fn rest(&self, s: &[usize]) -> Vec<usize> {
        s.iter().skip(1).copied().collect()
    }
    fn butlast(&self, s: &[usize]) -> Vec<usize> {
        s[..s.len().saturating_sub(1)].to_vec()
    }
    fn after_last_idx(&self, s: &[usize]) -> Option<usize> {
        // 添字の集合 `0 .. N-1` から使われている添字を引いた最小。いっぱいなら空
        (s.len() < self.n_max).then_some(s.len())
    }
    fn add(&self, s: &[usize], e: usize) -> Vec<usize> {
        let mut r = s.to_vec();
        if self.after_last_idx(s).is_some() {
            r.push(e);
        }
        r
    }
    fn set_at(&self, s: &[usize], i: i64, e: usize) -> Vec<usize> {
        let mut r = s.to_vec();
        if (0..s.len() as i64).contains(&i) {
            r[i as usize] = e;
        }
        r
    }
    fn insert(&self, s: &[usize], i: i64, e: usize) -> Vec<usize> {
        // `i` が使われている添字か、`afterLastIdx`（いっぱいでなければ長さ）のとき
        let ok = (0..s.len() as i64).contains(&i)
            || (i == s.len() as i64 && self.after_last_idx(s).is_some());
        if !ok {
            return s.to_vec();
        }
        let mut r = s.to_vec();
        r.insert(i as usize, e);
        r.truncate(self.n_max);
        r
    }
    fn delete(&self, s: &[usize], i: i64) -> Vec<usize> {
        let mut r = s.to_vec();
        if (0..s.len() as i64).contains(&i) {
            r.remove(i as usize);
        }
        r
    }
    fn append(&self, s: &[usize], t: &[usize]) -> Vec<usize> {
        let mut r = s.to_vec();
        if self.after_last_idx(s).is_some() {
            r.extend_from_slice(t);
            r.truncate(self.n_max);
        }
        r
    }
    fn subseq(&self, s: &[usize], from: i64, to: i64) -> Vec<usize> {
        if from < 0 {
            return Vec::new();
        }
        (0..s.len() as i64)
            .filter(|&k| k >= from && k <= to)
            .map(|k| s[k as usize])
            .collect()
    }
    fn inds_of(&self, s: &[usize], e: usize) -> Vec<i64> {
        (0..s.len())
            .filter(|&k| s[k] == e)
            .map(|k| k as i64)
            .collect()
    }
}

// ---- 解の読み出し ----

/// 列のフィールド `f` の、持ち主 `owner` の列（添字の小さい順の要素）。連続していなければ `None`。
fn seq_of(inst: &Instance, ints: IntAtoms, f: usize, owner: usize) -> Option<Vec<usize>> {
    let mut by_idx: Vec<(i64, usize)> = Vec::new();
    for t in &inst.fields[f] {
        if t[0] == owner {
            by_idx.push((ints.value_of(t[1])?, t[2]));
        }
    }
    by_idx.sort();
    for (k, (i, _)) in by_idx.iter().enumerate() {
        if *i != k as i64 {
            return None;
        }
    }
    Some(by_idx.into_iter().map(|(_, e)| e).collect())
}

fn seq_val(ints: IntAtoms, s: &[usize]) -> RelVal {
    RelVal::from_tuples(
        2,
        s.iter()
            .enumerate()
            .map(|(k, &e)| vec![ints.atom_of(k as i64).expect("範囲内"), e]),
    )
}

fn int_set(ints: IntAtoms, xs: &[i64]) -> RelVal {
    RelVal::from_tuples(
        1,
        xs.iter().map(|&v| vec![ints.atom_of(v).expect("範囲内")]),
    )
}

fn item_set(xs: &[usize]) -> RelVal {
    RelVal::from_tuples(1, xs.iter().map(|&e| vec![e]))
}

// ---- 数え上げ ----

/// 1 つの題材（1 つの `run {}` コマンド）の、すべてのセルの割り当てから、評価器が「正しい」と判定する解を集める。
/// 回路の判定と評価器の判定が同じであることも確かめる。
fn valid_instances(src: &str, max_inputs: usize) -> (Model, Vec<Instance>) {
    let loaded = typeck::load("seq_brute.uso", src);
    assert!(!loaded.has_errors(), "{:?}", loaded.diagnostics);
    let model = loaded.model.unwrap();
    let mut plain = model.clone();
    plain.options.symmetry = false;
    let p = prepare_command(&plain, 0).unwrap();
    assert!(p.unsupported().is_none(), "未対応");
    let n = p.num_inputs();
    assert!(n <= max_inputs, "入力が {n} 個で多すぎます");
    let mut out = Vec::new();
    let mut assign = vec![false; n];
    for mask in 0u64..(1u64 << n) {
        for (b, a) in assign.iter_mut().enumerate() {
            *a = (mask >> b) & 1 == 1;
        }
        let (root, inst, sk) = p.eval_under(&assign).unwrap();
        let v = p.verify(&inst, &sk).unwrap();
        assert_eq!(
            root, v.ok,
            "割り当て {mask:#b} で食い違い（回路 {root}、評価器 {}: {}）",
            v.ok, v.reason
        );
        if root {
            out.push(inst);
        }
    }
    (model, out)
}

/// 長さ k 以下の、n 種類の要素の列の数。
fn count_seqs(n: usize, k: usize) -> usize {
    (0..=k).map(|l| n.pow(l as u32)).sum()
}

#[test]
fn number_of_sequences_matches_mathematics() {
    // (要素の数, 長さの上限)。2 つの列のフィールドの割り当てを、すべて数え上げる
    for (items, n_max) in [(2usize, 3usize), (3, 2), (1, 3)] {
        let src = format!(
            "sig Item {{}}\none sig H {{ a: seq Item, b: seq Item }}\n\
             run {{ }} for exactly {items} Item, {n_max} seq"
        );
        let (_, valid) = valid_instances(&src, 18);
        let per = count_seqs(items, n_max);
        assert_eq!(
            valid.len(),
            per * per,
            "{items} 種類・長さ {n_max} までの列の数の 2 乗"
        );
        // どの解の列も、評価器の読み出しで 0 から連続している
        let ints = valid[0].ints.expect("整数の原子");
        for inst in &valid {
            for f in 0..2 {
                let s = seq_of(inst, ints, f, inst.members(SigId(1))[0]).expect("連続している");
                assert!(s.len() <= n_max);
            }
        }
    }
}

#[test]
fn sequence_operations_match_the_reference() {
    let n_max = 3;
    let src = "sig Item {}\none sig H { a: seq Item, b: seq Item }\n\
               run { } for exactly 2 Item, 3 seq";
    let (model, valid) = valid_instances(src, 14);
    assert_eq!(valid.len(), count_seqs(2, n_max).pow(2));
    let r = Ref { n_max };
    let item = model.find_sig("Item").unwrap();
    let h = model.find_sig("H").unwrap();
    let (fa, fb) = (
        model.find_fields("a")[0].index(),
        model.find_fields("b")[0].index(),
    );
    let loaded = typeck::load("seq_brute.uso", src);
    let file = &loaded.parsed.file;
    let locals = vec![
        (
            "i".to_string(),
            Sort::Rel(RelType::unary(ColType::of(Base::Int))),
        ),
        (
            "j".to_string(),
            Sort::Rel(RelType::unary(ColType::of(Base::Int))),
        ),
        (
            "e".to_string(),
            Sort::Rel(RelType::unary(ColType::of(Base::Sig(item)))),
        ),
    ];
    let compile = |q: &str| {
        let ast = parse_expression(q).expr.expect("構文");
        let cq = check_query(file, src, &ast, q, &locals, &[]);
        assert!(cq.diagnostics.is_empty(), "{q}: {:?}", cq.diagnostics);
        let expr = cq.expr.expect("型検査");
        let vars: Vec<VarId> = cq.bound.iter().map(|(_, v)| *v).collect();
        (cq.model, expr, vars)
    };
    let idxs: [i64; 8] = [-8, -1, 0, 1, 2, 3, 4, 7];
    let mut checked = 0usize;
    // 1 つの式を、すべての解・添字・要素で評価して、見本の値と比べる
    // `want(a, b, i, j, e)` は期待する値
    #[allow(clippy::type_complexity)]
    let mut check =
        |q: &str,
         vars_used: &str,
         want: &dyn Fn(&[usize], &[usize], i64, i64, usize, IntAtoms) -> RelVal| {
            let (cm, expr, vars) = compile(q);
            let items_of = |inst: &Instance| inst.members(item);
            for inst in &valid {
                let ints = inst.ints.unwrap();
                let owner = inst.members(h)[0];
                let a = seq_of(inst, ints, fa, owner).unwrap();
                let b = seq_of(inst, ints, fb, owner).unwrap();
                let is: Vec<i64> = if vars_used.contains('i') {
                    idxs.to_vec()
                } else {
                    vec![0]
                };
                let js: Vec<i64> = if vars_used.contains('j') {
                    idxs.to_vec()
                } else {
                    vec![0]
                };
                let es: Vec<usize> = if vars_used.contains('e') {
                    items_of(inst)
                } else {
                    vec![items_of(inst)[0]]
                };
                for &i in &is {
                    for &j in &js {
                        for &e in &es {
                            let mut ev = Evaluator::new(&cm, inst);
                            ev.bind(vars[0], RelVal::atom(ints.atom_of(i).unwrap()));
                            ev.bind(vars[1], RelVal::atom(ints.atom_of(j).unwrap()));
                            ev.bind(vars[2], RelVal::atom(e));
                            let got = ev.eval_rel(&expr).unwrap();
                            let exp = want(&a, &b, i, j, e, ints);
                            assert_eq!(got, exp, "{q}: a={a:?} b={b:?} i={i} j={j} e={e}");
                            checked += 1;
                        }
                    }
                }
            }
        };
    check("first[H.a]", "", &|a, _, _, _, _, _| item_set(&r.first(a)));
    check("last[H.a]", "", &|a, _, _, _, _, _| item_set(&r.last(a)));
    check("rest[H.a]", "", &|a, _, _, _, _, ints| {
        seq_val(ints, &r.rest(a))
    });
    check("butlast[H.a]", "", &|a, _, _, _, _, ints| {
        seq_val(ints, &r.butlast(a))
    });
    check("elems[H.a]", "", &|a, _, _, _, _, _| {
        item_set(
            &a.iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>(),
        )
    });
    check("inds[H.a]", "", &|a, _, _, _, _, ints| {
        int_set(ints, &(0..a.len() as i64).collect::<Vec<_>>())
    });
    check("lastIdx[H.a]", "", &|a, _, _, _, _, ints| {
        int_set(
            ints,
            &a.len()
                .checked_sub(1)
                .map(|k| k as i64)
                .into_iter()
                .collect::<Vec<_>>(),
        )
    });
    check("afterLastIdx[H.a]", "", &|a, _, _, _, _, ints| {
        int_set(
            ints,
            &r.after_last_idx(a)
                .map(|k| k as i64)
                .into_iter()
                .collect::<Vec<_>>(),
        )
    });
    check("idxOf[H.a, e]", "e", &|a, _, _, _, e, ints| {
        int_set(
            ints,
            &r.inds_of(a, e)
                .into_iter()
                .min()
                .into_iter()
                .collect::<Vec<_>>(),
        )
    });
    check("lastIdxOf[H.a, e]", "e", &|a, _, _, _, e, ints| {
        int_set(
            ints,
            &r.inds_of(a, e)
                .into_iter()
                .max()
                .into_iter()
                .collect::<Vec<_>>(),
        )
    });
    check("indsOf[H.a, e]", "e", &|a, _, _, _, e, ints| {
        int_set(ints, &r.inds_of(a, e))
    });
    check("add[H.a, e]", "e", &|a, _, _, _, e, ints| {
        seq_val(ints, &r.add(a, e))
    });
    check("setAt[H.a, i, e]", "ie", &|a, _, i, _, e, ints| {
        seq_val(ints, &r.set_at(a, i, e))
    });
    check("insert[H.a, i, e]", "ie", &|a, _, i, _, e, ints| {
        seq_val(ints, &r.insert(a, i, e))
    });
    check("delete[H.a, i]", "i", &|a, _, i, _, _, ints| {
        seq_val(ints, &r.delete(a, i))
    });
    check("append[H.a, H.b]", "", &|a, b, _, _, _, ints| {
        seq_val(ints, &r.append(a, b))
    });
    check("subseq[H.a, i, j]", "ij", &|a, _, i, j, _, ints| {
        seq_val(ints, &r.subseq(a, i, j))
    });
    check("at[H.a, i]", "i", &|a, _, i, _, _, _| {
        item_set(
            &usize::try_from(i)
                .ok()
                .and_then(|k| a.get(k).copied())
                .into_iter()
                .collect::<Vec<_>>(),
        )
    });
    // 論理式（述語）の値
    let mut check_bool = |q: &str, want: &dyn Fn(&[usize]) -> bool| {
        let (cm, expr, _) = compile(q);
        for inst in &valid {
            let ints = inst.ints.unwrap();
            let a = seq_of(inst, ints, fa, inst.members(h)[0]).unwrap();
            let mut ev = Evaluator::new(&cm, inst);
            let got = ev.eval_bool(&expr).unwrap();
            assert_eq!(got, want(&a), "{q}: a={a:?}");
            checked += 1;
        }
    };
    check_bool("isEmpty[H.a]", &|a| a.is_empty());
    check_bool("hasDups[H.a]", &|a| {
        a.iter().collect::<BTreeSet<_>>().len() < a.len()
    });
    assert!(checked > 20000, "突き合わせた数が少なすぎます: {checked}");
    eprintln!("列の演算を見本と突き合わせた数: {checked}");
}

// ---- 翻訳（回路）と評価器・ソルバーの突き合わせ ----

fn brute_commands(name: &str, src: &str, max_inputs: usize) -> usize {
    let loaded = typeck::load(name, src);
    assert!(!loaded.has_errors(), "{name}: {:?}", loaded.diagnostics);
    let model = loaded.model.unwrap();
    assert!(!model.commands.is_empty());
    let mut plain = model.clone();
    plain.options.symmetry = false;
    let mut total = 0usize;
    for i in 0..model.commands.len() {
        let p = prepare_command(&plain, i).unwrap();
        assert!(p.unsupported().is_none(), "{name}#{i}: 未対応");
        let n = p.num_inputs();
        assert!(n <= max_inputs, "{name}#{i}: 入力が {n} 個で多すぎます");
        let mut any = false;
        let mut assign = vec![false; n];
        for mask in 0u64..(1u64 << n) {
            for (b, a) in assign.iter_mut().enumerate() {
                *a = (mask >> b) & 1 == 1;
            }
            let (root, inst, sk) = p.eval_under(&assign).unwrap();
            let v = p.verify(&inst, &sk).unwrap();
            assert_eq!(
                root, v.ok,
                "{name}#{i}: 割り当て {mask:#b} で食い違い（回路 {root}、評価器 {}: {}）",
                v.ok, v.reason
            );
            any |= root;
            total += 1;
        }
        let with_sym = prepare_command(&model, i).unwrap();
        for (label, q) in [("除去なし", &p), ("除去あり", &with_sym)] {
            let mut backend = BatSatBackend::new();
            let o = q.solve(&mut backend);
            match o.kind {
                OutcomeKind::Sat(_) => {
                    assert!(any, "{name}#{i}（{label}）: ソルバーは SAT、全探索は UNSAT")
                }
                OutcomeKind::Unsat => assert!(
                    !any,
                    "{name}#{i}（{label}）: ソルバーは UNSAT、全探索は SAT"
                ),
                other => panic!("{name}#{i}（{label}）: 予期しない結果 {other:?}"),
            }
        }
    }
    total
}

#[test]
fn circuit_matches_evaluator_on_sequence_formulas() {
    // 1 つの列のフィールド（要素 2 種類・長さ 3 まで: 入力 6 個）。添字・要素は量化子で動かす
    let exprs = [
        "first[H.a]",
        "last[H.a]",
        "rest[H.a]",
        "butlast[H.a]",
        "elems[H.a]",
        "inds[H.a]",
        "lastIdx[H.a]",
        "afterLastIdx[H.a]",
        "idxOf[H.a, e]",
        "lastIdxOf[H.a, e]",
        "indsOf[H.a, e]",
        "add[H.a, e]",
        "setAt[H.a, i, e]",
        "insert[H.a, i, e]",
        "delete[H.a, i]",
        "subseq[H.a, 0, i]",
        "subseq[H.a, i, 2]",
        "at[H.a, i]",
    ];
    let mut body = String::from("sig Item {}\none sig H { a: seq Item }\n");
    for x in exprs {
        for f in [
            format!("some i: Int, e: Item | some {x}"),
            format!("some i: Int, e: Item | #{x} = 2"),
            format!("all i: Int, e: Item | #{x} <= 1"),
            format!("some i: Int, e: Item | lone {x} and some {x}"),
            format!("all i: Int, e: Item | no {x} or one {x} or #{x} >= 2"),
        ] {
            body.push_str(&format!(
                "run {{ {f} }} for exactly 2 Item, 3 seq, 3 bits\n"
            ));
        }
    }
    for f in [
        "isEmpty[H.a]",
        "hasDups[H.a]",
        "not isEmpty[H.a] and not hasDups[H.a]",
        "isEmpty[rest[H.a]] and not isEmpty[H.a]",
        "hasDups[add[H.a, first[H.a]]]",
    ] {
        body.push_str(&format!(
            "run {{ {f} }} for exactly 2 Item, 3 seq, 3 bits\n"
        ));
    }
    let total = brute_commands("unary", &body, 8);
    eprintln!("1 つの列: 割り当て {total} 個を突き合わせた");
}

#[test]
fn circuit_matches_evaluator_on_two_sequences() {
    // 2 つの列（要素 2 種類・長さ 2 まで: 入力 8 個）
    let src = "sig Item {}\none sig H { a: seq Item, b: seq Item }\n\
               run { some append[H.a, H.b] } for exactly 2 Item, 2 seq, 3 bits\n\
               run { #append[H.a, H.b] = 3 and H.a != H.b } for exactly 2 Item, 2 seq, 3 bits\n\
               run { append[H.a, H.b] = append[H.b, H.a] and some H.a and some H.b } for exactly 2 Item, 2 seq, 3 bits\n\
               run { append[H.a, none -> none] != H.a } for exactly 2 Item, 2 seq, 3 bits\n\
               run { first[append[H.a, H.b]] != first[H.a] } for exactly 2 Item, 2 seq, 3 bits\n\
               run { last[append[H.a, H.b]] = last[H.b] and some H.b and #H.a = 1 } for exactly 2 Item, 2 seq, 3 bits\n";
    let total = brute_commands("binary", src, 10);
    eprintln!("2 つの列: 割り当て {total} 個を突き合わせた");
}

// ---- 解の数（対称性の除去を切る・入れる）と、答えが同じこと ----

#[test]
fn symmetry_breaking_does_not_change_answers_for_sequences() {
    // 長さ 2 までの列（要素 3 種類）。答え（SAT / UNSAT）が、対称性の除去の有効・無効で変わらない
    let body = "sig Item {}\nsig Box { s: seq Item }\n";
    let cmds = [
        (
            "run { some b: Box | #b.s = 2 and not hasDups[b.s] } for 3 but 2 seq",
            true,
        ),
        ("run { some b: Box | #b.s = 3 } for 3 but 2 seq", false),
        ("run { some b: Box | #b.s = 3 } for 3 but 3 seq", true),
        (
            "check { all b: Box | some b.s implies first[b.s] in elems[b.s] } for 3 but 2 seq",
            false,
        ),
        (
            "check { all b: Box | hasDups[b.s] implies #b.s = 2 } for 3 but 2 seq",
            false,
        ),
        (
            "check { all b: Box | hasDups[b.s] implies #b.s = 2 } for 3 but 3 seq",
            true,
        ),
    ];
    for (c, sat) in cmds {
        let src = format!("{body}{c}\n");
        let loaded = typeck::load("sym.uso", &src);
        assert!(!loaded.has_errors(), "{c}: {:?}", loaded.diagnostics);
        let model = loaded.model.unwrap();
        let mut off = model.clone();
        off.options.symmetry = false;
        for (label, m) in [("除去あり", &model), ("除去なし", &off)] {
            let p = prepare_command(m, 0).unwrap();
            let mut b = BatSatBackend::new();
            let found = matches!(p.solve(&mut b).kind, OutcomeKind::Sat(_));
            assert_eq!(found, sat, "{c}（{label}）");
        }
    }
}

// ---- 解の数（対称性の除去を切る）が数学の数と合うこと ----

fn solution_count(src: &str) -> usize {
    let loaded = typeck::load("count.uso", src);
    assert!(!loaded.has_errors(), "{:?}", loaded.diagnostics);
    let mut model = loaded.model.unwrap();
    model.options.symmetry = false;
    let p = prepare_command(&model, 0).unwrap();
    let mut b = BatSatBackend::new();
    let mut n = 0usize;
    let exhausted = p.solve_many(&mut b, 100_000, |o| {
        if matches!(o.kind, OutcomeKind::Sat(_)) {
            n += 1;
        }
    });
    assert!(exhausted, "解が多すぎて出し切れません: {src}");
    n
}

#[test]
fn solution_counts_match_mathematics() {
    // 1 つの列: 長さ k 以下・n 種類の列の数 `1 + n + … + nᵏ`
    for (items, n_max) in [(1usize, 3usize), (2, 3), (3, 2), (3, 3), (2, 1), (2, 0)] {
        let src = format!(
            "sig Item {{}}\none sig H {{ s: seq Item }}\nrun {{ }} for exactly {items} Item, {n_max} seq"
        );
        assert_eq!(
            solution_count(&src),
            count_seqs(items, n_max),
            "{items} 種類・長さ {n_max} まで"
        );
    }
    // 2 つの持ち主: 数の 2 乗
    let src =
        "sig Item {}\nsig Box { s: seq Item }\nrun { } for exactly 2 Box, exactly 2 Item, 3 seq";
    assert_eq!(solution_count(src), count_seqs(2, 3).pow(2));
    // 長さがちょうど 2 の列: n²
    let src = "sig Item {}\none sig H { s: seq Item }\nrun { #H.s = 2 } for exactly 3 Item, 3 seq";
    assert_eq!(solution_count(src), 9);
    // 重複のない長さ 3 の列（3 種類）: 3! = 6
    let src = "sig Item {}\none sig H { s: seq Item }\nrun { #H.s = 3 and not hasDups[H.s] } for exactly 3 Item, 3 seq";
    assert_eq!(solution_count(src), 6);
    // `seq` の上限は `for N` の N が既定: `for 2` なら長さ 2 まで
    let src = "sig Item {}\none sig H { s: seq Item }\nrun { } for exactly 2 Item";
    assert_eq!(solution_count(src), count_seqs(2, 3), "既定は 3 までの列");
    let src = "sig Item {}\none sig H { s: seq Item }\nrun { } for exactly 2 Item, 2 seq";
    assert_eq!(solution_count(src), count_seqs(2, 2));
}
