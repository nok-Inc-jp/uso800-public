//! 探索の操作（`--fork K`・`--new init|config|trace`・`--anchor N`。Round 19）の CLI。
//! 結果 JSON を前の解と比べて、条件（状態 K までの一致・構造の一致/不一致・初期状態の違い）を確かめる。

use std::process::Command;

use serde_json::Value;

fn spec(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-explore-{}", std::process::id()));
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

const FREE: &str = "one sig F {}
sig A { var up: set F, tag: set F }
run { eventually (some up) and (eventually no up) } for exactly 2 A, 3 steps
";

fn json(args: &[&str]) -> Vec<Value> {
    let (_, o, e) = run(args);
    let v: Value = serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o} {e}"));
    match v {
        Value::Array(a) => a,
        x => vec![x],
    }
}

fn trace(r: &Value) -> &Value {
    &r["result"]["trace"]
}

fn static_rel(r: &Value) -> &Value {
    &trace(r)["static"]["relations"]
}

fn state(r: &Value, i: usize) -> &Value {
    &trace(r)["states"][i]
}

#[test]
fn fork_keeps_the_prefix_and_differs_after() {
    let f = spec("free.uso", FREE);
    let anchor = &json(&["run", &f, "--json"])[0].clone();
    let rs = json(&["run", &f, "--json", "--fork", "1", "--next", "5"]);
    assert!(!rs.is_empty());
    for r in &rs {
        let e = &r["explore"];
        assert_eq!(e["op"], "fork");
        assert_eq!(e["k"], 1);
        assert_eq!(e["anchor"], 1);
        assert_eq!(r["status"], "sat");
        // 構造と、状態 0・1 が前の解と同じ
        assert_eq!(static_rel(r), static_rel(anchor));
        assert_eq!(state(r, 0)["relations"], state(anchor, 0)["relations"]);
        assert_eq!(state(r, 1)["changes"], state(anchor, 1)["changes"]);
        // 全体は違う（状態 1 まで同じなので、戻り先が違うはず）
        assert_ne!(trace(r)["loop_to"], trace(anchor)["loop_to"]);
    }
}

#[test]
fn new_trace_keeps_structure_and_init() {
    let f = spec("free.uso", FREE);
    let anchor = &json(&["run", &f, "--json"])[0].clone();
    let rs = json(&["run", &f, "--json", "--new", "trace", "--next", "5"]);
    assert!(!rs.is_empty());
    for r in &rs {
        assert_eq!(r["explore"]["op"], "new_trace");
        assert_eq!(static_rel(r), static_rel(anchor));
        assert_eq!(state(r, 0)["relations"], state(anchor, 0)["relations"]);
        assert_ne!(trace(r), trace(anchor));
    }
}

#[test]
fn new_init_keeps_structure_and_changes_init() {
    let f = spec("free.uso", FREE);
    let anchor = &json(&["run", &f, "--json"])[0].clone();
    let rs = json(&["run", &f, "--json", "--new", "init", "--next", "5"]);
    assert!(!rs.is_empty());
    let mut inits: Vec<&Value> = Vec::new();
    for r in &rs {
        assert_eq!(r["explore"]["op"], "new_init");
        assert_eq!(static_rel(r), static_rel(anchor));
        assert_ne!(state(r, 0)["relations"], state(anchor, 0)["relations"]);
        assert!(
            !inits.contains(&&state(r, 0)["relations"]),
            "初期状態が重なった"
        );
        inits.push(&state(r, 0)["relations"]);
    }
}

#[test]
fn new_config_changes_structure() {
    let f = spec("free.uso", FREE);
    let anchor = &json(&["run", &f, "--json"])[0].clone();
    let rs = json(&["run", &f, "--json", "--new", "config", "--next", "5"]);
    assert!(!rs.is_empty());
    for r in &rs {
        assert_eq!(r["explore"]["op"], "new_config");
        assert_ne!(static_rel(r), static_rel(anchor));
    }
}

#[test]
fn exhausted_is_reported() {
    // 構造が 1 通りしかない仕様: new config は「別のインスタンスはありません」
    let f = spec(
        "one.uso",
        "one sig F {}\nsig A { var up: set F }\nrun { eventually some up } for exactly 2 A, 2 steps\n",
    );
    let rs = json(&["run", &f, "--json", "--new", "config", "--next", "3"]);
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0]["explore"]["found"], 0);
    assert_eq!(rs[0]["explore"]["exhausted"], true);
    assert!(rs[0]["result"].is_null());
    let (code, o, _) = run(&["run", &f, "--new", "config", "--plain"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("別のインスタンスはありません"), "{o}");
    // 解の数が上限に届かずに尽きる場合は、最後の解に exhausted が付く
    let rs = json(&["run", &f, "--json", "--new", "trace", "--next", "50"]);
    assert!(rs.last().unwrap()["explore"]["exhausted"] == true);
}

#[test]
fn anchor_chooses_the_starting_solution() {
    let f = spec("free.uso", FREE);
    let second = &json(&["run", &f, "--json", "--next", "2"])[1].clone();
    let rs = json(&[
        "run", &f, "--json", "--anchor", "2", "--new", "trace", "--next", "3",
    ]);
    for r in &rs {
        assert_eq!(r["explore"]["anchor"], 2);
        assert_eq!(static_rel(r), static_rel(second));
        assert_eq!(state(r, 0)["relations"], state(second, 0)["relations"]);
    }
}

#[test]
fn refusals_are_clear() {
    let f = spec("free.uso", FREE);
    let st = spec("st.uso", "sig N { e: set N }\nrun { some e } for 2 N\n");
    for args in [
        vec!["run", &st, "--fork", "0"],
        vec!["run", &st, "--new", "init"],
        vec!["run", &st, "--new", "trace"],
    ] {
        let (code, _, e) = run(&args);
        assert_eq!(code, 64, "{args:?}");
        assert!(e.contains("E0010"), "{e}");
        assert!(e.contains("new config"), "{e}");
    }
    // 時相でない仕様の new config は通る
    let (code, o, _) = run(&["run", &st, "--new", "config", "--plain"]);
    assert_eq!(code, 0, "{o}");
    let (code, _, e) = run(&["run", &f, "--fork", "9"]);
    assert_eq!(code, 64);
    assert!(e.contains("E0011"), "{e}");
    let (code, _, e) = run(&["run", &f, "--anchor", "99", "--new", "trace"]);
    assert_eq!(code, 64);
    assert!(e.contains("E0013"), "{e}");
    let (code, _, _) = run(&["run", &f, "--fork", "1", "--new", "init"]);
    assert_eq!(code, 64);
    let (code, _, _) = run(&["run", &f, "--anchor", "2"]);
    assert_eq!(code, 64);
    let (code, _, e) = run(&["run", &f, "--new", "x"]);
    assert_eq!(code, 64);
    assert!(e.contains("init・config・trace"), "{e}");
}

#[test]
fn check_counterexamples_can_be_explored() {
    let f = spec(
        "chk.uso",
        "one sig F {}\nsig A { var up: set F, tag: set F }\ninit { no up }\naction on[a: A] { no a.up  a.up' = F }\ncheck { always no up } for exactly 2 A, 3 steps\n",
    );
    let (code, o, _) = run(&["check", &f, "--new", "config", "--next", "2", "--plain"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("探索 [new config]"), "{o}");
}
