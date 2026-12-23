//! `uso800 export kani|ts` の結合テスト（Kani と TypeScript の実行は、examples/order-impl と scripts/export-ts-test.mjs）。

use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn tmp(name: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("export-cmd");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn kani_prints_to_stdout_with_command_scope() {
    // 既定は最初のコマンドのスコープ（order.uso は `3 Order, 2 Item`）
    let out = bin()
        .args(["export", "kani", &example("order.uso")])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("pub const N_ORDER: usize = 3;"), "{text}");
    assert!(text.contains("pub const N_ITEM: usize = 2;"));
    assert!(text.contains("#[kani::proof]"));
}

#[test]
fn scope_option_and_cmd_option_change_the_numbers() {
    let out = bin()
        .args([
            "export",
            "kani",
            &example("order.uso"),
            "--scope",
            "2 Order, 1 Item",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("pub const N_ORDER: usize = 2;")
            && text.contains("pub const N_ITEM: usize = 1;")
    );
    let out = bin()
        .args(["export", "ts", &example("order.uso"), "--cmd", "1"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("export const N_ORDER: number = 2;"), "{text}");
}

#[test]
fn ts_writes_model_and_pbt_files() {
    let model = tmp("order.model.ts");
    let pbt = tmp("order.pbt.ts");
    let out = bin()
        .args([
            "export",
            "ts",
            &example("order.uso"),
            "--out",
            model.to_str().unwrap(),
            "--pbt",
            pbt.to_str().unwrap(),
            "--plain",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.starts_with("wrote "), "{said}");
    assert!(
        std::fs::read_to_string(&model)
            .unwrap()
            .contains("export function step_pay")
    );
    assert!(
        std::fs::read_to_string(&pbt)
            .unwrap()
            .contains("from \"./order.model.ts\"")
    );
}

#[test]
fn unsupported_spec_is_refused_with_exit_code_2() {
    // perm.uso は継承（extends）を使うので、書き出せない
    let out = bin()
        .args(["export", "kani", &example("perm.uso"), "--plain"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("E1101"), "{text}");
}

#[test]
fn usage_errors() {
    for args in [
        vec!["export"],
        vec!["export", "java", "x.uso"],
        vec!["export", "kani"],
        vec!["export", "kani", "x.uso", "--bogus"],
        vec!["export", "ts", "x.uso", "--impl", "a"],
        vec!["export", "kani", "x.uso", "--pbt", "a"],
        vec!["export", "kani", "x.uso", "--scope", "2", "--cmd", "0"],
    ] {
        let out = bin().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
    }
}
