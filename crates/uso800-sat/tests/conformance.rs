//! `SatBackend` の適合テスト。バックエンドごとに同じ検査を回す。

use uso800_sat::{Lit, SatBackend, SatResult};

/// 全節がモデルで充足されていること。
fn assert_model_satisfies<B: SatBackend>(b: &B, clauses: &[Vec<Lit>]) {
    for c in clauses {
        assert!(
            c.iter().any(|&l| b.value(l) == Some(true)),
            "モデルが節 {c:?} を満たしていない"
        );
    }
}

fn vars<B: SatBackend>(b: &mut B, n: usize) -> Vec<Lit> {
    (0..n).map(|_| b.new_var()).collect()
}

/// 鳩ノ巣原理 PHP(pigeons, holes) を作る。
#[allow(clippy::needless_range_loop)] // 添字が穴・鳩の番号そのものなので添字ループの方が読みやすい
fn php<B: SatBackend>(b: &mut B, pigeons: usize, holes: usize) -> Vec<Vec<Lit>> {
    let x: Vec<Vec<Lit>> = (0..pigeons).map(|_| vars(b, holes)).collect();
    let mut clauses = Vec::new();
    for p in &x {
        clauses.push(p.clone());
    }
    for h in 0..holes {
        for p in 0..pigeons {
            for q in p + 1..pigeons {
                clauses.push(vec![!x[p][h], !x[q][h]]);
            }
        }
    }
    for c in &clauses {
        b.add_clause(c);
    }
    clauses
}

/// 与えた変数上の全モデルを blocking clause で数える。
fn count_models<B: SatBackend>(b: &mut B, vs: &[Lit]) -> usize {
    let mut n = 0;
    while b.solve(&[]) == SatResult::Sat {
        n += 1;
        let block: Vec<Lit> = vs
            .iter()
            .map(|&v| if b.value(v) == Some(true) { !v } else { v })
            .collect();
        b.add_clause(&block);
        assert!(n <= 1000, "列挙が止まらない");
    }
    n
}

