//! Z80A DD/FD (IX/IY) indexed instructions and DDCB/FDCB indexed bit/shift ops.

use super::{Bus, Z80};

impl Z80 {
    fn get_xy(&self, is_iy: bool) -> u16 {
        if is_iy { self.iy } else { self.ix }
    }

    fn set_xy(&mut self, is_iy: bool, v: u16) {
        if is_iy {
            self.iy = v;
        } else {
            self.ix = v;
        }
    }

    fn xy_ea(&mut self, is_iy: bool, bus: &mut impl Bus) -> u16 {
        let d = self.fetch8(bus) as i8 as i16 as u16;
        self.get_xy(is_iy).wrapping_add(d)
    }

    fn get_r8_xy(&self, idx: u8, is_iy: bool) -> u8 {
        let xy = self.get_xy(is_iy);
        match idx & 7 {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => (xy >> 8) as u8,
            5 => xy as u8,
            _ => self.a,
        }
    }

    fn set_r8_xy(&mut self, idx: u8, is_iy: bool, val: u8) {
        let mut xy = self.get_xy(is_iy);
        match idx & 7 {
            0 => self.b = val,
            1 => self.c = val,
            2 => self.d = val,
            3 => self.e = val,
            4 => {
                xy = (xy & 0x00FF) | (u16::from(val) << 8);
                self.set_xy(is_iy, xy);
            }
            5 => {
                xy = (xy & 0xFF00) | u16::from(val);
                self.set_xy(is_iy, xy);
            }
            _ => self.a = val,
        }
    }

    pub(crate) fn exec_xy(&mut self, is_iy: bool, bus: &mut impl Bus) -> u32 {
        self.inc_r();
        let op = self.fetch8(bus);
        match op {
            0x09 | 0x19 | 0x29 | 0x39 => {
                let rhs = match (op >> 4) & 3 {
                    2 => self.get_xy(is_iy),
                    idx => self.get_rp(idx),
                };
                let lhs = self.get_xy(is_iy);
                let res = self.add16(lhs, rhs);
                self.set_xy(is_iy, res);
                15
            }
            0x21 => {
                let v = self.fetch16(bus);
                self.set_xy(is_iy, v);
                14
            }
            0x22 => {
                let addr = self.fetch16(bus);
                let [lo, hi] = self.get_xy(is_iy).to_le_bytes();
                bus.write(addr, lo);
                bus.write(addr.wrapping_add(1), hi);
                20
            }
            0x23 => {
                let v = self.get_xy(is_iy).wrapping_add(1);
                self.set_xy(is_iy, v);
                10
            }
            0x2A => {
                let addr = self.fetch16(bus);
                let v = u16::from_le_bytes([bus.read(addr), bus.read(addr.wrapping_add(1))]);
                self.set_xy(is_iy, v);
                20
            }
            0x2B => {
                let v = self.get_xy(is_iy).wrapping_sub(1);
                self.set_xy(is_iy, v);
                10
            }
            0x24 | 0x2C => {
                let r = (op >> 3) & 7;
                let v = self.get_r8_xy(r, is_iy);
                let res = self.inc8(v);
                self.set_r8_xy(r, is_iy, res);
                8
            }
            0x25 | 0x2D => {
                let r = (op >> 3) & 7;
                let v = self.get_r8_xy(r, is_iy);
                let res = self.dec8(v);
                self.set_r8_xy(r, is_iy, res);
                8
            }
            0x26 | 0x2E => {
                let r = (op >> 3) & 7;
                let v = self.fetch8(bus);
                self.set_r8_xy(r, is_iy, v);
                11
            }
            0x34 => {
                let ea = self.xy_ea(is_iy, bus);
                let res = self.inc8(bus.read(ea));
                bus.write(ea, res);
                23
            }
            0x35 => {
                let ea = self.xy_ea(is_iy, bus);
                let res = self.dec8(bus.read(ea));
                bus.write(ea, res);
                23
            }
            0x36 => {
                let ea = self.xy_ea(is_iy, bus);
                let v = self.fetch8(bus);
                bus.write(ea, v);
                19
            }
            0x40..=0x7F if op != 0x76 => {
                let dst = (op >> 3) & 7;
                let src = op & 7;
                if dst == 6 {
                    let ea = self.xy_ea(is_iy, bus);
                    let v = self.get_r8(src, bus);
                    bus.write(ea, v);
                    19
                } else if src == 6 {
                    let ea = self.xy_ea(is_iy, bus);
                    let v = bus.read(ea);
                    self.set_r8(dst, v, bus);
                    19
                } else {
                    let v = self.get_r8_xy(src, is_iy);
                    self.set_r8_xy(dst, is_iy, v);
                    8
                }
            }
            0x80..=0xBF => {
                let src = op & 7;
                if src == 6 {
                    let ea = self.xy_ea(is_iy, bus);
                    let v = bus.read(ea);
                    self.alu8(op >> 3, v);
                    19
                } else {
                    let v = self.get_r8_xy(src, is_iy);
                    self.alu8(op >> 3, v);
                    8
                }
            }
            0xCB => self.exec_xy_cb(is_iy, bus),
            0xE1 => {
                let v = self.pop16(bus);
                self.set_xy(is_iy, v);
                14
            }
            0xE3 => {
                let lo = bus.read(self.sp);
                let hi = bus.read(self.sp.wrapping_add(1));
                let [olo, ohi] = self.get_xy(is_iy).to_le_bytes();
                bus.write(self.sp, olo);
                bus.write(self.sp.wrapping_add(1), ohi);
                self.set_xy(is_iy, u16::from_le_bytes([lo, hi]));
                23
            }
            0xE5 => {
                let v = self.get_xy(is_iy);
                self.push16(bus, v);
                15
            }
            0xE9 => {
                self.pc = self.get_xy(is_iy);
                8
            }
            0xF9 => {
                self.sp = self.get_xy(is_iy);
                10
            }
            other => 4 + self.exec_main(other, bus),
        }
    }

    fn exec_xy_cb(&mut self, is_iy: bool, bus: &mut impl Bus) -> u32 {
        let ea = self.xy_ea(is_iy, bus);
        let op = self.fetch8(bus);
        let bit = (op >> 3) & 7;
        let reg = op & 7;
        let val = bus.read(ea);
        match op >> 6 {
            0 => {
                let res = self.cb_shift(bit, val);
                bus.write(ea, res);
                if reg != 6 {
                    self.set_r8(reg, res, bus);
                }
                23
            }
            1 => {
                self.cb_bit(bit, val);
                20
            }
            2 => {
                let res = val & !(1 << bit);
                bus.write(ea, res);
                if reg != 6 {
                    self.set_r8(reg, res, bus);
                }
                23
            }
            _ => {
                let res = val | (1 << bit);
                bus.write(ea, res);
                if reg != 6 {
                    self.set_r8(reg, res, bus);
                }
                23
            }
        }
    }
}
