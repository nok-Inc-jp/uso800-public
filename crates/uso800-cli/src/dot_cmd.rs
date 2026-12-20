//! `uso800 dot <result.json|-> [--index N] [--state N] [--theme FILE] [--project SIG[=ATOM]] [--dark] [--plain]`
//!
//! `--plain` は受け付けて何もしない（出力は DOT だけ。ほかのコマンドと同じ形で呼べるように。2026-12-01）
//!
//! 結果 JSON（`check` / `run` の `--json`）から Graphviz の DOT を作る。
//! 構造のインスタンスは原子（ノード）と関係（矢印）、トレースは `--state N` の状態の原子と関係。
//! 前の状態から変わった関係は赤の太線にする。結果 JSON を読むだけで、仕様や求解には触れない。
//!
//! Round 17: `--theme`（[`crate::dot_theme`]。sig の色・形・表示名・隠す、フィールドを辺か属性かなど）、
//! `--project SIG[=ATOM]`（射影。ある sig の原子ごとに図を分け、その原子を含む組だけを、その列を除いて見せる）、
//! `--dark`（暗い背景向けの色）。詳しくは `docs/spec/web.md` の 6〜7 章。

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::process::ExitCode;

use serde_json::Value;

use crate::dot_theme::{self, Theme};
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

const USAGE: &str = "使い方: uso800 dot <result.json|-> [--index N] [--state N] [--theme FILE] [--project SIG[=ATOM]]... [--dark] [--plain]";

/// 暗い背景の色（ブラウザの暗い表示と同じ）。
const BG_DARK: &str = "#14161a";
const TEXT_DARK: &str = "#e6e7ea";
const EDGE_DARK: &str = "#a0a7b3";
const HL_LIGHT: &str = "#d62728";
const HL_DARK: &str = "#ff6b6b";
const PALETTE_DARK: [&str; 8] = [
    "#2c4478", "#28553a", "#6a4a1a", "#5a2f58", "#235556", "#6b2f2f", "#56561f", "#413a73",
];

/// 射影の指定（`--project Sig` はその sig の全原子、`--project Sig=Atom` は 1 つ）。
#[derive(Clone, Debug)]
pub struct ProjectSpec {
    pub sig: String,
    pub atom: Option<String>,
}

/// 図の見た目と射影の指定。
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub theme: Theme,
    pub dark: bool,
    pub projects: Vec<ProjectSpec>,
}

/// sig ごとの塗りの色（巡回して使う）。
const PALETTE: [&str; 8] = [
    "#cfe2ff", "#d1f0d6", "#ffe5b4", "#f3d1f0", "#d6f0f0", "#f6d1d1", "#e4e4a8", "#d9d4f5",
];

