//! Copies the saves between their bank of cartridge RAM and the game's memory. Both show in the same window, so the
//! bytes go through WRAM.

use crate::sm83_asm::{Cond, Label, Reg8, Reg16, Sm83Asm};
use crate::sm83_runtime::{HR_ROW, WRAM_QUEUE};
use crate::sm83_screen::RamLabels;
use crate::wasm_aot::SAVE_BANK;
use gameboy::saves::SAVE_BYTES;

const CHUNK: u8 = 128;
const HALF_PAGES: u8 = (SAVE_BYTES / 2 / 256) as u8;

/// `load_saves` copies the whole bank to the game's memory. `store_saves` copies half `A` (1 or 2) of it back.
/// Both find the game's copy through `WRAM_ABI_PTR`.
pub struct SaveLabels {
    pub load: Label,
    pub store: Label,
}

pub fn emit_saves(a: &mut Sm83Asm, ram: &RamLabels, labels: &SaveLabels) {
    // `HR_ROW` counts through the bank. `B` is the high byte where it ends.
    a.bind(labels.load);
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(HR_ROW);
    a.ldh_imm8_a(HR_ROW + 1);
    a.ld_r_imm8(Reg8::B, 2 * HALF_PAGES);
    let load = a.label();
    a.bind(load);
    emit_bank_address(a);
    a.ld_rr_imm16(Reg16::DE, WRAM_QUEUE);
    emit_copy(a);
    emit_offset_to_hl(a);
    a.call_label(ram.map);
    a.ld_rr_imm16(Reg16::DE, WRAM_QUEUE);
    a.ld_r_imm8(Reg8::C, CHUNK);
    let byte = a.label();
    let same_bank = a.label();
    a.bind(byte);
    a.ld_a_ind_de();
    a.ld_hli_a();
    a.inc_r(Reg8::E);
    a.bit_u3_r(6, Reg8::H);
    a.jr_cc(Cond::Z, same_bank);
    a.call_label(ram.next_bank);
    a.bind(same_bank);
    a.dec_r(Reg8::C);
    a.jr_cc(Cond::NZ, byte);
    emit_next_chunk(a, load);
    a.ret();

    a.bind(labels.store);
    let start = a.label();
    a.cp_a_imm8(1);
    a.ld_a_imm8(0);
    a.ld_r_imm8(Reg8::B, HALF_PAGES);
    a.jr_cc(Cond::Z, start);
    a.ld_a_imm8(HALF_PAGES);
    a.ld_r_imm8(Reg8::B, 2 * HALF_PAGES);
    a.bind(start);
    a.ldh_imm8_a(HR_ROW + 1);
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(HR_ROW);
    let store = a.label();
    a.bind(store);
    emit_offset_to_hl(a);
    a.ld_rr_imm16(Reg16::DE, WRAM_QUEUE);
    a.ld_r_imm8(Reg8::C, CHUNK);
    a.call_label(ram.copy);
    emit_bank_address(a);
    a.ld_r_r(Reg8::D, Reg8::H);
    a.ld_r_r(Reg8::E, Reg8::L);
    a.ld_rr_imm16(Reg16::HL, WRAM_QUEUE);
    emit_copy(a);
    emit_next_chunk(a, store);
    a.ret();
}

fn emit_offset_to_hl(a: &mut Sm83Asm) {
    a.ldh_a_imm8(HR_ROW);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_ROW + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
}

/// Shows the save bank and points `HL` at the offset in it.
fn emit_bank_address(a: &mut Sm83Asm) {
    a.ld_a_imm8(SAVE_BANK as u8);
    a.ld_mem16_a(0x4000);
    emit_offset_to_hl(a);
    a.ld_r_r(Reg8::A, Reg8::H);
    a.or_a_imm8(0xA0);
    a.ld_r_r(Reg8::H, Reg8::A);
}

/// Copies `CHUNK` bytes from `HL` to `DE`.
fn emit_copy(a: &mut Sm83Asm) {
    a.ld_r_imm8(Reg8::C, CHUNK);
    let byte = a.label();
    a.bind(byte);
    a.ld_a_hli();
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.dec_r(Reg8::C);
    a.jr_cc(Cond::NZ, byte);
}

/// Goes on at `next` with the next chunk, until the high byte of the offset is `B`.
fn emit_next_chunk(a: &mut Sm83Asm, next: Label) {
    a.ldh_a_imm8(HR_ROW);
    a.add_a_imm8(CHUNK);
    a.ldh_imm8_a(HR_ROW);
    a.ldh_a_imm8(HR_ROW + 1);
    a.adc_a_imm8(0);
    a.ldh_imm8_a(HR_ROW + 1);
    a.cp_a_r(Reg8::B);
    a.jp_cc_label(Cond::NZ, next);
}
