//! Temp paths shared between the tests of one file (GG-2). The tests of one binary run in parallel in one process, so a
//! path built only from `std::process::id()` is the same path for all of them, and two tests writing it race and fail
//! at random. A plain text scan, kept narrow so it does not flag correct code: it reads `format!` calls (outside
//! comments and string literals) whose literal has exactly one placeholder, the process id, and flags one when a
//! helper without parameters builds it (every caller gets the same path) or two tests build it in the same statement.
//! A helper that takes a name, or tests that join different file names, pass.

/// The `format!` literals in `text` that build a path from the process id alone and that more than one test reaches,
/// in order of first use. Empty when the file has fewer than two `#[test]` functions.
pub fn shared_temp_paths(text: &str) -> Vec<String> {
    let code = mask(text);
    if code.lines().filter(|l| l.trim() == "#[test]").count() < 2 {
        return Vec::new();
    }
    // (literal, statement, enclosing function, whether that function is a test, whether it takes parameters).
    let mut uses: Vec<(String, String, String, bool, bool)> = Vec::new();
    for (at, _) in code.match_indices("process::id()") {
        let Some(start) = code[..at].rfind("format!(") else {
            continue;
        };
        if code[start..at].contains(';') {
            continue;
        }
        let Some(open) = code[start..at].find('"').map(|o| start + o) else {
            continue;
        };
        let Some(close) = code[open + 1..at].find('"').map(|c| open + 1 + c) else {
            continue;
        };
        let literal = &text[open + 1..close];
        if literal.replace("{{", "").matches('{').count() != 1 {
            continue;
        }
        let from = code[..start].rfind([';', '{', '}']).map_or(0, |s| s + 1);
        let to = code[at..].find(';').map_or(code.len(), |e| at + e);
        let statement: String = text[from..to]
            .replace("std::process::id()", "process::id()")
            .split_whitespace()
            .collect::<String>()
            .replace(",)", ")");
        let (name, test, params) = enclosing_fn(&code[..at]);
        uses.push((literal.to_string(), statement, name, test, params));
    }
    let mut found: Vec<String> = Vec::new();
    for (literal, statement, _, _, _) in &uses {
        let bare_helper = uses.iter().any(|u| &u.0 == literal && !u.3 && !u.4);
        let mut tests: Vec<&str> = uses
            .iter()
            .filter(|u| &u.1 == statement && u.3)
            .map(|u| u.2.as_str())
            .collect();
        tests.sort_unstable();
        tests.dedup();
        if (bare_helper || tests.len() > 1) && !found.contains(literal) {
            found.push(literal.clone());
        }
    }
    found
}

/// The red_green failure for a shared temp path in `path`.
pub fn shared_temp_path_detail(path: &str, literal: &str) -> String {
    format!(
        "{path}: more than one test shares the temp path \"{literal}\", built only from std::process::id(); the tests \
         of one binary run in parallel in one process, so they race on it. Build each path from a per-call counter \
         (an AtomicU32) or the test's name as well (docs/PROCESS.md 6.1j)"
    )
}

/// `text` with every comment and the contents of every string and char literal replaced by spaces, byte for byte, so
/// offsets match `text`. String quotes stay, so a literal's bounds can be found in the result.
pub(crate) fn mask(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = b.to_vec();
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        for c in &mut out[from..to.min(b.len())] {
            if *c != b'\n' {
                *c = b' ';
            }
        }
    };
    let ident = |i: usize| i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
    let mut i = 0;
    while i < b.len() {
        let rest = &b[i..];
        if rest.starts_with(b"//") {
            let end = rest
                .iter()
                .position(|&c| c == b'\n')
                .map_or(b.len(), |e| i + e);
            blank(&mut out, i, end);
            i = end;
        } else if rest.starts_with(b"/*") {
            let (mut depth, mut j) = (1, i + 2);
            while j < b.len() && depth > 0 {
                match (b[j], b.get(j + 1)) {
                    (b'/', Some(b'*')) => (depth, j) = (depth + 1, j + 2),
                    (b'*', Some(b'/')) => (depth, j) = (depth - 1, j + 2),
                    _ => j += 1,
                }
            }
            blank(&mut out, i, j);
            i = j;
        } else if b[i] == b'r' && !ident(i) && matches!(b.get(i + 1), Some(b'"' | b'#')) {
            let hashes = rest[1..].iter().take_while(|&&c| c == b'#').count();
            if rest.get(1 + hashes) != Some(&b'"') {
                i += 1;
                continue;
            }
            let body = i + 2 + hashes;
            let mut closing = vec![b'"'];
            closing.extend(std::iter::repeat_n(b'#', hashes));
            let end = b[body..]
                .windows(closing.len())
                .position(|w| w == closing.as_slice())
                .map_or(b.len(), |e| body + e);
            blank(&mut out, body, end);
            i = end + closing.len();
        } else if b[i] == b'"' {
            let mut j = i + 1;
            while j < b.len() && b[j] != b'"' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            blank(&mut out, i + 1, j);
            i = j + 1;
        } else if b[i] == b'\'' {
            // A char literal ('x', '\n', '"'); anything else is a lifetime or a label.
            let len = text[i + 1..].chars().next().map_or(0, char::len_utf8);
            let end = match b.get(i + 1) {
                Some(b'\\') => b[i + 2..]
                    .iter()
                    .position(|&c| c == b'\'')
                    .map(|e| i + 2 + e),
                _ if b.get(i + 1 + len) == Some(&b'\'') => Some(i + 1 + len),
                _ => None,
            };
            if let Some(end) = end {
                blank(&mut out, i + 1, end);
                i = end + 1;
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// The last `fn` declared in `before`: its name, whether a `#[test]` sits among the attribute lines right above it,
/// and whether it takes parameters.
fn enclosing_fn(before: &str) -> (String, bool, bool) {
    let mut pos = before.len();
    while let Some(at) = before[..pos].rfind("fn ") {
        pos = at;
        let boundary = before[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        if !boundary {
            continue;
        }
        let after = before[at + 3..].trim_start();
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let params = after[name.len()..]
            .trim_start()
            .strip_prefix('(')
            .is_some_and(|p| !p.trim_start().starts_with(')'));
        let line_start = before[..at].rfind('\n').map_or(0, |n| n + 1);
        let test = before[..line_start]
            .lines()
            .rev()
            .take_while(|l| l.trim().is_empty() || l.trim().starts_with("#["))
            .any(|l| l.trim() == "#[test]");
        return (name, test, params);
    }
    (String::new(), false, false)
}
