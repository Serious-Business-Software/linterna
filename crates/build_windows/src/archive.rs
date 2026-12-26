//! Deterministic pure-Rust PKZIP archive writer built on `miniz_oxide`.

use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const LOCAL_FILE_HEADER_SIG: u32 = 0x0403_4b50;
const CENTRAL_DIR_HEADER_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;
const VERSION_20: u16 = 20;
const FLAG_UTF8: u16 = 0x0800;
const METHOD_STORED: u16 = 0;
const METHOD_DEFLATE: u16 = 8;
/// Fixed MS-DOS modification time: 00:00:00.
const FIXED_DOS_TIME: u16 = 0x0000;
/// Fixed MS-DOS modification date: 1980-01-01.
const FIXED_DOS_DATE: u16 = 0x0021;

/// One file to store in a `.zip` archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipEntry {
    /// Archive-relative path (backslashes are normalized to `/`).
    pub path: String,
    /// Uncompressed file contents.
    pub bytes: Vec<u8>,
}

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// Computes the standard IEEE 802.3 CRC-32 checksum of `bytes`.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        let index = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[index];
    }
    !crc
}

/// Validates and normalizes an archive entry path to forward slashes.
fn normalize_path(raw: &str) -> Result<String> {
    ensure!(!raw.is_empty(), "zip entry path must not be empty");
    ensure!(
        !raw.contains('\0'),
        "zip entry path {raw:?} must not contain NUL bytes"
    );
    let normalized = raw.replace('\\', "/");
    ensure!(
        !normalized.starts_with('/') && !normalized.ends_with('/'),
        "zip entry path {raw:?} must be relative and name a file"
    );
    for (idx, segment) in normalized.split('/').enumerate() {
        ensure!(
            !segment.is_empty() && segment != "." && segment != "..",
            "zip entry path {raw:?} contains invalid path segment {segment:?}"
        );
        if idx == 0 {
            ensure!(
                !segment.contains(':'),
                "zip entry path {raw:?} must not contain a drive prefix"
            );
        }
    }
    ensure!(
        u16::try_from(normalized.len()).is_ok(),
        "zip entry path {raw:?} exceeds 65535 bytes"
    );
    Ok(normalized)
}

struct CentralRecord {
    name: String,
    method: u16,
    crc: u32,
    compressed_size: u32,
    uncompressed_size: u32,
    local_offset: u32,
}

/// Writes `entries` to a deterministic PKZIP archive at `dest`.
///
/// Entries are sorted by normalized `/`-separated path and stamped with fixed DOS metadata so
/// identical inputs always produce byte-identical archives.
pub fn write_zip(dest: &Path, entries: &[ZipEntry]) -> Result<()> {
    let entry_count = u16::try_from(entries.len())
        .context("zip archive exceeds maximum of 65535 entries (ZIP64 unsupported)")?;

    let mut normalized: Vec<(String, &[u8])> = Vec::with_capacity(entries.len());
    let mut seen = BTreeSet::new();
    for entry in entries {
        let path = normalize_path(&entry.path)?;
        ensure!(
            seen.insert(path.clone()),
            "duplicate zip entry path {path:?}"
        );
        normalized.push((path, entry.bytes.as_slice()));
    }
    normalized.sort_by(|a, b| a.0.cmp(&b.0));

    let mut buf = Vec::new();
    let mut records = Vec::with_capacity(normalized.len());

    for (name, raw) in normalized {
        let local_offset = u32::try_from(buf.len())
            .context("zip archive offset exceeds 4 GiB (ZIP64 unsupported)")?;
        let uncompressed_size = u32::try_from(raw.len())
            .with_context(|| format!("zip entry {name:?} exceeds 4 GiB"))?;
        let crc = crc32(raw);

        let deflated = if raw.is_empty() {
            Vec::new()
        } else {
            miniz_oxide::deflate::compress_to_vec(raw, 6)
        };
        let (method, payload): (u16, &[u8]) = if !raw.is_empty() && deflated.len() < raw.len() {
            (METHOD_DEFLATE, &deflated)
        } else {
            (METHOD_STORED, raw)
        };
        let compressed_size = u32::try_from(payload.len())
            .with_context(|| format!("compressed zip entry {name:?} exceeds 4 GiB"))?;
        let name_len = u16::try_from(name.len())
            .with_context(|| format!("zip entry name {name:?} exceeds 65535 bytes"))?;

        push_u32(&mut buf, LOCAL_FILE_HEADER_SIG);
        push_u16(&mut buf, VERSION_20);
        push_u16(&mut buf, FLAG_UTF8);
        push_u16(&mut buf, method);
        push_u16(&mut buf, FIXED_DOS_TIME);
        push_u16(&mut buf, FIXED_DOS_DATE);
        push_u32(&mut buf, crc);
        push_u32(&mut buf, compressed_size);
        push_u32(&mut buf, uncompressed_size);
        push_u16(&mut buf, name_len);
        push_u16(&mut buf, 0); // extra field length
        buf.extend_from_slice(name.as_bytes());
        buf.extend_from_slice(payload);

        records.push(CentralRecord {
            name,
            method,
            crc,
            compressed_size,
            uncompressed_size,
            local_offset,
        });
    }

    let cd_offset = u32::try_from(buf.len())
        .context("zip central directory offset exceeds 4 GiB (ZIP64 unsupported)")?;
    for rec in &records {
        let name_len = rec.name.len() as u16;
        push_u32(&mut buf, CENTRAL_DIR_HEADER_SIG);
        push_u16(&mut buf, VERSION_20); // version made by
        push_u16(&mut buf, VERSION_20); // version needed
        push_u16(&mut buf, FLAG_UTF8);
        push_u16(&mut buf, rec.method);
        push_u16(&mut buf, FIXED_DOS_TIME);
        push_u16(&mut buf, FIXED_DOS_DATE);
        push_u32(&mut buf, rec.crc);
        push_u32(&mut buf, rec.compressed_size);
        push_u32(&mut buf, rec.uncompressed_size);
        push_u16(&mut buf, name_len);
        push_u16(&mut buf, 0); // extra field length
        push_u16(&mut buf, 0); // comment length
        push_u16(&mut buf, 0); // disk number start
        push_u16(&mut buf, 0); // internal file attributes
        push_u32(&mut buf, 0); // external file attributes
        push_u32(&mut buf, rec.local_offset);
        buf.extend_from_slice(rec.name.as_bytes());
    }

    let cd_size = u32::try_from(buf.len() - cd_offset as usize)
        .context("zip central directory exceeds 4 GiB (ZIP64 unsupported)")?;

    push_u32(&mut buf, EOCD_SIG);
    push_u16(&mut buf, 0); // disk number
    push_u16(&mut buf, 0); // central directory start disk
    push_u16(&mut buf, entry_count);
    push_u16(&mut buf, entry_count);
    push_u32(&mut buf, cd_size);
    push_u32(&mut buf, cd_offset);
    push_u16(&mut buf, 0); // archive comment length

    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating parent directory {}", parent.display()))?;
    }
    fs::write(dest, &buf).with_context(|| format!("writing zip archive {}", dest.display()))?;
    Ok(())
}

fn push_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}
