//! uso800 の仕様（`Model`）と反例を、Lean 4 のコードに書き出す。
//!
//! - L1: 仕様の書き出し。sig・フィールドは `structure <Spec>Inst (α : Type)` のフィールド（`Bool` の関数）、
//!   構造の制約・invariant・述語・関数・表明は `def`、表明と `test expect … is theorem` は
//!   `theorem … := by sorry`（定理の注釈に、uso800 で調べたスコープと結果を書く）
//! - L2: 反例・例を、原子を `Fin n` にした具体的な値にして `example … := by decide`
//! - 時相（Round 14）: 式は「ずらした値」の上の述語（`Uso800.Always` など）。反例・例はラッソを `Nat → …` の
//!   周期的な値にして書き、`lean/Uso800/Lasso.lean` の補題（`∀ j` を `j < l + p` に縮める）から作った
//!   `Decidable` で `decide` する。`always P` の表明は帰納法の骨組み（`X_init`・`X_step` が `sorry`、本体は帰納法）
//!
//! 意味は docs/spec/lean4.md の 4 章と 10 章。Mathlib は使わない（Lean の core だけ）。
//! 整数は `BitVec N`（Round 13。幅 `N` は構造体と定理の引数）。整数と原子が混ざる列（`univ`・`iden`・
//! `Sig + Int`）は `α ⊕ BitVec N`（`m.allM`。Round 14）。整数まわりで書き出せない形は E0601。
//! 文字列（Round 14）は、リテラルごとの原子（構造体の `lit_k`）と `String` の集合 `strs`。コマンドごとに届く
//! リテラルだけが `String` に入る（`strCtx`）。
#![forbid(unsafe_code)]

mod cex;
mod emit;
mod int;
mod names;
mod rel;
mod relp;
mod results;
mod tr;

use sha2::{Digest, Sha256};
use uso800_core::model::*;
use uso800_core::result::Status;
use uso800_core::trace::InductivePhase;
use uso800_syntax::{Diagnostic, Span};

use crate::cex::{AtomMap, instance_def, param_terms, trace_def};
use crate::names::quote;
use crate::results::{CmdResult, Results, TestResult, run_all};
use crate::tr::Gen;

/// 診断コード（Lean の書き出し。帯 `E06xx` と番号は [案]）。
pub mod codes {
    /// 整数まわりで、まだ書き出せない形（整数を含む列の閉包など。Round 13 から。Round 14 で、整数と sig の原子が
    /// 混ざる列・`univ` を経由する式は書き出せるようになった）。
    pub const INT_UNSUPPORTED: &str = "E0601";
    /// 欠番（Round 14 から、文字列を使う仕様も書き出せる）。
    pub const STRING_UNSUPPORTED: &str = "E0602";
    /// その他、まだ書き出せない式・宣言。
    pub const UNSUPPORTED_EXPR: &str = "E0603";
    /// 警告: 前提だけで矛盾していて空振りの検査がある（定理の前提が矛盾しているかもしれない）。
    pub const VACUOUS_FACTS: &str = "E0610";
    /// 警告: 時相の反例・例を書き出せない（有限の道〔`check deadlock`・`check inductive` の CTI〕、
    /// 集合を引数に取る操作のある仕様）。その表明は定理にしない。
    pub const TEMPORAL_CEX_NOT_EXPORTED: &str = "E0611";
    /// 警告: 過去の演算子（`before` `once` `historically` `since` `triggered`）を使う仕様の時相の反例・例は、
    /// Lean で `decide` できない（ラッソの縮約の補題が、過去の演算子の入れ子の深さぶん輪を展開しないと成り立たない）。
    /// 仕様と定理の文は書き出す。帯の中の番号は案（Round 16）。
    pub const PAST_CEX_NOT_EXPORTED: &str = "E0612";
    /// 公平性（`fair action`・`strong fair action`）の書き出しで、まだ書き出せない形（Round 20 までは、公平性を仮定する
    /// 仕様はすべて書き出せなかった）。Round 25 で整数の引数も書き出せるようになり、いまは、引数の組ごとの公平性
    /// （`fair action`）で、引数が原子でも整数でもない（整数と原子が混ざる `one univ` などの）操作だけ。
    /// `fair any action` にするか、`option fairness = off` を付ければ書き出せる。
    pub const FAIRNESS_NOT_EXPORTED: &str = "E0613";
    /// エラー: 操作の発生 `a[args]`（Round 26。grammar 21 章）を使う仕様は書き出せない（遷移を読む式を Lean の述語にする
    /// 書き出しは、まだない）。発生を、操作の本体とフレームを展開した式に書き換えれば書き出せる。
    pub const OCCURS_NOT_EXPORTED: &str = "E0615";
}

pub struct Options {
    /// Lean のモジュール名（`Examples.Perm` のように `.` で区切ってよい）。構造体の名前は最後の部分から作る。
    pub module: String,
    /// コマンドを実行して、結果（スコープ・反例）を書き出しに反映するか。
    pub include_results: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// `theorem`（`sorry` つき）の数。
    pub theorems: usize,
    /// L2 の反例・例（`def` と `example`）の数。
    pub examples: usize,
    /// 反例があるので定理にしなかった表明・テストの数。
    pub refuted: usize,
}

