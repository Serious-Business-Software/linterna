//! Complete `#![forbid(unsafe_code)]` Zilog Z80 CPU emulator (base, `CB`, `DD` IX, `FD` IY, `DDCB`/`FDCB`, `ED`, `0x0038` IM1 IRQ, `0x0066` NMI).

pub const FLAG_S: u8 = 0x80;
pub const FLAG_Z: u8 = 0x40;
pub const FLAG_Y: u8 = 0x20;
pub const FLAG_H: u8 = 0x10;
pub const FLAG_X: u8 = 0x08;
pub const FLAG_PV: u8 = 0x04;
pub const FLAG_N: u8 = 0x02;
pub const FLAG_C: u8 = 0x01;

/// Memory and I/O port bus connected to the Z80 CPU.
pub trait Bus {
    fn read_mem(&mut self, addr: u16) -> u8;
    fn write_mem(&mut self, addr: u16, val: u8);
    fn read_io(&mut self, port: u8) -> u8;
    fn write_io(&mut self, port: u8, val: u8);
    fn irq_pending(&self) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IndexReg {
    Hl,
    Ix,
    Iy,
}

/// Emulated Zilog Z80 microprocessor state.
#[derive(Clone, Debug)]
pub struct Z80 {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub a_alt: u8,
    pub f_alt: u8,
    pub b_alt: u8,
    pub c_alt: u8,
    pub d_alt: u8,
    pub e_alt: u8,
    pub h_alt: u8,
    pub l_alt: u8,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    pub iff1: bool,
    pub iff2: bool,
    pub im: u8,
    pub halted: bool,
    ei_pending: bool,
}

impl Default for Z80 {
    fn default() -> Z80 {
        Self::new()
    }
}

impl Z80 {
    pub fn new() -> Z80 {
        Z80 {
            a: 0xFF,
            f: 0xFF,
            b: 0,
            c: 0,
            d: 0,
            e: 0,
            h: 0,
            l: 0,
            a_alt: 0,
            f_alt: 0,
            b_alt: 0,
            c_alt: 0,
            d_alt: 0,
            e_alt: 0,
            h_alt: 0,
            l_alt: 0,
            ix: 0,
            iy: 0,
            sp: 0xDFF0,
            pc: 0x0000,
            i: 0,
            r: 0,
            iff1: false,
            iff2: false,
            im: 1,
            halted: false,
            ei_pending: false,
        }
    }

    pub fn af(&self) -> u16 {
        (u16::from(self.a) << 8) | u16::from(self.f)
    }
    pub fn set_af(&mut self, v: u16) {
        self.a = (v >> 8) as u8;
        self.f = v as u8;
    }
    pub fn bc(&self) -> u16 {
        (u16::from(self.b) << 8) | u16::from(self.c)
    }
    pub fn set_bc(&mut self, v: u16) {
        self.b = (v >> 8) as u8;
        self.c = v as u8;
    }
    pub fn de(&self) -> u16 {
        (u16::from(self.d) << 8) | u16::from(self.e)
    }
    pub fn set_de(&mut self, v: u16) {
        self.d = (v >> 8) as u8;
        self.e = v as u8;
    }
    pub fn hl(&self) -> u16 {
        (u16::from(self.h) << 8) | u16::from(self.l)
    }
    pub fn set_hl(&mut self, v: u16) {
        self.h = (v >> 8) as u8;
        self.l = v as u8;
    }

    /// Services a falling-edge Z80 Non-Maskable Interrupt (`NMI`) to `0x0066` (Console `PAUSE` button on Master System).
    pub fn trigger_nmi(&mut self, bus: &mut dyn Bus) {
        self.halted = false;
        self.ei_pending = false;
        self.iff2 = self.iff1;
        self.iff1 = false;
        self.bump_r();
        self.push16(bus, self.pc);
        self.pc = 0x0066;
    }

    /// Executes a single Z80 instruction (or services a pending maskable `0x0038` VBlank IRQ).
    pub fn step(&mut self, bus: &mut dyn Bus) {
        if self.iff1 && bus.irq_pending() {
            self.halted = false;
            self.iff1 = false;
            self.iff2 = false;
            self.bump_r();
            self.push16(bus, self.pc);
            self.pc = match self.im {
                2 => {
                    let vec_addr = (u16::from(self.i) << 8) | 0xFF;
                    self.read16(bus, vec_addr)
                }
                _ => 0x0038,
            };
            return;
        }

        let promote_ei = self.ei_pending;
        self.ei_pending = false;

        if self.halted {
            if promote_ei {
                self.iff1 = true;
                self.iff2 = true;
            }
            return;
        }

        let mut di_executed = false;
        self.exec_instruction(bus, IndexReg::Hl, &mut di_executed);

        if promote_ei && !di_executed {
            self.iff1 = true;
            self.iff2 = true;
        }
    }

