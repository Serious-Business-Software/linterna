use build_palmos::m68k::{
    Bus, Cpu, MemoryInit, RamBus, SR_CARRY, SR_EXTEND, SR_NEGATIVE, SR_ZERO, VEC_ILLEGAL,
};

fn run_program(words: &[u16], steps: usize) -> (Cpu, RamBus) {
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0x55));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1000).unwrap();
    for (i, &w) in words.iter().enumerate() {
        bus.write_u16(0x1000 + (i as u32) * 2, w).unwrap();
    }
    let mut cpu = Cpu::reset(&mut bus).unwrap();
    for _ in 0..steps {
        cpu.step(&mut bus);
    }
    (cpu, bus)
}

#[test]
fn and_or_eor_not_clr_and_tst() {
    // MOVE.L #$0F0F00FF, D0; ANDI.L #$00FF00F0, D0 (0x0280, 0x00FF, 0x00F0) -> 0x000F_00F0
    // ORI.L #$10000001, D0 (0x0080, 0x1000, 0x0001) -> 0x100F_00F1
    // EORI.L #$100F0000, D0 (0x0A80, 0x100F, 0x0000) -> 0x0000_00F1
    // NOT.B D0 (0x4600) -> low byte 0x0E
    // TST.B D0 (0x4A00) -> N=0, Z=0
    // CLR.L D1 (0x4281) -> D1=0, Z=1
    let (cpu, _) = run_program(
        &[
            0x203C, 0x0F0F, 0x00FF, 0x0280, 0x00FF, 0x00F0, 0x0080, 0x1000, 0x0001, 0x0A80, 0x100F,
            0x0000, 0x4600, 0x4A00, 0x4281,
        ],
        7,
    );
    assert_eq!(cpu.d[0], 0x0000_000E);
    assert_eq!(cpu.d[1], 0);
    assert_ne!(cpu.sr & SR_ZERO, 0);
}

#[test]
fn shifts_and_rotates_update_value_carry_and_extend() {
    // MOVE.L #$80000001, D0; LSR.L #1, D0 (0xE288) -> 0x4000_0000, C=1, X=1
    // MOVE.L #$80000000, D1; ASR.L #4, D1 (0xE881) -> 0xF800_0000, N=1
    // MOVE.W #$1234, D2; ROR.W #8, D2 (0xE05A) -> 0x3412 (endian byte swap!)
    // MOVE.L #$80000001, D3; ROL.L #1, D3 (0xE39B) -> 0x0000_0003, C=1
    let (cpu_lsr, _) = run_program(&[0x203C, 0x8000, 0x0001, 0xE288], 2);
    assert_eq!(cpu_lsr.d[0], 0x4000_0000);
    assert_ne!(cpu_lsr.sr & SR_CARRY, 0);
    assert_ne!(cpu_lsr.sr & SR_EXTEND, 0);

    let (cpu, _) = run_program(
        &[
            0x223C, 0x8000, 0x0000, 0xE881, 0x343C, 0x1234, 0xE05A, 0x263C, 0x8000, 0x0001, 0xE39B,
        ],
        6,
    );
    assert_eq!(cpu.d[1], 0xF800_0000);
    assert_eq!(cpu.d[2] & 0xFFFF, 0x3412);
    assert_eq!(cpu.d[3], 0x0000_0003);
    assert_ne!(cpu.sr & SR_CARRY, 0);
    assert_eq!(cpu.sr & SR_EXTEND, 0, "ROL preserves X=0 from prior ASR");
    assert_eq!(cpu.sr & SR_NEGATIVE, 0);
}

#[test]
fn btst_bset_bclr_and_bchg_operate_on_bits() {
    // MOVEQ #0, D0
    // BSET #5, D0 (0x08C0, 0x0005) -> bit 5 was 0 (Z=1), now D0 = 0x20
    // BTST #5, D0 (0x0800, 0x0005) -> bit 5 is 1 (Z=0)
    // BCHG #0, D0 (0x0840, 0x0000) -> D0 = 0x21
    // BCLR #5, D0 (0x0880, 0x0005) -> D0 = 0x01
    let (cpu, _) = run_program(
        &[
            0x7000, 0x08C0, 0x0005, 0x0800, 0x0005, 0x0840, 0x0000, 0x0880, 0x0005,
        ],
        5,
    );
    assert_eq!(cpu.d[0], 0x01);
    assert_eq!(cpu.sr & SR_ZERO, 0, "bit 5 was 1 before BCLR");

    // Static BTST #3, #$FF (0x083C, 0x0003, 0x00FF) is illegal on M68000.
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0x55));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1000).unwrap();
    bus.write_u32(u32::from(VEC_ILLEGAL) * 4, 0x0000_2200)
        .unwrap();
    bus.write_u16(0x1000, 0x083C).unwrap();
    bus.write_u16(0x1002, 0x0003).unwrap();
    bus.write_u16(0x1004, 0x00FF).unwrap();
    let mut cpu_imm = Cpu::reset(&mut bus).unwrap();
    cpu_imm.step(&mut bus);
    assert_eq!(cpu_imm.pc, 0x2200, "BTST #n, #imm must raise VEC_ILLEGAL");
}

#[test]
fn eor_dn_and_memory_and_or_long_cycle_counts_match_manual() {
    // EOR.W D1, D0 (0xB340) = 4 cycles; EOR.L D1, D0 (0xB380) = 8 cycles.
    let (cpu_eor, _) = run_program(&[0xB340, 0xB380], 2);
    assert_eq!(cpu_eor.cycles, 12);

    // MOVEA.W #$2000, A0 (8); AND.L (A0), D0 (0xC090, 14); OR.L (A0), D0 (0x8090, 14) -> 36 cycles.
    let (cpu_mem, _) = run_program(&[0x307C, 0x2000, 0xC090, 0x8090], 3);
    assert_eq!(cpu_mem.cycles, 36);
}
