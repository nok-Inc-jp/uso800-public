//! `uso800 hook post-tool-use|stop`（Claude Code の hook から呼ぶ。docs/spec/requirements.md の 4 章）
//!
//! 標準入力に Claude Code の hook の JSON を受け取る。どんな失敗でも終了コードは 0（Claude Code の作業を壊さない）。
//! 見つけた問題は、プロジェクトの根の `.uso800/issues.json` に、ファイルごとに残す。

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uso800_core::requirements::{sibling_requirements_path, sibling_spec_path};
use uso800_core::source_file::read_source_file;

const USAGE: &str =
    "使い方: uso800 hook post-tool-use | stop（標準入力に Claude Code の hook の JSON）";

/// `.uso800/issues.json` の相対パス。
const ISSUES_FILE: &str = ".uso800/issues.json";

/// hook の入力の上限。
const MAX_INPUT: u64 = 16 * 1024 * 1024;

/// 問題 1 件（`.uso800/issues.json` の形）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HookIssue {
    pub code: String,
    /// `error`・`warning`・`approval`（承認が要る変更）。
    pub severity: String,
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct IssueStore {
    #[serde(default)]
    schema_version: String,
    #[serde(default)]
    files: BTreeMap<String, Vec<HookIssue>>,
}

pub fn run(args: &[String]) -> ExitCode {
    let which = args.first().cloned();
    let mut buf = String::new();
    let _ = std::io::stdin().take(MAX_INPUT).read_to_string(&mut buf);
    // どんな失敗（panic も）でも、終了コードは 0
    let out = std::panic::catch_unwind(|| match which.as_deref() {
        Some("post-tool-use") => post_tool_use(&buf),
        Some("stop") => stop(&buf),
        _ => {
            eprintln!("uso800 hook: {USAGE}");
            None
        }
    });
    if let Ok(Some(v)) = out {
        println!("{v}");
    }
    ExitCode::SUCCESS
}

// ---- 根と issues.json ----

fn has_git(dir: &Path) -> bool {
    dir.join(".git").exists()
}

/// `.git` のあるフォルダ（`start` から上へ）。なければ `None`。
fn git_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|d| has_git(d))
        .map(Path::to_path_buf)
}

/// `.uso800/` フォルダのあるフォルダ（`start` から上へ）。`.git` のないプロジェクトの根の目印。
fn marker_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|d| d.join(".uso800").is_dir())
        .map(Path::to_path_buf)
}

