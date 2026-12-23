//! Round 112: 反例の件数（r109-008。`check --violators`）と、`--brief` の束縛の数（r109-007）。
//! - `--violators`: `check` の反例で、表明が外側の `all x: S | …` のとき、破る原子の件数・一覧を出す（評価器で数える。判定は変えない）。
//! - `--brief` と `--inst-from`: 事実が束縛した sig・欄の数を 1 行出す。

use std::process::Command;

fn run(args: &[&str]) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
        out.status.code().unwrap_or(-1),
    )
}

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r112-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SPEC: &str = "sig Rec { link: set Rec }\n\
assert EveryLinked { all r: Rec | some r.link }\n\
assert NotAll { some r: Rec | some r.link }\n\
check EveryLinked for 6 Rec\n\
check NotAll for 6 Rec\n";

/// r1〜r5 のうち、link を持つのは r1・r3 だけ。破るのは r2・r4・r5。
const FACTS: &str = r#"{ "sigs": { "Rec": ["r1","r2","r3","r4","r5"] },
  "fields": { "link": [["r1","r2"],["r3","r4"]] } }"#;

/// p1〜p6 のうち、link を持つのは p1 だけ。破るのは p2〜p6（連番）。
const FACTS_RANGE: &str = r#"{ "sigs": { "Rec": ["p1","p2","p3","p4","p5","p6"] },
  "fields": { "link": [["p1","p2"]] } }"#;

// ---- r109-008: --violators

#[test]
fn violators_text_lists_count_and_atoms() {
    let f = tmp("v1.uso", SPEC);
    let j = tmp("v1.json", FACTS);
    let (o, e, code) = run(&[
        "check",
        &f,
        "--cmd",
        "EveryLinked",
        "--plain",
        "--violators",
        "--inst-from",
        &j,
    ]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(
        o.contains("違反した r: 3 個（Rec 5 個のうち）: r2、r4、r5"),
        "{o}"
    );
}

#[test]
fn violators_range_form_for_consecutive_atoms() {
    let f = tmp("v2.uso", SPEC);
    let j = tmp("v2.json", FACTS_RANGE);
    let (o, _, code) = run(&[
        "check",
        &f,
        "--cmd",
        "EveryLinked",
        "--plain",
        "--violators",
        "--inst-from",
        &j,
    ]);
    assert_eq!(code, 1);
    assert!(
        o.contains("違反した r: 5 個（Rec 6 個のうち）: p2〜p6"),
        "{o}"
    );
}

#[test]
fn violators_json_field() {
    let f = tmp("v3.uso", SPEC);
    let j = tmp("v3.json", FACTS);
    let (o, e, code) = run(&[
        "check",
        &f,
        "--cmd",
        "EveryLinked",
        "--json",
        "--violators",
        "--inst-from",
        &j,
    ]);
    assert_eq!(code, 1, "{o}{e}");
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    let vi = &v["violators"];
    assert_eq!(vi["available"], true, "{o}");
    assert_eq!(vi["count"], 3);
    assert_eq!(vi["total"], 5);
    assert_eq!(vi["vars"][0], "r");
    assert_eq!(vi["domain"], "Rec");
    assert_eq!(vi["truncated"], false);
    let names: Vec<&str> = vi["tuples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t[0]["inst_name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["r2", "r4", "r5"]);
}

#[test]
fn without_option_json_and_text_are_unchanged() {
    let f = tmp("v4.uso", SPEC);
    let j = tmp("v4.json", FACTS);
    let (o, _, code) = run(&[
        "check",
        &f,
        "--cmd",
        "EveryLinked",
        "--json",
        "--inst-from",
        &j,
    ]);
    assert_eq!(code, 1);
    assert!(!o.contains("violators"), "{o}");
    let (o, _, _) = run(&[
        "check",
        &f,
        "--cmd",
        "EveryLinked",
        "--plain",
        "--inst-from",
        &j,
    ]);
    assert!(!o.contains("違反した r"), "{o}");
    assert!(!o.contains("違反の件数"), "{o}");
}

#[test]
fn violators_does_not_change_verdict_or_exit_code() {
    let f = tmp("v5.uso", SPEC);
    let j = tmp("v5.json", FACTS);
    let (a, _, ca) = run(&["check", &f, "--all", "--brief", "--inst-from", &j]);
    let (b, _, cb) = run(&[
        "check",
        &f,
        "--all",
        "--brief",
        "--violators",
        "--inst-from",
        &j,
    ]);
    assert_eq!(ca, cb);
    // 判定の行は同じ（--violators は行を足すだけ）
    for l in a.lines() {
        assert!(b.contains(l), "{l}\n---\n{b}");
    }
}

#[test]
fn violators_brief_adds_a_line_after_the_result() {
    let f = tmp("v6.uso", SPEC);
    let j = tmp("v6.json", FACTS);
    let (o, _, code) = run(&[
        "check",
        &f,
        "--cmd",
        "EveryLinked",
        "--brief",
        "--violators",
        "--inst-from",
        &j,
    ]);
    assert_eq!(code, 1);
    assert!(o.contains("反例あり"), "{o}");
    assert!(
        o.contains("違反した r: 3 個（Rec 5 個のうち）: r2、r4、r5"),
        "{o}"
    );
}

#[test]
fn violators_without_facts_counts_on_the_found_instance() {
    let f = tmp("v7.uso", SPEC);
    let (o, _, code) = run(&["check", &f, "--cmd", "EveryLinked", "--json", "--violators"]);
    assert_eq!(code, 1);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["violators"]["available"], true, "{o}");
    assert!(v["violators"]["count"].as_u64().unwrap() >= 1);
}

