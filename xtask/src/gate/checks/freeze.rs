//! Frozen tests: every `fn` item that exists in a parent test file (tests and their helpers) must survive byte for
//! byte (ignoring only comments and whitespace outside strings) at the same nesting, and nothing may add ignore,
//! should_panic or cfg attributes, `macro_rules!`, a `use .. as` rename or a raw identifier.

use super::protected::ATTRIBUTES;
use crate::gate::assertions::{
    MACROS, code_strict, code_with_literals, code_with_strings, is_word, skip_token,
};
use std::collections::BTreeMap;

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

/// Marks a violation no reviewer flag can override: assertion-named macros, generated macro names and renames to or
/// from a guarded name, macro invocations through a metavariable, a bare `macro_rules`, guarded imports and a file the
/// lexer cannot read.
pub(crate) const NEVER: &str = "(no override)";

fn guarded(w: &str) -> bool {
    MACROS
        .iter()
        .chain(&["test", "should_panic"])
        .any(|&m| m == w)
}

/// Code with whitespace dropped except a single space between two word characters.
fn normalized(code: &str) -> String {
    let mut out = String::new();
    for word in code.split_whitespace() {
        let joins = out.ends_with(|c: char| is_word(c as u8))
            && word.starts_with(|c: char| is_word(c as u8));
        out.push_str(if joins { " " } else { "" });
        out.push_str(word);
    }
    out
}

/// Words, with `r#` and `$` kept on them, and single punctuation characters.
fn tokens(code: &str) -> Vec<&str> {
    let (b, mut i, mut out) = (code.as_bytes(), 0, Vec::new());
    while i < b.len() {
        let word = |c: &u8| is_word(*c) || b"#$".contains(c);
        let n = b[i..].iter().take_while(|c| word(c)).count().max(1);
        if !b[i].is_ascii_whitespace() {
            out.push(&code[i..i + n]);
        }
        i += n;
    }
    out
}

/// Every `macro_rules!` definition as `name {body}` (normalized), sorted.
fn macro_defs(code: &str) -> Vec<String> {
    let code = normalized(code);
    let mut defs: Vec<String> = code
        .split("macro_rules!")
        .skip(1)
        .map(|part| {
            let part = part.trim_start();
            let name = &part[..part
                .bytes()
                .position(|c| !is_word(c) && c != b'#')
                .unwrap_or(part.len())];
            let body = part[name.len()..]
                .trim_start()
                .get(1..)
                .and_then(bracket_body)
                .unwrap_or(part);
            format!("{name} {body}")
        })
        .collect();
    defs.sort();
    defs
}

/// Never-class and reviewer counts, keyed: guarded definitions by name, non-identifier definition names `$`,
/// metavariable invocations `$!`, bare `macro_rules`, renames `as $` / `as <name>` / `<name> as`, guarded imports
/// `use <name>`, and the reviewer-class `macro_use` and `extern crate`.
fn guarded_macros(code: &str) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    let mut add = |k: String| *counts.entry(k).or_default() += 1;
    for def in macro_defs(code) {
        let (name, body) = def.split_once(' ').unwrap_or((&def, ""));
        let name = name.strip_prefix("r#").unwrap_or(name);
        if name.is_empty() || !name.bytes().all(is_word) {
            add("$".into());
        } else if guarded(name) {
            add(name.into());
        }
        let calls = tokens(body)
            .windows(2)
            .filter(|w| w[0].starts_with('$') && w[1] == "!")
            .count();
        (0..calls).for_each(|_| add("$!".into()));
    }
    let toks = tokens(code);
    let bare = |w: &str| w.strip_prefix("r#").unwrap_or(w).to_string();
    for (i, t) in toks.iter().enumerate() {
        let (prev, next) = (i.checked_sub(1).map(|p| toks[p]), toks.get(i + 1).copied());
        match (*t, next) {
            ("macro_rules", n) if n != Some("!") => add("macro_rules".into()),
            ("macro_use", _) => add("macro_use".into()),
            ("extern", Some("crate")) => add("extern crate".into()),
            ("as", Some(n)) if n.starts_with('$') => add("as$".into()),
            ("as", Some(n)) if guarded(&bare(n)) => add(format!("as {}", bare(n))),
            (w, Some("as")) if guarded(&bare(w)) => add(format!("{} as", bare(w))),
            _ => {}
        }
        // A guarded leaf of a `use` tree (`use a::assert;`, `use a::{b, test}`), with or without `as`.
        let in_use = toks[..i]
            .iter()
            .rposition(|t| *t == "use")
            .is_some_and(|u| !toks[u..i].contains(&";"));
        let leaf = matches!(next, None | Some(";" | "," | "}" | "as")) && prev != Some("as");
        if in_use && leaf && guarded(&bare(t)) {
            add(format!("use {}", bare(t)));
        }
    }
    counts
}

