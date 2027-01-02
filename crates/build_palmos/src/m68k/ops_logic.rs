//! Motorola 68000 logic, unary, shift/rotate, and bit operations:
//! `AND`/`ANDI`, `OR`/`ORI`, `EOR`/`EORI`, `NOT`, `TST`, `CLR`, `LSL`/`LSR`, `ASL`/`ASR`,
//! `ROL`/`ROR`, and `BTST`/`BSET`/`BCLR`/`BCHG`.

use super::ea::{Size, Target};
use super::ops_arith::decode_size;
use super::{Bus, BusError, Cpu, SR_CARRY, SR_EXTEND, SR_OVERFLOW, SR_ZERO};

impl Cpu {
    /// Executes `ORI` (`0x00xx`), `ANDI` (`0x02xx`), and `EORI` (`0x0Axx`).
    pub(crate) fn exec_imm_logic(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let Some(size) = decode_size(op >> 6) else {
            return Ok(None);
        };
        let imm = match size {
            Size::Byte => u32::from(self.fetch_u16(bus)? & 0x00FF),
            Size::Word => u32::from(self.fetch_u16(bus)?),
            Size::Long => self.fetch_u32(bus)?,
        };
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        let Some((dst, ea_cyc)) = self.resolve_ea(bus, mode, reg, size)? else {
            return Ok(None);
        };
        let cur = self.read_target(bus, dst, size)?;
        let res = match (op >> 8) & 0xF {
            0x0 => cur | imm,
            0x2 => cur & imm,
            0xA => cur ^ imm,
            _ => return Ok(None),
        };
        if !self.write_target(bus, dst, size, res)? {
            return Ok(None);
        }
        self.set_nz_clear_vc(res, size);
        Ok(Some((if size == Size::Long { 16 } else { 8 }) + ea_cyc))
    }

    /// Executes `OR` (`0x8xxx`), `AND` (`0xCxxx`), and `EOR` (`0xBxxx`, bit 8 == 1).
    pub(crate) fn exec_reg_logic(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
        kind: u8,
    ) -> Result<Option<u64>, BusError> {
        let reg = ((op >> 9) & 7) as usize;
        let opmode = (op >> 6) & 7;
        let Some(size) = decode_size(opmode) else {
            return Ok(None);
        };
        let to_ea = (opmode & 4) != 0;
        let mode = ((op >> 3) & 7) as u8;
        let ea_reg = (op & 7) as usize;
        let Some((ea, ea_cyc)) = self.resolve_ea(bus, mode, ea_reg, size)? else {
            return Ok(None);
        };
        let apply = |a: u32, b: u32| match kind {
            0 => a | b,
            1 => a & b,
            _ => a ^ b,
        };
        if to_ea {
            let dv = self.read_target(bus, ea, size)?;
            let res = apply(dv, self.d[reg]);
            if !self.write_target(bus, ea, size, res)? {
                return Ok(None);
            }
            self.set_nz_clear_vc(res, size);
            let base = match (mode == 0, size == Size::Long) {
                (true, false) => 4,
                (true, true) => 8,
                (false, false) => 8,
                (false, true) => 12,
            };
            Ok(Some(base + ea_cyc))
        } else {
            let sv = self.read_target(bus, ea, size)?;
            let res = apply(self.d[reg], sv);
            self.write_target(bus, Target::DataReg(reg), size, res)?;
            self.set_nz_clear_vc(res, size);
            let base = if size == Size::Long && mode >= 2 && !(mode == 7 && ea_reg == 4) {
                6
            } else if size == Size::Long {
                8
            } else {
                4
            };
            Ok(Some(base + ea_cyc))
        }
    }

    /// Executes `CLR` (`0x42xx`), `NOT` (`0x46xx`), and `TST` (`0x4Axx`).
    pub(crate) fn exec_unary_logic(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let Some(size) = decode_size(op >> 6) else {
            return Ok(None);
        };
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        let Some((dst, ea_cyc)) = self.resolve_ea(bus, mode, reg, size)? else {
            return Ok(None);
        };
        match (op >> 8) & 0xF {
            0x2 => {
                if !self.write_target(bus, dst, size, 0)? {
                    return Ok(None);
                }
                self.set_nz_clear_vc(0, size);
            }
            0x6 => {
                let res = !self.read_target(bus, dst, size)?;
                if !self.write_target(bus, dst, size, res)? {
                    return Ok(None);
                }
                self.set_nz_clear_vc(res, size);
            }
            0xA => {
                let val = self.read_target(bus, dst, size)?;
                self.set_nz_clear_vc(val, size);
            }
            _ => return Ok(None),
        }
        Ok(Some((if size == Size::Long { 6 } else { 4 }) + ea_cyc))
    }

