//! Round 117（r114-001・r114-002）: `trace` が 1 つの遷移で試す引数の組の数に上限（既定 2^20 = 1,048,576。
//! `--max-assignments N` で変える）を持ち、超えたら総当たりの前に断る（`resource_limit`・E0903・終了コード 3）。
//! 引数の定義域の評価を使い回しても、判定・JSON は変わらない。

use std::process::Command;
use std::time::Instant;

fn tmp(name: &str, text: &str) -> String {
    // テストは並列に動くので、呼び出しごとに別のディレクトリにする
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("uso800-r117-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

/// 整数の引数 2 つ（a1・a2）を持つ操作。触れない z は変えない。
const SPEC2: &str = "one sig S { var f1: one Int, var f2: one Int, var z: one Int }\n\
init { S.f1 = 0 and S.f2 = 0 and S.z = 0 }\n\
action act[a1: Int, a2: Int] {\n  S.f1' = a1\n  S.f2' = a2\n}\n";

/// 遷移 3 本（f1・f2 を変える）。`bits` と `actions` の書き方を差し替える。
fn log2(bits: u32, actions: &str, last_z: i32) -> String {
    format!(
        r#"{{"bits": {bits}, "sigs": {{}}, "states": [
 {{"f1": [["S", 0]], "f2": [["S", 0]], "z": [["S", 0]]}},
 {{"f1": [["S", -3]], "f2": [["S", 1]], "z": [["S", 0]]}},
 {{"f1": [["S", 5]], "f2": [["S", -2]], "z": [["S", 0]]}},
 {{"f1": [["S", 7]], "f2": [["S", 4]], "z": [["S", {last_z}]]}}]{actions}}}"#
    )
}

const ACT_FULL: &str = r#", "actions": [{"name":"act","args":{"a1":-3,"a2":1}},{"name":"act","args":{"a1":5,"a2":-2}},{"name":"act","args":{"a1":7,"a2":4}}]"#;
const ACT_NAME: &str = r#", "actions": [{"name":"act"},{"name":"act"},{"name":"act"}]"#;
const ACT_PARTIAL: &str = r#", "actions": [{"name":"act","args":{"a1":-3}},{"name":"act","args":{"a1":5}},{"name":"act","args":{"a1":7}}]"#;

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

