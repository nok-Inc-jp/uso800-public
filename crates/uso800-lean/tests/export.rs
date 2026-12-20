//! 書き出しの中身（Lean は動かさない）。Lean での検査は `lean_difftest.rs`。

use std::path::{Path, PathBuf};

use uso800_core::model::Model;
use uso800_core::typeck;
use uso800_lean::{Export, Options, default_module_of, export, struct_name_of};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn model(src: &str) -> Model {
    let l = typeck::load("t.uso", src);
    assert!(!l.has_errors(), "{:?}", l.diagnostics);
    l.model.unwrap()
}

fn lean(src: &str, results: bool) -> Result<Export, Vec<uso800_syntax::Diagnostic>> {
    let m = model(src);
    export(
        &m,
        "t.uso",
        src,
        &Options {
            module: "T".to_string(),
            include_results: results,
        },
    )
}

#[test]
fn names_of_modules_and_structures() {
    assert_eq!(struct_name_of("Examples.Perm"), "PermInst");
    assert_eq!(struct_name_of("order_book"), "OrderBookInst");
    assert_eq!(struct_name_of("9lives"), "Spec9livesInst");
    assert_eq!(default_module_of("examples/perm.uso"), "Perm");
    assert_eq!(default_module_of("a/b/my-spec.uso"), "MySpec");
}

#[test]
fn strings_are_exported_as_atoms_with_one_constant_per_literal() {
    // 文字列のリテラルは、構造体の原子 `lit_k`（リテラルごとに別の原子）、`String` は集合のフィールド `strs`
    let src = "sig A { name: one String }\n\
               invariant Named { all a: A | a.name = \"x\" or a.name = \"y\" }\n\
               assert AllNamed { all a: A | some a.name }\n\
               check AllNamed for 2\n\
               run { some a: A | a.name = \"x\" } for 2\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(!t.contains("E0602"));
    assert!(t.contains("structure TInst (α : Type) where"), "{t}");
    assert!(t.contains("strs : α → Bool"));
    assert!(t.contains("lit_0 : α"));
    assert!(t.contains("lit_1 : α"));
    // `"x"` の原子は `m.lit_0`、`String` の集合は `m.strs`
    assert!(
        t.contains("m.name a = decide (t0 = m.lit_0)") || t.contains("m.lit_0"),
        "{t}"
    );
    assert!(t.contains("m.strs t"));
    // 文字列の原子は、sig の原子と別（宇宙の分割に入る）
    assert!(t.contains("List.count true [m.A a, m.strs a] = 1"), "{t}");
    // どのコマンドも届くリテラルが同じなので、文脈は `facts` に入っている（定理に仮定を足さない）
    assert!(t.contains("def strCtx "));
    assert!(t.contains("m.strCtx"));
    assert!(t.contains("(m : TInst α) (h : m.facts) :"));
    assert!(!t.contains("hs : m.strCtx"));
    // 反例・例に、`String` の集合とリテラルの原子の値が入る
    assert!(t.contains("strs := fun a => ["), "{t}");
    assert!(t.contains("lit_0 := ("));
    assert_eq!(e.stats.examples, 1);
}

#[test]
fn string_context_is_per_command_when_literals_differ() {
    // 表明ごとに届くリテラルが違う（Round 11: コマンドごとに届くリテラルだけが `String` に入る）ので、
    // 定理に文脈 `strCtx_k` を仮定として足し、`facts` には入れない
    let src = "sig A { name: one String }\n\
               assert One { #String = 1 }\n\
               assert Two { #String = 2 or \"b\" = \"c\" }\n\
               check One for 1\n\
               check Two for 1\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(t.contains("def strCtx_1 "), "{t}");
    assert!(t.contains("def strCtx_2 "), "{t}");
    assert!(t.contains("(h : m.facts) (hs : m.strCtx_"), "{t}");
    // 文脈は、その表明から届くリテラルの原子だけを `String` に入れる
    assert!(t.contains("m.strs a = false"), "{t}");
    assert!(t.contains("[m.lit_0, m.lit_1].Nodup"), "{t}");
}

#[test]
fn string_literals_with_special_characters_stay_in_comments_only() {
    let src = "sig A { s: one String }\nrun { some a: A | a.s = \"-/ say \\\"hi\\\" /-\" } for 2\n";
    let e = lean(src, false).unwrap();
    // 文字列の中身は Lean のコメントにだけ出る（引用符・コメントの記号は逃がす）
    assert!(e.text.contains("文字列のリテラル"));
    assert!(!e.text.contains("\"-/ say"));
}

#[test]
fn integers_are_exported_with_the_width_as_a_parameter() {
    let src = "sig A { n: one Int }\n\
               assert NonNeg { all a: A | a.n >= 0 }\n\
               assert MinusSelf { all x: Int | minus[x, x] = 0 }\n\
               check NonNeg for 2 A, 4 bits\n\
               check MinusSelf for 4 bits\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(t.contains("import Uso800.Int"));
    // 構造体は幅 `N` を引数に取り、整数の列は `BitVec N`
    assert!(t.contains("structure TInst (α : Type) (N : Nat) where"));
    assert!(t.contains("n : α → BitVec N → Bool"));
    // 量化子 `all x: Int` は `BitVec N` のすべての値で
    assert!(t.contains("∀ x ∈ allBV N"));
    // 定理は幅も引数にして、すべての幅の主張にする。調べた幅は注釈に書く
    assert!(t.contains(
        "theorem MinusSelf {α : Type} [DecidableEq α] (N : Nat) (hN : 1 ≤ N) (m : TInst α N) (h : m.facts)"
    ));
    assert!(t.contains("`check MinusSelf` for A 3, 4 bits: 反例なし（有界）"));
    assert!(t.contains("すべてのビット幅 `N`（1 以上）で成り立つ"));
    // 反例は幅を具体値（調べた幅）にして `decide` で確かめる
    assert!(t.contains("def cex_NonNeg : TInst (Fin 1) 4 where"));
    assert!(t.contains("example : cex_NonNeg.facts ∧ cex_NonNeg.NonNeg_neg := by"));
    assert_eq!(e.stats.theorems, 1);
    assert_eq!(e.stats.examples, 1);
}

