//! Cycle-accurate MOS 6507 CPU, 6532 RIOT (`128`B RAM, `SWCHA`/`SWCHB`, `TIM1T..T1024T`),
//! NTSC TIA (`VSYNC`, `VBLANK`, `WSYNC`, `RESP*`/`HMOVE`, `PF0..2`, `GRP0..1`, `ENAM0..1`,
//! `ENABL`, `COLU*`, `AUD*`), and `3E` / `4K` / `2K` Cartridge hardware emulator.

use anyhow::{Result, bail, ensure};
use atari2600::keys;
use atari2600::palette::tia_to_rgb;
use atari2600::tia::{CTRLPF_PFP, CTRLPF_REF, CTRLPF_SCORE, HEIGHT, TiaChannel, WIDTH, pf_bit};

const HBLANK_CLOCKS: u16 = 68;
const LINE_CLOCKS: u16 = 228;
const MAX_BOOT_CYCLES: usize = 25_000_000;
const MAX_CYCLES_PER_FRAME: usize = 250_000;

const FLAG_C: u8 = 0x01;
const FLAG_Z: u8 = 0x02;
const FLAG_I: u8 = 0x04;
const FLAG_D: u8 = 0x08;
const FLAG_B: u8 = 0x10;
const FLAG_U: u8 = 0x20;
const FLAG_V: u8 = 0x40;
const FLAG_N: u8 = 0x80;

