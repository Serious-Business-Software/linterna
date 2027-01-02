//! Z80 Bank 0 memory, `i32`, and `i64` WebAssembly runtime intrinsics.

use crate::asm::Z80Asm;
use crate::kernel::{
    CUR_RAM_BANK, CUR_RAM_CTRL, MAPPER_RAM_CTRL, MEM_MAX_PAGES, MEM_PAGES, SCRATCH_A, SCRATCH_B,
    SCRATCH_Q, SCRATCH_R, SIGN_TMP, TMP_U16, VDP_STAGE_BUF,
};

pub(crate) fn emit_memory_intrinsics(a: &mut Z80Asm) {
    // `map_ram_bank_a`: A = 5-bit bank index (0..31) -> maps into 0xFFFC, preserves BC/DE/HL/IX/IY
    a.label("map_ram_bank_a");
    a.emit(&[0xE6, 0x1F]); // AND 0x1F
    a.push_hl();
    a.ld_hl_imm(CUR_RAM_BANK);
    a.emit(&[0xBE]); // CP (HL)
    a.jr_z_label("map_ram_same");
    a.emit(&[0x77]); // LD (HL), A
    a.push_bc();
    a.emit(&[0x4F]); // LD C, A
    a.ld_b_imm(0);
    a.ld_hl_label("ram_ctrl_lut");
    a.emit(&[0x09, 0x7E]); // ADD HL, BC; LD A, (HL)
    a.ld_mem_a(CUR_RAM_CTRL);
    a.ld_mem_a(MAPPER_RAM_CTRL);
    a.pop_bc();
    a.label("map_ram_same");
    a.pop_hl();
    a.ret();

    // `linear_ptr_dehl`: DE:HL = 32-bit linear byte offset (0..524287).
    // Maps containing 16 KiB Cart RAM bank into 0x8000..0xBFFF and returns HL in 0x8000..0xBFFF (clobbers A, B).
    a.label("linear_ptr_dehl");
    a.emit(&[0x7B, 0xE6, 0x07, 0x87, 0x87]); // LD A, E; AND 7; ADD A, A; ADD A, A
    a.emit(&[0x47]); // LD B, A
    a.emit(&[0x7C, 0x07, 0x07, 0xE6, 0x03]); // LD A, H; RLCA; RLCA; AND 3
    a.emit(&[0xB0]); // OR B -> A = bank (0..31)
    a.call_label("map_ram_bank_a");
    a.emit(&[0x7C, 0xE6, 0x3F, 0xF6, 0x80, 0x67]); // LD A, H; AND 0x3F; OR 0x80; LD H, A
    a.ret();

    // Offset setup helpers called before `op_*load*` / `op_*store*`
    a.label("op_off_zero");
    a.ld_hl_imm(0);
    a.ld_mem_hl(SCRATCH_B);
    a.ld_mem_hl(SCRATCH_B + 2);
    a.ret();

    a.label("op_set_off16");
    a.ld_mem_hl(SCRATCH_B);
    a.ld_hl_imm(0);
    a.ld_mem_hl(SCRATCH_B + 2);
    a.ret();

    a.label("op_set_off32");
    a.ld_mem_hl(SCRATCH_B);
    a.ld_mem_de(SCRATCH_B + 2);
    a.ret();

    // `calc_ea_pop`: pops base u32 from Wasm stack, adds SCRATCH_B[0..4] -> SCRATCH_A[0..4],
    // and bounds-checks `[ea .. ea + C)` against `MEM_PAGES * 65536` (C >= 1).
    a.label("calc_ea_pop");
    a.push_bc();
    a.call_label("op_pop32"); // DE:HL = base
    a.pop_bc();
    a.label("calc_ea_dehl");
    a.push_bc();
    a.ld_bc_mem(SCRATCH_B);
    a.emit(&[0x09]); // ADD HL, BC
    a.ld_mem_hl(SCRATCH_A);
    a.ld_hl_mem(SCRATCH_B + 2);
    a.emit(&[0xED, 0x5A]); // ADC HL, DE
    a.pop_bc();
    a.jp_c_label("op_trap");
    a.ld_mem_hl(SCRATCH_A + 2);
    // Check last accessed byte `ea + (C - 1)` < `MEM_PAGES << 16`
    a.ld_hl_mem(SCRATCH_A);
    a.emit(&[0x0D]); // DEC C
    a.ld_b_imm(0);
    a.emit(&[0x09]); // ADD HL, BC
    a.ld_hl_mem(SCRATCH_A + 2);
    a.ld_de_imm(0);
    a.emit(&[0xED, 0x5A]); // ADC HL, DE -> high16(last_byte)
    a.jp_c_label("op_trap");
    a.ld_de_mem(MEM_PAGES);
    a.emit(&[0xAF, 0xED, 0x52]); // SBC HL, DE -> must borrow (C = 1)
    a.jp_nc_label("op_trap");
    a.ret();

    // `inc_scratch_a_32`: increments 32-bit integer at SCRATCH_A[0..4]
    a.label("inc_scratch_a_32");
    a.ld_hl_mem(SCRATCH_A);
    a.emit(&[0x23]);
    a.ld_mem_hl(SCRATCH_A);
    a.emit(&[0x7C, 0xB5]);
    a.ret_nz();
    a.ld_hl_mem(SCRATCH_A + 2);
    a.emit(&[0x23]);
    a.ld_mem_hl(SCRATCH_A + 2);
    a.ret();

    // `dec_scratch_32_hl`: decrements 32-bit integer at (HL..HL+3)
    a.label("dec_scratch_32_hl");
    a.ld_b_imm(4);
    a.emit(&[0x37]); // SCF (borrow = 1? No, SUB 1 on first byte, SBC 0 on rest)
    a.emit(&[0x7E, 0xD6, 0x01, 0x77, 0x23]); // LD A,(HL); SUB 1; LD (HL),A; INC HL
    a.ld_b_imm(3);
    a.label("dec32_loop");
    a.emit(&[0x7E, 0xDE, 0x00, 0x77, 0x23]); // LD A,(HL); SBC A,0; LD (HL),A; INC HL
    a.djnz_label("dec32_loop");
    a.ret();

    // `read_n_to_scratch_q`: B = byte count (1..=8), linear address in SCRATCH_A[0..4] -> SCRATCH_Q[0..8] (zero-padded)
    a.label("read_n_to_scratch_q");
    a.push_bc();
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_b_imm(8);
    a.emit(&[0xAF]);
    a.label("zero_q_mem");
    a.emit(&[0x77, 0x23]);
    a.djnz_label("zero_q_mem");
    a.pop_bc();
    // Fast path when `(SCRATCH_A[1] & 0x3F) != 0x3F` (cannot straddle 16 KiB bank!)
    a.ld_a_mem(SCRATCH_A + 1);
    a.emit(&[0xE6, 0x3F, 0xFE, 0x3F]); // AND 0x3F; CP 0x3F
    a.jr_z_label("read_n_straddle");
    a.push_bc();
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl");
    a.pop_bc();
    a.emit(&[0x48]); // LD C, B
    a.ld_b_imm(0);
    a.ld_de_imm(SCRATCH_Q);
    a.ldir();
    a.ret();

    a.label("read_n_straddle");
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_mem_hl(TMP_U16);
    a.label("read_n_straddle_loop");
    a.push_bc();
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl");
    a.emit(&[0x7E]); // LD A, (HL)
    a.ld_hl_mem(TMP_U16);
    a.emit(&[0x77, 0x23]); // LD (HL), A; INC HL
    a.ld_mem_hl(TMP_U16);
    a.call_label("inc_scratch_a_32");
    a.pop_bc();
    a.djnz_label("read_n_straddle_loop");
    a.ret();

    // `write_n_from_scratch_q`: B = byte count (1..=8), writes SCRATCH_Q[0..B] to linear address SCRATCH_A[0..4]
    a.label("write_n_from_scratch_q");
    a.ld_a_mem(SCRATCH_A + 1);
    a.emit(&[0xE6, 0x3F, 0xFE, 0x3F]);
    a.jr_z_label("write_n_straddle");
    a.push_bc();
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl"); // HL = dst in Slot 2
    a.emit(&[0xEB]); // DE = dst in Slot 2
    a.pop_bc();
    a.emit(&[0x48]); // LD C, B
    a.ld_b_imm(0);
    a.ld_hl_imm(SCRATCH_Q);
    a.ldir();
    a.ret();

    a.label("write_n_straddle");
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_mem_hl(TMP_U16);
    a.label("write_n_straddle_loop");
    a.push_bc();
    a.ld_hl_mem(TMP_U16);
    a.emit(&[0x7E, 0x23]); // LD A, (HL); INC HL
    a.ld_mem_hl(TMP_U16);
    a.push_af();
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl");
    a.pop_af();
    a.emit(&[0x77]); // LD (HL), A
    a.call_label("inc_scratch_a_32");
    a.pop_bc();
    a.djnz_label("write_n_straddle_loop");
    a.ret();

    // Push 4B or 8B from SCRATCH_Q / pop 4B or 8B into SCRATCH_Q
    a.label("push_q_32");
    a.ld_hl_imm(SCRATCH_Q);
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(4);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();

    a.label("push_q_64");
    a.ld_hl_imm(SCRATCH_Q);
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(8);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();

    a.label("pop_q_32");
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_de_imm(SCRATCH_Q);
    a.ld_bc_imm(4);
    a.ldir();
    a.ret();

    a.label("pop_q_64");
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_de_imm(SCRATCH_Q);
    a.ld_bc_imm(8);
    a.ldir();
    a.ret();

    // Sign-extend byte at (HL) into B subsequent bytes at (HL+1..=HL+B)
    a.label("sext_from_hl");
    a.emit(&[0x7E, 0x17]); // LD A, (HL); RLA -> C = sign bit
    a.ld_a_imm(0);
    a.jr_nc_label("sext_fill");
    a.ld_a_imm(0xFF);
    a.label("sext_fill");
    a.emit(&[0x23, 0x77]); // INC HL; LD (HL), A
    a.djnz_label("sext_fill");
    a.ret();

    // --- Wasm Load Intrinsics ---
    a.label("op_i32_load");
    a.ld_c_imm(4);
    a.call_label("calc_ea_pop");
    a.ld_a_mem(SCRATCH_A + 1);
    a.emit(&[0xE6, 0x3F, 0xFE, 0x3F]);
    a.jr_z_label("op_i32_load_slow");
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl");
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(4);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();
    a.label("op_i32_load_slow");
    a.ld_b_imm(4);
    a.call_label("read_n_to_scratch_q");
    a.jp_label("push_q_32");

    a.label("op_i32_load8_u");
    a.ld_c_imm(1);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(1);
    a.call_label("read_n_to_scratch_q");
    a.jp_label("push_q_32");

    a.label("op_i32_load8_s");
    a.ld_c_imm(1);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(1);
    a.call_label("read_n_to_scratch_q");
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_b_imm(3);
    a.call_label("sext_from_hl");
    a.jp_label("push_q_32");

    a.label("op_i32_load16_u");
    a.ld_c_imm(2);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(2);
    a.call_label("read_n_to_scratch_q");
    a.jp_label("push_q_32");

    a.label("op_i32_load16_s");
    a.ld_c_imm(2);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(2);
    a.call_label("read_n_to_scratch_q");
    a.ld_hl_imm(SCRATCH_Q + 1);
    a.ld_b_imm(2);
    a.call_label("sext_from_hl");
    a.jp_label("push_q_32");

    a.label("op_i64_load");
    a.ld_c_imm(8);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(8);
    a.call_label("read_n_to_scratch_q");
    a.jp_label("push_q_64");

    a.label("op_i64_load8_u");
    a.ld_c_imm(1);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(1);
    a.call_label("read_n_to_scratch_q");
    a.jp_label("push_q_64");

    a.label("op_i64_load8_s");
    a.ld_c_imm(1);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(1);
    a.call_label("read_n_to_scratch_q");
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_b_imm(7);
    a.call_label("sext_from_hl");
    a.jp_label("push_q_64");

    a.label("op_i64_load16_u");
    a.ld_c_imm(2);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(2);
    a.call_label("read_n_to_scratch_q");
    a.jp_label("push_q_64");

    a.label("op_i64_load16_s");
    a.ld_c_imm(2);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(2);
    a.call_label("read_n_to_scratch_q");
    a.ld_hl_imm(SCRATCH_Q + 1);
    a.ld_b_imm(6);
    a.call_label("sext_from_hl");
    a.jp_label("push_q_64");

    a.label("op_i64_load32_u");
    a.ld_c_imm(4);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(4);
    a.call_label("read_n_to_scratch_q");
    a.jp_label("push_q_64");

    a.label("op_i64_load32_s");
    a.ld_c_imm(4);
    a.call_label("calc_ea_pop");
    a.ld_b_imm(4);
    a.call_label("read_n_to_scratch_q");
    a.ld_hl_imm(SCRATCH_Q + 3);
    a.ld_b_imm(4);
    a.call_label("sext_from_hl");
    a.jp_label("push_q_64");

    // --- Wasm Store Intrinsics ---
    for (name, pop_fn, width) in [
        ("op_i32_store", "pop_q_32", 4u8),
        ("op_i32_store8", "pop_q_32", 1),
        ("op_i32_store16", "pop_q_32", 2),
        ("op_i64_store", "pop_q_64", 8),
        ("op_i64_store8", "pop_q_64", 1),
        ("op_i64_store16", "pop_q_64", 2),
        ("op_i64_store32", "pop_q_64", 4),
    ] {
        a.label(name);
        a.call_label(pop_fn);
        a.ld_c_imm(width);
        a.call_label("calc_ea_pop");
        a.ld_b_imm(width);
        a.jp_label("write_n_from_scratch_q");
    }

    // `op_memory_size`: pushes MEM_PAGES as i32
    a.label("op_memory_size");
    a.ld_hl_mem(MEM_PAGES);
    a.ld_de_imm(0);
    a.jp_label("op_push32");

    // `op_memory_grow`: pops delta (DE:HL), grows up to MEM_MAX_PAGES (<= 8), zeros new banks, pushes old pages or -1
    a.label("op_memory_grow");
    a.call_label("op_pop32"); // DE:HL = delta
    a.emit(&[0x7A, 0xB3]); // LD A, D; OR E
    a.jr_nz_label("grow_fail");
    a.emit(&[0x7C, 0xB5]); // delta == 0?
    a.jr_nz_label("grow_nonzero");
    a.jp_label("op_memory_size");

    a.label("grow_nonzero");
    a.ld_de_mem(MEM_PAGES);
    a.emit(&[0x19]); // HL = old + delta
    a.jr_c_label("grow_fail");
    a.push_hl(); // new_pages
    a.ld_bc_mem(MEM_MAX_PAGES);
    // Check new_pages <= MEM_MAX_PAGES -> !(BC < HL)
    a.push_hl();
    a.emit(&[0x60, 0x69]); // HL = BC (max_pages)
    a.pop_bc(); // BC = new_pages
    a.emit(&[0xAF, 0xED, 0x42]); // SBC HL, BC -> C=1 if max_pages < new_pages
    a.pop_hl(); // HL = new_pages
    a.jr_c_label("grow_fail");

    // Zero new banks `(old * 4) .. (new_pages * 4)`
    a.push_de(); // save old_pages
    a.ld_mem_hl(MEM_PAGES);
    a.emit(&[0x7D, 0x93]); // A = new_pages - old_pages = delta
    a.emit(&[0x87, 0x87, 0x47]); // B = delta * 4 banks
    a.emit(&[0x7B, 0x87, 0x87, 0x4F]); // C = old_pages * 4 first bank
    a.label("grow_clear_loop");
    a.push_bc();
    a.emit(&[0x79]); // LD A, C
    a.call_label("map_ram_bank_a");
    a.ld_hl_imm(0x8000);
    a.ld_de_imm(0x8001);
    a.ld_bc_imm(0x3FFF);
    a.emit(&[0x36, 0x00]);
    a.ldir();
    a.pop_bc();
    a.emit(&[0x0C]); // INC C
    a.djnz_label("grow_clear_loop");

    a.pop_hl(); // old_pages
    a.ld_de_imm(0);
    a.jp_label("op_push32");

    a.label("grow_fail");
    a.ld_hl_imm(0xFFFF);
    a.ld_de_imm(0xFFFF);
    a.jp_label("op_push32");

    // Helper: bounds-check `[DE:HL .. DE:HL + SCRATCH_Q[0..4]) <= MEM_PAGES << 16`
    a.label("check_range_dehl_len_q");
    a.ld_bc_mem(SCRATCH_Q);
    a.emit(&[0x09]); // HL = addr_lo + len_lo
    a.ex_de_hl();
    a.ld_bc_mem(SCRATCH_Q + 2);
    a.emit(&[0xED, 0x4A]); // ADC HL, BC -> HL = end_hi, DE = end_lo
    a.jp_c_label("op_trap");
    // Valid iff end_hi < MEM_PAGES OR (end_hi == MEM_PAGES && end_lo == 0)
    a.ld_bc_mem(MEM_PAGES);
    a.push_hl();
    a.emit(&[0xAF, 0xED, 0x42]); // SBC HL, BC
    a.pop_hl();
    a.ret_c(); // end_hi < MEM_PAGES -> OK!
    a.jp_nz_label("op_trap"); // end_hi > MEM_PAGES -> trap!
    a.emit(&[0x7A, 0xB3]); // end_hi == MEM_PAGES -> require DE == 0
    a.ret_z();
    a.jp_label("op_trap");

    // `op_memory_fill`: [dst: i32, val: i32, len: i32] -> []
    a.label("op_memory_fill");
    a.call_label("pop_q_32"); // len -> SCRATCH_Q[0..4]
    a.call_label("op_pop32"); // val -> L
    a.emit(&[0x7D]);
    a.ld_mem_a(VDP_STAGE_BUF);
    a.call_label("op_pop32"); // dst -> DE:HL
    a.ld_mem_hl(SCRATCH_A);
    a.ld_mem_de(SCRATCH_A + 2);
    a.call_label("check_range_dehl_len_q");

    a.label("mem_fill_loop");
    a.ld_hl_mem(SCRATCH_Q);
    a.ld_de_mem(SCRATCH_Q + 2);
    a.emit(&[0x7C, 0xB5, 0xB2, 0xB3]); // len == 0?
    a.ret_z();
    // Map current 16 KiB Cart RAM bank for dst (SCRATCH_A) -> HL in 0x8000..=0xBFFF
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl");
    a.push_hl(); // save Slot 2 start ptr

    // rem_in_bank = 0xC000 - HL (1..=0x4000)
    a.ex_de_hl();
    a.ld_hl_imm(0xC000);
    a.emit(&[0xB7, 0xED, 0x52]); // OR A; SBC HL, DE -> HL = rem_in_bank

    // BC = min(len, rem_in_bank)
    a.ld_de_mem(SCRATCH_Q + 2);
    a.emit(&[0x7A, 0xB3]); // len >= 65536?
    a.jr_nz_label("mem_fill_use_hl");
    a.ld_de_mem(SCRATCH_Q);
    a.push_hl();
    a.emit(&[0xB7, 0xED, 0x52]); // SBC HL, DE -> C=1 iff rem_in_bank < len_lo
    a.pop_hl();
    a.jr_c_label("mem_fill_use_hl");
    a.ex_de_hl(); // HL = len_lo
    a.label("mem_fill_use_hl");
    a.emit(&[0x44, 0x4D]); // LD B, H; LD C, L

    // SCRATCH_A += BC
    a.ld_hl_mem(SCRATCH_A);
    a.emit(&[0x09]);
    a.ld_mem_hl(SCRATCH_A);
    a.jr_nc_label("mem_fill_a_nc");
    a.ld_hl_mem(SCRATCH_A + 2);
    a.emit(&[0x23]);
    a.ld_mem_hl(SCRATCH_A + 2);
    a.label("mem_fill_a_nc");

    // SCRATCH_Q -= BC
    a.ld_hl_mem(SCRATCH_Q);
    a.emit(&[0xB7, 0xED, 0x42]);
    a.ld_mem_hl(SCRATCH_Q);
    a.jr_nc_label("mem_fill_q_nc");
    a.ld_hl_mem(SCRATCH_Q + 2);
    a.emit(&[0x2B]);
    a.ld_mem_hl(SCRATCH_Q + 2);
    a.label("mem_fill_q_nc");

    // Fill BC bytes in Slot 2 via LDIR!
    a.pop_hl();
    a.ld_a_mem(VDP_STAGE_BUF);
    a.emit(&[0x77]); // LD (HL), A
    a.emit(&[0x0B, 0x78, 0xB1]); // DEC BC; LD A, B; OR C
    a.jr_z_label("mem_fill_loop");
    a.emit(&[0x54, 0x5D, 0x13]); // LD D, H; LD E, L; INC DE
    a.ldir();
    a.jr_label("mem_fill_loop");

    // `op_memory_copy`: [dst: i32, src: i32, len: i32] -> [] (memmove overlap-safe!)
    a.label("op_memory_copy");
    a.call_label("pop_q_32"); // len -> SCRATCH_Q[0..4]
    a.call_label("op_pop32"); // src -> SCRATCH_B[0..4]
    a.ld_mem_hl(SCRATCH_B);
    a.ld_mem_de(SCRATCH_B + 2);
    a.call_label("check_range_dehl_len_q");
    a.call_label("op_pop32"); // dst -> SCRATCH_A[0..4]
    a.ld_mem_hl(SCRATCH_A);
    a.ld_mem_de(SCRATCH_A + 2);
    a.call_label("check_range_dehl_len_q");

    // Check len == 0
    a.ld_hl_mem(SCRATCH_Q);
    a.ld_de_mem(SCRATCH_Q + 2);
    a.emit(&[0x7C, 0xB5, 0xB2, 0xB3]);
    a.ret_z();

    // Compare dst (SCRATCH_A) vs src (SCRATCH_B): if dst > src, copy backward!
    a.ld_b_imm(4);
    a.ld_hl_imm(SCRATCH_A + 3);
    a.ld_de_imm(SCRATCH_B + 3);
    a.label("mem_copy_cmp");
    a.emit(&[0x1A]); // LD A, (DE) = src[k]
    a.emit(&[0xBE]); // CP (HL) = src[k] - dst[k] -> C=1 iff dst[k] > src[k]!
    a.jp_c_label("mem_copy_backward");
    a.jr_nz_label("mem_copy_forward");
    a.emit(&[0x2B, 0x1B]); // DEC HL; DEC DE
    a.djnz_label("mem_copy_cmp");

    a.label("mem_copy_forward");
    a.ld_hl_mem(SCRATCH_Q);
    a.ld_de_mem(SCRATCH_Q + 2);
    a.emit(&[0x7C, 0xB5, 0xB2, 0xB3]);
    a.ret_z();
    // Fast 8-byte bounce through SCRATCH_R when len >= 8 and neither src nor dst is in last 256B of a 16 KiB bank
    a.emit(&[0x7C, 0xB2, 0xB3]);
    a.jr_nz_label("mem_copy_chk_align8");
    a.emit(&[0x7D, 0xFE, 0x08]);
    a.jr_c_label("mem_copy_fwd_byte");
    a.label("mem_copy_chk_align8");
    a.ld_a_mem(SCRATCH_B + 1);
    a.emit(&[0xE6, 0x3F, 0xFE, 0x3F]);
    a.jr_z_label("mem_copy_fwd_byte");
    a.ld_a_mem(SCRATCH_A + 1);
    a.emit(&[0xE6, 0x3F, 0xFE, 0x3F]);
    a.jr_z_label("mem_copy_fwd_byte");

    a.ld_hl_mem(SCRATCH_B);
    a.ld_de_mem(SCRATCH_B + 2);
    a.call_label("linear_ptr_dehl");
    a.ld_de_imm(SCRATCH_R);
    a.ld_bc_imm(8);
    a.ldir();

    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl");
    a.ex_de_hl();
    a.ld_hl_imm(SCRATCH_R);
    a.ld_bc_imm(8);
    a.ldir();

    a.ld_bc_imm(8);
    a.ld_hl_mem(SCRATCH_A);
    a.emit(&[0x09]);
    a.ld_mem_hl(SCRATCH_A);
    a.jr_nc_label("mc8_a_nc");
    a.ld_hl_mem(SCRATCH_A + 2);
    a.emit(&[0x23]);
    a.ld_mem_hl(SCRATCH_A + 2);
    a.label("mc8_a_nc");

    a.ld_bc_imm(8);
    a.ld_hl_mem(SCRATCH_B);
    a.emit(&[0x09]);
    a.ld_mem_hl(SCRATCH_B);
    a.jr_nc_label("mc8_b_nc");
    a.ld_hl_mem(SCRATCH_B + 2);
    a.emit(&[0x23]);
    a.ld_mem_hl(SCRATCH_B + 2);
    a.label("mc8_b_nc");

    a.ld_bc_imm(8);
    a.ld_hl_mem(SCRATCH_Q);
    a.emit(&[0xB7, 0xED, 0x42]);
    a.ld_mem_hl(SCRATCH_Q);
    a.jp_nc_label("mem_copy_forward");
    a.ld_hl_mem(SCRATCH_Q + 2);
    a.emit(&[0x2B]);
    a.ld_mem_hl(SCRATCH_Q + 2);
    a.jp_label("mem_copy_forward");

    a.label("mem_copy_fwd_byte");
    // Read byte at src (SCRATCH_B)
    a.ld_hl_mem(SCRATCH_B);
    a.ld_de_mem(SCRATCH_B + 2);
    a.call_label("linear_ptr_dehl");
    a.emit(&[0x7E]);
    a.push_af();
    // Write byte at dst (SCRATCH_A)
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl");
    a.pop_af();
    a.emit(&[0x77]);
    // Increment dst and src, decrement len
    a.call_label("inc_scratch_a_32");
    a.ld_hl_mem(SCRATCH_B);
    a.emit(&[0x23]);
    a.ld_mem_hl(SCRATCH_B);
    a.emit(&[0x7C, 0xB5]);
    a.jr_nz_label("mem_copy_fwd_nc");
    a.ld_hl_mem(SCRATCH_B + 2);
    a.emit(&[0x23]);
    a.ld_mem_hl(SCRATCH_B + 2);
    a.label("mem_copy_fwd_nc");
    a.ld_hl_imm(SCRATCH_Q);
    a.call_label("dec_scratch_32_hl");
    a.jp_label("mem_copy_forward");

    a.label("mem_copy_backward");
    // Advance SCRATCH_A += len and SCRATCH_B += len, then pre-decrement each iteration!
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_Q);
    a.emit(&[0x19]);
    a.ld_mem_hl(SCRATCH_A);
    a.ld_hl_mem(SCRATCH_A + 2);
    a.ld_de_mem(SCRATCH_Q + 2);
    a.emit(&[0xED, 0x5A]);
    a.ld_mem_hl(SCRATCH_A + 2);

    a.ld_hl_mem(SCRATCH_B);
    a.ld_de_mem(SCRATCH_Q);
    a.emit(&[0x19]);
    a.ld_mem_hl(SCRATCH_B);
    a.ld_hl_mem(SCRATCH_B + 2);
    a.ld_de_mem(SCRATCH_Q + 2);
    a.emit(&[0xED, 0x5A]);
    a.ld_mem_hl(SCRATCH_B + 2);

    a.label("mem_copy_bwd_loop");
    a.ld_hl_mem(SCRATCH_Q);
    a.ld_de_mem(SCRATCH_Q + 2);
    a.emit(&[0x7C, 0xB5, 0xB2, 0xB3]);
    a.ret_z();
    a.ld_hl_imm(SCRATCH_A);
    a.call_label("dec_scratch_32_hl");
    a.ld_hl_imm(SCRATCH_B);
    a.call_label("dec_scratch_32_hl");
    a.ld_hl_imm(SCRATCH_Q);
    a.call_label("dec_scratch_32_hl");

    a.ld_hl_mem(SCRATCH_B);
    a.ld_de_mem(SCRATCH_B + 2);
    a.call_label("linear_ptr_dehl");
    a.emit(&[0x7E]);
    a.push_af();
    a.ld_hl_mem(SCRATCH_A);
    a.ld_de_mem(SCRATCH_A + 2);
    a.call_label("linear_ptr_dehl");
    a.pop_af();
    a.emit(&[0x77]);
    a.jr_label("mem_copy_bwd_loop");
}

