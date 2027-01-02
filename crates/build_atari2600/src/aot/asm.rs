//!MOS 6507 symbolic assembler for the Atari 2600 kernel and Wasm-to-6507 AOT backend.

use anyhow::{Result, bail, ensure};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
enum FixupKind {
    Abs16,
    Lo8,
    Hi8,
    Rel8,
}

#[derive(Clone, Debug)]
struct Fixup {
    offset: usize,
    label: String,
    kind: FixupKind,
}

/// Symbolic MOS 6502 / 6507 machine-code buffer linked at a fixed 16-bit `origin`.
#[derive(Clone, Debug)]
pub struct Asm6502 {
    origin: u16,
    bytes: Vec<u8>,
    labels: BTreeMap<String, u16>,
    fixups: Vec<Fixup>,
}

impl Asm6502 {
    pub fn new(origin: u16) -> Asm6502 {
        Asm6502 {
            origin,
            bytes: Vec::new(),
            labels: BTreeMap::new(),
            fixups: Vec::new(),
        }
    }

    pub fn pc(&self) -> u16 {
        self.origin.wrapping_add(self.bytes.len() as u16)
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn label(&mut self, name: impl Into<String>) -> Result<u16> {
        let name = name.into();
        let addr = self.pc();
        if self.labels.insert(name.clone(), addr).is_some() {
            bail!("duplicate 6507 assembler label {name:?}");
        }
        Ok(addr)
    }

    pub fn addr_of(&self, name: &str) -> Result<u16> {
        self.labels
            .get(name)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("unresolved 6507 label {name:?}"))
    }

    pub fn emit(&mut self, raw: &[u8]) {
        self.bytes.extend_from_slice(raw);
    }

    pub fn emit_u8(&mut self, b: u8) {
        self.bytes.push(b);
    }

    pub fn emit_u16(&mut self, w: u16) {
        self.bytes.extend_from_slice(&w.to_le_bytes());
    }

    fn emit_abs_label(&mut self, op: u8, label: &str) {
        self.bytes.push(op);
        self.fixups.push(Fixup {
            offset: self.bytes.len(),
            label: label.to_string(),
            kind: FixupKind::Abs16,
        });
        self.bytes.extend_from_slice(&[0, 0]);
    }

    pub fn lda_lo_label(&mut self, label: &str) {
        self.bytes.push(0xA9);
        self.fixups.push(Fixup {
            offset: self.bytes.len(),
            label: label.to_string(),
            kind: FixupKind::Lo8,
        });
        self.bytes.push(0);
    }

    pub fn lda_hi_label(&mut self, label: &str) {
        self.bytes.push(0xA9);
        self.fixups.push(Fixup {
            offset: self.bytes.len(),
            label: label.to_string(),
            kind: FixupKind::Hi8,
        });
        self.bytes.push(0);
    }

    fn emit_rel_label(&mut self, op: u8, label: &str) {
        self.bytes.push(op);
        self.fixups.push(Fixup {
            offset: self.bytes.len(),
            label: label.to_string(),
            kind: FixupKind::Rel8,
        });
        self.bytes.push(0);
    }

    // Loads & Stores
    pub fn lda_imm(&mut self, v: u8) {
        self.emit(&[0xA9, v]);
    }
    pub fn lda_zp(&mut self, zp: u8) {
        self.emit(&[0xA5, zp]);
    }
    pub fn lda_zpx(&mut self, zp: u8) {
        self.emit(&[0xB5, zp]);
    }
    pub fn lda_abs(&mut self, addr: u16) {
        self.emit_u8(0xAD);
        self.emit_u16(addr);
    }
    pub fn lda_absx(&mut self, addr: u16) {
        self.emit_u8(0xBD);
        self.emit_u16(addr);
    }
    pub fn lda_absy(&mut self, addr: u16) {
        self.emit_u8(0xB9);
        self.emit_u16(addr);
    }
    pub fn lda_absx_label(&mut self, label: &str) {
        self.emit_abs_label(0xBD, label);
    }
    pub fn lda_indy(&mut self, zp: u8) {
        self.emit(&[0xB1, zp]);
    }

    pub fn ldx_imm(&mut self, v: u8) {
        self.emit(&[0xA2, v]);
    }
    pub fn ldx_zp(&mut self, zp: u8) {
        self.emit(&[0xA6, zp]);
    }
    pub fn stx_zp(&mut self, zp: u8) {
        self.emit(&[0x86, zp]);
    }

    pub fn ldy_imm(&mut self, v: u8) {
        self.emit(&[0xA0, v]);
    }
    pub fn ldy_zp(&mut self, zp: u8) {
        self.emit(&[0xA4, zp]);
    }
    pub fn sty_zp(&mut self, zp: u8) {
        self.emit(&[0x84, zp]);
    }

