//! A game's images, read from its atlas once and kept as small as they can be.

use crate::ink::{FULL, NONE, luma};
use crate::png;
use alloc::{collections::BTreeMap, vec, vec::Vec};
use game::{Atlas, AtlasRect, Rgba, SpriteId};

/// One frame of a sprite.
pub(crate) struct Image {
    pub size: [i32; 2],
    pixels: Pixels,
}

enum Pixels {
    /// Only black, white and clear: for each 32 pixels of a row, the ones that show and the ones that are white.
    Bits(Vec<[u32; 2]>),
    /// Brightness and alpha.
    Greys(Vec<[u8; 2]>),
}

impl Image {
    fn new(size: [i32; 2], greys: Vec<[u8; 2]>) -> Image {
        let pure = |v: u8| v <= NONE || v >= FULL;
        let solid = |[light, alpha]: &[u8; 2]| *alpha <= NONE || pure(*light) && *alpha >= FULL;
        if size[0] == 0 || !greys.iter().all(solid) {
            let pixels = Pixels::Greys(greys);
            return Image { size, pixels };
        }
        let mut words = Vec::with_capacity(greys.len().div_ceil(32));
        for run in greys
            .chunks(size[0] as usize)
            .flat_map(|row| row.chunks(32))
        {
            let mut word = [0; 2];
            for (i, [light, alpha]) in run.iter().enumerate() {
                let shows = u32::from(*alpha >= FULL) << (31 - i);
                word[0] |= shows;
                word[1] |= if *light >= FULL { shows } else { 0 };
            }
            words.push(word);
        }
        let pixels = Pixels::Bits(words);
        Image { size, pixels }
    }

    /// The brightness and alpha of a pixel inside the image.
    pub fn at(&self, x: i32, y: i32) -> [u8; 2] {
        let (x, y, w) = (x as usize, y as usize, self.size[0] as usize);
        match &self.pixels {
            Pixels::Greys(greys) => greys[y * w + x],
            Pixels::Bits(words) => {
                let word = words[y * w.div_ceil(32) + x / 32];
                [1, 0].map(|k| {
                    if word[k] << (x % 32) >> 31 == 1 {
                        255
                    } else {
                        0
                    }
                })
            }
        }
    }

    /// The pixels that show and the white ones, of the 32 from `x` on in row `y`, which may start before the image or
    /// go past it. `None` for an image with greys.
    pub fn bits(&self, x: i32, y: i32) -> Option<[u32; 2]> {
        let Pixels::Bits(words) = &self.pixels else {
            return None;
        };
        let wide = (self.size[0] + 31) / 32;
        let word = |n: i32| {
            let here = (0..wide)
                .contains(&n)
                .then(|| words[(y * wide + n) as usize]);
            here.unwrap_or([0; 2])
        };
        let (n, off) = (x.div_euclid(32), x.rem_euclid(32));
        if off == 0 {
            return Some(word(n));
        }
        let (a, b) = (word(n), word(n + 1));
        Some([0, 1].map(|k| a[k] << off | b[k] >> (32 - off)))
    }

    fn memory(&self) -> usize {
        match &self.pixels {
            Pixels::Bits(words) => words.len() * 8,
            Pixels::Greys(greys) => greys.len() * 2,
        }
    }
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

/// Every image read so far; `None` for one that could not be.
#[derive(Default)]
pub(crate) struct Images(BTreeMap<Key, Option<Image>>);

impl Images {
    /// A frame of a sprite, reading all the sprite's frames the first time one is wanted.
    pub fn get(&mut self, sprite: SpriteId, frame: u16) -> Option<&Image> {
        let key = key(sprite.atlas(), sprite.rect(frame)?);
        if !self.0.contains_key(&key) {
            self.read(sprite);
        }
        self.0.get(&key)?.as_ref()
    }

    /// Reads the frames of `sprite` that are not kept yet, going over each page they are on once.
    pub fn read(&mut self, sprite: SpriteId) {
        let atlas = sprite.atlas();
        let mut wanted: Vec<AtlasRect> = (0..sprite.frames())
            .filter_map(|f| sprite.rect(f))
            .collect();
        wanted.retain(|r| !self.0.contains_key(&key(atlas, *r)));
        while let Some(page) = wanted.first().map(|r| r.page) {
            let blank = |r: &AtlasRect| vec![[0; 2]; usize::from(r.w) * usize::from(r.h)];
            let mut found: Vec<(AtlasRect, Vec<[u8; 2]>)> = Vec::new();
            found.extend(
                wanted
                    .iter()
                    .filter(|r| r.page == page)
                    .map(|r| (*r, blank(r))),
            );
            wanted.retain(|r| r.page != page);
            let file = atlas.pages.get(usize::from(page)).copied().unwrap_or(&[]);
            let size = png::rows(file, |y, row, bytes| {
                for (r, greys) in &mut found {
                    let line = y.wrapping_sub(u32::from(r.y)) as usize;
                    let (x, w) = (usize::from(r.x), usize::from(r.w));
                    let (Some(from), true) = (row.get(x * bytes..), line < usize::from(r.h)) else {
                        continue;
                    };
                    let to = &mut greys[line * w..(line + 1) * w];
                    for (to, from) in to.iter_mut().zip(from.chunks_exact(bytes)) {
                        *to = grey(from);
                    }
                }
            });
            for (r, greys) in found {
                let [w, h] = size.unwrap_or([0; 2]);
                let on_page =
                    u32::from(r.x) + u32::from(r.w) <= w && u32::from(r.y) + u32::from(r.h) <= h;
                let image = on_page.then(|| Image::new([r.w, r.h].map(i32::from), greys));
                self.0.insert(key(atlas, r), image);
            }
        }
    }

    /// Bytes of pixels kept.
    pub fn memory(&self) -> usize {
        self.0.values().flatten().map(Image::memory).sum()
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
