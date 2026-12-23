//! 優先順位・結合性の表駆動テスト（S 式で比べる）。

use uso800_syntax::ast::DeclKind;
use uso800_syntax::{Severity, codes, parse};

/// `pred P { src }` の最初の式の S 式と、診断のコード列。
fn sexp(src: &str) -> (String, Vec<&'static str>) {
    let p = parse("t.uso", &format!("pred P {{ {src} }}"));
    let codes: Vec<&'static str> = p.diagnostics.iter().map(|d| d.code).collect();
    let s = match &p.file.decls.first().map(|d| &d.kind) {
        Some(DeclKind::Pred(pd)) if !pd.body.exprs.is_empty() => pd
            .body
            .exprs
            .iter()
            .map(|e| e.to_sexp())
            .collect::<Vec<_>>()
            .join(" ; "),
        _ => format!("<失敗: {:?}>", p.diagnostics),
    };
    (s, codes)
}

#[test]
fn table() {
    let cases: &[(&str, &str)] = &[
        // 1, 2: ' . []
        ("o.status'", "(. o status')"),
        ("o.f.g'", "(. (. o f) g')"),
        ("(a + b)'", "(' (+ a b))"),
        ("a'", "(' a)"),
        ("canRead[Admin, p]", "(call canRead Admin p)"),
        ("plus[a, b] = 3", "(= (call plus a b) 3)"),
        ("f[]", "(call f)"),
        // 3 前置 ~ ^ *
        ("~r.f", "(~ (. r f))"),
        ("^a >> b", "(>> (^ a) b)"),
        ("r >> *parent >> grants", "(>> (>> r (* parent)) grants)"),
        ("~ ~ r", "(~ (~ r))"),
        // 4 >> は左結合
        ("a >> b >> c", "(>> (>> a b) c)"),
        // 5 <: :>
        ("s <: r :> t", "(:> (<: s r) t)"),
        ("a >> b <: c", "(<: (>> a b) c)"),
        // 6 -> は右結合
        ("a -> b -> c", "(-> a (-> b c))"),
        ("a -> b + c", "(+ (-> a b) c)"),
        ("a <: b -> c", "(-> (<: a b) c)"),
        // 7 & 8 ++ 9 + -
        ("a & b ++ c", "(++ (& a b) c)"),
        ("a + b & c", "(+ a (& b c))"),
        ("a - b + c", "(+ (- a b) c)"),
        ("a ++ b + c", "(+ (++ a b) c)"),
        // 10 #
        ("#a + b", "(# (+ a b))"),
        ("#a = 2", "(= (# a) 2)"),
        ("# # a", "(# (# a))"),
        // 11 多重度と比較
        ("some a & b", "(some (& a b))"),
        ("no o.refunded", "(no (. o refunded))"),
        ("x in A + B", "(in x (+ A B))"),
        ("a != b", "(!= a b)"),
        ("a <= b", "(<= a b)"),
        // 12 not always eventually after
        ("not a in b", "(not (in a b))"),
        // Alloy の否定の比較（`x !in y` は専用の演算子。意味は `not (x in y)`。`not =` は `!=`）
        ("a !in b", "(!in a b)"),
        ("a not in b", "(!in a b)"),
        ("a ! in b", "(!in a b)"),
        ("a not = b", "(!= a b)"),
        ("#a !< 2", "(!< (# a) 2)"),
        ("#a not >= 2", "(!>= (# a) 2)"),
        ("a.f !in b + c", "(!in (. a f) (+ b c))"),
        ("not a !in b", "(not (!in a b))"),
        ("a !in b and c", "(and (!in a b) c)"),
        ("!a", "(not a)"),
        ("always eventually a", "(always (eventually a))"),
        ("after a = b", "(after (= a b))"),
        ("not some a", "(not (some a))"),
        // 13 until は右結合、always より弱い
        ("always F until G", "(until (always F) G)"),
        ("a until b until c", "(until a (until b c))"),
        // Round 16: 過去の演算子は 12 段（not などと同じ）、releases・since・triggered は until と同じ 13 段（右結合）、
        // 連接 `;` は until より弱く and より強い（右結合）
        ("once a", "(once a)"),
        ("historically before a", "(historically (before a))"),
        ("once a since b", "(since (once a) b)"),
        ("a since b triggered c", "(since a (triggered b c))"),
        ("a releases b releases c", "(releases a (releases b c))"),
        ("a releases b until c", "(releases a (until b c))"),
        ("a ; b ; c", "(; a (; b c))"),
        ("a until b ; c", "(; (until a b) c)"),
        ("a and b ; c", "(and a (; b c))"),
        ("a ; b and c", "(and (; a b) c)"),
        ("not a ; always b", "(; (not a) (always b))"),
        ("a ; b implies c", "(implies (; a b) c)"),
        // 14 and, 15 implies/else, 16 iff, 17 or
        ("a and b and c", "(and (and a b) c)"),
        ("a && b", "(and a b)"),
        ("a implies b implies c", "(implies a (implies b c))"),
        ("a implies b else c", "(ite a b c)"),
        ("a => b else c", "(ite a b c)"),
        ("a and b implies c", "(implies (and a b) c)"),
        ("a implies b iff c", "(iff (implies a b) c)"),
        ("a iff b iff c", "(iff (iff a b) c)"),
        ("a <=> b", "(iff a b)"),
        ("a iff b or c", "(or (iff a b) c)"),
        ("(a or b) and c", "(and (or a b) c)"),
        ("a || b", "(or a b)"),
        // 18 量化子と let は右端まで
        ("all x: A | F implies G", "(all [x: A] (implies F G))"),
        ("all s: Staff, d: Doc | F", "(all [s: Staff, d: Doc] F)"),
        ("all disj x, y: A | F", "(all [disj x,y: A] F)"),
        (
            "no r: Role | r in r >> ^parent",
            "(no [r: Role] (in r (>> r (^ parent))))",
        ),
        ("some x: set A | F", "(some [x: set A] F)"),
        ("sum x: A | #x", "(sum [x: A] (# x))"),
        (
            "always all o: Order | A implies always B",
            "(always (all [o: Order] (implies A (always B))))",
        ),
        ("a and all x: A | F or G", "(and a (all [x: A] (or F G)))"),
        ("not all x: A | F", "(not (all [x: A] F))"),
        ("x = 1 + some y: A | F", "(= x (+ 1 (some [y: A] F)))"),
        ("let x = e | F and G", "(let [x = e] (and F G))"),
        (
            "let x = a + b, y = c | x in y",
            "(let [x = (+ a b), y = c] (in x y))",
        ),
        ("a and let x = e | F", "(and a (let [x = e] F))"),
        // 量化子か多重度か
        ("some a", "(some a)"),
        ("some x: A | F", "(some [x: A] F)"),
        ("one a.f", "(one (. a f))"),
        // 小さい要素
        ("-3", "-3"),
        ("a - 3", "(- a 3)"),
        ("a -3", "(- a 3)"),
        ("x = -3", "(= x -3)"),
        ("`O0 + `O1", "(+ `O0 `O1)"),
        ("univ - none", "(- univ none)"),
        ("iden", "iden"),
        ("x = \"hi\\n\"", "(= x \"hi\\n\")"),
        ("x: Int", "<失敗>"),
        ("n > Int", "(> n Int)"),
        ("{x: A | x in B}", "(set [x: A] (in x B))"),
        ("{disj x, y: A | x != y}", "(set [disj x,y: A] (!= x y))"),
        ("{ a b }", "(block a b)"),
        ("{}", "(block)"),
        // ブロックは並べた式
        ("a = b\nc in d\n some e", "(= a b) ; (in c d) ; (some e)"),
        ("a\n-1 = x", "(= (- a 1) x)"),
    ];
    for (src, want) in cases {
        let (got, _) = sexp(src);
        if want.starts_with("<失敗") {
            assert!(got.starts_with("<失敗"), "{src}: 失敗するはずが {got}");
        } else {
            assert_eq!(&got, want, "式: {src}");
        }
    }
}

