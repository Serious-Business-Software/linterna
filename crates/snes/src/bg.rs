//! The two backgrounds: large shapes on BG1, and text on BG3. Both keep what they show, so a picture that has the same
//! shapes and texts as the one before costs only the comparison.

use crate::obj::nearest;
use crate::ppu::{BG1_CHR_TILES, PpuFrame, pack_map_entry, rgb_to_bgr555};
use crate::shape;
use alloc::vec;
use alloc::vec::Vec;
use game::Color;
use game::text::Align;

/// The cells of a background that are on the screen.
const WIDE: usize = 32;
const HIGH: usize = 28;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fill {
    /// Left, top, right and bottom, which may be outside the screen.
    pub area: [i32; 4],
    pub color: u16,
    pub ellipse: bool,
}

/// BG1: the shapes that are too large for sprites.
#[derive(Default)]
pub(crate) struct Fills {
    /// The shapes of this picture so far, and those that BG1 shows.
    pub now: Vec<Fill>,
    shown: Vec<Fill>,
    /// How many cells show each tile. Tile 0 is clear and not counted.
    users: Vec<u16>,
    /// The colours of the six palettes that BG3 leaves, 15 in each.
    colors: Vec<u16>,
    /// What the cells of one shape have become: the entry before, the first pixel column and the one after the last,
    /// the same for the rows, and the entry after.
    done: Vec<(u16, [usize; 4], u16)>,
}

/// The first palette of BG1. BG3 uses the colours of the two before it.
const FIRST_PALETTE: u16 = 2;

impl Fills {
    /// Draws the shapes if they are not the ones that BG1 shows.
    pub fn end(&mut self, frame: &mut PpuFrame) {
        if self.now != self.shown {
            for i in 0..WIDE * HIGH {
                frame.set_bg1_entry(i % WIDE, i / WIDE, 0);
            }
            self.users.clear();
            self.users.resize(BG1_CHR_TILES, 0);
            self.colors.clear();
            core::mem::swap(&mut self.now, &mut self.shown);
            for i in 0..self.shown.len() {
                let fill = self.shown[i];
                self.draw(frame, &fill);
            }
        }
        self.now.clear();
    }

    fn draw(&mut self, frame: &mut PpuFrame, fill: &Fill) {
        let [x0, y0, x1, y1] = fill.area;
        let slot = self.slot(frame, fill.color);
        self.done.clear();
        if !fill.ellipse {
            return self.rect(frame, fill.area, slot);
        }
        for (y, row) in (y0..y1).zip(shape::ellipse((x1 - x0) as u32, (y1 - y0) as u32)) {
            let [from, to] = row.map(|x| x0 + i32::from(x));
            self.done.clear();
            self.rect(frame, [from, y, to, y + 1], slot);
        }
    }

    /// The palette of a colour and its number in there.
    fn slot(&mut self, frame: &mut PpuFrame, color: u16) -> (u16, u16) {
        let known = |colors: &[u16], color| colors.iter().position(|c| *c == color);
        let at = known(&self.colors, color).unwrap_or_else(|| {
            if self.colors.len() < 90 {
                self.colors.push(color);
                self.colors.len() - 1
            } else {
                known(&self.colors, nearest(&self.colors, color)).unwrap_or(0)
            }
        });
        let (palette, number) = (at as u16 / 15 + FIRST_PALETTE, at as u16 % 15 + 1);
        frame.set_cgram(usize::from(palette * 16 + number), self.colors[at]);
        (palette, number)
    }