#[test]
fn overflow_is_exported_as_defined_true_and_defined_false() {
    let src = "sig A {}\ncheck { all x: Int | plus[x, 1] > x } for 4 bits\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    // 真の側と偽の側（桁あふれした原子は、どちらでもない）の 2 つの定義
    assert!(t.contains("def check_0 {α : Type} {N : Nat}"));
    assert!(t.contains("IV.gt (IV.plus true (some x) (IV.lit N true 1)) (some x)"));
    assert!(t.contains("= some true"));
    assert!(t.contains("def check_0_neg"));
    assert!(t.contains("∃ x ∈ allBV N"));
    assert!(t.contains("= some false"));
    // uso800 の「反例なし」は「定義されていて偽になる解がない」。定理はその偽の側の否定
    assert!(t.contains("¬ m.check_0_neg := by"));
    assert!(!t.contains("m.check_0 := by"));
}

#[test]
fn wrap_mode_uses_wrapping_operations() {
    let src =
        "option overflow = wrap\nsig A {}\ncheck { all x: Int | plus[x, 1] > x } for 4 bits\n";
    let e = lean(src, true).unwrap();
    assert!(e.text.contains("IV.plus false"));
    assert!(!e.text.contains("IV.plus true"));
    // wrap でも反例が出る（7 + 1 は -8 に巻き戻る）ので、反例の `example` になる（0 での除算がないので偽の側は `¬`）
    assert!(
        e.text
            .contains("example : cex_check_0.facts ∧ ¬ cex_check_0.check_0 := by")
    );
}

#[test]
fn cardinality_division_and_sum_are_exported() {
    let src = "sig A { v: one Int }\n\
               check { #A <= 3 } for 3 A, 4 bits\n\
               check { all x, y: Int | y != 0 implies plus[mul[div[x, y], y], rem[x, y]] = x } for 4 bits\n\
               check { (sum a: A | a.v) = (sum a: A | a.v) } for 2 A, 4 bits\n";
    let e = lean(src, true).unwrap();
    assert!(e.text.contains("IV.ofNat N true (cnt m.univ fun"));
    assert!(e.text.contains("IV.div true"));
    assert!(e.text.contains("IV.rem "));
    assert!(e.text.contains("IV.sum N true (m.univ.flatMap fun"));
}

#[test]
fn int_and_atoms_in_one_column_use_the_sum_type() {
    // `univ` を経由して、整数と sig の原子が同じ列に混ざる（Round 14: `α ⊕ BitVec N`、宇宙の全体は `m.allM`）
    let e = lean(
        "sig A { n: one Int }\ncheck { all x: univ | some x } for 3 A, 4 bits",
        true,
    )
    .unwrap();
    let t = &e.text;
    assert!(t.contains(
        "def allM {α : Type} {N : Nat} [DecidableEq α] (m : TInst α N) : List (α ⊕ BitVec N)"
    ));
    assert!(t.contains("∀ x ∈ m.allM,"), "{t}");
    // `Sig + Int` を型にするフィールドは、混ざる列
    let e = lean(
        "sig A { n: one Int, f: set (A + Int) }\ncheck { all a: A | a.f in univ } for 2 A, 3 bits",
        false,
    )
    .unwrap();
    assert!(e.text.contains("f : α → (α ⊕ BitVec N) → Bool"));
}

#[test]
fn closure_over_mixed_and_int_columns_is_exported() {
    // 整数を含む列がある関係の `^`・`*`（Round 15）: 混ざる列は `α ⊕ BitVec N` の上（`m.allM`）で閉じる
    let e = lean(
        "sig A { n: one Int, f: set (A + Int) }\ncheck { some ^f } for 2 A, 3 bits",
        true,
    )
    .unwrap();
    let t = &e.text;
    assert!(t.contains("Rel.closure m.allM"), "{t}");
    assert!(t.contains("def allM"), "{t}");
    // `A -> Int` の列（原子と整数）も、混ざる列に上げて閉じる
    let e = lean(
        "sig A { n: one Int }\ncheck { some *n } for 2 A, 3 bits",
        false,
    )
    .unwrap();
    assert!(e.text.contains("Rel.rclosure m.allM"), "{}", e.text);
    // 整数だけの列は `BitVec N` の上
    let e = lean(
        "sig B { m: Int -> Int }\ncheck { all b: B | ^(b.m) in b.m } for 2 B, 3 bits",
        false,
    )
    .unwrap();
    assert!(e.text.contains("Rel.closure (allBV N)"), "{}", e.text);
    // 原子どうしは今までどおり（`m.univ`）
    let e = lean(
        "sig A { p: lone A }\ncheck { all a: A | a >> ^p in A } for 3 A",
        false,
    )
    .unwrap();
    assert!(e.text.contains("Rel.closure m.univ"), "{}", e.text);
}

#[test]
fn non_int_specs_keep_the_old_shape() {
    // 整数を使わない仕様は、幅 `N` を引数に取らない
    let src =
        "sig A { r: set A }\nassert T { all x: A | x in x.r implies x in x.r }\ncheck T for 3\n";
    let e = lean(src, true).unwrap();
    assert!(e.text.contains("structure TInst (α : Type) where"));
    assert!(!e.text.contains("import Uso800.Int"));
    assert!(e.text.contains("(m : TInst α) (h : m.facts)"));
}

#[test]
fn bits_in_scope_alone_do_not_block_export() {
    // perm.uso は `3 bits` を書くが、整数は使っていない
    let src = std::fs::read_to_string(repo_root().join("examples/perm.uso")).unwrap();
    assert!(lean(&src, true).is_ok());
}

#[test]
fn counterexample_becomes_example_and_no_theorem() {
    let src = "sig A { r: set A }\nassert Sym { all x, y: A | y in x.r implies x in y.r }\ncheck Sym for 3\n";
    let e = lean(src, true).unwrap();
    assert_eq!(e.stats.theorems, 0);
    assert_eq!(e.stats.examples, 1);
    assert_eq!(e.stats.refuted, 1);
    assert!(
        e.text
            .contains("example : cex_Sym.facts ∧ ¬ cex_Sym.Sym := by")
    );
    assert!(!e.text.contains("theorem Sym"));
}

