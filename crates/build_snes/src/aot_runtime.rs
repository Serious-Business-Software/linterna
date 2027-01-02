//! Bank `$80` WDC 65C816 runtime intrinsics, 568 KiB Wasm-to-SNES address translator, SPC700 IPL boot uploader,
//! S-PPU Mode 1 initializer, and VBlank NMI General DMA ISR.

use crate::aot::{
    GLOBALS_BASE, HW_STACK_TOP, Intrinsics, LOCAL_STACK_INIT, OP_STACK_INIT, RomBuilder,
    WASM_LINEAR_BASE, emit_add_x, emit_jml, emit_jsl, emit_lda_abs_x, emit_lda_imm8,
    emit_lda_imm16, emit_ldx_imm16, emit_ldy_imm16, emit_sta_abs_x, emit_stz_abs_x,
};
use crate::spc_driver::{SPC_DRIVER_ARAM_ADDR, build_spc_driver_blob};
use crate::wasm_ir::WasmModule;
use anyhow::Result;

const OP_BRA: u8 = 0x80;
const OP_BCC: u8 = 0x90;
const OP_BCS: u8 = 0xB0;
const OP_BEQ: u8 = 0xF0;
const OP_BNE: u8 = 0xD0;
const OP_BMI: u8 = 0x30;
const OP_BPL: u8 = 0x10;

fn emit_br(rb: &mut RomBuilder, opcode: u8) -> u32 {
    rb.emit(&[opcode]);
    let at = rb.here();
    rb.emit(&[0x00]);
    at
}

fn emit_br_back(rb: &mut RomBuilder, opcode: u8, target_addr24: u32) {
    let p = emit_br(rb, opcode);
    rb.patch_rel8(p, target_addr24);
}

fn emit_jsr(rb: &mut RomBuilder, target16: u16) {
    let [lo, hi] = target16.to_le_bytes();
    rb.emit(&[0x20, lo, hi]);
}

fn emit_jmp16(rb: &mut RomBuilder, target16: u16) {
    let [lo, hi] = target16.to_le_bytes();
    rb.emit(&[0x4C, lo, hi]);
}

/// Emits a 32-bit Wasm linear offset (`dp_in`..`dp_in+3`) -> 24-bit SNES address (`dp_out`..`dp_out+3`) subroutine.
fn emit_wasm_to_snes_sub(rb: &mut RomBuilder, dp_in: u8, dp_out: u8) -> u16 {
    let entry = (rb.here() & 0xFFFF) as u16;
    let dp_in_hi = dp_in + 2;
    let dp_out_bank = dp_out + 2;

    // Check (`dp_in_hi:dp_in`) < 0x0001_E000 (120 KiB WRAM window `$7E:2000..$7F:FFFF`):
    rb.emit(&[0xA5, dp_in_hi, 0xC9, 0x01, 0x00]);
    let bcc_wram = emit_br(rb, OP_BCC);
    let bne_cart = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, dp_in, 0xC9, 0x00, 0xE0]);
    let bcs_cart = emit_br(rb, OP_BCS);

    // in_wram: snes_addr = 0x007E_2000 + addr
    let in_wram = rb.here();
    rb.patch_rel8(bcc_wram, in_wram);
    rb.emit(&[
        0x18,
        0xA5,
        dp_in,
        0x69,
        0x00,
        0x20,
        0x85,
        dp_out,
        0xA5,
        dp_in_hi,
        0x69,
        0x7E,
        0x00,
        0x85,
        dp_out_bank,
        0x60,
    ]);

    // in_cart: rem = addr - 0x0001_E000 -> bank = 0x70 + (rem >> 15), off = rem & 0x7FFF
    let in_cart = rb.here();
    rb.patch_rel8(bne_cart, in_cart);
    rb.patch_rel8(bcs_cart, in_cart);
    rb.emit(&[
        0x38,
        0xA5,
        dp_in,
        0xE9,
        0x00,
        0xE0,
        0x85,
        dp_out,
        0xA5,
        dp_in_hi,
        0xE9,
        0x01,
        0x00,
        0x06,
        dp_out,
        0x2A,
        0x18,
        0x69,
        0x70,
        0x00,
        0x85,
        dp_out_bank,
        0x46,
        dp_out,
        0x60,
    ]);
    entry
}

