use build_palmos::m68k::{
    Bus, Cpu, MemoryInit, RamBus, SR_SUPERVISOR, VEC_ADDRESS_ERROR, VEC_ILLEGAL,
};

#[test]
fn dirty_memory_fills_ff_55_and_seeded_patterns() {
    let ff = RamBus::new(4096, MemoryInit::Fill(0xFF));
    assert!(ff.as_slice().iter().all(|&b| b == 0xFF));

    let five = RamBus::new(4096, MemoryInit::Fill(0x55));
    assert!(five.as_slice().iter().all(|&b| b == 0x55));

    let seeded_a = RamBus::new(4096, MemoryInit::Seeded(0xCAFE_BABE));
    let seeded_b = RamBus::new(4096, MemoryInit::Seeded(0xCAFE_BABE));
    let seeded_c = RamBus::new(4096, MemoryInit::Seeded(0x1234_5678));
    assert_eq!(seeded_a.as_slice(), seeded_b.as_slice());
    assert_ne!(seeded_a.as_slice(), seeded_c.as_slice());
    assert!(seeded_a.as_slice().iter().any(|&b| b != 0));
}

#[test]
fn big_endian_reads_writes_and_odd_address_error() {
    let mut bus = RamBus::new(4096, MemoryInit::Fill(0xAA));
    bus.write_u32(0x100, 0x1234_5678)
        .expect("aligned u32 write");
    assert_eq!(bus.read_u8(0x100).unwrap(), 0x12);
    assert_eq!(bus.read_u8(0x101).unwrap(), 0x34);
    assert_eq!(bus.read_u8(0x102).unwrap(), 0x56);
    assert_eq!(bus.read_u8(0x103).unwrap(), 0x78);
    assert_eq!(bus.read_u16(0x100).unwrap(), 0x1234);
    assert_eq!(bus.read_u32(0x100).unwrap(), 0x1234_5678);

    // Odd word/long access must return AddressError.
    assert!(bus.read_u16(0x101).is_err());
    assert!(bus.write_u32(0x103, 0).is_err());
}

#[test]
fn illegal_opcode_follows_programs_own_vector_and_switches_to_ssp() {
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0x55));
    // Reset SSP = 0x3000, Reset PC = 0x1000.
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1000).unwrap();
    // Vector 4 (Illegal Instruction) -> handler at 0x2000.
    bus.write_u32(u32::from(VEC_ILLEGAL) * 4, 0x0000_2000)
        .unwrap();
    // Place ILLEGAL (0x4AFC) at 0x1000, and NOP (0x4E71) at 0x2000.
    bus.write_u16(0x1000, 0x4AFC).unwrap();
    bus.write_u16(0x2000, 0x4E71).unwrap();

    let mut cpu = Cpu::reset(&mut bus).expect("reset cpu");
    // Drop into user mode with USP = 0x2800 to test USP/SSP switch on trap.
    cpu.set_sr(0x0000);
    cpu.a[7] = 0x0000_2800;

    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x2000, "CPU must jump to vector 4 handler");
    assert_ne!(cpu.sr & SR_SUPERVISOR, 0, "trap must enter supervisor mode");
    assert_eq!(cpu.a[7], 0x2FFA, "6-byte exception frame pushed to SSP");
    assert_eq!(bus.read_u16(0x2FFA).unwrap(), 0x0000, "saved user SR");
    assert_eq!(bus.read_u32(0x2FFC).unwrap(), 0x1000, "saved faulting PC");
    assert_eq!(
        cpu.cycles, 34,
        "illegal instruction exception takes 34 cycles"
    );

    // Next step executes NOP at 0x2000 (4 cycles).
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x2002);
    assert_eq!(cpu.cycles, 38);
}

#[test]
fn odd_pc_triggers_address_error_vector() {
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0xFF));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1001).unwrap(); // odd PC!
    bus.write_u32(u32::from(VEC_ADDRESS_ERROR) * 4, 0x0000_2100)
        .unwrap();

    let mut cpu = Cpu::reset(&mut bus).expect("reset");
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x2100);
    assert_eq!(cpu.cycles, 50);
}
