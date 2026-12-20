//! `--certify=kernel`: LRAT の証明を、Lean のカーネルだけで確かめるための Lean のファイルを書く。
//! docs/spec/certificate.md 8 章。
//!
//! 書き出すファイルは `lean/certcheck/Uso800Cert/Kernel.lean`（RUP の検査器 `goK` と、その健全性の証明 `sound`）を import し、
//! CNF と LRAT の証明を Lean の項として埋め込んで、
//!
//! ```lean
//! theorem chk : goK (mkF 1 {} cnfData) proof = true := by decide +kernel
//! theorem unsat : ∀ a : Nat → Bool, ¬ Sat a cnfData := sound cnfData proof chk
//! #print axioms unsat
//! ```
//!
//! を `lean` に読ませる。`decide +kernel` は Lean のカーネルが評価する（`native_decide` ではない）。
//! リテラルは、Lean が速く読めるように自然数に符号化する（DIMACS の `+v` は `2v`、`-v` は `2v+1`）。

// `--certify` は feature `cadical` のときだけ使う（テストはいつでも回る）。
#![cfg_attr(not(feature = "cadical"), allow(dead_code))]

use std::fmt::Write;

use uso800_core::sat::Cnf;

/// LRAT の 1 行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 節の追加（RUP）。`lits` が空なら空節（証明の終わり）。
    Add {
        id: u64,
        lits: Vec<i64>,
        hints: Vec<u64>,
    },
    /// 節の削除。
    Del(Vec<u64>),
}

/// LRAT（テキスト形式）を読む。RAT の行（ヒントに負の数がある行）は、カーネルの検査器が扱えないのでエラー。
pub fn parse_lrat(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (ln, line) in text.lines().enumerate() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.is_empty() || toks[0] == "c" {
            continue;
        }
        let bad = |t: &str| format!("LRAT の {} 行目を読めません: {t}", ln + 1);
        if toks.get(1) == Some(&"d") {
            let ids = toks[2..]
                .iter()
                .take_while(|t| **t != "0")
                .map(|t| t.parse::<u64>().map_err(|_| bad(t)))
                .collect::<Result<Vec<_>, _>>()?;
            steps.push(Step::Del(ids));
            continue;
        }
        let id: u64 = toks[0].parse().map_err(|_| bad(toks[0]))?;
        let nums = toks[1..]
            .iter()
            .map(|t| t.parse::<i64>().map_err(|_| bad(t)))
            .collect::<Result<Vec<_>, _>>()?;
        let z = nums
            .iter()
            .position(|&n| n == 0)
            .ok_or_else(|| bad("節の終わりの 0 がありません"))?;
        let lits = nums[..z].to_vec();
        let hint_part = &nums[z + 1..];
        let hints_end = hint_part
            .iter()
            .position(|&n| n == 0)
            .ok_or_else(|| bad("ヒントの終わりの 0 がありません"))?;
        let mut hints = Vec::with_capacity(hints_end);
        for &h in &hint_part[..hints_end] {
            if h < 0 {
                return Err(format!(
                    "LRAT の {} 行目は RAT の行です（カーネルの検査器は RUP だけを扱います）",
                    ln + 1
                ));
            }
            hints.push(h as u64);
        }
        steps.push(Step::Add { id, lits, hints });
    }
    Ok(steps)
}

/// DIMACS のリテラルを、Lean の検査器の符号化（`+v` は `2v`、`-v` は `2v+1`）にする。
pub fn encode_lit(n: i64) -> u64 {
    if n > 0 {
        2 * n as u64
    } else {
        2 * n.unsigned_abs() + 1
    }
}

fn list<T: std::fmt::Display>(out: &mut String, xs: impl IntoIterator<Item = T>) {
    out.push('[');
    for (i, x) in xs.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{x}");
    }
    out.push(']');
}

/// 検査する Lean のファイルの中身。`sha256` は DIMACS の sha256（コメントに残す）。
pub fn lean_source(cnf: &Cnf, steps: &[Step], sha256: &str) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "import Uso800Cert.Kernel\n\n-- uso800 --certify=kernel（docs/spec/certificate.md）\n-- CNF（DIMACS）の sha256: {sha256}\n-- {} 変数・{} 節、LRAT {} 行\n\nopen Uso800Cert\n\nset_option maxRecDepth 1000000\nset_option maxHeartbeats 0\n",
        cnf.num_vars,
        cnf.clauses.len(),
        steps.len()
    );
    s.push_str("/-- CNF。リテラルは符号化した自然数（`+v` は `2v`、`-v` は `2v+1`）。 -/\ndef cnfData : List (List Nat) := ");
    s.push('[');
    for (i, c) in cnf.clauses.iter().enumerate() {
        if i > 0 {
            s.push_str(",\n");
        }
        list(
            &mut s,
            c.iter().map(|l| encode_lit(i64::from(l.to_dimacs()))),
        );
    }
    s.push_str("]\n\n/-- LRAT の証明。 -/\ndef proof : List Step := [");
    for (i, st) in steps.iter().enumerate() {
        if i > 0 {
            s.push_str(",\n");
        }
        match st {
            Step::Add { id, lits, hints } => {
                let _ = write!(s, ".add {id} ");
                list(&mut s, lits.iter().map(|&n| encode_lit(n)));
                s.push(' ');
                list(&mut s, hints.iter());
            }
            Step::Del(ids) => {
                s.push_str(".del ");
                list(&mut s, ids.iter());
            }
        }
    }
    s.push_str(
        "]\n\n/-- 検査器 `goK` が、カーネルの評価だけで受理する。 -/\ntheorem chk : goK (mkF 1 {} cnfData) proof = true := by decide +kernel\n\n/-- どんな割り当てでも、この CNF は満たされない。 -/\ntheorem unsat : ∀ a : Nat → Bool, ¬ Sat a cnfData := sound cnfData proof chk\n\n#print axioms unsat\n",
    );
    s
}

