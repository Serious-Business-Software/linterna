//! Zilog Z80A processor core with exact T-state accounting.

mod alu;
mod cb;
mod ed;
mod ix;

pub mod flags {
    pub const C: u8 = 0x01;
    pub const N: u8 = 0x02;
    pub const PV: u8 = 0x04;
    pub const F3: u8 = 0x08;
    pub const H: u8 = 0x10;
    pub const F5: u8 = 0x20;
    pub const Z: u8 = 0x40;
    pub const S: u8 = 0x80;
}

/// Memory and I/O bus attached to the Z80A.
pub trait Bus {
    fn read(&mut self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, val: u8);
    fn io_read(&mut self, port: u8) -> u8;
    fn io_write(&mut self, port: u8, val: u8);
}

/// Zilog Z80A CPU state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Z80 {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub a_alt: u8,
    pub f_alt: u8,
    pub b_alt: u8,
    pub c_alt: u8,
    pub d_alt: u8,
    pub e_alt: u8,
    pub h_alt: u8,
    pub l_alt: u8,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    pub iff1: bool,
    pub iff2: bool,
    pub im: u8,
    pub halted: bool,
    pub ei_delay: bool,
    pub cycles: u64,
}

impl Default for Z80 {
    fn default() -> Self {
        Self::new()
    }
}

impl Z80 {
    pub fn new() -> Self {
        Self {
            a: 0xFF,
            f: 0xFF,
            b: 0,
            c: 0,
            d: 0,
            e: 0,
            h: 0,
            l: 0,
            a_alt: 0xFF,
            f_alt: 0xFF,
            b_alt: 0,
            c_alt: 0,
            d_alt: 0,
            e_alt: 0,
            h_alt: 0,
            l_alt: 0,
            ix: 0xFFFF,
            iy: 0xFFFF,
            sp: 0xFFFF,
            pc: 0x0000,
            i: 0,
            r: 0,
            iff1: false,
            iff2: false,
            im: 0,
            halted: false,
            ei_delay: false,
            cycles: 0,
        }
    }

    pub fn af(&self) -> u16 {
        u16::from_be_bytes([self.a, self.f])
    }
    pub fn set_af(&mut self, v: u16) {
        [self.a, self.f] = v.to_be_bytes();
    }
    pub fn bc(&self) -> u16 {
        u16::from_be_bytes([self.b, self.c])
    }
    pub fn set_bc(&mut self, v: u16) {
        [self.b, self.c] = v.to_be_bytes();
    }
    pub fn de(&self) -> u16 {
        u16::from_be_bytes([self.d, self.e])
    }
    pub fn set_de(&mut self, v: u16) {
        [self.d, self.e] = v.to_be_bytes();
    }
    pub fn hl(&self) -> u16 {
        u16::from_be_bytes([self.h, self.l])
    }
    pub fn set_hl(&mut self, v: u16) {
        [self.h, self.l] = v.to_be_bytes();
    }

    pub(crate) fn fetch8(&mut self, bus: &mut impl Bus) -> u8 {
        let v = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    pub(crate) fn fetch16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = self.fetch8(bus);
        let hi = self.fetch8(bus);
        u16::from_le_bytes([lo, hi])
    }

    pub(crate) fn inc_r(&mut self) {
        self.r = (self.r & 0x80) | (self.r.wrapping_add(1) & 0x7F);
    }

    pub(crate) fn get_r8(&self, idx: u8, bus: &mut impl Bus) -> u8 {
        match idx & 7 {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => bus.read(self.hl()),
            _ => self.a,
        }
    }

    pub(crate) fn set_r8(&mut self, idx: u8, val: u8, bus: &mut impl Bus) {
        match idx & 7 {
            0 => self.b = val,
            1 => self.c = val,
            2 => self.d = val,
            3 => self.e = val,
            4 => self.h = val,
            5 => self.l = val,
            6 => bus.write(self.hl(), val),
            _ => self.a = val,
        }
    }

    pub(crate) fn cond(&self, cc: u8) -> bool {
        match cc & 7 {
            0 => (self.f & flags::Z) == 0,
            1 => (self.f & flags::Z) != 0,
            2 => (self.f & flags::C) == 0,
            3 => (self.f & flags::C) != 0,
            4 => (self.f & flags::PV) == 0,
            5 => (self.f & flags::PV) != 0,
            6 => (self.f & flags::S) == 0,
            _ => (self.f & flags::S) != 0,
        }
    }

