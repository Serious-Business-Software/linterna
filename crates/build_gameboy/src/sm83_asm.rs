//! Typed Sharp SM83 machine-code assembler with local labels and branch fixups.

use anyhow::{Result, bail, ensure};

/// 8-bit SM83 CPU registers in hardware encoding order (`B=0, C=1, D=2, E=3, H=4, L=5, (HL)=6, A=7`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reg8 {
    B = 0,
    C = 1,
    D = 2,
    E = 3,
    H = 4,
    L = 5,
    A = 7,
}

/// 16-bit SM83 register pairs for `LD rr, nn` and `ADD HL, rr` (`BC=0, DE=1, HL=2, SP=3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reg16 {
    BC = 0,
    DE = 1,
    HL = 2,
    SP = 3,
}

/// 16-bit SM83 stack register pairs for `PUSH` and `POP` (`BC=0, DE=1, HL=2, AF=3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum StackReg16 {
    BC = 0,
    DE = 1,
    HL = 2,
    AF = 3,
}

/// SM83 branch condition codes (`NZ=0, Z=1, NC=2, C=3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cond {
    NZ = 0,
    Z = 1,
    NC = 2,
    C = 3,
}

/// Symbolic label inside a single SM83 bank buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label(usize);

#[derive(Clone, Copy, Debug)]
enum FixupKind {
    Abs16,
    Rel8,
}

#[derive(Clone, Copy, Debug)]
struct Fixup {
    offset: usize,
    label: Label,
    kind: FixupKind,
}

/// Emits native Sharp SM83 machine code relocated at `base_addr` (`0x0000` for Bank 0, `0x4000` for Banks `1..N`).
#[derive(Clone, Debug)]
pub struct Sm83Asm {
    base_addr: u16,
    bytes: Vec<u8>,
    labels: Vec<Option<u16>>,
    fixups: Vec<Fixup>,
}

impl Sm83Asm {
    pub fn new(base_addr: u16) -> Sm83Asm {
        Sm83Asm {
            base_addr,
            bytes: Vec::new(),
            labels: Vec::new(),
            fixups: Vec::new(),
        }
    }

