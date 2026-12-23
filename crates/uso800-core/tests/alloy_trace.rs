//! Alloy 機能トレーサビリティ（`docs/traceability.html`）の裏づけ。
//!
//! `tests/alloy_trace/<ID>.uso` は、機能 ID（S01〜A12、X01〜X10）ごとの小さな仕様。先頭のコメントで読み方を決める。
//!
//! - `// alloy: <ID> <機能名>`（必須。ID はファイル名と同じ）
//! - `// expect: a, b, c` コマンドを並べた順のステータス。コマンドがなければ `-`
//! - `// expect-tests: pass, fail` `test expect` を並べた順の合否（`skip` は決まらないとき）
//! - `// expect-examples: pass, fail` `example` を並べた順の合否（`example` は代入した解が制約と本体を満たせば pass）
//! - `// expect-diag: E0390` 型検査・構文の診断コード（警告も含む。省略時は診断なし）
//!
//! `<ID>_<なにか>.uso` は同じ ID の別の仕様。`<ID>_diag.uso` は診断だけを確かめる（`expect: -`）。
//! `<ID>_unsupported.uso` は、（解くときに `unsupported` になるものは `expect: unsupported`）まだ対応していない機能が「未対応」と分かる形で断られることの確認
//! （変わったら気づけるように置いている。`expect-diag` を使う）。
//! ID ごとの追加の確認は `extras` にまとめた。

mod common;

use common::{expectations, json_of, result_of};
use serde_json::Value;
use std::collections::BTreeSet;
use uso800_core::eval::Evaluator;
use uso800_core::model::Model;
use uso800_core::result::{Status, test_passes};
use uso800_core::run::{OutcomeKind, prepare_command, prepare_example, prepare_test};
use uso800_core::sat::BatSatBackend;
use uso800_core::typeck;

struct Spec {
    id: String,
    unsupported: bool,
    name: String,
    src: String,
}

fn directive<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("// {key}:");
    src.lines()
        .take_while(|l| l.starts_with("//") || l.trim().is_empty())
        .find_map(|l| l.strip_prefix(prefix.as_str()))
        .map(str::trim)
}

fn specs() -> Vec<Spec> {
    let dir = format!("{}/tests/alloy_trace", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "uso"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let stem = name.trim_end_matches(".uso");
            let id = &stem[..3];
            let unsupported = stem.ends_with("_unsupported");
            Spec {
                id: id.to_string(),
                unsupported,
                name,
                src: std::fs::read_to_string(&path).unwrap(),
            }
        })
        .collect()
}

fn codes(l: &typeck::Loaded) -> Vec<String> {
    let mut v: Vec<String> = l.diagnostics.iter().map(|d| d.code.to_string()).collect();
    v.sort();
    v
}

fn list(s: &str) -> Vec<String> {
    s.split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty() && x != "-")
        .collect()
}

