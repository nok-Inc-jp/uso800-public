//! unsat core の検算。CNF の作り方（極性・セレクタの扱い）や core の求め方を変えても、
//! 出てくる core が本当に矛盾していて、最小を名乗るものは最小であることを、全題材で確かめる。
//!
//! core の要素は CNF が変われば違う集まりになってよい（最小の core は 1 つとは限らない）。
//! だから「前と同じ core か」ではなく、次の性質を見る（`Prepared::audit_core`）:
//! - core の要素だけを課して解き直すと UNSAT（本当に矛盾している）
//! - `minimal` なら、どの要素を 1 つ外しても SAT（最小）
//! - `must` はそれだけを外すと SAT になり、`may` は外してもまだ UNSAT
//!
//! 対称性の除去の有効・無効の両方で調べる。

use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn uso_files_in(dir: &str, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut v: Vec<_> = rd
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    v.sort();
    out.extend(v);
}

fn spec_files() -> Vec<std::path::PathBuf> {
    let base = format!("{}/tests", env!("CARGO_MANIFEST_DIR"));
    let mut out = Vec::new();
    // debug ビルドでは重い題材（古典・整数）を飛ばす。全部は `--release` で回す
    let heavy: &[&str] = if cfg!(debug_assertions) {
        &[]
    } else {
        &["alloy_classics", "int_specs"]
    };
    for d in [
        "specs",
        "example_specs",
        "string_specs",
        "temporal_specs",
        "inductive",
    ]
    .iter()
    .chain(heavy)
    {
        uso_files_in(&format!("{base}/{d}"), &mut out);
    }
    uso_files_in(
        &format!("{}/../../examples", env!("CARGO_MANIFEST_DIR")),
        &mut out,
    );
    out
}

#[test]
fn every_core_is_sound_and_minimal_when_claimed() {
    let (mut audited, mut minimal, mut skipped) = (0, 0, 0);
    let mut failures: Vec<String> = Vec::new();
    for path in spec_files() {
        let name = path.display().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let loaded = typeck::load(&name, &src);
        if loaded.has_errors() {
            continue;
        }
        let Some(model) = loaded.model else {
            continue;
        };
        let syms: &[bool] = if cfg!(debug_assertions) {
            &[true]
        } else {
            &[true, false]
        };
        for &sym in syms {
            let mut m = model.clone();
            m.options.symmetry = sym;
            for i in 0..m.commands.len() {
                let Some(p) = prepare_command(&m, i) else {
                    continue;
                };
                let mut b = BatSatBackend::new();
                let o = p.solve(&mut b);
                if !matches!(o.kind, OutcomeKind::Unsat) {
                    continue;
                }
                let Some(core) = &o.core else {
                    skipped += 1;
                    continue;
                };
                audited += 1;
                minimal += usize::from(core.minimal);
                if let Err(e) = p.audit_core::<BatSatBackend>(core) {
                    failures.push(format!("{name} #{i} symmetry={sym}: {e}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // 検算の対象が十分にあること（題材が読めていない、を見逃さない）
    let (want_audited, want_minimal) = if cfg!(debug_assertions) {
        (30, 20)
    } else {
        (100, 50)
    };
    assert!(audited >= want_audited, "検算した core が少ない: {audited}");
    assert!(minimal >= want_minimal, "最小の core が少ない: {minimal}");
    eprintln!("core 検算: {audited} 個（最小 {minimal}、core なし {skipped}）");
}
