use build_nes::emu::bus::{Bus, DirtyPattern, FlatBus};
use build_nes::emu::cpu::{Cpu, flags};

#[test]
fn dirty_memory_patterns_never_start_zeroed() {
    let ff = FlatBus::new(DirtyPattern::AllFf);
    assert!(ff.ram.iter().all(|&b| b == 0xFF));

    let alt = FlatBus::new(DirtyPattern::All55);
    assert!(alt.ram.iter().all(|&b| b == 0x55));

    let a = FlatBus::new(DirtyPattern::Seeded(0x1234_5678_9ABC_DEF0));
    let b = FlatBus::new(DirtyPattern::Seeded(0x1234_5678_9ABC_DEF0));
    let c = FlatBus::new(DirtyPattern::Seeded(0x0FED_CBA9_8765_4321));
    assert_eq!(a.ram, b.ram);
    assert_ne!(a.ram, c.ram);
    let non_zero = a.ram.iter().filter(|&&x| x != 0).count();
    assert!(non_zero > 60_000, "seeded RAM should not be mostly zero");
}

#[test]
fn cpu_reset_loads_vector_and_counts_seven_cycles() {
    let mut bus = FlatBus::new(DirtyPattern::AllFf);
    bus.write(0xFFFC, 0x00);
    bus.write(0xFFFD, 0x80);
    bus.write(0x8000, 0xEA); // NOP

    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    assert_eq!(cpu.pc, 0x8000);
    assert_eq!(cpu.sp, 0xFD);
    assert_eq!(cpu.p, flags::UNUSED | flags::INTERRUPT);
    assert_eq!(cpu.cycles, 7);

    let step_cycles = cpu.step(&mut bus);
    assert_eq!(step_cycles, 2);
    assert_eq!(cpu.pc, 0x8001);
    assert_eq!(cpu.cycles, 9);
}
