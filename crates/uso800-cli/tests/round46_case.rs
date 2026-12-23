//! Round 46（ある事例の検査）で見つけた uso800 の小さな誤りの回帰テスト。
//! R1: 時相でない `check`（整数を 3 つ量化する表明を 8 bits で）が「翻訳する式が多すぎます」で止まるとき、
//!     メッセージが「時相演算子の入れ子と steps が大きすぎます」とだけ言って、原因の整数の量化（bits・変数の数）に触れなかった。

use std::process::Command;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r46-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

#[test]
fn work_limit_message_names_integer_quantification() {
    // 3 つの整数を 8 bits で量化（1600 万通り）。debug のビルドでも 1 分未満で上限に当たる
    let f = tmp(
        "three_ints.uso",
        "assert T { all a, b, c: Int | plus[plus[a, b], c] = plus[a, plus[b, c]] }\ncheck T for 8 bits\n",
    );
    let (_code, s) = run(&["check", &f, "--plain", "--no-vacuity"]);
    assert!(s.contains("E0901"), "{s}");
    assert!(s.contains("整数の量化"), "整数の量化に触れる: {s}");
    assert!(s.contains("bits"), "bits を小さくする案内がある: {s}");
}
