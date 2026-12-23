//! 既存の資料から、sig とフィールドの下書きを作る（`uso800 formalize import`）。
//!
//! 読めるもの（docs/spec/formalize.md の 4 章）:
//!
//! - `sql` … `CREATE TABLE`（と PostgreSQL の `CREATE TYPE … AS ENUM`）。表は sig、外部キーはフィールド
//!   （`NOT NULL`・主キーなら `one`、ほかは `lone`）、値の決まった列（`ENUM(…)`・`CHECK (列 IN (…))`・列挙型）は
//!   enum とフィールド。外部キー 2 つだけの表（多対多の中間の表）は、1 つ目の表の `set` のフィールドにする
//! - `json` … JSON Schema か OpenAPI（JSON の形）。`components.schemas`・`definitions`・`$defs` の
//!   オブジェクトは sig、`$ref` はフィールド（`required` なら `one`、ほかは `lone`）、`$ref` の配列は `set`
//!   （`minItems` が 1 以上なら `some`）、文字列の `enum` は enum
//!
//! 数・文字列・日時などの値の列は、関係の検査ではふつう要らないので、コメントで残す（必要なら人が足す）。
//! 写せなかったものは注意（E1211）にする。どれも下書きで、作ったテキストは構文・型の検査を通る形にする。

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use super::{FormalizeIssue, ident};

/// 入力の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportFormat {
    Sql,
    Json,
}

impl ImportFormat {
    pub fn parse(s: &str) -> Option<ImportFormat> {
        match s {
            "sql" => Some(ImportFormat::Sql),
            "json" | "jsonschema" | "openapi" => Some(ImportFormat::Json),
            _ => None,
        }
    }

    /// ファイル名から推す（`.sql` なら sql、`.json` なら json）。
    pub fn guess(path: &str) -> Option<ImportFormat> {
        let p = path.to_ascii_lowercase();
        if p.ends_with(".sql") || p.ends_with(".ddl") {
            Some(ImportFormat::Sql)
        } else if p.ends_with(".json") {
            Some(ImportFormat::Json)
        } else {
            None
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            ImportFormat::Sql => "sql",
            ImportFormat::Json => "json",
        }
    }
}

/// 作った sig 1 つ（一覧用）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ImportedSig {
    pub name: String,
    /// 元の名前（表・スキーマの名前）。
    pub source: String,
    /// `sig` か `enum`。
    pub kind: String,
    /// フィールドの名前（enum では値の名前）。
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImportReport {
    pub ok: bool,
    pub format: String,
    /// 下書きの `.uso` のテキスト。
    pub text: String,
    pub sigs: Vec<ImportedSig>,
    pub issues: Vec<FormalizeIssue>,
}

// ---- 共通の組み立て ----

#[derive(Default)]
struct Field {
    name: String,
    mult: &'static str,
    target: String,
    note: String,
}

#[derive(Default)]
struct SigDraft {
    name: String,
    source: String,
    fields: Vec<Field>,
    /// コメントで残す値の列（名前: 型）。
    scalars: Vec<String>,
}

struct EnumDraft {
    name: String,
    source: String,
    values: Vec<String>,
}

#[derive(Default)]
struct Builder {
    sigs: Vec<SigDraft>,
    enums: Vec<EnumDraft>,
    /// 仕様の中で使った名前（sig・enum の値。重ならないようにする）。
    used: BTreeSet<String>,
    /// sig に取っておく名前（enum の名前・値が先に取らないように）。
    reserved: BTreeSet<String>,
    issues: Vec<FormalizeIssue>,
}

impl Builder {
    /// 重ならない名前にする（重なれば後ろに数を付ける）。
    fn fresh(&mut self, want: String) -> String {
        let mut n = want.clone();
        let mut k = 2;
        while self.used.contains(&n) {
            n = format!("{want}{k}");
            k += 1;
        }
        self.used.insert(n.clone());
        n
    }

    /// sig に取っておく名前も避けて、重ならない名前にする（enum の名前と値に使う）。
    fn fresh_value(&mut self, want: String) -> String {
        let mut n = want.clone();
        let mut k = 2;
        while self.used.contains(&n) || self.reserved.contains(&n) {
            n = format!("{want}{k}");
            k += 1;
        }
        self.used.insert(n.clone());
        n
    }

    fn add_enum(&mut self, name: &str, source: &str, raw_values: &[String]) -> String {
        let name = self.fresh_value(name.to_string());
        let mut values = Vec::new();
        for v in raw_values {
            let base = ident(v, true);
            // enum の値も仕様全体で 1 つの名前なので、重なれば enum の名前を前に付ける
            let want = if self.used.contains(&base) || self.reserved.contains(&base) {
                format!("{name}{base}")
            } else {
                base
            };
            values.push(self.fresh_value(want));
        }
        self.enums.push(EnumDraft {
            name: name.clone(),
            source: source.to_string(),
            values,
        });
        name
    }

    /// sig ごとに、フィールドの名前を重ならないようにする（`owner_id` と `owner` が同じ `owner` になる、
    /// enum の列と外部キーの列が同じ名前になる、など。重なれば後ろに数を付ける）。
    fn dedupe_fields(&mut self) {
        for g in &mut self.sigs {
            let mut used: BTreeSet<String> = BTreeSet::new();
            for f in &mut g.fields {
                let mut n = f.name.clone();
                let mut k = 2;
                while used.contains(&n) {
                    n = format!("{}{k}", f.name);
                    k += 1;
                }
                used.insert(n.clone());
                f.name = n;
            }
        }
    }

    fn render(&self, format: ImportFormat, origin: &str) -> (String, Vec<ImportedSig>) {
        let mut s = format!(
            "// ---- uso800 formalize import（{}）が {origin} から作った下書き ----\n\
             // 値の列（数・文字列・日時など）はコメントで残しています。検査に要るものだけ、Int や enum にしてください。\n",
            format.as_str(),
            origin = comment_text(origin)
        );
        let mut list = Vec::new();
        for e in &self.enums {
            s.push_str(&format!(
                "\n// {}\nenum {} {{ {} }}\n",
                comment_text(&e.source),
                e.name,
                e.values.join(", ")
            ));
            list.push(ImportedSig {
                name: e.name.clone(),
                source: e.source.clone(),
                kind: "enum".into(),
                fields: e.values.clone(),
            });
        }
        for g in &self.sigs {
            s.push_str(&format!(
                "\n// {}\nsig {} {{",
                comment_text(&g.source),
                g.name
            ));
            if g.fields.is_empty() {
                s.push_str("}\n");
            } else {
                s.push('\n');
                for f in &g.fields {
                    let note = if f.note.is_empty() {
                        String::new()
                    } else {
                        format!("  // {}", comment_text(&f.note))
                    };
                    s.push_str(&format!("  {}: {} {},{note}\n", f.name, f.mult, f.target));
                }
                s.push_str("}\n");
            }
            for c in &g.scalars {
                s.push_str(&format!("// {}.{}\n", g.name, comment_text(c)));
            }
            list.push(ImportedSig {
                name: g.name.clone(),
                source: g.source.clone(),
                kind: "sig".into(),
                fields: g.fields.iter().map(|f| f.name.clone()).collect(),
            });
        }
        (s, list)
    }
}

