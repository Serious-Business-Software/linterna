//! Sharp SM83 Bank-0 implementations of all 73 WebAssembly `VmOp`s and 19 `MemOp`s.

use crate::sm83_asm::{Cond, Label, Reg8, Reg16, Sm83Asm, StackReg16};
use crate::sm83_runtime::{
    HR_A, HR_ADDR, HR_B, HR_CNT, HR_MEM_OP, HR_Q, HR_R, HR_SIGN_Q, HR_SIGN_R, HR_TMP0, HR_TMP1,
    HR_WFP, HR_WLP, HR_WSB, HR_WSP, VM_OP_COUNT, VmOp, WRAM_LOCALS_STACK_END, WRAM_MEM_PAGES,
};

pub struct CoreLabels {
    pub trap: Label,
    pub sram_read_byte: Label,
    pub push_hr_a: Label,
    pub push_hr_a_u32: Label,
    pub pop_hr_a: Label,
    pub pop_hr_b: Label,
    pub pop_ba: Label,
    pub pop_cond_z: Label,
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub fn emit_frame_and_vm_ops(
    a: &mut Sm83Asm,
    core: &CoreLabels,
    lbl_enter_frame: Label,
    lbl_leave_frame_0: Label,
    lbl_leave_frame_1: Label,
    lbl_unwind_0: Label,
    lbl_unwind_1: Label,
    lbl_rst_vm_op: Label,
    lbl_rst_mem_op: Label,
    max_pages: u8,
) {
    // -------------------------------------------------------------------------
    // Frame Prologue / Epilogue / Unwind
    // -------------------------------------------------------------------------

    // `enter_frame`: `BC` = param_bytes, `DE` = total_local_bytes
    a.bind(lbl_enter_frame);
    // `new_WSB = WSP - BC` -> store in `HR_WSB`, `HR_WSP`, and `HR_A[0..2]`
    a.ldh_a_imm8(HR_WSP);
    a.sub_a_r(Reg8::C);
    a.ldh_imm8_a(HR_WSB);
    a.ldh_imm8_a(HR_WSP);
    a.ldh_imm8_a(HR_A);
    a.ldh_a_imm8(HR_WSP + 1);
    a.sbc_a_r(Reg8::B);
    a.ldh_imm8_a(HR_WSB + 1);
    a.ldh_imm8_a(HR_WSP + 1);
    a.ldh_imm8_a(HR_A + 1);

    // `new_WFP = old_WLP`; `new_WLP = old_WLP + DE`
    a.ldh_a_imm8(HR_WLP);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_imm8_a(HR_WFP);
    a.add_a_r(Reg8::E);
    a.ldh_imm8_a(HR_WLP);
    a.ldh_a_imm8(HR_WLP + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_imm8_a(HR_WFP + 1);
    a.adc_a_r(Reg8::D);
    a.ldh_imm8_a(HR_WLP + 1);
    // Deep recursion would write over the kernel's memory
    a.cp_a_imm8((WRAM_LOCALS_STACK_END >> 8) as u8);
    a.jp_cc_label(Cond::NC, core.trap);

    // Zero all `DE` (`total_local_bytes`) bytes starting at `HL` (`new_WFP`)
    a.push(StackReg16::BC);
    let zero_locals_lp = a.label();
    let zero_locals_done = a.label();
    a.bind(zero_locals_lp);
    a.ld_r_r(Reg8::A, Reg8::D);
    a.or_a_r(Reg8::E);
    a.jr_cc(Cond::Z, zero_locals_done);
    a.xor_a_r(Reg8::A);
    a.ld_hli_a();
    a.dec_rr(Reg16::DE);
    a.jr(zero_locals_lp);
    a.bind(zero_locals_done);
    a.pop(StackReg16::BC);

    // Copy `BC` (`param_bytes`) from `HR_A[0..2]` (`new_WSB`) to `HR_WFP`
    a.ldh_a_imm8(HR_A);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_A + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(HR_WFP);
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ldh_a_imm8(HR_WFP + 1);
    a.ld_r_r(Reg8::D, Reg8::A);
    let copy_params_lp = a.label();
    let copy_params_done = a.label();
    a.bind(copy_params_lp);
    a.ld_r_r(Reg8::A, Reg8::B);
    a.or_a_r(Reg8::C);
    a.jr_cc(Cond::Z, copy_params_done);
    a.ld_a_hli();
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.dec_rr(Reg16::BC);
    a.jr(copy_params_lp);
    a.bind(copy_params_done);
    a.ret();

    // `unwind_0`: `BC` = `target_slots * 8` -> sets `WSP = HR_WSB + BC`
    a.bind(lbl_unwind_0);
    a.ldh_a_imm8(HR_WSB);
    a.add_a_r(Reg8::C);
    a.ldh_imm8_a(HR_WSP);
    a.ldh_a_imm8(HR_WSB + 1);
    a.adc_a_r(Reg8::B);
    a.ldh_imm8_a(HR_WSP + 1);
    a.ret();

    // `unwind_1`: `BC` = `entry_slots * 8` -> moves top 8-byte slot at `WSP - 8` to `HR_WSB + BC`, sets `WSP = HR_WSB + BC + 8`
    a.bind(lbl_unwind_1);
    a.push(StackReg16::BC);
    a.call_label(core.pop_hr_a);
    a.pop(StackReg16::BC);
    a.ldh_a_imm8(HR_WSB);
    a.add_a_r(Reg8::C);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_WSB + 1);
    a.adc_a_r(Reg8::B);
    a.ld_r_r(Reg8::H, Reg8::A);
    for i in 0..8u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ld_hli_a();
    }
    a.ld_r_r(Reg8::A, Reg8::L);
    a.ldh_imm8_a(HR_WSP);
    a.ld_r_r(Reg8::A, Reg8::H);
    a.ldh_imm8_a(HR_WSP + 1);
    a.ret();

    // `leave_frame_0`: sets `WSP = HR_WSB` and `RET`s (into `far_ret`)
    a.bind(lbl_leave_frame_0);
    a.ldh_a_imm8(HR_WSB);
    a.ldh_imm8_a(HR_WSP);
    a.ldh_a_imm8(HR_WSB + 1);
    a.ldh_imm8_a(HR_WSP + 1);
    a.ret();

    // `leave_frame_1`: moves top 8-byte result to `HR_WSB`, sets `WSP = HR_WSB + 8`, and `RET`s
    a.bind(lbl_leave_frame_1);
    a.ld_rr_imm16(Reg16::BC, 0);
    a.jp_label(lbl_unwind_1);

