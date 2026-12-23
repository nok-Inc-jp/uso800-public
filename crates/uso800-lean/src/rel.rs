//! 関係を「Lean の `Bool` の関数」として組み立てる小さな表現。
//!
//! 関係の式は、引数（原子を表す Lean の変数名）を渡すと `Bool` の項（の文字列）を返すクロージャとして
//! 持つ。こうすると、結合・和・積などを作った時点でベータ簡約が済み、読みやすい項になる。
//! 量化子はすべて `m.univ`（有限の宇宙）で縛る（docs/spec/lean4.md 4 章）。整数の列
//! （Round 13。docs/spec/lean4.md 11 章）は `BitVec N` の全部の値 `allBV N` で縛る。

use std::cell::Cell;
use std::rc::Rc;

/// 一時変数（`t0`, `t1`, …）の通し番号。
#[derive(Clone, Default)]
pub struct Fresh(Rc<Cell<usize>>);

impl Fresh {
    pub fn next(&self) -> String {
        let n = self.0.get();
        self.0.set(n + 1);
        format!("t{n}")
    }

    /// `k` 個の新しい一時変数。
    pub fn many(&self, k: usize) -> Vec<String> {
        (0..k).map(|_| self.next()).collect()
    }
}

type Gen = Rc<dyn Fn(&[String]) -> String>;

/// 列の種類。`A` は sig・文字列の原子（Lean の型 `α`）、`I` は整数（`BitVec N`。Round 13）、
/// `M` は両方が混ざる列（`α ⊕ BitVec N`。Round 14。`univ`・`iden`・`Sig + Int` など。整数の原子が
/// 宇宙に入る仕様だけ）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    A,
    I,
    M,
}

impl K {
    /// 量化子が走る定義域（Lean の項）。
    pub fn dom(self) -> &'static str {
        match self {
            K::A => "m.univ",
            K::I => "allBV N",
            K::M => "m.allM",
        }
    }

    /// 量化子の定義域（メソッド呼び出し `.any`・関数の引数に置ける形）。
    pub fn dom_p(self) -> &'static str {
        match self {
            K::A => "m.univ",
            K::I => "(allBV N)",
            K::M => "m.allM",
        }
    }

    /// 型（Lean の項）。
    pub fn ty(self) -> &'static str {
        match self {
            K::A => "α",
            K::I => "BitVec N",
            K::M => "(α ⊕ BitVec N)",
        }
    }
}

/// 型 `k0 → k1 → … → Bool`。
pub fn fn_type_of(kinds: &[K]) -> String {
    let mut s = String::new();
    for k in kinds {
        s.push_str(k.ty());
        s.push_str(" → ");
    }
    s.push_str("Bool");
    s
}

/// 関係（項数と列の種類つき）。
#[derive(Clone)]
pub enum Rel {
    /// 原子（または整数）1 つの変数が表す、1 項の関係（その値だけの集合）。
    Atom(String, K),
    /// Lean の関数の項（`m.roles u`、`m.parent` など）。引数に順に適用すると `Bool`。
    Named(String, Vec<K>),
    /// 引数から `Bool` の項を作るクロージャ。
    Gen(Vec<K>, Gen),
    /// 空の関係（`none` など）。列の種類は相手に合わせる。
    Empty(usize),
}

