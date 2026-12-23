//! Round 37 の CLI: `#X` の桁あふれの警告（E0332）・`--inst-from` の整数・`eval --json` の `inst_name`・
//! `--brief`・`q.^f` の修正案。

use std::process::Command;

use serde_json::Value;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r37-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let p = dir.join(format!("{n}-{name}"));
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn json_of(args: &[&str]) -> Value {
    let (_, o, e) = run(args);
    serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o} {e}"))
}

fn codes(v: &Value) -> Vec<String> {
    v["diagnostics"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| d["code"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

// ---- E0332: #X の桁あふれ ----

const CARD: &str = "\
sig Case { n: lone Case }
pred big { #Case >= 3 }
run big for 8 Case
run big for 8 Case, 5 bits
run big for 3 Case
";

#[test]
fn card_overflow_warns_when_scope_exceeds_width() {
    let f = tmp("card.uso", CARD);
    // 4 bits は 7 まで。Case 8 は超える
    let r = json_of(&["run", &f, "--cmd", "0", "--json"]);
    assert!(codes(&r).contains(&"E0332".to_string()), "{r}");
    let msg = r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "E0332")
        .unwrap()["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(msg.contains("#Case") && msg.contains("5 bits"), "{msg}");
    // 結果そのもの（意味）は変えない
    assert_eq!(r["status"], "sat");
    // 幅を上げれば出ない（8 は 5 bits で表せる）
    let r = json_of(&["run", &f, "--cmd", "1", "--json"]);
    assert!(!codes(&r).contains(&"E0332".to_string()), "{r}");
    // スコープが小さければ出ない
    let r = json_of(&["run", &f, "--cmd", "2", "--json"]);
    assert!(!codes(&r).contains(&"E0332".to_string()), "{r}");
    // 人が読む表示にも出る
    let (_, o, _) = run(&["run", &f, "--cmd", "0", "--plain"]);
    assert!(o.contains("警告 [E0332]"), "{o}");
}

#[test]
fn card_overflow_with_inst_from_atoms() {
    let f = tmp(
        "cardinst.uso",
        "sig Case {}\nassert Few { #Case < 100 }\ncheck Few for 3\n",
    );
    let j = tmp(
        "cardinst.json",
        r#"{"sigs":{"Case":["a1","a2","a3","a4","a5","a6","a7","a8","a9"]}}"#,
    );
    let r = json_of(&["check", &f, "--inst-from", &j, "--json"]);
    assert!(codes(&r).contains(&"E0332".to_string()), "{r}");
}

#[test]
fn card_overflow_not_flagged_without_card() {
    let f = tmp(
        "nocard.uso",
        "sig Case {}\nrun { some Case } for 8 Case\nrun { #Case > 0 } for 7 Case\n",
    );
    let r = json_of(&["run", &f, "--cmd", "0", "--json"]);
    assert!(!codes(&r).contains(&"E0332".to_string()), "{r}");
    let r = json_of(&["run", &f, "--cmd", "1", "--json"]);
    assert!(!codes(&r).contains(&"E0332".to_string()), "{r}");
}

// ---- --inst-from の整数 ----

const TASKS: &str = "\
sig Task { size: one Int }
assert Small { all t: Task | t.size < 3 }
check Small for 3
run { some t: Task | t.size = 3 } for 3
";

#[test]
fn inst_from_integer_field() {
    let f = tmp("tasks.uso", TASKS);
    let j = tmp(
        "tasks.json",
        r#"{"sigs":{"Task":["t1","t2"]},"fields":{"size":[["t1",3],["t2",-2]]}}"#,
    );
    let r = json_of(&["check", &f, "--cmd", "0", "--inst-from", &j, "--json"]);
    assert_eq!(r["status"], "violation", "{r}");
    let rels = r["result"]["instance"]["relations"].as_array().unwrap();
    let size = rels.iter().find(|x| x["name"] == "size").unwrap();
    assert_eq!(size["tuples"].as_array().unwrap().len(), 2, "{size}");
    // 値を変える（t1 の size を 1 にすれば、表明は成り立つ）
    let j2 = tmp(
        "tasks2.json",
        r#"{"sigs":{"Task":["t1"]},"fields":{"size":[["t1",1]]}}"#,
    );
    let r = json_of(&["check", &f, "--cmd", "0", "--inst-from", &j2, "--json"]);
    assert_eq!(r["status"], "ok", "{r}");
}

#[test]
fn inst_from_integer_out_of_width_is_e0360() {
    let f = tmp("tasks.uso", TASKS);
    let j = tmp(
        "tasks-big.json",
        r#"{"sigs":{"Task":["t1"]},"fields":{"size":[["t1",9]]}}"#,
    );
    let (code, o, e) = run(&["check", &f, "--cmd", "0", "--inst-from", &j, "--plain"]);
    assert_ne!(code, 0);
    assert!(format!("{o}{e}").contains("E0360"), "{o}{e}");
    // 幅を上げれば通る
    let f2 = tmp(
        "tasks5.uso",
        "sig Task { size: one Int }\nassert Small { all t: Task | t.size < 20 }\ncheck Small for 3, 6 bits\n",
    );
    let r = json_of(&["check", &f2, "--inst-from", &j, "--json"]);
    assert_eq!(r["status"], "ok", "{r}");
}

#[test]
fn inst_from_integer_shape_errors() {
    let f = tmp("tasks.uso", TASKS);
    for bad in [
        r#"{"sigs":{"Task":[1]}}"#,
        r#"{"fields":{"size":[["t1",1.5]]}}"#,
    ] {
        let j = tmp("bad.json", bad);
        let (code, _, e) = run(&["check", &f, "--inst-from", &j]);
        assert_eq!(code, 64, "{bad}: {e}");
        assert!(e.contains("E0360"), "{bad}: {e}");
    }
    // 整数のフィールドでない列に整数を書くと型検査の誤り
    let f3 = tmp("plain.uso", "sig A { f: set A }\nrun { some A } for 3\n");
    let j = tmp(
        "plain.json",
        r#"{"sigs":{"A":["a1"]},"fields":{"f":[["a1",2]]}}"#,
    );
    let (code, o, e) = run(&["run", &f3, "--inst-from", &j, "--plain"]);
    assert_ne!(code, 0);
    assert!(format!("{o}{e}").contains("E0316"), "{o}{e}");
}

// ---- eval --json の inst_name ----

#[test]
fn eval_atoms_carry_inst_name() {
    let f = tmp("tasks.uso", TASKS);
    let j = tmp(
        "tasks.json",
        r#"{"sigs":{"Task":["t1","t2"]},"fields":{"size":[["t1",3],["t2",-2]]}}"#,
    );
    let v = json_of(&[
        "eval",
        &f,
        "--cmd",
        "0",
        "--inst-from",
        &j,
        "--expr",
        "Task",
        "--json",
    ]);
    let tuples = v["value"]["tuples"].as_array().unwrap();
    let names: Vec<&str> = tuples
        .iter()
        .map(|t| t[0]["inst_name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["t1", "t2"], "{v}");
    // --plain の表示も、inst の名前で出す（Round 40）
    let (_, plain, _) = run(&[
        "eval",
        &f,
        "--cmd",
        "0",
        "--inst-from",
        &j,
        "--expr",
        "Task",
        "--plain",
    ]);
    assert_eq!(plain.trim(), "{t1, t2}", "{plain}");
    // inst のないときは出ない
    let v = json_of(&["eval", &f, "--cmd", "1", "--expr", "Task", "--json"]);
    let t = &v["value"]["tuples"];
    if let Some(first) = t.as_array().and_then(|a| a.first()) {
        assert!(first[0].get("inst_name").is_none(), "{v}");
    }
}

// ---- --brief ----

#[test]
fn brief_prints_one_line_per_command() {
    let spec = format!("{}/../../examples/perm.uso", env!("CARGO_MANIFEST_DIR"));
    let (code, o, _) = run(&["check", &spec, "--all", "--brief"]);
    assert_eq!(code, 1);
    let lines: Vec<&str> = o
        .lines()
        .filter(|l| l.starts_with("check ") || l.starts_with("run"))
        .collect();
    assert_eq!(lines.len(), 2, "{o}");
    assert!(
        lines[0].contains("反例あり") && lines[0].contains("違反: StaffCannotReadSecret"),
        "{o}"
    );
    assert!(lines[0].contains("証人: s = S0、d = D0"), "{o}");
    assert!(lines[1].contains("例あり"), "{o}");
    // 全体の出力は、見出しのある通常の表示より短い
    let (_, full, _) = run(&["check", &spec, "--all"]);
    assert!(o.len() < full.len() / 2, "{o}\n---\n{full}");
}

#[test]
fn brief_conflicts_with_json_and_test() {
    let spec = format!("{}/../../examples/perm.uso", env!("CARGO_MANIFEST_DIR"));
    let (code, _, e) = run(&["check", &spec, "--brief", "--json"]);
    assert_eq!(code, 64, "{e}");
    assert!(e.contains("--brief"), "{e}");
    let (code, _, _) = run(&["test", &spec, "--brief"]);
    assert_eq!(code, 64);
}

// ---- q.^f の修正案 ----

#[test]
fn closure_after_dot_suggests_join() {
    let f = tmp(
        "dot.uso",
        "sig N { next: lone N }\npred p[q: N] { some q.^next }\nrun p\n",
    );
    let v = json_of(&["parse", &f, "--json"]);
    let d = &v["diagnostics"][0];
    assert_eq!(d["code"], "E0201", "{v}");
    assert!(d["message"].as_str().unwrap().contains(">>"), "{v}");
    assert_eq!(d["fix"]["replacement"], " >> ^", "{v}");
    // 提案どおりに直すと通る
    let g = tmp(
        "dot-fixed.uso",
        "sig N { next: lone N }\npred p[q: N] { some q >> ^next }\nrun p\n",
    );
    let (code, _, e) = run(&["run", &g, "--plain"]);
    assert_eq!(code, 0, "{e}");
}
