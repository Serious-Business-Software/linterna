//! Web packaging polish: portal hooks, RFC 1952 `.gz` sidecars, and root-`index.html` PKZIP archives.
#![forbid(unsafe_code)]

use anyhow::{Context, Result, bail, ensure};
use builders::{Artifact, GameInfo, Release, Signing};
use std::fs;
use std::path::{Path, PathBuf};

const FLAG_UTF8: u16 = 0x0800;
const DOS_TIME: u16 = 0x0000;
const DOS_DATE: u16 = 0x0021; // 1980-01-01 00:00:00
const COMPRESSIBLE_EXTS: &[&str] = &["wasm", "js", "html", "css", "json", "svg"];

/// Validated `[package.metadata.linterna]` web packaging options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackageOptions {
    pub precompress: bool,
    pub zip: bool,
    pub portal: Option<&'static str>,
}

fn parse_portal(raw: &str) -> Result<&'static str> {
    match raw {
        "itch" => Ok("itch"),
        "discord" => Ok("discord"),
        "poki" => Ok("poki"),
        "crazygames" => Ok("crazygames"),
        other => bail!(
            "web_portal must be \"itch\", \"discord\", \"poki\", or \"crazygames\", not {other:?}"
        ),
    }
}

/// Parses and validates `web_precompress`, `web_zip`, and `web_portal` from `game`'s manifest.
pub fn parse_options(game: &GameInfo) -> Result<PackageOptions> {
    let flag = |k: &str| match game.setting(k) {
        None => Ok(false),
        Some(v) => v
            .as_bool()
            .with_context(|| format!("{k} must be a boolean")),
    };
    let portal = match game.setting("web_portal") {
        None => None,
        Some(v) => Some(parse_portal(
            v.as_str().context("web_portal must be a string")?,
        )?),
    };
    Ok(PackageOptions {
        precompress: flag("web_precompress")?,
        zip: flag("web_zip")?,
        portal,
    })
}

/// Applies portal hooks, optional `.gz` precompression, and optional `.zip` packaging to `site`.
pub fn package_site(
    game: &GameInfo,
    release: &Release,
    site: &Path,
    out: &Path,
) -> Result<Vec<Artifact>> {
    let opts = parse_options(game)?;
    if let Some(portal) = opts.portal {
        apply_portal(site, portal, release)?;
    }
    if opts.precompress {
        precompress_site(site)?;
    }
    let mut artifacts = vec![Artifact::new("site", "site", Signing::NotNeeded)];
    if opts.zip || matches!(opts.portal, Some("itch" | "poki" | "crazygames")) {
        let (name, ver, bld) = (game.name(), &release.version, release.build);
        let filename = match opts.portal {
            Some(p) => format!("{name}-{ver}-{bld}-web-{p}.zip"),
            None => format!("{name}-{ver}-{bld}-web.zip"),
        };
        write_site_zip(site, &out.join(&filename))?;
        artifacts.push(Artifact::new(filename, "zip", Signing::NotNeeded));
    }
    Ok(artifacts)
}

/// Applies portal-specific files and `index.html` hooks inside `site` idempotently.
pub fn apply_portal(site: &Path, portal: &str, release: &Release) -> Result<()> {
    ensure!(site.is_dir(), "site folder missing: {}", site.display());
    let snippet = match parse_portal(portal)? {
        "itch" => return Ok(()),
        "discord" => {
            let meta = serde_json::json!({
                "version": release.version, "build": release.build, "entry": "index.html",
            });
            fs::write(site.join("discord-activity.json"), format!("{meta}\n"))
                .context("writing discord-activity.json")?;
            "<meta name=\"linterna-portal\" content=\"discord\">\n\
             <script>window.linternaPortal = { name: \"discord\" };</script>"
        }
        "poki" => {
            "<meta name=\"linterna-portal\" content=\"poki\">\n\
             <script src=\"https://game-cdn.poki.com/scripts/v2/poki-sdk.js\"></script>\n\
             <script>window.linternaPortal = { name: \"poki\", \
             gameplayStart() { window.PokiSDK?.gameplayStart?.(); }, \
             gameplayStop() { window.PokiSDK?.gameplayStop?.(); }, \
             happyTime(v = 1) { window.PokiSDK?.happyTime?.(v); } };</script>"
        }
        "crazygames" => {
            "<meta name=\"linterna-portal\" content=\"crazygames\">\n\
             <script src=\"https://sdk.crazygames.com/crazygames-sdk-v3.js\"></script>\n\
             <script>window.linternaPortal = { name: \"crazygames\", \
             gameplayStart() { window.CrazyGames?.SDK?.game?.gameplayStart?.(); }, \
             gameplayStop() { window.CrazyGames?.SDK?.game?.gameplayStop?.(); }, \
             happyTime() { window.CrazyGames?.SDK?.game?.happytime?.(); } };</script>"
        }
        _ => unreachable!(),
    };
    let index = site.join("index.html");
    let html =
        fs::read_to_string(&index).with_context(|| format!("reading {}", index.display()))?;
    if html.contains("window.linternaPortal") {
        return Ok(());
    }
    let head = html
        .as_bytes()
        .windows(7)
        .position(|w| w.eq_ignore_ascii_case(b"</head>"));
    let updated = match head {
        Some(pos) => format!("{}{snippet}\n{}", &html[..pos], &html[pos..]),
        None => format!("{snippet}\n{html}"),
    };
    fs::write(&index, updated).with_context(|| format!("writing {}", index.display()))
}

