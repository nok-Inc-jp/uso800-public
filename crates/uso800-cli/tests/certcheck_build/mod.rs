//! 証明書のテストで共通: Lean の検査器（`lean/certcheck`）を、テストの実行の中で 1 回だけビルドする。
//!
//! CLI の `--certify` は、検査器のバイナリがなければ自分で `lake build` する。テストは並行に動くので、
//! 検査器がまだないと、テストの数だけ `uso800` が同時にビルドを始めてぶつかることがある（Round 15 の手元の
//! 実行で、検査器を足した直後に起きた）。最初の 1 つがここでビルドし、ほかのテストはその終わりを待つ。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

fn lake() -> PathBuf {
    if let Some(p) = std::env::var_os("USO800_LAKE") {
        return PathBuf::from(p);
    }
    if let Some(h) = std::env::var_os("HOME") {
        let p = Path::new(&h).join(".elan/bin/lake");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("lake")
}

/// `lean/certcheck` を `lake build` する（1 回だけ）。`USO800_LRAT_CHECK` で検査器を指定しているときは何もしない。
pub fn build_once() {
    if std::env::var_os("USO800_LRAT_CHECK").is_some() {
        return;
    }
    static BUILT: OnceLock<Result<(), String>> = OnceLock::new();
    let r = BUILT.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lean/certcheck");
        let out = Command::new(lake())
            .arg("build")
            .current_dir(&dir)
            .output()
            .map_err(|e| format!("lake を実行できません: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "lean/certcheck の lake build が失敗しました:\n{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ))
        }
    });
    if let Err(e) = r {
        panic!("{e}");
    }
}
