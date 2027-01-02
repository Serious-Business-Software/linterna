//! WDC 65C816 microprocessor core supporting 6502 Emulation Mode (`E=1`) and full 8/16-bit Native Mode (`E=0`).

use anyhow::{Result, bail};

pub const FLAG_C: u8 = 0x01;
pub const FLAG_Z: u8 = 0x02;
pub const FLAG_I: u8 = 0x04;
pub const FLAG_D: u8 = 0x08;
pub const FLAG_X: u8 = 0x10;
pub const FLAG_M: u8 = 0x20;
pub const FLAG_V: u8 = 0x40;
pub const FLAG_N: u8 = 0x80;

/// 24-bit Super NES memory & I/O bus interface driven by [`Cpu65816`].
pub trait Bus65816 {
    fn read8(&mut self, addr24: u32) -> u8;
    fn write8(&mut self, addr24: u32, val: u8);

    /// Passes CPU cycles in which the CPU does not use the bus.
    fn idle(&mut self, _cycles: u64) {}

    fn read16_linear(&mut self, addr24: u32) -> u16 {
        let lo = self.read8(addr24 & 0xFF_FFFF);
        let hi = self.read8((addr24.wrapping_add(1)) & 0xFF_FFFF);
        u16::from_le_bytes([lo, hi])
    }

    fn write16_linear(&mut self, addr24: u32, val: u16) {
        let [lo, hi] = val.to_le_bytes();
        self.write8(addr24 & 0xFF_FFFF, lo);
        self.write8((addr24.wrapping_add(1)) & 0xFF_FFFF, hi);
    }

    fn read16_bank0(&mut self, addr16: u16) -> u16 {
        let lo = self.read8(u32::from(addr16));
        let hi = self.read8(u32::from(addr16.wrapping_add(1)));
        u16::from_le_bytes([lo, hi])
    }

    fn write16_bank0(&mut self, addr16: u16, val: u16) {
        let [lo, hi] = val.to_le_bytes();
        self.write8(u32::from(addr16), lo);
        self.write8(u32::from(addr16.wrapping_add(1)), hi);
    }
}

/// WDC 65C816 CPU state.
#[derive(Clone, Debug)]
pub struct Cpu65816 {
    /// 16-bit full accumulator (`C` = `B:A`).
    pub c: u16,
    /// 16-bit index X.
    pub x: u16,
    /// 16-bit index Y.
    pub y: u16,
    /// 16-bit stack pointer.
    pub s: u16,
    /// 16-bit direct page base.
    pub d: u16,
    /// 16-bit program counter.
    pub pc: u16,
    /// 8-bit program bank register (`K` / `PBR`).
    pub pbr: u8,
    /// 8-bit data bank register (`B` / `DBR`).
    pub dbr: u8,
    /// Processor status flags (`NVMXDIZC`).
    pub p: u8,
    /// 6502 emulation mode flag (`true` at hardware reset).
    pub emulation: bool,
    /// Halted on `WAI` waiting for NMI/IRQ.
    pub waiting: bool,
    /// Stopped on `STP`.
    pub stopped: bool,
    /// The opcode of the instruction that runs now.
    op: u8,
}

/// The cycles of instruction `op` in which the CPU does not use the bus, without those that depend on the address, the
/// width of the registers or a branch.
fn internal_cycles(op: u8) -> u64 {
    match op {
        // XBA, WAI, STP, PLA, PLX, PLY, PLP, PLB, PLD, RTL, RTI, (sr,S),Y and read-modify-write with an index
        0xEB | 0xCB | 0xDB | 0x68 | 0xFA | 0x7A | 0x28 | 0xAB | 0x2B | 0x6B | 0x40 => 2,
        0x13 | 0x33 | 0x53 | 0x73 | 0x93 | 0xB3 | 0xD3 | 0xF3 | 0x54 | 0x44 => 2,
        0x16 | 0x36 | 0x56 | 0x76 | 0xD6 | 0xF6 | 0x1E | 0x3E | 0x5E | 0x7E | 0xDE | 0xFE => 2,
        0x60 => 3, // RTS
        // One byte, no memory: flags, transfers, INC, DEC and shifts of a register, NOP, XCE
        0x18 | 0x38 | 0x58 | 0x78 | 0xB8 | 0xD8 | 0xF8 | 0xFB | 0xEA => 1,
        0xAA | 0xA8 | 0x8A | 0x98 | 0xBA | 0x9A | 0x9B | 0xBB | 0x5B | 0x7B | 0x1B | 0x3B => 1,
        0x1A | 0x3A | 0xE8 | 0xCA | 0xC8 | 0x88 | 0x0A | 0x4A | 0x2A | 0x6A => 1,
        // REP, SEP, pushes, PER, BRL, JSR, JSL, JMP (abs,X), JSR (abs,X)
        0xC2 | 0xE2 | 0x48 | 0xDA | 0x5A | 0x08 | 0x8B | 0x0B | 0x4B | 0x62 | 0x82 => 1,
        0x20 | 0x22 | 0x7C | 0xFC => 1,
        // dp,X, dp,Y, (dp,X) and sr,S
        0x15 | 0x35 | 0x55 | 0x75 | 0x95 | 0xB5 | 0xD5 | 0xF5 | 0x34 | 0x74 | 0x94 | 0xB4 => 1,
        0x96 | 0xB6 | 0x01 | 0x21 | 0x41 | 0x61 | 0x81 | 0xA1 | 0xC1 | 0xE1 => 1,
        0x03 | 0x23 | 0x43 | 0x63 | 0x83 | 0xA3 | 0xC3 | 0xE3 => 1,
        // Read-modify-write without an index
        0x06 | 0x26 | 0x46 | 0x66 | 0xC6 | 0xE6 | 0x04 | 0x14 => 1,
        0x0E | 0x2E | 0x4E | 0x6E | 0xCE | 0xEE | 0x0C | 0x1C => 1,
        _ => 0,
    }
}

