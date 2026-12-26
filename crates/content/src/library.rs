//! Resolving a recorded manifest back into a content set, or saying exactly why not (contract rule 13).

use crate::prelude::*;
use crate::{ContentManifest, ContentSet, Limits, MODS_RUNTIME, Pack, PackHash};
use alloc::collections::BTreeMap;

/// Why a recorded manifest and the available content differ. Its message is one plain sentence.
#[derive(thiserror::Error, Clone, Debug, PartialEq, Eq)]
pub enum Mismatch {
    #[error("pack {id} {version} (sha256 {}) is not available", short(hash))]
    Missing {
        id: String,
        version: String,
        hash: String,
    },
    #[error(
        "pack {id} was recorded with sha256 {} but the available one is {}",
        short(recorded),
        short(found)
    )]
    Changed {
        id: String,
        recorded: String,
        found: String,
    },
    #[error("pack {id} is loaded but was not part of the recording")]
    Extra { id: String },
    #[error("the packs were recorded in the order {} but are loaded as {}", recorded.join(", "), found.join(", "))]
    Order {
        recorded: Vec<String>,
        found: Vec<String>,
    },
    #[error(
        "the mods were recorded with runtime {} but this engine runs {}",
        show(recorded),
        show(current)
    )]
    Runtime {
        recorded: Option<String>,
        current: Option<String>,
    },
    #[error("the recorded packs do not form a valid set: {0}")]
    Invalid(String),
}

fn short(hash: &str) -> &str {
    hash.get(..12).unwrap_or(hash)
}

fn show(runtime: &Option<String>) -> &str {
    runtime.as_deref().unwrap_or("none")
}

/// The packs a host has available, by hash.
#[derive(Clone, Debug, Default)]
pub struct ContentLibrary {
    packs: BTreeMap<PackHash, Pack>,
}

impl ContentLibrary {
    pub fn new() -> ContentLibrary {
        ContentLibrary::default()
    }

    pub fn add(&mut self, pack: Pack) {
        self.packs.insert(pack.hash(), pack);
    }

    /// Every available pack with id `id`.
    pub fn get(&self, id: &str) -> Vec<&Pack> {
        self.packs.values().filter(|p| p.id() == id).collect()
    }

    /// The set `manifest` names: each recorded pack by its exact hash, in order. Never substitutes, reorders or drops.
    pub fn resolve(
        &self,
        game: &str,
        manifest: &ContentManifest,
        limits: &Limits,
    ) -> Result<ContentSet, Mismatch> {
        // Bounded before any work: a crafted manifest may list a pack many times.
        if manifest.packs.len() > limits.packs as usize {
            return Err(Mismatch::Invalid(format!(
                "the manifest lists {} packs, more than the limit of {}",
                manifest.packs.len(),
                limits.packs
            )));
        }
        let mut packs: Vec<Pack> = Vec::new();
        for r in &manifest.packs {
            if packs.iter().any(|p| p.id() == r.id) {
                return Err(Mismatch::Invalid(format!(
                    "the manifest lists pack {} twice",
                    r.id
                )));
            }
            let found = PackHash::from_hex(&r.hash).and_then(|h| self.packs.get(&h));
            match found {
                Some(p) if p.id() == r.id => packs.push(p.clone()),
                _ => {
                    return Err(match self.get(&r.id).first() {
                        Some(other) => Mismatch::Changed {
                            id: r.id.clone(),
                            recorded: r.hash.clone(),
                            found: other.hash().to_hex(),
                        },
                        None => Mismatch::Missing {
                            id: r.id.clone(),
                            version: r.version.clone(),
                            hash: r.hash.clone(),
                        },
                    });
                }
            }
        }
        let set =
            ContentSet::new(game, packs, limits).map_err(|e| Mismatch::Invalid(e.to_string()))?;
        compare(manifest, &set.manifest())?;
        Ok(set)
    }
}

/// The first difference between a recorded manifest and the manifest of what is loaded, in the order Missing,
/// Changed, Extra, Order, Runtime (rule 13).
pub fn compare(recorded: &ContentManifest, loaded: &ContentManifest) -> Result<(), Mismatch> {
    for r in &recorded.packs {
        match loaded.packs.iter().find(|l| l.id == r.id) {
            None => {
                return Err(Mismatch::Missing {
                    id: r.id.clone(),
                    version: r.version.clone(),
                    hash: r.hash.clone(),
                });
            }
            Some(l) if l.hash != r.hash => {
                return Err(Mismatch::Changed {
                    id: r.id.clone(),
                    recorded: r.hash.clone(),
                    found: l.hash.clone(),
                });
            }
            Some(_) => {}
        }
    }
    if let Some(l) = loaded
        .packs
        .iter()
        .find(|l| !recorded.packs.iter().any(|r| r.id == l.id))
    {
        return Err(Mismatch::Extra { id: l.id.clone() });
    }
    let ids = |m: &ContentManifest| m.packs.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
    if ids(recorded) != ids(loaded) {
        return Err(Mismatch::Order {
            recorded: ids(recorded),
            found: ids(loaded),
        });
    }
    let current = loaded
        .mods_runtime
        .as_ref()
        .map(|_| MODS_RUNTIME.to_string());
    if recorded.mods_runtime != current {
        return Err(Mismatch::Runtime {
            recorded: recorded.mods_runtime.clone(),
            current,
        });
    }
    Ok(())
}
