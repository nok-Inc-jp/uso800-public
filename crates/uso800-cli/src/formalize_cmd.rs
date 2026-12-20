//! `uso800 formalize compare|draft|import`（形式化の手助け。docs/spec/formalize.md）
//!
//! 本体は `uso800_core::formalize`（MCP の `formalize_compare`・`formalize_draft`・`formalize_import` と同じもの）。

use std::process::ExitCode;

use serde_json::json;
use uso800_core::formalize::FormalizeIssue;
use uso800_core::formalize::compare::{CandidateSpec, CompareReport, compare};
use uso800_core::formalize::draft::{DraftReport, draft};
use uso800_core::formalize::import::{ImportFormat, ImportReport, import};
use uso800_core::requirements::{SpecIndex, sibling_spec_path};
use uso800_syntax::Severity;

use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str = "\
使い方:
  uso800 formalize compare <file.uso> [NAME ...] [--formula EXPR ...] [--for SCOPE] [--timeout SEC] [--json] [--plain]
  uso800 formalize draft   <X.requirements.md> [<X.uso>] [--out FILE] [--json] [--plain]
  uso800 formalize import  <schema.sql|schema.json> [--format sql|json] [--out FILE] [--json] [--plain]";

/// 候補・入力の誤り（E1201〜E1204・E1210・E1212）のときの終了コード。
const EXIT_INPUT_ERROR: u8 = 1;

pub fn run(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("compare") => run_compare(&args[1..]),
        Some("draft") => run_draft(&args[1..]),
        Some("import") => run_import(&args[1..]),
        _ => {
            eprintln!("uso800 formalize: サブコマンドは compare・draft・import です\n{USAGE}");
            ExitCode::from(EXIT_USAGE)
        }
    }
}

/// 共通のオプション読み。`values` は値をとるオプションの名前。
struct Parsed {
    files: Vec<String>,
    values: Vec<(String, String)>,
    json: bool,
    plain: bool,
}

fn parse(cmd: &str, args: &[String], values: &[&str]) -> Result<Parsed, ExitCode> {
    let mut p = Parsed {
        files: Vec::new(),
        values: Vec::new(),
        json: false,
        plain: false,
    };
    let mut i = 0;
    while i < args.len() {
        let s = args[i].as_str();
        let (key, inline) = match s.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (s, None),
        };
        match key {
            "--json" => p.json = true,
            "--plain" => p.plain = true,
            k if values.contains(&k) => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        match args.get(i) {
                            Some(v) => v.clone(),
                            None => {
                                eprintln!("uso800 formalize {cmd}: {k} には値が必要です\n{USAGE}");
                                return Err(ExitCode::from(EXIT_USAGE));
                            }
                        }
                    }
                };
                p.values.push((k.to_string(), v));
            }
            k if k.starts_with("--") => {
                eprintln!("uso800 formalize {cmd}: 知らないオプション {k}\n{USAGE}");
                return Err(ExitCode::from(EXIT_USAGE));
            }
            f => p.files.push(f.to_string()),
        }
        i += 1;
    }
    Ok(p)
}

