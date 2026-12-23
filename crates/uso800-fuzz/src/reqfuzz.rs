//! 要件ファイル（`X.requirements.md`）のファジング（docs/spec/selfcheck.md の 2.8）。
//!
//! - [`bases`] … 種（仕様と、その要件ファイル）
//! - [`gen_bytes`] … 要件ファイルの入力（バイト列）を作る生成器（表の作り方・文書の作り方・種の変異・バイト列の変異）
//! - [`check_bytes`] … 神託（panic しない・決定的・`line` が範囲の中・番号と重さの対応・要件と問題の整合）
//! - [`metamorphic`] … 意味を変えない書き換え（CRLF・空白の飾り・前に足す行・コードブロックの中の表・BOM）で結果が変わらないこと

use std::collections::BTreeSet;

use uso800_core::requirements::{
    COLUMNS, KINDS, ReqReport, SpecIndex, ambiguous_words, check_requirements, reading_words,
    valid_id,
};

use crate::oracle::guard;
use crate::rng::Rng;

/// 突き合わせの相手の仕様と、その要件ファイル（種）。
pub struct Base {
    pub name: &'static str,
    pub spec: String,
    pub req: String,
}

const MINI_SPEC: &str = "\
enum S { A, B }
sig O { var s: one S }
init { all o: O | o.s = A }
action go[o: O] { o.s = A  o.s' = B }
assert Fin { always all o: O | o.s = B implies always o.s = B }
assert Other { always all o: O | some o.s }
test expect { t1: { some O } is sat }
run r1 { some O } for 2
";

const MINI_REQ: &str = "\
# t

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-A-01 | 始まりは A | 構造 | init | run r1 | |
| REQ-A-02 | go は A から B にする | 操作 | go | test t1 | s |
| REQ-A-03 | B のままでいる | 安全性 | Fin | run r1 | |
| REQ-A-04 | いつか動く | 活性 | Other | | |
| REQ-A-05 | 動きは止まらない | 仮定 | fair go | | |
";

/// 種。`examples/requirements/` の 2 組と、小さな組。
pub fn bases() -> Vec<Base> {
    let root = crate::corpus::workspace_root().join("examples/requirements");
    let mut v = Vec::new();
    for (n, name) in [("lend", "lend"), ("order", "order")] {
        let spec = std::fs::read_to_string(root.join(format!("{n}.uso"))).unwrap_or_default();
        let req =
            std::fs::read_to_string(root.join(format!("{n}.requirements.md"))).unwrap_or_default();
        v.push(Base { name, spec, req });
    }
    v.push(Base {
        name: "mini",
        spec: MINI_SPEC.to_string(),
        req: MINI_REQ.to_string(),
    });
    v
}

/// 仕様の索引（読めない仕様なら `None`）。
pub fn index_of(spec: &str) -> Option<SpecIndex> {
    let p = uso800_syntax::parse("fuzz.uso", spec);
    if p.has_errors() {
        return None;
    }
    Some(SpecIndex::from_parsed(&p))
}

// ---- 生成 ----

/// 表のセルの種（種の要件ファイルの表から、列ごとに集める）。
struct Pool {
    cols: Vec<Vec<String>>,
}

fn pool_of(bases: &[Base]) -> Pool {
    let mut cols: Vec<Vec<String>> = vec![Vec::new(); 6];
    for b in bases {
        for l in b.req.lines() {
            if !l.starts_with("| REQ-") {
                continue;
            }
            let cells: Vec<&str> = l.trim().trim_matches('|').split('|').collect();
            if cells.len() != 6 {
                continue;
            }
            for (i, c) in cells.iter().enumerate() {
                cols[i].push(c.trim().to_string());
            }
        }
    }
    Pool { cols }
}

const NAMES: [&str; 22] = [
    "init",
    "Init",
    "pay",
    "ship",
    "borrow",
    "giveBack",
    "go",
    "Fin",
    "Other",
    "OneHolder",
    "ShippedIsFinal",
    "Order",
    "Book",
    "S",
    "r1",
    "t1",
    "startsEmpty",
    "SomeOrderShipped",
    "Nope",
    "名前",
    "a b",
    "`go`",
];

const SEPS: [&str; 8] = [", ", ",", "、", "，", ",,", ", ,", " , ", ",\t"];

const SENTENCES: [&str; 14] = [
    "注文は未払いで始まる",
    "適切に処理する",
    "なるべく速く、など",
    "同等で等しい",
    "[案] あとで書く",
    "［案］ 全角の案",
    "x [案] y",
    " [案]",
    "支払いは、未払いの注文にだけできる",
    "a \\| b",
    "a | b",
    "等",
    "必要に応じて速やかに",
    "🐙 emoji と\u{3000}全角の空白",
];

fn junk_cell(rng: &mut Rng, col: usize) -> String {
    match col {
        0 => rng
            .pick(&[
                "REQ-1",
                "req-1",
                "REQ-",
                "REQ--1",
                "REQ-A-b",
                "`REQ-9`",
                "REQ-１",
                "",
                "REQ-X Y",
                "REQ-0",
                "REQ-ORD-01",
                "REQ-ORD-01 ",
                "ID",
            ])
            .to_string(),
        1 => {
            let s = rng.pick(&SENTENCES).to_string();
            match rng.below(8) {
                0 => String::new(),
                1 => s.repeat(1 + rng.below(40)),
                2 => format!("{s}\u{7}\u{0}\u{1b}"),
                _ => s,
            }
        }
        2 => rng
            .pick(&[
                "構造",
                "操作",
                "安全性",
                "活性",
                "仮定",
                "",
                "構造 ",
                "構造,操作",
                "謎",
                "safety",
                "`構造`",
                "構造\u{3000}",
            ])
            .to_string(),
        3 => {
            let k = rng.below(5);
            let mut parts: Vec<String> = Vec::new();
            for _ in 0..k {
                parts.push(match rng.below(7) {
                    0 => format!("fair {}", rng.pick(&NAMES)),
                    1 => format!("fair  {}", rng.pick(&NAMES)),
                    2 => "fair".to_string(),
                    3 => format!("fair {} {}", rng.pick(&NAMES), rng.pick(&NAMES)),
                    4 => format!("`{}`", rng.pick(&NAMES)),
                    _ => rng.pick(&NAMES).to_string(),
                });
            }
            let mut s = String::new();
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    s.push_str(rng.pick(&SEPS));
                }
                s.push_str(p);
            }
            match rng.below(6) {
                0 => s.push(','),
                1 => s.insert(0, ','),
                _ => {}
            }
            s
        }
        4 => {
            let k = rng.below(4);
            let mut s = String::new();
            for i in 0..k {
                if i > 0 {
                    s.push_str(rng.pick(&SEPS));
                }
                s.push_str(match rng.below(10) {
                    0 => "run",
                    1 => "runr1",
                    2 => "run a b",
                    3 => "RUN r1",
                    4 => "test `t1`",
                    5 => "test t1",
                    6 => "run r1",
                    7 => "example e",
                    8 => "test startsEmpty",
                    _ => "x",
                });
            }
            s
        }
        _ => rng
            .pick(&["", "s", "注文の状態", "a\\|b", "x".repeat(300).as_str()])
            .to_string(),
    }
}

