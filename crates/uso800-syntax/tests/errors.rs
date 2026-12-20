//! tests/errors/*.uso を読み、先頭の `// expect: E0xxx, ...` と診断コードを比べる。

use uso800_syntax::{Severity, codes, parse};

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/errors")
}

fn load(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap()
}

#[test]
fn every_error_file_reports_expected_codes() {
    let mut files: Vec<_> = std::fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "uso"))
        .collect();
    files.sort();
    assert!(files.len() >= 15);
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        let first = src.lines().next().unwrap();
        let want = first
            .strip_prefix("// expect:")
            .unwrap_or_else(|| panic!("{path:?}: 先頭行に // expect: がない"));
        let mut want: Vec<String> = want.split(',').map(|s| s.trim().to_string()).collect();
        want.sort();
        let p = parse(path.to_str().unwrap(), &src);
        let mut got: Vec<String> = p.diagnostics.iter().map(|d| d.code.to_string()).collect();
        got.sort();
        assert_eq!(got, want, "{path:?}: {:#?}", p.diagnostics);
    }
}

#[test]
fn fact_has_fix_to_invariant() {
    let src = load("fact.uso");
    let p = parse("fact.uso", &src);
    let d = &p.diagnostics[0];
    assert_eq!(d.code, codes::FACT_NOT_ALLOWED);
    let fix = d.fix.as_ref().expect("fix がある");
    assert_eq!(fix.replacement, "invariant");
    assert_eq!(&src[fix.span.start..fix.span.end], "fact");
    assert!(d.message.contains("init") && d.message.contains("invariant"));
    // invariant として読み続ける
    assert!(matches!(
        p.file.decls[0].kind,
        uso800_syntax::ast::DeclKind::Invariant { .. }
    ));
    assert_eq!(p.file.decls.len(), 2);
    let j = d.to_json(&p.line_index, "fact.uso");
    assert_eq!((j.span.line, j.span.col, j.span.end_col), (2, 1, 4));
}

#[test]
fn unicode_arrow_has_fix_and_parse_continues() {
    let src = load("unicode_arrow.uso");
    let p = parse("x.uso", &src);
    assert_eq!(p.diagnostics.len(), 1);
    let d = &p.diagnostics[0];
    let fix = d.fix.as_ref().unwrap();
    assert_eq!(fix.replacement, "->");
    assert_eq!(&src[fix.span.start..fix.span.end], "→");
    // 置き換えたトークンで読み進めるので、式は矢印として読める。
    use uso800_syntax::ast::DeclKind;
    let DeclKind::Pred(pd) = &p.file.decls[1].kind else {
        panic!()
    };
    assert!(pd.body.exprs[0].to_sexp().contains("(-> (. a f) a)"));
}

#[test]
fn columns_count_chars_not_bytes() {
    // 日本語の文字列のあとの `∧` は 20 桁目（バイトなら 26 桁目）。
    let src = load("unicode_and.uso");
    let p = parse("x.uso", &src);
    let j = p.diagnostics[0].to_json(&p.line_index, "x.uso");
    assert_eq!(
        (j.span.line, j.span.col, j.span.end_line, j.span.end_col),
        (2, 20, 2, 20)
    );
    assert_eq!(j.fix.as_ref().unwrap().replacement, "and");
    assert_eq!(p.diagnostics.len(), 1);
}

#[test]
fn missing_brace_position() {
    let p = parse("x.uso", &load("missing_brace.uso"));
    let d = &p.diagnostics[0];
    let j = d.to_json(&p.line_index, "x.uso");
    // 4 行目の `sig` の位置（3 桁の文字）
    assert_eq!((j.span.line, j.span.col, j.span.end_col), (4, 1, 3));
    assert!(d.expected.as_deref().unwrap().contains('}'));
    assert_eq!(d.found.as_deref(), Some("`sig`"));
    // 次の宣言は読めている
    assert_eq!(p.file.decls.len(), 1);
}

#[test]
fn recovery_reports_both_independent_errors() {
    let src = load("two_errors.uso");
    let p = parse("x.uso", &src);
    let errs: Vec<_> = p.diagnostics.iter().filter(|d| d.is_error()).collect();
    assert_eq!(errs.len(), 2);
    let l1 = p.line_index.resolve(errs[0].span).line;
    let l2 = p.line_index.resolve(errs[1].span).line;
    assert_eq!((l1, l2), (2, 4));
    // 間にある正しい宣言は読めている
    use uso800_syntax::ast::DeclKind;
    let sigs = p
        .file
        .decls
        .iter()
        .filter(|d| matches!(d.kind, DeclKind::Sig(_)))
        .count();
    assert_eq!(sigs, 2);
}

#[test]
fn warnings_do_not_count_as_errors() {
    let p = parse("x.uso", &load("lowercase_sig.uso"));
    assert!(!p.has_errors());
    assert!(
        p.diagnostics
            .iter()
            .all(|d| d.severity == Severity::Warning)
    );
}

#[test]
fn diagnostic_cap_is_100() {
    let src = "@ ".repeat(500);
    let p = parse("x.uso", &src);
    assert!(p.diagnostics.len() <= 100);
    assert!(!p.diagnostics.is_empty());
    let src = "pred P { = }\n".repeat(300);
    let p = parse("x.uso", &src);
    assert!(p.diagnostics.len() <= 100);
}

#[test]
fn check_with_name_and_body_says_only_one_is_allowed() {
    // `check 名前 { … }` は、名前か `{ 式 }` のどちらか 1 つだけ、と言う
    let p = parse(
        "c.uso",
        "sig A {}\nassert P { some A }\ncheck P { some A } for 3\n",
    );
    let d = &p.diagnostics[0];
    assert_eq!(d.code, codes::UNEXPECTED_TOKEN);
    assert!(d.message.contains("どちらか 1 つだけ"), "{}", d.message);
    // ふつうの宣言の誤りでは、宣言の一覧に inst・module・open も出す
    let p = parse("d.uso", "sig A {}\nfor 3\n");
    let m = &p.diagnostics[0].message;
    assert!(
        m.contains("`inst`") && m.contains("`module`") && m.contains("`open`"),
        "{m}"
    );
}
