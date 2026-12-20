//! Round 55（Idz の定期レビューの検査で見つけた不足の修正）の回帰テスト。
//! B41: 整数を `var` のフィールド（`one`・`lone`）に持つ時相の `check` が重かった。
//! `c.f`（`f` は `one`・`lone` の 2 項のフィールド）を整数にするとき、64 個（8 bits なら 256 個）の原子の和を、
//! 加算木で作っていた。多重度のおかげで高々 1 つの原子なので、ビットごとの OR で作る。答えは変わらない。

use std::process::Command;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r55-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn run_json(f: &str, extra: &[&str]) -> serde_json::Value {
    let mut args = vec!["check", f, "--json", "--plain", "--no-overflow-check"];
    args.extend_from_slice(extra);
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(&args)
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("JSON でない: {e}\n{}", String::from_utf8_lossy(&out.stdout)))
}

const REVIEW: &str = "
sig Card { var use: one Int, var due: one Int }
fun interval[u: Int]: one Int { u <= 1 => 14 else (u = 2 => 30 else 60) }
init { all c: Card | c.use = 0 and c.due = 14 }
action review[c: Card] {
  c.use' = plus[c.use, 1]
  c.due' = plus[c.due, interval[plus[c.use, 1]]]
}
assert DueGrows { always all c: Card | c.due >= 14 }
assert UseSmall { always all c: Card | c.use <= 3 }
assert UseTiny { always all c: Card | c.use <= 1 }
assert DueSmall { always all c: Card | c.due <= 40 }
check DueGrows for 1 Card, 4 steps, 8 bits
check UseSmall for 1 Card, 4 steps, 8 bits
check UseTiny for 1 Card, 4 steps, 8 bits
check DueSmall for 1 Card, 4 steps, 8 bits
";

#[test]
fn var_int_field_answers_are_unchanged() {
    let f = tmp("review.uso", REVIEW);
    let status = |i: &str| {
        let r = run_json(&f, &["--cmd", i]);
        r["status"].as_str().unwrap().to_string()
    };
    // 成り立つ表明は反例なし、嘘の表明は反例が出る
    assert_eq!(status("0"), "ok");
    assert_eq!(status("1"), "ok");
    assert_eq!(status("2"), "violation");
    assert_eq!(status("3"), "violation");
    // 反例の値も正しい（use は 2 になった時点で 1 を超える）
    let r = run_json(&f, &["--cmd", "2"]);
    let text = r.to_string();
    assert!(text.contains("\"use\""), "{text}");
}

#[test]
fn var_int_field_circuit_stays_small() {
    // 旧版は 8 bits・4 歩で節が 100 万近く（原子 256 個の和を、状態・使うところごとに加算木で作っていた）。
    // 時間ではなく節の数で見る（機械の速さに左右されない）。
    let f = tmp("review_small.uso", REVIEW);
    let r = run_json(&f, &["--cmd", "0"]);
    let clauses = r["stats"]["clauses"].as_u64().unwrap();
    assert!(clauses < 400_000, "節が多すぎる: {clauses}");
}

#[test]
fn lone_int_field_empty_reads_as_zero_and_set_field_still_sums() {
    // `lone` が空なら整数としては 0。`set` のフィールドは、これまでどおり要素の和（加算木）。
    let src = "
sig Box { var one_: lone Int, var many: set Int }
init { all b: Box | no b.one_ and 3 in b.many and 4 in b.many and #b.many = 2 }
assert EmptyIsZero { all b: Box | no b.one_ implies plus[b.one_, 0] = 0 }
assert SetSums { all b: Box | plus[b.many, 0] = 7 }
assert SetNotSix { all b: Box | plus[b.many, 0] = 6 }
check EmptyIsZero for 1 Box, 1 steps, 5 bits
check SetSums for 1 Box, 1 steps, 5 bits
check SetNotSix for 1 Box, 1 steps, 5 bits
";
    let f = tmp("lone.uso", src);
    let st = |i: &str| {
        run_json(&f, &["--cmd", i])["status"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(st("0"), "ok");
    assert_eq!(st("1"), "ok");
    assert_eq!(st("2"), "violation");
}

#[test]
fn partial_log_with_unknown_int_field_is_judged_exactly() {
    // 未知を含むログの検査は、構造の制約を 1 つずつ足して食い違いの場所を探す。多重度を前提にした整数の形は使わない（B41）。
    // 未知の整数は 1 通りに決まり、食い違うログは、正しい場所（遷移 1→2）を指す。
    let spec = tmp(
        "cnt.uso",
        "sig Cnt { var n: one Int }\ninit { all c: Cnt | c.n = 0 }\naction inc[c: Cnt] { c.n' = plus[c.n, 1] }\n",
    );
    let ok = tmp(
        "cnt-ok.json",
        r#"{ "sigs": { "Cnt": ["c"] }, "states": [ { "n": [["c", 0]] }, { "n": null }, { "n": [["c", 2]] } ] }"#,
    );
    let bad = tmp(
        "cnt-bad.json",
        r#"{ "sigs": { "Cnt": ["c"] }, "states": [ { "n": [["c", 0]] }, { "n": null }, { "n": [["c", 3]] } ] }"#,
    );
    let go = |log: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
            .args(["trace", &spec, log, "--plain"])
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
        )
    };
    let (c, s) = go(&ok);
    assert_eq!(c, 0, "{s}");
    assert!(s.contains("状態 1: n = c -> 1"), "{s}");
    let (c, s) = go(&bad);
    assert_eq!(c, 1, "{s}");
    assert!(s.starts_with("不一致: 遷移 1→2"), "{s}");
}

#[test]
fn field_multiplicity_stays_in_the_core() {
    // `a.x` を整数として読む式は、`x` の多重度（`one`）を前提にした形で作る。
    // そのフィールドの制約は、矛盾の原因を絞るときに外さない（外すと SAT になる題材。必ず core の must に入る）
    let src = "
sig A { x: one Int }
invariant { all a: A | 5 in a.x }
assert Is5 { all a: A | a.x = 5 }
check Is5 for 1 A, 4 bits
";
    let f = tmp("core.uso", src);
    let r = run_json(&f, &[]);
    assert_eq!(r["status"], "ok");
    let must = r["result"]["core"]["must"].as_array().expect("core.must");
    assert!(
        must.iter().any(|d| d["decl"] == "field A.x"),
        "field A.x が core にない: {r}"
    );
}

#[test]
fn field_multiplicity_stays_in_the_core_even_if_the_proof_skips_it() {
    // 対称性の除去を止めると、証明がフィールドの制約を使わないことがある。それでも、外せない制約は must に残す
    let src = "
option symmetry = off
sig Item { price: one Int }
run { #Item = 2 and (all i: Item | i.price = 3) and (sum i: Item | i.price) = 7 } for 2 Item, 5 bits
";
    let f = tmp("core2.uso", src);
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(["run", &f, "--json", "--plain"])
        .output()
        .unwrap();
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let must = r["result"]["core"]["must"].as_array().expect("core.must");
    assert!(
        must.iter().any(|d| d["decl"] == "field Item.price"),
        "field Item.price が core にない: {r}"
    );
}
