//! 部分インスタンス（`inst`。Round 26。docs/spec/grammar.md の 20 章）のテスト。
//!
//! 1. **構文・型検査**: スコープへの付け方、診断（E0360〜E0364・E0303・E0306・E0316・E0317・E0390）
//! 2. **fact との差分**: `inst` で書いたものと、同じ境界を `one sig` と `invariant` で書いた仕様が、
//!    同じ解の集合・同じ SAT / UNSAT になること（対称性の除去を切って、すべての解を数える）。
//!    乱択（種つき）と手書きの両方
//! 3. **総当たり**: 小さな仕様で、回路の入力のすべての割り当てを調べ、回路の判定と評価器の判定が同じこと、
//!    境界を使わない同じ宇宙の問題から「境界を満たす解」を濾した集合と一致すること
//! 4. **対称性の除去**: 有効にしても、名前をつけた原子を動かさない原子の入れ替えの同型類が 1 つも落ちない
//! 5. **評価器の検算**: 境界を破る解は、評価器が拒む

use std::collections::BTreeSet;

use uso800_core::instance::Instance;
use uso800_core::model::*;
use uso800_core::run::{OutcomeKind, Solved, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load_ok(src: &str) -> Model {
    let l = typeck::load("inst.uso", src);
    assert!(!l.has_errors(), "{src}\n{:?}", l.diagnostics);
    l.model.unwrap()
}

fn codes(src: &str) -> Vec<&'static str> {
    let l = typeck::load("inst.uso", src);
    l.diagnostics.iter().map(|d| d.code).collect()
}

fn has_error(src: &str, code: &str) -> bool {
    let l = typeck::load("inst.uso", src);
    l.diagnostics.iter().any(|d| d.code == code && d.is_error())
}

fn plain(m: &Model) -> Model {
    let mut m = m.clone();
    m.options.symmetry = false;
    m
}

/// コマンド `i` のすべての解（最大 `max`）。返すのは（解、尽きたか）。
fn solutions(model: &Model, i: usize, max: usize) -> (Vec<Solved>, bool) {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let mut out = Vec::new();
    let mut unsat = false;
    let exhausted = p.solve_many(&mut b, max, |o| match o.kind {
        OutcomeKind::Sat(s) => out.push(*s),
        OutcomeKind::Unsat => unsat = true,
        k => panic!("解のはず: {k:?}"),
    });
    // 最初から UNSAT なら、解は尽きている（`solve_many` は決着の有無だけを返す）
    (out, exhausted || unsat)
}

fn status_sat(model: &Model, i: usize) -> bool {
    let p = prepare_command(model, i).unwrap();
    assert!(p.unsupported().is_none(), "{:?}", p.unsupported());
    let mut b = BatSatBackend::new();
    match p.solve(&mut b).kind {
        OutcomeKind::Sat(_) => true,
        OutcomeKind::Unsat => false,
        k => panic!("決着のはず: {k:?}"),
    }
}

// ---- 1. 構文・型検査 ----

const BASE: &str = "\
sig Item {}
sig Order { items: set Item, next: lone Order }
";

/// 乱択・差分に使う、フィールドが 3 つ（`buyer`・`items`・`next`）ある土台。
const BASE_B: &str = "\
sig Item { buyer: lone Order }
sig Order { items: set Item, next: lone Order }
";

#[test]
fn parses_all_scope_forms() {
    for sc in [
        "for inst S",
        "for 3 but inst S",
        "for 3, inst S",
        "for 3 Order, inst S",
        "for 3 Order, 2 Item, inst S",
        "for 2 but 4 bits, inst S",
        "for exactly 2 Order, inst S",
    ] {
        let src = format!("{BASE}inst S {{ Order ni `o1 }}\nrun {{}} {sc}\n");
        let l = typeck::load("inst.uso", &src);
        assert!(!l.has_errors(), "{sc}: {:?}", l.diagnostics);
        let m = l.model.unwrap();
        assert_eq!(m.commands[0].scope.inst, Some(0), "{sc}");
    }
}

#[test]
fn inst_declaration_right_after_a_command_with_a_scope() {
    // `for 3` や `for 3 Order` の直後に、次の宣言の `inst 名前 {` が来ても、sig 名として読まない
    for tail in [
        "for 3",
        "for 3 but 2 Order",
        "for 3 Order",
        "for 2, 3 steps",
        "for inst S",
    ] {
        let src = format!(
            "{BASE}inst S {{ Order ni `o1 }}\nrun {{}} {tail}\ninst T {{ Order ni `o2 }}\nrun {{}} for 2, inst T\n"
        );
        let l = typeck::load("inst.uso", &src);
        assert!(!l.has_errors(), "{tail}: {:?}", l.diagnostics);
        let m = l.model.unwrap();
        assert_eq!(m.insts.len(), 2, "{tail}");
        assert_eq!(m.commands[1].scope.inst, Some(1), "{tail}");
    }
    // 先に使って、あとで宣言してもよい
    let src = format!("{BASE}run {{}} for inst S\ninst S {{ Order ni `o1 }}\n");
    assert!(!typeck::load("inst.uso", &src).has_errors());
}

#[test]
fn inst_is_not_a_reserved_word() {
    // 名前・述語・sig の名前に `inst` を使える。数のあとの `inst` は sig 名のまま
    let src = "sig inst {}\npred inst2 { some inst }\nrun inst2 for 2 inst\n";
    let m = load_ok(src);
    assert_eq!(m.commands[0].scope.inst, None);
    assert_eq!(m.commands[0].scope.per_sig.len(), 1);
}

#[test]
fn duplicate_inst_names_and_two_insts_in_a_scope() {
    let two = format!("{BASE}inst S {{ }}\ninst S {{ }}\nrun {{}}\n");
    assert!(has_error(&two, "E0306"));
    let both = format!("{BASE}inst S {{ }}\ninst T {{ }}\nrun {{}} for 2, inst S, inst T\n");
    assert!(
        typeck::load("x.uso", &both).has_errors(),
        "inst は 1 つだけ（構文エラー）"
    );
}

