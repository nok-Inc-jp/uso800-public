//! Lean の名前の付け方（[案]。docs/spec/lean4.md 10 章）。
//!
//! - 宣言の名前（sig・フィールド・述語・関数・表明・invariant・テスト・操作）は、名前空間 `<Spec>Inst` の
//!   中で互いに衝突しないようにする。衝突したら `_2`, `_3` … を付ける（フィールドは先に `持ち主_名前`）
//! - Lean の予約語・ASCII 以外の文字・数字で始まる名前は `«名前»` で囲む
//! - 局所変数（引数・量化子）は、その時点で有効な名前と衝突しないように `_1`, `_2` … を付ける。
//!   `m`（仕様の値）・`t<数字>`（書き出しが作る一時変数）・`decide` などの
//!   書き出しが使う名前は避ける

use std::collections::HashSet;

/// Lean の予約語（これらは `«…»` で囲む）。
const KEYWORDS: &[&str] = &[
    "abbrev",
    "axiom",
    "at",
    "attribute",
    "by",
    "calc",
    "class",
    "def",
    "deriving",
    "do",
    "else",
    "end",
    "example",
    "export",
    "extends",
    "for",
    "from",
    "fun",
    "have",
    "if",
    "import",
    "in",
    "inductive",
    "infix",
    "instance",
    "let",
    "local",
    "macro",
    "match",
    "mut",
    "mutual",
    "namespace",
    "nomatch",
    "notation",
    "open",
    "opaque",
    "partial",
    "private",
    "protected",
    "return",
    "section",
    "set_option",
    "show",
    "structure",
    "syntax",
    "termination_by",
    "then",
    "theorem",
    "universe",
    "unsafe",
    "using",
    "variable",
    "where",
    "with",
    // 項・コマンドの予約語（`matches` は `e matches p`。bugs.md B20）
    "matches",
    "unless",
    "try",
    "catch",
    "finally",
    "nofun",
    "exists",
    "noncomputable",
    "macro_rules",
    "elab",
    "elab_rules",
    "infixl",
    "infixr",
    "prefix",
    "postfix",
    "scoped",
    "omit",
    "include",
    "declare_syntax_cat",
    "initialize",
    "builtin_initialize",
    "deriving_instance",
    "lemma",
    "forall",
    "Type",
    "Prop",
    "Sort",
];

/// 局所変数として使えない名前（書き出したコードが自分で使う名前）。
const LOCAL_RESERVED: &[&str] = &[
    "m", "h", "decide", "true", "false", "Rel", "List", "Nat", "Bool", "Fin", "True", "False",
    "id", "not", "and", "or", "any", "all",
];

/// 名前空間の中の宣言名として使えない名前（構造体の自動生成の名前と、書き出しの定義）。
const DECL_RESERVED: &[&str] = &[
    "mk",
    "rec",
    "recOn",
    "casesOn",
    "noConfusion",
    "noConfusionType",
    "below",
    "brecOn",
    "ibelow",
    "binductionOn",
    "inj",
    "injEq",
    "eta",
    "univ",
    "structural",
    "structuralAt",
    "stateInv",
    "staticFacts",
    "shift",
    "shift_shift",
    "shift_per",
    "facts",
    "init",
    "step",
    "stutter",
    "stepNow",
    "fairness",
    "thm",
    // 書き出したコードが名前空間の中で使う Lean の名前（同じ名前の宣言があると取り違える）
    "decide",
    "Bool",
    "Nat",
    "List",
    "Fin",
    "Rel",
    "Uso800",
    "Always",
    "Eventually",
    "Until",
    "NotUntil",
    "Releases",
    "Once",
    "Historically",
    "Before",
    "NotBefore",
    "Since",
    "Triggered",
    "Hist",
    "AtNow",
    "PLasso",
    "uso_now",
    "back",
    "win",
    "win_per",
    "True",
    "False",
    "true",
    "false",
    "Prop",
    "Type",
    "Sort",
    "id",
];

/// 名前を Lean の識別子にする（必要なら `«»` で囲む）。
pub fn quote(s: &str) -> String {
    let plain = !s.is_empty()
        && !s.chars().next().is_some_and(|c| c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !KEYWORDS.contains(&s)
        && s != "_";
    if plain {
        s.to_string()
    } else {
        format!("«{s}»")
    }
}

/// 名前空間の中の宣言名の割り当て。
#[derive(Default)]
pub struct DeclNames {
    used: HashSet<String>,
}

impl DeclNames {
    /// 名前を使用済みにする（整数の仕様で、書き出しが使う名前を取り違えないため）。
    pub fn reserve(&mut self, name: &str) {
        self.used.insert(name.to_string());
    }

    pub fn new() -> DeclNames {
        let mut d = DeclNames::default();
        for r in DECL_RESERVED {
            d.used.insert((*r).to_string());
        }
        d
    }

    /// 名前を取る。取られていたら `alt`（あれば）、それも取られていたら `_2`, `_3` … を付ける。
    pub fn take(&mut self, base: &str, alt: Option<&str>) -> String {
        let mut cands: Vec<String> = vec![base.to_string()];
        if let Some(a) = alt {
            cands.push(a.to_string());
        }
        for c in &cands {
            if !self.used.contains(c) {
                self.used.insert(c.clone());
                return quote(c);
            }
        }
        let root = cands.last().cloned().unwrap_or_default();
        let mut n = 2;
        loop {
            let c = format!("{root}_{n}");
            if !self.used.contains(&c) {
                self.used.insert(c.clone());
                return quote(&c);
            }
            n += 1;
        }
    }
}

/// 一時変数の形（`t0`, `t12`）か。
fn is_temp_name(s: &str) -> bool {
    s.len() > 1 && s.starts_with('t') && s[1..].chars().all(|c| c.is_ascii_digit())
}

/// 局所変数の名前の割り当て（有効な名前の積み重ね）。
#[derive(Default)]
pub struct Locals {
    live: Vec<String>,
    /// 整数の仕様でだけ避ける名前（`N` など）。
    extra: Vec<String>,
}

impl Locals {
    pub fn reserve(&mut self, names: &[&str]) {
        self.extra.extend(names.iter().map(|s| (*s).to_string()));
    }

    pub fn mark(&self) -> usize {
        self.live.len()
    }

    pub fn release(&mut self, mark: usize) {
        self.live.truncate(mark);
    }

    /// 新しい局所変数の名前（有効な名前と衝突しない）。
    pub fn alloc(&mut self, base: &str) -> String {
        let mut raw = base.to_string();
        let extra = &self.extra;
        let reserved = |s: &str| {
            LOCAL_RESERVED.contains(&s) || is_temp_name(s) || extra.iter().any(|e| e == s)
        };
        let mut n = 0;
        while reserved(&raw) || self.live.contains(&raw) {
            n += 1;
            raw = format!("{base}_{n}");
        }
        self.live.push(raw.clone());
        quote(&raw)
    }
}

/// 文字列のリテラルを、Lean のコメントの中に置ける形にする（引用符つき。`"` `\` 改行は逃がし、`/-` `-/` は崩す）。
pub fn doc_text(s: &str) -> String {
    format!("{s:?}").replace("/-", "/ -").replace("-/", "- /")
}
