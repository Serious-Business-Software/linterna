/// Whether `url` is `https://`, or `http://` to this machine, with a host, no user part (`https://bank.example@evil.example`
/// is a page of `evil.example`) and only the characters an address may hold.
pub fn safe(url: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=%".contains(&b);
    let (rest, local) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(rest), _) => (rest, false),
        (_, Some(rest)) => (rest, true),
        _ => return false,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (host, port) = match authority.find(']') {
        Some(end) if authority.starts_with('[') => authority.split_at(end + 1),
        _ => authority.split_at(authority.find(':').unwrap_or(authority.len())),
    };
    let digits = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
    url.bytes().all(allowed)
        && !authority.contains('@')
        && !host.is_empty()
        && (port.is_empty() || port.strip_prefix(':').is_some_and(digits))
        && (!local || matches!(host, "127.0.0.1" | "localhost" | "[::1]"))
}