#[test]
fn unknown_inst_name_suggests_the_close_one() {
    let src = format!("{BASE}inst Small {{ Order ni `o1 }}\nrun {{}} for inst Smal\n");
    let l = typeck::load("x.uso", &src);
    let d = l
        .diagnostics
        .iter()
        .find(|d| d.code == "E0303")
        .expect("E0303");
    assert!(d.message.contains("Small"), "{}", d.message);
}

#[test]
fn bad_targets_and_values() {
    // 知らない名前・項数・原子の所属・原子でない値
    assert!(has_error(
        &format!("{BASE}inst S {{ Orde ni `o1 }}\nrun {{}} for inst S\n"),
        "E0303"
    ));
    assert!(has_error(
        &format!("{BASE}inst S {{ items = `o1 }}\nrun {{}} for inst S\n"),
        "E0304"
    ));
    assert!(has_error(
        &format!("{BASE}inst S {{ items = `o1 -> `o1 }}\nrun {{}} for inst S\n"),
        "E0316"
    ));
    assert!(has_error(
        "sig A { f: set univ }\ninst S { f in `a -> `b }\nrun {} for inst S\n",
        "E0317"
    ));
    assert!(has_error(
        &format!("{BASE}inst S {{ Order = Order }}\nrun {{}} for inst S\n"),
        "E0314"
    ));
}

#[test]
fn duplicate_and_mixed_operators() {
    let s = |body: &str| format!("{BASE}inst S {{ {body} }}\nrun {{}} for inst S\n");
    assert!(has_error(&s("Order = `o1\n Order = `o2"), "E0360"));
    assert!(has_error(&s("Order = `o1\n Order in `o1"), "E0360"));
    assert!(has_error(&s("Order in `o1\n Order = `o1"), "E0360"));
    assert!(has_error(&s("Order in `o1\n Order in `o1 + `o2"), "E0360"));
    // `in` と `ni` は 1 つずつ書ける
    assert!(!has_error(&s("Order in `o1 + `o2\n Order ni `o1"), "E0360"));
}

#[test]
fn one_sig_and_enum_cannot_be_bounded() {
    let src = "enum Status { A, B }\none sig Admin {}\nsig O { st: one Status }\n\
               inst S { Admin = `x }\nrun {} for inst S\n";
    assert!(has_error(src, "E0360"));
    let src = "enum Status { A, B }\nsig O { st: one Status }\n\
               inst S { Status = `x }\nrun {} for inst S\n";
    assert!(has_error(src, "E0360") || has_error(src, "E0316"));
}

#[test]
fn var_things_and_seq_fields() {
    // `var` な sig・持ち主が `var` な sig のフィールド・列のフィールドは固定できない
    let src = "var sig P { f: set P }\ninst S { P = `p1 }\nrun {} for inst S\n";
    assert!(has_error(src, "E0363"));
    let src = "var sig P { f: set P }\ninst S { f in `p1 -> `p1 }\nrun {} for inst S\n";
    assert!(has_error(src, "E0363"));
    let src = "sig A {}\nsig B { s: seq A }\ninst S { s in none }\nrun {} for inst S\n";
    assert!(has_error(src, "E0363"), "{:?}", codes(src));
    // `var` なフィールドで、持ち主・型が `var` でないものは状態 0 だけを固定できる
    let src = "sig P { var f: set P }\ninst S { f = `p1 -> `p1 }\nrun {} for inst S\n";
    assert!(!has_error(src, "E0363"), "{:?}", codes(src));
}

#[test]
fn contradictions_inside_an_inst() {
    let tree = "abstract sig P {}\nsig U extends P {}\nsig G extends P {}\n";
    // 兄弟（重ならない）に同じ原子
    let src = format!("{tree}inst S {{ U ni `a\n G ni `a }}\nrun {{}} for inst S\n");
    assert!(has_error(&src, "E0362"));
    // 下界が上界の外
    let src = format!("{tree}inst S {{ U ni `a + `b\n U in `a }}\nrun {{}} for inst S\n");
    assert!(has_error(&src, "E0362"));
    // 子の原子は親の上界の中になければならない
    let src = format!("{tree}inst S {{ P in `a\n U ni `b }}\nrun {{}} for inst S\n");
    assert!(has_error(&src, "E0362"));
    // `one sig` の原子が親の上界にない
    let src = "sig P {}\none sig K extends P {}\ninst S { P = `a }\nrun {} for inst S\n";
    assert!(has_error(src, "E0362"));
    // フィールドの下界が上界の外
    let src =
        format!("{BASE}inst S {{ items = `o -> `i\n items in `o -> `j }}\nrun {{}} for inst S\n");
    assert!(has_error(&src, "E0360"));
    let src =
        format!("{BASE}inst S {{ items ni `o -> `i\n items in `o -> `j }}\nrun {{}} for inst S\n");
    assert!(has_error(&src, "E0362"));
    // `lone sig` に 2 つ
    let src = "lone sig L {}\ninst S { L = `a + `b }\nrun {} for inst S\n";
    assert!(has_error(src, "E0362"));
    // 上界にしか出てこなくても、`lone sig` の階層に名前をつけた原子は 1 つまで
    let src = "lone sig L {}\ninst S { L in `a + `b }\nrun {} for inst S\n";
    assert!(has_error(src, "E0362"));
    // `one sig` の階層に、名前をつけた原子は足せない（`one sig` の原子はその名前で書く）
    let src = "one sig K { f: set K }\ninst S { f ni `a -> `a }\nrun {} for inst S\n";
    assert!(has_error(src, "E0360"), "{:?}", codes(src));
}

