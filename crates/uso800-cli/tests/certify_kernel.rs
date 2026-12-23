//! `--certify=kernel`（LRAT の証明を Lean のカーネルだけで確かめる）の結合テスト。feature `cadical`。
//!
//! - 小さい UNSAT の題材で受理される。定理が依存する公理に `Lean.ofReduceBool`・`sorryAx` が入らない
//! - 壊した証明・弱めた CNF は、カーネルが拒否する
//! - `native_decide`・`sorry` に替えたファイルは、公理の確認で見つかる（確認が空振りしないこと）
//!
//! Lean（`lake`）が必要。見つからなければ飛ばす。`USO800_LEAN=1` のときは必須。1 件で数秒かかる。

#![cfg(feature = "cadical")]

mod certcheck_build;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn root(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn uso800(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap()
}

fn lean_ready() -> bool {
    let required = std::env::var("USO800_LEAN").is_ok_and(|v| v == "1");
    let have = std::env::var_os("HOME")
        .is_some_and(|h| Path::new(&h).join(".elan/bin/lake").is_file())
        || Command::new("lake").arg("--version").output().is_ok();
    assert!(
        have || !required,
        "USO800_LEAN=1 ですが lake が見つかりません"
    );
    if !have {
        eprintln!("lake が見つからないので、カーネルの検査のテストを飛ばします");
    }
    if have {
        certcheck_build::build_once();
    }
    have
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-kernel-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn json(out: &Output) -> Value {
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "JSON ではありません: {e}\n{}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    match v {
        Value::Array(mut a) => a.remove(0),
        o => o,
    }
}

/// 題材のコマンドを `--certify=kernel` で解く。
fn kernel(file: &str, cmd: usize, dir: Option<&Path>) -> Value {
    let f = root(file);
    let cmd = cmd.to_string();
    let mut args = vec![
        "check",
        f.to_str().unwrap(),
        "--cmd",
        &cmd,
        "--certify=kernel",
        "--solver",
        "cadical",
        "--json",
    ];
    let d = dir.map(|d| d.to_str().unwrap().to_string());
    if let Some(d) = &d {
        args.push("--certify-dir");
        args.push(d);
    }
    json(&uso800(&args))
}

/// `lake env lean file` を `lean/certcheck` で走らせる。返すのは（成功したか、標準出力）。
fn lean(file: &Path) -> (bool, String) {
    let lake = std::env::var_os("HOME")
        .map(|h| Path::new(&h).join(".elan/bin/lake"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("lake"));
    let out = Command::new(lake)
        .args(["env", "lean"])
        .arg(file)
        .current_dir(root("lean/certcheck"))
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
    )
}

const ALLOWED: [&str; 3] = ["propext", "Classical.choice", "Quot.sound"];

fn axioms_of(c: &Value) -> Vec<String> {
    c["checks"][0]["kernel"]["axioms"]
        .as_array()
        .unwrap_or_else(|| panic!("axioms がありません: {c}"))
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .collect()
}

/// 小さい UNSAT の題材（CNF が数百節まで。1 件で数秒）。
const SMALL: [(&str, usize); 5] = [
    ("crates/uso800-core/tests/alloy_classics/pigeonhole.uso", 0),
    ("crates/uso800-core/tests/alloy_trace/E05.uso", 4),
    ("crates/uso800-core/tests/alloy_trace/E08.uso", 3),
    ("crates/uso800-core/tests/alloy_trace/E02.uso", 2),
    ("crates/uso800-core/tests/alloy_classics/int_reject.uso", 0),
];

#[test]
fn small_unsat_commands_are_accepted_by_the_kernel() {
    if !lean_ready() {
        return;
    }
    for (file, cmd) in SMALL {
        let r = kernel(file, cmd, None);
        let c = &r["certificate"];
        let name = format!("{file} {cmd}");
        assert_eq!(c["status"], "checked", "{name}: {c}");
        assert_eq!(c["mode"], "kernel", "{name}");
        assert!(
            c["checker"].as_str().unwrap().contains("decide +kernel"),
            "{name}: {c}"
        );
        // 変換の検算も通っている
        assert_eq!(
            c["checks"][0]["translation"]["status"], "checked",
            "{name}: {c}"
        );
        // 公理は Lean の標準の 3 つのうちだけ。native_decide の公理は入らない
        let ax = axioms_of(c);
        assert!(
            ax.iter().all(|a| ALLOWED.contains(&a.as_str())),
            "{name}: {ax:?}"
        );
        assert!(!ax.iter().any(|a| a.contains("ofReduceBool")), "{name}");
        assert!(!ax.iter().any(|a| a.contains("sorry")), "{name}");
        // 信頼の根の書き方が、方式に合っている
        let assumed = c["trust"]["assumed"].to_string();
        assert!(
            assumed.contains("コンパイラは信じない"),
            "{name}: {assumed}"
        );
        assert!(
            c["trust"]["verified"]
                .as_str()
                .unwrap()
                .contains("カーネル"),
            "{name}"
        );
        eprintln!(
            "{name}: カーネル {} ms（{} 変数・{} 節・LRAT {} 行）",
            c["checks"][0]["kernel"]["check_ms"],
            c["checks"][0]["variables"],
            c["checks"][0]["clauses"],
            c["checks"][0]["lrat_steps"]
        );
    }
}

#[test]
fn kernel_option_values_and_text_output() {
    if !lean_ready() {
        return;
    }
    let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
    let f = f.to_str().unwrap();
    // 値は native か kernel
    let out = uso800(&["check", f, "--certify=fast"]);
    assert_eq!(out.status.code(), Some(64));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("native か kernel"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // --certify=native は --certify と同じ
    let out = uso800(&["check", f, "--cmd", "0", "--certify=native", "--json"]);
    assert_eq!(json(&out)["certificate"]["mode"], "native");
    // 文章の出力で、方式が分かる
    let out = uso800(&["check", f, "--cmd", "0", "--certify=kernel", "--plain"]);
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("証明書: checked（kernel"), "{s}");
    assert!(s.contains("カーネル（decide +kernel）"), "{s}");
    let out = uso800(&["check", f, "--cmd", "0", "--certify=kernel"]);
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("Lean のカーネルだけで確かめました"), "{s}");
}

