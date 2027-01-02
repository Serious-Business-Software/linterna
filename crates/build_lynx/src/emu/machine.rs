//! Unified Atari Lynx machine combining 65SC02, DRAM/`MAPCTL`, Mikey, Display DMA, Suzy,
//! cartridge reader, clean-room RSA boot HLE, audio registers, and 93C46 EEPROM.

use super::boot::verify_boot_frame;
use super::cpu::{Bus, Cpu};
use super::display::Display;
use super::io::{AudioRegs, Cartridge, Eeprom93C46};
use super::memory::{BusRegion, DirtyPattern, Memory};
use super::mikey::{Mikey, TICKS_PER_LINE_60HZ};
use super::rsa_keys::KEY_BYTES;
use super::suzy::Suzy;

/// Complete Atari Lynx hardware emulator.
pub struct LynxMachine {
    pub cpu: Cpu,
    pub mem: Memory,
    pub mikey: Mikey,
    pub display: Display,
    pub suzy: Suzy,
    pub audio: AudioRegs,
    pub cart: Cartridge,
    pub eeprom: Eeprom93C46,
    pub sysctl1: u8,
    pub iodir: u8,
    pub iodat: u8,
    pub sprgo_without_sleep_faults: u64,
    awaiting_cpusleep: bool,
    irq_depth: u32,
    last_vcount: u8,
}

impl LynxMachine {
    /// Creates a powered-on Lynx with `pattern`-filled DRAM and erased 93C46 EEPROM.
    pub fn new(pattern: DirtyPattern) -> Self {
        Self::with_eeprom(pattern, Eeprom93C46::new_erased())
    }

    /// Creates a powered-on Lynx keeping an existing 93C46 EEPROM across power cycles.
    pub fn with_eeprom(pattern: DirtyPattern, eeprom: Eeprom93C46) -> Self {
        Self {
            cpu: Cpu::new(),
            mem: Memory::new(pattern),
            mikey: Mikey::new(),
            display: Display::new(),
            suzy: Suzy::new(),
            audio: AudioRegs::default(),
            cart: Cartridge::default(),
            eeprom,
            sysctl1: 0,
            iodir: 0,
            iodat: 0,
            sprgo_without_sleep_faults: 0,
            awaiting_cpusleep: false,
            irq_depth: 0,
            last_vcount: 104,
        }
    }

