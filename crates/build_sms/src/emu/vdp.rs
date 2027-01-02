//! Sega Master System Mode-4 VDP hardware emulator (`0xBE` Data Port, `0xBF` Control / Status Port, 16 KiB VRAM, 32B CRAM).

use sms::vdp::{
    CRAM_BYTES, MAX_SPRITES, NAME_TABLE_WORDS, SAT_TERMINATOR, TILE_BYTES, VdpFrame, render_rgba,
};

pub const VRAM_BYTES: usize = 16_384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AddrCode {
    VramRead,
    VramWrite,
    RegWrite,
    CramWrite,
}

/// Hardware-level Mode-4 VDP state machine.
#[derive(Clone, Debug)]
pub struct Mode4Vdp {
    vram: [u8; VRAM_BYTES],
    cram: [u8; CRAM_BYTES],
    regs: [u8; 16],
    addr: u16,
    code: AddrCode,
    first_byte: Option<u8>,
    read_buffer: u8,
    status: u8,
}

impl Default for Mode4Vdp {
    fn default() -> Mode4Vdp {
        Self::new()
    }
}

impl Mode4Vdp {
    pub fn new() -> Mode4Vdp {
        let mut regs = [0u8; 16];
        regs[2] = 0x0E; // Name Table at 0x3800
        regs[5] = 0xFF; // SAT at 0x3F00
        Mode4Vdp {
            vram: [0u8; VRAM_BYTES],
            cram: [0u8; CRAM_BYTES],
            regs,
            addr: 0,
            code: AddrCode::VramRead,
            first_byte: None,
            read_buffer: 0,
            status: 0,
        }
    }

    pub fn vram(&self) -> &[u8; VRAM_BYTES] {
        &self.vram
    }

    pub fn cram(&self) -> &[u8; CRAM_BYTES] {
        &self.cram
    }

    pub fn reg(&self, index: usize) -> u8 {
        self.regs[index & 0x0F]
    }

    pub fn mode4_enabled(&self) -> bool {
        (self.regs[0] & 0x04) != 0
    }

    pub fn display_enabled(&self) -> bool {
        (self.regs[1] & 0x40) != 0
    }

    pub fn vblank_irq_enabled(&self) -> bool {
        (self.regs[1] & 0x20) != 0
    }

    /// True while VBlank status flag (`0x80`) AND `R1` `IE0` (`0x20`) are both set.
    pub fn irq_asserted(&self) -> bool {
        (self.status & 0x80) != 0 && self.vblank_irq_enabled()
    }

    /// Sets the VDP Frame Interrupt Pending status bit (`0x80`) at start of VBlank.
    pub fn enter_vblank(&mut self) {
        self.status |= 0x80;
    }

    /// Port `0xBF` write (2-byte command word, low byte first).
    pub fn write_control(&mut self, val: u8) {
        match self.first_byte.take() {
            None => {
                self.first_byte = Some(val);
                self.addr = (self.addr & 0x3F00) | u16::from(val);
            }
            Some(lo) => {
                self.addr = (u16::from(val & 0x3F) << 8) | u16::from(lo);
                self.code = match val >> 6 {
                    0 => {
                        self.read_buffer = self.vram[usize::from(self.addr)];
                        self.addr = (self.addr + 1) & 0x3FFF;
                        AddrCode::VramRead
                    }
                    1 => AddrCode::VramWrite,
                    2 => {
                        self.regs[usize::from(val & 0x0F)] = lo;
                        AddrCode::RegWrite
                    }
                    _ => AddrCode::CramWrite,
                };
            }
        }
    }

    /// Port `0xBF` read: returns status flags, clears pending VBlank/overflow/collision bits, and resets command latch.
    pub fn read_status(&mut self) -> u8 {
        self.first_byte = None;
        let s = self.status;
        self.status = 0;
        s
    }

    /// Port `0xBE` write: writes CRAM or VRAM at `addr`, resetting command latch and incrementing `addr`.
    pub fn write_data(&mut self, val: u8) {
        self.first_byte = None;
        self.read_buffer = val;
        match self.code {
            AddrCode::CramWrite => {
                self.cram[usize::from(self.addr) & 0x1F] = val & 0x3F;
            }
            _ => {
                self.vram[usize::from(self.addr) & 0x3FFF] = val;
            }
        }
        self.addr = (self.addr + 1) & 0x3FFF;
    }

