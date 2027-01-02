//! Software Super NES S-PPU Mode 1 (`BGMODE = $09`) `256 x 224` RGBA scanline compositor.
//!
//! Decodes 15-bit BGR555 CGRAM, 4bpp BG1 planar tiles & 32x32 tilemap with scrolling, 2bpp BG3 HUD planar tiles &
//! 32x32 tilemap with Mode 1 `BG3` high-priority elevation, and all 128 544-byte OAM sprites (8x8 and 16x16 sizes,
//! signed 9-bit X coordinates, horizontal/vertical flips, and SNES priority interleaving).

use crate::ppu::{
    BG1_CHR_TILES, BG3_CHR_TILES, OBJ_CHR_TILES, PpuFrame, SCREEN_HEIGHT, SCREEN_WIDTH,
    bgr555_to_rgb, decode_tile_2bpp, decode_tile_4bpp, unpack_oam_entry,
};
use alloc::vec;
use alloc::vec::Vec;

/// Renders `frame` as a `256 x 224` RGBA byte buffer (`256 * 224 * 4 = 229,376` bytes).
pub fn render_rgba(frame: &PpuFrame) -> Vec<u8> {
    let mut cgram_rgb = [[0u8; 3]; 256];
    for (i, slot) in cgram_rgb.iter_mut().enumerate() {
        *slot = bgr555_to_rgb(frame.cgram(i));
    }

    let mut bg1_decoded = Vec::with_capacity(BG1_CHR_TILES);
    for i in 0..BG1_CHR_TILES {
        bg1_decoded.push(decode_tile_4bpp(&frame.bg1_tile(i)));
    }
    let mut bg3_decoded = Vec::with_capacity(BG3_CHR_TILES);
    for i in 0..BG3_CHR_TILES {
        bg3_decoded.push(decode_tile_2bpp(&frame.bg3_tile(i)));
    }
    let mut obj_decoded = Vec::with_capacity(OBJ_CHR_TILES);
    for i in 0..OBJ_CHR_TILES {
        obj_decoded.push(decode_tile_4bpp(&frame.obj_tile(i)));
    }

    let sprites: Vec<_> = (0..128)
        .map(|i| unpack_oam_entry(frame.oam_bytes(), i))
        .collect();

    let w = usize::from(SCREEN_WIDTH);
    let h = usize::from(SCREEN_HEIGHT);
    let mut out = vec![0u8; w * h * 4];

    // Precompute OBJ scanline buffer per row (SNES OAM index 0 has highest sprite-vs-sprite priority).
    let mut obj_color = [0u8; 256];
    let mut obj_prio = [0u8; 256];
    let mut obj_hit = [false; 256];

    let bg1_hofs = usize::from(frame.bg1_hofs() & 0x0FF);
    let bg1_vofs = usize::from(frame.bg1_vofs() & 0x0FF);
    let bg3_hofs = usize::from(frame.bg3_hofs() & 0x0FF);
    let bg3_vofs = usize::from(frame.bg3_vofs() & 0x0FF);

    // Authentic SNES Mode 1 + BG3-high-priority (`BGMODE = $09`) layer stack (front to back):
    // 1. BG3 with priority 1
    // 2. OBJ with priority 3
    // 3. BG1 with priority 1
    // 4. OBJ with priority 2
    // 5. BG1 with priority 0
    // 6. OBJ with priority 1
    // 7. BG3 with priority 0
    // 8. OBJ with priority 0
    // 9. Backdrop (CGRAM[0])
    for y in 0..h {
        obj_hit.fill(false);
        for sp in sprites.iter().rev() {
            let size: i32 = if sp.large { 16 } else { 8 };
            let sy = i32::from(sp.y);
            if sy >= 224 {
                continue;
            }
            let dy = (y as i32) - sy;
            if dy < 0 || dy >= size {
                continue;
            }
            let eff_y = (if sp.vflip { size - 1 - dy } else { dy }) as usize;
            for dx in 0..size {
                let sx = i32::from(sp.x) + dx;
                if !(0..256).contains(&sx) {
                    continue;
                }
                let eff_x = (if sp.hflip { size - 1 - dx } else { dx }) as usize;
                let tile_idx = if sp.large {
                    usize::from(sp.tile) + (eff_y / 8) * 16 + (eff_x / 8)
                } else {
                    usize::from(sp.tile)
                };
                let Some(tile_px) = obj_decoded.get(tile_idx) else {
                    continue;
                };
                let c = tile_px[(eff_y & 7) * 8 + (eff_x & 7)];
                if c != 0 {
                    let ux = sx as usize;
                    obj_hit[ux] = true;
                    obj_color[ux] = 128 + sp.palette * 16 + c;
                    obj_prio[ux] = sp.priority;
                }
            }
        }

        let wy1 = (y + bg1_vofs) & 255;
        let wy3 = (y + bg3_vofs) & 255;

        for x in 0..w {
            // Sample BG3 (2bpp).
            let wx3 = (x + bg3_hofs) & 255;
            let e3 = frame.bg3_entry(wx3 / 8, wy3 / 8);
            let t3 = usize::from(e3 & 0x03FF);
            let p3 = ((e3 >> 10) & 0x07) as u8;
            let prio3 = (e3 & 0x2000) != 0;
            let fx3 = if (e3 & 0x4000) != 0 {
                7 - (wx3 & 7)
            } else {
                wx3 & 7
            };
            let fy3 = if (e3 & 0x8000) != 0 {
                7 - (wy3 & 7)
            } else {
                wy3 & 7
            };
            let c3 = bg3_decoded.get(t3).map_or(0, |px| px[fy3 * 8 + fx3]);

            // Sample BG1 (4bpp).
            let wx1 = (x + bg1_hofs) & 255;
            let e1 = frame.bg1_entry(wx1 / 8, wy1 / 8);
            let t1 = usize::from(e1 & 0x03FF);
            let p1 = ((e1 >> 10) & 0x07) as u8;
            let prio1 = (e1 & 0x2000) != 0;
            let fx1 = if (e1 & 0x4000) != 0 {
                7 - (wx1 & 7)
            } else {
                wx1 & 7
            };
            let fy1 = if (e1 & 0x8000) != 0 {
                7 - (wy1 & 7)
            } else {
                wy1 & 7
            };
            let c1 = bg1_decoded.get(t1).map_or(0, |px| px[fy1 * 8 + fx1]);

            let final_cgram = if c3 != 0 && prio3 {
                usize::from(p3 * 4 + c3)
            } else if obj_hit[x] && obj_prio[x] == 3 {
                usize::from(obj_color[x])
            } else if c1 != 0 && prio1 {
                usize::from(p1 * 16 + c1)
            } else if obj_hit[x] && obj_prio[x] == 2 {
                usize::from(obj_color[x])
            } else if c1 != 0 && !prio1 {
                usize::from(p1 * 16 + c1)
            } else if obj_hit[x] && obj_prio[x] == 1 {
                usize::from(obj_color[x])
            } else if c3 != 0 && !prio3 {
                usize::from(p3 * 4 + c3)
            } else if obj_hit[x] {
                usize::from(obj_color[x])
            } else {
                0
            };

            let [r, g, b] = cgram_rgb[final_cgram];
            let dst = (y * w + x) * 4;
            out[dst] = r;
            out[dst + 1] = g;
            out[dst + 2] = b;
            out[dst + 3] = 255;
        }
    }

    out
}
