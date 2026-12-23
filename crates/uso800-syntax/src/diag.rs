//! 診断（エラー・警告）。JSON の形は docs/spec/counterexample-json.md の 3 章。

use crate::span::{LineIndex, Span};
use serde::Serialize;

/// 診断コード。**暫定**（ユーザーの確認待ち）。番号を変えるときはここだけ直す。
pub mod codes {
    /// 予期しない文字（ASCII 以外を含む。置き換えられるものは fix 付き）。
    pub const UNEXPECTED_CHAR: &str = "E0101";
    /// 文字列が閉じていない。
    pub const UNTERMINATED_STRING: &str = "E0102";
    /// ブロックコメントが閉じていない。
    pub const UNTERMINATED_COMMENT: &str = "E0103";
    /// 整数リテラルが大きすぎる（i64 を超える）。
    pub const INT_TOO_LARGE: &str = "E0104";
    /// バッククォートの後ろに名前がない。
    pub const BAD_BACKTICK: &str = "E0105";
    /// 予期しないトークン（`expected` と `found` を持つ）。
    pub const UNEXPECTED_TOKEN: &str = "E0201";
    /// 矢印の多重度（`A one -> lone B`）を宣言以外で使った。
    pub const ARROW_MULT_OUTSIDE_DECL: &str = "E0202";
    /// 警告: `and` と `or` を括弧なしで混ぜている。
    pub const MIXED_AND_OR: &str = "E0203";
    /// 警告: sig / enum の名前が大文字で始まっていない。
    pub const NAME_NOT_CAPITALIZED: &str = "E0204";
    /// 予約語を名前に使った。
    pub const RESERVED_WORD_AS_NAME: &str = "E0205";
    /// 型検査: 真偽値・整数・関係の取り違え（例: `some (a and b)`、`not A`）。
    pub const SORT_MISMATCH: &str = "E0301";
    /// 型検査: `x.f` の左辺が 1 項ではない（`x >> f` を提案する）。
    pub const DOT_LHS_NOT_UNARY: &str = "E0302";
    /// 型検査: 知らない名前（近い名前があれば「もしかして」の修正案つき）。
    pub const UNKNOWN_NAME: &str = "E0303";
    /// 型検査: 項数が合わない（`+ & - ++ in = !=`、結合、`~ ^ *`、`<:` `:>`、量化子の範囲など）。
    pub const ARITY_MISMATCH: &str = "E0304";
    /// 型検査: 呼び出しの引数の数が合わない。
    pub const ARG_COUNT: &str = "E0305";
    /// 型検査: 名前の重複（sig・enum の値・述語・関数・マクロ・表明・同じ sig のフィールド・引数）。
    pub const DUPLICATE_NAME: &str = "E0306";
    /// 型検査: `x.f` の `f` がフィールドではない、またはその型にそのフィールドがない。
    pub const NOT_A_FIELD: &str = "E0307";
    /// 型検査: 述語・関数・マクロの再帰（直接でも間接でも）。
    pub const RECURSION: &str = "E0308";
    /// 警告: 述語・関数の名前が、どれかの sig のフィールドの名前と同じ（`x.f` の読み違いのもと。Forge の警告に合わせた。2026-12-01）。
    pub const CALLABLE_FIELD_CLASH: &str = "E0318";
    /// 警告: 知らない `option`（名前または値）。
    pub const UNKNOWN_OPTION: &str = "E0309";
    /// 型検査: スコープの指定が宣言と食い違う（`one sig` や enum の数、重複した指定など）。
    pub const BAD_SCOPE: &str = "E0310";
    /// 型検査: 継承が不正（循環、enum を継承、自分自身を継承）。
    pub const BAD_HIERARCHY: &str = "E0311";
    /// 型検査: 裸のフィールド名が複数の sig にあり、どれか決められない（`x.f` なら型で決まる）。
    pub const AMBIGUOUS_FIELD: &str = "E0312";
    /// 型検査: `var` でないフィールドに `'` を付けた。
    pub const PRIME_NON_VAR: &str = "E0313";
    /// 型検査: `example` の値が atom の式（`` `A0 ``、`+`、`->`、`none`）ではない。
    pub const BAD_EXAMPLE_VALUE: &str = "E0314";
    /// 型検査: 述語・関数・マクロでないものを `name[...]` と呼んだ。
    pub const NOT_CALLABLE: &str = "E0315";
    /// 型検査: `example` の代入どうしが矛盾している（atom が別の階層の sig に入る、フィールドの列の型に合わない、
    /// enum への代入、同じ名前を 2 回代入）。帯の中の番号は案。
    pub const EXAMPLE_MISMATCH: &str = "E0316";
    /// 型検査: `example` の atom の所属する sig が決められない、または本体の atom が代入にない。帯の中の番号は案。
    pub const EXAMPLE_ATOM_UNDECIDED: &str = "E0317";
    /// 型検査: `inst` の書き方の誤り（同じ sig・フィールドへの `=`・`in`・`ni` の重複、`one sig`・enum への境界）。
    /// 帯の中の番号は案（Round 26）。
    pub const INST_DECL: &str = "E0360";
    /// 型検査: `inst` がコマンドのスコープの数と食い違う（`exactly` が合わない、名指した原子より小さいなど）。案（Round 26）。
    pub const INST_SCOPE: &str = "E0361";
    /// 型検査: `inst` の中の矛盾（重ならない sig に同じ原子、下界が上界の外など）。案（Round 26）。
    pub const INST_CONFLICT: &str = "E0362";
    /// 型検査: `inst` で固定できない関係（`var` な sig、持ち主・型に `var` を含むフィールド、列のフィールド）。案（Round 26）。
    pub const INST_UNSUPPORTED_TARGET: &str = "E0363";
    /// 型検査: `inst` と組み合わせられないコマンド（`check inductive`・`unbounded steps`）。案（Round 26）。
    pub const INST_COMMAND: &str = "E0364";
    /// 型検査: `minimize`・`maximize` を付けられないコマンド（`check deadlock`・`check inductive`・`unbounded steps`）。
    /// 帯の中の番号は案（Round 26）。
    pub const OBJ_COMMAND: &str = "E0365";
    /// 型検査: 目的の式が整数でも集合でもない（真偽値など）。案（Round 26）。
    pub const OBJ_SORT: &str = "E0366";
    /// 型検査: 目的の式に時相の演算子・`'` がある（目的は状態 0 の値で測る）。案（Round 26）。
    pub const OBJ_TEMPORAL: &str = "E0367";
    /// 警告: 目的の値が（桁あふれ・0 での除算で）どの解でも定まらないため、最小化しなかった。案（Round 26）。
    pub const OBJ_UNDEFINED: &str = "E0368";
    /// 断り: 最小化と組み合わせられない指定（`--certify`、ほかの方式）。案（Round 26）。
    pub const OBJ_COMBINATION: &str = "E0369";
    /// 参照の仕様に対するテスト: テストが使う名前（述語・関数・sig・フィールド・inst など）が参照の仕様にない。
    /// そのテストは参照の側で実行できない（`unresolved`）。帯の中の番号は案（Round 26）。
    pub const AGAINST_NAME_MISSING: &str = "E0370";
    /// 参照の仕様に対するテスト: 名前はあるが、参照の仕様の宣言とテストの使い方が合わない（型・引数の数・スコープなど）。案（Round 26）。
    pub const AGAINST_TYPE_MISMATCH: &str = "E0371";
    /// 参照の仕様に対するテスト: 参照の仕様自身に構文・型のエラーがある（参照を読めない）。案（Round 26）。
    pub const AGAINST_REFERENCE_ERROR: &str = "E0372";
    /// 警告: 仕様にテスト・example が 1 つもない（参照と比べるものがない）。案（Round 26）。
    pub const AGAINST_NO_TESTS: &str = "E0373";
    /// 警告: 参照の仕様で合格するテストが 1 つもない（変異を殺せるテストがない）。案（Round 26）。
    pub const AGAINST_NO_BASELINE: &str = "E0374";
    /// 警告: 参照の仕様から作れる（型検査を通る）変異がない。案（Round 26）。
    pub const AGAINST_NO_MUTANTS: &str = "E0375";
    /// 参照の仕様に対するテスト: `--mutants` の個数が上限を超えている（使い方の誤り）。案（Round 26）。
    pub const AGAINST_MUTANT_LIMIT: &str = "E0376";
    /// 断り: `--cover`・`--weight` に、仕様にない操作の名前（または操作のない仕様、重みの値の誤り）を渡した。案（Round 31）。
    pub const COVER_UNKNOWN: &str = "E0380";
    /// 警告: `--cover` で指定した操作を含むケース（トレース）を、このスコープ・長さ・個数で作れなかった。案（Round 31）。
    pub const COVER_UNMET: &str = "E0381";
    /// 警告: `inst` つきのコマンド・テストを Lean に書き出さなかった（Round 26。Lean の書き出しの帯 E06xx）。
    pub const INST_NOT_EXPORTED: &str = "E0614";
    /// 警告: 整数を使うコマンド。ビット幅と範囲、オーバーフロー（桁あふれ）の扱いを知らせる。
    pub const INT_OVERFLOW_NOTE: &str = "E0330";
    /// 警告: スコープの上限の数だと `#X` が整数の幅の最大値を超え、桁あふれして式が真でも偽でもなくなりうる
    /// （`#X >= 3` などが黙って成り立たなくなる）。直し方は `N bits` で幅を上げること（Round 37）。
    pub const CARD_OVERFLOW: &str = "E0332";
    /// 警告: 「反例なし」の `check` が、桁あふれするインスタンスを数えなかったために反例を見落としているかもしれない
    /// （桁あふれを巻き戻す意味にすると反例が出る）。直し方は `N bits` で幅を上げること（Round 44。bugs.md の O5）。
    pub const ARITH_OVERFLOW_HIDES: &str = "E0333";
    /// 警告: 前提（invariant など）だけで矛盾していて、`check`（`run`・`test`）が空振りになっている。
    /// 帯の中の番号は案（Round 8）。
    pub const VACUOUS_CHECK: &str = "E0331";
    /// 警告: `test suite for P` の中のテストの本体に述語 P が出てこない（Forge の考え方。Round 19）。
    pub const SUITE_PRED_UNUSED: &str = "E0350";
    /// 警告: どの `run`・`check`・テスト・事実からも使われていない述語（Round 19）。
    pub const PRED_UNUSED: &str = "E0351";
    /// 警告: 性質の関係のテスト（`assert P is … Q`）で、P（または Q）だけでも成り立つ解がなく、空振りになっている（Round 19）。
    pub const RELATION_VACUOUS: &str = "E0352";
    /// 警告: `check` の表明 `P implies Q` の前提 `P` が、同じスコープでは一度も成り立たない。`implies` が常に真になり、
    /// `check` は何も調べていない（Round 31）。
    pub const VACUOUS_ANTECEDENT: &str = "E0353";
    /// 警告: `check` の表明 `P implies Q` の前提 `P` は、前提に出てくる sig が空のときだけ成り立つ（その sig に原子があると偽）。
    /// E0353 と同じく、原子がある実行では `check` は何も調べていない（Round 33）。
    pub const VACUOUS_ANTECEDENT_EMPTY: &str = "E0354";
    /// 警告: `check deadlock` の行き止まりが、sig が空（原子が 0 個。スコープは 1 以上）のインスタンスだった（Round 42）。
    pub const DEADLOCK_EMPTY_SIG: &str = "E0355";
    /// 警告: `all disj a: A, b: A | …` のように、`disj` が変数 1 つだけの宣言に付いている（効かない。Round 31）。
    pub const DISJ_SINGLE: &str = "E0319";
    /// 警告: `&`・`in`・`not in`・`=`・`!=` の両辺の型が、どれかの列で交わらない（`c & (A + B)` で `c` が Cell・`A`・`B` が別の
    /// enum の値のとき、式はいつも空）。判定は変えない。空振りの安心になる誤りを見逃さないための注意（Round 71。B55）。
    pub const DISJOINT_TYPES: &str = "E0320";
    /// 型検査: 列（`seq`）の使い方の誤り（書ける場所でない、演算の引数の形が合わない）。帯の中の番号は案（Round 16）。
    pub const SEQ_USE: &str = "E0340";
    /// 型検査: `N seq` の N が、整数のビット幅で表せる添字の数を超えている。帯の中の番号は案（Round 16）。
    pub const SEQ_SCOPE: &str = "E0341";
    /// まだ対応していない機能（`sig X in Y`、`set` などの高階の量化）。
    pub const NOT_SUPPORTED_YET: &str = "E0390";
    /// 型検査: `check inductive` の表明が `always P`（P は `'` も時相演算子も含まない）の形でない。
    /// 帯の中の番号は案（Round 12）。
    pub const NOT_INDUCTIVE_FORM: &str = "E0420";
    /// 型検査: 過去の演算子（`before` `once` `historically` `since` `triggered`）の入れ子が深すぎる（3 まで）。
    /// ラッソを `(深さ + 1) × steps` に展開するので、深さに上限を置く。帯の中の番号は案（Round 16）。
    pub const PAST_TOO_DEEP: &str = "E0421";
    /// 型検査: `fair action` にできない操作（本体に時相・過去の演算子がある、引数が `one` でないのに引数の組ごと）。
    /// 帯の中の番号は案（Round 17）。
    pub const FAIR_ACTION: &str = "E0422";
    /// 警告: 公平性の仮定が効かないコマンド（`unbounded steps` は安全性だけなので公平性を使わない）。案（Round 17）。
    pub const FAIRNESS_IGNORED: &str = "E0423";
    /// 警告: 引数の組ごとの公平性で、整数の引数の組が多い（組ごとに公平性の条件が付き、検査が重くなる）。案（Round 64）。
    pub const FAIR_MANY_TUPLES: &str = "E0424";
    /// 型検査: 操作の発生 `a[args]`（遷移を読む式）が、操作の本体（呼んだ述語・関数の中も）に書かれている。
    /// 帯の中の番号は案（Round 26）。
    pub const OCCURS_IN_ACTION: &str = "E0430";
    /// 設計の詳細化（`refines`）: 宣言の誤り（抽象の仕様を読めない・`refines` が 2 つある・別名がぶつかる、など）。案（Round 29）。
    pub const REFINES_DECL: &str = "E0440";
    /// 設計の詳細化: `map` の誤り（対象のフィールドがない・重複・抽象の `var` フィールドに `map` がない）。案（Round 29）。
    pub const REFINES_MAP: &str = "E0441";
    /// 設計の詳細化: 具象の操作の対応の誤り（`simulates`・`stutters` の抜け・抽象の操作がない・引数の数）。案（Round 29）。
    pub const REFINES_ACTION: &str = "E0442";
    /// 設計の詳細化: `check refinement` と組み合わせられない指定（`unbounded steps`・`minimize`・`check inductive`）。案（Round 29）。
    pub const REFINES_COMMAND: &str = "E0443";
    /// 設計の詳細化: まだ扱えない形（抽象の `var sig`・矢印型の `var` フィールド・不変条件の操作の発生）。案（Round 29）。
    pub const REFINES_UNSUPPORTED: &str = "E0444";
    /// 警告: 設計の詳細化で、どの具象の操作にも `simulates` されていない抽象の操作がある。案（Round 29）。
    pub const REFINES_UNUSED_ACTION: &str = "E0445";
    /// 警告: 操作で `f'` が一部しか決まっていない（`f` の自動フレームが効かない）。
    pub const PARTIAL_FRAME: &str = "E0410";
    /// 警告: `--inst-from` の部分インスタンスとスコープが合わないコマンドには、部分インスタンスを付けなかった（Round 33）。
    pub const INST_FROM_SKIPPED: &str = "E0377";
    /// 警告: 操作で `x.f'` が条件の枝の一部にしか書かれておらず、ほかの枝では `f` の `x` の行が自由に変わる（Round 33）。
    pub const BRANCH_FRAME: &str = "E0411";
    /// `fact` は使えない（`init` か `invariant`）。
    pub const FACT_NOT_ALLOWED: &str = "E0501";
    /// モジュールのファイルが見つからない・読めない（Round 16。モジュールの帯は E08xx。E06xx は Lean の書き出し、E07xx はログ）。
    pub const MODULE_NOT_FOUND: &str = "E0801";
    /// `open` が循環している（A が B を、B が A を開く）。
    pub const MODULE_CYCLE: &str = "E0802";
    /// 別名がぶつかっている（同じ別名で別のモジュールを開いた）。
    pub const MODULE_NAME_CLASH: &str = "E0803";
    /// 別名の誤り（`x/f` の `x` という別名がない、モジュールに `f` がない）。
    pub const MODULE_BAD_NAME: &str = "E0804";
    /// `private` の宣言を、モジュールの外から参照した。
    pub const MODULE_PRIVATE: &str = "E0805";
    /// モジュールの引数の数・種類が合わない（引数は sig の名前）。
    pub const MODULE_ARGS: &str = "E0806";
    /// `module` の置き方が不正（先頭の 1 つだけ。パラメータつきの仕様はそのまま解けない）。
    pub const MODULE_MISPLACED: &str = "E0807";
    /// この環境ではそのモジュールを開けない（ブラウザではファイルを開けない）。
    pub const MODULE_UNAVAILABLE: &str = "E0808";
    /// 名前が複数の開いたモジュールにあり、どれか決められない。
    pub const MODULE_AMBIGUOUS: &str = "E0809";
    /// `open` のパスに `..`・絶対パス・`\\`・拡張子など書けない形がある（#21。帯の中の番号は案）。
    pub const MODULE_PATH: &str = "E0810";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// 機械的に当てられる修正。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub span: Span,
    pub replacement: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    /// 日本語のメッセージ。
    pub message: String,
    pub message_en: String,
    pub span: Span,
    pub expected: Option<String>,
    pub found: Option<String>,
    pub fix: Option<Fix>,
}

