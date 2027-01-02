use build_palmos::m68k::{
    Bus, Cpu, MemoryInit, RamBus, SR_CARRY, SR_EXTEND, SR_NEGATIVE, SR_OVERFLOW, SR_ZERO,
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
fn add_sub_addq_subq_and_flags() {
    let (cpu, _) = run_program(&[0x700A, 0x5A80, 0x5780, 0x7214, 0xD081, 0x9280], 6);
    assert_eq!(cpu.d[0], 32);
    assert_eq!(cpu.d[1], (-12i32) as u32);
    assert_ne!(cpu.sr & SR_NEGATIVE, 0);
    assert_ne!(cpu.sr & SR_CARRY, 0);
    assert_ne!(cpu.sr & SR_EXTEND, 0);
    assert_eq!(cpu.sr & (SR_ZERO | SR_OVERFLOW), 0);
}

#[test]
fn signed_overflow_and_addi_subi() {
    // MOVE.L #$7FFFFFFF, D0; ADDQ.L #1, D0 -> 0x80000000 (V=1, N=1)
    let (cpu, _) = run_program(&[0x203C, 0x7FFF, 0xFFFF, 0x5280], 2);
    assert_eq!(cpu.d[0], 0x8000_0000);
    assert_ne!(cpu.sr & SR_OVERFLOW, 0);
    assert_ne!(cpu.sr & SR_NEGATIVE, 0);

    // MOVEQ #10, D0; ADDI.L #1000, D0 (0x0680, 0x0000, 0x03E8); SUBI.L #1010, D0 (0x0480, 0x0000, 0x03F2)
    let (cpu2, _) = run_program(&[0x700A, 0x0680, 0x0000, 0x03E8, 0x0480, 0x0000, 0x03F2], 3);
    assert_eq!(cpu2.d[0], 0);
    assert_ne!(cpu2.sr & SR_ZERO, 0);
}

#[test]
fn addx_carries_across_64_bit_register_pair() {
    // MOVE.L #$FFFFFFFF, D0; MOVEQ #1, D1; MOVEQ #1, D2; MOVEQ #0, D3
    // ADD.L D2, D0 (0xD082) -> D0=0, X=1; ADDX.L D3, D1 (0xD383) -> D1=2
    let (cpu, _) = run_program(
        &[
            0x203C, 0xFFFF, 0xFFFF, 0x7201, 0x7401, 0x7600, 0xD082, 0xD383,
        ],
        6,
    );
    assert_eq!(cpu.d[0], 0);
    assert_eq!(cpu.d[1], 2);
}
