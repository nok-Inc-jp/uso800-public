//! Round 57（U1）: `eval --inst-from` が関係のセル数の上限（E0901。B33）に当たったとき、理由と対処を言う。
//! 上限そのもの（全原子の数 ^ 最大の項数 ≦ 2^20）は変えていない。

use std::process::Command;

const SPEC: &str = "enum Sw { Off, On }\nsig R { s: one Sw }\nrun Table { some R } for 1 R\n";

fn tmp(name: &str, text: &str) -> String {
    // 並列に走るテストが同じファイルを書き合わないよう、呼び出しごとに別のフォルダにする
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("uso800-r57-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn inst_json(n: usize) -> String {
    let atoms: Vec<String> = (0..n).map(|i| format!("\"r{i}\"")).collect();
    let rows: Vec<String> = (0..n).map(|i| format!("[\"r{i}\",\"@Off\"]")).collect();
    format!(
        "{{\"sigs\":{{\"R\":[{}]}},\"fields\":{{\"s\":[{}]}}}}",
        atoms.join(","),
        rows.join(",")
    )
}

fn eval(n: usize, extra: &[&str]) -> (i32, String) {
    let spec = tmp("many.uso", SPEC);
    let inst = tmp(&format!("inst{n}.json"), &inst_json(n));
    let mut args = vec![
        "eval",
        &spec,
        "--cmd",
        "Table",
        "--expr",
        "R",
        "--inst-from",
        &inst,
    ];
    args.extend_from_slice(extra);
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(&args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

#[test]
fn thousand_atoms_still_evaluate() {
    let (code, s) = eval(1000, &["--plain"]);
    assert_eq!(code, 0, "{s}");
    assert!(s.contains("全部で 1000 組"), "値が出る: {s}");
}

#[test]
fn eleven_hundred_atoms_say_why_and_what_to_do() {
    let (code, s) = eval(1100, &["--plain"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains("resource_limit"), "{s}");
    assert!(s.contains("理由: [E0901]"), "理由が出る: {s}");
    assert!(s.contains("原子 1102 個の 2 項"), "原子の数と項数: {s}");
    assert!(s.contains("1102^2 = 1214404 > 2^20"), "積と上限: {s}");
    assert!(s.contains("`s`"), "最大の項数の関係: {s}");
    assert!(s.contains("インスタンスを分けて"), "対処: {s}");
}

#[test]
fn eleven_hundred_atoms_json_has_structured_reason() {
    let (code, s) = eval(1100, &["--json"]);
    assert_eq!(code, 1, "{s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["status"], "resource_limit");
    assert_eq!(v["errors"][0]["kind"], "no_solution");
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("E0901")
    );
    assert!(
        v["errors"][0]["message_en"]
            .as_str()
            .unwrap()
            .contains("Reason")
    );
    assert_eq!(v["diagnostics"][0]["code"], "E0901");
    assert!(
        v["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("1102^2")
    );
    assert!(v["commands"].is_array() && v["hint"].is_string());
}

#[test]
fn check_with_large_scope_explains_the_same_way() {
    let f = tmp("wide.uso", "sig A { r: A -> A }\nrun Big { } for 200 A\n");
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["run", &f, "--plain"])
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("E0901"), "{s}");
    assert!(s.contains("200^3") || s.contains("201^3"), "積が出る: {s}");
    assert!(s.contains("`r`"), "関係名が出る: {s}");
}

#[test]
fn eval_without_limit_has_no_reason_line() {
    let f = tmp(
        "unsat.uso",
        "sig A {}\nfact { no A }\nrun Z { some A } for 3\n",
    );
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["eval", &f, "--expr", "A", "--plain"])
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(!s.contains("理由:"), "{s}");
}
