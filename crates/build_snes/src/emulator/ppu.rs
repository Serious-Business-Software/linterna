//! Super NES S-PPU (`$2100..$213F`) hardware register, VRAM, CGRAM, OAM, and Mode 1 scanline emulator.

use snes::ppu::{
    SCREEN_HEIGHT, SCREEN_WIDTH, bgr555_to_rgb, decode_tile_2bpp, decode_tile_4bpp,
    unpack_oam_entry,
};

/// Emulated Super NES Picture Processing Unit (`S-PPU1` + `S-PPU2`).
#[derive(Clone)]
pub struct SnesPpu {
    inidisp: u8,
    obsel: u8,
    oamadd: u16,
    oam_byte_addr: u16,
    oam_latch: u8,
    bgmode: u8,
    bg_sc: [u8; 4],
    bg12nba: u8,
    bg34nba: u8,
    bg_hofs: [u16; 4],
    bg_vofs: [u16; 4],
    scroll_prev: u8,
    vmain: u8,
    vmadd: u16,
    vram_prefetch: u16,
    cgadd: u8,
    cg_flip: bool,
    cg_latch: u8,
    tm: u8,
    ts: u8,
    m7_latch: u8,
    m7a: i16,
    m7b: i8,
    vram: Vec<u16>,
    cgram: [u16; 256],
    oam: [u8; 544],
}

impl Default for SnesPpu {
    fn default() -> Self {
        Self::new()
    }
}

impl SnesPpu {
    pub fn new() -> SnesPpu {
        SnesPpu {
            inidisp: 0x80,
            obsel: 0,
            oamadd: 0,
            oam_byte_addr: 0,
            oam_latch: 0,
            bgmode: 0,
            bg_sc: [0; 4],
            bg12nba: 0,
            bg34nba: 0,
            bg_hofs: [0; 4],
            bg_vofs: [0; 4],
            scroll_prev: 0,
            vmain: 0,
            vmadd: 0,
            vram_prefetch: 0,
            cgadd: 0,
            cg_flip: false,
            cg_latch: 0,
            tm: 0,
            ts: 0,
            m7_latch: 0,
            m7a: 0,
            m7b: 0,
            vram: vec![0u16; 32768],
            cgram: [0u16; 256],
            oam: [0u8; 544],
        }
    }

    pub fn inidisp(&self) -> u8 {
        self.inidisp
    }

    pub fn obsel(&self) -> u8 {
        self.obsel
    }

    pub fn bg_mode(&self) -> u8 {
        self.bgmode
    }

    pub fn tm(&self) -> u8 {
        self.tm
    }

    pub fn cgram_word(&self, index: usize) -> u16 {
        self.cgram[index & 255]
    }

    pub fn vram_word(&self, word_addr: usize) -> u16 {
        self.vram[word_addr & 0x7FFF]
    }

    pub fn oam(&self) -> &[u8; 544] {
        &self.oam
    }

    /// Every byte of VRAM, CGRAM and OAM becomes `fill`, as after power-on.
    pub(super) fn fill_memory(&mut self, fill: u8) {
        let word = u16::from_le_bytes([fill, fill]);
        self.vram.fill(word);
        self.cgram.fill(word & 0x7FFF);
        self.oam.fill(fill);
    }

    /// The PPU goes back to the sprite address that was set last when VBlank starts.
    pub(super) fn start_vblank(&mut self) {
        if self.inidisp & 0x80 == 0 {
            self.oam_byte_addr = (self.oamadd << 1) & 0x03FF;
        }
    }

    /// A write to OAM, VRAM or CGRAM (`$2104`, `$2118`, `$2119`, `$2122`). Unless it `arrives`, the PPU is busy with
    /// the picture: the address moves on and the memory keeps what it had.
    pub(super) fn write_memory(&mut self, reg: u8, val: u8, arrives: bool) {
        if arrives {
            self.write_reg(reg, val);
            return;
        }
        let (at, color) = (self.vmadd & 0x7FFF, self.cgadd);
        let (word, old_color) = (self.vram[usize::from(at)], self.cgram[usize::from(color)]);
        let oam = self.oam;
        self.write_reg(reg, val);
        self.vram[usize::from(at)] = word;
        self.cgram[usize::from(color)] = old_color;
        self.oam = oam;
    }

