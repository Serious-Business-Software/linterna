//! Signing a device up and linking more: the first device registers a new player; a signed-in device shows a short
//! code, which another device joins with. A device's credentials stay in the game's own save store, in a reserved
//! slot that sync never sends anywhere.

use crate::{Credentials, HttpBackend, json};
use cloud_saves::CloudError;
use game::save::SaveStore;
use serde::{Deserialize, Serialize};

/// The reserved local slot that holds this device's server address and credentials.
pub const AUTH_SLOT: &str = "linterna-cloud-auth";

/// A code that links another device to this player, until it expires.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LinkCode {
    pub code: String,
    /// When the code stops working, in milliseconds since the Unix epoch.
    pub expires_at_ms: u64,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    url: String,
    #[serde(flatten)]
    creds: Credentials,
}

impl HttpBackend {
    /// Registers a new player at the server at `url` with this as its first device, and keeps the credentials in
    /// `store`. If finishing sign-in fails after the server creates the device, this makes a best-effort request to
    /// revoke it before returning the original error.
    pub fn register(url: &str, store: &mut impl SaveStore) -> Result<HttpBackend, CloudError> {
        HttpBackend::sign_in(url, "/v1/players", "{}".into(), store)
    }

    /// Links this device to the player that showed `code` (see [`HttpBackend::link_code`]), and keeps the
    /// credentials in `store`. A wrong or expired code is `Unauthorized`. If finishing sign-in fails after the
    /// server creates the device, this makes a best-effort request to revoke it before returning the original error.
    pub fn join(
        url: &str,
        code: &str,
        store: &mut impl SaveStore,
    ) -> Result<HttpBackend, CloudError> {
        let body = serde_json::json!({ "code": code.trim() }).to_string();
        HttpBackend::sign_in(url, "/v1/devices", body, store)
    }

    /// The device signed in earlier in `store`, or `None`. Makes no request, so it works offline.
    pub fn signed_in(store: &impl SaveStore) -> Result<Option<HttpBackend>, CloudError> {
        let Some(text) = store.read(AUTH_SLOT).map_err(CloudError::Other)? else {
            return Ok(None);
        };
        let saved: Saved = serde_json::from_str(&text)
            .map_err(|e| CloudError::Other(format!("the saved sign-in is damaged: {e}")))?;
        HttpBackend::offline(&saved.url, saved.creds).map(Some)
    }

    /// A short-lived code another device joins this player with.
    pub fn link_code(&self) -> Result<LinkCode, CloudError> {
        json(self.send("POST", "/v1/link-codes", &[], Some(b"{}"))?)
    }

    /// Forgets this device here, then asks the server to revoke its token (which fails offline; the device is
    /// signed out here either way).
    pub fn sign_out(self, store: &mut impl SaveStore) -> Result<(), CloudError> {
        store.remove(AUTH_SLOT).map_err(CloudError::Other)?;
        self.revoke()
    }

    fn revoke(&self) -> Result<(), CloudError> {
        let path = format!("/v1/devices/{}", crate::plain(&self.creds.device)?);
        self.send("DELETE", &path, &[], None).map(drop)
    }

    fn finish_sign_in(
        backend: &mut HttpBackend,
        store: &mut impl SaveStore,
    ) -> Result<(), CloudError> {
        backend.read_limits()?;
        let saved = Saved {
            url: backend.base.clone(),
            creds: backend.creds.clone(),
        };
        let text = serde_json::to_string(&saved).map_err(|e| CloudError::Other(e.to_string()))?;
        store.write(AUTH_SLOT, &text).map_err(CloudError::Other)
    }

    fn sign_in(
        url: &str,
        path: &str,
        body: String,
        store: &mut impl SaveStore,
    ) -> Result<HttpBackend, CloudError> {
        let blank = Credentials {
            player: String::new(),
            device: String::new(),
            token: String::new(),
        };
        let anonymous = HttpBackend::offline(url, blank)?;
        let json_body = [("Content-Type", "application/json".to_owned())];
        let creds: Credentials =
            json(anonymous.send("POST", path, &json_body, Some(body.as_bytes()))?)?;
        let mut backend = HttpBackend::offline(url, creds)?;
        if let Err(err) = HttpBackend::finish_sign_in(&mut backend, store) {
            let _ = backend.revoke();
            return Err(err);
        }
        Ok(backend)
    }
}