    fn bump_r(&mut self) {
        self.r = (self.r & 0x80) | ((self.r.wrapping_add(1)) & 0x7F);
    }

    fn fetch8(&mut self, bus: &mut dyn Bus) -> u8 {
        let b = bus.read_mem(self.pc);
        self.pc = self.pc.wrapping_add(1);
        b
    }

    fn fetch16(&mut self, bus: &mut dyn Bus) -> u16 {
        let lo = self.fetch8(bus);
        let hi = self.fetch8(bus);
        u16::from_le_bytes([lo, hi])
    }

    fn read16(&self, bus: &mut dyn Bus, addr: u16) -> u16 {
        let lo = bus.read_mem(addr);
        let hi = bus.read_mem(addr.wrapping_add(1));
        u16::from_le_bytes([lo, hi])
    }

    fn write16(&self, bus: &mut dyn Bus, addr: u16, val: u16) {
        let [lo, hi] = val.to_le_bytes();
        bus.write_mem(addr, lo);
        bus.write_mem(addr.wrapping_add(1), hi);
    }

    fn push16(&mut self, bus: &mut dyn Bus, val: u16) {
        let [lo, hi] = val.to_le_bytes();
        self.sp = self.sp.wrapping_sub(1);
        bus.write_mem(self.sp, hi);
        self.sp = self.sp.wrapping_sub(1);
        bus.write_mem(self.sp, lo);
    }

    fn pop16(&mut self, bus: &mut dyn Bus) -> u16 {
        let lo = bus.read_mem(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let hi = bus.read_mem(self.sp);
        self.sp = self.sp.wrapping_add(1);
        u16::from_le_bytes([lo, hi])
    }

    fn get_index16(&self, idx: IndexReg) -> u16 {
        match idx {
            IndexReg::Hl => self.hl(),
            IndexReg::Ix => self.ix,
            IndexReg::Iy => self.iy,
        }
    }

    fn set_index16(&mut self, idx: IndexReg, val: u16) {
        match idx {
            IndexReg::Hl => self.set_hl(val),
            IndexReg::Ix => self.ix = val,
            IndexReg::Iy => self.iy = val,
        }
    }

    fn get_rp(&self, p: u8, idx: IndexReg) -> u16 {
        match p & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.get_index16(idx),
            _ => self.sp,
        }
    }

    fn set_rp(&mut self, p: u8, idx: IndexReg, val: u16) {
        match p & 3 {
            0 => self.set_bc(val),
            1 => self.set_de(val),
            2 => self.set_index16(idx, val),
            _ => self.sp = val,
        }
    }

    fn get_rp2(&self, p: u8, idx: IndexReg) -> u16 {
        match p & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.get_index16(idx),
            _ => self.af(),
        }
    }

    fn set_rp2(&mut self, p: u8, idx: IndexReg, val: u16) {
        match p & 3 {
            0 => self.set_bc(val),
            1 => self.set_de(val),
            2 => self.set_index16(idx, val),
            _ => self.set_af(val),
        }
    }

    fn index_ea(&mut self, bus: &mut dyn Bus, idx: IndexReg) -> u16 {
        match idx {
            IndexReg::Hl => self.hl(),
            IndexReg::Ix => {
                let d = self.fetch8(bus) as i8;
                self.ix.wrapping_add_signed(i16::from(d))
            }
            IndexReg::Iy => {
                let d = self.fetch8(bus) as i8;
                self.iy.wrapping_add_signed(i16::from(d))
            }
        }
    }

    fn get_r8(&self, code: u8, idx: IndexReg) -> u8 {
        match code & 7 {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => match idx {
                IndexReg::Hl => self.h,
                IndexReg::Ix => (self.ix >> 8) as u8,
                IndexReg::Iy => (self.iy >> 8) as u8,
            },
            5 => match idx {
                IndexReg::Hl => self.l,
                IndexReg::Ix => self.ix as u8,
                IndexReg::Iy => self.iy as u8,
            },
            7 => self.a,
            _ => 0,
        }
    }

