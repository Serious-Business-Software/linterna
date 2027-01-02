//! Glyph atlases: rasterize a font with fontdue at each declared pixel size, shelf-pack the glyphs into one 8-bit
//! coverage atlas with 1 px of clear padding, and describe each glyph in a metrics table. Floats live only here, at
//! pack time; the table stores advances and line metrics as Q16.16 integers and everything else in whole pixels.

use anyhow::{Context, Result, bail};
use fontdue::{Font, FontSettings};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The atlas width in pixels. The height is whatever the packed rows need.
pub const ATLAS_WIDTH: u32 = 1024;
const PAD: u32 = 1;

/// A font to pack: its file's bytes, the pixel sizes and characters to rasterize, and the glyph that stands in
/// for any character a string uses but the font does not have.
pub struct FontSpec {
    pub name: String,
    pub ttf: Vec<u8>,
    pub sizes: Vec<u16>,
    pub chars: Vec<char>,
    pub replacement: char,
}

/// One glyph at one size. `left` and `top` place the bitmap's top-left corner relative to the pen on the
/// baseline (`top` is up from the baseline); `x` and `y` are its corner in the atlas (0 when it has no pixels).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedGlyph {
    pub ch: char,
    pub advance_q16: i32,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
}

/// Every glyph at one pixel size, sorted by character, with the size's line metrics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedSize {
    pub px: u16,
    pub ascent_q16: i32,
    pub descent_q16: i32,
    pub line_height_q16: i32,
    pub glyphs: Vec<PackedGlyph>,
}

/// The packed atlas (`width * height` coverage bytes, row major) and the glyphs of every size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedFont {
    pub name: String,
    pub replacement: char,
    pub width: u32,
    pub height: u32,
    pub coverage: Vec<u8>,
    pub sizes: Vec<PackedSize>,
}

/// Printable ASCII (U+0020 to U+007E) then the Latin-1 supplement (U+00A0 to U+00FF).
pub fn default_chars() -> Vec<char> {
    (0x20u8..=0x7e).chain(0xa0..=0xff).map(char::from).collect()
}

fn q16(v: f32) -> i32 {
    (f64::from(v) * 65536.0).round() as i32
}

/// Rasterizes and packs `spec`. Characters the font has no glyph for are left out, so layout falls back to the
/// replacement for them; the replacement itself must be declared and present.
pub fn pack(spec: &FontSpec) -> Result<PackedFont> {
    if !spec.chars.contains(&spec.replacement) {
        bail!(
            "font {}: replacement {:?} is not in the declared characters",
            spec.name,
            spec.replacement
        );
    }
    let font = Font::from_bytes(spec.ttf.as_slice(), FontSettings::default())
        .map_err(|e| anyhow::anyhow!("font {}: {e}", spec.name))?;
    if font.lookup_glyph_index(spec.replacement) == 0 {
        bail!(
            "font {}: replacement {:?} has no glyph in the font",
            spec.name,
            spec.replacement
        );
    }
    let mut chars: Vec<char> = spec.chars.clone();
    chars.sort_unstable();
    chars.dedup();
    chars.retain(|c| font.lookup_glyph_index(*c) != 0);

    let mut sizes = Vec::new();
    let mut bitmaps = Vec::new();
    for &px in &spec.sizes {
        let pxf = f32::from(px);
        let line = font
            .horizontal_line_metrics(pxf)
            .with_context(|| format!("font {} has no horizontal line metrics", spec.name))?;
        let mut glyphs = Vec::new();
        for &ch in &chars {
            let (m, bitmap) = font.rasterize(ch, pxf);
            glyphs.push(PackedGlyph {
                ch,
                advance_q16: q16(m.advance_width),
                left: m.xmin,
                top: m.ymin + m.height as i32,
                width: m.width as u32,
                height: m.height as u32,
                x: 0,
                y: 0,
            });
            bitmaps.push(bitmap);
        }
        let (ascent_q16, descent_q16) = (q16(line.ascent), q16(line.descent));
        sizes.push(PackedSize {
            px,
            ascent_q16,
            descent_q16,
            line_height_q16: ascent_q16 - descent_q16 + q16(line.line_gap),
            glyphs,
        });
    }
    let height = place(&mut sizes)?;
    let mut coverage = vec![0u8; (ATLAS_WIDTH * height) as usize];
    let all = sizes.iter().flat_map(|s| s.glyphs.iter());
    for (g, bitmap) in all.zip(&bitmaps) {
        for row in 0..g.height {
            let src = &bitmap[(row * g.width) as usize..][..g.width as usize];
            let at = ((g.y + row) * ATLAS_WIDTH + g.x) as usize;
            coverage[at..at + g.width as usize].copy_from_slice(src);
        }
    }
    Ok(PackedFont {
        name: spec.name.clone(),
        replacement: spec.replacement,
        width: ATLAS_WIDTH,
        height,
        coverage,
        sizes,
    })
}

