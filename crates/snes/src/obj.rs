//! The sprites of a picture. Each image that a sprite shows is turned into tiles once and kept until its tiles are
//! needed for another, so most pictures only say where the sprites are.

use crate::png::{Page, decode_atlas_page};
use crate::ppu::{PpuFrame, bgr555_to_rgb};
use crate::shape;
use alloc::vec::Vec;
use game::{Rgba, SourceRect, SpriteId};

/// What an image shows: everything that its tiles depend on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Look {
    pub art: Art,
    /// The size on the screen.
    pub size: [u16; 2],
    /// A tint and a flash, or the colour of a shape.
    pub tint: [u32; 2],
    pub flips: [bool; 2],
    pub source: Option<SourceRect>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Art {
    /// A sprite and its frame.
    Sprite(SpriteId, u16),
    Rect,
    Ellipse,
}

/// Whether two looks are the same. A function of its own, since in a loop the compiler would load all of both first.
#[inline(never)]
fn same(a: &Look, b: &Look) -> bool {
    a.size == b.size
        && a.art == b.art
        && a.tint == b.tint
        && a.flips == b.flips
        && a.source == b.source
}

/// One hardware sprite of an image.
#[derive(Clone, Copy)]
struct Piece {
    at: [u16; 2],
    /// The second word of its OAM entry: the tile, the palette and the priority.
    attributes: u16,
    large: bool,
}

struct Image {
    look: Look,
    /// The picture that used it last.
    seen: u16,
    pieces: Vec<Piece>,
}

#[derive(Default)]
struct Palette {
    colors: Vec<u16>,
    /// How many pieces use it.
    users: u16,
}

/// Which tiles and colours are in use.
#[derive(Default)]
struct Room {
    /// A bit for each tile, in rows of 16.
    used: [u16; 8],
    palettes: [Palette; 8],
}

#[derive(Default)]
pub(crate) struct Sprites {
    images: Vec<Image>,
    /// The pages of the atlases by their address. One that cannot be read shows nothing.
    pages: Vec<(usize, Option<Page>)>,
    room: Room,
    picture: u16,
    /// The image found last, which the next sprite often shows too.
    pub last: usize,
    /// Whether images got other places in the list since somebody last asked.
    pub moved: bool,
    /// How many hardware sprites the picture has so far.
    pub count: u8,
}

/// Behind BG3 and in front of BG1.
const PRIORITY: u16 = 2 << 12;

impl Sprites {
    pub fn start(&mut self) {
        self.picture = self.picture.wrapping_add(1);
        self.count = 0;
    }

    /// Shows `look` with its top left corner at `x`, `y`, which are less than 32768 pixels from the screen.
    pub fn show(&mut self, frame: &mut PpuFrame, look: &Look, corner: [i32; 2]) {
        let [x, y] = corner.map(|c| c as u16);
        // Images are kept in the order in which they were first shown, so the next one is likely the one after.
        let at = |i: usize| {
            self.images
                .get(i)
                .is_some_and(|image| same(&image.look, look))
        };
        let found = if at(self.last) {
            Some(self.last)
        } else if at(self.last + 1) {
            Some(self.last + 1)
        } else {
            self.images.iter().position(|image| same(&image.look, look))
        };
        let index = found.unwrap_or_else(|| {
            let pieces = self.make(frame, look).unwrap_or_default();
            self.images.push(Image {
                look: *look,
                seen: 0,
                pieces,
            });
            self.images.len() - 1
        });
        self.last = index;
        self.place(frame, index, [x, y]);
    }

    /// Shows the image at `index` of the list with its top left corner at `x`, `y`.
    pub fn place(&mut self, frame: &mut PpuFrame, index: usize, [x, y]: [u16; 2]) {
        let image = &mut self.images[index];
        image.seen = self.picture;
        for piece in &image.pieces {
            // What is above or to the left of the screen is a large number here.
            let px = x.wrapping_add(piece.at[0]);
            let py = y.wrapping_add(piece.at[1]);
            let before = if piece.large { 15 } else { 7 };
            if px.wrapping_add(before) >= 256 + before
                || py.wrapping_add(before) >= 224 + before
                || self.count >= 128
            {
                continue;
            }
            // The PPU draws the first sprite in front, and the game gives the one in front last.
            frame.set_sprite(
                127 - self.count,
                px,
                py as u8,
                piece.attributes,
                piece.large,
            );
            self.count += 1;
        }
    }