/// One completed NTSC television frame captured from the emulated TIA CRT beam.
#[derive(Clone, Debug)]
pub struct EmulatedFrame {
    /// Total horizontal scanlines between VSYNC pulses (`262` for standard NTSC).
    pub scanlines: u16,
    /// Non-VBLANK visible scanlines rendered (`192` for standard NTSC).
    pub visible_lines: u16,
    /// `160 x 192` RGBA8 scanline image rasterized live by the TIA color clock beam.
    pub rgba: Vec<u8>,
    pub colubk: u8,
    pub colupf: u8,
    pub colup0: u8,
    pub colup1: u8,
    pub p0_x: u8,
    pub p1_x: u8,
    pub m0_x: u8,
    pub m1_x: u8,
    pub bl_x: u8,
    pub p0_active_lines: u16,
    pub p1_active_lines: u16,
    pub m0_active_lines: u16,
    pub m1_active_lines: u16,
    pub bl_active_lines: u16,
    pub pf_lit_pixels: u32,
    pub audio: [TiaChannel; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BankSlot {
    Rom(usize),
    Ram(usize),
}

struct Cartridge {
    rom: Vec<u8>,
    num_2k_banks: usize,
    banked_3e: bool,
    ram_bank_hi: usize,
    slot: BankSlot,
    ram: Vec<[u8; 1024]>,
}

impl Cartridge {
    fn new(bytes: &[u8]) -> Result<Cartridge> {
        ensure!(
            bytes.len() >= 2048 && bytes.len().is_multiple_of(2048),
            "Atari 2600 ROM size ({}) must be a multiple of 2048 bytes",
            bytes.len()
        );
        let num_2k_banks = bytes.len() / 2048;
        let banked_3e = bytes.len() > 4096 || has_3e_signature(bytes);
        Ok(Cartridge {
            rom: bytes.to_vec(),
            num_2k_banks,
            banked_3e,
            ram_bank_hi: 0,
            slot: BankSlot::Rom(0),
            ram: vec![[0_u8; 1024]; if banked_3e { 544 } else { 0 }],
        })
    }

    fn select_rom(&mut self, bank: u8) {
        if self.banked_3e {
            self.slot = BankSlot::Rom(usize::from(bank) % self.num_2k_banks);
        }
    }

    fn select_ram_hi(&mut self, hi: u8) {
        if self.banked_3e {
            self.ram_bank_hi = usize::from(hi & 0x03);
        }
    }

    fn select_ram(&mut self, bank: u8) {
        if self.banked_3e && !self.ram.is_empty() {
            let idx = ((self.ram_bank_hi << 8) | usize::from(bank)) % self.ram.len();
            self.slot = BankSlot::Ram(idx);
        }
    }

    fn read(&self, addr13: u16) -> u8 {
        let offset = usize::from(addr13 & 0x0FFF);
        if !self.banked_3e {
            if self.rom.len() == 2048 {
                return self.rom[offset & 0x07FF];
            }
            return self.rom[offset];
        }
        if offset >= 0x0800 {
            let fixed_base = (self.num_2k_banks - 1) * 2048;
            self.rom[fixed_base + (offset - 0x0800)]
        } else {
            match self.slot {
                BankSlot::Rom(bank) => self.rom[bank * 2048 + offset],
                BankSlot::Ram(bank) => {
                    if offset < 0x0400 {
                        self.ram[bank][offset]
                    } else {
                        0xFF
                    }
                }
            }
        }
    }

    fn write(&mut self, addr13: u16, val: u8) {
        if !self.banked_3e {
            return;
        }
        let offset = usize::from(addr13 & 0x0FFF);
        if (0x0400..0x0800).contains(&offset)
            && let BankSlot::Ram(bank) = self.slot
        {
            self.ram[bank][offset - 0x0400] = val;
        }
    }
}

fn has_3e_signature(rom: &[u8]) -> bool {
    rom.windows(2).filter(|w| *w == [0x85, 0x3E]).count() >= 2
}

struct Riot6532 {
    ram: [u8; 128],
    swcha: u8,
    swchb: u8,
    intim: u8,
    interval: u16,
    subcycles: u16,
    underflowed: bool,
    timint: u8,
}

impl Default for Riot6532 {
    fn default() -> Self {
        Riot6532 {
            ram: [0; 128],
            swcha: 0xFF,
            swchb: 0x0B, // Color TV (bit 3 = 1), Reset & Select unpressed (bits 0..1 = 1)
            intim: 0,
            interval: 1024,
            subcycles: 1024,
            underflowed: false,
            timint: 0,
        }
    }
}

impl Riot6532 {
    fn set_controls(&mut self, bits: u16) {
        let mut swcha = 0xFF_u8;
        // Player 1 (Left port): upper nibble bits 7..4
        if bits & keys::RIGHT != 0 {
            swcha &= !0x80;
        }
        if bits & keys::LEFT != 0 {
            swcha &= !0x40;
        }
        if bits & keys::DOWN != 0 {
            swcha &= !0x20;
        }
        if bits & keys::UP != 0 {
            swcha &= !0x10;
        }
        // Player 2 (Right port): lower nibble bits 3..0
        if bits & keys::P2_RIGHT != 0 {
            swcha &= !0x08;
        }
        if bits & keys::P2_LEFT != 0 {
            swcha &= !0x04;
        }
        if bits & keys::P2_DOWN != 0 {
            swcha &= !0x02;
        }
        if bits & keys::P2_UP != 0 {
            swcha &= !0x01;
        }
        self.swcha = swcha;

        // SWCHB: bit 0 = Reset (active-low), bit 1 = Select (active-low), bit 3 = Color (1),
        // bit 6 = Left Difficulty A (1 = A, 0 = B), bit 7 = Right Difficulty A (1 = A, 0 = B).
        let mut swchb = 0x0B_u8;
        if bits & keys::RESET != 0 {
            swchb &= !0x01;
        }
        if bits & keys::SELECT != 0 {
            swchb &= !0x02;
        }
        if bits & keys::LEFT_DIFF_A != 0 {
            swchb |= 0x40;
        }
        if bits & keys::RIGHT_DIFF_A != 0 {
            swchb |= 0x80;
        }
        self.swchb = swchb;
    }

    fn tick(&mut self) {
        if self.underflowed {
            self.intim = self.intim.wrapping_sub(1);
        } else {
            self.subcycles = self.subcycles.saturating_sub(1);
            if self.subcycles == 0 {
                if self.intim == 0 {
                    self.intim = 0xFF;
                    self.underflowed = true;
                    self.timint |= 0x80;
                } else {
                    self.intim -= 1;
                    self.subcycles = self.interval;
                }
            }
        }
    }

    fn read_io(&mut self, addr: u16) -> u8 {
        match addr & 0x07 {
            0x00 => self.swcha,
            0x01 => 0,
            0x02 => self.swchb,
            0x03 => 0,
            0x04 | 0x06 => {
                self.underflowed = false;
                self.timint &= !0x80;
                self.intim
            }
            _ => self.timint,
        }
    }

    fn write_io(&mut self, addr: u16, val: u8) {
        if addr & 0x10 != 0 {
            let interval = match addr & 0x03 {
                0x00 => 1,
                0x01 => 8,
                0x02 => 64,
                _ => 1024,
            };
            self.intim = val;
            self.interval = interval;
            self.subcycles = interval;
            self.underflowed = false;
            self.timint &= !0x80;
        }
    }
}

struct TiaChip {
    clock: u16,
    scanlines: u16,
    visible_y: u16,
    vsync: u8,
    vblank: u8,
    inpt4: u8,
    inpt5: u8,
    colubk: u8,
    colupf: u8,
    colup0: u8,
    colup1: u8,
    ctrlpf: u8,
    nusiz0: u8,
    nusiz1: u8,
    refp0: bool,
    refp1: bool,
    pf0: u8,
    pf1: u8,
    pf2: u8,
    grp0: u8,
    grp1: u8,
    enam0: bool,
    enam1: bool,
    enabl: bool,
    p0_x: u8,
    p1_x: u8,
    m0_x: u8,
    m1_x: u8,
    bl_x: u8,
    hmp0: u8,
    hmp1: u8,
    hmm0: u8,
    hmm1: u8,
    hmbl: u8,
    audio: [TiaChannel; 2],
    canvas: Vec<u8>,
    p0_line_seen: bool,
    p1_line_seen: bool,
    m0_line_seen: bool,
    m1_line_seen: bool,
    bl_line_seen: bool,
    p0_active_lines: u16,
    p1_active_lines: u16,
    m0_active_lines: u16,
    m1_active_lines: u16,
    bl_active_lines: u16,
    pf_lit_pixels: u32,
    has_synced: bool,
    completed: Option<EmulatedFrame>,
}

impl Default for TiaChip {
    fn default() -> Self {
        TiaChip {
            clock: 0,
            scanlines: 0,
            visible_y: 0,
            vsync: 0,
            vblank: 0x02,
            inpt4: 0x80,
            inpt5: 0x80,
            colubk: 0,
            colupf: 0,
            colup0: 0,
            colup1: 0,
            ctrlpf: 0,
            nusiz0: 0,
            nusiz1: 0,
            refp0: false,
            refp1: false,
            pf0: 0,
            pf1: 0,
            pf2: 0,
            grp0: 0,
            grp1: 0,
            enam0: false,
            enam1: false,
            enabl: false,
            p0_x: 0,
            p1_x: 0,
            m0_x: 0,
            m1_x: 0,
            bl_x: 0,
            hmp0: 0,
            hmp1: 0,
            hmm0: 0,
            hmm1: 0,
            hmbl: 0,
            audio: [TiaChannel::default(); 2],
            canvas: vec![0_u8; WIDTH * HEIGHT * 4],
            p0_line_seen: false,
            p1_line_seen: false,
            m0_line_seen: false,
            m1_line_seen: false,
            bl_line_seen: false,
            p0_active_lines: 0,
            p1_active_lines: 0,
            m0_active_lines: 0,
            m1_active_lines: 0,
            bl_active_lines: 0,
            pf_lit_pixels: 0,
            has_synced: false,
            completed: None,
        }
    }
}

impl TiaChip {
    fn set_fire(&mut self, p1_pressed: bool, p2_pressed: bool) {
        self.inpt4 = if p1_pressed { 0x00 } else { 0x80 };
        self.inpt5 = if p2_pressed { 0x00 } else { 0x80 };
    }

    fn step_color_clock(&mut self) {
        let blanked = (self.vblank & 0x02) != 0 || (self.vsync & 0x02) != 0;
        if !blanked && self.clock >= HBLANK_CLOCKS && usize::from(self.visible_y) < HEIGHT {
            let px = usize::from(self.clock - HBLANK_CLOCKS);
            let py = usize::from(self.visible_y);
            self.render_dot(px, py);
        }

        self.clock += 1;
        if self.clock >= LINE_CLOCKS {
            self.clock = 0;
            self.scanlines = self.scanlines.saturating_add(1);
            if !blanked {
                if self.p0_line_seen {
                    self.p0_active_lines += 1;
                }
                if self.p1_line_seen {
                    self.p1_active_lines += 1;
                }
                if self.m0_line_seen {
                    self.m0_active_lines += 1;
                }
                if self.m1_line_seen {
                    self.m1_active_lines += 1;
                }
                if self.bl_line_seen {
                    self.bl_active_lines += 1;
                }
                self.p0_line_seen = false;
                self.p1_line_seen = false;
                self.m0_line_seen = false;
                self.m1_line_seen = false;
                self.bl_line_seen = false;
                self.visible_y = self.visible_y.saturating_add(1);
            }
        }
    }

    fn render_dot(&mut self, px: usize, py: usize) {
        let p0 = self.grp0 != 0 && player_dot(self.grp0, self.p0_x, self.nusiz0, self.refp0, px);
        let m0 = self.enam0
            && line_dot(
                true,
                self.m0_x,
                (self.nusiz0 >> 4) & 3,
                Some(self.nusiz0),
                px,
            );
        let p1 = self.grp1 != 0 && player_dot(self.grp1, self.p1_x, self.nusiz1, self.refp1, px);
        let m1 = self.enam1
            && line_dot(
                true,
                self.m1_x,
                (self.nusiz1 >> 4) & 3,
                Some(self.nusiz1),
                px,
            );
        let bl = self.enabl && line_dot(true, self.bl_x, (self.ctrlpf >> 4) & 3, None, px);
        let pf = (self.pf0 | self.pf1 | self.pf2) != 0 && self.pf_dot(px);

        if p0 {
            self.p0_line_seen = true;
        }
        if p1 {
            self.p1_line_seen = true;
        }
        if m0 {
            self.m0_line_seen = true;
        }
        if m1 {
            self.m1_line_seen = true;
        }
        if bl {
            self.bl_line_seen = true;
        }
        if pf {
            self.pf_lit_pixels += 1;
        }

        let pfp = self.ctrlpf & CTRLPF_PFP != 0;
        let score = self.ctrlpf & CTRLPF_SCORE != 0;
        let pf_col = if pf && score && !bl {
            if px < WIDTH / 2 {
                self.colup0
            } else {
                self.colup1
            }
        } else {
            self.colupf
        };

        let tia = if pfp {
            if pf || bl {
                pf_col
            } else if p0 || m0 {
                self.colup0
            } else if p1 || m1 {
                self.colup1
            } else {
                self.colubk
            }
        } else if p0 || m0 {
            self.colup0
        } else if p1 || m1 {
            self.colup1
        } else if pf || bl {
            pf_col
        } else {
            self.colubk
        };

        let [r, g, b] = tia_to_rgb(tia);
        let at = (py * WIDTH + px) * 4;
        self.canvas[at..at + 4].copy_from_slice(&[r, g, b, 255]);
    }

    fn pf_dot(&self, px: usize) -> bool {
        let col = px / 4;
        let half_col = if col < 20 {
            col
        } else if self.ctrlpf & CTRLPF_REF != 0 {
            39 - col
        } else {
            col - 20
        };
        let (reg_idx, mask) = pf_bit(half_col);
        let reg = match reg_idx {
            0 => self.pf0,
            1 => self.pf1,
            _ => self.pf2,
        };
        reg & mask != 0
    }

    fn read(&self, addr: u16) -> u8 {
        match addr & 0x0F {
            0x0C => self.inpt4,
            0x0D => self.inpt5,
            _ => 0x00,
        }
    }

    /// Writes a TIA register at the end of a CPU write cycle (`self.clock` already advanced by 3).
    /// Returns `true` when `WSYNC` was strobed so the bus stalls until `self.clock == 0`.
    fn write(&mut self, addr: u16, val: u8) -> bool {
        match addr & 0x3F {
            0x00 => {
                // VSYNC: falling edge of bit 1 marks the end of the previous frame and start of the new one.
                let was_sync = (self.vsync & 0x02) != 0;
                let now_sync = (val & 0x02) != 0;
                self.vsync = val;
                if !was_sync && now_sync {
                    if self.has_synced && self.scanlines >= 10 {
                        let rgba = std::mem::replace(&mut self.canvas, vec![0; WIDTH * HEIGHT * 4]);
                        self.completed = Some(EmulatedFrame {
                            scanlines: self.scanlines,
                            visible_lines: self.visible_y,
                            rgba,
                            colubk: self.colubk,
                            colupf: self.colupf,
                            colup0: self.colup0,
                            colup1: self.colup1,
                            p0_x: self.p0_x,
                            p1_x: self.p1_x,
                            m0_x: self.m0_x,
                            m1_x: self.m1_x,
                            bl_x: self.bl_x,
                            p0_active_lines: self.p0_active_lines,
                            p1_active_lines: self.p1_active_lines,
                            m0_active_lines: self.m0_active_lines,
                            m1_active_lines: self.m1_active_lines,
                            bl_active_lines: self.bl_active_lines,
                            pf_lit_pixels: self.pf_lit_pixels,
                            audio: self.audio,
                        });
                    } else {
                        self.canvas.fill(0);
                    }
                    self.has_synced = true;
                    self.scanlines = 0;
                    self.visible_y = 0;
                    self.p0_active_lines = 0;
                    self.p1_active_lines = 0;
                    self.m0_active_lines = 0;
                    self.m1_active_lines = 0;
                    self.bl_active_lines = 0;
                    self.pf_lit_pixels = 0;
                }
            }
            0x01 => self.vblank = val,
            0x02 => return true, // WSYNC
            0x04 => self.nusiz0 = val,
            0x05 => self.nusiz1 = val,
            0x06 => self.colup0 = val & 0xFE,
            0x07 => self.colup1 = val & 0xFE,
            0x08 => self.colupf = val & 0xFE,
            0x09 => self.colubk = val & 0xFE,
            0x0A => self.ctrlpf = val,
            0x0B => self.refp0 = (val & 0x08) != 0,
            0x0C => self.refp1 = (val & 0x08) != 0,
            0x0D => self.pf0 = val & 0xF0,
            0x0E => self.pf1 = val,
            0x0F => self.pf2 = val,
            0x10 => self.p0_x = resp_x(self.clock, 5),
            0x11 => self.p1_x = resp_x(self.clock, 5),
            0x12 => self.m0_x = resp_x(self.clock, 4),
            0x13 => self.m1_x = resp_x(self.clock, 4),
            0x14 => self.bl_x = resp_x(self.clock, 4),
            0x15 => self.audio[0].audc = val & 0x0F,
            0x16 => self.audio[1].audc = val & 0x0F,
            0x17 => self.audio[0].audf = val & 0x1F,
            0x18 => self.audio[1].audf = val & 0x1F,
            0x19 => self.audio[0].audv = val & 0x0F,
            0x1A => self.audio[1].audv = val & 0x0F,
            0x1B => self.grp0 = val,
            0x1C => self.grp1 = val,
            0x1D => self.enam0 = (val & 0x02) != 0,
            0x1E => self.enam1 = (val & 0x02) != 0,
            0x1F => self.enabl = (val & 0x02) != 0,
            0x20 => self.hmp0 = val,
            0x21 => self.hmp1 = val,
            0x22 => self.hmm0 = val,
            0x23 => self.hmm1 = val,
            0x24 => self.hmbl = val,
            0x2A => {
                // HMOVE applies signed upper-nibble shifts (positive moves LEFT).
                self.p0_x = apply_hmove(self.p0_x, self.hmp0);
                self.p1_x = apply_hmove(self.p1_x, self.hmp1);
                self.m0_x = apply_hmove(self.m0_x, self.hmm0);
                self.m1_x = apply_hmove(self.m1_x, self.hmm1);
                self.bl_x = apply_hmove(self.bl_x, self.hmbl);
            }
            0x2B => {
                self.hmp0 = 0;
                self.hmp1 = 0;
                self.hmm0 = 0;
                self.hmm1 = 0;
                self.hmbl = 0;
            }
            0x28 if val & 0x02 != 0 => {
                // RESMP0: lock/reset missile 0 to player 0 center when bit 1 != 0
                self.m0_x = self.p0_x.wrapping_add(4) % (WIDTH as u8);
            }
            0x29 if val & 0x02 != 0 => {
                self.m1_x = self.p1_x.wrapping_add(4) % (WIDTH as u8);
            }
            _ => {}
        }
        false
    }
}

fn resp_x(clock_after_write: u16, latch_delay: u16) -> u8 {
    let c = if clock_after_write == 0 {
        LINE_CLOCKS
    } else {
        clock_after_write
    };
    if c < HBLANK_CLOCKS {
        (latch_delay.saturating_sub(2)) as u8
    } else {
        ((c + latch_delay - HBLANK_CLOCKS) % (WIDTH as u16)) as u8
    }
}

fn apply_hmove(x: u8, hm: u8) -> u8 {
    let shift = i32::from((hm as i8) >> 4);
    (i32::from(x) - shift).rem_euclid(WIDTH as i32) as u8
}

fn player_dot(grp: u8, base_x: u8, nusiz: u8, reflect: bool, px: usize) -> bool {
    if grp == 0 {
        return false;
    }
    let (scale, copies): (usize, &[usize]) = match nusiz & 0x07 {
        0x00 => (1, &[0]),
        0x01 => (1, &[0, 16]),
        0x02 => (1, &[0, 32]),
        0x03 => (1, &[0, 16, 32]),
        0x04 => (1, &[0, 64]),
        0x05 => (2, &[0]),
        0x06 => (1, &[0, 32, 64]),
        _ => (4, &[0]),
    };
    let span = 8 * scale;
    let bx = usize::from(base_x);
    for &off in copies {
        let start = (bx + off) % WIDTH;
        let rel = if px >= start {
            px - start
        } else {
            px + WIDTH - start
        };
        if rel < span {
            let col = rel / scale;
            let bit = if reflect { col } else { 7 - col };
            if (grp >> bit) & 1 != 0 {
                return true;
            }
        }
    }
    false
}

fn line_dot(enabled: bool, base_x: u8, width_shift: u8, nusiz: Option<u8>, px: usize) -> bool {
    if !enabled {
        return false;
    }
    let w = 1_usize << (width_shift & 3);
    let copies: &[usize] = match nusiz.map(|n| n & 0x07) {
        Some(0x01) => &[0, 16],
        Some(0x02) => &[0, 32],
        Some(0x03) => &[0, 16, 32],
        Some(0x04) => &[0, 64],
        Some(0x06) => &[0, 32, 64],
        _ => &[0],
    };
    let bx = usize::from(base_x);
    for &off in copies {
        let start = (bx + off) % WIDTH;
        let rel = if px >= start {
            px - start
        } else {
            px + WIDTH - start
        };
        if rel < w {
            return true;
        }
    }
    false
}

struct Bus {
    cart: Cartridge,
    riot: Riot6532,
    tia: TiaChip,
    cycles: u64,
}

impl Bus {
    fn tick(&mut self) {
        self.cycles += 1;
        self.riot.tick();
        self.tia.step_color_clock();
        self.tia.step_color_clock();
        self.tia.step_color_clock();
    }

    fn peek(&mut self, addr: u16) -> u8 {
        let a = addr & 0x1FFF;
        if a & 0x1000 != 0 {
            self.cart.read(a)
        } else if a & 0x0080 == 0 {
            self.tia.read(a)
        } else if a & 0x0200 == 0 {
            self.riot.ram[usize::from(a & 0x7F)]
        } else {
            self.riot.read_io(a)
        }
    }

    fn read(&mut self, addr: u16) -> u8 {
        self.tick();
        self.peek(addr)
    }

    fn write(&mut self, addr: u16, val: u8) {
        self.tick();
        let a = addr & 0x1FFF;
        if a & 0x1000 != 0 {
            self.cart.write(a, val);
        } else if a & 0x0080 == 0 {
            if a == 0x003D {
                self.cart.select_ram_hi(val);
            } else if a == 0x003E {
                self.cart.select_ram(val);
            } else if a == 0x003F {
                self.cart.select_rom(val);
            }
            if self.tia.write(a, val) {
                while self.tia.clock != 0 {
                    self.tick();
                }
            }
        } else if a & 0x0200 == 0 {
            self.riot.ram[usize::from(a & 0x7F)] = val;
        } else {
            self.riot.write_io(a, val);
        }
    }
}

#[derive(Clone, Debug)]
struct Cpu6507 {
    a: u8,
    x: u8,
    y: u8,
    sp: u8,
    pc: u16,
    p: u8,
}

impl Cpu6507 {
    fn reset(bus: &mut Bus) -> Cpu6507 {
        let lo = u16::from(bus.peek(0x1FFC));
        let hi = u16::from(bus.peek(0x1FFD));
        Cpu6507 {
            a: 0,
            x: 0,
            y: 0,
            sp: 0xFD,
            pc: lo | (hi << 8),
            p: FLAG_I | FLAG_U,
        }
    }

    fn set_nz(&mut self, v: u8) -> u8 {
        self.p &= !(FLAG_N | FLAG_Z);
        if v == 0 {
            self.p |= FLAG_Z;
        }
        if v & 0x80 != 0 {
            self.p |= FLAG_N;
        }
        v
    }

    fn set_flag(&mut self, mask: u8, cond: bool) {
        if cond {
            self.p |= mask;
        } else {
            self.p &= !mask;
        }
    }

    fn flag(&self, mask: u8) -> bool {
        (self.p & mask) != 0
    }

    fn fetch8(&mut self, bus: &mut Bus) -> u8 {
        let v = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    fn fetch16(&mut self, bus: &mut Bus) -> u16 {
        let lo = u16::from(self.fetch8(bus));
        let hi = u16::from(self.fetch8(bus));
        lo | (hi << 8)
    }

    fn push8(&mut self, bus: &mut Bus, v: u8) {
        bus.write(0x0100 | u16::from(self.sp), v);
        self.sp = self.sp.wrapping_sub(1);
    }

    fn pop8(&mut self, bus: &mut Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        bus.read(0x0100 | u16::from(self.sp))
    }

    // Addressing mode helpers matching exact NMOS 6502 bus cycles
    fn addr_zp(&mut self, bus: &mut Bus) -> u16 {
        u16::from(self.fetch8(bus))
    }

    fn addr_zpx(&mut self, bus: &mut Bus) -> u16 {
        let base = self.fetch8(bus);
        bus.tick();
        u16::from(base.wrapping_add(self.x))
    }

    fn addr_zpy(&mut self, bus: &mut Bus) -> u16 {
        let base = self.fetch8(bus);
        bus.tick();
        u16::from(base.wrapping_add(self.y))
    }

    fn addr_abs(&mut self, bus: &mut Bus) -> u16 {
        self.fetch16(bus)
    }

    fn addr_absx(&mut self, bus: &mut Bus, always_extra: bool) -> u16 {
        let base = self.fetch16(bus);
        let addr = base.wrapping_add(u16::from(self.x));
        if always_extra || (base & 0xFF00) != (addr & 0xFF00) {
            bus.tick();
        }
        addr
    }

    fn addr_absy(&mut self, bus: &mut Bus, always_extra: bool) -> u16 {
        let base = self.fetch16(bus);
        let addr = base.wrapping_add(u16::from(self.y));
        if always_extra || (base & 0xFF00) != (addr & 0xFF00) {
            bus.tick();
        }
        addr
    }

    fn addr_indx(&mut self, bus: &mut Bus) -> u16 {
        let zp = self.fetch8(bus);
        bus.tick();
        let ptr = zp.wrapping_add(self.x);
        let lo = u16::from(bus.read(u16::from(ptr)));
        let hi = u16::from(bus.read(u16::from(ptr.wrapping_add(1))));
        lo | (hi << 8)
    }

    fn addr_indy(&mut self, bus: &mut Bus, always_extra: bool) -> u16 {
        let ptr = self.fetch8(bus);
        let lo = u16::from(bus.read(u16::from(ptr)));
        let hi = u16::from(bus.read(u16::from(ptr.wrapping_add(1))));
        let base = lo | (hi << 8);
        let addr = base.wrapping_add(u16::from(self.y));
        if always_extra || (base & 0xFF00) != (addr & 0xFF00) {
            bus.tick();
        }
        addr
    }

    fn branch(&mut self, bus: &mut Bus, cond: bool) {
        let off = self.fetch8(bus) as i8;
        if cond {
            bus.tick();
            let target = self.pc.wrapping_add(off as i16 as u16);
            if (self.pc & 0xFF00) != (target & 0xFF00) {
                bus.tick();
            }
            self.pc = target;
        }
    }

    fn adc(&mut self, val: u8) {
        let c = u16::from(self.flag(FLAG_C));
        if self.flag(FLAG_D) {
            let mut al = (self.a & 0x0F) + (val & 0x0F) + (c as u8);
            if al > 9 {
                al = al.wrapping_add(6);
            }
            let mut ah = (self.a >> 4) + (val >> 4) + u8::from(al > 0x0F);
            let bin = u16::from(self.a) + u16::from(val) + c;
            self.set_flag(FLAG_Z, (bin & 0xFF) == 0);
            self.set_flag(FLAG_N, (ah & 0x08) != 0);
            let signed_res = (ah << 4) | (al & 0x0F);
            self.set_flag(
                FLAG_V,
                (!(self.a ^ val) & (self.a ^ signed_res) & 0x80) != 0,
            );
            if ah > 9 {
                ah = ah.wrapping_add(6);
            }
            self.set_flag(FLAG_C, ah > 0x0F);
            self.a = (ah << 4) | (al & 0x0F);
        } else {
            let sum = u16::from(self.a) + u16::from(val) + c;
            let res = (sum & 0xFF) as u8;
            self.set_flag(FLAG_C, sum > 0xFF);
            self.set_flag(FLAG_V, (!(self.a ^ val) & (self.a ^ res) & 0x80) != 0);
            self.a = self.set_nz(res);
        }
    }

    fn sbc(&mut self, val: u8) {
        let borrow = u16::from(!self.flag(FLAG_C));
        let diff = u16::from(self.a)
            .wrapping_sub(u16::from(val))
            .wrapping_sub(borrow);
        let bin = (diff & 0xFF) as u8;
        self.set_flag(FLAG_V, ((self.a ^ val) & (self.a ^ bin) & 0x80) != 0);
        if self.flag(FLAG_D) {
            let mut al = (self.a & 0x0F)
                .wrapping_sub(val & 0x0F)
                .wrapping_sub(borrow as u8);
            if (al & 0x10) != 0 {
                al = (al.wrapping_sub(6)) & 0x0F;
                let mut ah = (self.a >> 4).wrapping_sub(val >> 4).wrapping_sub(1);
                if (ah & 0x10) != 0 {
                    ah = ah.wrapping_sub(6);
                }
                self.a = (ah << 4) | al;
            } else {
                let mut ah = (self.a >> 4).wrapping_sub(val >> 4);
                if (ah & 0x10) != 0 {
                    ah = ah.wrapping_sub(6);
                }
                self.a = (ah << 4) | (al & 0x0F);
            }
            self.set_flag(FLAG_C, diff < 0x100);
            self.set_nz(bin);
        } else {
            self.set_flag(FLAG_C, diff < 0x100);
            self.a = self.set_nz(bin);
        }
    }

    fn cmp(&mut self, reg: u8, val: u8) {
        self.set_flag(FLAG_C, reg >= val);
        self.set_nz(reg.wrapping_sub(val));
    }

    fn step(&mut self, bus: &mut Bus) -> Result<()> {
        let op = self.fetch8(bus);
        match op {
            // LDA
            0xA9 => {
                let v = self.fetch8(bus);
                self.a = self.set_nz(v);
            }
            0xA5 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.a = self.set_nz(v);
            }
            0xB5 => {
                let a = self.addr_zpx(bus);
                let v = bus.read(a);
                self.a = self.set_nz(v);
            }
            0xAD => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.a = self.set_nz(v);
            }
            0xBD => {
                let a = self.addr_absx(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(v);
            }
            0xB9 => {
                let a = self.addr_absy(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(v);
            }
            0xA1 => {
                let a = self.addr_indx(bus);
                let v = bus.read(a);
                self.a = self.set_nz(v);
            }
            0xB1 => {
                let a = self.addr_indy(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(v);
            }

            // LDX
            0xA2 => {
                let v = self.fetch8(bus);
                self.x = self.set_nz(v);
            }
            0xA6 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.x = self.set_nz(v);
            }
            0xB6 => {
                let a = self.addr_zpy(bus);
                let v = bus.read(a);
                self.x = self.set_nz(v);
            }
            0xAE => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.x = self.set_nz(v);
            }
            0xBE => {
                let a = self.addr_absy(bus, false);
                let v = bus.read(a);
                self.x = self.set_nz(v);
            }

            // LDY
            0xA0 => {
                let v = self.fetch8(bus);
                self.y = self.set_nz(v);
            }
            0xA4 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.y = self.set_nz(v);
            }
            0xB4 => {
                let a = self.addr_zpx(bus);
                let v = bus.read(a);
                self.y = self.set_nz(v);
            }
            0xAC => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.y = self.set_nz(v);
            }
            0xBC => {
                let a = self.addr_absx(bus, false);
                let v = bus.read(a);
                self.y = self.set_nz(v);
            }

            // STA
            0x85 => {
                let a = self.addr_zp(bus);
                bus.write(a, self.a);
            }
            0x95 => {
                let a = self.addr_zpx(bus);
                bus.write(a, self.a);
            }
            0x8D => {
                let a = self.addr_abs(bus);
                bus.write(a, self.a);
            }
            0x9D => {
                let a = self.addr_absx(bus, true);
                bus.write(a, self.a);
            }
            0x99 => {
                let a = self.addr_absy(bus, true);
                bus.write(a, self.a);
            }
            0x81 => {
                let a = self.addr_indx(bus);
                bus.write(a, self.a);
            }
            0x91 => {
                let a = self.addr_indy(bus, true);
                bus.write(a, self.a);
            }

            // STX / STY
            0x86 => {
                let a = self.addr_zp(bus);
                bus.write(a, self.x);
            }
            0x96 => {
                let a = self.addr_zpy(bus);
                bus.write(a, self.x);
            }
            0x8E => {
                let a = self.addr_abs(bus);
                bus.write(a, self.x);
            }
            0x84 => {
                let a = self.addr_zp(bus);
                bus.write(a, self.y);
            }
            0x94 => {
                let a = self.addr_zpx(bus);
                bus.write(a, self.y);
            }
            0x8C => {
                let a = self.addr_abs(bus);
                bus.write(a, self.y);
            }

            // Register transfers
            0xAA => {
                bus.tick();
                self.x = self.set_nz(self.a);
            }
            0xA8 => {
                bus.tick();
                self.y = self.set_nz(self.a);
            }
            0x8A => {
                bus.tick();
                self.a = self.set_nz(self.x);
            }
            0x98 => {
                bus.tick();
                self.a = self.set_nz(self.y);
            }
            0xBA => {
                bus.tick();
                self.x = self.set_nz(self.sp);
            }
            0x9A => {
                bus.tick();
                self.sp = self.x;
            }

            // Stack
            0x48 => {
                bus.tick();
                self.push8(bus, self.a);
            }
            0x08 => {
                bus.tick();
                self.push8(bus, self.p | FLAG_B | FLAG_U);
            }
            0x68 => {
                bus.tick();
                bus.tick();
                let v = self.pop8(bus);
                self.a = self.set_nz(v);
            }
            0x28 => {
                bus.tick();
                bus.tick();
                let v = self.pop8(bus);
                self.p = (v & !FLAG_B) | FLAG_U;
            }

            // AND
            0x29 => {
                let v = self.fetch8(bus);
                self.a = self.set_nz(self.a & v);
            }
            0x25 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a & v);
            }
            0x35 => {
                let a = self.addr_zpx(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a & v);
            }
            0x2D => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a & v);
            }
            0x3D => {
                let a = self.addr_absx(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a & v);
            }
            0x39 => {
                let a = self.addr_absy(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a & v);
            }
            0x21 => {
                let a = self.addr_indx(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a & v);
            }
            0x31 => {
                let a = self.addr_indy(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a & v);
            }

            // ORA
            0x09 => {
                let v = self.fetch8(bus);
                self.a = self.set_nz(self.a | v);
            }
            0x05 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a | v);
            }
            0x15 => {
                let a = self.addr_zpx(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a | v);
            }
            0x0D => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a | v);
            }
            0x1D => {
                let a = self.addr_absx(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a | v);
            }
            0x19 => {
                let a = self.addr_absy(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a | v);
            }
            0x01 => {
                let a = self.addr_indx(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a | v);
            }
            0x11 => {
                let a = self.addr_indy(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a | v);
            }

            // EOR
            0x49 => {
                let v = self.fetch8(bus);
                self.a = self.set_nz(self.a ^ v);
            }
            0x45 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a ^ v);
            }
            0x55 => {
                let a = self.addr_zpx(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a ^ v);
            }
            0x4D => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a ^ v);
            }
            0x5D => {
                let a = self.addr_absx(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a ^ v);
            }
            0x59 => {
                let a = self.addr_absy(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a ^ v);
            }
            0x41 => {
                let a = self.addr_indx(bus);
                let v = bus.read(a);
                self.a = self.set_nz(self.a ^ v);
            }
            0x51 => {
                let a = self.addr_indy(bus, false);
                let v = bus.read(a);
                self.a = self.set_nz(self.a ^ v);
            }

            // BIT
            0x24 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.set_flag(FLAG_Z, (self.a & v) == 0);
                self.set_flag(FLAG_N, (v & 0x80) != 0);
                self.set_flag(FLAG_V, (v & 0x40) != 0);
            }
            0x2C => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.set_flag(FLAG_Z, (self.a & v) == 0);
                self.set_flag(FLAG_N, (v & 0x80) != 0);
                self.set_flag(FLAG_V, (v & 0x40) != 0);
            }

            // ADC
            0x69 => {
                let v = self.fetch8(bus);
                self.adc(v);
            }
            0x65 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.adc(v);
            }
            0x75 => {
                let a = self.addr_zpx(bus);
                let v = bus.read(a);
                self.adc(v);
            }
            0x6D => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.adc(v);
            }
            0x7D => {
                let a = self.addr_absx(bus, false);
                let v = bus.read(a);
                self.adc(v);
            }
            0x79 => {
                let a = self.addr_absy(bus, false);
                let v = bus.read(a);
                self.adc(v);
            }
            0x61 => {
                let a = self.addr_indx(bus);
                let v = bus.read(a);
                self.adc(v);
            }
            0x71 => {
                let a = self.addr_indy(bus, false);
                let v = bus.read(a);
                self.adc(v);
            }

            // SBC
            0xE9 => {
                let v = self.fetch8(bus);
                self.sbc(v);
            }
            0xE5 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.sbc(v);
            }
            0xF5 => {
                let a = self.addr_zpx(bus);
                let v = bus.read(a);
                self.sbc(v);
            }
            0xED => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.sbc(v);
            }
            0xFD => {
                let a = self.addr_absx(bus, false);
                let v = bus.read(a);
                self.sbc(v);
            }
            0xF9 => {
                let a = self.addr_absy(bus, false);
                let v = bus.read(a);
                self.sbc(v);
            }
            0xE1 => {
                let a = self.addr_indx(bus);
                let v = bus.read(a);
                self.sbc(v);
            }
            0xF1 => {
                let a = self.addr_indy(bus, false);
                let v = bus.read(a);
                self.sbc(v);
            }

            // CMP / CPX / CPY
            0xC9 => {
                let v = self.fetch8(bus);
                self.cmp(self.a, v);
            }
            0xC5 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.cmp(self.a, v);
            }
            0xD5 => {
                let a = self.addr_zpx(bus);
                let v = bus.read(a);
                self.cmp(self.a, v);
            }
            0xCD => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.cmp(self.a, v);
            }
            0xDD => {
                let a = self.addr_absx(bus, false);
                let v = bus.read(a);
                self.cmp(self.a, v);
            }
            0xD9 => {
                let a = self.addr_absy(bus, false);
                let v = bus.read(a);
                self.cmp(self.a, v);
            }
            0xC1 => {
                let a = self.addr_indx(bus);
                let v = bus.read(a);
                self.cmp(self.a, v);
            }
            0xD1 => {
                let a = self.addr_indy(bus, false);
                let v = bus.read(a);
                self.cmp(self.a, v);
            }
            0xE0 => {
                let v = self.fetch8(bus);
                self.cmp(self.x, v);
            }
            0xE4 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.cmp(self.x, v);
            }
            0xEC => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.cmp(self.x, v);
            }
            0xC0 => {
                let v = self.fetch8(bus);
                self.cmp(self.y, v);
            }
            0xC4 => {
                let a = self.addr_zp(bus);
                let v = bus.read(a);
                self.cmp(self.y, v);
            }
            0xCC => {
                let a = self.addr_abs(bus);
                let v = bus.read(a);
                self.cmp(self.y, v);
            }

            // INC / DEC / INX / DEX / INY / DEY
            0xE6 | 0xF6 | 0xEE | 0xFE => {
                let a = match op {
                    0xE6 => self.addr_zp(bus),
                    0xF6 => self.addr_zpx(bus),
                    0xEE => self.addr_abs(bus),
                    _ => self.addr_absx(bus, true),
                };
                let v = bus.read(a).wrapping_add(1);
                bus.tick();
                bus.write(a, v);
                self.set_nz(v);
            }
            0xC6 | 0xD6 | 0xCE | 0xDE => {
                let a = match op {
                    0xC6 => self.addr_zp(bus),
                    0xD6 => self.addr_zpx(bus),
                    0xCE => self.addr_abs(bus),
                    _ => self.addr_absx(bus, true),
                };
                let v = bus.read(a).wrapping_sub(1);
                bus.tick();
                bus.write(a, v);
                self.set_nz(v);
            }
            0xE8 => {
                bus.tick();
                self.x = self.set_nz(self.x.wrapping_add(1));
            }
            0xCA => {
                bus.tick();
                self.x = self.set_nz(self.x.wrapping_sub(1));
            }
            0xC8 => {
                bus.tick();
                self.y = self.set_nz(self.y.wrapping_add(1));
            }
            0x88 => {
                bus.tick();
                self.y = self.set_nz(self.y.wrapping_sub(1));
            }

            // Shifts & Rotates (Accumulator & Memory)
            0x0A => {
                bus.tick();
                self.set_flag(FLAG_C, (self.a & 0x80) != 0);
                self.a = self.set_nz(self.a << 1);
            }
            0x06 | 0x16 | 0x0E | 0x1E => {
                let a = match op {
                    0x06 => self.addr_zp(bus),
                    0x16 => self.addr_zpx(bus),
                    0x0E => self.addr_abs(bus),
                    _ => self.addr_absx(bus, true),
                };
                let v = bus.read(a);
                bus.tick();
                self.set_flag(FLAG_C, (v & 0x80) != 0);
                let out = self.set_nz(v << 1);
                bus.write(a, out);
            }
            0x4A => {
                bus.tick();
                self.set_flag(FLAG_C, (self.a & 0x01) != 0);
                self.a = self.set_nz(self.a >> 1);
            }
            0x46 | 0x56 | 0x4E | 0x5E => {
                let a = match op {
                    0x46 => self.addr_zp(bus),
                    0x56 => self.addr_zpx(bus),
                    0x4E => self.addr_abs(bus),
                    _ => self.addr_absx(bus, true),
                };
                let v = bus.read(a);
                bus.tick();
                self.set_flag(FLAG_C, (v & 0x01) != 0);
                let out = self.set_nz(v >> 1);
                bus.write(a, out);
            }
            0x2A => {
                bus.tick();
                let c = u8::from(self.flag(FLAG_C));
                self.set_flag(FLAG_C, (self.a & 0x80) != 0);
                self.a = self.set_nz((self.a << 1) | c);
            }
            0x26 | 0x36 | 0x2E | 0x3E => {
                let a = match op {
                    0x26 => self.addr_zp(bus),
                    0x36 => self.addr_zpx(bus),
                    0x2E => self.addr_abs(bus),
                    _ => self.addr_absx(bus, true),
                };
                let v = bus.read(a);
                bus.tick();
                let c = u8::from(self.flag(FLAG_C));
                self.set_flag(FLAG_C, (v & 0x80) != 0);
                let out = self.set_nz((v << 1) | c);
                bus.write(a, out);
            }
            0x6A => {
                bus.tick();
                let c = if self.flag(FLAG_C) { 0x80 } else { 0 };
                self.set_flag(FLAG_C, (self.a & 0x01) != 0);
                self.a = self.set_nz((self.a >> 1) | c);
            }
            0x66 | 0x76 | 0x6E | 0x7E => {
                let a = match op {
                    0x66 => self.addr_zp(bus),
                    0x76 => self.addr_zpx(bus),
                    0x6E => self.addr_abs(bus),
                    _ => self.addr_absx(bus, true),
                };
                let v = bus.read(a);
                bus.tick();
                let c = if self.flag(FLAG_C) { 0x80 } else { 0 };
                self.set_flag(FLAG_C, (v & 0x01) != 0);
                let out = self.set_nz((v >> 1) | c);
                bus.write(a, out);
            }

            // Branches
            0x10 => self.branch(bus, !self.flag(FLAG_N)),
            0x30 => self.branch(bus, self.flag(FLAG_N)),
            0x50 => self.branch(bus, !self.flag(FLAG_V)),
            0x70 => self.branch(bus, self.flag(FLAG_V)),
            0x90 => self.branch(bus, !self.flag(FLAG_C)),
            0xB0 => self.branch(bus, self.flag(FLAG_C)),
            0xD0 => self.branch(bus, !self.flag(FLAG_Z)),
            0xF0 => self.branch(bus, self.flag(FLAG_Z)),

            // Jumps & Subroutines
            0x4C => {
                self.pc = self.fetch16(bus);
            }
            0x6C => {
                let ptr = self.fetch16(bus);
                let lo = u16::from(bus.read(ptr));
                // Authentic 6502 page-wrapping indirect JMP
                let hi_addr = (ptr & 0xFF00) | ((ptr.wrapping_add(1)) & 0x00FF);
                let hi = u16::from(bus.read(hi_addr));
                self.pc = lo | (hi << 8);
            }
            0x20 => {
                let lo = u16::from(self.fetch8(bus));
                bus.tick();
                let ret = self.pc; // points at high byte of JSR operand (ret - 1)
                self.push8(bus, (ret >> 8) as u8);
                self.push8(bus, (ret & 0xFF) as u8);
                let hi = u16::from(self.fetch8(bus));
                self.pc = lo | (hi << 8);
            }
            0x60 => {
                bus.tick();
                bus.tick();
                let lo = u16::from(self.pop8(bus));
                let hi = u16::from(self.pop8(bus));
                bus.tick();
                self.pc = (lo | (hi << 8)).wrapping_add(1);
            }
            0x40 => {
                bus.tick();
                bus.tick();
                let p = self.pop8(bus);
                self.p = (p & !FLAG_B) | FLAG_U;
                let lo = u16::from(self.pop8(bus));
                let hi = u16::from(self.pop8(bus));
                self.pc = lo | (hi << 8);
            }
            0x00 => {
                let _ = self.fetch8(bus);
                let ret = self.pc;
                self.push8(bus, (ret >> 8) as u8);
                self.push8(bus, (ret & 0xFF) as u8);
                self.push8(bus, self.p | FLAG_B | FLAG_U);
                self.p |= FLAG_I;
                let lo = u16::from(bus.read(0x1FFE));
                let hi = u16::from(bus.read(0x1FFF));
                self.pc = lo | (hi << 8);
            }

            // Flags & NOP
            0x18 => {
                bus.tick();
                self.p &= !FLAG_C;
            }
            0x38 => {
                bus.tick();
                self.p |= FLAG_C;
            }
            0x58 => {
                bus.tick();
                self.p &= !FLAG_I;
            }
            0x78 => {
                bus.tick();
                self.p |= FLAG_I;
            }
            0xB8 => {
                bus.tick();
                self.p &= !FLAG_V;
            }
            0xD8 => {
                bus.tick();
                self.p &= !FLAG_D;
            }
            0xF8 => {
                bus.tick();
                self.p |= FLAG_D;
            }
            0xEA => {
                bus.tick();
            }

            other => bail!(
                "6507 encountered unsupported/illegal opcode 0x{other:02X} at PC=0x{:04X}",
                self.pc.wrapping_sub(1)
            ),
        }
        Ok(())
    }
}

