//! Mikey programmable timers (Timers 0-7), interrupt controller (`$FD80`/`$FD81`),
//! and 16 MHz master-tick / DRAM-refresh timing.

/// Standard 16 MHz Atari Lynx master clock.
pub const MASTER_CLOCK_HZ: u64 = 16_000_000;
/// Standard 60 Hz mode: Timer 0 backup 158 (159 us = 2,544 ticks/line) x 105 lines = 267,120 ticks.
pub const TICKS_PER_LINE_60HZ: u64 = 2_544;
pub const LINES_PER_FRAME_60HZ: u64 = 105;
pub const TICKS_PER_FRAME_60HZ: u64 = TICKS_PER_LINE_60HZ * LINES_PER_FRAME_60HZ;
/// Mikey DRAM refresh interval in master ticks (every 128 ticks = 8 us, costing 2 ticks).
const DRAM_REFRESH_PERIOD: u64 = 128;
const DRAM_REFRESH_COST: u64 = 2;

/// Prescaler periods in 16 MHz master ticks for timer clock sources 0..=6 (1 MHz down to 15.625 kHz).
const SOURCE_PERIODS: [u64; 7] = [16, 32, 64, 128, 256, 512, 1024];

/// Hardware timer link order: `(upstream, downstream)` pairs when downstream selects source 7.
const LINK_PAIRS: [(usize, usize); 5] = [(0, 2), (2, 4), (1, 3), (3, 5), (5, 7)];

/// One of Mikey's eight 8-bit programmable timers (`$FD00-$FD1F`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timer {
    pub backup: u8,
    pub ctrl_a: u8,
    pub count: u8,
    pub ctrl_b: u8,
    tick_accum: u64,
}

impl Timer {
    fn source(self) -> u8 {
        self.ctrl_a & 0x07
    }
    fn enabled(self) -> bool {
        (self.ctrl_a & 0x08) != 0
    }
    fn reload_enabled(self) -> bool {
        (self.ctrl_a & 0x10) != 0
    }
    fn irq_enabled(self) -> bool {
        (self.ctrl_a & 0x80) != 0
    }

    fn write_ctrl_a(&mut self, value: u8) {
        if (value & 0x40) != 0 {
            self.ctrl_b &= !0x08; // Reset timer-done flag
        }
        self.ctrl_a = value & !0x40;
    }

    /// Clocks this timer by one pulse, returning `true` on borrow-out (underflow).
    fn pulse(&mut self) -> bool {
        if !self.enabled() || (!self.reload_enabled() && (self.ctrl_b & 0x08) != 0) {
            return false;
        }
        self.ctrl_b |= 0x01; // borrow in seen
        if self.count == 0 {
            self.ctrl_b |= 0x0A; // timer done (bit 3) + borrow out (bit 1)
            if self.reload_enabled() {
                self.count = self.backup;
            }
            return true;
        }
        self.count -= 1;
        false
    }
}

/// Mikey timer bank, interrupt controller, and master-tick / DRAM refresh tracker.
#[derive(Clone, Debug, Default)]
pub struct Mikey {
    pub timers: [Timer; 8],
    pub int_status: u8,
    pub cpu_sleeping: bool,
    pub sdoneack: u8,
    pub sdone_pending: bool,
    pub total_ticks: u64,
    pub dram_refresh_ticks: u64,
    pub hblank_count: u64,
    pub vblank_count: u64,
    refresh_accum: u64,
}

impl Mikey {
    pub fn new() -> Self {
        Self::default()
    }

    /// Configures Timer 0 (HCOUNT = 158, 1 MHz) linked to Timer 2 (VCOUNT = 104, IRQ enabled)
    /// for the standard 59.90 Hz (267,120 ticks/frame) Atari Lynx display refresh.
    pub fn configure_60hz(&mut self) {
        self.write_reg(0xFD00, 158);
        self.write_reg(0xFD02, 158);
        self.write_reg(0xFD01, 0x18); // 1 MHz, reload, enable
        self.write_reg(0xFD08, 104);
        self.write_reg(0xFD0A, 104);
        self.write_reg(0xFD09, 0x9F); // linked (7), reload, enable, IRQ enable
    }

    /// Returns whether any Mikey interrupt is currently asserted to the 65SC02 IRQ line.
    pub fn irq_active(&self) -> bool {
        self.int_status != 0
    }

    /// Remaining Timer 2 countdown value (`104..=102` = VBlank, `101..=0` = visible lines 0..101).
    pub fn vcount(&self) -> u8 {
        self.timers[2].count
    }