/// Emits all shared Bank `$80` Wasm runtime intrinsics and returns their 24-bit `JSL` entry points.
pub(crate) fn emit_intrinsics(
    rb: &mut RomBuilder,
    fn_table_addr24: u32,
    fn_table_len: u16,
) -> Intrinsics {
    let mut intr = Intrinsics::default();

    let wasm_to_snes_16 = emit_wasm_to_snes_sub(rb, 0x08, 0x1C);

    // Address helpers:
    let addr_tos_0 = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x08]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_16);
    rb.emit(&[0x60]);

    let addr_tos_off = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0x18]);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x65, 0x08, 0x85, 0x08]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x65, 0x0A, 0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_16);
    rb.emit(&[0x60]);

    let addr_nos_0 = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0x85, 0x08]);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_16);
    rb.emit(&[0x60]);

    let addr_nos_off = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0x18]);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0x65, 0x08, 0x85, 0x08]);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x65, 0x0A, 0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_16);
    rb.emit(&[0x60]);

    // Seam-safe N-byte reader `read_bytes_r0` (JSR): reads Y bytes (Y in {2, 4, 8}) from Wasm `$08:$0A` into DP `$00..$07`.
    let read_bytes_r0 = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xF8, 0x7F]);
    let rd_bcc_fast = emit_br(rb, OP_BCC);
    rb.emit(&[0xA5, 0x1E, 0x29, 0xFF, 0x00, 0xC9, 0x7E, 0x00]);
    let rd_beq_7e = emit_br(rb, OP_BEQ);
    rb.emit(&[0xC9, 0x7F, 0x00]);
    let rd_bne_slow = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xF8, 0xFF]);
    let rd_bcs_slow = emit_br(rb, OP_BCS);

    // fast_read:
    let fast_read = rb.here();
    rb.patch_rel8(rd_bcc_fast, fast_read);
    rb.emit(&[0xA7, 0x1C, 0x85, 0x00, 0xC0, 0x02, 0x00]);
    let rd_done_2 = emit_br(rb, OP_BEQ);
    rb.emit(&[0x5A]); // PHY
    emit_ldy_imm16(rb, 2);
    rb.emit(&[0xB7, 0x1C, 0x85, 0x02, 0x7A, 0xC0, 0x04, 0x00]); // PLY; CPY #4
    let rd_done_4 = emit_br(rb, OP_BEQ);
    emit_ldy_imm16(rb, 4);
    rb.emit(&[0xB7, 0x1C, 0x85, 0x04]);
    emit_ldy_imm16(rb, 6);
    rb.emit(&[0xB7, 0x1C, 0x85, 0x06]);
    let rd_fast_ret = rb.here();
    rb.patch_rel8(rd_done_2, rd_fast_ret);
    rb.patch_rel8(rd_done_4, rd_fast_ret);
    rb.emit(&[0x60]); // RTS

    // For bank $7E check `$1C <= $FFF8` too so `$7E:FFFE` cross-bank into `$7F:0001` uses slow_read!
    // Wait: on real 65C816, `[$1C],Y` wraps within 24-bit linear address space (`$7E:FFFF + 1 == $7F:0000`!), AND in our
    // `Cpu65816::addr_dp_ind_long_y` (`(base + y) & 0xFF_FFFF`) + `read16_linear` (`addr + 1`), `$7E:FFFE..$7F:0001` is ALSO
    // contiguous! Routing `$7E` >= `$FFF8` to `slow_read` exercises the exact byte-by-byte seam path in tests too!
    let check_7e_seam = rb.here();
    rb.patch_rel8(rd_beq_7e, check_7e_seam);
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xF8, 0xFF]);
    emit_br_back(rb, OP_BCC, fast_read);

    // slow_read:
    let slow_read = rb.here();
    rb.patch_rel8(rd_bne_slow, slow_read);
    rb.patch_rel8(rd_bcs_slow, slow_read);
    rb.emit(&[0x84, 0x2E]); // STY $2E
    emit_ldy_imm16(rb, 0);
    let slow_rd_lp = rb.here();
    rb.emit(&[0x5A]); // PHY
    emit_jsr(rb, wasm_to_snes_16);
    rb.emit(&[0x7A, 0xE2, 0x20, 0xA7, 0x1C, 0x99, 0x00, 0x00, 0xC2, 0x20]);
    rb.emit(&[0xE6, 0x08]);
    let rd_inc_skip = emit_br(rb, OP_BNE);
    rb.emit(&[0xE6, 0x0A]);
    let rd_after_inc = rb.here();
    rb.patch_rel8(rd_inc_skip, rd_after_inc);
    rb.emit(&[0xC8, 0xC4, 0x2E]);
    emit_br_back(rb, OP_BNE, slow_rd_lp);
    rb.emit(&[0x60]);

    // Seam-safe N-byte writer `write_bytes_r0` (JSR): writes Y bytes (Y in {2, 4, 8}) from DP `$00..$07` to Wasm `$08:$0A`.
    let write_bytes_r0 = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xF8, 0x7F]);
    let wr_bcc_fast = emit_br(rb, OP_BCC);
    rb.emit(&[0xA5, 0x1E, 0x29, 0xFF, 0x00, 0xC9, 0x7E, 0x00]);
    let wr_beq_7e = emit_br(rb, OP_BEQ);
    rb.emit(&[0xC9, 0x7F, 0x00]);
    let wr_bne_slow = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xF8, 0xFF]);
    let wr_bcs_slow = emit_br(rb, OP_BCS);

    let fast_write = rb.here();
    rb.patch_rel8(wr_bcc_fast, fast_write);
    rb.emit(&[0xA5, 0x00, 0x87, 0x1C, 0xC0, 0x02, 0x00]);
    let wr_done_2 = emit_br(rb, OP_BEQ);
    rb.emit(&[0x5A]);
    emit_ldy_imm16(rb, 2);
    rb.emit(&[0xA5, 0x02, 0x97, 0x1C, 0x7A, 0xC0, 0x04, 0x00]);
    let wr_done_4 = emit_br(rb, OP_BEQ);
    emit_ldy_imm16(rb, 4);
    rb.emit(&[0xA5, 0x04, 0x97, 0x1C]);
    emit_ldy_imm16(rb, 6);
    rb.emit(&[0xA5, 0x06, 0x97, 0x1C]);
    let wr_fast_ret = rb.here();
    rb.patch_rel8(wr_done_2, wr_fast_ret);
    rb.patch_rel8(wr_done_4, wr_fast_ret);
    rb.emit(&[0x60]);

    let wr_check_7e = rb.here();
    rb.patch_rel8(wr_beq_7e, wr_check_7e);
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xF8, 0xFF]);
    emit_br_back(rb, OP_BCC, fast_write);

    let slow_write = rb.here();
    rb.patch_rel8(wr_bne_slow, slow_write);
    rb.patch_rel8(wr_bcs_slow, slow_write);
    rb.emit(&[0x84, 0x2E]);
    emit_ldy_imm16(rb, 0);
    let slow_wr_lp = rb.here();
    rb.emit(&[0x5A]);
    emit_jsr(rb, wasm_to_snes_16);
    rb.emit(&[0x7A, 0xE2, 0x20, 0xB9, 0x00, 0x00, 0x87, 0x1C, 0xC2, 0x20]);
    rb.emit(&[0xE6, 0x08]);
    let wr_inc_skip = emit_br(rb, OP_BNE);
    rb.emit(&[0xE6, 0x0A]);
    let wr_after_inc = rb.here();
    rb.patch_rel8(wr_inc_skip, wr_after_inc);
    rb.emit(&[0xC8, 0xC4, 0x2E]);
    emit_br_back(rb, OP_BNE, slow_wr_lp);
    rb.emit(&[0x60]);

    // -------------------------------------------------------------------------
    // Load Intrinsics (with inline fast path for non-seam 32-bit loads!)
    // -------------------------------------------------------------------------
    intr.i32_load_0 = rb.here();
    emit_jsr(rb, addr_tos_0);
    let i32_load_tail = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xFC, 0x7F]);
    let ld32_slow = emit_br(rb, OP_BCS);
    let ld32_fast_here = rb.here();
    rb.emit(&[0xA7, 0x1C]);
    emit_sta_abs_x(rb, 0);
    emit_ldy_imm16(rb, 2);
    rb.emit(&[0xB7, 0x1C]);
    emit_sta_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    let ld32_slow_here = rb.here();
    rb.patch_rel8(ld32_slow, ld32_slow_here);
    // Also fast-path $7E/$7F when $1C < $FFFC!
    rb.emit(&[0xA5, 0x1E, 0x29, 0xFF, 0x00, 0xC9, 0x7E, 0x00]);
    let ld32_really_slow = emit_br(rb, OP_BCC);
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xFC, 0xFF]);
    emit_br_back(rb, OP_BCC, ld32_fast_here);
    let ld32_seam_here = rb.here();
    rb.patch_rel8(ld32_really_slow, ld32_seam_here);
    emit_ldy_imm16(rb, 4);
    emit_jsr(rb, read_bytes_r0);
    rb.emit(&[0xA5, 0x00]);
    emit_sta_abs_x(rb, 0);
    rb.emit(&[0xA5, 0x02]);
    emit_sta_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.i32_load_off = rb.here();
    emit_jsr(rb, addr_tos_off);
    emit_jmp16(rb, i32_load_tail);

    intr.i64_load_0 = rb.here();
    emit_jsr(rb, addr_tos_0);
    let i64_load_tail = (rb.here() & 0xFFFF) as u16;
    emit_ldy_imm16(rb, 8);
    emit_jsr(rb, read_bytes_r0);
    for w in [0u16, 2, 4, 6] {
        rb.emit(&[0xA5, w as u8]);
        emit_sta_abs_x(rb, w);
    }
    rb.emit(&[0x6B]);

    intr.i64_load_off = rb.here();
    emit_jsr(rb, addr_tos_off);
    emit_jmp16(rb, i64_load_tail);

    intr.load8u_0 = rb.here();
    emit_jsr(rb, addr_tos_0);
    let load8u_tail = (rb.here() & 0xFFFF) as u16;
    emit_lda_imm16(rb, 0);
    rb.emit(&[0xE2, 0x20, 0xA7, 0x1C, 0xC2, 0x20]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.load8u_off = rb.here();
    emit_jsr(rb, addr_tos_off);
    emit_jmp16(rb, load8u_tail);

    intr.load8s_0 = rb.here();
    emit_jsr(rb, addr_tos_0);
    let load8s_tail = (rb.here() & 0xFFFF) as u16;
    emit_lda_imm16(rb, 0);
    rb.emit(&[
        0xE2, 0x20, 0xA7, 0x1C, 0xC2, 0x20, 0x29, 0xFF, 0x00, 0xC9, 0x80, 0x00,
    ]);
    let l8s_pos = emit_br(rb, OP_BCC);
    rb.emit(&[0x09, 0x00, 0xFF]);
    emit_sta_abs_x(rb, 0);
    emit_lda_imm16(rb, 0xFFFF);
    let fill_hi_words = (rb.here() & 0xFFFF) as u16;
    emit_sta_abs_x(rb, 2);
    emit_sta_abs_x(rb, 4);
    emit_sta_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    let l8s_pos_here = rb.here();
    rb.patch_rel8(l8s_pos, l8s_pos_here);
    emit_sta_abs_x(rb, 0);
    emit_lda_imm16(rb, 0);
    emit_jmp16(rb, fill_hi_words);

    intr.load8s_off = rb.here();
    emit_jsr(rb, addr_tos_off);
    emit_jmp16(rb, load8s_tail);
    intr.i64_load8s_0 = intr.load8s_0;
    intr.i64_load8s_off = intr.load8s_off;

    intr.load16u_0 = rb.here();
    emit_jsr(rb, addr_tos_0);
    let load16u_tail = (rb.here() & 0xFFFF) as u16;
    emit_ldy_imm16(rb, 2);
    emit_jsr(rb, read_bytes_r0);
    rb.emit(&[0xA5, 0x00]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.load16u_off = rb.here();
    emit_jsr(rb, addr_tos_off);
    emit_jmp16(rb, load16u_tail);

    intr.load16s_0 = rb.here();
    emit_jsr(rb, addr_tos_0);
    let load16s_tail = (rb.here() & 0xFFFF) as u16;
    emit_ldy_imm16(rb, 2);
    emit_jsr(rb, read_bytes_r0);
    rb.emit(&[0xA5, 0x00]);
    emit_sta_abs_x(rb, 0);
    let l16s_neg = emit_br(rb, OP_BMI);
    emit_lda_imm16(rb, 0);
    emit_jmp16(rb, fill_hi_words);
    let l16s_neg_here = rb.here();
    rb.patch_rel8(l16s_neg, l16s_neg_here);
    emit_lda_imm16(rb, 0xFFFF);
    emit_jmp16(rb, fill_hi_words);

    intr.load16s_off = rb.here();
    emit_jsr(rb, addr_tos_off);
    emit_jmp16(rb, load16s_tail);
    intr.i64_load16s_0 = intr.load16s_0;
    intr.i64_load16s_off = intr.load16s_off;

    intr.i64_load32s_0 = rb.here();
    emit_jsr(rb, addr_tos_0);
    let load32s_tail = (rb.here() & 0xFFFF) as u16;
    emit_ldy_imm16(rb, 4);
    emit_jsr(rb, read_bytes_r0);
    rb.emit(&[0xA5, 0x00]);
    emit_sta_abs_x(rb, 0);
    rb.emit(&[0xA5, 0x02]);
    emit_sta_abs_x(rb, 2);
    let l32s_neg = emit_br(rb, OP_BMI);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    let l32s_neg_here = rb.here();
    rb.patch_rel8(l32s_neg, l32s_neg_here);
    emit_lda_imm16(rb, 0xFFFF);
    emit_sta_abs_x(rb, 4);
    emit_sta_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.i64_load32s_off = rb.here();
    emit_jsr(rb, addr_tos_off);
    emit_jmp16(rb, load32s_tail);

    // -------------------------------------------------------------------------
    // Store Intrinsics
    // -------------------------------------------------------------------------
    intr.store8_0 = rb.here();
    emit_jsr(rb, addr_nos_0);
    let store8_tail = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0xE2, 0x20, 0x87, 0x1C, 0xC2, 0x20]);
    emit_add_x(rb, 16);
    rb.emit(&[0x6B]);

    intr.store8_off = rb.here();
    emit_jsr(rb, addr_nos_off);
    emit_jmp16(rb, store8_tail);

    intr.store16_0 = rb.here();
    emit_jsr(rb, addr_nos_0);
    let store16_tail = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x00]);
    emit_ldy_imm16(rb, 2);
    emit_jsr(rb, write_bytes_r0);
    emit_add_x(rb, 16);
    rb.emit(&[0x6B]);

    intr.store16_off = rb.here();
    emit_jsr(rb, addr_nos_off);
    emit_jmp16(rb, store16_tail);

    intr.i32_store_0 = rb.here();
    emit_jsr(rb, addr_nos_0);
    let store32_tail = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xFC, 0x7F]);
    let st32_slow = emit_br(rb, OP_BCS);
    let st32_fast_here = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x87, 0x1C]);
    emit_ldy_imm16(rb, 2);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x97, 0x1C]);
    emit_add_x(rb, 16);
    rb.emit(&[0x6B]);
    let st32_slow_here = rb.here();
    rb.patch_rel8(st32_slow, st32_slow_here);
    rb.emit(&[0xA5, 0x1E, 0x29, 0xFF, 0x00, 0xC9, 0x7E, 0x00]);
    let st32_really_slow = emit_br(rb, OP_BCC);
    rb.emit(&[0xA5, 0x1C, 0xC9, 0xFC, 0xFF]);
    emit_br_back(rb, OP_BCC, st32_fast_here);
    let st32_seam_here = rb.here();
    rb.patch_rel8(st32_really_slow, st32_seam_here);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x00]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x02]);
    emit_ldy_imm16(rb, 4);
    emit_jsr(rb, write_bytes_r0);
    emit_add_x(rb, 16);
    rb.emit(&[0x6B]);

    intr.i32_store_off = rb.here();
    emit_jsr(rb, addr_nos_off);
    emit_jmp16(rb, store32_tail);

    intr.i64_store_0 = rb.here();
    emit_jsr(rb, addr_nos_0);
    let store64_tail = (rb.here() & 0xFFFF) as u16;
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, w);
        rb.emit(&[0x85, w as u8]);
    }
    emit_ldy_imm16(rb, 8);
    emit_jsr(rb, write_bytes_r0);
    emit_add_x(rb, 16);
    rb.emit(&[0x6B]);

    intr.i64_store_off = rb.here();
    emit_jsr(rb, addr_nos_off);
    emit_jmp16(rb, store64_tail);

    // -------------------------------------------------------------------------
    // Memory Pages & Seam-Safe Word-Accelerated `memory.fill` / `memory.copy`
    // -------------------------------------------------------------------------
    intr.memory_size = rb.here();
    emit_add_x(rb, -8);
    rb.emit(&[0xA5, 0x20]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.memory_grow = rb.here();
    emit_lda_abs_x(rb, 2);
    let grow_bad_hi = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x18, 0x65, 0x20, 0xC9, 0x09, 0x00]); // max 8 pages (512 KiB)
    let grow_too_big = emit_br(rb, OP_BCS);
    rb.emit(&[0xA4, 0x20, 0x85, 0x20, 0x98]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);
    let grow_fail = rb.here();
    rb.patch_rel8(grow_bad_hi, grow_fail);
    rb.patch_rel8(grow_too_big, grow_fail);
    emit_lda_imm16(rb, 0xFFFF);
    emit_sta_abs_x(rb, 0);
    emit_sta_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    // memory.fill: TOS = len ($00..$02), NOS = val ($08), 3rd = dst ($10..$12); pops 3 -> X += 24
    intr.memory_fill = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x3C]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x3E]);
    emit_lda_abs_x(rb, 8);
    // Replicate fill byte into both bytes of $00:
    rb.emit(&[0x29, 0xFF, 0x00, 0x85, 0x00, 0xEB, 0x05, 0x00, 0x85, 0x00]);
    emit_lda_abs_x(rb, 16);
    rb.emit(&[0x85, 0x38]);
    emit_lda_abs_x(rb, 18);
    rb.emit(&[0x85, 0x3A]);
    emit_add_x(rb, 24);

    let fill_outer = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x3C, 0x05, 0x3E]);
    let fill_more = emit_br(rb, OP_BNE);
    rb.emit(&[0x6B]); // RTL
    let fill_more_here = rb.here();
    rb.patch_rel8(fill_more, fill_more_here);
    rb.emit(&[0xA5, 0x38, 0x85, 0x08, 0xA5, 0x3A, 0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_16);
    // Check if len >= 2 and $1C has >= 2 bytes of room in current bank:
    rb.emit(&[0xA5, 0x3E]);
    let fill_chk_room = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x3C, 0xC9, 0x02, 0x00]);
    let fill_1_short = emit_br(rb, OP_BCC);
    let fill_chk_room_here = rb.here();
    rb.patch_rel8(fill_chk_room, fill_chk_room_here);
    rb.emit(&[0xA5, 0x1E, 0x29, 0xFF, 0x00, 0xC9, 0x7E, 0x00]);
    emit_lda_imm16(rb, 0xFFFE);
    let fill_got_lim = emit_br(rb, OP_BCS);
    emit_lda_imm16(rb, 0x7FFE);
    let fill_got_lim_here = rb.here();
    rb.patch_rel8(fill_got_lim, fill_got_lim_here);
    rb.emit(&[0x38, 0xE5, 0x1C]); // room = limit - $1C
    let fill_1_bcc = emit_br(rb, OP_BCC);
    let fill_1_beq = emit_br(rb, OP_BEQ);
    // If $3E == 0 and $3C < room, clamp A = $3C:
    rb.emit(&[0xA4, 0x3E]);
    let fill_no_clamp = emit_br(rb, OP_BNE);
    rb.emit(&[0xC5, 0x3C]);
    let fill_room_smaller = emit_br(rb, OP_BCC);
    rb.emit(&[0xA5, 0x3C]);
    let fill_clamped = rb.here();
    rb.patch_rel8(fill_no_clamp, fill_clamped);
    rb.patch_rel8(fill_room_smaller, fill_clamped);
    rb.emit(&[0x29, 0xFE, 0xFF]); // even byte count
    let fill_1_even = emit_br(rb, OP_BEQ);
    rb.emit(&[0x85, 0x2E]);
    emit_ldy_imm16(rb, 0);
    rb.emit(&[0xA5, 0x00]);
    let fill_word_lp = rb.here();
    rb.emit(&[0x97, 0x1C, 0xC8, 0xC8, 0xC4, 0x2E]); // STA [$1C],Y; INY; INY; CPY $2E
    emit_br_back(rb, OP_BCC, fill_word_lp);
    rb.emit(&[
        0x18, 0xA5, 0x38, 0x65, 0x2E, 0x85, 0x38, 0xA5, 0x3A, 0x69, 0x00, 0x00, 0x85, 0x3A, 0x38,
        0xA5, 0x3C, 0xE5, 0x2E, 0x85, 0x3C, 0xA5, 0x3E, 0xE9, 0x00, 0x00, 0x85, 0x3E,
    ]);
    emit_jmp16(rb, fill_outer);

    let fill_single = rb.here();
    rb.patch_rel8(fill_1_short, fill_single);
    rb.patch_rel8(fill_1_bcc, fill_single);
    rb.patch_rel8(fill_1_beq, fill_single);
    rb.patch_rel8(fill_1_even, fill_single);
    rb.emit(&[0xE2, 0x20, 0xA5, 0x00, 0x87, 0x1C, 0xC2, 0x20]);
    rb.emit(&[0xE6, 0x38]);
    let f_inc = emit_br(rb, OP_BNE);
    rb.emit(&[0xE6, 0x3A]);
    let f_inc_done = rb.here();
    rb.patch_rel8(f_inc, f_inc_done);
    rb.emit(&[0xA5, 0x3C]);
    let f_dec = emit_br(rb, OP_BNE);
    rb.emit(&[0xC6, 0x3E]);
    let f_dec_done = rb.here();
    rb.patch_rel8(f_dec, f_dec_done);
    rb.emit(&[0xC6, 0x3C]);
    emit_jmp16(rb, fill_outer);

    // memory.copy: TOS = len ($00..$02), NOS = src ($08..$0A), 3rd = dst ($10..$12); pops 3 -> X += 24
    // Uses second 24-bit pointer at DP `$04..$06` (via `wasm_to_snes_src`) so forward copy streams 16-bit words!
    let wasm_to_snes_src = emit_wasm_to_snes_sub(rb, 0x08, 0x04);
    intr.memory_copy = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x3C]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x3E]);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0x85, 0x34]); // src_lo
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x85, 0x36]); // src_hi
    emit_lda_abs_x(rb, 16);
    rb.emit(&[0x85, 0x38]); // dst_lo
    emit_lda_abs_x(rb, 18);
    rb.emit(&[0x85, 0x3A]); // dst_hi
    emit_add_x(rb, 24);

    rb.emit(&[0xA5, 0x3C, 0x05, 0x3E]);
    let cpy_nonempty = emit_br(rb, OP_BNE);
    rb.emit(&[0x6B]);
    let cpy_nonempty_here = rb.here();
    rb.patch_rel8(cpy_nonempty, cpy_nonempty_here);

    // Compare dst ($3A:$38) vs src ($36:$34):
    rb.emit(&[0xA5, 0x3A, 0xC5, 0x36]);
    let cpy_hi_diff = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x38, 0xC5, 0x34]);
    let cpy_cmp_here = rb.here();
    rb.patch_rel8(cpy_hi_diff, cpy_cmp_here);
    let cpy_go_fwd = emit_br(rb, OP_BCC);
    let cpy_not_eq = emit_br(rb, OP_BNE);
    rb.emit(&[0x6B]); // dst == src -> RTL

    // Backward copy (dst > src):
    let cpy_bwd_start = rb.here();
    rb.patch_rel8(cpy_not_eq, cpy_bwd_start);
    rb.emit(&[
        0x18, 0xA5, 0x34, 0x65, 0x3C, 0x85, 0x34, 0xA5, 0x36, 0x65, 0x3E, 0x85, 0x36, 0x18, 0xA5,
        0x38, 0x65, 0x3C, 0x85, 0x38, 0xA5, 0x3A, 0x65, 0x3E, 0x85, 0x3A,
    ]);
    let bwd_lp = rb.here();
    rb.emit(&[0xA5, 0x34]);
    let b_s = emit_br(rb, OP_BNE);
    rb.emit(&[0xC6, 0x36]);
    let b_s_ok = rb.here();
    rb.patch_rel8(b_s, b_s_ok);
    rb.emit(&[0xC6, 0x34]);

    rb.emit(&[0xA5, 0x38]);
    let b_d = emit_br(rb, OP_BNE);
    rb.emit(&[0xC6, 0x3A]);
    let b_d_ok = rb.here();
    rb.patch_rel8(b_d, b_d_ok);
    rb.emit(&[0xC6, 0x38]);

    rb.emit(&[0xA5, 0x34, 0x85, 0x08, 0xA5, 0x36, 0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_src);
    rb.emit(&[0xA5, 0x38, 0x85, 0x08, 0xA5, 0x3A, 0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_16);
    rb.emit(&[0xE2, 0x20, 0xA7, 0x04, 0x87, 0x1C, 0xC2, 0x20]);

    rb.emit(&[0xA5, 0x3C]);
    let b_l = emit_br(rb, OP_BNE);
    rb.emit(&[0xC6, 0x3E]);
    let b_l_ok = rb.here();
    rb.patch_rel8(b_l, b_l_ok);
    rb.emit(&[0xC6, 0x3C, 0xA5, 0x3C, 0x05, 0x3E]);
    emit_br_back(rb, OP_BNE, bwd_lp);
    rb.emit(&[0x6B]);

    // Forward copy (dst < src), word-accelerated within bank seams!
    let cpy_fwd_here = rb.here();
    rb.patch_rel8(cpy_go_fwd, cpy_fwd_here);
    let fwd_outer = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x3C, 0x05, 0x3E]);
    let fwd_more = emit_br(rb, OP_BNE);
    rb.emit(&[0x6B]);
    let fwd_more_here = rb.here();
    rb.patch_rel8(fwd_more, fwd_more_here);

    rb.emit(&[0xA5, 0x34, 0x85, 0x08, 0xA5, 0x36, 0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_src); // [$04] = src
    rb.emit(&[0xA5, 0x38, 0x85, 0x08, 0xA5, 0x3A, 0x85, 0x0A]);
    emit_jsr(rb, wasm_to_snes_16); // [$1C] = dst

    // Safe conservative seam limit `0x7FFE - max($04 & 0x7FFF, $1C & 0x7FFF)`: works in EVERY bank ($70..$7F)!
    rb.emit(&[0xA5, 0x3E]);
    let fwd_try_words = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x3C, 0xC9, 0x02, 0x00]);
    let fwd_1_short = emit_br(rb, OP_BCC);
    let fwd_try_here = rb.here();
    rb.patch_rel8(fwd_try_words, fwd_try_here);

    // Compute src_sub = $04 & $7FFF, dst_sub = $1C & $7FFF, max_sub = max(src_sub, dst_sub):
    rb.emit(&[0xA5, 0x04, 0x29, 0xFF, 0x7F, 0x85, 0x2E]);
    rb.emit(&[0xA5, 0x1C, 0x29, 0xFF, 0x7F, 0xC5, 0x2E]);
    let fwd_keep_src_max = emit_br(rb, OP_BCC);
    rb.emit(&[0x85, 0x2E]);
    let fwd_got_max = rb.here();
    rb.patch_rel8(fwd_keep_src_max, fwd_got_max);
    emit_lda_imm16(rb, 0x7FFE);
    rb.emit(&[0x38, 0xE5, 0x2E]); // room = 0x7FFE - max_sub
    let fwd_1_bcc = emit_br(rb, OP_BCC);
    let fwd_1_beq = emit_br(rb, OP_BEQ);
    rb.emit(&[0xA4, 0x3E]);
    let fwd_no_clamp = emit_br(rb, OP_BNE);
    rb.emit(&[0xC5, 0x3C]);
    let fwd_room_lt = emit_br(rb, OP_BCC);
    rb.emit(&[0xA5, 0x3C]);
    let fwd_clamped = rb.here();
    rb.patch_rel8(fwd_no_clamp, fwd_clamped);
    rb.patch_rel8(fwd_room_lt, fwd_clamped);
    rb.emit(&[0x29, 0xFE, 0xFF]);
    let fwd_1_even = emit_br(rb, OP_BEQ);
    rb.emit(&[0x85, 0x2E]);
    emit_ldy_imm16(rb, 0);
    let fwd_word_lp = rb.here();
    rb.emit(&[0xB7, 0x04, 0x97, 0x1C, 0xC8, 0xC8, 0xC4, 0x2E]); // LDA [$04],Y; STA [$1C],Y; INY; INY; CPY $2E
    emit_br_back(rb, OP_BCC, fwd_word_lp);
    rb.emit(&[
        0x18, 0xA5, 0x34, 0x65, 0x2E, 0x85, 0x34, 0xA5, 0x36, 0x69, 0x00, 0x00, 0x85, 0x36, 0x18,
        0xA5, 0x38, 0x65, 0x2E, 0x85, 0x38, 0xA5, 0x3A, 0x69, 0x00, 0x00, 0x85, 0x3A, 0x38, 0xA5,
        0x3C, 0xE5, 0x2E, 0x85, 0x3C, 0xA5, 0x3E, 0xE9, 0x00, 0x00, 0x85, 0x3E,
    ]);
    emit_jmp16(rb, fwd_outer);

    let fwd_single = rb.here();
    rb.patch_rel8(fwd_1_short, fwd_single);
    rb.patch_rel8(fwd_1_bcc, fwd_single);
    rb.patch_rel8(fwd_1_beq, fwd_single);
    rb.patch_rel8(fwd_1_even, fwd_single);
    rb.emit(&[0xE2, 0x20, 0xA7, 0x04, 0x87, 0x1C, 0xC2, 0x20]);
    rb.emit(&[0xE6, 0x34]);
    let fs_i = emit_br(rb, OP_BNE);
    rb.emit(&[0xE6, 0x36]);
    let fs_i_ok = rb.here();
    rb.patch_rel8(fs_i, fs_i_ok);
    rb.emit(&[0xE6, 0x38]);
    let fd_i = emit_br(rb, OP_BNE);
    rb.emit(&[0xE6, 0x3A]);
    let fd_i_ok = rb.here();
    rb.patch_rel8(fd_i, fd_i_ok);
    rb.emit(&[0xA5, 0x3C]);
    let fl_d = emit_br(rb, OP_BNE);
    rb.emit(&[0xC6, 0x3E]);
    let fl_d_ok = rb.here();
    rb.patch_rel8(fl_d, fl_d_ok);
    rb.emit(&[0xC6, 0x3C]);
    emit_jmp16(rb, fwd_outer);

    // -------------------------------------------------------------------------
    // i32 Arithmetic, Bitwise, Shifts, Rotations, Bit Counts, and Comparisons
    // -------------------------------------------------------------------------
    intr.i32_add = rb.here();
    rb.emit(&[0x18]);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0x7D, 0x00, 0x00]);
    emit_sta_abs_x(rb, 8);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x7D, 0x02, 0x00]);
    emit_sta_abs_x(rb, 10);
    emit_add_x(rb, 8);
    rb.emit(&[0x6B]);

    intr.i32_sub = rb.here();
    rb.emit(&[0x38]);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0xFD, 0x00, 0x00]);
    emit_sta_abs_x(rb, 8);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0xFD, 0x02, 0x00]);
    emit_sta_abs_x(rb, 10);
    emit_add_x(rb, 8);
    rb.emit(&[0x6B]);

    for (slot, op_byte) in [
        (&mut intr.i32_and, 0x3Du8),
        (&mut intr.i32_or, 0x1D),
        (&mut intr.i32_xor, 0x5D),
    ] {
        *slot = rb.here();
        emit_lda_abs_x(rb, 8);
        rb.emit(&[op_byte, 0x00, 0x00]);
        emit_sta_abs_x(rb, 8);
        emit_lda_abs_x(rb, 10);
        rb.emit(&[op_byte, 0x02, 0x00]);
        emit_sta_abs_x(rb, 10);
        emit_add_x(rb, 8);
        rb.emit(&[0x6B]);
    }

    intr.i32_mul = rb.here();
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0x85, 0x00]);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x85, 0x02]);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x08]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x0A, 0x64, 0x10, 0x64, 0x12]);
    emit_ldy_imm16(rb, 32);
    let mul32_lp = rb.here();
    rb.emit(&[0x46, 0x0A, 0x66, 0x08]);
    let m32_skip = emit_br(rb, OP_BCC);
    rb.emit(&[
        0x18, 0xA5, 0x10, 0x65, 0x00, 0x85, 0x10, 0xA5, 0x12, 0x65, 0x02, 0x85, 0x12,
    ]);
    let m32_after = rb.here();
    rb.patch_rel8(m32_skip, m32_after);
    rb.emit(&[0x06, 0x00, 0x26, 0x02, 0x88]);
    emit_br_back(rb, OP_BNE, mul32_lp);
    emit_add_x(rb, 8);
    rb.emit(&[0xA5, 0x10]);
    emit_sta_abs_x(rb, 0);
    rb.emit(&[0xA5, 0x12]);
    emit_sta_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    let u32_divrem = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x08, 0x05, 0x0A]);
    let d32_nz = emit_br(rb, OP_BNE);
    rb.emit(&[0x00, 0x00]); // trap div by zero
    let d32_ok = rb.here();
    rb.patch_rel8(d32_nz, d32_ok);
    rb.emit(&[0x64, 0x10, 0x64, 0x12, 0x64, 0x04, 0x64, 0x06]);
    emit_ldy_imm16(rb, 32);
    let div32_lp = rb.here();
    rb.emit(&[
        0x06, 0x00, 0x26, 0x02, 0x26, 0x04, 0x26, 0x06, 0x06, 0x10, 0x26, 0x12, 0xA5, 0x06, 0xC5,
        0x0A,
    ]);
    let d32_hi_ne = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x04, 0xC5, 0x08]);
    let d32_cmp_done = rb.here();
    rb.patch_rel8(d32_hi_ne, d32_cmp_done);
    let d32_no_sub = emit_br(rb, OP_BCC);
    rb.emit(&[
        0x38, 0xA5, 0x04, 0xE5, 0x08, 0x85, 0x04, 0xA5, 0x06, 0xE5, 0x0A, 0x85, 0x06, 0xE6, 0x10,
    ]);
    let d32_next = rb.here();
    rb.patch_rel8(d32_no_sub, d32_next);
    rb.emit(&[0x88]);
    emit_br_back(rb, OP_BNE, div32_lp);
    rb.emit(&[0x60]);

    let load_div32_operands = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0x85, 0x00]);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x85, 0x02]);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x08]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x0A, 0x60]);

    let neg32_00 = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[
        0x38, 0xA9, 0x00, 0x00, 0xE5, 0x00, 0x85, 0x00, 0xA9, 0x00, 0x00, 0xE5, 0x02, 0x85, 0x02,
        0x60,
    ]);

    intr.i32_div_u = rb.here();
    emit_jsr(rb, load_div32_operands);
    emit_jsr(rb, u32_divrem);
    emit_add_x(rb, 8);
    rb.emit(&[0xA5, 0x10]);
    emit_sta_abs_x(rb, 0);
    rb.emit(&[0xA5, 0x12]);
    emit_sta_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    intr.i32_rem_u = rb.here();
    emit_jsr(rb, load_div32_operands);
    emit_jsr(rb, u32_divrem);
    emit_add_x(rb, 8);
    rb.emit(&[0xA5, 0x04]);
    emit_sta_abs_x(rb, 0);
    rb.emit(&[0xA5, 0x06]);
    emit_sta_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    let s32_divrem_prep = (rb.here() & 0xFFFF) as u16;
    emit_jsr(rb, load_div32_operands);
    rb.emit(&[0x64, 0x2E, 0xA5, 0x02]);
    let s32_a_pos = emit_br(rb, OP_BPL);
    rb.emit(&[0xA9, 0x03, 0x00, 0x85, 0x2E]);
    emit_jsr(rb, neg32_00);
    let s32_chk_b = rb.here();
    rb.patch_rel8(s32_a_pos, s32_chk_b);
    rb.emit(&[0xA5, 0x0A]);
    let s32_b_pos = emit_br(rb, OP_BPL);
    rb.emit(&[
        0xA5, 0x2E, 0x49, 0x02, 0x00, 0x85, 0x2E, 0x38, 0xA9, 0x00, 0x00, 0xE5, 0x08, 0x85, 0x08,
        0xA9, 0x00, 0x00, 0xE5, 0x0A, 0x85, 0x0A,
    ]);
    let s32_go = rb.here();
    rb.patch_rel8(s32_b_pos, s32_go);
    emit_jsr(rb, u32_divrem);
    rb.emit(&[0x60]);

    intr.i32_div_s = rb.here();
    emit_jsr(rb, s32_divrem_prep);
    rb.emit(&[0xA5, 0x2E, 0x29, 0x02, 0x00]);
    let s32_q_pos = emit_br(rb, OP_BEQ);
    rb.emit(&[
        0x38, 0xA9, 0x00, 0x00, 0xE5, 0x10, 0x85, 0x10, 0xA9, 0x00, 0x00, 0xE5, 0x12, 0x85, 0x12,
    ]);
    let s32_q_done = rb.here();
    rb.patch_rel8(s32_q_pos, s32_q_done);
    emit_add_x(rb, 8);
    rb.emit(&[0xA5, 0x10]);
    emit_sta_abs_x(rb, 0);
    rb.emit(&[0xA5, 0x12]);
    emit_sta_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    intr.i32_rem_s = rb.here();
    emit_jsr(rb, s32_divrem_prep);
    rb.emit(&[0xA5, 0x2E, 0x29, 0x01, 0x00]);
    let s32_r_pos = emit_br(rb, OP_BEQ);
    rb.emit(&[
        0x38, 0xA9, 0x00, 0x00, 0xE5, 0x04, 0x85, 0x04, 0xA9, 0x00, 0x00, 0xE5, 0x06, 0x85, 0x06,
    ]);
    let s32_r_done = rb.here();
    rb.patch_rel8(s32_r_pos, s32_r_done);
    emit_add_x(rb, 8);
    rb.emit(&[0xA5, 0x04]);
    emit_sta_abs_x(rb, 0);
    rb.emit(&[0xA5, 0x06]);
    emit_sta_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    // i32 shifts & rotates
    let shift32_prep = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x29, 0x1F, 0x00, 0xA8]);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0x85, 0x00]);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x85, 0x02]);
    emit_add_x(rb, 8);
    rb.emit(&[0xC0, 0x00, 0x00, 0x60]);

    let shift32_finish = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x00]);
    emit_sta_abs_x(rb, 0);
    rb.emit(&[0xA5, 0x02]);
    emit_sta_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    for (slot, body) in [
        (&mut intr.i32_shl, &[0x06u8, 0x00, 0x26, 0x02, 0x88][..]),
        (&mut intr.i32_shr_u, &[0x46, 0x02, 0x66, 0x00, 0x88][..]),
        (
            &mut intr.i32_shr_s,
            &[0xA5, 0x02, 0x0A, 0x66, 0x02, 0x66, 0x00, 0x88][..],
        ),
        (
            &mut intr.i32_rotl,
            &[0xA5, 0x02, 0x0A, 0x26, 0x00, 0x26, 0x02, 0x88][..],
        ),
        (
            &mut intr.i32_rotr,
            &[0xA5, 0x00, 0x4A, 0x66, 0x02, 0x66, 0x00, 0x88][..],
        ),
    ] {
        *slot = rb.here();
        emit_jsr(rb, shift32_prep);
        let skip = emit_br(rb, OP_BEQ);
        let lp = rb.here();
        rb.emit(body);
        emit_br_back(rb, OP_BNE, lp);
        let done = rb.here();
        rb.patch_rel8(skip, done);
        emit_jmp16(rb, shift32_finish);
    }

    // i32.clz, i32.ctz, i32.popcnt
    intr.i32_clz = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x00]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x02]);
    emit_ldy_imm16(rb, 0);
    let clz32_lp = rb.here();
    rb.emit(&[0xC0, 0x20, 0x00]);
    let clz32_32 = emit_br(rb, OP_BEQ);
    rb.emit(&[0x06, 0x00, 0x26, 0x02]);
    let clz32_hit = emit_br(rb, OP_BCS);
    rb.emit(&[0xC8]);
    emit_br_back(rb, OP_BRA, clz32_lp);
    let clz32_done = rb.here();
    rb.patch_rel8(clz32_32, clz32_done);
    rb.patch_rel8(clz32_hit, clz32_done);
    rb.emit(&[0x98]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    intr.i32_ctz = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x00]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x02]);
    emit_ldy_imm16(rb, 0);
    let ctz32_lp = rb.here();
    rb.emit(&[0xC0, 0x20, 0x00]);
    let ctz32_32 = emit_br(rb, OP_BEQ);
    rb.emit(&[0x46, 0x02, 0x66, 0x00]);
    let ctz32_hit = emit_br(rb, OP_BCS);
    rb.emit(&[0xC8]);
    emit_br_back(rb, OP_BRA, ctz32_lp);
    let ctz32_done = rb.here();
    rb.patch_rel8(ctz32_32, ctz32_done);
    rb.patch_rel8(ctz32_hit, ctz32_done);
    rb.emit(&[0x98]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    intr.i32_popcnt = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x00]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x02, 0x64, 0x04]);
    emit_ldy_imm16(rb, 32);
    let pop32_lp = rb.here();
    rb.emit(&[0x46, 0x02, 0x66, 0x00]);
    let pop32_z = emit_br(rb, OP_BCC);
    rb.emit(&[0xE6, 0x04]);
    let pop32_nx = rb.here();
    rb.patch_rel8(pop32_z, pop32_nx);
    rb.emit(&[0x88]);
    emit_br_back(rb, OP_BNE, pop32_lp);
    rb.emit(&[0xA5, 0x04]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    let bin_true = (rb.here() & 0xFFFF) as u16;
    emit_add_x(rb, 8);
    emit_lda_imm16(rb, 1);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    let bin_false = (rb.here() & 0xFFFF) as u16;
    emit_add_x(rb, 8);
    emit_stz_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    intr.i32_eqz = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x1D, 0x02, 0x00]);
    let eqz32_t = emit_br(rb, OP_BEQ);
    emit_stz_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);
    let eqz32_t_here = rb.here();
    rb.patch_rel8(eqz32_t, eqz32_t_here);
    emit_lda_imm16(rb, 1);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    intr.i32_eq = rb.here();
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0xDD, 0x00, 0x00]);
    let eq32_f1 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0xDD, 0x02, 0x00]);
    let eq32_f2 = emit_br(rb, OP_BNE);
    emit_jmp16(rb, bin_true);
    let eq32_f_here = rb.here();
    rb.patch_rel8(eq32_f1, eq32_f_here);
    rb.patch_rel8(eq32_f2, eq32_f_here);
    emit_jmp16(rb, bin_false);

    intr.i32_ne = rb.here();
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0xDD, 0x00, 0x00]);
    let ne32_t1 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0xDD, 0x02, 0x00]);
    let ne32_t2 = emit_br(rb, OP_BNE);
    emit_jmp16(rb, bin_false);
    let ne32_t_here = rb.here();
    rb.patch_rel8(ne32_t1, ne32_t_here);
    rb.patch_rel8(ne32_t2, ne32_t_here);
    emit_jmp16(rb, bin_true);

    let u32_cmp_lhs_rhs = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0xDD, 0x02, 0x00]);
    let u32_lr_ne = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0xDD, 0x00, 0x00]);
    let u32_lr_ret = rb.here();
    rb.patch_rel8(u32_lr_ne, u32_lr_ret);
    rb.emit(&[0x60]);

    let u32_cmp_rhs_lhs = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0xDD, 0x0A, 0x00]);
    let u32_rl_ne = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0xDD, 0x08, 0x00]);
    let u32_rl_ret = rb.here();
    rb.patch_rel8(u32_rl_ne, u32_rl_ret);
    rb.emit(&[0x60]);

    let s32_cmp_lhs_rhs = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x49, 0x00, 0x80, 0x85, 0x00]);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x49, 0x00, 0x80, 0xC5, 0x00]);
    let s32_lr_ne = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0xDD, 0x00, 0x00]);
    let s32_lr_ret = rb.here();
    rb.patch_rel8(s32_lr_ne, s32_lr_ret);
    rb.emit(&[0x60]);

    let s32_cmp_rhs_lhs = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0x49, 0x00, 0x80, 0x85, 0x00]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x49, 0x00, 0x80, 0xC5, 0x00]);
    let s32_rl_ne = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0xDD, 0x08, 0x00]);
    let s32_rl_ret = rb.here();
    rb.patch_rel8(s32_rl_ne, s32_rl_ret);
    rb.emit(&[0x60]);

    for (slot, sub, branch_true_op) in [
        (&mut intr.i32_lt_u, u32_cmp_lhs_rhs, OP_BCC),
        (&mut intr.i32_ge_u, u32_cmp_lhs_rhs, OP_BCS),
        (&mut intr.i32_gt_u, u32_cmp_rhs_lhs, OP_BCC),
        (&mut intr.i32_le_u, u32_cmp_rhs_lhs, OP_BCS),
        (&mut intr.i32_lt_s, s32_cmp_lhs_rhs, OP_BCC),
        (&mut intr.i32_ge_s, s32_cmp_lhs_rhs, OP_BCS),
        (&mut intr.i32_gt_s, s32_cmp_rhs_lhs, OP_BCC),
        (&mut intr.i32_le_s, s32_cmp_rhs_lhs, OP_BCS),
    ] {
        *slot = rb.here();
        emit_jsr(rb, sub);
        let t = emit_br(rb, branch_true_op);
        emit_jmp16(rb, bin_false);
        let t_here = rb.here();
        rb.patch_rel8(t, t_here);
        emit_jmp16(rb, bin_true);
    }

    // -------------------------------------------------------------------------
    // i64 Arithmetic, Bitwise, Shifts, Rotations, Bit Counts, and Comparisons
    // -------------------------------------------------------------------------
    intr.i64_add = rb.here();
    rb.emit(&[0x18]);
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, 8 + w);
        let [wl, wh] = w.to_le_bytes();
        rb.emit(&[0x7D, wl, wh]);
        emit_sta_abs_x(rb, 8 + w);
    }
    emit_add_x(rb, 8);
    rb.emit(&[0x6B]);

    intr.i64_sub = rb.here();
    rb.emit(&[0x38]);
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, 8 + w);
        let [wl, wh] = w.to_le_bytes();
        rb.emit(&[0xFD, wl, wh]);
        emit_sta_abs_x(rb, 8 + w);
    }
    emit_add_x(rb, 8);
    rb.emit(&[0x6B]);

    for (slot, op_byte) in [
        (&mut intr.i64_and, 0x3Du8),
        (&mut intr.i64_or, 0x1D),
        (&mut intr.i64_xor, 0x5D),
    ] {
        *slot = rb.here();
        for w in [0u16, 2, 4, 6] {
            emit_lda_abs_x(rb, 8 + w);
            let [wl, wh] = w.to_le_bytes();
            rb.emit(&[op_byte, wl, wh]);
            emit_sta_abs_x(rb, 8 + w);
        }
        emit_add_x(rb, 8);
        rb.emit(&[0x6B]);
    }

    intr.i64_mul = rb.here();
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, 8 + w);
        rb.emit(&[0x85, w as u8]);
        emit_lda_abs_x(rb, w);
        rb.emit(&[0x85, (8 + w) as u8, 0x64, (0x10 + w) as u8]);
    }
    emit_ldy_imm16(rb, 64);
    let mul64_lp = rb.here();
    rb.emit(&[0x46, 0x0E, 0x66, 0x0C, 0x66, 0x0A, 0x66, 0x08]);
    let m64_skip = emit_br(rb, OP_BCC);
    rb.emit(&[
        0x18, 0xA5, 0x10, 0x65, 0x00, 0x85, 0x10, 0xA5, 0x12, 0x65, 0x02, 0x85, 0x12, 0xA5, 0x14,
        0x65, 0x04, 0x85, 0x14, 0xA5, 0x16, 0x65, 0x06, 0x85, 0x16,
    ]);
    let m64_after = rb.here();
    rb.patch_rel8(m64_skip, m64_after);
    rb.emit(&[0x06, 0x00, 0x26, 0x02, 0x26, 0x04, 0x26, 0x06, 0x88]);
    emit_br_back(rb, OP_BNE, mul64_lp);
    emit_add_x(rb, 8);
    for w in [0u16, 2, 4, 6] {
        rb.emit(&[0xA5, (0x10 + w) as u8]);
        emit_sta_abs_x(rb, w);
    }
    rb.emit(&[0x6B]);

    let u64_divrem = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xA5, 0x08, 0x05, 0x0A, 0x05, 0x0C, 0x05, 0x0E]);
    let d64_nz = emit_br(rb, OP_BNE);
    rb.emit(&[0x00, 0x00]);
    let d64_ok = rb.here();
    rb.patch_rel8(d64_nz, d64_ok);
    for w in [0u8, 2, 4, 6] {
        rb.emit(&[0x64, 0x10 + w, 0x64, 0x34 + w]);
    }
    emit_ldy_imm16(rb, 64);
    let div64_lp = rb.here();
    rb.emit(&[
        0x06, 0x00, 0x26, 0x02, 0x26, 0x04, 0x26, 0x06, 0x26, 0x34, 0x26, 0x36, 0x26, 0x38, 0x26,
        0x3A, 0x06, 0x10, 0x26, 0x12, 0x26, 0x14, 0x26, 0x16,
    ]);
    rb.emit(&[0xA5, 0x3A, 0xC5, 0x0E]);
    let d64_c3 = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x38, 0xC5, 0x0C]);
    let d64_c2 = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x36, 0xC5, 0x0A]);
    let d64_c1 = emit_br(rb, OP_BNE);
    rb.emit(&[0xA5, 0x34, 0xC5, 0x08]);
    let d64_cmp_done = rb.here();
    rb.patch_rel8(d64_c3, d64_cmp_done);
    rb.patch_rel8(d64_c2, d64_cmp_done);
    rb.patch_rel8(d64_c1, d64_cmp_done);
    let d64_no_sub = emit_br(rb, OP_BCC);
    rb.emit(&[
        0x38, 0xA5, 0x34, 0xE5, 0x08, 0x85, 0x34, 0xA5, 0x36, 0xE5, 0x0A, 0x85, 0x36, 0xA5, 0x38,
        0xE5, 0x0C, 0x85, 0x38, 0xA5, 0x3A, 0xE5, 0x0E, 0x85, 0x3A, 0xE6, 0x10,
    ]);
    let d64_next = rb.here();
    rb.patch_rel8(d64_no_sub, d64_next);
    rb.emit(&[0x88]);
    emit_br_back(rb, OP_BNE, div64_lp);
    rb.emit(&[0x60]);

    let load_div64_ops = (rb.here() & 0xFFFF) as u16;
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, 8 + w);
        rb.emit(&[0x85, w as u8]);
        emit_lda_abs_x(rb, w);
        rb.emit(&[0x85, (8 + w) as u8]);
    }
    rb.emit(&[0x60]);

    let neg64_at_y = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[
        0x38, 0xA9, 0x00, 0x00, 0xF9, 0x00, 0x00, 0x99, 0x00, 0x00, 0xA9, 0x00, 0x00, 0xF9, 0x02,
        0x00, 0x99, 0x02, 0x00, 0xA9, 0x00, 0x00, 0xF9, 0x04, 0x00, 0x99, 0x04, 0x00, 0xA9, 0x00,
        0x00, 0xF9, 0x06, 0x00, 0x99, 0x06, 0x00, 0x60,
    ]);

    intr.i64_div_u = rb.here();
    emit_jsr(rb, load_div64_ops);
    emit_jsr(rb, u64_divrem);
    emit_add_x(rb, 8);
    for w in [0u16, 2, 4, 6] {
        rb.emit(&[0xA5, (0x10 + w) as u8]);
        emit_sta_abs_x(rb, w);
    }
    rb.emit(&[0x6B]);

    intr.i64_rem_u = rb.here();
    emit_jsr(rb, load_div64_ops);
    emit_jsr(rb, u64_divrem);
    emit_add_x(rb, 8);
    for w in [0u16, 2, 4, 6] {
        rb.emit(&[0xA5, (0x34 + w) as u8]);
        emit_sta_abs_x(rb, w);
    }
    rb.emit(&[0x6B]);

    let s64_prep = (rb.here() & 0xFFFF) as u16;
    emit_jsr(rb, load_div64_ops);
    rb.emit(&[0x64, 0x2E, 0xA5, 0x06]);
    let s64_a_pos = emit_br(rb, OP_BPL);
    rb.emit(&[0xA9, 0x03, 0x00, 0x85, 0x2E]);
    emit_ldy_imm16(rb, 0x0000);
    emit_jsr(rb, neg64_at_y);
    let s64_chk_b = rb.here();
    rb.patch_rel8(s64_a_pos, s64_chk_b);
    rb.emit(&[0xA5, 0x0E]);
    let s64_b_pos = emit_br(rb, OP_BPL);
    rb.emit(&[0xA5, 0x2E, 0x49, 0x02, 0x00, 0x85, 0x2E]);
    emit_ldy_imm16(rb, 0x0008);
    emit_jsr(rb, neg64_at_y);
    let s64_go = rb.here();
    rb.patch_rel8(s64_b_pos, s64_go);
    emit_jsr(rb, u64_divrem);
    rb.emit(&[0x60]);

    intr.i64_div_s = rb.here();
    emit_jsr(rb, s64_prep);
    rb.emit(&[0xA5, 0x2E, 0x29, 0x02, 0x00]);
    let s64_q_pos = emit_br(rb, OP_BEQ);
    emit_ldy_imm16(rb, 0x0010);
    emit_jsr(rb, neg64_at_y);
    let s64_q_done = rb.here();
    rb.patch_rel8(s64_q_pos, s64_q_done);
    emit_add_x(rb, 8);
    for w in [0u16, 2, 4, 6] {
        rb.emit(&[0xA5, (0x10 + w) as u8]);
        emit_sta_abs_x(rb, w);
    }
    rb.emit(&[0x6B]);

    intr.i64_rem_s = rb.here();
    emit_jsr(rb, s64_prep);
    rb.emit(&[0xA5, 0x2E, 0x29, 0x01, 0x00]);
    let s64_r_pos = emit_br(rb, OP_BEQ);
    emit_ldy_imm16(rb, 0x0034);
    emit_jsr(rb, neg64_at_y);
    let s64_r_done = rb.here();
    rb.patch_rel8(s64_r_pos, s64_r_done);
    emit_add_x(rb, 8);
    for w in [0u16, 2, 4, 6] {
        rb.emit(&[0xA5, (0x34 + w) as u8]);
        emit_sta_abs_x(rb, w);
    }
    rb.emit(&[0x6B]);

    // i64 shifts & rotates
    let shift64_prep = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x29, 0x3F, 0x00, 0xA8]);
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, 8 + w);
        rb.emit(&[0x85, w as u8]);
    }
    emit_add_x(rb, 8);
    rb.emit(&[0xC0, 0x00, 0x00, 0x60]);

    let shift64_finish = (rb.here() & 0xFFFF) as u16;
    for w in [0u16, 2, 4, 6] {
        rb.emit(&[0xA5, w as u8]);
        emit_sta_abs_x(rb, w);
    }
    rb.emit(&[0x6B]);

    for (slot, body) in [
        (
            &mut intr.i64_shl,
            &[0x06u8, 0x00, 0x26, 0x02, 0x26, 0x04, 0x26, 0x06, 0x88][..],
        ),
        (
            &mut intr.i64_shr_u,
            &[0x46, 0x06, 0x66, 0x04, 0x66, 0x02, 0x66, 0x00, 0x88][..],
        ),
        (
            &mut intr.i64_shr_s,
            &[
                0xA5, 0x06, 0x0A, 0x66, 0x06, 0x66, 0x04, 0x66, 0x02, 0x66, 0x00, 0x88,
            ][..],
        ),
        (
            &mut intr.i64_rotl,
            &[
                0xA5, 0x06, 0x0A, 0x26, 0x00, 0x26, 0x02, 0x26, 0x04, 0x26, 0x06, 0x88,
            ][..],
        ),
        (
            &mut intr.i64_rotr,
            &[
                0xA5, 0x00, 0x4A, 0x66, 0x06, 0x66, 0x04, 0x66, 0x02, 0x66, 0x00, 0x88,
            ][..],
        ),
    ] {
        *slot = rb.here();
        emit_jsr(rb, shift64_prep);
        let skip = emit_br(rb, OP_BEQ);
        let lp = rb.here();
        rb.emit(body);
        emit_br_back(rb, OP_BNE, lp);
        let done = rb.here();
        rb.patch_rel8(skip, done);
        emit_jmp16(rb, shift64_finish);
    }

    intr.i64_clz = rb.here();
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, w);
        rb.emit(&[0x85, w as u8]);
    }
    emit_ldy_imm16(rb, 0);
    let clz64_lp = rb.here();
    rb.emit(&[0xC0, 0x40, 0x00]);
    let clz64_64 = emit_br(rb, OP_BEQ);
    rb.emit(&[0x06, 0x00, 0x26, 0x02, 0x26, 0x04, 0x26, 0x06]);
    let clz64_hit = emit_br(rb, OP_BCS);
    rb.emit(&[0xC8]);
    emit_br_back(rb, OP_BRA, clz64_lp);
    let clz64_done = rb.here();
    rb.patch_rel8(clz64_64, clz64_done);
    rb.patch_rel8(clz64_hit, clz64_done);
    rb.emit(&[0x98]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.i64_ctz = rb.here();
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, w);
        rb.emit(&[0x85, w as u8]);
    }
    emit_ldy_imm16(rb, 0);
    let ctz64_lp = rb.here();
    rb.emit(&[0xC0, 0x40, 0x00]);
    let ctz64_64 = emit_br(rb, OP_BEQ);
    rb.emit(&[0x46, 0x06, 0x66, 0x04, 0x66, 0x02, 0x66, 0x00]);
    let ctz64_hit = emit_br(rb, OP_BCS);
    rb.emit(&[0xC8]);
    emit_br_back(rb, OP_BRA, ctz64_lp);
    let ctz64_done = rb.here();
    rb.patch_rel8(ctz64_64, ctz64_done);
    rb.patch_rel8(ctz64_hit, ctz64_done);
    rb.emit(&[0x98]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.i64_popcnt = rb.here();
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, w);
        rb.emit(&[0x85, w as u8]);
    }
    rb.emit(&[0x64, 0x08]);
    emit_ldy_imm16(rb, 64);
    let pop64_lp = rb.here();
    rb.emit(&[0x46, 0x06, 0x66, 0x04, 0x66, 0x02, 0x66, 0x00]);
    let pop64_z = emit_br(rb, OP_BCC);
    rb.emit(&[0xE6, 0x08]);
    let pop64_nx = rb.here();
    rb.patch_rel8(pop64_z, pop64_nx);
    rb.emit(&[0x88]);
    emit_br_back(rb, OP_BNE, pop64_lp);
    rb.emit(&[0xA5, 0x08]);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.i64_eqz = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x1D, 0x02, 0x00, 0x1D, 0x04, 0x00, 0x1D, 0x06, 0x00]);
    let eqz64_t = emit_br(rb, OP_BEQ);
    emit_stz_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);
    let eqz64_t_here = rb.here();
    rb.patch_rel8(eqz64_t, eqz64_t_here);
    emit_lda_imm16(rb, 1);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    rb.emit(&[0x6B]);

    intr.i64_eq = rb.here();
    let mut eq64_fails = Vec::new();
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, 8 + w);
        let [wl, wh] = w.to_le_bytes();
        rb.emit(&[0xDD, wl, wh]);
        eq64_fails.push(emit_br(rb, OP_BNE));
    }
    emit_jmp16(rb, bin_true);
    let eq64_f_here = rb.here();
    for p in eq64_fails {
        rb.patch_rel8(p, eq64_f_here);
    }
    emit_jmp16(rb, bin_false);

    intr.i64_ne = rb.here();
    let mut ne64_trues = Vec::new();
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, 8 + w);
        let [wl, wh] = w.to_le_bytes();
        rb.emit(&[0xDD, wl, wh]);
        ne64_trues.push(emit_br(rb, OP_BNE));
    }
    emit_jmp16(rb, bin_false);
    let ne64_t_here = rb.here();
    for p in ne64_trues {
        rb.patch_rel8(p, ne64_t_here);
    }
    emit_jmp16(rb, bin_true);

    let u64_cmp_lhs_rhs = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 14);
    rb.emit(&[0xDD, 0x06, 0x00]);
    let u64_lr3 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 12);
    rb.emit(&[0xDD, 0x04, 0x00]);
    let u64_lr2 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0xDD, 0x02, 0x00]);
    let u64_lr1 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0xDD, 0x00, 0x00]);
    let u64_lr_ret = rb.here();
    rb.patch_rel8(u64_lr3, u64_lr_ret);
    rb.patch_rel8(u64_lr2, u64_lr_ret);
    rb.patch_rel8(u64_lr1, u64_lr_ret);
    rb.emit(&[0x60]);

    let u64_cmp_rhs_lhs = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 6);
    rb.emit(&[0xDD, 0x0E, 0x00]);
    let u64_rl3 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 4);
    rb.emit(&[0xDD, 0x0C, 0x00]);
    let u64_rl2 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0xDD, 0x0A, 0x00]);
    let u64_rl1 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0xDD, 0x08, 0x00]);
    let u64_rl_ret = rb.here();
    rb.patch_rel8(u64_rl3, u64_rl_ret);
    rb.patch_rel8(u64_rl2, u64_rl_ret);
    rb.patch_rel8(u64_rl1, u64_rl_ret);
    rb.emit(&[0x60]);

    let s64_cmp_lhs_rhs = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 6);
    rb.emit(&[0x49, 0x00, 0x80, 0x85, 0x00]);
    emit_lda_abs_x(rb, 14);
    rb.emit(&[0x49, 0x00, 0x80, 0xC5, 0x00]);
    let s64_lr3 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 12);
    rb.emit(&[0xDD, 0x04, 0x00]);
    let s64_lr2 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 10);
    rb.emit(&[0xDD, 0x02, 0x00]);
    let s64_lr1 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 8);
    rb.emit(&[0xDD, 0x00, 0x00]);
    let s64_lr_ret = rb.here();
    rb.patch_rel8(s64_lr3, s64_lr_ret);
    rb.patch_rel8(s64_lr2, s64_lr_ret);
    rb.patch_rel8(s64_lr1, s64_lr_ret);
    rb.emit(&[0x60]);

    let s64_cmp_rhs_lhs = (rb.here() & 0xFFFF) as u16;
    emit_lda_abs_x(rb, 14);
    rb.emit(&[0x49, 0x00, 0x80, 0x85, 0x00]);
    emit_lda_abs_x(rb, 6);
    rb.emit(&[0x49, 0x00, 0x80, 0xC5, 0x00]);
    let s64_rl3 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 4);
    rb.emit(&[0xDD, 0x0C, 0x00]);
    let s64_rl2 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0xDD, 0x0A, 0x00]);
    let s64_rl1 = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0xDD, 0x08, 0x00]);
    let s64_rl_ret = rb.here();
    rb.patch_rel8(s64_rl3, s64_rl_ret);
    rb.patch_rel8(s64_rl2, s64_rl_ret);
    rb.patch_rel8(s64_rl1, s64_rl_ret);
    rb.emit(&[0x60]);

    for (slot, sub, branch_true_op) in [
        (&mut intr.i64_lt_u, u64_cmp_lhs_rhs, OP_BCC),
        (&mut intr.i64_ge_u, u64_cmp_lhs_rhs, OP_BCS),
        (&mut intr.i64_gt_u, u64_cmp_rhs_lhs, OP_BCC),
        (&mut intr.i64_le_u, u64_cmp_rhs_lhs, OP_BCS),
        (&mut intr.i64_lt_s, s64_cmp_lhs_rhs, OP_BCC),
        (&mut intr.i64_ge_s, s64_cmp_lhs_rhs, OP_BCS),
        (&mut intr.i64_gt_s, s64_cmp_rhs_lhs, OP_BCC),
        (&mut intr.i64_le_s, s64_cmp_rhs_lhs, OP_BCS),
    ] {
        *slot = rb.here();
        emit_jsr(rb, sub);
        let t = emit_br(rb, branch_true_op);
        emit_jmp16(rb, bin_false);
        let t_here = rb.here();
        rb.patch_rel8(t, t_here);
        emit_jmp16(rb, bin_true);
    }

    // -------------------------------------------------------------------------
    // Select, Sign-Extensions, and Indirect Call (`JML [$0030]`)
    // -------------------------------------------------------------------------
    intr.select_op = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x1D, 0x02, 0x00]);
    let sel_keep_val1 = emit_br(rb, OP_BNE);
    for w in [0u16, 2, 4, 6] {
        emit_lda_abs_x(rb, 8 + w);
        emit_sta_abs_x(rb, 16 + w);
    }
    let sel_done = rb.here();
    rb.patch_rel8(sel_keep_val1, sel_done);
    emit_add_x(rb, 16);
    rb.emit(&[0x6B]);

    intr.i64_extend_i32_u = rb.here();
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);

    intr.i64_extend_i32_s = rb.here();
    emit_lda_abs_x(rb, 2);
    let ext32_neg = emit_br(rb, OP_BMI);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    let ext32_neg_here = rb.here();
    rb.patch_rel8(ext32_neg, ext32_neg_here);
    emit_lda_imm16(rb, 0xFFFF);
    emit_sta_abs_x(rb, 4);
    emit_sta_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    intr.i64_extend32_s = intr.i64_extend_i32_s;

    intr.i64_extend8_s = rb.here();
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x29, 0xFF, 0x00, 0xC9, 0x80, 0x00]);
    let ext8_pos = emit_br(rb, OP_BCC);
    rb.emit(&[0x09, 0x00, 0xFF]);
    emit_sta_abs_x(rb, 0);
    emit_lda_imm16(rb, 0xFFFF);
    emit_sta_abs_x(rb, 2);
    emit_sta_abs_x(rb, 4);
    emit_sta_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    let ext8_pos_here = rb.here();
    rb.patch_rel8(ext8_pos, ext8_pos_here);
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    intr.i32_extend8_s = intr.i64_extend8_s;

    intr.i64_extend16_s = rb.here();
    emit_lda_abs_x(rb, 0);
    let ext16_neg = emit_br(rb, OP_BMI);
    emit_stz_abs_x(rb, 2);
    emit_stz_abs_x(rb, 4);
    emit_stz_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    let ext16_neg_here = rb.here();
    rb.patch_rel8(ext16_neg, ext16_neg_here);
    emit_lda_imm16(rb, 0xFFFF);
    emit_sta_abs_x(rb, 2);
    emit_sta_abs_x(rb, 4);
    emit_sta_abs_x(rb, 6);
    rb.emit(&[0x6B]);
    intr.i32_extend16_s = intr.i64_extend16_s;

    // call_indirect: pops table_idx from TOS, validates < fn_table_len, loads 24-bit pointer into $0030..$0032, and executes `JML [$0030]`!
    intr.call_indirect = rb.here();
    emit_lda_abs_x(rb, 2);
    let ci_trap_hi = emit_br(rb, OP_BNE);
    emit_lda_abs_x(rb, 0);
    let [tl, th] = fn_table_len.to_le_bytes();
    rb.emit(&[0xC9, tl, th]);
    let ci_trap_oob = emit_br(rb, OP_BCS);
    rb.emit(&[0x0A, 0x0A, 0xA8]); // * 4 -> TAY
    emit_add_x(rb, 8); // pop table_idx before jumping to target prologue
    emit_lda_imm16(rb, (fn_table_addr24 & 0xFFFF) as u16);
    rb.emit(&[0x85, 0x1C]);
    emit_lda_imm16(rb, ((fn_table_addr24 >> 16) & 0xFF) as u16);
    rb.emit(&[0x85, 0x1E]);
    rb.emit(&[0xB7, 0x1C, 0x85, 0x30]); // lo, hi -> $0030..$0031
    rb.emit(&[0xC8, 0xC8, 0xB7, 0x1C, 0x85, 0x32]); // bank, 0 -> $0032..$0033
    rb.emit(&[0xA5, 0x30, 0x05, 0x32]);
    let ci_trap_null = emit_br(rb, OP_BEQ);
    rb.emit(&[0xDC, 0x30, 0x00]); // JML [$0030]
    let ci_trap_here = rb.here();
    rb.patch_rel8(ci_trap_hi, ci_trap_here);
    rb.patch_rel8(ci_trap_oob, ci_trap_here);
    rb.patch_rel8(ci_trap_null, ci_trap_here);
    rb.emit(&[0x00, 0x00]); // BRK trap

    intr
}