    pub fn write_reg(&mut self, reg: u8, val: u8) {
        match reg {
            0x00 => self.inidisp = val,
            0x01 => self.obsel = val,
            0x02 => {
                self.oamadd = (self.oamadd & 0x0100) | u16::from(val);
                self.oam_byte_addr = (self.oamadd << 1) & 0x03FF;
            }
            0x03 => {
                self.oamadd = (self.oamadd & 0x00FF) | (u16::from(val & 0x01) << 8);
                self.oam_byte_addr = (self.oamadd << 1) & 0x03FF;
            }
            0x04 => {
                let addr = usize::from(self.oam_byte_addr);
                if addr < 512 {
                    if (addr & 1) == 0 {
                        self.oam_latch = val;
                    } else {
                        self.oam[addr - 1] = self.oam_latch;
                        self.oam[addr] = val;
                    }
                } else {
                    self.oam[512 + (addr & 0x1F)] = val;
                }
                self.oam_byte_addr = (self.oam_byte_addr + 1) & 0x03FF;
            }
            0x05 => self.bgmode = val,
            0x07..=0x0A => self.bg_sc[usize::from(reg - 0x07)] = val,
            0x0B => self.bg12nba = val,
            0x0C => self.bg34nba = val,
            0x0D => {
                self.bg_hofs[0] = ((u16::from(val) << 8) | u16::from(self.scroll_prev)) & 0x03FF;
                self.scroll_prev = val;
            }
            0x0E => {
                self.bg_vofs[0] = ((u16::from(val) << 8) | u16::from(self.scroll_prev)) & 0x03FF;
                self.scroll_prev = val;
            }
            0x0F => {
                self.bg_hofs[1] = ((u16::from(val) << 8) | u16::from(self.scroll_prev)) & 0x03FF;
                self.scroll_prev = val;
            }
            0x10 => {
                self.bg_vofs[1] = ((u16::from(val) << 8) | u16::from(self.scroll_prev)) & 0x03FF;
                self.scroll_prev = val;
            }
            0x11 => {
                self.bg_hofs[2] = ((u16::from(val) << 8) | u16::from(self.scroll_prev)) & 0x03FF;
                self.scroll_prev = val;
            }
            0x12 => {
                self.bg_vofs[2] = ((u16::from(val) << 8) | u16::from(self.scroll_prev)) & 0x03FF;
                self.scroll_prev = val;
            }
            0x13 => {
                self.bg_hofs[3] = ((u16::from(val) << 8) | u16::from(self.scroll_prev)) & 0x03FF;
                self.scroll_prev = val;
            }
            0x14 => {
                self.bg_vofs[3] = ((u16::from(val) << 8) | u16::from(self.scroll_prev)) & 0x03FF;
                self.scroll_prev = val;
            }
            0x15 => self.vmain = val,
            0x16 => {
                self.vmadd = (self.vmadd & 0xFF00) | u16::from(val);
                self.vram_prefetch = self.vram[usize::from(self.vmadd & 0x7FFF)];
            }
            0x17 => {
                self.vmadd = (self.vmadd & 0x00FF) | (u16::from(val) << 8);
                self.vram_prefetch = self.vram[usize::from(self.vmadd & 0x7FFF)];
            }
            0x18 => {
                let idx = usize::from(self.vmadd & 0x7FFF);
                self.vram[idx] = (self.vram[idx] & 0xFF00) | u16::from(val);
                if (self.vmain & 0x80) == 0 {
                    self.step_vmadd();
                }
            }
            0x19 => {
                let idx = usize::from(self.vmadd & 0x7FFF);
                self.vram[idx] = (self.vram[idx] & 0x00FF) | (u16::from(val) << 8);
                if (self.vmain & 0x80) != 0 {
                    self.step_vmadd();
                }
            }
            0x1B => {
                self.m7a = i16::from_le_bytes([self.m7_latch, val]);
                self.m7_latch = val;
            }
            0x1C => {
                self.m7b = val as i8;
                self.m7_latch = val;
            }
            0x21 => {
                self.cgadd = val;
                self.cg_flip = false;
            }
            0x22 => {
                if !self.cg_flip {
                    self.cg_latch = val;
                    self.cg_flip = true;
                } else {
                    let word = (u16::from(val & 0x7F) << 8) | u16::from(self.cg_latch);
                    self.cgram[usize::from(self.cgadd)] = word;
                    self.cgadd = self.cgadd.wrapping_add(1);
                    self.cg_flip = false;
                }
            }
            0x2C => self.tm = val,
            0x2D => self.ts = val,
            _ => {}
        }
    }