    fn set_r8(&mut self, code: u8, idx: IndexReg, val: u8) {
        match code & 7 {
            0 => self.b = val,
            1 => self.c = val,
            2 => self.d = val,
            3 => self.e = val,
            4 => match idx {
                IndexReg::Hl => self.h = val,
                IndexReg::Ix => self.ix = (self.ix & 0x00FF) | (u16::from(val) << 8),
                IndexReg::Iy => self.iy = (self.iy & 0x00FF) | (u16::from(val) << 8),
            },
            5 => match idx {
                IndexReg::Hl => self.l = val,
                IndexReg::Ix => self.ix = (self.ix & 0xFF00) | u16::from(val),
                IndexReg::Iy => self.iy = (self.iy & 0xFF00) | u16::from(val),
            },
            7 => self.a = val,
            _ => {}
        }
    }

    fn cond(&self, cc: u8) -> bool {
        match cc & 7 {
            0 => (self.f & FLAG_Z) == 0,
            1 => (self.f & FLAG_Z) != 0,
            2 => (self.f & FLAG_C) == 0,
            3 => (self.f & FLAG_C) != 0,
            4 => (self.f & FLAG_PV) == 0,
            5 => (self.f & FLAG_PV) != 0,
            6 => (self.f & FLAG_S) == 0,
            _ => (self.f & FLAG_S) != 0,
        }
    }

