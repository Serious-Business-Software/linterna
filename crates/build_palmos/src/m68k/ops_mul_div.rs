//! Motorola 68000 `CMP`/`CMPA`/`CMPI`, `NEG`, `EXT.W`/`EXT.L`, `MULU`/`MULS`, and `DIVU`/`DIVS`.

use super::ea::{Size, is_data_alterable};
use super::ops_arith::decode_size;
use super::{Bus, BusError, Cpu, SR_CARRY, SR_EXTEND, SR_OVERFLOW, VEC_ZERO_DIVIDE};

impl Cpu {
    /// Executes `CMPI` (`0x0Cxx`).
    pub(crate) fn exec_cmpi(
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
        if !is_data_alterable(mode, reg) {
            return Ok(None);
        }
        let Some((dst, ea_cyc)) = self.resolve_ea(bus, mode, reg, size)? else {
            return Ok(None);
        };
        let cur = self.read_target(bus, dst, size)?;
        self.alu_sub(cur, imm, 0, size, false, false);
        let base = if size == Size::Long {
            if mode == 0 { 14 } else { 12 }
        } else {
            8
        };
        Ok(Some(base + ea_cyc))
    }

    /// Executes `CMP`/`CMPA` (`0xBxxx`, bits 8..6 in `0..=3` or `7`).
    pub(crate) fn exec_cmp(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let reg = ((op >> 9) & 7) as usize;
        let opmode = (op >> 6) & 7;
        let mode = ((op >> 3) & 7) as u8;
        let ea_reg = (op & 7) as usize;
        if opmode == 3 || opmode == 7 {
            let size = if opmode == 3 { Size::Word } else { Size::Long };
            if size == Size::Byte && mode == 1 {
                return Ok(None);
            }
            let Some((src, ea_cyc)) = self.resolve_ea(bus, mode, ea_reg, size)? else {
                return Ok(None);
            };
            let raw = self.read_target(bus, src, size)?;
            let val = if size == Size::Word {
                (raw as u16 as i16) as i32 as u32
            } else {
                raw
            };
            self.alu_sub(self.a[reg], val, 0, Size::Long, false, false);
            return Ok(Some(6 + ea_cyc));
        }
        if opmode > 2 {
            return Ok(None);
        }
        let Some(size) = decode_size(opmode) else {
            return Ok(None);
        };
        if size == Size::Byte && mode == 1 {
            return Ok(None);
        }
        let Some((src, ea_cyc)) = self.resolve_ea(bus, mode, ea_reg, size)? else {
            return Ok(None);
        };
        let sv = self.read_target(bus, src, size)?;
        self.alu_sub(self.d[reg], sv, 0, size, false, false);
        Ok(Some((if size == Size::Long { 6 } else { 4 }) + ea_cyc))
    }

    /// Executes `NEG` (`0x44xx`), `NEGX` (`0x40xx`), and `EXT.W`/`EXT.L` (`0x4880..0x48C7`, mode 0).
    pub(crate) fn exec_neg_or_ext(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        if (op & 0xFFB8) == 0x4880 {
            let reg = (op & 7) as usize;
            if (op & 0x0040) != 0 {
                let v = (self.d[reg] as u16 as i16) as i32 as u32;
                self.d[reg] = v;
                self.set_nz_clear_vc(v, Size::Long);
            } else {
                let v = (self.d[reg] as u8 as i8) as i16 as u16;
                self.d[reg] = (self.d[reg] & 0xFFFF_0000) | u32::from(v);
                self.set_nz_clear_vc(u32::from(v), Size::Word);
            }
            return Ok(Some(4));
        }
        let Some(size) = decode_size(op >> 6) else {
            return Ok(None);
        };
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        if !is_data_alterable(mode, reg) {
            return Ok(None);
        }
        let Some((dst, ea_cyc)) = self.resolve_ea(bus, mode, reg, size)? else {
            return Ok(None);
        };
        let cur = self.read_target(bus, dst, size)?;
        let is_negx = (op & 0xFF00) == 0x4000;
        let borrow = if is_negx {
            u32::from((self.sr & SR_EXTEND) != 0)
        } else {
            0
        };
        let res = self.alu_sub(0, cur, borrow, size, true, is_negx);
        if !self.write_target(bus, dst, size, res)? {
            return Ok(None);
        }
        let base = match (mode == 0, size == Size::Long) {
            (true, false) => 4,
            (true, true) => 6,
            (false, false) => 8,
            (false, true) => 12,
        };
        Ok(Some(base + ea_cyc))
    }

    /// Executes `MULU.W`/`MULS.W` (`0xCxxx`, bits 7..6 == `11`) and `DIVU.W`/`DIVS.W` (`0x8xxx`, bits 7..6 == `11`).
    pub(crate) fn exec_mul_div(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
        op_pc: u32,
        is_div: bool,
    ) -> Result<Option<u64>, BusError> {
        let reg = ((op >> 9) & 7) as usize;
        let signed = (op & 0x0100) != 0;
        let mode = ((op >> 3) & 7) as u8;
        let ea_reg = (op & 7) as usize;
        if mode == 1 {
            return Ok(None);
        }
        let Some((src, ea_cyc)) = self.resolve_ea(bus, mode, ea_reg, Size::Word)? else {
            return Ok(None);
        };
        let rhs = self.read_target(bus, src, Size::Word)? as u16;
        if !is_div {
            let res = if signed {
                (i32::from(self.d[reg] as u16 as i16) * i32::from(rhs as i16)) as u32
            } else {
                u32::from(self.d[reg] as u16) * u32::from(rhs)
            };
            self.d[reg] = res;
            self.set_nz_clear_vc(res, Size::Long);
            return Ok(Some(70 + ea_cyc));
        }
        if rhs == 0 {
            let _ = op_pc;
            self.raise_exception(bus, VEC_ZERO_DIVIDE, self.pc, 38 + ea_cyc);
            return Ok(Some(0));
        }
        if signed {
            let lhs = self.d[reg] as i32;
            let d = i32::from(rhs as i16);
            if lhs == i32::MIN && d == -1 {
                self.sr = (self.sr & !SR_CARRY) | SR_OVERFLOW;
                return Ok(Some(158 + ea_cyc));
            }
            let q = lhs / d;
            let r = lhs % d;
            if q < i32::from(i16::MIN) || q > i32::from(i16::MAX) {
                self.sr = (self.sr & !SR_CARRY) | SR_OVERFLOW;
            } else {
                self.d[reg] = (u32::from(r as i16 as u16) << 16) | u32::from(q as i16 as u16);
                self.set_nz_clear_vc(u32::from(q as i16 as u16), Size::Word);
            }
            Ok(Some(158 + ea_cyc))
        } else {
            let q = self.d[reg] / u32::from(rhs);
            let r = self.d[reg] % u32::from(rhs);
            if q > 0xFFFF {
                self.sr = (self.sr & !SR_CARRY) | SR_OVERFLOW;
            } else {
                self.d[reg] = (r << 16) | q;
                self.set_nz_clear_vc(q, Size::Word);
            }
            Ok(Some(140 + ea_cyc))
        }
    }
}
