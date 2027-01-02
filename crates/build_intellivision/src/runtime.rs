//! Mattel EXEC `$5000` Cartridge Kernel, 60 Hz VBlank STIC/GRAM/BACKTAB/PSG Interrupt Service Routine,
//! and the shared CP1610 Wasm AOT Runtime Helper Library (`i32` / `i64` ALU, shifts, divisions, comparisons,
//! 64-bank 512 KiB linear memory loads/stores, bulk memory ops, stack frames, and indirect calls).

use crate::cp1610::{Assembler, Cond, Reg, ShiftReg};
use crate::emu::{BANKED_RAM_START, CART_RAM_BANK_REG, CART_ROM_PAGE_REG};
use intellivision::stic::BACKTAB_CARDS;

// --- System RAM ($0200..=$035F) layout ---
pub const BACKTAB_ADDR: u16 = 0x0200;
/// CP1610 hardware call & IRQ stack (`$02F1..=$0345`).
pub const HW_STACK_INIT: u16 = 0x02F1;
/// Wasm current function locals frame pointer (`$8180..=$84FF`).
pub const SYS_WASM_FP: u16 = 0x0346;
/// Wasm locals stack top pointer (`$8180..=$84FF`).
pub const SYS_WASM_LSP: u16 = 0x0347;
/// 16 words of fast System RAM scratch (`$0348..=$0357`) used strictly by main-thread Wasm runtime helpers.
pub const SYS_TMP: u16 = 0x0348;
/// VBlank counter incremented exclusively by `_vblank_isr`.
pub const SYS_VBLANK_TICK: u16 = 0x0358;
/// Non-zero when `$9800..$9B1D` holds a complete frame ready for VBlank upload.
pub const SYS_FRAME_READY: u16 = 0x0359;
/// Main thread's last observed `SYS_VBLANK_TICK`.
pub const SYS_LAST_VBLANK: u16 = 0x035A;
/// Current Wasm linear memory size in 64 KiB pages (`1..=8`).
pub const SYS_MEM_PAGES: u16 = 0x035B;
/// Active `$A000..=$FFFF` Cartridge ROM page (`0..=15`).
pub const SYS_ROM_PAGE: u16 = 0x035C;

// --- Unbanked Cartridge RAM ($8000..=$87FF, $9800..=$9EFF) layout ---
pub const WASM_GLOBALS_BASE: u16 = 0x8000;
pub const WASM_LOCALS_BASE: u16 = 0x8080;
pub const WASM_VSP_BASE: u16 = 0x8500;
pub const STIC_SHADOW_BASE: u16 = 0x9800;

/// Emits bitwise OR `dst = dst | src` (clobbering `src`) using De Morgan's Law (`!(!dst & !src)`), setting `S, Z`.
pub fn emit_orr_clobber_src(asm: &mut Assembler, src: Reg, dst: Reg) {
    asm.comr(dst);
    asm.comr(src);
    asm.andr(src, dst);
    asm.comr(dst);
}

/// Emits the `$5000` Mattel EXEC header, `_start` boot loader, `_vblank_isr` STIC/PSG driver, 60 Hz main loop,
/// and all shared `rt_*` Wasm AOT runtime subroutines into Window 0 (`$5000..=$6FFF`).
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn emit_kernel_and_runtime(
    asm: &mut Assembler,
    title: &str,
    year: u16,
    initial_mem_pages: u16,
    global_inits: &[(u16, u16)],
    boot_fn_label: &str,
    step_fn_label: &str,
    stic_ptr_fn_label: Option<&str>,
) {
    // 1. Authentic Mattel EXEC Cartridge Header at $5000..$500D
    asm.emit_raw(0x0000); // $5000: MOB picture base
    asm.emit_raw(0x0000); // $5001: Process table
    asm.emit_label_addr("_start"); // $5002: Main start address
    asm.emit_raw(0x0000); // $5003: Background table
    asm.emit_raw(0x0000); // $5004: GRAM table
    asm.emit_label_addr("_cart_title"); // $5005: Pointer to Year byte + NUL-terminated Title string
    asm.emit_raw(0x0380); // $5006: Keyclick / autostart flags
    for _ in 0x5007..=0x500C {
        asm.emit_raw(0x0000);
    }
    asm.emit_label_addr("_start"); // $500D: Pre-title initialization hook -> boots directly at 60 Hz!

    asm.label("_cart_title");
    asm.emit_raw(year.saturating_sub(1900) & 0x00FF);
    for b in title.bytes().take(40) {
        let ch = if b.is_ascii_graphic() || b == b' ' {
            b.to_ascii_uppercase()
        } else {
            b' '
        };
        asm.emit_raw(u16::from(ch));
    }
    asm.emit_raw(0x0000);

    // 2. Boot entry `_start`
    asm.label("_start");
    asm.dis();
    asm.mvii(HW_STACK_INIT, Reg::R6);
    asm.clrr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_VBLANK_TICK);
    asm.mvo_direct(Reg::R0, SYS_FRAME_READY);
    asm.mvo_direct(Reg::R0, SYS_LAST_VBLANK);
    asm.mvo_direct(Reg::R0, SYS_ROM_PAGE);
    asm.mvo_direct(Reg::R0, CART_ROM_PAGE_REG);
    asm.mvo_direct(Reg::R0, CART_RAM_BANK_REG);
    asm.mvii(initial_mem_pages.clamp(1, 8), Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_MEM_PAGES);

    // Unpack Wasm active data segment spans into 64-bank Cartridge RAM.
    asm.mvii_label("_wasm_data_spans", Reg::R4);
    asm.label("_init_data_loop");
    asm.mvi_ind(Reg::R4, Reg::R2); // count (0 = done, 0xFFFF = jump to next ROM window table)
    asm.tstr(Reg::R2);
    asm.branch(Cond::Beq, "_init_data_done");
    asm.cmpi(0xFFFF, Reg::R2);
    asm.branch(Cond::Bneq, "_init_span_run");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.movr(Reg::R0, Reg::R4);
    asm.branch(Cond::B, "_init_data_loop");

    asm.label("_init_span_run");
    asm.mvi_ind(Reg::R4, Reg::R0); // bank (0..63)
    asm.mvo_direct(Reg::R0, CART_RAM_BANK_REG);
    asm.mvi_ind(Reg::R4, Reg::R5); // dest_addr in $8800..$97FF
    asm.label("_init_span_word");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R5);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_init_span_word");
    asm.branch(Cond::B, "_init_data_loop");

    asm.label("_init_data_done");
    asm.clrr(Reg::R0);
    asm.mvo_direct(Reg::R0, CART_RAM_BANK_REG);

    // Initialize Wasm VM stack/frame pointers and Wasm globals.
    asm.mvii(WASM_LOCALS_BASE, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_WASM_FP);
    asm.mvo_direct(Reg::R0, SYS_WASM_LSP);
    asm.mvii(WASM_VSP_BASE, Reg::R4);

    // Default PSG mixer ($01F8 = 0x3F silent) inside STIC_SHADOW_BASE + 31 + 8 = +39.
    asm.mvii(0x003F, Reg::R0);
    asm.mvo_direct(Reg::R0, STIC_SHADOW_BASE + 39);

    for &(word_offset, val) in global_inits {
        asm.mvii(val, Reg::R0);
        asm.mvo_direct(Reg::R0, WASM_GLOBALS_BASE + word_offset);
    }

    // Call exported `intv_boot()`.
    asm.jsr(Reg::R5, "rt_far_call");
    asm.emit_label_addr(format!("{boot_fn_label}_page"));
    asm.emit_label_addr(boot_fn_label);

    // Copy initial HardwareFrameWords if `intv_stic_ptr()` is exported.
    if let Some(stic_fn) = stic_ptr_fn_label {
        asm.jsr(Reg::R5, "rt_far_call");
        asm.emit_label_addr(format!("{stic_fn}_page"));
        asm.emit_label_addr(stic_fn);
        asm.jsr(Reg::R5, "rt_copy_stic_from_vsp");
    }
    asm.mvii(1, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_FRAME_READY);

    // Install `_vblank_isr` into System Scratchpad RAM $0100 (low byte) and $0101 (high byte), then EIS.
    asm.mvii_label("_vblank_isr", Reg::R0);
    asm.mvo_direct(Reg::R0, 0x0100);
    asm.swap(ShiftReg::R0, false);
    asm.mvo_direct(Reg::R0, 0x0101);
    asm.eis();

    // 3. 60 Hz Main Loop
    asm.label("_main_loop");
    asm.mvi_direct(SYS_VBLANK_TICK, Reg::R0);
    asm.cmp_direct(SYS_LAST_VBLANK, Reg::R0);
    asm.branch(Cond::Beq, "_main_loop");
    asm.mvo_direct(Reg::R0, SYS_LAST_VBLANK);

    // Read active-low Hand Controllers $01FF (P1) and $01FE (P2), invert to active-high masks:
    // controllers_u32 = p1_active | (p2_active << 8).
    asm.mvi_direct(0x01FE, Reg::R0);
    asm.comr(Reg::R0);
    asm.andi(0x00FF, Reg::R0);
    asm.swap(ShiftReg::R0, false);
    asm.mvi_direct(0x01FF, Reg::R1);
    asm.comr(Reg::R1);
    asm.andi(0x00FF, Reg::R1);
    asm.addr(Reg::R1, Reg::R0);
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);

    asm.jsr(Reg::R5, "rt_far_call");
    asm.emit_label_addr(format!("{step_fn_label}_page"));
    asm.emit_label_addr(step_fn_label);
    asm.clrr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_FRAME_READY);
    asm.jsr(Reg::R5, "rt_copy_stic_from_vsp");
    asm.mvii(1, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_FRAME_READY);
    asm.branch(Cond::B, "_main_loop");

    // 4. VBlank Interrupt Service Routine `_vblank_isr`
    asm.label("_vblank_isr");
    asm.mvii(1, Reg::R0);
    asm.mvo_direct(Reg::R0, 0x0020); // STIC display-enable handshake
    asm.mvi_direct(SYS_VBLANK_TICK, Reg::R0);
    asm.incr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_VBLANK_TICK);

    asm.mvi_direct(SYS_FRAME_READY, Reg::R0);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Beq, "_vblank_done");

    // Copy 24 MOB words -> STIC $0000..$0017
    asm.mvii(STIC_SHADOW_BASE, Reg::R4);
    asm.clrr(Reg::R5);
    asm.mvii(24, Reg::R2);
    asm.label("_vb_mobs");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R5);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_vb_mobs");

    // Copy 5 Color Stack + Border words -> STIC $0028..$002C
    asm.mvii(0x0028, Reg::R5);
    asm.mvii(5, Reg::R2);
    asm.label("_vb_cs");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R5);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_vb_cs");

    // Mode select ($0021)
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Bneq, "_vb_fgbg");
    asm.mvi_direct(0x0021, Reg::R0);
    asm.branch(Cond::B, "_vb_gram_setup");
    asm.label("_vb_fgbg");
    asm.mvo_direct(Reg::R0, 0x0021);

    // GRAM upload ($3800..) while still inside VBlank Period 1
    asm.label("_vb_gram_setup");
    asm.mvi_ind(Reg::R4, Reg::R2);
    asm.pshr(Reg::R4);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Beq, "_vb_after_gram");
    asm.cmpi(64, Reg::R2);
    asm.branch(Cond::Ble, "_vb_gram_ok");
    asm.mvii(64, Reg::R2);
    asm.label("_vb_gram_ok");
    asm.movr(Reg::R2, Reg::R0);
    asm.sll(ShiftReg::R0, true);
    asm.sll(ShiftReg::R0, false); // gram_count * 8
    asm.mvii(STIC_SHADOW_BASE + 285, Reg::R4);
    asm.mvii(0x3800, Reg::R5);
    asm.label("_vb_gram_loop");
    asm.mvi_ind(Reg::R4, Reg::R1);
    asm.mvo_ind(Reg::R1, Reg::R5);
    asm.decr(Reg::R0);
    asm.branch(Cond::Bneq, "_vb_gram_loop");

    // AY-3-8914 PSG registers ($01F0..$01FD)
    asm.label("_vb_after_gram");
    asm.pulr(Reg::R4);
    asm.mvii(0x01F0, Reg::R5);
    asm.mvii(14, Reg::R2);
    asm.label("_vb_psg");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R5);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_vb_psg");

    // BACKTAB ($0200..$02EF)
    asm.mvii(BACKTAB_ADDR, Reg::R5);
    asm.mvii(BACKTAB_CARDS as u16, Reg::R2);
    asm.label("_vb_btab");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R5);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_vb_btab");

    asm.clrr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_FRAME_READY);

    asm.label("_vblank_done");
    asm.pulr(Reg::R4);
    asm.pulr(Reg::R3);
    asm.pulr(Reg::R2);
    asm.pulr(Reg::R1);
    asm.pulr(Reg::R0);
    asm.rswd(Reg::R0);
    asm.pulr(Reg::R0);
    asm.pulr(Reg::R5);
    asm.eis();
    asm.pulr(Reg::R7);

    // 5. Shared Wasm AOT Runtime Subroutines
    emit_frame_and_stack_helpers(asm);
    emit_memory_helpers(asm);
    emit_i32_helpers(asm);
    emit_i64_helpers(asm);
}