/// Shelf packing: tallest glyphs first (then by size and character, so the order is total), each row filled left
/// to right. Sets every glyph's `x` and `y` and returns the atlas height.
fn place(sizes: &mut [PackedSize]) -> Result<u32> {
    let mut order: Vec<(usize, usize)> = Vec::new();
    for (s, size) in sizes.iter().enumerate() {
        for (g, glyph) in size.glyphs.iter().enumerate() {
            if glyph.width > 0 && glyph.height > 0 {
                order.push((s, g));
            }
        }
    }
    order.sort_by_key(|&(s, g)| {
        let glyph = &sizes[s].glyphs[g];
        (std::cmp::Reverse(glyph.height), s, glyph.ch)
    });
    let (mut x, mut y, mut row) = (PAD, PAD, 0);
    for (s, g) in order {
        let glyph = &mut sizes[s].glyphs[g];
        if glyph.width + 2 * PAD > ATLAS_WIDTH {
            bail!("glyph {:?} is wider than the atlas", glyph.ch);
        }
        if x + glyph.width + PAD > ATLAS_WIDTH {
            (x, y, row) = (PAD, y + row + PAD, 0);
        }
        (glyph.x, glyph.y) = (x, y);
        x += glyph.width + PAD;
        row = row.max(glyph.height);
    }
    Ok(y + row + PAD)
}

/// The atlas as an 8-bit grayscale PNG (coverage only; the renderer expands it to premultiplied white RGBA).
pub fn atlas_png(font: &PackedFont) -> Result<Vec<u8>> {
    // Grayscale glyphs have long runs of zeroes and repeated shapes.
    // Delta filtering can make these less compressible. Compare with
    // the previous Sub encoding so other fonts cannot grow.
    let sub = encode_atlas(font, png::FilterType::Sub)?;
    let raw = encode_atlas(font, png::FilterType::NoFilter)?;
    Ok(if raw.len() < sub.len() { raw } else { sub })
}

fn encode_atlas(font: &PackedFont, filter: png::FilterType) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, font.width, font.height);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_filter(filter);
    enc.set_compression(png::Compression::Best);
    let mut writer = enc.write_header()?;
    writer.write_image_data(&font.coverage)?;
    writer.finish()?;
    Ok(out)
}

/// The atlas as ink or no ink, as `game::text::DEFAULT_FONT_BITS` describes it.
pub fn atlas_bits(font: &PackedFont) -> Vec<u8> {
    let wide = (font.width as usize).div_ceil(32) * 4;
    let mut out = vec![0; wide * font.height as usize];
    for (i, coverage) in font.coverage.iter().enumerate() {
        let (y, x) = (i / font.width as usize, i % font.width as usize);
        if *coverage >= 128 {
            out[y * wide + x / 8] |= 1 << (7 - x % 8);
        }
    }
    out
}

