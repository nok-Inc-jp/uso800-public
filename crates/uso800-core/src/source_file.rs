//! 仕様のソースファイル（`.uso`）の読み込み。大きさの上限つき（Round 24）。
//!
//! `/dev/zero` のようにメタデータの大きさが 0 のファイルもあるので、大きさを先に調べるのではなく、
//! 上限 + 1 バイトまでしか読まない（`take`）。ログ（trace の JSON・ITF）は対象外（それぞれ別の上限か、なし）。

use std::io::Read;

/// ソースファイルの大きさの上限（バイト）。16 MiB。
pub const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;

/// 上限の表示用（「16 MB」）。
pub const MAX_SOURCE_LABEL: &str = "16 MB";

pub enum SourceReadError {
    /// 上限を超えた。
    TooLarge,
    /// 読めなかった（理由つき）。
    Io(std::io::Error),
}

/// `r` から最大 `limit` バイトまで読む。それを超えて続くなら `TooLarge`。
pub fn read_bounded<R: Read>(r: R, limit: usize) -> Result<Vec<u8>, SourceReadError> {
    let mut buf = Vec::new();
    r.take(limit as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(SourceReadError::Io)?;
    if buf.len() > limit {
        return Err(SourceReadError::TooLarge);
    }
    Ok(buf)
}

/// ファイルを上限つきで読み、UTF-8 として（不正なバイトは置き換えて）文字列にする。
pub fn read_source_file(path: impl AsRef<std::path::Path>) -> Result<String, SourceReadError> {
    let f = std::fs::File::open(path).map_err(SourceReadError::Io)?;
    let bytes = read_bounded(f, MAX_SOURCE_BYTES)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// ソースのテキスト（`source` で直接渡されたもの）が上限内か。
pub fn text_within_limit(text: &str) -> bool {
    text.len() <= MAX_SOURCE_BYTES
}

/// 上限超過のときのメッセージ（日本語・英語）。`what` は「ファイル x.uso」など。
pub fn too_large_message(what: &str) -> (String, String) {
    (
        format!("{what} が大きすぎます（上限 {MAX_SOURCE_LABEL}）"),
        format!("{what} is too large (limit {MAX_SOURCE_LABEL})"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_limit_is_read() {
        let v = read_bounded(&b"abc"[..], 3).ok().unwrap();
        assert_eq!(v, b"abc");
    }

    #[test]
    fn one_over_is_rejected() {
        assert!(matches!(
            read_bounded(&b"abcd"[..], 3),
            Err(SourceReadError::TooLarge)
        ));
    }

    #[test]
    fn endless_reader_is_rejected_without_reading_all() {
        assert!(matches!(
            read_bounded(std::io::repeat(0), 1000),
            Err(SourceReadError::TooLarge)
        ));
    }

    #[test]
    fn io_error_is_reported() {
        assert!(matches!(
            read_source_file("/nonexistent/x.uso"),
            Err(SourceReadError::Io(_))
        ));
    }
}