    /// Returns `true` during the 3-line vertical blank period (`vcount >= 102`, right after
    /// Timer 2 reloads on underflow and asserts the VBlank IRQ).
    pub fn in_vblank(&self) -> bool {
        self.timers[2].count >= 102
    }

    /// Exact master ticks remaining until VBlank ends (scanline 0 begins), or `0` if outside VBlank.
    pub fn remaining_vblank_ticks(&self) -> u64 {
        if !self.in_vblank() {
            return 0;
        }
        let t0 = &self.timers[0];
        let period = if t0.source() < 7 {
            SOURCE_PERIODS[usize::from(t0.source())]
        } else {
            16
        };
        let cur_line = (u64::from(t0.count) + 1) * period - t0.tick_accum.min(period);
        let full_line = (u64::from(t0.backup) + 1) * period;
        cur_line + u64::from(self.timers[2].count - 102) * full_line
    }

    /// Visible LCD scanline index (`0..102`) during active display, or `None` during VBlank.
    pub fn visible_scanline(&self) -> Option<usize> {
        let c = self.timers[2].count;
        (c < 102).then(|| usize::from(101 - c))
    }

    /// Reads a Mikey register (`$FD00-$FDFF`).
    pub fn read_reg(&self, addr: u16) -> u8 {
        match addr {
            0xFD00..=0xFD1F => {
                let idx = usize::from((addr - 0xFD00) >> 2);
                let t = &self.timers[idx];
                match addr & 3 {
                    0 => t.backup,
                    1 => t.ctrl_a,
                    2 => t.count,
                    _ => t.ctrl_b,
                }
            }
            0xFD80 | 0xFD81 => self.int_status,
            _ => 0xFF,
        }
    }

    /// Writes a Mikey register (`$FD00-$FDFF`).
    pub fn write_reg(&mut self, addr: u16, value: u8) {
        match addr {
            0xFD00..=0xFD1F => {
                let idx = usize::from((addr - 0xFD00) >> 2);
                let t = &mut self.timers[idx];
                match addr & 3 {
                    0 => t.backup = value,
                    1 => t.write_ctrl_a(value),
                    2 => {
                        t.count = value;
                        t.tick_accum = 0;
                    }
                    _ => t.ctrl_b = value,
                }
            }
            0xFD80 => self.int_status &= !value, // INTRST: write 1 bits to clear
            0xFD81 => self.int_status |= value,  // INTSET: write 1 bits to set
            0xFD90 => {
                self.sdoneack = value;
                self.sdone_pending = false; // SDONEACK: clear sprite-done latch
            }
            // CPUSLEEP: halt CPU until Suzy done or IRQ, unless SDONE latch is unacknowledged.
            0xFD91 if !self.sdone_pending => self.cpu_sleeping = true,
            _ => {}
        }
    }

    /// Advances Mikey timers and DRAM refresh accounting by `ticks` 16 MHz master ticks.
    /// Returns the number of DRAM refresh ticks incurred during this interval.
    pub fn advance(&mut self, ticks: u64) -> u64 {
        self.refresh_accum += ticks;
        let mut refresh_now = 0u64;
        while self.refresh_accum >= DRAM_REFRESH_PERIOD {
            self.refresh_accum -= DRAM_REFRESH_PERIOD;
            refresh_now += DRAM_REFRESH_COST;
        }
        self.dram_refresh_ticks += refresh_now;
        self.advance_timers(ticks);
        refresh_now
    }

    /// Advances `total_ticks` and Mikey timers by `ticks` without generating additional refresh overhead.
    pub fn advance_timers(&mut self, ticks: u64) {
        self.total_ticks += ticks;
        let mut borrows = [0u64; 8];
        for (i, timer) in self.timers.iter_mut().enumerate() {
            let src = timer.source();
            if src < 7 && timer.enabled() {
                let period = SOURCE_PERIODS[usize::from(src)];
                timer.tick_accum += ticks;
                while timer.tick_accum >= period {
                    timer.tick_accum -= period;
                    if timer.pulse() {
                        borrows[i] += 1;
                    }
                }
            }
        }
        for &(up, down) in &LINK_PAIRS {
            if borrows[up] > 0 && self.timers[down].source() == 7 {
                for _ in 0..borrows[up] {
                    if self.timers[down].pulse() {
                        borrows[down] += 1;
                    }
                }
            }
        }
        self.hblank_count += borrows[0];
        self.vblank_count += borrows[2];
        for (i, &b) in borrows.iter().enumerate() {
            if b > 0 && self.timers[i].irq_enabled() {
                self.int_status |= 1u8 << i;
                self.cpu_sleeping = false;
            }
        }
    }
}
