//! 要件ファイル（`X.requirements.md`）の読み取りと、仕様（`X.uso`）との突き合わせ（`uso800 req check`）。
//!
//! 決まりは docs/spec/requirements.md の 1〜2 章。SAT は使わない（表明が成り立つかは `check` の仕事）。
//! CLI・MCP・hook が、ここの同じ関数を呼ぶ。

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use uso800_syntax::Parsed;
use uso800_syntax::ast::{Decl, DeclKind};

/// 要件の表の見出し（この順）。
pub const COLUMNS: [&str; 6] = ["ID", "要件", "種類", "仕様", "例", "観測"];

/// `種類` に書ける値。
pub const KINDS: [&str; 5] = ["構造", "操作", "安全性", "活性", "仮定"];

/// 要件の文に書くとあいまいになる語（E1009）。
pub const AMBIGUOUS_WORDS: [&str; 6] = [
    "適切に",
    "速やかに",
    "なるべく",
    "必要に応じて",
    "など",
    "等",
];

/// `等` の直前がこの字なら、`等` は別の言葉の一部（同等・平等・均等・対等・上等・下等・高等・低等・初等・特等・優等・劣等）。
/// あいまいな語の見本（`examples/requirements/ambiguous-words.json`）にも同じ字を書く。
pub const TOU_PART_BEFORE: &str = "同平均対上下高低初特優劣";

/// `等` の直後がこの字なら、`等` は別の言葉の一部（等しい・等価・等号・等分・等式・等質・等級・等幅）。
pub const TOU_PART_AFTER: &str = "しい価号分式質級幅";

/// 読み方の候補（日本語・英語）の並び。
pub type Readings = &'static [(&'static str, &'static str)];

/// 「または」の類の読み方。
const OR_READINGS: Readings = &[
    ("どちらか一方か、両方（`or`）", "either or both (`or`)"),
    (
        "どちらか一方だけ（排他）",
        "exactly one of them (exclusive or)",
    ),
];

/// 「すぐ」の類の読み方。
const SOON_READINGS: Readings = &[
    ("次の状態で（`after`）", "in the next state (`after`)"),
    (
        "いつか（`eventually`）",
        "at some later point (`eventually`)",
    ),
    (
        "決まった回数の遷移のうちに",
        "within a fixed number of steps",
    ),
];

/// 要件の文に書くと、式にしたときの読み方が分かれる語（E1012。ヒント）と、その読み方（日本語・英語）。
/// あいまいな語（E1009）と違い、言い換えなくてよい。どちらの読みで書いたかを決めて、
/// 読みが分かれたら `uso800 formalize compare` で候補を比べる（docs/spec/formalize.md の 2 章）。
/// 法令・規程の書き方（又は・若しくは・直ちに・遅滞なく・以内・いずれか）も同じに扱う。
pub const READING_WORDS: [(&str, Readings); 15] = [
    ("または", OR_READINGS),
    ("又は", OR_READINGS),
    ("若しくは", OR_READINGS),
    (
        "まで",
        &[
            (
                "その時点・値を含む（以下）",
                "inclusive (up to and including)",
            ),
            (
                "その時点・値を含まない（未満）",
                "exclusive (strictly before)",
            ),
        ],
    ),
    ("すぐ", SOON_READINGS),
    ("直ちに", SOON_READINGS),
    (
        "遅滞なく",
        &[
            (
                "いつか（`eventually`。上限はない）",
                "eventually (`eventually`, unbounded)",
            ),
            (
                "決まった回数の遷移のうちに",
                "within a fixed number of steps",
            ),
        ],
    ),
    (
        "以内",
        &[
            ("端を含む（`<=`）", "inclusive (`<=`)"),
            ("端を含まない（`<`）", "exclusive (`<`)"),
            (
                "期間なら、数え始め（初日・最初の状態）を数えるか",
                "for a period, whether the first day or state counts",
            ),
        ],
    ),
    (
        "いずれか",
        &[
            ("ちょうど 1 つ（`one`）", "exactly one (`one`)"),
            ("1 つ以上（`some`）", "one or more (`some`)"),
        ],
    ),
    (
        "必ず",
        &[
            (
                "いつも成り立つ（安全性。`always`）",
                "always holds (safety, `always`)",
            ),
            (
                "いつか起こる（活性。`eventually`。公平性が要ることがある）",
                "eventually happens (liveness, `eventually`; may need fairness)",
            ),
        ],
    ),
    (
        "同時に",
        &[
            ("同じ状態の中で", "within one state"),
            ("同じ 1 回の遷移（操作）で", "within one step of an action"),
        ],
    ),
    (
        "複数",
        &[
            ("2 つ以上（`#x >= 2`）", "two or more (`#x >= 2`)"),
            ("1 つ以上（`some x`）", "one or more (`some x`)"),
        ],
    ),
    (
        "だけ",
        &[
            (
                "その条件のときにしか起こせない（ガード。条件は必要条件）",
                "can happen only under the condition (a guard; necessary)",
            ),
            (
                "その条件なら起こせる（条件は必要十分）",
                "can happen exactly when the condition holds (necessary and sufficient)",
            ),
        ],
    ),
    (
        "のみ",
        &[
            (
                "その条件のときにしか起こせない（ガード。条件は必要条件）",
                "can happen only under the condition (a guard; necessary)",
            ),
            (
                "その条件なら起こせる（条件は必要十分）",
                "can happen exactly when the condition holds (necessary and sufficient)",
            ),
        ],
    ),
    (
        "いつか",
        &[
            (
                "有限の時間のうちに（`eventually`。上限はない）",
                "within finite time (`eventually`, unbounded)",
            ),
            (
                "決まった回数の遷移のうちに",
                "within a fixed number of steps",
            ),
        ],
    ),
];

