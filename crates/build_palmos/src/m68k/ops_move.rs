//! Motorola 68000 `MOVE`, `MOVEA`, and `MOVEQ` instructions.

use super::ea::{Size, Target, is_data_alterable};
use super::{ADDR_MASK, Bus, BusError, Cpu};

impl Cpu {
    /// Executes `MOVE.B/W/L` and `MOVEA.W/L` (`opcode >> 12` in `1..=3`).
    pub(crate) fn exec_move(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let size = match (op >> 12) & 0xF {
            1 => Size::Byte,
            3 => Size::Word,
            2 => Size::Long,
            _ => return Ok(None),
        };
        let src_mode = ((op >> 3) & 7) as u8;
        let src_reg = (op & 7) as usize;
        let dst_mode = ((op >> 6) & 7) as u8;
        let dst_reg = ((op >> 9) & 7) as usize;
        if (size == Size::Byte && (src_mode == 1 || dst_mode == 1))
            || (dst_mode != 1 && !is_data_alterable(dst_mode, dst_reg))
        {
            return Ok(None);
        }
        let Some((src, src_cyc)) = self.resolve_ea(bus, src_mode, src_reg, size)? else {
            return Ok(None);
        };
        let val = self.read_target(bus, src, size)?;
        let Some((dst, dst_cyc)) = self.resolve_ea(bus, dst_mode, dst_reg, size)? else {
            return Ok(None);
        };
        if !self.write_target(bus, dst, size, val)? {
            return Ok(None);
        }
        if dst_mode != 1 {
            self.set_nz_clear_vc(val, size);
        }
        let adj_dst = if dst_mode == 4 {
            dst_cyc.saturating_sub(2)
        } else {
            dst_cyc
        };
        Ok(Some(4 + src_cyc + adj_dst))
    }

    /// Executes `MOVEQ #imm8, Dn` (`0x7xxx`, bit 8 == 0).
    pub(crate) fn exec_moveq(&mut self, op: u16) -> Option<u64> {
        if (op & 0x0100) != 0 {
            return None;
        }
        let reg = ((op >> 9) & 7) as usize;
        let val = (op as u8 as i8) as i32 as u32;
        self.d[reg] = val;
        self.set_nz_clear_vc(val, Size::Long);
        Some(4)
    }

    /// Executes `LEA <ea>, An` (`0x4xxx`, bits 8..6 == `111`).
    pub(crate) fn exec_lea(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let dst_reg = ((op >> 9) & 7) as usize;
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        if matches!(mode, 0 | 1 | 3 | 4) || (mode == 7 && reg == 4) {
            return Ok(None);
        }
        let Some((Target::Mem(addr), cyc)) = self.resolve_ea(bus, mode, reg, Size::Word)? else {
            return Ok(None);
        };
        self.a[dst_reg] = addr;
        let cyc = if mode == 6 || (mode == 7 && reg == 3) {
            12
        } else {
            cyc.max(4)
        };
        Ok(Some(cyc))
    }

    /// Executes `SWAP Dn` (`0x4840..0x4847`) or `PEA <ea>` (`0x4848..0x487F`).
    pub(crate) fn exec_swap_or_pea(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        if mode == 0 {
            let val = self.d[reg].rotate_left(16);
            self.d[reg] = val;
            self.set_nz_clear_vc(val, Size::Long);
            return Ok(Some(4));
        }
        if matches!(mode, 1 | 3 | 4) || (mode == 7 && reg == 4) {
            return Ok(None);
        }
        let Some((Target::Mem(addr), cyc)) = self.resolve_ea(bus, mode, reg, Size::Word)? else {
            return Ok(None);
        };
        self.push_u32(bus, addr)?;
        let cyc = if mode == 6 || (mode == 7 && reg == 3) {
            12
        } else {
            cyc
        };
        Ok(Some(8 + cyc))
    }