pub(crate) fn emit_i64_and_i32_intrinsics(a: &mut Z80Asm) {
    // Shared scratchpad pop/push helpers:
    // `pop_ba_32`: pops top i32 into SCRATCH_B[0..4], next i32 into SCRATCH_A[0..4]
    a.label("pop_ba_32");
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_de_imm(SCRATCH_B);
    a.ld_bc_imm(4);
    a.ldir();
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_de_imm(SCRATCH_A);
    a.ld_bc_imm(4);
    a.ldir();
    a.ret();

    a.label("pop_a_32");
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_de_imm(SCRATCH_A);
    a.ld_bc_imm(4);
    a.ldir();
    a.ret();

    a.label("push_a_32");
    a.ld_hl_imm(SCRATCH_A);
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(4);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();

    a.label("pop_ba_64");
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_de_imm(SCRATCH_B);
    a.ld_bc_imm(8);
    a.ldir();
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_de_imm(SCRATCH_A);
    a.ld_bc_imm(8);
    a.ldir();
    a.ret();

    a.label("pop_a_64");
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_de_imm(SCRATCH_A);
    a.ld_bc_imm(8);
    a.ldir();
    a.ret();

    a.label("push_a_64");
    a.ld_hl_imm(SCRATCH_A);
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(8);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();

    // Generic N-byte (B = 4 or 8) operations on SCRATCH_A (and SCRATCH_B):
    // `add_n`: SCRATCH_A[0..B] += SCRATCH_B[0..B]
    a.label("add_n");
    a.ld_hl_imm(SCRATCH_A);
    a.ld_de_imm(SCRATCH_B);
    a.emit(&[0xAF]); // clear carry
    a.label("add_n_loop");
    a.emit(&[0x1A]); // LD A, (DE)
    a.emit(&[0x8E]); // ADC A, (HL)
    a.emit(&[0x77, 0x23, 0x13]); // LD (HL), A; INC HL; INC DE
    a.djnz_label("add_n_loop");
    a.ret();

    // `sub_n`: SCRATCH_A[0..B] -= SCRATCH_B[0..B]
    a.label("sub_n");
    a.ld_hl_imm(SCRATCH_A);
    a.ld_de_imm(SCRATCH_B);
    a.emit(&[0xAF]); // clear carry
    a.label("sub_n_loop");
    a.emit(&[0x7E, 0xEB, 0x9E, 0x23, 0xEB, 0x77, 0x23]); // LD A,(HL); EX DE,HL; SBC A,(HL); INC HL; EX DE,HL; LD (HL),A; INC HL
    a.djnz_label("sub_n_loop");
    a.ret();

    // `and_n`, `or_n`, `xor_n` on SCRATCH_A[0..B] with SCRATCH_B[0..B]
    for (name, op_byte) in [("and_n", 0xA6u8), ("or_n", 0xB6), ("xor_n", 0xAE)] {
        let lp = format!("{name}_lp");
        a.label(name);
        a.ld_hl_imm(SCRATCH_A);
        a.ld_de_imm(SCRATCH_B);
        a.label(&lp);
        a.emit(&[0x1A, op_byte, 0x77, 0x23, 0x13]); // LD A,(DE); OP (HL); LD (HL),A; INC HL; INC DE
        a.djnz_label(&lp);
        a.ret();
    }

    // `neg_hl_n`: two's-complement negate B bytes starting at HL (`0 - (HL..HL+B)`)
    a.label("neg_hl_n");
    a.emit(&[0xAF]); // clear carry
    a.label("neg_hl_n_lp");
    a.ld_a_imm(0);
    a.emit(&[0x9E, 0x77, 0x23]); // SBC A, (HL); LD (HL), A; INC HL
    a.djnz_label("neg_hl_n_lp");
    a.ret();

    // `is_zero_hl_n`: checks if B bytes at HL are all 0 -> Z=1 if all zero, Z=0 otherwise
    a.label("is_zero_hl_n");
    a.emit(&[0xAF]); // A = 0
    a.label("is_zero_lp");
    a.emit(&[0xB6, 0x23]); // OR (HL); INC HL
    a.djnz_label("is_zero_lp");
    a.emit(&[0xB7]); // OR A -> Z=1 iff all 0
    a.ret();

    // `cmp_u_n`: unsigned compare SCRATCH_A[0..B] vs SCRATCH_B[0..B] (HL = &A[B-1], DE = &B[B-1], B = width):
    //   Sets Z=1, C=0 if A == B; Z=0, C=1 if A < B; Z=0, C=0 if A > B!
    a.label("cmp_u_top");
    a.label("cmp_u_lp");
    a.emit(&[0x1A]); // LD A, (DE) = B[k]
    a.emit(&[0x4F]); // LD C, A
    a.emit(&[0x7E]); // LD A, (HL) = A[k]
    a.emit(&[0xB9]); // CP C -> A[k] - B[k]
    a.ret_nz(); // C=1 if A[k] < B[k], C=0 if A[k] > B[k]!
    a.emit(&[0x2B, 0x1B]); // DEC HL; DEC DE
    a.djnz_label("cmp_u_lp");
    a.emit(&[0xAF]); // A == B -> Z=1, C=0!
    a.ret();

    // `cmp_u32`, `cmp_s32`, `cmp_u64`, `cmp_s64`
    a.label("cmp_u32");
    a.ld_hl_imm(SCRATCH_A + 3);
    a.ld_de_imm(SCRATCH_B + 3);
    a.ld_b_imm(4);
    a.jp_label("cmp_u_top");

    a.label("cmp_s32");
    a.ld_a_mem(SCRATCH_A + 3);
    a.emit(&[0xEE, 0x80]); // XOR 0x80
    a.ld_mem_a(SCRATCH_A + 3);
    a.ld_a_mem(SCRATCH_B + 3);
    a.emit(&[0xEE, 0x80]);
    a.ld_mem_a(SCRATCH_B + 3);
    a.jp_label("cmp_u32");

    a.label("cmp_u64");
    a.ld_hl_imm(SCRATCH_A + 7);
    a.ld_de_imm(SCRATCH_B + 7);
    a.ld_b_imm(8);
    a.jp_label("cmp_u_top");

    a.label("cmp_s64");
    a.ld_a_mem(SCRATCH_A + 7);
    a.emit(&[0xEE, 0x80]);
    a.ld_mem_a(SCRATCH_A + 7);
    a.ld_a_mem(SCRATCH_B + 7);
    a.emit(&[0xEE, 0x80]);
    a.ld_mem_a(SCRATCH_B + 7);
    a.jp_label("cmp_u64");

    // Flag-to-boolean push tails after `cmp_*`:
    //   eq: Z=1 -> 1 else 0
    //   ne: Z=0 -> 1 else 0
    //   lt: C=1 -> 1 else 0
    //   ge: C=0 -> 1 else 0
    //   le: C=1 or Z=1 -> 1 else 0
    //   gt: C=0 and Z=0 -> 1 else 0
    a.label("push_if_z");
    a.ld_a_imm(1);
    a.jr_z_label("p_bool");
    a.emit(&[0xAF]);
    a.label("p_bool");
    a.jp_label("op_const_u8");

    a.label("push_if_nz");
    a.ld_a_imm(1);
    a.jr_nz_label("p_bool");
    a.emit(&[0xAF]);
    a.jp_label("op_const_u8");

    a.label("push_if_c");
    a.ld_a_imm(1);
    a.jr_c_label("p_bool");
    a.emit(&[0xAF]);
    a.jp_label("op_const_u8");

    a.label("push_if_nc");
    a.ld_a_imm(1);
    a.jr_nc_label("p_bool");
    a.emit(&[0xAF]);
    a.jp_label("op_const_u8");

    a.label("push_if_le");
    a.ld_a_imm(1);
    a.jr_c_label("p_bool");
    a.jr_z_label("p_bool");
    a.emit(&[0xAF]);
    a.jp_label("op_const_u8");

    a.label("push_if_gt");
    a.ld_a_imm(0);
    a.jr_c_label("p_bool");
    a.jr_z_label("p_bool");
    a.ld_a_imm(1);
    a.jp_label("op_const_u8");

    // --- i32 & i64 Comparisons ---
    a.label("op_i32_eqz");
    a.call_label("op_pop_bool");
    a.jp_label("push_if_z");

    a.label("op_i64_eqz");
    a.call_label("pop_a_64");
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(8);
    a.call_label("is_zero_hl_n");
    a.jp_label("push_if_z");

    for (op_name, pop_fn, cmp_fn, tail) in [
        ("op_i32_eq", "pop_ba_32", "cmp_u32", "push_if_z"),
        ("op_i32_ne", "pop_ba_32", "cmp_u32", "push_if_nz"),
        ("op_i32_lt_u", "pop_ba_32", "cmp_u32", "push_if_c"),
        ("op_i32_lt_s", "pop_ba_32", "cmp_s32", "push_if_c"),
        ("op_i32_gt_u", "pop_ba_32", "cmp_u32", "push_if_gt"),
        ("op_i32_gt_s", "pop_ba_32", "cmp_s32", "push_if_gt"),
        ("op_i32_le_u", "pop_ba_32", "cmp_u32", "push_if_le"),
        ("op_i32_le_s", "pop_ba_32", "cmp_s32", "push_if_le"),
        ("op_i32_ge_u", "pop_ba_32", "cmp_u32", "push_if_nc"),
        ("op_i32_ge_s", "pop_ba_32", "cmp_s32", "push_if_nc"),
        ("op_i64_eq", "pop_ba_64", "cmp_u64", "push_if_z"),
        ("op_i64_ne", "pop_ba_64", "cmp_u64", "push_if_nz"),
        ("op_i64_lt_u", "pop_ba_64", "cmp_u64", "push_if_c"),
        ("op_i64_lt_s", "pop_ba_64", "cmp_s64", "push_if_c"),
        ("op_i64_gt_u", "pop_ba_64", "cmp_u64", "push_if_gt"),
        ("op_i64_gt_s", "pop_ba_64", "cmp_s64", "push_if_gt"),
        ("op_i64_le_u", "pop_ba_64", "cmp_u64", "push_if_le"),
        ("op_i64_le_s", "pop_ba_64", "cmp_s64", "push_if_le"),
        ("op_i64_ge_u", "pop_ba_64", "cmp_u64", "push_if_nc"),
        ("op_i64_ge_s", "pop_ba_64", "cmp_s64", "push_if_nc"),
    ] {
        a.label(op_name);
        a.call_label(pop_fn);
        a.call_label(cmp_fn);
        a.jp_label(tail);
    }

    // --- Fast In-Place i32 Add / Sub / Bitwise on `(IY)` + 64-bit Scratchpad Ops ---
    // After `IY -= 4`: lhs is `(IY-4 .. IY-1)` (`0xFC..0xFF`), rhs is `(IY+0 .. IY+3)` (`0x00..0x03`)!
    a.label("op_i32_add");
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]); // ADD IY, BC
    a.emit(&[
        0xFD, 0x7E, 0xFC, 0xFD, 0x86, 0x00, 0xFD, 0x77, 0xFC, // b0: ADD
        0xFD, 0x7E, 0xFD, 0xFD, 0x8E, 0x01, 0xFD, 0x77, 0xFD, // b1: ADC
        0xFD, 0x7E, 0xFE, 0xFD, 0x8E, 0x02, 0xFD, 0x77, 0xFE, // b2: ADC
        0xFD, 0x7E, 0xFF, 0xFD, 0x8E, 0x03, 0xFD, 0x77, 0xFF, // b3: ADC
    ]);
    a.ret();

    a.label("op_i32_sub");
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]);
    a.emit(&[
        0xFD, 0x7E, 0xFC, 0xFD, 0x96, 0x00, 0xFD, 0x77, 0xFC, // b0: SUB
        0xFD, 0x7E, 0xFD, 0xFD, 0x9E, 0x01, 0xFD, 0x77, 0xFD, // b1: SBC
        0xFD, 0x7E, 0xFE, 0xFD, 0x9E, 0x02, 0xFD, 0x77, 0xFE, // b2: SBC
        0xFD, 0x7E, 0xFF, 0xFD, 0x9E, 0x03, 0xFD, 0x77, 0xFF, // b3: SBC
    ]);
    a.ret();

    for (name, iy_alu) in [
        ("op_i32_and", 0xA6u8),
        ("op_i32_or", 0xB6),
        ("op_i32_xor", 0xAE),
    ] {
        a.label(name);
        a.ld_bc_imm(0xFFFC);
        a.emit(&[0xFD, 0x09]);
        a.emit(&[
            0xFD, 0x7E, 0xFC, 0xFD, iy_alu, 0x00, 0xFD, 0x77, 0xFC, 0xFD, 0x7E, 0xFD, 0xFD, iy_alu,
            0x01, 0xFD, 0x77, 0xFD, 0xFD, 0x7E, 0xFE, 0xFD, iy_alu, 0x02, 0xFD, 0x77, 0xFE, 0xFD,
            0x7E, 0xFF, 0xFD, iy_alu, 0x03, 0xFD, 0x77, 0xFF,
        ]);
        a.ret();
    }

    for (op_name, pop_fn, width, work_fn, push_fn) in [
        ("op_i64_add", "pop_ba_64", 8u8, "add_n", "push_a_64"),
        ("op_i64_sub", "pop_ba_64", 8, "sub_n", "push_a_64"),
        ("op_i64_and", "pop_ba_64", 8, "and_n", "push_a_64"),
        ("op_i64_or", "pop_ba_64", 8, "or_n", "push_a_64"),
        ("op_i64_xor", "pop_ba_64", 8, "xor_n", "push_a_64"),
    ] {
        a.label(op_name);
        a.call_label(pop_fn);
        a.ld_b_imm(width);
        a.call_label(work_fn);
        a.jp_label(push_fn);
    }

    // --- 1-bit Multi-Byte Shift/Rotate Primitives on HL (width = B bytes) ---
    // `shl1_hl_b`: shifts B bytes at (HL..HL+B) left by 1 bit (Carry out = old MSB)
    a.label("shl1_hl_b");
    a.emit(&[0xAF]); // clear carry
    a.label("shl1_lp");
    a.emit(&[0xCB, 0x16, 0x23]); // RL (HL); INC HL
    a.djnz_label("shl1_lp");
    a.ret();

    // `shr1_u_top_b`: shifts B bytes ending at HL (`&arr[B-1]`) right logically by 1 bit (Carry out = old LSB)
    a.label("shr1_u_top_b");
    a.emit(&[0xAF]); // clear carry
    a.label("shr1_u_lp");
    a.emit(&[0xCB, 0x1E, 0x2B]); // RR (HL); DEC HL
    a.djnz_label("shr1_u_lp");
    a.ret();

    // `shr1_s_top_b`: shifts B bytes ending at HL (`&arr[B-1]`) right arithmetically by 1 bit
    a.label("shr1_s_top_b");
    a.emit(&[0xCB, 0x2E]); // SRA (HL) on top byte!
    a.emit(&[0x05]); // DEC B
    a.ret_z();
    a.emit(&[0x2B]); // DEC HL
    a.label("shr1_s_lp");
    a.emit(&[0xCB, 0x1E, 0x2B]); // RR (HL); DEC HL
    a.djnz_label("shr1_s_lp");
    a.ret();

    // `rotl1_a_b`: rotates B bytes at SCRATCH_A[0..B] left by 1 bit
    a.label("rotl1_a_b");
    a.push_bc();
    a.ld_hl_imm(SCRATCH_A);
    a.call_label("shl1_hl_b");
    a.pop_bc();
    a.ret_nc();
    a.ld_hl_imm(SCRATCH_A);
    a.emit(&[0xCB, 0xC6]); // SET 0, (HL)
    a.ret();

    // `rotr1_a_b`: rotates B bytes at SCRATCH_A[0..B] right by 1 bit (C = B - 1 offset of top byte)
    a.label("rotr1_a_b");
    a.push_bc();
    a.ld_hl_imm(SCRATCH_A);
    a.emit(&[0x78, 0x3D, 0x4F]); // C = B - 1
    a.ld_b_imm(0);
    a.emit(&[0x09]); // HL = &SCRATCH_A[width - 1]
    a.pop_bc();
    a.push_hl();
    a.push_bc();
    a.call_label("shr1_u_top_b");
    a.pop_bc();
    a.pop_hl(); // HL = &SCRATCH_A[width - 1]
    a.ret_nc();
    a.emit(&[0xCB, 0xFE]); // SET 7, (HL)
    a.ret();

    // --- Shifts & Rotates for i32 (mask 31) and i64 (mask 63) ---
    emit_shift_family(a, true);
    emit_shift_family(a, false);

    // --- clz, ctz, popcnt (i32 & i64) ---
    emit_bitcounts(a, 4, "op_i32_clz", "op_i32_ctz", "op_i32_popcnt", true);
    emit_bitcounts(a, 8, "op_i64_clz", "op_i64_ctz", "op_i64_popcnt", false);

    // --- 32-bit & 64-bit Multiplication (`op_i32_mul`, `op_i64_mul`) ---
    emit_mul(a, 4, "op_i32_mul", "pop_ba_32", "push_q_32");
    emit_mul(a, 8, "op_i64_mul", "pop_ba_64", "push_q_64");

    // --- 32-bit & 64-bit Unsigned and Signed Division / Remainder ---
    emit_div_rem(a, 4, "32");
    emit_div_rem(a, 8, "64");

    // --- Conversions & Sign-Extension (`sign-ext` + `i32.wrap_i64` + `i64.extend_i32_*`) ---
    a.label("op_i32_wrap_i64");
    a.call_label("pop_a_64");
    a.jp_label("push_a_32");

    a.label("op_i64_extend_i32_u");
    a.call_label("pop_a_32");
    a.ld_hl_imm(0);
    a.ld_mem_hl(SCRATCH_A + 4);
    a.ld_mem_hl(SCRATCH_A + 6);
    a.jp_label("push_a_64");

    a.label("op_i64_extend_i32_s");
    a.call_label("pop_a_32");
    a.ld_hl_imm(SCRATCH_A + 3);
    a.ld_b_imm(4);
    a.call_label("sext_from_hl");
    a.jp_label("push_a_64");

    a.label("op_i32_extend8_s");
    a.call_label("pop_a_32");
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(3);
    a.call_label("sext_from_hl");
    a.jp_label("push_a_32");

    a.label("op_i32_extend16_s");
    a.call_label("pop_a_32");
    a.ld_hl_imm(SCRATCH_A + 1);
    a.ld_b_imm(2);
    a.call_label("sext_from_hl");
    a.jp_label("push_a_32");

    a.label("op_i64_extend8_s");
    a.call_label("pop_a_64");
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(7);
    a.call_label("sext_from_hl");
    a.jp_label("push_a_64");

    a.label("op_i64_extend16_s");
    a.call_label("pop_a_64");
    a.ld_hl_imm(SCRATCH_A + 1);
    a.ld_b_imm(6);
    a.call_label("sext_from_hl");
    a.jp_label("push_a_64");

    a.label("op_i64_extend32_s");
    a.call_label("pop_a_64");
    a.ld_hl_imm(SCRATCH_A + 3);
    a.ld_b_imm(4);
    a.call_label("sext_from_hl");
    a.jp_label("push_a_64");

    // Float sign-bit ops (pure bitwise manipulation on IEEE-754 sign bit!)
    a.label("op_f32_abs");
    a.call_label("pop_a_32");
    a.ld_a_mem(SCRATCH_A + 3);
    a.emit(&[0xE6, 0x7F]);
    a.ld_mem_a(SCRATCH_A + 3);
    a.jp_label("push_a_32");

    a.label("op_f32_neg");
    a.call_label("pop_a_32");
    a.ld_a_mem(SCRATCH_A + 3);
    a.emit(&[0xEE, 0x80]);
    a.ld_mem_a(SCRATCH_A + 3);
    a.jp_label("push_a_32");

    a.label("op_f32_copysign");
    a.call_label("pop_ba_32");
    a.ld_a_mem(SCRATCH_B + 3);
    a.emit(&[0xE6, 0x80, 0x47]); // B = sign(rhs)
    a.ld_a_mem(SCRATCH_A + 3);
    a.emit(&[0xE6, 0x7F, 0xB0]); // (lhs & 0x7F) | sign(rhs)
    a.ld_mem_a(SCRATCH_A + 3);
    a.jp_label("push_a_32");

    a.label("op_f64_abs");
    a.call_label("pop_a_64");
    a.ld_a_mem(SCRATCH_A + 7);
    a.emit(&[0xE6, 0x7F]);
    a.ld_mem_a(SCRATCH_A + 7);
    a.jp_label("push_a_64");

    a.label("op_f64_neg");
    a.call_label("pop_a_64");
    a.ld_a_mem(SCRATCH_A + 7);
    a.emit(&[0xEE, 0x80]);
    a.ld_mem_a(SCRATCH_A + 7);
    a.jp_label("push_a_64");

    a.label("op_f64_copysign");
    a.call_label("pop_ba_64");
    a.ld_a_mem(SCRATCH_B + 7);
    a.emit(&[0xE6, 0x80, 0x47]);
    a.ld_a_mem(SCRATCH_A + 7);
    a.emit(&[0xE6, 0x7F, 0xB0]);
    a.ld_mem_a(SCRATCH_A + 7);
    a.jp_label("push_a_64");
}

