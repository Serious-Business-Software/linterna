//! Motorola 68000 (MC68EC000 / DragonBall EZ) CPU core, 24-bit big-endian memory bus,
//! dirty-memory initialization, and exception vector dispatch.
//!
//! Unimplemented M68000 instructions trap via `VEC_ILLEGAL` (Vector 4) rather than executing
//! silently: `CMPM`, `TAS`, `CHK`, `TRAPV`, `RTR`, `MOVEP`, `RESET`, BCD decimal instructions
//! (`ABCD`, `SBCD`, `NBCD`), memory-operand shifts and rotates, and every move or logic operation
//! targeting `CCR`, `SR`, or `USP` (`MOVE to/from SR`, `MOVE to CCR`, `MOVE USP`,
//! `ORI`/`ANDI`/`EORI to CCR/SR`). Reference tests in Stage 1b name this skip list explicitly.

pub mod ea;
mod ops_arith;
mod ops_flow;
mod ops_logic;
mod ops_move;
mod ops_mul_div;

/// Status Register flags (Motorola M68000PM/AD Sec. 1.2).
pub const SR_CARRY: u16 = 0x0001;
pub const SR_OVERFLOW: u16 = 0x0002;
pub const SR_ZERO: u16 = 0x0004;
pub const SR_NEGATIVE: u16 = 0x0008;
pub const SR_EXTEND: u16 = 0x0010;
pub const SR_SUPERVISOR: u16 = 0x2000;
pub const SR_TRACE: u16 = 0x8000;
const SR_MASK: u16 = 0xA71F;

/// Exception vector numbers (Motorola M68000PM/AD Table 6-1).
pub const VEC_BUS_ERROR: u8 = 2;
pub const VEC_ADDRESS_ERROR: u8 = 3;
pub const VEC_ILLEGAL: u8 = 4;
pub const VEC_ZERO_DIVIDE: u8 = 5;
pub const VEC_CHK: u8 = 6;
pub const VEC_TRAPV: u8 = 7;
pub const VEC_PRIVILEGE: u8 = 8;
pub const VEC_LINE_A: u8 = 10;
pub const VEC_LINE_F: u8 = 11;
pub const VEC_TRAP_BASE: u8 = 32;

/// 24-bit external address mask of the MC68EC000 core.
pub const ADDR_MASK: u32 = 0x00FF_FFFF;

/// Bus access error reported to the CPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusError {
    /// Word or long access at an odd address (triggers Vector 3, 50 cycles).
    AddressError(u32),
    /// Access outside mapped RAM/ROM/MMIO (triggers Vector 2, 50 cycles).
    BusError(u32),
}

/// Initial RAM fill policy for testing clean startup against dirty hardware RAM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryInit {
    Zero,
    Fill(u8),
    Seeded(u64),
}

/// 24-bit big-endian memory and device bus attached to the 68000 CPU.
pub trait Bus {
    fn read_u8(&mut self, addr: u32) -> Result<u8, BusError>;
    fn write_u8(&mut self, addr: u32, val: u8) -> Result<(), BusError>;

    fn read_u16(&mut self, addr: u32) -> Result<u16, BusError> {
        let a = addr & ADDR_MASK;
        if a & 1 != 0 {
            return Err(BusError::AddressError(a));
        }
        let hi = self.read_u8(a)?;
        let lo = self.read_u8(a.wrapping_add(1))?;
        Ok(u16::from_be_bytes([hi, lo]))
    }

    fn read_u32(&mut self, addr: u32) -> Result<u32, BusError> {
        let a = addr & ADDR_MASK;
        if a & 1 != 0 {
            return Err(BusError::AddressError(a));
        }
        let hi = u32::from(self.read_u16(a)?);
        let lo = u32::from(self.read_u16(a.wrapping_add(2))?);
        Ok((hi << 16) | lo)
    }

    fn write_u16(&mut self, addr: u32, val: u16) -> Result<(), BusError> {
        let a = addr & ADDR_MASK;
        if a & 1 != 0 {
            return Err(BusError::AddressError(a));
        }
        let [hi, lo] = val.to_be_bytes();
        self.write_u8(a, hi)?;
        self.write_u8(a.wrapping_add(1), lo)
    }

