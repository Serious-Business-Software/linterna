//! General Instrument CP1610 16-bit instruction encoder and symbolic assembler.

use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;

/// General-purpose 16-bit registers of the CP1610 (`R6` = hardware stack pointer, `R7` = program counter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Reg {
    R0 = 0,
    R1 = 1,
    R2 = 2,
    R3 = 3,
    R4 = 4,
    R5 = 5,
    R6 = 6,
    R7 = 7,
}

impl Reg {
    pub const fn code(self) -> u16 {
        self as u16
    }

    pub const fn from_code(code: u16) -> Reg {
        match code & 7 {
            0 => Reg::R0,
            1 => Reg::R1,
            2 => Reg::R2,
            3 => Reg::R3,
            4 => Reg::R4,
            5 => Reg::R5,
            6 => Reg::R6,
            _ => Reg::R7,
        }
    }
}

/// Registers eligible for CP1610 shift, rotate, swap, and `GSWD` instructions (`R0..=R3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum ShiftReg {
    R0 = 0,
    R1 = 1,
    R2 = 2,
    R3 = 3,
}

impl ShiftReg {
    pub const fn code(self) -> u16 {
        self as u16
    }

    pub const fn to_reg(self) -> Reg {
        Reg::from_code(self as u16)
    }
}

/// 4-bit conditional branch predicates (`0x0200 | (dir << 5) | cond`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Cond {
    /// Unconditional branch (`B`)
    B = 0x0,
    /// Carry set / unsigned `>=` (`BC` / `BGEU`)
    Bc = 0x1,
    /// Overflow set (`BOV`)
    Bov = 0x2,
    /// Positive / sign clear (`BPL`)
    Bpl = 0x3,
    /// Equal / zero set (`BEQ`)
    Beq = 0x4,
    /// Signed `<` (`BLT`: `S != O`)
    Blt = 0x5,
    /// Signed `<=` (`BLE`: `Z || (S != O)`)
    Ble = 0x6,
    /// Unequal sign and carry (`BUSC`)
    Busc = 0x7,
    /// Never branch (`NOPP`)
    Nopp = 0x8,
    /// Carry clear / unsigned `<` (`BNC` / `BLTU`)
    Bnc = 0x9,
    /// Overflow clear (`BNOV`)
    Bnov = 0xA,
    /// Minus / sign set (`BMI`)
    Bmi = 0xB,
    /// Not equal / zero clear (`BNEQ`)
    Bneq = 0xC,
    /// Signed `>=` (`BGE`: `S == O`)
    Bge = 0xD,
    /// Signed `>` (`BGT`: `!Z && (S == O)`)
    Bgt = 0xE,
    /// Equal sign and carry (`BESC`)
    Besc = 0xF,
}

#[derive(Clone, Debug)]
enum FixupKind {
    Abs16,
    SdbdLoHi,
    Jump3 { ret_code: u16 },
    Branch2 { cond: Cond },
}

#[derive(Clone, Debug)]
struct Fixup {
    word_index: usize,
    instr_addr: u16,
    label: String,
    addend: i32,
    kind: FixupKind,
}

/// Symbolic CP1610 machine-code assembler for a contiguous ROM window starting at `base_addr`.
#[derive(Clone, Debug)]
pub struct Assembler {
    base_addr: u16,
    words: Vec<u16>,
    labels: BTreeMap<String, u16>,
    fixups: Vec<Fixup>,
}

impl Assembler {
    pub fn new(base_addr: u16) -> Self {
        Assembler {
            base_addr,
            words: Vec::new(),
            labels: BTreeMap::new(),
            fixups: Vec::new(),
        }
    }

    pub fn base_addr(&self) -> u16 {
        self.base_addr
    }

