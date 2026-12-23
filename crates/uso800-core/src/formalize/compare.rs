//! 解釈の分かれ目: 式の候補どうしで、答えが分かれる例を探す（`uso800 formalize compare`）。
//!
//! 要件の文 1 つに、式の候補を 2 つ以上書く（引数のない `pred`、`assert`、式そのもの）。
//! 仕様の事実（sig の制約・invariant・init・操作）の上で、候補の組 (A, B) ごとに
//! `A implies B` を検査する。反例があれば、それは「A は満たし、B は満たさない」例（分かれ目）。
//! 例ごとに、すべての候補の真偽を評価器で求めて付ける（`verdicts`）。
//! 人は例を見て「この例は要件を満たすか」に答え、答えと真偽が合わない候補を外していく。
//!
//! あわせて、候補ごとに `run 候補` と `run not 候補` を解き、どんな例でも真（空回り）・
//! どんな例でも偽（満たせない）の候補を知らせる。どれも有界（スコープの中の話）。

use serde::Serialize;
use uso800_syntax::ast::DeclKind;

use super::FormalizeIssue;
use crate::diff::{Spec, load_side};
use crate::query::{QueryEnv, QueryValue, Solution, evaluate};
use crate::result::{ResultJson, SourceInfo, Status, Timing, build_result_with};
use crate::run::{OutcomeKind, prepare_command};
use crate::sat::{BatSatBackend, SatBackend};

/// 候補の数の上限（組の数が 2 乗で増えるため）。
pub const MAX_CANDIDATES: usize = 8;

/// 候補 1 つの指定。
#[derive(Clone, Debug)]
pub enum CandidateSpec {
    /// 仕様の中の名前（引数のない `pred` か `assert`）。
    Name(String),
    /// 式そのもの（`always all b: Book | …`）。
    Formula(String),
}

/// 候補 1 つ（結果）。
#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    /// 表示名（仕様の名前。式で渡したものは `F1`・`F2`…）。
    pub name: String,
    /// `pred`・`assert`・`formula`。
    pub origin: String,
    /// 式の本体（表示用。空白をつめたもの）。
    pub formula: String,
    /// `ok`・`always_true_in_scope`（どの例でも真。空回りかも）・`never_true_in_scope`（どの例でも偽）・
    /// `unknown`（検査が最後までできなかった）。
    pub vacuity: String,
}

/// 候補の組 1 つの関係。
#[derive(Clone, Debug, Serialize)]
pub struct PairRelation {
    pub a: String,
    pub b: String,
    /// `same_in_scope`（スコープの中では同じ）・`a_stronger`（A ⇒ B だけ成り立つ）・`b_stronger`・
    /// `incomparable`（どちらでもない）・`unknown`。
    pub relation: String,
    /// A は満たし B は満たさない例（`witnesses` の番号）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a_not_b: Option<usize>,
    /// B は満たし A は満たさない例。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b_not_a: Option<usize>,
}

/// 分かれ目の例 1 つ。
#[derive(Clone, Debug, Serialize)]
pub struct Witness {
    pub index: usize,
    /// この例で真になる候補（要件を満たすと読む候補）。
    pub accepted_by: Vec<String>,
    /// この例で偽になる候補。
    pub rejected_by: Vec<String>,
    /// 評価できなかった候補。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknown: Vec<String>,
    /// 人への問い（「この例は要件を満たしますか」）。
    pub question: String,
    pub question_en: String,
    /// 例そのもの（結果 JSON。`uso800 dot` に渡せる）。
    pub result: ResultJson,
}

/// 比べた結果。
#[derive(Clone, Debug, Serialize)]
pub struct CompareReport {
    pub ok: bool,
    pub candidates: Vec<Candidate>,
    pub pairs: Vec<PairRelation>,
    /// スコープの中で同じ意味の候補のまとまり（1 つだけのまとまりも含む）。
    pub groups: Vec<Vec<String>>,
    /// 分かれ目の例（真偽の並びが同じ例は 1 つにまとめる）。
    pub witnesses: Vec<Witness>,
    /// 検査したスコープ（`for` の文字。省いたときは `null` = 既定のスコープ）。
    pub scope: Option<String>,
    /// 時間の上限（`timeout`）に達して、途中の検査を打ち切ったか。打ち切った組は `unknown`。
    pub timed_out: bool,
    pub issues: Vec<FormalizeIssue>,
    /// 仕様の構文・型の誤り（あれば `ok` は偽）。
    pub diagnostics: Vec<uso800_syntax::DiagnosticJson>,
}

