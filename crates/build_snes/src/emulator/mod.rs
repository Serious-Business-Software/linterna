//! Complete in-tree Super NES / Super Famicom hardware verification emulator:
//! WDC 65C816 CPU + 24-bit LoROM / 128 KB WRAM / 8 KB SRAM Bus + General DMA (`$4300`/`$420B`) +
//! S-PPU (`$2100..$213F`) + Auto-Joypad (`$4200`/`$4212`/`$4218`) + SPC700 IPL & S-DSP (`$2140..$2143`).

pub mod apu;
mod clock;
pub mod cpu;
pub mod ppu;

pub use apu::{PlayedVoice, SnesApu};
pub use clock::{LINE_CLOCKS, MASTER_HZ, REFRESH_CLOCKS, Ran};
pub use cpu::{Bus65816, Cpu65816};
pub use ppu::SnesPpu;

use anyhow::{Result, bail};
use clock::Clock;

#[derive(Clone, Copy, Debug, Default)]
struct DmaChannel {
    dmap: u8,
    bbad: u8,
    a1tl: u8,
    a1th: u8,
    a1b: u8,
    dasl: u8,
    dash: u8,
    dasb: u8,
    extras: [u8; 8],
}

/// Bytes written to the memories of the PPU while it shows a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Transfers {
    /// Bytes that arrived.
    pub sent: u64,
    /// Bytes written outside VBlank, which the PPU ignored.
    pub dropped: u64,
}

struct SystemBus {
    clock: Clock,
    /// When the multiplier and divider have their result.
    math_ready: u64,
    /// An NMI that the CPU has still to take.
    nmi: bool,
    pads: [u16; 2],
    transfers: Transfers,
    rom: Vec<u8>,
    wram: Vec<u8>,
    sram: Vec<u8>,
    wmadd: u32,
    nmitimen: u8,
    memsel: u8,
    rdnmi: u8,
    wrmpya: u8,
    wrdiv: u16,
    rddiv: u16,
    rdmpy: u16,
    dma: [DmaChannel; 8],
    ppu: SnesPpu,
    apu: SnesApu,
}

impl SystemBus {
    fn new(rom: Vec<u8>) -> SystemBus {
        SystemBus {
            clock: Clock::new(),
            math_ready: 0,
            nmi: false,
            pads: [0; 2],
            transfers: Transfers::default(),
            rom,
            wram: vec![0u8; 128 * 1024],
            // 14 LoROM Cartridge RAM banks ($70..$7D, $0000..$7FFF each) = 448 KiB battery-backed RAM!
            sram: vec![0u8; 14 * 32 * 1024],
            wmadd: 0,
            nmitimen: 0,
            memsel: 0,
            rdnmi: 0x02,
            wrmpya: 0xFF,
            wrdiv: 0xFFFF,
            rddiv: 0,
            rdmpy: 0,
            dma: [DmaChannel::default(); 8],
            ppu: SnesPpu::new(),
            apu: SnesApu::new(),
        }
    }

    fn read_lorom(&self, bank7: usize, offset: usize) -> u8 {
        if self.rom.is_empty() {
            return 0;
        }
        let idx = (bank7 * 0x8000 + (offset & 0x7FFF)) % self.rom.len();
        self.rom[idx]
    }

    fn read_bbus(&mut self, reg: u8) -> u8 {
        match reg {
            0x00..=0x3F => self.ppu.read_reg(reg),
            0x40..=0x7F => {
                self.apu.run_until(self.clock.now());
                self.apu.cpu_read_port(usize::from(reg & 3))
            }
            0x80 => {
                let v = self.wram[(self.wmadd as usize) & 0x1FFFF];
                self.wmadd = (self.wmadd + 1) & 0x1FFFF;
                v
            }
            _ => 0,
        }
    }

    fn write_bbus(&mut self, reg: u8, val: u8) {
        match reg {
            0x04 | 0x18 | 0x19 | 0x22 if self.ppu.inidisp() & 0x80 == 0 => {
                let arrives = self.clock.in_vblank();
                if arrives {
                    self.transfers.sent += 1;
                } else {
                    self.transfers.dropped += 1;
                }
                self.ppu.write_memory(reg, val, arrives);
            }
            0x00..=0x3F => self.ppu.write_reg(reg, val),
            0x40..=0x7F => {
                self.apu.run_until(self.clock.now());
                self.apu.cpu_write_port(usize::from(reg & 3), val);
            }
            0x80 => {
                self.wram[(self.wmadd as usize) & 0x1FFFF] = val;
                self.wmadd = (self.wmadd + 1) & 0x1FFFF;
            }
            0x81 => self.wmadd = (self.wmadd & 0x1FF00) | u32::from(val),
            0x82 => self.wmadd = (self.wmadd & 0x100FF) | (u32::from(val) << 8),
            0x83 => self.wmadd = (self.wmadd & 0x0FFFF) | (u32::from(val & 1) << 16),
            _ => {}
        }
    }

