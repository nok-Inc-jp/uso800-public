//! `util/ordering` の順序の固定（Round 20）の突き合わせ。
//!
//! 順序を原子の番号の順に固定した翻訳（既定）と、固定しない翻訳（`translate::set_order_fixing(false)`）で、
//! - 解があるかどうか（SAT / UNSAT）
//! - UNSAT のときの unsat core（`must`・`may`・`minimal`）
//!
//! が同じこと。題材は、`util/ordering` を使う既存の `.uso` すべてと、種を固定した乱数の小さな仕様。
//!
//! 切り替えはプロセス全体に効くので、テストは 1 つずつ（`LOCK`）実行する。

use std::sync::Mutex;

use uso800_core::model::Model;
use uso800_core::run::{CoreInfo, Outcome, OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::translate::set_order_fixing;
use uso800_core::typeck;

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Sat,
    Unsat(Option<(Vec<String>, Vec<String>, bool)>),
    Other(String),
}

fn core_key(c: &CoreInfo) -> (Vec<String>, Vec<String>, bool) {
    (
        c.must.iter().map(|g| format!("{g:?}")).collect(),
        c.may.iter().map(|g| format!("{g:?}")).collect(),
        c.minimal,
    )
}

fn verdict(o: &Outcome) -> Verdict {
    match &o.kind {
        OutcomeKind::Sat(_) => Verdict::Sat,
        OutcomeKind::Unsat => Verdict::Unsat(o.core.as_ref().map(core_key)),
        k => Verdict::Other(format!("{k:?}")),
    }
}

fn load(name: &str, src: &str) -> Option<Model> {
    let l = typeck::load(name, src);
    if l.has_errors() {
        eprintln!(
            "{:?}",
            l.diagnostics
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
        );
        None
    } else {
        l.model
    }
}

/// 全コマンドの判定。固定あり・なしの順に返す。
fn both(model: &Model) -> Vec<(Verdict, Verdict)> {
    let run = |fix: bool| -> Vec<Verdict> {
        set_order_fixing(fix);
        (0..model.commands.len())
            .map(|i| {
                let p = prepare_command(model, i).unwrap();
                let mut b = BatSatBackend::new();
                let o = p.solve(&mut b);
                let v = verdict(&o);
                if let (OutcomeKind::Unsat, Some(c)) = (&o.kind, &o.core) {
                    p.audit_core::<BatSatBackend>(c)
                        .unwrap_or_else(|e| panic!("core の検算に失敗 (fix={fix}): {e}"));
                }
                v
            })
            .collect()
    };
    let with = run(true);
    let without = run(false);
    set_order_fixing(true);
    with.into_iter().zip(without).collect()
}

fn check_spec(name: &str, src: &str) -> usize {
    let Some(m) = load(name, src) else {
        return 0;
    };
    let mut n = 0;
    for (i, (a, b)) in both(&m).into_iter().enumerate() {
        assert_eq!(a, b, "{name} コマンド {i}\n{src}");
        n += 1;
    }
    n
}

fn collect_uso(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_uso(&p, out);
        } else if p.extension().is_some_and(|x| x == "uso") {
            out.push(p);
        }
    }
}

/// `util/ordering` を使う `.uso`（テストの題材・examples）すべて。
#[test]
fn existing_specs_agree() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect_uso(&root.join("tests"), &mut files);
    collect_uso(&root.join("../../examples"), &mut files);
    let (mut specs, mut cmds) = (0, 0);
    for f in files {
        let Ok(src) = std::fs::read_to_string(&f) else {
            continue;
        };
        if !src.contains("util/ordering") {
            continue;
        }
        specs += 1;
        cmds += check_spec(&f.display().to_string(), &src);
    }
    assert!(specs >= 8, "題材が少なすぎます: {specs}");
    eprintln!("existing: {specs} specs, {cmds} commands");
}

