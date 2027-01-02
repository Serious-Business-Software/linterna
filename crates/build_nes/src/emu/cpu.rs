//! Ricoh 2A03 (NMOS 6502 without BCD) CPU state and instruction stepper.

use super::bus::Bus;

/// Processor status (`P`) flag bit masks.
pub mod flags {
    pub const CARRY: u8 = 0x01;
    pub const ZERO: u8 = 0x02;
    pub const INTERRUPT: u8 = 0x04;
    pub const DECIMAL: u8 = 0x08;
    pub const BREAK: u8 = 0x10;
    pub const UNUSED: u8 = 0x20;
    pub const OVERFLOW: u8 = 0x40;
    pub const NEGATIVE: u8 = 0x80;
}

/// Snapshot of architectural 2A03 register state for reference tests and debugging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuState {
    pub pc: u16,
    pub sp: u8,
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub p: u8,
}

/// Ricoh 2A03 CPU registers and cycle counter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub p: u8,
    pub cycles: u64,
    pub jammed: bool,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            a: 0,
            x: 0,
            y: 0,
            sp: 0x00,
            pc: 0,
            p: flags::UNUSED | flags::INTERRUPT,
            cycles: 0,
            jammed: false,
        }
    }

    /// Returns the architectural register snapshot.
    pub fn state(&self) -> CpuState {
        CpuState {
            pc: self.pc,
            sp: self.sp,
            a: self.a,
            x: self.x,
            y: self.y,
            p: self.p,
        }
    }

    /// Loads architectural registers directly (used by per-instruction reference tests).
    pub fn load_state(&mut self, s: CpuState) {
        self.pc = s.pc;
        self.sp = s.sp;
        self.a = s.a;
        self.x = s.x;
        self.y = s.y;
        self.p = s.p;
        self.jammed = false;
    }

    /// Executes the hardware RESET sequence: decrements `SP` by 3 (`0x00 -> 0xFD` on power-on),
    /// sets `I` and `U` while preserving other status flags, and loads `PC` from `$FFFC/$FFFD` (7 cycles).
    pub fn reset(&mut self, bus: &mut impl Bus) {
        self.sp = self.sp.wrapping_sub(3);
        self.p |= flags::UNUSED | flags::INTERRUPT;
        self.pc = self.read16(bus, 0xFFFC);
        self.cycles = self.cycles.wrapping_add(7);
        self.jammed = false;
    }

    pub fn flag(&self, mask: u8) -> bool {
        (self.p & mask) != 0
    }

    pub fn set_flag(&mut self, mask: u8, cond: bool) {
        if cond {
            self.p |= mask;
        } else {
            self.p &= !mask;
        }
    }

    pub fn set_zn(&mut self, val: u8) {
        self.set_flag(flags::ZERO, val == 0);
        self.set_flag(flags::NEGATIVE, (val & 0x80) != 0);
    }

    pub fn fetch(&mut self, bus: &mut impl Bus) -> u8 {
        let v = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    pub fn fetch16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = u16::from(self.fetch(bus));
        let hi = u16::from(self.fetch(bus));
        lo | (hi << 8)
    }

    pub fn read16(&self, bus: &mut impl Bus, addr: u16) -> u16 {
        let lo = u16::from(bus.read(addr));
        let hi = u16::from(bus.read(addr.wrapping_add(1)));
        lo | (hi << 8)
    }

    pub fn push(&mut self, bus: &mut impl Bus, val: u8) {
        bus.write(0x0100 | u16::from(self.sp), val);
        self.sp = self.sp.wrapping_sub(1);
    }

    pub fn pull(&mut self, bus: &mut impl Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        bus.read(0x0100 | u16::from(self.sp))
    }

    pub fn push16(&mut self, bus: &mut impl Bus, val: u16) {
        self.push(bus, (val >> 8) as u8);
        self.push(bus, val as u8);
    }

    pub fn pull16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = u16::from(self.pull(bus));
        let hi = u16::from(self.pull(bus));
        lo | (hi << 8)
    }

    /// Executes a non-maskable interrupt via `$FFFA/$FFFB` (7 cycles).
    pub fn nmi(&mut self, bus: &mut impl Bus) -> u8 {
        super::ops_ctrl::service_interrupt(self, bus, 0xFFFA)
    }

    /// Executes a maskable interrupt via `$FFFE/$FFFF` (7 cycles) if `flags::INTERRUPT` is clear.
    pub fn irq(&mut self, bus: &mut impl Bus) -> u8 {
        if self.flag(flags::INTERRUPT) {
            return 0;
        }
        super::ops_ctrl::service_interrupt(self, bus, 0xFFFE)
    }

    /// Executes one instruction and returns its cycle count.
    pub fn step(&mut self, bus: &mut impl Bus) -> u8 {
        if self.jammed {
            return 0;
        }
        let op = self.fetch(bus);
        let used = if op == 0xEA {
            2
        } else if let Some(c) = super::ops_data::exec(self, bus, op) {
            c
        } else if let Some(c) = super::ops_alu::exec(self, bus, op) {
            c
        } else if let Some(c) = super::ops_ctrl::exec(self, bus, op) {
            c
        } else {
            self.jammed = true;
            0
        };
        self.cycles = self.cycles.wrapping_add(u64::from(used));
        used
    }
}