fn cell(rng: &mut Rng, pool: &Pool, col: usize) -> String {
    if rng.one_in(3) {
        junk_cell(rng, col)
    } else {
        let c = &pool.cols[col];
        if c.is_empty() {
            junk_cell(rng, col)
        } else {
            rng.pick(c).clone()
        }
    }
}

fn pad(rng: &mut Rng) -> &'static str {
    match rng.below(8) {
        0 => "",
        1 => "  ",
        2 => "\t",
        3 => "\u{3000}",
        4 => " \u{3000} ",
        _ => " ",
    }
}

fn row_line(rng: &mut Rng, pool: &Pool) -> String {
    let mut cells: Vec<String> = (0..6).map(|c| cell(rng, pool, c)).collect();
    match rng.below(20) {
        0 => {
            cells.pop();
        }
        1 => cells.push(rng.pick(&NAMES).to_string()),
        2 => {
            let i = rng.below(cells.len());
            cells.remove(i);
        }
        3 => {
            let i = rng.below(cells.len());
            cells[i].push_str(" | extra");
        }
        4 => cells.swap(rng.below(6), rng.below(6)),
        5 => cells.clear(),
        _ => {}
    }
    let (lead, tail) = (rng.below(12), rng.below(10));
    let bar = |r: &mut Rng| if r.one_in(30) { "｜" } else { "|" };
    let mut s = String::new();
    if lead == 0 {
        // 先頭の `|` なし（表の行ではなくなる）
    } else {
        s.push_str(if lead == 1 { "｜" } else { "|" });
    }
    for (i, c) in cells.iter().enumerate() {
        if i > 0 {
            s.push_str(bar(rng));
        }
        s.push_str(pad(rng));
        s.push_str(c);
        s.push_str(pad(rng));
    }
    match tail {
        0 => {}
        1 => s.push('｜'),
        2 => {
            s.push('|');
            s.push_str("  ");
        }
        _ => s.push('|'),
    }
    if rng.one_in(40) {
        s.push_str("   ");
    }
    s
}

