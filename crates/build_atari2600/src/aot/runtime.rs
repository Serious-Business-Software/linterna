//! Builds the MOS 6507 Fixed Master ROM Bank (`$1800..$1FFF`), 32-bit Math Runtime Bank 0
//! (`$1000..$17FF`), and 64-bit / Bulk-Memory Runtime Bank 1 (`$1000..$17FF`).
//!
//! Every NTSC frame emitted by the kernel is locked to **262 scanlines**:
//! `3` VSYNC + `37` VBLANK (`TIM64T = 43`) + `192` visible asymmetric TIA scanlines + `30` Overscan (`TIM64T = 34`).

use crate::aot::asm::Asm6502;
use anyhow::Result;
use std::collections::BTreeMap;

// Zero-Page Register Map ($80..$BF); $C0..$FF (64 bytes) is reserved for the 6507 hardware stack.
pub const ZP_R0: u8 = 0x80; // $80..$87 (64-bit / low 32-bit value 0)
pub const ZP_R1: u8 = 0x88; // $88..$8F (64-bit / low 32-bit value 1)
pub const ZP_R2: u8 = 0x90; // $90..$97 (64-bit scratch / quotient)
pub const ZP_R3: u8 = 0x98; // $98..$9F (64-bit scratch / remainder)
pub const ZP_VSP: u8 = 0xA0; // $A0..$A1 u16 operand stack slot index (RAM banks 10..15)
pub const ZP_FBP: u8 = 0xA2; // $A2..$A3 u16 current frame local base slot (RAM banks 4..9)
pub const ZP_LSP: u8 = 0xA4; // $A4..$A5 u16 next free local slot (RAM banks 4..9)
pub const ZP_CSP: u8 = 0xA6; // $A6..$A7 u16 call return stack slot (RAM banks 2..3)
pub const ZP_PTR0: u8 = 0xA8; // $A8..$A9 u16 indirect pointer 0
pub const ZP_PTR1: u8 = 0xAA; // $AA..$AB u16 indirect pointer 1
pub const ZP_CUR_ROM_BANK: u8 = 0xAC;
pub const ZP_TMP0: u8 = 0xAD;
pub const ZP_TMP1: u8 = 0xAE;
pub const ZP_TMP2: u8 = 0xAF;
pub const ZP_TMP3: u8 = 0xB0;
pub const ZP_MEM_PAGES: u8 = 0xB1;
pub const ZP_FRONT_RAM_LO: u8 = 0xB2;
pub const ZP_FRONT_RAM_HI: u8 = 0xB3;
pub const ZP_PHASE_VBLANK: u8 = 0xB4;
pub const ZP_HAS_NEW_TIA: u8 = 0xB5;
pub const ZP_NEW_TIA_LO: u8 = 0xB6;
pub const ZP_NEW_TIA_HI: u8 = 0xB7;
pub const ZP_NEW_TIA_B2: u8 = 0xB8;
pub const ZP_TV_ACTIVE: u8 = 0xB9;
pub const ZP_JMP_VEC: u8 = 0xBA; // $BA..$BB indirect JMP target (never $FF)
pub const ZP_IDX: u8 = 0xBC; // $BC..$BD u16 index scratch
pub const ZP_EXTRA: u8 = 0xBE; // $BE..$BF u16 extra scratch
pub const ZP_LAT_INPUTS: u8 = 0xC0; // $C0..$C1 u16 latched full 2-player + switch inputs
pub const ZP_CUR_INPUTS: u8 = 0xC2; // $C2..$C3 u16 instantaneous full inputs

// 3E RAM bank assignments (128 banks x 1 KB = 128 KB total)
pub const RAM_BANK_TIA_FALLBACK: u8 = 0;
pub const RAM_BANK_GLOBALS: u8 = 1;
pub const RAM_BANK_CALLSTACK: u8 = 2; // Banks 2..3 (256 frames)
pub const RAM_BANK_LOCALS: u8 = 4; // Banks 4..9 (768 slots)
pub const RAM_BANK_VSTACK: u8 = 10; // Banks 10..15 (768 slots)
pub const RAM_BANK_LINEAR_MEM: u8 = 16; // Banks 16..79 (64 KB Wasm Page 0)

// 3E ROM bank assignments
pub const ROM_BANK_MATH32: u8 = 0;
pub const ROM_BANK_MATH64: u8 = 1;
pub const ROM_BANK_VM: u8 = 2; // Locals, globals, linear memory load/store, fast i32 ALU
pub const ROM_BANK_META: u8 = 3; // Function descriptors, indirect table, global init

// Bank 2 (VM Primitives) op indices
pub const VM_SELECT: u8 = 0;
pub const VM_LOCAL_GET: u8 = 1; // ZP_IDX = u16 local index
pub const VM_LOCAL_SET: u8 = 2; // ZP_IDX = u16 local index
pub const VM_LOCAL_TEE: u8 = 3; // ZP_IDX = u16 local index
pub const VM_GLOBAL_GET: u8 = 4; // ZP_IDX = u16 global index
pub const VM_GLOBAL_SET: u8 = 5; // ZP_IDX = u16 global index
pub const VM_ADD_TOS_R0: u8 = 6; // ZP_R0[0..3] = u32 offset
pub const VM_MEM_LOAD: u8 = 7; // ZP_TMP1 = MEM_LOAD* kind
pub const VM_MEM_STORE: u8 = 8; // ZP_TMP1 = byte width
pub const VM_MEM_STORE_OFF_R3: u8 = 9; // ZP_TMP1 = byte width, ZP_R3[0..3] = u32 offset
pub const VM_I32_ADD: u8 = 10;
pub const VM_I32_SUB: u8 = 11;
pub const VM_I32_AND: u8 = 12;
pub const VM_I32_OR: u8 = 13;
pub const VM_I32_XOR: u8 = 14;
pub const VM_I32_EQZ: u8 = 15;
pub const VM_I32_EQ: u8 = 16;
pub const VM_I32_NE: u8 = 17;
pub const VM_COPY_UNALIGNED_TIA: u8 = 18;

// TIA & RIOT hardware registers
const VSYNC: u8 = 0x00;
const VBLANK: u8 = 0x01;
const WSYNC: u8 = 0x02;
const NUSIZ0: u8 = 0x04;
const NUSIZ1: u8 = 0x05;
const COLUP0: u8 = 0x06;
const COLUP1: u8 = 0x07;
const COLUPF: u8 = 0x08;
const COLUBK: u8 = 0x09;
const CTRLPF: u8 = 0x0A;
const REFP0: u8 = 0x0B;
const REFP1: u8 = 0x0C;
const PF0: u8 = 0x0D;
const PF1: u8 = 0x0E;
const PF2: u8 = 0x0F;
const RESP0: u8 = 0x10;
const AUDC0: u8 = 0x15;
const AUDC1: u8 = 0x16;
const AUDF0: u8 = 0x17;
const AUDF1: u8 = 0x18;
const AUDV0: u8 = 0x19;
const AUDV1: u8 = 0x1A;
const GRP0: u8 = 0x1B;
const GRP1: u8 = 0x1C;
const ENAM0: u8 = 0x1D;
const ENAM1: u8 = 0x1E;
const ENABL: u8 = 0x1F;
const HMP0_ABS: u16 = 0x0020;
const HMOVE: u8 = 0x2A;
const HMCLR: u8 = 0x2B;
const INPT4: u8 = 0x0C;
const INPT5: u8 = 0x0D;
const CART_RAM_HI_SEL: u8 = 0x3D;
const CART_RAM_SEL: u8 = 0x3E;
const CART_ROM_SEL: u8 = 0x3F;

const SWCHA: u16 = 0x0280;
const SWCHB: u16 = 0x0282;
const INTIM: u16 = 0x0284;
const TIMINT: u16 = 0x0285;
const TIM1T: u16 = 0x0294;
const TIM64T: u16 = 0x0296;

// Bank 0 (32-bit Math & Bitwise) op indices
pub const B0_MUL: u8 = 0;
pub const B0_DIV_U: u8 = 1;
pub const B0_DIV_S: u8 = 2;
pub const B0_REM_U: u8 = 3;
pub const B0_REM_S: u8 = 4;
pub const B0_SHL: u8 = 5;
pub const B0_SHR_U: u8 = 6;
pub const B0_SHR_S: u8 = 7;
pub const B0_ROTL: u8 = 8;
pub const B0_ROTR: u8 = 9;
pub const B0_CLZ: u8 = 10;
pub const B0_CTZ: u8 = 11;
pub const B0_POPCNT: u8 = 12;
pub const B0_LT_U: u8 = 13;
pub const B0_LT_S: u8 = 14;
pub const B0_GT_U: u8 = 15;
pub const B0_GT_S: u8 = 16;
pub const B0_LE_U: u8 = 17;
pub const B0_LE_S: u8 = 18;
pub const B0_GE_U: u8 = 19;
pub const B0_GE_S: u8 = 20;
pub const B0_EXTEND8_S: u8 = 21;
pub const B0_EXTEND16_S: u8 = 22;

// Bank 1 (64-bit Math, Conversions & Bulk Memory) op indices
pub const B1_ADD64: u8 = 0;
pub const B1_SUB64: u8 = 1;
pub const B1_AND64: u8 = 2;
pub const B1_OR64: u8 = 3;
pub const B1_XOR64: u8 = 4;
pub const B1_MUL64: u8 = 5;
pub const B1_DIV_U64: u8 = 6;
pub const B1_DIV_S64: u8 = 7;
pub const B1_REM_U64: u8 = 8;
pub const B1_REM_S64: u8 = 9;
pub const B1_SHL64: u8 = 10;
pub const B1_SHR_U64: u8 = 11;
pub const B1_SHR_S64: u8 = 12;
pub const B1_ROTL64: u8 = 13;
pub const B1_ROTR64: u8 = 14;
pub const B1_CLZ64: u8 = 15;
pub const B1_CTZ64: u8 = 16;
pub const B1_POPCNT64: u8 = 17;
pub const B1_EQZ64: u8 = 18;
pub const B1_EQ64: u8 = 19;
pub const B1_NE64: u8 = 20;
pub const B1_LT_U64: u8 = 21;
pub const B1_LT_S64: u8 = 22;
pub const B1_GT_U64: u8 = 23;
pub const B1_GT_S64: u8 = 24;
pub const B1_LE_U64: u8 = 25;
pub const B1_LE_S64: u8 = 26;
pub const B1_GE_U64: u8 = 27;
pub const B1_GE_S64: u8 = 28;
pub const B1_EXTEND8_S64: u8 = 29;
pub const B1_EXTEND16_S64: u8 = 30;
pub const B1_EXTEND32_S64: u8 = 31;
pub const B1_EXTEND_I32_U: u8 = 32;
pub const B1_EXTEND_I32_S: u8 = 33;
pub const B1_WRAP_I64: u8 = 34;
pub const B1_MEM_COPY: u8 = 35;
pub const B1_MEM_FILL: u8 = 36;
pub const B1_MEM_SIZE: u8 = 37;
pub const B1_MEM_GROW: u8 = 38;

// Memory load/store width/sign encodings passed in A to `mem_load_op` / `mem_store_op`
pub const MEM_LOAD8_U: u8 = 0;
pub const MEM_LOAD8_S: u8 = 1;
pub const MEM_LOAD16_U: u8 = 2;
pub const MEM_LOAD16_S: u8 = 3;
pub const MEM_LOAD32_U: u8 = 4;
pub const MEM_LOAD32_S: u8 = 5;
pub const MEM_LOAD64: u8 = 6;

pub const MEM_STORE8: u8 = 1;
pub const MEM_STORE16: u8 = 2;
pub const MEM_STORE32: u8 = 4;
pub const MEM_STORE64: u8 = 8;

/// Addresses of Fixed Master Bank (`$1800..$1FFF`) entry points called by compiled Wasm banks.
#[derive(Clone, Debug)]
pub struct FixedExports {
    pub tv_yield_check: u16,
    pub switch_bank_1000: u16,
    pub branch_far_inline: u16,
    pub wasm_call_direct: u16,
    pub wasm_call_indirect: u16,
    pub wasm_ret: u16,
    pub trap_unreachable: u16,
    pub push_zero: u16,
    pub push_u8: u16,
    pub push_r0_32: u16,
    pub push_r0_64: u16,
    pub pop_r0_32: u16,
    pub pop_r0_64: u16,
    pub pop_r1_r0_32: u16,
    pub pop_r1_r0_64: u16,
    pub op_drop: u16,
    pub unwind_keep0: u16,
    pub unwind_keep1: u16,
    pub read_slot8_to_r0: u16,
    pub write_r0_to_slot8: u16,
    pub call_bank0_op: u16,
    pub call_bank1_op: u16,
    pub call_vm_op: u16,
    pub local_get_u8: u16,
    pub local_get32_u8: u16,
    pub local_set_u8: u16,
    pub local_set32_u8: u16,
    pub local_tee_u8: u16,
    pub read_linear_byte_r2: u16,
    pub write_linear_byte_r2: u16,
    pub read_linear_4_r0: u16,
    pub write_linear_4_r1: u16,
    pub write_linear_16_r2: u16,
    pub write_fallback_tia_r3: u16,
}

/// Entry-point function indices stored in ROM Bank 2 metadata header.
#[derive(Clone, Copy, Debug)]
pub struct EntryFuncs {
    pub start_func: Option<u16>,
    pub boot_func: Option<u16>,
    pub step_func: Option<u16>,
    pub tia_ptr_func: Option<u16>,
    pub initial_mem_pages: u8,
    pub table_len: u16,
    pub data_start_bank: u8,
    pub data_start_off: u16,
}

