//! `#uso800`（`lean/Uso800/Command.lean`）と `TransGen` の補題（`lean/Uso800/RelLemmas.lean`）の結合テスト。
//!
//! 実際の `uso800` のバイナリ（テストと同じ profile で `cargo build -p uso800-cli` したもの）を使い、
//! `lake env lean` で Lean のファイルを走らせて、出るメッセージを確かめる。
//!
//! - 反例あり（warning）・反例なし（info。どこまで調べたか）・仕様のエラー（error）・バイナリなし（error / warning）
//! - 補題のファイルが `sorry` なしで通る
//!
//! `lake` が見つからなければ飛ばす。`USO800_LEAN=1` のときは必須（見つからなければ失敗）。
//! `lake` の場所は `USO800_LAKE`、なければ `~/.elan/bin/lake`、なければ PATH。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn required() -> bool {
    std::env::var("USO800_LEAN").is_ok_and(|v| v == "1")
}

fn find_lake(lean_dir: &Path) -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("USO800_LAKE") {
        cands.push(PathBuf::from(p));
    }
    if let Ok(h) = std::env::var("HOME") {
        cands.push(Path::new(&h).join(".elan/bin/lake"));
    }
    cands.push(PathBuf::from("lake"));
    cands.into_iter().find(|c| {
        Command::new(c)
            .arg("--version")
            .current_dir(lean_dir)
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

struct Env {
    lake: PathBuf,
    lean_dir: PathBuf,
    uso800: PathBuf,
}

/// 準備（`lake build Uso800`、`uso800` のバイナリ）は 1 回だけ。lake がなければ `None`。
fn env() -> Option<&'static Env> {
    static ENV: OnceLock<Option<Env>> = OnceLock::new();
    ENV.get_or_init(|| {
        let lean_dir = repo_root().join("lean");
        let Some(lake) = find_lake(&lean_dir) else {
            assert!(
                !required(),
                "USO800_LEAN=1 ですが lake が見つかりません（USO800_LAKE か PATH を確かめてください）"
            );
            eprintln!("lake が見つからないので、#uso800 の結合テストを飛ばします");
            return None;
        };
        let build = Command::new(&lake)
            .args(["build", "Uso800"])
            .current_dir(&lean_dir)
            .output()
            .expect("lake build を実行できません");
        assert!(
            build.status.success(),
            "lake build Uso800 が失敗しました:\n{}{}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr)
        );
        Some(Env {
            lake,
            lean_dir,
            uso800: find_uso800(),
        })
    })
    .as_ref()
}

/// `uso800` のバイナリ。このテストの実行ファイルと同じ profile で `cargo build -p uso800-cli` して使う。
fn find_uso800() -> PathBuf {
    // 古いバイナリを使わないよう、このテストと同じ profile で毎回 `cargo build` する
    // （最新なら何もしない）。release の古い `uso800` を拾って落ちたことがある（Round 41）。
    let root = repo_root();
    let exe = std::env::current_exe().unwrap();
    // target/<profile>/deps/<test>-xxxx
    let profile_dir = exe
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join("target/debug"));
    let release = profile_dir.file_name().is_some_and(|n| n == "release");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut cmd = Command::new(cargo);
    cmd.args(["build", "-p", "uso800-cli"]);
    if release {
        cmd.arg("--release");
    }
    let st = cmd
        .current_dir(&root)
        .status()
        .expect("cargo build を実行できません");
    assert!(st.success(), "cargo build -p uso800-cli が失敗しました");
    let p = profile_dir.join("uso800");
    assert!(
        p.is_file(),
        "uso800 のバイナリがありません: {}",
        p.display()
    );
    p
}

/// Lean のファイルを走らせる。`bin` が `Some` なら `USO800_BIN` に入れ、`None` なら `uso800` が
/// 見つからない環境（`PATH` は lake の場所だけ、`USO800_BIN` なし）にする。出力（stdout + stderr）を返す。
fn run_lean(e: &Env, name: &str, source: &str, bin: Option<&Path>) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-command");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(name);
    std::fs::write(&file, source).unwrap();
    let mut cmd = Command::new(&e.lake);
    cmd.args(["env", "lean"])
        .arg(&file)
        .current_dir(&e.lean_dir);
    match bin {
        Some(b) => {
            cmd.env("USO800_BIN", b);
        }
        None => {
            cmd.env_remove("USO800_BIN");
            // lake の隣（elan の bin）だけ。`lean` の隣にも `PATH` にも uso800 はない
            let lake_dir = e
                .lake
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("/usr/bin"));
            cmd.env("PATH", lake_dir);
        }
    }
    let o = cmd.output().expect("lake env lean を実行できません");
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn perm() -> String {
    repo_root().join("examples/perm.uso").display().to_string()
}