#[test]
fn passing_assert_becomes_theorem_with_range_and_hash() {
    let src = "sig A { r: set A }\nassert Triv { all x: A | x in x.r implies x in x.r }\ncheck Triv for 3\n";
    let e = lean(src, true).unwrap();
    assert_eq!(e.stats.theorems, 1);
    assert_eq!(e.stats.examples, 0);
    assert!(e.text.contains("theorem Triv"));
    assert!(e.text.contains("`check Triv` for A 3: 反例なし（有界）"));
    assert!(e.text.contains("`.uso` の sha256:"));
    assert!(e.text.contains("sorry"));
}

#[test]
fn no_results_writes_every_assert_as_theorem() {
    let src = "sig A { r: set A }\nassert Sym { all x, y: A | y in x.r implies x in y.r }\ncheck Sym for 3\n";
    let e = lean(src, false).unwrap();
    assert_eq!(e.stats.theorems, 1);
    assert_eq!(e.stats.examples, 0);
    assert!(e.text.contains("`--no-results`"));
    assert!(!e.text.contains("def cex_"));
}

#[test]
fn export_is_deterministic() {
    let src = std::fs::read_to_string(repo_root().join("examples/perm.uso")).unwrap();
    let a = lean(&src, true).unwrap().text;
    let b = lean(&src, true).unwrap().text;
    assert_eq!(a, b);
}

#[test]
fn lean_names_are_made_safe() {
    let src = "sig Bool { end: lone Bool, at: set Bool }\n\
               pred decide[x: Bool] { some x.end }\n\
               pred structural[m: Bool] { some m.at }\n\
               run { some m: Bool | decide[m] and structural[m] } for 3\n";
    let e = lean(src, false).unwrap();
    // 予約語は « » で囲み、書き出しが使う名前と衝突する宣言は番号を付ける
    assert!(e.text.contains("«end» : α → α → Bool"));
    assert!(e.text.contains("Bool_2 : α → Bool"));
    assert!(e.text.contains("def decide_2"));
    assert!(e.text.contains("def structural_2"));
    // 局所変数の `m` は仕様の値 `m` と衝突しない
    assert!(e.text.contains("(m_1 : α)"));
}

#[test]
fn comment_text_cannot_close_lean_comments() {
    let src = "sig A {}\nassert T { all x: A | x in A }\ncheck T for 2\n";
    let m = model(src);
    let e = export(
        &m,
        "/tmp/-weird-/path.uso",
        src,
        &Options {
            module: "T".to_string(),
            include_results: true,
        },
    )
    .unwrap();
    assert!(!e.text.contains("/tmp/-weird-"));
}

#[test]
fn temporal_spec_exports_lasso_counterexamples() {
    let src = std::fs::read_to_string(repo_root().join("examples/order.uso")).unwrap();
    let e = lean(&src, true).unwrap();
    assert!(e.text.contains("def step"));
    // 時刻は、ずらした値 `m_1.status 0 …` と次の状態 `m.status 1 …` で読む
    assert!(e.text.contains("m.status 1"));
    assert!(e.text.contains("Uso800.Always m (fun m_1 =>"));
    assert!(e.text.contains("import Uso800.Lasso"));
    // 反例（EveryOrderShips）と例（run）がラッソの具体値として書き出される
    assert_eq!(e.stats.examples, 2);
    assert!(e.text.contains("Uso800.Lasso.fold"));
    assert!(
        e.text
            .contains("instance : Uso800.Lasso cex_EveryOrderShips")
    );
    assert!(e.text.contains(".shift_per cex_EveryOrderShips 0 1"));
    assert!(e.text.contains("(k := 1) (l := 0) (p := 1)"));
    assert!(
        e.text.contains(
            "example : cex_EveryOrderShips.facts ∧ ¬ cex_EveryOrderShips.EveryOrderShips"
        )
    );
    // 反例のある時相の表明は定理にしない
    assert!(e.text.contains("theorem ShippedIsFinal"));
    assert!(!e.text.contains("theorem EveryOrderShips"));
    assert!(!e.warnings.iter().any(|d| d.code == "E0611"));
}

#[test]
fn inductive_skeleton_has_only_two_sorry_lemmas() {
    let root = repo_root();
    let mutex = std::fs::read_to_string(
        root.join("crates/uso800-lean/tests/temporal_specs/mutex_inductive.uso"),
    )
    .unwrap();
    let chain = std::fs::read_to_string(
        root.join("crates/uso800-lean/tests/temporal_specs/chain_inductive.uso"),
    )
    .unwrap();
    for (src, names, sorries) in [
        (&mutex, vec!["Mutex"], 2),
        (&chain, vec!["Weak", "Strong"], 4),
    ] {
        let e = lean(src, true).unwrap();
        for n in &names {
            for suffix in ["_init", "_step"] {
                assert!(
                    e.text.contains(&format!("theorem {n}{suffix} ")),
                    "{n}{suffix}"
                );
            }
            // 本体の定理は補題から帰納法で閉じる（本体に sorry はない）
            let head = format!("theorem {n} {{α");
            let at = e.text.find(&head).unwrap_or_else(|| panic!("{head}"));
            let rest = &e.text[at..];
            let end = rest.find("\n\n").unwrap();
            assert!(!rest[..end].contains("sorry"), "{n} の本体に sorry がある");
            assert!(rest[..end].contains("induction j with"));
            assert!(rest[..end].contains(&format!("exact {n}_step")));
        }
        // sorry は補題だけ（2 つの補題 × 表明の数）
        assert_eq!(e.text.matches(":= by\n  sorry").count(), sorries);
    }
    // `check inductive` の結果が注釈に出る
    let e = lean(&mutex, true).unwrap();
    assert!(e.text.contains("スコープの中で帰納的"));
    let e = lean(&chain, true).unwrap();
    assert!(e.text.contains("帰納的でない（step の CTI あり"));
    assert!(e.text.contains("を強めた不変条件が要るかもしれません"));
}

