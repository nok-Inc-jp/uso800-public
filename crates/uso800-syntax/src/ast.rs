//! 構文木（AST）。すべてのノードがバイト範囲 `span` を持つ。

use crate::span::Span;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ident {
    pub text: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub decls: Vec<Decl>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decl {
    pub kind: DeclKind,
    pub span: Span,
    /// `private`（モジュールの外から見えない。Round 16）。
    pub private: bool,
    /// 開いたモジュールから来た宣言か（`uso800_core::modules` が作る。位置 `span` は `open` の位置に寄せてある）。
    pub imported: bool,
}

impl Decl {
    /// `check` / `run` か。
    pub fn is_command(&self) -> bool {
        matches!(self.kind, DeclKind::Check(_) | DeclKind::Run(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DeclKind {
    Sig(SigDecl),
    Enum(EnumDecl),
    Init(Block),
    Invariant {
        name: Option<Ident>,
        body: Block,
    },
    Pred(PredDecl),
    Fun(FunDecl),
    Macro(MacroDecl),
    Action(ActionDecl),
    Assert {
        name: Ident,
        body: Block,
    },
    Check(CheckDecl),
    Run(RunDecl),
    TestExpect(TestExpectDecl),
    Example(ExampleDecl),
    /// `inst 名前 { Order = `o1 + `o2  items in `o1 -> `i1 }`（部分インスタンス。Round 26）。
    Inst(InstDecl),
    /// `assert P is sufficient for Q`（性質の関係。Round 19）。
    RelAssert(RelAssertDecl),
    /// `test suite for 述語 { … }`（Round 19）。
    TestSuite(TestSuiteDecl),
    Option(OptionDecl),
    /// `module 名前[引数, ...]`（Round 16）。
    Module(ModuleDecl),
    /// `open パス[引数, ...] [as 別名]`（Round 16）。
    Open(OpenDecl),
    /// `refines "抽象.uso" as A { map … action … }`（設計の詳細化。Round 29）。
    Refines(RefinesDecl),
}

/// `refines "抽象.uso" as A { … }`（Round 29。docs/spec/grammar.md 24 章）。
#[derive(Clone, Debug, PartialEq)]
pub struct RefinesDecl {
    /// 抽象の仕様のパス（文字列リテラルの中身。`.uso` はあってもなくてもよい）。
    pub path: String,
    pub path_span: Span,
    /// 抽象の名前に付ける接頭辞（`A` なら `A/Paid`）。
    pub alias: Ident,
    pub items: Vec<RefineItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RefineItem {
    Map(RefineMap),
    Action(RefineAction),
}

/// `map Sig.field[x] = 式`（抽象の `var` フィールドを、具象の式で決める。`[x]` を省くと持ち主の名前は `this`）。
#[derive(Clone, Debug, PartialEq)]
pub struct RefineMap {
    pub sig: Ident,
    pub field: Ident,
    pub binder: Option<Ident>,
    pub value: Expr,
    pub span: Span,
}

/// `action 名前[引数] simulates A.操作[引数]` / `action 名前[引数] stutters`。
#[derive(Clone, Debug, PartialEq)]
pub struct RefineAction {
    pub name: Ident,
    /// 具象の操作の引数に付ける名前（具象の宣言の引数と、順に対応する）。
    pub params: Vec<Ident>,
    pub kind: RefineActionKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RefineActionKind {
    /// 抽象にとってはスタッター（抽象の 0 歩）。
    Stutters,
    /// 抽象の操作の 1 歩。
    Simulates {
        alias: Ident,
        action: Ident,
        args: Vec<Expr>,
    },
}

/// `module util/ordering[exactly elem]`。
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleDecl {
    pub name: Ident,
    pub params: Vec<ModuleParam>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModuleParam {
    /// `exactly` つきの引数に渡した sig は、スコープがちょうどその数になる。
    pub exactly: bool,
    pub name: Ident,
}

/// `open util/ordering[A] as o`。`path` は `/` を含みうる名前（字句解析が 1 つの名前にまとめる）。
#[derive(Clone, Debug, PartialEq)]
pub struct OpenDecl {
    pub path: Ident,
    pub args: Vec<Ident>,
    pub alias: Option<Ident>,
}

/// `{ ... }`（並べた式は and）。
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub exprs: Vec<Expr>,
    pub span: Span,
}

/// 宣言の多重度（`one` `lone` `some` `set`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclMult {
    One,
    Lone,
    Some,
    Set,
}

impl DeclMult {
    pub fn as_str(self) -> &'static str {
        match self {
            DeclMult::One => "one",
            DeclMult::Lone => "lone",
            DeclMult::Some => "some",
            DeclMult::Set => "set",
        }
    }
}

/// シグネチャ自体の多重度（`one sig` など）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SigMult {
    One,
    Lone,
    Some,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParentKind {
    Extends,
    In,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SigParent {
    pub kind: ParentKind,
    pub name: Ident,
    /// `sig B in A + C` の `C` 以降（Round 16。`in` のときだけ。`extends` に書いたら構文エラー）。
    pub more: Vec<Ident>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SigDecl {
    pub is_var: bool,
    pub is_abstract: bool,
    pub mult: Option<SigMult>,
    pub names: Vec<Ident>,
    pub parent: Option<SigParent>,
    pub fields: Vec<Field>,
    /// モジュールの `exactly` の引数に渡された sig（スコープをちょうどの数にする。`uso800_core::modules` が立てる）。
    pub force_exact: bool,
    /// 標準ライブラリ `util/ordering` の順序の sig（`Ord`）。`uso800_core::modules` が立てる。
    /// 翻訳が、順序を原子の番号の順に固定してよい sig かどうかの目印（Round 20）。
    pub order_ord: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub is_var: bool,
    /// 名前の前の `disj`（`disj f, g: B`。同じ持ち主の中で、これらのフィールドの値が互いに素。Round 16）。
    pub disj: bool,
    pub names: Vec<Ident>,
    /// `:` のあとの `disj`（`f: disj B`。持ち主が違えば値が互いに素。Round 16）。
    pub ty_disj: bool,
    pub mult: Option<DeclMult>,
    /// `f: seq T`（Round 16。列。`mult` とは同時に書けない）。`ty` は `T`。
    pub seq: bool,
    /// 型の式。ここでだけ矢印に多重度を付けられる。
    pub ty: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumDecl {
    pub name: Ident,
    pub variants: Vec<Ident>,
}

/// 変数の宣言 `[disj] a, b: [mult] expr`（引数・量化子・内包で共通）。
#[derive(Clone, Debug, PartialEq)]
pub struct VarDecl {
    pub disj: bool,
    pub names: Vec<Ident>,
    pub mult: Option<DeclMult>,
    /// `s: seq T`（Round 16）。`ty` は `T`。
    pub seq: bool,
    pub ty: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PredDecl {
    pub name: Ident,
    pub params: Vec<VarDecl>,
    pub body: Block,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FunDecl {
    pub name: Ident,
    pub params: Vec<VarDecl>,
    pub ret_mult: Option<DeclMult>,
    /// `fun f[..]: seq T`（Round 16）。`ret` は `T`。
    pub ret_seq: bool,
    pub ret: Expr,
    pub body: Block,
}

/// トップレベルの `let name[params] = expr`。
#[derive(Clone, Debug, PartialEq)]
pub struct MacroDecl {
    pub name: Ident,
    pub params: Vec<Ident>,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActionDecl {
    pub name: Ident,
    pub params: Vec<VarDecl>,
    pub body: Block,
    /// 公平性の指定（`fair action`・`strong fair action`。Round 17 の [案]）。
    pub fair: Option<FairSpec>,
}

/// 操作の公平性の指定。`fair` は弱い、`strong fair` は強い。`any` は操作全体で 1 つ（引数ごとにしない）。
#[derive(Clone, Debug, PartialEq)]
pub struct FairSpec {
    pub strong: bool,
    /// `fair any action`: 引数のどれかで実行すればよい（操作全体の公平性）。なければ引数の組ごと。
    pub any: bool,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CheckTarget {
    Name(Ident),
    Deadlock(Span),
    Block(Block),
    /// `check inductive 名前`（帰納性の検査。Round 12 の実装 [案]）。
    Inductive(Ident),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckDecl {
    pub target: CheckTarget,
    pub scope: Option<Scope>,
    /// `minimize`・`maximize`（最小の反例。Round 26）。
    pub objective: Option<Objective>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunDecl {
    pub name: Option<Ident>,
    pub body: Option<Block>,
    pub scope: Option<Scope>,
    /// `minimize`・`maximize`（最小の例。Round 26）。
    pub objective: Option<Objective>,
}

/// 最小化・最大化の目的（`minimize atoms`・`minimize #Order, #Item`・`maximize sum o: Order | o.size`。Round 26）。
/// 項目を先に書いたものほど優先する（辞書式）。
#[derive(Clone, Debug, PartialEq)]
pub struct Objective {
    pub items: Vec<ObjectiveItem>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectiveItem {
    /// `maximize` の項目か（`minimize` なら `false`）。
    pub maximize: bool,
    /// 目的の式。`atoms`（名前 1 つ）なら原子の総数、整数の式ならその値、集合の式ならその大きさ。
    pub expr: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    /// `for N` の N（全シグネチャ共通）。
    pub default: Option<(i64, Span)>,
    pub items: Vec<TypeScope>,
    /// `inst 名前`（部分インスタンスの指定。Round 26）。
    pub inst: Option<Ident>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeScope {
    pub exactly: bool,
    pub count: i64,
    pub target: ScopeTarget,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScopeTarget {
    Sig(Ident),
    Steps,
    Bits,
    /// `N seq`（列の長さの上限。Round 16）。
    Seq,
    /// `unbounded steps`（トレースの長さに上限を置かない。Round 17。`count` は使わない）。
    UnboundedSteps,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expectation {
    Sat,
    Unsat,
    Theorem,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestCase {
    pub name: Ident,
    pub body: Block,
    pub scope: Option<Scope>,
    pub expect: Expectation,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestExpectDecl {
    pub cases: Vec<TestCase>,
}

/// 性質の関係（`assert P is … Q`。Round 19）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// `P is sufficient for Q`（P ならば Q）。
    Sufficient,
    /// `P is necessary for Q`（Q ならば P）。
    Necessary,
    /// `P is consistent with Q`（P と Q が同時に成り立つ解がある）。
    Consistent,
    /// `P is inconsistent with Q`（P と Q が同時に成り立つ解がない）。
    Inconsistent,
}

impl Relation {
    /// 書き方（`sufficient for` など）。
    pub fn phrase(self) -> &'static str {
        match self {
            Relation::Sufficient => "sufficient for",
            Relation::Necessary => "necessary for",
            Relation::Consistent => "consistent with",
            Relation::Inconsistent => "inconsistent with",
        }
    }
}

/// `assert [ラベル:] P is sufficient for Q [for スコープ]`。P と Q は論理式（述語の名前・`{ … }`・量化など）。
#[derive(Clone, Debug, PartialEq)]
pub struct RelAssertDecl {
    pub label: Option<Ident>,
    pub p: Expr,
    pub relation: Relation,
    pub q: Expr,
    pub scope: Option<Scope>,
}

/// `test suite for 述語 { example … assert … test expect { … } }`。
#[derive(Clone, Debug, PartialEq)]
pub struct TestSuiteDecl {
    pub pred: Ident,
    /// `example`・`assert`（性質の関係）・`test expect` だけ。
    pub items: Vec<Decl>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assignment {
    pub name: Ident,
    pub value: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExampleDecl {
    pub name: Ident,
    pub body: Block,
    pub assignments: Vec<Assignment>,
}

/// `inst` の 1 行の演算子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstOp {
    /// `=`（下界も上界もこの値）。
    Exact,
    /// `in`（上界。これより多くは入らない）。
    Upper,
    /// `ni`（下界。これは必ず入る）。
    Lower,
}

impl InstOp {
    pub fn text(self) -> &'static str {
        match self {
            InstOp::Exact => "=",
            InstOp::Upper => "in",
            InstOp::Lower => "ni",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstItem {
    pub name: Ident,
    pub op: InstOp,
    pub value: Expr,
    pub span: Span,
}

/// `inst 名前 { sig か field の名前 (=|in|ni) 原子の式 ... }`（Round 26）。
#[derive(Clone, Debug, PartialEq)]
pub struct InstDecl {
    pub name: Ident,
    pub items: Vec<InstItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OptionValue {
    Name(Ident),
    Int(i64, Span),
}

#[derive(Clone, Debug, PartialEq)]
pub struct OptionDecl {
    pub name: Ident,
    pub value: Option<OptionValue>,
}

// ---- 式 ----

/// 関係の式と論理式で共通の型（区別は型検査でする）。
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    /// 括弧で囲まれていたか（E0203 の判定に使う）。`span` は括弧を含む。
    pub paren: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    /// `~`
    Transpose,
    /// `^`
    Closure,
    /// `*`
    ReflClosure,
    /// `#`
    Card,
    Not,
    Always,
    Eventually,
    After,
    /// `before F`（前の状態で。最初の状態では偽）
    Before,
    /// `once F`（これまでのどこかで）
    Once,
    /// `historically F`（これまですべて）
    Historically,
}

impl UnOp {
    pub fn as_str(self) -> &'static str {
        match self {
            UnOp::Transpose => "~",
            UnOp::Closure => "^",
            UnOp::ReflClosure => "*",
            UnOp::Card => "#",
            UnOp::Not => "not",
            UnOp::Always => "always",
            UnOp::Eventually => "eventually",
            UnOp::After => "after",
            UnOp::Before => "before",
            UnOp::Once => "once",
            UnOp::Historically => "historically",
        }
    }
}

/// 式としての多重度（`some e` など）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mult {
    No,
    Some,
    Lone,
    One,
}

impl Mult {
    pub fn as_str(self) -> &'static str {
        match self {
            Mult::No => "no",
            Mult::Some => "some",
            Mult::Lone => "lone",
            Mult::One => "one",
        }
    }
}

/// 矢印のそばの多重度。`set` は書けない（書かないのと同じ意味なので、書き方を1つに絞る。Round 5）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowMult {
    One,
    Lone,
    Some,
}

impl ArrowMult {
    pub fn as_str(self) -> &'static str {
        match self {
            ArrowMult::One => "one",
            ArrowMult::Lone => "lone",
            ArrowMult::Some => "some",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Union,
    Inter,
    Diff,
    /// `>>`（関係の結合）
    Join,
    DomRestr,
    RanRestr,
    Override,
    In,
    Eq,
    Neq,
    /// 否定の比較 `!in`・`not in`（Alloy と同じ。意味は `not (a in b)`。2026-12-01）。
    /// `not (a in b)` の木にしないのは、中の `a in b` のソースの範囲が `!` をまたいでしまうため
    /// （範囲で書き換える道具が `!` を落とす）。`not =` は `Neq` にする
    NotIn,
    /// `!<`・`not <`
    NotLt,
    /// `!>`・`not >`
    NotGt,
    /// `!<=`・`not <=`
    NotLe,
    /// `!>=`・`not >=`
    NotGe,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    Implies,
    Iff,
    Until,
    Releases,
    Since,
    Triggered,
    /// `a ; b`（= `a and after b`）
    Seq,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Union => "+",
            BinOp::Inter => "&",
            BinOp::Diff => "-",
            BinOp::Join => ">>",
            BinOp::DomRestr => "<:",
            BinOp::RanRestr => ":>",
            BinOp::Override => "++",
            BinOp::In => "in",
            BinOp::Eq => "=",
            BinOp::Neq => "!=",
            BinOp::NotIn => "!in",
            BinOp::NotLt => "!<",
            BinOp::NotGt => "!>",
            BinOp::NotLe => "!<=",
            BinOp::NotGe => "!>=",
            BinOp::Lt => "<",
            BinOp::Gt => ">",
            BinOp::Le => "<=",
            BinOp::Ge => ">=",
            BinOp::And => "and",
            BinOp::Or => "or",
            BinOp::Implies => "implies",
            BinOp::Iff => "iff",
            BinOp::Until => "until",
            BinOp::Releases => "releases",
            BinOp::Since => "since",
            BinOp::Triggered => "triggered",
            BinOp::Seq => ";",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quant {
    All,
    Some,
    No,
    Lone,
    One,
    Sum,
}

impl Quant {
    pub fn as_str(self) -> &'static str {
        match self {
            Quant::All => "all",
            Quant::Some => "some",
            Quant::No => "no",
            Quant::Lone => "lone",
            Quant::One => "one",
            Quant::Sum => "sum",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LetBinding {
    pub name: Ident,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Name(String),
    Int(i64),
    Str(String),
    /// バッククォートの atom（`O0` のように名前だけを持つ）。
    Atom(String),
    Univ,
    None,
    Iden,
    /// `x.f` / `x.f'`
    Field {
        base: Box<Expr>,
        field: Ident,
        primed: bool,
    },
    /// フィールド参照以外への後置 `'`。
    Prime(Box<Expr>),
    Call {
        name: Ident,
        args: Vec<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    /// 式の多重度（`some e`）。
    Mult {
        mult: Mult,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Arrow {
        lhs: Box<Expr>,
        lhs_mult: Option<ArrowMult>,
        rhs_mult: Option<ArrowMult>,
        rhs: Box<Expr>,
    },
    /// `F implies G else H` / `F => e1 else e2`
    IfElse {
        cond: Box<Expr>,
        then: Box<Expr>,
        else_: Box<Expr>,
    },
    Quant {
        quant: Quant,
        decls: Vec<VarDecl>,
        body: Box<Expr>,
    },
    Let {
        bindings: Vec<LetBinding>,
        body: Box<Expr>,
    },
    Comprehension {
        decls: Vec<VarDecl>,
        body: Box<Expr>,
    },
    /// 並べた式（and）。
    Block(Vec<Expr>),
}