impl CompareReport {
    fn failed(
        issues: Vec<FormalizeIssue>,
        diagnostics: Vec<uso800_syntax::DiagnosticJson>,
    ) -> Self {
        CompareReport {
            ok: false,
            candidates: Vec::new(),
            pairs: Vec::new(),
            groups: Vec::new(),
            witnesses: Vec::new(),
            scope: None,
            timed_out: false,
            issues,
            diagnostics,
        }
    }
}

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 候補の名前を仕様から引いて、本体の式（ソースの文字）を返す。
fn resolve_name(spec: &Spec, name: &str) -> Result<(String, String), Box<FormalizeIssue>> {
    for d in spec.parsed.file.decls.iter() {
        match &d.kind {
            DeclKind::Pred(p) if p.name.text == name => {
                if !p.params.is_empty() {
                    return Err(Box::new(FormalizeIssue::new(
                        "E1202",
                        Some(name),
                        spec.parsed.line_index.resolve(d.span).line,
                        format!(
                            "候補「{name}」は引数のある述語です。候補には、引数のない述語・assert・式を使ってください（量化子で包んだ述語を作ると比べられます）"
                        ),
                        format!(
                            "candidate `{name}` is a predicate with parameters; use a parameterless pred, an assert or a formula (wrap it in a quantifier)"
                        ),
                    )));
                }
                return Ok(("pred".to_string(), name.to_string()));
            }
            DeclKind::Assert { name: n, body } if n.text == name => {
                let inner = spec
                    .source
                    .get(body.span.start + 1..body.span.end.saturating_sub(1))
                    .unwrap_or("")
                    .to_string();
                return Ok(("assert".to_string(), inner));
            }
            _ => {}
        }
    }
    let other = spec.parsed.file.decls.iter().any(|d| match &d.kind {
        DeclKind::Fun(f) => f.name.text == name,
        DeclKind::Action(a) => a.name.text == name,
        _ => false,
    });
    Err(Box::new(if other {
        FormalizeIssue::new(
            "E1202",
            Some(name),
            0,
            format!(
                "候補「{name}」は述語でも assert でもありません（関数や操作は、真偽の式ではないので比べられません）"
            ),
            format!(
                "candidate `{name}` is neither a pred nor an assert (functions and actions are not formulas)"
            ),
        )
    } else {
        FormalizeIssue::new(
            "E1201",
            Some(name),
            0,
            format!("候補「{name}」が、仕様の中にありません"),
            format!("candidate `{name}` is not declared in the spec"),
        )
    }))
}

/// 1 つのコマンドを解く（`diff` と同じ流れ）。
fn solve(spec: &Spec, idx: usize) -> Option<(ResultJson, OutcomeKind)> {
    let t0 = std::time::Instant::now();
    let prepared = prepare_command(&spec.model, idx)?;
    let translate_ms = t0.elapsed().as_millis() as u64;
    let mut backend = BatSatBackend::new();
    let t1 = std::time::Instant::now();
    let outcome = prepared.solve(&mut backend);
    let solve_ms = t1.elapsed().as_millis() as u64;
    let json = build_result_with(
        &prepared,
        &outcome,
        &SourceInfo {
            file: "<source>",
            text: &spec.source,
        },
        backend.name(),
        Timing {
            translate_ms,
            solve_ms,
        },
        &[],
    );
    Some((json, outcome.kind))
}

/// 式の中の整数の数（`-` が直前にあれば負）。名前の一部（`x2`）や `5 steps` の数は、式の中には出ないので数えない。
fn int_literals(text: &str) -> Vec<i64> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let prev_ident = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        if c.is_ascii_digit() && !prev_ident {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                continue;
            }
            let digits: String = chars[start..i].iter().collect();
            let v = digits.parse::<i64>().unwrap_or(i64::MAX);
            let neg = start > 0 && chars[start - 1] == '-';
            out.push(if neg { -v } else { v });
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    out
}

