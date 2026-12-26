//! Pure-Rust compiler for Microsoft 32-bit binary `.res` files (`RT_VERSION`, `RT_ICON`,
//! `RT_GROUP_ICON`), consumable directly by `lld-link` and MSVC `link.exe` via `-C link-arg=...`.

use anyhow::{Context, Result, bail, ensure};
use std::fs;
use std::io::Cursor;
use std::path::Path;

const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Metadata and optional icon embedded into a Windows executable resource file.
#[derive(Clone, Debug)]
pub struct ResourceSpec<'a> {
    pub package: &'a str,
    pub product_name: &'a str,
    pub description: &'a str,
    pub company: &'a str,
    pub version: &'a str,
    pub build: u32,
    pub icon_path: Option<&'a Path>,
}

/// Compiles `spec` into a Microsoft 32-bit binary `.res` byte stream.
pub fn compile_res(spec: &ResourceSpec<'_>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    push_res(&mut out, (0, 0), (0, 0), &[])?;
    if let Some(icon_path) = spec.icon_path {
        let images = load_icon(icon_path)?;
        let count = u16::try_from(images.len()).context("too many icon entries")?;
        let mut grp = [0u16, 1, count]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        for (idx, (hdr, data)) in images.iter().enumerate() {
            let id = u16::try_from(idx + 1).context("icon resource ID overflow")?;
            let size = u32::try_from(data.len()).context("icon image exceeds 4 GiB")?;
            push_res(&mut out, (3, id), (0x1010, 0x0409), data)?;
            grp.extend(hdr);
            grp.extend(size.to_le_bytes());
            grp.extend(id.to_le_bytes());
        }
        push_res(&mut out, (14, 1), (0x1010, 0x0409), &grp)?;
    }
    push_res(&mut out, (16, 1), (0x0030, 0x0409), &build_version(spec)?)?;
    Ok(out)
}

/// Compiles `spec` and writes the `.res` file to `dest`, creating parent directories as needed.
pub fn write_res(dest: &Path, spec: &ResourceSpec<'_>) -> Result<()> {
    let bytes = compile_res(spec)?;
    if let Some(p) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(p).with_context(|| format!("creating {}", p.display()))?;
    }
    fs::write(dest, &bytes).with_context(|| format!("writing {}", dest.display()))
}

fn push_res(out: &mut Vec<u8>, id: (u16, u16), meta: (u16, u16), data: &[u8]) -> Result<()> {
    out.resize(out.len().next_multiple_of(4), 0);
    let size = u32::try_from(data.len()).context("Windows resource exceeds 4 GiB")?;
    out.extend([size, 32].into_iter().flat_map(u32::to_le_bytes));
    let hdr = [0xFFFF, id.0, 0xFFFF, id.1, 0, 0, meta.0, meta.1, 0, 0, 0, 0];
    out.extend(hdr.into_iter().flat_map(u16::to_le_bytes));
    out.extend_from_slice(data);
    out.resize(out.len().next_multiple_of(4), 0);
    Ok(())
}

fn load_icon(path: &Path) -> Result<Vec<([u8; 8], Vec<u8>)>> {
    let b = fs::read(path).with_context(|| format!("reading icon {}", path.display()))?;
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("ico") {
        parse_ico(&b, path)
    } else if ext.eq_ignore_ascii_case("png") {
        parse_png(&b, path)
    } else {
        bail!(
            "unsupported icon {} (expected .ico or .png)",
            path.display()
        )
    }
}

fn parse_ico(b: &[u8], path: &Path) -> Result<Vec<([u8; 8], Vec<u8>)>> {
    let p = path.display();
    let ok = b.len() >= 6 && u16_at(b, 0) == 0 && u16_at(b, 2) == 1 && u16_at(b, 4) > 0;
    ensure!(ok, "invalid .ico {p}: bad ICONDIR");
    let count = usize::from(u16_at(b, 4));
    let tbl = 6 + count * 16;
    ensure!(b.len() >= tbl, "invalid .ico {p}: short table");
    (0..count)
        .map(|i| {
            let o = 6 + i * 16;
            let (sz, off) = (u32_at(b, o + 8) as usize, u32_at(b, o + 12) as usize);
            let end = off.checked_add(sz).context("ico entry overflow")?;
            let in_range = sz > 0 && off >= tbl && end <= b.len();
            ensure!(in_range, "invalid .ico {p}: entry {i} out of bounds");
            let data = &b[off..end];
            let valid = data.starts_with(&PNG_MAGIC) || (data.len() >= 40 && u32_at(data, 0) >= 40);
            ensure!(valid, "invalid .ico {p}: corrupt entry {i}");
            let mut hdr = [0u8; 8];
            hdr.copy_from_slice(&b[o..o + 8]);
            hdr[3] = 0;
            Ok((hdr, data.to_vec()))
        })
        .collect()
}

