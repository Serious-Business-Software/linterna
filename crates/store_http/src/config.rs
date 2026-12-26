use crate::address;
use std::{fmt, time::Duration};

/// How long one request may take before the store counts as unavailable.
pub const TIMEOUT: Duration = Duration::from_secs(30);

/// Which server to talk to, and as whom.
#[derive(Clone)]
pub struct HttpStoreConfig {
    /// Such as `https://store.example.com`. The token only travels over HTTPS; plain `http://` is refused except to
    /// this machine (for tests and local servers).
    pub url: String,
    /// The game's name on the server: 1 to 64 letters, digits, `-` or `_`.
    pub game: String,
    /// The player's device token, as `docs/cloud-protocol.md` hands them out.
    pub token: Option<String>,
    pub timeout: Duration,
    /// How often to ask whether an open checkout is paid: every three seconds.
    pub check_every: Duration,
    /// How long to wait for one: a little less than the ten minutes after which `StoreService` frees the shop. A
    /// payment that comes later still counts.
    pub wait: Duration,
}

impl HttpStoreConfig {
    /// The store of `game` on the server at `url`, for nobody in particular yet.
    pub fn new(url: impl Into<String>, game: impl Into<String>) -> HttpStoreConfig {
        HttpStoreConfig {
            url: url.into(),
            game: game.into(),
            token: None,
            timeout: TIMEOUT,
            check_every: Duration::from_secs(3),
            wait: Duration::from_secs(590),
        }
    }

    /// Checks everything, and takes the slashes off the end of the address.
    pub fn checked(mut self) -> Result<HttpStoreConfig, String> {
        self.url.truncate(self.url.trim_end_matches('/').len());
        if !address::safe(&self.url) || self.url.contains(['?', '#']) {
            return Err("the store's address must start with https:// and hold no user name, `?` or `#` (http:// only to this machine)".into());
        }
        let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
        if !(1..=64).contains(&self.game.len()) || !self.game.bytes().all(plain) {
            return Err(
                "a game's name on a store server is 1 to 64 letters, digits, - or _".into(),
            );
        }
        let visible = |t: &String| !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic());
        if !self.token.as_ref().is_none_or(visible) {
            return Err("the store token is empty or holds a character it cannot".into());
        }
        if self.timeout.is_zero() {
            return Err("the store's timeout must be longer than nothing".into());
        }
        Ok(self)
    }
}

impl fmt::Debug for HttpStoreConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (url, game) = (&self.url, &self.game);
        write!(
            f,
            "HttpStoreConfig {{ url: {url}, game: {game}, token: .. }}"
        )
    }
}