/// 表の 1 行（読み取った要件）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Requirement {
    pub id: String,
    pub text: String,
    /// `構造`・`操作`・`安全性`・`活性`・`仮定`（表に書かれたまま）。
    pub kind: String,
    /// `仕様` の列（`,` で区切った項目。`fair pay` はそのまま）。
    pub spec: Vec<String>,
    /// `例` の列（`run 名前`・`test 名前`・`example 名前`）。
    pub examples: Vec<String>,
    pub observe: String,
    /// 要件の文が `[案]` で始まるか（まだ決まっていない）。
    pub draft: bool,
    /// 要件ファイルの行（1 から。JSON には出さない）。
    #[serde(skip)]
    pub line: usize,
}

/// 見つけた問題 1 件（E1001〜E1012）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReqIssue {
    pub code: String,
    /// `error`・`warning`（注意）・`info`（ヒント。E1012）。
    pub severity: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// 要件ファイルの行（1 から）。
    pub line: usize,
    pub message: String,
    pub message_en: String,
}

impl ReqIssue {
    /// ヒント（E1012）か。数えるときは注意と分ける。hook は残さない。
    pub fn is_info(&self) -> bool {
        self.severity == "info"
    }

    pub fn is_error(&self) -> bool {
        self.severity == "error"
    }
}

/// 読み取りと突き合わせの結果。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ReqReport {
    pub requirements: Vec<Requirement>,
    pub issues: Vec<ReqIssue>,
}

impl ReqReport {
    /// 要件の対応のエラー（E1001〜E1005）があるか。
    pub fn has_errors(&self) -> bool {
        self.issues.iter().any(ReqIssue::is_error)
    }

    /// 終了コードの元: `E1001`（読めない）があるか。
    pub fn unreadable(&self) -> bool {
        self.issues.iter().any(|i| i.code == "E1001")
    }
}

fn issue(
    code: &str,
    id: Option<&str>,
    line: usize,
    ja: impl Into<String>,
    en: impl Into<String>,
) -> ReqIssue {
    let n: u32 = code[1..].parse().unwrap_or(0);
    ReqIssue {
        code: code.to_string(),
        severity: if (1001..=1005).contains(&n) {
            "error"
        } else if n == 1012 {
            "info"
        } else {
            "warning"
        }
        .to_string(),
        id: id.map(String::from),
        line,
        message: ja.into(),
        message_en: en.into(),
    }
}

// ---- 仕様の索引 ----

/// 仕様の宣言の種類（名前から決める）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    /// `sig`・`enum`。
    Sig,
    Invariant,
    Pred,
    Action,
    Assert,
    /// `fun`・`let`（名前としては引ける。どの種類の要件にも数えない）。
    Other,
}

/// 突き合わせに使う、仕様の宣言の名前の索引。
#[derive(Clone, Debug, Default)]
pub struct SpecIndex {
    names: BTreeMap<String, BTreeSet<Class>>,
    has_init: bool,
    /// 公平性（`fair action`）を付けた操作の名前。
    fair_actions: BTreeSet<String>,
    runs: BTreeSet<String>,
    tests: BTreeSet<String>,
    examples: BTreeSet<String>,
    /// 仕様のファイルに書いた `assert`（名前・行）。順に並べる。
    asserts: Vec<(String, usize)>,
}

impl SpecIndex {
    /// 構文解析した仕様から作る。`open` したモジュールの宣言の名前も引けるが、`assert` の一覧には入れない。
    pub fn from_parsed(parsed: &Parsed) -> SpecIndex {
        let mut ix = SpecIndex::default();
        for d in &parsed.file.decls {
            ix.add(d, parsed, !d.imported);
        }
        ix
    }

    fn name(&mut self, n: &str, c: Class) {
        self.names.entry(n.to_string()).or_default().insert(c);
    }

    fn add(&mut self, d: &Decl, parsed: &Parsed, own: bool) {
        match &d.kind {
            DeclKind::Sig(s) => {
                for n in &s.names {
                    self.name(&n.text, Class::Sig);
                }
            }
            DeclKind::Enum(e) => self.name(&e.name.text, Class::Sig),
            DeclKind::Init(_) => self.has_init = true,
            DeclKind::Invariant { name, .. } => {
                if let Some(n) = name {
                    self.name(&n.text, Class::Invariant);
                }
            }
            DeclKind::Pred(p) => self.name(&p.name.text, Class::Pred),
            DeclKind::Fun(f) => self.name(&f.name.text, Class::Other),
            DeclKind::Macro(m) => self.name(&m.name.text, Class::Other),
            DeclKind::Action(a) => {
                self.name(&a.name.text, Class::Action);
                if a.fair.is_some() {
                    self.fair_actions.insert(a.name.text.clone());
                }
            }
            DeclKind::Assert { name, .. } => {
                self.name(&name.text, Class::Assert);
                if own {
                    let line = parsed.line_index.resolve(name.span).line;
                    self.asserts.push((name.text.clone(), line));
                }
            }
            DeclKind::RelAssert(r) => {
                if let Some(l) = &r.label {
                    self.name(&l.text, Class::Assert);
                    if own {
                        let line = parsed.line_index.resolve(l.span).line;
                        self.asserts.push((l.text.clone(), line));
                    }
                }
            }
            DeclKind::Run(r) => {
                if let Some(n) = &r.name {
                    self.runs.insert(n.text.clone());
                }
            }
            DeclKind::TestExpect(t) => {
                for c in &t.cases {
                    self.tests.insert(c.name.text.clone());
                }
            }
            DeclKind::Example(e) => {
                self.examples.insert(e.name.text.clone());
            }
            DeclKind::TestSuite(s) => {
                for it in &s.items {
                    self.add(it, parsed, own);
                }
            }
            DeclKind::Check(_)
            | DeclKind::Inst(_)
            | DeclKind::Option(_)
            | DeclKind::Module(_)
            | DeclKind::Refines(_)
            | DeclKind::Open(_) => {}
        }
    }

