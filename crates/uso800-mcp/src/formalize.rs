//! `formalize_compare`・`formalize_draft`・`formalize_import`（形式化の手助け。docs/spec/formalize.md）。
//!
//! 本体は `uso800_core::formalize`（CLI の `uso800 formalize` と同じもの）。
//! ここには、入力と出力の型（JSON Schema）と、core の結果からの変換だけを置く。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uso800_core::formalize::FormalizeIssue;
use uso800_core::formalize::compare::{CandidateSpec, compare};
use uso800_core::formalize::draft::draft;
use uso800_core::formalize::import::{ImportFormat, import};
use uso800_core::requirements::{SpecIndex, sibling_spec_path};
use uso800_core::result::SCHEMA_VERSION;
use uso800_syntax::DiagnosticJson;

use crate::engine::Engine;
use crate::schema::{DiagnosticObj, FreeObj};
use crate::spec::{bad_input_diag, diag_objs, load_spec, read_text};

/// 形式化の道具が見つけた問題 1 件（E1201〜E1212）。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct FormalizeIssueObj {
    pub code: String,
    /// `error`（E1201〜E1204・E1210・E1212）か `warning`（注意）。
    pub severity: String,
    /// 問題の対象（候補の名前・要件の ID・表の名前など）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// 入力の行（1 から。分からないときは 0）。
    pub line: usize,
    pub message: String,
    pub message_en: String,
}

fn issue_objs(v: Vec<FormalizeIssue>) -> Vec<FormalizeIssueObj> {
    v.into_iter()
        .map(|i| FormalizeIssueObj {
            code: i.code,
            severity: i.severity,
            subject: i.subject,
            line: i.line,
            message: i.message,
            message_en: i.message_en,
        })
        .collect()
}

fn to_free<T: Serialize>(v: &T) -> FreeObj {
    FreeObj(serde_json::to_value(v).unwrap_or(serde_json::Value::Null))
}

// ---- formalize_compare ----

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct FormalizeCompareArgs {
    /// 仕様のテキストそのもの。
    pub source: Option<String>,
    /// 仕様ファイル（.uso）のパス。
    pub path: Option<String>,
    /// 候補の名前（仕様の中の、引数のない pred か assert）。
    #[serde(default)]
    pub candidates: Vec<String>,
    /// 候補の式そのもの（`always all b: Book | …`）。名前は F1・F2…（順に）。
    #[serde(default)]
    pub formulas: Vec<String>,
    /// スコープ（`for` に続く文字。`3 but 5 steps` など）。省くと既定のスコープ。
    pub scope: Option<String>,
    /// 比べる全体の SAT の時間の上限（秒。正の数）。省くと上限なし。達すると、残りの検査は unknown（E1207）。
    pub timeout_seconds: Option<f64>,
}

/// 候補 1 つ。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct CandidateObj {
    pub name: String,
    /// `pred`・`assert`・`formula`。
    pub origin: String,
    pub formula: String,
    /// `ok`・`always_true_in_scope`（どの例でも真）・`never_true_in_scope`（どの例でも偽）・`unknown`。
    pub vacuity: String,
}

/// 候補の組 1 つの関係。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct PairObj {
    pub a: String,
    pub b: String,
    /// `same_in_scope`・`a_stronger`・`b_stronger`・`incomparable`・`unknown`。
    pub relation: String,
    /// A は満たし B は満たさない例（witnesses の index）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a_not_b: Option<usize>,
    /// B は満たし A は満たさない例。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b_not_a: Option<usize>,
}

/// 分かれ目の例 1 つ。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct WitnessObj {
    pub index: usize,
    /// この例で真になる候補。
    pub accepted_by: Vec<String>,
    /// この例で偽になる候補。
    pub rejected_by: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknown: Vec<String>,
    /// 人への問い（この例は要件を満たすか）。
    pub question: String,
    pub question_en: String,
    /// 例そのもの（結果 JSON。counterexample-json.md の形）。
    pub result: FreeObj,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct FormalizeCompareOut {
    pub schema_version: String,
    /// 比べられたか（仕様が読めて、候補の誤り E1201〜E1204・E1212 がない）。
    pub ok: bool,
    pub candidates: Vec<CandidateObj>,
    pub pairs: Vec<PairObj>,
    /// スコープの中で同じ意味の候補のまとまり。
    pub groups: Vec<Vec<String>>,
    /// 分かれ目の例（真偽の並びが同じものは 1 つ）。
    pub witnesses: Vec<WitnessObj>,
    pub scope: Option<String>,
    /// 時間の上限に達して、途中の検査を打ち切ったか。
    pub timed_out: bool,
    pub issues: Vec<FormalizeIssueObj>,
    pub diagnostics: Vec<DiagnosticObj>,
}

