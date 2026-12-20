//! 部分インスタンス（`inst`。Round 26）の CLI。結果 JSON（`bounds.inst`・`atoms[].inst_name`）、`--next`
//! の解の数（同じ境界を `one sig` と `invariant` で書いた仕様との差分）、探索の操作、`test`、`lean`（E0614）、診断。

use std::process::Command;

use serde_json::Value;

fn spec(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-inst-{}", std::process::id()));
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

fn json(args: &[&str]) -> Vec<Value> {
    let (_, o, e) = run(args);
    let v: Value = serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o} {e}"));
    match v {
        Value::Array(a) => a,
        x => vec![x],
    }
}

fn fixture(name: &str) -> String {
    format!(
        "{}/../uso800-core/tests/inst_specs/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn result_json_names_the_inst_and_its_atoms() {
    let f = fixture("shop.uso");
    let r = &json(&["run", &f, "--cmd", "0", "--json"])[0].clone();
    assert_eq!(r["status"], "sat");
    let inst = &r["bounds"]["inst"];
    assert_eq!(inst["name"], "Two");
    assert_eq!(inst["atoms"], serde_json::json!(["o1", "o2", "i1", "i2"]));
    assert_eq!(inst["sigs"], serde_json::json!(["Order", "Item"]));
    assert_eq!(inst["fields"], serde_json::json!(["items", "next"]));
    // `Order = o1 + o2` なので、置き場はちょうど 2 つ（スコープは `for 4`）
    assert_eq!(r["bounds"]["scopes"]["Order"], 2);
    assert!(
        r["bounds"]["exact"]
            .as_array()
            .unwrap()
            .contains(&"Order".into())
    );
    // 解の原子に、inst の名前がつく
    let atoms = r["result"]["instance"]["atoms"].as_array().unwrap();
    let named: Vec<&str> = atoms
        .iter()
        .filter_map(|a| a["inst_name"].as_str())
        .collect();
    assert!(named.contains(&"o1") && named.contains(&"o2") && named.contains(&"i1"));
    // `items ni o1 -> i1`: o1 の items に i1 が入っている
    let label = |n: &str| atoms.iter().find(|a| a["inst_name"] == n).unwrap()["id"].clone();
    let items = r["result"]["instance"]["relations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "items")
        .unwrap();
    let tuples = items["tuples"].as_array().unwrap();
    assert!(tuples.contains(&serde_json::json!([label("o1"), label("i1")])));
    // inst のない結果には `inst` がない
    let (_, o, _) = run(&[
        "run",
        &spec("plain.uso", "sig A {}\nrun {} for 2\n"),
        "--json",
    ]);
    assert!(!o.contains("\"inst\""));
    // 文字の表示にも出る
    let (_, text, _) = run(&["run", &f, "--cmd", "0", "--plain"]);
    assert!(text.contains("inst Two"), "{text}");
}

#[test]
fn trace_results_also_name_inst_atoms() {
    let f = fixture("temporal.uso");
    let r = &json(&["run", &f, "--cmd", "0", "--json"])[0].clone();
    assert_eq!(r["status"], "sat");
    let atoms = r["result"]["trace"]["static"]["atoms"].as_array().unwrap();
    assert!(atoms.iter().any(|a| a["inst_name"] == "j1"));
    assert!(atoms.iter().any(|a| a["inst_name"] == "j2"));
}

/// `--next` で数える解の数が、同じ境界を `one sig`・`invariant` で書いた仕様（対称性の除去なし）と同じ。
#[test]
fn next_counts_match_the_fact_version() {
    let inst_src = "option symmetry = off
sig Item {}
sig Order { items: set Item, next: lone Order }
invariant NoSelfNext { all o: Order | o.next != o }
inst Two {
  Order = `o1 + `o2
  Item = `i1 + `i2
  items ni `o1 -> `i1
  next in `o1 -> `o2
}
run { some next } for 4, inst Two
";
    let oracle_src = "option symmetry = off
sig Item {}
sig Order { items: set Item, next: lone Order }
invariant NoSelfNext { all o: Order | o.next != o }
one sig XO1, XO2 extends Order {}
one sig XI1, XI2 extends Item {}
invariant { Order = XO1 + XO2
  Item = XI1 + XI2
  XO1 -> XI1 in items
  next in XO1 -> XO2 }
run { some next } for 2 Order, 2 Item
";
    let count = |src: &str| {
        let f = spec("n.uso", src);
        let rs = json(&["run", &f, "--cmd", "0", "--next", "5000", "--json"]);
        rs.iter().filter(|r| r["status"] == "sat").count()
    };
    let (a, b) = (count(inst_src), count(oracle_src));
    assert!(a > 3, "{a}");
    assert_eq!(a, b);
}

#[test]
fn explore_works_on_the_bounded_problem() {
    let f = fixture("temporal.uso");
    let rs = json(&[
        "run", &f, "--cmd", "0", "--json", "--fork", "1", "--next", "3",
    ]);
    assert!(!rs.is_empty());
    for r in &rs {
        assert_eq!(r["explore"]["op"], "fork");
        assert_eq!(r["status"], "sat");
        assert_eq!(r["bounds"]["inst"]["name"], "Pair");
        // 境界は状態 0 の `j1.st = Idle`
        let st0 = &r["result"]["trace"]["states"][0];
        assert!(st0.to_string().contains("Idle"), "{st0}");
    }
    let rs = json(&[
        "run", &f, "--cmd", "0", "--json", "--new", "init", "--next", "2",
    ]);
    assert!(!rs.is_empty());
    assert!(rs.iter().all(|r| r["bounds"]["inst"]["name"] == "Pair"));
}

#[test]
fn unbounded_flag_leaves_inst_commands_bounded() {
    // `--unbounded` は使える `check` だけに効く。`inst` つきは、書いたとおりの有界の検査のまま
    let f = fixture("temporal.uso");
    let r = &json(&["check", &f, "--cmd", "1", "--unbounded", "--json"])[0].clone();
    assert_eq!(r["status"], "violation");
    assert!(r["bounds"].get("steps_unbounded").is_none(), "{r}");
    assert_eq!(r["bounds"]["steps"], 8);
}

#[test]
fn test_expect_accepts_inst_in_the_scope() {
    let src = "sig Item {}
sig Order { items: set Item }
inst Two { Order = `o1 + `o2\n Item = `i1\n items = `o1 -> `i1 }
test expect {
  a: { some o: Order | no o.items } for 3, inst Two is sat
  b: { all o: Order | some o.items } for 3, inst Two is unsat
  c: { #Order = 2 } for 5, inst Two is theorem
}
";
    let f = spec("t.uso", src);
    let (code, out, err) = run(&["test", &f, "--plain"]);
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn lean_export_drops_inst_commands_with_a_warning() {
    let f = fixture("shop.uso");
    let (code, out, err) = run(&["lean", &f, "--plain"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(err.contains("E0614"), "{err}");
    // 書き出した Lean には、inst つきのコマンドの結果がない（コマンドなし）
    assert!(!out.contains("cex_") && !out.contains("theorem"), "{out}");
    let src = "sig A {}\nrun {} for 2\ninst S { A ni `a }\nrun {} for 3, inst S\n";
    let f = spec("l.uso", src);
    let (code, out, err) = run(&["lean", &f, "--plain"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(err.contains("E0614"));
    // inst のないコマンドは書き出す（警告は 1 件だけ）
    assert_eq!(err.matches("E0614").count(), 1, "{err}");
}

#[test]
fn diagnostics_have_codes_and_fixes() {
    let cases = [
        (
            "sig A {}\ninst S { A = `a + `b }\nrun {} for 1 A, inst S\n",
            "E0361",
        ),
        (
            "abstract sig P {}\nsig U extends P {}\nsig G extends P {}\ninst S { U ni `a\n G ni `a }\nrun {} for inst S\n",
            "E0362",
        ),
        (
            "sig A {}\ninst S { A = `a\n A in `a }\nrun {} for inst S\n",
            "E0360",
        ),
        (
            "var sig A {}\ninst S { A = `a }\nrun {} for inst S\n",
            "E0363",
        ),
        (
            "sig A { var f: set A }\nassert P { always f in f }\ninst S { A ni `a }\ncheck inductive P for 2, inst S\n",
            "E0364",
        ),
        (
            "sig A {}\ninst Small { A ni `a }\nrun {} for inst Smal\n",
            "E0303",
        ),
    ];
    for (src, code) in cases {
        let f = spec("d.uso", src);
        let (exit, out, err) = run(&["check", &f, "--all", "--plain"]);
        assert_eq!(exit, 2, "{code}: {out}{err}");
        assert!(out.contains(code), "{code}: {out}{err}");
    }
    // JSON の診断に日本語・英語の両方と位置がある
    let f = spec(
        "d.uso",
        "sig A {}\ninst S { A = `a + `b }\nrun {} for 1 A, inst S\n",
    );
    let (_, out, _) = run(&["check", &f, "--all", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    let d = &v["diagnostics"][0];
    assert_eq!(d["code"], "E0361", "{v}");
    assert!(d["message"].as_str().unwrap().contains("スコープ"));
    assert!(d["message_en"].as_str().unwrap().contains("scope"));
}
