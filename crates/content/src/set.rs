//! Content sets: the ordered packs a session runs with, and the manifest replays and saves record (contract rules 9
//! to 12).

use crate::{ContentError, Limits, LogicalPath, ModEntry, Pack};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::sync::{Arc, LazyLock, Mutex};

/// The mod runtime identity: the host ABI version and the pinned interpreter (rules 12 and 23). The `mods` crate's
/// `RUNTIME` must equal it.
pub const MODS_RUNTIME: &str = "abi1+wasmi2.0.6+cfg2";

/// What a replay or a save records about its content: each pack in load order, and the mod runtime when any pack
/// declares a mod.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentManifest {
    pub packs: Vec<ContentRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mods_runtime: Option<String>,
}

/// One pack of a manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentRef {
    pub id: String,
    pub version: String,
    /// 64 lowercase hex digits of the pack hash.
    pub hash: String,
}

type Cache = Mutex<Vec<Arc<dyn Any + Send + Sync>>>;

struct Inner {
    packs: Vec<Pack>,
    cache: Cache,
}

/// The packs a session runs with, in load order. Immutable; clones share it.
#[derive(Clone)]
pub struct ContentSet {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for ContentSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ContentSet").field(&self.manifest()).finish()
    }
}

impl Default for ContentSet {
    fn default() -> ContentSet {
        ContentSet::empty()
    }
}

impl ContentSet {
    /// No packs: what every session without content runs with. A clone of one shared value, so it never allocates.
    pub fn empty() -> ContentSet {
        static EMPTY: LazyLock<ContentSet> = LazyLock::new(|| ContentSet {
            inner: Arc::new(Inner {
                packs: Vec::new(),
                cache: Mutex::new(Vec::new()),
            }),
        });
        EMPTY.clone()
    }

    /// The shared empty set, by reference.
    pub fn empty_ref() -> &'static ContentSet {
        static EMPTY: LazyLock<ContentSet> = LazyLock::new(ContentSet::empty);
        &EMPTY
    }

    /// Whether two sets are the same shared value.
    pub fn ptr_eq(&self, other: &ContentSet) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// The packs for game `game` in load order, refusing a pack for another game, a repeated id, a requirement not
    /// loaded earlier and more packs than the limit (rule 9).
    pub fn new(game: &str, packs: Vec<Pack>, limits: &Limits) -> Result<ContentSet, ContentError> {
        let set = |problem: String| Err(ContentError::Set { problem });
        if packs.len() > limits.packs as usize {
            return set(format!("more than {} packs", limits.packs));
        }
        let mods: usize = packs.iter().map(|p| p.manifest().mods.len()).sum();
        if mods > limits.set_mods as usize {
            return set(format!("more than {} mods", limits.set_mods));
        }
        let bytes = packs.iter().fold(0u64, |n, p| n.saturating_add(p.bytes()));
        if bytes > limits.set_bytes {
            return Err(ContentError::TooLarge {
                what: "the content set's files together".into(),
                limit: limits.set_bytes,
            });
        }
        for (i, p) in packs.iter().enumerate() {
            let m = p.manifest();
            if m.game != game {
                return set(format!(
                    "pack {} is for game {:?}, not {game:?}",
                    m.id, m.game
                ));
            }
            if packs[..i].iter().any(|o| o.id() == m.id) {
                return set(format!("pack {} is loaded twice", m.id));
            }
            if let Some(r) = m
                .requires
                .iter()
                .find(|r| !packs[..i].iter().any(|o| o.id() == r.as_str()))
            {
                return set(format!(
                    "pack {} requires pack {r}, which must load before it",
                    m.id
                ));
            }
        }
        Ok(ContentSet {
            inner: Arc::new(Inner {
                packs,
                cache: Mutex::new(Vec::new()),
            }),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.inner.packs.is_empty()
    }

    pub fn packs(&self) -> &[Pack] {
        &self.inner.packs
    }

    /// Every pack's id, version and hash in load order (rule 12).
    pub fn manifest(&self) -> ContentManifest {
        let packs = self.packs();
        ContentManifest {
            packs: packs
                .iter()
                .map(|p| ContentRef {
                    id: p.id().to_string(),
                    version: p.manifest().version.clone(),
                    hash: p.hash().to_hex(),
                })
                .collect(),
            mods_runtime: packs
                .iter()
                .any(|p| !p.manifest().mods.is_empty())
                .then(|| MODS_RUNTIME.to_string()),
        }
    }

    /// The pack `file(path)` comes from: the last in the order that has `path` (rule 10).
    pub fn source(&self, path: &str) -> Option<&Pack> {
        self.packs().iter().rev().find(|p| p.file(path).is_some())
    }

    /// The bytes at `path` from the last pack in the order that has it.
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.source(path).and_then(|p| p.file(path))
    }

    /// Every logical path under the directory `prefix` (`""` for all) across every pack, sorted, each once.
    pub fn list(&self, prefix: &str) -> Vec<&LogicalPath> {
        let mut out: Vec<&LogicalPath> = self
            .packs()
            .iter()
            .flat_map(|p| p.paths())
            .filter(|p| p.is_under(prefix))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// `file(path)` as UTF-8 text; `Ok(None)` when no pack has it.
    pub fn text(&self, path: &str) -> Result<Option<&str>, ContentError> {
        let Some(pack) = self.source(path) else {
            return Ok(None);
        };
        let bytes = pack.file(path).unwrap_or_default();
        std::str::from_utf8(bytes)
            .map(Some)
            .map_err(|e| ContentError::Parse {
                pack: pack.id().to_string(),
                path: path.to_string(),
                problem: format!("not UTF-8 text: {e}"),
            })
    }

    /// `file(path)` parsed as JSON into `T`; `Ok(None)` when no pack has it.
    pub fn json<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, ContentError> {
        let Some(text) = self.text(path)? else {
            return Ok(None);
        };
        serde_json::from_str(text)
            .map(Some)
            .map_err(|e| ContentError::Parse {
                pack: self
                    .source(path)
                    .map(|p| p.id().to_string())
                    .unwrap_or_default(),
                path: path.to_string(),
                problem: e.to_string(),
            })
    }

    /// Every mod in load order: the index of its pack, its entry and its module bytes.
    pub fn mods(&self) -> Vec<(usize, &ModEntry, &[u8])> {
        let mut out = Vec::new();
        for (i, p) in self.packs().iter().enumerate() {
            for m in &p.manifest().mods {
                out.push((i, m, p.file(m.module.as_str()).unwrap_or_default()));
            }
        }
        out
    }

    /// A value of type `T` computed once from this set and shared by every clone (rule 11). `make` must be a pure
    /// function of the set.
    pub fn cached<T: Any + Send + Sync>(&self, make: impl FnOnce(&ContentSet) -> T) -> Arc<T> {
        let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = cache.iter().find_map(|v| v.clone().downcast::<T>().ok()) {
            return found;
        }
        let made = Arc::new(make(self));
        cache.push(made.clone());
        made
    }
}
