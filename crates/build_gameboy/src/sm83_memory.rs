//! Access to the game's memory, which is cartridge RAM that the console shows 8 KiB at a time.

use crate::sm83_asm::{Cond, Label, Reg8, Reg16, Sm83Asm, StackReg16};
use crate::sm83_ops::CoreLabels;
use crate::sm83_runtime::{HR_A, HR_B, HR_Q, HR_RAM_BANK, HR_WSP, MemOp, VmOp, WRAM_QUEUE};
use crate::sm83_stack::{emit_set_wsp, emit_slot_to_hl, emit_top_two};

/// The most bytes that a copy moves at once.
const CHUNK: u8 = 128;

/// Emits the routines of `loads_and_stores`, which take the offset in `BC`, and of the block operators.
pub fn emit_memory_ops(
    a: &mut Sm83Asm,
    core: &CoreLabels,
    loads_and_stores: &[Label],
    ops: &[Label],
    next_ram_bank: Label,
) {
    let slow_load = a.label();
    let slow_store = a.label();

    for (op, bytes, signed, slot) in [
        (MemOp::I32Load, 4u8, false, 4u8),
        (MemOp::I64Load, 8, false, 8),
        (MemOp::I32Load8S, 1, true, 4),
        (MemOp::I32Load8U, 1, false, 4),
        (MemOp::I32Load16S, 2, true, 4),
        (MemOp::I32Load16U, 2, false, 4),
        (MemOp::I64Load8S, 1, true, 8),
        (MemOp::I64Load8U, 1, false, 8),
        (MemOp::I64Load16S, 2, true, 8),
        (MemOp::I64Load16U, 2, false, 8),
        (MemOp::I64Load32S, 4, true, 8),
        (MemOp::I64Load32U, 4, false, 8),
    ] {
        a.bind(loads_and_stores[op as usize]);
        let same_page = a.label();
        a.ldh_a_imm8(HR_WSP + 1);
        a.ld_r_r(Reg8::D, Reg8::A);
        a.ldh_a_imm8(HR_WSP);
        a.sub_a_imm8(8);
        a.ld_r_r(Reg8::E, Reg8::A);
        a.jr_cc(Cond::NC, same_page);
        a.dec_r(Reg8::D);
        a.bind(same_page);
        emit_address(a, core.trap);
        a.dec_r(Reg8::E);
        a.dec_r(Reg8::E);
        emit_in_one_page(a, bytes, slow_load, |a| {
            for _ in 0..bytes {
                a.ld_a_hli();
                a.ld_ind_de_a();
                a.inc_r(Reg8::E);
            }
        });
        if bytes < slot {
            if signed {
                a.rlca();
                a.sbc_a_r(Reg8::A);
            } else {
                a.xor_a_r(Reg8::A);
            }
            for _ in bytes..slot {
                a.ld_ind_de_a();
                a.inc_r(Reg8::E);
            }
        }
        a.ret();
    }

    for (op, bytes) in [
        (MemOp::I32Store, 4u8),
        (MemOp::I64Store, 8),
        (MemOp::I32Store8, 1),
        (MemOp::I32Store16, 2),
        (MemOp::I64Store8, 1),
        (MemOp::I64Store16, 2),
        (MemOp::I64Store32, 4),
    ] {
        a.bind(loads_and_stores[op as usize]);
        emit_top_two(a);
        emit_set_wsp(a, Reg8::D, Reg8::E);
        a.push(StackReg16::HL);
        emit_address(a, core.trap);
        a.pop(StackReg16::DE);
        emit_in_one_page(a, bytes, slow_store, |a| emit_slot_to_hl(a, bytes));
        a.ret();
    }

    // `C` bytes between memory at `HL` in bank `B` and a slot at `DE`. A load leaves its last byte in `A`.
    for (label, load) in [(slow_load, true), (slow_store, false)] {
        a.bind(label);
        a.ld_r_r(Reg8::A, Reg8::B);
        a.ldh_imm8_a(HR_RAM_BANK);
        let byte = a.label();
        a.bind(byte);
        if load {
            a.ld_a_hli();
            a.ld_ind_de_a();
        } else {
            a.ld_a_ind_de();
            a.ld_hli_a();
        }
        a.inc_r(Reg8::E);
        a.bit_u3_r(6, Reg8::H);
        a.call_cc_label(Cond::NZ, next_ram_bank);
        a.dec_r(Reg8::C);
        a.jr_cc(Cond::NZ, byte);
        if load {
            a.dec_r(Reg8::E);
            a.ld_a_ind_de();
            a.inc_r(Reg8::E);
        }
        a.ret();
    }

    let copy_bytes = a.label();
    emit_copy_bytes(a, copy_bytes);
    emit_block_copy(a, core, ops[VmOp::MemoryCopy as usize], copy_bytes);
    emit_block_fill(a, core, ops[VmOp::MemoryFill as usize]);
}

