//! `uso800 req check` のファジング（プロセスとして起動する。docs/spec/selfcheck.md の 2.8）。
//!
//! 要件ファイルの入力は `uso800_fuzz::reqfuzz` が作る。終了コード（0・1・2・64）・`--json` が JSON として読めること・
//! `ok` と終了コードの対応・行の範囲・決定性・`--plain` と通常の表示の診断の並び・MCP の `req_check` との一致を見る。
//!
//! 回し方: `USO800_FUZZ_ITERS=2000 USO800_FUZZ_SEED=9 cargo test -p uso800-cli --release --test fuzz_req -- --nocapture`。
#![cfg(feature = "mcp")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use uso800_fuzz::oracle::save_finding;
use uso800_fuzz::reqfuzz::{Base, bases, gen_bytes};
use uso800_fuzz::rng::Rng;
use uso800_fuzz::{iters, seed};
use uso800_mcp::Engine;
use uso800_mcp::engine::ReqCheckArgs;

const BIN: &str = env!("CARGO_BIN_EXE_uso800");

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-fuzzreq-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// (終了コード, 標準出力, 標準エラー)。シグナルで落ちたら終了コード -1。
fn run(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(BIN)
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("起動できない");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// 標準出力の、要件ファイルの診断の番号（`X.requirements.md:行: error[E1002]: …` の行）。
fn text_codes(stdout: &str, req_name: &str) -> Vec<String> {
    stdout
        .lines()
        .filter(|l| l.starts_with(&format!("{req_name}:")))
        .filter_map(|l| {
            let a = l.find('[')?;
            let b = l[a..].find(']')? + a;
            Some(l[a + 1..b].to_string())
        })
        .collect()
}

/// 1 件を調べる。問題の一覧。
fn one(dir: &Path, b: &Base, bytes: &[u8], variant: usize) -> Vec<String> {
    let mut p = Vec::new();
    let req_name = "x.requirements.md";
    let spec_text = match variant {
        1 => "sig A { x: B }\n".to_string(), // 型の誤り
        2 => "\u{feff}sig".to_string(),
        _ => b.spec.clone(),
    };
    std::fs::write(dir.join("x.uso"), &spec_text).unwrap();
    std::fs::write(dir.join(req_name), bytes).unwrap();
    let text = String::from_utf8_lossy(bytes).into_owned();
    let nlines = text.lines().count().max(1);

    let (code, out, err) = run(dir, &["req", "check", req_name, "--json"]);
    if !matches!(code, 0..=2) {
        p.push(format!(
            "終了コード {code}（0・1・2 のどれかのはず）。stderr: {err}"
        ));
        return p;
    }
    let v: Value = match serde_json::from_str(&out) {
        Ok(v) => v,
        Err(e) => {
            p.push(format!("--json が JSON でない: {e}"));
            return p;
        }
    };
    let (Some(ok), Some(issues), Some(reqs), Some(diags)) = (
        v["ok"].as_bool(),
        v["issues"].as_array(),
        v["requirements"].as_array(),
        v["diagnostics"].as_array(),
    ) else {
        p.push(
            "--json に schema_version・ok・issues・requirements・diagnostics がない".to_string(),
        );
        return p;
    };
    if v["schema_version"].as_str().is_none() {
        p.push("schema_version がない".to_string());
    }
    let spec_err = diags.iter().any(|d| d["severity"] == "error");
    let has = |c: &str| issues.iter().any(|i| i["code"] == c);
    let has_err = issues.iter().any(|i| i["severity"] == "error");
    let want = if spec_err || has("E1001") {
        2
    } else if has_err {
        1
    } else {
        0
    };
    if code != want {
        p.push(format!("終了コード {code}（診断からは {want} のはず）"));
    }
    if ok != (code == 0) {
        p.push(format!("ok={ok} と終了コード {code} が合わない"));
    }
    if variant == 0 && spec_err {
        p.push("読める仕様なのに仕様の誤りが出た".to_string());
    }
    if variant != 0 && !spec_err {
        p.push("壊れた仕様なのに仕様の誤りが出ない".to_string());
    }
    for i in issues {
        let l = i["line"].as_u64().unwrap_or(0) as usize;
        if l < 1 || l > nlines {
            p.push(format!("line {l} が範囲（1..={nlines}）の外: {i}"));
        }
    }
    // 決定性
    let (code2, out2, _) = run(dir, &["req", "check", req_name, "--json"]);
    if (code2, &out2) != (code, &out) {
        p.push("同じ入力で出力が変わる".to_string());
    }
    // 通常と --plain の診断の並びが同じ・JSON と同じ
    let json_codes: Vec<String> = issues
        .iter()
        .map(|i| i["code"].as_str().unwrap_or("").to_string())
        .collect();
    for flags in [&[][..], &["--plain"][..]] {
        let mut a = vec!["req", "check", req_name];
        a.extend_from_slice(flags);
        let (c, o, _) = run(dir, &a);
        if c != code {
            p.push(format!(
                "{flags:?} の終了コード {c} が --json の {code} と違う"
            ));
        }
        let tc = text_codes(&o, req_name);
        if tc != json_codes {
            p.push(format!(
                "{flags:?} の診断の並び {tc:?} が --json の {json_codes:?} と違う"
            ));
        }
        let last = o.lines().last().unwrap_or("");
        if flags.is_empty() {
            if last.is_empty() {
                p.push("通常の表示の最後の行が空".to_string());
            }
        } else {
            let okline = last.starts_with("OK: ");
            let errline = last.starts_with("エラー: ");
            if !(okline || errline) || okline != (code == 0) {
                p.push(format!(
                    "--plain の最後の行「{last}」が終了コード {code} と合わない"
                ));
            }
        }
    }
    // MCP の req_check（仕様が読めるときだけ。仕様の誤りのときは ok と issues の番号だけ）
    let e = Engine::new();
    let by_path = e.req_check(&ReqCheckArgs {
        requirements_path: Some(dir.join(req_name).to_string_lossy().into_owned()),
        path: Some(dir.join("x.uso").to_string_lossy().into_owned()),
        ..Default::default()
    });
    let by_text = e.req_check(&ReqCheckArgs {
        requirements: Some(text.clone()),
        source: Some(spec_text.clone()),
        ..Default::default()
    });
    for (what, m) in [("path", &by_path), ("text", &by_text)] {
        if m.ok != ok {
            p.push(format!("MCP({what}) の ok {} が CLI の {ok} と違う", m.ok));
        }
        let mi = serde_json::to_value(&m.issues).unwrap();
        if mi != Value::Array(issues.clone()) {
            p.push(format!("MCP({what}) の issues が CLI の --json と違う"));
        }
        let mr = serde_json::to_value(&m.requirements).unwrap();
        if mr != Value::Array(reqs.clone()) {
            p.push(format!(
                "MCP({what}) の requirements が CLI の --json と違う"
            ));
        }
    }
    p
}

#[test]
fn req_check_survives_broken_requirement_files() {
    let bs = bases();
    let n = iters(150);
    let mut rng = Rng::new(seed(9));
    let dir = tmp("main");
    let mut found = Vec::new();
    let t0 = std::time::Instant::now();
    for i in 0..n {
        let (bi, mut bytes) = gen_bytes(&mut rng, &bs);
        // プロセスの数を抑えるため、巨大な入力は切り詰める
        bytes.truncate(60_000);
        let variant = match rng.below(12) {
            0 => 1,
            1 => 2,
            _ => 0,
        };
        let p = one(&dir, &bs[bi], &bytes, variant);
        if !p.is_empty() {
            let path = save_finding(
                "req-cli",
                "requirements.md",
                &String::from_utf8_lossy(&bytes),
            );
            eprintln!(
                "見つけた [{i}] 仕様 {} 変種 {variant}: {p:?}\n  入力: {path}",
                bs[bi].name
            );
            found.push(format!(
                "[{i}] 仕様 {} 変種 {variant}: {p:?}\n  入力: {path}",
                bs[bi].name
            ));
            if found.len() >= 5 {
                break;
            }
        }
    }
    eprintln!(
        "fuzz_req(cli): {n} 個（各 5 回の起動）を {:?} で",
        t0.elapsed()
    );
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// 名前・ファイルの場面: 仕様がない（64）・要件ファイルがない・フォルダ・読めない名前・オプションの誤り。
#[test]
fn req_check_handles_file_system_corners() {
    let dir = tmp("fs");
    let b = &bases()[0];
    std::fs::write(dir.join("x.uso"), &b.spec).unwrap();
    std::fs::write(dir.join("x.requirements.md"), &b.req).unwrap();
    let ok = |a: &[&str]| run(&dir, a);
    // 仕様が隣にない
    std::fs::write(dir.join("y.requirements.md"), &b.req).unwrap();
    assert_eq!(ok(&["req", "check", "y.requirements.md"]).0, 64);
    // 名前が X.requirements.md の形でない
    std::fs::write(dir.join("notes.md"), &b.req).unwrap();
    assert_eq!(ok(&["req", "check", "notes.md"]).0, 64);
    assert_eq!(ok(&["req", "check", "notes.md", "x.uso"]).0, 0);
    // 要件ファイルがない（E1001。終了コード 2）
    let (c, o, _) = ok(&["req", "check", "nothing.requirements.md", "x.uso", "--json"]);
    assert_eq!(c, 2);
    assert!(o.contains("E1001"), "{o}");
    // 要件ファイルがフォルダ
    std::fs::create_dir_all(dir.join("d.requirements.md")).unwrap();
    let (c, o, _) = ok(&["req", "check", "d.requirements.md", "x.uso", "--json"]);
    assert_eq!(c, 2);
    assert!(o.contains("E1001"), "{o}");
    // 空白・日本語・`..` を含む名前
    for name in [
        "a b.requirements.md",
        "日本語.requirements.md",
        "sub/../a b.requirements.md",
    ] {
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let rn = name.replace("sub/../", "");
        std::fs::write(dir.join(&rn), &b.req).unwrap();
        std::fs::write(dir.join(rn.replace(".requirements.md", ".uso")), &b.spec).unwrap();
        let (c, o, e) = ok(&["req", "check", name, "--json"]);
        assert_eq!(c, 0, "{name}: {o} {e}");
    }
    // 引数の誤り
    for a in [
        &["req"][..],
        &["req", "nope"],
        &["req", "check"],
        &["req", "check", "a", "b", "c"],
        &["req", "check", "--bogus", "x.requirements.md"],
        &["req", "check", "x.requirements.md", "--json", "--plain"],
    ] {
        let (c, o, _) = ok(a);
        assert!(matches!(c, 0 | 64), "{a:?}: 終了コード {c}\n{o}");
        if c == 0 {
            // --json と --plain を両方付けても、JSON が出る
            serde_json::from_str::<Value>(&o).expect("JSON");
        }
    }
    // 仕様のほうが壊れている（2）／要件ファイルの中身が不正な UTF-8（読める）
    std::fs::write(dir.join("bad.uso"), "sig A { x: B }\n").unwrap();
    assert_eq!(ok(&["req", "check", "x.requirements.md", "bad.uso"]).0, 2);
    std::fs::write(dir.join("z.requirements.md"), b"\xff\xfe## \xe8").unwrap();
    std::fs::write(dir.join("z.uso"), &b.spec).unwrap();
    assert_eq!(ok(&["req", "check", "z.requirements.md"]).0, 2);
}
