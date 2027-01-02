use build_palmos::m68k::{
    Bus, Cpu, MemoryInit, RamBus, SR_CARRY, SR_EXTEND, SR_ZERO, VEC_ADDRESS_ERROR, VEC_ILLEGAL,
    VEC_ZERO_DIVIDE,
};

fn run_program(words: &[u16], steps: usize) -> (Cpu, RamBus) {
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0x55));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1000).unwrap();
    bus.write_u32(u32::from(VEC_ADDRESS_ERROR) * 4, 0x0000_2100)
        .unwrap();
    bus.write_u32(u32::from(VEC_ILLEGAL) * 4, 0x0000_2200)
        .unwrap();
    bus.write_u32(u32::from(VEC_ZERO_DIVIDE) * 4, 0x0000_2400)
        .unwrap();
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
fn addx_preserves_z_zero_even_when_x_is_zero() {
    // MOVEQ #1, D0 (clears Z); MOVEQ #0, D1; MOVEQ #0, D2
    // ADD.L D1, D0 -> D0=1, Z=0, X=0
    // ADDX.L D2, D1 -> 0 + 0 + 0 = 0, but Z must stay 0!
    let (cpu, _) = run_program(&[0x7001, 0x7200, 0x7400, 0xD081, 0xD382], 5);
    assert_eq!(cpu.d[1], 0);
    assert_eq!(
        cpu.sr & SR_ZERO,
        0,
        "ADDX with zero result and X=0 must leave Z=0 unchanged"
    );
}

#[test]
fn divu_zero_divide_stacks_next_instruction_pc() {
    // 0x1000: MOVEQ #10, D0 (0x700A)
    // 0x1002: DIVU.W #0, D0 (0x80FC, 0x0000) -> next PC is 0x1006
    let (cpu, mut bus) = run_program(&[0x700A, 0x80FC, 0x0000], 2);
    assert_eq!(cpu.pc, 0x2400);
    assert_eq!(
        bus.read_u32(cpu.a[7] + 2).unwrap(),
        0x1006,
        "Zero Divide must stack next PC, not faulting PC"
    );
}

#[test]
fn illegal_ea_and_cmpm_exg_opcodes_raise_illegal_exception() {
    // CMPM.W (A0)+, (A1)+ (0xB348) must NOT be misdecoded as EOR.
    let (cpu1, _) = run_program(&[0xB348], 1);
    assert_eq!(cpu1.pc, 0x2200, "CMPM must trap as unimplemented/illegal");

    // ADDI.W #1, A0 (0x0648, 0x0001) -> An destination is illegal.
    let (cpu2, _) = run_program(&[0x0648, 0x0001], 1);
    assert_eq!(cpu2.pc, 0x2200, "ADDI to An must trap");

    // MOVE.W #1, 4(PC) (dst_mode=7, dst_reg=2 -> 0x35FC, 0x0001, 0x0004) -> PC-relative dst is illegal.
    let (cpu3, _) = run_program(&[0x35FC, 0x0001, 0x0004], 1);
    assert_eq!(cpu3.pc, 0x2200, "PC-relative destination must trap");
}

#[test]
fn lea_keeps_full_32_bit_sign_extended_address_and_movem_keeps_postinc_an() {
    // LEA $8000.W, A0 (0x41F8, 0x8000) -> 0xFFFF_8000
    // LEA 16(A0), A1  (0x43E8, 0x0010) -> 0xFFFF_8010
    let (cpu, _) = run_program(&[0x41F8, 0x8000, 0x43E8, 0x0010], 2);
    assert_eq!(cpu.a[0], 0xFFFF_8000);
    assert_eq!(cpu.a[1], 0xFFFF_8010);

    // MOVEM.L (A0)+, D0/A0 (0x4CD8, 0x0101) from 0x2000 must leave incremented 0x2008 in A0.
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0x55));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1000).unwrap();
    bus.write_u32(0x2000, 0x1122_3344).unwrap();
    bus.write_u32(0x2004, 0x0000_2ABC).unwrap();
    // MOVEA.W #$2000, A0 (0x307C, 0x2000); MOVEM.L (A0)+, D0/A0 (0x4CD8, 0x0101)
    bus.write_u16(0x1000, 0x307C).unwrap();
    bus.write_u16(0x1002, 0x2000).unwrap();
    bus.write_u16(0x1004, 0x4CD8).unwrap();
    bus.write_u16(0x1006, 0x0101).unwrap();
    let mut cpu2 = Cpu::reset(&mut bus).unwrap();
    cpu2.step(&mut bus);
    cpu2.step(&mut bus);
    assert_eq!(cpu2.d[0], 0x1122_3344);
    assert_eq!(cpu2.a[0], 0x0000_2008);
}

#[test]
fn address_error_pushes_14_byte_group0_frame() {
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0xFF));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1001).unwrap(); // odd PC
    bus.write_u32(u32::from(VEC_ADDRESS_ERROR) * 4, 0x0000_2100)
        .unwrap();
    let mut cpu = Cpu::reset(&mut bus).unwrap();
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x2100);
    assert_eq!(
        cpu.a[7],
        0x3000 - 14,
        "MC68000 Group 0 Address Error pushes a 14-byte frame"
    );
    assert_eq!(bus.read_u32(0x3000 - 12).unwrap(), 0x0000_1001);
}

#[test]
fn roxl_roxr_and_memory_cycle_counts_match_m68000_manual() {
    // MOVE.L #$80000000, D0; LSL.L #1, D0 (0xE388) -> D0=0, X=1
    // MOVEQ #0, D1; ROXL.L #1, D1 (0xE391) -> D1=1, X=0, C=0
    let (cpu, _) = run_program(&[0x203C, 0x8000, 0x0000, 0xE388, 0x7200, 0xE391], 4);
    assert_eq!(cpu.d[1], 1);
    assert_eq!(cpu.sr & (SR_CARRY | SR_EXTEND), 0);

    // MOVEA.W #$2000, A0 (8); ADDI.L #1, (A0) (20 + 8 = 28); CLR.W (A0) (8 + 4 = 12)
    // Total = 8 + 28 + 12 = 48 cycles.
    let (cpu_cyc, _) = run_program(&[0x307C, 0x2000, 0x0690, 0x0000, 0x0001, 0x4250], 3);
    assert_eq!(cpu_cyc.cycles, 48);
}