#[test]
fn violators_unavailable_for_other_shapes() {
    let f = tmp("v8.uso", SPEC);
    let j = tmp("v8.json", FACTS);
    // `some r: Rec | …` は破る原子の一覧にならない（all の形だけ）
    let (o, _, code) = run(&[
        "check",
        &f,
        "--cmd",
        "NotAll",
        "--plain",
        "--violators",
        "--inst-from",
        &j,
    ]);
    // この事実では some r.link が成り立つので反例なし
    assert_eq!(code, 0, "{o}");
    assert!(!o.contains("違反した"), "{o}");
    let g = tmp(
        "v8b.uso",
        "sig Rec { link: set Rec }\nassert Bad { some r: Rec | no r.link }\ncheck Bad for 3 Rec\n",
    );
    let (o, _, code) = run(&["check", &g, "--plain", "--violators"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("違反の件数: この形の表明では出せません"), "{o}");
    assert!(o.contains("eval --expr"), "{o}");
    let (o, _, _) = run(&["check", &g, "--json", "--violators"]);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["violators"]["available"], false, "{o}");
    assert!(v["violators"]["reason"].as_str().unwrap().contains("all"));
}

#[test]
fn violators_ok_result_prints_nothing() {
    let f = tmp("v9.uso", SPEC);
    let j = tmp("v9.json", FACTS);
    let (o, _, code) = run(&[
        "check",
        &f,
        "--cmd",
        "NotAll",
        "--json",
        "--violators",
        "--inst-from",
        &j,
    ]);
    assert_eq!(code, 0, "{o}");
    assert!(!o.contains("violators"), "{o}");
}

#[test]
fn violators_multiple_variables_count_tuples() {
    let f = tmp(
        "v10.uso",
        "sig Rec { link: set Rec }\nassert Sym { all a, b: Rec | a in b.link implies b in a.link }\ncheck Sym for 3 Rec\n",
    );
    let j = tmp(
        "v10.json",
        r#"{ "sigs": {"Rec": ["x","y","z"]}, "fields": {"link": [["x","y"],["y","z"]]} }"#,
    );
    let (o, e, code) = run(&["check", &f, "--plain", "--violators", "--inst-from", &j]);
    assert_eq!(code, 1, "{o}{e}");
    // (y, x) と (z, y) を除いて対称ではない組: a=x,b=y ではなく、b.link に a がある組で a.link に b がないもの
    assert!(o.contains("違反した (a, b): 2 組"), "{o}");
}