/// 行コメントに入れる文字（元の資料の名前など）。改行・制御文字は空白にする（コメントが途中で切れて、残りが仕様として読まれないように）。
fn comment_text(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// 複数形の表の名前を、sig の名前（単数・CamelCase）にする（`order_items` → `OrderItem`）。
fn singular_camel(table: &str) -> String {
    let t = table;
    let single = if let Some(x) = t.strip_suffix("ies") {
        format!("{x}y")
    } else if t.ends_with("sses")
        || t.ends_with("xes")
        || t.ends_with("ches")
        || t.ends_with("shes")
    {
        t[..t.len() - 2].to_string()
    } else if t.ends_with('s') && !t.ends_with("ss") && t.len() > 1 {
        t[..t.len() - 1].to_string()
    } else {
        t.to_string()
    };
    ident(&single, true)
}

/// フィールドの名前（小文字始まり。外部キーの `_id` は外す）。
fn field_name(col: &str) -> String {
    let c = ["_id", "_ID", "Id", "_no", "_fk"]
        .iter()
        .find_map(|s| col.strip_suffix(s))
        .unwrap_or(col);
    let c = if c.is_empty() { col } else { c };
    // 頭を小文字にしてから識別子にそろえる（逆の順だと、`Let` が予約語の `let` になる）
    let lower = match c.chars().next() {
        Some(first) if first.is_ascii_uppercase() => {
            first.to_ascii_lowercase().to_string() + &c[first.len_utf8()..]
        }
        _ => c.to_string(),
    };
    ident(&lower, false)
}

// ---- SQL ----

/// コメント（`--` と `/* */`）を外す（文字列の中は残す）。
fn strip_sql_comments(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            out.push(c);
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '\'' || c == '"' || c == '`' {
            quote = Some(c);
            out.push(c);
            i += 1;
        } else if c == '-' && b.get(i + 1) == Some(&'-') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// 括弧の外の `sep` で分ける（文字列の中も見ない）。
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for c in s.chars() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                cur.push(c);
            }
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth -= 1;
                cur.push(c);
            }
            c if c == sep && depth == 0 => {
                out.push(std::mem::take(&mut cur));
            }
            c => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// 名前の引用符・スキーマ名を外す（`"public"."orders"` → `orders`）。
fn unquote_name(s: &str) -> String {
    let last = s.rsplit('.').next().unwrap_or(s);
    last.trim()
        .trim_matches(|c| c == '"' || c == '`' || c == '[' || c == ']')
        .to_string()
}

/// 文字列リテラルの一覧（`'a', 'b'`）を読む。
fn string_list(s: &str) -> Vec<String> {
    split_top(s, ',')
        .iter()
        .map(|x| x.trim().trim_matches('\'').to_string())
        .filter(|x| !x.is_empty())
        .collect()
}

/// 最初の `(` から対応する `)` までの中身と、その後ろ。
fn paren(s: &str) -> Option<(&str, &str)> {
    let open = s.find('(')?;
    let mut depth = 0;
    let mut quote: Option<char> = None;
    for (i, c) in s[open..].char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' => quote = Some(c),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[open + 1..open + i], &s[open + i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// `col IN ('a', 'b')` の形の CHECK から、(列, 値) を読む。
fn check_in(body: &str) -> Option<(String, Vec<String>)> {
    let up = body.to_ascii_uppercase();
    let at = up.find(" IN ")?;
    let col = unquote_name(body[..at].trim().trim_start_matches('('));
    let (inner, _) = paren(&body[at..])?;
    let vals = string_list(inner);
    (!vals.is_empty()).then_some((col, vals))
}

struct Column {
    name: String,
    ty: String,
    not_null: bool,
    pk: bool,
    refs: Option<String>,
    values: Option<Vec<String>>,
}

struct Table {
    name: String,
    cols: Vec<Column>,
    /// 表の制約・`ALTER TABLE` で決まった主キーの列。
    pks: Vec<String>,
    line: usize,
}

fn line_of(src: &str, pos: usize) -> usize {
    src[..pos.min(src.len())].matches('\n').count() + 1
}

fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    hay.get(from..)?
        .to_ascii_uppercase()
        .find(needle)
        .map(|p| p + from)
}

/// `$$ … $$`・`$tag$ … $tag$`（PostgreSQL の関数・`DO` の本体）を空の文字列にする。
/// 本体の中の `CREATE TABLE`・`ALTER TABLE` を表の定義と読まないように。行の数は変えない。
fn strip_dollar_quoted(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(at) = rest.find('$') {
        let after = &rest[at + 1..];
        let tag_len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let is_tag = after[tag_len..].starts_with('$')
            && !after[..tag_len].starts_with(|c: char| c.is_ascii_digit());
        if !is_tag {
            out.push_str(&rest[..at + 1]);
            rest = after;
            continue;
        }
        let tag = &rest[at..at + tag_len + 2];
        out.push_str(&rest[..at]);
        out.push_str("''");
        let body = &rest[at + tag.len()..];
        let (inside, next) = match body.find(tag) {
            Some(end) => (&body[..end], &body[end + tag.len()..]),
            None => (body, ""),
        };
        out.push_str(&"\n".repeat(inside.matches('\n').count()));
        rest = next;
    }
    out.push_str(rest);
    out
}

/// 大文字・小文字によらず、`s` の頭の `word` を外す。
fn strip_word<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    let t = s.trim_start();
    (t.len() >= word.len()
        && t.is_char_boundary(word.len())
        && t[..word.len()].eq_ignore_ascii_case(word)
        && t[word.len()..].starts_with(|c: char| c.is_whitespace() || c == '('))
    .then(|| &t[word.len()..])
}

/// `REFERENCES 表(列)` の表の名前。
fn references_target(after: &str) -> Option<String> {
    after
        .split(['(', ' ', '\n', '\t'])
        .find(|s| !s.trim().is_empty())
        .map(unquote_name)
}