pub struct Export {
    /// Lean のソース。
    pub text: String,
    pub module: String,
    pub struct_name: String,
    pub warnings: Vec<Diagnostic>,
    pub stats: Stats,
}

/// 仕様が整数を使うか（構造体が幅 `N` を引数に取るか）。
pub fn uses_integers(model: &Model) -> bool {
    crate::tr::model_uses_int(model)
}

/// モジュール名の最後の部分から構造体の名前を作る（`perm` → `PermInst`）。
pub fn struct_name_of(module: &str) -> String {
    let last = module.rsplit('.').next().unwrap_or(module);
    let mut s = String::new();
    for part in last.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut cs = part.chars();
        if let Some(c) = cs.next() {
            s.push(c.to_ascii_uppercase());
            s.push_str(cs.as_str());
        }
    }
    if s.is_empty() || s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        s.insert_str(0, "Spec");
    }
    format!("{s}Inst")
}

/// `file.uso` の名前からモジュール名の既定値を作る（`examples/perm.uso` → `Perm`）。
pub fn default_module_of(file: &str) -> String {
    let stem = std::path::Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Spec");
    let mut s = String::new();
    for part in stem.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut cs = part.chars();
        if let Some(c) = cs.next() {
            s.push(c.to_ascii_uppercase());
            s.push_str(cs.as_str());
        }
    }
    if s.is_empty() || s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        s.insert_str(0, "Spec");
    }
    s
}

/// Lean のコメントの中に置いても閉じたり開いたりしない形にする（`/-` と `-/` を崩す）。
fn comment_safe(s: &str) -> String {
    s.replace("/-", "/ -").replace("-/", "- /")
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 本体が成り立つ、という文（定理の結論）。桁あふれ・0 での除算がありうる本体は、uso800 の「反例なし」
/// （定義されていて偽になるインスタンスがない）に合わせて `¬ <偽の側>` と書く。
fn holds_text(name: &str, neg: &Option<String>) -> String {
    match neg {
        Some(n) => format!("¬ m.{n}"),
        None => format!("m.{name}"),
    }
}

/// 本体が破れている、という文（反例の `example`）。桁あふれがありうる本体は「偽の側」の定義そのもの。
fn refuted_text(inst: &str, name: &str, neg: &Option<String>) -> String {
    match neg {
        Some(n) => format!("{inst}.{n}"),
        None => format!("¬ {inst}.{name}"),
    }
}

/// 反例・例の `facts` の文。文字列の文脈がコマンドごとに違うときは、その文脈も足す。
fn facts_text(n: &str, ctx: &Option<String>) -> String {
    match ctx {
        Some(c) => format!("{n}.facts ∧ {n}.{c}"),
        None => format!("{n}.facts"),
    }
}

/// コマンドの結果の表示。`check inductive` は帰納性の言葉で書く（CTI は反例ではない）。
fn cmd_status_ja(c: &CmdResult) -> &'static str {
    if c.inductive_of.is_some() {
        let base = c
            .solved
            .as_ref()
            .and_then(|s| s.trace.as_ref())
            .is_some_and(|t| t.inductive == Some(InductivePhase::Base));
        match c.status {
            Status::Ok => {
                "スコープの中で帰納的（有界）。Lean では init → P と P ∧ 1 回の遷移 → P' の帰納法で証明できる見込みがある"
            }
            Status::Violation if base => {
                "帰納的でない（base: init と不変条件を満たす状態で P が破れる。表明そのものが偽の可能性が高い）"
            }
            Status::Violation => {
                "帰納的でない（step の CTI あり。反例ではない。P を強めると帰納的になることがある）"
            }
            s => status_ja(s, true),
        }
    } else if c.status == Status::Ok && c.unbounded_holds.is_some() {
        "反例なし（無界の検査: 原子のスコープの中で、どの長さのトレースでも成り立つ）"
    } else {
        status_ja(c.status, c.is_check)
    }
}

fn status_ja(status: Status, is_check: bool) -> &'static str {
    match status {
        Status::Ok => "反例なし（有界）",
        Status::Violation => "反例あり",
        Status::Sat => {
            if is_check {
                "インスタンスあり"
            } else {
                "例あり"
            }
        }
        Status::Unsat => "例なし（有界）",
        Status::Deadlock => "行き止まりあり",
        Status::Timeout => "決着がつかなかった（時間切れ）",
        Status::ResourceLimit => "上限を超えたので調べられなかった",
        Status::Unsupported => "uso800 が未対応のため調べられなかった",
        _ => "調べられなかった",
    }
}

/// テストの結果の表示。
fn test_ja(t: &TestResult) -> String {
    let expect = match t.expect {
        Expectation::Sat => "is sat",
        Expectation::Unsat => "is unsat",
        Expectation::Theorem => "is theorem",
    };
    let verdict = match t.passed {
        Some(true) => "合格",
        Some(false) => "不合格",
        None => "調べられなかった",
    };
    format!("test `{}` {expect}（{}）: {verdict}", t.name, t.scope)
}

struct Writer<'a> {
    g: Gen<'a>,
    s: String,
    stats: Stats,
    temporal: bool,
    /// 時相の反例・例のうち、書き出せなかったものがあるか。
    skipped_temporal: bool,
    sha: String,
    include_results: bool,
    /// 名前空間 `<S>` の中に足す定義。
    props: String,
    /// 名前空間 `<S>.thm` の中の定理。
    thms: String,
    /// 末尾の L2（反例の定義と `example`）。
    cexs: String,
    /// 反例の名前の重複を避けるための使用済みの名前。
    cex_names: Vec<String>,
    warnings: Vec<Diagnostic>,
    diags: Vec<Diagnostic>,
}