pub fn run(args: &[String]) -> ExitCode {
    let mut file: Option<&str> = None;
    let mut index: usize = 0;
    let mut state: usize = 0;
    let mut opts = Options::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let (key, inline) = match a.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (a, None),
        };
        match key {
            "--dark" => opts.dark = true,
            // 出力は DOT だけなので、ほかのコマンドと同じ形で呼べるように受け付けて何もしない
            "--plain" if inline.is_none() => {}
            "--theme" | "--project" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        match args.get(i) {
                            Some(v) => v.clone(),
                            None => {
                                eprintln!("uso800 dot: {key} には値が必要です\n{USAGE}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                };
                if key == "--theme" {
                    match load_theme(&v) {
                        Ok(t) => opts.theme = t,
                        Err(e) => {
                            eprintln!("uso800 dot: {e}");
                            return ExitCode::from(EXIT_SPEC_ERROR);
                        }
                    }
                } else {
                    let (sig, atom) = match v.split_once('=') {
                        Some((a, b)) => (a.to_string(), Some(b.to_string())),
                        None => (v.clone(), None),
                    };
                    if sig.is_empty() || atom.as_deref() == Some("") {
                        eprintln!(
                            "uso800 dot: --project は SIG か SIG=ATOM の形です（{v}）\n{USAGE}"
                        );
                        return ExitCode::from(EXIT_USAGE);
                    }
                    if opts.projects.iter().any(|p| p.sig == sig) {
                        eprintln!("uso800 dot: --project {sig} は 1 回だけ指定できます");
                        return ExitCode::from(EXIT_USAGE);
                    }
                    opts.projects.push(ProjectSpec { sig, atom });
                }
            }
            "--index" | "--state" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        match args.get(i) {
                            Some(v) => v.clone(),
                            None => {
                                eprintln!("uso800 dot: {key} には値が必要です\n{USAGE}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                };
                let Ok(n) = v.parse::<usize>() else {
                    eprintln!("uso800 dot: {key} には 0 以上の整数が必要です（{v}）\n{USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                };
                if key == "--index" {
                    index = n;
                } else {
                    state = n;
                }
            }
            "-" => {
                if file.replace("-").is_some() {
                    eprintln!("uso800 dot: 入力は 1 つだけ指定してください\n{USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                }
            }
            s if s.starts_with("--") => {
                eprintln!("uso800 dot: 知らないオプション {s}\n{USAGE}");
                return ExitCode::from(EXIT_USAGE);
            }
            s => {
                if file.replace(s).is_some() {
                    eprintln!("uso800 dot: 入力は 1 つだけ指定してください\n{USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                }
            }
        }
        i += 1;
    }
    let Some(path) = file else {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_USAGE);
    };
    let text = if path == "-" {
        let mut s = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut s) {
            eprintln!("uso800 dot: 標準入力を読めません: {e}");
            return ExitCode::from(EXIT_USAGE);
        }
        s
    } else {
        match std::fs::read(path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                eprintln!("uso800 dot: {path} を読めません: {e}");
                return ExitCode::from(EXIT_USAGE);
            }
        }
    };
    let v: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("uso800 dot: JSON として読めません: {e}");
            return ExitCode::from(EXIT_SPEC_ERROR);
        }
    };
    match to_dot_with(&v, index, state, &opts) {
        Ok(s) => {
            print!("{s}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("uso800 dot: {e}");
            ExitCode::from(EXIT_SPEC_ERROR)
        }
    }
}

/// テーマの JSON ファイルを読む。警告（知らないキー）は標準エラーに出す。
fn load_theme(path: &str) -> Result<Theme, String> {
    let text = std::fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .map_err(|e| format!("テーマ {path} を読めません: {e}"))?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("テーマ {path} は JSON として読めません: {e}"))?;
    match Theme::parse(&v) {
        Ok((t, warnings)) => {
            for w in warnings {
                eprintln!("uso800 dot: テーマの警告: {w}");
            }
            Ok(t)
        }
        Err(es) => Err(format!(
            "テーマ {path} に誤りがあります:\n  {}",
            es.join("\n  ")
        )),
    }
}

/// 結果 JSON（1 つ、または配列）から DOT を作る（テーマなし・射影なし）。テスト用。
#[cfg(test)]
pub fn to_dot(v: &Value, index: usize, state: usize) -> Result<String, String> {
    to_dot_with(v, index, state, &Options::default())
}

/// 結果 JSON（1 つ、配列、または `check --all --json` の `{summary, results}`）から DOT を作る。
pub fn to_dot_with(
    v: &Value,
    index: usize,
    state: usize,
    opts: &Options,
) -> Result<String, String> {
    // `check --all --json` の `{schema_version, summary, results}` は、`results`（配列）を結果の列として読む
    let v = match v {
        Value::Object(o)
            if o.get("status").is_none() && o.get("results").is_some_and(Value::is_array) =>
        {
            &o["results"]
        }
        other => other,
    };
    let r = match v {
        Value::Array(xs) => xs.get(index).ok_or_else(|| {
            format!(
                "--index {index} の結果がありません（結果は {} 個です）",
                xs.len()
            )
        })?,
        other => other,
    };
    let body = r.get("result").filter(|b| !b.is_null());
    let status = r.get("status").and_then(Value::as_str).unwrap_or("?");
    if let Some(t) = body.and_then(|b| b.get("trace")) {
        return trace_dot(r, t, state, opts);
    }
    if let Some(inst) = body.and_then(|b| b.get("instance")) {
        let title = title_of(r, None);
        let atoms = atoms_of(inst);
        let rels = relations_of(inst);
        return render(&title, &atoms, &rels, &[], opts);
    }
    if r.get("ok").is_some() && r.get("status").is_none() {
        return Err("これは結果 JSON ではありません（構文チェックの結果です）".into());
    }
    Err(format!(
        "図にできるインスタンスがありません（status: {status}。反例・例が見つかった結果を指定してください）"
    ))
}

fn title_of(r: &Value, state: Option<(usize, usize, &str)>) -> String {
    let status = r.get("status").and_then(Value::as_str).unwrap_or("?");
    let cmd = r.get("command");
    let kind = cmd
        .and_then(|c| c.get("kind"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let name = cmd
        .and_then(|c| c.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut t = [kind, name]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    t.push_str(&format!(" ({status})"));
    if let Some((i, n, action)) = state {
        t.push_str(&format!("  state {i}/{}", n.saturating_sub(1)));
        if !action.is_empty() {
            t.push_str(&format!("  after {action}"));
        }
    }
    t.trim().to_string()
}

#[derive(Clone, Debug)]
struct Atom {
    id: String,
    sig: String,
    label: String,
    is_enum: bool,
    /// 入っている部分集合 sig（`sig B in A`。結果 JSON の `in`）。
    in_sigs: Vec<String>,
}

#[derive(Clone, Debug)]
struct Rel {
    name: String,
    /// 持ち主の sig（結果 JSON の `owner`）。テーマの `Owner.name` の指定に使う。
    owner: String,
    /// 列（`f: seq T`）か（結果 JSON の `seq`）。組は（持ち主, 添字, 要素）。
    seq: bool,
    tuples: Vec<Vec<String>>,
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn atoms_of(holder: &Value) -> Vec<Atom> {
    holder
        .get("atoms")
        .and_then(Value::as_array)
        .map(|xs| {
            xs.iter()
                .map(|a| Atom {
                    id: str_of(&a["id"]),
                    sig: str_of(&a["sig"]),
                    label: str_of(&a["label"]),
                    is_enum: a.get("enum").and_then(Value::as_bool).unwrap_or(false),
                    in_sigs: a
                        .get("in")
                        .and_then(Value::as_array)
                        .map(|xs| xs.iter().map(str_of).collect())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn tuples_of(v: &Value) -> Vec<Vec<String>> {
    v.as_array()
        .map(|ts| {
            ts.iter()
                .map(|t| {
                    t.as_array()
                        .map(|xs| xs.iter().map(str_of).collect())
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default()
}

fn relations_of(holder: &Value) -> Vec<Rel> {
    holder
        .get("relations")
        .and_then(Value::as_array)
        .map(|xs| {
            xs.iter()
                .map(|r| Rel {
                    name: str_of(&r["name"]),
                    owner: str_of(&r["owner"]),
                    seq: r.get("seq").and_then(Value::as_bool).unwrap_or(false),
                    tuples: tuples_of(&r["tuples"]),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// トレースの状態 `state` の関係（状態 0 の全体に、差分を順に当てる）と、直前の状態からの変化。
fn trace_dot(r: &Value, t: &Value, state: usize, opts: &Options) -> Result<String, String> {
    let states = t
        .get("states")
        .and_then(Value::as_array)
        .ok_or("トレースに states がありません")?;
    if state >= states.len() {
        return Err(format!(
            "--state {state} の状態がありません（状態は 0〜{} です）",
            states.len().saturating_sub(1)
        ));
    }
    let st = t.get("static").unwrap_or(&Value::Null);
    let atoms = atoms_of(st);
    let static_rels = relations_of(st);

    // 状態ごとの関係を、差分を当てながら作る
    let mut cur: Vec<Rel> = relations_of(&states[0]);
    let mut changed: BTreeMap<(String, Vec<String>), bool> = BTreeMap::new();
    for (k, s) in states.iter().enumerate().take(state + 1).skip(1) {
        changed.clear();
        for c in s
            .get("changes")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let name = str_of(&c["relation"]);
            if !cur.iter().any(|x| x.name == name) {
                cur.push(Rel {
                    name: name.clone(),
                    owner: str_of(&c["owner"]),
                    seq: false,
                    tuples: Vec::new(),
                });
            }
            let Some(rel) = cur.iter_mut().find(|x| x.name == name) else {
                continue;
            };
            for rm in tuples_of(&c["removed"]) {
                rel.tuples.retain(|x| *x != rm);
            }
            for ad in tuples_of(&c["added"]) {
                if !rel.tuples.contains(&ad) {
                    rel.tuples.push(ad.clone());
                }
                if k == state {
                    changed.insert((name.clone(), ad), true);
                }
            }
        }
    }
    let action = states[state]
        .get("action")
        .and_then(|a| a.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let loop_to = t.get("loop_to").and_then(Value::as_u64);
    let mut title = title_of(r, Some((state, states.len(), action)));
    if let Some(l) = loop_to
        && state + 1 == states.len()
    {
        title.push_str(&format!("  (next: state {l})"));
    }
    let mut rels = static_rels;
    rels.extend(cur);
    // 変化のあった関係の、変化した組を強調する印
    let marks: Vec<(String, Vec<String>)> = changed.into_keys().collect();
    render(&title, &atoms, &rels, &marks, opts)
}

/// DOT の文字列リテラル。
fn q(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

// ---------- 射影 ----------

/// sig の原子（その sig に属するもの、または部分集合 sig `in` に入っているもの）。
fn atoms_of_sig<'a>(atoms: &'a [Atom], sig: &str) -> Vec<&'a Atom> {
    atoms
        .iter()
        .filter(|a| a.sig == sig || a.in_sigs.iter().any(|s| s == sig))
        .collect()
}

/// 射影の影響を受ける関係（その sig の原子を含む組が 1 つでもある関係）。
fn affected_rels(rels: &[Rel], atoms: &[Atom], sig: &str) -> BTreeSet<String> {
    let ids: BTreeSet<&str> = atoms_of_sig(atoms, sig)
        .iter()
        .map(|a| a.id.as_str())
        .collect();
    rels.iter()
        .filter(|r| r.tuples.iter().flatten().any(|x| ids.contains(x.as_str())))
        .map(|r| r.name.clone())
        .collect()
}

/// 原子 `atom` への射影。影響を受ける関係は、`atom` を含む組だけを残し、`atom` の列を除く。
/// 影響を受けない関係はそのまま。列（`seq`）は、持ち主が `atom` なら添字ごとの 1 項の関係（`f[添字]`）にする。
fn project_rels(
    rels: &[Rel],
    affected: &BTreeSet<String>,
    atom: &str,
    labels: &BTreeMap<&str, &str>,
) -> Vec<Rel> {
    let mut out = Vec::new();
    for r in rels {
        if !affected.contains(&r.name) {
            out.push(r.clone());
            continue;
        }
        let mut plain: Vec<Vec<String>> = Vec::new();
        let mut by_index: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
        for t in &r.tuples {
            if r.seq && t.len() == 3 && t[0] == atom {
                let idx = labels.get(t[1].as_str()).copied().unwrap_or(t[1].as_str());
                by_index
                    .entry(idx.to_string())
                    .or_default()
                    .push(vec![t[2].clone()]);
            } else if t.iter().any(|x| x == atom) {
                let p: Vec<String> = t.iter().filter(|x| *x != atom).cloned().collect();
                if !p.is_empty() && !plain.contains(&p) {
                    plain.push(p);
                }
            }
        }
        out.push(Rel {
            name: r.name.clone(),
            owner: r.owner.clone(),
            seq: false,
            tuples: plain,
        });
        for (idx, tuples) in by_index {
            out.push(Rel {
                name: format!("{}[{}]", r.name, idx),
                owner: r.owner.clone(),
                seq: false,
                tuples,
            });
        }
    }
    out
}

/// 射影の指定を、原子の組の一覧（直積）にする。
fn expand_projections(
    atoms: &[Atom],
    specs: &[ProjectSpec],
) -> Result<Vec<Vec<(String, Atom)>>, String> {
    let mut combos: Vec<Vec<(String, Atom)>> = vec![Vec::new()];
    for sp in specs {
        let cands = atoms_of_sig(atoms, &sp.sig);
        if cands.is_empty() {
            let mut sigs: Vec<&str> = Vec::new();
            for a in atoms {
                if !sigs.contains(&a.sig.as_str()) {
                    sigs.push(&a.sig);
                }
            }
            return Err(format!(
                "--project {}: この sig の原子が結果にありません（原子がある sig: {}）",
                sp.sig,
                sigs.join(", ")
            ));
        }
        let chosen: Vec<&Atom> = match &sp.atom {
            None => cands,
            Some(name) => {
                let hit: Vec<&Atom> = cands
                    .iter()
                    .copied()
                    .filter(|a| a.label == *name || a.id == *name)
                    .collect();
                if hit.is_empty() {
                    return Err(format!(
                        "--project {}={name}: その原子がありません（{} の原子: {}）",
                        sp.sig,
                        sp.sig,
                        cands
                            .iter()
                            .map(|a| a.label.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                hit
            }
        };
        let mut next = Vec::new();
        for c in &combos {
            for a in &chosen {
                let mut n = c.clone();
                n.push((sp.sig.clone(), (*a).clone()));
                next.push(n);
            }
        }
        combos = next;
    }
    Ok(combos)
}

/// 射影があれば、原子の組ごとに 1 つずつ（`digraph` を並べて）、なければ 1 つ描く。
fn render(
    title: &str,
    atoms: &[Atom],
    rels: &[Rel],
    changed: &[(String, Vec<String>)],
    opts: &Options,
) -> Result<String, String> {
    if opts.projects.is_empty() {
        return Ok(graph(title, atoms, rels, changed, opts, &BTreeSet::new()));
    }
    let labels: BTreeMap<&str, &str> = atoms
        .iter()
        .map(|a| (a.id.as_str(), a.label.as_str()))
        .collect();
    let mut out = Vec::new();
    for combo in expand_projections(atoms, &opts.projects)? {
        let mut rs = rels.to_vec();
        let mut marks = changed.to_vec();
        let mut hidden = BTreeSet::new();
        let mut t = title.to_string();
        for (sig, atom) in &combo {
            let affected = affected_rels(&rs, atoms, sig);
            // 変化の印は、同じ関係として射影する
            let mut names: Vec<String> = Vec::new();
            for (n, _) in &marks {
                if !names.contains(n) {
                    names.push(n.clone());
                }
            }
            let mark_rels: Vec<Rel> = names
                .iter()
                .map(|n| Rel {
                    name: n.clone(),
                    owner: rs
                        .iter()
                        .find(|r| r.name == *n)
                        .map(|r| r.owner.clone())
                        .unwrap_or_default(),
                    seq: rs.iter().any(|r| r.name == *n && r.seq),
                    tuples: marks
                        .iter()
                        .filter(|(m, _)| m == n)
                        .map(|(_, t)| t.clone())
                        .collect(),
                })
                .collect();
            marks = project_rels(&mark_rels, &affected, &atom.id, &labels)
                .into_iter()
                .flat_map(|r| r.tuples.into_iter().map(move |t| (r.name.clone(), t)))
                .collect();
            rs = project_rels(&rs, &affected, &atom.id, &labels);
            for a in atoms_of_sig(atoms, sig) {
                hidden.insert(a.id.clone());
            }
            t.push_str(&format!("  [{sig} = {}]", atom.label));
        }
        out.push(graph(&t, atoms, &rs, &marks, opts, &hidden));
    }
    Ok(out.join("\n"))
}

// ---------- 描く ----------

/// 色の指定（`c0`〜`c7`・`#rrggbb`・なし）から塗りの色。`dark` なら暗い背景向けに。
fn fill_of(color: Option<&str>, default_idx: usize, dark: bool) -> String {
    let pal = |i: usize| {
        if dark {
            PALETTE_DARK[i % 8].to_string()
        } else {
            PALETTE[i % 8].to_string()
        }
    };
    match color {
        Some(c) => match dot_theme::palette_index(c) {
            Some(i) => pal(i),
            None if dark => dot_theme::mix(c, BG_DARK, 0.65),
            None => c.to_string(),
        },
        None => pal(default_idx),
    }
}

/// 塗りの上の文字の色（暗い背景は明るい字、明るい背景は黒か白のうち読みやすいほう）。
fn font_on(fill: &str, dark: bool) -> &'static str {
    if dark {
        return TEXT_DARK;
    }
    let l = dot_theme::luminance(fill);
    if (l + 0.05) / 0.05 >= 1.05 / (l + 0.05) {
        "#1a1a1a"
    } else {
        "#ffffff"
    }
}

/// 辺の色（パレット名は濃いほうの色を使う。暗い背景では文字の色に寄せて明るく）。
fn edge_color(color: &str, dark: bool) -> String {
    let base = match dot_theme::palette_index(color) {
        Some(i) => PALETTE_DARK[i].to_string(),
        None => color.to_string(),
    };
    if dark {
        dot_theme::mix(&base, TEXT_DARK, 0.35)
    } else {
        base
    }
}

fn graph(
    title: &str,
    atoms: &[Atom],
    rels: &[Rel],
    changed: &[(String, Vec<String>)],
    opts: &Options,
    hidden: &BTreeSet<String>,
) -> String {
    let theme = &opts.theme;
    let dark = opts.dark;
    let mut sigs: Vec<&str> = Vec::new();
    for a in atoms {
        if !sigs.contains(&a.sig.as_str()) {
            sigs.push(&a.sig);
        }
    }
    // 見えない原子（射影した sig・テーマで隠した sig）
    let invisible: BTreeSet<&str> = atoms
        .iter()
        .filter(|a| hidden.contains(&a.id) || theme.sig(&a.sig).hide)
        .map(|a| a.id.as_str())
        .collect();
    let label_of: BTreeMap<&str, &str> = atoms
        .iter()
        .map(|a| (a.id.as_str(), a.label.as_str()))
        .collect();
    let hl = if dark { HL_DARK } else { HL_LIGHT };
    let mut o = String::new();
    o.push_str("digraph uso800 {\n");
    o.push_str(&format!("  label={};\n  labelloc=t;\n", q(title)));
    if dark {
        o.push_str(&format!(
            "  bgcolor=\"{BG_DARK}\";\n  fontcolor=\"{TEXT_DARK}\";\n"
        ));
    }
    o.push_str("  rankdir=LR;\n  node [fontname=\"sans-serif\", fontsize=12");
    if dark {
        o.push_str(&format!(
            ", color=\"{EDGE_DARK}\", fontcolor=\"{TEXT_DARK}\""
        ));
    }
    o.push_str("];\n  edge [fontname=\"sans-serif\", fontsize=10");
    if dark {
        o.push_str(&format!(
            ", color=\"{EDGE_DARK}\", fontcolor=\"{EDGE_DARK}\""
        ));
    }
    o.push_str("];\n");
    // 1 項の関係（var sig の所属・射影で 1 項になった関係など）は、ノードのラベルに足す
    let mut unary: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in rels {
        for t in &r.tuples {
            if t.len() == 1 {
                unary
                    .entry(t[0].as_str())
                    .or_default()
                    .push(r.name.as_str());
            }
        }
    }
    // フィールドを属性として見せる（`as: attr`）: 持ち主の原子 → [(名前, 値の並び)]
    let mut attrs: BTreeMap<&str, Vec<(String, Vec<String>)>> = BTreeMap::new();
    for r in rels {
        let f = theme.field(&r.owner, &r.name);
        if !f.attr || f.hide {
            continue;
        }
        let mut per_owner: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        if r.seq {
            // 列は添字の順に並べて [a, b, c]
            let mut by_owner: BTreeMap<&str, Vec<(i64, &str)>> = BTreeMap::new();
            for t in r.tuples.iter().filter(|t| t.len() == 3) {
                let idx = label_of
                    .get(t[1].as_str())
                    .and_then(|l| l.parse::<i64>().ok())
                    .unwrap_or(0);
                by_owner
                    .entry(t[0].as_str())
                    .or_default()
                    .push((idx, label_of.get(t[2].as_str()).copied().unwrap_or(&t[2])));
            }
            for (own, mut v) in by_owner {
                v.sort();
                per_owner.insert(
                    own,
                    vec![format!(
                        "[{}]",
                        v.iter().map(|x| x.1).collect::<Vec<_>>().join(", ")
                    )],
                );
            }
        } else {
            for t in r.tuples.iter().filter(|t| t.len() >= 2) {
                let rest: Vec<&str> = t[1..]
                    .iter()
                    .map(|x| label_of.get(x.as_str()).copied().unwrap_or(x))
                    .collect();
                per_owner
                    .entry(t[0].as_str())
                    .or_default()
                    .push(rest.join("→"));
            }
        }
        for (own, vals) in per_owner {
            attrs.entry(own).or_default().push((f.name.clone(), vals));
        }
    }
    // 列（`f: seq T`）の添字の整数は、ノードにしない（列は `持ち主 -> 要素 [f[添字]]` の辺で表す）
    let has_seq = rels.iter().any(|r| r.seq);
    let non_seq_used: BTreeSet<&str> = rels
        .iter()
        .filter(|r| !r.seq)
        .flat_map(|r| r.tuples.iter().flatten().map(String::as_str))
        .collect();
    for a in atoms {
        if invisible.contains(a.id.as_str()) {
            continue;
        }
        if has_seq && a.sig == "Int" && !non_seq_used.contains(a.id.as_str()) {
            continue;
        }
        let st = theme.sig(&a.sig);
        let default_idx = sigs.iter().position(|s| *s == a.sig).unwrap_or(0);
        let fill = fill_of(st.color.as_deref(), default_idx, dark);
        let mut marks: Vec<String> = unary
            .get(a.id.as_str())
            .map(|v| v.iter().map(|s| s.to_string()).collect())
            .unwrap_or_default();
        marks.extend(a.in_sigs.iter().map(|s| theme.sig(s).name));
        let compact = a.is_enum || st.short;
        let mut label = if compact {
            escape_label(&a.label)
        } else {
            format!("{}\\n{}", escape_label(&a.label), escape_label(&st.name))
        };
        if !marks.is_empty() {
            label.push_str(&format!("\\n[{}]", escape_label(&marks.join(", "))));
        }
        for (name, vals) in attrs
            .get(a.id.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            label.push_str(&format!(
                "\\n{}",
                escape_label(&format!("{name}: {}", vals.join(", ")))
            ));
        }
        let default_shape = if a.is_enum { "ellipse" } else { "box" };
        let shape = st.shape.as_deref().unwrap_or(default_shape);
        let (shape_attr, style_attr) = match shape {
            "box" => ("box", "\"rounded,filled\""),
            "rect" => ("box", "filled"),
            other => (other, "filled"),
        };
        o.push_str(&format!(
            "  {} [label=\"{label}\", shape={shape_attr}, style={style_attr}, fillcolor={}",
            q(&a.id),
            q(&fill)
        ));
        if a.is_enum {
            o.push_str(", fontsize=10");
        }
        if st.color.is_some() || dark {
            o.push_str(&format!(", fontcolor={}", q(font_on(&fill, dark))));
        }
        o.push_str("];\n");
    }
    let mut hyper = 0;
    for r in rels {
        let f = theme.field(&r.owner, &r.name);
        if f.hide || f.attr {
            continue;
        }
        let custom = f.color.as_deref().map(|c| edge_color(c, dark));
        for t in &r.tuples {
            if t.iter().any(|x| invisible.contains(x.as_str())) {
                continue;
            }
            let is_changed = changed.iter().any(|(n, x)| *n == r.name && x == t);
            let mut style = String::new();
            if is_changed {
                style.push_str(&format!(
                    ", color=\"{hl}\", fontcolor=\"{hl}\", penwidth=2.5"
                ));
            } else {
                if let Some(c) = &custom {
                    style.push_str(&format!(", color=\"{c}\", fontcolor=\"{c}\""));
                }
                if f.style != "solid" {
                    style.push_str(&format!(", style={}", f.style));
                }
            }
            if r.seq && t.len() == 3 {
                o.push_str(&format!(
                    "  {} -> {} [label={}{style}];\n",
                    q(&t[0]),
                    q(&t[2]),
                    q(&format!(
                        "{}[{}]",
                        f.name,
                        label_of
                            .get(t[1].as_str())
                            .copied()
                            .unwrap_or(t[1].as_str())
                    ))
                ));
                continue;
            }
            match t.len() {
                0 | 1 => {}
                2 => o.push_str(&format!(
                    "  {} -> {} [label={}{style}];\n",
                    q(&t[0]),
                    q(&t[1]),
                    q(&f.name)
                )),
                _ => {
                    // 3 項以上は、関係のノードから各原子へ（位置を番号で示す）
                    hyper += 1;
                    let h = format!("rel#{hyper}");
                    o.push_str(&format!(
                        "  {} [label={}, shape=diamond, fontsize=10{style}];\n",
                        q(&h),
                        q(&f.name)
                    ));
                    for (k, x) in t.iter().enumerate() {
                        o.push_str(&format!(
                            "  {} -> {} [label=\"{}\", arrowhead=none{style}];\n",
                            q(&h),
                            q(x),
                            k + 1
                        ));
                    }
                }
            }
        }
    }
    o.push_str("}\n");
    o
}

/// `label="..."` の中に埋める文字列（引用符で囲まずにエスケープだけ）。
fn escape_label(s: &str) -> String {
    let q = q(s);
    q[1..q.len() - 1].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn instance_with_ternary_relation() {
        let v = json!({
            "status": "sat", "command": {"kind": "run", "name": "x"},
            "result": {"instance": {
                "atoms": [
                    {"id": "A$0", "sig": "A", "label": "A0"},
                    {"id": "B$0", "sig": "B", "label": "B0"},
                    {"id": "E$X", "sig": "E", "label": "X", "enum": true}
                ],
                "relations": [
                    {"name": "f", "owner": "A", "arity": 2, "tuples": [["A$0", "B$0"]]},
                    {"name": "g", "owner": "A", "arity": 3, "tuples": [["A$0", "B$0", "E$X"]]}
                ]
            }}
        });
        let d = to_dot(&v, 0, 0).unwrap();
        assert!(d.starts_with("digraph"));
        assert!(d.contains("\"A$0\" -> \"B$0\" [label=\"f\"]"));
        assert!(d.contains("shape=diamond"));
    }

    #[test]
    fn seq_relation_is_drawn_as_indexed_edges() {
        let v = json!({
            "status": "sat", "command": {"kind": "run", "name": "x"},
            "result": {"instance": {
                "atoms": [
                    {"id": "B$0", "sig": "Box", "label": "B0"},
                    {"id": "I$0", "sig": "Item", "label": "I0"},
                    {"id": "Int$0", "sig": "Int", "label": "0"},
                    {"id": "Int$1", "sig": "Int", "label": "1"}
                ],
                "relations": [
                    {"name": "items", "owner": "Box", "arity": 3, "seq": true,
                     "tuples": [["B$0", "Int$0", "I$0"], ["B$0", "Int$1", "I$0"]]}
                ]
            }}
        });
        let d = to_dot(&v, 0, 0).unwrap();
        assert!(d.contains("\"B$0\" -> \"I$0\" [label=\"items[0]\"]"), "{d}");
        assert!(d.contains("[label=\"items[1]\"]"), "{d}");
        assert!(!d.contains("diamond"), "{d}");
        assert!(!d.contains("\"Int$0\" [label"), "{d}");
    }

    /// 射影の題材: 注文の状態が時刻ごとに変わる（3 項の関係 `status: Order -> Status -> Time`）。
    fn timed() -> Value {
        json!({
            "status": "sat", "command": {"kind": "run", "name": "x"},
            "result": {"instance": {
                "atoms": [
                    {"id": "Order$0", "sig": "Order", "label": "O0"},
                    {"id": "Order$1", "sig": "Order", "label": "O1"},
                    {"id": "Item$0", "sig": "Item", "label": "I0"},
                    {"id": "Time$0", "sig": "Time", "label": "T0"},
                    {"id": "Time$1", "sig": "Time", "label": "T1"},
                    {"id": "Status$Open", "sig": "Status", "label": "Open", "enum": true},
                    {"id": "Status$Paid", "sig": "Status", "label": "Paid", "enum": true}
                ],
                "relations": [
                    {"name": "status", "owner": "Order", "arity": 3, "tuples": [
                        ["Order$0", "Status$Open", "Time$0"], ["Order$0", "Status$Paid", "Time$1"],
                        ["Order$1", "Status$Open", "Time$0"], ["Order$1", "Status$Open", "Time$1"]]},
                    {"name": "next", "owner": "Time", "arity": 2, "tuples": [["Time$0", "Time$1"]]},
                    {"name": "items", "owner": "Order", "arity": 2, "tuples": [["Order$0", "Item$0"]]}
                ]
            }}
        })
    }

    fn proj(sig: &str, atom: Option<&str>) -> Options {
        Options {
            projects: vec![ProjectSpec {
                sig: sig.into(),
                atom: atom.map(str::to_string),
            }],
            ..Options::default()
        }
    }

    #[test]
    fn projection_keeps_tuples_with_the_atom_minus_its_column() {
        let d = to_dot_with(&timed(), 0, 0, &proj("Time", Some("T0"))).unwrap();
        // status は T0 を含む組だけ、時刻の列を除いて 2 項になる
        assert!(
            d.contains("\"Order$0\" -> \"Status$Open\" [label=\"status\"]"),
            "{d}"
        );
        assert!(
            d.contains("\"Order$1\" -> \"Status$Open\" [label=\"status\"]"),
            "{d}"
        );
        assert_eq!(d.matches("[label=\"status\"]").count(), 2, "{d}");
        assert!(
            !d.contains("-> \"Status$Paid\""),
            "Paid へは T1 のときだけ: {d}"
        );
    }

    #[test]
    fn projection_drops_the_projected_sig_and_unaffected_relations_stay() {
        let d = to_dot_with(&timed(), 0, 0, &proj("Time", Some("T1"))).unwrap();
        assert!(
            !d.contains("\"Time$"),
            "射影した sig の原子は図に出ない: {d}"
        );
        assert!(
            d.contains("\"Order$0\" -> \"Status$Paid\" [label=\"status\"]"),
            "{d}"
        );
        assert!(
            d.contains("\"Order$1\" -> \"Status$Open\" [label=\"status\"]"),
            "{d}"
        );
        assert_eq!(d.matches("[label=\"status\"]").count(), 2, "{d}");
        assert!(
            !d.contains("\"Order$0\" -> \"Status$Open\" [label=\"status\"]"),
            "O0 は T1 では Paid: {d}"
        );
        // 関係のない items はそのまま
        assert!(
            d.contains("\"Order$0\" -> \"Item$0\" [label=\"items\"]"),
            "{d}"
        );
        // next（Time -> Time）は T1 を含む (T0, T1) から T1 の列を除いた 1 項 (T0)。T0 は隠れているので、ノードのラベルにも出ない
        assert!(d.contains("[Time = T1]"), "{d}");
    }

    #[test]
    fn projection_without_atom_makes_one_graph_per_atom() {
        let d = to_dot_with(&timed(), 0, 0, &proj("Time", None)).unwrap();
        assert_eq!(d.matches("digraph uso800 {").count(), 2, "{d}");
        assert!(
            d.contains("[Time = T0]") && d.contains("[Time = T1]"),
            "{d}"
        );
    }

    #[test]
    fn projection_to_unary_becomes_a_node_mark() {
        // Order に射影すると、status は (Status, Time) の 2 項、items は 1 項 (Item) になり、ノードの印になる
        let d = to_dot_with(&timed(), 0, 0, &proj("Order", Some("O0"))).unwrap();
        assert!(
            d.contains("\"Status$Open\" -> \"Time$0\" [label=\"status\"]"),
            "{d}"
        );
        assert!(
            d.contains("\"Item$0\" [label=\"I0\\nItem\\n[items]\""),
            "{d}"
        );
        assert!(!d.contains("\"Order$1\""), "{d}");
    }

    #[test]
    fn projection_errors_name_the_choices() {
        let e = to_dot_with(&timed(), 0, 0, &proj("Nope", None)).unwrap_err();
        assert!(e.contains("Nope") && e.contains("Order"), "{e}");
        let e = to_dot_with(&timed(), 0, 0, &proj("Time", Some("T9"))).unwrap_err();
        assert!(e.contains("T9") && e.contains("T0, T1"), "{e}");
    }

    #[test]
    fn two_projections_make_the_product() {
        let mut o = proj("Time", None);
        o.projects.push(ProjectSpec {
            sig: "Order".into(),
            atom: None,
        });
        let d = to_dot_with(&timed(), 0, 0, &o).unwrap();
        assert_eq!(d.matches("digraph uso800 {").count(), 4, "{d}");
    }

    #[test]
    fn theme_hides_renames_and_shows_fields_as_attributes() {
        let (theme, _) = Theme::parse(&json!({
            "sigs": {
                "Status": {"hide": true},
                "Order": {"name": "注文", "shape": "hexagon", "color": "#102030", "label": "short"},
                "Item": {"hide": true}
            },
            "fields": {"status": {"as": "attr", "name": "状態"}, "items": {"color": "#aa0000", "style": "dashed"}}
        })).unwrap();
        let o = Options {
            theme,
            ..Options::default()
        };
        let d = to_dot_with(&timed(), 0, 0, &o).unwrap();
        assert!(
            !d.contains("\"Status$Open\" ["),
            "隠した sig のノードは出ない: {d}"
        );
        assert!(!d.contains("\"Item$0\" ["), "{d}");
        assert!(
            !d.contains("[label=\"items\""),
            "隠した原子への辺は出ない: {d}"
        );
        assert!(
            !d.contains("[label=\"status\""),
            "属性にした関係は辺にしない: {d}"
        );
        assert!(d.contains("shape=hexagon"), "{d}");
        assert!(d.contains("fillcolor=\"#102030\""), "{d}");
        // 暗い色の上は白い字
        assert!(d.contains("fontcolor=\"#ffffff\""), "{d}");
        // 3 項の status は持ち主 → 残りを「→」でつないだ属性
        assert!(d.contains("状態: Open→T0, Paid→T1"), "{d}");
        assert!(!d.contains("注文"), "short は sig 名を出さない: {d}");
    }

    #[test]
    fn theme_edge_color_style_and_dark() {
        let (theme, _) = Theme::parse(&json!({
            "fields": {"items": {"color": "#aa0000", "style": "dashed", "name": "品"}}
        }))
        .unwrap();
        let o = Options {
            theme: theme.clone(),
            ..Options::default()
        };
        let d = to_dot_with(&timed(), 0, 0, &o).unwrap();
        assert!(
            d.contains("[label=\"品\", color=\"#aa0000\", fontcolor=\"#aa0000\", style=dashed]"),
            "{d}"
        );
        let o = Options {
            theme,
            dark: true,
            ..Options::default()
        };
        let d = to_dot_with(&timed(), 0, 0, &o).unwrap();
        assert!(d.contains("bgcolor=\"#14161a\""), "{d}");
        assert!(
            d.contains("fillcolor=\"#2c4478\"") || d.contains("fillcolor=\"#28553a\""),
            "暗い表示のパレット: {d}"
        );
        assert!(!d.contains("fillcolor=\"#cfe2ff\""), "{d}");
    }

    #[test]
    fn no_solution_is_an_error() {
        let v = json!({"status": "ok", "result": null});
        assert!(to_dot(&v, 0, 0).is_err());
    }

    #[test]
    fn array_index_out_of_range() {
        let v = json!([{"status": "ok", "result": null}]);
        assert!(to_dot(&v, 3, 0).unwrap_err().contains("--index 3"));
    }
}