    pub fn read_reg(&mut self, reg: u8) -> u8 {
        match reg {
            // The product of M7A (16 bits) and the last byte of M7B, both signed, which takes no time.
            0x34..=0x36 => {
                let product = i32::from(self.m7a) * i32::from(self.m7b);
                product.to_le_bytes()[usize::from(reg - 0x34)]
            }
            0x38 => {
                let addr = usize::from(self.oam_byte_addr);
                let out = if addr < 512 {
                    self.oam[addr]
                } else {
                    self.oam[512 + (addr & 0x1F)]
                };
                self.oam_byte_addr = (self.oam_byte_addr + 1) & 0x03FF;
                out
            }
            0x39 => {
                let out = (self.vram_prefetch & 0xFF) as u8;
                if (self.vmain & 0x80) == 0 {
                    self.vram_prefetch = self.vram[usize::from(self.vmadd & 0x7FFF)];
                    self.step_vmadd();
                }
                out
            }
            0x3A => {
                let out = (self.vram_prefetch >> 8) as u8;
                if (self.vmain & 0x80) != 0 {
                    self.vram_prefetch = self.vram[usize::from(self.vmadd & 0x7FFF)];
                    self.step_vmadd();
                }
                out
            }
            0x3B => {
                let word = self.cgram[usize::from(self.cgadd)];
                if !self.cg_flip {
                    self.cg_flip = true;
                    (word & 0xFF) as u8
                } else {
                    self.cg_flip = false;
                    self.cgadd = self.cgadd.wrapping_add(1);
                    ((word >> 8) & 0x7F) as u8
                }
            }
            0x3E => 0x01, // S-PPU1 version 1
            0x3F => 0x03, // S-PPU2 NTSC version 3
            _ => 0,
        }
    }

    fn step_vmadd(&mut self) {
        let step = match self.vmain & 0x03 {
            0 => 1,
            1 => 32,
            _ => 128,
        };
        self.vmadd = self.vmadd.wrapping_add(step);
    }

    fn read_vram_bytes(&self, word_base: usize, byte_len: usize) -> Vec<u8> {
        let words = byte_len / 2;
        let mut out = Vec::with_capacity(byte_len);
        for i in 0..words {
            let w = self.vram[(word_base + i) & 0x7FFF];
            out.push((w & 0xFF) as u8);
            out.push((w >> 8) as u8);
        }
        out
    }

