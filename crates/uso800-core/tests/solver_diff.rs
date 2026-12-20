//! 2 つのソルバー（BatSat と CaDiCaL）の差分テスト。feature `cadical` があるときだけ走る。
//!
//! `tests/*/` の題材（と `examples/`）のすべてのコマンドを、両方のソルバーで解いて、
//!
//! - ステータス（ok / violation / sat / unsat / deadlock / unsupported ...）が一致すること
//! - 時相のコマンドの最短の長さ（最初の解のトレースの状態の数）が一致すること
//! - 解の数（`solve_many` で数えた個数と、尽きたか）が一致すること。`// count:` のある題材は、
//!   書いてある数と一致すること（対称性の除去なし）
//! - unsat core が取れるかどうかが一致すること
//! - CaDiCaL が返した解（反例）を、評価器でもう一度検算して通ること（`solve` の自己検査に加えて明示的に）
//!
//! 実行: `cargo test -p uso800-core --features cadical --test solver_diff`
#![cfg(feature = "cadical")]

use std::path::{Path, PathBuf};

use uso800_core::model::Model;
use uso800_core::result::status_of_meta;
use uso800_core::run::{Outcome, OutcomeKind, prepare_command, prepare_example, prepare_test};
use uso800_core::sat::{BatSatBackend, CadicalBackend};
use uso800_core::typeck;

/// 解の数を数えるときの上限（尽きないものは「上限に達した」ことの一致を見る）。
const COUNT_CAP: usize = 12;

fn tests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    v.sort();
    v
}

fn solve_bat(model: &Model, i: usize) -> (String, Outcome) {
    let p = prepare_command(model, i).unwrap();
    let o = p.solve(&mut BatSatBackend::new());
    (status_of_meta(&p.meta, &o.kind).as_str().to_string(), o)
}

fn solve_cad(model: &Model, i: usize) -> (String, Outcome) {
    let p = prepare_command(model, i).unwrap();
    let o = p.solve(&mut CadicalBackend::new());
    (status_of_meta(&p.meta, &o.kind).as_str().to_string(), o)
}

fn states_of(o: &Outcome) -> Option<usize> {
    match &o.kind {
        OutcomeKind::Sat(s) => s.trace.as_ref().map(|t| t.states.len()),
        _ => None,
    }
}

fn count_bat(model: &Model, i: usize, max: usize) -> (usize, bool) {
    let p = prepare_command(model, i).unwrap();
    let mut n = 0;
    let ex = p.solve_many(&mut BatSatBackend::new(), max, |o| {
        n += usize::from(matches!(o.kind, OutcomeKind::Sat(_)));
    });
    (n, ex)
}

fn count_cad(model: &Model, i: usize, max: usize) -> (usize, bool) {
    let p = prepare_command(model, i).unwrap();
    let mut n = 0;
    let ex = p.solve_many(&mut CadicalBackend::new(), max, |o| {
        n += usize::from(matches!(o.kind, OutcomeKind::Sat(_)));
    });
    (n, ex)
}

/// `// count: 0=16, 2=24` を（番号、値）の並びにする。なければ空。
fn declared_counts(src: &str) -> Vec<(usize, usize)> {
    let Some(line) = src.lines().find_map(|l| l.strip_prefix("// count:")) else {
        return Vec::new();
    };
    line.split(',')
        .map(|p| {
            let (i, n) = p.trim().split_once('=').expect("`番号=値` の形");
            (i.trim().parse().unwrap(), n.trim().parse().unwrap())
        })
        .collect()
}

/// CaDiCaL の解を評価器で検算する。
fn recheck(model: &Model, i: usize, o: &Outcome, tag: &str) {
    let p = prepare_command(model, i).unwrap();
    if let OutcomeKind::Sat(s) = &o.kind {
        let v = match &s.trace {
            Some(t) => p.verify_trace(Some(t), &s.params),
            None => p.verify(&s.instance, &s.params),
        };
        // `check deadlock` の行き止まりは、この口では検算できない（`solve` の自己検査は通っている）
        let v = match v {
            Ok(v) => v,
            Err(e) if e.contains("準備できていない") => return,
            Err(e) => panic!("{tag}: 検算できません: {e}"),
        };
        assert!(
            v.ok,
            "{tag}: CaDiCaL の解が評価器を通りません: {}",
            v.reason
        );
    }
}