/// Any added, removed or changed `macro_rules!` (a reviewer decision), plus the never class and the reviewer-class
/// `#[macro_use]` and `extern crate`, in any source file.
pub fn macro_violations(parent: &str, candidate: &str) -> Vec<String> {
    let (new_code, old_code) = match code_strict(candidate) {
        Ok(code) => (code, code_strict(parent).unwrap_or_default()),
        Err(e) => {
            return vec![format!(
                "cannot be checked for assertion-named macros: {e} {NEVER}"
            )];
        }
    };
    // Bodies are compared with every literal kept (as hex), so editing only a string inside a macro is a change.
    let with = |t: &str| macro_defs(&code_with_literals(t).unwrap_or_default());
    let (new_defs, old_defs) = (with(candidate), with(parent));
    let mut changed: Vec<&str> = new_defs
        .iter()
        .filter(|d| !old_defs.contains(d))
        .chain(old_defs.iter().filter(|d| !new_defs.contains(d)))
        .map(|d| d.split(' ').next().unwrap_or(""))
        .collect();
    changed.dedup();
    let reviewer =
        "needs a reviewer (--allow-protected-edits <path>): a macro can emit attributes into tests";
    let mut found: Vec<String> = changed
        .iter()
        .map(|n| format!("`macro_rules! {n}` was added, removed or changed; {reviewer}"))
        .collect();
    let (new, old) = (guarded_macros(&new_code), guarded_macros(&old_code));
    let more = new
        .into_iter()
        .filter(|(m, n)| *n > old.get(m).copied().unwrap_or(0));
    let message = |m: String| match m.as_str() {
        "macro_use" | "extern crate" => format!("a new `{m}` {reviewer}"),
        "$" => format!(
            "a new `macro_rules!` with a generated or non-identifier name could define an assertion or test macro {NEVER}"
        ),
        "$!" => format!(
            "a `macro_rules!` body that invokes a macro through a metavariable (`$name!`) {NEVER}"
        ),
        "macro_rules" => format!("a bare `macro_rules` not followed by `!` {NEVER}"),
        "as$" => format!(
            "a new rename to a macro metavariable (`as $..`) could produce an assertion or test macro name {NEVER}"
        ),
        _ if m.starts_with("use ") => format!(
            "a new import of `{}` brings in an assertion or test macro name {NEVER}",
            &m[4..]
        ),
        _ if m.starts_with("as ") => {
            format!("a new import renamed `{m}` shadows an assertion or test macro {NEVER}")
        }
        _ if m.ends_with(" as") => {
            format!("a new import renames `{m}` an assertion or test macro {NEVER}")
        }
        _ => format!("a new `macro_rules! {m}` shadows an assertion or test macro {NEVER}"),
    };
    found.extend(more.map(|(m, _)| message(m)));
    found
}

/// Extensions of the data files that may sit in test directories and be included by tests.
pub(crate) const DATA: [&str; 5] = [".json", ".txt", ".png", ".wgsl", ".csv"];

/// Every `include`, `include_str` or `include_bytes` word outside literals and comments, read from one token stream:
/// each must be `include_str!("<path>")` or `include_bytes!("<path>")` naming a data file inside the repository.
fn include_violations(file: &str, text: &str) -> Vec<String> {
    let kept = code_with_strings(text).unwrap_or_default();
    let (b, mut i, mut found) = (kept.as_bytes(), 0, Vec::new());
    while i < b.len() {
        if let Some(next) = skip_token(b, i) {
            i = next;
            continue;
        }
        let end = i + b[i..].iter().take_while(|&&c| is_word(c)).count();
        let word = &kept[i..end.max(i)];
        let family = matches!(word, "include" | "include_str" | "include_bytes");
        if family && (word == "include" || !data_call(file, &kept, end)) {
            found.push(format!("`{word}` is allowed in a new test file only as include_str!/include_bytes! of a literal data path inside the repository"));
        }
        i = end.max(i + 1);
    }
    found
}