/// `lean` の出力から、`#print axioms unsat` が示した公理の一覧を取り出す。なければ `None`。
pub fn parse_axioms(output: &str) -> Option<Vec<String>> {
    let start = output.find("'unsat' depends on axioms:")?;
    let rest = &output[start..];
    let open = rest.find('[')?;
    let close = rest[open..].find(']')? + open;
    Some(
        rest[open + 1..close]
            .split(',')
            .map(|a| a.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|a| !a.is_empty())
            .collect(),
    )
}

/// 許す公理（Lean の標準の 3 つ）。これ以外（`Lean.ofReduceBool`・`sorryAx` など）が出たら失敗にする。
pub const ALLOWED_AXIOMS: [&str; 3] = ["propext", "Classical.choice", "Quot.sound"];

/// 公理の一覧に、許さないものがあれば、その名前。
pub fn forbidden_axiom(axioms: &[String]) -> Option<&str> {
    axioms
        .iter()
        .map(String::as_str)
        .find(|a| !ALLOWED_AXIOMS.contains(a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uso800_core::sat::Lit;

    #[test]
    fn parses_lrat_lines() {
        let t = "5 1 -2 0 3 4 0\n6 d 1 2 0\n7 0 5 6 0\n";
        let s = parse_lrat(t).unwrap();
        assert_eq!(
            s,
            vec![
                Step::Add {
                    id: 5,
                    lits: vec![1, -2],
                    hints: vec![3, 4]
                },
                Step::Del(vec![1, 2]),
                Step::Add {
                    id: 7,
                    lits: vec![],
                    hints: vec![5, 6]
                },
            ]
        );
    }

    #[test]
    fn rat_lines_are_refused() {
        let e = parse_lrat("5 1 0 3 -4 2 0\n").unwrap_err();
        assert!(e.contains("RAT"), "{e}");
        assert!(parse_lrat("5 1 2\n").is_err());
        assert!(parse_lrat("x 1 0 0\n").is_err());
    }

    #[test]
    fn literal_encoding() {
        assert_eq!(encode_lit(1), 2);
        assert_eq!(encode_lit(-1), 3);
        assert_eq!(encode_lit(7), 14);
        assert_eq!(encode_lit(-7), 15);
    }

    #[test]
    fn source_shape() {
        let cnf = Cnf {
            num_vars: 2,
            clauses: vec![
                vec![Lit::from_dimacs(1).unwrap(), Lit::from_dimacs(-2).unwrap()],
                vec![Lit::from_dimacs(-1).unwrap()],
            ],
        };
        let steps = vec![Step::Add {
            id: 3,
            lits: vec![],
            hints: vec![1, 2],
        }];
        let src = lean_source(&cnf, &steps, "abc");
        assert!(
            src.contains("def cnfData : List (List Nat) := [[2,5],\n[3]]"),
            "{src}"
        );
        assert!(
            src.contains("def proof : List Step := [.add 3 [] [1,2]]"),
            "{src}"
        );
        assert!(src.contains("by decide +kernel"));
        assert!(!src.contains("native_decide"));
        assert!(src.contains("#print axioms unsat"));
    }

    #[test]
    fn axioms_are_read_and_checked() {
        let out = "'unsat' depends on axioms: [propext, Classical.choice, Quot.sound]\n";
        let ax = parse_axioms(out).unwrap();
        assert_eq!(ax, ["propext", "Classical.choice", "Quot.sound"]);
        assert_eq!(forbidden_axiom(&ax), None);
        let out = "'unsat' depends on axioms: [propext,\n Lean.ofReduceBool, Quot.sound]\n";
        let ax = parse_axioms(out).unwrap();
        assert_eq!(forbidden_axiom(&ax), Some("Lean.ofReduceBool"));
        let ax = parse_axioms("'unsat' depends on axioms: [sorryAx]").unwrap();
        assert_eq!(forbidden_axiom(&ax), Some("sorryAx"));
        assert_eq!(parse_axioms("error"), None);
    }
}