    /// Triggers a maskable interrupt if IFF1 is set (IM 1 vector `0x0038`, 13 T-states).
    pub fn irq(&mut self, bus: &mut impl Bus) -> u32 {
        if !self.iff1 {
            return 0;
        }
        self.halted = false;
        self.iff1 = false;
        self.iff2 = false;
        self.inc_r();
        self.push16(bus, self.pc);
        self.pc = match self.im {
            2 => {
                let ptr = u16::from_be_bytes([self.i, 0xFF]);
                u16::from_le_bytes([bus.read(ptr), bus.read(ptr.wrapping_add(1))])
            }
            _ => 0x0038,
        };
        let t = if self.im == 2 { 19 } else { 13 };
        self.cycles += u64::from(t);
        t
    }

    /// Triggers a non-maskable interrupt (vector `0x0066`, 11 T-states).
    pub fn nmi(&mut self, bus: &mut impl Bus) -> u32 {
        self.halted = false;
        // An `EI` just before has already turned interrupts on: only the maskable one waits.
        self.iff2 = self.iff1 || self.ei_delay;
        self.iff1 = false;
        self.ei_delay = false;
        self.inc_r();
        self.push16(bus, self.pc);
        self.pc = 0x0066;
        self.cycles += 11;
        11
    }

    /// Executes one instruction and returns the exact T-states consumed.
    pub fn step(&mut self, bus: &mut impl Bus) -> u32 {
        let prev_ei = self.ei_delay;
        self.ei_delay = false;
        let (t, op) = if self.halted {
            self.inc_r();
            (4, 0x76)
        } else {
            self.inc_r();
            let op = self.fetch8(bus);
            (self.exec_main(op, bus), op)
        };
        if prev_ei && op != 0xF3 && op != 0xFB {
            self.iff1 = true;
            self.iff2 = true;
        }
        self.cycles += u64::from(t);
        t
    }