#[test]
fn violators_temporal_counts_at_first_state() {
    let f = tmp(
        "v11.uso",
        "sig Item {}\none sig S { var done: set Item }\ninit { no S.done }\n\
action finish[i: Item] { i not in S.done  S.done' = S.done + i }\n\
assert NeverDone { all i: Item | always i not in S.done }\n\
check NeverDone for 2 Item, 3 steps\n",
    );
    let (o, e, code) = run(&["check", &f, "--plain", "--violators", "--json"]);
    assert_eq!(code, 1, "{o}{e}");
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["violators"]["available"], true, "{o}");
    assert!(v["violators"]["count"].as_u64().unwrap() >= 1, "{o}");
}

#[test]
fn violators_is_rejected_for_run_and_test() {
    let f = tmp("v12.uso", SPEC);
    let (_, e, code) = run(&["run", &f, "--violators"]);
    assert_eq!(code, 64, "{e}");
    let (_, e, code) = run(&["test", &f, "--violators"]);
    assert_eq!(code, 64, "{e}");
}

#[test]
fn violators_with_all_ignores_runs() {
    let f = tmp(
        "v13.uso",
        "sig Rec { link: set Rec }\nassert Every { all r: Rec | some r.link }\ncheck Every for 3 Rec\nrun { some Rec } for 3\n",
    );
    let (o, _, code) = run(&["check", &f, "--all", "--plain", "--violators"]);
    assert_eq!(code, 1);
    assert!(o.contains("違反した r:"), "{o}");
}

// ---- r109-007: --brief と --inst-from の束縛の数

#[test]
fn brief_with_inst_from_prints_binding_counts_once() {
    let f = tmp("b1.uso", SPEC);
    let j = tmp("b1.json", FACTS);
    let (o, _, code) = run(&["check", &f, "--all", "--brief", "--inst-from", &j]);
    assert_eq!(code, 1);
    let n = o
        .matches("事実で束縛: sig 1 / 欄 1（仕様の sig 1 / 欄 1 のうち）")
        .count();
    assert_eq!(n, 1, "{o}");
}

#[test]
fn brief_without_inst_from_has_no_binding_line() {
    let f = tmp("b2.uso", SPEC);
    let (o, _, _) = run(&["check", &f, "--all", "--brief"]);
    assert!(!o.contains("事実で束縛"), "{o}");
}

#[test]
fn inst_from_without_brief_has_no_binding_line() {
    let f = tmp("b3.uso", SPEC);
    let j = tmp("b3.json", FACTS);
    let (o, _, _) = run(&["check", &f, "--all", "--plain", "--inst-from", &j]);
    assert!(!o.contains("事実で束縛"), "{o}");
}

#[test]
fn brief_binding_counts_cover_merged_files_and_partial_facts() {
    let f = tmp(
        "b4.uso",
        "sig A { x: set A, y: set A }\nsig B { z: set A }\nassert P { all a: A | some a.x }\ncheck P for 3\n",
    );
    let j1 = tmp(
        "b4a.json",
        r#"{ "sigs": {"A": ["a1","a2"]}, "fields": {"x": [["a1","a2"]]} }"#,
    );
    let j2 = tmp(
        "b4b.json",
        r#"{ "sigs": {"B": ["b1"]}, "fields": {"z": [["b1","a1"]]} }"#,
    );
    let (o, e, _) = run(&[
        "check",
        &f,
        "--brief",
        "--inst-from",
        &j1,
        "--inst-from",
        &j2,
    ]);
    assert!(
        o.contains("事実で束縛: sig 2 / 欄 2（仕様の sig 2 / 欄 3 のうち）"),
        "{o}{e}"
    );
    // 1 つだけなら、そのファイルの分
    let (o, _, _) = run(&["check", &f, "--brief", "--inst-from", &j1]);
    assert!(
        o.contains("事実で束縛: sig 1 / 欄 1（仕様の sig 2 / 欄 3 のうち）"),
        "{o}"
    );
}

#[test]
fn brief_binding_line_keeps_verdict_and_exit_code() {
    let f = tmp("b5.uso", SPEC);
    let j = tmp("b5.json", FACTS);
    let (a, _, ca) = run(&["check", &f, "--all", "--brief", "--inst-from", &j]);
    let (_, _, cb) = run(&["check", &f, "--all", "--plain", "--inst-from", &j]);
    assert_eq!(ca, cb);
    assert!(a.contains("反例あり") && a.contains("反例なし"), "{a}");
}