    /// Executes `MOVEM.W/L` (`0x4880..0x48FF` reg->mem, `0x4C80..0x4CFF` mem->reg).
    pub(crate) fn exec_movem(
        &mut self,
        bus: &mut impl Bus,
        op: u16,
    ) -> Result<Option<u64>, BusError> {
        let to_reg = (op & 0x0400) != 0;
        let size = if (op & 0x0040) != 0 {
            Size::Long
        } else {
            Size::Word
        };
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as usize;
        let mask = self.fetch_u16(bus)?;
        let step = size.bytes();
        let per_reg = if size == Size::Long { 8 } else { 4 };
        let mut count = 0u64;

        if !to_reg && mode == 4 {
            let mut addr = self.a[reg];
            for bit in 0..16u16 {
                if (mask & (1 << bit)) != 0 {
                    addr = addr.wrapping_sub(step);
                    let idx = 15 - usize::from(bit);
                    let val = if idx < 8 {
                        self.d[idx]
                    } else {
                        self.a[idx - 8]
                    };
                    if size == Size::Long {
                        bus.write_u32(addr & ADDR_MASK, val)?;
                    } else {
                        bus.write_u16(addr & ADDR_MASK, val as u16)?;
                    }
                    count += 1;
                }
            }
            self.a[reg] = addr;
            return Ok(Some(8 + count * per_reg));
        }

        if to_reg && mode == 3 {
            let mut addr = self.a[reg];
            for bit in 0..16u16 {
                if (mask & (1 << bit)) != 0 {
                    let val = if size == Size::Long {
                        bus.read_u32(addr & ADDR_MASK)?
                    } else {
                        (bus.read_u16(addr & ADDR_MASK)? as i16) as i32 as u32
                    };
                    let idx = usize::from(bit);
                    if idx < 8 {
                        self.d[idx] = val;
                    } else {
                        self.a[idx - 8] = val;
                    }
                    addr = addr.wrapping_add(step);
                    count += 1;
                }
            }
            self.a[reg] = addr;
            return Ok(Some(12 + count * per_reg));
        }

        if (!to_reg && (mode == 3 || (mode == 7 && reg >= 2)))
            || (to_reg && (mode == 4 || (mode == 7 && reg == 4)))
        {
            return Ok(None);
        }
        let Some((Target::Mem(mut addr), ea_cyc)) = self.resolve_ea(bus, mode, reg, Size::Word)?
        else {
            return Ok(None);
        };
        for bit in 0..16u16 {
            if (mask & (1 << bit)) != 0 {
                let idx = usize::from(bit);
                if to_reg {
                    let val = if size == Size::Long {
                        bus.read_u32(addr & ADDR_MASK)?
                    } else {
                        (bus.read_u16(addr & ADDR_MASK)? as i16) as i32 as u32
                    };
                    if idx < 8 {
                        self.d[idx] = val;
                    } else {
                        self.a[idx - 8] = val;
                    }
                } else {
                    let val = if idx < 8 {
                        self.d[idx]
                    } else {
                        self.a[idx - 8]
                    };
                    if size == Size::Long {
                        bus.write_u32(addr & ADDR_MASK, val)?;
                    } else {
                        bus.write_u16(addr & ADDR_MASK, val as u16)?;
                    }
                }
                addr = addr.wrapping_add(step);
                count += 1;
            }
        }
        Ok(Some(
            (if to_reg { 12 } else { 8 }) + ea_cyc.saturating_sub(4) + count * per_reg,
        ))
    }

    /// Executes `EXG Dx, Dy` (`0xC140`), `EXG Ax, Ay` (`0xC148`), and `EXG Dx, Ay` (`0xC188`).
    pub(crate) fn exec_exg(&mut self, op: u16) -> Option<u64> {
        let rx = ((op >> 9) & 7) as usize;
        let ry = (op & 7) as usize;
        match op & 0x01F8 {
            0x0140 => self.d.swap(rx, ry),
            0x0148 => self.a.swap(rx, ry),
            0x0188 => core::mem::swap(&mut self.d[rx], &mut self.a[ry]),
            _ => return None,
        }
        Some(6)
    }
}
