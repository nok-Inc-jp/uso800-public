//! 診断 JSON の形（docs/spec/counterexample-json.md の 3 章）。

use serde_json::json;
use uso800_syntax::parse;

#[test]
fn diagnostic_json_shape_with_fix() {
    let src = "// 日本語\nfact Foo { }\n";
    let p = parse("a/b.uso", src);
    assert_eq!(p.diagnostics.len(), 1);
    let v = serde_json::to_value(p.diagnostics[0].to_json(&p.line_index, "a/b.uso")).unwrap();
    let span = json!({ "file": "a/b.uso", "line": 2, "col": 1, "end_line": 2, "end_col": 4 });
    assert_eq!(
        v,
        json!({
            "code": "E0501",
            "severity": "error",
            "message": "`fact` は使えません。最初の状態だけなら `init`、すべての状態なら `invariant` を使ってください",
            "message_en": "`fact` is not allowed; use `init` (initial state only) or `invariant` (all states)",
            "span": span,
            "expected": "`init` or `invariant`",
            "found": "`fact`",
            "fix": {
                "span": span,
                "replacement": "invariant",
                "title": "`fact` を `invariant` に置き換える"
            }
        })
    );
}

#[test]
fn optional_fields_are_omitted_and_severity_is_lowercase() {
    let p = parse("w.uso", "sig user {}");
    let v = serde_json::to_value(p.diagnostics[0].to_json(&p.line_index, "w.uso")).unwrap();
    assert_eq!(v["severity"], "warning");
    assert_eq!(v["code"], "E0204");
    let obj = v.as_object().unwrap();
    assert!(!obj.contains_key("expected"));
    assert!(!obj.contains_key("found"));
    assert!(!obj.contains_key("fix"));
    assert_eq!(v["span"]["col"], 5);
    assert_eq!(v["span"]["end_col"], 8);
}