// ---- formalize_draft ----

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct FormalizeDraftArgs {
    /// 要件ファイル（`X.requirements.md`）のテキストそのもの。
    pub requirements: Option<String>,
    /// 要件ファイルのパス（`requirements` の代わり）。
    pub requirements_path: Option<String>,
    /// 今の仕様のテキスト（あれば、仕様にもうある名前は作らない）。
    pub source: Option<String>,
    /// 今の仕様ファイルのパス。省くと、requirements_path が X.requirements.md の形で X.uso があれば、それを使う。
    pub path: Option<String>,
}

/// 作った宣言 1 つ。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct DraftItemObj {
    pub id: String,
    /// `invariant`・`init`・`action`・`fair_action`・`assert`・`run`・`test`。
    pub decl: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct FormalizeDraftOut {
    pub schema_version: String,
    pub ok: bool,
    /// 下書きの .uso のテキスト（仕様を渡したときは、後ろに足す分）。
    pub text: String,
    pub items: Vec<DraftItemObj>,
    /// 仕様にもうあるので作らなかった名前。
    pub existing: Vec<String>,
    pub issues: Vec<FormalizeIssueObj>,
    /// 要件の表の読み取りの問題（E1001〜E1003。req_check の issues と同じ形）。
    pub requirement_issues: Vec<FreeObj>,
    pub diagnostics: Vec<DiagnosticObj>,
}

// ---- formalize_import ----

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct FormalizeImportArgs {
    /// 資料のテキストそのもの（SQL か JSON）。
    pub input: Option<String>,
    /// 資料のファイルのパス（`input` の代わり）。
    pub input_path: Option<String>,
    /// `sql` か `json`（JSON Schema・OpenAPI）。省くと input_path の拡張子（.sql・.ddl・.json）から決める。
    pub format: Option<String>,
}