    fn classes(&self, n: &str) -> Option<&BTreeSet<Class>> {
        self.names.get(n)
    }

    /// 公平性の仮定（`fair action`）が 1 つでもあるか。
    pub fn has_fairness(&self) -> bool {
        !self.fair_actions.is_empty()
    }

    /// その名前の宣言（sig・述語・操作・assert など）があるか。
    pub fn has_name(&self, n: &str) -> bool {
        self.names.contains_key(n)
    }

    /// `init` の宣言があるか。
    pub fn has_init(&self) -> bool {
        self.has_init
    }

    /// その名前の `run`・`test`（test expect の項目）・`example` があるか（`kind` は `run`・`test`・`example`）。
    pub fn has_example(&self, kind: &str, n: &str) -> bool {
        match kind {
            "run" => self.runs.contains(n),
            "test" => self.tests.contains(n),
            _ => self.examples.contains(n),
        }
    }
}

// ---- 表の読み取り ----

/// 行を `|` で区切ったセル（前後の `|` は外す。`\|` はセルの中の `|`）。
fn split_cells(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cur.push('|');
                chars.next();
            }
            '|' => {
                cells.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    // 最後の `|` のあとが空なら、セルではない（行末の `|`）
    if !cur.trim().is_empty() || !t.trim_end().ends_with('|') {
        cells.push(cur.trim().to_string());
    }
    cells
}

fn is_separator(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|c| {
            let c = c.trim();
            !c.is_empty() && c.trim_matches(':').chars().all(|ch| ch == '-') && c.contains('-')
        })
}

/// `REQ-[A-Z0-9]+(-[A-Z0-9]+)*`。
pub fn valid_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("REQ-") else {
        return false;
    };
    !rest.is_empty()
        && rest.split('-').all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        })
}

