//! `uso800 test <spec> --against <reference>`: 仕様のテストを参照の仕様でも実行して、結果を比べる（Round 26）。
//!
//! 比べる本体は `uso800_core::against`（結果 JSON が正本）。ここは表示と終了コードだけ。
//! 終了コード: `0` 全部一致、`1` 食い違いあり、`2` 仕様か参照のエラー・参照で実行できないテストあり、
//! `3` 決着しなかったテストあり（いちばん大きい値）、`64` 使い方の誤り。

use std::process::ExitCode;

use uso800_core::against::{
    AgainstReport, AgainstTestJson, MutantJson, MutationJson, Options, SideJson, SourceText,
    WitnessJson, run_against,
};
use uso800_core::result::TestOutcome;
use uso800_core::sat::SatBackend;
use uso800_syntax::{DiagnosticJson, Severity};

pub struct AgainstArgs {
    pub file: String,
    pub reference: String,
    pub mutants: usize,
    pub seed: u64,
    pub json: bool,
    pub plain: bool,
    pub timeout: Option<f64>,
}

pub fn run<B: SatBackend + Default>(a: &AgainstArgs, spec_source: &str) -> ExitCode {
    let ref_source = match crate::read_spec("test", &a.reference) {
        Ok(s) => s,
        Err(code) => return code,
    };
    // 上限はテストごと（core が 1 件ごとに数え直す）
    let _limit = uso800_core::sat::set_time_limit(a.timeout);
    let report = run_against::<B>(
        SourceText {
            name: &a.file,
            text: spec_source,
        },
        SourceText {
            name: &a.reference,
            text: &ref_source,
        },
        &Options {
            mutants: a.mutants,
            seed: a.seed,
        },
    );
    if a.json {
        match serde_json::to_string_pretty(&report) {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("uso800 test: JSON にできません: {e}"),
        }
    } else {
        print!("{}", render(&report, a.plain));
    }
    ExitCode::from(report.exit_code())
}

fn outcome_word(o: TestOutcome, plain: bool) -> &'static str {
    match (o, plain) {
        (TestOutcome::Pass, true) => "pass",
        (TestOutcome::Fail, true) => "fail",
        (TestOutcome::Skipped, true) => "skipped",
        (TestOutcome::Pass, false) => "合格",
        (TestOutcome::Fail, false) => "不合格",
        (TestOutcome::Skipped, false) => "おやすみ",
    }
}

fn side_text(s: &SideJson, plain: bool) -> String {
    let w = outcome_word(s.outcome, plain);
    if s.outcome == TestOutcome::Skipped {
        format!("{w}（{}）", s.status.as_str())
    } else {
        w.to_string()
    }
}

fn diag_line(d: &DiagnosticJson, out: &mut String, indent: &str) {
    let sev = match d.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    };
    out.push_str(&format!(
        "{indent}{}:{}:{}: {sev}[{}]: {}\n",
        d.span.file, d.span.line, d.span.col, d.code, d.message
    ));
}

fn indent_block(text: &str, indent: &str, out: &mut String) {
    for l in text.lines() {
        out.push_str(&format!("{indent}{l}\n"));
    }
}

fn kind_text(t: &AgainstTestJson) -> String {
    match t.relation {
        Some(r) => format!("assert … is {r}"),
        None => format!("is {}", t.expect),
    }
}

fn witness_text(w: &WitnessJson, t: &AgainstTestJson, plain: bool, out: &mut String) {
    let (side_ja, side_en) = if w.side == "spec" {
        ("仕様", "spec")
    } else {
        ("参照", "reference")
    };
    let what_ja = if w.result.trace.is_some() {
        "トレース"
    } else {
        "インスタンス"
    };
    let _ = t;
    if plain {
        out.push_str(&format!("      witness ({side_en} side):\n"));
    } else {
        out.push_str(&format!(
            "      証拠（{side_ja}の側で見つかった{what_ja}。{side_ja}の仕様で検算済み）:\n"
        ));
    }
    let mut body = String::new();
    if let Some(tr) = &w.result.trace {
        crate::solve_cmd::trace_text(tr, plain, &mut body);
    } else if let Some(inst) = &w.result.instance {
        crate::solve_cmd::instance_text(inst, &mut body);
    }
    indent_block(&body, "        ", out);
}

fn direction_text(d: &str, plain: bool) -> &'static str {
    match (d, plain) {
        ("spec_allows_more", false) => {
            "このテストの式について、仕様は参照が許さないインスタンスを許しています（仕様のほうが緩い）"
        }
        ("spec_allows_less", false) => {
            "このテストの式について、仕様は参照が許すインスタンスを許していません（仕様のほうがきつい）"
        }
        ("spec_allows_more", true) => {
            "for this test, the spec allows solutions the reference forbids (spec looser)"
        }
        _ => "for this test, the spec forbids solutions the reference allows (spec stricter)",
    }
}

