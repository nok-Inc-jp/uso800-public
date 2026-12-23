//! `--certify`（LRAT の証明書を Lean の検査器で確かめる）の結合テスト。feature `cadical`。
//!
//! Lean（`lake`）が必要。見つからなければ飛ばす。`USO800_LEAN=1` のときは必須（CI の lean ジョブ）。
//! 初回は `lean/certcheck` を `lake build` する（20 秒ほど）。
//!
//! - 題材の UNSAT のコマンドをすべて証明書つきで解き、Lean の検査器が受理すること
//! - 感度の確認: LRAT を壊す・CNF から節を 1 つ消す・別の CNF と組み合わせる、で検査器が拒むこと

#![cfg(feature = "cadical")]

mod certcheck_build;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

use serde_json::Value;
use sha2::{Digest, Sha256};
use uso800_core::sat::{ClauseRecorder, Cnf, Lit, SatBackend, SatResult, lrat_solve};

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

/// Lean を使うテストを回してよいか。`USO800_LEAN=1` なら、なくて失敗する。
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
        eprintln!("lake が見つからないので、証明書のテストを飛ばします");
    }
    if have {
        certcheck_build::build_once();
    }
    have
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

/// Lean の検査器の場所（なければ、CLI に 1 度証明書を作らせて `lake build` させる）。
fn checker() -> PathBuf {
    if let Some(p) = std::env::var_os("USO800_LRAT_CHECK") {
        return PathBuf::from(p);
    }
    let exe = root("lean/certcheck/.lake/build/bin/uso800-lrat-check");
    if !exe.is_file() {
        let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
        let out = uso800(&[
            "check",
            f.to_str().unwrap(),
            "--cmd",
            "3",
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

/// 検査器を呼ぶ。返すのは（終了コード、JSON の status）。
fn check(cnf: &Path, lrat: &Path) -> (i32, String) {
    let out = Command::new(checker()).arg(cnf).arg(lrat).output().unwrap();
    let v: Value = String::from_utf8_lossy(&out.stdout)
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str(l).ok())
        .unwrap_or(Value::Null);
    (
        out.status.code().unwrap_or(-1),
        v["status"].as_str().unwrap_or("").to_string(),
    )
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-cert-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ---- 題材すべて ----

fn spec_files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for d in [
        "alloy_classics",
        "alloy_trace",
        "specs",
        "temporal_specs",
        "inductive",
        "int_specs",
        "string_specs",
    ] {
        let dir = root("crates/uso800-core/tests").join(d);
        let mut fs: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "uso"))
            .collect();
        fs.sort();
        v.extend(fs);
    }
    for n in ["perm", "order"] {
        v.push(root(&format!("examples/{n}.uso")));
    }
    v
}

#[test]
fn every_unsat_command_in_the_corpus_gets_a_checked_certificate() {
    if !lean_ready() {
        return;
    }
    let _ = checker(); // 先に build する
    let t = Instant::now();
    let (mut checked, mut no_cert, mut seen_sat) = (0usize, 0usize, 0usize);
    let (mut prove_ms, mut check_ms, mut lrat_bytes) = (0u64, 0u64, 0u64);
    let mut slowest = (0u64, String::new());
    for f in spec_files() {
        for mode in ["check", "run"] {
            let out = uso800(&[
                mode,
                f.to_str().unwrap(),
                "--certify",
                "--json",
                "--solver",
                "cadical",
            ]);
            // 仕様のエラー（2）・使い方（64）は、題材の対象外（型検査のエラーを見る題材は置いていないが念のため）
            if matches!(out.status.code(), Some(2 | 64)) {
                continue;
            }
            for r in json(&out) {
                let name = format!(
                    "{} {mode} {}",
                    f.file_name().unwrap().to_string_lossy(),
                    r["command"]["index"]
                );
                let status = r["status"].as_str().unwrap();
                let cert = &r["certificate"];
                match status {
                    // UNSAT: 証明書がある。受理されること
                    "ok" | "unsat" => {
                        assert_eq!(cert["status"], "checked", "{name}: {cert}");
                        assert_eq!(cert["format"], "lrat", "{name}");
                        assert_eq!(cert["mode"], "native", "{name}");
                        assert!(cert["solver"].as_str().unwrap().starts_with("cadical"));
                        assert!(cert["checker"].as_str().unwrap().contains("LRAT.check"));
                        assert!(cert["trust"]["assumed"].as_array().unwrap().len() >= 2);
                        for c in cert["checks"].as_array().unwrap() {
                            assert_eq!(c["status"], "checked", "{name}: {c}");
                            // 変換の検算（回路から Lean が作り直した CNF と一致）も通っている
                            assert_eq!(c["translation"]["status"], "checked", "{name}: {c}");
                            assert_eq!(
                                c["translation"]["expected_clauses"], c["clauses"],
                                "{name}: {c}"
                            );
                            assert_eq!(c["cnf_sha256"].as_str().unwrap().len(), 64, "{name}");
                            assert!(
                                c["variables"].as_u64().is_some()
                                    && c["clauses"].as_u64().is_some()
                            );
                            prove_ms += c["prove_ms"].as_u64().unwrap_or(0);
                            let cm = c["check_ms"].as_u64().unwrap_or(0);
                            check_ms += cm;
                            lrat_bytes += c["lrat_bytes"].as_u64().unwrap_or(0);
                            if cm > slowest.0 {
                                slowest = (cm, name.clone());
                            }
                        }
                        checked += 1;
                    }
                    // 反例・例がある結果には証明書を作らない（評価器で検算済み）
                    "sat" | "violation" | "deadlock" => {
                        assert!(cert.is_null(), "{name}: {cert}");
                        seen_sat += 1;
                    }
                    other => {
                        assert!(cert.is_null(), "{name} ({other}): {cert}");
                        no_cert += 1;
                    }
                }
            }
        }
    }
    eprintln!(
        "証明書 {checked} 件を Lean の検査器が受理（{:.1} 秒。ソルバー {prove_ms} ms・検査 {check_ms} ms の合計、LRAT {lrat_bytes} バイト、最も遅い検査 {} ms {}）。反例つき {seen_sat} 件・その他 {no_cert} 件は対象外",
        t.elapsed().as_secs_f64(),
        slowest.0,
        slowest.1
    );
    assert!(checked >= 300, "検査した証明書が少なすぎます: {checked}");
}

#[test]
fn batsat_result_can_be_certified_by_cadical() {
    if !lean_ready() {
        return;
    }
    let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
    let out = uso800(&[
        "check",
        f.to_str().unwrap(),
        "--cmd",
        "3",
        "--certify",
        "--json",
    ]);
    let r = &json(&out)[0];
    assert_eq!(r["tool"]["solver"], "batsat");
    assert_eq!(r["status"], "ok");
    assert_eq!(r["certificate"]["status"], "checked");
    assert!(
        r["certificate"]["solver"]
            .as_str()
            .unwrap()
            .starts_with("cadical")
    );
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn certify_dir_keeps_files_and_the_hash_matches() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("dir");
    let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
    let out = uso800(&[
        "check",
        f.to_str().unwrap(),
        "--cmd",
        "3",
        "--certify",
        "--certify-dir",
        dir.to_str().unwrap(),
        "--json",
    ]);
    let r = &json(&out)[0];
    let c = &r["certificate"]["checks"][0];
    let cnf = std::fs::read(c["cnf_file"].as_str().unwrap()).unwrap();
    let sha: String = Sha256::digest(&cnf)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(c["cnf_sha256"], sha.as_str());
    // 残したファイルを、あとから自分で検査しても通る
    assert_eq!(
        check(
            Path::new(c["cnf_file"].as_str().unwrap()),
            Path::new(c["lrat_file"].as_str().unwrap())
        ),
        (0, "checked".into())
    );
    // CNF の変数・節の数は、結果の stats と同じ
    assert_eq!(c["variables"], r["stats"]["vars"]);
    assert_eq!(c["clauses"], r["stats"]["clauses"]);
    // 一時ディレクトリのときは、ファイルを残さない
    let out = uso800(&[
        "check",
        f.to_str().unwrap(),
        "--cmd",
        "3",
        "--certify",
        "--json",
    ]);
    let c = &json(&out)[0]["certificate"]["checks"][0];
    assert!(c.get("cnf_file").is_none() && c.get("lrat_file").is_none());
}

#[test]
fn multi_solve_results_get_one_check_per_cnf() {
    if !lean_ready() {
        return;
    }
    // check inductive は base と step の 2 つ、check deadlock は長さごとに複数の求解
    let f = root("crates/uso800-core/tests/inductive");
    let mut multi = 0;
    for e in std::fs::read_dir(f).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "uso") {
            let out = uso800(&[
                "check",
                p.to_str().unwrap(),
                "--certify",
                "--json",
                "--solver",
                "cadical",
            ]);
            for r in json(&out) {
                if r["status"] == "ok" && r["result"]["inductive"].is_object() {
                    let checks = r["certificate"]["checks"].as_array().unwrap();
                    assert_eq!(checks.len(), 2, "{r}");
                    multi += 1;
                }
            }
        }
    }
    assert!(multi >= 1, "帰納的と確かめられた題材がありません");
    let f = root("crates/uso800-core/tests/temporal_specs/deadlock_none.uso");
    let out = uso800(&["check", f.to_str().unwrap(), "--certify", "--json"]);
    let r = &json(&out)[0];
    assert_eq!(r["status"], "ok");
    assert!(
        r["certificate"]["checks"].as_array().unwrap().len() >= 2,
        "{r}"
    );
    assert_eq!(r["certificate"]["status"], "checked");
}