    /// Port `0xBE` read: returns buffered VRAM byte and prefetches next byte.
    pub fn read_data(&mut self) -> u8 {
        self.first_byte = None;
        let out = self.read_buffer;
        self.read_buffer = self.vram[usize::from(self.addr) & 0x3FFF];
        self.addr = (self.addr + 1) & 0x3FFF;
        out
    }

    /// Name Table base offset in 16 KiB VRAM (`(R2 & 0x0E) << 10`, typically `0x3800`).
    pub fn name_table_base(&self) -> usize {
        (usize::from(self.regs[2] & 0x0E) << 10) & 0x3800
    }

    /// SAT base offset in 16 KiB VRAM (`(R5 & 0x7E) << 7`, typically `0x3F00`).
    pub fn sat_base(&self) -> usize {
        (usize::from(self.regs[5] & 0x7E) << 7) & 0x3F00
    }

    /// Reads all 896 (`32 x 28`) 16-bit Name Table words from VRAM.
    pub fn name_table_words(&self) -> [u16; NAME_TABLE_WORDS] {
        let base = self.name_table_base();
        let mut out = [0u16; NAME_TABLE_WORDS];
        for (i, slot) in out.iter_mut().enumerate() {
            let at = (base + i * 2) & 0x3FFE;
            *slot = u16::from_le_bytes([self.vram[at], self.vram[at + 1]]);
        }
        out
    }

    /// Returns `(x, y, tile)` for every active sprite in the SAT up to `0xD0` (or 64 sprites).
    pub fn active_sprites(&self) -> Vec<(u8, u8, u8)> {
        let base = self.sat_base();
        let mut out = Vec::new();
        for i in 0..MAX_SPRITES {
            let y = self.vram[(base + i) & 0x3FFF];
            if y == SAT_TERMINATOR {
                break;
            }
            let x = self.vram[(base + 0x80 + i * 2) & 0x3FFF];
            let tile = self.vram[(base + 0x80 + i * 2 + 1) & 0x3FFF];
            out.push((x, y, tile));
        }
        out
    }

    /// Snapshot of current hardware VRAM + CRAM + Scroll registers as a [`VdpFrame`].
    pub fn snapshot_frame(&self) -> VdpFrame {
        let mut tiles = Vec::with_capacity(448);
        for i in 0..448 {
            let start = i * TILE_BYTES;
            let mut t = [0u8; TILE_BYTES];
            t.copy_from_slice(&self.vram[start..start + TILE_BYTES]);
            tiles.push(t);
        }
        let base = self.sat_base();
        let mut sat_y = [0u8; MAX_SPRITES];
        let mut sat_xn = [0u8; MAX_SPRITES * 2];
        let mut sprite_count = 0u8;
        let sp_bank_offset = if (self.regs[6] & 0x04) != 0 {
            256usize
        } else {
            0usize
        };
        for i in 0..MAX_SPRITES {
            sat_y[i] = self.vram[(base + i) & 0x3FFF];
            sat_xn[i * 2] = self.vram[(base + 0x80 + i * 2) & 0x3FFF];
            let raw_tile = usize::from(self.vram[(base + 0x80 + i * 2 + 1) & 0x3FFF]);
            sat_xn[i * 2 + 1] = (sp_bank_offset + raw_tile).min(255) as u8;
            if sprite_count == i as u8 && sat_y[i] != SAT_TERMINATOR {
                sprite_count += 1;
            }
        }
        VdpFrame {
            cram: self.cram,
            tiles,
            name_table: self.name_table_words(),
            scroll_x: self.regs[8],
            scroll_y: self.regs[9],
            sat_y,
            sat_xn,
            sprite_count,
            psg_cmds: Vec::new(),
        }
    }

    /// Renders the current VDP VRAM + CRAM state to a `256 x 192` RGBA8 image.
    pub fn render_rgba(&self) -> Vec<u8> {
        if !self.display_enabled() {
            let [r, g, b] = sms::vdp::cram_to_rgb(self.cram[usize::from(self.regs[7] & 0x0F) + 16]);
            let mut blank = vec![0u8; 256 * 192 * 4];
            for px in blank.chunks_exact_mut(4) {
                px.copy_from_slice(&[r, g, b, 255]);
            }
            return blank;
        }
        render_rgba(&self.snapshot_frame())
    }
}
