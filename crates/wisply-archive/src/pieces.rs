use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

const BLOB_MIN: usize = 1024;
const CHUNK_MIN: usize = 8 << 10;
const CHUNK_MAX: usize = 64 << 10;
const CUT_MASK: u64 = 7;
const WORD_MAX: usize = 40;

pub(crate) enum Piece<'a> {
    Text(&'a [u8]),
    Packed(Vec<u8>),
}

fn in_base64(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'+' || b == b'/'
}

pub(crate) fn split(raw: &[u8]) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let (mut kept, mut at) = (0, 0);
    while at < raw.len() {
        if !in_base64(raw[at]) {
            at += 1;
            continue;
        }
        let start = at;
        while at < raw.len() && in_base64(raw[at]) {
            at += 1;
        }
        if at - start < BLOB_MIN {
            continue;
        }
        let mut end = at;
        while end < raw.len() && end - at < 2 && raw[end] == b'=' {
            end += 1;
        }
        if (end - start) % 4 != 0 {
            continue;
        }
        let Ok(bytes) = STANDARD.decode(&raw[start..end]) else { continue };
        if start > kept {
            out.push(Piece::Text(&raw[kept..start]));
        }
        out.push(Piece::Packed(bytes));
        kept = end;
        at = end;
    }
    if raw.len() > kept {
        out.push(Piece::Text(&raw[kept..]));
    }
    out
}

pub(crate) fn encode(bytes: &[u8], out: &mut Vec<u8>) {
    out.extend_from_slice(STANDARD.encode(bytes).as_bytes());
}

fn cuts_here(line: &[u8]) -> bool {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in line.iter().take(256) {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    (h ^ line.len() as u64) & CUT_MASK == 0
}

pub(crate) fn chunks(text: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let (mut start, mut end) = (0, 0);
    for line in text.split_inclusive(|b| *b == b'\n') {
        end += line.len();
        let size = end - start;
        if size >= CHUNK_MAX || (size >= CHUNK_MIN && cuts_here(line)) {
            out.push(&text[start..end]);
            start = end;
        }
    }
    if end > start {
        out.push(&text[start..end]);
    }
    out
}

pub(crate) fn indexed(word: &str) -> bool {
    let len = word.len();
    if !(2..=WORD_MAX).contains(&len) {
        return false;
    }
    let digit = word.bytes().any(|b| b.is_ascii_digit());
    !(digit && (len >= 20 || (len >= 8 && word.bytes().all(|b| b.is_ascii_hexdigit()))))
}

pub(crate) fn words(bytes: &[u8], mut take: impl FnMut(&str)) {
    let text = String::from_utf8_lossy(bytes);
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
            continue;
        }
        if c == '\\' && matches!(chars.peek(), Some('n' | 't' | 'r')) {
            chars.next();
        }
        if indexed(&word) {
            take(&word);
        }
        word.clear();
    }
    if indexed(&word) {
        take(&word);
    }
}