fn emit_shift_family(a: &mut Z80Asm, is_32: bool) {
    let (ty, width, mask, pop_fn, push_fn) = if is_32 {
        ("i32", 4u8, 0x1Fu8, "pop_ba_32", "push_a_32")
    } else {
        ("i64", 8u8, 0x3Fu8, "pop_ba_64", "push_a_64")
    };

    // shl (with whole-byte fast path while count >= 8)
    let shl_name = format!("op_{ty}_shl");
    let shl_bchk = format!("{ty}_shl_bchk");
    let shl_bits = format!("{ty}_shl_bits");
    let shl_lp = format!("{ty}_shl_lp");
    let shl_done = format!("{ty}_shl_done");
    a.label(&shl_name);
    a.call_label(pop_fn);
    a.ld_a_mem(SCRATCH_B);
    a.emit(&[0xE6, mask]);
    a.jr_z_label(&shl_done);
    a.emit(&[0x4F]); // C = count
    a.label(&shl_bchk);
    a.emit(&[0x79, 0xFE, 0x08]); // LD A, C; CP 8
    a.jr_c_label(&shl_bits);
    a.emit(&[0xD6, 0x08, 0x4F]); // SUB 8; LD C, A
    a.push_bc();
    a.ld_hl_imm(SCRATCH_A + u16::from(width - 2));
    a.ld_de_imm(SCRATCH_A + u16::from(width - 1));
    a.ld_bc_imm(u16::from(width - 1));
    a.lddr();
    a.emit(&[0xAF]);
    a.ld_mem_a(SCRATCH_A);
    a.pop_bc();
    a.jr_label(&shl_bchk);
    a.label(&shl_bits);
    a.emit(&[0x79, 0xB7]); // C == 0?
    a.jr_z_label(&shl_done);
    a.label(&shl_lp);
    a.push_bc();
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(width);
    a.call_label("shl1_hl_b");
    a.pop_bc();
    a.emit(&[0x0D]); // DEC C
    a.jr_nz_label(&shl_lp);
    a.label(&shl_done);
    a.jp_label(push_fn);

    // shr_u & shr_s (with whole-byte fast path while count >= 8)
    for (suffix, signed, step_fn) in [
        ("shr_u", false, "shr1_u_top_b"),
        ("shr_s", true, "shr1_s_top_b"),
    ] {
        let name = format!("op_{ty}_{suffix}");
        let bchk = format!("{ty}_{suffix}_bchk");
        let bits = format!("{ty}_{suffix}_bits");
        let fill_ready = format!("{ty}_{suffix}_fill");
        let lp = format!("{ty}_{suffix}_lp");
        let done = format!("{ty}_{suffix}_done");
        a.label(&name);
        a.call_label(pop_fn);
        a.ld_a_mem(SCRATCH_B);
        a.emit(&[0xE6, mask]);
        a.jr_z_label(&done);
        a.emit(&[0x4F]); // C = count
        a.label(&bchk);
        a.emit(&[0x79, 0xFE, 0x08]);
        a.jr_c_label(&bits);
        a.emit(&[0xD6, 0x08, 0x4F]);
        a.push_bc();
        if signed {
            a.ld_a_mem(SCRATCH_A + u16::from(width - 1));
            a.emit(&[0x17]); // RLA -> C = sign bit
            a.ld_a_imm(0);
            a.jr_nc_label(&fill_ready);
            a.ld_a_imm(0xFF);
            a.label(&fill_ready);
            a.push_af();
        }
        a.ld_hl_imm(SCRATCH_A + 1);
        a.ld_de_imm(SCRATCH_A);
        a.ld_bc_imm(u16::from(width - 1));
        a.ldir();
        if signed {
            a.pop_af();
        } else {
            a.emit(&[0xAF]);
        }
        a.ld_mem_a(SCRATCH_A + u16::from(width - 1));
        a.pop_bc();
        a.jr_label(&bchk);
        a.label(&bits);
        a.emit(&[0x79, 0xB7]);
        a.jr_z_label(&done);
        a.label(&lp);
        a.push_bc();
        a.ld_hl_imm(SCRATCH_A + u16::from(width - 1));
        a.ld_b_imm(width);
        a.call_label(step_fn);
        a.pop_bc();
        a.emit(&[0x0D]);
        a.jr_nz_label(&lp);
        a.label(&done);
        a.jp_label(push_fn);
    }

    // rotl & rotr
    for (suffix, step_fn) in [("rotl", "rotl1_a_b"), ("rotr", "rotr1_a_b")] {
        let name = format!("op_{ty}_{suffix}");
        let lp = format!("{ty}_{suffix}_lp");
        let done = format!("{ty}_{suffix}_done");
        a.label(&name);
        a.call_label(pop_fn);
        a.ld_a_mem(SCRATCH_B);
        a.emit(&[0xE6, mask]);
        a.jr_z_label(&done);
        a.emit(&[0x4F]);
        a.label(&lp);
        a.push_bc();
        a.ld_b_imm(width);
        a.call_label(step_fn);
        a.pop_bc();
        a.emit(&[0x0D]);
        a.jr_nz_label(&lp);
        a.label(&done);
        a.jp_label(push_fn);
    }
}