/// 表の定義の 1 項目（列か制約）を読む。`CREATE TABLE` の括弧の中と、`ALTER TABLE … ADD …` で使う。
fn read_item(item: &str, cols: &mut Vec<Column>, pks: &mut Vec<String>) {
    let item = item.trim();
    if item.is_empty() {
        return;
    }
    let up = item.to_ascii_uppercase();
    let first = up
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    let is_constraint = matches!(
        first,
        "PRIMARY"
            | "FOREIGN"
            | "CHECK"
            | "CONSTRAINT"
            | "UNIQUE"
            | "KEY"
            | "INDEX"
            | "FULLTEXT"
            | "SPATIAL"
            | "EXCLUDE"
            | "LIKE"
            | "PERIOD"
    );
    if is_constraint && up.contains("FOREIGN KEY") {
        let fk_at = up.find("FOREIGN KEY").unwrap_or(0);
        if let Some((inner, rest)) = paren(&item[fk_at..]) {
            let col = unquote_name(inner.split(',').next().unwrap_or(""));
            let rup = rest.to_ascii_uppercase();
            if let Some(r) = rup.find("REFERENCES")
                && let Some(t) = references_target(&rest[r + 10..])
                && let Some(c) = cols.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&col))
            {
                c.refs = Some(t);
            }
        }
    } else if is_constraint && up.contains("PRIMARY KEY") {
        let at = up.find("PRIMARY KEY").unwrap_or(0);
        if let Some((inner, _)) = paren(&item[at..]) {
            pks.extend(inner.split(',').map(unquote_name));
        }
    } else if is_constraint {
        if let Some(ck) = up.find("CHECK")
            && let Some((inner, _)) = paren(&item[ck..])
            && let Some((col, vals)) = check_in(inner)
            && let Some(c) = cols.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&col))
        {
            c.values = Some(vals);
        }
    } else {
        let mut words = item.split_whitespace();
        let cname = unquote_name(words.next().unwrap_or(""));
        if cname.is_empty() || cols.iter().any(|c| c.name.eq_ignore_ascii_case(&cname)) {
            // `ADD COLUMN IF NOT EXISTS` で同じ列をもう一度足す、など
            return;
        }
        let ty_raw: String = item[item.find(char::is_whitespace).unwrap_or(item.len())..]
            .trim()
            .to_string();
        let ty = ty_raw
            .split(|c: char| c.is_whitespace() || c == '(')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut col = Column {
            name: cname,
            ty: ty.clone(),
            not_null: up.contains("NOT NULL"),
            pk: up.contains("PRIMARY KEY"),
            refs: None,
            values: None,
        };
        if let Some(r) = up.find("REFERENCES") {
            col.refs = references_target(&item[r + 10..]);
        }
        if ty == "enum"
            && let Some((inner, _)) = paren(&ty_raw)
        {
            col.values = Some(string_list(inner));
        }
        if let Some(ck) = up.find("CHECK")
            && let Some((inner, _)) = paren(&item[ck..])
            && let Some((_, vals)) = check_in(inner)
        {
            col.values = Some(vals);
        }
        cols.push(col);
    }
}

/// `ALTER TABLE [ONLY] [IF EXISTS] 名前 …` の名前と、その後ろ。
fn alter_target(stmt: &str) -> Option<(String, &str)> {
    let mut rest = strip_word(stmt, "ALTER")?;
    rest = strip_word(rest, "TABLE")?;
    loop {
        if let Some(r) = strip_word(rest, "ONLY") {
            rest = r;
        } else if let Some(r) = strip_word(rest, "IF").and_then(|r| strip_word(r, "EXISTS")) {
            rest = r;
        } else {
            break;
        }
    }
    let rest = rest.trim_start();
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    Some((unquote_name(&rest[..end]), &rest[end..]))
}