/// 無界の検査（k-帰納法）の「どの長さでも成り立つ」は、base（k = 1 … K）と step（k = K）の
/// 充足不能の CNF すべてを証明書にする（Round 17）。
#[test]
fn unbounded_holds_gets_a_check_for_every_base_and_the_step() {
    if !lean_ready() {
        return;
    }
    let f = root("crates/uso800-core/tests/unbounded/cycle8.uso");
    let out = uso800(&[
        "check",
        f.to_str().unwrap(),
        "--cmd",
        "0",
        "--certify",
        "--json",
        "--solver",
        "cadical",
    ]);
    let r = &json(&out)[0];
    assert_eq!(r["status"], "ok", "{r}");
    assert_eq!(r["result"]["unbounded"]["verdict"], "holds");
    let k = r["result"]["unbounded"]["k"].as_u64().unwrap();
    assert_eq!(k, 6);
    // base_1 … base_k と step_k
    assert_eq!(
        r["certificate"]["checks"].as_array().unwrap().len() as u64,
        k + 1,
        "{r}"
    );
    assert_eq!(r["certificate"]["status"], "checked", "{r}");
}

#[test]
fn text_output_says_what_is_and_is_not_verified() {
    if !lean_ready() {
        return;
    }
    let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
    let out = uso800(&["check", f.to_str().unwrap(), "--cmd", "3", "--certify"]);
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("証明書つき！"), "{s}");
    assert!(s.contains("仕様から回路への翻訳は確かめていません"), "{s}");
    assert!(s.contains("Tseitin 変換と一致"), "{s}");
    assert!(s.contains("Hole 5・Pigeon 6"), "{s}");
    let out = uso800(&[
        "check",
        f.to_str().unwrap(),
        "--cmd",
        "3",
        "--certify",
        "--plain",
    ]);
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("証明書: checked"), "{s}");
    assert!(!s.contains("証明書つき！"), "{s}");
    // 反例があるコマンドには、証明書の行がない
    let out = uso800(&["check", f.to_str().unwrap(), "--cmd", "5", "--certify"]);
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(!s.contains("証明書"), "{s}");
}

