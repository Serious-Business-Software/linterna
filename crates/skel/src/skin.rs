//! The skin set (rule 9): which skin's attachment a slot shows.

use crate::data::{Attachment, SkeletonData};

impl SkeletonData {
    /// The attachment `name` on `slot` through the skin set `skins` (indices of named skins, in the order they were
    /// added): the last skin that has it wins, then `default`. Returns the skin's index with it; `None` when no skin
    /// in the set has it, which shows nothing. An index past the skins is skipped.
    pub fn resolve(&self, skins: &[u16], slot: u16, name: &str) -> Option<(u16, &Attachment)> {
        let key = (slot, name.to_string());
        skins.iter().rev().chain(&[0]).find_map(|&s| {
            let skin = self.skins.get(usize::from(s))?;
            Some((s, skin.attachments.get(&key)?))
        })
    }
}
