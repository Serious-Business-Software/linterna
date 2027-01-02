//! GTE/CMD 65SC02 ALU, logic, shift, compare, inc/dec, BCD, and CMOS `TRB`/`TSB`/`BIT`/`INA`/`DEA`.

use super::cpu::{AddrMode, Bus, Cpu, FLAG_C, FLAG_D, FLAG_N, FLAG_V, FLAG_Z, group1_mode};

impl Cpu {
    pub(super) fn exec_alu(&mut self, bus: &mut impl Bus, op: u8) -> bool {
        use AddrMode::*;
        // Group 1 ALU (ORA, AND, EOR, ADC, CMP, SBC) + CMOS (zp) variants.
        if ((op & 0x03) == 0x01 && (op & 0xE0) != 0x80 && (op & 0xE0) != 0xA0)
            || matches!(op, 0x12 | 0x32 | 0x52 | 0x72 | 0xD2 | 0xF2)
        {
            let m = if (op & 0x0F) == 0x02 {
                IndZp
            } else {
                group1_mode(op)
            };
            let v = self.read_mode(bus, m);
            match op >> 5 {
                0 => self.a = self.set_zn(self.a | v),
                1 => self.a = self.set_zn(self.a & v),
                2 => self.a = self.set_zn(self.a ^ v),
                3 => self.adc(v),
                6 => self.cmp(self.a, v),
                _ => self.sbc(v),
            }
            return true;
        }
        // Shift / Rotate / INC / DEC (memory & accumulator, including CMOS INA 0x1A / DEA 0x3A).
        if matches!(
            op,
            0x0A | 0x2A
                | 0x4A
                | 0x6A
                | 0x1A
                | 0x3A
                | 0x06
                | 0x16
                | 0x0E
                | 0x1E
                | 0x26
                | 0x36
                | 0x2E
                | 0x3E
                | 0x46
                | 0x56
                | 0x4E
                | 0x5E
                | 0x66
                | 0x76
                | 0x6E
                | 0x7E
                | 0xC6
                | 0xD6
                | 0xCE
                | 0xDE
                | 0xE6
                | 0xF6
                | 0xEE
                | 0xFE
        ) {
            self.exec_rmw(bus, op);
            return true;
        }
        match op {
            // CPX / CPY
            0xE0 | 0xE4 | 0xEC | 0xC0 | 0xC4 | 0xCC => {
                let m = match op & 0x0C {
                    0x00 => Imm,
                    0x04 => Zp,
                    _ => Abs,
                };
                let v = self.read_mode(bus, m);
                let reg = if op >= 0xE0 { self.x } else { self.y };
                self.cmp(reg, v);
            }
            // INX / DEX / INY / DEY
            0xE8 | 0xCA | 0xC8 | 0x88 => {
                self.internal_cycle();
                match op {
                    0xE8 => self.x = self.set_zn(self.x.wrapping_add(1)),
                    0xCA => self.x = self.set_zn(self.x.wrapping_sub(1)),
                    0xC8 => self.y = self.set_zn(self.y.wrapping_add(1)),
                    _ => self.y = self.set_zn(self.y.wrapping_sub(1)),
                }
            }
            // BIT (NMOS zp/abs + CMOS imm/zp,X/abs,X; BIT #imm does NOT touch N or V!)
            0x89 | 0x24 | 0x34 | 0x2C | 0x3C => {
                let m = match op {
                    0x89 => Imm,
                    0x24 => Zp,
                    0x34 => ZpX,
                    0x2C => Abs,
                    _ => AbsX,
                };
                let v = self.read_mode(bus, m);
                self.set_flag(FLAG_Z, (self.a & v) == 0);
                if op != 0x89 {
                    self.set_flag(FLAG_V, (v & 0x40) != 0);
                    self.set_flag(FLAG_N, (v & 0x80) != 0);
                }
            }
            // CMOS TSB / TRB
            0x04 | 0x0C | 0x14 | 0x1C => {
                let m = if (op & 0x08) != 0 { Abs } else { Zp };
                let addr = self.resolve_addr(bus, m, true);
                let v = self.read_cycle(bus, addr);
                self.internal_cycle();
                self.set_flag(FLAG_Z, (self.a & v) == 0);
                let out = if (op & 0x10) == 0 {
                    v | self.a
                } else {
                    v & !self.a
                };
                self.write_cycle(bus, addr, out);
            }
            _ => return false,
        }
        true
    }

