//! Motorola 68000 `ADD`/`ADDA`/`ADDI`/`ADDQ`/`ADDX` and `SUB`/`SUBA`/`SUBI`/`SUBQ`/`SUBX`.

use super::ea::{Size, Target, is_data_alterable, is_mem_alterable};
use super::{Bus, BusError, Cpu, SR_CARRY, SR_EXTEND, SR_NEGATIVE, SR_OVERFLOW, SR_ZERO};

pub(crate) fn decode_size(bits: u16) -> Option<Size> {
    match bits & 3 {
        0 => Some(Size::Byte),
        1 => Some(Size::Word),
        2 => Some(Size::Long),
        _ => None,
    }
}

impl Cpu {
    pub(crate) fn alu_add(
        &mut self,
        dst: u32,
        src: u32,
        carry_in: u32,
        size: Size,
        set_x: bool,
        keep_z: bool,
    ) -> u32 {
        let mask = size.mask();
        let sign = size.sign_bit();
        let a = dst & mask;
        let b = src & mask;
        let sum64 = u64::from(a) + u64::from(b) + u64::from(carry_in);
        let res = (sum64 as u32) & mask;
        let carry = (sum64 & (u64::from(mask) + 1)) != 0;
        let overflow = ((!(a ^ b)) & (a ^ res) & sign) != 0;
        self.update_arith_flags(res, size, carry, overflow, set_x, keep_z);
        res
    }

    pub(crate) fn alu_sub(
        &mut self,
        dst: u32,
        src: u32,
        borrow_in: u32,
        size: Size,
        set_x: bool,
        keep_z: bool,
    ) -> u32 {
        let mask = size.mask();
        let sign = size.sign_bit();
        let a = dst & mask;
        let b = src & mask;
        let diff64 = u64::from(a)
            .wrapping_sub(u64::from(b))
            .wrapping_sub(u64::from(borrow_in));
        let res = (diff64 as u32) & mask;
        let carry = (diff64 & (u64::from(mask) + 1)) != 0;
        let overflow = ((a ^ b) & (a ^ res) & sign) != 0;
        self.update_arith_flags(res, size, carry, overflow, set_x, keep_z);
        res
    }

    fn update_arith_flags(
        &mut self,
        res: u32,
        size: Size,
        carry: bool,
        overflow: bool,
        set_x: bool,
        keep_z: bool,
    ) {
        let clear = if set_x {
            SR_EXTEND | SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY
        } else {
            SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY
        };
        let old_z = (self.sr & SR_ZERO) != 0;
        let mut sr = self.sr & !clear;
        if (res & size.sign_bit()) != 0 {
            sr |= SR_NEGATIVE;
        }
        if res == 0 && (!keep_z || old_z) {
            sr |= SR_ZERO;
        }
        if overflow {
            sr |= SR_OVERFLOW;
        }
        if carry {
            sr |= SR_CARRY;
            if set_x {
                sr |= SR_EXTEND;
            }
        }
        self.sr = sr;
    }

    /// Executes `ADDQ`/`SUBQ` (`0x5xxx`, bits 7..6 != `11`).
    pub(crate) fn exec_addq_subq(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let Some(size) = decode_size(op >> 6) else {
            return Ok(None);
        };
        let raw_imm = ((op >> 9) & 7) as u32;
        let imm = if raw_imm == 0 { 8 } else { raw_imm };
        let is_sub = (op & 0x0100) != 0;
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        if mode == 1 {
            if size == Size::Byte {
                return Ok(None);
            }
            self.a[reg] = if is_sub {
                self.a[reg].wrapping_sub(imm)
            } else {
                self.a[reg].wrapping_add(imm)
            };
            return Ok(Some(8));
        }
        if !is_data_alterable(mode, reg) {
            return Ok(None);
        }
        let Some((dst, ea_cyc)) = self.resolve_ea(bus, mode, reg, size)? else {
            return Ok(None);
        };
        let cur = self.read_target(bus, dst, size)?;
        let res = if is_sub {
            self.alu_sub(cur, imm, 0, size, true, false)
        } else {
            self.alu_add(cur, imm, 0, size, true, false)
        };
        if !self.write_target(bus, dst, size, res)? {
            return Ok(None);
        }
        let base = if mode == 0 {
            if size == Size::Long { 8 } else { 4 }
        } else if size == Size::Long {
            12
        } else {
            8
        };
        Ok(Some(base + ea_cyc))
    }

