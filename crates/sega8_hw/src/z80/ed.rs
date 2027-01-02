//! Z80A ED-prefixed block transfer, I/O, NEG, 16-bit ADC/SBC, and interrupt-mode instructions.

use super::alu::{sz53, sz53p};
use super::{Bus, Z80, flags};

impl Z80 {
    pub(crate) fn exec_ed(&mut self, bus: &mut impl Bus) -> u32 {
        self.inc_r();
        let op = self.fetch8(bus);
        match op {
            0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 | 0x70 | 0x78 => {
                let r = (op >> 3) & 7;
                let v = bus.io_read(self.c);
                if r != 6 {
                    self.set_r8(r, v, bus);
                }
                self.f = (self.f & flags::C) | sz53p(v);
                12
            }
            0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x71 | 0x79 => {
                let r = (op >> 3) & 7;
                let v = if r == 6 { 0 } else { self.get_r8(r, bus) };
                bus.io_write(self.c, v);
                12
            }
            0x42 | 0x52 | 0x62 | 0x72 => {
                let rhs = self.get_rp(op >> 4);
                self.sbc_hl(rhs);
                15
            }
            0x4A | 0x5A | 0x6A | 0x7A => {
                let rhs = self.get_rp(op >> 4);
                self.adc_hl(rhs);
                15
            }
            0x43 | 0x53 | 0x63 | 0x73 => {
                let addr = self.fetch16(bus);
                let [lo, hi] = self.get_rp(op >> 4).to_le_bytes();
                bus.write(addr, lo);
                bus.write(addr.wrapping_add(1), hi);
                20
            }
            0x4B | 0x5B | 0x6B | 0x7B => {
                let addr = self.fetch16(bus);
                let v = u16::from_le_bytes([bus.read(addr), bus.read(addr.wrapping_add(1))]);
                self.set_rp(op >> 4, v);
                20
            }
            0x44 | 0x4C | 0x54 | 0x5C | 0x64 | 0x6C | 0x74 | 0x7C => {
                let old = self.a;
                self.a = 0;
                self.alu8(2, old);
                8
            }
            0x45 | 0x4D | 0x55 | 0x5D | 0x65 | 0x6D | 0x75 | 0x7D => {
                self.iff1 = self.iff2;
                self.pc = self.pop16(bus);
                14
            }
            0x46 | 0x4E | 0x66 | 0x6E => {
                self.im = 0;
                8
            }
            0x56 | 0x76 => {
                self.im = 1;
                8
            }
            0x5E | 0x7E => {
                self.im = 2;
                8
            }
            0x47 => {
                self.i = self.a;
                9
            }
            0x4F => {
                self.r = self.a;
                9
            }
            0x57 => {
                self.a = self.i;
                self.f = (self.f & flags::C) | sz53(self.a) | (u8::from(self.iff2) * flags::PV);
                9
            }
            0x5F => {
                self.a = self.r;
                self.f = (self.f & flags::C) | sz53(self.a) | (u8::from(self.iff2) * flags::PV);
                9
            }
            0x67 => {
                let m = bus.read(self.hl());
                bus.write(self.hl(), (m >> 4) | (self.a << 4));
                self.a = (self.a & 0xF0) | (m & 0x0F);
                self.f = (self.f & flags::C) | sz53p(self.a);
                18
            }
            0x6F => {
                let m = bus.read(self.hl());
                bus.write(self.hl(), (m << 4) | (self.a & 0x0F));
                self.a = (self.a & 0xF0) | (m >> 4);
                self.f = (self.f & flags::C) | sz53p(self.a);
                18
            }
            0xA0 | 0xA8 | 0xB0 | 0xB8 => self.block_ld(bus, (op & 8) == 0, (op & 0x10) != 0),
            0xA1 | 0xA9 | 0xB1 | 0xB9 => self.block_cp(bus, (op & 8) == 0, (op & 0x10) != 0),
            0xA2 | 0xAA | 0xB2 | 0xBA => self.block_in(bus, (op & 8) == 0, (op & 0x10) != 0),
            0xA3 | 0xAB | 0xB3 | 0xBB => self.block_out(bus, (op & 8) == 0, (op & 0x10) != 0),
            _ => 8,
        }
    }

