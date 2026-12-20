//! 探索の操作（Round 19。fork・new init・new config・new trace）のテスト。
//!
//! 答え合わせは、翻訳器とは独立の全探索で行う: 長さ `n` のラッソの入力（var の値・戻り先）のすべての割り当てを
//! 評価器で調べ、条件を満たす解の全体を並べる（`temporal_brute.rs` と同じ道具）。操作を繰り返して得た解の集合が、
//! この全体と一致する（漏れも重なりもない）ことを、対称性の除去なし・ありの両方で確かめる。

use std::collections::BTreeSet;

use uso800_core::instance::Instance;
use uso800_core::model::Model;
use uso800_core::run::explore::{ExploreOp, codes, condition_holds};
use uso800_core::run::{OutcomeKind, Prepared, Solved, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(name: &str, src: &str) -> Model {
    let l = typeck::load(name, src);
    assert!(!l.has_errors(), "{name}: {:?}", l.diagnostics);
    l.model.unwrap()
}

fn plain(model: &Model) -> Model {
    let mut m = model.clone();
    m.options.symmetry = false;
    m
}

/// 解の形（全状態の中身と戻り先）。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sh {
    states: Vec<Instance>,
    loop_to: usize,
}

fn sh_of(s: &Solved) -> Sh {
    let t = s.trace.as_ref().expect("時相の解のはず");
    Sh {
        states: t.states.clone(),
        loop_to: t.loop_to,
    }
}

fn solve_first(p: &Prepared<'_>) -> Solved {
    let mut b = BatSatBackend::new();
    match p.solve(&mut b).kind {
        OutcomeKind::Sat(s) => *s,
        k => panic!("解のはず: {k:?}"),
    }
}

/// 長さ `n` の全解（入力の全割り当てを評価器で調べる。重複は除く）。
fn all_solutions(model: &Model, i: usize, n: usize) -> Vec<Sh> {
    let mut m = plain(model);
    m.commands[i].scope.steps = Some(n as i64);
    let p = prepare_command(&m, i).unwrap();
    let inputs = p.num_inputs();
    assert!(inputs <= 18, "入力が多すぎます: {inputs}");
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    let mut assign = vec![false; inputs];
    for mask in 0u64..(1u64 << inputs) {
        for (b, a) in assign.iter_mut().enumerate() {
            *a = (mask >> b) & 1 == 1;
        }
        let (root, trace, sk) = p.eval_under_trace(&assign).unwrap();
        if !root {
            continue;
        }
        let t = trace.expect("根が真ならトレースがある");
        let v = p.verify_trace(Some(&t), &sk).unwrap();
        assert!(v.ok, "{}", v.reason);
        let s = Sh {
            states: t.states.clone(),
            loop_to: t.loop_to,
        };
        if seen.insert(format!("{s:?}")) {
            out.push(s);
        }
    }
    out
}

// ---- 条件（core の `condition_holds` とは別に書いた、解どうしの比較） ----

fn cells(m: &Model, i: &Instance, var: bool) -> String {
    let mut s = String::new();
    for (k, sig) in m.sigs.iter().enumerate() {
        if sig.is_var == var {
            s.push_str(&format!("{k}:{:?};", i.sig_members[k]));
        }
    }
    for (k, f) in m.fields.iter().enumerate() {
        if f.is_var == var {
            s.push_str(&format!("{k}:{:?};", i.fields[k]));
        }
    }
    s
}

fn full(m: &Model, i: &Instance) -> String {
    format!("{}|{}", cells(m, i, false), cells(m, i, true))
}

fn cond(m: &Model, a: &Sh, s: &Sh, op: ExploreOp) -> bool {
    match op {
        ExploreOp::Fork(k) => {
            (0..=k).all(|t| full(m, &a.states[t]) == full(m, &s.states[t])) && a != s
        }
        ExploreOp::NewTrace => cond(m, a, s, ExploreOp::Fork(0)),
        ExploreOp::NewInit => {
            cells(m, &a.states[0], false) == cells(m, &s.states[0], false)
                && cells(m, &a.states[0], true) != cells(m, &s.states[0], true)
        }
        ExploreOp::NewConfig => cells(m, &a.states[0], false) != cells(m, &s.states[0], false),
    }
}

