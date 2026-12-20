//! `uso800 hook post-tool-use|stop` の結合テスト（docs/spec/requirements.md の 4 章）。
//! 一時フォルダで `git init` して回す。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-hook-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn git(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// hook を動かす。(終了コード, 標準出力の JSON か `None`)
fn hook(which: &str, cwd: &Path, input: &Value) -> (i32, Option<Value>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .current_dir(cwd)
        .args(["hook", which])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    (
        out.status.code().unwrap(),
        if s.trim().is_empty() {
            None
        } else {
            Some(serde_json::from_str(&s).unwrap_or_else(|e| panic!("{e}: {s}")))
        },
    )
}

fn post(cwd: &Path, file: &str) -> (i32, Option<Value>) {
    hook(
        "post-tool-use",
        cwd,
        &json!({
            "hook_event_name": "PostToolUse",
            "tool_name": "Edit",
            "cwd": cwd.to_str().unwrap(),
            "tool_input": { "file_path": cwd.join(file).to_str().unwrap() },
        }),
    )
}

fn stop(cwd: &Path, active: bool) -> (i32, Option<Value>) {
    hook(
        "stop",
        cwd,
        &json!({ "hook_event_name": "Stop", "cwd": cwd.to_str().unwrap(), "stop_hook_active": active }),
    )
}

fn store(dir: &Path) -> Option<Value> {
    std::fs::read_to_string(dir.join(".uso800/issues.json"))
        .ok()
        .map(|s| serde_json::from_str(&s).unwrap())
}

const SPEC: &str = "\
sig A { x: set A }
assert NoSelf { all a: A | no (a & a.x) }
check NoSelf for 3
";

const BAD: &str = "sig A { x: B }\n";

const REQ: &str = "\
## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-1 | 自分を指さない | 安全性 | Nope | | |
";

#[test]
fn ignores_other_files_and_bad_input() {
    let d = tmp("ignore");
    std::fs::write(d.join("a.rs"), "fn main() {}").unwrap();
    let (code, out) = post(&d, "a.rs");
    assert_eq!((code, out), (0, None));
    assert!(store(&d).is_none());
    // JSON でない入力・空の入力・未知のサブコマンドでも 0
    for (which, input) in [("post-tool-use", ""), ("stop", "not json"), ("nope", "{}")] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_uso800"))
            .args(["hook", which])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{which}");
        assert!(out.stdout.is_empty(), "{which}");
    }
    // 存在しない .uso
    let (code, out) = post(&d, "missing.uso");
    assert_eq!((code, out), (0, None));
}

