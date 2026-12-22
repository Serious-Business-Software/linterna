//! Checks that the commands and flags in the docs exist in the program's own `--help` text.

use crate::docs::Page;
use crate::docs_reference::parse_commands;

/// A `(page, line, command words)` for every command shown: lines of `sh` blocks and inline code spans that start
/// with `linterna`, `target/release/linterna` or `cargo xtask`.
fn commands_used(pages: &[Page]) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    for p in pages {
        let mut shell = false;
        let mut in_fence = false;
        for (i, l) in p.text.lines().enumerate() {
            if let Some(info) = l.trim_start().strip_prefix("```") {
                in_fence = !in_fence;
                shell = in_fence && matches!(info.split([' ', ',']).next(), Some("sh" | "bash"));
                continue;
            }
            let mut spans: Vec<&str> = Vec::new();
            if shell {
                spans.push(l);
            } else if !in_fence {
                spans.extend(l.split('`').skip(1).step_by(2));
            }
            for s in spans {
                let s = s.split(" #").next().unwrap_or("").trim();
                let s = s.strip_prefix("./").unwrap_or(s);
                let s = s.strip_prefix("target/release/").unwrap_or(s);
                if s.starts_with("linterna ") || s.starts_with("cargo xtask ") {
                    out.push((p.rel.clone(), i + 1, s.to_string()));
                }
            }
        }
    }
    out
}

/// Whether `help` lists `flag` as an option.
fn has_flag(help: &str, flag: &str) -> bool {
    help.match_indices(flag).any(|(at, _)| {
        let after = help[at + flag.len()..].chars().next();
        !after.is_some_and(|c| c.is_alphanumeric() || c == '-')
    })
}

/// Problems for each command or flag shown in the pages that the helps do not list. `linterna` and `xtask` are the
/// `(command, help text)` pairs for the program and for `cargo xtask`.
pub fn check_commands(
    pages: &[Page],
    linterna: &[(String, String)],
    xtask: &[(String, String)],
) -> Vec<String> {
    let mut out = Vec::new();
    for (rel, line, cmd) in commands_used(pages) {
        let words: Vec<&str> = cmd.split_whitespace().collect();
        let (prefix, skip, helps) = if words[0] == "linterna" {
            ("linterna", 1, linterna)
        } else {
            ("cargo xtask", 2, xtask)
        };
        let find = |name: &str| {
            helps
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, h)| h.as_str())
        };
        let Some(root) = find(prefix) else { continue };
        let sub = words.get(skip).filter(|w| !w.starts_with('-'));
        let help = match sub {
            Some(s) if parse_commands(root).iter().any(|c| c == s) => {
                find(&format!("{prefix} {s}"))
            }
            Some(s) if *s != "help" && !s.starts_with(['<', '[']) && !s.contains(['/', '.']) => {
                out.push(format!("{rel}:{line}: `{prefix} {s}` is not a command"));
                continue;
            }
            _ => Some(root),
        };
        let Some(help) = help else { continue };
        for w in &words[skip..] {
            let Some(flag) = w.strip_prefix("--") else {
                continue;
            };
            let flag = format!("--{}", flag.split('=').next().unwrap_or(""));
            if flag != "--help" && !has_flag(help, &flag) {
                out.push(format!(
                    "{rel}:{line}: `{cmd}` uses {flag}, which the help does not list"
                ));
            }
        }
    }
    out
}
