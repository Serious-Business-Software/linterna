//! Shows the picture that a game returned. The console loses what is written to video memory while it draws, so the
//! kernel finds what changed first and then writes it in VBlank, no more at once than fits in there.

use crate::sm83_asm::{Cond, Label, Reg8, Reg16, Sm83Asm, StackReg16};
use crate::sm83_runtime::{
    HR_BG_GEN, HR_CNT, HR_DMA, HR_OAM_READY, HR_QUEUE_END, HR_RAM_BANK, HR_ROW, HR_TILES_DONE,
    HR_TILES_GEN, HR_VBLANK, WRAM_ABI_PTR, WRAM_BG_SHADOW, WRAM_HEAD, WRAM_OAM_SHADOW, WRAM_QUEUE,
};
use gameboy::apu::{TRIGGER_NOISE, TRIGGER_PULSE1, TRIGGER_PULSE2, TRIGGER_WAVE};
use gameboy::ppu::{ABI_OFFSET_APU, ABI_OFFSET_BG_MAP, ABI_OFFSET_OAM, ABI_OFFSET_TILES};

const COLS: u8 = 20;
const ROWS: u8 = 18;
/// What fits in one VBlank after the OAM DMA: 48 cells of the map (3 bytes of queue each), or 8 tiles.
const QUEUE_BYTES: u8 = 48 * 3;
const TILES_AT_ONCE: u8 = 8;
const _: () = assert!(TILES_AT_ONCE * 16 <= QUEUE_BYTES && WRAM_QUEUE & 0xFF == 0);

/// Emits the interrupt handler of VBlank. It sends the sprites only when a whole new set is ready.
pub fn emit_vblank_isr(a: &mut Sm83Asm) {
    a.push(StackReg16::AF);
    a.ldh_a_imm8(HR_OAM_READY);
    a.or_a_r(Reg8::A);
    let no_sprites = a.label();
    a.jr_cc(Cond::Z, no_sprites);
    a.call_imm16(0xFF00 | u16::from(HR_DMA));
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(HR_OAM_READY);
    a.bind(no_sprites);
    a.ld_a_imm8(1);
    a.ldh_imm8_a(HR_VBLANK);
    a.pop(StackReg16::AF);
    a.reti();
}

/// Routines that reach the game's memory relative to `WRAM_ABI_PTR`.
pub struct RamLabels {
    /// Shows the byte at offset `HL` as `(HL)`. Changes `A` only.
    pub map: Label,
    /// `HL` ran out of the window, so goes on in the next bank. Changes `A` only.
    pub next_bank: Label,
    /// Copies `C` bytes from offset `HL` to `DE`.
    pub copy: Label,
}

/// Emits `present`, which shows the picture at `WRAM_ABI_PTR` and returns in VBlank, or at once while the LCD is off.
pub fn emit_present(a: &mut Sm83Asm, lbl_present: Label) -> RamLabels {
    let map_ram = a.label();
    let next_ram_bank = a.label();
    let copy_ram = a.label();
    let wait_vblank = a.label();
    let send_queue = a.label();

    a.bind(lbl_present);
    a.ld_rr_imm16(Reg16::HL, 0);
    a.ld_rr_imm16(Reg16::DE, WRAM_HEAD);
    a.ld_r_imm8(Reg8::C, ABI_OFFSET_BG_MAP as u8);
    a.call_label(copy_ram);
    emit_send_tiles(a, copy_ram, wait_vblank);
    emit_queue_cells(a, map_ram, next_ram_bank, send_queue);
    a.ld_rr_imm16(Reg16::HL, ABI_OFFSET_OAM as u16);
    a.ld_rr_imm16(Reg16::DE, WRAM_OAM_SHADOW);
    a.ld_r_imm8(Reg8::C, 160);
    a.call_label(copy_ram);
    a.ld_a_imm8(1);
    a.ldh_imm8_a(HR_OAM_READY);
    a.call_label(send_queue);
    emit_registers(a);
    a.ret();

    a.bind(map_ram);
    a.ld_a_mem16(WRAM_ABI_PTR);
    a.add_a_r(Reg8::L);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ld_a_mem16(WRAM_ABI_PTR + 1);
    a.adc_a_r(Reg8::H);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.push(StackReg16::BC);
    a.ld_a_mem16(WRAM_ABI_PTR + 2);
    a.adc_a_imm8(0);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ld_r_r(Reg8::A, Reg8::H);
    // The bank is the address >> 13.
    for _ in 0..3 {
        a.rlca();
    }
    a.and_a_imm8(0x07);
    for _ in 0..3 {
        a.sla_r(Reg8::B);
    }
    a.or_a_r(Reg8::B);
    a.pop(StackReg16::BC);
    a.ldh_imm8_a(HR_RAM_BANK);
    a.ld_mem16_a(0x4000);
    a.ld_r_r(Reg8::A, Reg8::H);
    a.and_a_imm8(0x1F);
    a.or_a_imm8(0xA0);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ret();

    a.bind(next_ram_bank);
    a.ldh_a_imm8(HR_RAM_BANK);
    a.inc_r(Reg8::A);
    a.ldh_imm8_a(HR_RAM_BANK);
    a.ld_mem16_a(0x4000);
    a.ld_r_r(Reg8::A, Reg8::H);
    a.sub_a_imm8(0x20);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ret();

    a.bind(copy_ram);
    a.call_label(map_ram);
    let byte = a.label();
    let same_bank = a.label();
    a.bind(byte);
    a.ld_a_hli();
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.bit_u3_r(6, Reg8::H);
    a.jr_cc(Cond::Z, same_bank);
    a.call_label(next_ram_bank);
    a.bind(same_bank);
    a.dec_r(Reg8::C);
    a.jr_cc(Cond::NZ, byte);
    a.ret();

    // `wait_vblank`: waits for the next VBlank to start. Changes `A` only.
    a.bind(wait_vblank);
    a.ldh_a_imm8(0x40);
    a.bit_u3_r(7, Reg8::A);
    a.ret_cc(Cond::Z);
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(HR_VBLANK);
    let wait = a.label();
    a.bind(wait);
    a.halt();
    a.ldh_a_imm8(HR_VBLANK);
    a.or_a_r(Reg8::A);
    a.jr_cc(Cond::Z, wait);
    a.ret();

    // `send_queue`: waits for VBlank and writes the queued cells of the map.
    a.bind(send_queue);
    a.call_label(wait_vblank);
    a.ldh_a_imm8(HR_QUEUE_END);
    a.or_a_r(Reg8::A);
    a.ret_cc(Cond::Z);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ld_rr_imm16(Reg16::HL, WRAM_QUEUE);
    let cell = a.label();
    a.bind(cell);
    a.ld_a_hli();
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::D, Reg8::A);
    a.ld_a_hli();
    a.ld_ind_de_a();
    a.ld_r_r(Reg8::A, Reg8::L);
    a.cp_a_r(Reg8::B);
    a.jr_cc(Cond::NZ, cell);
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(HR_QUEUE_END);
    a.ret();

    RamLabels {
        map: map_ram,
        next_bank: next_ram_bank,
        copy: copy_ram,
    }
}