/// 種を固定した乱数の小さな仕様。順序の sig に関係と事実をつけて、`run`・`check` を並べる。
#[test]
fn random_specs_agree() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let forms = [
        "all a: A | a.s != a",
        "all a: A | lt[a, a.s] or no a.s",
        "some a: A | a.r = A",
        "no (r & iden)",
        "r in next",
        "all a, b: A | lt[a, b] implies b in a.r",
        "s = next",
        "first.r = last",
        "all a: A | a.s in nexts[a]",
        "#r > 2",
        "some r",
        "no s",
        "r = ~r",
        "all a: A | lt[a, (a >> next)] or a = last",
        "^r = A -> A",
        "lone r",
        "all a: A | some a.r implies a.r in nexts[a]",
        "one first and one last",
        "some a: A | a.s = last",
        "all a: A | a in (a >> ^s) implies a = last",
        "all a, b: A | b in a.r implies lte[a, b]",
        "no a: A | a.r = a",
        "last.s = first",
        "all a: A | #(a.r) <= 1",
        "#s = 2",
        "all a: A | a.r != A",
        "r = ^s",
        "some a: A | no a.r and a != last",
    ];
    // 簡単な乱数（xorshift。種は固定）
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut rnd = |n: usize| -> usize {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    let (mut specs, mut cmds, mut unsat) = (0, 0, 0);
    for _ in 0..300 {
        let mut src = String::from("open util/ordering[A]\nsig A { r: set A, s: lone A }\n");
        if rnd(3) == 0 {
            src.push_str("sig B { m: one A, n: set A }\n");
        }
        for _ in 0..rnd(4) {
            src.push_str(&format!("invariant {{ {} }}\n", forms[rnd(forms.len())]));
        }
        for _ in 0..(1 + rnd(3)) {
            let f = forms[rnd(forms.len())];
            let g = forms[rnd(forms.len())];
            let n = 2 + rnd(3);
            match rnd(3) {
                0 => src.push_str(&format!("run {{ {f} and {g} }} for {n}\n")),
                1 => src.push_str(&format!("check {{ {f} }} for {n}\n")),
                _ => src.push_str(&format!("check {{ ({f}) implies ({g}) }} for {n}\n")),
            }
        }
        let Some(m) = load("random.uso", &src) else {
            panic!("乱数の仕様が型検査を通りません:\n{src}");
        };
        specs += 1;
        for (i, (a, b)) in both(&m).into_iter().enumerate() {
            assert_eq!(a, b, "コマンド {i}\n{src}");
            if matches!(a, Verdict::Unsat(_)) {
                unsat += 1;
            }
            cmds += 1;
        }
    }
    eprintln!("random: {specs} specs, {cmds} commands ({unsat} unsat)");
    assert!(unsat >= 20, "UNSAT の題材が少なすぎます: {unsat}");
}

/// `invariant` が core に残ること（順序の固定が `invariant` の代わりにならない）。
#[test]
fn invariant_stays_in_core() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = "open util/ordering[A]\nsig A {}\ninvariant { some A implies lt[first, last] or one A }\n\
               check { all a, b: A | a = b or lt[a, b] or lt[b, a] } for 4\n\
               run { some A and no first } for 3\n\
               check { all a: A | a != last implies lt[a, (a >> next)] } for 4\n";
    let m = load("inv.uso", src).unwrap();
    for (i, (a, b)) in both(&m).into_iter().enumerate() {
        assert_eq!(a, b, "コマンド {i}");
    }
}

/// 時相の仕様（`var` のフィールド・`action`）でも、固定あり・なしで同じ。
#[test]
fn temporal_specs_agree() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let specs = [
        "open util/ordering[Slot]\nsig Slot {}\none sig S { var cur: lone Slot }\n\
         init { no S.cur }\n\
         action step { some S.cur implies lt[S.cur, S.cur'] \n some S.cur' }\n\
         check { always (some S.cur implies S.cur in Slot) } for 3 but 4 steps\n\
         run { eventually some S.cur } for 3 but 4 steps\n\
         check { always (S.cur != last) } for 3 but 4 steps\n",
        "open util/ordering[Slot]\nsig Slot { var mark: set Slot }\n\
         init { no mark }\n\
         action grow { some s: Slot | mark' = mark + (s -> (s >> next)) }\n\
         check { always (no (iden & mark)) } for 3 but 3 steps\n\
         run { eventually (some mark) } for 3 but 3 steps\n",
    ];
    let mut n = 0;
    for (k, s) in specs.iter().enumerate() {
        assert!(load(&format!("temporal{k}"), s).is_some(), "{s}");
        n += check_spec(&format!("temporal{k}"), s);
    }
    assert!(n >= 5);
}

