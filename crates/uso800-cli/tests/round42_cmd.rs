//! Round 42（ある事例の検査で見つけた不足の直し）の回帰テスト。
//! - 無界の検査で `P implies always Q` が使える（以前は有界へ切り替わっていた）
//! - 使えない形の理由に、書き直し方が出る
//! - `check deadlock` が、sig が空のインスタンスの行き止まりを報告するとき、E0355 の注意が付く

use std::process::Command;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r42-{}", std::process::id()));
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

fn json(args: &[&str]) -> Vec<serde_json::Value> {
    let (_, o) = run(args);
    match serde_json::from_str::<serde_json::Value>(&o).unwrap_or_else(|e| panic!("{e}: {o}")) {
        serde_json::Value::Array(a) => a,
        v => vec![v],
    }
}

const IMPL_SPEC: &str = "enum St { Ok, Bad }
sig H { var d: one St }
init { all h: H | h.d = Ok }
action fail[h: H] { h.d = Ok  h.d' = Bad }
assert Holds { (some h: H | h.d = Ok) implies always (all h: H | h.d = Ok or h.d = Bad) }
check Holds for 2 H, 5 steps
assert Broken { (all h: H | h.d = Ok) implies always (all h: H | h.d = Ok) }
check Broken for 2 H, 5 steps
";

#[test]
fn unbounded_handles_p_implies_always_q() {
    let f = tmp("impl.uso", IMPL_SPEC);
    let rs = json(&["check", &f, "--unbounded", "--json"]);
    assert_eq!(rs.len(), 2);
    // 成り立つほう: 無界で決着し（有界への切り替えの印がない）、k-帰納法
    assert_eq!(rs[0]["status"], "ok", "{}", rs[0]);
    assert_eq!(
        rs[0]["result"]["unbounded"]["verdict"], "holds",
        "{}",
        rs[0]
    );
    assert_eq!(rs[0]["result"]["unbounded"]["method"], "k-induction");
    assert!(rs[0].get("unbounded_fallback").is_none(), "{}", rs[0]);
    // 破れるほう: 前提が最初の状態で成り立ち、あとで破れる反例
    assert_eq!(rs[1]["status"], "violation", "{}", rs[1]);
    assert_eq!(rs[1]["result"]["unbounded"]["verdict"], "violated");
}

#[test]
fn premise_only_constrains_the_first_state() {
    // 前提が最初の状態で偽なら、あとで Q が破れても表明は成り立つ（P は最初の状態にだけ効く）
    let src = "enum St { Ok, Bad }
sig H { var d: one St }
init { all h: H | h.d = Ok }
action fail[h: H] { h.d = Ok  h.d' = Bad }
assert FirstFalse { (some h: H | h.d = Bad) implies always (all h: H | h.d = Ok) }
check FirstFalse for 2 H, 5 steps
";
    let f = tmp("first.uso", src);
    let rs = json(&["check", &f, "--unbounded", "--json"]);
    assert_eq!(rs[0]["status"], "ok", "{}", rs[0]);
    assert_eq!(
        rs[0]["result"]["unbounded"]["verdict"], "holds",
        "{}",
        rs[0]
    );
}

#[test]
fn fallback_message_suggests_a_rewrite() {
    // 含意の中の `always` に `'` がある形は、まだ有界。理由に書き直し方が出る
    let src = "enum St { Ok, Bad }
sig H { var d: one St }
init { all h: H | h.d = Ok }
action fail[h: H] { h.d = Ok  h.d' = Bad }
assert Prime { (some h: H | h.d = Ok) implies always (all h: H | h.d' = h.d) }
check Prime for 2 H, 4 steps
";
    let f = tmp("prime.uso", src);
    let rs = json(&["check", &f, "--unbounded", "--json"]);
    let fb = &rs[0]["unbounded_fallback"];
    assert_eq!(fb["requested"], true, "{}", rs[0]);
    let reasons = fb["reasons"].to_string();
    assert!(reasons.contains("P implies always Q"), "{reasons}");
    assert!(reasons.contains("always (P implies Q)"), "{reasons}");
}

const DEADLOCK: &str = "sig Dev { var s: one Dev }
action a { some Dev }
check deadlock for 2 Dev, 3 steps
";

#[test]
fn deadlock_with_empty_sig_gets_a_note() {
    let f = tmp("dl.uso", DEADLOCK);
    let rs = json(&["check", &f, "--json"]);
    assert_eq!(rs[0]["status"], "deadlock", "{}", rs[0]);
    let d = rs[0]["diagnostics"].as_array().unwrap();
    let w = d.iter().find(|d| d["code"] == "E0355").expect("E0355");
    assert_eq!(w["severity"], "warning");
    assert!(w["message"].as_str().unwrap().contains("some Dev"), "{w}");
    let (_, plain) = run(&["check", &f, "--plain"]);
    assert!(plain.contains("[E0355]"), "{plain}");
}

#[test]
fn deadlock_note_is_gone_with_a_nonempty_constraint_and_for_real_dead_ends() {
    // `invariant { some Dev }` を足すと、原子のある世界で調べるので、行き止まりなし（action a は実行できる）
    let src = DEADLOCK.replace("action a", "invariant { some Dev }\naction a");
    let f = tmp("dl2.uso", &src);
    let rs = json(&["check", &f, "--json"]);
    assert_eq!(rs[0]["status"], "ok", "{}", rs[0]);
    // 原子のあるふつうの行き止まりには、注意を付けない
    let src = "sig Dev { var s: one Dev }
action a[d: Dev] { d.s != d  d.s' = d }
check deadlock for 2 Dev, 3 steps
";
    let f = tmp("dl3.uso", src);
    let rs = json(&["check", &f, "--json"]);
    assert_eq!(rs[0]["status"], "deadlock", "{}", rs[0]);
    assert!(
        rs[0]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["code"] != "E0355"),
        "{}",
        rs[0]
    );
}