#[test]
fn next_with_certify_certifies_only_the_first_solve() {
    if !lean_ready() {
        return;
    }
    // 解が 1 つもない run は、最初の求解が UNSAT なので証明書がつく
    let f = root("crates/uso800-core/tests/alloy_classics/pigeonhole.uso");
    let out = uso800(&[
        "run",
        f.to_str().unwrap(),
        "--cmd",
        "0",
        "--next",
        "3",
        "--certify",
        "--json",
    ]);
    let rs = json(&out);
    assert_eq!(rs.len(), 1, "{rs:?}");
    assert_eq!(rs[0]["status"], "unsat");
    assert_eq!(rs[0]["certificate"]["status"], "checked");
    // 解がある run を数え尽くしても、「これで全部」の求解には証明書をつけない
    let out = uso800(&[
        "run",
        f.to_str().unwrap(),
        "--cmd",
        "1",
        "--next",
        "50",
        "--certify",
        "--json",
    ]);
    for r in json(&out) {
        assert!(r["certificate"].is_null(), "{r}");
    }
}

// ---- 感度の確認 ----

#[allow(clippy::needless_range_loop)] // 添字が穴・鳩の番号そのものなので添字ループの方が読みやすい
fn php(pigeons: usize, holes: usize) -> Cnf {
    let mut r = ClauseRecorder::new();
    let x: Vec<Vec<Lit>> = (0..pigeons)
        .map(|_| (0..holes).map(|_| r.new_var()).collect())
        .collect();
    for p in &x {
        r.add_clause(p);
    }
    for h in 0..holes {
        for p in 0..pigeons {
            for q in p + 1..pigeons {
                r.add_clause(&[!x[p][h], !x[q][h]]);
            }
        }
    }
    r.into_cnf()
}