/// `,`（`、`・`，` も）で区切った項目。前後の空白と、項目を囲む `` ` `` は外す。
fn split_list(cell: &str) -> Vec<String> {
    cell.split([',', '、', '，'])
        .map(|s| s.trim().trim_matches('`').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// `例` の項目 1 つ（`run 名前`・`test 名前`・`example 名前`）を、種類と名前に分ける。
pub(crate) fn parse_example(entry: &str) -> Option<(&str, &str)> {
    let mut it = entry.split_whitespace();
    let kind = it.next()?;
    let name = it.next()?;
    if it.next().is_some() || !matches!(kind, "run" | "test" | "example") {
        return None;
    }
    Some((kind, name.trim_matches('`')))
}

/// `仕様` の項目 1 つ。`fair 名前` は `(true, 名前)`。
pub(crate) fn parse_spec_entry(entry: &str) -> (bool, &str) {
    let mut it = entry.split_whitespace();
    match (it.next(), it.next(), it.next()) {
        (Some("fair"), Some(name), None) => (true, name.trim_matches('`')),
        _ => (false, entry),
    }
}

/// `## 要件` の下の表を読む。表が読めたら要件の一覧、読めなければ E1001。形の誤り（E1002・E1003）は `issues` に足す。
fn read_table(text: &str, issues: &mut Vec<ReqIssue>) -> (Vec<Requirement>, usize) {
    let lines: Vec<&str> = text.lines().collect();
    // コードブロックの外の `## 要件` を探す
    let mut in_fence = false;
    let mut heading = None;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && l.trim_end() == "## 要件" {
            heading = Some(i);
            break;
        }
    }
    let Some(h) = heading else {
        issues.push(issue(
            "E1001",
            None,
            1,
            "見出し `## 要件` が見つかりません（要件の表は、この見出しのすぐ下に書きます）",
            "heading `## 要件` not found (the requirements table goes right under it)",
        ));
        return (Vec::new(), 1);
    };
    // 見出しのあと、次の見出しまでのあいだで、最初の表を探す
    let mut start = None;
    let mut in_fence = false;
    for (i, l) in lines.iter().enumerate().skip(h + 1) {
        let t = l.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if t.starts_with('#') {
            break;
        }
        if t.starts_with('|') {
            start = Some(i);
            break;
        }
    }
    let Some(s) = start else {
        issues.push(issue(
            "E1001",
            None,
            h + 1,
            "`## 要件` の下に表が見つかりません",
            "no table found under `## 要件`",
        ));
        return (Vec::new(), h + 1);
    };
    let header_line = s + 1;
    let header = split_cells(lines[s]);
    if header != COLUMNS {
        issues.push(issue(
            "E1002",
            None,
            header_line,
            format!(
                "表の見出しが違います。次の列をこの順に書いてください: {}",
                COLUMNS.join(" | ")
            ),
            format!(
                "the table header is wrong; use these columns in this order: {}",
                COLUMNS.join(" | ")
            ),
        ));
    }
    let mut reqs: Vec<Requirement> = Vec::new();
    let mut first_line: BTreeMap<String, usize> = BTreeMap::new();
    let mut i = s + 1;
    // 区切り行
    if i < lines.len()
        && lines[i].trim_start().starts_with('|')
        && is_separator(&split_cells(lines[i]))
    {
        i += 1;
    }
    let mut rows = 0usize;
    while i < lines.len() && lines[i].trim_start().starts_with('|') {
        let ln = i + 1;
        rows += 1;
        let cells = split_cells(lines[i]);
        i += 1;
        if cells.len() != COLUMNS.len() {
            issues.push(issue(
                "E1002",
                None,
                ln,
                format!(
                    "行の列の数が違います（{} 列あるはずが {} 列）。セルの中の `|` は `\\|` と書きます",
                    COLUMNS.len(),
                    cells.len()
                ),
                format!(
                    "wrong number of columns ({} expected, {} found); write `|` inside a cell as `\\|`",
                    COLUMNS.len(),
                    cells.len()
                ),
            ));
            continue;
        }
        let id = cells[0].trim_matches('`').to_string();
        let mut bad = false;
        if !valid_id(&id) {
            issues.push(issue(
                "E1002",
                None,
                ln,
                format!("ID「{id}」の形が違います（`REQ-` で始まり、英大文字・数字・`-` だけ。例: REQ-ORD-01）"),
                format!("bad ID `{id}` (must look like REQ-ORD-01: `REQ-`, then A-Z, 0-9 and `-`)"),
            ));
            bad = true;
        }
        let kind = cells[2].clone();
        if !KINDS.contains(&kind.as_str()) {
            issues.push(issue(
                "E1002",
                Some(&id),
                ln,
                format!(
                    "種類「{kind}」を知りません。{} のどれかを書いてください",
                    KINDS.join("・")
                ),
                format!("unknown kind `{kind}`; use one of {}", KINDS.join(", ")),
            ));
            bad = true;
        }
        let examples = split_list(&cells[4]);
        for e in &examples {
            if parse_example(e).is_none() {
                issues.push(issue(
                    "E1002",
                    Some(&id),
                    ln,
                    format!("「例」の項目「{e}」の形が違います（`run 名前`・`test 名前`・`example 名前` のどれか）"),
                    format!("bad example entry `{e}` (use `run NAME`, `test NAME` or `example NAME`)"),
                ));
                bad = true;
            }
        }
        if cells[1].is_empty() {
            issues.push(issue(
                "E1002",
                Some(&id),
                ln,
                "「要件」の文が空です",
                "the requirement text is empty",
            ));
            bad = true;
        }
        if bad {
            continue;
        }
        if let Some(first) = first_line.get(&id) {
            issues.push(issue(
                "E1003",
                Some(&id),
                ln,
                format!("ID「{id}」が重なっています（最初は {first} 行目）"),
                format!("duplicate ID `{id}` (first defined on line {first})"),
            ));
        } else {
            first_line.insert(id.clone(), ln);
        }
        let draft = cells[1].starts_with("[案]");
        reqs.push(Requirement {
            id,
            text: cells[1].clone(),
            kind,
            spec: split_list(&cells[3]),
            examples,
            observe: cells[5].clone(),
            draft,
            line: ln,
        });
    }
    if rows == 0 {
        issues.push(issue(
            "E1001",
            None,
            header_line,
            "`## 要件` の下の表に、要件の行が 1 つもありません",
            "the table under `## 要件` has no rows",
        ));
    }
    (reqs, header_line)
}

/// 要件の文のあいまいな語（`AMBIGUOUS_WORDS` の順。同じ語は 1 回）。
pub fn ambiguous_words(text: &str) -> Vec<&'static str> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    for w in AMBIGUOUS_WORDS {
        let wc: Vec<char> = w.chars().collect();
        let mut hit = false;
        let mut i = 0;
        while i + wc.len() <= chars.len() {
            if chars[i..i + wc.len()] == wc[..] {
                if w == "等" {
                    // 「同等」「等しい」「等価」のような別の言葉の一部は、あいまいな語ではない
                    let prev = i.checked_sub(1).map(|p| chars[p]);
                    let next = chars.get(i + 1).copied();
                    let part_of_word = prev.is_some_and(|c| TOU_PART_BEFORE.contains(c))
                        || next.is_some_and(|c| TOU_PART_AFTER.contains(c));
                    if !part_of_word {
                        hit = true;
                    }
                } else {
                    hit = true;
                }
            }
            i += 1;
        }
        if hit {
            found.push(w);
        }
    }
    found
}

