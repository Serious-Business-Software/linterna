//! A game's images, read from its atlas once and kept as small as they can be.

use crate::ink::{FULL, NONE, luma};
use crate::plane::PAIR;
use crate::png;
use alloc::{collections::BTreeMap, vec, vec::Vec};
use game::{Atlas, AtlasRect, Rgba, SpriteId};

/// One frame of a sprite.
pub(crate) struct Image {
    pub size: [i32; 2],
    pixels: Pixels,
}

enum Pixels {
    /// Only black, white and clear: rows of [`Pair`](crate::plane::Pair)s.
    Bits(Vec<u8>),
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
        let mut bits = Vec::with_capacity(stride(size) * size[1] as usize);
        for row in greys.chunks_exact(size[0] as usize) {
            for few in row.chunks(32) {
                let one = |on: &dyn Fn(&[u8; 2]) -> bool| {
                    let all = few
                        .iter()
                        .fold(0, |all, pixel| all << 1 | u32::from(on(pixel)));
                    all << (32 - few.len())
                };
                bits.extend(one(&|[_, alpha]| *alpha >= FULL).to_be_bytes());
                bits.extend(one(&|[light, alpha]| light.min(alpha) >= &FULL).to_be_bytes());
            }
        }
        let pixels = Pixels::Bits(bits);
        Image { size, pixels }
    }

    /// The brightness and alpha of a pixel inside the image.
    pub fn at(&self, x: i32, y: i32) -> [u8; 2] {
        match &self.pixels {
            Pixels::Greys(greys) => greys[(y * self.size[0] + x) as usize],
            Pixels::Bits(_) => {
                let row = self.bits(y).unwrap_or(&[]);
                let shows = (x / 32) as usize * PAIR + (x % 32 / 8) as usize;
                [shows + 4, shows].map(|at| 255 * (row[at] >> (7 - x % 8) & 1))
            }
        }
    }

    /// Row `y` of an image without greys.
    pub fn bits(&self, y: i32) -> Option<&[u8]> {
        match &self.pixels {
            Pixels::Bits(bits) => {
                let long = stride(self.size);
                bits.get(y as usize * long..)?.get(..long)
            }
            Pixels::Greys(_) => None,
        }
    }

    fn memory(&self) -> usize {
        match &self.pixels {
            Pixels::Bits(bits) => bits.len(),
            Pixels::Greys(greys) => greys.len() * 2,
        }
    }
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
