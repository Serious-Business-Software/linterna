//! A pack in memory: its manifest, its files and its hash (contract rules 1 to 6).

use crate::hash::pack_hash;
use crate::{ContentError, Limits, LogicalPath, PackHash, PackManifest};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One file of a pack: its bytes and their digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct File {
    pub(crate) bytes: Arc<[u8]>,
    pub(crate) digest: PackHash,
}

/// A loaded pack. Cheap to clone: the file bytes are shared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pack {
    manifest: PackManifest,
    files: BTreeMap<LogicalPath, File>,
    hash: PackHash,
}

impl Pack {
    /// A pack from `pack.json` text and `(logical path, bytes)` pairs in any order. `name` labels errors before the
    /// manifest's id is known, such as the folder or file name.
    pub fn from_files(
        name: &str,
        manifest_json: &[u8],
        files: Vec<(String, Vec<u8>)>,
        limits: &Limits,
    ) -> Result<Pack, ContentError> {
        let manifest = PackManifest::parse(manifest_json, name, limits)?;
        let mut builder = Builder::new(&manifest.id, limits);
        for (path, bytes) in files {
            builder.add(LogicalPath::new(&path)?, Arc::from(bytes))?;
        }
        builder.finish(manifest)
    }

    pub fn manifest(&self) -> &PackManifest {
        &self.manifest
    }

    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn hash(&self) -> PackHash {
        self.hash
    }

    /// The bytes at `path`, if the pack has that file.
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        let path = LogicalPath::new(path).ok()?;
        self.files.get(&path).map(|f| &*f.bytes)
    }

    /// Every logical path, in byte order.
    pub fn paths(&self) -> impl Iterator<Item = &LogicalPath> {
        self.files.keys()
    }

    /// The bytes of every file together.
    pub fn bytes(&self) -> u64 {
        self.files.values().map(|f| f.bytes.len() as u64).sum()
    }

    pub(crate) fn files(&self) -> &BTreeMap<LogicalPath, File> {
        &self.files
    }
}

/// Collects files while checking the limits as they arrive (rule 4), then checks the manifest against them.
pub(crate) struct Builder<'a> {
    pack: String,
    limits: &'a Limits,
    total: u64,
    files: BTreeMap<LogicalPath, File>,
}

impl<'a> Builder<'a> {
    pub(crate) fn new(pack: &str, limits: &'a Limits) -> Builder<'a> {
        Builder {
            pack: pack.to_string(),
            limits,
            total: 0,
            files: BTreeMap::new(),
        }
    }

    /// Only the folder loader needs it, which does not exist on the web.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn limits(&self) -> &Limits {
        self.limits
    }

    /// Checks that one more file of `size` bytes at `path` fits, before its bytes are read.
    pub(crate) fn admit(&self, path: &LogicalPath, size: u64) -> Result<(), ContentError> {
        let too_large = |what: String, limit: u64| Err(ContentError::TooLarge { what, limit });
        if self.files.len() >= self.limits.files as usize {
            return too_large(
                format!("pack {}: the file count", self.pack),
                u64::from(self.limits.files),
            );
        }
        if size > self.limits.file_bytes {
            return too_large(
                format!("pack {}: {path}", self.pack),
                self.limits.file_bytes,
            );
        }
        if self.total.saturating_add(size) > self.limits.pack_bytes {
            return too_large(
                format!("pack {}: its files together", self.pack),
                self.limits.pack_bytes,
            );
        }
        if self.files.contains_key(path) {
            return Err(ContentError::Path {
                path: path.to_string(),
                problem: "appears twice in the pack".into(),
            });
        }
        Ok(())
    }

    pub(crate) fn add(&mut self, path: LogicalPath, bytes: Arc<[u8]>) -> Result<(), ContentError> {
        self.admit(&path, bytes.len() as u64)?;
        self.total += bytes.len() as u64;
        let digest = PackHash::of(&bytes);
        self.files.insert(path, File { bytes, digest });
        Ok(())
    }

    pub(crate) fn finish(self, manifest: PackManifest) -> Result<Pack, ContentError> {
        for m in &manifest.mods {
            let size = match self.files.get(&m.module) {
                Some(f) => f.bytes.len() as u64,
                None => {
                    return Err(ContentError::Manifest {
                        pack: manifest.id.clone(),
                        problem: format!("mod {}: the pack has no file {}", m.name, m.module),
                    });
                }
            };
            if size > self.limits.module_bytes {
                return Err(ContentError::TooLarge {
                    what: format!("pack {}: module {}", manifest.id, m.module),
                    limit: self.limits.module_bytes,
                });
            }
        }
        let hash = pack_hash(
            &manifest,
            self.files
                .iter()
                .map(|(p, f)| (p, f.bytes.len() as u64, f.digest)),
        );
        Ok(Pack {
            manifest,
            files: self.files,
            hash,
        })
    }
}