fn write_spec(name: &str, text: &str) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-command");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.display().to_string()
}

const OK_SPEC: &str = "sig A {}\nassert Ok { all a: A | a in A }\ncheck Ok for 3\n";
const BAD_SPEC: &str = "sig A { f: A }\nfact { all a: A | a.f = a }\n";

#[test]
fn uso800_command_violation_is_a_warning_with_bounds() {
    let Some(e) = env() else { return };
    let src = format!("import Uso800\n#uso800 check \"{}\"\n", perm());
    let out = run_lean(e, "violation.lean", &src, Some(&e.uso800));
    assert!(
        out.contains("warning: uso800 check StaffCannotReadSecret: 反例あり"),
        "{out}"
    );
    assert!(
        out.contains("スコープ: "),
        "どこまで調べたかが出ていない: {out}"
    );
    assert!(out.contains("Perm 4"), "{out}");
    assert!(out.contains("ビット幅 3"), "{out}");
    assert!(out.contains("grants: "), "反例の関係が出ていない: {out}");
    assert!(!out.contains("error"), "{out}");
}

#[test]
fn uso800_command_ok_reports_how_far_it_checked() {
    let Some(e) = env() else { return };
    let spec = write_spec("ok.uso", OK_SPEC);
    let src = format!("import Uso800\n#uso800 check \"{spec}\"\n");
    let out = run_lean(e, "ok.lean", &src, Some(&e.uso800));
    assert!(
        out.contains("uso800 check Ok: 反例なし（スコープ: A 3、ビット幅 4）"),
        "{out}"
    );
    assert!(out.contains("有界の検査"), "{out}");
    assert!(!out.contains("warning") && !out.contains("error"), "{out}");
}

#[test]
fn uso800_command_run_test_parse_and_command_selection() {
    let Some(e) = env() else { return };
    let spec = write_spec("ok2.uso", OK_SPEC);
    let src = format!(
        "import Uso800\n\
         #uso800 check \"{spec}\" \"Ok\"\n\
         #uso800 run \"{p}\"\n\
         #uso800 test \"{p}\"\n\
         #uso800 parse \"{spec}\"\n",
        p = perm()
    );
    let out = run_lean(e, "multi.lean", &src, Some(&e.uso800));
    assert!(out.contains("uso800 check Ok: 反例なし"), "{out}");
    assert!(out.contains("例あり"), "run の結果が出ていない: {out}");
    assert!(
        out.contains("uso800 test adminReadsEverything（theorem）: 合格"),
        "{out}"
    );
    assert!(
        out.contains("uso800 test cycleImpossible（unsat）: 合格"),
        "{out}"
    );
    assert!(out.contains("uso800 parse: OK"), "{out}");
    assert!(!out.contains("error"), "{out}");
}

#[test]
fn uso800_command_spec_error_is_an_error() {
    let Some(e) = env() else { return };
    let spec = write_spec("bad.uso", BAD_SPEC);
    let src = format!("import Uso800\n#uso800 check \"{spec}\"\n");
    let out = run_lean(e, "spec_error.lean", &src, Some(&e.uso800));
    assert!(out.contains("error: uso800: E0501"), "{out}");
    assert!(out.contains("bad.uso:2:1"), "診断の位置が出ていない: {out}");
}

#[test]
fn uso800_command_missing_spec_and_bad_usage_are_errors() {
    let Some(e) = env() else { return };
    let src = "import Uso800\n\
               #uso800 check \"/nonexistent/none.uso\"\n\
               #uso800 frobnicate \"/nonexistent/none.uso\"\n";
    let out = run_lean(e, "usage.lean", src, Some(&e.uso800));
    assert!(
        out.contains("error: 仕様ファイル `/nonexistent/none.uso` がありません"),
        "{out}"
    );
    assert!(out.contains("error: `#uso800` の使い方"), "{out}");
}

