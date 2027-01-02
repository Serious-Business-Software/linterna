//! Mikey LCD Display DMA (160x102 4bpp linear framebuffer, 12-bit RGB444 palette `$FDA0-$FDBF`)
//! and video-timing fault / VBlank discipline tracking.

use super::memory::Memory;

pub const SCREEN_W: usize = 160;
pub const SCREEN_H: usize = 102;
pub const BYTES_PER_LINE: usize = SCREEN_W / 2;
pub const FRAMEBUFFER_BYTES: usize = BYTES_PER_LINE * SCREEN_H;
/// Display DMA cost per visible scanline (80 B x 4 ticks page-mode + 20 overhead = 340 ticks).
pub const DMA_TICKS_PER_LINE: u64 = 340;

/// Hardware video-timing faults and VBlank discipline counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoTimingReport {
    /// Hardware tearing fault: writes to the currently displayed front buffer during active scanlines.
    pub front_buffer_tear_writes: u64,
    /// VBlank discipline counter: `DISPADR` writes outside VBlank (latched at VBlank end on hardware).
    pub mid_frame_dispadr_writes: u64,
    /// VBlank discipline counter: palette writes outside VBlank (hardware-legal for raster splits).
    pub mid_frame_palette_writes: u64,
    /// Total master ticks consumed by Mikey Display DMA.
    pub dma_ticks: u64,
}

/// Mikey LCD controller, 16-entry RGB444 palette, and rendered 160x102 RGBA8 framebuffer.
#[derive(Clone, Debug)]
pub struct Display {
    pub dispctl: u8,
    pub dispadr_reg: u16,
    pub active_front_buffer: u16,
    palette_g: [u8; 16],
    palette_br: [u8; 16],
    rgba: Vec<u8>,
    pub report: VideoTimingReport,
}

impl Default for Display {
    fn default() -> Self {
        Self::new()
    }
}

impl Display {
    pub fn new() -> Self {
        Self {
            dispctl: 0x0D, // color + 4-bit + DMA enabled
            dispadr_reg: 0xC000,
            active_front_buffer: 0xC000,
            palette_g: [0; 16],
            palette_br: [0; 16],
            rgba: vec![0; SCREEN_W * SCREEN_H * 4],
            report: VideoTimingReport::default(),
        }
    }

    pub fn dma_enabled(&self) -> bool {
        (self.dispctl & 0x04) != 0
    }

    /// Reads Mikey display/palette registers (`$FD92`, `$FD94-$FD95`, `$FDA0-$FDBF`).
    pub fn read_reg(&self, addr: u16) -> Option<u8> {
        match addr {
            0xFD92 => Some(self.dispctl),
            0xFD94 => Some(self.dispadr_reg as u8),
            0xFD95 => Some((self.dispadr_reg >> 8) as u8),
            0xFDA0..=0xFDAF => Some(self.palette_g[usize::from(addr - 0xFDA0)]),
            0xFDB0..=0xFDBF => Some(self.palette_br[usize::from(addr - 0xFDB0)]),
            _ => None,
        }
    }

    /// Writes Mikey display/palette registers, recording VBlank discipline counters.
    pub fn write_reg(&mut self, addr: u16, value: u8, in_vblank: bool) -> bool {
        match addr {
            0xFD92 => self.dispctl = value,
            0xFD94 => {
                self.dispadr_reg = (self.dispadr_reg & 0xFF00) | u16::from(value & 0xFC);
                if !in_vblank {
                    self.report.mid_frame_dispadr_writes += 1;
                }
            }
            0xFD95 => {
                self.dispadr_reg = (self.dispadr_reg & 0x00FF) | (u16::from(value) << 8);
                if !in_vblank {
                    self.report.mid_frame_dispadr_writes += 1;
                }
            }
            0xFDA0..=0xFDAF => {
                self.palette_g[usize::from(addr - 0xFDA0)] = value & 0x0F;
                if !in_vblank {
                    self.report.mid_frame_palette_writes += 1;
                }
            }
            0xFDB0..=0xFDBF => {
                self.palette_br[usize::from(addr - 0xFDB0)] = value;
                if !in_vblank {
                    self.report.mid_frame_palette_writes += 1;
                }
            }
            _ => return false,
        }
        true
    }

    /// Checks whether a write to physical DRAM `addr` tears the active front buffer during display.
    /// Returns `true` if the write is a tearing violation (and increments the fault counter).
    pub fn check_dram_write(&mut self, addr: u16, in_vblank: bool) -> bool {
        if !self.dma_enabled() || in_vblank {
            return false;
        }
        let start = u32::from(self.active_front_buffer);
        let end = start + FRAMEBUFFER_BYTES as u32;
        let a = u32::from(addr);
        if a >= start && a < end {
            self.report.front_buffer_tear_writes += 1;
            return true;
        }
        false
    }

    /// Latches `DISPADR` into the active front buffer at the end of VBlank (start of scanline 0).
    pub fn latch_vblank_end(&mut self) {
        self.active_front_buffer = self.dispadr_reg;
    }

    /// Converts 4-bit palette index `idx` to `[r, g, b, 255]` from the 12-bit RGB444 registers.
    pub fn color_rgba(&self, idx: u8) -> [u8; 4] {
        let i = usize::from(idx & 0x0F);
        let g = (self.palette_g[i] & 0x0F) * 17;
        let b = ((self.palette_br[i] >> 4) & 0x0F) * 17;
        let r = (self.palette_br[i] & 0x0F) * 17;
        [r, g, b, 255]
    }

    /// Renders visible scanline `line` (`0..102`) via Display DMA directly from physical DRAM
    /// (bypassing `MAPCTL`) and returns the DMA master ticks spent.
    pub fn render_scanline(&mut self, line: usize, mem: &Memory) -> u64 {
        if line >= SCREEN_H || !self.dma_enabled() {
            return 0;
        }
        let base = self
            .active_front_buffer
            .wrapping_add((line * BYTES_PER_LINE) as u16);
        let row_out = line * SCREEN_W * 4;
        for col in 0..BYTES_PER_LINE {
            let byte = mem.read_dram(base.wrapping_add(col as u16));
            let left = self.color_rgba(byte >> 4);
            let right = self.color_rgba(byte & 0x0F);
            let p0 = row_out + col * 8;
            self.rgba[p0..p0 + 4].copy_from_slice(&left);
            self.rgba[p0 + 4..p0 + 8].copy_from_slice(&right);
        }
        self.report.dma_ticks += DMA_TICKS_PER_LINE;
        DMA_TICKS_PER_LINE
    }

    /// Returns the rendered 160x102 RGBA8 screen buffer.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}
