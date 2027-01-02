//! Motorola 68000 control flow and exception instructions:
//! `Bcc`, `BRA`, `BSR`, `DBcc`, `Scc`, `JMP`, `JSR`, `RTS`, `RTE`, `LINK`, `UNLK`, `STOP`, `TRAP`,
//! and Line-A (`0xAxxx` Palm OS SysTrap) / Line-F (`0xFxxx`) dispatch.

use super::ea::{Size, Target, is_data_alterable};
use super::{
    ADDR_MASK, Bus, BusError, Cpu, SR_CARRY, SR_NEGATIVE, SR_OVERFLOW, SR_SUPERVISOR, SR_ZERO,
    VEC_LINE_A, VEC_LINE_F, VEC_PRIVILEGE, VEC_TRAP_BASE,
};

impl Cpu {
    /// Evaluates Motorola 68000 4-bit condition code (`cc` in `0..=15`).
    pub(crate) fn test_cc(&self, cc: u16) -> bool {
        let c = (self.sr & SR_CARRY) != 0;
        let v = (self.sr & SR_OVERFLOW) != 0;
        let z = (self.sr & SR_ZERO) != 0;
        let n = (self.sr & SR_NEGATIVE) != 0;
        match cc & 0xF {
            0x0 => true,           // T
            0x1 => false,          // F
            0x2 => !c && !z,       // HI
            0x3 => c || z,         // LS
            0x4 => !c,             // CC / HS
            0x5 => c,              // CS / LO
            0x6 => !z,             // NE
            0x7 => z,              // EQ
            0x8 => !v,             // VC
            0x9 => v,              // VS
            0xA => !n,             // PL
            0xB => n,              // MI
            0xC => n == v,         // GE
            0xD => n != v,         // LT
            0xE => !z && (n == v), // GT
            _ => z || (n != v),    // LE
        }
    }

    /// Executes `BRA`, `BSR`, and `Bcc` (`0x6xxx`).
    pub(crate) fn exec_bcc(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let cc = (op >> 8) & 0xF;
        let base_pc = self.pc;
        let raw8 = (op & 0xFF) as u8;
        let (disp, is_word) = if raw8 == 0 {
            (self.fetch_u16(bus)? as i16 as i32, true)
        } else {
            (raw8 as i8 as i32, false)
        };
        let target = base_pc.wrapping_add(disp as u32) & ADDR_MASK;
        if cc == 0 {
            self.pc = target;
            return Ok(Some(10));
        }
        if cc == 1 {
            let ret_pc = self.pc;
            self.push_u32(bus, ret_pc)?;
            self.pc = target;
            return Ok(Some(18));
        }
        if self.test_cc(cc) {
            self.pc = target;
            Ok(Some(10))
        } else {
            Ok(Some(if is_word { 12 } else { 8 }))
        }
    }

    /// Executes `DBcc Dn, d16` (`0x5xC8..0x5xCF`) and `Scc <ea>` (`0x5xC0..0x5xFF`).
    pub(crate) fn exec_dbcc_or_scc(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let cc = (op >> 8) & 0xF;
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        if mode == 1 {
            let base_pc = self.pc;
            let disp = self.fetch_u16(bus)? as i16 as i32;
            if self.test_cc(cc) {
                return Ok(Some(12));
            }
            let next = (self.d[reg] as u16).wrapping_sub(1);
            self.d[reg] = (self.d[reg] & 0xFFFF_0000) | u32::from(next);
            if next != 0xFFFF {
                self.pc = base_pc.wrapping_add(disp as u32) & ADDR_MASK;
                Ok(Some(10))
            } else {
                Ok(Some(14))
            }
        } else {
            if !is_data_alterable(mode, reg) {
                return Ok(None);
            }
            let Some((dst, ea_cyc)) = self.resolve_ea(bus, mode, reg, Size::Byte)? else {
                return Ok(None);
            };
            let cond = self.test_cc(cc);
            let val = if cond { 0xFF } else { 0x00 };
            if !self.write_target(bus, dst, Size::Byte, val)? {
                return Ok(None);
            }
            let base = if mode == 0 {
                if cond { 6 } else { 4 }
            } else {
                8
            };
            Ok(Some(base + ea_cyc))
        }
    }

