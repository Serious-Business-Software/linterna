//! Cloud saves over HTTP: [`HttpBackend`] is a [`CloudBackend`] for any server that speaks the protocol in
//! `docs/cloud-protocol.md` (such as the reference Cloudflare Worker in `linterna-cloud`). Calls block, with a
//! timeout; a network failure or a busy server is [`CloudError::Unavailable`], so sync tries again later.

#![forbid(unsafe_code)]

mod account;

pub use account::{AUTH_SLOT, LinkCode, MIN_LINK_CODE_CHARS, validate_link_code};
use cloud_saves::{Capabilities, CloudBackend, CloudError, Expect, RemoteSlot, SlotMeta, Version};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// How long one request may take before the cloud counts as unavailable.
pub const TIMEOUT: Duration = Duration::from_secs(30);
/// The largest response body read, so a broken server cannot exhaust memory.
const MAX_BODY: u64 = 64 << 20;

/// What a device signs in with: the player it belongs to, its own id and its secret token.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    pub player: String,
    pub device: String,
    pub token: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Credentials {{ player: {}, device: {}, token: .. }}",
            self.player, self.device
        )
    }
}

/// One player's saves on a server that speaks the cloud saves protocol.
pub struct HttpBackend {
    base: String,
    creds: Credentials,
    agent: ureq::Agent,
    caps: Capabilities,
    limits_read: bool,
}

/// A slot as the protocol sends it: its metadata's fields beside its name and version.
#[derive(Deserialize)]
struct WireSlot {
    slot: String,
    version: Version,
    #[serde(flatten)]
    meta: SlotMeta,
}

impl From<WireSlot> for RemoteSlot {
    fn from(w: WireSlot) -> Self {
        RemoteSlot {
            slot: w.slot,
            version: w.version,
            meta: w.meta,
        }
    }
}

#[derive(Deserialize)]
struct Limits {
    max_bytes: Option<u64>,
    max_slots: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Failure {
    error: String,
    current: Option<WireSlot>,
    max_bytes: Option<u64>,
}

type Response = ureq::http::Response<ureq::Body>;

impl HttpBackend {
    /// Signs in to the server at `url` (such as `https://saves.example.com`) as a device that is already linked,
    /// reading the server's limits.
    pub fn connect(url: &str, creds: Credentials) -> Result<HttpBackend, CloudError> {
        let mut backend = HttpBackend::offline(url, creds)?;
        backend.read_limits()?;
        Ok(backend)
    }

    /// Like [`HttpBackend::connect`] without a request: the limits are read with the first listing. The token
    /// only travels over HTTPS; plain `http://` is refused except to this machine (for tests and local servers).
    fn offline(url: &str, creds: Credentials) -> Result<HttpBackend, CloudError> {
        let base = url.trim_end_matches('/');
        let local = base.strip_prefix("http://").is_some_and(loopback);
        if !base.starts_with("https://") && !local {
            return Err(CloudError::Other(format!(
                "not an https:// address: {base}"
            )));
        }
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            // The cloud connection is direct: proxy environment variables must not reroute the token.
            .proxy(None)
            .timeout_global(Some(TIMEOUT))
            .build()
            .into();
        Ok(HttpBackend {
            base: base.to_owned(),
            creds,
            agent,
            caps: Capabilities {
                conditional_writes: true,
                max_bytes: None,
                max_slots: None,
            },
            limits_read: false,
        })
    }

    fn read_limits(&mut self) -> Result<(), CloudError> {
        let limits: Limits = json(self.send("GET", "/v1/limits", &[], None)?)?;
        self.caps.max_bytes = limits.max_bytes;
        self.caps.max_slots = limits.max_slots;
        self.limits_read = true;
        Ok(())
    }

    /// This device's credentials.
    pub fn credentials(&self) -> &Credentials {
        &self.creds
    }

    /// Sends one request and returns a successful response, or the protocol's error for any other.
    fn send(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, String)],
        body: Option<&[u8]>,
    ) -> Result<Response, CloudError> {
        let url = format!("{}{path}", self.base);
        let mut req = ureq::http::Request::builder().method(method).uri(&url);
        if !self.creds.token.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", self.creds.token));
        }
        for (name, value) in headers {
            req = req.header(*name, value);
        }
        let req = req
            .body(body.unwrap_or_default().to_vec())
            .map_err(|e| CloudError::Other(e.to_string()))?;
        let mut resp = self
            .agent
            .run(req)
            .map_err(|e| CloudError::Unavailable(e.to_string()))?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) || status == 404 {
            return Ok(resp);
        }
        let text = if resp.body().content_length().is_some_and(|n| n > MAX_BODY) {
            String::new()
        } else {
            resp.body_mut()
                .with_config()
                .limit(MAX_BODY)
                .read_to_string()
                .unwrap_or_default()
        };
        let failure: Failure = serde_json::from_str(&text).unwrap_or_default();
        Err(match (status, failure.error.as_str()) {
            (401 | 403, _) => CloudError::Unauthorized,
            (409, "slot_limit") => CloudError::SlotLimit,
            (409, "conflict") => CloudError::Conflict {
                current: failure.current.map(RemoteSlot::from),
            },
            (413, _) => CloudError::TooLarge {
                max: failure.max_bytes.unwrap_or(0),
            },
            (408 | 429 | 500.., _) => CloudError::Unavailable(format!("{method} {path}: {status}")),
            _ => CloudError::Other(format!("{method} {path}: {status} {}", failure.error)),
        })
    }
}

