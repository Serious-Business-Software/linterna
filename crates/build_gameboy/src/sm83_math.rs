//! Multiplication and division. Both leave out the leading zeros, as most numbers in a game are small.

use crate::sm83_asm::{Cond, Label, Reg8, Reg16, Sm83Asm};
use crate::sm83_runtime::{HR_A, HR_B, HR_CNT, HR_Q, HR_R};

const BYTES: [Reg8; 4] = [Reg8::L, Reg8::H, Reg8::E, Reg8::D];

/// Changes the signs of `HR_A` and `HR_B`, of `bytes` bytes, when `HR_B` is negative. The product stays the same.
fn emit_positive_b(a: &mut Sm83Asm, bytes: u8) {
    let positive = a.label();
    a.ldh_a_imm8(HR_B + bytes - 1);
    a.rlca();
    a.jr_cc(Cond::NC, positive);
    for register in [HR_A, HR_B] {
        a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(register));
        a.ld_r_imm8(Reg8::B, bytes);
        a.scf();
        let byte = a.label();
        a.bind(byte);
        a.ld_r_ind_hl(Reg8::A);
        a.cpl();
        a.adc_a_imm8(0);
        a.ld_hli_a();
        a.dec_r(Reg8::B);
        a.jr_cc(Cond::NZ, byte);
    }
    a.bind(positive);
}

/// `HR_A` times `HR_B` to `HR_A`, of 4 bytes.
pub fn emit_mul32(a: &mut Sm83Asm, label: Label) {
    a.bind(label);
    emit_positive_b(a, 4);
    a.ld_rr_imm16(Reg16::HL, 0);
    a.ld_r_r(Reg8::D, Reg8::H);
    a.ld_r_r(Reg8::E, Reg8::L);
    for i in (0..4).rev() {
        let next = a.label();
        let bit = a.label();
        let zero = a.label();
        a.ldh_a_imm8(HR_B + i);
        a.ld_r_r(Reg8::C, Reg8::A);
        if i > 0 {
            // A zero byte has nothing to add. While there is no sum yet, it has nothing to shift either.
            a.or_a_r(Reg8::D);
            a.or_a_r(Reg8::E);
            a.or_a_r(Reg8::H);
            a.or_a_r(Reg8::L);
            a.jp_cc_label(Cond::Z, next);
        }
        a.ld_r_imm8(Reg8::B, 8);
        a.bind(bit);
        a.add_hl_rr(Reg16::HL);
        a.rl_r(Reg8::E);
        a.rl_r(Reg8::D);
        a.sla_r(Reg8::C);
        a.jr_cc(Cond::NC, zero);
        for (i, byte) in BYTES.into_iter().enumerate() {
            a.ldh_a_imm8(HR_A + i as u8);
            if i == 0 {
                a.add_a_r(byte);
            } else {
                a.adc_a_r(byte);
            }
            a.ld_r_r(byte, Reg8::A);
        }
        a.bind(zero);
        a.dec_r(Reg8::B);
        a.jr_cc(Cond::NZ, bit);
        a.bind(next);
    }
    for (i, byte) in BYTES.into_iter().enumerate() {
        a.ld_r_r(Reg8::A, byte);
        a.ldh_imm8_a(HR_A + i as u8);
    }
    a.ret();
}

/// `HR_A` times `HR_B` to `HR_A`, of 8 bytes.
pub fn emit_mul64(a: &mut Sm83Asm, label: Label) {
    a.bind(label);
    emit_positive_b(a, 8);
    a.xor_a_r(Reg8::A);
    for i in 0..8 {
        a.ldh_imm8_a(HR_Q + i);
    }
    // `HR_CNT` counts the bytes of `HR_B`, from the high one.
    a.ld_a_imm8(8);
    a.ldh_imm8_a(HR_CNT);
    let leading = a.label();
    let done = a.label();
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_B + 7));
    a.bind(leading);
    a.ld_a_hld();
    a.or_a_r(Reg8::A);
    let significant = a.label();
    a.jr_cc(Cond::NZ, significant);
    a.ldh_a_imm8(HR_CNT);
    a.dec_r(Reg8::A);
    a.ldh_imm8_a(HR_CNT);
    a.jr_cc(Cond::NZ, leading);
    a.jp_label(done);

    let byte = a.label();
    let bit = a.label();
    let zero = a.label();
    a.bind(byte);
    a.ldh_a_imm8(HR_CNT);
    a.add_a_imm8(HR_B - 1);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ld_r_imm8(Reg8::H, 0xFF);
    a.ld_r_ind_hl(Reg8::A);
    a.bind(significant);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_r_imm8(Reg8::B, 8);
    a.bind(bit);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_Q));
    emit_shift_left(a, 8);
    a.sla_r(Reg8::C);
    a.jr_cc(Cond::NC, zero);
    a.ld_r_imm8(Reg8::L, HR_Q);
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_A));
    for i in 0..8 {
        a.ld_a_ind_de();
        if i == 0 {
            a.add_a_ind_hl();
        } else {
            a.adc_a_ind_hl();
        }
        a.ld_hli_a();
        a.inc_r(Reg8::E);
    }
    a.bind(zero);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, bit);
    a.ldh_a_imm8(HR_CNT);
    a.dec_r(Reg8::A);
    a.ldh_imm8_a(HR_CNT);
    a.jr_cc(Cond::NZ, byte);
    a.bind(done);
    for i in 0..8 {
        a.ldh_a_imm8(HR_Q + i);
        a.ldh_imm8_a(HR_A + i);
    }
    a.ret();
}

/// Shifts the number of `bytes` bytes at `HL` left by 1.
fn emit_shift_left(a: &mut Sm83Asm, bytes: u8) {
    a.sla_ind_hl();
    for _ in 1..bytes {
        a.inc_r(Reg8::L);
        a.rl_ind_hl();
    }
}

