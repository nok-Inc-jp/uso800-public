//! `example` の実行（`tests/example_specs/*.uso`）。
//!
//! 先頭のコメントで読み方を決める。
//!
//! - `// expect-examples: pass, fail, ...` `example` を並べた順の合否
//! - `// core <名前>: a; b` 不合格の example の unsat core（must と may）に、これらの `decl` が入っている
//!
//! どの example も、対称性の除去の設定（`option symmetry`）によらず同じ答えになること、
//! 自己検査（`internal_error`）に失敗しないこと、結果 JSON の `outcome` が `skipped` にならないことも確かめる。

mod common;

use serde_json::Value;
use uso800_core::result::{SourceInfo, build_test_entry};
use uso800_core::run::{OutcomeKind, prepare_example};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn files() -> Vec<std::path::PathBuf> {
    let dir = format!("{}/tests/example_specs", env!("CARGO_MANIFEST_DIR"));
    let mut v: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    v.sort();
    v
}

fn entry_json(model: &uso800_core::model::Model, name: &str, src: &str, i: usize) -> Value {
    let p = prepare_example(model, i).unwrap();
    let o = p.solve(&mut BatSatBackend::new());
    assert!(
        !matches!(o.kind, OutcomeKind::Internal(_)),
        "{name} #{i}: 自己検査に失敗 {:?}",
        o.kind
    );
    let e = build_test_entry(
        &p,
        &o,
        &SourceInfo {
            file: name,
            text: src,
        },
    );
    serde_json::to_value(e).unwrap()
}

#[test]
fn every_example_spec_matches_its_expectations() {
    let all = files();
    assert!(all.len() >= 4, "仕様が少なすぎます");
    let mut failures = Vec::new();
    let mut total = 0;
    for path in all {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let loaded = typeck::load(&name, &src);
        assert!(!loaded.has_errors(), "{name}: {:?}", loaded.diagnostics);
        let model = loaded.model.unwrap();
        let want: Vec<String> = src
            .lines()
            .find_map(|l| l.strip_prefix("// expect-examples:"))
            .unwrap_or_else(|| panic!("{name}: expect-examples がありません"))
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        assert_eq!(want.len(), model.examples.len(), "{name}: example の数");
        for (i, w) in want.iter().enumerate() {
            total += 1;
            let v = entry_json(&model, &name, &src, i);
            let ex = &model.examples[i].name;
            if v["expect"] != "example" || v["name"] != ex.as_str() {
                failures.push(format!("{name} {ex}: expect・name が違います: {v}"));
            }
            if v["outcome"] != w.as_str() {
                failures.push(format!(
                    "{name} {ex}: 期待 {w}、結果 {} {}",
                    v["outcome"], v["diagnostics"]
                ));
                continue;
            }
            // pass は status sat、fail は status unsat
            let status = if w == "pass" { "sat" } else { "unsat" };
            if v["status"] != status {
                failures.push(format!("{name} {ex}: status は {status} のはず: {v}"));
            }
            // 対称性の除去の設定によらない
            for on in [true, false] {
                let mut m = model.clone();
                m.options.symmetry = on;
                let v2 = entry_json(&m, &name, &src, i);
                if v2["outcome"] != v["outcome"] {
                    failures.push(format!("{name} {ex}: symmetry={on} で答えが変わった"));
                }
            }
            // 不合格の core
            let prefix = format!("// core {ex}:");
            if let Some(line) = src.lines().find_map(|l| l.strip_prefix(prefix.as_str())) {
                let decls: Vec<String> = ["must", "may"]
                    .iter()
                    .flat_map(|k| {
                        v["core"][k]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|x| x["decl"].as_str().map(str::to_string))
                    })
                    .collect();
                for d in line.split(';').map(str::trim) {
                    if !decls.iter().any(|x| x == d) {
                        failures.push(format!(
                            "{name} {ex}: core に「{d}」がありません: {decls:?}"
                        ));
                    }
                }
            }
        }
    }
    assert!(total >= 20, "example が少なすぎます: {total}");
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
