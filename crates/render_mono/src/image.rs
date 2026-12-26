//! A game's images, read from its atlas once and kept as small as they can be.

use crate::ink::{FULL, NONE, luma};
use crate::plane::PAIR;
use crate::png::Rows;
use alloc::{collections::BTreeMap, vec::Vec};
use game::one_bit::BitPage;
use game::{Atlas, AtlasRect, Rgba, SpriteId};

/// One frame of a sprite.
pub(crate) struct Image {
    pub size: [i32; 2],
    pixels: Pixels,
}

enum Pixels {
    /// Only black, white and clear: rows of [`Pair`](crate::plane::Pair)s.
    Bits(Vec<u8>),
    /// The same from this place on in a page of the program.
    Page(BitPage<'static>, [i32; 2]),
    /// Brightness and alpha.
    Greys(Vec<[u8; 2]>),
}

impl Image {
    fn new(size: [i32; 2], greys: Vec<[u8; 2]>) -> Image {
        let mut bits = Vec::new();
        let wide = size[0].max(1) as usize;
        let solid = greys.chunks_exact(wide).all(|row| pairs(row, &mut bits));
        let pixels = if solid && size[0] > 0 {
            Pixels::Bits(bits)
        } else {
            Pixels::Greys(greys)
        };
        Image { size, pixels }
    }

    /// A frame of a page, left where it is.
    fn on(page: BitPage<'static>, r: AtlasRect) -> Option<Image> {
        let pixels = Pixels::Page(page, [r.x, r.y].map(i32::from));
        let size = [r.w, r.h].map(i32::from);
        inside(&r, page.size()).then_some(Image { size, pixels })
    }

    /// The brightness and alpha of a pixel inside the image.
    pub fn at(&self, x: i32, y: i32) -> [u8; 2] {
        match &self.pixels {
            Pixels::Greys(greys) => greys[(y * self.size[0] + x) as usize],
            _ => {
                let (row, first) = self.bits(y).unwrap_or((&[], 0));
                let x = first + x;
                let shows = (x / 32) as usize * PAIR + (x % 32 / 8) as usize;
                [shows + 4, shows].map(|at| 255 * (row[at] >> (7 - x % 8) & 1))
            }
        }
    }

    /// Row `y` of an image without greys, and the place in it of the image's first pixel. What is before and after the
    /// image may be another one.
    pub fn bits(&self, y: i32) -> Option<(&[u8], i32)> {
        match &self.pixels {
            Pixels::Bits(bits) => {
                let long = stride(self.size);
                Some((bits.get(y as usize * long..)?.get(..long)?, 0))
            }
            Pixels::Page(page, [left, top]) => Some((page.row((top + y) as u32), *left)),
            Pixels::Greys(_) => None,
        }
    }

    fn memory(&self) -> usize {
        match &self.pixels {
            Pixels::Bits(bits) => bits.len(),
            Pixels::Page(..) => 0,
            Pixels::Greys(greys) => greys.len() * 2,
        }
    }
}

/// Adds a row's pixels to `bits`, or gives `false` when one of them is neither black, white nor clear.
fn pairs(row: &[[u8; 2]], bits: &mut Vec<u8>) -> bool {
    let pure = |v: u8| v <= NONE || v >= FULL;
    for few in row.chunks(32) {
        let mut pair = [0u32; 2];
        for (x, &[light, alpha]) in few.iter().enumerate() {
            let bit = 1 << (31 - x);
            match alpha {
                0..=NONE => {}
                FULL.. if pure(light) => {
                    pair[0] |= bit;
                    pair[1] |= if light >= FULL { bit } else { 0 };
                }
                _ => return false,
            }
        }
        bits.extend(pair.iter().flat_map(|bits| bits.to_be_bytes()));
    }
    true
}

/// Whether a frame is all on a page of this size.
fn inside(r: &AtlasRect, [w, h]: [u32; 2]) -> bool {
    u32::from(r.x) + u32::from(r.w) <= w && u32::from(r.y) + u32::from(r.h) <= h
}

/// The bytes of a row.
fn stride(size: [i32; 2]) -> usize {
    (size[0] as usize).div_ceil(32) * PAIR
}

/// The atlas and the place in it that a frame was packed at.
type Key = (usize, u16, [u16; 4]);

fn key(atlas: &'static Atlas, r: AtlasRect) -> Key {
    (
        core::ptr::from_ref(atlas) as usize,
        r.page,
        [r.x, r.y, r.w, r.h],
    )
}

/// A frame whose page is being unpacked.
struct Part {
    rect: AtlasRect,
    /// Its rows so far. Only a frame with greys takes the memory for them.
    bits: Vec<u8>,
    greys: Vec<[u8; 2]>,
}

impl Part {
    fn row(&mut self, pixels: &[u8], bytes: usize) {
        let greys = pixels.chunks_exact(bytes).map(grey);
        // Greys that are nearly black or white count as such only when all of a frame's do.
        let exact =
            |[light, alpha]: [u8; 2]| alpha == 0 || alpha == 255 && matches!(light, 0 | 255);
        if self.greys.is_empty() && greys.clone().all(exact) {
            let row: Vec<[u8; 2]> = greys.collect();
            pairs(&row, &mut self.bits);
            return;
        }
        let bits = core::mem::take(&mut self.bits);
        if !bits.is_empty() {
            let size = [self.rect.w, self.rect.h].map(i32::from);
            let high = (bits.len() / stride(size)) as i32;
            let pixels = Pixels::Bits(bits);
            let above = Image { size, pixels };
            let all = (0..high).flat_map(|y| (0..size[0]).map(move |x| (x, y)));
            self.greys.extend(all.map(|(x, y)| above.at(x, y)));
        }
        self.greys.extend(greys);
    }

