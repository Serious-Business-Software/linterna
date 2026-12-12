//! `scan-private`: checks every blob, message, author and committer in a repository's whole history for private
//! information before it is pushed (games split plan, section 7). Literal strings from a private patterns file (kept
//! outside every repository) are matched case-insensitively everywhere, binary blobs included. Narrow built-in shapes
//! (private keys, cloud and chat tokens, home-directory paths, Xcode team ids, email addresses) are matched in text only,
//! because random bytes match shapes by chance. Allowed strings are never reported.

use anyhow::{Context, bail};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Strings that are never private: the GitHub SSH host and the no-reply addresses commits are signed with.
pub const ALLOWED: [&str; 3] = [
    "git@github.com",
    "@users.noreply.github.com",
    "noreply@anthropic.com",
];

/// The environment variable naming the private patterns file when `--patterns` is not given.
pub const PATTERNS_VAR: &str = "PRIVATE_PATTERNS";

/// One hit: the commit that carries it, where (`path:line`, `path` for a binary blob, `message`, `author` or
/// `committer`), the rule that matched and the match with all but its first two characters masked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub commit: String,
    pub place: String,
    pub rule: &'static str,
    pub masked: String,
}

/// The non-empty, non-comment lines of a patterns or allow file.
pub fn read_list(path: &Path) -> anyhow::Result<Vec<String>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let lines = text.lines().map(str::trim);
    Ok(lines
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect())
}

/// Runs git in `repo` with `args` (split at spaces) and `input` on its standard input and returns its output.
fn git(repo: &Path, args: &str, input: &str) -> anyhow::Result<Vec<u8>> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(repo)
        .args(args.split(' '))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().context("running git")?;
    let mut stdin = child.stdin.take().context("git stdin")?;
    let input = input.to_string();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let out = child.wait_with_output()?;
    writer.join().map_err(|_| anyhow::anyhow!("git input"))??;
    if !out.status.success() {
        bail!(
            "git {args} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(out.stdout)
}

fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The length of the run at `from` whose bytes satisfy `ok`.
fn run(s: &[u8], from: usize, ok: impl Fn(u8) -> bool) -> usize {
    s[from.min(s.len())..]
        .iter()
        .take_while(|&&b| ok(b))
        .count()
}

fn find_all<'a>(s: &'a [u8], needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    (0..(s.len() + 1).saturating_sub(needle.len())).filter(move |&i| s[i..].starts_with(needle))
}

type Class = fn(u8) -> bool;

/// Tokens: a prefix that starts a word, then `min..=max` bytes of a class, then no word byte.
const TOKENS: [(&str, &str, usize, usize, Class); 8] = [
    ("AWS key", "AKIA", 16, 16, |b| {
        b.is_ascii_uppercase() || b.is_ascii_digit()
    }),
    ("GitHub token", "ghp_", 36, 36, |b| {
        b.is_ascii_alphanumeric()
    }),
    ("GitHub token", "github_pat_", 60, usize::MAX, word),
    ("API key", "sk-", 20, usize::MAX, |b| word(b) || b == b'-'),
    ("Slack token", "xoxa-", 10, usize::MAX, |b| {
        b.is_ascii_alphanumeric() || b == b'-'
    }),
    ("Slack token", "xoxb-", 10, usize::MAX, |b| {
        b.is_ascii_alphanumeric() || b == b'-'
    }),
    ("Slack token", "xoxp-", 10, usize::MAX, |b| {
        b.is_ascii_alphanumeric() || b == b'-'
    }),
    ("Slack token", "xoxr-", 10, usize::MAX, |b| {
        b.is_ascii_alphanumeric() || b == b'-'
    }),
];

/// File extensions that follow an `@` in asset names (`icon@2x.png`), which are not email domains.
const NOT_DOMAINS: [&str; 10] = [
    "png", "jpg", "jpeg", "gif", "svg", "webp", "pdf", "json", "ogg", "wav",
];