fn read_store(root: &Path) -> IssueStore {
    std::fs::read_to_string(root.join(ISSUES_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_store(root: &Path, store: &mut IssueStore) {
    let path = root.join(ISSUES_FILE);
    if store.files.is_empty() && !path.exists() {
        return;
    }
    store.schema_version = "0.1".to_string();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(&store) {
        // 書きかけを読まれないよう、プロセスごとに別の一時ファイルへ書いてから置き換える
        let tmp = path.with_extension(format!("json.tmp{}", std::process::id()));
        if std::fs::write(&tmp, s).is_ok() && std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// `.uso800/issues.lock`（読んで・直して・書く間の排他）。Claude Code は編集の hook を並べて動かすことがあり、
/// 排他がないと、同時に動いた hook の分が上書きで消える。取れなくても作業は止めない（待ちは長くて数秒）。
struct StoreLock(Option<PathBuf>);

impl StoreLock {
    fn acquire(root: &Path) -> StoreLock {
        let dir = root.join(".uso800");
        let _ = std::fs::create_dir_all(&dir);
        let lock = dir.join("issues.lock");
        for _ in 0..500 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock)
            {
                Ok(_) => return StoreLock(Some(lock)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // 落ちた hook が残した古い錠は捨てる
                    let stale = std::fs::metadata(&lock)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|d| d > std::time::Duration::from_secs(10));
                    if stale {
                        let _ = std::fs::remove_file(&lock);
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                }
                Err(_) => break,
            }
        }
        StoreLock(None)
    }
}

impl Drop for StoreLock {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// `files` のキー（根からの相対パス。`/` 区切り）。
fn rel_key(root: &Path, p: &Path) -> String {
    let r = p.strip_prefix(root).unwrap_or(p);
    r.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

// ---- post-tool-use ----

fn post_tool_use(input: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(input).ok()?;
    let fp = v.pointer("/tool_input/file_path")?.as_str()?;
    let is_uso = fp.ends_with(".uso");
    let is_req = fp.ends_with(".requirements.md");
    if !is_uso && !is_req {
        return None;
    }
    let mut path = PathBuf::from(fp);
    if path.is_relative() {
        let cwd = v
            .get("cwd")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())?;
        path = cwd.join(path);
    }
    if !path.is_file() {
        return None;
    }
    // `..` やフォルダのシンボリックリンクを解いた場所を、根の探索と相対パスに使う（ファイル自身のリンクは辿らない）
    let dir = path.parent()?;
    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    path = dir.join(path.file_name()?);
    let git = git_root(&dir);
    // 根: `.git` のあるフォルダ → `.uso800/` のあるフォルダ → ファイルのフォルダ
    let root = git
        .clone()
        .or_else(|| marker_root(&dir))
        .unwrap_or_else(|| dir.clone());
    let path_s = path.to_string_lossy().into_owned();

    let mut updates: Vec<(String, Vec<HookIssue>)> = Vec::new();
    if is_uso {
        let text = read_source_file(&path).ok()?;
        let loaded = uso800_core::typeck::load(&path_s, &text);
        let spec_ok = !loaded.has_errors();
        let mut issues: Vec<HookIssue> = loaded
            .diagnostics
            .iter()
            .map(|d| HookIssue {
                code: d.code.to_string(),
                severity: if d.is_error() { "error" } else { "warning" }.to_string(),
                line: loaded.parsed.line_index.resolve(d.span).line,
                message: d.message.clone(),
            })
            .collect();
        if spec_ok && git.is_some() {
            issues.extend(diff_issues(&root, &path, &text));
        }
        updates.push((rel_key(&root, &path), issues));
        // 対になる要件ファイル
        if let Some(rp) = sibling_requirements_path(&path_s).map(PathBuf::from)
            && rp.is_file()
            && let Ok(req_text) = read_source_file(&rp)
        {
            let out = crate::req_cmd::check_texts(&req_text, Some((&path_s, &text)));
            updates.push((rel_key(&root, &rp), req_issues(&out.report.issues)));
        }
    } else {
        let req_text = read_source_file(&path).ok()?;
        let spec = sibling_spec_path(&path_s)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .and_then(|p| read_source_file(&p).ok().map(|t| (p, t)));
        let out = match &spec {
            Some((p, t)) => {
                let ps = p.to_string_lossy().into_owned();
                crate::req_cmd::check_texts(&req_text, Some((&ps, t)))
            }
            None => crate::req_cmd::check_texts(&req_text, None),
        };
        updates.push((rel_key(&root, &path), req_issues(&out.report.issues)));
    }

    // 書くものがあるときだけ、錠を取って読み直す（問題がなく issues.json もなければ、何も作らない）
    let need_store = root.join(ISSUES_FILE).exists() || updates.iter().any(|(_, v)| !v.is_empty());
    let _lock = need_store.then(|| StoreLock::acquire(&root));
    let mut store = read_store(&root);
    let mut shown: Vec<(String, HookIssue)> = Vec::new();
    for (key, issues) in updates {
        for i in &issues {
            shown.push((key.clone(), i.clone()));
        }
        if issues.is_empty() {
            store.files.remove(&key);
        } else {
            store.files.insert(key, issues);
        }
    }
    write_store(&root, &mut store);
    if shown.is_empty() {
        return None;
    }
    let approvals: Vec<&(String, HookIssue)> = shown
        .iter()
        .filter(|(_, i)| i.severity == "approval")
        .collect();
    let mut out = json!({
        "hookSpecificOutput": {
            "hookEventName": "PostToolUse",
            "additionalContext": context_text(&shown),
        }
    });
    if !approvals.is_empty() {
        out["systemMessage"] = Value::String(format!(
            "uso800: 検証を弱めるおそれのある変更が {} 件あります（表明の削除・弱化、仮定の追加・強化）。内容を確かめてください: {}",
            approvals.len(),
            approvals
                .iter()
                .take(3)
                .map(|(f, i)| format!("{f}:{} {}", i.line, i.message))
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    Some(out)
}

fn req_issues(issues: &[uso800_core::requirements::ReqIssue]) -> Vec<HookIssue> {
    // ヒント（E1012。読み方が分かれる語）は残さない（直すものではなく、決めるもの）
    issues
        .iter()
        .filter(|i| !i.is_info())
        .map(|i| HookIssue {
            code: i.code.clone(),
            severity: i.severity.clone(),
            line: i.line,
            message: match &i.id {
                Some(id) => format!("[{id}] {}", i.message),
                None => i.message.clone(),
            },
        })
        .collect()
}

/// `HEAD` の版との差で、承認が要る変更（表明の削除・弱化など）を問題にする。git がない・追跡されていないときは空。
fn diff_issues(root: &Path, path: &Path, after: &str) -> Vec<HookIssue> {
    let rel = rel_key(root, path);
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(root)
        .arg("show")
        .arg(format!("HEAD:{rel}"))
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let before = String::from_utf8_lossy(&out.stdout).into_owned();
    if before == after {
        return Vec::new();
    }
    let path_s = path.to_string_lossy().into_owned();
    let report = uso800_core::diff::diff_texts(&path_s, &before, &path_s, after);
    if !report.ok {
        return Vec::new();
    }
    report
        .items
        .iter()
        .filter_map(|i| {
            i.risk.as_ref().map(|r| HookIssue {
                code: r.clone(),
                severity: "approval".to_string(),
                line: i.line,
                message: format!("{} {}: {}", i.kind, i.name, i.note),
            })
        })
        .collect()
}

fn label(sev: &str) -> &'static str {
    match sev {
        "error" => "エラー",
        "approval" => "要承認",
        _ => "注意",
    }
}

fn context_text(shown: &[(String, HookIssue)]) -> String {
    let mut s = String::from("uso800 の点検で、次の問題が見つかりました。\n");
    for (f, i) in shown.iter().take(30) {
        s.push_str(&format!(
            "- [{}] {f}:{} {}: {}\n",
            label(&i.severity),
            i.line,
            i.code,
            i.message
        ));
    }
    if shown.len() > 30 {
        s.push_str(&format!("- ……ほか {} 件\n", shown.len() - 30));
    }
    s.push_str("エラーは直してください。「要承認」は、検証を弱めるおそれのある変更なので、直すか、人に見せて承認を得てください。");
    s
}

// ---- stop ----

fn stop(input: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(input).ok()?;
    if v.get("stop_hook_active").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let cwd = v
        .get("cwd")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())?;
    // 根: issues.json のある、いちばん近い上のフォルダ（`.git` を越えない）
    let mut root = None;
    for d in cwd.ancestors() {
        if d.join(ISSUES_FILE).is_file() {
            root = Some(d.to_path_buf());
            break;
        }
        if has_git(d) {
            break;
        }
    }
    let root = root?;
    let store = read_store(&root);
    let mut blocking: Vec<(String, HookIssue)> = Vec::new();
    for (f, issues) in &store.files {
        if !root.join(f).exists() {
            continue;
        }
        for i in issues {
            if i.severity == "error" || i.severity == "approval" {
                blocking.push((f.clone(), i.clone()));
            }
        }
    }
    if blocking.is_empty() {
        return None;
    }
    let mut reason = String::from(
        "uso800: まだ直していない問題があります。直すか、残す理由をユーザーに伝えてください。\n",
    );
    for (f, i) in blocking.iter().take(30) {
        reason.push_str(&format!(
            "- [{}] {f}:{} {}: {}\n",
            label(&i.severity),
            i.line,
            i.code,
            i.message
        ));
    }
    if blocking.len() > 30 {
        reason.push_str(&format!("- ……ほか {} 件\n", blocking.len() - 30));
    }
    Some(json!({ "decision": "block", "reason": reason.trim_end() }))
}
