//! The process-wide name table for deserializing skeletons (rule 26). Registration is idempotent and keyed by name
//! and fingerprint, which covers the sprite binding (rule 4). Lookups are read-only and never part of a tick's
//! result, so they cannot affect determinism.

use crate::error::SkelError;
use crate::skeleton::SkeletonId;
use std::sync::{Mutex, MutexGuard};

static REGISTRY: Mutex<Vec<SkeletonId>> = Mutex::new(Vec::new());

fn table() -> MutexGuard<'static, Vec<SkeletonId>> {
    // The table holds only `Copy` ids, so a panic elsewhere cannot leave it half written.
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Makes `data` findable by its name and fingerprint. Registering the same skeleton again does nothing.
pub fn register(data: SkeletonId) {
    let mut table = table();
    if !table.contains(&data) {
        table.push(data);
    }
}

/// The registered skeleton named `name` with `fingerprint`; failing that, the one registered skeleton with that
/// name, so a save survives an edited skeleton or a reordered atlas. Refuses a name with none or with several.
pub fn lookup(name: &str, fingerprint: u64) -> Result<SkeletonId, SkelError> {
    let table = table();
    let named: Vec<SkeletonId> = table
        .iter()
        .copied()
        .filter(|s| s.data().name == name)
        .collect();
    if let Some(exact) = named.iter().find(|s| s.data().fingerprint == fingerprint) {
        return Ok(*exact);
    }
    let reason = match named.as_slice() {
        [one] => return Ok(*one),
        [] => "no skeleton of that name is registered".to_string(),
        many => format!(
            "{} skeletons of that name are registered, none with fingerprint {fingerprint}",
            many.len()
        ),
    };
    Err(SkelError::Lookup {
        name: name.to_string(),
        reason,
    })
}
