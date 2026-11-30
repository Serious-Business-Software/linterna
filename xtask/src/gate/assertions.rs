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
    scan_token(b, i).map(|(end, _)| end)
}

/// `skip_token`, and whether the token was closed before the end of the input.
fn scan_token(b: &[u8], i: usize) -> Option<(usize, bool)> {
    let n = b.len();
    let at_boundary = i == 0 || !is_word(b[i - 1]);
    if b[i..].starts_with(b"//") {
        let end = b[i..].iter().position(|&c| c == b'\n').map_or(n, |p| i + p);
        return Some((end, true));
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
        return Some((j, level == 0));
    }
    let prefix = if b[i..].starts_with(b"br") || b[i..].starts_with(b"cr") {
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
            return Some(end.map_or((n, false), |j| (j + close.len(), true)));
        }
    }
    let q = i + usize::from(b[i] == b'b' || b[i] == b'c');
    match b.get(q) {
        Some(b'"') => {
            let mut j = q + 1;
            while j < n && b[j] != b'"' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            Some(((j + 1).min(n), j < n))
        }
        Some(b'\'') => {
            let mut j = q + 1;
            if b.get(j) == Some(&b'\\') {
                // An escape is always a char literal: `\u{hex digits and _}`, `\x` and two digits, or one character.
                j += match b.get(j + 1) {
                    Some(b'u') if b.get(j + 2) == Some(&b'{') => {
                        let hex = b[j + 3..]
                            .iter()
                            .take_while(|c| c.is_ascii_hexdigit() || **c == b'_');
                        let k = j + 3 + hex.count();
                        if b.get(k) == Some(&b'}') {
                            k + 1 - j
                        } else {
                            k - j
                        }
                    }
                    Some(b'x') => 4,
                    _ => 2,
                };
                let closed = b.get(j) == Some(&b'\'');
                return Some(((j + usize::from(closed)).min(n), closed));
            } else if let Some(&c) = b.get(j).filter(|&&c| c != b'\'' && c != b'\n') {
                j += match c {
                    0xF0.. => 4,
                    0xE0.. => 3,
                    0xC0.. => 2,
                    _ => 1,
                };
            }
            // Not closed right after one character: a lifetime or label, skipped as a single quote.
            let end = if b.get(j) == Some(&b'\'') {
                j + 1
            } else {
                q + 1
            };
            Some((end, true))
        }
        _ => None,
    }
}

/// The code with comments turned into a space and every literal into `""`. Fails closed: an unterminated literal or
/// comment, or a string glued to a word or `#` that no known prefix (`b`, `r`, `br`, `c`, `cr`) explains, is an error.
pub(crate) fn code_strict(src: &str) -> Result<String, String> {
    strip(src, Keep::Nothing)
}

/// `code_strict`, but every literal (raw, byte and char literals too) becomes `"<hex of its bytes>"`: its content
/// still counts (a changed literal changes the text) yet can never read as code or unbalance a bracket.
pub(crate) fn code_with_literals(src: &str) -> Result<String, String> {
    strip(src, Keep::Hex)
}

/// `code_strict`, but plain `"..."` string literals are kept verbatim (raw, byte and char literals still become `""`).
pub(crate) fn code_with_strings(src: &str) -> Result<String, String> {
    strip(src, Keep::Plain)
}

/// What `strip` does with literals.
enum Keep {
    Nothing,
    Plain,
    Hex,
}

fn strip(src: &str, keep: Keep) -> Result<String, String> {
    let (b, mut i, mut out) = (src.as_bytes(), 0, Vec::new());
    while i < b.len() {
        let Some((next, closed)) = scan_token(b, i) else {
            out.push(b[i]);
            i += 1;
            continue;
        };
        let comment = b[i..].starts_with(b"//") || b[i..].starts_with(b"/*");
        let string = b[i..next].iter().find(|c| b"\"'".contains(c)) == Some(&b'"');
        let glued = i > 0 && (is_word(b[i - 1]) || b[i - 1] == b'#');
        if !closed || (!comment && string && glued) {
            let what = if closed {
                "unknown literal prefix"
            } else {
                "unterminated literal or comment"
            };
            return Err(format!("{what} at byte {i}"));
        }
        match (comment, &keep) {
            (true, _) => out.push(b' '),
            (_, Keep::Hex) => {
                let digits: String = b[i..next].iter().map(|c| format!("{c:02x}")).collect();
                out.extend(format!("\"{digits}\"").bytes());
            }
            (_, Keep::Plain) if b[i] == b'"' => out.extend(&b[i..next]),
            _ => out.extend(b"\"\""),
        }
        i = next;
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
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
