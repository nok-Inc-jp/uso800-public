//! `.uso` のファジング。種を変異させた仕様を、構文・型検査・モジュール・求解・`test` にかけて、
//! panic・`internal_error`・診断の範囲の外・非決定を探す。
//!
//! 回し方: 既定は短く（数十秒以内）。長く回すには
//! `USO800_FUZZ_ITERS=20000 USO800_FUZZ_SEED=7 cargo test -p uso800-fuzz --release --test fuzz_spec -- --nocapture`。

use uso800_fuzz::corpus::{regressions, uso_seeds};
use uso800_fuzz::mutate::make_spec;
use uso800_fuzz::oracle::{check_spec, save_finding};
use uso800_fuzz::rng::Rng;
use uso800_fuzz::{iters, seed};

/// 種そのものは、問題なく通る（神託が正しいことの確認）。
#[test]
fn seeds_pass_the_oracle() {
    let seeds = uso_seeds();
    assert!(seeds.len() > 50, "種が少ない: {}", seeds.len());
    let mut bad = Vec::new();
    for (name, text) in &seeds {
        let p = check_spec(text, false, false);
        if !p.is_empty() {
            bad.push(format!("{name}: {p:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 過去に見つかった入力（`tests/fuzz_regressions/*.uso`）。直したバグが戻らないこと。
#[test]
fn regressions_stay_fixed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz_regressions");
    let mut bad = Vec::new();
    for (name, bytes) in regressions(&dir, "uso") {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let p = check_spec(&text, true, true);
        if !p.is_empty() {
            bad.push(format!("{name}: {p:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn mutated_specs_do_not_break_uso800() {
    let seeds = uso_seeds();
    let n = iters(300);
    let mut rng = Rng::new(seed(1));
    let mut found = Vec::new();
    let t0 = std::time::Instant::now();
    for i in 0..n {
        let (name, src) = make_spec(&mut rng, &seeds);
        // 構文・型検査は毎回、求解は 4 回に 1 回、決定性の確認は 8 回に 1 回
        let solve = i % 4 == 0;
        let det = i % 8 == 0;
        let t1 = std::time::Instant::now();
        let p = check_spec(&src, solve, det);
        if t1.elapsed() > std::time::Duration::from_secs(5) {
            // 失敗ではないが、遅い入力は覚えておく（上限の見直しの手がかり）
            let path = save_finding("slow", "uso", &src);
            eprintln!("遅い入力 [{i}] {:?}: {path}", t1.elapsed());
        }
        if !p.is_empty() {
            let path = save_finding("spec", "uso", &src);
            found.push(format!("[{i}] 種 {name}: {p:?}\n  入力: {path}"));
        }
    }
    eprintln!(
        "fuzz_spec: {n} 個を {:?} で。{}",
        t0.elapsed(),
        uso800_fuzz::oracle::stats_line()
    );
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// 本体 `body` を、`assert`＋`check` と `run` の両方に入れた仕様。
fn wrap(body: &str, scope: &str) -> String {
    format!(
        "sig A {{ var f: set A, n: Int }}\nsig B extends A {{}}\nassert P {{ {body} }}\ncheck P for {scope}\nrun {{ {body} }} for {scope}\n"
    )
}

fn extreme_cases() -> Vec<(String, String)> {
    let mut cases: Vec<(String, String)> = Vec::new();
    // 鎖は上限（1000）の内側の 100・800 と、外側の 20000 まで
    // 800 は上限の少し内側の入れ子（`MAX_DEPTH` = 900）。debug のビルドは 1 段の枠が大きく、8 MB でも足りないので release だけ
    let ns: &[usize] = if cfg!(debug_assertions) {
        &[100, 20000]
    } else {
        &[100, 800, 20000]
    };
    for &n in ns {
        let rep = |s: &str| s.repeat(n);
        let chains: Vec<(&str, String)> = vec![
            ("parens", format!("{}some A{}", rep("("), rep(")"))),
            ("not", format!("{}some A", rep("not "))),
            ("plus", format!("some (A{})", rep(" + A"))),
            ("minus", format!("some (A{})", rep(" - A"))),
            ("inter", format!("some (A{})", rep(" & A"))),
            ("override", format!("some (A{})", rep(" ++ A"))),
            ("join", format!("some (A{})", rep(" >> f"))),
            ("field", format!("some (A{})", rep(".f"))),
            ("prime", format!("some (A{})", rep(".f'"))),
            ("and", format!("some A{}", rep(" and some A"))),
            ("or", format!("some A{}", rep(" or some A"))),
            ("iff", format!("some A{}", rep(" iff some A"))),
            ("implies", format!("some A{}", rep(" implies some A"))),
            ("until", format!("some A{}", rep(" until some A"))),
            ("seq", format!("some A{}", rep(" ; some A"))),
            ("eq", format!("A{}", rep(" = A"))),
            ("quant", format!("{}true", rep("all a: A | "))),
            ("quant-some", format!("{}true", rep("some a: A | "))),
            (
                "compr",
                format!("some {}A{}", rep("{ a: A | a in "), rep(" }")),
            ),
            ("temporal", format!("{}some A", rep("always "))),
            ("past", format!("{}some A", rep("once "))),
            ("after", format!("{}some A", rep("after "))),
            ("hist", format!("{}some A", rep("historically "))),
            ("card", format!("{}#A = 0", rep("#"))),
            ("closure", format!("some {}f", rep("^"))),
            ("transpose", format!("some {}f", rep("~"))),
            ("sum", format!("{}0 = 0", rep("sum a: A | "))),
        ];
        for (kind, body) in chains {
            cases.push((format!("{kind}{n}"), wrap(&body, "2 but 3 steps")));
        }
        cases.push((
            format!("name{n}"),
            format!(
                "sig {} {{}}\nassert P {{ some {} }}\ncheck P for 2\n",
                "A".repeat(n),
                "A".repeat(n)
            ),
        ));
        cases.push((
            format!("comment{n}"),
            format!("/*{}*/ sig A {{}}\n// {}\n", "x".repeat(n), "y".repeat(n)),
        ));
        cases.push((
            format!("string{n}"),
            format!(
                "sig A {{}}\nassert P {{ \"{}\" = \"x\" }}\ncheck P for 2\n",
                "あ".repeat(n)
            ),
        ));
        cases.push((
            format!("sigs{n}"),
            (0..n.min(2000))
                .map(|i| format!("sig S{i} {{}}\n"))
                .collect::<String>()
                + "run { some S0 } for 2\n",
        ));
        cases.push((
            format!("enum{n}"),
            format!(
                "enum E {{ {} }}\nrun {{ some E }} for 2\n",
                (0..n.min(3000))
                    .map(|i| format!("V{i}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
        cases.push((
            format!("fields{n}"),
            format!(
                "sig A {{ {} }}\nrun {{ some A }} for 2\n",
                (0..n.min(1500))
                    .map(|i| format!("f{i}: set A"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    for sc in [
        "0",
        "1",
        "100000",
        "4294967296",
        "99999999999999999999999",
        "-1",
        "exactly 0 A",
        "exactly 100000 A",
        "3 but 0 Int",
        "3 but 33 Int",
        "3 but 32 Int",
        "3 but 100000 steps",
        "3 but 0 steps",
        "3 but 1 steps",
        "2 but 1000000 steps",
        "2 but 4294967296 Int",
        "99999 but 7 Int",
        "3 but exactly 99999 seq",
        "3 but 2 B, 1 A",
        "exactly 3 A, exactly 3 B",
        "0 A, 0 B",
    ] {
        cases.push((format!("scope {sc}"), wrap("always some A", sc)));
    }
    for lit in [
        "0",
        "-1",
        "2147483647",
        "2147483648",
        "-2147483648",
        "-2147483649",
        "4294967296",
        "18446744073709551616",
        "99999999999999999999999999",
    ] {
        cases.push((
            format!("int {lit}"),
            wrap(
                &format!("all a: A | a.n = {lit} and a.n + {lit} > 0 and a.n * 2 != {lit}"),
                "2 but 4 Int",
            ),
        ));
    }
    for bits in ["0", "1", "31", "32", "33", "64", "1000"] {
        cases.push((
            format!("bits {bits}"),
            wrap("all a: A | a.n >= 0", &format!("2 but {bits} Int")),
        ));
    }
    cases
}

/// 深い入れ子・長い名前・巨大な数など、極端な形だけを集めた入力。
#[test]
fn extreme_shapes_do_not_break_uso800() {
    // 本物の `uso800` の main スレッド（8 MB）と同じ大きさで回す（テストのスレッドは 2 MB で、debug は 1 段の枠が大きい）
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(extreme_shapes_body)
        .unwrap()
        .join()
        .unwrap();
}

fn extreme_shapes_body() {
    let mut found = Vec::new();
    for (name, src) in &extreme_cases() {
        if std::env::var_os("USO800_FUZZ_TRACE").is_some() {
            eprintln!("case {name}");
        }
        let p = check_spec(src, true, false);
        if !p.is_empty() {
            let path = save_finding("extreme", "uso", src);
            found.push(format!("{name}: {p:?}\n  入力: {path}"));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
