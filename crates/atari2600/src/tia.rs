//! Authentic Atari 2600 NTSC TIA display & audio frame state (`160 x 192` visible scanlines),
//! 1 KB hardware RAM bank packing, and headless RGBA software scanline rendering.

use crate::palette::tia_to_rgb;
use alloc::vec;
use alloc::vec::Vec;

/// Visible TIA color clocks per scanline.
pub const WIDTH: usize = 160;
/// Visible NTSC scanlines per frame.
pub const HEIGHT: usize = 192;
/// Horizontal playfield columns (`4` TIA pixels per column).
pub const PF_COLS: usize = 40;
/// Vertical playfield bands (`4` scanlines per band).
pub const PF_ROWS: usize = 48;
/// Exact byte size of a packed [`TiaFrame`] in 3E Cartridge RAM Bank 0 (`$1000..$13FF`).
pub const PACKED_FRAME_BYTES: usize = 1024;

/// `CTRLPF` bit 0: reflect right half of playfield (`1` = reflected, `0` = asymmetric/repeated).
pub const CTRLPF_REF: u8 = 0x01;
/// `CTRLPF` bit 1: score mode (left playfield uses `COLUP0`, right playfield uses `COLUP1`).
pub const CTRLPF_SCORE: u8 = 0x02;
/// `CTRLPF` bit 2: playfield/ball priority above players and missiles.
pub const CTRLPF_PFP: u8 = 0x04;

/// One TIA player object (`GRP0` or `GRP1`) across all 192 visible scanlines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerSprite {
    /// Horizontal start coordinate (`0..160`).
    pub x: u8,
    /// `NUSIZ` lower 3 bits (`0` = 1x 8px, `5` = 2x 16px, `7` = 4x 32px, `1..=4, 6` = multi-copy).
    pub nusiz: u8,
    /// Horizontal mirror (`REFP0`/`REFP1` bit 3).
    pub reflect: bool,
    /// 8-bit bitmap (`GRP0`/`GRP1`) for each visible scanline `0..192`.
    pub lines: [u8; HEIGHT],
}

impl Default for PlayerSprite {
    fn default() -> Self {
        PlayerSprite {
            x: 0,
            nusiz: 0,
            reflect: false,
            lines: [0; HEIGHT],
        }
    }
}

impl PlayerSprite {
    pub fn clear(&mut self) {
        self.x = 0;
        self.nusiz = 0;
        self.reflect = false;
        self.lines.fill(0);
    }

    /// Returns whether this player illuminates screen pixel `(px, py)`.
    pub fn hit(&self, px: usize, py: usize) -> bool {
        if py >= HEIGHT || px >= WIDTH {
            return false;
        }
        let bits = self.lines[py];
        if bits == 0 {
            return false;
        }
        let mode = self.nusiz & 0x07;
        let (scale, copies): (usize, &[usize]) = match mode {
            0x00 => (1, &[0]),
            0x01 => (1, &[0, 16]),
            0x02 => (1, &[0, 32]),
            0x03 => (1, &[0, 16, 32]),
            0x04 => (1, &[0, 64]),
            0x05 => (2, &[0]),
            0x06 => (1, &[0, 32, 64]),
            _ => (4, &[0]),
        };
        let span = 8 * scale;
        let base_x = usize::from(self.x);
        for &offset in copies {
            let start = (base_x + offset) % WIDTH;
            let rel = if px >= start {
                px - start
            } else {
                px + WIDTH - start
            };
            if rel < span {
                let col = rel / scale;
                let bit = if self.reflect { col } else { 7 - col };
                if (bits >> bit) & 1 != 0 {
                    return true;
                }
            }
        }
        false
    }
}

/// One TIA 1-bit width-stretched moveable line object (`M0`, `M1`, or `BL`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineObject {
    /// Horizontal start coordinate (`0..160`).
    pub x: u8,
    /// Log2 width (`0` = 1px, `1` = 2px, `2` = 4px, `3` = 8px).
    pub width_shift: u8,
    /// Per-scanline enable flag across `0..192`.
    pub lines: [bool; HEIGHT],
}

