//! `uso800` コマンドのファジング。サブコマンド・引数・仕様・ログ・写像・テーマを壊して、
//! プロセスとして起動し、終了コード（panic の 101・シグナル・内部エラーの 70）と時間（止まること）を見る。
//!
//! 回し方: `USO800_FUZZ_ITERS=3000 USO800_FUZZ_SEED=9 cargo test -p uso800-cli --release --test fuzz_cli -- --nocapture`。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use uso800_fuzz::corpus::{json_seeds, uso_seeds};
use uso800_fuzz::jsonmut::make_json;
use uso800_fuzz::mutate::make_spec;
use uso800_fuzz::oracle::save_finding;
use uso800_fuzz::rng::Rng;
use uso800_fuzz::{iters, seed};

const BIN: &str = env!("CARGO_BIN_EXE_uso800");

fn timeout() -> Duration {
    Duration::from_secs(
        std::env::var("USO800_FUZZ_CLI_TIMEOUT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(60),
    )
}

enum Outcome {
    Exit(i32, String),
    Signal,
    Hang,
}

/// 子プロセスを、時間の上限つきで動かす。
fn run(args: &[String], dir: &Path, stdin: Option<&str>) -> Outcome {
    let mut c = Command::new(BIN);
    c.args(args)
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    let Ok(mut child) = c.spawn() else {
        return Outcome::Exit(-1, "起動できない".into());
    };
    if let Some(s) = stdin
        && let Some(mut si) = child.stdin.take()
    {
        use std::io::Write;
        let _ = si.write_all(s.as_bytes());
    }
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let mut err = String::new();
                if let Some(mut e) = child.stderr.take() {
                    use std::io::Read;
                    let mut b = Vec::new();
                    let _ = e.by_ref().take(20000).read_to_end(&mut b);
                    err = String::from_utf8_lossy(&b).into_owned();
                }
                return match st.code() {
                    Some(c) => Outcome::Exit(c, err),
                    None => Outcome::Signal,
                };
            }
            Ok(None) => {
                if t0.elapsed() > timeout() {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Outcome::Hang;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(_) => return Outcome::Signal,
        }
    }
}

fn s(x: &str) -> String {
    x.to_string()
}

/// 引数の値の端。
fn weird_num(rng: &mut Rng) -> String {
    rng.pick(&[
        "0",
        "1",
        "2",
        "3",
        "-1",
        "7",
        "100",
        "100000",
        "99999999999",
        "18446744073709551616",
        "x",
        "",
        "1.5",
        "日本",
    ])
    .to_string()
}

fn weird_word(rng: &mut Rng) -> String {
    rng.pick(&[
        "0",
        "1",
        "P",
        "A",
        "deadlock",
        "x",
        "",
        "日本語",
        "init",
        "config",
        "trace",
        "claim",
        "assume",
        "batsat",
        "cadical",
        "-",
        "--json",
        "a=b",
        "A=a",
        "A=",
    ])
    .to_string()
}

struct Files {
    dir: PathBuf,
    spec: String,
    log: String,
    itf: String,
    map: String,
    theme: String,
    result: String,
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let p = dir.join(name);
    let _ = std::fs::write(&p, text);
    name.to_string()
}

const THEMES: &[&str] = &[
    r##"{"name":"x","sig":{"fill":"#ff0000"}}"##,
    r##"{"nodes":{"Order":{"shape":"box","color":"red"}},"edges":{},"dark":true}"##,
    r##"{"sigs":{"A":{"fill":"zzz","shape":"nonsense"}},"fields":{"f":{"style":"dotted"}}}"##,
    "{}",
    "[]",
    "null",
    "",
];