    pub fn sta_zp(&mut self, zp: u8) {
        self.emit(&[0x85, zp]);
    }
    pub fn sta_zpx(&mut self, zp: u8) {
        self.emit(&[0x95, zp]);
    }
    pub fn sta_abs(&mut self, addr: u16) {
        self.emit_u8(0x8D);
        self.emit_u16(addr);
    }
    pub fn sta_absx(&mut self, addr: u16) {
        self.emit_u8(0x9D);
        self.emit_u16(addr);
    }
    pub fn sta_indy(&mut self, zp: u8) {
        self.emit(&[0x91, zp]);
    }

    // Transfers & Stack
    pub fn tax(&mut self) {
        self.emit_u8(0xAA);
    }
    pub fn tay(&mut self) {
        self.emit_u8(0xA8);
    }
    pub fn txa(&mut self) {
        self.emit_u8(0x8A);
    }
    pub fn tya(&mut self) {
        self.emit_u8(0x98);
    }
    pub fn txs(&mut self) {
        self.emit_u8(0x9A);
    }
    pub fn pha(&mut self) {
        self.emit_u8(0x48);
    }
    pub fn pla(&mut self) {
        self.emit_u8(0x68);
    }
    pub fn php(&mut self) {
        self.emit_u8(0x08);
    }
    pub fn plp(&mut self) {
        self.emit_u8(0x28);
    }

    // Flags
    pub fn clc(&mut self) {
        self.emit_u8(0x18);
    }
    pub fn sec(&mut self) {
        self.emit_u8(0x38);
    }
    pub fn cld(&mut self) {
        self.emit_u8(0xD8);
    }
    pub fn sei(&mut self) {
        self.emit_u8(0x78);
    }
    pub fn nop(&mut self) {
        self.emit_u8(0xEA);
    }

    // ALU
    pub fn adc_imm(&mut self, v: u8) {
        self.emit(&[0x69, v]);
    }
    pub fn adc_zp(&mut self, zp: u8) {
        self.emit(&[0x65, zp]);
    }
    pub fn adc_zpx(&mut self, zp: u8) {
        self.emit(&[0x75, zp]);
    }
    pub fn sbc_imm(&mut self, v: u8) {
        self.emit(&[0xE9, v]);
    }
    pub fn sbc_zp(&mut self, zp: u8) {
        self.emit(&[0xE5, zp]);
    }
    pub fn sbc_zpx(&mut self, zp: u8) {
        self.emit(&[0xF5, zp]);
    }

    pub fn and_imm(&mut self, v: u8) {
        self.emit(&[0x29, v]);
    }
    pub fn and_zp(&mut self, zp: u8) {
        self.emit(&[0x25, zp]);
    }
    pub fn and_zpx(&mut self, zp: u8) {
        self.emit(&[0x35, zp]);
    }
    pub fn ora_imm(&mut self, v: u8) {
        self.emit(&[0x09, v]);
    }
    pub fn ora_zp(&mut self, zp: u8) {
        self.emit(&[0x05, zp]);
    }
    pub fn ora_zpx(&mut self, zp: u8) {
        self.emit(&[0x15, zp]);
    }
    pub fn eor_imm(&mut self, v: u8) {
        self.emit(&[0x49, v]);
    }
    pub fn eor_zp(&mut self, zp: u8) {
        self.emit(&[0x45, zp]);
    }
    pub fn eor_zpx(&mut self, zp: u8) {
        self.emit(&[0x55, zp]);
    }

    pub fn cmp_imm(&mut self, v: u8) {
        self.emit(&[0xC9, v]);
    }
    pub fn cmp_zp(&mut self, zp: u8) {
        self.emit(&[0xC5, zp]);
    }
    pub fn cmp_zpx(&mut self, zp: u8) {
        self.emit(&[0xD5, zp]);
    }
    pub fn cpx_imm(&mut self, v: u8) {
        self.emit(&[0xE0, v]);
    }
    pub fn cpy_imm(&mut self, v: u8) {
        self.emit(&[0xC0, v]);
    }
    pub fn bit_zp(&mut self, zp: u8) {
        self.emit(&[0x24, zp]);
    }
    pub fn bit_abs(&mut self, addr: u16) {
        self.emit_u8(0x2C);
        self.emit_u16(addr);
    }

