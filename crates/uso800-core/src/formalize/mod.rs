//! 形式化の手助け（Round F。docs/spec/formalize.md）。
//!
//! - `compare` … 式の候補どうしで答えが分かれる例を探す（「解釈の分かれ目」）
//! - `draft` … 要件の表から、仕様の下書き（宣言の骨組み）を作る
//! - `import` … DB のスキーマ（SQL）・JSON Schema・OpenAPI から、sig とフィールドの下書きを作る
//!
//! あいまいで解釈が分かれる語の検出は `requirements`（`req check` の E1012）にある。
//! CLI の `uso800 formalize` と MCP の `formalize_*` が、ここの同じ関数を呼ぶ。

pub mod compare;
pub mod draft;
pub mod import;

use serde::Serialize;

/// 形式化の道具が見つけた問題 1 件（E1201〜E1211）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FormalizeIssue {
    pub code: String,
    /// `error` か `warning`（注意）。
    pub severity: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// 入力の行（1 から。分からないときは 0）。
    pub line: usize,
    pub message: String,
    pub message_en: String,
}

impl FormalizeIssue {
    pub(crate) fn new(
        code: &str,
        subject: Option<&str>,
        line: usize,
        ja: impl Into<String>,
        en: impl Into<String>,
    ) -> FormalizeIssue {
        // E1201〜E1204・E1210・E1212 は誤り（結果が出ない）、ほかは注意
        let n: u32 = code[1..].parse().unwrap_or(0);
        FormalizeIssue {
            code: code.to_string(),
            severity: if (1201..=1204).contains(&n) || n == 1210 || n == 1212 {
                "error"
            } else {
                "warning"
            }
            .to_string(),
            subject: subject.map(String::from),
            line,
            message: ja.into(),
            message_en: en.into(),
        }
    }

    pub fn is_error(&self) -> bool {
        self.severity == "error"
    }
}

/// 識別子に使える形にする（英数字と `_`。先頭が数字なら `_` を足す）。`upper` なら先頭を大文字の CamelCase に。
pub(crate) fn ident(raw: &str, upper: bool) -> String {
    let mut out = String::new();
    let mut cap = upper;
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            if cap {
                out.push(c.to_ascii_uppercase());
                cap = false;
            } else {
                out.push(c);
            }
        } else if upper {
            cap = true;
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_').to_string();
    let out = if out.is_empty() { "X".to_string() } else { out };
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("_{out}")
    } else if uso800_syntax::token::Kw::from_word(&out).is_some()
        || RESERVED.contains(&out.as_str())
    {
        format!("{out}_")
    } else {
        out
    }
}

/// 予約語の一覧（`Kw`）のほかに、識別子にしないほうがよい語（文脈で予約されるもの）。
const RESERVED: [&str; 14] = [
    "this", "fair", "strong", "any", "open", "module", "private", "inst", "minimize", "maximize",
    "is", "sat", "unsat", "atoms",
];