fn header_line(rng: &mut Rng) -> String {
    let mut cols: Vec<String> = COLUMNS.iter().map(|c| (*c).to_string()).collect();
    match rng.below(14) {
        0 => cols.swap(1, 2),
        1 => {
            cols.pop();
        }
        2 => cols[3] = "仕様 ".to_string() + "の名前",
        3 => cols.push("備考".to_string()),
        4 => cols[0] = "id".to_string(),
        5 => cols[1] = "要　件".to_string(),
        _ => {}
    }
    format!("| {} |", cols.join(" | "))
}

fn separator_line(rng: &mut Rng) -> Option<String> {
    match rng.below(10) {
        0 => None,
        1 => Some("|---|---|".to_string()),
        2 => Some("| :-- | :-: | --: | --- | --- | --- |".to_string()),
        3 => Some("|--|--|--|--|--|--|--|".to_string()),
        4 => Some("| - | - | - | - | - | - |".to_string()),
        5 => Some("|:|:|:|:|:|:|".to_string()),
        _ => Some("|---|---|---|---|---|---|".to_string()),
    }
}

fn table_lines(rng: &mut Rng, pool: &Pool, rows: usize, valid_ids: bool) -> Vec<String> {
    let mut v = vec![if rng.one_in(8) {
        header_line(rng)
    } else {
        format!("| {} |", COLUMNS.join(" | "))
    }];
    if let Some(s) = separator_line(rng) {
        v.push(s);
    }
    for i in 0..rows {
        if rng.one_in(60) {
            v.push(String::new()); // 表の途中の空行
        }
        let mut l = row_line(rng, pool);
        if valid_ids && rows > 100 {
            // 巨大な表は、ID をほぼ重ならない形にする
            l = l.replacen("REQ-", &format!("REQ-N{i}-"), 1);
        }
        v.push(l);
    }
    v
}

fn prose(rng: &mut Rng) -> String {
    rng.pick(&[
        "# 要件の見本",
        "これは説明です。",
        "## 用語集",
        "- 項目 1",
        "> 引用 | と | 縦線",
        "| a | b |",
        "|---|---|",
        "",
        "## 決まっていないこと",
        "```",
        "~~~",
        "###",
        "#タグ",
        "\u{3000}\u{3000}",
        "<!-- ## 要件 -->",
    ])
    .to_string()
}

fn heading(rng: &mut Rng) -> Option<String> {
    match rng.below(30) {
        0 => None,
        1 => Some("## 要件 ".to_string()),
        2 => Some("##要件".to_string()),
        3 => Some("## 要件\u{3000}".to_string()),
        4 => Some("### 要件".to_string()),
        5 => Some("##\u{3000}要件".to_string()),
        6 => Some("  ## 要件".to_string()),
        7 => Some("## 要件一覧".to_string()),
        8 => Some("## 要件\t".to_string()),
        _ => Some("## 要件".to_string()),
    }
}

fn eol(rng: &mut Rng) -> &'static str {
    match rng.below(10) {
        0 => "\r\n",
        1 => "\r",
        _ => "\n",
    }
}