/// Complete cycle-accurate Atari 2600 hardware console emulator.
pub struct Console {
    cpu: Cpu6507,
    bus: Bus,
}

impl Console {
    /// Powers on an Atari 2600 console loaded with `rom_bytes`, fetching the initial PC from `$1FFC/$FFFC`.
    pub fn new(rom_bytes: &[u8]) -> Result<Console> {
        let cart = Cartridge::new(rom_bytes)?;
        let mut bus = Bus {
            cart,
            riot: Riot6532::default(),
            tia: TiaChip::default(),
            cycles: 0,
        };
        let cpu = Cpu6507::reset(&mut bus);
        Ok(Console { cpu, bus })
    }

    /// Reads one byte from the 128-byte RIOT Zero-Page RAM (`$80..=$FF`).
    pub fn read_ram_zp(&self, addr: u8) -> u8 {
        self.bus.riot.ram[usize::from(addr & 0x7F)]
    }

    /// Reads one byte from 3E on-cartridge RAM bank `bank` at `offset` (`0..1024`).
    pub fn read_cart_ram(&self, bank: usize, offset: usize) -> u8 {
        self.bus
            .cart
            .ram
            .get(bank)
            .and_then(|b| b.get(offset))
            .copied()
            .unwrap_or(0)
    }

    pub fn cycles(&self) -> u64 {
        self.bus.cycles
    }

    pub fn pc(&self) -> u16 {
        self.cpu.pc
    }

    pub fn sp(&self) -> u8 {
        self.cpu.sp
    }

    /// Injects Player 0 joystick & console switch `control_bits` (from [`atari2600::keys`]) and runs
    /// the 6507 CPU until the TIA completes one full NTSC television frame (`VSYNC` pulse).
    pub fn run_frame(&mut self, control_bits: u16) -> Result<EmulatedFrame> {
        self.bus.riot.set_controls(control_bits);
        self.bus.tia.set_fire(
            (control_bits & keys::FIRE) != 0,
            (control_bits & keys::P2_FIRE) != 0,
        );
        self.bus.tia.completed = None;

        let max_steps = if self.bus.tia.has_synced {
            MAX_CYCLES_PER_FRAME
        } else {
            MAX_BOOT_CYCLES
        };
        for _ in 0..max_steps {
            self.cpu.step(&mut self.bus)?;
            if let Some(frame) = self.bus.tia.completed.take() {
                return Ok(frame);
            }
        }
        bail!(
            "6507 ROM did not emit a TIA VSYNC frame within {max_steps} instructions (PC=0x{:04X})",
            self.cpu.pc
        )
    }
}
