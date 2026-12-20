//! Round 50（ある事例の検査で見つかった不足の修正）の回帰テスト。
//! B35: `eval` の式で `inst`・`--inst-from` の原子の名前（`a1`・`` `a1 ``）を書けなかった。
//! B36: `--inst-from` が結果 JSON（`instance`・`trace`）を受けなかった。
//! B37: `eval` が解を見つけられないとき、ほかのコマンドの選び方を案内しなかった。
//! B38: ログの曖昧なフィールド名の診断が、書ける形（`Owner.name`）の候補を出さなかった。
//! B39: `--unbounded` が `always (P implies after Q)` で有界に戻る理由が、一般的な文だけだった。

use std::process::Command;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r50-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

const ART: &str = "sig Art { next: lone Art, size: lone Int }\nrun { some Art } for 3\n";
const ART_JSON: &str = r#"{"sigs":{"Art":["a1","a2"]},"fields":{"next":[["a1","a2"]]}}"#;

// ---- B35: 式の中の原子の名前 ----

#[test]
fn eval_accepts_inst_atom_names_bare_and_backticked() {
    let f = tmp("art.uso", ART);
    let j = tmp("art.json", ART_JSON);
    for e in ["a1.next", "`a1.next"] {
        let (code, s) = run(&["eval", &f, "--inst-from", &j, "--expr", e, "--plain"]);
        assert_eq!(code, 0, "{e}: {s}");
        assert_eq!(s.trim(), "{a2}", "{e}: {s}");
    }
}

#[test]
fn eval_accepts_backticked_display_labels() {
    let f = tmp("art2.uso", ART);
    let (code, s) = run(&["eval", &f, "--expr", "`A0", "--plain"]);
    assert_eq!(code, 0, "{s}");
    assert_eq!(s.trim(), "{A0}");
}

#[test]
fn eval_unknown_backtick_atom_lists_the_names() {
    let f = tmp("art3.uso", ART);
    let j = tmp("art3.json", ART_JSON);
    let (code, s) = run(&["eval", &f, "--inst-from", &j, "--expr", "`zz", "--plain"]);
    assert_eq!(code, 2, "{s}");
    assert!(
        s.contains("`a1") && s.contains("`a2"),
        "使える名前を出す: {s}"
    );
    assert!(!s.contains("example の外"), "「未対応」の文ではない: {s}");
}

// ---- B36: 結果 JSON をそのまま渡す ----

#[test]
fn inst_from_accepts_a_result_json() {
    let f = tmp(
        "art4.uso",
        "sig Art { next: lone Art }\nrun { some a: Art | some a.next } for 3\n",
    );
    let (code, res) = run(&["run", &f, "--json"]);
    assert_eq!(code, 0, "{res}");
    let rj = tmp("art4.result.json", &res);
    // 結果の全体・result・result.instance のどれでも同じ
    let v: serde_json::Value = serde_json::from_str(&res).unwrap();
    let inst = tmp("art4.instance.json", &v["result"]["instance"].to_string());
    for p in [&rj, &inst] {
        let (code, s) = run(&[
            "eval",
            &f,
            "--inst-from",
            p,
            "--expr",
            "#Art.next",
            "--plain",
        ]);
        assert_eq!(code, 0, "{p}: {s}");
        assert_eq!(s.trim(), "1", "{p}: {s}");
    }
}

#[test]
fn inst_from_accepts_the_static_part_of_a_trace() {
    let src = "enum S { Lo, Hi }\nsig N { link: lone N, var lvl: one S }\n\
               init { all n: N | n.lvl = Lo }\naction up[n: N] { n.lvl' = Hi }\n\
               run { some n: N | some n.link } for 2 N, 3 steps\n";
    let f = tmp("trace.uso", src);
    let (code, res) = run(&["run", &f, "--json"]);
    assert_eq!(code, 0, "{res}");
    let rj = tmp("trace.result.json", &res);
    let (code, s) = run(&[
        "eval",
        &f,
        "--inst-from",
        &rj,
        "--expr",
        "some N.link",
        "--plain",
    ]);
    assert_eq!(code, 0, "{s}");
    assert!(s.contains("true"), "{s}");
}