#[test]
fn records_and_clears_spec_errors() {
    let d = tmp("record");
    std::fs::write(d.join("t.uso"), BAD).unwrap();
    let (code, out) = post(&d, "t.uso");
    assert_eq!(code, 0);
    let out = out.expect("問題があれば出力がある");
    let ctx = out["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert_eq!(out["hookSpecificOutput"]["hookEventName"], "PostToolUse");
    assert!(ctx.contains("E0303"), "{ctx}");
    assert!(out.get("systemMessage").is_none());
    let s = store(&d).unwrap();
    assert_eq!(s["schema_version"], "0.1");
    let list = s["files"]["t.uso"].as_array().unwrap();
    assert_eq!(list[0]["code"], "E0303");
    assert_eq!(list[0]["severity"], "error");
    assert_eq!(list[0]["line"], 1);
    // 直すと、そのファイルの分が消える
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    let (code, out) = post(&d, "t.uso");
    assert_eq!((code, out), (0, None));
    assert_eq!(store(&d).unwrap()["files"], json!({}));
}

#[test]
fn relative_file_path_uses_cwd() {
    let d = tmp("relative");
    std::fs::write(d.join("t.uso"), BAD).unwrap();
    let (code, out) = hook(
        "post-tool-use",
        &d,
        &json!({ "cwd": d.to_str().unwrap(), "tool_input": { "file_path": "t.uso" } }),
    );
    assert_eq!(code, 0);
    assert!(out.is_some());
    assert!(store(&d).unwrap()["files"]["t.uso"].is_array());
}

#[test]
fn requirements_file_is_checked_against_its_spec() {
    let d = tmp("req");
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    std::fs::write(d.join("t.requirements.md"), REQ).unwrap();
    let (_, out) = post(&d, "t.requirements.md");
    let ctx = out.unwrap()["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(ctx.contains("E1004"), "{ctx}");
    let s = store(&d).unwrap();
    let list = s["files"]["t.requirements.md"].as_array().unwrap();
    assert!(
        list.iter()
            .any(|i| i["code"] == "E1004" && i["severity"] == "error")
    );
    assert!(list.iter().all(|i| i["line"].as_u64().unwrap() >= 1));
    // 仕様を編集しても、要件ファイルの分が更新される（Nope を足すと E1004 が消える）
    std::fs::write(
        d.join("t.uso"),
        format!("{SPEC}assert Nope {{ all a: A | no (a & a.x) }}\n"),
    )
    .unwrap();
    let (_, out) = post(&d, "t.uso");
    let s = store(&d).unwrap();
    let list = s["files"]["t.requirements.md"].as_array().unwrap();
    assert!(!list.iter().any(|i| i["code"] == "E1004"), "{list:?}");
    assert!(out.is_some());
    // 仕様がなくても、表の形は調べる
    let d = tmp("req-alone");
    std::fs::write(d.join("x.requirements.md"), "# 何もない\n").unwrap();
    let (_, out) = post(&d, "x.requirements.md");
    assert!(
        out.unwrap()["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("E1001")
    );
}

#[test]
fn weakened_assert_against_head_needs_approval() {
    let d = tmp("git");
    if !git(&d, &["init", "-q"]) {
        eprintln!("git がないので飛ばします");
        return;
    }
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    assert!(git(&d, &["add", "t.uso"]));
    assert!(git(&d, &["commit", "-q", "-m", "init"]));
    // 変えていなければ何もない
    assert_eq!(post(&d, "t.uso"), (0, None));
    // 表明を消す
    std::fs::write(d.join("t.uso"), "sig A { x: set A }\n").unwrap();
    let (code, out) = post(&d, "t.uso");
    assert_eq!(code, 0);
    let out = out.unwrap();
    assert!(
        out["systemMessage"]
            .as_str()
            .unwrap()
            .contains("検証を弱める"),
        "{out}"
    );
    assert!(
        out["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("assertion_removed")
    );
    let s = store(&d).unwrap();
    assert_eq!(s["files"]["t.uso"][0]["severity"], "approval");
    // 元に戻すと消える
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    assert_eq!(post(&d, "t.uso"), (0, None));
    assert_eq!(store(&d).unwrap()["files"], json!({}));
}

#[test]
fn untracked_spec_skips_the_diff() {
    let d = tmp("untracked");
    if !git(&d, &["init", "-q"]) {
        return;
    }
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    assert_eq!(post(&d, "t.uso"), (0, None));
}

#[test]
fn stop_blocks_while_errors_remain() {
    let d = tmp("stop");
    std::fs::write(d.join("t.uso"), BAD).unwrap();
    post(&d, "t.uso");
    // 作業の根（cwd）が子フォルダでも、上の issues.json を見つける
    std::fs::create_dir_all(d.join(".git")).unwrap();
    std::fs::create_dir_all(d.join("sub")).unwrap();
    let (code, out) = stop(&d.join("sub"), false);
    assert_eq!(code, 0);
    let out = out.expect("エラーが残っていれば block");
    assert_eq!(out["decision"], "block");
    let reason = out["reason"].as_str().unwrap();
    assert!(
        reason.contains("まだ直していない問題があります"),
        "{reason}"
    );
    assert!(reason.contains("t.uso:1"), "{reason}");
    // すでに 1 回促した（stop_hook_active）なら出さない
    assert_eq!(stop(&d, true), (0, None));
    // 直せば出ない
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    post(&d, "t.uso");
    assert_eq!(stop(&d, false), (0, None));
}

#[test]
fn stop_blocks_on_approval_but_not_on_notices() {
    let d = tmp("stop-approval");
    if !git(&d, &["init", "-q"]) {
        return;
    }
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    assert!(git(&d, &["add", "t.uso"]) && git(&d, &["commit", "-q", "-m", "init"]));
    std::fs::write(d.join("t.uso"), "sig A { x: set A }\n").unwrap();
    post(&d, "t.uso");
    let (_, out) = stop(&d, false);
    assert_eq!(out.unwrap()["decision"], "block");

    // 注意だけ（E1006〜E1011 など）なら止めない
    let d = tmp("stop-notice");
    std::fs::write(d.join("t.uso"), SPEC).unwrap();
    std::fs::write(
        d.join("t.requirements.md"),
        "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n| REQ-1 | 自分を指さない | 安全性 | NoSelf | | |\n",
    )
    .unwrap();
    let (_, out) = post(&d, "t.requirements.md");
    assert!(out.is_some(), "注意は伝える");
    let s = store(&d).unwrap();
    assert!(
        s["files"]["t.requirements.md"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["severity"] == "warning")
    );
    assert_eq!(stop(&d, false), (0, None));
}

#[test]
fn stop_without_store_is_silent() {
    let d = tmp("stop-none");
    assert_eq!(stop(&d, false), (0, None));
}

/// `post` を動かして、「要承認」の件数（注意の E0410 などは数えない）を返す。
fn approvals(d: &Path) -> usize {
    post(d, "t.uso");
    store(d).unwrap()["files"]["t.uso"]
        .as_array()
        .map_or(0, |l| {
            l.iter().filter(|i| i["severity"] == "approval").count()
        })
}

#[test]
fn fair_added_against_head_needs_approval() {
    let d = tmp("git-fair");
    if !git(&d, &["init", "-q"]) {
        eprintln!("git がないので飛ばします");
        return;
    }
    let weak = "sig S {}\nvar sig Q in S {}\naction put[s: S] { not (s in Q)  Q' = Q + s }\n";
    let fair = weak.replace("action put", "fair action put");
    std::fs::write(d.join("t.uso"), weak).unwrap();
    assert!(git(&d, &["add", "t.uso"]));
    assert!(git(&d, &["commit", "-q", "-m", "init"]));
    // fair を足す: 要承認
    std::fs::write(d.join("t.uso"), &fair).unwrap();
    let (code, out) = post(&d, "t.uso");
    assert_eq!(code, 0);
    let out = out.unwrap();
    assert!(
        out["systemMessage"]
            .as_str()
            .unwrap()
            .contains("検証を弱める"),
        "{out}"
    );
    let ctx = out["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("assumption_added") && ctx.contains("fair put"),
        "{ctx}"
    );
    let s = store(&d).unwrap();
    let list = s["files"]["t.uso"].as_array().unwrap();
    let it = list
        .iter()
        .find(|i| i["code"] == "assumption_added")
        .expect("assumption_added");
    assert_eq!(it["severity"], "approval");
    assert_eq!(it["line"], 3);
    // 強くする（コミットして fair を基準にする）: 要承認
    assert!(git(&d, &["commit", "-q", "-am", "fair"]));
    assert_eq!(approvals(&d), 0);
    std::fs::write(
        d.join("t.uso"),
        fair.replace("fair action", "strong fair action"),
    )
    .unwrap();
    let (_, out) = post(&d, "t.uso");
    assert!(
        out.unwrap()["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("assumption_strengthened")
    );
    // 外す: 承認は要らない
    std::fs::write(d.join("t.uso"), weak).unwrap();
    assert_eq!(approvals(&d), 0);
}

// ---- 難しい場面（docs/spec/selfcheck.md の 2.8）----
//
// 神託: hook は常に終了コード 0、標準出力は空か 1 つの JSON、`.uso800/issues.json` は常に読める JSON、
// Stop は 1 回だけ止める（`stop_hook_active` が true なら止めない）。

/// 生のバイト列を標準入力に渡して hook を動かす。(終了コード, 標準出力)。神託（0・空か 1 つの JSON）はここで見る。
fn hook_raw(which: &str, cwd: &Path, input: &[u8]) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .current_dir(cwd)
        .args(["hook", which])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut si = child.stdin.take().unwrap();
    let data = input.to_vec();
    // 巨大な入力でも、書き込みで詰まらないように別のスレッドで書く（読まれずに閉じられても気にしない）
    let w = std::thread::spawn(move || {
        let _ = si.write_all(&data);
    });
    let out = child.wait_with_output().unwrap();
    let _ = w.join();
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    let code = out.status.code().unwrap_or(-1);
    assert_eq!(code, 0, "{which}: 終了コードが 0 でない（出力 {s}）");
    if !s.trim().is_empty() {
        assert_eq!(
            s.trim().lines().count(),
            1,
            "{which}: 出力が 1 行でない: {s}"
        );
        serde_json::from_str::<Value>(&s)
            .unwrap_or_else(|e| panic!("{which}: 出力が JSON でない: {e}: {s}"));
    }
    (code, s)
}

/// `.uso800/issues.json` が（あれば）読める JSON か。
fn assert_store_readable(dir: &Path) {
    let p = dir.join(".uso800/issues.json");
    if let Ok(s) = std::fs::read_to_string(&p) {
        let v: Value =
            serde_json::from_str(&s).unwrap_or_else(|e| panic!("issues.json が壊れた: {e}: {s}"));
        assert!(v["files"].is_object(), "{v}");
    }
}

fn post_input(cwd: &Path, file_path: &str) -> Value {
    json!({
        "hook_event_name": "PostToolUse",
        "tool_name": "Edit",
        "cwd": cwd.to_str().unwrap(),
        "tool_input": { "file_path": file_path },
    })
}

fn post_abs(cwd: &Path, file: &Path) -> Option<Value> {
    let (_, s) = hook_raw(
        "post-tool-use",
        cwd,
        post_input(cwd, file.to_str().unwrap())
            .to_string()
            .as_bytes(),
    );
    if s.trim().is_empty() {
        None
    } else {
        Some(serde_json::from_str(&s).unwrap())
    }
}

fn files_of(dir: &Path) -> Vec<String> {
    store(dir)
        .map(|s| s["files"].as_object().unwrap().keys().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn malformed_inputs_never_break_the_hook() {
    let d = tmp("malformed");
    std::fs::write(d.join("t.uso"), BAD).unwrap();
    let abs = d.join("t.uso");
    let abs = abs.to_str().unwrap();
    let big_junk = format!(
        "{{\"pad\":\"{}\",\"tool_input\":{{\"file_path\":\"{abs}\"}}}}",
        "x".repeat(5_000_000)
    );
    let inputs: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"   \n".to_vec(),
        b"{".to_vec(),
        b"null".to_vec(),
        b"[]".to_vec(),
        b"\"x\"".to_vec(),
        b"{}".to_vec(),
        b"{\"tool_input\":null}".to_vec(),
        b"{\"tool_input\":[]}".to_vec(),
        b"{\"tool_input\":{}}".to_vec(),
        b"{\"tool_input\":{\"file_path\":null}}".to_vec(),
        b"{\"tool_input\":{\"file_path\":5}}".to_vec(),
        b"{\"tool_input\":{\"file_path\":[\"a.uso\"]}}".to_vec(),
        b"{\"tool_input\":{\"file_path\":\"\"}}".to_vec(),
        b"{\"tool_input\":{\"file_path\":\".uso\"}}".to_vec(),
        b"{\"tool_input\":{\"file_path\":\".requirements.md\"}}".to_vec(),
        b"{\"tool_input\":{\"file_path\":\"/\"}}".to_vec(),
        b"{\"tool_input\":{\"file_path\":\"a\\u0000.uso\"}}".to_vec(),
        b"{\"cwd\":5,\"tool_input\":{\"file_path\":\"t.uso\"}}".to_vec(),
        b"{\"cwd\":\"\",\"tool_input\":{\"file_path\":\"t.uso\"}}".to_vec(),
        b"{\"cwd\":\"/nonexistent/\\u65e5\",\"tool_input\":{\"file_path\":\"t.uso\"}}".to_vec(),
        b"\xff\xfe\xfd".to_vec(),
        b"\xef\xbb\xbf{\"tool_input\":{\"file_path\":\"x.rs\"}}".to_vec(),
        "[".repeat(100_000).into_bytes(),
        format!("{}1{}", "[".repeat(1000), "]".repeat(1000)).into_bytes(),
        big_junk.into_bytes(),
        vec![b' '; 17 * 1024 * 1024],
        format!(
            "{{\"stop_hook_active\":\"yes\",\"cwd\":{:?}}}",
            d.to_str().unwrap()
        )
        .into_bytes(),
    ];
    for which in ["post-tool-use", "stop", "nope", ""] {
        for (i, input) in inputs.iter().enumerate() {
            hook_raw(which, &d, input);
            assert_store_readable(&d);
            let _ = i;
        }
    }
    // 引数がない・多すぎる
    for args in [
        &["hook"][..],
        &["hook", "stop", "extra"],
        &["hook", "--json"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
            .current_dir(&d)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
    }
}

#[test]
fn no_git_no_head_untracked_and_deleted() {
    // git でないフォルダ: ファイルのフォルダが根
    let d = tmp("hard-nogit");
    std::fs::write(d.join("t.uso"), BAD).unwrap();
    assert!(post_abs(&d, &d.join("t.uso")).is_some());
    assert_eq!(files_of(&d), ["t.uso"]);

    // コミットが 0 個（HEAD がない）
    let d = tmp("hard-nohead");
    if git(&d, &["init", "-q"]) {
        std::fs::write(d.join("t.uso"), SPEC).unwrap();
        assert!(git(&d, &["add", "t.uso"])); // 追跡はされるが HEAD はない
        assert!(post_abs(&d, &d.join("t.uso")).is_none());
        std::fs::write(d.join("t.uso"), BAD).unwrap();
        assert!(post_abs(&d, &d.join("t.uso")).is_some());
        assert_eq!(files_of(&d), ["t.uso"]);
        // 追跡されていない別のファイル
        std::fs::write(d.join("u.uso"), BAD).unwrap();
        assert!(post_abs(&d, &d.join("u.uso")).is_some());
        assert_eq!(files_of(&d), ["t.uso", "u.uso"]);
        // 削除したファイル: 何も出さない。Stop は、なくなったファイルの問題では止めない
        std::fs::remove_file(d.join("t.uso")).unwrap();
        assert!(post_abs(&d, &d.join("t.uso")).is_none());
        let (_, out) = stop(&d, false);
        let reason = out.unwrap()["reason"].as_str().unwrap().to_string();
        assert!(
            reason.contains("u.uso") && !reason.contains("t.uso"),
            "{reason}"
        );
        std::fs::remove_file(d.join("u.uso")).unwrap();
        assert_eq!(stop(&d, false), (0, None));
    }
    // HEAD にあったファイルを消して、同じ名前で作り直す（追跡の履歴だけ残っている）
    let d = tmp("hard-recreate");
    if git(&d, &["init", "-q"]) {
        std::fs::write(d.join("t.uso"), SPEC).unwrap();
        assert!(git(&d, &["add", "t.uso"]) && git(&d, &["commit", "-q", "-m", "i"]));
        std::fs::remove_file(d.join("t.uso")).unwrap();
        assert!(post_abs(&d, &d.join("t.uso")).is_none());
        std::fs::write(d.join("t.uso"), "sig A {}\n").unwrap();
        let out = post_abs(&d, &d.join("t.uso")).unwrap();
        assert!(out["systemMessage"].as_str().is_some(), "{out}");
    }
}

#[test]
fn odd_paths_names_and_locations() {
    let d = tmp("hard-paths");
    let git_ok = git(&d, &["init", "-q"]);
    // 空白・日本語・`..` を含むパス
    let sub = d.join("a b").join("日本語");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::create_dir_all(d.join("c")).unwrap();
    std::fs::write(sub.join("仕 様.uso"), BAD).unwrap();
    std::fs::write(sub.join("仕 様.requirements.md"), REQ).unwrap();
    let dotted = d.join("c/../a b/日本語/仕 様.uso");
    assert!(post_abs(&d, &dotted).is_some());
    let keys = files_of(&d);
    // 根は d。キーは根からの相対パス（`..` を含まない）
    assert!(
        keys.contains(&"a b/日本語/仕 様.uso".to_string()),
        "{keys:?}（git: {git_ok}）"
    );
    assert!(keys.iter().all(|k| !k.contains("..")), "{keys:?}");
    assert!(d.join(".uso800/issues.json").is_file());
    // 要件ファイルも、`..` つきの相対パスで
    let rel = "c/../a b/日本語/仕 様.requirements.md";
    let (_, s) = hook_raw(
        "post-tool-use",
        &d,
        post_input(&d, rel).to_string().as_bytes(),
    );
    let _ = s;
    assert!(
        files_of(&d).iter().all(|k| !k.contains("..")),
        "{:?}",
        files_of(&d)
    );
    // cwd の外のファイル（cwd は d/c、ファイルは d/a b/...）。Stop は cwd から根を見つける
    let (_, out) = stop(&d.join("c"), false);
    assert_eq!(out.unwrap()["decision"], "block");

    // `..` で別の `.git` の外へ出るパス: 根は、実際の親のフォルダから探す（文字の上だけで上へたどらない）
    let w = tmp("hard-dotdot");
    std::fs::create_dir_all(w.join("b/.git")).unwrap();
    std::fs::write(w.join("x.uso"), BAD).unwrap();
    post_abs(&w, &w.join("b/../x.uso"));
    assert!(w.join(".uso800/issues.json").is_file());
    assert!(!w.join("b/.uso800").exists());
    assert_eq!(files_of(&w), ["x.uso"]);

    // git の外の、まったく別の場所のファイル
    let other = tmp("hard-elsewhere");
    std::fs::write(other.join("o.uso"), BAD).unwrap();
    let cwd = tmp("hard-cwd");
    let out = post_abs(&cwd, &other.join("o.uso"));
    assert!(out.is_some());
    assert!(other.join(".uso800/issues.json").is_file());
    assert!(!cwd.join(".uso800").exists());
    assert_store_readable(&other);

    // シンボリックリンク（ファイルへ・ループ・壊れたリンク）
    #[cfg(unix)]
    {
        let l = tmp("hard-links");
        let real = tmp("hard-links-real");
        std::fs::write(real.join("r.uso"), BAD).unwrap();
        std::os::unix::fs::symlink(real.join("r.uso"), l.join("link.uso")).unwrap();
        std::os::unix::fs::symlink(l.join("loop.uso"), l.join("loop.uso")).unwrap();
        std::os::unix::fs::symlink(l.join("nowhere"), l.join("dangling.uso")).unwrap();
        assert!(post_abs(&l, &l.join("link.uso")).is_some());
        assert!(post_abs(&l, &l.join("loop.uso")).is_none());
        assert!(post_abs(&l, &l.join("dangling.uso")).is_none());
        assert_store_readable(&l);
        assert_eq!(files_of(&l), ["link.uso"]);
        // フォルダへのリンクごしに
        std::os::unix::fs::symlink(&real, l.join("dirlink")).unwrap();
        assert!(post_abs(&l, &l.join("dirlink/r.uso")).is_some());
        assert_store_readable(&l);
    }
}

#[test]
fn broken_or_unwritable_store() {
    let spec_bad = |d: &Path| std::fs::write(d.join("t.uso"), BAD).unwrap();
    for (n, junk) in [
        ("empty", ""),
        ("garbage", "\u{0}\u{1}not json"),
        ("array", "[]"),
        ("null", "null"),
        ("wrong-files", "{\"files\":5}"),
        ("wrong-issue", "{\"files\":{\"a.uso\":[{\"code\":1}]}}"),
        (
            "truncated",
            "{\"schema_version\":\"0.1\",\"files\":{\"a.uso\":[{\"code\":\"E1\"",
        ),
        ("bom", "\u{feff}{\"files\":{}}"),
    ] {
        let d = tmp(&format!("hard-broken-{n}"));
        std::fs::create_dir_all(d.join(".uso800")).unwrap();
        std::fs::write(d.join(".uso800/issues.json"), junk).unwrap();
        // 壊れた issues.json があっても Stop は 0・出力なし
        assert_eq!(stop(&d, false), (0, None), "{n}");
        spec_bad(&d);
        assert!(post_abs(&d, &d.join("t.uso")).is_some(), "{n}");
        assert_store_readable(&d);
        assert_eq!(files_of(&d), ["t.uso"], "{n}（壊れた分は作り直される）");
        let (_, out) = stop(&d, false);
        assert_eq!(out.unwrap()["decision"], "block", "{n}");
    }
    // issues.json の場所がフォルダ・`.uso800` がファイル（書けない）。0 で、出力はふつうにある
    let d = tmp("hard-dir-store");
    std::fs::create_dir_all(d.join(".uso800/issues.json")).unwrap();
    spec_bad(&d);
    assert!(post_abs(&d, &d.join("t.uso")).is_some());
    assert_eq!(stop(&d, false), (0, None));
    let d = tmp("hard-file-dotdir");
    std::fs::write(d.join(".uso800"), "x").unwrap();
    spec_bad(&d);
    assert!(post_abs(&d, &d.join("t.uso")).is_some());
    assert_eq!(stop(&d, false), (0, None));
    assert_eq!(std::fs::read_to_string(d.join(".uso800")).unwrap(), "x");
    // 読み取り専用のフォルダ（root では効かないので、書けてしまうなら飛ばす）
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("hard-readonly");
        spec_bad(&d);
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
        let writable = std::fs::write(d.join("probe"), "x").is_ok();
        let out = post_abs(&d, &d.join("t.uso"));
        assert!(out.is_some());
        if !writable {
            assert!(!d.join(".uso800").exists());
        }
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn tools_and_repeated_calls() {
    let d = tmp("hard-tools");
    // Write で新しいファイル・MultiEdit・同じファイルを続けて 2 回
    for tool in ["Write", "MultiEdit", "Edit", "NotebookEdit", ""] {
        let _ = std::fs::remove_file(d.join("n.uso"));
        std::fs::write(d.join("n.uso"), BAD).unwrap();
        let input = json!({
            "tool_name": tool,
            "cwd": d.to_str().unwrap(),
            "tool_input": { "file_path": d.join("n.uso").to_str().unwrap(), "edits": [{"old_string": "a", "new_string": "b"}] },
        });
        let (_, a) = hook_raw("post-tool-use", &d, input.to_string().as_bytes());
        let (_, b) = hook_raw("post-tool-use", &d, input.to_string().as_bytes());
        assert!(!a.trim().is_empty(), "{tool}");
        assert_eq!(a, b, "{tool}: 同じ入力で出力が変わる");
        let s = store(&d).unwrap();
        assert_eq!(
            s["files"]["n.uso"].as_array().unwrap().len(),
            1,
            "{tool}: 問題が重なって増えた"
        );
    }
}

#[test]
fn stop_blocks_once_and_other_files_stay() {
    let d = tmp("hard-stop");
    std::fs::write(d.join("a.uso"), BAD).unwrap();
    std::fs::write(d.join("b.uso"), BAD).unwrap();
    post_abs(&d, &d.join("a.uso"));
    post_abs(&d, &d.join("b.uso"));
    assert_eq!(files_of(&d), ["a.uso", "b.uso"]);
    // b を直しても a の問題は残る
    std::fs::write(d.join("b.uso"), SPEC).unwrap();
    assert!(post_abs(&d, &d.join("b.uso")).is_none());
    assert_eq!(files_of(&d), ["a.uso"]);
    // Stop は 1 回だけ止める（stop_hook_active が false → block、true → 何も出さない）
    let (_, first) = stop(&d, false);
    let reason = first.unwrap()["reason"].as_str().unwrap().to_string();
    assert!(
        reason.contains("a.uso") && !reason.contains("b.uso"),
        "{reason}"
    );
    assert_eq!(stop(&d, true), (0, None));
    // stop_hook_active が真偽値でない／ない → 止める側（false 扱い）
    for v in [json!("true"), json!(1), json!(null)] {
        let (_, o) = hook(
            "stop",
            &d,
            &json!({ "cwd": d.to_str().unwrap(), "stop_hook_active": v }),
        );
        assert_eq!(o.unwrap()["decision"], "block", "{v}");
    }
    let (_, o) = hook("stop", &d, &json!({ "cwd": d.to_str().unwrap() }));
    assert_eq!(o.unwrap()["decision"], "block");
    // 直したら issues.json から消えて、Stop も黙る
    std::fs::write(d.join("a.uso"), SPEC).unwrap();
    assert!(post_abs(&d, &d.join("a.uso")).is_none());
    assert_eq!(store(&d).unwrap()["files"], json!({}));
    assert_eq!(stop(&d, false), (0, None));
    // 30 件を超える問題でも、出力は 1 つの JSON
    let many = "sig A { x: B }\n".to_string() + &"sig Z { y: Q }\n".repeat(80);
    std::fs::write(d.join("m.uso"), many).unwrap();
    post_abs(&d, &d.join("m.uso"));
    let (_, o) = stop(&d, false);
    assert!(o.unwrap()["reason"].as_str().unwrap().contains("ほか"));
}

#[test]
fn parallel_hooks_do_not_lose_or_break_issues() {
    let d = tmp("hard-parallel");
    let n = 12;
    for i in 0..n {
        std::fs::write(d.join(format!("p{i}.uso")), BAD).unwrap();
    }
    let reader_dir = d.clone();
    let stop_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sf = stop_flag.clone();
    // 書き込み中に読んでも、いつも読める JSON であること
    let reader = std::thread::spawn(move || {
        let mut reads = 0;
        while !sf.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok(s) = std::fs::read_to_string(reader_dir.join(".uso800/issues.json")) {
                serde_json::from_str::<Value>(&s)
                    .unwrap_or_else(|e| panic!("書き込み中に読んだら壊れていた: {e}: {s:?}"));
                reads += 1;
            }
        }
        reads
    });
    let handles: Vec<_> = (0..n)
        .map(|i| {
            let d = d.clone();
            std::thread::spawn(move || {
                post_abs(&d, &d.join(format!("p{i}.uso")));
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    stop_flag.store(true, std::sync::atomic::Ordering::Relaxed);
    reader.join().unwrap();
    assert_store_readable(&d);
    let keys = files_of(&d);
    assert_eq!(
        keys.len(),
        n,
        "同時に動かした hook の分が失われた: {keys:?}"
    );
    // 錠も、一時ファイルも残らない
    let left: Vec<String> = std::fs::read_dir(d.join(".uso800"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["issues.json"], "{left:?}");
}

#[test]
fn stale_and_held_locks_do_not_block_the_hook() {
    // 落ちた hook が残した古い錠は捨てて進む
    let d = tmp("hard-stale-lock");
    std::fs::create_dir_all(d.join(".uso800")).unwrap();
    let lock = d.join(".uso800/issues.lock");
    let f = std::fs::File::create(&lock).unwrap();
    f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60))
        .unwrap();
    drop(f);
    std::fs::write(d.join("t.uso"), BAD).unwrap();
    assert!(post_abs(&d, &d.join("t.uso")).is_some());
    assert_eq!(files_of(&d), ["t.uso"]);
    assert!(!lock.exists());
    // 新しい錠（ほかの hook が持っている）は、待ってもなくならないとき、数秒で諦めて進む（錠は消さない）
    std::fs::write(&lock, "").unwrap();
    std::fs::write(d.join("u.uso"), BAD).unwrap();
    let t0 = std::time::Instant::now();
    assert!(post_abs(&d, &d.join("u.uso")).is_some());
    assert!(t0.elapsed().as_secs() < 30);
    assert_eq!(files_of(&d), ["t.uso", "u.uso"]);
    assert!(lock.exists());
}

#[test]
fn big_and_odd_spec_files() {
    // 巨大な（上限を超える）`.uso` は読まずに黙る・不正な UTF-8・BOM つき・NUL を含む
    let d = tmp("hard-bigspec");
    let big = std::fs::File::create(d.join("big.uso")).unwrap();
    big.set_len(20 * 1024 * 1024).unwrap();
    assert!(post_abs(&d, &d.join("big.uso")).is_none());
    assert_store_readable(&d);
    for (name, bytes) in [
        ("bad_utf8.uso", &b"sig A {}\n\xff\xfe\n"[..]),
        ("bom.uso", "\u{feff}sig A {}\n".as_bytes()),
        ("nul.uso", b"sig A {}\0\0\n"),
        ("empty.uso", b""),
        ("crlf.uso", b"sig A {}\r\nassert X { some A }\r\n"),
    ] {
        std::fs::write(d.join(name), bytes).unwrap();
        let _ = post_abs(&d, &d.join(name));
        assert_store_readable(&d);
    }
    // 要件ファイルの側（不正な UTF-8・BOM）
    std::fs::write(d.join("r.uso"), SPEC).unwrap();
    std::fs::write(
        d.join("r.requirements.md"),
        b"\xef\xbb\xbf## \xe8\xa6\x81\xe4\xbb\xb6\n\n| ID | \xff |\n",
    )
    .unwrap();
    assert!(post_abs(&d, &d.join("r.requirements.md")).is_some());
    assert_store_readable(&d);
}

/// 仕様と要件ファイルを、ランダムに書き換えては hook を呼ぶ（`USO800_FUZZ_ITERS`・`USO800_FUZZ_SEED`）。
/// 神託: issues.json の要件ファイルの分は、同じ入力の `uso800 req check --json` の問題と一致する。
/// Stop は、エラーか承認が要る問題が残っていれば 1 回だけ止める。
#[test]
fn random_edit_sequences_keep_the_store_consistent() {
    use uso800_fuzz::reqfuzz::{bases, gen_bytes};
    use uso800_fuzz::rng::Rng;
    let bs = bases();
    let n = uso800_fuzz::iters(60);
    let mut rng = Rng::new(uso800_fuzz::seed(17));
    let d = tmp("hard-random");
    let req = d.join("x.requirements.md");
    let spec = d.join("x.uso");
    std::fs::write(&spec, &bs[0].spec).unwrap();
    for step in 0..n {
        let touch_spec = rng.one_in(3);
        if touch_spec {
            let t = match rng.below(4) {
                0 => BAD.to_string(),
                1 => String::new(),
                _ => bs[rng.below(bs.len())].spec.clone(),
            };
            std::fs::write(&spec, t).unwrap();
        } else {
            let (_, mut bytes) = gen_bytes(&mut rng, &bs);
            bytes.truncate(40_000);
            std::fs::write(&req, bytes).unwrap();
        }
        let target = if touch_spec { &spec } else { &req };
        post_abs(&d, target);
        assert_store_readable(&d);
        // 期待: CLI の req check の問題の番号（ヒント E1012 は hook が残さない）
        let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
            .current_dir(&d)
            .args(["req", "check", "x.requirements.md", "--json"])
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        let want: Vec<String> = v["issues"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["severity"] != "info")
            .map(|i| i["code"].as_str().unwrap().to_string())
            .collect();
        let got: Vec<String> = store(&d)
            .and_then(|s| s["files"].get("x.requirements.md").cloned())
            .map(|l| {
                l.as_array()
                    .unwrap()
                    .iter()
                    .map(|i| i["code"].as_str().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default();
        // 要件ファイルを書いたことがあるときだけ比べる（まだ書いていないときは、要件ファイルがない）
        if req.exists() {
            assert_eq!(
                got, want,
                "[{step}] 要件ファイルの問題が CLI と違う（仕様を書き換えた: {touch_spec}）"
            );
        }
        // Stop
        let blocking = store(&d).is_some_and(|s| {
            s["files"].as_object().unwrap().iter().any(|(f, l)| {
                d.join(f).exists()
                    && l.as_array()
                        .unwrap()
                        .iter()
                        .any(|i| i["severity"] == "error" || i["severity"] == "approval")
            })
        });
        let (_, o) = stop(&d, false);
        assert_eq!(
            o.is_some(),
            blocking,
            "[{step}] Stop の止めかたが issues.json と合わない"
        );
        assert_eq!(stop(&d, true), (0, None), "[{step}]");
    }
}

#[test]
fn uso800_dir_marks_the_root_without_git() {
    // `.git` のないプロジェクトで、深いフォルダのファイルの問題を、根の stop が見つける
    let d = tmp("marker-root");
    let deep = d.join("a").join("b");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("t.uso"), BAD).unwrap();

    // 目印がないと、根はファイルのフォルダ。根の stop は見つけられない（決めたとおりの限界）
    assert!(post_abs(&deep, &deep.join("t.uso")).is_some());
    assert!(deep.join(".uso800/issues.json").is_file());
    assert_eq!(stop(&d, false), (0, None));
    std::fs::remove_dir_all(deep.join(".uso800")).unwrap();

    // 根に `.uso800/` を作ると、そこが根になる
    std::fs::create_dir_all(d.join(".uso800")).unwrap();
    assert!(post_abs(&deep, &deep.join("t.uso")).is_some());
    assert!(!deep.join(".uso800").exists());
    assert_eq!(files_of(&d), ["a/b/t.uso"]);
    let (_, out) = stop(&d, false);
    assert_eq!(out.unwrap()["decision"], "block");
    // 間の cwd からも見つける
    let (_, out) = stop(&d.join("a"), false);
    assert_eq!(out.unwrap()["decision"], "block");

    // 直すと消え、stop は止めない
    std::fs::write(deep.join("t.uso"), SPEC).unwrap();
    post_abs(&deep, &deep.join("t.uso"));
    assert_eq!(stop(&d, false), (0, None));

    // `.git` があれば、`.uso800/` より `.git` が先
    let g = tmp("marker-root-git");
    std::fs::create_dir_all(g.join(".git")).unwrap();
    let sub = g.join("s");
    std::fs::create_dir_all(sub.join(".uso800")).unwrap();
    std::fs::write(sub.join("t.uso"), BAD).unwrap();
    assert!(post_abs(&sub, &sub.join("t.uso")).is_some());
    assert_eq!(files_of(&g), ["s/t.uso"]);
}