/// 表の作り方から、1 つの文書を作る。
fn build_doc(rng: &mut Rng, pool: &Pool) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    if rng.one_in(2) {
        lines.push("# 見本".to_string());
        lines.push(String::new());
    }
    // 前の飾り
    for _ in 0..rng.below(4) {
        match rng.below(6) {
            0 => {
                // コードブロックの中の表（閉じる・閉じない）
                let f = if rng.one_in(3) { "~~~" } else { "```" };
                lines.push(f.to_string());
                lines.push("## 要件".to_string());
                {
                    let k = rng.below(3);
                    lines.extend(table_lines(rng, pool, k, false));
                }
                if !rng.one_in(6) {
                    lines.push(f.to_string());
                }
            }
            1 => {
                lines.push("## 要件".to_string());
                lines.push("なし".to_string());
                lines.push(String::new());
            }
            _ => lines.push(prose(rng)),
        }
    }
    let rows = match rng.below(100) {
        0 => 0,
        1 => 3000,
        2..=9 => 1 + rng.below(30),
        _ => 1 + rng.below(8),
    };
    if let Some(h) = heading(rng) {
        lines.push(h);
    }
    for _ in 0..rng.below(3) {
        lines.push(if rng.one_in(6) {
            prose(rng)
        } else {
            String::new()
        });
    }
    lines.extend(table_lines(rng, pool, rows, true));
    // あとの飾り
    for _ in 0..rng.below(4) {
        match rng.below(5) {
            0 => {
                lines.push(String::new());
                lines.push("## 要件".to_string());
                lines.push(String::new());
                {
                    let k = rng.below(3);
                    lines.extend(table_lines(rng, pool, k, false));
                }
            }
            1 => {
                let k = rng.below(3);
                lines.extend(table_lines(rng, pool, k, false));
            }
            _ => lines.push(prose(rng)),
        }
    }
    lines
}

fn join(rng: &mut Rng, lines: &[String]) -> String {
    let e = eol(rng);
    let mut s = String::new();
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            s.push_str(if rng.one_in(80) { eol(rng) } else { e });
        }
        s.push_str(l);
    }
    if !rng.one_in(5) {
        s.push_str(e);
    }
    s
}

/// 種の要件ファイルを、行・列・名前の単位で壊す。
fn mutate_seed(rng: &mut Rng, text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for _ in 0..1 + rng.below(4) {
        if lines.is_empty() {
            lines.push(String::new());
        }
        let n = lines.len();
        match rng.below(12) {
            0 => {
                lines.remove(rng.below(n));
            }
            1 => {
                let i = rng.below(n);
                lines.insert(i, lines[i].clone());
            }
            2 => lines.swap(rng.below(n), rng.below(n)),
            3 => {
                // 行の中の 2 つの列を入れ替える
                let i = rng.below(n);
                let mut cells: Vec<String> = lines[i].split('|').map(str::to_string).collect();
                if cells.len() > 3 {
                    let (a, b) = (
                        1 + rng.below(cells.len() - 2),
                        1 + rng.below(cells.len() - 2),
                    );
                    cells.swap(a, b);
                    lines[i] = cells.join("|");
                }
            }
            4 => {
                // 名前を 1 文字変える
                let i = rng.below(n);
                let mut cs: Vec<char> = lines[i].chars().collect();
                if !cs.is_empty() {
                    let j = rng.below(cs.len());
                    cs[j] = *rng.pick(&['a', 'Z', '0', '-', ',', '|', ' ', '\u{3000}', 'ー', '`']);
                    lines[i] = cs.into_iter().collect();
                }
            }
            5 => {
                let i = rng.below(n);
                lines.insert(i, prose(rng));
            }
            6 => {
                let i = rng.below(n);
                lines[i] = lines[i].replacen('|', "｜", 1 + rng.below(3));
            }
            7 => {
                let i = rng.below(n);
                lines[i] = lines[i].replace(" | ", "\t|\t");
            }
            8 => {
                let i = rng.below(n);
                lines[i].push_str(" | 余り");
            }
            9 => {
                let i = rng.below(n);
                let cut = lines[i].chars().count() / (1 + rng.below(3));
                lines[i] = lines[i].chars().take(cut).collect();
            }
            10 => {
                // 行を 2 つにつなぐ
                let i = rng.below(n);
                if i + 1 < n {
                    let next = lines.remove(i + 1);
                    lines[i].push_str(&next);
                }
            }
            _ => {
                // 表の行の ID を、別の行と同じにする（ID の重なり）
                let ids: Vec<String> = lines
                    .iter()
                    .filter(|l| l.starts_with("| REQ-"))
                    .filter_map(|l| l.split('|').nth(1).map(|x| x.trim().to_string()))
                    .collect();
                if let Some(id) = ids.first() {
                    let i = rng.below(n);
                    if lines[i].starts_with("| REQ-") {
                        let cur = lines[i].split('|').nth(1).unwrap_or("").trim().to_string();
                        lines[i] = lines[i].replacen(&cur, id, 1);
                    }
                }
            }
        }
    }
    join(rng, &lines)
}

