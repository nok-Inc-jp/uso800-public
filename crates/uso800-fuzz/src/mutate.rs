//! `.uso` のテキストの変異。文法を知った変異（トークン単位）と、バイト列の変異。

use crate::rng::Rng;

/// 仕様の語（キーワード・演算子）。
const WORDS: &[&str] = &[
    "sig",
    "abstract",
    "extends",
    "in",
    "one",
    "lone",
    "some",
    "set",
    "no",
    "all",
    "disj",
    "var",
    "enum",
    "pred",
    "fun",
    "let",
    "action",
    "init",
    "invariant",
    "assert",
    "check",
    "run",
    "test",
    "expect",
    "example",
    "always",
    "eventually",
    "after",
    "until",
    "releases",
    "before",
    "once",
    "historically",
    "since",
    "triggered",
    "steps",
    "for",
    "but",
    "exactly",
    "bits",
    "and",
    "or",
    "not",
    "implies",
    "iff",
    "else",
    "univ",
    "none",
    "iden",
    "sum",
    "deadlock",
    "option",
    "fact",
    "seq",
    "open",
    "private",
    "module",
    "as",
    "int",
    "Int",
    "String",
    "Bool",
    "stutter",
    "fairness",
    "symmetry",
    "overflow",
    "wrap",
    "reject",
    "on",
    "off",
    "util/ordering",
    "util/integer",
    "util/relation",
    "util/boolean",
    "util/graph",
    "util/seqrel",
    "util/natural",
    "lib/x",
    "->",
    "=>",
    "<=",
    ">=",
    "!=",
    "=",
    "<",
    ">",
    "+",
    "-",
    "&",
    "++",
    "<:",
    ":>",
    "~",
    "^",
    "*",
    "#",
    ".",
    ",",
    ":",
    "|",
    "'",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "@",
    "/",
    "\\",
    ";",
    "\"",
    "//",
    "/*",
    "*/",
    "--",
    "$",
    "`",
    "!",
    "?",
    "%",
    "_",
];

/// 数値の端。
const NUMBERS: &[&str] = &[
    "0",
    "1",
    "2",
    "3",
    "7",
    "8",
    "15",
    "16",
    "31",
    "32",
    "33",
    "63",
    "64",
    "65",
    "127",
    "128",
    "255",
    "256",
    "1000",
    "4096",
    "65535",
    "65536",
    "1048576",
    "2147483647",
    "2147483648",
    "4294967295",
    "4294967296",
    "9223372036854775807",
    "9223372036854775808",
    "18446744073709551615",
    "18446744073709551616",
    "99999999999999999999999999999999",
    "-1",
    "-2147483648",
    "-9223372036854775808",
    "0x10",
    "1e9",
    "1.5",
    "00",
    "007",
];

/// 長い名前・Unicode・変な名前。
const NAMES: &[&str] = &[
    "x",
    "_",
    "__",
    "A",
    "a'",
    "a''''",
    "this",
    "univ",
    "Int",
    "String",
    "Bool",
    "True",
    "False",
    "next",
    "first",
    "last",
    "stutter",
    "state",
    "sig",
    "名前",
    "日本語の名前",
    "é",
    "𝒳",
    "a\u{200b}b",
    "\u{feff}",
    "\u{0}",
    "\u{7f}",
    "\u{fffd}",
    "ａｂｃ",
    "Ωmega",
    "λ",
    "∀",
    "→",
    "≠",
    "\u{3000}",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    Space,
    Other,
}

fn kind_of(c: char) -> Kind {
    if c.is_ascii_alphanumeric() || c == '_' {
        Kind::Word
    } else if c.is_whitespace() {
        Kind::Space
    } else {
        Kind::Other
    }
}