fn flags_for(sub: &str, rng: &mut Rng, f: &Files) -> Vec<String> {
    let mut a = vec![s(sub)];
    let n = rng.below(5);
    let num_flag = |rng: &mut Rng, name: &str| vec![s(name), weird_num(rng)];
    match sub {
        "check" | "run" | "test" => {
            a.push(f.spec.clone());
            for _ in 0..n {
                match rng.below(13) {
                    0 => a.extend([s("--cmd"), weird_word(rng)]),
                    1 => a.push(s("--all")),
                    2 => a.extend(num_flag(rng, "--next")),
                    3 => a.extend(num_flag(rng, "--fork")),
                    4 => a.extend([s("--new"), weird_word(rng)]),
                    5 => a.extend(num_flag(rng, "--anchor")),
                    6 => a.push(s("--json")),
                    7 => a.push(s("--plain")),
                    8 => a.extend([s("--solver"), weird_word(rng)]),
                    9 => a.push(s("--unbounded")),
                    10 => a.extend(num_flag(rng, "--max-k")),
                    11 => a.push(s("--certify")),
                    _ => a.push(format!("--next={}", weird_num(rng))),
                }
            }
            // 無界の検査の k の上限を、決定的に絞る（Round 35。活性の再帰の直径は k が大きいと 1 回が極端に重い）。
            // 後ろの指定が勝つので、`--max-k` の値の誤りの経路（上のループ）はそのまま調べられる
            if sub == "check" {
                a.extend([s("--max-k"), uso800_fuzz::FUZZ_UNBOUNDED_MAX_K.to_string()]);
            }
        }
        "parse" => {
            a.push(f.spec.clone());
            if rng.one_in(2) {
                a.push(s("--json"));
            }
        }
        "eval" => {
            a.push(f.spec.clone());
            for _ in 0..n {
                match rng.below(5) {
                    0 => a.extend([s("--cmd"), weird_word(rng)]),
                    1 => a.extend(num_flag(rng, "--state")),
                    2 => a.extend([
                        s("--expr"),
                        rng.pick(&[
                            "univ",
                            "some univ",
                            "((",
                            "#univ",
                            "always some univ",
                            "x'",
                            "",
                        ])
                        .to_string(),
                    ]),
                    3 => a.push(s("--json")),
                    _ => a.push(s("--plain")),
                }
            }
            if !a.contains(&s("--expr")) {
                a.extend([s("--expr"), s("univ")]);
            }
        }
        "dot" => {
            a.push(if rng.one_in(8) {
                s("-")
            } else {
                f.result.clone()
            });
            for _ in 0..n {
                match rng.below(5) {
                    0 => a.extend(num_flag(rng, "--index")),
                    1 => a.extend(num_flag(rng, "--state")),
                    2 => a.extend([s("--theme"), f.theme.clone()]),
                    3 => a.extend([s("--project"), weird_word(rng)]),
                    _ => a.push(s("--dark")),
                }
            }
        }
        "trace" => {
            a.push(f.spec.clone());
            match rng.below(3) {
                0 => a.push(f.log.clone()),
                1 => a.extend([s("--itf"), f.itf.clone()]),
                _ => a.extend([s("--itf"), f.itf.clone(), s("--map"), f.map.clone()]),
            }
            for _ in 0..n.min(2) {
                match rng.below(4) {
                    0 => a.extend(num_flag(rng, "--max-events")),
                    1 => a.extend(num_flag(rng, "--max-search")),
                    2 => a.push(s("--json")),
                    _ => a.push(s("--plain")),
                }
            }
        }
        "itf" => {
            a.extend([
                s(rng.pick(&["export", "import", "x"])),
                f.spec.clone(),
                if rng.one_in(2) {
                    f.log.clone()
                } else {
                    f.itf.clone()
                },
            ]);
            if rng.one_in(2) {
                a.extend([s("--map"), f.map.clone()]);
            }
            if rng.one_in(2) {
                a.extend([s("--out"), s("out.json")]);
            }
        }
        "testgen" => {
            a.push(f.spec.clone());
            for _ in 0..n {
                match rng.below(5) {
                    0 => a.extend(num_flag(rng, "--count")),
                    1 => a.extend(num_flag(rng, "--steps")),
                    2 => a.extend(num_flag(rng, "--scope")),
                    3 => a.push(s("--json")),
                    _ => a.extend([s("--out"), s("tg.json")]),
                }
            }
        }
        "simulate" => {
            a.push(f.spec.clone());
            for _ in 0..n {
                match rng.below(9) {
                    0 => a.extend(num_flag(rng, "--runs")),
                    1 => a.extend(num_flag(rng, "--steps")),
                    2 => a.extend(num_flag(rng, "--seed")),
                    3 => a.extend(num_flag(rng, "--scope")),
                    4 => a.extend([s("--invariants"), weird_word(rng)]),
                    5 => a.extend([s("--assert"), weird_word(rng)]),
                    6 => a.extend([s("--observe"), weird_word(rng)]),
                    7 => a.extend([s("--cases"), s("cases.json")]),
                    _ => a.extend(num_flag(rng, "--rejects")),
                }
            }
            // 既定の実行数は大きいので、小さくしておく
            a.extend([s("--runs"), s("3"), s("--steps"), s("5")]);
        }
        "enabled" => {
            a.push(f.spec.clone());
            for _ in 0..n.max(1) {
                match rng.below(5) {
                    0 => a.extend([s("--cmd"), weird_word(rng)]),
                    1 => a.extend(num_flag(rng, "--state")),
                    2 => a.extend([s("--log"), f.log.clone()]),
                    3 => a.extend(num_flag(rng, "--step")),
                    _ => a.push(s("--body")),
                }
            }
        }
        "lean" => {
            a.push(f.spec.clone());
            for _ in 0..n {
                match rng.below(4) {
                    0 => a.extend([s("--out"), s("leanout")]),
                    1 => a.extend([s("--module"), weird_word(rng)]),
                    2 => a.push(s("--no-results")),
                    _ => a.push(s("--plain")),
                }
            }
        }
        _ => {}
    }
    // ときどき引数そのものを壊す（欠け・重複・知らないもの）
    if rng.one_in(8) && a.len() > 1 {
        let i = rng.below(a.len());
        match rng.below(3) {
            0 => {
                a.remove(i);
            }
            1 => a.push(a[i].clone()),
            _ => a.insert(
                i,
                s(rng.pick(&["--bogus", "-", "--", "--json=1", "-x", ""])),
            ),
        }
    }
    a
}