impl Default for LineObject {
    fn default() -> Self {
        LineObject {
            x: 0,
            width_shift: 0,
            lines: [false; HEIGHT],
        }
    }
}

impl LineObject {
    pub fn clear(&mut self) {
        self.x = 0;
        self.width_shift = 0;
        self.lines.fill(false);
    }

    /// Enables scanlines in `[y_start, y_end)` clamped to `0..=192`.
    pub fn enable_span(&mut self, y_start: usize, y_end: usize) {
        let lo = y_start.min(HEIGHT);
        let hi = y_end.min(HEIGHT);
        for y in lo..hi {
            self.lines[y] = true;
        }
    }

    pub fn enabled_at(&self, y: usize) -> bool {
        y < HEIGHT && self.lines[y]
    }

    pub fn width(&self) -> usize {
        1_usize << (self.width_shift & 3)
    }

    pub fn hit(&self, px: usize, py: usize, copies_nusiz: Option<u8>) -> bool {
        if !self.enabled_at(py) || px >= WIDTH {
            return false;
        }
        let w = self.width();
        let copies: &[usize] = match copies_nusiz.map(|n| n & 0x07) {
            Some(0x01) => &[0, 16],
            Some(0x02) => &[0, 32],
            Some(0x03) => &[0, 16, 32],
            Some(0x04) => &[0, 64],
            Some(0x06) => &[0, 32, 64],
            _ => &[0],
        };
        let base_x = usize::from(self.x);
        for &offset in copies {
            let start = (base_x + offset) % WIDTH;
            let rel = if px >= start {
                px - start
            } else {
                px + WIDTH - start
            };
            if rel < w {
                return true;
            }
        }
        false
    }
}

/// One TIA polynomial audio channel (`AUDC`, `AUDF`, `AUDV`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TiaChannel {
    /// 4-bit polynomial distortion mode (`0..=15`).
    pub audc: u8,
    /// 5-bit frequency divider (`0..=31`).
    pub audf: u8,
    /// 4-bit linear volume (`0..=15`, `0` = silent).
    pub audv: u8,
}

/// Complete Atari 2600 NTSC TIA state for one `160 x 192` visible frame plus 2-channel audio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TiaFrame {
    pub colubk: u8,
    pub colupf: u8,
    pub colup0: u8,
    pub colup1: u8,
    pub ctrlpf: u8,
    pf_left: [[u8; 3]; PF_ROWS],
    pf_right: [[u8; 3]; PF_ROWS],
    pub player0: PlayerSprite,
    pub player1: PlayerSprite,
    pub missile0: LineObject,
    pub missile1: LineObject,
    pub ball: LineObject,
    pub audio: [TiaChannel; 2],
}

impl Default for TiaFrame {
    fn default() -> Self {
        TiaFrame::new()
    }
}

impl TiaFrame {
    pub fn new() -> TiaFrame {
        TiaFrame {
            colubk: 0x00,
            colupf: 0x0E,
            colup0: 0x0E,
            colup1: 0x0E,
            ctrlpf: 0x00,
            pf_left: [[0; 3]; PF_ROWS],
            pf_right: [[0; 3]; PF_ROWS],
            player0: PlayerSprite::default(),
            player1: PlayerSprite::default(),
            missile0: LineObject::default(),
            missile1: LineObject::default(),
            ball: LineObject::default(),
            audio: [TiaChannel::default(); 2],
        }
    }

    pub fn clear(&mut self) {
        self.colubk = 0x00;
        self.colupf = 0x0E;
        self.colup0 = 0x0E;
        self.colup1 = 0x0E;
        self.ctrlpf = 0x00;
        self.pf_left = [[0; 3]; PF_ROWS];
        self.pf_right = [[0; 3]; PF_ROWS];
        self.player0.clear();
        self.player1.clear();
        self.missile0.clear();
        self.missile1.clear();
        self.ball.clear();
        self.audio = [TiaChannel::default(); 2];
    }