/// 1 ファイル分。返すのは（比べたコマンド数、SAT の数、UNSAT の数）。
fn diff_file(path: &Path) -> (usize, usize, usize) {
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    let src = std::fs::read_to_string(path).unwrap();
    let loaded = typeck::load(&name, &src);
    if loaded.has_errors() {
        return (0, 0, 0);
    }
    let Some(model) = loaded.model else {
        return (0, 0, 0);
    };
    let (mut cmds, mut sats, mut unsats) = (0, 0, 0);
    for i in 0..model.commands.len() {
        let tag = format!("{name} コマンド {i}");
        let (sb, ob) = solve_bat(&model, i);
        let (sc, oc) = solve_cad(&model, i);
        assert_eq!(
            sb, sc,
            "{tag}: ステータスが違う（batsat {sb} / cadical {sc}）"
        );
        for (o, who) in [(&ob, "batsat"), (&oc, "cadical")] {
            assert!(
                !matches!(o.kind, OutcomeKind::Internal(_)),
                "{tag}: {who} で内部エラー: {:?}",
                o.kind
            );
        }
        assert_eq!(
            states_of(&ob),
            states_of(&oc),
            "{tag}: 最短のトレースの長さが違う"
        );
        assert_eq!(
            ob.core.is_some(),
            oc.core.is_some(),
            "{tag}: unsat core が取れるかどうかが違う"
        );
        if let (Some(a), Some(b)) = (&ob.core, &oc.core) {
            assert_eq!(
                a.premises_only(),
                b.premises_only(),
                "{tag}: 目標が core に入るかどうかが違う"
            );
        }
        recheck(&model, i, &oc, &tag);
        match &oc.kind {
            OutcomeKind::Sat(_) => {
                sats += 1;
                let (cb, cc) = (
                    count_bat(&model, i, COUNT_CAP),
                    count_cad(&model, i, COUNT_CAP),
                );
                assert_eq!(cb, cc, "{tag}: 解の数（batsat {cb:?} / cadical {cc:?}）");
            }
            OutcomeKind::Unsat => unsats += 1,
            _ => {}
        }
        cmds += 1;
    }
    // `test` と `example` ブロックも、2 つのソルバーで同じ答えになる
    for i in 0..model.tests.len() {
        let p = prepare_test(&model, i).unwrap();
        let a = p.solve(&mut BatSatBackend::new());
        let b = p.solve(&mut CadicalBackend::new());
        let (sa, sb) = (
            status_of_meta(&p.meta, &a.kind),
            status_of_meta(&p.meta, &b.kind),
        );
        assert_eq!(sa, sb, "{name} test {i}");
        assert_eq!(states_of(&a), states_of(&b), "{name} test {i}: 最短の長さ");
        cmds += 1;
    }
    for i in 0..model.examples.len() {
        let p = prepare_example(&model, i).unwrap();
        let a = p.solve(&mut BatSatBackend::new());
        let b = p.solve(&mut CadicalBackend::new());
        let (sa, sb) = (
            status_of_meta(&p.meta, &a.kind),
            status_of_meta(&p.meta, &b.kind),
        );
        assert_eq!(sa, sb, "{name} example {i}");
        cmds += 1;
    }
    // 書いてある解の数（対称性の除去なし）
    let mut off = model.clone();
    off.options.symmetry = false;
    for (i, n) in declared_counts(&src) {
        let (got, exhausted) = count_cad(&off, i, n + 10);
        assert_eq!(got, n, "{name} コマンド {i}: cadical の解の数");
        assert!(
            exhausted,
            "{name} コマンド {i}: cadical の解が尽きていません"
        );
        assert_eq!(
            count_bat(&off, i, n + 10),
            (n, true),
            "{name} コマンド {i}: batsat の解の数"
        );
    }
    (cmds, sats, unsats)
}

fn diff_dir(dir: &Path, skip: &[&str]) {
    let (mut cmds, mut sats, mut unsats, mut files) = (0, 0, 0, 0);
    for f in files_in(dir) {
        let stem = f.file_stem().unwrap().to_string_lossy().to_string();
        if skip.contains(&stem.as_str()) {
            eprintln!("除外 {stem}（重い）");
            continue;
        }
        let (c, s, u) = diff_file(&f);
        cmds += c;
        sats += s;
        unsats += u;
        files += usize::from(c > 0);
    }
    eprintln!(
        "{}: {files} ファイル、{cmds} コマンド（SAT {sats}、UNSAT {unsats}）で一致",
        dir.display()
    );
    assert!(cmds > 0, "{}: 比べたコマンドがありません", dir.display());
}

macro_rules! dirs {
    ($($name:ident => $dir:expr, [$($skip:expr),*]);* $(;)?) => {
        $(
            #[test]
            fn $name() {
                diff_dir(&tests_dir().join($dir), &[$($skip),*]);
            }
        )*
    };
}

dirs! {
    alloy_classics => "alloy_classics", [];
    alloy_trace => "alloy_trace", [];
    specs => "specs", [];
    temporal_specs => "temporal_specs", [];
    inductive => "inductive", [];
    int_specs => "int_specs", [];
    string_specs => "string_specs", [];
    example_specs => "example_specs", [];
}

#[test]
fn examples_dir() {
    diff_dir(&tests_dir().join("../../../examples"), &[]);
}
