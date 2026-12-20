//! Round 31 の CLI: `--inst-from`（外の JSON の部分インスタンス）・`eval --table`（述語・関数の表）・
//! `testgen --cover`・`simulate --cover/--weight`（網羅）・`--loop-state`（ラッソの最後の手の状態）。

use std::process::Command;

use serde_json::Value;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r31-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let p = dir.join(format!("{n}-{name}"));
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn json_of(args: &[&str]) -> Value {
    let (_, o, e) = run(args);
    serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o} {e}"))
}

fn example(rel: &str) -> String {
    format!("{}/../../examples/{rel}", env!("CARGO_MANIFEST_DIR"))
}

// ---- --inst-from ----

const DEPS: &str = "\
enum Layer { Domain, App, Infra }
sig Mod { layer: one Layer, imports: set Mod }
pred may[a: Layer, b: Layer] { a = b or (a = Infra and b != Infra) or (a = App and b = Domain) }
assert LayersHold { all m, n: Mod | n in m.imports implies may[m.layer, n.layer] }
assert NoSelfImport { no m: Mod | m in m.imports }
check LayersHold for 4
check NoSelfImport
run { some imports }
";

const DEPS_GOOD: &str = r#"{
  "sigs": { "Mod": ["core", "service", "store"] },
  "fields": {
    "layer": [["core", "@Domain"], ["service", "@App"], ["store", "@Infra"]],
    "imports": [["service", "core"], ["store", "service"], ["store", "core"]]
  }
}"#;

// store(Infra) → service(App) は許される。domain → infra は許されない
const DEPS_BAD: &str = r#"{
  "sigs": { "Mod": ["core", "service", "store"] },
  "fields": {
    "layer": [["core", "@Domain"], ["service", "@App"], ["store", "@Infra"]],
    "imports": [["core", "store"], ["service", "core"]]
  }
}"#;