#[test]
fn cli_survives_broken_inputs() {
    let specs = uso_seeds();
    let jsons = json_seeds();
    let logs: Vec<&(String, String)> = jsons
        .iter()
        .filter(|(n, _)| !n.contains(".itf.") && !n.ends_with(".map.json"))
        .collect();
    let itfs: Vec<&(String, String)> = jsons.iter().filter(|(n, _)| n.contains(".itf.")).collect();
    let maps: Vec<&(String, String)> = jsons
        .iter()
        .filter(|(n, _)| n.ends_with(".map.json"))
        .collect();
    let order = uso_seeds()
        .into_iter()
        .find(|(n, _)| n.ends_with("examples/order.uso"))
        .map(|(_, t)| t)
        .unwrap_or_default();

    let base = std::env::temp_dir().join(format!("uso800-fuzz-cli-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    // dot に渡す本物の結果 JSON（1 回だけ作る）
    let real_result = {
        let seed_dir = base.join("seed");
        let _ = std::fs::create_dir_all(&seed_dir);
        write(&seed_dir, "p.uso", &order);
        Command::new(BIN)
            .args(["check", "p.uso", "--all", "--json"])
            .current_dir(&seed_dir)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let n = iters(60);
    let mut rng = Rng::new(seed(6));
    let mut found = Vec::new();
    let t0 = Instant::now();
    let subs = [
        "check", "check", "run", "test", "parse", "eval", "dot", "trace", "trace", "itf",
        "testgen", "simulate", "enabled", "lean",
    ];
    for i in 0..n {
        let dir = base.join(format!("w{}", i % 4));
        let _ = std::fs::create_dir_all(&dir);
        let sub = *rng.pick(&subs);
        // 仕様は、ログと対にしたいので、半分は order.uso（変異あり）
        let spec_text = if rng.one_in(2) {
            let (_, t) = make_spec(&mut rng, &[("order".into(), order.clone())]);
            t
        } else {
            make_spec(&mut rng, &specs).1
        };
        let pick_json = |rng: &mut Rng, set: &[&(String, String)]| -> String {
            let (_, t) = *rng.pick(set);
            if rng.one_in(8) {
                t.clone()
            } else {
                make_json(rng, t)
            }
        };
        let log_text = pick_json(&mut rng, &logs);
        let itf_text = pick_json(&mut rng, &itfs);
        let map_text = pick_json(&mut rng, &maps);
        let theme_text = if rng.one_in(2) {
            rng.pick(THEMES).to_string()
        } else {
            let t = rng.pick(THEMES).to_string();
            make_json(&mut rng, &t)
        };
        // dot の入力は、本物の結果 JSON（壊れた仕様でも動く範囲で）
        let result_text = if rng.one_in(2) {
            real_result.clone()
        } else {
            make_json(&mut rng, &real_result)
        };
        let f = Files {
            spec: write(&dir, "spec.uso", &spec_text),
            log: write(&dir, "log.json", &log_text),
            itf: write(&dir, "t.itf.json", &itf_text),
            map: write(&dir, "map.json", &map_text),
            theme: write(&dir, "theme.json", &theme_text),
            result: write(&dir, "result.json", &result_text),
            dir: dir.clone(),
        };
        let args = flags_for(sub, &mut rng, &f);
        let stdin = if args.iter().any(|a| a == "-") {
            Some(result_text.as_str())
        } else {
            None
        };
        let bad = match run(&args, &f.dir, stdin) {
            Outcome::Exit(101, e) => Some(format!(
                "panic（終了コード 101）: {}",
                e.lines().next().unwrap_or("")
            )),
            Outcome::Exit(70, e) => Some(format!(
                "内部エラー（70）: {}",
                e.lines().next().unwrap_or("")
            )),
            Outcome::Exit(c, e) if e.contains("panicked at") => {
                Some(format!("panic の表示（終了コード {c}）"))
            }
            Outcome::Exit(c, _) if !(0..=3).contains(&c) && c != 64 => {
                Some(format!("想定外の終了コード {c}"))
            }
            Outcome::Signal => Some("シグナルで落ちた（スタックオーバーフローなど）".to_string()),
            Outcome::Hang => Some(format!("{:?} 止まらない", timeout())),
            Outcome::Exit(..) => None,
        };
        if let Some(why) = bad {
            let bundle = format!(
                "args: {args:?}\n--- spec.uso ---\n{spec_text}\n--- log.json ---\n{log_text}\n--- t.itf.json ---\n{itf_text}\n--- map.json ---\n{map_text}\n--- theme.json ---\n{theme_text}\n--- result.json ---\n{}",
                result_text.chars().take(2000).collect::<String>()
            );
            let path = save_finding("cli", "txt", &bundle);
            found.push(format!(
                "[{i}] {sub}: {why}\n  引数: {args:?}\n  入力一式: {path}"
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&base);
    eprintln!("fuzz_cli: {n} 回起動を {:?} で", t0.elapsed());
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// 引数だけを壊す（ファイルは正しい）。使い方の誤りは 64 で返ること。
#[test]
fn cli_rejects_garbage_arguments_politely() {
    let base = std::env::temp_dir().join(format!("uso800-fuzz-args-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let words = [
        "check",
        "run",
        "test",
        "parse",
        "eval",
        "dot",
        "trace",
        "itf",
        "testgen",
        "simulate",
        "enabled",
        "lean",
        "mcp-x",
        "--json",
        "--plain",
        "--all",
        "--cmd",
        "--next",
        "--fork",
        "--new",
        "--anchor",
        "--solver",
        "--theme",
        "--project",
        "--out",
        "--map",
        "--itf",
        "--state",
        "--index",
        "-",
        "--",
        "",
        "日本語",
        "-1",
        "99999999999999999999",
        "/nonexistent",
        "\u{0}",
        "=",
        "--next=",
        "--cmd=x=y",
    ];
    let mut rng = Rng::new(seed(8));
    let n = iters(100);
    let mut found = Vec::new();
    for i in 0..n {
        let k = rng.below(7);
        let mut args: Vec<String> = Vec::new();
        for _ in 0..k {
            args.push(rng.pick(&words).to_string());
        }
        let stdin = if args.iter().any(|a| a == "-") {
            Some("")
        } else {
            None
        };
        let bad = match run(&args, &base, stdin) {
            Outcome::Exit(101, _) => Some("panic（101）".to_string()),
            Outcome::Exit(70, _) => Some("内部エラー（70）".to_string()),
            Outcome::Signal => Some("シグナルで落ちた".to_string()),
            Outcome::Hang => Some("止まらない".to_string()),
            Outcome::Exit(c, e) if e.contains("panicked at") => {
                Some(format!("panic の表示（{c}）"))
            }
            Outcome::Exit(..) => None,
        };
        if let Some(why) = bad {
            found.push(format!("[{i}] {args:?}: {why}"));
        }
    }
    let _ = std::fs::remove_dir_all(&base);
    assert!(found.is_empty(), "{}", found.join("\n"));
}