    fn adc_hl(&mut self, rhs: u16) {
        let lhs = self.hl();
        let c_in = u32::from(self.f & flags::C);
        let sum = u32::from(lhs) + u32::from(rhs) + c_in;
        let r = sum as u16;
        let h = u8::from(((lhs & 0x0FFF) + (rhs & 0x0FFF) + c_in as u16) > 0x0FFF) * flags::H;
        let pv = u8::from((!(lhs ^ rhs) & (lhs ^ r) & 0x8000) != 0) * flags::PV;
        let c = u8::from(sum > 0xFFFF) * flags::C;
        let z = u8::from(r == 0) * flags::Z;
        let s = ((r >> 8) as u8) & (flags::S | flags::F5 | flags::F3);
        self.set_hl(r);
        self.f = s | z | h | pv | c;
    }

    fn sbc_hl(&mut self, rhs: u16) {
        let lhs = self.hl();
        let c_in = u32::from(self.f & flags::C);
        let diff = u32::from(lhs)
            .wrapping_sub(u32::from(rhs))
            .wrapping_sub(c_in);
        let r = diff as u16;
        let h = u8::from((lhs & 0x0FFF) < ((rhs & 0x0FFF) + c_in as u16)) * flags::H;
        let pv = u8::from(((lhs ^ rhs) & (lhs ^ r) & 0x8000) != 0) * flags::PV;
        let c = u8::from(diff > 0xFFFF) * flags::C;
        let z = u8::from(r == 0) * flags::Z;
        let s = ((r >> 8) as u8) & (flags::S | flags::F5 | flags::F3);
        self.set_hl(r);
        self.f = s | z | flags::N | h | pv | c;
    }

    fn block_ld(&mut self, bus: &mut impl Bus, inc: bool, repeat: bool) -> u32 {
        let v = bus.read(self.hl());
        bus.write(self.de(), v);
        let delta = if inc { 1u16 } else { 0xFFFF };
        self.set_hl(self.hl().wrapping_add(delta));
        self.set_de(self.de().wrapping_add(delta));
        let bc = self.bc().wrapping_sub(1);
        self.set_bc(bc);
        let n = v.wrapping_add(self.a);
        self.f = (self.f & (flags::S | flags::Z | flags::C))
            | (n & flags::F3)
            | ((n & 0x02) << 4)
            | (u8::from(bc != 0) * flags::PV);
        if repeat && bc != 0 {
            self.pc = self.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_cp(&mut self, bus: &mut impl Bus, inc: bool, repeat: bool) -> u32 {
        let v = bus.read(self.hl());
        let r = self.a.wrapping_sub(v);
        let h = u8::from((self.a & 0x0F) < (v & 0x0F)) * flags::H;
        let delta = if inc { 1u16 } else { 0xFFFF };
        self.set_hl(self.hl().wrapping_add(delta));
        let bc = self.bc().wrapping_sub(1);
        self.set_bc(bc);
        let n = r.wrapping_sub(u8::from(h != 0));
        self.f = (self.f & flags::C)
            | (r & flags::S)
            | (u8::from(r == 0) * flags::Z)
            | h
            | flags::N
            | (n & flags::F3)
            | ((n & 0x02) << 4)
            | (u8::from(bc != 0) * flags::PV);
        if repeat && bc != 0 && r != 0 {
            self.pc = self.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_in(&mut self, bus: &mut impl Bus, inc: bool, repeat: bool) -> u32 {
        let v = bus.io_read(self.c);
        bus.write(self.hl(), v);
        let delta = if inc { 1u16 } else { 0xFFFF };
        self.set_hl(self.hl().wrapping_add(delta));
        self.b = self.b.wrapping_sub(1);
        self.f = (self.f & flags::C) | sz53(self.b) | flags::N;
        if repeat && self.b != 0 {
            self.pc = self.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_out(&mut self, bus: &mut impl Bus, inc: bool, repeat: bool) -> u32 {
        let v = bus.read(self.hl());
        self.b = self.b.wrapping_sub(1);
        bus.io_write(self.c, v);
        let delta = if inc { 1u16 } else { 0xFFFF };
        self.set_hl(self.hl().wrapping_add(delta));
        self.f = (self.f & flags::C) | sz53(self.b) | flags::N;
        if repeat && self.b != 0 {
            self.pc = self.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }
}
