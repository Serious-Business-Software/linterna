//! The operators that a game runs most, written out without loops. They work in place on the operand stack in WRAM.
//!
//! A slot of the stack or of a frame is 8 bytes at an address that is a multiple of 8, so `INC L` and `INC E` walk
//! through one. An `i32` is the low half of its slot, and nothing reads the other half.

use crate::sm83_asm::{Cond, Label, Reg8, Reg16, Sm83Asm, StackReg16};
use crate::sm83_runtime::{HR_WFP, HR_WSP, VmOp};

/// Routines that the translator calls besides those of [`VmOp`].
pub struct StackLabels {
    /// `RST 08h`, `RST 10h` and `RST 18h`: a local of 4 bytes, `BC` bytes into the frame.
    pub get32: Label,
    pub set32: Label,
    pub tee32: Label,
    /// The same with 8 bytes.
    pub get64: Label,
    pub set64: Label,
    pub tee64: Label,
    /// `RST 28h`: points `HL` at the top slot.
    pub top: Label,
    /// `RST 30h`: makes room for a slot, and points `HL` at it.
    pub push: Label,
    /// Pushes 1 or 0: whether the `Z` flag is clear (`push_nz`) or set (`push_z`).
    pub push_nz: Label,
    pub push_z: Label,
    /// `select`, with the condition in the `Z` flag: takes the first value when it is clear or when it is set.
    pub select_nz: Label,
    pub select_z: Label,
    /// Shifts the top `i32` by `B` bits, 0 to 31.
    pub shl32: Label,
    pub shr_u32: Label,
    pub shr_s32: Label,
    /// The same for the top `i64`, by 0 to 63 bits.
    pub shl64: Label,
    pub shr_u64: Label,
    pub shr_s64: Label,
}

impl StackLabels {
    pub fn new(a: &mut Sm83Asm) -> StackLabels {
        StackLabels {
            get32: a.label(),
            set32: a.label(),
            tee32: a.label(),
            get64: a.label(),
            set64: a.label(),
            tee64: a.label(),
            top: a.label(),
            push: a.label(),
            push_nz: a.label(),
            push_z: a.label(),
            select_nz: a.label(),
            select_z: a.label(),
            shl32: a.label(),
            shr_u32: a.label(),
            shr_s32: a.label(),
            shl64: a.label(),
            shr_u64: a.label(),
            shr_s64: a.label(),
        }
    }
}