/// ざっくりトークンに分ける（語・空白の連続・記号 1 文字）。連結すると元に戻る。
pub fn tokens(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_kind = Kind::Other;
    for c in src.chars() {
        let k = kind_of(c);
        if !cur.is_empty() && (k != cur_kind || k == Kind::Other) {
            out.push(std::mem::take(&mut cur));
        }
        cur.push(c);
        cur_kind = k;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn real_token_indices(toks: &[String]) -> Vec<usize> {
    (0..toks.len())
        .filter(|&i| !toks[i].chars().all(char::is_whitespace))
        .collect()
}

fn random_word(rng: &mut Rng) -> String {
    match rng.below(4) {
        0 => rng.pick(NUMBERS).to_string(),
        1 => rng.pick(NAMES).to_string(),
        _ => rng.pick(WORDS).to_string(),
    }
}

/// 別の種から断片（1 行から数行）を取る。
fn fragment(rng: &mut Rng, seeds: &[(String, String)]) -> String {
    let (_, text) = rng.pick(seeds);
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return String::new();
    }
    let a = rng.below(lines.len());
    let n = 1 + rng.below(4);
    let b = (a + n).min(lines.len());
    lines[a..b].join("\n") + "\n"
}

/// 深い入れ子を作る断片。
fn deep(rng: &mut Rng) -> String {
    let n = *rng.pick(&[10usize, 50, 200, 1000, 5000]);
    match rng.below(9) {
        0 => format!("{}x{}", "(".repeat(n), ")".repeat(n)),
        1 => format!("{}x", "not ".repeat(n)),
        2 => format!("{}x", "always ".repeat(n)),
        3 => format!("{}x", "once ".repeat(n)),
        4 => format!("{}x", "all a: univ | ".repeat(n)),
        5 => format!("{}x", "some a: univ | ".repeat(n)),
        6 => format!("{}x{}", "{ a: univ | ".repeat(n), " }".repeat(n)),
        7 => format!("x{}", " + x".repeat(n)),
        _ => format!("x{}", ".x".repeat(n)),
    }
}

/// 構造を壊さない範囲での変異を 1 つ入れる。
fn mutate_tokens(rng: &mut Rng, toks: &mut Vec<String>, seeds: &[(String, String)]) {
    let real = real_token_indices(toks);
    if real.is_empty() {
        toks.push(random_word(rng));
        return;
    }
    let i = *rng.pick(&real);
    match rng.below(16) {
        0 => {
            toks.remove(i);
        }
        1 => {
            let t = toks[i].clone();
            toks.insert(i, t);
        }
        2 => {
            let j = *rng.pick(&real);
            toks.swap(i, j);
        }
        3 | 4 => {
            toks[i] = random_word(rng);
        }
        5 => {
            // 数値を端に
            let nums: Vec<usize> = real
                .iter()
                .copied()
                .filter(|&k| toks[k].chars().all(|c| c.is_ascii_digit()))
                .collect();
            if nums.is_empty() {
                toks[i] = rng.pick(NUMBERS).to_string();
            } else {
                let k = *rng.pick(&nums);
                toks[k] = rng.pick(NUMBERS).to_string();
            }
        }
        6 => {
            let f = fragment(rng, seeds);
            toks.insert(i, f);
        }
        7 => {
            // 行ごと別の種の断片で置き換える
            let f = fragment(rng, seeds);
            toks[i] = f;
        }
        8 => {
            toks.insert(i, deep(rng));
        }
        9 => {
            // 識別子を長くする・変な名前にする
            let n = *rng.pick(&[1usize, 100, 1000, 10000]);
            toks[i] = if rng.one_in(2) {
                "a".repeat(n)
            } else {
                rng.pick(NAMES).repeat(1 + n % 7)
            };
        }
        10 => {
            // 区間を複製する
            let len = 1 + rng.below(20);
            let end = (i + len).min(toks.len());
            let seg: Vec<String> = toks[i..end].to_vec();
            let times = 1 + rng.below(4);
            for _ in 0..times {
                for (k, s) in seg.iter().enumerate() {
                    toks.insert(end + k, s.clone());
                }
            }
        }
        11 => {
            // 区間を消す
            let len = 1 + rng.below(30);
            let end = (i + len).min(toks.len());
            toks.drain(i..end);
        }
        12 => {
            // 括弧・波括弧・角括弧を片方だけ足す／消す
            let b = *rng.pick(&["(", ")", "{", "}", "[", "]"]);
            toks.insert(i, b.to_string());
        }
        13 => {
            // スコープの端
            let s = *rng.pick(&[
                "for 0",
                "for 1",
                "for 100",
                "for 100000",
                "for exactly 0 A",
                "for exactly 5 Int",
                "for 3 but 0 Int",
                "for 3 but 33 Int",
                "for 3 but 100 steps",
                "for 3 but 0 steps",
                "for 3 but 100000 steps",
                "for 3 but 1 steps",
                "for 3 but -1 Int",
                "for 4294967296 but 4 Int",
                "for 2 but 99999999999 steps",
            ]);
            toks.insert(i, format!(" {s} "));
        }
        14 => {
            let s = *rng.pick(&[
                "open util/ordering[A]",
                "open util/integer",
                "open util/ordering",
                "open util/ordering[A, B]",
                "open lib/../../etc/passwd",
                "open ../x",
                "open /etc/passwd",
                "open a/b/c/d/e/f/g/h",
                "open util/ordering[ordering[ordering[A]]]",
                "open x as y open y as x",
                "option stutter = maybe",
                "option overflow = 99999999999",
                "option nothing",
                "option symmetry = on option symmetry = off",
                "option fairness = on",
                "module m[A, B, C]",
                "module m[A] module n[B]",
                "open util/ordering[A] as o open util/ordering[A] as o",
            ]);
            toks.insert(0, format!("{s}\n"));
        }
        _ => {
            // 識別子を別の識別子に（名前の衝突・未定義）
            let words: Vec<usize> = real
                .iter()
                .copied()
                .filter(|&k| toks[k].chars().all(|c| c.is_ascii_alphabetic()))
                .collect();
            if words.len() >= 2 {
                let a = *rng.pick(&words);
                let b = *rng.pick(&words);
                toks[a] = toks[b].clone();
            }
        }
    }
}

/// バイト列の変異。
pub fn mutate_bytes(rng: &mut Rng, b: &mut Vec<u8>) {
    if b.is_empty() {
        b.push(rng.below(256) as u8);
        return;
    }
    match rng.below(8) {
        0 => {
            let i = rng.below(b.len());
            b[i] = rng.below(256) as u8;
        }
        1 => {
            let i = rng.below(b.len());
            b.truncate(i);
        }
        2 => {
            let i = rng.below(b.len());
            b.remove(i);
        }
        3 => {
            let i = rng.below(b.len());
            let v = rng.below(256) as u8;
            b.insert(i, v);
        }
        4 => {
            let i = rng.below(b.len());
            b[i] ^= 1 << rng.below(8);
        }
        5 => {
            // 不正な UTF-8 の列
            let i = rng.below(b.len());
            let seq: &[u8] = rng.pick(&[
                &[0xff][..],
                &[0xc0, 0x80],
                &[0xe3, 0x81],
                &[0xed, 0xa0, 0x80],
                &[0xf4, 0x90, 0x80, 0x80],
                &[0xf0, 0x9f, 0x92],
                &[0x80],
            ]);
            for (k, v) in seq.iter().enumerate() {
                b.insert(i + k, *v);
            }
        }
        6 => {
            // 区間の複製
            let i = rng.below(b.len());
            let len = (1 + rng.below(64)).min(b.len() - i);
            let seg: Vec<u8> = b[i..i + len].to_vec();
            for (k, v) in seg.iter().enumerate() {
                b.insert(i + len + k, *v);
            }
        }
        _ => {
            let i = rng.below(b.len());
            let len = (1 + rng.below(16)).min(b.len() - i);
            b.drain(i..i + len);
        }
    }
}

/// 仕様 1 つ分の入力を作る。`seeds` から 1 つ選んで、トークン単位の変異を 0〜数回、バイト列の変異を少し。
pub fn make_spec(rng: &mut Rng, seeds: &[(String, String)]) -> (String, String) {
    let (name, text) = rng.pick(seeds).clone();
    let mut toks = tokens(&text);
    let n = rng.below(5);
    for _ in 0..n {
        mutate_tokens(rng, &mut toks, seeds);
    }
    let mut s = toks.concat();
    if rng.one_in(6) {
        // 2 つの種をつなぐ
        s.push('\n');
        s.push_str(&rng.pick(seeds).1);
    }
    if rng.one_in(5) {
        let mut b = s.into_bytes();
        for _ in 0..1 + rng.below(3) {
            mutate_bytes(rng, &mut b);
        }
        // CLI と同じ読み方（不正な UTF-8 は U+FFFD に）
        s = String::from_utf8_lossy(&b).into_owned();
    }
    (name, s)
}
