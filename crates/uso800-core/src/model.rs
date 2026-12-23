//! 名前を解決し型を付けた仕様（型付き IR）。
//!
//! 型検査（`typeck`）が AST からこの `Model` を作る。次の段（Rel-IR への変換）はこの
//! `Model` だけを読む。性質は次のとおり。
//!
//! - すべての名前は ID（`SigId` など）に解決済み。ローカル変数（引数・量化子・`let`・内包の変数）
//!   は束縛ごとに別々の `VarId` を持つ（同じ名前でも別の束縛なら別の ID。影になった変数も区別できる）
//! - すべての式（`TExpr`）に `Sort`（真偽値・整数・関係）が付く。関係には項数と、各列の型がある
//! - トップレベルの `let` マクロは使われた場所で展開済み（`TExpr` にマクロの呼び出しは残らない）
//! - `enum` は「abstract な sig と、値ごとの `one sig`」に展開済み（`Sig::enum_kind` で見分けられる）
//! - ブロック `{ a b }` は `And([a, b])`。要素が 1 つのブロックは中身そのもの
//! - `Sort::Error` と `TExprKind::Error` は、診断（エラー）が出ているときにだけ現れる。
//!   `typeck::load` は、エラーがなければ（警告だけなら）`Some(Model)` を返し、その `Model` には現れない
//!
//! 整数は `Sort::Int`。`Int` という名前（整数の集合）は `TExprKind::IntSet` の関係（1項）で、
//! 整数と「`Int` だけを含む 1 項の関係」は型検査で相互に使える（`x: Int` の `x` を `plus[x, 1]` に渡せる）。

use std::collections::{BTreeSet, HashMap, HashSet};

use uso800_syntax::Span;
pub use uso800_syntax::ast::{
    ArrowMult, DeclMult, Expectation, InstOp, Mult, Quant, Relation, SigMult,
};

macro_rules! id_type {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub u32);
        impl $name {
            /// `Model` の対応する `Vec` の添字。
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

id_type!(
    /// `Model::sigs` の添字。
    SigId
);
id_type!(
    /// `Model::fields` の添字。
    FieldId
);
id_type!(
    /// `Model::preds` の添字。
    PredId
);
id_type!(
    /// `Model::funs` の添字。
    FunId
);
id_type!(
    /// `Model::asserts` の添字。
    AssertId
);
id_type!(
    /// `Model::actions` の添字（操作の発生 `a[args]` が指す操作。Round 26）。
    ActionId
);
id_type!(
    /// `Model::vars` の添字。束縛の出現ごとに 1 つ（引数・量化子・`let`・内包）。
    VarId
);

// ---- 型 ----

/// 関係の 1 つの列がとりうる原子の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Base {
    /// 最上位の sig（継承の根）。部分 sig も根の下にまとめて数える。
    Sig(SigId),
    Int,
    Str,
}

/// 1 列の型。`Univ` はなんでもよい。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColType {
    Univ,
    Atoms(BTreeSet<Base>),
}

impl ColType {
    pub fn of(b: Base) -> ColType {
        ColType::Atoms(BTreeSet::from([b]))
    }

    /// 和（`Univ` が吸収する）。
    pub fn union(&self, other: &ColType) -> ColType {
        match (self, other) {
            (ColType::Atoms(a), ColType::Atoms(b)) => ColType::Atoms(a | b),
            _ => ColType::Univ,
        }
    }

    /// 積。空になるときは `self` を返す（型の絞り込みで誤って空にしないため）。
    pub fn intersect_or_self(&self, other: &ColType) -> ColType {
        match (self, other) {
            (ColType::Univ, o) => o.clone(),
            (s, ColType::Univ) => s.clone(),
            (ColType::Atoms(a), ColType::Atoms(b)) => {
                let i: BTreeSet<Base> = a & b;
                if i.is_empty() {
                    self.clone()
                } else {
                    ColType::Atoms(i)
                }
            }
        }
    }

    pub fn may_contain(&self, b: Base) -> bool {
        match self {
            ColType::Univ => true,
            ColType::Atoms(s) => s.contains(&b),
        }
    }

    /// 整数の原子だけの列か。
    pub fn is_int_only(&self) -> bool {
        matches!(self, ColType::Atoms(s) if s.len() == 1 && s.contains(&Base::Int))
    }
}

/// 関係の型。`arity == columns.len()`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelType {
    pub arity: usize,
    pub columns: Vec<ColType>,
}

impl RelType {
    pub fn new(columns: Vec<ColType>) -> RelType {
        RelType {
            arity: columns.len(),
            columns,
        }
    }

    pub fn unary(c: ColType) -> RelType {
        RelType::new(vec![c])
    }