impl Diagnostic {
    pub fn new(
        code: &'static str,
        severity: Severity,
        span: Span,
        message: impl Into<String>,
        message_en: impl Into<String>,
    ) -> Diagnostic {
        Diagnostic {
            code,
            severity,
            message: message.into(),
            message_en: message_en.into(),
            span,
            expected: None,
            found: None,
            fix: None,
        }
    }

    pub fn error(
        code: &'static str,
        span: Span,
        message: impl Into<String>,
        message_en: impl Into<String>,
    ) -> Diagnostic {
        Diagnostic::new(code, Severity::Error, span, message, message_en)
    }

    pub fn warning(
        code: &'static str,
        span: Span,
        message: impl Into<String>,
        message_en: impl Into<String>,
    ) -> Diagnostic {
        Diagnostic::new(code, Severity::Warning, span, message, message_en)
    }

    pub fn with_expected(mut self, s: impl Into<String>) -> Diagnostic {
        self.expected = Some(s.into());
        self
    }

    pub fn with_found(mut self, s: impl Into<String>) -> Diagnostic {
        self.found = Some(s.into());
        self
    }

    pub fn with_fix(mut self, span: Span, replacement: &str, title: &str) -> Diagnostic {
        self.fix = Some(Fix {
            span,
            replacement: replacement.to_string(),
            title: title.to_string(),
        });
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// JSON 用の形にする。
    pub fn to_json(&self, index: &LineIndex, file: &str) -> DiagnosticJson {
        DiagnosticJson {
            code: self.code.to_string(),
            severity: self.severity,
            message: self.message.clone(),
            message_en: self.message_en.clone(),
            span: SpanJson::new(index, file, self.span),
            expected: self.expected.clone(),
            found: self.found.clone(),
            fix: self.fix.as_ref().map(|f| FixJson {
                span: SpanJson::new(index, file, f.span),
                replacement: f.replacement.clone(),
                title: f.title.clone(),
            }),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpanJson {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

impl SpanJson {
    pub fn new(index: &LineIndex, file: &str, span: Span) -> SpanJson {
        let r = index.resolve(span);
        SpanJson {
            file: file.to_string(),
            line: r.line,
            col: r.col,
            end_line: r.end_line,
            end_col: r.end_col,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FixJson {
    pub span: SpanJson,
    pub replacement: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticJson {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub message_en: String,
    pub span: SpanJson,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<FixJson>,
}
