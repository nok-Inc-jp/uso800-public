//! バイト位置の範囲（`Span`）と、行・桁への変換（`LineIndex`）。

/// ソース中のバイト範囲 `start..end`（`end` は含まない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Span {
        Span { start, end }
    }

    /// `self` の先頭から `other` の末尾までの範囲。
    pub fn to(self, other: Span) -> Span {
        Span {
            start: self.start,
            end: other.end.max(self.start),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }
}

/// 行・桁に直した範囲。行と桁は 1 始まりで、桁は **文字数**（バイトではない）。
/// `end_line` / `end_col` は範囲の **最後の文字** を指す（両端を含む）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineCol {
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

/// ソース全体を持ち、バイト位置と行・桁を相互に変換する。
#[derive(Clone, Debug)]
pub struct LineIndex {
    source: String,
    line_starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(source: &str) -> LineIndex {
        let mut line_starts = vec![0];
        for (i, b) in source.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        LineIndex {
            source: source.to_string(),
            line_starts,
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// 文字境界に丸めた位置。
    fn clamp(&self, mut offset: usize) -> usize {
        offset = offset.min(self.source.len());
        while !self.source.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    /// バイト位置を（行, 桁）にする。どちらも 1 始まり。
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let offset = self.clamp(offset);
        let line = self.line_starts.partition_point(|&s| s <= offset);
        let start = self.line_starts[line - 1];
        let col = self.source[start..offset].chars().count() + 1;
        (line, col)
    }

    /// 範囲を行・桁にする（終端は最後の文字を含む）。空の範囲は始点と同じ。
    pub fn resolve(&self, span: Span) -> LineCol {
        let (line, col) = self.position(span.start);
        let end = self.clamp(span.end);
        let start = self.clamp(span.start);
        if end > start {
            let last = self.source[..end]
                .char_indices()
                .next_back()
                .map_or(start, |(i, _)| i);
            let (end_line, end_col) = self.position(last);
            LineCol {
                line,
                col,
                end_line,
                end_col,
            }
        } else {
            LineCol {
                line,
                col,
                end_line: line,
                end_col: col,
            }
        }
    }

    /// 行（1 始まり）の本文。改行は含まない。
    pub fn line_text(&self, line: usize) -> &str {
        if line == 0 || line > self.line_starts.len() {
            return "";
        }
        let start = self.line_starts[line - 1];
        let end = self
            .line_starts
            .get(line)
            .copied()
            .unwrap_or(self.source.len());
        self.source[start..end].trim_end_matches(['\n', '\r'])
    }
}
