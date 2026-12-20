//! 仕様の読み込み（`source` か `path`）、コマンドの一覧と選択、スコープの上書き。

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uso800_core::model::{CheckTarget, CommandKind, Model, ScopeSpec, SigScope};
use uso800_core::typeck;
use uso800_syntax::diag::SpanJson;
use uso800_syntax::{Diagnostic, DiagnosticJson, Parsed, Severity};

use crate::schema::DiagnosticObj;

/// ファイルを読めない（診断コード。docs にない拡張なので、決めたことの一覧に書く）。
pub const E_CANNOT_READ: &str = "E0001";
/// `source` も `path` も渡されていない、または両方ある。
pub const E_BAD_INPUT: &str = "E0002";
/// ソースが大きすぎる（16 MB を超える。Round 24）。
pub const E_TOO_LARGE: &str = "E0003";

/// 読み込んだ仕様。
pub struct Spec {
    /// 結果の `source.file`（`path` のときはそのパス、`source` のときは `<source>`）。
    pub file_name: String,
    pub source: String,
    pub parsed: Parsed,
    pub model: Model,
    /// 型検査の警告。
    pub warnings: Vec<Diagnostic>,
}

/// 仕様の読み込みの失敗（仕様のエラー。`isError` にはしない）。
pub struct SpecError {
    pub diagnostics: Vec<DiagnosticJson>,
}

/// 入力の指定が不正（`E0002`）の診断。
pub(crate) fn bad_input_diag(ja: String, en: String) -> DiagnosticJson {
    io_diag(E_BAD_INPUT, "<input>", ja, en)
}

fn io_diag(code: &str, file: &str, ja: String, en: String) -> DiagnosticJson {
    DiagnosticJson {
        code: code.to_string(),
        severity: Severity::Error,
        message: ja,
        message_en: en,
        span: SpanJson {
            file: file.to_string(),
            line: 1,
            col: 1,
            end_line: 1,
            end_col: 1,
        },
        expected: None,
        found: None,
        fix: None,
    }
}

/// 指定の診断（任意のコード。使い方の誤りなど）。
pub(crate) fn code_diag(code: &str, ja: String, en: String) -> DiagnosticJson {
    io_diag(code, "<input>", ja, en)
}

/// `source`（ソースそのもの）か `path`（ファイル）から、名前とテキストだけを読む（構文は見ない）。
pub fn read_text(source: Option<&str>, path: Option<&str>) -> Result<(String, String), SpecError> {
    let (file_name, text) = match (source, path) {
        (Some(s), None) => {
            if !uso800_core::source_file::text_within_limit(s) {
                let (ja, en) = uso800_core::source_file::too_large_message("source");
                return Err(SpecError {
                    diagnostics: vec![io_diag(E_TOO_LARGE, "<source>", ja, en)],
                });
            }
            ("<source>".to_string(), s.to_string())
        }
        (None, Some(p)) => match uso800_core::source_file::read_source_file(p) {
            Ok(text) => (p.to_string(), text),
            Err(uso800_core::source_file::SourceReadError::TooLarge) => {
                let (ja, en) =
                    uso800_core::source_file::too_large_message(&format!("ファイル {p}"));
                let en = en.replace("ファイル ", "file ");
                return Err(SpecError {
                    diagnostics: vec![io_diag(E_TOO_LARGE, p, ja, en)],
                });
            }
            Err(uso800_core::source_file::SourceReadError::Io(e)) => {
                return Err(SpecError {
                    diagnostics: vec![io_diag(
                        E_CANNOT_READ,
                        p,
                        format!("ファイル {p} を読めません: {e}"),
                        format!("cannot read file {p}: {e}"),
                    )],
                });
            }
        },
        (Some(_), Some(_)) => {
            return Err(SpecError {
                diagnostics: vec![io_diag(
                    E_BAD_INPUT,
                    "<input>",
                    "source と path は、どちらか一方だけを渡してください".to_string(),
                    "pass either `source` or `path`, not both".to_string(),
                )],
            });
        }
        (None, None) => {
            return Err(SpecError {
                diagnostics: vec![io_diag(
                    E_BAD_INPUT,
                    "<input>",
                    "source（仕様のテキスト）か path（ファイルのパス）が必要です".to_string(),
                    "`source` (spec text) or `path` (file path) is required".to_string(),
                )],
            });
        }
    };
    Ok((file_name, text))
}

/// `source`（ソースそのもの）か `path`（ファイル）から仕様を読む。
/// 読めないとき・構文や型の誤りがあるときは `SpecError`（診断つき）。警告だけなら `Spec`。
pub fn load_spec(source: Option<&str>, path: Option<&str>) -> Result<Spec, SpecError> {
    load_spec_with_inst(source, path, None)
}