    // -------------------------------------------------------------------------
    // Shared 64-bit / 32-bit Math Subroutines
    // -------------------------------------------------------------------------
    let lbl_push_bool_a = a.label();
    a.bind(lbl_push_bool_a);
    a.ldh_imm8_a(HR_A);
    a.xor_a_r(Reg8::A);
    for i in 1..8u8 {
        a.ldh_imm8_a(HR_A + i);
    }
    a.jp_label(core.push_hr_a);

    // `zero_ext_a32_b32`: zeroes `HR_A[4..8]` and `HR_B[4..8]`
    let lbl_zero_ext_ab32 = a.label();
    a.bind(lbl_zero_ext_ab32);
    a.xor_a_r(Reg8::A);
    for i in 4..8u8 {
        a.ldh_imm8_a(HR_A + i);
        a.ldh_imm8_a(HR_B + i);
    }
    a.ret();

    // `sign_ext_a32`: sign-extends `HR_A[3]` bit 7 into `HR_A[4..8]`
    let lbl_sign_ext_a32 = a.label();
    a.bind(lbl_sign_ext_a32);
    a.ldh_a_imm8(HR_A + 3);
    a.rlca();
    a.sbc_a_r(Reg8::A); // 0xFF if bit 7 was 1, else 0x00
    for i in 4..8u8 {
        a.ldh_imm8_a(HR_A + i);
    }
    a.ret();

    // `sign_ext_ab32`: sign-extends both `HR_A[0..4]` and `HR_B[0..4]` to 64 bits
    let lbl_sign_ext_ab32 = a.label();
    a.bind(lbl_sign_ext_ab32);
    a.call_label(lbl_sign_ext_a32);
    a.ldh_a_imm8(HR_B + 3);
    a.rlca();
    a.sbc_a_r(Reg8::A);
    for i in 4..8u8 {
        a.ldh_imm8_a(HR_B + i);
    }
    a.ret();