/// CNF を書いて CaDiCaL に LRAT を出させる。返すのは（CNF のパス、LRAT のパス）。
fn prove(cnf: &Cnf, dir: &Path, stem: &str) -> (PathBuf, PathBuf) {
    let (c, l) = (
        dir.join(format!("{stem}.cnf")),
        dir.join(format!("{stem}.lrat")),
    );
    std::fs::write(&c, cnf.to_dimacs()).unwrap();
    assert_eq!(lrat_solve(&c, &l), Ok(SatResult::Unsat));
    (c, l)
}

fn rejected(r: (i32, String)) -> bool {
    r.0 != 0 && r.1 != "checked"
}

#[test]
fn checker_accepts_a_fresh_proof() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("fresh");
    let (c, l) = prove(&php(5, 4), &dir, "php54");
    assert_eq!(check(&c, &l), (0, "checked".into()));
}

#[test]
fn checker_rejects_damaged_lrat() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("damaged");
    let (c, l) = prove(&php(6, 5), &dir, "php65");
    let text = std::fs::read_to_string(&l).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines.len() > 20,
        "証明が短すぎて壊しにくい: {}",
        lines.len()
    );
    let write = |name: &str, body: String| -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        p
    };
    // 1. 空節の追加（最後の行）を消す
    let p = write("no-empty.lrat", lines[..lines.len() - 1].join("\n") + "\n");
    assert!(rejected(check(&c, &p)), "最後の行を消しても通った");
    // 2. 半分で切る
    let p = write("half.lrat", lines[..lines.len() / 2].join("\n") + "\n");
    assert!(rejected(check(&c, &p)), "半分に切っても通った");
    // 3. 空の証明
    let p = write("empty.lrat", String::new());
    assert!(rejected(check(&c, &p)), "空の証明が通った");
    // 4. 追加の行ごとに、ヒント（1 つめの 0 のあと）の先頭の番号を落とす: 1 行ずつ壊して、通らないものがほとんど
    let mut broken = 0;
    let mut tried = 0;
    for (k, line) in lines.iter().enumerate() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.get(1) == Some(&"d") {
            continue;
        }
        let Some(z) = toks.iter().skip(1).position(|t| *t == "0") else {
            continue;
        };
        let z = z + 1;
        // ヒントが 2 つ以上ある行だけ（1 つだと空のヒントになる）
        if toks.len() - z - 2 < 2 {
            continue;
        }
        let mut t2: Vec<&str> = toks.clone();
        t2.remove(z + 1);
        let mut ls: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
        ls[k] = t2.join(" ");
        let p = write("hint.lrat", ls.join("\n") + "\n");
        tried += 1;
        if rejected(check(&c, &p)) {
            broken += 1;
        }
        if tried >= 25 {
            break;
        }
    }
    assert!(tried >= 10, "壊せる行が少ない: {tried}");
    assert!(
        broken * 10 >= tried * 8,
        "ヒントを 1 つ落としても通る行が多すぎます（{broken}/{tried} が拒否）"
    );
    // 5. 最初の追加の節のリテラルを反転する
    let first = lines
        .iter()
        .position(|l| {
            l.split_whitespace()
                .nth(1)
                .is_some_and(|t| t != "d" && t != "0")
        })
        .unwrap();
    let toks: Vec<String> = lines[first]
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut t2 = toks.clone();
    t2[1] = (-t2[1].parse::<i64>().unwrap()).to_string();
    let mut ls: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    ls[first] = t2.join(" ");
    let p = write("flip.lrat", ls.join("\n") + "\n");
    assert!(
        rejected(check(&c, &p)),
        "最初の節のリテラルを反転しても通った"
    );
    // 6. 読めない LRAT は、終了コード 2（入力エラー）
    let p = write("garbage.lrat", "this is not lrat\n".to_string());
    let (code, status) = check(&c, &p);
    assert!(code != 0 && status != "checked", "{code} {status}");
}

