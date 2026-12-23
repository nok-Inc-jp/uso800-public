//! 変換の検算（`--certify`）のための、回路（Circuit-IR）の書き出し。docs/spec/certificate.md 9 章。
//!
//! CNF を作る直前の回路のうち、根から届く節点だけを、行ごとの簡単なテキストにする。
//! Lean 側の `lean/certcheck/CnfCheck.lean`（`uso800-cnf-check`）がこれを読んで、
//! 回路から CNF を**自分で**作り直し、uso800 の CNF と節の集まりが一致することを確かめる。
//!
//! ```text
//! uso800-circuit 1
//! root <g>            根のゲート（g = 節点番号 * 2 + 否定ビット。0 = FALSE、1 = TRUE）
//! n <i> c             節点 i は定数 FALSE
//! n <i> i             節点 i は入力
//! n <i> a <g> <g> …   節点 i は n 項 AND（子はゲート）
//! v <i> <lit>         節点 i（否定なし）に変換器が割り当てたリテラル（DIMACS の整数）
//! ```
//!
//! 書き出しの正しさ（回路を忠実に写していること）は、この関数を信じている。
//! 節点番号は回路のもののまま（根から届く部分だけを、番号の小さい順に出す）。

use std::fmt::Write;

use crate::circuit::{Circuit, Gate, Node};
use crate::cnf::CnfEncoder;

/// `root` から届く節点を書き出す。`enc` は、その `root` を `assert_true` した後の変換器。
pub fn export_cone(c: &Circuit, root: Gate, enc: &CnfEncoder) -> String {
    let mut reach = vec![false; c.num_nodes()];
    let mut stack = vec![root.index()];
    while let Some(i) = stack.pop() {
        if std::mem::replace(&mut reach[i], true) {
            continue;
        }
        if let Node::And(ch) = c.node(gate_of(i)) {
            stack.extend(ch.iter().map(|g| g.index()));
        }
    }
    let mut out = String::from("uso800-circuit 1\n");
    let _ = writeln!(out, "root {}", raw(root));
    for i in (0..reach.len()).filter(|&i| reach[i]) {
        let g = gate_of(i);
        match c.node(g) {
            Node::Const => {
                let _ = writeln!(out, "n {i} c");
            }
            Node::Input(_) => {
                let _ = writeln!(out, "n {i} i");
            }
            Node::And(ch) => {
                let _ = write!(out, "n {i} a");
                for x in ch.iter() {
                    let _ = write!(out, " {}", raw(*x));
                }
                out.push('\n');
            }
        }
        if let Some(l) = enc.node_lit(g) {
            let _ = writeln!(out, "v {i} {}", l.to_dimacs());
        }
    }
    out
}

fn raw(g: Gate) -> usize {
    g.index() * 2 + usize::from(g.is_negated())
}

/// 節点番号から、否定なしのゲート参照を作る。
fn gate_of(i: usize) -> Gate {
    Gate::from_index(i)
}