#[test]
fn scope_conflicts_are_reported_with_the_scope() {
    // 2 つの原子を名指しているのに `1 Order`
    let src = format!("{BASE}inst S {{ Order = `a + `b }}\nrun {{}} for 1 Order, inst S\n");
    assert!(has_error(&src, "E0361"));
    // `exactly 3` と 2 つに決める
    let src = format!("{BASE}inst S {{ Order = `a + `b }}\nrun {{}} for exactly 3 Order, inst S\n");
    assert!(has_error(&src, "E0361"));
    // `for N` だけなら inst が勝つ（広げる・絞る）
    let src = format!("{BASE}inst S {{ Order = `a + `b }}\nrun {{}} for 1, inst S\n");
    assert!(!has_error(&src, "E0361"), "{:?}", codes(&src));
    let src = format!("{BASE}inst S {{ Order ni `a + `b + `c + `d }}\nrun {{}} for 3, inst S\n");
    assert!(!has_error(&src, "E0361"));
    // 数を書いて足りない
    let src = format!("{BASE}inst S {{ Order ni `a + `b + `c }}\nrun {{}} for 2 Order, inst S\n");
    assert!(has_error(&src, "E0361"));
}

#[test]
fn unsupported_commands() {
    let spec = "sig A { var f: set A }\nassert P { always f in f }\ninst S { A ni `a }\n";
    assert!(has_error(
        &format!("{spec}check inductive P for 2, inst S\n"),
        "E0364"
    ));
    assert!(has_error(
        &format!("{spec}check P for 2, unbounded steps, inst S\n"),
        "E0364"
    ));
    // 普通の check・run・check deadlock は書ける
    assert!(
        !typeck::load("x.uso", &format!("{spec}check P for 2, 3 steps, inst S\n")).has_errors()
    );
}

#[test]
fn unbounded_and_inductive_are_refused_even_when_set_after_typeck() {
    // 型検査が見逃す経路（`--unbounded` や、スコープの上書き）でも、実行の段階で断る（任意の状態から始める検査に、状態 0 の境界は合わない）
    let src = "sig A { var f: set A }\nassert P { always f in f }\n\
               inst S { A ni `a }\ncheck P for 2, 4 steps, inst S\n";
    let m = load_ok(src);
    assert!(!uso800_core::run::unbounded_blockers(&m, 0).is_empty());
    let mut u = m.clone();
    u.commands[0].scope.unbounded_steps = true;
    let p = prepare_command(&u, 0).unwrap();
    assert!(p.unsupported().is_some());
    // 同じ命令で inst を外せば、無界の検査に進める
    let mut n = m.clone();
    n.commands[0].scope.inst = None;
    assert!(uso800_core::run::unbounded_blockers(&n, 0).is_empty());
}

#[test]
fn inst_works_with_one_root_subset_sigs() {
    // 2026-12-02（Round 31）: 根が 1 つの部分集合 sig の specs でも inst が使える
    let src = "sig A {}\nsig B in A {}\nsig C { r: set A }\n\
               inst S { A = `a1 + `a2 + `a3  B = `a1  r = `c1 -> `a2 }\n\
               run { some B } for 3 but inst S\n";
    let m = load_ok(src);
    let (sols, _) = solutions(&m, 0, 4);
    assert!(!sols.is_empty());
    let b = m.sigs.iter().position(|x| x.name == "B").unwrap();
    for s in &sols {
        // `B = `a1`: ちょうど 1 つ
        assert_eq!(s.instance.sig_members[b].iter().filter(|&&x| x).count(), 1);
    }
}

#[test]
fn subset_sig_upper_bound_restricts_the_subset() {
    // `B in `a2`（上界）: B が空でなければ a2 だけ。`check { no B }` は反例（B = {a2}）を持つ
    let src = "sig A {}\nsig B in A {}\ninst S { A in `a1 + `a2  B in `a2 }\n\
               check { all b: B | b not in A } for 3 but inst S\n";
    let m = load_ok(src);
    assert!(status_sat(&m, 0));
}

#[test]
fn subset_sig_lower_bound_must_fit_the_parent_upper_bound() {
    let src = "sig A {}\nsig B in A {}\ninst S { A in `a1  B ni `a2 }\nrun {} for inst S\n";
    assert!(has_error(src, "E0362"));
}

#[test]
fn one_sig_in_a_parent_can_be_bounded_by_inst() {
    // `one sig O in A` は専用の原子を持たない（A の原子のうちの 1 つ）。inst で A の原子を決め、O をその 1 つにできる
    let src = "sig A {}\none sig O in A {}\ninst I { A = `a1 + `a2  O = `a2 }\n\
               run { some A } for 3 but inst I\n";
    let m = load_ok(src);
    let (sols, _) = solutions(&m, 0, 4);
    assert_eq!(sols.len(), 1);
    // `one sig` の O を名前で書く（`A = O + `a1`）ことは、まだできない（専用の原子がない）
    assert!(has_error(
        "sig A {}\none sig O in A {}\ninst I { A = O }\nrun {} for inst I\n",
        "E0314"
    ));
}

#[test]
fn subset_sig_over_several_roots_is_still_refused() {
    let src = "sig A {}\nsig D {}\nsig M in A + D {}\ninst S { M = `m1 }\nrun {} for inst S\n";
    assert!(has_error(src, "E0390"));
    // `example` は、部分集合 sig のある仕様では、まだ使えない
    let ex = "sig A {}\nsig B in A {}\nexample E is { some A } for { A = `a1 }\n";
    let l = typeck::load("inst.uso", ex);
    assert!(
        l.diagnostics.iter().any(|d| d.code == "E0390") || l.has_errors(),
        "{:?}",
        l.diagnostics
    );
}

// ---- 2. fact との差分 ----

#[derive(Clone, Debug)]
struct Bound {
    target: &'static str,
    op: &'static str,
    tuples: Vec<Vec<&'static str>>,
}

#[derive(Clone, Debug)]
struct Case {
    bounds: Vec<Bound>,
}

fn atom_root(name: &str) -> &'static str {
    if name.starts_with('o') {
        "Order"
    } else {
        "Item"
    }
}

impl Case {
    /// 名前をつけた原子（初めて出てきた順）。
    fn atoms(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = Vec::new();
        for b in &self.bounds {
            for t in &b.tuples {
                for a in t {
                    if !v.contains(a) {
                        v.push(a);
                    }
                }
            }
        }
        v
    }

