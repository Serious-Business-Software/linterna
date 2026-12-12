//! The private-information shapes `scan-private` looks for (games split plan, section 7): private keys, cloud and chat
//! tokens, home-directory paths, Xcode team ids and email addresses, each a small hand-coded matcher kept narrow so
//! ordinary code (`pos.local`, `disk-cache`, `icon@2x.png`) never matches.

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