    fn read_abus_for_dma(&mut self, addr24: u32) -> u8 {
        let bank = ((addr24 >> 16) & 0xFF) as u8;
        let off = (addr24 & 0xFFFF) as u16;
        // DMA A-Bus cannot access B-Bus ($21xx) or DMA/CPU I/O ($42xx-$43xx).
        if (bank <= 0x3F || (0x80..=0xBF).contains(&bank)) && (0x2000..=0x5FFF).contains(&off) {
            return 0;
        }
        self.load(addr24)
    }

    fn write_abus_for_dma(&mut self, addr24: u32, val: u8) {
        let bank = ((addr24 >> 16) & 0xFF) as u8;
        let off = (addr24 & 0xFFFF) as u16;
        if (bank <= 0x3F || (0x80..=0xBF).contains(&bank)) && (0x2000..=0x5FFF).contains(&off) {
            return;
        }
        self.store(addr24, val);
    }

    fn run_general_dma(&mut self, mask: u8) {
        for ch_idx in 0..8 {
            if (mask & (1 << ch_idx)) == 0 {
                continue;
            }
            let dmap = self.dma[ch_idx].dmap;
            let bbad = self.dma[ch_idx].bbad;
            let b_to_a = (dmap & 0x80) != 0;
            let fixed = (dmap & 0x08) != 0;
            let dec = (dmap & 0x10) != 0;
            let mode = dmap & 0x07;

            let mut a_off = u16::from_le_bytes([self.dma[ch_idx].a1tl, self.dma[ch_idx].a1th]);
            let a_bank = self.dma[ch_idx].a1b;
            let raw_count = u16::from_le_bytes([self.dma[ch_idx].dasl, self.dma[ch_idx].dash]);
            let total: u32 = if raw_count == 0 {
                65536
            } else {
                u32::from(raw_count)
            };

            self.clock.tick(8);
            for step in 0..total {
                self.clock.tick(8);
                let reg_delta: u8 = match mode {
                    0 => 0,
                    1 => (step & 1) as u8,
                    2 | 6 => 0,
                    3 | 7 => ((step >> 1) & 1) as u8,
                    4 => (step & 3) as u8,
                    5 => (step & 1) as u8,
                    _ => 0,
                };
                let b_reg = bbad.wrapping_add(reg_delta);
                let a_addr = (u32::from(a_bank) << 16) | u32::from(a_off);
                if b_to_a {
                    let v = self.read_bbus(b_reg);
                    self.write_abus_for_dma(a_addr, v);
                } else {
                    let v = self.read_abus_for_dma(a_addr);
                    self.write_bbus(b_reg, v);
                }
                if !fixed {
                    a_off = if dec {
                        a_off.wrapping_sub(1)
                    } else {
                        a_off.wrapping_add(1)
                    };
                }
            }

            let [al, ah] = a_off.to_le_bytes();
            self.dma[ch_idx].a1tl = al;
            self.dma[ch_idx].a1th = ah;
            self.dma[ch_idx].dasl = 0;
            self.dma[ch_idx].dash = 0;
        }
    }

    /// Master clocks of one access to `addr24`.
    fn access_clocks(&self, addr24: u32) -> u64 {
        let bank = (addr24 >> 16) & 0xFF;
        let fast_rom = if bank >= 0x80 && self.memsel != 0 {
            6
        } else {
            8
        };
        match (bank, addr24 & 0xFFFF) {
            (0x40..=0x7F, _) => 8,
            (0xC0..=0xFF, _) | (_, 0x8000..) => fast_rom,
            (_, 0x4000..=0x41FF) => 12,
            (_, 0x2000..=0x5FFF) => 6,
            _ => 8,
        }
    }

