//! GTE/CMD 65SC02 CPU core with exact cycle and 4/5-tick Lynx DRAM master-tick accounting.

pub const FLAG_C: u8 = 0x01;
pub const FLAG_Z: u8 = 0x02;
pub const FLAG_I: u8 = 0x04;
pub const FLAG_D: u8 = 0x08;
pub const FLAG_B: u8 = 0x10;
pub const FLAG_U: u8 = 0x20;
pub const FLAG_V: u8 = 0x40;
pub const FLAG_N: u8 = 0x80;

pub trait Bus {
    fn read(&mut self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, value: u8);
    fn sequential_enabled(&self) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddrMode {
    Imm,
    Zp,
    ZpX,
    ZpY,
    Abs,
    AbsX,
    AbsY,
    IndX,
    IndY,
    IndZp,
}

pub fn group1_mode(op: u8) -> AddrMode {
    use AddrMode::*;
    [IndX, Zp, Imm, Abs, IndY, ZpX, AbsY, AbsX][usize::from((op >> 2) & 7)]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub p: u8,
    pub cycles: u64,
    pub master_ticks: u64,
    last_addr: u16,
    pub nmi_pending: bool,
    pub irq_pending: bool,
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            sp: 0xFD,
            p: FLAG_I | FLAG_U,
            last_addr: 0xFFFF,
            ..Self::default()
        }
    }

    pub fn reset(&mut self, bus: &mut impl Bus) {
        (self.sp, self.nmi_pending, self.irq_pending) = (0xFD, false, false);
        self.p = (self.p | FLAG_I | FLAG_U) & !FLAG_D;
        let lo = self.read_cycle(bus, 0xFFFC);
        self.pc = u16::from_le_bytes([lo, self.read_cycle(bus, 0xFFFD)]);
        for _ in 0..5 {
            self.internal_cycle();
        }
    }

    fn charge(&mut self, bus: &impl Bus, addr: u16) {
        let io = (0xFC00..=0xFDFF).contains(&addr);
        let seq = !io
            && bus.sequential_enabled()
            && (addr & 0xFF00) == (self.last_addr & 0xFF00)
            && addr == self.last_addr.wrapping_add(1);
        self.cycles += 1;
        self.master_ticks += [5, 4, 6][if io { 2 } else { usize::from(seq) }];
        self.last_addr = if io { 0xFFFF } else { addr };
    }

    pub fn read_cycle(&mut self, bus: &mut impl Bus, addr: u16) -> u8 {
        self.charge(bus, addr);
        bus.read(addr)
    }

    pub fn write_cycle(&mut self, bus: &mut impl Bus, addr: u16, value: u8) {
        self.charge(bus, addr);
        bus.write(addr, value);
    }

    pub fn internal_cycle(&mut self) {
        self.cycles += 1;
        self.master_ticks += 5;
        self.last_addr = 0xFFFF;
    }

    pub fn fetch(&mut self, bus: &mut impl Bus) -> u8 {
        let a = self.pc;
        self.pc = self.pc.wrapping_add(1);
        self.read_cycle(bus, a)
    }

    pub fn fetch_u16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = self.fetch(bus);
        u16::from_le_bytes([lo, self.fetch(bus)])
    }

    pub fn push(&mut self, bus: &mut impl Bus, value: u8) {
        let a = 0x0100 | u16::from(self.sp);
        self.sp = self.sp.wrapping_sub(1);
        self.write_cycle(bus, a, value);
    }

    pub fn pull(&mut self, bus: &mut impl Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        self.read_cycle(bus, 0x0100 | u16::from(self.sp))
    }

    pub fn set_zn(&mut self, value: u8) -> u8 {
        self.set_flag(FLAG_Z, value == 0);
        self.set_flag(FLAG_N, (value & 0x80) != 0);
        value
    }

    pub fn set_flag(&mut self, mask: u8, on: bool) {
        self.p = if on { self.p | mask } else { self.p & !mask };
    }

    pub fn flag(&self, mask: u8) -> bool {
        (self.p & mask) != 0
    }

    pub fn resolve_addr(&mut self, bus: &mut impl Bus, mode: AddrMode, write: bool) -> u16 {
        let (x, y) = (self.x, self.y);
        match mode {
            AddrMode::Imm => {
                let a = self.pc;
                self.pc = self.pc.wrapping_add(1);
                a
            }
            AddrMode::Zp => u16::from(self.fetch(bus)),
            AddrMode::ZpX | AddrMode::ZpY => {
                let b = self.fetch(bus);
                self.internal_cycle();
                u16::from(b.wrapping_add(if mode == AddrMode::ZpX { x } else { y }))
            }
            AddrMode::Abs => self.fetch_u16(bus),
            AddrMode::AbsX | AddrMode::AbsY => {
                let b = self.fetch_u16(bus);
                let a = b.wrapping_add(u16::from(if mode == AddrMode::AbsX { x } else { y }));
                if write || (b & 0xFF00) != (a & 0xFF00) {
                    self.internal_cycle();
                }
                a
            }
            AddrMode::IndX | AddrMode::IndY | AddrMode::IndZp => {
                let mut p = self.fetch(bus);
                if mode == AddrMode::IndX {
                    p = p.wrapping_add(x);
                    self.internal_cycle();
                }
                let lo = self.read_cycle(bus, u16::from(p));
                let b =
                    u16::from_le_bytes([lo, self.read_cycle(bus, u16::from(p.wrapping_add(1)))]);
                if mode != AddrMode::IndY {
                    return b;
                }
                let a = b.wrapping_add(u16::from(y));
                if write || (b & 0xFF00) != (a & 0xFF00) {
                    self.internal_cycle();
                }
                a
            }
        }
    }

    pub fn read_mode(&mut self, bus: &mut impl Bus, mode: AddrMode) -> u8 {
        let a = self.resolve_addr(bus, mode, false);
        self.read_cycle(bus, a)
    }

    pub fn write_mode(&mut self, bus: &mut impl Bus, mode: AddrMode, value: u8) {
        let a = self.resolve_addr(bus, mode, true);
        self.write_cycle(bus, a, value);
    }

    pub fn step(&mut self, bus: &mut impl Bus) -> u64 {
        let start = self.cycles;
        if self.nmi_pending {
            self.nmi_pending = false;
            self.service_interrupt(bus, 0xFFFA, false);
        } else if self.irq_pending && !self.flag(FLAG_I) {
            self.service_interrupt(bus, 0xFFFE, false);
        } else {
            let op = self.fetch(bus);
            if !self.exec_load_store_stack(bus, op) && !self.exec_alu(bus, op) {
                self.exec_flow_or_nop(bus, op);
            }
        }
        self.cycles - start
    }

    fn exec_load_store_stack(&mut self, bus: &mut impl Bus, op: u8) -> bool {
        use AddrMode::*;
        let m_xy = |imm, zp, zpi, abs, absi| match op & 0x1C {
            0x00 => imm,
            0x04 => zp,
            0x14 => zpi,
            0x0C => abs,
            _ => absi,
        };
        let a_mode = if op == 0xB2 || op == 0x92 {
            IndZp
        } else {
            group1_mode(op)
        };
        if (op & 0xE3) == 0xA1 || op == 0xB2 {
            let v = self.read_mode(bus, a_mode);
            self.a = self.set_zn(v);
            return true;
        }
        if ((op & 0xE3) == 0x81 && op != 0x89) || op == 0x92 {
            self.write_mode(bus, a_mode, self.a);
            return true;
        }
        match op {
            0xA2 | 0xA6 | 0xB6 | 0xAE | 0xBE | 0xA0 | 0xA4 | 0xB4 | 0xAC | 0xBC => {
                let is_x = (op & 2) != 0;
                let m = m_xy(
                    Imm,
                    Zp,
                    if is_x { ZpY } else { ZpX },
                    Abs,
                    if is_x { AbsY } else { AbsX },
                );
                let v = self.read_mode(bus, m);
                let z = self.set_zn(v);
                if is_x {
                    self.x = z;
                } else {
                    self.y = z;
                }
            }
            0x86 | 0x96 | 0x8E | 0x84 | 0x94 | 0x8C => {
                let is_x = (op & 2) != 0;
                let m = m_xy(Zp, Zp, if is_x { ZpY } else { ZpX }, Abs, Abs);
                self.write_mode(bus, m, if is_x { self.x } else { self.y });
            }
            0x64 | 0x74 | 0x9C | 0x9E => {
                let m = [Zp, ZpX, Abs, AbsX]
                    [usize::from(op >= 0x9C) * 2 + usize::from(op == 0x74 || op == 0x9E)];
                self.write_mode(bus, m, 0);
            }
            0xAA | 0x8A | 0xA8 | 0x98 | 0xBA | 0x9A => {
                self.internal_cycle();
                match op {
                    0xAA => self.x = self.set_zn(self.a),
                    0x8A => self.a = self.set_zn(self.x),
                    0xA8 => self.y = self.set_zn(self.a),
                    0x98 => self.a = self.set_zn(self.y),
                    0xBA => self.x = self.set_zn(self.sp),
                    _ => self.sp = self.x,
                }
            }
            0x48 | 0x08 | 0xDA | 0x5A => {
                self.internal_cycle();
                let v = match op {
                    0x48 => self.a,
                    0x08 => self.p | FLAG_B | FLAG_U,
                    0xDA => self.x,
                    _ => self.y,
                };
                self.push(bus, v);
            }
            0x68 | 0xFA | 0x7A | 0x28 => {
                self.internal_cycle();
                self.internal_cycle();
                let v = self.pull(bus);
                match op {
                    0x68 => self.a = self.set_zn(v),
                    0xFA => self.x = self.set_zn(v),
                    0x7A => self.y = self.set_zn(v),
                    _ => self.p = (v & !FLAG_B) | FLAG_U,
                }
            }
            0x18 | 0x38 | 0x58 | 0x78 | 0xD8 | 0xF8 | 0xB8 | 0xEA => {
                self.internal_cycle();
                if op == 0xB8 {
                    self.set_flag(FLAG_V, false);
                } else if op != 0xEA {
                    self.set_flag(
                        [FLAG_C, FLAG_I, FLAG_V, FLAG_D][usize::from(op >> 6)],
                        (op & 0x20) != 0,
                    );
                }
            }
            _ => return false,
        }
        true
    }
}