#[test]
fn inductive_skeleton_is_not_written_for_other_shapes() {
    // `always P` でない表明・時相演算子を含む P・反例のある表明は、骨組みにしない
    let src = std::fs::read_to_string(repo_root().join("examples/order.uso")).unwrap();
    let e = lean(&src, true).unwrap();
    assert!(!e.text.contains("ShippedIsFinal_init"));
    assert!(!e.text.contains("EveryOrderShips_init"));
    let src = std::fs::read_to_string(
        repo_root().join("crates/uso800-lean/tests/temporal_specs/until_after.uso"),
    )
    .unwrap();
    let e = lean(&src, true).unwrap();
    assert!(!e.text.contains("_init "));
    assert!(e.stats.examples >= 5);
}

#[test]
fn set_param_actions_export_temporal_counterexamples() {
    // 集合を引数に取る操作（`set`・`some`・`lone`）は、範囲の部分集合の列挙（`Uso800.subsetFns`）で存在量化する
    // ので `decide` できる。時相の反例・例も書き出す（Round 15。Round 14 までは `E0611` で書き出さなかった）
    let src = std::fs::read_to_string(
        repo_root().join("crates/uso800-lean/tests/temporal_specs/set_param_trace.uso"),
    )
    .unwrap();
    let e = lean(&src, true).unwrap();
    assert!(e.text.contains("Uso800.subsetFns"), "{}", e.text);
    assert!(!e.text.contains("∃ s : α → Bool"), "{}", e.text);
    assert!(
        !e.warnings.iter().any(|d| d.code == "E0611"),
        "{:?}",
        e.warnings
    );
    assert_eq!(e.stats.examples, 3, "{}", e.text);
    assert!(
        e.text.contains("instance : Uso800.Lasso cex_NeverQ"),
        "{}",
        e.text
    );
    // 多重度は部分集合の条件になる（`lone`: 高々 1 つ）
    assert!(
        e.text.contains("s t18 = true → s t19 = true → t18 = t19") || e.text.contains("→ t"),
        "{}",
        e.text
    );
    // 反例・例がない仕様（`check deadlock` だけ）でも、定義の `Decidable` は付く
    let dl = std::fs::read_to_string(
        repo_root().join("crates/uso800-core/tests/temporal_specs/deadlock_set_param.uso"),
    )
    .unwrap();
    let e = lean(&dl, true).unwrap();
    assert!(e.text.contains("Decidable (m.step)"), "{}", e.text);
}

#[test]
fn int_inductive_skeleton_uses_the_negative_side() {
    // 整数の仕様（偽の側 `X_neg` がある表明）の帰納法の骨組み（Round 15）: `X_inv` は「`P` の偽の側が成り立たない」、
    // 本体 `X : ¬ m.X_neg` は 2 つの補題から閉じる（sorry は補題だけ）
    let src = std::fs::read_to_string(
        repo_root().join("crates/uso800-lean/tests/int_specs/inductive.uso"),
    )
    .unwrap();
    let e = lean(&src, true).unwrap();
    let t = &e.text;
    for n in ["WithinCap", "HalfNonNeg"] {
        for suffix in ["_init", "_step"] {
            assert!(t.contains(&format!("theorem {n}{suffix} ")), "{n}{suffix}");
        }
        assert!(t.contains(&format!("def {n}_inv ")), "{n}");
        let head = format!("theorem {n} {{α");
        let at = t.find(&head).unwrap_or_else(|| panic!("{head}"));
        let rest = &t[at..];
        let end = rest.find("\n\n").unwrap();
        let body = &rest[..end];
        assert!(!body.contains("sorry"), "{n} の本体に sorry がある");
        assert!(body.contains(&format!("¬ m.{n}_neg")), "{body}");
        assert!(body.contains("intro hneg"), "{body}");
        assert!(body.contains(&format!("exact {n}_step N hN")), "{body}");
        // `X_inv` は偽の側の否定
        let at = t.find(&format!("def {n}_inv ")).unwrap();
        assert!(
            t[at..]
                .lines()
                .nth(1)
                .unwrap()
                .trim_start()
                .starts_with("¬ ")
        );
    }
    // 反例のある表明（Positive）は、骨組みにしない
    assert!(!t.contains("Positive_init"));
    assert_eq!(e.text.matches(":= by\n  sorry").count(), 4);
}

/// `lean/Examples/*.lean` は、`uso800 lean` で生成し直しても変わらない。
#[test]
fn committed_examples_are_up_to_date() {
    let root = repo_root();
    for (stem, module) in [("perm", "Examples.Perm"), ("order", "Examples.Order")] {
        let rel = format!("examples/{stem}.uso");
        let src = std::fs::read_to_string(root.join(&rel)).unwrap();
        let m = model(&src);
        let e = export(
            &m,
            &rel,
            &src,
            &Options {
                module: module.to_string(),
                include_results: true,
            },
        )
        .unwrap();
        let committed = std::fs::read_to_string(
            root.join("lean/Examples")
                .join(format!("{}.lean", module.rsplit('.').next().unwrap())),
        )
        .unwrap();
        assert_eq!(
            e.text, committed,
            "lean/{module} が古いです。`uso800 lean {rel} --module {module} --out lean` で生成し直してください"
        );
    }
}

/// `lean/Uso800/Lasso.lean`・`lean/Uso800/Past.lean`（時相の反例の再検査の信頼の根）には、コメントの外に
/// `sorry`・`axiom`・`native_decide` がない。
#[test]
fn lasso_library_has_no_sorry_axiom_or_native_decide() {
    // （ファイル, そこにあるはずの補題）
    let files: [(&str, &[&str]); 2] = [
        (
            "Lasso.lean",
            &[
                "forall_iff",
                "exists_iff",
                "until_iff",
                "notUntil_iff",
                "fold_period",
            ],
        ),
        (
            "Past.lean",
            &[
                "once_per",
                "hist_per",
                "since_per",
                "triggered_per",
                "forall_reduce",
                "until_reduce",
                "notUntil_reduce",
                "PerM.fold",
            ],
        ),
    ];
    for (file, lemmas) in files {
        let text = std::fs::read_to_string(repo_root().join("lean/Uso800").join(file)).unwrap();
        // `/- … -/` のコメントを除く
        let mut code = String::new();
        let mut rest = text.as_str();
        while let Some(a) = rest.find("/-") {
            code.push_str(&rest[..a]);
            let after = &rest[a + 2..];
            let b = after.find("-/").expect("コメントが閉じている");
            rest = &after[b + 2..];
        }
        code.push_str(rest);
        for bad in [
            "sorry",
            "axiom",
            "native_decide",
            "unsafe",
            "implemented_by",
            "Classical",
        ] {
            assert!(!code.contains(bad), "{file} に `{bad}` がある");
        }
        // 縮約の補題が実際にある
        for lemma in lemmas {
            assert!(code.contains(lemma), "{file}: {lemma}");
        }
    }
}

