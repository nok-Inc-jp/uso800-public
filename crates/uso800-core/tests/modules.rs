//! モジュール（`module`・`open`・`private`。Round 16）のテスト。
//!
//! `tests/modules/<ケース>/main.uso` が根の仕様。先頭のコメントで読み方を決める。
//! - `// expect: a, b, c` コマンドを並べた順のステータス（誤りだけを確かめるケースは `-`）
//! - `// expect-diag: E0801, E0804` 診断コード（警告も含む。省略時は診断なし）
//!
//! ほかのファイル（`lib/*.uso` など）は `main.uso` から相対パスで開かれるモジュール。

mod common;

use common::result_of;
use std::path::PathBuf;
use uso800_core::typeck;

fn dir() -> PathBuf {
    PathBuf::from(format!("{}/tests/modules", env!("CARGO_MANIFEST_DIR")))
}

fn directive<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("// {key}:");
    src.lines()
        .take_while(|l| l.starts_with("//") || l.trim().is_empty())
        .find_map(|l| l.strip_prefix(prefix.as_str()))
        .map(str::trim)
}

fn list(s: &str) -> Vec<String> {
    s.split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty() && x != "-")
        .collect()
}

fn cases() -> Vec<(String, PathBuf)> {
    let mut v: Vec<_> = std::fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .map(|p| {
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                p.join("main.uso"),
            )
        })
        .collect();
    v.sort();
    v
}

#[test]
fn every_module_case_matches_its_expectations() {
    let all = cases();
    assert!(all.len() >= 15, "ケースが少なすぎます: {}", all.len());
    let mut failures = Vec::new();
    for (case, path) in &all {
        let name = path.to_string_lossy().into_owned();
        let src = std::fs::read_to_string(path).unwrap();
        let loaded = typeck::load(&name, &src);
        let mut got: Vec<String> = loaded
            .diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect();
        got.sort();
        let mut want = list(directive(&src, "expect-diag").unwrap_or(""));
        want.sort();
        if got != want {
            failures.push(format!(
                "{case}: 診断 期待 {want:?}、結果 {:?}",
                loaded
                    .diagnostics
                    .iter()
                    .map(|d| (d.code, &d.message))
                    .collect::<Vec<_>>()
            ));
            continue;
        }
        let want_status = list(directive(&src, "expect").unwrap_or("-"));
        let Some(model) = loaded.model else {
            if !want_status.is_empty() {
                failures.push(format!("{case}: モデルができません"));
            }
            continue;
        };
        if model.commands.len() != want_status.len() {
            failures.push(format!(
                "{case}: コマンド {} 個、期待 {} 個",
                model.commands.len(),
                want_status.len()
            ));
            continue;
        }
        for (i, w) in want_status.iter().enumerate() {
            let r = result_of(&model, &name, &src, i);
            if r.status.as_str() != w {
                failures.push(format!(
                    "{case} コマンド {i}: 期待 {w}、結果 {}",
                    r.status.as_str()
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// 同じファイルを同じ引数で何度開いても、宣言は 1 つ。引数が違えば別。
#[test]
fn same_module_same_args_is_one_instance() {
    let path = dir().join("alias/main.uso");
    let name = path.to_string_lossy().into_owned();
    let src = std::fs::read_to_string(&path).unwrap();
    let m = typeck::load(&name, &src).model.unwrap();
    let names: Vec<&str> = m.sigs.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names.iter().filter(|n| n.ends_with("/Counter")).count(),
        1,
        "{names:?}"
    );
    assert!(
        names.contains(&"ba/Box") && names.contains(&"bb/Box"),
        "{names:?}"
    );
}

/// ひし形の `open`（a も b も common を開く）でも common の宣言は 1 つ。
#[test]
fn diamond_open_shares_one_instance() {
    let tmp = std::env::temp_dir().join(format!("uso800-diamond-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(tmp.join("common.uso"), "sig Item {}\n").unwrap();
    std::fs::write(tmp.join("a.uso"), "open common\npred aSome { some Item }\n").unwrap();
    std::fs::write(tmp.join("b.uso"), "open common\npred bSome { some Item }\n").unwrap();
    let main = tmp.join("main.uso");
    let src = "open a\nopen b\ncheck { aSome iff bSome } for 3\n";
    std::fs::write(&main, src).unwrap();
    let loaded = typeck::load(&main.to_string_lossy(), src);
    assert!(!loaded.has_errors(), "{:?}", loaded.diagnostics);
    let m = loaded.model.unwrap();
    let items: Vec<&str> = m
        .sigs
        .iter()
        .map(|s| s.name.as_str())
        .filter(|n| n.ends_with("Item"))
        .collect();
    assert_eq!(items, ["common/Item"]);
    let r = result_of(&m, "main.uso", src, 0);
    assert_eq!(r.status.as_str(), "ok");
    std::fs::remove_dir_all(&tmp).ok();
}

/// 構文エラー・型エラーは、モジュールの中のものも `open` の行に出る（メッセージにモジュールの位置を含む）。
#[test]
fn errors_in_modules_point_at_the_open_line() {
    for (case, code) in [("module_syntax", "E0201"), ("module_type", "E0303")] {
        let path = dir().join(case).join("main.uso");
        let name = path.to_string_lossy().into_owned();
        let src = std::fs::read_to_string(&path).unwrap();
        let loaded = typeck::load(&name, &src);
        let d = loaded
            .diagnostics
            .iter()
            .find(|d| d.code == code)
            .unwrap_or_else(|| panic!("{case}: {code} がありません: {:?}", loaded.diagnostics));
        let line = loaded.parsed.line_index.position(d.span.start).0;
        assert_eq!(
            src.lines().nth(line - 1).unwrap().trim(),
            "open lib/broken".replace(
                "broken",
                if case == "module_syntax" {
                    "broken"
                } else {
                    "typo"
                }
            )
        );
    }
}

/// `eval`・MCP・CLI が使う `typeck::load` は、ブラウザ用の `load_with(NoFiles)` と、標準ライブラリについて同じ答えを出す。
#[test]
fn stdlib_works_without_files_and_user_files_are_refused() {
    use uso800_core::modules::NoFiles;
    let ok = "open util/ordering[A]\nsig A {}\ncheck { some A implies some first } for 3\n";
    let l = typeck::load_with("<source>", ok, &NoFiles);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    let bad = "open lib/mine\n";
    let l = typeck::load_with("<source>", bad, &NoFiles);
    assert_eq!(
        l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["E0808"]
    );
    assert!(l.diagnostics[0].message.contains("ブラウザ"));
    assert!(l.diagnostics[0].message_en.contains("browser"));
}

/// 診断は日本語と英語の両方を持つ。
#[test]
fn module_diagnostics_have_both_languages() {
    for (case, _) in cases() {
        let path = dir().join(&case).join("main.uso");
        let src = std::fs::read_to_string(&path).unwrap();
        let loaded = typeck::load(&path.to_string_lossy(), &src);
        for d in &loaded.diagnostics {
            assert!(
                !d.message.is_empty() && !d.message_en.is_empty(),
                "{case}: {d:?}"
            );
            assert!(
                d.message_en.is_ascii() || d.code.starts_with("E02"),
                "{case}: {}",
                d.message_en
            );
        }
    }
}