#[test]
fn checker_rejects_when_a_clause_is_removed() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("removed");
    let cnf = php(5, 4);
    let (c, l) = prove(&cnf, &dir, "php54");
    assert_eq!(check(&c, &l), (0, "checked".into()));
    // 鳩ノ巣原理は、どの節を消しても充足可能になる（極小の充足不能）。
    // 節の番号が動かないよう、消す代わりに恒真の節（x1 ∨ ¬x1）に置き換える。どの置き換えでも拒否されること
    for k in 0..cnf.clauses.len() {
        let mut weak = cnf.clone();
        weak.clauses[k] = vec![Lit::pos(1), !Lit::pos(1)];
        let p = dir.join(format!("weak-{k}.cnf"));
        std::fs::write(&p, weak.to_dimacs()).unwrap();
        assert!(
            rejected(check(&p, &l)),
            "節 {} を恒真に置き換えたのに、検査器が受理した",
            k + 1
        );
    }
    // 節を本当に消す（節の数も合わせる）。番号がずれるので、これも拒否される
    let mut fewer = cnf.clone();
    fewer.clauses.pop();
    let p = dir.join("fewer.cnf");
    std::fs::write(&p, fewer.to_dimacs()).unwrap();
    assert!(rejected(check(&p, &l)), "最後の節を消しても通った");
    // ヘッダーの節の数が合わない DIMACS は、入力エラー
    let p = dir.join("bad-header.cnf");
    std::fs::write(&p, cnf.to_dimacs().replacen("p cnf 20 ", "p cnf 20 1", 1)).unwrap();
    assert!(rejected(check(&p, &l)), "ヘッダーが合わない CNF が通った");
}

#[test]
fn checker_rejects_a_proof_for_another_cnf() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("other");
    let (c54, l54) = prove(&php(5, 4), &dir, "php54");
    let (c65, l65) = prove(&php(6, 5), &dir, "php65");
    assert_eq!(check(&c54, &l54), (0, "checked".into()));
    assert_eq!(check(&c65, &l65), (0, "checked".into()));
    // 別の（充足不能な）CNF に、他の CNF の証明を組み合わせる
    assert!(
        rejected(check(&c65, &l54)),
        "PHP(6,5) に PHP(5,4) の証明が通った"
    );
    assert!(
        rejected(check(&c54, &l65)),
        "PHP(5,4) に PHP(6,5) の証明が通った"
    );
    // 充足可能な CNF に、充足不能な CNF の証明
    let (c44, _) = (dir.join("php44.cnf"), ());
    std::fs::write(&c44, php(4, 4).to_dimacs()).unwrap();
    assert!(rejected(check(&c44, &l54)), "充足可能な CNF に証明が通った");
    // 同じ形でも変数の番号が違う CNF（変数を回す）
    let cnf = php(5, 4);
    let n = cnf.num_vars as i32;
    let rot = Cnf {
        num_vars: cnf.num_vars,
        clauses: cnf
            .clauses
            .iter()
            .map(|c| {
                c.iter()
                    .map(|l| {
                        let v = (l.var() as i32 % n) + 1;
                        Lit::from_dimacs(if l.is_negated() { -v } else { v }).unwrap()
                    })
                    .collect()
            })
            .collect(),
    };
    let p = dir.join("rot.cnf");
    std::fs::write(&p, rot.to_dimacs()).unwrap();
    assert!(rejected(check(&p, &l54)), "変数を回した CNF に証明が通った");
}

#[test]
fn trivially_unsat_cnfs_are_certified_by_unit_propagation() {
    if !lean_ready() {
        return;
    }
    let dir = scratch("trivial");
    // 空節を含む CNF と、逆向きの単位節の CNF は、CaDiCaL が証明に何も書かない。uso800 が補った 1 行で通る
    for (stem, clauses) in [
        ("empty-clause", vec![vec![]]),
        ("units", vec![vec![1], vec![-1]]),
    ] {
        let mut r = ClauseRecorder::new();
        r.new_var();
        for c in &clauses {
            let c: Vec<Lit> = c
                .iter()
                .map(|&n: &i32| Lit::from_dimacs(n).unwrap())
                .collect();
            r.add_clause(&c);
        }
        let cnf = r.into_cnf();
        let cnf_path = dir.join(format!("{stem}.cnf"));
        let lrat = dir.join(format!("{stem}.lrat"));
        std::fs::write(&cnf_path, cnf.to_dimacs()).unwrap();
        assert_eq!(lrat_solve(&cnf_path, &lrat), Ok(SatResult::Unsat));
        // 何も書かれていないと、検査器は拒否する
        std::fs::write(&lrat, "").unwrap();
        assert!(
            rejected(check(&cnf_path, &lrat)),
            "{stem}: 空の証明が通った"
        );
        let hints: Vec<String> = cnf
            .bcp_refutation()
            .unwrap()
            .iter()
            .map(usize::to_string)
            .collect();
        std::fs::write(
            &lrat,
            format!("{} 0 {} 0\n", cnf.clauses.len() + 1, hints.join(" ")),
        )
        .unwrap();
        assert_eq!(check(&cnf_path, &lrat), (0, "checked".into()), "{stem}");
    }
}