    /// Executes `BTST`/`BCHG`/`BCLR`/`BSET` (static `#imm` `0x08xx` or dynamic `Dn` `0x01xx`).
    pub(crate) fn exec_bit_op(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
        dynamic: bool,
    ) -> Result<Option<u64>, BusError> {
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        if !dynamic && mode == 7 && reg == 4 {
            return Ok(None);
        }
        let bit_raw = if dynamic {
            self.d[((op >> 9) & 7) as usize]
        } else {
            u32::from(self.fetch_u16(bus)? & 0x00FF)
        };
        let size = if mode == 0 { Size::Long } else { Size::Byte };
        let bit = if mode == 0 { bit_raw & 31 } else { bit_raw & 7 };
        let Some((dst, ea_cyc)) = self.resolve_ea(bus, mode, reg, size)? else {
            return Ok(None);
        };
        let cur = self.read_target(bus, dst, size)?;
        let mask = 1u32 << bit;
        if (cur & mask) == 0 {
            self.sr |= SR_ZERO;
        } else {
            self.sr &= !SR_ZERO;
        }
        let next = match (op >> 6) & 3 {
            0 => None,
            1 => Some(cur ^ mask),
            2 => Some(cur & !mask),
            _ => Some(cur | mask),
        };
        if let Some(v) = next
            && !self.write_target(bus, dst, size, v)?
        {
            return Ok(None);
        }
        Ok(Some((if dynamic { 8 } else { 10 }) + ea_cyc))
    }

    /// Executes register shifts and rotates (`0xExxx`, bits 7..6 != `11`): `ASL/ASR`, `LSL/LSR`, `ROL/ROR`.
    pub(crate) fn exec_shift(&mut self, op: u16) -> Option<u64> {
        let size = decode_size(op >> 6)?;
        let left = (op & 0x0100) != 0;
        let is_reg = (op & 0x0020) != 0;
        let kind = (op >> 3) & 3;
        let dst = (op & 7) as usize;
        let count_field = ((op >> 9) & 7) as u32;
        let count = if is_reg {
            self.d[count_field as usize] & 63
        } else if count_field == 0 {
            8
        } else {
            count_field
        };
        let bits = size.bytes() * 8;
        let mask = size.mask();
        let sign = size.sign_bit();
        let mut val = self.d[dst] & mask;
        let mut carry = false;
        let mut overflow = false;

        for _ in 0..count {
            match (kind, left) {
                (0, true) => {
                    let prev_sign = (val & sign) != 0;
                    carry = prev_sign;
                    val = (val << 1) & mask;
                    if ((val & sign) != 0) != prev_sign {
                        overflow = true;
                    }
                }
                (0, false) => {
                    carry = (val & 1) != 0;
                    val = (val >> 1) | (val & sign);
                }
                (1, true) => {
                    carry = (val & sign) != 0;
                    val = (val << 1) & mask;
                }
                (1, false) => {
                    carry = (val & 1) != 0;
                    val >>= 1;
                }
                (3, true) => {
                    carry = (val & sign) != 0;
                    val = ((val << 1) | u32::from(carry)) & mask;
                }
                (3, false) => {
                    carry = (val & 1) != 0;
                    val = (val >> 1) | (u32::from(carry) << (bits - 1));
                }
                _ => return None,
            }
        }
        self.d[dst] = (self.d[dst] & !mask) | val;
        self.set_nz_clear_vc(val, size);
        if count > 0 {
            if carry {
                self.sr |= SR_CARRY;
            }
            if overflow {
                self.sr |= SR_OVERFLOW;
            }
            if kind != 3 {
                if carry {
                    self.sr |= SR_EXTEND;
                } else {
                    self.sr &= !SR_EXTEND;
                }
            }
        }
        let base = if size == Size::Long { 8 } else { 6 };
        Some(base + 2 * u64::from(count))
    }
}
