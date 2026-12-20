//! Round 116（r91-001）: `trace` のフレーム違反のメッセージに、「自由に変えたい `var` は、操作の中で
//! `x' in T` のように触れれば、枠から外れる」の一文を足した。判定・終了コードは変えない。

use std::process::Command;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r116-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SPEC: &str = "one sig S { var a: one Int, var b: one Int }\ninit { S.a = 0 and S.b = 0 }\naction bump { S.a' = plus[S.a, 1] }\n";
const LOG: &str = r#"{"sigs":{"S":["s"]},"states":[{"a":[["s",0]],"b":[["s",0]]},{"a":[["s",1]],"b":[["s",1]]}]}"#;

fn trace(json: bool) -> (i32, String) {
    let spec = tmp("s.uso", SPEC);
    let log = tmp("l.json", LOG);
    let mut args = vec!["trace", &spec, &log];
    if json {
        args.push("--json");
    } else {
        args.push("--plain");
    }
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(&args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        format!(
            "{}{}",
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap()
        ),
    )
}

#[test]
fn frame_violation_message_says_how_to_free_a_var() {
    let (code, all) = trace(false);
    assert!(all.contains("フレーム違反"), "{all}");
    assert!(
        all.contains(
            "自由に変えたい `var` は、操作の中で `x' in T` のように触れれば、枠から外れます"
        ),
        "{all}"
    );
    // 判定（終了コード）は変えない
    assert_eq!(code, 1, "{all}");
}

#[test]
fn frame_violation_json_has_hint_in_both_languages() {
    let (code, all) = trace(true);
    assert!(all.contains("frame_violated"), "{all}");
    assert!(all.contains("x' in T"), "{all}");
    assert!(
        all.contains("\"status\": \"diverges\"") || all.contains("\"status\":\"diverges\""),
        "{all}"
    );
    assert_eq!(code, 1, "{all}");
}
