//! `query`（解の上で文字列の式を評価する）のテスト。perm.uso の反例と order.uso のトレースを使う。

use uso800_core::model::Model;
use uso800_core::query::{QueryEnv, QueryError, QueryValue, Solution, evaluate};
use uso800_core::run::{OutcomeKind, Solved, prepare_command};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;
use uso800_syntax::Parsed;

struct Fixture {
    source: String,
    parsed: Parsed,
    model: Model,
    solved: Solved,
}

fn solve(example: &str, cmd: usize) -> Fixture {
    let path = format!("{}/../../examples/{example}", env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(path).unwrap();
    let loaded = typeck::load(example, &source);
    assert!(!loaded.has_errors(), "{:?}", loaded.diagnostics);
    let model = loaded.model.unwrap();
    let solved = {
        let p = prepare_command(&model, cmd).unwrap();
        let o = p.solve(&mut BatSatBackend::new());
        let OutcomeKind::Sat(s) = o.kind else {
            panic!("解があるはず: {:?}", o.kind)
        };
        *s
    };
    Fixture {
        source,
        parsed: loaded.parsed,
        model,
        solved,
    }
}

impl Fixture {
    fn eval(
        &self,
        expr: &str,
        state: Option<usize>,
    ) -> Result<uso800_core::query::QueryOutput, QueryError> {
        let solution = match &self.solved.trace {
            Some(t) => Solution::Trace(t),
            None => Solution::Instance(&self.solved.instance),
        };
        let named: Vec<_> = self
            .solved
            .params
            .iter()
            .chain(&self.solved.witness)
            .cloned()
            .collect();
        let env = QueryEnv {
            file: &self.parsed.file,
            source: &self.source,
            model: &self.model,
            solution,
            named: &named,
            inst_atoms: &[],
        };
        evaluate(&env, expr, state, 50)
    }
}

#[test]
fn perm_witness_names_and_functions() {
    let f = solve("perm.uso", 0);
    // 証拠の名前 s, d が使える
    let q = f.eval("s", None).unwrap();
    assert_eq!(q.type_name, "set");
    let QueryValue::Set {
        arity,
        count,
        tuples,
        ..
    } = &q.value
    else {
        panic!()
    };
    assert_eq!((*arity, *count), (1, 1));
    assert_eq!(tuples[0][0].label, "S0");
    assert_eq!(tuples[0][0].id, "Staff$0");
    assert_eq!(q.state, None);
    // 反例なので canRead[s, d] は真、Secret の文書
    assert_eq!(
        f.eval("canRead[s, d]", None).unwrap().value.as_bool(),
        Some(true)
    );
    assert_eq!(
        f.eval("d.level = Secret", None).unwrap().value.as_bool(),
        Some(true)
    );
    // 関数と集合
    assert!(matches!(
        f.eval("s.roles", None).unwrap().value,
        QueryValue::Set { arity: 1, .. }
    ));
    let p = f.eval("perms[s]", None).unwrap();
    assert!(matches!(p.value, QueryValue::Set { arity: 1, count, .. } if count >= 1));
    // 整数
    let n = f.eval("#Role", None).unwrap();
    assert_eq!(n.type_name, "int");
    // perm.uso の check は 3 bits（-4〜3）なので、ロールが 4 つの解では #Role が桁あふれして
    // 未定義（value: None）になる。どちらになるかは見つかった解しだい（対称性の除去でも変わる）
    match n.value {
        QueryValue::Int { value: Some(v), .. } => assert!((0..=3).contains(&v)),
        QueryValue::Int { value: None, .. } => {}
        ref other => panic!("{other:?}"),
    }
    // 不変条件の本体と同じ式
    assert_eq!(
        f.eval("no r: Role | r in r >> ^parent", None)
            .unwrap()
            .value
            .as_bool(),
        Some(true)
    );
}

#[test]
fn perm_atom_labels_work_too() {
    let f = solve("perm.uso", 0);
    // 原子の表示名（S0）でも書ける。witness の s は S0
    assert_eq!(f.eval("S0 = s", None).unwrap().value.as_bool(), Some(true));
    assert_eq!(
        f.eval("S0 in Staff", None).unwrap().value.as_bool(),
        Some(true)
    );
    // enum の値は仕様の名前なので、そのまま使える
    assert_eq!(
        f.eval("some Secret", None).unwrap().value.as_bool(),
        Some(true)
    );
}

#[test]
fn order_state_changes_the_value() {
    // run { some o | eventually o.status = Shipped }（コマンド 3）。o は skolem
    let f = solve("order.uso", 3);
    assert!(f.solved.trace.is_some());
    let n = f.solved.trace.as_ref().unwrap().states.len();
    let statuses: Vec<String> = (0..n)
        .map(|t| f.eval("o.status", Some(t)).unwrap().display())
        .collect();
    assert!(
        statuses.iter().any(|s| s != &statuses[0]),
        "状態によって o.status が変わるはず: {statuses:?}"
    );
    assert_eq!(f.eval("o.status", None).unwrap().display(), statuses[0]);
    assert_eq!(f.eval("o.status", Some(0)).unwrap().state, Some(0));
    // 時相の式（例なので「いつか Shipped」は真。最後の状態では Shipped）
    assert_eq!(
        f.eval("eventually o.status = Shipped", None)
            .unwrap()
            .value
            .as_bool(),
        Some(true)
    );
    assert_eq!(
        f.eval("o.status", Some(n - 1)).unwrap().display(),
        "{Shipped}"
    );
    assert_eq!(f.eval("o.status", Some(0)).unwrap().display(), "{Unpaid}");
    // 範囲外の state
    match f.eval("o.status", Some(n)) {
        Err(QueryError::Usage { ja, .. }) => assert!(ja.contains("state"), "{ja}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn syntax_and_type_errors_are_diagnostics() {
    let f = solve("perm.uso", 0);
    // 構文エラー
    match f.eval("s.roles +", None) {
        Err(QueryError::Spec(ds)) => {
            assert!(!ds.is_empty());
            assert_eq!(ds[0].span.file, "<expr>");
            assert_eq!(ds[0].span.line, 1);
        }
        other => panic!("{other:?}"),
    }
    // 余りがある
    assert!(matches!(f.eval("s s", None), Err(QueryError::Spec(_))));
    // 知らない名前（もしかして付き）
    match f.eval("s.rolez", None) {
        Err(QueryError::Spec(ds)) => assert_eq!(ds[0].code, "E0307"),
        other => panic!("{other:?}"),
    }
    match f.eval("canRea[s, d]", None) {
        Err(QueryError::Spec(ds)) => {
            assert_eq!(ds[0].code, "E0303");
            assert!(ds[0].fix.is_some(), "{ds:?}");
        }
        other => panic!("{other:?}"),
    }
    // 型の誤り
    match f.eval("some (s and d)", None) {
        Err(QueryError::Spec(ds)) => assert_eq!(ds[0].code, "E0301"),
        other => panic!("{other:?}"),
    }
    // 空の式
    assert!(matches!(f.eval("", None), Err(QueryError::Spec(_))));
}