/// The built-in shapes in one line of text: (rule, start, end).
pub fn shapes(line: &str) -> Vec<(&'static str, usize, usize)> {
    let s = line.as_bytes();
    let mut hits = Vec::new();
    for at in find_all(s, b"-----BEGIN ") {
        let end = at + 11 + run(s, at + 11, |b| b.is_ascii_uppercase() || b == b' ');
        if line[at + 11..end].ends_with("PRIVATE KEY") && s[end..].starts_with(b"-----") {
            hits.push(("private key", at, end + 5));
        }
    }
    for (rule, prefix, min, max, class) in TOKENS {
        for at in find_all(s, prefix.as_bytes()).filter(|&at| at == 0 || !word(s[at - 1])) {
            let n = run(s, at + prefix.len(), class);
            let end = at + prefix.len() + n;
            if (min..=max).contains(&n) && (end == s.len() || !word(s[end])) {
                hits.push((rule, at, end));
            }
        }
    }
    for at in find_all(s, b"/Users/") {
        let n = run(s, at + 7, |b| {
            b.is_ascii_alphanumeric() || b"._-".contains(&b)
        });
        if n > 0 && s.get(at + 7 + n) == Some(&b'/') {
            hits.push(("home path", at, at + 8 + n));
        }
    }
    for at in find_all(s, b"DEVELOPMENT_TEAM") {
        let i = at + 16 + run(s, at + 16, |b| b.is_ascii_whitespace());
        let j = i + 1 + run(s, i + 1, |b| b.is_ascii_whitespace());
        if s.get(i) == Some(&b'=')
            && run(s, j, |b| b.is_ascii_uppercase() || b.is_ascii_digit()) >= 10
        {
            hits.push(("team id", at, j + 10));
        }
    }
    for at in find_all(s, b"@") {
        let local = s[..at]
            .iter()
            .rev()
            .take_while(|&&b| word(b) || b".%+-".contains(&b))
            .count();
        let domain = run(s, at + 1, |b| {
            b.is_ascii_alphanumeric() || b"-.".contains(&b)
        });
        let domain = line[at + 1..at + 1 + domain].trim_end_matches('.');
        let tld = domain.rsplit('.').next().unwrap_or("");
        let named = tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic());
        if local > 0
            && domain.contains('.')
            && named
            && !NOT_DOMAINS.contains(&&*tld.to_ascii_lowercase())
        {
            hits.push(("email", at - local, at + 1 + domain.len()));
        }
    }
    hits
}

/// Checks text and binary content against the literals and shapes and records its hits.
struct Scanner {
    literals: Vec<Vec<u8>>,
    allow: Vec<Vec<u8>>,
    found: Vec<Finding>,
}

impl Scanner {
    fn hit(&mut self, commit: &str, place: String, rule: &'static str, text: &str) {
        let masked = text
            .chars()
            .enumerate()
            .map(|(i, c)| if i < 2 { c } else { '*' })
            .collect();
        self.found.push(Finding {
            commit: commit.into(),
            place,
            rule,
            masked,
        });
    }

    fn literals(&mut self, commit: &str, place: &str, bytes: &[u8]) {
        let lower = bytes.to_ascii_lowercase();
        for literal in self
            .literals
            .clone()
            .iter()
            .filter(|l| find_all(&lower, l).next().is_some())
        {
            self.hit(
                commit,
                place.into(),
                "private pattern",
                &String::from_utf8_lossy(literal),
            );
        }
    }

    fn text(&mut self, commit: &str, place: &str, text: &str, numbered: bool) {
        for (n, line) in text.lines().enumerate() {
            let at = if numbered {
                format!("{place}:{}", n + 1)
            } else {
                place.into()
            };
            self.literals(commit, &at, line.as_bytes());
            let lower = line.to_ascii_lowercase();
            for (rule, start, end) in shapes(line) {
                let allowed = self
                    .allow
                    .iter()
                    .any(|a| find_all(lower.as_bytes(), a).any(|i| i < end && start < i + a.len()));
                if !allowed {
                    self.hit(commit, at.clone(), rule, &line[start..end]);
                }
            }
        }
    }
}

