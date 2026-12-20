//! `util/ordering`（Round 16）のテスト。
//!
//! - 順序の付け方の数が、数学で決まる数（n!）と合う（対称性の除去を切ったとき）
//! - 対称性の除去が有効でも無効でも、答え（SAT / UNSAT）が同じで、有効のときは同型な解が 1 つに絞られる
//! - `first`・`last`・`next`・`prev`・`lt` などの性質（`check` が反例なし）
//! - `exactly`: 順序の sig のスコープは、書かなくても・小さく書いても、ちょうどの数になる
//! - enum（と `one sig` の子だけの sig）の順序は、宣言の順（Alloy と同じ）

mod common;

use common::result_of;
use uso800_core::model::Model;
use uso800_core::run::{Outcome, OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(src: &str) -> Model {
    let l = typeck::load("ordering.uso", src);
    assert!(!l.has_errors(), "{:?}\n{src}", l.diagnostics);
    l.model.unwrap()
}

fn plain(model: &Model) -> Model {
    let mut m = model.clone();
    m.options.symmetry = false;
    m
}

fn solutions(model: &Model, i: usize, max: usize) -> (Vec<Outcome>, bool) {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let mut out = Vec::new();
    let exhausted = p.solve_many(&mut b, max, |o| out.push(o));
    (out, exhausted)
}

fn count(model: &Model, i: usize) -> usize {
    let (v, exhausted) = solutions(model, i, 5000);
    assert!(exhausted, "数え切れません");
    v.iter()
        .filter(|o| matches!(o.kind, OutcomeKind::Sat(_)))
        .count()
}

fn factorial(n: usize) -> usize {
    (1..=n).product()
}

/// n 個の原子の順序の付け方は n! 通り。対称性の除去を切ると、全部数える。
#[test]
fn number_of_orders_is_factorial() {
    for n in 1..=5 {
        let m = load(&format!(
            "open util/ordering[A]\nsig A {{}}\nrun {{}} for {n}\n"
        ));
        assert_eq!(count(&plain(&m), 0), factorial(n), "n = {n}");
        // 有効のときは、同型な解（原子の入れ替えで移りあう解）が 1 つに絞られる
        let on = count(&m, 0);
        assert!(on >= 1 && on <= factorial(n), "n = {n}: {on}");
        if n >= 3 {
            assert!(
                on < factorial(n),
                "対称性の除去が効いていません: n = {n}: {on}"
            );
        }
    }
}

/// 部分集合の sig を足すと、順序の数 n! に、部分集合の選び方 2^n がかかる。
#[test]
fn orders_times_subsets() {
    for n in 1..=4 {
        let m = load(&format!(
            "open util/ordering[A]\nsig A {{}}\nsig S in A {{}}\nrun {{}} for {n}\n"
        ));
        assert_eq!(count(&plain(&m), 0), factorial(n) * (1 << n), "n = {n}");
    }
}

/// 原子の入れ替えで移りあう解は、同じ形に数える（対称性の除去を有効にしても、形の種類は変わらない）。
#[test]
fn symmetry_on_and_off_agree() {
    let specs = [
        "open util/ordering[A]\nsig A { r: set A }\nrun { some r } for 3",
        "open util/ordering[A]\nsig A { r: set A }\ncheck { all a: A | a >> r in A } for 4",
        "open util/ordering[A]\nsig A {}\nrun { #A = 2 } for 3",
        "open util/ordering[A]\nsig A {}\nrun { #A = 3 } for 2",
        "open util/ordering[A] as oa\nopen util/ordering[B] as ob\nsig A {}\nsig B { m: one A }\nrun { all disj x, y: B | oa/lt[x.m, y.m] } for 3",
        "open util/ordering[A]\nsig A { r: lone A }\ncheck { all a: A | a.r != a or a = a } for 3",
    ];
    for s in specs {
        let m = load(s);
        for i in 0..m.commands.len() {
            let (a, b) = (
                solutions(&m, i, 1).0.pop().map(|o| o.kind),
                solutions(&plain(&m), i, 1).0.pop().map(|o| o.kind),
            );
            let sat = |k: &Option<OutcomeKind>| matches!(k, Some(OutcomeKind::Sat(_)));
            assert_eq!(sat(&a), sat(&b), "{s}");
        }
    }
}

/// 順序の性質（Alloy の util/ordering と同じ意味）。n = 1〜5 で反例がない。
#[test]
fn ordering_laws_hold() {
    let laws = [
        // 先頭からの推移閉包で全部に届く
        "some A implies A = first + (first >> ^next)",
        "some A implies A = last + (last >> ^prev)",
        "some A implies one first and one last",
        "no A implies no first and no last",
        // 先頭に前はなく、末尾に次はない
        "no (first >> prev) and no (last >> next)",
        // 先頭・末尾以外には、次も前もちょうど 1 つ
        "all a: A | a != last implies one (a >> next)",
        "all a: A | a != first implies one (a >> prev)",
        "prev = ~next",
        // 次の数
        "#next = minus[#A, 1] or no A",
        // lt は全順序
        "all a: A | not lt[a, a]",
        "all a, b: A | a = b or lt[a, b] or lt[b, a]",
        "all a, b: A | lt[a, b] implies not lt[b, a]",
        "all a, b, c: A | (lt[a, b] and lt[b, c]) implies lt[a, c]",
        "all a, b: A | lt[a, b] iff gt[b, a]",
        "all a, b: A | lte[a, b] iff (lt[a, b] or a = b)",
        "all a, b: A | gte[a, b] iff lte[b, a]",
        // lt は next の推移閉包
        "all a, b: A | lt[a, b] iff b in (a >> ^next)",
        "all a: A | nexts[a] = a >> ^next and prevs[a] = a >> ^prev",
        "all a: A | not (a in nexts[a]) and not (a in prevs[a])",
        "all a: A | a != last implies (a >> next) = min[nexts[a]]",
        "all a: A | a != first implies (a >> prev) = max[prevs[a]]",
        // 大小
        "all a, b: A | (larger[a, b] = a or larger[a, b] = b) and lte[smaller[a, b], larger[a, b]]",
        "all a, b: A | lte[a, b] implies (larger[a, b] = b and smaller[a, b] = a)",
        "some A implies (max[A] = last and min[A] = first)",
        "all a: A | min[a] = a and max[a] = a",
        "no max[none] and no min[none]",
        // first は最小
        "all a: A | lte[first, a] and lte[a, last]",
    ];
    let mut src = String::from("open util/ordering[A]\nsig A {}\n");
    for l in laws {
        src.push_str(&format!("check {{ {l} }} for 5\n"));
    }
    let m = load(&src);
    for (i, l) in laws.iter().enumerate() {
        let r = result_of(&m, "ordering.uso", &src, i);
        assert_eq!(r.status.as_str(), "ok", "{l}: {}", r.status.as_str());
    }
}

/// 各 n で、性質の反例がない（n ごとに別々のスコープ）。
#[test]
fn laws_hold_at_every_size() {
    for n in 0..=6 {
        let src = format!(
            "open util/ordering[A]\nsig A {{}}\n\
             check {{ some A implies A = first + (first >> ^next) }} for {n}\n\
             check {{ all a, b: A | a = b or lt[a, b] or lt[b, a] }} for {n}\n\
             check {{ all a: A | a != last implies one (a >> next) }} for {n}\n"
        );
        let m = load(&src);
        for i in 0..3 {
            let r = result_of(&m, "ordering.uso", &src, i);
            assert_eq!(r.status.as_str(), "ok", "n = {n} コマンド {i}");
        }
    }
}

/// 反例がちゃんと出る（性質が強すぎて何も見つからない、ということがない）。
#[test]
fn false_claims_are_refuted() {
    let src = "open util/ordering[A]\nsig A {}\n\
               check { some A implies lt[last, first] } for 3\n\
               check { all a: A | a = first } for 3\n\
               check { #A = 3 } for 3\n\
               run { lt[first, last] } for 3\n\
               run { #A = 3 and some a: A | a != first and a != last } for 3\n";
    let m = load(src);
    let want = ["violation", "violation", "ok", "sat", "sat"];
    for (i, w) in want.iter().enumerate() {
        let r = result_of(&m, "ordering.uso", src, i);
        assert_eq!(r.status.as_str(), *w, "コマンド {i}");
    }
}

/// `exactly`: 順序の sig のスコープは、書かなくても・小さく書いても・大きく書いても、ちょうどの数。
#[test]
fn ordered_sig_scope_is_exact() {
    let src = "open util/ordering[A]\nsig A {}\n\
               check { #A = 3 }\n\
               check { #A = 4 } for 4\n\
               check { #A = 2 } for 5 but 2 A\n\
               check { #A = 3 } for 3 but 1 A\n\
               run { #A = 1 } for 3\n";
    let m = load(src);
    let want = ["ok", "ok", "ok", "ok", "unsat"];
    for (i, w) in want.iter().enumerate() {
        let r = result_of(&m, "ordering.uso", src, i);
        // 4 つ目: `1 A` は A の数を 1 にする（ちょうど）ので、`#A = 3` は破れる
        let w = if i == 3 { "violation" } else { w };
        assert_eq!(r.status.as_str(), w, "コマンド {i}");
    }
}

/// enum の順序は宣言の順（Alloy と同じ）。`one sig` の子だけの sig も同じ。
#[test]
fn enum_order_is_declaration_order() {
    let src = "enum Color { Red, Green, Blue }\nopen util/ordering[Color]\n\
               check { first = Red and last = Blue } \n\
               check { (Red >> next) = Green and (Green >> next) = Blue }\n\
               check { lt[Red, Green] and lt[Green, Blue] and lt[Red, Blue] }\n\
               check { first = Blue }\n\
               run { first = Red }\n";
    let m = load(src);
    let want = ["ok", "ok", "ok", "violation", "sat"];
    for (i, w) in want.iter().enumerate() {
        let r = result_of(&m, "ordering.uso", src, i);
        assert_eq!(r.status.as_str(), *w, "enum コマンド {i}");
    }
    // 順序は 1 通りだけ（対称性の除去を切っても）
    assert_eq!(count(&plain(&m), 4), 1);

    let src = "open util/ordering[Time]\nabstract sig Time {}\n\
               one sig T1, T2, T3 extends Time {}\n\
               check { first = T1 and last = T3 and (T1 >> next) = T2 }\n";
    let m = load(src);
    let r = result_of(&m, "ordering.uso", src, 0);
    assert_eq!(r.status.as_str(), "ok");
}

/// 2 つの sig を別々に順序づける（別名で見分ける）。修飾なしの名前は曖昧なので断る。
#[test]
fn two_orderings_with_aliases() {
    let src = "open util/ordering[A] as oa\nopen util/ordering[B] as ob\n\
               sig A {}\nsig B {}\n\
               check { all a: A | a != oa/last implies oa/lt[a, a >> oa/next] }\n\
               check { all b: B | b != ob/last implies ob/lt[b, b >> ob/next] }\n\
               run { oa/lt[oa/first, oa/last] and ob/lt[ob/first, ob/last] } for 3\n\
               run { #A = 2 } for 3\n";
    let m = load(src);
    let want = ["ok", "ok", "sat", "unsat"];
    for (i, w) in want.iter().enumerate() {
        let r = result_of(&m, "ordering.uso", src, i);
        assert_eq!(r.status.as_str(), *w, "コマンド {i}");
    }
    // 順序は A と B で別々（対称性の除去を切ると 3! × 3!）
    let two = "open util/ordering[A] as oa\nopen util/ordering[B] as ob\nsig A {}\nsig B {}\nrun {} for 3\n";
    assert_eq!(count(&plain(&load(two)), 0), 36);
    // 別名なしだと、`first` はどちらの順序のものか決められない
    let bad = "open util/ordering[A]\nopen util/ordering[B]\nsig A {}\nsig B {}\n";
    let l = typeck::load("x.uso", bad);
    assert_eq!(
        l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["E0803"]
    );
    let bad = "open util/ordering[A] as oa\nopen util/ordering[B] as ob\nsig A {}\nsig B {}\ncheck { some first }\n";
    let l = typeck::load("x.uso", bad);
    assert_eq!(
        l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["E0809"]
    );
}
