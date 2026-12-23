//! 無界の検査（`unbounded steps`・`--unbounded`・`--max-k`。Round 17）の結合テスト。

use std::process::{Command, Output};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn spec(name: &str) -> String {
    format!(
        "{}/../uso800-core/tests/unbounded/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn run(args: &[&str]) -> (Output, String) {
    let out = bin().args(args).output().unwrap();
    let s = String::from_utf8(out.stdout.clone()).unwrap();
    (out, s)
}

#[test]
fn holds_is_reported_with_k_and_the_honest_scope() {
    // cycle8.uso の 0 番: 安全性が k = 6 で決着する
    let f = spec("cycle8.uso");
    let (out, s) = run(&["check", &f, "--cmd", "0"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(
        s.contains("-u- どんなに長いトレースでも、嘘は見つかりません！（k = 6 で決着"),
        "{s}"
    );
    assert!(s.contains("unbounded steps"), "{s}");
    assert!(s.contains("原子の数（スコープ）は有限のまま"), "{s}");
    let (out, s) = run(&["check", &f, "--cmd", "0", "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(
        s.contains("反例なし: どの長さのトレースでも成り立つ（k = 6。スコープ:"),
        "{s}"
    );
    assert!(!s.contains("どんなに"), "{s}");
}

#[test]
fn violation_is_the_shortest_trace_and_says_unbounded() {
    let f = spec("counter.uso");
    let (out, s) = run(&["check", &f, "--cmd", "1", "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("違反: Never15"), "{s}");
    assert!(s.contains("トレースの長さは無制限"), "{s}");
    assert!(s.contains("反例は状態 16 個"), "{s}");
    assert!(s.contains("state 15"), "{s}");
    // 10 steps の有界の検査は見逃す（ok）
    let (out, s) = run(&["check", &f, "--cmd", "0", "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(s.contains("反例なし（スコープ:"), "{s}");
    assert!(s.contains("10 steps"), "{s}");
}

#[test]
fn max_k_stops_with_an_undecided_resource_limit() {
    let f = spec("cycle8.uso");
    let (out, s) = run(&["check", &f, "--cmd", "0", "--max-k", "3"]);
    assert_eq!(out.status.code(), Some(3), "{s}");
    assert!(
        s.contains("決着がつきませんでした（k = 3 まで試しました）"),
        "{s}"
    );
    assert!(s.contains("--max-k"), "{s}");
    let (out, s) = run(&["check", &f, "--cmd", "0", "--max-k", "3", "--plain"]);
    assert_eq!(out.status.code(), Some(3), "{s}");
    assert!(s.contains("未決着: k = 3 まで"), "{s}");
    let (out, _) = run(&["check", &f, "--max-k", "0"]);
    assert_eq!(out.status.code(), Some(64), "usage エラー");
}

#[test]
fn json_has_unbounded_marks() {
    let f = spec("cycle8.uso");
    let (out, s) = run(&["check", &f, "--cmd", "0", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "ok");
    assert_eq!(v["bounds"]["steps"], serde_json::Value::Null);
    assert_eq!(v["bounds"]["steps_unbounded"], true);
    assert_eq!(v["bounds"]["complete"], false);
    assert_eq!(v["result"]["unbounded"]["verdict"], "holds");
    assert_eq!(v["result"]["unbounded"]["k"], 6);
    let (_, s) = run(&["check", &f, "--cmd", "1", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["status"], "violation");
    assert_eq!(v["result"]["unbounded"]["verdict"], "violated");
    assert_eq!(v["result"]["unbounded"]["k"], 4);
}

#[test]
fn unbounded_flag_applies_to_eligible_checks_only() {
    // counter.uso の 0 番は `10 steps`。--unbounded で無界になり、反例が見つかる
    let f = spec("counter.uso");
    let (out, s) = run(&["check", &f, "--cmd", "0", "--unbounded", "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("反例は状態 16 個"), "{s}");
    // 使えないコマンド（入れ子の時相演算子・check deadlock）は、書いたとおりの有界の検査のまま（断らない）
    let dir = std::env::temp_dir().join(format!("uso800-unb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("live.uso");
    std::fs::write(
        &p,
        "enum Bit { O, I }\none sig C { var b: one Bit }\ninit { C.b = O }\naction inc[c: C] { c.b = O  c.b' = I }\nassert Live { eventually (C.b = O until C.b = I) }\ncheck Live for 1 C, 5 steps\ncheck deadlock for 1 C, 5 steps\n",
    )
    .unwrap();
    let path = p.to_str().unwrap();
    let (out, s) = run(&["check", path, "--unbounded", "--plain"]);
    // スコープの行に無界の印は付かず、無界にできなかったことが注意の行（Round 31）に出る
    assert!(
        !s.lines()
            .any(|l| l.contains("スコープ") && l.contains("unbounded steps")),
        "{s}"
    );
    assert!(s.contains("5 steps"), "{s}");
    assert!(s.contains("--unbounded を頼まれましたが"), "{s}");
    assert_ne!(out.status.code(), Some(2), "断ってはいけない: {s}");
    // 書いたとおり `unbounded steps` と明示したものは、使えなければ「未対応」で理由つきで断る
    let q = dir.join("live2.uso");
    std::fs::write(
        &q,
        "enum Bit { O, I }\none sig C { var b: one Bit }\ninit { C.b = O }\naction inc[c: C] { c.b = O  c.b' = I }\nassert Live { eventually (C.b = O until C.b = I) }\ncheck Live for 1 C, unbounded steps\n",
    )
    .unwrap();
    let (out, s) = run(&["check", q.to_str().unwrap(), "--plain"]);
    assert_eq!(out.status.code(), Some(2), "{s}");
    assert!(s.contains("未対応:"), "{s}");
    assert!(s.contains("always P"), "{s}");
    assert!(s.contains("活性"), "{s}");
    // 活性（`eventually P`）は、`--unbounded` で無界になる（Round 20）。公平性なしなので、何もせず止まり続けるのが反例
    let r = dir.join("live3.uso");
    std::fs::write(
        &r,
        "enum Bit { O, I }\none sig C { var b: one Bit }\ninit { C.b = O }\naction inc[c: C] { c.b = O  c.b' = I }\nassert Live { eventually C.b = I }\ncheck Live for 1 C, 5 steps\n",
    )
    .unwrap();
    let (out, s) = run(&["check", r.to_str().unwrap(), "--unbounded", "--plain"]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    assert!(s.contains("unbounded steps"), "{s}");
    assert!(s.contains("recurrence-diameter"), "{s}");
    let _ = std::fs::remove_dir_all(&dir);
    // run / test では使えないオプション
    let (out, _) = run(&["run", &f, "--unbounded"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn mutex_holds_at_k1_with_symmetry_breaking() {
    // process が 3 つの相互排除（対称性の除去が有効）。1-帰納的なので k = 1 で決着する
    let f = spec("mutex.uso");
    let (_, a) = run(&["check", &f, "--cmd", "0", "--json"]);
    let a: serde_json::Value = serde_json::from_str(&a).unwrap();
    assert_eq!(a["stats"]["symmetry_breaking"], true);
    assert_eq!(a["result"]["unbounded"]["verdict"], "holds");
    assert_eq!(a["result"]["unbounded"]["k"], 1);
}

// ---- `--liveness k-liveness`（Round 25） ----

fn kl_spec(name: &str) -> String {
    format!(
        "{}/../uso800-core/tests/k_liveness/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn k_liveness_flag_proves_what_the_default_cannot_decide() {
    let f = kl_spec("procs_blocked.uso");
    // 再帰の直径だけ（`--liveness recurrence-diameter`）は、k = 8 では決着しない（終了コード 3）。
    // 既定は `auto`（Round 45）なので、決着する
    let (out, s) = run(&["check", &f, "--cmd", "0", "--max-k", "8", "--plain"]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    // 明示すると、決着しない
    let (out, s) = run(&[
        "check",
        &f,
        "--cmd",
        "0",
        "--max-k",
        "8",
        "--liveness",
        "recurrence-diameter",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(3), "{s}");
    assert!(s.contains("未決着"), "{s}");
    // k-liveness なら成り立つ
    let (out, s) = run(&[
        "check",
        &f,
        "--cmd",
        "0",
        "--max-k",
        "8",
        "--liveness",
        "k-liveness",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(
        s.contains("反例なし: どの長さのトレースでも成り立つ（k = 1"),
        "{s}"
    );
    assert!(s.contains("k-liveness"), "{s}");
    // 反例は、どちらの方式でも同じ（終了コード 1）
    let (out, s) = run(&[
        "check",
        &f,
        "--cmd",
        "3",
        "--max-k",
        "8",
        "--liveness",
        "k-liveness",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(1), "{s}");
    // JSON
    let (out, s) = run(&[
        "check",
        &f,
        "--cmd",
        "0",
        "--max-k",
        "8",
        "--liveness=k-liveness",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    let u = &v["result"]["unbounded"];
    assert_eq!(u["method"], "k-liveness");
    assert_eq!(u["verdict"], "holds");
    assert_eq!(u["requested_k_liveness"], true);
    assert_eq!(u["k_liveness"]["rounds"], 0);
    // 不正な値と、check 以外
    let (out, _) = run(&["check", &f, "--liveness", "nope"]);
    assert_eq!(out.status.code(), Some(64));
    let (out, _) = run(&["run", &f, "--liveness", "k-liveness"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn k_liveness_with_unbounded_flag_leaves_safety_on_k_induction() {
    // `--unbounded` と一緒に使える。安全性の検査は、これまでどおり k-induction
    let f = spec("cycle8.uso");
    let (out, s) = run(&[
        "check",
        &f,
        "--cmd",
        "0",
        "--unbounded",
        "--liveness",
        "k-liveness",
        "--plain",
    ]);
    assert_eq!(out.status.code(), Some(0), "{s}");
    assert!(
        s.contains("（k = 6。スコープ:") && !s.contains("k-liveness"),
        "{s}"
    );
}
