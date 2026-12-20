//! Round 45 の CLI: `x.(expr)` の診断（r42-001）・`--no-fairness`（r42-002）・`--no-overflow-check`（r44-001）・
//! 既定の活性の方式 `auto`（r35-001）・E0333 の決定的な上限。

use std::process::Command;

use serde_json::Value;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r45-{}", std::process::id()));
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
    let v: Value = serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o} {e}"));
    match v {
        Value::Array(mut a) => a.remove(0),
        v => v,
    }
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

// ---- r42-001: `d.(expr)` は書けない。診断が `d >> (expr)` を勧める ----

#[test]
fn dot_paren_suggests_the_join_operator() {
    let f = tmp(
        "dotparen.uso",
        "sig D {}\nsig E {}\nsig A { f: D -> E }\nassert t { all a: A, d: D | some d.(a.f) }\ncheck t\n",
    );
    let v = json_of(&["parse", &f, "--json"]);
    let d = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "E0201")
        .unwrap_or_else(|| panic!("E0201 がありません: {v}"));
    let m = d["message"].as_str().unwrap();
    assert!(m.contains("d >> (expr)"), "{m}");
    assert!(m.contains("d.(expr)"), "{m}");
    // 直し方も付く（`.` を ` >> ` にする）
    let fix = &d["fix"];
    assert!(fix.is_object(), "{d}");
    assert!(fix["replacement"].as_str().unwrap().contains(">>"), "{fix}");
}

// ---- r42-002: --no-fairness ----

const FAIR: &str = "\
enum Phase { Idle, Done }
one sig J { var ph: one Phase }
init { J.ph = Idle }
fair action finish[j: J] { j.ph = Idle  j.ph' = Done }
assert Terminates { eventually J.ph = Done }
check Terminates for 2, 6 steps
run Reach { eventually J.ph = Done } for 2, 6 steps
";

#[test]
fn no_fairness_drops_fairness_for_that_run_only() {
    let f = tmp("fair.uso", FAIR);
    let r = json_of(&["check", &f, "--cmd", "0", "--json"]);
    assert_eq!(r["status"], "ok", "{r}");
    assert_eq!(r["bounds"]["fairness"][0]["action"], "finish", "{r}");
    let r = json_of(&["check", &f, "--cmd", "0", "--json", "--no-fairness"]);
    assert_eq!(r["status"], "violation", "{r}");
    assert!(r["bounds"].get("fairness").is_none(), "{r}");
    // `option fairness = off` と同じ結果
    let off = tmp("fair-off.uso", &format!("option fairness = off\n{FAIR}"));
    let r2 = json_of(&["check", &off, "--cmd", "0", "--json"]);
    assert_eq!(r2["status"], r["status"]);
    // run にも付く
    let r = json_of(&["run", &f, "--cmd", "1", "--json", "--no-fairness"]);
    assert!(r["bounds"].get("fairness").is_none(), "{r}");
    // test には付かない
    let (code, _, e) = run(&["test", &f, "--no-fairness"]);
    assert_eq!(code, 64, "{e}");
}

// ---- r44-001: --no-overflow-check ----

const OVERFLOW: &str = "\
some sig D { n: one Int }
assert Small { all a, b: D | a.n >= 0 and b.n >= 0 implies plus[a.n, b.n] <= 7 }
check Small for 3 D, 4 bits
";

#[test]
fn no_overflow_check_stops_e0333_and_no_vacuity_does_not() {
    let f = tmp("ov.uso", OVERFLOW);
    let r = json_of(&["check", &f, "--json"]);
    assert!(codes(&r).contains(&"E0333".to_string()), "{r}");
    let r = json_of(&["check", &f, "--json", "--no-vacuity"]);
    assert!(codes(&r).contains(&"E0333".to_string()), "{r}");
    let r = json_of(&["check", &f, "--json", "--no-overflow-check"]);
    assert_eq!(r["status"], "ok");
    assert!(!codes(&r).contains(&"E0333".to_string()), "{r}");
    // 両方付ければ、どちらの確認もしない
    let r = json_of(&["check", &f, "--json", "--no-overflow-check", "--no-vacuity"]);
    assert!(!codes(&r).contains(&"E0333".to_string()), "{r}");
    // check だけ
    let (code, _, _) = run(&["run", &f, "--no-overflow-check"]);
    assert_eq!(code, 64);
}

// ---- E0333 の確認は決定的（時間でなく衝突の数で打ち切る） ----

#[test]
fn overflow_recheck_is_deterministic() {
    let f = tmp("ov-det.uso", OVERFLOW);
    let first = json_of(&["check", &f, "--json"]);
    let a = serde_json::to_string(&first["diagnostics"]).unwrap();
    for _ in 0..3 {
        let r = json_of(&["check", &f, "--json"]);
        assert_eq!(serde_json::to_string(&r["diagnostics"]).unwrap(), a);
    }
}

// ---- r35-001: 既定の活性の方式は auto ----

const LIVE: &str = "\
enum Phase { Idle, Done }
one sig J { var ph: one Phase }
init { J.ph = Idle }
fair action go[j: J] { j.ph = Idle  j.ph' = Done }
assert T { eventually J.ph = Done }
check T for 1 J, unbounded steps
";

#[test]
fn default_liveness_method_is_auto() {
    let f = tmp("live.uso", LIVE);
    let def = json_of(&["check", &f, "--json"]);
    let auto = json_of(&["check", &f, "--json", "--liveness", "auto"]);
    let rd = json_of(&["check", &f, "--json", "--liveness", "recurrence-diameter"]);
    // 判定は方式で変わらない
    assert_eq!(def["status"], auto["status"], "{def}");
    assert_eq!(def["status"], rd["status"], "{def}");
    // 既定は auto と同じ（方式の名前も）
    assert_eq!(
        def["result"]["unbounded"]["method"], auto["result"]["unbounded"]["method"],
        "{def}"
    );
}
