//! Z80A CB-prefixed rotate, shift, BIT, RES, and SET instructions.

use super::alu::sz53p;
use super::{Bus, Z80, flags};

impl Z80 {
    pub(crate) fn cb_shift(&mut self, kind: u8, val: u8) -> u8 {
        let old_c = self.f & flags::C;
        let (res, c) = match kind & 7 {
            0 => (val.rotate_left(1), val >> 7),       // RLC
            1 => (val.rotate_right(1), val & 1),       // RRC
            2 => ((val << 1) | old_c, val >> 7),       // RL
            3 => ((val >> 1) | (old_c << 7), val & 1), // RR
            4 => (val << 1, val >> 7),                 // SLA
            5 => ((val >> 1) | (val & 0x80), val & 1), // SRA
            6 => ((val << 1) | 1, val >> 7),           // SLL (undocumented)
            _ => (val >> 1, val & 1),                  // SRL
        };
        self.f = sz53p(res) | c;
        res
    }

    pub(crate) fn cb_bit(&mut self, bit: u8, val: u8) {
        let masked = val & (1 << bit);
        let z_pv = u8::from(masked == 0) * (flags::Z | flags::PV);
        let s = masked & flags::S;
        self.f = (self.f & flags::C) | flags::H | z_pv | s | (val & (flags::F5 | flags::F3));
    }

    pub(crate) fn exec_cb(&mut self, bus: &mut impl Bus) -> u32 {
        self.inc_r();
        let op = self.fetch8(bus);
        let reg = op & 7;
        let bit = (op >> 3) & 7;
        let val = self.get_r8(reg, bus);
        match op >> 6 {
            0 => {
                let res = self.cb_shift(bit, val);
                self.set_r8(reg, res, bus);
                if reg == 6 { 15 } else { 8 }
            }
            1 => {
                self.cb_bit(bit, val);
                if reg == 6 { 12 } else { 8 }
            }
            2 => {
                self.set_r8(reg, val & !(1 << bit), bus);
                if reg == 6 { 15 } else { 8 }
            }
            _ => {
                self.set_r8(reg, val | (1 << bit), bus);
                if reg == 6 { 15 } else { 8 }
            }
        }
    }
}