#[test]
fn kernel_refuses_cnfs_over_the_size_limit() {
    if !lean_ready() {
        return;
    }
    let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args([
            "check",
            f.to_str().unwrap(),
            "--cmd",
            "0",
            "--certify=kernel",
            "--json",
        ])
        .env("USO800_KERNEL_MAX_CLAUSES", "100")
        .output()
        .unwrap();
    let c = json(&out)["certificate"].clone();
    // 上限を超えたら、検査せずに skipped（checked とは言わない）。「反例なし」の結果（終了コード 1）は変わらない
    assert_eq!(c["status"], "skipped", "{c}");
    assert!(c["reason"].as_str().unwrap().contains("大きすぎ"), "{c}");
    assert_eq!(out.status.code(), Some(1), "{c}");
}

/// 検査する Lean のファイルを `--certify-dir` に作らせる。返すのは（ファイルのパス、中身）。
fn kernel_file(dir: &Path) -> (PathBuf, String) {
    let r = kernel(
        "crates/uso800-core/tests/alloy_classics/pigeonhole.uso",
        0,
        Some(dir),
    );
    assert_eq!(r["certificate"]["status"], "checked", "{r}");
    let p = PathBuf::from(
        r["certificate"]["checks"][0]["kernel"]["lean_file"]
            .as_str()
            .unwrap(),
    );
    let text = std::fs::read_to_string(&p).unwrap();
    (p, text)
}

/// 証明（`def proof`）の行の集まりと、その前後。
fn split_proof(text: &str) -> (String, Vec<String>, String) {
    let head_end =
        text.find("def proof : List Step := [").unwrap() + "def proof : List Step := [".len();
    let tail_start = text[head_end..].find("]\n\n/-- 検査器").unwrap() + head_end;
    (
        text[..head_end].to_string(),
        text[head_end..tail_start]
            .split(",\n")
            .map(str::to_string)
            .collect(),
        text[tail_start..].to_string(),
    )
}

fn rebuild(head: &str, steps: &[String], tail: &str) -> String {
    format!("{head}{}{tail}", steps.join(",\n"))
}