/// Writes deterministic RFC 1952 `.gz` sidecars beside compressible assets in `site/` when smaller.
pub fn precompress_site(site: &Path) -> Result<()> {
    for (_, path) in collect_files(site)? {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !COMPRESSIBLE_EXTS
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
        {
            continue;
        }
        let raw = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let deflated = miniz_oxide::deflate::compress_to_vec(&raw, 6);
        let mut gz = Vec::with_capacity(18 + deflated.len());
        // RFC 1952: ID1, ID2, CM=deflate, FLG=0, MTIME=0 (4B), XFL=0, OS=Unix(3).
        gz.extend_from_slice(&[0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0x03]);
        gz.extend_from_slice(&deflated);
        put32(&mut gz, &[crc32(&raw), raw.len() as u32]);
        if gz.len() < raw.len() {
            let mut gz_os = path.as_os_str().to_os_string();
            gz_os.push(".gz");
            let gz_path = PathBuf::from(gz_os);
            fs::write(&gz_path, gz).with_context(|| format!("writing {}", gz_path.display()))?;
        }
    }
    Ok(())
}

/// Computes the standard IEEE 802.3 CRC-32 checksum of `bytes`.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// Writes a deterministic PKZIP archive of every file in `site/` with `index.html` at the root.
pub fn write_site_zip(site: &Path, dest: &Path) -> Result<()> {
    let files = collect_files(site)?;
    let count = u16::try_from(files.len()).context("zip exceeds 65535 entries")?;
    let mut buf = Vec::new();
    let mut records: Vec<(String, u16, u32, u32, u32, u32)> = Vec::with_capacity(files.len());

    for (name, path) in files {
        let raw = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let offset = u32::try_from(buf.len()).context("zip exceeds 4 GiB")?;
        let raw_len =
            u32::try_from(raw.len()).with_context(|| format!("{name:?} exceeds 4 GiB"))?;
        let name_len =
            u16::try_from(name.len()).with_context(|| format!("{name:?} exceeds 65535B"))?;
        let crc = crc32(&raw);
        let deflated = (!raw.is_empty()).then(|| miniz_oxide::deflate::compress_to_vec(&raw, 6));
        let (method, payload): (u16, &[u8]) = match deflated.as_deref() {
            Some(d) if d.len() < raw.len() => (8, d),
            _ => (0, &raw),
        };
        let comp_len = u32::try_from(payload.len()).context("compressed entry exceeds 4 GiB")?;

        put32(&mut buf, &[0x0403_4b50]);
        put16(&mut buf, &[20, FLAG_UTF8, method, DOS_TIME, DOS_DATE]);
        put32(&mut buf, &[crc, comp_len, raw_len]);
        put16(&mut buf, &[name_len, 0]);
        buf.extend_from_slice(name.as_bytes());
        buf.extend_from_slice(payload);
        records.push((name, method, crc, comp_len, raw_len, offset));
    }

    let cd_offset = u32::try_from(buf.len()).context("zip central dir exceeds 4 GiB")?;
    for (name, method, crc, comp_len, raw_len, offset) in &records {
        put32(&mut buf, &[0x0201_4b50]);
        put16(&mut buf, &[20, 20, FLAG_UTF8, *method, DOS_TIME, DOS_DATE]);
        put32(&mut buf, &[*crc, *comp_len, *raw_len]);
        put16(&mut buf, &[name.len() as u16, 0, 0, 0, 0]);
        put32(&mut buf, &[0, *offset]);
        buf.extend_from_slice(name.as_bytes());
    }
    let cd_size =
        u32::try_from(buf.len() - cd_offset as usize).context("zip central dir exceeds 4 GiB")?;
    put32(&mut buf, &[0x0605_4b50]);
    put16(&mut buf, &[0, 0, count, count]);
    put32(&mut buf, &[cd_size, cd_offset]);
    put16(&mut buf, &[0]);

    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    fs::write(dest, &buf).with_context(|| format!("writing {}", dest.display()))
}

fn collect_files(root: &Path) -> Result<Vec<(String, PathBuf)>> {
    ensure!(root.is_dir(), "site folder missing: {}", root.display());
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry?;
            let (path, ft) = (entry.path(), entry.file_type()?);
            ensure!(!ft.is_symlink(), "refusing symlink: {}", path.display());
            if ft.is_dir() {
                dirs.push(path);
            } else if ft.is_file() {
                let rel = path.strip_prefix(root).context("path outside site")?;
                let name = rel
                    .to_str()
                    .context("non-UTF-8 site path")?
                    .replace('\\', "/");
                let ok = !name.is_empty()
                    && !name.contains('\0')
                    && name
                        .split('/')
                        .all(|s| !s.is_empty() && s != "." && s != "..");
                ensure!(ok, "invalid site path {name:?}");
                files.push((name, path));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn put16(buf: &mut Vec<u8>, vals: &[u16]) {
    vals.iter()
        .for_each(|v| buf.extend_from_slice(&v.to_le_bytes()));
}

fn put32(buf: &mut Vec<u8>, vals: &[u32]) {
    vals.iter()
        .for_each(|v| buf.extend_from_slice(&v.to_le_bytes()));
}
