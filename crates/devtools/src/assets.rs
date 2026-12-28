//! `cargo xtask assets`: packs the images each game lists in `crates/<game>/assets.json` into RGBA atlas pages with a
//! shelf packer, and writes the pages and a Rust table of their rectangles into the game crate.

use anyhow::{Context, Result, bail, ensure};
use game::one_bit::BitPage;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use crate::models3d_pack::ModelProfile;
use crate::models3d_pack::{
    ModelSpec, PackedModel, check_models, check_models_stale, pack_models_with_profile,
    write_models,
};
use crate::skel_assets::{Built, SkeletonSpec, build, json_path, skeleton_table};
use crate::splat_pack::{
    PackedSplats, SplatSpec, check_splats, check_splats_stale, pack_splats, write_splats,
};
pub use crate::video_assets::{Cue, Video, VideoBusSpec, VideoSpec, probe_videos, video_files};
pub use crate::video_assets::{copy_videos, game_dir, video_table};
pub use crate::video_assets::{copy_videos_in, video_copy_script, video_files_in};

/// The width and height of an atlas page, in pixels.
pub const PAGE: u32 = 2048;
/// Transparent pixels between frames and between a frame and the page edge.
pub const PAD: u32 = 1;

/// `crates/<game>/assets.json`: image names (lowercase identifiers) to PNG paths relative to the game crate.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default)]
    pub images: BTreeMap<String, Image>,
    #[serde(default)]
    pub clips: BTreeMap<String, ClipSpec>,
    /// Skeletons (rule 29 of the skeletal animation contract).
    #[serde(default)]
    pub skeletons: BTreeMap<String, SkeletonSpec>,
    /// Video clips, whose ids are their places in name order.
    #[serde(default)]
    pub videos: BTreeMap<String, VideoSpec>,
    /// 3D glTF binary models, in name order.
    #[serde(default)]
    pub models: BTreeMap<String, ModelSpec>,
    /// Clouds of Gaussian splats, in name order.
    #[serde(default)]
    pub splats: BTreeMap<String, SplatSpec>,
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

