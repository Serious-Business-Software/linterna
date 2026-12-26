//! Deterministic pure-Rust Debian `.deb` binary package writer and Freedesktop `.desktop` renderer.

use crate::archive::{TarEntry, encode_tar_gz_bytes};
use anyhow::{Context, Result, bail, ensure};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Standard 8-byte PNG signature.
pub const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

const AR_MAGIC: &[u8; 8] = b"!<arch>\n";
const MAX_AR_SIZE: usize = 9_999_999_999;

/// Metadata for rendering a Freedesktop `.desktop` application entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopEntry<'a> {
    pub name: &'a str,
    pub exec: &'a str,
    pub icon: &'a str,
    pub categories: &'a str,
    pub comment: Option<&'a str>,
}

/// All inputs needed to build a deterministic Debian `.deb` binary package.
#[derive(Clone, Debug)]
pub struct DebSpec<'a> {
    pub package: &'a str,
    pub display_name: &'a str,
    pub version: &'a str,
    pub build: u32,
    pub target: &'a str,
    pub glibc: &'a str,
    pub app_id: &'a str,
    pub categories: &'a str,
    pub maintainer: &'a str,
    pub description: &'a str,
    pub binary: &'a [u8],
    pub version_json: &'a [u8],
    pub videos: &'a [(String, Vec<u8>)],
    pub icon_png: Option<&'a [u8]>,
    pub steam_app_id: Option<u32>,
}

/// Sanitizes a Cargo package name into a valid Debian package name (lowercase ASCII, digits, hyphens).
pub fn debian_package_name(raw: &str) -> Result<String> {
    ensure!(!raw.is_empty(), "Debian package name must not be empty");
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            c if c.is_ascii_alphanumeric() => out.push(c.to_ascii_lowercase()),
            '_' | '-' => out.push('-'),
            _ => bail!("invalid character {ch:?} in Debian package name {raw:?}"),
        }
    }
    ensure!(out.len() >= 2, "Debian package name {out:?} too short");
    let first = out.as_bytes()[0];
    ensure!(first.is_ascii_alphanumeric(), "invalid start in {out:?}");
    Ok(out)
}

/// Validates a reverse-DNS application ID (`>= 2` dot-separated segments of ASCII alnum/`_`/`-`).
pub fn validate_app_id(app_id: &str) -> Result<()> {
    let segs: Vec<&str> = app_id.split('.').collect();
    ensure!(segs.len() >= 2, "linux_app_id {app_id:?} needs >= 2 parts");
    let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    for seg in segs {
        ensure!(
            !seg.is_empty() && seg.bytes().all(ok),
            "linux_app_id {app_id:?} has invalid segment {seg:?}"
        );
    }
    Ok(())
}

/// Validates that `bytes` begins with the 8-byte PNG signature.
pub fn validate_png(bytes: &[u8]) -> Result<()> {
    ensure!(bytes.starts_with(&PNG_MAGIC), "linux_icon must be a PNG");
    Ok(())
}

/// Renders a valid Freedesktop `.desktop` file for `entry`.
pub fn render_desktop_entry(entry: &DesktopEntry<'_>) -> Result<String> {
    single_line("desktop Name", entry.name)?;
    single_line("desktop Exec", entry.exec)?;
    single_line("desktop Icon", entry.icon)?;
    validate_categories(entry.categories)?;
    if let Some(comment) = entry.comment {
        single_line("desktop Comment", comment)?;
    }

    let mut out = String::from("[Desktop Entry]\nType=Application\n");
    let _ = writeln!(out, "Name={}", entry.name);
    if let Some(comment) = entry.comment {
        let _ = writeln!(out, "Comment={comment}");
    }
    let _ = writeln!(out, "Exec={}", entry.exec);
    let _ = writeln!(out, "Icon={}", entry.icon);
    let _ = writeln!(out, "Categories={}", entry.categories);
    out.push_str("Terminal=false\n");
    Ok(out)
}

