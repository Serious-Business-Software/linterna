//! Shared Sega Mode 4 VDP supporting Master System (256x192, 6-bit CRAM) and Game Gear (160x144, 12-bit CRAM).

mod render;
pub use render::{GG_HEIGHT, GG_OFFSET_X, GG_OFFSET_Y, GG_WIDTH, SMS_HEIGHT, SMS_WIDTH};

use crate::mapper::RamInit;

pub const CYCLES_PER_LINE: u64 = 228;
pub const ACTIVE_LINES: u16 = 192;
pub const SCANLINES_PER_FRAME: u16 = 262;
pub const CYCLES_PER_FRAME: u64 = CYCLES_PER_LINE * (SCANLINES_PER_FRAME as u64);
/// Minimum T-states between consecutive VRAM writes during active display (lines 0..191 and 261).
pub const ACTIVE_VRAM_MIN_TSTATES: u64 = 29;
pub const VRAM_SIZE: usize = 16 * 1024;
pub const CRAM_SIZE: usize = 64;

/// Target Sega 8-bit console variant sharing the Z80A + Mode 4 VDP + SN76489 + Sega Mapper architecture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemKind {
    MasterSystem,
    GameGear,
}

#[derive(Clone, Debug)]
pub struct Vdp {
    kind: SystemKind,
    vram: [u8; VRAM_SIZE],
    cram: [u8; CRAM_SIZE],
    cram_latch: u8,
    regs: [u8; 11],
    status: u8,
    ctrl_latch: bool,
    ctrl_lo: u8,
    addr: u16,
    code: u8,
    read_buf: u8,
    line: u16,
    line_cycle: u64,
    line_counter: u8,
    line_irq: bool,
    frames: u64,
    last_vram_write_cycle: Option<u64>,
    dropped_vram_writes: u64,
    sprite_overflow_count: u64,
    canvas: Vec<[u8; 3]>,
}

impl Vdp {
    pub fn new(kind: SystemKind, init: RamInit) -> Self {
        let mut vram = [0u8; VRAM_SIZE];
        let mut cram = [0u8; CRAM_SIZE];
        init.fill(&mut vram, 0x10);
        init.fill(&mut cram, 0x20);
        Self {
            kind,
            vram,
            cram,
            cram_latch: 0,
            regs: [0; 11],
            status: 0,
            ctrl_latch: false,
            ctrl_lo: 0,
            addr: 0,
            code: 0,
            read_buf: 0,
            line: 0,
            line_cycle: 0,
            line_counter: 0xFF,
            line_irq: false,
            frames: 0,
            last_vram_write_cycle: None,
            dropped_vram_writes: 0,
            sprite_overflow_count: 0,
            canvas: vec![[0, 0, 0]; SMS_WIDTH * SMS_HEIGHT],
        }
    }

    pub fn kind(&self) -> SystemKind {
        self.kind
    }
    pub fn vram(&self) -> &[u8; VRAM_SIZE] {
        &self.vram
    }
    pub fn cram(&self) -> &[u8; CRAM_SIZE] {
        &self.cram
    }
    pub fn regs(&self) -> &[u8; 11] {
        &self.regs
    }
    pub fn line(&self) -> u16 {
        self.line
    }
    pub fn frames(&self) -> u64 {
        self.frames
    }
    pub fn dropped_vram_writes(&self) -> u64 {
        self.dropped_vram_writes
    }
    pub fn sprite_overflow_count(&self) -> u64 {
        self.sprite_overflow_count
    }

    pub fn display_enabled(&self) -> bool {
        (self.regs[1] & 0x40) != 0
    }

    /// True during active display (lines 0..=191) and sprite prefetch line 261 when display is enabled.
    pub fn in_active_display(&self) -> bool {
        self.display_enabled() && (self.line < ACTIVE_LINES || self.line == SCANLINES_PER_FRAME - 1)
    }

    pub fn irq_pending(&self) -> bool {
        let vblank_ie = (self.regs[1] & 0x20) != 0;
        let line_ie = (self.regs[0] & 0x10) != 0;
        (vblank_ie && (self.status & 0x80) != 0) || (line_ie && self.line_irq)
    }

    /// V-counter read on I/O port `0x7E` (NTSC 262-line mapping).
    pub fn v_counter(&self) -> u8 {
        if self.line <= 0xDA {
            self.line as u8
        } else {
            (self.line - 6) as u8
        }
    }

    /// H-counter approximation on I/O port `0x7F`.
    pub fn h_counter(&self) -> u8 {
        ((self.line_cycle * 256) / CYCLES_PER_LINE) as u8
    }

