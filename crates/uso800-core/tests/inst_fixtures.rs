//! 部分インスタンス（`inst`。Round 26）の題材（`tests/inst_specs/*.uso`）。各コマンドの状態が
//! ファイルの `// expect: …` と一致すること、評価器の自己検査が通ること、
//! 対称性の除去の有無で同じ答えになることを確かめる。

use uso800_core::result::status_of_meta;
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

#[test]
fn fixtures_match_their_expected_statuses() {
    let dir = format!("{}/tests/inst_specs", env!("CARGO_MANIFEST_DIR"));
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
        let expect: Vec<String> = src
            .lines()
            .find_map(|l| l.strip_prefix("// expect:"))
            .expect("expect の行")
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        let l = typeck::load(&f.display().to_string(), &src);
        assert!(!l.has_errors(), "{}: {:?}", f.display(), l.diagnostics);
        let m = l.model.unwrap();
        assert_eq!(m.commands.len(), expect.len(), "{}", f.display());
        for sym in [true, false] {
            let mut m = m.clone();
            m.options.symmetry = sym;
            for (i, want) in expect.iter().enumerate() {
                let p = prepare_command(&m, i).unwrap();
                let mut b = BatSatBackend::new();
                let o = p.solve(&mut b);
                assert!(
                    !matches!(o.kind, OutcomeKind::Internal(_)),
                    "{} コマンド {i}: 自己検査の失敗",
                    f.display()
                );
                let got = status_of_meta(&p.meta, &o.kind);
                assert_eq!(
                    got.as_str(),
                    want,
                    "{} コマンド {i}（symmetry = {sym}）",
                    f.display()
                );
                commands += 1;
            }
        }
    }
    assert!(commands >= 32);
}
