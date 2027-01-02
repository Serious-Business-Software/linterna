use sega8_hw::mapper::{RamInit, SegaMapper};

#[test]
fn sega_mapper_rom_banking_fixed_vectors_and_sram_banks() {
    // 4 ROM banks of 16 KiB = 64 KiB, each tagged with its bank number at 0x0000 and 0x0400.
    let mut rom = vec![0u8; 64 * 1024];
    for bank in 0..4usize {
        rom[bank * 0x4000] = 0xA0 + bank as u8;
        rom[bank * 0x4000 + 0x0400] = 0xB0 + bank as u8;
    }
    let mut m = SegaMapper::new(rom, RamInit::Zero);
    // Default banks: slot 0 = 0, slot 1 = 1, slot 2 = 2
    assert_eq!(m.read(0x0000), 0xA0);
    assert_eq!(m.read(0x0400), 0xB0);
    assert_eq!(m.read(0x4400), 0xB1);
    assert_eq!(m.read(0x8400), 0xB2);

    // Switch slot 0 to bank 3: 0x0000..0x03FF stays fixed to bank 0, 0x0400..0x3FFF switches!
    m.write(0xFFFD, 3);
    assert_eq!(m.read(0x0000), 0xA0);
    assert_eq!(m.read(0x0400), 0xB3);

    // Switch slot 1 to bank 2, slot 2 to bank 3
    m.write(0xFFFE, 2);
    m.write(0xFFFF, 3);
    assert_eq!(m.read(0x4400), 0xB2);
    assert_eq!(m.read(0x8400), 0xB3);

    // Enable SRAM Bank 0 at 0x8000..0xBFFF ($FFFC bit 3 = 1, bit 2 = 0)
    m.write(0xFFFC, 0x08);
    m.write(0x8123, 0x42);
    assert_eq!(m.read(0x8123), 0x42);

    // Switch to SRAM Bank 1 ($FFFC bit 3 = 1, bit 2 = 1)
    m.write(0xFFFC, 0x0C);
    assert_eq!(m.read(0x8123), 0x00);
    m.write(0x8123, 0x99);
    assert_eq!(m.read(0x8123), 0x99);

    // Switch back to SRAM Bank 0: original byte preserved
    m.write(0xFFFC, 0x08);
    assert_eq!(m.read(0x8123), 0x42);

    // Work RAM mirror: write 0xC123, read 0xE123
    m.write(0xC123, 0x77);
    assert_eq!(m.read(0xE123), 0x77);
}

#[test]
fn dirty_memory_patterns_initialize_work_ram_and_sram() {
    let rom = vec![0u8; 32 * 1024];
    let mut ff = SegaMapper::new(rom.clone(), RamInit::AllFf);
    assert!(ff.work_ram().iter().all(|&b| b == 0xFF));
    ff.write(0xFFFC, 0x08);
    assert_eq!(ff.read(0x8000), 0xFF);

    let p55 = SegaMapper::new(rom.clone(), RamInit::Pattern55);
    assert!(p55.work_ram().iter().all(|&b| b == 0x55));

    let seeded_a = SegaMapper::new(rom.clone(), RamInit::Seeded(0x1234_5678));
    let seeded_b = SegaMapper::new(rom, RamInit::Seeded(0x1234_5678));
    assert_eq!(seeded_a.work_ram(), seeded_b.work_ram());
    assert!(seeded_a.work_ram().iter().any(|&b| b != 0 && b != 0xFF));
}
