//! `cargo xtask assets`: packs the images each game lists in `crates/<game>/assets.json` into RGBA atlas pages with a
//! shelf packer, and writes the pages and a Rust table of their rectangles into the game crate.

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The width and height of an atlas page, in pixels.
pub const PAGE: u32 = 2048;
/// Transparent pixels between frames and between a frame and the page edge.
pub const PAD: u32 = 1;

/// `crates/<game>/assets.json`: image names (lowercase identifiers) to PNG paths relative to the game crate.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub images: BTreeMap<String, Image>,
    #[serde(default)]
    pub clips: BTreeMap<String, ClipSpec>,
}

/// A sequence of named sprites to turn into a game clip.
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipSpec {
    pub frames: Vec<String>,
    pub ticks_per_frame: u32,
    pub playback: ClipPlayback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipPlayback {
    Loop,
    Once,
    PingPong,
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

/// Parses a manifest. Image names become constants and clip names become functions.
pub fn read_manifest(text: &str) -> Result<Manifest> {
    let m: Manifest = serde_json::from_str(text).context("assets.json")?;
    for name in m.images.keys() {
        ensure!(
            valid_name(name) && name != "atlas",
            "image name {name:?} must be a lowercase identifier other than \"atlas\""
        );
    }
    for (name, clip) in &m.clips {
        ensure!(
            valid_name(name),
            "clip name {name:?} must be a lowercase identifier"
        );
        ensure!(
            !clip.frames.is_empty(),
            "clip {name} needs at least one frame"
        );
        ensure!(
            clip.ticks_per_frame > 0,
            "clip {name} needs a positive ticks_per_frame"
        );
        for frame in &clip.frames {
            ensure!(
                m.images.contains_key(frame),
                "clip {name} refers to unknown image {frame:?}"
            );
        }
    }
    Ok(m)
}

fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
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

/// A packed game: the page images, each image's name with its first frame and frame count (in name order), and
/// every frame's `[page, x, y, w, h]`.
#[derive(Debug, PartialEq, Eq)]
pub struct Packed {
    pub pages: Vec<Rgba>,
    pub sprites: Vec<(String, u32, u32)>,
    pub rects: Vec<[u32; 5]>,
    pub clips: BTreeMap<String, ClipSpec>,
    /// The path the table imports the drawing types from: `linterna::game` for a game that depends on the
    /// `linterna` facade, otherwise `game`.
    pub engine: &'static str,
}

/// Whether the crate at `dir` depends on the `linterna` facade (a `linterna` key in its `Cargo.toml`).
pub fn uses_facade(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("Cargo.toml")).is_ok_and(|toml| {
        toml.lines().any(|line| {
            line.split('=')
                .next()
                .is_some_and(|key| key.trim() == "linterna")
        })
    })
}

/// Packs the images listed in `<dir>/assets.json`. Each page is cropped to the smallest power-of-two size that
/// holds its frames and their padding.
pub fn pack_game(dir: &Path) -> Result<Packed> {
    let text = std::fs::read_to_string(dir.join("assets.json"))
        .with_context(|| format!("read {}/assets.json", dir.display()))?;
    let manifest = read_manifest(&text)?;
    let (mut frames, mut sprites) = (Vec::new(), Vec::new());
    for (name, image) in &manifest.images {
        let img = read_png(&dir.join(image.path()))?;
        let split = split_frames(&img, image.frame()).with_context(|| format!("image {name}"))?;
        sprites.push((name.clone(), frames.len() as u32, split.len() as u32));
        frames.extend(split);
    }
    let sizes: Vec<[u32; 2]> = frames.iter().map(|f| [f.w, f.h]).collect();
    let at = shelf_pack(&sizes)?;
    let count = at.iter().map(|a| a[0] + 1).max().unwrap_or(0);
    let mut pages: Vec<Rgba> = (0..count)
        .map(|p| {
            let used = |axis: usize| {
                let ends = at.iter().zip(&sizes).filter(|(a, _)| a[0] == p);
                ends.map(|(a, s)| a[1 + axis] + s[axis] + PAD)
                    .max()
                    .unwrap_or(1)
            };
            Rgba::new(used(0).next_power_of_two(), used(1).next_power_of_two())
        })
        .collect();
    for (f, &[p, x, y]) in frames.iter().zip(&at) {
        pages[p as usize].blit(f, [0, 0, f.w, f.h], [x, y]);
    }
    let rects = at
        .iter()
        .zip(&sizes)
        .map(|(a, s)| [a[0], a[1], a[2], s[0], s[1]]);
    Ok(Packed {
        pages,
        sprites,
        rects: rects.collect(),
        clips: manifest.clips,
        engine: if uses_facade(dir) {
            "linterna::game"
        } else {
            "game"
        },
    })
}

/// The generated `src/sprites.rs`: the atlas, a constant per image and a constructor per clip.
pub fn rust_table(p: &Packed) -> String {
    let mut s = String::from(
        "//! Generated by `cargo xtask assets` from `assets.json`. Do not edit: change the images or the manifest and\n\
         //! run the command again.\n\n\
         use ENGINE::{Atlas, AtlasRect, AtlasSprite, SpriteId};\n\n\
         /// Every packed image of this game.\n\
         #[rustfmt::skip]\n\
         pub static ATLAS: Atlas = Atlas {\n    pages: &[\n",
    )
    .replace("ENGINE", p.engine);
    for i in 0..p.pages.len() {
        s += &format!("        include_bytes!(\"../packed/page-{i}.png\"),\n");
    }
    s += "    ],\n    rects: &[\n";
    for [page, x, y, w, h] in &p.rects {
        s += &format!("        AtlasRect::new({page}, {x}, {y}, {w}, {h}),\n");
    }
    s += "    ],\n    sprites: &[\n";
    for (name, first, n) in &p.sprites {
        s += &format!("        AtlasSprite::new(\"{name}\", {first}, {n}),\n");
    }
    s += "    ],\n};\n\n";
    for (i, (name, _, _)) in p.sprites.iter().enumerate() {
        let upper = name.to_uppercase();
        s += &format!("pub const {upper}: SpriteId = SpriteId::new(&ATLAS, {i});\n");
    }
    for (name, clip) in &p.clips {
        let frames = clip
            .frames
            .iter()
            .map(|frame| frame.to_ascii_uppercase())
            .collect::<Vec<_>>()
            .join(", ");
        let playback = match clip.playback {
            ClipPlayback::Loop => "Loop",
            ClipPlayback::Once => "Once",
            ClipPlayback::PingPong => "PingPong",
        };
        s += &format!(
            "\n#[rustfmt::skip]\npub fn clip_{name}() -> {engine}::Clip {{\n    \
             {engine}::Clip::new(vec![{frames}], {}, {engine}::Playback::{playback})\n        \
             .expect(\"validated asset clip\")\n}}\n",
            clip.ticks_per_frame,
            engine = p.engine
        );
    }
    s
}

fn page_path(dir: &Path, i: usize) -> PathBuf {
    dir.join("packed").join(format!("page-{i}.png"))
}

/// Page files past the first `count`.
fn extra_pages(dir: &Path, count: usize) -> Vec<PathBuf> {
    (count..)
        .map(|i| page_path(dir, i))
        .take_while(|p| p.exists())
        .collect()
}

/// Writes `packed/page-<n>.png` and `src/sprites.rs` under `dir`, removing pages left from a larger pack. A page
/// whose file already holds the same pixels, and a table with the same text, is left as it is, so repacking an
/// unchanged game changes no bytes even when its pages were encoded by another PNG encoder.
pub fn write_game(dir: &Path, p: &Packed) -> Result<()> {
    std::fs::create_dir_all(dir.join("packed"))?;
    for (i, page) in p.pages.iter().enumerate() {
        let path = page_path(dir, i);
        if read_png(&path).ok().as_ref() != Some(page) {
            std::fs::write(path, png_bytes(page)?)?;
        }
    }
    for extra in extra_pages(dir, p.pages.len()) {
        std::fs::remove_file(extra)?;
    }
    let table = dir.join("src/sprites.rs");
    let text = rust_table(p);
    if std::fs::read_to_string(&table).ok() != Some(text.clone()) {
        std::fs::write(table, text)?;
    }
    Ok(())
}

/// The committed files under `dir` that differ from a fresh pack (pages by pixels, the table by text), or that
/// should not exist.
pub fn check_game(dir: &Path) -> Result<Vec<String>> {
    let p = pack_game(dir)?;
    let mut stale = Vec::new();
    for (i, page) in p.pages.iter().enumerate() {
        let path = page_path(dir, i);
        if read_png(&path).ok().as_ref() != Some(page) {
            stale.push(path.display().to_string());
        }
    }
    let extra = extra_pages(dir, p.pages.len());
    stale.extend(extra.iter().map(|e| e.display().to_string()));
    let table = dir.join("src/sprites.rs");
    if std::fs::read_to_string(&table).ok() != Some(rust_table(&p)) {
        stale.push(table.display().to_string());
    }
    Ok(stale)
}

/// Every `crates/<name>` directory under `root` that has an `assets.json`, sorted.
pub fn games(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root.join("crates"))? {
        let dir = entry?.path();
        if dir.join("assets.json").is_file() {
            out.push(dir);
        }
    }
    out.sort();
    Ok(out)
}