#[test]
fn inst_from_reads_a_list_longer_than_the_parser_chain_limit() {
    // 原子 1500 個（構文解析器の `+` の鎖の上限 1000 を超える）。以前は E0201「式の鎖が長すぎます」で、利用者が直せなかった
    // （ある事例の URL の一覧を渡して見つけた。Round 43）
    let atoms: Vec<String> = (0..1500).map(|i| format!("\"a{i}\"")).collect();
    let j = tmp(
        "long.json",
        &format!(r#"{{"sigs":{{"A":[{}]}}}}"#, atoms.join(",")),
    );
    let spec = tmp(
        "long.uso",
        "sig A {}\nassert Many { #A > 1000 }\ncheck Many for 1 A, 12 bits\n",
    );
    let v = json_of(&["check", &spec, "--all", "--inst-from", &j, "--json"]);
    assert_eq!(v["results"][0]["status"], "ok", "{v}");
}

#[test]
fn inst_from_checks_the_given_graph() {
    let spec = tmp("deps.uso", DEPS);
    let good = tmp("good.json", DEPS_GOOD);
    let v = json_of(&["check", &spec, "--all", "--inst-from", &good, "--json"]);
    let rs = v["results"]
        .as_array()
        .unwrap_or_else(|| v.as_array().unwrap());
    // check LayersHold / check NoSelfImport / run: すべて inst つき
    let all: Vec<&Value> = rs.iter().collect();
    assert_eq!(all.len(), 3, "{v}");
    assert_eq!(all[0]["status"], "ok", "{}", all[0]);
    assert_eq!(all[1]["status"], "ok");
    assert_eq!(all[0]["bounds"]["inst"]["name"], "inst_from_json");
    assert_eq!(
        all[0]["bounds"]["inst"]["atoms"],
        serde_json::json!(["core", "service", "store"])
    );
    // 悪いグラフは反例になり、反例の中の名前が inst の名前になる
    let bad = tmp("bad.json", DEPS_BAD);
    let v = json_of(&["check", &spec, "--cmd", "0", "--inst-from", &bad, "--json"]);
    assert_eq!(v["status"], "violation", "{v}");
    let atoms = v["result"]["instance"]["atoms"].as_array().unwrap();
    let names: Vec<&str> = atoms
        .iter()
        .filter_map(|a| a["inst_name"].as_str())
        .collect();
    assert!(
        names.contains(&"core") && names.contains(&"store"),
        "{names:?}"
    );
}

#[test]
fn inst_from_keeps_an_explicit_inst_of_the_command() {
    let spec = tmp(
        "keep.uso",
        "sig A { f: set A }\ninst Own { A = `x + `y }\ncheck { no f } for 3 but inst Own\ncheck { no f } for 3\n",
    );
    let j = tmp("j.json", r#"{"sigs":{"A":["p"]}}"#);
    let v = json_of(&["check", &spec, "--all", "--inst-from", &j, "--json"]);
    let rs: Vec<&Value> = v
        .as_array()
        .map_or_else(|| vec![&v], |a| a.iter().collect());
    let rs: Vec<&Value> = if rs.len() == 1 && rs[0]["results"].is_array() {
        rs[0]["results"].as_array().unwrap().iter().collect()
    } else {
        rs
    };
    assert_eq!(rs[0]["bounds"]["inst"]["name"], "Own");
    assert_eq!(rs[1]["bounds"]["inst"]["name"], "inst_from_json");
}

#[test]
fn inst_from_accepts_in_and_ni_and_run() {
    let spec = tmp("run.uso", "sig A { f: set A }\nrun { some f } for 3\n");
    let j = tmp(
        "in.json",
        r#"{"sigs":{"A":{"ni":["a"],"in":["a","b"]}},"fields":{"f":{"in":[["a","b"]]}}}"#,
    );
    let (code, out, err) = run(&["run", &spec, "--inst-from", &j, "--plain"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("a=A0") && out.contains("b=A1"), "{out}");
}

#[test]
fn inst_from_errors_are_diagnosed() {
    let spec = tmp("e.uso", "sig A {}\nrun {} for 2\n");
    for (body, needle) in [
        ("[]", "E0360"),
        (r#"{"sig":{}}"#, "知らないキー"),
        (r#"{"sigs":{"A":["a-1"]}}"#, "使えません"),
        ("{", "読めません"),
    ] {
        let j = tmp("bad.json", body);
        let (code, _, err) = run(&["run", &spec, "--inst-from", &j]);
        assert_eq!(code, 64, "{body}: {err}");
        assert!(err.contains(needle), "{body}: {err}");
    }
    // 仕様に合わない名前は、型検査の診断（E0303。位置は足した inst の中）
    let j = tmp("name.json", r#"{"sigs":{"Nope":["a"]}}"#);
    let (code, out, _) = run(&["run", &spec, "--inst-from", &j, "--plain"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("inst_from_json") || out.contains("Nope"),
        "{out}"
    );
    // JSON のファイルがない
    let (code, _, err) = run(&["run", &spec, "--inst-from", "/no/such/file.json"]);
    assert_eq!(code, 64, "{err}");
    // test では使えない
    let (code, _, err) = run(&["test", &spec, "--inst-from", &j]);
    assert_eq!(code, 64, "{err}");
}

#[test]
fn inst_from_skips_inductive_and_unbounded() {
    let spec = tmp(
        "ind.uso",
        "sig A { var f: set A }\nassert P { always f in f }\ncheck inductive P\ncheck P for 3, 4 steps\n",
    );
    let j = tmp("a.json", r#"{"sigs":{"A":["a"]}}"#);
    let v = json_of(&["check", &spec, "--all", "--inst-from", &j, "--json"]);
    let rs = v["results"]
        .as_array()
        .unwrap_or_else(|| v.as_array().unwrap());
    // check inductive には付かない（E0364 にならずに実行できる）
    assert!(
        rs[0]["bounds"].get("inst").is_none_or(Value::is_null),
        "{}",
        rs[0]
    );
    assert_eq!(rs[1]["bounds"]["inst"]["name"], "inst_from_json");
}

#[test]
fn inst_from_works_for_eval() {
    let spec = tmp("deps.uso", DEPS);
    let good = tmp("good.json", DEPS_GOOD);
    let (code, out, err) = run(&[
        "eval",
        &spec,
        "--cmd",
        "2",
        "--inst-from",
        &good,
        "--expr",
        "#imports",
        "--plain",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), "3");
}

// ---- inst と部分集合の sig ----

#[test]
fn inst_works_with_subset_sigs_in_the_cli() {
    let spec = tmp(
        "sub.uso",
        "sig A {}\nsig B in A {}\ninst I { A = `a1 + `a2  B = `a1 }\nrun { some B } for 3 but inst I\n",
    );
    let v = json_of(&["run", &spec, "--json"]);
    assert_eq!(v["status"], "sat", "{v}");
    let (code, out, _) = run(&[
        "run",
        &tmp(
            "multi.uso",
            "sig A {}\nsig D {}\nsig M in A + D {}\ninst I { M = `m }\nrun {} for inst I\n",
        ),
        "--plain",
    ]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("E0390") && out.contains("複数の根"), "{out}");
}

// ---- eval --table ----

const TABLE: &str = "\
enum Flag { IsTest, IsDoc, IsSrc }
enum Kind { Dir, Ext }
sig Mod { imports: set Mod }
pred may[k: Kind, f: Flag] { k = Dir implies f != IsSrc }
fun other[f: Flag]: set Flag { Flag - f }
pred nothing { no Mod }
pred bigArg[s: set Flag] { some s }
";

#[test]
fn table_lists_every_argument_tuple_of_a_pred() {
    let spec = tmp("table.uso", TABLE);
    let (code, out, err) = run(&["eval", &spec, "--table", "may", "--plain"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("pred may: 6 行（真 5）"), "{out}");
    assert!(out.contains("Dir | IsSrc  | false"), "{out}");
    assert!(out.contains("Ext | IsSrc  | true"), "{out}");
    let v = json_of(&["eval", &spec, "--table", "may", "--json"]);
    assert_eq!(v["ok"], true);
    assert_eq!(v["table"]["count"], 6);
    assert_eq!(v["table"]["true_count"], 5);
    assert_eq!(v["table"]["params"][0]["name"], "k");
    assert_eq!(v["table"]["params"][0]["size"], 2);
    let rows = v["table"]["rows"].as_array().unwrap();
    assert_eq!(rows[2]["args"], serde_json::json!(["Dir", "IsSrc"]));
    assert_eq!(rows[2]["value"], false);
}

#[test]
fn table_of_a_function_and_a_nullary_pred() {
    let spec = tmp("table.uso", TABLE);
    let (code, out, _) = run(&["eval", &spec, "--table", "other", "--plain"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("fun other: 3 行"), "{out}");
    assert!(out.contains("IsTest | {IsDoc, IsSrc}"), "{out}");
    // 引数のない述語は 1 行（インスタンスは一番小さいスコープ。ここでは空の Mod でも解ける）
    let v = json_of(&["eval", &spec, "--table", "nothing", "--json"]);
    assert_eq!(v["table"]["count"], 1, "{v}");
}

#[test]
fn table_errors() {
    let spec = tmp("table.uso", TABLE);
    let (code, out, _) = run(&["eval", &spec, "--table", "nope", "--plain"]);
    assert_eq!(code, 2);
    assert!(out.contains("あるのは") && out.contains("may"), "{out}");
    let (code, out, _) = run(&["eval", &spec, "--table", "bigArg", "--plain"]);
    assert_eq!(code, 2);
    assert!(out.contains("one"), "{out}");
    let (code, _, err) = run(&["eval", &spec, "--table", "may", "--expr", "1"]);
    assert_eq!(code, 64, "{err}");
}

#[test]
fn table_uses_the_inst_from_instance() {
    let spec = tmp(
        "t2.uso",
        "sig Mod { imports: set Mod }\npred leaf[m: Mod] { no m.imports }\n",
    );
    let j = tmp(
        "g.json",
        r#"{"sigs":{"Mod":["a","b","c"]},"fields":{"imports":[["a","b"]]}}"#,
    );
    let v = json_of(&[
        "eval",
        &spec,
        "--table",
        "leaf",
        "--inst-from",
        &j,
        "--json",
    ]);
    assert_eq!(v["table"]["count"], 3, "{v}");
    assert_eq!(v["table"]["true_count"], 2);
}

// ---- testgen --cover ----

#[test]
fn testgen_cover_forces_the_action_and_reports_a_table() {
    let order = example("order.uso");
    let v = json_of(&[
        "testgen",
        &order,
        "--count",
        "2",
        "--steps",
        "5",
        "--cover",
        "cancel,refund",
        "--json",
    ]);
    assert_eq!(v["status"], "ok", "{v}");
    let cov = &v["coverage"];
    assert_eq!(cov["cases"], 2);
    assert_eq!(cov["cover"], serde_json::json!(["cancel", "refund"]));
    let acts = cov["actions"].as_array().unwrap();
    assert_eq!(acts.len(), 4);
    for a in acts {
        if a["name"] == "cancel" || a["name"] == "refund" {
            assert_eq!(a["cases"], 2, "{a}");
            assert_eq!(a["required"], true);
        }
    }
    // 各ケースの中身にも出ている
    for c in v["cases"].as_array().unwrap() {
        if c["kind"] == "trace" {
            let names: Vec<&str> = c["actions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|a| a["name"].as_str())
                .collect();
            assert!(
                names.contains(&"cancel") && names.contains(&"refund"),
                "{names:?}"
            );
        }
    }
    // 指定しなければ表だけが付く（cover は出ない）
    let v = json_of(&["testgen", &order, "--count", "1", "--steps", "3", "--json"]);
    assert!(v["coverage"]["cover"].is_null(), "{v}");
    assert_eq!(v["coverage"]["actions"].as_array().unwrap().len(), 4);
}

#[test]
fn testgen_cover_unmet_is_a_warning() {
    // 2 状態（操作 1 回）では、pay のあとの ship を含められない
    let order = example("order.uso");
    let v = json_of(&[
        "testgen", &order, "--steps", "2", "--cover", "ship", "--json",
    ]);
    assert_eq!(v["status"], "unsat", "{v}");
    assert_eq!(v["coverage"]["unmet"], serde_json::json!(["ship"]));
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0381" && d["severity"] == "warning"),
        "{v}"
    );
}

#[test]
fn testgen_cover_prefers_the_covered_action_when_steps_are_ambiguous() {
    // `abort` の効果（rep' = pub）が、`save` の効果（pub' = rep）と同じ状態の移り変わりになる場面
    // （rep = pub）がある。ステップを最初に合う操作（save）に説明すると、abort を含むトレースがあるのに
    // 「--cover の操作を含むトレースを作れなかった」（E0381）と言っていた（ある事例の事例で見つけた。Round 43）
    let s = tmp(
        "ambig.uso",
        "some sig Url {}\nsome sig Day {}\none sig Repo { var rep: Day -> Url, var pub: Day -> Url }\n\
         init { no Repo.rep  no Repo.pub }\n\
         action write[d: Day, u: Url] { Repo.rep' = Repo.rep + d -> u }\n\
         action save { Repo.pub' = Repo.rep }\n\
         action abort { Repo.rep' = Repo.pub }\n\
         run {} for 2 Day, 2 Url, 3 steps\n",
    );
    let v = json_of(&[
        "testgen",
        &s,
        "--count",
        "2",
        "--steps",
        "3",
        "--rejects",
        "0",
        "--cover",
        "abort",
        "--json",
    ]);
    assert!(
        v["coverage"]["unmet"]
            .as_array()
            .is_none_or(|a| a.is_empty()),
        "{v}"
    );
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["code"] != "E0381"),
        "{v}"
    );
    for c in v["cases"].as_array().unwrap() {
        let names: Vec<&str> = c["actions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|a| a["name"].as_str())
            .collect();
        assert!(names.contains(&"abort"), "{names:?}");
    }
}

#[test]
fn cover_and_weight_reject_unknown_actions() {
    let order = example("order.uso");
    let (code, _, err) = run(&["testgen", &order, "--cover", "nope"]);
    assert_eq!(code, 64, "{err}");
    assert!(err.contains("E0380") && err.contains("あるのは"), "{err}");
    let (code, _, err) = run(&["simulate", &order, "--cover", "nope"]);
    assert_eq!(code, 64, "{err}");
    let (code, _, err) = run(&["simulate", &order, "--weight", "pay"]);
    assert_eq!(code, 64, "{err}");
    let (code, _, err) = run(&["simulate", &order, "--weight", "nope=2"]);
    assert_eq!(code, 64, "{err}");
    // 操作のない仕様
    let s = tmp("s.uso", "sig A {}\nrun {} for 2\n");
    let (code, _, err) = run(&["testgen", &s, "--cover", "x"]);
    assert_eq!(code, 64, "{err}");
}

// ---- simulate --cover / --weight ----

#[test]
fn simulate_reports_a_coverage_table_and_steers_to_cover() {
    let order = example("order.uso");
    let base = json_of(&["simulate", &order, "--runs", "30", "--steps", "8", "--json"]);
    let acts = base["result"]["stats"]["actions"].as_array().unwrap();
    assert_eq!(acts.len(), 4);
    assert!(acts.iter().all(|a| a["runs"].is_u64() && a["weight"] == 1));
    assert!(base["result"].get("coverage").is_none());
    let cov = json_of(&[
        "simulate", &order, "--runs", "30", "--steps", "8", "--cover", "refund", "--weight",
        "pay=0", "--json",
    ]);
    let r = &cov["result"];
    assert_eq!(r["coverage"]["cover"], serde_json::json!(["refund"]));
    assert!(
        r["coverage"]["runs_covering"].as_u64().unwrap() > 0,
        "{cov}"
    );
    let pay = r["stats"]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "pay")
        .unwrap();
    assert_eq!(pay["taken"], 0);
    assert_eq!(pay["weight"], 0);
}

#[test]
fn simulate_cover_keeps_only_covering_runs_as_cases() {
    let order = example("order.uso");
    let out = tmp("cases.json", "");
    let (code, o, e) = run(&[
        "simulate", &order, "--runs", "20", "--steps", "8", "--cover", "refund", "--cases", &out,
        "--plain",
    ]);
    assert_eq!(code, 0, "{o}{e}");
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let cases = doc["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    for c in cases.iter().filter(|c| c["kind"] == "trace") {
        assert!(
            c["actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["name"] == "refund"),
            "{c}"
        );
    }
}

#[test]
fn simulate_default_is_unchanged_without_cover_and_weight() {
    // 種が同じなら、`--cover`・`--weight` を付けない結果は、これまでと同じ（回数の列が決まっている）
    let order = example("order.uso");
    let a = json_of(&[
        "simulate", &order, "--runs", "10", "--steps", "6", "--seed", "7", "--json",
    ]);
    let b = json_of(&[
        "simulate", &order, "--runs", "10", "--steps", "6", "--seed", "7", "--json",
    ]);
    assert_eq!(a["result"]["stats"], b["result"]["stats"]);
}

// ---- --loop-state ----

#[test]
fn loop_state_adds_the_state_after_the_loop_back_step() {
    let order = example("order.uso");
    let v = json_of(&["run", &order, "--cmd", "0", "--loop-state", "--json"]);
    let t = &v["result"]["trace"];
    if t.is_null() {
        return;
    }
    let ls = &t["loop_state"];
    assert_eq!(ls["i"], t["states"].as_array().unwrap().len(), "{t}");
    assert_eq!(ls["action"], t["loop_action"]);
    assert!(ls["changes"].is_array());
    // 付けなければ出ない
    let v = json_of(&["run", &order, "--cmd", "0", "--json"]);
    assert!(v["result"]["trace"].get("loop_state").is_none());
}

#[test]
fn loop_state_changes_return_to_the_loop_target() {
    // 0 → 1（a）→ 2（b）→ 戻り先 1。最後の手 b の差分は「2 から 1 へ」の差分
    let spec = tmp(
        "loop.uso",
        "enum S { P, Q, R }\nsig T { var s: one S }\ninit { all t: T | t.s = P }\n\
         action a[t: T] { t.s = P  t.s' = Q }\naction b[t: T] { t.s = Q  t.s' = R }\n\
         action c[t: T] { t.s = R  t.s' = Q }\n\
         run { always (some t: T | t.s = P or t.s = Q or t.s = R) and eventually (some t: T | t.s = R) } for 1, 6 steps\n",
    );
    let v = json_of(&["run", &spec, "--loop-state", "--json"]);
    let t = &v["result"]["trace"];
    let to = t["loop_to"].as_u64().unwrap() as usize;
    let states = t["states"].as_array().unwrap();
    // 状態ごとの関係（状態 0 の全体に、差分を順に当てる）
    use std::collections::{BTreeMap, BTreeSet};
    type Rels = BTreeMap<String, BTreeSet<Vec<String>>>;
    let apply = |rels: &mut Rels, changes: &Value| {
        for c in changes.as_array().unwrap() {
            let e = rels
                .entry(c["relation"].as_str().unwrap().to_string())
                .or_default();
            for x in c["removed"].as_array().unwrap() {
                e.remove(
                    &x.as_array()
                        .unwrap()
                        .iter()
                        .map(|y| y.as_str().unwrap().to_string())
                        .collect::<Vec<_>>(),
                );
            }
            for x in c["added"].as_array().unwrap() {
                e.insert(
                    x.as_array()
                        .unwrap()
                        .iter()
                        .map(|y| y.as_str().unwrap().to_string())
                        .collect(),
                );
            }
        }
    };
    let mut cur: Rels = BTreeMap::new();
    for r in states[0]["relations"].as_array().unwrap() {
        cur.insert(
            r["name"].as_str().unwrap().to_string(),
            r["tuples"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    x.as_array()
                        .unwrap()
                        .iter()
                        .map(|y| y.as_str().unwrap().to_string())
                        .collect()
                })
                .collect(),
        );
    }
    let mut at: Vec<Rels> = vec![cur.clone()];
    for st in &states[1..] {
        apply(&mut cur, &st["changes"]);
        at.push(cur.clone());
    }
    let ls = &t["loop_state"];
    assert_eq!(ls["i"].as_u64().unwrap() as usize, states.len());
    assert!(ls["action"]["name"].is_string(), "{ls}");
    // 最後の状態に loop_state の差分を当てると、戻り先の状態になる
    let mut last = at.last().unwrap().clone();
    apply(&mut last, &ls["changes"]);
    assert_eq!(last, at[to], "{t}");
    // 差分が空でない例（最後の手で状態が変わる）になっていること
    assert_ne!(at.last().unwrap(), &at[to], "{t}");
}

#[test]
fn design_deps_example_with_good_and_bad_graphs() {
    let spec = example("design/deps.uso");
    let good = example("design/deps-good.json");
    let bad = example("design/deps-bad.json");
    let v = json_of(&["check", &spec, "--all", "--inst-from", &good, "--json"]);
    let rs = v["results"].as_array().unwrap();
    assert_eq!(rs.len(), 2);
    assert!(rs.iter().all(|r| r["status"] == "ok"), "{v}");
    let v = json_of(&["check", &spec, "--all", "--inst-from", &bad, "--json"]);
    let rs = v["results"].as_array().unwrap();
    assert!(rs.iter().all(|r| r["status"] == "violation"), "{v}");
    // 反例のインスタンスは、渡した名前（inst_name）を持つ
    let names: Vec<&str> = rs[0]["result"]["instance"]["atoms"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["inst_name"].as_str())
        .collect();
    assert_eq!(names, ["page", "usecase", "model", "store"]);
}

/// `exactly N` のように部分インスタンスと合わないコマンドには付けず、注意 E0377 を出す（ファイル全体は失敗にしない。Round 33）。
#[test]
fn inst_from_skips_commands_with_a_mismatched_scope() {
    let spec = tmp(
        "skip.uso",
        "sig A { f: set A }\nrun { some f } for exactly 3 A\nrun { some f } for 3\ncheck { no f } for 2 A\n",
    );
    let j = tmp("j.json", r#"{"sigs":{"A":["p","q"]}}"#);
    let (code, out, err) = run(&["run", &spec, "--all", "--inst-from", &j, "--plain"]);
    assert_eq!(code, 1, "最後の check は反例つき: {out}{err}");
    assert!(err.contains("E0377") || out.contains("E0377"), "{out}{err}");
    assert!(
        !err.contains("E0361") && !out.contains("E0361"),
        "{out}{err}"
    );
    let v = json_of(&["check", &spec, "--all", "--inst-from", &j, "--json"]);
    let rs = v["results"].as_array().unwrap();
    assert_eq!(rs.len(), 3, "{v}");
    // 合わない 1 件目（exactly 3 と p・q の 2 つが合わない）には付かず、残りは付く
    assert!(
        rs[0]["bounds"].get("inst").is_none_or(Value::is_null),
        "{v}"
    );
    assert_eq!(rs[1]["bounds"]["inst"]["name"], "inst_from_json", "{v}");
    let all = v.to_string();
    assert!(all.contains("E0377"), "{all}");
    // 明示した `inst` が合わないときは、これまでどおりエラー
    let spec2 = tmp(
        "keep2.uso",
        "sig A {}\ninst S { A = `a + `b }\nrun {} for 1 A, inst S\n",
    );
    let (code, out, err) = run(&["check", &spec2, "--all", "--inst-from", &j, "--plain"]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(out.contains("E0361"), "{out}{err}");
}

/// `inst` で名前をつけた原子は、CLI の表示（原子・関係・反例の証人）でも、その名前で出す。JSON の `label` は変えない（Round 33）。
#[test]
fn inst_names_are_shown_in_the_text_output() {
    let spec = tmp(
        "names.uso",
        "sig A { f: set A }\nassert N { no f }\ncheck N for 3\n",
    );
    let j = tmp(
        "names.json",
        r#"{"sigs":{"A":["p","q"]},"fields":{"f":[["p","q"]]}}"#,
    );
    let (_, out, err) = run(&["check", &spec, "--inst-from", &j, "--plain"]);
    assert!(out.contains("A  p q"), "{out}{err}");
    assert!(out.contains("f  p -> q"), "{out}{err}");
    // 名前と、解の原子の対応は、これまでどおり 1 行で出す
    assert!(out.contains("inst inst_from_json: p=A0, q=A1"), "{out}");
    // 結果 JSON の label は付け替えない
    let v = json_of(&["check", &spec, "--inst-from", &j, "--json"]);
    let atoms = v["result"]["instance"]["atoms"].as_array().unwrap();
    assert_eq!(atoms[0]["label"], "A0", "{v}");
    assert_eq!(atoms[0]["inst_name"], "p", "{v}");
    // inst のないコマンドは、これまでどおり
    let (_, out, _) = run(&["check", &spec, "--plain"]);
    assert!(out.contains("A0"), "{out}");
}

/// JSON の原子の数よりコマンドのスコープが小さいときは、スコープを原子の数まで広げ、`bounds.inst.widened` に出す。
/// `exactly` を書いたコマンドは広げない（E0377 で `inst` なしに調べる）。Round 35。
#[test]
fn inst_from_widens_a_smaller_scope() {
    let spec = tmp(
        "widen.uso",
        "sig A { f: set A }\ncheck { no f } for 2 A\nrun { some f } for 2\nrun { some f } for exactly 4 A\n",
    );
    let j = tmp(
        "widen.json",
        r#"{"sigs":{"A":["p","q","r"]},"fields":{"f":[["p","q"]]}}"#,
    );
    let v = json_of(&["check", &spec, "--all", "--inst-from", &j, "--json"]);
    let rs = v["results"].as_array().unwrap();
    assert_eq!(rs.len(), 3, "{v}");
    // `for 2 A` -> 3
    let b = &rs[0]["bounds"];
    assert_eq!(b["scopes"]["A"], 3, "{v}");
    assert_eq!(b["inst"]["widened"][0]["sig"], "A", "{v}");
    assert_eq!(b["inst"]["widened"][0]["from"], 2, "{v}");
    assert_eq!(b["inst"]["widened"][0]["to"], 3, "{v}");
    // `for 2`（数を書かない根の sig）は、もともと inst が勝つので、広げたことにはしない
    assert_eq!(rs[1]["bounds"]["scopes"]["A"], 3, "{v}");
    assert!(rs[1]["bounds"]["inst"]["widened"].is_null(), "{v}");
    // `exactly 4 A` は広げない
    assert!(
        rs[2]["bounds"].get("inst").is_none_or(Value::is_null),
        "{v}"
    );
    assert!(v.to_string().contains("E0377"), "{v}");
}

/// 2 通りの読み方を比べる見本（docs/guide/design-verification.md の 5 章）は、全部のテストが通る。Round 35。
#[test]
fn two_readings_example_passes() {
    let spec = example("design/two-readings.uso");
    let v = json_of(&["test", &spec, "--json"]);
    let rs = v["tests"].as_array().unwrap();
    assert_eq!(rs.len(), 5, "{v}");
    assert!(rs.iter().all(|r| r["outcome"] == "pass"), "{v}");
}

/// `--permute-labels N`: 見つけたインスタンスの原子の名前を同じ sig の中で並べ替えた版を、決定的な順に N 通りまで出す。Round 35。
#[test]
fn permute_labels_gives_deterministic_relabelings() {
    let spec = tmp(
        "perm.uso",
        "sig N {}\nsig C { n: one N }\nenum E { X, Y }\nrun { #C = 2 } for 3\n",
    );
    let v = json_of(&["run", &spec, "--permute-labels", "3", "--json"]);
    let ps = v["label_permutations"].as_array().unwrap();
    assert_eq!(ps.len(), 3, "{v}");
    let labels = |i: &Value| -> Vec<String> {
        i["atoms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["label"].as_str().unwrap().to_string())
            .collect()
    };
    let orig = labels(&v["result"]["instance"]);
    let ids = |i: &Value| -> Vec<String> {
        i["atoms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["id"].as_str().unwrap().to_string())
            .collect()
    };
    let mut seen = vec![orig.clone()];
    for (k, p) in ps.iter().enumerate() {
        assert_eq!(p["index"], k + 1);
        let l = labels(&p["instance"]);
        // id・関係は変えず、label だけが同じ sig の中で入れ替わる（enum の値は動かない）
        assert_eq!(ids(&p["instance"]), ids(&v["result"]["instance"]), "{v}");
        assert_eq!(
            p["instance"]["relations"],
            v["result"]["instance"]["relations"]
        );
        let mut a = l.clone();
        let mut b = orig.clone();
        a.sort();
        b.sort();
        assert_eq!(a, b, "{v}");
        assert!(!seen.contains(&l), "重複: {l:?}");
        seen.push(l);
    }
    // 決定的
    assert_eq!(
        v["label_permutations"],
        json_of(&["run", &spec, "--permute-labels", "3", "--json"])["label_permutations"]
    );
    // 付けなければ出ない・test には付けられない・値の誤り
    assert!(
        json_of(&["run", &spec, "--json"])
            .get("label_permutations")
            .is_none()
    );
    let (code, _, _) = run(&["run", &spec, "--permute-labels", "0"]);
    assert_eq!(code, 64);
    let (code, _, _) = run(&["test", &spec, "--permute-labels", "2"]);
    assert_eq!(code, 64);
}