impl Default for Cpu65816 {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu65816 {
    pub fn new() -> Cpu65816 {
        Cpu65816 {
            c: 0,
            x: 0,
            y: 0,
            s: 0x01FF,
            d: 0,
            pc: 0,
            pbr: 0,
            dbr: 0,
            p: FLAG_M | FLAG_X | FLAG_I | FLAG_Z,
            emulation: true,
            waiting: false,
            stopped: false,
            op: 0,
        }
    }

    pub fn emulation_mode(&self) -> bool {
        self.emulation
    }

    pub fn m_is_8bit(&self) -> bool {
        self.emulation || (self.p & FLAG_M) != 0
    }

    pub fn x_is_8bit(&self) -> bool {
        self.emulation || (self.p & FLAG_X) != 0
    }

    fn enforce_widths(&mut self) {
        if self.emulation {
            self.p |= FLAG_M | FLAG_X;
            self.s = 0x0100 | (self.s & 0x00FF);
        }
        if self.x_is_8bit() {
            self.x &= 0x00FF;
            self.y &= 0x00FF;
        }
    }

    /// Cold reset: enters 6502 emulation mode (`E=1`) and loads `PC` from `$00:FFFC`.
    pub fn reset(&mut self, bus: &mut dyn Bus65816) {
        self.emulation = true;
        self.pbr = 0;
        self.dbr = 0;
        self.d = 0;
        self.s = 0x01FF;
        self.p = FLAG_M | FLAG_X | FLAG_I;
        self.waiting = false;
        self.stopped = false;
        self.pc = bus.read16_bank0(0xFFFC);
    }

    /// Triggers a hardware Non-Maskable Interrupt (`NMI`), waking `WAI` and vectoring through `$00:FFEA` (native)
    /// or `$00:FFFA` (emulation).
    pub fn trigger_nmi(&mut self, bus: &mut dyn Bus65816) {
        self.waiting = false;
        bus.idle(2);
        self.interrupt(bus, self.p & !0x10, 0xFFFA, 0xFFEA);
    }

    /// Saves where the CPU is and goes to the address at the vector of its mode.
    fn interrupt(&mut self, bus: &mut dyn Bus65816, emulation_p: u8, emulation: u16, native: u16) {
        if !self.emulation {
            self.push8(bus, self.pbr);
        }
        self.push16(bus, self.pc);
        let (p, vector) = if self.emulation {
            (emulation_p, emulation)
        } else {
            (self.p, native)
        };
        self.push8(bus, p);
        self.p = (self.p | FLAG_I) & !FLAG_D;
        self.pbr = 0;
        self.pc = bus.read16_bank0(vector);
    }

