//! B25: `eval` の解に整数の原子がないとき（`run {}` など）も、`Int` は幅の全部の整数（`check` の意味）。
//! `check { F }` の答えと、`eval --expr F` の答えが食い違わないことを確かめる。

use std::process::Command;

use serde_json::Value;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r40-{}", std::process::id()));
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

fn eval_plain(file: &str, expr: &str) -> String {
    run(&["eval", file, "--expr", expr, "--plain"])
        .1
        .trim()
        .to_string()
}

const BASE: &str = "sig A {}\nrun {} for 1, 3 bits\n";

#[test]
fn int_is_every_integer_without_int_atoms() {
    let f = tmp("base.uso", BASE);
    assert_eq!(eval_plain(&f, "Int"), "{-4, -3, -2, -1, 0, 1, 2, 3}");
    // 8 は 3 bits で表せない（桁あふれ）
    assert_eq!(eval_plain(&f, "#Int"), "（未定義）");
    assert_eq!(eval_plain(&f, "all x: Int | x < 3"), "false");
    assert_eq!(eval_plain(&f, "some x: Int | x = 3"), "true");
    assert_eq!(eval_plain(&f, "#{x: Int | x > 0}"), "3");
    assert_eq!(eval_plain(&f, "3"), "3");
}

/// 乱数（決定的）で作った、`Int` を量化する式。`check` が反例なしの式は、評価器でも真。
#[test]
fn eval_agrees_with_check_on_random_int_formulas() {
    let mut s: u64 = 0x05ee_db25;
    let mut rnd = |n: u64| {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (s >> 33) % n
    };
    let cmp = ["<", ">", "<=", ">=", "=", "!="];
    let quant = ["all", "some", "no"];
    let mut forms: Vec<String> = Vec::new();
    for _ in 0..80 {
        let c1 = rnd(8) as i64 - 4;
        let c2 = rnd(8) as i64 - 4;
        let q1 = quant[rnd(3) as usize];
        let q2 = quant[rnd(3) as usize];
        let o1 = cmp[rnd(6) as usize];
        let o2 = cmp[rnd(6) as usize];
        let f = match rnd(5) {
            0 => format!("{q1} x: Int | x {o1} {c1}"),
            1 => format!("{q1} x: Int | {q2} y: Int | x {o1} y and y {o2} {c1}"),
            2 => format!("{q1} x: Int | (x {o1} {c1} implies x {o2} {c2})"),
            3 => format!("#{{x: Int | x > 0 and x {o1} {c1}}} {o2} {}", rnd(4)),
            _ => format!("{q1} x: Int | some y: Int | x {o1} y and y {o2} {c2}"),
        };
        forms.push(f);
    }
    let mut src = String::from("sig A {}\n");
    for f in &forms {
        src.push_str(&format!("check {{ {f} }} for 1, 3 bits\n"));
    }
    let check_file = tmp("rand-check.uso", &src);
    let eval_file = tmp("rand-eval.uso", BASE);
    let (_, out) = run(&["check", &check_file, "--all", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    let results = v["results"].as_array().unwrap();
    assert_eq!(results.len(), forms.len());
    let mut compared = 0;
    for (f, r) in forms.iter().zip(results) {
        let status = r["status"].as_str().unwrap_or("");
        assert!(
            status == "violation" || status == "ok",
            "{f}: status={status}"
        );
        let ev = eval_plain(&eval_file, f);
        // 桁あふれ（未定義）の式は、`check` では反例にならず、評価器では真ではない
        if ev == "（未定義）" {
            continue;
        }
        compared += 1;
        assert_eq!(
            ev == "true",
            status == "ok",
            "{f}: check の status={status}、eval={ev}"
        );
    }
    assert!(compared >= 60, "比べた式が少なすぎます: {compared}");
}

/// `util/integer` の `max[es]`・`min[es]`（整数の集合の最大・最小。空なら空）。
#[test]
fn integer_max_min_of_a_set() {
    let src = "open util/integer\nsig A { s: set Int }\n\
        check { all a: A | some a.s implies (max[a.s] in a.s and min[a.s] in a.s and all x: a.s | x <= max[a.s] and x >= min[a.s]) } for 3, 4 bits\n\
        check { all a: A | no a.s implies (no max[a.s] and no min[a.s]) } for 3, 4 bits\n\
        check { all a: A | some a.s implies min[a.s] = max[a.s] } for 3, 4 bits\n";
    let f = tmp("maxmin.uso", src);
    let (_, out) = run(&["check", &f, "--all", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    let st: Vec<&str> = v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(st, ["ok", "ok", "violation"], "{v}");
}