#[test]
fn mixed_and_or_warns() {
    let (s, c) = sexp("a or b and c");
    assert_eq!(s, "(or a (and b c))");
    assert_eq!(c, [codes::MIXED_AND_OR]);
    let (s, c) = sexp("a and b or c");
    assert_eq!(s, "(or (and a b) c)");
    assert_eq!(c, [codes::MIXED_AND_OR]);
    let (_, c) = sexp("(a or b) and c");
    assert!(c.is_empty());
    let (_, c) = sexp("(a and b) or c");
    assert!(c.is_empty());
    let (_, c) = sexp("a and b and c");
    assert!(c.is_empty());
    let (_, c) = sexp("a or b or c");
    assert!(c.is_empty());
    let p = parse("t.uso", "pred P { a || b && c }");
    assert_eq!(p.diagnostics.len(), 1);
    assert_eq!(p.diagnostics[0].severity, Severity::Warning);
    assert!(!p.has_errors());
}

#[test]
fn non_associative_comparison_is_error() {
    let p = parse("t.uso", "pred P { a = b = c }");
    assert!(p.has_errors());
    assert_eq!(p.diagnostics[0].code, codes::UNEXPECTED_TOKEN);
    let p = parse("t.uso", "pred P { a in b in c }");
    assert!(p.has_errors());
    // 否定の比較も続けて書けない
    let p = parse("t.uso", "pred P { a !in b !in c }");
    assert!(p.has_errors());
    let p = parse("t.uso", "pred P { a in b not in c }");
    assert!(p.has_errors());
    // `!=` の前には `!`・`not` を付けられない（`x not != y` は誤り）
    let p = parse("t.uso", "pred P { a not != b }");
    assert!(p.has_errors());
}

#[test]
fn negation_on_the_next_line_is_not_a_negated_comparison() {
    // ブロックの中で改行して並べた式の頭の `not` は、前の式の否定の比較にならない
    let p = parse("t.uso", "pred P {\n  some a\n  not b in c\n}");
    assert!(!p.has_errors(), "{:?}", p.diagnostics);
    let DeclKind::Pred(pd) = &p.file.decls[0].kind else {
        panic!()
    };
    let s: Vec<String> = pd.body.exprs.iter().map(|e| e.to_sexp()).collect();
    assert_eq!(s, ["(some a)", "(not (in b c))"]);
}

#[test]
fn if_else_spans_and_paren_flag() {
    let p = parse("t.uso", "pred P { (a and b) }");
    let DeclKind::Pred(pd) = &p.file.decls[0].kind else {
        panic!()
    };
    assert!(pd.body.exprs[0].paren);
    // 括弧を含む範囲
    assert_eq!(pd.body.exprs[0].span.end - pd.body.exprs[0].span.start, 9);
}