    fn set_text(b: &Bound, f: impl Fn(&str) -> String) -> String {
        if b.tuples.is_empty() {
            // 空の組の集合（フィールドは 2 項）
            let arity = if b.target.starts_with(char::is_uppercase) {
                1
            } else {
                2
            };
            return vec!["none"; arity].join(" -> ");
        }
        b.tuples
            .iter()
            .map(|t| t.iter().map(|a| f(a)).collect::<Vec<_>>().join(" -> "))
            .collect::<Vec<_>>()
            .join(" + ")
    }

    fn inst_text(&self) -> String {
        let mut s = String::from("inst T {\n");
        for b in &self.bounds {
            let v = Case::set_text(b, |a| format!("`{a}"));
            s.push_str(&format!("  {} {} {}\n", b.target, b.op, v));
        }
        s.push_str("}\n");
        s
    }

    /// 同じ境界を、`one sig` と `invariant` で書いたもの。
    fn oracle_decls(&self) -> String {
        let mut s = String::new();
        for a in self.atoms() {
            s.push_str(&format!("one sig X_{a} extends {} {{}}\n", atom_root(a)));
        }
        s.push_str("invariant {\n");
        for b in &self.bounds {
            let v = Case::set_text(b, |a| format!("X_{a}"));
            let line = match b.op {
                "=" => format!("{} = {v}", b.target),
                "in" => format!("{} in {v}", b.target),
                _ => format!("{v} in {}", b.target),
            };
            s.push_str(&format!("  {line}\n"));
        }
        s.push_str("}\n");
        s
    }

    /// 根の sig の置き場の大きさ（inst の規則を、ここで独立に計算したもの）。
    fn expected_pool(&self, root: &str, default: usize) -> usize {
        let named = self.atoms().iter().filter(|a| atom_root(a) == root).count();
        let hi = self
            .bounds
            .iter()
            .find(|b| b.target == root && (b.op == "=" || b.op == "in"));
        match hi {
            Some(b) => {
                let mut set: BTreeSet<&str> = BTreeSet::new();
                for t in &b.tuples {
                    set.insert(t[0]);
                }
                set.len()
            }
            None => default.max(named),
        }
    }

    /// 名前をつけた原子がすべて、その sig の下界に入っているか（`=`・`ni`）。
    /// `one sig` は必ず存在する原子なので、差分の oracle（`one sig`）が表せるのは、存在が決まっている原子だけ。
    fn all_atoms_exist(&self) -> bool {
        self.atoms().iter().all(|a| {
            self.bounds.iter().any(|b| {
                b.target == atom_root(a)
                    && (b.op == "=" || b.op == "ni")
                    && b.tuples.iter().any(|t| t[0] == *a)
            })
        })
    }

    /// 存在が決まっていない原子に、`ni` の行を足したもの（oracle と比べられる形）。
    fn with_existing(mut self) -> Case {
        for a in self.atoms() {
            let guaranteed = self.bounds.iter().any(|b| {
                b.target == atom_root(a)
                    && (b.op == "=" || b.op == "ni")
                    && b.tuples.iter().any(|t| t[0] == a)
            });
            if !guaranteed {
                self.bounds.push(Bound {
                    target: atom_root(a),
                    op: "ni",
                    tuples: vec![vec![a]],
                });
            }
        }
        self
    }

    /// 上界を書いた sig に入らない原子（存在しえない原子）があるか。
    fn has_ghost(&self) -> bool {
        for a in self.atoms() {
            let root = atom_root(a);
            if let Some(b) = self
                .bounds
                .iter()
                .find(|b| b.target == root && (b.op == "=" || b.op == "in"))
                && !b.tuples.iter().any(|t| t[0] == a)
            {
                return true;
            }
        }
        false
    }
}

/// 解のうち、元の仕様の sig・フィールドの部分だけの形。
fn proj(s: &Solved, nsig: usize, nfield: usize) -> String {
    let i: &Instance = &s.instance;
    format!("{:?}|{:?}", &i.sig_members[..nsig], &i.fields[..nfield])
}

/// `inst` と oracle の 1 組を比べる。返すのは解の数（SAT なら 1 以上）。
fn compare(case: &Case, default: usize, extra_goal: &str) -> Option<usize> {
    let inst_src = format!(
        "{BASE_B}{}run {{ {extra_goal} }} for {default}, inst T\n",
        case.inst_text()
    );
    let l = typeck::load("inst.uso", &inst_src);
    if l.has_errors() {
        return None; // 矛盾した境界（診断は別のテストで見る）
    }
    if case.has_ghost() || !case.all_atoms_exist() {
        return None;
    }
    let m = plain(&l.model.unwrap());
    let p = prepare_command(&m, 0).unwrap();
    let pools = {
        let b = p.bounds().expect("境界");
        let sig_idx = |n: &str| m.sigs.iter().position(|s| s.name == n).unwrap();
        (
            b.universe.pool[sig_idx("Order")].1,
            b.universe.pool[sig_idx("Item")].1,
        )
    };
    // 置き場の大きさを、独立に計算した値と照らす
    assert_eq!(
        pools.0,
        case.expected_pool("Order", default),
        "Order の置き場: {case:?}"
    );
    assert_eq!(
        pools.1,
        case.expected_pool("Item", default),
        "Item の置き場: {case:?}"
    );
    let oracle_src = format!(
        "{BASE_B}{}run {{ {extra_goal} }} for {} Order, {} Item\n",
        case.oracle_decls(),
        pools.0,
        pools.1
    );
    let lo = typeck::load("oracle.uso", &oracle_src);
    assert!(!lo.has_errors(), "{oracle_src}\n{:?}", lo.diagnostics);
    let o = plain(&lo.model.unwrap());
    let (mine, ex1) = solutions(&m, 0, 6000);
    let (theirs, ex2) = solutions(&o, 0, 6000);
    if !(ex1 && ex2) {
        return None; // 解が多すぎる（数え切れない）
    }
    let (nsig, nfield) = (2, 3);
    let a: BTreeSet<String> = mine.iter().map(|s| proj(s, nsig, nfield)).collect();
    let b: BTreeSet<String> = theirs.iter().map(|s| proj(s, nsig, nfield)).collect();
    assert_eq!(a.len(), mine.len(), "inst の解に重複: {case:?}");
    assert_eq!(a, b, "解の集合が違う\n{inst_src}\n{oracle_src}");
    // SAT / UNSAT も同じ
    assert_eq!(status_sat(&m, 0), status_sat(&o, 0));
    Some(mine.len())
}