impl Writer<'_> {
    fn cex_name(&mut self, raw: &str) -> String {
        let base = format!("cex_{raw}");
        let mut n = 1;
        let mut name = base.clone();
        while self.cex_names.contains(&name) {
            n += 1;
            name = format!("{base}_{n}");
        }
        self.cex_names.push(name.clone());
        quote(&name)
    }

    /// 反例・例の定義と `example` を書く。書き出せなければ `false`。
    fn write_cex(
        &mut self,
        raw: &str,
        doc: &str,
        solved: &uso800_core::run::Solved,
        statement: impl Fn(&str) -> String,
    ) -> bool {
        if self.temporal
            && self.g.past_spec
            && let Some(why) = self.g.past_cex_why
        {
            {
                self.warnings.push(Diagnostic::warning(
                    codes::PAST_CEX_NOT_EXPORTED,
                    Span::new(0, 0),
                    format!("`{raw}` の反例・例を Lean に書き出しません（過去の演算子を使う仕様で、{why}ため、周期性の補題を組めません）。仕様と定理の文は書き出しています"),
                    format!("the counterexample/example of `{raw}` is not exported (in a spec with past operators, the periodicity lemmas cannot be assembled: temporal operators are used inside a definition, or in a form other than logical connectives, quantifiers and `let`); the spec and theorem statements are still written"),
                ));
                self.cexs.push_str(&format!(
                    "/-! uso800: `{raw}` の反例・例は、過去の演算子を使う仕様で、{why}ため Lean では再検査しません（E0612）。 -/\n\n"
                ));
                return true;
            }
        }
        let name = self.cex_name(raw);
        let def = if self.temporal {
            // 時相: ラッソのトレースを `Nat → …` の周期的な値にして書く（有限の道・
            // 集合を引数に取る操作のある仕様は書けない）
            solved
                .trace
                .as_deref()
                .and_then(|t| trace_def(&self.g, &self.s, &name, doc, t))
        } else {
            let map = AtomMap::new(&solved.instance, self.g.str_spec && !self.g.lits.is_empty());
            instance_def(&self.g, &self.s, &name, doc, &solved.instance, &map)
        };
        let Some(def) = def else {
            self.skipped_temporal |= self.temporal;
            return false;
        };
        self.cexs.push_str(&def);
        // 2 項以上の関係を引数に取る操作（`Uso800.subsetFns2`・`subsetFns3`。Round 25）は、列挙が大きく
        // `decide` の再帰が深くなるので、再帰の深さの上限を上げる（意味は変わらない）
        let deep = if self.g.has_rel_action_params() || self.g.has_wide_hoist() {
            "set_option maxRecDepth 100000 in\n"
        } else {
            ""
        };
        self.cexs.push_str(&format!(
            "\n{deep}/-- Lean のカーネルでも検査する（`decide`）。 -/\nexample : {} := by\n  decide\n\n",
            statement(&name)
        ));
        self.stats.examples += 1;
        true
    }

    fn theorem(&mut self, name: &str, doc: &str, statement: &str, ctx: &Option<String>) {
        let (hyps, doc) = match ctx {
            Some(c) => (
                format!("(h : m.facts) (hs : m.{c})"),
                format!(
                    "{doc}
コマンドの文脈の仮定 `hs`: この検査から届く文字列リテラル・整数の原子の有無（`{c}`。uso800 はコマンドごとに決める）。"
                ),
            ),
            None => ("(h : m.facts)".to_string(), doc.to_string()),
        };
        self.theorem_with(name, &doc, &hyps, statement, "sorry", true);
    }

    /// 定理を書く。`hyps` は `m` のあとの仮定、`proof` は証明（`sorry` は利用者が埋める部分）。
    /// 整数の仕様は、幅 `N` も引数にして「すべての幅（1 以上）で成り立つ」を主張する。
    fn theorem_with(
        &mut self,
        name: &str,
        doc: &str,
        hyps: &str,
        statement: &str,
        proof: &str,
        count: bool,
    ) {
        let (params, extra) = if self.g.int_spec {
            (
                format!(
                    "{{α : Type}} [DecidableEq α] (N : Nat) (hN : 1 ≤ N) (m : {} α N) {hyps}",
                    self.s
                ),
                "\n整数の仕様: これは「すべてのビット幅 `N`（1 以上）で成り立つ」という主張。uso800 の事前検査は、上に書いた幅だけを調べた有界の結果。",
            )
        } else {
            (
                format!("{{α : Type}} [DecidableEq α] (m : {} α) {hyps}", self.s),
                "",
            )
        };
        let proof = proof.replace('\n', "\n  ");
        self.thms.push_str(&format!(
            "/-- {doc}{extra} -/\ntheorem {name} {params} :\n    {statement} := by\n  {proof}\n\n"
        ));
        if count {
            self.stats.theorems += 1;
        }
    }

    /// `always P`（`P` はいまの状態だけを見る式）の表明: 帰納法の骨組み（`X_init`・`X_step` は `sorry`、
    /// 本体 `X` はその 2 つから帰納法で閉じる）。書いたら `true`。
    fn write_inductive_skeleton(
        &mut self,
        k: usize,
        name: &str,
        lines: &[String],
        vac: &str,
        neg: &Option<String>,
    ) -> bool {
        let m = self.g.model;
        let a = &m.asserts[k];
        let TExprKind::Always(inner) = &a.body.kind else {
            return false;
        };
        // 過去の演算子を使う仕様は、`facts` の `always` の中身が窓（`Uso800.AtNow`）の上の式なので、`(shift m j).stateInv` を
        // 取り出す骨組みの証明が書けない。普通の `sorry` の定理にする（Round 20）
        if !self.temporal
            || self.g.past_spec
            || !m.is_current_state_only(inner)
            || self.g.ctx_per_goal()
        {
            return false;
        }
        let base = name.trim_matches(['«', '»']).to_string();
        let inv = self.g.take_name(&format!("{base}_inv"));
        let init_n = self.g.take_name(&format!("{base}_init"));
        let step_n = self.g.take_name(&format!("{base}_step"));
        // 整数の仕様で桁あふれ・0 での除算がありうる表明は、`P` の偽の側（定義されていて偽）が成り立たない、を
        // 不変条件にする（`P` は真か未定義。表明 `X` は `¬ m.X_neg`）
        let idoc = if neg.is_some() {
            format!(
                "表明 `{}` の `always` の中身 `P` の「偽の側が成り立たない」（`P` は真か、桁あふれ・0 での除算で未定義。整数の仕様）",
                a.name
            )
        } else {
            format!(
                "表明 `{}` の `always` の中身 `P`（いまの状態だけを見る式）",
                a.name
            )
        };
        match self
            .g
            .emit_state_prop(&self.s, &inv, inner, &idoc, neg.is_some())
        {
            Ok(t) => self.props.push_str(&t),
            Err(d) => {
                self.diags.push(*d);
                return true;
            }
        }
        let has_init = m.facts.iter().any(|f| f.kind == FactKind::Init);
        let ind_note = if !lines.iter().any(|l| l.contains("check inductive")) {
            "\n`check inductive` は書かれていません（帰納的かどうかは未検査）。".to_string()
        } else if lines.iter().any(|l| l.contains("帰納的でない（step")) {
            "\n注意: `check inductive` が step の CTI を見つけました。表明は到達できる状態では成り立っていても、このままでは帰納法で閉じません。`P` を強めた不変条件が要るかもしれません（`always` の中に `and` で補助の条件を足して、もう一度 `check inductive` する）。".to_string()
        } else if lines.iter().any(|l| l.contains("帰納的でない（base")) {
            "\n注意: `check inductive` が base の CTI を見つけました。init と不変条件を満たす状態で `P` が破れるので、表明そのものが偽の可能性が高いです。".to_string()
        } else {
            String::new()
        };
        let results = self.results_note(lines);
        let sha = self.sha.clone();
        let shifted = "(Uso800.Shift.shift m 1)";
        // 補題 1: 初期状態で P
        let (hi_hyp, hi_use) = if has_init {
            ("(hi : m.init) ", "hi ")
        } else {
            ("", "")
        };
        self.theorem_with(
            &init_n,
            &format!(
                "帰納法の骨組み（base）: 初期状態で `P`。構造の制約・`init`・いまの状態の制約から `{inv}` を示す。\nこの補題は利用者が証明する（`sorry`）。`{}` 本体の証明はこの補題と `{}` から自動で閉じる。{ind_note}{vac}\n{results}\n`.uso` の sha256: {sha}",
                name, step_n
            ),
            &format!("(hs : m.staticFacts) {hi_hyp}(hv : m.stateInv)"),
            &format!("m.{inv}"),
            "sorry",
            false,
        );
        // 補題 2: 1 回の遷移で P が保たれる
        self.theorem_with(
            &step_n,
            "帰納法の骨組み（step）: 任意の状態 `m` で、制約（前後の両方の状態）・`P`・1 回の遷移から、次の状態でも `P`。\nstutter も含む。この補題は利用者が証明する（`sorry`）。`P` が帰納的でないとき（`check inductive` が step の CTI を返したとき）は、`P` を強めた不変条件が要るかもしれない。",
            &format!(
                "(hs : m.staticFacts) (hv : m.stateInv) (hv' : ({shifted}).stateInv) (hp : m.{inv}) (hst : m.step)"
            ),
            &format!("({shifted}).{inv}"),
            "sorry",
            false,
        );
        // 本体: 2 つの補題から帰納法で閉じる（sorry なし）
        // 公平性の仮定（`fairness`）が `facts` の最後にあるときは、使わずに捨てる
        let hf = if self.g.fair_export() { ", _hf" } else { "" };
        let destruct = if has_init {
            format!("obtain ⟨hs, hi, hall{hf}⟩ := h")
        } else {
            format!("obtain ⟨hs, hall{hf}⟩ := h")
        };
        let na = if self.g.int_spec { " N hN" } else { "" };
        let finish = if neg.is_some() {
            "intro hneg\nobtain ⟨j, hj⟩ := hneg\nexact key j hj"
        } else {
            "exact key"
        };
        let proof = format!(
            "{destruct}\nhave hall' : ∀ j : Nat, (Uso800.Shift.shift m j).stateInv ∧ (Uso800.Shift.shift m j).step := hall\nhave key : ∀ j : Nat, (Uso800.Shift.shift m j).{inv} := by\n  intro j\n  induction j with\n  | zero =>\n    have h0 := (hall' 0).1\n    rw [Uso800.Shift.shift_zero] at h0 ⊢\n    exact {init_n}{na} m hs {hi_use}h0\n  | succ j ih =>\n    have h1 := (hall' (j + 1)).1\n    rw [← Uso800.Shift.shift_shift m j 1] at h1 ⊢\n    exact {step_n}{na} (Uso800.Shift.shift m j) hs (hall' j).1 h1 ih (hall' j).2\n{finish}"
        );
        let doc = format!(
            "表明 `{}`（`always P`）。帰納法の骨組み: 証明は `{init_n}`（初期状態で `P`）と `{step_n}`（1 回の遷移で `P` が保たれる）の 2 つの補題から帰納法で閉じてあり、`sorry` はこの 2 つだけ。{ind_note}\n{}{vac}\n`.uso` の sha256: {sha}",
            a.name,
            self.results_note(lines)
        );
        self.theorem_with(
            name,
            &doc,
            "(h : m.facts)",
            &holds_text(name, neg),
            &proof,
            true,
        );
        true
    }

    fn note_vacuous(&mut self, what: &str, vacuous: bool, span: Span) -> &'static str {
        if vacuous {
            self.warnings.push(Diagnostic::warning(
                codes::VACUOUS_FACTS,
                span,
                format!("{what} は、前提だけで矛盾していて空振りです（E0331）。定理の前提 `m.facts` が矛盾しているかもしれません"),
                format!("{what} is vacuous: the premises alone are contradictory (E0331); the hypothesis `m.facts` may be inconsistent"),
            ));
            "\n注意: 前提だけで矛盾していて空振りです（E0331）。"
        } else {
            ""
        }
    }

    fn results_note(&self, lines: &[String]) -> String {
        if !self.include_results {
            return "uso800 の事前検査の結果は含めていません（`--no-results`）。".to_string();
        }
        if lines.is_empty() {
            return "uso800 の `check` はありません（未検査）。".to_string();
        }
        let mut s = String::from("uso800 の事前検査（有界。スコープの外は調べていません）:");
        for l in lines {
            s.push_str(&format!("\n- {l}"));
        }
        s
    }

    fn write_assert(&mut self, k: usize, results: &Results) {
        let m = self.g.model;
        let a = &m.asserts[k];
        let name = self.g.nm.asserts[k].clone();
        let doc = format!("表明 `{}`", a.name);
        let neg = match self.g.emit_prop_item(&self.s, &name, &a.body, &doc) {
            Ok(t) => {
                self.props.push_str(&t.text);
                t.neg
            }
            Err(d) => {
                self.diags.push(*d);
                return;
            }
        };
        let cmds: Vec<&CmdResult> = results
            .commands
            .iter()
            .filter(|c| c.assert == Some(AssertId(k as u32)))
            .collect();
        let lines: Vec<String> = cmds
            .iter()
            .copied()
            .chain(
                results
                    .commands
                    .iter()
                    .filter(|c| c.inductive_of == Some(AssertId(k as u32))),
            )
            .map(|c| format!("`{}` for {}: {}", c.label, c.scope, cmd_status_ja(c)))
            .collect();
        let ctx = self.g.goal_ctx(&[&a.body], None);
        let violated: Vec<&&CmdResult> = cmds
            .iter()
            .filter(|c| c.status == Status::Violation)
            .collect();
        let mut vac = "";
        for c in &cmds {
            let v = self.note_vacuous(&format!("`{}`", c.label), c.vacuous, a.span);
            if !v.is_empty() {
                vac = v;
            }
        }
        if !violated.is_empty() {
            self.stats.refuted += 1;
            for c in violated {
                let Some(sv) = &c.solved else { continue };
                let doc = format!(
                    "uso800: `{}` for {} が見つけた反例（有界の検査）。`m.facts` を満たし、表明 `{}` を満たさない。",
                    c.label, c.scope, a.name
                );
                let wrote = self.write_cex(&a.name, &doc, sv, |n| {
                    format!("{} ∧ {}", facts_text(n, &ctx), refuted_text(n, &name, &neg))
                });
                if !wrote {
                    self.warnings.push(Diagnostic::warning(
                        codes::TEMPORAL_CEX_NOT_EXPORTED,
                        a.span,
                        format!("表明 `{}` の反例を Lean に書き出せません（有限の道、または集合を引数に取る操作があるため）。定理にはしません", a.name),
                        format!("the counterexample of assert `{}` is not exported (a finite path, or an action with a set parameter); no theorem is written", a.name),
                    ));
                    self.cexs.push_str(&format!(
                        "/-! uso800: 表明 `{}` には反例があります（`{}`）。有限の道、または集合を引数に取る操作があるので、Lean では再検査しません。定理にはしません。 -/\n\n",
                        a.name, c.label
                    ));
                }
            }
            return;
        }
        if self.write_inductive_skeleton(k, &name, &lines, vac, &neg) {
            return;
        }
        let doc = format!(
            "表明 `{}`。\n{}{vac}\n`.uso` の sha256: {}",
            a.name,
            self.results_note(&lines),
            self.sha
        );
        self.theorem(&name, &doc, &holds_text(&name, &neg), &ctx);
    }

    fn write_test(&mut self, k: usize, results: &Results) {
        let m = self.g.model;
        let t = &m.tests[k];
        let name = self.g.nm.tests[k].clone();
        let doc = format!("test `{}` の本体", t.name);
        let tneg = match self.g.emit_prop_item(&self.s, &name, &t.body, &doc) {
            Ok(x) => {
                self.props.push_str(&x.text);
                x.neg
            }
            Err(d) => {
                self.diags.push(*d);
                return;
            }
        };
        let res = results.tests.iter().find(|r| r.index == k);
        let line: Vec<String> = res.map(|r| vec![test_ja(r)]).unwrap_or_default();
        let vac = res.map_or("", |r| {
            self.note_vacuous(&format!("test `{}`", t.name), r.vacuous, t.span)
        });
        let lines: Vec<String> = if self.include_results {
            line
        } else {
            Vec::new()
        };
        let ctx = self.g.goal_ctx(&[&t.body], None);
        let failed = res.is_some_and(|r| r.passed == Some(false));
        let theorem_like = matches!(t.expect, Expectation::Theorem | Expectation::Unsat);
        if failed {
            self.stats.refuted += 1;
            if let Some(sv) = res.and_then(|r| r.solved.as_ref()) {
                let neg = t.expect == Expectation::Theorem;
                let doc = format!(
                    "uso800: test `{}` が見つけた{}（有界の検査）。",
                    t.name,
                    if neg { "反例" } else { "インスタンス" }
                );
                let wrote = self.write_cex(&t.name, &doc, sv, |n| {
                    if neg {
                        format!(
                            "{} ∧ {}",
                            facts_text(n, &ctx),
                            refuted_text(n, &name, &tneg)
                        )
                    } else {
                        format!("{} ∧ {n}.{name}", facts_text(n, &ctx))
                    }
                });
                if !wrote {
                    self.cexs.push_str(&format!(
                        "/-! uso800: test `{}` は不合格です。時相の反例を Lean で再検査できない仕様です。定理にはしません。 -/\n\n",
                        t.name
                    ));
                }
            }
            return;
        }
        if theorem_like {
            let stmt = if t.expect == Expectation::Theorem {
                holds_text(&name, &tneg)
            } else {
                format!("¬ m.{name}")
            };
            let doc = format!(
                "test `{}`（{}）。\n{}{vac}\n`.uso` の sha256: {}",
                t.name,
                if t.expect == Expectation::Theorem {
                    "is theorem"
                } else {
                    "is unsat"
                },
                self.results_note(&lines),
                self.sha
            );
            self.theorem(&name, &doc, &stmt, &ctx);
        } else if let Some(sv) = res.and_then(|r| r.solved.as_ref()) {
            // is sat: 例を書き出す
            let doc = format!(
                "uso800: test `{}`（is sat）が見つけた例（有界の検査）。",
                t.name
            );
            self.write_cex(&t.name, &doc, sv, |n| {
                format!("{} ∧ {n}.{name}", facts_text(n, &ctx))
            });
        }
    }

    fn write_blocks(&mut self, results: &Results) {
        let m = self.g.model;
        for (i, c) in m.commands.iter().enumerate() {
            let res = results.commands.iter().find(|r| r.index == i);
            match &c.kind {
                CommandKind::Check(CheckTarget::Block(b)) => {
                    let name = self.g.take_name(&format!("check_{i}"));
                    let doc = format!("`check {{ … }}`（コマンド {i}）の本体");
                    let bneg = match self.g.emit_prop_item(&self.s, &name, b, &doc) {
                        Ok(t) => {
                            self.props.push_str(&t.text);
                            t.neg
                        }
                        Err(d) => {
                            self.diags.push(*d);
                            continue;
                        }
                    };
                    let ctx = self.g.goal_ctx(&[b], None);
                    let line: Vec<String> = res
                        .map(|r| {
                            vec![format!(
                                "`{}` for {}: {}",
                                r.label,
                                r.scope,
                                status_ja(r.status, true)
                            )]
                        })
                        .unwrap_or_default();
                    let vac = res.map_or("", |r| {
                        self.note_vacuous(&format!("`{}`", r.label), r.vacuous, c.span)
                    });
                    if res.is_some_and(|r| r.status == Status::Violation) {
                        self.stats.refuted += 1;
                        if let Some(sv) = res.and_then(|r| r.solved.as_ref()) {
                            let doc = format!(
                                "uso800: `check {{ … }}`（コマンド {i}）が見つけた反例（有界の検査）。"
                            );
                            self.write_cex(&name, &doc, sv, |n| {
                                format!(
                                    "{} ∧ {}",
                                    facts_text(n, &ctx),
                                    refuted_text(n, &name, &bneg)
                                )
                            });
                        }
                        continue;
                    }
                    let doc = format!(
                        "`check {{ … }}`（コマンド {i}）。\n{}{vac}\n`.uso` の sha256: {}",
                        self.results_note(&line),
                        self.sha
                    );
                    self.theorem(&name, &doc, &holds_text(&name, &bneg), &ctx);
                }
                CommandKind::Run { name, pred, body } => {
                    let Some(r) = res else { continue };
                    let Some(sv) = &r.solved else { continue };
                    let doc = format!(
                        "uso800: `{}` for {} が見つけた例（有界の検査）。",
                        r.label, r.scope
                    );
                    if let Some(p) = pred {
                        let pname = self.g.nm.preds[p.index()].clone();
                        let map =
                            AtomMap::new(&sv.instance, self.g.str_spec && !self.g.lits.is_empty());
                        let Some(args) = param_terms(&self.g, *p, &sv.params, &sv.instance, &map)
                        else {
                            continue;
                        };
                        let call = args.iter().map(|a| format!(" {a}")).collect::<String>();
                        let ctx = self.g.goal_ctx(&[], Some(*p));
                        self.write_cex(&r.label.replace(' ', "_"), &doc, sv, |n| {
                            format!("{} ∧ {n}.{pname}{call}", facts_text(n, &ctx))
                        });
                    } else if let Some(b) = body {
                        let raw = name.clone().unwrap_or_else(|| format!("run_{i}"));
                        let dn = self.g.take_name(&raw);
                        let ddoc = format!("`{}`（コマンド {i}）の本体", r.label);
                        match self.g.emit_prop_item(&self.s, &dn, b, &ddoc) {
                            Ok(t) => self.props.push_str(&t.text),
                            Err(d) => {
                                self.diags.push(*d);
                                continue;
                            }
                        }
                        let ctx = self.g.goal_ctx(&[b], None);
                        self.write_cex(&raw, &doc, sv, |n| {
                            format!("{} ∧ {n}.{dn}", facts_text(n, &ctx))
                        });
                    }
                }
                CommandKind::Check(_) => {}
            }
        }
    }
}

