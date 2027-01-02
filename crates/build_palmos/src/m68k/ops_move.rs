//! Motorola 68000 `MOVE`, `MOVEA`, and `MOVEQ` instructions.

use super::ea::Size;
use super::{Bus, BusError, Cpu};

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
        if size == Size::Byte && (src_mode == 1 || dst_mode == 1) {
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
        Ok(Some(4 + src_cyc + dst_cyc))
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
}
