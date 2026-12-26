//! Pack identity: SHA-256 over a pack's canonical form (contract rule 6).

use crate::prelude::*;
use crate::{LogicalPath, PackManifest};
use sha2::{Digest, Sha256};

/// A SHA-256 digest, written as 64 lowercase hex digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackHash(pub [u8; 32]);

impl PackHash {
    /// The digest of `bytes`.
    pub fn of(bytes: &[u8]) -> PackHash {
        PackHash(Sha256::digest(bytes).into())
    }

    /// 64 lowercase hex digits.
    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The first 12 hex digits, as tools show a hash.
    pub fn short(&self) -> String {
        self.to_hex()[..12].to_string()
    }

    /// Exactly 64 lowercase hex digits back into a digest.
    pub fn from_hex(text: &str) -> Option<PackHash> {
        if text.len() != 64
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        let mut out = [0u8; 32];
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(PackHash(out))
    }
}

impl core::fmt::Display for PackHash {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// The pack hash of a manifest and its files, each given with its size and the digest of its bytes, in path order.
pub fn pack_hash<'a>(
    manifest: &PackManifest,
    files: impl IntoIterator<Item = (&'a LogicalPath, u64, PackHash)>,
) -> PackHash {
    let mut h = Sha256::new();
    h.update(b"linterna-pack-1\n");
    let json = serde_json::to_vec(manifest).expect("a manifest always serializes");
    h.update((json.len() as u64).to_le_bytes());
    h.update(&json);
    for (path, size, digest) in files {
        h.update((path.as_str().len() as u16).to_le_bytes());
        h.update(path.as_str().as_bytes());
        h.update(size.to_le_bytes());
        h.update(digest.0);
    }
    PackHash(h.finalize().into())
}
