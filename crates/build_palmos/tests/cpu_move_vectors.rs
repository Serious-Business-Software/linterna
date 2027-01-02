use build_palmos::m68k::{Bus, Cpu, MemoryInit, RamBus, SR_NEGATIVE, SR_ZERO};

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
fn moveq_sign_extends_and_sets_flags() {
    let (cpu, _) = run_program(&[0x70FF, 0x7200, 0x742A], 3);
    assert_eq!(cpu.d[0], 0xFFFF_FFFF);
    assert_eq!(cpu.d[1], 0);
    assert_eq!(cpu.d[2], 42);
    assert_eq!(cpu.sr & (SR_NEGATIVE | SR_ZERO), 0);
    assert_eq!(cpu.cycles, 12);

    let (cpu_neg, _) = run_program(&[0x7080], 1);
    assert_eq!(cpu_neg.d[0], 0xFFFF_FF80);
    assert_ne!(cpu_neg.sr & SR_NEGATIVE, 0);
    assert_eq!(cpu_neg.sr & SR_ZERO, 0);

    let (cpu_zero, _) = run_program(&[0x7000], 1);
    assert_eq!(cpu_zero.sr & SR_NEGATIVE, 0);
    assert_ne!(cpu_zero.sr & SR_ZERO, 0);
}

#[test]
fn move_and_movea_cover_ea_modes_and_sign_extension() {
    // MOVEA.W #$2000, A0 (0x307C, 0x2000)
    // MOVE.L #$11223344, (A0)+ (0x20FC, 0x1122, 0x3344)
    // MOVE.W #$5566, (A0) (0x30BC, 0x5566)
    // MOVE.L -(A0), D0 (0x2020)
    // MOVE.W 4(A0), D1 (0x3228, 0x0004)
    // MOVE.B #$AB, 6(A0) (0x117C, 0x00AB, 0x0006)
    // MOVE.B 6(A0), D2 (0x1428, 0x0006)
    let (cpu, mut bus) = run_program(
        &[
            0x307C, 0x2000, 0x20FC, 0x1122, 0x3344, 0x30BC, 0x5566, 0x2020, 0x3228, 0x0004, 0x117C,
            0x00AB, 0x0006, 0x1428, 0x0006,
        ],
        7,
    );
    assert_eq!(cpu.a[0], 0x2000);
    assert_eq!(cpu.d[0], 0x1122_3344);
    assert_eq!(cpu.d[1] & 0xFFFF, 0x5566);
    assert_eq!(cpu.d[2] & 0xFF, 0xAB);
    assert_eq!(bus.read_u32(0x2000).unwrap(), 0x1122_3344);
    assert_eq!(bus.read_u16(0x2004).unwrap(), 0x5566);
    assert_eq!(bus.read_u8(0x2006).unwrap(), 0xAB);
}

#[test]
fn movea_word_sign_extends_without_changing_flags() {
    // MOVEQ #0, D0 (sets Z=1); MOVEA.W #$8000, A1 (0x327C, 0x8000)
    let (cpu, _) = run_program(&[0x7000, 0x327C, 0x8000], 2);
    assert_eq!(cpu.a[1], 0xFFFF_8000);
    assert_ne!(cpu.sr & SR_ZERO, 0, "MOVEA must preserve CCR flags");
}