/// Shows the byte at the `i32` in the slot at `DE` plus `BC`, which has to be in the first 128 KiB. `HL` points at it
/// and `B` is its bank. `DE` moves on by 2.
fn emit_address(a: &mut Sm83Asm, trap: Label) {
    a.ld_a_ind_de();
    a.add_a_r(Reg8::C);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.inc_r(Reg8::E);
    a.ld_a_ind_de();
    a.adc_a_r(Reg8::B);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.inc_r(Reg8::E);
    a.ld_a_ind_de();
    a.adc_a_imm8(0);
    a.cp_a_imm8(2);
    a.jp_cc_label(Cond::NC, trap);
    emit_map(a);
    a.ld_r_r(Reg8::B, Reg8::A);
    emit_window(a, Reg8::H);
}

/// Shows the bank of the address with its high bits in `A` and the others in `HL`. Leaves the bank in `A`.
fn emit_map(a: &mut Sm83Asm) {
    a.rra();
    a.ld_r_r(Reg8::A, Reg8::H);
    a.rra();
    a.swap_a();
    a.and_a_imm8(0x0F);
    a.ld_mem16_a(0x4000);
}

/// Turns the high byte of an address into that of the window on its bank.
fn emit_window(a: &mut Sm83Asm, high: Reg8) {
    a.ld_r_r(Reg8::A, high);
    a.and_a_imm8(0x1F);
    a.or_a_imm8(0xA0);
    a.ld_r_r(high, Reg8::A);
}

/// `fast`, or a call of `slow` when the `bytes` bytes from `HL` are not in one page and so maybe not in one bank.
fn emit_in_one_page(a: &mut Sm83Asm, bytes: u8, slow: Label, fast: impl Fn(&mut Sm83Asm)) {
    if bytes == 1 {
        return fast(a);
    }
    let in_page = a.label();
    let done = a.label();
    a.ld_r_r(Reg8::A, Reg8::L);
    a.cp_a_imm8((257 - u16::from(bytes)) as u8);
    a.jr_cc(Cond::C, in_page);
    a.ld_r_imm8(Reg8::C, bytes);
    a.call_label(slow);
    a.jr(done);
    a.bind(in_page);
    fast(a);
    a.bind(done);
}

/// Copies `C` bytes, at least 1, from `HL` to `DE`, which stay in their pages. Keeps `C`.
fn emit_copy_bytes(a: &mut Sm83Asm, label: Label) {
    a.bind(label);
    let eights = a.label();
    let rest = a.label();
    let byte = a.label();
    a.ld_r_r(Reg8::A, Reg8::C);
    for _ in 0..3 {
        a.srl_r(Reg8::A);
    }
    a.jr_cc(Cond::Z, rest);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.bind(eights);
    for _ in 0..8 {
        a.ld_a_hli();
        a.ld_ind_de_a();
        a.inc_r(Reg8::E);
    }
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, eights);
    a.bind(rest);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.and_a_imm8(7);
    a.ret_cc(Cond::Z);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.bind(byte);
    a.ld_a_hli();
    a.ld_ind_de_a();
    a.inc_r(Reg8::E);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, byte);
    a.ret();
}

/// `HR_A` is the destination, `HR_B` the source and `HR_Q` the length, of 3 bytes each.
fn emit_block_copy(a: &mut Sm83Asm, core: &CoreLabels, label: Label, copy_bytes: Label) {
    a.bind(label);
    a.call_label(core.pop_hr_a);
    for i in 0..3 {
        a.ldh_a_imm8(HR_A + i);
        a.ldh_imm8_a(HR_Q + i);
    }
    a.call_label(core.pop_ba);

    // Going up is right unless the destination starts inside the source.
    let down = a.label();
    for register in [HR_B, HR_Q] {
        for i in 0..3 {
            a.ldh_a_imm8(register + i);
            a.ld_r_r(Reg8::B, Reg8::A);
            let from = if register == HR_B {
                a.ldh_a_imm8(HR_A + i);
                [Reg8::C, Reg8::D, Reg8::E][usize::from(i)]
            } else {
                a.ld_r_r(Reg8::A, [Reg8::C, Reg8::D, Reg8::E][usize::from(i)]);
                Reg8::L
            };
            if i == 0 {
                a.sub_a_r(Reg8::B);
            } else {
                a.sbc_a_r(Reg8::B);
            }
            a.ld_r_r(from, Reg8::A);
        }
    }
    a.jp_cc_label(Cond::C, down);

    let up = a.label();
    a.bind(up);
    emit_chunk(a, [HR_A, HR_B], true);
    emit_bounce(a, copy_bytes);
    for register in [HR_A, HR_B] {
        emit_move(a, register, true);
    }
    emit_move(a, HR_Q, false);
    a.jp_label(up);

    a.bind(down);
    for register in [HR_A, HR_B] {
        emit_add_length(a, register);
    }
    let next = a.label();
    a.bind(next);
    emit_chunk(a, [HR_A, HR_B], false);
    for register in [HR_A, HR_B, HR_Q] {
        emit_move(a, register, false);
    }
    emit_bounce(a, copy_bytes);
    a.jp_label(next);
}