    // `neg64_hl`: negates 8-byte little-endian integer at `HL` (`0 - *HL`)
    let lbl_neg64_hl = a.label();
    a.bind(lbl_neg64_hl);
    a.ld_r_imm8(Reg8::B, 8);
    a.and_a_r(Reg8::A); // clear carry
    // `0 - byte - carry`: preserve carry across `XOR A`! Wait: `XOR A` clears carry!
    // Instead: two's complement = bitwise NOT every byte, then 64-bit increment (`+ 1`)!
    a.push(StackReg16::HL);
    let inv_lp = a.label();
    a.bind(inv_lp);
    a.ld_r_ind_hl(Reg8::A);
    a.cpl();
    a.ld_hli_a();
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, inv_lp);
    a.pop(StackReg16::HL);
    a.ld_r_imm8(Reg8::B, 8);
    a.scf(); // carry = 1
    let inc_lp = a.label();
    a.bind(inc_lp);
    a.ld_r_ind_hl(Reg8::A);
    a.adc_a_imm8(0);
    a.ld_hli_a();
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, inc_lp);
    a.ret();

    // `add64`: `HR_A += HR_B`
    let lbl_add64 = a.label();
    a.bind(lbl_add64);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_B));
    a.ld_r_imm8(Reg8::B, 8);
    a.and_a_r(Reg8::A);
    let add_lp = a.label();
    a.bind(add_lp);
    a.ld_a_ind_de();
    a.adc_a_ind_hl();
    a.ld_hli_a();
    a.inc_rr(Reg16::DE);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, add_lp);
    a.ret();

    // `sub64`: `HR_A -= HR_B`
    let lbl_sub64 = a.label();
    a.bind(lbl_sub64);
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_A));
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_B));
    a.ld_r_imm8(Reg8::B, 8);
    a.and_a_r(Reg8::A);
    let sub_lp = a.label();
    a.bind(sub_lp);
    a.ld_a_ind_de();
    a.sbc_a_ind_hl();
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.inc_rr(Reg16::HL);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, sub_lp);
    a.ret();

    // `shl64_c`: shifts `HR_A` left by `C` bits
    let lbl_shl64_c = a.label();
    a.bind(lbl_shl64_c);
    let shl_outer = a.label();
    let shl_done = a.label();
    a.bind(shl_outer);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.or_a_r(Reg8::A);
    a.jr_cc(Cond::Z, shl_done);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
    a.sla_ind_hl();
    a.inc_rr(Reg16::HL);
    a.ld_r_imm8(Reg8::B, 7);
    let shl_in = a.label();
    a.bind(shl_in);
    a.rl_ind_hl();
    a.inc_rr(Reg16::HL);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, shl_in);
    a.dec_r(Reg8::C);
    a.jr(shl_outer);
    a.bind(shl_done);
    a.ret();

    // `shr_u64_c`: logical right shift `HR_A` by `C` bits
    let lbl_shr_u64_c = a.label();
    a.bind(lbl_shr_u64_c);
    let shru_outer = a.label();
    let shru_done = a.label();
    a.bind(shru_outer);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.or_a_r(Reg8::A);
    a.jr_cc(Cond::Z, shru_done);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A + 7));
    a.srl_ind_hl();
    a.dec_rr(Reg16::HL);
    a.ld_r_imm8(Reg8::B, 7);
    let shru_in = a.label();
    a.bind(shru_in);
    a.rr_ind_hl();
    a.dec_rr(Reg16::HL);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, shru_in);
    a.dec_r(Reg8::C);
    a.jr(shru_outer);
    a.bind(shru_done);
    a.ret();

    // `shr_s64_c`: arithmetic right shift `HR_A` by `C` bits
    let lbl_shr_s64_c = a.label();
    a.bind(lbl_shr_s64_c);
    let shrs_outer = a.label();
    let shrs_done = a.label();
    a.bind(shrs_outer);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.or_a_r(Reg8::A);
    a.jr_cc(Cond::Z, shrs_done);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A + 7));
    a.sra_ind_hl();
    a.dec_rr(Reg16::HL);
    a.ld_r_imm8(Reg8::B, 7);
    let shrs_in = a.label();
    a.bind(shrs_in);
    a.rr_ind_hl();
    a.dec_rr(Reg16::HL);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, shrs_in);
    a.dec_r(Reg8::C);
    a.jr(shrs_outer);
    a.bind(shrs_done);
    a.ret();

    // `mul64_n`: multiplies `HR_A * HR_B` -> `HR_A` using `C` bit iterations (`32` for i32, `64` for i64)
    let lbl_mul64_n = a.label();
    a.bind(lbl_mul64_n);
    a.xor_a_r(Reg8::A);
    for i in 0..8u8 {
        a.ldh_imm8_a(HR_Q + i);
    }
    let mul_lp = a.label();
    let mul_skip_add = a.label();
    a.bind(mul_lp);
    // Shift `HR_B` right 1 bit; carry = LSB of `HR_B`
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_B + 7));
    a.srl_ind_hl();
    for _ in 0..7 {
        a.dec_rr(Reg16::HL);
        a.rr_ind_hl();
    }
    a.jr_cc(Cond::NC, mul_skip_add);
    // `HR_Q += HR_A`
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_Q));
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_A));
    a.ld_r_imm8(Reg8::B, 8);
    a.and_a_r(Reg8::A);
    let mul_add_lp = a.label();
    a.bind(mul_add_lp);
    a.ld_a_ind_de();
    a.adc_a_ind_hl();
    a.ld_hli_a();
    a.inc_rr(Reg16::DE);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, mul_add_lp);
    a.bind(mul_skip_add);
    // Shift `HR_A` left 1 bit
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
    a.sla_ind_hl();
    for _ in 0..7 {
        a.inc_rr(Reg16::HL);
        a.rl_ind_hl();
    }
    a.dec_r(Reg8::C);
    a.jr_cc(Cond::NZ, mul_lp);
    // Copy `HR_Q` -> `HR_A`
    for i in 0..8u8 {
        a.ldh_a_imm8(HR_Q + i);
        a.ldh_imm8_a(HR_A + i);
    }
    a.ret();

    // `udivrem64`: unsigned 64-bit `HR_A / HR_B` -> quotient `HR_Q`, remainder `HR_R` (traps if `HR_B == 0`)
    let lbl_udivrem64 = a.label();
    a.bind(lbl_udivrem64);
    // Check `HR_B == 0`
    a.xor_a_r(Reg8::A);
    for i in 0..8u8 {
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(HR_B + i);
        a.or_a_r(Reg8::B);
    }
    a.jp_cc_label(Cond::Z, core.trap);
    a.xor_a_r(Reg8::A);
    for i in 0..8u8 {
        a.ldh_imm8_a(HR_Q + i);
        a.ldh_imm8_a(HR_R + i);
    }
    a.ld_a_imm8(64);
    a.ldh_imm8_a(HR_CNT);

    let div_lp = a.label();
    let div_no_sub = a.label();
    a.bind(div_lp);
    // Shift `HR_A` left by 1, shifting MSB into `HR_R` LSB
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
    a.sla_ind_hl();
    for _ in 0..7 {
        a.inc_rr(Reg16::HL);
        a.rl_ind_hl();
    }
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_R));
    for _ in 0..8 {
        a.rl_ind_hl();
        a.inc_rr(Reg16::HL);
    }
    // Test `HR_R - HR_B`: first check borrow across 8 bytes without modifying `HR_R`
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_R));
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_B));
    a.ld_r_imm8(Reg8::B, 8);
    a.and_a_r(Reg8::A);
    let div_cmp_lp = a.label();
    a.bind(div_cmp_lp);
    a.ld_a_ind_de();
    a.sbc_a_ind_hl();
    a.inc_rr(Reg16::DE);
    a.inc_rr(Reg16::HL);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, div_cmp_lp);
    // If Carry == 1, `HR_R < HR_B` -> quotient bit is 0!
    a.jr_cc(Cond::C, div_no_sub);
    // Otherwise `HR_R >= HR_B`: commit `HR_R -= HR_B` and shift `1` into `HR_Q`!
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_R));
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_B));
    a.ld_r_imm8(Reg8::B, 8);
    a.and_a_r(Reg8::A);
    let div_sub_lp = a.label();
    a.bind(div_sub_lp);
    a.ld_a_ind_de();
    a.sbc_a_ind_hl();
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.inc_rr(Reg16::HL);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, div_sub_lp);
    a.scf();
    let div_shift_q = a.label();
    a.jr(div_shift_q);

    a.bind(div_no_sub);
    a.and_a_r(Reg8::A); // clear carry (quotient bit = 0)
    a.bind(div_shift_q);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_Q));
    for _ in 0..8 {
        a.rl_ind_hl();
        a.inc_rr(Reg16::HL);
    }
    a.ldh_a_imm8(HR_CNT);
    a.dec_r(Reg8::A);
    a.ldh_imm8_a(HR_CNT);
    a.jp_cc_label(Cond::NZ, div_lp);
    a.ret();

    // `sdivrem64`: signed 64-bit `HR_A / HR_B` -> signed quotient `HR_Q`, signed remainder `HR_R`
    let lbl_sdivrem64 = a.label();
    a.bind(lbl_sdivrem64);
    a.ldh_a_imm8(HR_A + 7);
    a.rlca();
    a.and_a_imm8(1);
    a.ldh_imm8_a(HR_SIGN_R);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_B + 7);
    a.rlca();
    a.and_a_imm8(1);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.xor_a_r(Reg8::B);
    a.ldh_imm8_a(HR_SIGN_Q);

    // Negate `HR_A` if `B == 1`
    a.ld_r_r(Reg8::A, Reg8::B);
    a.or_a_r(Reg8::A);
    let pos_a = a.label();
    a.jr_cc(Cond::Z, pos_a);
    a.push(StackReg16::BC);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
    a.call_label(lbl_neg64_hl);
    a.pop(StackReg16::BC);
    a.bind(pos_a);

    // Negate `HR_B` if `C == 1`
    a.ld_r_r(Reg8::A, Reg8::C);
    a.or_a_r(Reg8::A);
    let pos_b = a.label();
    a.jr_cc(Cond::Z, pos_b);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_B));
    a.call_label(lbl_neg64_hl);
    a.bind(pos_b);

    a.call_label(lbl_udivrem64);

    a.ldh_a_imm8(HR_SIGN_Q);
    a.or_a_r(Reg8::A);
    let pos_q = a.label();
    a.jr_cc(Cond::Z, pos_q);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_Q));
    a.call_label(lbl_neg64_hl);
    a.bind(pos_q);

    a.ldh_a_imm8(HR_SIGN_R);
    a.or_a_r(Reg8::A);
    let pos_r = a.label();
    a.jr_cc(Cond::Z, pos_r);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_R));
    a.call_label(lbl_neg64_hl);
    a.bind(pos_r);
    a.ret();

    // `cmp_u64`: compares `HR_A` vs `HR_B` -> returns `A = 0` (`<`), `1` (`==`), `2` (`>`)
    let lbl_cmp_u64 = a.label();
    a.bind(lbl_cmp_u64);
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_A + 7));
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_B + 7));
    a.ld_r_imm8(Reg8::B, 8);
    let cmp_lp = a.label();
    let cmp_lt = a.label();
    let cmp_gt = a.label();
    a.bind(cmp_lp);
    a.ld_a_ind_de();
    a.cp_a_ind_hl();
    a.jr_cc(Cond::C, cmp_lt);
    a.jr_cc(Cond::NZ, cmp_gt);
    a.dec_rr(Reg16::DE);
    a.dec_rr(Reg16::HL);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, cmp_lp);
    a.ld_a_imm8(1); // equal
    a.ret();
    a.bind(cmp_lt);
    a.xor_a_r(Reg8::A); // 0 (<)
    a.ret();
    a.bind(cmp_gt);
    a.ld_a_imm8(2); // 2 (>)
    a.ret();

    // `cmp_s64`: flips bit 7 of `HR_A[7]` and `HR_B[7]`, then runs `cmp_u64`
    let lbl_cmp_s64 = a.label();
    a.bind(lbl_cmp_s64);
    a.ldh_a_imm8(HR_A + 7);
    a.xor_a_imm8(0x80);
    a.ldh_imm8_a(HR_A + 7);
    a.ldh_a_imm8(HR_B + 7);
    a.xor_a_imm8(0x80);
    a.ldh_imm8_a(HR_B + 7);
    a.jp_label(lbl_cmp_u64);

    // -------------------------------------------------------------------------
    // `RST 28h` (`VmOp` table dispatcher)
    // -------------------------------------------------------------------------
    let op_table_label = a.label();
    let mut op_labels = Vec::with_capacity(VM_OP_COUNT);
    for _ in 0..VM_OP_COUNT {
        op_labels.push(a.label());
    }

    a.bind(lbl_rst_vm_op);
    a.pop(StackReg16::HL);
    a.ld_a_hli();
    a.push(StackReg16::HL); // push updated return PC
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ld_r_imm8(Reg8::H, 0);
    a.add_hl_rr(Reg16::HL); // * 2
    a.ld_rr_label(Reg16::DE, op_table_label);
    a.add_hl_rr(Reg16::DE);
    a.ld_a_hli();
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ld_r_ind_hl(Reg8::H);
    a.ld_r_r(Reg8::L, Reg8::E);
    a.jp_hl();

    a.bind(op_table_label);
    for &lbl in &op_labels {
        a.emit_label_abs16(lbl);
    }

    // --- Implement all 73 `VmOp` handlers ---
    // 0: Drop
    a.bind(op_labels[VmOp::Drop as usize]);
    a.jp_label(core.pop_hr_a);

    // 1: Select (`val1`, `val2`, `cond`: returns `val1` if `cond != 0`, else `val2`)
    a.bind(op_labels[VmOp::Select as usize]);
    a.call_label(core.pop_cond_z);
    let sel_false = a.label();
    a.jr_cc(Cond::Z, sel_false);
    // `cond != 0`: pop `val2` (discard), leave `val1` on stack!
    a.jp_label(core.pop_hr_b);
    a.bind(sel_false);
    // `cond == 0`: pop `val2` into `HR_B`, pop `val1` into `HR_A`, push `HR_B`!
    a.call_label(core.pop_hr_b);
    a.call_label(core.pop_hr_a);
    for i in 0..8u8 {
        a.ldh_a_imm8(HR_B + i);
        a.ldh_imm8_a(HR_A + i);
    }
    a.jp_label(core.push_hr_a);

    // 2: MemorySize
    a.bind(op_labels[VmOp::MemorySize as usize]);
    a.ld_a_mem16(WRAM_MEM_PAGES);
    a.jp_label(lbl_push_bool_a);

    // 3: MemoryGrow
    a.bind(op_labels[VmOp::MemoryGrow as usize]);
    a.call_label(core.pop_hr_b);
    a.ldh_a_imm8(HR_B + 1);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_B + 2);
    a.or_a_r(Reg8::B);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_B + 3);
    a.or_a_r(Reg8::B);
    let grow_fail = a.label();
    a.jr_cc(Cond::NZ, grow_fail);
    a.ld_a_mem16(WRAM_MEM_PAGES);
    a.ld_r_r(Reg8::C, Reg8::A); // C = old pages
    a.ldh_a_imm8(HR_B);
    a.add_a_r(Reg8::C);
    a.jr_cc(Cond::C, grow_fail);
    a.cp_a_imm8(max_pages + 1);
    a.jr_cc(Cond::NC, grow_fail);
    a.ld_mem16_a(WRAM_MEM_PAGES);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.jp_label(lbl_push_bool_a);
    a.bind(grow_fail);
    a.ld_a_imm8(0xFF);
    for i in 0..4u8 {
        a.ldh_imm8_a(HR_A + i);
    }
    a.jp_label(core.push_hr_a_u32);

    // 4: MemoryCopy (`dst`, `src`, `len`)
    a.bind(op_labels[VmOp::MemoryCopy as usize]);
    a.call_label(core.pop_hr_a); // len -> move to HR_Q
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ldh_imm8_a(HR_Q + i);
    }
    a.call_label(core.pop_hr_b); // src -> HR_B
    a.call_label(core.pop_hr_a); // dst -> HR_A
    a.call_label(lbl_zero_ext_ab32);
    // Compare `dst` (`HR_A`) vs `src` (`HR_B`): if `dst > src` (`cmp_u64 == 2`), copy backward; else forward
    a.call_label(lbl_cmp_u64);
    a.cp_a_imm8(2);
    let mcopy_bwd = a.label();
    let mcopy_done = a.label();
    a.jp_cc_label(Cond::Z, mcopy_bwd);
    // Forward copy loop
    let mcopy_fwd_lp = a.label();
    a.bind(mcopy_fwd_lp);
    emit_check_hr_q_u32_zero(a, mcopy_done);
    // Read `[src]`
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_B + i);
        a.ldh_imm8_a(HR_ADDR + i);
    }
    a.call_label(core.sram_read_byte);
    a.ldh_imm8_a(HR_TMP0);
    // Write `[dst]`
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ldh_imm8_a(HR_ADDR + i);
    }
    emit_sram_write_hr_tmp0(a);
    emit_inc_hr32(a, HR_A);
    emit_inc_hr32(a, HR_B);
    emit_dec_hr32(a, HR_Q);
    a.jp_label(mcopy_fwd_lp);

    // Backward copy: `HR_A += HR_Q`, `HR_B += HR_Q`, then decrement before each copy
    a.bind(mcopy_bwd);
    emit_add_hr32(a, HR_A, HR_Q);
    emit_add_hr32(a, HR_B, HR_Q);
    let mcopy_bwd_lp = a.label();
    a.bind(mcopy_bwd_lp);
    emit_check_hr_q_u32_zero(a, mcopy_done);
    emit_dec_hr32(a, HR_A);
    emit_dec_hr32(a, HR_B);
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_B + i);
        a.ldh_imm8_a(HR_ADDR + i);
    }
    a.call_label(core.sram_read_byte);
    a.ldh_imm8_a(HR_TMP0);
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ldh_imm8_a(HR_ADDR + i);
    }
    emit_sram_write_hr_tmp0(a);
    emit_dec_hr32(a, HR_Q);
    a.jp_label(mcopy_bwd_lp);
    a.bind(mcopy_done);
    a.ret();

    // 5: MemoryFill (`dst`, `val`, `len`)
    a.bind(op_labels[VmOp::MemoryFill as usize]);
    a.call_label(core.pop_hr_a); // len -> HR_Q
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ldh_imm8_a(HR_Q + i);
    }
    a.call_label(core.pop_hr_b); // val -> HR_B[0]
    a.call_label(core.pop_hr_a); // dst -> HR_ADDR
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ldh_imm8_a(HR_ADDR + i);
    }
    let mfill_lp = a.label();
    let mfill_done = a.label();
    a.bind(mfill_lp);
    emit_check_hr_q_u32_zero(a, mfill_done);
    a.ldh_a_imm8(HR_B);
    a.ldh_imm8_a(HR_TMP0);
    emit_sram_write_hr_tmp0(a);
    emit_inc_hr32(a, HR_ADDR);
    emit_dec_hr32(a, HR_Q);
    a.jp_label(mfill_lp);
    a.bind(mfill_done);
    a.ret();

    // 6: I32Eqz
    a.bind(op_labels[VmOp::I32Eqz as usize]);
    a.call_label(core.pop_hr_a);
    a.xor_a_r(Reg8::A);
    for i in 0..4u8 {
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(HR_A + i);
        a.or_a_r(Reg8::B);
    }
    let i32_eqz_true = a.label();
    a.jr_cc(Cond::Z, i32_eqz_true);
    a.xor_a_r(Reg8::A);
    a.jp_label(lbl_push_bool_a);
    a.bind(i32_eqz_true);
    a.ld_a_imm8(1);
    a.jp_label(lbl_push_bool_a);

    // 17: I64Eqz
    a.bind(op_labels[VmOp::I64Eqz as usize]);
    a.call_label(core.pop_hr_a);
    a.xor_a_r(Reg8::A);
    for i in 0..8u8 {
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(HR_A + i);
        a.or_a_r(Reg8::B);
    }
    let i64_eqz_true = a.label();
    a.jr_cc(Cond::Z, i64_eqz_true);
    a.xor_a_r(Reg8::A);
    a.jp_label(lbl_push_bool_a);
    a.bind(i64_eqz_true);
    a.ld_a_imm8(1);
    a.jp_label(lbl_push_bool_a);

    // Helper closure for all 20 i32/i64 relational comparisons
    for (op, is_64, signed, accept_mask) in [
        (VmOp::I32Eq, false, false, 0b010u8),
        (VmOp::I32Ne, false, false, 0b101),
        (VmOp::I32LtS, false, true, 0b001),
        (VmOp::I32LtU, false, false, 0b001),
        (VmOp::I32GtS, false, true, 0b100),
        (VmOp::I32GtU, false, false, 0b100),
        (VmOp::I32LeS, false, true, 0b011),
        (VmOp::I32LeU, false, false, 0b011),
        (VmOp::I32GeS, false, true, 0b110),
        (VmOp::I32GeU, false, false, 0b110),
        (VmOp::I64Eq, true, false, 0b010),
        (VmOp::I64Ne, true, false, 0b101),
        (VmOp::I64LtS, true, true, 0b001),
        (VmOp::I64LtU, true, false, 0b001),
        (VmOp::I64GtS, true, true, 0b100),
        (VmOp::I64GtU, true, false, 0b100),
        (VmOp::I64LeS, true, true, 0b011),
        (VmOp::I64LeU, true, false, 0b011),
        (VmOp::I64GeS, true, true, 0b110),
        (VmOp::I64GeU, true, false, 0b110),
    ] {
        a.bind(op_labels[op as usize]);
        a.call_label(core.pop_ba);
        if !is_64 {
            if signed {
                a.call_label(lbl_sign_ext_ab32);
            } else {
                a.call_label(lbl_zero_ext_ab32);
            }
        }
        if signed {
            a.call_label(lbl_cmp_s64);
        } else {
            a.call_label(lbl_cmp_u64);
        }
        // `A` is 0 (<), 1 (==), or 2 (>). Convert `1 << A` and test against `accept_mask`!
        let check1 = a.label();
        let check2 = a.label();
        let map_done = a.label();
        a.or_a_r(Reg8::A);
        a.jr_cc(Cond::NZ, check1);
        a.ld_a_imm8(u8::from((accept_mask & 0b001) != 0));
        a.jr(map_done);
        a.bind(check1);
        a.cp_a_imm8(1);
        a.jr_cc(Cond::NZ, check2);
        a.ld_a_imm8(u8::from((accept_mask & 0b010) != 0));
        a.jr(map_done);
        a.bind(check2);
        a.ld_a_imm8(u8::from((accept_mask & 0b100) != 0));
        a.bind(map_done);
        a.jp_label(lbl_push_bool_a);
    }

    // Clz / Ctz / Popcnt (i32 & i64)
    for (op, bytes) in [(VmOp::I32Clz, 4u8), (VmOp::I64Clz, 8u8)] {
        a.bind(op_labels[op as usize]);
        a.call_label(core.pop_hr_a);
        a.ld_r_imm8(Reg8::C, 0); // count
        a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A + bytes - 1));
        a.ld_r_imm8(Reg8::B, bytes);
        let byte_lp = a.label();
        let clz_done = a.label();
        a.bind(byte_lp);
        a.ld_a_hld();
        a.ld_r_imm8(Reg8::D, 8);
        let bit_lp = a.label();
        a.bind(bit_lp);
        a.rlca();
        a.jr_cc(Cond::C, clz_done);
        a.inc_r(Reg8::C);
        a.dec_r(Reg8::D);
        a.jr_cc(Cond::NZ, bit_lp);
        a.dec_r(Reg8::B);
        a.jr_cc(Cond::NZ, byte_lp);
        a.bind(clz_done);
        a.ld_r_r(Reg8::A, Reg8::C);
        a.jp_label(lbl_push_bool_a);
    }

    for (op, bytes) in [(VmOp::I32Ctz, 4u8), (VmOp::I64Ctz, 8u8)] {
        a.bind(op_labels[op as usize]);
        a.call_label(core.pop_hr_a);
        a.ld_r_imm8(Reg8::C, 0);
        a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
        a.ld_r_imm8(Reg8::B, bytes);
        let byte_lp = a.label();
        let ctz_done = a.label();
        a.bind(byte_lp);
        a.ld_a_hli();
        a.ld_r_imm8(Reg8::D, 8);
        let bit_lp = a.label();
        a.bind(bit_lp);
        a.rrca();
        a.jr_cc(Cond::C, ctz_done);
        a.inc_r(Reg8::C);
        a.dec_r(Reg8::D);
        a.jr_cc(Cond::NZ, bit_lp);
        a.dec_r(Reg8::B);
        a.jr_cc(Cond::NZ, byte_lp);
        a.bind(ctz_done);
        a.ld_r_r(Reg8::A, Reg8::C);
        a.jp_label(lbl_push_bool_a);
    }

    for (op, bytes) in [(VmOp::I32Popcnt, 4u8), (VmOp::I64Popcnt, 8u8)] {
        a.bind(op_labels[op as usize]);
        a.call_label(core.pop_hr_a);
        a.ld_r_imm8(Reg8::C, 0);
        a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
        a.ld_r_imm8(Reg8::B, bytes);
        let byte_lp = a.label();
        a.bind(byte_lp);
        a.ld_a_hli();
        a.ld_r_imm8(Reg8::D, 8);
        let bit_lp = a.label();
        let skip_inc = a.label();
        a.bind(bit_lp);
        a.rrca();
        a.jr_cc(Cond::NC, skip_inc);
        a.inc_r(Reg8::C);
        a.bind(skip_inc);
        a.dec_r(Reg8::D);
        a.jr_cc(Cond::NZ, bit_lp);
        a.dec_r(Reg8::B);
        a.jr_cc(Cond::NZ, byte_lp);
        a.ld_r_r(Reg8::A, Reg8::C);
        a.jp_label(lbl_push_bool_a);
    }

    // Add / Sub
    a.bind(op_labels[VmOp::I32Add as usize]);
    a.call_label(core.pop_ba);
    a.call_label(lbl_add64);
    a.jp_label(core.push_hr_a_u32);

    a.bind(op_labels[VmOp::I64Add as usize]);
    a.call_label(core.pop_ba);
    a.call_label(lbl_add64);
    a.jp_label(core.push_hr_a);

    a.bind(op_labels[VmOp::I32Sub as usize]);
    a.call_label(core.pop_ba);
    a.call_label(lbl_sub64);
    a.jp_label(core.push_hr_a_u32);

    a.bind(op_labels[VmOp::I64Sub as usize]);
    a.call_label(core.pop_ba);
    a.call_label(lbl_sub64);
    a.jp_label(core.push_hr_a);

    // Mul
    a.bind(op_labels[VmOp::I32Mul as usize]);
    a.call_label(core.pop_ba);
    a.call_label(lbl_zero_ext_ab32);
    a.ld_r_imm8(Reg8::C, 32);
    a.call_label(lbl_mul64_n);
    a.jp_label(core.push_hr_a_u32);

    a.bind(op_labels[VmOp::I64Mul as usize]);
    a.call_label(core.pop_ba);
    a.ld_r_imm8(Reg8::C, 64);
    a.call_label(lbl_mul64_n);
    a.jp_label(core.push_hr_a);

    // Div / Rem (i32 & i64, signed & unsigned)
    for (op, is_64, signed, take_rem) in [
        (VmOp::I32DivS, false, true, false),
        (VmOp::I32DivU, false, false, false),
        (VmOp::I32RemS, false, true, true),
        (VmOp::I32RemU, false, false, true),
        (VmOp::I64DivS, true, true, false),
        (VmOp::I64DivU, true, false, false),
        (VmOp::I64RemS, true, true, true),
        (VmOp::I64RemU, true, false, true),
    ] {
        a.bind(op_labels[op as usize]);
        a.call_label(core.pop_ba);
        if !is_64 {
            if signed {
                a.call_label(lbl_sign_ext_ab32);
            } else {
                a.call_label(lbl_zero_ext_ab32);
            }
        }
        if signed {
            a.call_label(lbl_sdivrem64);
        } else {
            a.call_label(lbl_udivrem64);
        }
        let src = if take_rem { HR_R } else { HR_Q };
        let count = if is_64 { 8u8 } else { 4u8 };
        for i in 0..count {
            a.ldh_a_imm8(src + i);
            a.ldh_imm8_a(HR_A + i);
        }
        if is_64 {
            a.jp_label(core.push_hr_a);
        } else {
            a.jp_label(core.push_hr_a_u32);
        }
    }

    // Bitwise And / Or / Xor
    for (op32, op64, kind) in [
        (VmOp::I32And, VmOp::I64And, 0u8),
        (VmOp::I32Or, VmOp::I64Or, 1),
        (VmOp::I32Xor, VmOp::I64Xor, 2),
    ] {
        a.bind(op_labels[op64 as usize]);
        a.call_label(core.pop_ba);
        for i in 0..8u8 {
            a.ldh_a_imm8(HR_B + i);
            a.ld_r_r(Reg8::B, Reg8::A);
            a.ldh_a_imm8(HR_A + i);
            match kind {
                0 => a.and_a_r(Reg8::B),
                1 => a.or_a_r(Reg8::B),
                _ => a.xor_a_r(Reg8::B),
            }
            a.ldh_imm8_a(HR_A + i);
        }
        a.jp_label(core.push_hr_a);

        a.bind(op_labels[op32 as usize]);
        a.call_label(core.pop_ba);
        for i in 0..4u8 {
            a.ldh_a_imm8(HR_B + i);
            a.ld_r_r(Reg8::B, Reg8::A);
            a.ldh_a_imm8(HR_A + i);
            match kind {
                0 => a.and_a_r(Reg8::B),
                1 => a.or_a_r(Reg8::B),
                _ => a.xor_a_r(Reg8::B),
            }
            a.ldh_imm8_a(HR_A + i);
        }
        a.jp_label(core.push_hr_a_u32);
    }

    // Shifts
    a.bind(op_labels[VmOp::I32Shl as usize]);
    a.call_label(core.pop_ba);
    a.ldh_a_imm8(HR_B);
    a.and_a_imm8(31);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.call_label(lbl_shl64_c);
    a.jp_label(core.push_hr_a_u32);

    a.bind(op_labels[VmOp::I64Shl as usize]);
    a.call_label(core.pop_ba);
    a.ldh_a_imm8(HR_B);
    a.and_a_imm8(63);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.call_label(lbl_shl64_c);
    a.jp_label(core.push_hr_a);

    a.bind(op_labels[VmOp::I32ShrU as usize]);
    a.call_label(core.pop_ba);
    a.call_label(lbl_zero_ext_ab32);
    a.ldh_a_imm8(HR_B);
    a.and_a_imm8(31);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.call_label(lbl_shr_u64_c);
    a.jp_label(core.push_hr_a_u32);

    a.bind(op_labels[VmOp::I64ShrU as usize]);
    a.call_label(core.pop_ba);
    a.ldh_a_imm8(HR_B);
    a.and_a_imm8(63);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.call_label(lbl_shr_u64_c);
    a.jp_label(core.push_hr_a);

    a.bind(op_labels[VmOp::I32ShrS as usize]);
    a.call_label(core.pop_ba);
    a.call_label(lbl_sign_ext_a32);
    a.ldh_a_imm8(HR_B);
    a.and_a_imm8(31);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.call_label(lbl_shr_s64_c);
    a.jp_label(core.push_hr_a_u32);

    a.bind(op_labels[VmOp::I64ShrS as usize]);
    a.call_label(core.pop_ba);
    a.ldh_a_imm8(HR_B);
    a.and_a_imm8(63);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.call_label(lbl_shr_s64_c);
    a.jp_label(core.push_hr_a);

    // Rotations (`i32` & `i64` rotl / rotr)
    for (op, bytes, mask, left) in [
        (VmOp::I32Rotl, 4u8, 31u8, true),
        (VmOp::I32Rotr, 4, 31, false),
        (VmOp::I64Rotl, 8, 63, true),
        (VmOp::I64Rotr, 8, 63, false),
    ] {
        a.bind(op_labels[op as usize]);
        a.call_label(core.pop_ba);
        a.ldh_a_imm8(HR_B);
        a.and_a_imm8(mask);
        a.ld_r_r(Reg8::C, Reg8::A);
        let rot_lp = a.label();
        let rot_done = a.label();
        a.bind(rot_lp);
        a.ld_r_r(Reg8::A, Reg8::C);
        a.or_a_r(Reg8::A);
        a.jr_cc(Cond::Z, rot_done);
        if left {
            a.ldh_a_imm8(HR_A + bytes - 1);
            a.rlca(); // sets carry to MSB
            a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
            for _ in 0..bytes {
                a.rl_ind_hl();
                a.inc_rr(Reg16::HL);
            }
        } else {
            a.ldh_a_imm8(HR_A);
            a.rrca(); // sets carry to LSB
            a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A + bytes - 1));
            for _ in 0..bytes {
                a.rr_ind_hl();
                a.dec_rr(Reg16::HL);
            }
        }
        a.dec_r(Reg8::C);
        a.jr(rot_lp);
        a.bind(rot_done);
        if bytes == 4 {
            a.jp_label(core.push_hr_a_u32);
        } else {
            a.jp_label(core.push_hr_a);
        }
    }

    // Conversions & Sign-Extensions
    a.bind(op_labels[VmOp::I32WrapI64 as usize]);
    a.call_label(core.pop_hr_a);
    a.jp_label(core.push_hr_a_u32);

    a.bind(op_labels[VmOp::I64ExtendI32U as usize]);
    a.call_label(core.pop_hr_a);
    a.jp_label(core.push_hr_a_u32);

    a.bind(op_labels[VmOp::I64ExtendI32S as usize]);
    a.call_label(core.pop_hr_a);
    a.call_label(lbl_sign_ext_a32);
    a.jp_label(core.push_hr_a);

    a.bind(op_labels[VmOp::I64Extend32S as usize]);
    a.call_label(core.pop_hr_a);
    a.call_label(lbl_sign_ext_a32);
    a.jp_label(core.push_hr_a);

    for (op, sign_byte, fill_end) in [
        (VmOp::I32Extend8S, 0u8, 4u8),
        (VmOp::I32Extend16S, 1, 4),
        (VmOp::I64Extend8S, 0, 8),
        (VmOp::I64Extend16S, 1, 8),
    ] {
        a.bind(op_labels[op as usize]);
        a.call_label(core.pop_hr_a);
        a.ldh_a_imm8(HR_A + sign_byte);
        a.rlca();
        a.sbc_a_r(Reg8::A);
        for i in (sign_byte + 1)..fill_end {
            a.ldh_imm8_a(HR_A + i);
        }
        if fill_end == 4 {
            a.jp_label(core.push_hr_a_u32);
        } else {
            a.jp_label(core.push_hr_a);
        }
    }

    a.bind(op_labels[VmOp::Trap as usize]);
    a.jp_label(core.trap);

    // -------------------------------------------------------------------------
    // `RST 30h` (`MemOp` linear memory load / store dispatcher)
    // -------------------------------------------------------------------------
    a.bind(lbl_rst_mem_op);
    a.pop(StackReg16::HL);
    a.ld_a_hli();
    a.ldh_imm8_a(HR_MEM_OP);
    for i in 0..4u8 {
        a.ld_a_hli();
        a.ldh_imm8_a(HR_Q + i); // immediate 32-bit offset
    }
    a.push(StackReg16::HL);

    a.ldh_a_imm8(HR_MEM_OP);
    a.cp_a_imm8(12);
    let is_store = a.label();
    a.jp_cc_label(Cond::NC, is_store);

    // --- LOAD (`0..=11`) ---
    a.call_label(core.pop_hr_b); // base address in `HR_B[0..4]`
    // `HR_ADDR = HR_B[0..4] + HR_Q[0..4]` (trap on 32-bit unsigned overflow or `>= 128 KiB`)
    a.and_a_r(Reg8::A);
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_B + i);
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(HR_Q + i);
        a.adc_a_r(Reg8::B);
        a.ldh_imm8_a(HR_ADDR + i);
    }
    a.jp_cc_label(Cond::C, core.trap);

    // Determine byte width `1, 2, 4, or 8` from `HR_MEM_OP`
    // 0: I32Load(4), 1: I64Load(8), 2/3: 8(1), 4/5: 16(2), 6/7: 8(1), 8/9: 16(2), 10/11: 32(4)
    a.xor_a_r(Reg8::A);
    for i in 0..8u8 {
        a.ldh_imm8_a(HR_A + i);
    }
    a.ldh_a_imm8(HR_MEM_OP);
    let ld_w_done = a.label();
    for (op_code, width) in [
        (0u8, 4u8),
        (1, 8),
        (2, 1),
        (3, 1),
        (4, 2),
        (5, 2),
        (6, 1),
        (7, 1),
        (8, 2),
        (9, 2),
        (10, 4),
    ] {
        let next = a.label();
        a.cp_a_imm8(op_code);
        a.jr_cc(Cond::NZ, next);
        a.ld_r_imm8(Reg8::B, width);
        a.jp_label(ld_w_done);
        a.bind(next);
    }
    a.ld_r_imm8(Reg8::B, 4); // op_code == 11 (I64Load32U)
    a.bind(ld_w_done);

    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
    let ld_byte_lp = a.label();
    a.bind(ld_byte_lp);
    a.push(StackReg16::BC);
    a.push(StackReg16::HL);
    a.call_label(core.sram_read_byte);
    a.ld_r_r(Reg8::E, Reg8::A);
    emit_inc_hr32(a, HR_ADDR);
    a.pop(StackReg16::HL);
    a.pop(StackReg16::BC);
    a.ld_r_r(Reg8::A, Reg8::E);
    a.ld_hli_a();
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, ld_byte_lp);

    // Apply sign extension for signed loads (`2, 4, 6, 8, 10`)
    a.ldh_a_imm8(HR_MEM_OP);
    for (op_code, sign_byte, fill_end) in [
        (2u8, 0u8, 4u8), // I32Load8S
        (4, 1, 4),       // I32Load16S
        (6, 0, 8),       // I64Load8S
        (8, 1, 8),       // I64Load16S
        (10, 3, 8),      // I64Load32S
    ] {
        let next = a.label();
        a.cp_a_imm8(op_code);
        a.jr_cc(Cond::NZ, next);
        a.ldh_a_imm8(HR_A + sign_byte);
        a.rlca();
        a.sbc_a_r(Reg8::A);
        for i in (sign_byte + 1)..fill_end {
            a.ldh_imm8_a(HR_A + i);
        }
        a.jp_label(core.push_hr_a);
        a.bind(next);
    }
    a.jp_label(core.push_hr_a);

    // --- STORE (`12..=18`) ---
    // 12: I32Store(4), 13: I64Store(8), 14: I32Store8(1), 15: I32Store16(2), 16: I64Store8(1), 17: I64Store16(2), 18: I64Store32(4)
    a.bind(is_store);
    a.call_label(core.pop_hr_a); // value
    a.call_label(core.pop_hr_b); // base address
    a.and_a_r(Reg8::A);
    for i in 0..4u8 {
        a.ldh_a_imm8(HR_B + i);
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(HR_Q + i);
        a.adc_a_r(Reg8::B);
        a.ldh_imm8_a(HR_ADDR + i);
    }
    a.jp_cc_label(Cond::C, core.trap);

    a.ldh_a_imm8(HR_MEM_OP);
    let st_w_done = a.label();
    for (op_code, width) in [(12u8, 4u8), (13, 8), (14, 1), (15, 2), (16, 1), (17, 2)] {
        let next = a.label();
        a.cp_a_imm8(op_code);
        a.jr_cc(Cond::NZ, next);
        a.ld_r_imm8(Reg8::B, width);
        a.jp_label(st_w_done);
        a.bind(next);
    }
    a.ld_r_imm8(Reg8::B, 4); // 18: I64Store32
    a.bind(st_w_done);

    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
    let st_byte_lp = a.label();
    a.bind(st_byte_lp);
    a.ld_a_hli();
    a.ldh_imm8_a(HR_TMP1);
    a.push(StackReg16::BC);
    a.push(StackReg16::HL);
    a.ldh_a_imm8(HR_TMP1);
    a.ldh_imm8_a(HR_TMP0);
    emit_sram_write_hr_tmp0(a);
    emit_inc_hr32(a, HR_ADDR);
    a.pop(StackReg16::HL);
    a.pop(StackReg16::BC);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, st_byte_lp);
    a.ret();
}