fn parse_sql(src: &str, b: &mut Builder) -> Vec<Table> {
    let text = strip_dollar_quoted(&strip_sql_comments(src));
    // 列挙型（PostgreSQL）: 名前 → 値
    let mut types: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for stmt in split_top(&text, ';') {
        let up = stmt.to_ascii_uppercase();
        let t = up.trim_start();
        if t.starts_with("CREATE TYPE")
            && let Some(as_at) = up.find(" AS ENUM")
        {
            let name = unquote_name(
                stmt.trim_start()
                    ["CREATE TYPE".len()..as_at - (stmt.len() - stmt.trim_start().len())]
                    .trim(),
            );
            if let Some((inner, _)) = paren(&stmt[as_at..]) {
                types.insert(name.to_ascii_lowercase(), string_list(inner));
            }
        }
    }
    let mut tables: Vec<Table> = Vec::new();
    // パーティション（子の表 → 親の表）
    let mut partitions: Vec<(String, String)> = Vec::new();
    let mut from = 0;
    while let Some(at) = find_ci(&text, "CREATE TABLE", from) {
        from = at + 12;
        let Some(open) = text[from..].find('(').map(|p| p + from) else {
            break;
        };
        let mut head = text[from..open].trim();
        if let Some(r) = strip_word(head, "IF")
            .and_then(|r| strip_word(r, "NOT"))
            .and_then(|r| strip_word(r, "EXISTS"))
        {
            head = r.trim();
        }
        let head_up = head.to_ascii_uppercase();
        let first = head.split_whitespace().next().unwrap_or("");
        if let Some(p) = head_up.find("PARTITION OF") {
            // CREATE TABLE 子 PARTITION OF 親 …: 親の表にまとめる
            if let Some(parent) = head[p + 12..].split_whitespace().next() {
                partitions.push((unquote_name(first), unquote_name(parent)));
            }
            continue;
        }
        if head_up.split_whitespace().any(|w| w == "AS") {
            // CREATE TABLE … AS SELECT: 列が分からないので飛ばす
            continue;
        }
        let name = unquote_name(head);
        let Some((body, _)) = paren(&text[open..]) else {
            b.issues.push(FormalizeIssue::new(
                "E1211",
                Some(&name),
                line_of(&text, at),
                format!("表「{name}」の定義の括弧が閉じていません。飛ばします"),
                format!("table `{name}`: unbalanced parentheses; skipped"),
            ));
            continue;
        };
        let mut cols: Vec<Column> = Vec::new();
        let mut pks: Vec<String> = Vec::new();
        for item in split_top(body, ',') {
            read_item(&item, &mut cols, &mut pks);
        }
        let line = line_of(&text, at);
        // 同じ名前の表が 2 回あれば、2 回目からは飛ばす（sig の名前が 1 つの表を指すように）
        if tables
            .iter()
            .any(|t: &Table| t.name.eq_ignore_ascii_case(&name))
        {
            b.issues.push(FormalizeIssue::new(
                "E1211",
                Some(&name),
                line,
                format!("表「{name}」は、前にも定義されています。2 回目の定義は飛ばします"),
                format!(
                    "table `{name}` is defined more than once; the later definition is skipped"
                ),
            ));
            continue;
        }
        tables.push(Table {
            name,
            cols,
            pks,
            line,
        });
    }
    // ALTER TABLE: 列の追加・主キー・外部キー・CHECK・パーティションの付け足し（pg_dump はここに書く）
    for stmt in split_top(&text, ';') {
        let Some((name, rest)) = alter_target(&stmt) else {
            continue;
        };
        for action in split_top(rest, ',') {
            if let Some(child) = strip_word(&action, "ATTACH")
                .and_then(|r| strip_word(r, "PARTITION"))
                .and_then(|r| r.split_whitespace().next())
            {
                partitions.push((unquote_name(child), name.clone()));
                continue;
            }
            let Some(mut add) = strip_word(&action, "ADD") else {
                continue;
            };
            if let Some(r) = strip_word(add, "COLUMN") {
                add = r;
            }
            if let Some(r) = strip_word(add, "IF")
                .and_then(|r| strip_word(r, "NOT"))
                .and_then(|r| strip_word(r, "EXISTS"))
            {
                add = r;
            }
            // パーティションの子の表への制約は、親の表のものとして読む
            let target = partitions
                .iter()
                .find(|(c, _)| c.eq_ignore_ascii_case(&name))
                .map_or(name.as_str(), |(_, p)| p.as_str());
            if let Some(t) = tables
                .iter_mut()
                .find(|t| t.name.eq_ignore_ascii_case(target))
            {
                read_item(add, &mut t.cols, &mut t.pks);
            }
        }
    }
    // パーティションの子の表は sig にしない（親の表にまとめる）
    let mut merged: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (child, parent) in &partitions {
        let list = merged.entry(parent.clone()).or_default();
        if !list.iter().any(|c| c.eq_ignore_ascii_case(child)) {
            list.push(child.clone());
        }
    }
    tables.retain(|t| {
        !partitions
            .iter()
            .any(|(c, _)| c.eq_ignore_ascii_case(&t.name))
    });
    for (parent, children) in &merged {
        b.issues.push(FormalizeIssue::new(
            "E1211",
            Some(parent),
            0,
            format!(
                "表「{parent}」のパーティション {} 個（{} など）は、親の表にまとめました（sig にしません）",
                children.len(),
                children[0]
            ),
            format!(
                "{} partitions of table `{parent}` (such as `{}`) are merged into the parent table (no sig)",
                children.len(),
                children[0]
            ),
        ));
    }
    for t in tables.iter_mut() {
        for c in t.cols.iter_mut() {
            if t.pks.iter().any(|p| p.eq_ignore_ascii_case(&c.name)) {
                c.pk = true;
            }
        }
    }
    // 中間の表: 外部キーが 2 つで、(a) 列がそれだけ（と整数の番号）か、(b) 主キーがその 2 つの列で、
    // ほかの列は日時だけ（`last_update`・`from_date` など）。数量・金額などの列があれば、それ自体が物なので sig にする
    let is_join = |t: &Table| {
        let fks = t.cols.iter().filter(|c| c.refs.is_some()).count();
        if fks != 2 {
            return false;
        }
        let only_fks = t
            .cols
            .iter()
            .all(|c| c.refs.is_some() || (c.pk && c.ty.contains("int") && t.cols.len() == 3));
        let pk: Vec<&Column> = t.cols.iter().filter(|c| c.pk).collect();
        let others_are_times = t
            .cols
            .iter()
            .filter(|c| c.refs.is_none() && !c.pk)
            .all(|c| c.ty.contains("time") || c.ty.contains("date"));
        only_fks || (pk.len() == 2 && pk.iter().all(|c| c.refs.is_some()) && others_are_times)
    };
    // 表の sig の名前を取っておく（列挙型の名前・値が先に取らないように）
    for t in tables.iter().filter(|t| !is_join(t)) {
        b.reserved.insert(singular_camel(&t.name));
    }
    let mut type_enums: BTreeMap<String, String> = BTreeMap::new();
    for (ty, vals) in &types {
        let n = b.add_enum(&ident(ty, true), &format!("CREATE TYPE {ty}"), vals);
        type_enums.insert(ty.clone(), n);
    }
    let mut table_sig: BTreeMap<String, String> = tables
        .iter()
        .map(|t| (t.name.to_ascii_lowercase(), String::new()))
        .collect();
    for t in &tables {
        if !is_join(t) {
            let n = b.fresh(singular_camel(&t.name));
            table_sig.insert(t.name.to_ascii_lowercase(), n);
        }
    }
    for t in &tables {
        if is_join(t) {
            continue;
        }
        let mut g = SigDraft {
            name: table_sig[&t.name.to_ascii_lowercase()].clone(),
            source: format!("表 {}", t.name),
            ..Default::default()
        };
        let mut used_fields: BTreeSet<String> = BTreeSet::new();
        for c in &t.cols {
            let one = c.not_null || c.pk;
            let mult = if one { "one" } else { "lone" };
            if let Some(r) = &c.refs {
                match table_sig
                    .get(&r.to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                {
                    Some(target) => {
                        let mut fname = field_name(&c.name);
                        if !used_fields.insert(fname.clone()) {
                            fname = ident(&c.name, false);
                            used_fields.insert(fname.clone());
                        }
                        g.fields.push(Field {
                            name: fname,
                            mult,
                            target: target.clone(),
                            note: format!("外部キー {}", c.name),
                        });
                    }
                    None => {
                        b.issues.push(FormalizeIssue::new(
                            "E1211",
                            Some(&format!("{}.{}", t.name, c.name)),
                            t.line,
                            format!("表「{}」の列「{}」の参照先「{r}」が、読んだ表の中にありません（コメントで残します）", t.name, c.name),
                            format!("`{}.{}` references `{r}`, which is not among the tables read (kept as a comment)", t.name, c.name),
                        ));
                        g.scalars
                            .push(format!("{}: {}（参照先 {r} が見つからない）", c.name, c.ty));
                    }
                }
            } else if let Some(vals) = &c.values {
                let en = b.add_enum(
                    &format!("{}{}", g.name, ident(&c.name, true)),
                    &format!("{}.{} の値", t.name, c.name),
                    vals,
                );
                let fname = field_name(&c.name);
                used_fields.insert(fname.clone());
                g.fields.push(Field {
                    name: fname,
                    mult,
                    target: en,
                    note: String::new(),
                });
            } else if let Some(en) = type_enums.get(&unquote_name(&c.ty).to_ascii_lowercase()) {
                let fname = field_name(&c.name);
                used_fields.insert(fname.clone());
                g.fields.push(Field {
                    name: fname,
                    mult,
                    target: en.clone(),
                    note: String::new(),
                });
            } else if !c.pk || t.cols.iter().filter(|x| x.pk).count() > 1 {
                g.scalars.push(format!("{}: {}", c.name, c.ty));
            }
        }
        b.sigs.push(g);
    }
    // 中間の表は、1 つ目の参照先の sig の set のフィールドに
    for t in tables.iter().filter(|t| is_join(t)) {
        let fks: Vec<&Column> = t.cols.iter().filter(|c| c.refs.is_some()).collect();
        let a = table_sig
            .get(&fks[0].refs.clone().unwrap_or_default().to_ascii_lowercase())
            .cloned()
            .unwrap_or_default();
        let z = table_sig
            .get(&fks[1].refs.clone().unwrap_or_default().to_ascii_lowercase())
            .cloned()
            .unwrap_or_default();
        match (b.sigs.iter_mut().find(|g| g.name == a), z.is_empty()) {
            (Some(g), false) => {
                let fname = ident(&t.name, false);
                g.fields.push(Field {
                    name: fname,
                    mult: "set",
                    target: z,
                    note: {
                        let others: Vec<&str> = t
                            .cols
                            .iter()
                            .filter(|c| c.refs.is_none() && !c.pk)
                            .map(|c| c.name.as_str())
                            .collect();
                        if others.is_empty() {
                            format!("中間の表 {}", t.name)
                        } else {
                            format!("中間の表 {}（ほかの列: {}）", t.name, others.join(", "))
                        }
                    },
                });
            }
            _ => b.issues.push(FormalizeIssue::new(
                "E1211",
                Some(&t.name),
                t.line,
                format!(
                    "中間の表「{}」の参照先が見つからないので、飛ばします",
                    t.name
                ),
                format!(
                    "join table `{}`: referenced tables not found; skipped",
                    t.name
                ),
            )),
        }
    }
    tables
}

// ---- JSON Schema・OpenAPI ----

fn ref_name(v: &Value) -> Option<String> {
    let r = v.get("$ref")?.as_str()?;
    Some(r.rsplit('/').next()?.to_string())
}

fn parse_json(src: &str, b: &mut Builder) -> Result<(), Box<FormalizeIssue>> {
    let v: Value = serde_json::from_str(src).map_err(|e| {
        Box::new(FormalizeIssue::new(
            "E1210",
            None,
            e.line(),
            format!(
                "JSON として読めません: {e}（YAML の OpenAPI は、JSON にしてから渡してください）"
            ),
            format!("not valid JSON: {e} (convert YAML OpenAPI documents to JSON first)"),
        ))
    })?;
    let schemas: Vec<(String, Value)> = if let Some(m) =
        v.pointer("/components/schemas").and_then(Value::as_object)
    {
        m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    } else if let Some(m) = v
        .get("definitions")
        .or_else(|| v.get("$defs"))
        .and_then(Value::as_object)
    {
        m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    } else if v.get("properties").is_some() {
        let title = v
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Root")
            .to_string();
        vec![(title, v.clone())]
    } else {
        return Err(Box::new(FormalizeIssue::new(
            "E1210",
            None,
            0,
            "スキーマが見つかりません（components.schemas・definitions・$defs・properties のどれもありません）",
            "no schemas found (none of components.schemas, definitions, $defs or properties)",
        )));
    };
    // sig・enum の名前。ドット区切りの名前（`io.k8s.api.core.v1.Pod`）は、最後の部分がほかと重ならなければそれだけにする
    let short = |k: &str| ident(k.rsplit('.').next().unwrap_or(k), true);
    let mut short_count: BTreeMap<String, usize> = BTreeMap::new();
    for (k, _) in &schemas {
        *short_count.entry(short(k)).or_default() += 1;
    }
    let want_name = |k: &str| {
        let s = short(k);
        if short_count.get(&s) == Some(&1) {
            s
        } else {
            ident(k, true)
        }
    };
    let is_object = |s: &Value| {
        s.get("properties").is_some() || s.get("type").and_then(Value::as_str) == Some("object")
    };
    // 値だけのスキーマ（文字列・数・真偽・それらの配列）: sig にはせず、参照する所でコメントに型を書く
    let mut aliases: BTreeMap<String, String> = BTreeMap::new();
    for (k, s) in &schemas {
        if is_object(s) || s.get("enum").is_some() {
            continue;
        }
        if let Some(ty) = s.get("type").and_then(Value::as_str) {
            aliases.insert(k.clone(), scalar_desc(s, ty));
        }
    }
    // オブジェクトの sig の名前を取っておく（enum の名前・値が先に取らないように）
    for (k, s) in &schemas {
        if is_object(s) && s.get("enum").is_none() {
            b.reserved.insert(want_name(k));
        }
    }
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (k, s) in &schemas {
        if s.get("enum").is_some() {
            let vals: Vec<String> = s["enum"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if vals.is_empty() {
                continue;
            }
            let n = b.add_enum(&want_name(k), &format!("スキーマ {k}"), &vals);
            names.insert(k.clone(), n);
        }
    }
    for (k, s) in &schemas {
        if names.contains_key(k) || aliases.contains_key(k) {
            continue;
        }
        if is_object(s) {
            let n = b.fresh(want_name(k));
            names.insert(k.clone(), n);
        } else {
            b.issues.push(FormalizeIssue::new(
                "E1211",
                Some(k),
                0,
                format!("スキーマ「{k}」はオブジェクトでも文字列の enum でもないので、写しません（allOf・oneOf などは人が書いてください）"),
                format!("schema `{k}` is neither an object nor a string enum; not imported (write allOf/oneOf by hand)"),
            ));
        }
    }
    // null になりうるスキーマ（`nullable: true`）を指すフィールドは lone にする
    let nullable_schema: BTreeSet<String> = schemas
        .iter()
        .filter(|(_, s)| is_nullable(s))
        .map(|(k, _)| k.clone())
        .collect();
    for (k, s) in &schemas {
        let Some(sig) = names.get(k).cloned() else {
            continue;
        };
        if s.get("enum").is_some() {
            continue;
        }
        let required: BTreeSet<String> = s
            .get("required")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let mut g = SigDraft {
            name: sig.clone(),
            source: format!("スキーマ {k}"),
            ..Default::default()
        };
        let props = s
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for (p, pv) in &props {
            let fname = field_name(p);
            match refs_of(pv, &names, &aliases) {
                Refs::To {
                    targets,
                    others,
                    nullable,
                } => {
                    let maybe_null =
                        nullable || targets.iter().any(|t| nullable_schema.contains(t));
                    let one = required.contains(p) && !maybe_null && others.is_empty();
                    let note = if others.is_empty() {
                        String::new()
                    } else {
                        format!("ほかに {} のこともある", others.join("・"))
                    };
                    g.fields.push(Field {
                        name: fname,
                        mult: if one { "one" } else { "lone" },
                        target: targets
                            .iter()
                            .map(|t| names[t].clone())
                            .collect::<Vec<_>>()
                            .join(" + "),
                        note,
                    });
                    continue;
                }
                Refs::Alias(desc) => {
                    g.scalars.push(format!("{p}: {desc}"));
                    continue;
                }
                Refs::Missing(r) => {
                    g.scalars
                        .push(format!("{p}: $ref {r}（写していないスキーマ）"));
                    continue;
                }
                Refs::None => {}
            }
            if pv.get("type").and_then(Value::as_str) == Some("array") {
                let items = pv.get("items").cloned().unwrap_or(Value::Null);
                match refs_of(&items, &names, &aliases) {
                    Refs::To {
                        targets, others, ..
                    } => {
                        let min = pv.get("minItems").and_then(Value::as_u64).unwrap_or(0);
                        g.fields.push(Field {
                            name: fname,
                            mult: if min >= 1 { "some" } else { "set" },
                            target: targets
                                .iter()
                                .map(|t| names[t].clone())
                                .collect::<Vec<_>>()
                                .join(" + "),
                            note: if others.is_empty() {
                                String::new()
                            } else {
                                format!("要素は、ほかに {} のこともある", others.join("・"))
                            },
                        });
                    }
                    Refs::Alias(desc) => g.scalars.push(format!("{p}: 配列（{desc}）")),
                    _ => g
                        .scalars
                        .push(format!("{p}: 配列（{}）", value_desc(&items))),
                }
            } else if let Some(vals) = pv.get("enum").and_then(Value::as_array) {
                let vals: Vec<String> = vals
                    .iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect();
                if vals.is_empty() {
                    g.scalars.push(format!("{p}: enum（文字列でない値）"));
                } else {
                    let en = b.add_enum(
                        &format!("{sig}{}", ident(p, true)),
                        &format!("{k}.{p} の値"),
                        &vals,
                    );
                    let one = required.contains(p) && !is_nullable(pv);
                    g.fields.push(Field {
                        name: fname,
                        mult: if one { "one" } else { "lone" },
                        target: en,
                        note: String::new(),
                    });
                }
            } else {
                g.scalars.push(format!("{p}: {}", value_desc(pv)));
            }
        }
        b.sigs.push(g);
    }
    Ok(())
}

/// `nullable: true`（OpenAPI 3.0）か、`type` に `"null"` がある（3.1・JSON Schema）。
fn is_nullable(v: &Value) -> bool {
    v.get("nullable").and_then(Value::as_bool) == Some(true)
        || v.get("type")
            .and_then(Value::as_array)
            .is_some_and(|a| a.iter().any(|t| t.as_str() == Some("null")))
}

/// 値の型の説明（コメント用）: `string（date-time）`・`integer`・`いくつかの形（string・Foo）` など。
fn value_desc(v: &Value) -> String {
    if let Some(r) = ref_name(v) {
        return r;
    }
    for key in ["anyOf", "oneOf", "allOf"] {
        if let Some(alts) = v.get(key).and_then(Value::as_array) {
            let parts: Vec<String> = alts
                .iter()
                .filter(|a| a.get("type").and_then(Value::as_str) != Some("null"))
                .map(value_desc)
                .collect();
            return format!("いくつかの形（{}）", parts.join("・"));
        }
    }
    match v.get("type") {
        Some(Value::String(ty)) => scalar_desc(v, ty),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .filter(|t| *t != "null")
            .collect::<Vec<_>>()
            .join("・"),
        _ => "?".into(),
    }
}

fn scalar_desc(v: &Value, ty: &str) -> String {
    if ty == "array" {
        let items = v.get("items").cloned().unwrap_or(Value::Null);
        return format!("配列（{}）", value_desc(&items));
    }
    let fmt = v
        .get("format")
        .and_then(Value::as_str)
        .map(|f| format!("（{f}）"))
        .unwrap_or_default();
    format!("{ty}{fmt}")
}

enum Refs {
    /// 写したスキーマを指す（`anyOf` などで複数なら和にする）。`others` はほかの形（ID の文字列など）
    To {
        targets: Vec<String>,
        others: Vec<String>,
        nullable: bool,
    },
    /// 値だけのスキーマを指す（型の説明）
    Alias(String),
    /// 写していないスキーマを指す
    Missing(String),
    None,
}

/// フィールドの値が、どのスキーマを指すか（`$ref`、または `anyOf`・`oneOf`・`allOf` の中の `$ref`）。
fn refs_of(
    v: &Value,
    names: &BTreeMap<String, String>,
    aliases: &BTreeMap<String, String>,
) -> Refs {
    if let Some(r) = ref_name(v) {
        if names.contains_key(&r) {
            return Refs::To {
                targets: vec![r],
                others: vec![],
                nullable: is_nullable(v),
            };
        }
        return match aliases.get(&r) {
            Some(d) => Refs::Alias(format!("{d}（スキーマ {r}）")),
            None => Refs::Missing(r),
        };
    }
    for key in ["anyOf", "oneOf", "allOf"] {
        let Some(alts) = v.get(key).and_then(Value::as_array) else {
            continue;
        };
        let mut targets = Vec::new();
        let mut others = Vec::new();
        let mut nullable = is_nullable(v);
        for a in alts {
            match ref_name(a) {
                Some(r) if names.contains_key(&r) => {
                    if !targets.contains(&r) {
                        targets.push(r);
                    }
                }
                _ if a.get("type").and_then(Value::as_str) == Some("null") => nullable = true,
                // `allOf` の中の説明だけの項目（`description` など）は形ではない
                _ if key == "allOf" && a.get("type").is_none() && ref_name(a).is_none() => {}
                _ => others.push(value_desc(a)),
            }
        }
        if !targets.is_empty() {
            if key == "allOf" && !others.is_empty() {
                // allOf の中にほかの形がある: 合成なので、人に任せる
                return Refs::Missing(format!("allOf（{}）", targets.join("・")));
            }
            return Refs::To {
                targets,
                others,
                nullable,
            };
        }
    }
    Refs::None
}

/// 資料を読んで、sig の下書きを作る。`origin` はコメントに書く元の名前（ファイル名）。
pub fn import(format: ImportFormat, src: &str, origin: &str) -> ImportReport {
    let mut b = Builder::default();
    match format {
        ImportFormat::Sql => {
            let tables = parse_sql(src, &mut b);
            if tables.is_empty() && b.enums.is_empty() {
                b.issues.push(FormalizeIssue::new(
                    "E1210",
                    None,
                    0,
                    "CREATE TABLE が 1 つもありません",
                    "no CREATE TABLE statement found",
                ));
            }
        }
        ImportFormat::Json => {
            if let Err(e) = parse_json(src, &mut b) {
                b.issues.push(*e);
            }
        }
    }
    let ok = !b.issues.iter().any(FormalizeIssue::is_error);
    b.dedupe_fields();
    let (text, sigs) = if ok {
        b.render(format, origin)
    } else {
        (String::new(), Vec::new())
    };
    ImportReport {
        ok,
        format: format.as_str().into(),
        text,
        sigs,
        issues: b.issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parses(text: &str) {
        let loaded = crate::typeck::load("i.uso", text);
        assert!(!loaded.has_errors(), "{text}\n{:?}", loaded.diagnostics);
    }

    const SQL: &str = "
-- 注文の DB
CREATE TYPE order_status AS ENUM ('unpaid', 'paid', 'shipped');
CREATE TABLE customers (
  id SERIAL PRIMARY KEY,
  name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS \"public\".\"orders\" (
  id BIGINT PRIMARY KEY,
  customer_id BIGINT NOT NULL REFERENCES customers(id),
  coupon_id BIGINT,
  status order_status NOT NULL,
  kind VARCHAR(10) CHECK (kind IN ('normal', 'gift')),
  created_at TIMESTAMP,
  FOREIGN KEY (coupon_id) REFERENCES coupons(id)
);
CREATE TABLE items (id INT PRIMARY KEY, label TEXT);
CREATE TABLE order_items (
  order_id BIGINT REFERENCES orders(id),
  item_id INT REFERENCES items(id),
  PRIMARY KEY (order_id, item_id)
);
";

    #[test]
    fn sql_tables() {
        let r = import(ImportFormat::Sql, SQL, "db.sql");
        assert!(r.ok, "{:?}", r.issues);
        parses(&r.text);
        let order = r.sigs.iter().find(|s| s.name == "Order").expect("Order");
        assert_eq!(
            order.fields,
            ["customer", "status", "kind", "order_items"],
            "{}",
            r.text
        );
        assert!(r.text.contains("customer: one Customer"), "{}", r.text);
        assert!(r.text.contains("status: one OrderStatus"), "{}", r.text);
        assert!(r.text.contains("kind: lone OrderKind"), "{}", r.text);
        assert!(r.text.contains("order_items: set Item"), "{}", r.text);
        assert!(
            r.text
                .contains("enum OrderStatus { Unpaid, Paid, Shipped }"),
            "{}",
            r.text
        );
        // coupons は読んだ表にない
        assert!(r.issues.iter().any(|i| i.code == "E1211"), "{:?}", r.issues);
        assert!(!r.sigs.iter().any(|s| s.name == "OrderItem"));
    }

    const OPENAPI: &str = r##"{
  "openapi": "3.0.0",
  "components": { "schemas": {
    "Status": { "type": "string", "enum": ["open", "closed"] },
    "User": { "type": "object", "required": ["id"], "properties": { "id": { "type": "string" } } },
    "Ticket": {
      "type": "object",
      "required": ["owner", "status"],
      "properties": {
        "owner": { "$ref": "#/components/schemas/User" },
        "assignee": { "$ref": "#/components/schemas/User" },
        "watchers": { "type": "array", "items": { "$ref": "#/components/schemas/User" } },
        "tags": { "type": "array", "minItems": 1, "items": { "$ref": "#/components/schemas/User" } },
        "status": { "$ref": "#/components/schemas/Status" },
        "priority": { "type": "string", "enum": ["low", "high"] },
        "title": { "type": "string" }
      }
    },
    "Both": { "allOf": [] }
  } }
}"##;

    #[test]
    fn openapi_schemas() {
        let r = import(ImportFormat::Json, OPENAPI, "api.json");
        assert!(r.ok, "{:?}", r.issues);
        parses(&r.text);
        for want in [
            "owner: one User",
            "assignee: lone User",
            "watchers: set User",
            "tags: some User",
            "status: one Status",
            "priority: lone TicketPriority",
            "enum Status { Open, Closed }",
            "enum TicketPriority { Low, High }",
        ] {
            assert!(r.text.contains(want), "{want}\n{}", r.text);
        }
        assert!(
            r.issues
                .iter()
                .any(|i| i.code == "E1211" && i.subject.as_deref() == Some("Both"))
        );
    }

    #[test]
    fn bad_inputs() {
        assert_eq!(import(ImportFormat::Json, "{", "x").issues[0].code, "E1210");
        assert_eq!(
            import(ImportFormat::Json, "{}", "x").issues[0].code,
            "E1210"
        );
        assert_eq!(
            import(ImportFormat::Sql, "select 1;", "x").issues[0].code,
            "E1210"
        );
        assert!(!import(ImportFormat::Sql, "select 1;", "x").ok);
    }

    #[test]
    fn names() {
        assert_eq!(singular_camel("categories"), "Category");
        assert_eq!(singular_camel("boxes"), "Box");
        assert_eq!(singular_camel("address"), "Address");
        assert_eq!(field_name("customerId"), "customer");
        assert_eq!(ident("sig", false), "sig_");
        assert_eq!(ident("1st place", true), "_1stPlace");
        assert_eq!(field_name("emp_no"), "emp");
        assert_eq!(field_name("UUID"), "uUID");
        // 頭を小文字にすると予約語になる名前（ファジングで見つけた。B31）
        assert_eq!(field_name("Let"), "let_");
        assert_eq!(field_name("Sig"), "sig_");
    }

    /// pg_dump の形（本物の DB で見つけた弱い所）: 制約は ALTER TABLE、パーティション、関数の本体
    #[test]
    fn sql_pg_dump_style() {
        let src = "
CREATE TYPE public.mpaa_rating AS ENUM ('G', 'PG');
CREATE FUNCTION f() RETURNS void AS $$ BEGIN CREATE TABLE tmp (x INT); END $$ LANGUAGE plpgsql;
CREATE TABLE public.store (store_id integer NOT NULL);
CREATE TABLE public.film (film_id integer NOT NULL, rating public.mpaa_rating, title text);
CREATE TABLE public.payment (payment_id integer NOT NULL, store_id integer NOT NULL, amount numeric)
PARTITION BY RANGE (payment_id);
CREATE TABLE public.payment_p1 (payment_id integer NOT NULL, store_id integer NOT NULL, amount numeric);
CREATE TABLE public.payment_p2 PARTITION OF public.payment FOR VALUES FROM (10) TO (20);
CREATE TABLE public.film_store (film_id integer NOT NULL, store_id integer NOT NULL, last_update timestamp);
CREATE TABLE public.film_text (film_id integer, title text, FULLTEXT KEY idx (title), UNIQUE(title));
ALTER TABLE ONLY public.store ADD CONSTRAINT store_pkey PRIMARY KEY (store_id);
ALTER TABLE ONLY public.payment ATTACH PARTITION public.payment_p1 FOR VALUES FROM (0) TO (10);
ALTER TABLE ONLY public.payment_p1
    ADD CONSTRAINT p1_store FOREIGN KEY (store_id) REFERENCES public.store(store_id);
ALTER TABLE ONLY public.film_store ADD CONSTRAINT fs_pkey PRIMARY KEY (film_id, store_id);
ALTER TABLE ONLY public.film_store ADD CONSTRAINT fs_f FOREIGN KEY (film_id) REFERENCES public.film(film_id),
    ADD CONSTRAINT fs_s FOREIGN KEY (store_id) REFERENCES public.store(store_id);
ALTER TABLE public.film ADD COLUMN IF NOT EXISTS lang_no integer REFERENCES public.store(store_id);
ALTER TABLE public.film ADD COLUMN IF NOT EXISTS title text;
";
        let r = import(ImportFormat::Sql, src, "dump.sql");
        assert!(r.ok, "{:?}", r.issues);
        let t = &r.text;
        // 関数の本体の表・パーティションの子は sig にしない。パーティションの外部キーは親のもの
        assert!(!t.contains("sig Tmp") && !t.contains("PaymentP"), "{t}");
        assert!(t.contains("sig Payment {\n  store: one Store,"), "{t}");
        let part = r.issues.iter().find(|i| i.code == "E1211").expect("E1211");
        assert!(
            part.message.contains("パーティション 2 個"),
            "{}",
            part.message
        );
        // スキーマ名つきの列挙型・ALTER で足した列・_no の外部キー
        assert!(t.contains("rating: lone MpaaRating"), "{t}");
        assert!(t.contains("lang: lone Store"), "{t}");
        assert_eq!(t.matches("// Film.title").count(), 1, "{t}");
        // 主キーが外部キー 2 つで、ほかは日時だけ: 中間の表
        assert!(
            t.contains("film_store: set Store,  // 中間の表 film_store（ほかの列: last_update）"),
            "{t}"
        );
        // 索引・UNIQUE(列) は列ではない
        assert!(!t.contains("FULLTEXT") && !t.contains("UNIQUE"), "{t}");
        parses(t);
        // 数量・金額の列がある「中間の表」は、それ自体が物なので sig のまま
        let r = import(
            ImportFormat::Sql,
            "CREATE TABLE o (id INT PRIMARY KEY);\nCREATE TABLE p (id INT PRIMARY KEY);\n\
             CREATE TABLE od (o_id INT REFERENCES o(id), p_id INT REFERENCES p(id), qty INT, PRIMARY KEY (o_id, p_id));",
            "od.sql",
        );
        assert!(r.text.contains("sig Od {\n  o: one O,"), "{}", r.text);
        // 表の名前と同じ列挙型の値があっても、表の sig の名前は変わらない
        let r = import(
            ImportFormat::Sql,
            "CREATE TYPE kind AS ENUM ('item', 'order');\nCREATE TABLE items (id INT PRIMARY KEY, k kind);",
            "k.sql",
        );
        assert!(
            r.text.contains("sig Item {") && r.text.contains("KindItem"),
            "{}",
            r.text
        );
        parses(&r.text);
    }

    /// 本物の OpenAPI で見つけた形: anyOf の ID か物、nullable、allOf の 1 つの $ref、ドット区切りの名前、値だけのスキーマ
    #[test]
    fn openapi_real_world_shapes() {
        let src = r##"{"openapi": "3.0.0", "components": {"schemas": {
  "io.k8s.api.core.v1.Pod": {"type": "object", "properties": {
     "spec": {"$ref": "#/components/schemas/io.k8s.api.core.v1.PodSpec"}}},
  "io.k8s.api.core.v1.PodSpec": {"type": "object", "properties": {}},
  "nullable-user": {"type": "object", "nullable": true, "properties": {"login": {"type": "string"}}},
  "user": {"type": "object", "properties": {"login": {"type": "string"}}},
  "deleted_user": {"type": "object", "properties": {}},
  "state": {"type": "string", "enum": ["open", "user"]},
  "id-string": {"type": "string", "format": "uuid"},
  "charge": {"type": "object", "required": ["owner", "assignee", "via", "who"], "properties": {
     "owner": {"anyOf": [{"type": "string", "maxLength": 50}, {"$ref": "#/components/schemas/user"}]},
     "who": {"anyOf": [{"type": "string"}, {"$ref": "#/components/schemas/user"},
                       {"$ref": "#/components/schemas/deleted_user"}]},
     "assignee": {"$ref": "#/components/schemas/nullable-user"},
     "via": {"allOf": [{"$ref": "#/components/schemas/user"}], "description": "who"},
     "key": {"$ref": "#/components/schemas/id-string"},
     "state": {"$ref": "#/components/schemas/state"},
     "tags": {"type": "array", "items": {"oneOf": [{"type": "string"}, {"$ref": "#/components/schemas/user"}]}},
     "labels": {"type": "array", "items": {"oneOf": [{"type": "string"}, {"type": "integer"}]}}
  }}
}}}"##;
        let r = import(ImportFormat::Json, src, "api.json");
        assert!(r.ok, "{:?}", r.issues);
        let t = &r.text;
        for want in [
            "sig Pod {\n  spec: lone PodSpec,",
            "owner: lone User,  // ほかに string のこともある",
            "who: lone User + DeletedUser,",
            "assignee: lone NullableUser,",
            "via: one User,",
            "state: lone State,",
            "tags: set User,  // 要素は、ほかに string のこともある",
            "// Charge.key: string（uuid）（スキーマ id-string）",
            "// Charge.labels: 配列（いくつかの形（string・integer））",
            // enum の値は sig の名前（User）を取らない
            "enum State { Open, StateUser }",
        ] {
            assert!(t.contains(want), "{want}\n{t}");
        }
        // 値だけのスキーマ（id-string）は、写さないことを注意しない
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        parses(t);
    }
}

