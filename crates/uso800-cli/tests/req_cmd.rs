//! `uso800 req check` の結合テスト（docs/spec/requirements.md の 2 章）。

use std::path::PathBuf;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-req-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const SPEC: &str = "\
enum S { A, B }
sig O { var s: one S }
init { all o: O | o.s = A }
action go[o: O] { o.s = A  o.s' = B }
assert Fin { always all o: O | o.s = B implies always o.s = B }
assert Extra { always all o: O | some o.s }
test expect { t1: { some O } is sat }
run r1 { some O } for 2
";

fn table(rows: &[&str]) -> String {
    let mut s = String::from(
        "# t\n\n## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n",
    );
    for r in rows {
        s.push_str(r);
        s.push('\n');
    }
    s
}

struct Out {
    code: i32,
    stdout: String,
    json: Option<serde_json::Value>,
}

/// 作業フォルダに t.uso と t.requirements.md を書いて、`req check`（`extra` は追加の引数）を動かす。
fn run(name: &str, req: &str, extra: &[&str]) -> Out {
    let d = tmp(name);
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    std::fs::write(d.join("t.requirements.md"), req).unwrap();
    let out = bin()
        .current_dir(&d)
        .args(["req", "check", "t.requirements.md"])
        .args(extra)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let json = serde_json::from_str(&stdout).ok();
    Out {
        code: out.status.code().unwrap(),
        stdout,
        json,
    }
}

fn codes(o: &Out) -> Vec<String> {
    o.json.as_ref().unwrap()["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["code"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn order_example_has_no_errors() {
    let out = bin()
        .args(["req", "check", &example("order.requirements.md")])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("要件 9 件"), "{s}");
    assert!(!s.contains("error["), "{s}");
    // 隣の仕様を指定しても同じ
    let out = bin()
        .args([
            "req",
            "check",
            &example("order.requirements.md"),
            &example("order.uso"),
            "--plain",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(
        s.trim_end()
            .ends_with("OK: 要件 9 件、エラー 0 件、注意 10 件、ヒント 5 件"),
        "{s}"
    );
}

#[test]
fn good_table_json_shape() {
    let r = table(&[
        "| REQ-A-01 | 始まりは A | 構造 | init | run r1 | |",
        "| REQ-A-02 | go は A から B へ | 操作 | go | test t1 | 状態 |",
        "| REQ-A-03 | B になったら B のまま | 安全性 | Fin | run r1 | |",
        "| REQ-A-04 | 追加の性質 | 安全性 | Extra | run r1 | |",
    ]);
    let o = run("good", &r, &["--json"]);
    assert_eq!(o.code, 0, "{}", o.stdout);
    let v = o.json.clone().unwrap();
    assert_eq!(v["schema_version"], "0.1");
    assert_eq!(v["ok"], true);
    assert_eq!(v["issues"].as_array().unwrap().len(), 0);
    assert_eq!(v["diagnostics"].as_array().unwrap().len(), 0);
    let q = &v["requirements"][1];
    assert_eq!(q["id"], "REQ-A-02");
    assert_eq!(q["kind"], "操作");
    assert_eq!(q["spec"], serde_json::json!(["go"]));
    assert_eq!(q["examples"], serde_json::json!(["test t1"]));
    assert_eq!(q["observe"], "状態");
    assert_eq!(q["draft"], false);
    // キーの順（出力の文字列で見る）
    let pos: Vec<usize> = [
        "\"schema_version\"",
        "\"ok\"",
        "\"requirements\"",
        "\"issues\"",
        "\"diagnostics\"",
    ]
    .iter()
    .map(|k| o.stdout.find(k).unwrap())
    .collect();
    assert!(pos.windows(2).all(|w| w[0] < w[1]), "{pos:?}");
}

#[test]
fn e1001_unreadable_exits_two() {
    let o = run("e1001", "# 何もない\n", &["--json"]);
    assert_eq!(o.code, 2);
    assert_eq!(codes(&o), ["E1001"]);
    assert_eq!(o.json.as_ref().unwrap()["ok"], false);
    // 要件ファイルがない
    let d = tmp("e1001-missing");
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    let out = bin()
        .current_dir(&d)
        .args(["req", "check", "t.requirements.md", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["issues"][0]["code"], "E1001");
}

#[test]
fn e1002_and_e1003_exit_one() {
    let r = table(&[
        "| REQ-A-01 | a | 謎 | init | run r1 | |",
        "| REQ-A-02 | b | 構造 | init | run r1 | |",
        "| REQ-A-02 | c | 構造 | init | run r1 | |",
    ]);
    let o = run("e1002", &r, &["--json"]);
    assert_eq!(o.code, 1);
    let c = codes(&o);
    assert!(
        c.contains(&"E1002".to_string()) && c.contains(&"E1003".to_string()),
        "{c:?}"
    );
    let issues = o.json.as_ref().unwrap()["issues"].as_array().unwrap();
    let issue = issues.iter().find(|i| i["code"] == "E1003").unwrap();
    assert_eq!(issue["severity"], "error");
    assert_eq!(issue["id"], "REQ-A-02");
    assert!(issue["line"].as_u64().unwrap() >= 7);
    assert!(issue["message_en"].as_str().unwrap().len() > 5);
}

#[test]
fn e1004_e1005_exit_one() {
    let r = table(&[
        "| REQ-A-01 | a | 安全性 | Nope | run r1 | |",
        "| REQ-A-02 | b | 安全性 | go | run r1 | |",
        "| REQ-A-03 | c | 構造 | init | run nope | |",
        "| REQ-A-04 | d | 安全性 | Fin, Extra | run r1 | |",
    ]);
    let o = run("e1004", &r, &["--json"]);
    assert_eq!(o.code, 1);
    let c = codes(&o);
    assert_eq!(c.iter().filter(|x| *x == "E1004").count(), 2, "{c:?}");
    assert_eq!(c.iter().filter(|x| *x == "E1005").count(), 1, "{c:?}");
}

#[test]
fn notices_alone_exit_zero() {
    let r = table(&[
        "| REQ-A-01 | いつか B になる | 活性 | Fin | | |",
        "| REQ-A-02 | 適切に動く | 操作 | go | run r1 | |",
        "| REQ-A-03 | [案] あとで | 安全性 | | | |",
    ]);
    let o = run("notices", &r, &["--json"]);
    assert_eq!(o.code, 0, "{}", o.stdout);
    let c = codes(&o);
    for want in [
        "E1006", "E1007", "E1008", "E1009", "E1010", "E1011", "E1012",
    ] {
        assert!(c.contains(&want.to_string()), "{want}: {c:?}");
    }
    let v = o.json.unwrap();
    assert_eq!(v["ok"], true);
    assert!(
        v["issues"]
            .as_array()
            .unwrap()
            .iter()
            // 「いつか」は読み方のヒント（E1012。info）
            .all(|i| i["severity"]
                == if i["code"] == "E1012" {
                    "info"
                } else {
                    "warning"
                })
    );
    assert_eq!(v["requirements"][2]["draft"], true);
}

#[test]
fn spec_error_exits_two() {
    let d = tmp("specerr");
    std::fs::write(d.join("t.uso"), "sig A { f: B }\n").unwrap();
    std::fs::write(
        d.join("t.requirements.md"),
        table(&["| REQ-1 | a | 構造 | A | run r | |"]),
    )
    .unwrap();
    let out = bin()
        .current_dir(&d)
        .args(["req", "check", "t.requirements.md", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"][0]["code"], "E0303");
    let out = bin()
        .current_dir(&d)
        .args(["req", "check", "t.requirements.md", "--plain"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("エラー: 仕様")
    );
}

#[test]
fn usage_errors_exit_64() {
    for args in [
        vec!["req"],
        vec!["req", "check"],
        vec!["req", "nope", "x.md"],
        vec!["req", "check", "x.md", "--nope"],
        vec!["req", "check", "a.md", "b.uso", "c.uso"],
        // 名前が X.requirements.md の形でなく、仕様も指定していない
        vec!["req", "check", "notes.md"],
        // 仕様が読めない
        vec!["req", "check", "x.requirements.md"],
    ] {
        let out = bin().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
    }
}

#[test]
fn text_output_has_playful_and_plain_voices() {
    let r = table(&["| REQ-A-01 | a | 安全性 | Nope | run r1 | |"]);
    let o = run("voice", &r, &[]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.contains("error[E1004]"), "{}", o.stdout);
    assert!(o.stdout.contains("食い違い"), "{}", o.stdout);
    let o = run("voice2", &r, &["--plain"]);
    assert!(
        o.stdout.contains("エラー: 要件 1 件、エラー 1 件"),
        "{}",
        o.stdout
    );
}