/// `load_spec` に、外の JSON の部分インスタンス（`inst_from`。CLI の `--inst-from` と同じ中身。Round 31）を足したもの。
/// `inst` を書いていない `run`・`check` に、その部分インスタンスが付く。
pub fn load_spec_with_inst(
    source: Option<&str>,
    path: Option<&str>,
    inst_json: Option<&str>,
) -> Result<Spec, SpecError> {
    let (file_name, text) = read_text(source, path)?;
    let (text, loaded) = match inst_json {
        None => {
            let l = typeck::load(&file_name, &text);
            (text, l)
        }
        Some(j) => match typeck::load_with_inst_json(&file_name, &text, j) {
            Ok(x) => x,
            Err(msg) => {
                return Err(SpecError {
                    diagnostics: vec![code_diag(
                        "E0360",
                        format!("inst_from: {msg}"),
                        format!("inst_from: {msg}"),
                    )],
                });
            }
        },
    };
    let index = &loaded.parsed.line_index;
    let all: Vec<DiagnosticJson> = loaded
        .diagnostics
        .iter()
        .map(|d| d.to_json(index, &file_name))
        .collect();
    if loaded.has_errors() || loaded.model.is_none() {
        return Err(SpecError { diagnostics: all });
    }
    let warnings: Vec<Diagnostic> = loaded
        .diagnostics
        .iter()
        .filter(|d| !d.is_error())
        .cloned()
        .collect();
    let Some(model) = loaded.model else {
        return Err(SpecError { diagnostics: all });
    };
    Ok(Spec {
        file_name,
        source: text,
        parsed: loaded.parsed,
        model,
        warnings,
    })
}

impl Spec {
    /// 警告を含む、すべての診断。
    pub fn diagnostics_json(&self) -> Vec<DiagnosticJson> {
        self.warnings
            .iter()
            .map(|d| d.to_json(&self.parsed.line_index, &self.file_name))
            .collect()
    }
}

pub fn diag_objs(ds: &[DiagnosticJson]) -> Vec<DiagnosticObj> {
    ds.iter().map(DiagnosticObj::from_diag).collect()
}

// ---- コマンドの一覧 ----