/// Scans `repo`'s whole history (`git rev-list --all`) for the `literals` and the built-in shapes, skipping `allow`
/// (added to [`ALLOWED`] and the repository's `.scan-private-allow`).
pub fn scan(repo: &Path, literals: &[String], allow: &[String]) -> anyhow::Result<Vec<Finding>> {
    let mut allow: Vec<String> = ALLOWED
        .iter()
        .map(|s| s.to_string())
        .chain(allow.iter().cloned())
        .collect();
    let tracked = repo.join(".scan-private-allow");
    if tracked.exists() {
        allow.extend(read_list(&tracked)?);
    }
    let lower = |l: &String| l.to_ascii_lowercase().into_bytes();
    let found = Vec::new();
    let mut scanner = Scanner {
        literals: literals.iter().map(lower).collect(),
        allow: allow.iter().map(lower).collect(),
        found,
    };
    let log = git(
        repo,
        "log --all --format=%h%x00%an%x20<%ae>%x00%cn%x20<%ce>%x00%B%x01",
        "",
    )?;
    for entry in String::from_utf8_lossy(&log)
        .split('\x01')
        .filter(|e| !e.trim().is_empty())
    {
        let [commit, author, committer, message] =
            <[&str; 4]>::try_from(entry.trim_start().splitn(4, '\0').collect::<Vec<_>>())
                .map_err(|_| anyhow::anyhow!("unreadable git log entry"))?;
        scanner.text(commit, "author", author, false);
        scanner.text(commit, "committer", committer, false);
        scanner.text(commit, "message", message, false);
    }
    let objects = git(
        repo,
        "rev-list --all --objects --filter=object:type=blob",
        "",
    )?;
    let objects = String::from_utf8_lossy(&objects);
    let mut seen = std::collections::HashSet::new();
    let blobs: Vec<(&str, &str)> = objects
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(sha, _)| seen.insert(*sha))
        .collect();
    let input: String = blobs.iter().map(|(sha, _)| format!("{sha}\n")).collect();
    let out = git(repo, "cat-file --batch", &input)?;
    let mut rest = &out[..];
    for (sha, path) in blobs {
        let newline = rest
            .iter()
            .position(|&b| b == b'\n')
            .context("cat-file header")?;
        let header = String::from_utf8_lossy(&rest[..newline]);
        let size: usize = header
            .split(' ')
            .nth(2)
            .context("cat-file header")?
            .parse()?;
        let bytes = &rest[newline + 1..newline + 1 + size];
        rest = &rest[newline + 2 + size..];
        let before = scanner.found.len();
        match std::str::from_utf8(bytes) {
            Ok(text) if !bytes.contains(&0) => scanner.text("", path, text, true),
            _ => scanner.literals("", path, bytes),
        }
        if scanner.found.len() > before {
            // The oldest commit touching the blob is the one that added it.
            let commits = git(
                repo,
                &format!("log --all --format=%h --find-object={sha}"),
                "",
            )?;
            let first = String::from_utf8_lossy(&commits)
                .lines()
                .last()
                .unwrap_or("")
                .to_string();
            scanner.found[before..]
                .iter_mut()
                .for_each(|f| f.commit = first.clone());
        }
    }
    Ok(scanner.found)
}

/// `cargo xtask scan-private`: scans `repo` with the literals in `patterns` (or the file `$PRIVATE_PATTERNS` names),
/// prints every hit and returns whether the history is clean. Without a patterns file only the shapes are checked.
pub fn run_scan(repo: &Path, patterns: Option<&Path>) -> anyhow::Result<bool> {
    let literals = match patterns
        .map(Path::to_path_buf)
        .or(std::env::var_os(PATTERNS_VAR).map(PathBuf::from))
    {
        Some(file) => read_list(&file)?,
        None => {
            eprintln!(
                "scan-private: no patterns file (--patterns or ${PATTERNS_VAR}); checking shapes only"
            );
            Vec::new()
        }
    };
    let found = scan(repo, &literals, &[])?;
    for f in &found {
        println!("{} {}: {} {}", f.commit, f.place, f.rule, f.masked);
    }
    println!(
        "scan-private: {} finding(s) in {}",
        found.len(),
        repo.display()
    );
    Ok(found.is_empty())
}

/// The pre-push hook `cargo xtask hooks` installs.
pub const PRE_PUSH: &str = "#!/bin/sh\n# Installed by `cargo xtask hooks`: no push with private information in its \
history.\nexec cargo xtask scan-private --repo \"$(git rev-parse --show-toplevel)\"\n";

/// Writes the pre-push hook into `repo`'s hooks folder and returns its path.
pub fn install_hook(repo: &Path) -> anyhow::Result<PathBuf> {
    let hooks = git(repo, "rev-parse --git-path hooks", "")?;
    let dir = repo.join(String::from_utf8_lossy(&hooks).trim());
    std::fs::create_dir_all(&dir)?;
    let hook = dir.join("pre-push");
    std::fs::write(&hook, PRE_PUSH)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(hook)
}
