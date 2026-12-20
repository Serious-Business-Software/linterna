//! Paths from a top-level test file into a sibling test module (GG-4). In a merged harness (PROCESS.md 6.1i) a
//! top-level test file is a module of `tests/suite/main.rs`, so its `super` is the harness root and `super::other` is
//! another test file. That compiles in the full binary, but red_green builds each changed file alone in a one-module
//! harness, where the path does not resolve (E0432), and it showed only after a whole gate run.

/// Every `super::` path in `text` (outside comments and literals) that climbs above the file: more `super::` steps
/// than the inline `mod` blocks around it. As `(line, path)`, the path being the `super::` steps and the next name,
/// `*` or `{`. `super` inside a file's own `mod tests { .. }` is fine.
pub fn sibling_imports(text: &str) -> Vec<(usize, String)> {
    let code = super::temp_paths::mask(text);
    let b = code.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    // One entry per open brace: whether it opens an inline `mod` block.
    let mut blocks: Vec<bool> = Vec::new();
    let mut found = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'{' => blocks.push(opens_mod(&code[..i])),
            b'}' => drop(blocks.pop()),
            b's' if code[i..].starts_with("super::")
                && (i == 0 || !(ident(b[i - 1]) || b[i - 1] == b':')) =>
            {
                let mut end = i;
                let mut steps = 0;
                while code[end..].starts_with("super::") {
                    (end, steps) = (end + "super::".len(), steps + 1);
                }
                let tail = match b.get(end) {
                    Some(b'*' | b'{') => 1,
                    _ => b[end..].iter().take_while(|&&c| ident(c)).count(),
                };
                if steps > blocks.iter().filter(|m| **m).count() {
                    let line = b[..i].iter().filter(|&&c| c == b'\n').count() + 1;
                    found.push((line, code[i..end + tail].to_string()));
                }
                i = end + tail;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    found
}

/// Whether the code before an opening brace ends in `mod <name>`.
fn opens_mod(before: &str) -> bool {
    let rest = before.trim_end();
    let name = rest.len()
        - rest
            .trim_end_matches(|c: char| c.is_alphanumeric() || c == '_')
            .len();
    if name == 0 {
        return false;
    }
    let head = rest[..rest.len() - name].trim_end();
    head.strip_suffix("mod").is_some_and(|h| {
        h.chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    })
}

/// The red_green failure for a sibling path in `path`.
pub fn sibling_import_detail(path: &str, line: usize, what: &str) -> String {
    format!(
        "{path}:{line}: {what} reaches a sibling test module through the merged harness root; red_green builds each \
         test file alone, so it does not compile there (E0432). Keep shared helpers in the same file, or move them to \
         the crate's test support module (tests/support/mod.rs, declared in each file with `mod support;`)"
    )
}