    fn rect(&mut self, frame: &mut PpuFrame, [x0, y0, x1, y1]: [i32; 4], slot: (u16, u16)) {
        let [x0, x1] = [x0, x1].map(|x| x.clamp(0, 8 * WIDE as i32) as usize);
        let [y0, y1] = [y0, y1].map(|y| y.clamp(0, 8 * HIGH as i32) as usize);
        if x0 >= x1 {
            return;
        }
        for ty in y0 / 8..y1.div_ceil(8) {
            let rows = [y0.max(8 * ty) - 8 * ty, y1.min(8 * ty + 8) - 8 * ty];
            for tx in x0 / 8..x1.div_ceil(8) {
                let part = [
                    x0.max(8 * tx) - 8 * tx,
                    x1.min(8 * tx + 8) - 8 * tx,
                    rows[0],
                    rows[1],
                ];
                let before = frame.bg1_entry(tx, ty);
                let known = self.done.iter().find(|d| d.0 == before && d.1 == part);
                let after = match known {
                    Some(done) => done.2,
                    None => {
                        let after = self.cell(frame, before, part, slot);
                        self.done.push((before, part, after));
                        after
                    }
                };
                self.users[usize::from(after & 0x3FF)] += 1;
                self.users[usize::from(before & 0x3FF)] =
                    self.users[usize::from(before & 0x3FF)].saturating_sub(1);
                frame.set_bg1_entry(tx, ty, after);
            }
        }
    }

    /// Makes the tile for a cell that showed `before` and gets the colour in `part`, and returns the cell's entry.
    fn cell(
        &mut self,
        frame: &mut PpuFrame,
        before: u16,
        [x0, x1, y0, y1]: [usize; 4],
        (palette, number): (u16, u16),
    ) -> u16 {
        let whole = [x0, x1, y0, y1] == [0, 8, 0, 8];
        let old = usize::from(before & 0x3FF);
        let (mut palette, mut number) = (palette, number);
        let was = before >> 10 & 7;
        if !whole && old != 0 && was != palette {
            // A cell has one palette, so the colour becomes the nearest one of the palette that is there.
            let from = usize::from(was - FIRST_PALETTE) * 15;
            let colors = &self.colors[from..self.colors.len().min(from + 15)];
            let color = self.colors[usize::from((palette - FIRST_PALETTE) * 15 + number - 1)];
            let near = nearest(colors, color);
            number = colors.iter().position(|c| *c == near).unwrap_or(0) as u16 + 1;
            palette = was;
        }
        let mut tile = if whole { [0; 32] } else { frame.bg1_tile(old) };
        let mask = (0xFFu8 >> x0) & (0xFF00u16 >> x1) as u8;
        for y in y0..y1 {
            for (plane, at) in [2 * y, 2 * y + 1, 2 * y + 16, 2 * y + 17]
                .into_iter()
                .enumerate()
            {
                let on = if number >> plane & 1 != 0 { mask } else { 0 };
                tile[at] = tile[at] & !mask | on;
            }
        }
        let Some(free) = (1..BG1_CHR_TILES).find(|t| self.users[*t] == 0) else {
            return before;
        };
        // Another cell of the same shape must not find the tile free before this one is counted.
        frame.set_bg1_tile(free, &tile);
        pack_map_entry(free as u16, palette as u8, false, false, false)
    }
}

/// BG3: the texts.
pub(crate) struct Texts {
    /// The texts of this picture so far, and those that BG3 shows. Each is its row and column, palette, length and
    /// characters.
    now: Vec<u8>,
    shown: Vec<u8>,
    /// The colour of a text that no palette has.
    own: Option<u16>,
}

/// The colours of the eight palettes of BG3.
const HUD: [[u8; 3]; 8] = [
    [255, 255, 255],
    [245, 220, 70],
    [60, 210, 230],
    [70, 200, 90],
    [230, 60, 60],
    [245, 150, 50],
    [160, 160, 172],
    [240, 130, 190],
];

impl Texts {
    pub fn new(frame: &mut PpuFrame) -> Texts {
        for (p, [r, g, b]) in HUD.into_iter().enumerate() {
            frame.set_cgram(p * 4 + 1, rgb_to_bgr555(r, g, b));
            frame.set_cgram(p * 4 + 2, rgb_to_bgr555(12, 12, 20));
        }
        Texts {
            now: vec![],
            shown: vec![],
            own: None,
        }
    }