/// Points `HL` at the top slot.
pub fn emit_top(a: &mut Sm83Asm) {
    let same_page = a.label();
    a.ldh_a_imm8(HR_WSP + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(HR_WSP);
    a.sub_a_imm8(8);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.jr_cc(Cond::NC, same_page);
    a.dec_r(Reg8::H);
    a.bind(same_page);
}

/// Points `HL` at the top slot and `DE` at the one below.
pub fn emit_top_two(a: &mut Sm83Asm) {
    emit_top(a);
    let same_page = a.label();
    a.sub_a_imm8(8);
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ld_r_r(Reg8::D, Reg8::H);
    a.jr_cc(Cond::NC, same_page);
    a.dec_r(Reg8::D);
    a.bind(same_page);
}

/// Ends the stack at `hi:lo`.
pub fn emit_set_wsp(a: &mut Sm83Asm, hi: Reg8, lo: Reg8) {
    a.ld_r_r(Reg8::A, lo);
    a.ldh_imm8_a(HR_WSP);
    a.ld_r_r(Reg8::A, hi);
    a.ldh_imm8_a(HR_WSP + 1);
}

/// Points `HL` at a new top slot.
fn emit_push(a: &mut Sm83Asm) {
    let same_page = a.label();
    a.ldh_a_imm8(HR_WSP + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(HR_WSP);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.add_a_imm8(8);
    a.ldh_imm8_a(HR_WSP);
    a.jr_cc(Cond::NC, same_page);
    a.ld_r_r(Reg8::A, Reg8::H);
    a.inc_r(Reg8::A);
    a.ldh_imm8_a(HR_WSP + 1);
    a.bind(same_page);
}

/// Points `DE` at the local `BC` bytes into the frame.
fn emit_local(a: &mut Sm83Asm) {
    a.ldh_a_imm8(HR_WFP);
    a.add_a_r(Reg8::C);
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ldh_a_imm8(HR_WFP + 1);
    a.adc_a_r(Reg8::B);
    a.ld_r_r(Reg8::D, Reg8::A);
}

/// Copies `bytes` bytes of a slot from `HL` to `DE`.
fn emit_slot_to_de(a: &mut Sm83Asm, bytes: u8) {
    for i in 1..=bytes {
        a.ld_a_hli();
        a.ld_ind_de_a();
        if i < bytes {
            a.inc_r(Reg8::E);
        }
    }
}

/// Copies `bytes` bytes of a slot from `DE` to `HL`.
pub fn emit_slot_to_hl(a: &mut Sm83Asm, bytes: u8) {
    for i in 1..=bytes {
        a.ld_a_ind_de();
        a.ld_hli_a();
        if i < bytes {
            a.inc_r(Reg8::E);
        }
    }
}

pub fn emit_stack_ops(a: &mut Sm83Asm, labels: &StackLabels, ops: &[Label]) {
    a.bind(labels.top);
    emit_top(a);
    a.ret();
    a.bind(labels.push);
    emit_push(a);
    a.ret();

    for (get, set, tee, bytes) in [
        (labels.get32, labels.set32, labels.tee32, 4),
        (labels.get64, labels.set64, labels.tee64, 8),
    ] {
        a.bind(get);
        emit_local(a);
        emit_push(a);
        emit_slot_to_hl(a, bytes);
        a.ret();
        a.bind(set);
        emit_top(a);
        emit_set_wsp(a, Reg8::H, Reg8::L);
        emit_local(a);
        emit_slot_to_de(a, bytes);
        a.ret();
        a.bind(tee);
        emit_top(a);
        emit_local(a);
        emit_slot_to_de(a, bytes);
        a.ret();
    }

    a.bind(ops[VmOp::Drop as usize]);
    emit_top(a);
    emit_set_wsp(a, Reg8::H, Reg8::L);
    a.ret();

    for (label, one_when) in [(labels.push_nz, Cond::NZ), (labels.push_z, Cond::Z)] {
        a.bind(label);
        let one = a.label();
        a.ld_r_imm8(Reg8::B, 1);
        a.jr_cc(one_when, one);
        a.dec_r(Reg8::B);
        a.bind(one);
        emit_push(a);
        a.ld_ind_hl_r(Reg8::B);
        a.xor_a_r(Reg8::A);
        for _ in 1..4 {
            a.inc_r(Reg8::L);
            a.ld_ind_hl_r(Reg8::A);
        }
        a.ret();
    }

    for (label, first_when) in [(labels.select_nz, Cond::NZ), (labels.select_z, Cond::Z)] {
        a.bind(label);
        let first = a.label();
        a.jr_cc(first_when, first);
        emit_top_two(a);
        emit_set_wsp(a, Reg8::H, Reg8::L);
        emit_slot_to_de(a, 8);
        a.ret();
        a.bind(first);
        emit_top(a);
        emit_set_wsp(a, Reg8::H, Reg8::L);
        a.ret();
    }

    for (op, bytes, kind) in [
        (VmOp::I32Add, 4, Binary::Add),
        (VmOp::I64Add, 8, Binary::Add),
        (VmOp::I32Sub, 4, Binary::Sub),
        (VmOp::I64Sub, 8, Binary::Sub),
        (VmOp::I32And, 4, Binary::And),
        (VmOp::I64And, 8, Binary::And),
        (VmOp::I32Or, 4, Binary::Or),
        (VmOp::I64Or, 8, Binary::Or),
        (VmOp::I32Xor, 4, Binary::Xor),
        (VmOp::I64Xor, 8, Binary::Xor),
    ] {
        a.bind(ops[op as usize]);
        emit_top_two(a);
        emit_set_wsp(a, Reg8::H, Reg8::L);
        for i in 0..bytes {
            a.ld_a_ind_de();
            match (kind, i) {
                (Binary::Add, 0) => a.add_a_ind_hl(),
                (Binary::Add, _) => a.adc_a_ind_hl(),
                (Binary::Sub, 0) => a.sub_a_ind_hl(),
                (Binary::Sub, _) => a.sbc_a_ind_hl(),
                (Binary::And, _) => a.and_a_ind_hl(),
                (Binary::Or, _) => a.or_a_ind_hl(),
                (Binary::Xor, _) => a.xor_a_ind_hl(),
            }
            a.ld_ind_de_a();
            a.inc_r(Reg8::L);
            a.inc_r(Reg8::E);
        }
        a.ret();
    }

    emit_comparisons(a, ops);
    emit_shifts(a, labels, ops);
    emit_wide_shifts(a, labels, ops);

    for (op, signed) in [(VmOp::I64ExtendI32S, true), (VmOp::I64ExtendI32U, false)] {
        a.bind(ops[op as usize]);
        emit_top(a);
        a.add_a_imm8(3);
        a.ld_r_r(Reg8::L, Reg8::A);
        a.ld_a_hli();
        if signed {
            a.rlca();
            a.sbc_a_r(Reg8::A);
        } else {
            a.xor_a_r(Reg8::A);
        }
        for _ in 4..8 {
            a.ld_hli_a();
        }
        a.ret();
    }
}

#[derive(Clone, Copy)]
enum Binary {
    Add,
    Sub,
    And,
    Or,
    Xor,
}

/// Comparisons take both operands off the stack, and clear the `Z` flag when they hold.
fn emit_comparisons(a: &mut Sm83Asm, ops: &[Label]) {
    for (op, bytes, both) in [
        (VmOp::I32Ne, 4, true),
        (VmOp::I64Ne, 8, true),
        (VmOp::I32Test, 4, false),
        (VmOp::I64Test, 8, false),
    ] {
        a.bind(ops[op as usize]);
        if both {
            emit_top_two(a);
            emit_set_wsp(a, Reg8::D, Reg8::E);
            for i in 1..=bytes {
                a.ld_a_ind_de();
                a.cp_a_ind_hl();
                if i < bytes {
                    a.ret_cc(Cond::NZ);
                    a.inc_r(Reg8::L);
                    a.inc_r(Reg8::E);
                }
            }
        } else {
            emit_top(a);
            emit_set_wsp(a, Reg8::H, Reg8::L);
            a.ld_a_hli();
            for _ in 1..bytes {
                a.or_a_ind_hl();
                a.inc_r(Reg8::L);
            }
            a.or_a_r(Reg8::A);
        }
        a.ret();
    }

    for (op, bytes, signed, greater) in [
        (VmOp::I32LtS, 4, true, false),
        (VmOp::I32LtU, 4, false, false),
        (VmOp::I32GtS, 4, true, true),
        (VmOp::I32GtU, 4, false, true),
        (VmOp::I64LtS, 8, true, false),
        (VmOp::I64LtU, 8, false, false),
        (VmOp::I64GtS, 8, true, true),
        (VmOp::I64GtU, 8, false, true),
    ] {
        a.bind(ops[op as usize]);
        emit_top_two(a);
        emit_set_wsp(a, Reg8::D, Reg8::E);
        // The borrow of the smaller operand, as it would be, less the other one.
        for i in 0..bytes {
            a.ld_a_ind_de();
            if greater {
                a.ld_r_r(Reg8::B, Reg8::A);
                a.ld_r_ind_hl(Reg8::A);
            }
            match (greater, i) {
                (true, 0) => a.sub_a_r(Reg8::B),
                (true, _) => a.sbc_a_r(Reg8::B),
                (false, 0) => a.sub_a_ind_hl(),
                (false, _) => a.sbc_a_ind_hl(),
            }
            if i + 1 < bytes {
                a.inc_r(Reg8::L);
                a.inc_r(Reg8::E);
            }
        }
        a.sbc_a_r(Reg8::A);
        if signed {
            // Operands of different sign compare the other way around.
            a.ld_r_r(Reg8::B, Reg8::A);
            a.ld_a_ind_de();
            a.xor_a_ind_hl();
            a.xor_a_r(Reg8::B);
            a.and_a_imm8(0x80);
        }
        a.ret();
    }
}

fn emit_shifts(a: &mut Sm83Asm, labels: &StackLabels, ops: &[Label]) {
    for (by_b, op, left, signed) in [
        (labels.shl32, VmOp::I32Shl, true, false),
        (labels.shr_u32, VmOp::I32ShrU, false, false),
        (labels.shr_s32, VmOp::I32ShrS, false, true),
    ] {
        let shift = a.label();
        a.bind(ops[op as usize]);
        emit_top_two(a);
        emit_set_wsp(a, Reg8::H, Reg8::L);
        a.ld_r_ind_hl(Reg8::A);
        a.and_a_imm8(31);
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ld_r_r(Reg8::H, Reg8::D);
        a.ld_r_r(Reg8::L, Reg8::E);
        a.jp_label(shift);
        a.bind(by_b);
        emit_top(a);
        a.bind(shift);
        // The value is in `D`, `E`, `H` and `L`, high byte first.
        a.push(StackReg16::HL);
        a.ld_a_hli();
        a.ld_r_r(Reg8::C, Reg8::A);
        a.ld_a_hli();
        a.ld_r_ind_hl(Reg8::E);
        a.inc_r(Reg8::L);
        a.ld_r_ind_hl(Reg8::D);
        a.ld_r_r(Reg8::L, Reg8::C);
        a.ld_r_r(Reg8::H, Reg8::A);

        let whole_bytes = a.label();
        let bits = a.label();
        a.ld_r_r(Reg8::A, Reg8::B);
        a.bind(whole_bytes);
        a.sub_a_imm8(8);
        a.jr_cc(Cond::C, bits);
        a.ld_r_r(Reg8::B, Reg8::A);
        if left {
            a.ld_r_r(Reg8::D, Reg8::E);
            a.ld_r_r(Reg8::E, Reg8::H);
            a.ld_r_r(Reg8::H, Reg8::L);
            a.ld_r_imm8(Reg8::L, 0);
        } else {
            a.ld_r_r(Reg8::L, Reg8::H);
            a.ld_r_r(Reg8::H, Reg8::E);
            a.ld_r_r(Reg8::E, Reg8::D);
            if signed {
                a.ld_r_r(Reg8::A, Reg8::D);
                a.rlca();
                a.sbc_a_r(Reg8::A);
                a.ld_r_r(Reg8::D, Reg8::A);
                a.ld_r_r(Reg8::A, Reg8::B);
            } else {
                a.ld_r_imm8(Reg8::D, 0);
            }
        }
        a.jr(whole_bytes);

        a.bind(bits);
        let bit = a.label();
        let done = a.label();
        a.add_a_imm8(8);
        a.jr_cc(Cond::Z, done);
        a.bind(bit);
        if left {
            a.add_hl_rr(Reg16::HL);
            a.rl_r(Reg8::E);
            a.rl_r(Reg8::D);
        } else {
            if signed {
                a.sra_r(Reg8::D);
            } else {
                a.srl_r(Reg8::D);
            }
            a.rr_r(Reg8::E);
            a.rr_r(Reg8::H);
            a.rr_r(Reg8::L);
        }
        a.dec_r(Reg8::A);
        a.jr_cc(Cond::NZ, bit);
        a.bind(done);
        a.ld_r_r(Reg8::B, Reg8::H);
        a.ld_r_r(Reg8::C, Reg8::L);
        a.pop(StackReg16::HL);
        for (i, byte) in [Reg8::C, Reg8::B, Reg8::E, Reg8::D].into_iter().enumerate() {
            if i > 0 {
                a.inc_r(Reg8::L);
            }
            a.ld_ind_hl_r(byte);
        }
        a.ret();
    }
}

/// An `i64` moves by 4 bytes, by single bytes and by single bits in its slot. Code often packs two `i32` into one.
fn emit_wide_shifts(a: &mut Sm83Asm, labels: &StackLabels, ops: &[Label]) {
    for (by_b, op, left, signed) in [
        (labels.shl64, VmOp::I64Shl, true, false),
        (labels.shr_u64, VmOp::I64ShrU, false, false),
        (labels.shr_s64, VmOp::I64ShrS, false, true),
    ] {
        let shift = a.label();
        a.bind(ops[op as usize]);
        emit_top_two(a);
        emit_set_wsp(a, Reg8::H, Reg8::L);
        a.ld_r_ind_hl(Reg8::A);
        a.and_a_imm8(63);
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ld_r_r(Reg8::H, Reg8::D);
        a.ld_r_r(Reg8::L, Reg8::E);
        a.jp_label(shift);
        a.bind(by_b);
        emit_top(a);
        a.bind(shift);
        if !left {
            // Starts at the high byte, and every step goes down from there.
            a.ld_r_r(Reg8::A, Reg8::L);
            a.add_a_imm8(7);
            a.ld_r_r(Reg8::L, Reg8::A);
        }
        // What comes in at the end: zeros or the sign.
        a.ld_r_imm8(Reg8::C, 0);
        if signed {
            a.ld_r_ind_hl(Reg8::A);
            a.rlca();
            a.sbc_a_r(Reg8::A);
            a.ld_r_r(Reg8::C, Reg8::A);
        }
        for step in [4u8, 1] {
            let again = a.label();
            let next = a.label();
            a.bind(again);
            a.ld_r_r(Reg8::A, Reg8::B);
            a.sub_a_imm8(step * 8);
            a.jr_cc(Cond::C, next);
            a.ld_r_r(Reg8::B, Reg8::A);
            a.push(StackReg16::HL);
            // `DE` is the end that the bytes move to, and `HL` is `step` bytes behind it.
            a.ld_r_r(Reg8::D, Reg8::H);
            a.ld_r_r(Reg8::A, Reg8::L);
            if left {
                a.add_a_imm8(7);
                a.ld_r_r(Reg8::E, Reg8::A);
                a.sub_a_imm8(step);
            } else {
                a.sub_a_imm8(7);
                a.ld_r_r(Reg8::E, Reg8::A);
                a.add_a_imm8(step);
            }
            a.ld_r_r(Reg8::L, Reg8::A);
            let walk = |a: &mut Sm83Asm| {
                if left {
                    a.dec_r(Reg8::E);
                } else {
                    a.inc_r(Reg8::E);
                }
            };
            for _ in step..8 {
                if left {
                    a.ld_a_hld();
                } else {
                    a.ld_a_hli();
                }
                a.ld_ind_de_a();
                walk(a);
            }
            a.ld_r_r(Reg8::A, Reg8::C);
            for _ in 0..step {
                a.ld_ind_de_a();
                walk(a);
            }
            a.pop(StackReg16::HL);
            if step == 1 {
                a.jr(again);
            }
            a.bind(next);
        }

        let bit = a.label();
        a.ld_r_r(Reg8::A, Reg8::B);
        a.or_a_r(Reg8::A);
        a.ret_cc(Cond::Z);
        a.ld_r_r(Reg8::C, Reg8::L);
        a.bind(bit);
        a.ld_r_r(Reg8::L, Reg8::C);
        match (left, signed) {
            (true, _) => a.sla_ind_hl(),
            (false, true) => a.sra_ind_hl(),
            (false, false) => a.srl_ind_hl(),
        }
        for _ in 1..8 {
            if left {
                a.inc_r(Reg8::L);
                a.rl_ind_hl();
            } else {
                a.dec_r(Reg8::L);
                a.rr_ind_hl();
            }
        }
        a.dec_r(Reg8::B);
        a.jr_cc(Cond::NZ, bit);
        a.ret();
    }
}
