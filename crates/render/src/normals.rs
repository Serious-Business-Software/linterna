//! Normal maps (CL contract decision 4 and rules 12 to 14): which images of an atlas have one, cached per atlas, and
//! the normal pass's shader.

use game::{Atlas, SpriteId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The normal pass for atlas sprites, glyphs and fills (rules 13 and 14): entry points `vs` (`Sprite`,
/// `SpriteRect`, glyphs and fills), `vs_transformed` (`SpriteEx`) and `fs`.
pub const NORMAL_ATLAS_WGSL: &str = include_str!("shaders/normal_atlas.wgsl");

/// The images of one atlas that have a normal map, by name, each with its normal map (`Atlas::normal_of`).
pub(crate) type NormalTable = Arc<HashMap<&'static str, SpriteId>>;

/// The normal maps of `atlas`, worked out once per atlas (rule 12: the renderer caches the mapping).
pub(crate) fn normal_table(atlas: &'static Atlas) -> NormalTable {
    static TABLES: Mutex<Vec<(usize, NormalTable)>> = Mutex::new(Vec::new());
    // Atlases are `'static`, so an address names one atlas for the life of the process.
    let key = std::ptr::from_ref(atlas) as usize;
    let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, table)) = tables.iter().find(|(k, _)| *k == key) {
        return table.clone();
    }
    let table: HashMap<&'static str, SpriteId> = atlas
        .sprites
        .iter()
        .filter_map(|s| s.name.strip_suffix("#normal"))
        .filter_map(|name| {
            let sprite = atlas.sprite(name)?;
            Some((sprite.name(), atlas.normal_of(sprite)?))
        })
        .collect();
    let table = Arc::new(table);
    tables.push((key, table.clone()));
    table
}