fn mutation_text(m: &MutationJson, reference: &str, plain: bool, out: &mut String) {
    let pct = m
        .score
        .map_or("-".to_string(), |s| format!("{:.0}%", s * 100.0));
    if plain {
        out.push_str(&format!(
            "mutation: seed {}, {} candidates, tried {}, killed {}, survived {} (score {pct}){}\n",
            m.seed,
            m.candidates,
            m.tested,
            m.killed,
            m.survived,
            if m.invalid > 0 {
                format!(", {} did not type-check", m.invalid)
            } else {
                String::new()
            }
        ));
    } else {
        out.push_str(&format!(
            "変異テスト（種 {}）: 候補 {} 個から {} 個を試して、{} 個を殺しました（スコア {pct}）{}\n",
            m.seed,
            m.candidates,
            m.tested,
            m.killed,
            if m.invalid > 0 {
                format!("。型検査を通らず捨てた候補 {} 個", m.invalid)
            } else {
                String::new()
            }
        ));
    }
    let survivors: Vec<&MutantJson> = m
        .mutants
        .iter()
        .filter(|x| x.status == "survived")
        .collect();
    if survivors.is_empty() {
        return;
    }
    out.push_str(&if plain {
        "survived mutants (not killed; may be equivalent):\n".to_string()
    } else {
        "殺せなかった変異（意味が変わらない変異かもしれません）:\n".to_string()
    });
    for x in survivors {
        let extra = if x.inconclusive_tests > 0 {
            if plain {
                format!(" [{} test(s) inconclusive]", x.inconclusive_tests)
            } else {
                format!("（決着しなかったテスト {} 件）", x.inconclusive_tests)
            }
        } else {
            String::new()
        };
        out.push_str(&format!(
            "  #{}  {reference}:{}:{}  {} {}  {}{extra}\n",
            x.id,
            x.line,
            x.col,
            x.decl_kind,
            x.decl_name,
            if plain {
                &x.description_en
            } else {
                &x.description
            }
        ));
    }
}

pub fn render(r: &AgainstReport, plain: bool) -> String {
    let mut out = String::new();
    if r.status != "ok" {
        let head = match (r.status, plain) {
            ("spec_error", true) => format!("error: cannot read {}", r.spec),
            ("spec_error", false) => format!("仕様 {} が読めません", r.spec),
            (_, true) => format!("error: cannot read the reference {}", r.reference),
            (_, false) => format!("参照の仕様 {} が読めません", r.reference),
        };
        out.push_str(&format!("{head}\n"));
        for d in &r.diagnostics {
            diag_line(d, &mut out, "");
        }
        return out;
    }
    if plain {
        out.push_str(&format!(
            "tests of {} against reference {}: {} test(s)\n",
            r.spec, r.reference, r.summary.total
        ));
    } else {
        out.push_str(&format!(
            "{} のテスト {} 件を、参照の仕様 {} でも流してみました\n",
            r.spec, r.summary.total, r.reference
        ));
    }
    for t in &r.tests {
        let mark = match (t.verdict, plain) {
            ("agree", true) => "AGREE",
            ("agree", false) => "一致",
            ("disagree", true) => "DISAGREE",
            ("disagree", false) => "食い違い",
            ("inconclusive", true) => "INCONCLUSIVE",
            ("inconclusive", false) => "決着せず",
            (_, true) => "UNRESOLVED",
            (_, false) => "実行不可",
        };
        let sides = match &t.reference {
            Some(rs) => {
                let (s, rf) = (side_text(&t.spec, plain), side_text(rs, plain));
                if plain {
                    format!("spec: {s} / reference: {rf}")
                } else {
                    format!("仕様: {s} / 参照: {rf}")
                }
            }
            None => {
                let s = side_text(&t.spec, plain);
                if plain {
                    format!("spec: {s} / reference: -")
                } else {
                    format!("仕様: {s} / 参照: 実行できません")
                }
            }
        };
        out.push_str(&format!(
            "{mark}  {}  {}  {sides}  ({}:{})\n",
            t.name,
            kind_text(t),
            t.line,
            t.col
        ));
        if let Some(d) = t.direction {
            out.push_str(&format!("      {}\n", direction_text(d, plain)));
        }
        if let Some(w) = &t.witness {
            witness_text(w, t, plain, &mut out);
        } else if t.verdict == "disagree" {
            // インスタンスがない側の理由（example が通らないときの反した制約など）
            for side in [&t.spec].into_iter().chain(t.reference.iter()) {
                if let Some(core) = &side.core {
                    for l in crate::solve_cmd::core_lines(core, plain) {
                        out.push_str(&format!("      {l}\n"));
                    }
                }
            }
        }
        for d in &t.diagnostics {
            diag_line(d, &mut out, "      ");
        }
    }
    for d in &r.diagnostics {
        diag_line(d, &mut out, "");
    }
    let s = &r.summary;
    if plain {
        out.push_str(&format!(
            "summary: {} agree, {} disagree, {} inconclusive, {} unresolved (spec itself: {} pass, {} fail, {} skipped)\n",
            s.agree, s.disagree, s.inconclusive, s.unresolved, s.spec_pass, s.spec_fail, s.spec_skipped
        ));
    } else if s.disagree == 0 && s.inconclusive == 0 && s.unresolved == 0 {
        out.push_str(&format!(
            "全部一致しました（{} 件）。参照の意図からのずれは、テストでは見つかりませんでした\n",
            s.total
        ));
    } else {
        out.push_str(&format!(
            "一致 {} 件・食い違い {} 件・決着せず {} 件・実行不可 {} 件（仕様のテストそのものは {} 件合格・{} 件不合格・{} 件おやすみ）\n",
            s.agree, s.disagree, s.inconclusive, s.unresolved, s.spec_pass, s.spec_fail, s.spec_skipped
        ));
    }
    if let Some(m) = &r.mutation {
        mutation_text(m, &r.reference, plain, &mut out);
    }
    out
}