    /// Left-half `[PF0, PF1, PF2]` register bytes for vertical band `row` (`0..48`).
    pub fn pf_left(&self, row: usize) -> [u8; 3] {
        self.pf_left[row]
    }

    /// Right-half `[PF0, PF1, PF2]` register bytes for vertical band `row` (`0..48`).
    pub fn pf_right(&self, row: usize) -> [u8; 3] {
        self.pf_right[row]
    }

    /// Sets raw `[PF0, PF1, PF2]` register bytes for a vertical band (`0..48`).
    pub fn set_pf_raw(&mut self, row: usize, left: [u8; 3], right: [u8; 3]) {
        if row < PF_ROWS {
            self.pf_left[row] = [left[0] & 0xF0, left[1], left[2]];
            self.pf_right[row] = [right[0] & 0xF0, right[1], right[2]];
        }
    }

    /// Applies `[PF0, PF1, PF2]` bitmasks across vertical bands `r0..r1` (`0..=48`) in bulk.
    pub fn apply_pf_rows(&mut self, r0: usize, r1: usize, left: [u8; 3], right: [u8; 3], on: bool) {
        let lo = r0.min(PF_ROWS);
        let hi = r1.min(PF_ROWS);
        let lm = [left[0] & 0xF0, left[1], left[2]];
        let rm = [right[0] & 0xF0, right[1], right[2]];
        if on {
            for r in lo..hi {
                self.pf_left[r][0] |= lm[0];
                self.pf_left[r][1] |= lm[1];
                self.pf_left[r][2] |= lm[2];
                self.pf_right[r][0] |= rm[0];
                self.pf_right[r][1] |= rm[1];
                self.pf_right[r][2] |= rm[2];
            }
        } else {
            for r in lo..hi {
                self.pf_left[r][0] &= !lm[0];
                self.pf_left[r][1] &= !lm[1];
                self.pf_left[r][2] &= !lm[2];
                self.pf_right[r][0] &= !rm[0];
                self.pf_right[r][1] &= !rm[1];
                self.pf_right[r][2] &= !rm[2];
            }
        }
    }

    /// Sets or clears playfield cell `(col, row)` (`col` in `0..40`, `row` in `0..48`), encoding
    /// authentic TIA bit ordering (`PF0` upper-nibble LSB-first, `PF1` MSB-first, `PF2` LSB-first).
    pub fn set_pf(&mut self, col: usize, row: usize, on: bool) {
        if col >= PF_COLS || row >= PF_ROWS {
            return;
        }
        let (regs, half_col) = if col < 20 {
            (&mut self.pf_left[row], col)
        } else {
            (&mut self.pf_right[row], col - 20)
        };
        let (reg_idx, mask) = pf_bit(half_col);
        if on {
            regs[reg_idx] |= mask;
        } else {
            regs[reg_idx] &= !mask;
        }
    }

    /// Reads playfield cell `(col, row)` (`col` in `0..40`, `row` in `0..48`), honoring
    /// `CTRLPF_REF` when the right half reflects `pf_left`.
    pub fn pf(&self, col: usize, row: usize) -> bool {
        if col >= PF_COLS || row >= PF_ROWS {
            return false;
        }
        let (regs, half_col) = if col < 20 {
            (&self.pf_left[row], col)
        } else if self.ctrlpf & CTRLPF_REF != 0 {
            (&self.pf_left[row], 39 - col)
        } else {
            (&self.pf_right[row], col - 20)
        };
        let (reg_idx, mask) = pf_bit(half_col);
        regs[reg_idx] & mask != 0
    }

