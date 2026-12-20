//! 長い左結合の鎖（`x + x + …`）の式で、CLI のスタックがあふれないこと（bugs.md の B22）。
//! CLI は本体を大きなスタックのスレッドで動かすので、`ulimit -s` を小さくしても落ちない。

use std::process::Command;

fn spec(n: usize) -> String {
    let chain = vec!["x"; n].join(" + ");
    format!("sig A {{}}\ncheck {{ let x = A | {chain} = A }} for 2\n")
}

#[test]
fn long_chain_with_small_ulimit_stack() {
    let dir = std::env::temp_dir().join(format!("uso800-deep-chain-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("chain.uso");
    std::fs::write(&file, spec(950)).unwrap();
    let bin = env!("CARGO_BIN_EXE_uso800");
    for cmd in ["parse", "check"] {
        // 本体のスレッドのスタックを 2 MiB に絞る（以前はここであふれて SIGABRT）
        let out = Command::new("sh")
            .arg("-c")
            .arg(format!(
                "ulimit -s 2048 && exec '{bin}' {cmd} '{}' --plain",
                file.display()
            ))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{cmd}: {:?}\n{}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