fn emit_bitcounts(
    a: &mut Z80Asm,
    width: u8,
    clz_name: &str,
    ctz_name: &str,
    pop_name: &str,
    is_32: bool,
) {
    let pop_fn = if is_32 { "pop_a_32" } else { "pop_a_64" };
    let push_res = |a: &mut Z80Asm, is_32: bool| {
        // C holds the 0..=64 bit count -> push as i32 or i64!
        a.emit(&[0x79]); // LD A, C
        a.call_label("op_const_u8");
        if !is_32 {
            a.call_label("op_const_zero");
        }
        a.ret();
    };
    let total_bits = width * 8;

    // clz
    let clz_lp = format!("{clz_name}_lp");
    let clz_end = format!("{clz_name}_end");
    a.label(clz_name);
    a.call_label(pop_fn);
    a.ld_c_imm(0);
    a.label(&clz_lp);
    a.emit(&[0x79, 0xFE, total_bits]); // CP total_bits
    a.jr_z_label(&clz_end);
    // Test MSB of SCRATCH_A[width - 1]
    a.ld_a_mem(SCRATCH_A + u16::from(width - 1));
    a.emit(&[0xCB, 0x7F]); // BIT 7, A
    a.jr_nz_label(&clz_end);
    a.emit(&[0x0C]); // INC C
    a.push_bc();
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(width);
    a.call_label("shl1_hl_b");
    a.pop_bc();
    a.jr_label(&clz_lp);
    a.label(&clz_end);
    push_res(a, is_32);

    // ctz
    let ctz_lp = format!("{ctz_name}_lp");
    let ctz_end = format!("{ctz_name}_end");
    a.label(ctz_name);
    a.call_label(pop_fn);
    a.ld_c_imm(0);
    a.label(&ctz_lp);
    a.emit(&[0x79, 0xFE, total_bits]);
    a.jr_z_label(&ctz_end);
    a.ld_a_mem(SCRATCH_A);
    a.emit(&[0xCB, 0x47]); // BIT 0, A
    a.jr_nz_label(&ctz_end);
    a.emit(&[0x0C]);
    a.push_bc();
    a.ld_hl_imm(SCRATCH_A + u16::from(width - 1));
    a.ld_b_imm(width);
    a.call_label("shr1_u_top_b");
    a.pop_bc();
    a.jr_label(&ctz_lp);
    a.label(&ctz_end);
    push_res(a, is_32);

    // popcnt
    let pc_byte = format!("{pop_name}_byte");
    let pc_bit = format!("{pop_name}_bit");
    let pc_skip = format!("{pop_name}_skip");
    a.label(pop_name);
    a.call_label(pop_fn);
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(width);
    a.ld_c_imm(0);
    a.label(&pc_byte);
    a.emit(&[0x56, 0x1E, 0x08]); // LD D, (HL); LD E, 8
    a.label(&pc_bit);
    a.emit(&[0xCB, 0x3A]); // SRL D
    a.jr_nc_label(&pc_skip);
    a.emit(&[0x0C]); // INC C
    a.label(&pc_skip);
    a.emit(&[0x1D]); // DEC E
    a.jr_nz_label(&pc_bit);
    a.emit(&[0x23]); // INC HL
    a.djnz_label(&pc_byte);
    push_res(a, is_32);
}

