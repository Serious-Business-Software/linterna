//! Motorola 68000 operand sizes, effective addressing modes, and flag helpers.

use super::{Bus, BusError, Cpu, SR_CARRY, SR_NEGATIVE, SR_OVERFLOW, SR_ZERO};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Byte,
    Word,
    Long,
}

impl Size {
    pub fn bytes(self) -> u32 {
        match self {
            Size::Byte => 1,
            Size::Word => 2,
            Size::Long => 4,
        }
    }

    pub fn mask(self) -> u32 {
        match self {
            Size::Byte => 0x0000_00FF,
            Size::Word => 0x0000_FFFF,
            Size::Long => 0xFFFF_FFFF,
        }
    }

    pub fn sign_bit(self) -> u32 {
        match self {
            Size::Byte => 0x0000_0080,
            Size::Word => 0x0000_8000,
            Size::Long => 0x8000_0000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    DataReg(usize),
    AddrReg(usize),
    Mem(u32),
    Imm(u32),
}

pub(crate) fn is_data_alterable(mode: u8, reg: usize) -> bool {
    mode != 1 && !(mode == 7 && reg >= 2)
}

pub(crate) fn is_mem_alterable(mode: u8, reg: usize) -> bool {
    mode >= 2 && !(mode == 7 && reg >= 2)
}

impl Cpu {
    pub(crate) fn set_nz_clear_vc(&mut self, val: u32, size: Size) {
        let masked = val & size.mask();
        let mut sr = self.sr & !(SR_NEGATIVE | SR_ZERO | SR_OVERFLOW | SR_CARRY);
        if masked == 0 {
            sr |= SR_ZERO;
        }
        if (masked & size.sign_bit()) != 0 {
            sr |= SR_NEGATIVE;
        }
        self.sr = sr;
    }

    pub(crate) fn step_len(reg: usize, size: Size) -> u32 {
        if reg == 7 && size == Size::Byte {
            2
        } else {
            size.bytes()
        }
    }

    pub(crate) fn decode_brief_index(&self, ext: u16) -> i32 {
        let disp = (ext & 0x00FF) as i8 as i32;
        let idx_reg = ((ext >> 12) & 7) as usize;
        let raw = if (ext & 0x8000) != 0 {
            self.a[idx_reg]
        } else {
            self.d[idx_reg]
        };
        let index = if (ext & 0x0800) != 0 {
            raw as i32
        } else {
            (raw as u16 as i16) as i32
        };
        disp.wrapping_add(index)
    }

    /// Resolves a 6-bit EA (`mode`, `reg`) and returns `(Target, ea_cycles)`.
    pub(crate) fn resolve_ea(
        &mut self,
        bus: &mut impl Bus,
        mode: u8,
        reg: usize,
        size: Size,
    ) -> Result<Option<(Target, u64)>, BusError> {
        let long_add = if size == Size::Long { 4 } else { 0 };
        let res = match mode {
            0 => (Target::DataReg(reg), 0),
            1 => (Target::AddrReg(reg), 0),
            2 => (Target::Mem(self.a[reg]), 4 + long_add),
            3 => {
                let addr = self.a[reg];
                self.a[reg] = self.a[reg].wrapping_add(Self::step_len(reg, size));
                (Target::Mem(addr), 4 + long_add)
            }
            4 => {
                self.a[reg] = self.a[reg].wrapping_sub(Self::step_len(reg, size));
                (Target::Mem(self.a[reg]), 6 + long_add)
            }
            5 => {
                let disp = self.fetch_u16(bus)? as i16 as i32;
                let addr = self.a[reg].wrapping_add(disp as u32);
                (Target::Mem(addr), 8 + long_add)
            }
            6 => {
                let ext = self.fetch_u16(bus)?;
                let addr = self.a[reg].wrapping_add(self.decode_brief_index(ext) as u32);
                (Target::Mem(addr), 10 + long_add)
            }
            7 => match reg {
                0 => {
                    let addr = self.fetch_u16(bus)? as i16 as i32 as u32;
                    (Target::Mem(addr), 8 + long_add)
                }
                1 => {
                    let addr = self.fetch_u32(bus)?;
                    (Target::Mem(addr), 12 + long_add)
                }
                2 => {
                    let base = self.pc;
                    let disp = self.fetch_u16(bus)? as i16 as i32;
                    (Target::Mem(base.wrapping_add(disp as u32)), 8 + long_add)
                }
                3 => {
                    let base = self.pc;
                    let ext = self.fetch_u16(bus)?;
                    let addr = base.wrapping_add(self.decode_brief_index(ext) as u32);
                    (Target::Mem(addr), 10 + long_add)
                }
                4 => {
                    let val = match size {
                        Size::Byte => u32::from(self.fetch_u16(bus)? & 0x00FF),
                        Size::Word => u32::from(self.fetch_u16(bus)?),
                        Size::Long => self.fetch_u32(bus)?,
                    };
                    (Target::Imm(val), 4 + long_add)
                }
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        Ok(Some(res))
    }

    pub(crate) fn read_target(
        &self,
        bus: &mut impl Bus,
        target: Target,
        size: Size,
    ) -> Result<u32, BusError> {
        match target {
            Target::DataReg(r) => Ok(self.d[r] & size.mask()),
            Target::AddrReg(r) => Ok(self.a[r] & size.mask()),
            Target::Imm(v) => Ok(v & size.mask()),
            Target::Mem(addr) => match size {
                Size::Byte => Ok(u32::from(bus.read_u8(addr)?)),
                Size::Word => Ok(u32::from(bus.read_u16(addr)?)),
                Size::Long => bus.read_u32(addr),
            },
        }
    }

    pub(crate) fn write_target(
        &mut self,
        bus: &mut impl Bus,
        target: Target,
        size: Size,
        val: u32,
    ) -> Result<bool, BusError> {
        match target {
            Target::DataReg(r) => {
                let m = size.mask();
                self.d[r] = (self.d[r] & !m) | (val & m);
                Ok(true)
            }
            Target::AddrReg(r) => {
                self.a[r] = match size {
                    Size::Word => (val as u16 as i16) as i32 as u32,
                    Size::Long => val,
                    Size::Byte => return Ok(false),
                };
                Ok(true)
            }
            Target::Mem(addr) => {
                match size {
                    Size::Byte => bus.write_u8(addr, val as u8)?,
                    Size::Word => bus.write_u16(addr, val as u16)?,
                    Size::Long => bus.write_u32(addr, val)?,
                }
                Ok(true)
            }
            Target::Imm(_) => Ok(false),
        }
    }
}
