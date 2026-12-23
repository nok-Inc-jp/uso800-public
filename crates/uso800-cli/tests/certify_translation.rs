//! 変換の検算（回路 → CNF。`lean/certcheck` の `uso800-cnf-check`）の結合テスト。feature `cadical`。
//!
//! - 題材の UNSAT のコマンドすべてで一致すること（`certify.rs` の全題材のテストが各 CNF の `translation` を見る）
//! - 感度: 回路の書き出しを 1 か所変える・CNF を 1 か所変える、のどれでも不一致になること
//! - 一致すべき変更（節の並べ替え・リテラルの並べ替え・変数の付け替え）では一致すること
//! - CLI が、検算の失敗・検算できないことを証明書の状態に正しく反映すること
//!
//! Lean（`lake`）が必要。見つからなければ飛ばす。`USO800_LEAN=1` のときは必須。

#![cfg(feature = "cadical")]

mod certcheck_build;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn root(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn uso800(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap()
}

fn lean_ready() -> bool {
    let required = std::env::var("USO800_LEAN").is_ok_and(|v| v == "1");
    let have = std::env::var_os("USO800_LRAT_CHECK").is_some()
        || std::env::var_os("HOME").is_some_and(|h| Path::new(&h).join(".elan/bin/lake").is_file())
        || Command::new("lake").arg("--version").output().is_ok();
    assert!(
        have || !required,
        "USO800_LEAN=1 ですが lake が見つかりません"
    );
    if !have {
        eprintln!("lake が見つからないので、変換の検算のテストを飛ばします");
    }
    if have {
        certcheck_build::build_once();
    }
    have
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-trans-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn json(out: &Output) -> Vec<Value> {
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "JSON ではありません: {e}\n{}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    match v {
        Value::Array(a) => a,
        o => vec![o],
    }
}

/// 変換の検算の検査器（なければ、CLI に 1 度証明書を作らせて `lake build` させる）。
fn cnf_check_exe() -> PathBuf {
    if let Some(p) = std::env::var_os("USO800_CNF_CHECK") {
        return PathBuf::from(p);
    }
    let exe = root("lean/certcheck/.lake/build/bin/uso800-cnf-check");
    if !exe.is_file() {
        let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
        let out = uso800(&[
            "check",
            f.to_str().unwrap(),
            "--cmd",
            "0",
            "--certify",
            "--json",
        ]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(exe.is_file(), "{} がありません", exe.display());
    exe
}

/// 検算の結果（終了コード、status、reason）。
fn verify(circuit: &str, dimacs: &str, dir: &Path, stem: &str) -> (i32, String, String) {
    let (cp, dp) = (
        dir.join(format!("{stem}.circuit")),
        dir.join(format!("{stem}.cnf")),
    );
    std::fs::write(&cp, circuit).unwrap();
    std::fs::write(&dp, dimacs).unwrap();
    let out = Command::new(cnf_check_exe())
        .arg(&cp)
        .arg(&dp)
        .output()
        .unwrap();
    let v: Value = String::from_utf8_lossy(&out.stdout)
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str(l).ok())
        .unwrap_or(Value::Null);
    (
        out.status.code().unwrap_or(-1),
        v["status"].as_str().unwrap_or("").to_string(),
        v["reason"].as_str().unwrap_or("").to_string(),
    )
}

fn matched(r: &(i32, String, String)) -> bool {
    r.0 == 0 && r.1 == "matched"
}

// ---- 材料: 題材から取った（回路の書き出し、DIMACS） ----

struct Subject {
    name: String,
    circuit: String,
    dimacs: String,
}

/// 題材のファイルを `--certify-dir` つきで解き、UNSAT の CNF ごとに（回路、DIMACS）を集める。
fn subjects(files: &[&str], per_file: usize, dir: &Path) -> Vec<Subject> {
    let mut v = Vec::new();
    for (i, f) in files.iter().enumerate() {
        let path = root(f);
        let d = dir.join(format!("s{i}"));
        let out = uso800(&[
            "check",
            path.to_str().unwrap(),
            "--certify",
            "--certify-dir",
            d.to_str().unwrap(),
            "--solver",
            "cadical",
            "--json",
        ]);
        let mut got = Vec::new();
        for r in json(&out) {
            for c in r["certificate"]["checks"].as_array().into_iter().flatten() {
                assert_eq!(c["translation"]["status"], "checked", "{f}: {c}");
                let (Some(cnf), Some(circ)) = (
                    c["cnf_file"].as_str(),
                    c["translation"]["circuit_file"].as_str(),
                ) else {
                    continue;
                };
                got.push(Subject {
                    name: format!(
                        "{f} {}",
                        Path::new(cnf).file_name().unwrap().to_string_lossy()
                    ),
                    circuit: std::fs::read_to_string(circ).unwrap(),
                    dimacs: std::fs::read_to_string(cnf).unwrap(),
                });
            }
        }
        // 中くらいの大きさのものから取る（小さすぎると壊す場所がない。大きすぎると時間がかかる）
        got.retain(|s| s.circuit.lines().count() >= 30);
        got.sort_by_key(|s| s.circuit.len());
        v.extend(got.into_iter().take(per_file));
    }
    v
}

const FILES: [&str; 8] = [
    "crates/uso800-core/tests/alloy_classics/pigeonhole.uso",
    "examples/order.uso",
    "examples/perm.uso",
    "crates/uso800-core/tests/temporal_specs/invariant.uso",
    "crates/uso800-core/tests/inductive/mutex.uso",
    "crates/uso800-core/tests/int_specs/int_field.uso",
    "crates/uso800-core/tests/int_specs/temporal.uso",
    "crates/uso800-core/tests/string_specs/unique.uso",
];

fn existing(files: &[&str]) -> Vec<String> {
    files
        .iter()
        .filter(|f| root(f).is_file())
        .map(|f| f.to_string())
        .collect()
}

// ---- テキストの扱い ----

fn lines(s: &str) -> Vec<String> {
    s.lines().map(str::to_string).collect()
}

fn join(ls: &[String]) -> String {
    ls.join("\n") + "\n"
}

fn parse_dimacs(text: &str) -> (usize, Vec<Vec<i64>>) {
    let mut nv = 0;
    let mut cs = Vec::new();
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("p cnf ") {
            nv = rest.split_whitespace().next().unwrap().parse().unwrap();
        } else if !l.trim().is_empty() && !l.starts_with('c') {
            cs.push(
                l.split_whitespace()
                    .map(|t| t.parse::<i64>().unwrap())
                    .take_while(|&n| n != 0)
                    .collect(),
            );
        }
    }
    (nv, cs)
}

fn dimacs(nv: usize, cs: &[Vec<i64>]) -> String {
    let mut s = format!("p cnf {nv} {}\n", cs.len());
    for c in cs {
        for l in c {
            s.push_str(&format!("{l} "));
        }
        s.push_str("0\n");
    }
    s
}

/// 等間隔に最大 `n` 個の添字を選ぶ。
fn spread(len: usize, n: usize) -> Vec<usize> {
    if len == 0 {
        return Vec::new();
    }
    let n = n.min(len);
    (0..n).map(|i| i * len / n).collect()
}

fn ok_subjects() -> Option<Vec<Subject>> {
    if !lean_ready() {
        return None;
    }
    let dir = scratch(&format!("subjects-{:?}", std::thread::current().id()));
    let files = existing(&FILES);
    let refs: Vec<&str> = files.iter().map(String::as_str).collect();
    let v = subjects(&refs, 2, &dir);
    assert!(v.len() >= 6, "材料が少なすぎます: {}", v.len());
    eprintln!("材料: 題材の CNF {} 件", v.len());
    Some(v)
}

// ---- テスト ----

#[test]
fn unchanged_subjects_match() {
    let Some(subs) = ok_subjects() else {
        return;
    };
    let dir = scratch("unchanged");
    for s in &subs {
        let r = verify(&s.circuit, &s.dimacs, &dir, "x");
        assert!(matched(&r), "{}: {r:?}", s.name);
    }
}

#[test]
fn harmless_rewrites_still_match() {
    let Some(subs) = ok_subjects() else {
        return;
    };
    let dir = scratch("harmless");
    for s in &subs {
        let (nv, cs) = parse_dimacs(&s.dimacs);
        // 節の順を逆にする・節の中のリテラルの順を逆にする
        let mut rev: Vec<Vec<i64>> = cs.iter().rev().cloned().collect();
        for c in &mut rev {
            c.reverse();
        }
        let r = verify(&s.circuit, &dimacs(nv, &rev), &dir, "rev");
        assert!(matched(&r), "{} 並べ替え: {r:?}", s.name);
        // 変数の付け替え（v → nv + 1 - v）を、回路の `v` の行と CNF の両方に同じようにする
        let flip = |l: i64| -> i64 {
            let v = (nv as i64 + 1) - l.abs();
            if l < 0 { -v } else { v }
        };
        let renamed: Vec<Vec<i64>> = cs
            .iter()
            .map(|c| c.iter().map(|&l| flip(l)).collect())
            .collect();
        let circ: Vec<String> = lines(&s.circuit)
            .into_iter()
            .map(|l| {
                let t: Vec<&str> = l.split(' ').collect();
                if t.len() == 3 && t[0] == "v" {
                    format!("v {} {}", t[1], flip(t[2].parse().unwrap()))
                } else {
                    l
                }
            })
            .collect();
        let r = verify(&join(&circ), &dimacs(nv, &renamed), &dir, "ren");
        assert!(matched(&r), "{} 付け替え: {r:?}", s.name);
    }
}

#[test]
fn circuit_mutations_are_detected() {
    let Some(subs) = ok_subjects() else {
        return;
    };
    let dir = scratch("circ");
    let (mut tried, mut caught) = (0usize, 0usize);
    // 2 つの変数の割り当ての入れ替えは、回路に対称性（自己同型）があると同じ CNF になりうる（本当の欠陥ではない）。
    // だから個別には要求せず、ほとんどが見つかることだけを見る
    let (mut swaps, mut swaps_caught) = (0usize, 0usize);
    let mut check = |name: &str, what: &str, circ: Vec<String>, cnf: &str| {
        tried += 1;
        let r = verify(&join(&circ), cnf, &dir, "m");
        if matched(&r) {
            panic!("{name}: 回路の変更（{what}）が見つからなかった");
        }
        assert!(
            r.0 == 1 || r.0 == 2,
            "{name}: 終了コードが想定外 {r:?}（{what}）"
        );
        caught += 1;
    };
    for s in &subs {
        let ls = lines(&s.circuit);
        let ands: Vec<usize> = (0..ls.len())
            .filter(|&k| ls[k].starts_with("n ") && ls[k].contains(" a "))
            .collect();
        let vs: Vec<usize> = (0..ls.len()).filter(|&k| ls[k].starts_with("v ")).collect();
        // 1. AND の最初の子の否定ビットを反転する
        for &k in spread(ands.len(), 20).iter().map(|&i| &ands[i]) {
            let mut t: Vec<String> = ls.clone();
            let mut toks: Vec<String> = t[k].split(' ').map(str::to_string).collect();
            let g: u64 = toks[3].parse().unwrap();
            toks[3] = (g ^ 1).to_string();
            t[k] = toks.join(" ");
            check(
                &s.name,
                &format!("{} の子の否定を反転", ls[k]),
                t,
                &s.dimacs,
            );
        }
        // 2. AND の最初の子を別のゲートに替える（1 ゲートずらす: 節点番号 +1 のうち存在する最初のもの）
        for &k in spread(ands.len(), 10).iter().map(|&i| &ands[i]) {
            let mut toks: Vec<String> = ls[k].split(' ').map(str::to_string).collect();
            let g: u64 = toks[3].parse().unwrap();
            let me: u64 = toks[1].parse().unwrap();
            // 自分より小さい節点で、いまの子と違うもの（最も近いもの）
            let Some(other) = (0..me).rev().find(|&m| m != g / 2 && m != 0) else {
                continue;
            };
            toks[3] = (other * 2 + (g & 1)).to_string();
            let mut t = ls.clone();
            t[k] = toks.join(" ");
            check(&s.name, &format!("{} の子をずらす", ls[k]), t, &s.dimacs);
        }
        // 3. `v` の行を 1 つ消す
        for &k in spread(vs.len(), 10).iter().map(|&i| &vs[i]) {
            let mut t = ls.clone();
            t.remove(k);
            check(&s.name, &format!("{} を消す", ls[k]), t, &s.dimacs);
        }
        // 4. 2 つの `v` の行のリテラルを入れ替える
        for w in spread(vs.len().saturating_sub(1), 10) {
            let (a, b) = (vs[w], vs[w + 1]);
            let (ta, tb): (Vec<&str>, Vec<&str>) =
                (ls[a].split(' ').collect(), ls[b].split(' ').collect());
            if ta[2] == tb[2] {
                continue;
            }
            let mut t = ls.clone();
            t[a] = format!("v {} {}", ta[1], tb[2]);
            t[b] = format!("v {} {}", tb[1], ta[2]);
            swaps += 1;
            let r = verify(&join(&t), &s.dimacs, &dir, "swap");
            if !matched(&r) {
                swaps_caught += 1;
            }
        }
        // 5. AND の節点の行を 1 つ消す
        for &k in spread(ands.len(), 10).iter().map(|&i| &ands[i]) {
            let mut t = ls.clone();
            t.remove(k);
            check(&s.name, &format!("{} を消す", ls[k]), t, &s.dimacs);
        }
        // 6. 根の否定を反転する
        let mut t = ls.clone();
        let k = t.iter().position(|l| l.starts_with("root ")).unwrap();
        let g: u64 = t[k]["root ".len()..].parse().unwrap();
        t[k] = format!("root {}", g ^ 1);
        check(&s.name, "根の否定を反転", t, &s.dimacs);
    }
    eprintln!(
        "回路の変更 {tried} 件を、すべて検算が見つけた（{caught} 件）。割り当ての入れ替え {swaps} 件のうち {swaps_caught} 件を見つけた"
    );
    assert!(swaps >= 20, "入れ替えを試した数が少なすぎます: {swaps}");
    assert!(
        swaps_caught * 100 >= swaps * 90,
        "割り当ての入れ替えの見つけ方が足りません: {swaps_caught}/{swaps}"
    );
    assert!(tried >= 100, "試した変更が少なすぎます: {tried}");
}

#[test]
fn cnf_mutations_are_detected() {
    let Some(subs) = ok_subjects() else {
        return;
    };
    let dir = scratch("cnf");
    let mut tried = 0usize;
    for s in &subs {
        let (nv, cs) = parse_dimacs(&s.dimacs);
        let mut expect_rejected = |what: &str, text: String| {
            tried += 1;
            let r = verify(&s.circuit, &text, &dir, "m");
            assert!(
                !matched(&r),
                "{}: CNF の変更（{what}）が見つからなかった",
                s.name
            );
        };
        // 1. 節の中のリテラルを 1 つ反転する
        for k in spread(cs.len(), 25) {
            let mut m = cs.clone();
            if m[k].is_empty() {
                continue;
            }
            m[k][0] = -m[k][0];
            expect_rejected(&format!("節 {k} のリテラルを反転"), dimacs(nv, &m));
        }
        // 2. リテラルを別の変数に替える
        for k in spread(cs.len(), 15) {
            let mut m = cs.clone();
            if m[k].is_empty() {
                continue;
            }
            let l = m[k][0];
            let v = (l.abs() % nv as i64) + 1;
            m[k][0] = if l < 0 { -v } else { v };
            expect_rejected(&format!("節 {k} の変数を替える"), dimacs(nv, &m));
        }
        // 3. 節を 1 つ消す
        for k in spread(cs.len(), 25) {
            let mut m = cs.clone();
            m.remove(k);
            expect_rejected(&format!("節 {k} を消す"), dimacs(nv, &m));
        }
        // 4. 節を 1 つ増やす（同じ節の重複）・別の節を足す
        for k in spread(cs.len(), 5) {
            let mut m = cs.clone();
            m.push(cs[k].clone());
            expect_rejected(&format!("節 {k} の重複"), dimacs(nv, &m));
        }
        let mut m = cs.clone();
        m.push(vec![1]);
        expect_rejected("単位節 1 を足す", dimacs(nv, &m));
        // 5. 節の中のリテラルを 1 つ足す・減らす
        for k in spread(cs.len(), 10) {
            let mut m = cs.clone();
            if m[k].len() < 2 {
                continue;
            }
            m[k].pop();
            expect_rejected(&format!("節 {k} のリテラルを減らす"), dimacs(nv, &m));
        }
    }
    eprintln!("CNF の変更 {tried} 件を、すべて検算が見つけた");
    assert!(tried >= 200, "試した変更が少なすぎます: {tried}");
}

#[test]
fn unreadable_inputs_are_errors() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("garbage");
    let good = "p cnf 1 1\n1 0\n";
    let r = verify("this is not a circuit\n", good, &dir, "g");
    assert_eq!(r.0, 2, "{r:?}");
    let r = verify(
        "uso800-circuit 1\nroot 2\nn 1 i\nv 1 1\n",
        "p cnf 1 1\n1 2\n",
        &dir,
        "g",
    );
    assert_eq!(r.0, 2, "{r:?}");
    // ヘッダーだけで root がない
    let r = verify("uso800-circuit 1\n", good, &dir, "g");
    assert_eq!(r.0, 2, "{r:?}");
    // 最小の例: 入力 1 つを要求する回路は、単位節 1 つの CNF
    let r = verify("uso800-circuit 1\nroot 2\nn 1 i\nv 1 1\n", good, &dir, "g");
    assert!(matched(&r), "{r:?}");
    // その否定を要求すれば、単位節 -1
    let r = verify("uso800-circuit 1\nroot 3\nn 1 i\nv 1 1\n", good, &dir, "g");
    assert!(!matched(&r), "{r:?}");
    let r = verify(
        "uso800-circuit 1\nroot 3\nn 1 i\nv 1 1\n",
        "p cnf 1 1\n-1 0\n",
        &dir,
        "g",
    );
    assert!(matched(&r), "{r:?}");
    // FALSE を要求すれば空節。TRUE は何もなし
    let r = verify("uso800-circuit 1\nroot 0\n", "p cnf 0 1\n0\n", &dir, "g");
    assert!(matched(&r), "{r:?}");
    let r = verify("uso800-circuit 1\nroot 1\n", "p cnf 0 0\n", &dir, "g");
    assert!(matched(&r), "{r:?}");
}

