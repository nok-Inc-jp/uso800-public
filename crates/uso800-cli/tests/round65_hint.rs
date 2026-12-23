//! Round 65: ある事例の検査（（非公開の事例））で、整数をとる 3 項の関係の引き方を書くとき、
//! `r[k]`（箱の結合）と `k.(r)` を書いて E0201 になり、`k >> r` に直せることが分からなかった。E0201 の文が、`>>` を案内する。

use std::process::Command;

fn run(args: &[&str]) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r65-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const BOX_JOIN: &str = "sig Gene {}\nsig Genome { v: Gene -> one Int }\nassert A { all g: Genome, k: Gene | g.v[k] >= 0 }\ncheck A for 2 Genome, 2 Gene, 4 bits\n";

#[test]
fn box_join_on_a_field_points_to_the_join_operator() {
    let f = tmp("boxjoin.uso", BOX_JOIN);
    let (o, e) = run(&["parse", &f, "--plain"]);
    let all = format!("{o}{e}");
    assert!(all.contains("E0201"), "{all}");
    assert!(all.contains("`k >> r`"), "{all}");
    assert!(all.contains("`r[k]`"), "{all}");
}

#[test]
fn the_suggested_join_works() {
    // 案内どおり `k >> r` の形で書けば、同じ意味の仕様が読め、検査できる
    let f = tmp(
        "joinok.uso",
        "sig Gene {}\nsig Genome { v: Gene -> one Int }\nassert A { all g: Genome, k: Gene | k >> g.v >= 0 }\ncheck A for 2 Genome, 2 Gene, 4 bits\n",
    );
    let (o, e) = run(&["check", &f, "--plain", "--no-vacuity", "--brief"]);
    let all = format!("{o}{e}");
    assert!(!all.contains("E0201"), "{all}");
    assert!(all.contains("check A:"), "{all}");
}

// ---- `--inst-from` の JSON で、`one sig` の原子を `@` なしで書いたときの E0360 の文が、`@` を案内する

fn tmp_json(name: &str, text: &str) -> String {
    tmp(name, text)
}

const ONE_SIG: &str = "sig Hair {}\none sig Pal { ok: Hair -> Hair }\nassert A { all h: Hair | h -> h in Pal.ok }\ncheck A for 2 Hair\n";

#[test]
fn one_sig_atom_without_at_sign_in_json_points_to_the_at_sign() {
    let spec = tmp("onesig.uso", ONE_SIG);
    let bad = tmp_json(
        "onesig-bad.json",
        r#"{"sigs":{"Hair":["h0","h1"]},"fields":{"ok":[["Pal","h0","h1"]]}}"#,
    );
    let (o, e) = run(&["check", &spec, "--inst-from", &bad, "--plain", "--brief"]);
    let all = format!("{o}{e}");
    assert!(all.contains("E0360"), "{all}");
    assert!(all.contains("\"@Pal\""), "{all}");
}

#[test]
fn one_sig_atom_with_at_sign_in_json_is_accepted() {
    let spec = tmp("onesig2.uso", ONE_SIG);
    let good = tmp_json(
        "onesig-good.json",
        r#"{"sigs":{"Hair":["h0","h1"]},"fields":{"ok":[["@Pal","h0","h0"],["@Pal","h1","h1"]]}}"#,
    );
    let (o, e) = run(&[
        "check",
        &spec,
        "--inst-from",
        &good,
        "--plain",
        "--brief",
        "--no-vacuity",
    ]);
    let all = format!("{o}{e}");
    assert!(!all.contains("E0360"), "{all}");
    assert!(all.contains("check A: 反例なし"), "{all}");
}

#[test]
fn one_sig_atom_in_a_hand_written_inst_has_no_json_hint() {
    let spec = tmp(
        "onesig3.uso",
        "sig Hair {}\none sig Pal { ok: Hair -> Hair }\ninst I { Pal = `p }\ncheck { some Hair } for 2 Hair, inst I\n",
    );
    let (o, e) = run(&["check", &spec, "--plain", "--brief"]);
    let all = format!("{o}{e}");
    assert!(all.contains("E0360"), "{all}");
    assert!(!all.contains("\"@"), "{all}");
}
