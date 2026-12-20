//! 最小の反例・最小の例（`minimize`・`maximize`。Round 26。grammar.md の 22 章）の総当たりのテスト。
//!
//! 目的を外した同じコマンドを、対称性の除去なしで `solve_many` に全部数えさせ（解の数が上限を超える仕様は飛ばす）、
//! 解ごとに目的の値を **テスト側で数え直して**（原子は `Instance` から、整数の式は評価器で）、真の最小・最大を求める。
//! それを、`minimize` つきで解いた結果（対称性の除去あり・なし）の `minimized.value` と突き合わせる。
//! 同時に、`proven` が最適のときだけ立つこと、`--next` 相当（`solve_many`）が最適な解だけを返すことも確かめる。

use uso800_core::eval::Evaluator;
use uso800_core::model::{Model, ObjectiveKind};
use uso800_core::run::{Outcome, OutcomeKind, Prepared, Solved, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

/// 全部数える解の数の上限（超えたら、その仕様は総当たりできないので飛ばす）。
const CAP: usize = 4000;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + (self.next() % (hi - lo + 1) as u64) as usize
    }
    fn chance(&mut self, n: u64, of: u64) -> bool {
        self.next() % of < n
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.range(0, xs.len() - 1)]
    }
}

fn load(name: &str, src: &str) -> Model {
    let loaded = typeck::load(name, src);
    assert!(
        !loaded.has_errors(),
        "{name}: {:?}\n{src}",
        loaded.diagnostics
    );
    loaded.model.expect("model")
}

/// 解のうち、目的の値をテスト側で数え直す（`Prepared::objective_values` は使わない）。
fn ref_values(model: &Model, p: &Prepared<'_>, i: usize, s: &Solved) -> Option<Vec<i64>> {
    let obj = model.commands[i].objective.as_ref().expect("目的");
    let uni = &p.bounds().expect("bounds").universe;
    let states: Vec<&uso800_core::instance::Instance> = match &s.trace {
        Some(t) => t.states.iter().collect(),
        None => vec![&s.instance],
    };
    obj.items
        .iter()
        .map(|it| match &it.kind {
            ObjectiveKind::Atoms => {
                let mut n = 0;
                for a in 0..uni.root_of.len() {
                    if uni.dedicated_to[a].is_some() {
                        continue;
                    }
                    let root = uni.root_of[a].index();
                    if states.iter().any(|st| st.sig_members[root][a]) {
                        n += 1;
                    }
                }
                Some(n)
            }
            ObjectiveKind::Int(e) => {
                let mut ev = match &s.trace {
                    Some(t) => Evaluator::for_trace(model, t),
                    None => Evaluator::new(model, &s.instance),
                };
                ev.set_time(0);
                let v = ev.eval_int(e).expect("評価");
                // 桁あふれ・0 での除算で未定義の解は、最小化の対象にならない
                (!v.ov).then_some(v.v)
            }
        })
        .collect()
}

/// 辞書式の比較の鍵（最大化の項目は符号を反転する。小さいほど良い）。
fn key(model: &Model, i: usize, v: &[i64]) -> Vec<i64> {
    let obj = model.commands[i].objective.as_ref().unwrap();
    obj.items
        .iter()
        .zip(v)
        .map(|(it, x)| if it.maximize { -x } else { *x })
        .collect()
}

fn solutions_of<'a>(model: &'a Model, i: usize, max: usize) -> (Prepared<'a>, Vec<Outcome>, bool) {
    let p = prepare_command(model, i).expect("prepare");
    let mut b = BatSatBackend::new();
    let mut outs = Vec::new();
    let done = p.solve_many(&mut b, max, |o| outs.push(o));
    (p, outs, done)
}

