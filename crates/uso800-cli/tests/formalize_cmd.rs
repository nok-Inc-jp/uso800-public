//! `uso800 formalize compare|draft|import` の結合テスト（docs/spec/formalize.md）。

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_uso800"))
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uso800-fz-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(args: &[&str]) -> (i32, String, String) {
    let o = bin().args(args).output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn compare_the_lend_readings() {
    let f = example("formalize/lend-readings.uso");
    let (code, out, _) = run(&[
        "formalize",
        "compare",
        &f,
        "Eventually",
        "NextStep",
        "EventuallyAll",
        "--for",
        "2 but 5 steps",
        "--json",
    ]);
    assert_eq!(code, 0, "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["scope"], "2 but 5 steps");
    assert_eq!(v["groups"].as_array().unwrap().len(), 3, "{v}");
    // 例ごとの真偽: Eventually だけが真の例（本が 1 冊ずつ返るが、全部が同時に返る瞬間はない）がある
    let ws = v["witnesses"].as_array().unwrap();
    assert!(
        ws.iter()
            .any(|w| w["accepted_by"] == serde_json::json!(["Eventually"])),
        "{v}"
    );
    // 結果 JSON は dot に渡せる
    let w0 = serde_json::to_string(&ws[0]["result"]).unwrap();
    let mut dot = bin()
        .args(["dot", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    dot.stdin.take().unwrap().write_all(w0.as_bytes()).unwrap();
    let o = dot.wait_with_output().unwrap();
    assert!(o.status.success());
    assert!(String::from_utf8_lossy(&o.stdout).contains("digraph"));
    // 文字の表示（--plain）
    let (code, out, _) = run(&[
        "formalize",
        "compare",
        &f,
        "Eventually",
        "--formula",
        "always all b: Book | some b.holder implies eventually no b.holder",
        "--plain",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("OK: 候補はスコープの中ではすべて同じ意味です"),
        "{out}"
    );
}

#[test]
fn compare_errors_and_usage() {
    let f = example("formalize/lend-readings.uso");
    let (code, out, _) = run(&["formalize", "compare", &f, "Nope", "NextStep"]);
    assert_eq!(code, 1);
    assert!(out.contains("E1201"), "{out}");
    let (code, out, _) = run(&["formalize", "compare", &f, "borrow", "NextStep"]);
    assert_eq!(code, 1);
    assert!(out.contains("E1202"), "{out}");
    let (code, out, _) = run(&["formalize", "compare", &f, "NextStep"]);
    assert_eq!(code, 1);
    assert!(out.contains("E1203"), "{out}");
    let (code, out, _) = run(&[
        "formalize",
        "compare",
        &f,
        "NextStep",
        "--formula",
        "no Shelf",
    ]);
    assert_eq!(code, 1);
    assert!(out.contains("E1204"), "{out}");
    // 仕様の誤り
    let d = tmp("bad");
    let bad = d.join("bad.uso");
    std::fs::write(&bad, "sig {").unwrap();
    let (code, _, _) = run(&["formalize", "compare", bad.to_str().unwrap(), "A", "B"]);
    assert_eq!(code, 2);
    // 使い方の誤り
    assert_eq!(run(&["formalize"]).0, 64);
    assert_eq!(run(&["formalize", "nope"]).0, 64);
    assert_eq!(run(&["formalize", "compare", &f, "--bogus"]).0, 64);
    assert_eq!(run(&["formalize", "compare", &f, "--for"]).0, 64);
    assert_eq!(run(&["formalize", "compare"]).0, 64);
    let (code, out, _) = run(&["formalize", "compare", "--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("uso800 formalize compare"));
}

#[test]
fn draft_from_the_requirements_table() {
    // 隣の仕様がある見本: 名前は全部そろっている
    let req = example("requirements/lend.requirements.md");
    let (code, out, _) = run(&["formalize", "draft", &req, "--json"]);
    assert_eq!(code, 0, "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["items"], serde_json::json!([]), "{v}");
    assert!(v["spec"].as_str().unwrap().ends_with("lend.uso"));
    // 仕様のない要件ファイル: 全部の下書きを作り、--out に書く
    let d = tmp("draft");
    let r = d.join("new.requirements.md");
    std::fs::copy(&req, &r).unwrap();
    let out_file = d.join("new.uso");
    let (code, out, err) = run(&[
        "formalize",
        "draft",
        r.to_str().unwrap(),
        "--out",
        out_file.to_str().unwrap(),
        "--plain",
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(out.is_empty(), "{out}");
    assert!(err.contains("を ") && err.contains("に書きました"), "{err}");
    let text = std::fs::read_to_string(&out_file).unwrap();
    assert!(text.contains("assert OneHolder"), "{text}");
    assert!(text.contains("fair action giveBack"), "{text}");
    // 下書きに sig を足せば、そのまま読める。assert は書くまで反例が出る
    let full = format!("sig Book {{}}\nsig Member {{}}\n{text}");
    std::fs::write(&out_file, &full).unwrap();
    let (code, out, _) = run(&[
        "check",
        out_file.to_str().unwrap(),
        "--cmd",
        "OneHolder",
        "--plain",
    ]);
    assert_eq!(code, 1, "{out}");
    // 隣に仕様ができたので、もう足すものはない
    let (code, out, err) = run(&["formalize", "draft", r.to_str().unwrap(), "--plain"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.is_empty(), "{out}");
    assert!(err.contains("OK: 足す宣言はありません"), "{err}");
    // あるファイルは上書きしない（隣に仕様のない要件ファイルで）
    let r2 = d.join("other.requirements.md");
    std::fs::copy(&req, &r2).unwrap();
    let (code, _, err) = run(&[
        "formalize",
        "draft",
        r2.to_str().unwrap(),
        "--out",
        out_file.to_str().unwrap(),
    ]);
    assert_eq!(code, 64);
    assert!(err.contains("上書きしません"), "{err}");
    // 表が読めない
    let bad = d.join("bad.requirements.md");
    std::fs::write(&bad, "# なし\n").unwrap();
    let (code, _, err) = run(&["formalize", "draft", bad.to_str().unwrap()]);
    assert_eq!(code, 2);
    assert!(err.contains("E1001"), "{err}");
}

#[test]
fn import_sql_and_openapi() {
    for (f, want) in [
        ("formalize/library.sql", "reservations: set Book"),
        ("formalize/library.openapi.json", "reservedBy: set Member"),
    ] {
        let (code, out, _) = run(&["formalize", "import", &example(f), "--json"]);
        assert_eq!(code, 0, "{out}");
        let v: Value = serde_json::from_str(&out).unwrap();
        let text = v["text"].as_str().unwrap();
        assert!(text.contains(want), "{text}");
        // 下書きは parse を通る
        let d = tmp("imp");
        let p = d.join("x.uso");
        std::fs::write(&p, text).unwrap();
        let (code, out, _) = run(&["parse", p.to_str().unwrap(), "--plain"]);
        assert_eq!(code, 0, "{out}");
    }
    // 形式を決められない・形式の誤り・読めない入力
    let d = tmp("imp-bad");
    let x = d.join("x.txt");
    std::fs::write(&x, "CREATE TABLE a (id INT);").unwrap();
    assert_eq!(run(&["formalize", "import", x.to_str().unwrap()]).0, 64);
    assert_eq!(
        run(&[
            "formalize",
            "import",
            x.to_str().unwrap(),
            "--format",
            "yaml"
        ])
        .0,
        64
    );
    let (code, out, _) = run(&[
        "formalize",
        "import",
        x.to_str().unwrap(),
        "--format=sql",
        "--plain",
    ]);
    assert_eq!(code, 0, "{out}");
    let j = d.join("x.json");
    std::fs::write(&j, "{").unwrap();
    let (code, out, err) = run(&["formalize", "import", j.to_str().unwrap()]);
    assert_eq!(code, 1);
    assert!(out.is_empty(), "{out}");
    assert!(err.contains("E1210"), "{err}");
}

#[test]
fn stdout_is_the_spec_itself() {
    // `uso800 formalize import X > X.uso`・`draft … > X.uso` で、そのまま読める仕様になる
    // （注意・結果の一言は標準エラー。注意のある入力で確かめる）
    let d = tmp("stdout");
    let sql = d.join("p.sql");
    std::fs::write(
        &sql,
        "CREATE TABLE pay (id INT PRIMARY KEY, amount INT) PARTITION BY RANGE (id);
         CREATE TABLE pay_1 PARTITION OF pay FOR VALUES FROM (0) TO (9);
         CREATE TABLE who (id INT PRIMARY KEY);
         ALTER TABLE ONLY pay ADD COLUMN who_id INT NOT NULL;
         ALTER TABLE ONLY pay_1 ADD CONSTRAINT f FOREIGN KEY (who_id) REFERENCES who(id);
",
    )
    .unwrap();
    let (code, out, err) = run(&["formalize", "import", sql.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("E1211") && err.contains("sig 2 個"), "{err}");
    assert!(out.contains("who: one Who"), "{out}");
    let p = d.join("p.uso");
    std::fs::write(&p, &out).unwrap();
    let (code, o, _) = run(&["parse", p.to_str().unwrap(), "--plain"]);
    assert_eq!(code, 0, "{o}\n{out}");
    let req = example("requirements/lend.requirements.md");
    let r = d.join("lend.requirements.md");
    std::fs::copy(&req, &r).unwrap();
    let (code, out, err) = run(&["formalize", "draft", r.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    let full = d.join("lend.uso");
    std::fs::write(&full, format!("sig Book {{}}\nsig Member {{}}\n{out}")).unwrap();
    let (code, o, _) = run(&["parse", full.to_str().unwrap(), "--plain"]);
    assert_eq!(code, 0, "{o}\n{out}");
}

#[test]
fn compare_other_examples() {
    // 注文: assert（ShippedIsFinal）と式。仕様で成り立つ表明どうしなので、同じ意味で、どちらもどの例でも真（E1205）
    let (code, out, _) = run(&[
        "formalize",
        "compare",
        &example("order.uso"),
        "ShippedIsFinal",
        "--formula",
        "always all o: Order | o.status = Shipped implies after o.status = Shipped",
        "--for",
        "2 Order, 1 Item, 6 steps",
        "--json",
    ]);
    assert_eq!(code, 0, "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["pairs"][0]["relation"], "same_in_scope", "{v}");
    assert_eq!(v["candidates"][0]["origin"], "assert");
    assert_eq!(v["candidates"][0]["vacuity"], "always_true_in_scope");
    // 権限: 構造だけの仕様。assert と、量化子の順を変えて条件を落とした式は分かれる
    let (code, out, _) = run(&[
        "formalize",
        "compare",
        &example("perm.uso"),
        "StaffCannotReadSecret",
        "--formula",
        "all u: Staff, d: Doc | not canRead[u, d]",
        "--for",
        "4, 3 bits",
        "--json",
    ]);
    assert_eq!(code, 0, "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["pairs"][0]["relation"], "b_stronger", "{v}");
    let w = &v["witnesses"][0];
    assert_eq!(
        w["accepted_by"],
        serde_json::json!(["StaffCannotReadSecret"])
    );
    assert!(w["result"]["result"]["instance"].is_object(), "{w}");
}

#[test]
fn compare_timeout() {
    let f = example("formalize/lend-readings.uso");
    let (code, out, _) = run(&[
        "formalize",
        "compare",
        &f,
        "Eventually",
        "NextStep",
        "--timeout",
        "0.000001",
        "--json",
    ]);
    // 打ち切っても、比べられた所までは正しいので終了コードは 0
    assert_eq!(code, 0, "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["timed_out"], true);
    assert_eq!(v["pairs"][0]["relation"], "unknown");
    assert!(
        v["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["code"] == "E1207")
    );
    for bad in ["-1", "0", "abc"] {
        assert_eq!(
            run(&[
                "formalize",
                "compare",
                &f,
                "Eventually",
                "NextStep",
                "--timeout",
                bad
            ])
            .0,
            64,
            "{bad}"
        );
    }
}

#[test]
fn draft_order_example() {
    // 見本の要件と仕様: 名前は全部そろっていて、足すものはない
    let req = example("order.requirements.md");
    let (code, out, _) = run(&["formalize", "draft", &req, &example("order.uso"), "--json"]);
    assert_eq!(code, 0, "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["items"], serde_json::json!([]), "{v}");
    // sig だけを先に書いた仕様（import の流れ）: sig の名前は作らず、残りの骨組みを足す
    let d = tmp("draft-order");
    let r = d.join("o.requirements.md");
    std::fs::copy(&req, &r).unwrap();
    let sigs = "enum Status { Unpaid, Paid, Shipped, Cancelled }\nsig Item {}\nsig Order { items: some Item, var status: one Status }\n";
    let p = d.join("o.uso");
    std::fs::write(&p, sigs).unwrap();
    let (code, out, _) = run(&["formalize", "draft", r.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0, "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    let existing: Vec<&str> = v["existing"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert!(
        existing.contains(&"Status") && existing.contains(&"Order"),
        "{v}"
    );
    let text = v["text"].as_str().unwrap();
    for want in [
        "action pay",
        "action ship",
        "assert ShippedIsFinal",
        "init {",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    // 足したあとも読める
    std::fs::write(&p, format!("{sigs}{text}")).unwrap();
    let (code, out, _) = run(&["parse", p.to_str().unwrap(), "--plain"]);
    assert_eq!(code, 0, "{out}");
}