/// 設計の詳細化（`refines`。Round 29）を使う仕様なら、書き出せない診断（E0603）を返す。
/// 詳細化は、型検査の前に `fun`・`pred`・`assert` に書き下ろされる（名前の接頭辞 `refine/`）ので、それを目印にする。
fn refines_diagnostic(model: &Model) -> Option<Diagnostic> {
    let prefix = uso800_core::refine::PREFIX;
    let (span, _) = model
        .asserts
        .iter()
        .find(|a| a.name.starts_with(prefix))
        .map(|a| (a.span, ()))
        .or_else(|| {
            model
                .funs
                .iter()
                .find(|f| f.name.starts_with(prefix))
                .map(|f| (f.span, ()))
        })?;
    Some(Diagnostic::error(
        codes::UNSUPPORTED_EXPR,
        span,
        "設計の詳細化（`refines`）を使う仕様は、Lean に書き出せません（詳細化の責務は、操作の発生を使う式に書き下ろされるため。対象外です）".to_string(),
        "a spec that uses a design refinement (`refines`) cannot be exported to Lean (its obligations are expressed with action occurrences; not supported)".to_string(),
    ))
}

/// 操作の発生（`a[args]`）を使う仕様なら、書き出せない診断（E0615）を返す。意味がずれた書き出しを黙って出さないための断り。
fn occurs_diagnostic(model: &Model) -> Option<Diagnostic> {
    let mut found: Option<(Span, String)> = None;
    let mut look = |e: &TExpr| {
        e.walk(&mut |n| {
            if let TExprKind::Occurs { action, .. } = &n.kind
                && found.is_none()
            {
                found = Some((n.span, model.actions[action.index()].name.clone()));
            }
        });
    };
    for p in &model.preds {
        look(&p.body);
    }
    for f in &model.funs {
        look(&f.body);
    }
    for f in &model.facts {
        look(&f.body);
    }
    for a in &model.asserts {
        look(&a.body);
    }
    for t in &model.tests {
        look(&t.body);
    }
    for x in &model.examples {
        look(&x.body);
    }
    for c in &model.commands {
        match &c.kind {
            CommandKind::Check(CheckTarget::Block(b)) => look(b),
            CommandKind::Run { body: Some(b), .. } => look(b),
            _ => {}
        }
    }
    let (span, name) = found?;
    Some(Diagnostic::error(
        codes::OCCURS_NOT_EXPORTED,
        span,
        format!(
            "操作の発生 `{name}[...]` を使う仕様は、Lean に書き出せません（遷移を読む式の書き出しは未対応です）。発生を、操作の本体とフレームを展開した式に書き換えれば書き出せます"
        ),
        format!(
            "a spec that uses the action occurrence `{name}[...]` cannot be exported to Lean yet; expand the occurrence into the action's body and frame to export it"
        ),
    ))
}