/// Emits the Bank `$80` Hardware Boot Routine (`RESET`), SPC700 IPL Driver Uploader, Seam-Aware DMA Helper,
/// and VBlank NMI ISR (`NMI`), returning `(reset_addr16, nmi_addr16, irq_rti_addr16)`.
pub(crate) fn emit_hardware_kernel(
    rb: &mut RomBuilder,
    module: &WasmModule,
    seg_descriptors: &[(u32, u32, u16)],
    wasm_start_addr: Option<u32>,
    snes_boot_addr: u32,
    snes_step_addr: u32,
    snes_ppu_ptr_addr: u32,
) -> Result<(u16, u16, u16)> {
    // 1. Embed 308-byte Sony SPC700 sound driver + BRR sample bank in Bank $80 ROM.
    let spc_blob = build_spc_driver_blob();
    let spc_rom_addr16 = (rb.here() & 0xFFFF) as u16;
    rb.emit(&spc_blob);

    // 2. Embed Data Segment Descriptor Table: `[rom_lo16 (+0), rom_bank16 (+2), wasm_lo16 (+4), wasm_hi16 (+6), len16 (+8)]` (10 bytes/entry).
    let seg_table_addr16 = (rb.here() & 0xFFFF) as u16;
    for &(rom_src, wram_plus_base, len) in seg_descriptors {
        let wasm_off = wram_plus_base - WASM_LINEAR_BASE;
        rb.emit(&[
            (rom_src & 0xFF) as u8,
            ((rom_src >> 8) & 0xFF) as u8,
            ((rom_src >> 16) & 0xFF) as u8,
            0,
        ]);
        rb.emit(&(wasm_off as u16).to_le_bytes());
        rb.emit(&((wasm_off >> 16) as u16).to_le_bytes());
        rb.emit(&len.to_le_bytes());
    }

    // 3. Minimal RTI stub for unused IRQ/COP vectors.
    let irq_rti_addr16 = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0x40]);

    // 4. Dedicated NMI Wasm-to-SNES translator (`$40:$42` -> `$44:$46`, touches ONLY NMI DP `$40..$4F`).
    let nmi_wasm_to_snes = emit_wasm_to_snes_sub(rb, 0x40, 0x44);

    // 5. Seam-aware General DMA Channel 0 subroutine `nmi_dma_section` (JSR, M=0, X=0):
    //    DP `$48` = offset inside PpuFrame, DP `$4A` = byte count, DP `$4C` = `(bbad << 8) | dmap`.
    let nmi_dma_section = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[
        0x18, 0xA5, 0x2A, 0x65, 0x48, 0x85, 0x40, 0xA5, 0x2C, 0x69, 0x00, 0x00, 0x85, 0x42,
    ]);
    let dma_chunk_lp = rb.here();
    rb.emit(&[0xA5, 0x4A]);
    let dma_has_rem = emit_br(rb, OP_BNE);
    rb.emit(&[0x60]); // RTS
    let dma_go = rb.here();
    rb.patch_rel8(dma_has_rem, dma_go);
    emit_jsr(rb, nmi_wasm_to_snes); // `$44` = a_off, `$46` = a_bank

    rb.emit(&[0xA5, 0x46, 0x29, 0xFF, 0x00, 0xC9, 0x7E, 0x00]);
    let dma_is_cart = emit_br(rb, OP_BCC);
    // WRAM bank ($7E/$7F): if `$44 == 0`, entire remaining `$4A` (<= 4096) fits!
    rb.emit(&[0xA5, 0x44]);
    let dma_use_rem = emit_br(rb, OP_BEQ);
    rb.emit(&[0x38, 0xA9, 0x00, 0x00, 0xE5, 0x44]);
    let dma_to_cmp = emit_br(rb, OP_BRA);

    let dma_cart_here = rb.here();
    rb.patch_rel8(dma_is_cart, dma_cart_here);
    rb.emit(&[0x38, 0xA9, 0x00, 0x80, 0xE5, 0x44]); // `$8000 - $44`

    let dma_cmp_here = rb.here();
    rb.patch_rel8(dma_to_cmp, dma_cmp_here);
    rb.emit(&[0xC5, 0x4A]);
    let dma_room_smaller = emit_br(rb, OP_BCC);
    let dma_full_rem_here = rb.here();
    rb.patch_rel8(dma_use_rem, dma_full_rem_here);
    rb.emit(&[0xA5, 0x4A]);

    let dma_have_chunk = rb.here();
    rb.patch_rel8(dma_room_smaller, dma_have_chunk);
    rb.emit(&[0x85, 0x4E]); // chunk_bytes
    rb.emit(&[0xA5, 0x4C, 0x8D, 0x00, 0x43]); // $4300..$4301 = DMAP0, BBAD0
    rb.emit(&[0xA5, 0x44, 0x8D, 0x02, 0x43]); // $4302..$4303 = A1T0L/H
    rb.emit(&[0xA5, 0x4E, 0x8D, 0x05, 0x43]); // $4305..$4306 = DAS0L/H
    rb.emit(&[0xE2, 0x20, 0xA5, 0x46, 0x8D, 0x04, 0x43]); // $4304 = A1B0
    emit_lda_imm8(rb, 0x01);
    rb.emit(&[0x8D, 0x0B, 0x42, 0xC2, 0x20]); // MDMAEN = $01; REP #$20
    rb.emit(&[
        0x18, 0xA5, 0x40, 0x65, 0x4E, 0x85, 0x40, 0xA5, 0x42, 0x69, 0x00, 0x00, 0x85, 0x42, 0x38,
        0xA5, 0x4A, 0xE5, 0x4E, 0x85, 0x4A,
    ]);
    emit_br_back(rb, OP_BRA, dma_chunk_lp);

    // 6. Shared PPU + Audio Transfer Subroutine `transfer_ppu_frame` (JSR, M=0, X=0):
    let transfer_ppu_frame = (rb.here() & 0xFFFF) as u16;
    // CGRAM (512B -> $2121/$2122)
    rb.emit(&[0xE2, 0x20, 0x9C, 0x21, 0x21, 0xC2, 0x20]);
    emit_lda_imm16(rb, 0x0000);
    rb.emit(&[0x85, 0x48]);
    emit_lda_imm16(rb, 512);
    rb.emit(&[0x85, 0x4A]);
    emit_lda_imm16(rb, 0x2200);
    rb.emit(&[0x85, 0x4C]);
    emit_jsr(rb, nmi_dma_section);

    // OAM (544B -> $2102/$2104)
    rb.emit(&[0x9C, 0x02, 0x21]);
    emit_lda_imm16(rb, 0x0200);
    rb.emit(&[0x85, 0x48]);
    emit_lda_imm16(rb, 544);
    rb.emit(&[0x85, 0x4A]);
    emit_lda_imm16(rb, 0x0400);
    rb.emit(&[0x85, 0x4C]);
    emit_jsr(rb, nmi_dma_section);

    // BG1 Map -> VRAM word $3000 (2048B)
    rb.emit(&[0xE2, 0x20]);
    emit_lda_imm8(rb, 0x80);
    rb.emit(&[0x8D, 0x15, 0x21, 0xC2, 0x20]);
    emit_lda_imm16(rb, 0x3000);
    rb.emit(&[0x8D, 0x16, 0x21]);
    emit_lda_imm16(rb, 0x0420);
    rb.emit(&[0x85, 0x48]);
    emit_lda_imm16(rb, 2048);
    rb.emit(&[0x85, 0x4A]);
    emit_lda_imm16(rb, 0x1801);
    rb.emit(&[0x85, 0x4C]);
    emit_jsr(rb, nmi_dma_section);

    // BG3 Map -> VRAM word $3800 (2048B)
    emit_lda_imm16(rb, 0x3800);
    rb.emit(&[0x8D, 0x16, 0x21]);
    emit_lda_imm16(rb, 0x0C20);
    rb.emit(&[0x85, 0x48]);
    emit_lda_imm16(rb, 2048);
    rb.emit(&[0x85, 0x4A]);
    emit_lda_imm16(rb, 0x1801);
    rb.emit(&[0x85, 0x4C]);
    emit_jsr(rb, nmi_dma_section);

    // Control Tail at `PPU_WASM_PTR + 0x3C20`:
    rb.emit(&[
        0x18, 0xA5, 0x2A, 0x69, 0x20, 0x3C, 0x85, 0x40, 0xA5, 0x2C, 0x69, 0x00, 0x00, 0x85, 0x42,
    ]);
    emit_jsr(rb, nmi_wasm_to_snes); // `[$44]` = control tail

    emit_ldy_imm16(rb, 8);
    rb.emit(&[0xB7, 0x44, 0x48]); // PHA dirty_flags
    emit_ldy_imm16(rb, 10);
    rb.emit(&[0xB7, 0x44, 0x48]); // PHA bg1_chr_bytes
    emit_ldy_imm16(rb, 12);
    rb.emit(&[0xB7, 0x44, 0x48]); // PHA obj_chr_bytes
    emit_ldy_imm16(rb, 8);
    emit_lda_imm16(rb, 0);
    rb.emit(&[0x97, 0x44]); // clear dirty_flags = 0

    for (ctrl_off, ppu_reg) in [(0u16, 0x0Du8), (2, 0x0E), (4, 0x11), (6, 0x12)] {
        emit_ldy_imm16(rb, ctrl_off);
        rb.emit(&[
            0xB7, 0x44, 0xE2, 0x20, 0x8D, ppu_reg, 0x21, 0xEB, 0x8D, ppu_reg, 0x21, 0xC2, 0x20,
        ]);
    }

    // Transmit queued SPC700 audio commands (`spc_count` at +14, 4-byte packets at +16..+32):
    emit_ldy_imm16(rb, 14);
    rb.emit(&[0xB7, 0x44, 0x29, 0x07, 0x00]);
    let spc_skip = emit_br(rb, OP_BEQ);
    rb.emit(&[0x85, 0x4E]);
    emit_lda_imm16(rb, 0);
    rb.emit(&[0x97, 0x44]); // zero spc_count
    emit_ldy_imm16(rb, 16);
    let spc_cmd_lp = rb.here();
    rb.emit(&[0xE2, 0x20]); // 8-bit A
    rb.emit(&[0xB7, 0x44, 0x48]); // PHA seq (1 byte!)
    rb.emit(&[0xC8, 0xB7, 0x44, 0x8D, 0x41, 0x21]);
    rb.emit(&[0xC8, 0xB7, 0x44, 0x8D, 0x42, 0x21]);
    rb.emit(&[0xC8, 0xB7, 0x44, 0x8D, 0x43, 0x21]);
    rb.emit(&[0xC8, 0x68, 0x8D, 0x40, 0x21]); // PLA seq (1 byte!); STA $2140
    emit_ldx_imm16(rb, 64);
    let spc_ack_lp = rb.here();
    rb.emit(&[0xCD, 0x40, 0x21]);
    let spc_got_ack = emit_br(rb, OP_BEQ);
    rb.emit(&[0xCA]);
    emit_br_back(rb, OP_BNE, spc_ack_lp);
    let spc_ack_done = rb.here();
    rb.patch_rel8(spc_got_ack, spc_ack_done);
    rb.emit(&[0xC2, 0x20]); // REP #$20 (16-bit A restored BEFORE popping words!)
    rb.emit(&[0xC6, 0x4E]);
    emit_br_back(rb, OP_BNE, spc_cmd_lp);

    let spc_done_here = rb.here();
    rb.patch_rel8(spc_skip, spc_done_here);

    // Pop obj_chr_bytes, bg1_chr_bytes, dirty_flags:
    rb.emit(&[0x68, 0x85, 0x4E]); // obj_chr_bytes -> $4E
    rb.emit(&[0x68, 0x85, 0x4A]); // bg1_chr_bytes -> $4A
    rb.emit(&[0x68, 0xAA]); // dirty_flags -> X

    // Dirty BG1 CHR (bit 1 = 2) -> VRAM word $0000:
    rb.emit(&[0x8A, 0x29, 0x02, 0x00]);
    let skip_bg1_a = emit_br(rb, OP_BEQ);
    rb.emit(&[0xA5, 0x4A]);
    let skip_bg1_b = emit_br(rb, OP_BEQ);
    rb.emit(&[0x5A, 0x48]); // save `$4E` (`obj_chr_bytes`) across `nmi_dma_section` which clobbers `$4E`!
    // Wait: push `$4E` (`LDA $4E; PHA`), preserve `X` (`PHX`), restore after `nmi_dma_section`!
    rb.emit(&[0x68, 0x7A]); // undo dummy PHY/PHA -> do exact PHX + LDA $4E; PHA!
    rb.emit(&[0xDA, 0xA5, 0x4E, 0x48]); // PHX; LDA $4E; PHA
    emit_lda_imm16(rb, 0x0000);
    rb.emit(&[0x8D, 0x16, 0x21]);
    emit_lda_imm16(rb, 0x1C20);
    rb.emit(&[0x85, 0x48]);
    emit_lda_imm16(rb, 0x1801);
    rb.emit(&[0x85, 0x4C]);
    emit_jsr(rb, nmi_dma_section);
    rb.emit(&[0x68, 0x85, 0x4E, 0xFA]); // PLA; STA $4E; PLX
    let after_bg1_chr = rb.here();
    rb.patch_rel8(skip_bg1_a, after_bg1_chr);
    rb.patch_rel8(skip_bg1_b, after_bg1_chr);

    // Dirty BG3 Font CHR (bit 2 = 4) -> VRAM word $2000:
    rb.emit(&[0x8A, 0x29, 0x04, 0x00]);
    let skip_bg3_chr = emit_br(rb, OP_BEQ);
    rb.emit(&[0xDA, 0xA5, 0x4E, 0x48]); // PHX; LDA $4E; PHA
    emit_lda_imm16(rb, 0x2000);
    rb.emit(&[0x8D, 0x16, 0x21]);
    emit_lda_imm16(rb, 0x1420);
    rb.emit(&[0x85, 0x48]);
    emit_lda_imm16(rb, 2048);
    rb.emit(&[0x85, 0x4A]);
    emit_lda_imm16(rb, 0x1801);
    rb.emit(&[0x85, 0x4C]);
    emit_jsr(rb, nmi_dma_section);
    rb.emit(&[0x68, 0x85, 0x4E, 0xFA]);
    let after_bg3_chr = rb.here();
    rb.patch_rel8(skip_bg3_chr, after_bg3_chr);

    // Dirty OBJ CHR (bit 3 = 8) -> VRAM word $4000:
    rb.emit(&[0x8A, 0x29, 0x08, 0x00]);
    let skip_obj_a = emit_br(rb, OP_BEQ);
    rb.emit(&[0xA5, 0x4E]);
    let skip_obj_b = emit_br(rb, OP_BEQ);
    rb.emit(&[0x85, 0x4A]);
    emit_lda_imm16(rb, 0x4000);
    rb.emit(&[0x8D, 0x16, 0x21]);
    emit_lda_imm16(rb, 0x2C20);
    rb.emit(&[0x85, 0x48]);
    emit_lda_imm16(rb, 0x1801);
    rb.emit(&[0x85, 0x4C]);
    emit_jsr(rb, nmi_dma_section);
    let after_obj_chr = rb.here();
    rb.patch_rel8(skip_obj_a, after_obj_chr);
    rb.patch_rel8(skip_obj_b, after_obj_chr);

    rb.emit(&[0x60]); // RTS

    // -------------------------------------------------------------------------
    // VBlank NMI Interrupt Service Routine (`nmi_addr16`)
    // -------------------------------------------------------------------------
    let nmi_addr16 = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0xC2, 0x38, 0x48, 0xDA, 0x5A, 0x0B, 0x8B]); // REP #$38; PHA; PHX; PHY; PHD; PHB
    emit_lda_imm16(rb, 0x0000);
    rb.emit(&[0x5B, 0xE2, 0x20]); // TCD; SEP #$20
    emit_lda_imm8(rb, 0x80);
    rb.emit(&[0x48, 0xAB, 0xAD, 0x10, 0x42, 0xC2, 0x20]); // DBR = $80; LDA $4210; REP #$20

    rb.emit(&[0xA5, 0x22]);
    let nmi_skip_dma = emit_br(rb, OP_BEQ);
    rb.emit(&[0x64, 0x22]);
    emit_jsr(rb, transfer_ppu_frame);
    let nmi_after_dma = rb.here();
    rb.patch_rel8(nmi_skip_dma, nmi_after_dma);

    rb.emit(&[0xE2, 0x20]); // 8-bit A
    emit_ldx_imm16(rb, 256);
    let joy_wait = rb.here();
    rb.emit(&[0xAD, 0x12, 0x42, 0x29, 0x01]);
    let joy_ready = emit_br(rb, OP_BEQ);
    rb.emit(&[0xCA]);
    emit_br_back(rb, OP_BNE, joy_wait);
    let joy_done = rb.here();
    rb.patch_rel8(joy_ready, joy_done);
    rb.emit(&[
        0xC2, 0x20, // REP #$20
        0xAD, 0x18, 0x42, 0x85, 0x26, // PAD1_LATCH
        0xAD, 0x1A, 0x42, 0x85, 0x28, // PAD2_LATCH
        0xE6, 0x24, // VBLANK_COUNT++
        0xAB, 0x2B, 0x7A, 0xFA, 0x68, 0x40, // PLB; PLD; PLY; PLX; PLA; RTI
    ]);

    // -------------------------------------------------------------------------
    // Hardware Reset Boot Routine (`reset_addr16`, entered in 6502 Emulation Mode!)
    // -------------------------------------------------------------------------
    let reset_addr16 = (rb.here() & 0xFFFF) as u16;
    rb.emit(&[0x78, 0x18, 0xFB, 0xC2, 0x38]); // SEI; CLC; XCE; REP #$38
    emit_lda_imm16(rb, 0x0000);
    rb.emit(&[0x5B]); // TCD
    emit_lda_imm16(rb, HW_STACK_TOP);
    rb.emit(&[0x1B, 0xE2, 0x20]); // TCS; SEP #$20
    emit_lda_imm8(rb, 0x80);
    rb.emit(&[0x48, 0xAB]); // DBR = $80
    emit_lda_imm8(rb, 0x01);
    rb.emit(&[0x8D, 0x0D, 0x42]); // MEMSEL = 1 (FastROM)
    let fast_entry = rb.here() + 4;
    emit_jml(rb, fast_entry);

    // Forced blank + clear PPU/DMA/NMI registers:
    emit_lda_imm8(rb, 0x8F);
    rb.emit(&[
        0x8D, 0x00, 0x21, 0x9C, 0x00, 0x42, 0x9C, 0x0B, 0x42, 0x9C, 0x0C, 0x42,
    ]);
    emit_ldx_imm16(rb, 0x0032);
    let clr_ppu_lp = rb.here();
    rb.emit(&[0x9E, 0x01, 0x21, 0xCA]);
    emit_br_back(rb, OP_BPL, clr_ppu_lp);

    // Clear LowRAM $0000..$1FFF:
    rb.emit(&[0xC2, 0x20]);
    emit_ldx_imm16(rb, 0);
    let clr_low_lp = rb.here();
    emit_stz_abs_x(rb, 0);
    rb.emit(&[0xE8, 0xE8, 0xE0, 0x00, 0x20]);
    emit_br_back(rb, OP_BCC, clr_low_lp);
    emit_lda_imm16(rb, HW_STACK_TOP);
    rb.emit(&[0x1B]); // TCS

    // SPC700 IPL Boot ROM `$AA/$BB` handshake + 308-byte driver & BRR sample upload:
    rb.emit(&[0xE2, 0x20]); // 8-bit A
    emit_ldy_imm16(rb, 2048);
    let wait_aabb = rb.here();
    emit_lda_imm8(rb, 0xAA);
    rb.emit(&[0xCD, 0x40, 0x21]);
    let retry_aa = emit_br(rb, OP_BNE);
    emit_lda_imm8(rb, 0xBB);
    rb.emit(&[0xCD, 0x41, 0x21]);
    let got_ipl = emit_br(rb, OP_BEQ);
    let retry_here = rb.here();
    rb.patch_rel8(retry_aa, retry_here);
    rb.emit(&[0x88]);
    emit_br_back(rb, OP_BNE, wait_aabb);
    let skip_ipl = emit_br(rb, OP_BRA);

    let got_ipl_here = rb.here();
    rb.patch_rel8(got_ipl, got_ipl_here);
    rb.emit(&[0xC2, 0x20]);
    emit_lda_imm16(rb, SPC_DRIVER_ARAM_ADDR);
    rb.emit(&[0x8D, 0x42, 0x21, 0xE2, 0x20]);
    emit_lda_imm8(rb, 0x01);
    rb.emit(&[0x8D, 0x41, 0x21]);
    emit_lda_imm8(rb, 0xCC);
    rb.emit(&[0x8D, 0x40, 0x21]);
    let wait_cc = rb.here();
    rb.emit(&[0xCD, 0x40, 0x21]);
    emit_br_back(rb, OP_BNE, wait_cc);

    emit_ldx_imm16(rb, 0);
    let spc_send_lp = rb.here();
    let [sbl, sbh] = spc_rom_addr16.to_le_bytes();
    rb.emit(&[0xBD, sbl, sbh, 0x8D, 0x41, 0x21, 0x8A, 0x8D, 0x40, 0x21]);
    let wait_idx = rb.here();
    rb.emit(&[0xCD, 0x40, 0x21]);
    emit_br_back(rb, OP_BNE, wait_idx);
    rb.emit(&[0xE8]);
    let [cl, ch] = (spc_blob.len() as u16).to_le_bytes();
    rb.emit(&[0xE0, cl, ch]);
    emit_br_back(rb, OP_BCC, spc_send_lp);

    rb.emit(&[0xC2, 0x20]);
    emit_lda_imm16(rb, SPC_DRIVER_ARAM_ADDR);
    rb.emit(&[0x8D, 0x42, 0x21, 0xE2, 0x20, 0x9C, 0x41, 0x21]);
    let mut kick = (spc_blob.len() as u8).wrapping_add(1);
    if kick == 0 {
        kick = 1;
    }
    emit_lda_imm8(rb, kick);
    rb.emit(&[0x8D, 0x40, 0x21]);
    emit_ldy_imm16(rb, 512);
    let wait_ready = rb.here();
    rb.emit(&[0xAD, 0x40, 0x21]);
    let spc_ready = emit_br(rb, OP_BEQ);
    rb.emit(&[0x88]);
    emit_br_back(rb, OP_BNE, wait_ready);
    let spc_ready_here = rb.here();
    rb.patch_rel8(spc_ready, spc_ready_here);
    rb.emit(&[0x9C, 0x40, 0x21]); // clear CPU $2140 = 0

    let skip_ipl_here = rb.here();
    rb.patch_rel8(skip_ipl, skip_ipl_here);
    rb.emit(&[0xC2, 0x20]); // REP #$20 (16-bit A, X, Y)

    // Initialize `MEM_PAGES` ($20), `WLP` ($18), `WFP` ($1A), and Wasm Globals:
    let init_pages = (module.initial_pages.max(1) as u16).min(8);
    emit_lda_imm16(rb, init_pages);
    rb.emit(&[0x85, 0x20]);
    emit_lda_imm16(rb, LOCAL_STACK_INIT);
    rb.emit(&[0x85, 0x18, 0x85, 0x1A]);

    for (gi, g) in module.globals.iter().enumerate() {
        let gaddr = GLOBALS_BASE + (gi as u16) * 8;
        for w in 0..4u16 {
            let word = ((g.init >> (w * 16)) & 0xFFFF) as u16;
            if word != 0 {
                emit_lda_imm16(rb, word);
                let [al, ah] = (gaddr + w * 2).to_le_bytes();
                rb.emit(&[0x8D, al, ah]);
            }
        }
    }

    // Copy Wasm Active Data Segments (word-accelerated per bank-aligned chunk!):
    if !seg_descriptors.is_empty() {
        emit_ldx_imm16(rb, 0);
        let seg_outer = rb.here();
        let [stl, sth] = seg_table_addr16.to_le_bytes();
        rb.emit(&[0xBD, stl, sth, 0x85, 0x34]);
        let [s2l, s2h] = (seg_table_addr16 + 2).to_le_bytes();
        rb.emit(&[0xBD, s2l, s2h, 0x85, 0x36]);
        let [s4l, s4h] = (seg_table_addr16 + 4).to_le_bytes();
        rb.emit(&[0xBD, s4l, s4h, 0x85, 0x40]);
        let [s6l, s6h] = (seg_table_addr16 + 6).to_le_bytes();
        rb.emit(&[0xBD, s6l, s6h, 0x85, 0x42]);
        let [s8l, s8h] = (seg_table_addr16 + 8).to_le_bytes();
        rb.emit(&[0xBD, s8l, s8h, 0x85, 0x4E]); // chunk_len

        emit_jsr(rb, nmi_wasm_to_snes); // `$40:$42` -> `[$44]` once for the entire chunk!
        emit_ldy_imm16(rb, 0);
        rb.emit(&[0xA5, 0x4E, 0x29, 0xFE, 0xFF]);
        let seg_no_words = emit_br(rb, OP_BEQ);
        rb.emit(&[0x85, 0x48]); // even byte limit
        let seg_word_lp = rb.here();
        rb.emit(&[0xB7, 0x34, 0x97, 0x44, 0xC8, 0xC8, 0xC4, 0x48]);
        emit_br_back(rb, OP_BCC, seg_word_lp);

        let seg_tail_chk = rb.here();
        rb.patch_rel8(seg_no_words, seg_tail_chk);
        rb.emit(&[0xA5, 0x4E, 0x29, 0x01, 0x00]);
        let seg_even_done = emit_br(rb, OP_BEQ);
        rb.emit(&[0xE2, 0x20, 0xB7, 0x34, 0x97, 0x44, 0xC2, 0x20]);
        let seg_chunk_done = rb.here();
        rb.patch_rel8(seg_even_done, seg_chunk_done);

        emit_add_x(rb, 10);
        let [tot_l, tot_h] = ((seg_descriptors.len() * 10) as u16).to_le_bytes();
        rb.emit(&[0xE0, tot_l, tot_h]);
        emit_br_back(rb, OP_BCC, seg_outer);
    }

    // Initialize Wasm Operand Stack `X` and run `start` + `snes_boot()` + `snes_ppu_ptr()`:
    emit_ldx_imm16(rb, OP_STACK_INIT);
    if let Some(start_fn) = wasm_start_addr {
        emit_jsl(rb, start_fn);
    }
    emit_jsl(rb, snes_boot_addr);
    emit_jsl(rb, snes_ppu_ptr_addr);
    emit_lda_abs_x(rb, 0);
    rb.emit(&[0x85, 0x2A]);
    emit_lda_abs_x(rb, 2);
    rb.emit(&[0x85, 0x2C]);
    emit_add_x(rb, 8);

    // Configure S-PPU Mode 1 registers while in Forced Blank:
    rb.emit(&[0xE2, 0x20]);
    for (reg, val) in [
        (0x01u8, 0x02u8), // OBSEL = $02 (8x8/16x16 sprites, OBJ CHR at VRAM word $4000)
        (0x05, 0x09),     // BGMODE = $09 (Mode 1 + BG3 high priority)
        (0x07, 0x30),     // BG1SC = $30 (32x32 map at VRAM word $3000)
        (0x09, 0x38),     // BG3SC = $38 (32x32 map at VRAM word $3800)
        (0x0B, 0x00),     // BG12NBA = $00 (BG1 4bpp CHR at VRAM word $0000)
        (0x0C, 0x02),     // BG34NBA = $02 (BG3 2bpp Font CHR at VRAM word $2000)
        (0x15, 0x80),     // VMAIN = $80 (word step on $2119)
        (0x2C, 0x15),     // TM = $15 (BG1 + BG3 + OBJ enabled on main screen)
    ] {
        emit_lda_imm8(rb, val);
        rb.emit(&[0x8D, reg, 0x21]);
    }
    rb.emit(&[0xC2, 0x20, 0xDA]); // REP #$20; PHX
    emit_jsr(rb, transfer_ppu_frame);
    rb.emit(&[0xFA]); // PLX

    // Release Forced Blank (`INIDISP = $0F`) and enable VBlank NMI + Auto-Joypad (`NMITIMEN = $81`):
    rb.emit(&[0xE2, 0x20]);
    emit_lda_imm8(rb, 0x0F);
    rb.emit(&[0x8D, 0x00, 0x21, 0xAD, 0x10, 0x42]);
    emit_lda_imm8(rb, 0x81);
    rb.emit(&[0x8D, 0x00, 0x42, 0xC2, 0x20]);

    // Main Frame Loop:
    let main_loop = rb.here();
    rb.emit(&[0xA5, 0x24]);
    let wait_vbl = rb.here();
    rb.emit(&[0xCB, 0xC5, 0x24]); // WAI; CMP $24
    emit_br_back(rb, OP_BEQ, wait_vbl);

    emit_add_x(rb, -16);
    rb.emit(&[0xA5, 0x26]); // pad1 -> NOS ($0008,X)
    emit_sta_abs_x(rb, 8);
    emit_stz_abs_x(rb, 10);
    rb.emit(&[0xA5, 0x28]); // pad2 -> TOS ($0000,X)
    emit_sta_abs_x(rb, 0);
    emit_stz_abs_x(rb, 2);

    emit_jsl(rb, snes_step_addr);
    emit_add_x(rb, 8);

    emit_lda_imm16(rb, 1);
    rb.emit(&[0x85, 0x22]); // NMI_READY = 1
    emit_jml(rb, main_loop);

    Ok((reset_addr16, nmi_addr16, irq_rti_addr16))
}
