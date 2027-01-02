//! Text: the engine's layout, with letters that are only ever black or white.

use crate::canvas::{Canvas, inside, put};
use crate::ink::luma;
use crate::place::Place;
use crate::plane::{Plane, near};
use crate::png::Rows;
use alloc::collections::BTreeMap;
use fixed::{Fx, WorldPos};
use game::text::{Align, DEFAULT_FONT, DEFAULT_FONT_BITS, FontAsset, FontId, LayoutRoom};
use game::{BlendMode, Rgba, TextEffect};

/// A text item, whichever kind it is.
pub(crate) struct Words<'a> {
    pub pos: &'a WorldPos,
    pub text: &'a str,
    pub font: FontId,
    pub px: u16,
    pub color: Rgba,
    pub align: Align,
    pub max_width: Option<Fx>,
    pub effect: Option<TextEffect>,
}

/// The letters of every font used so far, and room to lay out the next text.
#[derive(Default)]
pub(crate) struct Fonts {
    /// By where the font is in memory: its atlas, a pixel being ink from half its coverage up.
    atlases: BTreeMap<usize, Option<Plane>>,
    room: LayoutRoom,
}

impl Fonts {
    /// Reads the letters of a font and its fallbacks, unless they are kept already.
    pub fn read(&mut self, font: FontId) {
        for asset in font.assets() {
            self.atlases.entry(key(asset)).or_insert_with(|| {
                let [w, h] = asset.font().atlas_size.map(|v| v as i32);
                if core::ptr::eq(asset, &DEFAULT_FONT)
                    && let Some(plane) = Plane::of([w, h], DEFAULT_FONT_BITS)
                {
                    return Some(plane);
                }
                let mut rows = Rows::open(asset.atlas)?;
                if rows.size != asset.font().atlas_size {
                    return None;
                }
                let (mut plane, bytes) = (Plane::new([w, h]), rows.bytes);
                for y in 0..h {
                    for (x, pixel) in (0..w).zip(rows.row()?.chunks_exact(bytes)) {
                        if pixel[0] >= 128 {
                            plane.set(x, y);
                        }
                    }
                }
                Some(plane)
            });
        }
    }

    pub fn memory(&self) -> usize {
        self.atlases.values().flatten().map(Plane::memory).sum()
    }
}

fn key(asset: &'static FontAsset) -> usize {
    core::ptr::from_ref(asset) as usize
}

/// Whether letters of this colour are white, or `None` when they do not show: no letter is ever a pattern.
fn ink(color: Rgba) -> Option<bool> {
    (color.a >= 128).then(|| luma(color) >= 128)
}

/// The copies of the letters an effect puts under them: how far right and down in layout pixels, and their colour.
fn copies(effect: Option<TextEffect>) -> ([[i32; 2]; 8], usize, Rgba) {
    let mut by = [[0; 2]; 8];
    match effect {
        None => (by, 0, Rgba::rgb(0, 0, 0)),
        Some(TextEffect::Shadow { color, offset }) => {
            by[0] = offset.map(i32::from);
            (by, 1, color.rgba())
        }
        Some(TextEffect::Outline { color, width }) => {
            let around = [-1, 0, 1]
                .into_iter()
                .flat_map(|y| [-1, 0, 1].map(|x| [x, y]));
            for (by, way) in by.iter_mut().zip(around.filter(|way| *way != [0, 0])) {
                *by = way.map(|v| v * i32::from(width));
            }
            (by, 8, color.rgba())
        }
    }
}

impl Canvas {
    /// Draws a text item. `false` when its font cannot be read or is packed at no size.
    pub fn words(
        &mut self,
        fonts: &mut Fonts,
        place: &Place,
        words: &Words,
        blend: BlendMode,
    ) -> bool {
        fonts.read(words.font);
        let Fonts { atlases, room } = fonts;
        let (px, wide) = (words.px, words.max_width);
        let laid = words
            .font
            .scaled_layout_into(px, words.text, wide, words.align, room);
        let Some(size) = laid else {
            return false;
        };
        // A length of the layout, in raw units of the space.
        let scaled = |v: i64| v * i64::from(px) / i64::from(size);
        let room_for = wide.map_or(scaled(room.laid.width.raw().into()), |w| w.raw().into());
        let left = match words.align {
            Align::Left => 0,
            Align::Center => -room_for / 2,
            Align::Right => -room_for,
        };
        let (under, count, color) = copies(words.effect);
        let under = under[..count].iter().map(|by| (*by, ink(color)));
        let mut whole = true;
        for (shift, white) in under.chain([([0; 2], ink(words.color))]) {
            let Some(white) = white else {
                continue;
            };
            let [dx, dy] = shift.map(|v| i64::from(Fx::from_int(v).raw()));
            for glyph in &room.laid.glyphs {
                let asset = words.font.assets().nth(usize::from(glyph.font));
                let Some(Some(plane)) = asset.and_then(|a| atlases.get(&key(a))) else {
                    whole = false;
                    continue;
                };
                let one = i64::from(Fx::ONE.raw());
                let [x, y] = [glyph.x, glyph.y].map(|v| i64::from(v.raw()));
                let [w, h] = [glyph.width, glyph.height].map(i64::from);
                let across = |v: i64| place.edge(0, words.pos, left + dx + scaled(v));
                let down = |v: i64| place.edge(1, words.pos, place.up_raw(-(dy + scaled(v))));
                let to = [across(x), down(y), across(x + w * one), down(y + h * one)];
                let from = [
                    glyph.atlas[0] as i32,
                    glyph.atlas[1] as i32,
                    w as i32,
                    h as i32,
                ];
                self.glyph(plane, from, to, white, blend);
            }
        }
        whole
    }

    /// Draws the part `from` of a font's atlas, as left, top, width and height, over the box `to`.
    fn glyph(
        &mut self,
        plane: &Plane,
        from: [i32; 4],
        to: [i32; 4],
        white: bool,
        blend: BlendMode,
    ) {
        let [x, y, w, h] = from;
        let [left, top, right, bottom] = to;
        let (wide, high) = (right - left, bottom - top);
        let rows = self.rows(top, bottom);
        if wide != w {
            for row in rows {
                let line = y + near(row - top, high, h);
                let on = |at: i32| plane.at(x + near(at - left, wide, w), line);
                self.dots(row, left, right, blend, |at| on(at).then_some(white));
            }
            return;
        }
        // Clip once per glyph. Walk down each word so every row shares
        // the same source column and edge mask, including clipped glyphs.
        let (x0, x1) = (left.max(self.clip[0]), right.min(self.clip[2]));
        if x0 >= x1 || rows.is_empty() {
            return;
        }
        let count = rows.len() as u32;
        self.work.spans += count;
        self.work.pixels += (x1 - x0) as u32 * count;
        let color = if white { u32::MAX } else { 0 };
        for word in x0 / 32..=(x1 - 1) / 32 {
            let mask = inside(word, x0, x1);
            let source = x + word * 32 - left;
            for row in rows.clone() {
                let offset = row - top;
                let line = y + if high == h {
                    offset
                } else {
                    near(offset, high, h)
                };
                let shows = plane.run(source, line) & mask;
                put(self.frame.row_mut(row), word as usize, shows, color, blend);
            }
        }
    }
}