    pub fn inc_zp(&mut self, zp: u8) {
        self.emit(&[0xE6, zp]);
    }
    pub fn inc_zpx(&mut self, zp: u8) {
        self.emit(&[0xF6, zp]);
    }
    pub fn dec_zp(&mut self, zp: u8) {
        self.emit(&[0xC6, zp]);
    }
    pub fn dec_zpx(&mut self, zp: u8) {
        self.emit(&[0xD6, zp]);
    }
    pub fn inx(&mut self) {
        self.emit_u8(0xE8);
    }
    pub fn dex(&mut self) {
        self.emit_u8(0xCA);
    }
    pub fn iny(&mut self) {
        self.emit_u8(0xC8);
    }
    pub fn dey(&mut self) {
        self.emit_u8(0x88);
    }

    pub fn asl_a(&mut self) {
        self.emit_u8(0x0A);
    }
    pub fn asl_zp(&mut self, zp: u8) {
        self.emit(&[0x06, zp]);
    }
    pub fn asl_zpx(&mut self, zp: u8) {
        self.emit(&[0x16, zp]);
    }
    pub fn lsr_a(&mut self) {
        self.emit_u8(0x4A);
    }
    pub fn lsr_zp(&mut self, zp: u8) {
        self.emit(&[0x46, zp]);
    }
    pub fn lsr_zpx(&mut self, zp: u8) {
        self.emit(&[0x56, zp]);
    }
    pub fn rol_a(&mut self) {
        self.emit_u8(0x2A);
    }
    pub fn rol_zp(&mut self, zp: u8) {
        self.emit(&[0x26, zp]);
    }
    pub fn rol_zpx(&mut self, zp: u8) {
        self.emit(&[0x36, zp]);
    }
    pub fn ror_a(&mut self) {
        self.emit_u8(0x6A);
    }
    pub fn ror_zp(&mut self, zp: u8) {
        self.emit(&[0x66, zp]);
    }
    pub fn ror_zpx(&mut self, zp: u8) {
        self.emit(&[0x76, zp]);
    }

    // Control Flow
    pub fn bpl(&mut self, label: &str) {
        self.emit_rel_label(0x10, label);
    }
    pub fn bmi(&mut self, label: &str) {
        self.emit_rel_label(0x30, label);
    }
    pub fn bvc(&mut self, label: &str) {
        self.emit_rel_label(0x50, label);
    }
    pub fn bvs(&mut self, label: &str) {
        self.emit_rel_label(0x70, label);
    }
    pub fn bcc(&mut self, label: &str) {
        self.emit_rel_label(0x90, label);
    }
    pub fn bcs(&mut self, label: &str) {
        self.emit_rel_label(0xB0, label);
    }
    pub fn bne(&mut self, label: &str) {
        self.emit_rel_label(0xD0, label);
    }
    pub fn beq(&mut self, label: &str) {
        self.emit_rel_label(0xF0, label);
    }

    pub fn jmp_abs(&mut self, addr: u16) {
        self.emit_u8(0x4C);
        self.emit_u16(addr);
    }
    pub fn jmp_label(&mut self, label: &str) {
        self.emit_abs_label(0x4C, label);
    }
    pub fn jmp_ind(&mut self, addr: u16) {
        self.emit_u8(0x6C);
        self.emit_u16(addr);
    }
    pub fn jsr_abs(&mut self, addr: u16) {
        self.emit_u8(0x20);
        self.emit_u16(addr);
    }
    pub fn jsr_label(&mut self, label: &str) {
        self.emit_abs_label(0x20, label);
    }
    pub fn rts(&mut self) {
        self.emit_u8(0x60);
    }

    pub fn finish(mut self, max_len: usize) -> Result<(Vec<u8>, BTreeMap<String, u16>)> {
        ensure!(
            self.bytes.len() <= max_len,
            "6507 bank at 0x{:04X} overflowed ({} > {max_len} bytes)",
            self.origin,
            self.bytes.len()
        );
        for fix in &self.fixups {
            let target = *self
                .labels
                .get(&fix.label)
                .ok_or_else(|| anyhow::anyhow!("unresolved 6507 label {:?}", fix.label))?;
            match fix.kind {
                FixupKind::Abs16 => {
                    let le = target.to_le_bytes();
                    self.bytes[fix.offset] = le[0];
                    self.bytes[fix.offset + 1] = le[1];
                }
                FixupKind::Lo8 => {
                    self.bytes[fix.offset] = (target & 0xFF) as u8;
                }
                FixupKind::Hi8 => {
                    self.bytes[fix.offset] = (target >> 8) as u8;
                }
                FixupKind::Rel8 => {
                    let next_pc = i32::from(self.origin) + (fix.offset as i32) + 1;
                    let delta = i32::from(target) - next_pc;
                    ensure!(
                        (-128..=127).contains(&delta),
                        "6507 relative branch to {:?} out of range ({delta})",
                        fix.label
                    );
                    self.bytes[fix.offset] = (delta as i8) as u8;
                }
            }
        }
        Ok((self.bytes, self.labels))
    }
}