/// コマンドの名前か番号。
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, PartialEq)]
#[serde(untagged)]
pub enum CommandRef {
    /// `check` と `run` を通した 0 からの番号。
    Index(usize),
    /// 表明の名前、`run` の名前、`deadlock`。
    Name(String),
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ScopeInfo {
    /// `for N` の N。
    pub default: Option<i64>,
    /// sig ごとのスコープ。
    pub per_sig: BTreeMap<String, i64>,
    /// `exactly` を付けた sig。
    pub exactly: Vec<String>,
    pub steps: Option<i64>,
    pub bits: Option<i64>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct CommandInfo {
    /// `check` と `run` を通した 0 からの番号（`check` の `command` に使える）。
    pub index: usize,
    /// `check` か `run`。
    pub kind: &'static str,
    pub name: Option<String>,
    /// `assert`（表明の名前を指定）・`inductive`（`check inductive`）・`deadlock`・`block`（`check { ... }`）・`pred`・`body`・`facts`（本体なしの run）。
    pub target: &'static str,
    pub scope: ScopeInfo,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct TestInfo {
    pub name: String,
    pub expect: &'static str,
    /// `assert P is … Q` のテストなら、関係（`sufficient`・`necessary`・`consistent`・`inconsistent`。Round 19）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation: Option<&'static str>,
    /// `test suite for 述語` の中のテストなら、その述語の名前（Round 19）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suite: Option<String>,
}

pub fn command_name(model: &Model, i: usize) -> Option<String> {
    match &model.commands[i].kind {
        CommandKind::Check(CheckTarget::Assert(a) | CheckTarget::Inductive(a)) => {
            Some(model.assert(*a).name.clone())
        }
        CommandKind::Check(CheckTarget::Deadlock) => Some("deadlock".to_string()),
        CommandKind::Check(CheckTarget::Block(_)) => None,
        CommandKind::Run { name, pred, .. } => name
            .clone()
            .or_else(|| pred.map(|p| model.pred(p).name.clone())),
    }
}

pub fn scope_info(model: &Model, s: &ScopeSpec) -> ScopeInfo {
    ScopeInfo {
        default: s.default,
        per_sig: s
            .per_sig
            .iter()
            .map(|x| (model.sig(x.sig).name.clone(), x.count))
            .collect(),
        exactly: s
            .per_sig
            .iter()
            .filter(|x| x.exactly)
            .map(|x| model.sig(x.sig).name.clone())
            .collect(),
        steps: s.steps,
        bits: s.bits,
    }
}

pub fn list_commands(model: &Model) -> Vec<CommandInfo> {
    (0..model.commands.len())
        .map(|i| {
            let c = &model.commands[i];
            let (kind, target) = match &c.kind {
                CommandKind::Check(CheckTarget::Assert(_)) => ("check", "assert"),
                CommandKind::Check(CheckTarget::Deadlock) => ("check", "deadlock"),
                CommandKind::Check(CheckTarget::Inductive(_)) => ("check", "inductive"),
                CommandKind::Check(CheckTarget::Block(_)) => ("check", "block"),
                CommandKind::Run { pred: Some(_), .. } => ("run", "pred"),
                CommandKind::Run { body: Some(_), .. } => ("run", "body"),
                CommandKind::Run { .. } => ("run", "facts"),
            };
            CommandInfo {
                index: i,
                kind,
                name: command_name(model, i),
                target,
                scope: scope_info(model, &c.scope),
            }
        })
        .collect()
}

/// `test` ツールが実行するもの（`test` に続けて `example`）の一覧。`example` は `expect` が `"example"`。
pub fn list_tests(model: &Model) -> Vec<TestInfo> {
    let examples = model.examples.iter().map(|x| TestInfo {
        name: x.name.clone(),
        expect: "example",
        relation: None,
        suite: x.suite.clone(),
    });
    model
        .tests
        .iter()
        .map(|t| TestInfo {
            name: t.name.clone(),
            expect: uso800_core::result::expect_str(t.expect),
            relation: t.relation.as_ref().map(|r| match r.kind {
                uso800_core::model::Relation::Sufficient => "sufficient",
                uso800_core::model::Relation::Necessary => "necessary",
                uso800_core::model::Relation::Consistent => "consistent",
                uso800_core::model::Relation::Inconsistent => "inconsistent",
            }),
            suite: t.suite.clone(),
        })
        .chain(examples)
        .collect()
}

/// 実行するコマンドの番号を決める。省くとすべて。
pub fn select_commands(model: &Model, cmd: Option<&CommandRef>) -> Result<Vec<usize>, String> {
    let list = || {
        list_commands(model)
            .iter()
            .map(|c| {
                format!(
                    "  {}: {} {}",
                    c.index,
                    c.kind,
                    c.name.clone().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    match cmd {
        None => Ok((0..model.commands.len()).collect()),
        Some(CommandRef::Index(i)) => {
            if *i < model.commands.len() {
                Ok(vec![*i])
            } else {
                Err(format!(
                    "コマンド番号 {i} はありません。あるのは次のとおりです:\n{}",
                    list()
                ))
            }
        }
        Some(CommandRef::Name(n)) => {
            if let Ok(i) = n.parse::<usize>() {
                return select_commands(model, Some(&CommandRef::Index(i)));
            }
            let hits: Vec<usize> = (0..model.commands.len())
                .filter(|&i| command_name(model, i).as_deref() == Some(n.as_str()))
                .collect();
            match hits.len() {
                1 => Ok(hits),
                0 => Err(format!(
                    "コマンド「{n}」はありません。あるのは次のとおりです:\n{}",
                    list()
                )),
                _ => Err(format!(
                    "「{n}」という名前のコマンドが複数あります。番号で指定してください:\n{}",
                    list()
                )),
            }
        }
    }
}

// ---- スコープの上書き ----

/// `check` の `bounds`。指定した項目だけ、ファイルのスコープを上書きする。
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct BoundsArg {
    /// 全 sig 共通の数（`for N` の N）。
    pub default: Option<i64>,
    /// 状態の数（時相の仕様）。
    pub steps: Option<i64>,
    /// 整数のビット幅。
    pub bits: Option<i64>,
    /// sig ごとのスコープ（`{ "Order": 3 }`）。
    pub scopes: Option<BTreeMap<String, i64>>,
}

/// コマンドのスコープに `ov` を重ねる。
pub fn apply_bounds(model: &mut Model, cmd: usize, ov: &BoundsArg) -> Result<(), String> {
    for (what, v) in [
        ("default", ov.default),
        ("steps", ov.steps),
        ("bits", ov.bits),
    ] {
        if v.is_some_and(|v| v < 0) {
            return Err(format!("bounds.{what} は 0 以上にしてください"));
        }
    }
    let mut per: Vec<(usize, i64)> = Vec::new();
    if let Some(m) = &ov.scopes {
        for (name, &n) in m {
            let Some(idx) = model.sigs.iter().position(|s| &s.name == name) else {
                // 候補は sig と enum の型の名前だけ（enum の値は sig だが、スコープの名前にはならない）
                let names: Vec<&str> = model
                    .sigs
                    .iter()
                    .filter(|s| s.enum_kind != Some(uso800_core::model::EnumKind::EnumValue))
                    .map(|s| s.name.as_str())
                    .collect();
                return Err(format!(
                    "bounds.scopes の「{name}」という sig はありません。あるのは: {}",
                    names.join("、")
                ));
            };
            if n < 0 {
                return Err(format!("bounds.scopes.{name} は 0 以上にしてください"));
            }
            per.push((idx, n));
        }
    }
    let sc = &mut model.commands[cmd].scope;
    if ov.default.is_some() {
        sc.default = ov.default;
    }
    if ov.steps.is_some() {
        sc.steps = ov.steps;
    }
    if ov.bits.is_some() {
        sc.bits = ov.bits;
    }
    for (idx, n) in per {
        let sig = uso800_core::model::SigId(idx as u32);
        match sc.per_sig.iter_mut().find(|x| x.sig == sig) {
            Some(x) => x.count = n,
            None => sc.per_sig.push(SigScope {
                sig,
                count: n,
                exactly: false,
            }),
        }
    }
    Ok(())
}