/// 要件の文の、読み方が分かれる語（出てきた順。同じ語は 1 回。`だけ` と `のみ` の両方があれば両方）。
pub fn reading_words(text: &str) -> Vec<(&'static str, Readings)> {
    let mut found: Vec<(usize, &'static str, Readings)> = READING_WORDS
        .iter()
        .filter_map(|(w, r)| {
            // 別の言葉の一部（「これまで」「すぐれた」「必ずしも」など）は数えない。数える所がなければ出さない
            text.match_indices(w)
                .find(|(at, _)| !part_of_other_word(text, *at, w))
                .map(|(at, _)| (at, *w, *r))
        })
        .collect();
    found.sort_by_key(|(at, _, _)| *at);
    found.into_iter().map(|(_, w, r)| (w, r)).collect()
}

/// 読み方が分かれる語 `w`（`text` の `at` バイト目から）が、別の言葉の一部か。
fn part_of_other_word(text: &str, at: usize, w: &str) -> bool {
    let before = &text[..at];
    let after = &text[at + w.len()..];
    match w {
        // これまで・それまで・あれまで・今まで・いままで（期間の言い方で、端の含み方の話ではない）
        // 条文の範囲（「第一号から第五号まで」「前条まで」）も、端の含み方の話ではない
        "まで" => [
            "これ", "それ", "あれ", "今", "いま", "号", "条", "項", "章", "節", "款",
        ]
        .iter()
        .any(|p| before.ends_with(p)),
        // すぐれた（優れた）・まっすぐ
        "すぐ" => after.starts_with('れ') || before.ends_with("まっ"),
        // 必ずしも（「いつも〜とは限らない」の意味）
        "必ず" => after.starts_with("しも"),
        // だけど・だけれど（逆接）・できるだけ（あいまいな語の話）
        "だけ" => {
            after.starts_with('ど') || after.starts_with("れど") || before.ends_with("できる")
        }
        // のみならず（「〜だけでなく」）
        // 「将来に向かってのみ」（さかのぼらない、の意味。条件の話ではない）
        "のみ" => after.starts_with("なら") || before.ends_with("向かって"),
        _ => false,
    }
}

/// 要件ファイルを読み、`spec`（読めた仕様の索引）があれば突き合わせる。
/// `spec` が `None` のときは、表の形と、仕様がなくても分かること（E1001〜E1003・E1008〜E1011）だけを調べる。
pub fn check_requirements(text: &str, spec: Option<&SpecIndex>) -> ReqReport {
    let mut issues = Vec::new();
    // 先頭の BOM（U+FEFF。Windows のエディタが付ける）は、内容ではない
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (reqs, header_line) = read_table(text, &mut issues);
    let mut referenced: BTreeSet<&str> = BTreeSet::new();
    for r in &reqs {
        let id = Some(r.id.as_str());
        let ln = r.line;
        let is_assumption = r.kind == "仮定";
        // 仕様・例の名前（E1004）と、種類との対応（E1005）
        if let Some(ix) = spec {
            let mut missing = false;
            let mut satisfied = false;
            for e in &r.spec {
                let (fair, name) = parse_spec_entry(e);
                if !fair {
                    referenced.insert(name);
                }
                let classes = if name == "init" && !fair {
                    // `init` は宣言の名前ではなく、`init` の宣言そのもの
                    if ix.has_init {
                        None
                    } else {
                        issues.push(issue(
                            "E1004",
                            id,
                            ln,
                            "「仕様」の `init` に対応する宣言が、仕様にありません",
                            "`init` in the spec column, but the spec has no `init` declaration",
                        ));
                        missing = true;
                        continue;
                    }
                } else {
                    match ix.classes(name) {
                        // `fair 名前` の名前が操作でない（sig・pred などの名前）ときも E1004（requirements.md の 8.2）。
                        // 公平性を付けられるのは操作だけなので、「その名前の操作がない」と言う
                        Some(c) if fair && !c.contains(&Class::Action) => {
                            issues.push(issue(
                                "E1004",
                                id,
                                ln,
                                format!("「仕様」の `fair {name}` の「{name}」は、仕様の中の操作ではありません（公平性は操作にだけ付けられます）"),
                                format!("`fair {name}` in the spec column: `{name}` is not an action in the spec (only actions can be fair)"),
                            ));
                            missing = true;
                            continue;
                        }
                        Some(c) => Some(c),
                        None => {
                            issues.push(issue(
                                "E1004",
                                id,
                                ln,
                                format!("「仕様」の名前「{name}」が、仕様の中にありません"),
                                format!("`{name}` in the spec column is not declared in the spec"),
                            ));
                            missing = true;
                            continue;
                        }
                    }
                };
                let ok = match (r.kind.as_str(), fair, classes) {
                    ("構造", false, None) => true, // init
                    ("構造", false, Some(c)) => {
                        c.contains(&Class::Sig)
                            || c.contains(&Class::Invariant)
                            || c.contains(&Class::Pred)
                    }
                    ("操作", false, Some(c)) => c.contains(&Class::Action),
                    ("安全性" | "活性", false, Some(c)) => c.contains(&Class::Assert),
                    ("仮定", false, None) => true, // init
                    ("仮定", false, Some(c)) => c.contains(&Class::Invariant),
                    ("仮定", true, Some(c)) => {
                        c.contains(&Class::Action) && ix.fair_actions.contains(name)
                    }
                    _ => false,
                };
                satisfied |= ok;
            }
            for e in &r.examples {
                if let Some((kind, name)) = parse_example(e) {
                    let set = match kind {
                        "run" => &ix.runs,
                        "test" => &ix.tests,
                        _ => &ix.examples,
                    };
                    if !set.contains(name) {
                        issues.push(issue(
                            "E1004",
                            id,
                            ln,
                            format!("「例」の「{e}」に対応する {kind} が、仕様の中にありません"),
                            format!(
                                "`{e}` in the example column: the spec has no {kind} named `{name}`"
                            ),
                        ));
                    }
                }
            }
            if !missing && !satisfied && !(r.draft && r.spec.is_empty()) {
                let (ja, en) = need_message(&r.kind, r.spec.is_empty());
                issues.push(issue("E1005", id, ln, ja, en));
            }
            if r.kind == "活性" && !ix.has_fairness() {
                issues.push(issue(
                    "E1006",
                    id,
                    ln,
                    "活性の要件ですが、仕様に公平性の仮定（`fair action`）が 1 つもありません。何も起きないまま続く実行があるので、「いつか起こる」は成り立たないかもしれません",
                    "liveness requirement, but the spec has no fairness assumption (`fair action`); an execution that never moves can violate \"eventually\"",
                ));
            }
        }
        if r.examples.is_empty() && !is_assumption {
            issues.push(issue(
                "E1008",
                id,
                ln,
                "「例」が空です。この要件を満たす例・破る例を 1 つは書いてください",
                "the example column is empty; add at least one example that satisfies or violates this requirement",
            ));
        }
        for w in ambiguous_words(&r.text) {
            issues.push(issue(
                "E1009",
                id,
                ln,
                format!("要件の文に、あいまいな語「{w}」があります。数・条件・名前で言い換えてください"),
                format!("the requirement text contains the vague word `{w}`; say it with a number, a condition or a name"),
            ));
        }
        for (w, readings) in reading_words(&r.text) {
            let ja = readings
                .iter()
                .map(|(j, _)| *j)
                .collect::<Vec<_>>()
                .join("・");
            let en = readings
                .iter()
                .map(|(_, e)| *e)
                .collect::<Vec<_>>()
                .join("; ");
            issues.push(issue(
                "E1012",
                id,
                ln,
                format!("要件の文の「{w}」は、式にすると読み方が分かれます（{ja}）。どちらで書いたかを決めてください。迷うなら uso800 formalize compare で候補を比べます"),
                format!("`{w}` in the requirement text can be formalized in more than one way ({en}); decide which, or compare candidates with uso800 formalize compare"),
            ));
        }
        if r.kind == "操作" && r.observe.is_empty() {
            issues.push(issue(
                "E1010",
                id,
                ln,
                "操作の要件で、「観測」が空です。実装のログに出す値を書いてください",
                "operation requirement with an empty observe column; name the values the implementation logs",
            ));
        }
        if r.draft && r.spec.is_empty() {
            issues.push(issue(
                "E1011",
                id,
                ln,
                "[案] の要件で、「仕様」が空です（まだ仕様に書いていません）",
                "draft requirement with an empty spec column (not written into the spec yet)",
            ));
        }
    }
    // どの要件からも指されていない assert（E1007）。表が読めていないときは言わない
    let readable = !issues.iter().any(|i| i.code == "E1001");
    if let (Some(ix), true) = (spec, readable) {
        for (name, line) in &ix.asserts {
            if !referenced.contains(name.as_str()) {
                issues.push(issue(
                    "E1007",
                    None,
                    header_line,
                    format!("仕様の assert「{name}」（仕様の {line} 行目）が、どの要件の「仕様」の列からも指されていません"),
                    format!("assert `{name}` (spec line {line}) is not referenced from any requirement"),
                ));
            }
        }
    }
    issues.sort_by_key(|i| (i.line, i.code.clone()));
    ReqReport {
        requirements: reqs,
        issues,
    }
}

fn need_message(kind: &str, empty: bool) -> (String, String) {
    let (need_ja, need_en) = match kind {
        "構造" => (
            "`invariant`・`init`・sig の名前・`pred` のどれか 1 つ以上",
            "at least one of `invariant`, `init`, a sig name or a `pred`",
        ),
        "操作" => ("`action` の名前 1 つ以上", "at least one `action` name"),
        "安全性" => ("`assert` の名前 1 つ以上", "at least one `assert` name"),
        "活性" => ("`assert` の名前 1 つ以上", "at least one `assert` name"),
        _ => (
            "`invariant`・`init`・`fair 名前`（公平性を付けた操作）のどれか 1 つ以上",
            "at least one of `invariant`, `init` or `fair NAME` (an action with a fairness assumption)",
        ),
    };
    let ja = if empty {
        format!("種類「{kind}」の要件ですが、「仕様」の列が空です。{need_ja}が必要です")
    } else {
        format!(
            "種類「{kind}」の要件には、「仕様」の列に{need_ja}が必要です（書いてある名前は、どれも合いません）"
        )
    };
    let en = if empty {
        format!(
            "this `{}` requirement has an empty spec column; it needs {need_en}",
            kind_en(kind)
        )
    } else {
        format!(
            "a `{}` requirement needs {need_en} in the spec column (none of the listed names fits)",
            kind_en(kind)
        )
    };
    (ja, en)
}

fn kind_en(kind: &str) -> &'static str {
    match kind {
        "構造" => "structure",
        "操作" => "operation",
        "安全性" => "safety",
        "活性" => "liveness",
        _ => "assumption",
    }
}

