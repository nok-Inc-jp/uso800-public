//! Round 64（U1）: 引数の組ごとの `fair action` に整数の引数があると、組の数だけ公平性の条件が付いて
//! 検査が重くなる（CNF の大きさは `fair any` とほぼ同じで、重いのは求解）。警告 E0424 で知らせる。
//! 組の数が少ない（8 未満）ときと `fair any` のときは出さない。答えは警告の有無で変わらない。

use std::process::Command;

fn spec(fair: &str, bits: u32) -> String {
    format!(
        "one sig S {{ var t: one Int }}\ninit {{ S.t = 0 }}\n\
         {fair} action step[v: Int] {{ v >= 0 and v <= 2 and S.t' = v }}\n\
         assert Bounded {{ always (S.t >= 0 and S.t <= 2) }}\n\
         check Bounded for 1 S, 4 steps, {bits} bits\n"
    )
}

fn run(text: &str) -> serde_json::Value {
    let dir = std::env::temp_dir().join(format!("uso800-r64-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("s{}.uso", text.len() + text.matches("any").count()));
    std::fs::write(&p, text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["check", p.to_str().unwrap(), "--json", "--no-vacuity"])
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!("{e}: {}", String::from_utf8_lossy(&out.stdout));
    })
}

fn codes(v: &serde_json::Value) -> Vec<String> {
    v["diagnostics"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| d["code"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn many_int_tuples_warn_and_keep_the_answer() {
    let per = run(&spec("fair", 4)); // v は 16 通り
    let any = run(&spec("fair any", 4));
    assert!(codes(&per).contains(&"E0424".to_string()), "{per}");
    assert!(!codes(&any).contains(&"E0424".to_string()), "{any}");
    assert_eq!(per["status"], any["status"]);
    assert_eq!(per["result"]["kind"], any["result"]["kind"]);
}

#[test]
fn few_int_tuples_do_not_warn() {
    let per = run(&spec("fair", 3)); // v は 8 通り（8 以上で警告）
    assert!(codes(&per).contains(&"E0424".to_string()), "{per}");
    let few = run(&spec("fair", 2)); // 4 通り
    assert!(!codes(&few).contains(&"E0424".to_string()), "{few}");
}
