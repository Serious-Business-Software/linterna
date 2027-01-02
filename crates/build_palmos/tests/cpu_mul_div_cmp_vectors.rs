use build_palmos::m68k::{Bus, Cpu, MemoryInit, RamBus, SR_OVERFLOW, SR_ZERO, VEC_ZERO_DIVIDE};

fn run_program(words: &[u16], steps: usize) -> (Cpu, RamBus) {
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0x55));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1000).unwrap();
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
fn ext_neg_cmp_cmpa_and_cmpi() {
    // MOVE.B #$FE, D1 (0x123C, 0x00FE); EXT.W D1 (0x4881); EXT.L D1 (0x48C1); NEG.L D1 (0x4481)
    // CMPI.L #2, D1 (0x0C81, 0x0000, 0x0002) -> Z=1
    let (cpu, _) = run_program(
        &[
            0x123C, 0x00FE, 0x4881, 0x48C1, 0x4481, 0x0C81, 0x0000, 0x0002,
        ],
        5,
    );
    assert_eq!(cpu.d[1], 2);
    assert_ne!(cpu.sr & SR_ZERO, 0);

    // MOVEA.W #$2000, A0; CMPA.W #$2000, A0 (0xB0FC, 0x2000) -> Z=1
    let (cpu2, _) = run_program(&[0x307C, 0x2000, 0xB0FC, 0x2000], 2);
    assert_ne!(cpu2.sr & SR_ZERO, 0);
}

#[test]
fn mulu_muls_divu_divs_and_zero_divide_vector() {
    // MOVE.W #1000, D0; MULU.W #200, D0 -> 200_000
    // MOVE.W #-10, D1; MULS.W #7, D1 -> -70
    // DIVU.W #300, D0 -> q=666 (0x029A), r=200 (0x00C8)
    // DIVS.W #3, D1 -> q=-23 (0xFFE9), r=-1 (0xFFFF)
    let (cpu, _) = run_program(
        &[
            0x303C, 0x03E8, 0xC0FC, 0x00C8, 0x323C, 0xFFF6, 0xC3FC, 0x0007, 0x80FC, 0x012C, 0x83FC,
            0x0003,
        ],
        6,
    );
    assert_eq!(cpu.d[0], 0x00C8_029A);
    assert_eq!(cpu.d[1], 0xFFFF_FFE9);

    // DIVU.W #0, D0 -> Vector 5 at 0x2400
    let (cpu_z, _) = run_program(&[0x700A, 0x80FC, 0x0000], 2);
    assert_eq!(cpu_z.pc, 0x2400);
}

#[test]
fn divu_overflow_sets_v_and_preserves_destination() {
    // MOVE.L #$00020000, D0; DIVU.W #1, D0 -> quotient 0x20000 > 0xFFFF -> V=1, D0 unchanged
    let (cpu, _) = run_program(&[0x203C, 0x0002, 0x0000, 0x80FC, 0x0001], 2);
    assert_eq!(cpu.d[0], 0x0002_0000);
    assert_ne!(cpu.sr & SR_OVERFLOW, 0);
}

#[test]
fn negx_negates_64_bit_pair_and_preserves_zero_flag() {
    // Negate 64-bit value 0x0000_0000_0000_0001 (D1=0, D0=1) -> 0xFFFF_FFFF_FFFF_FFFF
    // MOVEQ #1, D0; MOVEQ #0, D1; NEG.L D0 (0x4480) -> -1, X=1, Z=0; NEGX.L D1 (0x4081) -> -1
    let (cpu, _) = run_program(&[0x7001, 0x7200, 0x4480, 0x4081], 4);
    assert_eq!(cpu.d[0], 0xFFFF_FFFF);
    assert_eq!(cpu.d[1], 0xFFFF_FFFF);
    assert_eq!(cpu.sr & SR_ZERO, 0);

    // Negate 0xFFFF_FFFF_0000_0001 (D1=-1, D0=1): NEG.L D0 -> -1, X=1, Z=0; NEGX.L D1 -> 0 - (-1) - 1 = 0, Z stays 0!
    let (cpu2, _) = run_program(&[0x7001, 0x72FF, 0x4480, 0x4081], 4);
    assert_eq!(cpu2.d[0], 0xFFFF_FFFF);
    assert_eq!(cpu2.d[1], 0);
    assert_eq!(
        cpu2.sr & SR_ZERO,
        0,
        "NEGX with zero result must preserve Z=0 from low word"
    );
}