    /// 整数の 1 項（`Int` の部分集合）か。
    pub fn is_int_set(&self) -> bool {
        self.arity == 1 && self.columns[0].is_int_only()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sort {
    Bool,
    Int,
    Rel(RelType),
    /// 診断が出たあとの連鎖的なエラーを止めるための印。
    Error,
}

impl Sort {
    pub fn arity(&self) -> Option<usize> {
        match self {
            Sort::Rel(r) => Some(r.arity),
            _ => None,
        }
    }

    pub fn rel(&self) -> Option<&RelType> {
        match self {
            Sort::Rel(r) => Some(r),
            _ => None,
        }
    }
}

// ---- 宣言 ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnumKind {
    /// `enum` から作った abstract sig。
    Enum,
    /// `enum` の値（`one sig`）。
    EnumValue,
}

#[derive(Clone, Debug)]
pub struct Sig {
    pub name: String,
    pub span: Span,
    /// `extends` の親。部分集合 sig（`sig B in A`）は `parent` を持たず、`subset_of` に親を持つ。
    pub parent: Option<SigId>,
    pub children: Vec<SigId>,
    /// `sig B in A + C` の `A`・`C`（部分集合 sig のときだけ空でない。Round 16）。
    /// B の原子は、これらの和の原子のうち、B に入れたものだけ。ほかの sig と互いに素でなくてよい。
    pub subset_of: Vec<SigId>,
    pub is_abstract: bool,
    pub mult: Option<SigMult>,
    pub is_var: bool,
    pub enum_kind: Option<EnumKind>,
    pub fields: Vec<FieldId>,
    /// モジュールの `exactly` の引数に渡された sig（`open util/ordering[A]` の `A`）。
    /// スコープ（書かなければ既定）がちょうどの数になる（Round 16）。
    pub force_exact: bool,
    /// 標準ライブラリ `util/ordering` の順序の sig（`Ord`。フィールド `Lt` が順序そのもの。Round 20）。
    pub order_ord: bool,
}

impl Sig {
    /// 部分集合 sig（`sig B in A`）か。
    pub fn is_subset(&self) -> bool {
        !self.subset_of.is_empty()
    }