// ---- CLI が検算の結果を証明書に反映する ----

fn fake_checker(dir: &Path, body: &str) -> PathBuf {
    let p = dir.join("fake-cnf-check");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    p
}

fn certified_with(cnf_check: &Path, lrat_check: &Path) -> Value {
    let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args([
            "check",
            f.to_str().unwrap(),
            "--cmd",
            "0",
            "--certify",
            "--json",
        ])
        .env("USO800_LRAT_CHECK", lrat_check)
        .env("USO800_CNF_CHECK", cnf_check)
        .output()
        .unwrap();
    json(&out).remove(0)
}

#[cfg(unix)]
#[test]
fn cli_reflects_translation_failures() {
    if !lean_ready() {
        return;
    }
    let _ = cnf_check_exe();
    let lrat = root("lean/certcheck/.lake/build/bin/uso800-lrat-check");
    let dir = scratch("fake");
    // 不一致を返す検査器: 証明書は failed（LRAT が通っても）
    let fake = fake_checker(
        &dir,
        r#"echo '{"status":"mismatch","reason":"fake"}'; exit 1"#,
    );
    let r = certified_with(&fake, &lrat);
    let c = &r["certificate"];
    assert_eq!(c["status"], "failed", "{c}");
    assert_eq!(c["checks"][0]["translation"]["status"], "failed", "{c}");
    assert!(c["reason"].as_str().unwrap().contains("fake"), "{c}");
    // 検査器が壊れている（JSON を出さない）: 検算できなかったので、checked とは言わない
    let fake = fake_checker(&dir, "exit 3");
    let r = certified_with(&fake, &lrat);
    let c = &r["certificate"];
    assert_eq!(c["status"], "skipped", "{c}");
    assert_eq!(c["checks"][0]["translation"]["status"], "skipped", "{c}");
    assert!(c["reason"].as_str().unwrap().contains("変換の検算"), "{c}");
    // 本物なら checked
    let real = root("lean/certcheck/.lake/build/bin/uso800-cnf-check");
    let r = certified_with(&real, &lrat);
    assert_eq!(r["certificate"]["status"], "checked", "{r}");
}

#[test]
fn trust_lists_what_is_and_is_not_verified() {
    if !lean_ready() {
        return;
    }
    let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
    let out = uso800(&[
        "check",
        f.to_str().unwrap(),
        "--cmd",
        "0",
        "--certify",
        "--json",
    ]);
    let r = json(&out).remove(0);
    let t = &r["certificate"]["trust"];
    let verified = t["verified"].as_str().unwrap();
    assert!(verified.contains("充足不能"), "{verified}");
    assert!(
        verified.contains("Tseitin 変換と、節の集まりまで一致"),
        "{verified}"
    );
    let assumed: Vec<&str> = t["assumed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    // 確かめていない層を、正直に書いている
    assert!(
        assumed.iter().any(|a| a.contains("仕様から回路")),
        "{assumed:?}"
    );
    assert!(
        assumed.iter().any(|a| a.contains("同じ変換器で作り直した")),
        "{assumed:?}"
    );
    assert!(
        assumed.iter().any(|a| a.contains("書き出し")),
        "{assumed:?}"
    );
}