    /// Reads a byte, which takes no time here.
    fn load(&mut self, addr24: u32) -> u8 {
        let bank = ((addr24 >> 16) & 0xFF) as u8;
        let off = (addr24 & 0xFFFF) as u16;
        match bank {
            0x7E => self.wram[usize::from(off)],
            0x7F => self.wram[0x10000 + usize::from(off)],
            0x70..=0x7D if off < 0x8000 => {
                let idx = usize::from(bank - 0x70) * 0x8000 + usize::from(off);
                self.sram[idx]
            }
            0x00..=0x3F | 0x80..=0xBF => match off {
                0x0000..=0x1FFF => self.wram[usize::from(off)],
                0x2100..=0x21FF => self.read_bbus((off & 0xFF) as u8),
                0x4210 => {
                    let v = if self.clock.in_vblank() {
                        self.rdnmi
                    } else {
                        0x02
                    };
                    self.rdnmi &= !0x80;
                    v
                }
                0x4211 => 0,
                0x4212 => {
                    let reading = self.nmitimen & 1 != 0 && self.clock.reading_pads();
                    u8::from(self.clock.in_vblank()) << 7 | u8::from(reading)
                }
                // Read too early, the multiplier and divider give a number that is not the result.
                0x4214..=0x4217 if self.clock.now() < self.math_ready => 0xA5,
                0x4214 => (self.rddiv & 0xFF) as u8,
                0x4215 => (self.rddiv >> 8) as u8,
                0x4216 => (self.rdmpy & 0xFF) as u8,
                0x4217 => (self.rdmpy >> 8) as u8,
                0x4218..=0x421B if self.nmitimen & 1 == 0 || self.clock.reading_pads() => 0,
                0x4218..=0x421B => {
                    let pad = self.pads[usize::from((off - 0x4218) >> 1)];
                    pad.to_le_bytes()[usize::from(off & 1)]
                }
                0x4300..=0x437F => {
                    let ch = usize::from((off >> 4) & 7);
                    match off & 0x0F {
                        0x0 => self.dma[ch].dmap,
                        0x1 => self.dma[ch].bbad,
                        0x2 => self.dma[ch].a1tl,
                        0x3 => self.dma[ch].a1th,
                        0x4 => self.dma[ch].a1b,
                        0x5 => self.dma[ch].dasl,
                        0x6 => self.dma[ch].dash,
                        0x7 => self.dma[ch].dasb,
                        r => self.dma[ch].extras[usize::from(r - 8)],
                    }
                }
                0x8000..=0xFFFF => {
                    self.read_lorom(usize::from(bank & 0x7F), usize::from(off - 0x8000))
                }
                _ => 0,
            },
            _ => {
                // Upper LoROM banks ($40..$6F, $C0..$FF) map $8000..$FFFF (and $0000..$7FFF mirror) to 32 KB bank.
                self.read_lorom(usize::from(bank & 0x7F), usize::from(off & 0x7FFF))
            }
        }
    }