/// Divides `HR_A` by `HR_B`, without signs, to `HR_Q` and the remainder `HR_R`. Goes to `slow` with `HR_Q` and `HR_R`
/// cleared when the divisor has more than 2 bytes and one of the two more than 4.
pub fn emit_udivrem(a: &mut Sm83Asm, label: Label, slow: Label, trap: Label) {
    let long_divisor = a.label();
    a.bind(label);
    a.xor_a_r(Reg8::A);
    for i in 0..8 {
        a.ldh_imm8_a(HR_Q + i);
        a.ldh_imm8_a(HR_R + i);
    }
    a.ldh_a_imm8(HR_B + 2);
    for i in 3..8 {
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(HR_B + i);
        a.or_a_r(Reg8::B);
    }
    a.jp_cc_label(Cond::NZ, long_divisor);

    // A divisor in `DE`, and the remainder in `HL`
    a.ldh_a_imm8(HR_B);
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ldh_a_imm8(HR_B + 1);
    a.ld_r_r(Reg8::D, Reg8::A);
    a.or_a_r(Reg8::E);
    a.jp_cc_label(Cond::Z, trap);
    a.ld_rr_imm16(Reg16::HL, 0);
    for i in (0..8).rev() {
        let next = a.label();
        let bit = a.label();
        let less = a.label();
        let over = a.label();
        a.ldh_a_imm8(HR_A + i);
        a.ld_r_r(Reg8::C, Reg8::A);
        a.or_a_r(Reg8::H);
        a.or_a_r(Reg8::L);
        a.jr_cc(Cond::Z, next);
        a.ld_r_imm8(Reg8::B, 8);
        a.bind(bit);
        a.sla_r(Reg8::C);
        a.rl_r(Reg8::L);
        a.rl_r(Reg8::H);
        a.jr_cc(Cond::C, over);
        a.ld_r_r(Reg8::A, Reg8::L);
        a.sub_a_r(Reg8::E);
        a.ld_r_r(Reg8::A, Reg8::H);
        a.sbc_a_r(Reg8::D);
        a.jr_cc(Cond::C, less);
        a.bind(over);
        a.ld_r_r(Reg8::A, Reg8::L);
        a.sub_a_r(Reg8::E);
        a.ld_r_r(Reg8::L, Reg8::A);
        a.ld_r_r(Reg8::A, Reg8::H);
        a.sbc_a_r(Reg8::D);
        a.ld_r_r(Reg8::H, Reg8::A);
        a.inc_r(Reg8::C);
        a.bind(less);
        a.dec_r(Reg8::B);
        a.jr_cc(Cond::NZ, bit);
        a.ld_r_r(Reg8::A, Reg8::C);
        a.ldh_imm8_a(HR_Q + i);
        a.bind(next);
    }
    a.ld_r_r(Reg8::A, Reg8::L);
    a.ldh_imm8_a(HR_R);
    a.ld_r_r(Reg8::A, Reg8::H);
    a.ldh_imm8_a(HR_R + 1);
    a.ret();

    a.bind(long_divisor);
    a.ldh_a_imm8(HR_A + 4);
    for register in [
        HR_A + 5,
        HR_A + 6,
        HR_A + 7,
        HR_B + 4,
        HR_B + 5,
        HR_B + 6,
        HR_B + 7,
    ] {
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(register);
        a.or_a_r(Reg8::B);
    }
    a.jp_cc_label(Cond::NZ, slow);
    // The quotient has 2 bytes, so the high half of `HR_A` is a remainder already. It is in `DEHL`.
    a.ldh_a_imm8(HR_A + 2);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_A + 3);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ld_rr_imm16(Reg16::DE, 0);
    for i in [1, 0] {
        let bit = a.label();
        let less = a.label();
        let over = a.label();
        a.ldh_a_imm8(HR_A + i);
        a.ld_r_r(Reg8::C, Reg8::A);
        a.ld_a_imm8(8);
        a.ldh_imm8_a(HR_CNT);
        a.bind(bit);
        a.sla_r(Reg8::C);
        for byte in BYTES {
            a.rl_r(byte);
        }
        a.jr_cc(Cond::C, over);
        for (i, byte) in BYTES.into_iter().enumerate() {
            a.ldh_a_imm8(HR_B + i as u8);
            a.ld_r_r(Reg8::B, Reg8::A);
            a.ld_r_r(Reg8::A, byte);
            if i == 0 {
                a.sub_a_r(Reg8::B);
            } else {
                a.sbc_a_r(Reg8::B);
            }
        }
        a.jr_cc(Cond::C, less);
        a.bind(over);
        for (i, byte) in BYTES.into_iter().enumerate() {
            a.ldh_a_imm8(HR_B + i as u8);
            a.ld_r_r(Reg8::B, Reg8::A);
            a.ld_r_r(Reg8::A, byte);
            if i == 0 {
                a.sub_a_r(Reg8::B);
            } else {
                a.sbc_a_r(Reg8::B);
            }
            a.ld_r_r(byte, Reg8::A);
        }
        a.inc_r(Reg8::C);
        a.bind(less);
        a.ldh_a_imm8(HR_CNT);
        a.dec_r(Reg8::A);
        a.ldh_imm8_a(HR_CNT);
        a.jr_cc(Cond::NZ, bit);
        a.ld_r_r(Reg8::A, Reg8::C);
        a.ldh_imm8_a(HR_Q + i);
    }
    for (i, byte) in BYTES.into_iter().enumerate() {
        a.ld_r_r(Reg8::A, byte);
        a.ldh_imm8_a(HR_R + i as u8);
    }
    a.ret();
}