fn b(target: &'static str, op: &'static str, tuples: &[&[&'static str]]) -> Bound {
    Bound {
        target,
        op,
        tuples: tuples.iter().map(|t| t.to_vec()).collect(),
    }
}

#[test]
fn hand_written_cases_match_the_fact_oracle() {
    let cases = vec![
        // 完全に決める
        Case {
            bounds: vec![
                b("Order", "=", &[&["o1"], &["o2"]]),
                b("Item", "=", &[&["i1"]]),
                b("items", "=", &[&["o1", "i1"], &["o2", "i1"]]),
                b("next", "=", &[&["o1", "o2"]]),
                b("buyer", "=", &[]),
            ],
        },
        // 上界だけ
        Case {
            bounds: vec![
                b("Order", "in", &[&["o1"], &["o2"]]),
                b("items", "in", &[&["o1", "i1"]]),
                b("Item", "ni", &[&["i1"]]),
            ],
        },
        // 下界だけ（原子は置き場の自由な原子と混ざる）
        Case {
            bounds: vec![
                b("Order", "ni", &[&["o1"]]),
                b("next", "ni", &[&["o1", "o1"]]),
            ],
        },
        // 3 つ名指す（既定のスコープ 2 を inst が広げる）
        Case {
            bounds: vec![b("Order", "ni", &[&["o1"], &["o2"], &["o3"]])],
        },
        // 上界と下界
        Case {
            bounds: vec![
                b("Order", "in", &[&["o1"], &["o2"]]),
                b("Order", "ni", &[&["o1"]]),
                b("next", "in", &[&["o1", "o2"], &["o2", "o1"]]),
                b("next", "ni", &[&["o2", "o1"]]),
            ],
        },
        // フィールドだけ（原子は名前だけ）
        Case {
            bounds: vec![b("buyer", "=", &[&["i1", "o1"]])],
        },
        // 空に決める
        Case {
            bounds: vec![b("Item", "=", &[]), b("Order", "ni", &[&["o1"]])],
        },
        // 上界が空
        Case {
            bounds: vec![b("items", "in", &[]), b("Order", "ni", &[&["o1"], &["o2"]])],
        },
    ];
    let mut counted = 0;
    for c in cases {
        let c = &c.with_existing();
        for goal in ["", "some items", "some next and no buyer"] {
            if let Some(n) = compare(c, 2, goal) {
                counted += n;
            }
        }
    }
    assert!(counted > 100, "解を数えたケースが少なすぎます: {counted}");
}

/// 種つきの乱数。
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.below(den) < num
    }
}

