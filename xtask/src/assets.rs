//! `cargo xtask assets`: packs the images each game lists in `crates/<game>/assets.json` into RGBA atlas pages with a
//! shelf packer, and writes the pages and a Rust table of their rectangles into the game crate.

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The width and height of an atlas page, in pixels.
pub const PAGE: u32 = 2048;
/// Transparent pixels between frames and between a frame and the page edge.
pub const PAD: u32 = 1;

/// `crates/<game>/assets.json`: image names (lowercase identifiers) to PNG paths relative to the game crate.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub images: BTreeMap<String, Image>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Image {
    /// One frame: the whole image.
    Path(String),
    /// Frames of `frame` size, read row by row.
    Strip(Strip),
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strip {
    pub path: String,
    pub frame: [u32; 2],
}

impl Image {
    pub fn path(&self) -> &str {
        match self {
            Image::Path(p) => p,
            Image::Strip(s) => &s.path,
        }
    }

    pub fn frame(&self) -> Option<[u32; 2]> {
        match self {
            Image::Path(_) => None,
            Image::Strip(s) => Some(s.frame),
        }
    }
}

/// Parses a manifest. Names must be lowercase identifiers other than `atlas`, since each becomes a constant.
pub fn read_manifest(text: &str) -> Result<Manifest> {
    let m: Manifest = serde_json::from_str(text).context("assets.json")?;
    for name in m.images.keys() {
        let ok = name.starts_with(|c: char| c.is_ascii_lowercase())
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        ensure!(
            ok && name != "atlas",
            "image name {name:?} must be a lowercase identifier other than \"atlas\""
        );
    }
    Ok(m)
}

/// An 8-bit RGBA image, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Rgba {
    /// A fully transparent image.
    pub fn new(w: u32, h: u32) -> Rgba {
        Rgba {
            w,
            h,
            px: vec![0; (w * h * 4) as usize],
        }
    }

    /// Copies the `w` by `h` block at (`sx`, `sy`) of `src` to (`dx`, `dy`).
    pub fn blit(&mut self, src: &Rgba, [sx, sy, w, h]: [u32; 4], [dx, dy]: [u32; 2]) {
        let n = 4 * w as usize;
        for row in 0..h {
            let s = (((sy + row) * src.w + sx) * 4) as usize;
            let d = (((dy + row) * self.w + dx) * 4) as usize;
            self.px[d..d + n].copy_from_slice(&src.px[s..s + n]);
        }
    }
}

pub fn read_png(path: &Path) -> Result<Rgba> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    decode_png(&bytes).with_context(|| format!("decode {}", path.display()))
}

/// Decodes any 8-bit or 16-bit PNG (grey, RGB or palette, with or without alpha) to RGBA.
pub fn decode_png(bytes: &[u8]) -> Result<Rgba> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;
    buf.truncate(info.buffer_size());
    let px = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => bail!("palette PNG was not expanded"),
    };
    Ok(Rgba {
        w: info.width,
        h: info.height,
        px,
    })
}

/// Encodes an RGBA PNG; the same image always gives the same bytes.
pub fn png_bytes(img: &Rgba) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, img.w, img.h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&img.px)?;
    writer.finish()?;
    Ok(out)
}

/// Splits `img` into `frame`-sized frames row by row (the whole image when `None`).
pub fn split_frames(img: &Rgba, frame: Option<[u32; 2]>) -> Result<Vec<Rgba>> {
    let [fw, fh] = frame.unwrap_or([img.w, img.h]);
    ensure!(
        fw > 0 && fh > 0 && img.w.is_multiple_of(fw) && img.h.is_multiple_of(fh),
        "a {}x{} image does not split into {fw}x{fh} frames",
        img.w,
        img.h
    );
    let mut out = Vec::new();
    for y in 0..img.h / fh {
        for x in 0..img.w / fw {
            let mut f = Rgba::new(fw, fh);
            f.blit(img, [x * fw, y * fh, fw, fh], [0, 0]);
            out.push(f);
        }
    }
    Ok(out)
}

/// Places frames of the given `[w, h]` sizes on shelves, tallest first (ties in input order), left to right, `PAD`
/// pixels apart and from the page edges, opening a new shelf when one is full and a new page when a shelf does not
/// fit. Returns `[page, x, y]` for each input, in input order.
pub fn shelf_pack(sizes: &[[u32; 2]]) -> Result<Vec<[u32; 3]>> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(sizes[i][1]));
    let mut out = vec![[0; 3]; sizes.len()];
    let (mut page, mut x, mut y, mut shelf) = (0, PAD, PAD, 0);
    for i in order {
        let [w, h] = sizes[i];
        ensure!(w > 0 && h > 0, "frame {i} is empty");
        ensure!(
            w + 2 * PAD <= PAGE && h + 2 * PAD <= PAGE,
            "frame {i} ({w}x{h}) does not fit a {PAGE} px page with padding"
        );
        if x + w + PAD > PAGE {
            (x, y, shelf) = (PAD, y + shelf + PAD, 0);
        }
        if y + h + PAD > PAGE {
            (page, x, y, shelf) = (page + 1, PAD, PAD, 0);
        }
        out[i] = [page, x, y];
        x += w + PAD;
        shelf = shelf.max(h);
    }
    Ok(out)
}
