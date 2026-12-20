//! `cargo-fuzz`（libFuzzer。`fuzz/` の標的）の本体。標的は 1 行で、ここを呼ぶだけにする。
//! こうしておくと、nightly の入っていない環境でも、標的の本体が stable でコンパイルできて、種で動かせる
//! （`tests/fuzz_targets.rs`）。問題があれば panic する（libFuzzer は panic をクラッシュとして保存する）。

use crate::oracle::{MemSource, run_spec};
use uso800_core::concurrent::MergeOptions;
use uso800_core::conformance::{ConformStatus, check_log_text_opts};
use uso800_core::result::SourceInfo;
use uso800_core::typeck;

use crate::budget::BudgetSat;

/// 1 回の求解の探索の量の上限（`fuzz/` では小さめにして、遅い入力を `Unknown` で切る）。
pub const FUZZ_SAT_BUDGET: u64 = 5_000;

fn init() {
    crate::budget::set_budget(FUZZ_SAT_BUDGET);
}

/// 入力のバイト列を仕様として読み、構文・型検査・求解・`test` にかける。
pub fn spec(data: &[u8]) {
    init();
    let src = String::from_utf8_lossy(data);
    let mut problems = Vec::new();
    run_spec(&src, &mut problems, true);
    assert!(problems.is_empty(), "{problems:?}");
}

/// 仕様 `examples/order.uso` に対する、ログ（JSON）の検査。
pub fn log(data: &[u8]) {
    init();
    let text = String::from_utf8_lossy(data);
    check_against(ORDER, &text, false);
}

/// 仕様 `examples/order.uso` に対する、ITF の検査。
pub fn itf(data: &[u8]) {
    init();
    let text = String::from_utf8_lossy(data);
    check_against(ORDER, &text, true);
}

/// 入力の前半を仕様、後半をログとして使う（`\0\0\0` で区切る）。
pub fn spec_and_log(data: &[u8]) {
    init();
    let text = String::from_utf8_lossy(data);
    let (sp, lg) = text.split_once("\0\0\0").unwrap_or((&text, "{}"));
    check_against(sp, lg, false);
}

const ORDER: &str = include_str!("../../../examples/order.uso");

