//! `tests/typeck_errors/*.uso` の先頭行 `// expect: E03xx, ...` と、診断のコードが一致すること。

use uso800_core::typeck::load;

#[test]
fn error_files_report_exactly_the_expected_codes() {
    let dir = format!("{}/tests/typeck_errors", env!("CARGO_MANIFEST_DIR"));
    let mut n = 0;
    let mut seen = std::collections::BTreeSet::new();
    for ent in std::fs::read_dir(&dir).unwrap() {
        let path = ent.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("uso") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        let first = src.lines().next().unwrap();
        let list = first
            .strip_prefix("// expect:")
            .unwrap_or_else(|| panic!("{path:?}: 先頭行が expect でない"));
        let mut want: Vec<String> = list
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        want.sort();
        let l = load(path.to_str().unwrap(), &src);
        assert!(
            !l.parsed.has_errors(),
            "{path:?}: 構文エラー {:#?}",
            l.parsed.diagnostics
        );
        let mut got: Vec<String> = l.diagnostics.iter().map(|d| d.code.to_string()).collect();
        got.sort();
        assert_eq!(got, want, "{path:?}: {:#?}", l.diagnostics);
        seen.extend(got);
        n += 1;
    }
    assert!(n >= 15, "エラーファイルが少ない: {n}");
    for c in [
        "E0301", "E0302", "E0303", "E0304", "E0305", "E0306", "E0307", "E0308", "E0309", "E0310",
        "E0311", "E0312", "E0313", "E0314", "E0315", "E0316", "E0317", "E0340", "E0341", "E0390",
        "E0410", "E0420",
    ] {
        assert!(seen.contains(c), "{c} を出すファイルがない");
    }
}
