//! どんな入力でも panic しないこと。

use uso800_syntax::parse;

fn load(name: &str) -> String {
    let path = format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn every_prefix_of_examples_parses_without_panic() {
    for name in ["perm.uso", "order.uso"] {
        let src = load(name);
        for (i, _) in src.char_indices().chain(std::iter::once((src.len(), ' '))) {
            let p = parse(name, &src[..i]);
            // 診断の位置も計算できること（JSON 化で panic しない）
            let _ = p.diagnostics_json();
        }
    }
}

#[test]
fn every_suffix_and_garbage_does_not_panic() {
    let src = load("order.uso");
    for (i, _) in src.char_indices().step_by(7) {
        let p = parse("x", &src[i..]);
        let _ = p.diagnostics_json();
    }
    for s in [
        "",
        "{",
        "}",
        "'",
        "`",
        "\"",
        "/*",
        "/",
        "->",
        "<=>",
        "all",
        "all x",
        "all x:",
        "sig",
        "sig A",
        "sig A {",
        "check",
        "check {",
        "run for",
        "run for 3 but",
        "test expect {",
        "example a is { } for {",
        "let",
        "let x",
        "option",
        "fun f[",
        "pred p[x:",
        "((((((",
        "a.(b)",
        "x'''",
        "#",
        "-",
        "- 3",
        "\u{3000}",
        "∀∃→",
        "é",
        "sig A { x: A one",
        "{ x: }",
        "pred P { some }",
        "pred P { all }",
        "pred P { let x = }",
    ] {
        let p = parse("x", s);
        let _ = p.diagnostics_json();
        let p = parse("x", &format!("pred P {{ {s} }}"));
        let _ = p.diagnostics_json();
    }
}

#[test]
fn deep_nesting_is_ok() {
    let src = format!("pred P {{ {}a{} }}", "(".repeat(40), ")".repeat(40));
    let p = parse("x", &src);
    assert!(!p.has_errors());
}

#[test]
fn absurd_nesting_is_an_error_not_a_crash() {
    for open in ["(", "not ", "~", "{", "f[", "a -> "] {
        let src = format!("pred P {{ {} }}", open.repeat(100_000));
        let p = parse("x", &src);
        assert!(p.has_errors());
    }
}