#[test]
fn universe_with_int_atoms_that_differs_by_command_is_exported_with_ints_flag() {
    // uso800 は、コマンドから届く式に `Int` の集合などがあるときだけ、宇宙に整数の原子を入れる（Round 11 の
    // 「意味の違い」2）。`univ` を使うコマンドで整数の原子が入らないのに、仕様のほかの場所には `Int` がある仕様は、
    // Round 14 までは書き出さなかった。Round 15 から、構造体のフィールド `ints` とコマンドの文脈 `ctx_k` で持つ
    let src = "sig A {}\n\
               pred hasInt { some i: Int | i = i }\n\
               check { all x: univ | x in A } for 2 A, 3 bits\n\
               run hasInt for 2 A, 3 bits\n\
               run { hasInt and some x: univ | not (x in A) } for 2 A, 3 bits\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(t.contains("  ints : Bool"), "{t}");
    assert!(
        t.contains("(if m.ints then (allBV N).map Sum.inr else [])"),
        "{t}"
    );
    assert!(t.contains("def ctx_1 ") && t.contains("def ctx_2 "), "{t}");
    assert!(
        t.contains("m.ints = false") && t.contains("m.ints = true"),
        "{t}"
    );
    // 定理は、そのコマンドの文脈を仮定にする
    assert!(t.contains("(hs : m.ctx_1)"), "{t}");
    // 反例・例は `ints` の値を持ち、文脈も確かめる
    assert!(t.contains("  ints := true"), "{t}");
    assert!(
        t.contains("  ints := false") || !t.contains("cex_check"),
        "{t}"
    );
    assert!(t.contains(".ctx_2 ∧"), "{t}");
    // 同じ `univ` でも、どのコマンドにも `Int` が届くなら、フィールドは要らない（今までの形）
    let ok = "sig A { n: one Int }\n\
              check { all x: univ | x in A } for 2 A, 3 bits\n";
    let e = lean(ok, false).unwrap();
    assert!(!e.text.contains("ints : Bool"), "{}", e.text);
}

#[test]
fn string_atoms_are_numbered_with_sig_atoms_in_counterexamples() {
    // 反例の `Fin n` は、sig の原子のあとに文字列の原子が並ぶ。`String` の集合とリテラルの原子の値は、
    // その解の文字列の原子（そのコマンドから届くリテラルの数だけ）
    let src = "sig A { name: one String }\n\
               check { all a: A | a.name != \"x\" } for 1\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(t.contains("def cex_check_0 : TInst (Fin 2) where"), "{t}");
    assert!(t.contains("原子: 0 = A$0, 1 = String$0"), "{t}");
    assert!(t.contains("strs := fun a => [1].contains a.val"), "{t}");
    assert!(t.contains("lit_0 := (1 : Fin 2)"), "{t}");
    assert!(
        t.contains("example : cex_check_0.facts ∧ cex_check_0.check_0_neg")
            || t.contains("example : cex_check_0.facts ∧ ¬ cex_check_0.check_0"),
        "{t}"
    );
}

#[test]
fn releases_and_sequence_are_exported_with_decidable_counterexamples() {
    // `releases` は `Uso800.Releases`（偽の側は `Uso800.Until`）。`a ; b` は型検査で `a and after b`。反例は `decide` で確かめる
    let src = std::fs::read_to_string(
        repo_root().join("crates/uso800-lean/tests/temporal_specs/releases_seq.uso"),
    )
    .unwrap();
    let e = lean(&src, true).unwrap();
    assert!(e.text.contains("Uso800.Releases m"), "{}", e.text);
    assert!(e.text.contains("Uso800.Until"), "{}", e.text);
    assert!(
        !e.warnings
            .iter()
            .any(|d| d.code == "E0611" || d.code == "E0612"),
        "{:?}",
        e.warnings
    );
    assert!(e.stats.examples >= 4, "{}", e.text);
    assert!(!e.text.contains("uso_now"), "{}", e.text);
}

#[test]
fn past_operators_are_exported_with_history_and_decidable_counterexamples() {
    // 過去の演算子は無限のトレースの意味で書く（構造体は絶対の時刻で持ち、位置 `uso_now` を進める）。
    // 時相の演算子の本体は、位置を 0 に取り直した値を束縛した `Uso800.AtNow` の上の式。反例・例はラッソの
    // 具体値（`Uso800.PLasso`）にして `decide` で確かめる（Round 17）
    let src = "sig Item {}\n\
               sig Box { var held: set Item }\n\
               action put[b: Box, i: Item] { not (i in b.held)  b.held' = b.held + i }\n\
               init { no held }\n\
               assert Prev { always all b: Box, i: Item | (before (i in b.held)) implies (i in b.held) }\n\
               assert Sin { always all b: Box | ((no b.held) since (some b.held)) implies ((some b.held) or (no b.held)) }\n\
               check Prev for 2\n\
               check Sin for 2\n\
               run { eventually (some b: Box | historically (no b.held)) } for 2\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(t.contains("import Uso800.Past"), "{t}");
    assert!(t.contains("uso_now : Nat"), "{t}");
    assert!(t.contains("m.uso_now = 0 ∧"), "{t}");
    assert!(t.contains("Uso800.Before m_1 (fun m_2 =>"), "{t}");
    assert!(t.contains("Uso800.Since m_1 (fun m_2 =>"), "{t}");
    assert!(t.contains("Uso800.AtNow m_2 (fun w =>"), "{t}");
    assert!(!t.contains("Uso800.Hist.back m"), "{t}");
    assert!(t.contains("instance {α : Type} : Uso800.Hist"), "{t}");
    assert!(t.contains("theorem win_per"), "{t}");
    // 未来の演算子を含む定義の `Decidable` は、ラッソの証拠 `PLasso` つき
    assert!(t.contains("[Uso800.PLasso m l p]"), "{t}");
    assert!(!t.contains("[Uso800.Lasso m l p]"), "{t}");
    // 反例・例はラッソの具体値（`Uso800.PLasso` のインスタンス）で、`decide` で確かめる
    assert!(t.contains("instance : Uso800.PLasso cex_run_"), "{t}");
    assert!(t.contains("uso_now := 0"), "{t}");
    assert!(e.stats.examples >= 1, "{t}");
    assert!(
        !e.warnings.iter().any(|d| d.code == "E0612"),
        "{:?}",
        e.warnings
    );
}