fn trace(spec: &str, log: &str, extra: &[&str]) -> Out {
    let s = tmp("s.uso", spec);
    let l = tmp("l.json", log);
    let mut args = vec!["trace", s.as_str(), l.as_str()];
    args.extend_from_slice(extra);
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(&args)
        .output()
        .unwrap();
    Out {
        code: out.status.code().unwrap(),
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

fn json(spec: &str, log: &str, extra: &[&str]) -> (i32, serde_json::Value) {
    let mut a = vec!["--json"];
    a.extend_from_slice(extra);
    let o = trace(spec, log, &a);
    let v: serde_json::Value = serde_json::from_str(&o.stdout)
        .unwrap_or_else(|e| panic!("JSON でない: {e}\n{}\n{}", o.stdout, o.stderr));
    (o.code, v)
}

fn codes(v: &serde_json::Value) -> Vec<String> {
    v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn over_limit_refuses_before_enumerating() {
    // 4 bits・引数 2 つ = 256 組 > 10
    let (code, v) = json(SPEC2, &log2(4, ACT_NAME, 0), &["--max-assignments", "10"]);
    assert_eq!(code, 3, "{v}");
    assert_eq!(v["status"], "resource_limit", "{v}");
    assert_eq!(codes(&v), vec!["E0903"], "{v}");
    assert!(v["result"].is_null(), "{v}");
    let d = &v["diagnostics"][0];
    let ja = d["message"].as_str().unwrap();
    let en = d["message_en"].as_str().unwrap();
    for needle in ["256", "10", "act", "--max-assignments", "actions", "bits"] {
        assert!(ja.contains(needle), "{needle}: {ja}");
    }
    for needle in ["256", "10", "act", "--max-assignments", "actions", "bits"] {
        assert!(en.contains(needle), "{needle}: {en}");
    }
    // 何番目の遷移かも言う
    assert!(ja.contains("0→1"), "{ja}");
}

#[test]
fn over_limit_text_output_has_code_and_exit_3() {
    let o = trace(
        SPEC2,
        &log2(4, ACT_NAME, 0),
        &["--plain", "--max-assignments", "10"],
    );
    assert_eq!(o.code, 3, "{}{}", o.stdout, o.stderr);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.contains("E0903"), "{all}");
    assert!(all.contains("--max-assignments"), "{all}");
}

#[test]
fn default_limit_is_2_pow_20_and_refuses_quickly() {
    // 11 bits・引数 2 つ = 2^22 組 > 2^20。総当たりに入らず、すぐ断る
    let t = Instant::now();
    let (code, v) = json(SPEC2, &log2(11, "", 0), &[]);
    assert!(t.elapsed().as_secs() < 20, "遅すぎる: {:?}", t.elapsed());
    assert_eq!(code, 3, "{v}");
    assert_eq!(codes(&v), vec!["E0903"], "{v}");
    let ja = v["diagnostics"][0]["message"].as_str().unwrap();
    assert!(ja.contains("4194304"), "{ja}");
    assert!(ja.contains("1048576"), "{ja}");
}

#[test]
fn under_limit_is_unchanged() {
    // 既定の上限の下（256 組）は、これまでどおり
    let (code, v) = json(SPEC2, &log2(4, ACT_NAME, 0), &[]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["status"], "conforms", "{v}");
    // ちょうど上限の数（256）は通る。1 つ下は断る（超えたら断る）
    let (code, v) = json(SPEC2, &log2(4, ACT_NAME, 0), &["--max-assignments", "256"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = json(SPEC2, &log2(4, ACT_NAME, 0), &["--max-assignments", "255"]);
    assert_eq!(code, 3, "{v}");
    // 説明できない遷移（z が変わる）も、上限の下なら、これまでどおりずれとして報告する
    let (code, v) = json(SPEC2, &log2(4, ACT_NAME, 1), &[]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["status"], "diverges", "{v}");
}

#[test]
fn fixed_args_in_log_bypass_the_count() {
    // 全部の引数を書いたログは、1 組しか試さない。上限が 1 でも通る
    let (code, v) = json(SPEC2, &log2(4, ACT_FULL, 0), &["--max-assignments", "1"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["status"], "conforms", "{v}");
    // 10 bits でも、既定の上限のままで通る（速い）
    let t = Instant::now();
    let (code, v) = json(SPEC2, &log2(10, ACT_FULL, 0), &[]);
    assert_eq!(code, 0, "{v}");
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}

#[test]
fn partly_fixed_args_count_only_the_free_ones() {
    // a1 だけ書く: 自由な引数は a2 の 16 個
    let (code, v) = json(
        SPEC2,
        &log2(4, ACT_PARTIAL, 0),
        &["--max-assignments", "16"],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = json(
        SPEC2,
        &log2(4, ACT_PARTIAL, 0),
        &["--max-assignments", "15"],
    );
    assert_eq!(code, 3, "{v}");
    assert_eq!(codes(&v), vec!["E0903"], "{v}");
}

#[test]
fn no_actions_in_log_sums_over_all_candidate_actions() {
    // actions を書かないと、仕様のすべての action を試す。2 つの action の合計で数える
    let spec = format!("{SPEC2}action act2[b1: Int] {{\n  S.f1' = b1\n  S.f2' = S.f2\n}}\n");
    // act 256 + act2 16 = 272
    let (code, v) = json(&spec, &log2(4, "", 0), &["--max-assignments", "272"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = json(&spec, &log2(4, "", 0), &["--max-assignments", "271"]);
    assert_eq!(code, 3, "{v}");
    assert!(
        v["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("272"),
        "{v}"
    );
}

#[test]
fn raising_the_limit_lets_it_through() {
    // 6 bits・引数 2 つ = 4096 組
    let (code, v) = json(SPEC2, &log2(6, ACT_NAME, 0), &["--max-assignments", "1000"]);
    assert_eq!(code, 3, "{v}");
    let (code, v) = json(SPEC2, &log2(6, ACT_NAME, 0), &["--max-assignments", "5000"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["status"], "conforms", "{v}");
}

#[test]
fn invalid_max_assignments_is_a_usage_error() {
    for bad in ["0", "-1", "abc", "4294967296", ""] {
        let o = trace(SPEC2, &log2(4, ACT_NAME, 0), &["--max-assignments", bad]);
        assert_eq!(o.code, 64, "{bad}: {}{}", o.stdout, o.stderr);
        assert!(
            o.stderr.contains("--max-assignments"),
            "{bad}: {}",
            o.stderr
        );
    }
    let o = trace(SPEC2, &log2(4, ACT_NAME, 0), &["--max-assignments"]);
    assert_eq!(o.code, 64, "{}{}", o.stdout, o.stderr);
    // 範囲の端は通る
    let (code, _) = json(
        SPEC2,
        &log2(4, ACT_NAME, 0),
        &["--max-assignments", "4294967295"],
    );
    assert_eq!(code, 0);
    let (code, _) = json(SPEC2, &log2(4, ACT_FULL, 0), &["--max-assignments=1"]);
    assert_eq!(code, 0);
}

#[test]
fn dependent_domains_are_counted_and_unchanged() {
    // 後の引数の定義域が前の引数に依る（`b: a.nxt`）。使い回せない場合も、判定は変わらない
    let spec = "sig N { nxt: set N }\n\
one sig S { var at: one N, var hops: one Int }\n\
init { S.hops = 0 }\n\
action step[a: N, b: a.nxt] {\n  S.at = a\n  S.at' = b\n  S.hops' = plus[S.hops, 1]\n}\n";
    let log = r#"{"sigs":{"N":["n0","n1","n2"]},"static":{"nxt":[["n0","n1"],["n0","n2"],["n1","n2"],["n2","n0"]]},"bits":4,
 "states":[{"at":[["S","n0"]],"hops":[["S",0]]},{"at":[["S","n2"]],"hops":[["S",1]]},{"at":[["S","n0"]],"hops":[["S",2]]}]}"#;
    let (code, v) = json(spec, log, &[]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["status"], "conforms", "{v}");
    // 偽のずれ（hops が飛ぶ）は、候補の引数の組まで同じに報告される
    let bad = log.replace(r#""hops":[["S",2]]"#, r#""hops":[["S",5]]"#);
    let (code, v) = json(spec, &bad, &[]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["result"]["divergence"]["kind"], "transition", "{v}");
}

#[test]
fn dependent_domain_count_is_exact_when_small() {
    // `b: a.nxt` の定義域は前の引数に依る。数え上げで数える（nxt の行は 4 つ）
    let spec = "sig N { nxt: set N }\n\
one sig S { var at: one N, var hops: one Int }\n\
init { S.hops = 0 }\n\
action step[a: N, b: a.nxt] {\n  S.at = a\n  S.at' = b\n  S.hops' = plus[S.hops, 1]\n}\n";
    let log = r#"{"sigs":{"N":["n0","n1","n2"]},"static":{"nxt":[["n0","n1"],["n0","n2"],["n1","n2"],["n2","n0"]]},"bits":4,
 "states":[{"at":[["S","n0"]],"hops":[["S",0]]},{"at":[["S","n2"]],"hops":[["S",1]]},{"at":[["S","n0"]],"hops":[["S",2]]}]}"#;
    let (code, v) = json(spec, log, &["--max-assignments", "3"]);
    assert_eq!(code, 3, "{v}");
    assert_eq!(codes(&v), vec!["E0903"], "{v}");
    assert!(
        v["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("4 組"),
        "{v}"
    );
    let (code, v) = json(spec, log, &["--max-assignments", "4"]);
    assert_eq!(code, 0, "{v}");
}