#[test]
fn every_trace_spec_matches_its_expectations() {
    let all = specs();
    assert!(all.len() >= 70, "仕様が少なすぎます: {}", all.len());
    let mut failures = Vec::new();
    for s in &all {
        let name = &s.name;
        let head = directive(&s.src, "alloy")
            .unwrap_or_else(|| panic!("{name}: `// alloy:` がありません"));
        if head.split_whitespace().next() != Some(s.id.as_str()) {
            failures.push(format!(
                "{name}: `// alloy: {head}` の ID がファイル名と違います"
            ));
            continue;
        }
        let loaded = typeck::load(name, &s.src);
        let want_codes = list(directive(&s.src, "expect-diag").unwrap_or(""));
        let mut want_sorted = want_codes.clone();
        want_sorted.sort();
        if codes(&loaded) != want_sorted {
            failures.push(format!(
                "{name}: 診断コード 期待 {want_sorted:?}、結果 {:?}",
                loaded
                    .diagnostics
                    .iter()
                    .map(|d| (d.code, &d.message))
                    .collect::<Vec<_>>()
            ));
            continue;
        }
        if s.unsupported && directive(&s.src, "expect").is_none() {
            assert!(!want_codes.is_empty(), "{name}: expect-diag がありません");
            continue;
        }
        let Some(model) = loaded.model else {
            // エラーだけを確かめるファイル
            assert_eq!(
                directive(&s.src, "expect"),
                Some("-"),
                "{name}: エラーなら `// expect: -`"
            );
            continue;
        };
        let want = list(&expectations(&s.src).join(","));
        if want.len() != model.commands.len() {
            failures.push(format!(
                "{name}: 期待 {} 個、コマンド {} 個",
                want.len(),
                model.commands.len()
            ));
            continue;
        }
        for (i, w) in want.iter().enumerate() {
            let r = result_of(&model, name, &s.src, i);
            if r.status.as_str() != w {
                failures.push(format!(
                    "{name} コマンド {i}: 期待 {w}、結果 {} {:?}",
                    r.status.as_str(),
                    r.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()
                ));
            }
            if r.status == Status::InternalError {
                failures.push(format!("{name} コマンド {i}: 自己検査に失敗"));
            }
        }
        if let Some(t) = directive(&s.src, "expect-tests") {
            let want = list(t);
            if want.len() != model.tests.len() {
                failures.push(format!(
                    "{name}: test expect 期待 {} 個、結果 {} 個",
                    want.len(),
                    model.tests.len()
                ));
            }
            for (i, w) in want.iter().enumerate() {
                let p = prepare_test(&model, i).unwrap();
                let mut b = BatSatBackend::new();
                let o = p.solve(&mut b);
                let got = match test_passes(model.tests[i].expect, &o.kind) {
                    Some(true) => "pass",
                    Some(false) => "fail",
                    None => "skip",
                };
                if got != w {
                    failures.push(format!("{name} test {i}: 期待 {w}、結果 {got}"));
                }
            }
        }
        if let Some(t) = directive(&s.src, "expect-examples") {
            let want = list(t);
            if want.len() != model.examples.len() {
                failures.push(format!(
                    "{name}: example 期待 {} 個、結果 {} 個",
                    want.len(),
                    model.examples.len()
                ));
            }
            for (i, w) in want.iter().enumerate() {
                let p = prepare_example(&model, i).unwrap();
                let mut b = BatSatBackend::new();
                let o = p.solve(&mut b);
                let got = match &o.kind {
                    OutcomeKind::Sat(_) => "pass",
                    OutcomeKind::Unsat => "fail",
                    _ => "skip",
                };
                if got != w {
                    failures.push(format!("{name} example {i}: 期待 {w}、結果 {got}"));
                }
            }
        }
        extras(&s.id, &model, name, &s.src, &mut failures);
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn trace_ids_are_known_and_unique() {
    let all = specs();
    let mut seen = BTreeSet::new();
    for s in &all {
        let known = s.id.len() == 3
            && matches!(
                s.id.as_bytes()[0],
                b'S' | b'P' | b'E' | b'L' | b'I' | b'T' | b'C' | b'A' | b'X'
            )
            && s.id[1..].chars().all(|c| c.is_ascii_digit());
        assert!(known, "{}: ID の形が違います", s.name);
        assert!(seen.insert(s.name.clone()), "{}: 重複", s.name);
    }
}

/// ID ごとの追加の確認。結果 JSON・評価器・トレースなど、ステータスだけでは分からないもの。
fn extras(id: &str, model: &Model, name: &str, src: &str, failures: &mut Vec<String>) {
    let mut fail = |m: String| failures.push(format!("{name}: {m}"));
    match id {
        // 結果 JSON が正本。原子と関係がそろっている
        "A02" | "A11" => {
            let v = json_of(model, name, src, 1);
            if v["schema_version"] != "0.1" || v["status"] != "violation" {
                fail(format!("JSON の形が違います: {v}"));
            }
            let inst = &v["result"]["instance"];
            if !inst["atoms"].is_array() || !inst["relations"].is_array() {
                fail("instance に atoms / relations がありません".into());
            }
            if !v["bounds"]["scopes"].is_object() || v["bounds"]["complete"] != false {
                fail("有界の範囲（bounds）がありません".into());
            }
            if serde_json::to_string(&v).is_err() {
                fail("JSON にできません".into());
            }
        }
        // トレース: 状態ごとの変化と、動かした action
        "A05" => {
            let v = json_of(model, name, src, 0);
            let t = &v["result"]["trace"];
            let states = t["states"].as_array();
            let Some(states) = states.filter(|s| s.len() >= 2) else {
                return fail(format!("トレースの状態が足りません: {v}"));
            };
            if states[1]["action"]["name"] != "go" || !states[1]["changes"].is_array() {
                fail("状態 1 に action と changes がありません".into());
            }
            if !t["loop_to"].is_u64() {
                fail("loop_to がありません".into());
            }
        }
        // 評価器: 反例に対して式をその場で評価する
        "A06" => {
            let p = prepare_command(model, 0).unwrap();
            let mut b = BatSatBackend::new();
            let o = p.solve(&mut b);
            let OutcomeKind::Sat(solved) = &o.kind else {
                return fail(format!("反例が見つかるはず: {:?}", o.kind));
            };
            let mut ev = Evaluator::new(model, &solved.instance);
            if ev.eval_bool(&model.asserts[0].body) != Ok(false) {
                fail("反例で表明が成り立ってしまう".into());
            }
            for f in &model.facts {
                if ev.eval_bool(&f.body) != Ok(true) {
                    fail("反例で不変条件が破れている".into());
                }
            }
        }
        // 既定のソルバーは BatSat（CaDiCaL は feature `cadical`。答えの一致は tests/solver_diff.rs）
        "A08" => {
            let v = json_of(model, name, src, 0);
            if v["tool"]["solver"] != "batsat" {
                fail(format!("solver が batsat ではありません: {}", v["tool"]));
            }
        }
        // skolem: 量化子の変数の値が結果に出る
        "A10" => {
            let v = json_of(model, name, src, 0);
            let sk = &v["result"]["instance"]["skolems"];
            if sk[0]["name"] != "x" || sk[0]["from"] != "run" {
                fail(format!("run の skolem がありません: {sk}"));
            }
            let v = json_of(model, name, src, 1);
            let sk = &v["result"]["instance"]["skolems"];
            if sk[0]["name"] != "x" || sk[0]["from"] != "check" {
                fail(format!("check の skolem がありません: {sk}"));
            }
            if v["result"]["violation"]["witness"]["x"].is_null() {
                fail("violation.witness がありません".into());
            }
        }
        // 対称性の除去: 既定で有効、`option symmetry = off` で無効。結果の stats にそう出る。
        // どちらの答えも変わらない（ステータスは `expect` と一致している）。
        // 有効なら、同型な解を除いたぶん、列挙した解が減る
        "A09" => {
            let want = !name.contains("_off");
            for i in 0..model.commands.len() {
                let v = json_of(model, name, src, i);
                if v["stats"]["symmetry_breaking"] != want {
                    fail(format!(
                        "コマンド {i}: symmetry_breaking が {want} ではありません"
                    ));
                }
            }
            if model.options.symmetry != want {
                fail("option symmetry が反映されていません".into());
            }
            let count = |m: &Model| {
                let p = prepare_command(m, 0).unwrap();
                let mut b = BatSatBackend::new();
                let mut n = 0;
                p.solve_many(&mut b, 1000, |_| n += 1);
                n
            };
            let mut off = model.clone();
            off.options.symmetry = false;
            let mut on = model.clone();
            on.options.symmetry = true;
            let (n_on, n_off) = (count(&on), count(&off));
            if n_on >= n_off || n_on == 0 {
                fail(format!(
                    "有効にすると同型な解が除かれて減るはず: 有効 {n_on}、無効 {n_off}"
                ));
            }
        }
        // 列（`seq`）: 結果 JSON の関係に `seq` の印と長さの上限（`bounds.seq`）が出て、タプルは（持ち主, 添字, 要素）
        "I06" if name == "I06.uso" => {
            let v = json_of(model, name, src, 6);
            if v["bounds"]["seq"] != 3 {
                fail(format!("bounds.seq が 3 ではありません: {}", v["bounds"]));
            }
            let rels = &v["result"]["instance"]["relations"];
            if rels[0]["name"] != "items" || rels[0]["seq"] != true || rels[0]["arity"] != 3 {
                return fail(format!("列の関係に seq の印がありません: {rels}"));
            }
            // 長さ 3 の列: 添字は 0・1・2 の整数の原子
            let idx: BTreeSet<String> = rels[0]["tuples"]
                .as_array()
                .map(|ts| {
                    ts.iter()
                        .filter_map(|t| t[1].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let want: BTreeSet<String> = ["Int$0", "Int$1", "Int$2"]
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            if idx != want {
                fail(format!("添字が 0・1・2 ではありません: {idx:?}"));
            }
            // 評価器でも、列の演算は反例の上で評価できる（`seq` を使わない仕様には印がない）
            let p = prepare_command(model, 4).unwrap();
            let mut b = BatSatBackend::new();
            let o = p.solve(&mut b);
            let OutcomeKind::Sat(solved) = &o.kind else {
                return fail(format!("反例が見つかるはず: {:?}", o.kind));
            };
            let mut ev = Evaluator::new(model, &solved.instance);
            if solved.instance.seq != 3 || ev.eval_bool(&model.facts[0].body) != Ok(true) {
                fail("反例で列の制約（invariant）が成り立っていません".into());
            }
        }
        // 公平性: 結果 JSON に、仮定した公平性が出る。公平性を切る（`option fairness = off`）と、公平でない反例が出る
        "X04" => {
            let is_strong = name == "X04_strong.uso";
            let v = json_of(model, name, src, 0);
            let f = &v["bounds"]["fairness"];
            let ok_shape = if is_strong {
                f[0]["kind"] == "weak" && f[1]["action"] == "pass" && f[1]["kind"] == "strong"
            } else {
                f[0]["action"] == "step" && f[0]["kind"] == "weak" && f[0]["per"] == "argument"
            };
            if !ok_shape {
                fail(format!("bounds.fairness の形が違います: {}", v["bounds"]));
            }
            let mut off = model.clone();
            off.options.fairness = false;
            let mut b = BatSatBackend::new();
            let p = prepare_command(&off, 0).unwrap();
            let o = p.solve(&mut b);
            let OutcomeKind::Sat(solved) = &o.kind else {
                return fail(format!("公平性を切れば反例が出るはず: {:?}", o.kind));
            };
            // その反例は公平性を仮定したコマンドの評価器には断られ、理由は公平性
            let fair = prepare_command(model, 0).unwrap();
            let verdict = fair.verify_trace(solved.trace.as_deref(), &solved.witness);
            match verdict {
                Ok(vd) if !vd.ok && vd.reason.contains("公平性") => {}
                other => fail(format!("公平でない反例が公平性で断られません: {other:?}")),
            }
        }
        // 無界の検査: 結果 JSON に、有界の結果と区別できる印（`steps_unbounded`・`result.unbounded`）が出る
        "C05" if name == "C05.uso" => {
            let b = json_of(model, name, src, 0);
            if b["bounds"]["steps"] != 2 || !b["bounds"].get("steps_unbounded").is_none() {
                fail(format!("有界の検査の bounds が違います: {}", b["bounds"]));
            }
            let v = json_of(model, name, src, 1);
            if v["bounds"]["steps"] != Value::Null
                || v["bounds"]["steps_unbounded"] != true
                || v["bounds"]["complete"] != false
                || v["result"]["unbounded"]["verdict"] != "violated"
                || v["result"]["unbounded"]["k"] != 3
                || v["result"]["trace"]["states"].as_array().map(Vec::len) != Some(3)
            {
                fail(format!("無界の反例の形が違います: {v}"));
            }
            let h = json_of(model, name, src, 2);
            if h["status"] != "ok"
                || h["result"]["unbounded"]["verdict"] != "holds"
                || h["result"]["unbounded"]["method"] != "k-induction"
                || !h["result"]["unbounded"]["k"].is_u64()
            {
                fail(format!("無界の「成り立つ」の形が違います: {h}"));
            }
        }
        // 文字列: 原子の id は `String$0`、ラベルは引用符つき
        "S11" => {
            let v = json_of(model, name, src, 0);
            let atoms = v["result"]["instance"]["atoms"].as_array();
            let Some(a) = atoms.and_then(|a| a.iter().find(|a| a["sig"] == "String")) else {
                return fail(format!("文字列の原子が atoms にありません: {v}"));
            };
            if a["id"] != "String$0" || a["label"] != "\"x\"" {
                fail(format!("文字列の原子の id・ラベルが違います: {a}"));
            }
            let rel = &v["result"]["instance"]["relations"];
            if !rel.to_string().contains("String$0") {
                fail(format!("name の値が String$0 になっていません: {rel}"));
            }
            // 使われている文字列の原子だけを載せる。ラベルは引用符つき
            let v = json_of(model, name, src, 3);
            for a in v["result"]["instance"]["atoms"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|a| a["sig"] == "String")
            {
                let label = a["label"].as_str().unwrap_or("");
                if !(label.starts_with('"') && label.ends_with('"')) {
                    fail(format!("文字列のラベルが引用符つきではありません: {a}"));
                }
            }
        }
        // 入れ子の矢印の多重度: 対称性の除去を切って、解の数をちょうど数える
        "S07" if name == "S07_count.uso" => {
            let mut off = model.clone();
            off.options.symmetry = false;
            for (i, want) in [4usize, 4, 3, 4].into_iter().enumerate() {
                let p = prepare_command(&off, i).unwrap();
                let mut b = BatSatBackend::new();
                let mut n = 0;
                let exhausted = p.solve_many(&mut b, 100, |_| n += 1);
                if n != want || !exhausted {
                    fail(format!("コマンド {i}: 解は {want} 通りのはず: {n}"));
                }
            }
        }
        // 次の解: 互いに異なる解を、見つからなくなるまで出す
        "A01" => {
            let p = prepare_command(model, 0).unwrap();
            let mut b = BatSatBackend::new();
            let mut outs = Vec::new();
            let exhausted = p.solve_many(&mut b, 10, |o| outs.push(o));
            // 対称性の除去が有効なので、2 atom の部分集合 4 つのうち同型な 2 つが 1 つにまとまる
            if outs.len() != 3 || !exhausted {
                return fail(format!(
                    "2 atom の部分集合は同型を除いて 3 つのはず: {}",
                    outs.len()
                ));
            }
            let shapes: BTreeSet<String> = outs
                .iter()
                .map(|o| match &o.kind {
                    OutcomeKind::Sat(s) => format!("{:?}", s.instance.fields),
                    k => format!("{k:?}"),
                })
                .collect();
            if shapes.len() != 3 {
                fail("解が重複しています".into());
            }
            // 切れば 4 つ
            let mut off = model.clone();
            off.options.symmetry = false;
            let p = prepare_command(&off, 0).unwrap();
            let mut b = BatSatBackend::new();
            let mut n = 0;
            p.solve_many(&mut b, 10, |_| n += 1);
            if n != 4 {
                fail(format!("対称性の除去を切れば 4 つのはず: {n}"));
            }
        }
        // unsat core: 前提だけの矛盾（E0331）と、目標が原因に入る check
        "A07" => {
            let v = json_of(model, name, src, 0);
            let c = &v["result"]["core"];
            let decl = |k: &str| {
                c[k].as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x["decl"].as_str())
                    .collect::<Vec<_>>()
            };
            // 前提だけで矛盾する（空振り）ので、must は前提だけで判定する。P と Q はどちらも欠かせない
            if decl("must") != ["invariant P", "invariant Q"] || !decl("may").is_empty() {
                fail(format!("must は P と Q、may は空のはず: {c}"));
            }
            if c["minimal"] != true {
                fail("minimal が true ではありません".into());
            }
            let warned = |v: &Value| {
                v["diagnostics"]
                    .as_array()
                    .is_some_and(|d| d.iter().any(|d| d["code"] == "E0331"))
            };
            if !warned(&v) || !warned(&json_of(model, name, src, 1)) {
                fail("空振りの警告 E0331 がありません".into());
            }
        }
        _ => {}
    }
}
