//! The rows of a transcript, read once. Most bytes of a transcript are copies of requests and tool output nobody asks
//! for again; the first bytes of a row tell which.

use std::io::{BufRead, BufReader, Read};

pub const READ_AT_ONCE: usize = 256 * 1024;
const MAX_ROW: usize = 3_000_000;
const SIDE_HEAD: usize = 256;
const SIDE: &[u8] = b"\"isSidechain\":true";
/// Rows Claude Code writes for itself: copies of its requests and of files.
const OWN: [&[u8]; 4] = [
    b"{\"type\":\"api-request-blob\"",
    b"{\"type\":\"api-request-shape\"",
    b"{\"type\":\"data-flow-records\"",
    b"{\"type\":\"file-history-snapshot\"",
];

pub fn own_row(raw: &[u8]) -> bool {
    OWN.iter().any(|start| raw.starts_with(start))
}

/// A row of a helper, as far as its first fields say so.
pub fn side_row(raw: &[u8]) -> bool {
    raw[..raw.len().min(SIDE_HEAD)].windows(SIDE.len()).any(|part| part == SIDE)
}

/// Every row that is not Claude Code's own and not huge, without its line end.
pub fn raw_rows(file: impl Read, mut take: impl FnMut(&[u8])) {
    let (mut file, mut raw) = (BufReader::with_capacity(READ_AT_ONCE, file), Vec::new());
    while file.read_until(b'\n', &mut raw).is_ok_and(|n| n > 0) {
        if raw.len() <= MAX_ROW && !own_row(&raw) {
            let end = raw.iter().rposition(|b| !matches!(b, b'\r' | b'\n')).map_or(0, |at| at + 1);
            take(&raw[..end]);
        }
        raw.clear();
    }
}

pub fn rows(file: impl Read, mut take: impl FnMut(&str)) {
    raw_rows(file, |raw| {
        if let Ok(row) = std::str::from_utf8(raw) {
            take(row);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_huge_rows_and_broken_text_are_left_out_and_the_rest_keeps_its_order() {
        let mut text = b"{\"type\":\"user\",\"n\":1}\r\n{\"type\":\"api-request-blob\",\"message\":\"x\"}\n".to_vec();
        text.extend_from_slice(b"{\"n\":\"\xff\"}\n");
        text.extend_from_slice(&vec![b'a'; MAX_ROW + 1]);
        text.extend_from_slice(b"\n\n{\"type\":\"file-history-snapshot\"}\n{\"type\":\"assistant\",\"n\":2}");
        let mut seen = Vec::new();
        rows(text.as_slice(), |row| seen.push(row.to_string()));
        assert_eq!(seen, ["{\"type\":\"user\",\"n\":1}", "", "{\"type\":\"assistant\",\"n\":2}"]);
    }

    #[test]
    fn a_helper_shows_in_the_first_fields_only() {
        assert!(side_row(br#"{"parentUuid":null,"isSidechain":true,"type":"user"}"#));
        assert!(!side_row(br#"{"parentUuid":null,"isSidechain":false,"type":"user"}"#));
        let late = format!(r#"{{"type":"user","text":"{}","isSidechain":true}}"#, "x".repeat(SIDE_HEAD));
        assert!(!side_row(late.as_bytes()));
        assert!(!side_row(b""));
    }
}
