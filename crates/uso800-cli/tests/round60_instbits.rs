//! Round 60（B44）: `--inst-from` の整数の幅を、`--cmd` で選んだコマンドの幅で調べる。
//! 前は、同じ仕様の別のコマンド（幅の狭いもの）の E0360 で、ファイル全体が失敗した。
//! いまは、幅に入らないコマンドにだけ部分インスタンスを付けず、警告 E0377 を出す（Round 33 のスコープの食い違いと同じ道）。

use std::process::Command;

const SPEC: &str = "sig Item { n: one Int }\nrun Table { some Item } for 1 Item, 8 bits\nrun Small { some Item } for 1 Item, 4 bits\n";
const INST: &str = r#"{"sigs":{"Item":["i0"]},"fields":{"n":[["i0",99]]}}"#;

fn tmp(name: &str, text: &str) -> String {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("uso800-r60-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn uso(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn eval_uses_the_selected_commands_width() {
    let (spec, inst) = (tmp("w.uso", SPEC), tmp("w.json", INST));
    let (code, out, err) = uso(&[
        "eval",
        &spec,
        "--cmd",
        "Table",
        "--expr",
        "Item.n",
        "--inst-from",
        &inst,
        "--plain",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), "{99}");
    assert!(!err.contains("E0377"), "{err}");
}

#[test]
fn eval_warns_when_the_selected_command_drops_the_instance() {
    let (spec, inst) = (tmp("w.uso", SPEC), tmp("w.json", INST));
    let (code, out, err) = uso(&[
        "eval",
        &spec,
        "--cmd",
        "Small",
        "--expr",
        "Item.n",
        "--inst-from",
        &inst,
        "--plain",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(err.contains("E0377") && err.contains("4 bits"), "{err}");
}

#[test]
fn run_attaches_only_where_the_width_fits() {
    let (spec, inst) = (tmp("w.uso", SPEC), tmp("w.json", INST));
    let (code, out, err) = uso(&["run", &spec, "--inst-from", &inst, "--plain"]);
    let all = format!("{out}{err}");
    assert_eq!(code, 0, "{all}");
    assert!(all.contains("E0377"), "{all}");
    assert!(all.contains("n  i0 -> 99"), "{all}");
}

#[test]
fn hand_written_inst_still_errors_e0360() {
    // `but inst X` を自分で書いたコマンドは、これまでどおり E0360（Round 37）
    let spec = tmp(
        "h.uso",
        "sig Item { n: one Int }\ninst I { Item = `i0\n n = `i0 -> 99 }\nrun Small { some Item } for 1 Item, 4 bits, inst I\n",
    );
    let (code, out, err) = uso(&["run", &spec, "--plain"]);
    let all = format!("{out}{err}");
    assert_ne!(code, 0, "{all}");
    assert!(all.contains("E0360"), "{all}");
}