/// Builds the Fixed Master Bank (`$1800..$1FFF`, 2048 bytes) and returns `(bytes, exports)`.
pub fn build_fixed_bank(entries: EntryFuncs) -> Result<(Vec<u8>, FixedExports)> {
    let mut a = Asm6502::new(0x1800);

    // =========================================================================
    // 1. BOOT & MAIN CARTRIDGE LOOP
    // =========================================================================
    a.label("reset_entry")?;
    a.sei();
    a.cld();
    a.ldx_imm(0xFF);
    a.txs();

    // Clear TIA ($00..$2C) and RIOT Zero-Page ($80..$FE)
    a.lda_imm(0);
    a.ldx_imm(0x2C);
    a.label("clr_tia")?;
    a.sta_zpx(0x00);
    a.dex();
    a.bpl("clr_tia");

    a.ldx_imm(0x7E);
    a.label("clr_zp")?;
    a.sta_zpx(0x80);
    a.dex();
    a.bpl("clr_zp");

    a.lda_imm(entries.initial_mem_pages.max(1));
    a.sta_zp(ZP_MEM_PAGES);
    a.lda_imm(0x02);
    a.sta_zp(VBLANK);

    // Initialize striped globals from ROM_BANK_META ($1000..$13FF -> RAM_BANK_GLOBALS $1400..$17FF)
    a.ldx_imm(0);
    a.label("init_glob_loop")?;
    a.lda_imm(ROM_BANK_META);
    a.sta_zp(CART_ROM_SEL);
    a.lda_absx(0x1000);
    a.sta_zp(ZP_TMP0);
    a.lda_absx(0x1100);
    a.sta_zp(ZP_TMP1);
    a.lda_absx(0x1200);
    a.pha();
    a.lda_absx(0x1300);
    a.tay();
    a.lda_imm(RAM_BANK_GLOBALS);
    a.sta_zp(CART_RAM_SEL);
    a.lda_zp(ZP_TMP0);
    a.sta_absx(0x1400);
    a.lda_zp(ZP_TMP1);
    a.sta_absx(0x1500);
    a.pla();
    a.sta_absx(0x1600);
    a.tya();
    a.sta_absx(0x1700);
    a.inx();
    a.bne("init_glob_loop");

    // Copy active Wasm data segments stream starting at (data_start_bank, $1000 + data_start_off):
    // Format: repeated [ram_b0, ram_b1, ram_b2, len_lo, len_hi, bytes...], terminated by len == 0.
    a.lda_imm(entries.data_start_bank);
    a.sta_zp(ZP_TMP3);
    a.lda_imm((entries.data_start_off & 0xFF) as u8);
    a.sta_zp(ZP_PTR1);
    a.lda_imm(0x10 | ((entries.data_start_off >> 8) as u8 & 0x07));
    a.sta_zp(ZP_PTR1 + 1);

    a.label("data_seg_next")?;
    a.jsr_label("read_data_stream_byte");
    a.sta_zp(ZP_R2); // dst_b0
    a.jsr_label("read_data_stream_byte");
    a.sta_zp(ZP_R2 + 1); // dst_b1
    a.jsr_label("read_data_stream_byte");
    a.sta_zp(ZP_R2 + 2); // dst_b2
    a.jsr_label("read_data_stream_byte");
    a.sta_zp(ZP_R3); // len_lo
    a.jsr_label("read_data_stream_byte");
    a.sta_zp(ZP_R3 + 1); // len_hi
    a.ora_zp(ZP_R3);
    a.beq("data_seg_done");

    a.label("data_byte_loop")?;
    a.jsr_label("read_data_stream_byte");
    a.jsr_label("write_linear_byte_r2");
    a.inc_zp(ZP_R2);
    a.bne("data_no_carry");
    a.inc_zp(ZP_R2 + 1);
    a.bne("data_no_carry");
    a.inc_zp(ZP_R2 + 2);
    a.label("data_no_carry")?;
    a.lda_zp(ZP_R3);
    a.bne("data_dec_lo");
    a.dec_zp(ZP_R3 + 1);
    a.label("data_dec_lo")?;
    a.dec_zp(ZP_R3);
    a.lda_zp(ZP_R3);
    a.ora_zp(ZP_R3 + 1);
    a.bne("data_byte_loop");
    a.jmp_label("data_seg_next");

    a.label("data_seg_done")?;
    // Run optional Wasm `start` and `a26_boot` during power-on VBLANK before starting 262-line TV beam!
    if let Some(idx) = entries.start_func {
        a.lda_imm((idx & 0xFF) as u8);
        a.ldx_imm((idx >> 8) as u8);
        a.jsr_label("wasm_call_direct");
    }
    if let Some(idx) = entries.boot_func {
        a.lda_imm((idx & 0xFF) as u8);
        a.ldx_imm((idx >> 8) as u8);
        a.jsr_label("wasm_call_direct");
    }
    a.jsr_label("refresh_tia_ptr");

    // Enable 262-scanline NTSC beam scheduler and render Frame 0 (Title/Boot TiaFrame) before
    // entering `main_step_loop`, so Step 1 samples fresh Frame 1 controller inputs immediately!
    a.lda_imm(1);
    a.sta_zp(ZP_TV_ACTIVE);
    a.sta_abs(TIM1T);
    a.nop();
    a.jsr_label("tv_force_slice"); // VSYNC #1 + Frame 0 VBlank + flip boot TiaFrame
    a.jsr_label("tv_force_slice"); // Frame 0 192 visible lines + arm Overscan
    a.jsr_label("tv_force_slice"); // Frame 0 Overscan + VSYNC #2 + sample Frame 1 inputs!

    // Main frame-driven Wasm step loop
    a.label("main_step_loop")?;
    if let Some(step_idx) = entries.step_func {
        // Consume 16-bit latched inputs and clear latch so next VSYNC samples fresh held keys
        a.lda_zp(ZP_LAT_INPUTS);
        a.sta_zp(ZP_R0);
        a.lda_zp(ZP_LAT_INPUTS + 1);
        a.sta_zp(ZP_R0 + 1);
        a.lda_imm(0);
        a.sta_zp(ZP_R0 + 2);
        a.sta_zp(ZP_R0 + 3);
        a.sta_zp(ZP_LAT_INPUTS);
        a.sta_zp(ZP_LAT_INPUTS + 1);
        a.jsr_label("push_r0_32");
        a.lda_imm((step_idx & 0xFF) as u8);
        a.ldx_imm((step_idx >> 8) as u8);
        a.jsr_label("wasm_call_direct");
        a.jsr_label("op_drop");
        a.jsr_label("refresh_tia_ptr");
    }
    // Yield remainder of current TV slice so newly published TiaFrame is displayed smoothly
    a.jsr_label("tv_force_slice");
    a.jmp_label("main_step_loop");

    // Calls `a26_tia_ptr()` (if exported) and signals `ZP_HAS_NEW_TIA = 1`.
    // If the returned 24-bit pointer is not 1024-byte aligned, copies 1,024 bytes into RAM Bank 0.
    a.label("refresh_tia_ptr")?;
    if let Some(ptr_idx) = entries.tia_ptr_func {
        a.lda_imm((ptr_idx & 0xFF) as u8);
        a.ldx_imm((ptr_idx >> 8) as u8);
        a.jsr_label("wasm_call_direct");
        a.jsr_label("pop_r0_32");
        a.lda_zp(ZP_R0);
        a.sta_zp(ZP_NEW_TIA_LO);
        a.lda_zp(ZP_R0 + 1);
        a.sta_zp(ZP_NEW_TIA_HI);
        a.lda_zp(ZP_R0 + 2);
        a.sta_zp(ZP_NEW_TIA_B2);
        a.lda_zp(ZP_R0);
        a.bne("copy_unaligned_now");
        a.lda_zp(ZP_R0 + 1);
        a.and_imm(0x03);
        a.beq("mark_new_tia");

        a.label("copy_unaligned_now")?;
        a.lda_imm(VM_COPY_UNALIGNED_TIA);
        a.jsr_label("call_vm_op");

        a.label("mark_new_tia")?;
        a.lda_imm(1);
        a.sta_zp(ZP_HAS_NEW_TIA);
    }
    a.rts();

    // Reads one byte from `(ZP_TMP3 = bank, ZP_PTR1 = $1000..$17FF)` and advances across 2 KB ROM banks.
    a.label("read_data_stream_byte")?;
    a.lda_zp(ZP_TMP3);
    a.sta_zp(CART_ROM_SEL);
    a.ldy_imm(0);
    a.lda_indy(ZP_PTR1);
    a.pha();
    a.inc_zp(ZP_PTR1);
    a.bne("rds_done");
    a.inc_zp(ZP_PTR1 + 1);
    a.lda_zp(ZP_PTR1 + 1);
    a.cmp_imm(0x18);
    a.bcc("rds_done");
    a.lda_imm(0x10);
    a.sta_zp(ZP_PTR1 + 1);
    a.inc_zp(ZP_TMP3);
    a.label("rds_done")?;
    a.pla();
    a.rts();

    // =========================================================================
    // 2. NTSC 262-SCANLINE TIA KERNEL & COOPERATIVE BEAM SCHEDULER
    // =========================================================================
    a.label("tv_yield_check")?;
    a.php();
    a.pha();
    a.lda_zp(ZP_TV_ACTIVE);
    a.beq("tv_not_active");
    a.lda_abs(TIMINT);
    a.bmi("tv_do_slice_from_pha");
    a.lda_abs(INTIM);
    a.bmi("tv_do_slice_from_pha");
    a.cmp_imm(12);
    a.bcc("tv_do_slice_from_pha");
    a.label("tv_not_active")?;
    a.pla();
    a.plp();
    a.rts();

    a.label("tv_force_slice")?;
    a.php();
    a.pha();

    a.label("tv_do_slice_from_pha")?;
    a.txa();
    a.pha();
    a.tya();
    a.pha();
    a.lda_zp(ZP_EXTRA);
    a.pha();
    a.lda_zp(ZP_EXTRA + 1);
    a.pha();
    a.lda_zp(ZP_CUR_ROM_BANK);
    a.pha();

    a.lda_zp(ZP_PHASE_VBLANK);
    a.bne("tv_in_vblank");
    a.jmp_label("tv_in_overscan");
    a.label("tv_in_vblank")?;

    // --- Finish 37-line VBlank -> Draw 192 Visible Scanlines -> Start 30-line Overscan ---
    a.label("wait_vblank_end")?;
    a.lda_abs(TIMINT);
    a.bmi("vblank_timer_done");
    a.lda_abs(INTIM);
    a.bmi("vblank_timer_done");
    a.bne("wait_vblank_end");
    a.label("vblank_timer_done")?;

    // Select active TIA Front-Buffer 3E RAM bank ($1000..$13FF) and turn VBLANK off inside HBLANK of Line 0!
    a.lda_zp(ZP_FRONT_RAM_HI);
    a.sta_zp(CART_RAM_HI_SEL);
    a.lda_zp(ZP_FRONT_RAM_LO);
    a.sta_zp(CART_RAM_SEL);
    a.ldx_imm(0);
    a.ldy_imm(0);
    a.lda_imm(0);
    a.sta_zp(WSYNC); // Finishes VBlank line 36 -> Cycle 0 of Visible Line 0!
    a.sta_zp(VBLANK); // Cycle 3 of Visible Line 0 (inside HBLANK before pixel 0!)

    // 4-scanline unrolled 192-scanline asymmetric playfield + 2-player + 2-missile + ball kernel!
    a.label("band_loop")?;
    for sub in 0..4_u8 {
        if sub > 0 {
            a.sta_zp(WSYNC); // Finishes previous sub-line -> Cycle 0!
        }
        a.lda_absy(0x1100);
        a.sta_zp(GRP0);
        a.lda_absy(0x1200);
        a.sta_zp(GRP1);
        a.lda_absx(0x1000);
        a.sta_zp(PF0);
        a.lda_absx(0x1030);
        a.sta_zp(PF1);
        a.lda_absx(0x1060);
        a.sta_zp(PF2);
        a.lda_absx(0x1090);
        a.sta_zp(PF0);
        a.lda_absx(0x10C0);
        a.sta_zp(PF1);
        a.lda_absx(0x1300);
        a.sta_zp(PF2);

        if sub == 0 || sub == 2 {
            a.lda_absy(0x1340);
            a.sta_zp(ENABL);
            a.lsr_a();
            a.sta_zp(ENAM0);
            a.iny();
        } else if sub == 1 {
            a.lda_absy(0x1340);
            a.sta_zp(ENAM1);
            a.iny();
        } else {
            a.iny();
            a.inx();
            a.cpx_imm(48);
            a.beq("visible_done");
            a.sta_zp(WSYNC); // Finishes sub-line 3 -> Cycle 0 of next band's sub-line 0!
            a.jmp_label("band_loop"); // Cycle 3 of next band's sub-line 0!
        }
    }

    a.label("visible_done")?;
    a.sta_zp(WSYNC); // Finishes visible line 191 -> Cycle 0 of Overscan line 0!
    a.lda_imm(0x02);
    a.sta_zp(VBLANK);
    a.lda_imm(0);
    a.sta_zp(CART_RAM_HI_SEL);
    for reg in [GRP0, GRP1, PF0, PF1, PF2, ENAM0, ENAM1, ENABL] {
        a.sta_zp(reg);
    }
    a.lda_imm(34);
    a.sta_abs(TIM64T);
    a.lda_imm(0);
    a.sta_zp(ZP_PHASE_VBLANK);
    a.jmp_label("tv_restore_and_rts");

    // --- Finish 30-line Overscan -> Pulse 3-line VSYNC -> Start 37-line VBlank ---
    a.label("tv_in_overscan")?;
    a.label("wait_overscan_end")?;
    a.lda_abs(TIMINT);
    a.bmi("overscan_timer_done");
    a.lda_abs(INTIM);
    a.bmi("overscan_timer_done");
    a.bne("wait_overscan_end");
    a.label("overscan_timer_done")?;
    a.sta_zp(WSYNC); // Finishes Overscan line 29 (262nd line!) -> Cycle 0 of VSYNC line 0!

    a.lda_imm(0x02);
    a.sta_zp(VSYNC);
    a.sta_zp(WSYNC);
    a.sta_zp(WSYNC);
    a.sta_zp(WSYNC);
    a.lda_imm(0x00);
    a.sta_zp(VSYNC);

    // Cycle 5 of VBlank line 0: arm TIM64T = 43 for 37-line VBlank
    a.lda_imm(43);
    a.sta_abs(TIM64T);
    a.lda_imm(1);
    a.sta_zp(ZP_PHASE_VBLANK);

    // Sample full 14-bit hardware inputs (SWCHA P1+P2, INPT4+INPT5, SWCHB Reset/Select/DiffA)
    // Low byte: bit0=UP, bit1=DOWN, bit2=LEFT, bit3=RIGHT, bit4=FIRE, bit5=RESET, bit6=SELECT, bit7=LEFT_DIFF_A
    // High byte: bit0=RIGHT_DIFF_A, bit1..4=P2_UP..P2_RIGHT, bit5=P2_FIRE
    a.lda_abs(SWCHA);
    a.eor_imm(0xFF);
    a.sta_zp(ZP_EXTRA); // upper nibble = P1, lower nibble = P2
    a.lsr_a();
    a.lsr_a();
    a.lsr_a();
    a.lsr_a();
    a.and_imm(0x0F);
    a.tax();
    a.lda_zp(INPT4);
    a.bmi("no_p1_fire");
    a.txa();
    a.ora_imm(0x10);
    a.tax();
    a.label("no_p1_fire")?;
    a.lda_abs(SWCHB);
    a.sta_zp(ZP_EXTRA + 1);
    a.eor_imm(0xFF);
    a.and_imm(0x03); // Reset (bit 0) & Select (bit 1) are active-low -> bits 5..6
    a.asl_a();
    a.asl_a();
    a.asl_a();
    a.asl_a();
    a.asl_a();
    a.sta_zp(ZP_CUR_INPUTS);
    a.txa();
    a.ora_zp(ZP_CUR_INPUTS);
    // Left Difficulty A is SWCHB bit 6 (active-high) -> bit 7 of low byte!
    a.ldy_zp(ZP_EXTRA + 1);
    a.pha();
    a.tya();
    a.and_imm(0x40);
    a.asl_a();
    a.sta_zp(ZP_CUR_INPUTS);
    a.pla();
    a.ora_zp(ZP_CUR_INPUTS);
    a.sta_zp(ZP_CUR_INPUTS);

    // High byte of ZP_CUR_INPUTS: Right Difficulty A (SWCHB bit 7 -> bit 0), P2 dirs (bits 1..4), P2 fire (bit 5)
    a.lda_zp(ZP_EXTRA + 1);
    a.asl_a();
    a.lda_imm(0);
    a.rol_a(); // bit 0 = Right Difficulty A
    a.tax();
    a.lda_zp(ZP_EXTRA);
    a.and_imm(0x0F);
    a.asl_a(); // bits 1..4 = P2 Up/Down/Left/Right
    a.sta_zp(ZP_CUR_INPUTS + 1);
    a.txa();
    a.ora_zp(ZP_CUR_INPUTS + 1);
    a.tax();
    a.lda_zp(INPT5);
    a.bmi("no_p2_fire");
    a.txa();
    a.ora_imm(0x20);
    a.tax();
    a.label("no_p2_fire")?;
    a.stx_zp(ZP_CUR_INPUTS + 1);

    a.lda_zp(ZP_CUR_INPUTS);
    a.ora_zp(ZP_LAT_INPUTS);
    a.sta_zp(ZP_LAT_INPUTS);
    a.lda_zp(ZP_CUR_INPUTS + 1);
    a.ora_zp(ZP_LAT_INPUTS + 1);
    a.sta_zp(ZP_LAT_INPUTS + 1);

    // If Wasm published a new TiaFrame, flip/copy front buffer and position all 5 TIA sprites!
    a.lda_zp(ZP_HAS_NEW_TIA);
    a.bne("has_new_tia");
    a.jmp_label("tv_restore_and_rts");
    a.label("has_new_tia")?;
    a.lda_imm(0);
    a.sta_zp(ZP_HAS_NEW_TIA);

    // Check 1024-byte alignment: ZP_NEW_TIA_LO == 0 && (ZP_NEW_TIA_HI & 3) == 0
    a.lda_zp(ZP_NEW_TIA_LO);
    a.bne("copy_unaligned_tia");
    a.lda_zp(ZP_NEW_TIA_HI);
    a.and_imm(0x03);
    a.bne("copy_unaligned_tia");
    // 16-bit bank = 16 + ((ZP_NEW_TIA_B2 : ZP_NEW_TIA_HI) >> 2)
    a.lda_zp(ZP_NEW_TIA_B2);
    a.lsr_a();
    a.sta_zp(ZP_FRONT_RAM_HI);
    a.lda_zp(ZP_NEW_TIA_HI);
    a.ror_a();
    a.lsr_zp(ZP_FRONT_RAM_HI);
    a.ror_a();
    a.clc();
    a.adc_imm(RAM_BANK_LINEAR_MEM);
    a.sta_zp(ZP_FRONT_RAM_LO);
    a.lda_zp(ZP_FRONT_RAM_HI);
    a.adc_imm(0);
    a.sta_zp(ZP_FRONT_RAM_HI);
    a.jmp_label("apply_tia_regs");

    a.label("copy_unaligned_tia")?;
    a.lda_imm(RAM_BANK_TIA_FALLBACK);
    a.sta_zp(ZP_FRONT_RAM_LO);
    a.lda_imm(0);
    a.sta_zp(ZP_FRONT_RAM_HI);

    a.label("apply_tia_regs")?;
    a.lda_zp(ZP_FRONT_RAM_HI);
    a.sta_zp(CART_RAM_HI_SEL);
    a.lda_zp(ZP_FRONT_RAM_LO);
    a.sta_zp(CART_RAM_SEL);
    a.lda_abs(0x10F0);
    a.sta_zp(COLUBK);
    a.lda_abs(0x10F1);
    a.sta_zp(COLUPF);
    a.lda_abs(0x10F2);
    a.sta_zp(COLUP0);
    a.lda_abs(0x10F3);
    a.sta_zp(COLUP1);
    a.lda_abs(0x10F4);
    a.sta_zp(CTRLPF);
    a.lda_abs(0x10F5);
    a.sta_zp(NUSIZ0);
    a.lda_abs(0x10F6);
    a.sta_zp(NUSIZ1);
    a.lda_abs(0x10FC);
    a.sta_zp(AUDC0);
    a.lda_abs(0x10FD);
    a.sta_zp(AUDF0);
    a.lda_abs(0x10FE);
    a.sta_zp(AUDV0);
    a.lda_abs(0x10FF);
    a.sta_zp(AUDC1);
    a.lda_abs(0x1330);
    a.sta_zp(AUDF1);
    a.lda_abs(0x1331);
    a.sta_zp(AUDV1);
    a.lda_abs(0x1332);
    a.sta_zp(REFP0);
    a.lda_abs(0x1333);
    a.sta_zp(REFP1);

    // Position P0, P1, M0, M1, BL (5 scanlines) + HMOVE (1 scanline)
    a.ldx_imm(0);
    a.label("pos_all_loop")?;
    a.lda_absx(0x10F7);
    a.cpx_imm(2);
    a.bcc("pos_call");
    // Missiles & Ball have +4 clock TIA latch delay vs +5 for Players: add +1 before DivideLoop
    a.cmp_imm(159);
    a.bcs("pos_call");
    a.clc();
    a.adc_imm(1);
    a.label("pos_call")?;
    a.jsr_label("pos_object");
    a.inx();
    a.cpx_imm(5);
    a.bcc("pos_all_loop");

    a.sta_zp(WSYNC);
    a.sta_zp(HMOVE);
    a.ldx_imm(5);
    a.label("hmove_wait")?;
    a.dex();
    a.bne("hmove_wait");
    a.sta_zp(HMCLR);

    a.label("tv_restore_and_rts")?;
    a.lda_imm(0);
    a.sta_zp(CART_RAM_HI_SEL);
    a.pla();
    a.sta_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(CART_ROM_SEL);
    a.pla();
    a.sta_zp(ZP_EXTRA + 1);
    a.pla();
    a.sta_zp(ZP_EXTRA);
    a.pla();
    a.tay();
    a.pla();
    a.tax();
    a.pla();
    a.plp();
    a.rts();

    // Exact Battlezone / Stella Divide-by-15 horizontal positioning subroutine
    // Input: A = desired X (0..159), X = object (0..4)
    a.label("pos_object")?;
    a.sec();
    a.sta_zp(WSYNC);
    a.label("pos_div15")?;
    a.sbc_imm(15);
    a.bcs("pos_div15");
    a.eor_imm(0x07);
    a.asl_a();
    a.asl_a();
    a.asl_a();
    a.asl_a();
    a.sta_absx(HMP0_ABS); // 5-cycle absolute indexed write -> STA RESP0,X finishes at cycle 5*q + 23!
    a.sta_zpx(RESP0);
    a.rts();

    // =========================================================================
    // 3. BANK SWITCHING, CALLS, INDIRECT CALLS & RETURNS
    // =========================================================================
    a.label("trap_unreachable")?;
    a.jsr_label("tv_force_slice");
    a.jmp_label("trap_unreachable");

    // Bank-continuation trampoline target: A = next ROM bank -> maps and jumps to $1000
    a.label("switch_bank_1000")?;
    a.sta_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(CART_ROM_SEL);
    a.jmp_abs(0x1000);

    // Cross-bank intra-function branch: `JSR branch_far_inline; .byte bank, lo, hi`
    a.label("branch_far_inline")?;
    a.pla();
    a.clc();
    a.adc_imm(1);
    a.sta_zp(ZP_PTR0);
    a.pla();
    a.adc_imm(0);
    a.sta_zp(ZP_PTR0 + 1);
    a.lda_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(CART_ROM_SEL);
    a.ldy_imm(0);
    a.lda_indy(ZP_PTR0);
    a.pha(); // dst_bank
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.sta_zp(ZP_JMP_VEC);
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.sta_zp(ZP_JMP_VEC + 1);
    a.pla();
    a.sta_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(CART_ROM_SEL);
    a.jmp_ind(u16::from(ZP_JMP_VEC));

    // `wasm_call_indirect`: A = expected_type_lo, X = expected_type_hi; pops table_idx from VStack
    a.label("wasm_call_indirect")?;
    a.sta_zp(ZP_TMP1);
    a.stx_zp(ZP_TMP2);
    // Pull JSR return address off 6507 stack BEFORE calling pop_r0_32!
    a.pla();
    a.clc();
    a.adc_imm(1);
    a.sta_zp(ZP_JMP_VEC);
    a.pla();
    a.adc_imm(0);
    a.sta_zp(ZP_JMP_VEC + 1);

    a.jsr_label("pop_r0_32");
    // Bounds check: R0[2..3] must be 0, and R0[0..1] < entries.table_len
    a.lda_zp(ZP_R0 + 2);
    a.ora_zp(ZP_R0 + 3);
    a.bne("ci_trap");
    a.lda_zp(ZP_R0 + 1);
    a.cmp_imm((entries.table_len >> 8) as u8);
    a.bcc("ci_in_bounds");
    a.bne("ci_trap");
    a.lda_zp(ZP_R0);
    a.cmp_imm((entries.table_len & 0xFF) as u8);
    a.bcs("ci_trap");

    a.label("ci_in_bounds")?;
    // Indirect table lives in ROM_BANK_META at $1400: 4 bytes/entry [type_lo, type_hi, func_lo, func_hi]
    a.lda_zp(ZP_R0);
    a.asl_a();
    a.sta_zp(ZP_PTR0);
    a.lda_zp(ZP_R0 + 1);
    a.rol_a();
    a.sta_zp(ZP_PTR0 + 1);
    a.asl_zp(ZP_PTR0);
    a.rol_zp(ZP_PTR0 + 1);
    a.lda_zp(ZP_PTR0 + 1);
    a.clc();
    a.adc_imm(0x14);
    a.sta_zp(ZP_PTR0 + 1);

    a.lda_imm(ROM_BANK_META);
    a.sta_zp(CART_ROM_SEL);
    a.ldy_imm(0);
    a.lda_indy(ZP_PTR0);
    a.cmp_zp(ZP_TMP1);
    a.bne("ci_trap");
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.cmp_zp(ZP_TMP2);
    a.bne("ci_trap");
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.sta_zp(ZP_IDX);
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.sta_zp(ZP_IDX + 1);
    a.jmp_label("wasm_call_with_ret_saved");

    a.label("ci_trap")?;
    a.jmp_label("trap_unreachable");

    // `wasm_call_direct`: A = func_idx_lo, X = func_idx_hi
    a.label("wasm_call_direct")?;
    a.sta_zp(ZP_IDX);
    a.stx_zp(ZP_IDX + 1);
    a.pla();
    a.clc();
    a.adc_imm(1);
    a.sta_zp(ZP_JMP_VEC);
    a.pla();
    a.adc_imm(0);
    a.sta_zp(ZP_JMP_VEC + 1);

    a.label("wasm_call_with_ret_saved")?;
    a.jsr_label("tv_yield_check");

    // Read 8-byte function descriptor for ZP_IDX from ROM_BANK_META + (ZP_IDX >> 8):
    // 256 descriptors (2 KB) per meta bank at $1000 (or $1000..$11FF for first 64, etc. — let's use dedicated
    // descriptor banks starting at ROM_BANK_META + 1 so up to 512 functions fit in 2 banks cleanly!)
    // Descriptor = [code_bank, pc_lo, pc_hi, params_u8, locals_lo, locals_hi, ret_arity, 0]
    a.lda_zp(ZP_IDX);
    a.sta_zp(ZP_PTR0);
    a.lda_zp(ZP_IDX + 1);
    a.sta_zp(ZP_PTR0 + 1);
    // Multiply ZP_PTR0 by 8; high bits >> 3 select bank offset from (ROM_BANK_META + 1)
    for _ in 0..3 {
        a.asl_zp(ZP_PTR0);
        a.rol_zp(ZP_PTR0 + 1);
    }
    a.lda_zp(ZP_PTR0 + 1);
    a.lsr_a();
    a.lsr_a();
    a.lsr_a();
    a.clc();
    a.adc_imm(ROM_BANK_META + 1);
    a.sta_zp(CART_ROM_SEL);
    a.lda_zp(ZP_PTR0 + 1);
    a.and_imm(0x07);
    a.ora_imm(0x10);
    a.sta_zp(ZP_PTR0 + 1);

    a.ldy_imm(0);
    a.lda_indy(ZP_PTR0);
    a.pha(); // target code_bank
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.pha(); // target pc_lo
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.pha(); // target pc_hi
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.sta_zp(ZP_TMP1); // num_params (u8)
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.sta_zp(ZP_TMP2); // extra_locals_lo
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.sta_zp(ZP_R3 + 1); // extra_locals_hi
    a.iny();
    a.lda_indy(ZP_PTR0);
    a.sta_zp(ZP_TMP3); // ret_arity (0 or 1)

    // entry_vsp = ZP_VSP - num_params -> store in ZP_R2[0..1]
    a.sec();
    a.lda_zp(ZP_VSP);
    a.sbc_zp(ZP_TMP1);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_VSP + 1);
    a.sbc_imm(0);
    a.sta_zp(ZP_R2 + 1);

    // Push 8-byte Call Return Frame at CallStack[ZP_CSP++]
    // [CUR_ROM_BANK, ret_lo, ret_hi, FBP_lo, FBP_hi, entry_vsp_lo, entry_vsp_hi, ret_arity]
    a.lda_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(ZP_R0);
    a.lda_zp(ZP_JMP_VEC);
    a.sta_zp(ZP_R0 + 1);
    a.lda_zp(ZP_JMP_VEC + 1);
    a.sta_zp(ZP_R0 + 2);
    a.lda_zp(ZP_FBP);
    a.sta_zp(ZP_R0 + 3);
    a.lda_zp(ZP_FBP + 1);
    a.sta_zp(ZP_R0 + 4);
    a.lda_zp(ZP_R2);
    a.sta_zp(ZP_R0 + 5);
    a.lda_zp(ZP_R2 + 1);
    a.sta_zp(ZP_R0 + 6);
    a.lda_zp(ZP_TMP3);
    a.sta_zp(ZP_R0 + 7);
    a.lda_zp(ZP_CSP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_CSP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_CALLSTACK);
    a.jsr_label("write_r0_to_slot8");

    a.inc_zp(ZP_CSP);
    a.bne("csp_inc_ok");
    a.inc_zp(ZP_CSP + 1);
    a.label("csp_inc_ok")?;

    // Set ZP_VSP = entry_vsp (ZP_R2), ZP_FBP = ZP_LSP
    a.lda_zp(ZP_R2);
    a.sta_zp(ZP_VSP);
    a.lda_zp(ZP_R2 + 1);
    a.sta_zp(ZP_VSP + 1);
    a.lda_zp(ZP_LSP);
    a.sta_zp(ZP_FBP);
    a.lda_zp(ZP_LSP + 1);
    a.sta_zp(ZP_FBP + 1);

    // Copy `ZP_TMP1` parameter slots from VStack[R2..] into Locals[LSP..]
    a.label("copy_param_loop")?;
    a.lda_zp(ZP_TMP1);
    a.beq("copy_param_done");
    a.lda_zp(ZP_R2);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_R2 + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_VSTACK);
    a.jsr_label("read_slot8_to_r0");

    a.lda_zp(ZP_LSP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_LSP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_LOCALS);
    a.jsr_label("write_r0_to_slot8");

    a.inc_zp(ZP_R2);
    a.bne("cp_r2_ok");
    a.inc_zp(ZP_R2 + 1);
    a.label("cp_r2_ok")?;
    a.inc_zp(ZP_LSP);
    a.bne("cp_lsp_ok");
    a.inc_zp(ZP_LSP + 1);
    a.label("cp_lsp_ok")?;
    a.dec_zp(ZP_TMP1);
    a.jsr_label("tv_yield_check");
    a.jmp_label("copy_param_loop");
    a.label("copy_param_done")?;

    // Zero `(ZP_R3+1 : ZP_TMP2)` extra local slots at Locals[LSP..]
    a.lda_imm(0);
    a.ldx_imm(7);
    a.label("zl_clr_r0")?;
    a.sta_zpx(ZP_R0);
    a.dex();
    a.bpl("zl_clr_r0");
    a.label("zero_local_loop")?;
    a.lda_zp(ZP_TMP2);
    a.ora_zp(ZP_R3 + 1);
    a.beq("zero_local_done");
    a.lda_zp(ZP_LSP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_LSP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_LOCALS);
    a.jsr_label("write_r0_to_slot8");
    a.inc_zp(ZP_LSP);
    a.bne("zl_lsp_ok");
    a.inc_zp(ZP_LSP + 1);
    a.label("zl_lsp_ok")?;
    a.lda_zp(ZP_TMP2);
    a.bne("zl_dec_lo");
    a.dec_zp(ZP_R3 + 1);
    a.label("zl_dec_lo")?;
    a.dec_zp(ZP_TMP2);
    a.jsr_label("tv_yield_check");
    a.jmp_label("zero_local_loop");
    a.label("zero_local_done")?;

    // Switch to target code_bank and jump to target PC!
    a.pla();
    a.sta_zp(ZP_JMP_VEC + 1);
    a.pla();
    a.sta_zp(ZP_JMP_VEC);
    a.pla();
    a.sta_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(CART_ROM_SEL);
    a.jmp_ind(u16::from(ZP_JMP_VEC));

    // `wasm_ret`: returns from current Wasm function (works from ANY stack depth!)
    a.label("wasm_ret")?;
    a.jsr_label("tv_yield_check");
    // Decrement CSP and read CallStack[CSP] into ZP_R0[0..7]
    a.lda_zp(ZP_CSP);
    a.bne("ret_csp_lo");
    a.dec_zp(ZP_CSP + 1);
    a.label("ret_csp_lo")?;
    a.dec_zp(ZP_CSP);

    a.lda_zp(ZP_CSP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_CSP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_CALLSTACK);
    a.jsr_label("read_slot8_to_r0");

    // Reclaim current function's locals: ZP_LSP = ZP_FBP
    a.lda_zp(ZP_FBP);
    a.sta_zp(ZP_LSP);
    a.lda_zp(ZP_FBP + 1);
    a.sta_zp(ZP_LSP + 1);

    a.lda_zp(ZP_R0);
    a.sta_zp(ZP_TMP0); // ret_bank
    a.lda_zp(ZP_R0 + 1);
    a.sta_zp(ZP_JMP_VEC);
    a.lda_zp(ZP_R0 + 2);
    a.sta_zp(ZP_JMP_VEC + 1);
    a.lda_zp(ZP_R0 + 3);
    a.sta_zp(ZP_FBP);
    a.lda_zp(ZP_R0 + 4);
    a.sta_zp(ZP_FBP + 1);
    a.lda_zp(ZP_R0 + 5);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R0 + 6);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R0 + 7);
    a.sta_zp(ZP_TMP3); // ret_arity (0 or 1)
    a.beq("ret_no_val");
    a.jsr_label("pop_r0_64");
    a.label("ret_no_val")?;

    a.lda_zp(ZP_R2);
    a.sta_zp(ZP_VSP);
    a.lda_zp(ZP_R2 + 1);
    a.sta_zp(ZP_VSP + 1);

    a.lda_zp(ZP_TMP3);
    a.beq("ret_jump");
    a.jsr_label("push_r0_64");
    a.label("ret_jump")?;
    a.lda_zp(ZP_TMP0);
    a.sta_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(CART_ROM_SEL);
    a.jmp_ind(u16::from(ZP_JMP_VEC));

    // =========================================================================
    // 4. STRIPED 128-SLOT 3E RAM ACCESS, VALUE STACK, LOCALS & GLOBALS
    // =========================================================================
    a.label("slot_select_x")?;
    a.sta_zp(ZP_EXTRA);
    a.lda_zp(ZP_IDX);
    a.asl_a();
    a.lda_zp(ZP_IDX + 1);
    a.rol_a();
    a.clc();
    a.adc_zp(ZP_EXTRA);
    a.sta_zp(CART_RAM_SEL);
    a.lda_zp(ZP_IDX);
    a.and_imm(0x7F);
    a.tax();
    a.rts();

    a.label("read_slot8_to_r0")?;
    a.jsr_label("slot_select_x");
    for s in 4..8_u16 {
        a.lda_absx(0x1000 + s * 0x80);
        a.sta_zp(ZP_R0 + (s as u8));
    }
    a.jmp_label("read_slot4_selected_x");

    build_fixed_bank_rest(a)
}

