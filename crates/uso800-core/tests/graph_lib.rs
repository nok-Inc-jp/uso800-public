//! `util/graph`（Round 17）のテスト。
//!
//! - 述語ごとの数え上げ: 点が n 個のとき、述語を満たす辺の関係の数が、
//!   (a) 隣接行列を総当たりして数学の定義どおりに書いた判定（Rust）と一致し、
//!   (b) 数学で決まる数（DAG・根つき森・根つき木・Cayley の公式・輪）と一致する
//! - 具体的な小さなグラフで、述語・`roots`・`leaves`・`innerNodes` の答え
//! - 対称性の除去の有効・無効で、SAT / UNSAT が変わらない

use uso800_core::model::Model;
use uso800_core::run::{OutcomeKind, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

fn load(src: &str) -> Model {
    let l = typeck::load("graph.uso", src);
    assert!(!l.has_errors(), "{:?}\n{src}", l.diagnostics);
    l.model.unwrap()
}

fn plain(model: &Model) -> Model {
    let mut m = model.clone();
    m.options.symmetry = false;
    m
}

/// コマンド 0 の解（互いに異なるもの）の数（対称性の除去なし）。
fn count(src: &str) -> usize {
    let model = plain(&load(src));
    let p = prepare_command(&model, 0).unwrap();
    let mut b = BatSatBackend::new();
    let mut n = 0usize;
    let exhausted = p.solve_many(&mut b, 100_000, |o| {
        assert!(matches!(o.kind, OutcomeKind::Sat(_)));
        n += 1;
    });
    assert!(exhausted, "{src}: 解が多すぎて出し切れません");
    n
}

/// コマンド 0 が解を持つか（対称性の除去あり・なしで同じ答えになることも確かめる）。
fn sat(src: &str) -> bool {
    let model = load(src);
    let mut answers = Vec::new();
    for m in [plain(&model), model] {
        let p = prepare_command(&m, 0).unwrap();
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        answers.push(match o.kind {
            OutcomeKind::Sat(_) => true,
            OutcomeKind::Unsat => false,
            other => panic!("{src}: {other:?}"),
        });
    }
    assert_eq!(
        answers[0], answers[1],
        "{src}: 対称性の除去で答えが変わった"
    );
    answers[0]
}

// ---- 数学の定義（隣接行列。uso800 とは独立に書く） ----

type Adj = Vec<Vec<bool>>;

fn adj(n: usize, mask: u32) -> Adj {
    (0..n)
        .map(|i| (0..n).map(|j| (mask >> (i * n + j)) & 1 == 1).collect())
        .collect()
}

/// 1 歩以上で行ける（推移閉包）。
fn plus(a: &Adj) -> Adj {
    let n = a.len();
    let mut c = a.clone();
    for k in 0..n {
        for i in 0..n {
            for j in 0..n {
                if c[i][k] && c[k][j] {
                    c[i][j] = true;
                }
            }
        }
    }
    c
}

/// 0 歩以上で行ける。
fn star(a: &Adj) -> Adj {
    let mut c = plus(a);
    for (i, row) in c.iter_mut().enumerate() {
        row[i] = true;
    }
    c
}

fn sym(a: &Adj) -> Adj {
    let n = a.len();
    (0..n)
        .map(|i| (0..n).map(|j| a[i][j] || a[j][i]).collect())
        .collect()
}

fn no_loops(a: &Adj) -> bool {
    (0..a.len()).all(|i| !a[i][i])
}

fn acyclic(a: &Adj) -> bool {
    let c = plus(a);
    (0..a.len()).all(|i| !c[i][i])
}

fn in_deg(a: &Adj, j: usize) -> usize {
    (0..a.len()).filter(|&i| a[i][j]).count()
}

fn out_deg(a: &Adj, i: usize) -> usize {
    (0..a.len()).filter(|&j| a[i][j]).count()
}

fn weakly(a: &Adj) -> bool {
    let c = star(&sym(a));
    c.iter().all(|r| r.iter().all(|&x| x))
}

fn strongly(a: &Adj) -> bool {
    let c = star(a);
    c.iter().all(|r| r.iter().all(|&x| x))
}

fn rooted(a: &Adj, root: usize) -> bool {
    star(a)[root].iter().all(|&x| x)
}

fn ring(a: &Adj) -> bool {
    let n = a.len();
    (0..n).all(|i| out_deg(a, i) == 1 && in_deg(a, i) == 1) && weakly(a)
}

fn forest(a: &Adj) -> bool {
    acyclic(a) && (0..a.len()).all(|j| in_deg(a, j) <= 1)
}

fn roots(a: &Adj) -> usize {
    (0..a.len()).filter(|&j| in_deg(a, j) == 0).count()
}

fn tree(a: &Adj) -> bool {
    forest(a) && roots(a) <= 1
}

/// n 個の点で、定義 `f` を満たす辺の関係（`n*n` ビット）の数。
fn brute(n: usize, f: impl Fn(&Adj) -> bool) -> usize {
    (0u32..(1u32 << (n * n))).filter(|&m| f(&adj(n, m))).count()
}

// ---- 仕様（点が n 個） ----

fn spec(n: usize, pred: &str) -> String {
    format!(
        "open util/graph[Node]\nsig Node {{}}\none sig G {{ e: Node -> Node }}\nrun {{ {pred} }} for exactly {n} Node"
    )
}

fn spec_root(n: usize, pred: &str) -> String {
    format!(
        "open util/graph[Node]\nsig Node {{}}\none sig G {{ e: Node -> Node, root: one Node }}\nrun {{ {pred} }} for exactly {n} Node"
    )
}

#[test]
fn counts_match_the_definitions_and_the_math() {
    type Case = (&'static str, &'static str, fn(&Adj) -> bool, usize);
    let cases: &[Case] = &[
        ("noSelfLoops[G.e]", "noSelfLoops", no_loops, 3),
        ("undirected[G.e]", "undirected", |a| *a == sym(a), 3),
        ("acyclic[G.e]", "acyclic", acyclic, 4),
        ("dag[G.e]", "dag", acyclic, 4),
        ("weaklyConnected[G.e]", "weaklyConnected", weakly, 3),
        ("stronglyConnected[G.e]", "stronglyConnected", strongly, 3),
        ("ring[G.e]", "ring", ring, 4),
        ("forest[G.e]", "forest", forest, 4),
        ("tree[G.e]", "tree", tree, 4),
    ];
    for &(pred, name, def, max_n) in cases {
        for n in 0..=max_n {
            let got = count(&spec(n, pred));
            let want = brute(n, def);
            assert_eq!(got, want, "{name} (n = {n})");
        }
    }
}

#[test]
fn rooted_counts_match_the_definitions() {
    for n in 1..=3usize {
        // 根の決め方ごと（root は 1 つの原子）の（辺の関係, 根）の組の数
        let got = count(&spec_root(n, "rootedAt[G.e, G.root]"));
        let want: usize = (0u32..(1u32 << (n * n)))
            .map(|m| {
                let a = adj(n, m);
                (0..n).filter(|&r| rooted(&a, r)).count()
            })
            .sum();
        assert_eq!(got, want, "rootedAt (n = {n})");
        let got = count(&spec_root(n, "treeRooted[G.e, G.root]"));
        let want: usize = (0u32..(1u32 << (n * n)))
            .map(|m| {
                let a = adj(n, m);
                (0..n).filter(|&r| forest(&a) && rooted(&a, r)).count()
            })
            .sum();
        assert_eq!(got, want, "treeRooted (n = {n})");
    }
}

#[test]
fn counts_match_known_sequences() {
    // 辺の数: 自己ループなし 2^(n(n-1))
    for (n, want) in [(0, 1), (1, 1), (2, 4), (3, 64), (4, 4096)] {
        assert_eq!(
            count(&spec(n, "noSelfLoops[G.e]")),
            want,
            "noSelfLoops n={n}"
        );
    }
    // ラベルつきの DAG（OEIS A003024）
    for (n, want) in [(0, 1), (1, 1), (2, 3), (3, 25), (4, 543)] {
        assert_eq!(count(&spec(n, "dag[G.e]")), want, "dag n={n}");
    }
    // ラベルつきの根つき森 (n+1)^(n-1)
    for (n, want) in [(0, 1), (1, 1), (2, 3), (3, 16), (4, 125)] {
        assert_eq!(count(&spec(n, "forest[G.e]")), want, "forest n={n}");
    }
    // ラベルつきの根つき木 n^(n-1)（n = 0 は空の木 1 つ）
    for (n, want) in [(0, 1), (1, 1), (2, 2), (3, 9), (4, 64)] {
        assert_eq!(count(&spec(n, "tree[G.e]")), want, "tree n={n}");
    }
    // 根 x を決めた木 n^(n-2)（Cayley の公式）。（辺の関係, 根）の組は n^(n-1)
    for (n, want) in [(1, 1), (2, 2), (3, 9), (4, 64)] {
        assert_eq!(
            count(&spec_root(n, "treeRooted[G.e, G.root]")),
            want,
            "treeRooted n={n}"
        );
    }
    // 輪（点をすべて通る 1 つの輪）(n-1)!
    for (n, want) in [(1, 1), (2, 1), (3, 2), (4, 6)] {
        assert_eq!(count(&spec(n, "ring[G.e]")), want, "ring n={n}");
    }
    // 向きのない関係（対称）: 点の対 n(n+1)/2 について辺の有無 2^(n(n+1)/2)
    for (n, want) in [(0, 1), (1, 2), (2, 8), (3, 64), (4, 1024)] {
        assert_eq!(count(&spec(n, "undirected[G.e]")), want, "undirected n={n}");
    }
}

// ---- 具体的なグラフ ----

const NODES: &str = "open util/graph[Node]\nabstract sig Node {}\none sig A, B, C, D extends Node {}\none sig G { e: Node -> Node }\n";

fn graph(edges: &str, body: &str) -> String {
    format!("{NODES}run {{ G.e = {edges} and ({body}) }} for 4")
}

#[test]
fn concrete_graphs() {
    // A -> B -> C、D は孤立
    let path = "A -> B + B -> C";
    assert!(sat(&graph(
        path,
        "dag[G.e] and acyclic[G.e] and noSelfLoops[G.e]"
    )));
    assert!(sat(&graph(
        path,
        "roots[G.e] = A + D and leaves[G.e] = C + D"
    )));
    assert!(sat(&graph(path, "innerNodes[G.e] = B")));
    assert!(sat(&graph(
        path,
        "isLeaf[G.e, C] and isLeaf[G.e, D] and not isLeaf[G.e, A]"
    )));
    assert!(sat(&graph(
        path,
        "not weaklyConnected[G.e] and not stronglyConnected[G.e]"
    )));
    assert!(sat(&graph(path, "forest[G.e] and not tree[G.e]")));
    // D には行けないので、A は根にならない
    assert!(!sat(&graph(path, "rootedAt[G.e, A]")));
    // 4 点の木（A が根）
    let t = "A -> B + A -> C + C -> D";
    assert!(sat(&graph(
        t,
        "tree[G.e] and treeRooted[G.e, A] and not treeRooted[G.e, B]"
    )));
    assert!(sat(&graph(
        t,
        "roots[G.e] = A and leaves[G.e] = B + D and innerNodes[G.e] = C"
    )));
    assert!(sat(&graph(
        t,
        "weaklyConnected[G.e] and not stronglyConnected[G.e] and not ring[G.e]"
    )));
    assert!(sat(&graph(t, "not undirected[G.e]")));
    // 親が 2 つある点は、森ではない（ひし形）
    let diamond = "A -> B + A -> C + B -> D + C -> D";
    assert!(sat(&graph(
        diamond,
        "dag[G.e] and not forest[G.e] and not tree[G.e] and rootedAt[G.e, A]"
    )));
    // 輪
    let r4 = "A -> B + B -> C + C -> D + D -> A";
    assert!(sat(&graph(
        r4,
        "ring[G.e] and stronglyConnected[G.e] and weaklyConnected[G.e] and not acyclic[G.e]"
    )));
    assert!(sat(&graph(
        r4,
        "roots[G.e] = none and leaves[G.e] = none and innerNodes[G.e] = Node"
    )));
    // 2 つの輪は輪ではない（出入りは 1 本ずつだが、つながっていない）
    let two = "A -> B + B -> A + C -> D + D -> C";
    assert!(sat(&graph(
        two,
        "not ring[G.e] and not weaklyConnected[G.e]"
    )));
    // 自己ループ
    let lp = "A -> A + B -> C + C -> D + D -> B";
    assert!(sat(&graph(
        lp,
        "not noSelfLoops[G.e] and not acyclic[G.e] and not dag[G.e]"
    )));
    // 自己ループだけの 1 点も輪（出入りが 1 本ずつ）。ほかの点は孤立で輪ではない
    assert!(sat(&graph("A -> A", "not ring[G.e]")));
    // 無向（対称）な辺
    let u = "A -> B + B -> A + C -> C";
    assert!(sat(&graph(u, "undirected[G.e] and not noSelfLoops[G.e]")));
    // 逆向きの辺を持つ有向の辺は、対称ではない
    assert!(!sat(&graph("A -> B", "undirected[G.e]")));
}

#[test]
fn laws() {
    // dag は acyclic と同じ。木は森。強連結なら弱連結。輪は強連結・弱連結
    let laws = [
        "dag[G.e] iff acyclic[G.e]",
        "tree[G.e] implies forest[G.e]",
        "treeRooted[G.e, G.root] implies tree[G.e]",
        "stronglyConnected[G.e] implies weaklyConnected[G.e]",
        "ring[G.e] implies stronglyConnected[G.e]",
        "forest[G.e] implies acyclic[G.e]",
        "acyclic[G.e] implies noSelfLoops[G.e]",
        "no G.e implies (acyclic[G.e] and undirected[G.e])",
        "treeRooted[G.e, G.root] implies roots[G.e] = G.root",
        "innerNodes[G.e] & (roots[G.e] + leaves[G.e]) = none",
        "ring[G.e] implies no roots[G.e]",
    ];
    for law in laws {
        let src = format!(
            "open util/graph[Node]\nsig Node {{}}\none sig G {{ e: Node -> Node, root: one Node }}\ncheck {{ {law} }} for 3 Node"
        );
        let model = load(&src);
        let p = prepare_command(&model, 0).unwrap();
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        assert!(
            matches!(o.kind, OutcomeKind::Unsat),
            "{law}: 反例があります"
        );
    }
    // 逆は成り立たない（反例がある）
    for non_law in [
        "forest[G.e] implies tree[G.e]",
        "weaklyConnected[G.e] implies stronglyConnected[G.e]",
        "acyclic[G.e] implies forest[G.e]",
        "noSelfLoops[G.e] implies acyclic[G.e]",
    ] {
        let src = format!(
            "open util/graph[Node]\nsig Node {{}}\none sig G {{ e: Node -> Node, root: one Node }}\ncheck {{ {non_law} }} for 3 Node"
        );
        let model = load(&src);
        let p = prepare_command(&model, 0).unwrap();
        let mut b = BatSatBackend::new();
        let o = p.solve(&mut b);
        assert!(
            matches!(o.kind, OutcomeKind::Sat(_)),
            "{non_law}: 反例がない"
        );
    }
}

#[test]
fn usable_with_an_alias_and_other_modules() {
    // `as` の別名・ほかのモジュール（util/ordering）との併用・べつの sig での 2 回の open
    let src = "open util/graph[Node] as g\nopen util/graph[Other] as h\nopen util/ordering[Other]\nsig Node {}\nsig Other {}\none sig G { e: Node -> Node, f: Other -> Other }\nrun { g/dag[G.e] and h/ring[G.f] and some Other } for 3";
    assert!(sat(src));
    // 順序の隣り合わせの辺は DAG（next は輪にならない）
    let src = "open util/graph[Other]\nopen util/ordering[Other]\nsig Other {}\ncheck { dag[next] and forest[next] and tree[next] } for 4";
    let model = load(src);
    let p = prepare_command(&model, 0).unwrap();
    let mut b = BatSatBackend::new();
    assert!(matches!(p.solve(&mut b).kind, OutcomeKind::Unsat));
}