    /// Makes the tiles of an image, in blocks of 16x16 and, where they are enough, 8x8 pixels.
    fn make(&mut self, frame: &mut PpuFrame, look: &Look) -> Option<Vec<Piece>> {
        let Sprites {
            images,
            pages,
            room,
            picture,
            moved,
            ..
        } = self;
        if images.len() >= 128 {
            forget(images, room, *picture);
            *moved = true;
        }
        let pixels = match look.art {
            Art::Sprite(sprite, at) => Pixels::of_sprite(pages, look, sprite, at)?,
            _ => Pixels::of_shape(look),
        };
        let mut pieces = Vec::new();
        let [w, h] = look.size.map(usize::from);
        for y in (0..h).step_by(16) {
            for x in (0..w).step_by(16) {
                let large = w - x > 8 || h - y > 8;
                let size = if large { 16 } else { 8 };
                let mut block = [0u8; 256];
                for (row, line) in block.chunks_exact_mut(16).enumerate().take(size.min(h - y)) {
                    pixels.row(x, y + row, &mut line[..size.min(w - x)]);
                }
                let wanted = pixels.colors_of(&block);
                if wanted.is_empty() {
                    continue;
                }
                let free = room.find(&wanted, large).or_else(|| {
                    forget(images, room, *picture);
                    *moved = true;
                    room.find(&wanted, large)
                });
                let Some((palette, tile)) = free else {
                    continue;
                };
                let slots = room.take(frame, palette, tile, large, &wanted);
                let quarters = [(0, 0), (1, 8), (16, 128), (17, 136)];
                for (i, at) in quarters.into_iter().take(if large { 4 } else { 1 }) {
                    frame.set_obj_tile(tile + i, &encode(&block[at..], &slots));
                }
                pieces.push(Piece {
                    at: [x as u16, y as u16],
                    attributes: tile as u16 | (palette as u16) << 9 | PRIORITY,
                    large,
                });
            }
        }
        Some(pieces)
    }
}

/// Drops the images that `picture` has not shown, with their tiles and colours.
fn forget(images: &mut Vec<Image>, room: &mut Room, picture: u16) {
    images.retain(|image| {
        let keep = image.seen == picture;
        for piece in image.pieces.iter().filter(|_| !keep) {
            room.release(piece);
        }
        keep
    });
}

/// The tiles of a sprite of 16x16 pixels, as bits of a row.
fn tile_bits(tile: usize, large: bool) -> u16 {
    (if large { 3 } else { 1 }) << (tile % 16)
}

impl Room {
    /// A palette that has the colours of `wanted`, or room for them, and free tiles. Small sprites get the last free
    /// tile, so that the large ones find four together.
    fn find(&self, wanted: &[(u8, u16)], large: bool) -> Option<(usize, usize)> {
        let fits = |palette: &Palette| {
            let new = wanted.iter().filter(|c| !palette.colors.contains(&c.1));
            palette.colors.len() + new.count() <= 15
        };
        let palette = self.palettes.iter().position(fits)?;
        let tile = if large {
            let free =
                |t: &usize| (self.used[t / 16] | self.used[t / 16 + 1]) & tile_bits(*t, true) == 0;
            (0..8)
                .step_by(2)
                .flat_map(|row| (0..16).step_by(2).map(move |col| row * 16 + col))
                .find(free)?
        } else {
            (0..128)
                .rev()
                .find(|t| self.used[t / 16] & tile_bits(*t, false) == 0)?
        };
        Some((palette, tile))
    }

    /// Takes what [`Room::find`] found, and returns the number in the palette of each colour of the page.
    fn take(
        &mut self,
        frame: &mut PpuFrame,
        palette: usize,
        tile: usize,
        large: bool,
        wanted: &[(u8, u16)],
    ) -> [u8; 256] {
        self.used[tile / 16] |= tile_bits(tile, large);
        if large {
            self.used[tile / 16 + 1] |= tile_bits(tile, large);
        }
        let room = &mut self.palettes[palette];
        room.users += 1;
        let mut slots = [0u8; 256];
        for &(index, color) in wanted {
            let slot = room
                .colors
                .iter()
                .position(|c| *c == color)
                .unwrap_or_else(|| {
                    room.colors.push(color);
                    frame.set_cgram(128 + palette * 16 + room.colors.len(), color);
                    room.colors.len() - 1
                });
            slots[usize::from(index)] = slot as u8 + 1;
        }
        slots
    }

    fn release(&mut self, piece: &Piece) {
        let tile = usize::from(piece.attributes & 0x7F);
        let bits = tile_bits(tile, piece.large);
        self.used[tile / 16] &= !bits;
        if piece.large {
            self.used[tile / 16 + 1] &= !bits;
        }
        let palette = &mut self.palettes[usize::from(piece.attributes >> 9 & 7)];
        palette.users -= 1;
        if palette.users == 0 {
            palette.colors.clear();
        }
    }
}

/// Where the pixels of an image come from. A pixel is the number of a colour, and 0 is clear.
enum Source<'a> {
    Page {
        page: &'a Page,
        xs: Vec<u16>,
        ys: Vec<u16>,
    },
    /// The first and the last but one pixel of each row.
    Shape(Vec<[u16; 2]>),
}

struct Pixels<'a> {
    source: Source<'a>,
    tint: [u32; 2],
}
