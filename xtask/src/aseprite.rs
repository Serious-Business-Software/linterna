//! Reads Aseprite files (`.aseprite`, `.ase`) as the public format spec lays them out
//! (<https://github.com/aseprite/aseprite/blob/main/docs/ase-file-specs.md>): the header, frames and their
//! durations, layers and tags. Integers only. A hostile or truncated file is an error, never a panic, and sizes
//! are capped before anything is allocated from them.

use anyhow::{Context, Result, bail, ensure};

/// The widest or tallest canvas or cel accepted, in pixels.
pub const MAX_SIDE: u16 = 4096;
/// The most canvas pixels over all frames, so flattening a file is bounded too.
pub const MAX_PIXELS: u64 = 1 << 24;

/// The colour depth of a file and of every cel in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// Four bytes per pixel: red, green, blue, alpha.
    Rgba,
    /// Two bytes per pixel: value, alpha.
    Grayscale,
    /// One byte per pixel: a palette index.
    Indexed,
}

/// A parsed file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ase {
    pub width: u16,
    pub height: u16,
    pub depth: Depth,
    /// The palette entry that is transparent in every layer but the background (indexed files only).
    pub transparent_index: u8,
    pub frames: Vec<Frame>,
    pub layers: Vec<Layer>,
    pub tags: Vec<Tag>,
}

/// One frame: how long it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub duration_ms: u16,
}

/// What a layer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    Image,
    Group,
    Tilemap,
}

/// A layer, in file order (index 0 is the bottom).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub kind: LayerKind,
    pub visible: bool,
    pub background: bool,
    /// Nesting depth: 0 at the top level, one more inside each group.
    pub child_level: u16,
    /// 0 is normal; the spec lists 0 to 18.
    pub blend_mode: u16,
    /// 255 when the file does not mark layer opacity as valid.
    pub opacity: u8,
}

/// How a tag plays its frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Reverse,
    PingPong,
    PingPongReverse,
}

