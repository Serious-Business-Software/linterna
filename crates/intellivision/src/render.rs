//! Software STIC (AY-3-8900) renderer: decodes BACKTAB, GROM, GRAM, Color Stack / FG-BG mode, border extension,
//! and all 8 hardware MOBs into a `160 x 96` 16-color frame.

use crate::grom::grom_card;
use crate::palette::PALETTE_RGBA;
use crate::stic::{
    BACKTAB_COLS, BACKTAB_ROWS, MOB_COUNT, SCREEN_HEIGHT, SCREEN_WIDTH, SticFrame, SticMode,
    decode_color_stack_card, decode_fgbg_card,
};
use alloc::vec;
use alloc::vec::Vec;

/// Total logical pixels in a STIC frame (`160 * 96 = 15,360`).
pub const PIXEL_COUNT: usize = SCREEN_WIDTH * SCREEN_HEIGHT;

/// Renders a [`SticFrame`] into `160 x 96` 4-bit STIC palette indices (`0..=15`) plus a background-foreground mask.
pub fn render_indices(frame: &SticFrame, out: &mut [u8; PIXEL_COUNT]) {
    let mut bg_fg_mask = [false; PIXEL_COUNT];
    let border = frame.border & 0x0F;
    out.fill(border);

    let dx = i32::from(frame.delay_x & 0x07);
    let dy = i32::from(frame.delay_y & 0x07);

    // 1. Render 20x12 BACKTAB cards.
    let mut cs_ptr: usize = 0;
    for row in 0..BACKTAB_ROWS {
        for col in 0..BACKTAB_COLS {
            let word = frame.backtab[row * BACKTAB_COLS + col];
            let (card, gram, fg, bg) = match frame.mode {
                SticMode::ColorStack => {
                    let (card, gram, fg, advance) = decode_color_stack_card(word);
                    if advance {
                        cs_ptr = (cs_ptr + 1) & 3;
                    }
                    (card, gram, fg, frame.color_stack[cs_ptr] & 0x0F)
                }
                SticMode::FgBg => decode_fgbg_card(word),
            };
            let bitmap = card_bitmap(frame, gram, card);
            let base_x = (col as i32) * 8 + dx;
            let base_y = (row as i32) * 8 + dy;

            for py in 0..8i32 {
                let sy = base_y + py;
                if sy < 0 || sy >= SCREEN_HEIGHT as i32 {
                    continue;
                }
                let bits = bitmap[py as usize];
                for px in 0..8i32 {
                    let sx = base_x + px;
                    if sx < 0 || sx >= SCREEN_WIDTH as i32 {
                        continue;
                    }
                    let idx = (sy as usize) * SCREEN_WIDTH + (sx as usize);
                    let is_fg = (bits & (0x80u8 >> px)) != 0;
                    out[idx] = if is_fg { fg & 0x0F } else { bg & 0x0F };
                    bg_fg_mask[idx] = is_fg;
                }
            }
        }
    }

    // 2. Render 8 hardware MOBs in reverse index order (7 down to 0) so MOB 0 has highest priority!
    for i in (0..MOB_COUNT).rev() {
        let mob = frame.mobs[i];
        let (x_reg, _, _) = mob.to_registers();
        let hw_x = x_reg & 0x00FF;
        // Authentic STIC rule: MOB is invisible if VISB == 0 OR hardware X coordinate == 0.
        if !mob.visible || hw_x == 0 {
            continue;
        }

        let x_scale: i32 = if mob.double_width { 2 } else { 1 };
        let src_rows: i32 = if mob.double_y_res { 16 } else { 8 };
        // Logical pixel height for an 8-row card: y_mag 0 -> 4 px, 1 -> 8 px (1:1), 2 -> 16 px (2x), 3 -> 32 px (4x).
        let (y_num, y_den): (i32, i32) = match mob.y_mag & 3 {
            0 => (1, 2),
            1 => (1, 1),
            2 => (2, 1),
            _ => (4, 1),
        };
        let dst_w = 8 * x_scale;
        let dst_h = (src_rows * y_num) / y_den;

        let base_card = if mob.double_y_res {
            mob.card & !1u8
        } else {
            mob.card
        };
        let top_bitmap = card_bitmap(frame, mob.gram, base_card);
        let bot_bitmap = if mob.double_y_res {
            card_bitmap(frame, mob.gram, base_card.wrapping_add(1))
        } else {
            [0; 8]
        };

        let left = i32::from(mob.screen_x) + dx;
        let top = i32::from(mob.screen_y) + dy;
        let color = mob.color & 0x0F;

        for oy in 0..dst_h {
            let sy = top + oy;
            if sy < 0 || sy >= SCREEN_HEIGHT as i32 {
                continue;
            }
            let mut src_y = (oy * y_den) / y_num;
            if mob.flip_y {
                src_y = (src_rows - 1) - src_y;
            }
            let bits = if src_y < 8 {
                top_bitmap[src_y as usize]
            } else {
                bot_bitmap[(src_y - 8) as usize]
            };
            if bits == 0 {
                continue;
            }
            for ox in 0..dst_w {
                let sx = left + ox;
                if sx < 0 || sx >= SCREEN_WIDTH as i32 {
                    continue;
                }
                let mut src_x = ox / x_scale;
                if mob.flip_x {
                    src_x = 7 - src_x;
                }
                if (bits & (0x80u8 >> src_x)) != 0 {
                    let idx = (sy as usize) * SCREEN_WIDTH + (sx as usize);
                    if !mob.behind_background || !bg_fg_mask[idx] {
                        out[idx] = color;
                    }
                }
            }
        }
    }

    // 3. Border extension ($0032): bit 0 masks left 8px column, bit 1 masks top 8px row with border color.
    if (frame.border_ext & 0x01) != 0 {
        for y in 0..SCREEN_HEIGHT {
            for x in 0..8 {
                out[y * SCREEN_WIDTH + x] = border;
            }
        }
    }
    if (frame.border_ext & 0x02) != 0 {
        for y in 0..8 {
            for x in 0..SCREEN_WIDTH {
                out[y * SCREEN_WIDTH + x] = border;
            }
        }
    }
}

/// Renders a [`SticFrame`] into an existing `160 x 96 x 4` RGBA8 byte buffer.
pub fn render_rgba_into(frame: &SticFrame, out: &mut [u8; PIXEL_COUNT * 4]) {
    let mut indices = [0u8; PIXEL_COUNT];
    render_indices(frame, &mut indices);
    for (i, &c) in indices.iter().enumerate() {
        let rgba = PALETTE_RGBA[(c & 0x0F) as usize];
        let base = i * 4;
        out[base..base + 4].copy_from_slice(&rgba);
    }
}

/// Renders a [`SticFrame`] into a freshly allocated `160 x 96 x 4` (`61,440`-byte) RGBA8 vector.
pub fn render_rgba(frame: &SticFrame) -> Vec<u8> {
    let mut buf = vec![0u8; PIXEL_COUNT * 4];
    let mut indices = [0u8; PIXEL_COUNT];
    render_indices(frame, &mut indices);
    for (i, &c) in indices.iter().enumerate() {
        let rgba = PALETTE_RGBA[(c & 0x0F) as usize];
        let base = i * 4;
        buf[base..base + 4].copy_from_slice(&rgba);
    }
    buf
}

fn card_bitmap(frame: &SticFrame, gram: bool, card: u8) -> [u8; 8] {
    if gram {
        frame.gram[(card & 0x3F) as usize]
    } else {
        grom_card(card)
    }
}
