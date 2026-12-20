//! 式の翻訳の使い回し（`translate.rs` の `memo_key`）が回路を変えないことの確かめ。
//!
//! 使い回しを止めて翻訳した回路と、有効にして翻訳した回路が、ノードの並びまで同じ（`Circuit::fingerprint`）で
//! あること。回路が同じなら CNF も解も同じになるので、使い回しの鍵の取りこぼし（束縛・時刻・引数の違いを
//! 見落として別の式の結果を返す）があれば、ここで必ず食い違う。
//!
//! 使い回しの切り替えはプロセス全体に効くので、このファイルのテストは 1 つの `#[test]` にまとめてある。

use uso800_core::run::prepare_command;
use uso800_core::translate::set_memo_enabled;
use uso800_core::typeck;

/// 使い回しの落とし穴になりそうな仕様（同じ式が別の束縛・引数・時刻で現れる）。
const TRAPS: &[(&str, &str)] = &[
    (
        "same_expr_other_binding",
        r#"
sig A { r: set A, s: lone A }
pred p[x: A, y: A] { y in x.r }
fun f[x: A]: set A { x.r + x.s }
run { all x: A | all y: A | p[x, y] implies (p[y, x] or some z: A | (z in f[x] and p[z, x])) } for 3
run { some x: A | let t = x.r | all y: A | (y in t) implies (let t2 = y.r | some t2 & t) } for 3
run { all x, y: A | (x.r = y.r) implies (all z: A | z in x.r iff z in y.r) } for 3
run { all x: A | all y: A | (some x.r & y.r) iff (some z: A | z in x.r and z in y.r) } for 4
run { some x: A | some y: A | p[x, y] and not p[y, x] and f[x] = f[y] } for 3
"#,
    ),
    (
        "int_in_quantifier",
        r#"
sig A { n: lone Int, r: set A }
run { all x: A | all y: A | (some x.n and some y.n and x.n < y.n) implies (plus[x.n, 1] <= y.n) } for 3 but 4 bits
run { some x: A | #(x.r) = plus[#(x.r & x.r), 0] and (all y: A | #(y.r) >= 0) } for 3 but 4 bits
run { all x: A | all y: A | x.n = y.n implies minus[x.n, y.n] = 0 } for 3 but 4 bits
check { all x: A | all y: A | (some x.n and some y.n) implies (x.n < y.n or x.n >= y.n) } for 3 but 4 bits
"#,
    ),
    (
        "temporal_prime",
        r#"
sig U {}
var sig Q { var who: one U }
init { no Q }
action push[u: U] { some q: Q' - Q | q.who' = u and Q' = Q + q }
action pop[q: Q] { Q' = Q - q }
run { eventually some Q } for 2 U, 2 Q, 4 steps
check { always all q: Q | one q.who } for 2 U, 2 Q, 4 steps
run { some u: U | eventually (some q: Q | q.who = u and after (not (q in Q))) } for 2 U, 2 Q, 5 steps
run { always (all q: Q | q.who' = q.who or not (q in Q')) } for 2 U, 2 Q, 4 steps
"#,
    ),
    (
        "closure_reuse",
        r#"
sig N { e: set N }
run { all a: N | all b: N | (a in b >> ^e) implies (all c: N | (c in a >> ^e) implies (c in b >> ^e)) } for 4
run { all a: N | (a in a >> ^e) iff (some b: N | b in a.e and a in b >> ^e) } for 4
run { some a: N | a >> *e = N and no b: N | b in a >> ^e - a >> *e } for 4
"#,
    ),
];

fn spec_files() -> Vec<std::path::PathBuf> {
    let base = format!("{}/tests", env!("CARGO_MANIFEST_DIR"));
    let mut out = Vec::new();
    for d in [
        "specs",
        "alloy_classics",
        "example_specs",
        "int_specs",
        "string_specs",
        "temporal_specs",
    ] {
        let mut v: Vec<_> = std::fs::read_dir(format!("{base}/{d}"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "uso"))
            .collect();
        v.sort();
        out.extend(v);
    }
    let examples = format!("{}/../../examples", env!("CARGO_MANIFEST_DIR"));
    for f in ["perm.uso", "order.uso"] {
        out.push(std::path::PathBuf::from(&examples).join(f));
    }
    out
}

/// 1 つの仕様の全コマンドの（回路の指紋, ノード数, 入力数）。回路を持たないコマンド（`check deadlock` の一部など）は `None`。
fn circuits(name: &str, src: &str) -> Vec<Option<(u64, usize, usize)>> {
    let loaded = typeck::load(name, src);
    assert!(
        !loaded.has_errors(),
        "{name}: 型検査のエラー: {:?}",
        loaded.diagnostics
    );
    let model = loaded.model.unwrap();
    (0..model.commands.len())
        .map(|i| {
            let p = prepare_command(&model, i).unwrap();
            p.circuit()
                .map(|c| (c.fingerprint(), c.num_nodes(), c.num_inputs()))
        })
        .collect()
}

#[test]
fn memo_does_not_change_circuits() {
    let mut sources: Vec<(String, String)> = TRAPS
        .iter()
        .map(|(n, s)| (format!("{n}.uso"), (*s).to_string()))
        .collect();
    for p in spec_files() {
        // 使い回しなしの翻訳は遅い（量化子の本体を毎回作り直す）ので、重い題材（n クイーン）は小さいものだけ
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if name.starts_with("queens") && name != "queens3.uso" {
            continue;
        }
        sources.push((name, std::fs::read_to_string(&p).unwrap()));
    }
    let mut compared = 0;
    for (name, src) in &sources {
        set_memo_enabled(false);
        let off = circuits(name, src);
        set_memo_enabled(true);
        let on = circuits(name, src);
        assert_eq!(
            off, on,
            "{name}: 使い回しの有無で回路が違う（鍵の取りこぼし）"
        );
        compared += off.iter().flatten().count();
    }
    assert!(compared >= 300, "比べた回路が少なすぎます: {compared}");
}