    fn write_u32(&mut self, addr: u32, val: u32) -> Result<(), BusError> {
        let a = addr & ADDR_MASK;
        if a & 1 != 0 {
            return Err(BusError::AddressError(a));
        }
        self.write_u16(a, (val >> 16) as u16)?;
        self.write_u16(a.wrapping_add(2), val as u16)
    }
}

/// Flat RAM bus with configurable dirty-memory initialization.
#[derive(Clone, Debug)]
pub struct RamBus {
    ram: Vec<u8>,
}

impl RamBus {
    /// Allocates `size` bytes of RAM initialized according to `init`.
    pub fn new(size: usize, init: MemoryInit) -> Self {
        let mut ram = vec![0u8; size];
        match init {
            MemoryInit::Zero => {}
            MemoryInit::Fill(byte) => ram.fill(byte),
            MemoryInit::Seeded(seed) => {
                let mut state = if seed == 0 {
                    0x9E37_79B9_7F4A_7C15
                } else {
                    seed
                };
                for byte in &mut ram {
                    state ^= state >> 12;
                    state ^= state << 25;
                    state ^= state >> 27;
                    let mixed = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
                    *byte = (mixed >> 56) as u8;
                }
            }
        }
        Self { ram }
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.ram
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.ram
    }

    /// Writes a contiguous slice of bytes into RAM starting at `addr`.
    pub fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), BusError> {
        let start = (addr & ADDR_MASK) as usize;
        let end = start
            .checked_add(data.len())
            .ok_or(BusError::BusError(addr))?;
        if end > self.ram.len() {
            return Err(BusError::BusError(addr));
        }
        self.ram[start..end].copy_from_slice(data);
        Ok(())
    }
}

impl Bus for RamBus {
    fn read_u8(&mut self, addr: u32) -> Result<u8, BusError> {
        let idx = (addr & ADDR_MASK) as usize;
        self.ram.get(idx).copied().ok_or(BusError::BusError(addr))
    }

    fn write_u8(&mut self, addr: u32, val: u8) -> Result<(), BusError> {
        let idx = (addr & ADDR_MASK) as usize;
        let slot = self.ram.get_mut(idx).ok_or(BusError::BusError(addr))?;
        *slot = val;
        Ok(())
    }
}

/// Motorola 68000 CPU register file and execution state.
#[derive(Clone, Debug)]
pub struct Cpu {
    pub d: [u32; 8],
    pub a: [u32; 8],
    pub usp: u32,
    pub ssp: u32,
    pub pc: u32,
    pub sr: u16,
    pub cycles: u64,
    pub stopped: bool,
    pub halted: bool,
}

impl Cpu {
    /// Resets the CPU by loading initial SSP from address 0 and initial PC from address 4.
    pub fn reset(bus: &mut impl Bus) -> Result<Self, BusError> {
        let ssp = bus.read_u32(0)?;
        let pc = bus.read_u32(4)? & ADDR_MASK;
        let mut a = [0u32; 8];
        a[7] = ssp;
        Ok(Self {
            d: [0u32; 8],
            a,
            usp: 0,
            ssp,
            pc,
            sr: SR_SUPERVISOR | 0x0700,
            cycles: 0,
            stopped: false,
            halted: false,
        })
    }

    /// Updates SR, swapping `a[7]` between USP and SSP whenever the supervisor bit changes.
    pub fn set_sr(&mut self, next: u16) {
        let was_sup = (self.sr & SR_SUPERVISOR) != 0;
        let now_sup = (next & SR_SUPERVISOR) != 0;
        if was_sup != now_sup {
            if was_sup {
                self.ssp = self.a[7];
                self.a[7] = self.usp;
            } else {
                self.usp = self.a[7];
                self.a[7] = self.ssp;
            }
        }
        self.sr = next & SR_MASK;
    }

    /// Fetches the 16-bit word at `pc` and advances `pc` by 2.
    pub fn fetch_u16(&mut self, bus: &mut impl Bus) -> Result<u16, BusError> {
        let word = bus.read_u16(self.pc)?;
        self.pc = self.pc.wrapping_add(2) & ADDR_MASK;
        Ok(word)
    }

    /// Fetches the 32-bit longword at `pc` and advances `pc` by 4.
    pub fn fetch_u32(&mut self, bus: &mut impl Bus) -> Result<u32, BusError> {
        let val = bus.read_u32(self.pc)?;
        self.pc = self.pc.wrapping_add(4) & ADDR_MASK;
        Ok(val)
    }

