//! Safe, label-resolving Zilog Z80 micro-assembler for building Bank 0 runtime routines and AOT function blocks.

use anyhow::{Result, bail};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Fixup {
    at: usize,
    label: String,
    relative: bool,
}

/// Z80 byte buffer builder with symbolic label resolution (`abs16` and `rel8`).
#[derive(Clone, Debug)]
pub struct Z80Asm {
    base: u16,
    bytes: Vec<u8>,
    labels: BTreeMap<String, u16>,
    fixups: Vec<Fixup>,
}

impl Z80Asm {
    pub fn new(base: u16) -> Z80Asm {
        Z80Asm {
            base,
            bytes: Vec::new(),
            labels: BTreeMap::new(),
            fixups: Vec::new(),
        }
    }

    pub fn pc(&self) -> u16 {
        self.base.wrapping_add(self.bytes.len() as u16)
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn pad_to(&mut self, addr: u16) {
        let target = usize::from(addr.checked_sub(self.base).expect("pad_to before base"));
        assert!(
            self.bytes.len() <= target,
            "Z80 section overflowed fixed vector {addr:#06x} (at {:#06x})",
            self.pc()
        );
        self.bytes.resize(target, 0x00);
    }

    pub fn label(&mut self, name: &str) {
        let prev = self.labels.insert(name.to_string(), self.pc());
        assert!(prev.is_none(), "duplicate Z80 label {name:?}");
    }

    pub fn label_addr(&self, name: &str) -> Option<u16> {
        self.labels.get(name).copied()
    }

    pub fn emit(&mut self, raw: &[u8]) {
        self.bytes.extend_from_slice(raw);
    }

    pub fn emit_u8(&mut self, b: u8) {
        self.bytes.push(b);
    }

    pub fn emit_u16(&mut self, v: u16) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn emit_u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    fn emit_abs_label(&mut self, label: &str) {
        let at = self.bytes.len();
        self.bytes.extend_from_slice(&[0, 0]);
        self.fixups.push(Fixup {
            at,
            label: label.to_string(),
            relative: false,
        });
    }

    fn emit_rel_label(&mut self, label: &str) {
        let at = self.bytes.len();
        self.bytes.push(0);
        self.fixups.push(Fixup {
            at,
            label: label.to_string(),
            relative: true,
        });
    }

    // --- Common Z80 instructions ---
    pub fn nop(&mut self) {
        self.emit_u8(0x00);
    }
    pub fn di(&mut self) {
        self.emit_u8(0xF3);
    }
    pub fn ei(&mut self) {
        self.emit_u8(0xFB);
    }
    pub fn halt(&mut self) {
        self.emit_u8(0x76);
    }
    pub fn im1(&mut self) {
        self.emit(&[0xED, 0x56]);
    }
    pub fn ret(&mut self) {
        self.emit_u8(0xC9);
    }
    pub fn ret_z(&mut self) {
        self.emit_u8(0xC8);
    }
    pub fn ret_nz(&mut self) {
        self.emit_u8(0xC0);
    }
    pub fn ret_c(&mut self) {
        self.emit_u8(0xD8);
    }
    pub fn ret_nc(&mut self) {
        self.emit_u8(0xD0);
    }
    pub fn reti(&mut self) {
        self.emit(&[0xED, 0x4D]);
    }
    pub fn retn(&mut self) {
        self.emit(&[0xED, 0x45]);
    }
    pub fn ex_de_hl(&mut self) {
        self.emit_u8(0xEB);
    }
    pub fn ldir(&mut self) {
        self.emit(&[0xED, 0xB0]);
    }
    pub fn lddr(&mut self) {
        self.emit(&[0xED, 0xB8]);
    }
    pub fn otir(&mut self) {
        self.emit(&[0xED, 0xB3]);
    }
    pub fn push_af(&mut self) {
        self.emit_u8(0xF5);
    }
    pub fn pop_af(&mut self) {
        self.emit_u8(0xF1);
    }
    pub fn push_bc(&mut self) {
        self.emit_u8(0xC5);
    }
    pub fn pop_bc(&mut self) {
        self.emit_u8(0xC1);
    }
    pub fn push_de(&mut self) {
        self.emit_u8(0xD5);
    }
    pub fn pop_de(&mut self) {
        self.emit_u8(0xD1);
    }
    pub fn push_hl(&mut self) {
        self.emit_u8(0xE5);
    }
    pub fn pop_hl(&mut self) {
        self.emit_u8(0xE1);
    }
    pub fn push_ix(&mut self) {
        self.emit(&[0xDD, 0xE5]);
    }
    pub fn pop_ix(&mut self) {
        self.emit(&[0xDD, 0xE1]);
    }
    pub fn push_iy(&mut self) {
        self.emit(&[0xFD, 0xE5]);
    }
    pub fn pop_iy(&mut self) {
        self.emit(&[0xFD, 0xE1]);
    }

    pub fn ld_sp_imm(&mut self, nn: u16) {
        self.emit_u8(0x31);
        self.emit_u16(nn);
    }
    pub fn ld_bc_imm(&mut self, nn: u16) {
        self.emit_u8(0x01);
        self.emit_u16(nn);
    }
    pub fn ld_de_imm(&mut self, nn: u16) {
        self.emit_u8(0x11);
        self.emit_u16(nn);
    }
    pub fn ld_hl_imm(&mut self, nn: u16) {
        self.emit_u8(0x21);
        self.emit_u16(nn);
    }
    pub fn ld_hl_label(&mut self, label: &str) {
        self.emit_u8(0x21);
        self.emit_abs_label(label);
    }
    pub fn ld_ix_imm(&mut self, nn: u16) {
        self.emit(&[0xDD, 0x21]);
        self.emit_u16(nn);
    }
    pub fn ld_iy_imm(&mut self, nn: u16) {
        self.emit(&[0xFD, 0x21]);
        self.emit_u16(nn);
    }

    pub fn ld_a_imm(&mut self, n: u8) {
        self.emit(&[0x3E, n]);
    }
    pub fn ld_b_imm(&mut self, n: u8) {
        self.emit(&[0x06, n]);
    }
    pub fn ld_c_imm(&mut self, n: u8) {
        self.emit(&[0x0E, n]);
    }
    pub fn ld_d_imm(&mut self, n: u8) {
        self.emit(&[0x16, n]);
    }
    pub fn ld_e_imm(&mut self, n: u8) {
        self.emit(&[0x1E, n]);
    }

    pub fn ld_a_mem(&mut self, addr: u16) {
        self.emit_u8(0x3A);
        self.emit_u16(addr);
    }
    pub fn ld_mem_a(&mut self, addr: u16) {
        self.emit_u8(0x32);
        self.emit_u16(addr);
    }
    pub fn ld_hl_mem(&mut self, addr: u16) {
        self.emit_u8(0x2A);
        self.emit_u16(addr);
    }
    pub fn ld_mem_hl(&mut self, addr: u16) {
        self.emit_u8(0x22);
        self.emit_u16(addr);
    }
    pub fn ld_de_mem(&mut self, addr: u16) {
        self.emit(&[0xED, 0x5B]);
        self.emit_u16(addr);
    }
    pub fn ld_mem_de(&mut self, addr: u16) {
        self.emit(&[0xED, 0x53]);
        self.emit_u16(addr);
    }
    pub fn ld_bc_mem(&mut self, addr: u16) {
        self.emit(&[0xED, 0x4B]);
        self.emit_u16(addr);
    }
    pub fn ld_mem_bc(&mut self, addr: u16) {
        self.emit(&[0xED, 0x43]);
        self.emit_u16(addr);
    }

    pub fn in_a(&mut self, port: u8) {
        self.emit(&[0xDB, port]);
    }
    pub fn out_a(&mut self, port: u8) {
        self.emit(&[0xD3, port]);
    }

    pub fn jp_addr(&mut self, addr: u16) {
        self.emit_u8(0xC3);
        self.emit_u16(addr);
    }
    pub fn jp_label(&mut self, label: &str) {
        self.emit_u8(0xC3);
        self.emit_abs_label(label);
    }
    pub fn jp_z_addr(&mut self, addr: u16) {
        self.emit_u8(0xCA);
        self.emit_u16(addr);
    }
    pub fn jp_nz_addr(&mut self, addr: u16) {
        self.emit_u8(0xC2);
        self.emit_u16(addr);
    }
    pub fn jp_z_label(&mut self, label: &str) {
        self.emit_u8(0xCA);
        self.emit_abs_label(label);
    }
    pub fn jp_nz_label(&mut self, label: &str) {
        self.emit_u8(0xC2);
        self.emit_abs_label(label);
    }
    pub fn jp_c_label(&mut self, label: &str) {
        self.emit_u8(0xDA);
        self.emit_abs_label(label);
    }
    pub fn jp_nc_label(&mut self, label: &str) {
        self.emit_u8(0xD2);
        self.emit_abs_label(label);
    }
    pub fn jp_hl(&mut self) {
        self.emit_u8(0xE9);
    }

    pub fn jr_label(&mut self, label: &str) {
        self.emit_u8(0x18);
        self.emit_rel_label(label);
    }
    pub fn jr_z_label(&mut self, label: &str) {
        self.emit_u8(0x28);
        self.emit_rel_label(label);
    }
    pub fn jr_nz_label(&mut self, label: &str) {
        self.emit_u8(0x20);
        self.emit_rel_label(label);
    }
    pub fn jr_c_label(&mut self, label: &str) {
        self.emit_u8(0x38);
        self.emit_rel_label(label);
    }
    pub fn jr_nc_label(&mut self, label: &str) {
        self.emit_u8(0x30);
        self.emit_rel_label(label);
    }
    pub fn djnz_label(&mut self, label: &str) {
        self.emit_u8(0x10);
        self.emit_rel_label(label);
    }

    pub fn call_addr(&mut self, addr: u16) {
        self.emit_u8(0xCD);
        self.emit_u16(addr);
    }
    pub fn call_label(&mut self, label: &str) {
        self.emit_u8(0xCD);
        self.emit_abs_label(label);
    }

    pub fn finish(mut self) -> Result<(Vec<u8>, BTreeMap<String, u16>)> {
        for f in &self.fixups {
            let Some(&target) = self.labels.get(&f.label) else {
                bail!("unresolved Z80 label {:?}", f.label);
            };
            if f.relative {
                let next_pc = i32::from(self.base) + (f.at as i32) + 1;
                let delta = i32::from(target) - next_pc;
                if !(-128..=127).contains(&delta) {
                    bail!(
                        "Z80 relative jump to {:?} out of range: delta={delta}",
                        f.label
                    );
                }
                self.bytes[f.at] = (delta as i8) as u8;
            } else {
                let le = target.to_le_bytes();
                self.bytes[f.at] = le[0];
                self.bytes[f.at + 1] = le[1];
            }
        }
        Ok((self.bytes, self.labels))
    }
}