#[test]
fn inst_from_rejects_an_array_and_a_resultless_json_with_guidance() {
    let f = tmp("art5.uso", ART);
    let a = tmp("arr.json", "[]");
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["eval", &f, "--inst-from", &a, "--expr", "Art"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(64));
    let e = String::from_utf8(out.stderr).unwrap();
    assert!(e.contains("E0360") && e.contains("配列"), "{e}");
    let n = tmp(
        "null.json",
        r#"{"status":"unsat","command":{},"result":null}"#,
    );
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["eval", &f, "--inst-from", &n, "--expr", "Art"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(64));
    let e = String::from_utf8(out.stderr).unwrap();
    assert!(e.contains("E0360") && e.contains("null"), "{e}");
}

// ---- B37: 解のないコマンドの案内 ----

#[test]
fn eval_without_instance_lists_the_other_commands() {
    let f = tmp(
        "unsat.uso",
        "sig A {}\nrun Impossible { #A > 5 } for 2\nrun Ok { some A } for 2\n",
    );
    let (code, s) = run(&["eval", &f, "--cmd", "Impossible", "--expr", "A", "--plain"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains("--cmd"), "{s}");
    assert!(
        s.contains("0: run Impossible") && s.contains("1: run Ok"),
        "{s}"
    );
    let (_, j) = run(&["eval", &f, "--cmd", "Impossible", "--expr", "A", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert_eq!(v["commands"][1]["name"], "Ok");
    assert!(v["hint"].as_str().unwrap().contains("--cmd"));
    // 既定の選び方は変えない: --cmd を省くと、最初に解があるコマンドを使う
    let (code, s) = run(&["eval", &f, "--expr", "some A", "--plain"]);
    assert_eq!(code, 0, "{s}");
}

// ---- B38: ログの曖昧なフィールド名 ----

#[test]
fn trace_ambiguous_field_lists_owner_forms() {
    let spec = tmp(
        "amb.uso",
        "sig Art { month: lone Int }\nsig Key { month: lone Int }\nrun { } for 2\n",
    );
    let log = tmp(
        "amb.log.json",
        r#"{ "sigs": { "Art": ["a"] }, "static": { "month": [] } }"#,
    );
    let (code, s) = run(&["trace", &spec, &log, "--plain"]);
    assert_eq!(code, 2, "{s}");
    assert!(s.contains("E0702"), "{s}");
    assert!(
        s.contains("Art.month") && s.contains("Key.month"),
        "候補を出す: {s}"
    );
    // 持ち主の違う `Owner.name` は、その名前のフィールドがある sig を案内する
    let log = tmp(
        "amb2.log.json",
        r#"{ "sigs": { "Art": ["a"] }, "static": { "Nope.month": [] } }"#,
    );
    let (_, s) = run(&["trace", &spec, &log, "--plain"]);
    assert!(s.contains("Art.month") && s.contains("Key.month"), "{s}");
}

// ---- B39: --unbounded が戻る理由 ----

#[test]
fn unbounded_after_property_says_it_is_a_transition_property() {
    let src = "enum Flag { On, Off }\none sig D { var pub: one Flag }\n\
               action keep { D.pub' = D.pub }\naction on { D.pub' = On }\n\
               init { D.pub = Off }\n\
               assert Stays { always (D.pub = On implies after D.pub = On) }\n\
               check Stays for 3 steps\n";
    let f = tmp("after.uso", src);
    let (code, s) = run(&["check", &f, "--unbounded", "--plain"]);
    assert_eq!(code, 0, "{s}");
    assert!(s.contains("有界で調べました"), "戻ったことを出す: {s}");
    assert!(s.contains("遷移の性質"), "理由を具体的に出す: {s}");
    let (_, j) = run(&["check", &f, "--unbounded", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert_eq!(v["unbounded_fallback"]["requested"], true);
    assert!(
        v["unbounded_fallback"]["reasons"][0]
            .as_str()
            .unwrap()
            .contains("遷移の性質")
    );
    // 答えは変わらない（--unbounded なしと同じ）
    let (code2, _) = run(&["check", &f, "--plain"]);
    assert_eq!(code, code2);
}
