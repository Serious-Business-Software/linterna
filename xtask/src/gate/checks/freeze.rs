//! Frozen tests: every `fn` item that exists in a parent test file (tests and their helpers) must survive byte for
//! byte (ignoring only comments and whitespace outside strings) at the same nesting, and nothing may add ignore,
//! should_panic or cfg attributes, `macro_rules!`, a `use .. as` rename or a raw identifier.

use super::protected::ATTRIBUTES;
use crate::gate::assertions::{MACROS, is_word, skip_token};

/// The source without comments. Whitespace outside literals is dropped (or collapsed to one space), and literals
/// are kept or reduced to `""`.
fn normalize(src: &str, strings: bool, spaced: bool) -> (String, Vec<usize>) {
    let (b, mut i, mut out, mut fns) = (src.as_bytes(), 0, Vec::new(), Vec::new());
    while i < b.len() {
        match skip_token(b, i) {
            Some(next) => {
                let comment = b[i..].starts_with(b"//") || b[i..].starts_with(b"/*");
                match (comment, strings) {
                    (true, _) => {}
                    (_, true) => out.extend(&b[i..next]),
                    _ => out.extend(b"\"\""),
                }
                i = next;
            }
            None => {
                if b[i..].starts_with(b"fn") && (i == 0 || !is_word(b[i - 1])) {
                    let rest = b[i + 2..].trim_ascii_start();
                    let named =
                        rest.len() < b.len() - i - 2 && rest.first().is_some_and(|&c| is_word(c));
                    if named {
                        fns.push(out.len());
                    }
                }
                let space = b[i].is_ascii_whitespace();
                if !space || (spaced && out.last() != Some(&b' ')) {
                    out.push(if space { b' ' } else { b[i] });
                }
                i += 1;
            }
        }
    }
    (String::from_utf8_lossy(&out).into_owned(), fns)
}

/// Index just past the `}` that closes the first `{` at or after `from`, skipping strings.
fn body_end(n: &str, from: usize) -> Option<usize> {
    let (b, mut i, mut depth) = (n.as_bytes(), from, 0);
    while i < b.len() {
        if let Some(next) = skip_token(b, i) {
            i = next;
            continue;
        }
        match b[i] {
            b'{' => depth += 1,
            b'}' if depth == 1 => return Some(i + 1),
            b'}' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}

/// Index of the `{` or `;` that ends the signature of the `fn` at `from`; a `;` inside `(..)`, `[..]` or `<..>` (as in
/// `size: [u32; 2]`) does not end it.
fn signature_end(n: &str, from: usize) -> usize {
    let (b, mut depth) = (n.as_bytes(), 0);
    for j in from..b.len() {
        match b[j] {
            b'(' | b'[' | b'<' => depth += 1,
            b')' | b']' => depth -= 1,
            b'>' if b[j - 1] != b'-' => depth -= 1,
            b'{' | b';' if depth <= 0 => return j,
            _ => {}
        }
    }
    b.len()
}

/// (enclosing headers, normalized text) of every `fn` item, from the end of the previous item or statement through
/// the closing brace of its body, so attributes such as `#[test]` are part of it. `fns` are the offsets where an
/// `fn` keyword starts. The headers are the text before each bracket still open there: `mod`, block, fn, macro.
fn fn_items<'a>(n: &'a str, fns: &[usize]) -> Vec<(String, &'a str)> {
    let (b, mut i, mut head, mut start) = (n.as_bytes(), 0, 0, 0);
    let (mut stack, mut items) = (Vec::<&str>::new(), Vec::new());
    while i < b.len() {
        if let Some(next) = skip_token(b, i) {
            i = next;
            continue;
        }
        if fns.contains(&i) {
            let end = signature_end(n, i);
            let end = if b.get(end) == Some(&b'{') {
                body_end(n, end).unwrap_or(n.len())
            } else {
                end
            };
            items.push((
                format!("{}:{}", stack.len(), stack.join("/")),
                &n[start..end],
            ));
        }
        match b[i] {
            b'(' | b'[' | b'{' => stack.push(&n[head..i]),
            b')' | b']' | b'}' => drop(stack.pop()),
            b';' => {}
            _ => {
                i += 1;
                continue;
            }
        }
        (head, i) = (i + 1, i + 1);
        if matches!(b[i - 1], b'{' | b'}' | b';') {
            start = i;
        }
    }
    items
}

fn name(item: &str) -> &str {
    let after = item.split_once("fn").map_or("", |(_, rest)| rest);
    after.split('(').next().unwrap_or("?")
}

/// Occurrences outside literals of `pat`; for `r#` only those that start a raw assertion macro (`r#assert_eq!`).
fn count(code: &str, pat: &str) -> usize {
    match pat {
        "r#" => MACROS
            .iter()
            .map(|m| code.matches(&format!("r#{m}!")).count())
            .sum(),
        _ => code.matches(pat).count(),
    }
}

/// `use` items that rename something involving an assertion macro name (`use .. as _` and other renames are fine).
fn renames(spaced: &str) -> usize {
    // Only a rename that involves an assertion macro name can shadow or disguise one.
    let hazard = |s: &str| {
        let words = s.split(|c: char| !(c.is_alphanumeric() || c == '_'));
        words
            .map(|w| w.trim_start_matches("r#"))
            .any(|w| MACROS.contains(&w))
    };
    let renamed = |s: &&str| s.trim_start().starts_with("use ") && s.contains(" as ");
    spaced
        .split(';')
        .filter(renamed)
        .filter(|s| !s.trim_end().ends_with(" as _") && hazard(s))
        .count()
}

/// Why `candidate` weakens the test file `parent`, one message each.
pub fn violations(parent: &str, candidate: &str) -> Vec<String> {
    let ((old, old_fns), (new, new_fns)) = (
        normalize(parent, true, false),
        normalize(candidate, true, false),
    );
    let kept = fn_items(&new, &new_fns);
    let mut found: Vec<String> = fn_items(&old, &old_fns)
        .into_iter()
        .filter(|item| !kept.contains(item))
        .map(|(_, item)| format!("fn `{}` was removed, changed or re-nested", name(item)))
        .collect();
    for attr in ATTRIBUTES {
        if new.matches(attr).count() > old.matches(attr).count() {
            found.push(format!("more {attr} attributes than the parent has"));
        }
    }
    let (old, new) = (
        normalize(parent, false, false).0,
        normalize(candidate, false, false).0,
    );
    for pat in ["macro_rules!", "r#"] {
        if count(&new, pat) > count(&old, pat) {
            found.push(format!(
                "more `{pat}` than the parent has (it could shadow an assertion macro)"
            ));
        }
    }
    let spaced = |t: &str| renames(&normalize(t, false, true).0);
    if spaced(candidate) > spaced(parent) {
        found.push("a new `use .. as ..` rename".into());
    }
    found
}
