//! The `.skel.json` format (rule 2): reading, canonical writing, the fingerprint (rule 4) and sprite binding
//! (rule 29). Every number in the file is a JSON integer; unknown fields are errors.

use crate::anim::Animation;
use crate::data::{
    Attachment, BoneData, EventData, IkData, SkeletonData, Skin, SlotData, SpriteRef,
};
use crate::error::SkelError;
use game::{SpriteId, StateHasher};
use serde::{Deserialize, Serialize};

/// The format version this crate reads and writes.
pub const FORMAT_VERSION: u32 = 1;

/// The file's top level: the version, then the data in the seam's field order.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(default)]
    bones: Vec<BoneData>,
    #[serde(default)]
    slots: Vec<SlotData>,
    #[serde(default)]
    skins: Vec<Skin>,
    #[serde(default)]
    animations: Vec<Animation>,
    #[serde(default)]
    ik: Vec<IkData>,
    #[serde(default)]
    events: Vec<EventData>,
}

impl SkeletonData {
    /// Reads `.skel.json`, sorts the animations by name and computes the fingerprint. `known_sprite` decides which
    /// image names exist; sprites stay unbound.
    pub fn from_json(
        text: &str,
        known_sprite: &dyn Fn(&str) -> bool,
    ) -> Result<SkeletonData, SkelError> {
        let file: File = serde_json::from_str(text).map_err(|e| SkelError::Format {
            path: format!("line {}, column {}", e.line(), e.column()),
            reason: e.to_string(),
        })?;
        if file.version != FORMAT_VERSION {
            return Err(SkelError::Format {
                path: "version".to_string(),
                reason: format!("version {} is not {FORMAT_VERSION}", file.version),
            });
        }
        let mut data = SkeletonData {
            name: file.name,
            bones: file.bones,
            slots: file.slots,
            skins: file.skins,
            animations: file.animations,
            ik: file.ik,
            events: file.events,
            source: file.source,
            fingerprint: 0,
        };
        data.animations.sort_by(|a, b| a.name.cmp(&b.name));
        data.bake_curves();
        data.validate(known_sprite)?;
        data.fingerprint = data.compute_fingerprint();
        Ok(data)
    }

    /// The canonical text: fixed field order, no optional whitespace. `from_json(to_json(d))` equals `d`.
    pub fn to_json(&self) -> String {
        let file = File {
            version: FORMAT_VERSION,
            name: self.name.clone(),
            source: self.source.clone(),
            bones: self.bones.clone(),
            slots: self.slots.clone(),
            skins: self.skins.clone(),
            animations: self.animations.clone(),
            ik: self.ik.clone(),
            events: self.events.clone(),
        };
        serde_json::to_string(&file).unwrap_or_default()
    }

    /// Binds every sprite reference to the game's atlas, then recomputes the fingerprint. An unknown name is
    /// `SkelError::Sprite` and leaves the data unchanged.
    pub fn bind(&mut self, resolve: &dyn Fn(&str) -> Option<SpriteId>) -> Result<(), SkelError> {
        let mut found = Vec::new();
        for skin in &self.skins {
            for ((slot, name), attachment) in &skin.attachments {
                if let Some(sprite) = sprite_of(attachment) {
                    let id = resolve(&sprite.name).ok_or_else(|| SkelError::Sprite {
                        attachment: format!("{}/{slot}/{name}", skin.name),
                        name: sprite.name.clone(),
                    })?;
                    found.push(id);
                }
            }
        }
        let mut ids = found.into_iter();
        for skin in &mut self.skins {
            for attachment in skin.attachments.values_mut() {
                if let Some(sprite) = sprite_of_mut(attachment) {
                    sprite.id = ids.next();
                }
            }
        }
        self.fingerprint = self.compute_fingerprint();
        Ok(())
    }

    /// A hash of the canonical bytes, then each bound sprite's frame count and frame rectangles in order (rule 4).
    fn compute_fingerprint(&self) -> u64 {
        let mut h = StateHasher::new();
        let text = self.to_json();
        h.write_u32(text.len() as u32);
        for chunk in text.as_bytes().chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            h.write_u32(u32::from_le_bytes(word));
        }
        for skin in &self.skins {
            for id in skin.attachments.values().filter_map(|a| sprite_of(a)?.id) {
                h.write_u32(u32::from(id.frames()));
                for frame in 0..id.frames() {
                    let r = id
                        .rect(frame)
                        .map_or([0; 5], |r| [r.page, r.x, r.y, r.w, r.h]);
                    for word in r {
                        h.write_u32(u32::from(word));
                    }
                }
            }
        }
        let hash = h.finish();
        (u64::from(hash.a) << 32) | u64::from(hash.b)
    }
}

fn sprite_of(a: &Attachment) -> Option<&SpriteRef> {
    match a {
        Attachment::Region { sprite, .. } | Attachment::Mesh { sprite, .. } => Some(sprite),
        _ => None,
    }
}

fn sprite_of_mut(a: &mut Attachment) -> Option<&mut SpriteRef> {
    match a {
        Attachment::Region { sprite, .. } | Attachment::Mesh { sprite, .. } => Some(sprite),
        _ => None,
    }
}