    fn exec_instruction(&mut self, bus: &mut dyn Bus, mut idx: IndexReg, di_executed: &mut bool) {
        let mut op = loop {
            self.bump_r();
            let byte = self.fetch8(bus);
            match byte {
                0xDD => idx = IndexReg::Ix,
                0xFD => idx = IndexReg::Iy,
                other => break other,
            }
        };

        if op == 0xCB {
            self.exec_cb(bus, idx);
            return;
        }
        if op == 0xED {
            // ED instructions ignore any preceding DD/FD prefix on real Z80.
            self.exec_ed(bus);
            return;
        }
        let _ = &mut op;

        let x = op >> 6;
        let y = (op >> 3) & 7;
        let z = op & 7;
        let p = y >> 1;
        let q = y & 1;

        match x {
            0 => match z {
                0 => match y {
                    0 => {} // NOP
                    1 => {
                        // EX AF, AF'
                        core::mem::swap(&mut self.a, &mut self.a_alt);
                        core::mem::swap(&mut self.f, &mut self.f_alt);
                    }
                    2 => {
                        // DJNZ d
                        let d = self.fetch8(bus) as i8;
                        self.b = self.b.wrapping_sub(1);
                        if self.b != 0 {
                            self.pc = self.pc.wrapping_add_signed(i16::from(d));
                        }
                    }
                    3 => {
                        // JR d
                        let d = self.fetch8(bus) as i8;
                        self.pc = self.pc.wrapping_add_signed(i16::from(d));
                    }
                    _ => {
                        // JR cc, d
                        let d = self.fetch8(bus) as i8;
                        if self.cond(y - 4) {
                            self.pc = self.pc.wrapping_add_signed(i16::from(d));
                        }
                    }
                },
                1 => {
                    if q == 0 {
                        let nn = self.fetch16(bus);
                        self.set_rp(p, idx, nn);
                    } else {
                        let lhs = self.get_index16(idx);
                        let rhs = self.get_rp(p, idx);
                        let res = self.alu_add16(lhs, rhs);
                        self.set_index16(idx, res);
                    }
                }
                2 => match (p, q) {
                    (0, 0) => bus.write_mem(self.bc(), self.a),
                    (0, 1) => self.a = bus.read_mem(self.bc()),
                    (1, 0) => bus.write_mem(self.de(), self.a),
                    (1, 1) => self.a = bus.read_mem(self.de()),
                    (2, 0) => {
                        let nn = self.fetch16(bus);
                        let v = self.get_index16(idx);
                        self.write16(bus, nn, v);
                    }
                    (2, 1) => {
                        let nn = self.fetch16(bus);
                        let v = self.read16(bus, nn);
                        self.set_index16(idx, v);
                    }
                    (3, 0) => {
                        let nn = self.fetch16(bus);
                        bus.write_mem(nn, self.a);
                    }
                    _ => {
                        let nn = self.fetch16(bus);
                        self.a = bus.read_mem(nn);
                    }
                },
                3 => {
                    let v = self.get_rp(p, idx);
                    let next = if q == 0 {
                        v.wrapping_add(1)
                    } else {
                        v.wrapping_sub(1)
                    };
                    self.set_rp(p, idx, next);
                }
                4 => {
                    if y == 6 {
                        let ea = self.index_ea(bus, idx);
                        let v = self.alu_inc8(bus.read_mem(ea));
                        bus.write_mem(ea, v);
                    } else {
                        let v = self.alu_inc8(self.get_r8(y, idx));
                        self.set_r8(y, idx, v);
                    }
                }
                5 => {
                    if y == 6 {
                        let ea = self.index_ea(bus, idx);
                        let v = self.alu_dec8(bus.read_mem(ea));
                        bus.write_mem(ea, v);
                    } else {
                        let v = self.alu_dec8(self.get_r8(y, idx));
                        self.set_r8(y, idx, v);
                    }
                }
                6 => {
                    if y == 6 {
                        let ea = self.index_ea(bus, idx);
                        let n = self.fetch8(bus);
                        bus.write_mem(ea, n);
                    } else {
                        let n = self.fetch8(bus);
                        self.set_r8(y, idx, n);
                    }
                }
                _ => match y {
                    0 => {
                        // RLCA
                        let c = self.a >> 7;
                        self.a = (self.a << 1) | c;
                        self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_PV))
                            | (self.a & (FLAG_X | FLAG_Y))
                            | c;
                    }
                    1 => {
                        // RRCA
                        let c = self.a & 1;
                        self.a = (self.a >> 1) | (c << 7);
                        self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_PV))
                            | (self.a & (FLAG_X | FLAG_Y))
                            | c;
                    }
                    2 => {
                        // RLA
                        let old_c = self.f & FLAG_C;
                        let new_c = self.a >> 7;
                        self.a = (self.a << 1) | old_c;
                        self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_PV))
                            | (self.a & (FLAG_X | FLAG_Y))
                            | new_c;
                    }
                    3 => {
                        // RRA
                        let old_c = self.f & FLAG_C;
                        let new_c = self.a & 1;
                        self.a = (self.a >> 1) | (old_c << 7);
                        self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_PV))
                            | (self.a & (FLAG_X | FLAG_Y))
                            | new_c;
                    }
                    4 => self.exec_daa(),
                    5 => {
                        // CPL
                        self.a = !self.a;
                        self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_PV | FLAG_C))
                            | FLAG_H
                            | FLAG_N
                            | (self.a & (FLAG_X | FLAG_Y));
                    }
                    6 => {
                        // SCF
                        self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_PV))
                            | (self.a & (FLAG_X | FLAG_Y))
                            | FLAG_C;
                    }
                    _ => {
                        // CCF
                        let old_c = self.f & FLAG_C;
                        self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_PV))
                            | (self.a & (FLAG_X | FLAG_Y))
                            | (if old_c != 0 { FLAG_H } else { FLAG_C });
                    }
                },
            },
            1 => {
                if y == 6 && z == 6 {
                    // HALT
                    self.halted = true;
                } else if y == 6 {
                    let ea = self.index_ea(bus, idx);
                    // When (IX+d)/(IY+d) is used, the other register operand uses real H/L, not IXH/IXL!
                    let v = self.get_r8(z, IndexReg::Hl);
                    bus.write_mem(ea, v);
                } else if z == 6 {
                    let ea = self.index_ea(bus, idx);
                    let v = bus.read_mem(ea);
                    self.set_r8(y, IndexReg::Hl, v);
                } else {
                    let v = self.get_r8(z, idx);
                    self.set_r8(y, idx, v);
                }
            }
            2 => {
                let rhs = if z == 6 {
                    let ea = self.index_ea(bus, idx);
                    bus.read_mem(ea)
                } else {
                    self.get_r8(z, idx)
                };
                self.alu_op8(y, rhs);
            }
            _ => match z {
                0 => {
                    if self.cond(y) {
                        self.pc = self.pop16(bus);
                    }
                }
                1 => {
                    if q == 0 {
                        let v = self.pop16(bus);
                        self.set_rp2(p, idx, v);
                    } else {
                        match p {
                            0 => self.pc = self.pop16(bus),
                            1 => {
                                // EXX
                                core::mem::swap(&mut self.b, &mut self.b_alt);
                                core::mem::swap(&mut self.c, &mut self.c_alt);
                                core::mem::swap(&mut self.d, &mut self.d_alt);
                                core::mem::swap(&mut self.e, &mut self.e_alt);
                                core::mem::swap(&mut self.h, &mut self.h_alt);
                                core::mem::swap(&mut self.l, &mut self.l_alt);
                            }
                            2 => self.pc = self.get_index16(idx),
                            _ => self.sp = self.get_index16(idx),
                        }
                    }
                }
                2 => {
                    let nn = self.fetch16(bus);
                    if self.cond(y) {
                        self.pc = nn;
                    }
                }
                3 => match y {
                    0 => self.pc = self.fetch16(bus),
                    2 => {
                        let port = self.fetch8(bus);
                        bus.write_io(port, self.a);
                    }
                    3 => {
                        let port = self.fetch8(bus);
                        self.a = bus.read_io(port);
                    }
                    4 => {
                        // EX (SP), HL / IX / IY
                        let top = self.read16(bus, self.sp);
                        let cur = self.get_index16(idx);
                        self.write16(bus, self.sp, cur);
                        self.set_index16(idx, top);
                    }
                    5 => {
                        // EX DE, HL (unaffected by DD/FD on real Z80)
                        let (de, hl) = (self.de(), self.hl());
                        self.set_de(hl);
                        self.set_hl(de);
                    }
                    6 => {
                        // DI
                        self.iff1 = false;
                        self.iff2 = false;
                        self.ei_pending = false;
                        *di_executed = true;
                    }
                    _ => {
                        // EI
                        self.ei_pending = true;
                    }
                },
                4 => {
                    let nn = self.fetch16(bus);
                    if self.cond(y) {
                        self.push16(bus, self.pc);
                        self.pc = nn;
                    }
                }
                5 => {
                    if q == 0 {
                        let v = self.get_rp2(p, idx);
                        self.push16(bus, v);
                    } else if p == 0 {
                        let nn = self.fetch16(bus);
                        self.push16(bus, self.pc);
                        self.pc = nn;
                    }
                }
                6 => {
                    let n = self.fetch8(bus);
                    self.alu_op8(y, n);
                }
                _ => {
                    // RST y*8
                    self.push16(bus, self.pc);
                    self.pc = u16::from(y) * 8;
                }
            },
        }
    }

    fn exec_cb(&mut self, bus: &mut dyn Bus, idx: IndexReg) {
        let (indexed_ea, op) = match idx {
            IndexReg::Hl => {
                self.bump_r();
                (None, self.fetch8(bus))
            }
            IndexReg::Ix => {
                let d = self.fetch8(bus) as i8;
                let op = self.fetch8(bus);
                (Some(self.ix.wrapping_add_signed(i16::from(d))), op)
            }
            IndexReg::Iy => {
                let d = self.fetch8(bus) as i8;
                let op = self.fetch8(bus);
                (Some(self.iy.wrapping_add_signed(i16::from(d))), op)
            }
        };

        let x = op >> 6;
        let y = (op >> 3) & 7;
        let z = op & 7;

        let val = match indexed_ea {
            Some(ea) => bus.read_mem(ea),
            None if z == 6 => bus.read_mem(self.hl()),
            None => self.get_r8(z, IndexReg::Hl),
        };

        match x {
            0 => {
                let res = self.cb_shift(y, val);
                match indexed_ea {
                    Some(ea) => {
                        bus.write_mem(ea, res);
                        if z != 6 {
                            self.set_r8(z, IndexReg::Hl, res);
                        }
                    }
                    None if z == 6 => bus.write_mem(self.hl(), res),
                    None => self.set_r8(z, IndexReg::Hl, res),
                }
            }
            1 => {
                // BIT y, val
                let bit_set = (val & (1u8 << y)) != 0;
                let mut f = (self.f & FLAG_C) | FLAG_H;
                if !bit_set {
                    f |= FLAG_Z | FLAG_PV;
                } else if y == 7 {
                    f |= FLAG_S;
                }
                f |= val & (FLAG_X | FLAG_Y);
                self.f = f;
            }
            2 => {
                // RES y, val
                let res = val & !(1u8 << y);
                match indexed_ea {
                    Some(ea) => {
                        bus.write_mem(ea, res);
                        if z != 6 {
                            self.set_r8(z, IndexReg::Hl, res);
                        }
                    }
                    None if z == 6 => bus.write_mem(self.hl(), res),
                    None => self.set_r8(z, IndexReg::Hl, res),
                }
            }
            _ => {
                // SET y, val
                let res = val | (1u8 << y);
                match indexed_ea {
                    Some(ea) => {
                        bus.write_mem(ea, res);
                        if z != 6 {
                            self.set_r8(z, IndexReg::Hl, res);
                        }
                    }
                    None if z == 6 => bus.write_mem(self.hl(), res),
                    None => self.set_r8(z, IndexReg::Hl, res),
                }
            }
        }
    }

    fn cb_shift(&mut self, kind: u8, val: u8) -> u8 {
        let (res, carry) = match kind & 7 {
            0 => {
                let c = val >> 7;
                ((val << 1) | c, c)
            }
            1 => {
                let c = val & 1;
                ((val >> 1) | (c << 7), c)
            }
            2 => {
                let c = val >> 7;
                ((val << 1) | (self.f & FLAG_C), c)
            }
            3 => {
                let c = val & 1;
                ((val >> 1) | ((self.f & FLAG_C) << 7), c)
            }
            4 => (val << 1, val >> 7),
            5 => (((val as i8) >> 1) as u8, val & 1),
            6 => ((val << 1) | 1, val >> 7), // SLL
            _ => (val >> 1, val & 1),
        };
        self.f = szp_flags(res) | carry;
        res
    }

    fn exec_ed(&mut self, bus: &mut dyn Bus) {
        self.bump_r();
        let op = self.fetch8(bus);
        let x = op >> 6;
        let y = (op >> 3) & 7;
        let z = op & 7;
        let p = y >> 1;
        let q = y & 1;

        match x {
            1 => match z {
                0 => {
                    let v = bus.read_io(self.c);
                    self.f = (self.f & FLAG_C) | szp_flags(v);
                    if y != 6 {
                        self.set_r8(y, IndexReg::Hl, v);
                    }
                }
                1 => {
                    let v = if y == 6 {
                        0
                    } else {
                        self.get_r8(y, IndexReg::Hl)
                    };
                    bus.write_io(self.c, v);
                }
                2 => {
                    let rhs = self.get_rp(p, IndexReg::Hl);
                    if q == 0 {
                        let res = self.alu_sbc16(self.hl(), rhs);
                        self.set_hl(res);
                    } else {
                        let res = self.alu_adc16(self.hl(), rhs);
                        self.set_hl(res);
                    }
                }
                3 => {
                    let nn = self.fetch16(bus);
                    if q == 0 {
                        let v = self.get_rp(p, IndexReg::Hl);
                        self.write16(bus, nn, v);
                    } else {
                        let v = self.read16(bus, nn);
                        self.set_rp(p, IndexReg::Hl, v);
                    }
                }
                4 => {
                    // NEG
                    let old = self.a;
                    self.a = 0;
                    self.alu_sub8(old, 0);
                }
                5 => {
                    // RETN / RETI
                    self.iff1 = self.iff2;
                    self.pc = self.pop16(bus);
                }
                6 => {
                    self.im = match y & 3 {
                        0 | 1 => 0,
                        2 => 1,
                        _ => 2,
                    };
                }
                _ => match y {
                    0 => self.i = self.a,
                    1 => self.r = self.a,
                    2 => {
                        self.a = self.i;
                        self.f = (self.f & FLAG_C)
                            | (self.a & (FLAG_S | FLAG_X | FLAG_Y))
                            | (if self.a == 0 { FLAG_Z } else { 0 })
                            | (if self.iff2 { FLAG_PV } else { 0 });
                    }
                    3 => {
                        self.a = self.r;
                        self.f = (self.f & FLAG_C)
                            | (self.a & (FLAG_S | FLAG_X | FLAG_Y))
                            | (if self.a == 0 { FLAG_Z } else { 0 })
                            | (if self.iff2 { FLAG_PV } else { 0 });
                    }
                    4 => {
                        // RRD
                        let hl = self.hl();
                        let m = bus.read_mem(hl);
                        let new_m = (self.a << 4) | (m >> 4);
                        self.a = (self.a & 0xF0) | (m & 0x0F);
                        bus.write_mem(hl, new_m);
                        self.f = (self.f & FLAG_C) | szp_flags(self.a);
                    }
                    5 => {
                        // RLD
                        let hl = self.hl();
                        let m = bus.read_mem(hl);
                        let new_m = (m << 4) | (self.a & 0x0F);
                        self.a = (self.a & 0xF0) | (m >> 4);
                        bus.write_mem(hl, new_m);
                        self.f = (self.f & FLAG_C) | szp_flags(self.a);
                    }
                    _ => {}
                },
            },
            2 if y >= 4 && z <= 3 => self.exec_block(bus, y, z),
            _ => {}
        }
    }

    fn exec_block(&mut self, bus: &mut dyn Bus, y: u8, z: u8) {
        let repeat = y >= 6;
        let dec = (y & 1) != 0;
        let step = |v: u16| {
            if dec {
                v.wrapping_sub(1)
            } else {
                v.wrapping_add(1)
            }
        };

        match z {
            0 => {
                // LDI / LDD / LDIR / LDDR
                let val = bus.read_mem(self.hl());
                bus.write_mem(self.de(), val);
                self.set_hl(step(self.hl()));
                self.set_de(step(self.de()));
                let bc = self.bc().wrapping_sub(1);
                self.set_bc(bc);
                let n = self.a.wrapping_add(val);
                self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_C))
                    | (if bc != 0 { FLAG_PV } else { 0 })
                    | (n & FLAG_X)
                    | ((n & 0x02) << 4);
                if repeat && bc != 0 {
                    self.pc = self.pc.wrapping_sub(2);
                }
            }
            1 => {
                // CPI / CPD / CPIR / CPDR
                let val = bus.read_mem(self.hl());
                let res = self.a.wrapping_sub(val);
                let h = ((self.a & 0x0F) < (val & 0x0F)) as u8 * FLAG_H;
                self.set_hl(step(self.hl()));
                let bc = self.bc().wrapping_sub(1);
                self.set_bc(bc);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | h
                    | (res & FLAG_S)
                    | (if res == 0 { FLAG_Z } else { 0 })
                    | (if bc != 0 { FLAG_PV } else { 0 });
                if repeat && bc != 0 && res != 0 {
                    self.pc = self.pc.wrapping_sub(2);
                }
            }
            2 => {
                // INI / IND / INIR / INDR
                let val = bus.read_io(self.c);
                bus.write_mem(self.hl(), val);
                self.set_hl(step(self.hl()));
                self.b = self.b.wrapping_sub(1);
                self.f = FLAG_N | (if self.b == 0 { FLAG_Z } else { 0 });
                if repeat && self.b != 0 {
                    self.pc = self.pc.wrapping_sub(2);
                }
            }
            _ => {
                // OUTI / OUTD / OTIR / OTDR
                let val = bus.read_mem(self.hl());
                self.b = self.b.wrapping_sub(1);
                bus.write_io(self.c, val);
                self.set_hl(step(self.hl()));
                self.f = FLAG_N | (if self.b == 0 { FLAG_Z } else { 0 });
                if repeat && self.b != 0 {
                    self.pc = self.pc.wrapping_sub(2);
                }
            }
        }
    }

    fn alu_op8(&mut self, kind: u8, rhs: u8) {
        match kind & 7 {
            0 => self.alu_add8(rhs, 0),
            1 => self.alu_add8(rhs, self.f & FLAG_C),
            2 => self.alu_sub8(rhs, 0),
            3 => self.alu_sub8(rhs, self.f & FLAG_C),
            4 => {
                self.a &= rhs;
                self.f = szp_flags(self.a) | FLAG_H;
            }
            5 => {
                self.a ^= rhs;
                self.f = szp_flags(self.a);
            }
            6 => {
                self.a |= rhs;
                self.f = szp_flags(self.a);
            }
            _ => {
                let saved = self.a;
                self.alu_sub8(rhs, 0);
                self.a = saved;
                self.f = (self.f & !(FLAG_X | FLAG_Y)) | (rhs & (FLAG_X | FLAG_Y));
            }
        }
    }

    fn alu_add8(&mut self, rhs: u8, carry: u8) {
        let a = u16::from(self.a);
        let b = u16::from(rhs);
        let c = u16::from(carry);
        let sum = a + b + c;
        let res = sum as u8;
        let overflow = ((!(self.a ^ rhs) & (self.a ^ res)) & 0x80) != 0;
        let half = ((self.a & 0x0F) + (rhs & 0x0F) + carry) > 0x0F;
        self.a = res;
        self.f = (res & (FLAG_S | FLAG_X | FLAG_Y))
            | (if res == 0 { FLAG_Z } else { 0 })
            | (if half { FLAG_H } else { 0 })
            | (if overflow { FLAG_PV } else { 0 })
            | (if sum > 0xFF { FLAG_C } else { 0 });
    }

    fn alu_sub8(&mut self, rhs: u8, carry: u8) {
        let a = i16::from(self.a);
        let b = i16::from(rhs);
        let c = i16::from(carry);
        let diff = a - b - c;
        let res = diff as u8;
        let overflow = (((self.a ^ rhs) & (self.a ^ res)) & 0x80) != 0;
        let half = i16::from(self.a & 0x0F) - i16::from(rhs & 0x0F) - c < 0;
        self.a = res;
        self.f = (res & (FLAG_S | FLAG_X | FLAG_Y))
            | (if res == 0 { FLAG_Z } else { 0 })
            | (if half { FLAG_H } else { 0 })
            | (if overflow { FLAG_PV } else { 0 })
            | FLAG_N
            | (if diff < 0 { FLAG_C } else { 0 });
    }

    fn alu_inc8(&mut self, val: u8) -> u8 {
        let res = val.wrapping_add(1);
        self.f = (self.f & FLAG_C)
            | (res & (FLAG_S | FLAG_X | FLAG_Y))
            | (if res == 0 { FLAG_Z } else { 0 })
            | (if (val & 0x0F) == 0x0F { FLAG_H } else { 0 })
            | (if val == 0x7F { FLAG_PV } else { 0 });
        res
    }

    fn alu_dec8(&mut self, val: u8) -> u8 {
        let res = val.wrapping_sub(1);
        self.f = (self.f & FLAG_C)
            | FLAG_N
            | (res & (FLAG_S | FLAG_X | FLAG_Y))
            | (if res == 0 { FLAG_Z } else { 0 })
            | (if (val & 0x0F) == 0x00 { FLAG_H } else { 0 })
            | (if val == 0x80 { FLAG_PV } else { 0 });
        res
    }

    fn alu_add16(&mut self, lhs: u16, rhs: u16) -> u16 {
        let sum = u32::from(lhs) + u32::from(rhs);
        let res = sum as u16;
        let half = ((lhs & 0x0FFF) + (rhs & 0x0FFF)) > 0x0FFF;
        self.f = (self.f & (FLAG_S | FLAG_Z | FLAG_PV))
            | (((res >> 8) as u8) & (FLAG_X | FLAG_Y))
            | (if half { FLAG_H } else { 0 })
            | (if sum > 0xFFFF { FLAG_C } else { 0 });
        res
    }

    fn alu_adc16(&mut self, lhs: u16, rhs: u16) -> u16 {
        let c = u32::from(self.f & FLAG_C);
        let sum = u32::from(lhs) + u32::from(rhs) + c;
        let res = sum as u16;
        let half = ((lhs & 0x0FFF) + (rhs & 0x0FFF) + (c as u16)) > 0x0FFF;
        let overflow = ((!(lhs ^ rhs) & (lhs ^ res)) & 0x8000) != 0;
        self.f = (((res >> 8) as u8) & (FLAG_S | FLAG_X | FLAG_Y))
            | (if res == 0 { FLAG_Z } else { 0 })
            | (if half { FLAG_H } else { 0 })
            | (if overflow { FLAG_PV } else { 0 })
            | (if sum > 0xFFFF { FLAG_C } else { 0 });
        res
    }

    fn alu_sbc16(&mut self, lhs: u16, rhs: u16) -> u16 {
        let c = i32::from(self.f & FLAG_C);
        let diff = i32::from(lhs) - i32::from(rhs) - c;
        let res = diff as u16;
        let half = i32::from(lhs & 0x0FFF) - i32::from(rhs & 0x0FFF) - c < 0;
        let overflow = (((lhs ^ rhs) & (lhs ^ res)) & 0x8000) != 0;
        self.f = (((res >> 8) as u8) & (FLAG_S | FLAG_X | FLAG_Y))
            | (if res == 0 { FLAG_Z } else { 0 })
            | (if half { FLAG_H } else { 0 })
            | (if overflow { FLAG_PV } else { 0 })
            | FLAG_N
            | (if diff < 0 { FLAG_C } else { 0 });
        res
    }

    fn exec_daa(&mut self) {
        let mut adjust = 0u8;
        let mut carry = (self.f & FLAG_C) != 0;
        if (self.f & FLAG_H) != 0 || (self.f & FLAG_N == 0 && (self.a & 0x0F) > 9) {
            adjust |= 0x06;
        }
        if carry || (self.f & FLAG_N == 0 && self.a > 0x99) {
            adjust |= 0x60;
            carry = true;
        }
        let old = self.a;
        if (self.f & FLAG_N) != 0 {
            self.a = self.a.wrapping_sub(adjust);
        } else {
            self.a = self.a.wrapping_add(adjust);
        }
        let h = ((old ^ self.a) & 0x10) != 0;
        self.f = szp_flags(self.a)
            | (self.f & FLAG_N)
            | (if h { FLAG_H } else { 0 })
            | (if carry { FLAG_C } else { 0 });
    }
}

fn szp_flags(v: u8) -> u8 {
    let parity = v.count_ones().is_multiple_of(2);
    (v & (FLAG_S | FLAG_X | FLAG_Y))
        | (if v == 0 { FLAG_Z } else { 0 })
        | (if parity { FLAG_PV } else { 0 })
}
