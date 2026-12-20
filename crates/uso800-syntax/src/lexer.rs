//! 手書きの字句解析。ASCII 以外の文字はコメントと文字列の中でだけ使える。

use crate::diag::{Diagnostic, codes};
use crate::span::Span;
use crate::token::{Kw, Tok, Token};

pub struct Lexed {
    pub tokens: Vec<Token>,
    pub diagnostics: Vec<Diagnostic>,
}

/// AI が置き換えがちな Unicode 記号と、その ASCII 表記。
const UNICODE_FIXES: &[(char, &str)] = &[
    ('→', "->"),
    ('⇒', "implies"),
    ('⇔', "iff"),
    ('∧', "and"),
    ('∨', "or"),
    ('¬', "not"),
    ('∀', "all"),
    ('∃', "some"),
    ('≠', "!="),
    ('≤', "<="),
    ('≥', ">="),
    ('∈', "in"),
    ('⊆', "in"),
    ('∪', "+"),
    ('∩', "&"),
    ('∅', "none"),
    ('\u{3000}', " "),
];

/// 置き換え後の ASCII 表記に対応するトークン。
fn tok_of_ascii(s: &str) -> Option<Tok> {
    Some(match s {
        "->" => Tok::Arrow,
        "!=" => Tok::Neq,
        "<=" => Tok::Le,
        ">=" => Tok::Ge,
        "+" => Tok::Plus,
        "&" => Tok::Amp,
        " " => return None,
        w => Tok::Kw(Kw::from_word(w)?),
    })
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `open` が宣言の頭にあるか（行頭、または `private` の後ろ）。
fn open_at_decl_start(src: &str, i: usize) -> bool {
    let line = src[..i].rsplit('\n').next().unwrap_or("").trim();
    line.is_empty() || line == "private"
}

/// `open` の後ろのパスが `..`・絶対パス・`./`・`\`・ドライブ名・拡張子など「書けない形」なら、
/// 専用の診断（E0810）と、パスの終わりの位置を返す。
fn bad_open_path(src: &str, after_open: usize) -> Option<(Diagnostic, usize)> {
    let b = src.as_bytes();
    let mut s = after_open;
    while s < b.len() && (b[s] == b' ' || b[s] == b'\t') {
        s += 1;
    }
    let mut e = s;
    while e < b.len()
        && (is_ident_char(b[e]) || matches!(b[e], b'/' | b'.' | b'\\' | b':' | b'~' | b'-'))
    {
        e += 1;
    }
    let path = &src[s..e];
    if path.is_empty() || path.starts_with("//") || path.starts_with("/*") {
        return None;
    }
    let bad = path.starts_with('/')
        || path.contains(['.', '\\', ':', '~'])
        || path.contains("//")
        || path.ends_with('/');
    if !bad {
        return None;
    }
    Some((
        Diagnostic::error(
            codes::MODULE_PATH,
            Span::new(s, e),
            "`open` のパスに `..`・絶対パス・`./`・`\\`・拡張子（`.uso`）は書けません。仕様のあるフォルダの下に置き、`lib/shared` のように `名前/名前` の形で書いてください",
            "the `open` path cannot contain `..`, absolute paths, `./`, `\\` or a file extension (`.uso`); put the module under the spec's folder and write it as `dir/name`, e.g. `lib/shared`",
        )
        .with_expected("`dir/name`")
        .with_found(path),
        e,
    ))
}

pub fn lex(src: &str) -> Lexed {
    let b = src.as_bytes();
    let mut tokens: Vec<Token> = Vec::new();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut i = 0;
    let n = b.len();
    let at = |j: usize| b.get(j).copied();

    while i < n {
        let c = b[i];
        let start = i;
        let push = |kind: Tok, len: usize, tokens: &mut Vec<Token>| {
            tokens.push(Token {
                kind,
                span: Span::new(start, start + len),
            });
            len
        };
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'/' if at(i + 1) == Some(b'/') => {
                while i < n && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if at(i + 1) == Some(b'*') => match src[i + 2..].find("*/") {
                Some(p) => i += 2 + p + 2,
                None => {
                    diagnostics.push(Diagnostic::error(
                        codes::UNTERMINATED_COMMENT,
                        Span::new(i, i + 2),
                        "ブロックコメント `/*` が閉じていません（`*/` が必要です）",
                        "unterminated block comment (missing `*/`)",
                    ));
                    i = n;
                }
            },
            c if is_ident_start(c) => {
                let mut j = i + 1;
                while j < n && is_ident_char(b[j]) {
                    j += 1;
                }
                if &src[i..j] == "open"
                    && open_at_decl_start(src, i)
                    && let Some((d, end)) = bad_open_path(src, j)
                {
                    diagnostics.push(d);
                    if matches!(tokens.last(), Some(t) if t.kind == Tok::Ident("private".into())) {
                        tokens.pop();
                    }
                    // その `open` の行は読み飛ばす（続く誤解を招く診断を出さない）
                    i = src[end..].find('\n').map_or(n, |k| end + k);
                    continue;
                }
                // `util/ordering`・`o/first` のように `/` でつないだ名前は、1 つの名前にまとめる（Round 16）
                let mut qualified = false;
                while j + 1 < n && b[j] == b'/' && is_ident_start(b[j + 1]) {
                    qualified = true;
                    j += 2;
                    while j < n && is_ident_char(b[j]) {
                        j += 1;
                    }
                }
                let text = &src[i..j];
                let kind = match Kw::from_word(text) {
                    Some(k) if !qualified => Tok::Kw(k),
                    _ => Tok::Ident(text.to_string()),
                };
                i += push(kind, j - i, &mut tokens);
            }
            b'0'..=b'9' => {
                let mut j = i + 1;
                while j < n && b[j].is_ascii_digit() {
                    j += 1;
                }
                let value = match src[i..j].parse::<i64>() {
                    Ok(v) => v,
                    Err(_) => {
                        diagnostics.push(
                            Diagnostic::error(
                                codes::INT_TOO_LARGE,
                                Span::new(i, j),
                                "整数リテラルが大きすぎます（i64 で表せる数を超えています）",
                                "integer literal is too large (exceeds i64)",
                            )
                            .with_found(&src[i..j]),
                        );
                        0
                    }
                };
                i += push(Tok::Int(value), j - i, &mut tokens);
            }
            b'"' => {
                let mut j = i + 1;
                let mut buf = String::new();
                loop {
                    if j >= n || b[j] == b'\n' {
                        diagnostics.push(Diagnostic::error(
                            codes::UNTERMINATED_STRING,
                            Span::new(i, j),
                            "文字列が閉じていません（`\"` が必要です）",
                            "unterminated string literal (missing `\"`)",
                        ));
                        break;
                    }
                    match b[j] {
                        b'"' => {
                            j += 1;
                            break;
                        }
                        b'\\' => {
                            let esc = at(j + 1);
                            let out = match esc {
                                Some(b'"') => Some('"'),
                                Some(b'\\') => Some('\\'),
                                Some(b'n') => Some('\n'),
                                Some(b't') => Some('\t'),
                                _ => None,
                            };
                            match out {
                                Some(ch) => {
                                    buf.push(ch);
                                    j += 2;
                                }
                                None => {
                                    // 不明なエスケープ。`\` だけを報告して読み進める。
                                    diagnostics.push(Diagnostic::error(
                                        codes::UNEXPECTED_CHAR,
                                        Span::new(j, j + 1),
                                        "文字列の中の `\\` の後ろは `\"` `\\` `n` `t` のどれかです",
                                        "unknown escape in string (use `\\\"`, `\\\\`, `\\n` or `\\t`)",
                                    ));
                                    j += 1;
                                }
                            }
                        }
                        _ => {
                            let ch = src[j..].chars().next().unwrap_or('?');
                            buf.push(ch);
                            j += ch.len_utf8();
                        }
                    }
                }
                i += push(Tok::Str(buf), j - i, &mut tokens);
            }
            b'`' => {
                if at(i + 1).is_some_and(is_ident_start) {
                    let mut j = i + 2;
                    while j < n && is_ident_char(b[j]) {
                        j += 1;
                    }
                    let name = src[i + 1..j].to_string();
                    i += push(Tok::Atom(name), j - i, &mut tokens);
                } else {
                    diagnostics.push(Diagnostic::error(
                        codes::BAD_BACKTICK,
                        Span::new(i, i + 1),
                        "バッククォートの後ろに名前が必要です（例: `O0）",
                        "a backtick must be followed by a name (e.g. `O0)",
                    ));
                    // 空の atom として読み進める（後続の構文エラーが連鎖しないように）。
                    i += push(Tok::Atom(String::new()), 1, &mut tokens);
                }
            }
            _ if c < 0x80 => {
                let two = at(i + 1);
                let three = at(i + 2);
                let (kind, len) = match c {
                    b'+' if two == Some(b'+') => (Tok::PlusPlus, 2),
                    b'+' => (Tok::Plus, 1),
                    b'-' if two == Some(b'>') => (Tok::Arrow, 2),
                    b'-' => (Tok::Minus, 1),
                    b'&' if two == Some(b'&') => (Tok::AndAnd, 2),
                    b'&' => (Tok::Amp, 1),
                    b'|' if two == Some(b'|') => (Tok::OrOr, 2),
                    b'|' => (Tok::Bar, 1),
                    b'=' if two == Some(b'>') => (Tok::FatArrow, 2),
                    b'=' => (Tok::Eq, 1),
                    b'!' if two == Some(b'=') => (Tok::Neq, 2),
                    b'!' => (Tok::Bang, 1),
                    b'<' if two == Some(b'=') && three == Some(b'>') => (Tok::IffArrow, 3),
                    b'<' if two == Some(b'=') => (Tok::Le, 2),
                    b'<' if two == Some(b':') => (Tok::DomRestr, 2),
                    b'<' => (Tok::Lt, 1),
                    b'>' if two == Some(b'>') => (Tok::Join, 2),
                    b'>' if two == Some(b'=') => (Tok::Ge, 2),
                    b'>' => (Tok::Gt, 1),
                    b':' if two == Some(b'>') => (Tok::RanRestr, 2),
                    b':' => (Tok::Colon, 1),
                    b'.' => (Tok::Dot, 1),
                    b'~' => (Tok::Tilde, 1),
                    b'^' => (Tok::Caret, 1),
                    b'*' => (Tok::Star, 1),
                    b'#' => (Tok::Hash, 1),
                    b',' => (Tok::Comma, 1),
                    b'[' => (Tok::LBracket, 1),
                    b']' => (Tok::RBracket, 1),
                    b'(' => (Tok::LParen, 1),
                    b')' => (Tok::RParen, 1),
                    b'{' => (Tok::LBrace, 1),
                    b'}' => (Tok::RBrace, 1),
                    b'\'' => (Tok::Prime, 1),
                    b';' => (Tok::Semi, 1),
                    _ => {
                        let ch = c as char;
                        diagnostics.push(
                            Diagnostic::error(
                                codes::UNEXPECTED_CHAR,
                                Span::new(i, i + 1),
                                format!("予期しない文字 `{}` があります", ch.escape_default()),
                                format!("unexpected character `{}`", ch.escape_default()),
                            )
                            .with_found(ch.to_string()),
                        );
                        i += 1;
                        continue;
                    }
                };
                i += push(kind, len, &mut tokens);
            }
            _ => {
                let ch = src[i..].chars().next().unwrap_or('?');
                let len = ch.len_utf8();
                let span = Span::new(i, i + len);
                let shown = if ch == '\u{3000}' {
                    "全角スペース".to_string()
                } else {
                    format!("`{ch}`")
                };
                let mut d = Diagnostic::error(
                    codes::UNEXPECTED_CHAR,
                    span,
                    format!("{shown} は使えません（記号は ASCII だけです）"),
                    format!("non-ASCII character {shown} is not allowed (symbols are ASCII only)"),
                )
                .with_found(ch.to_string());
                if let Some(&(_, ascii)) = UNICODE_FIXES.iter().find(|(u, _)| *u == ch) {
                    d = d.with_fix(
                        span,
                        ascii,
                        &format!("{shown} を `{}` に置き換える", ascii.trim()),
                    );
                    d.expected = Some(format!("`{}`", ascii.trim()));
                    // 置き換え後のトークンを出して、後続の構文エラーが連鎖しないようにする。
                    if let Some(kind) = tok_of_ascii(ascii) {
                        tokens.push(Token { kind, span });
                    }
                }
                diagnostics.push(d);
                i += len;
            }
        }
    }
    tokens.push(Token {
        kind: Tok::Eof,
        span: Span::new(n, n),
    });
    Lexed {
        tokens,
        diagnostics,
    }
}