/// 1 つのコマンドを総当たりと突き合わせる。総当たりできたら `true`。
fn check_command(name: &str, model: &Model, i: usize) -> bool {
    let mut plain = model.clone();
    plain.options.symmetry = false;
    // 目的なし・対称性の除去なしで、全部の解を数える
    let mut bare = plain.clone();
    bare.commands[i].objective = None;
    let (_, all, exhausted) = solutions_of(&bare, i, CAP);
    if !exhausted {
        return false;
    }
    let sols: Vec<&Solved> = all
        .iter()
        .filter_map(|o| match &o.kind {
            OutcomeKind::Sat(s) => Some(&**s),
            _ => None,
        })
        .collect();
    // 目的つき（対称性の除去なし）で解いて、`--next` の並びも取る
    let (pm, outs, done) = solutions_of(&plain, i, CAP);
    if sols.is_empty() {
        assert!(
            matches!(outs[0].kind, OutcomeKind::Unsat) && outs[0].minimized.is_none(),
            "{name}#{i}: 解がないはずなのに {:?}",
            outs[0].kind
        );
        return true;
    }
    // 目的なしの全部の解で、真の最適
    let (pb, _, _) = solutions_of(&bare, i, 1);
    let _ = &pb;
    let mut best: Option<(Vec<i64>, Vec<i64>)> = None; // (鍵, 値)
    let mut best_count = 0usize;
    // 値の計算には、目的つきのモデルの式を使う（`bare` は目的を消してあるので、`plain` の解で数える）
    for s in &sols {
        let Some(v) = ref_values(&plain, &pm, i, s) else {
            continue;
        };
        let k = key(&plain, i, &v);
        match &best {
            Some((bk, _)) if *bk < k => {}
            Some((bk, _)) if *bk == k => best_count += 1,
            _ => {
                best = Some((k, v));
                best_count = 1;
            }
        }
    }
    let Some((_, best_v)) = best else {
        // どの解も目的が未定義: 最小化せずに最初の解を返し、`proven` は偽
        let m = outs[0].minimized.as_ref().expect("minimized");
        assert!(!m.proven && m.value.is_empty(), "{name}#{i}: {m:?}");
        return true;
    };
    // 1 番目の解: 最適で、証明つき
    let OutcomeKind::Sat(first) = &outs[0].kind else {
        panic!("{name}#{i}: 解があるのに {:?}", outs[0].kind);
    };
    let m = outs[0].minimized.as_ref().expect("minimized");
    assert!(m.proven, "{name}#{i}: 証明できていない");
    assert_eq!(
        m.value, best_v,
        "{name}#{i}: 報告した最適値が総当たりと違う"
    );
    assert_eq!(
        ref_values(&plain, &pm, i, first),
        Some(best_v.clone()),
        "{name}#{i}: 返した解の値が最適でない"
    );
    // `--next`: 最適な解だけが、総当たりと同じ数だけ返る
    assert!(done, "{name}#{i}: 解を数え切れていない");
    let n_sat = outs
        .iter()
        .filter(|o| matches!(o.kind, OutcomeKind::Sat(_)))
        .count();
    assert_eq!(
        n_sat, best_count,
        "{name}#{i}: 最適な解の数が総当たりと違う"
    );
    for o in &outs {
        if let OutcomeKind::Sat(s) = &o.kind {
            assert_eq!(ref_values(&plain, &pm, i, s), Some(best_v.clone()));
        }
    }
    // 対称性の除去あり: 最適値は同じ
    let ps = prepare_command(model, i).expect("prepare");
    let mut b = BatSatBackend::new();
    let o = ps.solve(&mut b);
    let ms = o.minimized.as_ref().expect("minimized (sym)");
    assert!(ms.proven);
    assert_eq!(
        ms.value, best_v,
        "{name}#{i}: 対称性の除去ありの最適値が違う"
    );
    if let OutcomeKind::Sat(s) = &o.kind {
        assert_eq!(ref_values(model, &ps, i, s), Some(best_v.clone()));
    }
    true
}

fn check_all(name: &str, src: &str) -> usize {
    let model = load(name, src);
    let mut n = 0;
    for i in 0..model.commands.len() {
        if model.commands[i].objective.is_some() && check_command(name, &model, i) {
            n += 1;
        }
    }
    n
}

// ---- 手書きの仕様 ----