/// True when `kept[at..]` is `!("<path>")` (whitespace allowed) with a plain relative path to a data file that stays
/// inside the repository when resolved from the directory of `file`.
fn data_call(file: &str, kept: &str, at: usize) -> bool {
    let b = kept.as_bytes();
    let ws = |k: usize| {
        k + b[k.min(b.len())..]
            .iter()
            .take_while(|c| c.is_ascii_whitespace())
            .count()
    };
    let (bang, open) = (ws(at), ws(ws(at) + 1));
    let quote = ws(open + 1);
    if b.get(bang) != Some(&b'!') || b.get(open) != Some(&b'(') || b.get(quote) != Some(&b'"') {
        return false;
    }
    let Some(close) = skip_token(b, quote) else {
        return false;
    };
    let arg = &kept[quote + 1..(close - 1).max(quote + 1)];
    let plain = arg
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"_./-".contains(&c));
    let data = DATA.iter().any(|e| arg.to_ascii_lowercase().ends_with(e));
    let mut dir: Vec<&str> = file.split('/').collect();
    dir.pop();
    for part in arg.split('/') {
        match part {
            ".." if dir.pop().is_none() => return false,
            ".." | "." | "" => {}
            p => dir.push(p),
        }
    }
    b.get(ws(close)) == Some(&b')') && plain && data && !arg.starts_with('/')
}

/// True when a `use` or `extern crate` item rooted at `std`, `core` or `alloc` renames something (`as _` is fine).
fn std_renames(code: &str) -> bool {
    code.split(';').any(|item| {
        let words: Vec<&str> = item
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .collect();
        let at = words
            .iter()
            .position(|w| *w == "use")
            .map(|u| u + 1)
            .or_else(|| {
                words
                    .windows(2)
                    .position(|w| w == ["extern", "crate"])
                    .map(|e| e + 2)
            });
        let Some(at) = at else { return false };
        let rooted = words
            .get(at)
            .is_some_and(|r| ["std", "core", "alloc"].contains(r));
        rooted && words[at..].windows(2).any(|w| w[0] == "as" && w[1] != "_")
    })
}

/// The text inside the brackets that open just before `rest`, or `None` if they never close.
fn bracket_body(rest: &str) -> Option<&str> {
    let mut depth = 1;
    for (i, c) in rest.char_indices() {
        depth += match c {
            '[' | '(' | '{' => 1,
            ']' | ')' | '}' => -1,
            _ => 0,
        };
        if depth == 0 {
            return Some(&rest[..i]);
        }
    }
    None
}

/// An attribute (whitespace removed, literals reduced to `""`) a new test file may carry. `serde` helpers and
/// `proptest_config` inside `proptest!` are allowed because merged tests use them.
fn allowed_attribute(attr: &str, inner: bool) -> bool {
    let call = |name: &str| attr.starts_with(&format!("{name}(")) && attr.ends_with(')');
    if inner {
        return call("allow") || call("proptest_config");
    }
    let doc = attr == "doc" || attr.starts_with("doc=") || call("doc");
    let panics = attr == "should_panic(expected=\"\")";
    attr == "test" || doc || panics || ["allow", "derive", "serde"].into_iter().any(call)
}

/// Attributes a new test-dir file may not use: anything but `#[test]`, `#[allow(..)]`, docs, `#[derive(..)]`,
/// `#[serde(..)]` and `#[should_panic(expected = "..")]`; inner attributes only `#![allow(..)]` and
/// `#![proptest_config(..)]`. Every `#` outside literals, comments and raw identifiers must start one of them, and
/// the file may not define any `macro_rules!` or use `include!`, `include_str!` or `include_bytes!`.
pub fn new_test_file_violations(path: &str, text: &str) -> Vec<String> {
    let code = match code_strict(text) {
        Ok(code) => code,
        Err(e) => return vec![format!("cannot be checked: {e}")],
    };
    let b = code.as_bytes();
    let mut found = Vec::new();
    // A macro can emit any attribute through its metavariables, where the `#` scan below cannot see it.
    let squeezed: String = code.split_whitespace().collect();
    if squeezed.contains("macro_rules!") {
        found.push("macro_rules! is not allowed in a new test file".to_string());
    }
    found.extend(include_violations(path, text));
    if std_renames(&code) {
        found.push("a `use` or `extern crate` that renames an item of std, core or alloc is not allowed in a new test file".into());
    }
    for (i, _) in code.match_indices('#') {
        let raw_ident = i > 0
            && b[i - 1] == b'r'
            && (i < 2 || !is_word(b[i - 2]))
            && b.get(i + 1).is_some_and(|&c| is_word(c));
        if raw_ident {
            continue;
        }
        let rest = code[i + 1..].trim_start();
        let (inner, rest) = match rest.strip_prefix('!') {
            Some(r) => (true, r.trim_start()),
            None => (false, rest),
        };
        let body = rest.strip_prefix('[').and_then(bracket_body);
        let attr: Option<String> = body.map(|a| a.split_whitespace().collect());
        if !attr.is_some_and(|a| allowed_attribute(&a, inner)) {
            let shown: String = code[i..].chars().take(60).collect();
            found.push(format!(
                "attribute not allowed in a new test file: {}",
                shown.trim_end()
            ));
        }
    }
    found
}
