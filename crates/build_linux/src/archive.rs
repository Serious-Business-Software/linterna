//! Deterministic pure-Rust POSIX.1-1988 USTAR + RFC 1952 `.tar.gz` writer.

use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const BLOCK_SIZE: usize = 512;
const MAX_NAME_LEN: usize = 100;
const MAX_PREFIX_LEN: usize = 155;
const MAX_TAR_SIZE: u64 = 0o77_777_777_777;

/// One regular file stored in a `.tar.gz` archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TarEntry {
    /// Archive-relative path (backslashes are normalized to `/`).
    pub path: String,
    /// Raw file bytes.
    pub bytes: Vec<u8>,
    /// Unix permission bits (e.g. `0o755` for executables, `0o644` for data files).
    pub mode: u32,
}

/// Computes the IEEE 802.3 CRC-32 checksum of `bytes`.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Encodes `entries` (sorted by path) as a deterministic `.tar.gz` for a package manager: unlike an unpacking
/// `tar`, `dpkg` makes no folder that the archive does not list, so each one comes before what is in it.
pub fn encode_with_folders(entries: &[TarEntry]) -> Result<Vec<u8>> {
    encode(entries, true)
}

fn encode(entries: &[TarEntry], folders: bool) -> Result<Vec<u8>> {
    let mut prepared: Vec<(String, &TarEntry)> = Vec::with_capacity(entries.len());
    let mut seen = BTreeSet::new();
    for entry in entries {
        let normalized = normalize_path(&entry.path)?;
        let dedup_key = normalized.strip_prefix("./").unwrap_or(&normalized);
        ensure!(
            entry.mode <= 0o7777,
            "invalid Unix file mode {:#o} for {}",
            entry.mode,
            normalized
        );
        ensure!(
            seen.insert(dedup_key.to_string()),
            "duplicate archive entry path: {normalized}"
        );
        prepared.push((normalized, entry));
    }
    prepared.sort_by(|a, b| a.0.cmp(&b.0));

    let mut tar = Vec::new();
    let mut listed = BTreeSet::new();
    for (path, entry) in prepared {
        for (slash, _) in path.match_indices('/').filter(|_| folders) {
            if listed.insert(path[..slash].to_string()) {
                write_ustar_entry(&mut tar, &path[..slash], &[], 0o755, b'5')?;
            }
        }
        write_ustar_entry(&mut tar, &path, &entry.bytes, entry.mode, b'0')?;
    }
    // Two 512-byte zero blocks terminate a USTAR archive.
    tar.resize(tar.len() + BLOCK_SIZE * 2, 0);

    Ok(encode_gzip(&tar))
}

/// Writes a deterministic USTAR `.tar.gz` archive containing `entries` (sorted by normalized path) to `dest`.
pub fn write_tar_gz(dest: &Path, entries: &[TarEntry]) -> Result<()> {
    let gz = encode(entries, false)?;
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating archive folder {}", parent.display()))?;
    }
    fs::write(dest, gz).with_context(|| format!("writing archive {}", dest.display()))
}

fn normalize_path(raw: &str) -> Result<String> {
    ensure!(!raw.is_empty(), "archive entry path must not be empty");
    ensure!(
        !raw.contains('\0'),
        "archive entry path must not contain NUL bytes"
    );
    let normalized = raw.replace('\\', "/");
    let rest = normalized.strip_prefix("./").unwrap_or(&normalized);
    ensure!(
        !rest.is_empty() && !rest.starts_with('/') && !rest.ends_with('/'),
        "archive entry path must be relative without leading or trailing slash: {normalized}"
    );
    for part in rest.split('/') {
        ensure!(
            !part.is_empty() && part != "." && part != "..",
            "archive entry path has invalid component {part:?}: {normalized}"
        );
    }
    Ok(normalized)
}

fn split_ustar_path(path: &str) -> Result<(&str, &str)> {
    if path.len() <= MAX_NAME_LEN {
        return Ok(("", path));
    }
    let search_end = path.len().min(MAX_PREFIX_LEN + 1);
    if let Some(slash) = path.as_bytes()[..search_end]
        .iter()
        .rposition(|&b| b == b'/')
    {
        let prefix = &path[..slash];
        let name = &path[slash + 1..];
        if !prefix.is_empty()
            && prefix.len() <= MAX_PREFIX_LEN
            && !name.is_empty()
            && name.len() <= MAX_NAME_LEN
        {
            return Ok((prefix, name));
        }
    }
    bail!("archive path exceeds USTAR limits (155-byte prefix + 100-byte name): {path}");
}

fn write_ustar_entry(
    tar: &mut Vec<u8>,
    path: &str,
    bytes: &[u8],
    mode: u32,
    kind: u8,
) -> Result<()> {
    let size = u64::try_from(bytes.len()).context("archive entry size overflow")?;
    ensure!(
        size <= MAX_TAR_SIZE,
        "archive entry {path} exceeds USTAR 8 GiB limit ({size} bytes)"
    );
    let (prefix, name) = split_ustar_path(path)?;

    let mut header = [0u8; BLOCK_SIZE];
    header[..name.len()].copy_from_slice(name.as_bytes());
    // A folder's name ends in a slash by custom. Its kind says the same where there is no room.
    if kind == b'5' && name.len() < MAX_NAME_LEN {
        header[name.len()] = b'/';
    }
    write_octal(&mut header[100..108], u64::from(mode), 7);
    write_octal(&mut header[108..116], 0, 7);
    write_octal(&mut header[116..124], 0, 7);
    write_octal(&mut header[124..136], size, 11);
    write_octal(&mut header[136..148], 0, 11);
    header[148..156].fill(b' ');
    header[156] = kind;
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    write_octal(&mut header[329..337], 0, 7);
    write_octal(&mut header[337..345], 0, 7);
    header[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());

    let checksum: u32 = header.iter().map(|&b| u32::from(b)).sum();
    let chksum_str = format!("{checksum:06o}\0 ");
    header[148..156].copy_from_slice(chksum_str.as_bytes());

    tar.extend_from_slice(&header);
    tar.extend_from_slice(bytes);
    let rem = bytes.len() % BLOCK_SIZE;
    if rem != 0 {
        tar.resize(tar.len() + (BLOCK_SIZE - rem), 0);
    }
    Ok(())
}

fn write_octal(dest: &mut [u8], value: u64, digits: usize) {
    let text = format!("{value:0digits$o}\0");
    dest.copy_from_slice(text.as_bytes());
}

fn encode_gzip(tar: &[u8]) -> Vec<u8> {
    let deflated = miniz_oxide::deflate::compress_to_vec(tar, 6);
    let mut gz = Vec::with_capacity(10 + deflated.len() + 8);
    // RFC 1952 header: ID1, ID2, CM=deflate, FLG=0, MTIME=0 (4B), XFL=0, OS=Unix(3).
    gz.extend_from_slice(&[0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0x03]);
    gz.extend_from_slice(&deflated);
    gz.extend_from_slice(&crc32(tar).to_le_bytes());
    gz.extend_from_slice(&(tar.len() as u32).to_le_bytes());
    gz
}
