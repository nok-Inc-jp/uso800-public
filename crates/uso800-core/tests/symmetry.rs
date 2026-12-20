//! 対称性の除去（A09）のテスト。
//!
//! 最重要なのは「SAT / UNSAT を変えない」こと。
//! - 既存の仕様（`tests/specs`・`temporal_specs`・`int_specs`・`alloy_trace`・`examples`）の
//!   すべてのコマンド・テストで、有効と無効のステータスが一致する
//! - 小さな仕様で、無効のときの解の同型類（原子の入れ替えで移りあう解の集まり）が、有効のときにも
//!   1 つ残らず（そして新しいものが増えずに）出てくる
//! - 対称性の述語は常に課す制約（`Hard`）なので、unsat core には出ない（core の `must` も変わらない）

mod common;

use std::collections::BTreeSet;
use uso800_core::model::Model;
use uso800_core::result::{Status, status_of_meta, test_passes};
use uso800_core::run::{Outcome, OutcomeKind, Solved, prepare_command, prepare_test};
use uso800_core::sat::BatSatBackend;
use uso800_core::translate::Group;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn with_symmetry(model: &Model, on: bool) -> Model {
    let mut m = model.clone();
    m.options.symmetry = on;
    m
}

fn solve_command(model: &Model, i: usize) -> (Status, Outcome) {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    (status_of_meta(&p.meta, &o.kind), o)
}

fn spec_files(dirs: &[&str]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for d in dirs {
        let dir = format!("{}/{d}", env!("CARGO_MANIFEST_DIR"));
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "uso"))
            .collect();
        files.sort();
        for p in files {
            let name = format!(
                "{}/{}",
                d.rsplit('/').next().unwrap(),
                p.file_name().unwrap().to_string_lossy()
            );
            out.push((name, std::fs::read_to_string(&p).unwrap()));
        }
    }
    out
}

/// 1 つのモデルのすべてのコマンド・テストで、有効と無効の答えが一致することを確かめる。返すのは確かめたコマンドの数。
fn compare_on_off(name: &str, src: &str, failures: &mut Vec<String>) -> usize {
    let l = typeck::load(name, src);
    let broken = l.has_errors();
    let Some(model) = l.model.filter(|_| !broken) else {
        return 0;
    };
    let (on, off) = (with_symmetry(&model, true), with_symmetry(&model, false));
    let mut n = 0;
    for i in 0..model.commands.len() {
        let (s_on, o_on) = solve_command(&on, i);
        let (s_off, o_off) = solve_command(&off, i);
        n += 1;
        if s_on != s_off {
            failures.push(format!(
                "{name} コマンド {i}: 有効 {} 無効 {}",
                s_on.as_str(),
                s_off.as_str()
            ));
            continue;
        }
        if matches!(o_on.kind, OutcomeKind::Internal(_)) {
            failures.push(format!("{name} コマンド {i}: 有効のとき自己検査に失敗"));
        }
        // unsat core: `Hard`（対称性の述語はここ）は出ない。must は変わらない
        if let (Some(c_on), Some(c_off)) = (&o_on.core, &o_off.core) {
            for g in c_on.must.iter().chain(&c_on.may) {
                if *g == Group::Hard {
                    failures.push(format!("{name} コマンド {i}: core に Hard が出ている"));
                }
            }
            if c_on.must != c_off.must || c_on.premises_only() != c_off.premises_only() {
                failures.push(format!(
                    "{name} コマンド {i}: core の must が違う（有効 {:?}、無効 {:?}）",
                    c_on.must, c_off.must
                ));
            }
        }
        if o_on.core.is_some() != o_off.core.is_some() {
            failures.push(format!("{name} コマンド {i}: core の有無が違う"));
        }
    }
    for i in 0..model.tests.len() {
        let run = |m: &Model| {
            let p = prepare_test(m, i).unwrap();
            let mut b = BatSatBackend::new();
            let o = p.solve(&mut b);
            test_passes(m.tests[i].expect, &o.kind)
        };
        n += 1;
        if run(&on) != run(&off) {
            failures.push(format!("{name} test {i}: 有効と無効で合否が違う"));
        }
    }
    n
}