    fn store(&mut self, addr24: u32, val: u8) {
        let bank = ((addr24 >> 16) & 0xFF) as u8;
        let off = (addr24 & 0xFFFF) as u16;
        match bank {
            0x7E => self.wram[usize::from(off)] = val,
            0x7F => self.wram[0x10000 + usize::from(off)] = val,
            0x70..=0x7D if off < 0x8000 => {
                let idx = usize::from(bank - 0x70) * 0x8000 + usize::from(off);
                self.sram[idx] = val;
            }
            0x00..=0x3F | 0x80..=0xBF => match off {
                0x0000..=0x1FFF => self.wram[usize::from(off)] = val,
                0x2100..=0x21FF => self.write_bbus((off & 0xFF) as u8, val),
                0x4200 => {
                    // Turned on in the middle of a VBlank that nobody has acknowledged, the NMI comes at once.
                    let on = val & 0x80 != 0 && self.nmitimen & 0x80 == 0;
                    self.nmi |= on && self.rdnmi & 0x80 != 0 && self.clock.in_vblank();
                    self.nmitimen = val;
                }
                0x4202 => self.wrmpya = val,
                0x4203 => {
                    self.rdmpy = u16::from(self.wrmpya) * u16::from(val);
                    self.math_ready = self.clock.now() + 8 * 6;
                }
                0x4204 => self.wrdiv = (self.wrdiv & 0xFF00) | u16::from(val),
                0x4205 => self.wrdiv = (self.wrdiv & 0x00FF) | (u16::from(val) << 8),
                0x4206 => {
                    self.math_ready = self.clock.now() + 16 * 6;
                    if val == 0 {
                        self.rddiv = 0xFFFF;
                        self.rdmpy = self.wrdiv;
                    } else {
                        self.rddiv = self.wrdiv / u16::from(val);
                        self.rdmpy = self.wrdiv % u16::from(val);
                    }
                }
                0x420B if val != 0 => {
                    self.run_general_dma(val);
                }
                0x420D => self.memsel = val & 1,
                0x4300..=0x437F => {
                    let ch = usize::from((off >> 4) & 7);
                    match off & 0x0F {
                        0x0 => self.dma[ch].dmap = val,
                        0x1 => self.dma[ch].bbad = val,
                        0x2 => self.dma[ch].a1tl = val,
                        0x3 => self.dma[ch].a1th = val,
                        0x4 => self.dma[ch].a1b = val,
                        0x5 => self.dma[ch].dasl = val,
                        0x6 => self.dma[ch].dash = val,
                        0x7 => self.dma[ch].dasb = val,
                        r => self.dma[ch].extras[usize::from(r - 8)] = val,
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

impl Bus65816 for SystemBus {
    fn read8(&mut self, addr24: u32) -> u8 {
        self.clock.tick(self.access_clocks(addr24));
        self.load(addr24)
    }

    fn write8(&mut self, addr24: u32, val: u8) {
        self.clock.tick(self.access_clocks(addr24));
        self.store(addr24, val);
    }

    fn idle(&mut self, cycles: u64) {
        self.clock.tick(cycles * 6);
    }
}

/// Top-level Super NES console verification harness.
pub struct SnesEmulator {
    cpu: Cpu65816,
    bus: SystemBus,
}

impl SnesEmulator {
    /// Powers on a virtual Super NES console with `rom` inserted and resets the 65C816 at `$00:FFFC`.
    pub fn new(rom: Vec<u8>) -> SnesEmulator {
        SnesEmulator::power_on(rom, 0, None)
    }

    /// Like [`SnesEmulator::new`], with every memory of the console holding `fill`, since a real console starts with
    /// anything in them. Cartridge RAM holds `battery` (what [`SnesEmulator::sram`] gave before), or `fill` too.
    pub fn power_on(rom: Vec<u8>, fill: u8, battery: Option<&[u8]>) -> SnesEmulator {
        let mut bus = SystemBus::new(rom);
        bus.wram.fill(fill);
        bus.sram.fill(fill);
        bus.ppu.fill_memory(fill);
        if let Some(battery) = battery {
            bus.sram[..battery.len()].copy_from_slice(battery);
        }
        let mut cpu = Cpu65816::new();
        cpu.reset(&mut bus);
        SnesEmulator { cpu, bus }
    }

    pub fn cpu(&self) -> &Cpu65816 {
        &self.cpu
    }

    pub fn ppu(&self) -> &SnesPpu {
        &self.bus.ppu
    }

    pub fn apu(&self) -> &SnesApu {
        &self.bus.apu
    }

    pub fn wram(&self) -> &[u8] {
        &self.bus.wram
    }

    pub fn sram(&self) -> &[u8] {
        &self.bus.sram
    }

    pub fn render_rgba(&self) -> Vec<u8> {
        self.bus.ppu.render_rgba()
    }

    /// Master clocks since power-on.
    pub fn clocks(&self) -> u64 {
        self.bus.clock.now()
    }

    /// What has been written to the memories of the PPU while it showed a picture, since the last call.
    pub fn take_transfers(&mut self) -> Transfers {
        std::mem::take(&mut self.bus.transfers)
    }

    /// The buttons that both pads hold from now on.
    pub fn set_pads(&mut self, pads: [u16; 2]) {
        self.bus.pads = pads;
    }

    /// Runs one instruction, or waits for VBlank after `WAI`. True when a VBlank started meanwhile.
    pub fn step_cpu(&mut self) -> Result<bool> {
        if self.cpu.stopped {
            bail!(
                "the cartridge stopped itself (PC=${:02X}:{:04X})",
                self.cpu.pbr,
                self.cpu.pc
            );
        }
        if self.cpu.waiting {
            self.bus.clock.skip_to_vblank();
        } else {
            self.cpu.step(&mut self.bus)?;
        }
        let vblank = self.bus.clock.vblank_started();
        if vblank {
            self.bus.rdnmi |= 0x80;
            self.bus.nmi |= self.bus.nmitimen & 0x80 != 0;
            self.bus.ppu.start_vblank();
            self.bus.apu.run_until(self.bus.clock.now());
        }
        if std::mem::take(&mut self.bus.nmi) {
            self.cpu.trigger_nmi(&mut self.bus);
        }
        Ok(vblank)
    }

    /// Runs until the main loop waits for a VBlank (`WAI`), for at most `limit` refreshes of the picture.
    fn run_to_wait(&mut self, limit: u64) -> Result<Ran> {
        let start = self.clocks();
        let mut refreshes = 0;
        loop {
            refreshes += u64::from(self.step_cpu()?);
            if self.cpu.waiting {
                let clocks = self.clocks() - start;
                return Ok(Ran { clocks, refreshes });
            }
            if refreshes > limit {
                bail!(
                    "not done after {limit} refreshes of the picture (PC=${:02X}:{:04X}, S=${:04X}, X=${:04X})",
                    self.cpu.pbr,
                    self.cpu.pc,
                    self.cpu.s,
                    self.cpu.x
                );
            }
        }
    }

    /// Runs from power-on until the main loop waits for its first VBlank.
    pub fn boot(&mut self) -> Result<Ran> {
        self.run_to_wait(40 * 60)
    }

    /// Holds the buttons `pad1` and `pad2` and runs the game until it waits for VBlank again: one step of the game,
    /// however many refreshes of the picture that takes.
    pub fn step_frame(&mut self, pad1: u16, pad2: u16) -> Result<Ran> {
        self.bus.pads = [pad1, pad2];
        self.run_to_wait(1_000)
    }
}