/// The path of `game`'s saves, or of one slot.
fn saves_path(game: &str, slot: Option<&str>) -> Result<String, CloudError> {
    let slot = slot.map(plain).transpose()?.map(|s| format!("/{s}"));
    Ok(format!(
        "/v1/games/{}/saves{}",
        plain(game)?,
        slot.unwrap_or_default()
    ))
}

/// Whether an address (after `http://`) names this machine, with no user part.
fn loopback(rest: &str) -> bool {
    let authority = rest.split('/').next().unwrap_or_default();
    let host = match authority.find(']') {
        Some(end) if authority.starts_with('[') => &authority[..=end],
        _ => authority.split(':').next().unwrap_or_default(),
    };
    !authority.contains('@') && matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// `name` if it needs no escaping in a path.
fn plain(name: &str) -> Result<&str, CloudError> {
    let ok = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(name)
    } else {
        Err(CloudError::Other(format!("not a plain name: {name:?}")))
    }
}

fn read_bytes(resp: &mut Response) -> Result<Vec<u8>, CloudError> {
    if resp.body().content_length().is_some_and(|n| n > MAX_BODY) {
        return Err(CloudError::TooLarge { max: MAX_BODY });
    }
    resp.body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_to_vec()
        .map_err(body_error)
}

fn body_error(err: ureq::Error) -> CloudError {
    match err {
        ureq::Error::BodyExceedsLimit(max) => CloudError::TooLarge { max },
        other => CloudError::Unavailable(other.to_string()),
    }
}

fn json<T: serde::de::DeserializeOwned>(mut resp: Response) -> Result<T, CloudError> {
    if resp.status().as_u16() == 404 {
        return Err(CloudError::Other(
            "the server does not speak the protocol (404)".into(),
        ));
    }
    let bytes = read_bytes(&mut resp)?;
    serde_json::from_slice(&bytes).map_err(|e| CloudError::Other(format!("a malformed reply: {e}")))
}

fn header<'a>(resp: &'a Response, name: &str) -> Result<&'a str, CloudError> {
    let value = resp.headers().get(name).and_then(|v| v.to_str().ok());
    value.ok_or_else(|| CloudError::Other(format!("the reply has no {name} header")))
}

fn number<T: std::str::FromStr>(resp: &Response, name: &str) -> Result<T, CloudError> {
    header(resp, name)?
        .parse()
        .map_err(|_| CloudError::Other(format!("a malformed {name} header")))
}

impl CloudBackend for HttpBackend {
    fn id(&self) -> String {
        format!("http:{}/players/{}", self.base, self.creds.player)
    }

    fn capabilities(&self) -> Capabilities {
        self.caps
    }

    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError> {
        #[derive(Deserialize)]
        struct Listing {
            saves: Vec<WireSlot>,
        }
        if !self.limits_read {
            self.read_limits()?;
        }
        let listing: Listing = json(self.send("GET", &saves_path(game, None)?, &[], None)?)?;
        Ok(listing.saves.into_iter().map(RemoteSlot::from).collect())
    }

    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        let mut resp = self.send("GET", &saves_path(game, Some(slot))?, &[], None)?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        let version = header(&resp, "ETag")?.trim_matches('"').to_owned();
        let meta = SlotMeta {
            content_hash: header(&resp, "X-Content-Hash")?.to_owned(),
            saved_at_ms: number(&resp, "X-Saved-At")?,
            tick: number(&resp, "X-Tick")?,
            size: 0,
            tombstone: header(&resp, "X-Tombstone").is_ok_and(|v| v == "1"),
        };
        let bytes = read_bytes(&mut resp)?;
        let meta = SlotMeta {
            size: bytes.len() as u64,
            ..meta
        };
        Ok(Some((
            RemoteSlot {
                slot: slot.to_owned(),
                version: Version(version),
                meta,
            },
            bytes,
        )))
    }

    fn upload(
        &mut self,
        game: &str,
        slot: &str,
        bytes: &[u8],
        meta: &SlotMeta,
        expect: &Expect,
    ) -> Result<RemoteSlot, CloudError> {
        let condition = match expect {
            Expect::Absent => ("If-None-Match", "*".to_owned()),
            Expect::Version(v) => ("If-Match", format!("\"{}\"", v.0)),
        };
        let headers = [
            condition,
            ("X-Content-Hash", meta.content_hash.clone()),
            ("X-Saved-At", meta.saved_at_ms.to_string()),
            ("X-Tick", meta.tick.to_string()),
            (
                "X-Tombstone",
                if meta.tombstone { "1" } else { "0" }.to_owned(),
            ),
            ("Content-Type", "application/octet-stream".to_owned()),
        ];
        let resp = self.send("PUT", &saves_path(game, Some(slot))?, &headers, Some(bytes))?;
        json::<WireSlot>(resp).map(RemoteSlot::from)
    }

    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError> {
        let resp = self.send(
            "DELETE",
            &saves_path(game, Some(slot))?,
            &[("If-Match", format!("\"{}\"", expect.0))],
            None,
        )?;
        match resp.status().as_u16() {
            404 => Err(CloudError::Conflict { current: None }),
            _ => Ok(()),
        }
    }
}
