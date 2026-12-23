//! 実装の例を、コマンドラインから動かす小さな道具（`uso800` の CLI と組み合わせる例）。
//!
//! ```text
//! order-impl random --seed N [--attempts K] [--bug NAME] [--partial]
//!     ランダムな操作を実装に投げ、実装のログ（JSON）を標準出力に書く。`uso800 trace` に渡せる
//! order-impl replay <cases.json> --out-dir DIR [--bug NAME] [--partial]
//!     `uso800 testgen --out cases.json` のケースを再生する。accept のログを DIR に書き、
//!     reject を実装が拒んだかを表示する。仕様どおりでなければ終了コード 1
//! ```
//!
//! `--bug` は間違えた版（`ship-unpaid` など。`order_impl::shop::Bug`）、`--partial` は `refunded` を記録しない版。

use std::process::ExitCode;

use order_impl::random::random_run;
use order_impl::replay::{RejectOutcome, replay_accept, replay_reject};
use order_impl::shop::Bug;
use order_impl::trace::Observe;
use serde_json::Value;

const USAGE: &str = "使い方:\n  order-impl random --seed N [--attempts K] [--bug NAME] [--partial]\n  order-impl replay <cases.json> --out-dir DIR [--bug NAME] [--partial]";

struct Opts {
    positional: Vec<String>,
    seed: u64,
    attempts: usize,
    bug: Option<Bug>,
    observe: Observe,
    out_dir: Option<String>,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        positional: Vec::new(),
        seed: 1,
        attempts: 30,
        bug: None,
        observe: Observe::All,
        out_dir: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} には値が必要です"))
        };
        match a.as_str() {
            "--seed" => o.seed = value("--seed")?.parse().map_err(|_| "--seed は整数")?,
            "--attempts" => {
                o.attempts = value("--attempts")?
                    .parse()
                    .map_err(|_| "--attempts は整数")?
            }
            "--bug" => {
                let n = value("--bug")?;
                o.bug = Some(Bug::parse(&n).ok_or_else(|| format!("知らない間違い {n}"))?);
            }
            "--partial" => o.observe = Observe::WithoutRefunded,
            "--out-dir" => o.out_dir = Some(value("--out-dir")?),
            s if s.starts_with("--") => return Err(format!("知らないオプション {s}")),
            s => o.positional.push(s.to_string()),
        }
    }
    Ok(o)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((cmd, rest)) = args.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(64);
    };
    let opts = match parse(rest) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("order-impl: {e}\n{USAGE}");
            return ExitCode::from(64);
        }
    };
    match cmd.as_str() {
        "random" => {
            let t = random_run(opts.seed, opts.bug, opts.attempts);
            match serde_json::to_string_pretty(&t.to_log(opts.observe)) {
                Ok(s) => println!("{s}"),
                Err(e) => {
                    eprintln!("order-impl: JSON にできません: {e}");
                    return ExitCode::from(70);
                }
            }
            ExitCode::SUCCESS
        }
        "replay" => replay(&opts),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(64)
        }
    }
}

fn replay(opts: &Opts) -> ExitCode {
    let ([path], Some(dir)) = (&opts.positional[..], &opts.out_dir) else {
        eprintln!("{USAGE}");
        return ExitCode::from(64);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("order-impl: {path} を読めません: {e}");
            return ExitCode::from(64);
        }
    };
    let Ok(doc) = serde_json::from_str::<Value>(&text) else {
        eprintln!("order-impl: {path} は JSON ではありません");
        return ExitCode::from(64);
    };
    let Some(cases) = doc.get("cases").and_then(Value::as_array) else {
        eprintln!(
            "order-impl: {path} に cases がありません（`uso800 testgen --json` の出力を渡してください）"
        );
        return ExitCode::from(64);
    };
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("order-impl: {dir} を作れません: {e}");
        return ExitCode::from(64);
    }
    let mut failed = false;
    for c in cases {
        let id = c.get("id").and_then(Value::as_str).unwrap_or("?");
        match (
            c.get("kind").and_then(Value::as_str),
            c.get("expect").and_then(Value::as_str),
        ) {
            (Some("trace"), Some("accept")) => match replay_accept(c, opts.bug) {
                Ok(t) => {
                    let file = format!("{dir}/{id}.log.json");
                    let body =
                        serde_json::to_string_pretty(&t.to_log(opts.observe)).unwrap_or_default();
                    if let Err(e) = std::fs::write(&file, body + "\n") {
                        eprintln!("order-impl: {file} に書けません: {e}");
                        return ExitCode::from(64);
                    }
                    println!("{id}: 実装は受け入れました（ログ: {file}）");
                }
                Err(e) => {
                    failed = true;
                    println!("{id}: NG 実装が仕様の許す操作を扱えません: {e:?}");
                }
            },
            (Some("step"), Some("reject")) => match replay_reject(c, opts.bug) {
                Ok(RejectOutcome::Rejected) => println!("{id}: 実装は拒みました"),
                Ok(RejectOutcome::Accepted) => {
                    failed = true;
                    println!("{id}: NG 実装は受け入れてしまいました（仕様は拒むべき操作）");
                }
                Ok(RejectOutcome::PrefixDiverged(why)) => {
                    failed = true;
                    println!("{id}: NG 手前でずれました（{why}）");
                }
                Err(e) => {
                    failed = true;
                    println!("{id}: NG {e:?}");
                }
            },
            _ => println!("{id}: 読み飛ばしました（この例が扱わない種類）"),
        }
    }
    ExitCode::from(u8::from(failed))
}
