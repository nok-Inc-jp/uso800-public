//! 最小の反例・例（`minimize`・`maximize`。Round 26）の題材（`tests/minimize_specs/*.uso`）。各コマンドの状態が
//! `// expect: …`、最小化した目的の値が `// value: …`（コマンドごとに `;` 区切り、項目は `,` 区切り、なしは `-`）と
//! 一致すること、最適が確かめられている（`proven`）こと、対称性の除去の有無で同じ答えになることを確かめる。

use uso800_core::result::status_of_meta;
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

#[test]
fn fixtures_match_their_expected_values() {
    let dir = format!("{}/tests/minimize_specs", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    assert!(files.len() >= 3);
    let mut commands = 0;
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        let header = |key: &str| -> Vec<String> {
            src.lines()
                .find_map(|l| l.strip_prefix(key))
                .unwrap_or_else(|| panic!("{} の行がありません", key))
                .split(if key == "// value:" { ';' } else { ',' })
                .map(|s| s.trim().to_string())
                .collect()
        };
        let expect = header("// expect:");
        let values = header("// value:");
        let l = typeck::load(&f.display().to_string(), &src);
        assert!(!l.has_errors(), "{}: {:?}", f.display(), l.diagnostics);
        let m = l.model.unwrap();
        assert_eq!(m.commands.len(), expect.len(), "{}", f.display());
        assert_eq!(m.commands.len(), values.len(), "{}", f.display());
        for sym in [true, false] {
            let mut m = m.clone();
            m.options.symmetry = sym;
            for (i, want) in expect.iter().enumerate() {
                let p = prepare_command(&m, i).unwrap();
                let mut b = BatSatBackend::new();
                let o = p.solve(&mut b);
                assert!(
                    !matches!(o.kind, OutcomeKind::Internal(_)),
                    "{} コマンド {i}: 自己検査の失敗 {:?}",
                    f.display(),
                    o.kind
                );
                let got = status_of_meta(&p.meta, &o.kind);
                assert_eq!(
                    got.as_str(),
                    want,
                    "{} コマンド {i}（symmetry = {sym}）",
                    f.display()
                );
                let want_v = &values[i];
                match (&o.minimized, want_v.as_str()) {
                    (None, "-") => {}
                    (Some(mi), v) if v != "-" => {
                        let want: Vec<i64> =
                            v.split(',').map(|x| x.trim().parse().unwrap()).collect();
                        assert_eq!(
                            mi.value,
                            want,
                            "{} コマンド {i}（symmetry = {sym}）",
                            f.display()
                        );
                        assert!(
                            mi.proven,
                            "{} コマンド {i}: 最適と確かめていない",
                            f.display()
                        );
                    }
                    (got, want) => panic!(
                        "{} コマンド {i}: minimized = {got:?}、期待は {want}",
                        f.display()
                    ),
                }
                commands += 1;
            }
        }
    }
    assert!(commands >= 24, "{commands}");
}