/// 要件ファイルの入力（バイト列）。
pub fn gen_bytes(rng: &mut Rng, bases: &[Base]) -> (usize, Vec<u8>) {
    let pool = pool_of(bases);
    let bi = rng.below(bases.len());
    let text = match rng.below(10) {
        0..=3 => {
            let d = build_doc(rng, &pool);
            join(rng, &d)
        }
        4..=7 => mutate_seed(rng, &bases[bi].req),
        8 => {
            // 種そのまま（変換だけ）
            bases[bi].req.clone()
        }
        _ => {
            // 全体がでたらめ
            let n = rng.below(400);
            (0..n)
                .map(|_| {
                    *rng.pick(&[
                        '|', '\n', '\r', ' ', '#', '`', '-', ':', '要', '件', '\u{3000}', '｜',
                        'R', 'E', 'Q', '1', ',', '[', '案', ']', '\t', '\u{0}', '\u{feff}', '\\',
                    ])
                })
                .collect()
        }
    };
    let mut text = text;
    // 全体の変換
    match rng.below(14) {
        0 => text.insert(0, '\u{feff}'),
        1 => text = text.replace('\n', "\r\n"),
        2 => text = text.replace('\n', "\n\n"),
        3 => text.push_str(&"x".repeat(100_000)),
        4 => text = text.replace('\n', "\u{2028}"),
        5 => text.insert_str(0, "\u{feff}## 要件\n"),
        _ => {}
    }
    let mut bytes = text.into_bytes();
    // バイト列の壊れ
    if rng.one_in(10) && !bytes.is_empty() {
        let i = rng.below(bytes.len());
        match rng.below(5) {
            0 => bytes[i] = 0xff,
            1 => bytes.insert(i, 0xc3),
            2 => bytes.truncate(i),
            3 => drop(bytes.splice(i..i, [0xe3, 0x81])),
            _ => drop(bytes.splice(i..i, *b"\xed\xa0\x80")),
        }
    }
    (bi, bytes)
}

// ---- 神託 ----

fn nlines(text: &str) -> usize {
    text.lines().count().max(1)
}

fn issue_key(r: &ReqReport) -> Vec<(String, Option<String>, usize, String)> {
    r.issues
        .iter()
        .map(|i| (i.code.clone(), i.id.clone(), i.line, i.message.clone()))
        .collect()
}