/// 絶対値 `v` の数が入る、いちばん小さいビット幅（符号つき）。
fn bits_for(v: i64) -> usize {
    let mut bits = 2;
    while bits < 63 && (1i64 << (bits - 1)) - 1 < v {
        bits += 1;
    }
    bits
}

/// 候補の名前（生成した述語）を、解の上で評価する。
fn verdict(spec: &Spec, outcome: &OutcomeKind, pred: &str) -> Option<bool> {
    let OutcomeKind::Sat(solved) = outcome else {
        return None;
    };
    let solution = match &solved.trace {
        Some(t) => Solution::Trace(t),
        None => Solution::Instance(&solved.instance),
    };
    let env = QueryEnv {
        file: &spec.parsed.file,
        source: &spec.source,
        model: &spec.model,
        solution,
        named: &[],
        inst_atoms: &[],
    };
    match evaluate(&env, pred, Some(0), 1) {
        Ok(q) => match q.value {
            QueryValue::Bool { value } => Some(value),
            _ => None,
        },
        Err(_) => None,
    }
}

/// 候補どうしを比べる。`scope` は `for` に続く文字（`3 but 5 steps` など）。省くと既定のスコープ。
pub fn compare(
    file_name: &str,
    text: &str,
    candidates: &[CandidateSpec],
    scope: Option<&str>,
    timeout: Option<f64>,
) -> CompareReport {
    let base = match load_side(file_name, text) {
        Ok(s) => s,
        Err(ds) => return CompareReport::failed(Vec::new(), ds),
    };
    if candidates.len() > MAX_CANDIDATES {
        return CompareReport::failed(
            vec![FormalizeIssue::new(
                "E1203",
                None,
                0,
                format!(
                    "候補が多すぎます（{} 個。上限は {MAX_CANDIDATES} 個）。似た候補をまとめてから比べてください",
                    candidates.len()
                ),
                format!(
                    "too many candidates ({}; the limit is {MAX_CANDIDATES})",
                    candidates.len()
                ),
            )],
            Vec::new(),
        );
    }
    // 候補を、生成した述語 uso_fz_c{i} の本体にそろえる
    let mut cands: Vec<Candidate> = Vec::new();
    let mut bodies: Vec<String> = Vec::new();
    let mut issues: Vec<FormalizeIssue> = Vec::new();
    let mut n_formula = 0;
    for c in candidates {
        match c {
            CandidateSpec::Name(n) => match resolve_name(&base, n) {
                Ok((origin, body)) => {
                    if cands.iter().any(|x| x.name == *n) {
                        continue;
                    }
                    cands.push(Candidate {
                        name: n.clone(),
                        origin: origin.clone(),
                        formula: if origin == "pred" {
                            base.parsed
                                .file
                                .decls
                                .iter()
                                .find_map(|d| match &d.kind {
                                    DeclKind::Pred(p) if p.name.text == *n => base
                                        .source
                                        .get(
                                            p.body.span.start + 1
                                                ..p.body.span.end.saturating_sub(1),
                                        )
                                        .map(squeeze),
                                    _ => None,
                                })
                                .unwrap_or_default()
                        } else {
                            squeeze(&body)
                        },
                        vacuity: String::new(),
                    });
                    bodies.push(body);
                }
                Err(e) => issues.push(*e),
            },
            CandidateSpec::Formula(f) => {
                n_formula += 1;
                cands.push(Candidate {
                    name: format!("F{n_formula}"),
                    origin: "formula".to_string(),
                    formula: squeeze(f),
                    vacuity: String::new(),
                });
                bodies.push(f.clone());
            }
        }
    }
    if issues.iter().any(FormalizeIssue::is_error) {
        return CompareReport::failed(issues, Vec::new());
    }
    if cands.len() < 2 {
        return CompareReport::failed(
            vec![FormalizeIssue::new(
                "E1203",
                None,
                0,
                "候補が 2 つ以上必要です（同じ名前は 1 つと数えます）",
                "at least two distinct candidates are needed",
            )],
            Vec::new(),
        );
    }
    let n = cands.len();
    let for_text = scope
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!(" for {s}"))
        .unwrap_or_default();
    // 生成する宣言とコマンド: 候補 i の述語・その否定、組 (i, j) ごとの check、候補ごとの run 2 つ
    let mut extra = String::from("\n\n// ---- uso800 formalize compare が足した検査 ----\n");
    for (i, b) in bodies.iter().enumerate() {
        extra.push_str(&format!(
            "pred uso_fz_c{i} {{\n{b}\n}}\npred uso_fz_n{i} {{ not uso_fz_c{i} }}\n"
        ));
    }
    let mut cmd_pairs: Vec<(usize, usize)> = Vec::new();
    for i in 0..n {
        for j in 0..n {
            if i != j {
                extra.push_str(&format!(
                    "assert uso_fz_{i}_{j} {{ uso_fz_c{i} implies uso_fz_c{j} }}\ncheck uso_fz_{i}_{j}{for_text}\n"
                ));
                cmd_pairs.push((i, j));
            }
        }
    }
    for i in 0..n {
        extra.push_str(&format!(
            "run uso_fz_c{i}{for_text}\nrun uso_fz_n{i}{for_text}\n"
        ));
    }
    let combined = format!("{text}{extra}");
    let spec = match load_side(file_name, &combined) {
        Ok(s) => s,
        Err(ds) => {
            // 候補の式の誤り（元の仕様は読めている）か、スコープの書き方の誤り
            let first = ds
                .iter()
                .find(|d| d.severity == uso800_syntax::Severity::Error);
            let line = first.map_or(0, |d| d.span.line);
            let culprit = (0..n).find(|&i| {
                combined
                    .lines()
                    .nth(line.saturating_sub(1))
                    .is_some_and(|l| {
                        bodies[i]
                            .lines()
                            .any(|b| !b.trim().is_empty() && l.trim() == b.trim())
                    })
            });
            let what = culprit.map_or("候補の式かスコープ".to_string(), |i| {
                format!("候補「{}」", cands[i].name)
            });
            return CompareReport::failed(
                vec![FormalizeIssue::new(
                    "E1204",
                    culprit.map(|i| cands[i].name.as_str()),
                    0,
                    format!(
                        "{what}を、仕様の上で読めません: {}",
                        first.map_or("不明".to_string(), |d| format!(
                            "[{}] {}",
                            d.code, d.message
                        ))
                    ),
                    format!(
                        "cannot read {} on top of the spec: {}",
                        culprit.map_or("a candidate or the scope".to_string(), |i| format!(
                            "candidate `{}`",
                            cands[i].name
                        )),
                        first.map_or("unknown".to_string(), |d| format!(
                            "[{}] {}",
                            d.code, d.message
                        ))
                    ),
                )],
                Vec::new(),
            );
        }
    };
    let total = spec.model.commands.len();
    let first_cmd = total - cmd_pairs.len() - 2 * n;
    // 候補の式の数が、表せる数に入るか（入らないと、候補がどれも真でも偽でもなくなり、比べる意味がない）
    let bits = prepare_command(&spec.model, first_cmd)
        .and_then(|p| p.bounds().map(|b| b.bits))
        .unwrap_or(crate::bounds::DEFAULT_BITS);
    let out_of_range: Vec<String> = (0..n)
        .filter_map(|i| {
            int_literals(&cands[i].formula)
                .into_iter()
                .find(|&v| v < -(1i64 << (bits - 1)) || v > (1i64 << (bits - 1)) - 1)
                .map(|v| (i, v))
        })
        .map(|(i, v)| format!("{}（{v}）", cands[i].name))
        .collect();
    if !out_of_range.is_empty() {
        let (min, max) = (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1);
        let need = bits_for(
            (0..n)
                .flat_map(|i| int_literals(&cands[i].formula))
                .map(i64::abs)
                .max()
                .unwrap_or(0),
        );
        return CompareReport::failed(
            vec![FormalizeIssue::new(
                "E1212",
                None,
                0,
                format!(
                    "候補の式の数が、表せる数（{bits} bits: {min}〜{max}）に入りません: {}。このままでは候補がどれも真でも偽でもなくなり、比べられません。スコープに `{need} bits` 以上を足してください（例: `--for \"3 but {need} bits\"`）",
                    out_of_range.join("、")
                ),
                format!(
                    "integer literals in the candidates do not fit the integer range ({bits} bits: {min} to {max}): {}; add `{need} bits` or more to the scope",
                    out_of_range.join(", ")
                ),
            )],
            Vec::new(),
        );
    }
    // 時間の上限は、比べる全体に 1 つ（組の検査と空回りの検査のすべて）。期限が切れたあとの検査は、すぐ unknown になる
    let _limit = crate::sat::set_time_limit(timeout);
    // 組ごとの検査
    let mut implies: Vec<Vec<Option<bool>>> = vec![vec![Some(true); n]; n];
    let mut witness_of: Vec<Vec<Option<usize>>> = vec![vec![None; n]; n];
    let mut witnesses: Vec<Witness> = Vec::new();
    for (k, &(i, j)) in cmd_pairs.iter().enumerate() {
        let Some((json, outcome)) = solve(&spec, first_cmd + k) else {
            implies[i][j] = None;
            continue;
        };
        match json.status {
            Status::Ok => implies[i][j] = Some(true),
            Status::Violation => {
                implies[i][j] = Some(false);
                let mut acc = Vec::new();
                let mut rej = Vec::new();
                let mut unk = Vec::new();
                for (m, c) in cands.iter().enumerate() {
                    match verdict(&spec, &outcome, &format!("uso_fz_c{m}")) {
                        Some(true) => acc.push(c.name.clone()),
                        Some(false) => rej.push(c.name.clone()),
                        None => unk.push(c.name.clone()),
                    }
                }
                // 真偽の並びが同じ例は 1 つにまとめる
                if let Some(w) = witnesses
                    .iter()
                    .find(|w| w.accepted_by == acc && w.rejected_by == rej && w.unknown == unk)
                {
                    witness_of[i][j] = Some(w.index);
                    continue;
                }
                let index = witnesses.len();
                let question = format!(
                    "例 {index} は、要件を満たしていますか？（はい → {} が残る。いいえ → {} が残る）",
                    list_or_none(&acc),
                    list_or_none(&rej)
                );
                let question_en = format!(
                    "Does example {index} satisfy the requirement? (yes keeps {}; no keeps {})",
                    list_or_none_en(&acc),
                    list_or_none_en(&rej)
                );
                witnesses.push(Witness {
                    index,
                    accepted_by: acc,
                    rejected_by: rej,
                    unknown: unk,
                    question,
                    question_en,
                    result: json,
                });
                witness_of[i][j] = Some(index);
            }
            _ => implies[i][j] = None,
        }
    }
    // 空回り（候補ごとの run 2 つ）
    for (i, c) in cands.iter_mut().enumerate() {
        let base_idx = first_cmd + cmd_pairs.len() + 2 * i;
        let st = |idx| solve(&spec, idx).map(|(j, _)| j.status);
        c.vacuity = match (st(base_idx), st(base_idx + 1)) {
            (Some(a), Some(b)) => vacuity_word(a, b).to_string(),
            _ => "unknown".to_string(),
        };
        match c.vacuity.as_str() {
            "always_true_in_scope" => issues.push(FormalizeIssue::new(
                "E1205",
                Some(&c.name),
                0,
                format!("候補「{}」は、このスコープのどの例でも真です（仕様の事実だけで成り立つ。要件を何も言っていないかもしれません）", c.name),
                format!("candidate `{}` is true in every example in scope (it may say nothing beyond the spec's facts)", c.name),
            )),
            "never_true_in_scope" => issues.push(FormalizeIssue::new(
                "E1206",
                Some(&c.name),
                0,
                format!("候補「{}」は、このスコープのどの例でも偽です（満たせる例がありません）", c.name),
                format!("candidate `{}` is false in every example in scope (nothing satisfies it)", c.name),
            )),
            _ => {}
        }
    }
    // 組の関係
    let mut pairs = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            let relation = match (implies[i][j], implies[j][i]) {
                (Some(true), Some(true)) => "same_in_scope",
                (Some(true), Some(false)) => "a_stronger",
                (Some(false), Some(true)) => "b_stronger",
                (Some(false), Some(false)) => "incomparable",
                _ => "unknown",
            };
            pairs.push(PairRelation {
                a: cands[i].name.clone(),
                b: cands[j].name.clone(),
                relation: relation.to_string(),
                a_not_b: witness_of[i][j],
                b_not_a: witness_of[j][i],
            });
        }
    }
    // 同じ意味のまとまり
    let mut group_of: Vec<Option<usize>> = vec![None; n];
    let mut groups: Vec<Vec<String>> = Vec::new();
    for i in 0..n {
        if group_of[i].is_some() {
            continue;
        }
        let g = groups.len();
        let mut members = vec![cands[i].name.clone()];
        group_of[i] = Some(g);
        for j in i + 1..n {
            if group_of[j].is_none() && implies[i][j] == Some(true) && implies[j][i] == Some(true) {
                group_of[j] = Some(g);
                members.push(cands[j].name.clone());
            }
        }
        groups.push(members);
    }
    let timed_out = crate::sat::time_limit_hit();
    let undecided = pairs.iter().any(|p| p.relation == "unknown")
        || cands.iter().any(|c| c.vacuity == "unknown");
    if undecided {
        let (ja, en) = match (timed_out, groups.len() > 1 && witnesses.is_empty()) {
            (true, _) => (
                format!(
                    "時間の上限（{} 秒）に達したので、一部の検査を打ち切りました（relation・vacuity が unknown のもの）。上限を延ばすか、スコープを小さくしてください",
                    timeout.unwrap_or(0.0)
                ),
                "the time limit was reached and some checks were cut off (relation or vacuity is unknown); raise the limit or use a smaller scope".to_string(),
            ),
            (false, true) => (
                "候補の組の検査が最後までできず、分かれ目の例を出せませんでした".to_string(),
                "some pair checks did not finish; no distinguishing example was produced".to_string(),
            ),
            (false, false) => (
                "一部の検査が最後までできませんでした（relation・vacuity が unknown のもの）".to_string(),
                "some checks did not finish (relation or vacuity is unknown)".to_string(),
            ),
        };
        issues.push(FormalizeIssue::new("E1207", None, 0, ja, en));
    }
    CompareReport {
        ok: true,
        candidates: cands,
        pairs,
        groups,
        witnesses,
        scope: scope
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        timed_out,
        issues,
        diagnostics: base.parsed.diagnostics_json(),
    }
}