/// Which games `cargo xtask assets` packs or checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Games<'a> {
    /// Every crate under `crates/` with an `assets.json`.
    All,
    /// One game: a crate folder name under `crates/`, or the path of a crate folder with an `assets.json`.
    Named(&'a str),
}

/// What the command line asks for: `assets <game>`, `assets --all`, or `assets --check` (every game unless one
/// is named). Writing with neither a name nor `--all` is refused, so one game's repack cannot touch another's.
pub fn choose(game: Option<&str>, all: bool, check: bool) -> Result<Games<'_>> {
    match (game, all) {
        (Some(_), true) => bail!("name a game or pass --all, not both"),
        (Some(name), false) => Ok(Games::Named(name)),
        (None, true) => Ok(Games::All),
        (None, false) if check => Ok(Games::All),
        (None, false) => bail!(
            "name the game to pack (`cargo xtask assets <game>`), or pass --all to repack every game"
        ),
    }
}

/// The game folders `which` names under `root`, failing with the valid names when a name matches none.
pub fn select(root: &Path, which: Games) -> Result<Vec<PathBuf>> {
    let all = games(root)?;
    let Games::Named(name) = which else {
        return Ok(all);
    };
    let path = Path::new(name);
    if path.components().count() > 1 && path.join("assets.json").is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    let dir = root.join("crates").join(name);
    if all.contains(&dir) {
        return Ok(vec![dir]);
    }
    let names: Vec<String> = all
        .iter()
        .filter_map(|d| d.file_name()?.to_str().map(str::to_string))
        .collect();
    bail!(
        "no game {name:?} with an assets.json; the games are {}, or give a crate folder's path",
        names.join(", ")
    )
}

/// `cargo xtask assets`: packs the games `which` names, or with `check` only reports stale ones. Returns success.
pub fn run(root: &Path, which: Games, check: bool) -> Result<bool> {
    let mut ok = true;
    for dir in select(root, which)? {
        if check {
            for path in check_game(&dir)? {
                println!("stale: {path}");
                ok = false;
            }
        } else {
            let p = pack_game(&dir)?;
            write_game(&dir, &p)?;
            let (f, n) = (p.rects.len(), p.pages.len());
            println!("{}: {f} frames on {n} page(s)", dir.display());
        }
    }
    Ok(ok)
}
