//! `--timeout`（SAT の時間の上限）と、ソースファイルの大きさの上限 16 MB（Round 24）。

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn run(args: &[&str]) -> (Output, String, String) {
    let out = bin().args(args).output().unwrap();
    let o = String::from_utf8_lossy(&out.stdout).into_owned();
    let e = String::from_utf8_lossy(&out.stderr).into_owned();
    (out, o, e)
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn perm() -> String {
    format!("{}/../../examples/perm.uso", env!("CARGO_MANIFEST_DIR"))
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-timeout-size-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

// ---- --timeout ----

#[test]
fn hard_run_times_out_with_exit_3_and_says_the_scope() {
    let t = Instant::now();
    let (out, o, _) = run(&[
        "run",
        &fixture("hard_ramsey.uso"),
        "--timeout",
        "0.5",
        "--json",
    ]);
    assert!(t.elapsed() < Duration::from_secs(30), "{:?}", t.elapsed());
    assert_eq!(out.status.code(), Some(3), "{o}");
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["status"], "timeout");
    assert_eq!(v["bounds"]["scopes"]["N"], 17);
    assert_eq!(v["bounds"]["complete"], false);
    let d = &v["diagnostics"][0];
    assert_eq!(d["code"], "E0902");
    assert!(d["message"].as_str().unwrap().contains("0.5 秒"), "{d}");
    assert!(d["message_en"].as_str().unwrap().contains("0.5 s"), "{d}");
}

#[test]
fn timeout_text_output_shows_the_range() {
    let (out, o, _) = run(&[
        "run",
        &fixture("hard_ramsey.uso"),
        "--timeout=0.5",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}");
    assert!(o.contains("タイムアウト"), "{o}");
    assert!(o.contains("スコープ: N 17"), "{o}");
}

#[test]
fn timeout_applies_per_command_and_all_takes_the_highest_code() {
    // easy な check と hard な run が混ざる仕様。--all の終了コードは 3（上限）
    let p = tmp("mixed.uso");
    let mut s = std::fs::read_to_string(fixture("hard_ramsey.uso")).unwrap();
    s.push_str("sig A {}\ncheck { all a: A | a in A } for 3 A\n");
    std::fs::write(&p, s).unwrap();
    let (out, o, _) = run(&[
        "check",
        p.to_str().unwrap(),
        "--all",
        "--timeout",
        "0.5",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}");
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    let st: Vec<&str> = v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(st, ["timeout", "ok"], "{o}");
    assert_eq!(v["summary"]["limit"], 1);
}

#[test]
fn small_spec_is_unchanged_without_and_with_a_long_timeout() {
    let plain = run(&["check", &perm(), "--json"]);
    let limited = run(&["check", &perm(), "--json", "--timeout", "60"]);
    assert_eq!(plain.0.status.code(), Some(1));
    assert_eq!(limited.0.status.code(), Some(1));
    let strip = |s: &str| {
        let mut v: serde_json::Value = serde_json::from_str(s).unwrap();
        // 実行時間だけ違ってよい
        fn drop_ms(v: &mut serde_json::Value) {
            match v {
                serde_json::Value::Object(m) => {
                    m.remove("translate_ms");
                    m.remove("solve_ms");
                    m.values_mut().for_each(drop_ms);
                }
                serde_json::Value::Array(a) => a.iter_mut().for_each(drop_ms),
                _ => {}
            }
        }
        drop_ms(&mut v);
        v
    };
    assert_eq!(strip(&plain.1), strip(&limited.1));
}

#[test]
fn test_command_accepts_timeout() {
    let (out, _, _) = run(&["test", &perm(), "--timeout", "60"]);
    assert!(out.status.code().is_some_and(|c| c < 2));
}

#[test]
fn bad_timeout_values_are_usage_errors() {
    for bad in ["0", "-1", "abc", "inf", "nan"] {
        let (out, _, e) = run(&["check", &perm(), "--timeout", bad]);
        assert_eq!(out.status.code(), Some(64), "{bad}: {e}");
        assert!(e.contains("--timeout"), "{bad}: {e}");
    }
    let (out, _, e) = run(&["check", &perm(), "--timeout"]);
    assert_eq!(out.status.code(), Some(64), "{e}");
}

#[cfg(feature = "cadical")]
#[test]
fn cadical_hard_run_times_out_and_certify_does_not_panic() {
    // CaDiCaL でも重いもの（R(4,4) = 18）。翻訳に時間がかかるので、期限は翻訳のあいだに切れることもある
    let (out, o, e) = run(&[
        "run",
        &fixture("hard_ramsey44.uso"),
        "--solver",
        "cadical",
        "--timeout",
        "0.5",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}{e}");
    assert!(o.contains("\"status\": \"timeout\""), "{o}");
    // check に --certify をつけても、時間切れなら証明書はなく、落ちない
    let (out, o, e) = run(&[
        "check",
        &fixture("hard_ramsey44.uso"),
        "--solver",
        "cadical",
        "--certify",
        "--timeout",
        "0.5",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(3), "{o}{e}");
    assert!(o.contains("\"status\": \"timeout\""), "{o}");
}

// ---- ソースの大きさの上限（16 MB） ----

#[test]
fn file_over_16_mib_is_rejected_for_every_spec_command() {
    let p = tmp("big.uso");
    // 16 MiB + 1 バイト（コメントだけの行）
    let mut f = std::fs::File::create(&p).unwrap();
    let line = vec![b'/'; 1023];
    let mut written = 0usize;
    use std::io::Write;
    while written < 16 * 1024 * 1024 + 1 {
        let n = (16 * 1024 * 1024 + 1 - written).min(1024);
        let mut chunk = line.clone();
        chunk.push(b'\n');
        f.write_all(&chunk[..n]).unwrap();
        written += n;
    }
    drop(f);
    assert_eq!(std::fs::metadata(&p).unwrap().len(), 16 * 1024 * 1024 + 1);
    for cmd in ["check", "run", "test", "parse", "eval", "lean"] {
        let (out, _, e) = run(&[cmd, p.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(64), "{cmd}: {e}");
        assert!(e.contains("16 MB"), "{cmd}: {e}");
        assert!(e.contains("大きすぎます"), "{cmd}: {e}");
    }
    let _ = std::fs::remove_file(&p);
}

#[test]
fn file_of_exactly_16_mib_is_accepted() {
    let p = tmp("exact.uso");
    let mut s = String::from("sig A {}\n");
    while s.len() < 16 * 1024 * 1024 - 1 {
        s.push_str("//////////////////////////////////////////////////////////////////////////////////////////////////////\n");
    }
    s.truncate(16 * 1024 * 1024);
    std::fs::write(&p, &s).unwrap();
    let (out, o, e) = run(&["parse", p.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{o}{e}");
    let _ = std::fs::remove_file(&p);
}

#[cfg(unix)]
#[test]
fn dev_zero_is_rejected_quickly() {
    let mut child = bin()
        .args(["check", "/dev/zero"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let t = Instant::now();
    loop {
        if let Some(st) = child.try_wait().unwrap() {
            assert_eq!(st.code(), Some(64));
            break;
        }
        if t.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            panic!("/dev/zero を読み続けた");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("16 MB"), "{e}");
}

#[test]
fn normal_file_still_works_and_missing_file_message_is_unchanged() {
    let (out, _, _) = run(&["parse", &perm()]);
    assert_eq!(out.status.code(), Some(0));
    let (out, _, e) = run(&["check", "/nonexistent/none.uso"]);
    assert_eq!(out.status.code(), Some(64));
    assert!(e.contains("を読めません"), "{e}");
}

#[test]
fn imported_module_over_the_limit_is_an_error() {
    let dir = tmp("mods");
    std::fs::create_dir_all(&dir).unwrap();
    let big = dir.join("big.uso");
    let mut s = String::from("module big\nsig B {}\n");
    s.push_str(&"/".repeat(16 * 1024 * 1024));
    std::fs::write(&big, s).unwrap();
    let main = dir.join("main.uso");
    std::fs::write(&main, "open big\nsig A {}\ncheck { some A } for 2 A\n").unwrap();
    let (out, o, e) = run(&["check", main.to_str().unwrap(), "--plain"]);
    assert_eq!(out.status.code(), Some(2), "{o}{e}");
    assert!(o.contains("大きすぎます"), "{o}{e}");
    let _ = std::fs::remove_dir_all(&dir);
}