    /// Pushes a 16-bit word onto the active stack (`A7`).
    pub fn push_u16(&mut self, bus: &mut impl Bus, val: u16) -> Result<(), BusError> {
        self.a[7] = self.a[7].wrapping_sub(2);
        bus.write_u16(self.a[7], val)
    }

    /// Pushes a 32-bit longword onto the active stack (`A7`).
    pub fn push_u32(&mut self, bus: &mut impl Bus, val: u32) -> Result<(), BusError> {
        self.a[7] = self.a[7].wrapping_sub(4);
        bus.write_u32(self.a[7], val)
    }

    /// Pops a 16-bit word from the active stack (`A7`).
    pub fn pop_u16(&mut self, bus: &mut impl Bus) -> Result<u16, BusError> {
        let val = bus.read_u16(self.a[7])?;
        self.a[7] = self.a[7].wrapping_add(2);
        Ok(val)
    }

    /// Pops a 32-bit longword from the active stack (`A7`).
    pub fn pop_u32(&mut self, bus: &mut impl Bus) -> Result<u32, BusError> {
        let val = bus.read_u32(self.a[7])?;
        self.a[7] = self.a[7].wrapping_add(4);
        Ok(val)
    }

    /// Dispatches a 68000 exception through the program's own vector table (`vector * 4`).
    pub fn raise_exception(&mut self, bus: &mut impl Bus, vector: u8, saved_pc: u32, cycles: u64) {
        let old_sr = self.sr;
        let next_sr = (old_sr | SR_SUPERVISOR) & !SR_TRACE;
        self.set_sr(next_sr);
        let push_ok = self.push_u32(bus, saved_pc).is_ok() && self.push_u16(bus, old_sr).is_ok();
        let handler = bus.read_u32(u32::from(vector) * 4);
        match (push_ok, handler) {
            (true, Ok(addr)) => {
                self.pc = addr & ADDR_MASK;
                self.cycles = self.cycles.wrapping_add(cycles);
            }
            _ => {
                // Double bus/address fault halts the 68000 until reset.
                self.halted = true;
            }
        }
    }

    /// Handles a `BusError` by pushing the 14-byte MC68000 Group 0 frame and dispatching Vector 2 or 3.
    pub fn handle_bus_error(&mut self, bus: &mut impl Bus, err: BusError, fault_pc: u32) {
        let (vector, access_addr) = match err {
            BusError::BusError(addr) => (VEC_BUS_ERROR, addr),
            BusError::AddressError(addr) => (VEC_ADDRESS_ERROR, addr),
        };
        let old_sr = self.sr;
        self.set_sr((old_sr | SR_SUPERVISOR) & !SR_TRACE);
        let ok = self.push_u32(bus, fault_pc).is_ok()
            && self.push_u16(bus, old_sr).is_ok()
            && self.push_u16(bus, 0).is_ok()
            && self.push_u32(bus, access_addr).is_ok()
            && self.push_u16(bus, 0x0015).is_ok();
        match (ok, bus.read_u32(u32::from(vector) * 4)) {
            (true, Ok(addr)) => {
                self.pc = addr & ADDR_MASK;
                self.cycles = self.cycles.wrapping_add(50);
            }
            _ => self.halted = true,
        }
    }

    /// Delivers a hardware interrupt at priority `level` (1..=7) through `vector`.
    /// Returns `true` if accepted (waking the CPU from `STOP` if needed).
    pub fn request_interrupt(&mut self, bus: &mut impl Bus, level: u8, vector: u8) -> bool {
        if self.halted || level == 0 || level > 7 {
            return false;
        }
        let mask = ((self.sr >> 8) & 7) as u8;
        if level != 7 && level <= mask {
            return false;
        }
        self.stopped = false;
        let old_sr = self.sr;
        let next_sr = ((old_sr | SR_SUPERVISOR) & !(SR_TRACE | 0x0700)) | (u16::from(level) << 8);
        self.set_sr(next_sr);
        let push_ok = self.push_u32(bus, self.pc).is_ok() && self.push_u16(bus, old_sr).is_ok();
        match (push_ok, bus.read_u32(u32::from(vector) * 4)) {
            (true, Ok(addr)) => {
                self.pc = addr & ADDR_MASK;
                self.cycles = self.cycles.wrapping_add(44);
                true
            }
            _ => {
                self.halted = true;
                false
            }
        }
    }