fn check_backend<B: SatBackend>(make: impl Fn() -> B) {
    // 空の式は SAT
    let mut b = make();
    assert_eq!(b.solve(&[]), SatResult::Sat);
    assert_eq!(b.num_vars(), 0);
    assert_eq!(b.num_clauses(), 0);

    // 単位節
    let mut b = make();
    let v = vars(&mut b, 2);
    b.add_clause(&[v[0]]);
    b.add_clause(&[!v[1]]);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    assert_eq!(b.value(v[0]), Some(true));
    assert_eq!(b.value(v[1]), Some(false));
    assert_eq!(b.value(!v[1]), Some(true));
    assert_eq!(b.num_vars(), 2);
    assert_eq!(b.num_clauses(), 2);

    // x ∧ ¬x は UNSAT。Unsat 後は value が無効
    let mut b = make();
    let x = b.new_var();
    b.add_clause(&[x]);
    b.add_clause(&[!x]);
    assert_eq!(b.solve(&[]), SatResult::Unsat);
    assert_eq!(b.value(x), None);
    assert_eq!(b.unsat_core(), Some(vec![]));

    // 空節は UNSAT
    let mut b = make();
    b.add_clause(&[]);
    assert_eq!(b.solve(&[]), SatResult::Unsat);

    // Sat 前は value / unsat_core が無効
    let mut b = make();
    let x = b.new_var();
    assert_eq!(b.value(x), None);
    assert_eq!(b.unsat_core(), None);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    assert_eq!(b.unsat_core(), None);

    // PHP(4,3) は UNSAT
    let mut b = make();
    php(&mut b, 4, 3);
    assert_eq!(b.solve(&[]), SatResult::Unsat);

    // PHP(3,3) は SAT で、モデルが全節を満たす
    let mut b = make();
    let cs = php(&mut b, 3, 3);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    assert_model_satisfies(&b, &cs);

    // ランダム風の 3-SAT（疑似乱数）でもモデルが節を満たす
    let mut b = make();
    let v = vars(&mut b, 20);
    let mut seed = 12345u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    let mut cs = Vec::new();
    for _ in 0..60 {
        let c: Vec<Lit> = (0..3)
            .map(|_| {
                let l = v[next() % 20];
                if next() % 2 == 0 { l } else { !l }
            })
            .collect();
        b.add_clause(&c);
        cs.push(c);
    }
    if b.solve(&[]) == SatResult::Sat {
        assert_model_satisfies(&b, &cs);
    }

    // 仮定: (a ∨ b) のもとで、¬a,¬b を仮定すると UNSAT、a だけなら SAT
    let mut b = make();
    let v = vars(&mut b, 3);
    b.add_clause(&[v[0], v[1]]);
    assert_eq!(b.solve(&[v[0]]), SatResult::Sat);
    assert_eq!(b.value(v[0]), Some(true));
    assert_eq!(b.solve(&[!v[0], !v[1]]), SatResult::Unsat);
    // 仮定は永続しない
    assert_eq!(b.solve(&[]), SatResult::Sat);

    // unsat core ⊆ 仮定 かつ core だけでも UNSAT。無関係な仮定 v[2] は含まれない
    let mut b = make();
    let v = vars(&mut b, 3);
    b.add_clause(&[v[0], v[1]]);
    let assumptions = [v[2], !v[0], !v[1]];
    assert_eq!(b.solve(&assumptions), SatResult::Unsat);
    let core = b.unsat_core().expect("Unsat 直後は core が取れる");
    assert!(
        core.iter().all(|c| assumptions.contains(c)),
        "core={core:?}"
    );
    assert!(!core.is_empty());
    assert!(!core.contains(&v[2]), "無関係な仮定が core に入っている");
    assert_eq!(b.solve(&core), SatResult::Unsat);

    // 正の仮定の core も元の極性で返る
    let mut b = make();
    let v = vars(&mut b, 2);
    b.add_clause(&[!v[0], !v[1]]);
    assert_eq!(b.solve(&[v[0], v[1]]), SatResult::Unsat);
    let core = b.unsat_core().unwrap();
    assert!(core.iter().all(|c| [v[0], v[1]].contains(c)));
    assert_eq!(b.solve(&core), SatResult::Unsat);

    // インクリメンタル: 解く → 節を足す → 再度解く
    let mut b = make();
    let v = vars(&mut b, 2);
    b.add_clause(&[v[0], v[1]]);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    b.add_clause(&[!v[0]]);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    assert_eq!(b.value(v[1]), Some(true));
    b.add_clause(&[!v[1]]);
    assert_eq!(b.solve(&[]), SatResult::Unsat);
    // 一度 UNSAT になったら節を足しても UNSAT のまま
    let y = b.new_var();
    b.add_clause(&[y]);
    assert_eq!(b.solve(&[]), SatResult::Unsat);

    // 列挙: 自由 3 変数 → 8 モデル
    let mut b = make();
    let v = vars(&mut b, 3);
    assert_eq!(count_models(&mut b, &v), 8);

    // 列挙: exactly-one-of-3 → 3 モデル
    let mut b = make();
    let v = vars(&mut b, 3);
    b.add_clause(&v);
    for i in 0..3 {
        for j in i + 1..3 {
            b.add_clause(&[!v[i], !v[j]]);
        }
    }
    assert_eq!(count_models(&mut b, &v), 3);
}

#[test]
fn lit_basics() {
    let l = Lit::pos(5);
    assert_eq!(l.var(), 5);
    assert!(!l.is_negated());
    assert!((!l).is_negated());
    assert_eq!((!l).var(), 5);
    assert_eq!(!!l, l);
    assert_eq!((!l).to_dimacs(), -5);
    assert_eq!(Lit::from_dimacs(-5), Some(!l));
    assert_eq!(Lit::from_dimacs(0), None);
}

#[cfg(feature = "batsat")]
#[test]
fn batsat_conforms() {
    use uso800_sat::BatSatBackend;
    let b = BatSatBackend::new();
    assert_eq!(b.name(), "batsat");
    let caps = b.capabilities();
    assert!(caps.incremental && caps.assumptions && caps.unsat_core && !caps.interrupt);
    check_backend(BatSatBackend::new);
    check_backend(BatSatBackend::default);
}

#[cfg(feature = "cadical")]
#[test]
fn cadical_conforms() {
    use uso800_sat::CadicalBackend;
    let b = CadicalBackend::new();
    assert_eq!(b.name(), "cadical");
    let caps = b.capabilities();
    assert!(caps.incremental && caps.assumptions && caps.unsat_core && !caps.interrupt);
    check_backend(CadicalBackend::new);
    check_backend(CadicalBackend::default);
}
