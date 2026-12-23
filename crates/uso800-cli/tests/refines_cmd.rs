//! 設計の詳細化（`refines`・`check refinement`。Round 29）の CLI。
//!
//! 見本（`examples/design/order-2phase.uso`）は反例なし。わざと誤った版（GRD・SIM・INIT・INV・EN が破れる版）では、
//! 責務の名前と、具象・抽象の操作の対、写した抽象の状態が結果 JSON の `refinement` に出る。

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

fn example() -> String {
    format!(
        "{}/../../examples/design/order-2phase.uso",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn abstract_spec() -> String {
    std::fs::read_to_string(format!(
        "{}/../../examples/design/order.uso",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// 抽象の仕様（`order.uso`）と並べた一時フォルダに、具象の仕様 `text` を書く。
fn spec(name: &str, text: &str) -> String {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir: PathBuf =
        std::env::temp_dir().join(format!("uso800-refines-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("order.uso"), abstract_spec()).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn base() -> String {
    std::fs::read_to_string(example()).unwrap()
}

/// 見本の `from` を `to` に置き換えた版（置き換えが効かなければテストの誤り）。
fn variant(from: &str, to: &str) -> String {
    let b = base();
    assert!(b.contains(from), "見本に「{from}」がありません");
    spec("main.uso", &b.replace(from, to))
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

/// 責務 1 つ（`--cmd` で名前を指す）の結果。
fn one(file: &str, cmd: &str) -> Value {
    let r = json(&["check", file, "--cmd", cmd, "--json"]);
    assert_eq!(r.len(), 1, "{r:?}");
    r[0].clone()
}

#[test]
fn the_example_has_no_counterexample_for_every_obligation() {
    let rs = json(&["check", &example(), "--json"]);
    // INIT・INV（写像 2 つ）・GRD/SIM（auth・ship・void・cancel・refund）・SIM（capture はスタッター）・EN
    assert_eq!(rs.len(), 15, "{}", rs.len());
    let mut kinds = std::collections::BTreeSet::new();
    for r in &rs {
        assert_eq!(r["status"], "ok", "{r}");
        let rf = &r["refinement"];
        kinds.insert(rf["obligation"].as_str().unwrap().to_string());
        // どこまで調べたか（スコープと steps）が出る
        assert_eq!(r["bounds"]["scopes"]["Order"], 2, "{r}");
        assert_eq!(r["bounds"]["steps"], 8, "{r}");
        // 反例がないので、写した状態は出ない
        assert!(rf.get("abstract_before").is_none(), "{r}");
    }
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        ["EN", "GRD", "INIT", "INV", "SIM"]
    );
    // 操作の対
    let capture = rs
        .iter()
        .find(|r| r["command"]["name"] == "refine/SIM/capture@stutter")
        .unwrap();
    assert_eq!(capture["refinement"]["stutter"], true);
    assert_eq!(capture["refinement"]["concrete_action"], "capture");
    assert!(capture["refinement"].get("abstract_action").is_none());
    let ship = rs
        .iter()
        .find(|r| r["command"]["name"] == "refine/GRD/ship@A.ship")
        .unwrap();
    assert_eq!(ship["refinement"]["abstract_action"], "A/ship");
}

#[test]
fn grd_breaks_when_the_concrete_guard_is_too_loose() {
    let f = variant(
        "action ship[o: Order]    { o.cs = CCaptured ",
        "action ship[o: Order]    { o.cs in CUnpaid + CCaptured ",
    );
    let r = one(&f, "refine/GRD/ship@A.ship");
    assert_eq!(r["status"], "violation", "{r}");
    let rf = &r["refinement"];
    assert_eq!(rf["obligation"], "GRD");
    assert_eq!(rf["concrete_action"], "ship");
    assert_eq!(rf["abstract_action"], "A/ship");
    assert_eq!(rf["at_state"], 0);
    // 写した前の抽象の状態: 注文は未払い（A/Unpaid）。次は出荷済み
    let status = |side: &str| {
        rf[side]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["name"] == "status")
            .unwrap()["tuples"][0][1]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(status("abstract_before").ends_with("A/Unpaid"), "{rf}");
    assert!(status("abstract_after").ends_with("A/Shipped"), "{rf}");
    assert!(rf["args"]["o"].is_array());
    // ほかの責務は、この誤りでは破れない（SIM は、ガードを満たす 1 歩だけを見る）
    let r = one(&f, "refine/SIM/ship@A.ship");
    assert_eq!(
        r["status"], "violation",
        "未払いから出荷済みになる 1 歩は、SIM も破る: {r}"
    );
}

#[test]
fn sim_breaks_on_a_wrong_effect() {
    // 承認だけの取り消しが、何も変えない（抽象の cancel は Cancelled にする）
    let f = variant(
        "action void[o: Order]    { o.cs = CAuthorized  o.cs' = CVoided }",
        "action void[o: Order]    { o.cs = CAuthorized  o.cs' = CAuthorized }",
    );
    let r = one(&f, "refine/SIM/void@A.cancel");
    assert_eq!(r["status"], "violation", "{r}");
    assert_eq!(r["refinement"]["obligation"], "SIM");
    assert_eq!(r["refinement"]["concrete_action"], "void");
    assert_eq!(r["refinement"]["abstract_action"], "A/cancel");
    // ガードは守っている
    assert_eq!(one(&f, "refine/GRD/void@A.cancel")["status"], "ok");
    // 人が読む表示にも、責務の名前と操作の対が出る
    let (code, out, _) = run(&["check", &f, "--cmd", "refine/SIM/void@A.cancel", "--plain"]);
    assert_eq!(code, 1);
    assert!(out.contains("SIM void → A/cancel"), "{out}");
    assert!(
        out.contains("# check refinement SIM void → A/cancel"),
        "{out}"
    );
    assert!(out.contains("8 steps"), "{out}");
}

#[test]
fn sim_breaks_when_an_untouched_abstract_value_changes() {
    // 出荷が、返金の印も付ける（抽象の ship は refunded に触れない＝フレーム）
    let f = variant(
        "action ship[o: Order]    { o.cs = CCaptured    o.cs' = CShipped }",
        "action ship[o: Order]    { o.cs = CCaptured    o.cs' = CShipped  o.cref' = o }",
    );
    let r = one(&f, "refine/SIM/ship@A.ship");
    assert_eq!(r["status"], "violation", "{r}");
    assert_eq!(r["refinement"]["obligation"], "SIM");
    let refunded = r["refinement"]["abstract_after"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "refunded")
        .unwrap();
    assert_eq!(
        refunded["tuples"].as_array().unwrap().len(),
        1,
        "{refunded}"
    );
}

#[test]
fn sim_breaks_when_a_stuttering_action_changes_the_abstract_state() {
    let f = variant(
        "action capture[o: Order] { o.cs = CAuthorized  o.cs' = CCaptured }",
        "action capture[o: Order] { o.cs = CAuthorized  o.cs' = CCaptured  o.cref' = o }",
    );
    let r = one(&f, "refine/SIM/capture@stutter");
    assert_eq!(r["status"], "violation", "{r}");
    assert_eq!(r["refinement"]["obligation"], "SIM");
    assert_eq!(r["refinement"]["stutter"], true);
}

#[test]
fn en_breaks_when_the_concrete_cannot_move_but_the_abstract_can() {
    // 出荷の操作をなくすと、確定済み（抽象では支払い済み＝出荷できる）の注文で、具象は何もできない
    let b = base()
        .replace("  action ship[o]    simulates A.ship[o]\n", "")
        .replace(
            "action ship[o: Order]    { o.cs = CCaptured    o.cs' = CShipped }\n",
            "",
        );
    let f = spec("main.uso", &b);
    let r = one(&f, "refine/EN");
    assert_eq!(r["status"], "violation", "{r}");
    assert_eq!(r["refinement"]["obligation"], "EN");
    assert!(r["refinement"]["abstract_before"].is_array());
    // 抽象の ship は、どの具象の操作にも対応していない（警告）
    assert!(
        r["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0445"),
        "{r}"
    );
}

#[test]
fn init_breaks_when_the_initial_state_maps_to_a_non_initial_abstract_state() {
    let f = variant(
        "init { all o: Order | o.cs = CUnpaid and no o.cref }",
        "init { all o: Order | o.cs = CAuthorized and no o.cref }",
    );
    let r = one(&f, "refine/INIT");
    assert_eq!(r["status"], "violation", "{r}");
    assert_eq!(r["refinement"]["obligation"], "INIT");
    assert_eq!(r["refinement"]["at_state"], 0);
}

#[test]
fn inv_breaks_when_a_map_value_has_the_wrong_multiplicity() {
    // 抽象の `status` は `one`。写した値が 2 つになる注文がある
    let f = variant(
        "map Order.status[o]   = absStatus[o.cs]",
        "map Order.status[o]   = absStatus[o.cs] + A/Cancelled",
    );
    let r = one(&f, "refine/INV/Order.status");
    assert_eq!(r["status"], "violation", "{r}");
    assert_eq!(r["refinement"]["obligation"], "INV");
    assert_eq!(r["refinement"]["abstract_invariant"], "Order.status");
}

#[test]
fn plain_output_for_a_passing_obligation_names_the_obligation_and_scope() {
    let (code, out, _) = run(&["check", &example(), "--cmd", "refine/EN", "--plain"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("# check refinement EN"), "{out}");
    assert!(out.contains("反例なし"), "{out}");
    assert!(out.contains("8 steps"), "{out}");
}

fn diag_codes(file: &str) -> Vec<String> {
    let (_, o, _) = run(&["parse", file, "--json"]);
    let v: Value = serde_json::from_str(&o).unwrap();
    v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_concrete_action_without_simulates_or_stutters_is_an_error() {
    let f = variant("  action refund[o]  simulates A.refund[o]\n", "");
    assert_eq!(diag_codes(&f), ["E0442"]);
}

#[test]
fn an_abstract_var_field_without_a_map_is_an_error() {
    let f = variant("  map Order.refunded[o] = o.cref\n", "");
    assert_eq!(diag_codes(&f), ["E0441"]);
}

#[test]
fn an_unknown_abstract_action_and_a_wrong_argument_count_are_errors() {
    let f = variant("simulates A.pay[o]", "simulates A.pay2[o]");
    assert_eq!(diag_codes(&f), ["E0442"]);
    let f = variant("simulates A.pay[o]", "simulates A.pay[o, o]");
    assert_eq!(diag_codes(&f), ["E0442"]);
}

#[test]
fn a_missing_abstract_file_is_e0801_and_a_dotdot_path_is_e0810() {
    let f = variant("refines \"order.uso\"", "refines \"nope.uso\"");
    assert_eq!(diag_codes(&f), ["E0801"]);
    let f = variant("refines \"order.uso\"", "refines \"../order.uso\"");
    assert_eq!(diag_codes(&f), ["E0810"]);
}

#[test]
fn an_abstract_spec_with_a_type_error_is_reported_at_the_refines() {
    let f = spec("main.uso", &base());
    let dir = std::path::Path::new(&f).parent().unwrap();
    std::fs::write(dir.join("order.uso"), "sig A { var x: one Nope }\n").unwrap();
    assert_eq!(diag_codes(&f), ["E0440"]);
}

#[test]
fn unbounded_inductive_and_minimize_are_refused() {
    let f = variant(
        "check refinement for 2 Order, 2 Item, 8 steps",
        "check refinement for 2 Order, unbounded steps",
    );
    assert_eq!(diag_codes(&f), ["E0443"]);
    let f = variant(
        "check refinement for 2 Order, 2 Item, 8 steps",
        "check inductive refinement for 2 Order",
    );
    assert_eq!(diag_codes(&f), ["E0443"]);
    let f = variant(
        "check refinement for 2 Order, 2 Item, 8 steps",
        "check refinement for 2 Order, 4 steps minimize atoms",
    );
    assert_eq!(diag_codes(&f), ["E0443"]);
}

#[test]
fn lean_export_is_out_of_scope_for_refines() {
    let (code, out, err) = run(&["lean", &example()]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(
        out.contains("E0603") && out.contains("refines"),
        "{out}{err}"
    );
}

#[test]
fn a_spec_with_a_refines_but_no_check_is_still_type_checked() {
    let f = variant(
        "check refinement for 2 Order, 2 Item, 8 steps",
        "check ShippedIsFinalAtLeast\n",
    );
    // `ShippedIsFinalAtLeast` という表明がないので、型検査の誤りになる（`refines` の展開は通る）
    assert_eq!(diag_codes(&f), ["E0303"]);
}

/// 抽象の仕様 `abs` と、具象の仕様 `main`（見本を置き換えたもの）を、同じ一時フォルダに書く。
fn spec_with_abstract(abs: &str, main: &str) -> String {
    let f = spec("main.uso", main);
    let dir = std::path::Path::new(&f).parent().unwrap();
    std::fs::write(dir.join("order.uso"), abs).unwrap();
    f
}

#[test]
fn an_abstract_invariant_is_checked_against_the_mapped_state() {
    let abs = format!(
        "{}\ninvariant RefundOnlyWhenCancelled {{ all o: Order | some o.refunded implies o.status = Cancelled }}\n",
        abstract_spec()
    );
    // 見本は、返金できるのは取り消し済み（CCancelled・CVoided）だけ。破れない
    let f = spec_with_abstract(&abs, &base());
    let r = one(&f, "refine/INV/RefundOnlyWhenCancelled");
    assert_eq!(r["status"], "ok", "{r}");
    assert_eq!(r["refinement"]["obligation"], "INV");
    // 返金の条件に、確定済みも入れると、返金済みなのに取り消し済みでない状態に入る
    let bad = base().replace(
        "o.cs in CCancelled + CVoided\n",
        "o.cs in CCancelled + CVoided + CCaptured\n",
    );
    assert_ne!(bad, base());
    let f = spec_with_abstract(&abs, &bad);
    let r = one(&f, "refine/INV/RefundOnlyWhenCancelled");
    assert_eq!(r["status"], "violation", "{r}");
    assert_eq!(
        r["refinement"]["abstract_invariant"],
        "RefundOnlyWhenCancelled"
    );
    assert_eq!(r["refinement"]["obligation"], "INV");
    // 抽象の状態に、返金済みの注文が写っている
    let refunded = r["refinement"]["abstract_before"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "refunded")
        .unwrap();
    assert_eq!(
        refunded["tuples"].as_array().unwrap().len(),
        1,
        "{refunded}"
    );
}

#[test]
fn an_occurrence_in_an_abstract_invariant_is_refused() {
    let abs = format!(
        "{}\ninvariant PaidFirst {{ always (all o: Order | ship[o] implies once pay[o]) }}\n",
        abstract_spec()
    );
    let f = spec_with_abstract(&abs, &base());
    let codes = diag_codes(&f);
    assert!(
        !codes.is_empty() && codes.iter().all(|c| c == "E0444"),
        "{codes:?}"
    );
}

#[test]
fn an_abstract_var_sig_is_refused() {
    let abs = "var sig Order { var status: lone Order }\naction a[o: Order] { o.status' = o }\n";
    let f = spec_with_abstract(abs, &base());
    assert!(
        diag_codes(&f).contains(&"E0444".to_string()),
        "{:?}",
        diag_codes(&f)
    );
}

#[test]
fn set_valued_and_bare_field_uses_in_abstract_expressions_are_mapped_too() {
    // `Order.status`（持ち主が集合）・裸の `refunded`（関係全体）を含む式
    let abs = format!(
        "{}\ninvariant SetBase {{ Order.status in Status and refunded in Order -> Order and (some Order implies some Order.status) }}\n",
        abstract_spec()
    );
    let f = spec_with_abstract(&abs, &base());
    let r = one(&f, "refine/INV/SetBase");
    assert_eq!(r["status"], "ok", "{r}");
    // 持ち主が集合の `Order.refunded` が、実際に写像の値を読んでいること（返金済みの注文があれば `no` が偽）
    let abs = format!(
        "{}\ninvariant NeverRefunded {{ no Order.refunded }}\n",
        abstract_spec()
    );
    let f = spec_with_abstract(&abs, &base());
    let r = one(&f, "refine/INV/NeverRefunded");
    assert_eq!(r["status"], "violation", "{r}");
}
