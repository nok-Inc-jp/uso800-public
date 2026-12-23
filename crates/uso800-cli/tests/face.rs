//! 遊び心ありの表示の顔（docs/spec/mcp-cli.md の 1.1.1）。
//! 端末で動かしたときだけの色と「探しています」は、`src/face.rs` の単体テストと手元の確認で見る。

use std::process::Command;

const FACES: [&str; 5] = ["0u0", "0o0", "-u0", "-u-", "-_-"];

fn root(rel: &str) -> String {
    format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn plain_and_json_have_no_faces() {
    let perm = root("examples/perm.uso");
    let order = root("examples/order.uso");
    for args in [
        vec!["check", &perm, "--plain"],
        vec!["check", &perm, "--json"],
        vec!["check", &order, "--cmd", "EveryOrderShips", "--plain"],
        vec!["simulate", &order, "--runs", "5", "--plain"],
        vec!["simulate", &order, "--runs", "5", "--json"],
    ] {
        let (out, err) = run(&args);
        for f in FACES {
            assert!(!out.contains(f), "{args:?}: {f}\n{out}");
            assert!(!err.contains(f), "{args:?}: {f}\n{err}");
        }
    }
}

/// パイプに渡す出力には、制御の文字も「探しています」も入らない。
#[test]
fn piped_output_has_no_control_characters() {
    let perm = root("examples/perm.uso");
    let (out, err) = run(&["check", &perm]);
    assert!(
        out.contains("\n0o0 嘘はっけん！ StaffCannotReadSecret は"),
        "{out}"
    );
    assert!(!out.contains('\x1b'), "{out}");
    assert!(!err.contains('\x1b') && !err.contains("0u0"), "{err}");
}