    fn exec_main(&mut self, op: u8, bus: &mut impl Bus) -> u32 {
        match op {
            0x00 => 4, // NOP
            0x01 | 0x11 | 0x21 | 0x31 => {
                let v = self.fetch16(bus);
                self.set_rp(op >> 4, v);
                10
            }
            0x03 | 0x13 | 0x23 | 0x33 => {
                let v = self.get_rp(op >> 4).wrapping_add(1);
                self.set_rp(op >> 4, v);
                6
            }
            0x0B | 0x1B | 0x2B | 0x3B => {
                let v = self.get_rp(op >> 4).wrapping_sub(1);
                self.set_rp(op >> 4, v);
                6
            }
            0x09 | 0x19 | 0x29 | 0x39 => {
                let rhs = self.get_rp(op >> 4);
                let res = self.add16(self.hl(), rhs);
                self.set_hl(res);
                11
            }
            0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C => {
                let r = (op >> 3) & 7;
                let v = self.get_r8(r, bus);
                let res = self.inc8(v);
                self.set_r8(r, res, bus);
                if r == 6 { 11 } else { 4 }
            }
            0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D => {
                let r = (op >> 3) & 7;
                let v = self.get_r8(r, bus);
                let res = self.dec8(v);
                self.set_r8(r, res, bus);
                if r == 6 { 11 } else { 4 }
            }
            0x07 | 0x0F | 0x17 | 0x1F => self.exec_rot_a(op),
            0x22 => {
                let addr = self.fetch16(bus);
                let [lo, hi] = self.hl().to_le_bytes();
                bus.write(addr, lo);
                bus.write(addr.wrapping_add(1), hi);
                16
            }
            0x2A => {
                let addr = self.fetch16(bus);
                let lo = bus.read(addr);
                let hi = bus.read(addr.wrapping_add(1));
                self.set_hl(u16::from_le_bytes([lo, hi]));
                16
            }
            0x27 => {
                self.daa();
                4
            }
            0x02 => {
                bus.write(self.bc(), self.a);
                7
            }
            0x0A => {
                self.a = bus.read(self.bc());
                7
            }
            0x12 => {
                bus.write(self.de(), self.a);
                7
            }
            0x1A => {
                self.a = bus.read(self.de());
                7
            }
            0x08 => {
                core::mem::swap(&mut self.a, &mut self.a_alt);
                core::mem::swap(&mut self.f, &mut self.f_alt);
                4
            }
            0xD9 => {
                core::mem::swap(&mut self.b, &mut self.b_alt);
                core::mem::swap(&mut self.c, &mut self.c_alt);
                core::mem::swap(&mut self.d, &mut self.d_alt);
                core::mem::swap(&mut self.e, &mut self.e_alt);
                core::mem::swap(&mut self.h, &mut self.h_alt);
                core::mem::swap(&mut self.l, &mut self.l_alt);
                4
            }
            0xEB => {
                let de = self.de();
                let hl = self.hl();
                self.set_de(hl);
                self.set_hl(de);
                4
            }
            0x2F => {
                self.a = !self.a;
                self.f = (self.f & (flags::S | flags::Z | flags::PV | flags::C))
                    | flags::H
                    | flags::N
                    | (self.a & (flags::F3 | flags::F5));
                4
            }
            0x37 => {
                self.f = (self.f & (flags::S | flags::Z | flags::PV))
                    | flags::C
                    | (self.a & (flags::F3 | flags::F5));
                4
            }
            0x3F => {
                let old_c = self.f & flags::C;
                self.f = (self.f & (flags::S | flags::Z | flags::PV))
                    | (if old_c != 0 { flags::H } else { flags::C })
                    | (self.a & (flags::F3 | flags::F5));
                4
            }
            0x32 => {
                let addr = self.fetch16(bus);
                bus.write(addr, self.a);
                13
            }
            0x3A => {
                let addr = self.fetch16(bus);
                self.a = bus.read(addr);
                13
            }
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E => {
                let dst = (op >> 3) & 7;
                let v = self.fetch8(bus);
                self.set_r8(dst, v, bus);
                if dst == 6 { 10 } else { 7 }
            }
            0x40..=0x7F if op != 0x76 => {
                let dst = (op >> 3) & 7;
                let src = op & 7;
                let v = self.get_r8(src, bus);
                self.set_r8(dst, v, bus);
                if dst == 6 || src == 6 { 7 } else { 4 }
            }
            0x80..=0xBF => {
                let src = op & 7;
                let v = self.get_r8(src, bus);
                self.alu8(op >> 3, v);
                if src == 6 { 7 } else { 4 }
            }
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
                let v = self.fetch8(bus);
                self.alu8(op >> 3, v);
                7
            }
            0xC1 | 0xD1 | 0xE1 | 0xF1 => {
                let v = self.pop16(bus);
                self.set_rp2(op >> 4, v);
                10
            }
            0xC5 | 0xD5 | 0xE5 | 0xF5 => {
                let v = self.get_rp2(op >> 4);
                self.push16(bus, v);
                11
            }
            0xE3 => {
                let lo = bus.read(self.sp);
                let hi = bus.read(self.sp.wrapping_add(1));
                let old = self.hl();
                let [olo, ohi] = old.to_le_bytes();
                bus.write(self.sp, olo);
                bus.write(self.sp.wrapping_add(1), ohi);
                self.set_hl(u16::from_le_bytes([lo, hi]));
                19
            }
            0xF9 => {
                self.sp = self.hl();
                6
            }
            0x10 => {
                let rel = self.fetch8(bus) as i8;
                self.b = self.b.wrapping_sub(1);
                if self.b != 0 {
                    self.pc = self.pc.wrapping_add(rel as u16);
                    13
                } else {
                    8
                }
            }
            0x18 => {
                let rel = self.fetch8(bus) as i8;
                self.pc = self.pc.wrapping_add(rel as u16);
                12
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let rel = self.fetch8(bus) as i8;
                if self.cond((op >> 3) & 3) {
                    self.pc = self.pc.wrapping_add(rel as u16);
                    12
                } else {
                    7
                }
            }
            0x76 => {
                self.halted = true;
                4
            }
            0xC0 | 0xC8 | 0xD0 | 0xD8 | 0xE0 | 0xE8 | 0xF0 | 0xF8 => {
                if self.cond(op >> 3) {
                    self.pc = self.pop16(bus);
                    11
                } else {
                    5
                }
            }
            0xC2 | 0xCA | 0xD2 | 0xDA | 0xE2 | 0xEA | 0xF2 | 0xFA => {
                let addr = self.fetch16(bus);
                if self.cond(op >> 3) {
                    self.pc = addr;
                }
                10
            }
            0xC3 => {
                self.pc = self.fetch16(bus);
                10
            }
            0xC4 | 0xCC | 0xD4 | 0xDC | 0xE4 | 0xEC | 0xF4 | 0xFC => {
                let addr = self.fetch16(bus);
                if self.cond(op >> 3) {
                    self.push16(bus, self.pc);
                    self.pc = addr;
                    17
                } else {
                    10
                }
            }
            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                self.push16(bus, self.pc);
                self.pc = u16::from(op & 0x38);
                11
            }
            0xC9 => {
                self.pc = self.pop16(bus);
                10
            }
            0xCB => self.exec_cb(bus),
            0xCD => {
                let addr = self.fetch16(bus);
                self.push16(bus, self.pc);
                self.pc = addr;
                17
            }
            0xD3 => {
                let port = self.fetch8(bus);
                bus.io_write(port, self.a);
                11
            }
            0xDB => {
                let port = self.fetch8(bus);
                self.a = bus.io_read(port);
                11
            }
            0xE9 => {
                self.pc = self.hl();
                4
            }
            0xDD => self.exec_xy(false, bus),
            0xED => self.exec_ed(bus),
            0xFD => self.exec_xy(true, bus),
            0xF3 => {
                self.iff1 = false;
                self.iff2 = false;
                4
            }
            0xFB => {
                self.ei_delay = true;
                4
            }
            _ => 4,
        }
    }
}