    /// 継承の根（`extends` も `in` もない最上位の sig）か。原子の置き場（pool）を持つのは根だけ。
    pub fn is_root(&self) -> bool {
        self.parent.is_none() && self.subset_of.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub name: String,
    pub span: Span,
    pub owner: SigId,
    /// `f: disj T`: 持ち主が違えば値が互いに素（`all disj a, b: Owner | no a.f & b.f`。Round 16）。
    pub disj_across: bool,
    pub is_var: bool,
    /// 宣言の多重度（書かなければ `One`）。
    pub mult: DeclMult,
    /// 多重度を明示して書いたか（Round 6 で追加。矢印の型 `A -> B` では、書かなければ `set` 扱いにするため）。
    pub mult_written: bool,
    /// 宣言した型（`A one -> lone B` のような矢印の多重度つきでもよい）。
    pub ty: TExpr,
    /// `1 + ty の項数`。裸の `f`（関係全体）は `owner -> ty` で、この項数。
    pub arity: usize,
    /// `f: seq T`（Round 16）。`ty` は `SeqInts -> lone T`。0 から連続した添字だけを持つ制約は、
    /// 型検査が invariant として足す。表示（`[a, b, c]`）と Alloy への書き出し（`seq T`）がこの印を使う。
    pub seq: bool,
}

#[derive(Clone, Debug)]
pub struct PredDef {
    pub name: String,
    pub span: Span,
    pub params: Vec<VarId>,
    /// `disj` を付けた引数の組（同じ宣言行の引数どうしは別々の原子）。
    pub disj_groups: Vec<Vec<VarId>>,
    pub body: TExpr,
    /// 列（`seq`）の組み込みの述語（`isEmpty` など。Round 16）。Alloy では `util/sequniv` の同名の述語を使う。
    pub seq_op: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub struct FunDef {
    pub name: String,
    pub span: Span,
    pub params: Vec<VarId>,
    pub disj_groups: Vec<Vec<VarId>>,
    /// 宣言した戻り値の型。
    pub ret: RelType,
    pub ret_mult: DeclMult,
    pub body: TExpr,
    /// 列（`seq`）の組み込みの関数（`first` など。Round 16）。Alloy では `util/sequniv` の同名の関数を使う。
    pub seq_op: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub struct AssertDef {
    pub name: String,
    pub span: Span,
    pub body: TExpr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FactKind {
    /// 初期状態でだけ成り立つ。
    Init,
    /// すべての状態で成り立つ（名前は任意）。
    Invariant(Option<String>),
}

#[derive(Clone, Debug)]
pub struct Fact {
    pub kind: FactKind,
    pub span: Span,
    pub body: TExpr,
}

/// 操作の本体で `var` な値がどう触れられているか（grammar 3.6 のフレーム規則）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameKind {
    /// `f'` が出てこない。`f' = f`。
    Untouched,
    /// 出てくる `f'` がすべて `x.f'`（`x` はこの操作の引数）。`f` のうちその引数の行だけが自由で、
    /// ほかの行は変わらない。
    Rows(Vec<VarId>),
    /// それ以外の形で触れている。自動のフレームは効かない（警告 E0410）。
    Full,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameInfo {
    /// すべての `var` フィールドについて 1 つずつ（`Model::fields` の順）。
    pub fields: Vec<(FieldId, FrameKind)>,
    /// すべての `var sig` について 1 つずつ（`Rows` にはならない）。
    pub sigs: Vec<(SigId, FrameKind)>,
}

impl FrameInfo {
    pub fn field(&self, f: FieldId) -> Option<&FrameKind> {
        self.fields.iter().find(|(x, _)| *x == f).map(|(_, k)| k)
    }

    pub fn sig(&self, s: SigId) -> Option<&FrameKind> {
        self.sigs.iter().find(|(x, _)| *x == s).map(|(_, k)| k)
    }
}

#[derive(Clone, Debug)]
pub struct ActionDef {
    pub name: String,
    pub span: Span,
    pub params: Vec<VarId>,
    pub disj_groups: Vec<Vec<VarId>>,
    pub body: TExpr,
    pub frame: FrameInfo,
    /// 公平性の仮定（`fair action`・`strong fair action`。Round 17）。
    pub fair: Option<Fair>,
}

/// 操作の公平性（grammar 18 章）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fair {
    /// 強い公平性（`strong fair`）か、弱い公平性（`fair`）か。
    pub strong: bool,
    /// 操作全体で 1 つ（`fair any action`。引数のどれかで実行すればよい）。偽なら引数の組ごと。
    pub any: bool,
}

impl ActionDef {
    /// 操作の「ガード」: 本体の最上位の連言のうち、`'` も時相演算子も含まないもの。
    /// （`check deadlock` が「その操作を実行できるか」の近似に使う。事後条件の充足可能性までは見ない）
    pub fn guard<'a>(&'a self, model: &Model) -> Vec<&'a TExpr> {
        let parts: Vec<&TExpr> = match &self.body.kind {
            TExprKind::And(xs) => xs.iter().collect(),
            _ => vec![&self.body],
        };
        parts
            .into_iter()
            .filter(|e| model.is_current_state_only(e))
            .collect()
    }
}

/// `for` のあとのスコープ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScopeSpec {
    /// `for N` の N（全 sig 共通）。
    pub default: Option<i64>,
    pub per_sig: Vec<SigScope>,
    pub steps: Option<i64>,
    pub bits: Option<i64>,
    /// `N seq`（列の長さの上限。Round 16）。
    pub seq: Option<i64>,
    /// `unbounded steps`（トレースの長さに上限を置かない。Round 17）。
    pub unbounded_steps: bool,
    /// `inst 名前`（部分インスタンス。`Model::insts` の添字。Round 26）。
    pub inst: Option<usize>,
    /// `--inst-from` が自動で付けた `inst` なので、スコープの数が JSON の原子の数に満たなければ広げる（`exactly` は広げない。Round 35）。
    pub inst_widen: bool,
    /// 広げた記録（sig・もとの数・広げた数）。`adjust_scope` が書く（結果の `bounds.inst.widened`）。
    pub widened: Vec<(SigId, i64, i64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SigScope {
    pub sig: SigId,
    pub count: i64,
    pub exactly: bool,
}

#[derive(Clone, Debug)]
pub enum CheckTarget {
    Assert(AssertId),
    Deadlock,
    Block(TExpr),
    /// `check inductive 名前`。表明の本体は `always P`（P は現在の状態だけを見る式）に限る（型検査で確かめる）。
    Inductive(AssertId),
}

#[derive(Clone, Debug)]
pub enum CommandKind {
    Check(CheckTarget),
    /// `run pred`（`pred` あり・`body` なし）、`run { ... }` / `run name { ... }`（`body` あり）。
    Run {
        name: Option<String>,
        pred: Option<PredId>,
        body: Option<TExpr>,
    },
}

#[derive(Clone, Debug)]
pub struct Command {
    /// `check` と `run` を合わせた、ソース中の通し番号（0 始まり）。
    pub index: usize,
    pub kind: CommandKind,
    pub scope: ScopeSpec,
    pub span: Span,
    /// `minimize`・`maximize`（最小の反例・例。Round 26）。
    pub objective: Option<Objective>,
}

/// 最小化・最大化の目的（項目を先に書いたものほど優先する。辞書式。Round 26）。
#[derive(Clone, Debug)]
pub struct Objective {
    pub items: Vec<ObjectiveItem>,
}

#[derive(Clone, Debug)]
pub struct ObjectiveItem {
    pub maximize: bool,
    pub kind: ObjectiveKind,
    /// 元の書き方（結果に出す。`atoms`・`#Order`）。
    pub text: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ObjectiveKind {
    /// 原子の総数（`one sig`・enum の値を除く。時相なら、どれかの状態に存在する原子）。
    Atoms,
    /// 整数の式（状態 0 で評価する）。
    Int(TExpr),
}

#[derive(Clone, Debug)]
pub struct TestCase {
    pub name: String,
    pub span: Span,
    pub body: TExpr,
    pub scope: ScopeSpec,
    pub expect: Expectation,
    /// `assert P is sufficient for Q` などから作ったテストのとき、その関係（Round 19）。
    /// `body` は展開した式（`sufficient` は `P implies Q`、`necessary` は `Q implies P`、`consistent`・`inconsistent` は `P and Q`）。
    pub relation: Option<RelationInfo>,
    /// `test suite for 述語` の中に書かれたテストなら、その述語の名前（Round 19）。
    pub suite: Option<String>,
}

/// 性質の関係のテスト（`assert P is … Q`）の情報。
#[derive(Clone, Debug)]
pub struct RelationInfo {
    pub kind: Relation,
    /// P と Q の位置（結果に元の書き方を出すのに使う）。
    pub p_span: Span,
    pub q_span: Span,
    /// P と Q の式（空振りの診断で「P だけ」「Q だけ」を解くのに使う）。
    pub p: Box<TExpr>,
    pub q: Box<TExpr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExampleTarget {
    Sig(SigId),
    Field(FieldId),
}

/// `example` の値に出てくる 1 つの原子。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExampleAtom {
    /// `` `O0 `` のように名前をつけた原子。
    Named(String),
    /// `one sig`・enum の値の名前（`Paid` など）。その sig のただ 1 つの原子を指す。
    Sig(SigId),
    /// 整数（`inst` の整数のフィールドの値だけ。`example` には書けない。Round 37）。
    Int(i64),
}

/// `example` の 1 行（`Order = `O0 + `O1`）。原子の組の集合に解いてある。
#[derive(Clone, Debug)]
pub struct ExampleAssign {
    pub target: ExampleTarget,
    pub tuples: Vec<Vec<ExampleAtom>>,
    pub span: Span,
}

/// `inst` の 1 行（`Order = `o1 + `o2`・`items in `o1 -> `i1`）。原子の組の集合に解いてある（Round 26）。
#[derive(Clone, Debug)]
pub struct InstAssign {
    pub target: ExampleTarget,
    pub op: InstOp,
    pub tuples: Vec<Vec<ExampleAtom>>,
    pub span: Span,
}

/// 部分インスタンス（`inst 名前 { ... }`。Round 26）。
#[derive(Clone, Debug)]
pub struct InstDef {
    pub name: String,
    pub span: Span,
    pub assignments: Vec<InstAssign>,
    /// 名前をつけた原子と、それが入る階層の根の sig（初めて出てきた順）。型検査が決める。
    pub atoms: Vec<(String, SigId)>,
}

#[derive(Clone, Debug)]
pub struct ExampleDef {
    pub name: String,
    pub span: Span,
    pub body: TExpr,
    pub assignments: Vec<ExampleAssign>,
    /// `test suite for 述語` の中に書かれた example なら、その述語の名前（Round 19）。
    pub suite: Option<String>,
    /// 名前をつけた原子と、それが入る階層の根の sig（初めて出てきた順）。型検査が決める。
    pub atoms: Vec<(String, SigId)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverflowMode {
    /// 既定。オーバーフローするとその解は満たさない（警告つき）。
    Reject,
    /// 巻き戻す。
    Wrap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 何も起きないステップを許すか（既定 `true`）。
    pub stutter: bool,
    pub overflow: OverflowMode,
    /// 対称性の除去（lex-leader）をするか（既定 `true`。`option symmetry = off` で切る）。
    pub symmetry: bool,
    /// 公平性の仮定（`fair action`）を課すか（既定 `true`。`option fairness = off` で切る）。
    pub fairness: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            stutter: true,
            overflow: OverflowMode::Reject,
            symmetry: true,
            fairness: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LocalVar {
    pub name: String,
    pub span: Span,
    pub sort: Sort,
    /// 宣言の多重度（引数・量化子。`let` の変数は `One`）。
    pub decl_mult: DeclMult,
    /// 宣言した範囲の式（引数だけ。Round 6 で追加。`run` の引数を範囲から選ぶのに使う）。
    pub domain: Option<Box<TExpr>>,
    /// `s: seq T` と書いた引数（Round 17）。値は（添字, 要素）の 2 項の関係で、ログでは要素の並びで書く。
    pub seq: bool,
}

// ---- 式 ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    In,
    Eq,
    Neq,
    Lt,
    Gt,
    Le,
    Ge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntOpKind {
    Plus,
    Minus,
    Mul,
    Div,
    Rem,
}

#[derive(Clone, Debug)]
pub struct QuantDecl {
    /// `a, b: A` のまとまり。`domain` は 1 項。
    pub vars: Vec<VarId>,
    /// `disj` つき（`vars` は互いに別の原子）。
    pub disj: bool,
    pub domain: TExpr,
}

#[derive(Clone, Debug)]
pub struct TExpr {
    pub kind: TExprKind,
    pub sort: Sort,
    pub span: Span,
}

type B = Box<TExpr>;

#[derive(Clone, Debug)]
pub enum TExprKind {
    Error,
    Sig(SigId),
    /// 裸のフィールド名（関係全体 `owner -> ty`）。
    Field(FieldId),
    Var(VarId),
    Univ,
    None,
    Iden,
    /// 名前 `Int`（整数の集合）。
    IntSet,
    /// 列の添字の集合 `0 .. N-1`（`N seq` の N。Alloy の `seq/Int`。Round 16）。
    SeqInts,
    /// 名前 `String`（文字列の集合）。
    StringSet,
    Int(i64),
    Str(String),
    /// `` `O0 `` の atom（名前だけ）。
    Atom(String),
    Union(B, B),
    Inter(B, B),
    Diff(B, B),
    Override(B, B),
    /// `a >> b`
    Join(B, B),
    /// `a -> b`（宣言の型のときだけ矢印の多重度がありうる）
    Product {
        lhs: B,
        lhs_mult: Option<ArrowMult>,
        rhs_mult: Option<ArrowMult>,
        rhs: B,
    },
    DomRestr(B, B),
    RanRestr(B, B),
    Transpose(B),
    Closure(B),
    ReflClosure(B),
    /// `x.f` / `x.f'`。意味は `base >> f`（`primed` なら次の状態の `f`）。`base` は 1 項。
    FieldRef {
        base: B,
        field: FieldId,
        primed: bool,
    },
    /// フィールド参照以外への `'`。
    Prime(B),
    Card(B),
    /// `plus[a, b]` など。
    IntOp {
        op: IntOpKind,
        args: Vec<TExpr>,
    },
    Mult {
        mult: Mult,
        e: B,
    },
    Compare {
        op: CmpOp,
        lhs: B,
        rhs: B,
    },
    Not(B),
    And(Vec<TExpr>),
    Or(Vec<TExpr>),
    Implies(B, B),
    Iff(B, B),
    /// 条件式（式でも論理式でもよい）。
    IfElse {
        cond: B,
        then: B,
        else_: B,
    },
    /// `sum` のときは `body` が整数で、全体も整数。
    Quant {
        quant: Quant,
        decls: Vec<QuantDecl>,
        body: B,
    },
    /// 前の束縛は後ろの束縛から見える。
    Let {
        bindings: Vec<(VarId, TExpr)>,
        body: B,
    },
    Comprehension {
        decls: Vec<QuantDecl>,
        body: B,
    },
    CallPred {
        pred: PredId,
        args: Vec<TExpr>,
    },
    CallFun {
        fun: FunId,
        args: Vec<TExpr>,
    },
    Always(B),
    Eventually(B),
    After(B),
    Until(B, B),
    /// `a releases b`（未来。`not (not a until not b)`）
    Releases(B, B),
    /// `before a`（前の状態で。最初の状態では偽）
    Before(B),
    /// `once a`（過去: これまでのどこかで）
    Once(B),
    /// `historically a`（過去: これまですべて）
    Historically(B),
    /// `a since b`（過去: b が成り立ったあと、a がずっと成り立つ）
    Since(B, B),
    /// `a triggered b`（過去: `not (not a since not b)`）
    Triggered(B, B),
    /// 操作の発生 `a[args]`（Round 26。grammar 21 章）。位置 `i` で、遷移 `i → i+1` が操作 `a` の（`args` で
    /// 実行した）本体とフレームを満たすとき真。引数は呼んだ時点（位置 `i`）の値。操作の本体・述語の中の発生は型検査が断る。
    Occurs {
        action: ActionId,
        args: Vec<TExpr>,
    },
}

impl TExpr {
    pub fn new(kind: TExprKind, sort: Sort, span: Span) -> TExpr {
        TExpr { kind, sort, span }
    }

    pub fn error(span: Span) -> TExpr {
        TExpr::new(TExprKind::Error, Sort::Error, span)
    }

    pub fn is_error(&self) -> bool {
        self.sort == Sort::Error
    }

    /// 直接の子（式の木をたどるための共通の入り口）。
    pub fn children(&self) -> Vec<&TExpr> {
        use TExprKind::*;
        match &self.kind {
            Error | Sig(_) | Field(_) | Var(_) | Univ | None | Iden | IntSet | SeqInts
            | StringSet | Int(_) | Str(_) | Atom(_) => vec![],
            Union(a, b)
            | Inter(a, b)
            | Diff(a, b)
            | Override(a, b)
            | Join(a, b)
            | DomRestr(a, b)
            | RanRestr(a, b)
            | Implies(a, b)
            | Iff(a, b)
            | Until(a, b)
            | Releases(a, b)
            | Since(a, b)
            | Triggered(a, b) => {
                vec![a, b]
            }
            Product { lhs, rhs, .. } | Compare { lhs, rhs, .. } => vec![lhs, rhs],
            Transpose(e) | Closure(e) | ReflClosure(e) | Prime(e) | Card(e) | Not(e)
            | Always(e) | Eventually(e) | After(e) | Before(e) | Once(e) | Historically(e) => {
                vec![e]
            }
            FieldRef { base, .. } => vec![base],
            Mult { e, .. } => vec![e],
            IntOp { args, .. }
            | CallPred { args, .. }
            | CallFun { args, .. }
            | Occurs { args, .. } => args.iter().collect(),
            And(v) | Or(v) => v.iter().collect(),
            IfElse { cond, then, else_ } => vec![cond, then, else_],
            Quant { decls, body, .. } | Comprehension { decls, body } => {
                let mut v: Vec<&TExpr> = decls.iter().map(|d| &d.domain).collect();
                v.push(body);
                v
            }
            Let { bindings, body } => {
                let mut v: Vec<&TExpr> = bindings.iter().map(|(_, e)| e).collect();
                v.push(body);
                v
            }
        }
    }

    /// 先行順にすべての部分式を訪れる。
    pub fn walk(&self, f: &mut dyn FnMut(&TExpr)) {
        f(self);
        for c in self.children() {
            c.walk(f);
        }
    }
}

// ---- 使っている機能 ----

/// 式やモデルが使っている機能。次の段の変換器は、未対応の機能を見つけたら断る。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    /// `var` の sig・フィールド、`'`、`always` `eventually` `after` `until`、`init`、`action`、`steps`。
    pub temporal: bool,
    /// 整数（リテラル、`Int`、`plus[..]` など、`#`、`<` `>` `<=` `>=`、`sum`、`bits`）。
    pub integer: bool,
    /// 文字列（リテラル、`String`）。
    pub string: bool,
}

impl Features {
    pub fn merge(self, o: Features) -> Features {
        Features {
            temporal: self.temporal || o.temporal,
            integer: self.integer || o.integer,
            string: self.string || o.string,
        }
    }
}

/// 仕様全体。
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub sigs: Vec<Sig>,
    pub fields: Vec<FieldDef>,
    /// `disj f, g: T` の組（大きさ 2 以上。同じ持ち主の中で、これらのフィールドの値が互いに素。Round 16）。
    pub field_disj: Vec<Vec<FieldId>>,
    pub preds: Vec<PredDef>,
    pub funs: Vec<FunDef>,
    pub asserts: Vec<AssertDef>,
    /// `VarId` の添字。
    pub vars: Vec<LocalVar>,
    pub facts: Vec<Fact>,
    pub actions: Vec<ActionDef>,
    pub commands: Vec<Command>,
    pub tests: Vec<TestCase>,
    pub examples: Vec<ExampleDef>,
    /// 部分インスタンス（`inst`。Round 26）。
    pub insts: Vec<InstDef>,
    pub options: Options,
}

/// 過去の演算子（`before` `once` `historically` `since` `triggered`）の入れ子の深さ。
/// 0 なら式は過去を見ない（呼んだ述語・関数の中も数える）。ラッソの展開の長さ `(深さ + 1) × steps` を決める。
#[derive(Default)]
pub struct PastDepth {
    memo: HashMap<usize, usize>,
    preds: HashMap<usize, usize>,
    funs: HashMap<usize, usize>,
    busy: HashSet<(bool, usize)>,
    /// 操作の本体の深さ（操作の発生 `a[args]` が数える。Round 26）。
    actions: HashMap<usize, usize>,
    busy_actions: HashSet<usize>,
}

impl PastDepth {
    pub fn of(&mut self, m: &Model, e: &TExpr) -> usize {
        let key = e as *const TExpr as usize;
        if let Some(&d) = self.memo.get(&key) {
            return d;
        }
        let mut d = 0;
        for c in e.children() {
            d = d.max(self.of(m, c));
        }
        match &e.kind {
            TExprKind::CallPred { pred, .. } => {
                let i = pred.index();
                d = d.max(self.callee(m, false, i));
            }
            TExprKind::CallFun { fun, .. } => {
                let i = fun.index();
                d = d.max(self.callee(m, true, i));
            }
            TExprKind::Occurs { action, .. } => {
                // 操作の本体の過去の演算子の深さも数える（述語を呼ぶのと同じ）
                d = d.max(self.action_body(m, action.index()));
            }
            TExprKind::Before(_)
            | TExprKind::Once(_)
            | TExprKind::Historically(_)
            | TExprKind::Since(..)
            | TExprKind::Triggered(..) => d += 1,
            _ => {}
        }
        self.memo.insert(key, d);
        d
    }

    fn action_body(&mut self, m: &Model, i: usize) -> usize {
        if let Some(&d) = self.actions.get(&i) {
            return d;
        }
        if !self.busy_actions.insert(i) {
            return 0;
        }
        let d = self.of(m, &m.actions[i].body);
        self.busy_actions.remove(&i);
        self.actions.insert(i, d);
        d
    }

    fn callee(&mut self, m: &Model, is_fun: bool, i: usize) -> usize {
        let cache = if is_fun { &self.funs } else { &self.preds };
        if let Some(&d) = cache.get(&i) {
            return d;
        }
        if !self.busy.insert((is_fun, i)) {
            return 0;
        }
        let d = if is_fun {
            self.of(m, &m.fun(FunId(i as u32)).body)
        } else {
            self.of(m, &m.pred(PredId(i as u32)).body)
        };
        self.busy.remove(&(is_fun, i));
        if is_fun {
            self.funs.insert(i, d);
        } else {
            self.preds.insert(i, d);
        }
        d
    }
}

impl Model {
    pub fn sig(&self, id: SigId) -> &Sig {
        &self.sigs[id.index()]
    }

    pub fn field(&self, id: FieldId) -> &FieldDef {
        &self.fields[id.index()]
    }

    pub fn pred(&self, id: PredId) -> &PredDef {
        &self.preds[id.index()]
    }

    pub fn fun(&self, id: FunId) -> &FunDef {
        &self.funs[id.index()]
    }

    pub fn assert(&self, id: AssertId) -> &AssertDef {
        &self.asserts[id.index()]
    }

    pub fn var(&self, id: VarId) -> &LocalVar {
        &self.vars[id.index()]
    }

    pub fn find_sig(&self, name: &str) -> Option<SigId> {
        self.sigs
            .iter()
            .position(|s| s.name == name)
            .map(|i| SigId(i as u32))
    }

    /// 同じ名前のフィールドはすべて返す（sig ごとに別のフィールドがありうる）。
    pub fn find_fields(&self, name: &str) -> Vec<FieldId> {
        (0..self.fields.len())
            .filter(|&i| self.fields[i].name == name)
            .map(|i| FieldId(i as u32))
            .collect()
    }

    pub fn find_pred(&self, name: &str) -> Option<PredId> {
        self.preds
            .iter()
            .position(|p| p.name == name)
            .map(|i| PredId(i as u32))
    }

    pub fn find_fun(&self, name: &str) -> Option<FunId> {
        self.funs
            .iter()
            .position(|p| p.name == name)
            .map(|i| FunId(i as u32))
    }

    pub fn find_assert(&self, name: &str) -> Option<AssertId> {
        self.asserts
            .iter()
            .position(|p| p.name == name)
            .map(|i| AssertId(i as u32))
    }

    /// 継承の根（最上位の sig）。部分集合 sig は親の和なので根が複数ありうる。その最初のもの
    /// （型を求めるときは [`Model::roots_of`] を使う）。
    pub fn root_of(&self, s: SigId) -> SigId {
        self.roots_of(s).first().copied().unwrap_or(s)
    }

    /// sig の原子が入りうる根（部分集合 sig は、親の根の和。重複なし・番号の昇順）。
    pub fn roots_of(&self, s: SigId) -> Vec<SigId> {
        let mut out: BTreeSet<SigId> = BTreeSet::new();
        let mut seen: BTreeSet<SigId> = BTreeSet::new();
        let mut stack = vec![s];
        while let Some(mut cur) = stack.pop() {
            if !seen.insert(cur) {
                continue;
            }
            // 循環は型検査で取り除いてあるが、念のため回数に上限を付ける
            for _ in 0..=self.sigs.len() {
                match self.sigs[cur.index()].parent {
                    Some(p) => cur = p,
                    None => break,
                }
            }
            let sg = &self.sigs[cur.index()];
            if sg.subset_of.is_empty() {
                out.insert(cur);
            } else {
                stack.extend(sg.subset_of.iter().copied());
            }
        }
        out.into_iter().collect()
    }

    /// `a` は `b` と同じか、その子孫か。
    pub fn is_subsig(&self, mut a: SigId, b: SigId) -> bool {
        for _ in 0..=self.sigs.len() {
            if a == b {
                return true;
            }
            match self.sigs[a.index()].parent {
                Some(p) => a = p,
                None => return false,
            }
        }
        false
    }

    /// sig を表す 1 項の型（部分集合 sig は、親の根すべての和）。
    pub fn sig_type(&self, s: SigId) -> RelType {
        RelType::unary(self.sig_col_type(s))
    }

    /// sig の 1 列の型。
    pub fn sig_col_type(&self, s: SigId) -> ColType {
        ColType::Atoms(self.roots_of(s).into_iter().map(Base::Sig).collect())
    }

    /// 裸のフィールド名（`owner -> ty`）の型。
    pub fn field_type(&self, f: FieldId) -> RelType {
        let fd = self.field(f);
        let mut cols = vec![self.sig_col_type(fd.owner)];
        if let Sort::Rel(r) = &fd.ty.sort {
            cols.extend(r.columns.iter().cloned());
        }
        RelType::new(cols)
    }

    /// 式が「いまの状態だけ」を見ているか（`'`・時相演算子を含まない。呼ばれる述語・関数の中も調べる）。
    pub fn is_current_state_only(&self, e: &TExpr) -> bool {
        self.state_only(e, false)
    }

    /// 式が「いまと次の状態」だけを見ているか（`'` は含んでよいが、時相演算子・過去の演算子は含まない。
    /// 呼ばれる述語・関数の中も調べる）。操作の本体が 1 歩の遷移の関係になっているかを調べるのに使う（Round 17）。
    pub fn is_one_step_formula(&self, e: &TExpr) -> bool {
        self.state_only(e, true)
    }

    /// 式が「未来を見る」ものを含むか（`'`・`always`・`eventually`・`after`・`until`・`releases`・操作の発生。
    /// 過去の演算子は含めない。呼ばれる述語・関数の中も調べる）。途中までのトレースでは値が決まらない式を見分けるのに使う。
    pub fn looks_into_future(&self, e: &TExpr) -> bool {
        let mut seen_pred: BTreeSet<usize> = BTreeSet::new();
        let mut seen_fun: BTreeSet<usize> = BTreeSet::new();
        let mut stack: Vec<&TExpr> = vec![e];
        while let Some(x) = stack.pop() {
            let mut found = false;
            x.walk(&mut |n| match &n.kind {
                TExprKind::Prime(_)
                | TExprKind::Occurs { .. }
                | TExprKind::Always(_)
                | TExprKind::Eventually(_)
                | TExprKind::After(_)
                | TExprKind::Until(..)
                | TExprKind::Releases(..) => found = true,
                TExprKind::FieldRef { primed: true, .. } => found = true,
                TExprKind::CallPred { pred, .. } if seen_pred.insert(pred.index()) => {
                    stack.push(&self.pred(*pred).body);
                }
                TExprKind::CallFun { fun, .. } if seen_fun.insert(fun.index()) => {
                    stack.push(&self.fun(*fun).body);
                }
                _ => {}
            });
            if found {
                return true;
            }
        }
        false
    }

    /// 式（呼ばれる述語・関数の中も）に、`after` と `'` 以外の時相演算子・過去の演算子・操作の発生があるか。
    /// 「`after` か `'` だけで次の状態を見る性質」（遷移の性質）を見分けるのに使う。
    pub fn has_non_next_temporal(&self, e: &TExpr) -> bool {
        let mut seen_pred: BTreeSet<usize> = BTreeSet::new();
        let mut seen_fun: BTreeSet<usize> = BTreeSet::new();
        let mut stack: Vec<&TExpr> = vec![e];
        while let Some(x) = stack.pop() {
            let mut found = false;
            x.walk(&mut |n| match &n.kind {
                TExprKind::Occurs { .. }
                | TExprKind::Always(_)
                | TExprKind::Eventually(_)
                | TExprKind::Until(..)
                | TExprKind::Releases(..)
                | TExprKind::Before(_)
                | TExprKind::Once(_)
                | TExprKind::Historically(_)
                | TExprKind::Since(..)
                | TExprKind::Triggered(..) => found = true,
                TExprKind::CallPred { pred, .. } if seen_pred.insert(pred.index()) => {
                    stack.push(&self.pred(*pred).body);
                }
                TExprKind::CallFun { fun, .. } if seen_fun.insert(fun.index()) => {
                    stack.push(&self.fun(*fun).body);
                }
                _ => {}
            });
            if found {
                return true;
            }
        }
        false
    }

    fn state_only(&self, e: &TExpr, allow_prime: bool) -> bool {
        let mut seen_pred: BTreeSet<usize> = BTreeSet::new();
        let mut seen_fun: BTreeSet<usize> = BTreeSet::new();
        let mut stack: Vec<&TExpr> = vec![e];
        while let Some(x) = stack.pop() {
            let mut ok = true;
            x.walk(&mut |n| match &n.kind {
                TExprKind::Prime(_) if !allow_prime => ok = false,
                // 操作の発生は遷移（次の状態）を読む。1 歩の関係の本体にも書けない（型検査が断る）
                TExprKind::Occurs { .. } => ok = false,
                TExprKind::Always(_)
                | TExprKind::Eventually(_)
                | TExprKind::After(_)
                | TExprKind::Until(..)
                | TExprKind::Releases(..)
                | TExprKind::Before(_)
                | TExprKind::Once(_)
                | TExprKind::Historically(_)
                | TExprKind::Since(..)
                | TExprKind::Triggered(..) => ok = false,
                TExprKind::FieldRef { primed: true, .. } if !allow_prime => ok = false,
                TExprKind::CallPred { pred, .. } if seen_pred.insert(pred.index()) => {
                    stack.push(&self.pred(*pred).body);
                }
                TExprKind::CallFun { fun, .. } if seen_fun.insert(fun.index()) => {
                    stack.push(&self.fun(*fun).body);
                }
                _ => {}
            });
            if !ok {
                return false;
            }
        }
        true
    }

    /// 式 1 つが使っている機能。
    pub fn features_of(&self, e: &TExpr) -> Features {
        let mut f = Features::default();
        e.walk(&mut |n| {
            use TExprKind::*;
            match &n.kind {
                Prime(_)
                | Always(_)
                | Eventually(_)
                | After(_)
                | Until(..)
                | Releases(..)
                | Before(_)
                | Once(_)
                | Historically(_)
                | Since(..)
                | Triggered(..)
                | Occurs { .. } => f.temporal = true,
                FieldRef { field, primed, .. } => {
                    if *primed || self.field(*field).is_var {
                        f.temporal = true;
                    }
                }
                Field(id) => {
                    if self.field(*id).is_var {
                        f.temporal = true;
                    }
                }
                Sig(id) => {
                    if self.sig(*id).is_var {
                        f.temporal = true;
                    }
                }
                Int(_) | IntSet | SeqInts | IntOp { .. } | Card(_) => f.integer = true,
                Compare { op, .. } => {
                    if matches!(op, CmpOp::Lt | CmpOp::Gt | CmpOp::Le | CmpOp::Ge) {
                        f.integer = true;
                    }
                }
                Quant { quant, .. } => {
                    if *quant == uso800_syntax::ast::Quant::Sum {
                        f.integer = true;
                    }
                }
                Str(_) | StringSet => f.string = true,
                _ => {}
            }
        });
        f
    }

    /// 仕様に出てくる文字列リテラル。ソースに現れた順で、同じ文字列は 1 つにまとめる。
    /// 文字列の原子（`String$k`）は、この順に番号を振る。
    pub fn string_literals(&self) -> Vec<String> {
        let mut found: Vec<(usize, String)> = Vec::new();
        let mut add = |e: &TExpr| {
            e.walk(&mut |n| {
                if let TExprKind::Str(s) = &n.kind {
                    found.push((n.span.start, s.clone()));
                }
            });
        };
        for p in &self.preds {
            add(&p.body);
        }
        for p in &self.funs {
            add(&p.body);
        }
        for p in &self.asserts {
            add(&p.body);
        }
        for p in &self.facts {
            add(&p.body);
        }
        for p in &self.actions {
            add(&p.body);
        }
        for t in &self.tests {
            add(&t.body);
        }
        for x in &self.examples {
            add(&x.body);
        }
        for fd in &self.fields {
            add(&fd.ty);
        }
        for v in &self.vars {
            if let Some(d) = &v.domain {
                add(d);
            }
        }
        for c in &self.commands {
            match &c.kind {
                CommandKind::Check(CheckTarget::Block(b)) => add(b),
                CommandKind::Run { body: Some(b), .. } => add(b),
                _ => {}
            }
        }
        found.sort_by_key(|(at, _)| *at);
        let mut out: Vec<String> = Vec::new();
        for (_, s) in found {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    /// 式の集まりに出てくる文字列リテラル（ソースの出現順、同じ文字列は 1 つ）。
    ///
    /// コマンドが使う文字列の原子は、そのコマンドから届く式（制約・操作・フィールドの型・目標・呼ばれる
    /// 述語や関数）に出てくるリテラルだけにする。Alloy も同じで、別のコマンドにだけ出てくるリテラルは
    /// `String` に入らない（差分テストで見つかった食い違いの修正）。
    pub fn string_literals_in(roots: &[&TExpr]) -> Vec<String> {
        let mut found: Vec<(usize, String)> = Vec::new();
        for e in roots {
            e.walk(&mut |n| {
                if let TExprKind::Str(s) = &n.kind {
                    found.push((n.span.start, s.clone()));
                }
            });
        }
        found.sort_by_key(|(at, _)| *at);
        let mut out: Vec<String> = Vec::new();
        for (_, s) in found {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    /// 仕様全体が使っている機能（宣言と、すべての本体の式）。
    pub fn features(&self) -> Features {
        let mut f = Features::default();
        if self.sigs.iter().any(|s| s.is_var)
            || self.fields.iter().any(|x| x.is_var)
            || !self.actions.is_empty()
            || self.facts.iter().any(|x| x.kind == FactKind::Init)
        {
            f.temporal = true;
        }
        let add = |e: &TExpr, f: &mut Features| *f = f.merge(self.features_of(e));
        for p in &self.preds {
            add(&p.body, &mut f);
        }
        for p in &self.funs {
            add(&p.body, &mut f);
        }
        for p in &self.asserts {
            add(&p.body, &mut f);
        }
        for p in &self.facts {
            add(&p.body, &mut f);
        }
        for p in &self.actions {
            add(&p.body, &mut f);
        }
        for t in &self.tests {
            add(&t.body, &mut f);
        }
        for x in &self.examples {
            add(&x.body, &mut f);
        }
        for fd in &self.fields {
            add(&fd.ty, &mut f);
        }
        let scopes = self
            .commands
            .iter()
            .map(|c| &c.scope)
            .chain(self.tests.iter().map(|t| &t.scope));
        for s in scopes {
            if s.steps.is_some() {
                f.temporal = true;
            }
            if s.bits.is_some() || s.seq.is_some() {
                f.integer = true;
            }
        }
        for c in &self.commands {
            match &c.kind {
                CommandKind::Check(CheckTarget::Block(b)) => add(b, &mut f),
                CommandKind::Run { body: Some(b), .. } => add(b, &mut f),
                _ => {}
            }
        }
        f
    }
}