/// 突き合わせの結果の整合（`spec` があるときは、その索引）。問題の説明の一覧。
pub fn check_report(text: &str, r: &ReqReport, with_spec: bool) -> Vec<String> {
    let mut p = Vec::new();
    let n = nlines(text);
    let known: BTreeSet<&str> = [
        "E1001", "E1002", "E1003", "E1004", "E1005", "E1006", "E1007", "E1008", "E1009", "E1010",
        "E1011", "E1012",
    ]
    .into();
    for i in &r.issues {
        if !known.contains(i.code.as_str()) {
            p.push(format!("知らない番号 {}", i.code));
        }
        let want = if matches!(
            i.code.as_str(),
            "E1001" | "E1002" | "E1003" | "E1004" | "E1005"
        ) {
            "error"
        } else if i.code == "E1012" {
            "info"
        } else {
            "warning"
        };
        if i.severity != want {
            p.push(format!(
                "{} の重さが {}（{want} のはず）",
                i.code, i.severity
            ));
        }
        if i.line < 1 || i.line > n {
            p.push(format!(
                "{} の line {} が範囲（1..={n}）の外",
                i.code, i.line
            ));
        }
        if i.message.is_empty() || i.message_en.is_empty() {
            p.push(format!("{} のメッセージが空", i.code));
        }
        if !with_spec && matches!(i.code.as_str(), "E1004" | "E1005" | "E1006" | "E1007") {
            p.push(format!("仕様なしで {} が出た", i.code));
        }
    }
    let sorted = r
        .issues
        .windows(2)
        .all(|w| (w[0].line, &w[0].code) <= (w[1].line, &w[1].code));
    if !sorted {
        p.push("issues が (line, code) の順でない".to_string());
    }
    let e1001 = r.issues.iter().filter(|i| i.code == "E1001").count();
    if e1001 > 0 && !r.requirements.is_empty() {
        p.push("E1001 なのに要件がある".to_string());
    }
    if e1001 > 1 {
        p.push(format!("E1001 が {e1001} 件"));
    }
    // 要件の整合
    let mut last_line = 0;
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut dups = 0;
    for q in &r.requirements {
        if !valid_id(&q.id) {
            p.push(format!("不正な ID {:?} が要件に入った", q.id));
        }
        if !KINDS.contains(&q.kind.as_str()) {
            p.push(format!("不正な種類 {:?} が要件に入った", q.kind));
        }
        if q.text.is_empty() {
            p.push("文が空の要件が入った".to_string());
        }
        if q.line < 1 || q.line > n || q.line <= last_line {
            p.push(format!(
                "要件 {} の行 {} が範囲の外か順でない",
                q.id, q.line
            ));
        }
        last_line = q.line;
        if !seen.insert(q.id.as_str()) {
            dups += 1;
        }
        if q.draft != q.text.starts_with("[案]") {
            p.push(format!("{} の draft が文と合わない", q.id));
        }
        // 要件ごとの注意（仕様がなくても決まるもの）
        let has = |code: &str| {
            r.issues.iter().any(|i| {
                i.code == code && i.id.as_deref() == Some(q.id.as_str()) && i.line == q.line
            })
        };
        if has("E1008") != (q.examples.is_empty() && q.kind != "仮定") {
            p.push(format!("{} の E1008 が「例」の空と合わない", q.id));
        }
        if has("E1010") != (q.kind == "操作" && q.observe.is_empty()) {
            p.push(format!("{} の E1010 が「観測」の空と合わない", q.id));
        }
        if has("E1011") != (q.draft && q.spec.is_empty()) {
            p.push(format!("{} の E1011 が [案] と空の仕様に合わない", q.id));
        }
        let amb = r
            .issues
            .iter()
            .filter(|i| {
                i.code == "E1009" && i.id.as_deref() == Some(q.id.as_str()) && i.line == q.line
            })
            .count();
        if amb != ambiguous_words(&q.text).len() {
            p.push(format!("{} の E1009 の数 {amb} が語の数と合わない", q.id));
        }
        let reading = r
            .issues
            .iter()
            .filter(|i| {
                i.code == "E1012" && i.id.as_deref() == Some(q.id.as_str()) && i.line == q.line
            })
            .count();
        if reading != reading_words(&q.text).len() {
            p.push(format!(
                "{} の E1012 の数 {reading} が語の数と合わない",
                q.id
            ));
        }
    }
    let e1003 = r.issues.iter().filter(|i| i.code == "E1003").count();
    if e1003 != dups {
        p.push(format!("E1003 が {e1003} 件、重なった ID が {dups} 件"));
    }
    p
}

/// 1 つの入力（バイト列）に、全部の神託をかける。
pub fn check_bytes(spec: &str, ix: Option<&SpecIndex>, bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes).into_owned();
    let mut p = Vec::new();
    let t = text.clone();
    let run = |ix: Option<&SpecIndex>| {
        guard("req", &t, || {
            let a = check_requirements(&t, ix);
            let b = check_requirements(&t, ix);
            (a, b)
        })
    };
    let none = match run(None) {
        Ok(x) => x,
        Err(e) => return vec![format!("panic（仕様なし）: {e}")],
    };
    if none.0 != none.1 {
        p.push("決定的でない（仕様なし）".to_string());
    }
    p.extend(check_report(&text, &none.0, false));
    let Some(ix) = ix else {
        let _ = spec;
        return p;
    };
    let with = match run(Some(ix)) {
        Ok(x) => x,
        Err(e) => {
            p.push(format!("panic（仕様あり）: {e}"));
            return p;
        }
    };
    if with.0 != with.1 {
        p.push("決定的でない（仕様あり）".to_string());
    }
    p.extend(check_report(&text, &with.0, true));
    // 仕様のあるなしで変わらないもの
    if none.0.requirements != with.0.requirements {
        p.push("仕様のあるなしで、読み取った要件が変わる".to_string());
    }
    let indep = |c: &str| {
        matches!(
            c,
            "E1001" | "E1002" | "E1003" | "E1008" | "E1009" | "E1010" | "E1011" | "E1012"
        )
    };
    let a: Vec<_> = issue_key(&with.0)
        .into_iter()
        .filter(|k| indep(&k.0))
        .collect();
    if a != issue_key(&none.0) {
        p.push("仕様に関わらない問題が、仕様のあるなしで変わる".to_string());
    }
    // JSON にできる
    if serde_json::to_string(&with.0).is_err() {
        p.push("JSON にできない".to_string());
    }
    p
}

