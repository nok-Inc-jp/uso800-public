//! 書き出しの土台: sig・enum・フィールドを、有界の原子の置き場と状態の型に割り当てる。
//!
//! 対象は、根の sig（`extends` も `in` もない）・`enum`・それらを指す（1 項の）フィールド。
//! 原子は全体で 1 本の連番（宇宙）に並べ、集合は「宇宙の何番目の原子を含むか」のビット列（`u64`・`number`）で持つ。

use std::collections::HashMap;

use uso800_core::bounds::effective_field_mult;
use uso800_core::model::*;
use uso800_syntax::ast::{DeclMult, SigMult};
use uso800_syntax::{Diagnostic, Span};

use crate::codes;

/// 宇宙の原子の数の上限（Rust は `u64`、TypeScript は 31 ビットの `number` に収まる数）。
pub const MAX_ATOMS_RUST: usize = 64;
pub const MAX_ATOMS_TS: usize = 30;

/// フィールドの多重度（`DeclMult` と同じ）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum M {
    One,
    Lone,
    Some,
    Set,
}

/// 原子の置き場 1 つ（根の sig か `enum`）。
#[derive(Clone, Debug)]
pub struct AtomSig {
    pub name: String,
    /// 識別子に使える名前（`Order`）。
    pub ident: String,
    pub count: usize,
    /// 宇宙の中の最初の原子の番号。
    pub off: usize,
    /// `enum` の値の名前（`enum` のときだけ）。
    pub values: Option<Vec<String>>,
}