#[test]
fn past_operators_inside_predicates_are_expanded_at_the_call() {
    // 述語の中に過去の演算子があるとき（Round 20）、その述語を呼ぶ式は本体を呼び出しの場所で展開する。
    // 周期性を式の構造から組めるので、反例・例を書き出す（E0612 にならない）
    let src = "var sig P {}\nvar sig Q {}\n\
               pred wasP { once some P }\n\
               pred qAfterP { some Q and wasP }\n\
               check { always (some Q implies wasP) } for 2, 4 steps\n\
               run { eventually qAfterP } for 2, 4 steps\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(e.stats.examples >= 2, "{t}");
    assert!(
        !e.warnings.iter().any(|d| d.code == "E0612"),
        "{:?}",
        e.warnings
    );
    // 述語の定義は今までどおり（`Once m …`）。呼び出しは展開される（`m_1.wasP` とは書かない）
    assert!(t.contains("Uso800.Once m (fun m_1 =>"), "{t}");
    assert!(t.contains("Uso800.Once m_1 (fun m_2 =>"), "{t}");
    assert!(!t.contains("m_1.wasP"), "{t}");
    assert!(t.contains("instance : Uso800.PLasso"), "{t}");
    assert!(t.contains("[Uso800.PLasso m l p]"), "{t}");
}

#[test]
fn past_operators_inside_invariants_and_actions_are_expanded_in_facts() {
    // 本体に時相の演算子がある invariant・操作は、窓（位置 0 に取り直した値）の上では過去を読めないので、
    // `facts` の `always` の中で展開して並べる。それ以外は `stateInv`・`stepNow` として窓の上に置く
    let src = "one sig F {}\nsig A { var x: set F, var y: set F }\n\
               init { no x  no y }\n\
               action setx[a: A] { no a.x  a.x' = F }\n\
               action sety[a: A] { once (some a.x)  no a.y  a.y' = F }\n\
               invariant { all a: A | some a.y implies once (some a.x) }\n\
               check { always (all a: A | some a.y implies some a.x) } for 2, 4 steps\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(t.contains("def stepNow"), "{t}");
    assert!(
        t.contains("Uso800.Always m (fun m_1 => (Uso800.AtNow m_1 (fun w => w.stateInv)) ∧"),
        "{t}"
    );
    assert!(t.contains("Uso800.AtNow m_1 (fun w => w.stepNow)"), "{t}");
    assert!(
        !e.warnings.iter().any(|d| d.code == "E0612"),
        "{:?}",
        e.warnings
    );
    // 時相の演算子がある操作・invariant がなければ、これまでの形のまま（`stepNow` は出ない）
    let plain = "one sig F {}\nsig A { var x: set F }\ninit { no x }\n\
                 action setx[a: A] { no a.x  a.x' = F }\n\
                 check { before (some x) implies some x } for 2, 4 steps\n";
    let t = lean(plain, true).unwrap().text;
    assert!(!t.contains("stepNow"), "{t}");
    assert!(
        t.contains("Uso800.Always m (fun m_1 => Uso800.AtNow m_1 (fun w => w.stateInv ∧ w.step))"),
        "{t}"
    );
}

#[test]
fn past_operators_with_var_arguments_bind_the_value_at_the_call() {
    // 時相の演算子を含む述語に `var` を読む式を引数として渡す呼び出し（Round 25）: 引数の値は、呼び出しの時刻で
    // `∃ s ∈ Uso800.subsetFns …, Uso800.AtNow m_1 (fun w => s = 引数) ∧ 本体` と束縛し、本体には定数として渡す
    // （引数の式を本体の別の時刻のモデルの式に入れると、`PerM.atNow` の `φ` が束縛された時刻に依ってしまう）
    let src = "var sig P {}\nvar sig Q {}\n\
               pred hadAll[s: set univ] { once (s in P) }\n\
               check { always (hadAll[Q] implies some P) } for 2, 4 steps\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(e.stats.examples >= 1, "{t}");
    assert!(
        !e.warnings.iter().any(|d| d.code == "E0612"),
        "{:?}",
        e.warnings
    );
    assert!(
        t.contains("∃ s ∈ (Uso800.subsetFns m.univ), Uso800.AtNow m_1 (fun w =>"),
        "{t}"
    );
    assert!(t.contains("instance : Uso800.PLasso"), "{t}");
    assert!(!t.contains("m_1.hadAll"), "{t}");
    // 整数の引数は、`IV N` の値（未定義を含む）を走らせる
    let src = "sig A { var n: one Int }\n\
               pred was[a: A, k: Int] { once (a.n = k) }\n\
               check { always (all a: A | was[a, a.n]) } for 2 A, 3 bits, 3 steps\n";
    let t = lean(src, true).unwrap().text;
    assert!(
        t.contains("∃ k ∈ (none :: (allBV N).map some), Uso800.AtNow m_1 (fun w =>"),
        "{t}"
    );
    // 2・3 項の関係の値になる引数も、部分集合の列挙（`Uso800.subsetFns2`。Round 26）で束縛する
    let src = "sig A { var r: A -> A }\n\
               pred has[s: A -> A] { once (some s) }\n\
               check { always (all a: A | has[a.r]) } for 2 A, 3 steps\n";
    let e = lean(src, true).unwrap();
    assert!(e.stats.examples >= 1, "{}", e.text);
    assert!(
        !e.warnings.iter().any(|d| d.code == "E0612"),
        "{:?}",
        e.warnings
    );
    assert!(
        e.text
            .contains("∃ s ∈ (Uso800.subsetFns2 m.univ m.univ), Uso800.AtNow m_1 (fun w =>"),
        "{}",
        e.text
    );
    assert!(
        e.text.contains("set_option maxRecDepth 100000 in"),
        "{}",
        e.text
    );
    // 4 項以上の関係の値になる引数は、まだ書けない（E0612。仕様と定理の文は書き出す）
    let src = "sig A { var r: A -> A -> A -> A }\n\
               pred has[s: A -> A -> A -> A] { once (some s) }\n\
               check { always (all a: A | has[a.r]) } for 2 A, 3 steps\n";
    let e = lean(src, true).unwrap();
    assert_eq!(e.stats.examples, 0, "{}", e.text);
    assert!(
        e.warnings.iter().any(|d| d.code == "E0612"),
        "{:?}",
        e.warnings
    );
    assert!(e.text.contains("m_1.has"), "{}", e.text);
}