    /// Executes one instruction and returns the number of cycles elapsed.
    pub fn step(&mut self, bus: &mut impl Bus) -> u64 {
        if self.halted {
            return 0;
        }
        if self.stopped {
            self.cycles = self.cycles.wrapping_add(4);
            return 4;
        }
        let before = self.cycles;
        let op_pc = self.pc;
        let opcode = match self.fetch_u16(bus) {
            Ok(w) => w,
            Err(err) => {
                self.handle_bus_error(bus, err, op_pc);
                return self.cycles.wrapping_sub(before);
            }
        };
        let res = match opcode >> 12 {
            0 if (opcode & 0x0100) != 0 && ((opcode >> 3) & 7) != 1 => {
                self.exec_bit_op(bus, opcode, true)
            }
            0 if (opcode & 0xFF00) == 0x0800 => self.exec_bit_op(bus, opcode, false),
            0 if matches!((opcode >> 8) & 0xF, 0x0 | 0x2 | 0xA) => self.exec_imm_logic(bus, opcode),
            0 if matches!((opcode >> 8) & 0xF, 0x4 | 0x6) => self.exec_addi_subi(bus, opcode),
            0 if ((opcode >> 8) & 0xF) == 0xC => self.exec_cmpi(bus, opcode),
            1..=3 => self.exec_move(bus, opcode),
            4 if (opcode & 0x01C0) == 0x01C0 => self.exec_lea(bus, opcode),
            4 if (opcode & 0xFFC0) == 0x4840 => self.exec_swap_or_pea(bus, opcode),
            4 if matches!((opcode >> 8) & 0xF, 0x2 | 0x6 | 0xA) && (opcode & 0x00C0) != 0x00C0 => {
                self.exec_unary_logic(bus, opcode)
            }
            4 if (opcode & 0xFFB8) == 0x4880
                || ((opcode & 0xFB00) == 0x4000 && (opcode & 0x00C0) != 0x00C0) =>
            {
                self.exec_neg_or_ext(bus, opcode)
            }
            4 if (opcode & 0xFB80) == 0x4880 && ((opcode >> 3) & 7) >= 2 => {
                self.exec_movem(bus, opcode)
            }
            4 if (opcode & 0xFF00) == 0x4E00 => self.exec_4e(bus, opcode, op_pc),
            5 if (opcode & 0x00C0) == 0x00C0 => self.exec_dbcc_or_scc(bus, opcode),
            5 => self.exec_addq_subq(bus, opcode),
            6 => self.exec_bcc(bus, opcode),
            7 => Ok(self.exec_moveq(opcode)),
            8 if (opcode & 0x00C0) == 0x00C0 => self.exec_mul_div(bus, opcode, op_pc, true),
            8 => self.exec_reg_logic(bus, opcode, 0),
            9 => self.exec_add_sub(bus, opcode, true),
            0xA | 0xF => Ok(Some(self.exec_line_trap(bus, opcode, op_pc))),
            0xB if (opcode & 0x0100) != 0 && (opcode & 0x00C0) != 0x00C0 => {
                self.exec_reg_logic(bus, opcode, 2)
            }
            0xB => self.exec_cmp(bus, opcode),
            0xC if (opcode & 0x00C0) == 0x00C0 => self.exec_mul_div(bus, opcode, op_pc, false),
            0xC if matches!(opcode & 0x01F8, 0x0140 | 0x0148 | 0x0188) => Ok(self.exec_exg(opcode)),
            0xC => self.exec_reg_logic(bus, opcode, 1),
            0xD => self.exec_add_sub(bus, opcode, false),
            0xE if (opcode & 0x00C0) != 0x00C0 => Ok(self.exec_shift(opcode)),
            _ => Ok(None),
        };
        match res {
            Ok(Some(cyc)) => self.cycles = self.cycles.wrapping_add(cyc),
            Ok(None) => self.raise_exception(bus, VEC_ILLEGAL, op_pc, 34),
            Err(err) => self.handle_bus_error(bus, err, op_pc),
        }
        self.cycles.wrapping_sub(before)
    }
}
