//! トークンと予約語。

use crate::span::Span;

/// 予約語。`is` `sat` `unsat` `theorem` `off` `wrap` `stutter` `overflow` は予約語ではない
/// （文脈で決まる普通の名前）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kw {
    Sig,
    Abstract,
    Extends,
    In,
    One,
    Lone,
    Some,
    Set,
    No,
    All,
    Disj,
    Var,
    Enum,
    Pred,
    Fun,
    Let,
    Action,
    Init,
    Invariant,
    Assert,
    Check,
    Run,
    Test,
    Expect,
    Example,
    Always,
    Eventually,
    After,
    Until,
    Releases,
    Before,
    Once,
    Historically,
    Since,
    Triggered,
    Steps,
    For,
    But,
    Exactly,
    Bits,
    And,
    Or,
    Not,
    Implies,
    Iff,
    Else,
    Univ,
    None,
    Iden,
    Int,
    String,
    Sum,
    Deadlock,
    Option,
    Fact,
    Seq,
}

const KEYWORDS: &[(&str, Kw)] = &[
    ("sig", Kw::Sig),
    ("abstract", Kw::Abstract),
    ("extends", Kw::Extends),
    ("in", Kw::In),
    ("one", Kw::One),
    ("lone", Kw::Lone),
    ("some", Kw::Some),
    ("set", Kw::Set),
    ("no", Kw::No),
    ("all", Kw::All),
    ("disj", Kw::Disj),
    ("var", Kw::Var),
    ("enum", Kw::Enum),
    ("pred", Kw::Pred),
    ("fun", Kw::Fun),
    ("let", Kw::Let),
    ("action", Kw::Action),
    ("init", Kw::Init),
    ("invariant", Kw::Invariant),
    ("assert", Kw::Assert),
    ("check", Kw::Check),
    ("run", Kw::Run),
    ("test", Kw::Test),
    ("expect", Kw::Expect),
    ("example", Kw::Example),
    ("always", Kw::Always),
    ("eventually", Kw::Eventually),
    ("after", Kw::After),
    ("until", Kw::Until),
    ("releases", Kw::Releases),
    ("before", Kw::Before),
    ("once", Kw::Once),
    ("historically", Kw::Historically),
    ("since", Kw::Since),
    ("triggered", Kw::Triggered),
    ("steps", Kw::Steps),
    ("for", Kw::For),
    ("but", Kw::But),
    ("exactly", Kw::Exactly),
    ("bits", Kw::Bits),
    ("and", Kw::And),
    ("or", Kw::Or),
    ("not", Kw::Not),
    ("implies", Kw::Implies),
    ("iff", Kw::Iff),
    ("else", Kw::Else),
    ("univ", Kw::Univ),
    ("none", Kw::None),
    ("iden", Kw::Iden),
    ("Int", Kw::Int),
    ("String", Kw::String),
    ("sum", Kw::Sum),
    ("deadlock", Kw::Deadlock),
    ("option", Kw::Option),
    ("fact", Kw::Fact),
    ("seq", Kw::Seq),
];

impl Kw {
    pub fn from_word(s: &str) -> Option<Kw> {
        KEYWORDS.iter().find(|(t, _)| *t == s).map(|&(_, k)| k)
    }

    pub fn as_str(self) -> &'static str {
        KEYWORDS
            .iter()
            .find(|(_, k)| *k == self)
            .map_or("?", |&(t, _)| t)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok {
    Ident(String),
    Int(i64),
    Str(String),
    /// バッククォートの atom（`` `O0 `` の `O0`）。
    Atom(String),
    Kw(Kw),
    Plus,
    Minus,
    Amp,
    PlusPlus,
    Arrow,
    Dot,
    /// `>>`
    Join,
    /// `<:`
    DomRestr,
    /// `:>`
    RanRestr,
    Tilde,
    Caret,
    Star,
    Hash,
    Eq,
    Neq,
    Lt,
    Gt,
    Le,
    Ge,
    Bang,
    AndAnd,
    OrOr,
    /// `=>`
    FatArrow,
    /// `<=>`
    IffArrow,
    Bar,
    Colon,
    Comma,
    LBracket,
    RBracket,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Prime,
    /// `;`（連接）
    Semi,
    Eof,
}

impl Tok {
    /// 診断に出す表記。
    pub fn text(&self) -> String {
        match self {
            Tok::Ident(s) => s.clone(),
            Tok::Int(n) => n.to_string(),
            Tok::Str(s) => format!("\"{s}\""),
            Tok::Atom(s) => format!("`{s}"),
            Tok::Kw(k) => k.as_str().to_string(),
            Tok::Plus => "+".into(),
            Tok::Minus => "-".into(),
            Tok::Amp => "&".into(),
            Tok::PlusPlus => "++".into(),
            Tok::Arrow => "->".into(),
            Tok::Dot => ".".into(),
            Tok::Join => ">>".into(),
            Tok::DomRestr => "<:".into(),
            Tok::RanRestr => ":>".into(),
            Tok::Tilde => "~".into(),
            Tok::Caret => "^".into(),
            Tok::Star => "*".into(),
            Tok::Hash => "#".into(),
            Tok::Eq => "=".into(),
            Tok::Neq => "!=".into(),
            Tok::Lt => "<".into(),
            Tok::Gt => ">".into(),
            Tok::Le => "<=".into(),
            Tok::Ge => ">=".into(),
            Tok::Bang => "!".into(),
            Tok::AndAnd => "&&".into(),
            Tok::OrOr => "||".into(),
            Tok::FatArrow => "=>".into(),
            Tok::IffArrow => "<=>".into(),
            Tok::Bar => "|".into(),
            Tok::Colon => ":".into(),
            Tok::Comma => ",".into(),
            Tok::LBracket => "[".into(),
            Tok::RBracket => "]".into(),
            Tok::LParen => "(".into(),
            Tok::RParen => ")".into(),
            Tok::LBrace => "{".into(),
            Tok::RBrace => "}".into(),
            Tok::Prime => "'".into(),
            Tok::Semi => ";".into(),
            Tok::Eof => "end of file".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: Tok,
    pub span: Span,
}