fn random_case(r: &mut Rng) -> Case {
    const ORDERS: [&str; 3] = ["o1", "o2", "o3"];
    const ITEMS: [&str; 2] = ["i1", "i2"];
    let pick = |r: &mut Rng, pool: &[&'static str]| -> Vec<&'static str> {
        pool.iter().copied().filter(|_| r.chance(1, 2)).collect()
    };
    let mut bounds = Vec::new();
    // sig の境界
    for (target, pool) in [("Order", &ORDERS[..]), ("Item", &ITEMS[..])] {
        if r.chance(1, 2) {
            let set = pick(r, pool);
            let op = ["=", "in", "ni"][r.below(3)];
            bounds.push(Bound {
                target,
                op,
                tuples: set.iter().map(|a| vec![*a]).collect(),
            });
            // `in` には `ni` を足すこともある
            if op == "in" && r.chance(1, 3) && !set.is_empty() {
                bounds.push(Bound {
                    target,
                    op: "ni",
                    tuples: vec![vec![set[r.below(set.len())]]],
                });
            }
        }
    }
    // フィールドの境界
    let fields: [(&'static str, &[&'static str], &[&'static str]); 3] = [
        ("items", &ORDERS, &ITEMS),
        ("next", &ORDERS, &ORDERS),
        ("buyer", &ITEMS, &ORDERS),
    ];
    for (name, left, right) in fields {
        if r.chance(1, 2) {
            let mut tuples = Vec::new();
            for l in left {
                for rr in right {
                    if r.chance(1, 3) {
                        tuples.push(vec![*l, *rr]);
                    }
                }
            }
            let op = ["=", "in", "ni"][r.below(3)];
            bounds.push(Bound {
                target: name,
                op,
                tuples,
            });
            if op == "in" && r.chance(1, 3) {
                let t = vec![left[r.below(left.len())], right[r.below(right.len())]];
                bounds.push(Bound {
                    target: name,
                    op: "ni",
                    tuples: vec![t],
                });
            }
        }
    }
    Case { bounds }
}

#[test]
fn random_cases_match_the_fact_oracle() {
    let mut r = Rng(0x5eed_2026);
    let (mut compared, mut sat, mut unsat) = (0, 0, 0);
    for _ in 0..250 {
        let c = random_case(&mut r).with_existing();
        for goal in ["", "some next", "no next", "no items and some buyer"] {
            if let Some(n) = compare(&c, 2, goal) {
                compared += 1;
                if n > 0 {
                    sat += 1;
                } else {
                    unsat += 1;
                }
            }
        }
    }
    assert!(compared >= 60, "比べられたケースが少なすぎます: {compared}");
    assert!(sat >= 20, "SAT のケースが少なすぎます: {sat}");
    assert!(unsat >= 5, "UNSAT のケースが少なすぎます: {unsat}");
}

// ---- 3. 総当たり ----

fn brute(inst_src: &str, max_inputs: usize) -> (usize, usize) {
    let l = typeck::load("inst.uso", inst_src);
    assert!(!l.has_errors(), "{inst_src}\n{:?}", l.diagnostics);
    let model = plain(&l.model.unwrap());
    let p = prepare_command(&model, 0).unwrap();
    assert!(p.unsupported().is_none());
    let n = p.num_inputs();
    assert!(n <= max_inputs, "入力が {n} 個で多すぎます");
    // 境界を使わない、同じ宇宙の問題（スコープを inst 抜きの調整後のものにする）
    let idx = model.commands[0].scope.inst.expect("inst つきのコマンド");
    let mut plain_model = model.clone();
    let adjusted = uso800_core::inst::adjust_scope(&model, &model.commands[0].scope, idx).unwrap();
    plain_model.commands[0].scope = ScopeSpec {
        inst: None,
        ..adjusted
    };
    let q = prepare_command(&plain_model, 0).unwrap();
    assert_eq!(
        q.bounds().unwrap().universe,
        p.bounds().unwrap().universe,
        "宇宙がずれています"
    );
    let plan = p.bounds().unwrap().inst.clone().expect("境界");
    // inst の問題: すべての割り当てで、回路の判定 = 評価器の判定（評価器は境界も確かめる）
    let mut mine: BTreeSet<String> = BTreeSet::new();
    let mut assign = vec![false; n];
    for mask in 0u64..(1u64 << n) {
        for (k, a) in assign.iter_mut().enumerate() {
            *a = (mask >> k) & 1 == 1;
        }
        let (root, inst, sk) = p.eval_under(&assign).unwrap();
        let v = p.verify(&inst, &sk).unwrap();
        assert_eq!(
            root, v.ok,
            "割り当て {mask:#b}: 回路 {root} 評価器 {}",
            v.reason
        );
        if root {
            mine.insert(format!("{:?}{:?}", inst.sig_members, inst.fields));
        }
    }
    // 境界なしの問題の解のうち、境界を（ここで書いた独立の判定で）満たすもの
    let nq = q.num_inputs();
    assert!(nq <= 22, "境界なしの入力が {nq} 個で多すぎます");
    let mut theirs: BTreeSet<String> = BTreeSet::new();
    let mut assign = vec![false; nq];
    for mask in 0u64..(1u64 << nq) {
        for (k, a) in assign.iter_mut().enumerate() {
            *a = (mask >> k) & 1 == 1;
        }
        let (root, inst, _) = q.eval_under(&assign).unwrap();
        if !root {
            continue;
        }
        let mut ok = true;
        for (i, s) in model.sigs.iter().enumerate() {
            let _ = s;
            let got: BTreeSet<usize> = inst.members(SigId(i as u32)).into_iter().collect();
            ok &= plan.sig_lo[i].is_subset(&got);
            if let Some(h) = &plan.sig_hi[i] {
                ok &= got.is_subset(h);
            }
        }
        for i in 0..model.fields.len() {
            let got: BTreeSet<Vec<usize>> = inst.fields[i].iter().cloned().collect();
            ok &= plan.field_lo[i].is_subset(&got);
            if let Some(h) = &plan.field_hi[i] {
                ok &= got.is_subset(h);
            }
        }
        if ok {
            theirs.insert(format!("{:?}{:?}", inst.sig_members, inst.fields));
        }
    }
    assert_eq!(mine, theirs, "解の集合が違う\n{inst_src}");
    (mine.len(), n)
}

#[test]
fn brute_force_circuit_evaluator_and_filter_agree() {
    let src = |inst: &str, goal: &str| {
        format!(
            "sig Item {{}}\nsig Order {{ items: set Item, next: lone Order }}\n{inst}\nrun {{ {goal} }} for 2 Order, 2 Item, inst T\n"
        )
    };
    let cases = [
        "inst T { Order = `o1 + `o2\n Item ni `i1 }",
        "inst T { Order in `o1 + `o2\n items ni `o1 -> `i1 }",
        "inst T { next = `o1 -> `o2\n Order ni `o1 + `o2 }",
        "inst T { Item = `i1 + `i2\n items in `o1 -> `i1 + `o1 -> `i2 }",
        "inst T { Order ni `o1\n next in `o1 -> `o1 }",
    ];
    let mut total = 0;
    for c in cases {
        for goal in ["", "some items"] {
            let (count, _) = brute(&src(c, goal), 16);
            total += count;
        }
    }
    assert!(total > 50, "{total}");
}

#[test]
fn fixed_tuples_cost_no_sat_variables() {
    // 完全に決めた境界は、入力（SAT の変数のもと）を 1 つも使わない
    let src = "\
sig Item {}
sig Order { items: set Item, next: lone Order }
inst T {
  Order = `o1 + `o2 + `o3
  Item = `i1 + `i2
  items = `o1 -> `i1 + `o2 -> `i2
  next = `o1 -> `o2 + `o2 -> `o3
}
run { some items } for 5, inst T
";
    let m = load_ok(src);
    let p = prepare_command(&m, 0).unwrap();
    assert_eq!(p.num_inputs(), 0, "入力が残っています");
    // 同じ命令を fact（invariant）で書いた版は、入力が多い
    let m2 = load_ok(
        "sig Item {}\nsig Order { items: set Item, next: lone Order }\nrun { some items } for 3 Order, 2 Item\n",
    );
    let p2 = prepare_command(&m2, 0).unwrap();
    assert!(p2.num_inputs() > 5);
    // 上界だけなら、上界の外のセルは変数にならない
    let src = "\
sig Item {}
sig Order { items: set Item }
inst T { Order = `o1 + `o2\n Item = `i1\n items in `o1 -> `i1 }
run {} for inst T
";
    let m3 = load_ok(src);
    let p3 = prepare_command(&m3, 0).unwrap();
    assert_eq!(p3.num_inputs(), 1, "自由なセルは (o1, i1) の 1 つだけ");
}

// ---- 4. 対称性の除去 ----

fn permutations(items: &[usize]) -> Vec<Vec<usize>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut out = Vec::new();
    for i in 0..items.len() {
        let mut rest = items.to_vec();
        let x = rest.remove(i);
        for mut p in permutations(&rest) {
            p.insert(0, x);
            out.push(p);
        }
    }
    out
}

fn shape_under(i: &Instance, perm: &[usize]) -> String {
    let mut sigs: Vec<Vec<usize>> = Vec::new();
    for row in &i.sig_members {
        let mut v: Vec<usize> = row
            .iter()
            .enumerate()
            .filter(|&(_, &b)| b)
            .map(|(a, _)| perm[a])
            .collect();
        v.sort();
        sigs.push(v);
    }
    let fields: Vec<BTreeSet<Vec<usize>>> = i
        .fields
        .iter()
        .map(|f| {
            f.iter()
                .map(|t| t.iter().map(|&a| perm[a]).collect())
                .collect()
        })
        .collect();
    format!("{sigs:?}{fields:?}")
}

/// 名前をつけていない原子だけを（置き場ごとに）入れ替える置換のすべて。
fn free_perms(m: &Model) -> Vec<Vec<usize>> {
    let p = prepare_command(m, 0).unwrap();
    let b = p.bounds().unwrap();
    let plan = b.inst.clone().expect("境界");
    let mut acc: Vec<Vec<usize>> = vec![(0..b.universe.n).collect()];
    for (i, sg) in m.sigs.iter().enumerate() {
        if !sg.is_root() {
            continue;
        }
        let (start, size) = b.universe.pool[i];
        let free: Vec<usize> = (start..start + size)
            .filter(|a| b.universe.dedicated_to[*a].is_none() && !plan.named.contains(a))
            .collect();
        let mut next = Vec::new();
        for base in &acc {
            for q in permutations(&free) {
                let mut x = base.clone();
                for (k, &a) in free.iter().enumerate() {
                    x[a] = q[k];
                }
                next.push(x);
            }
        }
        acc = next;
    }
    acc
}

fn classes(m: &Model, perms: &[Vec<usize>], sols: &[Solved]) -> BTreeSet<String> {
    let _ = m;
    sols.iter()
        .map(|s| {
            perms
                .iter()
                .map(|p| shape_under(&s.instance, p))
                .min()
                .unwrap()
        })
        .collect()
}

#[test]
fn symmetry_breaking_keeps_every_class_of_unnamed_atoms() {
    let mut r = Rng(0xfeed_beef);
    let (mut checked, mut reduced) = (0, 0);
    for _ in 0..400 {
        let c = random_case(&mut r);
        if c.has_ghost() {
            continue;
        }
        let src = format!(
            "{BASE_B}{}run {{ some next }} for 3 Order, 2 Item, inst T\n",
            c.inst_text()
        );
        let l = typeck::load("inst.uso", &src);
        if l.has_errors() {
            continue;
        }
        let m = l.model.unwrap();
        let (off, on) = (plain(&m), m.clone());
        let (a, ex_a) = solutions(&off, 0, 2500);
        let (bb, ex_b) = solutions(&on, 0, 2500);
        if !(ex_a && ex_b) {
            continue;
        }
        // 有効のときの解は、無効のときの解の部分集合
        let sa: BTreeSet<String> = a
            .iter()
            .map(|s| shape_under(&s.instance, &(0..s.instance.n).collect::<Vec<_>>()))
            .collect();
        let sb: BTreeSet<String> = bb
            .iter()
            .map(|s| shape_under(&s.instance, &(0..s.instance.n).collect::<Vec<_>>()))
            .collect();
        assert!(
            sb.is_subset(&sa),
            "有効のとき、無効にない解が出ました\n{src}"
        );
        // 名前をつけていない原子の入れ替えで移りあう解を同じ類にして、類の集まりが同じ（無効のほうが解は多いので、
        // 有効の類が無効の類に含まれ、かつ 1 つも落ちないこと）
        let perms = free_perms(&off);
        assert_eq!(
            classes(&off, &perms, &a),
            classes(&on, &perms, &bb),
            "同型類が違う\n{src}"
        );
        assert_eq!(a.is_empty(), bb.is_empty());
        checked += 1;
        reduced += usize::from(sb.len() < sa.len());
        if checked >= 24 {
            break;
        }
    }
    assert!(checked >= 24, "確かめたケースが少なすぎます: {checked}");
    assert!(
        reduced >= 4,
        "対称性の除去が効いたケースが少なすぎます: {reduced}"
    );
}

#[test]
fn named_atoms_are_never_moved_by_symmetry_breaking() {
    // 名前をつけた原子の入れ替えを許すと、境界を破る解だけが残って UNSAT になる（古い失敗の型）。
    // `o2` だけが `i1` を持つと決めた境界で、有効でも解がある
    let src = "\
sig Item {}
sig Order { items: set Item }
inst T { Order = `o1 + `o2 + `o3\n Item = `i1\n items = `o2 -> `i1 }
run {} for inst T
";
    let m = load_ok(src);
    for sym in [true, false] {
        let mut mm = m.clone();
        mm.options.symmetry = sym;
        assert!(status_sat(&mm, 0), "symmetry = {sym}");
    }
    // 名前のない原子（o4 以降）は、有効のとき 1 つの形にまとまる
    let src = "\
sig Item {}
sig Order { items: set Item }
inst T { Order ni `o1\n Item = `i1\n items ni `o1 -> `i1 }
run {} for 4 Order, inst T
";
    let m = load_ok(src);
    let (on, _) = solutions(&m, 0, 100000);
    let (off, _) = solutions(&plain(&m), 0, 100000);
    assert!(on.len() < off.len(), "{} < {}", on.len(), off.len());
}

// ---- 5. 評価器の検算 ----

#[test]
fn evaluator_rejects_instances_that_break_the_bounds() {
    let src = "\
sig Item {}
sig Order { items: set Item }
inst T { Order = `o1 + `o2\n Item = `i1\n items ni `o1 -> `i1 }
run {} for inst T
";
    let m = load_ok(src);
    let p = prepare_command(&m, 0).unwrap();
    let mut b = BatSatBackend::new();
    let OutcomeKind::Sat(s) = p.solve(&mut b).kind else {
        panic!("SAT のはず");
    };
    assert!(p.verify(&s.instance, &s.params).unwrap().ok);
    // 下界の組を取り除く
    let mut bad = s.instance.clone();
    bad.fields[0].clear();
    let v = p.verify(&bad, &s.params).unwrap();
    assert!(!v.ok);
    assert!(v.reason.contains("inst"), "{}", v.reason);
    // 上界の外の原子を足す
    let mut bad = s.instance.clone();
    let order = m.sigs.iter().position(|x| x.name == "Order").unwrap();
    let outside = bad.sig_members[order].iter().position(|x| !*x);
    if let Some(a) = outside {
        bad.sig_members[order][a] = true;
        let v = p.verify(&bad, &s.params).unwrap();
        assert!(!v.ok);
    }
}

// ---- 6. 子の sig・one sig・enum・時相 ----

#[test]
fn child_sigs_and_one_sigs() {
    let src = "\
abstract sig P {}
sig U extends P {}
sig G extends P {}
one sig Root extends U {}
sig R { who: lone P }
inst T { U ni `u1\n G = `g1 + `g2\n who = `r1 -> `u1 + `r2 -> Root + `r3 -> `g1 }
run {} for 4, inst T
";
    let m = load_ok(src);
    let p = prepare_command(&m, 0).unwrap();
    assert!(p.unsupported().is_none());
    let mut b = BatSatBackend::new();
    let OutcomeKind::Sat(s) = p.solve(&mut b).kind else {
        panic!("SAT のはず");
    };
    let i = &s.instance;
    let sig = |n: &str| m.sigs.iter().position(|x| x.name == n).unwrap();
    // G はちょうど 2 つ、U には Root と u1 以上、P はそれらの和
    assert_eq!(i.sig_members[sig("G")].iter().filter(|x| **x).count(), 2);
    assert!(i.sig_members[sig("U")].iter().filter(|x| **x).count() >= 2);
    // 3 つの R が、それぞれ決めた相手を指す
    assert_eq!(i.fields[0].len(), 3);
    assert!(p.verify(&s.instance, &s.params).unwrap().ok);
    // 兄弟の sig に同じ原子は E0362
    assert!(has_error(
        "abstract sig P {}\nsig U extends P {}\nsig G extends P {}\ninst T { U ni `a\n G ni `a }\nrun {} for inst T\n",
        "E0362"
    ));
}

#[test]
fn enum_values_in_field_bounds() {
    let src = "\
enum Status { Open, Closed }
sig Task { st: one Status }
inst T { Task = `t1 + `t2\n st = `t1 -> Open + `t2 -> Closed }
run { some t: Task | t.st = Closed } for inst T
check {} for inst T
";
    let m = load_ok(src);
    assert!(status_sat(&m, 0));
    let (sols, ex) = solutions(&plain(&m), 0, 100);
    assert!(ex);
    assert_eq!(sols.len(), 1, "完全に決めた境界の解は 1 つ");
}

#[test]
fn var_fields_are_fixed_in_state_zero_only() {
    let src = "\
enum St { Idle, Busy }
sig Job { var st: one St }
init { all j: Job | j.st = Idle }
action start[j: Job] { j.st = Idle  j.st' = Busy }
inst T { Job = `j1 + `j2\n st = `j1 -> Idle + `j2 -> Idle }
run { eventually all j: Job | j.st = Busy } for inst T, 4 steps
run { some j: Job | j.st = Busy } for 2 but 1 steps, inst T
";
    let m = load_ok(src);
    assert!(status_sat(&m, 0));
    // 状態 0 だけを決めるので、あとの状態は動ける。1 step（状態 1 つ）では Busy にならない
    assert!(!status_sat(&m, 1));
    // 状態 0 の `st` は inst どおり
    let p = prepare_command(&m, 0).unwrap();
    let mut b = BatSatBackend::new();
    let OutcomeKind::Sat(s) = p.solve(&mut b).kind else {
        panic!("SAT のはず");
    };
    let t = s.trace.as_ref().expect("トレース");
    let st = m.fields.iter().position(|f| f.name == "st").unwrap();
    assert_eq!(t.states[0].fields[st].len(), 2);
    assert!(t.states.len() >= 3);
}

/// 状態 0 に `init` を足した仕様（oracle）と同じ解の集合になる。
#[test]
fn var_field_bound_matches_an_init_oracle() {
    let base = "\
enum St { Idle, Busy }
sig Job { var st: one St, tag: lone Job }
action start[j: Job] { j.st = Idle  j.st' = Busy }
";
    let inst_src = format!(
        "{base}inst T {{ Job = `j1 + `j2\n st ni `j1 -> Idle\n tag in `j1 -> `j2 }}\nrun {{}} for inst T, 2 steps\n"
    );
    let oracle_src = format!(
        "{base}one sig J1 extends Job {{}}\none sig J2 extends Job {{}}\n\
         invariant {{ Job = J1 + J2\n tag in J1 -> J2 }}\ninit {{ J1 -> Idle in st }}\nrun {{}} for 2 Job, 2 steps\n"
    );
    let m = plain(&load_ok(&inst_src));
    let o = plain(&load_ok(&oracle_src));
    let (a, ea) = solutions(&m, 0, 20000);
    let (c, ec) = solutions(&o, 0, 20000);
    assert!(ea && ec);
    let key = |s: &Solved| {
        let t = s.trace.as_ref().unwrap();
        format!(
            "{:?}|{}",
            t.states
                .iter()
                .map(|x| (&x.sig_members[..2], &x.fields[..2]))
                .collect::<Vec<_>>(),
            t.loop_to
        )
    };
    let sa: BTreeSet<String> = a.iter().map(key).collect();
    let sc: BTreeSet<String> = c.iter().map(key).collect();
    assert_eq!(sa, sc);
    assert!(sa.len() > 3, "{}", sa.len());
}