/// The metrics table as JSON, one glyph per line:
/// `[codepoint, advance_q16, left, top, width, height, atlas_x, atlas_y]`.
pub fn metrics_json(font: &PackedFont) -> String {
    let quote = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let mut out = format!(
        "{{\n\"name\": {},\n\"replacement\": {},\n\"atlas\": [{}, {}],\n\"sizes\": [\n",
        quote(&font.name),
        quote(&font.replacement.to_string()),
        font.width,
        font.height
    );
    for (i, s) in font.sizes.iter().enumerate() {
        out += &format!(
            "{{\"px\": {}, \"ascent_q16\": {}, \"descent_q16\": {}, \"line_height_q16\": {}, \"glyphs\": [\n",
            s.px, s.ascent_q16, s.descent_q16, s.line_height_q16
        );
        for (j, g) in s.glyphs.iter().enumerate() {
            let comma = if j + 1 < s.glyphs.len() { "," } else { "" };
            out += &format!(
                "[{}, {}, {}, {}, {}, {}, {}, {}]{comma}\n",
                g.ch as u32, g.advance_q16, g.left, g.top, g.width, g.height, g.x, g.y
            );
        }
        out += if i + 1 < font.sizes.len() {
            "]},\n"
        } else {
            "]}\n"
        };
    }
    out + "]\n}\n"
}

/// Where the engine declares its fonts, relative to the repository root.
pub const MANIFEST: &str = "assets/fonts/fonts.json";

/// One font declared in the manifest. Paths are relative to the repository root; `out` gets `.png` (the atlas),
/// `.bits` (the same as ink or no ink) and `.json` (the metrics) appended. `chars` defaults to [`default_chars`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FontEntry {
    #[serde(skip)]
    pub name: String,
    pub ttf: PathBuf,
    pub sizes: Vec<u16>,
    #[serde(default)]
    pub chars: Option<String>,
    pub replacement: char,
    pub out: PathBuf,
}

/// The manifest's fonts, sorted by name.
pub fn load_manifest(repo: &Path) -> Result<Vec<FontEntry>> {
    let path = repo.join(MANIFEST);
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {MANIFEST}"))?;
    let map: BTreeMap<String, FontEntry> =
        serde_json::from_str(&text).with_context(|| format!("parsing {MANIFEST}"))?;
    Ok(map
        .into_iter()
        .map(|(name, entry)| FontEntry { name, ..entry })
        .collect())
}

/// Packs one manifest entry.
fn pack_font(repo: &Path, entry: &FontEntry) -> Result<PackedFont> {
    let ttf = std::fs::read(repo.join(&entry.ttf))
        .with_context(|| format!("reading {}", entry.ttf.display()))?;
    let spec = FontSpec {
        name: entry.name.clone(),
        ttf,
        sizes: entry.sizes.clone(),
        chars: entry
            .chars
            .as_ref()
            .map_or_else(default_chars, |c| c.chars().collect()),
        replacement: entry.replacement,
    };
    pack(&spec)
}

/// Packs one manifest entry, returning the atlas PNG and the metrics JSON.
pub fn pack_entry(repo: &Path, entry: &FontEntry) -> Result<(Vec<u8>, String)> {
    let font = pack_font(repo, entry)?;
    Ok((atlas_png(&font)?, metrics_json(&font)))
}

/// Every output file with the bytes a fresh pack gives it, as (path relative to the repository, bytes).
fn outputs(repo: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let mut out = Vec::new();
    for entry in load_manifest(repo)? {
        let font = pack_font(repo, &entry)?;
        let base = entry.out.as_os_str().to_owned();
        let with = |ext: &str| {
            let mut p = base.clone();
            p.push(ext);
            PathBuf::from(p)
        };
        out.push((with(".png"), atlas_png(&font)?));
        out.push((with(".bits"), atlas_bits(&font)));
        out.push((with(".json"), metrics_json(&font).into_bytes()));
    }
    Ok(out)
}

/// `cargo xtask fonts`: packs every declared font and writes its outputs. Returns the paths written.
pub fn write_all(repo: &Path) -> Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for (path, bytes) in outputs(repo)? {
        let full = repo.join(&path);
        if let Some(dir) = full.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&full, bytes).with_context(|| format!("writing {}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

/// The outputs that are missing or differ from a fresh pack (`cargo xtask fonts --check`).
pub fn stale(repo: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for (path, bytes) in outputs(repo)? {
        if std::fs::read(repo.join(&path)).ok().as_deref() != Some(bytes.as_slice()) {
            found.push(path);
        }
    }
    Ok(found)
}
