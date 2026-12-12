//! What a slot holds, as sync sees it: a sound save with its content hash, or a tombstone. Nothing that fails these
//! checks is ever uploaded or allowed to replace a local save.

use crate::{RemoteSlot, SlotMeta};
use game::save::{SaveFile, seal, sealed_hash};
use serde_json::Value;

/// The `format` of a tombstone document, which stands in a backend for a deleted save.
pub const TOMBSTONE_FORMAT: &str = "linterna-tombstone";

/// A slot's content: a save with its content hash, or nothing (deleted, or never there).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Save(String),
    Deleted,
}

/// The tombstone that deletes `slot` of `game`, and its metadata.
pub fn tombstone(game: &str, slot: &str, deleted_at_ms: u64) -> (String, SlotMeta) {
    let body = serde_json::json!({
        "format": TOMBSTONE_FORMAT,
        "game": game,
        "slot": slot,
        "deleted_at_ms": deleted_at_ms,
    });
    let text = seal(&body.to_string());
    let meta = SlotMeta {
        content_hash: sealed_hash(&text).unwrap_or_default().to_owned(),
        saved_at_ms: deleted_at_ms,
        tick: 0,
        size: text.len() as u64,
        tombstone: true,
    };
    (text, meta)
}

/// The metadata for uploading a local save of `game`, or why it must not be uploaded (it does not read as a save
/// of this game, or its checksum is wrong).
pub fn save_meta(game: &str, text: &str) -> Result<SlotMeta, String> {
    let file = SaveFile::from_json(text).map_err(|e| e.to_string())?;
    if file.game != game {
        return Err(format!("a save of {}, not {game}", file.game));
    }
    let hash = sealed_hash(text).ok_or("the checksum is missing")?;
    Ok(SlotMeta {
        content_hash: hash.to_owned(),
        saved_at_ms: file.saved_at_ms,
        tick: file.tick,
        size: text.len() as u64,
        tombstone: false,
    })
}

/// Checks downloaded bytes against the slot `download` returned with them: a sound save of `game`, or a sealed
/// tombstone for it, whose content hash is the one the backend recorded.
pub fn verify(game: &str, remote: &RemoteSlot, bytes: &[u8]) -> Result<Content, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "not text".to_string())?;
    let (hash, content) = if remote.meta.tombstone {
        let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let ours = value.get("format").and_then(Value::as_str) == Some(TOMBSTONE_FORMAT)
            && value.get("game").and_then(Value::as_str) == Some(game);
        let hash = sealed_hash(text)
            .filter(|_| ours)
            .ok_or("not a sound tombstone of this game")?;
        (hash.to_owned(), Content::Deleted)
    } else {
        let hash = save_meta(game, text)?.content_hash;
        (hash.clone(), Content::Save(hash))
    };
    if hash != remote.meta.content_hash {
        return Err("its content does not match what the cloud recorded".into());
    }
    Ok(content)
}