/// 「違い」を見る射影。操作が返す解は、この射影が互いに違う。
fn proj(m: &Model, s: &Sh, op: ExploreOp) -> String {
    match op {
        ExploreOp::Fork(_) | ExploreOp::NewTrace => format!(
            "{}#{}",
            s.states
                .iter()
                .map(|i| full(m, i))
                .collect::<Vec<_>>()
                .join("/"),
            s.loop_to
        ),
        ExploreOp::NewInit => cells(m, &s.states[0], true),
        ExploreOp::NewConfig => cells(m, &s.states[0], false),
    }
}

/// 操作を繰り返して、最大 `max` 個の解（と、尽きたか）。
fn explore_all(
    model: &Model,
    i: usize,
    anchor: &Solved,
    op: ExploreOp,
    max: usize,
) -> (Vec<Solved>, bool) {
    let p = prepare_command(model, i).unwrap();
    let mut out = Vec::new();
    let ex = p
        .explore::<BatSatBackend>(anchor, op, max, |o| match o.kind {
            OutcomeKind::Sat(s) => out.push(*s),
            k => panic!("解のはず: {k:?}"),
        })
        .unwrap();
    (out, ex)
}

/// 構造・初期状態・経路のそれぞれの操作を、全探索と突き合わせる（対称性の除去なし）。
fn check_exact(name: &str, src: &str, cmd: usize, ops: &[ExploreOp]) -> usize {
    let model = plain(&load(name, src));
    let p = prepare_command(&model, cmd).unwrap();
    let a = solve_first(&p);
    let n = a.trace.as_ref().unwrap().states.len();
    let all = all_solutions(&model, cmd, n);
    let a_sh = sh_of(&a);
    assert!(all.contains(&a_sh), "{name}: アンカーが全探索にない");
    let mut checked = 0;
    for &op in ops {
        if matches!(op, ExploreOp::Fork(k) if k >= n) {
            continue;
        }
        let exp: BTreeSet<String> = all
            .iter()
            .filter(|s| cond(&model, &a_sh, s, op))
            .map(|s| proj(&model, s, op))
            .collect();
        let (got, exhausted) = explore_all(&model, cmd, &a, op, 5000);
        assert!(exhausted, "{name} {op:?}: 尽きたと確かめられていません");
        let projs: Vec<String> = got.iter().map(|s| proj(&model, &sh_of(s), op)).collect();
        let set: BTreeSet<String> = projs.iter().cloned().collect();
        assert_eq!(
            set.len(),
            projs.len(),
            "{name} {op:?}: 同じ違いの解が重なった"
        );
        assert_eq!(set, exp, "{name} {op:?}: 全探索と一致しません");
        for s in &got {
            assert!(
                condition_holds(&model, &a, s, op),
                "{name} {op:?}: 条件を満たさない"
            );
            assert!(cond(&model, &a_sh, &sh_of(s), op), "{name} {op:?}");
        }
        checked += got.len();
        // 返らなかった全解のうち、条件を満たすものがすべて射影で拾われている（上の一致と同じ）。
        // 件数の目安も出す
        eprintln!(
            "{name} {op:?}: 全 {} 解のうち条件を満たす射影 {} 個を、すべて重なりなく返した",
            all.len(),
            exp.len()
        );
    }
    checked
}