/// `run 候補` と `run not 候補` の結果から、空回りの判定を決める。
fn vacuity_word(pos: Status, neg: Status) -> &'static str {
    let found = |s: Status| match s {
        Status::Sat => Some(true),
        Status::Unsat => Some(false),
        _ => None,
    };
    match (found(pos), found(neg)) {
        (Some(true), Some(true)) => "ok",
        (Some(true), Some(false)) => "always_true_in_scope",
        (Some(false), _) => "never_true_in_scope",
        _ => "unknown",
    }
}

fn list_or_none(v: &[String]) -> String {
    if v.is_empty() {
        "どの候補も残らない".to_string()
    } else {
        v.join("・")
    }
}

fn list_or_none_en(v: &[String]) -> String {
    if v.is_empty() {
        "no candidate".to_string()
    } else {
        v.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "
sig Book { var holder: lone Member }
sig Member {}
init { no Book.holder }
action borrow[b: Book, m: Member] { no b.holder  b.holder' = m }
action giveBack[b: Book] { some b.holder  no b.holder' }
pred Eventually { always all b: Book | some b.holder implies eventually no b.holder }
pred Next { always all b: Book | some b.holder implies after no b.holder }
pred Lone { always all b: Book | lone b.holder }
";

    fn names(v: &[&str]) -> Vec<CandidateSpec> {
        v.iter()
            .map(|s| CandidateSpec::Name(s.to_string()))
            .collect()
    }

    #[test]
    fn finds_distinguishing_example() {
        let r = compare(
            "t.uso",
            SPEC,
            &names(&["Eventually", "Next"]),
            Some("2 but 4 steps"),
            None,
        );
        assert!(r.ok, "{:?}", r.issues);
        assert_eq!(r.pairs.len(), 1);
        // Next ⇒ Eventually。逆は成り立たない（借りたまま 2 歩以上の例がある）
        assert_eq!(r.pairs[0].relation, "b_stronger", "{:?}", r.pairs);
        assert_eq!(r.witnesses.len(), 1);
        assert_eq!(r.witnesses[0].accepted_by, vec!["Eventually"]);
        assert_eq!(r.witnesses[0].rejected_by, vec!["Next"]);
        assert_eq!(r.groups.len(), 2);
    }

    #[test]
    fn same_and_vacuous() {
        let mut c = names(&["Lone"]);
        c.push(CandidateSpec::Formula(
            "always all b: Book | lone b.holder".into(),
        ));
        let r = compare("t.uso", SPEC, &c, Some("2 but 3 steps"), None);
        assert!(r.ok, "{:?}", r.issues);
        assert_eq!(r.pairs[0].relation, "same_in_scope");
        assert_eq!(r.groups, vec![vec!["Lone".to_string(), "F1".to_string()]]);
        // holder は lone なので、どの例でも真
        assert!(
            r.candidates
                .iter()
                .all(|c| c.vacuity == "always_true_in_scope")
        );
        assert!(r.issues.iter().any(|i| i.code == "E1205"));
    }

    #[test]
    fn errors() {
        let r = compare("t.uso", SPEC, &names(&["Nope", "Next"]), None, None);
        assert!(!r.ok);
        assert_eq!(r.issues[0].code, "E1201");
        let r = compare("t.uso", SPEC, &names(&["borrow", "Next"]), None, None);
        assert_eq!(r.issues[0].code, "E1202");
        let r = compare("t.uso", SPEC, &names(&["Next", "Next"]), None, None);
        assert_eq!(r.issues[0].code, "E1203");
        let r = compare(
            "t.uso",
            SPEC,
            &[
                CandidateSpec::Name("Next".into()),
                CandidateSpec::Formula("no Shelf".into()),
            ],
            None,
            None,
        );
        assert_eq!(r.issues[0].code, "E1204", "{:?}", r.issues);
        let r = compare("t.uso", "sig {", &names(&["A", "B"]), None, None);
        assert!(!r.ok && !r.diagnostics.is_empty());
    }

    #[test]
    fn literals_out_of_int_range() {
        // 「貸出期間は 2 週間以内」: 14 は既定の 4 bits（-8〜7）に入らない。黙って「同じ意味」にせず、誤り（E1212）
        let loan = "sig Loan { days: one Int }\n\
                    pred Le { all l: Loan | l.days <= 14 }\n\
                    pred Lt { all l: Loan | l.days < 14 }\n";
        for scope in [None, Some("2 but 4 bits")] {
            let r = compare("l.uso", loan, &names(&["Le", "Lt"]), scope, None);
            assert!(!r.ok);
            let e = r.issues.iter().find(|i| i.code == "E1212").expect("E1212");
            assert!(
                e.is_error() && e.message.contains("5 bits"),
                "{}",
                e.message
            );
        }
        // 幅を足せば分かれる（14 の例）
        let r = compare(
            "l.uso",
            loan,
            &names(&["Le", "Lt"]),
            Some("2 but 5 bits"),
            None,
        );
        assert!(r.ok, "{:?}", r.issues);
        assert_eq!(r.witnesses.len(), 1);
        // 負の数は、範囲の端まで入る（-8 は 4 bits に入る）。名前の中の数字は数えない
        assert_eq!(int_literals("x2 = -8 and y < 7 // 99"), vec![-8, 7]);
        assert_eq!(bits_for(14), 5);
        assert_eq!(bits_for(7), 4);
    }

    #[test]
    fn timeout_marks_unknown() {
        // 期限が切れるほど短い上限: どの検査も決着せず、unknown と E1207（結果は ok のまま）
        let r = compare(
            "t.uso",
            SPEC,
            &names(&["Eventually", "Next", "Lone"]),
            Some("3 but 8 steps"),
            Some(1e-9),
        );
        assert!(r.ok, "{:?}", r.issues);
        assert!(r.timed_out);
        assert!(
            r.pairs.iter().all(|p| p.relation == "unknown"),
            "{:?}",
            r.pairs
        );
        assert!(r.witnesses.is_empty());
        let e = r.issues.iter().find(|i| i.code == "E1207").expect("E1207");
        assert!(e.message.contains("時間の上限"), "{}", e.message);
        // 上限なしなら決着する
        let r = compare(
            "t.uso",
            SPEC,
            &names(&["Eventually", "Next"]),
            Some("2 but 4 steps"),
            None,
        );
        assert!(!r.timed_out && r.issues.iter().all(|i| i.code != "E1207"));
    }
}