    /// Packs this frame into the exact 1,024-byte 3E Cartridge RAM Bank 0 layout consumed directly
    /// by the 6507 TIA display kernel (`$1000..$13FF`).
    pub fn pack(&self, out: &mut [u8; PACKED_FRAME_BYTES]) {
        out.fill(0);
        for row in 0..PF_ROWS {
            out[row] = self.pf_left[row][0] & 0xF0;
            out[0x030 + row] = self.pf_left[row][1];
            out[0x060 + row] = self.pf_left[row][2];
            out[0x090 + row] = self.pf_right[row][0] & 0xF0;
            out[0x0C0 + row] = self.pf_right[row][1];
            out[0x300 + row] = self.pf_right[row][2];
        }

        out[0x0F0] = self.colubk & 0xFE;
        out[0x0F1] = self.colupf & 0xFE;
        out[0x0F2] = self.colup0 & 0xFE;
        out[0x0F3] = self.colup1 & 0xFE;
        out[0x0F4] = (self.ctrlpf & 0xCF) | ((self.ball.width_shift & 3) << 4);
        out[0x0F5] = (self.player0.nusiz & 0x07) | ((self.missile0.width_shift & 3) << 4);
        out[0x0F6] = (self.player1.nusiz & 0x07) | ((self.missile1.width_shift & 3) << 4);
        out[0x0F7] = self.player0.x.min((WIDTH - 1) as u8);
        out[0x0F8] = self.player1.x.min((WIDTH - 1) as u8);
        out[0x0F9] = self.missile0.x.min((WIDTH - 1) as u8);
        out[0x0FA] = self.missile1.x.min((WIDTH - 1) as u8);
        out[0x0FB] = self.ball.x.min((WIDTH - 1) as u8);
        out[0x0FC] = self.audio[0].audc & 0x0F;
        out[0x0FD] = self.audio[0].audf & 0x1F;
        out[0x0FE] = self.audio[0].audv & 0x0F;
        out[0x0FF] = self.audio[1].audc & 0x0F;

        out[0x100..0x1C0].copy_from_slice(&self.player0.lines);
        pack_bits(&self.missile0.lines, &mut out[0x1C0..0x1D8]);
        pack_bits(&self.missile1.lines, &mut out[0x1D8..0x1F0]);

        out[0x200..0x2C0].copy_from_slice(&self.player1.lines);
        pack_bits(&self.ball.lines, &mut out[0x2C0..0x2D8]);

        out[0x330] = self.audio[1].audf & 0x1F;
        out[0x331] = self.audio[1].audv & 0x0F;
        out[0x332] = if self.player0.reflect { 0x08 } else { 0x00 };
        out[0x333] = if self.player1.reflect { 0x08 } else { 0x00 };
        out[0x334] = self.ctrlpf;
        out[0x335] = self.player0.nusiz;
        out[0x336] = self.player1.nusiz;

        // Pre-baked fast scanline enable table for the 6507 4-scanline unrolled visible kernel:
        // even lines carry ENABL (bit 1) + ENAM0 (bit 2 -> LSR -> bit 1); odd lines carry ENAM1 (bit 1).
        for y in 0..HEIGHT {
            out[0x340 + y] = if y & 1 == 0 {
                let bl = self.ball.lines[y] || (y + 1 < HEIGHT && self.ball.lines[y + 1]);
                let m0 = self.missile0.lines[y] || (y + 1 < HEIGHT && self.missile0.lines[y + 1]);
                (u8::from(bl) << 1) | (u8::from(m0) << 2)
            } else {
                let m1 = self.missile1.lines[y] || self.missile1.lines[y - 1];
                u8::from(m1) << 1
            };
        }
    }