/// Sends the tiles that video memory does not have yet. Tiles are only ever added, until the generation changes.
fn emit_send_tiles(a: &mut Sm83Asm, copy_ram: Label, wait_vblank: Label) {
    let same_generation = a.label();
    a.ldh_a_imm8(HR_TILES_GEN);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ld_a_mem16(WRAM_HEAD + 15);
    a.cp_a_r(Reg8::B);
    a.jr_cc(Cond::Z, same_generation);
    a.ldh_imm8_a(HR_TILES_GEN);
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(HR_TILES_DONE);
    a.ldh_imm8_a(HR_TILES_DONE + 1);
    a.bind(same_generation);

    let next = a.label();
    let some = a.label();
    let done = a.label();
    a.bind(next);
    // `HL` = tiles sent, `BC` = tiles to go
    a.ldh_a_imm8(HR_TILES_DONE);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_TILES_DONE + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ld_a_mem16(WRAM_HEAD + 12);
    a.sub_a_r(Reg8::L);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_mem16(WRAM_HEAD + 13);
    a.sbc_a_r(Reg8::H);
    a.jp_cc_label(Cond::C, done);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.or_a_r(Reg8::C);
    a.jp_cc_label(Cond::Z, done);
    let all_at_once = a.label();
    a.ld_r_r(Reg8::A, Reg8::B);
    a.or_a_r(Reg8::A);
    a.jr_cc(Cond::NZ, some);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.cp_a_imm8(TILES_AT_ONCE);
    a.jr_cc(Cond::C, all_at_once);
    a.bind(some);
    a.ld_r_imm8(Reg8::C, TILES_AT_ONCE);
    a.bind(all_at_once);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.ldh_imm8_a(HR_CNT);
    a.add_a_r(Reg8::L);
    a.ldh_imm8_a(HR_TILES_DONE);
    a.ld_r_r(Reg8::A, Reg8::H);
    a.adc_a_imm8(0);
    a.ldh_imm8_a(HR_TILES_DONE + 1);
    for _ in 0..4 {
        a.add_hl_rr(Reg16::HL); // 16 bytes a tile
        a.sla_r(Reg8::C);
    }
    a.push(StackReg16::HL);
    a.ld_rr_imm16(Reg16::DE, ABI_OFFSET_TILES as u16);
    a.add_hl_rr(Reg16::DE);
    a.ld_rr_imm16(Reg16::DE, WRAM_QUEUE);
    a.call_label(copy_ram);
    a.pop(StackReg16::DE);
    a.ld_r_r(Reg8::A, Reg8::D);
    a.add_a_imm8(0x80);
    a.ld_r_r(Reg8::D, Reg8::A);
    a.ldh_a_imm8(HR_CNT);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ld_rr_imm16(Reg16::HL, WRAM_QUEUE);
    a.call_label(wait_vblank);
    let tile = a.label();
    a.bind(tile);
    for _ in 0..15 {
        a.ld_a_hli();
        a.ld_ind_de_a();
        a.inc_r(Reg8::E);
    }
    a.ld_a_hli();
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, tile);
    a.jp_label(next);
    a.bind(done);
}