    /// Loads a `.lnx` cartridge, runs clean-room RSA boot-block verification (`m^3 mod N`),
    /// copies the verified loader to `$0200`, advances `cart.offset` past the boot frame,
    /// configures 60 Hz timers, and starts execution at `$0200`.
    pub fn boot_lnx(&mut self, lnx_bytes: &[u8]) -> Result<usize, &'static str> {
        let mut cart = Cartridge::from_lnx(lnx_bytes)?;
        let loader = verify_boot_frame(&cart.bank0)?;
        let blocks = loader.len() / (KEY_BYTES - 1);
        cart.offset = 1 + blocks * KEY_BYTES;
        for (i, &b) in loader.iter().enumerate() {
            self.mem.write_dram(0x0200u16.wrapping_add(i as u16), b);
        }
        self.cart = cart;
        self.mikey.configure_60hz();
        self.last_vcount = self.mikey.vcount();
        self.cpu.pc = 0x0200;
        self.cpu.sp = 0xFD;
        Ok(loader.len())
    }

    /// Advances Mikey timers, Suzy busy counters, Display DMA, and VBlank latching in sub-line
    /// increments so no visible scanline or VBlank latch is ever skipped during long blits.
    /// Suzy only advances sprites while the CPU is sleeping (`CPUSLEEP`).
    fn advance_system(&mut self, mut ticks: u64) {
        const SLICE: u64 = TICKS_PER_LINE_60HZ / 2;
        while ticks > 0 {
            let chunk = ticks.min(SLICE);
            ticks -= chunk;
            let refresh = self.mikey.advance(chunk);
            if refresh > 0 {
                self.mikey.advance_timers(refresh);
                self.cpu.master_ticks += refresh;
                self.suzy.advance_math(refresh);
            }
            self.suzy.advance_math(chunk);
            if self.mikey.cpu_sleeping && self.suzy.sprite_busy_ticks > 0 {
                self.suzy.advance_sprites(chunk);
                if self.suzy.sprite_busy_ticks == 0 {
                    self.mikey.sdone_pending = true;
                    self.mikey.cpu_sleeping = false;
                }
            }
            let vc = self.mikey.vcount();
            if vc != self.last_vcount {
                if self.last_vcount >= 102 && vc < 102 {
                    self.display.latch_vblank_end();
                }
                if let Some(line) = self.mikey.visible_scanline() {
                    let dma = self.display.render_scanline(line, &self.mem);
                    let dma_ref = self.mikey.advance(dma);
                    if dma_ref > 0 {
                        self.mikey.advance_timers(dma_ref);
                    }
                    self.cpu.master_ticks += dma + dma_ref;
                    self.suzy.advance_math(dma + dma_ref);
                }
                self.last_vcount = vc;
            }
        }
    }

    /// Steps one 65SC02 instruction (or advances through a `CPUSLEEP` wait for Suzy/IRQ)
    /// in lockstep with Mikey timers and Display DMA.
    pub fn step(&mut self) -> u64 {
        if self.mikey.cpu_sleeping {
            if self.mikey.irq_active() {
                self.mikey.cpu_sleeping = false;
            } else if self.suzy.sprite_busy_ticks > 0 {
                let stall = self.suzy.sprite_busy_ticks.min(64);
                self.cpu.master_ticks += stall;
                self.advance_system(stall);
                return stall;
            } else {
                let wait = 64u64;
                self.cpu.master_ticks += wait;
                self.advance_system(wait);
                return wait;
            }
        }
        let was_awaiting = self.awaiting_cpusleep;
        let taking_irq = self.mikey.irq_active() && (self.cpu.p & 0x04) == 0;
        let in_irq_before = self.irq_depth > 0 || taking_irq;
        let next_op = if taking_irq {
            0
        } else {
            self.mem.read_dram(self.cpu.pc)
        };
        if taking_irq {
            self.irq_depth += 1;
        }
        let mut sprgo_triggered = false;
        let mut sdoneack_written = false;
        let before = self.cpu.master_ticks;
        let mut bus = MachineBus {
            mem: &mut self.mem,
            mikey: &mut self.mikey,
            display: &mut self.display,
            suzy: &mut self.suzy,
            audio: &mut self.audio,
            cart: &mut self.cart,
            eeprom: &mut self.eeprom,
            sysctl1: &mut self.sysctl1,
            iodir: &mut self.iodir,
            iodat: &mut self.iodat,
            sprgo_triggered: &mut sprgo_triggered,
            sdoneack_written: &mut sdoneack_written,
        };
        self.cpu.irq_pending = bus.mikey.irq_active();
        self.cpu.step(&mut bus);
        if !taking_irq && next_op == 0x40 {
            self.irq_depth = self.irq_depth.saturating_sub(1);
        }
        if was_awaiting && !in_irq_before {
            if !self.mikey.cpu_sleeping && !sdoneack_written {
                self.sprgo_without_sleep_faults += 1;
                self.awaiting_cpusleep = false;
            } else if self.mikey.cpu_sleeping {
                self.awaiting_cpusleep = false;
            }
        }
        if sprgo_triggered {
            self.awaiting_cpusleep = true;
        }
        if self.mikey.cpu_sleeping {
            self.awaiting_cpusleep = false;
        }
        let ticks = self.cpu.master_ticks - before;
        self.advance_system(ticks);
        ticks
    }
}