    /// Executes `0x4Exx` control flow: `TRAP`, `LINK`, `UNLK`, `NOP`, `STOP`, `RTE`, `RTS`, `JSR`, `JMP`.
    pub(crate) fn exec_4e(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
        op_pc: u32,
    ) -> Result<Option<u64>, BusError> {
        match op {
            0x4E40..=0x4E4F => {
                let vec = VEC_TRAP_BASE + (op & 0xF) as u8;
                self.raise_exception(bus, vec, self.pc, 34);
                Ok(Some(0))
            }
            0x4E50..=0x4E57 => {
                let reg = (op & 7) as usize;
                let disp = self.fetch_u16(bus)? as i16 as i32;
                self.a[7] = self.a[7].wrapping_sub(4);
                bus.write_u32(self.a[7], self.a[reg])?;
                self.a[reg] = self.a[7];
                self.a[7] = self.a[7].wrapping_add(disp as u32);
                Ok(Some(16))
            }
            0x4E58..=0x4E5F => {
                let reg = (op & 7) as usize;
                self.a[7] = self.a[reg];
                self.a[reg] = self.pop_u32(bus)?;
                Ok(Some(12))
            }
            0x4E71 => Ok(Some(4)),
            0x4E72 => {
                if (self.sr & SR_SUPERVISOR) == 0 {
                    self.raise_exception(bus, VEC_PRIVILEGE, op_pc, 34);
                    return Ok(Some(0));
                }
                let imm = self.fetch_u16(bus)?;
                self.set_sr(imm);
                self.stopped = true;
                Ok(Some(4))
            }
            0x4E73 => {
                if (self.sr & SR_SUPERVISOR) == 0 {
                    self.raise_exception(bus, VEC_PRIVILEGE, op_pc, 34);
                    return Ok(Some(0));
                }
                let new_sr = self.pop_u16(bus)?;
                let new_pc = self.pop_u32(bus)? & ADDR_MASK;
                self.set_sr(new_sr);
                self.pc = new_pc;
                Ok(Some(20))
            }
            0x4E75 => {
                self.pc = self.pop_u32(bus)? & ADDR_MASK;
                Ok(Some(16))
            }
            0x4E80..=0x4EFF => {
                let is_jmp = (op & 0x0040) != 0;
                let mode = ((op >> 3) & 7) as u8;
                let reg = (op & 7) as usize;
                if matches!(mode, 0 | 1 | 3 | 4) || (mode == 7 && reg == 4) {
                    return Ok(None);
                }
                let Some((Target::Mem(addr), ea_cyc)) =
                    self.resolve_ea(bus, mode, reg, Size::Word)?
                else {
                    return Ok(None);
                };
                if !is_jmp {
                    let ret_pc = self.pc;
                    self.push_u32(bus, ret_pc)?;
                }
                self.pc = addr & ADDR_MASK;
                let cyc = match (mode, reg) {
                    (2, _) => 8,
                    (5, _) | (7, 0) | (7, 2) => 10,
                    (6, _) | (7, 3) => 14,
                    (7, 1) => 12,
                    _ => return Ok(None),
                };
                let _ = ea_cyc;
                Ok(Some(cyc + if is_jmp { 0 } else { 8 }))
            }
            _ => Ok(None),
        }
    }

    /// Dispatches Line-A (`0xAxxx`, Palm OS SysTrap) or Line-F (`0xFxxx`) through its own vector.
    pub(crate) fn exec_line_trap(&mut self, bus: &mut impl Bus, op: u16, op_pc: u32) -> u64 {
        let vec = if (op >> 12) == 0xA {
            VEC_LINE_A
        } else {
            VEC_LINE_F
        };
        self.raise_exception(bus, vec, op_pc, 34);
        0
    }
}
