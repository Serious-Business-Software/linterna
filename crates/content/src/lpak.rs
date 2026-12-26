//! The `.lpak` container, version 1 (contract rule 7).

use crate::pack::Builder;
use crate::prelude::*;
use crate::{ContentError, Limits, LogicalPath, Pack, PackHash, PackManifest};
use alloc::sync::Arc;

const MAGIC: &[u8; 4] = b"LPAK";
/// The container version this engine reads and writes.
pub const LPAK_VERSION: u32 = 1;
const STORED: u8 = 0;
const DEFLATE: u8 = 1;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: u64, what: &str) -> Result<&'a [u8], ContentError> {
        let end = usize::try_from(n)
            .ok()
            .and_then(|n| self.at.checked_add(n))
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| bad(format!("the file ends inside {what}")))?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }
    fn u8(&mut self, what: &str) -> Result<u8, ContentError> {
        Ok(self.take(1, what)?[0])
    }
    fn u16(&mut self, what: &str) -> Result<u16, ContentError> {
        Ok(u16::from_le_bytes(
            self.take(2, what)?.try_into().unwrap_or_default(),
        ))
    }
    fn u32(&mut self, what: &str) -> Result<u32, ContentError> {
        Ok(u32::from_le_bytes(
            self.take(4, what)?.try_into().unwrap_or_default(),
        ))
    }
    fn u64(&mut self, what: &str) -> Result<u64, ContentError> {
        Ok(u64::from_le_bytes(
            self.take(8, what)?.try_into().unwrap_or_default(),
        ))
    }
}

fn bad(problem: String) -> ContentError {
    ContentError::Container { problem }
}

struct Entry {
    path: LogicalPath,
    method: u8,
    size: u64,
    stored: u64,
    digest: [u8; 32],
}

impl Pack {
    /// Reads a `.lpak` file, refusing anything rule 7 does not allow, checking every limit before it allocates and
    /// every file's digest after it inflates.
    pub fn from_lpak(bytes: &[u8], limits: &Limits) -> Result<Pack, ContentError> {
        let mut r = Reader { bytes, at: 0 };
        if r.take(4, "the magic number").ok() != Some(&MAGIC[..]) {
            return Err(bad("it does not start with LPAK".into()));
        }
        let version = r.u32("the version")?;
        if version != LPAK_VERSION {
            return Err(bad(format!(
                "made for a newer Linterna (container version {version}, this one reads {LPAK_VERSION})"
            )));
        }
        let manifest_len = r.u32("the manifest length")?;
        if manifest_len > limits.manifest_bytes {
            return Err(ContentError::TooLarge {
                what: "pack.json".into(),
                limit: u64::from(limits.manifest_bytes),
            });
        }
        let manifest = PackManifest::parse(
            r.take(u64::from(manifest_len), "the manifest")?,
            "lpak",
            limits,
        )?;
        let mut builder = Builder::new(&manifest.id, limits);
        let count = r.u32("the file count")?;
        if count > limits.files {
            return Err(ContentError::TooLarge {
                what: format!("pack {}: the file count", manifest.id),
                limit: u64::from(limits.files),
            });
        }
        let mut entries: Vec<Entry> = Vec::new();
        // Running sums of the table, checked before any data is read or inflated.
        let (mut declared, mut stored_total) = (0u64, 0u64);
        for _ in 0..count {
            let len = r.u16("a path length")?;
            let text = core::str::from_utf8(r.take(u64::from(len), "a path")?)
                .map_err(|_| bad("a path is not UTF-8".into()))?;
            let path = LogicalPath::new(text)?;
            if entries.last().is_some_and(|last| last.path >= path) {
                return Err(bad(format!("{path} is out of order or repeated")));
            }
            let method = r.u8("a method")?;
            let size = r.u64("a size")?;
            let stored = r.u64("a stored length")?;
            let digest: [u8; 32] = r.take(32, "a digest")?.try_into().unwrap_or_default();
            if method != STORED && method != DEFLATE {
                return Err(bad(format!("{path} uses unknown method {method}")));
            }
            if method == STORED && stored != size {
                return Err(bad(format!(
                    "{path} is stored with a length that differs from its size"
                )));
            }
            builder.admit(&path, size)?;
            declared = declared.saturating_add(size);
            if declared > limits.pack_bytes {
                return Err(ContentError::TooLarge {
                    what: format!("pack {}: its files together", manifest.id),
                    limit: limits.pack_bytes,
                });
            }
            stored_total = stored_total.saturating_add(stored);
            entries.push(Entry {
                path,
                method,
                size,
                stored,
                digest,
            });
        }
        let left = (bytes.len() - r.at) as u64;
        if stored_total < left {
            return Err(bad("there are bytes after the last file".into()));
        }
        if stored_total > left {
            return Err(bad(format!(
                "the file table stores {stored_total} bytes of data but {left} follow it"
            )));
        }
        for e in entries {
            let raw = r.take(e.stored, &format!("the data of {}", e.path))?;
            let data: Arc<[u8]> = if e.method == STORED {
                Arc::from(raw)
            } else {
                let limit = usize::try_from(e.size).unwrap_or(usize::MAX);
                let out = miniz_oxide::inflate::decompress_to_vec_with_limit(raw, limit)
                    .map_err(|_| bad(format!("{} does not inflate to its size", e.path)))?;
                if out.len() as u64 != e.size {
                    return Err(bad(format!("{} does not inflate to its size", e.path)));
                }
                Arc::from(out)
            };
            if PackHash::of(&data).0 != e.digest {
                return Err(ContentError::Hash {
                    path: e.path.to_string(),
                });
            }
            builder.add(e.path, data)?;
        }
        if r.at != bytes.len() {
            return Err(bad("there are bytes after the last file".into()));
        }
        builder.finish(manifest)
    }

    /// Writes the pack as a `.lpak` file: files in path order, each deflated (level 6) when `compress` is set and
    /// that makes it smaller, otherwise stored.
    pub fn to_lpak(&self, compress: bool) -> Vec<u8> {
        let manifest = serde_json::to_vec(self.manifest()).expect("a manifest always serializes");
        let mut head = Vec::new();
        let mut data = Vec::new();
        head.extend_from_slice(MAGIC);
        head.extend_from_slice(&LPAK_VERSION.to_le_bytes());
        head.extend_from_slice(&(manifest.len() as u32).to_le_bytes());
        head.extend_from_slice(&manifest);
        head.extend_from_slice(&(self.files().len() as u32).to_le_bytes());
        for (path, file) in self.files() {
            let packed = compress
                .then(|| miniz_oxide::deflate::compress_to_vec(&file.bytes, 6))
                .filter(|p| p.len() < file.bytes.len());
            let (method, stored): (u8, &[u8]) = match &packed {
                Some(p) => (DEFLATE, p),
                None => (STORED, &file.bytes),
            };
            head.extend_from_slice(&(path.as_str().len() as u16).to_le_bytes());
            head.extend_from_slice(path.as_str().as_bytes());
            head.push(method);
            head.extend_from_slice(&(file.bytes.len() as u64).to_le_bytes());
            head.extend_from_slice(&(stored.len() as u64).to_le_bytes());
            head.extend_from_slice(&file.digest.0);
            data.extend_from_slice(stored);
        }
        head.extend_from_slice(&data);
        head
    }
}
