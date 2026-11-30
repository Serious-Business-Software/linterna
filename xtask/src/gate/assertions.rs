use std::collections::BTreeSet;

pub(crate) const MACROS: [&str; 10] = [
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "prop_assert",
    "prop_assert_eq",
    "prop_assert_ne",
    "panic",
];

pub(crate) fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The index just past the comment, string, raw string, byte string or character literal that starts at `i`.
/// Returns `None` when no such token starts there. A lifetime or label (`'a`) is skipped as a single quote.
pub(crate) fn skip_token(b: &[u8], i: usize) -> Option<usize> {
    let n = b.len();
    let at_boundary = i == 0 || !is_word(b[i - 1]);
    if b[i..].starts_with(b"//") {
        return Some(b[i..].iter().position(|&c| c == b'\n').map_or(n, |p| i + p));
    }
    if b[i..].starts_with(b"/*") {
        let (mut level, mut j) = (1, i + 2);
        while j < n && level > 0 {
            match &b[j..] {
                s if s.starts_with(b"/*") => (level, j) = (level + 1, j + 2),
                s if s.starts_with(b"*/") => (level, j) = (level - 1, j + 2),
                _ => j += 1,
            }
        }
        return Some(j);
    }
    let prefix = if b[i..].starts_with(b"br") {
        2
    } else {
        usize::from(b[i] == b'r')
    };
    if prefix > 0 && at_boundary {
        let hashes = b[i + prefix..].iter().take_while(|&&c| c == b'#').count();
        if b.get(i + prefix + hashes) == Some(&b'"') {
            let close: Vec<u8> = std::iter::once(b'"')
                .chain(std::iter::repeat_n(b'#', hashes))
                .collect();
            let from = i + prefix + hashes + 1;
            let end = (from..n).find(|&j| b[j..].starts_with(&close));
            return Some(end.map_or(n, |j| j + close.len()));
        }
    }
    let q = i + usize::from(b[i] == b'b');
    match b.get(q) {
        Some(b'"') => {
            let mut j = q + 1;
            while j < n && b[j] != b'"' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            Some((j + 1).min(n))
        }
        Some(b'\'') => {
            let mut j = q + 1;
            if b.get(j) == Some(&b'\\') {
                // `\u{..}`, `\x..` or any single escaped character: up to the closing quote, on one line.
                j += 2;
                while j < n && b[j] != b'\'' && b[j] != b'\n' && j < q + 12 {
                    j += 1;
                }
            } else if let Some(&c) = b.get(j).filter(|&&c| c != b'\'' && c != b'\n') {
                j += match c {
                    0xF0.. => 4,
                    0xE0.. => 3,
                    0xC0.. => 2,
                    _ => 1,
                };
            }
            Some(if b.get(j) == Some(&b'\'') {
                j + 1
            } else {
                q + 1
            })
        }
        _ => None,
    }
}

/// 1-based line numbers inside an `assert!`, `assert_eq!`, `assert_ne!` (also `debug_` and `prop_` forms) or `panic!`
/// call, from the macro name to its closing bracket. An unclosed call protects the rest of the file.
pub fn assertion_lines(text: &str) -> BTreeSet<usize> {
    let b = text.as_bytes();
    let n = b.len();
    let newlines: Vec<usize> = (0..n).filter(|&i| b[i] == b'\n').collect();
    let line_of = |pos: usize| 1 + newlines.partition_point(|&p| p < pos);
    let mut lines = BTreeSet::new();
    let mut i = 0;
    while i < n {
        if let Some(next) = skip_token(b, i) {
            i = next;
        } else if is_word(b[i]) {
            let start = i;
            while i < n && is_word(b[i]) {
                i += 1;
            }
            let skip_space = |mut k: usize| {
                while b.get(k).is_some_and(u8::is_ascii_whitespace) {
                    k += 1;
                }
                k
            };
            let bang = skip_space(i);
            let open = skip_space(bang + 1);
            let is_call =
                b.get(bang) == Some(&b'!') && b.get(open).is_some_and(|c| b"([{".contains(c));
            if is_call && MACROS.contains(&&text[start..i]) {
                let (mut depth, mut j, mut closed) = (0, open, false);
                while j < n && !closed {
                    if let Some(next) = skip_token(b, j) {
                        j = next;
                        continue;
                    }
                    match b[j] {
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => {
                            depth -= 1;
                            closed = depth == 0;
                        }
                        _ => {}
                    }
                    j += usize::from(!closed);
                }
                let last = if closed {
                    line_of(j)
                } else {
                    newlines.len() + 1
                };
                lines.extend(line_of(start)..=last);
            }
        } else {
            i += 1;
        }
    }
    lines
}