/// 固定すると、解く変数と節が減る（順序の sig が大きいほど効く）。
#[test]
fn fixing_shrinks_the_problem() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = "open util/ordering[A]\nsig A { r: set A }\nrun { some r } for 6\n";
    let m = load("size.uso", src).unwrap();
    let size = |fix: bool| {
        set_order_fixing(fix);
        let p = prepare_command(&m, 0).unwrap();
        let o = p.solve(&mut BatSatBackend::new());
        (o.vars, o.clauses)
    };
    let (with, without) = (size(true), size(false));
    set_order_fixing(true);
    eprintln!("fixed {with:?} vs unfixed {without:?}");
    assert!(with.0 < without.0 && with.1 < without.1);
}

/// 速さの計測（`cargo test --release -p uso800-core --test ordering_fix bench -- --ignored --nocapture`）。
#[test]
#[ignore]
fn bench() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let specs: [(&str, String); 5] = [
        (
            "time-events 12 (run)",
            "open util/ordering[Time]\nsig Time {}\nsig Event { at: one Time, nxt: lone Event }\n\
             run { #Event = 6 and all e: Event | some e.nxt implies lt[e.at, e.nxt.at] } for 16 but 6 Event\n"
                .replace("e.nxt.at", "(e.nxt).at"),
        ),
        (
            "ring-election 7 (check, unsat)",
            "open util/ordering[Id]\nsig Id {}\nsig Node { id: one Id, succ: one Node }\n\
             fact { all disj a, b: Node | a.id != b.id }\n\
             fact { all n: Node | Node in n.^succ }\n\
             check { all n: Node | lt[n.id, (n.succ).id] or n.id = last or some m: Node | m.id = last } for 11\n"
                .replace("n.^succ", "(n >> ^succ)")
                .replace("fact", "invariant"),
        ),
        (
            "ring-election 7 (check, sat)",
            "open util/ordering[Id]\nsig Id {}\nsig Node { id: one Id, succ: one Node }\n\
             invariant { all disj a, b: Node | a.id != b.id }\n\
             invariant { all n: Node | Node in (n >> ^succ) }\n\
             check { all n: Node | lt[n.id, (n.succ).id] } for 11\n"
                .to_string(),
        ),
        (
            "ordered 9 + relation (run)",
            "open util/ordering[A]\nsig A { r: set A }\nrun { all a: A | some a.r and not (a in a.r) and a.r in nexts[a] + prevs[a] } for 9\n"
                .to_string(),
        ),
        (
            "unique-ids 8 (check, unsat+core)",
            "open util/ordering[Id]\nsig Id {}\nsig Node { id: one Id }\n\
             invariant { all disj a, b: Node | a.id != b.id }\n\
             check { some Node implies some n: Node | all m: Node | lte[n.id, m.id] } for 8\n"
                .to_string(),
        ),
    ];
    for (name, src) in &specs {
        let Some(m) = load(name, src) else {
            panic!("{name}");
        };
        for fix in [true, false] {
            set_order_fixing(fix);
            let p = prepare_command(&m, 0).unwrap();
            let t = std::time::Instant::now();
            let o = p.solve(&mut BatSatBackend::new());
            let k = match &o.kind {
                OutcomeKind::Sat(_) => "sat",
                OutcomeKind::Unsat => "unsat",
                _ => "other",
            };
            eprintln!(
                "{name}: fix={fix} {k} vars={} clauses={} {:?}",
                o.vars,
                o.clauses,
                t.elapsed()
            );
        }
    }
    set_order_fixing(true);
}
