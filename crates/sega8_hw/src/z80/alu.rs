//! Z80A 8-bit ALU, accumulator rotates, DAA, and 16-bit load/ALU/stack operations.

use super::{Bus, Z80, flags};

pub(crate) fn sz53(v: u8) -> u8 {
    (v & (flags::S | flags::F5 | flags::F3)) | (u8::from(v == 0) * flags::Z)
}

pub(crate) fn sz53p(v: u8) -> u8 {
    sz53(v) | (u8::from(v.count_ones().is_multiple_of(2)) * flags::PV)
}

impl Z80 {
    pub(crate) fn get_rp(&self, idx: u8) -> u16 {
        match idx & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.hl(),
            _ => self.sp,
        }
    }

    pub(crate) fn set_rp(&mut self, idx: u8, v: u16) {
        match idx & 3 {
            0 => self.set_bc(v),
            1 => self.set_de(v),
            2 => self.set_hl(v),
            _ => self.sp = v,
        }
    }

    pub(crate) fn get_rp2(&self, idx: u8) -> u16 {
        if (idx & 3) == 3 {
            self.af()
        } else {
            self.get_rp(idx)
        }
    }

    pub(crate) fn set_rp2(&mut self, idx: u8, v: u16) {
        if (idx & 3) == 3 {
            self.set_af(v);
        } else {
            self.set_rp(idx, v);
        }
    }

    pub(crate) fn push16(&mut self, bus: &mut impl Bus, v: u16) {
        let [lo, hi] = v.to_le_bytes();
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, hi);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, lo);
    }

    pub(crate) fn pop16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let hi = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        u16::from_le_bytes([lo, hi])
    }

    pub(crate) fn alu8(&mut self, op: u8, val: u8) {
        match op & 7 {
            0 => self.add8(val, 0),
            1 => self.add8(val, self.f & flags::C),
            2 => self.sub8(val, 0, true),
            3 => self.sub8(val, self.f & flags::C, true),
            4 => {
                self.a &= val;
                self.f = sz53p(self.a) | flags::H;
            }
            5 => {
                self.a ^= val;
                self.f = sz53p(self.a);
            }
            6 => {
                self.a |= val;
                self.f = sz53p(self.a);
            }
            _ => self.sub8(val, 0, false),
        }
    }

    fn add8(&mut self, val: u8, carry: u8) {
        let a = self.a;
        let sum = u16::from(a) + u16::from(val) + u16::from(carry);
        let r = sum as u8;
        let h = u8::from(((a & 0x0F) + (val & 0x0F) + carry) > 0x0F) * flags::H;
        let pv = u8::from((!(a ^ val) & (a ^ r) & 0x80) != 0) * flags::PV;
        let c = u8::from(sum > 0xFF) * flags::C;
        self.a = r;
        self.f = sz53(r) | h | pv | c;
    }

    fn sub8(&mut self, val: u8, carry: u8, store: bool) {
        let a = self.a;
        let diff = u16::from(a)
            .wrapping_sub(u16::from(val))
            .wrapping_sub(u16::from(carry));
        let r = diff as u8;
        let xy = if store { r } else { val } & (flags::F5 | flags::F3);
        let sz = (r & flags::S) | (u8::from(r == 0) * flags::Z);
        let h = u8::from((a & 0x0F) < ((val & 0x0F) + carry)) * flags::H;
        let pv = u8::from(((a ^ val) & (a ^ r) & 0x80) != 0) * flags::PV;
        let c = u8::from(diff > 0xFF) * flags::C;
        if store {
            self.a = r;
        }
        self.f = sz | xy | flags::N | h | pv | c;
    }

    pub(crate) fn inc8(&mut self, val: u8) -> u8 {
        let r = val.wrapping_add(1);
        let h = u8::from((val & 0x0F) == 0x0F) * flags::H;
        let pv = u8::from(val == 0x7F) * flags::PV;
        self.f = (self.f & flags::C) | sz53(r) | h | pv;
        r
    }

    pub(crate) fn dec8(&mut self, val: u8) -> u8 {
        let r = val.wrapping_sub(1);
        let h = u8::from((val & 0x0F) == 0x00) * flags::H;
        let pv = u8::from(val == 0x80) * flags::PV;
        self.f = (self.f & flags::C) | sz53(r) | flags::N | h | pv;
        r
    }

    pub(crate) fn add16(&mut self, lhs: u16, rhs: u16) -> u16 {
        let sum = u32::from(lhs) + u32::from(rhs);
        let r = sum as u16;
        let h = u8::from(((lhs & 0x0FFF) + (rhs & 0x0FFF)) > 0x0FFF) * flags::H;
        let c = u8::from(sum > 0xFFFF) * flags::C;
        self.f = (self.f & (flags::S | flags::Z | flags::PV))
            | (((r >> 8) as u8) & (flags::F5 | flags::F3))
            | h
            | c;
        r
    }

    pub(crate) fn daa(&mut self) {
        let mut corr = if (self.f & flags::H) != 0 || (self.a & 0x0F) > 9 {
            0x06
        } else {
            0
        };
        let carry = (self.f & flags::C) != 0 || self.a > 0x99;
        if carry {
            corr |= 0x60;
        }
        let old = self.a;
        self.a = if (self.f & flags::N) != 0 {
            old.wrapping_sub(corr)
        } else {
            old.wrapping_add(corr)
        };
        let h = if ((old ^ self.a) & 0x10) != 0 {
            flags::H
        } else {
            0
        };
        let c = if carry { flags::C } else { 0 };
        self.f = sz53p(self.a) | (self.f & flags::N) | h | c;
    }

    pub(crate) fn exec_rot_a(&mut self, op: u8) -> u32 {
        let old_c = self.f & flags::C;
        let new_c = match op {
            0x07 => {
                let c = self.a >> 7;
                self.a = self.a.rotate_left(1);
                c
            }
            0x0F => {
                let c = self.a & 1;
                self.a = self.a.rotate_right(1);
                c
            }
            0x17 => {
                let c = self.a >> 7;
                self.a = (self.a << 1) | old_c;
                c
            }
            _ => {
                let c = self.a & 1;
                self.a = (self.a >> 1) | (old_c << 7);
                c
            }
        };
        self.f = (self.f & (flags::S | flags::Z | flags::PV))
            | (self.a & (flags::F5 | flags::F3))
            | new_c;
        4
    }
}