    pub fn read_status(&mut self) -> u8 {
        let s = self.status;
        self.status &= !0xE0;
        self.line_irq = false;
        self.ctrl_latch = false;
        s
    }

    pub fn write_control(&mut self, val: u8) {
        if !self.ctrl_latch {
            self.ctrl_lo = val;
            self.addr = (self.addr & 0x3F00) | u16::from(val);
            self.ctrl_latch = true;
            return;
        }
        self.ctrl_latch = false;
        self.code = val >> 6;
        self.addr = u16::from(self.ctrl_lo) | (u16::from(val & 0x3F) << 8);
        match self.code {
            0 => {
                self.read_buf = self.vram[usize::from(self.addr & 0x3FFF)];
                self.addr = self.addr.wrapping_add(1) & 0x3FFF;
            }
            2 => {
                let reg = usize::from(val & 0x0F);
                if reg < self.regs.len() {
                    self.regs[reg] = self.ctrl_lo;
                }
            }
            _ => {}
        }
    }

    fn check_active_access(&mut self, cpu_cycle: u64) -> bool {
        let too_fast = self.in_active_display()
            && self
                .last_vram_write_cycle
                .is_some_and(|prev| cpu_cycle.saturating_sub(prev) < ACTIVE_VRAM_MIN_TSTATES);
        self.last_vram_write_cycle = Some(cpu_cycle);
        if too_fast {
            self.dropped_vram_writes += 1;
        }
        too_fast
    }

    pub fn read_data(&mut self, cpu_cycle: u64) -> u8 {
        self.ctrl_latch = false;
        let out = self.read_buf;
        if !self.check_active_access(cpu_cycle) {
            self.read_buf = self.vram[usize::from(self.addr & 0x3FFF)];
        }
        self.addr = self.addr.wrapping_add(1) & 0x3FFF;
        out
    }

    pub fn write_data(&mut self, val: u8, cpu_cycle: u64) {
        self.ctrl_latch = false;
        self.read_buf = val;
        let dropped = self.check_active_access(cpu_cycle);
        if !dropped {
            if self.code == 3 {
                match self.kind {
                    SystemKind::MasterSystem => {
                        let idx = usize::from(self.addr & 0x1F);
                        self.cram[idx] = val & 0x3F;
                    }
                    SystemKind::GameGear => {
                        let idx = usize::from(self.addr & 0x3F);
                        if (idx & 1) == 0 {
                            self.cram_latch = val;
                        } else {
                            self.cram[idx - 1] = self.cram_latch;
                            self.cram[idx] = val & 0x0F;
                        }
                    }
                }
            } else {
                self.vram[usize::from(self.addr & 0x3FFF)] = val;
            }
        }
        self.addr = self.addr.wrapping_add(1) & 0x3FFF;
    }

    /// Converts palette entry `0..32` into 24-bit sRGB `[r, g, b]`.
    pub fn cram_rgb24(&self, entry: usize) -> [u8; 3] {
        let idx = entry & 0x1F;
        match self.kind {
            SystemKind::MasterSystem => {
                let c = self.cram[idx];
                let expand = |v: u8| (v & 3) * 0x55;
                [expand(c), expand(c >> 2), expand(c >> 4)]
            }
            SystemKind::GameGear => {
                let lo = self.cram[idx * 2];
                let hi = self.cram[idx * 2 + 1];
                let expand = |v: u8| (v & 0x0F) * 0x11;
                [expand(lo), expand(lo >> 4), expand(hi)]
            }
        }
    }

    /// Advances VDP timing by `cycles` Z80 T-states. Returns true if a frame completed.
    pub fn tick(&mut self, cycles: u64) -> bool {
        self.line_cycle += cycles;
        let mut frame_done = false;
        while self.line_cycle >= CYCLES_PER_LINE {
            self.line_cycle -= CYCLES_PER_LINE;
            if self.line < ACTIVE_LINES {
                self.render_scanline(usize::from(self.line));
            }
            if self.line <= ACTIVE_LINES {
                if self.line_counter == 0 {
                    self.line_counter = self.regs[10];
                    self.line_irq = true;
                } else {
                    self.line_counter = self.line_counter.wrapping_sub(1);
                }
            } else {
                self.line_counter = self.regs[10];
            }
            self.line += 1;
            if self.line == ACTIVE_LINES {
                self.status |= 0x80;
            }
            if self.line >= SCANLINES_PER_FRAME {
                self.line = 0;
                self.frames += 1;
                frame_done = true;
            }
        }
        frame_done
    }
}