/// A named run of frames, `from` to `to` inclusive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub from: u16,
    pub to: u16,
    pub direction: Direction,
    /// 0 when unspecified (loop forever), otherwise how many times to play.
    pub repeat: u16,
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize, what: &str) -> Result<&'a [u8]> {
        let rest = self.bytes.len() - self.pos;
        ensure!(n <= rest, "truncated at byte {} reading {what}", self.pos);
        self.pos += n;
        Ok(&self.bytes[self.pos - n..self.pos])
    }
    fn u8(&mut self, what: &str) -> Result<u8> {
        Ok(self.take(1, what)?[0])
    }
    fn u16(&mut self, what: &str) -> Result<u16> {
        let b = self.take(2, what)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self, what: &str) -> Result<u32> {
        let b = self.take(4, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn string(&mut self, what: &str) -> Result<String> {
        let n = self.u16(what)?;
        let bytes = self.take(usize::from(n), what)?;
        String::from_utf8(bytes.to_vec()).with_context(|| format!("{what} is not UTF-8"))
    }
}

/// Parses a whole file.
pub fn parse(bytes: &[u8]) -> Result<Ase> {
    let mut r = Reader { bytes, pos: 0 };
    let size = r.u32("the header")? as usize;
    ensure!(
        r.u16("the header")? == 0xA5E0,
        "not an Aseprite file (bad magic number)"
    );
    ensure!(size >= 128, "the header says the file is only {size} bytes");
    ensure!(
        size <= bytes.len(),
        "truncated: the header says {size} bytes, the file has {}",
        bytes.len()
    );
    let frames = r.u16("the header")?;
    let (width, height) = (r.u16("the header")?, r.u16("the header")?);
    let depth = match r.u16("the header")? {
        32 => Depth::Rgba,
        16 => Depth::Grayscale,
        8 => Depth::Indexed,
        d => bail!("unknown colour depth {d}"),
    };
    let flags = r.u32("the header")?;
    let speed = r.u16("the header")?;
    r.take(8, "the header")?;
    let transparent_index = r.u8("the header")?;
    r.take(128 - 29, "the header")?;
    for (side, name) in [(width, "width"), (height, "height")] {
        ensure!(
            (1..=MAX_SIDE).contains(&side),
            "canvas {name} {side} is not 1 to {MAX_SIDE}"
        );
    }
    let pixels = u64::from(frames) * u64::from(width) * u64::from(height);
    ensure!(frames > 0, "the file has no frames");
    ensure!(
        pixels <= MAX_PIXELS,
        "{frames} frames of {width}x{height} is over the size limit"
    );
    let mut ase = Ase {
        width,
        height,
        depth,
        transparent_index,
        frames: Vec::new(),
        layers: Vec::new(),
        tags: Vec::new(),
    };
    let mut state = State { flags };
    r.bytes = &bytes[..size];
    for index in 0..frames {
        let frame = read_frame(&mut r, &mut ase, &mut state, speed)
            .with_context(|| format!("frame {index}"))?;
        ase.frames.push(frame);
    }
    validate(&ase)?;
    Ok(ase)
}

struct State {
    flags: u32,
}

fn read_frame(r: &mut Reader, ase: &mut Ase, state: &mut State, speed: u16) -> Result<Frame> {
    let start = r.pos;
    let len = r.u32("a frame header")? as usize;
    ensure!(
        r.u16("a frame header")? == 0xF1FA,
        "bad frame magic number at byte {start}"
    );
    let old_chunks = r.u16("a frame header")?;
    let duration = r.u16("a frame header")?;
    r.take(2, "a frame header")?;
    let new_chunks = r.u32("a frame header")?;
    ensure!(
        len >= 16,
        "frame at byte {start} is shorter than its header"
    );
    let body = r.take(len - 16, "a frame")?;
    let chunks = if new_chunks == 0 {
        u32::from(old_chunks)
    } else {
        new_chunks
    };
    let frame = Frame {
        duration_ms: if duration == 0 { speed } else { duration },
    };
    let mut c = Reader {
        bytes: body,
        pos: 0,
    };
    for _ in 0..chunks {
        let at = start + 16 + c.pos;
        let size = c.u32("a chunk header")? as usize;
        let kind = c.u16("a chunk header")?;
        ensure!(size >= 6, "chunk at byte {at} is shorter than its header");
        let data = c.take(size - 6, "a chunk")?;
        let mut d = Reader {
            bytes: data,
            pos: 0,
        };
        read_chunk(&mut d, kind, ase, state)
            .with_context(|| format!("chunk {kind:#06x} at byte {at}"))?;
    }
    Ok(frame)
}

fn read_chunk(d: &mut Reader, kind: u16, ase: &mut Ase, s: &mut State) -> Result<()> {
    match kind {
        0x2004 => ase.layers.push(read_layer(d, s.flags)?),
        0x2018 => {
            let n = d.u16("the tag count")?;
            d.take(8, "the tags chunk")?;
            for _ in 0..n {
                ase.tags.push(read_tag(d)?);
            }
        }
        _ => {}
    }
    Ok(())
}

fn read_layer(d: &mut Reader, header_flags: u32) -> Result<Layer> {
    let flags = d.u16("a layer")?;
    let kind = match d.u16("a layer")? {
        0 => LayerKind::Image,
        1 => LayerKind::Group,
        2 => LayerKind::Tilemap,
        k => bail!("unknown layer type {k}"),
    };
    let child_level = d.u16("a layer")?;
    d.take(4, "a layer")?;
    let blend_mode = d.u16("a layer")?;
    let opacity = d.u8("a layer")?;
    d.take(3, "a layer")?;
    Ok(Layer {
        name: d.string("a layer name")?,
        kind,
        visible: flags & 1 != 0,
        background: flags & 8 != 0,
        child_level,
        blend_mode,
        opacity: if header_flags & 1 != 0 { opacity } else { 255 },
    })
}

fn read_tag(d: &mut Reader) -> Result<Tag> {
    let (from, to) = (d.u16("a tag")?, d.u16("a tag")?);
    let direction = match d.u8("a tag")? {
        0 => Direction::Forward,
        1 => Direction::Reverse,
        2 => Direction::PingPong,
        3 => Direction::PingPongReverse,
        v => bail!("unknown tag direction {v}"),
    };
    let repeat = d.u16("a tag")?;
    d.take(10, "a tag")?;
    let name = d.string("a tag name")?;
    Ok(Tag {
        name,
        from,
        to,
        direction,
        repeat,
    })
}

fn validate(ase: &Ase) -> Result<()> {
    let frames = ase.frames.len();
    for tag in &ase.tags {
        ensure!(
            tag.from <= tag.to && usize::from(tag.to) < frames,
            "tag {:?} runs from frame {} to {} of {frames}",
            tag.name,
            tag.from,
            tag.to
        );
    }
    Ok(())
}
