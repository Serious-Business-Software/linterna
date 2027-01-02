//! Mode 4 scanline background tile and 64-sprite / 8-per-scanline renderer for Master System and Game Gear.

use super::{SystemKind, Vdp};

pub const SMS_WIDTH: usize = 256;
pub const SMS_HEIGHT: usize = 192;
pub const GG_WIDTH: usize = 160;
pub const GG_HEIGHT: usize = 144;
pub const GG_OFFSET_X: usize = 48;
pub const GG_OFFSET_Y: usize = 24;

impl Vdp {
    fn tile_pixel(&self, tile: usize, x: usize, y: usize) -> u8 {
        let base = ((tile & 0x1FF) * 32 + (y & 7) * 4) & 0x3FFF;
        let bit = 7 - (x & 7);
        let p0 = (self.vram[base] >> bit) & 1;
        let p1 = (self.vram[(base + 1) & 0x3FFF] >> bit) & 1;
        let p2 = (self.vram[(base + 2) & 0x3FFF] >> bit) & 1;
        let p3 = (self.vram[(base + 3) & 0x3FFF] >> bit) & 1;
        p0 | (p1 << 1) | (p2 << 2) | (p3 << 3)
    }

    /// Renders one active scanline (`0..192`) into `self.canvas`, updating sprite overflow/collision flags.
    pub(crate) fn render_scanline(&mut self, y: usize) {
        let backdrop = self.cram_rgb24(16 + usize::from(self.regs[7] & 0x0F));
        let row_start = y * SMS_WIDTH;
        if !self.display_enabled() {
            self.canvas[row_start..row_start + SMS_WIDTH].fill(backdrop);
            return;
        }
        let nt_base = usize::from(self.regs[2] & 0x0E) << 10;
        let sat_base = usize::from(self.regs[5] & 0x7E) << 7;
        let spr_tile_hi = if (self.regs[6] & 0x04) != 0 { 256 } else { 0 };
        let spr_tall = (self.regs[1] & 0x02) != 0;
        let spr_h: usize = if spr_tall { 16 } else { 8 };
        let spr_shift_x: i32 = if (self.regs[0] & 0x08) != 0 { -8 } else { 0 };
        let scroll_x = usize::from(self.regs[8]);
        let scroll_y = usize::from(self.regs[9]);
        let lock_top = (self.regs[0] & 0x40) != 0;
        let lock_right = (self.regs[0] & 0x80) != 0;
        let mask_col0 = (self.regs[0] & 0x20) != 0;

        let mut bg_prio = [false; SMS_WIDTH];
        let mut bg_opaque = [false; SMS_WIDTH];
        let row_sx = if lock_top && y < 16 { 0 } else { scroll_x };
        for x in 0..SMS_WIDTH {
            let bx = (x.wrapping_sub(row_sx)) & 0xFF;
            let col_sy = if lock_right && x >= 192 { 0 } else { scroll_y };
            let by = (y + col_sy) % 224;
            let cell = (by / 8) * 32 + (bx / 8);
            let addr = (nt_base + cell * 2) & 0x3FFF;
            let entry = u16::from_le_bytes([self.vram[addr], self.vram[(addr + 1) & 0x3FFF]]);
            let tile = usize::from(entry & 0x01FF);
            let tx = if (entry & 0x0200) != 0 {
                7 - (bx & 7)
            } else {
                bx & 7
            };
            let ty = if (entry & 0x0400) != 0 {
                7 - (by & 7)
            } else {
                by & 7
            };
            let pal = if (entry & 0x0800) != 0 { 16 } else { 0 };
            let prio = (entry & 0x1000) != 0;
            let ci = self.tile_pixel(tile, tx, ty);
            self.canvas[row_start + x] = self.cram_rgb24(pal + usize::from(ci));
            bg_prio[x] = prio;
            bg_opaque[x] = ci != 0;
        }

        let mut spr_drawn = [false; SMS_WIDTH];
        let mut on_line = 0usize;
        for i in 0..64usize {
            let raw_y = self.vram[(sat_base + i) & 0x3FFF];
            if raw_y == 0xD0 {
                break;
            }
            let sy = raw_y.wrapping_add(1);
            let row = usize::from((y as u8).wrapping_sub(sy));
            if row >= spr_h {
                continue;
            }
            if on_line >= 8 {
                self.status |= 0x40;
                self.sprite_overflow_count += 1;
                break;
            }
            on_line += 1;
            let sx = i32::from(self.vram[(sat_base + 128 + i * 2) & 0x3FFF]) + spr_shift_x;
            let mut tile = usize::from(self.vram[(sat_base + 128 + i * 2 + 1) & 0x3FFF]);
            if spr_tall {
                tile &= !1;
            }
            tile |= spr_tile_hi;
            let t_idx = if row >= 8 { tile + 1 } else { tile };
            for px in 0..8usize {
                let dx = sx + px as i32;
                if !(0..SMS_WIDTH as i32).contains(&dx) {
                    continue;
                }
                let ux = dx as usize;
                let ci = self.tile_pixel(t_idx, px, row & 7);
                if ci == 0 {
                    continue;
                }
                if spr_drawn[ux] {
                    self.status |= 0x20;
                    continue;
                }
                spr_drawn[ux] = true;
                if !(bg_prio[ux] && bg_opaque[ux]) {
                    self.canvas[row_start + ux] = self.cram_rgb24(16 + usize::from(ci));
                }
            }
        }

        if mask_col0 {
            for x in 0..8 {
                self.canvas[row_start + x] = backdrop;
            }
        }
    }

    /// Returns the last rendered frame as `(width, height, rgb24_pixels)` without mutating VDP status.
    /// Master System outputs 256x192; Game Gear crops the center 160x144 at `(X+48, Y+24)`.
    pub fn render_frame(&self) -> (usize, usize, Vec<[u8; 3]>) {
        match self.kind {
            SystemKind::MasterSystem => (SMS_WIDTH, SMS_HEIGHT, self.canvas.clone()),
            SystemKind::GameGear => {
                let mut out = Vec::with_capacity(GG_WIDTH * GG_HEIGHT);
                for y in GG_OFFSET_Y..GG_OFFSET_Y + GG_HEIGHT {
                    let row = y * SMS_WIDTH;
                    out.extend_from_slice(
                        &self.canvas[row + GG_OFFSET_X..row + GG_OFFSET_X + GG_WIDTH],
                    );
                }
                (GG_WIDTH, GG_HEIGHT, out)
            }
        }
    }
}