    /// Fast hardware-only pack for the 6507 cartridge shim (omits host-only `unpack` bitmaps).
    pub fn pack_kernel(&self, out: &mut [u8; PACKED_FRAME_BYTES]) {
        for row in 0..PF_ROWS {
            let l = self.pf_left[row];
            out[row] = l[0] & 0xF0;
            out[0x030 + row] = l[1];
            out[0x060 + row] = l[2];
            let r = self.pf_right[row];
            out[0x090 + row] = r[0] & 0xF0;
            out[0x0C0 + row] = r[1];
            out[0x300 + row] = r[2];
        }

        out[0x0F0] = self.colubk & 0xFE;
        out[0x0F1] = self.colupf & 0xFE;
        out[0x0F2] = self.colup0 & 0xFE;
        out[0x0F3] = self.colup1 & 0xFE;
        out[0x0F4] = (self.ctrlpf & 0xCF) | ((self.ball.width_shift & 3) << 4);
        out[0x0F5] = (self.player0.nusiz & 0x07) | ((self.missile0.width_shift & 3) << 4);
        out[0x0F6] = (self.player1.nusiz & 0x07) | ((self.missile1.width_shift & 3) << 4);
        out[0x0F7] = self.player0.x.min((WIDTH - 1) as u8);
        out[0x0F8] = self.player1.x.min((WIDTH - 1) as u8);
        out[0x0F9] = self.missile0.x.min((WIDTH - 1) as u8);
        out[0x0FA] = self.missile1.x.min((WIDTH - 1) as u8);
        out[0x0FB] = self.ball.x.min((WIDTH - 1) as u8);
        out[0x0FC] = self.audio[0].audc & 0x0F;
        out[0x0FD] = self.audio[0].audf & 0x1F;
        out[0x0FE] = self.audio[0].audv & 0x0F;
        out[0x0FF] = self.audio[1].audc & 0x0F;

        out[0x100..0x1C0].copy_from_slice(&self.player0.lines);
        out[0x200..0x2C0].copy_from_slice(&self.player1.lines);

        out[0x330] = self.audio[1].audf & 0x1F;
        out[0x331] = self.audio[1].audv & 0x0F;
        out[0x332] = if self.player0.reflect { 0x08 } else { 0x00 };
        out[0x333] = if self.player1.reflect { 0x08 } else { 0x00 };

        let mut y = 0;
        while y < HEIGHT {
            let bl = self.ball.lines[y] || self.ball.lines[y + 1];
            let m0 = self.missile0.lines[y] || self.missile0.lines[y + 1];
            out[0x340 + y] = (u8::from(bl) << 1) | (u8::from(m0) << 2);
            let m1 = self.missile1.lines[y] || self.missile1.lines[y + 1];
            out[0x341 + y] = u8::from(m1) << 1;
            y += 2;
        }
    }

    /// Unpacks a 1,024-byte packed TIA buffer back into a [`TiaFrame`].
    pub fn unpack(bytes: &[u8; PACKED_FRAME_BYTES]) -> TiaFrame {
        let mut frame = TiaFrame::new();
        for row in 0..PF_ROWS {
            frame.pf_left[row] = [bytes[row] & 0xF0, bytes[0x030 + row], bytes[0x060 + row]];
            frame.pf_right[row] = [
                bytes[0x090 + row] & 0xF0,
                bytes[0x0C0 + row],
                bytes[0x300 + row],
            ];
        }
        frame.colubk = bytes[0x0F0] & 0xFE;
        frame.colupf = bytes[0x0F1] & 0xFE;
        frame.colup0 = bytes[0x0F2] & 0xFE;
        frame.colup1 = bytes[0x0F3] & 0xFE;
        frame.ctrlpf = bytes[0x334];
        frame.ball.width_shift = (bytes[0x0F4] >> 4) & 0x03;
        frame.player0.nusiz = bytes[0x335];
        frame.missile0.width_shift = (bytes[0x0F5] >> 4) & 0x03;
        frame.player1.nusiz = bytes[0x336];
        frame.missile1.width_shift = (bytes[0x0F6] >> 4) & 0x03;
        frame.player0.x = bytes[0x0F7].min((WIDTH - 1) as u8);
        frame.player1.x = bytes[0x0F8].min((WIDTH - 1) as u8);
        frame.missile0.x = bytes[0x0F9].min((WIDTH - 1) as u8);
        frame.missile1.x = bytes[0x0FA].min((WIDTH - 1) as u8);
        frame.ball.x = bytes[0x0FB].min((WIDTH - 1) as u8);
        frame.audio[0] = TiaChannel {
            audc: bytes[0x0FC] & 0x0F,
            audf: bytes[0x0FD] & 0x1F,
            audv: bytes[0x0FE] & 0x0F,
        };
        frame.audio[1] = TiaChannel {
            audc: bytes[0x0FF] & 0x0F,
            audf: bytes[0x330] & 0x1F,
            audv: bytes[0x331] & 0x0F,
        };
        frame.player0.lines.copy_from_slice(&bytes[0x100..0x1C0]);
        unpack_bits(&bytes[0x1C0..0x1D8], &mut frame.missile0.lines);
        unpack_bits(&bytes[0x1D8..0x1F0], &mut frame.missile1.lines);
        frame.player1.lines.copy_from_slice(&bytes[0x200..0x2C0]);
        unpack_bits(&bytes[0x2C0..0x2D8], &mut frame.ball.lines);
        frame.player0.reflect = bytes[0x332] & 0x08 != 0;
        frame.player1.reflect = bytes[0x333] & 0x08 != 0;
        frame
    }
}