#[test]
fn kernel_rejects_damaged_proofs_and_weakened_cnfs() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("damaged");
    let (path, text) = kernel_file(&dir);
    // そのままなら通る
    let (ok, out) = lean(&path);
    assert!(ok && out.contains("depends on axioms"), "{out}");
    let (head, steps, tail) = split_proof(&text);
    assert!(steps.len() >= 10, "証明が短すぎる: {}", steps.len());
    let mut tried = 0;
    let mut reject = |name: &str, body: String| {
        tried += 1;
        let p = dir.join(format!("{name}.lean"));
        std::fs::write(&p, body).unwrap();
        let (ok, out) = lean(&p);
        assert!(!ok, "{name}: 壊したのにカーネルが受理した\n{out}");
        assert!(
            !out.contains("depends on axioms: [propext, Classical.choice, Quot.sound]"),
            "{name}: 壊したのに公理の行が出た\n{out}"
        );
    };
    // 1. 空節の追加（最後の行）を消す
    reject("no-empty", rebuild(&head, &steps[..steps.len() - 1], &tail));
    // 2. 半分で切る
    reject("half", rebuild(&head, &steps[..steps.len() / 2], &tail));
    // 3. 空の証明
    reject("empty", rebuild(&head, &[], &tail));
    // 4. 追加の行のヒントを 1 つ落とす（ヒントが 2 つ以上ある行だけ）。1 行ずつ壊して、どれも拒否される
    let mut n = 0;
    for k in (0..steps.len()).step_by((steps.len() / 8).max(1)) {
        let s = &steps[k];
        if !s.starts_with(".add ") {
            continue;
        }
        // `.add id [clause] [hints]` の最後の `[...]` がヒント
        let open = s.rfind('[').unwrap();
        let hints: Vec<&str> = s[open + 1..s.len() - 1].split(',').collect();
        if hints.len() < 3 {
            continue;
        }
        let mut st = steps.clone();
        st[k] = format!("{}[{}]", &s[..open], hints[1..].join(","));
        reject(&format!("hint-{k}"), rebuild(&head, &st, &tail));
        n += 1;
    }
    assert!(n >= 3, "ヒントを落とせた行が少ない: {n}");
    // 5. CNF の節を 1 つ恒真（x1 ∨ ¬x1 = [2,3]）に置き換える。証明が実際に使う節（ある追加の行の最後のヒント =
    //    矛盾を示す節）を選ぶ。使わない節を弱めても証明は通る（それは正しい）ので、使う節だけを対象にする
    let cnf_start = text.find("def cnfData : List (List Nat) := [").unwrap()
        + "def cnfData : List (List Nat) := [".len();
    let cnf_end = text.find("]\n\n/-- LRAT の証明").unwrap();
    let clauses: Vec<&str> = text[cnf_start..cnf_end].split(",\n").collect();
    assert!(clauses.len() > 100, "{}", clauses.len());
    let mut used: Vec<usize> = steps
        .iter()
        .filter(|s| s.starts_with(".add "))
        .filter_map(|s| {
            let open = s.rfind('[')?;
            s[open + 1..s.len() - 1]
                .split(',')
                .next_back()?
                .parse()
                .ok()
        })
        .filter(|&id: &usize| id >= 1 && id <= clauses.len())
        .map(|id| id - 1)
        .collect();
    used.sort_unstable();
    used.dedup();
    assert!(used.len() >= 4, "証明が使う元の節が少ない: {}", used.len());
    for i in [0, used.len() / 3, 2 * used.len() / 3, used.len() - 1] {
        let k = used[i];
        let mut cs: Vec<String> = clauses.iter().map(|s| s.to_string()).collect();
        cs[k] = "[2,3]".to_string();
        let body = format!(
            "{}{}{}",
            &text[..cnf_start],
            cs.join(",\n"),
            &text[cnf_end..]
        );
        reject(&format!("weak-{k}"), body);
    }
    eprintln!("壊した Lean のファイル {tried} 件を、カーネルがすべて拒否した");
}

#[test]
fn axiom_check_catches_native_decide_and_sorry() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("axioms");
    let (path, text) = kernel_file(&dir);
    let (_, out) = lean(&path);
    assert!(
        out.contains("'unsat' depends on axioms: [propext, Classical.choice, Quot.sound]"),
        "{out}"
    );
    assert!(!out.contains("ofReduceBool"), "{out}");
    // native_decide に替えたファイルは、許していない公理（Lean 4.36 では native_decide が作る補助の公理）が入る
    // （公理の確認が空振りしないことの確認。許す公理だけを名簿にしているので、名前が変わっても見つかる）
    let nd = text.replace("by decide +kernel", "by native_decide");
    assert_ne!(nd, text);
    let p = dir.join("native.lean");
    std::fs::write(&p, nd).unwrap();
    let (ok, out) = lean(&p);
    assert!(ok, "{out}");
    assert!(
        out.contains("native_decide") || out.contains("Lean.ofReduceBool"),
        "{out}"
    );
    let list = out
        .split_once('[')
        .and_then(|(_, r)| r.split_once(']'))
        .map(|(l, _)| l.to_string())
        .unwrap_or_default();
    assert!(
        list.split(',').any(|a| !ALLOWED.contains(&a.trim())),
        "許していない公理が見つからない: {out}"
    );
    // sorry に替えたファイルは、公理に sorryAx が入る
    let so = text.replace("by decide +kernel", "by sorry");
    let p = dir.join("sorry.lean");
    std::fs::write(&p, so).unwrap();
    let (_, out) = lean(&p);
    assert!(out.contains("sorryAx"), "{out}");
}

#[test]
fn kernel_accepts_a_relative_certify_dir() {
    // `lake env lean` は lean/certcheck で動くので、相対の `--certify-dir` でも見つかること
    if !lean_ready() {
        return;
    }
    let cwd = scratch("relative-dir");
    let f = root(SMALL[0].0);
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args([
            "check",
            f.to_str().unwrap(),
            "--cmd",
            "0",
            "--certify=kernel",
        ])
        .args(["--solver", "cadical", "--json", "--certify-dir", "certs"])
        .current_dir(&cwd)
        .output()
        .unwrap();
    let r = json(&out);
    assert_eq!(
        r["certificate"]["status"], "checked",
        "{}",
        r["certificate"]
    );
    assert!(cwd.join("certs").is_dir());
}