#[cfg(test)]
mod robustness {
    use super::*;

    /// 壊れた入力・日本語の名前でも panic しない（結果の中身は問わない）。下書きが出たら構文・型の検査を通る。
    #[test]
    fn odd_inputs_do_not_panic() {
        let inputs = [
            "CREATE TABLE",
            "CREATE TABLE (",
            "CREATE TABLE t (",
            "CREATE TABLE t ())",
            "CREATE TABLE 注文 (番号 INT PRIMARY KEY, 顧客 INT REFERENCES 顧客(番号));",
            "CREATE TABLE 顧客 (番号 INT PRIMARY KEY);",
            "create table a (id int primary key, b_id int references b); create table b (id int primary key, a_id int not null references a(id));",
            "CREATE TYPE AS ENUM;",
            "CREATE TYPE e AS ENUM ('', 'x y', 'x-y', 'sig');CREATE TABLE t (c e);",
            "CREATE TABLE t (c VARCHAR CHECK (c IN ()), d ENUM(), CONSTRAINT k PRIMARY KEY (c));",
            "CREATE TABLE t (a INT, FOREIGN KEY (a) REFERENCES);",
            "CREATE TABLE t (a INT /* 'x */, b TEXT -- '\n);",
            "CREATE TABLE \"\" (\"\" INT);",
            "CREATE TABLE t (x INT CHECK (x IN ('a', 'b'), y INT);",
            // ファジングで見つけた（2026-12-03）: 同じ名前の表が 2 回あると、両方が同じ sig の名前になっていた
            // ファジングで見つけた（2026-12-03）: 外部キーの列と、値の決まった列が同じフィールドの名前になった
            "CREATE TABLE m (id INT PRIMARY KEY);\nCREATE TABLE t (x_id INT REFERENCES m(id), x VARCHAR CHECK (x IN ('a', 'b')));",
            // ファジングで見つけた（2026-12-03）: 表の名前に改行が混ざると、コメントが切れて残りが仕様として読まれていた
            "CREATE TABLE books\n title TEXT,\n x INT REFERENCES (id INT PRIMARY KEY);",
            "CREATE TABLE members (id INT PRIMARY KEY);\nCREATE TABLE books (id INT PRIMARY KEY, m INT REFERENCES members(id));\nCREATE TABLE members (id INT PRIMARY KEY, name TEXT);",
        ];
        for i in inputs {
            let r = import(ImportFormat::Sql, i, "x.sql");
            if r.ok {
                let l = crate::typeck::load("x.uso", &r.text);
                assert!(!l.has_errors(), "{i}\n{}\n{:?}", r.text, l.diagnostics);
            }
        }
        let jsons = [
            "[]",
            "null",
            r#"{"properties": {"a": {"$ref": 3}}}"#,
            r##"{"definitions": {"A": {"type": "object", "properties": {"x": {"enum": [1, 2]}, "y": {"type": "array"}, "z": {"$ref": "#/definitions/A"}}}, "B": {"enum": []}}}"##,
            r##"{"$defs": {"sig": {"type": "object"}, "Int": {"type": "object"}, "日本": {"type": "object", "properties": {"所有者": {"$ref": "#/$defs/sig"}}}}}"##,
        ];
        for j in jsons {
            let r = import(ImportFormat::Json, j, "x.json");
            if r.ok {
                let l = crate::typeck::load("x.uso", &r.text);
                assert!(!l.has_errors(), "{j}\n{}\n{:?}", r.text, l.diagnostics);
            }
        }
    }
}