/// 仕様を Lean のモジュールとして書き出す。
pub fn export(
    model: &Model,
    file: &str,
    source: &str,
    opts: &Options,
) -> Result<Export, Vec<Diagnostic>> {
    if let Some(d) = refines_diagnostic(model) {
        return Err(vec![d]);
    }
    if let Some(d) = occurs_diagnostic(model) {
        return Err(vec![d]);
    }
    let results = if opts.include_results {
        run_all(model, file, source)
    } else {
        Results::default()
    };
    // 連言を分けた大きな仕様は、`Decidable` の instance を `noncomputable` にして書き直す（時間の大半がコンパイルのため。
    // bugs.md の B24）。検査結果は 1 回目のものを使い回す
    match export_with(model, file, source, opts, &results, false) {
        Ok(e) if e.text.contains("__part") => {
            export_with(model, file, source, opts, &results, true)
        }
        r => r,
    }
}

fn export_with(
    model: &Model,
    file: &str,
    source: &str,
    opts: &Options,
    results: &Results,
    all_nc: bool,
) -> Result<Export, Vec<Diagnostic>> {
    let s = struct_name_of(&opts.module);
    let sha = sha256_hex(source);
    let mut g = Gen::new(model);
    g.all_nc = all_nc;
    let temporal = g.spec_temporal();
    let mut w = Writer {
        g,
        s: s.clone(),
        stats: Stats::default(),
        temporal,
        skipped_temporal: false,
        sha: sha.clone(),
        include_results: opts.include_results,
        props: String::new(),
        thms: String::new(),
        cexs: String::new(),
        cex_names: Vec::new(),
        warnings: Vec::new(),
        diags: Vec::new(),
    };
    let mut diags: Vec<Diagnostic> = Vec::new();
    let emitted = w.g.emit(&s, &mut diags);
    w.diags.extend(diags);
    for k in 0..model.asserts.len() {
        w.write_assert(k, results);
    }
    for k in 0..model.tests.len() {
        w.write_test(k, results);
    }
    w.write_blocks(results);
    if !w.diags.is_empty() {
        return Err(w.diags);
    }

    let mut out = String::new();
    out.push_str("import Uso800.Rel\n");
    if w.g.int_spec {
        out.push_str("import Uso800.Int\n");
    }
    if emitted.spec_temporal {
        out.push_str("import Uso800.Lasso\n");
    }
    if w.g.past_spec {
        out.push_str("import Uso800.Past\n");
    }
    out.push('\n');
    out.push_str(&format!(
        "/-!\n# {module}\n\n`uso800 lean` が `{file}` から書き出した Lean 4 のコードです。**直接編集しないでください**（正本は `.uso`）。\n\n- 元のファイル: `{file}`\n- `.uso` の sha256: `{sha}`\n- 意味: docs/spec/lean4.md（原子の型 `α` と有限の宇宙 `m.univ`。量化子はすべて `m.univ` で縛る）\n- 定理は `sorry` つきの文だけです。uso800 の事前検査は有界で、無界の証明ではありません\n",
        module = comment_safe(&opts.module),
        file = comment_safe(file),
    ));
    if opts.include_results {
        out.push_str("\n## uso800 の事前検査（有界）\n\n");
        let mut any = false;
        for c in &results.commands {
            any = true;
            out.push_str(&format!(
                "- `{}` for {}: {}{}\n",
                c.label,
                if c.scope.is_empty() {
                    "（スコープなし）"
                } else {
                    &c.scope
                },
                cmd_status_ja(c),
                if c.vacuous {
                    "（前提だけで矛盾: 空振り）"
                } else {
                    ""
                }
            ));
        }
        for t in &results.tests {
            any = true;
            out.push_str(&format!("- {}\n", test_ja(t)));
        }
        if !any {
            out.push_str("- （コマンドなし）\n");
        }
    } else {
        out.push_str("\n検査結果は含めていません（`--no-results`）。\n");
    }
    out.push_str("-/\n\nopen Uso800\n\n");
    out.push_str(
        "set_option linter.unusedVariables false\nset_option synthInstance.maxSize 65536\nset_option maxRecDepth 65536\n\n",
    );
    out.push_str(&emitted.structure);
    out.push_str(&format!("\nnamespace {s}\n\n"));
    // 整数と原子が混ざる列（`univ`・`iden`・`Sig + Int`。Round 14）を使うときだけ、宇宙の全体 `allM` を定義する
    if w.g.int_spec && (emitted.body.contains("m.allM") || w.props.contains("m.allM")) {
        let ints = if w.g.int_ctx {
            "(if m.ints then (allBV N).map Sum.inr else [])"
        } else {
            "(allBV N).map Sum.inr"
        };
        out.push_str(&format!(
            "/-- 宇宙の全体（整数の原子が宇宙に入る仕様）: 原子（`m.univ`）と、整数のすべての値（`BitVec N`）。\n`univ`・`iden`・`Sig + Int` のように整数と原子が混ざる列は、この上で量化する（型は `α ⊕ BitVec N`）。 -/\ndef allM {{α : Type}} {{N : Nat}} [DecidableEq α] (m : {s} α N) : List (α ⊕ BitVec N) :=\n  m.univ.map Sum.inl ++ {ints}\n\n"
        ));
    }
    out.push_str(&emitted.body);
    out.push_str(&w.props);
    out.push_str(&format!("end {s}\n\n"));
    if !w.thms.is_empty() {
        out.push_str(&format!("namespace {s}.thm\n\n"));
        out.push_str(&w.thms);
        out.push_str(&format!("end {s}.thm\n\n"));
    }
    if !w.cexs.is_empty() {
        out.push_str(&w.cexs);
    }
    if w.skipped_temporal {
        out.push_str(
            "/-! 時相の仕様で、書き出せなかった反例・例があります（有限の道・集合を引数に取る操作など）。上の注記を見てください。 -/\n",
        );
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    Ok(Export {
        text: out,
        module: opts.module.clone(),
        struct_name: s,
        warnings: w.warnings,
        stats: w.stats,
    })
}