struct MachineBus<'a> {
    mem: &'a mut Memory,
    mikey: &'a mut Mikey,
    display: &'a mut Display,
    suzy: &'a mut Suzy,
    audio: &'a mut AudioRegs,
    cart: &'a mut Cartridge,
    eeprom: &'a mut Eeprom93C46,
    sysctl1: &'a mut u8,
    iodir: &'a mut u8,
    iodat: &'a mut u8,
    sprgo_triggered: &'a mut bool,
    sdoneack_written: &'a mut bool,
}

impl MachineBus<'_> {
    /// Drives the 93C46 serial EEPROM using the real Lynx homebrew / cc65 `eeprom46.s` wiring:
    /// `CS` = cartridge A7 (`offset & 0x80`), `CLK` = cartridge A1 (`offset & 0x02`),
    /// `DI`/`DO` = `AUDIN` (`IODAT` bit 4, direction controlled by `IODIR` bit 4).
    fn sync_eeprom(&mut self) {
        let cs = (self.cart.offset & 0x80) != 0;
        let clk = (self.cart.offset & 0x02) != 0;
        let di = (*self.iodir & 0x10) != 0 && (*self.iodat & 0x10) != 0;
        self.eeprom.clock(cs, clk, di);
    }
}

impl Bus for MachineBus<'_> {
    fn sequential_enabled(&self) -> bool {
        self.mem.sequential_enabled()
    }

    fn read(&mut self, addr: u16) -> u8 {
        match self.mem.classify_cpu_addr(addr) {
            BusRegion::Dram => self.mem.read_dram(addr),
            BusRegion::MapCtl => self.mem.mapctl(),
            BusRegion::Suzy => match addr {
                0xFCB2 => {
                    let val = self.cart.read_rcart0();
                    self.sync_eeprom();
                    val
                }
                _ => self.suzy.read_reg_bus(addr),
            },
            BusRegion::Mikey => match addr {
                0xFD87 => *self.sysctl1,
                0xFD8A => *self.iodir,
                0xFD8B => {
                    let audin = if (*self.iodir & 0x10) == 0 {
                        u8::from(self.eeprom.data_out) << 4
                    } else {
                        *self.iodat & 0x10
                    };
                    (*self.iodat & !0x10) | audin
                }
                _ => self
                    .display
                    .read_reg(addr)
                    .or_else(|| self.audio.read_reg(addr))
                    .unwrap_or_else(|| self.mikey.read_reg(addr)),
            },
            BusRegion::Rom | BusRegion::Vectors => 0xFF,
        }
    }

    fn write(&mut self, addr: u16, value: u8) {
        let in_vb = self.mikey.in_vblank();
        match self.mem.classify_cpu_addr(addr) {
            BusRegion::Dram => {
                self.display.check_dram_write(addr, in_vb);
                self.mem.write_dram(addr, value);
            }
            BusRegion::MapCtl => self.mem.set_mapctl(value),
            BusRegion::Suzy => {
                if addr == 0xFCB2 {
                    self.cart.write_rcart0();
                    self.sync_eeprom();
                } else if self.suzy.write_reg(addr, value) {
                    let rem_vb = self.mikey.remaining_vblank_ticks();
                    self.suzy
                        .run_sprite_engine_with_vblank(self.mem, self.display, rem_vb);
                    *self.sprgo_triggered = true;
                }
            }
            BusRegion::Mikey => match addr {
                0xFD87 => {
                    *self.sysctl1 = value;
                    self.cart.clock_address(*self.sysctl1, *self.iodat);
                    self.sync_eeprom();
                }
                0xFD8A => *self.iodir = value,
                0xFD8B => *self.iodat = value,
                0xFD90 => {
                    *self.sdoneack_written = true;
                    self.mikey.write_reg(addr, value);
                }
                _ => {
                    if !self.display.write_reg(addr, value, in_vb)
                        && !self.audio.write_reg(addr, value)
                    {
                        self.mikey.write_reg(addr, value);
                    }
                }
            },
            BusRegion::Rom | BusRegion::Vectors => {}
        }
    }
}