    /// Adds a text that starts, ends or has its middle at `px`, with its first line at `py`.
    pub fn add(
        &mut self,
        text: &str,
        [px, py]: [i32; 2],
        color: Color,
        align: Align,
        width: Option<i32>,
    ) {
        let mut palette = hud_palette_for(color);
        if let Color::Rgba(c) = color
            && palette == 0
            && (c.r < 220 || c.g < 220 || c.b < 220)
        {
            // The last palette takes the colour of a text that none has.
            palette = 7;
            self.own = Some(rgb_to_bgr555(c.r, c.g, c.b));
        }
        let most = width
            .map_or(WIDE, |w| (w.max(8) / 8) as usize)
            .clamp(1, WIDE);
        let mut row = py >> 3;
        for line in text.as_bytes().split(|b| *b == b'\n') {
            let mut rest = line;
            loop {
                let (part, after) = rest.split_at(rest.len().min(most));
                let len = part.len() as i32;
                let col = match align {
                    Align::Left => px >> 3,
                    Align::Center => (px - len * 4) >> 3,
                    Align::Right => (px - len * 8) >> 3,
                };
                if (0..HIGH as i32).contains(&row) && col > -128 && col < WIDE as i32 {
                    self.now
                        .extend([row as u8, col as u8, palette, part.len() as u8]);
                    self.now.extend_from_slice(part);
                }
                row += 1;
                rest = after;
                if rest.is_empty() {
                    break;
                }
            }
        }
    }

    /// Writes the texts if they are not the ones that BG3 shows.
    pub fn end(&mut self, frame: &mut PpuFrame) {
        let [r, g, b] = HUD[7];
        let own = self.own.take().unwrap_or(rgb_to_bgr555(r, g, b));
        frame.set_cgram(7 * 4 + 1, own);
        if self.now != self.shown {
            // What was there and is not any more becomes clear, and what stays is not written.
            let mut cells = vec![0u16; WIDE * HIGH];
            write(&self.now, |cell, entry| cells[cell] = entry);
            write(&self.shown, |cell, _| {
                frame.set_bg3_entry(cell % WIDE, cell / WIDE, cells[cell])
            });
            write(&self.now, |cell, _| {
                frame.set_bg3_entry(cell % WIDE, cell / WIDE, cells[cell])
            });
            core::mem::swap(&mut self.now, &mut self.shown);
        }
        self.now.clear();
    }
}

/// Calls `put` with each cell that `texts` has a character in and the entry of the map for it.
fn write(mut texts: &[u8], mut put: impl FnMut(usize, u16)) {
    while let [row, col, palette, len, rest @ ..] = texts {
        let (text, after) = rest.split_at(usize::from(*len));
        texts = after;
        let col = i32::from(*col as i8);
        for (i, ch) in text.iter().enumerate() {
            let x = col + i as i32;
            if *ch == b' ' || !(0..WIDE as i32).contains(&x) {
                continue;
            }
            let glyph = if (0x20..=0x7F).contains(ch) {
                *ch
            } else {
                b'?'
            } - 0x20;
            let entry = pack_map_entry(u16::from(glyph), *palette, true, false, false);
            put(usize::from(*row) * WIDE + x as usize, entry);
        }
    }
}

fn hud_palette_for(color: Color) -> u8 {
    match color {
        Color::White | Color::Clear => 0,
        Color::Yellow => 1,
        Color::Cyan => 2,
        Color::Green => 3,
        Color::Red => 4,
        Color::Orange => 5,
        Color::Gray | Color::Dim | Color::Black => 6,
        Color::Pink | Color::Purple | Color::Blue => 7,
        Color::Rgba(c) => {
            if c.r > 200 && c.g > 180 && c.b < 120 {
                1
            } else if c.b > 180 && c.g > 160 && c.r < 120 {
                2
            } else if c.g > 160 && c.r < 120 {
                3
            } else if c.r > 180 && c.g < 100 {
                4
            } else {
                0
            }
        }
    }
}