    /// Renders the live hardware S-PPU VRAM, CGRAM, and OAM registers in Mode 1 into a `256 x 224` RGBA frame.
    pub fn render_rgba(&self) -> Vec<u8> {
        let w = usize::from(SCREEN_WIDTH);
        let h = usize::from(SCREEN_HEIGHT);
        let mut out = vec![0u8; w * h * 4];
        if (self.inidisp & 0x80) != 0 || (self.inidisp & 0x0F) == 0 {
            for px in out.chunks_exact_mut(4) {
                px[3] = 255;
            }
            return out;
        }

        let brightness = u16::from(self.inidisp & 0x0F);
        let scale_bright =
            |rgb: [u8; 3]| -> [u8; 3] { rgb.map(|c| ((u16::from(c) * brightness) / 15) as u8) };

        let mut cgram_rgb = [[0u8; 3]; 256];
        for (i, slot) in cgram_rgb.iter_mut().enumerate() {
            *slot = scale_bright(bgr555_to_rgb(self.cgram[i]));
        }

        let bg1_map_base = (usize::from(self.bg_sc[0] >> 2)) << 10;
        let bg3_map_base = (usize::from(self.bg_sc[2] >> 2)) << 10;
        let bg1_chr_base = usize::from(self.bg12nba & 0x0F) << 12;
        let bg3_chr_base = usize::from(self.bg34nba & 0x0F) << 12;
        let obj_chr_base = usize::from(self.obsel & 0x07) << 13;

        let bg1_on = (self.tm & 0x01) != 0;
        let bg3_on = (self.tm & 0x04) != 0;
        let obj_on = (self.tm & 0x10) != 0;
        let bg3_high = (self.bgmode & 0x08) != 0;

        let sprites: Vec<_> = (0..128).map(|i| unpack_oam_entry(&self.oam, i)).collect();

        let decode_4bpp_at = |base: usize, tile: usize| -> [u8; 64] {
            let raw = self.read_vram_bytes(base + tile * 16, 32);
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&raw);
            decode_tile_4bpp(&arr)
        };
        let decode_2bpp_at = |base: usize, tile: usize| -> [u8; 64] {
            let raw = self.read_vram_bytes(base + tile * 8, 16);
            let mut arr = [0u8; 16];
            arr.copy_from_slice(&raw);
            decode_tile_2bpp(&arr)
        };

        let mut obj_color = [0u8; 256];
        let mut obj_prio = [0u8; 256];
        let mut obj_hit = [false; 256];

        for y in 0..h {
            obj_hit.fill(false);
            if obj_on {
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
                        let tile_px = decode_4bpp_at(obj_chr_base, tile_idx);
                        let c = tile_px[(eff_y & 7) * 8 + (eff_x & 7)];
                        if c != 0 {
                            let ux = sx as usize;
                            obj_hit[ux] = true;
                            obj_color[ux] = 128 + sp.palette * 16 + c;
                            obj_prio[ux] = sp.priority;
                        }
                    }
                }
            }

            let wy1 = (y + usize::from(self.bg_vofs[0])) & 255;
            let wy3 = (y + usize::from(self.bg_vofs[2])) & 255;

            for x in 0..w {
                let (c3, p3, prio3) = if bg3_on {
                    let wx3 = (x + usize::from(self.bg_hofs[2])) & 255;
                    let e3 = self.vram[(bg3_map_base + (wy3 / 8) * 32 + (wx3 / 8)) & 0x7FFF];
                    let t3 = usize::from(e3 & 0x03FF);
                    let pal3 = ((e3 >> 10) & 0x07) as u8;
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
                    let px = decode_2bpp_at(bg3_chr_base, t3)[fy3 * 8 + fx3];
                    (px, pal3, (e3 & 0x2000) != 0)
                } else {
                    (0, 0, false)
                };

                let (c1, p1, prio1) = if bg1_on {
                    let wx1 = (x + usize::from(self.bg_hofs[0])) & 255;
                    let e1 = self.vram[(bg1_map_base + (wy1 / 8) * 32 + (wx1 / 8)) & 0x7FFF];
                    let t1 = usize::from(e1 & 0x03FF);
                    let pal1 = ((e1 >> 10) & 0x07) as u8;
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
                    let px = decode_4bpp_at(bg1_chr_base, t1)[fy1 * 8 + fx1];
                    (px, pal1, (e1 & 0x2000) != 0)
                } else {
                    (0, 0, false)
                };

                let final_cgram = if c3 != 0 && prio3 && bg3_high {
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
                } else if c3 != 0 {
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
}