#[test]
fn past_operators_inside_functions_are_expanded_at_the_call() {
    // 本体に時相の演算子がある関数（Round 26）: 呼び出しは本体を呼び出しの場所で展開する。関係の式は `Bool` でなく
    // `Prop` の関数（`relp.rs`）で組み、`decide` を使わない（`Decidable` は、ラッソの上でしか作れないので）。
    // 関数の定義そのものは `Prop` の関数で書く（読み手のため。呼び出しには使わない）
    let src = "sig Item {}\nsig Box { var held: set Item }\n\
               fun ever[b: Box]: set Item { {i: Item | once (i in b.held)} }\n\
               fun soon[b: Box]: set Item { (some b.held) => {i: Item | eventually (i in b.held)} else none }\n\
               check { always (all b: Box | b.held in ever[b]) } for 2, 4 steps\n\
               check { always (all b: Box | ever[b] in b.held) } for 2, 4 steps\n\
               check { always (all b: Box | soon[b] in b.held) } for 2, 4 steps\n\
               run { eventually (some b: Box | some ever[b]) } for 2, 4 steps\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(
        !e.warnings.iter().any(|d| d.code == "E0612"),
        "{:?}",
        e.warnings
    );
    assert!(e.stats.examples >= 2, "{t}");
    // 呼び出しの場所で展開した内包表記（`Once` は呼び出しの時刻 `m_1` から）
    assert!(
        t.contains(
            "(fun i => (Uso800.AtNow m_1 (fun w => m.Item i = true)) ∧ (Uso800.Once m_1 (fun m_2 =>"
        ),
        "{t}"
    );
    assert!(!t.contains("m_1.ever"), "{t}");
    assert!(!t.contains("decide (Uso800.Once"), "{t}");
    assert!(!t.contains("decide (Uso800.Eventually"), "{t}");
    // 定義は `Prop` の関数
    assert!(t.contains("def ever {α : Type}"), "{t}");
    assert!(t.contains("α → Prop :="), "{t}");
    // 整数の式（`#`）・閉包・`var` を読む `let` の中の時相の演算子は、まだ書けない（E0612。仕様と定理の文は書き出す）
    let unsupported = [
        "check { always (all b: Box | #ever[b] > 0 implies some b.held) } for 2, 4 steps",
        "check { always (all b: Box | b.held in ever[b]) and some ^(ever2[]) } for 2, 4 steps",
        "check { always (all b: Box | let x = b.held | once (some x)) } for 2, 4 steps",
    ];
    for last in unsupported {
        let src = format!(
            "sig Item {{}}\nsig Box {{ var held: set Item }}\n\
             fun ever[b: Box]: set Item {{ {{i: Item | once (i in b.held)}} }}\n\
             fun ever2[]: Box -> Box {{ {{a, b: Box | once (some a.held and some b.held)}} }}\n{last}\n"
        );
        let e = lean(&src, true).unwrap();
        assert_eq!(e.stats.examples, 0, "{last}\n{}", e.text);
        assert!(
            e.warnings.iter().any(|d| d.code == "E0612"),
            "{last}\n{:?}",
            e.warnings
        );
    }
}

#[test]
fn sequences_are_exported_with_the_length_bound_as_a_field() {
    // 列（`seq`。Round 16）: 構造体に長さの上限 `seqN`、添字の集合は `0 ≤ i.toInt < m.seqN`。
    // 列の演算は普通の関数で、反例・例には `seqN := 3` が入る
    let src = "sig Item {}\nsig Box { items: seq Item }\n\
               assert FirstIn { all b: Box | some b.items implies first[b.items] in elems[b.items] }\n\
               assert Wrong { all b: Box | some b.items implies first[b.items] = last[b.items] }\n\
               check FirstIn for 3 but 3 seq\n\
               check Wrong for 3 but 3 seq\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(!t.contains("E0601"), "{t}");
    assert!(
        t.contains("structure TInst (α : Type) (N : Nat) where"),
        "{t}"
    );
    assert!(t.contains("seqN : Nat"), "{t}");
    assert!(t.contains("(m.seqN : Int)"), "{t}");
    assert!(t.contains("seqN := 3"), "{t}");
    assert_eq!(e.stats.theorems, 1);
    assert_eq!(e.stats.examples, 1);
    // 列を使わない仕様には、seqN は入らない
    let e = lean("sig A { f: set A }\nrun { some f } for 2\n", true).unwrap();
    assert!(!e.text.contains("seqN"));
}

#[test]
fn unbounded_holds_is_reported_as_unbounded_not_bounded() {
    let src = "enum St { Idle, Crit }\n\
sig P { var st: one St }\n\
init { all p: P | p.st = Idle }\n\
action enter[p: P] { p.st = Idle  no q: P | q.st = Crit  p.st' = Crit }\n\
action leave[p: P] { p.st = Crit  p.st' = Idle }\n\
assert Mutex { always (all p, q: P | (p.st = Crit and q.st = Crit) implies p = q) }\n\
check Mutex for 3 P, unbounded steps\n\
check Mutex for 3 P, 4 steps\n";
    let out = lean(src, true).expect("書き出せる").text;
    assert!(
        out.contains("unbounded steps") && out.contains("どの長さのトレースでも成り立つ"),
        "{out}"
    );
    assert!(
        out.contains("4 steps") && out.contains("反例なし（有界）"),
        "{out}"
    );
}