    pub fn len_words(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Current 16-bit CP1610 word address (`base_addr + words.len()`).
    pub fn current_addr(&self) -> u16 {
        self.base_addr.wrapping_add(self.words.len() as u16)
    }

    /// Defines a unique label at the current word address.
    pub fn label(&mut self, name: impl Into<String>) {
        let name = name.into();
        let addr = self.current_addr();
        let prev = self.labels.insert(name.clone(), addr);
        assert!(prev.is_none(), "duplicate CP1610 label {name}");
    }

    /// Registers an external pre-resolved symbol address (for cross-window ROM linking).
    pub fn define_external(&mut self, name: impl Into<String>, addr: u16) {
        self.labels.insert(name.into(), addr);
    }

    /// Resolves a defined label's address, if already recorded.
    pub fn label_addr(&self, name: &str) -> Option<u16> {
        self.labels.get(name).copied()
    }

    /// Emits a raw 16-bit data word.
    pub fn emit_raw(&mut self, word: u16) {
        self.words.push(word);
    }

    /// Emits a 16-bit word resolved to `label + addend`.
    pub fn emit_label_addr(&mut self, label: impl Into<String>) {
        self.emit_label_addr_plus(label, 0);
    }

    pub fn emit_label_addr_plus(&mut self, label: impl Into<String>, addend: i32) {
        let idx = self.words.len();
        let addr = self.current_addr();
        self.words.push(0);
        self.fixups.push(Fixup {
            word_index: idx,
            instr_addr: addr,
            label: label.into(),
            addend,
            kind: FixupKind::Abs16,
        });
    }

    // --- Implied control ---
    pub fn hlt(&mut self) {
        self.words.push(0x0000);
    }
    pub fn sdbd(&mut self) {
        self.words.push(0x0001);
    }
    pub fn eis(&mut self) {
        self.words.push(0x0002);
    }
    pub fn dis(&mut self) {
        self.words.push(0x0003);
    }
    pub fn nop(&mut self) {
        self.words.push(0x0034);
    }
    pub fn gswd(&mut self, dst: ShiftReg) {
        self.words.push(0x0030 | dst.code());
    }
    pub fn rswd(&mut self, src: Reg) {
        self.words.push(0x0038 | src.code());
    }

    // --- Jumps & Subroutine Calls (3-word 10-bit clean format) ---
    pub fn j(&mut self, label: impl Into<String>) {
        self.emit_jump3(3, label.into());
    }

    pub fn j_addr(&mut self, target: u16) {
        let (w1, w2) = encode_jump_words(3, target);
        self.words.extend([0x0004, w1, w2]);
    }

    /// `JSR ret_reg, label` (`ret_reg` must be `R4`, `R5`, or `R6`).
    pub fn jsr(&mut self, ret_reg: Reg, label: impl Into<String>) {
        let ret_code = match ret_reg {
            Reg::R4 => 0,
            Reg::R5 => 1,
            Reg::R6 => 2,
            _ => panic!("CP1610 JSR return register must be R4, R5, or R6"),
        };
        self.emit_jump3(ret_code, label.into());
    }

    pub fn jsr_addr(&mut self, ret_reg: Reg, target: u16) {
        let ret_code = match ret_reg {
            Reg::R4 => 0,
            Reg::R5 => 1,
            Reg::R6 => 2,
            _ => panic!("CP1610 JSR return register must be R4, R5, or R6"),
        };
        let (w1, w2) = encode_jump_words(ret_code, target);
        self.words.extend([0x0004, w1, w2]);
    }

    fn emit_jump3(&mut self, ret_code: u16, label: String) {
        let idx = self.words.len();
        let addr = self.current_addr();
        self.words.extend([0x0004, 0, 0]);
        self.fixups.push(Fixup {
            word_index: idx,
            instr_addr: addr,
            label,
            addend: 0,
            kind: FixupKind::Jump3 { ret_code },
        });
    }

    /// `JR reg` (`MOVR reg, R7`).
    pub fn jr(&mut self, reg: Reg) {
        self.movr(reg, Reg::R7);
    }

    // --- Single-register ops ---
    pub fn incr(&mut self, dst: Reg) {
        self.words.push(0x0008 | dst.code());
    }
    pub fn decr(&mut self, dst: Reg) {
        self.words.push(0x0010 | dst.code());
    }
    pub fn comr(&mut self, dst: Reg) {
        self.words.push(0x0018 | dst.code());
    }
    pub fn negr(&mut self, dst: Reg) {
        self.words.push(0x0020 | dst.code());
    }
    pub fn adcr(&mut self, dst: Reg) {
        self.words.push(0x0028 | dst.code());
    }
    pub fn tstr(&mut self, reg: Reg) {
        self.movr(reg, reg);
    }
    pub fn clrr(&mut self, reg: Reg) {
        self.xorr(reg, reg);
    }

    // --- Shifts, Rotates, Swap (R0..=R3; `by2 = false` -> 1 bit, `by2 = true` -> 2 bits) ---
    pub fn swap(&mut self, dst: ShiftReg, by2: bool) {
        self.words
            .push(0x0040 | (if by2 { 0x04 } else { 0 }) | dst.code());
    }
    pub fn sll(&mut self, dst: ShiftReg, by2: bool) {
        self.words
            .push(0x0048 | (if by2 { 0x04 } else { 0 }) | dst.code());
    }
    pub fn rlc(&mut self, dst: ShiftReg, by2: bool) {
        self.words
            .push(0x0050 | (if by2 { 0x04 } else { 0 }) | dst.code());
    }
    pub fn sllc(&mut self, dst: ShiftReg, by2: bool) {
        self.words
            .push(0x0058 | (if by2 { 0x04 } else { 0 }) | dst.code());
    }
    pub fn slr(&mut self, dst: ShiftReg, by2: bool) {
        self.words
            .push(0x0060 | (if by2 { 0x04 } else { 0 }) | dst.code());
    }
    pub fn sar(&mut self, dst: ShiftReg, by2: bool) {
        self.words
            .push(0x0068 | (if by2 { 0x04 } else { 0 }) | dst.code());
    }
    pub fn rrc(&mut self, dst: ShiftReg, by2: bool) {
        self.words
            .push(0x0070 | (if by2 { 0x04 } else { 0 }) | dst.code());
    }
    pub fn sarc(&mut self, dst: ShiftReg, by2: bool) {
        self.words
            .push(0x0078 | (if by2 { 0x04 } else { 0 }) | dst.code());
    }

    // --- Register-to-register ALU ---
    pub fn movr(&mut self, src: Reg, dst: Reg) {
        self.words.push(0x0080 | (src.code() << 3) | dst.code());
    }
    pub fn addr(&mut self, src: Reg, dst: Reg) {
        self.words.push(0x00C0 | (src.code() << 3) | dst.code());
    }
    /// `dst = dst - src`
    pub fn subr(&mut self, src: Reg, dst: Reg) {
        self.words.push(0x0100 | (src.code() << 3) | dst.code());
    }
    /// Flags from `dst - src`
    pub fn cmpr(&mut self, src: Reg, dst: Reg) {
        self.words.push(0x0140 | (src.code() << 3) | dst.code());
    }
    pub fn andr(&mut self, src: Reg, dst: Reg) {
        self.words.push(0x0180 | (src.code() << 3) | dst.code());
    }
    pub fn xorr(&mut self, src: Reg, dst: Reg) {
        self.words.push(0x01C0 | (src.code() << 3) | dst.code());
    }

    // --- Conditional branches ---
    pub fn branch(&mut self, cond: Cond, label: impl Into<String>) {
        let idx = self.words.len();
        let addr = self.current_addr();
        self.words.extend([0x0200 | (cond as u16), 0]);
        self.fixups.push(Fixup {
            word_index: idx,
            instr_addr: addr,
            label: label.into(),
            addend: 0,
            kind: FixupKind::Branch2 { cond },
        });
    }

    // --- Hardware Stack (R6) ---
    pub fn pshr(&mut self, src: Reg) {
        self.words.push(0x0270 | src.code());
    }
    pub fn pulr(&mut self, dst: Reg) {
        self.words.push(0x02B0 | dst.code());
    }

    // --- Direct memory addressing ---
    pub fn mvo_direct(&mut self, src: Reg, addr: u16) {
        self.words.extend([0x0240 | src.code(), addr]);
    }
    pub fn mvi_direct(&mut self, addr: u16, dst: Reg) {
        self.words.extend([0x0280 | dst.code(), addr]);
    }
    pub fn add_direct(&mut self, addr: u16, dst: Reg) {
        self.words.extend([0x02C0 | dst.code(), addr]);
    }
    pub fn sub_direct(&mut self, addr: u16, dst: Reg) {
        self.words.extend([0x0300 | dst.code(), addr]);
    }
    pub fn cmp_direct(&mut self, addr: u16, dst: Reg) {
        self.words.extend([0x0340 | dst.code(), addr]);
    }
    pub fn and_direct(&mut self, addr: u16, dst: Reg) {
        self.words.extend([0x0380 | dst.code(), addr]);
    }
    pub fn xor_direct(&mut self, addr: u16, dst: Reg) {
        self.words.extend([0x03C0 | dst.code(), addr]);
    }

    // --- Indirect memory addressing (`ptr` in `R1..=R6`) ---
    fn ptr_mode(ptr: Reg) -> u16 {
        let code = ptr.code();
        assert!(
            (1..=6).contains(&code),
            "CP1610 indirect pointer must be R1..=R6, got {ptr:?}"
        );
        code << 3
    }

    pub fn mvo_ind(&mut self, src: Reg, ptr: Reg) {
        self.words.push(0x0240 | Self::ptr_mode(ptr) | src.code());
    }
    pub fn mvi_ind(&mut self, ptr: Reg, dst: Reg) {
        self.words.push(0x0280 | Self::ptr_mode(ptr) | dst.code());
    }
    pub fn add_ind(&mut self, ptr: Reg, dst: Reg) {
        self.words.push(0x02C0 | Self::ptr_mode(ptr) | dst.code());
    }
    pub fn sub_ind(&mut self, ptr: Reg, dst: Reg) {
        self.words.push(0x0300 | Self::ptr_mode(ptr) | dst.code());
    }
    pub fn cmp_ind(&mut self, ptr: Reg, dst: Reg) {
        self.words.push(0x0340 | Self::ptr_mode(ptr) | dst.code());
    }
    pub fn and_ind(&mut self, ptr: Reg, dst: Reg) {
        self.words.push(0x0380 | Self::ptr_mode(ptr) | dst.code());
    }
    pub fn xor_ind(&mut self, ptr: Reg, dst: Reg) {
        self.words.push(0x03C0 | Self::ptr_mode(ptr) | dst.code());
    }

    // --- Immediate ALU (uses SDBD + 2 byte-words whenever imm > 0x03FF) ---
    fn emit_imm(&mut self, base_op: u16, imm: u16, dst: Reg) {
        if imm <= 0x03FF {
            self.words.extend([base_op | 0x0038 | dst.code(), imm]);
        } else {
            self.sdbd();
            self.words.extend([
                base_op | 0x0038 | dst.code(),
                imm & 0x00FF,
                (imm >> 8) & 0x00FF,
            ]);
        }
    }

    pub fn mvii(&mut self, imm: u16, dst: Reg) {
        self.emit_imm(0x0280, imm, dst);
    }
    pub fn addi(&mut self, imm: u16, dst: Reg) {
        self.emit_imm(0x02C0, imm, dst);
    }
    pub fn subi(&mut self, imm: u16, dst: Reg) {
        self.emit_imm(0x0300, imm, dst);
    }
    pub fn cmpi(&mut self, imm: u16, dst: Reg) {
        self.emit_imm(0x0340, imm, dst);
    }
    pub fn andi(&mut self, imm: u16, dst: Reg) {
        self.emit_imm(0x0380, imm, dst);
    }
    pub fn xori(&mut self, imm: u16, dst: Reg) {
        self.emit_imm(0x03C0, imm, dst);
    }

    /// Loads a 16-bit label address into `dst` via `SDBD; MVII #label, dst`.
    pub fn mvii_label(&mut self, label: impl Into<String>, dst: Reg) {
        self.mvii_label_plus(label, 0, dst);
    }

    pub fn mvii_label_plus(&mut self, label: impl Into<String>, addend: i32, dst: Reg) {
        self.sdbd();
        self.words.push(0x02B8 | dst.code());
        let idx = self.words.len();
        let addr = self.current_addr();
        self.words.extend([0, 0]);
        self.fixups.push(Fixup {
            word_index: idx,
            instr_addr: addr,
            label: label.into(),
            addend,
            kind: FixupKind::SdbdLoHi,
        });
    }

    /// Resolves all symbolic fixups and returns the assembled 16-bit CP1610 words.
    pub fn finish(mut self) -> Result<Vec<u16>> {
        let total = u32::from(self.base_addr) + (self.words.len() as u32);
        ensure!(
            total <= 0x1_0000,
            "CP1610 segment at ${:04X} overflows 64K address space ({} words)",
            self.base_addr,
            self.words.len()
        );
        for fix in &self.fixups {
            let base = *self
                .labels
                .get(&fix.label)
                .with_context(|| format!("unresolved CP1610 label {:?}", fix.label))?;
            let target_i32 = i32::from(base) + fix.addend;
            if !(0..=0xFFFF).contains(&target_i32) {
                bail!(
                    "CP1610 label {:?} + {} out of 16-bit range: {}",
                    fix.label,
                    fix.addend,
                    target_i32
                );
            }
            let target = target_i32 as u16;
            match fix.kind {
                FixupKind::Abs16 => {
                    self.words[fix.word_index] = target;
                }
                FixupKind::SdbdLoHi => {
                    self.words[fix.word_index] = target & 0x00FF;
                    self.words[fix.word_index + 1] = (target >> 8) & 0x00FF;
                }
                FixupKind::Jump3 { ret_code } => {
                    let (w1, w2) = encode_jump_words(ret_code, target);
                    self.words[fix.word_index + 1] = w1;
                    self.words[fix.word_index + 2] = w2;
                }
                FixupKind::Branch2 { cond } => {
                    let pc_after = i32::from(fix.instr_addr) + 2;
                    let diff = i32::from(target) - pc_after;
                    if diff >= 0 {
                        self.words[fix.word_index] = 0x0200 | (cond as u16);
                        self.words[fix.word_index + 1] = diff as u16;
                    } else {
                        self.words[fix.word_index] = 0x0220 | (cond as u16);
                        self.words[fix.word_index + 1] = (-diff) as u16;
                    }
                }
            }
        }
        Ok(self.words)
    }
}

pub const fn encode_jump_words(ret_code: u16, target: u16) -> (u16, u16) {
    let w1 = ((ret_code & 0x03) << 8) | (((target >> 10) & 0x003F) << 2);
    let w2 = target & 0x03FF;
    (w1, w2)
}