    /// Executes `ADD`/`ADDA`/`ADDX` (`0xDxxx`) and `SUB`/`SUBA`/`SUBX` (`0x9xxx`).
    pub(crate) fn exec_add_sub(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
        is_sub: bool,
    ) -> Result<Option<u64>, BusError> {
        let reg = ((op >> 9) & 7) as usize;
        let opmode = (op >> 6) & 7;
        let mode = ((op >> 3) & 7) as u8;
        let ea_reg = (op & 7) as usize;
        if opmode == 3 || opmode == 7 {
            let size = if opmode == 3 { Size::Word } else { Size::Long };
            let Some((src, ea_cyc)) = self.resolve_ea(bus, mode, ea_reg, size)? else {
                return Ok(None);
            };
            let raw = self.read_target(bus, src, size)?;
            let val = if size == Size::Word {
                (raw as u16 as i16) as i32 as u32
            } else {
                raw
            };
            self.a[reg] = if is_sub {
                self.a[reg].wrapping_sub(val)
            } else {
                self.a[reg].wrapping_add(val)
            };
            let base = if size == Size::Long && (mode <= 1 || (mode == 7 && ea_reg == 4)) {
                8
            } else if size == Size::Long {
                6
            } else {
                8
            };
            return Ok(Some(base + ea_cyc));
        }
        if (op & 0x0130) == 0x0100 && opmode <= 6 {
            let Some(size) = decode_size(opmode) else {
                return Ok(None);
            };
            let x = u32::from((self.sr & SR_EXTEND) != 0);
            let mem = (op & 8) != 0;
            let (src, dst, cyc) = if mem {
                let s = self.resolve_ea(bus, 4, ea_reg, size)?.unwrap().0;
                let d = self.resolve_ea(bus, 4, reg, size)?.unwrap().0;
                (s, d, if size == Size::Long { 30 } else { 18 })
            } else {
                (
                    Target::DataReg(ea_reg),
                    Target::DataReg(reg),
                    if size == Size::Long { 8 } else { 4 },
                )
            };
            let sv = self.read_target(bus, src, size)?;
            let dv = self.read_target(bus, dst, size)?;
            let res = if is_sub {
                self.alu_sub(dv, sv, x, size, true, true)
            } else {
                self.alu_add(dv, sv, x, size, true, true)
            };
            self.write_target(bus, dst, size, res)?;
            return Ok(Some(cyc));
        }
        let Some(size) = decode_size(opmode) else {
            return Ok(None);
        };
        let to_ea = (opmode & 4) != 0;
        if (to_ea && !is_mem_alterable(mode, ea_reg)) || (!to_ea && size == Size::Byte && mode == 1)
        {
            return Ok(None);
        }
        let Some((ea, ea_cyc)) = self.resolve_ea(bus, mode, ea_reg, size)? else {
            return Ok(None);
        };
        if to_ea {
            let dv = self.read_target(bus, ea, size)?;
            let res = if is_sub {
                self.alu_sub(dv, self.d[reg], 0, size, true, false)
            } else {
                self.alu_add(dv, self.d[reg], 0, size, true, false)
            };
            if !self.write_target(bus, ea, size, res)? {
                return Ok(None);
            }
            Ok(Some((if size == Size::Long { 12 } else { 8 }) + ea_cyc))
        } else {
            let sv = self.read_target(bus, ea, size)?;
            let res = if is_sub {
                self.alu_sub(self.d[reg], sv, 0, size, true, false)
            } else {
                self.alu_add(self.d[reg], sv, 0, size, true, false)
            };
            self.write_target(bus, Target::DataReg(reg), size, res)?;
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

    /// Executes `ADDI` (`0x06xx`) and `SUBI` (`0x04xx`).
    pub(crate) fn exec_addi_subi(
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
        let res = if ((op >> 8) & 0xF) == 0x4 {
            self.alu_sub(cur, imm, 0, size, true, false)
        } else {
            self.alu_add(cur, imm, 0, size, true, false)
        };
        if !self.write_target(bus, dst, size, res)? {
            return Ok(None);
        }
        let base = match (mode == 0, size == Size::Long) {
            (true, false) => 8,
            (true, true) => 16,
            (false, false) => 12,
            (false, true) => 20,
        };
        Ok(Some(base + ea_cyc))
    }
}