fn parse_png(b: &[u8], path: &Path) -> Result<Vec<([u8; 8], Vec<u8>)>> {
    let p = path.display();
    ensure!(b.starts_with(&PNG_MAGIC), "invalid .png {p}: bad signature");
    let mut r = png::Decoder::new(Cursor::new(b))
        .read_info()
        .with_context(|| format!("invalid .png {p}"))?;
    let (w, h) = (r.info().width, r.info().height);
    let ok = (1..=256).contains(&w) && (1..=256).contains(&h);
    ensure!(ok, "invalid .png {p}: size {w}x{h} outside 1..=256");
    let mut frame = vec![0u8; r.output_buffer_size()];
    r.next_frame(&mut frame)
        .with_context(|| format!("corrupt .png {p}"))?;
    let dim = |v: u32| if v == 256 { 0u8 } else { v as u8 };
    Ok(vec![([dim(w), dim(h), 0, 0, 1, 0, 32, 0], b.to_vec())])
}

fn build_version(spec: &ResourceSpec<'_>) -> Result<Vec<u8>> {
    let ver = spec.version;
    let p: Vec<u16> = ver
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .map(str::parse)
        .collect::<std::result::Result<_, _>>()
        .with_context(|| format!("invalid release version {ver:?}"))?;
    ensure!(
        (1..=3).contains(&p.len()),
        "invalid release version {ver:?}"
    );
    let (maj, min, pat) = (
        p[0],
        p.get(1).copied().unwrap_or(0),
        p.get(2).copied().unwrap_or(0),
    );
    let ms = (u32::from(maj) << 16) | u32::from(min);
    let ls = (u32::from(pat) << 16) | u32::from(u16::try_from(spec.build).unwrap_or(u16::MAX));
    let fixed: Vec<u8> = [0xFEEF_04BD, 0x0001_0000, ms, ls, ms, ls, 0x3F, 0]
        .into_iter()
        .chain([0x0004_0004, 1, 0, 0, 0])
        .flat_map(u32::to_le_bytes)
        .collect();
    let fver = format!("{maj}.{min}.{pat}.{}", spec.build);
    let orig = format!("{}.exe", spec.package);
    let pairs = [
        ("CompanyName", spec.company),
        ("FileDescription", spec.description),
        ("FileVersion", fver.as_str()),
        ("InternalName", spec.package),
        ("OriginalFilename", orig.as_str()),
        ("ProductName", spec.product_name),
        ("ProductVersion", ver),
    ];
    let strings: Vec<Vec<u8>> = pairs
        .into_iter()
        .map(|(k, v)| {
            let val = utf16_nul(v);
            let words = u16::try_from(val.len() / 2).context("version string too long")?;
            ver_block(k, 1, words, &val, &[])
        })
        .collect::<Result<_>>()?;
    let table = ver_block("040904B0", 1, 0, &[], &strings)?;
    let sfi = ver_block("StringFileInfo", 1, 0, &[], &[table])?;
    let var = ver_block("Translation", 0, 4, &[0x09, 0x04, 0xB0, 0x04], &[])?;
    let vfi = ver_block("VarFileInfo", 1, 0, &[], &[var])?;
    ver_block("VS_VERSION_INFO", 0, 52, &fixed, &[sfi, vfi])
}

fn ver_block(key: &str, kind: u16, vlen: u16, val: &[u8], kids: &[Vec<u8>]) -> Result<Vec<u8>> {
    let mut buf: Vec<u8> = [0u16, vlen, kind]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    buf.extend_from_slice(&utf16_nul(key));
    if !val.is_empty() || !kids.is_empty() {
        buf.resize(buf.len().next_multiple_of(4), 0);
    }
    buf.extend_from_slice(val);
    for kid in kids {
        buf.resize(buf.len().next_multiple_of(4), 0);
        buf.extend_from_slice(kid);
    }
    let len = u16::try_from(buf.len()).context("VS_VERSIONINFO exceeds 65535 bytes")?;
    buf[0..2].copy_from_slice(&len.to_le_bytes());
    Ok(buf)
}

fn utf16_nul(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