    fn fetch8(&mut self, bus: &mut dyn Bus65816) -> u8 {
        let addr = (u32::from(self.pbr) << 16) | u32::from(self.pc);
        let v = bus.read8(addr);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    fn fetch16(&mut self, bus: &mut dyn Bus65816) -> u16 {
        let lo = self.fetch8(bus);
        let hi = self.fetch8(bus);
        u16::from_le_bytes([lo, hi])
    }

    fn fetch24(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let lo = u32::from(self.fetch8(bus));
        let hi = u32::from(self.fetch8(bus));
        let bank = u32::from(self.fetch8(bus));
        lo | (hi << 8) | (bank << 16)
    }

    fn push8(&mut self, bus: &mut dyn Bus65816, val: u8) {
        bus.write8(u32::from(self.s), val);
        if self.emulation {
            self.s = 0x0100 | (self.s.wrapping_sub(1) & 0x00FF);
        } else {
            self.s = self.s.wrapping_sub(1);
        }
    }

    fn pull8(&mut self, bus: &mut dyn Bus65816) -> u8 {
        if self.emulation {
            self.s = 0x0100 | (self.s.wrapping_add(1) & 0x00FF);
        } else {
            self.s = self.s.wrapping_add(1);
        }
        bus.read8(u32::from(self.s))
    }

    fn push16(&mut self, bus: &mut dyn Bus65816, val: u16) {
        let [lo, hi] = val.to_le_bytes();
        self.push8(bus, hi);
        self.push8(bus, lo);
    }

    fn pull16(&mut self, bus: &mut dyn Bus65816) -> u16 {
        let lo = self.pull8(bus);
        let hi = self.pull8(bus);
        u16::from_le_bytes([lo, hi])
    }

    fn set_nz8(&mut self, val: u8) {
        self.p &= !(FLAG_N | FLAG_Z);
        if val == 0 {
            self.p |= FLAG_Z;
        }
        if (val & 0x80) != 0 {
            self.p |= FLAG_N;
        }
    }

    fn set_nz16(&mut self, val: u16) {
        self.p &= !(FLAG_N | FLAG_Z);
        if val == 0 {
            self.p |= FLAG_Z;
        }
        if (val & 0x8000) != 0 {
            self.p |= FLAG_N;
        }
    }

    fn set_a(&mut self, val: u16) {
        if self.m_is_8bit() {
            self.c = (self.c & 0xFF00) | (val & 0x00FF);
            self.set_nz8(val as u8);
        } else {
            self.c = val;
            self.set_nz16(val);
        }
    }

    // Addressing mode helpers returning 24-bit linear bus addresses:
    /// The direct page offset of the instruction. A direct page that does not start at a page costs a cycle.
    fn fetch_dp(&mut self, bus: &mut dyn Bus65816) -> u8 {
        bus.idle(u64::from(self.d & 0xFF != 0));
        self.fetch8(bus)
    }

    /// `base + index`, which costs a cycle when the index is 16 bits wide, the address is in another page than `base`
    /// or the instruction writes. Read-modify-write has that cycle in [`internal_cycles`].
    fn indexed(&self, bus: &mut dyn Bus65816, base: u32, index: u16) -> u32 {
        let address = (base + u32::from(index)) & 0xFF_FFFF;
        let writes = matches!(self.op, 0x9D | 0x99 | 0x9E | 0x91);
        let modifies = self.op & 0x0F == 0x0E && self.op != 0xBE && self.op != 0x9E;
        let costs = !self.x_is_8bit() || base & 0xFF00 != address & 0xFF00 || writes;
        bus.idle(u64::from(costs && !modifies));
        address
    }

    fn addr_dp(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let off = u16::from(self.fetch_dp(bus));
        u32::from(self.d.wrapping_add(off))
    }

    fn addr_dp_x(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let off = u16::from(self.fetch_dp(bus));
        u32::from(self.d.wrapping_add(off).wrapping_add(self.x))
    }

    fn addr_dp_y(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let off = u16::from(self.fetch_dp(bus));
        u32::from(self.d.wrapping_add(off).wrapping_add(self.y))
    }

    fn addr_dp_ind(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let dp = self.d.wrapping_add(u16::from(self.fetch_dp(bus)));
        let ptr = bus.read16_bank0(dp);
        (u32::from(self.dbr) << 16) | u32::from(ptr)
    }

    fn addr_dp_x_ind(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let dp = self
            .d
            .wrapping_add(u16::from(self.fetch_dp(bus)))
            .wrapping_add(self.x);
        let ptr = bus.read16_bank0(dp);
        (u32::from(self.dbr) << 16) | u32::from(ptr)
    }

    fn addr_dp_ind_y(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let dp = self.d.wrapping_add(u16::from(self.fetch_dp(bus)));
        let ptr = bus.read16_bank0(dp);
        self.indexed(bus, (u32::from(self.dbr) << 16) + u32::from(ptr), self.y)
    }

    fn addr_dp_ind_long(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let dp = self.d.wrapping_add(u16::from(self.fetch_dp(bus)));
        let lo = u32::from(bus.read8(u32::from(dp)));
        let hi = u32::from(bus.read8(u32::from(dp.wrapping_add(1))));
        let bank = u32::from(bus.read8(u32::from(dp.wrapping_add(2))));
        lo | (hi << 8) | (bank << 16)
    }

    fn addr_dp_ind_long_y(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let base = self.addr_dp_ind_long(bus);
        (base + u32::from(self.y)) & 0xFF_FFFF
    }

    fn addr_abs(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let a = self.fetch16(bus);
        (u32::from(self.dbr) << 16) | u32::from(a)
    }

    fn addr_abs_x(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let a = self.fetch16(bus);
        self.indexed(bus, (u32::from(self.dbr) << 16) + u32::from(a), self.x)
    }

    fn addr_abs_y(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let a = self.fetch16(bus);
        self.indexed(bus, (u32::from(self.dbr) << 16) + u32::from(a), self.y)
    }

    fn addr_long(&mut self, bus: &mut dyn Bus65816) -> u32 {
        self.fetch24(bus)
    }

    fn addr_long_x(&mut self, bus: &mut dyn Bus65816) -> u32 {
        (self.fetch24(bus) + u32::from(self.x)) & 0xFF_FFFF
    }

    fn addr_sr(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let off = u16::from(self.fetch8(bus));
        u32::from(self.s.wrapping_add(off))
    }

    fn addr_sr_ind_y(&mut self, bus: &mut dyn Bus65816) -> u32 {
        let ptr_addr = self.s.wrapping_add(u16::from(self.fetch8(bus)));
        let ptr = bus.read16_bank0(ptr_addr);
        ((u32::from(self.dbr) << 16) + u32::from(ptr) + u32::from(self.y)) & 0xFF_FFFF
    }

    fn read_m(&self, bus: &mut dyn Bus65816, addr24: u32) -> u16 {
        if self.m_is_8bit() {
            u16::from(bus.read8(addr24))
        } else {
            bus.read16_linear(addr24)
        }
    }

    fn write_m(&self, bus: &mut dyn Bus65816, addr24: u32, val: u16) {
        if self.m_is_8bit() {
            bus.write8(addr24, val as u8);
        } else {
            bus.write16_linear(addr24, val);
        }
    }

    fn fetch_imm_m(&mut self, bus: &mut dyn Bus65816) -> u16 {
        if self.m_is_8bit() {
            u16::from(self.fetch8(bus))
        } else {
            self.fetch16(bus)
        }
    }

    fn fetch_imm_x(&mut self, bus: &mut dyn Bus65816) -> u16 {
        if self.x_is_8bit() {
            u16::from(self.fetch8(bus))
        } else {
            self.fetch16(bus)
        }
    }

    fn read_x_sized(&self, bus: &mut dyn Bus65816, addr24: u32) -> u16 {
        if self.x_is_8bit() {
            u16::from(bus.read8(addr24))
        } else {
            bus.read16_linear(addr24)
        }
    }

    fn alu_adc(&mut self, rhs: u16) {
        let carry = u32::from(self.p & FLAG_C);
        if self.m_is_8bit() {
            let a = u32::from(self.c & 0xFF);
            let b = u32::from(rhs & 0xFF);
            let sum = a + b + carry;
            let res = (sum & 0xFF) as u8;
            let overflow = ((!(a ^ b) & (a ^ sum)) & 0x80) != 0;
            self.p &= !(FLAG_C | FLAG_V);
            if sum > 0xFF {
                self.p |= FLAG_C;
            }
            if overflow {
                self.p |= FLAG_V;
            }
            self.c = (self.c & 0xFF00) | u16::from(res);
            self.set_nz8(res);
        } else {
            let a = u32::from(self.c);
            let b = u32::from(rhs);
            let sum = a + b + carry;
            let res = (sum & 0xFFFF) as u16;
            let overflow = ((!(a ^ b) & (a ^ sum)) & 0x8000) != 0;
            self.p &= !(FLAG_C | FLAG_V);
            if sum > 0xFFFF {
                self.p |= FLAG_C;
            }
            if overflow {
                self.p |= FLAG_V;
            }
            self.c = res;
            self.set_nz16(res);
        }
    }

    fn alu_sbc(&mut self, rhs: u16) {
        if self.m_is_8bit() {
            self.alu_adc((!rhs) & 0x00FF);
        } else {
            self.alu_adc(!rhs);
        }
    }

    fn alu_cmp_m(&mut self, rhs: u16) {
        if self.m_is_8bit() {
            let a = (self.c & 0xFF) as u8;
            let b = (rhs & 0xFF) as u8;
            self.p = (self.p & !FLAG_C) | if a >= b { FLAG_C } else { 0 };
            self.set_nz8(a.wrapping_sub(b));
        } else {
            let a = self.c;
            self.p = (self.p & !FLAG_C) | if a >= rhs { FLAG_C } else { 0 };
            self.set_nz16(a.wrapping_sub(rhs));
        }
    }

    fn alu_cmp_idx(&mut self, lhs: u16, rhs: u16) {
        if self.x_is_8bit() {
            let a = (lhs & 0xFF) as u8;
            let b = (rhs & 0xFF) as u8;
            self.p = (self.p & !FLAG_C) | if a >= b { FLAG_C } else { 0 };
            self.set_nz8(a.wrapping_sub(b));
        } else {
            self.p = (self.p & !FLAG_C) | if lhs >= rhs { FLAG_C } else { 0 };
            self.set_nz16(lhs.wrapping_sub(rhs));
        }
    }

    fn alu_bit(&mut self, rhs: u16, immediate: bool) {
        if self.m_is_8bit() {
            let res = (self.c as u8) & (rhs as u8);
            self.p = (self.p & !FLAG_Z) | if res == 0 { FLAG_Z } else { 0 };
            if !immediate {
                self.p = (self.p & !(FLAG_N | FLAG_V)) | ((rhs as u8) & (FLAG_N | FLAG_V));
            }
        } else {
            let res = self.c & rhs;
            self.p = (self.p & !FLAG_Z) | if res == 0 { FLAG_Z } else { 0 };
            if !immediate {
                self.p = (self.p & !(FLAG_N | FLAG_V))
                    | (if (rhs & 0x8000) != 0 { FLAG_N } else { 0 })
                    | (if (rhs & 0x4000) != 0 { FLAG_V } else { 0 });
            }
        }
    }

    fn rmw_inc(&mut self, bus: &mut dyn Bus65816, addr: u32, delta: i16) {
        if self.m_is_8bit() {
            let v = (bus.read8(addr) as i16).wrapping_add(delta) as u8;
            bus.write8(addr, v);
            self.set_nz8(v);
        } else {
            let v = (bus.read16_linear(addr) as i16).wrapping_add(delta) as u16;
            bus.write16_linear(addr, v);
            self.set_nz16(v);
        }
    }

    fn shift_val(&mut self, v: u16, kind: ShiftKind) -> u16 {
        let old_c = (self.p & FLAG_C) != 0;
        self.p &= !FLAG_C;
        if self.m_is_8bit() {
            let b = v as u8;
            let (out, c) = match kind {
                ShiftKind::Asl => (b << 1, (b & 0x80) != 0),
                ShiftKind::Lsr => (b >> 1, (b & 0x01) != 0),
                ShiftKind::Rol => ((b << 1) | u8::from(old_c), (b & 0x80) != 0),
                ShiftKind::Ror => ((b >> 1) | (if old_c { 0x80 } else { 0 }), (b & 0x01) != 0),
            };
            if c {
                self.p |= FLAG_C;
            }
            self.set_nz8(out);
            u16::from(out)
        } else {
            let (out, c) = match kind {
                ShiftKind::Asl => (v << 1, (v & 0x8000) != 0),
                ShiftKind::Lsr => (v >> 1, (v & 0x0001) != 0),
                ShiftKind::Rol => ((v << 1) | u16::from(old_c), (v & 0x8000) != 0),
                ShiftKind::Ror => (
                    (v >> 1) | (if old_c { 0x8000 } else { 0 }),
                    (v & 0x0001) != 0,
                ),
            };
            if c {
                self.p |= FLAG_C;
            }
            self.set_nz16(out);
            out
        }
    }

    fn branch_rel8(&mut self, bus: &mut dyn Bus65816, cond: bool) {
        let rel = self.fetch8(bus) as i8;
        if cond {
            bus.idle(1);
            self.pc = self.pc.wrapping_add(rel as i16 as u16);
        }
    }

    /// One byte of a block move. The instruction runs again for the next byte, so that an NMI can come in between.
    fn move_byte(&mut self, bus: &mut dyn Bus65816, step: u16) {
        let dst_bank = self.fetch8(bus);
        let src_bank = self.fetch8(bus);
        self.dbr = dst_bank;
        let byte = bus.read8((u32::from(src_bank) << 16) | u32::from(self.x));
        bus.write8((u32::from(dst_bank) << 16) | u32::from(self.y), byte);
        self.x = self.x.wrapping_add(step);
        self.y = self.y.wrapping_add(step);
        self.enforce_widths();
        if self.c != 0 {
            self.pc = self.pc.wrapping_sub(3);
        }
        self.c = self.c.wrapping_sub(1);
    }

    /// Executes one WDC 65C816 instruction.
    pub fn step(&mut self, bus: &mut dyn Bus65816) -> Result<()> {
        if self.waiting || self.stopped {
            return Ok(());
        }
        let op_pc = self.pc;
        let op_pbr = self.pbr;
        let op = self.fetch8(bus);
        self.op = op;
        bus.idle(internal_cycles(op));

        match op {
            0xEA => {} // NOP
            0x42 => {
                let _ = self.fetch8(bus); // WDM
            }
            0xCB => self.waiting = true, // WAI
            0xDB => self.stopped = true, // STP

            // Flag controls & XCE
            0x18 => self.p &= !FLAG_C, // CLC
            0x38 => self.p |= FLAG_C,  // SEC
            0x58 => self.p &= !FLAG_I, // CLI
            0x78 => self.p |= FLAG_I,  // SEI
            0xB8 => self.p &= !FLAG_V, // CLV
            0xD8 => self.p &= !FLAG_D, // CLD
            0xF8 => self.p |= FLAG_D,  // SED
            0xFB => {
                // XCE: exchange Carry and Emulation flags
                let old_c = (self.p & FLAG_C) != 0;
                if self.emulation {
                    self.p |= FLAG_C;
                } else {
                    self.p &= !FLAG_C;
                }
                self.emulation = old_c;
                self.enforce_widths();
            }
            0xC2 => {
                // REP #imm
                let mask = self.fetch8(bus);
                self.p &= !mask;
                self.enforce_widths();
            }
            0xE2 => {
                // SEP #imm
                let mask = self.fetch8(bus);
                self.p |= mask;
                self.enforce_widths();
            }

            // Register transfers
            0xAA => {
                // TAX
                if self.x_is_8bit() {
                    self.x = self.c & 0x00FF;
                    self.set_nz8(self.x as u8);
                } else {
                    self.x = self.c;
                    self.set_nz16(self.x);
                }
            }
            0xA8 => {
                // TAY
                if self.x_is_8bit() {
                    self.y = self.c & 0x00FF;
                    self.set_nz8(self.y as u8);
                } else {
                    self.y = self.c;
                    self.set_nz16(self.y);
                }
            }
            0x8A => self.set_a(self.x), // TXA
            0x98 => self.set_a(self.y), // TYA
            0xBA => {
                // TSX
                if self.x_is_8bit() {
                    self.x = self.s & 0x00FF;
                    self.set_nz8(self.x as u8);
                } else {
                    self.x = self.s;
                    self.set_nz16(self.x);
                }
            }
            0x9A => {
                // TXS
                self.s = self.x;
                self.enforce_widths();
            }
            0x9B => {
                // TXY
                self.y = self.x;
                if self.x_is_8bit() {
                    self.set_nz8(self.y as u8);
                } else {
                    self.set_nz16(self.y);
                }
            }
            0xBB => {
                // TYX
                self.x = self.y;
                if self.x_is_8bit() {
                    self.set_nz8(self.x as u8);
                } else {
                    self.set_nz16(self.x);
                }
            }
            0x5B => {
                // TCD
                self.d = self.c;
                self.set_nz16(self.d);
            }
            0x7B => {
                // TDC
                self.c = self.d;
                self.set_nz16(self.c);
            }
            0x1B => {
                // TCS
                self.s = self.c;
                self.enforce_widths();
            }
            0x3B => {
                // TSC
                self.c = self.s;
                self.set_nz16(self.c);
            }
            0xEB => {
                // XBA (always swaps B and A, sets N/Z on new low byte A!)
                self.c = self.c.swap_bytes();
                self.set_nz8(self.c as u8);
            }

            // Stack push/pull
            0x48 => {
                if self.m_is_8bit() {
                    self.push8(bus, self.c as u8);
                } else {
                    self.push16(bus, self.c);
                }
            }
            0x68 => {
                let v = if self.m_is_8bit() {
                    u16::from(self.pull8(bus))
                } else {
                    self.pull16(bus)
                };
                self.set_a(v);
            }
            0xDA => {
                if self.x_is_8bit() {
                    self.push8(bus, self.x as u8);
                } else {
                    self.push16(bus, self.x);
                }
            }
            0xFA => {
                if self.x_is_8bit() {
                    self.x = u16::from(self.pull8(bus));
                    self.set_nz8(self.x as u8);
                } else {
                    self.x = self.pull16(bus);
                    self.set_nz16(self.x);
                }
            }
            0x5A => {
                if self.x_is_8bit() {
                    self.push8(bus, self.y as u8);
                } else {
                    self.push16(bus, self.y);
                }
            }
            0x7A => {
                if self.x_is_8bit() {
                    self.y = u16::from(self.pull8(bus));
                    self.set_nz8(self.y as u8);
                } else {
                    self.y = self.pull16(bus);
                    self.set_nz16(self.y);
                }
            }
            0x08 => self.push8(bus, self.p), // PHP
            0x28 => {
                self.p = self.pull8(bus); // PLP
                self.enforce_widths();
            }
            0x8B => self.push8(bus, self.dbr), // PHB
            0xAB => {
                self.dbr = self.pull8(bus); // PLB
                self.set_nz8(self.dbr);
            }
            0x0B => self.push16(bus, self.d), // PHD
            0x2B => {
                self.d = self.pull16(bus); // PLD
                self.set_nz16(self.d);
            }
            0x4B => self.push8(bus, self.pbr), // PHK
            0xF4 => {
                let val = self.fetch16(bus); // PEA
                self.push16(bus, val);
            }
            0xD4 => {
                let dp = self.d.wrapping_add(u16::from(self.fetch_dp(bus))); // PEI
                let val = bus.read16_bank0(dp);
                self.push16(bus, val);
            }
            0x62 => {
                let rel = self.fetch16(bus); // PER
                let val = self.pc.wrapping_add(rel);
                self.push16(bus, val);
            }

            // Branches
            0x80 => self.branch_rel8(bus, true), // BRA
            0x82 => {
                let rel = self.fetch16(bus); // BRL
                self.pc = self.pc.wrapping_add(rel);
            }
            0x90 => self.branch_rel8(bus, (self.p & FLAG_C) == 0), // BCC
            0xB0 => self.branch_rel8(bus, (self.p & FLAG_C) != 0), // BCS
            0xF0 => self.branch_rel8(bus, (self.p & FLAG_Z) != 0), // BEQ
            0xD0 => self.branch_rel8(bus, (self.p & FLAG_Z) == 0), // BNE
            0x30 => self.branch_rel8(bus, (self.p & FLAG_N) != 0), // BMI
            0x10 => self.branch_rel8(bus, (self.p & FLAG_N) == 0), // BPL
            0x50 => self.branch_rel8(bus, (self.p & FLAG_V) == 0), // BVC
            0x70 => self.branch_rel8(bus, (self.p & FLAG_V) != 0), // BVS

            // Jumps & Subroutines
            0x4C => self.pc = self.fetch16(bus), // JMP abs
            0x5C => {
                // JML long
                let dest = self.fetch24(bus);
                self.pc = (dest & 0xFFFF) as u16;
                self.pbr = ((dest >> 16) & 0xFF) as u8;
            }
            0x6C => {
                // JMP (abs) (reads pointer from Bank 0)
                let ptr = self.fetch16(bus);
                self.pc = bus.read16_bank0(ptr);
            }
            0x7C => {
                // JMP (abs,X) (reads pointer from current PBR)
                let ptr = self.fetch16(bus).wrapping_add(self.x);
                let addr = (u32::from(self.pbr) << 16) | u32::from(ptr);
                self.pc = bus.read16_linear(addr);
            }
            0xDC => {
                // JML [abs] (reads 24-bit pointer from Bank 0)
                let ptr = self.fetch16(bus);
                let lo = u32::from(bus.read8(u32::from(ptr)));
                let hi = u32::from(bus.read8(u32::from(ptr.wrapping_add(1))));
                let bank = u32::from(bus.read8(u32::from(ptr.wrapping_add(2))));
                self.pc = (lo | (hi << 8)) as u16;
                self.pbr = bank as u8;
            }
            0x20 => {
                // JSR abs
                let target = self.fetch16(bus);
                self.push16(bus, self.pc.wrapping_sub(1));
                self.pc = target;
            }
            0xFC => {
                // JSR (abs,X)
                let ptr = self.fetch16(bus).wrapping_add(self.x);
                self.push16(bus, self.pc.wrapping_sub(1));
                let addr = (u32::from(self.pbr) << 16) | u32::from(ptr);
                self.pc = bus.read16_linear(addr);
            }
            0x22 => {
                // JSL long
                let dest = self.fetch24(bus);
                self.push8(bus, self.pbr);
                self.push16(bus, self.pc.wrapping_sub(1));
                self.pc = (dest & 0xFFFF) as u16;
                self.pbr = ((dest >> 16) & 0xFF) as u8;
            }
            0x60 => {
                // RTS
                self.pc = self.pull16(bus).wrapping_add(1);
            }
            0x6B => {
                // RTL
                self.pc = self.pull16(bus).wrapping_add(1);
                self.pbr = self.pull8(bus);
            }
            0x40 => {
                // RTI
                self.p = self.pull8(bus);
                self.pc = self.pull16(bus);
                if !self.emulation {
                    self.pbr = self.pull8(bus);
                }
                self.enforce_widths();
            }

            // LDA
            0xA9 => {
                let v = self.fetch_imm_m(bus);
                self.set_a(v);
            }
            0xA5 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xB5 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xB2 => {
                let a = self.addr_dp_ind(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xA1 => {
                let a = self.addr_dp_x_ind(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xB1 => {
                let a = self.addr_dp_ind_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xA7 => {
                let a = self.addr_dp_ind_long(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xB7 => {
                let a = self.addr_dp_ind_long_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xAD => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xBD => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xB9 => {
                let a = self.addr_abs_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xAF => {
                let a = self.addr_long(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xBF => {
                let a = self.addr_long_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xA3 => {
                let a = self.addr_sr(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }
            0xB3 => {
                let a = self.addr_sr_ind_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(v);
            }

            // STA
            0x85 => {
                let a = self.addr_dp(bus);
                self.write_m(bus, a, self.c);
            }
            0x95 => {
                let a = self.addr_dp_x(bus);
                self.write_m(bus, a, self.c);
            }
            0x92 => {
                let a = self.addr_dp_ind(bus);
                self.write_m(bus, a, self.c);
            }
            0x81 => {
                let a = self.addr_dp_x_ind(bus);
                self.write_m(bus, a, self.c);
            }
            0x91 => {
                let a = self.addr_dp_ind_y(bus);
                self.write_m(bus, a, self.c);
            }
            0x87 => {
                let a = self.addr_dp_ind_long(bus);
                self.write_m(bus, a, self.c);
            }
            0x97 => {
                let a = self.addr_dp_ind_long_y(bus);
                self.write_m(bus, a, self.c);
            }
            0x8D => {
                let a = self.addr_abs(bus);
                self.write_m(bus, a, self.c);
            }
            0x9D => {
                let a = self.addr_abs_x(bus);
                self.write_m(bus, a, self.c);
            }
            0x99 => {
                let a = self.addr_abs_y(bus);
                self.write_m(bus, a, self.c);
            }
            0x8F => {
                let a = self.addr_long(bus);
                self.write_m(bus, a, self.c);
            }
            0x9F => {
                let a = self.addr_long_x(bus);
                self.write_m(bus, a, self.c);
            }
            0x83 => {
                let a = self.addr_sr(bus);
                self.write_m(bus, a, self.c);
            }
            0x93 => {
                let a = self.addr_sr_ind_y(bus);
                self.write_m(bus, a, self.c);
            }

            // LDX / LDY
            0xA2 => {
                let v = self.fetch_imm_x(bus);
                self.x = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }
            0xA6 => {
                let a = self.addr_dp(bus);
                let v = self.read_x_sized(bus, a);
                self.x = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }
            0xB6 => {
                let a = self.addr_dp_y(bus);
                let v = self.read_x_sized(bus, a);
                self.x = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }
            0xAE => {
                let a = self.addr_abs(bus);
                let v = self.read_x_sized(bus, a);
                self.x = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }
            0xBE => {
                let a = self.addr_abs_y(bus);
                let v = self.read_x_sized(bus, a);
                self.x = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }

            0xA0 => {
                let v = self.fetch_imm_x(bus);
                self.y = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }
            0xA4 => {
                let a = self.addr_dp(bus);
                let v = self.read_x_sized(bus, a);
                self.y = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }
            0xB4 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_x_sized(bus, a);
                self.y = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }
            0xAC => {
                let a = self.addr_abs(bus);
                let v = self.read_x_sized(bus, a);
                self.y = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }
            0xBC => {
                let a = self.addr_abs_x(bus);
                let v = self.read_x_sized(bus, a);
                self.y = v;
                if self.x_is_8bit() {
                    self.set_nz8(v as u8);
                } else {
                    self.set_nz16(v);
                }
            }

            // STX / STY / STZ
            0x86 => {
                let a = self.addr_dp(bus);
                if self.x_is_8bit() {
                    bus.write8(a, self.x as u8);
                } else {
                    bus.write16_linear(a, self.x);
                }
            }
            0x96 => {
                let a = self.addr_dp_y(bus);
                if self.x_is_8bit() {
                    bus.write8(a, self.x as u8);
                } else {
                    bus.write16_linear(a, self.x);
                }
            }
            0x8E => {
                let a = self.addr_abs(bus);
                if self.x_is_8bit() {
                    bus.write8(a, self.x as u8);
                } else {
                    bus.write16_linear(a, self.x);
                }
            }

            0x84 => {
                let a = self.addr_dp(bus);
                if self.x_is_8bit() {
                    bus.write8(a, self.y as u8);
                } else {
                    bus.write16_linear(a, self.y);
                }
            }
            0x94 => {
                let a = self.addr_dp_x(bus);
                if self.x_is_8bit() {
                    bus.write8(a, self.y as u8);
                } else {
                    bus.write16_linear(a, self.y);
                }
            }
            0x8C => {
                let a = self.addr_abs(bus);
                if self.x_is_8bit() {
                    bus.write8(a, self.y as u8);
                } else {
                    bus.write16_linear(a, self.y);
                }
            }

            0x64 => {
                let a = self.addr_dp(bus);
                self.write_m(bus, a, 0);
            }
            0x74 => {
                let a = self.addr_dp_x(bus);
                self.write_m(bus, a, 0);
            }
            0x9C => {
                let a = self.addr_abs(bus);
                self.write_m(bus, a, 0);
            }
            0x9E => {
                let a = self.addr_abs_x(bus);
                self.write_m(bus, a, 0);
            }

            // ADC
            0x69 => {
                let v = self.fetch_imm_m(bus);
                self.alu_adc(v);
            }
            0x65 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x75 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x72 => {
                let a = self.addr_dp_ind(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x67 => {
                let a = self.addr_dp_ind_long(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x77 => {
                let a = self.addr_dp_ind_long_y(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x6D => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x7D => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x79 => {
                let a = self.addr_abs_y(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x6F => {
                let a = self.addr_long(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x7F => {
                let a = self.addr_long_x(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }
            0x63 => {
                let a = self.addr_sr(bus);
                let v = self.read_m(bus, a);
                self.alu_adc(v);
            }

            // SBC
            0xE9 => {
                let v = self.fetch_imm_m(bus);
                self.alu_sbc(v);
            }
            0xE5 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xF5 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xF2 => {
                let a = self.addr_dp_ind(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xE7 => {
                let a = self.addr_dp_ind_long(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xF7 => {
                let a = self.addr_dp_ind_long_y(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xED => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xFD => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xF9 => {
                let a = self.addr_abs_y(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xEF => {
                let a = self.addr_long(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xFF => {
                let a = self.addr_long_x(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }
            0xE3 => {
                let a = self.addr_sr(bus);
                let v = self.read_m(bus, a);
                self.alu_sbc(v);
            }

            // AND
            0x29 => {
                let v = self.fetch_imm_m(bus);
                self.set_a(self.c & v);
            }
            0x25 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x35 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x27 => {
                let a = self.addr_dp_ind_long(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x37 => {
                let a = self.addr_dp_ind_long_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x2D => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x3D => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x39 => {
                let a = self.addr_abs_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x2F => {
                let a = self.addr_long(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x3F => {
                let a = self.addr_long_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }
            0x23 => {
                let a = self.addr_sr(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c & v);
            }

            // ORA
            0x09 => {
                let v = self.fetch_imm_m(bus);
                self.set_a(self.c | v);
            }
            0x05 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x15 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x07 => {
                let a = self.addr_dp_ind_long(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x17 => {
                let a = self.addr_dp_ind_long_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x0D => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x1D => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x19 => {
                let a = self.addr_abs_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x0F => {
                let a = self.addr_long(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x1F => {
                let a = self.addr_long_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }
            0x03 => {
                let a = self.addr_sr(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c | v);
            }

            // EOR
            0x49 => {
                let v = self.fetch_imm_m(bus);
                self.set_a(self.c ^ v);
            }
            0x45 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x55 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x47 => {
                let a = self.addr_dp_ind_long(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x57 => {
                let a = self.addr_dp_ind_long_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x4D => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x5D => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x59 => {
                let a = self.addr_abs_y(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x4F => {
                let a = self.addr_long(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x5F => {
                let a = self.addr_long_x(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }
            0x43 => {
                let a = self.addr_sr(bus);
                let v = self.read_m(bus, a);
                self.set_a(self.c ^ v);
            }

            // CMP / CPX / CPY / BIT
            0xC9 => {
                let v = self.fetch_imm_m(bus);
                self.alu_cmp_m(v);
            }
            0xC5 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xD5 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xC7 => {
                let a = self.addr_dp_ind_long(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xD7 => {
                let a = self.addr_dp_ind_long_y(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xCD => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xDD => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xD9 => {
                let a = self.addr_abs_y(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xCF => {
                let a = self.addr_long(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xDF => {
                let a = self.addr_long_x(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }
            0xC3 => {
                let a = self.addr_sr(bus);
                let v = self.read_m(bus, a);
                self.alu_cmp_m(v);
            }

            0xE0 => {
                let v = self.fetch_imm_x(bus);
                self.alu_cmp_idx(self.x, v);
            }
            0xE4 => {
                let a = self.addr_dp(bus);
                let v = self.read_x_sized(bus, a);
                self.alu_cmp_idx(self.x, v);
            }
            0xEC => {
                let a = self.addr_abs(bus);
                let v = self.read_x_sized(bus, a);
                self.alu_cmp_idx(self.x, v);
            }

            0xC0 => {
                let v = self.fetch_imm_x(bus);
                self.alu_cmp_idx(self.y, v);
            }
            0xC4 => {
                let a = self.addr_dp(bus);
                let v = self.read_x_sized(bus, a);
                self.alu_cmp_idx(self.y, v);
            }
            0xCC => {
                let a = self.addr_abs(bus);
                let v = self.read_x_sized(bus, a);
                self.alu_cmp_idx(self.y, v);
            }

            0x89 => {
                let v = self.fetch_imm_m(bus);
                self.alu_bit(v, true);
            }
            0x24 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                self.alu_bit(v, false);
            }
            0x2C => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                self.alu_bit(v, false);
            }

            // INC / DEC (A, X, Y, memory)
            0x1A => {
                if self.m_is_8bit() {
                    let v = (self.c as u8).wrapping_add(1);
                    self.set_a(u16::from(v));
                } else {
                    self.set_a(self.c.wrapping_add(1));
                }
            }
            0x3A => {
                if self.m_is_8bit() {
                    let v = (self.c as u8).wrapping_sub(1);
                    self.set_a(u16::from(v));
                } else {
                    self.set_a(self.c.wrapping_sub(1));
                }
            }
            0xE8 => {
                if self.x_is_8bit() {
                    self.x = u16::from((self.x as u8).wrapping_add(1));
                    self.set_nz8(self.x as u8);
                } else {
                    self.x = self.x.wrapping_add(1);
                    self.set_nz16(self.x);
                }
            }
            0xCA => {
                if self.x_is_8bit() {
                    self.x = u16::from((self.x as u8).wrapping_sub(1));
                    self.set_nz8(self.x as u8);
                } else {
                    self.x = self.x.wrapping_sub(1);
                    self.set_nz16(self.x);
                }
            }
            0xC8 => {
                if self.x_is_8bit() {
                    self.y = u16::from((self.y as u8).wrapping_add(1));
                    self.set_nz8(self.y as u8);
                } else {
                    self.y = self.y.wrapping_add(1);
                    self.set_nz16(self.y);
                }
            }
            0x88 => {
                if self.x_is_8bit() {
                    self.y = u16::from((self.y as u8).wrapping_sub(1));
                    self.set_nz8(self.y as u8);
                } else {
                    self.y = self.y.wrapping_sub(1);
                    self.set_nz16(self.y);
                }
            }
            0xE6 => {
                let a = self.addr_dp(bus);
                self.rmw_inc(bus, a, 1);
            }
            0xF6 => {
                let a = self.addr_dp_x(bus);
                self.rmw_inc(bus, a, 1);
            }
            0xEE => {
                let a = self.addr_abs(bus);
                self.rmw_inc(bus, a, 1);
            }
            0xFE => {
                let a = self.addr_abs_x(bus);
                self.rmw_inc(bus, a, 1);
            }

            0xC6 => {
                let a = self.addr_dp(bus);
                self.rmw_inc(bus, a, -1);
            }
            0xD6 => {
                let a = self.addr_dp_x(bus);
                self.rmw_inc(bus, a, -1);
            }
            0xCE => {
                let a = self.addr_abs(bus);
                self.rmw_inc(bus, a, -1);
            }
            0xDE => {
                let a = self.addr_abs_x(bus);
                self.rmw_inc(bus, a, -1);
            }

            // Shifts & Rotates (Accumulator & Memory)
            0x0A => {
                let v = self.shift_val(self.c, ShiftKind::Asl);
                if self.m_is_8bit() {
                    self.c = (self.c & 0xFF00) | v;
                } else {
                    self.c = v;
                }
            }
            0x06 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Asl);
                self.write_m(bus, a, o);
            }
            0x16 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Asl);
                self.write_m(bus, a, o);
            }
            0x0E => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Asl);
                self.write_m(bus, a, o);
            }
            0x1E => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Asl);
                self.write_m(bus, a, o);
            }

            0x4A => {
                let v = self.shift_val(self.c, ShiftKind::Lsr);
                if self.m_is_8bit() {
                    self.c = (self.c & 0xFF00) | v;
                } else {
                    self.c = v;
                }
            }
            0x46 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Lsr);
                self.write_m(bus, a, o);
            }
            0x56 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Lsr);
                self.write_m(bus, a, o);
            }
            0x4E => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Lsr);
                self.write_m(bus, a, o);
            }
            0x5E => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Lsr);
                self.write_m(bus, a, o);
            }

            0x2A => {
                let v = self.shift_val(self.c, ShiftKind::Rol);
                if self.m_is_8bit() {
                    self.c = (self.c & 0xFF00) | v;
                } else {
                    self.c = v;
                }
            }
            0x26 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Rol);
                self.write_m(bus, a, o);
            }
            0x36 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Rol);
                self.write_m(bus, a, o);
            }
            0x2E => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Rol);
                self.write_m(bus, a, o);
            }
            0x3E => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Rol);
                self.write_m(bus, a, o);
            }

            0x6A => {
                let v = self.shift_val(self.c, ShiftKind::Ror);
                if self.m_is_8bit() {
                    self.c = (self.c & 0xFF00) | v;
                } else {
                    self.c = v;
                }
            }
            0x66 => {
                let a = self.addr_dp(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Ror);
                self.write_m(bus, a, o);
            }
            0x76 => {
                let a = self.addr_dp_x(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Ror);
                self.write_m(bus, a, o);
            }
            0x6E => {
                let a = self.addr_abs(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Ror);
                self.write_m(bus, a, o);
            }
            0x7E => {
                let a = self.addr_abs_x(bus);
                let v = self.read_m(bus, a);
                let o = self.shift_val(v, ShiftKind::Ror);
                self.write_m(bus, a, o);
            }

            // Block move MVN ($54 dst_bank src_bank) & MVP ($44 dst_bank src_bank)
            0x54 => self.move_byte(bus, 1),
            0x44 => self.move_byte(bus, u16::MAX),

            // BRK and COP: the byte after the opcode is skipped.
            0x00 | 0x02 => {
                let _ = self.fetch8(bus);
                let native = if op == 0x00 { 0xFFE6 } else { 0xFFE4 };
                let emulation = if op == 0x00 { 0xFFFE } else { 0xFFF4 };
                self.interrupt(bus, self.p | 0x10, emulation, native);
            }

            other => {
                bail!("unimplemented 65C816 opcode ${other:02X} at ${op_pbr:02X}:{op_pc:04X}");
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum ShiftKind {
    Asl,
    Lsr,
    Rol,
    Ror,
}