/// Copies `C` bytes from `HR_B` to `HR_A` by way of WRAM, as they can be in different banks. Keeps `C`.
fn emit_bounce(a: &mut Sm83Asm, copy_bytes: Label) {
    emit_show(a, HR_B);
    a.ld_rr_imm16(Reg16::DE, WRAM_QUEUE);
    a.call_label(copy_bytes);
    emit_show(a, HR_A);
    a.ld_r_r(Reg8::D, Reg8::H);
    a.ld_r_r(Reg8::E, Reg8::L);
    a.ld_rr_imm16(Reg16::HL, WRAM_QUEUE);
    a.call_label(copy_bytes);
}

/// Points `HL` at the address in `register`.
fn emit_show(a: &mut Sm83Asm, register: u8) {
    a.ldh_a_imm8(register);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(register + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(register + 2);
    emit_map(a);
    emit_window(a, Reg8::H);
}

/// Sets `C` to how much to move next, or returns from the operator when nothing is left: up to `CHUNK` bytes that are
/// in one page after (`up`) or before each of `addresses`.
fn emit_chunk<const N: usize>(a: &mut Sm83Asm, addresses: [u8; N], up: bool) {
    let long = a.label();
    a.ld_r_imm8(Reg8::C, CHUNK);
    a.ldh_a_imm8(HR_Q + 1);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_Q + 2);
    a.or_a_r(Reg8::B);
    a.jr_cc(Cond::NZ, long);
    a.ldh_a_imm8(HR_Q);
    a.or_a_r(Reg8::A);
    a.ret_cc(Cond::Z);
    a.cp_a_r(Reg8::C);
    a.jr_cc(Cond::NC, long);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.bind(long);
    for address in addresses {
        let fits = a.label();
        a.ldh_a_imm8(address);
        if up {
            a.cpl();
            a.inc_r(Reg8::A);
        } else {
            a.or_a_r(Reg8::A);
        }
        a.jr_cc(Cond::Z, fits);
        a.cp_a_r(Reg8::C);
        a.jr_cc(Cond::NC, fits);
        a.ld_r_r(Reg8::C, Reg8::A);
        a.bind(fits);
    }
}

/// Adds `C` to the 3 bytes of `register`, or takes it off.
fn emit_move(a: &mut Sm83Asm, register: u8, add: bool) {
    for i in 0..3 {
        a.ldh_a_imm8(register + i);
        match (add, i) {
            (true, 0) => a.add_a_r(Reg8::C),
            (true, _) => a.adc_a_imm8(0),
            (false, 0) => a.sub_a_r(Reg8::C),
            (false, _) => a.sbc_a_imm8(0),
        }
        a.ldh_imm8_a(register + i);
    }
}

/// Adds the length in `HR_Q` to `register`.
fn emit_add_length(a: &mut Sm83Asm, register: u8) {
    for i in 0..3 {
        a.ldh_a_imm8(HR_Q + i);
        a.ld_r_r(Reg8::B, Reg8::A);
        a.ldh_a_imm8(register + i);
        if i == 0 {
            a.add_a_r(Reg8::B);
        } else {
            a.adc_a_r(Reg8::B);
        }
        a.ldh_imm8_a(register + i);
    }
}

fn emit_block_fill(a: &mut Sm83Asm, core: &CoreLabels, label: Label) {
    a.bind(label);
    a.call_label(core.pop_hr_a);
    for i in 0..3 {
        a.ldh_a_imm8(HR_A + i);
        a.ldh_imm8_a(HR_Q + i);
    }
    a.call_label(core.pop_ba);
    let next = a.label();
    a.bind(next);
    emit_chunk(a, [HR_A], true);
    emit_show(a, HR_A);
    a.ldh_a_imm8(HR_B);
    a.ld_r_r(Reg8::D, Reg8::A);
    emit_fill_bytes(a);
    emit_move(a, HR_A, true);
    emit_move(a, HR_Q, false);
    a.jp_label(next);
}

/// Fills `C` bytes from `HL` with `D`.
fn emit_fill_bytes(a: &mut Sm83Asm) {
    let eights = a.label();
    let rest = a.label();
    let byte = a.label();
    let done = a.label();
    a.ld_r_r(Reg8::A, Reg8::C);
    for _ in 0..3 {
        a.srl_r(Reg8::A);
    }
    a.jr_cc(Cond::Z, rest);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ld_r_r(Reg8::A, Reg8::D);
    a.bind(eights);
    for _ in 0..8 {
        a.ld_hli_a();
    }
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, eights);
    a.bind(rest);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.and_a_imm8(7);
    a.jr_cc(Cond::Z, done);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ld_r_r(Reg8::A, Reg8::D);
    a.bind(byte);
    a.ld_hli_a();
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, byte);
    a.bind(done);
}