/// Compares the map with what video memory has (`WRAM_BG_SHADOW`) and queues the cells that differ.
fn emit_queue_cells(a: &mut Sm83Asm, map_ram: Label, next_ram_bank: Label, send_queue: Label) {
    let same_generation = a.label();
    a.ldh_a_imm8(HR_BG_GEN);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ld_a_mem16(WRAM_HEAD + 14);
    a.cp_a_r(Reg8::B);
    a.jp_cc_label(Cond::Z, same_generation);
    a.ldh_imm8_a(HR_BG_GEN);

    a.ld_rr_imm16(Reg16::HL, ABI_OFFSET_BG_MAP as u16);
    a.call_label(map_ram);
    a.ld_rr_imm16(Reg16::DE, WRAM_BG_SHADOW);
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(HR_ROW);
    a.ld_a_imm8(0x98);
    a.ldh_imm8_a(HR_ROW + 1);
    a.ld_r_imm8(Reg8::B, ROWS);
    let row = a.label();
    let cell = a.label();
    let next = a.label();
    let same_bank = a.label();
    let changed = a.label();
    a.bind(row);
    a.ld_r_imm8(Reg8::C, COLS);
    a.bind(cell);
    a.ld_a_ind_de();
    a.cp_a_ind_hl();
    a.jr_cc(Cond::NZ, changed);
    a.bind(next);
    a.inc_rr(Reg16::DE);
    a.inc_rr(Reg16::HL);
    a.bit_u3_r(6, Reg8::H);
    a.jr_cc(Cond::Z, same_bank);
    a.call_label(next_ram_bank);
    a.bind(same_bank);
    a.dec_r(Reg8::C);
    a.jr_cc(Cond::NZ, cell);

    // Skip the cells to the right of the screen.
    let same_page = a.label();
    a.ld_r_r(Reg8::A, Reg8::L);
    a.add_a_imm8(32 - COLS);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.jr_cc(Cond::NC, same_page);
    a.inc_r(Reg8::H);
    a.bit_u3_r(6, Reg8::H);
    a.jr_cc(Cond::Z, same_page);
    a.call_label(next_ram_bank);
    a.bind(same_page);
    a.ldh_a_imm8(HR_ROW);
    a.add_a_imm8(32);
    a.ldh_imm8_a(HR_ROW);
    a.ldh_a_imm8(HR_ROW + 1);
    a.adc_a_imm8(0);
    a.ldh_imm8_a(HR_ROW + 1);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, row);
    a.jr(same_generation);

    a.bind(changed);
    a.ld_r_ind_hl(Reg8::A);
    a.ld_ind_de_a();
    a.push(StackReg16::HL);
    a.push(StackReg16::DE);
    a.push(StackReg16::BC);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_ROW + 1);
    a.ld_r_r(Reg8::D, Reg8::A);
    a.ldh_a_imm8(HR_ROW);
    a.add_a_imm8(COLS);
    a.sub_a_r(Reg8::C);
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ld_rr_imm16(Reg16::HL, WRAM_QUEUE);
    a.ldh_a_imm8(HR_QUEUE_END);
    a.ld_r_r(Reg8::L, Reg8::A);
    for reg in [Reg8::E, Reg8::D, Reg8::B] {
        a.ld_r_r(Reg8::A, reg);
        a.ld_hli_a();
    }
    a.ld_r_r(Reg8::A, Reg8::L);
    a.ldh_imm8_a(HR_QUEUE_END);
    a.cp_a_imm8(QUEUE_BYTES);
    a.call_cc_label(Cond::Z, send_queue);
    a.pop(StackReg16::BC);
    a.pop(StackReg16::DE);
    a.pop(StackReg16::HL);
    a.jr(next);
    a.bind(same_generation);
}

/// Sets the palettes, the scroll position and the sound channels that start.
fn emit_registers(a: &mut Sm83Asm) {
    for (at, register) in [
        (5, 0x47),
        (6, 0x48),
        (7, 0x49),
        (8, 0x43),
        (9, 0x42),
        (10, 0x4B),
        (11, 0x4A),
    ] {
        a.ld_a_mem16(WRAM_HEAD + at);
        a.ldh_imm8_a(register);
    }
    let apu = WRAM_HEAD + ABI_OFFSET_APU as u16;
    for (trigger, at, register, count) in [
        (TRIGGER_PULSE1, 1, 0x10, 5),
        (TRIGGER_PULSE2, 6, 0x16, 4),
        (TRIGGER_WAVE, 10, 0x1A, 5),
        (TRIGGER_NOISE, 15, 0x20, 4),
    ] {
        let silent = a.label();
        a.ld_a_mem16(apu);
        a.and_a_imm8(trigger);
        a.jr_cc(Cond::Z, silent);
        for i in 0..count {
            a.ld_a_mem16(apu + at + u16::from(i));
            a.ldh_imm8_a(register + i);
        }
        a.bind(silent);
    }
}