fn emit_mul(a: &mut Z80Asm, width: u8, name: &str, pop_fn: &str, push_fn: &str) {
    let zero_lp = format!("{name}_zero");
    let bit_lp = format!("{name}_bit");
    let no_add = format!("{name}_noadd");
    let add_lp = format!("{name}_addlp");

    a.label(name);
    a.call_label(pop_fn);
    // Zero SCRATCH_Q[0..width]
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_b_imm(width);
    a.emit(&[0xAF]);
    a.label(&zero_lp);
    a.emit(&[0x77, 0x23]);
    a.djnz_label(&zero_lp);

    a.ld_c_imm(width * 8);
    a.label(&bit_lp);
    // Early-exit as soon as remaining multiplier bits in SCRATCH_B are all zero!
    a.push_bc();
    a.ld_hl_imm(SCRATCH_B);
    a.ld_b_imm(width);
    a.call_label("is_zero_hl_n");
    a.pop_bc();
    a.jp_z_label(push_fn);

    a.ld_a_mem(SCRATCH_B);
    a.emit(&[0xCB, 0x47]); // BIT 0, A
    a.jr_z_label(&no_add);
    // SCRATCH_Q += SCRATCH_A
    a.push_bc();
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_de_imm(SCRATCH_A);
    a.ld_b_imm(width);
    a.emit(&[0xAF]);
    a.label(&add_lp);
    a.emit(&[0x1A, 0x8E, 0x77, 0x23, 0x13]); // LD A,(DE); ADC A,(HL); LD (HL),A; INC HL; INC DE
    a.djnz_label(&add_lp);
    a.pop_bc();

    a.label(&no_add);
    a.push_bc();
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(width);
    a.call_label("shl1_hl_b");
    a.ld_hl_imm(SCRATCH_B + u16::from(width - 1));
    a.ld_b_imm(width);
    a.call_label("shr1_u_top_b");
    a.pop_bc();
    a.emit(&[0x0D]); // DEC C
    a.jr_nz_label(&bit_lp);
    a.jp_label(push_fn);
}

