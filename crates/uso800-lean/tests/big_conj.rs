//! 大きな連言の書き出し（bugs.md B24。Round 39）。
//!
//! one sig・enum の値・フィールドが多い仕様では、`sigRules` などの連言が数百項の右に入れ子の `∧` になり、
//! Lean の再帰の深さ・`Decidable` の探索が尽きた。書き出しは、項が多いとき 32 項ごとの小さな定義に分ける。
//!
//! 仕様を生成して `uso800 lean` で書き出し、分けた定義があること、`lake env lean` で通ることを確かめる。
//! `lake` が見つからなければ飛ばす。`USO800_LEAN=1` のときは必須。

use std::path::{Path, PathBuf};
use std::process::Command;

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

/// one sig を `n` 個、フィールドを `f` 個持つ sig を 1 つ並べた仕様。
fn big_spec(n: usize, f: usize) -> String {
    let mut s = String::new();
    s.push_str("abstract sig Kind {}\n");
    for i in 0..n {
        s.push_str(&format!("one sig K{i} extends Kind {{}}\n"));
    }
    s.push_str("sig Box {\n");
    for j in 0..f {
        s.push_str(&format!(
            "  f{j}: lone Kind{}\n",
            if j + 1 < f { "," } else { "" }
        ));
    }
    s.push_str("}\n");
    s.push_str("assert Disjoint { all a, b: Kind | a = b or a != b }\n");
    s.push_str("check Disjoint for 3 but 1 Box\n");
    s
}

#[test]
fn big_conjunctions_are_split_and_accepted_by_lean() {
    let root = repo_root();
    let lean_dir = root.join("lean");
    let Some(lake) = find_lake(&lean_dir) else {
        assert!(
            !required(),
            "USO800_LEAN=1 ですが lake が見つかりません（USO800_LAKE か PATH を確かめてください）"
        );
        eprintln!("lake が見つからないので、大きな連言のテストを飛ばします");
        return;
    };
    let build = Command::new(&lake)
        .args(["build", "Uso800"])
        .current_dir(&lean_dir)
        .output()
        .expect("lake build を実行できません");
    assert!(build.status.success(), "lake build Uso800 が失敗しました");
    let uso800 = find_uso800();

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("big-conj");
    std::fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("Big.uso");
    std::fs::write(&spec, big_spec(100, 40)).unwrap();
    let out_dir = dir.join("out");
    let ex = Command::new(&uso800)
        .args(["lean"])
        .arg(&spec)
        .args(["--module", "Campaign.Big", "--out"])
        .arg(&out_dir)
        .args(["--plain", "--no-results"])
        .output()
        .expect("uso800 lean を実行できません");
    assert!(
        ex.status.success(),
        "書き出しが失敗: {}{}",
        String::from_utf8_lossy(&ex.stdout),
        String::from_utf8_lossy(&ex.stderr)
    );
    let file = out_dir.join("Campaign").join("Big.lean");
    let text = std::fs::read_to_string(&file).expect("書き出したファイルがない");
    assert!(
        text.contains("sigRules__part0_0"),
        "長い連言が分かれていない"
    );
    assert!(
        text.contains("set_option maxRecDepth"),
        "maxRecDepth がない"
    );

    let lc = Command::new(&lake)
        .args(["env", "lean"])
        .arg(&file)
        .current_dir(&lean_dir)
        .output()
        .expect("lake env lean を実行できません");
    let msg = format!(
        "{}{}",
        String::from_utf8_lossy(&lc.stdout),
        String::from_utf8_lossy(&lc.stderr)
    );
    assert!(lc.status.success() && !msg.contains("error"), "{msg}");
}

/// 分けた連言を持つ仕様（`Decidable` の instance がすべて `noncomputable`）で、関数の本体が述語を
/// `if` の条件に使うと、関数の `def` がコンパイルできなかった（bugs.md B63。Round 96 の後の総点検）。
#[test]
fn functions_calling_predicates_compile_in_big_specs() {
    let root = repo_root();
    let lean_dir = root.join("lean");
    let Some(lake) = find_lake(&lean_dir) else {
        assert!(
            !required(),
            "USO800_LEAN=1 ですが lake が見つかりません（USO800_LAKE か PATH を確かめてください）"
        );
        eprintln!("lake が見つからないので、B63 のテストを飛ばします");
        return;
    };
    let build = Command::new(&lake)
        .args(["build", "Uso800"])
        .current_dir(&lean_dir)
        .output()
        .expect("lake build を実行できません");
    assert!(build.status.success(), "lake build Uso800 が失敗しました");
    let uso800 = find_uso800();

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("big-conj");
    std::fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("BigFun.uso");
    let mut src = big_spec(100, 40);
    src.push_str("pred isK0[k: Kind] { k = K0 }\n");
    src.push_str("fun pick[k: Kind]: Kind { isK0[k] implies K1 else K2 }\n");
    src.push_str("assert PickNotK0 { all k: Kind | pick[k] != K0 }\n");
    src.push_str("check PickNotK0 for 3 but 1 Box\n");
    std::fs::write(&spec, src).unwrap();
    let out_dir = dir.join("out-fun");
    let ex = Command::new(&uso800)
        .args(["lean"])
        .arg(&spec)
        .args(["--module", "Campaign.BigFun", "--out"])
        .arg(&out_dir)
        .args(["--plain", "--no-results"])
        .output()
        .expect("uso800 lean を実行できません");
    assert!(
        ex.status.success(),
        "書き出しが失敗: {}{}",
        String::from_utf8_lossy(&ex.stdout),
        String::from_utf8_lossy(&ex.stderr)
    );
    let file = out_dir.join("Campaign").join("BigFun.lean");
    let text = std::fs::read_to_string(&file).expect("書き出したファイルがない");
    assert!(text.contains("__part"), "長い連言が分かれていない");
    assert!(
        text.contains("noncomputable def pick"),
        "関数が noncomputable になっていない"
    );

    let lc = Command::new(&lake)
        .args(["env", "lean"])
        .arg(&file)
        .current_dir(&lean_dir)
        .output()
        .expect("lake env lean を実行できません");
    let msg = format!(
        "{}{}",
        String::from_utf8_lossy(&lc.stdout),
        String::from_utf8_lossy(&lc.stderr)
    );
    assert!(lc.status.success() && !msg.contains("error"), "{msg}");
}

#[test]
fn small_specs_are_not_split() {
    let uso800 = find_uso800();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("big-conj");
    std::fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("Small.uso");
    std::fs::write(&spec, big_spec(5, 3)).unwrap();
    let ex = Command::new(&uso800)
        .args(["lean"])
        .arg(&spec)
        .args(["--module", "Campaign.Small", "--out"])
        .arg(dir.join("out-small"))
        .args(["--plain", "--no-results"])
        .output()
        .expect("uso800 lean を実行できません");
    assert!(ex.status.success());
    let text =
        std::fs::read_to_string(dir.join("out-small").join("Campaign").join("Small.lean")).unwrap();
    assert!(!text.contains("__part"), "小さい仕様は分けない");
}
