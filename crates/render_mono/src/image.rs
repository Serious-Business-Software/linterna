//! A game's images, read from its atlas once and kept as small as they can be.

use crate::ink::{FULL, NONE, luma};
use crate::plane::Plane;
use crate::png;
use alloc::{collections::BTreeMap, vec, vec::Vec};
use game::{Atlas, AtlasRect, Rgba, SpriteId};

/// One frame of a sprite.
pub(crate) struct Image {
    pub size: [i32; 2],
    pixels: Pixels,
}

enum Pixels {
    /// Only black, white and clear: the pixels that show, and the ones that are white.
    Bits([Plane; 2]),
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
        let (mut shows, mut white) = (Plane::new(size), Plane::new(size));
        let places = (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| (x, y)));
        for ((x, y), [light, alpha]) in places.zip(greys) {
            if alpha >= FULL {
                shows.set(x, y);
                if light >= FULL {
                    white.set(x, y);
                }
            }
        }
        let pixels = Pixels::Bits([shows, white]);
        Image { size, pixels }
    }

    /// The brightness and alpha of a pixel inside the image.
    pub fn at(&self, x: i32, y: i32) -> [u8; 2] {
        match &self.pixels {
            Pixels::Greys(greys) => greys[(y * self.size[0] + x) as usize],
            Pixels::Bits([shows, white]) => {
                [white, shows].map(|plane| if plane.at(x, y) { 255 } else { 0 })
            }
        }
    }

    /// The pixels that show and the white ones, or `None` for an image with greys.
    pub fn bits(&self) -> Option<&[Plane; 2]> {
        match &self.pixels {
            Pixels::Bits(planes) => Some(planes),
            Pixels::Greys(_) => None,
        }
    }

    fn memory(&self) -> usize {
        match &self.pixels {
            Pixels::Bits(planes) => planes.iter().map(Plane::memory).sum(),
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