#[test]
fn uso800_command_without_binary_is_an_error_with_search_places() {
    let Some(e) = env() else { return };
    let spec = write_spec("ok3.uso", OK_SPEC);
    let src = format!("import Uso800\n#uso800 check \"{spec}\"\n");
    let out = run_lean(e, "nobin.lean", &src, None);
    assert!(
        out.contains("error: uso800 のバイナリが見つかりません"),
        "{out}"
    );
    assert!(out.contains("USO800_BIN"), "探した場所の説明がない: {out}");
    assert!(out.contains("uso800.bin"), "{out}");
}

#[test]
fn uso800_command_without_binary_is_a_warning_when_optional() {
    let Some(e) = env() else { return };
    let spec = write_spec("ok4.uso", OK_SPEC);
    let src = format!("import Uso800\nset_option uso800.optional true\n#uso800 check \"{spec}\"\n");
    let out = run_lean(e, "nobin_optional.lean", &src, None);
    assert!(out.contains("warning: uso800 check: 飛ばしました"), "{out}");
    assert!(!out.contains("error"), "{out}");
}

#[test]
fn uso800_command_bin_option_wins_over_search() {
    let Some(e) = env() else { return };
    let spec = write_spec("ok5.uso", OK_SPEC);
    // set_option uso800.bin が正しければ、環境変数・PATH がなくても動く
    let src = format!(
        "import Uso800\nset_option uso800.bin \"{}\"\n#uso800 check \"{spec}\"\n",
        e.uso800.display()
    );
    let out = run_lean(e, "binopt.lean", &src, None);
    assert!(out.contains("uso800 check Ok: 反例なし"), "{out}");
    // 指した場所にないときは、ほかへ進まずエラー
    let src2 = format!(
        "import Uso800\nset_option uso800.bin \"/nonexistent/uso800\"\n#uso800 check \"{spec}\"\n"
    );
    let out2 = run_lean(e, "binopt_bad.lean", &src2, Some(&e.uso800));
    assert!(
        out2.contains("error: set_option uso800.bin が指す `/nonexistent/uso800` がありません"),
        "{out2}"
    );
}

/// Lean のコメント（`/- … -/` と `-- …`、入れ子可）を取り除く。
fn strip_comments(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let (mut i, mut depth, mut out) = (0, 0, String::new());
    while i < b.len() {
        if b[i] == '/' && b.get(i + 1) == Some(&'-') {
            depth += 1;
            i += 2;
        } else if depth > 0 && b[i] == '-' && b.get(i + 1) == Some(&'/') {
            depth -= 1;
            i += 2;
        } else if depth == 0 && b[i] == '-' && b.get(i + 1) == Some(&'-') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else {
            if depth == 0 {
                out.push(b[i]);
            }
            i += 1;
        }
    }
    out
}

/// 補題のファイルが `sorry` なしで通り、公理の確認（`#guard_msgs`）と、補題を使った例が通る。
#[test]
fn transgen_lemmas_compile_without_sorry() {
    let Some(e) = env() else { return };
    // Tests は Examples.Perm（sorry つきの定理を含む）に依存するので、先に作る
    let build = Command::new(&e.lake)
        .args(["build", "Tests"])
        .current_dir(&e.lean_dir)
        .output()
        .expect("lake build を実行できません");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(
        build.status.success(),
        "lake build Tests が失敗しました:\n{text}"
    );
    for f in [
        "Uso800/RelLemmas.lean",
        "Tests/RelLemmas.lean",
        "Tests/PermAcyclic.lean",
    ] {
        let o = Command::new(&e.lake)
            .args(["env", "lean", f])
            .current_dir(&e.lean_dir)
            .output()
            .expect("lean を実行できません");
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(o.status.success(), "{f} が通りません:\n{out}");
        assert!(!out.contains("sorry"), "{f} に sorry があります:\n{out}");
        assert!(!out.contains("error"), "{f}:\n{out}");
    }
    // 証明のソースに公理・native_decide を書いていない（コメント行は除く）
    for f in [
        "Uso800/RelLemmas.lean",
        "Tests/PermAcyclic.lean",
        "Tests/RelLemmas.lean",
    ] {
        let src = std::fs::read_to_string(e.lean_dir.join(f)).unwrap();
        let code = strip_comments(&src);
        for bad in ["native_decide", "sorry", "axiom ", "unsafe "] {
            assert!(!code.contains(bad), "{f} に `{bad}` があります");
        }
    }
}