fn emit_check_hr_q_u32_zero(a: &mut Sm83Asm, target_if_zero: Label) {
    a.xor_a_r(Reg8::A);
    for i in 0..4u8 {
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(HR_Q + i);
        a.or_a_r(Reg8::B);
    }
    a.jp_cc_label(Cond::Z, target_if_zero);
}

fn emit_inc_hr32(a: &mut Sm83Asm, hr: u8) {
    let done = a.label();
    for i in 0..4u8 {
        a.ldh_a_imm8(hr + i);
        a.inc_r(Reg8::A);
        a.ldh_imm8_a(hr + i);
        if i < 3 {
            a.jr_cc(Cond::NZ, done);
        }
    }
    a.bind(done);
}

fn emit_dec_hr32(a: &mut Sm83Asm, hr: u8) {
    a.ldh_a_imm8(hr);
    a.sub_a_imm8(1);
    a.ldh_imm8_a(hr);
    for i in 1..4u8 {
        a.ldh_a_imm8(hr + i);
        a.sbc_a_imm8(0);
        a.ldh_imm8_a(hr + i);
    }
}

fn emit_add_hr32(a: &mut Sm83Asm, dst_hr: u8, rhs_hr: u8) {
    a.and_a_r(Reg8::A);
    for i in 0..4u8 {
        a.ldh_a_imm8(dst_hr + i);
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(rhs_hr + i);
        a.adc_a_r(Reg8::B);
        a.ldh_imm8_a(dst_hr + i);
    }
}

fn emit_sram_write_hr_tmp0(a: &mut Sm83Asm) {
    a.ldh_a_imm8(HR_ADDR + 1);
    a.ld_r_r(Reg8::D, Reg8::A);
    for _ in 0..5 {
        a.srl_r(Reg8::A);
    }
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ldh_a_imm8(HR_ADDR + 2);
    a.and_a_imm8(0x07);
    a.rlca();
    a.rlca();
    a.rlca();
    a.or_a_r(Reg8::E);
    a.ld_mem16_a(0x4000);

    a.ld_r_r(Reg8::A, Reg8::D);
    a.and_a_imm8(0x1F);
    a.or_a_imm8(0xA0);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(HR_ADDR);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_TMP0);
    a.ld_ind_hl_r(Reg8::A);
}
