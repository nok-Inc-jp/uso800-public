//! ソースの大きさの上限 16 MB（Round 24）。`source`（テキスト）でも `path`（ファイル）でも断る。
//! 大きな JSON を stdio で往復すると遅いので、エンジンを直接呼ぶ。

use uso800_mcp::engine::{CheckArgs, Engine, SourceArgs};

#[test]
fn inline_source_over_16_mb_is_rejected() {
    let big = " ".repeat(16 * 1024 * 1024 + 1);
    let r = Engine::new().parse(&SourceArgs {
        source: Some(big),
        path: None,
    });
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"][0]["code"], "E0003");
    assert!(
        v["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("16 MB")
    );
    assert!(
        v["diagnostics"][0]["message_en"]
            .as_str()
            .unwrap()
            .contains("16 MB")
    );
}

#[test]
fn source_of_exactly_16_mb_is_read() {
    let ok = " ".repeat(16 * 1024 * 1024);
    let r = Engine::new().parse(&SourceArgs {
        source: Some(ok),
        path: None,
    });
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["ok"], true, "{v}");
}

#[test]
fn file_over_16_mb_is_rejected() {
    let p = std::env::temp_dir().join(format!("uso800-mcp-big-{}.uso", std::process::id()));
    std::fs::write(&p, vec![b' '; 16 * 1024 * 1024 + 1]).unwrap();
    let r = Engine::new().check(&CheckArgs {
        path: Some(p.to_str().unwrap().to_string()),
        ..Default::default()
    });
    let _ = std::fs::remove_file(&p);
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"][0]["code"], "E0003", "{v}");
}