/// 項が全体として括弧で囲まれているか。
fn fully_wrapped(s: &str) -> bool {
    if !s.starts_with('(') || !s.ends_with(')') {
        return false;
    }
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && i != s.len() - 1 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

/// 演算子の左右に置けるように括弧で包む（すでに包まれている・空白がないときはそのまま）。
pub fn wrap(s: &str) -> String {
    if fully_wrapped(s) || !s.contains(' ') {
        s.to_string()
    } else {
        format!("({s})")
    }
}

/// 関数の引数の位置に置けるように括弧で包む（`wrap` と同じ）。
pub fn arg(s: &str) -> String {
    wrap(s)
}

impl Rel {
    pub fn make(kinds: Vec<K>, f: impl Fn(&[String]) -> String + 'static) -> Rel {
        Rel::Gen(kinds, Rc::new(f))
    }

    /// 列の種類。`Empty` は（相手が決まるまで）すべて `A` と見なす。
    pub fn kinds(&self) -> Vec<K> {
        match self {
            Rel::Atom(_, k) => vec![*k],
            Rel::Named(_, ks) | Rel::Gen(ks, _) => ks.clone(),
            Rel::Empty(n) => vec![K::A; *n],
        }
    }

    pub fn arity(&self) -> usize {
        match self {
            Rel::Atom(..) => 1,
            Rel::Named(_, ks) | Rel::Gen(ks, _) => ks.len(),
            Rel::Empty(n) => *n,
        }
    }

    pub fn is_empty_lit(&self) -> bool {
        matches!(self, Rel::Empty(_))
    }

    /// 引数（原子の変数名）に適用した `Bool` の項。`&&` `||` の左右に置ける形で返す。
    pub fn apply(&self, args: &[String]) -> String {
        debug_assert_eq!(args.len(), self.arity());
        match self {
            Rel::Atom(x, _) => format!("decide ({} = {x})", args[0]),
            Rel::Named(n, _) => {
                if args.is_empty() {
                    n.clone()
                } else {
                    format!("{n} {}", args.join(" "))
                }
            }
            Rel::Gen(_, f) => f(args),
            Rel::Empty(_) => "false".to_string(),
        }
    }

    /// 関数の値としての項（他の関数の引数に渡せる形）。
    pub fn as_fn(&self, fr: &Fresh) -> String {
        match self {
            Rel::Named(n, _) => arg(n),
            _ => {
                let vs = fr.many(self.arity());
                format!("(fun {} => {})", vs.join(" "), self.apply(&vs))
            }
        }
    }

    /// 関数の値としての項（括弧で包まない。定義の右辺用）。
    pub fn as_fn_bare(&self, fr: &Fresh) -> String {
        match self {
            Rel::Named(n, _) => n.clone(),
            _ => {
                let vs = fr.many(self.arity());
                format!("fun {} => {}", vs.join(" "), self.apply(&vs))
            }
        }
    }

    /// 列の種類を `kinds` に合わせる（空の関係だけが合わせられる）。
    pub fn retype(&self, kinds: &[K]) -> Rel {
        match self {
            Rel::Empty(_) => Rel::konst(kinds.to_vec(), false),
            _ => self.clone(),
        }
    }

    // ---- 関係の演算 ----

    // ---- 混ざる列（`K::M`。Round 14）----

    /// 列 `i`（`K::M`）を `to`（`A` か `I`）として読む関係にする（引数を `Sum.inl`・`Sum.inr` で包んで渡す）。
    fn narrow_col(&self, i: usize, to: K) -> Rel {
        let mut ks = self.kinds();
        ks[i] = to;
        let ctor = if to == K::A { "Sum.inl" } else { "Sum.inr" };
        let me = self.clone();
        Rel::make(ks, move |x| {
            let mut a = x.to_vec();
            a[i] = format!("({ctor} {} : α ⊕ BitVec N)", x[i]);
            me.apply(&a)
        })
    }

    /// 列 `i`（`K::A` か `K::I`）を `K::M` として読める関係にする（もう一方の側の値では偽）。
    fn lift_col(&self, i: usize, fr: &Fresh) -> Rel {
        let from = self.kinds()[i];
        let ctor = if from == K::A { "Sum.inl" } else { "Sum.inr" };
        if let Rel::Atom(v, _) = self {
            return Rel::Atom(format!("({ctor} {v} : α ⊕ BitVec N)"), K::M);
        }
        let mut ks = self.kinds();
        ks[i] = K::M;
        let (me, fr) = (self.clone(), fr.clone());
        Rel::make(ks, move |x| {
            let z = fr.next();
            let mut a = x.to_vec();
            a[i] = z.clone();
            let body = me.apply(&a);
            let side = if from == K::A { "A" } else { "I" };
            // 読みやすい形: 定数は `isLeft`・`isRight`、1 項の名前だけの関数は `Uso800.onA f x`・`onI f x`
            if body == "true" {
                return format!("{}.is{}", x[i], if from == K::A { "Left" } else { "Right" });
            }
            if body == "false" {
                return "false".to_string();
            }
            if me.arity() == 1
                && let Some(f) = body.strip_suffix(&format!(" {z}"))
                && !f.contains(' ')
            {
                return format!("(Uso800.on{side} {f} {})", x[i]);
            }
            if from == K::A {
                format!("(Sum.elim (fun {z} => {body}) (fun _ => false) {})", x[i])
            } else {
                format!("(Sum.elim (fun _ => false) (fun {z} => {body}) {})", x[i])
            }
        })
    }

    /// 列の種類を `target` に合わせた関係にする（`M` に上げる・`M` から下げる）。合わせられなければ `None`
    /// （`A` と `I` の違いは合わせられない）。
    pub fn coerce_to(&self, target: &[K], fr: &Fresh) -> Option<Rel> {
        if self.is_empty_lit() {
            return Some(self.retype(target));
        }
        let ks = self.kinds();
        if ks.len() != target.len() {
            return None;
        }
        let mut r = self.clone();
        for (i, (&from, &to)) in ks.iter().zip(target).enumerate() {
            if from == to {
                continue;
            }
            r = match (from, to) {
                (K::M, K::A | K::I) => r.narrow_col(i, to),
                (K::A | K::I, K::M) => r.lift_col(i, fr),
                _ => return None,
            };
        }
        Some(r)
    }

    /// 和（`+`）の列の種類: 違う列は `M`。
    pub fn join_kinds(a: &[K], b: &[K]) -> Vec<K> {
        a.iter()
            .zip(b)
            .map(|(&x, &y)| if x == y { x } else { K::M })
            .collect()
    }

    /// 共通部分（`&`）の列の種類: `M` と他なら他。`A` と `I` は共通部分が空なので `None`。
    fn meet_kinds(a: &[K], b: &[K]) -> Option<Vec<K>> {
        a.iter()
            .zip(b)
            .map(|(&x, &y)| match (x, y) {
                _ if x == y => Some(x),
                (K::M, o) | (o, K::M) => Some(o),
                _ => None,
            })
            .collect()
    }

    pub fn union(a: &Rel, b: &Rel, fr: &Fresh) -> Rel {
        if a.is_empty_lit() {
            return b.clone();
        }
        if b.is_empty_lit() {
            return a.clone();
        }
        let ks = Rel::join_kinds(&a.kinds(), &b.kinds());
        let (Some(a), Some(b)) = (a.coerce_to(&ks, fr), b.coerce_to(&ks, fr)) else {
            return a.clone();
        };
        Rel::make(ks, move |x| format!("({} || {})", a.apply(x), b.apply(x)))
    }

    pub fn inter(a: &Rel, b: &Rel, fr: &Fresh) -> Rel {
        if a.is_empty_lit() || b.is_empty_lit() {
            return Rel::Empty(a.arity());
        }
        let Some(ks) = Rel::meet_kinds(&a.kinds(), &b.kinds()) else {
            return Rel::Empty(a.arity());
        };
        let (Some(a), Some(b)) = (a.coerce_to(&ks, fr), b.coerce_to(&ks, fr)) else {
            return Rel::Empty(a.arity());
        };
        Rel::make(ks, move |x| format!("({} && {})", a.apply(x), b.apply(x)))
    }

    pub fn diff(a: &Rel, b: &Rel, fr: &Fresh) -> Rel {
        if a.is_empty_lit() || b.is_empty_lit() {
            return a.clone();
        }
        // 結果の列の種類は `a` のまま。`b` を合わせる（合わせられなければ共通部分がないので `a`）
        let ks = a.kinds();
        let Some(b) = b.coerce_to(&ks, fr) else {
            return a.clone();
        };
        let a = a.clone();
        Rel::make(ks, move |x| {
            format!("({} && !{})", a.apply(x), wrap(&b.apply(x)))
        })
    }

    /// `a >> b`（`a` の最後の列と `b` の最初の列をつなぐ）。
    pub fn join(a: &Rel, b: &Rel, fr: &Fresh) -> Rel {
        let (la, lb) = (a.arity(), b.arity());
        let arity = la + lb - 2;
        if a.is_empty_lit() || b.is_empty_lit() {
            return Rel::Empty(arity);
        }
        let (ka, kb) = (a.kinds(), b.kinds());
        // つなぐ列が `M`（混ざる）と他なら、`M` の側を他の種類として読む。原子と整数は決して等しくない
        let (a, b) = match (ka[la - 1], kb[0]) {
            (x, y) if x == y => (a.clone(), b.clone()),
            (K::M, o) => (a.narrow_col(la - 1, o), b.clone()),
            (o, K::M) => (a.clone(), b.narrow_col(0, o)),
            _ => return Rel::Empty(arity),
        };
        let (a, b) = (&a, &b);
        let (ka, kb) = (a.kinds(), b.kinds());
        let mid = ka[la - 1];
        let kinds: Vec<K> = ka[..la - 1].iter().chain(&kb[1..]).copied().collect();
        match (a, b) {
            (Rel::Atom(v, _), _) => {
                let (v, b) = (v.clone(), b.clone());
                Rel::make(kinds, move |x| {
                    let mut args = vec![v.clone()];
                    args.extend(x.iter().cloned());
                    b.apply(&args)
                })
            }
            (_, Rel::Atom(v, _)) => {
                let (v, a) = (v.clone(), a.clone());
                Rel::make(kinds, move |x| {
                    let mut args = x.to_vec();
                    args.push(v.clone());
                    a.apply(&args)
                })
            }
            _ => {
                let (a, b, fr) = (a.clone(), b.clone(), fr.clone());
                Rel::make(kinds, move |x| {
                    let z = fr.next();
                    let mut xa = x[..la - 1].to_vec();
                    xa.push(z.clone());
                    let mut xb = vec![z.clone()];
                    xb.extend(x[la - 1..].iter().cloned());
                    format!(
                        "({}.any fun {z} => {} && {})",
                        mid.dom_p(),
                        a.apply(&xa),
                        b.apply(&xb)
                    )
                })
            }
        }
    }

    pub fn product(a: &Rel, b: &Rel) -> Rel {
        if a.is_empty_lit() || b.is_empty_lit() {
            return Rel::Empty(a.arity() + b.arity());
        }
        let (a, b) = (a.clone(), b.clone());
        let la = a.arity();
        let kinds: Vec<K> = a.kinds().into_iter().chain(b.kinds()).collect();
        Rel::make(kinds, move |x| {
            format!("({} && {})", a.apply(&x[..la]), b.apply(&x[la..]))
        })
    }

    /// `s <: r`（`r` の最初の列が `s` に入る組だけ）。
    pub fn dom_restrict(s: &Rel, r: &Rel, fr: &Fresh) -> Rel {
        if s.is_empty_lit() || r.is_empty_lit() {
            return Rel::Empty(r.arity());
        }
        let Some(s) = s.coerce_to(&r.kinds()[..1], fr) else {
            return Rel::Empty(r.arity());
        };
        let r = r.clone();
        Rel::make(r.kinds(), move |x| {
            format!("({} && {})", s.apply(&x[..1]), r.apply(x))
        })
    }

    /// `r :> s`（`r` の最後の列が `s` に入る組だけ）。
    pub fn ran_restrict(r: &Rel, s: &Rel, fr: &Fresh) -> Rel {
        if s.is_empty_lit() || r.is_empty_lit() {
            return Rel::Empty(r.arity());
        }
        let Some(s) = s.coerce_to(&r.kinds()[r.arity() - 1..], fr) else {
            return Rel::Empty(r.arity());
        };
        let r = r.clone();
        Rel::make(r.kinds(), move |x| {
            format!("({} && {})", r.apply(x), s.apply(&x[x.len() - 1..]))
        })
    }

    pub fn transpose(a: &Rel) -> Rel {
        if a.is_empty_lit() {
            return Rel::Empty(2);
        }
        let mut ks = a.kinds();
        ks.reverse();
        let a = a.clone();
        Rel::make(ks, move |x| a.apply(&[x[1].clone(), x[0].clone()]))
    }

    /// `^r`（`reflexive` なら `*r`）。2 項。両方の列が同じ種類（`A`・`I`・`M`）ならその宇宙の上で閉じる。
    /// 種類が違う列（`A -> Int` など）は、混ざる列（`α ⊕ BitVec N`）に上げて `m.allM` の上で閉じる
    /// （Round 15。原子と整数は交わらないので、uso800 の評価と同じ）。
    pub fn closure(a: &Rel, reflexive: bool, fr: &Fresh) -> Rel {
        if a.is_empty_lit() && !reflexive {
            return Rel::Empty(2);
        }
        let ks = if a.is_empty_lit() {
            vec![K::A, K::A]
        } else {
            a.kinds()
        };
        let target = if ks[0] == ks[1] { ks } else { vec![K::M, K::M] };
        let a = a
            .coerce_to(&target, fr)
            .unwrap_or_else(|| a.retype(&target));
        let (dom, fr) = (target[0].dom_p(), fr.clone());
        Rel::make(target, move |x| {
            let f = if reflexive { "rclosure" } else { "closure" };
            format!("(Rel.{f} {dom} {} {} {})", a.as_fn(&fr), x[0], x[1])
        })
    }

    /// `a ++ b`（`b` の最初の列に現れる左の値を持つ `a` の組を除いて、`b` を足す）。
    pub fn override_(a: &Rel, b: &Rel, fr: &Fresh) -> Rel {
        if b.is_empty_lit() {
            return a.clone();
        }
        if a.is_empty_lit() {
            return b.clone();
        }
        let ka = Rel::join_kinds(&a.kinds(), &b.kinds());
        let (Some(a), Some(b)) = (a.coerce_to(&ka, fr), b.coerce_to(&ka, fr)) else {
            return a.clone();
        };
        let fr = fr.clone();
        let k = a.arity();
        let ks = ka.clone();
        Rel::make(ka, move |x| {
            let zs = fr.many(k - 1);
            let mut bx = vec![x[0].clone()];
            bx.extend(zs.iter().cloned());
            let mut dom = b.apply(&bx);
            for (z, kind) in zs.iter().zip(&ks[1..]).rev() {
                dom = format!("({}.any fun {z} => {dom})", kind.dom_p());
            }
            format!("({} || ({} && !{}))", b.apply(x), a.apply(x), wrap(&dom))
        })
    }

    pub fn konst(kinds: Vec<K>, v: bool) -> Rel {
        Rel::make(kinds, move |_| if v { "true" } else { "false" }.to_string())
    }
}

/// 量化子の列 `∀ t0 ∈ m.univ, ∀ t1 ∈ allBV N, `。
pub fn forall_prefix(vs: &[String], kinds: &[K]) -> String {
    vs.iter()
        .zip(kinds)
        .map(|(v, k)| format!("∀ {v} ∈ {}, ", k.dom()))
        .collect::<String>()
}

pub fn exists_prefix(vs: &[String], kinds: &[K]) -> String {
    vs.iter()
        .zip(kinds)
        .map(|(v, k)| format!("∃ {v} ∈ {}, ", k.dom()))
        .collect::<String>()
}

/// 2 つの組が等しい（`a0 = b0 ∧ a1 = b1`）。
pub fn tuple_eq(a: &[String], b: &[String]) -> String {
    let parts: Vec<String> = a.iter().zip(b).map(|(x, y)| format!("{x} = {y}")).collect();
    if parts.is_empty() {
        "True".to_string()
    } else {
        parts.join(" ∧ ")
    }
}

/// 項がこの数を超える連言・選言は、`GROUP_SIZE` 項ずつの括弧の組に分けて入れ子を浅くする（Round 39。bugs.md B24:
/// 200 項の右に入れ子の `∨` は、`Decidable` の instance が見つからなかった）。意味は変わらない。
const GROUP_OVER: usize = 32;
const GROUP_SIZE: usize = 16;

fn grouped(parts: &[String], sep: &str) -> Vec<String> {
    parts
        .chunks(GROUP_SIZE)
        .map(|c| {
            let inner = c.iter().map(|p| wrap(p)).collect::<Vec<_>>().join(sep);
            if c.len() == 1 {
                inner
            } else {
                format!("({inner})")
            }
        })
        .collect()
}

/// `∧` でつなぐ（空なら `True`）。各項は括弧で包む。
pub fn and_all(parts: &[String]) -> String {
    match parts.len() {
        0 => "True".to_string(),
        1 => parts[0].clone(),
        n if n > GROUP_OVER => and_all(&grouped(parts, " ∧ ")),
        _ => parts
            .iter()
            .map(|p| wrap(p))
            .collect::<Vec<_>>()
            .join(" ∧ "),
    }
}

pub fn or_all(parts: &[String]) -> String {
    match parts.len() {
        0 => "False".to_string(),
        1 => parts[0].clone(),
        n if n > GROUP_OVER => or_all(&grouped(parts, " ∨ ")),
        _ => parts
            .iter()
            .map(|p| wrap(p))
            .collect::<Vec<_>>()
            .join(" ∨ "),
    }
}

/// `Bool` の項 `b` を命題にする。
pub fn is_true(b: &str) -> String {
    format!("{b} = true")
}