#[test]
fn fairness_is_exported_as_assumption_on_the_loop() {
    // 公平性（`fair action`）は `facts` の最後の仮定 `fairness` として書き出す（Round 20。E0613 で断っていたのを変えた）。
    // 輪の上の `always eventually …`。`option fairness = off` なら書き出さない
    let body = "one sig F {}\nsig A { var up: set F }\ninit { no up }\n\
                fair action on[a: A] { no a.up  a.up' = F }\n\
                assert Ups { eventually some up }\n\
                check Ups for 2, 4 steps\n";
    let e = lean(body, true).expect("公平性つきでも書き出せる");
    let t = &e.text;
    assert!(t.contains("def fairness"), "{t}");
    assert!(t.contains("def fair_en_on"), "{t}");
    assert!(t.contains("def fair_ex_on"), "{t}");
    assert!(
        t.contains("∀ a ∈ m.univ, (Uso800.Always m (fun m_1 => Uso800.Eventually m_1 (fun m_2 => ¬ m_2.fair_en_on a ∨ m_2.fair_ex_on a)))"),
        "{t}"
    );
    assert!(t.contains("  m.fairness\n"), "{t}");
    // 公平性を切れば、公平性の定義は出ない
    let off = format!("option fairness = off\n{body}");
    let e = lean(&off, true).expect("公平性を切れば書き出せる");
    assert!(!e.text.contains("fairness"), "{}", e.text);
    // 公平な操作がなければ、これまでどおり
    let plain = body.replace("fair action", "action");
    assert!(!lean(&plain, true).unwrap().text.contains("fairness"));
    // 強い公平性は含意（有効が何度も起きるなら、実行も何度も起きる）。`any` は引数を存在量化する
    let strong = body.replace("fair action", "strong fair any action");
    let t = lean(&strong, true).unwrap().text;
    assert!(
        t.contains("(Uso800.Always m (fun m_1 => Uso800.Eventually m_1 (fun m_2 => m_2.fair_en_on))) → (Uso800.Always m (fun m_1 => Uso800.Eventually m_1 (fun m_2 => m_2.fair_ex_on)))"),
        "{t}"
    );
    assert!(t.contains("∃ a ∈ m.univ"), "{t}");
}

#[test]
fn fairness_per_argument_needs_atom_or_int_parameters() {
    // 引数の組ごとの公平性は、引数が原子か整数のとき（Round 25 で整数を足した）。整数は `BitVec N` の値すべてを
    // 全称量化する。整数と原子が混ざる型の引数は `fair any` にする（E0613 の範囲）
    let src = "sig A { var n: one Int }\ninit { all a: A | a.n = 0 }\n\
               fair action inc[a: A, k: Int] { k > 0  a.n' = plus[a.n, k] }\n\
               check { always (all a: A | a.n >= 0) } for 2 A, 3 steps, 3 bits\n";
    let t = lean(src, true).unwrap().text;
    assert!(t.contains("∀ a ∈ m.univ, ∀ k ∈ allBV N, "), "{t}");
    assert!(t.contains("m.inc a (some k)"), "{t}");
    // 整数と原子が混ざる型（`univ`）の引数は、まだ書けない
    let src = "sig A { var n: one Int }\ninit { all a: A | a.n = 0 }\n\
               fair action f[x: univ] { some x  all a: A | a.n' = a.n }\n\
               check { always (all a: A | a.n >= 0) } for 2 A, 3 steps, 3 bits\n";
    let errs = lean(src, true)
        .err()
        .expect("混ざる型の引数の組ごとの公平性は断られる");
    assert!(errs.iter().any(|d| d.code == "E0613"), "{errs:?}");
    let any = src.replace("fair action", "fair any action");
    assert!(lean(&any, true).is_ok());
}

#[test]
fn relation_and_integer_sequence_action_parameters_are_enumerated() {
    // 2 項の関係を引数に取る操作（Round 25）: 範囲の組の部分集合を `Uso800.subsetFns2` で列挙し、
    // 「引数の組が範囲に入る」と宣言の多重度（既定は `one`）を条件にする。`decide` の再帰が深いので `maxRecDepth` を上げる
    let src = "sig Node {}\nsig Net { var link: Node -> Node }\n\
               action wire[n: Net, e: Node -> Node] { n.link' = n.link + e }\n\
               init { all n: Net | no n.link }\n\
               check { always (all n: Net | #n.link < 2) } for exactly 1 Net, exactly 2 Node, 3 steps\n";
    let e = lean(src, true).unwrap();
    let t = &e.text;
    assert!(t.contains("Uso800.subsetFns2 m.univ m.univ"), "{t}");
    assert!(t.contains("set_option maxRecDepth 100000 in"), "{t}");
    assert!(e.stats.examples >= 1, "{t}");
    // 4 項以上は、まだ書けない（E0603）
    let src = "sig N {}\nsig Net { var link: N -> N -> N -> N }\n\
               action w[n: Net, e: N -> N -> N -> N] { n.link' = e }\n\
               check { always (all n: Net | some n.link) } for 1 Net, 1 N, 3 steps\n";
    let errs = lean(src, true).err().expect("4 項の引数は断られる");
    assert!(errs.iter().any(|d| d.code == "E0603"), "{errs:?}");
    // 整数の列の引数（`seq Int`）は、整数の値の並びを `Uso800.seqFns` で列挙する
    let src = "sig Box { var items: seq Int }\n\
               action load[b: Box, s: seq Int] { b.items' = s }\n\
               init { all b: Box | no b.items }\n\
               check { always (all b: Box | #b.items < 2) } for exactly 1 Box, 3 bits, 2 seq, 3 steps\n";
    let t = lean(src, true).unwrap().text;
    assert!(t.contains("Uso800.seqFns N ((allBV N).filter fun"), "{t}");
}