const TOGGLE: &str = "one sig F {}
sig A { var up: set F, tag: set F }
init { no up }
action on[a: A] { no a.up  a.up' = F }
action off[a: A] { some a.up  no a.up' }
";

fn toggle(cmd: &str) -> String {
    format!("{TOGGLE}{cmd}\n")
}

const FREE: &str = "one sig F {}
sig A { var up: set F, tag: set F }
";

#[test]
fn exact_toggle_all_ops() {
    let src = toggle("run { eventually some up } for exactly 2 A, 3 steps");
    let n = check_exact(
        "toggle",
        &src,
        0,
        &[
            ExploreOp::Fork(0),
            ExploreOp::Fork(1),
            ExploreOp::Fork(2),
            ExploreOp::NewInit,
            ExploreOp::NewConfig,
            ExploreOp::NewTrace,
        ],
    );
    assert!(n > 0);
}

#[test]
fn exact_free_system_all_ops() {
    // 操作なし（遷移は自由）: 初期状態も経路も自由なので、new init・fork が大きく動く
    let src = format!(
        "{FREE}run {{ eventually (some up) and (eventually no up) }} for exactly 2 A, 3 steps\n"
    );
    let n = check_exact(
        "free",
        &src,
        0,
        &[
            ExploreOp::Fork(0),
            ExploreOp::Fork(1),
            ExploreOp::Fork(2),
            ExploreOp::NewInit,
            ExploreOp::NewConfig,
            ExploreOp::NewTrace,
        ],
    );
    assert!(n > 0);
}

#[test]
fn exact_check_counterexamples() {
    // check の反例（always の否定）でも同じ
    let src = toggle("check { always no up } for exactly 2 A, 3 steps");
    check_exact(
        "check",
        &src,
        0,
        &[
            ExploreOp::Fork(1),
            ExploreOp::NewInit,
            ExploreOp::NewConfig,
            ExploreOp::NewTrace,
        ],
    );
}

#[test]
fn exact_static_new_config_matches_blocking() {
    // 時相でない仕様の new config は、構造が違う解を尽くす（= `--next` で別の解を尽くすのと同じ集合）
    let model = plain(&load(
        "static",
        "sig N { e: set N } run { some e } for exactly 2 N",
    ));
    let p = prepare_command(&model, 0).unwrap();
    let mut b = BatSatBackend::new();
    let mut nexts = Vec::new();
    let ex_next = p.solve_many(&mut b, 100, |o| {
        if let OutcomeKind::Sat(s) = o.kind {
            nexts.push(*s);
        }
    });
    assert!(ex_next);
    let a = nexts[0].clone();
    let (got, ex) = explore_all(&model, 0, &a, ExploreOp::NewConfig, 100);
    assert!(ex);
    // 2 原子の e: 16 通りのうち some e は 15。アンカー以外の 14
    assert_eq!(nexts.len(), 15);
    assert_eq!(got.len(), 14);
    let f = |s: &Solved| format!("{:?}", s.instance.fields);
    let all: BTreeSet<String> = nexts.iter().map(f).collect();
    let mut with_a: BTreeSet<String> = got.iter().map(f).collect();
    assert!(!with_a.contains(&f(&a)));
    with_a.insert(f(&a));
    assert_eq!(with_a, all);
}

#[test]
fn exhausted_and_max_reporting() {
    let src = toggle("run { eventually some up } for exactly 2 A, 3 steps");
    let model = plain(&load("t", &src));
    let p = prepare_command(&model, 0).unwrap();
    let a = solve_first(&p);
    // 少ししか許さなければ、尽きたとは言わない
    let (got, ex) = explore_all(&model, 0, &a, ExploreOp::NewConfig, 2);
    assert_eq!(got.len(), 2);
    assert!(!ex);
    // 構造の違い（tag: 2 つの A × F = 4 通り）はアンカーを除いて 3 つ。尽きる
    let (got, ex) = explore_all(&model, 0, &a, ExploreOp::NewConfig, 10);
    assert_eq!(got.len(), 3);
    assert!(ex);
}

#[test]
fn exhausted_immediately() {
    // 構造が 1 通りしかない（tag を持たない）仕様では、new config はすぐ尽きる
    let src = "one sig F {}
sig A { var up: set F }
init { no up }
action on[a: A] { no a.up  a.up' = F }
run { eventually some up } for exactly 2 A, 2 steps";
    let model = plain(&load("one", src));
    let p = prepare_command(&model, 0).unwrap();
    let a = solve_first(&p);
    let (got, ex) = explore_all(&model, 0, &a, ExploreOp::NewConfig, 10);
    assert!(got.is_empty());
    assert!(ex, "別の構造がないことは、確かめられるはず");
}

// ---- 診断 ----

fn explore_err(model: &Model, i: usize, anchor: &Solved, op: ExploreOp) -> &'static str {
    let p = prepare_command(model, i).unwrap();
    p.explore::<BatSatBackend>(anchor, op, 3, |_| {})
        .expect_err("断るはず")
        .code
}

#[test]
fn refuses_with_diagnostics() {
    // 時相でない仕様: fork・new init・new trace は断る。new config は通る
    let m = load("static", "sig N { e: set N } run { some e } for 2 N");
    let p = prepare_command(&m, 0).unwrap();
    let a = solve_first(&p);
    for op in [ExploreOp::Fork(0), ExploreOp::NewInit, ExploreOp::NewTrace] {
        assert_eq!(explore_err(&m, 0, &a, op), codes::NOT_TEMPORAL, "{op:?}");
    }
    assert!(
        p.explore::<BatSatBackend>(&a, ExploreOp::NewConfig, 2, |_| {})
            .is_ok()
    );
    // fork の K が範囲外
    let m = load(
        "t",
        &toggle("run { eventually some up } for exactly 2 A, 3 steps"),
    );
    let p = prepare_command(&m, 0).unwrap();
    let a = solve_first(&p);
    let n = a.trace.as_ref().unwrap().states.len();
    assert_eq!(explore_err(&m, 0, &a, ExploreOp::Fork(n)), codes::BAD_FORK);
    // check deadlock などは対応しない
    let m = load(
        "d",
        &toggle(
            "check deadlock for exactly 2 A, 3 steps\nrun { eventually some up } for exactly 2 A, 3 steps",
        ),
    );
    let p = prepare_command(&m, 1).unwrap();
    let a = solve_first(&p);
    assert_eq!(
        explore_err(&m, 0, &a, ExploreOp::NewTrace),
        codes::UNSUPPORTED_COMMAND
    );
}

// ---- 対称性の除去あり ----

/// 原子の入れ替え（同じ根の sig の原子どうし）。
fn perms(inst: &Instance) -> Vec<Vec<usize>> {
    // 同じ根の原子ごとにまとめ、各グループの順列の積
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (a, r) in inst.root_of.iter().enumerate() {
        match groups.iter_mut().find(|g| inst.root_of[g[0]] == *r) {
            Some(g) => g.push(a),
            None => groups.push(vec![a]),
        }
    }
    fn permutations(v: &[usize]) -> Vec<Vec<usize>> {
        if v.len() <= 1 {
            return vec![v.to_vec()];
        }
        let mut out = Vec::new();
        for i in 0..v.len() {
            let mut rest = v.to_vec();
            let x = rest.remove(i);
            for mut p in permutations(&rest) {
                p.insert(0, x);
                out.push(p);
            }
        }
        out
    }
    let mut result: Vec<Vec<usize>> = vec![(0..inst.n).collect()];
    for g in &groups {
        let mut next = Vec::new();
        for base in &result {
            for p in permutations(g) {
                let mut m = base.clone();
                for (k, &src) in g.iter().enumerate() {
                    m[src] = p[k];
                }
                next.push(m);
            }
        }
        result = next;
    }
    result
}

fn permute(i: &Instance, pi: &[usize]) -> Instance {
    let mut o = i.clone();
    for (k, mem) in i.sig_members.iter().enumerate() {
        for (a, &v) in mem.iter().enumerate() {
            o.sig_members[k][pi[a]] = v;
        }
    }
    for (k, f) in i.fields.iter().enumerate() {
        o.fields[k] = f
            .iter()
            .map(|t| t.iter().map(|&a| pi[a]).collect())
            .collect();
    }
    o
}

fn check_symmetric(name: &str, src: &str, cmd: usize, ops: &[ExploreOp]) {
    let model_on = load(name, src);
    let model_off = plain(&model_on);
    let p = prepare_command(&model_on, cmd).unwrap();
    let a = solve_first(&p);
    let n = a.trace.as_ref().unwrap().states.len();
    let all = all_solutions(&model_off, cmd, n);
    let a_sh = sh_of(&a);
    for &op in ops {
        if matches!(op, ExploreOp::Fork(k) if k >= n) {
            continue;
        }
        let exp: Vec<&Sh> = all
            .iter()
            .filter(|s| cond(&model_off, &a_sh, s, op))
            .collect();
        let exp_proj: BTreeSet<String> = exp.iter().map(|s| proj(&model_off, s, op)).collect();
        let (got, exhausted) = explore_all(&model_on, cmd, &a, op, 5000);
        assert!(exhausted, "{name} {op:?}");
        let got_sh: Vec<Sh> = got.iter().map(sh_of).collect();
        let got_proj: BTreeSet<String> = got_sh.iter().map(|s| proj(&model_off, s, op)).collect();
        // 重なりなし・条件を満たす・全探索の部分集合
        assert_eq!(got_proj.len(), got_sh.len(), "{name} {op:?}: 重なり");
        assert!(got_proj.is_subset(&exp_proj), "{name} {op:?}: 条件外の解");
        for (s, g) in got_sh.iter().zip(&got) {
            assert!(cond(&model_off, &a_sh, s, op));
            assert!(condition_holds(&model_off, &a, g, op));
        }
        // 漏れなし（同型を除いて）: 条件を満たす解はどれも、ある入れ替えで、返った解かアンカーの射影になる
        let ps = perms(&a.instance);
        let a_proj = proj(&model_off, &a_sh, op);
        for s in &exp {
            let ok = ps.iter().any(|pi| {
                let t = Sh {
                    states: s.states.iter().map(|i| permute(i, pi)).collect(),
                    loop_to: s.loop_to,
                };
                let q = proj(&model_off, &t, op);
                got_proj.contains(&q) || q == a_proj
            });
            assert!(
                ok,
                "{name} {op:?}: 同型を除いても拾えていない解があります: {:?}",
                s.states.len()
            );
        }
        assert!(got_sh.len() <= exp_proj.len());
        eprintln!(
            "{name} {op:?}: 除去あり {} 個 / 除去なし（条件を満たす射影）{} 個",
            got_sh.len(),
            exp_proj.len()
        );
    }
}

#[test]
fn symmetric_toggle_complete_up_to_isomorphism() {
    let src = toggle("run { eventually some up } for exactly 2 A, 3 steps");
    check_symmetric(
        "toggle_sym",
        &src,
        0,
        &[
            ExploreOp::Fork(0),
            ExploreOp::Fork(1),
            ExploreOp::Fork(2),
            ExploreOp::NewInit,
            ExploreOp::NewConfig,
            ExploreOp::NewTrace,
        ],
    );
}

#[test]
fn symmetric_free_complete_up_to_isomorphism() {
    let src = format!(
        "{FREE}run {{ eventually (some up) and (eventually no up) }} for exactly 2 A, 3 steps\n"
    );
    check_symmetric(
        "free_sym",
        &src,
        0,
        &[
            ExploreOp::Fork(0),
            ExploreOp::Fork(1),
            ExploreOp::NewInit,
            ExploreOp::NewConfig,
            ExploreOp::NewTrace,
        ],
    );
}

#[test]
fn symmetric_counts_are_fewer_than_labeled() {
    // 除去ありは、同型な解をまとめるので、除去なしより少ない（new config: tag の付け方は 4 通り → 同型で 3 種）
    let src = toggle("run { eventually some up } for exactly 2 A, 3 steps");
    let on = load("c", &src);
    let off = plain(&on);
    let count = |m: &Model| {
        let p = prepare_command(m, 0).unwrap();
        let a = solve_first(&p);
        explore_all(m, 0, &a, ExploreOp::NewConfig, 100).0.len() + 1
    };
    let (c_on, c_off) = (count(&on), count(&off));
    assert_eq!(c_off, 4, "tag の付け方（A 2 個 × F 1 個）は 4 通り");
    assert!((1..=3).contains(&c_on), "{c_on}");
    eprintln!("new config の構造の数: 除去なし {c_off}、除去あり {c_on}");
}

// ---- 候補 F: 同じ振る舞いの別のラッソ ----

/// ラッソを展開した、最初の `len` 個の状態（振る舞い）。
fn behaviour(m: &Model, s: &Sh, len: usize) -> Vec<String> {
    let n = s.states.len();
    (0..len)
        .map(|t| {
            let k = if t < n {
                t
            } else {
                s.loop_to + (t - s.loop_to) % (n - s.loop_to)
            };
            full(m, &s.states[k])
        })
        .collect()
}

fn dup_pairs(m: &Model, shapes: &[Sh]) -> usize {
    let mut c = 0;
    for (i, x) in shapes.iter().enumerate() {
        for y in &shapes[i + 1..] {
            if behaviour(m, x, 16) == behaviour(m, y, 16) {
                c += 1;
            }
        }
    }
    c
}

#[test]
fn lasso_duplicates_only_beyond_the_shortest_length() {
    // 候補 F: 同じ無限の振る舞いの別のラッソ（展開の回数・戻り先だけが違う）。
    // 最短の長さ n（`solve` が返す長さ。`--next`・探索の操作はこの長さで探す）では、n 未満の表現がある振る舞いは
    // 解にならない（あれば最短が n でない）ので、重複は起きない。n より長いと重複する
    let src = "enum Color { R, G, B }
one sig L { var c: one Color }
run { L.c = R and after after L.c = B } for 4 steps";
    let model = plain(&load("dup", src));
    let p = prepare_command(&model, 0).unwrap();
    let a = solve_first(&p);
    let n = a.trace.as_ref().unwrap().states.len();
    assert_eq!(dup_pairs(&model, &all_solutions(&model, 0, n)), 0);
    let longer = dup_pairs(&model, &all_solutions(&model, 0, n + 1));
    assert!(longer > 0, "長い方では重複が起きるはず");
    eprintln!("長さ {n}: 重複 0 組、長さ {}: 重複 {longer} 組", n + 1);
}