/// 作った sig・enum 1 つ。
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ImportedSigObj {
    pub name: String,
    /// 元の名前（表・スキーマ）。
    pub source: String,
    /// `sig` か `enum`。
    pub kind: String,
    /// フィールドの名前（enum では値の名前）。
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct FormalizeImportOut {
    pub schema_version: String,
    pub ok: bool,
    /// `sql` か `json`。
    pub format: Option<String>,
    /// 下書きの .uso のテキスト。
    pub text: String,
    pub sigs: Vec<ImportedSigObj>,
    pub issues: Vec<FormalizeIssueObj>,
    pub diagnostics: Vec<DiagnosticObj>,
}

impl Engine {
    pub fn formalize_compare(&self, a: &FormalizeCompareArgs) -> FormalizeCompareOut {
        let fail = |ds: Vec<DiagnosticJson>| FormalizeCompareOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            candidates: Vec::new(),
            pairs: Vec::new(),
            groups: Vec::new(),
            witnesses: Vec::new(),
            scope: None,
            timed_out: false,
            issues: Vec::new(),
            diagnostics: diag_objs(&ds),
        };
        if let Some(t) = a.timeout_seconds
            && !(t.is_finite() && t > 0.0)
        {
            return fail(vec![bad_input_diag(
                format!("timeout_seconds には正の数（秒）が必要です（{t}）"),
                format!("`timeout_seconds` must be a positive number of seconds (got {t})"),
            )]);
        }
        let (file, text) = match read_text(a.source.as_deref(), a.path.as_deref()) {
            Ok(x) => x,
            Err(e) => return fail(e.diagnostics),
        };
        let mut cands: Vec<CandidateSpec> = a
            .candidates
            .iter()
            .map(|n| CandidateSpec::Name(n.clone()))
            .collect();
        cands.extend(a.formulas.iter().map(|f| CandidateSpec::Formula(f.clone())));
        let r = compare(&file, &text, &cands, a.scope.as_deref(), a.timeout_seconds);
        FormalizeCompareOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: r.ok,
            candidates: r
                .candidates
                .into_iter()
                .map(|c| CandidateObj {
                    name: c.name,
                    origin: c.origin,
                    formula: c.formula,
                    vacuity: c.vacuity,
                })
                .collect(),
            pairs: r
                .pairs
                .into_iter()
                .map(|p| PairObj {
                    a: p.a,
                    b: p.b,
                    relation: p.relation,
                    a_not_b: p.a_not_b,
                    b_not_a: p.b_not_a,
                })
                .collect(),
            groups: r.groups,
            witnesses: r
                .witnesses
                .into_iter()
                .map(|w| WitnessObj {
                    index: w.index,
                    result: to_free(&w.result),
                    accepted_by: w.accepted_by,
                    rejected_by: w.rejected_by,
                    unknown: w.unknown,
                    question: w.question,
                    question_en: w.question_en,
                })
                .collect(),
            scope: r.scope,
            timed_out: r.timed_out,
            issues: issue_objs(r.issues),
            diagnostics: diag_objs(&r.diagnostics),
        }
    }

    pub fn formalize_draft(&self, a: &FormalizeDraftArgs) -> FormalizeDraftOut {
        let fail = |ds: Vec<DiagnosticJson>| FormalizeDraftOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            text: String::new(),
            items: Vec::new(),
            existing: Vec::new(),
            issues: Vec::new(),
            requirement_issues: Vec::new(),
            diagnostics: diag_objs(&ds),
        };
        let (_, req_text) = match read_text(
            a.requirements.as_deref(),
            a.requirements_path.as_deref(),
        ) {
            Ok(x) => x,
            Err(e) => {
                let ds = e
                    .diagnostics
                    .into_iter()
                    .map(|d| {
                        if d.code == crate::spec::E_BAD_INPUT {
                            bad_input_diag(
                                "requirements（要件ファイルのテキスト）か requirements_path（ファイルのパス）のどちらか一方だけが必要です".to_string(),
                                "pass exactly one of `requirements` (text) or `requirements_path` (file path)".to_string(),
                            )
                        } else {
                            d
                        }
                    })
                    .collect();
                return fail(ds);
            }
        };
        // 仕様: source か path。どちらもなければ、要件ファイルの隣の X.uso（あれば）
        let derived = match (&a.source, &a.path, &a.requirements_path) {
            (None, None, Some(rp)) => {
                sibling_spec_path(rp).filter(|p| std::path::Path::new(p).exists())
            }
            _ => None,
        };
        let path = derived.as_deref().or(a.path.as_deref());
        let (ix, ds) = if a.source.is_some() || path.is_some() {
            match load_spec(a.source.as_deref(), path) {
                Ok(spec) => (
                    Some(SpecIndex::from_parsed(&spec.parsed)),
                    spec.diagnostics_json(),
                ),
                Err(e) => return fail(e.diagnostics),
            }
        } else {
            (None, Vec::new())
        };
        let r = draft(&req_text, ix.as_ref());
        FormalizeDraftOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: r.ok,
            text: r.text,
            items: r
                .items
                .into_iter()
                .map(|i| DraftItemObj {
                    id: i.id,
                    decl: i.decl,
                    name: i.name,
                })
                .collect(),
            existing: r.existing,
            issues: issue_objs(r.issues),
            requirement_issues: r.requirement_issues.iter().map(to_free).collect(),
            diagnostics: diag_objs(&ds),
        }
    }

    pub fn formalize_import(&self, a: &FormalizeImportArgs) -> FormalizeImportOut {
        let fail = |ds: Vec<DiagnosticJson>| FormalizeImportOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: false,
            format: None,
            text: String::new(),
            sigs: Vec::new(),
            issues: Vec::new(),
            diagnostics: diag_objs(&ds),
        };
        let (name, src) = match read_text(a.input.as_deref(), a.input_path.as_deref()) {
            Ok(x) => x,
            Err(e) => {
                let ds = e
                    .diagnostics
                    .into_iter()
                    .map(|d| {
                        if d.code == crate::spec::E_BAD_INPUT {
                            bad_input_diag(
                                "input（資料のテキスト）か input_path（ファイルのパス）のどちらか一方だけが必要です".to_string(),
                                "pass exactly one of `input` (text) or `input_path` (file path)".to_string(),
                            )
                        } else {
                            d
                        }
                    })
                    .collect();
                return fail(ds);
            }
        };
        let format = match a.format.as_deref() {
            Some(f) => ImportFormat::parse(f),
            None => a.input_path.as_deref().and_then(ImportFormat::guess),
        };
        let Some(format) = format else {
            return fail(vec![bad_input_diag(
                "format は sql か json です（input_path が .sql・.ddl・.json なら省けます）".to_string(),
                "`format` must be sql or json (it can be omitted when input_path ends in .sql, .ddl or .json)".to_string(),
            )]);
        };
        let origin = std::path::Path::new(&name)
            .file_name()
            .map_or(name.clone(), |n| n.to_string_lossy().into_owned());
        let r = import(format, &src, &origin);
        FormalizeImportOut {
            schema_version: SCHEMA_VERSION.to_string(),
            ok: r.ok,
            format: Some(r.format),
            text: r.text,
            sigs: r
                .sigs
                .into_iter()
                .map(|s| ImportedSigObj {
                    name: s.name,
                    source: s.source,
                    kind: s.kind,
                    fields: s.fields,
                })
                .collect(),
            issues: issue_objs(r.issues),
            diagnostics: Vec::new(),
        }
    }
}