impl Parsed {
    fn one(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

fn print_json(v: &serde_json::Value, cmd: &str) {
    match serde_json::to_string_pretty(v) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("uso800 formalize {cmd}: JSON にできません: {e}"),
    }
}

fn issue_lines(file: &str, issues: &[FormalizeIssue], out: &mut String) {
    for i in issues {
        let subject = i
            .subject
            .as_deref()
            .map_or(String::new(), |x| format!("{x}: "));
        let at = if i.line > 0 {
            format!("{file}:{}", i.line)
        } else {
            file.to_string()
        };
        out.push_str(&format!(
            "{at}: {}[{}]: {subject}{}\n",
            i.severity, i.code, i.message
        ));
    }
}

/// `--out` に書く（あるファイルは上書きしない）。
fn write_out(cmd: &str, path: &str, text: &str) -> Result<(), ExitCode> {
    if std::path::Path::new(path).exists() {
        eprintln!(
            "uso800 formalize {cmd}: {path} はもうあります（上書きしません。別の名前にするか、消してから実行してください）"
        );
        return Err(ExitCode::from(EXIT_USAGE));
    }
    std::fs::write(path, text).map_err(|e| {
        eprintln!("uso800 formalize {cmd}: {path} に書けません: {e}");
        ExitCode::from(EXIT_USAGE)
    })
}

// ---- compare ----

fn run_compare(args: &[String]) -> ExitCode {
    let p = match parse("compare", args, &["--formula", "--for", "--timeout"]) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let Some(file) = p.files.first().cloned() else {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    };
    let mut cands: Vec<CandidateSpec> = p.files[1..]
        .iter()
        .map(|n| CandidateSpec::Name(n.clone()))
        .collect();
    cands.extend(
        p.values
            .iter()
            .filter(|(k, _)| k == "--formula")
            .map(|(_, v)| CandidateSpec::Formula(v.clone())),
    );
    let timeout = match p.one("--timeout").map(crate::solve_cmd::parse_timeout) {
        None => None,
        Some(Ok(t)) => Some(t),
        Some(Err(e)) => {
            eprintln!("uso800 formalize compare: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let text = match crate::read_spec("formalize compare", &file) {
        Ok(t) => t,
        Err(c) => return c,
    };
    let r = compare(&file, &text, &cands, p.one("--for"), timeout);
    let code = if !r.diagnostics.is_empty() && !r.ok && r.issues.is_empty() {
        EXIT_SPEC_ERROR
    } else if !r.ok {
        EXIT_INPUT_ERROR
    } else {
        0
    };
    if p.json {
        print_json(
            &json!({
                "schema_version": uso800_core::result::SCHEMA_VERSION,
                "ok": r.ok,
                "candidates": r.candidates,
                "pairs": r.pairs,
                "groups": r.groups,
                "witnesses": r.witnesses,
                "scope": r.scope,
                "timed_out": r.timed_out,
                "issues": r.issues,
                "diagnostics": r.diagnostics,
            }),
            "compare",
        );
    } else {
        print!("{}", compare_text(&file, &r, p.plain));
    }
    ExitCode::from(code)
}

fn vacuity_text(v: &str) -> &'static str {
    match v {
        "ok" => "",
        "always_true_in_scope" => "（どの例でも真）",
        "never_true_in_scope" => "（どの例でも偽）",
        _ => "（空回りか分からない）",
    }
}

fn relation_text(a: &str, b: &str, rel: &str) -> String {
    match rel {
        "same_in_scope" => format!("{a} と {b} は、スコープの中では同じ意味"),
        "a_stronger" => format!("{a} は {b} より強い（{a} なら {b}。逆は成り立たない）"),
        "b_stronger" => format!("{b} は {a} より強い（{b} なら {a}。逆は成り立たない）"),
        "incomparable" => format!("{a} と {b} は、どちらも他方を含まない"),
        _ => format!("{a} と {b} の関係は、検査が終わらず分からない"),
    }
}

fn compare_text(file: &str, r: &CompareReport, plain: bool) -> String {
    let mut s = String::new();
    for d in &r.diagnostics {
        if d.severity == Severity::Error {
            s.push_str(&format!(
                "{}:{}:{}: error[{}]: {}\n",
                d.span.file, d.span.line, d.span.col, d.code, d.message
            ));
        }
    }
    issue_lines(file, &r.issues, &mut s);
    if !r.ok {
        s.push_str(if plain {
            "エラー: 候補を比べられませんでした\n"
        } else {
            "候補を比べられませんでした。上の誤りを直してください\n"
        });
        return s;
    }
    let scope = r
        .scope
        .as_deref()
        .map_or("既定のスコープ".to_string(), |x| format!("for {x}"));
    s.push_str(&format!("# 候補（{scope}）\n"));
    for c in &r.candidates {
        s.push_str(&format!(
            "  {} [{}]{}: {}\n",
            c.name,
            c.origin,
            vacuity_text(&c.vacuity),
            c.formula
        ));
    }
    s.push_str("\n# 関係\n");
    for p in &r.pairs {
        s.push_str(&format!("  {}\n", relation_text(&p.a, &p.b, &p.relation)));
    }
    for w in &r.witnesses {
        s.push_str(&format!(
            "\n# 例 {}（真: {} / 偽: {}）\n",
            w.index,
            if w.accepted_by.is_empty() {
                "なし".to_string()
            } else {
                w.accepted_by.join("・")
            },
            if w.rejected_by.is_empty() {
                "なし".to_string()
            } else {
                w.rejected_by.join("・")
            }
        ));
        let mut body = String::new();
        if let Some(res) = &w.result.result {
            if let Some(tr) = &res.trace {
                crate::solve_cmd::trace_text(tr, plain, &mut body);
            } else if let Some(inst) = &res.instance {
                crate::solve_cmd::instance_text(inst, &mut body);
            }
        }
        for line in body.lines() {
            s.push_str(&format!("  {line}\n"));
        }
        s.push_str(&format!("  → {}\n", w.question));
    }
    let n_groups = r.groups.len();
    s.push('\n');
    s.push_str(&match (n_groups, plain) {
        (1, true) => "OK: 候補はスコープの中ではすべて同じ意味です\n".to_string(),
        (1, false) => "候補はスコープの中ではすべて同じ意味です。どれを使っても同じです\n".to_string(),
        (n, true) => format!("候補の意味は {n} 通りに分かれます。分かれ目の例 {} 個\n", r.witnesses.len()),
        (n, false) => format!(
            "候補の意味は {n} 通りに分かれます。例 {} 個を見て、要件を満たすかを答えると、候補が絞れます\n",
            r.witnesses.len()
        ),
    });
    s
}

// ---- draft ----

fn run_draft(args: &[String]) -> ExitCode {
    let p = match parse("draft", args, &["--out"]) {
        Ok(p) => p,
        Err(c) => return c,
    };
    if p.files.is_empty() || p.files.len() > 2 {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    }
    let req_path = &p.files[0];
    let req_text = match crate::read_spec("formalize draft", req_path) {
        Ok(t) => t,
        Err(c) => return c,
    };
    // 仕様: 指定があればそれ、なければ隣の X.uso（あれば）
    let spec_path = p
        .files
        .get(1)
        .cloned()
        .or_else(|| sibling_spec_path(req_path).filter(|s| std::path::Path::new(s).exists()));
    let mut ix: Option<SpecIndex> = None;
    if let Some(sp) = &spec_path {
        let text = match crate::read_spec("formalize draft", sp) {
            Ok(t) => t,
            Err(c) => return c,
        };
        let loaded = uso800_core::typeck::load(sp, &text);
        if loaded.has_errors() {
            let mut parsed = loaded.parsed;
            parsed.diagnostics = loaded.diagnostics;
            for d in parsed.diagnostics_json() {
                if d.severity == Severity::Error {
                    eprintln!(
                        "{}:{}:{}: error[{}]: {}",
                        d.span.file, d.span.line, d.span.col, d.code, d.message
                    );
                }
            }
            eprintln!("uso800 formalize draft: 仕様 {sp} が読めないので、下書きを作れません");
            return ExitCode::from(EXIT_SPEC_ERROR);
        }
        ix = Some(SpecIndex::from_parsed(&loaded.parsed));
    }
    let r = draft(&req_text, ix.as_ref());
    if r.ok
        && let Some(out) = p.one("--out")
        && !r.text.is_empty()
        && let Err(c) = write_out("draft", out, &r.text)
    {
        return c;
    }
    if p.json {
        print_json(
            &json!({
                "schema_version": uso800_core::result::SCHEMA_VERSION,
                "ok": r.ok,
                "spec": spec_path,
                "text": r.text,
                "items": r.items,
                "existing": r.existing,
                "issues": r.issues,
                "requirement_issues": r.requirement_issues,
            }),
            "draft",
        );
    } else {
        // 下書きの本文だけを標準出力に（`> X.uso` でそのまま仕様になるように）。問題と結果の一言は標準エラーに
        let (text, notes) = draft_text(req_path, spec_path.as_deref(), &r, p.one("--out"), p.plain);
        print!("{text}");
        eprint!("{notes}");
    }
    ExitCode::from(if r.ok { 0 } else { EXIT_SPEC_ERROR })
}

fn draft_text(
    req_path: &str,
    spec: Option<&str>,
    r: &DraftReport,
    out: Option<&str>,
    plain: bool,
) -> (String, String) {
    let mut s = String::new();
    let mut text = String::new();
    for i in &r.requirement_issues {
        s.push_str(&format!(
            "{req_path}:{}: {}[{}]: {}\n",
            i.line, i.severity, i.code, i.message
        ));
    }
    if !r.ok {
        s.push_str("エラー: 要件の表が読めないので、下書きを作れません\n");
        return (text, s);
    }
    issue_lines(req_path, &r.issues, &mut s);
    if out.is_none() && !r.text.is_empty() {
        text.push_str(&r.text);
        text.push('\n');
    }
    let base = match spec {
        Some(sp) => format!("{sp} にない宣言 {} 個", r.items.len()),
        None => format!("宣言 {} 個", r.items.len()),
    };
    let dest = out.map_or(String::new(), |o| format!("を {o} に書きました"));
    s.push_str(&match (r.items.is_empty(), plain) {
        (true, true) => "OK: 足す宣言はありません\n".to_string(),
        (true, false) => "要件の名前は、もう全部仕様にあります。足す宣言はありません\n".to_string(),
        (false, true) => format!("OK: {base}の下書き{dest}\n"),
        (false, false) => format!(
            "{base}の下書き{dest}。本体を書いてください（assert はわざと偽にしてあります）\n"
        ),
    });
    (text, s)
}

// ---- import ----

fn run_import(args: &[String]) -> ExitCode {
    let p = match parse("import", args, &["--format", "--out"]) {
        Ok(p) => p,
        Err(c) => return c,
    };
    if p.files.len() != 1 {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    }
    let path = &p.files[0];
    let format = match p.one("--format") {
        Some(f) => match ImportFormat::parse(f) {
            Some(x) => x,
            None => {
                eprintln!("uso800 formalize import: --format は sql か json です: {f}\n{USAGE}");
                return ExitCode::from(EXIT_USAGE);
            }
        },
        None => match ImportFormat::guess(path) {
            Some(x) => x,
            None => {
                eprintln!(
                    "uso800 formalize import: 形式を決められません（.sql・.json 以外は --format sql|json を付けてください）\n{USAGE}"
                );
                return ExitCode::from(EXIT_USAGE);
            }
        },
    };
    let src = match crate::read_spec("formalize import", path) {
        Ok(t) => t,
        Err(c) => return c,
    };
    let origin = std::path::Path::new(path)
        .file_name()
        .map_or(path.clone(), |n| n.to_string_lossy().into_owned());
    let r = import(format, &src, &origin);
    if r.ok
        && let Some(out) = p.one("--out")
        && let Err(c) = write_out("import", out, &r.text)
    {
        return c;
    }
    if p.json {
        print_json(
            &json!({
                "schema_version": uso800_core::result::SCHEMA_VERSION,
                "ok": r.ok,
                "format": r.format,
                "text": r.text,
                "sigs": r.sigs,
                "issues": r.issues,
            }),
            "import",
        );
    } else {
        // 下書きの本文だけを標準出力に（`> X.uso` でそのまま仕様になるように）。問題と結果の一言は標準エラーに
        let (text, notes) = import_text(path, &r, p.one("--out"), p.plain);
        print!("{text}");
        eprint!("{notes}");
    }
    ExitCode::from(if r.ok { 0 } else { EXIT_INPUT_ERROR })
}

fn import_text(path: &str, r: &ImportReport, out: Option<&str>, plain: bool) -> (String, String) {
    let mut s = String::new();
    let mut text = String::new();
    issue_lines(path, &r.issues, &mut s);
    if !r.ok {
        s.push_str("エラー: 資料を読めませんでした\n");
        return (text, s);
    }
    if out.is_none() {
        text.push_str(&r.text);
        text.push('\n');
    }
    let n_sig = r.sigs.iter().filter(|x| x.kind == "sig").count();
    let n_enum = r.sigs.len() - n_sig;
    let dest = out.map_or(String::new(), |o| format!("を {o} に書きました"));
    s.push_str(&if plain {
        format!("OK: sig {n_sig} 個・enum {n_enum} 個の下書き{dest}\n")
    } else {
        format!(
            "sig {n_sig} 個・enum {n_enum} 個の下書き{dest}。値の列はコメントにしてあるので、検査に要るものだけ足してください\n"
        )
    });
    (text, s)
}
