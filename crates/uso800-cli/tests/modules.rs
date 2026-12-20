//! CLI とモジュール（`open`。Round 16）。MCP と同じ解決をすること（MCP 側は `crates/uso800-mcp/tests/modules.rs`）。

use std::process::{Command, Output};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn case(rel: &str) -> String {
    format!(
        "{}/../uso800-core/tests/modules/{rel}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn json_of(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "JSON ではありません: {e}\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn statuses(v: &serde_json::Value) -> Vec<String> {
    let all: Vec<&serde_json::Value> = match v {
        serde_json::Value::Array(a) => a.iter().collect(),
        o => vec![o],
    };
    all.iter()
        .map(|x| x["status"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn relative_open_from_any_directory() {
    // 別のフォルダから実行しても、仕様のファイルからの相対で解決する
    let out = bin()
        .args(["check", &case("relative/main.uso"), "--json"])
        .current_dir(std::env::temp_dir())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(statuses(&json_of(&out)), ["ok", "ok"]);
    let out = bin()
        .args(["check", &case("param/main.uso"), "--json"])
        .output()
        .unwrap();
    assert_eq!(statuses(&json_of(&out)), ["ok", "ok", "ok"]);
    // run も同じ
    let out = bin()
        .args(["run", &case("alias/main.uso"), "--json"])
        .output()
        .unwrap();
    assert_eq!(statuses(&json_of(&out)), ["sat"]);
}

#[test]
fn module_errors_are_spec_errors() {
    for (rel, code) in [
        ("missing/main.uso", "E0801"),
        ("cycle/main.uso", "E0802"),
        ("clash/main.uso", "E0803"),
        ("bad_alias/main.uso", "E0804"),
        ("private_bad/main.uso", "E0805"),
        ("args/main.uso", "E0806"),
        ("misplaced/main.uso", "E0807"),
        ("ambiguous/main.uso", "E0809"),
    ] {
        let out = bin()
            .args(["check", &case(rel), "--json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{rel}");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(code), "{rel}: {text}");
        // 日本語の表示にも出る
        let out = bin()
            .args(["check", &case(rel), "--plain"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(code), "{rel}: {text}");
    }
}

#[test]
fn stdlib_needs_no_files() {
    let dir = std::env::temp_dir().join(format!("uso800-cli-mod-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("t.uso");
    std::fs::write(
        &f,
        "open util/ordering[A]\nsig A {}\ncheck { some A implies lt[first, last] or first = last } for 3\n",
    )
    .unwrap();
    let out = bin()
        .args(["check", f.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert_eq!(statuses(&json_of(&out)), ["ok"]);
    std::fs::remove_dir_all(&dir).ok();
}