impl AtomSig {
    pub fn is_enum(&self) -> bool {
        self.values.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct FieldL {
    pub name: String,
    pub ident: String,
    /// `Layout::atoms` の添字。
    pub owner: usize,
    pub target: usize,
    pub mult: M,
    pub is_var: bool,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub atoms: Vec<AtomSig>,
    pub total: usize,
    pub fields: Vec<FieldL>,
    sig_ix: HashMap<SigId, usize>,
    enum_val: HashMap<SigId, (usize, usize)>,
    field_ix: HashMap<FieldId, usize>,
}

pub const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true", "try",
    "type", "unsafe", "use", "where", "while", "yield",
];

pub const TS_KEYWORDS: &[&str] = &[
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "let",
    "static",
    "yield",
    "await",
    "type",
    "of",
];

/// 識別子に使える形にする（英数字と `_` 以外は `_` にし、先頭が数字なら `_` を足す。予約語は末尾に `_`）。
pub fn ident(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if s.is_empty() || s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    if RUST_KEYWORDS.contains(&s.as_str()) || TS_KEYWORDS.contains(&s.as_str()) {
        s.push('_');
    }
    s
}

/// 書き出しが使う型・定数の名前（仕様の sig・enum の名前とぶつかったら、末尾に `_` を付ける）。
const RESERVED: &[&str] = &[
    "State",
    "Set",
    "Bits",
    "Op",
    "Arg",
    "Monitor",
    "Verdict",
    "ActionName",
    "ActionSpec",
    "LogAction",
    "DecodedLog",
    "FieldMeta",
    "Concrete",
    "Impl",
    "UNIV",
    "STUTTER",
    "ACTIONS",
    "ACTION_NAMES",
    "FIELDS",
    "DOMAINS",
    "MONITORED",
    "ENUMS",
    "COUNTS",
    "SIG_NAMES",
    "SIG_IDENT",
];

fn type_ident(name: &str) -> String {
    let mut s = ident(name);
    while RESERVED.contains(&s.as_str()) || RESERVED.contains(&s.to_uppercase().as_str()) {
        s.push('_');
    }
    s
}

fn unsupported(span: Span, ja: String, en: String) -> Diagnostic {
    Diagnostic::error(codes::UNSUPPORTED, span, ja, en)
}

impl Layout {
    /// `scope` から数を決めて、置き場を割り当てる。書き出せない宣言は E1101。
    pub fn build(model: &Model, scope: &ScopeSpec) -> Result<Layout, Vec<Diagnostic>> {
        let mut diags: Vec<Diagnostic> = Vec::new();
        let default = scope
            .default
            .map_or(uso800_core::bounds::DEFAULT_SCOPE, |d| d.max(0) as usize);
        let mut atoms: Vec<AtomSig> = Vec::new();
        let mut sig_ix = HashMap::new();
        let mut enum_val = HashMap::new();
        let mut off = 0usize;
        for (i, s) in model.sigs.iter().enumerate() {
            let id = SigId(i as u32);
            if s.enum_kind == Some(EnumKind::EnumValue) {
                continue;
            }
            if s.is_var {
                diags.push(unsupported(
                    s.span,
                    format!(
                        "`var sig`「{}」は書き出せません（状態によって原子の数が変わる sig は未対応）",
                        s.name
                    ),
                    format!("`var sig` {} is not supported", s.name),
                ));
                continue;
            }
            if s.enum_kind == Some(EnumKind::Enum) {
                let values: Vec<String> = s
                    .children
                    .iter()
                    .map(|&c| model.sig(c).name.clone())
                    .collect();
                for (k, &c) in s.children.iter().enumerate() {
                    enum_val.insert(c, (atoms.len(), k));
                }
                sig_ix.insert(id, atoms.len());
                atoms.push(AtomSig {
                    name: s.name.clone(),
                    ident: type_ident(&s.name),
                    count: values.len(),
                    off,
                    values: Some(values.clone()),
                });
                off += values.len();
                continue;
            }
            if !s.is_root() || !s.children.is_empty() || s.order_ord {
                diags.push(unsupported(
                    s.span,
                    format!(
                        "sig「{}」は書き出せません（継承・部分集合の sig・標準ライブラリの順序は未対応。根の sig と enum だけ）",
                        s.name
                    ),
                    format!("sig {} is not supported (only root sigs and enums)", s.name),
                ));
                continue;
            }
            let count = match s.mult {
                Some(SigMult::One) => 1,
                Some(SigMult::Lone) => {
                    diags.push(unsupported(
                        s.span,
                        format!(
                            "`lone sig`「{}」は書き出せません（原子の数がちょうど決まらない）",
                            s.name
                        ),
                        format!("`lone sig` {} is not supported", s.name),
                    ));
                    continue;
                }
                _ => scope
                    .per_sig
                    .iter()
                    .find(|x| x.sig == id)
                    .map_or(default, |x| x.count.max(0) as usize),
            };
            sig_ix.insert(id, atoms.len());
            atoms.push(AtomSig {
                name: s.name.clone(),
                ident: type_ident(&s.name),
                count,
                off,
                values: None,
            });
            off += count;
        }
        let total = off;

        let mut fields = Vec::new();
        let mut field_ix = HashMap::new();
        if !model.field_disj.is_empty() {
            diags.push(unsupported(
                Span::default(),
                "`disj f, g: T` のフィールドは書き出せません".into(),
                "disj field groups are not supported".into(),
            ));
        }
        for (i, f) in model.fields.iter().enumerate() {
            let id = FieldId(i as u32);
            let Some(&owner) = sig_ix.get(&f.owner) else {
                diags.push(unsupported(
                    f.span,
                    format!("フィールド「{}」の持ち主の sig は書き出せません", f.name),
                    format!("the owner sig of field {} is not supported", f.name),
                ));
                continue;
            };
            if atoms[owner].is_enum() {
                diags.push(unsupported(
                    f.span,
                    format!("`enum` のフィールド「{}」は書き出せません", f.name),
                    format!("field {} of an enum is not supported", f.name),
                ));
                continue;
            }
            let target = match &f.ty.kind {
                TExprKind::Sig(t) if f.arity == 2 => sig_ix.get(t).copied(),
                _ => None,
            };
            let Some(target) = target else {
                diags.push(unsupported(
                    f.span,
                    format!(
                        "フィールド「{}」の型は書き出せません（sig か enum を指す 1 項のフィールドだけ。矢印の型・整数・列は未対応）",
                        f.name
                    ),
                    format!(
                        "the type of field {} is not supported (only unary sig/enum fields)",
                        f.name
                    ),
                ));
                continue;
            };
            if f.disj_across || f.seq {
                diags.push(unsupported(
                    f.span,
                    format!("フィールド「{}」の `disj`・`seq` は書き出せません", f.name),
                    format!("disj/seq on field {} is not supported", f.name),
                ));
                continue;
            }
            let mult = match effective_field_mult(f) {
                DeclMult::One => M::One,
                DeclMult::Lone => M::Lone,
                DeclMult::Some => M::Some,
                DeclMult::Set => M::Set,
            };
            field_ix.insert(id, fields.len());
            fields.push(FieldL {
                name: f.name.clone(),
                ident: ident(&f.name),
                owner,
                target,
                mult,
                is_var: f.is_var,
            });
        }
        // 同じ名前のフィールドが複数の sig にあるときは、持ち主の名前を前に付ける
        let names: Vec<String> = fields.iter().map(|f| f.ident.clone()).collect();
        for f in &mut fields {
            if names.iter().filter(|n| **n == f.ident).count() > 1 {
                f.ident = format!("{}_{}", atoms[f.owner].ident.to_lowercase(), f.ident);
            }
        }
        if !diags.is_empty() {
            return Err(diags);
        }
        Ok(Layout {
            atoms,
            total,
            fields,
            sig_ix,
            enum_val,
            field_ix,
        })
    }

    pub fn atom_of_sig(&self, s: SigId) -> Option<usize> {
        self.sig_ix.get(&s).copied()
    }

    /// `enum` の値の sig → (enum の置き場, 値の番号)。
    pub fn enum_value(&self, s: SigId) -> Option<(usize, usize)> {
        self.enum_val.get(&s).copied()
    }

    pub fn field_of(&self, f: FieldId) -> Option<usize> {
        self.field_ix.get(&f).copied()
    }

    /// 置き場の原子すべてのビット列。
    pub fn mask(&self, a: usize) -> u64 {
        let s = &self.atoms[a];
        if s.count == 0 {
            return 0;
        }
        (((1u128 << s.count) - 1) as u64) << s.off
    }

    pub fn all_mask(&self) -> u64 {
        if self.total == 0 {
            0
        } else {
            ((1u128 << self.total) - 1) as u64
        }
    }

    /// 大きさの確認（宇宙が大きすぎると E1102）。
    pub fn check_size(&self, limit: usize, lang: &str, span: Span) -> Option<Diagnostic> {
        if self.total > limit {
            return Some(Diagnostic::error(
                codes::TOO_BIG,
                span,
                format!(
                    "原子が {} 個あります。{lang} の書き出しは {limit} 個までです（`--scope` で数を減らしてください）",
                    self.total
                ),
                format!(
                    "{} atoms in the universe; the {lang} export handles at most {limit} (use --scope)",
                    self.total
                ),
            ));
        }
        None
    }
}