    pub fn current_addr(&self) -> u16 {
        self.base_addr.saturating_add(self.bytes.len() as u16)
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn label(&mut self) -> Label {
        let id = self.labels.len();
        self.labels.push(None);
        Label(id)
    }

    pub fn bind(&mut self, label: Label) {
        self.labels[label.0] = Some(self.current_addr());
    }

    pub fn label_addr(&self, label: Label) -> Option<u16> {
        self.labels.get(label.0).copied().flatten()
    }

    pub fn pad_to(&mut self, target_addr: u16) {
        assert!(
            target_addr >= self.current_addr(),
            "cannot pad backwards from 0x{:04X} to 0x{:04X}",
            self.current_addr(),
            target_addr
        );
        let needed = usize::from(target_addr - self.base_addr);
        self.bytes.resize(needed, 0x00);
    }

    pub fn emit_u8(&mut self, b: u8) {
        self.bytes.push(b);
    }

    pub fn emit_u16(&mut self, w: u16) {
        self.bytes.extend_from_slice(&w.to_le_bytes());
    }

    pub fn emit_u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn emit_u64(&mut self, v: u64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn emit_slice(&mut self, data: &[u8]) {
        self.bytes.extend_from_slice(data);
    }

    pub fn emit_label_abs16(&mut self, label: Label) {
        let offset = self.bytes.len();
        self.emit_u16(0);
        self.fixups.push(Fixup {
            offset,
            label,
            kind: FixupKind::Abs16,
        });
    }

    pub fn nop(&mut self) {
        self.emit_u8(0x00);
    }

    pub fn halt(&mut self) {
        self.emit_u8(0x76);
    }

    pub fn di(&mut self) {
        self.emit_u8(0xF3);
    }

    pub fn ei(&mut self) {
        self.emit_u8(0xFB);
    }

    pub fn ret(&mut self) {
        self.emit_u8(0xC9);
    }

    pub fn ret_cc(&mut self, cc: Cond) {
        self.emit_u8(0xC0 | ((cc as u8) << 3));
    }

    pub fn reti(&mut self) {
        self.emit_u8(0xD9);
    }

    pub fn cpl(&mut self) {
        self.emit_u8(0x2F);
    }

    pub fn scf(&mut self) {
        self.emit_u8(0x37);
    }

    pub fn ccf(&mut self) {
        self.emit_u8(0x3F);
    }

    pub fn ld_r_r(&mut self, dst: Reg8, src: Reg8) {
        self.emit_u8(0x40 | ((dst as u8) << 3) | (src as u8));
    }

    pub fn ld_r_imm8(&mut self, dst: Reg8, imm: u8) {
        self.emit_u8(0x06 | ((dst as u8) << 3));
        self.emit_u8(imm);
    }

    pub fn ld_a_imm8(&mut self, imm: u8) {
        self.ld_r_imm8(Reg8::A, imm);
    }

    pub fn ld_rr_imm16(&mut self, dst: Reg16, imm: u16) {
        self.emit_u8(0x01 | ((dst as u8) << 4));
        self.emit_u16(imm);
    }

    pub fn ld_rr_label(&mut self, dst: Reg16, label: Label) {
        self.emit_u8(0x01 | ((dst as u8) << 4));
        self.emit_label_abs16(label);
    }

    pub fn ld_hl_imm16(&mut self, imm: u16) {
        self.ld_rr_imm16(Reg16::HL, imm);
    }

    pub fn ld_r_ind_hl(&mut self, dst: Reg8) {
        self.emit_u8(0x46 | ((dst as u8) << 3));
    }

    pub fn ld_ind_hl_r(&mut self, src: Reg8) {
        self.emit_u8(0x70 | (src as u8));
    }

    pub fn ld_ind_hl_imm8(&mut self, imm: u8) {
        self.emit_u8(0x36);
        self.emit_u8(imm);
    }

    pub fn ld_a_hli(&mut self) {
        self.emit_u8(0x2A);
    }

    pub fn ld_a_hld(&mut self) {
        self.emit_u8(0x3A);
    }

    pub fn ld_hli_a(&mut self) {
        self.emit_u8(0x22);
    }

    pub fn ld_hld_a(&mut self) {
        self.emit_u8(0x32);
    }

    pub fn ld_a_ind_bc(&mut self) {
        self.emit_u8(0x0A);
    }

    pub fn ld_a_ind_de(&mut self) {
        self.emit_u8(0x1A);
    }

    pub fn ld_ind_bc_a(&mut self) {
        self.emit_u8(0x02);
    }

    pub fn ld_ind_de_a(&mut self) {
        self.emit_u8(0x12);
    }

    pub fn ld_mem16_a(&mut self, addr: u16) {
        self.emit_u8(0xEA);
        self.emit_u16(addr);
    }

    pub fn ld_a_mem16(&mut self, addr: u16) {
        self.emit_u8(0xFA);
        self.emit_u16(addr);
    }

    pub fn ld_sp_hl(&mut self) {
        self.emit_u8(0xF9);
    }

    pub fn ldh_imm8_a(&mut self, offset: u8) {
        self.emit_u8(0xE0);
        self.emit_u8(offset);
    }

    pub fn ldh_a_imm8(&mut self, offset: u8) {
        self.emit_u8(0xF0);
        self.emit_u8(offset);
    }

    pub fn push(&mut self, rr: StackReg16) {
        self.emit_u8(0xC5 | ((rr as u8) << 4));
    }

    pub fn pop(&mut self, rr: StackReg16) {
        self.emit_u8(0xC1 | ((rr as u8) << 4));
    }

    pub fn inc_r(&mut self, r: Reg8) {
        self.emit_u8(0x04 | ((r as u8) << 3));
    }

    pub fn dec_r(&mut self, r: Reg8) {
        self.emit_u8(0x05 | ((r as u8) << 3));
    }

    pub fn inc_ind_hl(&mut self) {
        self.emit_u8(0x34);
    }

    pub fn dec_ind_hl(&mut self) {
        self.emit_u8(0x35);
    }

    pub fn inc_rr(&mut self, rr: Reg16) {
        self.emit_u8(0x03 | ((rr as u8) << 4));
    }

    pub fn dec_rr(&mut self, rr: Reg16) {
        self.emit_u8(0x0B | ((rr as u8) << 4));
    }

    pub fn add_hl_rr(&mut self, rr: Reg16) {
        self.emit_u8(0x09 | ((rr as u8) << 4));
    }

    pub fn add_a_r(&mut self, r: Reg8) {
        self.emit_u8(0x80 | (r as u8));
    }

    pub fn add_a_ind_hl(&mut self) {
        self.emit_u8(0x86);
    }

    pub fn add_a_imm8(&mut self, imm: u8) {
        self.emit_u8(0xC6);
        self.emit_u8(imm);
    }

    pub fn adc_a_r(&mut self, r: Reg8) {
        self.emit_u8(0x88 | (r as u8));
    }

    pub fn adc_a_ind_hl(&mut self) {
        self.emit_u8(0x8E);
    }

    pub fn adc_a_imm8(&mut self, imm: u8) {
        self.emit_u8(0xCE);
        self.emit_u8(imm);
    }

    pub fn sub_a_r(&mut self, r: Reg8) {
        self.emit_u8(0x90 | (r as u8));
    }

    pub fn sub_a_ind_hl(&mut self) {
        self.emit_u8(0x96);
    }

    pub fn sub_a_imm8(&mut self, imm: u8) {
        self.emit_u8(0xD6);
        self.emit_u8(imm);
    }

    pub fn sbc_a_r(&mut self, r: Reg8) {
        self.emit_u8(0x98 | (r as u8));
    }

    pub fn sbc_a_ind_hl(&mut self) {
        self.emit_u8(0x9E);
    }

    pub fn sbc_a_imm8(&mut self, imm: u8) {
        self.emit_u8(0xDE);
        self.emit_u8(imm);
    }

    pub fn and_a_r(&mut self, r: Reg8) {
        self.emit_u8(0xA0 | (r as u8));
    }

    pub fn and_a_ind_hl(&mut self) {
        self.emit_u8(0xA6);
    }

    pub fn and_a_imm8(&mut self, imm: u8) {
        self.emit_u8(0xE6);
        self.emit_u8(imm);
    }

    pub fn xor_a_r(&mut self, r: Reg8) {
        self.emit_u8(0xA8 | (r as u8));
    }

    pub fn xor_a_ind_hl(&mut self) {
        self.emit_u8(0xAE);
    }

    pub fn xor_a_imm8(&mut self, imm: u8) {
        self.emit_u8(0xEE);
        self.emit_u8(imm);
    }

    pub fn or_a_r(&mut self, r: Reg8) {
        self.emit_u8(0xB0 | (r as u8));
    }

    pub fn or_a_ind_hl(&mut self) {
        self.emit_u8(0xB6);
    }

    pub fn or_a_imm8(&mut self, imm: u8) {
        self.emit_u8(0xF6);
        self.emit_u8(imm);
    }

    pub fn cp_a_r(&mut self, r: Reg8) {
        self.emit_u8(0xB8 | (r as u8));
    }

    pub fn cp_a_ind_hl(&mut self) {
        self.emit_u8(0xBE);
    }

    pub fn cp_a_imm8(&mut self, imm: u8) {
        self.emit_u8(0xFE);
        self.emit_u8(imm);
    }

    pub fn rlca(&mut self) {
        self.emit_u8(0x07);
    }

    pub fn rla(&mut self) {
        self.emit_u8(0x17);
    }

    pub fn rrca(&mut self) {
        self.emit_u8(0x0F);
    }

    pub fn rra(&mut self) {
        self.emit_u8(0x1F);
    }

    pub fn sla_r(&mut self, r: Reg8) {
        self.emit_u8(0xCB);
        self.emit_u8(0x20 | (r as u8));
    }

    pub fn sla_ind_hl(&mut self) {
        self.emit_u8(0xCB);
        self.emit_u8(0x26);
    }

    pub fn sra_r(&mut self, r: Reg8) {
        self.emit_u8(0xCB);
        self.emit_u8(0x28 | (r as u8));
    }

    pub fn sra_ind_hl(&mut self) {
        self.emit_u8(0xCB);
        self.emit_u8(0x2E);
    }

    pub fn srl_r(&mut self, r: Reg8) {
        self.emit_u8(0xCB);
        self.emit_u8(0x38 | (r as u8));
    }

    pub fn srl_ind_hl(&mut self) {
        self.emit_u8(0xCB);
        self.emit_u8(0x3E);
    }

    pub fn swap_a(&mut self) {
        self.emit_slice(&[0xCB, 0x37]);
    }

    pub fn rl_r(&mut self, r: Reg8) {
        self.emit_u8(0xCB);
        self.emit_u8(0x10 | (r as u8));
    }

    pub fn rl_ind_hl(&mut self) {
        self.emit_u8(0xCB);
        self.emit_u8(0x16);
    }

    pub fn rr_r(&mut self, r: Reg8) {
        self.emit_u8(0xCB);
        self.emit_u8(0x18 | (r as u8));
    }

    pub fn rr_ind_hl(&mut self) {
        self.emit_u8(0xCB);
        self.emit_u8(0x1E);
    }

    pub fn bit_u3_r(&mut self, bit: u8, r: Reg8) {
        assert!(bit < 8);
        self.emit_u8(0xCB);
        self.emit_u8(0x40 | (bit << 3) | (r as u8));
    }

    pub fn jp_imm16(&mut self, addr: u16) {
        self.emit_u8(0xC3);
        self.emit_u16(addr);
    }

    pub fn jp_label(&mut self, label: Label) {
        self.emit_u8(0xC3);
        self.emit_label_abs16(label);
    }

    pub fn jp_cc_imm16(&mut self, cc: Cond, addr: u16) {
        self.emit_u8(0xC2 | ((cc as u8) << 3));
        self.emit_u16(addr);
    }

    pub fn jp_cc_label(&mut self, cc: Cond, label: Label) {
        self.emit_u8(0xC2 | ((cc as u8) << 3));
        self.emit_label_abs16(label);
    }

    pub fn jp_hl(&mut self) {
        self.emit_u8(0xE9);
    }

    pub fn jr(&mut self, label: Label) {
        self.emit_u8(0x18);
        let offset = self.bytes.len();
        self.emit_u8(0);
        self.fixups.push(Fixup {
            offset,
            label,
            kind: FixupKind::Rel8,
        });
    }

    pub fn jr_cc(&mut self, cc: Cond, label: Label) {
        self.emit_u8(0x20 | ((cc as u8) << 3));
        let offset = self.bytes.len();
        self.emit_u8(0);
        self.fixups.push(Fixup {
            offset,
            label,
            kind: FixupKind::Rel8,
        });
    }

    pub fn call_imm16(&mut self, addr: u16) {
        self.emit_u8(0xCD);
        self.emit_u16(addr);
    }

    pub fn call_label(&mut self, label: Label) {
        self.emit_u8(0xCD);
        self.emit_label_abs16(label);
    }

    pub fn call_cc_label(&mut self, cc: Cond, label: Label) {
        self.emit_u8(0xC4 | ((cc as u8) << 3));
        self.emit_label_abs16(label);
    }

    pub fn rst(&mut self, vec_addr: u8) {
        assert!(vec_addr <= 0x38 && (vec_addr & 0x07) == 0);
        self.emit_u8(0xC7 | vec_addr);
    }

    /// Resolves all label fixups and returns the assembled machine code buffer.
    pub fn finish(mut self) -> Result<Vec<u8>> {
        ensure!(
            self.bytes.len() <= 0x4000,
            "SM83 bank starting at 0x{:04X} overflowed 16 KiB ({} bytes)",
            self.base_addr,
            self.bytes.len()
        );
        for fix in &self.fixups {
            let Some(target) = self.labels[fix.label.0] else {
                bail!("unbound SM83 label #{}", fix.label.0);
            };
            match fix.kind {
                FixupKind::Abs16 => {
                    let le = target.to_le_bytes();
                    self.bytes[fix.offset] = le[0];
                    self.bytes[fix.offset + 1] = le[1];
                }
                FixupKind::Rel8 => {
                    let next_pc = i32::from(self.base_addr) + (fix.offset as i32) + 1;
                    let rel = i32::from(target) - next_pc;
                    if !(-128..=127).contains(&rel) {
                        bail!(
                            "SM83 relative jump out of i8 range ({rel}) from 0x{next_pc:04X} to 0x{target:04X}"
                        );
                    }
                    self.bytes[fix.offset] = (rel as i8) as u8;
                }
            }
        }
        Ok(self.bytes)
    }
}
