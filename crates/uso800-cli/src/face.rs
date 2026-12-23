//! 遊び心ありの表示に付ける顔（名前の `00` を目、`u` を舌に見立てたもの。docs/spec/mcp-cli.md の 1.1.1）。
//!
//! 顔を出すのは遊び心ありの表示だけ。`--plain`・JSON・MCP には出さない。
//! 色と「探しています」は、画面（端末）に直接出すときだけ付ける。パイプやファイルに渡す文字は、顔のほかは変えない。
use std::io::{IsTerminal, Write};

/// 探しているとき。
pub(crate) const LOOKING: &str = "0u0";
/// 嘘（反例・行き止まり・実装のずれ）を見つけた。
pub(crate) const FOUND: &str = "0o0";
/// 調べた範囲では見つからなかった。範囲の外は分からないので、片目は開けたまま。
pub(crate) const NOT_FOUND: &str = "-u0";
/// どの長さのトレースでも見つからない（無界の検査）。
pub(crate) const NEVER: &str = "-u-";
/// 空振り（前提が成り立たないので、何も確かめていない）。
pub(crate) const VACUOUS: &str = "-_-";

const RED: &str = "\x1b[1;31m";
const RESET: &str = "\x1b[0m";
/// カーソルのある行を消して、行の頭に戻る。
const CLEAR_LINE: &str = "\r\x1b[2K";

/// 制御の文字を使ってよい端末か（`TERM=dumb` は使えない）。
fn capable(is_terminal: bool) -> bool {
    is_terminal && std::env::var_os("TERM").is_none_or(|t| t != "dumb")
}

/// 遊び心ありの結果を標準出力に出す。端末なら、嘘を見つけた行の見出しを赤くする
/// （`NO_COLOR` が空でない値なら色を付けない）。
pub(crate) fn print(text: &str) {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    if capable(std::io::stdout().is_terminal()) && !no_color {
        print!("{}", paint(text));
    } else {
        print!("{text}");
    }
}

/// 顔 `0o0` で始まる行の、`はっけん！` までを赤くする。
fn paint(text: &str) -> String {
    const MARK: &str = "はっけん！";
    text.split_inclusive('\n')
        .map(|line| match line.find(MARK) {
            Some(at) if line.starts_with(FOUND) => {
                let (head, rest) = line.split_at(at + MARK.len());
                format!("{RED}{head}{RESET}{rest}")
            }
            _ => line.to_string(),
        })
        .collect()
}

/// 「探しています」の行。端末の標準エラー出力にだけ出し、値が捨てられるときに消す。
pub(crate) struct Looking(bool);

impl Looking {
    /// `quiet`（`--plain`・`--json`）なら何も出さない。
    pub(crate) fn start(quiet: bool) -> Self {
        let on = !quiet && capable(std::io::stderr().is_terminal());
        if on {
            let mut err = std::io::stderr();
            // 進み具合の表示なので、書けなくても検査は続ける
            let _ = write!(err, "{LOOKING} 探しています…");
            let _ = err.flush();
        }
        Looking(on)
    }
}

impl Drop for Looking {
    fn drop(&mut self) {
        if self.0 {
            let mut err = std::io::stderr();
            let _ = write!(err, "{CLEAR_LINE}");
            let _ = err.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paints_only_the_found_headline() {
        let s = paint(
            "# check A\n0o0 嘘はっけん！ A は守られていません\n  0o0 はっけん！\n-u0 嘘は見つかりませんでした\n",
        );
        assert_eq!(
            s,
            "# check A\n\x1b[1;31m0o0 嘘はっけん！\x1b[0m A は守られていません\n  0o0 はっけん！\n-u0 嘘は見つかりませんでした\n"
        );
    }

    #[test]
    fn paint_keeps_the_text() {
        let s = "0o0 実装の嘘はっけん！ 状態 0 → 1\n\n0o0 行き止まりはっけん！";
        assert_eq!(paint(s).replace(RED, "").replace(RESET, ""), s);
    }
}
