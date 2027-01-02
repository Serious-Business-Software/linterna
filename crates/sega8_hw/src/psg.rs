//! Texas Instruments SN76489 Programmable Sound Generator with Game Gear stereo panning (port `0x06`).

const VOL_TABLE: [i16; 16] = [
    4096, 3254, 2584, 2053, 1631, 1295, 1029, 817, 649, 516, 410, 325, 258, 205, 163, 0,
];

#[derive(Clone, Debug)]
pub struct Psg {
    tone_reg: [u16; 3],
    tone_cnt: [u16; 3],
    polarity: [i16; 4],
    volume: [u8; 4],
    noise_ctrl: u8,
    noise_cnt: u16,
    lfsr: u16,
    latched_ch: usize,
    latched_vol: bool,
    stereo: u8,
    clock_rem: u64,
    writes: u64,
}

impl Default for Psg {
    fn default() -> Self {
        Self::new()
    }
}

impl Psg {
    pub fn new() -> Self {
        Self {
            tone_reg: [0; 3],
            tone_cnt: [0; 3],
            polarity: [1, 1, 1, 1],
            volume: [0x0F; 4],
            noise_ctrl: 0,
            noise_cnt: 0,
            lfsr: 0x8000,
            latched_ch: 0,
            latched_vol: false,
            stereo: 0xFF,
            clock_rem: 0,
            writes: 0,
        }
    }

    pub fn tone_period(&self, ch: usize) -> u16 {
        self.tone_reg[ch.min(2)]
    }
    pub fn volume(&self, ch: usize) -> u8 {
        self.volume[ch.min(3)]
    }
    pub fn noise_ctrl(&self) -> u8 {
        self.noise_ctrl
    }
    pub fn stereo(&self) -> u8 {
        self.stereo
    }
    pub fn writes(&self) -> u64 {
        self.writes
    }

    /// Writes a byte to the SN76489 data port (`0x7F` / `0x7E`).
    pub fn write(&mut self, val: u8) {
        self.writes += 1;
        if (val & 0x80) != 0 {
            self.latched_ch = usize::from((val >> 5) & 3);
            self.latched_vol = (val & 0x10) != 0;
            let data = val & 0x0F;
            if self.latched_vol {
                self.volume[self.latched_ch] = data;
            } else if self.latched_ch < 3 {
                self.tone_reg[self.latched_ch] =
                    (self.tone_reg[self.latched_ch] & 0x3F0) | u16::from(data);
            } else {
                self.noise_ctrl = data & 0x07;
                self.lfsr = 0x8000;
            }
        } else if self.latched_vol {
            self.volume[self.latched_ch] = val & 0x0F;
        } else if self.latched_ch < 3 {
            self.tone_reg[self.latched_ch] =
                (self.tone_reg[self.latched_ch] & 0x00F) | (u16::from(val & 0x3F) << 4);
        } else {
            self.noise_ctrl = val & 0x07;
            self.lfsr = 0x8000;
        }
    }

    /// Writes the Game Gear stereo panning register at I/O port `0x06` (bits 0..3 Right, bits 4..7 Left).
    pub fn write_stereo(&mut self, val: u8) {
        self.stereo = val;
    }

    /// Advances PSG dividers by `cpu_cycles` Z80 T-states (PSG clocks at CPU / 16).
    pub fn tick(&mut self, cpu_cycles: u64) {
        self.clock_rem += cpu_cycles;
        let ticks = self.clock_rem / 16;
        self.clock_rem %= 16;
        for _ in 0..ticks {
            for ch in 0..3 {
                if self.tone_cnt[ch] > 0 {
                    self.tone_cnt[ch] -= 1;
                }
                if self.tone_cnt[ch] == 0 {
                    self.tone_cnt[ch] = self.tone_reg[ch].max(1);
                    if self.tone_reg[ch] > 1 {
                        self.polarity[ch] = -self.polarity[ch];
                    } else {
                        self.polarity[ch] = 1;
                    }
                }
            }
            if self.noise_cnt > 0 {
                self.noise_cnt -= 1;
            }
            if self.noise_cnt == 0 {
                self.noise_cnt = match self.noise_ctrl & 3 {
                    0 => 0x10,
                    1 => 0x20,
                    2 => 0x40,
                    _ => self.tone_reg[2].max(1),
                };
                self.polarity[3] = -self.polarity[3];
                if self.polarity[3] > 0 {
                    let fb = if (self.noise_ctrl & 4) != 0 {
                        (self.lfsr & 1) ^ ((self.lfsr >> 3) & 1)
                    } else {
                        self.lfsr & 1
                    };
                    self.lfsr = (self.lfsr >> 1) | (fb << 15);
                }
            }
        }
    }

    /// Returns the instantaneous stereo `(left, right)` PCM sample.
    pub fn sample_stereo(&self) -> (i16, i16) {
        let mut left = 0i32;
        let mut right = 0i32;
        for ch in 0..4 {
            let amp = i32::from(VOL_TABLE[usize::from(self.volume[ch] & 0x0F)]);
            let sample = if ch < 3 {
                amp * i32::from(self.polarity[ch])
            } else if (self.lfsr & 1) != 0 {
                amp
            } else {
                -amp
            };
            if (self.stereo & (1 << (ch + 4))) != 0 {
                left += sample;
            }
            if (self.stereo & (1 << ch)) != 0 {
                right += sample;
            }
        }
        (
            left.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
            right.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
        )
    }
}