#[test]
fn hand_written_static() {
    let mut checked = 0;
    checked += check_all(
        "orders",
        "sig Item {}
         sig Order { items: set Item }
         pred Busy { some o: Order | #o.items >= 2 }
         run Busy for 3 minimize atoms
         run Busy for 3 minimize #Item, #Order
         run Busy for 3 maximize #Order
         run Busy for 3 minimize #Order, maximize #Item
         run Busy for 3 minimize Item
         check { all o: Order | #o.items < 2 } for 3 minimize atoms
         check { all o: Order | #o.items < 2 } for 3 minimize #Order",
    );
    checked += check_all(
        "dedicated",
        "one sig Root { kids: set Node }
         sig Node { parent: lone Node }
         enum Color { Red, Green }
         sig Leaf extends Node { color: one Color }
         invariant { some Leaf and no n: Node | n.parent = n }
         run { some n: Node | some n.parent } for 4 minimize atoms
         run { some n: Node | some n.parent } for 4 maximize atoms
         run { #Leaf = 2 } for 4 minimize #Node",
    );
    // `inst`（部分インスタンス）と組み合わせる: 下界・上界は、最小化でも守られる
    checked += check_all(
        "inst",
        "sig Item {}
         sig Order { items: set Item, next: lone Order }
         inst Small { Order = `o1 + `o2
                      Item ni `i1
                      Item in `i1 + `i2 + `i3 }
         pred Busy { some o: Order | some o.items }
         run Busy for 4 but inst Small minimize atoms
         run Busy for 4 but inst Small maximize #Item
         run Busy for 4 but inst Small minimize #Item, #next
         run { some next } for inst Small maximize atoms
         check { all o: Order | no o.items } for 4 but inst Small minimize #Item, atoms",
    );
    assert!(checked >= 10, "総当たりできたコマンドが少ない: {checked}");
}

/// どの解でも目的が未定義（桁あふれ）なら、最小化せず、`proven` は偽（総当たりでも同じ）。
#[test]
fn every_solution_undefined() {
    let checked = check_all(
        "undef",
        "sig A {}
         run { some A } for 2 A, 2 bits minimize plus[#A, 3]
         run { some A } for 2 A, 3 bits minimize plus[#A, 3]",
    );
    assert_eq!(checked, 2);
}

#[test]
fn hand_written_int() {
    let checked = check_all(
        "ints",
        "sig A { w: one Int }
         invariant { all a: A | a.w >= -2 and a.w < 3 and some A }
         run { #A = 2 } for 2 A, 3 bits minimize sum a: A | a.w
         run { #A = 2 } for 2 A, 3 bits maximize sum a: A | a.w
         run { some a: A | a.w = 2 } for 2 A, 3 bits minimize #A, sum a: A | a.w
         check { all a: A | a.w < 2 } for 2 A, 3 bits minimize sum a: A | a.w
         check { all a: A | a.w < 2 } for 2 A, 3 bits maximize sum a: A | a.w, minimize atoms",
    );
    assert!(checked >= 4, "総当たりできたコマンドが少ない: {checked}");
}

#[test]
fn hand_written_temporal() {
    let checked = check_all(
        "temporal",
        "one sig F {}
         sig E {}
         var sig V { var on: set F }
         init { no V }
         action add { some v: V' - V | v.on' = F and V' = V + v }
         action drop[v: V] { V' = V - v }
         run { eventually (#V = 2) } for 2 V, 2 E, 5 steps minimize atoms
         run { eventually (#V = 2) } for 2 V, 2 E, 5 steps maximize #E
         run { eventually some V } for 2 V, 2 E, 4 steps minimize #E, atoms
         check { always (#V < 2) } for 2 V, 2 E, 5 steps minimize atoms
         check { always (#V < 2) } for 2 V, 2 E, 5 steps minimize #E",
    );
    assert!(checked >= 3, "総当たりできたコマンドが少ない: {checked}");
}

// ---- 種つきの乱択 ----

fn objective_clause(rng: &mut Rng, items: &[&str]) -> String {
    let n = rng.range(1, 2);
    let mut s = String::new();
    for k in 0..n {
        let dir = if rng.chance(1, 3) {
            "maximize"
        } else {
            "minimize"
        };
        if k > 0 {
            s += ", ";
        } else {
            s += " ";
        }
        s += &format!("{dir} {}", rng.pick(items));
    }
    s
}

fn gen_static(rng: &mut Rng) -> String {
    let mut s = String::from("sig A { f: set B, g: lone A }\nsig B { h: lone B }\n");
    let child = rng.chance(1, 3);
    let one_sig = rng.chance(1, 3);
    if child {
        s += "sig C extends A {}\n";
    }
    if one_sig {
        s += "one sig K { k: set B }\n";
    }
    let invs = [
        "some A",
        "some B",
        "all a: A | some a.f",
        "all a: A | lone a.f",
        "no a: A | a in a.g",
        "#B >= 2",
        "all b: B | some a: A | b in a.f",
        "all a: A | a.g != a",
        "#f <= 3",
        "no h",
        "some g",
        "#A >= 2",
        "all a: A | #a.f >= 1",
        "all b: B | no b.h",
    ];
    for _ in 0..rng.range(0, 3) {
        s += &format!("invariant {{ {} }}\n", rng.pick(&invs));
    }
    let goals = [
        "some f",
        "#A >= 2",
        "some a: A | #a.f >= 2",
        "some h",
        "some g",
        "#B = 2",
        "some A and some B",
    ];
    let props = [
        "all a: A | lone a.f",
        "all a: A | no a.g",
        "#f < 3",
        "all b: B | lone a: A | b in a.f",
        "no h",
    ];
    let scopes = [
        "for 2",
        "for 2",
        "for 2 A, 1 B",
        "for 2 but exactly 1 A",
        "for 3 A, 1 B",
    ];
    let mut objs = vec!["atoms", "#A", "#B", "#f", "#g", "#h", "A", "B"];
    if child {
        objs.push("#C");
    }
    if one_sig {
        objs.push("#K.k");
    }
    for _ in 0..2 {
        let o = objective_clause(rng, &objs);
        s += &format!("run {{ {} }} {}{o}\n", rng.pick(&goals), rng.pick(&scopes));
        let o = objective_clause(rng, &objs);
        s += &format!(
            "check {{ {} }} {}{o}\n",
            rng.pick(&props),
            rng.pick(&scopes)
        );
    }
    s
}

fn gen_int(rng: &mut Rng) -> String {
    let mut s = String::from("sig A { w: one Int, f: lone A }\n");
    let invs = [
        "all a: A | a.w >= 0",
        "all a: A | a.w < 3",
        "some A",
        "all a: A | a.f != a",
        "#A >= 2",
        "all a: A | some a.f implies a.w > 0",
    ];
    for _ in 0..rng.range(1, 3) {
        s += &format!("invariant {{ {} }}\n", rng.pick(&invs));
    }
    let goals = [
        "some a: A | a.w = 2",
        "#A = 2",
        "some f",
        "some a: A | a.w < 0",
    ];
    let props = [
        "all a: A | a.w < 2",
        "all a: A | no a.f",
        "all a: A | a.w != 1",
    ];
    let objs = [
        "sum a: A | a.w",
        "#A",
        "atoms",
        "#f",
        "sum a: A | mul[a.w, 2]",
    ];
    for _ in 0..2 {
        let o = objective_clause(rng, &objs);
        s += &format!("run {{ {} }} for 2 A, 3 bits{o}\n", rng.pick(&goals));
        let o = objective_clause(rng, &objs);
        s += &format!("check {{ {} }} for 2 A, 3 bits{o}\n", rng.pick(&props));
    }
    s
}

fn gen_temporal(rng: &mut Rng) -> String {
    let mut s = String::from("one sig F {}\nsig E {}\nvar sig V { var on: set F }\n");
    if rng.chance(2, 3) {
        s += "init { no V }\n";
    }
    s += "action add { some v: V' - V | v.on' = F and V' = V + v }\n";
    s += "action drop[v: V] { V' = V - v }\n";
    if rng.chance(1, 3) {
        s += "invariant { #E >= 1 }\n";
    }
    let goals = [
        "eventually (#V = 2)",
        "eventually some on",
        "eventually (some V and after no V)",
        "eventually some V",
    ];
    let props = [
        "always (#V < 2)",
        "always (some V implies some on)",
        "always no V",
    ];
    let steps = ["3 steps", "4 steps", "5 steps"];
    let objs = ["atoms", "#E", "#V", "E", "V", "#on"];
    for _ in 0..2 {
        let o = objective_clause(rng, &objs);
        s += &format!(
            "run {{ {} }} for 2 V, 2 E, {}{o}\n",
            rng.pick(&goals),
            rng.pick(&steps)
        );
        let o = objective_clause(rng, &objs);
        s += &format!(
            "check {{ {} }} for 2 V, 2 E, {}{o}\n",
            rng.pick(&props),
            rng.pick(&steps)
        );
    }
    s
}

fn run_seeds(kind: &str, seeds: std::ops::Range<u64>, gen_one: fn(&mut Rng) -> String, min: usize) {
    let mut checked = 0;
    for seed in seeds {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let src = gen_one(&mut rng);
        checked += check_all(&format!("{kind}{seed}"), &src);
    }
    assert!(
        checked >= min,
        "{kind}: 総当たりできたコマンドが少ない（{checked} < {min}）"
    );
    eprintln!("{kind}: 総当たりと一致したコマンド {checked}");
}

#[test]
fn random_static() {
    run_seeds("static", 1..41, gen_static, 70);
}

#[test]
fn random_int() {
    run_seeds("int", 1..21, gen_int, 30);
}

#[test]
fn random_temporal() {
    run_seeds("temporal", 1..21, gen_temporal, 30);
}
