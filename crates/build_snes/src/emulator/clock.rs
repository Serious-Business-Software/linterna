//! The console's master clock and the NTSC picture schedule that it drives.

/// Master clocks a second on an NTSC console.
pub const MASTER_HZ: u64 = 21_477_272;
/// Master clocks in one scanline.
pub const LINE_CLOCKS: u64 = 1_364;
/// Master clocks in one refresh of the picture: 262 scanlines.
pub const REFRESH_CLOCKS: u64 = 262 * LINE_CLOCKS;
/// The first scanline of VBlank, after 224 visible lines and the blank line above them.
const VBLANK_LINE: u64 = 225;
/// The console stops the CPU for this long in every scanline to refresh work RAM.
const DRAM_REFRESH: u64 = 40;
/// How long the console reads the pads for, from the start of VBlank.
const JOYPAD_CLOCKS: u64 = 4_224;

/// Time since power-on in master clocks.
#[derive(Clone, Debug)]
pub(super) struct Clock {
    now: u64,
    next_dram: u64,
    next_vblank: u64,
}

impl Clock {
    pub(super) fn new() -> Clock {
        Clock {
            now: 0,
            next_dram: 538,
            next_vblank: VBLANK_LINE * LINE_CLOCKS,
        }
    }

    pub(super) fn now(&self) -> u64 {
        self.now
    }

    /// Passes `clocks`, and the pauses for work RAM that fall into them.
    pub(super) fn tick(&mut self, clocks: u64) {
        self.now += clocks;
        while self.now >= self.next_dram {
            self.now += DRAM_REFRESH;
            self.next_dram += LINE_CLOCKS;
        }
    }

    /// True once for each VBlank that has started.
    pub(super) fn vblank_started(&mut self) -> bool {
        let started = self.now >= self.next_vblank;
        if started {
            self.next_vblank += REFRESH_CLOCKS;
        }
        started
    }

    /// Passes the time until the next VBlank starts.
    pub(super) fn skip_to_vblank(&mut self) {
        let wait = self.next_vblank.saturating_sub(self.now);
        self.next_dram += wait / LINE_CLOCKS * LINE_CLOCKS;
        self.now = self.now.max(self.next_vblank);
        while self.next_dram <= self.now {
            self.next_dram += LINE_CLOCKS;
        }
    }

    pub(super) fn in_vblank(&self) -> bool {
        self.now % REFRESH_CLOCKS >= VBLANK_LINE * LINE_CLOCKS
    }

    /// Whether the console is still reading the pads, when `$4218` holds nothing useful.
    pub(super) fn reading_pads(&self) -> bool {
        let line0 = self.now % REFRESH_CLOCKS;
        let start = VBLANK_LINE * LINE_CLOCKS;
        (start..start + JOYPAD_CLOCKS).contains(&line0)
    }
}

/// How long something ran on the console.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// Master clocks.
    pub clocks: u64,
    /// How many times the picture was refreshed meanwhile.
    pub refreshes: u64,
}

impl Ran {
    pub fn seconds(&self) -> f64 {
        self.clocks as f64 / MASTER_HZ as f64
    }
}