fn emit_div_rem(a: &mut Z80Asm, width: u8, tag: &str) {
    let pop_fn = if width == 4 { "pop_ba_32" } else { "pop_ba_64" };
    let push_q = if width == 4 { "push_q_32" } else { "push_q_64" };
    let udiv = format!("udiv_{tag}");
    let udiv_zero = format!("udiv_{tag}_zero");
    let udiv_lp = format!("udiv_{tag}_lp");
    let udiv_rl = format!("udiv_{tag}_rl");
    let udiv_sub = format!("udiv_{tag}_sub");
    let udiv_sub_lp = format!("udiv_{tag}_sublp");
    let udiv_nosub = format!("udiv_{tag}_nosub");

    // `udiv_<tag>`: unsigned restoring division of SCRATCH_A[0..width] by SCRATCH_B[0..width]
    //   -> quotient in SCRATCH_Q[0..width], remainder in SCRATCH_R[0..width]. Traps if SCRATCH_B == 0!
    a.label(&udiv);
    a.ld_hl_imm(SCRATCH_B);
    a.ld_b_imm(width);
    a.call_label("is_zero_hl_n");
    a.jp_z_label("op_trap");

    // Zero SCRATCH_Q and SCRATCH_R (16 bytes total)
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_b_imm(16);
    a.emit(&[0xAF]);
    a.label(&udiv_zero);
    a.emit(&[0x77, 0x23]);
    a.djnz_label(&udiv_zero);

    a.ld_c_imm(width * 8);
    a.label(&udiv_lp);
    a.push_bc();
    // 1. Shift SCRATCH_Q left by 1
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_b_imm(width);
    a.call_label("shl1_hl_b");
    // 2. Shift SCRATCH_A left by 1 -> MSB enters Carry!
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(width);
    a.call_label("shl1_hl_b");
    // 3. Rotate that Carry into LSB of SCRATCH_R, capturing 65th/33rd bit Carry out!
    a.ld_hl_imm(SCRATCH_R);
    a.ld_b_imm(width);
    a.label(&udiv_rl);
    a.emit(&[0xCB, 0x16, 0x23]); // RL (HL); INC HL
    a.djnz_label(&udiv_rl);
    // If Carry out == 1 (high bit overflowed past width), R >= B is guaranteed!
    a.jr_c_label(&udiv_sub);
    // Compare SCRATCH_R[0..width] vs SCRATCH_B[0..width] unsigned
    a.ld_hl_imm(SCRATCH_R + u16::from(width - 1));
    a.ld_de_imm(SCRATCH_B + u16::from(width - 1));
    a.ld_b_imm(width);
    a.call_label("cmp_u_top");
    a.jr_c_label(&udiv_nosub); // R < B

    a.label(&udiv_sub);
    // SCRATCH_R -= SCRATCH_B, SCRATCH_Q[0] |= 1
    a.ld_hl_imm(SCRATCH_R);
    a.ld_de_imm(SCRATCH_B);
    a.ld_b_imm(width);
    a.emit(&[0xAF]);
    a.label(&udiv_sub_lp);
    a.emit(&[0x7E, 0xEB, 0x9E, 0x23, 0xEB, 0x77, 0x23]);
    a.djnz_label(&udiv_sub_lp);
    a.ld_hl_imm(SCRATCH_Q);
    a.emit(&[0xCB, 0xC6]); // SET 0, (HL)

    a.label(&udiv_nosub);
    a.pop_bc();
    a.emit(&[0x0D]); // DEC C
    a.jr_nz_label(&udiv_lp);
    a.ret();

    // Helper: copy SCRATCH_R[0..width] -> SCRATCH_Q[0..width]
    let copy_r_to_q = format!("copy_r_to_q_{tag}");
    a.label(&copy_r_to_q);
    a.ld_hl_imm(SCRATCH_R);
    a.ld_de_imm(SCRATCH_Q);
    a.ld_bc_imm(u16::from(width));
    a.ldir();
    a.ret();

    // Unsigned ops: `op_i32_div_u`, `op_i32_rem_u` / `op_i64_div_u`, `op_i64_rem_u`
    a.label(&format!("op_i{tag}_div_u"));
    a.call_label(pop_fn);
    a.call_label(&udiv);
    a.jp_label(push_q);

    a.label(&format!("op_i{tag}_rem_u"));
    a.call_label(pop_fn);
    a.call_label(&udiv);
    a.call_label(&copy_r_to_q);
    a.jp_label(push_q);

    // Signed abs preparation helper: records bit 0 = neg_q (sign_a ^ sign_b), bit 1 = neg_r (sign_a) in SIGN_TMP,
    // and negates SCRATCH_A / SCRATCH_B in place if negative!
    let prep_s = format!("prep_sdiv_{tag}");
    let a_pos = format!("prep_a_pos_{tag}");
    let b_pos = format!("prep_b_pos_{tag}");
    a.label(&prep_s);
    a.ld_a_mem(SCRATCH_A + u16::from(width - 1));
    a.emit(&[0xE6, 0x80, 0x47]); // B = sign_a (0x80 or 0)
    a.ld_a_mem(SCRATCH_B + u16::from(width - 1));
    a.emit(&[0xE6, 0x80, 0x4F]); // C = sign_b (0x80 or 0)
    // Build SIGN_TMP: bit 0 = (B ^ C) != 0, bit 1 = B != 0
    a.emit(&[0x78, 0xA9]); // A = B ^ C
    a.ld_d_imm(0);
    a.jr_z_label(&format!("nq_z_{tag}"));
    a.emit(&[0x14]); // INC D (bit 0 = 1)
    a.label(&format!("nq_z_{tag}"));
    a.emit(&[0x78, 0xB7]); // A = B; OR A
    a.jr_z_label(&format!("nr_z_{tag}"));
    a.emit(&[0xCB, 0xCA]); // SET 1, D
    a.label(&format!("nr_z_{tag}"));
    a.emit(&[0x7A]); // LD A, D
    a.ld_mem_a(SIGN_TMP);

    a.emit(&[0xCB, 0x4A]); // BIT 1, D (was A negative?)
    a.jr_z_label(&a_pos);
    a.push_bc();
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(width);
    a.call_label("neg_hl_n");
    a.pop_bc();
    a.label(&a_pos);

    a.emit(&[0x79, 0xB7]); // was B negative? (C != 0)
    a.jr_z_label(&b_pos);
    a.ld_hl_imm(SCRATCH_B);
    a.ld_b_imm(width);
    a.call_label("neg_hl_n");
    a.label(&b_pos);
    a.ret();

    // `op_i<tag>_div_s`: check INT_MIN / -1 overflow trap, then prep_s + udiv + optional negate Q!
    let div_s_ok = format!("div_s_ok_{tag}");
    let chk_b_ff = format!("chk_b_ff_{tag}");
    let chk_a_z = format!("chk_a_z_{tag}");
    let div_s_done = format!("div_s_done_{tag}");
    a.label(&format!("op_i{tag}_div_s"));
    a.call_label(pop_fn);
    // Check if SCRATCH_B == -1 (all 0xFF) AND SCRATCH_A == INT_MIN (top byte 0x80, lower bytes 0x00)
    a.ld_hl_imm(SCRATCH_B);
    a.ld_b_imm(width);
    a.label(&chk_b_ff);
    a.emit(&[0x7E, 0xFE, 0xFF]); // LD A, (HL); CP 0xFF
    a.jr_nz_label(&div_s_ok);
    a.emit(&[0x23]);
    a.djnz_label(&chk_b_ff);
    // B is -1; check A == INT_MIN
    a.ld_a_mem(SCRATCH_A + u16::from(width - 1));
    a.emit(&[0xFE, 0x80]);
    a.jr_nz_label(&div_s_ok);
    a.ld_hl_imm(SCRATCH_A);
    a.ld_b_imm(width - 1);
    a.label(&chk_a_z);
    a.emit(&[0x7E, 0xB7]);
    a.jr_nz_label(&div_s_ok);
    a.emit(&[0x23]);
    a.djnz_label(&chk_a_z);
    a.jp_label("op_trap"); // INT_MIN / -1 traps per Wasm spec!

    a.label(&div_s_ok);
    a.call_label(&prep_s);
    a.call_label(&udiv);
    a.ld_a_mem(SIGN_TMP);
    a.emit(&[0xCB, 0x47]); // BIT 0, A (neg_q)
    a.jr_z_label(&div_s_done);
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_b_imm(width);
    a.call_label("neg_hl_n");
    a.label(&div_s_done);
    a.jp_label(push_q);

    // `op_i<tag>_rem_s`: check B == 0 (udiv checks it), prep_s + udiv + copy R->Q + optional negate!
    let rem_s_done = format!("rem_s_done_{tag}");
    a.label(&format!("op_i{tag}_rem_s"));
    a.call_label(pop_fn);
    a.call_label(&prep_s);
    a.call_label(&udiv);
    a.call_label(&copy_r_to_q);
    a.ld_a_mem(SIGN_TMP);
    a.emit(&[0xCB, 0x4F]); // BIT 1, A (neg_r)
    a.jr_z_label(&rem_s_done);
    a.ld_hl_imm(SCRATCH_Q);
    a.ld_b_imm(width);
    a.call_label("neg_hl_n");
    a.label(&rem_s_done);
    a.jp_label(push_q);
}