#[allow(clippy::too_many_lines)]
fn emit_frame_and_stack_helpers(asm: &mut Assembler) {
    // Copy HardwareFrameWords (285 fixed header/PSG/BACKTAB words + `gram_count * 8` active GRAM words)
    // from Wasm byte ptr popped from R4 into unbanked STIC_SHADOW_BASE.
    asm.label("rt_copy_stic_from_vsp");
    asm.pshr(Reg::R5);
    asm.subi(2, Reg::R4);
    asm.pshr(Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvi_ind(Reg::R4, Reg::R1);

    asm.movr(Reg::R0, Reg::R2);
    asm.andi(1, Reg::R2);
    asm.branch(Cond::Bneq, "_stic_copy_unaligned");

    // Fast aligned banked block copy (`R3` = active bank, `R4` = banked src `$8800..=$97FF`, `R5` = shadow dst).
    asm.movr(Reg::R0, Reg::R3);
    asm.swap(ShiftReg::R3, false);
    asm.andi(0x00FF, Reg::R3);
    asm.slr(ShiftReg::R3, true);
    asm.slr(ShiftReg::R3, true);
    asm.slr(ShiftReg::R3, false);
    asm.movr(Reg::R1, Reg::R2);
    asm.andi(0x0007, Reg::R2);
    asm.sll(ShiftReg::R2, true);
    asm.sll(ShiftReg::R2, false);
    asm.addr(Reg::R2, Reg::R3);
    asm.mvo_direct(Reg::R3, CART_RAM_BANK_REG);

    asm.movr(Reg::R0, Reg::R2);
    asm.slr(ShiftReg::R2, false);
    asm.andi(0x0FFF, Reg::R2);
    asm.addi(BANKED_RAM_START, Reg::R2);
    asm.movr(Reg::R2, Reg::R4);
    asm.mvii(STIC_SHADOW_BASE, Reg::R5);
    asm.mvii(285, Reg::R2);

    asm.label("_stic_fast_hdr");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R5);
    asm.cmpi(0x9800, Reg::R4);
    asm.branch(Cond::Bneq, "_stic_fast_hdr_nw");
    asm.incr(Reg::R3);
    asm.andi(0x003F, Reg::R3);
    asm.mvo_direct(Reg::R3, CART_RAM_BANK_REG);
    asm.mvii(BANKED_RAM_START, Reg::R4);
    asm.label("_stic_fast_hdr_nw");
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_stic_fast_hdr");

    asm.mvi_direct(STIC_SHADOW_BASE + 30, Reg::R2);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Beq, "_stic_fast_done");
    asm.cmpi(64, Reg::R2);
    asm.branch(Cond::Ble, "_stic_fast_gcnt");
    asm.mvii(64, Reg::R2);
    asm.label("_stic_fast_gcnt");
    asm.sll(ShiftReg::R2, true);
    asm.sll(ShiftReg::R2, false);

    asm.label("_stic_fast_gram");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R5);
    asm.cmpi(0x9800, Reg::R4);
    asm.branch(Cond::Bneq, "_stic_fast_gram_nw");
    asm.incr(Reg::R3);
    asm.andi(0x003F, Reg::R3);
    asm.mvo_direct(Reg::R3, CART_RAM_BANK_REG);
    asm.mvii(BANKED_RAM_START, Reg::R4);
    asm.label("_stic_fast_gram_nw");
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_stic_fast_gram");

    asm.label("_stic_fast_done");
    asm.pulr(Reg::R4);
    asm.pulr(Reg::R7);

    // Unaligned byte-offset fallback
    asm.label("_stic_copy_unaligned");
    asm.pulr(Reg::R4);
    asm.mvii(STIC_SHADOW_BASE, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP);
    asm.mvii(285, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 1);
    asm.clrr(Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 2);

    asm.label("_stic_copy_loop");
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.mvi_direct(SYS_TMP, Reg::R3);
    asm.mvo_ind(Reg::R2, Reg::R3);
    asm.incr(Reg::R3);
    asm.mvo_direct(Reg::R3, SYS_TMP);
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvi_direct(SYS_TMP + 1, Reg::R2);
    asm.decr(Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 1);
    asm.branch(Cond::Bneq, "_stic_copy_loop");

    asm.mvi_direct(SYS_TMP + 2, Reg::R2);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Bneq, "_stic_unaligned_done");
    asm.mvii(1, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 2);
    asm.mvi_direct(STIC_SHADOW_BASE + 30, Reg::R2);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Beq, "_stic_unaligned_done");
    asm.cmpi(64, Reg::R2);
    asm.branch(Cond::Ble, "_stic_ug_ok");
    asm.mvii(64, Reg::R2);
    asm.label("_stic_ug_ok");
    asm.sll(ShiftReg::R2, true);
    asm.sll(ShiftReg::R2, false);
    asm.mvo_direct(Reg::R2, SYS_TMP + 1);
    asm.branch(Cond::B, "_stic_copy_loop");

    asm.label("_stic_unaligned_done");
    asm.pulr(Reg::R7);

    // `JSR R5, rt_enter_frame; .word param_words; .word total_local_words`
    asm.label("rt_enter_frame");
    asm.mvi_ind(Reg::R5, Reg::R1); // param_words
    asm.mvi_ind(Reg::R5, Reg::R2); // total_local_words
    asm.subr(Reg::R1, Reg::R2); // R2 = extra_local_words
    asm.mvi_direct(SYS_WASM_FP, Reg::R0);
    asm.pshr(Reg::R0); // save caller FP on R6
    asm.mvi_direct(SYS_WASM_LSP, Reg::R3);
    asm.mvo_direct(Reg::R3, SYS_WASM_FP);
    asm.movr(Reg::R3, Reg::R0);
    asm.addr(Reg::R1, Reg::R0);
    asm.addr(Reg::R2, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_WASM_LSP);

    asm.tstr(Reg::R1);
    asm.branch(Cond::Beq, "_enter_zero_locals");
    asm.subr(Reg::R1, Reg::R4);
    asm.pshr(Reg::R4);
    asm.label("_enter_copy_param");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R3);
    asm.incr(Reg::R3);
    asm.decr(Reg::R1);
    asm.branch(Cond::Bneq, "_enter_copy_param");
    asm.pulr(Reg::R4);

    asm.label("_enter_zero_locals");
    asm.tstr(Reg::R2);
    asm.branch(Cond::Beq, "_enter_done");
    asm.clrr(Reg::R0);
    asm.label("_enter_zero_loop");
    asm.mvo_ind(Reg::R0, Reg::R3);
    asm.incr(Reg::R3);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_enter_zero_loop");

    asm.label("_enter_done");
    asm.jr(Reg::R5);

    asm.label("rt_leave_frame");
    asm.mvi_direct(SYS_WASM_FP, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_WASM_LSP);
    asm.pulr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_WASM_FP);
    asm.jr(Reg::R5);

    // `JSR R5, rt_unwind; .word drop_words; .word keep_words`
    asm.label("rt_unwind");
    asm.mvi_ind(Reg::R5, Reg::R1); // drop_words
    asm.mvi_ind(Reg::R5, Reg::R2); // keep_words
    asm.tstr(Reg::R2);
    asm.branch(Cond::Bneq, "_unwind_move");
    asm.subr(Reg::R1, Reg::R4);
    asm.jr(Reg::R5);
    asm.label("_unwind_move");
    asm.movr(Reg::R4, Reg::R3);
    asm.subr(Reg::R2, Reg::R3); // R3 = src
    asm.movr(Reg::R3, Reg::R0);
    asm.subr(Reg::R1, Reg::R0); // R0 = dst
    asm.subr(Reg::R1, Reg::R4); // R4 = final VSP
    asm.pshr(Reg::R4);
    asm.movr(Reg::R3, Reg::R4); // R4 = src (auto-inc)
    asm.movr(Reg::R0, Reg::R3); // R3 = dst
    asm.label("_unwind_loop");
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R3);
    asm.incr(Reg::R3);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_unwind_loop");
    asm.pulr(Reg::R4);
    asm.jr(Reg::R5);

    // Constants
    asm.label("rt_i32_const_zero");
    asm.clrr(Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_i32_const_u16");
    asm.mvi_ind(Reg::R5, Reg::R0);
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_i32_const");
    asm.mvi_ind(Reg::R5, Reg::R0);
    asm.mvi_ind(Reg::R5, Reg::R1);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_i64_const");
    asm.mvi_ind(Reg::R5, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvi_ind(Reg::R5, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvi_ind(Reg::R5, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvi_ind(Reg::R5, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.jr(Reg::R5);

    // Locals (32-bit & 64-bit, plus compact zero-immediate fast slots 0..7)
    for slot in 0..8u16 {
        let off = slot * 2;
        asm.label(format!("rt_lget32_{slot}"));
        asm.mvi_direct(SYS_WASM_FP, Reg::R3);
        if off > 0 {
            asm.addi(off, Reg::R3);
        }
        asm.mvi_ind(Reg::R3, Reg::R0);
        asm.incr(Reg::R3);
        asm.mvi_ind(Reg::R3, Reg::R1);
        asm.mvo_ind(Reg::R0, Reg::R4);
        asm.mvo_ind(Reg::R1, Reg::R4);
        asm.jr(Reg::R5);

        asm.label(format!("rt_lset32_{slot}"));
        asm.mvi_direct(SYS_WASM_FP, Reg::R3);
        if off > 0 {
            asm.addi(off, Reg::R3);
        }
        asm.subi(2, Reg::R4);
        asm.pshr(Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvi_ind(Reg::R4, Reg::R1);
        asm.pulr(Reg::R4);
        asm.mvo_ind(Reg::R0, Reg::R3);
        asm.incr(Reg::R3);
        asm.mvo_ind(Reg::R1, Reg::R3);
        asm.jr(Reg::R5);

        asm.label(format!("rt_ltee32_{slot}"));
        asm.mvi_direct(SYS_WASM_FP, Reg::R3);
        if off > 0 {
            asm.addi(off, Reg::R3);
        }
        asm.pshr(Reg::R4);
        asm.subi(2, Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvi_ind(Reg::R4, Reg::R1);
        asm.pulr(Reg::R4);
        asm.mvo_ind(Reg::R0, Reg::R3);
        asm.incr(Reg::R3);
        asm.mvo_ind(Reg::R1, Reg::R3);
        asm.jr(Reg::R5);
    }

    asm.label("rt_local_get32");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.add_direct(SYS_WASM_FP, Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R0);
    asm.incr(Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R1);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_local_set32");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.add_direct(SYS_WASM_FP, Reg::R3);
    asm.subi(2, Reg::R4);
    asm.pshr(Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvi_ind(Reg::R4, Reg::R1);
    asm.pulr(Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R3);
    asm.incr(Reg::R3);
    asm.mvo_ind(Reg::R1, Reg::R3);
    asm.jr(Reg::R5);

    asm.label("rt_local_tee32");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.add_direct(SYS_WASM_FP, Reg::R3);
    asm.pshr(Reg::R4);
    asm.subi(2, Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvi_ind(Reg::R4, Reg::R1);
    asm.pulr(Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R3);
    asm.incr(Reg::R3);
    asm.mvo_ind(Reg::R1, Reg::R3);
    asm.jr(Reg::R5);

    asm.label("rt_local_get64");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.add_direct(SYS_WASM_FP, Reg::R3);
    for _ in 0..4 {
        asm.mvi_ind(Reg::R3, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R4);
        asm.incr(Reg::R3);
    }
    asm.jr(Reg::R5);

    asm.label("rt_local_set64");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.add_direct(SYS_WASM_FP, Reg::R3);
    asm.subi(4, Reg::R4);
    asm.pshr(Reg::R4);
    for _ in 0..4 {
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R3);
        asm.incr(Reg::R3);
    }
    asm.pulr(Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_local_tee64");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.add_direct(SYS_WASM_FP, Reg::R3);
    asm.pshr(Reg::R4);
    asm.subi(4, Reg::R4);
    for _ in 0..4 {
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R3);
        asm.incr(Reg::R3);
    }
    asm.pulr(Reg::R4);
    asm.jr(Reg::R5);

    // Globals (32-bit & 64-bit)
    asm.label("rt_global_get32");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.addi(WASM_GLOBALS_BASE, Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R0);
    asm.incr(Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R1);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_global_set32");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.addi(WASM_GLOBALS_BASE, Reg::R3);
    asm.subi(2, Reg::R4);
    asm.pshr(Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvi_ind(Reg::R4, Reg::R1);
    asm.pulr(Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R3);
    asm.incr(Reg::R3);
    asm.mvo_ind(Reg::R1, Reg::R3);
    asm.jr(Reg::R5);

    asm.label("rt_global_get64");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.addi(WASM_GLOBALS_BASE, Reg::R3);
    for _ in 0..4 {
        asm.mvi_ind(Reg::R3, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R4);
        asm.incr(Reg::R3);
    }
    asm.jr(Reg::R5);

    asm.label("rt_global_set64");
    asm.mvi_ind(Reg::R5, Reg::R3);
    asm.addi(WASM_GLOBALS_BASE, Reg::R3);
    asm.subi(4, Reg::R4);
    asm.pshr(Reg::R4);
    for _ in 0..4 {
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R3);
        asm.incr(Reg::R3);
    }
    asm.pulr(Reg::R4);
    asm.jr(Reg::R5);

    // Pop i32 condition and set Z=1 iff condition == 0 (for `if` / `br_if`).
    // NOTE: Must return via `PSHR R5 ... PULR R7` (MVI@ preserves S,Z flags; `JR R5` = `MOVR R5, R7` clobbers S,Z!).
    asm.label("rt_pop_test32");
    asm.pshr(Reg::R5);
    asm.subi(2, Reg::R4);
    asm.pshr(Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvi_ind(Reg::R4, Reg::R1);
    asm.pulr(Reg::R4);
    emit_orr_clobber_src(asm, Reg::R1, Reg::R0); // sets Z=1 iff (R0 | R1) == 0!
    asm.pulr(Reg::R7);

    // Select (val1, val2, cond: i32) -> cond != 0 ? val1 : val2
    asm.label("rt_select32");
    asm.subi(2, Reg::R4);
    asm.pshr(Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvi_ind(Reg::R4, Reg::R1);
    asm.pulr(Reg::R4);
    emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
    asm.branch(Cond::Beq, "_sel32_false");
    // True: keep val1 (drop val2)
    asm.subi(2, Reg::R4);
    asm.jr(Reg::R5);
    asm.label("_sel32_false");
    // False: copy val2 over val1
    asm.subi(4, Reg::R4);
    asm.pshr(Reg::R4);
    asm.addi(2, Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvi_ind(Reg::R4, Reg::R1);
    asm.pulr(Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_select64");
    asm.subi(2, Reg::R4);
    asm.pshr(Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0);
    asm.mvi_ind(Reg::R4, Reg::R1);
    asm.pulr(Reg::R4);
    emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
    asm.branch(Cond::Beq, "_sel64_false");
    asm.subi(4, Reg::R4);
    asm.jr(Reg::R5);
    asm.label("_sel64_false");
    asm.subi(8, Reg::R4);
    asm.movr(Reg::R4, Reg::R3); // R3 = &val1
    asm.addi(4, Reg::R4); // R4 = &val2
    for _ in 0..4 {
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R3);
        asm.incr(Reg::R3);
    }
    asm.movr(Reg::R3, Reg::R4);
    asm.jr(Reg::R5);

    // Cross-page `$A000..=$FFFF` call dispatcher (`JSR R5, rt_far_call; .word page; .word addr`).
    asm.label("rt_far_call");
    asm.mvi_ind(Reg::R5, Reg::R0); // target_page
    asm.mvi_ind(Reg::R5, Reg::R1); // target_addr
    asm.label("_far_dispatch");
    asm.cmp_direct(SYS_ROM_PAGE, Reg::R0);
    asm.branch(Cond::Beq, "_far_same_page");
    asm.mvi_direct(SYS_ROM_PAGE, Reg::R2);
    asm.pshr(Reg::R5);
    asm.pshr(Reg::R2);
    asm.mvo_direct(Reg::R0, SYS_ROM_PAGE);
    asm.mvo_direct(Reg::R0, CART_ROM_PAGE_REG);
    asm.jsr(Reg::R5, "_far_same_page");
    asm.pulr(Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_ROM_PAGE);
    asm.mvo_direct(Reg::R2, CART_ROM_PAGE_REG);
    asm.pulr(Reg::R7);
    asm.label("_far_same_page");
    asm.jr(Reg::R1);

    // `call_indirect`: pops `table_idx: i32` from R4, looks up `(page, addr)` in `_wasm_indirect_table`,
    // and dispatches through `_far_dispatch` with R5 holding the caller's return address!
    asm.label("rt_call_indirect");
    asm.subi(2, Reg::R4);
    asm.pshr(Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0); // table_idx_lo
    asm.mvi_ind(Reg::R4, Reg::R1); // table_idx_hi
    asm.pulr(Reg::R4);
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bneq, "_ci_trap");
    asm.mvii_label("_wasm_indirect_table_len", Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R2);
    asm.cmpr(Reg::R2, Reg::R0);
    asm.branch(Cond::Bc, "_ci_trap"); // trap if idx >= len
    asm.sll(ShiftReg::R0, false); // R0 = idx * 2
    asm.mvii_label("_wasm_indirect_table", Reg::R3);
    asm.addr(Reg::R0, Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R0); // target_page
    asm.incr(Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R1); // target_addr
    asm.tstr(Reg::R1);
    asm.branch(Cond::Beq, "_ci_trap");
    asm.branch(Cond::B, "_far_dispatch");
    asm.label("_ci_trap");
    asm.hlt();
}

#[allow(clippy::too_many_lines)]
fn emit_memory_helpers(asm: &mut Assembler) {
    // Low-level byte reader: reads Wasm byte at `(R0=addr_lo, R1=addr_hi)` into `R2` (`0..=255`).
    // Preserves `R0, R1, R4, R5`. Clobbers `R3`.
    asm.label("rt_read_u8_at_r0_r1");
    asm.movr(Reg::R0, Reg::R2);
    asm.swap(ShiftReg::R2, false);
    asm.andi(0x00FF, Reg::R2);
    asm.slr(ShiftReg::R2, true);
    asm.slr(ShiftReg::R2, true);
    asm.slr(ShiftReg::R2, false); // R2 = addr_lo >> 13 (0..7)
    asm.movr(Reg::R1, Reg::R3);
    asm.andi(0x0007, Reg::R3);
    asm.sll(ShiftReg::R3, true);
    asm.sll(ShiftReg::R3, false); // R3 = (addr_hi & 7) << 3
    asm.addr(Reg::R3, Reg::R2); // R2 = bank (0..63)
    asm.mvo_direct(Reg::R2, CART_RAM_BANK_REG);

    asm.movr(Reg::R0, Reg::R3);
    asm.slr(ShiftReg::R3, false);
    asm.andi(0x0FFF, Reg::R3);
    asm.addi(BANKED_RAM_START, Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R2);
    asm.movr(Reg::R0, Reg::R3);
    asm.andi(1, Reg::R3);
    asm.branch(Cond::Beq, "_ru8_even");
    asm.swap(ShiftReg::R2, false);
    asm.label("_ru8_even");
    asm.andi(0x00FF, Reg::R2);
    asm.jr(Reg::R5);

    // Low-level byte writer: writes `(SYS_TMP + 15) & 0xFF` to Wasm byte `(R0=addr_lo, R1=addr_hi)`.
    // Preserves `R0, R1, R4, R5`. Clobbers `R2, R3`.
    asm.label("rt_write_u8_at_r0_r1");
    asm.movr(Reg::R0, Reg::R2);
    asm.swap(ShiftReg::R2, false);
    asm.andi(0x00FF, Reg::R2);
    asm.slr(ShiftReg::R2, true);
    asm.slr(ShiftReg::R2, true);
    asm.slr(ShiftReg::R2, false);
    asm.movr(Reg::R1, Reg::R3);
    asm.andi(0x0007, Reg::R3);
    asm.sll(ShiftReg::R3, true);
    asm.sll(ShiftReg::R3, false);
    asm.addr(Reg::R3, Reg::R2);
    asm.mvo_direct(Reg::R2, CART_RAM_BANK_REG);

    asm.movr(Reg::R0, Reg::R3);
    asm.slr(ShiftReg::R3, false);
    asm.andi(0x0FFF, Reg::R3);
    asm.addi(BANKED_RAM_START, Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R2);
    asm.pshr(Reg::R3);
    asm.movr(Reg::R0, Reg::R3);
    asm.andi(1, Reg::R3);
    asm.branch(Cond::Bneq, "_wu8_odd");
    asm.andi(0xFF00, Reg::R2);
    asm.mvi_direct(SYS_TMP + 15, Reg::R3);
    asm.andi(0x00FF, Reg::R3);
    asm.addr(Reg::R3, Reg::R2);
    asm.pulr(Reg::R3);
    asm.mvo_ind(Reg::R2, Reg::R3);
    asm.jr(Reg::R5);

    asm.label("_wu8_odd");
    asm.andi(0x00FF, Reg::R2);
    asm.mvi_direct(SYS_TMP + 15, Reg::R3);
    asm.andi(0x00FF, Reg::R3);
    asm.swap(ShiftReg::R3, false);
    asm.addr(Reg::R3, Reg::R2);
    asm.pulr(Reg::R3);
    asm.mvo_ind(Reg::R2, Reg::R3);
    asm.jr(Reg::R5);

    // Low-level u16 reader: reads little-endian u16 at `(R0, R1)` into `R2` (fast 1-word path when aligned!).
    // Preserves `R0, R1, R4`.
    asm.label("rt_read_u16_at_r0_r1");
    asm.movr(Reg::R0, Reg::R3);
    asm.andi(1, Reg::R3);
    asm.branch(Cond::Bneq, "_ru16_unaligned");
    asm.movr(Reg::R0, Reg::R2);
    asm.swap(ShiftReg::R2, false);
    asm.andi(0x00FF, Reg::R2);
    asm.slr(ShiftReg::R2, true);
    asm.slr(ShiftReg::R2, true);
    asm.slr(ShiftReg::R2, false);
    asm.movr(Reg::R1, Reg::R3);
    asm.andi(0x0007, Reg::R3);
    asm.sll(ShiftReg::R3, true);
    asm.sll(ShiftReg::R3, false);
    asm.addr(Reg::R3, Reg::R2);
    asm.mvo_direct(Reg::R2, CART_RAM_BANK_REG);
    asm.movr(Reg::R0, Reg::R3);
    asm.slr(ShiftReg::R3, false);
    asm.andi(0x0FFF, Reg::R3);
    asm.addi(BANKED_RAM_START, Reg::R3);
    asm.mvi_ind(Reg::R3, Reg::R2);
    asm.jr(Reg::R5);

    asm.label("_ru16_unaligned");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "rt_read_u8_at_r0_r1");
    asm.mvo_direct(Reg::R2, SYS_TMP + 14);
    asm.pshr(Reg::R0);
    asm.pshr(Reg::R1);
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.jsr(Reg::R5, "rt_read_u8_at_r0_r1");
    asm.swap(ShiftReg::R2, false);
    asm.add_direct(SYS_TMP + 14, Reg::R2);
    asm.pulr(Reg::R1);
    asm.pulr(Reg::R0);
    asm.pulr(Reg::R7);

    // Low-level u16 writer: writes `(SYS_TMP + 14)` as little-endian u16 to `(R0, R1)`. Preserves `R0, R1, R4`.
    asm.label("rt_write_u16_at_r0_r1");
    asm.movr(Reg::R0, Reg::R3);
    asm.andi(1, Reg::R3);
    asm.branch(Cond::Bneq, "_wu16_unaligned");
    asm.movr(Reg::R0, Reg::R2);
    asm.swap(ShiftReg::R2, false);
    asm.andi(0x00FF, Reg::R2);
    asm.slr(ShiftReg::R2, true);
    asm.slr(ShiftReg::R2, true);
    asm.slr(ShiftReg::R2, false);
    asm.movr(Reg::R1, Reg::R3);
    asm.andi(0x0007, Reg::R3);
    asm.sll(ShiftReg::R3, true);
    asm.sll(ShiftReg::R3, false);
    asm.addr(Reg::R3, Reg::R2);
    asm.mvo_direct(Reg::R2, CART_RAM_BANK_REG);
    asm.movr(Reg::R0, Reg::R3);
    asm.slr(ShiftReg::R3, false);
    asm.andi(0x0FFF, Reg::R3);
    asm.addi(BANKED_RAM_START, Reg::R3);
    asm.mvi_direct(SYS_TMP + 14, Reg::R2);
    asm.mvo_ind(Reg::R2, Reg::R3);
    asm.jr(Reg::R5);

    asm.label("_wu16_unaligned");
    asm.pshr(Reg::R5);
    asm.mvi_direct(SYS_TMP + 14, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 15);
    asm.jsr(Reg::R5, "rt_write_u8_at_r0_r1");
    asm.pshr(Reg::R0);
    asm.pshr(Reg::R1);
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvi_direct(SYS_TMP + 14, Reg::R2);
    asm.swap(ShiftReg::R2, false);
    asm.mvo_direct(Reg::R2, SYS_TMP + 15);
    asm.jsr(Reg::R5, "rt_write_u8_at_r0_r1");
    asm.pulr(Reg::R1);
    asm.pulr(Reg::R0);
    asm.pulr(Reg::R7);

    // Helper: pops base_addr i32 from R4 and adds inline 32-bit offset `[R5++], [R5++]` -> `(R0, R1)`.
    // Note: called via `JSR R2`? CP1610 JSR supports R4, R5, R6! So callers save R5 on R6, read `[R5++]` directly:
    let emit_pop_ea = |asm: &mut Assembler| {
        asm.mvi_ind(Reg::R5, Reg::R2); // off_lo
        asm.mvi_ind(Reg::R5, Reg::R3); // off_hi
        asm.pshr(Reg::R5);
        asm.subi(2, Reg::R4);
        asm.pshr(Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvi_ind(Reg::R4, Reg::R1);
        asm.pulr(Reg::R4);
        asm.addr(Reg::R2, Reg::R0);
        asm.adcr(Reg::R1);
        asm.addr(Reg::R3, Reg::R1);
    };

    let emit_pop_ea_zero = |asm: &mut Assembler| {
        asm.pshr(Reg::R5);
        asm.subi(2, Reg::R4);
        asm.pshr(Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvi_ind(Reg::R4, Reg::R1);
        asm.pulr(Reg::R4);
    };

    // --- Wasm Load Helpers (with zero-offset `_z` fast entrypoints) ---
    asm.label("rt_i32_load8_u_z");
    emit_pop_ea_zero(asm);
    asm.branch(Cond::B, "_body_i32_l8u");
    asm.label("rt_i32_load8_u");
    emit_pop_ea(asm);
    asm.label("_body_i32_l8u");
    asm.jsr(Reg::R5, "rt_read_u8_at_r0_r1");
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i32_load8_s_z");
    emit_pop_ea_zero(asm);
    asm.branch(Cond::B, "_body_i32_l8s");
    asm.label("rt_i32_load8_s");
    emit_pop_ea(asm);
    asm.label("_body_i32_l8s");
    asm.jsr(Reg::R5, "rt_read_u8_at_r0_r1");
    asm.clrr(Reg::R1);
    asm.cmpi(0x0080, Reg::R2);
    asm.branch(Cond::Bnc, "_l8s_pos");
    asm.ori_ff00_r2();
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_l8s_pos");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i32_load16_u_z");
    emit_pop_ea_zero(asm);
    asm.branch(Cond::B, "_body_i32_l16u");
    asm.label("rt_i32_load16_u");
    emit_pop_ea(asm);
    asm.label("_body_i32_l16u");
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i32_load16_s_z");
    emit_pop_ea_zero(asm);
    asm.branch(Cond::B, "_body_i32_l16s");
    asm.label("rt_i32_load16_s");
    emit_pop_ea(asm);
    asm.label("_body_i32_l16s");
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.clrr(Reg::R1);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Bpl, "_l16s_pos");
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_l16s_pos");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i32_load_z");
    emit_pop_ea_zero(asm);
    asm.branch(Cond::B, "_body_i32_load");
    asm.label("rt_i32_load");
    emit_pop_ea(asm);
    asm.label("_body_i32_load");
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_load8_u");
    emit_pop_ea(asm);
    asm.jsr(Reg::R5, "rt_read_u8_at_r0_r1");
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_load8_s");
    emit_pop_ea(asm);
    asm.jsr(Reg::R5, "rt_read_u8_at_r0_r1");
    asm.clrr(Reg::R1);
    asm.cmpi(0x0080, Reg::R2);
    asm.branch(Cond::Bnc, "_l64_8s_pos");
    asm.ori_ff00_r2();
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_l64_8s_pos");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_load16_u");
    emit_pop_ea(asm);
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_load16_s");
    emit_pop_ea(asm);
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.clrr(Reg::R1);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Bpl, "_l64_16s_pos");
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_l64_16s_pos");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_load32_u");
    emit_pop_ea(asm);
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_load32_s");
    emit_pop_ea(asm);
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.clrr(Reg::R1);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Bpl, "_l64_32s_pos");
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_l64_32s_pos");
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_load");
    emit_pop_ea(asm);
    for step in 0..4 {
        asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
        asm.mvo_ind(Reg::R2, Reg::R4);
        if step < 3 {
            asm.addi(2, Reg::R0);
            asm.adcr(Reg::R1);
        }
    }
    asm.pulr(Reg::R7);

    // --- Wasm Store Helpers (stack has [addr: i32, val: i32/i64], followed by `.word off_lo; .word off_hi`) ---
    let emit_pop_store32_ea = |asm: &mut Assembler| {
        asm.mvi_ind(Reg::R5, Reg::R2); // off_lo
        asm.mvi_ind(Reg::R5, Reg::R3); // off_hi
        asm.pshr(Reg::R5);
        asm.subi(4, Reg::R4);
        asm.pshr(Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0); // base_lo
        asm.mvi_ind(Reg::R4, Reg::R1); // base_hi
        asm.addr(Reg::R2, Reg::R0);
        asm.adcr(Reg::R1);
        asm.addr(Reg::R3, Reg::R1);
        asm.mvi_ind(Reg::R4, Reg::R2); // val_lo
        asm.mvo_direct(Reg::R2, SYS_TMP + 10);
        asm.mvi_ind(Reg::R4, Reg::R2); // val_hi
        asm.mvo_direct(Reg::R2, SYS_TMP + 11);
        asm.pulr(Reg::R4);
    };

    let emit_pop_store32_ea_zero = |asm: &mut Assembler| {
        asm.pshr(Reg::R5);
        asm.subi(4, Reg::R4);
        asm.pshr(Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvi_ind(Reg::R4, Reg::R1);
        asm.mvi_ind(Reg::R4, Reg::R2);
        asm.mvo_direct(Reg::R2, SYS_TMP + 10);
        asm.mvi_ind(Reg::R4, Reg::R2);
        asm.mvo_direct(Reg::R2, SYS_TMP + 11);
        asm.pulr(Reg::R4);
    };

    asm.label("rt_i32_store8_z");
    emit_pop_store32_ea_zero(asm);
    asm.branch(Cond::B, "_body_i32_st8");
    asm.label("rt_i32_store8");
    emit_pop_store32_ea(asm);
    asm.label("_body_i32_st8");
    asm.mvi_direct(SYS_TMP + 10, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 15);
    asm.jsr(Reg::R5, "rt_write_u8_at_r0_r1");
    asm.pulr(Reg::R7);

    asm.label("rt_i32_store16_z");
    emit_pop_store32_ea_zero(asm);
    asm.branch(Cond::B, "_body_i32_st16");
    asm.label("rt_i32_store16");
    emit_pop_store32_ea(asm);
    asm.label("_body_i32_st16");
    asm.mvi_direct(SYS_TMP + 10, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 14);
    asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
    asm.pulr(Reg::R7);

    asm.label("rt_i32_store_z");
    emit_pop_store32_ea_zero(asm);
    asm.branch(Cond::B, "_body_i32_st");
    asm.label("rt_i32_store");
    emit_pop_store32_ea(asm);
    asm.label("_body_i32_st");
    asm.mvi_direct(SYS_TMP + 10, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 14);
    asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvi_direct(SYS_TMP + 11, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 14);
    asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
    asm.pulr(Reg::R7);

    let emit_pop_store64_ea = |asm: &mut Assembler| {
        asm.mvi_ind(Reg::R5, Reg::R2);
        asm.mvi_ind(Reg::R5, Reg::R3);
        asm.pshr(Reg::R5);
        asm.subi(6, Reg::R4);
        asm.pshr(Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvi_ind(Reg::R4, Reg::R1);
        asm.addr(Reg::R2, Reg::R0);
        asm.adcr(Reg::R1);
        asm.addr(Reg::R3, Reg::R1);
        for k in 0..4u16 {
            asm.mvi_ind(Reg::R4, Reg::R2);
            asm.mvo_direct(Reg::R2, SYS_TMP + 10 + k);
        }
        asm.pulr(Reg::R4);
    };

    asm.label("rt_i64_store8");
    emit_pop_store64_ea(asm);
    asm.mvi_direct(SYS_TMP + 10, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 15);
    asm.jsr(Reg::R5, "rt_write_u8_at_r0_r1");
    asm.pulr(Reg::R7);

    asm.label("rt_i64_store16");
    emit_pop_store64_ea(asm);
    asm.mvi_direct(SYS_TMP + 10, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 14);
    asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
    asm.pulr(Reg::R7);

    asm.label("rt_i64_store32");
    emit_pop_store64_ea(asm);
    asm.mvi_direct(SYS_TMP + 10, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 14);
    asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvi_direct(SYS_TMP + 11, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 14);
    asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
    asm.pulr(Reg::R7);

    asm.label("rt_i64_store");
    emit_pop_store64_ea(asm);
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + 10 + k, Reg::R2);
        asm.mvo_direct(Reg::R2, SYS_TMP + 14);
        asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
        if k < 3 {
            asm.addi(2, Reg::R0);
            asm.adcr(Reg::R1);
        }
    }
    asm.pulr(Reg::R7);

    // `memory.size` & `memory.grow` (up to 8 Wasm 64 KiB pages = 512 KiB)
    asm.label("rt_memory_size");
    asm.mvi_direct(SYS_MEM_PAGES, Reg::R0);
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_memory_grow");
    asm.subi(2, Reg::R4);
    asm.pshr(Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R0); // delta_lo
    asm.mvi_ind(Reg::R4, Reg::R1); // delta_hi
    asm.pulr(Reg::R4);
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bneq, "_mg_fail");
    asm.mvi_direct(SYS_MEM_PAGES, Reg::R2); // old_pages
    asm.movr(Reg::R2, Reg::R3);
    asm.addr(Reg::R0, Reg::R3);
    asm.cmpi(8, Reg::R3);
    asm.branch(Cond::Bgt, "_mg_fail");
    asm.mvo_direct(Reg::R3, SYS_MEM_PAGES);
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.jr(Reg::R5);
    asm.label("_mg_fail");
    asm.mvii(0xFFFF, Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.jr(Reg::R5);

    // `memory.fill` (dst: i32, val: i32, len: i32) with 16-bit word fast loop!
    asm.label("rt_memory_fill");
    asm.pshr(Reg::R5);
    asm.subi(6, Reg::R4);
    asm.pshr(Reg::R4);
    for slot in 0..6u16 {
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + slot); // 0..1=dst, 2..3=val, 4..5=len
    }
    asm.pulr(Reg::R4);
    asm.mvi_direct(SYS_TMP + 2, Reg::R2);
    asm.andi(0x00FF, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 15);
    asm.movr(Reg::R2, Reg::R3);
    asm.swap(ShiftReg::R3, false);
    asm.addr(Reg::R3, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 14); // (b << 8) | b for aligned 16-bit stores!

    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.mvi_direct(SYS_TMP + 1, Reg::R1);
    asm.label("_mfill_loop");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    emit_orr_clobber_src(asm, Reg::R3, Reg::R2);
    asm.branch(Cond::Beq, "_mfill_done");

    // If aligned ((R0 & 1) == 0) and len >= 2, write 2 bytes at once!
    asm.movr(Reg::R0, Reg::R2);
    asm.andi(1, Reg::R2);
    asm.branch(Cond::Bneq, "_mfill_byte");
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.tstr(Reg::R3);
    asm.branch(Cond::Bneq, "_mfill_word");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.cmpi(2, Reg::R2);
    asm.branch(Cond::Bnc, "_mfill_byte");

    asm.label("_mfill_word");
    asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.subi(2, Reg::R2);
    asm.adcr(Reg::R3);
    asm.decr(Reg::R3);
    asm.mvo_direct(Reg::R2, SYS_TMP + 4);
    asm.mvo_direct(Reg::R3, SYS_TMP + 5);
    asm.branch(Cond::B, "_mfill_loop");

    asm.label("_mfill_byte");
    asm.jsr(Reg::R5, "rt_write_u8_at_r0_r1");
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.subi(1, Reg::R2);
    asm.adcr(Reg::R3);
    asm.decr(Reg::R3);
    asm.mvo_direct(Reg::R2, SYS_TMP + 4);
    asm.mvo_direct(Reg::R3, SYS_TMP + 5);
    asm.branch(Cond::B, "_mfill_loop");
    asm.label("_mfill_done");
    asm.pulr(Reg::R7);

    // `memory.copy` (dst: i32, src: i32, len: i32) with overlapping memmove semantics!
    asm.label("rt_memory_copy");
    asm.pshr(Reg::R5);
    asm.subi(6, Reg::R4);
    asm.pshr(Reg::R4);
    for slot in 0..6u16 {
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + slot); // 0..1=dst, 2..3=src, 4..5=len
    }
    asm.pulr(Reg::R4);
    // Check len == 0
    asm.mvi_direct(SYS_TMP + 4, Reg::R0);
    asm.mvi_direct(SYS_TMP + 5, Reg::R1);
    emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
    asm.branch(Cond::Beq, "_mcopy_done");

    // Compare dst (TMP+0..1) vs src (TMP+2..3): if dst > src, copy backward!
    asm.mvi_direct(SYS_TMP + 1, Reg::R1);
    asm.cmp_direct(SYS_TMP + 3, Reg::R1);
    asm.branch(Cond::Bnc, "_mcopy_fwd"); // dst_hi < src_hi -> fwd
    asm.branch(Cond::Bneq, "_mcopy_bwd"); // dst_hi > src_hi -> bwd
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.cmp_direct(SYS_TMP + 2, Reg::R0);
    asm.branch(Cond::Beq, "_mcopy_done");
    asm.branch(Cond::Bc, "_mcopy_bwd"); // dst_lo > src_lo -> bwd

    // Forward copy loop (16-bit word fast path when len >= 2!)
    asm.label("_mcopy_fwd");
    asm.mvi_direct(SYS_TMP + 4, Reg::R0);
    asm.mvi_direct(SYS_TMP + 5, Reg::R1);
    emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
    asm.branch(Cond::Beq, "_mcopy_done");

    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.tstr(Reg::R3);
    asm.branch(Cond::Bneq, "_mcopy_fwd_word");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.cmpi(2, Reg::R2);
    asm.branch(Cond::Bnc, "_mcopy_fwd_byte");

    asm.label("_mcopy_fwd_word");
    asm.mvi_direct(SYS_TMP + 2, Reg::R0);
    asm.mvi_direct(SYS_TMP + 3, Reg::R1);
    asm.jsr(Reg::R5, "rt_read_u16_at_r0_r1");
    asm.mvo_direct(Reg::R2, SYS_TMP + 14);
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP + 2);
    asm.mvo_direct(Reg::R1, SYS_TMP + 3);

    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.mvi_direct(SYS_TMP + 1, Reg::R1);
    asm.jsr(Reg::R5, "rt_write_u16_at_r0_r1");
    asm.addi(2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);

    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.subi(2, Reg::R2);
    asm.adcr(Reg::R3);
    asm.decr(Reg::R3);
    asm.mvo_direct(Reg::R2, SYS_TMP + 4);
    asm.mvo_direct(Reg::R3, SYS_TMP + 5);
    asm.branch(Cond::B, "_mcopy_fwd");

    asm.label("_mcopy_fwd_byte");
    asm.mvi_direct(SYS_TMP + 2, Reg::R0);
    asm.mvi_direct(SYS_TMP + 3, Reg::R1);
    asm.jsr(Reg::R5, "rt_read_u8_at_r0_r1");
    asm.mvo_direct(Reg::R2, SYS_TMP + 15);
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP + 2);
    asm.mvo_direct(Reg::R1, SYS_TMP + 3);

    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.mvi_direct(SYS_TMP + 1, Reg::R1);
    asm.jsr(Reg::R5, "rt_write_u8_at_r0_r1");
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);

    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.subi(1, Reg::R2);
    asm.adcr(Reg::R3);
    asm.decr(Reg::R3);
    asm.mvo_direct(Reg::R2, SYS_TMP + 4);
    asm.mvo_direct(Reg::R3, SYS_TMP + 5);
    asm.branch(Cond::B, "_mcopy_fwd");

    // Backward copy: start at dst + len, src + len and pre-decrement each iteration!
    asm.label("_mcopy_bwd");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.mvi_direct(SYS_TMP + 1, Reg::R1);
    asm.addr(Reg::R2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.addr(Reg::R3, Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);

    asm.mvi_direct(SYS_TMP + 2, Reg::R0);
    asm.mvi_direct(SYS_TMP + 3, Reg::R1);
    asm.addr(Reg::R2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.addr(Reg::R3, Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP + 2);
    asm.mvo_direct(Reg::R1, SYS_TMP + 3);

    asm.label("_mcopy_bwd_loop");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    emit_orr_clobber_src(asm, Reg::R3, Reg::R2);
    asm.branch(Cond::Beq, "_mcopy_done");

    asm.mvi_direct(SYS_TMP + 2, Reg::R0);
    asm.mvi_direct(SYS_TMP + 3, Reg::R1);
    asm.subi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.decr(Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP + 2);
    asm.mvo_direct(Reg::R1, SYS_TMP + 3);
    asm.jsr(Reg::R5, "rt_read_u8_at_r0_r1");
    asm.mvo_direct(Reg::R2, SYS_TMP + 15);

    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.mvi_direct(SYS_TMP + 1, Reg::R1);
    asm.subi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.decr(Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);
    asm.jsr(Reg::R5, "rt_write_u8_at_r0_r1");

    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.subi(1, Reg::R2);
    asm.adcr(Reg::R3);
    asm.decr(Reg::R3);
    asm.mvo_direct(Reg::R2, SYS_TMP + 4);
    asm.mvo_direct(Reg::R3, SYS_TMP + 5);
    asm.branch(Cond::B, "_mcopy_bwd_loop");

    asm.label("_mcopy_done");
    asm.pulr(Reg::R7);
}

#[allow(clippy::too_many_lines)]
fn emit_i32_helpers(asm: &mut Assembler) {
    let pop2 = |asm: &mut Assembler| {
        asm.subi(4, Reg::R4);
        asm.pshr(Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0); // a_lo
        asm.mvi_ind(Reg::R4, Reg::R1); // a_hi
        asm.mvi_ind(Reg::R4, Reg::R2); // b_lo
        asm.mvi_ind(Reg::R4, Reg::R3); // b_hi
        asm.pulr(Reg::R4);
    };
    let pop1 = |asm: &mut Assembler| {
        asm.subi(2, Reg::R4);
        asm.pshr(Reg::R4);
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvi_ind(Reg::R4, Reg::R1);
        asm.pulr(Reg::R4);
    };
    let push_r0_r1 = |asm: &mut Assembler| {
        asm.mvo_ind(Reg::R0, Reg::R4);
        asm.mvo_ind(Reg::R1, Reg::R4);
        asm.jr(Reg::R5);
    };

    // Arithmetic & Bitwise
    asm.label("rt_i32_add");
    pop2(asm);
    asm.addr(Reg::R2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.addr(Reg::R3, Reg::R1);
    push_r0_r1(asm);

    asm.label("rt_i32_sub");
    pop2(asm);
    asm.subr(Reg::R2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.decr(Reg::R1);
    asm.subr(Reg::R3, Reg::R1);
    push_r0_r1(asm);

    asm.label("rt_i32_and");
    pop2(asm);
    asm.andr(Reg::R2, Reg::R0);
    asm.andr(Reg::R3, Reg::R1);
    push_r0_r1(asm);

    asm.label("rt_i32_or");
    pop2(asm);
    emit_orr_clobber_src(asm, Reg::R2, Reg::R0);
    emit_orr_clobber_src(asm, Reg::R3, Reg::R1);
    push_r0_r1(asm);

    asm.label("rt_i32_xor");
    pop2(asm);
    asm.xorr(Reg::R2, Reg::R0);
    asm.xorr(Reg::R3, Reg::R1);
    push_r0_r1(asm);

    // 32-bit Shift & Rotate (`count = b_lo & 31`)
    asm.label("rt_i32_shl");
    pop2(asm);
    asm.andi(31, Reg::R2);
    asm.branch(Cond::Beq, "_i32_shl_done");
    asm.label("_i32_shl_loop");
    asm.sll(ShiftReg::R1, false);
    asm.sllc(ShiftReg::R0, false);
    asm.adcr(Reg::R1);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_i32_shl_loop");
    asm.label("_i32_shl_done");
    push_r0_r1(asm);

    asm.label("rt_i32_shr_u");
    pop2(asm);
    asm.andi(31, Reg::R2);
    asm.branch(Cond::Beq, "_i32_shru_done");
    asm.label("_i32_shru_loop");
    // Logical shift right 32-bit: shift R1 right into carry (bit 0 -> C, 0 -> bit 15), then RRC R0!
    asm.clrr(Reg::R3);
    asm.cmpr(Reg::R3, Reg::R3); // C=1; wait -> use SARC after clearing bit 15? No, R1 bit 15 might be 1!
    // Cleanest 32-bit logical right shift by 1:
    // Save R1 & 1, SLR R1, SLR R0, if bit 0 was 1 set 0x8000 on R0!
    asm.movr(Reg::R1, Reg::R3);
    asm.slr(ShiftReg::R1, false);
    asm.slr(ShiftReg::R0, false);
    asm.andi(1, Reg::R3);
    asm.branch(Cond::Beq, "_i32_shru_next");
    asm.addi(0x8000, Reg::R0);
    asm.label("_i32_shru_next");
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_i32_shru_loop");
    asm.label("_i32_shru_done");
    push_r0_r1(asm);

    asm.label("rt_i32_shr_s");
    pop2(asm);
    asm.andi(31, Reg::R2);
    asm.branch(Cond::Beq, "_i32_shrs_done");
    asm.label("_i32_shrs_loop");
    asm.sarc(ShiftReg::R1, false);
    asm.rrc(ShiftReg::R0, false);
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_i32_shrs_loop");
    asm.label("_i32_shrs_done");
    push_r0_r1(asm);

    asm.label("rt_i32_rotl");
    pop2(asm);
    asm.andi(31, Reg::R2);
    asm.branch(Cond::Beq, "_i32_rotl_done");
    asm.label("_i32_rotl_loop");
    asm.movr(Reg::R1, Reg::R3);
    asm.sll(ShiftReg::R1, false);
    asm.sllc(ShiftReg::R0, false);
    asm.adcr(Reg::R1);
    asm.tstr(Reg::R3);
    asm.branch(Cond::Bpl, "_i32_rotl_next");
    asm.incr(Reg::R0);
    asm.label("_i32_rotl_next");
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_i32_rotl_loop");
    asm.label("_i32_rotl_done");
    push_r0_r1(asm);

    asm.label("rt_i32_rotr");
    pop2(asm);
    asm.andi(31, Reg::R2);
    asm.branch(Cond::Beq, "_i32_rotr_done");
    asm.movr(Reg::R2, Reg::R3);
    asm.mvii(32, Reg::R2);
    asm.subr(Reg::R3, Reg::R2);
    asm.branch(Cond::B, "_i32_rotl_loop");
    asm.label("_i32_rotr_done");
    push_r0_r1(asm);

    // 32-bit Multiply (`(a_lo, a_hi) * (b_lo, b_hi)` -> low 32 bits)
    asm.label("rt_i32_mul");
    pop2(asm);
    asm.mvo_direct(Reg::R0, SYS_TMP); // mcand_lo
    asm.mvo_direct(Reg::R1, SYS_TMP + 1); // mcand_hi
    asm.mvo_direct(Reg::R2, SYS_TMP + 2); // mult_lo
    asm.mvo_direct(Reg::R3, SYS_TMP + 3); // mult_hi
    asm.clrr(Reg::R0); // prod_lo
    asm.clrr(Reg::R1); // prod_hi
    asm.mvii(32, Reg::R3);
    asm.mvo_direct(Reg::R3, SYS_TMP + 4);
    asm.label("_i32_mul_loop");
    asm.mvi_direct(SYS_TMP + 2, Reg::R2);
    asm.andi(1, Reg::R2);
    asm.branch(Cond::Beq, "_i32_mul_shift");
    asm.add_direct(SYS_TMP, Reg::R0);
    asm.adcr(Reg::R1);
    asm.add_direct(SYS_TMP + 1, Reg::R1);
    asm.label("_i32_mul_shift");
    // mcand <<= 1
    asm.mvi_direct(SYS_TMP, Reg::R2);
    asm.mvi_direct(SYS_TMP + 1, Reg::R3);
    asm.sll(ShiftReg::R3, false);
    asm.sllc(ShiftReg::R2, false);
    asm.adcr(Reg::R3);
    asm.mvo_direct(Reg::R2, SYS_TMP);
    asm.mvo_direct(Reg::R3, SYS_TMP + 1);
    // mult >>= 1
    asm.mvi_direct(SYS_TMP + 2, Reg::R2);
    asm.mvi_direct(SYS_TMP + 3, Reg::R3);
    asm.slr(ShiftReg::R2, false);
    asm.sarc(ShiftReg::R3, false);
    asm.branch(Cond::Bnc, "_i32_mul_nc");
    asm.addi(0x8000, Reg::R2);
    asm.label("_i32_mul_nc");
    asm.andi(0x7FFF, Reg::R3);
    asm.mvo_direct(Reg::R2, SYS_TMP + 2);
    asm.mvo_direct(Reg::R3, SYS_TMP + 3);

    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.decr(Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 4);
    asm.branch(Cond::Bneq, "_i32_mul_loop");
    push_r0_r1(asm);

    // 32-bit Unsigned Division Core (`SYS_TMP+0..1` dividend / `SYS_TMP+2..3` divisor -> `SYS_TMP+4..5` quot, `R0..R1` rem)
    asm.label("_udivrem32");
    asm.mvi_direct(SYS_TMP + 2, Reg::R0);
    asm.mvi_direct(SYS_TMP + 3, Reg::R1);
    emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
    asm.branch(Cond::Bneq, "_udiv32_ok");
    asm.hlt(); // division by zero trap
    asm.label("_udiv32_ok");
    asm.clrr(Reg::R0); // rem_lo
    asm.clrr(Reg::R1); // rem_hi
    asm.mvo_direct(Reg::R0, SYS_TMP + 4); // quot_lo
    asm.mvo_direct(Reg::R0, SYS_TMP + 5); // quot_hi
    asm.mvii(32, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 6);

    asm.label("_udiv32_loop");
    // Shift dividend (TMP+0..1) left by 1 into top bit, and shift rem (R0..R1) left by 1 + that bit!
    asm.mvi_direct(SYS_TMP, Reg::R2);
    asm.mvi_direct(SYS_TMP + 1, Reg::R3);
    asm.sllc(ShiftReg::R2, false);
    asm.rlc(ShiftReg::R3, false); // C = old bit 31 of dividend!
    asm.mvo_direct(Reg::R2, SYS_TMP);
    asm.mvo_direct(Reg::R3, SYS_TMP + 1);
    asm.rlc(ShiftReg::R0, false);
    asm.rlc(ShiftReg::R1, false); // rem = (rem << 1) | dividend_msb!

    // quot <<= 1
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.mvi_direct(SYS_TMP + 5, Reg::R3);
    asm.sllc(ShiftReg::R2, false);
    asm.rlc(ShiftReg::R3, false);
    asm.mvo_direct(Reg::R2, SYS_TMP + 4);
    asm.mvo_direct(Reg::R3, SYS_TMP + 5);

    // Compare rem (R0..R1) >= divisor (TMP+2..3)
    asm.cmp_direct(SYS_TMP + 3, Reg::R1);
    asm.branch(Cond::Bnc, "_udiv32_next"); // rem_hi < div_hi
    asm.branch(Cond::Bneq, "_udiv32_sub"); // rem_hi > div_hi
    asm.cmp_direct(SYS_TMP + 2, Reg::R0);
    asm.branch(Cond::Bnc, "_udiv32_next"); // rem_lo < div_lo

    asm.label("_udiv32_sub");
    asm.sub_direct(SYS_TMP + 2, Reg::R0);
    asm.adcr(Reg::R1);
    asm.decr(Reg::R1);
    asm.sub_direct(SYS_TMP + 3, Reg::R1);
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.incr(Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 4);

    asm.label("_udiv32_next");
    asm.mvi_direct(SYS_TMP + 6, Reg::R2);
    asm.decr(Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 6);
    asm.branch(Cond::Bneq, "_udiv32_loop");
    asm.jr(Reg::R5);

    asm.label("rt_i32_div_u");
    pop2(asm);
    asm.pshr(Reg::R5);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);
    asm.mvo_direct(Reg::R2, SYS_TMP + 2);
    asm.mvo_direct(Reg::R3, SYS_TMP + 3);
    asm.jsr(Reg::R5, "_udivrem32");
    asm.mvi_direct(SYS_TMP + 4, Reg::R0);
    asm.mvi_direct(SYS_TMP + 5, Reg::R1);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i32_rem_u");
    pop2(asm);
    asm.pshr(Reg::R5);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);
    asm.mvo_direct(Reg::R2, SYS_TMP + 2);
    asm.mvo_direct(Reg::R3, SYS_TMP + 3);
    asm.jsr(Reg::R5, "_udivrem32");
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    // Signed division & remainder helper: prepares |a|, |b|, stores sign_quot in TMP+7, sign_rem in TMP+8.
    asm.label("_sdiv_prep32");
    asm.clrr(Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 7);
    asm.mvo_direct(Reg::R2, SYS_TMP + 8);
    asm.mvi_direct(SYS_TMP + 1, Reg::R1);
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bpl, "_sdiv_b_check");
    asm.mvii(1, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 7);
    asm.mvo_direct(Reg::R2, SYS_TMP + 8);
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.comr(Reg::R0);
    asm.comr(Reg::R1);
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);

    asm.label("_sdiv_b_check");
    asm.mvi_direct(SYS_TMP + 3, Reg::R1);
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bpl, "_sdiv_prep_done");
    asm.mvi_direct(SYS_TMP + 7, Reg::R2);
    asm.xori(1, Reg::R2);
    asm.mvo_direct(Reg::R2, SYS_TMP + 7);
    asm.mvi_direct(SYS_TMP + 2, Reg::R0);
    asm.comr(Reg::R0);
    asm.comr(Reg::R1);
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.mvo_direct(Reg::R0, SYS_TMP + 2);
    asm.mvo_direct(Reg::R1, SYS_TMP + 3);
    asm.label("_sdiv_prep_done");
    asm.jr(Reg::R5);

    asm.label("rt_i32_div_s");
    pop2(asm);
    asm.pshr(Reg::R5);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);
    asm.mvo_direct(Reg::R2, SYS_TMP + 2);
    asm.mvo_direct(Reg::R3, SYS_TMP + 3);
    asm.jsr(Reg::R5, "_sdiv_prep32");
    asm.jsr(Reg::R5, "_udivrem32");
    asm.mvi_direct(SYS_TMP + 4, Reg::R0);
    asm.mvi_direct(SYS_TMP + 5, Reg::R1);
    asm.mvi_direct(SYS_TMP + 7, Reg::R2);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Beq, "_sdiv32_out");
    asm.comr(Reg::R0);
    asm.comr(Reg::R1);
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.label("_sdiv32_out");
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i32_rem_s");
    pop2(asm);
    asm.pshr(Reg::R5);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.mvo_direct(Reg::R1, SYS_TMP + 1);
    asm.mvo_direct(Reg::R2, SYS_TMP + 2);
    asm.mvo_direct(Reg::R3, SYS_TMP + 3);
    asm.jsr(Reg::R5, "_sdiv_prep32");
    asm.jsr(Reg::R5, "_udivrem32");
    asm.mvi_direct(SYS_TMP + 8, Reg::R2);
    asm.tstr(Reg::R2);
    asm.branch(Cond::Beq, "_srem32_out");
    asm.comr(Reg::R0);
    asm.comr(Reg::R1);
    asm.addi(1, Reg::R0);
    asm.adcr(Reg::R1);
    asm.label("_srem32_out");
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    // Unary bit counts & sign-extensions
    asm.label("rt_i32_clz");
    pop1(asm);
    asm.clrr(Reg::R2);
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bneq, "_clz32_hi");
    asm.tstr(Reg::R0);
    asm.branch(Cond::Bneq, "_clz32_lo");
    asm.mvii(32, Reg::R0);
    asm.clrr(Reg::R1);
    push_r0_r1(asm);
    asm.label("_clz32_lo");
    asm.mvii(16, Reg::R2);
    asm.movr(Reg::R0, Reg::R1);
    asm.label("_clz32_hi");
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bmi, "_clz32_done");
    asm.sll(ShiftReg::R1, false);
    asm.incr(Reg::R2);
    asm.branch(Cond::B, "_clz32_hi");
    asm.label("_clz32_done");
    asm.movr(Reg::R2, Reg::R0);
    asm.clrr(Reg::R1);
    push_r0_r1(asm);

    asm.label("rt_i32_ctz");
    pop1(asm);
    asm.clrr(Reg::R2);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Bneq, "_ctz32_scan");
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bneq, "_ctz32_from_hi");
    asm.mvii(32, Reg::R0);
    asm.clrr(Reg::R1);
    push_r0_r1(asm);
    asm.label("_ctz32_from_hi");
    asm.mvii(16, Reg::R2);
    asm.movr(Reg::R1, Reg::R0);
    asm.label("_ctz32_scan");
    asm.movr(Reg::R0, Reg::R3);
    asm.andi(1, Reg::R3);
    asm.branch(Cond::Bneq, "_ctz32_done");
    asm.slr(ShiftReg::R0, false);
    asm.incr(Reg::R2);
    asm.branch(Cond::B, "_ctz32_scan");
    asm.label("_ctz32_done");
    asm.movr(Reg::R2, Reg::R0);
    asm.clrr(Reg::R1);
    push_r0_r1(asm);

    asm.label("rt_i32_popcnt");
    pop1(asm);
    asm.clrr(Reg::R2);
    for reg in [ShiftReg::R0, ShiftReg::R1] {
        let lbl_loop = if reg == ShiftReg::R0 {
            "_pc32_l0"
        } else {
            "_pc32_l1"
        };
        let lbl_done = if reg == ShiftReg::R0 {
            "_pc32_d0"
        } else {
            "_pc32_d1"
        };
        asm.label(lbl_loop);
        asm.tstr(reg.to_reg());
        asm.branch(Cond::Beq, lbl_done);
        asm.movr(reg.to_reg(), Reg::R3);
        asm.andi(1, Reg::R3);
        asm.addr(Reg::R3, Reg::R2);
        asm.slr(reg, false);
        asm.branch(Cond::B, lbl_loop);
        asm.label(lbl_done);
    }
    asm.movr(Reg::R2, Reg::R0);
    asm.clrr(Reg::R1);
    push_r0_r1(asm);

    asm.label("rt_i32_extend8_s");
    pop1(asm);
    asm.andi(0x00FF, Reg::R0);
    asm.clrr(Reg::R1);
    asm.cmpi(0x0080, Reg::R0);
    asm.branch(Cond::Bnc, "_e8s_done");
    asm.movr(Reg::R0, Reg::R2);
    asm.ori_ff00_r2();
    asm.movr(Reg::R2, Reg::R0);
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_e8s_done");
    push_r0_r1(asm);

    asm.label("rt_i32_extend16_s");
    pop1(asm);
    asm.clrr(Reg::R1);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Bpl, "_e16s_done");
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_e16s_done");
    push_r0_r1(asm);

    // 32-bit Comparisons (push 1 or 0 as i32)
    asm.label("_push_true32");
    asm.mvii(1, Reg::R0);
    asm.clrr(Reg::R1);
    push_r0_r1(asm);

    asm.label("_push_false32");
    asm.clrr(Reg::R0);
    asm.clrr(Reg::R1);
    push_r0_r1(asm);

    asm.label("rt_i32_eqz");
    pop1(asm);
    emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
    asm.branch(Cond::Beq, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_eq");
    pop2(asm);
    asm.cmpr(Reg::R2, Reg::R0);
    asm.branch(Cond::Bneq, "_push_false32");
    asm.cmpr(Reg::R3, Reg::R1);
    asm.branch(Cond::Beq, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_ne");
    pop2(asm);
    asm.cmpr(Reg::R2, Reg::R0);
    asm.branch(Cond::Bneq, "_push_true32");
    asm.cmpr(Reg::R3, Reg::R1);
    asm.branch(Cond::Bneq, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_lt_u");
    pop2(asm);
    asm.cmpr(Reg::R3, Reg::R1);
    asm.branch(Cond::Bnc, "_push_true32"); // a_hi < b_hi
    asm.branch(Cond::Bneq, "_push_false32"); // a_hi > b_hi
    asm.cmpr(Reg::R2, Reg::R0);
    asm.branch(Cond::Bnc, "_push_true32"); // a_lo < b_lo
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_ge_u");
    pop2(asm);
    asm.cmpr(Reg::R3, Reg::R1);
    asm.branch(Cond::Bnc, "_push_false32");
    asm.branch(Cond::Bneq, "_push_true32");
    asm.cmpr(Reg::R2, Reg::R0);
    asm.branch(Cond::Bc, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_gt_u");
    pop2(asm);
    asm.cmpr(Reg::R1, Reg::R3); // b_hi - a_hi -> carry clear iff b_hi < a_hi
    asm.branch(Cond::Bnc, "_push_true32");
    asm.branch(Cond::Bneq, "_push_false32");
    asm.cmpr(Reg::R0, Reg::R2);
    asm.branch(Cond::Bnc, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_le_u");
    pop2(asm);
    asm.cmpr(Reg::R1, Reg::R3);
    asm.branch(Cond::Bnc, "_push_false32");
    asm.branch(Cond::Bneq, "_push_true32");
    asm.cmpr(Reg::R0, Reg::R2);
    asm.branch(Cond::Bc, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    // Signed comparisons: flip sign bit 0x8000 on BOTH `a_hi` (R1) and `b_hi` (R3), then use unsigned!
    asm.label("rt_i32_lt_s");
    pop2(asm);
    asm.xori(0x8000, Reg::R1);
    asm.xori(0x8000, Reg::R3);
    asm.cmpr(Reg::R3, Reg::R1);
    asm.branch(Cond::Bnc, "_push_true32");
    asm.branch(Cond::Bneq, "_push_false32");
    asm.cmpr(Reg::R2, Reg::R0);
    asm.branch(Cond::Bnc, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_ge_s");
    pop2(asm);
    asm.xori(0x8000, Reg::R1);
    asm.xori(0x8000, Reg::R3);
    asm.cmpr(Reg::R3, Reg::R1);
    asm.branch(Cond::Bnc, "_push_false32");
    asm.branch(Cond::Bneq, "_push_true32");
    asm.cmpr(Reg::R2, Reg::R0);
    asm.branch(Cond::Bc, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_gt_s");
    pop2(asm);
    asm.xori(0x8000, Reg::R1);
    asm.xori(0x8000, Reg::R3);
    asm.cmpr(Reg::R1, Reg::R3);
    asm.branch(Cond::Bnc, "_push_true32");
    asm.branch(Cond::Bneq, "_push_false32");
    asm.cmpr(Reg::R0, Reg::R2);
    asm.branch(Cond::Bnc, "_push_true32");
    asm.branch(Cond::B, "_push_false32");

    asm.label("rt_i32_le_s");
    pop2(asm);
    asm.xori(0x8000, Reg::R1);
    asm.xori(0x8000, Reg::R3);
    asm.cmpr(Reg::R1, Reg::R3);
    asm.branch(Cond::Bnc, "_push_false32");
    asm.branch(Cond::Bneq, "_push_true32");
    asm.cmpr(Reg::R0, Reg::R2);
    asm.branch(Cond::Bc, "_push_true32");
    asm.branch(Cond::B, "_push_false32");
}

#[allow(clippy::too_many_lines)]
fn emit_i64_helpers(asm: &mut Assembler) {
    // Pops two i64 operands from R4 into SYS_TMP+0..3 (a0..a3) and SYS_TMP+4..7 (b0..b3).
    asm.label("_pop2_i64");
    asm.subi(8, Reg::R4);
    asm.pshr(Reg::R4);
    for k in 0..8u16 {
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.pulr(Reg::R4);
    asm.jr(Reg::R5);

    asm.label("_pop1_i64");
    asm.subi(4, Reg::R4);
    asm.pshr(Reg::R4);
    for k in 0..4u16 {
        asm.mvi_ind(Reg::R4, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.pulr(Reg::R4);
    asm.jr(Reg::R5);

    asm.label("_push_tmp0_i64");
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R4);
    }
    asm.pulr(Reg::R7);

    // Conversions
    asm.label("rt_i64_extend_i32_u");
    asm.clrr(Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_i64_extend_i32_s");
    asm.pshr(Reg::R4);
    asm.subi(1, Reg::R4);
    asm.mvi_ind(Reg::R4, Reg::R1); // high word of i32
    asm.pulr(Reg::R4);
    asm.clrr(Reg::R0);
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bpl, "_ext32s_push");
    asm.mvii(0xFFFF, Reg::R0);
    asm.label("_ext32s_push");
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.jr(Reg::R5);

    asm.label("rt_i64_extend8_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop1_i64");
    asm.mvi_direct(SYS_TMP, Reg::R2);
    asm.andi(0x00FF, Reg::R2);
    asm.clrr(Reg::R1);
    asm.cmpi(0x0080, Reg::R2);
    asm.branch(Cond::Bnc, "_e64_8_out");
    asm.ori_ff00_r2();
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_e64_8_out");
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_extend16_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop1_i64");
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.clrr(Reg::R1);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Bpl, "_e64_16_out");
    asm.mvii(0xFFFF, Reg::R1);
    asm.label("_e64_16_out");
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_extend32_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop1_i64");
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.mvi_direct(SYS_TMP + 1, Reg::R1);
    asm.clrr(Reg::R2);
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bpl, "_e64_32_out");
    asm.mvii(0xFFFF, Reg::R2);
    asm.label("_e64_32_out");
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.pulr(Reg::R7);

    // 64-bit Add, Sub, And, Or, Xor
    asm.label("rt_i64_add");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.clrr(Reg::R2); // carry word
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.clrr(Reg::R3);
        asm.addr(Reg::R2, Reg::R0);
        asm.adcr(Reg::R3);
        asm.add_direct(SYS_TMP + 4 + k, Reg::R0);
        asm.adcr(Reg::R3);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
        asm.movr(Reg::R3, Reg::R2);
    }
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_sub");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    // Negate b (two's complement ~b + 1) and add to a!
    asm.mvii(1, Reg::R2);
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + 4 + k, Reg::R1);
        asm.comr(Reg::R1);
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.clrr(Reg::R3);
        asm.addr(Reg::R2, Reg::R0);
        asm.adcr(Reg::R3);
        asm.addr(Reg::R1, Reg::R0);
        asm.adcr(Reg::R3);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
        asm.movr(Reg::R3, Reg::R2);
    }
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_and");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.and_direct(SYS_TMP + 4 + k, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_or");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.mvi_direct(SYS_TMP + 4 + k, Reg::R1);
        emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_xor");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.xor_direct(SYS_TMP + 4 + k, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.branch(Cond::B, "_push_tmp0_i64");

    // 64-bit Shifts & Rotates (`count = b0 & 63`)
    asm.label("rt_i64_shl");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.andi(63, Reg::R2);
    asm.branch(Cond::Beq, "_push_tmp0_i64");
    asm.label("_i64_shl_loop");
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.sllc(ShiftReg::R0, false);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    for k in 1..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.rlc(ShiftReg::R0, false);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_i64_shl_loop");
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_shr_u");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.andi(63, Reg::R2);
    asm.branch(Cond::Beq, "_push_tmp0_i64");
    asm.label("_i64_shru_loop");
    asm.mvi_direct(SYS_TMP + 3, Reg::R0);
    asm.sarc(ShiftReg::R0, false);
    asm.andi(0x7FFF, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 3);
    for k in (0..3u16).rev() {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.rrc(ShiftReg::R0, false);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_i64_shru_loop");
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_shr_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.andi(63, Reg::R2);
    asm.branch(Cond::Beq, "_push_tmp0_i64");
    asm.label("_i64_shrs_loop");
    asm.mvi_direct(SYS_TMP + 3, Reg::R0);
    asm.sarc(ShiftReg::R0, false);
    asm.mvo_direct(Reg::R0, SYS_TMP + 3);
    for k in (0..3u16).rev() {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.rrc(ShiftReg::R0, false);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_i64_shrs_loop");
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_rotl");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.mvi_direct(SYS_TMP + 4, Reg::R2);
    asm.andi(63, Reg::R2);
    asm.label("_i64_rotl_entry");
    asm.tstr(Reg::R2);
    asm.branch(Cond::Beq, "_push_tmp0_i64");
    asm.label("_i64_rotl_loop");
    asm.mvi_direct(SYS_TMP + 3, Reg::R3);
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.sllc(ShiftReg::R0, false);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    for k in 1..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.rlc(ShiftReg::R0, false);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.tstr(Reg::R3);
    asm.branch(Cond::Bpl, "_i64_rotl_next");
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.incr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    asm.label("_i64_rotl_next");
    asm.decr(Reg::R2);
    asm.branch(Cond::Bneq, "_i64_rotl_loop");
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_rotr");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.mvi_direct(SYS_TMP + 4, Reg::R3);
    asm.andi(63, Reg::R3);
    asm.branch(Cond::Beq, "_push_tmp0_i64");
    asm.mvii(64, Reg::R2);
    asm.subr(Reg::R3, Reg::R2);
    asm.branch(Cond::B, "_i64_rotl_entry");

    // 64-bit Multiply (`TMP+0..3` * `TMP+4..7` -> `TMP+8..11` -> push)
    asm.label("rt_i64_mul");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.clrr(Reg::R0);
    for k in 8..12u16 {
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.mvii(64, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 12);

    asm.label("_i64_mul_loop");
    asm.mvi_direct(SYS_TMP + 4, Reg::R0);
    asm.andi(1, Reg::R0);
    asm.branch(Cond::Beq, "_i64_mul_shift");
    asm.clrr(Reg::R2);
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + 8 + k, Reg::R0);
        asm.clrr(Reg::R3);
        asm.addr(Reg::R2, Reg::R0);
        asm.adcr(Reg::R3);
        asm.add_direct(SYS_TMP + k, Reg::R0);
        asm.adcr(Reg::R3);
        asm.mvo_direct(Reg::R0, SYS_TMP + 8 + k);
        asm.movr(Reg::R3, Reg::R2);
    }
    asm.label("_i64_mul_shift");
    // mcand <<= 1
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.sllc(ShiftReg::R0, false);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    for k in 1..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.rlc(ShiftReg::R0, false);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    // mult >>= 1
    asm.mvi_direct(SYS_TMP + 7, Reg::R0);
    asm.sarc(ShiftReg::R0, false);
    asm.andi(0x7FFF, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 7);
    for k in (4..7u16).rev() {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.rrc(ShiftReg::R0, false);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.mvi_direct(SYS_TMP + 12, Reg::R0);
    asm.decr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 12);
    asm.branch(Cond::Bneq, "_i64_mul_loop");

    for k in 8..12u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R4);
    }
    asm.pulr(Reg::R7);

    // 64-bit Unsigned Division Core (`TMP+0..3` / `TMP+4..7` -> `TMP+0..3` becomes quot, `TMP+8..11` becomes rem!)
    // Notice shifting dividend `TMP+0..3` left by 1 and setting bit 0 to quotient bit reuses `TMP+0..3` as quotient!
    asm.label("_udivrem64");
    asm.mvi_direct(SYS_TMP + 4, Reg::R0);
    for k in 5..8u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R1);
        emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
    }
    asm.branch(Cond::Bneq, "_udiv64_ok");
    asm.hlt();
    asm.label("_udiv64_ok");
    asm.clrr(Reg::R0);
    for k in 8..12u16 {
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    asm.mvii(64, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 12);

    asm.label("_udiv64_loop");
    // Shift TMP+0..3 left by 1, carry out -> shift into rem TMP+8..11!
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.sllc(ShiftReg::R0, false);
    asm.mvo_direct(Reg::R0, SYS_TMP);
    for k in 1..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.rlc(ShiftReg::R0, false);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }
    for k in 8..12u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.rlc(ShiftReg::R0, false);
        asm.mvo_direct(Reg::R0, SYS_TMP + k);
    }

    // Compare rem (TMP+8..11) >= divisor (TMP+4..7) from word 3 down to word 0
    for k in (0..4u16).rev() {
        asm.mvi_direct(SYS_TMP + 8 + k, Reg::R0);
        asm.cmp_direct(SYS_TMP + 4 + k, Reg::R0);
        asm.branch(Cond::Bnc, "_udiv64_next");
        if k > 0 {
            asm.branch(Cond::Bneq, "_udiv64_sub");
        }
    }
    asm.label("_udiv64_sub");
    asm.mvii(1, Reg::R2);
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + 4 + k, Reg::R1);
        asm.comr(Reg::R1);
        asm.mvi_direct(SYS_TMP + 8 + k, Reg::R0);
        asm.clrr(Reg::R3);
        asm.addr(Reg::R2, Reg::R0);
        asm.adcr(Reg::R3);
        asm.addr(Reg::R1, Reg::R0);
        asm.adcr(Reg::R3);
        asm.mvo_direct(Reg::R0, SYS_TMP + 8 + k);
        asm.movr(Reg::R3, Reg::R2);
    }
    asm.mvi_direct(SYS_TMP, Reg::R0);
    asm.incr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP);

    asm.label("_udiv64_next");
    asm.mvi_direct(SYS_TMP + 12, Reg::R0);
    asm.decr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 12);
    asm.branch(Cond::Bneq, "_udiv64_loop");
    asm.jr(Reg::R5);

    let emit_neg_tmp_quad = |asm: &mut Assembler, base: u16| {
        asm.mvii(1, Reg::R2);
        for k in 0..4u16 {
            asm.mvi_direct(base + k, Reg::R0);
            asm.comr(Reg::R0);
            asm.clrr(Reg::R3);
            asm.addr(Reg::R2, Reg::R0);
            asm.adcr(Reg::R3);
            asm.mvo_direct(Reg::R0, base + k);
            asm.movr(Reg::R3, Reg::R2);
        }
    };

    asm.label("_sdiv_prep64");
    asm.clrr(Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 13); // neg_quot
    asm.mvo_direct(Reg::R0, SYS_TMP + 14); // neg_rem
    asm.mvi_direct(SYS_TMP + 3, Reg::R0);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Bpl, "_sdiv64_b");
    asm.mvii(1, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 13);
    asm.mvo_direct(Reg::R0, SYS_TMP + 14);
    emit_neg_tmp_quad(asm, SYS_TMP);
    asm.label("_sdiv64_b");
    asm.mvi_direct(SYS_TMP + 7, Reg::R0);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Bpl, "_sdiv64_prep_done");
    asm.mvi_direct(SYS_TMP + 13, Reg::R0);
    asm.xori(1, Reg::R0);
    asm.mvo_direct(Reg::R0, SYS_TMP + 13);
    emit_neg_tmp_quad(asm, SYS_TMP + 4);
    asm.label("_sdiv64_prep_done");
    asm.jr(Reg::R5);

    asm.label("rt_i64_div_u");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.jsr(Reg::R5, "_udivrem64");
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_rem_u");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.jsr(Reg::R5, "_udivrem64");
    for k in 8..12u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R4);
    }
    asm.pulr(Reg::R7);

    asm.label("rt_i64_div_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.jsr(Reg::R5, "_sdiv_prep64");
    asm.jsr(Reg::R5, "_udivrem64");
    asm.mvi_direct(SYS_TMP + 13, Reg::R0);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Beq, "_push_tmp0_i64");
    emit_neg_tmp_quad(asm, SYS_TMP);
    asm.branch(Cond::B, "_push_tmp0_i64");

    asm.label("rt_i64_rem_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    asm.jsr(Reg::R5, "_sdiv_prep64");
    asm.jsr(Reg::R5, "_udivrem64");
    asm.mvi_direct(SYS_TMP + 14, Reg::R0);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Beq, "_srem64_push");
    emit_neg_tmp_quad(asm, SYS_TMP + 8);
    asm.label("_srem64_push");
    for k in 8..12u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.mvo_ind(Reg::R0, Reg::R4);
    }
    asm.pulr(Reg::R7);

    // 64-bit clz, ctz, popcnt
    asm.label("rt_i64_clz");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop1_i64");
    asm.clrr(Reg::R2);
    for (idx, lbl) in [
        (3u16, "_clz64_3"),
        (2, "_clz64_2"),
        (1, "_clz64_1"),
        (0, "_clz64_0"),
    ] {
        asm.mvi_direct(SYS_TMP + idx, Reg::R1);
        asm.tstr(Reg::R1);
        asm.branch(Cond::Bneq, lbl);
        asm.addi(16, Reg::R2);
    }
    asm.branch(Cond::B, "_clz64_out");
    for (_, lbl) in [
        (3u16, "_clz64_3"),
        (2, "_clz64_2"),
        (1, "_clz64_1"),
        (0, "_clz64_0"),
    ] {
        asm.label(lbl);
        asm.branch(Cond::B, "_clz64_scan");
    }
    asm.label("_clz64_scan");
    asm.tstr(Reg::R1);
    asm.branch(Cond::Bmi, "_clz64_out");
    asm.sll(ShiftReg::R1, false);
    asm.incr(Reg::R2);
    asm.branch(Cond::B, "_clz64_scan");
    asm.label("_clz64_out");
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_ctz");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop1_i64");
    asm.clrr(Reg::R2);
    for (idx, lbl) in [
        (0u16, "_ctz64_0"),
        (1, "_ctz64_1"),
        (2, "_ctz64_2"),
        (3, "_ctz64_3"),
    ] {
        asm.mvi_direct(SYS_TMP + idx, Reg::R0);
        asm.tstr(Reg::R0);
        asm.branch(Cond::Bneq, lbl);
        asm.addi(16, Reg::R2);
    }
    asm.branch(Cond::B, "_ctz64_out");
    for (_, lbl) in [
        (0u16, "_ctz64_0"),
        (1, "_ctz64_1"),
        (2, "_ctz64_2"),
        (3, "_ctz64_3"),
    ] {
        asm.label(lbl);
        asm.branch(Cond::B, "_ctz64_scan");
    }
    asm.label("_ctz64_scan");
    asm.movr(Reg::R0, Reg::R3);
    asm.andi(1, Reg::R3);
    asm.branch(Cond::Bneq, "_ctz64_out");
    asm.slr(ShiftReg::R0, false);
    asm.incr(Reg::R2);
    asm.branch(Cond::B, "_ctz64_scan");
    asm.label("_ctz64_out");
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_popcnt");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop1_i64");
    asm.clrr(Reg::R2);
    for k in 0..4u16 {
        let lp = format!("_pc64_l{k}");
        let dn = format!("_pc64_d{k}");
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.label(&lp);
        asm.tstr(Reg::R0);
        asm.branch(Cond::Beq, &dn);
        asm.movr(Reg::R0, Reg::R3);
        asm.andi(1, Reg::R3);
        asm.addr(Reg::R3, Reg::R2);
        asm.slr(ShiftReg::R0, false);
        asm.branch(Cond::B, &lp);
        asm.label(&dn);
    }
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R2, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    // 64-bit Comparisons (push i32 1 or 0!)
    asm.label("_ret_true64");
    asm.mvii(1, Reg::R0);
    asm.clrr(Reg::R1);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R1, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("_ret_false64");
    asm.clrr(Reg::R0);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.mvo_ind(Reg::R0, Reg::R4);
    asm.pulr(Reg::R7);

    asm.label("rt_i64_eqz");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop1_i64");
    asm.mvi_direct(SYS_TMP, Reg::R0);
    for k in 1..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R1);
        emit_orr_clobber_src(asm, Reg::R1, Reg::R0);
    }
    asm.branch(Cond::Beq, "_ret_true64");
    asm.branch(Cond::B, "_ret_false64");

    asm.label("rt_i64_eq");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.cmp_direct(SYS_TMP + 4 + k, Reg::R0);
        asm.branch(Cond::Bneq, "_ret_false64");
    }
    asm.branch(Cond::B, "_ret_true64");

    asm.label("rt_i64_ne");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    for k in 0..4u16 {
        asm.mvi_direct(SYS_TMP + k, Reg::R0);
        asm.cmp_direct(SYS_TMP + 4 + k, Reg::R0);
        asm.branch(Cond::Bneq, "_ret_true64");
    }
    asm.branch(Cond::B, "_ret_false64");

    let emit_cmp64_u = |asm: &mut Assembler, lt: bool, eq_true: bool, swap_ab: bool| {
        let (a_off, b_off) = if swap_ab { (4u16, 0u16) } else { (0u16, 4u16) };
        for k in (0..4u16).rev() {
            asm.mvi_direct(SYS_TMP + a_off + k, Reg::R0);
            asm.cmp_direct(SYS_TMP + b_off + k, Reg::R0);
            if lt {
                asm.branch(Cond::Bnc, "_ret_true64");
                if k > 0 {
                    asm.branch(Cond::Bneq, "_ret_false64");
                }
            } else {
                asm.branch(Cond::Bnc, "_ret_false64");
                if k > 0 {
                    asm.branch(Cond::Bneq, "_ret_true64");
                }
            }
        }
        asm.branch(
            Cond::B,
            if eq_true {
                "_ret_true64"
            } else {
                "_ret_false64"
            },
        );
    };

    asm.label("rt_i64_lt_u");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    emit_cmp64_u(asm, true, false, false);

    asm.label("rt_i64_le_u");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    emit_cmp64_u(asm, true, true, false);

    asm.label("rt_i64_gt_u");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    emit_cmp64_u(asm, true, false, true);

    asm.label("rt_i64_ge_u");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    emit_cmp64_u(asm, false, true, false);

    let flip_i64_signs = |asm: &mut Assembler| {
        asm.mvi_direct(SYS_TMP + 3, Reg::R0);
        asm.xori(0x8000, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + 3);
        asm.mvi_direct(SYS_TMP + 7, Reg::R0);
        asm.xori(0x8000, Reg::R0);
        asm.mvo_direct(Reg::R0, SYS_TMP + 7);
    };

    asm.label("rt_i64_lt_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    flip_i64_signs(asm);
    emit_cmp64_u(asm, true, false, false);

    asm.label("rt_i64_le_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    flip_i64_signs(asm);
    emit_cmp64_u(asm, true, true, false);

    asm.label("rt_i64_gt_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    flip_i64_signs(asm);
    emit_cmp64_u(asm, true, false, true);

    asm.label("rt_i64_ge_s");
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "_pop2_i64");
    flip_i64_signs(asm);
    emit_cmp64_u(asm, false, true, false);
}

trait AssemblerExt {
    fn ori_ff00_r2(&mut self);
}

impl AssemblerExt for Assembler {
    /// Sets upper byte of `R2` (`0x0080..0x00FF`) to `0xFF00` (`R2 |= 0xFF00` -> since low byte is already preserved via `ANDI #0x00FF`, `ADDI #0xFF00, R2`!).
    fn ori_ff00_r2(&mut self) {
        self.andi(0x00FF, Reg::R2);
        self.addi(0xFF00, Reg::R2);
    }
}