/// Encodes a deterministic Debian `.deb` (`ar` archive with `debian-binary`, `control.tar.gz`, `data.tar.gz`).
pub fn encode_deb(spec: &DebSpec<'_>) -> Result<Vec<u8>> {
    let deb_pkg = debian_package_name(spec.package)?;
    let arch = match spec.target {
        "x86_64-unknown-linux-gnu" => "amd64",
        "aarch64-unknown-linux-gnu" => "arm64",
        other => bail!("unsupported Debian target triple: {other}"),
    };
    validate_deb_version(spec.version)?;
    validate_glibc(spec.glibc)?;
    validate_app_id(spec.app_id)?;
    single_line("display_name", spec.display_name)?;
    single_line("linux_maintainer", spec.maintainer)?;
    single_line("linux_description", spec.description)?;
    validate_categories(spec.categories)?;
    ensure!(!spec.binary.is_empty(), "Debian package binary is empty");
    if let Some(icon) = spec.icon_png {
        validate_png(icon)?;
    }
    if let Some(id) = spec.steam_app_id {
        ensure!(id > 0, "steam_app_id must be a positive integer");
    }

    let launcher = format!("#!/bin/sh\nexec /usr/lib/{deb_pkg}/{deb_pkg} \"$@\"\n");
    let exec_path = format!("/usr/bin/{deb_pkg}");
    let desktop = render_desktop_entry(&DesktopEntry {
        name: spec.display_name,
        exec: &exec_path,
        icon: spec.app_id,
        categories: spec.categories,
        comment: Some(spec.description),
    })?;

    let entry = |path, bytes, mode| TarEntry { path, bytes, mode };
    let mut data_entries = vec![
        entry(
            format!("./usr/lib/{deb_pkg}/{deb_pkg}"),
            spec.binary.to_vec(),
            0o755,
        ),
        entry(
            format!("./usr/lib/{deb_pkg}/version.json"),
            spec.version_json.to_vec(),
            0o644,
        ),
        entry(format!("./usr/bin/{deb_pkg}"), launcher.into_bytes(), 0o755),
        entry(
            format!("./usr/share/applications/{}.desktop", spec.app_id),
            desktop.into_bytes(),
            0o644,
        ),
    ];
    for (rel, bytes) in spec.videos {
        let p = format!("./usr/lib/{deb_pkg}/videos/{rel}");
        data_entries.push(entry(p, bytes.clone(), 0o644));
    }
    if let Some(id) = spec.steam_app_id {
        let p = format!("./usr/lib/{deb_pkg}/steam_appid.txt");
        data_entries.push(entry(p, format!("{id}\n").into_bytes(), 0o644));
    }
    if let Some(icon) = spec.icon_png {
        let p = format!("./usr/share/icons/hicolor/256x256/apps/{}.png", spec.app_id);
        data_entries.push(entry(p, icon.to_vec(), 0o644));
    }

    let total_bytes: u64 = data_entries.iter().map(|e| e.bytes.len() as u64).sum();
    let installed_kib = total_bytes.div_ceil(1024).max(1);
    let control = format!(
        "Package: {deb_pkg}\n\
         Version: {}-{}\n\
         Architecture: {arch}\n\
         Maintainer: {}\n\
         Section: games\n\
         Priority: optional\n\
         Installed-Size: {installed_kib}\n\
         Depends: libc6 (>= {}), libasound2 | libasound2t64, libudev1\n\
         Description: {}\n {}\n",
        spec.version, spec.build, spec.maintainer, spec.glibc, spec.display_name, spec.description
    );

    let control_gz =
        encode_tar_gz_bytes(&[entry("./control".into(), control.into_bytes(), 0o644)])?;
    let data_gz = encode_tar_gz_bytes(&data_entries)?;

    let mut out = Vec::with_capacity(8 + 60 * 3 + 4 + control_gz.len() + data_gz.len() + 4);
    out.extend_from_slice(AR_MAGIC);
    write_ar_member(&mut out, "debian-binary", b"2.0\n")?;
    write_ar_member(&mut out, "control.tar.gz", &control_gz)?;
    write_ar_member(&mut out, "data.tar.gz", &data_gz)?;
    Ok(out)
}

/// Writes a deterministic `.deb` package built from `spec` to `dest`.
pub fn write_deb(dest: &Path, spec: &DebSpec<'_>) -> Result<()> {
    let bytes = encode_deb(spec)?;
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating package folder {}", parent.display()))?;
    }
    fs::write(dest, bytes).with_context(|| format!("writing Debian package {}", dest.display()))
}

fn write_ar_member(out: &mut Vec<u8>, name: &str, data: &[u8]) -> Result<()> {
    let valid_name =
        !name.is_empty() && name.len() <= 16 && name.bytes().all(|b| b.is_ascii_graphic());
    ensure!(valid_name, "invalid ar member name {name:?}");
    ensure!(data.len() <= MAX_AR_SIZE, "ar member {name} too large");
    let hdr = format!(
        "{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
        0,
        0,
        0,
        "100644",
        data.len()
    );
    debug_assert_eq!(hdr.len(), 60);
    out.extend_from_slice(hdr.as_bytes());
    out.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        out.push(b'\n');
    }
    Ok(())
}

fn validate_deb_version(version: &str) -> Result<()> {
    let ok = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-' | b'~');
    ensure!(
        !version.is_empty() && version.as_bytes()[0].is_ascii_digit() && version.bytes().all(ok),
        "invalid Debian version {version:?}"
    );
    Ok(())
}

fn validate_glibc(glibc: &str) -> Result<()> {
    let (maj, min) = glibc.split_once('.').context("invalid glibc version")?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    ensure!(digits(maj) && digits(min), "invalid glibc {glibc:?}");
    Ok(())
}

pub(crate) fn single_line(field: &str, value: &str) -> Result<()> {
    let clean = !value.trim().is_empty() && !value.chars().any(|c| matches!(c, '\r' | '\n' | '\0'));
    ensure!(clean, "{field} must be a non-empty single line");
    Ok(())
}

pub(crate) fn validate_categories(categories: &str) -> Result<()> {
    single_line("linux_categories", categories)?;
    let ok = categories.ends_with(';') && categories.split(';').any(|s| !s.is_empty());
    ensure!(ok, "linux_categories {categories:?} must end with `;`");
    Ok(())
}