/// Maps half-screen playfield column `0..20` to `(register_index_0_to_2, bit_mask)`.
pub const fn pf_bit(half_col: usize) -> (usize, u8) {
    if half_col < 4 {
        // PF0 upper nibble is reversed (LSB-first: col 0 -> bit 4, col 3 -> bit 7).
        (0, 1_u8 << (4 + half_col))
    } else if half_col < 12 {
        // PF1 is normal (MSB-first: col 4 -> bit 7, col 11 -> bit 0).
        (1, 1_u8 << (7 - (half_col - 4)))
    } else {
        // PF2 is reversed (LSB-first: col 12 -> bit 0, col 19 -> bit 7).
        (2, 1_u8 << (half_col - 12))
    }
}

fn pack_bits(lines: &[bool; HEIGHT], dst: &mut [u8]) {
    for (y, &on) in lines.iter().enumerate() {
        if on {
            dst[y / 8] |= 1_u8 << (y % 8);
        }
    }
}

fn unpack_bits(src: &[u8], lines: &mut [bool; HEIGHT]) {
    for (y, slot) in lines.iter_mut().enumerate() {
        *slot = (src[y / 8] >> (y % 8)) & 1 != 0;
    }
}

/// Renders a [`TiaFrame`] into a `160 x 192` RGBA8 byte buffer (`122_880` bytes) implementing
/// authentic NTSC TIA object priority (`P0/M0 > P1/M1 > PF/BL > BK`, plus `PFP` and `SCORE`).
pub fn render_rgba(frame: &TiaFrame) -> Vec<u8> {
    let mut out = vec![0_u8; WIDTH * HEIGHT * 4];
    render_rgba_into(frame, &mut out);
    out
}

/// Renders a [`TiaFrame`] into an existing `160 * 192 * 4` RGBA8 buffer.
pub fn render_rgba_into(frame: &TiaFrame, out: &mut [u8]) {
    assert_eq!(out.len(), WIDTH * HEIGHT * 4);
    let pfp = frame.ctrlpf & CTRLPF_PFP != 0;
    let score = frame.ctrlpf & CTRLPF_SCORE != 0;

    for y in 0..HEIGHT {
        let pf_row = y / 4;
        for x in 0..WIDTH {
            let p0 = frame.player0.hit(x, y) || frame.missile0.hit(x, y, Some(frame.player0.nusiz));
            let p1 = frame.player1.hit(x, y) || frame.missile1.hit(x, y, Some(frame.player1.nusiz));
            let pf = frame.pf(x / 4, pf_row);
            let bl = frame.ball.hit(x, y, None);
            let pf_color = if pf && score && !bl {
                if x < WIDTH / 2 {
                    frame.colup0
                } else {
                    frame.colup1
                }
            } else {
                frame.colupf
            };

            let tia = if pfp {
                if pf || bl {
                    pf_color
                } else if p0 {
                    frame.colup0
                } else if p1 {
                    frame.colup1
                } else {
                    frame.colubk
                }
            } else if p0 {
                frame.colup0
            } else if p1 {
                frame.colup1
            } else if pf || bl {
                pf_color
            } else {
                frame.colubk
            };

            let [r, g, b] = tia_to_rgb(tia);
            let at = (y * WIDTH + x) * 4;
            out[at] = r;
            out[at + 1] = g;
            out[at + 2] = b;
            out[at + 3] = 255;
        }
    }
}
