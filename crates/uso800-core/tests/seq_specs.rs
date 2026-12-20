//! `tests/seq_specs/*.uso` の小さな仕様。各ファイルの先頭コメント
//! `// expect: ok, violation, sat, unsat` が、コマンドを並べた順の期待するステータス。
//! 列（seq）を使う仕様（整数の添字）。どのコマンドの結果にも、ビット幅と範囲の警告 E0330 が付くこと、
//! 自己検査（評価器による解の検査）が通ること（`internal_error` が出ないこと）も確かめる。

use uso800_core::result::{SourceInfo, Timing, build_result};
use uso800_core::run::prepare_command;
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn expectations(src: &str) -> Vec<String> {
    let line = src
        .lines()
        .find_map(|l| l.strip_prefix("// expect:"))
        .expect("`// expect:` の行がありません");
    line.split(',').map(|s| s.trim().to_string()).collect()
}

#[test]
fn all_specs_match_their_expectations() {
    let dir = format!("{}/tests/seq_specs", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    assert!(files.len() >= 2, "仕様が少なすぎます: {}", files.len());
    let mut failures = Vec::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let loaded = typeck::load(&name, &src);
        assert!(
            !loaded.has_errors(),
            "{name}: 型検査のエラー: {:?}",
            loaded.diagnostics
        );
        let model = loaded.model.unwrap();
        let want = expectations(&src);
        if want.len() != model.commands.len() {
            failures.push(format!(
                "{name}: 期待 {} 個、コマンド {} 個",
                want.len(),
                model.commands.len()
            ));
            continue;
        }
        for (i, w) in want.iter().enumerate() {
            let p = prepare_command(&model, i).unwrap();
            let mut b = BatSatBackend::new();
            let o = p.solve(&mut b);
            let r = build_result(
                &p,
                &o,
                &SourceInfo {
                    file: &name,
                    text: &src,
                },
                "batsat",
                Timing::default(),
            );
            let got = r.status.as_str();
            if !r.diagnostics.iter().any(|d| d.code == "E0330") {
                failures.push(format!("{name} コマンド {i}: 警告 E0330 がない"));
            }
            if got != w {
                failures.push(format!(
                    "{name} コマンド {i}: 期待 {w}、結果 {got} {:?}",
                    r.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