impl ClipPlayback {
    /// The matching `Playback` variant's name.
    fn variant(self) -> &'static str {
        match self {
            ClipPlayback::Loop => "Loop",
            ClipPlayback::Once => "Once",
            ClipPlayback::PingPong => "PingPong",
        }
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Image {
    /// One frame: the whole image.
    Path(String),
    /// Frames of `frame` size, read row by row.
    Strip(Strip),
    /// An image with its normal map, or a path-only object (read as the plain string form).
    Mapped(Mapped),
    /// An Aseprite file with only some of its layers drawn, or with layers that are its normal map.
    Layered(Layered),
}

/// An Aseprite file drawn from the layers named in `layers` (hidden in the file or not; a group with its visible
/// layers), or from its visible layers but those in `hide_layers` (a guide or a reference sketch). Name one of the two,
/// or neither (its visible layers) when `normal_layers` names the layers flattened as its normal map (CL contract rule
/// 10), which the colour image always leaves out.
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layered {
    pub path: String,
    #[serde(default)]
    pub layers: Vec<String>,
    #[serde(default)]
    pub hide_layers: Vec<String>,
    #[serde(default)]
    pub normal_layers: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strip {
    pub path: String,
    pub frame: [u32; 2],
}

/// A PNG cut into frames of `frame` size (one whole-image frame without it) with `normal`, a PNG of the same size
/// packed as its normal map (CL contract rule 10). With neither `frame` nor `normal` it is the plain string form, an
/// Aseprite file included.
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapped {
    pub path: String,
    #[serde(default)]
    pub frame: Option<[u32; 2]>,
    #[serde(default)]
    pub normal: Option<String>,
}

impl Image {
    pub fn path(&self) -> &str {
        match self {
            Image::Path(p) => p,
            Image::Strip(s) => &s.path,
            Image::Mapped(m) => &m.path,
            Image::Layered(l) => &l.path,
        }
    }

    /// The layers to draw from an Aseprite file.
    pub fn layers(&self) -> Result<crate::aseprite::Layers> {
        use crate::aseprite::Layers;
        let Image::Layered(l) = self else {
            return Ok(Layers::Visible);
        };
        if let Some(both) = l.layers.iter().find(|n| l.normal_layers.contains(n)) {
            bail!(
                "{}: layer {both:?} is in both layers and normal_layers",
                l.path
            );
        }
        // The colour image leaves the normal layers out.
        let normals = &l.normal_layers;
        Ok(match (l.layers.is_empty(), l.hide_layers.is_empty()) {
            (false, true) => Layers::Only(l.layers.clone()),
            (true, false) => Layers::Hide([&l.hide_layers[..], normals].concat()),
            (true, true) if !normals.is_empty() => Layers::Hide(normals.clone()),
            _ => bail!("{}: name one of layers and hide_layers", l.path),
        })
    }

    /// The layers flattened as an Aseprite image's normal map, if it names any.
    pub fn normal_layers(&self) -> Option<crate::aseprite::Layers> {
        match self {
            Image::Layered(l) if !l.normal_layers.is_empty() => {
                Some(crate::aseprite::Layers::Only(l.normal_layers.clone()))
            }
            _ => None,
        }
    }

    /// The PNG normal map's path, if it names one.
    pub fn normal(&self) -> Option<&str> {
        match self {
            Image::Mapped(m) => m.normal.as_deref(),
            _ => None,
        }
    }

    pub fn frame(&self) -> Option<[u32; 2]> {
        match self {
            Image::Path(_) | Image::Layered(_) => None,
            Image::Strip(s) => Some(s.frame),
            Image::Mapped(m) => m.frame,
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
    for name in m.skeletons.keys() {
        ensure!(
            valid_name(name),
            "skeleton name {name:?} must be a lowercase identifier"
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
    crate::video_assets::check_videos(&m.videos)?;
    check_models(&m.models)?;
    check_splats(&m.splats)?;
    Ok(m)
}

pub(crate) fn valid_name(name: &str) -> bool {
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
    /// The clips read from Aseprite files' tags, in image then tag order.
    pub file_clips: Vec<FileClip>,
    /// The game's skeletons, in name order; their images are the sprites named `<skeleton>/<image>`.
    pub skeletons: Vec<Built>,
    /// The game's video clips, in name order.
    pub videos: Vec<Video>,
    /// The game's 3D models, in name order.
    pub models: Vec<PackedModel>,
    /// The game's clouds of splats, in name order.
    pub splats: Vec<PackedSplats>,
    /// The path the table imports the drawing types from: `linterna::game` for a game that depends on the
    /// `linterna` facade, otherwise `game`.
    pub engine: &'static str,
}

/// A clip from an Aseprite file: one per tag, or one of every frame for a file without tags.
#[derive(Debug, PartialEq, Eq)]
pub struct FileClip {
    /// The clip's name: the image's, then `_` and the tag's for a tag.
    pub name: String,
    /// The image the frames are of.
    pub image: String,
    /// `(frame, milliseconds)` in playing order.
    pub frames: Vec<(u16, u32)>,
    pub playback: ClipPlayback,
}

/// Reads an Aseprite image: its flattened frames, and its clips. A forward tag loops, a reverse tag loops its
/// frames backwards, a ping-pong tag bounces (a ping-pong reverse tag from its last frame), and a forward or
/// reverse tag set to repeat once plays once; other repeat counts loop. Untagged files get one looping clip.
pub fn read_aseprite(
    path: &Path,
    name: &str,
    layers: &crate::aseprite::Layers,
) -> Result<(Vec<Rgba>, Vec<FileClip>)> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let ase =
        crate::aseprite::parse(&bytes).with_context(|| format!("parse {}", path.display()))?;
    let frames = crate::aseprite::flatten_layers(&ase, layers)
        .with_context(|| format!("flatten {}", path.display()))?;
    let ms = |f: u16| (f, u32::from(ase.frames[usize::from(f)].duration_ms));
    let all = (0..ase.frames.len() as u16).map(ms).collect();
    let mut clips = Vec::new();
    if ase.tags.is_empty() {
        let (name, image) = (name.to_string(), name.to_string());
        let playback = ClipPlayback::Loop;
        clips.push(FileClip {
            name,
            image,
            frames: all,
            playback,
        });
    }
    for tag in &ase.tags {
        use crate::aseprite::Direction::*;
        let tag_name: String = tag
            .name
            .chars()
            .map(|c| match c {
                'a'..='z' | '0'..='9' => c,
                'A'..='Z' => c.to_ascii_lowercase(),
                _ => '_',
            })
            .collect();
        let clip = format!("{name}_{tag_name}");
        ensure!(
            clips.iter().all(|c: &FileClip| c.name != clip),
            "{}: two tags make the clip name {clip}",
            path.display()
        );
        let mut frames: Vec<(u16, u32)> = (tag.from..=tag.to).map(ms).collect();
        if matches!(tag.direction, Reverse | PingPongReverse) {
            frames.reverse();
        }
        let playback = match (tag.direction, tag.repeat) {
            (PingPong | PingPongReverse, _) => ClipPlayback::PingPong,
            (_, 1) => ClipPlayback::Once,
            _ => ClipPlayback::Loop,
        };
        let image = name.to_string();
        clips.push(FileClip {
            name: clip,
            image,
            frames,
            playback,
        });
    }
    Ok((frames, clips))
}

fn is_aseprite(path: &str) -> bool {
    path.ends_with(".aseprite") || path.ends_with(".ase")
}

/// Whether the crate at `dir` depends on the `linterna` facade (a `linterna` key in its `Cargo.toml`).
pub fn uses_facade(dir: &Path) -> bool {
    depends_on(dir, "linterna")
}

fn depends_on(dir: &Path, name: &str) -> bool {
    std::fs::read_to_string(dir.join("Cargo.toml")).is_ok_and(|toml| {
        toml.lines()
            .any(|line| line.split('=').next().is_some_and(|key| key.trim() == name))
    })
}

/// Packs the images listed in `<dir>/assets.json`. Each page is cropped to the smallest power-of-two size that
/// holds its frames and their padding.
pub fn pack_game(dir: &Path) -> Result<Packed> {
    pack_game_with_profile(dir, ModelProfile::Portable)
}

/// Packs the assets listed in `<dir>/assets.json`, cooking 3D models with `profile`.
pub fn pack_game_with_profile(dir: &Path, profile: ModelProfile) -> Result<Packed> {
    let text = std::fs::read_to_string(dir.join("assets.json"))
        .with_context(|| format!("read {}/assets.json", dir.display()))?;
    let manifest = read_manifest(&text)?;
    let (mut frames, mut sprites, mut file_clips) = (Vec::new(), Vec::new(), Vec::new());
    // Normal maps (CL contract rule 11), packed as `<name>#normal` after every ordinary image.
    let mut normals: Vec<(String, Vec<Rgba>)> = Vec::new();
    for (name, image) in &manifest.images {
        let split = if is_aseprite(image.path()) {
            ensure!(
                image.frame().is_none(),
                "image {name}: an Aseprite file has its own frames"
            );
            ensure!(
                image.normal().is_none(),
                "image {name}: an Aseprite file names its normal map with normal_layers, not normal"
            );
            let layers = image.layers().with_context(|| format!("image {name}"))?;
            let path = dir.join(image.path());
            let (split, clips) =
                read_aseprite(&path, name, &layers).with_context(|| format!("image {name}"))?;
            if let Some(normal_layers) = image.normal_layers() {
                let (normal, _) = read_aseprite(&path, name, &normal_layers)
                    .with_context(|| format!("image {name}: normal map"))?;
                normals.push((name.clone(), normal));
            }
            file_clips.extend(clips);
            split
        } else {
            ensure!(
                !matches!(image, Image::Layered(_)),
                "image {name}: only an Aseprite file has layers to pick"
            );
            let img = read_png(&dir.join(image.path())).with_context(|| format!("image {name}"))?;
            let split =
                split_frames(&img, image.frame()).with_context(|| format!("image {name}"))?;
            if let Some(normal) = image.normal() {
                let map = read_png(&dir.join(normal))
                    .with_context(|| format!("image {name}: normal map {normal}"))?;
                ensure!(
                    [map.w, map.h] == [img.w, img.h],
                    "image {name}: normal map {}x{} does not match the image's {}x{}",
                    map.w,
                    map.h,
                    img.w,
                    img.h
                );
                let maps =
                    split_frames(&map, image.frame()).with_context(|| format!("image {name}"))?;
                normals.push((name.clone(), maps));
            }
            split
        };
        sprites.push((name.clone(), frames.len() as u32, split.len() as u32));
        frames.extend(split);
    }
    let mut skeletons = Vec::new();
    for (name, spec) in &manifest.skeletons {
        let built = build(dir, name, spec)?;
        for (image, pixels) in &built.images {
            sprites.push((format!("{name}/{image}"), frames.len() as u32, 1));
            frames.push(pixels.clone());
        }
        skeletons.push(built);
    }
    for (name, maps) in normals {
        sprites.push((
            format!("{name}#normal"),
            frames.len() as u32,
            maps.len() as u32,
        ));
        frames.extend(maps);
    }
    for (i, clip) in file_clips.iter().enumerate() {
        if let Some(other) = file_clips[..i].iter().find(|c| c.name == clip.name) {
            bail!(
                "images {} and {} both make the clip {}",
                other.image,
                clip.image,
                clip.name
            );
        }
        ensure!(
            !manifest.clips.contains_key(&clip.name),
            "clip {} is both in assets.json and a tag of image {}",
            clip.name,
            clip.image
        );
    }
    let models = pack_models_with_profile(dir, &manifest.models, profile.to_l3d2_profile())?;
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
        file_clips,
        skeletons,
        videos: probe_videos(dir, &manifest.videos)?,
        splats: pack_splats(dir, &manifest.splats, &models)?,
        models,
        // A game for a handheld may have the facade too, for its window, but builds without it.
        engine: if depends_on(dir, "handheld") {
            "handheld::game"
        } else if uses_facade(dir) {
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
    for (i, page) in p.pages.iter().enumerate() {
        let name = page_name(i, page_bits(p, page).is_some());
        s += &format!("        include_bytes!(\"../packed/{name}\"),\n");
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
        if name.contains(['/', '#']) {
            continue;
        }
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
        let playback = clip.playback.variant();
        s += &format!(
            "\n#[rustfmt::skip]\npub fn clip_{name}() -> {engine}::Clip {{\n    \
             {engine}::Clip::new(vec![{frames}], {}, {engine}::Playback::{playback})\n        \
             .expect(\"validated asset clip\")\n}}\n",
            clip.ticks_per_frame,
            engine = p.engine
        );
    }
    for clip in &p.file_clips {
        let frames: Vec<String> = clip
            .frames
            .iter()
            .map(|(f, ms)| format!("({f}, {ms})"))
            .collect();
        s += &format!(
            "\n/// The `{name}` clip of `{image}`, at `tick_rate` ticks per second.\n#[rustfmt::skip]\n\
             pub fn clip_{name}(tick_rate: u32) -> {engine}::Clip {{\n    \
             {engine}::Clip::from_millis({upper}, &[{frames}], tick_rate.max(1), {engine}::Playback::{playback})\n        \
             .expect(\"validated asset clip\")\n}}\n",
            name = clip.name,
            image = clip.image,
            upper = clip.image.to_uppercase(),
            frames = frames.join(", "),
            playback = clip.playback.variant(),
            engine = p.engine
        );
    }
    s
}

fn page_name(i: usize, bits: bool) -> String {
    format!("page-{i}.{}", if bits { "bits" } else { "png" })
}

/// A page as two bits a pixel, which a handheld draws from without unpacking it: only in a game for one, and only a
/// page of black, white and clear pixels.
fn page_bits(p: &Packed, page: &Rgba) -> Option<Vec<u8>> {
    let handheld = p.engine == "handheld::game";
    handheld.then(|| BitPage::pack([page.w, page.h], &page.px))?
}

/// Page `i` as a file: where it is, what to write, and whether the file already holds its pixels.
fn page_file(dir: &Path, p: &Packed, i: usize) -> Result<(PathBuf, Vec<u8>, bool)> {
    let (page, packed) = (&p.pages[i], dir.join("packed"));
    if let Some(bytes) = page_bits(p, page) {
        let path = packed.join(page_name(i, true));
        let same = std::fs::read(&path).is_ok_and(|held| held == bytes);
        return Ok((path, bytes, same));
    }
    let path = packed.join(page_name(i, false));
    let same = read_png(&path).ok().as_ref() == Some(page);
    Ok((path, png_bytes(page)?, same))
}

/// Page files that `p` does not write: those past its last page, and a page's other form.
fn extra_pages(dir: &Path, p: &Packed) -> Vec<PathBuf> {
    let forms = |i: usize| [true, false].map(|bits| dir.join("packed").join(page_name(i, bits)));
    let kept = p.pages.iter().enumerate();
    let kept = kept.map(|(i, page)| forms(i)[usize::from(page_bits(p, page).is_some())].clone());
    let past = (p.pages.len()..).map(forms);
    let past = past.take_while(|forms| forms.iter().any(|path| path.exists()));
    let all = kept.chain(past.flatten());
    all.filter(|path| path.exists()).collect()
}

/// Whether `path` is a table this command wrote (so it may be removed when nothing generates it).
pub(crate) fn is_generated(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .is_ok_and(|t| t.starts_with("//! Generated by `cargo xtask assets`"))
}

/// `.skel.json` files in `src/skeletons` that no skeleton of `p` writes.
fn extra_skeletons(dir: &Path, p: &Packed) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir.join("src/skeletons")) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|path| path.to_str().is_some_and(|s| s.ends_with(".skel.json")))
        .filter(|path| !p.skeletons.iter().any(|b| json_path(dir, &b.name) == *path))
        .collect();
    out.sort();
    out
}

/// Writes `packed/page-<n>.png` (or `.bits`, see [`BitPage`]) and `src/sprites.rs` under `dir`, removing pages left from
/// a larger pack. A page whose file already holds the same pixels, and a table with the same text, is left as it is, so repacking an
/// unchanged game changes no bytes even when its pages were encoded by another PNG encoder.
pub fn write_game(dir: &Path, p: &Packed) -> Result<()> {
    std::fs::create_dir_all(dir.join("packed"))?;
    for i in 0..p.pages.len() {
        let (path, bytes, same) = page_file(dir, p, i)?;
        if !same {
            std::fs::write(path, bytes)?;
        }
    }
    for extra in extra_pages(dir, p) {
        std::fs::remove_file(extra)?;
    }
    for built in &p.skeletons {
        let path = json_path(dir, &built.name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(built.json.as_str()) {
            std::fs::create_dir_all(dir.join("src/skeletons"))?;
            std::fs::write(path, &built.json)?;
        }
    }
    for extra in extra_skeletons(dir, p) {
        std::fs::remove_file(extra)?;
    }
    let videos = dir.join("src/videos.rs");
    if !p.videos.is_empty() {
        let text = video_table(&p.videos, p.engine);
        if std::fs::read_to_string(&videos).ok().as_ref() != Some(&text) {
            std::fs::write(&videos, text)?;
        }
    } else if is_generated(&videos) {
        std::fs::remove_file(&videos)?;
    }
    let generated = dir.join("src/skeletons.rs");
    match skeleton_table(&p.skeletons, p.engine)? {
        Some(text) if std::fs::read_to_string(&generated).ok() != Some(text.clone()) => {
            std::fs::write(&generated, text)?;
        }
        None if is_generated(&generated) => std::fs::remove_file(&generated)?,
        _ => {}
    }
    let table = dir.join("src/sprites.rs");
    let text = rust_table(p);
    if std::fs::read_to_string(&table).ok() != Some(text.clone()) {
        std::fs::write(table, text)?;
    }
    write_models(dir, &p.models, p.engine)?;
    write_splats(dir, &p.splats, p.engine)?;
    Ok(())
}

/// The committed files under `dir` that differ from a fresh pack (pages by pixels, the table by text), or that
/// should not exist.
pub fn check_game(dir: &Path) -> Result<Vec<String>> {
    check_game_with_profile(dir, ModelProfile::Portable)
}

/// The committed files under `dir` that differ from a fresh pack using `profile`.
pub fn check_game_with_profile(dir: &Path, profile: ModelProfile) -> Result<Vec<String>> {
    let p = pack_game_with_profile(dir, profile)?;
    let mut stale = Vec::new();
    for i in 0..p.pages.len() {
        let (path, _, same) = page_file(dir, &p, i)?;
        if !same {
            stale.push(path.display().to_string());
        }
    }
    let extra = extra_pages(dir, &p);
    stale.extend(extra.iter().map(|e| e.display().to_string()));
    for built in &p.skeletons {
        let path = json_path(dir, &built.name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(built.json.as_str()) {
            stale.push(path.display().to_string());
        }
    }
    let extra = extra_skeletons(dir, &p);
    stale.extend(extra.iter().map(|e| e.display().to_string()));
    let generated = dir.join("src/skeletons.rs");
    let stale_table = match skeleton_table(&p.skeletons, p.engine)? {
        Some(text) => std::fs::read_to_string(&generated).ok() != Some(text),
        None => is_generated(&generated),
    };
    if stale_table {
        stale.push(generated.display().to_string());
    }
    let table = dir.join("src/sprites.rs");
    if std::fs::read_to_string(&table).ok() != Some(rust_table(&p)) {
        stale.push(table.display().to_string());
    }
    let videos = dir.join("src/videos.rs");
    let stale_videos = if p.videos.is_empty() {
        is_generated(&videos)
    } else {
        std::fs::read_to_string(&videos).ok() != Some(video_table(&p.videos, p.engine))
    };
    if stale_videos {
        stale.push(videos.display().to_string());
    }
    stale.extend(check_models_stale(dir, &p.models, p.engine));
    stale.extend(check_splats_stale(dir, &p.splats, p.engine));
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
    run_with_profile(root, which, check, ModelProfile::Portable)
}

/// `cargo xtask assets` with an explicit `L3D2` model cook profile.
pub fn run_with_profile(
    root: &Path,
    which: Games,
    check: bool,
    profile: ModelProfile,
) -> Result<bool> {
    let mut ok = true;
    for dir in select(root, which)? {
        if check {
            for path in check_game_with_profile(&dir, profile)? {
                println!("stale: {path}");
                ok = false;
            }
        } else {
            let p = pack_game_with_profile(&dir, profile)?;
            write_game(&dir, &p)?;
            for warning in p.skeletons.iter().flat_map(|b| &b.warnings) {
                println!("warning: {warning}");
            }
            let models = p.models.iter().flat_map(|m| &m.warnings);
            for warning in models.chain(p.splats.iter().flat_map(|s| &s.warnings)) {
                println!("warning: {warning}");
            }
            let (f, n) = (p.rects.len(), p.pages.len());
            println!("{}: {f} frames on {n} page(s)", dir.display());
        }
    }
    Ok(ok)
}