fn check_against(spec: &str, log: &str, itf: bool) {
    let loaded = typeck::load_with("fuzz.uso", spec, &MemSource);
    let Some(model) = loaded.model.as_ref().filter(|_| !loaded.has_errors()) else {
        return;
    };
    let src = SourceInfo {
        file: "fuzz.uso",
        text: spec,
    };
    let opts = MergeOptions::default();
    let r = if itf {
        uso800_core::itf::check_itf_text::<BudgetSat>(model, &src, &[], "t.json", log, None, &opts)
    } else {
        check_log_text_opts::<BudgetSat>(model, &src, &[], "t.json", log, &opts)
    };
    assert!(
        r.status != ConformStatus::InternalError,
        "internal_error: {:?}",
        r.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
}

/// 要件ファイル（`X.requirements.md`）の読み取りと突き合わせ（`uso800 req check`）。
/// 先頭の 1 バイトの下位 2 ビットで仕様（`examples/requirements/` の 2 つと、小さな仕様）を選び、残りを要件ファイルとして使う。
pub fn req(data: &[u8]) {
    use std::sync::OnceLock;
    static BASES: OnceLock<Vec<(String, Option<uso800_core::requirements::SpecIndex>)>> =
        OnceLock::new();
    let bases = BASES.get_or_init(|| {
        crate::reqfuzz::bases()
            .into_iter()
            .map(|b| {
                let ix = crate::reqfuzz::index_of(&b.spec);
                (b.spec, ix)
            })
            .collect()
    });
    let (first, rest) = data.split_first().unwrap_or((&0, &[]));
    let (spec, ix) = &bases[usize::from(*first & 3) % bases.len()];
    let problems = crate::reqfuzz::check_bytes(spec, ix.as_ref(), rest);
    assert!(problems.is_empty(), "{problems:?}");
}

// ---- 形式化の手助け（Round F。docs/spec/formalize.md） ----

/// `formalize import`: 先頭の 1 バイトで形式（偶数 = SQL、奇数 = JSON）を選び、残りを資料として読む。
/// 神託: panic しない・決定的・エラーなら下書きは空・下書きが出たら構文と型の検査を通る。
pub fn import(data: &[u8]) {
    use uso800_core::formalize::import::{ImportFormat, import};
    let (first, rest) = data.split_first().unwrap_or((&0, &[]));
    let format = if first & 1 == 0 {
        ImportFormat::Sql
    } else {
        ImportFormat::Json
    };
    let src = String::from_utf8_lossy(rest);
    let a = import(format, &src, "fuzz");
    let b = import(format, &src, "fuzz");
    assert_eq!(a.text, b.text, "決定的でない");
    assert_eq!(a.ok, !a.issues.iter().any(|i| i.is_error()));
    if a.ok {
        let l = typeck::load("import.uso", &a.text);
        assert!(
            !l.has_errors(),
            "下書きが読めない:\n{}\n{:?}",
            a.text,
            l.diagnostics
        );
    } else {
        assert!(a.text.is_empty());
    }
}

/// `formalize draft`: 入力を要件ファイルとして読み、骨組みを作る。先頭の 1 バイトで、仕様あり・なしを選ぶ。
/// 神託: panic しない・決定的・下書き（と、仕様の後ろに足したもの）が構文と型の検査を通る。
pub fn formalize_draft(data: &[u8]) {
    use uso800_core::formalize::draft::draft;
    const SPEC: &str =
        "sig Order {}\ninit { }\naction pay { }\nassert Fin { some Order }\nrun r1 { }\n";
    let (first, rest) = data.split_first().unwrap_or((&0, &[]));
    let text = String::from_utf8_lossy(rest);
    let with_spec = first & 1 == 1;
    let ix = with_spec.then(|| {
        uso800_core::requirements::SpecIndex::from_parsed(&typeck::load("s.uso", SPEC).parsed)
    });
    let a = draft(&text, ix.as_ref());
    let b = draft(&text, ix.as_ref());
    assert_eq!(a.text, b.text, "決定的でない");
    if a.ok && !a.text.is_empty() {
        let full = if with_spec {
            format!("{SPEC}{}", a.text)
        } else {
            format!("sig Order {{}}\n{}", a.text)
        };
        let l = typeck::load("d.uso", &full);
        assert!(
            !l.has_errors(),
            "下書きが読めない:\n{full}\n{:?}",
            l.diagnostics
        );
    }
}

/// `formalize compare`: 入力を式の候補として、決まった仕様の 2 つの候補と比べる（時間の上限つき）。
/// 神託: panic しない・分かれ目の例の真偽が組の向きと合う・関係と例の有無が合う・まとまりが候補を分ける。
pub fn formalize_compare(data: &[u8]) {
    use uso800_core::formalize::compare::{CandidateSpec, compare};
    const SPEC: &str = "sig B { var h: lone M }\nsig M {}\ninit { no B.h }\n\
action take[b: B, m: M] { no b.h  b.h' = m }\naction give[b: B] { some b.h  no b.h' }\n\
pred P1 { always all b: B | some b.h implies eventually no b.h }\npred P2 { always lone B.h }\n";
    let formula = String::from_utf8_lossy(data);
    let cands = [
        CandidateSpec::Name("P1".into()),
        CandidateSpec::Name("P2".into()),
        CandidateSpec::Formula(formula.into_owned()),
    ];
    let r = compare("c.uso", SPEC, &cands, Some("2 but 3 steps"), Some(0.5));
    if !r.ok {
        assert!(
            r.issues.iter().any(|i| i.is_error()),
            "ok が偽なのに誤りがない: {:?}",
            r.issues
        );
        return;
    }
    let names: Vec<&str> = r.candidates.iter().map(|c| c.name.as_str()).collect();
    for p in &r.pairs {
        for (w, yes, no) in [(p.a_not_b, &p.a, &p.b), (p.b_not_a, &p.b, &p.a)] {
            if let Some(w) = w {
                let w = &r.witnesses[w];
                // 評価器が決められた候補については、向きが合う
                assert!(!w.rejected_by.contains(yes), "{yes} が例 {} で偽", w.index);
                assert!(!w.accepted_by.contains(no), "{no} が例 {} で真", w.index);
            }
        }
        let want = match (p.a_not_b.is_some(), p.b_not_a.is_some()) {
            (true, true) => "incomparable",
            (true, false) => "b_stronger",
            (false, true) => "a_stronger",
            (false, false) => "",
        };
        if !want.is_empty() {
            assert_eq!(p.relation, want, "{p:?}");
        }
    }
    let mut seen: Vec<&str> = r.groups.iter().flatten().map(String::as_str).collect();
    seen.sort_unstable();
    let mut all = names.clone();
    all.sort_unstable();
    assert_eq!(seen, all, "まとまりが候補を分けていない");
}
