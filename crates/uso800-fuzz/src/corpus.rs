//! 種のコーパス。リポジトリの中の `.uso` と、ログの JSON を読む。

use std::path::{Path, PathBuf};

pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string());
            if matches!(
                name.as_deref(),
                Some("target" | ".git" | "node_modules" | "lean")
            ) {
                continue;
            }
            walk(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

/// `.uso` の種（名前順）。大きすぎるものは外す（変異のたびに重くなるため）。
pub fn uso_seeds() -> Vec<(String, String)> {
    let root = workspace_root();
    let mut paths = Vec::new();
    walk(&root.join("examples"), "uso", &mut paths);
    walk(&root.join("crates"), "uso", &mut paths);
    paths.sort();
    let slow = slow_seeds();
    let mut out = Vec::new();
    for p in paths {
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        if text.len() > 12_000 {
            continue;
        }
        // わざと難しくした題材（`hard_*.uso`。時間の上限 `--timeout` のテスト用）は、上限なしで解くと
        // 決着しないのが正しい。ファザーは上限を付けずに呼ぶので、見張りが「止まらない」と誤って報告する
        // （Round 26 で `hard_minimize.uso` を足したときに当たった）。種から外す。
        // 実際のソフトウェアの検査で見つけた「遅い」不足の再現（（非公開の事例））も
        // 同じ理由で外す（Round 65 の `arith-unsat-slow.uso` で、MCP のファザーの見張りが止めた）
        if p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("hard_") || n.ends_with("-slow.uso"))
        {
            continue;
        }
        let name = p
            .strip_prefix(&root)
            .unwrap_or(&p)
            .to_string_lossy()
            .to_string();
        // 重い題材の一覧（`slow-seeds.txt`。Round 85）。`-slow.uso` と同じく外す
        if slow.contains(&name) {
            continue;
        }
        out.push((name, text));
    }
    out
}

/// 種から外す重い題材の一覧（`crates/uso800-fuzz/slow-seeds.txt`）。リポジトリの根からのパス。
pub fn slow_seeds() -> Vec<String> {
    let path = workspace_root().join("crates/uso800-fuzz/slow-seeds.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// ログ・ITF・写像の JSON の種（`examples/conformance`）。
pub fn json_seeds() -> Vec<(String, String)> {
    let root = workspace_root();
    let mut paths = Vec::new();
    walk(&root.join("examples/conformance"), "json", &mut paths);
    paths.sort();
    paths
        .into_iter()
        .filter_map(|p| {
            let t = std::fs::read_to_string(&p).ok()?;
            Some((p.file_name()?.to_string_lossy().to_string(), t))
        })
        .collect()
}

/// 過去に見つかったバグの入力（`dir` の下の拡張子 `ext` のファイル）。`(名前, バイト列)`。
pub fn regressions(dir: &Path, ext: &str) -> Vec<(String, Vec<u8>)> {
    let mut paths = Vec::new();
    walk(dir, ext, &mut paths);
    paths.sort();
    paths
        .into_iter()
        .filter_map(|p| {
            let b = std::fs::read(&p).ok()?;
            Some((p.file_name()?.to_string_lossy().to_string(), b))
        })
        .collect()
}
