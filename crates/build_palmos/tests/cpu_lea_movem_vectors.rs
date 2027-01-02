use build_palmos::m68k::{Bus, Cpu, MemoryInit, RamBus};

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
fn lea_and_pea_compute_addresses_and_push_to_stack() {
    // LEA $2000.W, A0 (0x41F8, 0x2000)
    // LEA 16(A0), A1 (0x43E8, 0x0010)
    // PEA 4(A1) (0x4869, 0x0004)
    let (cpu, mut bus) = run_program(&[0x41F8, 0x2000, 0x43E8, 0x0010, 0x4869, 0x0004], 3);
    assert_eq!(cpu.a[0], 0x2000);
    assert_eq!(cpu.a[1], 0x2010);
    assert_eq!(cpu.a[7], 0x2FFC);
    assert_eq!(bus.read_u32(0x2FFC).unwrap(), 0x2014);
}

#[test]
fn movem_saves_and_restores_registers_with_predec_and_postinc() {
    // MOVEQ #1, D0; MOVEQ #2, D1; MOVEQ #3, D2
    // MOVEM.L D0-D2, -(A7)  (0x48E7, 0xE000)
    // MOVEQ #0, D0; MOVEQ #0, D1; MOVEQ #0, D2
    // MOVEM.L (A7)+, D0-D2  (0x4CDF, 0x0007)
    let (cpu, _) = run_program(
        &[
            0x7001, 0x7202, 0x7403, 0x48E7, 0xE000, 0x7000, 0x7200, 0x7400, 0x4CDF, 0x0007,
        ],
        8,
    );
    assert_eq!(cpu.d[0], 1);
    assert_eq!(cpu.d[1], 2);
    assert_eq!(cpu.d[2], 3);
    assert_eq!(cpu.a[7], 0x3000);
}

#[test]
fn swap_exchanges_halves_of_data_register() {
    // MOVE.L #$12345678, D0 (0x203C, 0x1234, 0x5678); SWAP D0 (0x4840)
    let (cpu, _) = run_program(&[0x203C, 0x1234, 0x5678, 0x4840], 2);
    assert_eq!(cpu.d[0], 0x5678_1234);
}
