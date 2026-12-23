//! 読み手が先に閉じた標準出力（`uso800 … | head`）で、panic のメッセージを出さずに静かに終わる
//! （uso800 で uso800 を検査する中で見つけた: 以前は `failed printing to stdout: Broken pipe` の panic とバックトレースが出た）。

use std::process::{Command, Stdio};

#[test]
fn closed_stdout_does_not_panic() {
    let spec = format!("{}/../../examples/order.uso", env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["check", &spec, "--all", "--plain"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // 子が出力を書き始める前に、読み手の側を閉じる（解くのに時間がかかるので、書くのはこのあと）
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !err.contains("panicked"),
        "panic のメッセージが出ました: {err}"
    );
    assert!(
        !err.contains("stack backtrace"),
        "バックトレースが出ました: {err}"
    );
}