/// 要件ファイルの名前（`X.requirements.md`）から、対になる仕様の名前（`X.uso`）を決める。
pub fn sibling_spec_path(requirements_path: &str) -> Option<String> {
    let stem = requirements_path.strip_suffix(".requirements.md")?;
    if stem.is_empty() || stem.ends_with('/') {
        return None;
    }
    Some(format!("{stem}.uso"))
}

/// 仕様の名前（`X.uso`）から、対になる要件ファイルの名前（`X.requirements.md`）を決める。
pub fn sibling_requirements_path(spec_path: &str) -> Option<String> {
    let stem = spec_path.strip_suffix(".uso")?;
    if stem.is_empty() || stem.ends_with('/') {
        return None;
    }
    Some(format!("{stem}.requirements.md"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "\
enum S { A, B }
sig O { var s: one S }
init { all o: O | o.s = A }
action go[o: O] { o.s = A  o.s' = B }
assert Fin { always all o: O | o.s = B implies always o.s = B }
assert Other { always all o: O | some o.s }
test expect { t1: { some O } is sat }
run r1 { some O } for 2
";

    fn ix(src: &str) -> SpecIndex {
        let p = uso800_syntax::parse("t.uso", src);
        SpecIndex::from_parsed(&p)
    }

    fn table(rows: &[&str]) -> String {
        let mut s = String::from(
            "# t\n\n## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n",
        );
        for r in rows {
            s.push_str(r);
            s.push('\n');
        }
        s
    }

    fn codes(r: &ReqReport) -> Vec<&str> {
        r.issues.iter().map(|i| i.code.as_str()).collect()
    }

    #[test]
    fn reads_a_good_table() {
        let t = table(&["| REQ-A-01 | 始まりは A | 構造 | init | run r1 | |"]);
        let r = check_requirements(&t, Some(&ix(SPEC)));
        assert_eq!(r.requirements.len(), 1);
        let q = &r.requirements[0];
        assert_eq!(q.id, "REQ-A-01");
        assert_eq!(q.spec, vec!["init"]);
        assert_eq!(q.examples, vec!["run r1"]);
        assert_eq!(q.line, 7);
        assert!(!q.draft);
        assert!(r.issues.iter().all(|i| i.code == "E1007"), "{:?}", r.issues);
    }

    #[test]
    fn missing_heading_or_table_is_e1001() {
        for t in ["# x\n", "## 要件\n\nなし\n", "## 要件\n\n## 次\n| a |\n"] {
            let r = check_requirements(t, None);
            assert_eq!(codes(&r), vec!["E1001"], "{t}");
            assert!(r.unreadable());
        }
        // コードブロックの中の見出しは数えない
        let r = check_requirements("```\n## 要件\n| ID |\n```\n", None);
        assert_eq!(codes(&r), vec!["E1001"]);
    }

    #[test]
    fn broken_rows_are_e1002() {
        let t = table(&[
            "| REQ-1 | a | 構造 | init | | |",
            "| REQ-2 | a | 構造 | init |",
            "| req-3 | a | 構造 | init | | |",
            "| REQ-4 | a | 謎 | init | | |",
            "| REQ-5 | a | 構造 | init | foo bar | |",
        ]);
        let r = check_requirements(&t, None);
        let e1002 = r.issues.iter().filter(|i| i.code == "E1002").count();
        assert_eq!(e1002, 4, "{:?}", r.issues);
        assert_eq!(r.requirements.len(), 1);
        // 見出しの違い
        let r = check_requirements("## 要件\n\n| ID | 文 |\n|---|---|\n| REQ-1 | a |\n", None);
        assert!(codes(&r).contains(&"E1002"));
    }

    #[test]
    fn duplicate_ids_are_e1003() {
        let t = table(&[
            "| REQ-1 | a | 構造 | init | run r1 | |",
            "| REQ-1 | b | 構造 | init | run r1 | |",
        ]);
        let r = check_requirements(&t, Some(&ix(SPEC)));
        let d: Vec<_> = r.issues.iter().filter(|i| i.code == "E1003").collect();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].line, 8);
    }

    #[test]
    fn fair_on_a_non_action_is_e1004() {
        // `fair 名前` の名前が sig・assert のときは E1004（E1005 を重ねない）。公平性のない操作なら E1005
        let t = table(&[
            "| REQ-1 | a | 仮定 | fair O | run r1 | |",
            "| REQ-2 | a | 仮定 | fair Fin | run r1 | |",
            "| REQ-3 | a | 仮定 | fair go | run r1 | |",
        ]);
        let r = check_requirements(&t, Some(&ix(SPEC)));
        let by = |code: &str| -> Vec<String> {
            r.issues
                .iter()
                .filter(|i| i.code == code)
                .filter_map(|i| i.id.clone())
                .collect()
        };
        assert_eq!(by("E1004"), ["REQ-1", "REQ-2"], "{:?}", r.issues);
        assert_eq!(by("E1005"), ["REQ-3"], "{:?}", r.issues);
    }

    #[test]
    fn unknown_names_are_e1004() {
        let t = table(&[
            "| REQ-1 | a | 安全性 | Nope | run r1 | |",
            "| REQ-2 | a | 構造 | init | run nope, test t1, example e | |",
        ]);
        let r = check_requirements(&t, Some(&ix(SPEC)));
        let n = r.issues.iter().filter(|i| i.code == "E1004").count();
        assert_eq!(n, 3, "{:?}", r.issues);
        // 名前がないときは E1005 を重ねない
        assert!(!codes(&r).contains(&"E1005"));
        // init がない仕様
        let r = check_requirements(
            &table(&["| REQ-1 | a | 構造 | init | run r1 | |"]),
            Some(&ix("sig A {}\nrun r1 { some A }")),
        );
        assert!(codes(&r).contains(&"E1004"));
    }

    #[test]
    fn kind_mismatch_is_e1005() {
        let t = table(&[
            "| REQ-1 | a | 安全性 | go | run r1 | |",
            "| REQ-2 | a | 操作 | Fin | run r1 | x |",
            "| REQ-3 | a | 構造 | | run r1 | |",
            "| REQ-4 | a | 仮定 | fair go | | |",
            "| REQ-5 | a | 構造 | O | run r1 | |",
            "| REQ-6 | a | 仮定 | init | | |",
        ]);
        let r = check_requirements(&t, Some(&ix(SPEC)));
        let bad: Vec<&str> = r
            .issues
            .iter()
            .filter(|i| i.code == "E1005")
            .filter_map(|i| i.id.as_deref())
            .collect();
        // go は fair ではないので REQ-4 も合わない
        assert_eq!(
            bad,
            vec!["REQ-1", "REQ-2", "REQ-3", "REQ-4"],
            "{:?}",
            r.issues
        );
    }

    #[test]
    fn fair_assumption_matches_a_fair_action() {
        let spec = SPEC.replace("action go", "fair action go");
        let t = table(&["| REQ-1 | a | 仮定 | fair go | | |"]);
        let r = check_requirements(&t, Some(&ix(&spec)));
        assert!(!codes(&r).contains(&"E1005"), "{:?}", r.issues);
        assert!(ix(&spec).has_fairness());
    }

    #[test]
    fn notices() {
        let t = table(&[
            "| REQ-1 | いつか A になる | 活性 | Fin | run r1 | |",
            "| REQ-2 | 適切に処理する | 操作 | go | | |",
            "| REQ-3 | [案] あとで書く | 安全性 | | | |",
            "| REQ-4 | 値は同等で、等しい | 構造 | init | test t1 | |",
        ]);
        let r = check_requirements(&t, Some(&ix(SPEC)));
        let c = codes(&r);
        for want in ["E1006", "E1007", "E1008", "E1009", "E1010", "E1011"] {
            assert!(c.contains(&want), "{want}: {:?}", r.issues);
        }
        // 同等・等しい は あいまいな語ではない
        assert!(
            !r.issues
                .iter()
                .any(|i| i.code == "E1009" && i.id.as_deref() == Some("REQ-4")),
            "{:?}",
            r.issues
        );
        // Other が指されていない
        assert!(
            r.issues
                .iter()
                .any(|i| i.code == "E1007" && i.message.contains("Other"))
        );
        assert!(!r.has_errors(), "{:?}", r.issues);
    }

    #[test]
    fn without_spec_only_table_checks() {
        let t = table(&["| REQ-1 | なるべく速く | 操作 | go | | |"]);
        let r = check_requirements(&t, None);
        assert_eq!(codes(&r), vec!["E1008", "E1009", "E1010"]);
    }

    #[test]
    fn ids_and_sibling_paths() {
        assert!(valid_id("REQ-ORD-01"));
        assert!(valid_id("REQ-1"));
        assert!(!valid_id("REQ-"));
        assert!(!valid_id("REQ--1"));
        assert!(!valid_id("REQ-a"));
        assert!(!valid_id("XREQ-1"));
        assert_eq!(
            sibling_spec_path("d/order.requirements.md").as_deref(),
            Some("d/order.uso")
        );
        assert_eq!(sibling_spec_path("order.md"), None);
        assert_eq!(
            sibling_requirements_path("d/order.uso").as_deref(),
            Some("d/order.requirements.md")
        );
    }

    #[test]
    fn leading_bom_is_not_content() {
        // 見出しが 1 行目にあっても読める（B14）
        let t = table(&["| REQ-1 | a | 構造 | init | run r1 | |"]);
        let t = &t[t.find("## 要件").unwrap()..];
        let plain = check_requirements(t, Some(&ix(SPEC)));
        let bom = check_requirements(&format!("\u{feff}{t}"), Some(&ix(SPEC)));
        assert_eq!(bom.requirements.len(), 1);
        assert_eq!(plain, bom);
    }

    #[test]
    fn escaped_pipe_and_trailing_spaces() {
        let t = table(&["| REQ-1 | a \\| b | 構造 | init | run r1 | x |  "]);
        let r = check_requirements(&t, Some(&ix(SPEC)));
        assert_eq!(r.requirements[0].text, "a | b");
    }

    #[test]
    fn reading_words_are_hints() {
        let t = "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n| REQ-1 | 支払いは、未払いの注文にだけ、必ずできる | 操作 | pay | run p | 状態 |\n";
        let r = check_requirements(t, None);
        let hints: Vec<&ReqIssue> = r.issues.iter().filter(|i| i.code == "E1012").collect();
        assert_eq!(hints.len(), 2, "{:?}", r.issues);
        assert!(hints[0].message.contains("「だけ」") && hints[1].message.contains("「必ず」"));
        assert!(hints.iter().all(|i| i.is_info() && !i.is_error()));
        assert!(!r.has_errors());
        assert!(reading_words("注文は未払いで始まる").is_empty());
        // 別の言葉の一部は数えない
        for t in [
            "これまでの注文",
            "今までどおり",
            "すぐれた設計",
            "まっすぐ進む",
            "必ずしも出荷されない",
            "支払うだけど",
            "できるだけ早く",
            "注文のみならず品物も",
            // 条文の範囲・慣用の言い回し（本物の法令の条文で見つけた空振り）
            "第一号から第五号まで及び第七号に掲げる事項",
            "前条までの規定",
            "将来に向かってのみその効力を生ずる",
        ] {
            assert!(
                reading_words(t).is_empty(),
                "{t}: {:?}",
                reading_words(t).iter().map(|x| x.0).collect::<Vec<_>>()
            );
        }
        // 同じ文に、数える所と数えない所があれば数える
        assert_eq!(reading_words("これまでの注文は、月末まで残す").len(), 1);
        assert_eq!(reading_words("すぐれた注文は、すぐ出荷する").len(), 1);
        // 法令・規程の書き方も、かなの書き方と同じ読み方で知らせる
        for (t, w) in [
            ("借主は、返還の時期を定めなかったとき又は定めたとき", "又は"),
            ("貸主若しくは借主", "若しくは"),
            ("直ちにその旨を通知しなければならない", "直ちに"),
            ("遅滞なく、本人に通知しなければならない", "遅滞なく"),
            ("貸出期間は十四日以内とする", "以内"),
            ("次のいずれかに該当するとき", "いずれか"),
            ("借用物を受け取るまで、契約の解除をすることができる", "まで"),
        ] {
            let got: Vec<&str> = reading_words(t).iter().map(|x| x.0).collect();
            assert_eq!(got, vec![w], "{t}");
        }
        let or: Vec<_> = ["または", "又は", "若しくは"]
            .iter()
            .map(|w| READING_WORDS.iter().find(|x| x.0 == *w).unwrap().1)
            .collect();
        assert!(or.iter().all(|r| *r == or[0]));
    }
}