fn build_fixed_bank_rest(mut a: Asm6502) -> Result<(Vec<u8>, FixedExports)> {
    a.label("read_slot4_to_r0")?;
    a.jsr_label("slot_select_x");
    a.label("read_slot4_selected_x")?;
    for s in 0..4_u16 {
        a.lda_absx(0x1000 + s * 0x80);
        a.sta_zp(ZP_R0 + (s as u8));
    }
    a.label("restore_rom_and_yield")?;
    a.lda_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(CART_ROM_SEL);
    a.jmp_label("tv_yield_check");

    a.label("write_r0_to_slot8")?;
    a.jsr_label("slot_select_x");
    for s in 4..8_u16 {
        a.lda_zp(ZP_R0 + (s as u8));
        a.sta_absx(0x1400 + s * 0x80);
    }
    a.jmp_label("write_slot4_selected_x");

    a.label("write_r0_to_slot4")?;
    a.jsr_label("slot_select_x");
    a.label("write_slot4_selected_x")?;
    for s in 0..4_u16 {
        a.lda_zp(ZP_R0 + (s as u8));
        a.sta_absx(0x1400 + s * 0x80);
    }
    a.jmp_label("restore_rom_and_yield");

    // Push / Pop helpers
    a.label("push_zero")?;
    a.lda_imm(0);
    a.label("push_u8")?;
    a.sta_zp(ZP_R0);
    a.lda_imm(0);
    a.ldx_imm(7);
    a.label("pu8_clr")?;
    a.sta_zpx(ZP_R0);
    a.dex();
    a.bne("pu8_clr");
    a.jmp_label("push_r0_64");

    a.label("push_r0_32")?;
    a.lda_zp(ZP_VSP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_VSP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.inc_zp(ZP_VSP);
    a.bne("pr32_ok");
    a.inc_zp(ZP_VSP + 1);
    a.label("pr32_ok")?;
    a.lda_imm(RAM_BANK_VSTACK);
    a.jmp_label("write_r0_to_slot4");

    a.label("push_r0_64")?;
    a.lda_zp(ZP_VSP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_VSP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.inc_zp(ZP_VSP);
    a.bne("pr64_ok");
    a.inc_zp(ZP_VSP + 1);
    a.label("pr64_ok")?;
    a.lda_imm(RAM_BANK_VSTACK);
    a.jmp_label("write_r0_to_slot8");

    a.label("op_drop")?;
    a.lda_zp(ZP_VSP);
    a.bne("drop_lo");
    a.dec_zp(ZP_VSP + 1);
    a.label("drop_lo")?;
    a.dec_zp(ZP_VSP);
    a.rts();

    // Unwinds `A` slots when branch arity == 0 (`ZP_VSP -= A`)
    a.label("unwind_keep0")?;
    a.sta_zp(ZP_EXTRA);
    a.sec();
    a.lda_zp(ZP_VSP);
    a.sbc_zp(ZP_EXTRA);
    a.sta_zp(ZP_VSP);
    a.lda_zp(ZP_VSP + 1);
    a.sbc_imm(0);
    a.sta_zp(ZP_VSP + 1);
    a.rts();

    // Unwinds `A` slots underneath top 1 value (`pop R0_64; ZP_VSP -= A; push R0_64`)
    a.label("unwind_keep1")?;
    a.pha();
    a.jsr_label("pop_r0_64");
    a.pla();
    a.jsr_label("unwind_keep0");
    a.jmp_label("push_r0_64");

    a.label("pop_r0_32")?;
    a.jsr_label("op_drop");
    a.lda_zp(ZP_VSP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_VSP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_VSTACK);
    a.jmp_label("read_slot4_to_r0");

    a.label("pop_r0_64")?;
    a.jsr_label("op_drop");
    a.lda_zp(ZP_VSP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_VSP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_VSTACK);
    a.jmp_label("read_slot8_to_r0");

    // Pops rhs -> R1, lhs -> R0
    a.label("pop_r1_r0_32")?;
    a.jsr_label("pop_r0_32");
    a.ldx_imm(3);
    a.label("pr1r0_32_lp")?;
    a.lda_zpx(ZP_R0);
    a.sta_zpx(ZP_R1);
    a.dex();
    a.bpl("pr1r0_32_lp");
    a.jmp_label("pop_r0_32");

    a.label("pop_r1_r0_64")?;
    a.jsr_label("pop_r0_64");
    a.ldx_imm(7);
    a.label("pr1r0_64_lp")?;
    a.lda_zpx(ZP_R0);
    a.sta_zpx(ZP_R1);
    a.dex();
    a.bpl("pr1r0_64_lp");
    a.jmp_label("pop_r0_64");

    // Direct Fixed-Bank u8 local fast-paths (zero ROM bank switch on 65% of all Wasm ops!)
    a.label("local_idx_u8")?;
    a.clc();
    a.adc_zp(ZP_FBP);
    a.sta_zp(ZP_IDX);
    a.lda_imm(0);
    a.adc_zp(ZP_FBP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_LOCALS);
    a.rts();

    a.label("local_get32_u8")?;
    a.jsr_label("local_idx_u8");
    a.jsr_label("read_slot4_to_r0");
    a.jmp_label("push_r0_32");

    a.label("local_get_u8")?;
    a.jsr_label("local_idx_u8");
    a.jsr_label("read_slot8_to_r0");
    a.jmp_label("push_r0_64");

    a.label("local_set32_u8")?;
    a.pha();
    a.jsr_label("pop_r0_32");
    a.pla();
    a.jsr_label("local_idx_u8");
    a.jmp_label("write_r0_to_slot4");

    a.label("local_set_u8")?;
    a.pha();
    a.jsr_label("pop_r0_64");
    a.pla();
    a.jsr_label("local_idx_u8");
    a.jmp_label("write_r0_to_slot8");

    a.label("local_tee_u8")?;
    a.sta_zp(ZP_IDX);
    a.lda_imm(0);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(VM_LOCAL_TEE);
    a.jmp_label("call_vm_op");

    // =========================================================================
    // 5. LINEAR MEMORY BYTE PRIMITIVES (UP TO 8 WASM PAGES = 512 KiB IN 3E RAM)
    // =========================================================================
    a.label("select_linear_r2")?;
    a.lda_zp(ZP_R2 + 2);
    a.lsr_a();
    a.sta_zp(ZP_EXTRA + 1);
    a.lda_zp(ZP_R2 + 1);
    a.ror_a();
    a.lsr_zp(ZP_EXTRA + 1);
    a.ror_a();
    a.clc();
    a.adc_imm(RAM_BANK_LINEAR_MEM);
    a.tay();
    a.lda_zp(ZP_EXTRA + 1);
    a.adc_imm(0);
    a.sta_zp(CART_RAM_HI_SEL);
    a.sty_zp(CART_RAM_SEL);
    a.lda_zp(ZP_R2);
    a.sta_zp(ZP_PTR0);
    a.rts();

    a.label("read_linear_byte_r2")?;
    a.jsr_label("tv_yield_check");
    a.jsr_label("select_linear_r2");
    a.lda_zp(ZP_R2 + 1);
    a.and_imm(0x03);
    a.ora_imm(0x10);
    a.sta_zp(ZP_PTR0 + 1);
    a.ldy_imm(0);
    a.lda_indy(ZP_PTR0);
    a.jmp_label("restore_linear_rts");

    a.label("write_linear_byte_r2")?;
    a.jsr_label("tv_yield_check");
    a.pha();
    a.jsr_label("select_linear_r2");
    a.lda_zp(ZP_R2 + 1);
    a.and_imm(0x03);
    a.ora_imm(0x14);
    a.sta_zp(ZP_PTR0 + 1);
    a.pla();
    a.ldy_imm(0);
    a.sta_indy(ZP_PTR0);
    a.jmp_label("restore_linear_rts");

    a.label("read_linear_4_r0")?;
    a.jsr_label("tv_yield_check");
    a.jsr_label("select_linear_r2");
    a.lda_zp(ZP_R2 + 1);
    a.and_imm(0x03);
    a.ora_imm(0x10);
    a.sta_zp(ZP_PTR0 + 1);
    a.ldy_imm(3);
    a.label("rl4_lp")?;
    a.lda_indy(ZP_PTR0);
    a.emit(&[0x99, ZP_R0, 0x00]); // STA $0080,Y
    a.dey();
    a.bpl("rl4_lp");
    a.jmp_label("restore_linear_rts");

    a.label("write_linear_4_r1")?;
    a.jsr_label("tv_yield_check");
    a.jsr_label("select_linear_r2");
    a.lda_zp(ZP_R2 + 1);
    a.and_imm(0x03);
    a.ora_imm(0x14);
    a.sta_zp(ZP_PTR0 + 1);
    a.ldy_imm(3);
    a.label("wl4_lp")?;
    a.lda_absy(u16::from(ZP_R1));
    a.sta_indy(ZP_PTR0);
    a.dey();
    a.bpl("wl4_lp");
    a.jmp_label("restore_linear_rts");

    a.label("write_linear_16_r2")?;
    a.jsr_label("tv_yield_check");
    a.pha();
    a.jsr_label("select_linear_r2");
    a.lda_zp(ZP_R2 + 1);
    a.and_imm(0x03);
    a.ora_imm(0x14);
    a.sta_zp(ZP_PTR0 + 1);
    a.pla();
    a.ldy_imm(15);
    a.label("wl16_lp")?;
    a.sta_indy(ZP_PTR0);
    a.dey();
    a.bpl("wl16_lp");

    a.label("restore_linear_rts")?;
    a.ldx_imm(0);
    a.stx_zp(CART_RAM_HI_SEL);
    a.ldx_zp(ZP_CUR_ROM_BANK);
    a.stx_zp(CART_ROM_SEL);
    a.rts();

    a.label("write_fallback_tia_r3")?;
    a.pha();
    a.lda_imm(RAM_BANK_TIA_FALLBACK);
    a.sta_zp(CART_RAM_SEL);
    a.lda_zp(ZP_R3);
    a.sta_zp(ZP_PTR0);
    a.lda_zp(ZP_R3 + 1);
    a.ora_imm(0x14);
    a.sta_zp(ZP_PTR0 + 1);
    a.pla();
    a.ldy_imm(0);
    a.sta_indy(ZP_PTR0);
    a.ldx_zp(ZP_CUR_ROM_BANK);
    a.stx_zp(CART_ROM_SEL);
    a.rts();

    // Gateways into ROM Bank 0, ROM Bank 1, and ROM Bank 2 (VM)
    a.label("call_bank0_op")?;
    a.ldx_imm(ROM_BANK_MATH32);
    a.jmp_label("call_math_bank");

    a.label("call_bank1_op")?;
    a.ldx_imm(ROM_BANK_MATH64);
    a.jmp_label("call_math_bank");

    a.label("call_vm_op")?;
    a.ldx_imm(ROM_BANK_VM);

    a.label("call_math_bank")?;
    a.jsr_label("tv_yield_check");
    a.sta_zp(ZP_TMP0);
    a.lda_zp(ZP_CUR_ROM_BANK);
    a.pha();
    a.stx_zp(ZP_CUR_ROM_BANK);
    a.stx_zp(CART_ROM_SEL);
    a.lda_zp(ZP_TMP0);
    a.jsr_abs(0x1000);
    a.pla();
    a.sta_zp(ZP_CUR_ROM_BANK);
    a.sta_zp(CART_ROM_SEL);
    a.jmp_label("tv_yield_check");

    let (mut bytes, labels) = a.finish(2042)?;
    let reset = labels["reset_entry"];
    let trap = labels["trap_unreachable"];
    bytes.resize(2048, 0xEA);
    bytes[0x07FA..0x07FC].copy_from_slice(&trap.to_le_bytes());
    bytes[0x07FC..0x07FE].copy_from_slice(&reset.to_le_bytes());
    bytes[0x07FE..0x0800].copy_from_slice(&trap.to_le_bytes());

    let exports = FixedExports {
        tv_yield_check: labels["tv_yield_check"],
        switch_bank_1000: labels["switch_bank_1000"],
        branch_far_inline: labels["branch_far_inline"],
        wasm_call_direct: labels["wasm_call_direct"],
        wasm_call_indirect: labels["wasm_call_indirect"],
        wasm_ret: labels["wasm_ret"],
        trap_unreachable: labels["trap_unreachable"],
        push_zero: labels["push_zero"],
        push_u8: labels["push_u8"],
        push_r0_32: labels["push_r0_32"],
        push_r0_64: labels["push_r0_64"],
        pop_r0_32: labels["pop_r0_32"],
        pop_r0_64: labels["pop_r0_64"],
        pop_r1_r0_32: labels["pop_r1_r0_32"],
        pop_r1_r0_64: labels["pop_r1_r0_64"],
        op_drop: labels["op_drop"],
        unwind_keep0: labels["unwind_keep0"],
        unwind_keep1: labels["unwind_keep1"],
        read_slot8_to_r0: labels["read_slot8_to_r0"],
        write_r0_to_slot8: labels["write_r0_to_slot8"],
        call_bank0_op: labels["call_bank0_op"],
        call_bank1_op: labels["call_bank1_op"],
        call_vm_op: labels["call_vm_op"],
        local_get_u8: labels["local_get_u8"],
        local_get32_u8: labels["local_get32_u8"],
        local_set_u8: labels["local_set_u8"],
        local_set32_u8: labels["local_set32_u8"],
        local_tee_u8: labels["local_tee_u8"],
        read_linear_byte_r2: labels["read_linear_byte_r2"],
        write_linear_byte_r2: labels["write_linear_byte_r2"],
        read_linear_4_r0: labels["read_linear_4_r0"],
        write_linear_4_r1: labels["write_linear_4_r1"],
        write_linear_16_r2: labels["write_linear_16_r2"],
        write_fallback_tia_r3: labels["write_fallback_tia_r3"],
    };
    Ok((bytes, exports))
}

/// Builds ROM Bank 0 (`$1000..$17FF`, 2048 bytes): full 32-bit Wasm integer math, bitops & comparisons.
pub fn build_math32_bank(fx: &FixedExports) -> Result<Vec<u8>> {
    let mut a = Asm6502::new(0x1000);

    // Entry at $1000: A = B0_* op index (0..=22)
    a.asl_a();
    a.tax();
    a.lda_absx_label("b0_table");
    a.sta_zp(ZP_JMP_VEC);
    a.inx();
    a.lda_absx_label("b0_table");
    a.sta_zp(ZP_JMP_VEC + 1);
    a.jmp_ind(u16::from(ZP_JMP_VEC));

    let names = [
        "b0_mul",
        "b0_div_u",
        "b0_div_s",
        "b0_rem_u",
        "b0_rem_s",
        "b0_shl",
        "b0_shr_u",
        "b0_shr_s",
        "b0_rotl",
        "b0_rotr",
        "b0_clz",
        "b0_ctz",
        "b0_popcnt",
        "b0_lt_u",
        "b0_lt_s",
        "b0_gt_u",
        "b0_gt_s",
        "b0_le_u",
        "b0_le_s",
        "b0_ge_u",
        "b0_ge_s",
        "b0_ext8_s",
        "b0_ext16_s",
    ];
    // Reserve jump table placeholder and fill via fixups after finish? Better: emit 2-byte lo/hi table via helper!
    // Since `Asm6502` supports `Abs16` inside instructions, let's emit a small trampoline table of 3-byte `JMP label`s,
    // OR let `A * 3` jump into `JMP label`? WAIT: `23 * 3 = 69 < 256`! Even simpler: store lo/hi table via `emit_word_label`!
    // Wait: let's just dispatch via `JMP` chain or 2-table lo/hi? No, adding `emit_word_label` below is 4 lines — or a 23-entry `CMP #i; BNE +3; JMP label` takes `23 * 7 = 161` bytes and needs NO table!
    // Even better: let's rewrite the top of `build_math32_bank` with `CMP #i; BNE skip; JMP target`! 161 bytes out of 2048 bytes, zero indirect table tricks!
    let _ = a;
    let mut a = Asm6502::new(0x1000);
    for (idx, name) in names.iter().enumerate() {
        let skip = format!("b0_skip_{idx}");
        a.cmp_imm(idx as u8);
        a.bne(&skip);
        a.jmp_label(name);
        a.label(&skip)?;
    }
    a.jmp_abs(fx.trap_unreachable);

    // --- 32-bit Multiply: R0 * R1 -> R2 (low 32 bits) ---
    a.label("b0_mul")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.lda_imm(0);
    for i in 0..4 {
        a.sta_zp(ZP_R2 + i);
    }
    a.ldx_imm(32);
    a.label("mul32_loop")?;
    a.lsr_zp(ZP_R1 + 3);
    a.ror_zp(ZP_R1 + 2);
    a.ror_zp(ZP_R1 + 1);
    a.ror_zp(ZP_R1);
    a.bcc("mul32_no_add");
    a.clc();
    for i in 0..4 {
        a.lda_zp(ZP_R2 + i);
        a.adc_zp(ZP_R0 + i);
        a.sta_zp(ZP_R2 + i);
    }
    a.label("mul32_no_add")?;
    a.asl_zp(ZP_R0);
    a.rol_zp(ZP_R0 + 1);
    a.rol_zp(ZP_R0 + 2);
    a.rol_zp(ZP_R0 + 3);
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("mul32_loop");
    for i in 0..4 {
        a.lda_zp(ZP_R2 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_32);

    // --- Shared 32-bit Unsigned Div/Rem core: R0 / R1 -> quotient in R0, remainder in R3 ---
    a.label("udivrem32")?;
    a.lda_zp(ZP_R1);
    a.ora_zp(ZP_R1 + 1);
    a.ora_zp(ZP_R1 + 2);
    a.ora_zp(ZP_R1 + 3);
    a.bne("udiv32_nz");
    a.jmp_abs(fx.trap_unreachable);
    a.label("udiv32_nz")?;
    a.lda_imm(0);
    for i in 0..4 {
        a.sta_zp(ZP_R3 + i);
    }
    a.ldx_imm(32);
    a.label("udiv32_loop")?;
    a.asl_zp(ZP_R0);
    a.rol_zp(ZP_R0 + 1);
    a.rol_zp(ZP_R0 + 2);
    a.rol_zp(ZP_R0 + 3);
    a.rol_zp(ZP_R3);
    a.rol_zp(ZP_R3 + 1);
    a.rol_zp(ZP_R3 + 2);
    a.rol_zp(ZP_R3 + 3);
    // Compare R3 >= R1
    a.sec();
    for i in 0..4 {
        a.lda_zp(ZP_R3 + i);
        a.sbc_zp(ZP_R1 + i);
        a.sta_zp(ZP_R2 + i);
    }
    a.bcc("udiv32_next");
    for i in 0..4 {
        a.lda_zp(ZP_R2 + i);
        a.sta_zp(ZP_R3 + i);
    }
    a.inc_zp(ZP_R0);
    a.label("udiv32_next")?;
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("udiv32_loop");
    a.rts();

    // Negate 32-bit at ZP_R0 (`neg_r0_32`) or ZP_R1 (`neg_r1_32`)
    a.label("neg_r0_32")?;
    a.sec();
    for i in 0..4 {
        a.lda_imm(0);
        a.sbc_zp(ZP_R0 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.rts();

    a.label("neg_r1_32")?;
    a.sec();
    for i in 0..4 {
        a.lda_imm(0);
        a.sbc_zp(ZP_R1 + i);
        a.sta_zp(ZP_R1 + i);
    }
    a.rts();

    a.label("b0_div_u")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.jsr_label("udivrem32");
    a.jmp_abs(fx.push_r0_32);

    a.label("b0_rem_u")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.jsr_label("udivrem32");
    for i in 0..4 {
        a.lda_zp(ZP_R3 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_32);

    a.label("b0_div_s")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    // Check INT32_MIN / -1 overflow trap
    a.lda_zp(ZP_R0 + 3);
    a.cmp_imm(0x80);
    a.bne("divs32_ok");
    a.lda_zp(ZP_R0);
    a.ora_zp(ZP_R0 + 1);
    a.ora_zp(ZP_R0 + 2);
    a.bne("divs32_ok");
    a.lda_zp(ZP_R1);
    a.and_zp(ZP_R1 + 1);
    a.and_zp(ZP_R1 + 2);
    a.and_zp(ZP_R1 + 3);
    a.cmp_imm(0xFF);
    a.bne("divs32_ok");
    a.jmp_abs(fx.trap_unreachable);
    a.label("divs32_ok")?;
    a.lda_zp(ZP_R0 + 3);
    a.eor_zp(ZP_R1 + 3);
    a.sta_zp(ZP_TMP1); // quotient sign in bit 7
    a.lda_zp(ZP_R0 + 3);
    a.bpl("divs32_p0");
    a.jsr_label("neg_r0_32");
    a.label("divs32_p0")?;
    a.lda_zp(ZP_R1 + 3);
    a.bpl("divs32_p1");
    a.jsr_label("neg_r1_32");
    a.label("divs32_p1")?;
    a.jsr_label("udivrem32");
    a.lda_zp(ZP_TMP1);
    a.bpl("divs32_done");
    a.jsr_label("neg_r0_32");
    a.label("divs32_done")?;
    a.jmp_abs(fx.push_r0_32);

    a.label("b0_rem_s")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.lda_zp(ZP_R0 + 3);
    a.sta_zp(ZP_TMP1); // remainder takes dividend sign!
    a.bpl("rems32_p0");
    a.jsr_label("neg_r0_32");
    a.label("rems32_p0")?;
    a.lda_zp(ZP_R1 + 3);
    a.bpl("rems32_p1");
    a.jsr_label("neg_r1_32");
    a.label("rems32_p1")?;
    a.jsr_label("udivrem32");
    for i in 0..4 {
        a.lda_zp(ZP_R3 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.lda_zp(ZP_TMP1);
    a.bpl("rems32_done");
    a.jsr_label("neg_r0_32");
    a.label("rems32_done")?;
    a.jmp_abs(fx.push_r0_32);

    // --- 32-bit Shifts & Rotates ---
    a.label("b0_shl")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.lda_zp(ZP_R1);
    a.and_imm(31);
    a.beq("sh32_done");
    a.tax();
    a.label("shl32_lp")?;
    a.asl_zp(ZP_R0);
    a.rol_zp(ZP_R0 + 1);
    a.rol_zp(ZP_R0 + 2);
    a.rol_zp(ZP_R0 + 3);
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("shl32_lp");
    a.label("sh32_done")?;
    a.jmp_abs(fx.push_r0_32);

    a.label("b0_shr_u")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.lda_zp(ZP_R1);
    a.and_imm(31);
    a.beq("sh32_done");
    a.tax();
    a.label("shru32_lp")?;
    a.lsr_zp(ZP_R0 + 3);
    a.ror_zp(ZP_R0 + 2);
    a.ror_zp(ZP_R0 + 1);
    a.ror_zp(ZP_R0);
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("shru32_lp");
    a.jmp_abs(fx.push_r0_32);

    a.label("b0_shr_s")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.lda_zp(ZP_R1);
    a.and_imm(31);
    a.beq("sh32_done");
    a.tax();
    a.label("shrs32_lp")?;
    a.lda_zp(ZP_R0 + 3);
    a.asl_a(); // sign bit -> Carry
    a.ror_zp(ZP_R0 + 3);
    a.ror_zp(ZP_R0 + 2);
    a.ror_zp(ZP_R0 + 1);
    a.ror_zp(ZP_R0);
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("shrs32_lp");
    a.jmp_abs(fx.push_r0_32);

    a.label("b0_rotl")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.lda_zp(ZP_R1);
    a.and_imm(31);
    a.beq("sh32_done");
    a.tax();
    a.label("rotl32_lp")?;
    a.lda_zp(ZP_R0 + 3);
    a.asl_a();
    a.rol_zp(ZP_R0);
    a.rol_zp(ZP_R0 + 1);
    a.rol_zp(ZP_R0 + 2);
    a.rol_zp(ZP_R0 + 3);
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("rotl32_lp");
    a.jmp_abs(fx.push_r0_32);

    a.label("b0_rotr")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.lda_zp(ZP_R1);
    a.and_imm(31);
    a.beq("sh32_done");
    a.tax();
    a.label("rotr32_lp")?;
    a.lda_zp(ZP_R0);
    a.lsr_a();
    a.ror_zp(ZP_R0 + 3);
    a.ror_zp(ZP_R0 + 2);
    a.ror_zp(ZP_R0 + 1);
    a.ror_zp(ZP_R0);
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("rotr32_lp");
    a.jmp_abs(fx.push_r0_32);

    // --- Bit counts: clz, ctz, popcnt ---
    a.label("b0_clz")?;
    a.jsr_abs(fx.pop_r0_32);
    a.ldy_imm(0);
    a.ldx_imm(32);
    a.label("clz32_lp")?;
    a.asl_zp(ZP_R0);
    a.rol_zp(ZP_R0 + 1);
    a.rol_zp(ZP_R0 + 2);
    a.rol_zp(ZP_R0 + 3);
    a.bcs("bitcnt32_done");
    a.iny();
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("clz32_lp");
    a.label("bitcnt32_done")?;
    a.tya();
    a.jmp_abs(fx.push_u8);

    a.label("b0_ctz")?;
    a.jsr_abs(fx.pop_r0_32);
    a.ldy_imm(0);
    a.ldx_imm(32);
    a.label("ctz32_lp")?;
    a.lsr_zp(ZP_R0 + 3);
    a.ror_zp(ZP_R0 + 2);
    a.ror_zp(ZP_R0 + 1);
    a.ror_zp(ZP_R0);
    a.bcs("bitcnt32_done");
    a.iny();
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("ctz32_lp");
    a.tya();
    a.jmp_abs(fx.push_u8);

    a.label("b0_popcnt")?;
    a.jsr_abs(fx.pop_r0_32);
    a.ldy_imm(0);
    a.ldx_imm(32);
    a.label("pop32_lp")?;
    a.lsr_zp(ZP_R0 + 3);
    a.ror_zp(ZP_R0 + 2);
    a.ror_zp(ZP_R0 + 1);
    a.ror_zp(ZP_R0);
    a.bcc("pop32_next");
    a.iny();
    a.label("pop32_next")?;
    a.jsr_abs(fx.tv_yield_check);
    a.dex();
    a.bne("pop32_lp");
    a.tya();
    a.jmp_abs(fx.push_u8);

    // --- 32-bit Relational Comparisons ---
    // Helper `ucmp32`: returns A = 0 if R0 == R1, A = 1 if R0 < R1 (unsigned), A = 2 if R0 > R1 (unsigned)
    a.label("ucmp32")?;
    for i in (0..4).rev() {
        let eq = format!("uc32_eq_{i}");
        a.lda_zp(ZP_R0 + i);
        a.cmp_zp(ZP_R1 + i);
        a.beq(&eq);
        a.bcc("uc32_lt");
        a.lda_imm(2);
        a.rts();
        a.label(&eq)?;
    }
    a.lda_imm(0);
    a.rts();
    a.label("uc32_lt")?;
    a.lda_imm(1);
    a.rts();

    // Helper `scmp32`: flips sign bits (`^ 0x80`) on high byte then runs `ucmp32`!
    a.label("scmp32")?;
    a.lda_zp(ZP_R0 + 3);
    a.eor_imm(0x80);
    a.sta_zp(ZP_R0 + 3);
    a.lda_zp(ZP_R1 + 3);
    a.eor_imm(0x80);
    a.sta_zp(ZP_R1 + 3);
    a.jmp_label("ucmp32");

    for (lbl, signed, accept_mask) in [
        ("b0_lt_u", false, 0b010_u8),
        ("b0_lt_s", true, 0b010),
        ("b0_gt_u", false, 0b100),
        ("b0_gt_s", true, 0b100),
        ("b0_le_u", false, 0b011),
        ("b0_le_s", true, 0b011),
        ("b0_ge_u", false, 0b101),
        ("b0_ge_s", true, 0b101),
    ] {
        let yes = format!("{lbl}_yes");
        a.label(lbl)?;
        a.jsr_abs(fx.pop_r1_r0_32);
        if signed {
            a.jsr_label("scmp32");
        } else {
            a.jsr_label("ucmp32");
        }
        // Map A in {0, 1, 2} to bitmask {1, 2, 4}
        a.tax();
        a.lda_imm(1);
        a.cpx_imm(0);
        let sh_done = format!("{lbl}_shd");
        a.beq(&sh_done);
        let sh_lp = format!("{lbl}_shl");
        a.label(&sh_lp)?;
        a.asl_a();
        a.dex();
        a.bne(&sh_lp);
        a.label(&sh_done)?;
        a.and_imm(accept_mask);
        a.bne(&yes);
        a.lda_imm(0);
        a.jmp_abs(fx.push_u8);
        a.label(&yes)?;
        a.lda_imm(1);
        a.jmp_abs(fx.push_u8);
    }

    // --- Sign-ext 8 / 16 -> 32 ---
    a.label("b0_ext8_s")?;
    a.jsr_abs(fx.pop_r0_32);
    a.ldx_imm(0);
    a.lda_zp(ZP_R0);
    a.bpl("ext8_pos");
    a.ldx_imm(0xFF);
    a.label("ext8_pos")?;
    a.stx_zp(ZP_R0 + 1);
    a.stx_zp(ZP_R0 + 2);
    a.stx_zp(ZP_R0 + 3);
    a.jmp_abs(fx.push_r0_32);

    a.label("b0_ext16_s")?;
    a.jsr_abs(fx.pop_r0_32);
    a.ldx_imm(0);
    a.lda_zp(ZP_R0 + 1);
    a.bpl("ext16_pos");
    a.ldx_imm(0xFF);
    a.label("ext16_pos")?;
    a.stx_zp(ZP_R0 + 2);
    a.stx_zp(ZP_R0 + 3);
    a.jmp_abs(fx.push_r0_32);

    let (mut bytes, _): (Vec<u8>, BTreeMap<String, u16>) = a.finish(2048)?;
    bytes.resize(2048, 0xEA);
    Ok(bytes)
}

/// Builds ROM Bank 1 (`$1000..$17FF`, 2048 bytes): full 64-bit Wasm integer ops, conversions & bulk memory.
pub fn build_math64_bank(fx: &FixedExports) -> Result<Vec<u8>> {
    let mut a = Asm6502::new(0x1000);
    let names = [
        "b1_add64",
        "b1_sub64",
        "b1_and64",
        "b1_or64",
        "b1_xor64",
        "b1_mul64",
        "b1_div_u64",
        "b1_div_s64",
        "b1_rem_u64",
        "b1_rem_s64",
        "b1_shl64",
        "b1_shr_u64",
        "b1_shr_s64",
        "b1_rotl64",
        "b1_rotr64",
        "b1_clz64",
        "b1_ctz64",
        "b1_popcnt64",
        "b1_eqz64",
        "b1_eq64",
        "b1_ne64",
        "b1_lt_u64",
        "b1_lt_s64",
        "b1_gt_u64",
        "b1_gt_s64",
        "b1_le_u64",
        "b1_le_s64",
        "b1_ge_u64",
        "b1_ge_s64",
        "b1_ext8_s64",
        "b1_ext16_s64",
        "b1_ext32_s64",
        "b1_ext_i32_u",
        "b1_ext_i32_s",
        "b1_wrap_i64",
        "b1_mem_copy",
        "b1_mem_fill",
        "b1_mem_size",
        "b1_mem_grow",
    ];
    for (idx, name) in names.iter().enumerate() {
        let skip = format!("b1_skip_{idx}");
        a.cmp_imm(idx as u8);
        a.bne(&skip);
        a.jmp_label(name);
        a.label(&skip)?;
    }
    a.jmp_abs(fx.trap_unreachable);

    // Compact indexed loops (`X = 0..7`, `Y = 8..1`) preserve Carry across all 8 bytes!
    a.label("b1_add64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.clc();
    a.ldx_imm(0);
    a.ldy_imm(8);
    a.label("add64_lp")?;
    a.lda_zpx(ZP_R0);
    a.adc_zpx(ZP_R1);
    a.sta_zpx(ZP_R0);
    a.inx();
    a.dey();
    a.bne("add64_lp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_sub64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.sec();
    a.ldx_imm(0);
    a.ldy_imm(8);
    a.label("sub64_lp")?;
    a.lda_zpx(ZP_R0);
    a.sbc_zpx(ZP_R1);
    a.sta_zpx(ZP_R0);
    a.inx();
    a.dey();
    a.bne("sub64_lp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_and64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.ldx_imm(7);
    a.label("and64_lp")?;
    a.lda_zpx(ZP_R0);
    a.and_zpx(ZP_R1);
    a.sta_zpx(ZP_R0);
    a.dex();
    a.bpl("and64_lp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_or64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.ldx_imm(7);
    a.label("or64_lp")?;
    a.lda_zpx(ZP_R0);
    a.ora_zpx(ZP_R1);
    a.sta_zpx(ZP_R0);
    a.dex();
    a.bpl("or64_lp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_xor64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.ldx_imm(7);
    a.label("xor64_lp")?;
    a.lda_zpx(ZP_R0);
    a.eor_zpx(ZP_R1);
    a.sta_zpx(ZP_R0);
    a.dex();
    a.bpl("xor64_lp");
    a.jmp_abs(fx.push_r0_64);

    // Helpers: shl1_r0, shr1_r0_c (unrolled so X and Y and Carry are 100% preserved!), neg_r0_64, neg_r1_64
    a.label("shl1_r0")?;
    a.asl_zp(ZP_R0);
    for i in 1..8 {
        a.rol_zp(ZP_R0 + i);
    }
    a.rts();

    a.label("shr1_r0_c")?; // shifts Carry into bit 63
    for i in (0..8).rev() {
        a.ror_zp(ZP_R0 + i);
    }
    a.rts();

    a.label("neg_r0_64")?;
    a.sec();
    a.ldx_imm(0);
    a.ldy_imm(8);
    a.label("neg0_64_lp")?;
    a.lda_imm(0);
    a.sbc_zpx(ZP_R0);
    a.sta_zpx(ZP_R0);
    a.inx();
    a.dey();
    a.bne("neg0_64_lp");
    a.rts();

    a.label("neg_r1_64")?;
    a.sec();
    a.ldx_imm(0);
    a.ldy_imm(8);
    a.label("neg1_64_lp")?;
    a.lda_imm(0);
    a.sbc_zpx(ZP_R1);
    a.sta_zpx(ZP_R1);
    a.inx();
    a.dey();
    a.bne("neg1_64_lp");
    a.rts();

    // 64-bit Multiply
    a.label("b1_mul64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.lda_imm(0);
    a.ldx_imm(7);
    a.label("mul64_clr")?;
    a.sta_zpx(ZP_R2);
    a.dex();
    a.bpl("mul64_clr");
    a.lda_imm(64);
    a.sta_zp(ZP_TMP2);
    a.label("mul64_lp")?;
    a.clc();
    a.ldx_imm(7);
    a.label("mul64_sr1")?;
    a.ror_zpx(ZP_R1);
    a.dex();
    a.bpl("mul64_sr1");
    a.bcc("mul64_noadd");
    a.clc();
    a.ldx_imm(0);
    a.ldy_imm(8);
    a.label("mul64_add")?;
    a.lda_zpx(ZP_R2);
    a.adc_zpx(ZP_R0);
    a.sta_zpx(ZP_R2);
    a.inx();
    a.dey();
    a.bne("mul64_add");
    a.label("mul64_noadd")?;
    a.jsr_label("shl1_r0");
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("mul64_lp");
    a.ldx_imm(7);
    a.label("mul64_cp")?;
    a.lda_zpx(ZP_R2);
    a.sta_zpx(ZP_R0);
    a.dex();
    a.bpl("mul64_cp");
    a.jmp_abs(fx.push_r0_64);

    // 64-bit Unsigned Div/Rem core
    a.label("udivrem64")?;
    a.lda_imm(0);
    a.ldx_imm(7);
    a.label("ud64_chk")?;
    a.ora_zpx(ZP_R1);
    a.dex();
    a.bpl("ud64_chk");
    a.bne("ud64_nz");
    a.jmp_abs(fx.trap_unreachable);
    a.label("ud64_nz")?;
    a.lda_imm(0);
    a.ldx_imm(7);
    a.label("ud64_clr")?;
    a.sta_zpx(ZP_R3);
    a.dex();
    a.bpl("ud64_clr");
    a.lda_imm(64);
    a.sta_zp(ZP_TMP2);
    a.label("ud64_lp")?;
    a.jsr_label("shl1_r0");
    a.ldx_imm(0);
    a.ldy_imm(8);
    a.label("ud64_rl3")?;
    a.rol_zpx(ZP_R3);
    a.inx();
    a.dey();
    a.bne("ud64_rl3");
    a.sec();
    a.ldx_imm(0);
    a.ldy_imm(8);
    a.label("ud64_sub")?;
    a.lda_zpx(ZP_R3);
    a.sbc_zpx(ZP_R1);
    a.sta_zpx(ZP_R2);
    a.inx();
    a.dey();
    a.bne("ud64_sub");
    a.bcc("ud64_nxt");
    a.ldx_imm(7);
    a.label("ud64_cp")?;
    a.lda_zpx(ZP_R2);
    a.sta_zpx(ZP_R3);
    a.dex();
    a.bpl("ud64_cp");
    a.inc_zp(ZP_R0);
    a.label("ud64_nxt")?;
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("ud64_lp");
    a.rts();

    a.label("b1_div_u64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.jsr_label("udivrem64");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_rem_u64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.jsr_label("udivrem64");
    a.ldx_imm(7);
    a.label("ru64_cp")?;
    a.lda_zpx(ZP_R3);
    a.sta_zpx(ZP_R0);
    a.dex();
    a.bpl("ru64_cp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_div_s64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    // Check INT64_MIN / -1 overflow trap
    a.lda_zp(ZP_R0 + 7);
    a.cmp_imm(0x80);
    a.bne("ds64_ok");
    a.lda_imm(0);
    for i in 0..7 {
        a.ora_zp(ZP_R0 + i);
    }
    a.bne("ds64_ok");
    a.lda_imm(0xFF);
    for i in 0..8 {
        a.and_zp(ZP_R1 + i);
    }
    a.cmp_imm(0xFF);
    a.bne("ds64_ok");
    a.jmp_abs(fx.trap_unreachable);
    a.label("ds64_ok")?;
    a.lda_zp(ZP_R0 + 7);
    a.eor_zp(ZP_R1 + 7);
    a.sta_zp(ZP_TMP1);
    a.lda_zp(ZP_R0 + 7);
    a.bpl("ds64_p0");
    a.jsr_label("neg_r0_64");
    a.label("ds64_p0")?;
    a.lda_zp(ZP_R1 + 7);
    a.bpl("ds64_p1");
    a.jsr_label("neg_r1_64");
    a.label("ds64_p1")?;
    a.jsr_label("udivrem64");
    a.lda_zp(ZP_TMP1);
    a.bpl("ds64_dn");
    a.jsr_label("neg_r0_64");
    a.label("ds64_dn")?;
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_rem_s64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.lda_zp(ZP_R0 + 7);
    a.sta_zp(ZP_TMP1);
    a.bpl("rs64_p0");
    a.jsr_label("neg_r0_64");
    a.label("rs64_p0")?;
    a.lda_zp(ZP_R1 + 7);
    a.bpl("rs64_p1");
    a.jsr_label("neg_r1_64");
    a.label("rs64_p1")?;
    a.jsr_label("udivrem64");
    a.ldx_imm(7);
    a.label("rs64_cp")?;
    a.lda_zpx(ZP_R3);
    a.sta_zpx(ZP_R0);
    a.dex();
    a.bpl("rs64_cp");
    a.lda_zp(ZP_TMP1);
    a.bpl("rs64_dn");
    a.jsr_label("neg_r0_64");
    a.label("rs64_dn")?;
    a.jmp_abs(fx.push_r0_64);

    // 64-bit Shifts & Rotates
    a.label("b1_shl64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.lda_zp(ZP_R1);
    a.and_imm(63);
    a.beq("sh64_done");
    a.sta_zp(ZP_TMP2);
    a.label("shl64_lp")?;
    a.jsr_label("shl1_r0");
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("shl64_lp");
    a.label("sh64_done")?;
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_shr_u64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.lda_zp(ZP_R1);
    a.and_imm(63);
    a.beq("sh64_done");
    a.sta_zp(ZP_TMP2);
    a.label("shru64_lp")?;
    a.clc();
    a.jsr_label("shr1_r0_c");
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("shru64_lp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_shr_s64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.lda_zp(ZP_R1);
    a.and_imm(63);
    a.beq("sh64_done");
    a.sta_zp(ZP_TMP2);
    a.label("shrs64_lp")?;
    a.lda_zp(ZP_R0 + 7);
    a.asl_a();
    a.jsr_label("shr1_r0_c");
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("shrs64_lp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_rotl64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.lda_zp(ZP_R1);
    a.and_imm(63);
    a.beq("sh64_done");
    a.sta_zp(ZP_TMP2);
    a.label("rotl64_lp")?;
    a.lda_zp(ZP_R0 + 7);
    a.asl_a();
    a.ldx_imm(0);
    a.ldy_imm(8);
    a.label("rl64_in")?;
    a.rol_zpx(ZP_R0);
    a.inx();
    a.dey();
    a.bne("rl64_in");
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("rotl64_lp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_rotr64")?;
    a.jsr_abs(fx.pop_r1_r0_64);
    a.lda_zp(ZP_R1);
    a.and_imm(63);
    a.beq("sh64_done");
    a.sta_zp(ZP_TMP2);
    a.label("rotr64_lp")?;
    a.lda_zp(ZP_R0);
    a.lsr_a();
    a.jsr_label("shr1_r0_c");
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("rotr64_lp");
    a.jmp_abs(fx.push_r0_64);

    // 64-bit clz / ctz / popcnt
    a.label("b1_clz64")?;
    a.jsr_abs(fx.pop_r0_64);
    a.ldy_imm(0);
    a.lda_imm(64);
    a.sta_zp(ZP_TMP2);
    a.label("clz64_lp")?;
    a.jsr_label("shl1_r0");
    a.bcs("bc64_done");
    a.iny();
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("clz64_lp");
    a.label("bc64_done")?;
    a.tya();
    a.jmp_abs(fx.push_u8);

    a.label("b1_ctz64")?;
    a.jsr_abs(fx.pop_r0_64);
    a.ldy_imm(0);
    a.lda_imm(64);
    a.sta_zp(ZP_TMP2);
    a.label("ctz64_lp")?;
    a.clc();
    a.jsr_label("shr1_r0_c");
    a.bcs("bc64_done");
    a.iny();
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("ctz64_lp");
    a.tya();
    a.jmp_abs(fx.push_u8);

    a.label("b1_popcnt64")?;
    a.jsr_abs(fx.pop_r0_64);
    a.ldy_imm(0);
    a.lda_imm(64);
    a.sta_zp(ZP_TMP2);
    a.label("pop64_lp")?;
    a.clc();
    a.jsr_label("shr1_r0_c");
    a.bcc("pop64_nx");
    a.iny();
    a.label("pop64_nx")?;
    a.jsr_abs(fx.tv_yield_check);
    a.dec_zp(ZP_TMP2);
    a.bne("pop64_lp");
    a.tya();
    a.jmp_abs(fx.push_u8);

    // 64-bit Comparisons
    a.label("ucmp64")?;
    a.ldx_imm(7);
    a.label("uc64_lp")?;
    a.lda_zpx(ZP_R0);
    a.cmp_zpx(ZP_R1);
    a.bne("uc64_diff");
    a.dex();
    a.bpl("uc64_lp");
    a.lda_imm(1); // bit 0 = equal
    a.rts();
    a.label("uc64_diff")?;
    a.bcc("uc64_lt");
    a.lda_imm(4); // bit 2 = greater
    a.rts();
    a.label("uc64_lt")?;
    a.lda_imm(2); // bit 1 = less
    a.rts();

    a.label("scmp64")?;
    a.lda_zp(ZP_R0 + 7);
    a.eor_imm(0x80);
    a.sta_zp(ZP_R0 + 7);
    a.lda_zp(ZP_R1 + 7);
    a.eor_imm(0x80);
    a.sta_zp(ZP_R1 + 7);
    a.jmp_label("ucmp64");

    a.label("b1_eqz64")?;
    a.jsr_abs(fx.pop_r0_64);
    a.lda_imm(0);
    a.ldx_imm(7);
    a.label("eqz64_lp")?;
    a.ora_zpx(ZP_R0);
    a.dex();
    a.bpl("eqz64_lp");
    a.beq("b64_true");
    a.label("b64_false")?;
    a.lda_imm(0);
    a.jmp_abs(fx.push_u8);
    a.label("b64_true")?;
    a.lda_imm(1);
    a.jmp_abs(fx.push_u8);

    for (idx, (lbl, signed, mask)) in [
        ("b1_eq64", false, 0b001_u8),
        ("b1_ne64", false, 0b110),
        ("b1_lt_u64", false, 0b010),
        ("b1_lt_s64", true, 0b010),
        ("b1_gt_u64", false, 0b100),
        ("b1_gt_s64", true, 0b100),
        ("b1_le_u64", false, 0b011),
        ("b1_le_s64", true, 0b011),
        ("b1_ge_u64", false, 0b101),
        ("b1_ge_s64", true, 0b101),
    ]
    .into_iter()
    .enumerate()
    {
        if idx == 5 {
            a.label("b64_false_mid")?;
            a.lda_imm(0);
            a.jmp_abs(fx.push_u8);
            a.label("b64_true_mid")?;
            a.lda_imm(1);
            a.jmp_abs(fx.push_u8);
        }
        let (t_lbl, f_lbl) = if idx < 5 {
            ("b64_true", "b64_false")
        } else {
            ("b64_true_mid", "b64_false_mid")
        };
        a.label(lbl)?;
        a.jsr_abs(fx.pop_r1_r0_64);
        if signed {
            a.jsr_label("scmp64");
        } else {
            a.jsr_label("ucmp64");
        }
        a.and_imm(mask);
        a.bne(t_lbl);
        a.beq(f_lbl);
    }

    // 64-bit Extensions & Wrap
    a.label("b1_ext8_s64")?;
    a.ldy_imm(1);
    a.bne("sext64_common");
    a.label("b1_ext16_s64")?;
    a.ldy_imm(2);
    a.bne("sext64_common");
    a.label("b1_ext32_s64")?;
    a.label("b1_ext_i32_s")?;
    a.ldy_imm(4);
    a.label("sext64_common")?;
    a.sty_zp(ZP_TMP1);
    a.jsr_abs(fx.pop_r0_64);
    a.ldx_zp(ZP_TMP1);
    a.dex();
    a.lda_zpx(ZP_R0);
    a.ldy_imm(0);
    a.bpl("sext64_fill");
    a.ldy_imm(0xFF);
    a.label("sext64_fill")?;
    a.tya();
    a.ldx_zp(ZP_TMP1);
    a.label("sext64_lp")?;
    a.sta_zpx(ZP_R0);
    a.inx();
    a.cpx_imm(8);
    a.bcc("sext64_lp");
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_ext_i32_u")?;
    a.jsr_abs(fx.pop_r0_32);
    a.lda_imm(0);
    for i in 4..8 {
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_64);

    a.label("b1_wrap_i64")?;
    a.jsr_abs(fx.pop_r0_64);
    a.lda_imm(0);
    for i in 4..8 {
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_64);

    // Bulk memory: memory.copy (dst, src, len) & memory.fill (dst, val, len) & memory.size/grow
    a.label("b1_mem_copy")?;
    a.jsr_abs(fx.pop_r0_32); // len -> R3
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.sta_zp(ZP_R3 + i);
    }
    a.jsr_abs(fx.pop_r1_r0_32); // R1 = src, R0 = dst
    a.lda_zp(ZP_R3);
    a.ora_zp(ZP_R3 + 1);
    a.ora_zp(ZP_R3 + 2);
    a.ora_zp(ZP_R3 + 3);
    a.beq("mc_early_rts");
    // Compare 24-bit dst <= src -> forward copy; dst > src -> backward copy!
    a.lda_zp(ZP_R0 + 2);
    a.cmp_zp(ZP_R1 + 2);
    a.bcc("mc_go_fwd");
    a.bne("mc_bwd_setup");
    a.lda_zp(ZP_R0 + 1);
    a.cmp_zp(ZP_R1 + 1);
    a.bcc("mc_go_fwd");
    a.bne("mc_bwd_setup");
    a.lda_zp(ZP_R0);
    a.cmp_zp(ZP_R1);
    a.bcc("mc_go_fwd");
    a.bne("mc_bwd_setup");
    a.label("mc_early_rts")?;
    a.rts();
    a.label("mc_go_fwd")?;
    a.jmp_label("mc_fwd");

    a.label("mc_bwd_setup")?;
    // R0[0..2] += R3[0..2], R1[0..2] += R3[0..2]
    a.clc();
    for i in 0..3 {
        a.lda_zp(ZP_R0 + i);
        a.adc_zp(ZP_R3 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.clc();
    for i in 0..3 {
        a.lda_zp(ZP_R1 + i);
        a.adc_zp(ZP_R3 + i);
        a.sta_zp(ZP_R1 + i);
    }

    a.label("mc_bwd_lp")?;
    a.lda_zp(ZP_R0);
    a.bne("mcb_d0");
    a.lda_zp(ZP_R0 + 1);
    a.bne("mcb_d0h");
    a.dec_zp(ZP_R0 + 2);
    a.label("mcb_d0h")?;
    a.dec_zp(ZP_R0 + 1);
    a.label("mcb_d0")?;
    a.dec_zp(ZP_R0);

    a.lda_zp(ZP_R1);
    a.bne("mcb_d1");
    a.lda_zp(ZP_R1 + 1);
    a.bne("mcb_d1h");
    a.dec_zp(ZP_R1 + 2);
    a.label("mcb_d1h")?;
    a.dec_zp(ZP_R1 + 1);
    a.label("mcb_d1")?;
    a.dec_zp(ZP_R1);

    a.lda_zp(ZP_R1);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R1 + 1);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R1 + 2);
    a.sta_zp(ZP_R2 + 2);
    a.jsr_abs(fx.read_linear_byte_r2);
    a.pha();
    a.lda_zp(ZP_R0);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R0 + 1);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R0 + 2);
    a.sta_zp(ZP_R2 + 2);
    a.pla();
    a.jsr_abs(fx.write_linear_byte_r2);
    a.lda_zp(ZP_R3);
    a.bne("mcb_dl");
    a.lda_zp(ZP_R3 + 1);
    a.bne("mcb_dlh");
    a.dec_zp(ZP_R3 + 2);
    a.label("mcb_dlh")?;
    a.dec_zp(ZP_R3 + 1);
    a.label("mcb_dl")?;
    a.dec_zp(ZP_R3);
    a.lda_zp(ZP_R3);
    a.ora_zp(ZP_R3 + 1);
    a.ora_zp(ZP_R3 + 2);
    a.bne("mc_bwd_lp");
    a.rts();

    a.label("mc_fwd")?;
    // Fast 4-byte burst when ZP_R0 < 0xFC && ZP_R1 < 0xFC && remaining len >= 4
    a.lda_zp(ZP_R0);
    a.cmp_imm(0xFC);
    a.bcs("mcf_go_1b");
    a.lda_zp(ZP_R1);
    a.cmp_imm(0xFC);
    a.bcs("mcf_go_1b");
    a.lda_zp(ZP_R3 + 1);
    a.ora_zp(ZP_R3 + 2);
    a.bne("mcf_4b");
    a.lda_zp(ZP_R3);
    a.cmp_imm(4);
    a.bcs("mcf_4b");
    a.label("mcf_go_1b")?;
    a.jmp_label("mcf_1b");
    a.label("mcf_4b")?;
    for i in 0..3 {
        a.lda_zp(ZP_R0 + i);
        a.sta_zp(ZP_TMP1 + i); // TMP1, TMP2, TMP3 = dst[0..2]
        a.lda_zp(ZP_R1 + i);
        a.sta_zp(ZP_R2 + i);
        a.sta_zp(ZP_R3 + 4 + i); // R3[4..6] = src[0..2]
    }
    a.jsr_abs(fx.read_linear_4_r0);
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.sta_zp(ZP_R1 + i);
    }
    for i in 0..3 {
        a.lda_zp(ZP_TMP1 + i);
        a.sta_zp(ZP_R2 + i);
    }
    a.jsr_abs(fx.write_linear_4_r1);
    a.clc();
    a.lda_zp(ZP_TMP1);
    a.adc_imm(4);
    a.sta_zp(ZP_R0);
    a.lda_zp(ZP_TMP2);
    a.adc_imm(0);
    a.sta_zp(ZP_R0 + 1);
    a.lda_zp(ZP_TMP3);
    a.adc_imm(0);
    a.sta_zp(ZP_R0 + 2);
    a.clc();
    a.lda_zp(ZP_R3 + 4);
    a.adc_imm(4);
    a.sta_zp(ZP_R1);
    a.lda_zp(ZP_R3 + 5);
    a.adc_imm(0);
    a.sta_zp(ZP_R1 + 1);
    a.lda_zp(ZP_R3 + 6);
    a.adc_imm(0);
    a.sta_zp(ZP_R1 + 2);
    a.sec();
    a.lda_zp(ZP_R3);
    a.sbc_imm(4);
    a.sta_zp(ZP_R3);
    a.bcs("mcf_chk");
    a.lda_zp(ZP_R3 + 1);
    a.bne("mcf_b4");
    a.dec_zp(ZP_R3 + 2);
    a.label("mcf_b4")?;
    a.dec_zp(ZP_R3 + 1);
    a.jmp_label("mcf_chk");

    a.label("mcf_1b")?;
    a.lda_zp(ZP_R1);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R1 + 1);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R1 + 2);
    a.sta_zp(ZP_R2 + 2);
    a.jsr_abs(fx.read_linear_byte_r2);
    a.pha();
    a.lda_zp(ZP_R0);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R0 + 1);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R0 + 2);
    a.sta_zp(ZP_R2 + 2);
    a.pla();
    a.jsr_abs(fx.write_linear_byte_r2);
    a.inc_zp(ZP_R0);
    a.bne("mcf_i0");
    a.inc_zp(ZP_R0 + 1);
    a.bne("mcf_i0");
    a.inc_zp(ZP_R0 + 2);
    a.label("mcf_i0")?;
    a.inc_zp(ZP_R1);
    a.bne("mcf_i1");
    a.inc_zp(ZP_R1 + 1);
    a.bne("mcf_i1");
    a.inc_zp(ZP_R1 + 2);
    a.label("mcf_i1")?;
    a.lda_zp(ZP_R3);
    a.bne("mcf_dl");
    a.lda_zp(ZP_R3 + 1);
    a.bne("mcf_dlh");
    a.dec_zp(ZP_R3 + 2);
    a.label("mcf_dlh")?;
    a.dec_zp(ZP_R3 + 1);
    a.label("mcf_dl")?;
    a.dec_zp(ZP_R3);
    a.label("mcf_chk")?;
    a.lda_zp(ZP_R3);
    a.ora_zp(ZP_R3 + 1);
    a.ora_zp(ZP_R3 + 2);
    a.beq("mc_done");
    a.jmp_label("mc_fwd");
    a.label("mc_done")?;
    a.rts();

    a.label("b1_mem_fill")?;
    a.jsr_abs(fx.pop_r0_32); // len -> R3
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.sta_zp(ZP_R3 + i);
    }
    a.jsr_abs(fx.pop_r1_r0_32); // R1[0] = byte val, R0[0..2] = dst
    a.lda_zp(ZP_R3);
    a.ora_zp(ZP_R3 + 1);
    a.ora_zp(ZP_R3 + 2);
    a.ora_zp(ZP_R3 + 3);
    a.beq("mf_done");
    a.lda_zp(ZP_R0);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R0 + 1);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R0 + 2);
    a.sta_zp(ZP_R2 + 2);
    a.label("mf_lp")?;
    // Fast 16-byte burst whenever remaining length >= 16 and ZP_R2 < 0xF0 (no page/bank wrap!)
    a.lda_zp(ZP_R2);
    a.cmp_imm(0xF0);
    a.bcs("mf_1b");
    a.lda_zp(ZP_R3 + 1);
    a.ora_zp(ZP_R3 + 2);
    a.bne("mf_16b");
    a.lda_zp(ZP_R3);
    a.cmp_imm(16);
    a.bcc("mf_1b");
    a.label("mf_16b")?;
    a.lda_zp(ZP_R1);
    a.jsr_abs(fx.write_linear_16_r2);
    a.clc();
    a.lda_zp(ZP_R2);
    a.adc_imm(16);
    a.sta_zp(ZP_R2);
    a.sec();
    a.lda_zp(ZP_R3);
    a.sbc_imm(16);
    a.sta_zp(ZP_R3);
    a.bcs("mf_chk");
    a.lda_zp(ZP_R3 + 1);
    a.bne("mf_b16");
    a.dec_zp(ZP_R3 + 2);
    a.label("mf_b16")?;
    a.dec_zp(ZP_R3 + 1);
    a.jmp_label("mf_chk");

    a.label("mf_1b")?;
    a.lda_zp(ZP_R1);
    a.jsr_abs(fx.write_linear_byte_r2);
    a.inc_zp(ZP_R2);
    a.bne("mf_i");
    a.inc_zp(ZP_R2 + 1);
    a.bne("mf_i");
    a.inc_zp(ZP_R2 + 2);
    a.label("mf_i")?;
    a.lda_zp(ZP_R3);
    a.bne("mf_dl");
    a.lda_zp(ZP_R3 + 1);
    a.bne("mf_dlh");
    a.dec_zp(ZP_R3 + 2);
    a.label("mf_dlh")?;
    a.dec_zp(ZP_R3 + 1);
    a.label("mf_dl")?;
    a.dec_zp(ZP_R3);
    a.label("mf_chk")?;
    a.lda_zp(ZP_R3);
    a.ora_zp(ZP_R3 + 1);
    a.ora_zp(ZP_R3 + 2);
    a.bne("mf_lp");
    a.label("mf_done")?;
    a.rts();

    a.label("b1_mem_size")?;
    a.lda_zp(ZP_MEM_PAGES);
    a.jmp_abs(fx.push_u8);

    a.label("b1_mem_grow")?;
    a.jsr_abs(fx.pop_r0_32);
    a.lda_zp(ZP_R0 + 1);
    a.ora_zp(ZP_R0 + 2);
    a.ora_zp(ZP_R0 + 3);
    a.bne("mg_fail");
    a.lda_zp(ZP_MEM_PAGES);
    a.tax(); // old page count
    a.clc();
    a.adc_zp(ZP_R0);
    a.bcs("mg_fail");
    a.cmp_imm(9); // max 8 pages (512 KiB)
    a.bcs("mg_fail");
    a.sta_zp(ZP_MEM_PAGES);
    a.txa();
    a.jmp_abs(fx.push_u8);
    a.label("mg_fail")?;
    a.lda_imm(0xFF);
    for i in 0..4 {
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_32);

    let (mut bytes, _): (Vec<u8>, BTreeMap<String, u16>) = a.finish(2048)?;
    bytes.resize(2048, 0xEA);
    Ok(bytes)
}

/// Builds ROM Bank 2 (`$1000..$17FF`, 2048 bytes): VM locals, globals, linear memory load/store,
/// `select`, and fast 32-bit ALU primitives.
pub fn build_vm_bank(fx: &FixedExports) -> Result<Vec<u8>> {
    let mut a = Asm6502::new(0x1000);
    let names = [
        "vm_select",
        "vm_local_get",
        "vm_local_set",
        "vm_local_tee",
        "vm_global_get",
        "vm_global_set",
        "vm_add_tos_r0",
        "vm_mem_load",
        "vm_mem_store",
        "vm_mem_store_off_r3",
        "vm_i32_add",
        "vm_i32_sub",
        "vm_i32_and",
        "vm_i32_or",
        "vm_i32_xor",
        "vm_i32_eqz",
        "vm_i32_eq",
        "vm_i32_ne",
        "vm_copy_unaligned_tia",
    ];
    for (idx, name) in names.iter().enumerate() {
        let skip = format!("vm_skip_{idx}");
        a.cmp_imm(idx as u8);
        a.bne(&skip);
        a.jmp_label(name);
        a.label(&skip)?;
    }
    a.jmp_abs(fx.trap_unreachable);

    a.label("vm_select")?;
    a.jsr_abs(fx.pop_r0_32);
    a.lda_zp(ZP_R0);
    a.ora_zp(ZP_R0 + 1);
    a.ora_zp(ZP_R0 + 2);
    a.ora_zp(ZP_R0 + 3);
    a.pha();
    a.jsr_abs(fx.pop_r1_r0_64);
    a.pla();
    a.bne("vm_sel_r0");
    for i in 0..8 {
        a.lda_zp(ZP_R1 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.label("vm_sel_r0")?;
    a.jmp_abs(fx.push_r0_64);

    // Locals (`ZP_IDX` holds 16-bit local index)
    a.label("vm_local_get")?;
    a.clc();
    a.lda_zp(ZP_IDX);
    a.adc_zp(ZP_FBP);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_IDX + 1);
    a.adc_zp(ZP_FBP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_LOCALS);
    a.jsr_abs(fx.read_slot8_to_r0);
    a.jmp_abs(fx.push_r0_64);

    a.label("vm_local_set")?;
    a.lda_zp(ZP_IDX);
    a.pha();
    a.lda_zp(ZP_IDX + 1);
    a.pha();
    a.jsr_abs(fx.pop_r0_64);
    a.pla();
    a.tax();
    a.pla();
    a.clc();
    a.adc_zp(ZP_FBP);
    a.sta_zp(ZP_IDX);
    a.txa();
    a.adc_zp(ZP_FBP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_LOCALS);
    a.jmp_abs(fx.write_r0_to_slot8);

    a.label("vm_local_tee")?;
    a.lda_zp(ZP_IDX);
    a.pha();
    a.lda_zp(ZP_IDX + 1);
    a.pha();
    a.sec();
    a.lda_zp(ZP_VSP);
    a.sbc_imm(1);
    a.sta_zp(ZP_IDX);
    a.lda_zp(ZP_VSP + 1);
    a.sbc_imm(0);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_VSTACK);
    a.jsr_abs(fx.read_slot8_to_r0);
    a.pla();
    a.tax();
    a.pla();
    a.clc();
    a.adc_zp(ZP_FBP);
    a.sta_zp(ZP_IDX);
    a.txa();
    a.adc_zp(ZP_FBP + 1);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_LOCALS);
    a.jmp_abs(fx.write_r0_to_slot8);

    // Globals (`ZP_IDX` holds global index)
    a.label("vm_global_get")?;
    a.lda_imm(RAM_BANK_GLOBALS);
    a.jsr_abs(fx.read_slot8_to_r0);
    a.jmp_abs(fx.push_r0_64);

    a.label("vm_global_set")?;
    a.lda_zp(ZP_IDX);
    a.pha();
    a.jsr_abs(fx.pop_r0_64);
    a.pla();
    a.sta_zp(ZP_IDX);
    a.lda_imm(0);
    a.sta_zp(ZP_IDX + 1);
    a.lda_imm(RAM_BANK_GLOBALS);
    a.jmp_abs(fx.write_r0_to_slot8);

    // Unsigned offset addition onto top-of-stack address (`ZP_R0[0..3]` = offset)
    a.label("vm_add_tos_r0")?;
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.sta_zp(ZP_R1 + i);
    }
    a.jsr_abs(fx.pop_r0_32);
    a.clc();
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.adc_zp(ZP_R1 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.bcs("vm_oob_trap");
    a.jmp_abs(fx.push_r0_32);

    a.label("vm_oob_trap")?;
    a.jmp_abs(fx.trap_unreachable);

    // Memory Load (`ZP_TMP1` = MEM_LOAD* kind)
    a.label("vm_mem_load")?;
    a.lda_zp(ZP_TMP1);
    a.pha();
    a.jsr_abs(fx.pop_r0_32);
    a.pla();
    a.sta_zp(ZP_TMP3);
    a.lda_zp(ZP_R0 + 3);
    a.bne("vm_oob_trap");
    a.lda_zp(ZP_R0 + 2);
    a.cmp_zp(ZP_MEM_PAGES);
    a.bcs("vm_oob_trap");
    a.lda_zp(ZP_R0);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R0 + 1);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R0 + 2);
    a.sta_zp(ZP_R2 + 2);

    // Fast path for non-page-crossing `i32.load` (`MEM_LOAD32_U == 4`)
    a.lda_zp(ZP_TMP3);
    a.cmp_imm(MEM_LOAD32_U);
    a.bne("vml_slow");
    a.lda_zp(ZP_R2);
    a.cmp_imm(0xFD);
    a.bcs("vml_slow");
    a.jsr_abs(fx.read_linear_4_r0);
    a.jmp_abs(fx.push_r0_32);

    a.label("vml_slow")?;
    a.lda_imm(0);
    for i in 0..8 {
        a.sta_zp(ZP_R0 + i);
    }
    a.ldx_imm(1);
    a.lda_zp(ZP_TMP3);
    a.cmp_imm(2);
    a.bcc("vml_len");
    a.ldx_imm(2);
    a.cmp_imm(4);
    a.bcc("vml_len");
    a.ldx_imm(4);
    a.cmp_imm(6);
    a.bcc("vml_len");
    a.ldx_imm(8);
    a.label("vml_len")?;
    a.stx_zp(ZP_TMP1);

    a.lda_imm(0);
    a.sta_zp(ZP_TMP2);
    a.label("vml_lp")?;
    a.jsr_abs(fx.read_linear_byte_r2);
    a.ldx_zp(ZP_TMP2);
    a.sta_zpx(ZP_R0);
    a.inc_zp(ZP_TMP2);
    a.lda_zp(ZP_TMP2);
    a.cmp_zp(ZP_TMP1);
    a.beq("vml_sext");
    a.inc_zp(ZP_R2);
    a.bne("vml_lp");
    a.inc_zp(ZP_R2 + 1);
    a.bne("vml_lp");
    a.inc_zp(ZP_R2 + 2);
    a.lda_zp(ZP_R2 + 2);
    a.cmp_zp(ZP_MEM_PAGES);
    a.bcs("vms_oob_trap");
    a.jmp_label("vml_lp");

    a.label("vml_sext")?;
    a.lda_zp(ZP_TMP3);
    a.and_imm(1);
    a.beq("vml_done");
    a.ldx_zp(ZP_TMP1);
    a.dex();
    a.lda_zpx(ZP_R0);
    a.bpl("vml_done");
    a.lda_imm(0xFF);
    a.ldx_zp(ZP_TMP1);
    a.label("vml_sext_lp")?;
    a.sta_zpx(ZP_R0);
    a.inx();
    a.cpx_imm(8);
    a.bcc("vml_sext_lp");
    a.label("vml_done")?;
    a.jmp_abs(fx.push_r0_64);

    // Memory Store (`ZP_TMP1` = byte width, `ZP_R3[0..3]` = offset for `vm_mem_store_off_r3`)
    a.label("vms_oob_trap")?;
    a.jmp_abs(fx.trap_unreachable);

    a.label("vm_mem_store_off_r3")?;
    a.lda_zp(ZP_TMP1);
    a.pha();
    a.jsr_abs(fx.pop_r1_r0_64);
    a.pla();
    a.sta_zp(ZP_TMP1);
    a.clc();
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.adc_zp(ZP_R3 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.bcs("vms_oob_trap");
    a.jmp_label("vms_after_pop");

    a.label("vm_mem_store")?;
    a.lda_zp(ZP_TMP1);
    a.pha();
    a.jsr_abs(fx.pop_r1_r0_64);
    a.pla();
    a.sta_zp(ZP_TMP1);

    a.label("vms_after_pop")?;
    a.lda_zp(ZP_R0 + 3);
    a.bne("vms_oob_trap");
    a.lda_zp(ZP_R0 + 2);
    a.cmp_zp(ZP_MEM_PAGES);
    a.bcs("vms_oob_trap");
    a.lda_zp(ZP_R0);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R0 + 1);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R0 + 2);
    a.sta_zp(ZP_R2 + 2);

    // Fast path for non-page-crossing `i32.store` (`width == 4`)
    a.lda_zp(ZP_TMP1);
    a.cmp_imm(4);
    a.bne("vms_slow");
    a.lda_zp(ZP_R2);
    a.cmp_imm(0xFD);
    a.bcs("vms_slow");
    a.jmp_abs(fx.write_linear_4_r1);

    a.label("vms_slow")?;
    a.lda_imm(0);
    a.sta_zp(ZP_TMP2);
    a.label("vms_lp")?;
    a.ldx_zp(ZP_TMP2);
    a.lda_zpx(ZP_R1);
    a.jsr_abs(fx.write_linear_byte_r2);
    a.inc_zp(ZP_TMP2);
    a.lda_zp(ZP_TMP2);
    a.cmp_zp(ZP_TMP1);
    a.beq("vms_done");
    a.inc_zp(ZP_R2);
    a.bne("vms_lp");
    a.inc_zp(ZP_R2 + 1);
    a.bne("vms_lp");
    a.inc_zp(ZP_R2 + 2);
    a.lda_zp(ZP_R2 + 2);
    a.cmp_zp(ZP_MEM_PAGES);
    a.bcs("vms_oob_trap");
    a.jmp_label("vms_lp");
    a.label("vms_done")?;
    a.rts();

    // 32-bit ALU
    a.label("vm_i32_add")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.clc();
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.adc_zp(ZP_R1 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_32);

    a.label("vm_i32_sub")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    a.sec();
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.sbc_zp(ZP_R1 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_32);

    a.label("vm_i32_and")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.and_zp(ZP_R1 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_32);

    a.label("vm_i32_or")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.ora_zp(ZP_R1 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_32);

    a.label("vm_i32_xor")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.eor_zp(ZP_R1 + i);
        a.sta_zp(ZP_R0 + i);
    }
    a.jmp_abs(fx.push_r0_32);

    a.label("vm_i32_eqz")?;
    a.jsr_abs(fx.pop_r0_32);
    a.lda_zp(ZP_R0);
    a.ora_zp(ZP_R0 + 1);
    a.ora_zp(ZP_R0 + 2);
    a.ora_zp(ZP_R0 + 3);
    a.beq("vm_true");
    a.label("vm_false")?;
    a.lda_imm(0);
    a.jmp_abs(fx.push_u8);
    a.label("vm_true")?;
    a.lda_imm(1);
    a.jmp_abs(fx.push_u8);

    a.label("vm_i32_eq")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.cmp_zp(ZP_R1 + i);
        a.bne("vm_false");
    }
    a.beq("vm_true");

    a.label("vm_i32_ne")?;
    a.jsr_abs(fx.pop_r1_r0_32);
    for i in 0..4 {
        a.lda_zp(ZP_R0 + i);
        a.cmp_zp(ZP_R1 + i);
        a.bne("vm_true");
    }
    a.beq("vm_false");

    // Fallback unaligned TIA copy (`ZP_R0[0..2]` -> RAM Bank 0)
    a.label("vm_copy_unaligned_tia")?;
    a.lda_zp(ZP_R0);
    a.sta_zp(ZP_R2);
    a.lda_zp(ZP_R0 + 1);
    a.sta_zp(ZP_R2 + 1);
    a.lda_zp(ZP_R0 + 2);
    a.sta_zp(ZP_R2 + 2);
    a.lda_imm(0);
    a.sta_zp(ZP_R3);
    a.sta_zp(ZP_R3 + 1);
    a.label("vucp_lp")?;
    a.jsr_abs(fx.read_linear_byte_r2);
    a.jsr_abs(fx.write_fallback_tia_r3);
    a.inc_zp(ZP_R2);
    a.bne("vucp_r2");
    a.inc_zp(ZP_R2 + 1);
    a.bne("vucp_r2");
    a.inc_zp(ZP_R2 + 2);
    a.label("vucp_r2")?;
    a.inc_zp(ZP_R3);
    a.bne("vucp_lp");
    a.inc_zp(ZP_R3 + 1);
    a.lda_zp(ZP_R3 + 1);
    a.cmp_imm(0x04);
    a.bcc("vucp_lp");
    a.rts();

    let (mut bytes, _): (Vec<u8>, BTreeMap<String, u16>) = a.finish(2048)?;
    bytes.resize(2048, 0xEA);
    Ok(bytes)
}