// ---- 意味を変えない書き換え ----

/// 結果の比べ方: 要件・問題が同じ（行は `shift` だけずれる）。
fn same(a: &ReqReport, b: &ReqReport, shift: usize) -> bool {
    let ra: Vec<_> = a
        .requirements
        .iter()
        .map(|q| {
            (
                q.id.clone(),
                q.text.clone(),
                q.kind.clone(),
                q.spec.clone(),
                q.examples.clone(),
                q.observe.clone(),
                q.line + shift,
            )
        })
        .collect();
    let rb: Vec<_> = b
        .requirements
        .iter()
        .map(|q| {
            (
                q.id.clone(),
                q.text.clone(),
                q.kind.clone(),
                q.spec.clone(),
                q.examples.clone(),
                q.observe.clone(),
                q.line,
            )
        })
        .collect();
    let ia: Vec<_> = a
        .issues
        .iter()
        .map(|i| {
            (
                i.code.clone(),
                i.id.clone(),
                i.line + shift,
                i.message.clone(),
            )
        })
        .collect();
    ra == rb && ia == issue_key(b)
}

/// 意味を変えない書き換えを 1 つ選んで、結果が変わらないことを確かめる。
pub fn metamorphic(rng: &mut Rng, base: &Base, ix: Option<&SpecIndex>) -> Vec<String> {
    let orig = &base.req;
    let before = check_requirements(orig, ix);
    let lines: Vec<&str> = orig.lines().collect();
    let (name, after, shift): (&str, String, usize) = match rng.below(8) {
        0 => ("CRLF", orig.replace('\n', "\r\n"), 0),
        1 => (
            "行末の空白",
            lines
                .iter()
                .map(|l| format!("{l}  \t"))
                .collect::<Vec<_>>()
                .join("\n"),
            0,
        ),
        2 => {
            // 表のセルのまわりの空白を、全角の空白・タブに
            let pad = *rng.pick(&["\u{3000}", "\t", "  ", " \u{3000}"]);
            (
                "セルの空白",
                lines
                    .iter()
                    .map(|l| {
                        if l.starts_with('|') && !l.starts_with("|--") {
                            l.replace("| ", &format!("|{pad}"))
                                .replace(" |", &format!("{pad}|"))
                        } else {
                            (*l).to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
                0,
            )
        }
        3 => {
            let k = 1 + rng.below(5);
            let pre = "説明の行\n".repeat(k);
            ("前に行を足す", format!("{pre}{orig}"), k)
        }
        4 => {
            // 前にコードブロックの中の偽の見出しと表（中の表は数えない）
            let fake = "```\n## 要件\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n| REQ-FAKE-01 | 偽 | 構造 | init | | |\n```\n";
            (
                "前にコードブロックの偽の表",
                format!("{fake}{orig}"),
                fake.lines().count(),
            )
        }
        5 => {
            // 行末の `|` を外す（最後のセルが空でないときだけ。空のセルの行は変わるので使わない）
            (
                "あとに別の節",
                format!(
                    "{orig}\n## 別の節\n\n| ID | 要件 |\n|---|---|\n| REQ-ZZ | 別 |\n\n## 要件\n\n| a |\n"
                ),
                0,
            )
        }
        6 => {
            // 先頭に BOM（見出しが 1 行目にある版も）
            let at = orig.find("## 要件").unwrap_or(0);
            let t = &orig[at..];
            let plain = check_requirements(t, ix);
            let bom = check_requirements(&format!("\u{feff}{t}"), ix);
            return if same(&plain, &bom, 0) {
                Vec::new()
            } else {
                vec![format!(
                    "BOM で結果が変わる: {:?} / {:?}",
                    issue_key(&plain),
                    issue_key(&bom)
                )]
            };
        }
        _ => ("末尾の改行なし", orig.trim_end().to_string(), 0),
    };
    let r = check_requirements(&after, ix);
    if same(&before, &r, shift) {
        Vec::new()
    } else {
        vec![format!(
            "書き換え「{name}」で結果が変わる:\n  前 {:?}\n  後 {:?}",
            issue_key(&before),
            issue_key(&r)
        )]
    }
}

// ---- 構造からの往復（モデルに基づくテスト）----

/// 構造（ID・文・種類・仕様・例・観測）を、空白・区切り・改行・`\|` をばらつかせて表に書き、
/// 読み取った要件が元の構造と一致することを確かめる。
pub fn roundtrip(rng: &mut Rng) -> Vec<String> {
    struct Row {
        id: String,
        text: String,
        kind: &'static str,
        spec: Vec<String>,
        examples: Vec<String>,
        observe: String,
    }
    let words = ["init", "go", "Fin", "Order", "pay", "名前", "a_b", "x1"];
    let n = 1 + rng.below(12);
    let mut rows = Vec::new();
    for i in 0..n {
        let text = format!(
            "{}{}{}",
            if rng.one_in(5) { "[案] " } else { "" },
            rng.pick(&[
                "支払いは未払いにだけ",
                "状態は 1 つ",
                "a | b を分ける",
                "x\u{3000}y"
            ]),
            i
        );
        let mut spec: Vec<String> = (0..rng.below(4))
            .map(|_| {
                let w = rng.pick(&words);
                if rng.one_in(4) {
                    format!("fair {w}")
                } else {
                    (*w).to_string()
                }
            })
            .collect();
        spec.sort();
        spec.dedup();
        let examples: Vec<String> = (0..rng.below(3))
            .map(|k| format!("{} e{k}", rng.pick(&["run", "test", "example"])))
            .collect();
        rows.push(Row {
            id: format!("REQ-M{}-{i}", rng.below(3)),
            text,
            kind: rng.pick(&KINDS),
            spec,
            examples,
            observe: if rng.one_in(2) {
                String::new()
            } else {
                format!("値 {i} | 別")
            },
        });
    }
    let e = if rng.one_in(3) { "\r\n" } else { "\n" };
    let mut out = format!("## 要件{e}{e}");
    out.push_str(&format!("| ID | 要件 | 種類 | 仕様 | 例 | 観測 |{e}"));
    out.push_str(&format!("|---|---|---|---|---|---|{e}"));
    for r in &rows {
        let esc = |s: &str| s.replace('|', "\\|");
        let sep = *rng.pick(&[",", ", ", "、", " , ", "，"]);
        let items = |v: &[String], rng: &mut Rng| -> String {
            v.iter()
                .map(|x| {
                    // 1 語の項目は、`` ` `` で囲んでもよい
                    if !x.contains(' ') && rng.one_in(4) {
                        format!("`{x}`")
                    } else {
                        x.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(sep)
        };
        let cells = [
            r.id.clone(),
            esc(&r.text),
            r.kind.to_string(),
            items(&r.spec, rng),
            items(&r.examples, rng),
            esc(&r.observe),
        ];
        let mut line = String::from("|");
        for c in &cells {
            line.push_str(pad(rng));
            line.push_str(c);
            line.push_str(pad(rng));
            line.push('|');
        }
        // 最後のセルが空でなければ、行末の `|` は省いてもよい
        if !cells[5].is_empty() && rng.one_in(4) {
            line.pop();
        }
        out.push_str(&line);
        out.push_str(e);
    }
    let rep = check_requirements(&out, None);
    let mut p = Vec::new();
    if rep.requirements.len() != rows.len() {
        p.push(format!(
            "要件の数 {} が {} 行と合わない: {:?}",
            rep.requirements.len(),
            rows.len(),
            rep.issues
        ));
        return p;
    }
    for (q, r) in rep.requirements.iter().zip(&rows) {
        let ok = q.id == r.id
            && q.text == r.text
            && q.kind == r.kind
            && q.spec == r.spec
            && q.examples == r.examples
            && q.observe == r.observe
            && q.draft == r.text.starts_with("[案]");
        if !ok {
            p.push(format!("{} の読み取りが元と違う: {q:?}", r.id));
        }
    }
    if let Some(i) = rep
        .issues
        .iter()
        .find(|i| matches!(i.code.as_str(), "E1001" | "E1002" | "E1003"))
    {
        p.push(format!("正しい表なのに {} が出た: {}", i.code, i.message));
    }
    p
}