    fn exec_rmw(&mut self, bus: &mut impl Bus, op: u8) {
        use AddrMode::*;
        let apply = |cpu: &mut Cpu, val: u8| -> u8 {
            match op >> 5 {
                0 => {
                    if op == 0x1A {
                        return cpu.set_zn(val.wrapping_add(1));
                    }
                    cpu.set_flag(FLAG_C, (val & 0x80) != 0);
                    cpu.set_zn(val << 1)
                }
                1 => {
                    if op == 0x3A {
                        return cpu.set_zn(val.wrapping_sub(1));
                    }
                    let c = u8::from(cpu.flag(FLAG_C));
                    cpu.set_flag(FLAG_C, (val & 0x80) != 0);
                    cpu.set_zn((val << 1) | c)
                }
                2 => {
                    cpu.set_flag(FLAG_C, (val & 0x01) != 0);
                    cpu.set_zn(val >> 1)
                }
                3 => {
                    let c = u8::from(cpu.flag(FLAG_C)) << 7;
                    cpu.set_flag(FLAG_C, (val & 0x01) != 0);
                    cpu.set_zn((val >> 1) | c)
                }
                6 => cpu.set_zn(val.wrapping_sub(1)),
                _ => cpu.set_zn(val.wrapping_add(1)),
            }
        };
        if (op & 0x0F) == 0x0A {
            self.internal_cycle();
            self.a = apply(self, self.a);
            return;
        }
        let m = match op & 0x1C {
            0x04 => Zp,
            0x14 => ZpX,
            0x0C => Abs,
            _ => AbsX,
        };
        // On CMOS 65SC02, ASL/ROL/LSR/ROR abs,X take 6 cycles (no page cross) or 7 (page cross);
        // DEC/INC abs,X always take 7 cycles.
        let force_extra = op >= 0xC0;
        let addr = self.resolve_addr(bus, m, force_extra);
        let v = self.read_cycle(bus, addr);
        self.internal_cycle();
        let out = apply(self, v);
        self.write_cycle(bus, addr, out);
    }

    fn cmp(&mut self, lhs: u8, rhs: u8) {
        self.set_flag(FLAG_C, lhs >= rhs);
        self.set_zn(lhs.wrapping_sub(rhs));
    }

    fn adc(&mut self, rhs: u8) {
        let c = u16::from(self.flag(FLAG_C));
        if self.flag(FLAG_D) {
            // CMOS 65SC02 decimal mode (Bruce Clark spec): +1 cycle, V from intermediate BCD sum,
            // valid N/Z/C flags from final BCD result.
            self.internal_cycle();
            let mut lo = (self.a & 0x0F) + (rhs & 0x0F) + (c as u8);
            let lo_carry = u8::from(lo > 9);
            if lo > 9 {
                lo = (lo + 6) & 0x0F;
            }
            let hi_sum =
                u16::from(self.a & 0xF0) + u16::from(rhs & 0xF0) + u16::from(lo_carry << 4);
            let ov = (!(self.a ^ rhs) & (self.a ^ (hi_sum as u8)) & 0x80) != 0;
            self.set_flag(FLAG_V, ov);
            let mut hi = (self.a >> 4) + (rhs >> 4) + lo_carry;
            let carry = hi > 9;
            if carry {
                hi = (hi + 6) & 0x0F;
            }
            self.set_flag(FLAG_C, carry);
            self.a = self.set_zn((hi << 4) | (lo & 0x0F));
        } else {
            let bin = u16::from(self.a) + u16::from(rhs) + c;
            let ov = (!(self.a ^ rhs) & (self.a ^ (bin as u8)) & 0x80) != 0;
            self.set_flag(FLAG_V, ov);
            self.set_flag(FLAG_C, bin > 0xFF);
            self.a = self.set_zn(bin as u8);
        }
    }

    fn sbc(&mut self, rhs: u8) {
        let borrow = u16::from(!self.flag(FLAG_C));
        let diff = u16::from(self.a)
            .wrapping_sub(u16::from(rhs))
            .wrapping_sub(borrow);
        let ov = ((self.a ^ rhs) & (self.a ^ (diff as u8)) & 0x80) != 0;
        self.set_flag(FLAG_V, ov);
        self.set_flag(FLAG_C, diff < 0x100);
        if self.flag(FLAG_D) {
            self.internal_cycle();
            let mut lo = i16::from(self.a & 0x0F) - i16::from(rhs & 0x0F) - i16::from(borrow as u8);
            let mut hi = i16::from(self.a >> 4) - i16::from(rhs >> 4);
            if lo < 0 {
                lo += 10;
                hi -= 1;
            }
            if hi < 0 {
                hi += 10;
            }
            self.a = self.set_zn((((hi as u8) & 0x0F) << 4) | ((lo as u8) & 0x0F));
        } else {
            self.a = self.set_zn(diff as u8);
        }
    }
}