#[test]
fn all_existing_specs_agree_with_and_without_symmetry() {
    let mut files = spec_files(&[
        "tests/specs",
        "tests/temporal_specs",
        "tests/int_specs",
        "tests/alloy_trace",
        "tests/string_specs",
        "../../examples",
    ]);
    // 警告 E0309 の確認など、命令だけのファイルも含まれるが、型検査が通らないものは数えない
    files.retain(|(n, _)| !n.ends_with("_diag.uso"));
    assert!(files.len() >= 80, "仕様が少なすぎます: {}", files.len());
    let mut failures = Vec::new();
    let mut total = 0;
    for (name, src) in &files {
        total += compare_on_off(name, src, &mut failures);
    }
    assert!(total >= 150, "確かめたコマンドが少なすぎます: {total}");
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

// ---- 同型類が 1 つも落ちない ----

/// 解を「形」にする。`perm` で原子を入れ替えた形（sig の所属・フィールド・トレースの全状態）。
fn shape_under(s: &Solved, perm: &[usize]) -> String {
    let apply = |inst: &uso800_core::instance::Instance| {
        let mut sigs: Vec<Vec<usize>> = Vec::new();
        for row in &inst.sig_members {
            let mut v: Vec<usize> = row
                .iter()
                .enumerate()
                .filter(|&(_, &b)| b)
                .map(|(a, _)| perm[a])
                .collect();
            v.sort();
            sigs.push(v);
        }
        let fields: Vec<BTreeSet<Vec<usize>>> = inst
            .fields
            .iter()
            .map(|f| {
                f.iter()
                    .map(|t| t.iter().map(|&a| perm[a]).collect())
                    .collect()
            })
            .collect();
        format!("{sigs:?}{fields:?}")
    };
    match &s.trace {
        Some(t) => format!(
            "{}|{}",
            t.states.iter().map(apply).collect::<Vec<_>>().join(";"),
            t.loop_to
        ),
        None => apply(&s.instance),
    }
}

/// `items` のすべての並べ替え。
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

/// 置き場ごとの入れ替えられる原子のあらゆる置換の組を、全原子の置換にしたもの。
fn all_perms(groups: &[Vec<usize>], n: usize) -> Vec<Vec<usize>> {
    let mut acc: Vec<Vec<usize>> = vec![(0..n).collect()];
    for g in groups {
        let mut next = Vec::new();
        for base in &acc {
            for p in permutations(g) {
                let mut perm = base.clone();
                for (&from, &to) in g.iter().zip(&p) {
                    perm[from] = to;
                }
                next.push(perm);
            }
        }
        acc = next;
    }
    acc
}

/// コマンド `i` の解を全部出して、（解の数, 同型類の集合）を返す。
/// 同型類は、置き場ごとに専用でない原子を入れ替えた形のうち、文字列が最小のもの。
fn classes_of_all_solutions(model: &Model, i: usize) -> (usize, BTreeSet<String>) {
    let p = prepare_command(model, i).unwrap();
    let uni = &p.bounds().unwrap().universe;
    let groups: Vec<Vec<usize>> = uni
        .pool
        .iter()
        .filter(|&&(_, size)| size > 0)
        .map(|&(start, size)| {
            (start..start + size)
                .filter(|&a| uni.dedicated_to[a].is_none())
                .collect()
        })
        .collect();
    let perms = all_perms(&groups, uni.n);
    let mut b = BatSatBackend::new();
    let mut set = BTreeSet::new();
    let mut count = 0;
    let exhausted = p.solve_many(&mut b, 100_000, |o| {
        if let OutcomeKind::Sat(s) = &o.kind {
            count += 1;
            set.insert(perms.iter().map(|q| shape_under(s, q)).min().unwrap());
        }
    });
    assert!(exhausted, "解が多すぎて出し切れません");
    (count, set)
}

#[test]
fn every_isomorphism_class_survives_symmetry_breaking() {
    // どれも解の数が小さいので全部出せる
    let cases: &[&str] = &[
        "sig A { r: set A }\nrun {} for exactly 3 A",
        "sig A { r: set A }\nrun {} for 3 A",
        "sig A { r: lone A }\nrun { some r } for 3 A",
        "sig A {}\nsig B { f: set A }\nrun {} for 2 A, 2 B",
        "sig A {}\nsig B { f: one A }\nrun {} for exactly 3 A, 2 B",
        // 部分 sig と one sig（専用の原子は入れ替えない）
        "sig A {}\nsig B extends A {}\none sig O extends A {}\nrun {} for 3 A",
        "sig P { next: lone P }\none sig First extends P {}\nrun { no p: P | p.next = First } for 3 P",
        "abstract sig A {}\nsig B extends A {}\nsig C extends A {}\nrun {} for 3 A",
        // 部分集合 sig（Round 16）: 親の原子の入れ替えで、所属も一緒に動く
        "sig A {}\nsig B in A {}\nrun {} for exactly 3 A",
        "sig A {}\nsig C {}\nsig B in A + C {}\nrun {} for exactly 2 A, exactly 2 C",
        "sig A {}\nsig B in A {}\nsig D in A {}\nrun {} for exactly 3 A",
        "sig A { r: set A }\nsig B in A {}\nrun { some B } for exactly 2 A",
        "sig A {}\none sig O in A {}\nsome sig S in A {}\nrun {} for exactly 3 A",
        // 列（`seq`。Round 16）: 原子の入れ替えで、列の要素も一緒に動く
        "sig Item {}\nsig Box { s: seq Item }\nrun {} for exactly 2 Box, exactly 2 Item, 2 seq",
        "sig Item {}\nsig Box { s: seq Item }\nrun { some b: Box | hasDups[b.s] } for exactly 2 Box, exactly 2 Item, 3 seq",
        // `disj` のフィールド
        "sig B {}\nsig A { disj f, g: set B }\nrun {} for exactly 2 A, exactly 2 B",
        "sig B {}\nsig A { f: disj set B }\nrun {} for exactly 2 A, exactly 2 B",
        "sig B {}\nsig A { f: disj one B }\nrun {} for exactly 2 A, exactly 3 B",
        // 時相: 全状態に同じ置換を当てる（ラッソの形も含めて）
        "sig A { var f: lone A }\nrun {} for exactly 2 A, 2 steps",
        "sig A {}\none sig S { var on: set A }\ninit { no S.on }\naction add { some a: A | not (a in S.on) and S.on' = S.on + a }\nrun { eventually some S.on } for exactly 3 A, 3 steps",
    ];
    for src in cases {
        let model = load("iso.uso", src);
        let (n_off, set_off) = classes_of_all_solutions(&with_symmetry(&model, false), 0);
        let (n_on, set_on) = classes_of_all_solutions(&with_symmetry(&model, true), 0);
        assert_eq!(
            set_on, set_off,
            "{src}: 同型類の集合が違う（有効 {n_on} 個、無効 {n_off} 個）"
        );
        assert!(n_on <= n_off, "{src}: 有効のほうが解が多い");
        assert!(n_off > 1, "{src}: 解が少なすぎて確かめにならない");
    }
}

#[test]
fn symmetry_breaking_removes_solutions_when_atoms_are_interchangeable() {
    let model = load("iso.uso", "sig A { r: set A }\nrun {} for exactly 3 A\n");
    let (n_off, _) = classes_of_all_solutions(&with_symmetry(&model, false), 0);
    let (n_on, c_on) = classes_of_all_solutions(&with_symmetry(&model, true), 0);
    assert_eq!(n_off, 512);
    // 3 つの原子の上の 2 項関係の同型類は 104 個。隣り合う互換だけなので完全には減らないが、大きく減る
    assert_eq!(c_on.len(), 104);
    assert!(n_on < n_off / 2 && n_on >= 104, "{n_on}");
}

// ---- クラスの決め方 ----

fn predicates(src: &str) -> Option<usize> {
    let model = load("p.uso", src);
    prepare_command(&model, 0).unwrap().symmetry_predicates()
}

#[test]
fn classes_exclude_dedicated_and_value_atoms() {
    // 3 つの原子は 1 つのクラス → 隣り合う互換が 2 つ
    assert_eq!(predicates("sig A { r: set A }\nrun {} for 3"), Some(2));
    // 切れば 0
    assert_eq!(
        predicates("option symmetry = off\nsig A { r: set A }\nrun {} for 3"),
        Some(0)
    );
    // `one sig` の専用の原子は入れ替えない。残る 2 つで互換 1 つ
    assert_eq!(
        predicates("sig A { r: set A }\none sig O extends A {}\nrun {} for 3"),
        Some(1)
    );
    // 1 つしかない置き場は述語なし
    assert_eq!(predicates("sig A { r: set A }\nrun {} for 1"), Some(0));
    assert_eq!(predicates("one sig A { r: set A }\nrun {} for 3"), Some(0));
    // enum の値は専用の原子（入れ替えない）。置き場が 1 つの enum は述語なし
    assert_eq!(predicates("enum C { R, G, B }\nrun {} for 3"), Some(0));
    // 別の sig の原子は別のクラス（A に 2、B に 3 → 互換 1 + 2）
    assert_eq!(
        predicates("sig A {}\nsig B { f: set A }\nrun {} for 2 A, 3 B"),
        Some(3)
    );
    // 整数の原子は入れ替えない（A の 2 つ分だけ）
    assert_eq!(
        predicates("sig A { n: one Int }\nrun {} for 2 A, 3 bits"),
        Some(1)
    );
    // 文字列の原子は入れ替えない
    assert_eq!(
        predicates("sig A { s: one String }\nrun { some a: A | a.s = \"x\" } for 2 A"),
        Some(1)
    );
}

#[test]
fn deadlock_and_unsupported_commands_report_no_predicates() {
    let model = load(
        "d.uso",
        "sig Item {}\none sig S { var items: set Item }\ninit { no S.items }\n\
         action add { some i: Item | not (i in S.items) and S.items' = S.items + i }\n\
         check deadlock for 3 Item, 5 steps\n",
    );
    // `check deadlock` は長さごとに翻訳するので、翻訳済みの述語数は持たない（stats は有効のまま）
    let p = prepare_command(&model, 0).unwrap();
    assert!(p.symmetry_predicates().is_none());
    assert!(p.symmetry_breaking());
}

// ---- option ----

#[test]
fn option_symmetry_is_known() {
    for (v, want) in [("on", true), ("off", false)] {
        let l = typeck::load(
            "o.uso",
            &format!("option symmetry = {v}\nsig A {{}}\nrun {{}} for 2\n"),
        );
        assert!(l.diagnostics.is_empty(), "{:?}", l.diagnostics);
        assert_eq!(l.model.unwrap().options.symmetry, want);
    }
    // 既定は有効
    assert!(load("o.uso", "sig A {}\nrun {} for 2\n").options.symmetry);
    // 値が違うと警告 E0309（無視されて既定のまま）
    let l = typeck::load("o.uso", "option symmetry = maybe\nsig A {}\nrun {} for 2\n");
    assert_eq!(l.diagnostics.len(), 1);
    assert_eq!(l.diagnostics[0].code, "E0309");
    assert!(l.model.unwrap().options.symmetry);
}

#[test]
fn stats_report_the_actual_setting() {
    let src = "sig A { r: set A }\nrun { some r } for 3\ncheck { all a: A | some a.r } for 2\nrun { some A and no A } for 2 steps\n";
    for (on, want) in [(true, true), (false, false)] {
        let model = with_symmetry(&load("s.uso", src), on);
        for i in 0..model.commands.len() {
            let v = common::json_of(&model, "s.uso", src, i);
            assert_eq!(v["stats"]["symmetry_breaking"], want, "コマンド {i}");
        }
    }
    // 未対応のコマンド（翻訳しない）は false
    let src = "sig A { g: (A one -> one A) & (A -> A) }\nrun {} for 2\n";
    let model = load("u.uso", src);
    let v = common::json_of(&model, "u.uso", src, 0);
    assert_eq!(v["status"], "unsupported");
    assert_eq!(v["stats"]["symmetry_breaking"], false);
}

// ---- 効果の目安 ----

#[test]
fn pigeonhole_is_much_smaller_with_symmetry_breaking() {
    // 鳩ノ巣: 同じ鳩の入れ替え・同じ巣の入れ替えの対称性が大きい unsat
    let src = "sig Pigeon { nest: one Nest }\nsig Nest {}\n\
               invariant Injective { all disj p, q: Pigeon | p.nest != q.nest }\n\
               run {} for exactly 6 Pigeon, exactly 5 Nest\n";
    let model = load("pigeon.uso", src);
    let (s_on, o_on) = solve_command(&with_symmetry(&model, true), 0);
    let (s_off, o_off) = solve_command(&with_symmetry(&model, false), 0);
    assert_eq!(s_on, Status::Unsat);
    assert_eq!(s_off, Status::Unsat);
    // 述語を足すぶん節は増える（解く手間は減る。時間は bench の報告で比べる）
    assert!(o_on.clauses > o_off.clauses);
}

/// 固定された所属（常に真・常に偽）を持つ原子と、自由な原子が同じクラスに入らないこと（Round 22 の変異テストで足した）。
/// 入ると、本当は対称でない原子の入れ替えで解を落とす（有効と無効で答えが変わる）。
#[test]
fn atoms_with_fixed_membership_are_not_swapped_with_free_ones() {
    let specs = [
        // 子の「ちょうど」の数で、親の原子の一部は B に必ず入る
        "sig A { f: set A }\nsig B extends A {}\n\
         run { some a: A - B | a in a.f and #B = 2 and #(A - B) = 1 } for 3 A, exactly 2 B\n\
         run { all b: B | some b.f and no (A - B) } for 3 A, exactly 2 B\n\
         check { #B = 2 } for 3 A, exactly 2 B\n\
         run { some disj x, y: A | x in B and not (y in B) and y in x.f } for 3 A, exactly 2 B\n",
        // 「高々」の数: 上界の外の原子は B に入れない。B の原子は自由
        "sig A { f: set A }\nsig B extends A {}\n\
         run { #B = 2 } for 4 A, 2 B\n\
         run { #B = 2 and some disj x, y: B | x in y.f } for 4 A, 2 B\n\
         run { #B = 3 and #A = 4 } for 4 A, 3 B\n\
         run { some B and no (A - B) } for 4 A, 1 B\n\
         run { all x: A | x in B or some x.f } for 3 A, 2 B\n\
         check { #B <= 2 } for 4 A, 2 B\n\
         run { #B = 2 } for 4 A, exactly 2 B\n\
         run { #(A - B) = 2 and #B = 2 } for 4 A, exactly 2 B\n\
         run { #(A - B) = 3 } for 4 A, exactly 2 B\n",
        // one sig（専用の原子）と通常の原子
        "sig A { f: set A }\none sig K extends A {}\nsig B extends A {}\n\
         run { some a: B | K in a.f and a in K.f } for 4 A, 2 B\n\
         run { #(A - K) = 3 and all a: A | a.f = A } for 4 A\n\
         check { all a: A | K in a.f implies some a.f } for 3 A, 2 B\n",
        // 時相と enum
        "enum S { P, Q }\nsig A { var s: one S }\ninit { all a: A | a.s = P }\n\
         action go[a: A] { a.s = P and a.s' = Q }\n\
         run { eventually (some a: A | a.s = Q) and #A = 2 } for exactly 2 A, 3 steps\n\
         check { always (all a: A | a.s = P) } for 3 A, 3 steps\n",
    ];
    let mut failures = Vec::new();
    let mut n = 0;
    for (i, s) in specs.iter().enumerate() {
        let l = typeck::load("f.uso", s);
        assert!(!l.has_errors(), "spec {i}: {:?}", l.diagnostics);
        n += compare_on_off(&format!("fixed{i}"), s, &mut failures);
    }
    assert!(n >= 8, "確かめたコマンドが少ない: {n}");
    assert!(failures.is_empty(), "{failures:#?}");
}