    fn image(self) -> Image {
        let size = [self.rect.w, self.rect.h].map(i32::from);
        if !self.greys.is_empty() {
            return Image::new(size, self.greys);
        }
        let pixels = Pixels::Bits(self.bits);
        Image { size, pixels }
    }
}

/// A page that is being unpacked, and its frames from the top. All of them are read, since a page read again for
/// another sprite takes as long again.
struct Reading {
    atlas: &'static Atlas,
    page: u16,
    rows: Option<Rows<'static>>,
    parts: Vec<Part>,
}

impl Reading {
    fn new(atlas: &'static Atlas, page: u16) -> Reading {
        let file = atlas.pages.get(usize::from(page)).copied().unwrap_or(&[]);
        let mut rects: Vec<AtlasRect> = atlas.rects.to_vec();
        rects.retain(|r| r.page == page);
        rects.sort_unstable_by_key(|r| (r.y, key(atlas, *r)));
        rects.dedup();
        let part = |rect| Part {
            rect,
            bits: Vec::new(),
            greys: Vec::new(),
        };
        Reading {
            atlas,
            page,
            rows: Rows::open(file),
            parts: rects.into_iter().map(part).collect(),
        }
    }

    /// Reads rows until about `most` pixels are read, which is then less by those, and gives whether that was all.
    fn go_on(&mut self, most: &mut u32) -> bool {
        let Some(rows) = &mut self.rows else {
            return true;
        };
        while !rows.is_done() && *most > 0 {
            let (y, bytes) = (rows.next, rows.bytes);
            *most = most.saturating_sub(rows.size[0]);
            let Some(row) = rows.row() else {
                self.rows = None;
                return true;
            };
            for part in &mut self.parts {
                let r = part.rect;
                let Some(line) = y.checked_sub(r.y.into()) else {
                    break;
                };
                let (x, w) = (usize::from(r.x), usize::from(r.w));
                let across = x * bytes..(x + w) * bytes;
                if line < r.h.into()
                    && let Some(pixels) = row.get(across)
                {
                    part.row(pixels, bytes);
                }
            }
        }
        rows.is_done()
    }
}

/// Every image read so far; `None` for one that could not be.
#[derive(Default)]
pub(crate) struct Images {
    all: BTreeMap<Key, Option<Image>>,
    /// The page that is read a little at a time.
    ahead: Option<Reading>,
}

impl Images {
    /// A frame of a sprite, reading the page it is on the first time a frame of it is wanted.
    pub fn get(&mut self, sprite: SpriteId, frame: u16) -> Option<&Image> {
        let (atlas, rect) = (sprite.atlas(), sprite.rect(frame)?);
        let key = key(atlas, rect);
        if !self.all.contains_key(&key) {
            self.prepare(atlas, rect, &mut { u32::MAX });
        }
        self.all.get(&key)?.as_ref()
    }

    /// Reads the pages that `sprite` is on, or about as many pixels of them as `most` says, which is then less by those.
    /// Gives whether all of the sprite is there.
    pub fn read(&mut self, sprite: SpriteId, most: &mut u32) -> bool {
        let atlas = sprite.atlas();
        for rect in (0..sprite.frames()).filter_map(|frame| sprite.rect(frame)) {
            let missing = !self.all.contains_key(&key(atlas, rect));
            if missing && !self.prepare(atlas, rect, most) {
                return false;
            }
        }
        true
    }

    /// Reads more of the page that `rect` is on.
    fn prepare(&mut self, atlas: &'static Atlas, rect: AtlasRect, most: &mut u32) -> bool {
        let file = atlas.pages.get(usize::from(rect.page)).copied();
        if let Some(file) = file.filter(|file| BitPage::is(file)) {
            let image = BitPage::read(file).and_then(|page| Image::on(page, rect));
            self.all.insert(key(atlas, rect), image);
            return true;
        }
        let same = |r: &mut Reading| core::ptr::eq(r.atlas, atlas) && r.page == rect.page;
        let started = self.ahead.take_if(same);
        let mut reading = started.unwrap_or_else(|| Reading::new(atlas, rect.page));
        if !reading.go_on(most) {
            self.ahead = Some(reading);
            return false;
        }
        let size = reading.rows.map_or([0; 2], |rows| rows.size);
        for part in reading.parts {
            let rect = part.rect;
            let image = inside(&rect, size).then(|| part.image());
            self.all.insert(key(atlas, rect), image);
        }
        true
    }

    /// Bytes of pixels kept.
    pub fn memory(&self) -> usize {
        self.all.values().flatten().map(Image::memory).sum()
    }
}

/// The brightness and alpha of a pixel of one to four bytes.
fn grey(pixel: &[u8]) -> [u8; 2] {
    match *pixel {
        [v] => [v, 255],
        [v, a] => [v, a],
        [r, g, b] => [luma(Rgba::rgb(r, g, b)), 255],
        [r, g, b, a] => [luma(Rgba::rgb(r, g, b)), a],
        _ => [0; 2],
    }
}
